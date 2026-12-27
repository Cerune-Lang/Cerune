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
fn string_range_example_reports_absolute_field_offsets() {
    check(
        include_str!("../../examples/string_range.ceru"),
        "4\n21\n",
        &["--string-heap-limit", "0", "--array-heap-limit", "0"],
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
