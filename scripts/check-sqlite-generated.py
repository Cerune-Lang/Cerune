"""Compare generated C, LLVM, QBE, WAT and Native programs with the IR executor on separate SQLite files."""
from contextlib import closing
import argparse
import hashlib
import shutil
import json
import sqlite3
import subprocess
import tempfile
from pathlib import Path

EXAMPLE = Path(__file__).resolve().parents[1] / "examples/sqlite/query.ceru"
TRANSACTION = """
import "std:db" as db;
import "std:db::run" as database;
a: db::Statement = db::Statement {sql: "UPDATE t SET n=n+?1 RETURNING 'hello'", parameters: array_copy([db::Value::Integer {value: 2}])};
b: db::Statement = db::Statement {sql: "SECOND_SQL", parameters: array_copy([db::Value::Integer {value: 3}])};
request: db::Request = db::Request {statements: array_copy([a,b]), finish: db::Finish::FINISH {}};
print("before");
outcome: db::Outcome = database::run(request);
print(array_len(outcome.results));
if outcome.failure.present { print(outcome.failure.phase); print(outcome.failure.reason); }
print("after");
"""


def run(command, cwd=None):
    return subprocess.run(command, cwd=cwd, capture_output=True, timeout=90)


def checked(command):
    result = run(command)
    if result.returncode:
        # Microsoft LINK writes unresolved symbol names to stdout; Clang writes its summary to stderr.
        raise RuntimeError(f"{command} exited with {result.returncode}\n"
                           f"stdout:\n{result.stdout.decode(errors='replace')}\n"
                           f"stderr:\n{result.stderr.decode(errors='replace')}")


def database(directory, label, page_size, write):
    path = directory / f"{label}.db"
    with closing(sqlite3.connect(path)) as connection:
        connection.execute(f"PRAGMA page_size={page_size}")
        connection.execute("CREATE TABLE t(n INTEGER PRIMARY KEY)")
        connection.execute("INSERT INTO t VALUES (1)")
        connection.commit()
    config = directory / f"{label}.json"
    config.write_text(json.dumps({
        "schema": "cerune-sqlite-config-v1", "path": str(path),
        "permissions": {"read": True, "write": write, "ddl": False},
        "limits": {"statements": 8, "sql_bytes": 4096, "parameters": 32, "parameter_bytes": 4096,
                   "rows": 32, "cells": 160, "result_bytes": 8192, "work_units": 1000},
    }), encoding="utf-8")
    return path, config


def link(args, source, exe, *companions):
    windows = args.target == "x86_64-pc-windows-msvc"
    libs = (["-D_CRT_SECURE_NO_WARNINGS", "-fms-runtime-lib=dll", "-Wl,/nodefaultlib:libcmt", "-lmsvcrt", "-lkernel32", "-lntdll", "-luserenv", "-lws2_32", "-ldbghelp", "-ladvapi32", "-lbcrypt"]
            if windows else ["-lgcc_s", "-lutil", "-lrt", "-lpthread", "-lm", "-ldl", "-lc"])
    if windows and source.suffix in (".ll", ".s", ".o"):
        libs.append("-llegacy_stdio_definitions")
    checked([args.cc, "--target=" + args.target, "-std=c11", "-I", EXAMPLE.parents[2] / "src/runtime/db/abi", source, *companions, args.archive, *libs, "-o", exe])


def assemble_qbe(args, source, asm):
    arch = "amd64_win" if args.target.endswith("msvc") else "amd64_sysv"
    checked([args.qbe, "-t", arch, "-o", asm, source])
    return asm


def check_report(args, root, *companions):
    db, config = database(root, "report", 4096, True)
    exe = root / ("report.exe" if args.target.endswith("msvc") else "report")
    fixtures = EXAMPLE.parents[2] / "tests/fixtures/sqlite"
    source = fixtures / "report.c"
    if args.route == "qbe":
        source = assemble_qbe(args, fixtures / "report.ssa", root / "report.s")
    link(args, source, exe, fixtures / "report_driver.c", *companions)
    result = subprocess.run([exe], input=config.read_bytes(), capture_output=True, timeout=90, check=True)
    first, second = map(json.loads, result.stdout.splitlines())
    assert first == second and first["transaction"] == "rolled-back"
    assert first["failure"]["phase"] == "materialize"
    assert first["failure"]["code"] == "allocation-failed"
    statement, = first["statements"]
    assert (statement["node_id"], statement["source_id"], statement["start"], statement["end"]) == (17, 2, 40, 60)
    assert statement["parameters"] == statement["rows"] == statement["cells"] == 1
    assert len(statement["sql_sha256"]) == 64
    assert set(statement) == {"sql_sha256", "completed", "changed_rows", "node_id", "source_id", "start", "end",
                              "parameters", "rows", "cells", "result_bytes"}
    with closing(sqlite3.connect(db)) as conn:
        assert conn.execute("SELECT n FROM t").fetchall() == [(3,)]


