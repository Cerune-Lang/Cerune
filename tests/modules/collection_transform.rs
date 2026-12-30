use super::{
    check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{compile_to_ir, modules};
use std::fmt::Write;

#[test]
fn array_empty_import_conflict_names_the_definition_even_if_unused() {
    let w = super::Workspace::new();
    w.put(
        "library.ceru",
        "pub fn array_empty<T>(x:T) -> T { return x; }",
    );
    for source in [
        r#"import "./library.ceru" as lib; fn main() -> void { print(lib::array_empty::<i64>(8)); }"#,
        r#"import "./library.ceru" as lib; fn main() -> void { print(42); }"#,
    ] {
        let entry = w.put("app.ceru", source);
        let out = w.cli("check", &entry, &[]);
        assert!(!out.status.success());
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            err.contains("definition name `array_empty` is reserved"),
            "{err}"
        );
        assert!(err.contains("library.ceru:1:8"), "{err}");
    }
    w.put("library.ceru", "pub fn identity<T>(x:T) -> T { return x; }");
    let entry = w.put(
        "app.ceru",
        r#"import "./library.ceru" as lib; fn main() -> void { print(lib::identity::<i64>(8)); }"#,
    );
    check_output(&modules::load(&entry).unwrap().to_ir().unwrap(), "8\n");
}

#[test]
fn transform_parcel_totals_preserve_the_captured_weight_in_saved_programs() {
    let module = modules::from_source(include_str!("../../examples/parcel_totals.ceru")).unwrap();
    check_saved(&module, "1650\n[500, 550, 500]\n1650\n", 8);
}

#[test]
fn transform_preserves_order_and_duplicates_for_every_dynamic_subslice() {
    let data = [4, 2, 2, 9, 0, 3];
    let source = format!(
        r#"import "std:collections::transform" as t;
        fn even(n: i64) -> bool {{ return n % 2 == 0; }}
        radix: i64 = 2;
        append_bit: = fn [radix: i64](bits: i64, bit: bool) -> i64 {{
            return bits * radix + (if bit {{ 1 }} else {{ 0 }});
        }};
        data: = array_copy({data:?});
        for (mut start: = 0; start <= array_len(data); start = start + 1) {{
            for (mut end: = start; end <= array_len(data); end = end + 1) {{
                bits: = t::map::<i64, bool>(borrow data[start .. end], fn even);
                print(bits);
                print(t::fold::<bool, i64>(borrow bits, 1, append_bit));
            }}
        }}
        print(data);"#
    );
    let mut expected = String::new();
    for start in 0..=data.len() {
        for end in start..=data.len() {
            let bits: Vec<_> = data[start..end].iter().map(|n| n % 2 == 0).collect();
            let value = bits.iter().fold(1, |a, &bit| 2 * a + i64::from(bit));
            writeln!(expected, "{bits:?}\n{value}").unwrap();
        }
    }
    writeln!(expected, "{data:?}").unwrap();
    check_output(&compile_to_ir(&source).unwrap(), &expected);
}

#[test]
fn transform_empty_and_scalar_fold_need_no_dynamic_storage() {
    let mut ir = compile_to_ir(
        r#"import "std:collections::transform" as t;
        fn measure(value: i64) -> string { print(value); return "seen"; }
        fn next(state: i64, value: i64) -> i64 {
            print((state, value));
            return state * 10 + value;
        }
        data: [i64; 3] = [2, 5, 2];
        empty: = t::map(borrow data[1 .. 1], fn measure);
        print(empty);
        print(array_capacity(empty));
        print(t::fold(borrow data[2 .. 2], 7, fn next));
        print(t::fold(borrow data, 7, fn next));"#,
    )
    .unwrap();
    ir.array_heap_limit = 0;
    check_output(&ir, "[]\n0\n7\n(7, 2)\n(72, 5)\n(725, 2)\n7252\n");
}

#[test]
fn transform_reserves_before_mapping_and_copies_the_results_on_return() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        fn double(n: i64) -> i64 { print(n); return n * 2; }
        data: = [3, 1, 3];
        mut values: = t::map(borrow data, fn double);
        print(array_capacity(values));
        values[0] = 9;
        print(values);
        print(data);"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    ir.array_heap_limit = 2 * 3 * 8;
    check_output(&ir, "3\n1\n3\n3\n[9, 2, 6]\n[3, 1, 3]\n");
    ir.array_heap_limit -= 1;
    check_stop(
        &module,
        &ir,
        "allocation-limit-exceeded",
        "results",
        "3\n1\n3\n",
    );
    ir.array_heap_limit = 3 * 8 - 1;
    check_stop(
        &module,
        &ir,
        "allocation-limit-exceeded",
        "array_reserve(results, size)",
        "",
    );
}

