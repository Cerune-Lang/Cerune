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

## What Cerune passes to Sashimi

Cerune includes the [Sashimi Rust library](https://github.com/Cerune-Lang/Sashimi/tree/7aaa7109445df4e8ffdd855e4a4d6f863f1b2a1e) in the compiler. On the first build, Cargo fetches the commit pinned in `Cargo.toml` and `Cargo.lock`. Generated executables run without a separate Sashimi installation.

```text
Cerune MIR → LIR → x86-64 instructions, data and labels
                                 ↓
                         Sashimi Program
                          ├─ Render ASM
                          └─ Write ELF or COFF
                              └─ Trace instructions back to source
```

Cerune selects the target OS APIs and calling convention. It emits instructions for [startup, functions, I/O, memory management and failure diagnostics](native-typed-runtime.en.md). Sashimi checks the instructions, assigns label positions and records references for the linker to resolve.

### Tracing an instruction to source

| Question | Where to look |
| --- | --- |
| What does the instruction look like? | `render_asm()` displays the same `Program` as assembly. |
| Which bytes encode it? | Positions returned by `assemble()` count from the start of the corresponding object section. One `OriginId` can map to several ranges or zero-length entries. |
| Which expression produced it? | Follow LIR, MIR, `NodeId`, `SourceId` and `Span` in `NativeProgram::origins()`. Compiler-generated instructions are also identifiable. |

The [Program API](https://github.com/Cerune-Lang/Sashimi/blob/7aaa7109445df4e8ffdd855e4a4d6f863f1b2a1e/docs/design/typed-program.en.md) arrived in [#5](https://github.com/Cerune-Lang/Sashimi/pull/5). Later changes added [fixed-width data](https://github.com/Cerune-Lang/Sashimi/pull/6), [terminated strings](https://github.com/Cerune-Lang/Sashimi/pull/7) and [indirect calls used for Windows file operations](https://github.com/Cerune-Lang/Sashimi/pull/9). Since [#16](https://github.com/Cerune-Lang/Sashimi/pull/16), the encoder uses binary search on sorted names to find symbol indices for relocations.

[#18](https://github.com/Cerune-Lang/Sashimi/pull/18) reduced temporary allocations for symbol tables. Since [#20](https://github.com/Cerune-Lang/Sashimi/pull/20) the encoder checks ELF64 row numbers and COFF table sizes for each format. The [Ribuné measurements](compiler-roadmap.en.md) keep every origin name.

For external `call`, `jmp` and `jcc` instructions, ELF uses PLT32 and ASM shows `@PLT`. The legacy text input used in comparison tests uses PC32 for external jumps.

### Standard streams and callbacks on Linux

For example, `flush();` emits two loads.

```asm
movq stdout@GOTPCREL(%rip), %rdi
movq 0(%rdi), %rdi
```

The first load obtains the address of the variable `stdout` from the Global Offset Table (GOT). The second reads the `FILE *` stored there for the next call to `fflush`. Both instructions point back to the same `flush();` statement. Call depth diagnostics read `stderr` the same way. For DB and TCP trace callbacks the first load already gives the function address to pass as an argument.

The [shared link test](../../tests/support/native_shared.rs) builds executables and shared objects from both the ASM and the Object of one program. On Linux x86-64 GNU a child process calls `dlopen` and invokes the existing `main`. The test compares output, diagnostics and exit status for success and call depth failure. The product of `build native` remains an executable.

To call a numeric function directly from C, use the [Native library Rust API](native-library.en.md) to select exports and a failure convention.

### Migration tests

[Connection tests](../../tests/support/sashimi_connection.rs) cover 135 examples from the migration across Windows and Linux, baseline MIR and SSA, and origins on and off. They compare complete objects and diagnostics against the [encoder saved at migration](../../tests/support/native_object_reference/README.en.md). For the three Linux examples with `flush();`, the comparison restores the single `stdout` load used at migration. The [origin and relocation tests](../../tests/native_program.rs) and shared link test check the current two instructions. [Porting Sashimi to Cerune](https://github.com/Cerune-Lang/Sashimi/issues/2) and stabilizing the public ABI remain future work.

## Encoding and relocations

- Instructions contain the required legacy prefixes, REX, ModR/M, SIB, displacements, and immediates. Register classes and widths, address scales, and immediate ranges are checked.
- Local branches use fixed 32-bit relative displacements. References within `.text` are resolved; displacements outside their representable range are rejected.
- Constants and strings occupy a read-only section. ELF uses PC32 for direct references to other sections, GOTPCREL for external symbol addresses and PLT32 for external calls. COFF uses REL32. Addends account for immediates following a displacement.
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
