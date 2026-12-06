use super::{ALL, database_directory};
use cerune_lang::runtime::db::Permissions;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const READ: Permissions = Permissions {
    read: true,
    write: false,
    ddl: false,
};
const WRITE: Permissions = Permissions {
    read: false,
    write: true,
    ddl: false,
};
const DDL: Permissions = Permissions {
    read: false,
    write: false,
    ddl: true,
};
const MANIFEST: &str = include_str!("../../examples/sqlite/Cerune.toml");
const POLICY: &str = include_str!("../../examples/sqlite/Cerune.permissions.toml");
const SOURCE: &str = include_str!("../../examples/sqlite/app/table_count.ceru");

fn write_packet_entry(root: &Path) {
    fs::create_dir(root.join("app")).unwrap();
    fs::write(
        root.join("app/tcp_blob.ceru"),
        include_str!("../../examples/sqlite/app/tcp_blob.ceru"),
    )
    .unwrap();
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cerune"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}
fn success(output: Output) -> Vec<u8> {
    assert!(output.status.success(), "{output:?}");
    output.stdout
}
fn rejected(output: Output, message: &str) {
    assert!(
        !output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(message),
        "{output:?}"
    );
}
fn plan(dir: &Path) -> Value {
    serde_json::from_slice(&success(cli(
        dir,
        &[
            "project",
            "plan",
            "table-count",
            "--manifest",
            "Cerune.toml",
            "--json",
        ],
    )))
    .unwrap()
}
fn run(dir: &Path, route: &str, approval: &[&str]) -> Output {
    let mut args = vec![
        "project",
        "run",
        "table-count",
        "--manifest",
        "Cerune.toml",
        "--allow-read",
        ".",
        "--route",
        route,
    ];
    args.extend_from_slice(approval);
    args.extend(["--db-config", "db.json"]);
    cli(dir, &args)
}
fn config(dir: &Path, db: &Path, rights: Permissions) {
    let settings = json!({"schema":"cerune-sqlite-config-v1","path":db,
        "permissions":rights,
        "limits":{"statements":4,"sql_bytes":1024,"parameters":8,"parameter_bytes":1024,
        "rows":16,"cells":16,"result_bytes":1024,"work_units":100}});
    fs::write(dir.join("db.json"), settings.to_string()).unwrap();
}
#[test]
fn named_application_approval_precedes_loading_source_or_opening_config() {
    let temp = database_directory();
    let root = temp.path();
    fs::write(root.join("Cerune.toml"), MANIFEST).unwrap();
    fs::write(root.join("Cerune.permissions.toml"), POLICY).unwrap();
    let reviewed = plan(root);
    let digest = reviewed["run_permissions"]["sha256"].as_str().unwrap();
    assert_eq!(
        reviewed["run_permissions"]["database"],
        json!({"read":true,"write":false,"ddl":false})
    );
    let plain = success(cli(
        root,
        &[
            "project",
            "plan",
            "table-count",
            "--manifest",
            "Cerune.toml",
        ],
    ));
    assert!(
        String::from_utf8(plain)
            .unwrap()
            .contains("database\tread=true write=false ddl=false")
    );
    rejected(run(root, "hir", &[]), "--permissions-sha256");
    rejected(
        run(root, "vm", &["--saved-grant", "files"]),
        "saved file grants cannot connect a database",
    );
    fs::write(
        root.join("Cerune.permissions.toml"),
        format!("{POLICY}\n# changed"),
    )
    .unwrap();
    rejected(
        run(root, "mir", &["--permissions-sha256", digest]),
        "differ from the approved",
    );
    fs::write(
        root.join("Cerune.permissions.toml"),
        "schema=1\n[run.table-count]\n",
    )
    .unwrap();
    rejected(run(root, "ssa", &[]), "requests no database");
    fs::write(
        root.join("Cerune.permissions.toml"),
        POLICY.replace("ddl = false", "attach = true"),
    )
    .unwrap();
    assert!(
        !cli(
            root,
            &[
                "project",
                "plan",
                "table-count",
                "--manifest",
                "Cerune.toml"
            ]
        )
        .status
        .success()
    );
    fs::write(
        root.join("Cerune.toml"),
        MANIFEST.replace("run-permissions = true", ""),
    )
    .unwrap();
    rejected(run(root, "hir", &[]), "requests no database");
}
#[test]
fn registered_table_count_runs_with_read_permission_on_all_four_routes() {
    let temp = database_directory();
    let root = temp.path();
    write_packet_entry(root);
    fs::write(root.join("Cerune.toml"), MANIFEST).unwrap();
    fs::write(root.join("Cerune.permissions.toml"), POLICY).unwrap();
    fs::write(root.join("app/table_count.ceru"), SOURCE).unwrap();
    let reviewed = plan(root);
    let pin = reviewed["run_permissions"]["sha256"].as_str().unwrap();
    for route in ["hir", "mir", "ssa", "vm"] {
        let db = root.join(format!("{route}.sqlite"));
        Connection::open(&db)
            .unwrap()
            .execute_batch("CREATE TABLE one(n); CREATE TABLE two(n)")
            .unwrap();
        config(root, &db, READ);
        assert_eq!(
            success(run(root, route, &["--permissions-sha256", pin])),
            b"2\n"
        );
    }
}

#[test]
fn imported_queries_use_only_operations_allowed_by_both_application_and_caller() {
    let temp = database_directory();
    let root = temp.path();
    write_packet_entry(root);
    fs::create_dir_all(root.join("lib/src")).unwrap();
    fs::write(
        root.join("Cerune.toml"),
        format!("{MANIFEST}\n[dependencies.lib]\npath='lib'\n"),
    )
    .unwrap();
    fs::write(root.join("lib/Cerune.toml"),"schema=1\n[project]\nname='queries'\n[sources]\nroots=['src']\n[targets.queries]\nkind='library'\nentry='src/queries.ceru'").unwrap();
    fs::write(root.join("lib/src/queries.ceru"),r#"
import "std:db" as db;
import "std:db::run" as database;
pub fn execute(sql: string) -> void {
    statement: db::Statement = db::Statement {sql: sql, parameters: array_repeat::<db::Value>(db::Value::Null {}, 0)};
    request: db::Request = db::Request {statements: array_copy([statement]), finish: db::Finish::Commit {}};
    outcome: db::Outcome = database::run(request);
    if outcome.failure.present { print(outcome.failure.denied); } else { print("ok"); }
}
"#).unwrap();
    fs::write(
        root.join("app/table_count.ceru"),
        r#"
import "pkg:lib::queries" as queries;
fn main() -> void {
    queries::execute("INSERT INTO t VALUES (42)");
    queries::execute("CREATE TABLE added(n)");
    queries::execute("SELECT n FROM t");
}
"#,
    )
    .unwrap();
    for route in ["hir", "mir", "ssa", "vm"] {
        for (i, (app, host)) in [
            (READ, ALL),
            (ALL, READ),
            (WRITE, ALL),
            (ALL, WRITE),
            (DDL, ALL),
            (ALL, DDL),
            (ALL, ALL),
        ]
        .into_iter()
        .enumerate()
        {
            let policy = POLICY
                .replace("read = true", &format!("read = {}", app.read))
                .replace("write = false", &format!("write = {}", app.write))
                .replace("ddl = false", &format!("ddl = {}", app.ddl));
            fs::write(root.join("Cerune.permissions.toml"), policy).unwrap();
            let reviewed = plan(root);
            let digest = reviewed["run_permissions"]["sha256"].as_str().unwrap();
            let db = root.join(format!("{route}-{i}.sqlite"));
            Connection::open(&db)
                .unwrap()
                .execute_batch("CREATE TABLE t(n)")
                .unwrap();
            config(root, &db, host);
            let wrote = app.write && host.write;
            let created = app.ddl && host.ddl;
            let expected = format!(
                "{}\n{}\n{}\n",
                if wrote { "ok" } else { "write" },
                if created { "ok" } else { "ddl" },
                if app.read && host.read { "ok" } else { "read" }
            );
            assert_eq!(
                success(run(root, route, &["--permissions-sha256", digest])),
                expected.as_bytes()
            );
            let reopened = Connection::open(&db).unwrap();
            for (sql, changed) in [
                ("SELECT count(*) FROM t", wrote),
                (
                    "SELECT count(*) FROM sqlite_schema WHERE name='added'",
                    created,
                ),
            ] {
                assert_eq!(
                    reopened.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap(),
                    i64::from(changed)
                );
            }
        }
    }
}
