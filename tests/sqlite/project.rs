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

#[test]
fn project_sqlite_fixtures_are_isolated_and_declared_before_execution() {
    let dir = database_directory();
    let root = dir.path();
    write_packet_entry(root);
    fs::write(root.join("Cerune.toml"), MANIFEST).unwrap();
    let policy = POLICY.replace("ddl = false", "ddl = true");
    fs::write(root.join("Cerune.permissions.toml"), policy).unwrap();
    let fixture = include_str!("../../examples/sqlite/Cerune.test.toml")
        .replacen("ddl = false", "ddl = true", 1)
        .replace("stdout = \"0\\n\"", "stdout = \"false\\n\"");
    let tests = root.join("cases.toml");
    fs::write(&tests, &fixture).unwrap();
    let plan_args = [
        "project",
        "test",
        "plan",
        "--manifest",
        "Cerune.toml",
        "--tests",
        "cases.toml",
        "--json",
    ];
    let plan: Value = serde_json::from_slice(&success(cli(root, &plan_args))).unwrap();
    let catalog = &plan["tests"]["empty-catalog"];
    assert_eq!(catalog["sqlite"]["initial"], "empty");
    assert!(
        catalog["permissions_sha256"]
            .as_str()
            .is_some_and(|s| s.len() == 64)
    );
    fs::write(
        root.join("app/table_count.ceru"),
        SOURCE
            .replace(
                "SELECT name FROM sqlite_schema WHERE type = ?1 ORDER BY name",
                "CREATE TABLE seen(n INTEGER)",
            )
            .replace(
                "array_copy([db::Value::Text { value: \"table\" }])",
                "array_repeat::<db::Value>(db::Value::Null {}, 0)",
            )
            .replace(
                "print(array_len(outcome.results[0].rows));",
                "print(outcome.failure.present);",
            ),
    )
    .unwrap();
    let run_args = [
        "project",
        "test",
        "--manifest",
        "Cerune.toml",
        "--tests",
        "cases.toml",
        "--allow-read",
        ".",
        "--case",
        "empty-catalog",
        "--json",
    ];
    for _ in 0..2 {
        let result: Value = serde_json::from_slice(&success(cli(root, &run_args))).unwrap();
        let case = &result["tests"]["empty-catalog"];
        assert_eq!(case["passed"], true);
        assert_eq!(case["runs"].as_array().unwrap().len(), 4);
        assert_eq!(case["permissions_sha256"], catalog["permissions_sha256"]);
    }
    fs::write(
        &tests,
        fixture.replace(
            "initial = \"empty\"",
            "path = \"existing.sqlite\"\ninitial = \"empty\"",
        ),
    )
    .unwrap();
    rejected(cli(root, &plan_args), "invalid test manifest");
    assert!(!root.join("existing.sqlite").exists());
    fs::write(&tests, fixture).unwrap();
    fs::write(root.join("Cerune.permissions.toml"), POLICY).unwrap();
    rejected(
        cli(root, &plan_args),
        "exceeds the application's database permissions",
    );
}

