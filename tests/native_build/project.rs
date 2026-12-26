use super::*;
use serde_json::Value;

fn project_build(root: &Path, app: &str, mode: &[&str], linker: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
    cmd.current_dir(root)
        .args([
            "project",
            "build",
            "native",
            app,
            "--manifest",
            "Cerune.toml",
        ])
        .args(mode)
        .args(["--target", target(), "--linker"])
        .arg(linker)
        .args(["-o", "built", "--call-depth-limit", "48"]);
    cmd
}

#[test]
fn project_build_plan_reads_only_the_named_manifest() {
    let scratch = Scratch::new();
    fs::write(
        scratch.0.join("Cerune.toml"),
        include_bytes!("../../examples/project/Cerune.toml"),
    )
    .unwrap();
    let missing = Path::new("absent-clang");
    let preview = output(
        &mut project_build(&scratch.0, "count", &["--plan"], missing),
        &scratch.0,
    );
    success(&preview);
    let plan: Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert_eq!(plan["entry"], "src/main.ceru");
    assert_eq!(plan["route"], "native");
    assert_eq!(plan["target"], target());
    assert_eq!(plan["linker"], "absent-clang");
    assert_eq!(plan["output"], "built");
    assert_eq!(plan["call_depth_limit"], 48);
    let pin = "b".repeat(64);
    let pinned = output(
        &mut project_build(
            &scratch.0,
            "count",
            &["--profile", "inspect", "--source-sha256", &pin, "--plan"],
            missing,
        ),
        &scratch.0,
    );
    success(&pinned);
    let preview: Value = serde_json::from_slice(&pinned.stdout).unwrap();
    assert_eq!(preview["expected_source_sha256"], pin);
    assert!(preview.get("source_sha256").is_none());
    assert!(plan.get("expected_source_sha256").is_none());
    for options in [
        &["--source-sha256", "invalid", "--plan"][..],
        &["--source-sha256", &pin, "--source-sha256", &pin, "--plan"],
    ] {
        let err = output(
            &mut project_build(&scratch.0, "count", options, missing),
            &scratch.0,
        );
        assert!(!err.status.success());
        assert!(err.stdout.is_empty());
        assert!(String::from_utf8_lossy(&err.stderr).contains("--source-sha256"));
    }
    for app in ["count-test", "unregistered"] {
        let err = output(
            &mut project_build(&scratch.0, app, &["--plan"], missing),
            &scratch.0,
        );
        assert!(!err.status.success());
        assert!(err.stdout.is_empty());
    }
    assert!(!scratch.0.join("built").exists());
}

