# Initial Native release

[日本語](native-release.ja.md) · [Issue #81](https://github.com/Cerune-Lang/Cerune/issues/81)

## Operation and scope

`cerune release native <build-directory> -o <new-directory>` packages a successful [Native build](native-build.en.md) as a distribution directory. It does not regenerate source or invoke Clang, the executable, or external inspection tools. Build and release are separate operations.

| Item | Initial contract |
| --- | --- |
| Input | Build directory with schema `cerune-native-build-v1` through `cerune-native-build-v6` and status `success` |
| Output | New directory with an existing parent. Reject existing destinations and output inside the input |
| Target, limits, SSA | Preserve build choices; release has no options to change them |
| Runtime | Require the target system runtime; no system libraries, SDKs or compilers bundled; preserve the selected subprocess and SQLite static archives as link inputs |
| Source contents | Preserve the build-time `--include-sources` choice; do not add or remove contents |
| Optimization | No compilation, relinking, stripping or optimization |
| Out of scope | IR/VM Images, compressed archives, installers, signatures, automatic publication, arbitrary library bundling/discovery |

The distribution format is a directory. External archive tools may package it, preserving contents and Linux execute permissions after extraction. This command is separate from GitHub releases of the Cerune compiler.

For v6, packaging checks the size and SHA-256 of `clock-runtime.c`, the external symbols and the records in `manifest.json`, `runtime.json` and `link-plan.json`. Replay the [timing example](../../examples/time/elapsed.ceru) with `program --cerune-runtime-v1 --clock-samples-ns 0,19 --`.

## Contents

| Path | Contents |
| --- | --- |
| `build/` | Every prescribed build file, byte-for-byte: executable, baseline HIR/MIR, selected SSA/LIR, typed instructions/Object, origins and link records |
| `release.json` | Schema `cerune-native-release-v1` (v2 for subprocesses alone, v3 for SQLite, v4 for TCP, v5 for SQLite with TCP, v6 whenever the clock is linked), status, target, relative entry path, source inclusion, per-file sizes and SHA-256; written last |
| `runtime-requirements.json` | Direct runtime requirements inspected without executing the binary, plus file, subprocess and SQLite connection requirements inherited from build |
| `SHA256SUMS` | One SHA-256 and relative path per line in the order listed in `release.json`, followed by a line for `release.json` itself |
| `README.md`, `README.en.md` | Target, invocation, dependency conditions, observation records and checksum meaning |
| `CERUNE-LICENSE-MIT`, `CERUNE-LICENSE-APACHE` | Cerune license texts; this does not assign a license to the user's program |

Packaging computes a SHA-256 from each file’s bytes and records the same digest in `release.json` and `SHA256SUMS`. The [packaging tests](../../tests/native_build/release.rs) read the files back, check the order and line count, and recompute the digests.

Run `build/program` on Linux or `build/program.exe` on Windows. The package retains the original build paths and linker choice for reference. Even when you omit source text, the package can contain literals, filenames and toolchain paths.

## Runtime inspection limits

| Target | Metadata inspected | Explicitly rejected |
| --- | --- | --- |
| Linux x86-64 | ELF64 PIE, entry, interpreter, DT_NEEDED and GNU symbol-version requirements (library, version, flags) | Wrong architecture, non-PIE, missing entry, missing/incomplete version requirements, RPATH/RUNPATH |
| Windows x64 | PE32+, entry, direct import DLLs and names with hints / ordinals, OS/subsystem header versions | Wrong architecture, DLL, missing entry, delay imports |

Goblin reads ELF/PE ([ELF API](https://docs.rs/goblin/0.10.7/goblin/elf/struct.Elf.html), [PE API](https://docs.rs/goblin/0.10.7/goblin/pe/struct.PE.html)). Never infer the target from the host; artifacts for another OS are inspected as bytes. The parser's internal dependency on 32-bit ELF types does not add Cerune 32-bit support.

The list does not check installed libraries. Transitive dependencies, dynamic loading and target-environment search results are not resolved. GNU version requirements and PE header versions are not certified minimum OS versions. Records contain `deployment_verified: false` and `transitive_dependencies_resolved: false`. Deployment and execution checks are separate work for the distributor.

The [Linux startup experiment](../../experiments/containers/README.en.md) runs an Ubuntu-linked executable on Debian and Alpine. It also links the same Object locally and compares the requested loader, libraries and output.

## Input checks and failures

Check build schema, successful status, target, selected options, prescribed inventory, link results/exit codes/target and runtime policy. Reject unknown artifact names, missing/extra files, symlinks/reparse points, malformed JSON and invalid executable formats. Manifest paths are not arbitrary copy instructions.

### File sizes and reads

[Packaging](../../src/native_release.rs) uses the following inclusive limits. The two groups each have a running total.

| Input | Per file | Counts towards |
| --- | ---: | --- |
| Machine listing, object map, annotated assembly, CEIR, MIR, SSA and LIR listings and maps, linker map | 2 GiB | 4 GiB of reports |
| `program.origins.json` | 256 MiB | Same 4 GiB |
| All other JSON, including the manifest, runtime settings and source index | 16 MiB | 512 MiB of other inputs |
| Executable, pre-link object, static archives, logs and remaining inputs | 128 MiB | Same 512 MiB |

The same limits apply to SSA listings and maps before and after optimization. For example, after [constant folding](ssa-constant-folding.en.md), the packager accepts up to 2 GiB each for `program.folded.ssa.txt` and `program.folded.ssa-map.txt`. The record of replacements, `program.fold.json`, has a 16 MiB limit.

[Report handling](../../src/native_release/reports.rs) keeps the file handles open across both passes. The origins parser checks the entire JSON document and discards each value after reading it.

```text
Open input → Check size, SHA-256 and JSON → All inputs pass
                                                 ↓
Rewind the same handle → Copy and recheck size and SHA-256
                                                 ↓
                              SHA256SUMS → release.json
```

A size error identifies the file, byte count and applicable file limit or remaining bytes. The output directory is created once validation succeeds. A change during the copy or a write failure may leave partial files. Retry in a new directory.

Keep the inputs fixed during packaging. Check the `success` status in `release.json` and every file digest before distributing the result. Authenticating the original build requires a separate mechanism such as a signature.

## Verification and next stage

On Windows/Linux, build, package, relocate and execute the example with known results already compared with IR/MIR/VM. Cover baseline/SSA, included/omitted sources, byte-for-byte preservation, hashes, direct dependencies, inconsistent/missing records and existing-output preservation. Commands are in the [example](../../examples/build_native/README.en.md).

This change completes the initial distribution mode requiring a target system runtime. IR/VM Images, broader portability and library bundling remain separate work. See the [roadmap](language-roadmap.en.md) for recursion and limited file-I/O progress.
Release preserves build call_depth_limit unchanged. Missing legacy records are not filled with a default; release.json records null (unknown). Present values must be integers in 1–128.

## File-connection inheritance and compatibility

Compare `file_connection` in the build manifest and runtime records, and require an exact known contract for the selected target before creating output. Carry the validated value into `release.json` and `runtime-requirements.json`, while copying the original build files unchanged.

| Input records | Handling |
| --- | --- |
| Both contain the same known contract | Validate enabled and OS requirements, then preserve the value |
| Neither contains a record (older build) | Save null in both outputs as unknown; infer neither non-use nor defaults |
| One missing, unequal values, null, invalid types, unknown versions/fields, or requirements for another target | Reject before creating output |

The distribution's Japanese/English README includes explicit-root startup, unconfigured stopping behavior, and OS requirements. When both file and subprocess connections are disabled, explain that the startup marker is not interpreted; for older builds, explain that requirements are unknown. Never create, connect, or discover a root from the recorded metadata.

The procfs and NtCreateFile requirements are Cerune generation-time records, separate from direct dependencies extracted from the executable. Release does not verify the deployment OS and retains `deployment_verified: false`. Record consistency is not proof of semantic correspondence with a modified executable or of authenticity.

Tests build/release the file example through baseline MIR and SSA, move the distribution, and execute using a new explicit root. Compare output and saved bytes with HIR/MIR/SSA/VM; also verify missing configuration, existing-file rejection, failure origins, legacy records, and inconsistent records.

## Packaging builds containing subprocesses

For v2 builds, require identical `process_runtime` records in manifest/runtime/link-plan and validate archive size/SHA-256/target, ABI version, fixed link arguments and input names, execution-time configuration and Linux supervisor requirements. Reject inconsistencies before creating output. Do not retrofit subprocess dependencies into v1 or invent missing records.

Preserve `process-runtime.a` or `process-runtime.lib` unchanged in `build/`, the file inventory and SHA256SUMS. Release remains possible after moving or deleting the original archive. This is a static link input already used, not a dynamic library to install at execution.

`release.json` uses `cerune-native-release-v2` and `runtime-requirements.json` uses `cerune-native-requirements-v2`; both retain the same dependency record and `target-system-runtime+process-runtime-v1` policy. `libraries_bundled: true` describes the saved static archive; `system_libraries_bundled: false` excludes OS libraries. Direct executable dependencies are still inspected without execution.

Distribution READMEs explain `--cerune-runtime-v1 --process-config <json> --`, Unconfigured without settings, combining a file root, and supplying a separate Linux supervisor. JSON, registered programs, environment values and the supervisor are not automatically bundled. On Linux, set `linux_supervisor` in the configuration JSON to the absolute path of `bin/cerune-process-supervisor` from the [runtime package](../distribution/process-runtime/README.en.md).

Windows/Linux tests build/release the existing subprocess example through baseline MIR and SSA, relocate the distribution and compare execution with four executors. They also cover deleting the original archive, rejecting changed records/archive bytes, and release/relocated execution without PATH.

## Distribute a SQLite program

For a v3 build, release checks the saved SQLite archive against `db_runtime` in `manifest.json`, `runtime.json` and `link-plan.json`. It verifies the target, ABI, SHA-256 and linker arguments before writing the distribution. `runtime-requirements.json` describes how to pass `--db-config` at execution. When the same archive supplies SQLite and subprocess calls, both records refer to the same file in `build/`. [Build and execution example](sqlite.en.md)

## Distribute a TCP program

`release native` checks the target, size and SHA-256 recorded in `tcp_runtime` against the saved archive. The same record appears in `release.json` and `runtime-requirements.json`. Supply the endpoint configuration on the receiving machine. [TCP distribution example](tcp-client.en.md#distribute-a-tcp-application)

A v5 distribution records both `db_runtime` and `tcp_runtime`. When the same archive supplies both, the records identify the same file and SHA-256.
