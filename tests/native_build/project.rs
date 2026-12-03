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
    let preview = output(
        &mut project_build(&root, "count", &["--plan"], &clang),
        &scratch.0,
    );
    success(&preview);
    let plan: Value = serde_json::from_slice(&preview.stdout).unwrap();
    let result = output(
        &mut project_build(&root, "count", &["--allow-read", "."], &clang),
        &scratch.0,
    );
    success(&result);
    assert!(result.stdout.is_empty());
    let manifest: Value = serde_json::from_str(&text(&built, "manifest.json")).unwrap();
    assert_eq!(manifest["project"]["plan"], plan);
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
