# Observability contract

[日本語](observability.ja.md)

## Purpose

This document explains what Cerune records and displays to connect source statements and expressions to IR, MIR, and generated code, as well as what observation APIs cannot change.

Cerune provides information for examining compilation results, but it does not provide an observation API for changing type-checking results or generated instructions.

## Execution traces for HIR, MIR, SSA and VM

`ir_executor::run_with_trace(&program, max_events)` runs the program once with the same I/O configuration as `ir_executor::run` and returns its result and trace. The [factorial example](../../examples/recursion/factorial.ceru) prints `120` and `1`. A limit of 18 captures all 18 events, from the first call to the last return.

| Event | When it is recorded and what it points to |
| --- | --- |
| `Call` | After evaluating the arguments and entering the function. Points to the caller's expression or statement |
| `Branch` | After evaluating a HIR `if` condition. Carries the condition's source position and selected boolean |
| `Return` | After evaluating and transferring the result. Points to the return statement |
| `Stop` | Carries the existing `runtime-v1` stop code, node and source position |
| `HostStop` | Records the operation, reason and position when I/O, argument access, a missing DB connection or the call depth limit stops execution |

For example, a missing file in a function calling `fs::read_bytes` produces this sequence.

```text
call  main
call  …read_bytes   ← where the application requested the read
stop  operation=read-bytes  code=not-found   ← read instruction in the standard module
end   status=complete
```

`complete` means the entire trace was saved. `cerune debug-trace events.jsonl` selects this stop and its active calls. An older complete trace with outstanding calls and no recorded stop still reports the inconsistent line number.

Rust code that matches every `Event` variant needs an arm for `HostStop`. In JSON Lines, both `Stop` and `HostStop` produce `event: "stop"`. A `HostStop` row adds `operation` and omits filenames, argument values and I/O contents. [Tests across four executors](../../tests/support/editor_session.rs)

C, LLVM, QBE, WAT and Native also record `operation: "call"` and `code: "depth-limit"` at the rejected call. With a limit of one, `divide` stops as it tries to call `announce`. Only `divide` appears on the stack. Rust callers can read the operation and reason with `Record::stop_operation()` and `stop_code()`. Link traced LLVM, QBE and Native programs with the trace runtime C source emitted by the same compiler version. [Comparison tests](../../tests/execution_output_cli/trace.rs)

The index in `trace.events()` gives the event order. Resolve function names using the same HIR's `FunctionId`. Implicit entry into main and fallthrough returns use the function declaration span with an absent NodeId. The trace omits calls to and returns from compiler-generated helpers, as well as internal checks such as the test for division by zero.

