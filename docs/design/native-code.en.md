# Tracing assembly through machine code

[日本語](native-code.ja.md)

## Language semantics and runtime targets

Direct Linux x86-64 assembly supports all eight integer kinds including u64, f32/f64, booleans, strings, arrays, products, functions, control flow, and exact conversions. It shares instruction representation and arithmetic with Windows in `codegen::x86_64`. Targets select calling conventions, output, sections, and stack allocation.

`emit-asm` accepts `--target x86_64-unknown-linux-gnu` and `--target x86_64-pc-windows-msvc`. Omission retains the fixed Windows default. The host OS never selects the output target.

SysV allocates integer and floating-point argument registers separately and passes the XMM argument count in AL for variadic printf calls. Windows uses positional registers, shadow space, and `__chkstk` when needed. Linux also touches each page during large stack allocations. Products and arrays retain independent value copies. Aggregate result storage is passed in RAX under Cerune's internal convention; external C ABI compatibility is not guaranteed.

Strings are immutable length-prefixed values, with static literal data and dynamically owned concatenation results. Linux passes byte values to putchar; Windows enables binary stdout first. Japanese, NUL, CR, and LF survive without normalization.

## Observation stages

```text
Cerune source → Cerune IR (HIR) → MIR → x86-64 LIR
                                       ↓
                           assembly with source origins
                                       ↓ Cerune encoder or explicit external assembler
                           ELF/COFF object, bytes, relocations
                                       ↓ explicit external linker
                           executable machine code → comparison
```

Machine artifacts reuse the same assembly rather than reimplementing language semantics. Select the [Cerune encoder](native-encoder.en.md) for encoding and object generation with `--encoder cerune`, or keep the default `--encoder external`. Linking uses an explicitly selected external tool. The `emit-*` commands still return artifacts; only the explicitly invoked script starts external tools.

`--annotate-origins` adds `# cerune-asm-origins v1`, `# cerune-origin: #N bytes start..end`, and `cerune_origin_nN_...` labels. Lowering retains NodeId and UTF-8 byte ranges. Constants, helpers, and startup are synthetic. Object symbols connect disassembly offsets to IR expressions. Removing annotations and origin labels restores ordinary assembly text. Observation exposes no memory mutation interface.

## Commands

On Linux with Rust, Node, cc, and objdump:

```sh
cargo build
node scripts/observe-native.cjs --source examples/native_values.ceru --target x86_64-unknown-linux-gnu --cerune target/debug/cerune --cc cc --objdump objdump --output-dir target/native-demo-linux --run
```

On Windows with Rust, Node, Clang, MSVC CRT/linker, and llvm-objdump:

```powershell
cargo build
node scripts/observe-native.cjs --source examples/native_values.ceru --target x86_64-pc-windows-msvc --cerune target/debug/cerune.exe --cc clang --objdump llvm-objdump --output-dir target/native-demo-windows --run
```

WSL users setting `CARGO_TARGET_DIR=target/unix` should select `--cerune target/unix/debug/cerune`. The output directory must be new and its parent must exist. Existing artifacts are never overwritten. Omit `--run` to generate and inspect without execution. Execution requires a matching host and explicit target. The script checks the assembler's object format too.

To investigate a slow run, set `CERUNE_TEST_TRACE=1` before running the command above. Standard error shows each stage as it starts and the elapsed time when it ends. For example, `start link` without a matching `end link` means the script is waiting for the linker. Each command has a 30-second deadline. The [module observation test](../../tests/source_files.rs) allows 90 seconds per encoder for the complete sequence from version checks through final source verification.

| Artifact | Contents |
| --- | --- |
| `source.ceru` / `program.ceir` | input, types, expressions, NodeIds |
| `program.s` | target-specific assembly with origins |
| `program.o` / `program.obj` | instruction bytes and unresolved relocations |
| `object.txt` / `text.txt` | sections, symbols, relocations, disassembly, and .text bytes |
| `program` / `program.exe`, `executable.txt` | linked executable and disassembly |
| `vm.stdout` / `native.stdout`, corresponding stderr | outputs captured by `--run` |
| `manifest.json` | schema, target, tool versions, arguments, stage outcomes, artifact SHA-256 hashes |

Object locations are section offsets; executable locations are link-time addresses, not runtime ASLR addresses. A linker may discard local origin symbols. Object-stage correspondence is retained even when names disappear from the executable. Whole-binary identity is not guaranteed across tool versions, formats, and linking environments.

## Success versus expected termination

Ordinary execution requires successful VM/native exits, empty stderr, and matching stdout. String output is byte-exact. Existing Windows numeric-only CRT output uses explicitly recorded CRLF-to-LF comparison.

`--run --expect-trap` requires matching VM/native `runtime-v1` records (reason, NodeId, byte range), matching prior stdout, and native SIGILL/Windows fast-fail termination. Successful execution, access violations, startup failures, and timeouts do not pass. Manifest outcomes distinguish `output-matched`, `expected-failure-confirmed`, `generated-not-executed`, and `failed`; `runtimeFailure` stores the matched record. See the [common diagnostic contract](runtime-diagnostics.en.md). Each tool has a 30-second timeout.

C checks emit `runtime-v1` to stderr; tests compare reasons, source locations, and prior output with the VM. Windows abort and unrelated fast-fail conditions can share an exit code, so the code alone is insufficient. See Microsoft's [abort](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/abort) and [fast-fail](https://learn.microsoft.com/en-us/cpp/intrinsics/fastfail) specifications. QBE requires SIGABRT, LLVM illegal-instruction termination, and WAT unreachable, alongside the same common records.

`cargo test --test native_assembly` checks every example, string/u64 boundaries, mixed arguments exceeding the register banks, large frames, copies, origins, and expected termination. Machine artifact tests require Node, a C driver, and objdump. Configure `CERUNE_TEST_NODE`, `CERUNE_TEST_CC` on Linux, `CERUNE_TEST_ASM_CLANG` on Windows, and `CERUNE_TEST_OBJDUMP`. CI requires execution on both operating systems.
