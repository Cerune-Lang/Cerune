use super::Workspace;
use std::{path::Path, process::Output};
const MANIFEST: &str = include_str!("../../examples/project_permissions/Cerune.toml");
const POLICY: &str = include_str!("../../examples/project_permissions/Cerune.permissions.toml");
const SOURCE: &str = include_str!("../../examples/project_permissions/src/copy.ceru");

fn project() -> Workspace {
    let w = Workspace::new();
    w.put("Cerune.toml", MANIFEST);
    w.put("Cerune.permissions.toml", POLICY);
    w
}
fn plan(w: &Workspace) -> Output {
    w.cli(
        "project",
        Path::new("plan"),
        &["copy", "--manifest", "Cerune.toml", "--json"],
    )
}
fn pin(w: &Workspace) -> String {
    let out = plan(w);
    assert!(out.status.success(), "{out:?}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    json["run_permissions"]["sha256"]
        .as_str()
        .unwrap()
        .to_string()
}
fn run(w: &Workspace, pin: Option<&str>, args: &[&str]) -> Output {
    let mut options = vec!["copy", "--manifest", "Cerune.toml", "--allow-read", "."];
    if let Some(pin) = pin {
        options.extend(["--permissions-sha256", pin]);
    }
    options.extend_from_slice(args);
    w.cli("project", Path::new("run"), &options)
}
fn failure(out: Output, reason: &str) {
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(reason),
        "{out:?}"
    );
}

#[test]
fn preview_requires_only_project_metadata_and_pin_rejects_changed_or_removed_requests() {
    let w = project();
    let out = plan(&w);
    assert!(out.status.success(), "{out:?}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let policy = &json["run_permissions"];
    assert_eq!(policy["file-read"], serde_json::json!(["note.txt"]));
    assert_eq!(policy["file-create"], serde_json::json!(["copy.txt"]));
    assert_eq!(policy["process-targets"], serde_json::json!([]));
    let digest = pin(&w);
    assert_eq!(digest.len(), 64);
    let args = ["--file-root", "missing"];
    failure(run(&w, None, &args), "--permissions-sha256");
    failure(
        run(&w, Some(&digest), &["--process-config", "missing"]),
        "requests no process targets",
    );
    w.put("Cerune.permissions.toml", &format!("{POLICY}\n# changed\n"));
    failure(run(&w, Some(&digest), &args), "differ from the approved");
    w.put(
        "Cerune.toml",
        &MANIFEST.replace("run-permissions = true", ""),
    );
    failure(run(&w, Some(&digest), &args), "differ from the approved");
}

#[test]
#[cfg(any(windows, target_os = "linux"))]
fn imported_library_uses_only_the_application_file_permissions() {
    let w = project();
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[dependencies.lib]\npath='packages/lib'\n"),
    );
    w.put("packages/lib/Cerune.toml", "schema=1\n[project]\nname='reader'\nrun-permissions=true\n[sources]\nroots=['src']\n[targets.reader]\nkind='library'\nentry='src/reader.ceru'");
    w.put(
        "packages/lib/Cerune.permissions.toml",
        "schema=1\n[run.reader]\nfile-read=['private.txt']",
    );
    w.put("packages/lib/src/reader.ceru", "import \"std:fs\" as fs;\npub fn get(name: string) -> string { return fs::read_text(name, 32); }");
    let source = "import \"pkg:lib::reader\" as reader;\nfn main() -> void { print(7); print(reader::get(\"note.txt\")); }";
    w.put("src/copy.ceru", source);
    w.put("data/note.txt", "visible");
    w.put("data/private.txt", "private contents");
    let digest = pin(&w);
    let args = ["--file-root", "data", "--diagnostic-format", "runtime-v1"];
    let ok = run(&w, Some(&digest), &args);
    assert!(ok.status.success(), "{ok:?}");
    assert_eq!(ok.stdout, b"7\nvisible\n");
    w.put("src/copy.ceru", &source.replace("note.txt", "private.txt"));
    let denied = run(&w, Some(&digest), &args);
    assert!(!denied.status.success());
    assert_eq!(denied.stdout, b"7\n");
    let err = String::from_utf8(denied.stderr).unwrap();
    assert!(
        err.contains("phase=open code=permission-denied") && err.contains("node="),
        "{err}"
    );
    assert!(!err.contains("private contents"));
}

