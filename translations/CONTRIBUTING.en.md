# Contributing

[日本語](../CONTRIBUTING.md) | English

Thank you for your interest in Cerune. Bug reports, tests, documentation fixes, small improvements, and verification experiments are welcome. Cerune is an experimental language developed as a personal project, so its specification and implementation may change.

Please also read the [Code of Conduct](CODE_OF_CONDUCT.en.md) before participating. You do not need to understand every execution route or internal representation before contributing.

## Getting Started

- See the [README](../README.en.md) for usage and the [examples](../examples/README.en.md) for language features.
- The [language reference](../docs/reference/language.en.md), [CLI reference](../docs/reference/cli.en.md), and [design docs](../docs/README.en.md) describe the current specification and design decisions.
- Check the [roadmap](../docs/design/language-roadmap.en.md), [milestones](https://github.com/Cerune-Lang/Cerune/milestones), and [existing issues](https://github.com/Cerune-Lang/Cerune/issues) before starting. For larger features or design changes, please discuss the approach in an issue first.

## Development Principles

Cerune prioritizes keeping the meaning of a program and its transformation into executable representations observable. Preserve the following properties where relevant to your change.

- Resolve semantics and types in the frontend. Show where each backend translates the operations it receives.
- Keep evaluation order, arithmetic rules, value copying and updates, stop conditions, and external operations consistent across supported execution routes. Document differences in supported features.
- Preserve the correspondence between source code, IR, and generated code. Do not use `Synthetic` to replace lost origin information.
- Separate observation from control. Observing a program must not change its semantics or execution state.
- Treat optimization as an explicit, observable stage.
- Distinguish implemented features, design proposals, and the scope of verification.

See the [compiler architecture](../docs/design/architecture.en.md), [observability contract](../docs/design/observability.en.md), and [output routes and targets](../docs/design/targets.en.md) for details.

## Reporting Bugs and Proposing Changes

When opening an issue, please include as much of the following as possible:

- What you tried (the command, a minimal `.ceru` reproducer, and required inputs)
- Expected behavior versus actual output, exit status, and error messages
- Cerune version or commit, operating system, and architecture
- Relevant execution route, target, options, and external tool versions, if known
- For differences between routes, the observed difference and relevant diagnostics, IR, or traces, if available

Cerune has four executors: direct HIR execution (`run` / `run-ir`), MIR (`run-mir`), SSA (`run-mir --ssa`), and VM (`run-vm`). It also has C, LLVM, QBE, WAT, and Native code generation routes. You do not need to test every route. The [CLI reference](../docs/reference/cli.en.md) explains stop diagnostics, `--trace`, `observe`, and the generation routes.

Observation artifacts may contain source text, paths, or other data. Check them before sharing and remove secrets or data that cannot be made public. For security concerns, do not open a public issue. Follow [SECURITY.md](../SECURITY.md) to report them privately.

## Development Environment

Development uses Git, Rust, and Cargo. The toolchain version is pinned in [rust-toolchain.toml](../rust-toolchain.toml).

```sh
git clone https://github.com/Cerune-Lang/Cerune.git
cd Cerune
cargo run --quiet -- run examples/floating_point.ceru
```

Basic execution does not require an external C compiler. Depending on the generation route or verification task, you may need Clang/GCC, QBE, WABT, Node.js, and the target OS linker or SDK. See the [external tools in the README](../README.en.md#external-tools) for details.

Tests using LLVM require Clang with opaque-pointer (`ptr`) support. On Linux/WSL, for example, check Clang 18 as follows. Adjust the path to your environment.

```sh
export CERUNE_TEST_LLVM_CLANG=/usr/bin/clang-18
bash scripts/check-llvm-toolchain.sh
cargo test --lib
```

The [preflight check](../scripts/check-llvm-toolchain.sh) prints the version and compiles a small LLVM IR module. `bash scripts/test.sh` also runs it when Clang is available or explicitly configured. An incompatible compiler or a missing explicitly configured executable is not treated as a passing test or silently skipped. The environment variable applies to the current shell; set it again in a new shell.

## Tests and CI

Basic checks before and after code changes:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

Run tests relevant to your changes.

| Purpose | Command |
| --- | --- |
| Expected results of examples | `cargo test --test examples` |
| CLI output, including execution traces | `cargo test --test execution_output_cli` |
| C declarations, dynamic calls and cleanup (requires a C compiler) | `cargo test --locked --test modules ffi::` |
| SQLite executor tests | `cargo test --locked --features sqlite --test sqlite` |
| CI gate and timing calculations | `node --test scripts/check-ci-gate.test.cjs scripts/ci-timing.test.cjs` |
| Formatting, Clippy, and all test targets (Bash/WSL) | `bash scripts/test.sh` |

For changes affecting execution or code generation, compare expected results across the relevant routes, including stop reasons, source locations, and execution traces where appropriate. For bug fixes, add a regression test that detects the original problem where possible. When comparing runs with external side effects, use equivalent inputs and environments and isolate output locations and other affected resources.

[CI](../.github/workflows/ci.yml) covers supported routes on Linux, Windows, and macOS, as well as Lean verification, host calls, subprocesses, runtime distribution checks, and more. The `ci-gate` aggregates the results of the required job groups within CI. [Dependency Review](../.github/workflows/dependency-review.yml) checks for newly introduced known vulnerabilities of high or critical severity.

See [CI jobs and timing](../docs/design/ci.en.md) for test placement and comparison commands. For an expected stop, compare the reason, source location and all prior output. For a test that uses an external tool, record whether the tool was enabled.

Some integration tests require external tools or specific operating systems. You do not need to set up every environment. Describe checks you could not run locally, skipped checks, and the reasons in your PR.

### Reduce disk use during tests

For this build only, use the same settings as the [CI tests](../.github/workflows/ci.yml) to disable incremental compilation and limit [debug information](https://doc.rust-lang.org/cargo/reference/profiles.html#debug) to file names and line numbers.

```sh
cargo --config "profile.dev.debug='line-tables-only'" --config profile.dev.incremental=false test --locked --lib
```

On Windows, MSVC stores line information in [`.pdb` files](https://doc.rust-lang.org/rustc/codegen-options/index.html#split-debuginfo). Use the usual `cargo test --lib` to inspect variables and arguments in a debugger.

The argument tests in `cargo test --test standard_input` remove their `target/cerune-arguments-*` directories on exit, but if the OS kills the test process, directories containing `program.exe` or `program.wasm` may remain.

### Reuse build output across worktrees

Use these commands for trusted worktrees of the same clone. As with Cargo, build scripts run from the selected checkout.

```sh
node scripts/cargo-cache.cjs status
node scripts/cargo-cache.cjs check --locked --lib
node scripts/cargo-cache.cjs test --locked --test observation_cli
```

[The script](../scripts/cargo-cache.cjs) stores output under `.cerune-cargo-cache/` in the main checkout, keyed by the Rust and Cargo versions, host, target and profile. On switching worktrees it uses `cargo clean --frozen -p …` for the local packages so even older source files are rechecked. Cargo can reuse downloaded dependencies. Use `cargo fetch --locked` to fetch them in advance. Use regular Cargo for custom output paths or compiler overrides.

`status` lists entries and marks cleanup candidates as `would-prune`. Starting a build removes other entries last used at least 30 days ago if their ownership records check out and they contain no links or active locks. Keep measurements and release artifacts outside this directory. Concurrent use of the same entry stops the second invocation. If a crash leaves an empty `.lock` directory, verify that all processes using that entry have exited before removing just that empty directory.

## Verification and Technical Experiments

In addition to language implementation changes, differential testing across execution routes, comparisons with semantic models, observation of generated code, and performance measurements are welcome. When adding a directory under `experiments/`, describe its purpose and link to the directory, instructions or source from both the [English](../experiments/README.en.md) and [Japanese](../experiments/README.md) indexes. Run `node scripts/check-docs.cjs` after `git add` to check coverage.

Record the target commit, operating system and architecture, tool versions, inputs and seeds (where used), reproduction steps, expected results or baselines, observed results, and verification scope. Results that contradict a hypothesis or cannot be reproduced are also useful for future work.

State which inputs you tested and what the results establish. Put detailed steps in the experiment’s README or a design guide linked from the index.

## Documentation

When changing specifications or design decisions, update the corresponding Japanese and English documents, and examples and expected results where appropriate. The [documentation index](../docs/README.en.md) describes translation pairs and link checks.

With Node.js installed, run the following from the repository root:

```sh
node scripts/check-docs.cjs
node --test scripts/check-docs.test.cjs
```

Automated checks cover local links, translation pairs, and related conventions. Also check that the Japanese and English content agrees and accurately describes the current implementation.

## Pull Requests

- Keep each PR focused on one purpose where possible.
- Explain what changed and why, which commands or tests you ran, and any related issues.
- For changes affecting execution or code generation, add or update relevant tests, examples, and documentation.
- Be clear about checks you could not run and any known limitations.
- Share only necessary observation artifacts and experiment logs, and check that unintended generated files or secrets are not committed.

Small fixes and questions are welcome, too.
