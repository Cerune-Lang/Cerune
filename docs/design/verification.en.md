# What to compare in a test

[日本語](verification.ja.md) · [CI jobs and commands](ci.en.md) · [Readiness checks](v1-readiness.en.md) · [Verification discussion in #700](https://github.com/Cerune-Lang/Cerune/issues/700)

A compiler change can generate different instructions for the same program. Start with a concrete input and work out what the user should still see. Predict which steps will change, then compare that prediction with the actual differences. The examples below use existing tests in Cerune and related projects.

## Check an array copy

What should the last two lines of [this example](../../tests/fixtures/dynamic-arrays/source.ceru) print?

```ceru
mut values: [i64] = array_copy([1, 2]);
saved: [i64] = values;
values[0] = 9;
print(values);
print(saved);
```

The [dynamic array rules](../reference/language.en.md) let you update a value independently after copying it into another variable. The first line should therefore show `[9, 2]` and the second `[1, 2]`. A shared mistake in the copy operation could make every route print `[9, 2]` on the second line. Working out the expected value by hand catches that mistake even when the routes agree.

Run the [array test](../../tests/dynamic_arrays.rs) from the repository root.

```sh
cargo test --locked --test dynamic_arrays examples_and_generated_steps_match_checked_artifacts -- --nocapture
```

| What to compare | Question it answers |
| --- | --- |
| The two expected lines and results from HIR, MIR, SSA, MIR lowered from SSA, and the VM | Can we still read the original and copied values in the intended order after each transformation? |
| Generated text and [checked-in IR, bytecode, C, LLVM, QBE and WAT](../../tests/fixtures/dynamic-arrays) | Where did instructions, origin labels or calls to helper functions change? |
| Executed output from external toolchains and HIR output | Does the program still produce those values after compilation and linking in the selected environment? |

Check the log for the routes that actually ran. For instance, the [C test](../../tests/support/c_arrays.rs) reports a skip when the default compiler is unavailable. Set `CERUNE_TEST_CC` to require the selected compiler.

The [reproducibility test](../../tests/observation_bundle.rs) generates two bundles for each target OS. It compares the source information, HIR, MIR and assembly in both bundles byte for byte with individual `emit-*` outputs. Comparing [linked executables](native-build.en.md) also requires checking the linker and SDK versions.

## Check copy independence across inputs

The [regular test](../../tests/dynamic_arrays/properties.rs) updates all ten positions across arrays of lengths 1–4. An extra test combines 32 cases of lengths 1–8 in one program. A Rust `Vec` clone supplies the expected original and the result of replacing one element with a guaranteed different value. Run all 32 cases for seed 755, then isolate the last one.

```sh
export CERUNE_TEST_ARRAY_SEED=755
cargo test --locked --test dynamic_arrays properties::seeded_copy_updates -- --ignored --exact --nocapture
export CERUNE_TEST_ARRAY_CASE=31
cargo test --locked --test dynamic_arrays properties::seeded_copy_updates -- --ignored --exact --nocapture
unset CERUNE_TEST_ARRAY_CASE CERUNE_TEST_ARRAY_SEED
```

Cases are numbered 0–31. Selecting one prints a standalone source program to stderr. For failures that depend on earlier calls, clear the case selection and replay the batch in order. Scheduled and manual Linux CI use the workflow run number as the seed. Report the commit, platform and tool versions, seed, case, command, routes exercised and the first differing output.

## Inspect complete generated code

Read [integer addition](../../tests/fixtures/observation/i64-addition/expected), dynamic arrays and annotated origin samples directly. For 34 other examples the [archives](../../tests/fixtures/observation/snapshots) group C, LLVM, QBE, WAT and assembly by backend. The [CLI tests](../../tests/observation_cli.rs) compare complete decoded text with actual output and check successful exit, empty stderr and UTF-8.

```sh
node scripts/observation-snapshots.cjs check
node scripts/observation-snapshots.cjs unpack target/review-outputs
cargo test --locked --test observation_cli
```

`check` verifies the SHA-256 of every decoded file against the manifest. Give `unpack` a new directory under an existing parent. For example, compare `target/review-outputs/functions/expected/c.c` with generated C. After reviewing a change as described below, edit the extracted files and run `node scripts/observation-snapshots.cjs pack target/review-outputs`. Review the changed names in the `SHA256SUMS` diff and rerun the checks above. Packing and extraction work offline without Git history or a compiler.

## When to update expected results

1. **Describe the intended change first.** For example, if a pass removes a redundant copy, identify which copy can go and when the original and updated values are read.
2. **Locate the first difference.** Compare [successive outputs](ir-stages.en.md) with identical source, inputs, target OS and options. For optimization work, keep the input to the pass and check [the changed instructions and preserved source locations](ssa-constant-folding.en.md).
3. **Update only the files whose differences you can explain.** For an intended code generation change, rerun the original output and failure checks. For an agreed change in language behavior, cite the specification and migration plan and recalculate the expected values. If a difference is unexplained, retain the previous expectation and reduce the input until the cause can be reproduced.

When testing whether a new reader can open an older file, the original file is the input. Add examples of new formats alongside it and keep exercising the old reader paths.

## Check where execution stopped

```sh
cargo test --locked --test short_circuit
cargo test --locked --test ssa_executor runtime_failure_matrix_preserves_codes_origins_and_prior_output
cargo test --locked --test modules old_images_keep_copy_semantics_output_and_failure_origin
```

- [Short circuits](../../tests/short_circuit.rs). In `false && (1 / 0 > 0)` the right operand is skipped. Changing the left operand to `true` reaches the division. Both expressions require type checking on the right. The tests also check call order and the origins of bytecode branches.
- [SSA execution](../../tests/ssa_executor.rs). The test inserts `print(7);` before a failing example. It compares the reason, location and output up to the failure across routes and checks the result before and after conditional constant propagation.
- [Reading older files](../../tests/modules/upgrade_v012.rs). The [IR 26](../../tests/fixtures/images/hours.ir26.json) and [VM 21](../../tests/fixtures/images/hours.vm21.json) files from v0.12.0 print `朝\0\r\n\n8\n9\n` before stopping with `array-index-out-of-bounds`. With tracing on and off, the test expects exit code 1, node 4 and source bytes `84..97`. With tracing on, it also compares the [recorded events](../../tests/fixtures/images/hours.jsonl).

The [Lean and K examples](lean-k-verification.en.md) include a mutation test. A deliberately changed rule always evaluates the right operand. For input 254 both rules produce overflow, but different additions fail. Checking the location detects the mistake. The functions and hypotheses of each proof determine its scope. Execution tests check the caller's output.

## Choose a comparison for the application

| Question | Evidence and reasoning |
| --- | --- |
| Did instructions execute in order? | In [Cisa](https://github.com/Cerune-Lang/Cisa/pull/8), buttons change from binary 011 to 110. The newly pressed bits are 100 and the bits pressed at either time are 111. Check outputs 4 and 7 and the registers just after each output instruction. |
| Does execution start in the same place if addresses differ? | In the [LiseOS comparison](https://github.com/Cerune-Lang/Cerune/issues/244#issuecomment-8123628595), two linkers placed the code 4 KiB apart. For this loop both entry points were 80 bytes into the code and all 117 code bytes matched. Programs with embedded absolute addresses need target checks as well. [QEMU and GDB](https://github.com/Cerune-Lang/LiseOS/pull/7) check whether execution reaches `main`. |
| Can a working program be saved and replayed? | The [Nerune investigation](https://github.com/Cerune-Lang/Cerune/issues/81#issuecomment-8123246101) found that decimal parsing worked but saving stopped at an array length check. Test writing and reading individually. Record the version and first operation that failed. |

For programs with external effects, review the permissions and inputs in the [project tests](project-core.en.md). For a database, start each route with an independent copy of the same data and compare the resulting rows and rollbacks. Use synthetic responses free of secrets for network tests.

## Decide what to test next

Two tests can share an input and catch different mistakes in generated code and runtime behavior. Before removing a test, compare the inputs, routes, observed fields and sources of expected results. Identify which failures would then escape detection.

- Property-based tests can vary array length and update position while checking that a saved copy retains its value.
- When fuzzing for unexpected stops, limit input size and runtime. Retain the generation settings and reproducible input, then shrink a failing example and add it to the regression suite.
- Before measuring time or memory, verify the result and choose the [measurement interval and repetition count](../../experiments/timing/README.en.md). Label each measurement and its units, including compilation time, execution time, the configured array capacity limit and OS memory readings.
- In the PR, record the version, OS, input, routes exercised, intended differences, and outstanding checks with reasons. For example, “On [Alpine](../../experiments/containers/README.en.md), the generated C ran after compilation with local GCC. The GNU compiler kit could not start because its loader was missing.” This identifies what to try next.
