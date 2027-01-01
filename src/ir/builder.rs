use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
};

mod constant_functions;
mod constants;
pub(super) use constant_functions::STEP_LIMIT;
pub(crate) use constant_functions::{
    check_scalar as check_const_scalar, const_function_inputs, is_constant_builtin,
};
pub(super) use constants::{constant_order, float_text, initializer_function};
mod defer;
mod slices;

use crate::{
    ast,
    diagnostic::Diagnostic,
    semantic::{self, BindingInfo, BindingLookup, LocalBindings, SemanticModel},
    source::SourceMap,
    types::IntegerType,
};

use super::{
    AssignmentProjection, AssignmentTarget, BinaryOp, BindingId, Expr, ExprKind, FieldDefinition,
    FieldId, FieldValue, FieldValueOrigin, FunctionDefinition, FunctionId, NodeId, Parameter,
    Program, ReturnType, Statement, StatementKind, Type, TypeDefinition, TypeId, UnaryOp,
};

pub fn build(program: &ast::Program) -> Result<Program, Diagnostic> {
    build_with_sources(program, &SourceMap::new())
}

/// プログラムを IR に変換します。解析時の `sources` を渡すと、
/// 関数の型の診断で標準モジュール名と宣言時の型名を表示できます。
pub fn build_with_sources(
    program: &ast::Program,
    sources: &SourceMap,
) -> Result<Program, Diagnostic> {
    let (lowered, applications) = crate::generics::lower(program, sources)?;
    let (program, uses) =
        crate::array_lengths::resolve(&lowered.program, sources).map_err(|e| lowered.context(e))?;
    let program = crate::sums::lower(&program).map_err(|e| lowered.context(e))?;
    let model = semantic::analyze_lowered(&program, applications, &lowered)?;
    lowered.validate_arguments(&model)?;
    let (mut ir, transfers) = lower_typed(&program, &model, lowered, uses)?;
    super::ownership::lower(&mut ir, transfers);
    Ok(ir)
}

pub(crate) fn lower_typed(
    program: &ast::Program,
    model: &SemanticModel,
    lowered: crate::generics::Lowered,
    uses: Vec<crate::array_lengths::LengthUse>,
) -> Result<(Program, HashSet<BindingId>), Diagnostic> {
    let (mut ir, transfers) = build_with_model(program, model).map_err(|e| lowered.context(e))?;
    for (name, origin) in lowered.type_origins {
        ir.type_definitions
            .iter_mut()
            .find(|d| d.name == name)
            .unwrap()
            .generic_origin = Some(origin);
    }
    for (name, origin) in lowered.origins {
        ir.function_definitions
            .iter_mut()
            .find(|d| d.name == name)
            .unwrap()
            .generic_origin = Some(origin);
    }
    for usage in uses.into_iter().chain(lowered.array_length_uses) {
        let id = model.constants[&usage.name].0;
        ir.constant_definitions[id]
            .array_length_uses
            .push(usage.span);
    }
    super::aggregates::lower(&mut ir)?;
    Ok((ir, transfers))
}

pub(crate) fn check_constants(
    program: &ast::Program,
    model: &SemanticModel,
) -> Result<(), Diagnostic> {
    Builder::new(program, model).prepare_constants()
}

fn build_with_model(
    program: &ast::Program,
    model: &SemanticModel,
) -> Result<(Program, HashSet<BindingId>), Diagnostic> {
    let mut builder = Builder::new(program, model);

    builder.prepare_constants()?;
    let constant_definitions = builder
        .constant_cache
        .borrow()
        .iter()
        .map(|value| value.as_ref().unwrap().0.clone())
        .collect();
    builder.build_field_defaults()?;

    let mut function_definitions: Vec<_> = program
        .items
        .iter()
        .filter_map(|item| match item {
            ast::Item::FunctionDefinition(function) => Some(builder.build_function(function)),
            ast::Item::TypeAlias(_)
            | ast::Item::TypeDefinition(_)
            | ast::Item::Statement(_)
            | ast::Item::ConstantDefinition(_) => None,
        })
        .collect::<Result<_, _>>()?;

    let statements = builder.sequence(program.items.iter().filter_map(|item| match item {
        ast::Item::Statement(statement) => Some(statement),
        _ => None,
    }))?;
    function_definitions.extend(builder.slice_helpers.into_inner());
    let ir = Program {
        string_heap_limit: super::DEFAULT_STRING_HEAP_LIMIT,
        array_heap_limit: super::DEFAULT_ARRAY_HEAP_LIMIT,
        constant_definitions,
        type_definitions: builder.type_definitions,
        function_definitions,
        statements,
    };
    Ok((ir, builder.transfers))
}

#[derive(Debug, Clone)]
struct ResolvedBinding {
    id: BindingId,
    info: BindingInfo,
}

impl BindingLookup for Vec<HashMap<String, ResolvedBinding>> {
    fn lookup(&self, name: &str) -> Option<&BindingInfo> {
        self.iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .map(|binding| &binding.info)
    }
}

struct Builder<'a> {
    deferred: Vec<defer::Deferred>,
    transfers: HashSet<BindingId>,
    loop_base: usize,
    exit_nodes: usize,
    slice_windows: HashMap<BindingId, Parameter>,
    slice_helpers: RefCell<Vec<FunctionDefinition>>,
    type_definitions: Vec<TypeDefinition>,
    constant_sources: Vec<&'a ast::ConstantDefinition>,
    constant_functions: Vec<&'a ast::FunctionDefinition>,
    constant_indices: HashMap<&'a str, usize>,
    constant_bodies: HashMap<FunctionId, FunctionDefinition>,
    constant_cache: RefCell<Vec<Option<(super::ConstantDefinition, crate::vm::Value)>>>,
    constant_stack: RefCell<Vec<usize>>,
    scopes: Vec<HashMap<String, ResolvedBinding>>,
    next_binding_id: Cell<usize>,
    expression_bindings: RefCell<Vec<HashMap<String, ResolvedBinding>>>,
    next_node_id: Cell<usize>,
    current_return_type: Option<semantic::ReturnType>,
    model: &'a SemanticModel,
}

