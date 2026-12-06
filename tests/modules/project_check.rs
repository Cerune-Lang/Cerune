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
