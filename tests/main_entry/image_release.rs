use super::{pipe, sha256, success};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn run(dir: &Path, args: &[&str]) -> Vec<u8> {
    success(pipe(dir, args, b""))
}

fn fail(dir: &Path, args: &[&str], message: &str) {
    let output = pipe(dir, args, b"");
    assert!(
        !output.status.success() && output.stdout.is_empty(),
        "{args:?}: {output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(message),
        "{args:?}: {output:?}"
    );
}

fn package(dir: &Path, route: &str) -> String {
    let out = run(
        dir,
        &["release", route, "image", "--include-sources", "-o", "app"],
    );
    let digest = sha256(&fs::read(dir.join("app/release.json")).unwrap());
    assert_eq!(out, format!("release_sha256\t{digest}\n").as_bytes());
    digest
}

// Transfer only the published files to a different working directory.
fn transfer(sender: tempfile::TempDir, route: &str) -> tempfile::TempDir {
    let receiver = tempfile::tempdir().unwrap();
    let app = sender.path().join("app");
    let destination = receiver.path().join("app");
    fs::create_dir(&destination).unwrap();
    assert_eq!(fs::read_dir(&app).unwrap().count(), 3);
    for name in [
        "release.json",
        "SHA256SUMS",
        &format!("program.{route}.json"),
    ] {
        fs::copy(app.join(name), destination.join(name)).unwrap();
    }
    sender.close().unwrap();
    receiver
}

