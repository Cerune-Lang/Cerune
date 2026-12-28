use super::*;
use serde_json::Value;

pub(super) const THROUGH_COLLECTION: &str = "Ok{}\nBusy{}\nPermissionDenied{}\nfalse\nCancelled{}\nCancelled{}\nPermissionDenied{}\n0\nUnknown{}\nUnknown{}\n";

pub(super) const SOURCE: &str = r#"
import "std:task" as task;
import "std:net::tcp" as tcp;
import "std:net::tcp::task" as jobs;

fn main() -> void {
    print(tcp::connect("echo").status);
    pending: = jobs::receive_exact("echo", 2u64);
    print(jobs::receive("echo", 1u64).state);
    print(tcp::disconnect("echo").status);
    print(jobs::cancel(pending.id) == task::State::Unknown {});
    print(jobs::wait(pending.id));
    print(jobs::wait(pending.id));
    print(tcp::disconnect("echo").status);
    while true {
        match jobs::poll(pending.id) {
            task::Poll::<tcp::Outcome>::Pending {} => {},
            task::Poll::<tcp::Outcome>::Cancelling {} => {},
            task::Poll::<tcp::Outcome>::Ready { value: reply } => { print("unexpected"); return; },
            task::Poll::<tcp::Outcome>::Cancelled { value: reply } => { print(reply.transferred); break; },
            task::Poll::<tcp::Outcome>::Unknown {} => { return; },
            task::Poll::<tcp::Outcome>::Unavailable {} => { return; },
        }
    }
    print(jobs::wait(pending.id));
    print(jobs::cancel(pending.id));
    print(tcp::disconnect("echo").status);
}
"#;

#[test]
fn cancel_owned_transfer_then_close_once_across_executors() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("cancel.ceru");
    fs::write(&source, SOURCE).unwrap();
    let mut start_site = None;
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for mode in ["quiet", "trace", "tcp"] {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let config = dir.path().join("tcp.json");
            fs::write(&config,serde_json::to_vec(&serde_json::json!({
                "schema":"cerune-tcp-config-v1","endpoints":[{"name":"echo","address":listener.local_addr().unwrap(),
                "send_bytes":0,"receive_bytes":10,"timeout_ms":5000}]
            })).unwrap()).unwrap();
            // The listen queue accepts the connection but never delivers a byte.
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
            cmd.arg(route)
                .arg(&source)
                .args(flags)
                .arg("--tcp-config")
                .arg(&config);
            let trace = dir.path().join("trace.jsonl");
            if mode != "quiet" {
                cmd.arg("--trace").arg(&trace).args([
                    "--trace-event-limit",
                    "100000",
                    "--trace-byte-limit",
                    "16777216",
                ]);
            }
            if mode == "tcp" {
                cmd.arg("--trace-tcp");
            }
            let out = cmd.output().unwrap();
            assert!(
                out.status.success(),
                "{route} {flags:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                out.stdout,
                format!("{THROUGH_COLLECTION}Ok{{}}\n").as_bytes()
            );
            listener.set_nonblocking(true).unwrap();
            let (mut client, _) = listener.accept().unwrap();
            client.set_nonblocking(false).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            assert_eq!(client.read(&mut [0u8; 1]).unwrap(), 0);
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            if mode == "quiet" {
                continue;
            }
            let text = fs::read_to_string(&trace).unwrap();
            fs::remove_file(&trace).unwrap();
            let tasks: Vec<Value> = text
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|r| r["event"] == "task")
                .collect();
            if mode == "trace" {
                assert!(tasks.is_empty());
                continue;
            }
            assert!(!text.contains("127.0.0.1"));
            let start = &tasks[0];
            assert_eq!(start["operation"], "tcp.receive_exact");
            let span = (
                start["node"].clone(),
                start["start"].as_u64().unwrap() as usize,
                start["end"].as_u64().unwrap() as usize,
            );
            assert_eq!(
                &SOURCE[span.1..span.2],
                r#"jobs::receive_exact("echo", 2u64)"#
            );
            assert_eq!(start_site.get_or_insert(span.clone()), &span);
            let waits: Vec<_> = tasks
                .iter()
                .filter(|r| r["operation"] == "tcp.wait")
                .collect();
            assert_eq!(waits.len(), 3);
            for wait in &waits[..2] {
                assert_eq!(wait["state"], "Cancelled");
                for field in ["node", "start", "end", "ticket", "timeout_ms"] {
                    assert_eq!(wait[field], start[field]);
                }
            }
            assert_eq!(waits[2]["state"], "Unknown");
            let done = tasks.iter().find(|r| r["operation"] == "tcp.take").unwrap();
            assert_eq!(done["state"], "Cancelled");
            for field in ["node", "start", "end", "ticket", "timeout_ms"] {
                assert_eq!(done[field], start[field]);
            }
            assert_eq!(done["received"], 0);
            assert_eq!(done["timed_out"], false);
        }
    }
}

