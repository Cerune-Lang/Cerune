use super::*;

impl Decoder<'_> {
    pub(super) fn branch(
        &mut self,
        body: Vec<Node<Operation>>,
        result: Option<Scalar>,
    ) -> Result<Vec<Statement>, &'static str> {
        let statements = body
            .into_iter()
            .map(|s| self.statement(s, result))
            .collect::<Result<Vec<_>, _>>()?;
        for s in &statements {
            if let StatementKind::Binding { id, .. } = &s.kind {
                self.bindings.remove(id);
            }
        }
        Ok(statements)
    }
}

pub(super) fn returns(body: &[Statement]) -> bool {
    body.iter().any(|s| match &s.kind {
        StatementKind::Return { .. } => true,
        StatementKind::If {
            then_body,
            else_body,
            ..
        } => returns(then_body) && returns(else_body),
        _ => false,
    })
}

#[test]
fn conditional_returns_and_branch_bindings_survive_reload() {
    let cases = [
        (
            "branch-returns",
            "fn condition(flag: bool) -> bool { print(flag); return flag; }
          fn choose(flag: bool) -> i64 {
              if condition(flag) { print(1); return 40 + 2; } else { print(2); return 7; }
          }
          print(choose(true)); print(choose(false));",
            "true\n1\n42\nfalse\n2\n7\n",
        ),
        (
            "nested-branches",
            "fn choose(flag: bool) -> i64 {
              mut n: i64 = 1;
              if flag { x: i64 = 7; if flag { return x; } } else { x: i64 = 4; n = n + x; }
              return n;
          }
          print(choose(true)); print(choose(false));",
            "7\n5\n",
        ),
    ];
    for (case, text, expected) in cases {
        let (image, original) = compiled(text);
        let (restored, _, limit) = reload_file(case, &image);
        assert_eq!(restored, original);
        for program in [&original, &restored] {
            assert_eq!(
                ir_executor::run_with_call_limit(program, limit).unwrap(),
                expected
            );
        }
    }
}

#[test]
fn branch_overflow_preserves_the_selected_output_and_origin() {
    for (flag, output, line, expression) in
        [(true, "7\n1\n", 4, "n + 1"), (false, "7\n2\n", 7, "1 + n")]
    {
        let text = format!(
            "fn fail(left: bool, n: i64) -> i64 {{
    if left {{
        print(1);
        return n + 1;
    }} else {{
        print(2);
        return 1 + n;
    }}
}}
print(7);
print(fail({flag}, 9223372036854775807));
print(99);"
        );
        let (image, original) = compiled(&text);
        let (restored, sources, limit) = reload_file(&format!("branch-overflow-{flag}"), &image);
        assert_eq!(restored, original);
        let failure = ir_executor::run_with_call_limit(&restored, limit).unwrap_err();
        assert_eq!(
            failure,
            ir_executor::run_with_call_limit(&original, limit).unwrap_err()
        );
        assert_eq!(failure.output(), output);
        let stop = failure.runtime_failure().unwrap();
        assert_eq!(stop.code.name(), "integer-overflow");
        let (file, pos) = sources.resolve(stop.span).unwrap();
        assert_eq!(
            (file.name(), pos.line(), pos.column()),
            ("sum.ceru", line, 16)
        );
        assert_eq!(sources.slice(stop.span), Some(expression));
    }
}

#[test]
fn validate_both_arms_and_enforce_branch_scope() {
    use serde_json::json;
    let (image, _) = compiled(
        "fn choose() -> i64 {
        if true { x: i64 = 7; return x; } else { return 4; }
    }
    print(choose());",
    );
    let saved = serde_json::to_value(image).unwrap();
    let branch = "/functions/0/body/0/op/if";
    let declaration = saved
        .pointer(&format!("{branch}/then_body/0/op/bind/declaration"))
        .unwrap();
    for (field, value, reason) in [
        (
            "condition/op",
            json!({"i64": 1}),
            "expression type mismatch",
        ),
        (
            "else_body",
            json!([]),
            "function may finish without returning",
        ),
        (
            "else_body/0/op/return/op",
            json!({"bool": false}),
            "expression type mismatch",
        ),
        (
            "else_body/0/op/return/op",
            json!({"read": declaration}),
            "unknown binding id",
        ),
    ] {
        let mut damaged = saved.clone();
        *damaged.pointer_mut(&format!("{branch}/{field}")).unwrap() = value;
        assert_eq!(
            load(serde_json::to_vec(&damaged).unwrap().as_slice()).unwrap_err(),
            reason,
            "{field}"
        );
    }
}

#[test]
fn version_four_accepts_calls_and_rejects_conditionals() {
    let (mut image, original) = compiled(NEXT);
    image.format_version = 4;
    assert_eq!(reload_file("v4-call", &image).0, original);
    let (mut image, _) = compiled("if true { print(1); }");
    image.format_version = 4;
    assert_eq!(
        load(serde_json::to_vec(&image).unwrap().as_slice()).unwrap_err(),
        "if requires format 5"
    );
}