#[test]
fn project_native_build_executes_the_registered_counter_and_records_its_inputs() {
    let Some(clang) = driver() else {
        return;
    };
    let scratch = Scratch::new();
    let root = scratch.0.join("counter");
    let init = output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args(["project", "init"])
            .arg(&root),
        &scratch.0,
    );
    success(&init);
    let built = root.join("built");
    let denied = output(
        &mut project_build(&root, "count", &["--allow-read", "src"], &clang),
        &scratch.0,
    );
    assert!(!denied.status.success());
    assert!(!built.exists());
    let check = output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(&root)
            .args([
                "project",
                "check",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--sources",
                "--json",
            ]),
        &scratch.0,
    );
    success(&check);
    let inventory: Value = serde_json::from_slice(&check.stdout).unwrap();
    let checked = &inventory["sources"]["count"];
    let pin = checked["source_sha256"].as_str().unwrap();
    let imported = root.join("src/counter.ceru");
    let original = fs::read(&imported).unwrap();
    let mut changed = original.clone();
    changed.push(b'\n');
    fs::write(&imported, changed).unwrap();
    let stale = output(
        &mut project_build(
            &root,
            "count",
            &["--source-sha256", pin, "--allow-read", "."],
            &clang,
        ),
        &scratch.0,
    );
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("project source SHA-256 mismatch"));
    assert!(stale.stdout.is_empty());
    assert!(!built.exists());
    fs::write(&imported, original).unwrap();

    let preview = output(
        &mut project_build(&root, "count", &["--source-sha256", pin, "--plan"], &clang),
        &scratch.0,
    );
    success(&preview);
    let plan: Value = serde_json::from_slice(&preview.stdout).unwrap();
    let result = output(
        &mut project_build(
            &root,
            "count",
            &["--source-sha256", pin, "--allow-read", "."],
            &clang,
        ),
        &scratch.0,
    );
    success(&result);
    assert!(result.stdout.is_empty());
    let manifest: Value = serde_json::from_str(&text(&built, "manifest.json")).unwrap();
    assert_eq!(manifest["project"]["plan"], plan);
    assert_eq!(plan["expected_source_sha256"], pin);
    assert_eq!(manifest["status"], "success");
    assert_eq!(manifest["executed"], false);
    let index: Value = serde_json::from_str(&text(&built, "source-index.json")).unwrap();
    assert!(
        index["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| Path::new(file["name"].as_str().unwrap()) == Path::new("src/counter.ceru")),
        "{index}"
    );
    assert!(!built.join("sources.json").exists());

    assert_eq!(
        checked["source_sha256"],
        manifest["project"]["source_sha256"]
    );
    let mut files = checked["files"].clone();
    for file in files.as_array_mut().unwrap() {
        assert!(file.as_object_mut().unwrap().remove("sha256").is_some());
    }
    assert_eq!(files, index["files"]);

    let suite = output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(&root)
            .args([
                "project",
                "test",
                "--manifest",
                "Cerune.toml",
                "--tests",
                "Cerune.test.toml",
                "--allow-read",
                ".",
                "--json",
            ]),
        &scratch.0,
    );
    success(&suite);
    let report: Value = serde_json::from_slice(&suite.stdout).unwrap();
    let digest = manifest["project"]["source_sha256"].as_str().unwrap();
    assert_eq!(digest.len(), 64);
    assert_eq!(
        report["tests"]["next-negative"]["runs"][0]["result"]["source_sha256"],
        digest
    );
    let execution = output(Command::new(exe(&built)).arg("-2"), &scratch.0);
    success(&execution);
    assert_eq!(execution.stdout, b"-1\n");
    let manifest_path = built.join("manifest.json");
    let original_manifest = fs::read(&manifest_path).unwrap();
    let mut wrong_plan = manifest.clone();
    wrong_plan["project"]["plan"]["expected_source_sha256"] = "0".repeat(64).into();
    fs::write(&manifest_path, serde_json::to_vec(&wrong_plan).unwrap()).unwrap();
    let rejected = output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(&root)
            .args(["release", "native", "built", "-o", "rejected"]),
        &scratch.0,
    );
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8_lossy(&rejected.stderr)
            .contains("source SHA-256 differs from the build plan")
    );
    assert!(!root.join("rejected").exists());
    fs::write(&manifest_path, original_manifest).unwrap();

    let release = output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(&root)
            .args(["release", "native", "built", "-o", "packaged"]),
        &scratch.0,
    );
    success(&release);

    let archive = root.join("count release.tar.gz");
    let verify = |package: bool| {
        let mut cmd = Command::new("node");
        cmd.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/verify-project-counter.cjs"))
            .arg(env!("CARGO_BIN_EXE_cerune"))
            .arg(&root)
            .arg(&built);
        if package {
            cmd.arg("--package").arg(&archive);
        }
        output(&mut cmd, &scratch.0)
    };
    let verified = verify(false);
    success(&verified);
    let receipt: Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(receipt["suite"], report);
    let candidate = &receipt["candidate"];
    assert_eq!(candidate["source_sha256"], digest);
    assert_eq!(candidate["stdout"], "-1\n");
    assert_eq!(candidate["stderr"], "");
    assert_eq!(candidate["exit_code"], 0);
    use sha2::{Digest, Sha256};
    assert_eq!(
        candidate["sha256"],
        Sha256::digest(fs::read(exe(&built)).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );

    let entry = root.join("src/main.ceru");
    let original = fs::read_to_string(&entry).unwrap();
    fs::write(&entry, format!("{original}\n")).unwrap();
    let stale = verify(true);
    assert!(!archive.exists());
    assert!(!stale.status.success());
    assert!(stale.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("different sources"));
    fs::write(entry, original).unwrap();

    let distributed = verify(true);
    success(&distributed);
    let distribution: Value = serde_json::from_slice(&distributed.stdout).unwrap();
    assert_eq!(distribution["schema"], "cerune-counter-distribution-v1");
    assert_eq!(distribution["verification"], receipt);
    let unpacked = &distribution["distribution"];
    assert_eq!(unpacked["executable_sha256"], candidate["sha256"]);
    assert_eq!(
        unpacked["build_manifest_sha256"],
        candidate["build_manifest_sha256"]
    );
    assert_eq!(unpacked["stdout"], "-1\n");
    assert_eq!(unpacked["stderr"], "");
    assert_eq!(unpacked["exit_code"], 0);
    let archive_bytes = fs::read(&archive).unwrap();
    assert_eq!(
        unpacked["archive_sha256"],
        Sha256::digest(&archive_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let retry = verify(true);
    assert!(!retry.status.success());
    assert!(retry.stdout.is_empty());
    assert_eq!(fs::read(&archive).unwrap(), archive_bytes);
    if let Some(path) = std::env::var_os("CERUNE_TEST_COUNTER_RECEIPT") {
        fs::write(path, &distributed.stdout).unwrap();
    }

    fs::write(exe(&built), b"invalid executable").unwrap();
    let invalid = verify(false);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
}

fn verify_project(root: &Path, receipt: &str, extra: &[&str]) -> Output {
    output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(root)
            .args([
                "project",
                "release",
                "verify",
                "--manifest",
                "Cerune.toml",
                "--tests",
                "Cerune.test.toml",
                "--release",
                "Cerune.release.toml",
                "--target",
                target(),
                "--allow-read",
                ".",
                "--build",
                "built",
                "--receipt",
                receipt,
            ])
            .args(extra)
            .arg("--json"),
        root,
    )
}

#[test]
fn source_package_builds_and_replays_the_distributed_temperature_example() {
    verify_temperature_package(false);
}

#[test]
fn catalog_pin_builds_and_replays_the_temperature_example_without_the_catalog() {
    verify_temperature_package(true);
}

fn verify_temperature_package(use_catalog: bool) {
    let Some(clang) = driver() else { return };
    let scratch = Scratch::new();
    let root = &scratch.0;
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project_dependencies");
    let author = example.join("packages/temperature");
    let pack = output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(root)
            .args(["project", "pack", "--manifest"])
            .arg(author.join("Cerune.toml"))
            .arg("--allow-read")
            .arg(author)
            .args(["-o", "units.cerupkg"]),
        root,
    );
    success(&pack);
    let receipt = String::from_utf8(pack.stdout).unwrap();
    let hash = receipt.split_whitespace().next().unwrap();
    let manifest = if use_catalog {
        success(&output(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .current_dir(root)
                .args([
                    "project",
                    "catalog",
                    "--allow-read",
                    ".",
                    "-o",
                    "temperature-catalog.json",
                    "units.cerupkg",
                ]),
            root,
        ));
        text(&example, "Cerune.catalog.toml").replace(
            "name = \"weather\"",
            "name = \"weather\"\nlock-dependencies = true",
        )
    } else {
        text(&example, "Cerune.locked.toml").replace(
            "path = \"packages/temperature\"",
            &format!("path = \"units.cerupkg\"\nsha256 = \"{hash}\""),
        )
    };
    fs::write(root.join("Cerune.toml"), manifest).unwrap();
    fs::create_dir(root.join("src")).unwrap();
    for name in ["src/main.ceru", "Cerune.test.toml", "Cerune.release.toml"] {
        fs::copy(example.join(name), root.join(name)).unwrap();
    }
    success(&output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(root)
            .args([
                "project",
                "lock",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "-o",
                "Cerune.lock",
            ]),
        root,
    ));
    if use_catalog {
        fs::remove_file(root.join("temperature-catalog.json")).unwrap();
        let lock: Value = serde_json::from_str(&text(root, "Cerune.lock")).unwrap();
        let selected = &lock["catalog_selections"]["units"]["release"];
        assert_eq!(selected["version"], "1.0.0");
        assert_eq!(selected["sha256"], hash);
    }
    success(&output(
        &mut project_build(root, "report", &["--allow-read", "."], &clang),
        root,
    ));
    let verified = verify_project(root, "receipt.json", &[]);
    success(&verified);
    let report: Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(
        report["candidate"]["observed"],
        serde_json::json!({"exit_code":0,"stdout":"68\n","stderr":""})
    );
    check_package(root, "report", &report);
    let request = &report["plan"]["source_read"]["dependencies"]["units"];
    if use_catalog {
        assert_eq!(request["require"], "^1.0");
    } else {
        assert_eq!(request["sha256"], hash);
    }
}

