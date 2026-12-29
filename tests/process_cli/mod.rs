use super::Workspace;
#[cfg(any(windows, target_os = "linux"))]
use super::process;
use serde_json::{Value, json};
#[cfg(any(windows, target_os = "linux"))]
use std::{
    fs,
    process::{Command, Stdio},
    time::Duration,
};

#[cfg(any(windows, target_os = "linux"))]
mod repolarium;
#[cfg(any(windows, target_os = "linux"))]
mod session;

const EXAMPLE: &str = include_str!("../../examples/process_execution/registered.ceru");
const ROUTES: &[(&str, &[&str])] = &[
    ("run", &[]),
    ("run-ir", &[]),
    ("run-mir", &[]),
    ("run-mir", &["--ssa"]),
    ("run-vm", &[]),
];
fn config(w: &Workspace) -> Value {
    json!({
        "schema":"cerune-process-v1", "platform":std::env::consts::OS,
        "linux_supervisor": if cfg!(target_os="linux") { Some(w.0.join("supervisor")) } else { None },
        "limits":{"arguments":32,"argument_bytes":16384,"stdin_bytes":1024,
            "output_bytes":1024,"timeout_ms":10000,"cleanup_timeout_ms":5000},
        "transfer_bytes":32768,
        "targets":[{"name":"tool","executable":w.0.join("missing-child"),
            "directory":w.0,"environment":[]}]
    })
}
fn reject(w: &Workspace, text: &str, expected: &str) {
    let entry = w.put("main.ceru", "print(999);");
    let config = w.put("config.json", text);
    let out = w.cli(
        "run",
        &entry,
        &["--process-config", config.to_str().unwrap()],
    );
    assert!(!out.status.success(), "{text}");
    assert!(out.stdout.is_empty());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains(expected), "{error}");
    assert!(!error.contains("secret-env-value"), "{error}");
}
#[test]
fn rejects_invalid_configuration_before_execution() {
    let w = Workspace::new();
    reject(&w, "{", "invalid configuration");
    reject(&w, &" ".repeat(1024 * 1024 + 1), "exceeds 1 MiB");
    let entry = w.put("main.ceru", "print(999);");
    let invalid_utf8 = w.0.join("invalid-utf8.json");
    std::fs::write(&invalid_utf8, b"{\"schema\":\"\xff\"}").unwrap();
    let out = w.cli(
        "run",
        &entry,
        &["--process-config", invalid_utf8.to_str().unwrap()],
    );
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("invalid configuration")
    );
    let base = config(&w);
    for invalid in [json!(0), json!(null), json!(-1), json!(0.5), json!("512")] {
        let mut bad = base.clone();
        bad["limits"]["memory_bytes"] = invalid;
        reject(&w, &bad.to_string(), "invalid configuration");
    }
    reject(
        &w,
        &base.to_string().replace(
            "\"transfer_bytes\":32768",
            "\"transfer_bytes\":18446744073709551616",
        ),
        "invalid configuration",
    );
    for (pointer, value, expected) in [
        ("/schema", json!("future"), "unsupported schema"),
        (
            "/platform",
            json!("different-host"),
            "platform does not match",
        ),
        ("/limits/arguments", json!(4097), "argument limits"),
        ("/limits/argument_bytes", json!(16385), "argument limits"),
        ("/limits/timeout_ms", json!(0), "time limits"),
        ("/limits/cleanup_timeout_ms", json!(0), "time limits"),
        ("/transfer_bytes", json!(-1), "invalid configuration"),
        ("/limits/stdin_bytes", json!(1.5), "invalid configuration"),
        (
            "/targets/0/environment",
            json!([["KEY", "secret-env-value", "extra"]]),
            "invalid configuration",
        ),
    ] {
        let mut v = base.clone();
        *v.pointer_mut(pointer).unwrap() = value;
        reject(&w, &v.to_string(), expected);
    }
    for pointer in ["/schema", "/limits", "/targets"] {
        let mut v = base.clone();
        v.as_object_mut().unwrap().remove(&pointer[1..]);
        reject(&w, &v.to_string(), "invalid configuration");
    }
    let mut v = base.clone();
    v["unknown"] = json!("secret-env-value");
    reject(&w, &v.to_string(), "invalid configuration");
    let duplicated = base
        .to_string()
        .replacen('{', r#"{"schema":"cerune-process-v1","#, 1);
    reject(&w, &duplicated, "invalid configuration");
}
#[test]
fn flags_and_delimiter_remain_explicit() {
    let w = Workspace::new();
    let entry = w.put("main.ceru", "print(999);");
    for args in [
        vec!["--process-config"],
        vec!["--process-config", ""],
        vec!["--process-config", "--file-root"],
        vec!["--process-config", "one", "--process-config", "two"],
        vec!["--process-config", "does-not-exist.json"],
    ] {
        let out = w.cli("run", &entry, &args);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    let entry = w.put(
        "arguments.ceru",
        r#"import "std:env" as e; print(e::arg(0)); print(e::arg(1));"#,
    );
    for (route, options) in ROUTES {
        let mut args = options.to_vec();
        args.extend(["--", "--process-config", "literal.json"]);
        let out = w.cli(route, &entry, &args);
        assert!(out.status.success(), "{:?}", out);
        assert_eq!(
            out.stdout,
            b"Value{text: \"--process-config\"}\nValue{text: \"literal.json\"}\n"
        );
    }
    let out = w.cli("emit-ir", &entry, &["--process-config", "config.json"]);
    assert!(!out.status.success());
}
#[test]
#[cfg(any(windows, target_os = "linux"))]
fn registration_validation_and_unregistered_results() {
    let w = Workspace::new();
    let base = config(&w);
    for (pointer, value) in [
        ("/targets/0/executable", json!("relative-tool")),
        ("/targets/0/directory", json!("relative-dir")),
        ("/targets/0/name", json!("")),
        ("/targets/0/name", json!("bad\u{0}name")),
        ("/targets/0/environment", json!([["A", "1"], ["A", "2"]])),
        (
            "/targets/0/environment",
            json!([["A=B", "secret-env-value"]]),
        ),
    ] {
        let mut v = base.clone();
        *v.pointer_mut(pointer).unwrap() = value;
        reject(&w, &v.to_string(), "registration");
    }
    let mut v = base.clone();
    v["targets"] = json!([v["targets"][0].clone(), v["targets"][0].clone()]);
    reject(&w, &v.to_string(), "Duplicate");
    if cfg!(target_os = "linux") {
        v = base.clone();
        v["linux_supervisor"] = Value::Null;
        reject(&w, &v.to_string(), "linux_supervisor is required");
        v["linux_supervisor"] = json!("relative");
        reject(&w, &v.to_string(), "supervisor");
    } else {
        v = base.clone();
        v["linux_supervisor"] = json!("/unused");
        reject(&w, &v.to_string(), "not accepted on Windows");
        v = base.clone();
        v["targets"][0]["environment"] = json!([["A", "1"], ["a", "2"]]);
        reject(&w, &v.to_string(), "Duplicate");
    }
    v = base;
    v["targets"] = json!([]);
    let text = v.to_string();
    let padded = format!("{}{}", text, " ".repeat(1024 * 1024 - text.len()));
    let cfg = w.put("empty.json", &padded);
    let entry = w.put("main.ceru", EXAMPLE);
    for (route, options) in ROUTES {
        let mut args = options.to_vec();
        args.extend(["--process-config", cfg.to_str().unwrap()]);
        let out = w.cli(route, &entry, &args);
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains("Unregistered{}"), "{text}");
        assert!(text.ends_with("continued\n"));
    }
}
#[test]
#[cfg(not(any(windows, target_os = "linux")))]
fn unsupported_host_is_explicit_and_missing_connection_still_works() {
    let w = Workspace::new();
    reject(&w, &config(&w).to_string(), "unsupported host platform");
    let entry = w.put("main.ceru", EXAMPLE);
    let out = w.cli("run", &entry, &[]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("Unconfigured{}")
    );
}
#[cfg(any(windows, target_os = "linux"))]
pub(super) fn registered_child(w: &Workspace) -> Value {
    let child_source = w.put("child.rs", include_str!("../support/process_child.rs"));
    let child = w.0.join(if cfg!(windows) { "child.exe" } else { "child" });
    let compiled = process::bounded_output(
        Command::new("rustc")
            .arg("--edition=2024")
            .arg(&child_source)
            .arg("-o")
            .arg(&child),
        &w.0,
        "compile child",
        Duration::from_secs(60),
    )
    .unwrap();
    assert!(compiled.status.success(), "{compiled:?}");
    let mut cfg = config(w);
    cfg["limits"]["memory_bytes"] = json!(536870912);
    cfg["targets"][0]["executable"] = json!(child);
    cfg["targets"][0]["environment"] = json!([["CERUNE_CHILD_VALUE", "日本語\r\n"]]);
    if cfg!(target_os = "linux") {
        cfg["linux_supervisor"] = json!(
            std::env::var("CERUNE_TEST_PROCESS_SUPERVISOR")
                .expect("set the absolute path of the explicitly built supervisor")
        );
    }
    w.put("child-directory-marker", "registered cwd");
    cfg
}

