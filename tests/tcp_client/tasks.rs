use super::*;
use serde_json::Value;

pub(super) const THROUGH_COLLECTION: &str =
    "Ok{}\nBusy{}\nPermissionDenied{}\nfalse\n0\nUnknown{}\n";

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
