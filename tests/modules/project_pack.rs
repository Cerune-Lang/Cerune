use super::Workspace;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Output};

const LIB: &str =
    include_str!("../../examples/project_dependencies/packages/temperature/Cerune.toml");
const APP: &str = include_str!("../../examples/project_dependencies/Cerune.toml");

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn project(w: &Workspace, command: &str, args: &[&str]) -> Output {
    w.cli("project", Path::new(command), args)
}

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn failure(out: Output, reason: &str) {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(reason),
        "expected {reason:?}, got {out:?}"
    );
}

fn pack(w: &Workspace, output: &str) -> Output {
    project(
        w,
        "pack",
        &[
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "-o",
            output,
        ],
    )
}

#[test]
fn public_libraries_and_transitive_sources_travel_together() {
    let author = Workspace::new();
    author.put(
        "Cerune.toml",
        &format!("{LIB}\n[dependencies.scale]\npath='units'\n"),
    );
    author.put("src/degrees.ceru", "import \"pkg:scale::degrees\" as s; pub type Temperature { value: i64, } pub fn temp(c: i64) -> Temperature { return Temperature {value: s::convert(c)}; }");
    author.put("units/Cerune.toml", &LIB.replace("temperature", "scale"));
    author.put("units/src/degrees.ceru", "import \"inner.ceru\" as inner; pub fn convert(c: i64) -> i64 { return inner::convert(c); }");
    author.put(
        "units/src/inner.ceru",
        "pub fn convert(c: i64) -> i64 { return c * 9 / 5 + 32; }\r\n",
    );
    author.put("src/unpublished.ceru", "this file is not a library input");
    let receipt = ok(pack(&author, "first.cerupkg"));
    let archive = fs::read(author.0.join("first.cerupkg")).unwrap();
    let hash = sha256(&archive);
    assert_eq!(receipt.trim_end(), format!("{hash}  first.cerupkg"));
    failure(
        pack(&author, "first.cerupkg"),
        "could not save new source package",
    );
    author.put("src/unpublished.ceru", "different private file");
    ok(pack(&author, "second.cerupkg"));
    assert_eq!(fs::read(author.0.join("second.cerupkg")).unwrap(), archive);
    let body: Value = serde_json::from_slice(&archive).unwrap();
    assert_eq!(body["sources"].as_object().unwrap().len(), 3);
    assert_eq!(
        body["imports"]["src/degrees.ceru"]["pkg:scale::degrees"],
        "units/src/degrees.ceru"
    );
    drop(author);

    let app = Workspace::new();
    fs::write(app.0.join("distribution.cerupkg"), &archive).unwrap();
    fs::write(app.0.join("copy.cerupkg"), &archive).unwrap();
    let manifest = APP.replace("name = \"weather\"", "name = \"weather\"\nlock-dependencies = true")
        .replace("path = \"packages/temperature\"", &format!("path='distribution.cerupkg'\nsha256='{hash}'\npackage='temperature'\nversion='1.0.0'"));
    let both = format!("{manifest}\n[dependencies.copy]\npath='copy.cerupkg'\nsha256='{hash}'\n");
    app.put("Cerune.toml", &both);
    app.put("src/main.ceru", "import \"pkg:units::degrees\" as a; import \"pkg:copy::degrees\" as b; fn show(t: a::Temperature) -> void { print(t.value); } fn main() -> void { show(b::temp(20)); }");
    app.put(
        "Cerune.test.toml",
        include_str!("../../examples/project_dependencies/Cerune.test.toml"),
    );
    ok(project(
        &app,
        "lock",
        &[
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "-o",
            "Cerune.lock",
        ],
    ));
    let lock: Value =
        serde_json::from_slice(&fs::read(app.0.join("Cerune.lock")).unwrap()).unwrap();
    assert_eq!(lock["dependencies"]["units"], lock["dependencies"]["copy"]);
    let base = lock["dependencies"]["units"].as_str().unwrap();
    assert_eq!(lock["source_packages"][base], hash);
    assert_eq!(lock["sources"].as_object().unwrap().len(), 3);
    let run = || {
        project(
            &app,
            "run",
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    assert_eq!(ok(run()), "68\n");
    ok(project(
        &app,
        "test",
        &[
            "--manifest",
            "Cerune.toml",
            "--tests",
            "Cerune.test.toml",
            "--allow-read",
            ".",
        ],
    ));
    app.put(
        "src/main.ceru",
        "import \"pkg:units::inner\" as d; fn main() -> void {}",
    );
    failure(run(), "no library target inner");
    let mut reformatted = archive.clone();
    reformatted.push(b'\n');
    fs::write(app.0.join("distribution.cerupkg"), &reformatted).unwrap();
    failure(run(), "source package SHA-256 mismatch");
    fs::write(app.0.join("copy.cerupkg"), &reformatted).unwrap();
    app.put("Cerune.toml", &both.replace(&hash, &sha256(&reformatted)));
    failure(run(), "Cerune.lock mismatch in source_packages");
    fs::write(app.0.join("distribution.cerupkg"), &archive).unwrap();
    app.put(
        "Cerune.toml",
        &manifest.replace("version='1.0.0'", "version='2.0'"),
    );
    failure(run(), "requires version");
    app.put("Cerune.toml", &manifest);
    app.put("distribution.cerupkg", "unparseable changed bytes");
    failure(run(), "source package SHA-256 mismatch");
}

#[test]
fn checked_package_metadata_and_imports_only_reference_embedded_sources() {
    let w = Workspace::new();
    w.put("Cerune.toml", LIB);
    w.put("src/degrees.ceru", "pub fn result() -> i64 { return 1; }");
    ok(pack(&w, "original"));
    let original: Value = serde_json::from_slice(&fs::read(w.0.join("original")).unwrap()).unwrap();
    w.put("src/main.ceru", "fn main() -> void {}");
    for (section, value, reason) in [
        (
            "imports",
            serde_json::json!({"src/degrees.ceru":{"secret.ceru":"../secret.ceru"}}),
            "import points outside",
        ),
        (
            "sources",
            serde_json::json!({"../secret.ceru":"secret"}),
            "invalid source package file name",
        ),
        (
            "libraries",
            serde_json::json!({"degrees":"absent.ceru"}),
            "invalid source package library entry",
        ),
    ] {
        let mut bad = original.clone();
        bad[section] = value;
        let bytes = serde_json::to_vec(&bad).unwrap();
        let hash = sha256(&bytes);
        fs::write(w.0.join("package"), bytes).unwrap();
        w.put(
            "Cerune.toml",
            &APP.replace(
                "path = \"packages/temperature\"",
                &format!("path='package'\nsha256='{hash}'"),
            ),
        );
        failure(
            project(
                &w,
                "check",
                &["--manifest", "Cerune.toml", "--allow-read", "."],
            ),
            reason,
        );
    }
    w.put(
        "Cerune.toml",
        &APP.replace(
            "path = \"packages/temperature\"",
            "path='package'\nsha256='invalid'",
        ),
    );
    failure(
        project(&w, "list", &["--manifest", "Cerune.toml"]),
        "SHA-256",
    );
    w.put(
        "Cerune.toml",
        &APP.replace("\r\n", "\n")
            .replace("[dependencies.units]\npath = \"packages/temperature\"", ""),
    );
    failure(pack(&w, "app-only"), "requires a library target");
    assert!(!w.0.join("app-only").exists());
}
