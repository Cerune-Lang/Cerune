//! Check all branches first. Only a call reached during evaluation runs the calculation.
use super::*;

pub(crate) fn is_constant_builtin(name: &str) -> bool {
    matches!(name, "byte_len" | "array_len" | "concat")
}

pub(crate) fn check_scalar(ty: &ast::TypeRef) -> Result<(), Diagnostic> {
    if let ast::TypeRefKind::Named(name) = &ty.kind
        && ast::Type::from_name(name).is_some()
    {
        return Ok(());
    }
    Err(Diagnostic::new(
        "const fn requires a number, bool, string or fixed array of these values",
        ty.span,
    ))
}

// A conversion still takes a scalar target. Array declarations may use a
// constant length that the length resolver has yet to evaluate.
fn check_value_type(mut ty: &ast::TypeRef) -> Result<(), Diagnostic> {
    while let ast::TypeRefKind::Array { element, .. }
    | ast::TypeRefKind::ArrayConstant { element, .. } = &ty.kind
    {
        ty = element;
    }
    check_scalar(ty)
}

// Array length resolution and ordinary constant evaluation follow the same
// expressions, including the skipped arms of conditionals and loop bodies.
pub(crate) fn const_function_inputs(
    function: &ast::FunctionDefinition,
) -> Result<Vec<&ast::Expr>, Diagnostic> {
    use ast::StmtKind as S;
    let ast::ReturnTypeRef::Value(result) = &function.return_type else {
        return Err(Diagnostic::new(
            "const fn must return a number, bool, string or fixed array",
            function.name_span,
        ));
    };
    check_value_type(result)?;
    for p in &function.parameters {
        check_value_type(&p.type_ref)?;
    }
    let mut inputs = Vec::new();
    let mut work: Vec<_> = function.body.iter().rev().collect();
    while let Some(stmt) = work.pop() {
        match &stmt.kind {
            S::Binding {
                type_spec, value, ..
            } => {
                if let ast::TypeSpec::Explicit(ty) = type_spec {
                    check_value_type(ty)?;
                }
                inputs.push(value);
            }
            S::Assignment { target, value } => {
                for ast::AssignmentProjection::Index { index, .. } in &target.projections {
                    inputs.push(index);
                }
                inputs.push(value);
            }
            S::Return { value: Some(value) } => inputs.push(value),
            S::If {
                condition,
                then_body,
                else_body,
            } => {
                inputs.push(condition);
                work.extend(else_body.iter().rev());
                work.extend(then_body.iter().rev());
            }
            S::While { condition, body } => {
                inputs.push(condition);
                work.extend(body.iter().rev());
            }
            S::For {
                initializer,
                condition,
                update,
                body,
            } => {
                inputs.push(condition);
                work.push(update);
                work.extend(body.iter().rev());
                work.push(initializer);
            }
            S::ForEach {
                index,
                element,
                mode,
                value,
                body,
                header_span,
            } => {
                if !matches!(mode, ast::IterationMode::Snapshot) {
                    return Err(Diagnostic::new(
                        "const fn for-in requires a fixed array passed by value",
                        *header_span,
                    ));
                }
                for binding in index.iter().chain(std::iter::once(element)) {
                    if let ast::TypeSpec::Explicit(ty) = &binding.type_spec {
                        check_value_type(ty)?;
                    }
                }
                inputs.push(value);
                work.extend(body.iter().rev());
            }
            S::Break | S::Continue => {}
            _ => {
                return Err(Diagnostic::new(
                    "const fn allows local calculations, branches, loops and a return value",
                    stmt.span,
                ));
            }
        }
    }
    Ok(inputs)
}

