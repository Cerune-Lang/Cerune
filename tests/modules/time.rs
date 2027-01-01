use super::{Workspace, fs};
use serde_json::Value;
use std::path::Path;

const ROUTES: &[(&str, &[&str])] = &[
    ("run", &[]),
    ("run-ir", &[]),
    ("run-mir", &[]),
    ("run-mir", &["--ssa"]),
    ("run-mir", &["--ssa", "--pass", "ssa-const-fold-v1"]),
    ("run-mir", &["--ssa", "--pass", "ssa-copy-elim-v1"]),
    ("run-mir", &["--ssa", "--pass", "ssa-sccp-v1"]),
    ("run-mir", &["--ssa", "--pass", "ssa-licm-v1"]),
    ("run-vm", &[]),
];

const SOURCE: &str = r#"import "std:time" as time;
print(time::monotonic_ns());
if false && time::monotonic_ns() == 9u64 { print(99); }
print(time::monotonic_ns());
print(time::monotonic_ns());
"#;

// Run the same clock assertions against source and both saved programs.
// Only the execution commands receive the readings.
fn clock_runs(
    w: &Workspace,
    source: &str,
) -> impl Iterator<Item = (&'static str, &'static Path, &'static [&'static str])> {
    w.put("time.ceru", source);
    for route in ["ir", "vm"] {
        let built = w.cli(
            "build",
            Path::new(route),
            &["time.ceru", "--include-sources", "-o", route],
        );
        assert!(built.status.success(), "{route}: {built:?}");
    }
    let images: [(_, _, &[&str]); 2] = [
        ("run-image", Path::new("ir"), &["ir"]),
        ("run-image", Path::new("vm"), &["vm"]),
    ];
    ROUTES
        .iter()
        .map(|&(command, flags)| (command, Path::new("time.ceru"), flags))
        .chain(images)
}

#[test]
fn replay_preserves_order_origins_and_prior_output() {
    let w = Workspace::new();
    let calls: Vec<_> = SOURCE
        .match_indices("time::monotonic_ns()")
        .map(|(i, s)| (i, i + s.len()))
        .collect();
    let mut reference = None;
    let mut expected_failure = None;
    for (index, (route, entry, flags)) in clock_runs(&w, SOURCE).enumerate() {
        let mut args = flags.to_vec();
        args.extend(["--clock-samples-ns", "0,0,18446744073709551615"]);
        let plain = w.cli(route, entry, &args);
        assert!(plain.status.success(), "{route}: {plain:?}");
        assert_eq!(plain.stdout, b"0\n0\n18446744073709551615\n");
        for limit in ["1", "1000"] {
            let name = format!("trace-{index}-{limit}.jsonl");
            let traced = w.cli(
                route,
                entry,
                &[&args[..], &["--trace", &name, "--trace-event-limit", limit]].concat(),
            );
            assert!(traced.status.success(), "{route}: {traced:?}");
            assert_eq!(traced.stdout, plain.stdout);
            if limit == "1" {
                continue;
            }
            let events: Vec<_> = fs::read_to_string(w.0.join(name))
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|v| v["event"] == "clock")
                .map(|v| {
                    (
                        v["ns"].as_u64().unwrap(),
                        v["node"].as_u64().unwrap(),
                        v["file"].as_u64().unwrap(),
                        (
                            v["start"].as_u64().unwrap() as usize,
                            v["end"].as_u64().unwrap() as usize,
                        ),
                    )
                })
                .collect();
            assert_eq!(events.len(), 3);
            for (event, (ns, span)) in
                events
                    .iter()
                    .zip([(0, calls[0]), (0, calls[2]), (u64::MAX, calls[3])])
            {
                assert_eq!((event.0, event.2, event.3), (ns, 1, span));
            }
            assert_eq!(reference.get_or_insert_with(|| events.clone()), &events);
        }
        let failure = w.cli(
            route,
            entry,
            &[
                flags,
                &[
                    "--clock-samples-ns",
                    "0,7",
                    "--diagnostic-format",
                    "runtime-v1",
                ],
            ]
            .concat(),
        );
        assert!(!failure.status.success());
        assert_eq!(failure.stdout, b"0\n7\n");
        let err = String::from_utf8(failure.stderr).unwrap();
        let (start, end) = calls[3];
        let node = reference.as_ref().unwrap()[2].1;
        assert!(
            err.contains(&format!(
                "code=clock-samples-exhausted node={node} file=1 bytes={start}..{end}"
            )),
            "{route}: {err}"
        );
        assert_eq!(expected_failure.get_or_insert_with(|| err.clone()), &err);
    }
}

