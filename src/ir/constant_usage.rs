//! 定数関数とその呼び出し先が使う値を調べ、保存形式と保持・解放の処理を選びます。
use super::{ExprKind, Program, ReturnType, StatementKind, Type, visit_body};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Values {
    Scalars,
    Text,
    Records,
    Enums,
}

fn leaf(mut ty: &Type) -> &Type {
    while let Type::Array { element, .. } | Type::DynamicArray { element } = ty {
        ty = element;
    }
    ty
}

// 型の宣言順に依存せず、列挙値をフィールドや配列要素に持つレコードまでたどります。
pub(super) struct NamedValues(Vec<Values>);

impl NamedValues {
    pub(super) fn new<I: IntoIterator<Item = usize>>(
        declarations: impl Iterator<Item = (bool, I)>,
    ) -> Self {
        let mut edges = Vec::new();
        let kinds: Vec<_> = declarations
            .enumerate()
            .map(|(id, (is_enum, fields))| {
                if is_enum {
                    Values::Enums
                } else {
                    edges.extend(fields.into_iter().map(|field| (id, field)));
                    Values::Records
                }
            })
            .collect();
        if edges.is_empty() || !kinds.contains(&Values::Enums) {
            return Self(kinds);
        }
        Self(propagate(kinds, edges))
    }

    pub(super) fn get(&self, id: usize) -> Values {
        // VM の読込み時には、この後で型番号を検査します。
        self.0.get(id).copied().unwrap_or(Values::Records)
    }

    pub(super) fn of(&self, ty: &Type) -> Values {
        match leaf(ty) {
            Type::Named(id) => self.get(id.0),
            Type::String => Values::Text,
            _ => Values::Scalars,
        }
    }
}

impl Values {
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
    let named = NamedValues::new(program.type_definitions.iter().map(|def| {
        let fields = def.fields.iter().filter_map(|field| match leaf(&field.ty) {
            Type::Named(id) => Some(id.0),
            _ => None,
        });
        (def.variants.is_some(), fields)
    }));
    let mut expressions = Vec::new();
    let mut statements = Vec::new();
    for (id, f) in definitions.iter().enumerate() {
        let mut used = f
            .parameters
            .iter()
            .map(|p| named.of(&p.ty))
            .max()
            .unwrap_or(Values::Scalars);
        if let ReturnType::Value(ty) = &f.return_type {
            used = used.max(named.of(ty));
        }
        if used != Values::Enums {
            visit_body(
                &f.body,
                &mut |expr| {
                    used = used.max(named.of(&expr.ty));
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

// 呼び出し先から呼び出し元へ、またはフィールドの型から外側の型へ伝えます。
// 値の種類が上がるときだけ再び調べるので、循環があっても処理が終わります。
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
        if caller < flags.len() && flags[caller] != Values::Enums && callee < flags.len() {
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
    fn enum_comparisons_in_helpers_promote_record_callers() {
        let program = crate::compile_to_ir(
            "enum State { Ready, Waiting }
             type Point { x: i64 }
             const fn ready(flag: bool) -> bool {
                 return if flag { State::Ready {} == State::Waiting {} } else { true };
             }
             const fn test(p: Point) -> bool { return ready(p.x == 0); }
             const fn first(p: Point) -> i64 { return p.x; }",
        )
        .unwrap();
        let flags = functions(&program);
        let usage = |name: &str| {
            let index = program
                .function_definitions
                .iter()
                .position(|f| f.name == name)
                .unwrap();
            flags[index]
        };
        assert_eq!(usage("ready"), Enums);
        assert_eq!(usage("test"), Enums);
        assert_eq!(usage("first"), Records);
        assert!(program.function_definitions.iter().any(|f| {
            f.lowering == Some(crate::ir::LoweringKind::IfValue) && flags[f.id.0] == Enums
        }));
    }

    #[test]
    fn nested_types_follow_forward_references_and_stop_on_cycles() {
        let types = NamedValues::new(
            [
                (false, vec![1, 3]),
                (false, vec![0, 2]),
                (true, vec![]),
                (false, vec![usize::MAX]),
            ]
            .into_iter(),
        );
        assert_eq!(types.0, [Enums, Enums, Enums, Records]);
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
