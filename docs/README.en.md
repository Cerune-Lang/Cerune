# Cerune documentation

[日本語](README.md)

Choose a guide for the task at hand.

| Task | Start here |
| --- | --- |
| Install or update Cerune | [Get started, run a first program and remove Cerune](getting-started.en.md) |
| Write a program | [Language reference](reference/language.en.md) · [Examples by type and task](../examples/README.en.md) |
| Choose a command | [CLI](reference/cli.en.md) |
| Create and test an application | [Counter example, read permissions and tests](design/project-core.en.md) |
| Draw and handle input | [GUI walkthrough](../examples/gui/README.en.md) · [Gallery](../examples/gallery/README.en.md) |
| Contribute a change | [Expected results and route comparisons](design/verification.en.md) · [CI jobs and timing](design/ci.en.md) · [Contributing](../translations/CONTRIBUTING.en.md) |
| Explore experiments | [Proposals](idea/idea-catalog.en.md) · [Experiments and results](../experiments/README.en.md) |

## Build and distribution

These guides cover building applications and distributing Cerune itself.

- Applications · [Routes and artifacts](design/owned-routes.en.md) · [Build an executable and inspect the link record](design/native-build.en.md) · [Package requirements and SHA-256](design/native-release.en.md)
- [Compiler and GUI archives and tests](distribution/compiler/README.en.md)
- [Linking, distributing and testing the subprocess runtime](distribution/process-runtime/README.en.md)

## Changes by version

Select a version to read its release notes.

