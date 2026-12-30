use std::collections::{HashMap, HashSet};

use crate::ir as cerune_ir;
use crate::runtime::{FailureCode, RuntimeFailure};

use super::ir::{Function, Instruction, Local, LoopKind, Module, Origin, Type};

pub fn lower(program: &cerune_ir::Program) -> Module {
    let mut strings = Vec::new();
    let uses_output = super::output::uses_output(program);
    let mut uses_fixed_field_views = false;
    cerune_ir::visit_program(
        program,
        &mut |expr| {
            uses_fixed_field_views |= matches!(&expr.kind,
            cerune_ir::ExprKind::BorrowFixed { path, .. } if !path.is_empty());
        },
        &mut |_| {},
    );
    // 固定128バイトの整形領域はprivate memoryの先頭に予約します。
    let mut static_address = if uses_output { 128 } else { 0 };
    let mut functions = Vec::new();
    for function in &program.function_definitions {
        functions.push(lower_function(
            program,
            function,
            uses_fixed_field_views,
            &mut static_address,
            &mut strings,
        ));
    }

    let mut next_address = 0;
    let mut locals = Vec::new();
    let mut locations = HashMap::new();
    let mut name_counts = HashMap::new();
    let borrowed = fixed_borrow_sources(&program.statements);
    collect_locations(
        &program.statements,
        &borrowed,
        program,
        &mut locals,
        &mut locations,
        &mut name_counts,
        &mut next_address,
    );

    let mut context = LoweringContext {
        strings: &mut strings,
        static_address: &mut static_address,
        program,
        uses_fixed_field_views,
        locations,
        next_address,
        aggregate_return_address: None,
        control: ControlContext {
            next_loop_id: 0,
            loops: Vec::new(),
        },
    };
    let mut instructions = Vec::new();
    context.lower_statements(&program.statements, &mut instructions);

    let entry_frame_size = context.next_address;
    let uses_database = program.first_database_span().is_some();
    if uses_database {
        use crate::runtime::db::{Code, Permission, Phase};
        for label in Phase::LABELS
            .iter()
            .chain(Code::LABELS)
            .chain(Permission::LABELS)
        {
            if !strings.iter().any(|(_, value)| value == label) {
                strings.push((static_address, (*label).to_owned()));
                static_address += 8 + label.len();
            }
        }
    }
    let uses_frames = entry_frame_size > 0 || functions.iter().any(|f| f.frame_size > 0);
    let string_heap_limit = crate::codegen::support::string_heap_limit(program);
    if string_heap_limit.is_some() || program.first_dynamic_array_span().is_some() || uses_frames {
        static_address = static_address.div_ceil(8) * 8 + 8;
    }
    let uses_tcp = crate::codegen::support::first_tcp(program).is_some();
    let uses_process = program.first_process_span().is_some();
    Module {
        uses_database,
        uses_tcp,
        uses_clock: program.first_clock_span().is_some(),
        uses_fixed_field_views,
        uses_process,
        host_types: if uses_process || uses_database || uses_tcp {
            program.type_definitions.clone()
        } else {
            vec![]
        },
        call_limit: None,
        source_functions: program
            .function_definitions
            .iter()
            .map(|f| f.lowering.is_none())
            .collect(),
        entry_frame_size,
        entry_origin: program.statements.first().map(|s| Origin {
            node_id: s.id,
            span: s.span,
        }),
        uses_arguments: program.first_argument_span().is_some(),
        argument_limits: Default::default(),
        array_heap_limit: program
            .first_dynamic_array_span()
            .map(|_| program.array_heap_limit),
        string_heap_start: static_address,
        string_heap_limit: string_heap_limit
            .or_else(|| uses_database.then_some(program.string_heap_limit)),
        uses_input: program.first_input_span().is_some(),
        uses_files: program.first_file_span().is_some(),
        uses_binary_files: program.first_binary_file_span().is_some(),
        uses_write: uses_output,
        uses_flush: crate::codegen::support::first_flush_span(program).is_some(),
        uses_strings: uses_database
            || crate::codegen::support::first_string_span(program).is_some(),
        memory_pages: if static_address == 0 {
            0
        } else {
            static_address.div_ceil(65_536) as u32
        },
        functions,
        explicit_main: program
            .function_definitions
            .iter()
            .find(|function| function.name == "main")
            .map(|function| function.id.0),
        locals,
        instructions,
        strings,
    }
}

fn lower_function(
    program: &cerune_ir::Program,
    function: &cerune_ir::FunctionDefinition,
    uses_fixed_field_views: bool,
    static_address: &mut usize,
    strings: &mut Vec<(usize, String)>,
) -> Function {
    let mut frame_address = 0;
    let next_address = &mut frame_address;
    let mut locals = Vec::new();
    let mut locations = HashMap::new();
    let mut name_counts = HashMap::new();
    let mut parameters = Vec::new();
    let aggregate_return_type = match &function.return_type {
        cerune_ir::ReturnType::Value(
            ty @ (cerune_ir::Type::Named(_) | cerune_ir::Type::Array { .. }),
        ) => Some(ty),
        cerune_ir::ReturnType::Void
        | cerune_ir::ReturnType::Value(
            cerune_ir::Type::DynamicArray { .. }
            | cerune_ir::Type::String
            | cerune_ir::Type::Bool
            | cerune_ir::Type::Integer(_)
            | cerune_ir::Type::F32
            | cerune_ir::Type::F64,
        ) => None,
    };
    let aggregate_return_pointer = aggregate_return_type.map(|_| {
        parameters.push(Local {
            name: "abi.result".into(),
            ty: Type::Pointer,
        });
        let address = *next_address;
        *next_address += 4;
        address
    });
    let mut aggregate_parameters = Vec::new();
    let borrowed = fixed_borrow_sources(&function.body);
    for parameter in &function.parameters {
        name_counts.insert(parameter.name.clone(), 1);
        match &parameter.ty {
            cerune_ir::Type::DynamicArray { .. }
            | cerune_ir::Type::String
            | cerune_ir::Type::Bool
            | cerune_ir::Type::Integer(_)
            | cerune_ir::Type::F32
            | cerune_ir::Type::F64 => {
                locations.insert(parameter.id, Location::Scalar(parameter.name.clone()));
                parameters.push(Local {
                    name: parameter.name.clone(),
                    ty: scalar_type(&parameter.ty),
                });
            }
            cerune_ir::Type::Named(type_id) => {
                parameters.push(Local {
                    name: parameter.name.clone(),
                    ty: Type::Pointer,
                });
                let source_pointer = *next_address;
                *next_address += 4;
                let destination = *next_address;
                *next_address += type_size(program, &parameter.ty);
                locations.insert(
                    parameter.id,
                    Location::Aggregate {
                        type_id: type_id.0,
                        address: destination,
                    },
                );
                aggregate_parameters.push((
                    parameter.name.clone(),
                    source_pointer,
                    destination,
                    parameter.ty.clone(),
                ));
            }
            cerune_ir::Type::Array { element, length } => {
                parameters.push(Local {
                    name: parameter.name.clone(),
                    ty: Type::Pointer,
                });
                let source_pointer = *next_address;
                *next_address += 4;
                if borrowed.contains(&parameter.id) {
                    *next_address += FIXED_VIEW_HEADER;
                }
                let destination = *next_address;
                *next_address += type_size(program, &parameter.ty);
                locations.insert(
                    parameter.id,
                    Location::Array {
                        element: array_element_type(element),
                        length: *length,
                        address: destination,
                    },
                );
                aggregate_parameters.push((
                    parameter.name.clone(),
                    source_pointer,
                    destination,
                    parameter.ty.clone(),
                ));
            }
        }
    }
    collect_locations(
        &function.body,
        &borrowed,
        program,
        &mut locals,
        &mut locations,
        &mut name_counts,
        next_address,
    );

    let mut context = LoweringContext {
        strings,
        static_address,
        program,
        uses_fixed_field_views,
        locations,
        next_address: *next_address,
        aggregate_return_address: aggregate_return_pointer.map(Address::Indirect),
        control: ControlContext {
            next_loop_id: 0,
            loops: Vec::new(),
        },
    };
    let mut instructions = Vec::new();
    if let Some(pointer) = aggregate_return_pointer {
        instructions.push(Instruction::FrameAddress(pointer));
        instructions.push(Instruction::LocalGet("abi.result".into()));
        instructions.push(Instruction::I32Store { offset: 0 });
    }
    for (name, source_pointer, destination, ty) in aggregate_parameters {
        instructions.push(Instruction::FrameAddress(source_pointer));
        instructions.push(Instruction::LocalGet(name));
        instructions.push(Instruction::I32Store { offset: 0 });
        context.copy_value(
            &ty,
            Address::Indirect(source_pointer),
            Address::Frame(destination),
            &mut instructions,
        );
    }
    context.lower_statements(&function.body, &mut instructions);
    if !matches!(instructions.last(), Some(Instruction::Return(_))) {
        // 全分岐がreturnしても、Wasmの型検証ではifの後は到達可能です。
        // 意味解析済みの値を返す関数に、末尾到達がないことを明示します。
        instructions.push(
            if matches!(function.return_type, cerune_ir::ReturnType::Void) {
                Instruction::Return(None)
            } else {
                Instruction::Unreachable
            },
        );
    }
    Function {
        declaration: function.span,
        frame_size: context.next_address,
        id: function.id.0,
        trace_conditions: crate::ir::traces_source_conditions(function.lowering),
        name: function.name.clone(),
        parameters,
        return_type: match &function.return_type {
            cerune_ir::ReturnType::Void => None,
            cerune_ir::ReturnType::Value(
                ty @ (cerune_ir::Type::DynamicArray { .. }
                | cerune_ir::Type::String
                | cerune_ir::Type::Bool
                | cerune_ir::Type::Integer(_)
                | cerune_ir::Type::F32
                | cerune_ir::Type::F64),
            ) => Some(scalar_type(ty)),
            cerune_ir::ReturnType::Value(
                cerune_ir::Type::Named(_) | cerune_ir::Type::Array { .. },
            ) => None,
        },
        locals,
        instructions,
    }
}