#[test]
fn nested_stop_preserves_the_committed_packet_peer_reply_and_prior_stdout() {
    let dir = database_directory();
    let root = dir.path();
    write_packet_entry(root);
    fs::write(root.join("app/table_count.ceru"), SOURCE).unwrap();
    fs::write(root.join("Cerune.toml"), MANIFEST).unwrap();
    fs::write(root.join("Cerune.permissions.toml"), POLICY).unwrap();
    let divide = "pub fn divide(n: i64) -> i64 {\n    q: = 8 / n;\n    return q;\n}\n";
    fs::write(root.join("app/divide.ceru"), divide).unwrap();
    let program = root.join("app/tcp_blob.ceru");
    let entry = fs::read_to_string(&program).unwrap().replace(
        "print(reply.transferred);",
        "print(reply.transferred); print(checked::divide(0));",
    );
    let entry = format!("import \"divide.ceru\" as checked;\n{entry}");
    let cases = include_str!("../../examples/sqlite/Cerune.test.toml");
    let (fixtures, _) = cases.split_once("[tests.store-packet.expect]").unwrap();
    fs::write(
        root.join("cases.toml"),
        format!(
            r#"{fixtures}[tests.store-packet.expect]
termination = "runtime-stop"
stdout = "4\n"
stop = {{family="runtime-v1",code="division-by-zero",source="app/divide.ceru",line=2,column=10}}
"#
        ),
    )
    .unwrap();
    let run = || {
        cli(
            root,
            &[
                "project",
                "test",
                "--manifest",
                "Cerune.toml",
                "--tests",
                "cases.toml",
                "--allow-read",
                ".",
                "--case",
                "store-packet",
                "--json",
            ],
        )
    };
    for (finish, expected_status) in [("Commit", "PASS"), ("Rollback", "FAIL")] {
        fs::write(
            &program,
            entry.replace("Finish::Commit", &format!("Finish::{finish}")),
        )
        .unwrap();
        let output = run();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), finish == "Commit", "{report}");
        let case = &report["tests"]["store-packet"];
        let runs = case["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 4);
        for run in runs {
            let result = &run["result"];
            assert_eq!(result["status"], expected_status, "{run}");
            assert_eq!(result["stop"], case["expected_stop"]);
            let origin = &result["stop_origin"];
            assert_eq!(origin, &runs[0]["result"]["stop_origin"]);
            let start = divide.find("8 / n").unwrap();
            assert_eq!(origin["byte_start"], start);
            assert_eq!(origin["byte_end"], start + "8 / n".len());
            assert_eq!(result["stdout_bytes"], 2);
            assert!(result["first_difference"].is_null());
            if finish == "Rollback" {
                assert!(
                    result["diagnostic"]
                        .as_str()
                        .unwrap()
                        .contains("SQLite table packets is missing row 2")
                );
            } else {
                assert!(result["sqlite_rows_sha256"].is_string());
            }
        }
    }

    // Keep the imported divide.ceru byte-for-byte identical to the unhandled case.
    let entry = entry
        .replace(
            r#"import "divide.ceru" as checked;"#,
            "import \"divide.ceru\" as checked;\nimport \"std:runtime\" as rt;",
        )
        .replace(
            "print(checked::divide(0));",
            r#"
        match rt::attempt::<i64>(checked::divide(0)) {
            rt::result::Result::<i64,rt::Stop>::Ok {value:n} => { print(n); },
            rt::result::Result::<i64,rt::Stop>::Err {error:e} => {
                print(e.code); print(e.byte_start); print(e.byte_end);
            },
        }"#,
        );
    fs::write(&program, entry).unwrap();
    let start = divide.find("8 / n").unwrap();
    let end = start + "8 / n".len();
    fs::write(
        root.join("cases.toml"),
        cases.replace(
            r#"stdout = "4\nOk{}\n""#,
            &format!(r#"stdout = "4\ndivision-by-zero\n{start}\n{end}\nOk{{}}\n""#),
        ),
    )
    .unwrap();
    let report: Value = serde_json::from_slice(&success(run())).unwrap();
    for run in report["tests"]["store-packet"]["runs"].as_array().unwrap() {
        assert_eq!(run["result"]["status"], "PASS", "{run}");
        assert_eq!(run["result"]["termination"], "normal");
        assert!(run["result"]["sqlite_rows_sha256"].is_string());
    }
}

#[test]
fn project_checks_committed_rows_even_when_the_reply_and_stdout_match() {
    let dir = database_directory();
    let root = dir.path();
    write_packet_entry(root);
    fs::write(root.join("app/table_count.ceru"), SOURCE).unwrap();
    fs::write(root.join("Cerune.toml"), MANIFEST).unwrap();
    fs::write(root.join("Cerune.permissions.toml"), POLICY).unwrap();
    let original = include_str!("../../examples/sqlite/Cerune.test.toml");
    let mut fixture = original.to_owned();
    fixture.push_str(
        r#"
[[tests.store-packet.sqlite.tables]]
name = "cells"
columns = [{name="column", type="any"}]
rows = [["null"], [{integer=7}], [{real=7.25}], [{text="水\u0000"}], [{blob=[0,255]}]]
expect_rows = [["null"], [{integer=7}], [{real=7.25}], [{text="水\u0000"}], [{blob=[0,255]}]]
"#,
    );
    let tests = root.join("cases.toml");
    fs::write(&tests, &fixture).unwrap();
    #[cfg(unix)]
    let temp_parent = database_directory();
    #[cfg(unix)]
    let temp_alias = temp_parent.path().join("temp-alias");
    #[cfg(unix)]
    std::os::unix::fs::symlink(temp_parent.path(), &temp_alias).unwrap();
    let run = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cerune"));
        #[cfg(unix)]
        command.env("TMPDIR", &temp_alias);
        command
            .current_dir(root)
            .args([
                "project",
                "test",
                "--manifest",
                "Cerune.toml",
                "--tests",
                "cases.toml",
                "--allow-read",
                ".",
                "--case",
                "store-packet",
                "--json",
            ])
            .output()
            .unwrap()
    };
    let record: Value = serde_json::from_slice(&success(run())).unwrap();
    let runs = record["tests"]["store-packet"]["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 4);
    let hash = runs[0]["result"]["sqlite_rows_sha256"].as_str().unwrap();
    assert_eq!(hash.len(), 64);
    assert!(
        runs.iter()
            .all(|r| r["result"]["sqlite_rows_sha256"] == hash)
    );

    let program = root.join("app/tcp_blob.ceru");
    let source = fs::read_to_string(&program).unwrap();
    fs::write(
        &program,
        source.replace("Finish::Commit", "Finish::Rollback"),
    )
    .unwrap();
    let failed = run();
    assert!(!failed.status.success(), "{failed:?}");
    let record: Value = serde_json::from_slice(&failed.stdout).unwrap();
    for r in record["tests"]["store-packet"]["runs"].as_array().unwrap() {
        let result = &r["result"];
        assert_eq!(result["status"], "FAIL");
        assert_eq!(result["termination"], "normal");
        assert!(result["first_difference"].is_null());
        assert!(result["sqlite_rows_sha256"].is_null());
        assert_eq!(
            result["diagnostic"],
            "SQLite table packets is missing row 2"
        );
    }
    let rollback = fixture.replace(
        "expect_rows = [[{ blob = [1, 2] }], [{ blob = [0, 255, 13, 10] }]]",
        "expect_rows = [[{ blob = [1, 2] }]]",
    );
    assert_ne!(fixture, rollback);
    fs::write(&tests, rollback).unwrap();
    success(run());

    let plan = || {
        cli(
            root,
            &[
                "project",
                "test",
                "plan",
                "--manifest",
                "Cerune.toml",
                "--tests",
                "cases.toml",
                "--json",
            ],
        )
    };
    for (old, new, reason) in [
        ("name = \"packets\"", "name = \"sqlite_test\"", "table name"),
        ("name = \"payload\"", "name = \"RoWiD\"", "column name"),
        ("type = \"blob\"", "type = \"integer\"", "cell type"),
        (
            "initial = \"tables\"",
            "initial = \"empty\"",
            "initial=empty",
        ),
    ] {
        fs::write(&tests, fixture.replace(old, new)).unwrap();
        rejected(plan(), reason);
    }
}

