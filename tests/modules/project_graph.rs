use super::Workspace;
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn graph(w: &Workspace, name: &str) -> Value {
    let out = w.cli(
        "project",
        Path::new("graph"),
        &[
            name,
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--json",
        ],
    );
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn graph_keeps_aliases_and_positions_and_never_runs_the_entry() {
    let w = super::project_check::project();
    let main = r#"// 日本語
import "counter.ceru" as a;
import "counter.ceru" as b;
import "std:runtime" as rt;
import "std:result" as r;
import "std:fs" as fs;
fn main() -> void {
    print("private text");
    fs::write_new("ran", "yes", 3);
    print(a::next(b::next(1)));
}"#;
    w.put("src/main.ceru", main);
    let report = graph(&w, "count");
    assert_eq!(report["schema"], "cerune-project-graph-v1");
    assert_eq!(report["entry"], 1);
    assert_eq!(report["kind"], "application");
    assert_eq!(report["packages"]["."]["source_ids"], json!([1, 2]));
    assert!(!report.to_string().contains("private text"));
    assert!(!w.0.join("ran").exists());
    let edges = report["imports"].as_array().unwrap();
    for (i, alias) in ["a", "b"].iter().enumerate() {
        let declaration = format!("import \"counter.ceru\" as {alias};");
        let start = main.find(&declaration).unwrap();
        assert_eq!(
            edges[i],
            json!({
                "from":1, "to":2, "path":"counter.ceru","alias":alias, "public":false,
                "byte_start":start,"byte_end":start+declaration.len()
            })
        );
    }
    let reexport = edges
        .iter()
        .find(|e| e["from"] == edges[2]["to"] && e["path"] == "std:result")
        .unwrap();
    assert_eq!(reexport["public"], true);
    assert_eq!(reexport["to"], edges[3]["to"]);
    let files = report["sources"]["files"].as_array().unwrap();
    assert_eq!(
        files.iter().find(|f| f["id"] == reexport["to"]).unwrap()["kind"]["module"],
        "std:result"
    );
    let inventory = w.cli(
        "project",
        Path::new("check"),
        &[
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--sources",
            "--json",
        ],
    );
    let checked: Value = serde_json::from_slice(&inventory.stdout).unwrap();
    assert_eq!(report["sources"], checked["sources"]["count"]);
    w.put("tests/count.ceru", "unrelated invalid target");
    assert_eq!(report, graph(&w, "count"));
    assert!(!w.0.join("ran").exists());
}

#[test]
fn graph_obeys_the_named_target_and_read_grant() {
    let w = super::project_check::project();
    w.put("tests/count.ceru", "fn main() -> void { print(23); }");
    let test = graph(&w, "count-test");
    assert_eq!(test["kind"], "test");
    assert_eq!(test["entry"], 0);
    assert_eq!(test["sources"]["files"][0]["id"], 0);
    assert_eq!(test["imports"], json!([]));
    for args in [
        &["count", "--manifest", "Cerune.toml"][..],
        &["count", "--manifest", "Cerune.toml", "--allow-read", "src"],
        &["missing", "--manifest", "Cerune.toml", "--allow-read", "."],
        &[
            "count",
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--run",
        ],
    ] {
        let out = w.cli("project", Path::new("graph"), args);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    w.put(
        "Cerune.toml",
        include_str!("../../examples/project_library/Cerune.toml"),
    );
    w.put("src/weather.ceru", "fn main() -> void {}");
    w.put("src/degrees.ceru", "pub fn answer() -> i64 { return 42; }");
    assert_eq!(graph(&w, "degrees")["kind"], "library");
    for invalid in [
        "fn main() -> void {}",
        "import \"missing.ceru\" as x; pub fn answer() -> i64 { return 42; }",
        "pub fn answer() -> i64 { return false; }",
    ] {
        w.put("src/degrees.ceru", invalid);
        let out = w.cli(
            "project",
            Path::new("graph"),
            &[
                "degrees",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--json",
            ],
        );
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
}

#[test]
fn project_digest_uses_portable_names_and_the_exact_source_bytes() {
    use sha2::{Digest, Sha256};
    let w = super::project_check::project();
    let entry = "import \"counter.ceru\" as c; fn main() -> void { print(c::next(1)); }";
    let library = "pub fn next(n:i64)->i64 { return n + 1; }\n";
    w.put("src/main.ceru", entry);
    w.put("src/counter.ceru", library);
    let mut hash = Sha256::new();
    for field in ["src/main.ceru", entry, "src/counter.ceru", library] {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field.as_bytes());
    }
    let expected: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let observed = graph(&w, "count");
    assert_eq!(observed["sources"]["files"][1]["name"], "src/counter.ceru");
    assert_eq!(observed["sources"]["source_sha256"], expected);
    let run = || {
        w.cli(
            "project",
            Path::new("run"),
            &[
                "count",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--source-sha256",
                &expected,
            ],
        )
    };
    let out = run();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"2\n");
    w.put("src/counter.ceru", &library.replace('\n', "\r\n"));
    assert_ne!(graph(&w, "count")["sources"]["source_sha256"], expected);
    let changed = run();
    assert!(!changed.status.success() && changed.stdout.is_empty());
}

#[test]
fn graph_of_a_locked_dependency_is_relocatable_and_checks_its_sources() {
    let setup = || {
        let w = Workspace::new();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project_dependencies");
        for file in [
            "Cerune.locked.toml",
            "Cerune.lock",
            "src/main.ceru",
            "packages/temperature/Cerune.toml",
            "packages/temperature/src/degrees.ceru",
            "packages/temperature/src/scale.ceru",
        ] {
            let dest = if file == "Cerune.locked.toml" {
                "Cerune.toml"
            } else {
                file
            };
            w.put(dest, &std::fs::read_to_string(example.join(file)).unwrap());
        }
        w
    };
    let w = setup();
    let result = graph(&w, "report");
    assert_eq!(result, graph(&setup(), "report"));
    let base = "packages/temperature";
    assert_eq!(result["packages"]["."]["dependencies"]["units"], base);
    assert_eq!(result["packages"][base]["version"], "1.0.0");
    assert_eq!(result["packages"][base]["source_ids"], json!([2, 3]));
    assert!(result["sources"]["dependency_lock_sha256"].is_string());
    assert_eq!(result["imports"][0]["path"], "pkg:units::degrees");
    assert_eq!(result["imports"][1]["path"], "scale.ceru");
    let text = w.cli(
        "project",
        Path::new("graph"),
        &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
    );
    assert!(text.status.success());
    assert!(
        String::from_utf8(text.stdout)
            .unwrap()
            .contains("#2 -> #3  import \"scale.ceru\" as scale")
    );
    w.put(
        "packages/temperature/src/scale.ceru",
        "pub fn to_fahrenheit(c:i64)->i64 {return c;}",
    );
    let out = w.cli(
        "project",
        Path::new("graph"),
        &[
            "report",
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--json",
        ],
    );
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Cerune.lock mismatch"));
}