#[test]
fn live_clock_and_replayed_measurements() {
    let w = Workspace::new();
    for (route, entry, flags) in clock_runs(&w, include_str!("../../examples/time/elapsed.ceru")) {
        let out = w.cli(route, entry, flags);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"4950\ntrue\n");
    }
    let batch = w.put(
        "batch.ceru",
        include_str!("../../experiments/timing/measure.ceru"),
    );
    let out=w.cli("run-vm",&batch,&["--clock-samples-ns","0,10000,10000,30000,30000,60000,60000,100000,100000,150000,150000,210000,210000,280000,280000,360000,360000,450000,450000,550000"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout,b"batch ns\n[10000, 20000, 30000, 40000, 50000, 60000, 70000, 80000, 90000, 100000]\nns per iteration (min, mean, max)\n1\n5.5\n10\n");
}

fn check_timing_project(target: &str, cases: &[&str]) {
    // The project checker validates every registered entry before selecting a target.
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/experiments/timing");
    let result = Workspace::new().cli(
        "project",
        Path::new("test"),
        &[
            "--manifest",
            &format!("{root}/Cerune.toml"),
            "--tests",
            &format!("{root}/Cerune.test.toml"),
            "--allow-read",
            root,
            "--target",
            target,
            "--json",
        ],
    );
    assert!(result.status.success(), "{result:?}");
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    let routes = ["hir", "mir", "ssa", "vm"];
    assert_eq!(report["selected_runs"], cases.len() * routes.len());
    for &case in cases {
        let runs = report["tests"][case]["runs"].as_array().unwrap();
        for route in routes {
            assert!(
                runs.iter().any(|run| run["route"] == route),
                "{case} {route}"
            );
        }
    }
}

#[test]
fn try_fold_rows_benchmark_replays_both_orders_in_the_timing_project() {
    check_timing_project("layer-checks", &["layer-loop", "layer-fold", "layer-order"]);
}

#[test]
fn call_counts_replays_all_six_orders_and_checks_clock_and_array_limits() {
    check_timing_project(
        "call-counts",
        &["call-order", "call-missing-clock", "call-short-heap"],
    );
}

#[test]
fn call_counts_traces_four_rows_per_method_in_all_six_orders() {
    use cerune_lang::runtime::trace::file::{History, Status};

    let methods = ["_direct", "_callback", "_try_fold_rows"];
    let orders = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [0, 2, 1],
        [1, 0, 2],
        [2, 1, 0],
    ];
    let expected: Vec<_> = orders.into_iter().flatten().map(|i| (i, 4)).collect();
    // Equal readings keep this check independent of the displayed durations.
    let ticks = vec!["0"; 2 * expected.len()].join(",");
    let source = include_str!("../../experiments/timing/call_counts.ceru");
    for &(cmd, flags) in ROUTES {
        let w = Workspace::new();
        let entry = w.put("calls.ceru", source);
        let mut args = flags.to_vec();
        args.extend(["--clock-samples-ns", &ticks]);
        args.extend(["--trace", "calls.jsonl", "--", "check"]);
        let out = w.cli(cmd, &entry, &args);
        assert!(out.status.success(), "{cmd} {flags:?}: {out:?}");
        let trace = History::read(fs::File::open(w.0.join("calls.jsonl")).unwrap()).unwrap();
        assert_eq!(trace.status(), Status::Complete);

        let mut visits = Vec::new();
        for record in trace.records() {
            let Some(name) = record.called_function() else {
                continue;
            };
            if let Some(i) = methods.iter().position(|suffix| name.ends_with(*suffix)) {
                visits.push((i, 0));
            } else if name.ends_with("_connect") {
                let (method, count) = visits.last_mut().unwrap();
                let parent = trace.calls_at(record.sequence()).nth(1).unwrap();
                let caller = parent.called_function().unwrap();
                assert!(caller.ends_with(methods[*method]), "{caller}");
                *count += 1;
            }
        }
        assert_eq!(visits, expected, "{cmd} {flags:?}");
    }
}

