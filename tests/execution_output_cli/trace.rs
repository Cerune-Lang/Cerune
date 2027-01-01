use super::{generated::Route, test_dir};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(route: &str, source: &Path, trace: Option<&Path>, extra: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
    cmd.arg(route).arg(source);
    if let Some(path) = trace {
        cmd.arg("--trace").arg(path);
    }
    cmd.args(extra).output().unwrap()
}
fn emit_wat(src: &Path, wat: &Path, trace: bool, extra: &[&str]) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
    cmd.arg("emit-wat").arg(src).args(extra).arg("-o").arg(wat);
    if trace {
        cmd.arg("--with-trace");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn rows(path: &Path) -> Vec<Value> {
    let raw = fs::read_to_string(path).unwrap();
    assert!(raw.ends_with('\n'));
    raw.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
fn same_run(actual: &Output, expected: &Output) {
    assert_eq!(actual.status, expected.status);
    assert_eq!(actual.stdout, expected.stdout);
    assert_eq!(actual.stderr, expected.stderr);
}

const BORROWED_CALLS: &str = r#"
    type Header { base: i64, data: [i64] }
    fn mark(n: i64) -> i64 { print(n); return n; }
    fn fail(borrow row: Header, borrow xs: [i64], n: i64) -> i64 { return 1 / 0; }
    fn read(borrow row: Header, borrow xs: [i64], n: i64) -> i64 {
        print(5);
        return row.base + xs[0] + n;
    }
    ops: = [fn fail, fn read];
    row: = Header { base: 8, data: array_copy([10, 20, 30]) };
    print(invoke(ops[mark(1)], borrow row, borrow row.data[mark(2) .. mark(3)], mark(4)));
    print(invoke(ops[mark(0)], borrow row, borrow row.data[mark(1) .. mark(6)], mark(7)));
"#;

fn check_borrowed_calls(hir: &Output, path: &Path) {
    assert_eq!(hir.stdout, b"1\n2\n3\n4\n5\n42\n0\n1\n6\n");
    let log = rows(path);
    let site = |row: &Value| {
        let start = row["start"].as_u64().unwrap() as usize;
        let end = row["end"].as_u64().unwrap() as usize;
        &BORROWED_CALLS[start..end]
    };
    let calls: Vec<_> = log
        .iter()
        .filter(|r| r["event"] == "call")
        .map(|r| (r["function"].as_str().unwrap(), site(r)))
        .collect();
    assert_eq!(
        calls,
        [
            ("mark", "mark(1)"),
            ("mark", "mark(2)"),
            ("mark", "mark(3)"),
            ("mark", "mark(4)"),
            (
                "read",
                "invoke(ops[mark(1)], borrow row, borrow row.data[mark(2) .. mark(3)], mark(4))"
            ),
            ("mark", "mark(0)"),
            ("mark", "mark(1)"),
            ("mark", "mark(6)"),
        ]
    );
    let stop = log.iter().find(|r| r["event"] == "stop").unwrap();
    assert_eq!(stop["code"], "array-range-out-of-bounds");
    assert_eq!(site(stop), "borrow row.data[mark(1) .. mark(6)]");
}

#[test]
fn aliases_and_exact_jsonl_limits() {
    let temp = test_dir::directory("output-cli-trace-bounds");
    let dir = temp.path();
    let src = Path::new("examples/recursion/factorial.ceru");
    let normal = run("run", src, None, &[]);
    assert_eq!(normal.stdout, b"120\n1\n");
    let path = dir.join("full");
    same_run(&run("run", src, Some(&path), &[]), &normal);
    let bytes = fs::read(&path).unwrap();
    let full = rows(&path);
    assert_eq!(full.len(), 19);
    for (i, event) in full[..18].iter().enumerate() {
        assert_eq!(event["seq"], i + 1);
        assert_eq!(event["schema"], "trace-v1");
    }
    assert_eq!(full[0]["function"], "factorial");
    assert_eq!(full[1]["taken"], false);
    assert_eq!(full[18]["status"], "complete");
    let exact = dir.join("exact");
    same_run(
        &run(
            "run-ir",
            src,
            Some(&exact),
            &[
                "--trace-byte-limit",
                &bytes.len().to_string(),
                "--trace-event-limit",
                "18",
            ],
        ),
        &normal,
    );
    assert_eq!(fs::read(exact).unwrap(), bytes);
    for (name, opts, count, reason) in [
        (
            "short",
            vec![
                "--trace-byte-limit".to_owned(),
                (bytes.len() - 1).to_string(),
            ],
            17,
            "byte-limit",
        ),
        (
            "small",
            vec!["--trace-byte-limit".into(), "128".into()],
            0,
            "byte-limit",
        ),
        (
            "zero",
            vec!["--trace-event-limit".into(), "0".into()],
            0,
            "event-limit",
        ),
        (
            "prefix",
            vec!["--trace-event-limit".into(), "2".into()],
            2,
            "event-limit",
        ),
    ] {
        let path = dir.join(name);
        same_run(
            &run(
                "run",
                src,
                Some(&path),
                &opts.iter().map(String::as_str).collect::<Vec<_>>(),
            ),
            &normal,
        );
        let saved = rows(&path);
        assert_eq!(saved.len(), count + 1);
        assert_eq!(saved[..count], full[..count]);
        assert_eq!(saved[count]["event"], "end");
        assert_eq!(saved[count]["status"], reason);
        if opts[0] == "--trace-byte-limit" {
            assert!(fs::metadata(path).unwrap().len() <= opts[1].parse::<u64>().unwrap());
        }
    }
}

#[test]
fn executors_match_hir_events_output_and_stops() {
    let temp = test_dir::directory("output-cli-trace-routes");
    let dir = temp.path();
    let branch = fs::read_to_string("experiments/lean/branch.ceru").unwrap();
    let choose = |name: &str, calls: &str| {
        let path = dir.join(name);
        fs::write(&path, format!("{branch}\n{calls}")).unwrap();
        path
    };
    let calls = (0..=253)
        .map(|i| format!("print(choose({i}));\n"))
        .collect::<String>();
    let values = choose("branch-values.ceru", &calls);
    let overflow = choose("branch-254.ceru", "print(choose(254));");
    let overflow_max = choose("branch-255.ceru", "print(choose(255));");
    // Keep the function text intact so trace sites match the Lean and K fixtures.
    let failure = fs::read_to_string("experiments/lean/for_update_failure.ceru").unwrap();
    let (failure, tail) = failure.split_once("print(advance(1));").unwrap();
    assert!(tail.trim().is_empty());
    let mut loops = Vec::new();
    let mut add_loop = |name: &str, program: String, success| {
        let path = dir.join(format!("{name}.ceru"));
        fs::write(&path, program).unwrap();
        loops.push((path, success));
    };
    for (name, fixture, first_failure) in [
        ("for", "for_control", 251),
        ("while", "loop", 252),
        ("while-control", "loop_control", 250),
        ("while-nested", "nested_loop_control", 254),
    ] {
        let source = fs::read_to_string(format!("experiments/lean/{fixture}.ceru")).unwrap();
        let calls = (0..first_failure)
            .map(|i| format!("print(advance({i}));\n"))
            .collect::<String>();
        add_loop(
            &format!("{name}-values"),
            format!("{source}\n{calls}"),
            true,
        );
        for i in first_failure..=255 {
            add_loop(
                &format!("{name}-{i}"),
                format!("{source}\nprint(advance({i}));"),
                false,
            );
        }
    }
    for i in [0, 254, 255] {
        add_loop(
            &format!("for-failure-{i}"),
            format!("{failure}print(17);\nprint(advance({i}));"),
            false,
        );
    }
    let bounds = dir.join("bounds.ceru");
    fs::write(
        &bounds,
        "fn pair()->[i64; 2] { return [4,9]; } a:[i64; 2]=pair(); print(a[1]); print(a[2]);",
    )
    .unwrap();
    let input = dir.join("bad-input.ceru");
    fs::write(
        &input,
        r#"import "std:io" as io; fn main()->void {print(11); print(io::read_line(0));print(12);}"#,
    )
    .unwrap();
    let no_root = dir.join("no-root.ceru");
    fs::write(
        &no_root,
        r#"import "std:fs::bytes" as fs;
fn main()->void {print(11);print(fs::read_bytes("private.bin", 16));print(12);}"#,
    )
    .unwrap();
    let implicit = dir.join("main.ceru");
    fs::write(&implicit, "fn main()->void { if true { print(7); } }").unwrap();
    let protected = dir.join("protected.ceru");
    fs::write(
        &protected,
        r#"import "std:runtime" as rt;
           fn ready(n:i64)->bool {print(n);return n>0;}
           fn pick(n:i64)->i64 {return if ready(n) {12/n} else {9/n};}
           print(pick(4));
           print(rt::attempt::<i64>(pick(0)));
           print(rt::attempt::<i64>(if ready(3) {pick(3)} else {1/0}));
           print(rt::attempt::<i64>(if 1/0>0 {3} else {4}));"#,
    )
    .unwrap();
    let predicate_stop = dir.join("predicate-stop.ceru");
    fs::write(
        &predicate_stop,
        r#"import "std:collections::search" as items;
           fn test(n:i64)->bool { print(n); return 12/n > 6; }
           values:[i64;3]=[2,0,1];
           print(items::position_if(borrow values,fn test));"#,
    )
    .unwrap();
    let cleanup_stop = dir.join("cleanup-stop.ceru");
    fs::write(
        &cleanup_stop,
        "fn emit(n:i64)->void { print(n); }
         fn close(n:i64)->void { print(10/n); }
         fn read(n:i64)->i64 {
             defer emit(9);
             defer close(n);
             print(7);
             return n+1;
         }
         print(read(0));",
    )
    .unwrap();
    let guard_stop = dir.join("tuple-guard-stop.ceru");
    fs::write(
        &guard_stop,
        r#"enum Pair { Found { pair: (i64, i64) } }
           fn load() -> Pair { print(17); return Pair::Found { pair: (1, 0) }; }
           match load() {
               Pair::Found { pair: (x, y) } if x / y > 0 => { print(18); },
               Pair::Found { pair: _ } => { print(19); },
           }"#,
    )
    .unwrap();
    let tuple_stop = dir.join("tuple-stop.ceru");
    fs::write(
        &tuple_stop,
        "fn mark(n:i64)->i64 { print(n); return n; }
         (first, _, last): = (mark(1), mark(2) / 0, mark(3));
         print(first + last);",
    )
    .unwrap();
    let selection = dir.join("selection.ceru");
    fs::write(
        &selection,
        "fn mark(n:i64)->i64 { print(n); return n; }
         print(if mark(1) == 0 { 7/0 } else if mark(2) == 2 { mark(3) } else { 9 });
         print(if false { 6/0 } else { 8/0 });",
    )
    .unwrap();
    let operation = dir.join("operation.ceru");
    fs::write(
        &operation,
        "fn add<const N: i64>(x: i64) -> i64 { return x + N; }
         ops: = [fn add::<2>, fn add::<9>];
         print(invoke(ops[1], 3));",
    )
    .unwrap();
    let borrowed = dir.join("borrowed-calls.ceru");
    fs::write(&borrowed, BORROWED_CALLS).unwrap();
    let factorial = Path::new("examples/recursion/factorial.ceru");
    for (i, (src, extra, success)) in [
        (protected.as_path(), &[][..], true),
        (operation.as_path(), &["--call-depth-limit", "1"][..], true),
        (borrowed.as_path(), &[][..], false),
        (Path::new("examples/split_fields.ceru"), &[][..], true),
        (Path::new("examples/line_sizes.ceru"), &[][..], true),
        (Path::new("examples/first_alert.ceru"), &[][..], true),
        (Path::new("examples/lookup_binding.ceru"), &[][..], true),
        (predicate_stop.as_path(), &[][..], false),
        (cleanup_stop.as_path(), &[][..], false),
        (Path::new("examples/scope_exit.ceru"), &[][..], true),
        (guard_stop.as_path(), &[][..], false),
        (tuple_stop.as_path(), &[][..], false),
        (Path::new("examples/tuple_bindings.ceru"), &[][..], true),
        (selection.as_path(), &[][..], false),
        (Path::new("examples/value_selection.ceru"), &[][..], true),
        (factorial, &[][..], true),
        (factorial, &["--trace-event-limit", "2"][..], true),
        (factorial, &["--trace-byte-limit", "128"][..], true),
        (factorial, &["--call-depth-limit", "3"][..], false),
        (implicit.as_path(), &[][..], true),
        (input.as_path(), &[][..], false),
        (no_root.as_path(), &[][..], false),
        (bounds.as_path(), &[][..], false),
        (values.as_path(), &[][..], true),
        (overflow_max.as_path(), &[][..], false),
        (overflow.as_path(), &[][..], false),
        (Path::new("examples/runtime_index.ceru"), &[][..], true),
        (Path::new("examples/runtime_boolean.ceru"), &[][..], true),
        (Path::new("examples/runtime_slice.ceru"), &[][..], true),
        (Path::new("examples/runtime_assignment.ceru"), &[][..], true),
        (Path::new("examples/runtime_float.ceru"), &[][..], true),
        (Path::new("examples/runtime_arithmetic.ceru"), &[][..], true),
        (Path::new("examples/runtime_conversion.ceru"), &[][..], true),
        (Path::new("examples/runtime_conditions.ceru"), &[][..], true),
        (Path::new("examples/runtime_capture.ceru"), &[][..], true),
        (Path::new("examples/loop_control.ceru"), &[][..], true),
        (Path::new("examples/short_circuit.ceru"), &[][..], true),
        (
            Path::new("examples/recursion/owned_generic.ceru"),
            &[][..],
            true,
        ),
        (Path::new("examples/modules/failure.ceru"), &[][..], false),
        (
            Path::new("examples/modules/failure.ceru"),
            &["--call-depth-limit", "1"][..],
            false,
        ),
    ]
    .into_iter()
    .chain(
        loops
            .iter()
            .map(|(src, success)| (src.as_path(), &[][..], *success)),
    )
    .enumerate()
    {
        let flags = [&["--diagnostic-format", "runtime-v1"][..], extra].concat();
        let hir_path = dir.join(format!("{i}-hir"));
        let hir = run("run", src, Some(&hir_path), &flags);
        assert_eq!(hir.status.success(), success, "{src:?}");
        if src == borrowed {
            check_borrowed_calls(&hir, &hir_path);
        }
        let expected = fs::read(hir_path).unwrap();
        if src == guard_stop {
            assert_eq!(hir.stdout, b"17\n");
            let history =
                cerune_lang::runtime::trace::file::History::read(expected.as_slice()).unwrap();
            assert_eq!(
                history.records().last().unwrap().stop_code(),
                Some("division-by-zero")
            );
        }
        let depth_flag = extra.starts_with(&["--call-depth-limit"]);
        if src == input || src == no_root {
            assert_eq!(hir.stdout, b"11\n");
            let log =
                cerune_lang::runtime::trace::file::History::read(expected.as_slice()).unwrap();
            let stop = log.records().last().unwrap();
            let (operation, reason) = if src == input {
                ("read-line", "invalid-limit")
            } else {
                assert!(
                    !std::str::from_utf8(&expected)
                        .unwrap()
                        .contains("private.bin")
                );
                ("read-bytes", "unconfigured")
            };
            assert_eq!(stop.stop_operation(), Some(operation));
            assert_eq!(stop.stop_code(), Some(reason));
            assert_eq!(log.calls_at(stop.sequence()).count(), 2);
        }
        if src == operation {
            // Taking two references is free of calls. The selected body uses
            // the single allowed frame and the dispatch helper stays invisible.
            assert_eq!(hir.stdout, b"12\n");
            let history =
                cerune_lang::runtime::trace::file::History::read(expected.as_slice()).unwrap();
            let calls: Vec<_> = history
                .records()
                .iter()
                .filter_map(|r| r.called_function())
                .collect();
            assert_eq!(calls, ["$generic_1_add"]);
        }
        if depth_flag && !success {
            let log =
                cerune_lang::runtime::trace::file::History::read(expected.as_slice()).unwrap();
            let stop = log.records().last().unwrap();
            assert_eq!(stop.stop_operation(), Some("call"));
            assert_eq!(stop.stop_code(), Some("depth-limit"));
            assert_eq!(
                log.calls_at(stop.sequence()).count(),
                extra[1].parse::<usize>().unwrap()
            );
        }
        for route in [
            Route::C,
            Route::Llvm,
            Route::Qbe,
            Route::Native,
            Route::NativeSsa,
        ] {
            let Some(exe) = route.compile(
                &dir.join(format!("{i}-{route:?}-build")),
                src,
                if depth_flag { extra } else { &[] },
            ) else {
                continue;
            };
            let path = dir.join(format!("{i}-{route:?}"));
            let mut args = vec!["--cerune-runtime-v1", "--trace", path.to_str().unwrap()];
            if !depth_flag {
                args.extend_from_slice(extra);
            }
            args.push("--");
            let normal = super::generated::run(&exe, &[]);
            let actual = super::generated::run(&exe, &args);
            same_run(&actual, &normal);
            if matches!(route, Route::Native | Route::NativeSsa) {
                let plain = route
                    .compile_mode(
                        &dir.join(format!("{i}-{route:?}-plain")),
                        src,
                        if depth_flag { extra } else { &[] },
                        false,
                    )
                    .unwrap();
                same_run(&actual, &super::generated::run(&plain, &[]));
            }
            assert_eq!(actual.status.success(), success);
            assert_eq!(actual.stdout, hir.stdout);
            let diagnostic = |r: &Output| String::from_utf8_lossy(&r.stderr).replace("\r\n", "\n");
            assert_eq!(
                diagnostic(&actual).trim_start_matches("cerune: "),
                diagnostic(&hir).trim_start_matches("cerune: ")
            );
            assert_eq!(fs::read(path).unwrap(), expected, "{src:?} {route:?}");
        }
        if let Some(host) = std::env::var_os("CERUNE_TEST_WAT_HOST") {
            let wat = dir.join(format!("{i}.wat"));
            emit_wat(src, &wat, true, if depth_flag { extra } else { &[] });
            let path = dir.join(format!("{i}-wat"));
            let invoke = |args: &[&str]| {
                Command::new(&host)
                    .arg(&wat)
                    .args(args)
                    .arg("--")
                    .output()
                    .unwrap()
            };
            let mut options = vec!["--trace", path.to_str().unwrap()];
            if !depth_flag {
                options.extend_from_slice(extra);
            }
            let actual = invoke(&options);
            same_run(&actual, &invoke(&[]));
            assert_eq!(
                actual.status.success(),
                success,
                "{src:?}: {}",
                String::from_utf8_lossy(&actual.stderr)
            );
            assert_eq!(actual.stdout, hir.stdout);
            assert_eq!(
                String::from_utf8_lossy(&actual.stderr).trim_start_matches("cerune: "),
                String::from_utf8_lossy(&hir.stderr).trim_start_matches("cerune: ")
            );
            assert_eq!(fs::read(path).unwrap(), expected, "{src:?} WAT");
        }
        for (name, command, options) in [
            ("mir", "run-mir", &[][..]),
            ("ssa", "run-mir", &["--ssa"][..]),
            ("vm", "run-vm", &[][..]),
        ] {
            let route_flags = [flags.as_slice(), options].concat();
            let path = dir.join(format!("{i}-{name}"));
            same_run(&run(command, src, Some(&path), &route_flags), &hir);
            assert_eq!(fs::read(path).unwrap(), expected, "{src:?} {name}");
        }
    }
}

#[test]
fn resolved_native_branches_keep_the_original_trace() {
    let temp = test_dir::directory("output-cli-sccp-branch");
    let dir = temp.path();
    let source = dir.join("branch.ceru");
    fs::write(
        &source,
        r#"
        fn choose(flag:bool)->i64 {
            mut v:i64=0;
            if flag {v=12*3;}else{v=36;}
            if v!=36 {return 1/0;}
            if v==36 {print(36);}
            return v;
        }
        print(choose(true));print(choose(false));print(9/0);
    "#,
    )
    .unwrap();
    let expected = dir.join("hir");
    let hir = run(
        "run",
        &source,
        Some(&expected),
        &["--diagnostic-format", "runtime-v1"],
    );
    assert!(!hir.status.success());
    assert_eq!(hir.stdout, b"36\n36\n36\n36\n");
    let flags = ["--pass", cerune_lang::mir::ssa::sccp::PASS];
    let Some(exe) = Route::NativeSsa.compile(&dir.join("record"), &source, &flags) else {
        return;
    };
    let plain = Route::NativeSsa
        .compile_mode(&dir.join("plain"), &source, &flags, false)
        .unwrap();
    let path = dir.join("actual");
    let out = super::generated::run(
        &exe,
        &[
            "--cerune-runtime-v1",
            "--trace",
            path.to_str().unwrap(),
            "--",
        ],
    );
    same_run(&out, &super::generated::run(&plain, &[]));
    assert!(!out.status.success());
    assert_eq!(out.stdout, hir.stdout);
    let diagnostic = |r: &Output| String::from_utf8_lossy(&r.stderr).replace("\r\n", "\n");
    assert_eq!(
        diagnostic(&out).trim_start_matches("cerune: "),
        diagnostic(&hir).trim_start_matches("cerune: ")
    );
    assert_eq!(fs::read(&path).unwrap(), fs::read(&expected).unwrap());
}

#[test]
fn native_trace_preserves_float_results_and_stack_arguments() {
    let temp = test_dir::directory("output-cli-native-trace-abi");
    let dir = temp.path();
    let floats = dir.join("returns.ceru");
    fs::write(&floats,"fn single(x:f32)->f32{return x;} fn double(x:f64)->f64{return x;} print(single(1.25)); print(double(-2.75));").unwrap();
    for src in [
        floats.as_path(),
        Path::new("examples/function_arguments.ceru"),
    ] {
        for route in [Route::Native, Route::NativeSsa] {
            let case = dir.join(format!(
                "{}-{route:?}",
                src.file_stem().unwrap().to_str().unwrap()
            ));
            let Some(exe) = route.compile(&case, src, &[]) else {
                return;
            };
            let hir = case.join("hir.jsonl");
            let path = case.join("native.jsonl");
            let reference = run("run", src, Some(&hir), &[]);
            assert!(reference.status.success());
            let actual = super::generated::run(
                &exe,
                &[
                    "--cerune-runtime-v1",
                    "--trace",
                    path.to_str().unwrap(),
                    "--",
                ],
            );
            same_run(&actual, &reference);
            assert_eq!(fs::read(hir).unwrap(), fs::read(path).unwrap());
        }
    }
}

#[test]
fn stops_and_save_errors_preserve_execution_diagnostics() {
    let temp = test_dir::directory("output-cli-trace-stop");
    let dir = temp.path();
    let src = dir.join("bad.ceru");
    fs::write(
        &src,
        "// 日本語\nfn crash()->i64 {print(7);return 1 / 0;} print(crash());",
    )
    .unwrap();
    let flags = ["--diagnostic-format", "runtime-v1"];
    let normal = run("run", &src, None, &flags);
    assert!(!normal.status.success());
    let path = dir.join("stop");
    same_run(&run("run", &src, Some(&path), &flags), &normal);
    let saved = rows(&path);
    assert_eq!(saved.len(), 3);
    assert_eq!(saved[1]["event"], "stop");
    assert_eq!(saved[1]["code"], "division-by-zero");
    let range =
        saved[1]["start"].as_u64().unwrap() as usize..saved[1]["end"].as_u64().unwrap() as usize;
    assert_eq!(&fs::read_to_string(&src).unwrap()[range], "1 / 0");
    assert_eq!(saved[2]["status"], "complete");

    let before = fs::read(&path).unwrap();
    let failed = run("run", &src, Some(&path), &flags);
    assert_eq!(failed.status, normal.status);
    assert_eq!(failed.stdout, normal.stdout);
    assert!(failed.stderr.starts_with(&normal.stderr));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("trace-v1: could not save"));
    assert_eq!(fs::read(path).unwrap(), before);
    let bounded = dir.join("depth");
    let flags = [
        "--call-depth-limit",
        "1",
        "--diagnostic-format",
        "runtime-v1",
    ];
    let src = Path::new("examples/recursion/factorial.ceru");
    let normal = run("run", src, None, &flags);
    assert!(String::from_utf8_lossy(&normal.stderr).contains("call-v1"));
    same_run(&run("run", src, Some(&bounded), &flags), &normal);
}

#[test]
fn files_and_program_arguments_keep_their_meaning() {
    let temp = test_dir::directory("output-cli-trace-resources");
    let dir = temp.path();
    for route in ["run-ir", "run-vm"] {
        let root = dir.join(route);
        fs::create_dir(&root).unwrap();
        let path = root.join("sample.txt");
        let out = run(
            route,
            Path::new("examples/files/roundtrip.ceru"),
            Some(&path),
            &["--file-root", root.to_str().unwrap()],
        );
        assert!(out.status.success());
        assert!(out.stdout.starts_with(b"true\n"));
        assert!(String::from_utf8_lossy(&out.stderr).contains("trace-v1: could not save"));
        assert_eq!(fs::read(path).unwrap(), "日本語\0\r\né\n".as_bytes());
    }
    let src = Path::new("examples/arguments/list.ceru");
    let args = [
        "--",
        "--trace",
        "private-example-argument",
        "--trace-event-limit",
    ];
    let normal = run("run", src, None, &args);
    let path = dir.join("args");
    same_run(&run("run", src, Some(&path), &args), &normal);
    assert!(String::from_utf8_lossy(&normal.stdout).contains("private-example-argument"));
    assert!(
        !fs::read_to_string(path)
            .unwrap()
            .contains("private-example-argument")
    );
}

#[test]
fn generated_routes_keep_arguments_trace_limits_and_file_creation_order() {
    for route in [
        Route::C,
        Route::Llvm,
        Route::Qbe,
        Route::Native,
        Route::NativeSsa,
    ] {
        check_generated_files(route);
    }
}
fn check_generated_files(route: Route) {
    let temp = test_dir::directory(&format!("output-cli-trace-{route:?}-arguments-files"));
    let dir = temp.path();
    let src = Path::new("examples/arguments/list.ceru");
    let Some(exe) = route.compile(&dir.join("arguments"), src, &[]) else {
        return;
    };
    let data = [
        "--cerune-runtime-v1",
        "--trace",
        "--trace-db",
        "private-example-argument",
    ];
    let hir_trace = dir.join("hir");
    let reference = run("run", src, Some(&hir_trace), &[&["--"][..], &data].concat());
    let expected = fs::read(hir_trace).unwrap();
    for (name, limit, want_full) in [
        ("exact", expected.len(), true),
        ("one-short", expected.len() - 1, false),
    ] {
        let path = dir.join(name);
        let flags = [
            "--cerune-runtime-v1",
            "--trace-byte-limit",
            &limit.to_string(),
            "--trace",
            path.to_str().unwrap(),
            "--",
        ];
        let actual = super::generated::run(&exe, &[&flags[..], &data].concat());
        same_run(&actual, &reference);
        let trace = fs::read(&path).unwrap();
        if want_full {
            assert_eq!(trace, expected);
        } else {
            assert!(trace.len() <= limit);
            assert_eq!(rows(&path).last().unwrap()["status"], "byte-limit");
        }
        assert!(
            !String::from_utf8(trace)
                .unwrap()
                .contains("private-example-argument")
        );
    }
    for bad in [
        vec!["--trace-db", "--"],
        vec!["--trace", "never", "--trace-db", "--trace-db", "--"],
        vec!["--trace-event-limit", "1", "--"],
        vec!["--trace", "never", "--trace-byte-limit", "64", "--"],
        vec!["--trace", "never", "--trace", "other", "--"],
        vec!["--trace", "never"],
    ] {
        let actual = super::generated::run(&exe, &[&["--cerune-runtime-v1"][..], &bad].concat());
        assert!(!actual.status.success());
        assert!(actual.stdout.is_empty());
        assert!(String::from_utf8_lossy(&actual.stderr).contains("trace-v1: invalid"));
    }
    let root = dir.join("files");
    let exe = route
        .compile(&root, Path::new("examples/files/roundtrip.ceru"), &[])
        .unwrap();
    let path = root.join("sample.txt");
    let actual = super::generated::run(
        &exe,
        &[
            "--cerune-runtime-v1",
            "--file-root",
            root.to_str().unwrap(),
            "--trace",
            path.to_str().unwrap(),
            "--",
        ],
    );
    assert!(actual.status.success());
    assert!(actual.stdout.starts_with(b"true\n"));
    assert!(String::from_utf8_lossy(&actual.stderr).contains("trace-v1: could not save"));
    assert_eq!(fs::read(path).unwrap(), "日本語\0\r\né\n".as_bytes());
    check_existing_file(&root, |args| {
        super::generated::run(&exe, &[&["--cerune-runtime-v1"][..], args].concat())
    });
}

// A second write must leave the file from the first run intact. A complete
// trace ends with the failed operation, even inside the imported fs function.
fn check_existing_file(root: &Path, invoke: impl Fn(&[&str]) -> Output) {
    let dest = root.join("refused.trace");
    let input = root.join("sample.txt");
    let original = fs::read(&input).unwrap();
    let flags = ["--file-root", root.to_str().unwrap()];
    let plain = invoke(&[&flags[..], &["--"]].concat());
    let recorded = invoke(&[&flags[..], &["--trace", dest.to_str().unwrap(), "--"]].concat());
    same_run(&recorded, &plain);
    assert!(!recorded.status.success());
    assert!(recorded.stdout.is_empty());
    assert_eq!(fs::read(input).unwrap(), original);
    let data = fs::read_to_string(dest).unwrap();
    assert!(!data.contains("sample.txt") && !data.contains("日本語"));
    let history = cerune_lang::runtime::trace::file::History::read(data.as_bytes()).unwrap();
    let stop = history.records().last().unwrap();
    assert_eq!(stop.stop_operation(), Some("write-new"));
    assert_eq!(stop.stop_code(), Some("already-exists"));
    assert_eq!(history.calls_at(stop.sequence()).count(), 1);
}

#[test]
fn wat_trace_keeps_program_arguments_and_saves_after_file_operations() {
    let Some(host) = std::env::var_os("CERUNE_TEST_WAT_HOST") else {
        return;
    };
    let temp = test_dir::directory("output-cli-wat-trace-host");
    let dir = temp.path();
    let module = dir.join("example.wat");
    let invoke = |args: &[&str]| {
        Command::new(&host)
            .arg(&module)
            .args(args)
            .output()
            .unwrap()
    };
    let source = Path::new("examples/arguments/list.ceru");
    let expected = dir.join("hir");
    let reference = run(
        "run",
        source,
        Some(&expected),
        &["--", "--trace", "private-日本語"],
    );
    let bytes = fs::read(expected).unwrap();
    let trace = dir.join("trace.jsonl");
    let dest = trace.to_str().unwrap();
    emit_wat(source, &module, false, &[]);
    let plain = invoke(&["--", "--trace", "private-日本語"]);
    same_run(&plain, &reference);
    let unsupported = invoke(&["--trace", dest, "--"]);
    assert!(!unsupported.status.success() && unsupported.stdout.is_empty() && !trace.exists());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("--with-trace"));
    emit_wat(source, &module, true, &[]);
    let input = fs::read_to_string(&module).unwrap();
    fs::write(
        &module,
        input.replace("(@custom \"cerune.trace.v1\"", "(@custom \"removed\""),
    )
    .unwrap();
    let stripped = invoke(&["--trace", dest, "--"]);
    assert!(!stripped.status.success() && stripped.stdout.is_empty() && !trace.exists());
    assert!(String::from_utf8_lossy(&stripped.stderr).contains("site table"));
    fs::write(&module, input).unwrap();
    for n in [bytes.len(), bytes.len() - 1] {
        let actual = invoke(&[
            "--trace-byte-limit",
            &n.to_string(),
            "--trace",
            dest,
            "--",
            "--trace",
            "private-日本語",
        ]);
        same_run(&actual, &plain);
        if n == bytes.len() {
            assert_eq!(fs::read(&trace).unwrap(), bytes);
        } else {
            assert_eq!(rows(&trace).last().unwrap()["status"], "byte-limit");
        }
        assert!(
            !fs::read_to_string(&trace)
                .unwrap()
                .contains("private-日本語")
        );
        fs::remove_file(&trace).unwrap();
    }
    emit_wat(
        Path::new("examples/files/roundtrip.ceru"),
        &module,
        true,
        &[],
    );
    let file = dir.join("sample.txt");
    let actual = invoke(&[
        "--trace",
        file.to_str().unwrap(),
        "--file-root",
        dir.to_str().unwrap(),
        "--",
    ]);
    assert!(actual.status.success());
    assert!(actual.stdout.starts_with(b"true\n"));
    assert!(String::from_utf8_lossy(&actual.stderr).contains("trace-v1: could not save"));
    assert_eq!(fs::read(file).unwrap(), "日本語\0\r\né\n".as_bytes());
    check_existing_file(dir, invoke);
}

