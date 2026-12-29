use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpListener},
    process::Command,
    thread,
    time::Duration,
};

#[path = "tcp_client/lease.rs"]
mod lease;

#[path = "tcp_client/tasks.rs"]
mod tasks;

#[cfg(not(feature = "tls"))]
#[test]
fn secure_config_requires_tls_before_any_execution_or_trace() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("private-config.json");
    let trace = tmp.path().join("history.jsonl");
    let config = serde_json::json!({
        "schema":"cerune-tcp-config-v3","endpoints":[],"listeners":[],
        "https":[{"name":"checks","server_name":"private.example","address":"127.0.0.1:1",
            "path":"/private-path","send_bytes":256,"receive_bytes":4096,"timeout_ms":100}]
    });
    fs::write(&path, config.to_string()).unwrap();
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args([route, "examples/network/https.ceru"])
            .args(flags)
            .arg("--tcp-config")
            .arg(&path)
            .arg("--trace")
            .arg(&trace)
            .arg("--trace-tcp")
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty() && !trace.exists());
        assert_eq!(
            String::from_utf8(output.stderr).unwrap().trim(),
            "cerune: tcp-config-v1: cerune-tcp-config-v3 requires a runtime built with --features tls"
        );
    }
}

#[cfg(feature = "tls")]
#[path = "tcp_client/tls.rs"]
mod tls;

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/network/echo.ceru");

#[test]
fn tasks_match_sync_including_incomplete_reads() {
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/network/async_echo.ceru"
    );
    for (route, args) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for reply in REPLIES {
            echo_exchange(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .args([route, source])
                    .args(args),
                reply,
            );
        }
    }
}

#[test]
fn example_uses_first_read_then_exact_and_keeps_a_short_eof_prefix() {
    for (command, options) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for reply in REPLIES {
            echo_exchange(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .args([command, EXAMPLE])
                    .args(options),
                reply,
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    Complete,
    MissingGreeting,
    EarlyEof,
    Timeout,
}

const REPLIES: [Reply; 4] = [
    Reply::Complete,
    Reply::MissingGreeting,
    Reply::EarlyEof,
    Reply::Timeout,
];

fn echo_exchange(command: &mut Command, reply: Reply) {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("tcp.json");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({
            "schema":"cerune-tcp-config-v1","endpoints":[{"name":"echo","address":address,
            "send_bytes":4,"receive_bytes":100,"timeout_ms":if reply==Reply::Timeout{1000}else{3000}}]
        }))
        .unwrap(),
    )
    .unwrap();
    let peer = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        if reply == Reply::MissingGreeting {
            // The client returns before sending any data. Only a clean EOF is valid.
            socket.shutdown(Shutdown::Write).unwrap();
            assert_eq!(socket.read(&mut [0; 1]).unwrap(), 0);
            return;
        }
        socket.write_all(&[42]).unwrap();
        let mut data = [0; 4];
        socket.read_exact(&mut data).unwrap();
        assert_eq!(data, [0, 255, 13, 10]);
        socket.write_all(&data[..2]).unwrap();
        if reply == Reply::Complete {
            socket.write_all(&data[2..]).unwrap();
        }
        if reply != Reply::Timeout {
            socket.shutdown(Shutdown::Write).unwrap();
        }
        assert_eq!(socket.read(&mut data).unwrap(), 0);
    });
    let result = command
        .arg("--tcp-config")
        .arg(config)
        .arg("--")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let expected = match reply {
        Reply::Complete => "[42]\n[0, 255, 13, 10]\n4\nfalse\nOk{}\n",
        Reply::MissingGreeting => "[]\nmissing greeting\nOk{}\n",
        Reply::EarlyEof => "[42]\n[0, 255]\n2\ntrue\nOk{}\n",
        Reply::Timeout => "[42]\n[0, 255]\n2\nfalse\nTimedOut{}\nOk{}\n",
    };
    assert_eq!(
        String::from_utf8(result.stdout).unwrap(),
        expected,
        "{command:?}"
    );
    peer.join().unwrap();
}