#[derive(Debug, Clone)]
enum Location {
    Scalar(String),
    Aggregate {
        type_id: usize,
        address: usize,
    },
    Array {
        element: ArrayElement,
        length: usize,
        address: usize,
    },
}

#[derive(Debug, Clone)]
enum Value {
    Scalar(Type),
    Aggregate {
        type_id: usize,
        address: Address,
    },
    Array {
        element: ArrayElement,
        length: usize,
        address: Address,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ArrayElement {
    Scalar(Type),
    Named(usize),
    Array {
        element: Box<ArrayElement>,
        length: usize,
    },
}

#[derive(Debug, Clone, Copy)]
enum Address {
    /// 呼出しごとのframe内でlowering時点に決まるoffset。
    Frame(usize),
    /// 指定位置にi32として一時保存した、実行時に決まるアドレス。
    Indirect(usize),
}

struct LoweringContext<'a> {
    strings: &'a mut Vec<(usize, String)>,
    static_address: &'a mut usize,
    program: &'a cerune_ir::Program,
    uses_fixed_field_views: bool,
    locations: HashMap<cerune_ir::BindingId, Location>,
    next_address: usize,
    aggregate_return_address: Option<Address>,
    control: ControlContext,
}

struct ControlContext {
    next_loop_id: usize,
    loops: Vec<LoopTarget>,
}

#[derive(Debug, Clone, Copy)]
struct LoopTarget {
    kind: LoopKind,
    id: usize,
}

impl LoweringContext<'_> {
    fn lower_statements(
        &mut self,
        statements: &[cerune_ir::Statement],
        instructions: &mut Vec<Instruction>,
    ) {
        for statement in statements {
            self.lower_statement(statement, instructions);
        }
    }