#[test]
fn standalone_release_preserves_the_inspected_bytes_and_limits_after_transfer() {
    let reader = sha256(&fs::read(env!("CARGO_BIN_EXE_cerune")).unwrap());
    for route in ["ir", "vm"] {
        let sender = tempfile::tempdir().unwrap();
        let dir = sender.path();
        fs::write(
            dir.join("main.ceru"),
            r#"print("MESSAGE_FROM_PROGRAM"); print(42);"#,
        )
        .unwrap();
        run(
            dir,
            &[
                "build",
                route,
                "main.ceru",
                "--include-sources",
                "-o",
                "image",
                "--call-depth-limit",
                "7",
                "--string-heap-limit",
                "123456",
                "--array-heap-limit",
                "234567",
            ],
        );
        let expected: Value =
            serde_json::from_slice(&run(dir, &["inspect-image", route, "image", "--json"]))
                .unwrap();
        let bytes = fs::read(dir.join("image")).unwrap();
        let pin = package(dir, route);
        let receiver = transfer(sender, route);
        let dir = &receiver.path().join("app");
        let name = format!("program.{route}.json");
        assert_eq!(fs::read(dir.join(&name)).unwrap(), bytes);
        let report = run(
            dir,
            &[
                "inspect-release",
                route,
                ".",
                "--json",
                "--release-sha256",
                &pin,
            ],
        );
        assert!(!String::from_utf8_lossy(&report).contains("MESSAGE_FROM_PROGRAM"));
        let report: Value = serde_json::from_slice(&report).unwrap();
        assert_eq!(report["schema"], "cerune-image-release-inspection-v1");
        assert_eq!(report["release_sha256"], pin);
        assert_eq!(report["release_sha256_checked"], true);
        assert_eq!(report["project_checked"], false);
        assert_eq!(report["reader"]["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(report["reader"]["sha256"], reader);
        let release = &report["release"];
        assert_eq!(release["schema"], "cerune-image-release-v1");
        assert_eq!(release["image_file"], name);
        assert_eq!(release["reader_at_release"], report["reader"]);
        assert!(release["project"].is_null());
        assert_eq!(release["image"], expected);
        let text = String::from_utf8(run(dir, &["inspect-release", route, "."])).unwrap();
        for field in [
            "release_sha256_checked\tfalse",
            "call_depth_limit\t7",
            "string_heap_limit\t123456",
            "array_heap_limit\t234567",
            "main.ceru",
            "operation\tstdout.print",
        ] {
            assert!(text.contains(field), "{text}");
        }
        assert!(!text.contains("MESSAGE_FROM_PROGRAM"));
        assert_eq!(
            run(dir, &["run-image", route, &name]),
            b"MESSAGE_FROM_PROGRAM\n42\n"
        );
        assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
    }
}

fn release_example(route: &str, source: &str, depth: &str) -> tempfile::TempDir {
    let sender = tempfile::tempdir().unwrap();
    let dir = sender.path();
    fs::write(dir.join("main.ceru"), source).unwrap();
    let mut args = vec![
        "build",
        route,
        "main.ceru",
        "--include-sources",
        "-o",
        "image",
    ];
    args.extend(["--call-depth-limit", depth]);
    run(dir, &args);
    package(dir, route);
    transfer(sender, route)
}

#[test]
fn packaged_attempt_recovers_from_division_but_stops_at_the_saved_depth_limit() {
    let source = include_str!("../../examples/runtime_conditions.ceru");
    for (depth, code, stdout) in [
        (2, 1, "0\n"),
        (3, 0, "0\n8\n4\n2\n8\n4\ndivision-by-zero\ncontinued\n"),
    ] {
        let limit = depth.to_string();
        let original = tempfile::tempdir().unwrap();
        fs::write(original.path().join("main.ceru"), source).unwrap();
        let flags = ["--diagnostic-format", "runtime-v1", "--trace", "events"];
        let mut args = vec!["run", "main.ceru", "--call-depth-limit", &limit];
        args.extend(flags);
        let direct = pipe(original.path(), &args, b"");
        assert_eq!(direct.status.code(), Some(code));
        assert_eq!(direct.stdout, stdout.as_bytes());
        if depth == 2 {
            assert!(
                String::from_utf8_lossy(&direct.stderr)
                    .contains("call-v1 reason=depth-limit limit=2")
            );
        }
        let events = fs::read(original.path().join("events")).unwrap();
        drop(original);

        for route in ["ir", "vm"] {
            let kit = release_example(route, source, &limit);
            let dir = kit.path();
            let report = run(dir, &["inspect-release", route, "app", "--json"]);
            let report: Value = serde_json::from_slice(&report).unwrap();
            assert_eq!(
                report["release"]["image"]["limits"]["call_depth_limit"],
                depth
            );

            let image = format!("app/program.{route}.json");
            let mut args = vec!["run-image", route, &image];
            args.extend(flags);
            let replay = pipe(dir, &args, b"");
            assert_eq!(replay.status, direct.status);
            assert_eq!(replay.stdout, direct.stdout);
            assert_eq!(replay.stderr, direct.stderr);
            assert_eq!(fs::read(dir.join("events")).unwrap(), events);
        }
    }
}

#[test]
fn a_changed_index_stop_is_rejected_on_receipt_and_before_repackaging() {
    let source = include_str!("../../examples/runtime_index.ceru");
    for (route, reason) in [
        ("ir", "Stop does not match the guarded operation"),
        ("vm", "invalid VM stop return"),
    ] {
        let kit = release_example(route, source, "4");
        let dir = kit.path();
        let image = format!("app/program.{route}.json");
        let original = fs::read_to_string(dir.join(&image)).unwrap();
        let changed = original.replacen(
            r#""array-index-out-of-bounds""#,
            r#""array-range-out-of-bounds""#,
            1,
        );
        assert!(changed != original);
        fs::write(dir.join(&image), changed).unwrap();
        fail(dir, &["inspect-release", route, "app", "--json"], reason);
        let repack = ["release", route, &image, "--include-sources", "-o", "copy"];
        fail(dir, &repack, reason);
        assert!(!dir.join("copy").exists());
    }
}

#[test]
fn kit_images_keep_their_original_versions_output_and_stop_position() {
    for (route, version, bytes) in [
        (
            "ir",
            26,
            include_bytes!("../fixtures/images/hours.ir26.json").as_slice(),
        ),
        (
            "vm",
            21,
            include_bytes!("../fixtures/images/hours.vm21.json").as_slice(),
        ),
    ] {
        let sender = tempfile::tempdir().unwrap();
        fs::write(sender.path().join("image"), bytes).unwrap();
        package(sender.path(), route);
        let receiver = transfer(sender, route);
        let dir = &receiver.path().join("app");
        let report: Value =
            serde_json::from_slice(&run(dir, &["inspect-release", route, ".", "--json"])).unwrap();
        assert_eq!(report["release"]["image"]["format_version"], version);
        let image = format!("program.{route}.json");
        let output = pipe(
            dir,
            &[
                "run-image",
                route,
                &image,
                "--diagnostic-format",
                "runtime-v1",
            ],
            b"",
        );
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(output.stdout, "朝\0\r\n\n8\n9\n".as_bytes());
        assert_eq!(
            output.stderr,
            b"cerune: runtime-v1 code=array-index-out-of-bounds node=4 bytes=84..97\n"
        );
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn project_names_are_reviewed_without_opening_runtime_files_or_granting_access() {
    const MANIFEST: &str = include_str!("../../examples/project_permissions/Cerune.toml");
    const SOURCE: &str = include_str!("../../examples/project_permissions/src/copy.ceru");
    let policy = format!(
        "{}\nprocess-targets = ['worker']\n# private comment\n",
        include_str!("../../examples/project_permissions/Cerune.permissions.toml")
    );
    for route in ["ir", "vm"] {
        let sender = tempfile::tempdir().unwrap();
        let dir = sender.path();
        fs::create_dir(dir.join("src")).unwrap();
        fs::write(dir.join("src/copy.ceru"), SOURCE).unwrap();
        fs::write(dir.join("Cerune.toml"), MANIFEST).unwrap();
        fs::write(dir.join("Cerune.permissions.toml"), &policy).unwrap();
        run(
            dir,
            &[
                "project",
                "build",
                route,
                "copy",
                "--manifest",
                "Cerune.toml",
                "--allow-read",
                ".",
                "--include-sources",
                "-o",
                "image",
            ],
        );
        fs::remove_file(dir.join("src/copy.ceru")).unwrap();
        let package = [
            "release",
            route,
            "image",
            "--include-sources",
            "--manifest",
            "Cerune.toml",
            "--target",
            "copy",
            "-o",
            "app",
        ];
        fs::write(
            dir.join("Cerune.toml"),
            MANIFEST.replace("copy.ceru", "other.ceru"),
        )
        .unwrap();
        fail(dir, &package, "image entry differs");
        assert!(!dir.join("app").exists());
        fs::write(dir.join("Cerune.toml"), MANIFEST).unwrap();
        run(dir, &package);

        let receiver = transfer(sender, route);
        let dir = receiver.path();
        let report: Value =
            serde_json::from_slice(&run(dir, &["inspect-release", route, "app", "--json"]))
                .unwrap();
        assert_eq!(report["project_checked"], false);
        assert!(!report.to_string().contains("private comment"));
        let project = &report["release"]["project"];
        assert_eq!(project["name"], "copy-note");
        assert_eq!(project["target"], "copy");
        assert_eq!(project["entry"], "src/copy.ceru");
        let digest = sha256(policy.as_bytes());
        assert_eq!(project["permissions"]["sha256"], digest);
        let requests = &project["permissions"]["requests"];
        assert_eq!(requests["file-read"], json!(["note.txt"]));
        assert_eq!(requests["file-create"], json!(["copy.txt"]));
        assert_eq!(requests["process-targets"], json!(["worker"]));
        let operations = report["release"]["image"]["operations"].as_array().unwrap();
        assert!(operations.contains(&json!("file.write-new")));
        assert!(
            report["release"]["image"]["sources"]["files"]
                .as_array()
                .unwrap()
                .len()
                > 1
        );

        let image = format!("app/program.{route}.json");
        fs::write(dir.join("Cerune.toml"), MANIFEST).unwrap();
        let inspect = [
            "inspect-release",
            route,
            "app",
            "--json",
            "--manifest",
            "Cerune.toml",
            "--target",
            "copy",
        ];
        for other in [
            policy.replace("note.txt", "more.txt"),
            format!("{policy}# revision\n"),
        ] {
            fs::write(dir.join("Cerune.permissions.toml"), other).unwrap();
            fail(dir, &inspect, "permissions differ");
        }
        fs::write(dir.join("Cerune.permissions.toml"), &policy).unwrap();
        fs::write(
            dir.join("Cerune.toml"),
            MANIFEST.replace("copy-note", "other-project"),
        )
        .unwrap();
        fail(dir, &inspect, "permissions differ");
        fs::write(dir.join("Cerune.toml"), MANIFEST).unwrap();
        fs::create_dir(dir.join("data")).unwrap();
        fs::write(dir.join("data/note.txt"), "text").unwrap();
        let verified: Value = serde_json::from_slice(&run(dir, &inspect)).unwrap();
        assert_eq!(verified["project_checked"], true);
        fail(
            dir,
            &[
                "run-image",
                route,
                &image,
                "--diagnostic-format",
                "runtime-v1",
            ],
            "code=unconfigured",
        );
        assert!(!dir.join("data/copy.txt").exists());

        let stdout = run(
            dir,
            &[
                "run-image",
                route,
                &image,
                "--manifest",
                "Cerune.toml",
                "--target",
                "copy",
                "--permissions-sha256",
                &digest,
                "--file-root",
                "data",
            ],
        );
        assert_eq!(stdout, b"4\n");
        assert_eq!(fs::read(dir.join("data/copy.txt")).unwrap(), b"text");
        fs::remove_file(dir.join("data/copy.txt")).unwrap();

        // Replacing a recorded name and the checksum list cannot change the
        // declarations in the recipient's explicitly selected project.
        let record = fs::read_to_string(dir.join("app/release.json")).unwrap();
        let altered = record.replace("note.txt", "more.txt");
        let sums = fs::read_to_string(dir.join("app/SHA256SUMS")).unwrap();
        fs::write(dir.join("app/release.json"), &altered).unwrap();
        fail(dir, &inspect, "SHA256SUMS");
        fs::write(
            dir.join("app/SHA256SUMS"),
            sums.replace(&sha256(record.as_bytes()), &sha256(altered.as_bytes())),
        )
        .unwrap();
        fail(dir, &inspect, "permissions differ");
        assert!(!dir.join("data/copy.txt").exists());
    }
}

#[test]
fn incomplete_or_changed_packages_and_run_flags_fail_before_any_output() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let bytes = include_bytes!("../fixtures/images/next.ir6.json");
    fs::write(dir.join("image"), bytes).unwrap();
    let release = ["release", "ir", "image", "--include-sources", "-o", "app"];
    for flags in [
        &["release", "ir", "image", "-o", "app"][..],
        &["release", "vm", "image", "--include-sources", "-o", "app"],
        &[
            "release",
            "ir",
            "image",
            "--include-sources",
            "--include-sources",
            "-o",
            "app",
        ],
        &[
            "release",
            "ir",
            "image",
            "--include-sources",
            "-o",
            "app",
            "--output",
            "other",
        ],
        &[
            "release",
            "ir",
            "image",
            "--include-sources",
            "-o",
            "app",
            "--target",
            "app",
        ],
        &[
            "release",
            "ir",
            "image",
            "--include-sources",
            "-o",
            "app",
            "--file-root",
            ".",
        ],
    ] {
        fail(dir, flags, "cerune:");
        assert!(!dir.join("app").exists());
    }
    let pin = package(dir, "ir");
    fail(dir, &release, "cannot create release directory");
    let inspect = ["inspect-release", "ir", "app"];
    for flags in [
        &["--file-root", "."][..],
        &["--allow-stdin"],
        &["--process-config", "x"],
        &["--trace", "events"],
        &["--", "argument"],
        &["--json", "--json"],
        &["--manifest", "missing"],
        &["--release-sha256", "invalid"],
    ] {
        fail(dir, &[inspect.as_slice(), flags].concat(), "cerune:");
    }
    fail(dir, &["inspect-release", "vm", "app"], "unexpected file");
    assert!(!dir.join("events").exists());
    let app = dir.join("app");
    fs::write(app.join("extra"), "").unwrap();
    fail(dir, &inspect, "unexpected file");
    fs::remove_file(app.join("extra")).unwrap();
    for name in ["program.ir.json", "release.json", "SHA256SUMS"] {
        let path = app.join(name);
        let saved = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        fail(dir, &inspect, name);
        fs::write(&path, saved).unwrap();
    }
    let path = app.join("SHA256SUMS");
    let sums = fs::read_to_string(&path).unwrap();
    fs::write(&path, sums.replace("release.json", "private.json")).unwrap();
    fail(dir, &inspect, "SHA256SUMS");
    fs::write(&path, sums).unwrap();

    let image = app.join("program.ir.json");
    let mut future: Value = serde_json::from_slice(bytes).unwrap();
    future["format_version"] = json!(65535);
    fs::write(&image, serde_json::to_vec(&future).unwrap()).unwrap();
    fail(dir, &inspect, "reader_at_release");
    fs::write(&image, [bytes.as_slice(), b"\n"].concat()).unwrap();
    fail(dir, &inspect, "differs from the inspection");
    fs::File::create(&image)
        .unwrap()
        .set_len(cerune_lang::ir::image::MAX_BYTES as u64 + 1)
        .unwrap();
    fail(dir, &inspect, "size limit");
    #[cfg(unix)]
    {
        fs::remove_file(&image).unwrap();
        std::os::unix::fs::symlink("../image", &image).unwrap();
        fail(dir, &inspect, "regular non-link");
        fs::remove_file(&image).unwrap();
    }
    fs::write(&image, bytes).unwrap();

    let record = fs::read(app.join("release.json")).unwrap();
    let sums = fs::read_to_string(app.join("SHA256SUMS")).unwrap();
    for (field, value) in [
        ("format_version", json!(500)),
        ("semantics_version", json!(999)),
        ("sources", json!({})),
        ("limits", json!({})),
        ("operations", json!([])),
    ] {
        let mut edited: Value = serde_json::from_slice(&record).unwrap();
        edited["image"][field] = value;
        let changed = serde_json::to_vec_pretty(&edited).unwrap();
        fs::write(app.join("release.json"), &changed).unwrap();
        fs::write(
            app.join("SHA256SUMS"),
            sums.replace(&pin, &sha256(&changed)),
        )
        .unwrap();
        fail(dir, &inspect, "differs from the inspection");
    }
    fail(
        dir,
        &["inspect-release", "ir", "app", "--release-sha256", &pin],
        "supplied SHA-256",
    );
}
