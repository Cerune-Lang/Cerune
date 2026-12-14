use super::{Workspace, fs};
use serde_json::Value;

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

#[test]
fn replay_preserves_order_origins_and_prior_output() {
    let w = Workspace::new();
    let entry = w.put("time.ceru", SOURCE);
    let calls: Vec<_> = SOURCE
        .match_indices("time::monotonic_ns()")
        .map(|(i, s)| (i, i + s.len()))
        .collect();
    let mut reference = None;
    let mut expected_failure = None;
    for (index, &(route, flags)) in ROUTES.iter().enumerate() {
        let mut args = flags.to_vec();
        args.extend(["--clock-samples-ns", "0,0,18446744073709551615"]);
        let plain = w.cli(route, &entry, &args);
        assert!(plain.status.success(), "{route}: {plain:?}");
        assert_eq!(plain.stdout, b"0\n0\n18446744073709551615\n");
        for limit in ["1", "1000"] {
            let name = format!("trace-{index}-{limit}.jsonl");
            let traced = w.cli(
                route,
                &entry,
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
            &entry,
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
    let entry = w.put(
        "elapsed.ceru",
        include_str!("../../examples/time/elapsed.ceru"),
    );
    for &(route, flags) in ROUTES {
        let out = w.cli(route, &entry, flags);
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

#[test]
fn invalid_samples_fail_before_execution() {
    let w = Workspace::new();
    let entry = w.put("bad.ceru", SOURCE);
    let long = "0,".repeat(10000) + "0";
    for invalid in [
        "1",
        "0,2,1",
        "0,,1",
        "0,-1",
        "0,18446744073709551616",
        &long,
    ] {
        let out = w.cli("run", &entry, &["--clock-samples-ns", invalid]);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    let out = w.cli(
        "run",
        &entry,
        &["--clock-samples-ns", "0", "--clock-samples-ns", "0"],
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("duplicate --clock-samples-ns"));
    let out = w.cli(
        "run",
        &entry,
        &[
            "--clock-samples-ns",
            "0,4,9",
            "--",
            "--clock-samples-ns",
            "1",
        ],
    );
    assert_eq!(out.stdout, b"0\n4\n9\n");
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