pub(super) fn check_expression(expr: &ast::Expr, model: &SemanticModel) -> Result<(), Diagnostic> {
    use ast::ExprKind as E;
    if let E::Convert { target, .. } = &expr.kind {
        check_scalar(target)?;
    }
    let allowed = match &expr.kind {
        E::Variable(name) => model.constants.get(name).is_none_or(|(_, ty)| {
            let mut ty = ty;
            while let semantic::Type::Array { element, .. } = ty {
                ty = element;
            }
            matches!(
                ty,
                semantic::Type::Integer(_)
                    | semantic::Type::Bool
                    | semantic::Type::String
                    | semantic::Type::F32
                    | semantic::Type::F64
            )
        }),
        E::Boolean(_)
        | E::String(_)
        | E::Array(_)
        | E::Index { .. }
        | E::Float { .. }
        | E::Integer(_)
        | E::Unary { .. }
        | E::Logical { .. }
        | E::Binary { .. }
        | E::Convert { .. }
        | E::Conditional { .. }
        | E::Call { .. } => true,
        _ => false,
    };
    if !allowed {
        return Err(Diagnostic::new(
            "const fn expressions require numbers, bool, string or fixed arrays of these values",
            expr.span,
        ));
    }
    Ok(())
}

// A frozen array stores one expression for every element, including each
// nested array. For [[i64; 3]; 2] that is 2 rows plus 2 * 3 integers.
fn check_array_size(mut ty: &Type, span: crate::source::Span) -> Result<(), Diagnostic> {
    let mut level = 1usize;
    let mut total = 0usize;
    while let Type::Array { element, length } = ty {
        level = level.saturating_mul(*length);
        total = total.saturating_add(level);
        if total > 100_000 {
            return Err(Diagnostic::new(
                "const fn array exceeds 100000 elements including nested arrays",
                span,
            ));
        }
        ty = element;
    }
    Ok(())
}

pub(super) fn check_array_sizes(
    source: &ast::FunctionDefinition,
    function: &FunctionDefinition,
) -> Result<(), Diagnostic> {
    for (declared, parameter) in source.parameters.iter().zip(&function.parameters) {
        check_array_size(&parameter.ty, declared.type_ref.span)?;
    }
    if let (ast::ReturnTypeRef::Value(declared), ReturnType::Value(ty)) =
        (&source.return_type, &function.return_type)
    {
        check_array_size(ty, declared.span)?;
    }
    let mut result = Ok(());
    crate::ir::visit_body(
        &function.body,
        &mut |expr| {
            if result.is_ok() {
                result = check_array_size(&expr.ty, expr.span);
            }
        },
        &mut |_| {},
    );
    result
}

// Runtime function IDs belong to the complete program. In this temporary
// program slot zero holds the initializer. Copy only its reachable functions.
pub(super) fn attach(
    program: &mut Program,
    bodies: &HashMap<FunctionId, FunctionDefinition>,
) -> Result<bool, Diagnostic> {
    use crate::ir::aggregates::visit_body;
    if bodies.is_empty() {
        return Ok(false);
    }
    let mut ids = HashMap::new();
    let mut i = 0;
    while i < program.function_definitions.len() {
        let mut pending = Vec::new();
        visit_body(
            &mut program.function_definitions[i].body,
            &mut |expr| {
                if let ExprKind::Call { function_id, .. } = &mut expr.kind {
                    let next = FunctionId(ids.len() + 1);
                    *function_id = *ids.entry(*function_id).or_insert_with(|| {
                        pending.push((*function_id, next, expr.span));
                        next
                    });
                }
            },
            &mut |_| {},
        );
        for (id, target, span) in pending {
            let mut body = bodies
                .get(&id)
                .ok_or_else(|| Diagnostic::new("expected a const fn", span))?
                .clone();
            body.id = target;
            program.function_definitions.push(body);
        }
        i += 1;
    }
    Ok(!ids.is_empty())
}

pub(in crate::ir) const STEP_LIMIT: usize = 100_000;

pub(super) fn describe_calls(calls: &[crate::bytecode::InstructionOrigin]) -> String {
    use std::fmt::Write;
    let mut message = String::new();
    for site in calls {
        if let crate::bytecode::InstructionOrigin::Source { span, .. } = site {
            write!(
                message,
                " [call source={} bytes={}..{}]",
                span.source_id().index(),
                span.start(),
                span.end()
            )
            .unwrap();
        }
    }
    message
}
