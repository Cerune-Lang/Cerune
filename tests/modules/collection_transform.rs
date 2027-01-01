use super::{
    check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{compile_to_ir, modules};
use std::fmt::Write;

#[test]
fn array_lengths_report_the_declaring_standard_module_in_constant_errors() {
    for use_site in [
        "values: [i64; N] = [0]; print(values);",
        "type Row = [i64; N];",
        "type Frame { pixels: [i64; N] }",
        "fn visit(borrow rows: [[i64; N]]) -> i64 { return array_len(rows); }",
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            const N: i64 = t::LengthMismatch {{ left_len: 2, right_len: 1 }};
            {use_site}"#
        );
        let diagnostic = match modules::from_source(&source) {
            Ok(app) => {
                let error = app.check().unwrap_err();
                assert_eq!(error, app.to_ir().unwrap_err());
                error
            }
            Err(error) => error.diagnostic,
        };
        assert_eq!(
            diagnostic.message(),
            "constant `N` expects i64, found std:collections::transform::LengthMismatch",
            "{use_site}",
        );
        let span = diagnostic.primary_span().unwrap();
        assert_eq!(
            &source[span.start()..span.end()],
            "t::LengthMismatch { left_len: 2, right_len: 1 }"
        );
    }
}

#[test]
fn diagnostics_use_the_declaring_standard_module_for_record_names() {
    let source = r#"import "std:collections::transform" as t;
        value: i64 = t::LengthMismatch { left_len: 2, right_len: 1 };
        print(value);"#;
    let compilation = modules::from_source(source).unwrap();
    let check = compilation.check().unwrap_err();
    assert_eq!(check, compilation.to_ir().unwrap_err());
    assert_eq!(
        check.message(),
        "type mismatch for `value`: expected i64, found std:collections::transform::LengthMismatch"
    );
}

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
fn transform_parcel_weights_keep_each_weight_and_the_total_in_saved_programs() {
    let module = modules::from_source(include_str!("../../examples/parcel_weights.ceru")).unwrap();
    check_saved(&module, "1650\n[500, 550, 500]\n1650\n", 2);
}

#[test]
fn row_and_column_folds_keep_the_same_weight_and_report_the_short_column_in_saved_programs() {
    let module = modules::from_source(include_str!("../../examples/parcel_columns.ceru")).unwrap();
    check_saved(
        &module,
        "1650\nOk{value: 1650}\nErr{error: {left_len: 3, right_len: 2}}\n",
        2,
    );
}

#[test]
fn transform_parcel_limits_keep_the_captured_predicate_in_saved_programs() {
    let module = modules::from_source(include_str!("../../examples/parcel_limits.ceru")).unwrap();
    check_saved(&module, "[550, 700, 550]\ntrue\nfalse\n", 4);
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
                print(t::filter::<i64>(borrow data[start .. end], fn even));
                print(t::any::<i64>(borrow data[start .. end], fn even));
                print(t::all::<i64>(borrow data[start .. end], fn even));
            }}
        }}
        print(data);"#
    );
    let mut expected = String::new();
    for start in 0..=data.len() {
        for end in start..=data.len() {
            let bits: Vec<_> = data[start..end].iter().map(|n| n % 2 == 0).collect();
            let value = bits.iter().fold(1, |a, &bit| 2 * a + i64::from(bit));
            let kept: Vec<_> = data[start..end].iter().filter(|&&n| n % 2 == 0).collect();
            let any = bits.iter().any(|&bit| bit);
            let all = bits.iter().all(|&bit| bit);
            writeln!(expected, "{bits:?}\n{value}\n{kept:?}\n{any}\n{all}").unwrap();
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
fn transform_map_rows_calls_the_closure_once_per_selected_row_after_reserving_space() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        type Row { data: [i64] }
        mut offset: i64 = 10;
        read: = fn [offset: i64](borrow row: Row) -> i64 {
            print(row.data[0]);
            return row.data[0] + offset;
        };
        offset = 99;
        rows: = [
            Row { data: array_empty::<i64>() },
            Row { data: array_copy([3, 8]) },
            Row { data: array_copy([1]) },
            Row { data: array_empty::<i64>() },
        ];
        empty: = t::map_rows(borrow rows[2 .. 2], read);
        print(empty);
        print(array_capacity(empty));
        values: = t::map_rows::<Row, i64>(borrow rows[1 .. 3], read);
        print(values);
        print(array_capacity(values));"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    // Three input values, two results and two slots for the returned copy.
    ir.array_heap_limit = (3 + 2 + 2) * 8;
    check_output(&ir, "[]\n0\n3\n1\n[13, 11]\n2\n");
    for (limit, site, prior) in [
        (39, "array_reserve(results, size)", "[]\n0\n"),
        (55, "results", "[]\n0\n3\n1\n"),
    ] {
        ir.array_heap_limit = limit;
        check_stop(&module, &ir, "allocation-limit-exceeded", site, prior);
    }
}

#[test]
fn transform_map_rows_returns_records_that_own_their_arrays() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        type Row { data: [i64] }
        fn snapshot(borrow row: Row) -> Row { return row; }
        mut rows: = [Row { data: array_copy([7, 8]) }, Row { data: array_copy([9]) }];
        mut saved: = t::map_rows(borrow rows, fn snapshot);
        rows[0] = Row { data: array_empty::<i64>() };
        saved[1] = Row { data: array_copy([10]) };
        print(saved[0].data);
        print(rows[1].data);
        print(rows[0].data);
        print(saved[1].data);"#,
    )
    .unwrap();
    check_saved(&module, "[7, 8]\n[9]\n[]\n[10]\n", 2);
}

