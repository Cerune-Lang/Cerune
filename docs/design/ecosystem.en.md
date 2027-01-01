# Cerune and related projects

[日本語](ecosystem.ja.md) · [Core roadmap](language-roadmap.en.md) · [Issue triage](issue-triage.en.md)

The [organization](https://github.com/Cerune-Lang) had 20 public repositories on 2026-12-20. Use the table to choose an application or tool to test a change to Cerune.

| Repository | Purpose and example check |
| --- | --- |
| [Cerune](https://github.com/Cerune-Lang/Cerune) | Language, IR, execution, generated code, standard modules and releases. Record the version tested by each application. |
| [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) | Install a published kit in GitHub Actions and check its SHA-256 and version. [Timings](ci.en.md) |
| [Paletta](https://github.com/Cerune-Lang/Paletta) | Run an approved example on HIR, MIR, SSA and VM. Compare each result with the plan and with the other routes. |
| [Luve](https://github.com/Cerune-Lang/Luve) | Search local manuals and select a Paletta case by name over MCP. [Example and limits](dogfooding-inputs.en.md) |
| [Repolarium](https://github.com/Cerune-Lang/Repolarium) | Read Git status across repositories. Compare Git CLI and libgit2, including failures and cleanup. [Compare HEAD at startup with the commit tested by CI](https://github.com/Cerune-Lang/Repolarium/blob/ad7cc4d87604bc5b52e2a267aa4dc48aa1c0878e/docs/ci.en.md). [Search diff lines](https://github.com/Cerune-Lang/Repolarium/pull/18) with string operations and [measure runtime and array usage on four routes](../../experiments/timing/README.en.md#comparing-diff-searches-in-repolarium). |
| [Sashimi](https://github.com/Cerune-Lang/Sashimi) | Produces ASM, ELF64 and COFF from typed x86-64 instructions. Check instructions and byte ranges by origin. |
| [Symnexa](https://github.com/Cerune-Lang/Symnexa) | ELF64 linker. Calculate relative addresses in Cerune and check instructions and their origins after linking. |
| [Ribuné](https://github.com/Cerune-Lang/Ribune) | Native compiler written in Cerune. Recompile its own functions and compare instructions, source expressions and stop reasons. |
| [LiseOS](https://github.com/Cerune-Lang/LiseOS) | Uses ld.lld by default. Compare x86-64 kernel boot results in Symnexa tests. |
| [Cisa](https://github.com/Cerune-Lang/Cisa) | Virtual CPU in Cerune. Use fixed-width 32-bit instructions to exercise memory, stack and I/O. |
| [Tint-St](https://github.com/Cerune-Lang/Tint-St) | Tint* uses the CLI on desktop and Wasm in browsers. Inspect compiler output and diagnostics. |
| [Cerune-vscode](https://github.com/Cerune-Lang/Cerune-vscode) | Syntax highlighting and snippets. Check editing examples when grammar or formatting changes. |
| [Tarot](https://github.com/Cerune-Lang/Tarot) | Web Wasm and Windows application. Compare UI calls, inputs and display. |
| [stelle](https://github.com/Cerune-Lang/stelle) | CLI RPG and browser preview. Replay an input sequence and check game state. |
| [Quantelia](https://github.com/Cerune-Lang/Quantelia) | Tensors with f32/f64 storage, shape checks and numeric operations. Record values, errors and failures. |
| [Nerune](https://github.com/Cerune-Lang/Nerune) | Cerune ML library and research on translation between programs, intermediate representations and networks. |
| [Parallax](https://github.com/Cerune-Lang/Parallax) | Compares output, exit status and stop reasons on generated programs with fixed seeds. |
| [Fracta](https://github.com/Cerune-Lang/Fracta) | Retains small cases for checking stops in checked arithmetic and indexing. Recheck positions and reasons. |
| [website](https://github.com/Cerune-Lang/website) | Guides for users. Check examples and commands against the indicated release. |
| [.github](https://github.com/Cerune-Lang/.github) | Organization profile. Maintain links to projects. |

## What runs with the published kits?

We used the same inputs with [v0.11.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.11.0) on Windows x64 and [v0.12.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.12.0) on Windows x64 and Ubuntu 24.04 x64 under WSL. Tests run registered HIR, MIR, SSA and VM cases. Checks use `project check` to validate sources and dependencies.

| Project revision | Operation | v0.11.0 result or first obstacle | v0.12.0 on both systems |
| --- | --- | --- | --- |
| [Sashimi `0f2a7a30`](https://github.com/Cerune-Lang/Sashimi/tree/0f2a7a300064c806c3586d908e3c3c76dd23c541) | Tests | Pass | Pass |
| [Sashimi `0f2a7a30`](https://github.com/Cerune-Lang/Sashimi/tree/0f2a7a300064c806c3586d908e3c3c76dd23c541) | Tests with `Cerune.object.test.toml` | binding-else | Pass |
| [Symnexa `671a23c7`](https://github.com/Cerune-Lang/Symnexa/tree/671a23c7cce8fbde841a1343f18150cc5bb68fa4) | Tests | `array_heap_limit` | Pass |
| [Ribuné `e5d406b0`](https://github.com/Cerune-Lang/Ribune/tree/e5d406b079ad1bddea30b27856381da31a48a09c) | Tests | Pass | Pass |
| [Ribuné `e5d406b0`](https://github.com/Cerune-Lang/Ribune/tree/e5d406b079ad1bddea30b27856381da31a48a09c) | Check `Cerune.bytes.toml` | `bytes::encode_u32_le` | Pass |
| [Paletta `6f74ba2c`](https://github.com/Cerune-Lang/Paletta/tree/6f74ba2caf956fc060acca9f0d680ab7381b27cf) | Tests | `str::slice` | Pass |
| [Luve `c9a09564`](https://github.com/Cerune-Lang/Luve/tree/c9a0956491688d4a6b7669f66c881442ecf35121) | Tests | `str::slice` in the pinned Paletta | Pass |
| [Cisa `b624f002`](https://github.com/Cerune-Lang/Cisa/tree/b624f002a3229208f3ebb070af30500493f828ec) | Tests | Pass | Pass |
| [LiseOS `63922ec2`](https://github.com/Cerune-Lang/LiseOS/tree/63922ec2eedc7366c790da0e1c22a2eecc9a049e) | Check | Pass | Pass |

Check out each linked commit and run the corresponding command from its root. Substitute the manifest or test file where indicated. Initialize the Git submodule for Luve. For the Ribuné byte check, prepare the Sashimi and Symnexa sources pinned by [its workflow](https://github.com/Cerune-Lang/Ribune/blob/e5d406b079ad1bddea30b27856381da31a48a09c/.github/workflows/native.yml).

```text
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
cerune project check --manifest Cerune.toml --allow-read .
```

Four checks passed on v0.11.0. All nine passed on each OS with v0.12.0. The Ribuné revision tested on v0.11.0 (`24cebf23`) and its merge (`e5d406b0`) have identical files. See [kit sizes and SHA-256 values](https://github.com/Cerune-Lang/setup-cerune/blob/24c96657c764d3f2a61749d9f3815464ad10cae2/kits.json), [CI timings](ci.en.md) and [how to check the next candidate](v1-readiness.en.md). Use project suites for linking and interactive behavior.

Development commit [`1cf49dad`](https://github.com/Cerune-Lang/Cerune/commit/1cf49dad7ed7fd65decccac6416f10ef6f3fcb0f) passed all nine checks on Windows. The [Windows kit from PR #614](https://github.com/Cerune-Lang/Cerune/actions/runs/50612600365) also passed all nine checks after extraction. Both this test kit and the v0.11.0 release report `0.11.0` with `--version`. The SHA-256 of the test archive (`.tar.gz`) is `29e0b70e5cea15ea17444b02d4ae2ae589c998d7239f2ff494f10c90c78bb2ae`.

### Test object generation and linking with one compiler

1. Use an empty directory per route. Run Sashimi’s [`object-pair`](https://github.com/Cerune-Lang/Sashimi/blob/0f2a7a300064c806c3586d908e3c3c76dd23c541/cerune/object_pair.ceru) to write caller and callee objects in ELF and COFF.
2. Give the two ELF objects to Symnexa’s [`pair-exec`](https://github.com/Cerune-Lang/Symnexa/blob/671a23c7cce8fbde841a1343f18150cc5bb68fa4/examples/pc32/README.en.md) in the same directory. Each of the four objects and `pair.elf` matched byte for byte across the four routes.
3. For the LiseOS image, the entry and load address `0xffffffff80001000`, alignment and 42 relocated bytes matched the Rust Symnexa output. On Linux we linked the same `first.o` and `second.o` with Clang. Each program exited with 37. A LiseOS boot test also needs data for the bootloader.

## Vary the Linux environment

The [optional container comparison](../../experiments/containers/README.en.md) ran 72 selected checks from Cordette, Paletta, Luve, Cisa and Nerune with kit v0.12.0 on both Ubuntu and Debian. Alpine lacked the kit's GNU loader. One example linked locally from the same Object ran successfully.

| Next question | Projects and method |
| --- | --- |
| At what stage do executables diverge? | Compare relocations and exit codes with Ribuné calls and Sashimi's two Objects. Verify Symnexa kernel ELF files with the LiseOS boot test. |
| Does the library version change file status? | Compare Git CLI and libgit2 output and cleanup in Repolarium's test repositories. |
| Can each route locate the same failing expression on different systems? | Compare output, stop reason and source range for fixed Parallax and Fracta cases. |
| Does the floating-point calling convention match? | Compare return bits on an external function from Whitebase. Keep performance measurements on the host. |

## GUI checks in applications

The [Repolarium board](https://github.com/Cerune-Lang/Repolarium/blob/main/docs/board.md) exercises Git in temporary working trees. The [six rendering experiments](../../experiments/gui/README.en.md) use code or data from individual projects in small test views.

| Example | Next check |
| --- | --- |
| Repolarium | Search a long diff, rescale the window and follow the selection. Reopen the view to check the saved theme. |
| stelle and Tarot | Replay key presses and timestamps. Compare movement and animation order. |
| Nerune Studio, Tint* and Cisa | Select a point or instruction and trace it to a value, source location or execution state. |
| LiseOS | Render the same figure into pixel buffers with different row strides using the portable drawing code. |
| Whitebase | Measure computation time, bytes transferred and peak memory by route with matching inputs and build settings. |

## Nerune research records

The [Nerune research overview](https://github.com/Cerune-Lang/Nerune/blob/main/docs/research-overview.ja.md) covers the bidirectional Rust compiler and Studio, Python and NumPy audits, PyTorch training experiments and Lean 4 checks. Keep model identities, training conditions, before and after values, and counterexamples in Nerune. Reduce any reproducible Cerune arithmetic difference to a small test with inputs and expected values.

## Comparing routes

| Question | Check |
| --- | --- |
| Did an optimization move the stop? | Run [Parallax](https://github.com/Cerune-Lang/Parallax/blob/99fbbec2afbcb8bbcb336331c758121312d6f4a8/README.en.md) with `--verify-ssa` and compare prior output, stop reason, expression byte span and events. |
| Can a small program reproduce it? | Try [five Fracta cases](https://github.com/Cerune-Lang/Fracta/blob/753ee76b/cases/expectations.json). Include the Cerune commit, inputs, route and stop location. |
| Where does the time go? | [Whitebase](architecture.en.md#whitebase) times prepared function calls on 36 routes. The [Cerune examples](../../experiments/timing/README.en.md) read the clock before and after a loop. |
