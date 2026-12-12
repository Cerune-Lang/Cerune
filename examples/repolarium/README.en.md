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
