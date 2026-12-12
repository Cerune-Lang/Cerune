#[path = "../src/database.rs"]
mod database;
use cerune_lang::{
    ir::NodeId,
    runtime::{
        db::{self, sqlite::Database},
        output::Origin,
    },
    source::Span,
};
use database::Connection;
use wasmi::{Engine, Linker, Module, Store};

const PROBE: &str = include_str!("fixtures/sqlite.wat");
struct Host(Connection);
impl AsRef<Connection> for Host {
    fn as_ref(&self) -> &Connection {
        &self.0
    }
}
impl AsMut<Connection> for Host {
    fn as_mut(&mut self) -> &mut Connection {
        &mut self.0
    }
}
fn limits() -> db::Limits {
    db::Limits {
        statements: 4,
        sql_bytes: 4096,
        parameters: 20,
        parameter_bytes: 2048,
        rows: 10,
        cells: 100,
        result_bytes: 1024,
        work_units: 1000,
    }
}
fn open(limits: db::Limits) -> Database {
    Database::memory(
        db::Permissions {
            read: true,
            write: true,
            ddl: true,
        },
        limits,
    )
    .unwrap()
}
fn setup(limits: db::Limits) -> Host {
    let mut db = open(limits);
    for sql in ["CREATE TABLE t(n INTEGER)", "INSERT INTO t VALUES (1)"] {
        let s = db::Statement {
            sql,
            parameters: &[],
            origin: Origin {
                node_id: NodeId(0),
                span: Span::new(0, 0),
            },
        };
        assert_eq!(
            db.execute(&[s], db::Finish::Commit).report.transaction,
            db::Transaction::Committed
        );
    }
    Host(Connection::new(Some(db)))
}
fn run(store: &mut Store<Host>, source: &str) -> Result<(), wasmi::Error> {
    let module = Module::new(store.engine(), source.as_bytes())?;
    let mut linker = Linker::new(store.engine());
    database::imports(&mut linker, |_, _| {})?;
    let instance = linker.instantiate_and_start(&mut *store, &module)?;
    instance
        .get_typed_func::<(), ()>(&*store, "main")?
        .call(store, ())
}
#[test]
fn private_callback_checks_all_storage_classes_and_reuses_a_rolled_back_connection() {
    let engine = Engine::default();
    let module = Module::new(&engine, PROBE.as_bytes()).unwrap();
    assert_eq!(
        module.exports().map(|e| e.name()).collect::<Vec<_>>(),
        ["main"]
    );
    let mut store = Store::new(&engine, setup(limits()));
    assert!(
        Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .is_err()
    );
    run(&mut store, PROBE).unwrap();
    let report = store.data().0.report().unwrap();
    assert_eq!(report.transaction, db::Transaction::Committed);
    let s = &report.statements[0];
    assert_eq!(
        (s.node_id as u64, s.source_id, s.start, s.end),
        (9007199254740993, 2, 40, 60)
    );
    assert_eq!(
        (s.parameters, s.rows, s.cells, s.changed_rows),
        (5, 1, 5, 1)
    );
    let encoded = serde_json::to_string(report).unwrap();
    assert!(!encoded.contains("UPDATE") && !encoded.contains("日本語"));
}
#[test]
fn guest_trap_and_invalid_row_read_roll_back_before_reuse() {
    for fault in [
        "unreachable",
        "(drop (call $row (i32.const 3) (i64.const 0) (i64.const 3) (i64.const 32)))",
        "(drop (call $batch))",
        "(return (i32.const 99))",
    ] {
        let mut store = Store::new(&Engine::default(), setup(limits()));
        let source = PROBE.replace(
            "(global.get $callback_status))",
            &format!("{fault}\n    (global.get $callback_status))"),
        );
        assert!(run(&mut store, &source).is_err());
        let r = store.data().0.report().unwrap();
        assert_eq!(r.transaction, db::Transaction::RolledBack);
        assert_eq!(r.failure.unwrap().phase, db::Phase::Materialize);
        run(&mut store, PROBE).unwrap(); // The next UPDATE must still return 3.
    }
}
#[test]
fn limits_and_bad_coordinates_do_not_start_a_transaction() {
    let mut store = Store::new(
        &Engine::default(),
        Host(Connection::new(Some(open(db::Limits {
            sql_bytes: 30,
            ..limits()
        })))),
    );
    let head = PROBE.split_once("(func (export \"main\")").unwrap().0;
    run(
        &mut store,
        &format!("{head}(func (export \"main\") (drop (call $batch))))"),
    )
    .unwrap();
    let report = store.data().0.report().unwrap();
    assert_eq!(report.transaction, db::Transaction::NotStarted);
    assert!(report.statements[0].sql_sha256.is_none());
    assert_eq!(report.failure.unwrap().code, db::Code::Limit);
    assert!(
        run(
            &mut store,
            &PROBE.replace(
                "(i64.const 40) (i64.const 60)",
                "(i64.const 60) (i64.const 40)"
            )
        )
        .is_err()
    );
}

