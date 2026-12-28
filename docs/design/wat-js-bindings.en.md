# JS/TS API for WAT libraries

[日本語](wat-js-bindings.ja.md)

Generate JavaScript that checks arguments and results, plus TypeScript declarations, from selected [WAT library](wat-library.en.md) exports. The v0.12.0 Rust API supports `i32` and `f64`. The development build adds `f32` and lets you select exports with `emit-wat-library`. General host calls, aggregates and JavaScript access to IR and VM remain open.

## Generation and use

Save Rust `Library::javascript()` as `library.mjs` and `Library::typescript()` as `library.d.mts`. Original IR, ordinary WAT, library WAT and export metadata remain separately available. Generation performs no file I/O or implicit optimization.

```js
import {createLibrary, metadata, CeruneHostError} from './library.mjs';
const response = await fetch('./library.wasm');
if (!response.ok) throw new Error('Wasm load failed');
const library = await createLibrary(new Uint8Array(await response.arrayBuffer()));
console.log(library.functions.step(10, 2, 0.5)); // 11
console.log(metadata); // Read-only; does not execute the program.
```

The caller loads Wasm explicitly. `createLibrary` accepts Uint8Array and compiles/instantiates on each creation. Repeated function calls on the same handle do not recompile. WAT stays emit-only; assembly remains an external tool's responsibility.

## Call contract

| Subject | Check/behavior |
| --- | --- |
| Argument count | Exact declaration count; reject extra/missing arguments |
| i32 | Integer Number in −2147483648…2147483647; reject −0 |
| f32 | Requires `typeof value === 'number'` and `Object.is(value, Math.fround(value))`. Accepts negative zero, both infinities and NaN |
| f64 | Number, including NaN, Infinity and −0 |
| Implicit coercion | Reject strings, BigInt, boxed Numbers and convertible objects; never call conversion methods |
| Results | Check the same type/range. Valid NaN is not a failure sentinel |
| TS declarations | All parameters and results use `number`. JS checks integer ranges and `f32` precision at runtime |
| Execution | Synchronous; no termination or time-limit guarantee |
| Public handle | Frozen `functions` only; no instance/module/memory or arbitrary host callbacks |

The function catalog has no prototype and supports names such as `__proto__` and `constructor`. Wrapping it in `functions` avoids treating an export named `then` as a Promise callback.

### Choosing when to round

Consider [the test function](../../tests/wat_output.rs) `add_f32(x: f32, y: f32) -> f32`. Calling the raw Wasm export from JS rounds `0.1` to `f32` on entry. With the generated JS, `library.functions.add_f32(0.1, 0)` throws an `arguments` error before execution. To opt into rounding, pass `Math.fround(0.1)` on the same handle.

```js
const add = library.functions.add_f32;
add(Math.fround(0.1), 0); // 0.10000000149011612
add(16777216, 1);         // 16777216
```

Both arguments in the second call are exact. The sum falls halfway between adjacent `f32` values, so [rounding to nearest with ties to even](float-rounding.en.md) selects the lower value. Use `Number.isNaN` to compare NaNs. Their signs and payloads can vary.

## Failures and reuse

API failures use `CeruneHostError`. Stops after execution begins close the handle; subsequent calls fail with `closed`. A new handle can be created independently.

| phase | Meaning | Reuse same handle |
| --- | --- | --- |
| compile | Invalid input representation or Wasm compilation failure | Not created |
| link | Export names/kinds/count or imports violate the contract | Not created |
| instantiate | Instantiation failure or unexpected startup diagnostic | Not created |
| arguments | Invalid count/type/range; Wasm is not invoked | Yes |
| language | Wasm stop with a runtime-v1 diagnostic | No |
| trap | Wasm trap without a diagnostic | No |
| host | Host exception, invalid diagnostic or invalid result | No |
| closed | Call on a stopped handle | No |

Errors retain `functionName` for calls and `cause` for underlying exceptions. Language errors include the runtime-v1 `record` and `failure` with code, NodeId, SourceId and byte range. Anonymous SourceId is 0. No source text is included; use sources.json from the same generation to resolve origins. Diagnostics are collected privately with a 4096-byte ASCII limit; invalid values produce a host failure. There is no mutable observation callback.

## Observation and limits

`metadata` contains the same public declarations, conversions and origins as exports.json and is deeply frozen. Reading it neither executes nor changes the program. Ordinary IR/WAT and unused functions remain; generated JS and declarations are inspectable too.

**Pair Wasm and JS from the same generation.** When adding an `f32` export, update the Wasm, JS, TS declarations and export catalog together. WebAssembly reflection checks export/import names, kinds and counts. It does not prove function-signature or body equivalence for arbitrary Wasm, nor sandbox modified artifacts. Calling raw Wasm directly bypasses JS checks and stopped-handle management.

## Validation

The [browser example](../../experiments/host_calls/browser/README.en.md) exercises repeated calls, catalog reads, invalid arguments, dependency failures and recreation. Node tests compare results/failure records with VM and check all phases, i32 ranges, f32 rounding, f32 and f64 special values, unusual export names and private memory. Generated TS is checked in strict mode; CI operates both Japanese and English HTML in Chromium and saves screenshots.
