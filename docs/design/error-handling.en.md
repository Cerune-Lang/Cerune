# Let the caller handle rejected input

[日本語](error-handling.ja.md) · [Runnable example](../../examples/modules/port.ceru) · [Sum types](sum-types.en.md) · [Runtime diagnostics](runtime-diagnostics.en.md)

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

The compiler expands the declaration into a `match` that evaluates `decimal(text)` once. The success arm continues through the end of the surrounding block.

```text
decimal(text) ─┬─ Err  → return Err from port with the same PortError
               └─ Ok   → bind n → check the range → return a result
```

| Function result | Initializer | Declared type | Early return |
| --- | --- | --- | --- |
| `Result<U, E>` | `Result<T, E>` | `T` | `Err` carrying the same error of type E |
| `Option<U>` | `Option<T>` | `T` | `None` |

Write the success type explicitly in a declaration such as `n: i64 = decimal(text)?;`. Both `let` and `mut` work here. Assignments, arguments and `for` initializers take ordinary expressions. Use explicit `match` arms to change the error type or handle a failure within the same function.

The declarations in `std:option` and `std:result` determine type identity, including when imported under different aliases. The success arm copies the pattern binding into the declared variable. Array updates, allocation limits and cleanup at block exit follow the same rules as writing this branch and declaration by hand. For the remaining statements in the block, each `?` counts two levels toward the [nesting limit](frontend-limits.en.md) for the generated `match` and its success arm.

## What the caller can decide

| Operation | What happens next |
| --- | --- |
| Read a line with `std:io` | Match the line or EOF. A read error or exceeded limit stops at the input instruction. |
| Create a file with `std:fs` | A write failure stops execution. Check the accepted byte count in the [diagnostic](file-io.en.md) and inspect the destination before retrying. |
| `std:process::run` | Read the exit status, failed phase, captured output and cleanup details from `Outcome`. |
| Integer division by zero, invalid index or exhausted resources | Execution stops at the operation. Diagnostics identify the source location and earlier output remains visible. |
| Explicit `attempt` from `std:runtime` | Supported computations can return a value carrying the stop reason and source location. |

`?` examines the returned value. Earlier output and writes to files remain in effect. Check what completed before explicitly retrying an operation.

## Inspect the transformation

Run `cerune emit-ir examples/modules/port.ceru` and find the branch and early return in `port`. Both point to the `?` token. A failure while evaluating the initializer still points to the original operation. The [tests](../../tests/support/propagate.rs) compare the explicit and abbreviated functions and check the reason, location and preceding output when an operation divides by zero.
