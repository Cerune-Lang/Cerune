# Let the caller handle rejected input

[日本語](error-handling.ja.md) · [Runnable example](../../examples/modules/port.ceru) · [Sum types](sum-types.en.md) · [Runtime diagnostics](runtime-diagnostics.en.md) · [Release resources on early returns](scope-exit.en.md)

Suppose a configuration file contains five port numbers. The second line contains a letter and the next two numbers are out of range. The reader can report each problem and still use the final port.

```sh
cerune run examples/modules/port.ceru
```

```text
Input                   decimal          port              Output
8080                    Ok(8080)         Ok(8080)          8080
8x                      Err(Format) ──→  Err(Format)       invalid decimal
65536                   Ok(65536)   ──→  Err(Range)        outside 1..65535
9223372036854775808     Err(Range)  ──→  Err(Range)        outside 1..65535
443                     Ok(443)          Ok(443)           443
```

The example supplies five strings in the source. The `decimal` function maps the `ParseI64` returned by `std:num` into a `Result<i64, PortError>`. The `port` function converts a number to `u16` only when it is between 1 and 65535.

## What does the caller need?

A search can find a match at offset zero. [`Option<T>`](../../src/standard/option.ceru) uses `Some { value: 0 }` for that match and `None` for an unsuccessful search. When the next step depends on why the operation failed, the caller can inspect the `E` in [`Result<T, E>`](../../src/standard/result.ceru), as in the port example.

Both types are ordinary [enums](sum-types.en.md) exported by standard modules. The existing type checker verifies that a `match` covers every variant. Callers can keep using functions that return their own types. For example, `parse_i64` identifies problems with the number, while `port` checks the range of a port number. TCP callers also need the bytes received before an interruption, so `Outcome` carries both status and data.

### Why the standard modules declare these types

When libraries declare their own lookalike enums, callers have to convert between distinct types. A shared declaration lets all callers use the existing rules for type arguments, copying values and releasing arrays. Current examples give little reason to add a dedicated built-in representation.

In the [test of a function returning `Result`](../../tests/support/propagate.rs), writing just `load();` produces a diagnostic asking the caller to use the result. This check applies to all value-returning functions. A binding such as `saved: = load();` stores the value whether or not the caller reads it later. With `match`, binding-else and `?`, the code shows whether execution continues or returns on failure. An `unwrap` operation that turns failure into a stop remains a proposal.

## How `?` branches

```ceru
fn port(text: string) -> result::Result<u16, PortError> {
    n: i64 = decimal(text)?;
    if n < 1 || n > 65535 {
        return result::Result::<u16, PortError>::Err { error: PortError::Range {} };
    }
    return result::Result::<u16, PortError>::Ok { value: u16(n) };
}
```

The compiler evaluates `decimal(text)` once. On `Err`, `port` returns immediately. On `Ok`, execution continues with the next statement in the same block.

```text
decimal(text) ─┬─ Err  → return Err from port with the same PortError
               └─ Ok   → bind n → check the range → return a result
```

| Function result | Initializer | Declared type | Early return |
| --- | --- | --- | --- |
| `Result<U, E>` | `Result<T, E>` | `T` | `Err` carrying the same error of type E |
| `Option<U>` | `Option<T>` | `T` | `None` |

Write the success type explicitly in a declaration such as `n: i64 = decimal(text)?;`. Both `let` and `mut` work here. Assignments, arguments and `for` initializers take ordinary expressions. Use explicit `match` arms to change the error type or handle a failure within the same function.

The [CRLF search](../../examples/line_sizes.ceru) uses the same order in `(end, next): (i64, i64) = items::find_range(borrow data, borrow newline)?;`. A match supplies two positions for the length calculation. A miss returns `None` before unpacking. On either return, any calls registered with `defer` run before control goes back to the caller.

The declarations in `std:option` and `std:result` determine type identity, including when imported under different aliases. On success, the compiler copies the pattern value into the declared variable. Array updates, allocation limits and cleanup order at block exit follow the same rules as writing the equivalent `match` and declaration by hand.

In the [eight consecutive reads](../../tests/support/generic_cases.rs), a three-byte input returns `None` on the fourth read and skips the final four reads. Each `?` checks for failure in place, so the [nesting depth](frontend-limits.en.md) stays the same throughout the eight declarations.

## Sum numeric rows with binding-else

In the v0.13.0 release, [total.ceru](../../examples/modules/total.ceru) skips rows with an invalid format or a number outside the `i64` range. Both cases move to the next row. The pattern can name just the variant we need.

