use super::{
    check_output,
    route_checks::{check_saved, check_stop},
};
use cerune_lang::{compile_to_ir, modules};

#[test]
fn inventory_distinguishes_missing_rows_from_zero_and_propagates_full() {
    let source = include_str!("../../examples/inventory_map.ceru");
    check_saved(
        &modules::from_source(source).unwrap(),
        include_str!("../fixtures/dynamic-arrays/inventory-map.stdout"),
        8,
    );
    let full = source.replace("collect(3)", "collect(2)");
    check_saved(&modules::from_source(&full).unwrap(), "Full{}\n", 8);
}

#[test]
fn editing_a_copy_preserves_the_first_insertion_order() {
    let source = include_str!("../fixtures/dynamic-arrays/map-edits.ceru");
    check_saved(
        &modules::from_source(source).unwrap(),
        include_str!("../fixtures/dynamic-arrays/map-edits.stdout"),
        8,
    );
}

#[test]
fn key_limits_and_slice_relative_removal_include_both_ends() {
    let source = r#"import "std:collections" as col;
        import "std:collections::map" as dict;
        import "std:collections::set" as set;

        a: = dict::empty::<u64, string>();
        b: = set::empty::<u64>();
        print(dict::try_insert(borrow a, 0u64, "x", -1));
        print(set::try_insert(borrow b, 0u64, 0));
        print(dict::get(borrow a, 0u64));
        print(set::contains(borrow b, 0u64));
        print(dict::remove(borrow a, 0u64));
        print(set::remove(borrow b, 0u64));
        keys: [u64; 3] = [0, 18446744073709551615, 7];
        entries: = [dict::Entry::<u64, string>{ key: 18446744073709551615, value: "x" }];
        print(dict::try_insert(borrow entries, 18446744073709551615u64, "y", 0));
        print(set::try_insert(borrow keys, 7u64, 2));
        print(dict::remove(borrow entries, 18446744073709551615u64));
        print(set::remove(borrow keys, 0u64));
        print(set::remove(borrow keys, 7u64));
        print(col::without_at(borrow keys[1 .. 3], -1));
        print(col::without_at(borrow keys[1 .. 3], 2));"#;
    let max = u64::MAX;
    check_output(
        &compile_to_ir(source).unwrap(),
        &format!(
            "Err{{error: InvalidLimit{{}}}}\nErr{{error: Full{{}}}}\nNone{{}}\nfalse\n[]\n[]\n\
             Err{{error: InvalidLimit{{}}}}\nErr{{error: InvalidLimit{{}}}}\n[]\n\
             [{max}, 7]\n[0, {max}]\n[{max}, 7]\n[{max}, 7]\n"
        ),
    );
}

#[test]
fn raw_arrays_validate_relative_to_the_selected_range() {
    let source = r#"import "std:collections::map" as dict;
        import "std:collections::set" as set;
        type Pair = dict::Entry<string, bool>;
        data: = [
            Pair { key: "x", value: true },
            Pair { key: "z", value: true },
            Pair { key: "x", value: false }
        ];
        keys: [f64; 4] = [0.0, 1.0, -0.0, 0.0 / 0.0];
        print(dict::is_valid(borrow data));
        print(dict::is_valid(borrow data[1 .. 3]));
        print(set::is_valid(borrow keys[0 .. 3]));
        print(set::is_valid(borrow keys[1 .. 3]));
        print(set::is_valid(borrow keys[3 .. 4]));
        print(set::is_valid(borrow keys[4 .. 4]));"#;
    check_saved(
        &modules::from_source(source).unwrap(),
        "false\ntrue\nfalse\ntrue\nfalse\ntrue\n",
        8,
    );
}

#[test]
fn equivalent_keys_retain_the_first_zero_and_nan_cannot_be_inserted() {
    let source = r#"import "std:collections::map" as dict;
        import "std:collections::set" as set;

        fn main() -> void {
            zeros: [f64; 1] = [-0.0];
            nan: f64 = 0.0 / 0.0;
            entries: = [dict::Entry::<f64, i64> { key: -0.0, value: 1 }];
            print(dict::try_insert(borrow entries, 0.0, 2, 1));
            print(set::try_insert(borrow zeros, 0.0, 1));
            print(dict::try_insert(borrow entries, nan, 3, 1));
            print(set::try_insert(borrow zeros, nan, 1));
            print(dict::get(borrow entries, nan));
            print(set::contains(borrow zeros, nan));
        }"#;
    check_saved(
        &modules::from_source(source).unwrap(),
        "Ok{value: [{key: -0, value: 2}]}\nOk{value: [-0]}\n\
         Err{error: InvalidKey{}}\nErr{error: InvalidKey{}}\nNone{}\nfalse\n",
        8,
    );
}

