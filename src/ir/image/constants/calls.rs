//! Check each const fn and its generated helpers before running an
//! initializer, including calls skipped by short circuiting.
use super::{ConstantDefinition, Expr, ExprKind, constant_order};
use crate::{
    bytecode::{self as bc, InstructionKind as I},
    ir::{self, LoweringKind, builder},
    vm,
};
use std::collections::HashSet;

// Bytecode omits statements after a return, break or continue. Collect the
// dependencies and check operations in the complete saved body first.
pub(in crate::ir::image) struct Declaration {
    pub marked: bool,
    pub constants: Vec<usize>,
    pub calls: Vec<usize>,
    pub valid: bool,
}

impl Declaration {
    fn from_ir(f: &ir::FunctionDefinition, types: &[ir::TypeDefinition]) -> Self {
        use ir::{ExprKind as E, StatementKind as S};
        let mut constants = Vec::new();
        let mut calls = Vec::new();
        let mut managers = Vec::new();
        let mut expressions = true;
        let mut statements = true;
        ir::visit_body(
            &f.body,
            &mut |e| {
                // Lowering can discard declarations after a return. Check the
                // type here while the full saved expression is still available.
                if matches!(e.ty, ir::Type::Named(_) | ir::Type::Array { .. })
                    && (f.is_const || f.lowering.is_some())
                {
                    expressions &= ir::constant_records::check(&e.ty, types).is_ok();
                }
                match e.kind {
                    E::Constant { id, .. } => constants.push(id),
                    E::Call { function_id, .. } => calls.push(function_id.0),
                    E::Construct { .. }
                    | E::FieldAccess { .. }
                    | E::String(_)
                    | E::StringConcat { .. }
                    | E::StringByteLength { .. }
                    | E::StringByteAt { .. }
                    | E::Boolean(_)
                    | E::Integer(_)
                    | E::Float { .. }
                    | E::Variable { .. }
                    | E::Unary { .. }
                    | E::Logical { .. }
                    | E::Binary { .. }
                    | E::ConvertInteger { .. }
                    | E::ConvertNumeric { .. }
                    | E::Array(_)
                    | E::Index { .. }
                    | E::ArrayLength { .. } => {}
                    _ => expressions = false,
                }
            },
            &mut |s| {
                if let S::Call { function_id, .. } = s.kind {
                    managers.push(function_id.0);
                    return;
                }
                if matches!(s.kind, S::Binding { borrowed: true, .. }) {
                    statements &= f.lowering == Some(LoweringKind::OwnershipExpression);
                    return;
                }
                statements &= matches!(
                    s.kind,
                    S::Binding {
                        borrowed: false,
                        ..
                    } | S::Assignment { .. }
                        | S::StringManage { .. }
                        | S::Return { .. }
                        | S::If { .. }
                        | S::While { .. }
                        | S::For { .. }
                        | S::Break
                        | S::Continue
                );
            },
        );
        calls.extend(managers);
        Self {
            marked: f.is_const,
            constants,
            calls,
            valid: expressions && statements && f.parameters.iter().all(|p| p.borrow.is_none()),
        }
    }
}

pub(in crate::ir::image) fn check_ir(
    program: &ir::Program,
    match_helpers: &HashSet<usize>,
) -> Result<(), &'static str> {
    if !program.function_definitions.iter().any(|f| f.is_const)
        && !program
            .constant_definitions
            .iter()
            .any(|c| c.evaluation_steps.is_some())
    {
        return Ok(());
    }
    let declarations = program
        .function_definitions
        .iter()
        .map(|f| Declaration::from_ir(f, &program.type_definitions))
        .collect();
    let code = bc::lower(program).map_err(|_| "invalid constant function body")?;
    check(
        &program.constant_definitions,
        &code,
        &program.type_definitions,
        declarations,
        match_helpers,
        &ir::constant_usage::functions(program),
    )
}

fn calculation_type(ty: &bc::Type, types: &[ir::TypeDefinition]) -> bool {
    ir::constant_records::check(&bc::runtime_type(ty), types).is_ok()
}

