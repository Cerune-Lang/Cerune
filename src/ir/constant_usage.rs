//! 定数関数とその呼び出し先が使う値を調べ、保存形式と保持・解放の処理を選びます。
use super::{ExprKind, Program, ReturnType, StatementKind, Type, visit_body};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Values {
    Scalars,
    Text,
    Records,
}

impl Values {
    pub(super) fn of(mut ty: &Type) -> Self {
        while let Type::Array { element, .. } | Type::DynamicArray { element } = ty {
            ty = element;
        }
        match ty {
            Type::Named(_) => Self::Records,
            Type::String => Self::Text,
            _ => Self::Scalars,
        }
    }

    pub(super) fn required(program: &Program) -> Self {
        let definitions = &program.function_definitions;
        if !definitions.iter().any(|f| f.is_const) {
            return Self::Scalars;
        }
        definitions
            .iter()
            .zip(functions(program))
            .filter_map(|(f, values)| f.is_const.then_some(values))
            .max()
            .unwrap_or(Self::Scalars)
    }
}

pub(super) fn functions(program: &Program) -> Vec<Values> {
    let definitions = &program.function_definitions;
    let mut flags = vec![Values::Scalars; definitions.len()];
    if !definitions.iter().any(|f| f.is_const) {
        return flags;
    }
    let mut expressions = Vec::new();
    let mut statements = Vec::new();
    for (id, f) in definitions.iter().enumerate() {
        let mut used = f
            .parameters
            .iter()
            .map(|p| Values::of(&p.ty))
            .max()
            .unwrap_or(Values::Scalars);
        if let ReturnType::Value(ty) = &f.return_type {
            used = used.max(Values::of(ty));
        }
        if used != Values::Records {
            visit_body(
                &f.body,
                &mut |expr| {
                    used = used.max(Values::of(&expr.ty));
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
        flags[id] = used;
    }
    propagate(flags, expressions.into_iter().chain(statements))
}

// Each pair names a caller and its callee. A function can advance at most
// twice, even when the input contains a cycle. The reader validates IDs.
pub(super) fn propagate(
    mut flags: Vec<Values>,
    calls: impl IntoIterator<Item = (usize, usize)>,
) -> Vec<Values> {
    let mut pending: Vec<_> = flags
        .iter()
        .enumerate()
        .filter_map(|(id, &usage)| (usage != Values::Scalars).then_some(id))
        .collect();
    if pending.is_empty() {
        return flags;
    }
    let mut callers = vec![Vec::new(); flags.len()];
    for (caller, callee) in calls {
        if caller < flags.len() && flags[caller] != Values::Records && callee < flags.len() {
            callers[callee].push(caller);
        }
    }
    while let Some(callee) = pending.pop() {
        for &caller in &callers[callee] {
            if flags[caller] < flags[callee] {
                flags[caller] = flags[callee];
                pending.push(caller);
            }
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use Values::*;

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
            flags[id] == Text
        };
        assert!(uses_text("start") && uses_text("size") && uses_text("ignore"));
        assert!(!uses_text("plain"));
        assert!(
            program
                .function_definitions
                .iter()
                .any(|f| f.lowering.is_some() && flags[f.id.0] == Text)
        );
    }

    #[test]
    fn only_constant_functions_that_reach_text_affect_the_program() {
        let ordinary = r#"fn label() -> string { return "桜"; }"#;
        assert!(Values::required(&crate::compile_to_ir(ordinary).unwrap()) == Scalars);
        let numeric = format!("{ordinary} const fn count() -> i64 {{ return 7; }}");
        let program = crate::compile_to_ir(&numeric).unwrap();
        assert!(Values::required(&program) == Scalars);

        let source = format!(
            r#"{numeric}
               const fn total() -> i64 {{ return count() + size(); }}
               const fn size() -> i64 {{ return byte_len("桜"); }}"#
        );
        let program = crate::compile_to_ir(&source).unwrap();
        assert!(Values::required(&program) == Text);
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
                ("label", Text),
                ("count", Scalars),
                ("total", Text),
                ("size", Text)
            ]
        );
    }

    #[test]
    fn propagation_follows_only_callers_and_visits_cycles_once() {
        let flags = vec![Scalars, Text, Records, Scalars, Scalars, Scalars, Scalars];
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
            [
                Records, Records, Records, Scalars, Scalars, Scalars, Records
            ]
        );
    }
}
