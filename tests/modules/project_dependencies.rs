use super::Workspace;
use std::path::Path;

const MANIFEST: &str = include_str!("../../examples/project_dependencies/Cerune.toml");
const LIBRARY: &str =
    include_str!("../../examples/project_dependencies/packages/temperature/Cerune.toml");

fn check(w: &Workspace) -> std::process::Output {
    w.cli(
        "project",
        Path::new("check"),
        &["--manifest", "Cerune.toml", "--allow-read", "."],
    )
}

#[test]
fn plans_need_only_the_root_manifest_and_imports_require_named_public_targets() {
    let w = Workspace::new();
    w.put("Cerune.toml", MANIFEST);
    let out = w.cli(
        "project",
        Path::new("plan"),
        &["report", "--manifest", "Cerune.toml", "--json"],
    );
    assert!(out.status.success());
    let plan: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        plan["dependencies"]["units"]["path"],
        "packages/temperature"
    );
    w.put("packages/temperature/Cerune.toml", LIBRARY);
    w.put(
        "packages/temperature/src/degrees.ceru",
        "pub type Temperature { value: i64, } fn secret() -> i64 { return 1; }",
    );
    w.put("src/main.ceru", "import \"pkg:units::degrees\" as a; import \"pkg:same::degrees\" as b; fn show(t: a::Temperature) -> void { print(t.value); } fn main() -> void { show(b::Temperature { value: 68 }); }");
    w.put(
        "Cerune.toml",
        &format!("{MANIFEST}\n[dependencies.same]\npath = \"packages/temperature\"\n"),
    );
    let out = w.cli(
        "project",
        Path::new("run"),
        &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"68\n");
    for (module, reason) in [
        ("pkg:no::degrees", "undeclared dependency"),
        ("pkg:units::internal", "no library target"),
        ("pkg:units::../internal", "expected pkg:dependency::library"),
        (
            "../packages/temperature/src/degrees.ceru",
            "use pkg:dependency::library",
        ),
    ] {
        w.put(
            "src/main.ceru",
            &format!("import \"{module}\" as d; fn main() -> void {{}}"),
        );
        let out = check(&w);
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(reason),
            "{out:?}"
        );
    }
    w.put(
        "src/main.ceru",
        "import \"pkg:units::degrees\" as d; fn main() -> void { print(d::secret()); }",
    );
    let out = check(&w);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("private"));
    w.put(
        "Cerune.toml",
        &MANIFEST.replace("roots = [\"src\"]", "roots = [\".\"]"),
    );
    let out = check(&w);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("overlaps a source root"));
}