impl<'a> Builder<'a> {
    fn new(program: &'a ast::Program, model: &'a SemanticModel) -> Self {
        let sources: Vec<_> = program
            .items
            .iter()
            .filter_map(|item| {
                if let ast::Item::ConstantDefinition(d) = item {
                    Some(d)
                } else {
                    None
                }
            })
            .collect();
        let constant_functions: Vec<_> = program
            .items
            .iter()
            .filter_map(|item| match item {
                ast::Item::FunctionDefinition(f) if f.is_const => Some(f),
                _ => None,
            })
            .collect();
        Self {
            deferred: Vec::new(),
            transfers: HashSet::new(),
            loop_base: 0,
            exit_nodes: 0,
            type_definitions: model
                .type_definitions
                .iter()
                .map(Self::type_layout)
                .collect(),
            scopes: vec![HashMap::new()],
            next_binding_id: Cell::new(0),
            expression_bindings: RefCell::new(Vec::new()),
            next_node_id: Cell::new(0),
            current_return_type: None,
            model,
            constant_cache: RefCell::new(vec![None; sources.len()]),
            constant_stack: RefCell::new(Vec::new()),
            constant_sources: sources,
            constant_indices: constant_functions
                .iter()
                .enumerate()
                .map(|(index, f)| (f.name.as_str(), index))
                .collect(),
            constant_functions,
            constant_bodies: HashMap::new(),
            slice_windows: HashMap::new(),
            slice_helpers: RefCell::default(),
        }
    }

    fn build_function(
        &mut self,
        function: &ast::FunctionDefinition,
    ) -> Result<FunctionDefinition, Diagnostic> {
        let semantic_id = self
            .model
            .resolve_function_name(&function.name, function.name_span)?;
        if function.is_const
            && let Some(body) = self.constant_bodies.remove(&FunctionId(semantic_id.0))
        {
            return Ok(body);
        }
        let definition = self.model.function_definition(semantic_id);
        let previous_scopes = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
        let previous_return_type = self
            .current_return_type
            .replace(definition.return_type.clone());

        let result = (|| {
            let mut parameters = Vec::new();
            for parameter in &definition.parameters {
                let id = self.allocate_binding_id();
                self.scopes[0].insert(
                    parameter.name.clone(),
                    ResolvedBinding {
                        id,
                        info: BindingInfo {
                            slice_parameter: false,
                            borrowed_at: None,
                            ty: parameter.ty.clone(),
                            mutable: false,
                        },
                    },
                );
                parameters.push(Parameter {
                    borrow: parameter.borrow,
                    id,
                    name: parameter.name.clone(),
                    ty: ir_type(parameter.ty.clone()),
                    span: parameter.span,
                });
                if parameter.borrow.is_some()
                    && matches!(parameter.ty, semantic::Type::DynamicArray { .. })
                {
                    let window = self.slice_parameter(
                        &format!("$window_{}", id.0),
                        slices::window_type(),
                        parameter.span,
                    );
                    self.slice_windows.insert(id, window.clone());
                    parameters.push(window);
                }
            }
            Ok(FunctionDefinition {
                is_const: function.is_const,
                external: function.external.clone(),
                lowering: function
                    .name
                    .starts_with("$invoke_")
                    .then_some(super::LoweringKind::FunctionDispatch),
                generic_origin: None,
                id: FunctionId(definition.id.0),
                name: definition.name.clone(),
                parameters,
                return_type: match &definition.return_type {
                    semantic::ReturnType::Void => ReturnType::Void,
                    semantic::ReturnType::Value(ty) => ReturnType::Value(ir_type(ty.clone())),
                },
                body: self.build_statements(&function.body)?,
                span: function.span,
            })
        })();

        self.scopes = previous_scopes;
        self.current_return_type = previous_return_type;
        result
    }

    // 定数関数の検査と評価には、各フィールドの名前、型、宣言順を使います。
    fn type_layout(definition: &semantic::TypeDefinition) -> TypeDefinition {
        TypeDefinition {
            generic_origin: None,
            variants: definition.variants.clone(),
            id: TypeId(definition.id.0),
            name: definition.name.clone(),
            fields: definition
                .fields
                .iter()
                .map(|field| FieldDefinition {
                    id: FieldId(field.id.0),
                    name: field.name.clone(),
                    ty: ir_type(field.ty.clone()),
                    default: None,
                    span: field.span,
                })
                .collect(),
            span: definition.span,
        }
    }

    // 定数評価では build_construct が省略されたフィールドの既定値だけを展開します。
    // 全ての定数がそろうと、型定義に書かれた既定値も IR に残せます。
    fn build_field_defaults(&mut self) -> Result<(), Diagnostic> {
        let bindings = HashMap::new();
        for definition in &self.model.type_definitions {
            for field in &definition.fields {
                if let Some(value) = &field.default {
                    let default = self.build_expr(value, Some(field.ty.clone()), &bindings)?;
                    self.type_definitions[definition.id.0].fields[field.id.0].default =
                        Some(default);
                }
            }
        }
        Ok(())
    }

    fn build_statements(&mut self, statements: &[ast::Stmt]) -> Result<Vec<Statement>, Diagnostic> {
        self.sequence(statements.iter())
    }

    fn build_iteration(
        &mut self,
        statement: &ast::Stmt,
        mode: &ast::IterationMode,
        header: crate::source::Span,
    ) -> Result<Vec<Statement>, Diagnostic> {
        let expanded = crate::iteration::expand(statement);
        let mut result = self.build_statements(&expanded.setup[..1])?;
        if !matches!(mode, ast::IterationMode::Snapshot) {
            let StatementKind::Binding {
                borrowed,
                id,
                value,
                ..
            } = &mut result[0].kind
            else {
                unreachable!("first iteration binding captures the source")
            };
            *borrowed = true;
            if let Some(window) = self.window_for(value).cloned() {
                self.slice_windows.insert(*id, window);
            }
        }
        result.extend(self.build_statements(&expanded.setup[1..])?);
        if let Some([length, start, end]) = expanded.range_check {
            let bindings = &self.scopes;
            let kind = StatementKind::ArrayRangeCheck {
                length: self.build_expr(&length, None, bindings)?,
                start: self.build_expr(&start, None, bindings)?,
                end: self.build_expr(&end, None, bindings)?,
            };
            result.push(Statement {
                id: self.allocate_node_id(),
                kind,
                span: header,
            });
        }
        result.push(self.build_statement(&expanded.iteration)?);
        Ok(result)
    }

