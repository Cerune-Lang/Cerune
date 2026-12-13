use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    process::{Command, Stdio},
    time::Duration,
};

pub(super) const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/network/echo_server.ceru"
);

// The child must bind its own address. Give each concurrent fixture a different
// candidate below the usual ephemeral client ports and check it on this host.
fn listener_address() -> std::net::SocketAddr {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    for _ in 0..128 {
        let index = std::process::id().wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed));
        let port = 16000 + (index % 8192) as u16;
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(socket) => return socket.local_addr().unwrap(),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                ) =>
            {
                continue;
            }
            Err(e) => panic!("checking loopback port {port}: {e}"),
        }
    }
    panic!("could not select a free TCP listener port for the fixture");
}

pub(super) fn exchange(command: &mut Command) {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("listeners.json");
    let address = listener_address();
    fs::write(
        &config,
        serde_json::to_vec(&serde_json::json!({
            "schema":"cerune-tcp-config-v2","endpoints":[],"listeners":[{
                "name":"inbox","address":address,"timeout_ms":3000,"send_bytes":4,"receive_bytes":4
            }]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut child = command
        .arg("--tcp-config")
        .arg(config)
        .arg("--")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    stdout.read_line(&mut ready).unwrap();
    if ready != "listening\n" {
        let output = child.wait_with_output().unwrap();
        panic!("{command:?}: expected listening, got {ready:?}, {output:?}");
    }

    for packet in [&[0, 255, 13, 10][..], &[42, 0][..]] {
        let mut socket = TcpStream::connect_timeout(&address, Duration::from_secs(3)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        socket.write_all(packet).unwrap();
        socket.shutdown(Shutdown::Write).unwrap();
        let mut reply = Vec::new();
        socket.take(5).read_to_end(&mut reply).unwrap();
        assert_eq!(reply, packet);
    }
    let mut rest = Vec::new();
    stdout.read_to_end(&mut rest).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{command:?} {output:?}");
    assert_eq!(rest, b"4\nOk{}\n2\nOk{}\nOk{}\n", "{command:?} {output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn listener_serves_two_connections_on_all_executors() {
    for (cmd, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let trace = dir.path().join("server.jsonl");
        exchange(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .args([cmd, EXAMPLE])
                .args(flags)
                .arg("--trace")
                .arg(&trace)
                .arg("--trace-tcp"),
        );
        let text = fs::read_to_string(trace).unwrap();
        let operations: Vec<_> = text
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["event"] == "tcp")
            .map(|row| {
                assert_eq!(row["endpoint"], 0);
                assert_eq!(row["status"], "Ok");
                row["operation"].as_str().unwrap().to_owned()
            })
            .collect();
        assert_eq!(
            operations,
            [
                "listen",
                "accept",
                "receive_exact",
                "send",
                "disconnect",
                "accept",
                "receive_exact",
                "send",
                "disconnect",
                "close_listener"
            ]
        );
    }
}

#[test]
fn named_server_needs_listener_permission_even_for_an_approved_client_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in [
        "Cerune.toml",
        "Cerune.permissions.toml",
        "echo.ceru",
        "echo_server.ceru",
        "async_echo.ceru",
    ] {
        fs::copy(
            std::path::Path::new(EXAMPLE).with_file_name(name),
            root.join(name),
        )
        .unwrap();
    }
    let cli = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
        cmd.current_dir(root);
        cmd
    };
    let plan = || {
        let output = cli()
            .args([
                "project",
                "plan",
                "echo-server",
                "--manifest",
                "Cerune.toml",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    let run = |policy: &serde_json::Value| {
        let mut cmd = cli();
        cmd.args([
            "project",
            "run",
            "echo-server",
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--permissions-sha256",
            policy["run_permissions"]["sha256"].as_str().unwrap(),
        ]);
        cmd
    };
    let reviewed = plan();
    assert_eq!(
        reviewed["run_permissions"]["tcp-listeners"],
        serde_json::json!(["inbox"])
    );
    exchange(&mut run(&reviewed));
    let file = root.join("Cerune.permissions.toml");
    fs::write(
        &file,
        fs::read_to_string(&file)
            .unwrap()
            .replace("tcp-listeners", "tcp-targets"),
    )
    .unwrap();
    let old = run(&reviewed)
        .args(["--tcp-config", "missing.json"])
        .output()
        .unwrap();
    assert!(!old.status.success());
    assert!(
        String::from_utf8_lossy(&old.stderr).contains("approved SHA-256"),
        "{old:?}"
    );
    fs::write(
        root.join("listener.json"),
        r#"{"schema":"cerune-tcp-config-v2","endpoints":[],"listeners":[
        {"name":"inbox","address":"127.0.0.1:7000","timeout_ms":1}]}"#,
    )
    .unwrap();
    let restricted = run(&plan())
        .args(["--tcp-config", "listener.json"])
        .output()
        .unwrap();
    assert!(restricted.status.success(), "{restricted:?}");
    assert_eq!(restricted.stdout, b"Unregistered{}\n");
}
