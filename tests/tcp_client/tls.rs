//! Test-only credentials, issued afresh for a loopback peer. No public request.
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/network/tls.ceru");
type Stream = StreamOwned<ServerConnection, TcpStream>;

struct Fixture {
    config: Arc<ServerConfig>,
    ca: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // Ignore any machine-wide x509_extensions when issuing this test CA.
        fs::write(
            dir.path().join("test.cnf"),
            "[req]\ndistinguished_name=dn\n[dn]\n",
        )
        .unwrap();
        let issue = |args: &[&str]| {
            let result = Command::new("openssl")
                .args(args)
                .current_dir(dir.path())
                .env("OPENSSL_CONF", dir.path().join("test.cnf"))
                .env_remove("SSLKEYLOGFILE")
                .output()
                .expect("OpenSSL required for test certificates");
            assert!(
                result.status.success(),
                "could not issue temporary test certificate"
            );
        };
        issue(&[
            "req",
            "-new",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=Test issuer",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-keyout",
            "issuer.key",
            "-out",
            "ca.pem",
        ]);
        issue(&[
            "req",
            "-new",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-subj",
            "/CN=localhost",
            "-keyout",
            "server.key",
            "-out",
            "server.csr",
        ]);
        fs::write(dir.path().join("ext"), "subjectAltName=DNS:localhost\nbasicConstraints=critical,CA:FALSE\nextendedKeyUsage=serverAuth\n").unwrap();
        issue(&[
            "x509",
            "-req",
            "-in",
            "server.csr",
            "-CA",
            "ca.pem",
            "-CAkey",
            "issuer.key",
            "-set_serial",
            "2",
            "-days",
            "1",
            "-extfile",
            "ext",
            "-out",
            "leaf.pem",
        ]);
        let ca = fs::read_to_string(dir.path().join("ca.pem")).unwrap();
        let cert = CertificateDer::from_pem_file(dir.path().join("leaf.pem")).unwrap();
        let key = PrivateKeyDer::from_pem_file(dir.path().join("server.key")).unwrap();
        let config = ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
        Self {
            config: Arc::new(config),
            ca,
        }
    }

    fn exchange_output(
        &self,
        command: &mut Command,
        trace: bool,
        configure: impl FnOnce(&mut Value),
        serve: impl FnOnce(Stream) + Send + 'static,
    ) -> (std::process::Output, String) {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut config = json!({
            "schema":"cerune-tcp-config-v3","endpoints":[],"listeners":[],
            "tls":[{"name":"monitor","address":listener.local_addr().unwrap(),
                "server_name":"localhost","ca_pem":self.ca,"timeout_ms":3000,
                "send_bytes":2,"receive_bytes":7}]
        });
        configure(&mut config);
        let path = dir.path().join("host.json");
        fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let server = self.config.clone();
        listener.set_nonblocking(true).unwrap();
        let peer = thread::spawn(move || {
            let start = Instant::now();
            loop {
                match listener.accept() {
                    Ok((socket, _)) => {
                        socket.set_nonblocking(false).unwrap();
                        socket
                            .set_read_timeout(Some(Duration::from_secs(5)))
                            .unwrap();
                        socket
                            .set_write_timeout(Some(Duration::from_secs(5)))
                            .unwrap();
                        serve(StreamOwned::new(
                            ServerConnection::new(server).unwrap(),
                            socket,
                        ));
                        break;
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && start.elapsed() < Duration::from_secs(8) =>
                    {
                        thread::sleep(Duration::from_millis(2))
                    }
                    _ => panic!("missing loopback connection"),
                }
            }
        });
        let history = dir.path().join("history.jsonl");
        let keys = dir.path().join("disabled.keys");
        if trace {
            command.arg("--trace").arg(&history).arg("--trace-tcp");
        }
        let output = command
            .arg("--tcp-config")
            .arg(path)
            .arg("--")
            .env("SSLKEYLOGFILE", &keys)
            .output()
            .unwrap();
        assert!(!keys.exists());
        assert!(
            peer.join().is_ok(),
            "test peer failed, client stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = if trace {
            fs::read_to_string(history).unwrap()
        } else {
            assert!(!history.exists());
            String::new()
        };
        (output, text)
    }

    fn exchange(
        &self,
        command: &mut Command,
        trace: bool,
        configure: impl FnOnce(&mut Value),
        serve: impl FnOnce(Stream) + Send + 'static,
    ) -> (String, Vec<Value>) {
        let (output, text) = self.exchange_output(command, trace, configure, serve);
        assert!(
            output.status.success(),
            "client exited {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8(output.stdout).unwrap();
        for hidden in [
            "monitor",
            "127.0.0.1",
            "localhost",
            "CERTIFICATE",
            "S3CRET",
            "Cookie",
            "credential",
            "Bearer",
        ] {
            assert!(!text.contains(hidden) && !stdout.contains(hidden));
        }
        let rows = text
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .filter(|row| row["event"] == "tcp")
            .collect();
        (stdout, rows)
    }
}

fn cli(route: &str, flags: &[&str], source: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
    cmd.arg(route).arg(source).args(flags);
    cmd
}
fn probe(mut stream: Stream, clean: bool) {
    let mut request = [0; 2];
    stream.read_exact(&mut request).unwrap();
    assert_eq!(request, [1, 0]);
    stream.write_all(b"XS3CRET").unwrap();
    if clean {
        stream.conn.send_close_notify();
        stream.flush().unwrap();
    }
}

#[test]
fn verified_tls_preserves_buffered_data_and_source_without_logging_payloads() {
    let fixture = Fixture::new();
    let mut reference = None;
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for traced in [false, true] {
            let (out, mut rows) = fixture.exchange(
                &mut cli(route, flags, Path::new(SAMPLE)),
                traced,
                |_| {},
                |stream| probe(stream, true),
            );
            assert_eq!(out, "1\nOk{}\n6\ntrue\nOk{}\n");
            if traced {
                assert_eq!(rows.len(), 5);
                assert_eq!(rows[0]["operation"], "connect_tls");
                assert_eq!(rows[3]["transferred"], 6);
                for row in &mut rows {
                    row.as_object_mut().unwrap().remove("seq");
                    assert!(row["node"].is_number() && row["start"].as_u64() < row["end"].as_u64());
                }
                assert_eq!(reference.get_or_insert_with(|| rows.clone()), &rows);
            }
        }
    }
}
#[test]
fn wrong_identity_untrusted_issuer_and_missing_close_notify_are_distinct_from_eof() {
    let fixture = Fixture::new();
    for untrusted in [false, true] {
        let (out, rows) = fixture.exchange(
            &mut cli("run", &[], Path::new(SAMPLE)),
            true,
            |c| {
                if untrusted {
                    c["tls"][0]["ca_pem"] = Value::Null;
                } else {
                    c["tls"][0]["server_name"] = json!("other.invalid");
                }
            },
            |mut stream| {
                assert!(stream.read(&mut [0; 1]).is_err());
            },
        );
        assert_eq!(out, "Transport{}\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["status"], "TlsCertificate");
    }
    let (out, rows) = fixture.exchange(
        &mut cli("run-vm", &[], Path::new(SAMPLE)),
        true,
        |_| {},
        |stream| probe(stream, false),
    );
    assert_eq!(out, "1\nTransport{}\n6\nfalse\nNotConnected{}\n");
    assert_eq!(rows[3]["status"], "TlsTruncated");
    assert_eq!(rows[3]["eof"], false);
}

const GET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/network/https.ceru");
const OK: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nSet-Cookie: credential=S3CRET\r\n\r\nS3CRET";
fn register_get(config: &mut Value) {
    let mut entry = config["tls"].as_array_mut().unwrap().pop().unwrap();
    entry["name"] = json!("checks");
    entry["path"] = json!("/build?test=credential");
    entry["send_bytes"] = json!(256);
    entry["receive_bytes"] = json!(4096);
    config["https"] = json!([entry]);
}
fn reply(stream: Stream, response: &[u8]) {
    serve_http(stream, response, false)
}

fn serve_http(mut stream: Stream, response: &[u8], truncated: bool) {
    let mut buf = [0; 1024];
    let mut len = 0;
    while !buf[..len].ends_with(b"\r\n\r\n") {
        let n = stream.read(&mut buf[len..]).unwrap();
        assert_ne!(n, 0);
        len += n;
    }
    let port = stream.sock.local_addr().unwrap().port();
    assert_eq!(&buf[..len],format!("GET /build?test=credential HTTP/1.1\r\nHost: localhost:{port}\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n").as_bytes());
    stream.write_all(response).unwrap();
    // For an incomplete body the server must signal EOF first. With a framed
    // response, let the client initiate closure. A simultaneous
    // write can race the client closing its socket with unread data on Win32.
    if truncated {
        stream.conn.send_close_notify();
        stream.flush().unwrap();
    }
    assert_eq!(
        stream.read(&mut [0; 1]).unwrap(),
        0,
        "expected TLS close notification"
    );
}

#[test]
fn get_uses_one_registered_path_and_observes_only_code_counts_and_call_site() {
    let fixture = Fixture::new();
    let mut expected = None;
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for traced in [false, true] {
            let (out, rows) = fixture.exchange(
                &mut cli(route, flags, Path::new(GET)),
                traced,
                register_get,
                |s| reply(s, OK),
            );
            assert_eq!(out, "Ok{}\n200\ntrue\n6\nreceived\n");
            if traced {
                assert_eq!(rows.len(), 1);
                let row = &rows[0];
                assert_eq!(row["http_code"], 200);
                assert_eq!(row["requested"], 4096);
                assert_eq!(row["operation"], "https_get");
                assert_eq!(row["transferred"], 6);
                let site = (&row["node"], &row["file"], &row["start"], &row["end"]);
                let origin = [site.0, site.1, site.2, site.3].map(|n| n.as_u64().unwrap());
                assert_eq!(*expected.get_or_insert(origin), origin);
                assert_eq!(
                    &fs::read_to_string(GET).unwrap()[origin[2] as usize..origin[3] as usize],
                    "https::get(\"checks\", 4096u64)"
                );
            }
        }
    }
}