#[test]
fn transform_fold_rows_borrows_only_the_selected_records() {
    let mut ir = compile_to_ir(
        r#"import "std:collections::transform" as t;
        type Row { data: [i64] }
        fn append(total: i64, borrow row: Row) -> i64 {
            print((total, row.data[0]));
            return total * 10 + row.data[0];
        }
        rows: = [
            Row { data: array_empty::<i64>() },
            Row { data: array_copy([3, 8]) },
            Row { data: array_copy([1]) },
            Row { data: array_empty::<i64>() },
        ];
        print(t::fold_rows(borrow rows[2 .. 2], 7, fn append));
        print(t::fold_rows(borrow rows[1 .. 3], 7, fn append));
        print(rows[1].data);"#,
    )
    .unwrap();
    // Only the three i64 values in the input fit.
    ir.array_heap_limit = 3 * 8;
    check_output(&ir, "7\n(7, 3)\n(73, 1)\n731\n[3, 8]\n");
}

#[test]
fn transform_try_zip_fold_checks_lengths_before_visiting_pairs_in_order() {
    let mut ir = compile_to_ir(
        r#"import "std:collections::transform" as t;
        import "std:result" as res;
        fn mark(n: i64) -> i64 { print(n); return n; }
        fn charge(total: i64, price: u8, count: i64) -> i64 {
            print((total, price, count));
            return total + i64(price) * count;
        }
        prices: [u8; 4] = [255, 4, 8, 255];
        counts: = array_copy([2, 3, 0]);
        print(t::try_zip_fold(borrow prices[mark(1) .. mark(3)],
                              borrow counts[mark(0) .. mark(2)], mark(7), fn charge));
        print(t::try_zip_fold(borrow prices[2 .. 2], borrow counts[3 .. 3], 11, fn charge));
        short: res::Result<i64, t::LengthMismatch> =
            t::try_zip_fold(borrow prices[1 .. 2], borrow counts[0 .. 2], mark(9), fn charge);
        print(short);
        print(t::try_zip_fold(borrow prices[1 .. 3], borrow counts[1 .. 2], 0, fn charge));
        print(array_capacity(counts));
        print(counts);"#,
    )
    .unwrap();
    ir.array_heap_limit = 3 * 8;
    check_output(
        &ir,
        concat!(
            "1\n3\n0\n2\n7\n(7, 4, 2)\n(15, 8, 3)\nOk{value: 39}\n",
            "Ok{value: 11}\n",
            "9\nErr{error: {left_len: 1, right_len: 2}}\n",
            "Err{error: {left_len: 2, right_len: 1}}\n",
            "3\n[2, 3, 0]\n",
        ),
    );
}