#[test]
fn missing_dependency_roots_and_entries_name_the_declaring_project() {
    let w = Workspace::new();
    w.put("Cerune.toml", MANIFEST);
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    let library = LIBRARY.replace(r#"roots = ["src"]"#, r#"roots = ["src", "tests"]"#);
    w.put(
        "packages/temperature/Cerune.toml",
        &format!("{library}\n[targets.check]\nkind = \"test\"\nentry = \"tests/demo.ceru\"\n"),
    );
    w.put(
        "packages/temperature/src/degrees.ceru",
        "pub fn fahrenheit(c: i64) -> i64 { return c * 9 / 5 + 32; } // private-source",
    );

    let missing = |expected: &str| {
        let out = check(&w);
        assert!(!out.status.success() && out.stdout.is_empty());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains(w.0.file_name().unwrap().to_str().unwrap()));
        assert!(!error.contains("private-source"));
    };
    missing(r#"project temperature, source root "tests""#);
    std::fs::create_dir(w.0.join("packages/temperature/tests")).unwrap();
    missing(r#"project temperature, target check, entry "tests/demo.ceru""#);

    // Registration requires the test file, but only the library is imported.
    w.put(
        "packages/temperature/tests/demo.ceru",
        "fn main() -> void {}",
    );
    let out = w.cli(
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
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let files = report["sources"]["report"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert!(files[1]["name"].as_str().unwrap().ends_with("degrees.ceru"));
}

#[test]
fn transitive_imports_use_the_declaring_projects_aliases() {
    let w = Workspace::new();
    w.put("Cerune.toml", MANIFEST);
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    w.put(
        "packages/temperature/Cerune.toml",
        &format!("{LIBRARY}\n[dependencies.math]\npath = \"math\"\npackage = \"math\"\nversion = \"1.0.0\"\n"),
    );
    w.put("packages/temperature/src/degrees.ceru", "import \"pkg:math::degrees\" as m; pub fn fahrenheit(c: i64) -> i64 { return m::convert(c); }");
    w.put(
        "packages/temperature/math/Cerune.toml",
        &LIBRARY.replace("temperature", "math"),
    );
    w.put(
        "packages/temperature/math/src/degrees.ceru",
        "pub fn convert(c: i64) -> i64 { return c * 9 / 5 + 32; }",
    );
    let out = w.cli(
        "project",
        Path::new("run"),
        &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, b"68\n");
    w.put(
        "src/main.ceru",
        "import \"pkg:math::degrees\" as m; fn main() -> void {}",
    );
    let out = check(&w);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("undeclared dependency math"));
    w.put(
        "packages/temperature/math/Cerune.toml",
        &LIBRARY
            .replace("temperature", "math")
            .replace("1.0.0", "2.0.0"),
    );
    let mismatch = check(&w);
    assert!(!mismatch.status.success());
    assert!(
        String::from_utf8_lossy(&mismatch.stderr).contains("project temperature dependency math"),
        "{mismatch:?}"
    );
}

#[test]
fn every_alias_checks_its_requested_package_and_exact_version_before_locking() {
    let w = Workspace::new();
    let pinned = include_str!("../../examples/project_dependencies/Cerune.locked.toml");
    w.put("Cerune.toml", pinned);
    let plan = w.cli(
        "project",
        Path::new("plan"),
        &["report", "--manifest", "Cerune.toml", "--json"],
    );
    assert!(plan.status.success());
    let plan: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(plan["dependencies"]["units"]["package"], "temperature");
    assert_eq!(plan["dependencies"]["units"]["version"], "1.0.0");
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    let lock = || {
        w.cli(
            "project",
            Path::new("lock"),
            &[
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "-o",
                "candidate.lock",
            ],
        )
    };
    for (manifest, library, reason) in [
        (
            pinned.to_owned(),
            LIBRARY.replace("temperature", "weather"),
            "requires package \"temperature\", found \"weather\"",
        ),
        (
            pinned.to_owned(),
            LIBRARY.replace("1.0.0", "1.0.1"),
            "requires version \"1.0.0\", found \"1.0.1\"",
        ),
        (
            pinned.to_owned(),
            LIBRARY
                .lines()
                .filter(|s| !s.starts_with("version"))
                .collect::<Vec<_>>()
                .join("\n"),
            "found no declared version",
        ),
        (
            format!("{pinned}\n[dependencies.second]\npath='packages/temperature'\nversion='1.0'"),
            LIBRARY.to_owned(),
            "dependency second at packages",
        ),
    ] {
        w.put("Cerune.toml", &manifest);
        w.put("packages/temperature/Cerune.toml", &library);
        w.put(
            "packages/temperature/src/degrees.ceru",
            "pub fn fahrenheit(c: i64) -> i64 { return c; }",
        );
        let out = lock();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(reason),
            "{out:?}"
        );
        assert!(!w.0.join("candidate.lock").exists());
    }
}

#[test]
fn run_checks_the_reviewed_lock_even_when_sources_are_unchanged() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        include_str!("../../examples/project_dependencies/Cerune.locked.toml"),
    );
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    w.put("packages/temperature/Cerune.toml", LIBRARY);
    w.put(
        "packages/temperature/src/degrees.ceru",
        "pub fn fahrenheit(c:i64)->i64 { return c * 9 / 5 + 32; }",
    );
    assert!(
        w.cli(
            "project",
            Path::new("lock"),
            &[
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "-o",
                "Cerune.lock"
            ]
        )
        .status
        .success()
    );
    let checked = w.cli(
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
    assert!(checked.status.success(), "{checked:?}");
    let inventory: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
    let target = &inventory["sources"]["report"];
    let source = target["source_sha256"].as_str().unwrap();
    let pin = target["dependency_lock_sha256"].as_str().unwrap();
    let flag = "--dependency-lock-sha256";
    let run = |route, options: &[&str]| {
        let mut args = vec![
            "report",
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
    for bad in [&[flag, "invalid"][..], &[flag, pin, flag, pin]] {
        let out = run("hir", bad);
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(flag));
    }
    let both = ["--source-sha256", source, flag, pin];
    let routes = ["hir", "mir", "ssa", "vm"];
    for route in routes {
        let out = run(route, &both);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"68\n");
    }
    let lock = std::fs::read_to_string(w.0.join("Cerune.lock")).unwrap();
    w.put("Cerune.lock", &format!("{lock}\n"));
    assert_eq!(run("hir", &["--source-sha256", source]).stdout, b"68\n");
    for route in routes {
        let out = run(route, &both);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("dependency lock SHA-256 mismatch"));
    }
    w.put("Cerune.toml", MANIFEST);
    let unlocked = run("hir", &[flag, pin]);
    assert!(!unlocked.status.success() && unlocked.stdout.is_empty());
    assert!(String::from_utf8_lossy(&unlocked.stderr).contains("lock-dependencies = true"));
}

