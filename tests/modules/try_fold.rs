use super::{
    check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{compile_to_ir, modules};
use std::fmt::Write;

const EXAMPLES: [(&str, &str, u32); 2] = [
    (
        include_str!("../../examples/shape_product.ceru"),
        include_str!("../fixtures/dynamic-arrays/shape-product.stdout"),
        3,
    ),
    (
        include_str!("../../examples/layer_chain.ceru"),
        include_str!("../fixtures/dynamic-arrays/layer-chain.stdout"),
        2,
    ),
];

#[test]
fn inferred_step_errors_round_trip_with_both_applications() {
    for (source, expected, depth) in EXAMPLES {
        check_saved(&modules::from_source(source).unwrap(), expected, depth);
    }
}

#[test]
fn contrasting_profiles_preserve_try_fold_results_and_visits() {
    use cerune_lang::{
        bytecode,
        format::{
            BlockStyle, ConditionStyle, FunctionBodyStyle, LetStyle, Style, format_with_style,
        },
        ir_executor, run_bytecode,
    };

    let profiles = [
        Style {
            let_prefix: LetStyle::Show,
            infer: LetStyle::Show,
            blocks: BlockStyle::Braces,
            conditions: ConditionStyle::Parenthesized,
            function_bodies: FunctionBodyStyle::Block,
        },
        Style {
            let_prefix: LetStyle::Hide,
            infer: LetStyle::Hide,
            blocks: BlockStyle::Indent,
            conditions: ConditionStyle::Bare,
            function_bodies: FunctionBodyStyle::Expression,
        },
    ];
    for (source, expected, _) in EXAMPLES {
        let [braced, indented] = profiles.map(|style| {
            let text = format_with_style(source, style).unwrap();
            assert_eq!(format_with_style(&text, style).unwrap(), text, "{style:?}");
            let ir = compile_to_ir(&text).unwrap();
            let vm = bytecode::lower(&ir).unwrap();
            assert_eq!(ir_executor::run(&ir).unwrap(), expected, "HIR {style:?}");
            assert_eq!(run_bytecode(&vm).unwrap(), expected, "VM {style:?}");
            text
        });
        assert_ne!(braced, indented);
    }
}

#[test]
fn each_subslice_stops_at_its_first_error_and_preserves_the_captured_setting() {
    let values = [-2, 2, 3, -4, -5, 6];
    let mut source = format!(
        r#"import "std:collections::transform" as t;
        import "std:result" as r;
        type Outcome = r::Result<i64, i64>;
        mut base: = 10;
        step: = fn [base: i64](count: i64, n: i64) -> Outcome {{
            print(n);
            if n < 0 {{ return Outcome::Err {{ error: n }}; }}
            return Outcome::Ok {{ value: count * base + n }};
        }};
        base = 99;
        data: = array_copy({values:?});
        "#
    );
    let mut expected = String::new();
    for start in 0..=values.len() {
        for end in start..=values.len() {
            writeln!(
                source,
                "print(t::try_fold(borrow data[{start} .. {end}], 1, step));"
            )
            .unwrap();
            let got = values[start..end].iter().try_fold(1, |n, &item| {
                writeln!(expected, "{item}").unwrap();
                if item < 0 {
                    Err(item)
                } else {
                    Ok(n * 10 + item)
                }
            });
            match got {
                Ok(n) => writeln!(expected, "Ok{{value: {n}}}"),
                Err(n) => writeln!(expected, "Err{{error: {n}}}"),
            }
            .unwrap();
        }
    }
    check_output(&compile_to_ir(&source).unwrap(), &expected);
}

#[test]
fn a_borrowed_step_can_return_an_owned_error_and_leave_the_initial_value_alone() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        import "std:result" as r;
        type Row { items: [i64] }
        type Check = r::Result<Row, Row>;
        fn append(state: Row, borrow row: Row) -> Check {
            print(state.items);
            if row.items[0] < 0 {
                return Check::Err { error: Row { items: array_copy(row.items) } };
            }
            return Check::Ok { value: Row { items: array_append(state.items, row.items[0]) } };
        }
        mut rows: = [Row { items: array_copy([8]) }, Row { items: array_copy([-3]) }];
        start: = Row { items: array_copy([7]) };
        result: = t::try_fold_rows::<Row, Row, Row>(borrow rows, start, fn append);
        rows[1] = Row { items: array_copy([9]) };
        print(result);
        print(start.items);
        print(rows[1].items);
        print(t::try_fold_rows(borrow rows[2 .. 2], start, fn append));"#,
    )
    .unwrap();
    check_saved(
        &module,
        "[7]\n[7, 8]\nErr{error: {items: [-3]}}\n[7]\n[9]\nOk{value: {items: [7]}}\n",
        2,
    );
}

