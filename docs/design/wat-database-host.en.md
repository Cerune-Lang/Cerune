# Passing SQL and values from WAT to SQLite

[日本語](wat-database-host.ja.md)

The reference `cerune-wat-host` opens the SQLite connection specified by its `--db-config <json>` option. Arguments after `--` belong to the program. For programs containing `db.run`, `emit-wat` emits the three imports below. The private `read` callback supplies SQL and parameters for the current request. The `receive` callback builds Cerune arrays from the returned rows. The module keeps its memory private.

```text
Wasm                    Reference host                            SQLite
db_run_v1 ────────────→ Validate counts and lengths
  read    ←──────────── Request SQL and bound values up to 8 bytes at a time
                        BEGIN → bind → step ────────────────────→ Fetch rows
  receive ←──────────── Statement index and row count
    db_row_v1 ────────→ Read values in the current result
  conversion status ─→ Continue on success, ROLLBACK on conversion failure
                        After all statements, perform the requested COMMIT or ROLLBACK
db_outcome_v1 ───────→ Read the transaction outcome and failures
```

## Calls and conversion

All imports belong to `cerune`. The first five arguments of `db_run_v1(node, source, start, end, count, finish, read, receive) -> i32` are i64. Finish is i32 (0 for commit, 1 for rollback). The last two arguments reference private module functions. Status 0 makes an outcome available and 1 indicates an unconfigured connection. SQL permission and constraint failures appear in the outcome. The module exports only `main`.

| Function | Values |
| --- | --- |
| `read(field: i32, statement: i64, parameter: i64, offset: i64) -> i64` | Fields 0–5 select SQL byte length, SQL content, parameter count, value tag, numeric bits or byte length (0 for NULL), and TEXT/BLOB content. Indices start at zero. |
| `receive(statement: i64, rows: i64) -> i32` | Convert the statement's result while the transaction is open. Return 0 on success, 1 for a guest limit and 2 for allocation failure. |
| `db_row_v1(field: i32, row: i64, column: i64, offset: i64) -> i64` | During receive, fields 0–3 select column count, cell tag, numeric bits or byte length, and TEXT/BLOB content. |
| `db_outcome_v1(part: i32, field: i32) -> i64` | Part 0, field 0 returns the transaction (0 not started, 1 committed, 2 rolled back, 3 unknown). Part 1 selects the operation failure and 2 the rollback failure. Fields 0–5 return presence, statement index, SQLite code, phase, reason and denied permission. |

Tags 0–4 represent NULL, INTEGER, REAL, TEXT and BLOB. INTEGER uses signed 64-bit values and REAL uses its IEEE 754 bits. Content offsets are multiples of eight. The first byte occupies the low eight bits of the word. Only bytes within the declared length belong to the final word. Origins and offsets travel as integers.

An absent statement index or SQLite code is -1. Phase, reason and permission use 0 for absent and start at 1 in the published order of `Phase::LABELS`, `Code::LABELS` and `Permission::LABELS` in the common DB declarations. Existing v1 indices retain that order. The saved report uses SQL digests, source coordinates, row counts and update counts. SQL text, bound values and returned cells remain private.

## Verification

The [Wasmi tests](../../experiments/wat_host/tests/sqlite_protocol.rs) execute an UPDATE from [a WAT module](../../experiments/wat_host/tests/fixtures/sqlite.wat) holding SQL in private memory. After a rejected row conversion, another UPDATE on the same connection sees the original value. A guest trap, invalid row access or nested execution during conversion rolls back before the Wasm error propagates. Repeated reads return the same data without advancing the result.

```sh
cargo test --locked --manifest-path experiments/wat_host/Cargo.toml --test sqlite_protocol
```

[Common SQL, value and permission contract](sqlite.en.md)

## Save SQL execution order

Use the [SQLite example and database configuration](sqlite.en.md), then run these commands.

```sh
cerune emit-wat examples/sqlite/query.ceru --with-trace -o query.wat
cerune-wat-host query.wat --db-config db.json --trace query.jsonl --trace-db --
```

Each `db-statement` row gives the SQL digest when available, changed rows and result size. The `db-transaction` row gives the outcome of that call. If the request exceeds the statement limit, the host records `not-started` and the failure before executing any statement.

The host records SQLite reports in the same sequence and under the same event limit as calls, branches and returns. The trace omits SQL text, parameters and cell contents.