| Version | Highlights and verification |
| --- | --- |
| [v0.13.0](distribution/v0.13.0-notes.en.md) | User installation, project syntax, tuples, constant functions and saved programs |
| [v0.12.0](distribution/v0.12.0-notes.en.md) | [Byte fields and UTF-8](../examples/packet_fields.ceru), [save and run IR and VM instructions](design/owned-routes.en.md) |
| [v0.11.0](distribution/v0.11.0-notes.en.md) | [Parallel CPU and GPU computation](design/compute.en.md) and [SSA constant folding](design/ssa-constant-folding.en.md) |
| [v0.10.0](distribution/v0.10.0-notes.en.md) | [CPU and GPU pixel comparison](design/gpu-rendering.en.md), [asynchronous child processes and TCP](design/async-io.en.md) |
| [v0.9.2](distribution/v0.9.2-notes.en.md) | Drag cancellation, timeline selection, offline rendering and frame diagnostics |
| [v0.9.1](distribution/v0.9.1-notes.en.md) | Linux and macOS GUI, input and rendering improvements · [Progress #472](https://github.com/Cerune-Lang/Cerune/issues/472) |
| [v0.9.0](distribution/v0.9.0-notes.en.md) | Graphics and input · [Checks](distribution/v0.9.0-readiness.en.md) |
| [v0.8.0](distribution/v0.8.0-notes.en.md) | Bytes and C functions · [Checks](distribution/v0.8.0-readiness.en.md) |
| [v0.7.0](distribution/v0.7.0-notes.en.md) | Arrays, SQLite and TCP |
| [v0.6.0](distribution/v0.6.0-notes.en.md) | Application distribution tests · [Release criteria #371](https://github.com/Cerune-Lang/Cerune/issues/371) |
| [v0.5.0](distribution/v0.5.0-notes.en.md) | Project management |
| [v0.4.0](distribution/v0.4.0-notes.en.md) | Run a registered app by name |
| [v0.3.0](distribution/v0.3.0-notes.en.md) | Record and compare execution traces |
| [v0.2.0](distribution/v0.2.0-notes.en.md) | [Distribution tests](distribution/release-readiness.en.md) |

## Design

### Overview and development direction

- [Compiler architecture](design/architecture.en.md)
- [Roadmap](design/language-roadmap.en.md) · [Priorities and coverage for v1.0.0](design/v1-readiness.en.md) · [Issue inventory](design/issue-triage.en.md)
- [Standard modules and external calls](design/runtime-roadmap.en.md) · [Compiler and verification](design/compiler-roadmap.en.md)
- [Execution routes and findings as of 2026-10-11](design/development-status.en.md)
- [Language, file and format names](design/naming.en.md)
- [Responsibilities across projects](design/ecosystem.en.md)
- [Arguments and integer parsing from real uses](design/dogfooding-inputs.en.md)

### Language features, types, and syntax

- [Functions](design/functions.en.md)
- [Generic functions](design/generic-functions.en.md)
- [Passing functions as values](reference/language.en.md#passing-functions-as-values)
- [Recursion design and invocation storage](design/recursion.en.md)
- [Omitting infer in bindings](design/infer-omission.en.md)
- [Choosing project spellings with a Syntax Profile](design/syntax-profile.en.md)
- [Optional let and source formatting](design/formatting.en.md)
- [Compile-time constants](design/constants.en.md)
- [Explicit integer parsing](design/integer-parsing.en.md)
- [Find equal keys by binary search](design/ordered-lookup.en.md)
- [Read decimal strings as f32 and f64](design/float-parsing.en.md)
- [Floating-point rounding and route comparisons](design/float-rounding.en.md)
- [Rounding and saturation](design/rounding-conversions.en.md)
- [Truncating conversions](design/truncating-conversions.en.md)
- [Unsigned 64-bit integers](design/u64.en.md)
- [Strings](design/strings.en.md)
- [Fixed arrays](design/fixed-arrays.en.md)
- [Constants in array lengths](design/constant-array-lengths.en.md)
- [Array iteration](design/array-iteration.en.md)
- [Owned arrays](design/owned-arrays.en.md)
- [Borrow a slice for a function call](design/slice-parameters.en.md)
- [Read a borrowed record](design/borrowed-records.en.md)
- [Dynamic strings and data](design/dynamic-data.en.md)
- [Choose a type for a task](design/type-choices.en.md)
- [Give a type a name that describes its use](design/type-aliases.en.md)
- [Named product types](design/product-types.en.md)
- [Product updates](design/product-updates.en.md)
- [Sum types and match](design/sum-types.en.md)
- [Let the caller handle rejected input](design/error-handling.en.md)
- [Release resources on early returns](design/scope-exit.en.md)
- [Aggregate values and match expressions](design/aggregate-values.en.md)
- [Modules, namespaces, and visibility](design/modules.en.md)
- [Source files and origins](design/source-files.en.md)
- [Compiler input limits](design/frontend-limits.en.md)

### IR, executors, and verification

- [IR stages and pass observation](design/ir-stages.en.md)
- [IR Executor](design/ir-executor.en.md)
- [MIR execution](design/mir-executor.en.md)
- [MIR SSA construction](design/mir-ssa.en.md)
- [LIR observation, validation, and executor decision](design/lir-observation.en.md)
- [VM embedding](design/vm-embedding.en.md)
- [AST execution study](design/ast-executor-study.en.md)
- [Generate WGSL for arrays and compare with CPU results](design/compute.en.md)
- [SSA constant folding and verification](design/ssa-constant-folding.en.md)
- [Integer and boolean copy elimination](design/ssa-copy-elimination.en.md)
- [Conditional constant propagation and branch simplification](design/ssa-sccp.en.md)
- [Observability contract](design/observability.en.md)
- [Observation bundle](design/observation-bundle.en.md)
- [Runtime diagnostics](design/runtime-diagnostics.en.md)
- [Checking short circuits and loop control with Lean and K](design/lean-k-verification.en.md)
- [Proving IR correspondence and program properties in Lean](design/lean-verification.en.md)

### Code generation and external hosts

- [Output routes and targets](design/targets.en.md)
- [Native lowering from MIR](design/native-mir.en.md)
- [Native-code observation](design/native-code.en.md)
- [Native object encoder](design/native-encoder.en.md)
- [Calling Cerune functions from C on Linux x86-64](design/native-library.en.md)
- [Typed Program construction for complete Native programs](design/native-typed-runtime.en.md)
- [QBE Windows support](design/qbe-windows.en.md)
- [WAT subprocess host contract and ABI probe](design/wat-process-host.en.md)
- [WAT library function exports](design/wat-library.en.md)
- [WAT library JS/TS API](design/wat-js-bindings.en.md)
- [WAT program-argument host contract v1](design/wat-arguments-host.en.md)
- [WAT output host contract v1](design/wat-output-host.en.md)
- [Versioned WAT input hosts](design/wat-input-host.en.md)
- [Evaluating WAT input storage splitting and coalescing](design/wat-input-storage.en.md)
- [Versioned WAT file hosts](design/wat-file-host.en.md)
- [WAT database host](design/wat-database-host.en.md)
- [Typed function calls from JS/TS](design/typed-host-calls.en.md)

### Graphics and input

- [Drawing commands, input events, settings and replay](design/gui.en.md)
- [Compare individual and batched commands in Waves](design/waves-measurements.en.md)

### Standard modules and external connections

- [Standard I/O: execution, control, and observation (design)](design/standard-io.en.md)
- [Actual stdin in CLI and generated C/LLVM/QBE](design/stdin-connections.en.md)
- [Bounded UTF-8 line input](design/line-input.en.md)
- [Using and extending the standard library](design/standard-library.en.md) · [Virtual standard modules and origins](design/standard-modules.en.md)
- [Maps and sets](design/collection-map-set.en.md) · [Hash tables and key equality](design/collection-hash.en.md)
- [Limited file I/O](design/file-io.en.md)
- [SQLite connections and transactions](design/sqlite.en.md)
- [TCP clients and servers](design/tcp-client.en.md)
- [TLS clients and HTTPS GET](design/secure-clients.en.md)
- [Register C functions](design/c-ffi.en.md) · [Byte buffers and cleanup](design/c-ffi-bytes.en.md)
- [Line-input retained capacity and memory limits](design/input-memory.en.md)
- [Reducing spare capacity in completed input lines](design/input-compaction.en.md)
- [Subprocess execution (common runtime and four executors)](design/subprocesses.en.md)
- [Subprocess CLI configuration](design/subprocess-cli.en.md)
- [Subprocess common IR and four executors](design/subprocess-execution.en.md)
- [Subprocess connections and ABI for generated programs](design/subprocess-generated.en.md)
- [Public subprocess data types](design/subprocess-values.en.md)
- [Subprocess transfers in flight and cancellation](design/subprocess-transfers.en.md)
- [Reserving subprocess results before launch](design/subprocess-storage.en.md)
- [Subprocess OS connections](design/subprocess-os.en.md)
- [Linux subprocess Backend](design/subprocess-linux.en.md)
- [Windows subprocess Backend](design/subprocess-windows.en.md)
- [Subprocess connections in generated C](design/subprocess-c.en.md)
- [Generated LLVM subprocess integration](design/subprocess-llvm.en.md)
- [Generated QBE subprocess integration](design/subprocess-qbe.en.md)
- [Native subprocess execution](design/subprocess-native.en.md)

## Documentation checks

Run these commands from the repository root. CI runs the same checks.

```sh
node scripts/check-docs.cjs
node --test scripts/check-docs.test.cjs
```

For tracked and untracked non-ignored Markdown, check local file/directory targets, obsolete Cerune URLs, and translation pairs. Public guides use `.ja.md`/`.en.md`; READMEs use `README.md`/`README.en.md`. The check pairs the root code of conduct, contributing guide, security policy and accessibility statement with their English copies in `translations/`.

Checks cover prose inline links/images and reference definitions, excluding code examples. External URL availability, heading anchors, translation equivalence, and implementation status require human review. This is not a full Markdown parser.