#[test]
#[ignore = "requires Clang and the target SQLite runtime"]
fn native_catalog_candidate_replays_its_database_fixture_after_extraction() {
    let dir = database_directory();
    let root = dir.path();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sqlite");
    let target = std::env::var("CERUNE_TEST_TCP_TARGET").unwrap();
    let archive = fs::canonicalize(std::env::var_os("CERUNE_TEST_TCP_RUNTIME").unwrap()).unwrap();
    let linker = &std::env::var("CERUNE_TEST_TCP_CLANG").unwrap();
    let build = root.join("build");
    let receipt = root.join("verified.json");
    let package = root.join("catalog.tar.gz");
    success(cli(
        &example,
        &[
            "project",
            "build",
            "native",
            "table-count",
            "--manifest",
            "Cerune.toml",
            "--allow-read",
            ".",
            "--target",
            &target,
            "--linker",
            linker,
            "--db-runtime",
            archive.to_str().unwrap(),
            "-o",
            build.to_str().unwrap(),
        ],
    ));
    success(cli(
        &example,
        &[
            "project",
            "release",
            "verify",
            "--manifest",
            "Cerune.toml",
            "--tests",
            "Cerune.test.toml",
            "--release",
            "Cerune.release-catalog.toml",
            "--target",
            &target,
            "--allow-read",
            ".",
            "--build",
            build.to_str().unwrap(),
            "--receipt",
            receipt.to_str().unwrap(),
        ],
    ));
    let mut verified: Value = serde_json::from_slice(&fs::read(&receipt).unwrap()).unwrap();
    assert_eq!(verified["schema"], "cerune-project-release-verification-v2");
    assert_eq!(verified["candidate"]["observed"]["stdout"], "0\n");
    let args = [
        "project",
        "release",
        "package",
        "--receipt",
        receipt.to_str().unwrap(),
        "--build",
        build.to_str().unwrap(),
        "--archive",
        package.to_str().unwrap(),
        "--json",
    ];
    let packaged: Value = serde_json::from_slice(&success(cli(&example, &args))).unwrap();
    assert_eq!(
        packaged["extracted"]["sqlite"],
        verified["candidate"]["sqlite"]
    );
    assert_eq!(
        packaged["extracted"]["observed"],
        verified["candidate"]["observed"]
    );
    assert_eq!(
        packaged["extracted"]["executable_sha256"],
        verified["candidate"]["sha256"]
    );
    verified["required_runs"][0]["sqlite"]["permissions"]["ddl"] = true.into();
    fs::write(&receipt, serde_json::to_vec(&verified).unwrap()).unwrap();
    let mut tampered = args;
    let second = root.join("changed.tar.gz");
    tampered[8] = second.to_str().unwrap();
    rejected(cli(&example, &tampered), "lacks matching results");
    assert!(!second.exists());
}