#[test]
fn verifies_required_routes_and_replays_native_applications() {
    let Some(clang) = driver() else {
        return;
    };
    for (example, app, input, expected, runs) in [
        ("project", "count", "", "-1\n", 6),
        ("project_line_size", "line-size", "桜\r\n", "5\n", 3),
        ("project_dependencies", "report", "", "68\n", 4),
    ] {
        let scratch = Scratch::new();
        let root = &scratch.0;
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(example);
        let sources: &[&str] = if app == "count" {
            &[
                "src/main.ceru",
                "src/counter.ceru",
                "tests/count.ceru",
                "tests/overflow.ceru",
            ]
        } else if app == "report" {
            &[
                "src/main.ceru",
                "Cerune.lock",
                "packages/temperature/Cerune.toml",
                "packages/temperature/src/degrees.ceru",
                "packages/temperature/src/scale.ceru",
            ]
        } else {
            &["app/measure.ceru"]
        };
        for name in ["Cerune.toml", "Cerune.test.toml", "Cerune.release.toml"]
            .into_iter()
            .chain(sources.iter().copied())
        {
            let dest = root.join(name);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            let source = if app == "report" && name == "Cerune.toml" {
                "Cerune.locked.toml"
            } else {
                name
            };
            fs::copy(fixture.join(source), dest).unwrap();
        }
        let built = root.join("built");
        let flag = "--dependency-lock-sha256";
        let mut mode = vec!["--allow-read", "."];
        let pin;
        if app == "report" {
            pin = hash(&fs::read(root.join("Cerune.lock")).unwrap());
            let plan = output(
                &mut project_build(root, app, &[flag, &pin, "--plan"], &clang),
                root,
            );
            success(&plan);
            let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
            assert_eq!(plan["expected_dependency_lock_sha256"], pin);
            assert!(plan.get("dependency_lock_sha256").is_none());
            let wrong = output(
                &mut project_build(
                    root,
                    app,
                    &[flag, &"0".repeat(64), "--allow-read", "."],
                    &clang,
                ),
                root,
            );
            assert!(!wrong.status.success() && !built.exists());
            assert!(
                String::from_utf8_lossy(&wrong.stderr).contains("dependency lock SHA-256 mismatch")
            );
            mode = vec![flag, &pin, "--allow-read", "."];
        }
        success(&output(&mut project_build(root, app, &mode, &clang), root));
        let out = verify_project(root, "receipt.json", &[]);
        success(&out);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&text(root, "receipt.json")).unwrap(),
            report
        );
        assert_eq!(report["schema"], "cerune-project-release-verification-v1");
        let observed = report["required_runs"].as_array().unwrap();
        assert_eq!(observed.len(), runs);
        assert!(observed.iter().all(|run| run["result"]["status"] == "PASS"));
        let candidate = &report["candidate"];
        assert_eq!(candidate["stdin"], input);
        assert_eq!(
            candidate["observed"],
            serde_json::json!({"exit_code":0,"stdout":expected,"stderr":""})
        );
        let build_manifest = text(&built, "manifest.json");
        let record: Value = serde_json::from_str(&build_manifest).unwrap();
        assert_eq!(candidate["sha256"], record["project"]["executable_sha256"]);
        check_package(root, app, &report);
        if app == "report" {
            assert_eq!(
                report["plan"]["source_read"]["dependencies"]["units"]["path"],
                "packages/temperature"
            );
            let units = &report["plan"]["source_read"]["dependencies"]["units"];
            assert_eq!(units["package"], "temperature");
            assert_eq!(units["version"], "1.0.0");
            let hash = &candidate["dependency_lock_sha256"];
            assert_eq!(hash.as_str().unwrap().len(), 64);
            assert_eq!(
                hash,
                &record["project"]["plan"]["expected_dependency_lock_sha256"]
            );
            let mut changed_plan = record.clone();
            changed_plan["project"]["plan"]["expected_dependency_lock_sha256"] =
                "0".repeat(64).into();
            fs::write(
                built.join("manifest.json"),
                serde_json::to_vec(&changed_plan).unwrap(),
            )
            .unwrap();
            let invalid = verify_project(root, "invalid-plan.json", &[]);
            assert!(!invalid.status.success() && !root.join("invalid-plan.json").exists());
            assert!(
                String::from_utf8_lossy(&invalid.stderr)
                    .contains("dependency lock SHA-256 differs from the build plan")
            );
            fs::write(built.join("manifest.json"), &build_manifest).unwrap();
            assert_eq!(hash, &record["project"]["dependency_lock_sha256"]);
            assert!(
                observed
                    .iter()
                    .all(|r| &r["result"]["dependency_lock_sha256"] == hash)
            );
            let check = || {
                let out = output(
                    Command::new(env!("CARGO_BIN_EXE_cerune"))
                        .current_dir(root)
                        .args([
                            "project",
                            "check",
                            "--manifest",
                            "Cerune.toml",
                            "--allow-read",
                            ".",
                            "--sources",
                            "--json",
                        ]),
                    root,
                );
                success(&out);
                let report: Value = serde_json::from_slice(&out.stdout).unwrap();
                report["sources"]["report"].clone()
            };
            let checked = check();
            assert_eq!(&checked["dependency_lock_sha256"], hash);
            assert_eq!(checked["source_sha256"], candidate["source_sha256"]);
            let lock = root.join("Cerune.lock");
            let saved = fs::read(&lock).unwrap();
            let mut reformatted = saved.clone();
            reformatted.push(b'\n');
            fs::write(&lock, reformatted).unwrap();
            let changed = check();
            assert_eq!(changed["source_sha256"], checked["source_sha256"]);
            assert_ne!(
                changed["dependency_lock_sha256"],
                checked["dependency_lock_sha256"]
            );
            let stale_lock = verify_project(root, "stale-lock.json", &[]);
            assert!(!stale_lock.status.success());
            assert!(
                String::from_utf8_lossy(&stale_lock.stderr)
                    .contains("dependency lock differs from native build before required tests")
            );
            assert!(!root.join("stale-lock.json").exists());
            fs::write(lock, saved).unwrap();
            let library = root.join("packages/temperature/src/scale.ceru");
            let original = fs::read_to_string(&library).unwrap();
            fs::write(&library, format!("{original}\n")).unwrap();
            let stale = verify_project(root, "stale.json", &[]);
            assert!(!stale.status.success());
            assert!(
                String::from_utf8_lossy(&stale.stderr).contains("Cerune.lock mismatch in sources")
            );
            assert!(!root.join("stale.json").exists());
            fs::write(library, original).unwrap();

            // Move the project inputs, leaving the first executable and receipt behind.
            let moved = Scratch::new();
            for name in [
                "Cerune.toml",
                "Cerune.test.toml",
                "Cerune.release.toml",
                "Cerune.lock",
                "src",
                "packages",
            ] {
                fs::rename(root.join(name), moved.0.join(name)).unwrap();
            }
            success(&output(
                &mut project_build(&moved.0, app, &["--allow-read", "."], &clang),
                &moved.0,
            ));
            let rebuilt = verify_project(&moved.0, "receipt.json", &[]);
            success(&rebuilt);
            let rebuilt: Value = serde_json::from_slice(&rebuilt.stdout).unwrap();
            assert_eq!(rebuilt["plan"], report["plan"]);
            assert_eq!(rebuilt["test_plan_sha256"], report["test_plan_sha256"]);
            for field in ["dependency_lock_sha256", "source_sha256", "observed"] {
                assert_eq!(rebuilt["candidate"][field], candidate[field], "{field}");
            }
            check_package(&moved.0, app, &rebuilt);
            continue;
        }
        if app == "count" {
            for run in &observed[2..] {
                assert_eq!(run["result"]["stop"]["code"], "integer-overflow");
                assert_eq!(run["result"]["stop"]["line"], 1);
                assert_eq!(run["result"]["stop"]["column"], 41);
                assert_eq!(run["result"]["stdout_bytes"], 9);
            }
            // All source-level cases still pass, but this native build stops inside main.
            fs::rename(&built, root.join("first-build")).unwrap();
            let limited = output(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .current_dir(root)
                    .args([
                        "project",
                        "build",
                        "native",
                        "count",
                        "--manifest",
                        "Cerune.toml",
                        "--allow-read",
                        ".",
                        "--target",
                        target(),
                        "--linker",
                    ])
                    .arg(&clang)
                    .args(["-o", "built", "--call-depth-limit", "1"]),
                root,
            );
            success(&limited);
            let mismatched = verify_project(root, "failed.json", &[]);
            assert!(!mismatched.status.success());
            assert!(
                String::from_utf8_lossy(&mismatched.stderr).contains("candidate stdout differs"),
                "{mismatched:?}"
            );
            assert!(!root.join("failed.json").exists());
            continue;
        }

        let original = text(root, "receipt.json");
        assert!(!verify_project(root, "receipt.json", &[]).status.success());
        assert_eq!(original, text(root, "receipt.json"));

        let reject = |args: &[&str], diagnostic: &str| {
            let out = verify_project(root, "failed.json", args);
            assert!(!out.status.success());
            assert!(out.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(diagnostic),
                "{out:?}"
            );
            assert!(!root.join("failed.json").exists());
        };
        reject(&["--case", "utf8-line"], "usage");
        let release = text(root, "Cerune.release.toml");
        fs::write(
            root.join("Cerune.release.toml"),
            release.replace("\"eof\"", "\"absent\""),
        )
        .unwrap();
        reject(&[], "unknown required test");
        fs::write(root.join("Cerune.release.toml"), release).unwrap();
        let cases = text(root, "Cerune.test.toml");
        fs::write(root.join("Cerune.test.toml"), cases.replace("0\\n", "1\\n")).unwrap();
        reject(&[], "required case eof");
        fs::write(root.join("Cerune.test.toml"), cases).unwrap();
        fs::write(
            built.join("manifest.json"),
            build_manifest.replace("\"line-size\"", "\"other\""),
        )
        .unwrap();
        reject(&[], "planned project");
        fs::write(built.join("manifest.json"), &build_manifest).unwrap();
        let source = text(root, "app/measure.ceru");
        // Executing this replacement would report a stdout mismatch instead.
        fs::write(
            root.join("app/measure.ceru"),
            "fn main() -> void { print(999); }",
        )
        .unwrap();
        reject(
            &[],
            "different sources for target line-size before case execution",
        );
        fs::write(root.join("app/measure.ceru"), source).unwrap();
        let mut bytes = fs::read(exe(&built)).unwrap();
        bytes.push(0);
        fs::write(exe(&built), bytes).unwrap();
        reject(&[], "linked executable SHA-256");
        let changed = package_command(root, "receipt.json", "changed.tar.gz");
        assert!(!changed.status.success());
        assert!(changed.stdout.is_empty());
        assert!(String::from_utf8_lossy(&changed.stderr).contains("packaged executable SHA-256"));
        assert!(!root.join("changed.tar.gz").exists());
    }
}