    fn lower_statement(
        &mut self,
        statement: &cerune_ir::Statement,
        instructions: &mut Vec<Instruction>,
    ) {
        match &statement.kind {
            cerune_ir::StatementKind::ArrayInitialize { array, value } => {
                let owner = self.allocate(4);
                instructions.push(Instruction::FrameAddress(owner));
                self.lower_expr(array, instructions);
                instructions.push(Instruction::I32Store { offset: 0 });
                let slot = self.allocate(4);
                instructions.push(Instruction::FrameAddress(slot));
                self.emit_address(Address::Indirect(owner), instructions);
                instructions.push(Instruction::ArrayInitAddress);
                instructions.push(Instruction::I32Store { offset: 0 });
                self.assign_address(&value.ty, Address::Indirect(slot), value, instructions);
                self.emit_address(Address::Indirect(owner), instructions);
                instructions.push(Instruction::ArrayInitialized);
            }
            cerune_ir::StatementKind::ArrayOpenSlot { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::ArrayOpenSlot);
            }
            cerune_ir::StatementKind::ArrayRetain { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::ArrayRetain);
            }
            cerune_ir::StatementKind::ArrayFree { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::ArrayFree);
            }
            cerune_ir::StatementKind::ArrayIndexCheck { length, index } => {
                self.lower_expr(length, instructions);
                self.lower_expr(index, instructions);
                instructions.push(Instruction::Located {
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                    instruction: Box::new(Instruction::ArrayIndexCheck),
                });
            }
            cerune_ir::StatementKind::ArrayRangeCheck { length, start, end } => {
                self.lower_expr(length, instructions);
                self.lower_expr(start, instructions);
                self.lower_expr(end, instructions);
                instructions.push(Instruction::Located {
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                    instruction: Box::new(Instruction::ArrayRangeCheck),
                });
            }
            cerune_ir::StatementKind::Binding { id, value, .. } => {
                self.assign_location(self.locations[id].clone(), value, instructions);
            }

            cerune_ir::StatementKind::Assignment { target, value } => {
                if target.projections.is_empty() {
                    self.assign_location(self.locations[&target.id].clone(), value, instructions);
                } else {
                    let mut destination = match self.locations[&target.id].clone() {
                        Location::Array { address, .. } => Address::Frame(address),
                        Location::Scalar(name) => {
                            let slot = self.allocate(4);
                            instructions.push(Instruction::FrameAddress(slot));
                            instructions.push(Instruction::LocalGet(name));
                            instructions.push(Instruction::I32Store { offset: 0 });
                            Address::Frame(slot)
                        }
                        _ => unreachable!("indexed assignment requires an array root"),
                    };
                    for projection in &target.projections {
                        destination = match projection {
                            cerune_ir::AssignmentProjection::Index {
                                index,
                                element,
                                length,
                                span,
                            } => self.lower_checked_array_address(
                                destination,
                                &array_element_type(element),
                                *length,
                                index,
                                Origin {
                                    node_id: statement.id,
                                    span: *span,
                                },
                                instructions,
                            ),
                            cerune_ir::AssignmentProjection::DynamicIndex {
                                index, span, ..
                            } => {
                                let slot = self.allocate(4);
                                instructions.push(Instruction::FrameAddress(slot));
                                self.emit_address(destination, instructions);
                                instructions.push(Instruction::I32Load { offset: 0 });
                                self.lower_expr(index, instructions);
                                instructions.push(Instruction::Located {
                                    origin: Origin {
                                        node_id: statement.id,
                                        span: *span,
                                    },
                                    instruction: Box::new(Instruction::ArrayAddress),
                                });
                                instructions.push(Instruction::I32Store { offset: 0 });
                                Address::Indirect(slot)
                            }
                        };
                    }
                    self.assign_address(&target.ty, destination, value, instructions);
                }
            }

            cerune_ir::StatementKind::StringManage { value, retain } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::StringManage { retain: *retain });
            }
            cerune_ir::StatementKind::Write { value, quoted } => {
                let kind = crate::codegen::display::kind(&value.ty, *quoted);
                self.lower_expr(value, instructions);
                instructions.push(Instruction::Output {
                    kind,
                    newline: false,
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                });
            }
            cerune_ir::StatementKind::FileWriteBytesNew {
                name,
                bytes,
                max_bytes,
            } => {
                self.lower_expr(name, instructions);
                self.lower_expr(bytes, instructions);
                self.lower_expr(max_bytes, instructions);
                instructions.push(Instruction::Located {
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                    instruction: Box::new(Instruction::FileWriteBytesNew),
                });
            }
            cerune_ir::StatementKind::FileWriteNew {
                name,
                text,
                max_bytes,
            } => {
                self.lower_expr(name, instructions);
                self.lower_expr(text, instructions);
                self.lower_expr(max_bytes, instructions);
                instructions.push(Instruction::Located {
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                    instruction: Box::new(Instruction::FileWriteNew),
                });
            }
            cerune_ir::StatementKind::Flush => {
                instructions.push(Instruction::Flush {
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                });
            }
            cerune_ir::StatementKind::Print { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::Output {
                    kind: crate::codegen::display::kind(&value.ty, false),
                    newline: true,
                    origin: Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                });
            }

            cerune_ir::StatementKind::If {
                branch,
                condition,
                then_body,
                else_body,
            } => {
                let Value::Scalar(Type::Bool) = self.lower_expr(condition, instructions) else {
                    unreachable!("semantic analysis requires a bool condition")
                };
                let mut then_instructions = Vec::new();
                let mut else_instructions = Vec::new();
                self.lower_statements(then_body, &mut then_instructions);
                self.lower_statements(else_body, &mut else_instructions);
                instructions.push(Instruction::If {
                    condition: branch.node(condition).map(|node_id| Origin {
                        node_id,
                        span: condition.span,
                    }),
                    then_instructions,
                    else_instructions,
                });
            }

            cerune_ir::StatementKind::While { condition, body } => {
                let id = self.control.next_loop_id;
                self.control.next_loop_id += 1;
                let mut condition_instructions = Vec::new();
                let mut body_instructions = Vec::new();
                let Value::Scalar(Type::Bool) =
                    self.lower_expr(condition, &mut condition_instructions)
                else {
                    unreachable!("semantic analysis requires a bool condition")
                };
                self.control.loops.push(LoopTarget {
                    kind: LoopKind::While,
                    id,
                });
                self.lower_statements(body, &mut body_instructions);
                self.control
                    .loops
                    .pop()
                    .expect("while loop context must exist");
                instructions.push(Instruction::Loop {
                    kind: LoopKind::While,
                    id,
                    condition_instructions,
                    body_instructions,
                    update_instructions: Vec::new(),
                });
            }

            cerune_ir::StatementKind::For {
                initializer,
                condition,
                update,
                body,
            } => {
                self.lower_statement(initializer, instructions);
                let id = self.control.next_loop_id;
                self.control.next_loop_id += 1;
                let mut condition_instructions = Vec::new();
                let mut body_instructions = Vec::new();
                let mut update_instructions = Vec::new();
                let Value::Scalar(Type::Bool) =
                    self.lower_expr(condition, &mut condition_instructions)
                else {
                    unreachable!("semantic analysis requires a bool condition")
                };
                self.control.loops.push(LoopTarget {
                    kind: LoopKind::For,
                    id,
                });
                self.lower_statements(body, &mut body_instructions);
                self.control
                    .loops
                    .pop()
                    .expect("for loop context must exist");
                self.lower_statement(update, &mut update_instructions);
                instructions.push(Instruction::Loop {
                    kind: LoopKind::For,
                    id,
                    condition_instructions,
                    body_instructions,
                    update_instructions,
                });
            }

            cerune_ir::StatementKind::Break => {
                let target = *self
                    .control
                    .loops
                    .last()
                    .expect("semantic analysis rejects break outside a loop");
                instructions.push(Instruction::Break {
                    kind: target.kind,
                    id: target.id,
                });
            }

            cerune_ir::StatementKind::Continue => {
                let target = *self
                    .control
                    .loops
                    .last()
                    .expect("semantic analysis rejects continue outside a loop");
                instructions.push(Instruction::Continue {
                    kind: target.kind,
                    id: target.id,
                });
            }
            cerune_ir::StatementKind::Call {
                function_id,
                arguments,
                ..
            } => {
                self.lower_call(
                    function_id.0,
                    arguments,
                    Origin {
                        node_id: statement.id,
                        span: statement.span,
                    },
                    None,
                    instructions,
                );
            }
            cerune_ir::StatementKind::Return { value } => {
                if let Some(value) = value {
                    match self.lower_expr(value, instructions) {
                        Value::Scalar(_) => {}
                        Value::Aggregate { address, .. } | Value::Array { address, .. } => {
                            let destination = self
                                .aggregate_return_address
                                .expect("aggregate functions have a hidden result address");
                            self.copy_value(&value.ty, address, destination, instructions);
                        }
                    }
                }
                instructions.push(Instruction::Return(Some(Origin {
                    node_id: statement.id,
                    span: statement.span,
                })));
            }
        }
    }

    fn assign_location(
        &mut self,
        destination: Location,
        value: &cerune_ir::Expr,
        instructions: &mut Vec<Instruction>,
    ) {
        match destination {
            Location::Scalar(name) => {
                let Value::Scalar(_) = self.lower_expr(value, instructions) else {
                    unreachable!("semantic analysis keeps assignment types equal")
                };
                instructions.push(Instruction::LocalSet(name));
            }
            Location::Aggregate { type_id, address } => {
                self.assign_address(
                    &cerune_ir::Type::Named(cerune_ir::TypeId(type_id)),
                    Address::Frame(address),
                    value,
                    instructions,
                );
            }
            Location::Array {
                element,
                length,
                address,
            } => {
                let Value::Array {
                    element: source_element,
                    length: source_length,
                    address: source,
                } = self.lower_expr(value, instructions)
                else {
                    unreachable!("semantic analysis keeps assignment types equal")
                };
                debug_assert_eq!(element, source_element);
                debug_assert_eq!(length, source_length);
                self.copy_array(
                    &element,
                    length,
                    source,
                    Address::Frame(address),
                    instructions,
                );
            }
        }
    }

    fn assign_address(
        &mut self,
        ty: &cerune_ir::Type,
        destination: Address,
        value: &cerune_ir::Expr,
        instructions: &mut Vec<Instruction>,
    ) {
        match ty {
            cerune_ir::Type::DynamicArray { .. }
            | cerune_ir::Type::String
            | cerune_ir::Type::Bool
            | cerune_ir::Type::Integer(_)
            | cerune_ir::Type::F32
            | cerune_ir::Type::F64 => {
                self.emit_address(destination, instructions);
                let Value::Scalar(actual) = self.lower_expr(value, instructions) else {
                    unreachable!("semantic analysis keeps assignment types equal")
                };
                instructions.push(store_instruction(actual, 0));
            }
            cerune_ir::Type::Named(type_id) => {
                let Value::Aggregate {
                    type_id: source_type,
                    address: source,
                } = self.lower_expr(value, instructions)
                else {
                    unreachable!("semantic analysis keeps assignment types equal")
                };
                debug_assert_eq!(type_id.0, source_type);
                self.copy_aggregate(type_id.0, source, destination, instructions);
            }
            cerune_ir::Type::Array { element, length } => {
                let Value::Array {
                    element: source_element,
                    length: source_length,
                    address: source,
                } = self.lower_expr(value, instructions)
                else {
                    unreachable!("semantic analysis keeps assignment types equal")
                };
                let element = array_element_type(element);
                debug_assert_eq!(element, source_element);
                debug_assert_eq!(*length, source_length);
                self.copy_array(&element, *length, source, destination, instructions);
            }
        }
    }

    fn lower_checked_array_address(
        &mut self,
        base: Address,
        element: &ArrayElement,
        length: usize,
        index: &cerune_ir::Expr,
        origin: Origin,
        instructions: &mut Vec<Instruction>,
    ) -> Address {
        let index_address = self.allocate(8);
        instructions.push(Instruction::FrameAddress(index_address));
        let Value::Scalar(Type::I64) = self.lower_expr(index, instructions) else {
            unreachable!("array index must be i64")
        };
        instructions.push(Instruction::I64Store { offset: 0 });

        instructions.push(Instruction::FrameAddress(index_address));
        instructions.push(Instruction::I64Load { offset: 0 });
        instructions.push(Instruction::I64Const(0));
        instructions.push(Instruction::I64LtS);
        instructions.push(Instruction::If {
            condition: None,
            then_instructions: vec![array_failure(origin)],
            else_instructions: Vec::new(),
        });
        instructions.push(Instruction::FrameAddress(index_address));
        instructions.push(Instruction::I64Load { offset: 0 });
        instructions.push(Instruction::I64Const(length as i64));
        instructions.push(Instruction::I64GeS);
        instructions.push(Instruction::If {
            condition: None,
            then_instructions: vec![array_failure(origin)],
            else_instructions: Vec::new(),
        });

        let result_address = self.allocate(4);
        instructions.push(Instruction::FrameAddress(result_address));
        self.emit_indexed_address(
            base,
            index_address,
            array_element_size(self.program, element),
            instructions,
        );
        instructions.push(Instruction::I32Store { offset: 0 });
        Address::Indirect(result_address)
    }

    fn lower_expr(&mut self, expr: &cerune_ir::Expr, instructions: &mut Vec<Instruction>) -> Value {
        let value = self.lower_expr_unchecked(expr, instructions);
        if let Some(ty) = super::super::integer_range_check(expr) {
            let failure = match expr.kind {
                cerune_ir::ExprKind::ConvertInteger { .. } => {
                    FailureCode::IntegerConversionOutOfRange
                }
                cerune_ir::ExprKind::Binary {
                    op: cerune_ir::BinaryOp::Divide,
                    ..
                } => FailureCode::DivisionOverflow,
                _ => FailureCode::IntegerOverflow,
            };
            instructions.push(Instruction::CheckIntegerRange { ty, failure }.at(expr));
        }
        value
    }

    fn lower_expr_unchecked(
        &mut self,
        expr: &cerune_ir::Expr,
        instructions: &mut Vec<Instruction>,
    ) -> Value {
        if let Some((value, conversion)) = crate::codegen::u64_integer_conversion(expr) {
            self.lower_expr(value, instructions);
            instructions.push(Instruction::ConvertNumeric { conversion }.at(expr));
            return Value::Scalar(Type::I64);
        }
        match &expr.kind {
            cerune_ir::ExprKind::ArgumentCount => {
                instructions.push(Instruction::ArgumentCount.at(expr));
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::ArgumentGet { index } => {
                self.lower_expr(index, instructions);
                instructions.push(Instruction::ArgumentGet.at(expr));
                Value::Scalar(Type::String)
            }
            cerune_ir::ExprKind::ArrayCopy { .. }
            | cerune_ir::ExprKind::BorrowedLength { .. }
            | cerune_ir::ExprKind::ArrayRepeat { .. }
            | cerune_ir::ExprKind::ArrayTryPush { .. }
            | cerune_ir::ExprKind::ArrayAppend { .. } => {
                unreachable!("array copies are expanded in common IR")
            }
            cerune_ir::ExprKind::ArrayReserve {
                array,
                total: length,
                element_width,
            } => {
                let cerune_ir::Type::DynamicArray { element } = &expr.ty else {
                    unreachable!()
                };
                self.lower_expr(array, instructions);
                self.lower_expr(length, instructions);
                instructions.push(
                    Instruction::ArrayReserve {
                        width: *element_width,
                        stride: type_size(self.program, element),
                    }
                    .at(expr),
                );
                Value::Scalar(Type::DynamicArray)
            }
            cerune_ir::ExprKind::ArrayAllocate {
                length,
                element_width,
            } => {
                let cerune_ir::Type::DynamicArray { element } = &expr.ty else {
                    unreachable!()
                };
                self.lower_expr(length, instructions);
                instructions.push(
                    Instruction::ArrayAllocate {
                        width: *element_width,
                        stride: type_size(self.program, element),
                    }
                    .at(expr),
                );
                Value::Scalar(Type::DynamicArray)
            }
            cerune_ir::ExprKind::ArrayCapacity { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::ArrayCapacity);
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::ArrayReleaseOwner { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::ArrayReleaseOwner);
                Value::Scalar(Type::Bool)
            }
            cerune_ir::ExprKind::Let { .. } | cerune_ir::ExprKind::Conditional { .. } => {
                unreachable!("match expressions are lowered before code generation")
            }
            cerune_ir::ExprKind::Constant { value, .. } => self.lower_expr(value, instructions),
            cerune_ir::ExprKind::ArrayLength { value } => {
                self.lower_expr(value, instructions);
                match &value.ty {
                    cerune_ir::Type::Array { length, .. } => {
                        instructions.push(Instruction::I64Const(*length as i64))
                    }
                    cerune_ir::Type::DynamicArray { .. } => {
                        instructions.push(Instruction::ArrayLength)
                    }
                    _ => unreachable!(),
                }
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::StringConcat { left, right } => {
                self.lower_expr(left, instructions);
                self.lower_expr(right, instructions);
                instructions.push(Instruction::StringConcat.at(expr));
                Value::Scalar(Type::String)
            }
            cerune_ir::ExprKind::StringFromUtf8Bytes { bytes, start, end } => {
                self.lower_expr(bytes, instructions);
                self.lower_expr(start, instructions);
                self.lower_expr(end, instructions);
                instructions.push(Instruction::StringFromUtf8Bytes.at(expr));
                Value::Scalar(Type::String)
            }
            cerune_ir::ExprKind::MonotonicNs => {
                instructions.push(Instruction::MonotonicNs.at(expr));
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::Task { .. } => unreachable!("tasks rejected before lowering"),
            cerune_ir::ExprKind::FfiCall { .. } => unreachable!("FFI rejected before lowering"),
            cerune_ir::ExprKind::Tcp {
                operation,
                arguments,
            } => {
                for argument in arguments {
                    self.lower_expr(argument, instructions);
                }
                let cerune_ir::Type::Named(outcome) = expr.ty else {
                    unreachable!()
                };
                let destination = self.allocate(type_size(self.program, &expr.ty));
                instructions.push(Instruction::FrameAddress(destination));
                instructions.push(
                    Instruction::Tcp {
                        operation: *operation,
                        outcome: outcome.0,
                    }
                    .at(expr),
                );
                Value::Aggregate {
                    type_id: outcome.0,
                    address: Address::Frame(destination),
                }
            }
            cerune_ir::ExprKind::DatabaseRun { request }
            | cerune_ir::ExprKind::ProcessRun { request } => {
                let Value::Aggregate {
                    type_id: request_id,
                    address,
                } = self.lower_expr(request, instructions)
                else {
                    unreachable!()
                };
                let cerune_ir::Type::Named(outcome) = expr.ty else {
                    unreachable!()
                };
                let destination = self.allocate(type_size(self.program, &expr.ty));
                self.emit_address(address, instructions);
                instructions.push(Instruction::FrameAddress(destination));
                instructions.push(
                    (if matches!(expr.kind, cerune_ir::ExprKind::DatabaseRun { .. }) {
                        Instruction::DatabaseRun {
                            request: request_id,
                            outcome: outcome.0,
                        }
                    } else {
                        Instruction::ProcessRun {
                            request: request_id,
                            outcome: outcome.0,
                        }
                    })
                    .at(expr),
                );
                Value::Aggregate {
                    type_id: outcome.0,
                    address: Address::Frame(destination),
                }
            }
            cerune_ir::ExprKind::FileReadBytes { name, max_bytes } => {
                self.lower_expr(name, instructions);
                self.lower_expr(max_bytes, instructions);
                instructions.push(Instruction::FileReadBytes.at(expr));
                Value::Scalar(Type::DynamicArray)
            }
            cerune_ir::ExprKind::FileReadText { name, max_bytes } => {
                self.lower_expr(name, instructions);
                self.lower_expr(max_bytes, instructions);
                instructions.push(Instruction::FileReadText.at(expr));
                Value::Scalar(Type::String)
            }
            cerune_ir::ExprKind::ReadLine { max_bytes } => {
                self.lower_expr(max_bytes, instructions);
                instructions.push(Instruction::ReadLine.at(expr));
                Value::Scalar(Type::String)
            }
            cerune_ir::ExprKind::StringByteAt { value, index } => {
                self.lower_expr(value, instructions);
                self.lower_expr(index, instructions);
                instructions.push(Instruction::StringByteAt.at(expr));
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::StringByteLength { value } => {
                self.lower_expr(value, instructions);
                instructions.push(Instruction::I64Load { offset: 0 });
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::String(value) => {
                let address = *self.static_address;
                *self.static_address += 8 + value.len();
                self.strings.push((address, value.clone()));
                instructions.push(Instruction::I32Const(address as i32));
                Value::Scalar(Type::String)
            }
            cerune_ir::ExprKind::ConvertNumeric {
                value,
                from,
                to,
                mode,
                ..
            } => {
                self.lower_expr(value, instructions);
                if from != to {
                    instructions.push(
                        Instruction::ConvertNumeric {
                            conversion: crate::codegen::NumericConversion {
                                mode: *mode,
                                from: *from,
                                to: *to,
                            },
                        }
                        .at(expr),
                    );
                }
                Value::Scalar(scalar_type(&expr.ty))
            }
            cerune_ir::ExprKind::ConvertInteger { value, .. } => {
                self.lower_expr(value, instructions)
            }
            cerune_ir::ExprKind::Boolean(value) => {
                instructions.push(Instruction::I32Const(i32::from(*value)));
                Value::Scalar(Type::Bool)
            }
            cerune_ir::ExprKind::Integer(value) => {
                instructions.push(Instruction::I64Const(*value as i64));
                Value::Scalar(Type::I64)
            }
            cerune_ir::ExprKind::Float { text } => {
                let ty = scalar_type(&expr.ty);
                match ty {
                    Type::F32 => instructions.push(Instruction::F32Const(text.clone())),
                    Type::F64 => instructions.push(Instruction::F64Const(text.clone())),
                    Type::DynamicArray | Type::String | Type::Bool | Type::I64 | Type::Pointer => {
                        unreachable!("a float literal has a float type")
                    }
                }
                Value::Scalar(ty)
            }
            cerune_ir::ExprKind::BorrowFixed {
                id, length, path, ..
            } => {
                let cerune_ir::Type::DynamicArray { element } = &expr.ty else {
                    unreachable!()
                };
                let (header, data) = match &self.locations[id] {
                    Location::Array { address, .. } => (address - FIXED_VIEW_HEADER, *address),
                    Location::Aggregate { address, .. } => {
                        // A record stores the preceding fields right up to the array.
                        let data = path.iter().fold(*address, |base, field| {
                            base + field_offset(self.program, field.type_id.0, field.field_id.0)
                        });
                        (self.allocate(FIXED_VIEW_HEADER), data)
                    }
                    Location::Scalar(_) => unreachable!(),
                };
                if self.uses_fixed_field_views {
                    // Reset this word for whole arrays too, since frames can be reused.
                    let delta = data.wrapping_sub(header + FIXED_VIEW_HEADER) as i32;
                    instructions.push(Instruction::FrameAddress(header));
                    instructions.push(Instruction::I32Const(delta));
                    instructions.push(Instruction::I32Store { offset: 4 });
                }
                let stride = type_size(self.program, element) as i64;
                let length = *length as i64;
                for (offset, value) in [
                    (8, 1),
                    (16, length),
                    (24, length),
                    (32, 0),
                    (40, stride),
                    (56, length),
                ] {
                    instructions.push(Instruction::FrameAddress(header));
                    instructions.push(Instruction::I64Const(value));
                    instructions.push(Instruction::I64Store { offset });
                }
                instructions.push(Instruction::FrameAddress(header));
                Value::Scalar(Type::DynamicArray)
            }
            cerune_ir::ExprKind::Variable { id, .. } => match &self.locations[id] {
                Location::Scalar(name) => {
                    instructions.push(Instruction::LocalGet(name.clone()));
                    Value::Scalar(scalar_type(&expr.ty))
                }
                Location::Aggregate { type_id, address } => Value::Aggregate {
                    type_id: *type_id,
                    address: Address::Frame(*address),
                },
                Location::Array {
                    element,
                    length,
                    address,
                } => Value::Array {
                    element: element.clone(),
                    length: *length,
                    address: Address::Frame(*address),
                },
            },
            cerune_ir::ExprKind::Construct {
                type_id,
                base,
                fields,
                ..
            } => {
                let address = self.allocate(type_size(self.program, &expr.ty));
                if let Some(base) = base {
                    let Value::Aggregate {
                        address: source, ..
                    } = self.lower_expr(base, instructions)
                    else {
                        unreachable!("update base has the same aggregate type")
                    };
                    self.copy_aggregate(type_id.0, source, Address::Frame(address), instructions);
                }
                for field in fields {
                    let field_definition =
                        &self.program.type_definitions[type_id.0].fields[field.id.0];
                    let destination = address + field_offset(self.program, type_id.0, field.id.0);
                    match &field_definition.ty {
                        cerune_ir::Type::Named(nested) => {
                            let Value::Aggregate {
                                type_id: source_type,
                                address: source,
                            } = self.lower_expr(&field.value, instructions)
                            else {
                                unreachable!("semantic analysis keeps field types equal")
                            };
                            debug_assert_eq!(source_type, nested.0);
                            self.copy_aggregate(
                                nested.0,
                                source,
                                Address::Frame(destination),
                                instructions,
                            );
                        }
                        cerune_ir::Type::Array { element, length } => {
                            let Value::Array {
                                element: actual_element,
                                length: actual_length,
                                address: source,
                            } = self.lower_expr(&field.value, instructions)
                            else {
                                unreachable!("semantic analysis keeps field types equal")
                            };
                            let element = array_element_type(element);
                            debug_assert_eq!(element, actual_element);
                            debug_assert_eq!(*length, actual_length);
                            self.copy_array(
                                &element,
                                *length,
                                source,
                                Address::Frame(destination),
                                instructions,
                            );
                        }
                        scalar => {
                            instructions.push(Instruction::FrameAddress(destination));
                            let Value::Scalar(actual) = self.lower_expr(&field.value, instructions)
                            else {
                                unreachable!("semantic analysis keeps field types equal")
                            };
                            debug_assert_eq!(actual, scalar_type(scalar));
                            instructions.push(store_instruction(actual, 0));
                        }
                    }
                }
                Value::Aggregate {
                    type_id: type_id.0,
                    address: Address::Frame(address),
                }
            }
            cerune_ir::ExprKind::FieldAccess {
                type_id,
                field_id,
                base,
                ..
            } => {
                let Value::Aggregate { address, .. } = self.lower_expr(base, instructions) else {
                    unreachable!("semantic analysis requires an aggregate field base")
                };
                let address = self.offset_address(
                    address,
                    field_offset(self.program, type_id.0, field_id.0),
                    instructions,
                );
                match &expr.ty {
                    cerune_ir::Type::Named(nested) => Value::Aggregate {
                        type_id: nested.0,
                        address,
                    },
                    cerune_ir::Type::Array { element, length } => Value::Array {
                        element: array_element_type(element),
                        length: *length,
                        address,
                    },
                    scalar => {
                        self.emit_address(address, instructions);
                        let ty = scalar_type(scalar);
                        instructions.push(load_instruction(ty, 0));
                        Value::Scalar(ty)
                    }
                }
            }
            cerune_ir::ExprKind::Array(values) => {
                let cerune_ir::Type::Array { element, length } = &expr.ty else {
                    unreachable!("array expression must have an array type")
                };
                let address = self.allocate(type_size(self.program, &expr.ty));
                let element = array_element_type(element);
                let stride = array_element_size(self.program, &element);
                for (index, value) in values.iter().enumerate() {
                    let destination = Address::Frame(address + index * stride);
                    match &element {
                        ArrayElement::Scalar(expected) => {
                            self.emit_address(destination, instructions);
                            let Value::Scalar(actual) = self.lower_expr(value, instructions) else {
                                unreachable!("semantic analysis keeps array element types equal")
                            };
                            debug_assert_eq!(*expected, actual);
                            instructions.push(store_instruction(actual, 0));
                        }
                        ArrayElement::Named(expected) => {
                            let Value::Aggregate {
                                type_id,
                                address: source,
                            } = self.lower_expr(value, instructions)
                            else {
                                unreachable!("semantic analysis keeps array element types equal")
                            };
                            debug_assert_eq!(*expected, type_id);
                            self.copy_aggregate(type_id, source, destination, instructions);
                        }
                        ArrayElement::Array {
                            element: expected_element,
                            length: expected_length,
                        } => {
                            let Value::Array {
                                element,
                                length,
                                address: source,
                            } = self.lower_expr(value, instructions)
                            else {
                                unreachable!("semantic analysis keeps array element types equal")
                            };
                            debug_assert_eq!(**expected_element, element);
                            debug_assert_eq!(*expected_length, length);
                            self.copy_array(
                                expected_element,
                                *expected_length,
                                source,
                                destination,
                                instructions,
                            );
                        }
                    }
                }
                Value::Array {
                    element,
                    length: *length,
                    address: Address::Frame(address),
                }
            }
            cerune_ir::ExprKind::Index { base, index } => {
                if let cerune_ir::Type::DynamicArray { element } = &base.ty {
                    let slot = self.allocate(4);
                    instructions.push(Instruction::FrameAddress(slot));
                    self.lower_expr(base, instructions);
                    self.lower_expr(index, instructions);
                    instructions.push(Instruction::ArrayAddress.at(expr));
                    instructions.push(Instruction::I32Store { offset: 0 });
                    let address = Address::Indirect(slot);
                    return match &**element {
                        cerune_ir::Type::Named(id) => Value::Aggregate {
                            type_id: id.0,
                            address,
                        },
                        cerune_ir::Type::Array { element, length } => Value::Array {
                            element: array_element_type(element),
                            length: *length,
                            address,
                        },
                        scalar => {
                            self.emit_address(address, instructions);
                            let ty = scalar_type(scalar);
                            instructions.push(load_instruction(ty, 0));
                            Value::Scalar(ty)
                        }
                    };
                }
                let Value::Array {
                    element,
                    length,
                    address,
                } = self.lower_expr(base, instructions)
                else {
                    unreachable!("indexed expression must have an array base")
                };

                // 添字を一度だけ評価し、検査とアドレス計算で同じ値を使います。
                let index_address = self.allocate(8);
                instructions.push(Instruction::FrameAddress(index_address));
                let Value::Scalar(Type::I64) = self.lower_expr(index, instructions) else {
                    unreachable!("array index must be i64")
                };
                instructions.push(Instruction::I64Store { offset: 0 });

                instructions.push(Instruction::FrameAddress(index_address));
                instructions.push(Instruction::I64Load { offset: 0 });
                instructions.push(Instruction::I64Const(0));
                instructions.push(Instruction::I64LtS);
                instructions.push(Instruction::If {
                    condition: None,
                    then_instructions: vec![array_failure(Origin {
                        node_id: expr.id,
                        span: expr.span,
                    })],
                    else_instructions: Vec::new(),
                });

                instructions.push(Instruction::FrameAddress(index_address));
                instructions.push(Instruction::I64Load { offset: 0 });
                instructions.push(Instruction::I64Const(length as i64));
                instructions.push(Instruction::I64GeS);
                instructions.push(Instruction::If {
                    condition: None,
                    then_instructions: vec![array_failure(Origin {
                        node_id: expr.id,
                        span: expr.span,
                    })],
                    else_instructions: Vec::new(),
                });

                match &element {
                    ArrayElement::Scalar(ty) => {
                        self.emit_indexed_address(
                            address,
                            index_address,
                            array_element_size(self.program, &element),
                            instructions,
                        );
                        instructions.push(load_instruction(*ty, 0));
                        Value::Scalar(*ty)
                    }
                    ArrayElement::Named(type_id) => {
                        let result_address = self.allocate(4);
                        instructions.push(Instruction::FrameAddress(result_address));
                        self.emit_indexed_address(
                            address,
                            index_address,
                            array_element_size(self.program, &element),
                            instructions,
                        );
                        instructions.push(Instruction::I32Store { offset: 0 });
                        Value::Aggregate {
                            type_id: *type_id,
                            address: Address::Indirect(result_address),
                        }
                    }
                    ArrayElement::Array {
                        element: nested_element,
                        length: nested_length,
                    } => {
                        let result_address = self.allocate(4);
                        instructions.push(Instruction::FrameAddress(result_address));
                        self.emit_indexed_address(
                            address,
                            index_address,
                            array_element_size(self.program, &element),
                            instructions,
                        );
                        instructions.push(Instruction::I32Store { offset: 0 });
                        Value::Array {
                            element: (**nested_element).clone(),
                            length: *nested_length,
                            address: Address::Indirect(result_address),
                        }
                    }
                }
            }
            cerune_ir::ExprKind::Unary { op, value } => {
                let ty = scalar_type(&expr.ty);
                match (*op, ty) {
                    (cerune_ir::UnaryOp::BitNot, Type::I64) => {
                        self.lower_expr(value, instructions);
                        instructions.push(Instruction::I64Const(crate::codegen::complement_mask(
                            &expr.ty,
                        )));
                        instructions.push(
                            Instruction::IntegerBinary {
                                op: crate::codegen::IntegerBinaryOp::BitXor,
                                ty: crate::codegen::integer_type(&expr.ty),
                            }
                            .at(expr),
                        );
                    }
                    (cerune_ir::UnaryOp::Negate, Type::I64) => {
                        instructions.push(Instruction::I64Const(0));
                        self.lower_expr(value, instructions);
                        instructions.push(Instruction::CheckedI64Sub.at(expr));
                    }
                    (cerune_ir::UnaryOp::Negate, Type::F32) => {
                        self.lower_expr(value, instructions);
                        instructions.push(Instruction::F32Neg)
                    }
                    (cerune_ir::UnaryOp::Negate, Type::F64) => {
                        self.lower_expr(value, instructions);
                        instructions.push(Instruction::F64Neg)
                    }
                    (cerune_ir::UnaryOp::Not, Type::Bool) => {
                        self.lower_expr(value, instructions);
                        instructions.push(Instruction::I32Eqz)
                    }
                    _ => unreachable!("semantic analysis rejects invalid unary operands"),
                }
                Value::Scalar(ty)
            }
            cerune_ir::ExprKind::Logical { op, left, right } => {
                self.lower_expr(left, instructions);
                let mut rhs = Vec::new();
                self.lower_expr(right, &mut rhs);
                let (then_instructions, else_instructions) = match op {
                    cerune_ir::LogicalOp::And => (rhs, vec![Instruction::I32Const(0)]),
                    cerune_ir::LogicalOp::Or => (vec![Instruction::I32Const(1)], rhs),
                };
                instructions.push(Instruction::IfBool {
                    then_instructions,
                    else_instructions,
                });
                Value::Scalar(Type::Bool)
            }
            cerune_ir::ExprKind::Binary { op, left, right } => {
                let Value::Scalar(left_ty) = self.lower_expr(left, instructions) else {
                    unreachable!("semantic analysis rejects aggregate binary operands")
                };
                let Value::Scalar(right_ty) = self.lower_expr(right, instructions) else {
                    unreachable!("semantic analysis rejects aggregate binary operands")
                };
                debug_assert_eq!(left_ty, right_ty);
                if let Some(op) = crate::codegen::integer_binary_op(*op, &left.ty) {
                    instructions.push(
                        Instruction::IntegerBinary {
                            op,
                            ty: crate::codegen::integer_type(&expr.ty),
                        }
                        .at(expr),
                    );
                } else {
                    let instruction = lower_binary(*op, left.ty.clone());
                    instructions.push(
                        if matches!(
                            instruction,
                            Instruction::CheckedI64Add
                                | Instruction::CheckedI64Sub
                                | Instruction::CheckedI64Mul
                                | Instruction::CheckedI64DivS
                        ) {
                            instruction.at(expr)
                        } else {
                            instruction
                        },
                    );
                }
                Value::Scalar(scalar_type(&expr.ty))
            }
            cerune_ir::ExprKind::Call {
                function_id,
                arguments,
                ..
            } => self
                .lower_call(
                    function_id.0,
                    arguments,
                    Origin {
                        node_id: expr.id,
                        span: expr.span,
                    },
                    Some(&expr.ty),
                    instructions,
                )
                .expect("call expressions produce a value"),
        }
    }

    fn lower_call(
        &mut self,
        function_id: usize,
        arguments: &[cerune_ir::Expr],
        origin: Origin,
        result_type: Option<&cerune_ir::Type>,
        instructions: &mut Vec<Instruction>,
    ) -> Option<Value> {
        let aggregate_result = result_type.and_then(|ty| match ty {
            cerune_ir::Type::DynamicArray { .. } => None,
            cerune_ir::Type::Named(_) | cerune_ir::Type::Array { .. } => {
                let address = self.allocate(type_size(self.program, ty));
                instructions.push(Instruction::FrameAddress(address));
                Some((ty, address))
            }
            cerune_ir::Type::String
            | cerune_ir::Type::Bool
            | cerune_ir::Type::Integer(_)
            | cerune_ir::Type::F32
            | cerune_ir::Type::F64 => None,
        });

        for argument in arguments {
            match self.lower_expr(argument, instructions) {
                Value::Scalar(_) => {}
                Value::Aggregate { address, .. } | Value::Array { address, .. } => {
                    self.emit_address(address, instructions);
                }
            }
        }
        instructions.push(Instruction::Call {
            function_id,
            origin,
        });

        if let Some((ty, address)) = aggregate_result {
            return Some(match ty {
                cerune_ir::Type::Named(type_id) => Value::Aggregate {
                    type_id: type_id.0,
                    address: Address::Frame(address),
                },
                cerune_ir::Type::Array { element, length } => Value::Array {
                    element: array_element_type(element),
                    length: *length,
                    address: Address::Frame(address),
                },
                cerune_ir::Type::DynamicArray { .. }
                | cerune_ir::Type::String
                | cerune_ir::Type::Bool
                | cerune_ir::Type::Integer(_)
                | cerune_ir::Type::F32
                | cerune_ir::Type::F64 => unreachable!("aggregate result type is checked above"),
            });
        }

        result_type.map(|ty| Value::Scalar(scalar_type(ty)))
    }

    fn copy_value(
        &mut self,
        ty: &cerune_ir::Type,
        source: Address,
        destination: Address,
        instructions: &mut Vec<Instruction>,
    ) {
        match ty {
            cerune_ir::Type::Named(type_id) => {
                self.copy_aggregate(type_id.0, source, destination, instructions)
            }
            cerune_ir::Type::Array { element, length } => self.copy_array(
                &array_element_type(element),
                *length,
                source,
                destination,
                instructions,
            ),
            scalar => {
                let ty = scalar_type(scalar);
                self.emit_address(destination, instructions);
                self.emit_address(source, instructions);
                instructions.push(load_instruction(ty, 0));
                instructions.push(store_instruction(ty, 0));
            }
        }
    }

    fn copy_aggregate(
        &mut self,
        type_id: usize,
        source: Address,
        destination: Address,
        instructions: &mut Vec<Instruction>,
    ) {
        for (field_id, field) in self.program.type_definitions[type_id]
            .fields
            .iter()
            .enumerate()
        {
            let offset = field_offset(self.program, type_id, field_id);
            let source = self.offset_address(source, offset, instructions);
            let destination = self.offset_address(destination, offset, instructions);
            match &field.ty {
                cerune_ir::Type::Named(nested) => {
                    self.copy_aggregate(nested.0, source, destination, instructions)
                }
                cerune_ir::Type::Array { element, length } => self.copy_array(
                    &array_element_type(element),
                    *length,
                    source,
                    destination,
                    instructions,
                ),
                scalar => {
                    let ty = scalar_type(scalar);
                    self.emit_address(destination, instructions);
                    self.emit_address(source, instructions);
                    instructions.push(load_instruction(ty, 0));
                    instructions.push(store_instruction(ty, 0));
                }
            }
        }
    }

    fn copy_array(
        &mut self,
        element: &ArrayElement,
        length: usize,
        source: Address,
        destination: Address,
        instructions: &mut Vec<Instruction>,
    ) {
        let stride = array_element_size(self.program, element);
        for index in 0..length {
            let offset = index * stride;
            let source = self.offset_address(source, offset, instructions);
            let destination = self.offset_address(destination, offset, instructions);
            match element {
                ArrayElement::Scalar(ty) => {
                    self.emit_address(destination, instructions);
                    self.emit_address(source, instructions);
                    instructions.push(load_instruction(*ty, 0));
                    instructions.push(store_instruction(*ty, 0));
                }
                ArrayElement::Named(type_id) => {
                    self.copy_aggregate(*type_id, source, destination, instructions)
                }
                ArrayElement::Array { element, length } => {
                    self.copy_array(element, *length, source, destination, instructions)
                }
            }
        }
    }

    fn emit_address(&self, address: Address, instructions: &mut Vec<Instruction>) {
        match address {
            Address::Frame(address) => instructions.push(Instruction::FrameAddress(address)),
            Address::Indirect(address) => {
                instructions.push(Instruction::FrameAddress(address));
                instructions.push(Instruction::I32Load { offset: 0 });
            }
        }
    }

    fn offset_address(
        &mut self,
        address: Address,
        offset: usize,
        instructions: &mut Vec<Instruction>,
    ) -> Address {
        if offset == 0 {
            return address;
        }
        match address {
            Address::Frame(address) => Address::Frame(address + offset),
            Address::Indirect(_) => {
                let result = self.allocate(4);
                instructions.push(Instruction::FrameAddress(result));
                self.emit_address(address, instructions);
                instructions.push(Instruction::I32Const(offset as i32));
                instructions.push(Instruction::I32Add);
                instructions.push(Instruction::I32Store { offset: 0 });
                Address::Indirect(result)
            }
        }
    }

    fn emit_indexed_address(
        &self,
        base: Address,
        index_address: usize,
        stride: usize,
        instructions: &mut Vec<Instruction>,
    ) {
        self.emit_address(base, instructions);
        instructions.push(Instruction::FrameAddress(index_address));
        instructions.push(Instruction::I64Load { offset: 0 });
        instructions.push(Instruction::I32WrapI64);
        instructions.push(Instruction::I32Const(stride as i32));
        instructions.push(Instruction::I32Mul);
        instructions.push(Instruction::I32Add);
    }

    fn allocate(&mut self, size: usize) -> usize {
        let address = self.next_address;
        self.next_address += size;
        address
    }
}

fn array_failure(origin: Origin) -> Instruction {
    Instruction::Failure(RuntimeFailure {
        code: FailureCode::ArrayIndexOutOfBounds,
        node_id: origin.node_id,
        span: origin.span,
    })
}

// Whole arrays keep the header immediately before the elements. Record
// fields get a separate header at the borrow site.
const FIXED_VIEW_HEADER: usize = 64;
fn fixed_borrow_sources(body: &[cerune_ir::Statement]) -> HashSet<cerune_ir::BindingId> {
    let mut sources = HashSet::new();
    cerune_ir::visit_body(
        body,
        &mut |expr| {
            if let cerune_ir::ExprKind::BorrowFixed { id, path, .. } = &expr.kind
                && path.is_empty()
            {
                sources.insert(*id);
            }
        },
        &mut |_| {},
    );
    sources
}

fn collect_locations(
    statements: &[cerune_ir::Statement],
    borrowed: &HashSet<cerune_ir::BindingId>,
    program: &cerune_ir::Program,
    locals: &mut Vec<Local>,
    locations: &mut HashMap<cerune_ir::BindingId, Location>,
    name_counts: &mut HashMap<String, usize>,
    next_address: &mut usize,
) {
    for statement in statements {
        match &statement.kind {
            cerune_ir::StatementKind::ArrayInitialize { .. }
            | cerune_ir::StatementKind::ArrayOpenSlot { .. }
            | cerune_ir::StatementKind::ArrayRetain { .. }
            | cerune_ir::StatementKind::ArrayFree { .. }
            | cerune_ir::StatementKind::ArrayIndexCheck { .. }
            | cerune_ir::StatementKind::ArrayRangeCheck { .. } => {}
            cerune_ir::StatementKind::Binding { id, name, ty, .. } => match ty {
                cerune_ir::Type::Named(type_id) => {
                    let address = *next_address;
                    *next_address += type_size(program, ty);
                    locations.insert(
                        *id,
                        Location::Aggregate {
                            type_id: type_id.0,
                            address,
                        },
                    );
                }
                cerune_ir::Type::Array { element, length } => {
                    if borrowed.contains(id) {
                        *next_address += FIXED_VIEW_HEADER;
                    }
                    let address = *next_address;
                    *next_address += type_size(program, ty);
                    locations.insert(
                        *id,
                        Location::Array {
                            element: array_element_type(element),
                            length: *length,
                            address,
                        },
                    );
                }
                scalar => {
                    let count = name_counts.entry(name.clone()).or_default();
                    let lowered_name = if *count == 0 {
                        name.clone()
                    } else {
                        format!("{name}_{}", id.0)
                    };
                    *count += 1;
                    locals.push(Local {
                        name: lowered_name.clone(),
                        ty: scalar_type(scalar),
                    });
                    locations.insert(*id, Location::Scalar(lowered_name));
                }
            },
            cerune_ir::StatementKind::If {
                then_body,
                else_body,
                ..
            } => {
                collect_locations(
                    then_body,
                    borrowed,
                    program,
                    locals,
                    locations,
                    name_counts,
                    next_address,
                );
                collect_locations(
                    else_body,
                    borrowed,
                    program,
                    locals,
                    locations,
                    name_counts,
                    next_address,
                );
            }
            cerune_ir::StatementKind::While { body, .. } => collect_locations(
                body,
                borrowed,
                program,
                locals,
                locations,
                name_counts,
                next_address,
            ),
            cerune_ir::StatementKind::For {
                initializer,
                update,
                body,
                ..
            } => {
                collect_locations(
                    std::slice::from_ref(initializer),
                    borrowed,
                    program,
                    locals,
                    locations,
                    name_counts,
                    next_address,
                );
                collect_locations(
                    std::slice::from_ref(update),
                    borrowed,
                    program,
                    locals,
                    locations,
                    name_counts,
                    next_address,
                );
                collect_locations(
                    body,
                    borrowed,
                    program,
                    locals,
                    locations,
                    name_counts,
                    next_address,
                );
            }
            cerune_ir::StatementKind::Assignment { .. }
            | cerune_ir::StatementKind::StringManage { .. }
            | cerune_ir::StatementKind::Write { .. }
            | cerune_ir::StatementKind::FileWriteBytesNew { .. }
            | cerune_ir::StatementKind::FileWriteNew { .. }
            | cerune_ir::StatementKind::Flush
            | cerune_ir::StatementKind::Print { .. }
            | cerune_ir::StatementKind::Call { .. }
            | cerune_ir::StatementKind::Return { .. }
            | cerune_ir::StatementKind::Break
            | cerune_ir::StatementKind::Continue => {}
        }
    }
}

fn type_size(program: &cerune_ir::Program, ty: &cerune_ir::Type) -> usize {
    match ty {
        cerune_ir::Type::DynamicArray { .. }
        | cerune_ir::Type::String
        | cerune_ir::Type::Bool
        | cerune_ir::Type::Integer(_)
        | cerune_ir::Type::F32
        | cerune_ir::Type::F64 => 8,
        cerune_ir::Type::Named(id) => program.type_definitions[id.0]
            .fields
            .iter()
            .map(|field| type_size(program, &field.ty))
            .sum(),
        cerune_ir::Type::Array { element, length } => type_size(program, element) * length,
    }
}

fn field_offset(program: &cerune_ir::Program, type_id: usize, field_id: usize) -> usize {
    program.type_definitions[type_id].fields[..field_id]
        .iter()
        .map(|field| type_size(program, &field.ty))
        .sum()
}

fn scalar_type(ty: &cerune_ir::Type) -> Type {
    match ty {
        cerune_ir::Type::DynamicArray { .. } => Type::DynamicArray,
        cerune_ir::Type::String => Type::String,
        cerune_ir::Type::Bool => Type::Bool,
        cerune_ir::Type::Integer(_) => Type::I64,
        cerune_ir::Type::F32 => Type::F32,
        cerune_ir::Type::F64 => Type::F64,
        cerune_ir::Type::Named(_) | cerune_ir::Type::Array { .. } => {
            unreachable!("expected a scalar type")
        }
    }
}

fn array_element_type(element: &cerune_ir::Type) -> ArrayElement {
    match element {
        cerune_ir::Type::DynamicArray { .. } => ArrayElement::Scalar(Type::DynamicArray),
        cerune_ir::Type::String => ArrayElement::Scalar(Type::String),
        cerune_ir::Type::Bool => ArrayElement::Scalar(Type::Bool),
        cerune_ir::Type::Integer(_) => ArrayElement::Scalar(Type::I64),
        cerune_ir::Type::F32 => ArrayElement::Scalar(Type::F32),
        cerune_ir::Type::F64 => ArrayElement::Scalar(Type::F64),
        cerune_ir::Type::Named(id) => ArrayElement::Named(id.0),
        cerune_ir::Type::Array { element, length } => ArrayElement::Array {
            element: Box::new(array_element_type(element)),
            length: *length,
        },
    }
}

fn array_element_size(program: &cerune_ir::Program, element: &ArrayElement) -> usize {
    match element {
        ArrayElement::Scalar(_) => 8,
        ArrayElement::Named(id) => {
            type_size(program, &cerune_ir::Type::Named(cerune_ir::TypeId(*id)))
        }
        ArrayElement::Array { element, length } => array_element_size(program, element) * length,
    }
}

fn load_instruction(ty: Type, offset: u32) -> Instruction {
    match ty {
        Type::DynamicArray | Type::String | Type::Bool => Instruction::I32Load { offset },
        Type::I64 => Instruction::I64Load { offset },
        Type::F32 => Instruction::F32Load { offset },
        Type::F64 => Instruction::F64Load { offset },
        Type::Pointer => unreachable!("pointers are not loaded as Cerune scalar values"),
    }
}

fn store_instruction(ty: Type, offset: u32) -> Instruction {
    match ty {
        Type::DynamicArray | Type::String | Type::Bool => Instruction::I32Store { offset },
        Type::I64 => Instruction::I64Store { offset },
        Type::F32 => Instruction::F32Store { offset },
        Type::F64 => Instruction::F64Store { offset },
        Type::Pointer => unreachable!("pointers are not stored as Cerune scalar values"),
    }
}

fn lower_binary(op: cerune_ir::BinaryOp, ty: cerune_ir::Type) -> Instruction {
    match (op, ty) {
        (cerune_ir::BinaryOp::Less, cerune_ir::Type::Integer(crate::types::IntegerType::U64)) => {
            Instruction::I64LtU
        }
        (
            cerune_ir::BinaryOp::LessEqual,
            cerune_ir::Type::Integer(crate::types::IntegerType::U64),
        ) => Instruction::I64LeU,
        (
            cerune_ir::BinaryOp::Greater,
            cerune_ir::Type::Integer(crate::types::IntegerType::U64),
        ) => Instruction::I64GtU,
        (
            cerune_ir::BinaryOp::GreaterEqual,
            cerune_ir::Type::Integer(crate::types::IntegerType::U64),
        ) => Instruction::I64GeU,
        (cerune_ir::BinaryOp::Equal, cerune_ir::Type::String) => Instruction::StringEqual,
        (cerune_ir::BinaryOp::NotEqual, cerune_ir::Type::String) => Instruction::StringNotEqual,
        (cerune_ir::BinaryOp::Add, cerune_ir::Type::Integer(_)) => Instruction::CheckedI64Add,
        (cerune_ir::BinaryOp::Subtract, cerune_ir::Type::Integer(_)) => Instruction::CheckedI64Sub,
        (cerune_ir::BinaryOp::Multiply, cerune_ir::Type::Integer(_)) => Instruction::CheckedI64Mul,
        (cerune_ir::BinaryOp::Divide, cerune_ir::Type::Integer(_)) => Instruction::CheckedI64DivS,
        (cerune_ir::BinaryOp::Add, cerune_ir::Type::F32) => Instruction::F32Add,
        (cerune_ir::BinaryOp::Subtract, cerune_ir::Type::F32) => Instruction::F32Sub,
        (cerune_ir::BinaryOp::Multiply, cerune_ir::Type::F32) => Instruction::F32Mul,
        (cerune_ir::BinaryOp::Divide, cerune_ir::Type::F32) => Instruction::F32Div,
        (cerune_ir::BinaryOp::Add, cerune_ir::Type::F64) => Instruction::F64Add,
        (cerune_ir::BinaryOp::Subtract, cerune_ir::Type::F64) => Instruction::F64Sub,
        (cerune_ir::BinaryOp::Multiply, cerune_ir::Type::F64) => Instruction::F64Mul,
        (cerune_ir::BinaryOp::Divide, cerune_ir::Type::F64) => Instruction::F64Div,
        (cerune_ir::BinaryOp::Equal, cerune_ir::Type::Bool) => Instruction::I32Eq,
        (cerune_ir::BinaryOp::NotEqual, cerune_ir::Type::Bool) => Instruction::I32Ne,
        (cerune_ir::BinaryOp::Equal, cerune_ir::Type::Integer(_)) => Instruction::I64Eq,
        (cerune_ir::BinaryOp::NotEqual, cerune_ir::Type::Integer(_)) => Instruction::I64Ne,
        (cerune_ir::BinaryOp::Less, cerune_ir::Type::Integer(_)) => Instruction::I64LtS,
        (cerune_ir::BinaryOp::LessEqual, cerune_ir::Type::Integer(_)) => Instruction::I64LeS,
        (cerune_ir::BinaryOp::Greater, cerune_ir::Type::Integer(_)) => Instruction::I64GtS,
        (cerune_ir::BinaryOp::GreaterEqual, cerune_ir::Type::Integer(_)) => Instruction::I64GeS,
        (cerune_ir::BinaryOp::Equal, cerune_ir::Type::F32) => Instruction::F32Eq,
        (cerune_ir::BinaryOp::NotEqual, cerune_ir::Type::F32) => Instruction::F32Ne,
        (cerune_ir::BinaryOp::Less, cerune_ir::Type::F32) => Instruction::F32Lt,
        (cerune_ir::BinaryOp::LessEqual, cerune_ir::Type::F32) => Instruction::F32Le,
        (cerune_ir::BinaryOp::Greater, cerune_ir::Type::F32) => Instruction::F32Gt,
        (cerune_ir::BinaryOp::GreaterEqual, cerune_ir::Type::F32) => Instruction::F32Ge,
        (cerune_ir::BinaryOp::Equal, cerune_ir::Type::F64) => Instruction::F64Eq,
        (cerune_ir::BinaryOp::NotEqual, cerune_ir::Type::F64) => Instruction::F64Ne,
        (cerune_ir::BinaryOp::Less, cerune_ir::Type::F64) => Instruction::F64Lt,
        (cerune_ir::BinaryOp::LessEqual, cerune_ir::Type::F64) => Instruction::F64Le,
        (cerune_ir::BinaryOp::Greater, cerune_ir::Type::F64) => Instruction::F64Gt,
        (cerune_ir::BinaryOp::GreaterEqual, cerune_ir::Type::F64) => Instruction::F64Ge,
        _ => unreachable!("semantic analysis rejects invalid binary operands"),
    }
}