fn traced_echo_exchange(command: &mut Command, reply: Reply) {
    use cerune_lang::bytecode::{InstructionKind, InstructionOrigin};
    use serde_json::{Value, json};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("echo.jsonl");
    echo_exchange(command.arg("--trace").arg(&path).arg("--trace-tcp"), reply);
    let text = fs::read_to_string(path).unwrap();
    let rows: Vec<Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(
        rows.last().unwrap(),
        &json!({"schema":"trace-v1","event":"end","status":"complete"})
    );
    let tcp: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r["event"] == "tcp")
        .collect();
    let program = cerune_lang::modules::load(std::path::Path::new(EXAMPLE)).unwrap();
    let bytecode = cerune_lang::bytecode::lower(&program.to_ir().unwrap()).unwrap();
    let mut expected = vec![("connect", 0, 0, false, "Ok")];
    if reply == Reply::MissingGreeting {
        expected.push(("receive", 100, 0, true, "Ok"));
    } else {
        expected.push(("receive", 100, 1, false, "Ok"));
        expected.push(("send", 4, 4, false, "Ok"));
        expected.push((
            "receive_exact",
            4,
            if reply == Reply::Complete { 4 } else { 2 },
            reply == Reply::EarlyEof,
            if reply == Reply::Timeout {
                "TimedOut"
            } else {
                "Ok"
            },
        ));
    }
    expected.push(("disconnect", 0, 0, false, "Ok"));
    assert_eq!(tcp.len(), expected.len(), "{text}");
    for ((index, row), (operation, requested, transferred, eof, status)) in
        tcp.into_iter().zip(expected)
    {
        let call = format!("tcp::{operation}(");
        let (node, span) = bytecode
            .instructions
            .iter()
            .chain(bytecode.functions.iter().flat_map(|f| &f.instructions))
            .find_map(|i| match i.origin {
                InstructionOrigin::Source { node_id, span }
                    if matches!(i.kind, InstructionKind::Call { function_id, .. } if bytecode.functions[function_id].lowering.is_none())
                        && program
                            .sources
                            .slice(span)
                            .is_some_and(|s| s.starts_with(&call)) =>
                {
                    Some((node_id.0, span))
                }
                _ => None,
            })
            .expect("source call in echo.ceru");
        assert_eq!(
            *row,
            json!({"schema":"trace-v1","seq":index+1,"event":"tcp","operation":operation,
            "endpoint":0,"requested":requested,"transferred":transferred,"eof":eof,"status":status,
            "node":node,"file":span.source_id().index(),"start":span.start(),"end":span.end()})
        );
    }
}

#[test]
fn traces_each_completed_tcp_operation_at_the_call_in_the_example() {
    for (command, options) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for reply in [Reply::Complete, Reply::MissingGreeting, Reply::Timeout] {
            traced_echo_exchange(
                Command::new(env!("CARGO_BIN_EXE_cerune"))
                    .args([command, EXAMPLE])
                    .args(options),
                reply,
            );
        }
    }
}

#[test]
fn tcp_trace_is_opt_in_and_its_limits_preserve_the_exchange() {
    let temp = tempfile::tempdir().unwrap();
    let plain = temp.path().join("plain.jsonl");
    let invoke = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_cerune"));
        c.args(["run", EXAMPLE]);
        c
    };
    let out = invoke().arg("--trace").arg(&plain).output().unwrap();
    assert!(out.status.success());
    assert!(
        !fs::read_to_string(plain)
            .unwrap()
            .contains("\"event\":\"tcp\"")
    );
    let missing = temp.path().join("unregistered.jsonl");
    let out = invoke()
        .arg("--trace")
        .arg(&missing)
        .arg("--trace-tcp")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"Unregistered{}\n");
    let text = fs::read_to_string(missing).unwrap();
    let mut tcp = text
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .filter(|r| r["event"] == "tcp");
    let row = tcp.next().unwrap();
    assert_eq!(row["operation"], "connect");
    assert_eq!(row["status"], "Unregistered");
    assert!(
        tcp.next().is_none(),
        "a failed connect must not schedule disconnect"
    );
    assert!(row["endpoint"].is_null());
    let limited = temp.path().join("capped.jsonl");
    echo_exchange(
        invoke()
            .arg("--trace")
            .arg(&limited)
            .args(["--trace-tcp", "--trace-event-limit", "0"]),
        Reply::Complete,
    );
    assert_eq!(
        fs::read_to_string(limited).unwrap(),
        "{\"schema\":\"trace-v1\",\"event\":\"end\",\"status\":\"event-limit\"}\n"
    );
    for (args, reason) in [
        (&["--trace-tcp"][..], "requires --trace"),
        (&["--trace-tcp", "--trace-tcp"][..], "duplicate --trace-tcp"),
    ] {
        let out = invoke().args(args).output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason));
    }
}

