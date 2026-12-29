use super::pipe;
use cerune_lang::{modules, project::CheckedSources};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, process::Output};

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    output.stdout
}

#[test]
fn inspect_validated_operations_and_sources_without_running_the_program() {
    // Uncalled wrappers are still present. Running this program would print
    // the marker, then stop at the unconfigured file operation.
    let source = r#"import "std:env" as env;
import "std:io" as io;
import "std:fs" as fs;
import "std:fs::bytes" as bytes;
import "std:process::run" as child;
import "std:process::task" as job;
import "std:process::session" as session;
print("SECRET海");
flush();
fs::write_new("unwanted", "payload", 7);
print(io::read_line(4));"#;
    let (_, map) = modules::parse_inline_with_sources("<stdin>", source).unwrap();
    let expected = serde_json::to_value(CheckedSources::from(&map)).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    for (route, version) in [("ir", "format_version"), ("vm", "vm_format_version")] {
        let mut image = success(pipe(
            dir,
            &[
                "build",
                route,
                "--source-stdin",
                "--include-sources",
                "--stdout",
                "--call-depth-limit",
                "7",
                "--array-heap-limit",
                "91",
                "--string-heap-limit",
                "73",
            ],
            source.as_bytes(),
        ));
        // The digest covers the supplied bytes, including insignificant whitespace.
        image.extend_from_slice(b" \r\n");
        fs::write(dir.join(route), &image).unwrap();
        let raw: Value = serde_json::from_slice(&image).unwrap();
        let file = success(pipe(dir, &["inspect-image", route, route, "--json"], b""));
        let stdin = success(pipe(
            dir,
            &["inspect-image", route, "--image-stdin", "--json"],
            &image,
        ));
        assert_eq!(file, stdin);
        let report: Value = serde_json::from_slice(&file).unwrap();
        assert_eq!(report["schema"], "cerune-image-inspection-v1");
        assert!(report.get("constant_evaluations").is_none());
        assert_eq!(report["route"], route);
        assert_eq!(report["format_version"], raw[version]);
        assert_eq!(report["semantics_version"], 1);
        assert_eq!(report["image_bytes"], image.len());
        assert_eq!(report["image_sha256"], sha256(&image));
        assert_eq!(report["sources"], expected);
        assert_eq!(
            report["sources"]["files"][0]["sha256"],
            sha256(source.as_bytes())
        );
        assert_eq!(report["sources"]["files"][0]["utf8_bytes"], source.len());
        assert_eq!(
            report["limits"],
            json!({
                "call_depth_limit": 7, "string_heap_limit": 73, "array_heap_limit": 91
            })
        );
        assert_eq!(
            report["operations"],
            json!([
                "arguments.count",
                "arguments.get",
                "file.read-bytes",
                "file.read-text",
                "file.write-bytes-new",
                "file.write-new",
                "process.cancel",
                "process.run",
                "process.start",
                "process.status",
                "process.take",
                "process.wait",
                "session.close_stdin",
                "session.start",
                "session.wait_line",
                "stdin.read-line",
                "stdout.flush",
                "stdout.print",
                "stdout.write"
            ])
        );
        let text =
            String::from_utf8(success(pipe(dir, &["inspect-image", route, route], b""))).unwrap();
        let route_line = format!("route\t{route}");
        assert!(text.lines().any(|line| line == route_line));
        assert!(text.lines().any(|line| line == "operation\tstdout.print"));
        for view in [text, report.to_string()] {
            assert!(!view.contains("SECRET") && !view.contains("unwanted"));
        }
        assert_eq!(fs::read(dir.join(route)).unwrap(), image);
    }
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn inspection_reports_validated_constant_counts_without_names_or_values() {
    let source = b"const fn inc(n: i64) -> i64 { return n + 1; }
        const BASE: i64 = 7;
        const SECRET_ONE: i64 = inc(BASE);
        const OTHER: i64 = 42;
        const SECRET_TWO: i64 = inc(inc(OTHER));
        print(SECRET_ONE);
        print(SECRET_TWO);";
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    for route in ["ir", "vm"] {
        let image = success(pipe(
            dir,
            &[
                "build",
                route,
                "--source-stdin",
                "--include-sources",
                "--stdout",
            ],
            source,
        ));
        fs::write(dir.join(route), &image).unwrap();
        let mut raw: Value = serde_json::from_slice(&image).unwrap();
        let first = raw["constants"][1]["evaluation_steps"].as_u64().unwrap();
        let second = raw["constants"][3]["evaluation_steps"].as_u64().unwrap();
        assert!(first > 0 && second > first);

        let json = success(pipe(
            dir,
            &["inspect-image", route, "--image-stdin", "--json"],
            &image,
        ));
        let report: Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(report["schema"], "cerune-image-inspection-v1");
        assert_eq!(
            report["constant_evaluations"],
            json!([
                {"id": 1, "evaluation_steps": first},
                {"id": 3, "evaluation_steps": second},
            ])
        );
        let text =
            String::from_utf8(success(pipe(dir, &["inspect-image", route, route], b""))).unwrap();
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("constant_evaluation\t"))
                .collect::<Vec<_>>(),
            [
                format!("constant_evaluation\t1\t{first}"),
                format!("constant_evaluation\t3\t{second}"),
            ]
        );
        assert!(!text.contains("SECRET") && !report.to_string().contains("SECRET"));

        raw["constants"][1]["evaluation_steps"] = json!(first + 1);
        let rejected = pipe(
            dir,
            &["inspect-image", route, "--image-stdin", "--json"],
            &serde_json::to_vec(&raw).unwrap(),
        );
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
    }
}

