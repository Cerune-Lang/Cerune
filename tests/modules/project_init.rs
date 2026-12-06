use super::{Path, Workspace};
use std::fs;

#[test]
fn initialize_check_run_and_test_the_counter() {
    let w = Workspace::new();
    let new = w.cli("project", Path::new("init"), &["my-counter"]);
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    let manifest = "my-counter/Cerune.toml";
    for (command, args) in [
        ("list", vec!["--manifest", manifest]),
        (
            "check",
            vec!["--manifest", manifest, "--allow-read", "my-counter"],
        ),
        ("plan", vec!["count", "--manifest", manifest]),
    ] {
        let out = w.cli("project", Path::new(command), &args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("src/main.ceru"));
    }
    let out = w.cli(
        "project",
        Path::new("run"),
        &[
            "count",
            "--manifest",
            manifest,
            "--allow-read",
            "my-counter",
            "--",
            "-2",
        ],
    );
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert_eq!(out.stdout, b"-1\n");
    let out = w.cli(
        "project",
        Path::new("test"),
        &[
            "--manifest",
            manifest,
            "--tests",
            "my-counter/Cerune.test.toml",
            "--allow-read",
            "my-counter",
            "--json",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for case in ["count-unit", "next-negative", "next-overflow"] {
        assert_eq!(report["tests"][case]["passed"], true, "{case}");
    }

    let out = w.cli(
        "project",
        Path::new("release"),
        &[
            "plan",
            "--manifest",
            manifest,
            "--tests",
            "my-counter/Cerune.test.toml",
            "--release",
            "my-counter/Cerune.release.toml",
            "--target",
            "x86_64-pc-windows-msvc",
            "--json",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let plan: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        plan["required_tests"][2]["expect"]["stop"]["code"],
        "integer-overflow"
    );
    assert_eq!(plan["candidate"]["args"], serde_json::json!(["-2"]));
    assert_eq!(plan["candidate"]["expect"]["stdout"], "-1\n");

    w.put("my-counter/src/main.ceru", "user edit");
    let again = w.cli("project", Path::new("init"), &["my-counter"]);
    assert!(!again.status.success());
    assert_eq!(
        fs::read_to_string(w.0.join("my-counter/src/main.ceru")).unwrap(),
        "user edit"
    );
}

#[test]
fn initialization_requires_one_new_directory() {
    let w = Workspace::new();
    w.put("existing-file", "keep");
    fs::create_dir(w.0.join("empty")).unwrap();
    for args in [
        &[][..],
        &["unused", "--json"],
        &["--json"],
        &["empty"],
        &["existing-file"],
        &["missing/child"],
    ] {
        let out = w.cli("project", Path::new("init"), args);
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(w.0.join("empty")).unwrap().count(), 0);
    assert_eq!(
        fs::read_to_string(w.0.join("existing-file")).unwrap(),
        "keep"
    );
    for path in ["missing", "unused", "--json"] {
        assert!(!w.0.join(path).exists());
    }
}
