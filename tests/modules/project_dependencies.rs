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
fn transitive_imports_use_the_declaring_projects_aliases() {
    let w = Workspace::new();
    w.put("Cerune.toml", MANIFEST);
    w.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    w.put(
        "packages/temperature/Cerune.toml",
        &format!("{LIBRARY}\n[dependencies.math]\npath = \"math\"\n"),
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
}