fn package_command(root: &Path, receipt: &str, archive: &str) -> Output {
    output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(root)
            .args([
                "project",
                "release",
                "package",
                "--receipt",
                receipt,
                "--build",
                "built",
                "--archive",
                archive,
                "--json",
            ]),
        root,
    )
}

fn hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn check_package(root: &Path, app: &str, verification: &Value) {
    let out = package_command(root, "receipt.json", "app.tar.gz");
    success(&out);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let archive = fs::read(root.join("app.tar.gz")).unwrap();
    assert_eq!(report["schema"], "cerune-project-release-distribution-v1");
    assert_eq!(
        report["verification_sha256"],
        hash(&fs::read(root.join("receipt.json")).unwrap())
    );
    assert_eq!(report["archive_sha256"], hash(&archive));
    let candidate = &verification["candidate"];
    let run = &report["extracted"];
    assert_eq!(run["executable_sha256"], candidate["sha256"]);
    assert_eq!(
        run["build_manifest_sha256"],
        candidate["build_manifest_sha256"]
    );
    for key in ["case", "args", "stdin", "observed"] {
        assert_eq!(run[key], candidate[key]);
    }
    assert!(
        !package_command(root, "receipt.json", "app.tar.gz")
            .status
            .success()
    );
    assert_eq!(archive, fs::read(root.join("app.tar.gz")).unwrap());
    if app == "count" {
        // The overflow case targets a test entry, not the packaged application.
        let mut edited = verification.clone();
        let run = edited["required_runs"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|run| run["case"] == "next-overflow" && run["route"] == "vm")
            .unwrap();
        run["result"]["source_sha256"] = "0".repeat(64).into();
        fs::write(
            root.join("mixed.json"),
            serde_json::to_vec(&edited).unwrap(),
        )
        .unwrap();
        let failed = package_command(root, "mixed.json", "mixed.tar.gz");
        assert!(!failed.status.success());
        assert!(
            String::from_utf8_lossy(&failed.stderr)
                .contains("inconsistent source SHA-256 for count-overflow")
        );
        assert!(!root.join("mixed.tar.gz").exists());
    }
    if app == "count" {
        let mut edited = verification.clone();
        let run = edited["required_runs"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|run| run["case"] == "next-overflow" && run["route"] == "vm")
            .unwrap();
        let node = run["result"]["stop_origin"]["node_id"].as_u64().unwrap();
        run["result"]["stop_origin"]["node_id"] = (node + 1).into();
        fs::write(
            root.join("changed.json"),
            serde_json::to_vec(&edited).unwrap(),
        )
        .unwrap();
        let failed = package_command(root, "changed.json", "changed.tar.gz");
        assert!(!failed.status.success());
        assert!(String::from_utf8_lossy(&failed.stderr).contains("inconsistent stop origin"));
        assert!(!root.join("changed.tar.gz").exists());
    }
    if app == "line-size" {
        let reject = |receipt: &Value, message: &str| {
            fs::write(
                root.join("changed.json"),
                serde_json::to_vec(receipt).unwrap(),
            )
            .unwrap();
            let err = package_command(root, "changed.json", "failed.tar.gz");
            assert!(!err.status.success());
            assert!(err.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&err.stderr).contains(message),
                "{err:?}"
            );
            assert!(!root.join("failed.tar.gz").exists());
        };
        let mut partial = verification.clone();
        partial["required_runs"].as_array_mut().unwrap().pop();
        reject(&partial, "incomplete verification");
        let mut inconsistent = verification.clone();
        inconsistent["required_runs"][0]["result"]["stdout_line_ending"] =
            serde_json::json!({"line":1,"expected":"CRLF","actual":"LF"});
        reject(&inconsistent, "lacks matching results");
        let mut different_build = verification.clone();
        different_build["candidate"]["build_manifest_sha256"] = "other".into();
        reject(&different_build, "build manifest differs");
        let mut different_output = verification.clone();
        different_output["candidate"]["observed"]["stdout"] = "7\n".into();
        different_output["plan"]["candidate"]["expect"]["stdout"] = "7\n".into();
        different_output["plan"]["required_tests"][0]["expect"]["stdout"] = "7\n".into();
        reject(&different_output, "stdout differs");

        // The receipt is internally consistent, but the executable writes LF.
        different_output["candidate"]["observed"]["stdout"] = "5\r\n".into();
        different_output["plan"]["candidate"]["expect"]["stdout"] = "5\r\n".into();
        different_output["plan"]["required_tests"][0]["expect"]["stdout"] = "5\r\n".into();
        for run in different_output["required_runs"].as_array_mut().unwrap() {
            if run["case"] == "utf8-line" {
                run["result"]["stdout_bytes"] = 3.into();
            }
        }
        reject(
            &different_output,
            "candidate stdout differs at byte 1 (line 1, expected CRLF, got LF)",
        );
    }
}

