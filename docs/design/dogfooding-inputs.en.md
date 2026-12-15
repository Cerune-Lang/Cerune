# Arguments and integer parsing driven by real uses

[日本語](dogfooding-inputs.ja.md)

## Generate a sequence from a seed

[seed.ceru](../../examples/arguments/seed.ceru) reads two arguments with `std:env` and parses them with [`std:num::parse_i64`](integer-parsing.en.md). The example accepts seeds from 0 to 2147483646 and counts from 0 to 100.

```sh
cerune run examples/arguments/seed.ceru -- 1337 3
```

This prints 64538327, 1478294467 and 18110394 in order, one per line. The [CLI tests](../../tests/program_arguments/integer_parsing.rs) compare the output across HIR, MIR, SSA and VM. A count of zero produces empty output.

[deterministic_seed.ceru](../../examples/deterministic_seed.ceru) is an executable baseline with source-defined seeds 0, 1, 1337 and 2147483646, plus zero iterations. It uses no OS randomness and is not cryptographic.

```text
next = (state * 48271) % 2147483647
0 <= state <= 2147483646
```

The maximum product, 103661183076066, fits i64. Known expectations are compared across HIR/MIR/SSA/VM, including reads of the unchanged IR representation. This is a small computation baseline for argument support, not a copy of Parallax's generator or output protocol.

## What Parallax and Fracta check