// The peer waits for our request before sending its reply. Waiting for each
// transfer must neither resubmit it nor emit a timing-dependent poll loop.
#[test]
fn waiting_for_a_reply_gives_the_same_trace_on_each_route() {
    let dir = tempfile::tempdir().unwrap();
    let source = std::path::Path::new(EXAMPLE).with_file_name("async_echo.ceru");
    let mut reference = None;
    for (index, (route, flags)) in [
        ("run", &[][..]),
        ("run-vm", &[]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-mir", &["--ssa", "--pass", "ssa-const-fold-v1"]),
        ("run-mir", &["--ssa", "--pass", "ssa-copy-elim-v1"]),
        ("run-mir", &["--ssa", "--pass", "ssa-sccp-v1"]),
        ("run-mir", &["--ssa", "--pass", "ssa-licm-v1"]),
    ]
    .into_iter()
    .enumerate()
    {
        let path = dir.path().join(format!("{index}.jsonl"));
        echo_exchange(
            Command::new(env!("CARGO_BIN_EXE_cerune"))
                .arg(route)
                .arg(&source)
                .args(flags)
                .arg("--trace")
                .arg(&path)
                .arg("--trace-tcp"),
            Reply::Complete,
        );
        let text = fs::read_to_string(path).unwrap();
        let rows: Vec<_> = text
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["event"] == "task")
            .collect();
        assert_eq!(rows.len(), 12);
        for (transfer, operation) in
            rows.as_chunks::<4>()
                .0
                .iter()
                .zip(["tcp.receive", "tcp.send", "tcp.receive_exact"])
        {
            assert_eq!(transfer[0]["operation"], operation);
            for (event, name) in transfer[1..]
                .iter()
                .zip(["tcp.wait", "tcp.status", "tcp.take"])
            {
                assert_eq!(event["operation"], name);
                assert_eq!(event["state"], "Ready");
                assert_eq!(event["ticket"], transfer[0]["ticket"]);
                assert_eq!(event["node"], transfer[0]["node"]);
            }
        }
        assert_eq!(rows.last().unwrap()["received"], 4);
        assert_eq!(
            reference.get_or_insert_with(|| text.clone()),
            &text,
            "{route} {flags:?}"
        );
    }
}

#[test]
fn scoped_receive_collects_before_disconnect_on_early_return_and_completion() {
    let dir = tempfile::tempdir().unwrap();
    let source = std::path::Path::new(EXAMPLE).with_file_name("scoped_receive.ceru");
    let config = dir.path().join("tcp.json");
    let trace = dir.path().join("trace.jsonl");
    let text = fs::read_to_string(&source).unwrap();
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for (arg, complete, expected) in [
            ("label", false, "cancelled\n0\nOk{}\nNone{}\n"),
            (
                "label=ports",
                true,
                "ports\nOk{}\n2\nOk{}\nSome{value: Ready{}}\n",
            ),
        ] {
            for traced in [false, true] {
                let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
                fs::write(
                    &config,
                    serde_json::json!({
                        "schema": "cerune-tcp-config-v1",
                        "endpoints": [{"name": "echo", "address": listener.local_addr().unwrap(),
                            "send_bytes": 0, "receive_bytes": 2, "timeout_ms": 5000}]
                    })
                    .to_string(),
                )
                .unwrap();
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
                cmd.arg(route)
                    .arg(&source)
                    .args(flags)
                    .arg("--tcp-config")
                    .arg(&config);
                if traced {
                    cmd.arg("--trace").arg(&trace).arg("--trace-tcp");
                }
                cmd.args(["--", arg]);
                let client = thread::spawn(move || cmd.output().unwrap());
                // Keep the connection open until the client cancels or collects the greeting.
                listener.set_nonblocking(true).unwrap();
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                let mut peer = loop {
                    let finished = client.is_finished();
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            if finished {
                                panic!(
                                    "{route} exited before connecting: {:?}",
                                    client.join().unwrap()
                                );
                            }
                            assert!(
                                std::time::Instant::now() < deadline,
                                "{route} never connected"
                            );
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(e) => panic!("accept: {e}"),
                    }
                };
                peer.set_nonblocking(false).unwrap();
                peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                if complete {
                    peer.write_all(b"ok").unwrap();
                }
                let out = client.join().unwrap();
                assert!(
                    out.status.success(),
                    "{route} {flags:?} {arg}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                assert_eq!(
                    out.stdout,
                    expected.as_bytes(),
                    "{route} {flags:?} {arg} trace={traced}"
                );
                assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
                assert_eq!(
                    listener.accept().unwrap_err().kind(),
                    std::io::ErrorKind::WouldBlock
                );
                if traced {
                    check_scoped_trace(&text, &fs::read_to_string(&trace).unwrap(), complete);
                    fs::remove_file(&trace).unwrap();
                }
            }
        }
    }
}

fn check_scoped_trace(source: &str, trace: &str, complete: bool) {
    let events: Vec<_> = trace
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|row| row["event"] == "task" || row["event"] == "tcp")
        .collect();
    let mut operations = vec!["connect", "tcp.receive_exact"];
    if complete {
        operations.push("tcp.wait");
    }
    operations.extend([
        "tcp.cancel",
        "tcp.wait",
        "tcp.status",
        "receive_exact",
        "tcp.take",
        "disconnect",
    ]);
    assert_eq!(
        events
            .iter()
            .map(|r| r["operation"].as_str().unwrap())
            .collect::<Vec<_>>(),
        operations
    );
    let start = &events[1];
    let begin = start["start"].as_u64().unwrap() as usize;
    let end = start["end"].as_u64().unwrap() as usize;
    assert_eq!(&source[begin..end], r#"jobs::receive_exact("echo", 2u64)"#);
    for event in events.iter().filter(|e| e["event"] == "task") {
        for field in ["node", "file", "start", "end", "ticket"] {
            assert_eq!(event[field], start[field]);
        }
        assert_eq!(event["discarded"], false);
        assert_eq!(event["timed_out"], false);
    }
    let take = &events[events.len() - 2];
    assert_eq!(take["state"], if complete { "Ready" } else { "Cancelled" });
    assert_eq!(take["received"], if complete { 2 } else { 0 });
    assert_eq!(events.last().unwrap()["status"], "Ok");
}