#[test]
fn locked_library_checks_source_bytes_imports_and_package_declarations() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        &MANIFEST.replace("[project]", "[project]\nlock-dependencies = true"),
    );
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    w.put("packages/temperature/Cerune.toml", LIBRARY);
    let degrees =
        "import \"scale.ceru\" as s; pub fn fahrenheit(c: i64) -> i64 { return s::f(c); }";
    let scale = "pub fn f(c: i64) -> i64 { return c * 9 / 5 + 32; }";
    w.put("packages/temperature/src/degrees.ceru", degrees);
    w.put("packages/temperature/src/scale.ceru", scale);
    let run = || {
        w.cli(
            "project",
            Path::new("run"),
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    let lock = |dest| {
        w.cli(
            "project",
            Path::new("lock"),
            &["--manifest", "Cerune.toml", "--allow-read", ".", "-o", dest],
        )
    };
    let missing = run();
    assert!(!missing.status.success() && missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("Cerune.lock"));
    assert!(lock("Cerune.lock").status.success());
    let saved = std::fs::read(w.0.join("Cerune.lock")).unwrap();
    assert!(lock("second.lock").status.success());
    assert_eq!(saved, std::fs::read(w.0.join("second.lock")).unwrap());
    assert!(!lock("Cerune.lock").status.success());
    let record: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(record["dependencies"]["units"], "packages/temperature");
    assert_eq!(
        record["imports"]["packages/temperature/src/degrees.ceru"]["scale.ceru"],
        "packages/temperature/src/scale.ceru"
    );
    assert_eq!(record["sources"].as_object().unwrap().len(), 2);
    assert_eq!(run().stdout, b"68\n");
    w.put("packages/temperature/src/scale.ceru", &format!("{scale}\n"));
    let stale = run();
    assert!(!stale.status.success() && stale.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&stale.stderr)
            .contains("Cerune.lock mismatch in sources: packages/temperature/src/scale.ceru")
    );
    assert_eq!(saved, std::fs::read(w.0.join("Cerune.lock")).unwrap());
    w.put("packages/temperature/src/scale.ceru", scale);
    w.put(
        "packages/temperature/Cerune.toml",
        &LIBRARY.replace("1.0.0", "2.0.0"),
    );
    let stale = check(&w);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("Cerune.lock mismatch in packages"));
    w.put("packages/temperature/Cerune.toml", LIBRARY);
    w.put("src/main.ceru", "fn main() -> void { print(42); }");
    assert_eq!(run().stdout, b"42\n");
    w.put("Cerune.lock", "{}");
    assert!(!check(&w).status.success());
    w.put("Cerune.lock", "invalid JSON");
    assert!(String::from_utf8_lossy(&check(&w).stderr).contains("invalid JSON"));
}