#[path = "tcp_client/server.rs"]
mod server;

#[path = "tcp_client/generated.rs"]
mod generated;

#[test]
fn omitted_configuration_returns_unregistered_in_every_executor() {
    for (command, options) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args([command, EXAMPLE])
            .args(options)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert_eq!(result.stdout, b"Unregistered{}\n");
    }
}

#[test]
fn tcp_report_points_to_the_same_cerune_call_on_every_route() {
    use cerune_lang::{
        mir,
        runtime::{self, files, input, net, output},
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    use runtime::process::configuration::OsBackend as Backend;
    #[cfg(target_os = "linux")]
    use runtime::process::linux::Linux as Backend;
    #[cfg(windows)]
    use runtime::process::windows::Windows as Backend;
    for (module, call, operation, requested) in [
        (
            "std:net::tcp",
            "tcp::receive_exact(\"unregistered\", 17u64)",
            net::Operation::ReceiveExact,
            17,
        ),
        (
            "std:net::tcp::server",
            "tcp::accept(\"unregistered\")",
            net::Operation::Accept,
            0,
        ),
    ] {
        let source = format!("import \"{module}\" as tcp;\nx: = {call};\nprint(x.status);");
        let hir = cerune_lang::compile_to_ir(&source).unwrap();
        let mir = mir::lower(&hir).unwrap();
        let ssa = mir::ssa::construct(&mir).unwrap();
        let vm = cerune_lang::bytecode::lower(&hir).unwrap();
        let mut previous = None;
        for route in 0..4 {
            let mut network = net::Network::default();
            let options = runtime::RunOptions {
                call_depth_limit: 128.try_into().unwrap(),
                trace_event_limit: None,
            };
            let mut stdin = input::Input::<std::io::Empty>::unconfigured();
            let mut stdout = output::Output::new(Vec::new());
            let mut files = files::Files::<files::Directory>::unconfigured();
            let args = runtime::arguments::Arguments::unconfigured();
            let mut resources = runtime::RunResources::<_, Backend>::new(&mut files, &args, None);
            resources.network = Some(&mut network);
            match route {
                0 => cerune_lang::ir_executor::run_with_resources(
                    &hir,
                    &mut stdin,
                    &mut stdout,
                    resources,
                    options,
                )
                .0
                .unwrap(),
                1 => cerune_lang::mir_executor::run_with_resources(
                    &mir,
                    &mut stdin,
                    &mut stdout,
                    resources,
                    options,
                )
                .0
                .unwrap(),
                2 => cerune_lang::ssa_executor::run_with_resources(
                    &ssa,
                    &mut stdin,
                    &mut stdout,
                    resources,
                    options,
                )
                .0
                .unwrap(),
                _ => cerune_lang::run_bytecode_with_resources(
                    &vm,
                    &mut stdin,
                    &mut stdout,
                    resources,
                    options,
                )
                .0
                .unwrap(),
            }
            let report = *network.last_report().unwrap();
            let span = report.origin.span;
            assert_eq!(&source[span.start()..span.end()], call, "route {route}");
            assert_eq!(
                (
                    report.operation,
                    report.requested,
                    report.transferred,
                    report.failure
                ),
                (operation, requested, 0, Some(net::Failure::Unregistered))
            );
            if let Some(other) = previous {
                assert_eq!(report, other);
            }
            previous = Some(report);
        }
    }
}

#[test]
fn native_link_requires_tls_only_for_secure_calls_from_the_entry_point() {
    let generate = |src: &str| cerune_lang::compile_to_x86_64_win_asm(src).unwrap();
    let symbol = "cerune_tcp_v1_create_tls";
    for src in [
        include_str!("../examples/network/https.ceru"),
        include_str!("../examples/network/tls.ceru"),
    ] {
        assert!(generate(src).contains(symbol));
    }
    let unused = r#"import "std:net::tcp" as tcp;
fn open(n: i64) -> void {
    if n > 0 { open(n - 1); return; }
    print(tcp::connect_tls("monitor").status);
}
"#;
    assert!(!generate(&format!("{unused}print(tcp::connect(\"echo\").status);")).contains(symbol));
    assert!(generate(&format!("{unused}open(1);")).contains(symbol));
}

#[test]
fn native_selects_the_ticket_abi_even_when_tls_is_reached_first() {
    let imports = r#"import "std:net::tcp" as tcp;
import "std:net::tcp::lease" as lease;
fn claim() -> void { print(lease::claim("echo").status); }
fn secure() -> void { print(tcp::connect_tls("monitor").status); }
"#;
    for (calls, symbol) in [
        (
            "print(tcp::connect(\"echo\").status);",
            "cerune_tcp_v1_create",
        ),
        ("claim();", "cerune_tcp_v1_create_lease"),
        ("secure();", "cerune_tcp_v1_create_tls"),
        ("claim(); secure();", "cerune_tcp_v1_create_tls_lease"),
        ("secure(); claim();", "cerune_tcp_v1_create_tls_lease"),
    ] {
        let asm = cerune_lang::compile_to_x86_64_win_asm(&format!("{imports}{calls}")).unwrap();
        let constructors: Vec<_> = asm
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|s| s.starts_with("cerune_tcp_v1_create"))
            .collect();
        assert!(
            !constructors.is_empty() && constructors.iter().all(|s| *s == symbol),
            "{calls} {constructors:?}"
        );
    }
}

