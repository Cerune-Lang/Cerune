#![cfg(feature = "sqlite")]
use cerune_lang::{
    ir::NodeId,
    runtime::{
        db::{sqlite::Database, *},
        output::Origin,
    },
    source::Span,
};

const ALL: Permissions = Permissions {
    read: true,
    write: true,
    ddl: true,
};
const LIMITS: Limits = Limits {
    statements: 16,
    sql_bytes: 4096,
    parameters: 32,
    parameter_bytes: 4096,
    rows: 32,
    cells: 160,
    result_bytes: 8192,
    work_units: 1000,
};

fn database_directory() -> tempfile::TempDir {
    let root = std::env::temp_dir();
    // SQLite opens with NOFOLLOW. macOS supplies /var/folders through /var's symlink.
    #[cfg(unix)]
    let root = root.canonicalize().unwrap();
    tempfile::tempdir_in(root).unwrap()
}

#[cfg(unix)]
#[test]
fn database_paths_through_symbolic_links_are_rejected() {
    let temp = database_directory();
    let path = temp.path().join("data.sqlite");
    std::fs::File::create_new(&path).unwrap();
    let link = temp.path().join("link");
    std::os::unix::fs::symlink(temp.path(), &link).unwrap();
    assert!(Database::open_existing(&link.join("data.sqlite"), ALL, LIMITS).is_err());
    Database::open_existing(&path, ALL, LIMITS).unwrap();
}

