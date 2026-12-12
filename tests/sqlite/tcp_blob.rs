use super::database_directory;
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpListener},
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/sqlite/app/tcp_blob.ceru"
);
const PACKET: [u8; 4] = [0, 255, 13, 10];

fn stored(path: &Path) -> Vec<Vec<u8>> {
    let db = Connection::open(path).unwrap();
    db.prepare("SELECT payload FROM packets ORDER BY rowid")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn tcp_reply_follows_sqlite_commit_on_each_route() {
    for route in [
        &["run"][..],
        &["run-mir"],
        &["run-mir", "--ssa"],
        &["run-vm"],
    ] {
        check_exchange(&route.join(" "), true, || {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
            cmd.arg(route[0]).arg(EXAMPLE).args(&route[1..]);
            cmd
        });
    }
}

fn project_cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sqlite"));
    cmd
}

fn packet_permissions(manifest: &str) -> String {
    let plan = project_cli()
        .args([
            "project",
            "plan",
            "packet-store",
            "--manifest",
            manifest,
            "--json",
        ])
        .output()
        .unwrap();
    assert!(plan.status.success(), "{plan:?}");
    let plan: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    let permissions = &plan["run_permissions"];
    assert_eq!(
        permissions["database"],
        json!({"read":false, "write":true, "ddl":false})
    );
    assert_eq!(permissions["tcp-targets"], json!(["peer"]));
    permissions["sha256"].as_str().unwrap().to_owned()
}

#[test]
fn registered_packet_store_commits_before_reply_under_the_reviewed_permissions() {
    let pin = packet_permissions("Cerune.toml");
    let run = |target: &str, route: &str| {
        let mut cmd = project_cli();
        cmd.args([
            "project",
            "run",
            target,
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--route",
            route,
            "--permissions-sha256",
            &pin,
        ]);
        cmd
    };
    for route in ["hir", "mir", "ssa", "vm"] {
        check_exchange(route, true, || run("packet-store", route));
    }

    // The same permissions file also describes table-count, which only requests SQL reads.
    let rejected = run("table-count", "hir")
        .args([
            "--db-config",
            "missing-db.json",
            "--tcp-config",
            "missing-tcp.json",
        ])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("requests no TCP targets"),
        "{rejected:?}"
    );
}