#[test]
fn transform_predicates_skip_empty_ranges_and_stop_before_a_failing_item() {
    let mut ir = compile_to_ir(
        r#"import "std:collections::transform" as t;
        fn over(n: i64) -> bool { print(n); return 6 / n > 1; }
        data: = [6, 3, 6, 0];
        print(t::filter(borrow data[3 .. 3], fn over));
        print(t::any(borrow data[3 .. 3], fn over));
        print(t::all(borrow data[3 .. 3], fn over));
        empty: = t::filter(borrow data[0 .. 1], fn over);
        print(empty);
        print(array_capacity(empty));
        print(t::any(borrow data, fn over));
        print(t::all(borrow data[1 .. 4], fn over));"#,
    )
    .unwrap();
    ir.array_heap_limit = 0;
    check_output(&ir, "[]\nfalse\ntrue\n6\n[]\n0\n6\n3\ntrue\n3\n6\nfalse\n");
}

#[test]
fn transform_all_checks_only_the_borrowed_digits_before_the_line_feed() {
    use cerune_lang::ir_executor;
    use std::num::NonZeroU32;

    // A shorter version of Repolarium's revision line, with a sentinel on each side.
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        type DigitTest = fn(u8) -> bool;
        fn digit(b: u8) -> bool {
            print(b);
            return (48u8 <= b && b <= 57u8) || (97u8 <= b && b <= 102u8);
        }
        fn valid(borrow line: [u8]) -> bool {
            n: = array_len(line);
            if n != 5 || line[n - 1] != 10u8 { return false; }
            check: DigitTest = fn digit;
            return t::all(borrow line[0 .. n - 1], check);
        }
        fn main() -> void {
            mut data: [u8; 7] = [255, 48, 57, 97, 102, 10, 255];
            print(valid(borrow data[1 .. 1]));
            print(valid(borrow data[0 .. 5]));
            print(valid(borrow data[1 .. 6]));
            data[2] = 65u8;
            print(valid(borrow data[1 .. 6]));
        }"#,
    )
    .unwrap();
    let expected = "false\nfalse\n48\n57\n97\n102\ntrue\n48\n65\nfalse\n";
    let mut program = module.to_ir().unwrap();
    program.array_heap_limit = 0;
    check_output(&program, expected);
    // main -> valid -> all -> digit
    let stop = ir_executor::run_with_call_limit(&program, NonZeroU32::new(3).unwrap()).unwrap_err();
    assert!(matches!(stop.kind(), ir_executor::ErrorKind::CallDepth(_)));
    check_saved(&module, expected, 4);
}

#[test]
fn transform_filter_grows_only_after_a_match_and_returns_a_copy() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        fn high(n: i64) -> bool { print(n); return n > 4; }
        data: = [1, 6, 7, 4, 2];
        mut kept: = t::filter(borrow data, fn high);
        print(kept);
        print(array_capacity(kept));
        kept[0] = 0;
        print(kept);
        print(data);"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    // Three slots in the working array and two in the returned copy.
    ir.array_heap_limit = (3 + 2) * 8;
    check_output(&ir, "1\n6\n7\n4\n2\n[6, 7]\n2\n[0, 7]\n[1, 6, 7, 4, 2]\n");
    let reserve = "array_reserve(results, used + extra)";
    for (limit, site, prior) in [
        (7, reserve, "1\n6\n"),
        (23, reserve, "1\n6\n7\n"),
        (39, "results", "1\n6\n7\n4\n2\n"),
    ] {
        ir.array_heap_limit = limit;
        check_stop(&module, &ir, "allocation-limit-exceeded", site, prior);
    }
}