```ceru
num::ParseI64::Value { value: n } = num::parse_i64(text) else {
    print("skipped");
    continue;
};
sum = sum + n;
```

In the same loop on the v0.14.0 development build, you can end the line with `else:` and indent the statements that handle a mismatch.

```ceru
num::ParseI64::Value { value: n } = num::parse_i64(text) else:
    print("skipped");
    continue;
sum = sum + n;
```

Returning to the original indentation after `continue;` ends the `else` body. Only numeric rows reach `sum = sum + n;`. Both spellings print `skipped` twice, followed by `7`.

```text
Call parse_i64 once per row
    ├─ Value        → bind n → add it to the total
    └─ other tags   → print skipped → advance to the next row
```

Run `cerune run examples/modules/total.ceru --trace total.jsonl`. The total is `12 + (-5) = 7`. Read the `taken` fields of the `branch` events pointing to `num::ParseI64::Value` in order. They read `true, false, false, true`.

- A `binding-else` statement binds names on a match and takes the `else` branch otherwise. The `let` prefix is optional. Close the braced form with `};`. In the indented form, only the statements inside the body take semicolons.
- Use a block such as a function or loop body. The type and field names follow the [`match` rules](sum-types.en.md). For example, `o::Option::<i64>::Some { value: n }` makes the value available as an immutable binding for the remaining statements of the block.
- Every path through `else` must exit with `return` or, inside a loop, `break` or `continue`. Use `match` when the other variants need different actions.
- Count two levels toward the [nesting limit](frontend-limits.en.md) from the `=` following the pattern to the end of the block. A stop while evaluating the initializer [reports the original operation](../../tests/support/binding_else.rs).

## What the caller can decide

The [count report](../../examples/files/count_report.ceru) reads a job count, saves it and divides 120 milliseconds by that count. The step that fails determines what the caller sees and which bytes remain on disk.

| Input and destination | Where the program decides | Result |
| --- | --- | --- |
| `x` or an integer outside the `i64` range | A binding-else checks the result of `parse_i64` | The function returns before saving. Its caller prints `continued`. |
| `0`, new file | Evaluate `rt::attempt::<i64>(120 / count)` after saving | The caller receives `division-by-zero` and continues. The file contains `0`. |
| `4`, file still contains the previous `0` | `write_new` stops with `already-exists` | Output ends at `saving`. The file still contains `0`. |
| `4`, new file | Extract the value from `Ok` for the same expression | The program prints `30` and `continued`. |

Follow the [instructions](../../examples/files/README.en.md) to change the input and destination. The `?` operator examines a value returned by an expression. Use `attempt` for a [supported computation](runtime-diagnostics.en.md). The current compiler reports a diagnostic at `write_new` if the function called inside `attempt` saves the file before it divides. The example saves first and applies `attempt` to the division.

### Input and calculations

| Operation | When execution can continue | When execution stops |
| --- | --- | --- |
| [Arguments](../../tests/program_arguments/mod.rs) with `env::arg` | An index at or above the argument count returns `Missing`. | A negative index triggers `invalid-index`. |
| [Line input](line-input.en.md) with `io::read_line` | Match a line or EOF as `Line` or `End`. | A read error, invalid UTF-8 or an exceeded limit stops the read. Bytes already read stay consumed. |
| [Clock](../../tests/modules/time.rs) with `time::monotonic_ns` | Repeated timestamps are valid samples. | Asking for another sample after exhausting the replay sequence triggers `clock-samples-exhausted`. |
| [Integer arithmetic and indexing](runtime-diagnostics.en.md) | Use `attempt` to receive a supported failure in `Err` with its reason and location. | Ordinary division by zero or an invalid index stops at the expression. Reaching the call depth limit stops execution even inside `attempt`. |

### Operations that affect external state

Before retrying, check what the first operation completed. Module names below omit the `std:` prefix.

