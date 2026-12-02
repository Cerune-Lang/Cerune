use super::Workspace;
use std::path::Path;

const EXAMPLE: &str = include_str!("../../examples/project/Cerune.toml");

#[test]
fn list_reads_only_the_explicit_manifest() {
    let w = Workspace::new();
    w.put("Cerune.toml", EXAMPLE);
    let out = w.cli(
        "project",
        Path::new("list"),
        &["--manifest", "Cerune.toml", "--json"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let list: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(list["schema"], "cerune-project-list-v1");
    assert_eq!(list["project"]["default-target"], "count");
    assert_eq!(list["targets"]["count-test"]["entry"], "tests/count.ceru");
    assert!(!w.cli("project", Path::new("list"), &[]).status.success());
    w.put("Cerune.toml", "broken TOML");
    let entry = w.put("scratch.ceru", "print(7);");
    let out = w.cli("run", &entry, &[]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"7\n");
}

#[test]
fn list_rejects_invalid_declarations() {
    let w = Workspace::new();
    for (manifest, reason) in [
        (
            EXAMPLE.replace("schema = 1", "schema = 2"),
            "unsupported project schema",
        ),
        (
            EXAMPLE.replace("default-target = \"count\"", "default-target = \"typo\""),
            "default-target",
        ),
        (
            EXAMPLE.replace("tests/count.ceru", "src/main.ceru"),
            "duplicate entry",
        ),
        (
            EXAMPLE.replace("tests/count.ceru", "tests-extra/count.ceru"),
            "declared root",
        ),
        (
            EXAMPLE.replace("tests/count.ceru", "tests/../src/main.ceru"),
            "declared root",
        ),
        (
            EXAMPLE.replace("kind = \"test\"", "kind = \"script\""),
            "unsupported kind",
        ),
        (
            format!("{EXAMPLE}\npermission = true"),
            "invalid project manifest",
        ),
        ("#".repeat(65537), "65536"),
    ] {
        w.put("Cerune.toml", &manifest);
        let out = w.cli("project", Path::new("list"), &["--manifest", "Cerune.toml"]);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason));
    }
}