| Question | How to check |
| --- | --- |
| Is the arithmetic correct? | [Parallax seeded tests](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2/scripts/seeded.py) calculate expected values in Python and compare them with Cerune. |
| Can a smaller input reproduce the same location error? | [Arithmetic reduction](https://github.com/Cerune-Lang/Parallax/blob/447815f0/docs/seeded-testing.md) measures byte offsets from both ends of the expression. Add `--with-ssa` to include unmodified SSA and each of four passes. |
| Does optimization preserve behavior? | [Parallax with `--verify-ssa`](https://github.com/Cerune-Lang/Parallax/blob/2be9b4a2cd8a429c5a07e474356f6871c55c53dc/README.en.md) compares nine fixtures in eight configurations, with and without observation. Even [an unused comparison](https://github.com/Cerune-Lang/Parallax/blob/2be9b4a2cd8a429c5a07e474356f6871c55c53dc/cases/unused_comparison_stop.ceru) must still stop on overflow at `(value + 1u8)`. |
| Did execution stop at the right expression? | [Five Fracta cases](https://github.com/Cerune-Lang/Fracta/blob/753ee76b/cases/expectations.json) locate the expression in the original UTF-8 bytes. They check the stop reason and prior output, including arguments that resemble options or diagnostics. |

For [file operations](file-io.en.md) and [subprocesses](subprocesses.en.md), use a fresh temporary directory for each route with the same inputs and expectations. Replay test responses for operations that would change external state.

Python's existing random generator and the Cerune LCG use different algorithms. Equal seeds do not promise equal sequences across generators. Record generator/version, seed, count and Cerune commit for reproduction.

Track argument acquisition in [#174](https://github.com/Cerune-Lang/Cerune/issues/174) and integer parsing in [#175](https://github.com/Cerune-Lang/Cerune/issues/175).

## Verify the same case from a terminal and over MCP

Select `stop` in [Paletta's plan](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/examples/plan.json). The [example](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/examples/stop.ceru) prints 海 and a newline, then divides by zero at line 4, column 11. Follow the setup in [Paletta](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/README.en.md) or [Luve](https://github.com/Cerune-Lang/Luve/blob/cd1feae7cc5072f3b37d897906c04fbfac4e8f25/README.en.md) with the specified development compiler.

```text
paletta    → verify plan.json stop ───────┐
luve-check → paletta_verify {"name":"stop"} ┘
                ↓  verify source SHA-256
         --source-stdin → HIR / MIR / SSA / VM
                ↓  compare each run with the plan and the other runs
         passed = true
```

[The verifier](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/lib/verify.ceru) expects four output bytes followed by `division-by-zero` at the byte range of `5 / n`. All four diagnostics must match, including the NodeId. The operator chooses the executable and memory cap in the [process configuration](subprocess-cli.en.md). The child receives the same reviewed bytes, EOF for program input and no external grants. The initial harness accepts one reviewed file and rejects `import` even in comments.

For documentation alone, run `luve`. Ask `cerune_search` for `{"query":"print","language":"en"}`. [The search](https://github.com/Cerune-Lang/Luve/blob/cd1feae7cc5072f3b37d897906c04fbfac4e8f25/src/guides.ceru) ignores ASCII case and returns a URI, line number and UTF-8 byte range. [Compare the three launch plans](project-core.en.md#register-an-existing-application) to see which files and processes each app can access.

## Read virtual CPU and kernel reports

In each checkout of [Cisa](https://github.com/Cerune-Lang/Cisa/blob/6ee672a9bb2fa57e00bf0363f7479b25648f3a4d/Cerune.test.toml) and [LiseOS](https://github.com/Cerune-Lang/LiseOS/blob/63922ec2eedc7366c790da0e1c22a2eecc9a049e/README.en.md), run `cerune project check --manifest Cerune.toml --allow-read . --sources` to see the registered name and the SHA-256 of each source file.

```text
Cisa   cpu     → Paletta verify → program.record.json → cerune://evidence/cisa
LiseOS kernel  → QEMU + GDB     → liseos.entry.json   → cerune://evidence/liseos
```

1. Follow [Paletta's instructions](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/README.en.md) to verify the Cisa ROM. HIR, MIR, SSA and VM must all produce the same nine bytes, the lines `20`, `10` and `12` with a newline after each.
2. Build the ISO in LiseOS and run `bash scripts/smoke-qemu.sh --report`. GDB stops at the kernel's `main` before the script writes the boot report.
3. Start [Luve](https://github.com/Cerune-Lang/Luve/blob/cd1feae7cc5072f3b37d897906c04fbfac4e8f25/README.en.md) as `luve-evidence` with these two files. Supply the compiler and kernel ELF SHA-256 values from trusted builds. The MCP resources above return summaries of the checks.

The tests cover a reviewed ROM and kernel. The boot report establishes that execution reached `main`. Check the CI run and commit to verify the origin of a report.

## Common argument contract

The standard module `std:env` provides `arg_count()` and `arg(index)`. A lookup returns either `Argument::Value` or `Argument::Missing`.

| Item | Behavior |
| --- | --- |
| CLI | `cerune run source.ceru [Cerune options] -- [program arguments...]`; same separation for run-ir/run-mir/--ssa/run-vm |
| Splitting order | Separate the first delimiter before any option parsing; subsequent `--ssa` or `--string-heap-limit` remain program values |
| Contents | Only program arguments; omit executable/source names and compiler options |
| Empty/missing | Empty string is present. Out-of-range uses an existing enum such as Missing; negative index is diagnosed |
| Text | Preserve UTF-8, order, whitespace and CR/LF; no normalization, splitting or quote reinterpretation. Reject NUL across connections because OS arguments cannot represent it |
| Connection | Inject a snapshot fixed before execution; never reread OS state or an externally mutable list per call |
| Embedding | Explicit host injection; distinguish unconfigured from configured empty. Existing APIs do not read host-process arguments implicitly |
| Ownership/limits | Bound snapshot count and total UTF-8 bytes. Returned strings follow existing immutable contents, ownership and string-heap limits |
| Observation | Trace common IR operations, types, NodeId/Span, index and result kind. Do not include argument text in default diagnostics or bundles |

CLI now strictly converts `env::args_os()` and separates program arguments before `parse_heap_limits`. Invalid Unicode produces a diagnostic rather than a panic. Startup errors must not invent NodeIds/Spans; distinguish them from failures in source operations.

`compile(&str)`, emit and observe do not acquire arguments and construct the same IR. Standard declarations/source use the existing SourceMap and std:io resolution, type identity and origin mechanisms, without separate frontend semantics.

## Read an integer from a string

`std:num::parse_i64` implements string-to-i64 parsing. It is not seed-specific or an implicit extension to numeric `convert<T>`.

| Input | Result |
| --- | --- |
| ASCII `-?[0-9]+` | i64 value; allow leading zeros, parse `-0` as integer zero |
| Empty, sign only, `+1`, whitespace, newline, fullwidth digits, fractions, NUL, trailing text | Invalid format |
| Valid grammar outside i64 limits | Out of range |
| Result type | Existing enum for success/invalid-format/out-of-range; no prerequisite generic Result |
| Precedence | Validate the whole syntax before range: huge digits followed by x are invalid format |

Parsing and application-level seed validation are separate: valid negative i64 values or seeds at least 2147483647 are rejected by the example. Returning a format error as a value is distinct from execution failures such as allocation failure. Parsing does not consume or mutate input.

Use `text[i]` in user programs to read a UTF-8 byte. An internal pure byte-access operation in common IR lets bundled Cerune source share syntax and range checks. See the [final API and internal operation](integer-parsing.en.md).

## Implementation units and validation

1. Implemented: public declarations, snapshot and common IR connected to HIR/MIR/SSA/VM and CLI, with an argument-display example and comparison tests.
2. Implemented: generated C/LLVM/QBE/WAT/Native connections with equal argument lists. Native includes baseline MIR/SSA, assembly and self-encoded objects.
3. Implemented: pure integer parsing across routes and an example accepting seed and count arguments.
4. After arguments and integer parsing, follow the [core roadmap](language-roadmap.en.md): optional let + fmt, Native build/initial distribution, then recursion. Subsequently design limited file I/O and shell-free subprocess operations separately.

Retain original HIR, non-SSA MIR, SSA, generated artifacts and origins throughout. Optimization, Native build and package management are not prerequisites.

C Windows startup, UTF-16 conversion and limits are settled below. Native startup and limits are also implemented; the versioned WAT host ABI is implemented. Do not export WAT memory for argument transfer. C/LLVM/QBE/Native must explicitly select target-specific acquisition rather than infer it from the emitter host OS.

Regression cases include zero arguments, empty strings, Unicode, CR/LF, order, option-like text after the delimiter, invalid Unicode, exact/exceeded limits and unconfigured connections. Parsing tests cover both i64 bounds and neighboring values, syntax/range precedence, stopping behavior, omitted input text in diagnostics and observation-independent results.

## Argument storage and validation: first implemented component

`runtime::arguments::Arguments` now stores and validates arguments on the Rust side. The immutable component is connected to the public API, common IR, CLI and four executors described below.

| Area | Implemented contract |
| --- | --- |
| Injection | Explicitly pass separated byte strings and `Limits { max_count, max_bytes }` to `capture`; no OS, environment-variable, or file reads |
| Contents | Strict UTF-8; retain empty strings, Japanese text, spaces, CR/LF, combining characters and order without splitting or normalization. Reject NUL |
| Count | Allow a configured zero-element list. `max_count` ranges from 0 to i64::MAX; counts and indices use i64 |
| Byte limit | Sum of UTF-8 contents, including CR/LF. An empty argument costs zero bytes but one entry. Terminators and allocator bookkeeping are excluded |
| Validation order | Limit validity → total count → each argument in order: cumulative byte limit → UTF-8 → NUL. Report the first violation in this order |
| Allocation | Validate all entries, then copy the table and strings with fallible reservations. Never return a partial snapshot. The connection owns allocation of the original host input |
| Ownership | Changing or dropping the host input after capture does not affect the snapshot. No mutation API or unconditional Clone |
| Reads | Unconfigured returns `Unconfigured`; configured negative indices return `InvalidIndex`; missing entries return `None`; present empty strings return `Some("")`. Check configuration first |
| Observation | Counts, byte usage and Debug exclude contents. Reads allocate nothing, consume nothing and do not contact the OS. Only explicit `get` returns contents |
| Capture failures | `arguments-v1 phase=capture` records a reason and applicable argument index only, without contents or fabricated NodeId/Span |

Snapshot storage and the heap limit for strings returned during execution are separate. CLI limits, copying into the string heap and source diagnostics with NodeId/Span are implemented below; chronological success-event records follow separately. Validation distinguishes count excess, byte-limit excess, invalid UTF-8, NUL, and allocation failures.

Failure tests cover precedence, exact/exceeded limits, and failed table/string allocations. Success tests cover non-normalized Unicode, independence from host input, empty/missing/unconfigured states, and non-interference of repeated reads and Debug. Public standard declarations and common IR operations now explicitly inject this snapshot into executors.

## Public API, CLI and four executors

Explicitly import `std:env` and use `env::arg_count() -> i64` and `env::arg(index: i64) -> env::Argument`. The ordinary enum has `Argument::Value { text: string }` and `Argument::Missing {}`. Empty text is Value, a nonnegative out-of-range index is Missing, and a negative index stops. Type identity and virtual-source origins use the same mechanism as std:io.

| Area | Implemented contract |
| --- | --- |
| Routes | HIR/MIR/SSA/VM; CLI run/run-ir/run-mir/run-mir --ssa/run-vm |
| CLI delimiter | Only values before the first `--` are parsed as Cerune options. Subsequent empty strings, `--ssa`, `--string-heap-limit`, etc. remain program arguments |
| CLI limits | Defaults: 4096 entries and 1048576 total bytes. Override with `--argument-count-limit` / `--argument-byte-limit` before the delimiter. Zero is valid; duplicates and invalid numbers fail |
| Startup | Strictly convert already separated OS strings from Rust `args_os`; no additional splitting or quote interpretation. Invalid Unicode produces a redacted capture diagnostic |
| No arguments | CLI supplies configured zero entries. Existing embedding APIs remain unconfigured. Compilation and emission do not acquire arguments |
| Rust APIs | Explicitly inject immutable Arguments through each executor's `run_with_arguments` / `run_with_io_and_arguments`. VM exposes these too; lib adds `run_bytecode_with_io_and_arguments` |
| Common representation | HIR ArgumentCount/ArgumentGet and MIR/SSA/bytecode arguments.count/arguments.get. Ordinary lowering handles Missing branching and enum construction from bundled Cerune source |
| Ownership | Copy each nonempty result into the existing heap, then release through ordinary ownership lowering. Empty text costs zero bytes. Snapshot and returned-value heap limits are separate |
| Execution failures | arguments-v1 phase=execute records operation, reason, index and NodeId/SourceId/Span, then stops. Distinguish unconfigured, negative index, heap-limit excess and allocation failure; omit contents |
| Origins | The internal operation is located in std:env; HIR Call retains the user's call site. Never substitute a fabricated user span |

Argument failures use arguments-v1 even with `--diagnostic-format runtime-v1`. Capture failures have no source-operation position. OS argument acquisition and temporary CLI conversion storage are separate from the snapshot storage limit.

The [example](../../examples/arguments/README.en.md) and [comparison tests](../../tests/program_arguments/mod.rs) verify expected output, short-circuiting, function/array transfers, independent copies, prior output, stop reason/origin, and unchanged original IR.

Native now generates argument-using LIR, assembly, self-encoded objects and observe bundles. Preserve original HIR, non-SSA MIR, SSA and origins. A chronological event log of successful accesses remains unimplemented. Pure integer parsing is implemented in [std:num](integer-parsing.en.md).

## Generated C argument connection

The same common IR operations generate C acquisition, diagnostics and ownership code. Emitting C never reads OS arguments.

| Area | Implemented contract |
| --- | --- |
| Startup | Selected by the C compilation target's `_WIN32`. Windows strictly converts `wmain` UTF-16 arguments with `WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS)`; other targets validate `main` arguments as UTF-8. Never select from the emitter's OS |
| Contents | Omit only the executable name from arguments already split by the CRT. No resplitting or normalization. Generated executables treat every argument as a value, so the Cerune CLI separator `--` is unnecessary |
| Startup validation | Validate OS Unicode, then validate limits, count, cumulative bytes, UTF-8 and NUL in the same order as the common snapshot; copy all entries before execution. Invalid OS text reports `invalid-unicode`. Original/temporary conversion storage is separate from snapshot limits |
| Limits | Set `CERUNE_ARGUMENT_COUNT_LIMIT` and `CERUNE_ARGUMENT_BYTE_LIMIT` when compiling C. Defaults: 4096 entries and 1048576 bytes. No implicit configuration through environment variables or executable arguments |
| Ownership | Snapshot contents remain immutable during execution. Retrieval copies into the existing string heap; normal ownership lowering releases values passed through functions, arrays, etc. Release the snapshot on normal termination |
| Failures | `arguments-v1` distinguishes startup from source operations. Negative indices, string-heap excess and allocation failures flush prior output, record NodeId/SourceId/Span and exit 1 without subsequent execution. Never include contents |
| Tools | Normal linking for Windows MSVC-target Clang. MinGW targets require `-municode` for Unicode startup. No extra libraries beyond the C runtime and basic Windows APIs |

[Generated C comparisons](../../tests/program_arguments/c.rs) run at `-O0` and `-O2`, covering the example, empty/Japanese/CR/LF/combining/supplementary-plane text, quotes, option-like values, evaluation order, short-circuiting, copying and release. They also check limits, mutation of original input, unconfigured snapshots, NUL, invalid UTF-8/UTF-16 and allocation failure. Input and arguments share the same emitted UTF-8 validator.

Static C helpers are not a published stable embedding ABI.

## LLVM argument connection

Lower the same snapshot, ownership and diagnostic contract directly to LLVM IR. LLVM emission does not internally generate C or invoke an external compiler.

| Area | Implemented contract |
| --- | --- |
| Target | Argument operations require `--target x86_64-unknown-linux-gnu` or `x86_64-pc-windows-msvc`. Never choose from the emitter's OS |
| Startup | Linux validates UTF-8 from `main(argc, argv)`; Windows strictly converts UTF-16 from `wmain(argc, argv)`. Validate and copy all entries before executing Cerune |
| Limits | `emit-llvm --argument-count-limit` / `--argument-byte-limit` emit visible IR constants. Defaults: 4096 entries and 1048576 bytes. Rust callers use `emit_llvm_with_argument_limits`; existing emission APIs retain defaults |
| Retrieval/ownership | Lower arguments.count/get through dedicated LLVM instructions to internal helpers. Copy results into the existing string heap and release through ordinary ownership lowering. Empty text allocates nothing. Release the snapshot on normal termination |
| Failures/origins | Startup diagnostics omit contents and source positions; execution uses arguments-v1 with operation, reason, index and NodeId/SourceId/Span. Flush prior output and exit 1. Distinguish negative indices, heap-limit excess and allocation failure |
| Observation | `emit-llvm --annotate-origins` shows source correspondence without changing instructions or results. Startup, validation, copying, release and limits remain visible in IR |

[LLVM comparisons](../../tests/program_arguments/llvm.rs) compile both targets into objects at `-O0`/`-O2`. On supported Windows/Linux hosts they compare the same example, normal/failing inputs and prior output against four executors. macOS validates both target objects without adding a macOS LLVM execution target. Generated C arguments also run on macOS; C stdin coexistence checks its existing unsupported-connection diagnostic there.

`emit-llvm` does not accept execution arguments after `--`. Pass program arguments to the linked executable. Integer parsing is next.

## QBE argument connection

Lower common IR argument operations through dedicated QBE instructions to internal helpers. Validation, copying and release remain visible in generated IL, without going through C or LLVM.

| Area | Implemented contract |
| --- | --- |
| Target/startup | Explicit Linux main or Windows wmain. Validate UTF-8 on Linux; strictly convert UTF-16 to UTF-8 on Windows. Validate and copy every entry according to the common contract before execution |
| Limits | emit-qbe --argument-count-limit / --argument-byte-limit produce IL constants; defaults are 4096 entries and 1048576 bytes. Rust uses emit_qbe_with_argument_limits; existing APIs retain defaults |
| Internal values | Snapshot entries hold a data pointer and byte length. Retrieval copies into existing length-prefixed strings and owner storage. OS conversion writes into caller-provided storage without depending on an aggregate-return ABI |
| Failures/origins | arguments-v1 distinguishes capture/execute. Execution retains operation, index and NodeId/SourceId/Span, flushes prior output, and exits 1. Omit contents |
| Ownership/observation | Empty values allocate nothing; ordinary ownership lowering releases retrieved strings, and normal termination releases the snapshot. Preserve common IR and expose startup, validation order, limits and ownership in IL |

[QBE comparisons](../../tests/program_arguments/qbe.rs) generate assembly with QBE 1.3 amd64_sysv and amd64_win. Native Windows/Linux execution is compared with four executors and generated C, covering the example, Japanese/empty/CR/LF/combining/supplementary-plane text, short-circuiting and evaluation order, independent copies, limits, invalid inputs, allocation failures, prior output and stdin coexistence. Older Linux Clang versions reject QBE's quoted COFF section syntax; Windows object assembly and execution are therefore required in Windows CI.

emit-qbe does not accept execution arguments after the delimiter. Internal helpers are not a stable embedding ABI. Integer parsing is next.

## WAT argument connection

The [versioned host contract](wat-arguments-host.en.md) is implemented. Startup validates frozen input and copies it into private memory; retrieval never rereads the host during execution. Compare returned-string ownership, limits, origins and prior output against four executors. Argument-using instances run once; discarding the instance reclaims the snapshot. Three new imports are required; missing imports fail instantiation on old hosts. WAT library restrictions remain in place.

## Native argument connection

Lower common MIR directly to LIR ArgumentCount/ArgumentGet. Baseline MIR and SSA use the same assembly and self-encoded object generation, without internally using C, LLVM or QBE.

| Area | Implemented contract |
| --- | --- |
| Startup | Explicit x86_64-unknown-linux-gnu main validates UTF-8; x86_64-pc-windows-msvc wmain strictly converts UTF-16. OS validation precedes common limits/UTF-8/NUL checks and a complete copy before execution |
| Limits/API | emit-lir/emit-asm/emit-obj accept --argument-count-limit / --argument-byte-limit, defaulting to 4096 entries / 1048576 bytes. Rust lower_mir_with_argument_limits stores limits in LIR; existing APIs retain defaults |
| Ownership | Copy the table and contents into one private allocation, freed on normal termination. Temporary OS conversion and returned-string heap limits are separate. Ordinary ownership releases retrieved strings; empty values allocate nothing |
| Failures | arguments-v1 distinguishes capture/execute. Execution retains operation, index, NodeId/SourceId/Span and prior output, then exits 1. Never include contents in diagnostics |
| Observation | Retain instructions, limits and MIR correspondence in LIR; expose startup, validation and copying in assembly. Emission never acquires actual arguments. Preserve main for artifacts without arguments |

[Native comparisons](../../tests/program_arguments/native.rs) compare the same example against four executors through baseline MIR/SSA, assembly and self-encoded objects. Windows/Linux CI require these tests. Cover unconfigured/empty/missing values, Unicode/CR/LF, limits, validation order, allocation failures, independent copies/release, short-circuit/evaluation order and stdin coexistence. Strict UTF-8 validation is shared by input and arguments.

Internal helpers are not a stable embedding ABI. Integer parsing is implemented in [std:num](integer-parsing.en.md). Chronological success records remain follow-up work. [Native build](native-build.en.md) and [initial release](native-release.en.md) are implemented.

PR #182 merged Native support into master. ASM/Object tests cover allocation failures during startup, OS conversion, snapshot capture and string retrieval, including prior output and arguments-v1. The [SASHIMI object connection](native-encoder.en.md) does not change argument semantics.

## Saving and reading files and running subprocesses

[File I/O](file-io.en.md) reads UTF-8 text or bytes and creates new files in the specified directory. Existing files are protected. Windows and Linux checks cover the four executors, C, LLVM, QBE, Native and the WAT reference host. Native artifacts also record connection requirements.

[Subprocesses](subprocesses.en.md) return termination status, partial output and failures in `Outcome`. The [examples](../../examples/process_execution/README.en.md) show the caller continuing after a failed launch.
