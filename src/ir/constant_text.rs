//! 定数関数が文字列を扱うかを、呼び出し先の処理まで含めて調べます。
use super::{
    ExprKind, Program, ReturnType, StatementKind, string_usage::contains_string, visit_body,
};

/// 文字列を使う定数関数が一つでもあれば true を返します。
pub(super) fn any(program: &Program) -> bool {
    let definitions = &program.function_definitions;
    definitions.iter().any(|f| f.is_const)
        && definitions
            .iter()
            .zip(functions(program))
            .any(|(f, uses_text)| f.is_const && uses_text)
}

/// 関数の番号順に、引数・戻り値・途中の式で文字列を扱う関数を示します。
/// たとえば byte_len("桜") を計算する補助関数と、それを呼ぶ関数は両方とも true です。
pub(super) fn functions(program: &Program) -> Vec<bool> {
    let definitions = &program.function_definitions;
    let mut flags = vec![false; definitions.len()];
    if !definitions.iter().any(|f| f.is_const) {
        return flags;
    }

    let mut expressions = Vec::new();
    let mut statements = Vec::new();
    for (id, function) in definitions.iter().enumerate() {
        if function.parameters.iter().any(|p| contains_string(&p.ty))
            || matches!(&function.return_type, ReturnType::Value(ty) if contains_string(ty))
        {
            flags[id] = true;
            continue;
        }
        visit_body(
            &function.body,
            &mut |expr| {
                flags[id] |= contains_string(&expr.ty);
                if let ExprKind::Call { function_id, .. } = expr.kind {
                    expressions.push((id, function_id.0));
                }
            },
            &mut |stmt| {
                if let StatementKind::Call { function_id, .. } = stmt.kind {
                    statements.push((id, function_id.0));
                }
            },
        );
    }
    propagate(flags, expressions.into_iter().chain(statements))
}

/// 各組は (呼び出し元, 呼び出し先) です。文字列を扱う関数から呼び出し元を
/// たどり、同じ関数を複数の場所から呼ぶ場合も一度ずつ調べます。
pub(super) fn propagate(
    mut flags: Vec<bool>,
    calls: impl IntoIterator<Item = (usize, usize)>,
) -> Vec<bool> {
    let mut pending: Vec<_> = flags
        .iter()
        .enumerate()
        .filter_map(|(id, &uses_text)| uses_text.then_some(id))
        .collect();
    if pending.is_empty() {
        return flags;
    }
    let mut callers = vec![Vec::new(); flags.len()];
    for (caller, callee) in calls {
        if caller < flags.len() && !flags[caller] && callee < flags.len() {
            callers[callee].push(caller);
        }
    }
    while let Some(callee) = pending.pop() {
        for &caller in &callers[callee] {
            if !flags[caller] {
                flags[caller] = true;
                pending.push(caller);
            }
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_in_parameters_and_generated_helpers_reach_their_callers() {
        let program = crate::compile_to_ir(
            r#"const fn start() -> i64 { return size(); }
               const fn size() -> i64 { return if true { byte_len("桜") } else { 0 }; }
               const fn ignore(words: [[string; 1]; 2]) -> i64 { return 4; }
               const fn plain() -> i64 { return 7; }"#,
        )
        .unwrap();
        let flags = functions(&program);
        let uses_text = |name: &str| {
            let id = program
                .function_definitions
                .iter()
                .position(|f| f.name == name)
                .unwrap();
            flags[id]
        };
        assert!(uses_text("start") && uses_text("size") && uses_text("ignore"));
        assert!(!uses_text("plain"));
        assert!(
            program
                .function_definitions
                .iter()
                .any(|f| f.lowering.is_some() && flags[f.id.0])
        );
    }

    #[test]
    fn only_constant_functions_that_reach_text_affect_the_program() {
        let ordinary = r#"fn label() -> string { return "桜"; }"#;
        assert!(!any(&crate::compile_to_ir(ordinary).unwrap()));
        let numeric = format!("{ordinary} const fn count() -> i64 {{ return 7; }}");
        let program = crate::compile_to_ir(&numeric).unwrap();
        assert!(!any(&program));

        let source = format!(
            r#"{numeric}
               const fn total() -> i64 {{ return count() + size(); }}
               const fn size() -> i64 {{ return byte_len("桜"); }}"#
        );
        let program = crate::compile_to_ir(&source).unwrap();
        assert!(any(&program));
        let flags: Vec<_> = program
            .function_definitions
            .iter()
            .zip(functions(&program))
            .filter(|(f, _)| f.lowering.is_none())
            .map(|(f, text)| (f.name.as_str(), text))
            .collect();
        assert_eq!(
            flags,
            [
                ("label", true),
                ("count", false),
                ("total", true),
                ("size", true)
            ]
        );
    }

    #[test]
    fn propagation_follows_only_callers_and_visits_cycles_once() {
        let flags = vec![false, false, true, false, false, false, false];
        let calls = [
            (0, 1),
            (1, 2),
            (2, 0),
            (2, 3),
            (4, 4),
            (5, usize::MAX),
            (usize::MAX, 2),
            (6, 1),
            (6, 1),
        ];
        assert_eq!(
            propagate(flags, calls),
            [true, true, true, false, false, false, true]
        );
    }
}
