# Cerune and related projects

[日本語](ecosystem.ja.md) · [Core roadmap](language-roadmap.en.md) · [Issue triage](issue-triage.en.md)

This inventory covers the [organization's](https://github.com/Cerune-Lang) 19 public repositories on 2026-12-15. The examples suggest checks when updating Cerune.

| Repository | Purpose and example check |
| --- | --- |
| [Cerune](https://github.com/Cerune-Lang/Cerune) | Language, IR, execution, generated code, standard modules and releases. Record the version tested by each application. |
| [setup-cerune](https://github.com/Cerune-Lang/setup-cerune) | Install a published kit in GitHub Actions and check its SHA-256 and version. [Timings](ci.en.md) |
| [Paletta](https://github.com/Cerune-Lang/Paletta) | Run an approved example on HIR, MIR, SSA and VM. Compare each result with the plan and with the other routes. |
| [Luve](https://github.com/Cerune-Lang/Luve) | Search local manuals and select a Paletta case by name over MCP. [Example and limits](dogfooding-inputs.en.md) |
| [Repolarium](https://github.com/Cerune-Lang/Repolarium) | Read Git status across repositories. Compare Git CLI and libgit2, including failures and cleanup. [Compare HEAD at startup with the commit tested by CI](https://github.com/Cerune-Lang/Repolarium/blob/ad7cc4d87604bc5b52e2a267aa4dc48aa1c0878e/docs/ci.en.md). |
| [Sashimi](https://github.com/Cerune-Lang/Sashimi) | Produces ASM, ELF64 and COFF from typed x86-64 instructions. Check instructions and byte ranges by origin. |
| [Symnexa](https://github.com/Cerune-Lang/Symnexa) | Experimental Rust ELF64 linker. Compare one relocation applied in Cerune against Rust. |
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

## Testing v0.9.1 with applications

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
