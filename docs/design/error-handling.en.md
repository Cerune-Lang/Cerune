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

The declarations in `std:option` and `std:result` determine type identity, including when imported under different aliases. On success, the compiler copies the pattern value into the declared variable. Array updates, allocation limits and cleanup order at block exit follow the same rules as writing the equivalent `match` and declaration by hand.

In the [eight consecutive reads](../../tests/support/generic_cases.rs), a three-byte input returns `None` on the fourth read and skips the final four reads. Each `?` checks for failure in place, so the [nesting depth](frontend-limits.en.md) stays the same throughout the eight declarations.

## Sum numeric rows with binding-else

[total.ceru](../../examples/modules/total.ceru) skips rows with an invalid format or a number outside the `i64` range. Both cases move to the next row. The pattern can name just the variant we need.

```ceru
num::ParseI64::Value { value: n } = num::parse_i64(text) else {
    print("skipped");
    continue;
};
sum = sum + n;
```

```text
Call parse_i64 once per row
    ├─ Value        → bind n → add it to the total
    └─ other tags   → print skipped → advance to the next row
```

Run `cerune run examples/modules/total.ceru --trace total.jsonl`. The total is `12 + (-5) = 7`. Read the `taken` fields of the `branch` events pointing to `num::ParseI64::Value` in order. They read `true, false, false, true`.

- A `binding-else` statement binds names on a match and takes the `else` branch otherwise. As with ordinary bindings, the `let` prefix is optional. End the statement with `;`.
- Use a block such as a function or loop body. The type and field names follow the [`match` rules](sum-types.en.md). For example, `o::Option::<i64>::Some { value: n }` makes the value available as an immutable binding for the remaining statements of the block.
- Every path through `else` must exit with `return` or, inside a loop, `break` or `continue`. Use `match` when the other variants need different actions.
- Count two levels toward the [nesting limit](frontend-limits.en.md) from the `=` following the pattern to the end of the block. A stop while evaluating the initializer [reports the original operation](../../tests/support/binding_else.rs).

## What the caller can decide

| Operation | What happens next |
| --- | --- |
| Read a line with `std:io` | Match the line or EOF. A read error or exceeded limit stops at the input instruction. |
| Create a file with `std:fs` or `std:fs::bytes` | Failure stops execution. Check `created` and `transferred` in the [diagnostic](file-io.en.md) for file creation and the accepted byte count. Running again preserves the existing file. |
| `std:process::run` | Read the exit status, failed phase, captured output and cleanup details from `Outcome`. |
| Integer division by zero, invalid index or exhausted resources | Execution stops at the operation. Diagnostics identify the source location and earlier output remains visible. |
| Explicit `attempt` from `std:runtime` | Supported computations can return a value carrying the stop reason and source location. |

`?` examines the returned value. Earlier output and writes to files remain in effect. Check what completed before explicitly retrying an operation.

## Use the same NUL search in two applications

The `find` function in `std:bytes` counts byte offsets from the start of the borrowed slice. Searching for NUL gives `Some { value: 0 }` if the first byte is NUL and `None` if the slice contains no NUL. Each caller decides how to use that result.

| Input | Expected result |
| --- | --- |
| [Git output in Repolarium](https://github.com/Cerune-Lang/Repolarium/blob/df7f7d16c54fe6ddf1bde91251acf688393c0446/tests/status_records.ceru) | A valid change followed by `? ` and a NUL has an empty path. Both the count and list views return `incomplete path` and discard the partial result. The caller can check the next repository. |
| [ELF string table in Symnexa](https://github.com/Cerune-Lang/Symnexa/blob/53936490f18b32b0954ea613238f8b55f9c866a9/examples/pc32/name_test.ceru) | Excluding the terminator from the table makes the lookup of `main` return `None` even when the next byte in the file is NUL. The empty name at the start remains readable. |

Run `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` in each repository. HIR, MIR, SSA and the VM use the same inputs. Repolarium’s `short-branch` lowers the array allocation limit from 848 to 847 bytes and checks the two lines printed before the stop and the failing expression in `std:string`.

## Inspect the transformation

Run `cerune emit-ir examples/modules/port.ceru` and find the branch and early return in `port`. Both point to the `?` token. A failure while evaluating the initializer still points to the original operation. The [tests](../../tests/support/propagate.rs) compare the explicit and abbreviated functions and check the reason, location and preceding output when an operation divides by zero.