| Operation | What to check before continuing |
| --- | --- |
| [Files](file-io.en.md) with `fs` and `fs::bytes` | A failed read or create stops execution. Check `created` for file creation and `transferred` for confirmed bytes. Inspect the contents if `progress=unknown`. |
| [Child processes](subprocess-execution.en.md) with `process::run` | Check `started`, `exit`, `failure` and `cleanup` in `Outcome.report` alongside the retained `stdout` and `stderr`. A nonzero exit code still yields a result. |
| [TCP](tcp-client.en.md) with `net::tcp` | If EOF arrives during `receive_exact`, inspect `bytes`, `transferred` and `eof`. Check the peer's reply to confirm what it processed. |
| [HTTPS](secure-clients.en.md) with `net::https::get` | Inspect transport `status`, HTTP `code` and body `complete`. Receiving a complete 404 response gives transport status `Ok`. Exceeding the array memory limit stops execution before connecting. |
| [Tasks](async-io.en.md) with `process::task` and `net::tcp::task` | For ticket 0, read the initial `state`. After admission, collect the result with `poll` even after requesting cancellation. Inspect the value in `Cancelled` for completed work. |
| [SQLite](sqlite.en.md) with `db::run` | Check `transaction`, `failure` and `rollback_failure`. Exceeding the heap limit while converting rows to Cerune values rolls back the update and stops execution. |
| [C functions](c-ffi.en.md) with `ffi` | Dynamic `call` and `call_bytes` return `PermissionDenied` for a denied target. The latter also returns `called`, `processed`, `release_called` and `release_code`. A static `extern "C"` call stops on the same denial. |

### When creating a file stops midway

The UTF-8 bytes of `港` are `E6 B8 AF`. Suppose the connection acknowledges one byte and then the operation fails. The current `write_new` stops execution. The [file-v1 record](file-io.en.md) helps the person running the program decide what to check next.

| Record | What to check before using the file again |
| --- | --- |
| `created=yes`, `transferred=1`, `progress=known` | The [partial write test](../../tests/file_io/partial_write.rs) leaves `E6` in the file. A second attempt to create the same file stops with `already-exists`. |
| `transferred=1`, `progress=unknown` | In the [WAT test](../../tests/file_io/wat.rs), the host reports an invalid count for the remaining bytes. The file can contain one or three bytes. Inspect the contents before choosing where to resume. |
| `cleanup=failed` | When both writing and closing fail, the write failure remains the primary reason. When only closing fails, the reason is `close-failed`. |
| `permission-denied` | Check the permissions for the file name. The runtime checks them before opening the file. |

[Issue #677](https://github.com/Cerune-Lang/Cerune/issues/677) considers how a future API could let the program continue after a partial write. The caller would need to know whether the file was created, how many bytes were acknowledged, how reliable that count is, and how closing went. These cases inform the choice of failures to return as values in [#342](https://github.com/Cerune-Lang/Cerune/issues/342) and who releases resources in [#672](https://github.com/Cerune-Lang/Cerune/issues/672).

## Use the same NUL search in two applications

The `find` function in `std:bytes` counts byte offsets from the start of the borrowed slice. Searching for NUL gives `Some { value: 0 }` if the first byte is NUL and `None` if the slice contains no NUL. Each caller decides how to use that result.

| Input | Expected result |
| --- | --- |
| [Git output in Repolarium](https://github.com/Cerune-Lang/Repolarium/blob/df7f7d16c54fe6ddf1bde91251acf688393c0446/tests/status_records.ceru) | A valid change followed by `? ` and a NUL has an empty path. Both the count and list views return `incomplete path` and discard the partial result. The caller can check the next repository. |
| [ELF string table in Symnexa](https://github.com/Cerune-Lang/Symnexa/blob/53936490f18b32b0954ea613238f8b55f9c866a9/examples/pc32/name_test.ceru) | Excluding the terminator from the table makes the lookup of `main` return `None` even when the next byte in the file is NUL. The empty name at the start remains readable. |

Run `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` in each repository. HIR, MIR, SSA and the VM use the same inputs. Repolarium’s `short-branch` lowers the array allocation limit from 848 to 847 bytes and checks the two lines printed before the stop and the failing expression in `std:string`.

## Inspect the transformation

Run `cerune emit-ir examples/modules/port.ceru` and find the branch and early return in `port`. Both point to the `?` token. A failure while evaluating the initializer still points to the original operation. The [tests](../../tests/support/propagate.rs) compare the explicit and abbreviated functions and check the reason, location and preceding output when an operation divides by zero.

In Cerune v0.13.0, the [trace](observability.en.md) for `rt::attempt::<i64>(if ready { 9 / n } else { 4 })` records the location and value of `ready`. If `ready` is true and `n` is zero, the `Err` points to `9 / n`. The trace omits the internal divisor check, leaving one `Branch` event. [Branch and failure location tests](../../tests/support/value_selection.rs)

The [project test](../../tests/modules/project_test_run.rs) compares a program that prints a value propagated by `?` and exits normally with a run that evaluates `7 / 0` after printing the same value. Both print one line, `Err{error: 0}`. The first expects `normal`. The second expects `runtime-stop` with the reason and location of the division. Swapping the expectations gives `FAIL` in both cases even though the output matches.
