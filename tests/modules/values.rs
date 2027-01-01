use super::{Workspace, modules};

const SAMPLE: &str = include_str!("../../examples/sample_window.ceru");
const PATH: &str = include_str!("../../examples/path_record.ceru");
const ROUTES: &[(&str, &[&str])] = &[
    ("run", &[]),
    ("run-vm", &[]),
    ("run-mir", &[]),
    ("run-mir", &["--ssa"]),
    ("run-mir", &["--ssa", "--pass", "ssa-const-fold-v1"]),
    ("run-mir", &["--ssa", "--pass", "ssa-copy-elim-v1"]),
    ("run-mir", &["--ssa", "--pass", "ssa-sccp-v1"]),
    ("run-mir", &["--ssa", "--pass", "ssa-licm-v1"]),
];

fn check(source: &str, expected: &str, args: &[&str]) {
    let w = Workspace::new();
    let entry = w.put("value.ceru", source);
    for &(command, flags) in ROUTES {
        let out = w.cli(command, &entry, &[flags, args].concat());
        assert!(
            out.status.success(),
            "{command} {flags:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, expected.as_bytes(), "{command} {flags:?}");
    }
}

#[path = "../support/constant_cases.rs"]
mod constant_cases;

#[test]
fn standard_constants_preserve_limits_rounding_and_units_on_each_route() {
    let (source, expected) = constant_cases::CASES[2];
    check(source, expected, &[]);
}

#[test]
fn packet_constants_and_runtime_updates_match_through_each_ssa_pass() {
    for &(source, expected) in constant_cases::PACKETS {
        check(source, expected, &[]);
    }
}

#[test]
fn window_and_record_examples_use_observable_standard_sources() {
    check(
        SAMPLE,
        "59\n80\n0\n4294967295\n2\n12\n1\n64538327\n1478294467\n",
        &["--array-heap-limit", "0"],
    );
    check(
        PATH,
        "12\nsrc/星.ceru\nnone\n星.ceru\nceru\ntrue\ntrue\ntrue\n",
        &[],
    );
    for (src, names) in [
        (SAMPLE, ["math", "collections", "random", "option"]),
        (PATH, ["string", "path", "bytes", "option"]),
    ] {
        let module = modules::from_source(src).unwrap();
        let manifest = module.source_manifest();
        for name in names {
            assert!(manifest.contains(&format!("std:{name}")), "{manifest}");
        }
    }
}

#[test]
fn zero_length_unsuccessful_search_and_checked_arithmetic() {
    check(
        r#"
    import "std:collections" as items;
    import "std:option" as opt;
    import "std:math" as math;
    fn value(v:opt::Option<i64>)->i64 {
        return match v {
            opt::Option::<i64>::Some {value:n} => n,
            opt::Option::<i64>::None {} => -1,
        };
    }
    data:[i64;4]=[2,7,7,9];
    print(math::sum(borrow data[1 .. 1]));
    print(value(items::get(borrow data,-1)));
    print(value(items::get(borrow data,4)));
    print(value(items::get(borrow data,3)));
    print(value(items::position(borrow data,8i64)));
    print(value(items::position(borrow data,7i64)));
    print(items::lower_bound(borrow data[0 .. 0],7i64));
    print(items::lower_bound(borrow data,7i64));
    print(items::lower_bound(borrow data,10i64));
    real:[f64;3]=[0.5,1.25,2.0];
    print(math::sum(borrow real));
    print(math::min(-0.0f64,0.0f64));
    print(math::max(0.0f64,-0.0f64));
    nan:f64=0.0/0.0;
    print(math::min(nan,1.0f64)!=1.0f64);
    print(math::max(1.0f64,nan)!=1.0f64);
    "#,
        "0\n-1\n-1\n9\n-1\n1\n0\n1\n4\n3.75\n-0\n0\ntrue\ntrue\n",
        &["--array-heap-limit", "0"],
    );
}

#[test]
fn updating_a_borrowed_record_preserves_the_original_and_evaluates_fields_in_order() {
    check(
        r#"type Parcel { origin: i64, destination: i64, weights: [i64] }
        fn mark(n: i64) -> i64 { print(n); return n; }
        fn return_to_sender(borrow parcel: Parcel) -> Parcel {
            return Parcel {
                ..parcel,
                destination: mark(parcel.origin),
                origin: mark(parcel.destination),
            };
        }
        parcels: = [Parcel { origin: 2, destination: 5, weights: array_copy([7, 8]) }];
        back: = return_to_sender(borrow parcels[mark(0)]);
        print(parcels[0]);
        print(back);"#,
        concat!(
            "0\n2\n5\n",
            "{origin: 2, destination: 5, weights: [7, 8]}\n",
            "{origin: 5, destination: 2, weights: [7, 8]}\n",
        ),
        &[],
    );
}

#[test]
fn searches_borrow_the_array_and_copy_only_the_predicate_argument() {
    check(
        r#"import "std:collections::search" as items;
        type Box { data:[i64] }
        fn hit(b:Box)->bool { print(2); return b.data[0]==7; }
        data:[Box;1]=[Box{data:array_copy([7,8])}];
        print(items::position_if(borrow data,fn hit));
        print(items::rposition_if(borrow data,fn hit));
        print(data[0].data);"#,
        "2\nSome{value: 0}\n2\nSome{value: 0}\n[7, 8]\n",
        &["--array-heap-limit", "32"],
    );
}

#[test]
fn searches_stop_at_the_first_match_and_need_no_array_copies() {
    check(
        include_str!("../../examples/lookup_binding.ceru"),
        "Some{value: (2, 30)}\nSome{value: (0, 10)}\nSome{value: (1, 30)}\nNone{}\n",
        &["--array-heap-limit", "0"],
    );
    check(
        r#"import "std:collections::search" as items;
        fn present(row:(u8,bool))->bool {
            (id,ok): = row;
            print(id);
            return ok;
        }
        data:[(u8,bool);5]=[(1,false),(2,true),(3,true),(4,false),(5,false)];
        print(items::rposition_if(borrow data[3..3],fn present));
        print(items::position_if(borrow data,fn present));
        print(items::rposition_if(borrow data[1..5],fn present));
        print(items::rposition_if(borrow data[3..5],fn present));"#,
        "None{}\n1\n2\nSome{value: 1}\n5\n4\n3\nSome{value: 1}\n5\n4\nNone{}\n",
        &["--array-heap-limit", "0"],
    );
    let limit = &["--array-heap-limit", "0"];
    check(
        include_str!("../../examples/line_sizes.ceru"),
        "Some{value: (3, 3)}\nSome{value: (0, 3)}\nNone{}\n",
        limit,
    );
    check(
        include_str!("../../examples/first_alert.ceru"),
        "Some{value: 1}\nSome{value: 1}\nNone{}\n",
        limit,
    );
    check(
        r#"import "std:collections::search" as items;
        fn hit(n:u8)->bool {print(n);return n>1u8;}
        data:[u8;3]=[1,2,3];
        print(items::position_if(borrow data[1..1],fn hit));
        print(items::position_if(borrow data,fn hit));"#,
        "None{}\n1\n2\nSome{value: 1}\n",
        limit,
    );
}

#[test]
fn record_searches_visit_each_row_once_until_the_first_match_in_each_direction() {
    check(
        r#"import "std:collections::search" as search;
        type Row { id: i64, key: u8 }
        fn query() -> u8 { print("query"); return 7; }
        fn has_key(borrow row: Row, key: u8) -> bool {
            print(row.id);
            return row.key == key;
        }
        fn query_index() -> i64 { print("index"); return 2; }
        fn same_key(borrow row: Row, borrow other: Row) -> bool {
            return has_key(borrow row, other.key);
        }
        rows: = [
            Row { id: 10, key: 7 }, Row { id: 11, key: 2 }, Row { id: 12, key: 7 },
            Row { id: 13, key: 7 }, Row { id: 14, key: 9 }, Row { id: 15, key: 7 },
        ];
        print(search::position_by(borrow rows[1..5], query(), fn has_key));
        print(search::rposition_by(borrow rows[1..5], query(), fn has_key));
        print(search::position_by(borrow rows[2..2], query(), fn has_key));
        print(search::rposition_by(borrow rows[2..2], query(), fn has_key));
        print(search::position_by(borrow rows[1..5], 8u8, fn has_key));
        print(search::rposition_by(borrow rows[1..5], 8u8, fn has_key));
        print(search::position_with(borrow rows[1..5], borrow rows[query_index()], fn same_key));
        print(search::rposition_with(borrow rows[1..5], borrow rows[query_index()], fn same_key));
        print(search::position_with(borrow rows[2..2], borrow rows[query_index()], fn same_key));
        print(search::rposition_with(borrow rows[2..2], borrow rows[query_index()], fn same_key));
        print(search::position_with(borrow rows[2..5], borrow rows[1], fn same_key));
        print(search::rposition_with(borrow rows[2..5], borrow rows[1], fn same_key));"#,
        concat!(
            "query\n11\n12\nSome{value: 1}\n",
            "query\n14\n13\nSome{value: 2}\n",
            "query\nNone{}\nquery\nNone{}\n",
            "11\n12\n13\n14\nNone{}\n",
            "14\n13\n12\n11\nNone{}\n",
            "index\n11\n12\nSome{value: 1}\n",
            "index\n14\n13\nSome{value: 2}\n",
            "index\nNone{}\nindex\nNone{}\n",
            "12\n13\n14\nNone{}\n",
            "14\n13\n12\nNone{}\n",
        ),
        &["--array-heap-limit", "0"],
    );
}

#[test]
fn record_searches_require_predicates_to_borrow_the_row_and_any_borrowed_query() {
    for name in ["position", "rposition"] {
        for (variant, query, params) in [
            ("by", "7u8", "row: Row, key: u8"),
            ("with", "borrow rows[0]", "row: Row, borrow other: Row"),
            ("with", "borrow rows[0]", "borrow row: Row, other: Row"),
        ] {
            let source = format!(
                r#"import "std:collections::search" as search;
                type Row {{ key: u8 }}
                fn by_value({params}) -> bool {{ return true; }}
                rows: = [Row {{ key: 7 }}];
                print(search::{name}_{variant}(borrow rows, {query}, fn by_value));"#
            );
            let err = cerune_lang::compile_to_ir(&source).unwrap_err();
            let span = err.primary_span().unwrap();
            assert_eq!(&source[span.start()..span.end()], "fn by_value", "{err:?}");
            assert!(err.message().starts_with("expected fn(borrow "), "{err:?}");
        }
    }
}

#[test]
fn find_range_reports_the_first_match_relative_to_each_borrowed_slice() {
    check(
        r#"import "std:collections::search" as items;
        data: [u8; 8] = [255, 0, 0, 0, 13, 10, 0, 0];
        print(items::find_range(borrow data[1..1], borrow data[7..7]));
        print(items::find_range(borrow data[1..1], borrow data[1..2]));
        print(items::find_range(borrow data, borrow data[7..7]));
        print(items::find_range(borrow data, borrow data[1..3]));
        print(items::find_range(borrow data, borrow data[2..5]));
        print(items::find_range(borrow data[1..6], borrow data[4..6]));
        print(items::find_range(borrow data[1..5], borrow data[4..6]));
        print(items::find_range(borrow data, borrow data));
        print(items::find_range(borrow data[1..2], borrow data[1..3]));
        values: [(i64, bool); 3] = [(5, false), (5, true), (5, false)];
        print(items::find_range(borrow values, borrow values[1..3]));
        numbers: [f64; 3] = [0.0, -0.0, 0.0 / 0.0];
        print(items::find_range(borrow numbers, borrow numbers[1..2]));
        print(items::find_range(borrow numbers, borrow numbers[2..3]));
        "#,
        concat!(
            "Some{value: (0, 0)}\nNone{}\nSome{value: (0, 0)}\n",
            "Some{value: (1, 3)}\nSome{value: (2, 5)}\nSome{value: (3, 5)}\n",
            "None{}\nSome{value: (0, 8)}\nNone{}\n",
            "Some{value: (1, 3)}\nSome{value: (0, 1)}\nNone{}\n",
        ),
        &["--array-heap-limit", "0"],
    );
}

#[test]
fn find_range_compares_nested_dynamic_arrays_without_copying_rows() {
    // Only the three input rows fit. Copying an element during search would fail.
    check(
        r#"import "std:collections::search" as items;
        rows: [[i64]; 3] = [array_copy([1]), array_copy([2]), array_copy([1])];
        print(items::find_range(borrow rows, borrow rows[1..3]));
        "#,
        "Some{value: (1, 3)}\n",
        &["--array-heap-limit", "24"],
    );
}

#[test]
fn integer_square_roots_and_seeded_steps_match_independent_values() {
    use std::fmt::Write;
    let mut src = String::from("import \"std:math\" as m;import \"std:random\" as r;\n");
    let mut expected = String::new();
    for n in [
        0u64,
        1,
        2,
        3,
        4,
        15,
        16,
        17,
        4294967295,
        4294967296,
        4294967295u64.pow(2) - 1,
        4294967295u64.pow(2),
        u64::MAX,
    ] {
        writeln!(src, "print(m::isqrt({n}u64));").unwrap();
        writeln!(expected, "{}", n.isqrt()).unwrap();
    }
    for seed in [0u32, 1, 1337, 2147483646, 2147483647, u32::MAX] {
        writeln!(src, "print(r::next_u31({seed}u32));").unwrap();
        writeln!(expected, "{}", u64::from(seed) * 48271 % 2147483647).unwrap();
    }
    check(&src, &expected, &[]);
}

#[test]
fn byte_field_failure_keeps_the_next_read_and_original_array() {
    check(
        r#"
        import "std:bytes" as b;
        import "std:option" as opt;
        fn read(borrow data: [u8], width: i64) -> opt::Option<u64> {
            value: u64 = b::read_le(borrow data, 0, width)?;
            print("decoded");
            return opt::Option::<u64>::Some { value: value };
        }
        mut data: [u8] = array_copy([0u8, 255u8, 255u8, 0u8]);
        print(read(borrow data[1..3], 3));
        saved: = read(borrow data[1..3], 2);
        data[1] = 1u8;
        print(saved);
        print(data);
        "#,
        "None{}\ndecoded\nSome{value: 65535}\n[0, 1, 255, 0]\n",
        &["--array-heap-limit", "32"],
    );
}

#[test]
fn scalar_positions_keep_byte_offsets_in_both_saved_images() {
    let source = include_str!("../../examples/scalar_positions.ceru");
    let module = modules::from_source(source).unwrap();
    super::route_checks::check_saved(&module, "(12, 16)\nSome{value: \"🌙\"}\n8\n", 8);
}

#[test]
fn string_range_example_reports_absolute_field_offsets() {
    check(
        include_str!("../../examples/string_range.ceru"),
        "4\n21\n",
        &["--string-heap-limit", "0", "--array-heap-limit", "0"],
    );
}

#[test]
fn split_range_finds_complete_separators_without_copying_fields() {
    check(
        r#"import "std:string::split" as split;
        text: string = "海\0\r\n🌙";
        print(split::range(text, 3, 6, "\r\n"));
        print(split::range(text, 3, 5, "\r\n"));
        print(split::range(text, 0, 4, "\0"));
        print(split::range(text, 6, 10, "🌙"));
        print(split::range(text, 6, 6, ""));
        print(split::range("", 0, 0, ""));
        print(split::range(text, 1, 10, ""));
        print(split::range(text, 0, 7, "海"));
        print(split::range(text, -1, 0, ""));
        print(split::range(text, 6, 3, ""));
        print(split::range(text, 0, 11, ""));
        print(split::range("ababa", 0, 5, "aba"));
        print(split::range("ababa", 1, 5, "aba"));"#,
        concat!(
            "Some{value: (4, 6)}\nNone{}\nSome{value: (3, 4)}\nSome{value: (6, 10)}\n",
            "Some{value: (6, 6)}\nSome{value: (0, 0)}\n",
            "None{}\nNone{}\nNone{}\nNone{}\nNone{}\n",
            "Some{value: (0, 3)}\nSome{value: (2, 5)}\n",
        ),
        &["--string-heap-limit", "0", "--array-heap-limit", "0"],
    );
}

#[test]
fn split_once_keeps_the_remaining_text_and_empty_fields() {
    check(
        include_str!("../../examples/split_fields.ceru"),
        "tags\n3\n4\n0\n1\n0\n",
        &[],
    );
    check(
        r#"import "std:option" as opt;
        import "std:string::split" as split;
        fn fields(text: string, separator: string) -> void {
            match split::once(text, separator) {
                opt::Option::<(string, string)>::Some { value: (left, right) } => {
                    print(left);
                    print(right);
                },
                opt::Option::<(string, string)>::None {} => { print("missing"); },
            }
        }
        fields("海\0🌙\r\nA\0B", "🌙");
        fields("ababa", "aba");
        fields("e\u{301}", "é");
        fields("e\u{301}", "\u{301}");
        fields("::A::", "::");
        fields("猫", "");
        fields("", "");
        fields("", ":");"#,
        "海\0\n\r\nA\0B\n\nba\nmissing\ne\n\n\nA::\n\n猫\n\n\nmissing\n",
        &[],
    );
}

#[test]
fn join_inserts_separators_between_fields_and_reuses_single_strings() {
    check(
        include_str!("../../examples/string_join.ceru"),
        "東京 → 品川 → 川崎 → 横浜\n品川・川崎\n東京,,横浜\n東京横浜\n",
        &[],
    );
    check(
        r#"import "std:string" as s;
        fields: [string; 3] = ["", "", "last"];
        print(s::join(borrow fields[1..1], "/"));
        print(s::join(borrow fields[2..3], "/"));
        print(s::join(borrow fields[0..2], ""));"#,
        "\nlast\n\n",
        &["--string-heap-limit", "0", "--array-heap-limit", "0"],
    );
    check(
        r#"import "std:string" as s;
        fields: [string; 3] = ["", "", ""];
        print(s::join(borrow fields, "\0\r\n"));"#,
        "\0\r\n\0\r\n\n",
        &["--string-heap-limit", "6", "--array-heap-limit", "48"],
    );
}

#[test]
fn utf8_limits_empty_substrings_nul_and_lexical_separators() {
    check(
        r#"
    import "std:string" as t;
    import "std:option" as opt;
    import "std:path" as p;
    import "std:bytes" as b;
    fn show(v:opt::Option<string>)->void{
        match v {
            opt::Option::<string>::Some {value:s} => {print(s);},
            opt::Option::<string>::None {} => {print("-");},
        }
    }
    fn pos(v:opt::Option<i64>)->i64 {
        return match v {
            opt::Option::<i64>::Some {value:n} => n,
            opt::Option::<i64>::None {} => -1,
        };
    }
    show(t::slice("A水\0\r\n",1,7));
    show(t::slice("水",1,1));
    show(t::slice("水",2,3));
    show(t::slice("水",0,2));
    show(t::slice("水",-1,3));
    show(t::slice("水",3,0));
    show(t::slice("水",3,4));
    show(t::slice("水",3,3));
    print(pos(t::find("","")));
    print(pos(t::find("ああい","あい")));
    print(pos(t::find("é","é")));
    print(t::starts_with("",""));
    print(t::ends_with("","水"));
    print(t::ends_with("A\0","\0"));
    bytes:[u8;2]=[0,255];
    print(b::ends_with(borrow bytes,borrow bytes[0 .. 0]));
    print(b::ends_with(borrow bytes[0 .. 0],borrow bytes));
    print(b::ends_with(borrow bytes,borrow bytes[0 .. 1]));
    slash:p::Separators=p::Separators::Slash{};
    show(p::extension("root.tmp/.gitignore",slash));
    show(p::extension("a.",slash));
    show(p::extension("a.b.tar.gz",slash));
    show(p::file_name("foo/",slash));
    show(p::file_name("foo\\bar",slash));
    show(p::file_name("foo\\bar",p::Separators::SlashOrBackslash{}));
    "#,
        "水\0\r\n\n-\n-\n-\n-\n-\n-\n\n0\n3\n-1\ntrue\nfalse\ntrue\ntrue\nfalse\nfalse\n-\n-\ngz\n-\nfoo\\bar\nbar\n",
        &[],
    );
}

#[test]
fn sum_overflow_retains_the_library_operation_and_prior_output() {
    let w = Workspace::new();
    let path=w.put("fail.ceru",r#"import "std:math" as m; data:[u8;2]=[255,1];print("before");print(m::sum(borrow data));print("after");"#);
    let mut first = None;
    let source = include_str!("../../src/standard/math.ceru");
    let at = source.find("total + sample").unwrap();
    for (i, &(route, flags)) in ROUTES.iter().enumerate() {
        let name = format!("fail-{i}.jsonl");
        for tracing in [false, true] {
            let mut args = flags.to_vec();
            args.extend(["--diagnostic-format", "runtime-v1"]);
            if tracing {
                args.extend(["--trace", &name, "--trace-event-limit", "1"]);
            }
            let out = w.cli(route, &path, &args);
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(out.stdout, b"before\n");
            let reason = String::from_utf8(out.stderr).unwrap();
            assert!(
                reason.contains("code=integer-overflow")
                    && reason.contains(&format!(
                        "file=2 bytes={at}..{}",
                        at + "total + sample".len()
                    )),
                "{reason}"
            );
            assert_eq!(first.get_or_insert_with(|| reason.clone()), &reason);
        }
    }
}

#[test]
fn standard_checks_keep_the_success_value_and_return_observable_failures() {
    use cerune_lang::{compile_to_ir, ir_executor, run_vm, runtime::trace::Event};
    const SOURCE: &str = include_str!("../../examples/modules/checks.ceru");
    let expected = "Ok{value: 0.30000000000000004}\nErr{error: Condition{}}\nErr{error: OutsideTolerance{}}\nOk{value: \"青\"}\n";
    let unit = modules::from_source(SOURCE).unwrap();
    let manifest = unit.source_manifest();
    assert!(manifest.contains("std:test"));
    assert!(manifest.contains("std:result"));
    let ir = compile_to_ir(SOURCE).unwrap();
    for limit in [0, 1, 4096] {
        let (result, trace) = ir_executor::run_with_trace(&ir, limit);
        assert_eq!(result.unwrap(), expected);
        if limit == 4096 {
            // Only the two ordered pairs reach the comparison. The final
            // check runs just once because the last midpoint misses.
            for (call, count) in [
                ("test::check(", 3),
                ("test::near(", 2),
                ("test::different(", 1),
            ] {
                let start = SOURCE.find(call).unwrap();
                let sites: Vec<_> = trace
                    .events()
                    .iter()
                    .filter_map(|e| match e {
                        Event::Call { site, .. } if site.span.start() == start => {
                            Some(site.node.unwrap())
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(sites.len(), count);
                assert!(sites.iter().all(|site| site == &sites[0]));
            }
        }
    }
    assert_eq!(run_vm(SOURCE).unwrap(), expected);
}

#[test]
fn check_arguments_run_once_in_order_and_keep_the_failure_site() {
    use cerune_lang::{RunError, compile_to_ir, ir_executor, run_vm};
    let src = r#"import "std:test" as test;
        fn step(n:i64)->i64{print(n);return n;}
        print(test::equal(step(1),step(2)));
        print(test::different(step(3),4 / step(0)));
        print(99);"#;
    let expected = "1\n2\nErr{error: ExpectedEqual{}}\n3\n0\n";
    let ir = compile_to_ir(src).unwrap();
    let err = ir_executor::run(&ir).unwrap_err();
    assert_eq!(err.output(), expected);
    let stop = err.runtime_failure().unwrap();
    assert_eq!(stop.code.name(), "division-by-zero");
    assert_eq!(stop.span.start(), src.find("4 / step").unwrap());
    let Err(RunError::Execution(vm)) = run_vm(src) else {
        panic!("expected an arithmetic stop")
    };
    assert_eq!(vm.runtime_failure(), Some(stop));
    assert_eq!(vm.vm_error().output(), expected);
}

#[test]
fn compare_with_exact_and_relative_tolerances_in_the_operand_type() {
    check(
        r#"import "std:test" as test;
import "std:result" as result;
print(test::equal(0.0f64, -0.0));
print(test::different(0u8, 0u8));
print(test::near(2.0f32, 1.75f32, 0.25f32, 0.0f32));
print(test::near(2.0f64, 1.75, 0.0, 0.125));
print(test::near(2.0f64, 1.75, 0.0, 0.124));
print(test::near(0.0f64, -0.0, 0.0, 0.0));
infinity:f64 = 1.0/0.0;
nan:f64 = 0.0/0.0;
print(test::near(0.0f64, 0.0, -0.125, 0.0));
print(test::near(1.0f64, 1.0, 0.0, infinity));
print(test::near(0.0f64, 0.0, nan, 0.0));
print(test::near(nan, 1.0, 0.0, 0.0));
print(test::near(infinity, infinity, 0.0, 0.0));
big:f32=300000000000000000000000000000000000000.0f32;
print(test::near(-big,big,0.0f32,1.75f32));
match test::near(-big, big, 0.0f32, 2.0f32) {
    result::Result::<f32, test::Failure>::Ok { value: v } => { print(v == -big); },
    result::Result::<f32, test::Failure>::Err { error: e } => { print(e); },
}
print(test::check(false));
print(test::equal("青\0", "青"));
print(test::equal(18446744073709551615u64,18446744073709551615u64));"#,
        r#"Ok{value: 0}
Err{error: ExpectedDifferent{}}
Ok{value: 2}
Ok{value: 2}
Err{error: OutsideTolerance{}}
Ok{value: 0}
Err{error: InvalidTolerance{}}
Err{error: InvalidTolerance{}}
Err{error: InvalidTolerance{}}
Err{error: NonFinite{}}
Err{error: NonFinite{}}
Err{error: OutsideTolerance{}}
true
Err{error: Condition{}}
Err{error: ExpectedEqual{}}
Ok{value: 18446744073709551615}
"#,
        &[],
    );
}
