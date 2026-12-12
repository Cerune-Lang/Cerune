# Cerune roadmap

[日本語](language-roadmap.ja.md) · [Language reference](../reference/language.en.md) · [Issue triage](issue-triage.en.md) · [Related projects](ecosystem.en.md)

See the [latest published release](https://github.com/Cerune-Lang/Cerune/releases/latest) and [changes in v0.8.0](../distribution/v0.8.0-notes.en.md). Later version numbers suggest a sequence for discussion. Syntax, ABI and compatibility guarantees each need design review.

## What you can try today

| Release | What changed |
| --- | --- |
| [v0.3.0](../distribution/v0.3.0-notes.en.md) → [v0.4.0](../distribution/v0.4.0-notes.en.md) | Launch a registered project application by name. |
| [v0.5.0](../distribution/v0.5.0-notes.en.md) → [v0.6.0](../distribution/v0.6.0-notes.en.md) | Apply the native counter distribution checks to other projects. Compare the plan, tests, package, extracted SHA-256 and execution results. |
| [v0.7.0](../distribution/v0.7.0-notes.en.md) | Pin dependencies, specify permissions, store TCP data in SQLite, reserve array capacity, pass slices to functions and handle supported expression failures as values. |

The [packet storage example](../../examples/sqlite) gives HIR, MIR, SSA and the VM their own peer and database with the same initial row. Check the incoming `00 FF 0D 0A`, the reply after commit and the hash of **two rows**. This comparison works across different physical database layouts.

## What to try in v0.8.0

[Release checks](../distribution/v0.8.0-readiness.en.md) · [#456](https://github.com/Cerune-Lang/Cerune/issues/456)

1. Read a dynamic array field directly. Use `find` and `starts_with` from `std:bytes` in [Repolarium](https://github.com/Cerune-Lang/Repolarium) and the [Symnexa ELF reader](https://github.com/Cerune-Lang/Symnexa).
2. Call registered C functions with [`extern "C"` and `std:ffi`](c-ffi.en.md). Trace arguments, permissions, partial failures and cleanup.
3. Compare libgit2 with the [Git CLI example](../../examples/repolarium/README.en.md) on the same repositories. Check that an error leaves the next query usable.

## Verification order

```text
v0.7.0  Registered apps, dependencies, permissions and tests per route
    ↓
v0.8.0  C ABI, byte search and read-only Git status
    ↓
v0.9 candidate  Reuse the connection to handle ordered events
    ↓
v1.0 candidate  Check public API compatibility and optimization results
```

| Step | First example | Evidence to collect |
| --- | --- | --- |
| 1. [External calls and standard modules](runtime-roadmap.en.md) | Pass bytes to a C test function and return the number processed. | Only registered functions run. Compare failure locations, call counts and releases. |
| 2. Events and GUI | Click a button twice and close the window. Start with scripted input, then try an existing toolkit. | Explain notification order, displayed values, thread ownership, late events and cleanup. |
| 3. [Compatibility and optimization](compiler-roadmap.en.md) | Check a project from the previous release and run identical inputs before and after optimization. | Keep the original program observable. Report changes, migration steps, timing and peak memory. |

Verification continues throughout. Type checking and optimization experiments can proceed while comparing GUI options. The [longer-term plan for tools, self-hosting and research](compiler-roadmap.en.md) follows technical prerequisites.

## Evidence for each change

1. Provide a small program, inputs, permissions and expected output. Check that enabling observation preserves call counts and results.
2. Give [each route](owned-routes.en.md) the same initial state. Compare return values, output and updates on success. For stops, match **reason, source location and all prior output**. Identify unsupported routes and explain why.
3. Include an example tracing the generated code back to source, bilingual documentation and regression tests. Follow the [release checks](../distribution/v0.8.0-readiness.en.md) for distribution.

[Earlier feature inventory and verification records at v0.7.0](https://github.com/Cerune-Lang/Cerune/blob/v0.7.0/docs/design/language-roadmap.en.md)