#[test]
fn wat_binary_preserves_sites_and_requires_an_observer_import() {
    let (Some(host), Some(wabt)) = (
        std::env::var_os("CERUNE_TEST_WAT_HOST"),
        std::env::var_os("CERUNE_TEST_WAT2WASM_JS"),
    ) else {
        return;
    };
    let node = std::env::var_os("CERUNE_TEST_NODE").unwrap_or_else(|| "node".into());
    let temp = test_dir::directory("output-cli-wat-trace-binary");
    let dir = temp.path();
    let source = Path::new("examples/recursion/factorial.ceru");
    let wat = dir.join("example.wat");
    let wasm = dir.join("example.wasm");
    emit_wat(source, &wat, true, &[]);
    let compile = Command::new(&node)
        .arg(wabt)
        .arg("--enable-annotations")
        .arg(&wat)
        .arg("-o")
        .arg(&wasm)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let before = dir.join("reference");
    let after = dir.join("binary");
    let hir = run("run", source, Some(&before), &[]);
    let actual = Command::new(host)
        .arg(&wasm)
        .arg("--trace")
        .arg(&after)
        .arg("--")
        .output()
        .unwrap();
    same_run(&actual, &hir);
    assert_eq!(fs::read(before).unwrap(), fs::read(after).unwrap());
    let js = r#"
const assert = require('node:assert/strict');
const m = new WebAssembly.Module(require('node:fs').readFileSync(process.argv[1]));
assert.deepEqual(WebAssembly.Module.exports(m).map(e => e.name), ['main']);
assert.equal(WebAssembly.Module.customSections(m, 'cerune.trace.v1').length, 1);
const cerune = {};
for (const i of WebAssembly.Module.imports(m)) {
    if (i.name !== 'trace_event_v1') cerune[i.name] = () => 0;
}
assert.throws(() => new WebAssembly.Instance(m, {cerune}), /trace_event_v1/);
"#;
    let compatibility = Command::new(node)
        .arg("-e")
        .arg(js)
        .arg(wasm)
        .output()
        .unwrap();
    assert!(
        compatibility.status.success(),
        "{}",
        String::from_utf8_lossy(&compatibility.stderr)
    );
}

