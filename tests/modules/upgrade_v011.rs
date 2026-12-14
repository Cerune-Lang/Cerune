//! The v0.11.0 counter at c990908c covers a normal run, program arguments,
//! module resolution and a stop after output. Keep this input pinned even
//! when the example changes (copy the six originals into fixtures then).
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project");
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
        "v011-counter",
        Duration::from_secs(30),
    )
    .unwrap()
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
    let result: Value = serde_json::from_slice(&suite.stdout).unwrap();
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
    result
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
    for crlf in [false, true] {
        assert_eq!(check(&old, crlf), check(Path::new(CANDIDATE), crlf));
    }
}
