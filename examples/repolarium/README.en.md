# Read Git status with Repolarium

[日本語](README.md) · [Program](status.ceru) · [Issue #456](https://github.com/Cerune-Lang/Cerune/issues/456)

[Repolarium](https://github.com/Cerune-Lang/Repolarium) now has its own repository. This regression example uses the development compiler to read `result.stdout` directly. With v0.7.0 use the [original application](https://github.com/Cerune-Lang/Repolarium/tree/b1a8396).

## Try it

1. Copy the [sample configuration](git.windows.example.json) outside the repository. Set `executable` to the absolute Git path and `directory` to a trusted working directory. On Windows, adjust `SystemRoot` too.
2. On Linux set `platform` to `linux`, `environment` to `[]` and `linux_supervisor` to the absolute [supervisor path](../../docs/design/subprocess-cli.en.md).
3. Run from the Cerune root with the actual configuration path.

```sh
cargo run --quiet -- run examples/repolarium/status.ceru --process-config ../git.json -- repo
```

```text
{repository: "repo", branch: "main", changes: 2}
```

Add another entry to `targets` and pass `-- repo tools` to query both in order. The default name is `repo`. Missing configuration produces `Unconfigured`, an unknown name produces `Unregistered`, and a Git failure reports the exit status. The next name is still checked.

[Tests](../../tests/process_cli/repolarium.rs) compare Git with four executors and check HEAD, the index and tracked content. The [search cases](search.ceru) use a zero dynamic array limit. See the [measurements](https://github.com/Cerune-Lang/Repolarium/blob/main/docs/bytes.en.md).