// A byte array, hash or encoded cookie would evade a search for literal
// strings. Change both fields without changing any observable application
// decision and compare the entire file, including control-flow records.
#[test]
fn equal_length_bodies_and_cookies_leave_identical_history() {
    let fixture = Fixture::new();
    let other: &[u8] =
        b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nSet-Cookie: login=other\r\n\r\n\xff\0\r\nab";
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for include_tcp in [false, true] {
            let record = |response: &'static [u8]| {
                let dir = tempfile::tempdir().unwrap();
                let file = dir.path().join("events.jsonl");
                let mut command = cli(route, flags, Path::new(GET));
                command.arg("--trace").arg(&file);
                if include_tcp {
                    command.arg("--trace-tcp");
                }
                let (stdout, _) = fixture.exchange(&mut command, false, register_get, move |s| {
                    reply(s, response);
                });
                assert_eq!(stdout, "Ok{}\n200\ntrue\n6\nreceived\n");
                let text = fs::read_to_string(&file).unwrap();
                let mut events = text
                    .lines()
                    .map(|row| serde_json::from_str::<Value>(row).unwrap())
                    .filter(|e| e["event"] == "tcp");
                let event = events.next();
                assert_eq!(event.is_some(), include_tcp);
                assert!(events.next().is_none());
                assert!(text.contains("\"event\":\"end\""));
                // exchange has dropped both the server and its private config.
                let mut inspect = Command::new(env!("CARGO_BIN_EXE_cerune"));
                inspect.arg("debug-trace").arg(&file);
                if let Some(row) = event {
                    inspect.arg("--event").arg(row["seq"].to_string());
                }
                let offline = inspect.output().unwrap();
                assert!(offline.status.success() && offline.stderr.is_empty());
                let summary: Value = serde_json::from_slice(&offline.stdout).unwrap();
                assert_eq!(summary["recording"], "complete");
                if include_tcp {
                    assert_eq!(summary["event"]["operation"], "https_get");
                    assert_eq!(summary["event"]["http_code"], 200);
                    assert_eq!(summary["event"]["transferred"], 6);
                }
                assert!(fs::read(&file).unwrap() == text.as_bytes());
                (text, offline.stdout)
            };
            assert!(
                record(OK) == record(other),
                "payload affected the trace for {route} {flags:?}"
            );
        }
    }
}

