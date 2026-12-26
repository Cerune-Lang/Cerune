use super::*;
use std::fs;

fn build_image(w: &Workspace, route: &str) {
    let out = w.cli(
        "project",
        Path::new("build"),
        &[
            route,
            "copy",
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--include-sources",
            "-o",
            route,
        ],
    );
    assert!(out.status.success(), "{out:?}");
}

fn replay(w: &Workspace, route: &str, digest: &str, extra: &[&str]) -> Output {
    let mut args = vec!["--file-root", "data"];
    args.extend_from_slice(extra);
    run_image(w, route, digest, &args)
}

fn run_image(w: &Workspace, route: &str, digest: &str, extra: &[&str]) -> Output {
    let mut args = vec![
        route,
        "--manifest",
        "Cerune.toml",
        "--target",
        "copy",
        "--permissions-sha256",
        digest,
        "--diagnostic-format",
        "runtime-v1",
    ];
    args.extend_from_slice(extra);
    w.cli("run-image", Path::new(route), &args)
}

#[test]
fn image_files_require_an_explicit_matching_project_and_policy() {
    let w = project();
    w.put("src/copy.ceru", SOURCE);
    let digest = pin(&w);
    for route in ["ir", "vm"] {
        build_image(&w, route);
        let exec = |args: &[&str]| w.cli("run-image", Path::new(route), args);
        failure(
            exec(&[route, "--diagnostic-format", "runtime-v1"]),
            "code=unconfigured",
        );
        failure(exec(&[route, "--file-root", "data"]), "usage:");
        failure(
            exec(&[
                "--image-stdin",
                "--manifest",
                "Cerune.toml",
                "--target",
                "copy",
                "--permissions-sha256",
                &digest,
                "--file-root",
                "data",
            ]),
            "usage:",
        );
        failure(
            exec(&[
                route,
                "--manifest",
                "Cerune.toml",
                "--target",
                "copy",
                "--file-root",
                "data",
            ]),
            "usage:",
        );
        failure(
            replay(&w, route, &digest, &["--file-root", "data"]),
            "usage:",
        );
        failure(
            replay(&w, route, &"0".repeat(64), &[]),
            "differ from the approved",
        );
        w.put("Cerune.permissions.toml", &format!("{POLICY}\n# revised"));
        failure(replay(&w, route, &digest, &[]), "differ from the approved");
        w.put("Cerune.permissions.toml", POLICY);
        w.put(
            "Cerune.toml",
            &MANIFEST.replace("src/copy.ceru", "src/other.ceru"),
        );
        failure(replay(&w, route, &digest, &[]), "image entry differs");
        w.put(
            "Cerune.toml",
            &MANIFEST.replace("run-permissions = true", ""),
        );
        failure(replay(&w, route, &digest, &[]), "run-permissions enabled");
        w.put("Cerune.toml", MANIFEST);
        assert!(!w.0.join("data").exists());
    }
}

#[test]
fn image_process_permissions_are_checked_before_opening_configuration() {
    let w = project();
    w.put("src/copy.ceru", SOURCE);
    for route in ["ir", "vm"] {
        build_image(&w, route);
        let exec = |args: &[&str]| w.cli("run-image", Path::new(route), args);
        let policy = "schema=1\n[run.copy]\nprocess-targets=['compiler']\n";
        w.put("Cerune.permissions.toml", policy);
        let hash = pin(&w);
        let run = |file: &str, digest: &str, extra: &[&str]| {
            let mut args = vec![
                file,
                "--manifest",
                "Cerune.toml",
                "--target",
                "copy",
                "--permissions-sha256",
                digest,
                "--process-config",
                "missing.json",
            ];
            args.extend_from_slice(extra);
            exec(&args)
        };
        failure(exec(&[route, "--process-config", "missing.json"]), "usage:");
        failure(run("--image-stdin", &hash, &[]), "usage:");
        failure(
            run(route, &hash, &["--process-config", "other.json"]),
            "usage:",
        );
        failure(run(route, &"0".repeat(64), &[]), "differ from the approved");
        failure(
            run(route, &hash, &["--file-root", "data"]),
            "requests no runtime files",
        );
        w.put("Cerune.permissions.toml", POLICY);
        failure(run(route, &pin(&w), &[]), "requests no process targets");
        assert!(!w.0.join("data").exists());
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires CERUNE_TEST_PROCESS_SUPERVISOR"
)]
fn process_cli_saved_tasks_check_the_target_and_consume_each_result_once() {
    let w = project();
    let source = include_str!("../../examples/process_execution/async_registered.ceru").replace(
        r#"print("continued");"#,
        r#"print("continued"); print(jobs::poll(ticket.id)); print(jobs::cancel(ticket.id));"#,
    );
    w.put("src/copy.ceru", &source);
    for route in ["ir", "vm"] {
        build_image(&w, route);
    }
    let config = crate::process_cli::registered_child(&w);
    w.put("process.json", &config.to_string());
    let registered = include_str!("../../examples/process_execution/registered.stdout");
    let denied =
        "before\nReason{code: Unregistered{}, phase: Start{}}\nAbsent{}\n[]\n[]\n0\ncontinued\n";
    for (name, output) in [("tool", registered), ("other", denied)] {
        w.put(
            "Cerune.permissions.toml",
            &format!("schema=1\n[run.copy]\nprocess-targets=['{name}']\n"),
        );
        let digest = pin(&w);
        let trace = format!("{name}.trace");
        let original = run(
            &w,
            Some(&digest),
            &["--process-config", "process.json", "--trace", &trace],
        );
        assert!(
            original.status.success() && original.stderr.is_empty(),
            "{original:?}"
        );
        assert_eq!(
            original.stdout,
            format!("{output}Unknown{{}}\nUnknown{{}}\n").as_bytes()
        );
        let expected = fs::read(w.0.join(trace)).unwrap();
        for route in ["ir", "vm"] {
            let replay_trace = format!("{name}.{route}.trace");
            let saved = run_image(
                &w,
                route,
                &digest,
                &["--process-config", "process.json", "--trace", &replay_trace],
            );
            assert_eq!(saved, original, "{route} {name}");
            assert_eq!(fs::read(w.0.join(replay_trace)).unwrap(), expected);
        }
    }

    // Repeat a real cancellation with the entry source removed at replay.
    // The synchronous child waits for the background child's marker.
    w.put("src/copy.ceru", include_str!("../process_cli/cancel.ceru"));
    w.put(
        "Cerune.permissions.toml",
        "schema=1\n[run.copy]\nprocess-targets=['tool']\n",
    );
    let digest = pin(&w);
    for route in ["ir", "vm"] {
        fs::remove_file(w.0.join(route)).unwrap();
        build_image(&w, route);
    }
    fs::remove_file(w.0.join("src/copy.ceru")).unwrap();
    for route in ["ir", "vm"] {
        let out = run_image(&w, route, &digest, &["--process-config", "process.json"]);
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{route}: {out:?}"
        );
        assert_eq!(out.stdout, crate::process_cli::AFTER_CANCEL);
        fs::remove_file(w.0.join("running-child")).unwrap();
    }
}

