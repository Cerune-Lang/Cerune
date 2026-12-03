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
}