#[test]
fn cli_uses_only_the_explicit_database_and_preserves_the_last_committed_value() {
    use std::{fs, process::Command};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("data.sqlite");
    fs::File::create_new(&path).unwrap();
    let config = directory.path().join("config.json");
    let json = serde_json::json!({"schema":"cerune-sqlite-config-v1","path":path,
        "permissions":{"read":true,"write":true,"ddl":true},
        "limits":{"statements":4,"sql_bytes":4096,"parameters":20,"parameter_bytes":2048,"rows":10,"cells":100,"result_bytes":1024,"work_units":1000}});
    fs::write(&config, json.to_string()).unwrap();
    let origin = Origin {
        node_id: NodeId(0),
        span: Span::new(0, 0),
    };
    let statement = |sql| db::Statement {
        sql,
        parameters: &[],
        origin,
    };
    let mut db = db::sqlite::open_config_file(&config).unwrap();
    assert_eq!(
        db.execute(
            &[
                statement("CREATE TABLE t(n INTEGER)"),
                statement("INSERT INTO t VALUES (1)")
            ],
            db::Finish::Commit
        )
        .report
        .transaction,
        db::Transaction::Committed
    );
    drop(db);
    let file = directory.path().join("main.wat");
    fs::write(&file, PROBE).unwrap();
    let host = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cerune-wat-host"));
        cmd.arg(&file);
        cmd
    };
    let absent = host()
        .arg("--")
        .arg("--db-config")
        .arg(&config)
        .output()
        .unwrap();
    assert!(!absent.status.success());
    let success = host()
        .arg("--db-config")
        .arg(&config)
        .arg("--")
        .output()
        .unwrap();
    assert!(success.status.success(), "{:?}", success);
    assert!(success.stdout.is_empty() && success.stderr.is_empty());
    let mut db = db::sqlite::open_config_file(&config).unwrap();
    assert_eq!(
        db.execute(&[statement("SELECT n FROM t")], db::Finish::Commit)
            .results,
        [vec![vec![db::Value::Integer(3)]]]
    );
}

#[test]
fn oversized_parameter_is_rejected_before_reading_its_payload() {
    let mut store = Store::new(
        &Engine::default(),
        setup(db::Limits {
            parameter_bytes: 16,
            ..limits()
        }),
    );
    let source = PROBE.replace(
        "(i64.load (i32.add\n      (select",
        "(unreachable)\n    (i64.load (i32.add\n      (select",
    );
    let head = source.split_once("(func (export \"main\")").unwrap().0;
    run(
        &mut store,
        &format!("{head}(func (export \"main\") (drop (call $batch))))"),
    )
    .unwrap();
    let report = store.data().0.report().unwrap();
    assert_eq!(report.transaction, db::Transaction::NotStarted);
    assert_eq!(report.failure.unwrap().code, db::Code::Limit);
    assert!(report.statements[0].sql_sha256.is_some());
}