fn check_step_diagnostic(source: &str, message: &str) {
    let app = modules::from_source(source).unwrap();
    for err in [
        cerune_lang::compile(source).unwrap_err(),
        compile_to_ir(source).unwrap_err(),
        app.check().unwrap_err(),
        app.to_ir().unwrap_err(),
    ] {
        let span = err.primary_span().unwrap();
        assert_eq!(span.source_id().index(), 1);
        assert_eq!(span.start(), source.rfind("fn wrong").unwrap());
        assert_eq!(&source[span.start()..span.end()], "fn wrong", "{err:?}");
        assert_eq!(err.message(), message);
    }
}

#[test]
fn step_signature_checks_cover_error_type_and_passing_mode() {
    for (name, expected_mode, mode, error) in [
        ("try_fold", "", "", "i64"),
        ("try_fold", "", "borrow ", "string"),
        ("try_fold_rows", "borrow ", "", "string"),
        ("try_fold_rows", "borrow ", "borrow ", "i64"),
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            import "std:result" as r;
            type Row {{ value: i64 }}
            type Outcome = r::Result<i64, {error}>;
            fn wrong(n: i64, {mode}row: Row) -> Outcome {{
                return Outcome::Ok {{ value: n + row.value }};
            }}
            rows: = [Row {{ value: 7 }}];
            print(t::{name}::<Row, i64, string>(borrow rows, 0, fn wrong));"#
        );
        check_step_diagnostic(
            &source,
            &format!(
                "argument `step` expects fn(i64, {expected_mode}Row) -> std:result::Result<i64, string>, \
                 found fn(i64, {mode}Row) -> std:result::Result<i64, {error}>"
            ),
        );
    }
}

#[test]
fn inferred_step_names_the_standard_result_on_both_sides() {
    let source = r#"import "std:result" as outcome;
        import "std:collections::transform" as t;
        type Row { value: i64 }
        fn wrong(n: i64, row: Row) -> outcome::Result<i64, string> {
            return outcome::Result::<i64, string>::Ok { value: n + row.value };
        }
        rows: = [Row { value: 7 }];
        print(t::try_fold_rows(borrow rows, 0, fn wrong));"#;
    check_step_diagnostic(
        source,
        "expected fn(A, borrow T) -> std:result::Result<A, E>, \
         found fn(i64, Row) -> std:result::Result<i64, string>",
    );
}

#[test]
fn local_result_remains_distinct_from_an_indirect_import_regardless_of_module_number() {
    for prefix in ["", r#"import "std:option" as other;"#] {
        let source = format!(
            r#"{prefix}
            import "std:collections::transform" as t;
            enum Result<T, E> {{ Ok {{ value: T }}, Err {{ error: E }} }}
            fn wrong(n: i64, x: i64) -> Result<i64, string> {{
                return Result::<i64, string>::Ok {{ value: n + x }};
            }}
            values: = [7];
            print(t::try_fold::<i64, i64, string>(borrow values, 0, fn wrong));"#
        );
        check_step_diagnostic(
            &source,
            "argument `step` expects fn(i64, i64) -> std:result::Result<i64, string>, \
             found fn(i64, i64) -> Result<i64, string>",
        );
    }
}

#[test]
fn recoverable_step_errors_do_not_swallow_runtime_stops_or_range_checks() {
    let source = r#"import "std:collections::transform" as t;
        import "std:result" as r;
        type Outcome = r::Result<i64, i64>;
        fn mark(n:i64) -> i64 { print(n); return n; }
        fn step(s:i64, n:i64) -> Outcome {
            print(n);
            if n < 0 { return Outcome::Err { error: n }; }
            return Outcome::Ok { value: s + 8 / n };
        }
        values: = [2, -3, 0, 9];
        print(t::try_fold(borrow values, mark(5), fn step));
        print(t::try_fold(borrow values[mark(2) .. mark(4)], mark(6), fn step));
        print(99);"#;
    for (end, code, site, prior) in [
        ("4", "division-by-zero", "8 / n", "2\n4\n6\n0\n"),
        (
            "5",
            "array-range-out-of-bounds",
            "borrow values[mark(2) .. mark(5)]",
            "2\n5\n",
        ),
    ] {
        let source = source.replace("mark(4)", &format!("mark({end})"));
        let module = modules::from_source(&source).unwrap();
        check_stop(
            &module,
            &module.to_ir().unwrap(),
            code,
            site,
            &format!("5\n2\n-3\nErr{{error: -3}}\n{prior}"),
        );
    }
}
