mod arguments;
mod array;
mod call;
mod conversion;
mod database;
mod emit;
mod failure;
mod files;
mod heap;
mod input;
mod integer;
pub mod ir;
mod lower;
mod output;
mod process;
pub use super::x86_64::Target;
mod rounding;
mod runtime_entry;
mod sequence;
mod string;
mod tcp;
mod trace;
mod unsigned;
mod utf8;

pub use emit::emit;

use crate::{diagnostic::Diagnostic, ir as cerune_ir};

pub fn emit_c(program: &cerune_ir::Program) -> Result<String, Diagnostic> {
    configured(program, None, None, false)
}

/// 呼出し深さを明示したCを生成します。物理stackの安全範囲を保証しません。
/// 通常のRust API emit_cの動作は変更しません。
pub fn emit_c_with_call_limit(
    program: &cerune_ir::Program,
    limit: std::num::NonZeroU32,
) -> Result<String, Diagnostic> {
    configured(program, None, Some(limit), false)
}

/// 子プロセスABIのtargetを明示してCを生成します。リンクは呼出し側が行います。
pub fn emit_c_with_target(
    program: &cerune_ir::Program,
    target: Target,
    limit: Option<std::num::NonZeroU32>,
) -> Result<String, Diagnostic> {
    configured(program, Some(target), limit, false)
}

/// 実行時に明示された記録先へtrace-v1を保存できるCを生成します。
pub fn emit_c_with_trace(
    program: &cerune_ir::Program,
    target: Option<Target>,
    limit: std::num::NonZeroU32,
) -> Result<String, Diagnostic> {
    configured(program, target, Some(limit), true)
}

fn configured(
    program: &cerune_ir::Program,
    target: Option<Target>,
    limit: Option<std::num::NonZeroU32>,
    trace: bool,
) -> Result<String, Diagnostic> {
    if target.is_none()
        && let Some((operation, span)) = crate::codegen::support::first_tcp(program)
    {
        return Err(Diagnostic::new(
            format!("C tcp.{operation} requires an explicit --target and TCP runtime archive"),
            span,
        ));
    }
    if target.is_none()
        && let Some(span) = program.first_database_span()
    {
        return Err(Diagnostic::new(
            "C db.run requires an explicit --target and SQLite runtime archive".to_owned(),
            span,
        ));
    }
    if target.is_none()
        && let Some(span) = program.first_process_span()
    {
        return Err(Diagnostic::new(
            "C subprocess execution requires an explicit --target and runtime archive".to_owned(),
            span,
        ));
    }
    crate::codegen::support::reject_executor_calls(program, "C")?;
    let mut module = lower::lower_with_call_limit(program, limit);
    module.process_target = target;
    Ok(emit::emit_with_trace(&module, trace))
}

#[cfg(test)]
mod tests {
    use crate::compile_to_ir;

    use super::{
        emit_c,
        ir::{BinaryOp, ExprKind, Statement},
        lower,
    };

    #[test]
    fn keeps_call_branch_and_return_sites_after_sequencing() {
        use crate::ir::{ExprKind as HExpr, StatementKind as HStmt};
        let source = "fn leaf(x: bool)->bool { return x; }
                      fn main()->void { if leaf(true) { return; } }";
        let hir = compile_to_ir(source).unwrap();
        let module = super::lower::lower_with_call_limit(&hir, std::num::NonZeroU32::new(8));
        for (c, h) in module.functions.iter().zip(&hir.function_definitions) {
            assert_eq!(c.declaration, h.span);
        }
        let leaf = &hir.function_definitions[0];
        let Statement::Return {
            origin,
            value: Some(value),
        } = &module.functions[0].body[0]
        else {
            panic!("leaf return")
        };
        assert_eq!(
            (origin.node_id, origin.span),
            (leaf.body[0].id, leaf.body[0].span)
        );
        assert_eq!(&source[origin.span.start()..origin.span.end()], "return x;");
        assert_ne!(origin.node_id, value.origin.node_id);
        let main = module.explicit_main.unwrap();
        let HStmt::If {
            condition,
            then_body,
            ..
        } = &hir.function_definitions[main].body[0].kind
        else {
            panic!("HIR if")
        };
        assert!(matches!(condition.kind, HExpr::Call { .. }));
        let Statement::If {
            condition: c,
            then_body: arm,
            ..
        } = &module.functions[main].body[0]
        else {
            panic!("C if")
        };
        assert_eq!(c.origin, condition.into());
        let Statement::Return {
            origin,
            value: None,
        } = &arm[0]
        else {
            panic!("void return")
        };
        assert_eq!(
            (origin.node_id, origin.span),
            (then_body[0].id, then_body[0].span)
        );
    }

