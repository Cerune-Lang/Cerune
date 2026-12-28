//! 完成済みHIRの choose と advance をKの入力項に写します。
use cerune_lang::{
    ir::{
        self, BinaryOp, Expr, ExprKind, LogicalOp, NodeId, ReturnType, Statement, StatementKind,
        Type,
    },
    source::Span,
    types::IntegerType,
};

fn site(id: NodeId, span: Span) -> String {
    format!(
        "site({},{},{},{})",
        id.0,
        span.source_id().index(),
        span.start(),
        span.end()
    )
}

fn expression(expr: &Expr, param: ir::BindingId) -> Result<String, String> {
    let u8_type = Type::Integer(IntegerType::U8);
    match (&expr.kind, &expr.ty) {
        (ExprKind::Integer(n), ty) if *ty == u8_type && (0..=255).contains(n) => {
            Ok(format!("num({n})"))
        }
        (ExprKind::Variable { id, .. }, ty) if *ty == u8_type && *id == param => {
            Ok("argument".into())
        }
        (ExprKind::Variable { id, .. }, ty) if *ty == u8_type => Ok(format!("local({})", id.0)),
        (
            ExprKind::Binary {
                op: BinaryOp::Add,
                left,
                right,
            },
            ty,
        ) if *ty == u8_type => Ok(format!(
            "add({}, {}, {})",
            site(expr.id, expr.span),
            expression(left, param)?,
            expression(right, param)?
        )),
        (
            ExprKind::Binary {
                op: BinaryOp::Less,
                left,
                right,
            },
            Type::Bool,
        ) => Ok(format!(
            "lt({}, {})",
            expression(left, param)?,
            expression(right, param)?
        )),
        (
            ExprKind::Logical {
                op: LogicalOp::And,
                left,
                right,
            },
            Type::Bool,
        ) => Ok(format!(
            "andThen({}, {})",
            expression(left, param)?,
            expression(right, param)?
        )),
        _ => Err(format!("unsupported expression at node {}", expr.id.0)),
    }
}

fn body(statements: &[Statement], param: ir::BindingId) -> Result<String, String> {
    let mut rest = None;
    for stmt in statements.iter().rev() {
        let item = statement(stmt, param)?;
        rest = Some(match rest {
            None => item,
            Some(tail) => format!("seq({item}, {tail})"),
        });
    }
    Ok(rest.unwrap_or_else(|| "done".into()))
}

fn statement(stmt: &Statement, param: ir::BindingId) -> Result<String, String> {
    let u8_type = Type::Integer(IntegerType::U8);
    match &stmt.kind {
        StatementKind::Binding {
            id,
            ty,
            value,
            borrowed: false,
            ..
        } if *ty == u8_type => Ok(format!("store({}, {})", id.0, expression(value, param)?)),
        StatementKind::Assignment { target, value }
            if target.id != param && target.projections.is_empty() && target.ty == u8_type =>
        {
            Ok(format!(
                "store({}, {})",
                target.id.0,
                expression(value, param)?
            ))
        }
        StatementKind::For {
            initializer,
            condition,
            update,
            body: statements,
        } => Ok(format!(
            "seq({}, loop({}, doUpdate({}), {}))",
            statement(initializer, param)?,
            expression(condition, param)?,
            statement(update, param)?,
            body(statements, param)?
        )),
        StatementKind::While {
            condition,
            body: statements,
        } => Ok(format!(
            "loop({}, recheck, {})",
            expression(condition, param)?,
            body(statements, param)?
        )),
        StatementKind::Continue => Ok("skipRest".into()),
        StatementKind::Break => Ok("leaveLoop".into()),
        StatementKind::If {
            condition,
            then_body,
            else_body,
            ..
        } => Ok(format!(
            "when({}, {}, {}, {})",
            site(condition.id, condition.span),
            expression(condition, param)?,
            body(then_body, param)?,
            body(else_body, param)?
        )),
        StatementKind::Return { value: Some(value) } => Ok(format!(
            "ret({}, {})",
            site(stmt.id, stmt.span),
            expression(value, param)?
        )),
        _ => Err(format!("unsupported statement at node {}", stmt.id.0)),
    }
}

fn export(source: &str, name: &str) -> Result<String, String> {
    let hir = cerune_lang::compile_to_ir(source).map_err(|e| e.message().to_string())?;
    let f = hir
        .function_definitions
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| format!("missing {name}"))?;
    let [param] = f.parameters.as_slice() else {
        return Err("expected one parameter".into());
    };
    let u8_type = Type::Integer(IntegerType::U8);
    if f.lowering.is_some()
        || param.borrow.is_some()
        || param.ty != u8_type
        || f.return_type != ReturnType::Value(u8_type)
    {
        return Err(format!("expected a source function {name}(u8) -> u8"));
    }
    body(&f.body, param.id)
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (source, name) = match (args.next().as_deref(), args.next()) {
        (None | Some("branch"), None) => (include_str!("../lean/branch.ceru"), "choose"),
        (Some("for_control"), None) => (include_str!("../lean/for_control.ceru"), "advance"),
        (Some("for_update_failure"), None) => {
            (include_str!("../lean/for_update_failure.ceru"), "advance")
        }
        (Some("loop"), None) => (include_str!("../lean/loop.ceru"), "advance"),
        (Some("loop_control"), None) => (include_str!("../lean/loop_control.ceru"), "advance"),
        (Some("nested_loop_control"), None) => {
            (include_str!("../lean/nested_loop_control.ceru"), "advance")
        }
        _ => return Err("expected branch, for_control, for_update_failure, loop, loop_control or nested_loop_control".into()),
    };
    println!("{}", export(source, name)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_term_follows_hir_bindings_and_update_expression() {
        let source = include_str!("../lean/for_control.ceru");
        let term = export(source, "advance").unwrap();
        let changed = export(&source.replace("index + 1", "index + 2"), "advance").unwrap();
        // A one-digit edit preserves every source offset. Only the update operand changes.
        assert_eq!(term.matches("doUpdate(").count(), 1);
        assert!(term.contains("local(2), num(1))"));
        assert_eq!(
            changed,
            term.replacen("local(2), num(1))", "local(2), num(2))", 1)
        );
        assert!(term.contains("skipRest"));
        assert!(term.contains("leaveLoop"));
    }

    #[test]
    fn nested_while_rechecks_each_condition_without_a_for_update() {
        let source = include_str!("../lean/nested_loop_control.ceru");
        let term = export(source, "advance").unwrap();
        assert_eq!(term.matches("recheck").count(), 2);
        assert!(!term.contains("doUpdate("));
        assert_eq!(term.matches("skipRest").count(), 1);
        assert_eq!(term.matches("leaveLoop").count(), 1);
        let changed = export(&source.replace("inner < 3", "inner < 4"), "advance").unwrap();
        assert_eq!(changed, term.replace("num(3)", "num(4)"));
        assert_ne!(term, changed);
    }

    #[test]
    fn unsupported_loop_expressions_and_statements_are_rejected() {
        let source = include_str!("../lean/for_control.ceru");
        for change in [
            source.replace("index + 1", "index * 2"),
            source.replace("continue;", "print(index); continue;"),
        ] {
            assert!(
                export(&change, "advance")
                    .unwrap_err()
                    .contains("unsupported")
            );
        }
    }
}
