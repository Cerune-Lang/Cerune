# Test ownership and CI timing

[日本語](ci.ja.md) · [What to compare in a test](verification.en.md) · [Contributing](../../translations/CONTRIBUTING.en.md) · [CI workflow](../../.github/workflows/ci.yml)

## Test an application with a published compiler

Select a version with [setup-cerune](https://github.com/Cerune-Lang/setup-cerune/tree/24c96657c764d3f2a61749d9f3815464ad10cae2). It checks [the kit size and SHA-256](https://github.com/Cerune-Lang/setup-cerune/blob/24c96657c764d3f2a61749d9f3815464ad10cae2/kits.json) and adds `cerune` to PATH. [Luve](https://github.com/Cerune-Lang/Luve/blob/604557e2fcc17d518df8e78e7a99ec311310df1d/.github/workflows/check.yml) and Paletta compare four routes using the v0.12.0 compiler and, on Linux, the packaged supervisor. [Ribuné](https://github.com/Cerune-Lang/Ribune/pull/21) builds the same sources with v0.11.0 and v0.12.0. [Action tests](https://github.com/Cerune-Lang/setup-cerune/actions/runs/50625197002) also cover Linux arm64 and macOS on Apple Silicon.

We compared one run per job on the preceding PR and the kit update PR in each repository. Durations run from job start to finish. Across the nine jobs in the first five projects, compiler builds fell from nine to zero. Total job time fell about 27%, from 2,751 to 2,011 seconds. Jobs run in parallel, so scheduling and runner availability also affect elapsed time.

| Project and runs | Windows x64 (s) | Linux x64 (s) |
| --- | ---: | ---: |
| Luve [before](https://github.com/Cerune-Lang/Luve/actions/runs/49974082170) · [after](https://github.com/Cerune-Lang/Luve/actions/runs/50625529756) | 192 → 54 | 127 → 28 |
| Paletta [before](https://github.com/Cerune-Lang/Paletta/actions/runs/49973324566) · [after](https://github.com/Cerune-Lang/Paletta/actions/runs/50625510723) | 174 → 46 | 109 → 38 |
| Sashimi `objects` [before](https://github.com/Cerune-Lang/Sashimi/actions/runs/50608037341) · [after](https://github.com/Cerune-Lang/Sashimi/actions/runs/50625488414) | 123 → 50 | 58 → 14 |
| Symnexa `cerune-pc32` [before](https://github.com/Cerune-Lang/Symnexa/actions/runs/50608923368) · [after](https://github.com/Cerune-Lang/Symnexa/actions/runs/50625464680) | — | 160 → 43 |
| Ribuné [before](https://github.com/Cerune-Lang/Ribune/actions/runs/50612832824) · [after](https://github.com/Cerune-Lang/Ribune/actions/runs/50625418634) | 1068 → 1029 | 740 → 709 |
| Cisa [before](https://github.com/Cerune-Lang/Cisa/actions/runs/50012816849) · [after](https://github.com/Cerune-Lang/Cisa/actions/runs/50625551783) | — | 13 → 10 |
| LiseOS [before](https://github.com/Cerune-Lang/LiseOS/actions/runs/49448452568) · [after](https://github.com/Cerune-Lang/LiseOS/actions/runs/50625764246) | — | 84 → 86 |

Symnexa previously built the linker and compiler in one step. Across the other eight jobs, compiler and supervisor preparation took 799 seconds before the change and 10 seconds after it. Cisa, LiseOS and Sashimi’s regular `test` jobs already used kits. The latter increased from 71 to 80 seconds on Windows and 18 to 43 on Linux. Runner and cache variation can affect these samples. Compare the same jobs again on the next upgrade.

## When a PR needs a Mac

Regular CI and Release both run the [same check](../../scripts/macos-impact.cjs). Each workflow records the decision and its reason in the run summary.

| Change or trigger | macOS tests | Archive build and extraction |
| --- | --- | --- |
| Every changed file in a PR is on the reviewed list | Skip | Two Linux targets and Windows |
| PR touches macOS, shared code, dependencies, CI settings or an unknown path | Run | Those three targets plus Apple Silicon |
| Push to `master` | Run | Covered by the weekly run |
| Weekly or manual runs | CI runs the full suite | Release tests all four targets |
| Release tag push | Release calls CI for the same commit | All four targets |

For example, [#725](https://github.com/Cerune-Lang/Cerune/pull/725) edits timing scripts and documentation and qualifies for a skip. [#724](https://github.com/Cerune-Lang/Cerune/pull/724) changes WAT and runs on the Mac too. Shared Unix I/O and documents read by module tests also require the Mac.

The check verifies the merge commit under test and both parent IDs. It compares the merged tree with the base and checks both names of a renamed file. Mismatched IDs, unreadable or empty changes, a change list exceeding 512 paths or 1 MiB, and symbolic links all select full coverage. Before adding a path to the list, check whether Mac builds, tests or packages use it and add a [test](../../scripts/macos-impact.test.cjs) for a mixed change.

To request Mac coverage, apply the `ci:macos` label before the next push. A rerun uses the labels from the original event. CI is scheduled for Wednesday at 03:23 UTC and Release at 04:41 UTC.

## Add a test

```text
New tests/*.rs target
  ├─ Linux     Assign one owner. Lean has dedicated jobs.
  ├─ Windows   Assign a suite or document the exclusion.
  └─ macOS     Run core, SSA replay, C, WAT and AppKit on Apple Silicon.
                  ↓
      Check inventory → Run jobs → ci-gate checks every group for success
```

For example, `native` covers Native object generation. Tests that use Native output to write to SQLite and reply over TCP run in `cross-io` after the other links in that job have finished. On Windows, `cross-io` and `core` each run the `sqlite` tests one at a time to reduce overlapping writes to different databases on the same runner.

In the [packet storage test](../../tests/sqlite/project.rs), the app receives four bytes, completes `INSERT` and `COMMIT`, then sends the same four bytes back. In a Windows `core` run after [PR #750](https://github.com/Cerune-Lang/Cerune/pull/750) merged, the test peer timed out waiting for the reply (error 10060). The serial run keeps the [five-second exchange deadline](../../src/project/tcp_fixture.rs) and checks the reply, the division-by-zero location, standard output before the stop and the rows in `packets`.

1. Assign the target in the [workflow](../../.github/workflows/ci.yml). Add any new top-level job to `ci-gate.needs` too.
2. Run the checks below. The Linux sanitizer, Windows QBE and macOS WAT suites repeat selected tests with specific tools or instrumentation.
3. For external tools, inspect setup and execution logs. Compare the Cargo `ignored` count with the names run by dedicated steps.

```sh
node scripts/check-ci-linux-coverage.cjs
node scripts/check-ci-windows-coverage.cjs
node scripts/check-ci-macos-coverage.cjs
node --test scripts/check-ci-gate.test.cjs scripts/check-ci-macos-coverage.test.cjs scripts/ci-timing.test.cjs
```

The required checks on `master` are `rust`, `ci-gate` and `Dependency Review`. [Distribution tests](../distribution/compiler/README.en.md) cover the compiler and GUI for each selected target and both subprocess runtimes. Publication runs on release tags.

GUI checks exercise the browser host, Weston and X11 on Linux, pixel buffers on Windows and a hidden AppKit window on macOS. The [archive checks](../distribution/compiler/README.en.md) replay Studio using the extracted GUI.

On Windows, `ssa-replay` replays the [seven GUI examples](../../tools/gui/native/tests/replay.rs) after the SSA examples. Both use the same SQLite-enabled `cerune.exe`. The GUI host tests still build at optimization level 0. The tests replay the same actions on HIR, HIR with observation, MIR, SSA, VM and Native, then compare pixels and recorded events. Clang links the Native programs.

In [PR #765](https://github.com/Cerune-Lang/Cerune/pull/765), `core` took about 12 minutes to reach the GUI replay tests and hit its 15-minute limit during replay. In the same run, `ssa-replay` took 5 minutes and 33 seconds. After moving the tests, look up each example in `windows-gui.log` in the `windows-ssa-replay-observations` artifact. `GUI replay` marks the start and `GUI elapsed` reports how long the comparisons took.

## Check the SSA replay time for each example

`ssa-replay` compares up to four [runnable examples](../../tests/ssa_executor.rs) at once. Rust’s estimate of available parallelism limits the worker count. If the estimate is unavailable, the test uses one worker. Each worker compares HIR, MIR, SSA and VM results in that order for a single example.

Match each `SSA comparison` line by file name with `SSA elapsed` (success) or `SSA failed` (failure) to see the duration. The test finishes checking the other examples before propagating the first failure. Run the following command to see the log locally.

```sh
cargo test --locked --features sqlite --test ssa_executor all_runnable_examples_match_hir_mir_and_vm -- --nocapture
```

## Diagnose Windows link timeouts

In this [Windows Native run](https://github.com/Cerune-Lang/Cerune/actions/runs/49829896347/job/153534752516), four tests exceeded 30 seconds on their first link. None had reached execution of the generated program.

In the [Windows core run](https://github.com/Cerune-Lang/Cerune/actions/runs/49990322520/job/154092501140), the first four LLVM file tests timed out while building with Clang. The next three passed.

Before running tests in parallel, `core`, `native` and `cross-io` build and run one small C program. The `Check the first Clang link` log reports compile and link times in milliseconds. This setup step has a three-minute limit. If a subsequent link times out, check the inputs and log for that specific test. LLVM file test builds and Native test links each retain their 30-second limit.

## Measure Mac queue time

On [PR #535](https://github.com/Cerune-Lang/Cerune/actions/runs/49259764206), SSA replay on Apple Silicon waited 3 h 54 min 42 s and ran for 5 min 53 s. A single `macos-26` runner now runs four suites in sequence. They reuse setup and default builds. SSA replay keeps test optimization level 1. If a suite fails, later suites can still run. Each suite has its own log. Parallel runs can be faster when runners are readily available.

A PR that needs Mac coverage requests three Macs. One runs ordinary CI and two [distribution jobs](../distribution/compiler/README.en.md) build and extract the archive. Other PRs can skip all three.

In [ordinary CI on PR #547](https://github.com/Cerune-Lang/Cerune/actions/runs/49387919329/job/152003939429), one Mac waited 2 min 13 s and ran all four suites in 11 min 54 s. The workflow took 1 h 5 min 42 s including other platforms. Job counts and runner availability differed from #535, so the timings also reflect queue conditions.

The [archive check on the same PR](https://github.com/Cerune-Lang/Cerune/actions/runs/49387919163/job/152026922039) was cancelled before a Mac picked it up. Check the commit and annotations in Actions before retrying. An empty runner name and zero steps indicate the test never started. When steps did run, inspect their logs to locate the failure.

## Inspect queued jobs and cancelled attempts

With GitHub CLI access to Cerune Actions, supply a CI or Release run ID.

```sh
node scripts/ci-timing.cjs --queue 52319424936
```

`--queue` requests up to 25 jobs per page. For [a run with four attempts](https://github.com/Cerune-Lang/Cerune/actions/runs/52335559770), pages of 100 returned HTTP 502 while pages of 25 returned all 112 jobs. The command reports an error if the total changes during collection, records are missing or job IDs repeat.

In the JSON `jobs` list, match a job name across retries by `attempt`. The `runnerReported` flag indicates whether GitHub recorded a runner name. GitHub can show identical job creation and start times while a job is still queued. The `elapsedSeconds` field measures from job creation to the point indicated by `until`.

| `until` | End of measurement |
| --- | --- |
| `first-step` | Start of the first step that ran. The elapsed time includes runner setup. |
| `completion` | Job completion with no recorded step start. Check `conclusion` for cancellation or a skipped job. |
| `cutoff` | For an unfinished job with no recorded step start, the local time when the script finished fetching the list. |

A retry can carry over a successful step that ran before the new job was created. For reversed or missing timestamps and skipped jobs, `elapsedSeconds` is `null`. Check `createdAt` and `endAt` to see the timestamps used.

## Compare durations

Use a GitHub CLI account with read access to Cerune Actions. Give the [timing script](../../scripts/ci-timing.cjs) two successful first attempts of regular CI for the same event. Both the executed and skipped job lists must match. Times are in seconds.

For PRs that omit the Mac job, the script checks that `macos-impact` and `ci-gate` succeeded. It lists the omitted job in `skipped` and calculates total job time and median wait over the executed jobs.

```sh
gh run list --repo Cerune-Lang/Cerune --workflow ci.yml --status success
node scripts/ci-timing.cjs BEFORE_ID AFTER_ID
```

| Field | Interpretation |
| --- | --- |
| `wall` | Workflow creation to last update, including time waiting to start |
| `jobSeconds` | Sum of job start-to-finish durations, counting parallel jobs individually |
| `medianWait` | Median time from job creation to start. The late `ci-gate` job uses its own creation time. |
| `longest` | Longest running job. Inspect its steps in Actions to locate the cost. |

Regular CI keeps the newest run for each PR number and for `master`. If two PRs merge in quick succession, the second push tests both changes together. Treat cancelled runs as incomplete. The Release workflow independently builds archives and validates release tags. Compare matching job names and record which other workflows ran concurrently.

In [this CI run](https://github.com/Cerune-Lang/Cerune/actions/runs/49382363391), the tests were cancelled but the gate still waited for a runner, holding up the next push. [GitHub re-evaluates job conditions on cancellation](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-cancellation). Cancelling a `master` run now stops its gate too. Ordinary test failures still run the gate. On a PR, `ci-gate` accepts a skipped `macos-backends` job only when the decision job succeeded and returned `skip`. A missing decision, failure or cancellation requires investigation.

## Reuse dependencies

Linux, Windows and macOS backend suites use [rust-cache](https://github.com/Swatinem/rust-cache). On `master`, Linux and Windows save the cache in `core`, and macOS saves it in the shared job. Other suites and PRs can restore it. Cerune itself builds from the checked-out source. Check the `Reuse Cargo dependencies` log for a hit or miss.

Ephemeral runners disable incremental Rust builds and retain line numbers. Debug assertions and overflow checks stay enabled. To start a new cache, bump the version in `shared-key` and measure both the first run and the next.

## Measurements for PR #464

Each run included the same 30 jobs. All times are in seconds. The first master run with the new cache keys saves dependencies for subsequent runs.

| Run | Wall | Sum of job times | Median wait | Windows native | Windows cross-io |
| --- | ---: | ---: | ---: | ---: | ---: |
| [PR #463](https://github.com/Cerune-Lang/Cerune/actions/runs/48973042739) | 1777 | 9229 | 660.5 | 664 | 194 |
| [PR #464](https://github.com/Cerune-Lang/Cerune/actions/runs/48979850593) | 940 | 7831 | 4.5 | 338 | 279 |
| [master f195d4cd](https://github.com/Cerune-Lang/Cerune/actions/runs/48976081626) | 1181 | 9046 | 3 | 907 | 151 |
| [master 8684c491](https://github.com/Cerune-Lang/Cerune/actions/runs/48981657662) | 812 | 8030 | 2 | 310 | 432 |

Other pushes were running during PR #463. Queue times and runner speeds vary. Compare the job totals as well as elapsed time. Read the two Windows columns together because the Native SQLite checks moved to cross-io.

For the two PR runs, compare the Cargo test names in core, native, cross-io and cross-runtime. Passed counts rose from 1,605 to 1,609 on Linux and 1,334 to 1,338 on Windows. One float parsing test became four route tests, and the Native examples and trap cases now run independently. The ignored counts stayed at 20 and 18 respectively.

```sh
node scripts/ci-timing.cjs 48976081626 48981657662
```
