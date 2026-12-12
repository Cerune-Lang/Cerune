# Cerune and related projects

[日本語](ecosystem.ja.md) · [Core roadmap](language-roadmap.en.md) · [Issue triage](issue-triage.en.md)

This inventory covers the [organization's](https://github.com/Cerune-Lang) 16 public repositories on 2026-12-12. The examples suggest checks when updating Cerune.

| Repository | Purpose and example check |
| --- | --- |
| [Cerune](https://github.com/Cerune-Lang/Cerune) | Language, IR, execution, generated code, standard modules and releases. Record the version tested by each application. |
| [Repolarium](https://github.com/Cerune-Lang/Repolarium) | Read Git status across repositories. Compare Git CLI and libgit2, including failures and cleanup. |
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

## Nerune research records

The [Nerune research overview](https://github.com/Cerune-Lang/Nerune/blob/main/docs/research-overview.ja.md) covers the bidirectional Rust compiler and Studio, Python and NumPy audits, PyTorch training experiments and Lean 4 checks. Keep model identities, training conditions, before and after values, and counterexamples in Nerune. Reduce any reproducible Cerune arithmetic difference to a small test with inputs and expected values.

## Comparing routes

[Parallax examples](https://github.com/Cerune-Lang/Parallax/tree/356f357cb2bf347ef8ec7462e6bdd77410a6e7d7) include output before a stop and independent Python expectations. [Four Fracta cases](https://github.com/Cerune-Lang/Fracta/tree/41248121ca0cdcaf759e61b8d0972bbe4130f7da) exercise expected stops. Include the Cerune commit, inputs, route and stop location in reports to the core project. Whitebase is an optional external tool for timing comparisons.