// The ordinary image reader has checked operand types, jumps and slots.
// This narrower list also excludes effects in unreachable instructions.
fn local(op: &I, types: &[ir::TypeDefinition]) -> bool {
    match op {
        I::Construct { type_id, .. } | I::FieldGet { type_id, .. } => {
            return calculation_type(&bc::Type::Named(*type_id), types);
        }
        I::ConstructArray { element, length }
        | I::Index { element, length }
        | I::ArrayLength { element, length } => {
            return ir::constant_records::check(
                &ir::Type::Array {
                    element: Box::new(bc::runtime_type(element)),
                    length: *length,
                },
                types,
            )
            .is_ok();
        }
        I::ArrayCheck { path, .. } | I::ArrayAssign { path, .. } => {
            return path
                .iter()
                .all(|at| at.length.is_some() && calculation_type(&at.element, types));
        }
        _ => {}
    }
    matches!(
        op,
        I::PushString(_)
            | I::StringByteAt
            | I::StringByteLength
            | I::StringConcat
            | I::StringManage { .. }
            | I::PushBool(_)
            | I::PushInteger(..)
            | I::PushF32(_)
            | I::PushF64(_)
            | I::Load(_)
            | I::Store(_)
            | I::Assign(_)
            | I::Call { .. }
            | I::ConvertInteger { .. }
            | I::ConvertNumeric { .. }
            | I::Jump(_)
            | I::JumpIfFalse(_)
            | I::Add(_)
            | I::Subtract(_)
            | I::Multiply(_)
            | I::Divide(_)
            | I::Remainder(_)
            | I::BitAnd(_)
            | I::BitOr(_)
            | I::BitXor(_)
            | I::Wrapping(..)
            | I::ShiftLeft(_)
            | I::ShiftRight(_)
            | I::BitNot(_)
            | I::Equal(_)
            | I::NotEqual(_)
            | I::Less(_)
            | I::LessEqual(_)
            | I::Greater(_)
            | I::GreaterEqual(_)
            | I::Negate(_)
            | I::Not
            | I::Return { .. }
    )
}