#[test]
fn malformed_requests_are_rejected_and_omitted_application_has_no_connections() {
    let w = project();
    for (policy, message) in [
        ("schema=2", "unsupported run permissions schema"),
        ("schema=1\n[run.unknown]", "unknown project target"),
        (
            "schema=1\n[run.copy]\nfile-read=['../secret']",
            "invalid runtime file name",
        ),
        (
            "schema=1\n[run.copy]\nfile-create=['x','x']",
            "invalid run permissions",
        ),
        (
            "schema=1\n[run.copy]\nprocess-targets=['']",
            "invalid process target",
        ),
        (
            "schema=1\n[run.copy]\nexecute=['x']",
            "invalid run permissions",
        ),
    ] {
        w.put("Cerune.permissions.toml", policy);
        failure(plan(&w), message);
    }
    w.put("Cerune.permissions.toml", "schema=1");
    failure(
        run(&w, Some(&pin(&w)), &["--file-root", "missing"]),
        "requests no runtime files",
    );
    std::fs::remove_file(w.0.join("Cerune.permissions.toml")).unwrap();
    failure(plan(&w), "Cerune.permissions.toml");
    assert!(
        w.cli("project", Path::new("list"), &["--manifest", "Cerune.toml"])
            .status
            .success()
    );
}

#[test]
#[cfg(any(unix, windows))]
fn policy_file_with_another_hard_link_is_rejected() {
    let w = project();
    std::fs::hard_link(w.0.join("Cerune.permissions.toml"), w.0.join("other")).unwrap();
    failure(plan(&w), "one hard link");
}

#[test]
#[cfg(any(windows, target_os = "linux"))]
fn copy_example_enforces_exact_names_and_operations_and_preserves_error_origin() {
    let w = project();
    let digest = pin(&w);
    let input = "桜\0\r\n";
    w.put("src/copy.ceru", SOURCE);
    w.put("data/note.txt", input);
    let args = ["--file-root", "data", "--diagnostic-format", "runtime-v1"];
    failure(
        run(&w, None, &["--diagnostic-format", "runtime-v1"]),
        "unconfigured",
    );
    let ok = run(&w, Some(&digest), &args);
    assert!(ok.status.success(), "{ok:?}");
    assert_eq!(ok.stdout, b"6\n");
    assert!(ok.stderr.is_empty());
    assert_eq!(
        std::fs::read(w.0.join("data/copy.txt")).unwrap(),
        input.as_bytes()
    );
    for op in [
        "fs::read_text(\"copy.txt\", 4096)",
        "fs::read_text(\"Note.txt\", 4096)",
        "fs::write_new(\"note.txt\", \"changed\", 4096)",
        "fs::write_new(\"other.txt\", \"changed\", 4096)",
    ] {
        let statement = if op.contains("read_text") {
            format!("print({op});")
        } else {
            format!("{op};")
        };
        w.put(
            "src/copy.ceru",
            &format!(
                "import \"std:fs\" as fs;\nfn main() -> void {{ print(7); {statement} print(9); }}"
            ),
        );
        let fail = run(&w, Some(&digest), &args);
        assert!(!fail.status.success());
        assert_eq!(fail.stdout, b"7\n");
        let err = String::from_utf8(fail.stderr).unwrap();
        for part in [
            "phase=open code=permission-denied",
            "transferred=0",
            "created=no",
            "node=",
            "bytes=",
        ] {
            assert!(err.contains(part), "{err}");
        }
        assert!(!err.contains("changed") && !err.contains(input), "{err}");
    }
    assert_eq!(
        std::fs::read(w.0.join("data/note.txt")).unwrap(),
        input.as_bytes()
    );
    assert!(!w.0.join("data/other.txt").exists());
}