#[test]
fn transform_filter_copies_arrays_inside_matching_records() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        type Row { data: [i64] }
        fn hit(r: Row) -> bool { print(r.data[0]); return r.data[0] == 7; }
        rows: = [Row { data: array_copy([7, 8]) }];
        mut selected: = t::filter(borrow rows, fn hit);
        print(selected[0].data);
        selected[0] = Row { data: array_empty::<i64>() };
        print(selected[0].data);
        print(rows[0].data);"#,
    )
    .unwrap();
    let mut ir = module.to_ir().unwrap();
    // The input holds two i64 values. Each result needs a row slot and two more values.
    ir.array_heap_limit = 16 + 2 * (16 + 16);
    check_output(&ir, "7\n[7, 8]\n[]\n[7, 8]\n");
    for (limit, site, prior) in [
        (31, "items[index]", ""),
        (47, "array_try_push(results, items[index])", "7\n"),
        (79, "results", "7\n"),
    ] {
        ir.array_heap_limit = limit;
        check_stop(&module, &ir, "allocation-limit-exceeded", site, prior);
    }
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
        ("t::any(borrow rows, fn hit)", 32, "7\ntrue\n[7, 8]\n"),
        ("t::all(borrow rows, fn hit)", 32, "7\ntrue\n[7, 8]\n"),
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            type Row {{ data: [i64] }}
            fn hit(r: Row) -> bool {{ print(r.data[0]); return r.data[0] == 7; }}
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
        "t::map_rows(borrow rows, fn invert_row)",
        "t::fold(borrow data, 1, fn add)",
        "t::fold_rows(borrow rows, 1, fn add_row)",
        "t::try_zip_fold(borrow data, borrow data, 1, fn add_pair)",
        "t::filter(borrow data, fn positive)",
        "t::any(borrow data, fn negative)",
        "t::all(borrow data, fn positive)",
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            fn positive(n: i64) -> bool {{ print(n); return 6 / n > 0; }}
            fn negative(n: i64) -> bool {{ print(n); return 6 / n < 0; }}
            fn invert(n: i64) -> i64 {{ print(n); return 6 / n; }}
            fn add(total: i64, n: i64) -> i64 {{ print(n); return total + 6 / n; }}
            type Row {{ n: i64 }}
            fn invert_row(borrow row: Row) -> i64 {{ return invert(row.n); }}
            fn add_row(total: i64, borrow row: Row) -> i64 {{ return add(total, row.n); }}
            fn add_pair(total: i64, a: i64, b: i64) -> i64 {{ return add(total + a, b); }}
            rows: = [Row {{ n: 3 }}, Row {{ n: 2 }}, Row {{ n: 0 }}, Row {{ n: 1 }}];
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
fn transform_steps_keep_the_original_factor_and_do_not_change_the_initial_record() {
    let module = modules::from_source(
        r#"import "std:collections::transform" as t;
        type Row<T> { n: T }
        type Total { items: [i64] }
        mut factor: = 3;
        row: = fn [factor: i64](s: Total, borrow r: Row<u8>) -> Total {
            return Total { items: array_copy([s.items[0] + i64(r.n) * factor]) };
        };
        pair: = fn [factor: i64](s: Total, n: u8, weight: i64) -> Total {
            return Total { items: array_copy([s.items[0] + i64(n) * weight * factor]) };
        };
        factor = 99;
        rows: = [Row::<u8> { n: 2 }, Row::<u8> { n: 1 }];
        counts: = [2u8, 1u8];
        weights: = [1, 1];
        initial: = Total { items: array_copy([5]) };
        print(t::fold_rows::<Row<u8>, Total>(borrow rows, initial, row));
        print(t::try_zip_fold::<u8, i64, Total>(borrow counts, borrow weights, initial, pair));
        print(initial);"#,
    )
    .unwrap();
    check_saved(
        &module,
        "{items: [14]}\nOk{value: {items: [14]}}\n{items: [5]}\n",
        2,
    );
}

