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

fn session_trace(w: &Workspace, name: &str) -> Vec<serde_json::Value> {
    let log = fs::read_to_string(w.0.join(name)).unwrap();
    for payload in ["DEMO", "probe-id", "test-err"] {
        assert!(!log.contains(payload));
        let bytes = serde_json::to_string(payload.as_bytes()).unwrap();
        assert!(!log.contains(bytes.trim_matches(['[', ']'])));
    }
    log.lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|row| row["event"] == "task")
        .map(|mut row| {
            // The child can finish between requesting EOF and checking its state.
            if row["operation"] == "session.close_stdin" && row["state"] != "Unknown" {
                assert!(row["state"] == "Pending" || row["state"] == "Ready");
                row.as_object_mut().unwrap().remove("state");
            }
            row
        })
        .collect()
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires CERUNE_TEST_PROCESS_SUPERVISOR"
)]
fn process_cli_saved_sessions_deliver_one_line_then_collect_after_eof() {
    let w = project();
    w.put(
        "src/copy.ceru",
        include_str!("../process_cli/saved_session.ceru"),
    );
    for route in ["ir", "vm"] {
        build_image(&w, route);
        let bare = w.cli("run-image", Path::new(route), &[route]);
        assert!(bare.status.success() && bare.stderr.is_empty(), "{bare:?}");
        assert_eq!(bare.stdout, b"Unconfigured{}\nUnconfigured{}\n");
    }
    let config = crate::process_cli::registered_child(&w);
    w.put("process.json", &config.to_string());

    // The first child writes "done" only after EOF. The second exits mid-line.
    let accepted = format!(
        "Ready{{}}\n{:?}\nUnknown{{}}\ntrue\nReady{{}}\nNone{{}}\nCode{{value: 7}}\n\
         {:?}\n{:?}\n5\nUnknown{{}}\n\
         Unavailable{{}}\n[]\nReady{{}}\nNone{{}}\nCode{{value: 0}}\n{:?}\n[]\n5\nUnknown{{}}\n",
        b"probe-id\r\n", b"probe-id\r\nnext\ndone\n", b"test-err", b"part"
    );
    let denied = "Unavailable{}\n[]\nReady{}\nReason{code: Unregistered{}, phase: Start{}}\n\
                  Absent{}\n[]\n[]\n0\nUnknown{}\n"
        .repeat(2);
    for (target, expected) in [("tool", accepted), ("other", denied)] {
        w.put(
            "Cerune.permissions.toml",
            &format!("schema=1\n[run.copy]\nprocess-targets=['{target}']\n"),
        );
        let digest = pin(&w);
        let log = format!("{target}.trace");
        let direct = run(
            &w,
            Some(&digest),
            &["--process-config", "process.json", "--trace", &log],
        );
        assert!(
            direct.status.success() && direct.stderr.is_empty(),
            "{direct:?}"
        );
        assert_eq!(direct.stdout, expected.as_bytes());
        let events = session_trace(&w, &log);
        assert_eq!(
            events
                .iter()
                .filter(|e| e["operation"] == "process.take")
                .count(),
            2
        );
        if target == "tool" {
            assert_eq!(events[0]["operation"], "session.start");
            assert_eq!(events[1]["operation"], "session.wait_line");
            assert_eq!(events[1]["received"], 10);
            assert_eq!(events[3]["operation"], "session.close_stdin");
            for key in ["node", "file", "start", "end", "ticket", "timeout_ms"] {
                assert_eq!(events[1][key], events[0][key]);
                assert_eq!(events[3][key], events[0][key]);
            }
        }
        for route in ["ir", "vm"] {
            let log = format!("{target}.{route}.trace");
            let saved = run_image(
                &w,
                route,
                &digest,
                &["--process-config", "process.json", "--trace", &log],
            );
            assert_eq!(saved, direct, "{route} {target}");
            assert_eq!(session_trace(&w, &log), events, "{route} {target}");
        }
    }
}

