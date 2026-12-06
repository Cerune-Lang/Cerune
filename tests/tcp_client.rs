use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpListener},
    process::Command,
    thread,
    time::Duration,
};

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/network/echo.ceru");

#[test]
fn example_uses_first_read_then_exact_and_keeps_a_short_eof_prefix() {
    for (command, options) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for reply in [Reply::Complete, Reply::EarlyEof, Reply::Timeout] {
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
    EarlyEof,
    Timeout,
}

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
