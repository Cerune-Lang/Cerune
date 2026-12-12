# Issue inventory and next steps, 2026-12-13

[日本語](issue-triage.ja.md) · [Roadmap](language-roadmap.en.md) · [Live list](https://github.com/Cerune-Lang/Cerune/issues?q=is%3Aissue+is%3Aopen)

The [v0.9.1 tracker](https://github.com/Cerune-Lang/Cerune/issues/472) links OS checks and release preparation. The table lists each of the 37 open issues on this date once. [#337](https://github.com/Cerune-Lang/Cerune/issues/337), [#371](https://github.com/Cerune-Lang/Cerune/issues/371) and the [initial Repolarium study #456](https://github.com/Cerune-Lang/Cerune/issues/456) are complete.

| Issue | Status | Suggested update |
| --- | --- | --- |
| [#472](https://github.com/Cerune-Lang/Cerune/issues/472) | v0.9.1 overview | Start with interactive Linux windows in the [roadmap](language-roadmap.en.md). Link completed work to PRs and test results. |
| [#469](https://github.com/Cerune-Lang/Cerune/issues/469) | Rendering performance in interpreters | [#470](https://github.com/Cerune-Lang/Cerune/pull/470) added per-example timing to CI. Measure number formatting and array operations in HIR, MIR, SSA and the VM. |
| [#338](https://github.com/Cerune-Lang/Cerune/issues/338) [#339](https://github.com/Cerune-Lang/Cerune/issues/339) [#340](https://github.com/Cerune-Lang/Cerune/issues/340) | Partial. Projects, tests and CLI | Link examples for locks, permissions, test matrices and distribution plans to each parent. Track discovery rules and output for external tools. |
| [#341](https://github.com/Cerune-Lang/Cerune/issues/341) [#342](https://github.com/Cerune-Lang/Cerune/issues/342) | Partial. Standard APIs and failures | Document Option, Result and attempt coverage. List when callers can continue and what changes persist. |
| [#89](https://github.com/Cerune-Lang/Cerune/issues/89) [#173](https://github.com/Cerune-Lang/Cerune/issues/173) | Update. I/O and application tests | Link arguments, numeric parsing, files, processes, DB and TCP. Run generation, saving, execution and comparison from a fixed seed. File concrete gaps. |
| [#243](https://github.com/Cerune-Lang/Cerune/issues/243) | Recheck scope. Binary I/O | [ELF read/write tests](file-io.en.md) exist. Check Symnexa executable comparisons and LiseOS boot evidence against outstanding requirements before closing. |
| [#104](https://github.com/Cerune-Lang/Cerune/issues/104) [#118](https://github.com/Cerune-Lang/Cerune/issues/118) [#153](https://github.com/Cerune-Lang/Cerune/issues/153) | Continue. Effects and records | Reuse isolated databases and peers. Track sensitive data, published files, input limits and generated C checks. |
| [#161](https://github.com/Cerune-Lang/Cerune/issues/161) [#258](https://github.com/Cerune-Lang/Cerune/issues/258) | Partial. Web and Native | Start with WAT i32/f64 exports. Test additional types, CLI support and Tarot reproductions independently. |
| [#254](https://github.com/Cerune-Lang/Cerune/issues/254) [#255](https://github.com/Cerune-Lang/Cerune/issues/255) [#256](https://github.com/Cerune-Lang/Cerune/issues/256) [#257](https://github.com/Cerune-Lang/Cerune/issues/257) | GUI studies | #254 covers event order, #255 language support, #256 presentation options and #257 OS integration. Use the [existing input and replay examples](gui.en.md) to study cancellation and shutdown. |
| [#88](https://github.com/Cerune-Lang/Cerune/issues/88) [#105](https://github.com/Cerune-Lang/Cerune/issues/105) [#198](https://github.com/Cerune-Lang/Cerune/issues/198) [#306](https://github.com/Cerune-Lang/Cerune/issues/306) | Proposals. Arithmetic and syntax | Compare wrapping use cases to checked arithmetic. Ordinary infer omission and else if work. Review iteration, conditional expressions, comments and braces separately for parsing, formatting and origins. |
| [#60](https://github.com/Cerune-Lang/Cerune/issues/60) [#94](https://github.com/Cerune-Lang/Cerune/issues/94) | Partial. Observing transformations | Link SSA and LIR examples. Track pass mappings and which artifacts to retain. |
| [#103](https://github.com/Cerune-Lang/Cerune/issues/103) [#133](https://github.com/Cerune-Lang/Cerune/issues/133) [#268](https://github.com/Cerune-Lang/Cerune/issues/268) | Continue. Implementation and measurement | Compare check and run decisions. Measure array, string and SSA time and memory before refactoring repeated code. |
| [#81](https://github.com/Cerune-Lang/Cerune/issues/81) | Partial. Artifacts | Native executables and distribution records exist. Track validation and compatibility for saved IR and VM programs. |
| [#92](https://github.com/Cerune-Lang/Cerune/issues/92) | Upstream check. QBE | Retest [Windows arguments](qbe-windows.en.md) with a minimal example. Record the upstream release and commit. |
| [#131](https://github.com/Cerune-Lang/Cerune/issues/131) | Study. Differential tests | Keep the independent Parallax oracle. Try typed generation and shrinking failing cases. |
| [#235](https://github.com/Cerune-Lang/Cerune/issues/235) [#249](https://github.com/Cerune-Lang/Cerune/issues/249) | Research. Self-hosting | Try rebuilding from Rust and selecting a small set of comparisons per PR. |
| [#284](https://github.com/Cerune-Lang/Cerune/issues/284) [#244](https://github.com/Cerune-Lang/Cerune/issues/244) | Design. CPU and OS | RV64 depends on Sashimi encoding. Start LiseOS I/O with device, permissions and observation requirements. |
| [#93](https://github.com/Cerune-Lang/Cerune/issues/93) [#325](https://github.com/Cerune-Lang/Cerune/issues/325) | Research. Circuits and pre-link transforms | Compare circuits with CPU results. Check object transformations against original instructions and origins. |

## Follow-up work

1. Build on the [FFI checks](runtime-roadmap.en.md) for v0.10.0. Test registration, reentry, late results after cancellation and shutdown order. Send a live request once and replay the response for other routes.
2. **Record glibc requirements for Linux archives**. Inspect version references in both x64 and ARM64 binaries and run on agreed supported systems.

## Related project references

- [Sashimi#11](https://github.com/Cerune-Lang/Sashimi/issues/11) covers RV64I and ELF. [Sashimi#2](https://github.com/Cerune-Lang/Sashimi/issues/2) tracks a Cerune port. Share instruction byte comparisons.
- [Nerune#1](https://github.com/Cerune-Lang/Nerune/issues/1) studies model editing, [Nerune#2](https://github.com/Cerune-Lang/Nerune/issues/2) compares operation sequences and [Nerune#3](https://github.com/Cerune-Lang/Nerune/issues/3) explores capacity for adding functions. Keep experimental conditions and counterexamples in Nerune.
- [stelle#17](https://github.com/Cerune-Lang/stelle/issues/17) tracks image assets in the game repository.