    #[test]
    fn lowers_binding_to_c_ir() {
        let program = compile_to_ir("x: f32 = 0.1 + 0.2;").unwrap();
        let module = lower::lower_with_call_limit(&program, None);

        assert!(matches!(
            &module.statements[0],
            Statement::Binding {
                ty: super::ir::Type::Float,
                ..
            }
        ));
    }

    #[test]
    fn emits_contextual_f32_literals() {
        let program = compile_to_ir(
            "x: f32 = 0.1 + 0.2;
             print(x);",
        )
        .unwrap();

        let c = emit_c(&program).unwrap();

        assert!(c.contains("float cerune_binding_0_x = (0.1f + 0.2f);"));
    }

    #[test]
    fn generated_c_disables_clang_and_gcc_floating_point_contraction() {
        let program = compile_to_ir("x: f64 = 0.1 * 2.0 + 0.3; print(x);").unwrap();
        let c = emit_c(&program).unwrap();
        let directive = "#if defined(__clang__)\n#pragma clang fp contract(off)\n#elif defined(__GNUC__)\n#pragma GCC optimize (\"fp-contract=off\")\n#endif\n";
        let start = c
            .find(directive)
            .expect("Clang/GCC FP contraction directive");
        assert!(start < c.find("int main(void)").unwrap());
    }

    #[test]
    fn emits_contextual_f64_literals() {
        let program = compile_to_ir(
            "x: f64 = 0.1 + 0.2;
             print(x);",
        )
        .unwrap();

        let c = emit_c(&program).unwrap();

        assert!(c.contains("double cerune_binding_0_x = (0.1 + 0.2);"));
    }

    #[test]
    fn inferred_float_defaults_to_f64() {
        let program = compile_to_ir(
            "x: infer = 0.1 + 0.2;
             print(x);",
        )
        .unwrap();

        let c = emit_c(&program).unwrap();

        assert!(c.contains("double cerune_binding_0_x = (0.1 + 0.2);"));
    }

    #[test]
    fn emits_all_comparison_operators() {
        let program = compile_to_ir(
            "a: bool = 1 == 1; b: bool = 1 != 2; c: bool = 1 < 2;
             d: bool = 1 <= 2; e: bool = 2 > 1; f: bool = 2 >= 1;",
        )
        .unwrap();
        let c = emit_c(&program).unwrap();

        for operator in ["==", "!=", "<", "<=", ">", ">="] {
            assert!(c.contains(operator));
        }
    }

    #[test]
    fn emits_typed_functions_and_calls() {
        let program = compile_to_ir(
            "fn add(left: i64, right: i64) -> i64 { return left + right; }
             answer: i64 = add(20, 22);
             print(answer);",
        )
        .unwrap();
        let c = emit_c(&program).unwrap();

        assert!(c.contains("int64_t cerune_fn_add_0(int64_t cerune_binding_0_left, int64_t cerune_binding_1_right);"));
        assert!(c.contains(
            "return cerune_i64_add(cerune_binding_0_left, cerune_binding_1_right, \" node="
        ));
        assert!(c.contains("cerune_fn_add_0(20, 22)"));
    }

    #[test]
    fn emits_i64_minimum_without_an_out_of_range_c_literal() {
        let program = compile_to_ir("x: i64 = -9223372036854775808;").unwrap();

        let c = emit_c(&program).unwrap();

        assert!(c.contains("int64_t cerune_binding_0_x = INT64_MIN;"));
    }

    #[test]
    fn keeps_checked_i64_arithmetic_visible_in_c_ir() {
        let program = compile_to_ir("x: i64 = 1 + 2;").unwrap();
        let module = lower::lower_with_call_limit(&program, None);

        assert!(matches!(
            &module.statements[0],
            Statement::Binding {
                value: super::ir::Expr {
                    kind: ExprKind::Binary {
                        op: BinaryOp::CheckedI64Add,
                        ..
                    },
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn emits_checked_i64_arithmetic() {
        let program = compile_to_ir(
            "value: i64 = 8;
             print(value + 1);
             print(value - 1);
             print(value * 2);
             print(value / 2);
             print(-value);",
        )
        .unwrap();
        let c = emit_c(&program).unwrap();

        for helper in [
            "cerune_i64_add",
            "cerune_i64_sub",
            "cerune_i64_mul",
            "cerune_i64_div",
            "cerune_i64_neg",
        ] {
            assert!(c.contains(helper));
        }
        assert!(c.contains("INT64_MAX"));
        assert!(c.contains("INT64_MIN"));
    }
}
