# Inspect LIR instructions and their origins

[日本語](lir-observation.ja.md)

Save or display the x86-64 LIR used by Native code generation. Follow each instruction to its source expression and check the instructions and their origins before emitting assembly or an object file. Tracked in [#123](https://github.com/Cerune-Lang/Cerune/issues/123).

## Implemented scope

Text output and code generation consume the same `Module`. Save both the baseline and SSA-derived instructions to compare them.

| Operation | Input and result |
| --- | --- |
| `emit-lir <file> --target <triple> [-o <file>]` | HIR→MIR→LIR observation text |
| `emit-lir <file> --ssa --target <triple>` | HIR→original MIR→SSA→MIR with copies→LIR observation text |
| `observe <file> --lir --target <triple> -o <new-directory>` | Adds baseline LIR to the existing bundle, using schema v4 |
| `observe <file> --ssa --lir --target <triple> -o <new-directory>` | Adds both baseline and SSA-derived LIR, using schema v4 |
| `observe <file> --object --target <triple> -o <new-directory>` | [Saves LIR with instructions, object, object map and origins](observation-bundle.en.md) (v10) |
| `x86_64::lir::validate(&module)` | Validates an internal snapshot |
| `x86_64::lir::emit(&module)` | Validates and emits observation text |
| `emit_asm_from_lir` / `emit_object_from_lir` | Validates and generates ASM / self-encoded objects from that Module |

An explicit Windows/Linux x86-64 target is required; it is never inferred from the host. Existing heap-budget options apply. MIR→LIR lowering also validates its result. The low-level `x86_64::emit` API also validates and returns `Result<String, Diagnostic>`, changed from its previous String return type.

The text header is `cerune-lir-observation-v1`. It records target, heap budgets, runtime flags, strings with UTF-8 byte lengths, floating-point constant bits, function IDs/names/frame sizes, instruction indices/operands, SourceId/NodeId/Span, and MIR blocks/instructions/derivation reasons. Instructions, operands, and provenance use Debug notation of internal Rust types. Output is deterministic for the same compiler and snapshot, without timestamps or environment data. This is not stable serialization, a loading format, or a distribution Image; internal type changes may change its presentation.

Resolved type declarations are retained from MIR. Alongside type/field IDs, names, field types, and enum declaration order, observation shows each field's slot and downward byte displacement from its aggregate base. LIR does not recreate type semantics or enum tags.

ProcessRun retains the evaluated request and entire result stack positions, request/result type IDs, and origins. It is observable from baseline MIR and SSA-derived MIR. [Native ASM/direct Object generation](subprocess-native.en.md) is implemented, with validated types/storage positions and original request/diagnostic origins.

Instruction indices are local to each function and match the LIR indices in ASM `cerune-mir` annotations. One LIR instruction may expand into several ASM instructions. ABI preparation without a MIR counterpart has `mir: None`; operations without direct source provenance use `Synthetic`. Zero-width values retain `ObserveOnly` without emitting machine bytes.

## Checks and limits

Validation catches malformed internal snapshots early.

| Area | Checks |
| --- | --- |
| Provenance | Instruction and both provenance-array lengths; source origin agrees with MIR provenance |
| `i64` arithmetic | Overflow checks and division setup occur in order and share the source and MIR origins of the operation. |
| Functions/branches | Function ID/index agreement, callees, duplicate/referenced block labels, duplicate expansion label IDs |
| Types | Type/field IDs and indices, references, duplicate enum names, inline cycles and slot-count overflow |
| Subprocess | Full request/result slot extents and non-overlap, type IDs, source origins, string/array runtime settings |
| Constants | String indices and distinct f32/f64 constant IDs |
| Frames | 16-byte alignment, signed 32-bit displacement range, downward 8-byte slots |
| Stack operands | Scalar/aggregate/fixed-array extents, arithmetic overflow, overlap with outgoing arguments |
| ABI | Target-specific incoming register indices and stack alignment/shadow space/displacement |
| Runtime | Required string/array/write settings, write kinds, SysV output instruction target |

This does not prove initialization, pointer validity, ownership lifetimes, full callee type/arity agreement, existence of provenance IDs in the original MIR, or semantic correctness of ASM expansion, encoding, and the real ABI. Original MIR and source contents are not duplicated inside LIR; validating actual provenance references and UTF-8 spans requires other bundle stages. This is not a safe loader for untrusted executable input.

## Integer operations and stop locations

If the right side of `n = n + 1;` overflows, both the operation and its check lead back to the same expression. [LIR validation](../../src/codegen/x86_64/lir.rs) requires the instructions in each row to occur consecutively with matching origins.

```text
Add, subtract, multiply   I64Binary(Add / Subtract / Multiply) → TrapIfOverflow
Negate                    NegI64 → TrapIfOverflow
Divide                    TrapIfInvalidI64Division → SignExtendRax → DivideRaxByRcx
```

Inserting another calculation after addition can change the flag the check reads. Division first checks for a zero divisor and the minimum integer divided by −1. [Regression tests](../../tests/lir_observation.rs) cover missing checks, incorrect order and mismatched origins. [The Lean proofs](../../experiments/lean/CheckedI64.lean) cover all five operations above. They check values and stop conditions for every 64-bit input, including the two distinct division failures.

## Looking up floating-point constants

`LoadF32Constant(7)` reads constant 7 of type `f32`. If only an `f64` with that number exists, validation stops with `missing f32 constant`. The [test](../../tests/lir_observation.rs) changes the order of the constants and checks loads in a function and at top level.

```text
Pool           Check for duplicates        Validate instructions
 f32 #7    ──→        (32, 7)     ←── LoadF32Constant(7)
 f64 #7    ──→        (64, 7)     ←── LoadF64Constant(7)
```

Scanning the pool for each load takes roughly four times as many comparisons when the number of constants and loads both double. Every function now uses the index built during duplicate detection. Each load looks up one pair of width and ID.

### Example measurement

For each N, the input declares `weights: [f64; N] = [0.25, 1.25, …];` using the literal value of `i + 0.25` at positions 0 through N−1 and prints the last element. On Windows x64 (Ryzen 9 5950X, Rust 1.98.0, Release), we timed `cerune emit-lir weights.ceru --target x86_64-pc-windows-msvc` from launch to exit, redirecting stdout to a file. The two builds alternated first place in each pair. Each value is the median of ten measurements after three warm-ups per build.

| Constants | [8bed9a53](https://github.com/Cerune-Lang/Cerune/commit/8bed9a53834e8ee5c5c79f8f0d0813dc5e9d7110) | Reuse index |
| ---: | ---: | ---: |
| 32 | 17.70 ms | 18.20 ms |
| 2,048 | 45.02 ms | 41.24 ms |
| 8,192 | 179.56 ms | 129.37 ms |

We checked the SHA-256 of every output. With 32 constants the difference fell within run-to-run variation. The larger inputs benefited from reuse.

## Comparison example

[Seven arguments and an aggregate return](../../examples/ir_stages/lir_layout.ceru) prints `6`, `22`, and `LIR → ASM`. Inspect register/stack arguments, aggregate return storage, and source provenance with these commands.

```sh
cargo run --quiet -- run examples/ir_stages/lir_layout.ceru
cargo run --quiet -- emit-lir examples/ir_stages/lir_layout.ceru --target x86_64-pc-windows-msvc
cargo run --quiet -- emit-lir examples/ir_stages/lir_layout.ceru --target x86_64-unknown-linux-gnu
cargo run --quiet -- observe examples/ir_stages/lir_layout.ceru --ssa --lir --target x86_64-unknown-linux-gnu -o target/lir-observation
```

For seven integer arguments, Windows places the fifth onward on the stack; SysV places the seventh there. Cerune's internal convention passes an aggregate return pointer in RAX. This example does not declare a public C ABI.

Tests cover structural validity and determinism for every runnable example, both targets, baseline and SSA paths, plus ASM identity from the same LIR. They also check malformed snapshots, preservation of old bundle artifacts, and CLI equivalence. [Native MIR tests](../../tests/native_mir.rs) and [SSA Native tests](../../tests/ssa_native.rs) compare output, intentional failures, prior output, and provenance. Actual Windows/Linux execution belongs to tests on each OS.

## Decision on direct LIR execution

**Defer it for now. Observation and validation provide the stopping point before returning to language features.**

Direct execution would need independent models for integer/XMM registers, stack frames, pointers and memory, internal call ABI, and runtime helper operations. Delegating back to the MIR executor would not validate LIR. Current LIR includes pseudo-instructions for checks, arrays, and strings; the ASM emitter expands prologues and runtime details. A matching LIR Executor would not establish correctness of ASM expansion, self-encoding, object relocations, external linking, or the real OS ABI.

An independent executor could compare targets without hardware and localize MIR→LIR differences. Existing independent MIR/SSA evaluation and Native execution comparisons currently cover the concrete needs; no specific remaining gap justifies maintaining another machine/runtime model. Reconsider if an LIR-specific failure cannot be localized through current comparisons, or when designing a representation closer to machine instructions.

Typed machine IR, a general emulator, JIT, and a self-hosted linker are separate work. A LIR Executor or optimization completion is not a prerequisite for `array_repeat`, standard I/O, or build/release.