#[test]
fn nested_keys_values_and_lookups_own_their_copies() {
    let source = r#"import "std:collections::map" as dict;
        import "std:collections::set" as set;
        import "std:option" as opt;
        import "std:collections" as col;
        import "std:result" as res;

        // Precomposed é and e followed by a combining accent are distinct keys.
        type Table = dict::Map<string, [i64]>;
        type Write = res::Result<Table, col::InsertError>;
        type Keys = set::Set<[i64]>;
        type Store = res::Result<Keys, col::InsertError>;
        fn main() -> void {
            mut row: [i64] = array_copy([3, 4]);
            empty: Table = dict::empty::<string, [i64]>();
            Write::Ok { value: a } = dict::try_insert(borrow empty,"é",row,2) else {return;};
            row[0] = 5;
            Write::Ok { value: b } = dict::try_insert(borrow a,"é",row,2) else {return;};
            row[0] = 6;
            Write::Ok { value: c } = dict::try_insert(borrow b,"é",row,2) else {return;};
            opt::Option::<[i64]>::Some {value: payload} = dict::get(borrow c, "é") else { return; };
            mut current: [i64] = payload;
            current[1] = 7;
            print(dict::get(borrow a,"é"));
            print(dict::get(borrow b,"é"));
            print(dict::get(borrow c,"é"));
            print(current);

            none: Keys = set::empty::<[i64]>();
            Store::Ok { value: x } = set::try_insert(borrow none, row, 1) else { return; };
            row[1] = 10;
            print(x);
            print(set::contains(borrow x, row));
            print(set::remove(borrow x, payload));
        }"#;
    check_saved(
        &modules::from_source(source).unwrap(),
        "Some{value: [3, 4]}\nSome{value: [5, 4]}\nSome{value: [6, 4]}\n[6, 7]\n[[6, 4]]\nfalse\n[]\n",
        8,
    );
}

#[test]
fn full_is_recoverable_but_the_allocation_limit_stops_at_the_append() {
    let source = r#"import "std:collections::map" as dict;
        import "std:collections::set" as set;
        fn mark(n:i64) -> i64 { print(n); return n; }
        a: = [dict::Entry::<i64, i64>{key:7, value:8}];
        b: [i64; 1] = [7];
        print(dict::try_insert(borrow a,mark(1),mark(2),mark(1)));
        print(set::try_insert(borrow b,mark(2),mark(1)));
        print(dict::get(borrow a,7));
        print(set::contains(borrow b,7));
        print(dict::try_insert(borrow a,mark(5),mark(6),mark(2)));"#;
    let module = modules::from_source(source).unwrap();
    let mut ir = module.to_ir().unwrap();
    // Evaluate each argument once, even when inserting a new key would exceed the limit.
    let prior =
        "1\n2\n1\nErr{error: Full{}}\n2\n1\nErr{error: Full{}}\nSome{value: 8}\ntrue\n5\n6\n2\n";
    ir.array_heap_limit = 32;
    check_output(
        &ir,
        &[
            prior,
            "Ok{value: [{key: 7, value: 8}, {key: 5, value: 6}]}\n",
        ]
        .concat(),
    );
    ir.array_heap_limit = 31;
    check_stop(
        &module,
        &ir,
        "allocation-limit-exceeded",
        "array_append(items, Entry::<K, V> { key: key, value: value })",
        prior,
    );
}

#[test]
fn key_and_value_types_are_checked_at_the_call() {
    let imports = r#"import "std:collections::map" as dict;
        import "std:collections::set" as set;
        a: = dict::empty::<u64, string>();
        b: = set::empty::<u64>();"#;
    for (call, parameter, wrong) in [
        (r#"dict::get(borrow a, "missing")"#, "K", "\"missing\""),
        (r#"set::contains(borrow b, "missing")"#, "T", "\"missing\""),
        ("dict::try_insert(borrow a, 1u64, true, 1)", "V", "true"),
    ] {
        let src = format!("{imports}\nprint({call});");
        let err = compile_to_ir(&src).unwrap_err();
        assert!(
            err.message()
                .contains(&format!("conflicting arguments for {parameter}")),
            "{err:?}"
        );
        let span = err.primary_span().unwrap();
        assert_eq!(&src[span.start()..span.end()], wrong, "{call}");
    }
}
