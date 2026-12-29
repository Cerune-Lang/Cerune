//! Recheck marked calculations in a closed program. The runtime entry and
//! unmarked functions are never copied. Check every edge before evaluating
//! even the first initializer, including calls skipped by short circuiting.
use super::{ConstantDefinition, Expr, ExprKind, constant_order};
use crate::{
    bytecode::{self as bc, InstructionKind as I},
    ir::{self, LoweringKind, builder},
    vm,
};

pub(in crate::ir::image) fn check_ir(program: &ir::Program) -> Result<(), &'static str> {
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
        .map(|f| {
            let mut uses = Vec::new();
            ir::visit_body(
                &f.body,
                &mut |e| {
                    if let ExprKind::Constant { id, .. } = e.kind {
                        uses.push(id);
                    }
                },
                &mut |_| {},
            );
            (f.is_const, uses)
        })
        .collect();
    let code = bc::lower(program).map_err(|_| "invalid constant function body")?;
    check(
        &program.constant_definitions,
        &code,
        &program.type_definitions,
        declarations,
    )
}

fn scalar(ty: &bc::Type) -> bool {
    matches!(
        ty,
        bc::Type::Integer(_) | bc::Type::F32 | bc::Type::F64 | bc::Type::Bool
    )
}

// The ordinary image reader has checked operand types, jumps and slots.
// This narrower list also excludes effects in unreachable instructions.
fn local(op: &I) -> bool {
    matches!(
        op,
        I::PushBool(_)
            | I::PushInteger(..)
            | I::PushF32(_)
            | I::PushF64(_)
            | I::Load(_)
            | I::Store(_)
            | I::Assign(_)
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
            | I::Return { has_value: true }
    )
}

pub(in crate::ir::image) fn check(
    constants: &[ConstantDefinition],
    code: &bc::BytecodeProgram,
    types: &[ir::TypeDefinition],
    declarations: Vec<(bool, Vec<usize>)>,
) -> Result<(), &'static str> {
    let count = constants.len();
    let mut edges = vec![Vec::new(); count + declarations.len()];
    let mut pending = Vec::new();
    let mut table = vec![None; declarations.len()];
    let mut compiled = Vec::new();
    for (id, (marked, _)) in declarations.iter().enumerate() {
        if *marked {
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
            || !f.slots.iter().all(|s| scalar(&s.ty))
            || !matches!(&f.return_type, bc::ReturnType::Value(ty) if scalar(ty))
        {
            return Err("invalid const fn signature");
        }
        let deps = &mut edges[count + id];
        for &used in &declarations[id].1 {
            if used >= count {
                return Err("unknown constant in const fn");
            }
            deps.push((used, f.declaration));
        }
        for step in &f.instructions {
            if let I::Call {
                function_id: to, ..
            } = step.kind
            {
                let callee = code.functions.get(to).ok_or("unknown const fn")?;
                if !declarations[to].0 && callee.lowering != Some(LoweringKind::IfValue) {
                    return Err("const fn calls an ordinary function");
                }
                deps.push((count + to, f.declaration));
                pending.push(to);
            } else if !local(&step.kind) {
                return Err("unsupported operation in const fn");
            }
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
                invalid |= !declarations[id].0
                    || *function_name != f.name
                    || f.return_type != bc::ReturnType::Value(e.ty.clone().into())
                    || f.parameter_count != arguments.len()
                    || arguments
                        .iter()
                        .zip(&f.slots)
                        .any(|(a, s)| bc::Type::from(a.ty.clone()) != s.ty);
                edges[index].push((count + id, e.span));
                *function_id = ir::FunctionId(*target);
                called = true;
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
    for (c, expected, init) in wrappers {
        if !(1..=builder::STEP_LIMIT).contains(&expected) {
            return Err("invalid constant instruction count");
        }
        program.function_definitions.clear();
        program.function_definitions.push(init);
        ir::aggregates::lower_after(&mut program, first)
            .map_err(|_| "invalid constant expression")?;
        ir::ownership::lower_after(&mut program, Default::default(), first);
        let mut calculation = bc::lower(&program).map_err(|_| "invalid constant bytecode")?;
        compiled.append(&mut calculation.functions);
        calculation.functions = compiled;
        let (value, steps) = vm::evaluate_constant_at(&calculation, first, expected)
            .map_err(|_| "invalid constant evaluation")?;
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
