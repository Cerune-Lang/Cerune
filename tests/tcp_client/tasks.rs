use super::*;
use serde_json::Value;

pub(super) fn cancellation(owned: bool) -> (String, &'static str) {
    let source = SOURCE.replace("use_ticket()", if owned { "true" } else { "false" });
    let expected = if owned {
        "Ok{}\nOk{}\nBusy{}\nPermissionDenied{}\nfalse\nCancelled{}\nCancelled{}\nPermissionDenied{}\nPermissionDenied{}\nPermissionDenied{}\n0\nUnknown{}\nUnknown{}\n"
    } else {
        "Ok{}\nBusy{}\nPermissionDenied{}\nfalse\nCancelled{}\nCancelled{}\nPermissionDenied{}\nPermissionDenied{}\n0\nUnknown{}\nUnknown{}\n"
    };
    (source, expected)
}

const SOURCE: &str = r#"
import "std:net::tcp::lease" as lease;
import "std:task" as task;
import "std:net::tcp" as tcp;
import "std:net::tcp::task" as jobs;

fn main() -> void {
    print(tcp::connect("echo").status);
    owned: = use_ticket();
    mut owner: = lease::Ticket { status: tcp::Status::NotConnected {}, id: 0u64 };
    if owned {
        owner = lease::claim("echo");
        print(owner.status);
    }
    pending: = jobs::receive_exact("echo", 2u64);
    print(jobs::receive("echo", 1u64).state);
    print(tcp::disconnect("echo").status);
    print(jobs::cancel(pending.id) == task::State::Unknown {});
    print(jobs::wait(pending.id));
    print(jobs::wait(pending.id));
    print(tcp::disconnect("echo").status);
    if owned {
        print(lease::transfer("echo", owner).status);
        print(lease::close("echo", owner).status);
    } else {
        print(lease::claim("echo").status);
    }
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
    if owned {
        print(lease::close("echo", owner).status);
    } else {
        print(tcp::disconnect("echo").status);
    }
}
"#;

#[test]
fn cancel_owned_transfer_then_close_once_across_executors() {
    for owned in [false, true] {
        let (program, expected) = cancellation(owned);
        check_cancel(&program, expected);
    }
}

fn check_cancel(program: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("cancel.ceru");
    fs::write(&source, program).unwrap();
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
            assert_eq!(out.stdout, format!("{expected}Ok{{}}\n").as_bytes());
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
                &program[span.1..span.2],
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

fn greeting_exchange(
    mut cmd: Command,
    dir: &std::path::Path,
    complete: bool,
    args: &[&str],
) -> std::process::Output {
    let config = dir.join("tcp.json");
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
    cmd.arg("--tcp-config").arg(config).arg("--").args(args);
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
                        "client exited before connecting: {:?}",
                        client.join().unwrap()
                    );
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "client never connected"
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
    assert_eq!(peer.read(&mut [0; 1]).unwrap(), 0);
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    out
}

