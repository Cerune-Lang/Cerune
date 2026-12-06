use super::database_directory;
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, process::Command};

const SOURCE: &str = r#"
import "std:db" as db;
import "std:db::run" as database;
statement: = db::Statement { sql: "INSERT INTO t VALUES (?1)", parameters: array_copy([db::Value::Text { value: "private bound value" }]) };
requests: = array_copy([statement]);
commit: = db::Request { statements: requests, finish: db::Finish::Commit {} };
undo: = db::Request { statements: requests, finish: db::Finish::Rollback {} };
first: = database::run(undo);
second: = database::run(commit);
third: = database::run(commit);
print(third.failure.reason);
empty: = db::Request { statements: array_repeat::<db::Statement>(statement, 0), finish: db::Finish::Commit {} };
last: = database::run(empty);
print(last.failure.present);
"#;

fn configure(dir: &std::path::Path, max_statements: usize) -> (Connection, std::path::PathBuf) {
    let db = dir.join("data.sqlite");
    let config = dir.join("db.json");
    let conn = Connection::open(&db).unwrap();
    conn.execute("CREATE TABLE t(s TEXT UNIQUE)", []).unwrap();
    fs::write(
        &config,
        json!({"schema":"cerune-sqlite-config-v1","path":db,
        "permissions":{"read":true,"write":true,"ddl":false},
        "limits":{"statements":max_statements,"sql_bytes":128,"parameters":1,"parameter_bytes":64,
        "rows":4,"cells":4,"result_bytes":64,"work_units":100}})
        .to_string(),
    )
    .unwrap();
    (conn, config)
}

#[test]
fn transaction_trace_preserves_call_order_and_effects_on_all_four_executors() {
    let digest = Sha256::digest(b"INSERT INTO t VALUES (?1)")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let mut reference = None;
    for (route, options) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        for mode in ["off", "control", "full", "limited", "byte-limited"] {
            let dir = database_directory();
            let source = dir.path().join("app.ceru");
            let file = dir.path().join("trace.jsonl");
            fs::write(&source, SOURCE).unwrap();
            let (conn, config) = configure(dir.path(), 1);
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune"));
            cmd.arg(route)
                .arg(source)
                .args(options)
                .arg("--db-config")
                .arg(config);
            if mode != "off" {
                cmd.arg("--trace").arg(&file);
            }
            if matches!(mode, "full" | "limited" | "byte-limited") {
                cmd.arg("--trace-db");
            }
            if mode == "limited" {
                cmd.args(["--trace-event-limit", "1"]);
            } else if mode == "byte-limited" {
                cmd.args(["--trace-byte-limit", "100"]);
            }
            let out = cmd.output().unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(out.stdout, b"constraint\nfalse\n");
            assert!(out.stderr.is_empty());
            if mode != "off" {
                let raw = fs::read_to_string(&file).unwrap();
                assert_eq!(fs::read_to_string(&file).unwrap(), raw);
                assert!(!raw.contains("private bound value") && !raw.contains("INSERT INTO"));
                let rows: Vec<Value> = raw
                    .lines()
                    .map(|line| serde_json::from_str(line).unwrap())
                    .collect();
                if mode == "control" {
                    assert!(
                        rows.iter()
                            .all(|r| !r["event"].as_str().unwrap().starts_with("db-"))
                    );
                } else if mode == "limited" {
                    assert_eq!(rows.last().unwrap()["status"], "event-limit");
                } else if mode == "byte-limited" {
                    assert!(raw.len() <= 100);
                    assert_eq!(rows.last().unwrap()["status"], "byte-limit");
                } else {
                    assert_eq!(rows.last().unwrap()["status"], "complete");
                    let events: Vec<_> = rows
                        .into_iter()
                        .filter(|row| {
                            matches!(
                                row["event"].as_str(),
                                Some("db-statement" | "db-transaction")
                            )
                        })
                        .collect();
                    assert_eq!(events.len(), 7);
                    let calls: Vec<_> = SOURCE.match_indices("database::run(").collect();
                    let (pairs, final_call) = events.as_chunks::<2>();
                    assert_eq!(final_call[0]["event"], "db-transaction");
                    assert_eq!(final_call[0]["requested_statements"], 0);
                    assert_eq!(final_call[0]["transaction"], "committed");
                    assert_eq!(final_call[0]["start"], calls[3].0);
                    for (i, pair) in pairs.iter().enumerate() {
                        let stmt = &pair[0];
                        let txn = &pair[1];
                        assert_eq!(stmt["event"], "db-statement");
                        assert_eq!(stmt["sql_sha256"], digest);
                        assert_eq!(stmt["index"], 0);
                        assert_eq!(stmt["parameters"], 1);
                        assert_eq!(stmt["completed"], i < 2);
                        assert_eq!(stmt["changed_rows"], u64::from(i < 2));
                        assert_eq!(txn["event"], "db-transaction");
                        assert_eq!(txn["requested_statements"], 1);
                        assert_eq!(
                            txn["transaction"],
                            ["rolled-back", "committed", "rolled-back"][i]
                        );
                        if i == 2 {
                            assert_eq!(txn["failure"]["code"], "constraint");
                            assert_eq!(txn["failure"]["phase"], "step");
                            assert_eq!(txn["failure"]["statement"], 0);
                        } else {
                            assert!(txn["failure"].is_null());
                        }
                        for event in pair {
                            assert_eq!(event["start"], calls[i].0);
                            let end = calls[i].0 + SOURCE[calls[i].0..].find(')').unwrap() + 1;
                            assert_eq!(event["end"], end);
                            assert!(event["node"].is_number());
                            assert_eq!(event["file"], 1);
                        }
                    }
                    if let Some(expected) = &reference {
                        assert_eq!(&events, expected);
                    } else {
                        reference = Some(events);
                    }
                }
            }
            let saved: Vec<String> = conn
                .prepare("SELECT s FROM t")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            assert_eq!(saved, ["private bound value"]);
        }
    }
}

