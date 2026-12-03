# Execution routes and build / release responsibilities

[日本語](owned-routes.ja.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## Decision and status

IR, VM, and Native are the three routes for which Cerune defines completed artifacts and execution contracts.
`build` constructs an artifact usable by its route; `release` prepares it for distribution.
Neither operation selects an execution strategy or enables implicit optimization.

Current commands include `run` / `run-ir`, `run-mir`, `run-vm`, `emit-*`, and [`observe` for observation bundles](observation-bundle.en.md).
**[Native build](native-build.en.md) and [Native release](native-release.en.md) are implemented. IR/VM build/release, loading distributed Images, and the Lean backend remain unimplemented.**
Dashed edges below are plans; language-feature coverage is tracked separately.
Dynamic arrays support IR/MIR/VM/C/LLVM/QBE/WAT, Windows/Linux ASM, and self-encoded objects. MIR generation and independent execution in the [stage design](ir-stages.en.md) are implemented; this does not establish another build/release distribution route.

## Issue #81 proposals versus current behavior

The following records responsibilities and the implementation status of each operation.

| Operation | Role and status |
| --- | --- |
| `run`/`run-ir`, `run-mir` (including `--ssa`), `run-vm` | Implemented; independent executors evaluate the selected representation |
| `emit-*`/`observe` | Implemented; generate/save representations. observe itself does not execute |
| `show` | Unimplemented proposal: display Cerune semantics in a human-facing notation, distinct from generating actual Rust or other code |
| `run --via` | Unimplemented proposal: additional backend plus external tools. Distinguish missing tools, generation/build/launch failures, timeout, and language stops |
| `build native` | Implemented; explicit target/Clang produce an executable and generation/link records |
| `release native` | Implemented; package a successful build with direct runtime requirements and SHA-256 |
| IR/VM `build` / `release` | Unimplemented; define Image/distribution contracts separately |

Ownership of a route depends on Cerune managing conditions, artifacts, compatibility, failures, and execution, not on the absence of external tools. **Owned, implemented, available in this environment, buildable for the target, and executable here are separate states.** Route and artifact kind are also distinct.

Parsing, Semantics, Realization, and Execution classify responsibilities, not fixed stages visited exactly once. Additional backends still owe correct translations of common semantics. A Web UI alone does not require a JavaScript backend; first consider host connections and WASM.

## Route diagram

```mermaid
flowchart LR
    S["Cerune source"] --> F["Shared frontend<br/>names, types, generics, match, ownership"]
    F --> IR["Completed Cerune IR"]
    IR --> OIR["emit-ir"]
    subgraph Owned["Cerune-owned routes"]
        IR --> R["IR Executor<br/>run / run-ir"]
        IR -.-> IB["build ir → IR Image"]
        IB -.-> IL["verify / load → IR Executor"]
        IB -.-> IP["release ir → distribution"]
        IR --> BC["Bytecode"]
        BC --> VM["VM<br/>run-vm"]
        BC -.-> VB["build vm → Bytecode Image"]
        VB -.-> VL["verify / load → VM"]
        VB -.-> VP["release vm → distribution"]
        IR --> MIR["Non-SSA MIR"]
        MIR --> RMIR["MIR Executor<br/>run-mir"]
        MIR --> X["x86-64 LIR<br/>selection, layout, calling convention"]
        X --> A["Typed NativeProgram"]
        A --> E["SASHIMI encoder"]
        E --> OBJ["COFF / ELF Object"]
        OBJ --> NB["build native<br/>Clang link → executable"]
        NB --> NP["release native → distribution directory"]
    end
    MIR --> OMIR["emit-mir"]
    BC --> OBC["emit-bytecode"]
    A --> OA["emit-asm"]
    OBJ --> OO["emit-obj"]
    subgraph Emit["Emit-only: external build, execution, proof checking"]
        IR --> EXIST["C / LLVM / QBE / WAT"]
        EXIST --> OUT["emit-c / emit-llvm / emit-qbe / emit-wat"]
        IR -.-> FUT["Rust / JavaScript / Lean, etc."]
        FUT -.-> FUTOUT["emit-rust / emit-js / emit-lean, etc."]
    end
```

Execution and Image construction branch independently: building does not run the program.
Assembly display and Object generation share the typed NativeProgram; neither Assembly text reparsing nor an external assembler is required.

## Operations and completed artifacts

| Operation | Contract |
| --- | --- |
| `emit-*` | Explicitly expose a representation at one stage for observation or downstream processing; it need not be a completed artifact |
| Planned `build ir` / `build vm` | Construct a loadable Image with format/semantics versions, entry point, required definitions, resource contract, and origins |
| `build native` | Explicit target/Clang produce an executable with generation/link records. [Contract](native-build.en.md) |
| `release native` | Save a successful build, direct runtime requirements, SHA-256 and usage guides; require system libraries from the target environment |
| Planned IR/VM `release` | Package each Image with runtime and compatibility conditions |

Generation code may be shared. Simply renaming textual `.ceir` / `.cebc` output or an object is not build.
Current observation text is not promised as a stable input format. Image extensions, containers, and compatibility versioning remain loader design decisions.

IR and VM artifacts need compatible runtimes. Bundling a runtime versus requiring one from the environment must be an explicit distribution choice.
The initial Native completed artifact is an **executable**, linked by the explicit Clang driver and requiring the target system runtime. Library artifacts, alternate linkers, and a custom linker are outside this change.

## External tools

C, LLVM, QBE, and WAT are currently emit-only; the normal CLI does not manage downstream tools. A future `run --via` is discussed in [#81](https://github.com/Cerune-Lang/Cerune/issues/81) as a separate operation from emission. Emit-only is not a permanent classification: responsibility depends on managing supported environments, artifacts, failures, and execution contracts. Invoking Lean remains separate verification work.
**Cerune remains responsible for preserving IR semantics in generated output and testing that preservation.**
Lean follows the same boundary for [semantic correspondence and program properties](lean-verification.en.md).

Native stays Cerune-owned when it uses an external linker. Cerune manages the explicit tool, arguments, target, ABI, required libraries, and completed-artifact contract.
The running OS must not silently determine the target or output behavior. Missing tools, link failure, and execution failure on the target are distinct results.

Development tests invoking external tools do not expand the user-facing CLI contract.
Retain known expectations, IR/VM comparisons, and Native execution tests on supported targets. An unexecuted route is not a successful test.

## Saving and reloading a small IR program (#81)

The test writes compiler-produced IR to a JSON file, loads its statements and expressions, and runs them with the existing IR executor. The entry is a sequence of top-level statements. The experiment encodes i64 and bool values, variable declarations, reads and assignments, i64 addition, print statements, `if` statements, and calls to functions that return a scalar.

| Source calculation | Expected before and after loading |
| --- | --- |
| `print(7);` followed by `print(40 + 2);` | Print `7`, then `42`, and finish |
| `value: i64 = 40; print(value + 2);` | Read the declared `value` and print `42`. The declaration and read retain their IDs, types and source locations. |
| `mut value: i64 = 40; value = value + 2; print(value);` | Read the previous value `40` on the right-hand side and print the updated value `42`. |
| Call `fn next(value: i64) -> i64 { return value + 1; }` from `print(next(41));` | Print `42`. Keep source locations for the definition, parameter, call and returned expression. |
| Print `7`, then evaluate `9223372036854775807 + 1` | Keep `7\n` on stdout. Match `integer-overflow` and the addition's NodeId and Span. Resolve the saved source to line 3, column 7 of `sum.ceru`. |

The reader checks format and semantics versions, entry kind, typed operations, unique NodeIds, SourceId, and UTF-8 byte ranges in the embedded source. The experiment accepts at most 16 KiB and NodeIds 0 through 63. It restores and checks the string and array budgets and the call depth limit. It uses the source text to locate diagnostics. Changing only the embedded text to `10 + 1` still gives `42` when the saved IR executes `40 + 2`. [Implementation and rejection tests](../../src/ir/image_tests.rs)

The reader checks the initializer's type before registering the declaration's BindingId (0 through 63), name and type. At each read, it looks up the ID and checks the recorded name and type. For example, the reader rejects a bool variable used as the left operand of i64 addition. Tests also cover self-references, forward references and duplicate IDs.

Format 3 stores the target ID, name, type and right-hand expression for each assignment. The reader checks the original declaration for `mut` and checks the type of the expression. If addition on the right overflows during execution, the program stops at that addition and retains prior output. The reader also accepts format 1 integer prints and additions and format 2 declarations and reads.

Format 4 supports source-defined functions with `i64` or `bool` parameters and a straight-line body ending in a scalar return. The reader checks all function IDs, names, ordered parameter types and result types before validating the bodies and top-level calls. Each function can reference its own parameters and local bindings.

When the sample prints `7` and calls `next(9223372036854775807)`, both executions retain `7\n` and stop with `integer-overflow` at `value + 1` inside the function (line 2, column 12). The tests also compare left-to-right argument evaluation and recursive calls at the saved call depth limit.

Format 5 records the condition and both arms of an `if`. The reader checks that the condition has type `bool`, that each referenced variable is in scope, and that every path through a value-returning function reaches a `return`. When only one arm returns, the reader also checks the statements after the `if`.

For example, one arm prints `1` and returns `n + 1`, and the other prints `2` and returns `1 + n`. With the largest `i64` as `n`, both the original and reloaded IR print the selected number and stop at the addition in that arm. [Branch tests](../../src/ir/image_tests/branches.rs)

Run `cargo test --lib ir::image_tests` to reproduce the comparison. The distribution format and CLI also need rules for loops, void and aggregate functions, ownership operations, and multiple sources. A VM image additionally needs validated jump destinations and matching stack types on incoming paths.

## Image validation and observability

Before executing an externally loaded Image, validate:

- Format/semantics versions, size limits, required sections, and reference bounds.
- Types, bindings, functions, control flow, and bytecode stack consistency.
- Ownership/borrowing invariants and explicit retain/release operations; successful decoding alone is insufficient.
- Entry points, resource budgets, required runtime features, and environment compatibility.
- NodeId, SourceId, Span, and the mappings needed to identify failures and their origins.

Do not publish an arbitrary-Image loader before ownership validation rules are defined.
Checksums detect corruption; they replace neither semantic validation nor execution authorization.

Build must preserve observation boundaries. Release must retain failure codes and origin mappings; bundling source text may be a separate explicit choice.
Any future optimization requires separately designed pass selection and before/after observations.
Manifests record input, Cerune and format identities, route, target, explicit options, external tools, and dependencies.

## Dependencies and implementation order

The shared frontend, IR, and runtime semantics must not depend on individual optional emitters.
Emitters depend on shared contracts; the CLI composes available routes. Do not prematurely freeze crate splitting or a plugin ABI.

1. Record responsibilities and open questions here; begin Lean with a separate verification experiment.
2. Native build is implemented. Initial Native release is also implemented separately, verifying contents, direct runtime requirements and preserved origins.
3. Design and implement IR/Bytecode Image formats, verifiers, and loaders.
4. Implement IR/VM build and compare saved/reloaded execution. Specify release after artifacts stabilize, also clarifying its relationship to optimization selection and observation design. Implemented optimization passes do not gate build.
5. Separate optional emitters at boundaries justified by actual use.

The [roadmap](language-roadmap.en.md) tracks overall priorities. Native build need not wait for optimization, recursion, new I/O, a standard library, or IR/VM Image loaders. Start with current examples, updating runtime dependencies and manifests as I/O is added.

Each stage includes examples, failure cases, and observations.
Dynamic arrays are supported by current compiled routes. Classification changes do not resolve remaining differences such as I/O failure handling.

## Open decisions

Native build now specifies an executable, explicit Clang, and target system runtime requirements. Native release uses a directory requiring target system runtimes. Broader portability, bundled dependencies and IR/VM Image formats, compatibility and CLI remain separate decisions.
Names such as `build ir` describe planned operations, not existing commands.