pub(in crate::ir::image) fn check(
    constants: &[ConstantDefinition],
    code: &bc::BytecodeProgram,
    types: &[ir::TypeDefinition],
    declarations: Vec<Declaration>,
    match_helpers: &HashSet<usize>,
    function_values: &[ir::constant_usage::Values],
) -> Result<(), &'static str> {
    let count = constants.len();
    let mut edges = vec![Vec::new(); count + declarations.len()];
    let mut pending = Vec::new();
    let mut table = vec![None; declarations.len()];
    let mut compiled = Vec::new();
    for (id, declaration) in declarations.iter().enumerate() {
        // A match written directly in an initializer has its own checked
        // list of helpers. Match expressions inside a const fn follow the
        // same dependency walk as if expressions in that function.
        if match_helpers.contains(&id) {
            if declaration.marked
                || !declaration.constants.is_empty()
                || declaration
                    .calls
                    .iter()
                    .any(|callee| !match_helpers.contains(callee))
            {
                return Err("invalid dependency in a constant match");
            }
            table[id] = Some(compiled.len());
            compiled.push(code.functions[id].clone());
        } else if declaration.marked {
            if code.functions[id].lowering.is_some() {
                return Err("marked a helper as const fn");
            }
            pending.push(id);
        }
    }
    while let Some(id) = pending.pop() {
        if table[id].is_some() {
            continue;
        }
        table[id] = Some(compiled.len());
        let f = &code.functions[id];
        if f.external.is_some()
            || !f.slots.iter().all(|s| calculation_type(&s.ty, types))
            || !match &f.return_type {
                bc::ReturnType::Value(ty) => calculation_type(ty, types),
                bc::ReturnType::Void => matches!(
                    f.lowering,
                    Some(LoweringKind::OwnershipRetain | LoweringKind::OwnershipRelease)
                ),
            }
        {
            return Err("invalid const fn signature");
        }
        let declaration = &declarations[id];
        if !declaration.valid || !f.instructions.iter().all(|step| local(&step.kind, types)) {
            return Err("unsupported operation in const fn");
        }
        let deps = &mut edges[count + id];
        for &used in &declaration.constants {
            if used >= count {
                return Err("unknown constant in const fn");
            }
            deps.push((used, f.declaration));
        }
        for &to in &declaration.calls {
            let callee = code.functions.get(to).ok_or("unknown const fn")?;
            if match_helpers.contains(&to) {
                return Err("const fn calls an initializer match helper");
            }
            if !declarations[to].marked
                && !matches!(
                    callee.lowering,
                    Some(
                        LoweringKind::IfValue
                            | LoweringKind::MatchBinding
                            | LoweringKind::MatchSelect
                            | LoweringKind::AggregateEquality
                            | LoweringKind::OwnershipExpression
                            | LoweringKind::OwnershipReplace
                            | LoweringKind::OwnershipRetain
                            | LoweringKind::OwnershipRelease
                    )
                )
            {
                return Err("const fn calls an ordinary function");
            }
            deps.push((count + to, f.declaration));
            pending.push(to);
        }
        compiled.push(f.clone());
    }
    for f in &mut compiled {
        for step in &mut f.instructions {
            if let I::Call { function_id, .. } = &mut step.kind {
                *function_id = table[*function_id].ok_or("unknown const fn")?;
            }
        }
    }
    let mut wrappers = Vec::new();
    for (index, c) in constants.iter().enumerate() {
        let mut init = c.initializer.clone();
        let mut called = false;
        let mut calls_managed = false;
        let mut invalid = false;
        ir::aggregates::visit_expr(&mut init, &mut |e| match &mut e.kind {
            ExprKind::Constant { id, .. } => edges[index].push((*id, e.span)),
            ExprKind::Call {
                function_id,
                function_name,
                arguments,
            } if c.evaluation_steps.is_some() => {
                let id = function_id.0;
                let Some(Some(target)) = table.get(id) else {
                    invalid = true;
                    return;
                };
                let f = &compiled[*target];
                let matched = match_helpers.contains(&id)
                    && f.lowering == Some(LoweringKind::MatchBinding)
                    && arguments.is_empty()
                    && e.ty == ir::Type::Integer(ir::IntegerType::I64);
                invalid |= !(declarations[id].marked || matched)
                    || *function_name != f.name
                    || f.return_type != bc::ReturnType::Value(e.ty.clone().into())
                    || f.parameter_count != arguments.len()
                    || arguments
                        .iter()
                        .zip(&f.slots)
                        .any(|(a, s)| bc::Type::from(a.ty.clone()) != s.ty);
                edges[index].push((count + id, e.span));
                *function_id = ir::FunctionId(*target);
                called |= declarations[id].marked;
                calls_managed |= declarations[id].marked
                    && function_values[id] != ir::constant_usage::Values::Scalars;
            }
            _ => {}
        });
        if invalid || called != c.evaluation_steps.is_some() {
            return Err("invalid constant initializer call");
        }
        if let Some(expected) = c.evaluation_steps {
            let id = ir::FunctionId(compiled.len());
            wrappers.push((
                c,
                expected,
                calls_managed,
                builder::initializer_function(id, init.id, c.span, init),
            ));
        }
    }
    constant_order(&edges, |id| {
        if id < count {
            Some(&constants[id].name)
        } else {
            let f = &code.functions[id - count];
            f.lowering.is_none().then_some(f.name.as_str())
        }
    })
    .map_err(|_| "cyclic or too deep constant function dependency")?;
    if wrappers.is_empty() {
        return Ok(());
    }
    let first = compiled.len();
    let mut program = ir::Program {
        constant_definitions: Vec::new(),
        function_definitions: Vec::new(),
        type_definitions: types.to_vec(),
        statements: Vec::new(),
        array_heap_limit: ir::DEFAULT_ARRAY_HEAP_LIMIT,
        string_heap_limit: ir::DEFAULT_STRING_HEAP_LIMIT,
    };
    // Compile each initializer in isolation, as the source compiler does.
    // A concat in one initializer must not add ownership instructions to
    // array comparisons in another. Reuse the checked function table.
    for (c, expected, calls_managed, init) in wrappers {
        if !(1..=builder::STEP_LIMIT).contains(&expected) {
            return Err("invalid constant instruction count");
        }
        program.function_definitions.clear();
        program.function_definitions.push(init);
        ir::aggregates::lower_after(&mut program, first)
            .map_err(|_| "invalid constant expression")?;
        ir::ownership::lower_initializer(&mut program, first, calls_managed);
        let mut calculation = bc::lower(&program).map_err(|_| "invalid constant bytecode")?;
        compiled.append(&mut calculation.functions);
        calculation.functions = compiled;
        let (value, steps) =
            vm::evaluate_constant_at(&calculation, first, expected).map_err(|error| {
                if error.string_concat_limit {
                    "constant string concatenation limit exceeded"
                } else if error.string_result_limit {
                    "constant string result limit exceeded"
                } else if error.record_field_limit {
                    "constant record field limit exceeded"
                } else if error.array_update_limit {
                    "constant array update limit exceeded"
                } else {
                    "invalid constant evaluation"
                }
            })?;
        if steps != expected || !agrees(&value, &c.value) {
            return Err("constant result or instruction count differs");
        }
        compiled = calculation.functions;
        compiled.truncate(first);
    }
    Ok(())
}

fn agrees(value: &vm::Value, frozen: &Expr) -> bool {
    use ExprKind as E;
    use vm::Value as V;
    match (value, &frozen.kind) {
        (V::Bool(b), E::Boolean(expected)) => b == expected,
        (V::String(text), E::String(expected)) => text.text() == *expected,
        (V::Integer(n, _), E::Integer(expected)) => n == expected,
        (V::F32(n), E::Float { text }) => builder::float_text(f64::from(*n)) == *text,
        (V::F64(n), E::Float { text }) => builder::float_text(*n) == *text,
        (V::Array { values, .. }, E::Array(items)) => {
            values.len() == items.len() && values.iter().zip(items).all(|(v, item)| agrees(v, item))
        }
        (
            V::Aggregate { fields: values, .. },
            E::Construct {
                base: None, fields, ..
            },
        ) => {
            values.len() == fields.len()
                && values.iter().zip(fields).all(|(v, f)| agrees(v, &f.value))
        }
        _ => false,
    }
}