#[test]
fn https_counts_body_bytes_and_treats_redirects_as_responses() {
    let fixture = Fixture::new();
    let cases: &[(&[u8], &str, &str)] = &[
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nS3\r\n4\r\nCRET\r\n0\r\n\r\n",
            "Ok{}\n200\ntrue\n6\nreceived\n",
            "Ok",
        ),
        (
            b"HTTP/1.1 302 Found\r\nLocation: https://other.invalid/\r\nContent-Length: 0\r\n\r\n",
            "Ok{}\n302\ntrue\n0\n",
            "Ok",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nxy",
            "Transport{}\n200\nfalse\n2\n",
            "HttpTruncated",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 4097\r\n\r\n",
            "ByteLimit{}\n200\nfalse\n0\n",
            "ByteLimit",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\n\r\n",
            "Transport{}\n0\nfalse\n0\n",
            "HttpProtocol",
        ),
        (
            b"HTTP/1.1 204 No Content\r\n\r\n",
            "Ok{}\n204\ntrue\n0\n",
            "Ok",
        ),
    ];
    for &(response, outcome, detail) in cases {
        let (out, rows) = fixture.exchange(
            &mut cli("run", &[], Path::new(GET)),
            true,
            register_get,
            move |s| serve_http(s, response, detail == "HttpTruncated"),
        );
        assert_eq!(out, outcome);
        assert_eq!(rows[0]["status"], detail);
    }
}