#[test]
fn malformed_trace_options_do_not_run_the_program() {
    let temp = test_dir::directory("output-cli-trace-options");
    let dir = temp.path();
    let path = dir.join("output");
    let path_arg = path.to_str().unwrap();
    let src = Path::new("examples/recursion/factorial.ceru");
    for (route, flags) in [
        ("run", vec!["--trace"]),
        ("run", vec!["--trace", path_arg, "--trace", path_arg]),
        (
            "run",
            vec!["--trace", path_arg, "--trace-event-limit", "-1"],
        ),
        ("run", vec!["--trace", path_arg, "--trace-byte-limit", "64"]),
        ("run", vec!["--trace-byte-limit", "128"]),
        (
            "run",
            vec![
                "--trace",
                path_arg,
                "--trace-event-limit",
                "2",
                "--trace-event-limit",
                "1",
            ],
        ),
        ("run", vec!["--trace", "--call-depth-limit", "1", path_arg]),
        (
            "run-vm",
            vec!["--trace", path_arg, "--trace-byte-limit", "0"],
        ),
        ("run-mir", vec!["--ssa", "--trace-event-limit", "1"]),
    ] {
        let out = run(route, src, None, &flags);
        assert!(!out.status.success(), "{route} {flags:?}");
        assert!(out.stdout.is_empty());
        assert!(!path.exists());
    }
}

