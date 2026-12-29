//! Check all branches first. Only a call reached during evaluation runs the calculation.
use super::*;

pub(crate) fn check_scalar(ty: &ast::TypeRef) -> Result<(), Diagnostic> {
    if let ast::TypeRefKind::Named(name) = &ty.kind
        && matches!(
            ast::Type::from_name(name),
            Some(ast::Type::Bool | ast::Type::Integer(_) | ast::Type::F32 | ast::Type::F64)
        )
    {
        return Ok(());
    }
    Err(Diagnostic::new(
        "const fn requires a numeric or bool type",
        ty.span,
    ))
}

// Array length resolution and ordinary constant evaluation follow the same
// expressions, including the skipped arms of conditionals and loop bodies.
pub(crate) fn const_function_inputs(
    function: &ast::FunctionDefinition,
) -> Result<Vec<&ast::Expr>, Diagnostic> {
    use ast::StmtKind as S;
    let ast::ReturnTypeRef::Value(result) = &function.return_type else {
        return Err(Diagnostic::new(
            "const fn must return a number or bool",
            function.name_span,
        ));
    };
    check_scalar(result)?;
    for p in &function.parameters {
        check_scalar(&p.type_ref)?;
    }
    let mut inputs = Vec::new();
    let mut work: Vec<_> = function.body.iter().rev().collect();
    while let Some(stmt) = work.pop() {
        match &stmt.kind {
            S::Binding {
                type_spec, value, ..
            } => {
                if let ast::TypeSpec::Explicit(ty) = type_spec {
                    check_scalar(ty)?;
                }
                inputs.push(value);
            }
            S::Assignment { target, value } if target.projections.is_empty() => inputs.push(value),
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

pub(super) fn scalar_expression(expr: &ast::Expr, model: &SemanticModel) -> Result<(), Diagnostic> {
    use ast::ExprKind as E;
    if let E::Convert { target, .. } = &expr.kind {
        check_scalar(target)?;
    }
    let scalar = match &expr.kind {
        E::Variable(name) => model.constants.get(name).is_none_or(|(_, ty)| {
            matches!(
                ty,
                semantic::Type::Integer(_)
                    | semantic::Type::Bool
                    | semantic::Type::F32
                    | semantic::Type::F64
            )
        }),
        E::Boolean(_)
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
    if !scalar {
        return Err(Diagnostic::new(
            "const fn expressions require numbers or bool",
            expr.span,
        ));
    }
    Ok(())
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
