# SQL execution and SQLite records

[日本語](sqlite.ja.md)

Write SQL in the Cerune source and call `run(request)` from `std:db::run`. The common IR displays this operation as `db.run`. The IR, MIR and SSA executors and the bytecode VM use the same SQLite connection contract. Use `run`, `run-mir`, `run-mir --ssa` or `run-vm` and pass the same `--db-config` file. Generated C links against the SQLite runtime for its selected target. Generated LLVM and QBE use the same runtime. Generated WAT uses the same SQLite adapter through the [reference host](wat-database-host.en.md). Native assembly and object files link against the same target runtime.

### Follow successive database calls

With `--trace <new-file> --trace-db`, the HIR, MIR, SSA and VM executors record each `database::run` in execution order. For example, run `cerune run examples/sqlite/query.ceru --db-config db.json --trace query.jsonl --trace-db` with the configuration below. Each row identifies the calling expression by node, source file and UTF-8 byte range.

| Event | What to read |
| --- | --- |
| `db-statement` | Zero-based statement index, SHA-256 of the SQL when available, parameter count, completion, changed rows, returned rows, cells and result bytes. |
| `db-transaction` | Requested statement count, final transaction state, and any execution and rollback failures. |

A statement can change rows that a later rollback discards. Read the transaction row to learn the outcome. The file contains metadata only. SQL text, bound values and returned cells stay out of the trace. For generated WAT, use the [reference host](wat-database-host.en.md#save-sql-execution-order) to capture the same records. The event and byte limits apply to the whole trace. A limit ends recording while the program continues.

Pass `--with-trace` to `emit-c`, `emit-llvm`, `emit-qbe`, `emit-asm` or `emit-obj`, then link the SQLite runtime for the selected target. Generated C contains the trace writer. For LLVM, QBE and Native, also link the C file from `cerune emit-trace-runtime -o trace-runtime.c`. Run the executable with `program --cerune-runtime-v1 --db-config db.json --trace query.jsonl --trace-db --`.

After SQLite finishes, the executable reads the statement and transaction records through `cerune_db_v1_trace_rows`. For example, if converting a returned text value exceeds the string limit, the trace shows the rollback followed by the stop at the Cerune call. A trace limit or a failure to save the trace leaves the committed rows and the result returned to the caller intact.

### Try a SELECT

The compiler packaging configuration for v0.7.0 includes SQLite in `cerune` for all five targets. When running an extracted compiler, replace `cargo run --locked --features sqlite --` below with `cerune`. The archive test checks five SQL value types and runs the registered `table-count` application on HIR, MIR, SSA and the VM.

The [example](../../examples/sqlite/query.ceru) passes five values to SELECT and reads them back from the returned row. Save the following JSON as `db.json` and set `path` to an existing database's absolute path. On Windows, a path such as `D:/data/example.sqlite` works. An empty file can serve as a new SQLite database.

```json
{
  "schema": "cerune-sqlite-config-v1",
  "path": "/absolute/path/to/example.sqlite",
  "permissions": { "read": true, "write": false, "ddl": false },
  "limits": {
    "statements": 8, "sql_bytes": 4096, "parameters": 32, "parameter_bytes": 4096,
    "rows": 32, "cells": 160, "result_bytes": 8192, "work_units": 1000
  }
}
```

```sh
cargo run --locked --features sqlite -- run examples/sqlite/query.ceru --db-config db.json
```

`outcome.results[i].rows[j].cells[k]` addresses a completed statement, row and column. When `failure.present` is true, `phase`, `reason` and `denied` describe the failure. A missing statement index or SQLite error code is represented by `-1`. `rollback_failure` records an error during rollback. The Rust execution API returns the latest transaction report. Each statement uses the source location of the batch’s `run(request)` call, its statement index and its SQL digest.

### Run a registered application by name

The `table-count` application counts tables in the database selected at startup. Its [permission file](../../examples/sqlite/Cerune.permissions.toml) requests read access. Start at the repository root with the `db.json` from the SELECT example.

```sh
cargo run --locked --features sqlite -- project plan table-count --manifest examples/sqlite/Cerune.toml --route vm
cargo run --locked --features sqlite -- project run table-count --manifest examples/sqlite/Cerune.toml --allow-read examples/sqlite --route vm --permissions-sha256 <digest> --db-config db.json
```

Replace `<digest>` with the displayed `permissions-sha256`. Before opening the DB, Cerune enables each of `read`, `write` and `ddl` only when both the application's request and the supplied JSON enable it. For example, a connection that allows writes still gives `table-count` read access alone. HIR, MIR, SSA and VM apply these permissions to SQL from the entry and its imported libraries. The application can inspect a denied SQL operation in `outcome.failure`. A new DB with no tables prints `0`.

### Run the same example as generated C

Select the same target for the emitter and runtime archive. Pass the connection settings after the leading `--cerune-runtime-v1` marker. Arguments after `--` go to the Cerune program.

**Linux x86-64**

```sh
cargo rustc --locked --lib --features sqlite-c-abi --target x86_64-unknown-linux-gnu --crate-type staticlib
cargo run --quiet -- emit-c examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.c
clang -std=c11 target/query.c target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

Bundled SQLite uses the DLL version of the C runtime. Compile generated C with the same setting and select `msvcrt.lib` when linking.

```powershell
cargo rustc --locked --lib --features sqlite-c-abi --target x86_64-pc-windows-msvc --crate-type staticlib
cargo run --quiet -- emit-c examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.c
clang -std=c11 -fms-runtime-lib=dll -D_CRT_SECURE_NO_WARNINGS target/query.c target/x86_64-pc-windows-msvc/debug/cerune_lang.lib '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

Generated C copies each statement’s rows into Cerune arrays and strings. SQLite waits for that conversion before committing. If the string returned by `UPDATE … RETURNING` exceeds the guest heap limit, SQLite rolls back the update and generated C stops at the caller’s source location.

### Run the same example as generated LLVM

Link LLVM against the SQLite archive built above. In the emitted IR, `@cerune.db.statements` prepares the SQL and parameters and `@cerune.db.rows` copies returned rows into Cerune arrays. Pass the same connection settings as for generated C on either OS.

**Linux x86-64**

```sh
cargo run --quiet -- emit-llvm examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.ll
clang target/query.ll target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

```powershell
cargo run --quiet -- emit-llvm examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.ll
clang target/query.ll target/x86_64-pc-windows-msvc/debug/cerune_lang.lib -llegacy_stdio_definitions '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

### Run the same example as generated QBE

Use QBE 1.3 to assemble the emitted IL, then link against the SQLite archive built above. The IL shows the SQL and bound parameters passed to the runtime along with the caller’s NodeId and Span. SQLite calls the generated row converter before committing the updates.

**Linux x86-64**

```sh
cargo run --quiet -- emit-qbe examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.ssa
qbe -t amd64_sysv -o target/query.s target/query.ssa
clang target/query.s target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

```powershell
cargo run --quiet -- emit-qbe examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.ssa
qbe -t amd64_win -o target/query.s target/query.ssa
clang target/query.s target/x86_64-pc-windows-msvc/debug/cerune_lang.lib -llegacy_stdio_definitions '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

### Run the same example as generated WAT

Pass the `db.json` created above to the reference host. The host executes the SQL and the generated WAT converts each cell to a Cerune value. Once the result arrays fit within the guest memory limits, the host can commit the updates.

```sh
cargo run --locked -- emit-wat examples/sqlite/query.ceru -o target/query.wat
cargo run --locked --manifest-path experiments/wat_host/Cargo.toml -- target/query.wat --db-config db.json --
```

### Run the same example as a Native object

`emit-lir` displays the request and outcome type IDs, stack offsets and source location of `DatabaseRun`. `emit-obj` encodes the machine instructions with SASHIMI. To inspect the assembly, use `emit-asm` with the same target. Add `--ssa` to any of these commands to inspect or run the SSA route.

**Linux x86-64**

```sh
cargo run --quiet -- emit-obj examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu -o target/query.o
clang target/query.o target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o target/query
target/query --cerune-runtime-v1 --db-config db.json --
```

**Windows x64 (MSVC / Windows SDK)**

```powershell
cargo run --quiet -- emit-obj examples/sqlite/query.ceru --target x86_64-pc-windows-msvc -o target/query.obj
clang target/query.obj target/x86_64-pc-windows-msvc/debug/cerune_lang.lib -llegacy_stdio_definitions '-Wl,/nodefaultlib:libcmt' -lmsvcrt -lkernel32 -lntdll -luserenv -lws2_32 -ldbghelp -ladvapi32 -lbcrypt -o target/query.exe
.\target\query.exe --cerune-runtime-v1 --db-config db.json --
```

The generated code passes SQL and bound values to SQLite. SQLite returns each row to a generated function that creates the Cerune strings and arrays before commit. If the row exceeds the string or array limit, SQLite rolls back the update and the program reports the source location of the call.

### Build and distribute the Native executable

Use the static archive built above for the same target. This example uses Linux x86-64. Replace `/usr/bin/clang` with the absolute path to the installed Clang driver. On Windows x64, use `x86_64-pc-windows-msvc`, its `cerune_lang.lib`, and `build/program.exe`.

```sh
cargo run --locked -- build native examples/sqlite/query.ceru --target x86_64-unknown-linux-gnu --linker /usr/bin/clang --db-runtime target/x86_64-unknown-linux-gnu/debug/libcerune_lang.a -o target/query-build
cargo run --locked -- release native target/query-build -o target/query-release
target/query-release/build/program --cerune-runtime-v1 --db-config db.json --
```

Build records the archive bytes, SHA-256 and link arguments. Release checks those records and copies the executable and archive. Choose the database and permissions on the destination machine with `--db-config`. A program that also calls subprocesses takes `--process-runtime` as well. To link one archive for both, build it with `--features sqlite-c-abi,process-c-abi` and pass its path to both options.

### Verify Native calls to the SQLite runtime

The Native ABI probe asks SASHIMI to produce assembly and an object from the same instructions. The test links each with the SQLite runtime, initializes a separate database and executes `UPDATE … RETURNING`. Rejecting the converted row rolls back the update. Running the request again on the same connection commits it. The test also reads back the NodeId, SourceId and byte range. A C driver supplies the SQL and parameters.

| Target | JSON argument to `cerune_db_v1_open` | 32-byte origin argument to `cerune_db_v1_run` |
| --- | --- | --- |
| Linux x86-64 | Pass the data pointer and length in RDI and RSI | Copy the origin onto the stack |
| Windows x64 | Put the address of the 16-byte pointer/length pair in RCX | Pass a pointer to a 16-byte-aligned copy as the fifth argument |

[Generated call instructions](../../src/codegen/x86_64/database/calls.rs) · [SQL and row conversion fixture](../../tests/fixtures/sqlite/report.c)

## Statements and values

The [example](../../examples/sqlite_values.ceru) builds an INSERT statement with five parameters and matches the values by type. Run the example and the adapter tests with these commands.

```sh
cargo run --quiet -- run examples/sqlite_values.ceru
cargo test --locked --features sqlite --test sqlite
```

| SQLite class | Cerune value | Conversion |
| --- | --- | --- |
| NULL | `Value::Null` | Distinct from empty text and empty blobs. |
| INTEGER | `i64` | Preserves the signed 64-bit value. |
| REAL | `f64` | Rejects NaN before binding because SQLite would store it as NULL. |
| TEXT | `string` | Uses UTF-8 byte lengths and preserves NUL, CR/LF and combining characters. Invalid UTF-8 in a result produces a decode failure. |
| BLOB | `[u8]` | Preserves every byte, including empty blobs and 0xff. |

Each `Statement` contains one SQL statement. `?1` refers to the first bound parameter and can occur more than once. Values pass through the SQLite binding API. Cells follow SELECT column order. Rows follow SQLite step order. Use `ORDER BY` when comparing their order.

## Connections and transactions

The host supplies an absolute path to an existing file with no symlinks in the path or opens a dedicated memory database. The file owner controls the parent directory used by SQLite for journal and related files.

| Permission | Operations checked during preparation |
| --- | --- |
| Read | SELECT and column reads. |
| Write | INSERT, UPDATE and DELETE. Reading a column in WHERE also requires read permission. |
| DDL | Create an ordinary table or index, or drop an index. SQLite manages catalog updates. |
| Denied in this version | ATTACH and DETACH, PRAGMAs, extension loading, virtual tables and application-issued transaction control. The adapter lists the aggregate, text and numeric functions it accepts. |

Execution validates the request size, begins a transaction, prepares and binds each statement, collects its rows, and commits or rolls back as requested. The first statement failure skips later statements and rolls back the active transaction. Commit and rollback failures have their own records. An unknown final state closes the connection. Lock contention returns to the caller.

Host limits cover the total number of statements, SQL bytes, parameter count and bytes, and result rows, cells and bytes. SQLite checks progress about every 100 VM instructions and interrupts execution after the allowed callbacks. These units depend on SQLite's implementation.

`execute_with_results` passes each statement’s rows and source location to the caller for conversion. For example, if an `INSERT ... RETURNING` succeeds but its result exceeds the destination array limit, the report records the statement index and the `materialize` phase, and SQLite rolls back the writes. Earlier converted results remain available to the caller. Check `transaction` to see whether changes were saved.

## Reading a result

In Cerune, `db::Outcome.results` holds rows for completed statements. Read `failure` and `rollback_failure` for details of unsuccessful operations. The host receives `Outcome.report` from the SQLite adapter. It holds each SQL SHA-256, NodeId, SourceId and byte span, completion flag, row/cell/byte counts and SQLite's change count. The transaction outcome records whether changes became durable. A failure identifies the statement index, phase, reason and, where available, SQLite extended error code and denied operation. Oversized SQL skips digest calculation.

Report JSON omits SQL text, bound values and returned cells. A reader can display a saved report without opening a database. Route comparisons start each database with the same schema and rows and compare ordered results and persistent changes after commit or rollback. Each of the four executors and the Rust adapter runs the same UPDATE and follow-up statement on a fresh file. The files use 4096-byte and 8192-byte pages. Tests compare returned rows, failures, change counts and the contents after reopening each file for commit, requested rollback and a rejected duplicate key.

A future named-statement API can resolve a name to SQL before using the same binding and execution code. Capturing a query plan or SQLite VM instructions would be an explicit additional operation associated with the original SQL digest and source location. Displaying saved records only reads stored data. A Cerune-written SQL engine remains a possible future comparison target.

[SQLite transactions](https://www.sqlite.org/lang_transaction.html) · [SQLite authorizer](https://www.sqlite.org/c3ref/set_authorizer.html)

## Store a packet received over TCP

[tcp_blob.ceru](../../examples/sqlite/app/tcp_blob.ceru) receives four bytes from the endpoint named `peer` and binds them to SQL parameter `?1` as a BLOB. It copies the borrowed four-byte range into a payload and reserves eight slots. The SQL BLOB and the reply both use the four initialized bytes. The peer receives the reply after the transaction commits.

1. Create a table with `CREATE TABLE packets(payload BLOB NOT NULL)`. Allow reads and writes on that database in `db.json`.
2. Register the test server's IP address and port as `peer` in `tcp.json`. Allow four bytes per send and receive. The server sends four bytes on connection and waits for the reply.
3. Run `cerune run examples/sqlite/app/tcp_blob.ceru --db-config db.json --tcp-config tcp.json`.

You can also run this example by its registered name, `packet-store`. From `examples/sqlite`, inspect the plan for the TCP endpoint `peer` and SQL write permission. Use its `permissions-sha256` in place of `<SHA-256>` and supply the paths to the two configuration files.

```sh
cerune project plan packet-store --manifest Cerune.toml
cerune project run packet-store --manifest Cerune.toml --allow-read . --route hir --permissions-sha256 <SHA-256> --db-config db.json --tcp-config tcp.json
```

With a read-only database configuration, the application prints `permission-denied` and disconnects. The table gains no rows and the peer receives zero reply bytes.

To run the same example as WAT, pass the SQLite and TCP configuration files to the reference host.

```text
cerune emit-wat examples/sqlite/app/tcp_blob.ceru -o packet.wat
cerune-wat-host packet.wat --db-config db.json --tcp-config tcp.json --
```

A Native distribution can link one archive containing both the SQLite and TCP runtimes. This Linux x86-64 example uses the database and test server prepared above.

```sh
cargo rustc --locked --lib --features sqlite-c-abi,tcp-c-abi --crate-type staticlib
cerune project build native packet-store --manifest examples/sqlite/Cerune.toml --allow-read examples/sqlite --target x86_64-unknown-linux-gnu --linker /usr/bin/clang --db-runtime target/debug/libcerune_lang.a --tcp-runtime target/debug/libcerune_lang.a -o packet-build
cerune release native packet-build -o packet-release
```

Use the executable named by `entry` in `packet-release/release.json`. The project plan in the build manifest identifies the application. At the destination, the operator selects the database permissions and TCP endpoints in the startup configuration. Pass `--cerune-runtime-v1 --db-config db.json --tcp-config tcp.json --` to it.

The [Windows and Linux tests](../../tests/sqlite/tcp_blob.rs) start with a fresh table for HIR, MIR, SSA, VM, generated C, generated LLVM, generated QBE, generated WAT, Native assembly and Native objects. They compare the sent bytes `00 FF 0D 0A` with both the reply and the stored row. Denying write permission or closing the sending side after two bytes leaves the table empty and returns zero bytes to the peer. The Native tests generate both assembly and objects from baseline MIR and from MIR lowered through SSA, then run all four executables.

### Verify a registered application archive

Use the `packet-build` above to check five cases. The empty database has zero tables. An unregistered peer yields `Unregistered{}`, EOF after two bytes yields `short packet`, and a missing table yields `invalid-sql`. In `store-packet`, the table begins with one row containing `01 02` and the peer sends `00 FF 0D 0A`. HIR, MIR, SSA, the VM, the Native candidate and the extracted executable must all reply with those four bytes and leave two matching rows in the database.

```sh
cerune project release verify --manifest examples/sqlite/Cerune.toml --tests examples/sqlite/Cerune.test.toml --release examples/sqlite/Cerune.release.toml --target x86_64-unknown-linux-gnu --allow-read examples/sqlite --build packet-build --receipt packet.json
cerune project release package --receipt packet.json --build packet-build --archive packet-store.tar.gz --json
```

The connected packet test launches the extracted executable with a test database and TCP server and compares the four committed bytes with the reply. To distribute `table-count` itself, build that application and choose the [catalog release manifest](../../examples/sqlite/Cerune.release-catalog.toml). Both the candidate and the extracted program then query an empty database.

### Check the last two bytes before storing a packet

From `examples/sqlite`, select [Cerune.locked.toml](../../examples/sqlite/Cerune.locked.toml) to run [checked_packet.ceru](../../examples/sqlite/app/checked_packet.ceru) as `packet-store`. The [packet-format 1.0.0 library](../../examples/sqlite/packages/packet-format/src/frame.ceru) borrows the received array and copies the four bytes only after validation.

| Input from `peer` | Result | Storage and reply |
| --- | --- | --- |
| `00 FF 0D 0A` | `Ok` | Store all four bytes including CR and LF, then echo them after commit |
| EOF after `00 FF` | `Err` → `short packet` | Zero rows added, zero bytes sent, disconnect |
| `00 FF 0A 0D` | `Err` → `invalid terminator` | Zero rows added, zero bytes sent, disconnect |

```sh
cerune project graph packet-store --manifest Cerune.locked.toml --allow-read . --json
cerune project test --manifest Cerune.locked.toml --tests Cerune.test.toml --allow-read . --case store-packet --json
```

The first command shows where `pkg:wire::frame` resolves and lists two SHA-256 digests under `sources`. The second supplies a test peer and database for a valid packet on four routes. Compare `source_sha256` and `dependency_lock_sha256` in each `runs[].result` with the first command, then compare `sqlite_rows_sha256` across the four routes.

For the Native steps above, select `Cerune.locked.toml` for both build and verification. Put `--source-sha256 <source-digest> --dependency-lock-sha256 <lock-digest>` before `--allow-read` when building. After extraction, look for both digests under `project` in `build/manifest.json`.