    fn build_statement(&mut self, statement: &ast::Stmt) -> Result<Statement, Diagnostic> {
        let id = self.allocate_node_id();
        let bindings = &self.scopes;

        let kind = match &statement.kind {
            ast::StmtKind::Defer { .. }
            | ast::StmtKind::TupleBinding { .. }
            | ast::StmtKind::Block(_)
            | ast::StmtKind::Propagate { .. }
            | ast::StmtKind::BindingElse { .. }
            | ast::StmtKind::Match { .. }
            | ast::StmtKind::ForEach { .. } => {
                unreachable!("blocks and matches are expanded before building a single statement")
            }
            ast::StmtKind::Binding {
                mutable,
                name,
                type_spec,
                value,
            } => {
                let ty = match type_spec {
                    ast::TypeSpec::Explicit(ty) => self.model.resolve_type_ref(ty)?,
                    ast::TypeSpec::Infer => self.model.expr_type(value, bindings)?,
                };
                let value = self.build_expr(value, Some(ty.clone()), bindings)?;
                let id = self.allocate_binding_id();

                self.scopes
                    .last_mut()
                    .expect("current scope must exist")
                    .insert(
                        name.clone(),
                        ResolvedBinding {
                            id,
                            info: BindingInfo {
                                slice_parameter: false,
                                borrowed_at: None,
                                ty: ty.clone(),
                                mutable: *mutable,
                            },
                        },
                    );

                StatementKind::Binding {
                    borrowed: false,
                    id,
                    mutable: *mutable,
                    name: name.clone(),
                    ty: ir_type(ty),
                    value,
                }
            }
            ast::StmtKind::Assignment { target, value } => {
                let binding = self.resolve(&target.name).ok_or_else(|| {
                    Diagnostic::without_span(format!("missing resolved binding `{}`", target.name))
                })?;

                let root_ty = binding.info.ty.clone();
                let mut target_ty = root_ty.clone();
                let mut projections = Vec::with_capacity(target.projections.len());
                for projection in &target.projections {
                    let ast::AssignmentProjection::Index { index, span } = projection;
                    let (element, length) = match target_ty {
                        semantic::Type::Array { element, length } => (element, Some(length)),
                        semantic::Type::DynamicArray { element } => (element, None),
                        _ => unreachable!("semantic analysis requires an array assignment target"),
                    };
                    let element_ty = *element;
                    let index = self.build_expr(
                        index,
                        Some(semantic::Type::Integer(IntegerType::I64)),
                        bindings,
                    )?;
                    let element = ir_type(element_ty.clone());
                    projections.push(match length {
                        Some(length) => AssignmentProjection::Index {
                            index,
                            element,
                            length,
                            span: *span,
                        },
                        None => AssignmentProjection::DynamicIndex {
                            index,
                            element,
                            span: *span,
                        },
                    });
                    target_ty = element_ty;
                }

                StatementKind::Assignment {
                    target: AssignmentTarget {
                        id: binding.id,
                        name: target.name.clone(),
                        root_ty: ir_type(root_ty),
                        projections,
                        ty: ir_type(target_ty.clone()),
                    },
                    value: self.build_expr(value, Some(target_ty), bindings)?,
                }
            }
            ast::StmtKind::Flush => StatementKind::Flush,
            ast::StmtKind::Print { value } => {
                let ty = self.model.expr_type(value, bindings)?;
                StatementKind::Print {
                    value: self.build_expr(value, Some(ty), bindings)?,
                }
            }
            ast::StmtKind::Call { value } => {
                let ast::ExprKind::Call {
                    name,
                    name_span,
                    arguments,
                } = &value.kind
                else {
                    unreachable!("parser only creates call statements from calls")
                };
                if name == "array_reserve" {
                    let array = self.build_expr(&arguments[0], None, bindings)?;
                    let ExprKind::Variable { id, name } = &array.kind else {
                        unreachable!()
                    };
                    let Type::DynamicArray { element } = &array.ty else {
                        unreachable!()
                    };
                    let total = self.build_expr(
                        &arguments[1],
                        Some(semantic::Type::Integer(IntegerType::I64)),
                        bindings,
                    )?;
                    StatementKind::Assignment {
                        target: AssignmentTarget {
                            id: *id,
                            name: name.clone(),
                            root_ty: array.ty.clone(),
                            ty: array.ty.clone(),
                            projections: vec![],
                        },
                        value: Expr {
                            id: self.allocate_node_id(),
                            span: value.span,
                            ty: array.ty.clone(),
                            kind: ExprKind::ArrayReserve {
                                element_width: super::element_width(
                                    &self.type_definitions,
                                    element,
                                ),
                                array: Box::new(array),
                                total: Box::new(total),
                            },
                        },
                    }
                } else if matches!(name.as_str(), "$file_write_new" | "$file_write_bytes_new") {
                    let file_name =
                        self.build_expr(&arguments[0], Some(semantic::Type::String), bindings)?;
                    let payload = self.build_expr(&arguments[1], None, bindings)?;
                    let max_bytes = self.build_expr(
                        &arguments[2],
                        Some(semantic::Type::Integer(IntegerType::I64)),
                        bindings,
                    )?;
                    if name == "$file_write_bytes_new" {
                        StatementKind::FileWriteBytesNew {
                            name: file_name,
                            bytes: payload,
                            max_bytes,
                        }
                    } else {
                        StatementKind::FileWriteNew {
                            name: file_name,
                            text: payload,
                            max_bytes,
                        }
                    }
                } else {
                    let (function_id, arguments) =
                        self.build_call(name, *name_span, arguments, bindings)?;
                    StatementKind::Call {
                        function_id,
                        function_name: name.clone(),
                        arguments,
                    }
                }
            }
            ast::StmtKind::Return { value } => {
                let value = match (self.current_return_type.clone(), value) {
                    (Some(semantic::ReturnType::Value(ty)), Some(value)) => {
                        Some(self.build_expr(value, Some(ty), bindings)?)
                    }
                    (_, None) => None,
                    _ => unreachable!("semantic analysis validates return statements"),
                };
                StatementKind::Return { value }
            }
            ast::StmtKind::If {
                condition,
                then_body,
                else_body,
            } => {
                let condition = self.build_expr(condition, Some(semantic::Type::Bool), bindings)?;
                let then_body = self.with_scope(|builder| builder.build_statements(then_body))?;
                let else_body = self.with_scope(|builder| builder.build_statements(else_body))?;

                StatementKind::If {
                    branch: crate::ir::BranchOrigin::Condition,
                    condition,
                    then_body,
                    else_body,
                }
            }
            ast::StmtKind::While { condition, body } => {
                let condition = self.build_expr(condition, Some(semantic::Type::Bool), bindings)?;
                let body = self.loop_body(body)?;

                StatementKind::While { condition, body }
            }
            ast::StmtKind::For {
                initializer,
                condition,
                update,
                body,
            } => self.with_scope(|builder| {
                let initializer = Box::new(builder.build_statement(initializer)?);
                let bindings = &builder.scopes;
                let condition =
                    builder.build_expr(condition, Some(semantic::Type::Bool), bindings)?;
                let body = builder.loop_body(body)?;
                let update = Box::new(builder.build_statement(update)?);

                Ok(StatementKind::For {
                    initializer,
                    condition,
                    update,
                    body,
                })
            })?,
            ast::StmtKind::Break => StatementKind::Break,
            ast::StmtKind::Continue => StatementKind::Continue,
        };

        Ok(Statement {
            id,
            kind,
            span: statement.span,
        })
    }