#[test]
#[cfg(any(windows, target_os = "linux"))]
#[cfg_attr(
    target_os = "linux",
    ignore = "requires CERUNE_TEST_PROCESS_SUPERVISOR; run explicitly in subprocess OS CI"
)]
fn os_connections_preserve_results_and_other_execution_resources() {
    let w = Workspace::new();
    let cfg = registered_child(&w);
    let config_path = w.put("config.json", &cfg.to_string());
    let entry = w.put(
        "example.ceru",
        &EXAMPLE.replace("\"echo\"", "\"check-memory\""),
    );
    for (route, options) in ROUTES {
        let mut args = options.to_vec();
        args.extend(["--process-config", config_path.to_str().unwrap()]);
        let out = process::bounded_output(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .arg(route)
                .arg(&entry)
                .args(&args)
                .env("CERUNE_PARENT_SENTINEL", "not inherited"),
            &w.0,
            "registered example",
            Duration::from_secs(30),
        )
        .unwrap();
        assert!(out.status.success(), "{route} {options:?}: {out:?}");
        assert_eq!(
            out.stdout,
            include_bytes!("../../examples/process_execution/registered.stdout")
        );
        assert!(out.stderr.is_empty(), "{out:?}");
    }
    check_tasks(&w, &config_path);
    // Run the same child through a named application, then leave only another name approved.
    w.put(
        "Cerune.toml",
        include_str!("../../examples/project_permissions/Cerune.toml"),
    );
    let (imports, body) = EXAMPLE.split_once("request:").unwrap();
    w.put(
        "src/copy.ceru",
        &format!("{imports}fn main() -> void {{ request:{body} }}"),
    );
    for route in ["ir", "vm"] {
        let build = w.cli(
            "project",
            std::path::Path::new("build"),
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
        assert!(build.status.success(), "{build:?}");
    }
    for name in ["tool", "other"] {
        w.put(
            "Cerune.permissions.toml",
            &format!("schema=1\n[run.copy]\nprocess-targets=[\"{name}\"]\n"),
        );
        let plan = w.cli(
            "project",
            std::path::Path::new("plan"),
            &["copy", "--manifest", "Cerune.toml", "--json"],
        );
        assert!(plan.status.success(), "{plan:?}");
        let plan: Value = serde_json::from_slice(&plan.stdout).unwrap();
        let pin = plan["run_permissions"]["sha256"].as_str().unwrap();
        for route in ["hir", "mir", "ssa", "vm", "saved-ir", "saved-vm"] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_cerune"));
            command.current_dir(&w.0);
            if let Some(image) = route.strip_prefix("saved-") {
                command.args([
                    "run-image",
                    image,
                    image,
                    "--manifest",
                    "Cerune.toml",
                    "--target",
                    "copy",
                ]);
            } else {
                command.args([
                    "project",
                    "run",
                    "copy",
                    "--manifest",
                    "Cerune.toml",
                    "--allow-read",
                    ".",
                    "--route",
                    route,
                ]);
            }
            let output = process::bounded_output(
                command
                    .args([
                        "--permissions-sha256",
                        pin,
                        "--process-config",
                        "config.json",
                    ])
                    .env("CERUNE_PARENT_SENTINEL", "not inherited"),
                &w.0,
                "project child",
                Duration::from_secs(30),
            )
            .unwrap();
            assert!(
                output.status.success() && output.stderr.is_empty(),
                "{output:?}"
            );
            if name == "tool" {
                assert_eq!(
                    output.stdout,
                    include_bytes!("../../examples/process_execution/registered.stdout")
                );
            } else {
                let text = String::from_utf8(output.stdout).unwrap();
                assert!(
                    text.contains("Unregistered{}") && text.ends_with("continued\n"),
                    "{text}"
                );
            }
        }
    }
    // 起動後の資源とは別に、設定と要求の上限を検査します。
    for (label, change, expected) in [
        ("not-found", "path", "NotFound{}"),
        ("reservation", "transfer", "OutputBudget{}"),
        ("request", "request", "RequestLimit{}"),
        ("output", "output", "OutputLimit{}"),
        ("timeout", "timeout", "Timeout{}"),
    ] {
        let mut value = cfg.clone();
        let mut source = EXAMPLE.to_owned();
        match change {
            "path" => value["targets"][0]["executable"] = json!(w.0.join("missing-child")),
            "transfer" => value["transfer_bytes"] = json!(0),
            "request" => value["limits"]["stdin_bytes"] = json!(0),
            "output" => source = source.replace("stdout_limit: 32", "stdout_limit: 2"),
            "timeout" => {
                source = source
                    .replace(
                        r#"["echo", "", "日本語", "a\"b", "tail\\", "--"]"#,
                        r#"["sleep"]"#,
                    )
                    .replace("timeout_ms: 10000", "timeout_ms: 200")
            }
            _ => unreachable!(),
        }
        let entry = w.put("failure.ceru", &source);
        let config_path = w.put("failure.json", &value.to_string());
        for (route, options) in ROUTES {
            let mut args = options.to_vec();
            args.extend(["--process-config", config_path.to_str().unwrap()]);
            let out = w.cli(route, &entry, &args);
            assert!(out.status.success(), "{label}/{route}: {out:?}");
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(text.contains(expected), "{label}/{route}: {text}");
            assert!(
                text.starts_with("before\n") && text.ends_with("continued\n"),
                "{text}"
            );
        }
    }
    let example_body = EXAMPLE
        .lines()
        .filter(|line| !line.starts_with("import "))
        .collect::<Vec<_>>()
        .join("\n");
    let combined = format!(
        r#"import "std:process" as types;
import "std:process::run" as process;
import "std:io" as io;
import "std:env" as env;
import "std:fs" as fs;
print(io::read_line(64));
print(env::arg(0));
print(fs::read_text("payload",64));
{example_body}
flush();
"#
    );
    w.put("payload", "file value");
    let stdin = w.put("stdin", "input\n");
    let entry = w.put("combined.ceru", &combined);
    for (route, options) in ROUTES {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
        cmd.arg(route).arg(&entry).args(*options).args([
            "--process-config",
            config_path.to_str().unwrap(),
            "--file-root",
            w.0.to_str().unwrap(),
            "--call-depth-limit",
            "8",
            "--",
            "argument",
        ]);
        let out = process::bounded_output_with_stdin(
            &mut cmd,
            &w.0,
            "combined resources",
            Duration::from_secs(30),
            Stdio::from(fs::File::open(&stdin).unwrap()),
        )
        .unwrap();
        assert!(out.status.success(), "{out:?}");
        let mut expected =
            b"Line{text: \"input\\n\"}\nValue{text: \"argument\"}\nfile value\n".to_vec();
        expected.extend(include_bytes!(
            "../../examples/process_execution/registered.stdout"
        ));
        assert_eq!(out.stdout, expected);
        assert!(out.stderr.is_empty(), "{out:?}");
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) const AFTER_CANCEL: &[u8] =
    b"before\nBusy{}\nCode{value: 0}\nfalse\nYes{}\ncancelled\nUnknown{}\nCode{value: 7}\ncontinued\n";

#[cfg(any(windows, target_os = "linux"))]
fn check_tasks(w: &Workspace, config: &std::path::Path) {
    let source = include_str!("../../examples/process_execution/async_registered.ceru");
    let example = w.put("task.ceru", source);
    let cancel = w.put("cancel.ceru", include_str!("cancel.ceru"));
    let close = w.put("close.ceru", r#"
import "std:process" as p;
import "std:process::task" as jobs;
request: = p::Request { target: "tool", arguments: array_copy(["sleep"]), stdin: array_repeat::<u8>(0u8, 0), stdout_limit: 32, stderr_limit: 32, timeout_ms: 10000 };
print(jobs::start(request).state);
"#);
    for (route, args) in ROUTES {
        let trace = w.0.join("close.jsonl");
        let mut flags = args.to_vec();
        flags.extend([
            "--process-config",
            config.to_str().unwrap(),
            "--trace",
            trace.to_str().unwrap(),
        ]);
        let early = w.cli(route, &close, &flags);
        assert!(early.status.success(), "{route} {args:?} {early:?}");
        assert_eq!(early.stdout, b"Pending{}\n");
        let log = fs::read_to_string(&trace).unwrap();
        fs::remove_file(&trace).unwrap();
        let records: Vec<_> = log
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|r| r["event"] == "task")
            .collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["state"], "Pending");
        assert_eq!(records[1]["state"], "Cancelled");
        assert_eq!(records[1]["discarded"], true);
        assert!(records[1].get("action").is_none());
        for key in ["node", "start", "end", "ticket", "timeout_ms"] {
            assert_eq!(records[0][key], records[1][key]);
        }
        let waited = w.cli(route, &example, &flags);
        assert!(waited.status.success(), "{route} {args:?} {waited:?}");
        assert_eq!(
            waited.stdout,
            include_bytes!("../../examples/process_execution/registered.stdout")
        );
        let events: Vec<Value> = fs::read_to_string(&trace)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|r| r["event"] == "task")
            .collect();
        fs::remove_file(&trace).unwrap();
        assert_eq!(events.len(), 4);
        for (event, name) in events.iter().zip([
            "process.start",
            "process.wait",
            "process.status",
            "process.take",
        ]) {
            assert_eq!(event["operation"], name);
            for key in ["node", "start", "end", "ticket", "timeout_ms"] {
                assert_eq!(event[key], events[0][key]);
            }
        }
        assert_eq!(events[1]["state"], "Ready");
        for (event, call) in events.iter().zip([
            "jobs::start(request)",
            "jobs::wait(ticket.id)",
            "jobs::poll(ticket.id)",
            "jobs::poll(ticket.id)",
        ]) {
            let pos = source.find(call).unwrap();
            assert_eq!(event["action"]["start"], pos);
            assert_eq!(event["action"]["end"], pos + call.len());
            assert_eq!(event["action"]["file"], event["file"]);
        }
        assert_eq!(events[2]["action"], events[3]["action"]);
        let invoke = |file: &std::path::Path| {
            let mut options = args.to_vec();
            options.extend(["--process-config", config.to_str().unwrap()]);
            let out = w.cli(route, file, &options);
            assert!(out.status.success(), "{route} {args:?} {out:?}");
            out.stdout
        };
        assert_eq!(
            invoke(&example),
            include_bytes!("../../examples/process_execution/registered.stdout")
        );
        assert_eq!(invoke(&cancel), AFTER_CANCEL);
        fs::remove_file(w.0.join("running-child")).unwrap();
    }
}