def compare(args, directory, source, expected, stored, *, write=True, heap=None, trace=False, heap_flag="--string-heap-limit", files=False, argv=(), stop_at=None):
    directory.mkdir()
    windows = args.target == "x86_64-pc-windows-msvc"
    entry = directory / "main.ceru"
    entry.write_text(source, encoding="utf-8")
    source_file = directory / {"c": "program.c", "llvm": "program.ll", "qbe": "program.ssa", "wat": "program.wat",
                               "native-asm": "program.s", "native-obj": "program.o"}[args.route]
    exe = directory / ("program.exe" if windows else "program")
    options = [] if heap is None else [heap_flag, str(heap)]
    target = [] if args.route == "wat" else ["--target", args.target]
    emit = {"native-asm": "emit-asm", "native-obj": "emit-obj"}.get(args.route, "emit-" + args.route)
    checked([args.cerune, emit, entry, *target, *(["--ssa"] if args.ssa else []), *(["--with-trace"] if trace else []), *options, "-o", source_file])
    companions = []
    if args.route == "qbe":
        source_file = assemble_qbe(args, source_file, source_file.with_suffix(".s"))
    if args.route in ("llvm", "qbe", "native-asm", "native-obj") and trace:
        runtime = directory / "trace.c"
        checked([args.cerune, "emit-trace-runtime", "-o", runtime])
        companions.append(runtime)
    if args.route == "wat":
        launch = [args.wat_host, source_file]
    else:
        link(args, source_file, exe, *companions)
        launch = [exe, "--cerune-runtime-v1"]
    ir_db, ir_config = database(directory, "ir", 4096, write)
    artifact_db, artifact_config = database(directory, args.route, 8192, write)
    root_options = ["--file-root", directory] if files else []
    if files:
        (directory / "word").write_bytes(b"mixed")
    reference_trace = directory / "ir.trace"
    reference = run([args.cerune, "run", entry, *options, "--diagnostic-format", "runtime-v1", "--db-config", ir_config,
                     *(["--trace", reference_trace] if trace else []), *root_options, "--", *argv])
    trace_path = directory / "run.trace"
    artifact = run([*launch, *root_options, "--db-config", artifact_config, *(["--trace", trace_path] if trace else []), "--", *argv], cwd=directory)
    if trace:
        assert trace_path.is_file() and trace_path.stat().st_size > 0, artifact
        assert trace_path.read_bytes() == reference_trace.read_bytes(), (trace_path.read_bytes(), reference_trace.read_bytes())
    assert reference.stdout == artifact.stdout == expected, (reference, artifact)
    if stop_at is None:
        assert reference.returncode == artifact.returncode == 0, (reference, artifact)
    else:
        assert reference.returncode and artifact.returncode, (reference, artifact)
        # The C trap prepends the compiler name. Compare the complete runtime record.
        stop = reference.stderr[reference.stderr.index(b"runtime-v1"):].strip()
        call = stop_at.encode("utf-8")
        start = entry.read_bytes().index(call)
        assert b"allocation-limit-exceeded" in stop and f"bytes={start}..{start + len(call)}".encode() in stop, stop
        assert stop in artifact.stderr.split(b"cerune: ")[-1].strip().splitlines(), (reference, artifact)
    for path in (ir_db, artifact_db):
        with closing(sqlite3.connect(path)) as connection:
            assert connection.execute("SELECT n FROM t ORDER BY n").fetchall() == [(stored,)]
    return launch, artifact_config


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cerune", type=Path)
    parser.add_argument("--qbe", help="path to the QBE 1.3 executable")
    parser.add_argument("--route", choices=["c", "llvm", "qbe", "wat", "native-abi", "native-asm", "native-obj", "native-build"])
    parser.add_argument("--native-abi", type=Path, help="sqlite_native_abi probe generator")
    parser.add_argument("--wat-host", type=Path)
    parser.add_argument("--cc")
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--target", choices=["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"], required=True)
    parser.add_argument("--ssa", action="store_true")
    args = parser.parse_args()
    if args.ssa and args.route not in ("native-asm", "native-obj"):
        parser.error("--ssa requires a Native source route")
    if args.route != "native-abi" and not args.cerune:
        parser.error("Cerune source tests require --cerune")
    if args.cerune:
        args.cerune = args.cerune.resolve()
    if args.route == "native-abi" and not args.native_abi:
        parser.error("--route native-abi requires --native-abi")
    if args.route != "wat" and not (args.cc and args.archive):
        parser.error("linked programs require --cc and --archive")
    if args.archive:
        args.archive = args.archive.resolve()
    if args.route == "wat" and not args.wat_host:
        parser.error("--route wat requires --wat-host")
    if args.wat_host:
        args.wat_host = args.wat_host.resolve()
    if args.route == "qbe" and not args.qbe:
        parser.error("--route qbe requires --qbe")
    routes = [args.route] if args.route else ["c", "llvm"]
    if args.qbe and not args.route:
        routes.append("qbe")
    for route in routes:
        args.route = route
        check_route(args)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def check_distribution(args, root):
    arch = args.archive
    archive_hash = sha256(arch)
    clang = Path(shutil.which(args.cc)).resolve()
    windows = args.target.endswith("msvc")
    statement = TRANSACTION.replace("SECOND_SQL", "SELECT n FROM t WHERE n=?1").replace("FINISH", "Commit")
    for mixed in (False, True):
        directory = root / ("mixed" if mixed else "database")
        directory.mkdir()
        entry = directory / "app" / "main.ceru" if mixed else directory / "main.ceru"
        entry.parent.mkdir(exist_ok=True)
        source = statement
        if mixed:
            imports, process = (EXAMPLE.parents[1] / "process_execution/unconfigured.ceru").read_text(encoding="utf-8").split("\n\n", 1)
            db_imports, body = source.lstrip().split("a: db::Statement", 1)
            source = imports + "\n" + db_imports + "\nfn child() -> void {\n" + process + "\n}\nfn main() -> void {\na: db::Statement" + body + "\nchild();\n}\n"
        entry.write_text(source, encoding="utf-8")
        built, package = directory / "built", directory / "package"
        build = [args.cerune, "build", "native", entry, "--target", args.target, "--linker", clang, "-o", built]
        if mixed:
            manifest_path = directory / "Cerune.toml"
            manifest_path.write_text('schema = 1\n[project]\nname = "db-app"\n[sources]\nroots = ["app"]\n'
                                     '[targets.query]\nkind = "application"\nentry = "app/main.ceru"\n', encoding="utf-8")
            project = [args.cerune, "project", "build", "native", "query", "--manifest", manifest_path]
            options = ["--target", args.target, "--linker", clang, "-o", built, "--ssa", "--process-runtime", arch]
            absent = directory / "archive-not-present"
            preview = run([*project, "--plan", *options, "--db-runtime", absent])
            assert preview.returncode == 0 and json.loads(preview.stdout)["db_runtime"] == str(absent) and not built.exists(), preview
            build = [*project, "--allow-read", directory, *options]
        missing = run(build)
        assert missing.returncode and b"--db-runtime" in missing.stderr and not built.exists(), missing
        if not mixed:
            plain = directory / "plain.ceru"
            plain.write_text('print("plain");', encoding="utf-8")
            for command in ([*build, "--db-runtime", arch, "--db-runtime", arch],
                            [*build[:3], plain, *build[4:], "--db-runtime", arch]):
                rejected = run(command)
                assert rejected.returncode and b"--db-runtime" in rejected.stderr and not built.exists(), rejected
        checked([*build, "--db-runtime", arch])
        release = [args.cerune, "release", "native", built, "-o", package]
        checked(release)
        relocated = directory / "installed"
        package.rename(relocated)
        def read(path):
            return json.loads(path.read_text(encoding="utf-8"))
        manifest = read(built / "manifest.json")
        plan = read(built / "link-plan.json")
        record = manifest["db_runtime"]
        if windows:
            for flag in ("-Wl,/nodefaultlib:libcmt", "-lmsvcrt"):
                assert flag in record["system_link_args"] and plan["args"].count(flag) == 1
        name = record["archive"]["path"]
        assert manifest["schema"] == "cerune-native-build-v3" and manifest["ssa"] == mixed
        assert record["archive"]["sha256"] == archive_hash and record["target"] == args.target
        assert record["configuration"]["embedded"] is False and plan["inputs"] == ["program.o", name]
        assert plan["args"].count(name) == 1 and (not mixed or manifest["process_runtime"]["archive"]["path"] == name)
        for saved in (plan, read(built / "runtime.json"), read(relocated / "runtime-requirements.json"), read(relocated / "release.json")):
            assert saved["db_runtime"] == record
        assert sha256(relocated / "build" / name) == archive_hash
        exe = relocated / "build" / ("program.exe" if windows else "program")
        ir_path, ir_config = database(directory, "ir", 4096, True)
        db_path, config = database(directory, "installed", 8192, True)
        ref = run([args.cerune, "run", entry, "--db-config", ir_config])
        actual = run([exe, "--cerune-runtime-v1", "--db-config", config, "--"], cwd=relocated)
        assert actual.returncode == ref.returncode == 0 and actual.stdout == ref.stdout, (ref, actual)
        assert actual.stdout.startswith(b"before\n2\nafter\n") and (not mixed or b"continued\n" in actual.stdout)
        for path in (db_path, ir_path):
            with closing(sqlite3.connect(path)) as conn:
                assert conn.execute("SELECT n FROM t").fetchall() == [(3,)]
        plan_path = built / "link-plan.json"
        original = plan_path.read_bytes()
        plan["db_runtime"]["configuration"]["embedded"] = True
        plan_path.write_text(json.dumps(plan), encoding="utf-8")
        inconsistent = run(release)
        assert inconsistent.returncode and b"db_runtime" in inconsistent.stderr and not package.exists(), inconsistent
        plan_path.write_bytes(original)
        with (built / name).open("ab") as stream:
            stream.write(b"x")
        corrupt = run(release)
        assert corrupt.returncode and b"hash" in corrupt.stderr and not package.exists(), corrupt
    print(f"{args.target}: built, packaged, relocated and ran SQLite and combined subprocess/SQLite programs")