fn stmt<'a>(sql: &'a str, parameters: &'a [Value], n: usize) -> Statement<'a> {
    Statement {
        sql,
        parameters,
        origin: Origin {
            node_id: NodeId(n),
            span: Span::new(n * 10, n * 10 + 4),
        },
    }
}
fn committed(db: &mut Database, statements: &[Statement<'_>]) -> Outcome {
    let outcome = db.execute(statements, Finish::Commit);
    assert_eq!(
        outcome.report.transaction,
        Transaction::Committed,
        "{:?}",
        outcome.report
    );
    outcome
}

#[test]
fn bound_storage_classes_order_and_observations_survive_commit_and_rollback() {
    let data = [
        Value::Null,
        Value::Integer(i64::MIN),
        Value::Real(1.5),
        Value::Text("桜\0\r\n'\u{301}".into()),
        Value::Blob(vec![0, 255]),
    ];
    let mut db = Database::memory(ALL, LIMITS).unwrap();
    let outcome = committed(
        &mut db,
        &[
            stmt(
                "CREATE TABLE vals(seq INTEGER PRIMARY KEY, a,b,c,d,e)",
                &[],
                7,
            ),
            stmt("INSERT INTO vals VALUES (3,?1,?2,?3,?4,?5)", &data, 8),
            stmt(
                "INSERT INTO vals VALUES (1,NULL,NULL,NULL,NULL,NULL)",
                &[],
                9,
            ),
            stmt("SELECT a,b,c,d,e FROM vals ORDER BY seq", &[], 10),
        ],
    );
    assert_eq!(outcome.results[3], [vec![Value::Null; 5], data.to_vec()]);
    let report = &outcome.report.statements[3];
    assert!(report.completed);
    assert_eq!(
        (report.node_id, report.source_id, report.start, report.end),
        (10, 0, 100, 104)
    );
    assert_eq!((report.rows, report.cells), (2, 10));
    assert_eq!(outcome.report.statements[1].changed_rows, 1);
    let snapshot = serde_json::to_vec(&outcome.report).unwrap();
    assert_eq!(serde_json::to_vec(&outcome.report).unwrap(), snapshot);
    let loaded: Report = serde_json::from_slice(&snapshot).unwrap();
    assert_eq!(loaded, outcome.report);
    let mut wrong: serde_json::Value = serde_json::from_slice(&snapshot).unwrap();
    wrong["schema"] = "unknown".into();
    assert!(serde_json::from_value::<Report>(wrong).is_err());
    let text = std::str::from_utf8(&snapshot).unwrap();
    for secret in ["SELECT", "INSERT", "桜"] {
        assert!(!text.contains(secret));
    }
    let cancelled = db.execute(&[stmt("DELETE FROM vals", &[], 11)], Finish::Rollback);
    assert_eq!(cancelled.report.transaction, Transaction::RolledBack);
    assert_eq!(cancelled.report.statements[0].changed_rows, 2);
    let failed = db.execute(
        &[
            stmt("DELETE FROM vals WHERE seq=1", &[], 12),
            stmt("INSERT INTO vals(seq) VALUES (3)", &[], 13),
            stmt("DELETE FROM vals", &[], 14),
        ],
        Finish::Commit,
    );
    let reason = failed.report.failure.unwrap();
    assert_eq!(
        (reason.statement, reason.phase, reason.code),
        (Some(1), Phase::Step, Code::Constraint)
    );
    assert_eq!(failed.report.transaction, Transaction::RolledBack);
    assert!(!failed.report.statements[2].completed);
    assert_eq!(
        committed(
            &mut db,
            &[stmt("SELECT seq FROM vals ORDER BY seq", &[], 15)]
        )
        .results[0],
        [vec![Value::Integer(1)], vec![Value::Integer(3)]]
    );
}

#[test]
fn parameter_text_and_empty_values_keep_their_storage_classes() {
    let mut db = Database::memory(ALL, LIMITS).unwrap();
    let values = [
        Value::Text("sample ' ; -- ?2\0末尾".into()),
        Value::Text(String::new()),
        Value::Blob(Vec::new()),
        Value::Null,
    ];
    let outcome = committed(&mut db, &[stmt("SELECT ?1, ?2, ?3, ?4", &values, 1)]);
    assert_eq!(outcome.results[0], [values.to_vec()]);
    assert_eq!(outcome.report.statements.len(), 1);
    let report = serde_json::to_string(&outcome.report).unwrap();
    assert!(!report.contains("sample"));
    assert!(!report.contains("末尾"));
}

#[test]
fn read_write_ddl_and_unsupported_operations_have_distinct_permissions() {
    let temp = database_directory();
    let path = temp.path().join("data.sqlite");
    std::fs::File::create_new(&path).unwrap();
    let mut setup = Database::open_existing(&path, ALL, LIMITS).unwrap();
    committed(&mut setup, &[stmt("CREATE TABLE t(id)", &[], 0)]);
    drop(setup);
    let mut read = Database::open_existing(
        &path,
        Permissions {
            read: true,
            write: false,
            ddl: false,
        },
        LIMITS,
    )
    .unwrap();
    committed(&mut read, &[stmt("SELECT id FROM t", &[], 0)]);
    for (sql, expected) in [
        ("INSERT INTO t VALUES (1)", Permission::Write),
        ("CREATE TABLE other(id)", Permission::Ddl),
        ("ATTACH ':memory:' AS another", Permission::Attach),
        ("PRAGMA user_version", Permission::Pragma),
        (
            "SELECT load_extension('never-loaded')",
            Permission::Extension,
        ),
        ("COMMIT", Permission::Transaction),
    ] {
        let out = read.execute(&[stmt(sql, &[], 0)], Finish::Commit);
        let error = out.report.failure.unwrap();
        assert_eq!(
            (error.code, error.denied),
            (Code::PermissionDenied, Some(expected)),
            "{sql}: {error:?}"
        );
        assert_eq!(out.report.transaction, Transaction::RolledBack);
    }
    let mut write = Database::open_existing(
        &path,
        Permissions {
            read: false,
            write: true,
            ddl: false,
        },
        LIMITS,
    )
    .unwrap();
    committed(
        &mut write,
        &[stmt("INSERT INTO t VALUES (?1)", &[Value::Integer(42)], 0)],
    );
    let reason = write
        .execute(&[stmt("SELECT id FROM t", &[], 0)], Finish::Commit)
        .report
        .failure
        .unwrap();
    assert_eq!(reason.denied, Some(Permission::Read));
    assert_eq!(
        committed(&mut read, &[stmt("SELECT id FROM t", &[], 0)]).results[0],
        [vec![Value::Integer(42)]]
    );
}

#[test]
fn limits_conversion_and_single_statement_errors_leave_the_connection_usable() {
    let mut db = Database::memory(
        ALL,
        Limits {
            rows: 2,
            work_units: 50,
            ..LIMITS
        },
    )
    .unwrap();
    for (sql, params, code) in [
        ("SELECT ?1", vec![], Code::ParameterCount),
        ("SELECT ?1", vec![Value::Real(f64::NAN)], Code::InvalidReal),
        ("SELECT CAST(x'ff' AS TEXT)", vec![], Code::InvalidText),
        ("SELECT 1; SELECT 2", vec![], Code::InvalidSql),
        (
            "SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3",
            vec![],
            Code::Limit,
        ),
        (
            "WITH RECURSIVE x(n) AS (VALUES(0) UNION ALL SELECT n+1 FROM x WHERE n<100000) SELECT sum(n) FROM x",
            vec![],
            Code::WorkLimit,
        ),
    ] {
        let out = db.execute(&[stmt(sql, &params, 2)], Finish::Commit);
        assert_eq!(
            out.report.failure.unwrap().code,
            code,
            "{sql}: {:?}",
            out.report
        );
        assert!(matches!(
            out.report.transaction,
            Transaction::NotStarted | Transaction::RolledBack
        ));
    }
    assert_eq!(
        committed(&mut db, &[stmt("SELECT ';' /* ; */; -- ;", &[], 2)]).results[0],
        [vec![Value::Text(";".into())]]
    );
}

#[test]
fn independent_databases_compare_logical_contents_after_reopen() {
    let temp = database_directory();
    let mut observed = Vec::new();
    for (name, page_size) in [("a", 4096), ("b", 8192)] {
        let path = temp.path().join(name);
        let init = rusqlite::Connection::open(&path).unwrap();
        init.pragma_update(None, "page_size", page_size).unwrap();
        init.execute_batch("CREATE TABLE items(id PRIMARY KEY, value)")
            .unwrap();
        drop(init);
        let mut db = Database::open_existing(&path, ALL, LIMITS).unwrap();
        let result = committed(
            &mut db,
            &[stmt(
                "INSERT INTO items VALUES (?1,?2)",
                &[Value::Integer(9), Value::Text("保存".into())],
                1,
            )],
        );
        let cancelled = db.execute(&[stmt("DELETE FROM items", &[], 2)], Finish::Rollback);
        drop(db);
        let mut reopened = Database::open_existing(&path, ALL, LIMITS).unwrap();
        let rows = committed(
            &mut reopened,
            &[stmt("SELECT id,value FROM items ORDER BY id", &[], 3)],
        )
        .results;
        observed.push((result.report, cancelled.report, rows));
    }
    assert_eq!(observed[0], observed[1]);
    assert_eq!(
        observed[0].2[0],
        [vec![Value::Integer(9), Value::Text("保存".into())]]
    );
    assert_ne!(
        std::fs::read(temp.path().join("a")).unwrap(),
        std::fs::read(temp.path().join("b")).unwrap()
    );
}

#[test]
fn deferred_constraint_during_commit_and_busy_during_step_have_distinct_reports() {
    let temp = database_directory();
    let path = temp.path().join("busy.sqlite");
    std::fs::File::create_new(&path).unwrap();
    let mut db = Database::open_existing(&path, ALL, LIMITS).unwrap();
    committed(
        &mut db,
        &[
            stmt("CREATE TABLE parent (id INTEGER PRIMARY KEY)", &[], 0),
            stmt(
                "CREATE TABLE child (id REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)",
                &[],
                1,
            ),
        ],
    );
    let insert = [stmt(
        "INSERT INTO child VALUES (?1)",
        &[Value::Integer(2)],
        2,
    )];
    let deferred = db.execute(&insert, Finish::Commit);
    let err = deferred.report.failure.unwrap();
    assert_eq!(
        (err.phase, err.code, err.statement),
        (Phase::Commit, Code::Constraint, None)
    );
    assert_eq!(deferred.report.transaction, Transaction::RolledBack);
    assert!(deferred.report.statements[0].completed);
    let locked = rusqlite::Connection::open(&path).unwrap();
    locked.execute_batch("BEGIN IMMEDIATE").unwrap();
    let busy = db.execute(&insert, Finish::Commit);
    let err = busy.report.failure.unwrap();
    assert_eq!(
        (err.phase, err.code, err.statement),
        (Phase::Step, Code::Busy, Some(0))
    );
    assert_eq!(busy.report.transaction, Transaction::RolledBack);
    locked.execute_batch("ROLLBACK").unwrap();
    assert_eq!(
        committed(&mut db, &[stmt("SELECT count(*) FROM child", &[], 0)]).results[0],
        [vec![Value::Integer(0)]]
    );
}

#[test]
fn cerune_statement_example_preserves_values_on_all_four_executors() {
    use cerune_lang::{bytecode, ir_executor, mir, mir_executor, modules, ssa_executor, vm};
    let input = modules::from_source(include_str!("../examples/sqlite_values.ceru")).unwrap();
    assert!(input.source_manifest().contains("std:db"));
    let hir = input.to_ir().unwrap();
    let mir = mir::lower(&hir).unwrap();
    let expected = "5\nNULL\n-7\n1.5\n6\n[0, 255]\n";
    assert_eq!(ir_executor::run(&hir).unwrap(), expected);
    assert_eq!(mir_executor::run(&mir).unwrap(), expected);
    assert_eq!(
        ssa_executor::run(&mir::ssa::construct(&mir).unwrap()).unwrap(),
        expected
    );
    assert_eq!(vm::run(&bytecode::lower(&hir).unwrap()).unwrap(), expected);
}

#[test]
fn result_conversion_precedes_commit_and_preserves_the_failing_origin() {
    let mut db = Database::memory(ALL, LIMITS).unwrap();
    committed(&mut db, &[stmt("CREATE TABLE t(id)", &[], 1)]);
    let sql = [
        stmt("INSERT INTO t VALUES (1) RETURNING id", &[], 2),
        stmt("INSERT INTO t VALUES (2) RETURNING id", &[], 3),
        stmt("INSERT INTO t VALUES (3) RETURNING id", &[], 4),
    ];
    for (error, code) in [
        (MaterializeError::Limit, Code::Limit),
        (MaterializeError::AllocationFailed, Code::AllocationFailed),
    ] {
        let mut seen = Vec::new();
        let out = db.execute_with_results(&sql, Finish::Commit, |origin, rows| {
            seen.push(origin.node_id.0);
            match rows[0][0] {
                Value::Integer(1) => Ok(1_i64),
                Value::Integer(2) => Err(error),
                _ => panic!("unexpected result"),
            }
        });
        assert_eq!(seen, [2, 3]);
        assert_eq!(out.results, [1]);
        let fail = out.report.failure.unwrap();
        assert_eq!(
            (fail.statement, fail.phase, fail.code),
            (Some(1), Phase::Materialize, code)
        );
        assert_eq!(out.report.transaction, Transaction::RolledBack);
        let record = &out.report.statements[1];
        assert_eq!((record.node_id, record.start, record.end), (3, 30, 34));
        assert_eq!(
            (record.completed, record.changed_rows, record.rows),
            (false, 1, 1)
        );
        assert!(!out.report.statements[2].completed);
        assert_eq!(
            committed(&mut db, &[stmt("SELECT count(*) FROM t", &[], 5)]).results[0],
            [vec![Value::Integer(0)]]
        );
    }
    let out = db.execute_with_results(&sql, Finish::Commit, |_, rows| Ok(rows.len()));
    assert_eq!(out.results, [1, 1, 1]);
    assert_eq!(out.report.transaction, Transaction::Committed);
}

#[test]
fn unwinding_during_conversion_releases_writes_and_keeps_the_connection_usable() {
    let mut db = Database::memory(ALL, LIMITS).unwrap();
    committed(&mut db, &[stmt("CREATE TABLE t(id)", &[], 0)]);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        db.execute_with_results(
            &[stmt("INSERT INTO t VALUES (42)", &[], 1)],
            Finish::Commit,
            |_, _| -> Result<(), MaterializeError> { panic!("embedding unwound") },
        );
    }));
    assert!(panic.is_err());
    assert_eq!(
        committed(&mut db, &[stmt("SELECT count(*) FROM t", &[], 2)]).results[0],
        [vec![Value::Integer(0)]]
    );
}