#[test]
fn scoped_receive_collects_before_disconnect_on_early_return_and_completion() {
    let dir = tempfile::tempdir().unwrap();
    let source = std::path::Path::new(EXAMPLE).with_file_name("scoped_receive.ceru");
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
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
                cmd.arg(route).arg(&source).args(flags);
                if traced {
                    cmd.arg("--trace").arg(&trace).arg("--trace-tcp");
                }
                let out = greeting_exchange(cmd, dir.path(), complete, &[arg]);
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

#[test]
fn stale_ticket_cannot_collect_a_second_receive_and_shutdown_discards_it_only_once() {
    // The peer sends both bytes at once. Only the second ticket can consume
    // the second result, even if it is already ready during the stale calls.
    const PROGRAM: &str = r#"
import "std:task" as task;
import "std:net::tcp" as tcp;
import "std:net::tcp::task" as jobs;

fn collect(ticket: task::Ticket) -> void {
    print(jobs::wait(ticket.id));
    task::Poll::<tcp::Outcome>::Ready { value: reply } = jobs::poll(ticket.id) else { return; };
    print(reply.bytes);
}

fn close_echo() -> void {
    print(tcp::disconnect("echo").status);
}

fn main() -> void {
    print(tcp::connect("echo").status);
    defer close_echo();
    first: = jobs::receive_exact("echo", 1u64);
    collect(first);
    second: = jobs::receive_exact("echo", 1u64);
    print(jobs::wait(first.id));
    print(jobs::cancel(first.id));
    print(jobs::poll(first.id));
    print(jobs::wait(second.id));
    print(7 / 0);
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("handoff.ceru");
    fs::write(&source, PROGRAM).unwrap();
    let trace = dir.path().join("trace.jsonl");
    let start = PROGRAM.find("7 / 0").unwrap();
    let mut diagnostic = None;
    let mut reference = None;
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for traced in [false, true] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
            cmd.arg(route)
                .arg(&source)
                .args(flags)
                .args(["--diagnostic-format", "runtime-v1"]);
            if traced {
                cmd.arg("--trace").arg(&trace).arg("--trace-tcp");
            }
            let out = greeting_exchange(cmd, dir.path(), true, &[]);
            assert_eq!(out.status.code(), Some(1), "{route} {flags:?}: {out:?}");
            assert_eq!(
                out.stdout, b"Ok{}\nReady{}\n[111]\nUnknown{}\nUnknown{}\nUnknown{}\nReady{}\n",
                "{route} {flags:?}: {out:?}"
            );
            let error = String::from_utf8(out.stderr).unwrap();
            assert!(
                error.contains("runtime-v1 code=division-by-zero")
                    && error.contains(&format!("bytes={start}..{}", start + "7 / 0".len())),
                "{error}"
            );
            assert_eq!(diagnostic.get_or_insert_with(|| error.clone()), &error);
            if traced {
                let text = fs::read_to_string(&trace).unwrap();
                fs::remove_file(&trace).unwrap();
                check_handoff_trace(PROGRAM, &text);
                assert_eq!(
                    reference.get_or_insert_with(|| text.clone()),
                    &text,
                    "{route} {flags:?}"
                );
            }
        }
    }
}

fn check_handoff_trace(source: &str, trace: &str) {
    let events: Vec<Value> = trace
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|r| r["event"] == "task" || r["event"] == "tcp")
        .collect();
    let operations: Vec<_> = events
        .iter()
        .map(|r| r["operation"].as_str().unwrap())
        .collect();
    assert_eq!(
        operations,
        [
            "connect",
            "tcp.receive_exact",
            "tcp.wait",
            "tcp.status",
            "receive_exact",
            "tcp.take",
            "tcp.receive_exact",
            "tcp.wait",
            "tcp.cancel",
            "tcp.status",
            "tcp.wait",
            "receive_exact",
            "tcp.take",
        ]
    );
    let first = &events[1];
    let second = &events[6];
    for (index, expr) in [
        (2, "jobs::wait(ticket.id)"),
        (3, "jobs::poll(ticket.id)"),
        (5, "jobs::poll(ticket.id)"),
        (7, "jobs::wait(first.id)"),
        (8, "jobs::cancel(first.id)"),
        (9, "jobs::poll(first.id)"),
        (10, "jobs::wait(second.id)"),
    ] {
        let action = &events[index]["action"];
        let pos = source.find(expr).unwrap();
        assert_eq!(action["start"], pos);
        assert_eq!(action["end"], pos + expr.len());
        assert_eq!(action["file"], first["file"]);
    }
    assert!(events[12].get("action").is_none());
    assert_ne!(first["ticket"], second["ticket"]);
    for attempt in &events[7..10] {
        assert_eq!(attempt["ticket"], first["ticket"]);
        assert_eq!(attempt["state"], "Unknown");
    }
    let mut calls = source.match_indices(r#"jobs::receive_exact("echo", 1u64)"#);
    for (start, take, discarded) in [(first, &events[5], false), (second, &events[12], true)] {
        let (pos, expr) = calls.next().unwrap();
        assert_eq!(start["start"], pos);
        assert_eq!(start["end"], pos + expr.len());
        for field in ["node", "file", "start", "end", "ticket"] {
            assert_eq!(take[field], start[field]);
        }
        assert_eq!(take["state"], "Ready");
        assert_eq!(take["received"], 1);
        assert_eq!(take["timed_out"], false);
        assert_eq!(take["discarded"], discarded);
    }
}