def check_route(args):
    with tempfile.TemporaryDirectory(prefix="cerune-sqlite-") as temp:
        root = Path(temp).resolve()
        if args.route == "native-build":
            check_distribution(args, root)
            return
        if args.route == "native-abi":
            emitted = root / "generated"
            checked([args.native_abi.resolve(), args.target, emitted])
            for filename in ("calls.s", "calls.o"):
                directory = root / filename
                directory.mkdir()
                check_report(args, directory, "-DCERUNE_NATIVE_DB_CALLS", emitted / filename)
            print(f"{args.target}: Native assembly and object calls matched SQLite commit, rollback and source reports")
            return
        if args.route in ("c", "llvm", "qbe"):
            check_report(args, root)
        launch, config = compare(args, root / "storage", EXAMPLE.read_text(encoding="utf-8"),
                              b"NULL\n-7\n1.5\n6\n[0, 255]\n", 1, write=False, trace=True)
        if args.route != "wat":
            unconfigured = run([launch[0]])
            assert unconfigured.returncode and b"explicit database connection" in unconfigured.stderr
        for argv in (["--"], ["--db-config", "--"], ["--db-config", config, "--process-config", config, "--"],
                     ["--db-config", config, "--db-config", config, "--"]):
            stopped = run([*launch, *argv])
            assert stopped.returncode and not stopped.stdout
        mixed = 'import "std:fs" as fs;\nimport "std:env" as env;\n' + EXAMPLE.read_text(encoding="utf-8").replace("print(byte_len(text));", "print(text);") + """
print(fs::read_text("word", 8));
match env::arg(0) { env::Argument::Value {text: t} => { print(t); }, env::Argument::Missing {} => {print("missing");} }
"""
        compare(args, root / "mixed", mixed, "NULL\n-7\n1.5\n桜\0\r\n\n[0, 255]\nmixed\n--db-config\n".encode("utf-8"),
                1, files=True, argv=["--db-config"], trace=True)
        if args.route == "wat":
            module = launch[1].read_text(encoding="utf-8")
            assert module.count('(export "') == 1 and '(export "main"' in module
        if args.route in ("wat", "native-asm", "native-obj"):
            long_values = EXAMPLE.read_text(encoding="utf-8").replace("桜", "abcdefgh桜").replace(
                "[0u8, 255u8]", "[0u8, 1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 255u8]")
            compare(args, root / "chunks", long_values.replace("print(byte_len(text));", "print(text);"),
                    "NULL\n-7\n1.5\nabcdefgh桜\0\r\n\n[0, 1, 2, 3, 4, 5, 6, 7, 255]\n".encode(), 1, write=False)
        imports, body = EXAMPLE.read_text(encoding="utf-8").split("\n\n", 1)
        repeated = imports + "\nfn show() -> void {\n" + body + "\n}\nfn main() -> void { show(); show(); }\n"
        compare(args, root / "reuse", repeated, b"NULL\n-7\n1.5\n6\n[0, 255]\n" * 2,
                1, write=False, heap=6, trace=True)
        if args.route in ("native-asm", "native-obj"):
            checks = [
                ("CREATE TABLE another(n)", "ddl"),
                ("ATTACH ':memory:' AS another", "attach"),
                ("PRAGMA user_version", "pragma"),
                ("SELECT load_extension('never-loaded')", "extension"),
            ]
            denied_batch = imports + """
fn check(sql: string) -> void {
    update: db::Statement = db::Statement {sql: "UPDATE t SET n=n+?1", parameters: array_copy([db::Value::Integer {value: 1}])};
    restricted: db::Statement = db::Statement {sql: sql, parameters: array_repeat::<db::Value>(db::Value::Null {}, 0)};
    request: db::Request = db::Request {statements: array_copy([update, restricted]), finish: db::Finish::Commit {}};
    result: db::Outcome = database::run(request);
    print(result.failure.reason);
    print(result.failure.denied);
    print(result.failure.statement_index);
}
""" + "\n".join(f"check({json.dumps(sql)});" for sql, _ in checks)
            expected = "".join(f"permission-denied\n{permission}\n1\n" for _, permission in checks)
            compare(args, root / "permissions", denied_batch, expected.encode(), 1, trace=True)
        select = TRANSACTION.replace("SECOND_SQL", "SELECT n FROM t WHERE n=?1")
        for finish, stored in [("Commit", 3), ("Rollback", 1)]:
            compare(args, root / finish, select.replace("FINISH", finish), b"before\n2\nafter\n", stored)
        compare(args, root / "constraint",
                TRANSACTION.replace("SECOND_SQL", "INSERT INTO t VALUES (?1)").replace("FINISH", "Commit"),
                b"before\n1\nstep\nconstraint\nafter\n", 1)
        compare(args, root / "denied", select.replace("FINISH", "Commit"),
                b"before\n0\nprepare\npermission-denied\nafter\n", 1, write=False)
        compare(args, root / "limit", select.replace("FINISH", "Commit"), b"before\n", 1, heap=4, trace=True, stop_at="database::run(request)")
        wrapped = select.replace("FINISH", "Commit").replace("database::run(request)", "query(request)")
        wrapped = wrapped.replace("a: db::Statement", "fn query(r: db::Request) -> db::Outcome { return database::run(r); }\na: db::Statement", 1)
        compare(args, root / "wrapped-limit", wrapped, b"before\n", 1, heap=4, trace=True, stop_at="database::run(r)")
        if args.route in ("native-asm", "native-obj"):
            params = ", ".join(f"v{i}: i64" for i in range(8))
            many_args = wrapped.replace("query(request)", "query(1, 2, 3, 4, 5, 6, 7, 8, request)").replace(
                "fn query(r: db::Request)", f"fn query({params}, r: db::Request)").replace(
                "return database::run(r);", "print(v0 + v1 + v2 + v3 + v4 + v5 + v6 + v7); return database::run(r);")
            compare(args, root / "stack-arguments", many_args, b"before\n36\n2\nafter\n", 3, trace=True)
        many_rows = " UNION ALL ".join(["SELECT ?1"] * 24)
        compare(args, root / "array-limit", TRANSACTION.replace("SECOND_SQL", many_rows).replace("FINISH", "Commit"),
                b"before\n", 1, heap=1024, heap_flag="--array-heap-limit", stop_at="database::run(request)")
    print(f"{args.target}: generated {args.route} and IR matched on SQLite values, transactions, permissions and guest limits")


if __name__ == "__main__":
    main()