#[test]
fn transform_copies_the_current_record_for_the_callback() {
    for (call, budget, output) in [
        ("t::map(borrow rows, fn first)", 40, "7\n[7]\n[7, 8]\n"),
        ("t::fold(borrow rows, 2, fn add)", 32, "7\n9\n[7, 8]\n"),
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            type Row {{ data: [i64] }}
            fn first(r: Row) -> i64 {{ print(r.data[0]); return r.data[0]; }}
            fn add(total: i64, r: Row) -> i64 {{ print(r.data[0]); return total + r.data[0]; }}
            rows: = [Row {{ data: array_copy([7, 8]) }}];
            print({call});
            print(rows[0].data);"#
        );
        let module = modules::from_source(&source).unwrap();
        let mut ir = module.to_ir().unwrap();
        // The original row and the current argument cost 16 bytes each.
        // Only map needs one additional slot for its i64 result.
        ir.array_heap_limit = budget;
        check_output(&ir, output);
        ir.array_heap_limit -= 1;
        check_stop(
            &module,
            &ir,
            "allocation-limit-exceeded",
            "items[index]",
            "",
        );
    }
}

#[test]
fn transform_stops_at_the_first_failing_callback() {
    for call in [
        "t::map(borrow data, fn invert)",
        "t::fold(borrow data, 1, fn add)",
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            fn invert(n: i64) -> i64 {{ print(n); return 6 / n; }}
            fn add(total: i64, n: i64) -> i64 {{ print(n); return total + 6 / n; }}
            data: = [3, 2, 0, 1];
            print({call});"#
        );
        let module = modules::from_source(&source).unwrap();
        check_stop(
            &module,
            &module.to_ir().unwrap(),
            "division-by-zero",
            "6 / n",
            "3\n2\n0\n",
        );
    }
}

#[test]
fn transform_saved_records_keep_their_arrays_after_a_tuple_fold() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        type Row { data: [i64] }
        fn pair(n: i64) -> Row { return Row { data: array_copy([n, n + 1]) }; }
        fn total(state: (i64, i64), row: Row) -> (i64, i64) {
            (count, sum): = state;
            return (count + 1, sum + row.data[1]);
        }
        values: = [8, 2, 2];
        rows: = t::map(borrow values, fn pair);
        print(t::fold(borrow rows, (0, 10), fn total));
        print(rows[1].data);
        print(values);"#,
    )
    .unwrap();
    check_saved(&module, "(3, 25)\n[2, 3]\n[8, 2, 2]\n", 8);
}

#[test]
fn transform_checks_the_slice_before_evaluating_the_initial_value() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        fn mark(n: i64) -> i64 { print(n); return n; }
        fn add(total: i64, n: i64) -> i64 { print(n); return total + n; }
        data: = [1, 2, 3];
        print(t::fold(borrow data[mark(1) .. mark(4)], mark(7), fn add));"#,
    )
    .unwrap();
    check_stop(
        &module,
        &module.to_ir().unwrap(),
        "array-range-out-of-bounds",
        "borrow data[mark(1) .. mark(4)]",
        "1\n4\n",
    );
}

#[test]
fn transform_checks_the_loan_and_both_callback_types() {
    for call in [
        "t::map(data, fn even)",
        "t::map::<i64, i64>(borrow data, fn even)",
        "t::map(borrow data, fn add)",
        "t::fold(data, 0, fn add)",
        "t::fold(borrow data, false, fn add)",
        "t::fold(borrow data, 0, fn even)",
        "t::fold(borrow data, 0, fn larger)",
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            fn even(n: i64) -> bool {{ return n % 2 == 0; }}
            fn add(total: i64, n: i64) -> i64 {{ return total + n; }}
            fn larger(total: i64, n: i64) -> bool {{ return total > n; }}
            data: [i64] = array_copy([1, 2, 3]);
            print({call});"#
        );
        let error = compile_to_ir(&source).unwrap_err();
        if !call.contains("borrow") {
            assert!(
                error.message().contains("requires an explicit borrow"),
                "{call}: {error:?}"
            );
        }
    }
}