#[test]
fn pipe_input_hash_and_execution() {
    use std::process::{Command, Stdio};
    let w = Workspace::new();
    let invoke = |args: &[&str], bytes: &[u8]| {
        let input = w.0.join("stream");
        std::fs::write(&input, bytes).unwrap();
        super::process::bounded_output_with_stdin(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args(args)
                .current_dir(&w.0),
            &w.0,
            "pipe",
            std::time::Duration::from_secs(20),
            Stdio::from(std::fs::File::open(input).unwrap()),
        )
        .unwrap()
    };
    let result = invoke(&["digest", "--stdin"], b"abc");
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n"
    );
    let result = invoke(&["digest", "--compiler"], b"");
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_cerune")).unwrap();
    let expected: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(result.stdout, format!("{expected}\n").as_bytes());
    let valid = r#"import "std:io" as io;
match io::read_line(16) {
    io::ReadLine::Line { text: t } => { print("unexpected"); },
    io::ReadLine::End {} => { print("海"); },
}"#;
    let mut diagnostic = None;
    w.put("local.ceru", "pub fn value() -> i64 { return 77; }");
    for (route, options) in ROUTES {
        let mut args = vec![*route, "--source-stdin"];
        args.extend_from_slice(options);
        args.extend(["--diagnostic-format", "runtime-v1"]);
        let out = invoke(&args, valid.as_bytes());
        assert!(out.status.success(), "{route} {out:?}");
        assert_eq!(out.stdout, "海\n".as_bytes());
        let out = invoke(&args, "print(\"海\"); n:i32=0; print(5 / n);".as_bytes());
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(out.stdout, "海\n".as_bytes());
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(
            error.contains("runtime-v1 code=division-by-zero") && error.contains("bytes=29..34"),
            "{error}"
        );
        assert_eq!(diagnostic.get_or_insert(error.clone()), &error);
        let out = invoke(
            &args,
            br#"import "local.ceru" as module; print(module::value());"#,
        );
        assert!(!out.status.success() && out.stdout.is_empty(), "{route}");
    }
    let args = ["run", "--source-stdin"];
    for bytes in [vec![255], vec![32; 1024 * 1024 + 1]] {
        let out = invoke(&args, &bytes);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    assert!(invoke(&args, &vec![32; 1024 * 1024]).status.success());
    for flag in [
        "--file-root",
        "--process-config",
        "--tcp-config",
        "--ffi-config",
    ] {
        let out = invoke(&["run", "--source-stdin", flag, "unused"], b"print(1);");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("accepts no"),
            "{out:?}"
        );
    }
}
