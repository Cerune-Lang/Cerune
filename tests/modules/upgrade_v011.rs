//! The v0.11.0 counter at c990908c covers a normal run, program arguments,
//! module resolution and a stop after output. The fixture preserves the
//! original content hashes and overflow location after template edits.
use super::{Workspace, process};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::Duration,
};

const CANDIDATE: &str = env!("CARGO_BIN_EXE_cerune");

fn counter(crlf: bool) -> Workspace {
    let w = Workspace::new();
    let mut digest = Sha256::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project-v0.11.0");
    for path in [
        "Cerune.toml",
        "Cerune.test.toml",
        "src/main.ceru",
        "src/counter.ceru",
        "tests/count.ceru",
        "tests/overflow.ceru",
    ] {
        let text = fs::read_to_string(root.join(path))
            .unwrap()
            .replace("\r\n", "\n");
        digest.update(path);
        digest.update([0]);
        digest.update(&text);
        digest.update([0]);
        let text = if crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        };
        w.put(path, &text);
    }
    assert_eq!(
        digest
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        "e9b9fc19c153a502a884ae8a8b890c1f4952215e4ccbab4311c21e2925754527",
        "keep the counter inputs from v0.11.0"
    );
    w
}

fn run(w: &Workspace, bin: &Path, args: &[&str]) -> Output {
    process::bounded_output(
        Command::new(bin).args(args).current_dir(&w.0),
        &w.0,
        "v011-project",
        Duration::from_secs(30),
    )
    .unwrap()
}

// Only next-negative imports std:num. Updating the bundled parser changes
// this one approval even with the original six project files. Check each
// edition's source digest before comparing the rest of the test report.
fn verify_count_input(w: &Workspace, bin: &Path, crlf: bool, report: &mut Value) {
    let (old, current) = if crlf {
        (
            "58500b1f4280357df5c8cc0cb36af6762ba386e18b8c15742846743975cab78c",
            "27765a63c53c54bc56da40f2df9bf0592942a3a54afd83b65e76bc8120c31a4c",
        )
    } else {
        (
            "cd6ca2c8db512a786ec77d5d5d78578acf79f65d89dcdc9984f1e9878822b673",
            "ca9dd54117632c926e8416b44396e6dfa90f2b48b0a7bb5fda291ea8acda3c04",
        )
    };
    let candidate = bin == Path::new(CANDIDATE);
    let tested = report
        .pointer_mut("/tests/next-negative/runs/0/result/source_sha256")
        .expect("next-negative records the source digest");
    assert_eq!(tested.take(), if candidate { current } else { old });
    if candidate {
        let start = |pin| {
            run(
                w,
                bin,
                &[
                    "project",
                    "run",
                    "count",
                    "--manifest",
                    "Cerune.toml",
                    "--allow-read",
                    ".",
                    "--route",
                    "vm",
                    "--source-sha256",
                    pin,
                    "--",
                    "-2",
                ],
            )
        };
        let stale = start(old);
        assert!(
            !stale.status.success() && stale.stdout.is_empty(),
            "{stale:?}"
        );
        let message = String::from_utf8(stale.stderr).unwrap();
        assert!(
            message.contains("project source SHA-256 mismatch")
                && message.contains(old)
                && message.contains(current),
            "{message}"
        );
        let approved = start(current);
        assert!(
            approved.status.success() && approved.stderr.is_empty(),
            "{approved:?}"
        );
        assert_eq!(approved.stdout, b"-1\n");
    }
}

fn check(bin: &Path, crlf: bool) -> Value {
    let w = counter(crlf);
    let suite = run(
        &w,
        bin,
        &[
            "project",
            "test",
            "--manifest",
            "Cerune.toml",
            "--tests",
            "Cerune.test.toml",
            "--allow-read",
            ".",
            "--json",
        ],
    );
    assert!(suite.status.success(), "{suite:?}");
    let mut result: Value = serde_json::from_slice(&suite.stdout).unwrap();
    assert_eq!(result["schema"], "cerune-project-test-result-v2");
    assert_eq!(
        result["plan_sha256"],
        "b8fa38c1f190ccbd3c0cdf19661687a094ee46c351a1e5ec32d8b23c23d9533e"
    );
    for (name, routes) in [
        ("count-unit", &["hir"][..]),
        ("next-negative", &["vm"]),
        ("next-overflow", &["hir", "mir", "ssa", "vm"]),
    ] {
        let case = &result["tests"][name];
        assert_eq!(case["passed"], true);
        let runs = case["runs"].as_array().unwrap();
        assert_eq!(runs.len(), routes.len());
        for (run, route) in runs.iter().zip(routes) {
            assert_eq!(run["route"], *route);
            assert_eq!(run["result"]["status"], "PASS");
        }
    }

    // Inserting CRs moves both callers. The failing expression is still on
    // line one of counter.ceru and retains its original byte range.
    let (a, b, c, d) = if crlf {
        (44, 138, 99, 133)
    } else {
        (42, 133, 95, 129)
    };
    let expected = vec![
        json!({"schema":"trace-v1","seq":1,"event":"call","function":"main","node":null,"file":1,"start":a,"end":b}),
        json!({"schema":"trace-v1","seq":2,"event":"call","function":"module_2_next","node":3,"file":1,"start":c,"end":d}),
        json!({"schema":"trace-v1","seq":3,"event":"stop","code":"integer-overflow","node":6,"file":2,"start":40,"end":49}),
        json!({"schema":"trace-v1","event":"end","status":"complete"}),
    ];
    for (i, route) in [
        &["run"][..],
        &["run-ir"],
        &["run-mir"],
        &["run-mir", "--ssa"],
        &["run-mir", "--ssa", "--pass", "ssa-const-fold-v1"],
        &["run-vm"],
    ]
    .iter()
    .enumerate()
    {
        let file = format!("route-{i}.jsonl");
        let mut args = vec![route[0], "tests/overflow.ceru"];
        args.extend_from_slice(&route[1..]);
        args.extend(["--diagnostic-format", "runtime-v1"]);
        for trace in [false, true] {
            if trace {
                args.extend(["--trace", &file]);
            }
            let out = run(&w, bin, &args);
            assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
            assert_eq!(out.stdout, b"counting\n");
            assert_eq!(
                out.stderr,
                b"cerune: runtime-v1 code=integer-overflow node=6 file=2 bytes=40..49\n"
            );
            assert_eq!(w.0.join(&file).exists(), trace);
        }
        let records: Vec<Value> = fs::read_to_string(w.0.join(file))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records, expected, "{route:?}");
    }
    verify_count_input(&w, bin, crlf, &mut result);
    result
}