#[test]
fn images_match_project_files_and_stop_locations_without_source_access() {
    let text = "桜\0\r\n".as_bytes();
    let binary = &[0, 255, 13, 10];
    let source = SOURCE
        .replace("4096", "6")
        .replace("text: string", "print(7);\n    text: string");
    let bytes = r#"import "std:fs::bytes" as fs;
fn main() -> void {
    print(7);
    data: [u8] = fs::read_bytes("note.txt", 4);
    fs::write_bytes_new("copy.txt", data, 4);
    print(4);
}"#;
    for (program, input, error) in [
        (source.as_str(), text, ""),
        (bytes, binary, ""),
        (bytes, &[][..], ""),
        (source.as_str(), binary, "invalid-utf8"),
        (source.as_str(), b"1234567", "limit-exceeded"),
        (bytes, binary, "already-exists"),
        (
            &source.replace("note.txt", "copy.txt"),
            text,
            "permission-denied",
        ),
        (
            &bytes.replace("copy.txt", "other.bin"),
            binary,
            "permission-denied",
        ),
    ] {
        let w = project();
        w.put("src/copy.ceru", program);
        let digest = pin(&w);
        let prepare = |w: &Workspace| {
            let note = w.put("data/note.txt", "");
            fs::write(note, input).unwrap();
            if error == "already-exists" {
                w.put("data/copy.txt", "keep");
            }
        };
        prepare(&w);
        let original = run(
            &w,
            Some(&digest),
            &[
                "--file-root",
                "data",
                "--diagnostic-format",
                "runtime-v1",
                "--trace",
                "trace",
            ],
        );
        let expected = if error == "already-exists" {
            Some(b"keep".to_vec())
        } else if error.is_empty() {
            Some(input.to_vec())
        } else {
            None
        };
        assert_eq!(original.status.success(), error.is_empty(), "{original:?}");
        if !error.is_empty() {
            assert_eq!(original.stdout, b"7\n");
            let record = String::from_utf8_lossy(&original.stderr);
            assert!(
                record.contains(&format!("code={error}"))
                    && record.contains("node=")
                    && record.contains("bytes="),
                "{record}"
            );
        }
        assert_eq!(fs::read(w.0.join("data/copy.txt")).ok(), expected);
        for route in ["ir", "vm"] {
            build_image(&w, route);
            let isolated = project();
            prepare(&isolated);
            fs::copy(w.0.join(route), isolated.0.join(route)).unwrap();
            let result = replay(&isolated, route, &digest, &["--trace", "trace"]);
            assert_eq!(result, original, "{route} {error}");
            assert_eq!(
                fs::read(isolated.0.join("trace")).unwrap(),
                fs::read(w.0.join("trace")).unwrap()
            );
            assert_eq!(fs::read(isolated.0.join("data/copy.txt")).ok(), expected);
            assert_eq!(fs::read(isolated.0.join("data/note.txt")).unwrap(), input);
            assert!(!isolated.0.join("data/other.bin").exists());
        }
    }
}