#[test]
fn complete_body_at_the_limit_and_truncated_chunk_are_distinguishable() {
    let fixture = Fixture::new();
    let mut response = b"HTTP/1.1 200 OK\r\nContent-Length: 4096\r\n\r\n".to_vec();
    response.resize(response.len() + 4096, 0);
    let (out, _) = fixture.exchange(
        &mut cli("run-vm", &[], Path::new(GET)),
        true,
        register_get,
        move |s| reply(s, &response),
    );
    assert_eq!(out, "Ok{}\n200\ntrue\n4096\nreceived\n");
    let (out, rows) = fixture.exchange(
        &mut cli("run-mir", &["--ssa"], Path::new(GET)),
        true,
        register_get,
        |s| {
            serve_http(
                s,
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n",
                true,
            )
        },
    );
    assert_eq!(out, "Transport{}\n200\nfalse\n3\n");
    assert_eq!(rows[0]["status"], "HttpTruncated");
}

pub(super) fn packaged_get(program: &mut Command) {
    let (out, _) = Fixture::new().exchange(program, false, register_get, |s| reply(s, OK));
    assert_eq!(out, "Ok{}\n200\ntrue\n6\nreceived\n");
}

pub(super) fn generated<F: Fn() -> Command>(mut build: impl FnMut(&Path, &[&str]) -> F) {
    let fixture = Fixture::new();
    let dir = tempfile::tempdir().unwrap();
    // Check the entire synthetic body without writing it to the trace or stdout.
    let get = dir.path().join("get.ceru");
    fs::write(&get, r#"import "std:net::https" as https;
reply: = https::get("checks", 4096u64);
print(reply.status);
print(reply.code);
print(reply.complete);
print(reply.transferred);
print(array_len(reply.bytes) == 6 && reply.bytes[0] == 83u8 && reply.bytes[1] == 51u8
    && reply.bytes[2] == 67u8 && reply.bytes[3] == 82u8 && reply.bytes[4] == 69u8 && reply.bytes[5] == 84u8);
"#).unwrap();
    for flags in [&[][..], &["--with-trace"]] {
        let traced = !flags.is_empty();
        let run = build(&get, flags);
        let (out, rows) = fixture.exchange(&mut run(), traced, register_get, |s| reply(s, OK));
        assert_eq!(out, "Ok{}\n200\ntrue\n6\ntrue\n");
        assert_eq!(rows.len(), usize::from(traced));
        if traced {
            assert_eq!(rows[0]["http_code"], 200);
            assert_eq!(rows[0]["operation"], "https_get");
            assert_eq!(rows[0]["transferred"], 6);
        }
        // The server must not receive a GET when its certificate names another host.
        let (out, rows) = fixture.exchange(
            &mut run(),
            traced,
            |config| {
                register_get(config);
                config["https"][0]["server_name"] = json!("other.invalid");
            },
            |mut stream| assert!(stream.read(&mut [0; 1]).is_err()),
        );
        assert_eq!(out, "Transport{}\n0\nfalse\n0\nfalse\n");
        if traced {
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["status"], "TlsCertificate");
            assert!(rows[0].get("http_code").is_none());
            assert_eq!(rows[0]["transferred"], 0);
        }

        let run = build(Path::new(SAMPLE), flags);
        let (out, rows) = fixture.exchange(&mut run(), traced, |_| {}, |s| probe(s, false));
        assert_eq!(out, "1\nTransport{}\n6\nfalse\nNotConnected{}\n");
        if traced {
            assert_eq!(rows[3]["status"], "TlsTruncated");
            assert_eq!(rows[3]["eof"], false);
            assert_eq!(rows[3]["transferred"], 6);
        }
    }
    let ticket = dir.path().join("tls-ticket.ceru");
    fs::write(&ticket, TICKET).unwrap();
    for flags in [&[][..], &["--with-trace"]] {
        let run = build(&ticket, flags);
        check_ticket(&fixture, &mut run(), !flags.is_empty());
    }
}

