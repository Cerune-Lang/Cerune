# Compiler archive smoke tests

[日本語](README.md)

Compiler archives for GitHub Releases are built with cargo-dist 0.32.0. Pull requests also build these archives and run a short program using the extracted `cerune` executable.

## Install for your account

[Getting started](../../getting-started.en.md) covers downloads, verification, a first program, project creation, updates and removal. The v0.13.0 installers manage the following files.

| Method | Commands and files | Update and removal checks |
| --- | --- | --- |
| Windows Setup | Adds `%LOCALAPPDATA%\Programs\Cerune` and its `gui` directory to your user PATH. Clear the option to configure it yourself. | Checks the previous file list and SHA-256 to detect edited examples. Records which PATH entries it added and removes only those entries. |
| Linux and macOS `install --user` | Installs under `~/.local/share/cerune/kit` with links to `cerune` and `cerune-gui` in the sibling `bin` directory. | Checks installed files, links and settings. Move additional files and save edited examples before retrying. |

For [Bash](https://www.gnu.org/software/bash/manual/html_node/Bash-Startup-Files.html), `--path` uses `.bashrc` and the first existing file among `.bash_profile`, `.bash_login` and `.profile` (creating `.bash_profile` if needed). For [Zsh](https://zsh.sourceforge.io/Doc/Release/Files.html), it uses `.zshrc` when `ZDOTDIR` is unset or matches `HOME`. Keep your own settings outside the marked `Cerune PATH` block, which is checked on removal. For linked startup files, custom ACLs or extended attributes, install with just `--user` and configure PATH manually.

## Choose an installation directory

In an empty working directory, save `cerune-kit-0.13.0-<target>.tar.gz` and its matching `.sha256` file from [Releases](https://github.com/Cerune-Lang/Cerune/releases). For a development build, both files are in `artifacts-kit-<target>` from the same distribution run. Select a trusted source and check for corruption before extracting.

| OS | x64 | ARM64 |
| --- | --- | --- |
| Windows | `x86_64-pc-windows-msvc` | Unsupported |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |
| macOS | — | `aarch64-apple-darwin` |

Starting with v0.12.0, macOS packages target Apple Silicon. Intel Mac users can download the `x86_64-apple-darwin` kit from [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0).

Run these commands in PowerShell on Windows.

```powershell
$file = 'cerune-kit-0.13.0-x86_64-pc-windows-msvc.tar.gz'
if ((Get-FileHash $file -Algorithm SHA256).Hash -ne (Get-Content "$file.sha256" -Raw).Split(' ')[0]) { throw 'SHA-256 mismatch' }
tar -xzf $file
if ($LASTEXITCODE) { throw 'Extraction failed' }
.\cerune-kit\cerune.exe install .\cerune-0.13.0
if ($LASTEXITCODE) { throw 'Installation failed' }
.\cerune-0.13.0\cerune.exe doctor
```

On Linux and macOS, set `target` to the value in the table.

```sh
target=x86_64-unknown-linux-gnu
file="cerune-kit-0.13.0-$target.tar.gz"
if [ "$(uname -s)" = Darwin ]; then
  shasum -a 256 -c "$file.sha256"
else
  sha256sum -c "$file.sha256"
fi && tar -xzf "$file" &&
  ./cerune-kit/cerune install ./cerune-0.13.0 &&
  ./cerune-0.13.0/cerune doctor
```

`install` creates a new directory. Use `--without-gui` to omit the GUI and gallery or `--without-process-runtime` to omit the subprocess package. `doctor` recalculates SHA-256 for every file listed in the adjacent `cerune-kit.json`. A standalone compiler reports that no record is available for verification.

- `gui/` contains `cerune-gui` and `gallery/`, plus `cerune-print.exe` on Windows. For the [Studio walkthrough](../../../examples/gui/README.en.md), enter `gui/` and point `--program` at the compiler one directory above it.
- Windows and Linux x64 also get the [subprocess runtime](../process-runtime/README.en.md) under `process-runtime/`. Supply the Linux supervisor path at launch.
- Install updates side by side and switch executable paths when ready. Configure PATH manually if desired. Keep personal settings and projects outside the installation so you can remove an old version by deleting its directory. Retry interrupted writes in a new directory.

## Install only the compiler

Download `cerune-lang-<target>.zip` (Windows) or `.tar.xz` (Linux and macOS) and the matching `.sha256` from the [release](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.13.0). Verify the checksum, extract into an empty directory and add the directory containing the executable to PATH. The cargo-dist `.ps1` and `.sh` installers also install just the compiler. In a shared Cargo directory, update or remove only the Cerune executable.

## Build the compiler and GUI from source

Run these commands at the repository root. On Linux install libxkbcommon development files and XKB data as well.

```sh
cargo build --locked --release --features sqlite,gpu --bin cerune
cargo build --locked --release --manifest-path tools/gui/native/Cargo.toml --features gpu --bin cerune-gui
```

Default output directories are `target/release/` and `tools/gui/native/target/release/`.

## glibc on Linux

The Linux x64 and ARM64 compiler binaries in v0.6.0 and v0.7.0 reference symbols from `GLIBC_2.34`. Run `getconf GNU_LIBC_VERSION` on the destination system. For example, glibc 2.31 lacks the required symbols and the compiler cannot start. Both releases ran on Ubuntu 24.04 x64 with glibc 2.39.

For each archive, run `readelf --version-info ./cerune` with the path to the extracted executable to inspect version references. Smoke tests run a program on the target OS and CPU.

## Execution order

```mermaid
flowchart LR
    P[Plan release targets] --> B[Build four target archives]
    B --> S[Extract and execute on matching OS and CPU]
    B --> I[Build installers]
    S --> H[Upload to Release on tag runs only]
    I --> H
```

[The selection step](../../../scripts/release-matrix.cjs) checks the archives, checksums and runner mappings for all four targets. When [the CI check](../../design/ci.en.md) skips the Mac on a PR, the build, extraction tests and global installers all use the two Linux targets and Windows. Weekly runs, manual runs and release tags include Apple Silicon. Stable releases require regular CI on the tagged commit, all distribution tests and a successful file inventory.

| Trigger | Artifact destination |
| --- | --- |
| Pull request creation or update | GitHub Actions artifacts |
| Version tag push | GitHub Release after successful tests |

## Execution hosts

| Target | Runner | Format |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `windows-2022` | zip |
| `x86_64-unknown-linux-gnu` | `ubuntu-22.04` | tar.xz |
| `aarch64-unknown-linux-gnu` | `ubuntu-22.04-arm` | tar.xz |
| `aarch64-apple-darwin` | `macos-26` | tar.xz |

The script requires all four targets in the plan and checks their runner mappings. It also checks the executing OS and CPU. The macOS archive runs on Apple Silicon. The table describes CI test environments. The Windows candidate archive also passed startup/execution on Windows 11 Home 10.0.26100 ([test record and publication steps](../release-readiness.en.md)). Minimum supported OS versions will be established during publication preparation.

## Success criteria

1. Select exactly one Cerune archive for the target from the plan. Missing or ambiguous candidates fail.
2. Verify archive bytes against the SHA-256 file produced by the same build.
3. Extract into a new directory outside the checkout. Windows uses the system tar even when launched through Git Bash.
4. Run the extracted executable with `--help` and confirm the Cerune version recorded in the plan.
5. Write `print(7);` to a file and execute it with `cerune run`, requiring exit code 0, stdout `7\n` and empty stderr.

6. Create the bundled counter with `project init`, check the registered tests and launch plan, and run the named application with `-2` to check stdout `-1\n`.

The smoke test uses the absolute path of the extracted compiler. Its PATH is empty except during the native build, when Clang may invoke the system linker. Each command has a 60-second timeout. `observations.json` records the archive name, SHA-256, commands, status, stdout and stderr. Missing or damaged artifacts produce a recorded failure.

## Check the extracted compiler

On all four targets the [archive test](../../../scripts/compiler-archive-smoke.cjs) checks `cerune --version` against the release plan and runs these examples.

| Input | Expected result |
| --- | --- |
| [Read a name length](../../../examples/packet_fields.ceru) | HIR, MIR, SSA and VM print 港, then report a split character and a short header, in that order. |
| [Copy a packet](../../../examples/packet_counter.ceru) | Save IR and VM instructions and rename the source. Both images reproduce the full `u64` values, Japanese text, NUL and CR/LF. |
| [Array and string limits](../../../examples/project_limits/Cerune.test.toml) | Eight runs per case, including optimized SSA, check output at the exact limit. With one byte less, they check the reason, source location and output before the stop. |

## Replay files saved with v0.12.0

The [migration test](../../../tests/modules/upgrade_v012.rs) reads [IR 26](../../../tests/fixtures/images/hours.ir26.json) and [VM 21](../../../tests/fixtures/images/hours.vm21.json) produced by v0.12.0. The program prints 8 from the original array and 9 from the modified copy, then stops when reading a third element. Each extracted compiler also checks prior output, stop reason, source location and the [event sequence](../../../tests/fixtures/images/hours.jsonl).

```sh
cargo test --locked --test modules upgrade_v012::
```

After verifying the [release kit](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0) SHA-256, set `CERUNE_V012_BIN` to the absolute path of the extracted executable and append `-- --include-ignored` to the command. The test checks every byte of the IR and VM files produced by v0.12.0. For [nine saved examples](https://github.com/Cerune-Lang/Cerune/tree/v0.12.0/experiments/images) and [packet counter](../../../examples/packet_counter.ceru) it compares source runs on both compilers, playback of old files and new builds.

**Bundled modules** work from source in v0.12.0. v0.13.0 can save them and verify the bundled version and contents at load time. For example, opening an image saved before the `std:num` update with a compiler containing the new text prompts a rebuild in both `run-image` and `inspect-image`. Use trusted original project files, write a fresh image and compare its results with the earlier run.

## Run the v0.11.0 counter with a newer compiler

The [migration test](../../../tests/modules/upgrade_v011.rs) pins six inputs from the [v0.11.0 counter](https://github.com/Cerune-Lang/Cerune/tree/v0.11.0/examples/project) by SHA-256. It creates temporary copies with LF and CRLF endings.

```sh
cargo test --locked --test modules upgrade_v011::
```

| Input | Expected result |
| --- | --- |
| `Cerune.toml` and `Cerune.test.toml` | The plan hash matches and six runs pass across normal arithmetic, program arguments and overflow |
| `tests/overflow.ceru` | Print `counting`, then stop with `integer-overflow` at line 1, column 41 of `src/counter.ceru`. Check stdout, diagnostics and exit code with tracing on and off |
| `trace-v1` | Compare the calls to `main` and `next` and the stop. Each CR before a call adds one byte to its source position |
| [Copy app permissions](../../../examples/project_permissions/Cerune.permissions.toml) on Windows and Linux | Copy Japanese text, NUL and CRLF. After adding `ffi-targets`, the old SHA-256 must stop the app before it creates a file. A fresh approval must preserve the same bytes |

To compare the [released compiler](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) too, set `CERUNE_V011_BIN` to the verified executable's absolute path and append `-- --include-ignored` to the command above. The development `std:num` imports `std:num::limits` and `std:ascii`. This changes the `source_sha256` of `next-negative` in `project test --json`. The test verifies each version’s digest for each line ending and requires every other field to match. With the old digest, `project run count` stops before any output. Review the new inputs with `project check --manifest Cerune.toml --allow-read . --sources --json`. Pass the approved digest to `--source-sha256` and the argument `-2` yields `-1`. On Windows and Linux it also compares the full `project plan --json` for the file-only request. With the updated request, v0.11.0 reports the offset of `ffi-targets`.

### When the Linux loader stops before startup

Check the host with `getconf GNU_LIBC_VERSION`. Before startup, Linux archive tests inspect the extracted compiler with `readelf --version-info --wide`. The `glibc` field in `observations.json` contains the host version, all required glibc names and the highest numeric reference.

The x64 and ARM64 binaries for v0.11.0 both reference `GLIBC_2.34`. The x64 binary failed to start on glibc 2.31 in WSL and passed the migration test on Ubuntu 24.04 with glibc 2.39. Determine support from [actual execution tests](../release-readiness.en.md).

## Calling C functions in v0.8.0

The [archive test](../../../scripts/ffi-archive-smoke.cjs) builds the [C test functions](../../../tests/fixtures/ffi/probe.c) on each host and registers them with the unpacked compiler. It checks numeric arguments, a four-byte success, failure after two bytes and one release on HIR, MIR, SSA and VM. The `ffi` field in `observations.json` holds the call records that matched across all four routes.

## SQLite and TCP in v0.7.0

On all four targets the extracted compiler checks five SQLite value types and the table count. It runs the [packet example](../../../examples/sqlite/app/checked_packet.ceru) on HIR, MIR, SSA and VM and compares SHA-256 digests of the dependency lock, sources and stored rows.

## Distribution tests since v0.6.0

On x64 Windows and Linux, the same packaged compiler prints each release plan, builds the registered application, verifies the candidate, packages it, and runs the extracted executable.

| Application | Required tests | Matching candidate and extracted results |
| --- | --- | --- |
| `count` | Six runs. Four overflow routes check prior stdout `counting\n`, the stop reason and line 2, column 12 of `src/counter.ceru` | Argument `-2` produces `-1\n` |
| `line-size` | Three runs covering a UTF-8 line and EOF | Stdin `桜\r\n` produces `5\n` |

Both programs must exit with code zero and empty stderr. The Release workflow saves each application's candidate receipt, distribution receipt and tar.gz in `project-distributions-<target>`. The distribution receipt records SHA-256 for the candidate receipt, archive, extracted executable and build manifest.

For a release candidate, check the four compiler archive runs, the two project distribution artifacts, and the link/run results and catalog for both subprocess runtime targets in the Release workflow for the same commit. [Runtime distribution tests](../process-runtime/README.en.md)

## Local execution

Rust follows the repository's `rust-toolchain.toml`. Install cargo-dist 0.32.0, Node.js 24 and tar, then run from the repository. This example targets Windows x64.

```text
dist build --artifacts=local --target=x86_64-pc-windows-msvc
node -e "require('fs').writeFileSync('compiler-plan.json',require('child_process').execFileSync('dist',['plan','--output-format=json']))"
$env:CERUNE_SMOKE_CLANG = (Get-Command clang -CommandType Application | Select-Object -First 1).Source
node scripts/compiler-archive-smoke.cjs compiler-plan.json x86_64-pc-windows-msvc target/distrib C:/Temp/cerune-compiler-smoke
```

On x64 Linux, set the absolute Clang path with `export CERUNE_SMOKE_CLANG="$(command -v clang)"`.

The final argument names a new directory to create. On Linux/macOS, choose the matching target from the table and change the output path. If output placement changes, inspect `upload_files` from `dist build --output-format=json` and pass the directory containing the archives.

### Updating the workflow

[release.yml](../../../.github/workflows/release.yml) extends the cargo-dist 0.32.0 template with PR target selection and weekly tests. The `allow-dirty = ["ci"]` setting in `dist-workspace.toml` preserves the edits. The Release `plan` job removes this setting in a temporary copy, regenerates the upstream workflow and checks its SHA-256.

When updating cargo-dist or targets, remove the same setting in a temporary copy and run `dist generate --mode ci`. Compare with the previous template, incorporate the relevant changes and then update the digest in `plan`. Run `node --test scripts/release-matrix.test.cjs scripts/compiler-archive-smoke.test.cjs` from the repository root. After merging, start Release manually in Actions to verify all targets. See the [runtime bundle instructions](../process-runtime/README.en.md) for subprocess runtime candidates.

## Windows graphics in v0.9.0

The [archive check](../../../scripts/package-gui.ps1) extracts a companion ZIP and uses the compiler built in the same workflow. It compares two Studio frames with observation on and off, then renders a 96×54 PNG with the offline program. [Instructions](../../../examples/gallery/README.en.md)

## GUI packages for v0.13.0

The GUI starts on the CPU. Follow the [comparison guide](../../design/gpu-rendering.en.md) to select a GPU. The installed compiler runs both [TCP examples](../../../examples/network/README.en.md) on four routes each.

The [archive checks](../../../.github/workflows/compiler-archive-smoke.yml) replay Studio using the extracted GUI and a compiler from the same run. They compare the day and night frames with observation on and off. The [installed kit test](../../../scripts/package-kit.cjs) renders all 96 frames of Pulse, then checks the output and diagnostic when input stops inside the final frame.

| Target | Package and tests |
| --- | --- |
| Windows x64 | The [ZIP](../../../scripts/package-gui.ps1) includes `cerune-print`. The test also checks offline PNG rendering. |
| Linux x64 and ARM64, macOS on Apple Silicon | Check the [tar.gz](../../../scripts/package-gui-unix.py) SHA-256 and extracted files, then compare PNGs and saved settings without a display. |

The [Studio walkthrough](../../../examples/gui/README.en.md) gives commands for each OS. [#472](https://github.com/Cerune-Lang/Cerune/issues/472) tracks checks that still require hardware.

## Executable and setup icons

For MSVC builds on Windows, the Windows SDK's `rc.exe` embeds the [ICO](../../../scripts/windows/cerune.ico) into the compiler and GUI tools. [Inno Setup](https://jrsoftware.org/isinfo.php) 6.7 uses the same ICO for Setup and displays the [organization cat](../../images/assets/OrganizationIcon.png) in its wizard.

When updating the [product logo](../../images/assets/favicon.svg), run these commands from the repository root. The [converter](../../../scripts/windows/product-icon.cjs) packs nine sizes from 16 through 256 px into one ICO. Commit the changed artwork and ICO together.

```sh
npm install --prefix target/icon-tools --ignore-scripts --no-save --no-package-lock sharp@0.35.6
node scripts/windows/product-icon.cjs
```

[Windows packaging](../../../scripts/windows/package.ps1) uses the tested kit, Inno Setup and LLVM’s `llvm-readobj`. The [Windows installation test](../../../scripts/windows/smoke.ps1) runs on a disposable GitHub-hosted runner. The [Linux and macOS test](../../../scripts/test-user-install.cjs) uses a temporary home. Both run the [first project](../../../scripts/first-project.cjs) after installation.

## Release inventory

With [cargo-dist](https://axodotdev.github.io/cargo-dist/book/reference/config.html) the host job saves the final manifest. A [read-only job](../../../.github/workflows/release-inventory.yml) downloads the same files as the announcement and checks the 43 expected names, the manifest version, compiler and source digests, installer presence, archive hashes, the runtime catalog and commit. Missing files stop publication. Check the [delayed manifest test](../../../scripts/release-inventory.test.cjs) when changing the file list.