#[test]
fn generated_tcp_clients_require_the_expected_target_or_host() {
    let source = include_str!("../examples/network/echo.ceru");
    for result in [
        cerune_lang::compile_to_c(source),
        cerune_lang::compile_to_qbe(source),
        cerune_lang::compile_to_llvm(source),
    ] {
        let error = result.unwrap_err();
        assert!(
            error
                .message()
                .contains("requires an explicit --target and TCP runtime archive")
        );
        assert!(error.primary_span().is_some());
    }
    assert!(
        cerune_lang::compile_to_wat(source)
            .unwrap()
            .contains("tcp_execute_v1")
    );
    assert!(
        cerune_lang::compile_to_x86_64_win_asm(source)
            .unwrap()
            .contains("cerune_tcp_v1_execute")
    );
}

#[test]
fn registered_tcp_dialog_checks_the_reply_even_when_stdout_matches() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let example = std::path::Path::new(EXAMPLE).parent().unwrap();
    for name in [
        "Cerune.toml",
        "Cerune.permissions.toml",
        "echo.ceru",
        "echo_server.ceru",
        "async_echo.ceru",
    ] {
        fs::copy(example.join(name), root.join(name)).unwrap();
    }
    let fixture = include_str!("../examples/network/Cerune.test.toml").replace("\r\n", "\n");
    let invoke = |plan: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
        cmd.current_dir(root).args(["project", "test"]);
        if plan {
            cmd.arg("plan");
        }
        cmd.args(["--manifest", "Cerune.toml", "--tests", "cases.toml"]);
        if !plan {
            cmd.args(["--allow-read", "."]);
        }
        cmd.arg("--json").output().unwrap()
    };
    let path = root.join("cases.toml");
    fs::write(&path, &fixture).unwrap();
    let plan = invoke(true);
    assert!(plan.status.success(), "{plan:?}");
    let planned: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(
        planned["tests"]["dialog"]["tcp"]["steps"][1]["expect"],
        serde_json::json!([0, 255, 13, 10])
    );
    let good = invoke(false);
    assert!(good.status.success(), "{good:?}");

    // The peer sends the complete reply first, so stdout can still match if the program sends a different acknowledgement.
    let wrong = fixture
        .replace("{ expect = [0, 255, 13, 10] },", "{ expect = [0] },")
        .replace(
            "{ send = [13, 10] },",
            "{ send = [13, 10] },\n    { expect = [255, 13, 7] },",
        );
    fs::write(&path, wrong).unwrap();
    let bad = invoke(false);
    assert!(!bad.status.success());
    let report: serde_json::Value = serde_json::from_slice(&bad.stdout).unwrap();
    for run in report["tests"]["dialog"]["runs"].as_array().unwrap() {
        assert_eq!(run["result"]["status"], "FAIL");
        assert!(run["result"]["first_difference"].is_null());
        assert_eq!(
            run["result"]["diagnostic"],
            "TCP peer reply differs at byte 3"
        );
    }

    for invalid in [
        fixture.replace(
            "target = \"echo\"\nsend_limit",
            "target = \"other\"\nsend_limit",
        ),
        fixture.replace("send_limit = 4", "send_limit = 16385"),
        fixture.replace(
            "send_limit = 4",
            "address = \"127.0.0.1:9\"\nsend_limit = 4",
        ),
    ] {
        assert_ne!(invalid, fixture);
        fs::write(&path, invalid).unwrap();
        assert!(!invoke(true).status.success());
    }
}