fn locked_packet_graph() -> serde_json::Value {
    let output = project_cli()
        .args([
            "project",
            "graph",
            "packet-store",
            "--manifest",
            "Cerune.locked.toml",
            "--allow-read",
            ".",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let graph: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let library = &graph["packages"]["packages/packet-format"];
    assert_eq!(library["version"], "1.0.0");
    let edge = graph["imports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"] == "pkg:wire::frame")
        .unwrap();
    assert_eq!(edge["from"], graph["entry"]);
    assert_eq!(library["source_ids"], json!([edge["to"]]));
    graph
}

#[test]
fn locked_packet_store_checks_the_frame_before_writing_or_replying() {
    let graph = locked_packet_graph();
    let sources = &graph["sources"];
    let pin = packet_permissions("Cerune.locked.toml");
    for route in ["hir", "mir", "ssa", "vm"] {
        check_frames(route, true, || {
            let mut cmd = project_cli();
            cmd.args([
                "project",
                "run",
                "packet-store",
                "--manifest",
                "Cerune.locked.toml",
                "--allow-read",
                ".",
                "--route",
                route,
                "--permissions-sha256",
                &pin,
                "--source-sha256",
                sources["source_sha256"].as_str().unwrap(),
                "--dependency-lock-sha256",
                sources["dependency_lock_sha256"].as_str().unwrap(),
            ]);
            cmd
        });
    }
}

fn check_exchange(route: &str, trace: bool, command: impl Fn() -> Command) {
    check_packets(route, trace, command, false);
}

fn check_frames(route: &str, trace: bool, command: impl Fn() -> Command) {
    check_packets(route, trace, command, true);
}

fn check_packets(route: &str, trace: bool, command: impl Fn() -> Command, framed: bool) {
    let mut cases = vec![
        (&PACKET[..], true, "4\nOk{}\n"),
        (&PACKET[..], false, "permission-denied\nOk{}\n"),
        (&PACKET[..2], true, "short packet\nOk{}\n"),
    ];
    if framed {
        cases.push((&[0, 255, 10, 13], true, "invalid terminator\nOk{}\n"));
    }
    for (input, write, stdout) in cases {
        let dir = database_directory();
        let path = dir.path().join("test.sqlite");
        Connection::open(&path)
            .unwrap()
            .execute("CREATE TABLE packets(payload BLOB NOT NULL)", [])
            .unwrap();
        let db = dir.path().join("db.json");
        fs::write(
            &db,
            json!({"schema":"cerune-sqlite-config-v1","path":path,
                "permissions":{"read":true,"write":write,"ddl":false},
                "limits":{"statements":1,"sql_bytes":256,"parameters":1,"parameter_bytes":8,
                "rows":4,"cells":4,"result_bytes":64,"work_units":100}})
            .to_string(),
        )
        .unwrap();
        let tcp = dir.path().join("tcp.json");
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        fs::write(
            &tcp,
            json!({"schema":"cerune-tcp-config-v1","endpoints":[{
                "name":"peer","address":listener.local_addr().unwrap(),"send_bytes":4,
                "receive_bytes":4,"timeout_ms":3000}]})
            .to_string(),
        )
        .unwrap();
        let expected = if write && input == PACKET {
            &PACKET[..]
        } else {
            &[]
        };
        thread::scope(|scope| {
            let peer = scope.spawn(|| {
                let deadline = Instant::now() + Duration::from_secs(10);
                let mut socket = loop {
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                && Instant::now() < deadline =>
                        {
                            thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => panic!("waiting for {route:?}: {e}"),
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                socket.write_all(input).unwrap();
                socket.shutdown(Shutdown::Write).unwrap();
                if !expected.is_empty() {
                    let mut reply = [0; 4];
                    socket.read_exact(&mut reply).unwrap();
                    assert_eq!(reply, PACKET);
                    assert_eq!(stored(&path), [PACKET.to_vec()]);
                }
                let mut extra = [0];
                assert_eq!(socket.read(&mut extra).unwrap(), 0);
            });
            let trace_path = dir.path().join("packet.jsonl");
            let mut run = command();
            if trace {
                run.arg("--trace")
                    .arg(&trace_path)
                    .args(["--trace-tcp", "--trace-db"]);
            }
            let result = run
                .arg("--db-config")
                .arg(&db)
                .arg("--tcp-config")
                .arg(&tcp)
                .arg("--")
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{route:?}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(result.stdout, stdout.as_bytes(), "{route:?}");
            assert!(result.stderr.is_empty());
            if trace {
                let text = fs::read_to_string(&trace_path).unwrap();
                let rows: Vec<serde_json::Value> = text
                    .lines()
                    .map(|s| serde_json::from_str(s).unwrap())
                    .collect();
                let operations: Vec<_> = rows
                    .iter()
                    .filter_map(|row| match row["event"].as_str()? {
                        "tcp" => row["operation"].as_str(),
                        "db-statement" => Some("statement"),
                        "db-transaction" => row["transaction"].as_str(),
                        _ => None,
                    })
                    .collect();
                let expected_ops: &[&str] = if input != PACKET {
                    &["connect", "receive_exact", "disconnect"][..]
                } else if write {
                    &[
                        "connect",
                        "receive_exact",
                        "statement",
                        "committed",
                        "send",
                        "disconnect",
                    ]
                } else {
                    &[
                        "connect",
                        "receive_exact",
                        "statement",
                        "rolled-back",
                        "disconnect",
                    ]
                };
                assert_eq!(operations, expected_ops, "{route}");
            }
            peer.join().unwrap();
        });
        if expected.is_empty() {
            assert!(stored(&path).is_empty());
        }
    }
}

#[test]
#[ignore = "requires Clang and a static library containing the SQLite and TCP ABIs"]
fn generated_clients_store_and_reply_after_commit() {
    for (command, extension) in [("emit-c", "c"), ("emit-llvm", "ll")] {
        run_generated_client(command, extension, &[]);
    }
}

#[test]
#[ignore = "requires QBE 1.3, Clang and a static library containing the SQLite and TCP ABIs"]
fn qbe_client_stores_and_replies_after_commit() {
    run_generated_client("emit-qbe", "ssa", &[]);
}

#[test]
#[ignore = "requires the Rust WAT host in CERUNE_TEST_WAT_HOST"]
fn wat_client_stores_and_replies_after_commit() {
    let dir = database_directory();
    let artifact = dir.path().join("packet.wat");
    let emit = Command::new(env!("CARGO_BIN_EXE_cerune"))
        .args(["emit-wat", EXAMPLE, "--with-trace", "-o"])
        .arg(&artifact)
        .output()
        .unwrap();
    assert!(
        emit.status.success(),
        "{}",
        String::from_utf8_lossy(&emit.stderr)
    );
    let host = std::env::var_os("CERUNE_TEST_WAT_HOST").unwrap();
    check_exchange("emit-wat", true, || {
        let mut cmd = Command::new(&host);
        cmd.arg(&artifact);
        cmd
    });
}

#[test]
#[ignore = "requires Clang and the SQLite and TCP static runtime for the target"]
fn native_clients_store_and_reply_after_commit() {
    for flags in [&[][..], &["--ssa"]] {
        run_generated_client("emit-asm", "s", flags);
        run_generated_client("emit-obj", "o", flags);
    }
}

#[test]
#[ignore = "requires Clang and the SQLite and TCP static runtime for the target"]
fn native_release_runs_with_sqlite_and_tcp_after_relocation() {
    use serde_json::Value;
    use sha2::{Digest, Sha256};
    let dir = database_directory();
    let root = dir.path();
    let target = std::env::var("CERUNE_TEST_TCP_TARGET").unwrap();
    let archive = std::env::var_os("CERUNE_TEST_TCP_RUNTIME").unwrap();
    let compiler = env!("CARGO_BIN_EXE_cerune");
    let selected = root.join("runtime archive");
    fs::copy(&archive, &selected).unwrap();
    let hash = |path: &Path| -> String {
        Sha256::digest(fs::read(path).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let digest = hash(&selected);
    let built = root.join("build");
    let receipt = root.join("candidate.json");
    let archive_path = root.join("packet-store.tar.gz");
    let moved = root.join("moved");
    let read_json =
        |path: &Path| serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap();
    let graph = locked_packet_graph();
    let sources = &graph["sources"];
    let build = project_cli()
        .args([
            "project",
            "build",
            "native",
            "packet-store",
            "--manifest",
            "Cerune.locked.toml",
            "--source-sha256",
            sources["source_sha256"].as_str().unwrap(),
            "--dependency-lock-sha256",
            sources["dependency_lock_sha256"].as_str().unwrap(),
            "--allow-read",
            ".",
            "--ssa",
            "--target",
            &target,
            "--linker",
        ])
        .arg(std::env::var_os("CERUNE_TEST_TCP_CLANG").unwrap())
        .arg("--db-runtime")
        .arg(&selected)
        .arg("--tcp-runtime")
        .arg(&selected)
        .arg("-o")
        .arg(&built)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    fs::remove_file(&selected).unwrap();
    let manifest = read_json(&built.join("manifest.json"));
    let plan = read_json(&built.join("link-plan.json"));
    assert_eq!(manifest["schema"], "cerune-native-build-v5");
    let application = &manifest["project"]["plan"];
    assert_eq!(application["application"], "packet-store");
    assert_eq!(application["entry"], "app/checked_packet.ceru");
    assert_eq!(application["ssa"], true);
    let name = manifest["db_runtime"]["archive"]["path"].as_str().unwrap();
    assert_eq!(plan["inputs"], json!(["program.o", name]));
    let verified = project_cli()
        .args([
            "project",
            "release",
            "verify",
            "--manifest",
            "Cerune.locked.toml",
            "--tests",
            "Cerune.test.toml",
            "--release",
            "Cerune.release.toml",
            "--target",
            &target,
            "--allow-read",
            ".",
            "--build",
        ])
        .arg(&built)
        .arg("--receipt")
        .arg(&receipt)
        .output()
        .unwrap();
    assert!(verified.status.success(), "{verified:?}");
    let candidate = read_json(&receipt);
    assert_eq!(candidate["candidate"]["observed"]["stdout"], "4\nOk{}\n");
    assert_eq!(
        candidate["candidate"]["observed"]["sqlite_rows_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    let routes: Vec<_> = candidate["required_runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            assert_eq!(r["result"]["status"], "PASS");
            r["route"].as_str().unwrap()
        })
        .collect();
    assert_eq!(routes, ["hir", "mir", "ssa", "vm"].repeat(5));
    let package = Command::new(compiler)
        .args(["project", "release", "package", "--receipt"])
        .arg(&receipt)
        .arg("--build")
        .arg(&built)
        .arg("--archive")
        .arg(&archive_path)
        .arg("--json")
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(package.status.success(), "{package:?}");
    let distribution: Value = serde_json::from_slice(&package.stdout).unwrap();
    assert_eq!(
        distribution["extracted"]["executable_sha256"],
        candidate["candidate"]["sha256"]
    );
    assert_eq!(
        distribution["extracted"]["observed"],
        candidate["candidate"]["observed"]
    );
    assert_eq!(
        distribution["schema"],
        "cerune-project-release-distribution-v4"
    );
    assert_eq!(
        distribution["extracted"]["tcp"],
        candidate["candidate"]["tcp"]
    );
    assert_eq!(
        distribution["extracted"]["sqlite"],
        candidate["candidate"]["sqlite"]
    );
    let invalid_archive = root.join("mismatch.tar.gz");
    let mut missing_rows = candidate.clone();
    missing_rows["candidate"]["observed"]
        .as_object_mut()
        .unwrap()
        .remove("sqlite_rows_sha256");
    let mut wrong_peer = candidate.clone();
    wrong_peer["required_runs"][0]["tcp"] = candidate["candidate"]["tcp"].clone();
    for (modified, reason) in [
        (missing_rows, "SQLite row verification"),
        (wrong_peer, "lacks matching results"),
    ] {
        fs::write(&receipt, serde_json::to_vec(&modified).unwrap()).unwrap();
        let mismatch = Command::new(compiler)
            .args(["project", "release", "package", "--receipt"])
            .arg(&receipt)
            .arg("--build")
            .arg(&built)
            .arg("--archive")
            .arg(&invalid_archive)
            .output()
            .unwrap();
        assert!(!mismatch.status.success());
        assert!(
            String::from_utf8_lossy(&mismatch.stderr).contains(reason),
            "{mismatch:?}"
        );
        assert!(!invalid_archive.exists());
    }
    let compressed = flate2::read::GzDecoder::new(fs::File::open(&archive_path).unwrap());
    tar::Archive::new(compressed).unpack(&moved).unwrap();
    let released = read_json(&moved.join("release.json"));
    assert_eq!(released["schema"], "cerune-native-release-v5");
    let requirements = read_json(&moved.join("runtime-requirements.json"));
    let runtime = read_json(&built.join("runtime.json"));
    for (key, config) in [
        ("db_runtime", "--db-config"),
        ("tcp_runtime", "--tcp-config"),
    ] {
        let record = &manifest[key];
        assert_eq!(record["archive"]["path"], name);
        assert_eq!(record["archive"]["sha256"], digest);
        assert_eq!(record["configuration"]["startup"]["option"], config);
        for other in [&plan, &runtime, &requirements, &released] {
            assert_eq!(&other[key], record);
        }
    }
    let saved = moved.join("build").join(name);
    assert_eq!(hash(&saved), digest);
    let executable = moved.join(released["entry"].as_str().unwrap());
    let extracted = read_json(&moved.join("build/manifest.json"));
    for key in ["source_sha256", "dependency_lock_sha256"] {
        assert_eq!(manifest["project"][key], sources[key]);
        assert_eq!(candidate["candidate"][key], sources[key]);
        assert_eq!(extracted["project"][key], sources[key]);
    }
    check_frames("release native", false, || {
        let mut cmd = Command::new(&executable);
        cmd.arg("--cerune-runtime-v1");
        cmd
    });

    let mut wrong = manifest;
    wrong["schema"] = json!("cerune-native-build-v4");
    fs::write(built.join("manifest.json"), wrong.to_string()).unwrap();
    let invalid = root.join("invalid-release");
    let rejected = Command::new(compiler)
        .args(["release", "native"])
        .arg(&built)
        .arg("-o")
        .arg(&invalid)
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("inconsistent runtime records"));
    assert!(!invalid.exists());
}

fn run_generated_client(command: &str, extension: &str, flags: &[&str]) {
    let dir = database_directory();
    let source = dir.path().join(format!("packet.{extension}"));
    let target = std::env::var("CERUNE_TEST_TCP_TARGET").unwrap();
    let windows = target == "x86_64-pc-windows-msvc";
    let exe = dir
        .path()
        .join(if windows { "packet.exe" } else { "packet" });
    let emit = Command::new(env!("CARGO_BIN_EXE_cerune"))
        .args([command, EXAMPLE, "--target", &target, "--with-trace"])
        .args(flags)
        .arg("-o")
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        emit.status.success(),
        "{}",
        String::from_utf8_lossy(&emit.stderr)
    );
    let runtime = dir.path().join("trace.c");
    if extension != "c" {
        let out = Command::new(env!("CARGO_BIN_EXE_cerune"))
            .args(["emit-trace-runtime", "-o"])
            .arg(&runtime)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    link_client(
        &source,
        extension,
        &target,
        &exe,
        (extension != "c").then_some(runtime.as_path()),
    );
    check_exchange(command, true, || {
        let mut cmd = Command::new(&exe);
        cmd.arg("--cerune-runtime-v1");
        cmd
    });
}

pub(super) fn link_client(
    source: &Path,
    extension: &str,
    target: &str,
    exe: &Path,
    trace_runtime: Option<&Path>,
) {
    let source = if extension == "ssa" {
        assert!(
            !std::fs::read(source).unwrap().contains(&b'\r'),
            "QBE IL must use LF on every host"
        );
        let assembly = source.with_extension("s");
        let qbe = std::env::var_os("CERUNE_TEST_QBE").unwrap();
        let result = Command::new(qbe)
            .args([
                "-t",
                if target == "x86_64-pc-windows-msvc" {
                    "amd64_win"
                } else {
                    "amd64_sysv"
                },
                "-o",
            ])
            .arg(&assembly)
            .arg(source)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assembly
    } else {
        source.to_path_buf()
    };

    let mut link = Command::new(std::env::var_os("CERUNE_TEST_TCP_CLANG").unwrap());
    link.arg(format!("--target={target}"));
    if extension == "c" {
        link.arg("-std=c11");
    }
    if target == "x86_64-pc-windows-msvc" {
        link.args([
            "-D_CRT_SECURE_NO_WARNINGS",
            "-fms-runtime-lib=dll",
            "-Wl,/nodefaultlib:libcmt",
        ]);
    }
    link.arg(source).args(trace_runtime);
    link.arg(std::env::var_os("CERUNE_TEST_TCP_RUNTIME").unwrap());
    match target {
        "x86_64-pc-windows-msvc" => link.args([
            "-llegacy_stdio_definitions",
            "-lmsvcrt",
            "-lkernel32",
            "-lntdll",
            "-luserenv",
            "-lws2_32",
            "-ldbghelp",
            "-ladvapi32",
            "-lbcrypt",
        ]),
        "x86_64-unknown-linux-gnu" => link.args([
            "-lgcc_s",
            "-lutil",
            "-lrt",
            "-lpthread",
            "-lm",
            "-ldl",
            "-lc",
        ]),
        _ => panic!("unsupported target {target}"),
    };
    let result = link.arg("-o").arg(exe).output().unwrap();
    assert!(result.status.success(), "{result:?}");
}