In development builds, `Branch` records the condition of a source `if` expression even inside `attempt`. Try [calling the same function two ways](https://github.com/Cerune-Lang/Cerune/issues/341#issuecomment-8161572654).

```cerune
import "std:runtime" as rt;

fn pick(n: i64) -> i64 {
    return if n == 0 { 4 } else { 9 };
}

print(pick(0));
print(rt::attempt::<i64>(pick(1)));
```

The program prints `4` and then `Ok{value: 9}`. In the `--trace` output, find the two `branch` events pointing to `n == 0`. Their `taken` fields read `true` for the ordinary call and `false` for the call inside `attempt`.

In `emit-ir`, match the number in `[source-condition=number]` to the `node` of the `branch` event. An `[attempt-check]` label marks a test added to detect or propagate failure. If evaluating a condition returns `Err` before producing a boolean, the trace retains the preceding events and omits that branch.

When one more event occurs after reaching the limit, the prefix is retained and `trace.incomplete()` reports `EventLimit`. A trace allocation failure reports `AllocationFailed`. Program execution continues in both cases. The CLI saves the same events as [byte-limited JSON Lines](../reference/cli.en.md). MIR records the HIR condition at each `if` branch. SSA finds that condition through its original MIR block. Each executor records the decision it actually took. Loop tests and short-circuit jumps contribute no extra events. The VM reads the condition node attached to the bytecode jump and records the boolean popped from its stack. Generated C, LLVM IR, QBE IL, WAT and Native produce the same records. [Cross-route checks](https://github.com/Cerune-Lang/Cerune/issues/282)

During C lowering, a source function carries its declaration span, and an explicit return carries the return statement’s NodeId and span. For example, in `return x;` the return event belongs to the whole statement, while an error evaluating a return expression belongs to that expression. The declaration identifies implicit entry into main and a fallthrough return.

With `emit-c --with-trace`, the caller records a call after argument evaluation and the depth check. An `if` records the evaluated boolean and branches on that value. A return records its site after its result has been computed. For example, the last event in `return 1 / 0;` points to the failing division. The program buffers events as it executes and saves `trace-v1` on normal completion or a diagnosed Cerune stop. [Running the generated C example](../reference/cli.en.md)

LLVM lowering attaches the condition NodeId and span to each branch originating from a source `if`. The `select` choosing the trace row and the `br` choosing the successor read the same `i1`. Each runtime diagnostic is stored alongside its corresponding stop row. The failure handler records that row when it reports the diagnostic. The program links the same trace writer used by generated C. [LLVM emission and linking](../reference/cli.en.md)

For a source `if`, the QBE trace call and the `jnz` instruction read the same condition value. Branches inserted for array bounds checks contribute no `branch` rows. An out-of-bounds access records the indexing site in a `stop` row. [Running the QBE example](../reference/cli.en.md)

Generated WAT calls `cerune.trace_event_v1(i32)` at the start of the selected arm of a source `if`. The argument is a zero-based line number in the `cerune.trace.v1` custom section. Each UTF-8 JSON line describes the event, node, source file and byte span. The host buffers the executed numbers and looks up their rows when writing `trace-v1` after execution. The guest exports only `main`. Hosts loading an instrumented module must provide the import. [Factorial example](../reference/cli.en.md)

Native takes the condition NodeId and span from the MIR `if`. It evaluates the condition once, preserves the result across the trace call and branches on that saved result. It also preserves integer and floating-point return values across tracing. For `choose(254)` and `choose(255)`, the last event is a `stop` at the addition in the `else` arm. Linux then raises `SIGILL` and Windows terminates by fast-fail. [Generate and run the object](../reference/cli.en.md)

## Separation of observation and control

- Observation APIs return information about compiler types, IR, and instruction-selection results; they provide no operation for changing those results.
- External code cannot directly replace internal IR instructions or type-checking results through an observation API.
- If plugins or hooks that replace compilation steps are introduced later, their operations and permission requirements must be defined separately from APIs that display IR.
- A `NodeId` or another identifier in an observation result cannot be used to delete or replace an internal compiler instruction.

## Internal observability

- Cerune records source locations for tokens, AST nodes, semantic-analysis results, and IR so that statements and expressions can be followed through these stages.
- Every Cerune IR statement and expression has a deterministic `NodeId` unique within one compilation. `NodeId` identity is distinct from source-location `Span` data.
- Syntax elements retain source start and end positions. Each bytecode instruction records its Cerune IR `NodeId` and diagnostic `Span`, or an indication that the compiler generated it.
- `Synthetic` identifies operations intentionally added by the compiler. It must not be substituted for a `NodeId` or `Span` lost during compilation.
- Observation APIs return information extracted for display or inspection, not mutable access to the data being changed inside the compiler.
- Data extracted for observation is not fed back into type checking or instruction selection to change the generated result.

## Public observation surfaces

- `emit-ir` displays Cerune IR (HIR), `emit-mir` displays MIR, and other `emit-*` commands expose generated C, LLVM IR, QBE IR, WAT, ASM, Object files, and related artifacts.
- Cerune IR text exposes statement and expression `NodeId` values as `#N`.
- Not all information retained inside the compiler is accessible through a public API. The internal representation of that information is not guaranteed to stay the same in future versions.
- When introducing a new public observation format, document its version and the meaning of each field.

`emit-mir` displays types, expression evaluation order, ownership operations, branches, and connections to source locations in `Cerune MIR v0.1` text. There is no feature for distributing this text and loading it directly for execution. MIR block/instruction numbers and HIR `NodeId` values refer to different elements even when the numbers happen to match.

## Security

- Source text and file paths are disclosed only when explicitly requested by the user.
- When displaying diagnostics or source snippets in a terminal, handle control characters and escape sequences so that they cannot trigger unintended terminal actions.
- Limit the number of trace entries, the length of diagnostic messages, and the length of displayed source snippets.
- Do not automatically include environment-variable lists, secret keys or tokens, or execution-environment details unnecessary for checking compilation results in observation output.

## Reproducibility

- Adding source-origin comments or symbols with options such as `--annotate-origins` does not change the behavior of generated instructions or program execution results. Annotated and unannotated outputs can differ in comments or object-file symbol tables.
- The same Cerune version, source, output route, target, CPU features, and explicitly supplied options produce the same observation results.
- `NodeId` values are deterministic under those conditions, but they are not persistent IDs across source edits or Cerune versions.
- Observation results do not automatically include the current timestamp or randomly generated identifiers that change between runs.

## LLVM origin annotations

With the [registered-file API](source-files.en.md), both LLVM and assembly add `file=N` between `#N` and `bytes`. Ranges are local to that file. Existing single-source APIs and the CLI omit this field.

`emit-llvm --annotate-origins` adds read-only comments to the existing LLVM artifact. The header identifies the format as `; cerune-origins v1`. A comment such as `; cerune-origin: #7 bytes 208..235` connects the following instruction group to node #7 in `emit-ir`. These offsets identify `echo(left) == "日本語\0"` in the LF version of `examples/string_origins.ceru`. Ranges are UTF-8 byte offsets into the original input, with an exclusive end; CRLF input changes offsets.

The lowerer records `Source { NodeId, Span }` or `Synthetic` for each instruction. For example, after converting the left and right sides of a comparison into instructions, it attaches the comparison expression's own `NodeId` and `Span` to the comparison instruction. This prevents comparison, output, and short-circuit branches from being mistakenly attributed to a child expression. The emitter uses the recorded backend IR. An annotation applies until the next annotation. One source expression may produce several instructions; literals that produce no instruction have no individual annotation. Module constant storage, shared helpers, stack allocation, parameter stores, and startup scaffolding are explicitly synthetic. Synthetic does not mean lost origin information. Follow source origins at use sites; mappings after external optimization and debug information are outside this contract.

Annotations contain no source text or paths. The option affects comments at emission only: removing the annotations reproduces ordinary LLVM exactly. Tests verify this for every example and execute annotated and ordinary LLVM for `string_origins.ceru`. Paired IR/LLVM fixtures are in `tests/fixtures/observation/string-origins/expected/`.

LLVM `cerune-origin` comments let readers find the source `NodeId` for generated instructions. They do not provide an API for changing internal compiler IR.

## ASM and machine-code origins

`emit-asm --annotate-origins` also preserves NodeId and UTF-8 byte ranges. Comments and `cerune_origin_nN_...` labels connect object symbols and disassembly to Cerune IR. Paired IR/ASM fixtures for both targets live in `tests/fixtures/observation/native-values/expected/`. Tests compare annotation-stripped ASM with ordinary output and compare instruction bytes with and without annotations.

Native follows [HIR→MIR→LIR→ASM/Object](native-mir.en.md). Annotated ASM also contains `# cerune-mir: v1` correspondence, and objects retain `cerune_origin_mir_...` symbols. One MIR operation can produce multiple LIR instructions; LIR checks and ABI operations expand further into ASM instructions, so instruction counts are not one-to-one. The records distinguish instructions generated from source expressions, instructions added for required runtime checks, and compiler-added instructions such as stack setup.

Machine code is produced through [Sashimi-backed Object generation](native-encoder.en.md) or by assembling ASM with an external assembler. Linking uses an explicitly selected external tool. Record Object-generation success, expected traps, successful execution, and unexpected failures separately. See [Following ASM into machine code](native-code.en.md) for the mapping contract, address interpretation, and execution commands.