#[test]
fn transform_checks_the_slice_before_evaluating_the_initial_value() {
    for (call, prior) in [
        (
            "t::fold(borrow data[mark(1) .. mark(4)], mark(7), fn add)",
            "1\n4\n",
        ),
        (
            "t::try_zip_fold(borrow data[mark(0) .. mark(2)], borrow data[mark(1) .. mark(4)], mark(7), fn add_pair)",
            "0\n2\n1\n4\n",
        ),
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            fn mark(n: i64) -> i64 {{ print(n); return n; }}
            fn add(total: i64, n: i64) -> i64 {{ print(n); return total + n; }}
            fn add_pair(total: i64, a: i64, b: i64) -> i64 {{ return total + a + b; }}
            data: = [1, 2, 3];
            print({call});"#
        );
        let module = modules::from_source(&source).unwrap();
        check_stop(
            &module,
            &module.to_ir().unwrap(),
            "array-range-out-of-bounds",
            "borrow data[mark(1) .. mark(4)]",
            prior,
        );
    }
}

#[test]
fn transform_fold_steps_distinguish_borrowed_and_owned_rows() {
    for (call, args) in [
        ("t::fold_rows(borrow rows, 0, fn wrong)", "row: Row"),
        (
            "t::try_zip_fold(borrow rows, borrow rows, 0, fn wrong)",
            "borrow left: Row, right: Row",
        ),
        (
            "t::try_zip_fold(borrow rows, borrow rows, 0, fn wrong)",
            "left: Row, borrow right: Row",
        ),
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            type Row {{ n: i64 }}
            fn wrong(total: i64, {args}) -> i64 {{ return total; }}
            rows: = [Row {{ n: 7 }}];
            print({call});"#
        );
        let err = compile_to_ir(&source).unwrap_err();
        let span = err.primary_span().unwrap();
        assert_eq!(&source[span.start()..span.end()], "fn wrong", "{err:?}");
        assert!(err.message().starts_with("expected fn("), "{err:?}");
    }
}

#[test]
fn transform_map_rows_reports_the_owned_parameter_at_the_callback() {
    let source = r#"import "std:collections::transform" as t;
        type Row { n: i64 }
        fn wrong(row: Row) -> i64 { return row.n; }
        rows: = [Row { n: 7 }];
        print(t::map_rows(borrow rows, fn wrong));"#;
    let err = compile_to_ir(source).unwrap_err();
    let span = err.primary_span().unwrap();
    assert_eq!(&source[span.start()..span.end()], "fn wrong");
    assert_eq!(
        err.message(),
        "expected fn(borrow T) -> U, found fn(Row) -> i64"
    );
}

#[test]
fn transform_checks_the_loan_and_callback_signatures() {
    for call in [
        "t::map(data, fn even)",
        "t::map::<i64, i64>(borrow data, fn even)",
        "t::map(borrow data, fn add)",
        "t::map_rows(rows, fn read_row)",
        "t::map_rows::<i64, bool>(borrow data, fn even)",
        "t::map_rows::<Row, bool>(borrow rows, fn read_row)",
        "t::fold(data, 0, fn add)",
        "t::fold(borrow data, false, fn add)",
        "t::fold(borrow data, 0, fn even)",
        "t::fold(borrow data, 0, fn larger)",
        "t::fold_rows(borrow data, 0, fn add)",
        "t::fold_rows(rows, 0, fn add_row)",
        "t::try_zip_fold(data, borrow data, 0, fn add_pair)",
        "t::try_zip_fold(borrow data, data, 0, fn add_pair)",
        "t::filter(data, fn even)",
        "t::any(data, fn even)",
        "t::all(data, fn even)",
        "t::filter(borrow data, fn add)",
        "t::any(borrow data, fn identity)",
        "t::all(borrow data, fn negate)",
    ] {
        let source = format!(
            r#"import "std:collections::transform" as t;
            fn identity(n: i64) -> i64 {{ return n; }}
            fn negate(flag: bool) -> bool {{ return !flag; }}
            fn even(n: i64) -> bool {{ return n % 2 == 0; }}
            fn add(total: i64, n: i64) -> i64 {{ return total + n; }}
            fn larger(total: i64, n: i64) -> bool {{ return total > n; }}
            type Row {{ n: i64 }}
            fn read_row(borrow row: Row) -> i64 {{ return row.n; }}
            fn add_row(total: i64, borrow row: Row) -> i64 {{ return total + row.n; }}
            fn add_pair(total: i64, a: i64, b: i64) -> i64 {{ return total + a + b; }}
            rows: = [Row {{ n: 1 }}];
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
