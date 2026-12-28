# Initial Native build

[日本語](native-build.ja.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## Completed artifact and scope

`build native` links Cerune’s own Object through the Clang driver and saves an executable plus generation/link records in a new directory. It does not execute the program. `emit-obj` continues to emit just an Object. IR/VM Images and a custom linker remain out of scope. Packaging uses the separate `release native` operation.

```sh
cerune build native app.ceru --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o app-build
```

| Selection | Contract |
| --- | --- |
| `native`, `--target`, `--linker`, `-o` | Required. No host-inferred target or PATH search for Clang. Linker is an absolute/relative path to an actual file |
| Target | `x86_64-unknown-linux-gnu` → `program` (ELF64 PIE); `x86_64-pc-windows-msvc` → `program.exe` (PE32+) |
| `--tcp-runtime <archive>` | Required for programs containing TCP operations. Link the static library for the selected target and record its filename, byte count and SHA-256 |
| `--process-runtime <archive>` | Required for programs containing subprocess operations; explicitly select a target static archive; reject the option when unused |
| `--db-runtime <archive>` | Select the target SQLite static archive when the program contains `db.run`. [Build and execution example](sqlite.en.md) |
| `--ssa` | Explicit SSA transformation; retain baseline MIR. No implicit optimization passes |
| `--ssa --pass ssa-const-fold-v1` | Retain SSA before and after [constant folding](ssa-constant-folding.en.md) and its evidence. Generate the object from folded SSA |
| `--ssa --pass ssa-copy-elim-v1` | [Integer and boolean copy elimination](ssa-copy-elimination.en.md). Save both SSA listings and the value map. Generate the object from the transformed SSA. |
| `--ssa --pass ssa-sccp-v1` | [Conditional constant propagation and branch simplification](ssa-sccp.en.md). Save both SSA listings, branch outcomes, value IDs and block IDs. |
| `--ssa --pass ssa-licm-v1` | [Loop-invariant code motion](ssa-licm.en.md). Save both SSA listings and each instruction’s old and new block. |
| `--include-sources` | Add exact source contents in `sources.json`. File names and literals in generated code are recorded even without this option |
| `--link-timeout-seconds` | Limit for each of version query and link; default 60 seconds, range 1–3600 |
| Heap/argument limits | The same four options as emit-obj, fixed in generated code and manifest |

Create the parent directory beforehand. Reject existing output files, directories and links without overwriting. Arbitrary linker arguments, sysroots and general extra Object/library inputs are not provided. Select SQLite and subprocess archives with their dedicated options. Select a Clang environment with the target SDK, CRT and linker available.

## Responsibilities and observation

The annotated assembly and object file come from the same instructions. If a calculation gives an unexpected result, use `program.origins.json` in the table below to locate the source expression for the instruction.

```text
HIR → MIR → LIR → NativeProgram ┬→ program.origins.s
                               └→ program.o → Clang → executable
```

`native_build::generate` produces the files through `program.o`. `native_build::link::Request` takes the input files, target, driver, arguments, working directory and timeout, runs Clang and checks the result.

| Files | Contents |
| --- | --- |
| `manifest.json` | `cerune-native-build-v1` (v2 for subprocesses alone, v3 for SQLite, v4 for TCP, v5 for SQLite with TCP, v6 whenever the clock is linked), building/success/failed, Cerune version, target, limits, SSA choice and artifact list. Success is written only after final checks |
| `clock-runtime.c` | C11 source compiled by Clang and linked with `program.o` when the program reads `std:time`. The `clock_runtime` record contains the filename, size, SHA-256 and startup options. |
| `program.ceir`, `program.mir.txt` | HIR and baseline non-SSA MIR |
| `program.ssa*` (when selected) | SSA, its origin map, lowered MIR and map |
| `program.lir.txt`, `program.machine.txt` | LIR and typed instructions actually used for Object generation |
| `program.origins.s`, `program.o` | Annotated ASM and Object from the same instructions; no external assembler |
| `program.origins.json`, `program.object-map.txt` | OriginId→NodeId/SourceId/Span, MIR/LIR; instruction, symbol and relocation positions within the Object |
| `source-index.json`, optional `sources.json` | File IDs, names, user/standard-module origins and UTF-8 sizes; exact contents when requested |
| `runtime.json` | External symbols and target runtime conditions; Cerune runtime is generated inside the Object; SQLite and subprocess operations also link the selected static archives |
| `link-plan.json` | Resolved driver path, explicit target, input, argument array, cwd, stdin and environment policy |
| `version.*`, `link.*` | Raw stdout/stderr and exit code/termination reason/duration. Clang `-v` also records downstream linker selection and arguments |
| `program.link.map`, `link-result.json` | Downstream linker map and overall link result |

### Find an instruction in the object and the source

The `entries` in `program.machine.txt` list instructions, labels and constants in generation order. Count entries from zero and find the same `EntryId` in `program.object-map.txt`. Its `section`, `start` and `end` give the range of bytes in that object section, from the inclusive start to the exclusive end. Labels have equal start and end offsets. A section switch has `range: None`.

For example, the constant in `print("星星星星星星星星星星\0\r\n");` contains ten stars encoded as UTF-8 and three final bytes, 33 bytes in total. Instructions and symbols take one line each. Long `Data` entries wrap every 16 bytes. Count the three lines of 16, 16 and 1 bytes as one entry. In a Windows x64 build, `EntryId(14)` covered offsets 40 through 72 in `ReadOnlyData`.

When an instruction has a source location, look up the `OriginId` from `provenance.origins` under the same `id` in `program.origins.json` to find the file and source span. To find a linked address, look up the object's origin symbol in `program.link.map`. The machine listing and object map are human-readable reports whose format may change between versions.

Once object and annotated assembly generation succeed, the compiler creates the output directory. It writes `program.machine.txt`, `program.object-map.txt` and `program.origins.json` in sequence, using a 64 KiB buffer for one file at a time. Linking waits for the final flush to succeed. A write error may leave partial files in the directory. See the [Ribuné measurements](compiler-roadmap.en.md).

## Linking and execution requirements

Linux explicitly selects the target, `-pie`, `--no-undefined`, map and `-lm`. Windows selects the MSVC target and map. Query the version and verify a Clang driver. Invoke an argument array without constructing a shell command. Inherit the toolchain environment; Clang selects SDKs, downstream linkers and libraries and records them in verbose output. These logs do not capture the complete environment or guarantee reproducible builds or portability.

Exit 0 is insufficient: require an x86-64 executable header for the chosen target and a nonempty map. This is a minimal format check, not proof of arbitrary executable safety or semantics. Successful building does not imply executability on the current host.

Windows requires the selected MSVC/UCRT and Win32 environment; Linux requires the selected glibc, libm and ELF loader. No OS libraries or redistributable runtimes are bundled, and no minimum OS/glibc version is promised initially. [Initial Native release](native-release.en.md) separately records direct runtime requirements and distribution contents.

## Failures and verification

Option, compilation and Object-generation failures launch no tools and create no output directory. Later filesystem errors may leave an incomplete directory. Distinguish driver startup, version mismatch, nonzero link exit, timeout and invalid artifacts; link failures retain Object, logs and a failed manifest. Interruption or record-writing failure can leave building status. Anything other than success is incomplete; retries use a new output directory.

Tool stdin is null. On timeout terminate the dedicated process group (Unix) or driver descendants (Windows) and reap the driver. This is not a toolchain sandbox; the explicitly selected local tool is trusted.

On Windows/Linux compare baseline/SSA build→execution, exact existing emit output, arguments, limits, failure reasons and origins. Test failing/timed-out drivers, successful exit without output, syntax/type errors and existing-output preservation. See the [runnable example](../../examples/build_native/README.en.md).

Build retains `--call-depth-limit N` (default 128, range 1–128) in LIR, generated checks, and manifest call_depth_limit. This is not a physical stack/memory guarantee.

## File-connection records

`manifest.json` and `runtime.json` save the same `cerune-native-file-connection-v1` object in `file_connection`. Inspect the actual LIR selected for generation: file operations, including uncalled functions, set `enabled: true`; otherwise it is `false`. The check is shared with OS-connection generation, without inferring usage from source text or import names.

When a connection is generated, record the following fields.

| Field | Meaning |
| --- | --- |
| `startup` | `marker: --cerune-runtime-v1`, `file_root_option: --file-root`, `argument_delimiter: --`, `recognition: leading-marker-only` |
| `root_binding` | `execution-time-argument`: select the connection directory only through execution-time arguments |
| `missing_root` | `unconfigured-on-file-operation`: omission alone does not stop execution; a file operation does |
| `diagnostic_schema` | `file-v1` |
| `os_requirements` (Linux) | `connection: openat-directory-fd`, `read_reopen: /proc/self/fd`; reads require procfs |
| `os_requirements` (Windows) | `connection: nt-root-directory-handle`, `dynamic_library: ntdll.dll`, `dynamic_symbol: NtCreateFile`; a dynamic requirement separate from direct PE imports |

For `enabled: false`, save only schema and enabled. Neither the build output directory, an execution-time root, nor environment variables are embedded as connection settings. Build performs no file operation and opens no root. Reading metadata does not configure execution. Generation stages, Objects, and origins remain preserved.

[Release](native-release.en.md) validates and carries these records forward. The [file example](../../examples/files/README.en.md) covers baseline MIR/SSA build, release, and execution after relocation.

## Explicit subprocess runtime linking

Subprocess operations, including those in uncalled functions, require `--process-runtime <archive>`. See the [Native subprocess example](subprocess-native.en.md). No archive is discovered automatically.

| Saved or checked input | Behavior |
| --- | --- |
| Source archive | Regular file up to 128 MiB. Reject symlinks/reparse points, thin archives, empty archives, incomplete headers and Object members for a different target |
| Link input | Save the exact bytes read as `process-runtime.a` on Linux or `process-runtime.lib` on Windows and pass this copy to Clang |
| `process_runtime` | Record ABI name `cerune-process-v1`, version 1 and 32 Report words, target, original absolute path, saved name/size/SHA-256, system link arguments, execution-time configuration and Linux supervisor requirements |
| Record versions | v1 uses no additional archive, v2 uses subprocess alone, v3 links SQLite, v4 links TCP, v5 links both SQLite and TCP, and v6 includes a clock. The manifest, runtime and link plan record each selected runtime. |
| Link checks | Clang resolves required ABI symbols; check exit status, executable format and map. Archive header validation does not prove ABI implementation correctness |

System link arguments are the same fixed lists as the [ASM/Object linking instructions](subprocess-native.en.md). Arbitrary additional link arguments are not accepted. Failed links retain the archive, generated files, logs and failed manifest.

Build executes neither the program nor children. It embeds no connection JSON, registered executables or environment values, and bundles no Linux supervisor. At execution, pass `--cerune-runtime-v1 --process-config <json> --`; on Linux, explicitly name a separately supplied supervisor in that JSON. The source archive path is historical and is not reopened during release.

`build native` requires `--tcp-runtime <archive>` for programs containing TCP operations. Supply the endpoint configuration at execution. The [TCP distribution example](tcp-client.en.md#distribute-a-tcp-application) shows how to inspect the target, saved archive and Clang arguments.