#[test]
fn native_profile_selection_requires_only_metadata_and_rejects_conflicting_options() {
    let scratch = Scratch::new();
    let root = &scratch.0;
    let file = root.join("Cerune.toml");
    let fixture = include_str!("../../examples/project/Cerune.toml");
    fs::write(&file, fixture).unwrap();
    let preview = |name: &str, extra: &[&str]| {
        output(
            project_build(
                root,
                "count",
                &["--profile", name, "--plan"],
                Path::new("missing-clang"),
            )
            .args(extra),
            root,
        )
    };
    for (name, ssa) in [("inspect", true), ("baseline", false)] {
        let p = preview(name, &[]);
        success(&p);
        let json: Value = serde_json::from_slice(&p.stdout).unwrap();
        assert_eq!(json["profile"]["name"], name);
        assert_eq!(json["profile"]["backend"], "native");
        assert_eq!(json["ssa"], ssa);
    }
    assert!(!preview("absent", &[]).status.success());
    assert!(!preview("baseline", &["--ssa"]).status.success());
    for bad in [
        fixture.replace("[\"ssa\"]", "[\"ssa\",\"ssa\"]"),
        fixture.replace("[\"ssa\"]", "[\"optimize\"]"),
        fixture.replace("backend = \"native\"", "backend = \"c\""),
        format!("{fixture}\nlinker=\"external\""),
    ] {
        fs::write(&file, bad).unwrap();
        let p = preview("inspect", &[]);
        assert!(!p.status.success() && p.stdout.is_empty(), "{p:?}");
    }
    assert!(!root.join("built").exists());
}

