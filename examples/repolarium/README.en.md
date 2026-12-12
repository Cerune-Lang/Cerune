# Read Git status with Repolarium

[日本語](README.md) · [Program](status.ceru) · [Issue #456](https://github.com/Cerune-Lang/Cerune/issues/456)

Use subprocesses in Cerune v0.7.0 to display the branch and change count of each registered repository.

## Try it

1. Copy the [sample configuration](git.windows.example.json) outside the repository. Set `executable` to the absolute Git path and `directory` to a trusted working directory. On Windows, adjust `SystemRoot` too.
2. On Linux set `platform` to `linux`, `environment` to `[]` and `linux_supervisor` to the absolute [supervisor path](../../docs/design/subprocess-cli.en.md).
3. Run from the Cerune root with the actual configuration path.

```sh
cerune run examples/repolarium/status.ceru --process-config ../git.json -- repo
```

```text
{repository: "repo", branch: "main", changes: 2}
```

Add another entry to `targets` and pass `-- repo tools` to query both in order. The default name is `repo`. Missing configuration produces `Unconfigured`, an unknown name produces `Unregistered`, and a Git failure reports the exit status. The next name is still checked.

## Counting records

The child runs `git --no-optional-locks -c core.fsmonitor=false status --porcelain=v2 --branch -z --no-renames --untracked-files=normal --ignore-submodules=all`. The registration supplies the executable and directory directly without a shell. Use repositories you control because Git may use local configuration and filters.

- Read one NUL-delimited record at a time. Decode only the `# branch.head` value as UTF-8. Spaces and newlines in paths do not affect the count.
- Count each ordinary change, conflict or untracked record once. An untracked directory counts once. A rename counts as deletion and addition. Submodule changes are excluded.
- Each call allows 64 KiB of stdout, 4 KiB of stderr and 10 seconds. On overflow the program reports failure and discards partial counts.

The [regression test](../../tests/process_cli/repolarium.rs) compares each route against Git in temporary repositories and checks HEAD, the index and working file contents.

## Searching bytes

[bytes.ceru](bytes.ceru) is a regular Repolarium module. Git delimits records with NUL. Searching `FF 00 0D 0A` for `00` gives offset 1. Searching only the `00 0D 0A` slice gives offset 0.

| Function | Result |
| --- | --- |
| `find(borrow bytes, borrow needle)` | `Some` holds the first relative offset. An empty needle matches at zero even in empty input. A miss returns `None`. |
| `starts_with(borrow bytes, borrow prefix)` | Returns `true` for a matching prefix. An empty prefix always matches. |

The first 11 lines of the [search example](search.ceru) show `find` results (`-1` displays `None`). The next eight show `starts_with`. Cases include consecutive NULs, an exact match at the end, a match outside the slice and inputs shorter than the needle.

```sh
cerune run examples/repolarium/search.ceru --array-heap-limit 0
cerune emit-ir examples/repolarium/search.ceru
```

## Findings on Cerune v0.7.0

- **Borrowing**. HIR shows `borrow` and range endpoints for both arguments. The fixed arrays and empty array above work with a zero dynamic array limit. The [test](../../tests/process_cli/repolarium.rs) also searches a 1,024-element dynamic array with a needle borrowed from its tail. A limit of 8,192 bytes (eight per element in Cerune's accounting) succeeds. At 8,191, creating the input fails before the search. Total process memory would need a separate measurement.
- **Syntax and copying**. The parser rejects `borrow result.stdout` at the dot. In `status.ceru` the field is assigned to a named variable, `bytes`. Follow the `stdout` read in `emit-ir` to `array.allocate-elements width=8` and the element copy. Decoding the branch name also takes an explicit `array_copy_range` of that field.
- **Timing**. Searching 1,023 bytes of `01` followed by `00` for `01 00` produces many first-byte matches. We alternated a version calling `starts_with` at each candidate with a version comparing the remaining bytes directly after a first-byte match. The example uses the latter.

These are median milliseconds over seven runs after two warmups per version on the Windows x64 release. They include startup, source processing, search, a prefix check on the last two bytes and output. Results depend on input and machine.

| Method | HIR | MIR | SSA | VM |
| --- | ---: | ---: | ---: | ---: |
| Call per candidate | 132 | 78 | 98 | 57 |
| Compare remaining bytes directly | 61 | 41 | 54 | 32 |

Long needles differing only at the end still require repeated comparisons. Try another use case and review empty needles, relative offsets and borrowing before considering `std:bytes`.
