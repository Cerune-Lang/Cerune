# Function design

[日本語](functions.ja.md)

Status: Implemented

This document records design decisions and observation guarantees for Cerune functions, calls, returns, and entrypoints. Current syntax is defined by the [language reference](../reference/language.en.md).

## Purpose

A function is not only a reuse mechanism. In Cerune, it is also a unit whose transformation can be followed from source through Cerune IR, backend IR, and emitted artifacts.

The design preserves three properties:

- function names, parameters, calls, and returns remain traceable after transformation;
- backend ABI decisions do not become part of Cerune semantics;
- observation identifiers do not grant authority to modify the compiler or live values.

## Current semantics

```cerune
fn add(left: i64, right: i64) -> i64 {
    return left + right;
}
```

- `fn` introduces a function. In Cerune v0.13.0, changing the start of `add` to `const fn` also lets a [constant initializer](constants.en.md) call it, as in `const TOTAL: i64 = add(1, 2);`.
- parameters and results use explicit concrete types;
- a function without a result explicitly uses `void`;
- returning a value requires `return expression;`;
- parameters are immutable local bindings;
- parameters and results can carry arrays, user-defined types and [named functions](../reference/language.en.md#passing-functions-as-values). The source range of `invoke` identifies the generated selection code.
- functions cannot read top-level runtime bindings;
- function names are registered file-wide, allowing forward calls.

An explicit main function must be `fn main() -> void`. A program with top-level executable statements receives a compiler-generated entrypoint, so the two forms cannot be combined.

## Writing the first argument before a dot

In [the point example](../../examples/point_path.ceru), `start.move_right(5).climb(2)` and `climb(move_right(start, 5), 2)` both produce `(15, 22)`. Both spellings look up the functions by name. The type of `start` does not select an implementation.

| Source | Evaluation order |
| --- | --- |
| `report(1).delta(report(4))` | Call `report(1)` once, then `report(4)`, then pass both results to `delta`. |
| `items[3].add(later())` | Check the index first. An out-of-range index stops at `items[3]` before `later()` runs, keeping all prior output. |
| `defer item.count.show();` | Save the current value of `item.count` and pass it to `show` when the scope exits. |

Use `head(borrow values)` for a borrowed argument and `invoke(item.action, n)` for a function held in a field. In Rust, `parser::parse_module_with_syntax` records the ranges of the whole call, the first argument and the function name in the `call`, `receiver` and `name` fields of each entry in `SourceSyntax.receiver_calls`. See the [evaluation order and failure tests](../../tests/modules/receiver_calls.rs).

## Values across function boundaries

Scalars, named product types, and fixed arrays all cross function boundaries as values.

```cerune
type Point { x: i64, y: i64, }

fn move_x(point: Point, amount: i64) -> Point {
    return Point { x: point.x + amount, y: point.y, };
}

original: Point = Point { x: 2, y: 3, };
moved: Point = move_x(original, 5);
print(original.x); // 2
print(moved.x);    // 7
```

The `point` received by `move_x` is a value separate from the caller's `original`. A returned product or array also becomes a new value in the caller. The function and its caller never acquire an implicit shared mutable location.

For programs with dynamic strings, the caller prepares each owned argument and transfers ownership to the callee once. The callee releases unused arguments too, acquiring the return value before cleanup. See [ownership across calls](dynamic-data.en.md#ownership-across-calls) and the [example](../../examples/owned_arguments.ceru).

## Observable information

| Stage | Preserved information |
| --- | --- |
| AST | Source names, type names, blocks, and spans |
| Cerune IR | `FunctionId`, `BindingId`, resolved types, structured calls and returns |
| Bytecode | Function number, parameter slots, per-function instruction numbers, call argument count, return presence |
| Backend IR | Backend locals, temporaries, control flow, and call representation |
| Artifact | Function symbols, argument representation, stack or memory placement, concrete calls and returns |

A VM error retains both the function number and its instruction number. Instruction provenance maps the failure back to a source span without confusing it with an entrypoint instruction.

## How each route passes values

In this section, "aggregate value" means either a product value or a fixed array.

- C emits typed functions and prototypes and passes aggregates as C values.
- LLVM IR emits typed parameters and results and stores received values in observable local slots.
- QBE IR receives aggregate argument addresses and copies them into callee stack storage at function entry. An aggregate result uses a caller-provided destination as a hidden first argument.
- WebAssembly Text represents the same scheme with addresses in linear memory. It allocates private storage per invocation, passes its base as a final internal parameter, and makes the storage reusable after copying the return value.
- Windows/Linux x86-64 lower scalars and aggregate addresses to argument registers or stack slots for the explicit target. The callee copies aggregate arguments; the internal Cerune convention passes an aggregate result destination in `RAX`.
- Cerune bytecode and the VM create an independent frame for every call and clone aggregate values into it.

Cerune IR does not choose ABI registers, stack offsets, or hidden result destinations. Those are backend-lowering decisions visible in emitted artifacts. Addresses used internally by QBE, WebAssembly, and Windows/Linux x86-64 only implement copying; they do not define Cerune reference types or an external ABI.

## Many arguments and observability

[function_arguments.ceru](../../examples/function_arguments.ceru) executes a nested seven-argument call and an eleven-argument call combining numbers, strings, arrays, and products. Arguments are evaluated once, left to right. A failure skips later arguments and the callee body; short-circuiting skips argument evaluation too.

Direct assembly and the internal encoder share argument placement. Windows uses positional registers for the first four arguments and stack slots after its 32-byte shadow space for the rest. Linux/SysV counts six integer/address registers and eight floating-point registers independently, placing spilled arguments on the stack in source order. Exhausting one bank does not prevent using the other. The target is explicit, never inferred from the running OS.

Storage for evaluated arguments is separate from the outgoing stack area. Calls preserve 16-byte stack alignment and transfer f32/f64 bits without conversion. Aggregate copies and the result destination in `RAX` remain Cerune internal conventions, not a promise of external ABI compatibility. Assembly and disassembly expose placement for observation without giving Cerune programs those addresses or mutation capabilities.

`cargo test --test source_files many_argument` compares C, LLVM, QBE, WAT, direct assembly, and internal objects against known VM outputs. Coverage includes 22 mixed arguments, integer boundaries, negative zero, 600-element arrays, independent copies, failure locations, and prior output. Linux/Windows CI runs these checks with the required external tools configured.

For the basic register and stack rules, see [Microsoft x64 calling convention](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention) and the [System V AMD64 ABI](https://gitlab.com/x86-psABIs/x86-64-ABI).

[Generic functions](generic-functions.en.md) reuse code across types and lengths. After specialization, the value-passing, ABI, and failure rules in this document apply.

## Current limits

There is no fixed language-level parameter-count limit. Scalars, named product types, and fixed arrays may be used as parameters and results.

Finite stack/memory and external tool constraints still apply. This does not introduce variadic or default arguments: argument counts and types must exactly match the declaration.

Ordinary functions support direct and mutual recursion. For `const fn` declarations, the v0.13.0 compiler reports cycles through functions or constants. At runtime, each call has its own frame and owned values. Each execution route checks the depth of source function calls. The CLI defaults to 128 levels and accepts limits from 1 through 128. Depending on the storage each function needs, the program may run out of stack space or memory before it reaches that limit. See [recursion and call depth](recursion.en.md).

## Call records and permissions for external functions

`FunctionId`, `BindingId`, and instruction numbers identify relationships within one compilation result. They are not handles for replacing functions, references for modifying live frames, or authority to write back into compiler state.

Aggregate addresses visible in emitted artifacts have the same boundary. A Cerune program cannot extract or retain one as a value. A callee immediately copies an aggregate argument into its own storage, so the address does not become a path for modifying the caller's value.

The operator registers [C functions](c-ffi.en.md) and their types with `--ffi-config`. Enabling observation preserves the call targets and generated code. The same rule applies to future plugins.