#[test]
fn piped_utf8_input_is_consumed_once_and_stays_out_of_the_trace() {
    use std::{io::Write, process::Stdio};
    let temp = test_dir::directory("output-cli-trace-stdin");
    let dir = temp.path();
    let path = dir.join("lines");
    let invoke = |trace: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
        cmd.args(["run", "examples/stdin/lines.ceru"]);
        if trace {
            cmd.arg("--trace").arg(&path);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all("private-input-日本語\n".as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let normal = invoke(false);
    assert!(normal.status.success());
    assert!(String::from_utf8_lossy(&normal.stdout).contains("private-input-日本語"));
    same_run(&invoke(true), &normal);
    assert!(!fs::read_to_string(&path).unwrap().contains("private-input"));
    assert_eq!(rows(&path).last().unwrap()["status"], "complete");
}

#[test]
fn generated_clocks_match_hir_at_the_call_site() {
    let temp = test_dir::directory("output-cli-trace-clock");
    let dir = temp.path();
    let src = dir.join("main.ceru");
    fs::write(
        dir.join("ticks.ceru"),
        r#"import "std:time" as t;
pub fn tick() -> u64 { return t::monotonic_ns(); }
"#,
    )
    .unwrap();
    fs::write(
        &src,
        r#"import "./ticks.ceru" as ticks;
import "std:time" as t;
import "std:env" as env;
if env::arg_count() != 2 { print(99); }
print(ticks::tick());
if false && t::monotonic_ns() == 0u64 { print(99); }
print(t::monotonic_ns());
print(ticks::tick());
"#,
    )
    .unwrap();
    if let Some(host) = std::env::var_os("CERUNE_TEST_WAT_HOST") {
        let plain = dir.join("plain.wat");
        let traced = dir.join("traced.wat");
        emit_wat(&src, &plain, false, &[]);
        emit_wat(&src, &traced, true, &[]);
        check_clock(&src, &dir.join("wat"), |record, args| {
            Command::new(&host)
                .arg(if record { &traced } else { &plain })
                .args(args)
                .args(["--", "--clock-samples-ns", "9"])
                .output()
                .unwrap()
        });
    }
    for route in [
        Route::C,
        Route::Llvm,
        Route::Qbe,
        Route::Native,
        Route::NativeSsa,
    ] {
        let dir = dir.join(format!("{route:?}"));
        let Some(plain) = route.compile_clock(&dir.join("plain"), &src, false) else {
            continue;
        };
        let traced = route
            .compile_clock(&dir.join("traced"), &src, true)
            .unwrap();
        check_clock(&src, &dir, |record, args| {
            let opts = [
                &["--cerune-runtime-v1"][..],
                args,
                &["--", "--clock-samples-ns", "9"],
            ]
            .concat();
            super::generated::run(if record { &traced } else { &plain }, &opts)
        });
    }
}
fn check_clock(src: &Path, dir: &Path, invoke: impl Fn(bool, &[&str]) -> Output) {
    fs::create_dir_all(dir).unwrap();
    for (i, (samples, limit, success)) in [
        ("0,0,18446744073709551615", "128", true),
        ("0,7", "128", false),
        ("0,1,2", "1", true),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = dir.join(format!("hir-{i}"));
        let saved = dir.join(format!("actual-{i}"));
        let args = ["--clock-samples-ns", samples];
        let hir = run(
            "run",
            src,
            Some(&expected),
            &[
                args.as_slice(),
                &[
                    "--trace-event-limit",
                    limit,
                    "--diagnostic-format",
                    "runtime-v1",
                    "--",
                    "--clock-samples-ns",
                    "9",
                ],
            ]
            .concat(),
        );
        assert_eq!(hir.status.success(), success, "{hir:?}");
        let actual = invoke(
            true,
            &[
                args.as_slice(),
                &[
                    "--trace",
                    saved.to_str().unwrap(),
                    "--trace-event-limit",
                    limit,
                ],
            ]
            .concat(),
        );
        assert_eq!(actual.status.success(), success, "{actual:?}");
        assert_eq!(hir.stdout, actual.stdout);
        let message = |o: &Output| {
            String::from_utf8_lossy(&o.stderr)
                .replace("\r\n", "\n")
                .trim_start_matches("cerune: ")
                .to_owned()
        };
        assert_eq!(message(&actual), message(&hir));
        assert_eq!(rows(&saved), rows(&expected));
        assert_eq!(fs::read(saved).unwrap(), fs::read(expected).unwrap());
        same_run(&actual, &invoke(false, &args));
        same_run(&actual, &invoke(true, &args));
    }
    let max = "0,".repeat(9_999) + "0";
    let over = format!("{max},0");
    let full = invoke(false, &["--clock-samples-ns", &max]);
    assert!(full.status.success(), "{full:?}");
    assert_eq!(full.stdout, b"0\n0\n0\n");
    for bad in [
        &["--clock-samples-ns", over.as_str()][..],
        &["--clock-samples-ns", "0,9,2"],
        &["--clock-samples-ns", "1"],
        &["--clock-samples-ns", "0,"],
        &["--clock-samples-ns", "0,18446744073709551616"],
        &["--clock-samples-ns", "0,-1"],
        &["--clock-samples-ns", "0", "--clock-samples-ns", "0"],
    ] {
        let out = invoke(false, bad);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    let live = invoke(false, &[]);
    assert!(live.status.success(), "{live:?}");
    let values: Vec<u64> = String::from_utf8(live.stdout)
        .unwrap()
        .lines()
        .map(|line| line.parse().unwrap())
        .collect();
    assert_eq!(values.len(), 3);
    assert_eq!(values[0], 0);
    assert!(values.is_sorted());
}
