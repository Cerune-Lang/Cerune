use super::Workspace;
use serde_json::Value;
use std::{fs, path::Path, process::Output};

fn setup() -> Workspace {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        r#"schema = 1
[project]
name = "fixtures"
[sources]
roots = ["src"]
[targets.count]
kind = "application"
entry = "src/main.ceru"
"#,
    );
    w
}

fn suite(path: &str, count: usize) -> String {
    let mut text = String::from("schema = 1\n");
    for i in 0..count {
        text.push_str(&format!(
            "[tests.n{i}]\ntarget='count'\nroute='hir'\n[tests.n{i}.expect]\ntermination='normal'\nstdout_file='{path}'\n"
        ));
    }
    text
}

fn invoke(w: &Workspace, actions: &[&str]) -> Output {
    let mut args = actions.to_vec();
    args.extend([
        "--manifest",
        "Cerune.toml",
        "--tests",
        "checks/tests.toml",
        "--json",
    ]);
    w.cli("project", Path::new("test"), &args)
}

fn plan(w: &Workspace) -> Value {
    let out = invoke(w, &["plan"]);
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn reject(w: &Workspace, reason: &str) {
    let out = invoke(w, &["plan"]);
    let diagnostic = String::from_utf8(out.stderr).unwrap();
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{diagnostic}"
    );
    assert!(diagnostic.contains(reason), "{diagnostic}");
    assert!(!diagnostic.contains("private fixture"), "{diagnostic}");
}

#[test]
fn read_from_the_test_directory_and_compare_every_byte() {
    let w = setup();
    let test = suite("expected/out-1.stdout", 1);
    w.put("checks/tests.toml", &test);
    w.put("expected/out-1.stdout", "other directory");
    let bytes = "\u{feff}水\0\r\ne\u{301}";
    w.put("checks/expected/out-1.stdout", bytes);
    assert_eq!(plan(&w)["tests"]["n0"]["expect"]["stdout"], bytes);

    w.put(
        "src/main.ceru",
        r#"fn main() -> void { print("水\0\r"); print("é"); }"#,
    );
    w.put("checks/expected/out-1.stdout", "水\0\r\ne\u{301}\n");
    let run = || {
        let out = invoke(&w, &["--allow-read", "."]);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let a = run();
    w.put(
        "checks/tests.toml",
        &test.replace(
            "stdout_file='expected/out-1.stdout'",
            "stdout=\"水\\u0000\\r\\ne\\u0301\\n\"",
        ),
    );
    let b = run();
    assert!(a["plan_sha256"].is_string());
    assert_eq!(a["plan_sha256"], b["plan_sha256"]);

    w.put("checks/tests.toml", &test);
    w.put("checks/expected/out-1.stdout", "水\0\ne\u{301}\n");
    let pins = serde_json::json!({
        "test_plan_sha256": a["plan_sha256"],
        "source_sha256": a["tests"]["n0"]["result"]["source_sha256"],
        "dependency_lock_sha256": null,
    });
    let worker = w.cli(
        "project",
        Path::new("test"),
        &[
            "--case-worker",
            "--manifest",
            "Cerune.toml",
            "--tests",
            "checks/tests.toml",
            "--allow-read",
            ".",
            "n0",
            "hir",
            &pins.to_string(),
        ],
    );
    let observed: Value = serde_json::from_slice(&worker.stdout).unwrap();
    assert_eq!(observed["status"], "ERROR");
    assert!(observed["stdout_bytes"].is_null());
    assert!(
        observed["diagnostic"]
            .as_str()
            .unwrap()
            .contains("test plan changed")
    );
    let changed = plan(&w);
    assert_eq!(
        changed["tests"]["n0"]["expect"]["stdout"],
        "水\0\ne\u{301}\n"
    );
    let out = invoke(&w, &["--allow-read", "."]);
    assert!(!out.status.success());
    let c: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_ne!(a["plan_sha256"], c["plan_sha256"]);
    assert_eq!(c["tests"]["n0"]["result"]["first_difference"], 4);
}

#[test]
fn reject_non_fixture_paths_and_links_before_exposing_contents() {
    let w = setup();
    for path in [
        "../outside.stdout",
        "expected/../out.stdout",
        "expected/AUX.stdout",
        "expected/d/a.stdout",
        "expected/a.txt",
        "expected/a.stdout:stream",
        "expected/.stdout",
        "expected\\a.stdout",
    ] {
        w.put("checks/tests.toml", &suite(path, 1));
        reject(&w, "expected/<name>.stdout");
    }
    w.put("checks/tests.toml", &suite("expected/out.stdout", 1));
    reject(&w, "expected directory");
    let private = w.put("secret", "private fixture");
    let dir = w.0.join("checks/expected");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("out.stdout");
    reject(&w, "regular file");
    fs::hard_link(&private, &path).unwrap();
    reject(&w, "regular file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        fs::remove_file(&path).unwrap();
        symlink(&private, &path).unwrap();
        reject(&w, "regular file");
        fs::rename(&dir, w.0.join("real")).unwrap();
        symlink(w.0.join("real"), &dir).unwrap();
        reject(&w, "expected directory");
    }
}

#[test]
fn bound_both_the_file_and_the_expanded_test_plan() {
    let w = setup();
    let name = "expected/row.stdout";
    w.put("checks/tests.toml", &suite(name, 1));
    let file = w.put("checks/expected/row.stdout", "");
    assert_eq!(plan(&w)["tests"]["n0"]["expect"]["stdout"], "");
    fs::write(&file, [0xff]).unwrap();
    reject(&w, "UTF-8");
    fs::write(&file, vec![b'x'; 65_537]).unwrap();
    reject(&w, "65536");
    fs::write(&file, vec![b'x'; 65_536]).unwrap();
    w.put("checks/tests.toml", &suite(name, 16));
    assert_eq!(
        plan(&w)["tests"]["n15"]["expect"]["stdout"]
            .as_str()
            .unwrap()
            .len(),
        65_536
    );
    w.put("checks/tests.toml", &suite(name, 17));
    reject(&w, "1048576");
}
