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
fn pack_checks_the_authors_spelling_before_creating_an_archive() {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        &format!("{LIB}\n[syntax]\nlet=\"required\"\n"),
    );
    w.put(
        "src/degrees.ceru",
        "pub fn read() -> i64 { n: = 2; return n; }",
    );
    failure(pack(&w, "degrees.json"), "project requires 'let'");
    assert!(!w.0.join("degrees.json").exists());
    w.put(
        "src/degrees.ceru",
        "pub fn read() -> i64 { let n: = 2; return n; }",
    );
    ok(pack(&w, "degrees.json"));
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
    let graph = super::project_graph::graph(&app, "report");
    assert_eq!(graph["packages"][base]["archive_sha256"], hash);
    assert_eq!(graph["packages"]["."]["dependencies"], lock["dependencies"]);
    assert_eq!(graph["imports"][0]["to"], graph["imports"][1]["to"]);
    assert_eq!(
        graph["packages"][base]["source_ids"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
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

fn pack_temperature(
    author: &Workspace,
    consumer: &Workspace,
    version: &str,
    file: &str,
    result: i64,
) {
    author.put("Cerune.toml", &LIB.replace("1.0.0", version));
    author.put(
        "src/degrees.ceru",
        &format!("pub fn fahrenheit(c: i64) -> i64 {{ return c + {result}; }}"),
    );
    ok(pack(author, file));
    fs::copy(author.0.join(file), consumer.0.join(file)).unwrap();
}

#[test]
fn catalog_selects_semantic_versions_and_lock_replays_the_reviewed_release() {
    let author = Workspace::new();
    let app = Workspace::new();
    let manifest = include_str!("../../examples/project_dependencies/Cerune.catalog.toml");
    app.put("Cerune.toml", manifest);
    app.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    let listing = ok(project(
        &app,
        "list",
        &["--manifest", "Cerune.toml", "--json"],
    ));
    assert_eq!(
        serde_json::from_str::<Value>(&listing).unwrap()["dependencies"]["units"]["require"],
        "^1.0"
    );
    for (version, file, result) in [
        ("1.2.0", "first.cerupkg", 2),
        ("2.0.0", "major.cerupkg", 200),
        ("1.11.0-beta.1", "preview.cerupkg", 110),
        ("1.10.0", "stable.cerupkg", 48),
    ] {
        pack_temperature(&author, &app, version, file, result);
    }
    let publish = |out: &str, files: &[&str]| {
        let mut args = vec!["--allow-read", ".", "-o", out];
        args.extend_from_slice(files);
        project(&app, "catalog", &args)
    };
    let files = [
        "first.cerupkg",
        "major.cerupkg",
        "preview.cerupkg",
        "stable.cerupkg",
    ];
    let index = "temperature-catalog.json";
    ok(publish(index, &files));
    let published = fs::read(app.0.join(index)).unwrap();
    let mut reversed = files;
    reversed.reverse();
    ok(publish("reversed.json", &reversed));
    assert_eq!(fs::read(app.0.join("reversed.json")).unwrap(), published);
    failure(publish(index, &files), "could not save new package catalog");
    let run = || {
        project(
            &app,
            "run",
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    let lock = |out: &str| {
        project(
            &app,
            "lock",
            &["--manifest", "Cerune.toml", "--allow-read", ".", "-o", out],
        )
    };
    assert_eq!(ok(run()), "68\n");
    app.put(
        "Cerune.toml",
        &manifest.replace("^1.0", ">=1.11.0-beta.1, <1.11.0"),
    );
    assert_eq!(ok(run()), "130\n");
    let locked = manifest.replace(
        "name = \"weather\"",
        "name = \"weather\"\nlock-dependencies = true",
    );
    app.put("Cerune.toml", &locked);
    ok(lock("Cerune.lock"));
    let first = fs::read(app.0.join("Cerune.lock")).unwrap();
    let evidence: Value = serde_json::from_slice(&first).unwrap();
    let pin = &evidence["catalog_selections"]["units"];
    assert_eq!(pin["catalog"], index);
    assert_eq!(pin["require"], "^1.0");
    assert_eq!(pin["release"]["version"], "1.10.0");
    assert_eq!(
        pin["release"]["sha256"],
        sha256(&fs::read(app.0.join("stable.cerupkg")).unwrap())
    );

    pack_temperature(&author, &app, "1.12.1", "new.cerupkg", 100);
    fs::remove_file(app.0.join(index)).unwrap();
    let inspect = |flag| lock_command(&app, &[flag, "--json"]);
    let verified: Value = serde_json::from_str(&ok(inspect("--check"))).unwrap();
    assert_eq!(verified["locked_sha256"], sha256(&first));
    assert!(!inspect("--diff").status.success());
    assert_eq!(ok(run()), "68\n");
    ok(publish(index, &["new.cerupkg"]));
    let preview: Value = serde_json::from_str(&ok(inspect("--diff"))).unwrap();
    let changed = preview["changes"].as_array().unwrap();
    let updated = changed
        .iter()
        .find(|c| c["section"] == "catalog_selections" && c["key"] == "units")
        .unwrap();
    assert_eq!(updated["old_version"], "1.10.0");
    assert_eq!(updated["new_version"], "1.12.1");
    assert!(
        changed
            .iter()
            .any(|c| c["section"] == "source_packages" && c["action"] == "removed")
    );
    assert!(
        changed
            .iter()
            .any(|c| c["section"] == "source_packages" && c["action"] == "added")
    );
    assert_eq!(ok(run()), "68\n");
    ok(lock("candidate.lock"));
    assert_eq!(
        preview["candidate_sha256"],
        sha256(&fs::read(app.0.join("candidate.lock")).unwrap())
    );
    assert_eq!(first, fs::read(app.0.join("Cerune.lock")).unwrap());
    app.put("Cerune.toml", &locked.replace("^1.0", "^2"));
    failure(run(), "differs from declaration");
    app.put("Cerune.toml", &locked);
    fs::copy(app.0.join("candidate.lock"), app.0.join("Cerune.lock")).unwrap();
    assert_eq!(ok(run()), "120\n");
    app.put("new.cerupkg", "changed");
    failure(run(), "SHA-256 mismatch");
}

#[test]
fn catalog_rejects_ambiguous_releases_and_checks_archive_identity() {
    let author = Workspace::new();
    let app = Workspace::new();
    let manifest = include_str!("../../examples/project_dependencies/Cerune.catalog.toml");
    app.put("Cerune.toml", manifest);
    app.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    for (file, version) in [("a.pkg", "1.0.0+linux"), ("b.pkg", "1.0.0+windows")] {
        pack_temperature(&author, &app, version, file, 48);
    }
    let publish = |files: &[&str]| {
        let mut args = vec!["--allow-read", ".", "-o", "temperature-catalog.json"];
        args.extend_from_slice(files);
        project(&app, "catalog", &args)
    };
    failure(publish(&["a.pkg", "b.pkg"]), "ambiguous catalog release");
    assert!(!app.0.join("temperature-catalog.json").exists());
    ok(publish(&["a.pkg"]));
    let path = app.0.join("temperature-catalog.json");
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let run = || {
        project(
            &app,
            "run",
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    for (field, value, reason) in [
        ("version", "1.0.1", "requires version"),
        ("version", "3.0.0", "no catalog release"),
        ("file", "../a.pkg", "invalid catalog release"),
        ("sha256", "abc", "invalid catalog release"),
    ] {
        let mut edited = original.clone();
        edited["releases"][0][field] = value.into();
        fs::write(&path, serde_json::to_vec(&edited).unwrap()).unwrap();
        failure(run(), reason);
    }
    let mut edited = original;
    edited["releases"][0]["package"] = "wrong".into();
    fs::write(&path, serde_json::to_vec(&edited).unwrap()).unwrap();
    app.put(
        "Cerune.toml",
        &manifest.replace("package = \"temperature\"", "package = \"wrong\""),
    );
    failure(run(), "requires package");
    for decl in [
        "require = \"banana\"",
        "require = \"^1\"\npath = \"a.pkg\"",
        "version = \"1.0.0\"",
    ] {
        app.put("Cerune.toml", &manifest.replace("require = \"^1.0\"", decl));
        failure(
            project(&app, "list", &["--manifest", "Cerune.toml"]),
            "valid version requirement",
        );
    }
}

#[test]
fn nested_project_catalogs_use_their_declaring_directory_and_alias() {
    let app = Workspace::new();
    let author = Workspace::new();
    let wrapper = Workspace::new();
    pack_temperature(&author, &wrapper, "1.2.3", "source.pkg", 48);
    ok(project(
        &wrapper,
        "catalog",
        &["--allow-read", ".", "-o", "index.json", "source.pkg"],
    ));
    let wrap = format!(
        "{LIB}\n[dependencies.units]\ncatalog='vendor/index.json'\npackage='temperature'\nrequire='~1.2'\n"
    );
    app.put("packages/temperature/Cerune.toml", &wrap);
    app.put("packages/temperature/src/degrees.ceru","import \"pkg:units::degrees\" as m; pub fn fahrenheit(c:i64)->i64{return m::fahrenheit(c);}");
    app.put(
        "Cerune.toml",
        &APP.replace(
            "name = \"weather\"",
            "name = \"weather\"\nlock-dependencies = true",
        ),
    );
    app.put(
        "src/main.ceru",
        include_str!("../../examples/project_dependencies/src/main.ceru"),
    );
    let vendor = app.0.join("packages/temperature/vendor");
    fs::create_dir(&vendor).unwrap();
    for file in ["source.pkg", "index.json"] {
        fs::copy(wrapper.0.join(file), vendor.join(file)).unwrap();
    }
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
    let locked: Value =
        serde_json::from_slice(&fs::read(app.0.join("Cerune.lock")).unwrap()).unwrap();
    assert_eq!(
        locked["catalog_selections"]["packages/temperature/units"]["release"]["version"],
        "1.2.3"
    );
    fs::remove_file(vendor.join("index.json")).unwrap();
    assert_eq!(
        ok(project(
            &app,
            "run",
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."]
        )),
        "68\n"
    );
}

#[test]
fn catalog_chooses_one_version_across_the_root_and_a_dependency() {
    let author = Workspace::new();
    let packages = Workspace::new();
    let app = Workspace::new();
    for (version, name, result) in [
        ("1.2.3", "compatible.pkg", 48),
        ("1.2.0", "older.pkg", 2),
        ("1.8.0", "latest.pkg", 80),
    ] {
        pack_temperature(&author, &packages, version, name, result);
    }
    ok(project(
        &packages,
        "catalog",
        &[
            "--allow-read",
            ".",
            "-o",
            "index.json",
            "latest.pkg",
            "compatible.pkg",
            "older.pkg",
        ],
    ));
    let vendor = app.0.join("packages/temperature/vendor");
    fs::create_dir_all(&vendor).unwrap();
    for name in ["index.json", "compatible.pkg", "older.pkg", "latest.pkg"] {
        fs::copy(packages.0.join(name), vendor.join(name)).unwrap();
    }
    let wrapper = format!(
        "{LIB}\n[dependencies.inner]\ncatalog='vendor/index.json'\npackage='temperature'\nrequire='~1.2'\n"
    );
    app.put("packages/temperature/Cerune.toml", &wrapper);
    app.put("packages/temperature/src/degrees.ceru","import \"pkg:inner::degrees\" as lib; pub fn fahrenheit(c:i64)->i64{return lib::fahrenheit(c);}");
    let root = format!(
        "{APP}\n[dependencies.direct]\ncatalog='packages/temperature/vendor/index.json'\npackage='temperature'\nrequire='^1'\n"
    );
    app.put("Cerune.toml", &root);
    app.put("src/main.ceru","import \"pkg:units::degrees\" as indirect; import \"pkg:direct::degrees\" as direct; fn main()->void{print(indirect::fahrenheit(20));print(direct::fahrenheit(20));}");
    let run = || {
        project(
            &app,
            "run",
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    let lock = |file: &str| {
        project(
            &app,
            "lock",
            &["--manifest", "Cerune.toml", "--allow-read", ".", "-o", file],
        )
    };
    assert_eq!(ok(run()), "68\n68\n");
    let locked = root.replace(
        "name = \"weather\"",
        "name = \"weather\"\nlock-dependencies = true",
    );
    app.put("Cerune.toml", &locked);
    ok(lock("Cerune.lock"));
    let record = fs::read(app.0.join("Cerune.lock")).unwrap();
    let mut data: Value = serde_json::from_slice(&record).unwrap();
    let inner = "packages/temperature/inner";
    assert_eq!(
        data["catalog_selections"]["direct"]["release"],
        data["catalog_selections"][inner]["release"]
    );
    assert_eq!(
        data["catalog_selections"][inner]["release"]["version"],
        "1.2.3"
    );
    fs::remove_file(vendor.join("index.json")).unwrap();
    let graph = super::project_graph::graph(&app, "report");
    assert_eq!(graph["catalog_selections"], data["catalog_selections"]);
    assert_eq!(
        graph["packages"]["."]["dependencies"]["direct"],
        graph["packages"]["packages/temperature"]["dependencies"]["inner"]
    );
    assert_eq!(ok(run()), "68\n68\n");
    let catalog: Value =
        serde_json::from_slice(&fs::read(packages.0.join("index.json")).unwrap()).unwrap();
    let latest = catalog["releases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|release| release["file"] == "latest.pkg")
        .unwrap();
    data["catalog_selections"]["direct"]["release"] = latest.clone();
    fs::write(
        app.0.join("Cerune.lock"),
        serde_json::to_vec(&data).unwrap(),
    )
    .unwrap();
    failure(run(), "conflicting locked releases of temperature");
    fs::write(app.0.join("Cerune.lock"), &record).unwrap();
    fs::copy(packages.0.join("index.json"), vendor.join("index.json")).unwrap();
    app.put(
        "Cerune.toml",
        &root.replace("require='^1'", "require='~1.8'"),
    );
    let mismatch = lock("bad.lock");
    let message = String::from_utf8_lossy(&mismatch.stderr);
    for text in [
        "temperature",
        "index.json",
        "direct requires ~1.8",
        "packages/temperature/inner requires ~1.2",
    ] {
        assert!(message.contains(text), "{message}");
    }
    assert!(
        !mismatch.status.success()
            && mismatch.stdout.is_empty()
            && !app.0.join("bad.lock").exists()
    );
    assert_eq!(record, fs::read(app.0.join("Cerune.lock")).unwrap());

    // Independent catalog paths can publish distinct versions under the same name.
    fs::copy(vendor.join("index.json"), app.0.join("alternate.json")).unwrap();
    fs::copy(vendor.join("latest.pkg"), app.0.join("latest.pkg")).unwrap();
    app.put(
        "Cerune.toml",
        &root.replace("packages/temperature/vendor/index.json", "alternate.json"),
    );
    assert_eq!(ok(run()), "68\n100\n");
}

#[test]
#[ignore = "requires Node.js, curl, OpenSSL and a native Clang linker on x64 Windows/Linux"]
fn project_fetches_from_https_then_runs_the_locked_application_offline() {
    let tool = |name: &str| {
        std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
            .find(|path| path.is_file())
            .unwrap_or_else(|| panic!("missing {name} executable"))
    };
    let scratch = tempfile::tempdir().unwrap();
    let result = std::process::Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/modules/registry_https.cjs"))
        .arg(env!("CARGO_BIN_EXE_cerune"))
        .arg(tool("curl"))
        .arg(scratch.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    {
        use std::process::Command;
        let target = if cfg!(windows) {
            "x86_64-pc-windows-msvc"
        } else {
            "x86_64-unknown-linux-gnu"
        };
        let linker = std::env::var_os("CERUNE_TEST_ASM_CLANG")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| tool("clang"));
        ok(Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(scratch.path())
            .args([
                "project",
                "build",
                "native",
                "report",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--target",
                target,
                "--linker",
            ])
            .arg(linker)
            .args(["-o", "built"])
            .output()
            .unwrap());
        let exe = scratch
            .path()
            .join("built")
            .join(format!("program{}", std::env::consts::EXE_SUFFIX));
        assert_eq!(ok(Command::new(exe).output().unwrap()), "68\n");
    }
}

fn lock_command(w: &Workspace, options: &[&str]) -> Output {
    let mut args = vec!["--manifest", "Cerune.toml", "--allow-read", "."];
    args.extend_from_slice(options);
    project(w, "lock", &args)
}

fn weather_project() -> Workspace {
    let w = Workspace::new();
    w.put(
        "Cerune.toml",
        &APP.replace("[project]", "[project]\nlock-dependencies = true"),
    );
    w.put("packages/temperature/Cerune.toml", LIB);
    w.put(
        "packages/temperature/src/degrees.ceru",
        "pub fn f() -> i64 { return 1; }",
    );
    w
}

#[test]
fn checking_a_pin_and_previewing_its_replacement_are_read_only() {
    let w = weather_project();
    let manifest = w.0.join("Cerune.toml");
    w.put("src/main.ceru", "this application is still being edited");
    let lib = "packages/temperature/src/degrees.ceru";
    let inspect = |mode| lock_command(&w, &[mode, "--json"]);
    let write = |dest| lock_command(&w, &["-o", dest]);
    for mode in ["--check", "--diff"] {
        failure(inspect(mode), "Cerune.lock");
    }
    ok(write("Cerune.lock"));
    let lock = w.0.join("Cerune.lock");
    let original = fs::read(&lock).unwrap();
    let sha = sha256(&original);
    let verified: Value = serde_json::from_str(&ok(inspect("--check"))).unwrap();
    assert_eq!(verified["schema"], "cerune-dependency-lock-check-v1");
    assert_eq!(verified["locked_sha256"], sha);
    let diff = || -> Value { serde_json::from_str(&ok(inspect("--diff"))).unwrap() };
    let no_change = diff();
    assert_eq!(no_change["schema"], "cerune-dependency-lock-diff-v1");
    assert_eq!(no_change["changes"], serde_json::json!([]));
    assert_eq!(no_change["locked_sha256"], sha);
    assert_eq!(no_change["candidate_sha256"], sha);
    let formatted = format!("{}\n", std::str::from_utf8(&original).unwrap());
    w.put("Cerune.lock", &formatted);
    let text = diff();
    assert_eq!(text["changes"], serde_json::json!([]));
    assert_eq!(text["locked_sha256"], sha256(formatted.as_bytes()));
    assert_eq!(text["candidate_sha256"], sha);
    fs::write(&lock, &original).unwrap();

    w.put(
        lib,
        "import \"base.ceru\" as b; pub fn f() -> i64 { return b::value(); }",
    );
    w.put(
        "packages/temperature/src/base.ceru",
        "pub fn value() -> i64 { return 2; }",
    );
    failure(inspect("--check"), "Cerune.lock mismatch in sources");
    let candidate = diff();
    let changes: Vec<_> = candidate["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| {
            (
                change["section"].as_str().unwrap(),
                change["key"].as_str().unwrap(),
                change["action"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        changes,
        [
            ("sources", "packages/temperature/src/base.ceru", "added"),
            ("sources", lib, "changed"),
            ("imports", lib, "added"),
        ]
    );
    assert_eq!(
        serde_json::to_value(cerune_lang::project::dependency_lock_diff(&manifest, &w.0).unwrap())
            .unwrap(),
        candidate
    );
    ok(write("review.lock"));
    assert_eq!(
        candidate["candidate_sha256"],
        sha256(&fs::read(w.0.join("review.lock")).unwrap())
    );
    assert_eq!(fs::read(&lock).unwrap(), original);

    for mode in ["--check", "--diff"] {
        failure(
            project(
                &w,
                "lock",
                &["--manifest", "Cerune.toml", "--allow-read", "src", mode],
            ),
            "--allow-read",
        );
        failure(lock_command(&w, &[mode, "-o", "unexpected"]), "usage");
    }
    assert!(!w.0.join("unexpected").exists());
    w.put("Cerune.toml", APP);
    failure(inspect("--check"), "lock-dependencies = true");
}

#[test]
fn duplicate_keys_in_a_lock_are_rejected_even_when_the_last_value_matches() {
    let w = weather_project();
    w.put("src/main.ceru", "fn main() -> void { print(99); }");
    ok(lock_command(&w, &["-o", "Cerune.lock"]));
    let original = fs::read_to_string(w.0.join("Cerune.lock")).unwrap();
    for (key, escaped) in [
        ("schema", "schema"),
        ("units", r"un\u0069ts"),
        ("libraries", r"librar\u0069es"),
    ] {
        let changed = original.replacen(
            &format!("\"{key}\":"),
            &format!(r#""{escaped}":"private","{key}":"#),
            1,
        );
        assert_ne!(changed, original);
        w.put("Cerune.lock", &changed);
        for out in [
            project(
                &w,
                "run",
                &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
            ),
            lock_command(&w, &["--check"]),
            lock_command(&w, &["--diff"]),
        ] {
            assert!(!String::from_utf8_lossy(&out.stderr).contains("private"));
            failure(out, "unique keys");
        }
    }
}