pub(super) fn packaged_ticket(program: &mut Command) {
    check_ticket(&Fixture::new(), program, false);
}

pub(super) const TICKET: &str = r#"import "std:net::tcp" as tcp;
import "std:net::tcp::lease" as lease;
print(tcp::connect_tls("monitor").status);
first: = lease::claim("monitor");
second: = lease::transfer("monitor", first);
print(lease::close("monitor", first).status);
print(tcp::send("monitor", array_copy([1u8,0u8])).status);
print(tcp::receive_exact("monitor", 7u64).transferred);
print(lease::close("monitor", second).status);
print(lease::close("monitor", second).status);"#;

fn check_ticket(fixture: &Fixture, cmd: &mut Command, traced: bool) {
    let (out, rows) = fixture.exchange(
        cmd,
        traced,
        |_| {},
        |mut stream| {
            let mut request = [0; 2];
            stream.read_exact(&mut request).unwrap();
            assert_eq!(request, [1, 0]);
            stream.write_all(b"XS3CRET").unwrap();
            // A clean TLS shutdown delivers close_notify before the transport closes.
            assert_eq!(stream.read(&mut [0; 1]).unwrap(), 0);
        },
    );
    assert_eq!(
        out,
        "Ok{}\nPermissionDenied{}\nOk{}\n7\nOk{}\nNotConnected{}\n"
    );
    if !traced {
        assert!(rows.is_empty());
        return;
    }
    let expected = [
        ("connect_tls", "Ok", None, 0),
        ("claim", "Ok", Some(1), 0),
        ("transfer", "Ok", Some(2), 0),
        ("close", "PermissionDenied", None, 0),
        ("send", "Ok", None, 2),
        ("receive_exact", "Ok", None, 7),
        ("close", "Ok", None, 0),
        ("close", "NotConnected", None, 0),
    ];
    assert_eq!(rows.len(), expected.len());
    for (row, (op, status, ticket, count)) in rows.iter().zip(expected) {
        assert_eq!(row["operation"], op);
        assert_eq!(row["status"], status);
        assert_eq!(row.get("lease"), ticket.map(|id| json!(id)).as_ref());
        assert_eq!(row["transferred"], count);
    }
}

#[test]
fn transferred_ticket_sends_one_clean_tls_shutdown() {
    let fixture = Fixture::new();
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("tls-ticket.ceru");
    fs::write(&entry, TICKET).unwrap();
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for traced in [false, true] {
            check_ticket(&fixture, &mut cli(route, flags, &entry), traced);
        }
    }
}

#[test]
fn a_task_can_be_cancelled_and_collected_without_reusing_the_session() {
    for owned in [false, true] {
        let (program, expected) = super::tasks::cancellation(owned);
        check_cancel(&program, expected);
    }
}

fn check_cancel(program: &str, expected: &str) {
    let fixture = Fixture::new();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("cancel.ceru");
    fs::write(
        &source,
        program
            .replace("tcp::connect(", "tcp::connect_tls(")
            .replace("\"echo\"", "\"monitor\""),
    )
    .unwrap();
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let (out, rows) = fixture.exchange(
            &mut cli(route, flags, &source),
            true,
            |_| {},
            |mut s| {
                // The client aborts while the server withholds the reply.
                assert!(s.read(&mut [0; 1]).is_err());
            },
        );
        assert_eq!(out, format!("{expected}NotConnected{{}}\n"));
        assert_eq!(rows.last().unwrap()["status"], "NotConnected");
    }
}

