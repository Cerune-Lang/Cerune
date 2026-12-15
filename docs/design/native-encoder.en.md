# Cerune's x86-64 encoder

[日本語](native-encoder.ja.md)

## Scope

`emit-obj` uses pinned SASHIMI in the same process to encode x86-64 instructions and write Linux ELF64 or Windows COFF objects. It does not require an external assembler or launch a JIT or executable. Linking remains the responsibility of an explicitly selected external linker.

```text
HIR → MIR (optionally through explicit SSA) → x86-64 LIR → typed Program
                                                          ├→ render ASM → emit-asm → external assembler
                                                          └→ direct encoding → emit-obj → ELF/COFF
```

Language semantics and instruction selection remain shared with existing routes. Cerune constructs typed Opcode, Operand, Symbol, Section, data and alignment entries, and passes Program to SASHIMI. Object generation does not pass through ASM text. Type inference, failure checks, evaluation order and copy rules are not reimplemented; no arbitrary-ASM input command is added.

The encoder covers the forms needed by all current language features: eight integer kinds, f32/f64, booleans, strings, arrays, products, functions, and control flow. General x86-64 assembly, AVX, short-branch optimization, and an internal linker are outside its scope. Newly generated unsupported instruction forms produce diagnostics; there is no automatic external-assembler fallback.

## Reuse a register immediately after a store

A write to a stack slot sometimes precedes a read of the same width into the same register. In this pair, the first instruction already leaves the desired value in `rax`.

```text
mov [rbp - 8], rax    →    mov [rbp - 8], rax
mov rax, [rbp - 8]         (keep the origin of the read)
```

Select `build_program_with_register_reuse` in Rust to apply this rule to validated LIR for both assembly and object output. It covers the 64 bits of `rax` and the low 32 or 64 bits of `xmm0`. Any intervening instruction, including a label or call, preserves the load. Use `build_program_for_execution` for the default instruction sequence.

`NativeProgram::reused_loads()` returns `None` by default. When enabled, each record identifies the slot, register and indices of the store and load in `origins()`. Both original instruction numbers and source locations remain available. The omitted load retains a zero-byte marker.

### Compare the two listings

```sh
cerune observe experiments/timing/registers.ceru --target x86_64-unknown-linux-gnu --reuse-registers -o target/register-steps
cerune emit-asm experiments/timing/registers.ceru --target x86_64-unknown-linux-gnu --reuse-registers --annotate-origins -o reuse.s
cerune emit-obj experiments/timing/registers.ceru --target x86_64-unknown-linux-gnu --reuse-registers -o reuse.o
```

1. Open `target/register-steps/program.origins.s` and `program.reused.origins.s`. Both use the same LIR.
2. In `program.reused.json`, each entry in `reused_loads` identifies the register, bit width and stack offset. Both `store` and `load` give the function-local LIR index and the corresponding MIR instruction and source location. Missing origins, for example on synthetic code, appear as `null`.
3. With `--ssa`, compare against `program.ssa.origins.s`. If you also select a pass such as `--pass ssa-licm-v1`, compare against the listing for that pass, here `program.hoisted.origins.s`.

`emit-asm` and `emit-obj` can also take `--with-trace`. The `build native` command keeps the default instruction selection.

### Measuring the change

[This loop](../../experiments/timing/registers.ceru) adds integers and floats ten million times. The [example](../../experiments/timing/registers.rs) writes `source.lir`, both pairs of `.s` and `.o` files and the record `reused.txt` to a new directory. Only pass files you generated yourself to the [timing script](../../experiments/timing/registers.py). On Windows use `x86_64-pc-windows-msvc` and `clang.exe`.

```sh
cargo run --locked --example register_reloads -- x86_64-unknown-linux-gnu experiments/timing/registers.ceru target/registers
python3 experiments/timing/registers.py target/registers --clang clang-18
```

Medians on a Ryzen 9 5950X over 12 runs per version after two warm-ups each. Alternate the order on each round. Link before timing, then measure from launch through output capture and exit. Each run checks all three lines, empty stderr and exit status zero. This example saves 18 static loads on each target.

| System and input | Default (ms) | Reuse (ms) |
| --- | ---: | ---: |
| Windows x64, COFF | 114.642 | 90.227 |
| Windows x64, ASM | 114.977 | 90.933 |
| Linux x64 (WSL 2), ELF | 99.352 | 74.910 |
| Linux x64 (WSL 2), ASM | 100.136 | 74.965 |

## SASHIMI connection (2026-10-23)