    // Keep the recursive expression builder's frame small on Windows debug builds.
    fn build_string_byte_at(
        &self,
        arguments: &[ast::Expr],
        bindings: &dyn BindingLookup,
    ) -> Result<ExprKind, Diagnostic> {
        Ok(ExprKind::StringByteAt {
            value: Box::new(self.build_expr(
                &arguments[0],
                Some(semantic::Type::String),
                bindings,
            )?),
            index: Box::new(self.build_expr(
                &arguments[1],
                Some(semantic::Type::Integer(IntegerType::I64)),
                bindings,
            )?),
        })
    }

    // Keep the request temporary out of the recursive expression builder frame.
    fn build_request_run(
        &self,
        name: &str,
        arguments: &[ast::Expr],
        bindings: &dyn BindingLookup,
    ) -> Result<ExprKind, Diagnostic> {
        let request = Box::new(self.build_expr(&arguments[0], None, bindings)?);
        Ok(match name {
            "$db_run" => ExprKind::DatabaseRun { request },
            "$process_run" => ExprKind::ProcessRun { request },
            _ => unreachable!("resolved standard run operation"),
        })
    }

    // ファイル用の一時値を、全ての再帰的な式のstack frameへ積まないよう分けます。
    fn build_file_read(
        &self,
        binary: bool,
        arguments: &[ast::Expr],
        bindings: &dyn BindingLookup,
    ) -> Result<ExprKind, Diagnostic> {
        let name =
            Box::new(self.build_expr(&arguments[0], Some(semantic::Type::String), bindings)?);
        let max_bytes = Box::new(self.build_expr(
            &arguments[1],
            Some(semantic::Type::Integer(IntegerType::I64)),
            bindings,
        )?);
        Ok(if binary {
            ExprKind::FileReadBytes { name, max_bytes }
        } else {
            ExprKind::FileReadText { name, max_bytes }
        })
    }

    // 集約値用の一時領域を、全ての再帰的な式のstack frameへ積まないよう分けます。
    fn build_construct(
        &self,
        expr: &ast::Expr,
        bindings: &dyn BindingLookup,
    ) -> Result<ExprKind, Diagnostic> {
        let ast::ExprKind::Construct {
            type_name,
            type_name_span,
            base,
            fields,
            ..
        } = &expr.kind
        else {
            unreachable!("aggregate expression");
        };
        let type_id = self.model.resolve_type_name(type_name, *type_name_span)?;
        let definition = self.model.type_definition(type_id);
        let mut supplied = vec![false; definition.fields.len()];
        let mut values = Vec::with_capacity(definition.fields.len());
        let base = base
            .as_ref()
            .map(|base| self.build_expr(base, None, bindings).map(Box::new))
            .transpose()?;

        // 明示値は、ソースに書かれた順番のまま評価順として保存します。
        for field_value in fields {
            let field = definition
                .fields
                .iter()
                .find(|field| field.name == field_value.name)
                .expect("semantic analysis must resolve aggregate fields");
            supplied[field.id.0] = true;
            values.push(FieldValue {
                id: FieldId(field.id.0),
                name: field.name.clone(),
                value: self.build_expr(&field_value.value, Some(field.ty.clone()), bindings)?,
                origin: if field_value.generated {
                    FieldValueOrigin::Generated {
                        span: field_value.span,
                    }
                } else {
                    FieldValueOrigin::Explicit {
                        span: field_value.span,
                    }
                },
            });
        }

        // 省略された既定値は、その後に型定義順で評価します。
        let default_bindings = HashMap::new();
        for field in &definition.fields {
            if base.is_some() || supplied[field.id.0] {
                continue;
            }
            let default = field
                .default
                .as_ref()
                .expect("semantic analysis requires every omitted field to have a default");
            values.push(FieldValue {
                id: FieldId(field.id.0),
                name: field.name.clone(),
                value: self.build_expr(default, Some(field.ty.clone()), &default_bindings)?,
                origin: FieldValueOrigin::Default {
                    definition_span: field.span,
                },
            });
        }

        Ok(ExprKind::Construct {
            type_id: TypeId(type_id.0),
            type_name: type_name.clone(),
            base,
            fields: values,
        })
    }

    fn build_expr(
        &self,
        expr: &ast::Expr,
        expected: Option<semantic::Type>,
        bindings: &dyn BindingLookup,
    ) -> Result<Expr, Diagnostic> {
        if !self.constant_stack.borrow().is_empty()
            && matches!(&expr.kind, ast::ExprKind::Call { name, .. } if !is_constant_builtin(name) && !self.constant_indices.contains_key(name.as_str()))
        {
            return Err(Diagnostic::new(
                "function calls are not allowed in constant expressions",
                expr.span,
            ));
        }
        if !self.constant_stack.borrow().is_empty()
            && let ast::ExprKind::GenericCall(call) = &expr.kind
            && call.is_array_constructor()
        {
            return Err(Diagnostic::new(
                format!("{} is not allowed in constant expressions", call.name),
                expr.span,
            ));
        }
        let id = self.allocate_node_id();
        let ty = self.model.type_of_expr_expected(expr, bindings, expected)?;

        // Operator trees can reach the expression depth limit. Keep their recursive frames small.
        let kind = match &expr.kind {
            ast::ExprKind::Unary { op, value } => {
                let is_minimum_literal = if *op == ast::UnaryOp::Negate {
                    if let ast::ExprKind::Integer(literal) = &value.kind {
                        let semantic::Type::Integer(integer) = ty else {
                            unreachable!()
                        };
                        semantic::resolve_integer_literal(literal, integer, true, expr.span)?
                            == integer.minimum()
                    } else {
                        false
                    }
                } else {
                    false
                };

                if is_minimum_literal {
                    let semantic::Type::Integer(integer) = ty else {
                        unreachable!()
                    };
                    ExprKind::Integer(integer.minimum())
                } else {
                    ExprKind::Unary {
                        op: (*op).into(),
                        value: Box::new(self.build_expr(value, Some(ty.clone()), bindings)?),
                    }
                }
            }
            ast::ExprKind::Logical { op, left, right } => ExprKind::Logical {
                op: match op {
                    ast::LogicalOp::And => super::LogicalOp::And,
                    ast::LogicalOp::Or => super::LogicalOp::Or,
                },
                left: Box::new(self.build_expr(left, Some(semantic::Type::Bool), bindings)?),
                right: Box::new(self.build_expr(right, Some(semantic::Type::Bool), bindings)?),
            },
            ast::ExprKind::Binary { op, left, right } => {
                let (left_expected, right_expected) = if is_comparison(*op) {
                    semantic::comparison_operand_types(left, right, bindings, self.model)?
                } else {
                    (ty.clone(), ty.clone())
                };

                ExprKind::Binary {
                    op: (*op).into(),
                    left: Box::new(self.build_expr(left, Some(left_expected), bindings)?),
                    right: Box::new(self.build_expr(right, Some(right_expected), bindings)?),
                }
            }
            _ => return self.build_value(expr, ty, bindings, id),
        };

        Ok(Expr {
            id,
            ty: ir_type(ty),
            kind,
            span: expr.span,
        })
    }