#[test]
fn concurrent_reads_are_denied_even_when_the_requested_array_would_exceed_the_heap_limit() {
    let fixture = Fixture::new();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("busy.ceru");
    fs::write(
        &source,
        r#"import "std:net::tcp" as tcp;
import "std:net::tcp::task" as jobs;
print(tcp::connect_tls("monitor").status);
ticket: = jobs::receive_exact("monitor", 1u64);
print(ticket.state);
print(tcp::receive_exact("monitor", 1048576u64).status);
print(tcp::receive("monitor", 8192u64).status);
print(7);"#,
    )
    .unwrap();
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for traced in [false, true] {
            let (out, rows) = fixture.exchange(
                cli(route, flags, &source).args(["--array-heap-limit", "1024"]),
                traced,
                |c| c["tls"][0]["receive_bytes"] = json!(1_048_576),
                |mut stream| {
                    // Teardown cancels the outstanding one-byte receive.
                    assert!(stream.read(&mut [0; 1]).is_err());
                },
            );
            assert_eq!(
                out,
                "Ok{}\nPending{}\nPermissionDenied{}\nPermissionDenied{}\n7\n"
            );
            if traced {
                let denied: Vec<_> = rows
                    .iter()
                    .filter(|row| row["status"] == "PermissionDenied")
                    .map(|row| {
                        (
                            row["requested"].as_u64().unwrap(),
                            row["transferred"].as_u64().unwrap(),
                        )
                    })
                    .collect();
                assert_eq!(denied, [(1_048_576, 0), (8192, 0)]);
            }
        }
    }
}

#[test]
fn deadline_covers_handshake_even_if_the_peer_never_speaks_tls() {
    let fixture = Fixture::new();
    let (out, rows) = fixture.exchange(
        &mut cli("run", &[], Path::new(GET)),
        true,
        |c| {
            register_get(c);
            c["https"][0]["timeout_ms"] = json!(200);
        },
        |mut stream| {
            // Consume the ClientHello on the raw socket and wait for the caller to give up.
            let mut buffer = [0; 1024];
            while stream.sock.read(&mut buffer).unwrap() != 0 {}
        },
    );
    assert_eq!(out, "TimedOut{}\n0\nfalse\n0\n");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["status"], "TimedOut");
}

#[test]
fn insufficient_array_budget_stops_before_connecting() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("host.json");
    fs::write(&file,serde_json::to_vec(&json!({"schema":"cerune-tcp-config-v3","endpoints":[],"listeners":[],
        "https":[{"name":"checks","server_name":"other.invalid","address":listener.local_addr().unwrap(),
        "path":"/credential","timeout_ms":250,"send_bytes":256,"receive_bytes":4096}]})).unwrap()).unwrap();
    let mut expected = None;
    for (route, flags) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let result = cli(route, flags, Path::new(GET))
            .args([
                "--array-heap-limit",
                "16",
                "--diagnostic-format",
                "runtime-v1",
                "--tcp-config",
            ])
            .arg(&file)
            .arg("--")
            .output()
            .unwrap();
        assert!(!result.status.success());
        let diagnostic = String::from_utf8(result.stderr).unwrap();
        assert!(
            diagnostic.contains("allocation-limit-exceeded") && !diagnostic.contains("credential")
        );
        let stop = diagnostic
            .split("runtime-v1 code=")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap();
        assert_eq!(expected.get_or_insert(stop.to_string()), stop);
    }
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn received_bytes_used_in_failing_expressions_stay_out_of_diagnostics() {
    let fixture = Fixture::new();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("response.ceru");
    let other: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nZ12345";
    for (expression, reason) in [
        ("reply.bytes[n]", "array-index-out-of-bounds"),
        ("1 >> n", "invalid-shift-count"),
    ] {
        fs::write(
            &source,
            format!(
                r#"import "std:net::https" as https;
reply: = https::get("checks", 4096u64);
n: = i64(reply.bytes[0]);
print("ready");
print({expression});
"#
            ),
        )
        .unwrap();
        let mut reference = None;
        for (route, flags) in [
            ("run-vm", &[][..]),
            ("run", &[]),
            ("run-mir", &[]),
            ("run-mir", &["--ssa"]),
        ] {
            let run = |body: &'static [u8], trace, compact| {
                let mut cmd = cli(route, flags, &source);
                if compact {
                    cmd.args(["--diagnostic-format", "runtime-v1"]);
                }
                let (output, history) =
                    fixture.exchange_output(&mut cmd, trace, register_get, move |s| reply(s, body));
                assert!(!output.status.success());
                assert_eq!(output.stdout, b"ready\n");
                let error = String::from_utf8(output.stderr).unwrap();
                assert!(!error.is_empty());
                (error, history)
            };
            let (message, history) = run(OK, true, false);
            assert!(!history.is_empty());
            let (changed, changed_history) = run(other, true, false);
            assert_eq!(message, changed);
            assert!(
                history == changed_history,
                "history varied with body for {route}"
            );
            assert_eq!(message, run(other, false, false).0);
            let record = run(OK, false, true).0;
            assert!(record.contains(reason), "{record}");
            assert_eq!(*reference.get_or_insert(record.clone()), record);
        }
    }
}