#[test]
fn native_profile_build_verify_and_package_match_the_selected_transformations() {
    let Some(clang) = driver() else { return };
    let scratch = Scratch::new();
    let root = scratch.0.join("counter");
    success(&output(
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args(["project", "init"])
            .arg(&root),
        &scratch.0,
    ));
    let release = root.join("Cerune.release.toml");
    let inspect = include_str!("../../examples/project/Cerune.release-inspect.toml");
    fs::write(&release, inspect).unwrap();
    success(&output(
        &mut project_build(
            &root,
            "count",
            &["--profile", "inspect", "--allow-read", "."],
            &clang,
        ),
        &root,
    ));
    let built = root.join("built");
    for name in [
        "program.mir.txt",
        "program.ssa.txt",
        "program.ssa-map.txt",
        "program.ssa-lowered.mir.txt",
        "program.lir.txt",
    ] {
        assert!(fs::metadata(built.join(name)).unwrap().len() > 0);
    }
    let manifest: Value = serde_json::from_str(&text(&built, "manifest.json")).unwrap();
    assert_eq!(manifest["ssa"], true);
    assert_eq!(manifest["optimization_passes"], serde_json::json!([]));
    let profile =
        serde_json::json!({"name":"inspect","backend":"native","transformations":["ssa"]});
    assert_eq!(manifest["project"]["plan"]["profile"], profile);
    fs::write(
        &release,
        inspect.replace("profile = \"inspect\"", "profile = \"baseline\""),
    )
    .unwrap();
    let wrong = verify_project(&root, "incorrect.json", &[]);
    assert!(
        !wrong.status.success() && String::from_utf8_lossy(&wrong.stderr).contains("build profile")
    );
    assert!(!root.join("incorrect.json").exists());
    fs::write(&release, inspect).unwrap();
    let verified = verify_project(&root, "receipt.json", &[]);
    success(&verified);
    let mut receipt: Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(receipt["plan"]["profile"], profile);
    let archive = package_command(&root, "receipt.json", "count.tar.gz");
    success(&archive);
    let report: Value = serde_json::from_slice(&archive.stdout).unwrap();
    assert_eq!(report["extracted"]["observed"]["stdout"], "-1\n");
    assert_eq!(
        report["extracted"]["executable_sha256"],
        receipt["candidate"]["sha256"]
    );
    receipt["plan"]["profile"]["transformations"] = serde_json::json!([]);
    fs::write(
        root.join("wrong.json"),
        serde_json::to_vec(&receipt).unwrap(),
    )
    .unwrap();
    let wrong = package_command(&root, "wrong.json", "wrong.tar.gz");
    assert!(
        !wrong.status.success() && String::from_utf8_lossy(&wrong.stderr).contains("build profile")
    );
    assert!(!root.join("wrong.tar.gz").exists());
}

