use super::*;
use serde_json::Value;

const SOURCE: &str = r#"import "std:net::tcp" as tcp;
import "std:net::tcp::lease" as lease;

fn release(ticket: lease::Ticket) -> void {
    print(lease::close("echo", ticket).status);
}

fn first() -> lease::Ticket {
    print(tcp::connect("echo").status);
    original: = lease::claim("echo");
    print(original.status);
    defer release(original);
    next: = lease::transfer("echo", original);
    print(next.status);
    stale: = lease::transfer("echo", original);
    if stale.id != 0u64 { print("unexpected ticket"); }
    print(stale.status);
    print(tcp::disconnect("echo").status);
    return next;
}

fn main() -> void {
    current: = first();
    print(tcp::send("echo", array_copy([65u8])).status);
    release(current);
    print(tcp::connect("echo").status);
    release(current);
    print(tcp::send("echo", array_copy([66u8])).status);
    print(tcp::disconnect("echo").status);
}
"#;

pub(super) fn source(dir: &std::path::Path) -> std::path::PathBuf {
    let file = dir.join("lease.ceru");
    fs::write(&file, SOURCE).unwrap();
    file
}

#[test]
fn only_the_current_ticket_can_close_the_stream() {
    let tmp = tempfile::tempdir().unwrap();
    let file = source(tmp.path());
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        exchange(|| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
            cmd.arg(route).arg(&file).args(flags);
            cmd
        });
    }
}

#[test]
fn an_integer_is_not_a_ticket() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("wrong.ceru");
    fs::write(
        &file,
        "import \"std:net::tcp::lease\" as lease;\nprint(lease::close(\"echo\", 1u64).status);\n",
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_cerune"))
        .arg("check")
        .arg(file)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let diagnostic = String::from_utf8(result.stderr).unwrap();
    assert!(
        diagnostic.contains("Ticket") && diagnostic.contains("u64"),
        "{diagnostic}"
    );
}

// A deferred close holds the first ticket. A later copy of the second
// ticket survives a reconnect. Neither may close the active stream.
pub(super) fn exchange(command: impl Fn() -> Command) {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("tcp.json");
    let trace = tmp.path().join("trace.jsonl");
    let expected = [
        ("connect", "Ok"),
        ("claim", "Ok"),
        ("transfer", "Ok"),
        ("transfer", "PermissionDenied"),
        ("disconnect", "PermissionDenied"),
        ("close", "PermissionDenied"),
        ("send", "Ok"),
        ("close", "Ok"),
        ("connect", "Ok"),
        ("close", "PermissionDenied"),
        ("send", "Ok"),
        ("disconnect", "Ok"),
    ];
    let stdout: String = expected
        .iter()
        .map(|(_, status)| format!("{status}{{}}\n"))
        .collect();
    for mode in ["quiet", "trace", "tcp"] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        fs::write(
            &config,
            serde_json::to_vec(&serde_json::json!({
                "schema":"cerune-tcp-config-v1", "endpoints":[{"name":"echo",
                "address":listener.local_addr().unwrap(),"send_bytes":1,"timeout_ms":3000}]
            }))
            .unwrap(),
        )
        .unwrap();
        let mut cmd = command();
        if mode != "quiet" {
            cmd.arg("--trace").arg(&trace);
        }
        if mode == "tcp" {
            cmd.arg("--trace-tcp");
        }
        let out = cmd
            .arg("--tcp-config")
            .arg(&config)
            .arg("--")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{cmd:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8(out.stdout).unwrap(), stdout);
        listener.set_nonblocking(true).unwrap();
        for byte in b"AB" {
            let (peer, _) = listener.accept().unwrap();
            peer.set_nonblocking(false).unwrap();
            peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut received = vec![];
            peer.take(2).read_to_end(&mut received).unwrap();
            assert_eq!(received, [*byte]);
        }
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        if mode == "quiet" {
            assert!(!trace.exists());
            continue;
        }
        let records: Vec<Value> = fs::read_to_string(&trace)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|v| v["event"] == "tcp")
            .collect();
        fs::remove_file(&trace).unwrap();
        if mode == "trace" {
            assert!(records.is_empty());
            continue;
        }
        assert_eq!(records.len(), expected.len());
        for (record, (op, status)) in records.iter().zip(expected) {
            assert_eq!(record["operation"], op);
            assert_eq!(record["status"], status);
            assert_eq!(record["endpoint"], 0);
            assert_eq!(record["requested"], u64::from(op == "send"));
            assert_eq!(record["transferred"], record["requested"]);
            let start = record["start"].as_u64().unwrap() as usize;
            let end = record["end"].as_u64().unwrap() as usize;
            assert!(SOURCE[start..end].contains(&format!("::{op}(")), "{record}");
            match op {
                "claim" => assert_eq!(record["lease"], 1),
                "transfer" if status == "Ok" => assert_eq!(record["lease"], 2),
                _ => assert!(record.get("lease").is_none()),
            }
        }
    }
}