Object generation now calls the [SASHIMI](https://github.com/Cerune-Lang/SASHIMI/tree/06b9737451d9492e59d498f5b1d290461dc12e43) Rust library. Cargo.toml pins the full commit, and Cargo.lock records it. A neighboring SASHIMI clone is for development/review; building Cerune has no local path dependency. The initial build needs dependency sources, but generated executables require no separate SASHIMI process or dynamic library.

| Owner | Responsibility |
| --- | --- |
| Cerune | MIR→LIR, instruction selection, ABI, startup/runtime, origin labels, CLI/observation bundles, and linked language-behavior tests |
| SASHIMI | Typed Program validation, ASM rendering, encoding, symbol resolution, relocations, ELF64/COFF and position mappings |
| Adapter | Explicit Target, OriginId-to-Cerune mappings and source Spans for encoding diagnostics |

[SASHIMI PR #5](https://github.com/Cerune-Lang/SASHIMI/pull/5) implements ASM, Object and OriginId provenance mappings from one typed Program. [SASHIMI PR #6](https://github.com/Cerune-Lang/SASHIMI/pull/6) adds Data32/Data64; [#7](https://github.com/Cerune-Lang/SASHIMI/pull/7) adds readable terminated strings. Cerune now pins [#9 indirect calls](https://github.com/Cerune-Lang/SASHIMI/pull/9), used by Windows file connections, and verifies compatibility with the existing route. OS API and ABI selection remain Cerune responsibilities. Production now uses [whole-program typed construction](native-typed-runtime.en.md), including startup, function ABI, input, arguments, output, flush, allocation bookkeeping, all LIR operations and failure diagnostics. Internal/external symbols are explicit; ASM and Object share Program. A stable public ABI remains separate future work.

The [old encoder](../../tests/support/native_object_reference/README.en.md) is a frozen test-only migration reference, excluded from production builds and not a place to add features. [Connection tests](../../tests/support/sashimi_connection.rs) compare complete objects and diagnostics against it, using the frozen list of 135 runnable examples at migration completion, both targets, baseline MIR/SSA and origins on/off. Equivalence demonstrates preservation during the switch, not absence of shared defects. Retain external-assembler comparisons, independent expectations and linked execution tests.

SASHIMI maps OriginId to multiple ranges, zero-byte operations and synthetic instructions. Positions are object section offsets, distinct from linked addresses. Cerune `NativeProgram::origins()` retains NodeId/SourceId/Span and MIR/LIR identity. `assemble()` returns Object and position mappings; `render_asm()` displays the same Program. [Porting SASHIMI to Cerune](https://github.com/Cerune-Lang/SASHIMI/issues/2) is a separate stage.

See the [SASHIMI Program API](https://github.com/Cerune-Lang/SASHIMI/blob/06b9737451d9492e59d498f5b1d290461dc12e43/docs/design/typed-program.en.md) for contracts and examples. The new API uses ELF PLT32 for external call/jmp/jcc, renders @PLT in assembly, and compares ASM/Object execution on Windows/Linux. The legacy text API retains PC32 external jumps for compatibility. Current Cerune output and failure-injection objects use ABI-compliant calls.

## Encoding and relocations

- Instructions contain the required legacy prefixes, REX, ModR/M, SIB, displacements, and immediates. Register classes and widths, address scales, and immediate ranges are checked.
- Local branches use fixed 32-bit relative displacements. References within `.text` are resolved; displacements outside their representable range are rejected.
- Constants and strings occupy a read-only section. ELF uses PC32 for RIP-relative data and PLT32 for external calls; COFF uses REL32. Addends account for immediates following a displacement.
- Dynamic string management state occupies non-executable writable `.data`; static strings remain read-only.
- ELF includes an empty `.note.GNU-stack` and does not request executable stack memory. COFF timestamps are fixed at zero. Symbol and section ordering is deterministic.
- COFF supports up to 65,535 relocations. Positions, values, and displacements are not silently truncated into narrower fields.

Cerune may use longer immediate/branch forms and single-byte NOP alignment. Instruction bytes and addresses can differ from external assemblers. Comparisons establish language behavior and execution results. Identical input, target, and options produce identical Cerune objects.

`--annotate-origins` retains source-origin labels as symbols. It does not change `.text`, constant/string data, or relocation meaning. The symbol table itself changes. Generated objects are observations, not interfaces for external mutation of compiler state.

## Commands

Both `--target` and `-o` are required so binary objects are never implicitly printed to a terminal. Output is a relocatable object, not an executable.

```powershell
cargo build
target/debug/cerune.exe emit-obj examples/packet_counter.ceru --target x86_64-pc-windows-msvc --annotate-origins -o target/packet.obj
clang target/packet.obj -o target/packet.exe
target/packet.exe
```

```sh
cargo build
target/debug/cerune emit-obj examples/packet_counter.ceru --target x86_64-unknown-linux-gnu --annotate-origins -o target/packet.o
cc target/packet.o -o target/packet
target/packet
```

With `CARGO_TARGET_DIR=target/unix` in WSL, use `target/unix/debug/cerune`. Encoding can target either OS from either host. Execution and linked libraries must match the chosen target.

Select `--encoder cerune` in the observation script; the existing `external` default remains available for comparison.

```powershell
node scripts/observe-native.cjs --source examples/packet_counter.ceru --target x86_64-pc-windows-msvc --cerune target/debug/cerune.exe --cc clang --objdump llvm-objdump --output-dir target/packet-own-windows --encoder cerune --run
```

`manifest.json` records `encoder: cerune` and an `encode-object` stage. The C driver performs linking only. IR, corresponding ASM, the Cerune object, disassembly, and VM output comparison are saved through the [native observation workflow](native-code.en.md).

## Validation

All examples, u64/string boundaries, and large aggregate arguments and returns are linked and executed on Windows/Linux against the VM and external-assembler path. Expected illegal-instruction traps are checked for both encoders. Lower-level tests cover REX/SIB, displacement boundaries, SSE2, local branches, and RIP-relative addends. Instruction-byte expectations were cross-checked with the independent LLVM assembler. CLI tests clear PATH to verify object generation requires no external tools.

References: [Intel instruction manuals](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html), [Microsoft PE/COFF specification](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format), [ELF64 format](https://uclibc.org/docs/elf-64-gen.pdf), and [x86-64 psABI](https://gitlab.com/x86-psABIs/x86-64-ABI).