#[test]
fn clock_replay_checks_the_candidate_and_the_extracted_application() {
    let Some(clang) = driver() else { return };
    let scratch = Scratch::new();
    let root = &scratch.0;
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project_timing");
    fs::create_dir(root.join("src")).unwrap();
    for file in [
        "Cerune.toml",
        "Cerune.test.toml",
        "Cerune.release.toml",
        "src/main.ceru",
    ] {
        fs::copy(example.join(file), root.join(file)).unwrap();
    }
    success(&output(
        &mut project_build(root, "measure", &["--allow-read", "."], &clang),
        root,
    ));
    let verify = verify_project(root, "receipt.json", &[]);
    success(&verify);
    let receipt: Value = serde_json::from_slice(&verify.stdout).unwrap();
    assert_eq!(receipt["schema"], "cerune-project-release-verification-v5");
    let candidate = &receipt["candidate"];
    assert_eq!(candidate["clock_samples_ns"], "0,77");
    assert_eq!(candidate["observed"]["stdout"], "sum\n5550\n77\n");
    let cases = receipt["plan"]["required_tests"].as_array().unwrap();
    let runs = receipt["required_runs"].as_array().unwrap();
    assert_eq!(runs.len(), 16);
    for case in cases {
        let actual: Vec<_> = runs.iter().filter(|r| r["case"] == case["case"]).collect();
        assert_eq!(actual.len(), case["routes"].as_array().unwrap().len());
        assert!(
            actual
                .iter()
                .all(|r| r["clock_samples_ns"] == case["clock_samples_ns"]
                    && r["result"]["status"] == "PASS")
        );
    }
    let packed = package_command(root, "receipt.json", "verified.tar.gz");
    success(&packed);
    let package: Value = serde_json::from_slice(&packed.stdout).unwrap();
    assert_eq!(package["schema"], "cerune-project-release-distribution-v5");
    let extracted = &package["extracted"];
    assert_eq!(extracted["clock_samples_ns"], candidate["clock_samples_ns"]);
    assert_eq!(extracted["executable_sha256"], candidate["sha256"]);
    assert_eq!(extracted["observed"], candidate["observed"]);

    for field in [
        "/plan/candidate/clock_samples_ns",
        "/plan/required_tests/0/clock_samples_ns",
        "/required_runs/0/clock_samples_ns",
        "/candidate/clock_samples_ns",
        "/required_runs/1/route",
        "missing stop origins",
    ] {
        let mut changed = receipt.clone();
        if field == "missing stop origins" {
            for run in changed["required_runs"].as_array_mut().unwrap() {
                run["result"].as_object_mut().unwrap().remove("stop_origin");
            }
        } else {
            *changed.pointer_mut(field).unwrap() = if field.ends_with("/route") {
                "ssa-unknown-v1"
            } else {
                "0,78"
            }
            .into();
        }
        fs::write(
            root.join("modified.json"),
            serde_json::to_vec(&changed).unwrap(),
        )
        .unwrap();
        let failed = package_command(root, "modified.json", "bad.tar.gz");
        assert!(!failed.status.success(), "{field}");
        assert!(!root.join("bad.tar.gz").exists());
    }
}

