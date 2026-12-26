use super::Workspace;
use std::{fs, path::Path, process::Output};

const MANIFEST: &str = include_str!("../../examples/project/Cerune.toml");

pub(super) fn project() -> Workspace {
    let w = Workspace::new();
    w.put("Cerune.toml", MANIFEST);
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project/src/main.ceru"),
    );
    w.put(
        "src/counter.ceru",
        include_str!("../../examples/project/src/counter.ceru"),
    );
    w.put(
        "tests/count.ceru",
        include_str!("../../examples/project/tests/count.ceru"),
    );
    w.put(
        "tests/overflow.ceru",
        include_str!("../../examples/project/tests/overflow.ceru"),
    );
    w
}

fn check(w: &Workspace) -> Output {
    w.cli(
        "project",
        Path::new("check"),
        &["--manifest", "Cerune.toml", "--allow-read", ".", "--json"],
    )
}

fn rejects(w: &Workspace, reason: &str) {
    let out = check(w);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains(reason), "expected {reason}, got {error}");
}

#[test]
fn checks_all_entries_and_shared_imports_without_running_the_programs() {
    let w = project();
    w.put("tests/count.ceru", "import \"../src/counter.ceru\" as counter; import \"std:fs\" as fs; fn main() -> void { fs::write_new(\"ran\", \"yes\", 3); print(counter::next(5)); }");
    let out = check(&w);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["schema"], "cerune-project-check-v1");
    assert_eq!(report["checked"].as_object().unwrap().len(), 3);
    assert!(!w.0.join("ran").exists());
    for args in [
        vec!["--manifest", "Cerune.toml"],
        vec!["--manifest", "Cerune.toml", "--allow-read", "src"],
    ] {
        assert!(!w.cli("project", Path::new("check"), &args).status.success());
    }
}

fn inventory(w: &Workspace) -> Output {
    w.cli(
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
    )
}