#[test]
fn source_query_preserves_all_storage_classes_and_call_sites_on_four_executors() {
    use cerune_lang::{ir, ir_executor, modules};
    let source = include_str!("../examples/sqlite/query.ceru");
    let input = modules::from_source(source).unwrap();
    let hir = input.to_ir().unwrap();
    assert!(ir::text::emit(&hir).contains("db.run("));
    let mut db = Database::memory(ALL, LIMITS).unwrap();
    let (result, last) = ir_executor::run_with_database(&hir, &mut db, 128.try_into().unwrap());
    assert_eq!(result.unwrap(), "NULL\n-7\n1.5\n6\n[0, 255]\n");
    let last = last.unwrap();
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    let limit = 128.try_into().unwrap();
    let (m, mr) = cerune_lang::mir_executor::run_with_database(
        &mir,
        &mut Database::memory(ALL, LIMITS).unwrap(),
        limit,
    );
    let (s, sr) = cerune_lang::ssa_executor::run_with_database(
        &ssa,
        &mut Database::memory(ALL, LIMITS).unwrap(),
        limit,
    );
    assert_eq!(m.unwrap(), "NULL\n-7\n1.5\n6\n[0, 255]\n");
    assert_eq!(s.unwrap(), "NULL\n-7\n1.5\n6\n[0, 255]\n");
    let bytecode = cerune_lang::bytecode::lower(&hir).unwrap();
    assert!(cerune_lang::bytecode::format_program(&bytecode).contains("db.run type@"));
    let (v, vr) = cerune_lang::vm::run_with_database(
        &bytecode,
        &mut Database::memory(ALL, LIMITS).unwrap(),
        limit,
    );
    assert_eq!(v.unwrap(), "NULL\n-7\n1.5\n6\n[0, 255]\n");
    assert_eq!(vr.as_ref(), Some(&last));
    let stop = cerune_lang::run_bytecode(&bytecode).unwrap_err();
    assert_eq!(
        stop.vm_error().kind(),
        cerune_lang::vm::VmErrorKind::DatabaseUnconfigured
    );
    let Some(cerune_lang::bytecode::InstructionOrigin::Source { node_id, span }) = stop.origin()
    else {
        panic!("missing VM call site")
    };
    assert_eq!(
        (node_id.0, span.start(), span.end()),
        (
            last.statements[0].node_id,
            last.statements[0].start,
            last.statements[0].end
        )
    );
    assert_eq!(mr.as_ref(), Some(&last));
    assert_eq!(sr.as_ref(), Some(&last));
    assert_eq!(last.transaction, Transaction::Committed);
    let statement = &last.statements[0];
    let entry = input
        .sources
        .files()
        .find(|file| file.text() == source)
        .unwrap();
    assert_eq!(entry.id().index(), statement.source_id);
    assert_eq!(
        &source[statement.start..statement.end],
        "database::run(request)"
    );
    assert_eq!(
        (statement.rows, statement.cells, statement.parameters),
        (1, 5, 5)
    );
    let missing = ir_executor::run(&hir).unwrap_err();
    assert!(matches!(
        missing.kind(),
        ir_executor::ErrorKind::DatabaseUnconfigured
    ));
    assert_eq!(missing.origin().unwrap().node_id.0, statement.node_id);
}