#[test]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires CERUNE_TEST_PROCESS_SUPERVISOR"
)]
fn process_cli_saved_session_rejects_a_copied_ticket_after_deferred_collection() {
    let w = project();
    let source = w.put("src/copy.ceru", include_str!("../process_cli/handoff.ceru"));
    w.put(
        "Cerune.permissions.toml",
        "schema=1\n[run.copy]\nprocess-targets=['tool']\n",
    );
    let digest = pin(&w);
    for route in ["ir", "vm"] {
        build_image(&w, route);
    }
    let config = crate::process_cli::registered_child(&w);
    w.put("process.json", &config.to_string());
    let complete = format!(
        "Ready{{}}\ntrue\nReady{{}}\nReady{{}}\nNone{{}}\nCode{{value: 7}}\n{:?}\n{:?}\n5\n",
        b"probe-id\r\nnext\ndone\n", b"test-err"
    );
    let expected = format!("{complete}{}{complete}", "Unknown{}\n".repeat(4));
    let mut reference = None;
    for route in ["hir", "mir", "ssa", "vm", "saved-ir", "saved-vm"] {
        if route == "saved-ir" {
            fs::remove_file(&source).unwrap();
        }
        let log = format!("{route}.trace");
        for traced in [false, true] {
            let mut args = vec!["--process-config", "process.json"];
            if traced {
                args.extend(["--trace", &log]);
            }
            let output = if let Some(image) = route.strip_prefix("saved-") {
                run_image(&w, image, &digest, &args)
            } else {
                let mut options = vec!["--route", route, "--permissions-sha256", &digest];
                options.extend(args);
                run(&w, None, &options)
            };
            assert!(
                output.status.success() && output.stderr.is_empty(),
                "{route} {traced} {output:?}"
            );
            assert_eq!(output.stdout, expected.as_bytes(), "{route} {traced}");
        }

        let events = session_trace(&w, &log);
        check_handoff(&events, route);
        if let Some(original) = &reference {
            assert_eq!(&events, original, "{route}");
        } else {
            reference = Some(events);
        }
    }
}

fn check_handoff(events: &[serde_json::Value], route: &str) {
    let starts: Vec<_> = events
        .iter()
        .filter(|r| r["operation"] == "session.start")
        .map(|r| r["ticket"].as_u64().unwrap())
        .collect();
    let [first, second] = starts[..] else {
        panic!("unexpected ticket sequence {starts:?}")
    };
    assert!(first > 0 && second > 0 && first != second);
    let source = include_str!("../process_cli/handoff.ceru");
    for r in events {
        let action = &r["action"];
        assert_eq!(action["file"], 1, "{route} {r}");
        assert!(action["node"].is_u64(), "{route} {r}");
        let origin = if r["state"] == "Unknown" {
            action
        } else {
            &events[0]["action"]
        };
        for key in ["node", "file", "start", "end"] {
            assert_eq!(r[key], origin[key], "{route} {r}");
        }
        assert_eq!(r["discarded"], false);
        if r["operation"] == "process.take" {
            assert_eq!(r["sent"], 5);
            assert_eq!(r["received"], 20);
            assert_eq!(r["stderr"], 8);
        }
    }
    // session_trace normalizes the race between closing stdin and child exit.
    let steps: Vec<_> = events
        .iter()
        .map(|r| {
            (
                r["ticket"].as_u64().unwrap(),
                r["operation"].as_str().unwrap(),
                r["state"].as_str().unwrap_or("closed"),
                &source[r["action"]["start"].as_u64().unwrap() as usize
                    ..r["action"]["end"].as_u64().unwrap() as usize],
            )
        })
        .collect();
    let finish = |id| {
        [
            (
                id,
                "session.close_stdin",
                "closed",
                "session::close_stdin(child.id)",
            ),
            (id, "process.wait", "Ready", "jobs::wait(child.id)"),
            (id, "process.wait", "Ready", "jobs::wait(child.id)"),
            (id, "process.status", "Ready", "jobs::poll(child.id)"),
            (id, "process.take", "Ready", "jobs::poll(child.id)"),
        ]
    };
    let start = "session::start(request, 10, 5000)";
    let mut order = vec![
        (first, "session.start", "Pending", start),
        (
            first,
            "session.wait_line",
            "Ready",
            "session::wait_line(child.id)",
        ),
    ];
    order.extend(finish(first));
    order.extend([
        (second, "session.start", "Pending", start),
        (
            first,
            "session.wait_line",
            "Unknown",
            "session::wait_line(old.id)",
        ),
        (first, "process.wait", "Unknown", "jobs::wait(old.id)"),
        (first, "process.cancel", "Unknown", "jobs::cancel(old.id)"),
        (
            first,
            "session.close_stdin",
            "Unknown",
            "session::close_stdin(old.id)",
        ),
        (first, "process.status", "Unknown", "jobs::poll(old.id)"),
        (
            second,
            "session.wait_line",
            "Ready",
            "session::wait_line(current.id)",
        ),
        (
            second,
            "process.status",
            "Pending",
            "jobs::poll(current.id)",
        ),
    ]);
    order.extend(finish(second));
    assert_eq!(steps, order, "{route}");
    // The repeated waits are two calls. Status and take belong to one poll.
    for pair in events.windows(2) {
        if pair[1]["operation"] == "process.take" {
            assert_eq!(pair[0]["action"], pair[1]["action"], "{route}");
        }
        if pair[0]["operation"] == "process.wait" && pair[1]["operation"] == "process.wait" {
            assert_ne!(
                pair[0]["action"]["node"], pair[1]["action"]["node"],
                "{route}"
            );
            assert_ne!(
                pair[0]["action"]["start"], pair[1]["action"]["start"],
                "{route}"
            );
        }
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