#[test]
fn project_heap_limits_match_the_executable_before_verification_and_packaging() {
    let Some(clang) = driver() else { return };
    let scratch = Scratch::new();
    let root = &scratch.0;
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project_limits");
    fs::create_dir(root.join("src")).unwrap();
    for file in ["Cerune.toml", "Cerune.release.toml", "src/main.ceru"] {
        fs::copy(example.join(file), root.join(file)).unwrap();
    }
    let config = root.join("Cerune.test.toml");
    let tests = fs::read_to_string(example.join("Cerune.test.toml")).unwrap();
    success(&output(
        &mut project_build(
            root,
            "limits",
            &[
                "--allow-read",
                ".",
                "--array-heap-limit",
                "16",
                "--string-heap-limit",
                "3",
            ],
            &clang,
        ),
        root,
    ));

    // Larger limits give the same stdout. A successful run alone cannot prove which limits were built.
    for (key, bytes) in [("array_heap_limit", 16), ("string_heap_limit", 3)] {
        fs::write(
            &config,
            tests.replacen(
                &format!("{key} = {bytes}"),
                &format!("{key} = {}", bytes + 1),
                1,
            ),
        )
        .unwrap();
        let mismatch = verify_project(root, "mismatch.json", &[]);
        assert!(!mismatch.status.success());
        assert!(
            String::from_utf8_lossy(&mismatch.stderr).contains(&format!("native build {key}")),
            "{mismatch:?}"
        );
        assert!(!root.join("mismatch.json").exists());
    }

    fs::write(&config, tests).unwrap();
    let verify = verify_project(root, "receipt.json", &[]);
    success(&verify);
    let receipt: Value = serde_json::from_slice(&verify.stdout).unwrap();
    assert_eq!(receipt["schema"], "cerune-project-release-verification-v6");
    assert_eq!(receipt["required_runs"].as_array().unwrap().len(), 24);
    let packed = package_command(root, "receipt.json", "verified.tar.gz");
    success(&packed);
    let package: Value = serde_json::from_slice(&packed.stdout).unwrap();
    assert_eq!(package["schema"], "cerune-project-release-distribution-v6");
    assert_eq!(
        package["extracted"]["observed"],
        receipt["candidate"]["observed"]
    );

    let reject = |changed: &Value| {
        fs::write(
            root.join("modified.json"),
            serde_json::to_vec(changed).unwrap(),
        )
        .unwrap();
        let failed = package_command(root, "modified.json", "bad.tar.gz");
        assert!(!failed.status.success(), "{failed:?}");
        assert!(!root.join("bad.tar.gz").exists());
    };
    for (key, bytes) in [("array_heap_limit", 16), ("string_heap_limit", 3)] {
        assert_eq!(package["extracted"][key], bytes);
        for pointer in [
            "/plan/candidate",
            "/plan/required_tests/0",
            "/required_runs/0",
            "/candidate",
        ] {
            assert_eq!(receipt.pointer(pointer).unwrap()[key], bytes);
            let mut changed = receipt.clone();
            changed.pointer_mut(pointer).unwrap()[key] = (bytes + 1).into();
            reject(&changed);
        }
        // Even a consistent rewrite of all candidate records must disagree with the build.
        let mut changed = receipt.clone();
        changed["candidate"][key] = (bytes + 1).into();
        changed["plan"]["candidate"][key] = (bytes + 1).into();
        changed["plan"]["required_tests"][0][key] = (bytes + 1).into();
        for run in changed["required_runs"].as_array_mut().unwrap() {
            if run["case"] == "exact" {
                run[key] = (bytes + 1).into();
            }
        }
        reject(&changed);
    }
    for invalid in [Value::Null, (-1).into(), 67108865.into(), "15".into()] {
        let mut changed = receipt.clone();
        changed["plan"]["required_tests"][1]["array_heap_limit"] = invalid.clone();
        for run in changed["required_runs"].as_array_mut().unwrap() {
            if run["case"] == "short-array" {
                run["array_heap_limit"] = invalid.clone();
            }
        }
        reject(&changed);
    }
}
