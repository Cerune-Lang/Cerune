# Cerune compiler design

[日本語](architecture.ja.md)

The Cerune compiler resolves names, types and evaluation order in a common intermediate representation, Cerune IR (HIR). Every execution route starts from that representation. For example, you can trace an addition from the source expression through its resolved type to the instructions that perform it.

The [observability contract](observability.en.md) explains how to trace instructions and diagnostics back to the source. See [output formats and targets](targets.en.md) for the CPU and operating system requirements of each route.

| Status | Contents |
| --- | --- |
| Implemented | Direct execution of completed Cerune IR (HIR), bytecode VM, C/LLVM/QBE/WAT generation |
| Implemented | Non-SSA MIR types/lowering/validation, `emit-mir`, [independent execution](mir-executor.en.md), and [MIR→Native generation](native-mir.en.md) |
| Implemented | [Observation bundle](observation-bundle.en.md): sources, HIR, MIR, and annotated ASM from one compilation |
| Implemented | [SSA](mir-ssa.en.md) construction, direct execution, CLI/bundles, SSA→MIR/Native, and finite-fixture Lean verification |
| Implemented | x86-64 LIR lowering, display, saving, and structural validation; direct execution deferred ([design](lir-observation.en.md)) |
| Explicit option | Choose one SSA pass such as [constant folding](ssa-constant-folding.en.md), [copy elimination](ssa-copy-elimination.en.md), [constant propagation and branch simplification](ssa-sccp.en.md), or [loop-invariant code motion](ssa-licm.en.md). Original instructions remain available |
| Implemented | [Column computation](compute.en.md) compares a numeric function on CPU and GPU, including failure positions |
| Implemented | [`build native`](native-build.en.md) links the Cerune object with Clang. [`release native`](native-release.en.md) packages the executable and its requirements. |
| Implemented | `build ir` and `build vm` save instructions and sources as JSON. `run-image` loads and runs the file. `release ir` and `release vm` [package it for distribution](owned-routes.en.md#distribute-a-saved-program). |

## Principles

- Developers can inspect resolved names and types before execution or code generation.
- All routes share the language rules. The target CPU and operating system determine register use and calling conventions.
- Each emitter reads its target representation and preserves the resolved types and evaluation order.
- Developers select an optimization explicitly and can compare the instructions before and after it.
- The compiler assigns identifiers in a predictable order so that observations from the same inputs and settings can be compared.

Numeric conversions are explicit in the source. Use `emit-ir` to inspect the operation and destination type.

## Compiler architecture

The frontend resolves names and types, specializes generic functions, expands `enum` and `match`, and inserts ownership operations. The [IR executor](ir-executor.en.md) runs the resulting HIR statements and expressions directly. Other routes transform the same HIR for their own use.

```text
Source → Lexer and parser → AST → Name resolution, type checking and expansion
  └─ Cerune IR (HIR)                          emit-ir / run / run-ir
      ├─ MIR                                  emit-mir / run-mir
      │   ├─ SSA → execute or convert to MIR
      │   └─ x86-64 LIR → NativeProgram
      │                     ├─ Assembly       emit-asm
      │                     └─ Object file    emit-obj
      ├─ Bytecode                             emit-bytecode / run-vm
      └─ C / LLVM IR / QBE IL / WAT → external tools
```

Converting SSA back to MIR inserts copies for the values that each branch passes to its destination. The resulting MIR follows the usual path to x86-64 LIR. Use `emit-lir` or `observe --lir` to inspect [instruction selection](lir-observation.en.md).

The [native backend](../../src/codegen/x86_64.rs) builds a typed instruction sequence called `NativeProgram`. `emit-asm` writes the assembly text. `emit-obj` uses SASHIMI to encode the same instructions directly.

### Information preserved across stages

- **Types and evaluation order.** Each backend starts with type-checked HIR. It preserves argument order and the conditions for short-circuit evaluation when choosing instructions for its target.
- **Name resolution.** The compiler assigns an ID to each binding. A reference keeps the ID of its declaration even when an inner block introduces the same name.
- **Control flow.** HIR retains `if`, `while`, `for`, `break` and `continue`. For example, lowering a `for` loop to MIR or bytecode turns its initialization, condition, body and update into instructions with branches and a loop back to the condition.
- **Source locations.** An HIR `NodeId` identifies a statement or expression within a compilation. A `Span` identifies a range of source text. MIR blocks and instructions have their own IDs and retain links to the originating HIR.

On the Native route, Cerune handles instruction selection, calling conventions, runtime behavior and source mappings. A pinned version of [SASHIMI](native-encoder.en.md) encodes the instructions and writes ELF and COFF objects.

## Cerune IR

Cerune IR is the typed, backend-independent representation produced after parsing, semantic validation, and type resolution.

Every Cerune IR expression has a resolved concrete type:

```text
bool
i8
u8
i16
u16
i32
u32
i64
u64
f32
f64
string
named product types (including expanded sum types)
fixed and dynamic arrays
```

`infer` is resolved before Cerune IR is produced and therefore does not appear as a runtime or backend type.

The AST, semantic model, Cerune IR, and bytecode share `IntegerType`, with `I8`, `U8`, `I16`, `U16`, `I32`, `U32`, `I64`, and `U64` kinds exposing names, signedness, bit widths, and bounds. VM values retain their integer kind; instructions check type agreement and result ranges.

Unsuffixed floating-point literals are also resolved before backend lowering. A backend does not need to repeat contextual type inference.

Integer literals retain their decimal digits in lexer tokens and the AST. Semantic analysis checks the range against the expected integer type, and construction of Cerune IR converts the literal into a resolved value. This also permits `u64` literals above the maximum `i64` value.

The integer conversion spellings `i32(value)` and `convert<i32>(value)` resolve to the same `ConvertInteger`, with original spelling retained as `ConversionSyntax`. The destination does not retype the input, which is evaluated once. All pairs of the eight implemented integer types are supported. Out-of-range conversion is a distinct VM error from arithmetic overflow. Bytecode conversion instructions retain both integer kinds and source origin.

Explicit conversions involving floats resolve to `ConvertNumeric`. Shared `NumericType` distinguishes integer kinds, `f32`, and `f64`; Cerune IR and bytecode retain both source and destination types. Backend IR retains both in `NumericConversion`, so emitters do not infer input types again. Existing integer-only observation forms are unchanged.

Conversion succeeds only if it preserves the already evaluated input exactly. Range checks and round-trip comparisons detect lost fractional parts or precision. Backends such as C and LLVM check bounds before converting a floating-point value to an integer. Since the floating-point representation of `i64` maximum rounds up to 2^63, the upper bound is checked as strictly less than the exactly representable maximum-plus-one, not less than or equal to a rounded maximum.

Float width changes preserve infinity and zero signs and reject NaN. Conversion to integers rejects infinity, NaN, and negative zero. Same-type conversion returns the original value, including NaN payloads, unchanged. Lowering omits the execution operation in this case while retaining explicit conversion in Cerune IR and bytecode. These conversion rules do not prohibit rounding in ordinary floating-point arithmetic.

Current code generation backends store all eight integer kinds in 64-bit values. For `u64`, the high bit is part of the positive value: lowering selects unsigned comparison, division, and right shift. C uses `uint64_t`; other targets use 64-bit storage with unsigned instructions. Arithmetic and integer-to-integer conversion results of 8-, 16-, and 32-bit integers retain explicit `CheckIntegerRange` operations in backend IR. Float-to-integer range checks are part of `ConvertNumeric`. The existing overflow checks also apply to the underlying 64-bit arithmetic.

This implements numerical ranges and failure conditions, not packed 8-, 16-, or 32-bit storage or external ABI support. Arrays and products also use 64-bit locations, so memory use does not yet decrease. Keep the semantic type in Cerune IR distinct from the backend's chosen storage type.

Cerune IR deliberately does not attempt to be a universal machine IR or prematurely impose SSA form. It represents Cerune semantics closely enough to keep the frontend/backend boundary visible.

Cerune IR statements and expressions share one sequence of `NodeId` values. `emit-ir` renders them as `#0`, `#1`, and so on. IDs are allocated deterministically, with a parent before its children and in textual IR order, so the same Cerune version and input produce the same IDs.

A `NodeId` refers to an element within one compilation result. It is not stable across source edits or Cerune versions. Multiple IR elements with the same `Span` can still have different `NodeId` values. This distinction provides a foundation for recording how one expression is later split into multiple backend instructions without relying on source locations as identity.

Type names and suffixes resolve through `IntegerType::ALL`. C, LLVM, QBE, and WAT collect required range checks in an ordered set of integer kinds and emit each helper once. This reduces registration omissions when adding types and keeps artifact ordering deterministic.

## Backend lowering

### Short-circuit logical expressions

The AST and Cerune IR retain `&&` and `||` as `Logical`, separate from eager binary operations. The frontend checks that both operands are `bool` and resolves the condition for executing the right operand as Cerune semantics. A constant left operand that allows skipping does not bypass name resolution, type checking, or IR construction for the right operand.

Bytecode lowering uses a conditional jump consuming the left value and a jump to the merge point. The branch carries the logical expression's `NodeId` and the left operand's `Span`; right-operand instructions retain their own origins. A failure in an evaluated right operand therefore points to the failed operation, not merely the containing logical expression.

C uses short-circuit logical expressions, and WAT uses a Boolean-producing `if`. LLVM and QBE store the left result in compiler-generated storage, update it only in the right-operand branch, and load it after merging. Windows/Linux x86-64 lowers MIR temporaries and conditional blocks into LIR storage and branches. None moves right-operand evaluation outside its branch.

These transformations are observable in HIR, MIR, and artifacts, separately from execution traces.

### Remainder and bit operations

The AST and Cerune IR distinguish remainder, AND, OR, XOR, left/right shifts, and unary complement, retaining the original integer kind. Bytecode preserves typed instructions and the expression's `NodeId` and `Span`. The VM calculates left shifts in a wider integer before checking the original range, with separate errors for invalid shift counts and zero remainder divisors.

Code generation passes an integer-only `IntegerBinaryOp` and the original `IntegerType` into each backend IR's `IntegerBinary`. Unary `~` lowers to XOR with `-1` for signed types or the original type's maximum for unsigned types. Thus `~0u8` remains 255 even with 64-bit storage. Emitters do not reinterpret Cerune IR or repeat type inference.

C, LLVM, QBE, and WAT collect required operation/type pairs in an ordered set and emit each helper once. C uses per-expression local temporaries and the comma operator to sequence operands, without moving expressions outside short-circuit branches or loops. Windows/Linux x86-64 lowers to register operations and explicit checking branches.

Shift counts are checked against the original width first. Left shift then checks the permitted input bounds before shifting, avoiding lost bits that a result-only check could miss. C uses checked multiplication rather than shifting negative signed values. Signed right shift is also independent of accidental target behavior. Signed minimum `% -1` returns zero without overflowing a division instruction.

### Target-specific lowering

Native lowers MIR into x86-64 LIR; other code generation backends lower HIR into their own Rust representations.

An expression represented as one integer operation in Cerune IR may become the operation plus an overflow check during backend lowering. The check is not left to accidental behavior in an external tool. Backend IR retains it as a checked integer operation or an explicit trap condition. The generated artifact exposes the target-appropriate result, such as a helper call, an overflow-flag branch, or `unreachable`.

The current output routes and implementation boundaries are:

| Output route | Backend-internal representation | Emitted artifact |
| --- | --- | --- |
| C | C IR | `.c` |
| LLVM | LLVM IR representation | `.ll` |
| QBE | QBE IL | `.ssa` |
| WebAssembly | WAT-oriented instruction IR | `.wat` |
| Direct x86-64 Windows/Linux assembly | MIR → x86-64 LIR → SASHIMI typed Program | `.s` |
| Native object | instruction encoding, relocations and ELF/COFF from the same typed Program as ASM | `.o` / `.obj` |
| Cerune bytecode | `BytecodeProgram` | `.cebc` |

Backend IR is allowed to encode decisions that do not belong in Cerune IR.

Examples include:

- LLVM/QBE temporary values and backend instructions;
- WAT stack-machine instructions and locals;
- C-specific types and print formats;
- x86-64 stack slots, frame size, constants, registers, and ABI operations;
- bytecode slots and VM instructions.

These representations are not currently public serialization formats and are not part of the stable CLI contract.

### Source locations and bytecode instruction provenance

Cerune IR statements and expressions retain their corresponding UTF-8 byte ranges in the source. A range includes its start and excludes its end. Line and column numbers are derived from this range when displayed.

Each bytecode instruction stores one of the following origins separately from the instruction itself:

- `Source { node_id, span }`: the instruction was lowered from a Cerune IR statement or expression;
- `Synthetic`: the compiler generated the instruction without a directly corresponding source range.

`Synthetic` does not mean that provenance was lost. It explicitly identifies compiler-generated instructions.

The `node_id` identifies the Cerune IR element that produced an instruction. When one IR element lowers into several instructions, those instructions may share the same `node_id`. The `span` is the focused source range used for diagnostics and does not have to cover the whole IR element. For example, bounds checks produced by a nested array-element assignment share the assignment statement's `node_id` while retaining a different index `span` for each check.

The VM reports an execution error using its bytecode instruction index. `run_vm` resolves that instruction's origin and associates the Cerune IR `NodeId` and, when available, a source location with the execution error. This provenance is currently an internal representation and is not included in the `emit-bytecode` text format.

## Inspecting intermediate representations and generated artifacts

Use an `emit-*` command to inspect how a source expression becomes instructions at a particular stage. Use [`observe`](observation-bundle.en.md) to save several stages from one compilation.

| Command | What the output shows |
| --- | --- |
| `emit-ir <file>` | Name resolution, expression types and numeric conversions in HIR |
| `emit-mir <file>` | Evaluation order through MIR blocks, branches, temporaries and ownership operations |
| `emit-mir <file> --ssa` | The `original-mir` and `ssa` sections for comparing value definitions and uses |
| `emit-lir <file> --target <triple>` | Target-specific instruction selection in [x86-64 LIR](lir-observation.en.md) |
| `emit-bytecode <file>` | A readable listing of VM instructions |

[Output routes and targets](targets.en.md) lists the formats and target requirements for C, LLVM IR, QBE IL, WAT, assembly and object files. The [CLI reference](../reference/cli.en.md) includes output options and examples.

### Saving programs for execution

The text listings show instructions and their origins. To save instructions for later execution, create an image with [`build ir` or `build vm`](owned-routes.en.md) and load it with `run-image`. Each image format defines the supported language features and the checks applied when loading.

## Code generation

Cerune avoids unobservable, implicit source-level optimization rather than optimization itself.

Backend lowering may perform advanced transformations as well as the mechanical transformations required by its target representation. If a transformation removes structure that is useful to observe, it must be treated as an explicit, observable pass.

Examples of legitimate backend lowering include:

- selecting typed LLVM or QBE instructions;
- converting a Cerune expression into WebAssembly stack instructions;
- mapping Cerune values to C types and expressions;
- allocating Direct ASM stack slots and materializing constants;
- lowering Cerune operations into bytecode instructions.

Use `--ssa --pass ssa-const-fold-v1` to select constant folding. Inspect the original instructions and their replacements with `observe`.

## Selecting code generators

[One list](../../src/backend_cli.rs) supplies `cerune backends`, the individual `emit-*` commands and `observe --emit`. Cerune IR carries resolved names, types, evaluation order, stop conditions and expression origins. Each generator selects an ABI, format and runtime helpers. For example, when printing the same string, QBE IL for Windows sets stdout to binary mode.

| Approach | When to use it |
| --- | --- |
| Built-in list | Check availability before opening the source. Test the command and observation bundle whenever a name is added. |
| Cargo features | The default build includes every generator. Use `cargo build --locked --no-default-features` to omit QBE generation and `--features backend-qbe` to restore it. |
| Dedicated crate, under consideration | If a generator needs independent distribution or dependencies, check IR and diagnostic compatibility first. Today the modules share types directly. |

A build without QBE retains Rust entry points and target names. A request for QBE explains how to enable it, even in a mixed bundle, before creating output. [Inventory tests](../../tests/observation_bundle/backends.rs) check that listing generators starts no tools. [Output tests](../../tests/observation_cli.rs) use the same expectations for the shared outputs in both builds. Releases and full route comparisons use the default build.

## Tool responsibilities

### Cerune

Cerune owns compiler transformation and emission:

```text
Parse
  ↓
Resolve
  ↓
Cerune IR
  ↓
Lower
  ↓
Backend IR
  ↓
Emit
```

Cerune defines and produces the observable compiler artifacts.

### Tint*

Tint* is a visual development and inspection environment for Cerune.

It should consume Cerune's public CLI observations rather than duplicate compiler semantics. Its role is to make source and generated representations easy to inspect and compare interactively.

### Whitebase

[Whitebase](https://github.com/Hokutaka/Whitebase) checks the results of each route on the same inputs before timing it. Cargo pins the Cerune commit. The adapters prepare a function through Cerune’s public Rust API.

```text
add(lhs: f64, rhs: f64)
  ├─  8 routes    HIR, MIR, original SSA, four SSA passes applied individually, VM
  ├─  4 routes    C, LLVM, QBE, WAT
  └─ 24 routes    six inputs × register reuse on or off × ASM or Object

Check all 64 result bits on four pairs → repeat the prepared call with fixed arguments
```

The [addition test](https://github.com/Hokutaka/Whitebase/blob/52a3777bf235fb1a8da2bd91edc2cf2dcf290ca7/docs/Layer/Cerune-Integration.en.md) compares Rust with the VM, then the VM with every route. For example, `-0.0 + -0.0` checks the sign bit of zero. A missing or duplicate route, a failed call or a mismatch stops the test before timing. The runner times calls after compilation and linking and reports any routes it could not measure.

The [saved function checks](https://github.com/Hokutaka/Whitebase/blob/52a3777bf235fb1a8da2bd91edc2cf2dcf290ca7/crates/compute/whitebase-runner/examples/cerune_routes.rs) also prepare the first eight routes from IR and VM images. They verify the parameter and return types, call depth limit, result bits and empty output. Reloading uses the same executors, so the timing table still contains 36 rows.

The 24 routes that test [register reuse](native-encoder.en.md) take MIR, original SSA or SSA with one of the four passes applied.

| Question | Timed work | Example |
| --- | --- | --- |
| What does one host call cost? | Pass arguments, run a prepared function and receive its result | Whitebase’s `cerune_routes` |
| How long does a loop in Cerune take? | Computation between two `std:time` readings | [10,000 additions](../../experiments/timing/README.en.md) |
| How long does compilation take? | CLI startup through completed output | [Two builds on the same source](compiler-roadmap.en.md) |

Cerune regression tests also compare the stop reason, source location and output before a stop. Programs that read a clock can replay the [same samples](standard-modules.en.md) on each route. Use a live clock to measure speed. Record the commit, target, [external tools](targets.en.md), optimizations and trace settings with the results.

## Reproducibility

Observation artifacts are most useful when they can be compared directly.

For the same Cerune version, source input, output route, target, target features, and explicit options, Cerune should produce deterministic textual observations whenever practical.

Cerune-generated observations should therefore avoid incidental values such as timestamps, random identifiers, or environment-dependent metadata unless such data is itself the subject of an experiment.

External toolchain output is outside this guarantee and should be recorded by the consumer, such as Whitebase.

## Non-goals and future work

The current design intentionally does not require:

- a public serialization format for backend-specific Rust IR;
- another observation API redefining semantics alongside individual emits and bundles;
- mandatory SSA across backends (`run-mir` and Native generation offer `--ssa`)
- implicit optimization;
- managing external tools that consume C, LLVM, QBE or WAT output

Possible future work includes:

- applying a sequence of optimizations and recording the instructions and source locations at each step
- optional backend-IR inspection when a concrete use case requires it;
- including more generated representations and link results in observation bundles

Those features should be added only when they preserve the central rule:

> Cerune should make transformations easier to observe and easier to explain.
