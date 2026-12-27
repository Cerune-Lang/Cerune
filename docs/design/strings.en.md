# String design

[日本語](strings.ja.md)

## Value semantics

`string` is an immutable UTF-8 value. Reassignment to a `mut` binding replaces the stored value; it does not modify that string's contents. Previously copied values and values passed to functions remain unchanged.

Comparison uses the entire contents without Unicode normalization or case conversion. Embedded NUL is part of the value. Syntax and operators are specified in the [language reference](../reference/language.en.md#strings).

### Byte subscripts

`text[i]` evaluates the string and then the index, each once. The UTF-8 bytes of `"桜"` are `E6 A1 9C`, so `"桜"[1]` yields `161u8`. A mutable string binding can take a new string value. Individual bytes are read-only.

`emit-ir` shows `byte_at.string` and `convert.checked.i64->u8[string-index]`. The internal byte lookup returns `-1` outside the string. The conversion then stops at the subscript's NodeId and Span. The bundled `std:string::byte_at` uses the same syntax.

### Compare part of a string in place

[Reading a long JSON number in Paletta](https://github.com/Cerune-Lang/Cerune/issues/675#issuecomment-8117446621) took 65,528 bytes of scratch array space to extract 8,191 digits with `slice`. For comparisons, the [field search example](../../examples/string_range.ceru) keeps the input and the two offsets instead.

`valid_range` checks order and bounds before examining the ends for UTF-8 continuation bytes. `range_equals` checks length before comparing bytes. `find_in` scans through the last position where the needle fits and returns a byte position relative to the original input. See the [Cerune implementations](../../src/standard/string.ceru).

The [benchmark](../../experiments/timing/string_range.ceru) looks for 31 copies of `a` and a final `b` in 1,030 copies of `a` followed by `b`. Only the last of 1,000 candidate positions matches.

- Extracting each candidate with `slice` needs a 256-byte scratch array and a 32-byte string at a time. Across the loop it writes 32,000 bytes to scratch arrays and copies another 32,000 bytes into the resulting strings.
- `range_equals` reads the input directly. With literal inputs and both the array and string limits set to zero, all four executors returned one match.

On Windows x64 we used the development build and Clang 22.1.8 with `-O2` for C. After preparing the input, the [timing run](../../experiments/timing/README.en.md) alternated the order and took the median of nine measurements after three warm-ups per method.

| Route | Compare after `slice` | `range_equals` |
| --- | ---: | ---: |
| VM | 145.61 ms | 103.45 ms |
| HIR | 438.51 ms | 361.59 ms |
| MIR | 206.23 ms | 158.59 ms |
| SSA | 267.17 ms | 191.95 ms |
| Generated C | 0.221 ms | 0.060 ms |

### Storage for joining strings

In the [station names example](../../examples/string_join.ceru), `str::join(borrow stations[1..3], "・")` returns `"品川・川崎"`. The two names occupy six bytes each. The separator adds three bytes, bringing the total to 15.

The current [`join` implementation](../../src/standard/string.ceru) adds up the byte lengths of the elements and separators, fills one `[u8]` of that length in order, then builds one string. Copying complete UTF-8 sequences preserves combining characters and embedded NUL bytes. An empty range, a single element or an empty result skips the temporary array.

The [array budget](owned-arrays.en.md) charges eight bytes per `u8` slot. For `"品川・川崎"`, the temporary array costs 120 bytes and the result costs 15 string bytes. With the default 64 MiB array limit and no other live dynamic arrays, this temporary array can hold up to 8 MiB of output.

#### Joining 1,000 lines

The [benchmark](../../experiments/timing/string_join.ceru) joins 1,000 lines of eight bytes each, including the newline. Both methods use a 16,000-byte dynamic input array. The table shows the additional cost of running each method on its own.

| Method | Total bytes written into new strings | Peak live string bytes | Temporary array charge |
| --- | ---: | ---: | ---: |
| 1,000 calls to `text = concat(text, row)` | 4,004,000 | 15,992 | 0 |
| One call to `str::join(borrow rows, "")` | 8,000 | 8,000 | 64,000 |

Each `concat` copies from the first line, for a total of `8 + 16 + … + 8,000` bytes. The last assignment holds the previous 7,992 bytes alongside the new 8,000 bytes. The `join` implementation zeroes the temporary array, writes 8,000 bytes into it, then reads those bytes back into the result string.

On Windows x64 with a Ryzen 9 5950X, we built Cerune with `cargo build --release --locked --bin cerune`. After three warmups per method, the benchmark recorded nine pairs of timings, alternating the order. It checked the full contents and length after each pair. The table gives the median time to join 1,000 lines.

| Execution method | `concat` loop | `join` |
| --- | ---: | ---: |
| VM | 6.53 ms | 43.50 ms |
| Generated C (Clang 22.1.8, `-O2`) | 0.253 ms | 0.064 ms |

On this input, the VM was faster with `concat` and generated C was faster with `join`. The VM interprets the loop that writes individual bytes into the temporary array. See the [benchmark instructions](../../experiments/timing/README.en.md) to repeat the measurement.

### Turning a byte array into a string

For example, [std:string](../../src/standard/string.ceru) detects invalid UTF-8 at the third byte of `[65u8, 0u8, 255u8]`. The zero-based result of `try_from_utf8` is `Invalid { offset: 2 }`. The embedded zero belongs to the text.

The [Git status example](../../examples/repolarium/status.ceru) borrows a branch name between its header and the NUL delimiter. Here both ranges exclude the leading `255`. The second range also drops the last byte of 水, so the decoder reports the start of 水 at offset `1` within the range.

```ceru
import "std:string" as str;
bytes: [u8; 5] = [255u8, 65u8, 230u8, 176u8, 180u8];
print(str::try_from_utf8_slice(borrow bytes[1..5])); // Ok{text: "A水"}
print(str::try_from_utf8_slice(borrow bytes[1..4])); // Invalid{offset: 1}
```

`borrow` passes the array and the checked start and end positions. Inspect the array and its range in `from_utf8_bytes.string` with `emit-ir`. Success copies the selected bytes into a new string. A fixed array works with `--array-heap-limit 0`. An invalid sequence returns `Invalid` so the caller can examine the next record.

[Both parameter forms](../../src/modules.rs) include [the same Cerune validation code](../../src/standard/utf8_validation.ceru.inc). Each validator runs at a call depth of one and appears with its own source locations in `emit-sources`.

Starting at the beginning, the validator takes the bitwise OR of eight bytes. A result below 128 proves that all eight are ASCII. It advances by eight only in that case. At the first mixed group or the final partial group it resumes character-by-character validation from the start of the group.

In `AAAAAAA日`, byte eight is `E6`, the first byte of `日`. The validator reads the following `97 A5` to complete the character. If `A5` is missing, it reports `7`, the zero-based offset of the incomplete character. See the [tests at different offsets](../../tests/std_string.rs) and [Waves timings](waves-measurements.en.md).

```text
Cerune [u8] → validate UTF-8 → collect bytes → transfer the same buffer to string
SQLite TEXT ────────────────────────────────→ transfer the returned string
```

HIR, MIR, SSA and VM reuse the buffer holding the collected bytes. The string heap counts the UTF-8 byte length until the last owner releases the string. An empty string costs zero bytes. Later changes to the original array leave the string intact.

## Observation and representation

| Stage | Current representation |
| --- | --- |
| Cerune IR | The `string` type and decoded contents; Span identifies the original quoted spelling |
| Bytecode | `push.string`, typed storage, comparison, and output instructions; source-derived instructions retain NodeId and Span |
| VM | Shared immutable content handles; dynamic allocations have separate logical retain/release accounting |
| C | A struct containing a read-only data pointer and a UTF-8 byte count |
| LLVM | `%cerune.string = type { ptr, i64 }` and static/dynamic byte storage |
| QBE | A 64-bit reference to immutable storage containing an eight-byte length and UTF-8 data |
| WAT | A 32-bit reference to length-prefixed data in private linear memory |
| Windows/Linux x86-64 direct assembly | A reference to immutable contents held in registers and stack slots |

Textual IR and bytecode escape line breaks and control characters. `print` writes the contents unchanged. Presentation does not alter the value.

Cerune IR resolves shared semantics; each lowerer selects storage, copies, instructions, and calling conventions. Emitters turn backend IR into artifacts without reinterpreting Cerune types or semantics. The priority is making each transformation and its reasons observable, rather than requiring a single representation. The observation boundaries remain `emit-ir` and generated artifacts.

## C storage lifetime

```c
typedef struct cerune_string {
    const unsigned char *data;
    size_t length;
} cerune_string;
```

Static strings originate from source literals or compile-time evaluation. Their data is emitted as C string literals with static storage duration, retained until process exit. Returning strings or arrays containing strings from functions does not invalidate the data.

Assignment copies the pointer and byte count. Sharing the data preserves immutable value semantics because Cerune exposes no operation to change those contents. Equality compares contents, not sharing or addresses. Static strings need no ownership management; `concat` results use `malloc`, `free`, and reference counting.

For example, `byte_len(concat("A", "B"))` counts the two bytes of the temporary string and releases them. Look for `string-heap-limit`, `string.concat.allocate-copy` and `string.release` in `emit-ir`. The next concatenation can use those two bytes again. A concatenation evaluated in a constant initializer supplies static data at run time. See the [dynamic data examples](dynamic-data.en.md) for details on retaining and releasing values.

Read UTF-8 strings from [standard input](line-input.en.md) with `std:io` or from [a whole file](file-io.en.md) with `std:fs`. Generated C uses an internal string representation. See the [C byte API](c-ffi-bytes.en.md) for exchanging data with external functions.

## Bytes and evaluation order

Each literal byte is emitted as a fixed three-digit octal escape. Japanese text does not depend on the C compiler's execution encoding, and quotes or other contents cannot become C syntax.

Equality checks byte counts before using `memcmp`. Printing passes length-delimited data and LF to the [write operation](standard-io.en.md), retaining requested/accepted counts and origin; it never uses `strlen` or `strcmp`. Windows uses binary output even for numeric-only programs, preserving CR, LF, and NUL.

Where C does not guarantee evaluation order and multiple operands can produce effects or fail, expressions are saved to function-local temporaries in source order. Evaluation stays inside short-circuit operands and loop conditions or updates. Binding names also include Cerune IR IDs to avoid shadowing and runtime-helper collisions.

## LLVM representation and targets

Static LLVM string data is constant and lasts until process exit. Each literal is stored in lowering order as `private unnamed_addr constant [N x i8]`, using fixed two-digit hexadecimal escapes for every UTF-8 byte. No terminator is added; the original byte count is retained as `i64`. Empty strings never dereference their data.

Strings, products containing strings, and nested arrays are copied as LLVM aggregate values, including function parameters and results. Finalized contents are never modified. Dynamic strings preserve this value representation and identify owned allocations through an internal list. Equality checks length and every byte regardless of sharing or constant merging. This internal representation does not guarantee external C ABI compatibility.

Printing passes length-delimited data and LF to the [origin-bearing write operation](standard-io.en.md). Numbers, booleans, and quoted output use the same connection, retaining order, requested/accepted byte counts, and failure locations. Comparisons, short writes, and interruption retries remain readable in generated LLVM.

LLVM programs using strings or writing stdout require an explicit `--target`. Two targets are supported:

| Target | Standard output initialization |
| --- | --- |
| `x86_64-unknown-linux-gnu` | No mode change |
| `x86_64-pc-windows-msvc` | Call `_setmode(1, 32768)` on CRT standard output (descriptor 1) to select binary mode |

Windows initialization runs before any Cerune operation, including a call to an explicit `main`. Failure exits with code 1. Numeric-only and boolean-only output also ends in LF. Checked operations, conversions, and indexing require a target even without output to select the [runtime diagnostic](runtime-diagnostics.en.md) output ABI.

The selection is recorded in the artifact's `target triple`; the compiler never selects it from its host OS or environment variables. Strings in unused definitions also require a target, with a source-located diagnostic when omitted. Pass the same target to downstream Clang. Overriding it with a different target does not translate already generated OS-specific operations.

LLVM lowering emits expressions in source order and retains the required branches inside short-circuit expressions and loops. Target selection is generation data, not authorization to launch external programs or interfere with the compiler.

References: [LLVM constants](https://www.llvm.org/docs/LangRef.html#constants), [target triple](https://www.llvm.org/docs/LangRef.html#target-triple), and [Microsoft CRT _setmode](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/setmode?view=msvc-170).

## QBE, WAT, and direct assembly storage and passing

These routes statically place an eight-byte length followed by the original UTF-8 bytes for each literal, and retain a reference to its beginning as the string value. Function parameters and results, product fields, and array elements use that reference. Neither length nor contents change at runtime; no terminating NUL is added. Cerune does not silently optimize by merging string literals.

Reassignment replaces the reference in a binding or array element. Shared storage is immutable, so previous copies remain unchanged. Product and array copies retain existing `blit`, memory load/store, and stack-slot copying. Common IR generates retain/release for dynamic strings; these operations have no effect on static storage. These internal references do not add a Cerune pointer type or an external ABI.

QBE puts static data in read-only `.rodata` on Linux and `.rdata` on Windows, using `loadl` for length and `loadub` for bytes. Strings and stdout operations require an explicit target. Linux `x86_64-unknown-linux-gnu` maps to `qbe -t amd64_sysv`; Windows `x86_64-pc-windows-msvc` maps to `qbe -t amd64_win`, recorded in the artifact comment. Windows initializes stdout/stderr in binary mode before any Cerune operation and exits with code 1 on initialization failure. Numeric-only output also uses LF with an explicit Windows target. Changing only the downstream QBE target does not translate Cerune's runtime assumptions.

QBE output also uses [origin-bearing writes](standard-io.en.md). Generated IL retains requested/accepted counts, short writes, interruption retries, and failure termination; quoted output is sent through a fixed 256-byte buffer.

Direct assembly supports Windows/Linux x86-64 targets. Linux uses SysV byte output without the Windows stdout initialization described below. Static lengths and bytes reside in read-only storage, and references travel through `RAX` or eight-byte stack slots. Comparisons save the left operand before evaluating the right and passing both to a helper. The output helper follows Windows x64 shadow-space, stack-alignment, and register-preservation rules. `_setmode` runs before the first Cerune operation, including numeric-only output, and exits with code 1 on failure. Display uses [origin-bearing writes](standard-io.en.md), with the same requested/accepted counts, retries, and termination in ASM and internal objects.

WAT puts data in private linear memory and uses 32-bit addresses. Its eight-byte length header is little-endian; current wasm32 operations read the low 32 bits. Lowering selects static regions and the initial page count. Dynamic strings reuse private blocks and grow memory when necessary; growth failure is checked. Equality becomes `i32.load8_u` and branches.

### WAT output and the external boundary

WAT sends byte values through `write_stdout_v1` in the [versioned host contract](wat-output-host.en.md), retaining requested/accepted counts and origins in generated code. Hosts preserve encoding and line endings and report partial acceptance, interruption, and failure. Numbers and Booleans use the same write connection.

Strings nested in aggregates are quoted/escaped; formatted numeric bytes also use the common write connection without a newline. See the [aggregate display contract](aggregate-values.en.md). Standalone string display is unchanged.

Memory is neither exported nor imported for output. Passing byte values instead of string storage references adds no output interface for modifying contents. This is a runtime output contract, not a compiler observation API or a way for observations to control compilation.

## Validation scope

Alongside C snapshots, generated C is compiled with and without optimization and compared byte-for-byte with VM output. Coverage includes Japanese text, empty strings, NUL, line breaks, non-normalizing equality, copies, returned values, nested arrays, evaluation order, and shadowed names. AddressSanitizer and UndefinedBehaviorSanitizer provide additional memory checks.

The LLVM snapshot explicitly selects Linux. On supported Windows/Linux hosts, `cargo test --test llvm_strings` compares generated LLVM, generated C, VM output, and known expectations at `-O0` and `-O2`. It checks raw CR/LF bytes, returns, products, nested arrays, copies, evaluation order, short-circuiting, and out-of-bounds access. Setting `CERUNE_TEST_LLVM_CLANG` and `CERUNE_TEST_CC` makes missing compilers a failure; CI requires comparisons on both operating systems. If unset and a default compiler is missing, execution comparisons print a reason and skip.

The `string-values` observation fixture fixes all eight artifacts. Shared inputs and known expectations in `tests/support/string_cases.rs` are checked against VM, C, LLVM, and, through `cargo test --test string_routes`, QBE, WAT, and direct assembly. Checks distinguish output bytes, evaluation order, short-circuiting, independent copies, and stopping on out-of-bounds access. Even when strings occur only in unused defaults, Windows C, LLVM, and assembly select the same output mode.

QBE and assembly run on Windows x64 and Linux x86-64. The dedicated `qbe_windows` test retains generation stages for Windows comparisons. WAT is validated and converted with WABT, then run in Node's WebAssembly engine; tests also require `main` to be its only export. The test host implements nine/seventeen significant digits with ties-to-even rounding, compared with executors including negative zero, minimum subnormals, and maximum values. Unavailable execution routes print a reason and are distinguished from completed comparisons. Together, both CI jobs require execution of every route.

Development tools can be selected through `CERUNE_TEST_QBE`, `CERUNE_TEST_ASM_CLANG`, `CERUNE_TEST_NODE`, and `CERUNE_TEST_WAT2WASM_JS` (WABT's `bin/wat2wasm`). An unavailable configured tool fails the test. Install WABT with `npm install --prefix target/wasm-tools --no-audit --no-fund wabt@1.0.39`. Launching these tools belongs to development tests; Cerune's emission commands do not launch them.

## Reading byte length

`byte_len(value) -> i64` reads the stored UTF-8 byte count. It does not scan or normalize contents or allocate memory. Both static and dynamic values are supported; representable lengths on supported 32/64-bit platforms fit in `i64`.

The frontend resolves arity, input type, and result type into a dedicated Cerune IR `StringByteLength` operation. In ordinary expressions, even literal lengths remain observable operations without implicit constant folding. An explicit const evaluates the operation during compilation and retains its initializer and result in IR. IR renders `byte_len.string(...)`; bytecode uses `byte_len.string`.

| Route | Length access |
| --- | --- |
| VM | Check operand type and read the owned string's byte count |
| C | Read `length`, cast to `int64_t` |
| LLVM | `extractvalue %cerune.string ..., 1` |
| QBE | `loadl` from the length header |
| WAT | `i64.load` from the private memory header |
| Windows/Linux x86-64 ASM | `movq (%rax), %rax` from the length header |

The argument is evaluated once before the read. C sequencing follows observable or fallible child expressions, preserving source order across multiple byte-length expressions. LLVM origin annotations connect the extraction to the source operation.

`examples/string_byte_length.ceru` exercises Japanese text, NUL, CR/LF, composed/decomposed Unicode, returned strings, arrays, defaults, reassignment, and short circuiting. Execution is compared against known output across all routes. `tests/fixtures/observation/string-byte-length/` records a small input and all eight artifacts.