#[test]
#[cfg(any(windows, target_os = "linux"))]
fn binary_file_requests_restrict_names_before_reading_or_creating() {
    let w = project();
    let digest = pin(&w);
    std::fs::create_dir(w.0.join("data")).unwrap();
    std::fs::write(w.0.join("data/note.txt"), [0, 255, 13, 10]).unwrap();
    let program = r#"import "std:fs::bytes" as fs;
fn main() -> void {
    data: [u8] = fs::read_bytes("note.txt", 32);
    fs::write_bytes_new("copy.txt", data, 32);
    print(42);
}"#;
    let args = ["--file-root", "data", "--diagnostic-format", "runtime-v1"];
    w.put("src/copy.ceru", program);
    let ok = run(&w, Some(&digest), &args);
    assert!(ok.status.success(), "{ok:?}");
    assert_eq!(ok.stdout, b"42\n");
    assert_eq!(
        std::fs::read(w.0.join("data/copy.txt")).unwrap(),
        [0, 255, 13, 10]
    );
    for name in ["note.txt", "copy.txt"] {
        w.put("src/copy.ceru", &program.replace(name, "unlisted.bin"));
        failure(
            run(&w, Some(&digest), &args),
            "phase=open code=permission-denied",
        );
    }
    assert!(!w.0.join("data/unlisted.bin").exists());
}

#[test]
#[cfg(any(windows, target_os = "linux"))]
fn named_routes_report_the_same_permissions_and_stop_at_the_same_file_operation() {
    let w = project();
    w.put("src/copy.ceru", SOURCE);
    let digest = pin(&w);
    let mut expected_error = None;
    for route in ["hir", "mir", "ssa", "vm"] {
        let out = w.cli(
            "project",
            Path::new("plan"),
            &[
                "copy",
                "--manifest",
                "Cerune.toml",
                "--route",
                route,
                "--json",
            ],
        );
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["route"], route);
        assert_eq!(json["run_permissions"]["sha256"], digest);
        let input = "桜\0\r\n";
        w.put(&format!("{route}/note.txt"), input);
        let args = [
            "--route",
            route,
            "--file-root",
            route,
            "--diagnostic-format",
            "runtime-v1",
        ];
        let ok = run(&w, Some(&digest), &args);
        assert!(ok.status.success(), "{route}: {ok:?}");
        assert_eq!(ok.stdout, b"6\n");
        assert_eq!(
            std::fs::read(w.0.join(route).join("copy.txt")).unwrap(),
            input.as_bytes()
        );
        w.put(
            "src/copy.ceru",
            &SOURCE.replace(
                "fs::write_new(\"copy.txt\"",
                "print(17);\n    fs::write_new(\"other.txt\"",
            ),
        );
        let stopped = run(&w, Some(&digest), &args);
        assert_eq!(stopped.stdout, b"17\n");
        assert!(!stopped.status.success() && !w.0.join(route).join("other.txt").exists());
        let error = String::from_utf8(stopped.stderr).unwrap();
        assert!(
            error.contains("permission-denied")
                && error.contains("node=")
                && error.contains("bytes="),
            "{error}"
        );
        assert_eq!(
            expected_error.get_or_insert_with(|| error.clone()),
            &error,
            "{route}"
        );
        w.put("src/copy.ceru", SOURCE);
    }
}

#[test]
fn invalid_project_routes_never_start_the_application() {
    let w = project();
    w.put("src/copy.ceru", "fn main() -> void { print(99); }");
    for options in [
        &["--route", "native"][..],
        &["--route", "mir", "--route", "hir"],
        &["--route"],
    ] {
        let out = run(&w, None, options);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
}