    fn build_value(
        &self,
        expr: &ast::Expr,
        ty: semantic::Type,
        bindings: &dyn BindingLookup,
        id: NodeId,
    ) -> Result<Expr, Diagnostic> {
        let kind = match &expr.kind {
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "$string_byte_at" => self.build_string_byte_at(arguments, bindings)?,
            ast::ExprKind::Call { name, .. } if name == "$monotonic_ns" => ExprKind::MonotonicNs,
            ast::ExprKind::Call { name, .. } if name == "$arg_count" => ExprKind::ArgumentCount,
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "$arg_get" => ExprKind::ArgumentGet {
                index: Box::new(self.build_expr(
                    &arguments[0],
                    Some(semantic::Type::Integer(IntegerType::I64)),
                    bindings,
                )?),
            },
            ast::ExprKind::Call {
                name, arguments, ..
            } if let Some(operation) = crate::runtime::ffi::Operation::intrinsic(name) => {
                ExprKind::FfiCall {
                    operation,
                    arguments: self.build_ffi_arguments(arguments, bindings)?,
                }
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if let Some(operation) = crate::runtime::task::Operation::from_intrinsic(name) => {
                ExprKind::Task {
                    operation,
                    arguments: arguments
                        .iter()
                        .map(|arg| self.build_expr(arg, None, bindings))
                        .collect::<Result<_, _>>()?,
                }
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if let Some(operation) = crate::runtime::net::Operation::from_intrinsic(name) => {
                ExprKind::Tcp {
                    operation,
                    arguments: arguments
                        .iter()
                        .map(|arg| self.build_expr(arg, None, bindings))
                        .collect::<Result<_, _>>()?,
                }
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if matches!(name.as_str(), "$db_run" | "$process_run") => {
                self.build_request_run(name, arguments, bindings)?
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if matches!(name.as_str(), "$file_read_text" | "$file_read_bytes") => {
                self.build_file_read(name == "$file_read_bytes", arguments, bindings)?
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "$read_line" => ExprKind::ReadLine {
                max_bytes: Box::new(self.build_expr(
                    &arguments[0],
                    Some(semantic::Type::Integer(IntegerType::I64)),
                    bindings,
                )?),
            },
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "concat" => ExprKind::StringConcat {
                left: Box::new(self.build_expr(
                    &arguments[0],
                    Some(semantic::Type::String),
                    bindings,
                )?),
                right: Box::new(self.build_expr(
                    &arguments[1],
                    Some(semantic::Type::String),
                    bindings,
                )?),
            },
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "array_try_push" => {
                let semantic::Type::DynamicArray { element } =
                    self.model.expr_type(&arguments[0], bindings)?
                else {
                    unreachable!()
                };
                ExprKind::ArrayTryPush {
                    source: Box::new(self.build_expr(&arguments[0], None, bindings)?),
                    item: Box::new(self.build_expr(&arguments[1], Some(*element), bindings)?),
                }
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "array_append" => {
                let semantic::Type::DynamicArray { element } = &ty else {
                    unreachable!()
                };
                let source = self.build_expr(&arguments[0], None, bindings)?;
                let range = self
                    .window_for(&source)
                    .map(|window| self.window_bounds(window, expr.span));
                ExprKind::ArrayAppend {
                    source: Box::new(source),
                    range,
                    item: Box::new(self.build_expr(
                        &arguments[1],
                        Some(*element.clone()),
                        bindings,
                    )?),
                }
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if matches!(name.as_str(), "array_copy" | "array_copy_range") => {
                self.build_slice_copy(arguments, expr.span, bindings)?
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "array_capacity" => ExprKind::ArrayCapacity {
                value: Box::new(self.build_expr(&arguments[0], None, bindings)?),
            },
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "array_len" => {
                let source = self.build_expr(&arguments[0], None, bindings)?;
                match self.window_for(&source) {
                    Some(window) => self.window_length(window, expr.span).kind,
                    None => ExprKind::ArrayLength {
                        value: Box::new(source),
                    },
                }
            }
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "byte_len" => ExprKind::StringByteLength {
                value: Box::new(self.build_expr(
                    &arguments[0],
                    Some(semantic::Type::String),
                    bindings,
                )?),
            },
            ast::ExprKind::Call {
                name, arguments, ..
            } if name == "$string_from_utf8_bytes" => {
                let bytes = self.build_expr(&arguments[0], None, bindings)?;
                let (start, end) = self.byte_range(&bytes, expr.span);
                ExprKind::StringFromUtf8Bytes {
                    bytes: Box::new(bytes),
                    start: Box::new(start),
                    end: Box::new(end),
                }
            }
            ast::ExprKind::Convert {
                value,
                syntax,
                mode,
                ..
            } => {
                let value = self.build_expr(value, None, bindings)?;
                if let (Type::Integer(from), semantic::Type::Integer(to)) = (&value.ty, &ty) {
                    ExprKind::ConvertInteger {
                        from: *from,
                        to: *to,
                        value: Box::new(value),
                        syntax: *syntax,
                    }
                } else {
                    ExprKind::ConvertNumeric {
                        mode: *mode,
                        from: numeric_type(&value.ty),
                        to: numeric_type(&ir_type(ty.clone())),
                        value: Box::new(value),
                        syntax: *syntax,
                    }
                }
            }
            ast::ExprKind::Match { .. } => unreachable!("match is expanded before IR"),
            ast::ExprKind::Let {
                name,
                type_ref,
                value,
                body,
            } => {
                let binding_ty = self.model.resolve_type_ref(type_ref)?;
                let value = self.build_expr(value, Some(binding_ty.clone()), bindings)?;
                let binding = self.allocate_binding_id();
                let info = BindingInfo {
                    slice_parameter: false,
                    borrowed_at: None,
                    ty: binding_ty,
                    mutable: false,
                };
                let mut locals = LocalBindings::new(bindings);
                locals.insert(name.clone(), info.clone());
                self.expression_bindings.borrow_mut().push(HashMap::from([(
                    name.clone(),
                    ResolvedBinding { id: binding, info },
                )]));
                let result = self.build_expr(body, Some(ty.clone()), &locals);
                self.expression_bindings.borrow_mut().pop();
                ExprKind::Let {
                    binding,
                    name: name.clone(),
                    value: Box::new(value),
                    body: Box::new(result?),
                }
            }
            ast::ExprKind::Conditional {
                condition,
                then_value,
                else_value,
                syntax,
            } => ExprKind::Conditional {
                syntax: *syntax,
                condition: Box::new(self.build_expr(
                    condition,
                    Some(semantic::Type::Bool),
                    bindings,
                )?),
                then_value: Box::new(self.build_expr(then_value, Some(ty.clone()), bindings)?),
                else_value: Box::new(self.build_expr(else_value, Some(ty.clone()), bindings)?),
            },
            ast::ExprKind::GenericCall(call) if call.name == "array_empty" => {
                let semantic::Type::DynamicArray { element } = &ty else {
                    unreachable!()
                };
                ExprKind::ArrayAllocate {
                    length: Box::new(Expr {
                        id: self.allocate_node_id(),
                        ty: Type::Integer(IntegerType::I64),
                        kind: ExprKind::Integer(0),
                        span: expr.span,
                    }),
                    element_width: super::element_width(
                        &self.type_definitions,
                        &ir_type(*element.clone()),
                    ),
                }
            }
            ast::ExprKind::GenericCall(call) if call.name == "array_repeat" => {
                let semantic::Type::DynamicArray { element } = &ty else {
                    unreachable!()
                };
                ExprKind::ArrayRepeat {
                    value: Box::new(self.build_expr(
                        &call.arguments[0],
                        Some(*element.clone()),
                        bindings,
                    )?),
                    count: Box::new(self.build_expr(
                        &call.arguments[1],
                        Some(semantic::Type::Integer(IntegerType::I64)),
                        bindings,
                    )?),
                }
            }
            ast::ExprKind::BorrowSlice(_) => {
                return Err(Diagnostic::new(
                    "borrow requires a matching read-only parameter",
                    expr.span,
                ));
            }
            ast::ExprKind::FunctionRef { .. } | ast::ExprKind::GenericCall(_) => {
                unreachable!("generic calls are lowered before IR")
            }
            ast::ExprKind::Boolean(value) => ExprKind::Boolean(*value),
            ast::ExprKind::String(value) => ExprKind::String(value.clone()),
            ast::ExprKind::Integer(literal) => {
                let semantic::Type::Integer(integer) = ty else {
                    unreachable!()
                };
                ExprKind::Integer(semantic::resolve_integer_literal(
                    literal, integer, false, expr.span,
                )?)
            }
            ast::ExprKind::Float { text, .. } => ExprKind::Float { text: text.clone() },
            ast::ExprKind::Variable(name) if self.model.constants.contains_key(name) => {
                let constant_id = self.model.constants[name].0;
                let value = self.build_constant(constant_id, expr.span)?;
                ExprKind::Constant {
                    id: constant_id,
                    value: Box::new(self.freeze(value, &ir_type(ty.clone()), expr.span)),
                }
            }
            ast::ExprKind::Variable(name) => {
                let binding = self.resolve(name).ok_or_else(|| {
                    Diagnostic::without_span(format!("missing resolved binding `{name}`"))
                })?;
                ExprKind::Variable {
                    id: binding.id,
                    name: name.clone(),
                }
            }
            ast::ExprKind::Construct { .. } => self.build_construct(expr, bindings)?,
            ast::ExprKind::FieldAccess {
                base, field_name, ..
            } => {
                let semantic::Type::Named(type_id) = self.model.expr_type(base, bindings)? else {
                    unreachable!("semantic analysis must reject field access on scalar values")
                };
                let field = self
                    .model
                    .type_definition(type_id)
                    .fields
                    .iter()
                    .find(|field| field.name == *field_name)
                    .expect("semantic analysis must resolve field access");
                ExprKind::FieldAccess {
                    type_id: TypeId(type_id.0),
                    field_id: FieldId(field.id.0),
                    field_name: field.name.clone(),
                    base: Box::new(self.build_expr(base, None, bindings)?),
                }
            }
            ast::ExprKind::Array(values) => {
                let semantic::Type::Array { element, .. } = &ty else {
                    unreachable!("semantic analysis must assign an array type")
                };
                let expected_element = (**element).clone();
                ExprKind::Array(
                    values
                        .iter()
                        .map(|value| {
                            self.build_expr(value, Some(expected_element.clone()), bindings)
                        })
                        .collect::<Result<_, _>>()?,
                )
            }
            ast::ExprKind::Index { base, index } => {
                self.build_index(base, index, expr.span, bindings)?
            }
            ast::ExprKind::Call {
                name,
                name_span,
                arguments,
            } => {
                let (function_id, arguments) =
                    self.build_call(name, *name_span, arguments, bindings)?;
                ExprKind::Call {
                    function_id,
                    function_name: name.clone(),
                    arguments,
                }
            }
            ast::ExprKind::Unary { .. }
            | ast::ExprKind::Logical { .. }
            | ast::ExprKind::Binary { .. } => {
                unreachable!("operators are built in build_expr")
            }
        };

        Ok(Expr {
            id,
            ty: ir_type(ty),
            kind,
            span: expr.span,
        })
    }

    fn build_index(
        &self,
        base: &ast::Expr,
        index: &ast::Expr,
        span: crate::source::Span,
        bindings: &dyn BindingLookup,
    ) -> Result<ExprKind, Diagnostic> {
        let base = Box::new(self.build_expr(base, None, bindings)?);
        let index = Box::new(self.build_expr(
            index,
            Some(semantic::Type::Integer(IntegerType::I64)),
            bindings,
        )?);
        let index = match self.window_for(&base) {
            Some(window) => Box::new(self.slice_index(window, *index, span)),
            None => index,
        };
        if base.ty != Type::String {
            return Ok(ExprKind::Index { base, index });
        }
        // std:string::byte_at uses the same checked conversion on the signed lookup result.
        let byte = Expr {
            id: self.allocate_node_id(),
            ty: Type::Integer(IntegerType::I64),
            kind: ExprKind::StringByteAt { value: base, index },
            span,
        };
        Ok(ExprKind::ConvertInteger {
            from: IntegerType::I64,
            to: IntegerType::U8,
            value: Box::new(byte),
            syntax: crate::source::ConversionSyntax::StringIndex,
        })
    }

    fn allocate_node_id(&self) -> NodeId {
        let id = self.next_node_id.get();
        self.next_node_id.set(id + 1);
        NodeId(id)
    }

    fn allocate_binding_id(&self) -> BindingId {
        let id = self.next_binding_id.get();
        self.next_binding_id.set(id + 1);
        BindingId(id)
    }
    fn resolve(&self, name: &str) -> Option<ResolvedBinding> {
        if let Some(value) = self
            .expression_bindings
            .borrow()
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
        {
            return Some(value);
        }
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    fn build_ffi_arguments(
        &self,
        arguments: &[ast::Expr],
        bindings: &dyn BindingLookup,
    ) -> Result<Vec<Expr>, Diagnostic> {
        let name = self.build_expr(&arguments[0], Some(semantic::Type::String), bindings)?;
        let ast::ExprKind::BorrowSlice(slice) = &arguments[1].kind else {
            unreachable!("checked std:ffi declaration")
        };
        let source = self.build_expr(&slice.source, None, bindings)?;
        let window = self.borrow_window(
            &source,
            slice.bounds.as_deref(),
            arguments[1].span,
            bindings,
        )?;
        let mut args = vec![name, source, window];
        if let Some(limit) = arguments.get(2) {
            args.push(self.build_expr(limit, None, bindings)?);
        }
        Ok(args)
    }

    fn build_call(
        &self,
        name: &str,
        name_span: crate::source::Span,
        arguments: &[ast::Expr],
        bindings: &dyn BindingLookup,
    ) -> Result<(FunctionId, Vec<Expr>), Diagnostic> {
        let semantic_id = self.model.resolve_function_name(name, name_span)?;
        let function = self.model.function_definition(semantic_id);
        let mut lowered = Vec::with_capacity(arguments.len());
        for (argument, parameter) in arguments.iter().zip(&function.parameters) {
            if let ast::ExprKind::BorrowSlice(slice) = &argument.kind {
                let mut source = self.build_expr(&slice.source, None, bindings)?;
                if !source.indexed_path() {
                    source.span = argument.span;
                }
                if matches!(parameter.ty, semantic::Type::Named(_)) {
                    lowered.push(source);
                    continue;
                }
                let window =
                    self.borrow_window(&source, slice.bounds.as_deref(), argument.span, bindings)?;
                if let Type::Array { element, length } = source.ty {
                    // Project from the binding at the call site. Reading the field
                    // as an ordinary expression would materialize a copy first.
                    let mut path = Vec::new();
                    let mut root = source.kind;
                    while let ExprKind::FieldAccess {
                        type_id,
                        field_id,
                        field_name,
                        base,
                    } = root
                    {
                        path.push(super::FixedField {
                            type_id,
                            field_id,
                            field_name,
                        });
                        root = base.kind;
                    }
                    let ExprKind::Variable { id, name } = root else {
                        return Err(Diagnostic::new(
                            "expected a fixed array binding or field",
                            argument.span,
                        ));
                    };
                    path.reverse();
                    source.ty = Type::DynamicArray { element };
                    source.kind = ExprKind::BorrowFixed {
                        id,
                        name,
                        path,
                        length,
                    };
                }
                lowered.push(source);
                lowered.push(window);
            } else {
                lowered.push(self.build_expr(argument, Some(parameter.ty.clone()), bindings)?);
            }
        }
        Ok((FunctionId(semantic_id.0), lowered))
    }

    fn with_scope<T>(
        &mut self,
        build: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        self.scopes.push(HashMap::new());
        let result = build(self);
        self.scopes.pop();
        result
    }
}

fn ir_type(value: semantic::Type) -> Type {
    match value {
        semantic::Type::Bool => Type::Bool,
        semantic::Type::String => Type::String,
        semantic::Type::Integer(integer) => Type::Integer(integer),
        semantic::Type::F32 => Type::F32,
        semantic::Type::F64 => Type::F64,
        semantic::Type::Named(id) => Type::Named(TypeId(id.0)),
        semantic::Type::DynamicArray { element } => Type::DynamicArray {
            element: Box::new(ir_type(*element)),
        },
        semantic::Type::Array { element, length } => Type::Array {
            element: Box::new(ir_type(*element)),
            length,
        },
    }
}

impl From<ast::UnaryOp> for UnaryOp {
    fn from(value: ast::UnaryOp) -> Self {
        match value {
            ast::UnaryOp::Negate => Self::Negate,
            ast::UnaryOp::Not => Self::Not,
            ast::UnaryOp::BitNot => Self::BitNot,
        }
    }
}

impl From<ast::BinaryOp> for BinaryOp {
    fn from(value: ast::BinaryOp) -> Self {
        match value {
            ast::BinaryOp::Add => Self::Add,
            ast::BinaryOp::Subtract => Self::Subtract,
            ast::BinaryOp::Multiply => Self::Multiply,
            ast::BinaryOp::Divide => Self::Divide,
            ast::BinaryOp::Remainder => Self::Remainder,
            ast::BinaryOp::BitAnd => Self::BitAnd,
            ast::BinaryOp::BitOr => Self::BitOr,
            ast::BinaryOp::BitXor => Self::BitXor,
            ast::BinaryOp::Wrapping(op) => Self::Wrapping(op),
            ast::BinaryOp::ShiftLeft => Self::ShiftLeft,
            ast::BinaryOp::ShiftRight => Self::ShiftRight,
            ast::BinaryOp::Equal => Self::Equal,
            ast::BinaryOp::NotEqual => Self::NotEqual,
            ast::BinaryOp::Less => Self::Less,
            ast::BinaryOp::LessEqual => Self::LessEqual,
            ast::BinaryOp::Greater => Self::Greater,
            ast::BinaryOp::GreaterEqual => Self::GreaterEqual,
        }
    }
}

pub(super) fn numeric_type(ty: &Type) -> crate::types::NumericType {
    use crate::types::NumericType;
    match ty {
        Type::Integer(ty) => NumericType::Integer(*ty),
        Type::F32 => NumericType::F32,
        Type::F64 => NumericType::F64,
        _ => unreachable!("semantic analysis checked numeric conversion types"),
    }
}

const fn is_comparison(op: ast::BinaryOp) -> bool {
    matches!(
        op,
        ast::BinaryOp::Equal
            | ast::BinaryOp::NotEqual
            | ast::BinaryOp::Less
            | ast::BinaryOp::LessEqual
            | ast::BinaryOp::Greater
            | ast::BinaryOp::GreaterEqual
    )
}

#[cfg(test)]
mod tests {
    use crate::ast::{
        BinaryOp as AstBinaryOp, Expr as AstExpr, ExprKind as AstExprKind, Item as AstItem,
        Program as AstProgram, Stmt, StmtKind as AstStmtKind, TypeRef, TypeRefKind, TypeSpec,
    };
    use crate::source::Span;
    use crate::{lexer::lex, parser::parse};

    use super::*;

    fn ast_expr(kind: AstExprKind) -> AstExpr {
        AstExpr {
            kind,
            span: Span::empty(0),
        }
    }

    fn ast_stmt(kind: AstStmtKind) -> Stmt {
        Stmt {
            kind,
            span: Span::empty(0),
        }
    }

    fn ast_item(kind: AstStmtKind) -> AstItem {
        AstItem::Statement(ast_stmt(kind))
    }

    fn explicit_type(name: &str) -> TypeSpec {
        TypeSpec::Explicit(TypeRef {
            kind: TypeRefKind::Named(name.into()),
            span: Span::empty(0),
        })
    }

    #[test]
    fn resolves_contextual_f32_literals() {
        let ast = AstProgram {
            items: vec![ast_item(AstStmtKind::Binding {
                name: "x".into(),
                mutable: false,
                type_spec: explicit_type("f32"),
                value: ast_expr(AstExprKind::Binary {
                    op: AstBinaryOp::Add,
                    left: Box::new(ast_expr(AstExprKind::Float {
                        text: "0.1".into(),
                        explicit_type: None,
                    })),
                    right: Box::new(ast_expr(AstExprKind::Float {
                        text: "0.2".into(),
                        explicit_type: None,
                    })),
                }),
            })],
        };

        let ir = build(&ast).unwrap();
        let StatementKind::Binding { ty, value, .. } = &ir.statements[0].kind else {
            panic!("expected binding")
        };
        assert_eq!(*ty, Type::F32);
        assert_eq!(value.ty, Type::F32);

        let ExprKind::Binary { left, right, .. } = &value.kind else {
            panic!("expected binary")
        };
        assert_eq!(left.ty, Type::F32);
        assert_eq!(right.ty, Type::F32);
    }

    #[test]
    fn infer_defaults_unsuffixed_float_to_f64() {
        let ast = AstProgram {
            items: vec![ast_item(AstStmtKind::Binding {
                name: "x".into(),
                mutable: false,
                type_spec: TypeSpec::Infer,
                value: ast_expr(AstExprKind::Float {
                    text: "0.1".into(),
                    explicit_type: None,
                }),
            })],
        };

        let ir = build(&ast).unwrap();
        let StatementKind::Binding { ty, value, .. } = &ir.statements[0].kind else {
            panic!("expected binding")
        };
        assert_eq!(*ty, Type::F64);
        assert_eq!(value.ty, Type::F64);
    }

    #[test]
    fn resolves_the_minimum_i64_after_parsing_its_sign() {
        let ast = parse(lex("x: i64 = -9223372036854775808;").unwrap()).unwrap();

        let ir = build(&ast).unwrap();
        let StatementKind::Binding { value, .. } = &ir.statements[0].kind else {
            panic!("expected binding")
        };

        assert_eq!(value.kind, ExprKind::Integer(i64::MIN as i128));
        assert_eq!(value.span, Span::new(9, 29));
    }

    #[test]
    fn preserves_expression_spans() {
        let ast = AstProgram {
            items: vec![ast_item(AstStmtKind::Print {
                value: AstExpr {
                    kind: AstExprKind::Binary {
                        op: AstBinaryOp::Add,
                        left: Box::new(AstExpr {
                            kind: AstExprKind::Integer(ast::IntegerLiteral::decimal("1")),
                            span: Span::new(0, 1),
                        }),
                        right: Box::new(AstExpr {
                            kind: AstExprKind::Integer(ast::IntegerLiteral::decimal("2")),
                            span: Span::new(4, 5),
                        }),
                    },
                    span: Span::new(0, 5),
                },
            })],
        };

        let ir = build(&ast).unwrap();
        let StatementKind::Print { value } = &ir.statements[0].kind else {
            panic!("expected print");
        };

        assert_eq!(value.span, Span::new(0, 5));

        let ExprKind::Binary { left, right, .. } = &value.kind else {
            panic!("expected binary expression");
        };

        assert_eq!(left.span, Span::new(0, 1));
        assert_eq!(right.span, Span::new(4, 5));
    }

    #[test]
    fn preserves_statement_spans() {
        let statement_span = Span::new(0, 9);
        let ast = AstProgram {
            items: vec![AstItem::Statement(Stmt {
                kind: AstStmtKind::Print {
                    value: ast_expr(AstExprKind::Integer(ast::IntegerLiteral::decimal("1"))),
                },
                span: statement_span,
            })],
        };

        let ir = build(&ast).unwrap();

        assert_eq!(ir.statements[0].span, statement_span);
    }

    #[test]
    fn assigns_distinct_deterministic_node_ids() {
        let ast = AstProgram {
            items: vec![ast_item(AstStmtKind::Print {
                value: ast_expr(AstExprKind::Binary {
                    op: AstBinaryOp::Add,
                    left: Box::new(ast_expr(AstExprKind::Integer(
                        ast::IntegerLiteral::decimal("1"),
                    ))),
                    right: Box::new(ast_expr(AstExprKind::Integer(
                        ast::IntegerLiteral::decimal("2"),
                    ))),
                }),
            })],
        };

        let first = build(&ast).unwrap();
        let second = build(&ast).unwrap();
        assert_eq!(first, second);

        let statement = &first.statements[0];
        assert_eq!(statement.id, NodeId(0));
        let StatementKind::Print { value } = &statement.kind else {
            panic!("expected print");
        };
        assert_eq!(value.id, NodeId(1));

        let ExprKind::Binary { left, right, .. } = &value.kind else {
            panic!("expected binary expression");
        };
        assert_eq!(left.span, right.span);
        assert_eq!(left.id, NodeId(2));
        assert_eq!(right.id, NodeId(3));
    }
}