// Keep the file-only plan usable across the upgrade. A new request to
// call C changes the exact bytes the user reviews, even for the same app.
#[cfg(any(windows, target_os = "linux"))]
fn copy_plan(bin: &Path, released: bool) -> Value {
    let w = Workspace::new();
    let policy = include_str!("../../examples/project_permissions/Cerune.permissions.toml")
        .replace("\r\n", "\n");
    w.put(
        "Cerune.toml",
        include_str!("../../examples/project_permissions/Cerune.toml"),
    );
    w.put(
        "src/copy.ceru",
        include_str!("../../examples/project_permissions/src/copy.ceru"),
    );
    w.put("Cerune.permissions.toml", &policy);
    let plan_args = [
        "project",
        "plan",
        "copy",
        "--manifest",
        "Cerune.toml",
        "--json",
    ];
    let before = run(&w, bin, &plan_args);
    assert!(before.status.success(), "{before:?}");
    let original: Value = serde_json::from_slice(&before.stdout).unwrap();
    let grants = &original["run_permissions"];
    assert_eq!(original["schema"], "cerune-project-run-plan-v1");
    assert!(grants.get("ffi-targets").is_none());
    // These two SHA-256 values pin the v0.11.0 file and its one-line extension with LF endings.
    let pin = grants["sha256"].as_str().unwrap();
    assert_eq!(
        pin,
        "eff5ed7da855fa4cac8449e88c7319ef3da0ff5252a4c9376233585c9c20f05a"
    );
    let note = "記録\0\r\n";
    w.put("data/note.txt", note);
    let output = w.0.join("data/copy.txt");
    let copy = |pin: &str| {
        run(
            &w,
            bin,
            &[
                "project",
                "run",
                "copy",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--permissions-sha256",
                pin,
                "--file-root",
                "data",
            ],
        )
    };
    let check_copy = |pin: &str| {
        let out = copy(pin);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, format!("{}\n", note.len()).as_bytes());
        assert_eq!(fs::read(&output).unwrap(), note.as_bytes());
    };
    check_copy(pin);
    fs::remove_file(&output).unwrap();

    let updated = format!("{policy}\nffi-targets = [\"hypot\"]\n");
    w.put("Cerune.permissions.toml", &updated);
    let after = run(&w, bin, &plan_args);
    if released {
        assert!(
            !after.status.success() && after.stdout.is_empty(),
            "{after:?}"
        );
        assert!(
            String::from_utf8_lossy(&after.stderr).contains(&format!(
                "invalid run permissions manifest at byte {} ",
                updated.find("ffi-targets").unwrap()
            )),
            "{after:?}"
        );
    } else {
        assert!(after.status.success(), "{after:?}");
        let changed: Value = serde_json::from_slice(&after.stdout).unwrap();
        let current = "9c9371eed056f8d80a0c5a8d0bee79e87eddf8b90f074611f8f1bf92cf4550fb";
        assert_eq!(changed["run_permissions"]["sha256"], current);
        assert_eq!(changed["run_permissions"]["ffi-targets"], json!(["hypot"]));
        let stale = copy(pin);
        assert!(
            !stale.status.success() && stale.stdout.is_empty(),
            "{stale:?}"
        );
        assert!(
            String::from_utf8_lossy(&stale.stderr).contains("differ from the approved"),
            "{stale:?}"
        );
        assert!(!output.exists());
        check_copy(current);
    }
    original
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn adding_a_c_function_requires_a_fresh_approval_for_the_same_app() {
    copy_plan(Path::new(CANDIDATE), false);
}

#[test]
fn v011_counter_retains_its_cli_project_and_trace_contracts() {
    for crlf in [false, true] {
        check(Path::new(CANDIDATE), crlf);
    }
}

#[test]
#[ignore = "requires the released v0.11.0 compiler at CERUNE_V011_BIN"]
fn v011_release_and_candidate_report_the_same_project_results() {
    let old = std::path::PathBuf::from(std::env::var_os("CERUNE_V011_BIN").unwrap());
    assert!(old.is_absolute() && old.is_file());
    assert_ne!(
        old.canonicalize().unwrap(),
        Path::new(CANDIDATE).canonicalize().unwrap()
    );
    let version = run(&Workspace::new(), &old, &["--version"]);
    assert!(version.status.success(), "{version:?}");
    assert_eq!(version.stdout, b"cerune 0.11.0\n");
    #[cfg(any(windows, target_os = "linux"))]
    assert_eq!(
        copy_plan(&old, true),
        copy_plan(Path::new(CANDIDATE), false)
    );
    for crlf in [false, true] {
        assert_eq!(check(&old, crlf), check(Path::new(CANDIDATE), crlf));
    }
}