#[test]
fn reports_only_checked_files_in_source_order_after_all_targets_pass() {
    use sha2::{Digest, Sha256};
    let w = project();
    let out = inventory(&w);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    w.put("src/unreferenced.ceru", "invalid source");
    assert_eq!(inventory(&w).stdout, out.stdout);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["schema"], "cerune-project-sources-v1");
    let old: serde_json::Value = serde_json::from_slice(&check(&w).stdout).unwrap();
    assert_eq!(report["checked"], old["checked"]);
    assert!(old.get("sources").is_none());
    let sources = &report["sources"];
    assert_eq!(sources.as_object().unwrap().len(), 3);
    let files = sources["count"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 6);
    assert_eq!(
        files[2..]
            .iter()
            .map(|f| f["kind"]["module"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["std:env", "std:num", "std:num::limits", "std:ascii"]
    );
    assert!(files.iter().all(|f| f.get("text").is_none()));
    assert_eq!(files[1]["id"], 2);
    assert_eq!(files[1]["kind"], "user");
    assert_eq!(
        files[1]["name"].as_str().unwrap().replace('\\', "/"),
        "src/counter.ceru"
    );
    let bytes = fs::read(w.0.join("src/counter.ceru")).unwrap();
    assert_eq!(files[1]["utf8_bytes"], bytes.len());
    assert_eq!(
        files[1]["sha256"],
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    assert!(files[2]["kind"]["version"].is_number());
    w.put("tests/count.ceru", "fn main() -> void { print(unknown); }");
    let invalid = inventory(&w);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
}

#[test]
fn checks_loaded_imports_before_running_any_route() {
    let w = project();
    let report: serde_json::Value = serde_json::from_slice(&inventory(&w).stdout).unwrap();
    let pin = report["sources"]["count"]["source_sha256"]
        .as_str()
        .unwrap();
    let run = |route: &str, options: &[&str]| {
        let mut args = vec![
            "count",
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--route",
            route,
        ];
        args.extend_from_slice(options);
        w.cli("project", Path::new("run"), &args)
    };
    for bad in [
        vec!["--source-sha256", "bad"],
        vec!["--source-sha256", pin, "--source-sha256", pin],
    ] {
        assert!(!run("hir", &bad).status.success());
    }
    let routes = super::project_routes();
    w.put("tests/count.ceru", "fn main() -> void { print(100); }");
    for &route in &routes {
        let out = run(route, &["--source-sha256", pin, "--", "-2"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, b"-1\n");
    }
    w.put(
        "src/counter.ceru",
        "pub fn next(value: i64) -> i64 { print(100); return value + 2; }",
    );
    for &route in &routes {
        let out = run(route, &["--source-sha256", pin]);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("project source SHA-256 mismatch"));
    }
    assert_eq!(run("hir", &[]).stdout, b"100\n6\n");
}

#[test]
fn requires_private_main_and_type_checks_each_target() {
    let w = project();
    for (entry, reason) in [
        ("print(5);", "top-level"),
        ("fn f() -> void {}", "private fn main"),
        ("pub fn main() -> void {}", "private fn main"),
        ("fn main(x: i64) -> void {}", "private fn main"),
        ("fn main() -> i64 { return 1; }", "private fn main"),
        ("fn main() -> void { print(unknown_name); }", "unknown_name"),
    ] {
        w.put("tests/count.ceru", entry);
        rejects(&w, reason);
    }
}

#[test]
fn rejects_transitive_entry_imports_library_main_and_unmanaged_files() {
    let w = project();
    w.put(
        "src/counter.ceru",
        "import \"../tests/count.ceru\" as other;",
    );
    rejects(&w, "cannot import a project entry");
    w.put("src/counter.ceru", "fn main() -> void {}");
    rejects(&w, "library cannot declare main");
    w.put(
        "src/counter.ceru",
        "import \"../scratch/invalid.ceru\" as unused;",
    );
    w.put("scratch/invalid.ceru", "invalid source!");
    rejects(&w, "outside declared roots");
}

#[test]
fn rejects_hard_linked_sources() {
    let w = project();
    fs::hard_link(w.0.join("src/counter.ceru"), w.0.join("alias.ceru")).unwrap();
    rejects(&w, "one hard link");
}

#[cfg(unix)]
#[test]
fn links_cannot_import_an_entry_or_read_an_undeclared_file() {
    use std::os::unix::fs::symlink;
    let w = project();
    w.put("src/counter.ceru", "import \"alias.ceru\" as x;");
    symlink("../tests/count.ceru", w.0.join("src/alias.ceru")).unwrap();
    rejects(&w, "cannot import a project entry");
    fs::remove_file(w.0.join("src/alias.ceru")).unwrap();
    w.put("outside/bad.ceru", "invalid source!");
    symlink("../outside/bad.ceru", w.0.join("src/alias.ceru")).unwrap();
    rejects(&w, "outside declared roots");
}

#[test]
fn library_targets_check_their_own_source_and_supply_public_functions_to_apps() {
    let w = Workspace::new();
    let manifest = include_str!("../../examples/project_library/Cerune.toml");
    let library = include_str!("../../examples/project_library/src/degrees.ceru");
    w.put("Cerune.toml", manifest);
    w.put("src/degrees.ceru", library);
    w.put(
        "src/weather.ceru",
        include_str!("../../examples/project_library/src/weather.ceru"),
    );
    let out = check(&w);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run = |name: &str| {
        w.cli(
            "project",
            Path::new("run"),
            &[name, "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    let app = run("weather");
    assert!(
        app.status.success(),
        "{}",
        String::from_utf8_lossy(&app.stderr)
    );
    assert_eq!(app.stdout, b"68\n");
    let lib = run("degrees");
    assert!(!lib.status.success());
    assert!(String::from_utf8_lossy(&lib.stderr).contains("expected application"));

    w.put(
        "Cerune.toml",
        manifest.split("[targets.weather]").next().unwrap(),
    );
    assert!(check(&w).status.success());
    for (source, reason) in [
        ("fn main() -> void {}", "library cannot declare main"),
        ("print(1);", "library cannot contain top-level statements"),
        ("pub fn broken() -> i64 { return missing; }", "missing"),
    ] {
        w.put("src/degrees.ceru", source);
        rejects(&w, reason);
    }
}
