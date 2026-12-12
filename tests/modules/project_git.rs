use super::Workspace;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const URL: &str = "https://example.invalid/units.git";
const LIBRARY: &str =
    include_str!("../../examples/project_dependencies/packages/temperature/Cerune.toml");
const MAIN: &str = include_str!("../../examples/project_dependencies/src/main.ceru");
const APP: &str = include_str!("../../examples/project_dependencies/Cerune.toml");

fn ok(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}
pub(super) fn driver() -> PathBuf {
    let name = format!("git{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join(&name))
        .find(|p| p.is_file())
        .expect("Git executable")
        .canonicalize()
        .unwrap()
}
pub(super) fn git(directory: &Path, arguments: &[&str]) -> String {
    ok(Command::new(driver())
        .current_dir(directory)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", directory.join("no-global-config"))
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(arguments)
        .output()
        .unwrap())
}
fn fetch(app: &Workspace, mirror: &Path, rev: &str, output: &str) -> Output {
    app.cli(
        "project",
        Path::new("fetch"),
        &[
            "--mirror",
            mirror.to_str().unwrap(),
            "--url",
            URL,
            "--rev",
            rev,
            "--git",
            driver().to_str().unwrap(),
            "-o",
            output,
        ],
    )
}
#[test]
fn pinned_git_archive_runs_offline_after_relocation_and_detects_changes() {
    let mirror = Workspace::new();
    let app = Workspace::new();
    mirror.put("Cerune.toml", LIBRARY);
    mirror.put(
        "src/degrees.ceru",
        include_str!("../../examples/project_dependencies/packages/temperature/src/degrees.ceru"),
    );
    mirror.put(
        "src/scale.ceru",
        include_str!("../../examples/project_dependencies/packages/temperature/src/scale.ceru"),
    );
    git(&mirror.0, &["init", "--quiet", "--template="]);
    git(&mirror.0, &["add", "."]);
    git(&mirror.0, &["commit", "--quiet", "-m", "original"]);
    let rev = git(&mirror.0, &["rev-parse", "HEAD"]).trim().to_owned();
    mirror.put(
        "src/scale.ceru",
        "pub fn to_fahrenheit(celsius:i64)->i64 {return 999;}",
    );
    git(&mirror.0, &["commit", "--quiet", "-am", "newer"]);
    let receipt: serde_json::Value =
        serde_json::from_str(&ok(fetch(&app, &mirror.0, &rev, "units.tar"))).unwrap();
    let hash = receipt["git"]["sha256"].as_str().unwrap();
    assert_eq!(receipt["git"]["rev"], rev);
    assert_eq!(receipt["git"]["url"], URL);
    let archive = fs::read(app.0.join("units.tar")).unwrap();
    assert!(!fetch(&app, &mirror.0, &rev, "units.tar").status.success());
    assert_eq!(fs::read(app.0.join("units.tar")).unwrap(), archive);
    assert!(!fetch(&app, &mirror.0, "HEAD", "other.tar").status.success());
    assert!(!app.0.join("other.tar").exists());
    let latest = git(&mirror.0, &["rev-parse", "HEAD"]).trim().to_owned();
    let later: serde_json::Value =
        serde_json::from_str(&ok(fetch(&app, &mirror.0, &latest, "latest.tar"))).unwrap();
    drop(mirror);

    let moved = Workspace::new();
    moved.put("src/main.ceru", MAIN);
    moved.put(
        "Cerune.test.toml",
        include_str!("../../examples/project_dependencies/Cerune.test.toml"),
    );
    fs::write(moved.0.join("units.tar"), &archive).unwrap();
    let pin = format!("git = {{ url = \"{URL}\", rev = \"{rev}\", sha256 = \"{hash}\" }}");
    let manifest = APP
        .replace(
            "name = \"weather\"",
            "name = \"weather\"\nlock-dependencies = true",
        )
        .replace(
            "path = \"packages/temperature\"",
            &format!("path = \"units.tar\"\npackage = \"temperature\"\nversion = \"1.0.0\"\n{pin}"),
        );
    moved.put("Cerune.toml", &manifest);
    let lock = || {
        moved.cli(
            "project",
            Path::new("lock"),
            &[
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "-o",
                "Cerune.lock",
            ],
        )
    };
    let run = || {
        moved.cli(
            "project",
            Path::new("run"),
            &["report", "--manifest", "Cerune.toml", "--allow-read", "."],
        )
    };
    ok(lock());
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(moved.0.join("Cerune.lock")).unwrap()).unwrap();
    let graph = super::project_graph::graph(&moved, "report");
    assert_eq!(graph["packages"]["units.tar"]["git_revision"], rev);
    assert_eq!(graph["packages"]["units.tar"]["archive_sha256"], hash);
    assert!(!graph.to_string().contains(URL));
    assert_eq!(record["git"]["units.tar"], receipt["git"]);
    assert_eq!(ok(run()), "68\n");
    ok(moved.cli(
        "project",
        Path::new("test"),
        &[
            "--manifest",
            "Cerune.toml",
            "--tests",
            "Cerune.test.toml",
            "--allow-read",
            ".",
        ],
    ));
    moved.put("Cerune.toml", &manifest.replace("1.0.0", "1.0.1"));
    let mismatch = run();
    assert!(!mismatch.status.success() && mismatch.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&mismatch.stderr)
            .contains("requires version \"1.0.1\", found \"1.0.0\""),
        "{mismatch:?}"
    );
    moved.put("Cerune.toml", &manifest.replace(&rev, &"f".repeat(40)));
    let failed = run();
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("commit mismatch"),
        "{failed:?}"
    );
    moved.put("Cerune.toml", &manifest);
    fs::write(moved.0.join("second.tar"), &archive).unwrap();
    let second = format!("\n[dependencies.also]\npath = \"second.tar\"\n{pin}\n");
    moved.put("Cerune.toml", &(manifest.clone() + &second));
    let second_lock = |name: &str| {
        moved.cli(
            "project",
            Path::new("lock"),
            &["--manifest", "Cerune.toml", "--allow-read", ".", "-o", name],
        )
    };
    ok(second_lock("both.lock"));
    let both: serde_json::Value =
        serde_json::from_slice(&fs::read(moved.0.join("both.lock")).unwrap()).unwrap();
    assert_eq!(both["dependencies"]["units"], both["dependencies"]["also"]);
    fs::copy(app.0.join("latest.tar"), moved.0.join("second.tar")).unwrap();
    let later_pin = second
        .replace(&rev, &latest)
        .replace(hash, later["git"]["sha256"].as_str().unwrap());
    moved.put("Cerune.toml", &(manifest.clone() + &later_pin));
    let conflict = second_lock("conflict.lock");
    assert!(
        String::from_utf8_lossy(&conflict.stderr).contains("conflicting versions"),
        "{conflict:?}"
    );
    assert!(!moved.0.join("conflict.lock").exists());
    moved.put("Cerune.toml", &manifest);
    let mut changed = archive;
    changed[0] ^= 1;
    fs::write(moved.0.join("units.tar"), changed).unwrap();
    let failed = run();
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("SHA-256 mismatch"),
        "{failed:?}"
    );
}