#[test]
fn inspection_keeps_legacy_versions_and_rejects_invalid_origins_or_run_options() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let ir = include_bytes!("../fixtures/images/next.ir6.json");
    let vm = include_bytes!("../fixtures/images/next.vm1.json");
    for (route, other, version, bytes, origin) in [
        ("ir", "vm", 6, ir.as_slice(), "/entry/top_level/0/end"),
        (
            "vm",
            "ir",
            1,
            vm.as_slice(),
            "/entry/instructions/0/origin/1/end",
        ),
    ] {
        let mut legacy: Value = serde_json::from_slice(bytes).unwrap();
        let name = "quoted\"name\\example.ceru";
        legacy["source_name"] = json!(name);
        fs::write(dir.join("legacy"), serde_json::to_vec(&legacy).unwrap()).unwrap();
        let args = ["inspect-image", route, "legacy"];
        let text = String::from_utf8(success(pipe(dir, &args, b""))).unwrap();
        assert!(text.contains(&format!("{name:?}")));
        let file = success(pipe(
            dir,
            &["inspect-image", route, "legacy", "--json"],
            b"",
        ));
        let report: Value = serde_json::from_slice(&file).unwrap();
        assert_eq!(report["format_version"], version);
        assert!(report.get("constant_evaluations").is_none());
        assert!(!text.contains("constant_evaluation"));
        assert_eq!(report["sources"]["files"][0]["id"], 0);
        assert_eq!(report["sources"]["files"][0]["name"], name);
        assert_eq!(report["operations"], json!(["stdout.print"]));

        *legacy.pointer_mut(origin).unwrap() = json!(999999);
        fs::write(dir.join("invalid"), serde_json::to_vec(&legacy).unwrap()).unwrap();
        for args in [
            &["inspect-image", route, "invalid", "--json"][..],
            &["inspect-image", other, "legacy"],
            &["inspect-image", route, "legacy", "--allow-stdin"],
            &["inspect-image", route, "legacy", "--file-root", "."],
            &["inspect-image", route, "legacy", "--trace", "events"],
            &["inspect-image", route, "legacy", "--", "private-argument"],
        ] {
            let out = pipe(dir, args, b"");
            assert!(!out.status.success() && out.stdout.is_empty(), "{args:?}");
            assert!(!String::from_utf8_lossy(&out.stderr).contains("private-argument"));
        }
        assert!(!dir.join("events").exists());
    }
}
