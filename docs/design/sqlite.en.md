# SQL execution and SQLite records

[日本語](sqlite.ja.md)

The Cerune source supplies SQL and binds values to placeholders by index. The caller selects the database and permissions. Today a program can construct statements and parameters with `std:db`. The Rust entry point for real SQLite execution is `runtime::db::sqlite::Database::execute`. The common IR operation that calls it from Cerune and the CLI connection option are planned.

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

`Outcome.results` holds rows for completed statements. `Outcome.report` holds each SQL SHA-256, NodeId, SourceId and byte span, completion flag, row/cell/byte counts and SQLite's change count. The transaction outcome records whether changes became durable. A failure identifies the statement index, phase, reason and, where available, SQLite extended error code and denied operation. Oversized SQL skips digest calculation.

Report JSON omits SQL text, bound values and returned cells. A reader can display a saved report without opening a database. Route comparisons start each database with the same schema and rows and compare ordered results and persistent changes after commit or rollback. A test uses different physical page sizes and verifies equal logical results.

A future named-statement API can resolve a name to SQL before using the same binding and execution code. Capturing a query plan or SQLite VM instructions would be an explicit additional operation associated with the original SQL digest and source location. Displaying saved records only reads stored data. A Cerune-written SQL engine remains a possible future comparison target.

[SQLite transactions](https://www.sqlite.org/lang_transaction.html) · [SQLite authorizer](https://www.sqlite.org/c3ref/set_authorizer.html)