#[test]
fn cli_uses_only_the_explicit_database_and_reports_a_denied_write_in_cerune() {
    use std::process::Command;
    let temp = database_directory();
    let db = temp.path().join("data.sqlite");
    let config = temp.path().join("read.json");
    let app = temp.path().join("write.ceru");
    let sql = rusqlite::Connection::open(&db).unwrap();
    sql.execute_batch("CREATE TABLE t(x)").unwrap();
    std::fs::write(&app, r#"
import "std:db" as db;
import "std:db::run" as database;
stmt: db::Statement = db::Statement { sql: "INSERT INTO t VALUES (?1) RETURNING x", parameters: array_copy([db::Value::Integer {value: 42}]) };
request: db::Request = db::Request { statements: array_copy([stmt]), finish: db::Finish::Commit {} };
outcome: db::Outcome = database::run(request);
if outcome.failure.present { print(outcome.failure.phase); print(outcome.failure.denied); }
else { print(array_len(outcome.results[0].rows)); }
"#).unwrap();
    let mut settings = serde_json::json!({
        "schema":"cerune-sqlite-config-v1", "path": db,
        "permissions":{"read":true,"write":false,"ddl":false},
        "limits":{"statements":4,"sql_bytes":1024,"parameters":8,"parameter_bytes":1024,
            "rows":4,"cells":16,"result_bytes":1024,"work_units":100}
    });
    let run = |entry: &std::path::Path, command: &str, ssa: bool| {
        Command::new(env!("CARGO_BIN_EXE_cerune"))
            .arg(command)
            .arg(entry)
            .args(ssa.then_some("--ssa"))
            .arg("--db-config")
            .arg(&config)
            .current_dir(temp.path())
            .output()
            .unwrap()
    };
    for write in [false, true] {
        settings["permissions"]["write"] = write.into();
        std::fs::write(&config, settings.to_string()).unwrap();
        for (route, ssa) in [
            ("run", false),
            ("run-mir", false),
            ("run-mir", true),
            ("run-vm", false),
        ] {
            let out = run(&app, route, ssa);
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                out.stdout,
                if write {
                    b"1\n".as_slice()
                } else {
                    b"prepare\nwrite\n"
                }
            );
        }
    }
    assert_eq!(
        sql.query_row("SELECT x FROM t", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        42
    );
    settings["permissions"]["attach"] = true.into();
    std::fs::write(&config, settings.to_string()).unwrap();
    assert!(!run(&app, "run", false).status.success());
    assert!(!run(&app, "run-vm", false).status.success());
}

#[test]
fn guest_heap_limit_rolls_back_insert_and_preserves_prior_output() {
    use cerune_lang::{ir_executor, modules, runtime::FailureCode};
    let source = r#"
import "std:db" as db;
import "std:db::run" as database;
stmt: db::Statement = db::Statement { sql: "INSERT INTO t VALUES (?1) RETURNING 'hello'", parameters: array_copy([db::Value::Integer {value: 1}]) };
request: db::Request = db::Request { statements: array_copy([stmt]), finish: db::Finish::Commit {} };
print("before");
result: db::Outcome = database::run(request);
print("after");
"#;
    let mut hir = modules::from_source(source).unwrap().to_ir().unwrap();
    hir.string_heap_limit = 4;
    let mut db = Database::memory(ALL, LIMITS).unwrap();
    committed(&mut db, &[stmt("CREATE TABLE t(x)", &[], 0)]);
    let (result, report) = ir_executor::run_with_database(&hir, &mut db, 128.try_into().unwrap());
    let error = result.unwrap_err();
    assert_eq!(error.output(), "before\n");
    assert_eq!(
        error.runtime_failure().unwrap().code,
        FailureCode::AllocationLimitExceeded
    );
    let report = report.unwrap();
    assert_eq!(report.transaction, Transaction::RolledBack);
    assert_eq!(report.failure.unwrap().phase, Phase::Materialize);
    let mir = cerune_lang::mir::lower(&hir).unwrap();
    let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
    for route in ["mir", "ssa", "vm"] {
        let mut fresh = Database::memory(ALL, LIMITS).unwrap();
        committed(&mut fresh, &[stmt("CREATE TABLE t(x)", &[], 0)]);
        let limit = 128.try_into().unwrap();
        let (stop, prior, record) = if route == "mir" {
            let (result, record) =
                cerune_lang::mir_executor::run_with_database(&mir, &mut fresh, limit);
            let e = result.unwrap_err();
            (e.runtime_failure(), e.output().to_owned(), record)
        } else if route == "ssa" {
            let (result, record) =
                cerune_lang::ssa_executor::run_with_database(&ssa, &mut fresh, limit);
            let e = result.unwrap_err();
            (e.runtime_failure(), e.output().to_owned(), record)
        } else {
            let (result, record) = cerune_lang::vm::run_with_database(
                &cerune_lang::bytecode::lower(&hir).unwrap(),
                &mut fresh,
                limit,
            );
            let e = result.unwrap_err();
            (
                e.runtime_failure(),
                e.vm_error().output().to_owned(),
                record,
            )
        };
        assert_eq!(stop, error.runtime_failure(), "{route}");
        assert_eq!(prior, error.output(), "{route}");
        assert_eq!(record.as_ref(), Some(&report), "{route}");
        assert_eq!(
            committed(&mut fresh, &[stmt("SELECT count(*) FROM t", &[], 1)]).results[0],
            [vec![Value::Integer(0)]]
        );
    }
    assert_eq!(
        error.origin().unwrap().node_id.0,
        report.statements[0].node_id
    );
    assert_eq!(
        committed(&mut db, &[stmt("SELECT count(*) FROM t", &[], 1)]).results[0],
        [vec![Value::Integer(0)]]
    );
}

#[test]
fn database_operation_is_rejected_by_routes_without_a_database_connection() {
    use cerune_lang::{codegen, modules};
    let hir = modules::from_source(include_str!("../examples/sqlite/query.ceru"))
        .unwrap()
        .to_ir()
        .unwrap();
    for diagnostic in [
        codegen::c::emit_c(&hir).unwrap_err(),
        codegen::llvm::emit_llvm(&hir).unwrap_err(),
        codegen::qbe::emit_qbe(&hir).unwrap_err(),
    ] {
        assert!(
            diagnostic.message().contains("db.run"),
            "{}",
            diagnostic.message()
        );
        assert!(diagnostic.primary_span().is_some());
    }
}

#[test]
fn source_and_adapter_agree_on_rows_and_reopened_data() {
    use cerune_lang::{ir_executor, modules};
    const UPDATE: &str = "UPDATE t SET n=n+?1 RETURNING n";
    const SELECT: &str = "SELECT n FROM t WHERE n=?1";
    const FAIL: &str = "INSERT INTO t VALUES (?1)";
    for (second, finish, stored) in [
        (SELECT, Finish::Commit, 3_i64),
        (SELECT, Finish::Rollback, 1_i64),
        (FAIL, Finish::Commit, 1_i64),
    ] {
        let directory = database_directory();
        let paths = [
            directory.path().join("source.db"),
            directory.path().join("adapter.db"),
            directory.path().join("mir.db"),
            directory.path().join("ssa.db"),
            directory.path().join("vm.db"),
        ];
        for (path, page) in paths.iter().zip([4096, 8192, 4096, 8192, 4096]) {
            rusqlite::Connection::open(path).unwrap().execute_batch(&format!(
                "PRAGMA page_size={page}; CREATE TABLE t(n INTEGER PRIMARY KEY); INSERT INTO t VALUES (1);"
            )).unwrap();
        }
        let source = r#"
import "std:db" as db;
import "std:db::run" as database;
update: db::Statement = db::Statement {sql: "UPDATE_SQL", parameters: array_copy([db::Value::Integer {value: 2}])};
next: db::Statement = db::Statement {sql: "SECOND_SQL", parameters: array_copy([db::Value::Integer {value: 3}])};
outcome: db::Outcome = database::run(db::Request {statements: array_copy([update, next]), finish: db::Finish::FINISH {}});
for (statement: infer in outcome.results) {
    for (row: infer in statement.rows) {
        match row.cells[0] {
            db::Value::Integer { value: n } => { print(n); },
            db::Value::Null {} => { print("unexpected null"); },
            db::Value::Real { value: n } => { print(n); },
            db::Value::Text { value: s } => { print(s); },
            db::Value::Blob { value: b } => { print(b); }
        }
    }
}
if outcome.failure.present { print(outcome.failure.reason); }
print("done");
"#.replace("UPDATE_SQL", UPDATE).replace("SECOND_SQL", second)
            .replace("FINISH", if finish == Finish::Commit { "Commit" } else { "Rollback" });
        let hir = modules::from_source(&source).unwrap().to_ir().unwrap();
        let (output, report) = ir_executor::run_with_database(
            &hir,
            &mut Database::open_existing(&paths[0], ALL, LIMITS).unwrap(),
            128.try_into().unwrap(),
        );
        let output = output.unwrap();
        assert_eq!(
            output,
            if second == FAIL {
                "3\nconstraint\ndone\n"
            } else {
                "3\n3\ndone\n"
            }
        );
        let report = report.unwrap();
        let mir = cerune_lang::mir::lower(&hir).unwrap();
        let ssa = cerune_lang::mir::ssa::construct(&mir).unwrap();
        let limit = 128.try_into().unwrap();
        let (m, mr) = cerune_lang::mir_executor::run_with_database(
            &mir,
            &mut Database::open_existing(&paths[2], ALL, LIMITS).unwrap(),
            limit,
        );
        let (s, sr) = cerune_lang::ssa_executor::run_with_database(
            &ssa,
            &mut Database::open_existing(&paths[3], ALL, LIMITS).unwrap(),
            limit,
        );
        let (v, vr) = cerune_lang::vm::run_with_database(
            &cerune_lang::bytecode::lower(&hir).unwrap(),
            &mut Database::open_existing(&paths[4], ALL, LIMITS).unwrap(),
            limit,
        );
        assert_eq!(v.unwrap(), output);
        assert_eq!(vr.as_ref(), Some(&report));
        assert_eq!(m.unwrap(), output);
        assert_eq!(s.unwrap(), output);
        assert_eq!(mr.as_ref(), Some(&report));
        assert_eq!(sr.as_ref(), Some(&report));
        let direct = Database::open_existing(&paths[1], ALL, LIMITS)
            .unwrap()
            .execute(
                &[
                    stmt(UPDATE, &[Value::Integer(2)], 0),
                    stmt(second, &[Value::Integer(3)], 1),
                ],
                finish,
            );
        assert_eq!(report.transaction, direct.report.transaction);
        assert_eq!(report.failure, direct.report.failure);
        assert_eq!(report.rollback_failure, direct.report.rollback_failure);
        assert_eq!(direct.results.len(), if second == FAIL { 1 } else { 2 });
        for rows in direct.results {
            assert_eq!(rows, [vec![Value::Integer(3)]]);
        }
        for (a, b) in report.statements.iter().zip(&direct.report.statements) {
            assert_eq!(
                (&a.sql_sha256, a.rows, a.cells, a.changed_rows, a.completed),
                (&b.sql_sha256, b.rows, b.cells, b.changed_rows, b.completed)
            );
        }
        for path in &paths {
            let db = rusqlite::Connection::open(path).unwrap();
            assert_eq!(
                db.query_row("SELECT n FROM t", [], |row| row.get::<_, i64>(0))
                    .unwrap(),
                stored
            );
            assert_eq!(
                db.query_row("SELECT count(*) FROM t", [], |row| row.get::<_, i64>(0))
                    .unwrap(),
                1
            );
        }
    }
}

#[path = "sqlite/project.rs"]
mod project;

#[path = "sqlite/tcp_blob.rs"]
mod tcp_blob;

#[path = "sqlite/trace.rs"]
mod trace;