#[test]
fn database_trace_options_are_checked_before_opening_the_source() {
    let dir = database_directory();
    for (args, message) in [
        (&["--trace-db"][..], "--trace-db requires --trace"),
        (
            &["--trace-db", "--trace", "out.jsonl", "--trace-db"],
            "duplicate --trace-db",
        ),
        (
            &["--db-config", "--trace-db", "--trace", "out.jsonl"],
            "missing value for --db-config",
        ),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_cerune"))
            .current_dir(dir.path())
            .args(["run", "missing.ceru"])
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(message),
            "{out:?}"
        );
        assert!(!dir.path().join("out.jsonl").exists());
    }
}

const HEAP_STOP: &str = r#"import "std:db" as db;
import "std:db::run" as database;
statement: = db::Statement { sql: "INSERT INTO t VALUES ('secret') RETURNING s", parameters: array_repeat::<db::Value>(db::Value::Null {}, 0) };
request: = db::Request { statements: array_copy([statement]), finish: db::Finish::Commit {} };
print("before");
result: = database::run(request);
print("after");
"#;

#[test]
fn rollback_is_recorded_before_a_guest_heap_stop() {
    let source = HEAP_STOP;
    for (route, options) in [
        ("run", &[][..]),
        ("run-mir", &[]),
        ("run-mir", &["--ssa"]),
        ("run-vm", &[]),
    ] {
        let dir = database_directory();
        let (conn, config) = configure(dir.path(), 1);
        let app = dir.path().join("limited.ceru");
        let trace = dir.path().join("stopped.jsonl");
        fs::write(&app, source).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg(route)
            .arg(app)
            .args(options)
            .args([
                "--string-heap-limit",
                "4",
                "--diagnostic-format",
                "runtime-v1",
                "--db-config",
            ])
            .arg(config)
            .arg("--trace")
            .arg(&trace)
            .arg("--trace-db")
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert_eq!(out.stdout, b"before\n");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("allocation-limit-exceeded"),
            "{out:?}"
        );
        let raw = fs::read_to_string(trace).unwrap();
        assert!(!raw.contains("secret"));
        let rows: Vec<Value> = raw
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        let txn = rows
            .iter()
            .position(|r| r["event"] == "db-transaction")
            .unwrap();
        let stop = rows.iter().position(|r| r["event"] == "stop").unwrap();
        assert!(txn < stop);
        assert_eq!(rows[txn]["transaction"], "rolled-back");
        assert_eq!(rows[txn]["failure"]["phase"], "materialize");
        assert_eq!(rows[stop]["code"], "allocation-limit-exceeded");
        assert_eq!(
            rows[txn]["start"],
            source.find("database::run(request)").unwrap()
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

const DUPLICATE_STATEMENTS: &str = r#"import "std:db" as db;
import "std:db::run" as database;
statement: = db::Statement { sql: "INSERT INTO t VALUES ('duplicate')", parameters: array_repeat::<db::Value>(db::Value::Null {}, 0) };
request: = db::Request { statements: array_copy([statement, statement]), finish: db::Finish::Commit {} };
result: = database::run(request);
print(result.failure.phase);
"#;

#[test]
#[ignore = "requires CERUNE_TEST_WAT_HOST"]
fn wat_database_trace_matches_hir() {
    compare_generated_database_trace("wat", &[]);
}

#[test]
#[ignore = "requires Clang, a target and the SQLite runtime archive"]
fn c_database_trace_matches_hir() {
    compare_generated_database_trace("c", &[]);
}

#[test]
#[ignore = "requires Clang, a target and the SQLite runtime archive"]
fn llvm_database_trace_matches_hir() {
    compare_generated_database_trace("llvm", &[]);
}

#[test]
#[ignore = "requires QBE, Clang, a target and the SQLite runtime archive"]
fn qbe_database_trace_matches_hir() {
    compare_generated_database_trace("qbe", &[]);
}

#[test]
#[ignore = "requires Clang, a target and the SQLite runtime archive"]
fn native_database_trace_matches_hir() {
    for route in ["asm", "obj"] {
        for flags in [&[][..], &["--ssa"]] {
            compare_generated_database_trace(route, flags);
        }
    }
}

fn compare_generated_database_trace(route: &str, route_flags: &[&str]) {
    let compiler = env!("CARGO_BIN_EXE_cerune");
    for (source, heap_options, max_statements) in [
        (SOURCE, &[][..], 1),
        (DUPLICATE_STATEMENTS, &[], 1),
        (DUPLICATE_STATEMENTS, &[], 2),
        (HEAP_STOP, &["--string-heap-limit", "4"], 1),
    ] {
        let dir = database_directory();
        let app = dir.path().join("app.ceru");
        let extension = match route {
            "llvm" => "ll",
            "qbe" => "ssa",
            "asm" => "s",
            "obj" => "o",
            _ => route,
        };
        let module = dir.path().join(format!("app.{extension}"));
        fs::write(&app, source).unwrap();
        let mut emitter = Command::new(compiler);
        emitter
            .arg(format!("emit-{route}"))
            .arg(&app)
            .args(route_flags);
        let target = (route != "wat").then(|| std::env::var("CERUNE_TEST_TCP_TARGET").unwrap());
        if let Some(target) = &target {
            emitter.args(["--target", target]);
        }
        let emit = emitter
            .args(heap_options)
            .args(["--with-trace", "-o"])
            .arg(&module)
            .output()
            .unwrap();
        assert!(emit.status.success(), "{emit:?}");
        let exe = dir
            .path()
            .join(format!("app{}", std::env::consts::EXE_SUFFIX));
        if let Some(target) = &target {
            let runtime = dir.path().join("trace-runtime.c");
            let external_trace = (route != "c").then_some(runtime.as_path());
            if let Some(path) = external_trace {
                let out = Command::new(compiler)
                    .args(["emit-trace-runtime", "-o"])
                    .arg(path)
                    .output()
                    .unwrap();
                assert!(out.status.success(), "{out:?}");
            }
            super::tcp_blob::link_client(&module, extension, target, &exe, external_trace);
        }
        for flags in [
            &[][..],
            &["--trace-db"],
            &["--trace-db", "--trace-event-limit", "2"],
            &["--trace-db", "--trace-byte-limit", "300"],
        ] {
            let mut reference = None;
            for generated in [false, true] {
                let run = database_directory();
                let (conn, config) = configure(run.path(), max_statements);
                let trace = run.path().join("events.jsonl");
                let mut cmd = if generated {
                    if route == "wat" {
                        let mut host =
                            Command::new(std::env::var_os("CERUNE_TEST_WAT_HOST").unwrap());
                        host.arg(&module);
                        host
                    } else {
                        let mut client = Command::new(&exe);
                        client.arg("--cerune-runtime-v1");
                        client
                    }
                } else {
                    let mut cmd = Command::new(compiler);
                    cmd.arg("run")
                        .arg(&app)
                        .args(heap_options)
                        .args(["--diagnostic-format", "runtime-v1"]);
                    cmd
                };
                cmd.arg("--db-config")
                    .arg(config)
                    .arg("--trace")
                    .arg(&trace)
                    .args(flags)
                    .arg("--");
                let out = cmd.output().unwrap();
                assert_eq!(
                    out.status.success(),
                    heap_options.is_empty(),
                    "{cmd:?}: {out:?}"
                );
                let raw = fs::read_to_string(trace).unwrap();
                let events: Vec<Value> = raw
                    .lines()
                    .map(|line| serde_json::from_str(line).unwrap())
                    .collect();
                if source == DUPLICATE_STATEMENTS {
                    assert_eq!(
                        out.stdout,
                        if max_statements == 1 {
                            b"validate\n".as_slice()
                        } else {
                            b"step\n"
                        }
                    );
                    if flags == ["--trace-db"] {
                        let db_rows: Vec<_> = events
                            .iter()
                            .filter(|e| e["event"].as_str().unwrap().starts_with("db-"))
                            .collect();
                        let (txn, statements) = db_rows.split_last().unwrap();
                        assert_eq!(txn["event"], "db-transaction");
                        assert_eq!(txn["requested_statements"], 2);
                        if max_statements == 1 {
                            assert!(statements.is_empty());
                            assert_eq!(txn["transaction"], "not-started");
                            assert_eq!(txn["failure"]["phase"], "validate");
                        } else {
                            assert_eq!(statements.len(), 2);
                            for (index, row) in statements.iter().enumerate() {
                                assert_eq!(row["event"], "db-statement");
                                assert_eq!(row["index"], index);
                                assert_eq!(row["completed"], index == 0);
                                assert_eq!(row["changed_rows"], u64::from(index == 0));
                            }
                            assert_eq!(txn["transaction"], "rolled-back");
                            assert_eq!(txn["failure"]["statement"], 1);
                            assert_eq!(txn["failure"]["code"], "constraint");
                        }
                    }
                }
                let saved: Vec<String> = conn
                    .prepare("SELECT s FROM t ORDER BY s")
                    .unwrap()
                    .query_map([], |r| r.get(0))
                    .unwrap()
                    .collect::<Result<_, _>>()
                    .unwrap();
                if source == DUPLICATE_STATEMENTS {
                    assert!(saved.is_empty());
                }
                // The Windows C runtime writes diagnostic line endings as CRLF.
                let diagnostic = String::from_utf8(out.stderr).unwrap().replace("\r\n", "\n");
                let observation = (out.stdout, diagnostic, events, saved);
                if let Some(expected) = &reference {
                    assert_eq!(&observation, expected, "{cmd:?}");
                } else {
                    reference = Some(observation);
                }
            }
        }
    }
}
