# Output routes and targets

[日本語](targets.ja.md)

Cerune can generate VM instructions or an object file for a particular operating system from the same source. To determine where a program can run, check the output format and the environment that the generated code expects.

## Terminology

### Output route

An output route determines which representation to generate from Cerune IR. For example, `emit-c` produces C source from HIR. The `emit-obj` command generates an object file via [HIR → MIR → x86-64 LIR](native-mir.en.md).

### Direct execution

`run` and `run-ir` execute [HIR](ir-executor.en.md) directly. Use `run-mir` for direct [MIR](mir-executor.en.md) execution or `run-mir <file> --ssa` for direct SSA execution. `run-vm` generates bytecode from the same HIR and runs it in the VM.

To inspect x86-64 instruction selection, use `emit-lir <file> --target <triple>`. See [LIR inspection and validation](lir-observation.en.md) for verification methods and the decision to defer `run-lir`.

### Target

A target describes the execution environment assumed by an artifact. It has the following elements when they are relevant:

- instruction set architecture, such as `x86_64`, `riscv64`, or `wasm32`;
- execution environment, such as Windows, Linux, or bare metal;
- ABI, such as Windows x64, System V, or RISC-V LP64D;
- features, such as the RISC-V M, A, F, and D extensions.

For C output, you can usually choose the target when you invoke the C compiler. Some operations call a platform-specific runtime and require the target when Cerune generates the source.

### Artifact

An artifact is the actual observable output, such as C source, LLVM IR, assembly, or Cerune bytecode.

An artifact format may have attributes such as assembly syntax or file format. Even when two artifacts are both assembly, GNU AT&T syntax and Intel syntax are distinct formats.

### Backend

A backend translates the program into instructions or notation for a particular output while preserving types and evaluation order. For example, the Native backend assigns arguments to registers and stack locations according to the target calling convention.

For tests of dynamic array `[T]` transfers and cleanup across routes, see [array ownership and support](owned-arrays.en.md).

## Execution-route responsibilities

For IR, VM and Native, `build` creates files for execution and `release` packages them for distribution. For IR and VM, `run-image` executes the saved instructions. For Native, Cerune uses the specified linker to produce an executable. See [build and release](owned-routes.en.md) for the requirements of each format.

Cerune translates programs to C, LLVM IR, QBE IL or WAT while preserving the meaning of the source. The caller supplies the external tools that build and run these outputs.

## Current configuration

Use `cerune backends` to check which C, LLVM, QBE and WAT generators are available in your build. The table lists the target requirements for each [CLI](../reference/cli.en.md) output.

| Output route | Target | Artifact |
| --- | --- | --- |
| C | Specify Windows x64 or Linux x86-64 for subprocess execution, SQLite operations or TCP communication | C source `.c` |
| LLVM IR | Explicit Windows x64 or Linux x86-64 | LLVM IR `.ll` |
| QBE IL | Explicit Windows x64 or Linux x86-64 | QBE IL `.ssa` |
| WebAssembly Text | WebAssembly | WAT `.wat` |
| Native assembly | Windows x64 (default) or Linux x86-64 | GNU assembly `.s` |
| Native object | explicit Windows x64 / Linux x86-64 | COFF `.obj` / ELF64 `.o` |
| Bytecode listing | Cerune VM | Instruction listing from `emit-bytecode` (`.cebc`) |

The CLI accepts `--target x86_64-pc-windows-msvc` or `--target x86_64-unknown-linux-gnu`. The `emit-llvm` and `emit-qbe` commands require a target even for numeric programs because call depth diagnostics use platform-specific routines.

### QBE validation version

CI verifies [QBE 1.3](https://c9x.me/compile/releases.html) against its published SHA-256. On Linux the tests use `amd64_sysv`. On Windows they build QBE with MinGW/UCRT, select `amd64_win` and link the generated assembly with Clang/MSVC.

See [QBE Windows support](qbe-windows.en.md) for output, diagnostics, argument passing, and validation of each stage.

## Generation, linking and execution

Cerune records the selected target triple in LLVM IR and uses the target to decide, for example, whether to set standard output to binary mode on Windows. When invoking QBE, select the ABI corresponding to `--target`. WAT uses output functions supplied by the host. See [string output](strings.en.md#llvm-representation-and-targets) for details.

Check the following when using artifacts from `emit-*` commands.

| Question | What is checked | Owner |
| --- | --- | --- |
| Can it be generated? | Whether the generator is included and the source and target produce a valid artifact | Cerune |
| Can it be built? | Whether suitable compilers, assemblers, linkers, and required libraries are available | Consumer |
| Can it be executed? | Whether CPU, OS, runtime libraries, and host functions meet the requirements | Consumer |
| May it be executed? | Whether user authorization and execution-environment restrictions permit it | Consumer execution policy |

Record the stage and outcome for each route, including unsupported operations, missing tools, denied permissions, generation errors, build errors, runtime failures and timeouts. For each route report the result or the reason it could not run.

For example, `cerune emit-asm <file>` inside WSL still defaults to GNU AT&T assembly for Windows x64. Add `--target x86_64-unknown-linux-gnu` for Linux. When calling C functions, check the external ABI for aggregate arguments in addition to Cerune’s internal convention.

### What comparison establishes

Run with the same inputs and settings and check each route against expected results derived from the language rules. Then compare output, the reason and location of any failure, and all output preceding it across routes.

Standard output reveals the values the program prints. Comparing the payload bits of a NaN, for example, requires a check that records those bits. Document any numeric tolerances or newline normalization applied during comparison.

### Recording and safety

Use `cerune --version` for the package version and `cerune backends --json` for generator and target information (`cerune-backends-v1`). Record the commit or executable hash to distinguish development builds with the same version. Keep the inputs, artifacts, tool versions, options, stage results and comparison criteria.

Treat strings in observations as data. Select authorized tools and arguments before running generated code and isolate untrusted programs. Limit runtime and output size, and record only the necessary source text, paths and environment information.

## Observation identity

When a target affects an artifact, an observation is identified by at least the following conditions:

- Cerune version;
- source input;
- output route;
- target;
- target features;
- explicit options.

When these conditions are the same, Cerune produces a deterministic observation.

Target information does not have to be embedded in the artifact itself. However, the output route and target that produced an artifact must be identifiable from the CLI invocation or associated metadata.

Selecting a target implicitly from the host OS, host CPU, or environment variables would allow the same explicit input to produce different results. Cerune does not make implicit target choices that affect observations.

## Target-specific instruction selection

Cerune IR preserves meaning that is independent of output routes and targets.

Decisions such as the following are made after backend lowering begins:

- instruction selection;
- register use;
- stack-frame layout;
- value size, layout, and alignment;
- calling conventions;
- instructions selected for target features;
- assembly syntax and artifact format.

For example, the Native route lets you inspect x86-64 instructions and the locations of values for a source expression in the output of `emit-lir`.

## Adding a target

Adding a target preserves the following properties:

- the target has a stable identity;
- supported combinations of output routes and targets are explicit;
- target-specific decisions do not enter Cerune IR;
- unsupported combinations produce diagnostics;
- target features have deterministic ordering and representation;
- the same explicit conditions produce the same artifact.

The target identifier selects how to lower the program. The user controls permission to run external commands. The observation API provides read-only access to results.

The caller selects and runs the assembler, linker or compiler for files produced by `emit-*` commands.

See [native code](native-code.en.md) for machine-code object and executable generation and observation.