#[test]
fn packet_sizes_replay_both_orders_and_stop_at_the_last_read() {
    let source = include_str!("../../experiments/timing/packet_sizes.ceru");
    let header = "bytes per batch [table, compute]\n[1280, 1280]\nns per batch [table, compute]\n";
    // The first interval alternates between 1 and 2 ns. Output stays in table, compute order.
    let ticks = "0,1,3,3,5,6,6,7,9,9,11,12,12,13,15,15,17,18,18,19,21,21,23,24,24,25,27,27,29,30";
    let equal = ["0"; 30].join(",");
    let short = ticks.rsplit_once(',').unwrap().0;
    let call = "time::monotonic_ns()";
    let start = source.rfind(call).unwrap();
    let location = format!("file=1 bytes={start}..{}", start + call.len());

    let w = Workspace::new();
    for (cmd, entry, flags) in clock_runs(&w, source)
        .filter(|(cmd, _, flags)| *cmd != "run-ir" && !flags.contains(&"--pass"))
    {
        let run = |clock: &str| {
            let mut args = flags.to_vec();
            args.extend(["--clock-samples-ns", clock]);
            args.extend(["--diagnostic-format", "runtime-v1"]);
            w.cli(cmd, entry, &args)
        };
        for (clock, pair) in [(ticks, "[1, 2]\n"), (equal.as_str(), "[0, 0]\n")] {
            let out = run(clock);
            assert!(out.status.success(), "{cmd} {flags:?}: {out:?}");
            let expected = format!("{header}{}", pair.repeat(10));
            assert_eq!(out.stdout, expected.as_bytes(), "{cmd} {flags:?}");
        }
        let out = run(short);
        assert!(!out.status.success(), "{cmd} {flags:?}: {out:?}");
        let prior = format!("{header}{}", "[1, 2]\n".repeat(9));
        assert_eq!(out.stdout, prior.as_bytes(), "{cmd} {flags:?}");
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            err.contains("code=clock-samples-exhausted ") && err.contains(&location),
            "{cmd} {flags:?}: {err}"
        );
    }
}

#[test]
fn invalid_samples_fail_before_execution() {
    let w = Workspace::new();
    let long = "0,".repeat(10000) + "0";
    for (command, entry, flags) in
        clock_runs(&w, SOURCE).filter(|(cmd, _, _)| matches!(*cmd, "run" | "run-image"))
    {
        let reject = |args: &[&str]| {
            let args = [flags, &["--trace", "invalid"], args].concat();
            let out = w.cli(command, entry, &args);
            assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
            assert!(!w.0.join("invalid").exists());
            String::from_utf8(out.stderr).unwrap()
        };
        for invalid in [
            "1",
            "0,2,1",
            "0,,1",
            "0,-1",
            "0,18446744073709551616",
            &long,
        ] {
            reject(&["--clock-samples-ns", invalid]);
        }
        reject(&["--clock-samples-ns"]);
        let error = reject(&["--clock-samples-ns", "0", "--clock-samples-ns", "0"]);
        assert!(error.contains("duplicate --clock-samples-ns"), "{error}");
        let args = [
            "--clock-samples-ns",
            "0,4,9",
            "--",
            "--clock-samples-ns",
            "1",
        ];
        let out = w.cli(command, entry, &[flags, &args].concat());
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"0\n4\n9\n");
    }
}

#[test]
fn inspection_retains_clock_operations_and_links_the_program_clock() {
    let w = Workspace::new();
    let entry = w.put("time.ceru", SOURCE);
    for (cmd, args) in [
        ("emit-ir", &[][..]),
        ("emit-mir", &[]),
        ("emit-mir", &["--ssa"]),
        ("emit-bytecode", &[]),
    ] {
        let out = w.cli(cmd, &entry, args);
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("time.monotonic_ns"), "{cmd}: {text}");
    }
    let wat = w.cli("emit-wat", &entry, &[]);
    assert!(wat.status.success(), "{wat:?}");
    assert!(String::from_utf8_lossy(&wat.stdout).contains("clock_monotonic_ns_v1"));
    let c = w.cli("emit-c", &entry, &[]);
    assert!(c.status.success(), "{c:?}");
    assert!(String::from_utf8_lossy(&c.stdout).contains("cerune_clock_v1_read"));
    for cmd in ["emit-llvm", "emit-qbe"] {
        let generated = w.cli(cmd, &entry, &["--target", "x86_64-pc-windows-msvc"]);
        assert!(generated.status.success(), "{generated:?}");
        assert!(String::from_utf8_lossy(&generated.stdout).contains("cerune_clock_v1_read"));
        let missing = w.cli(cmd, &entry, &[]);
        assert!(!missing.status.success());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("--target"));
    }
    let asm = w.cli("emit-asm", &entry, &["--target", "x86_64-pc-windows-msvc"]);
    assert!(asm.status.success(), "{asm:?}");
    assert!(String::from_utf8_lossy(&asm.stdout).contains("cerune_clock_v1_read"));
}
