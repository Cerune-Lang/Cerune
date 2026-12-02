# List the entries declared by a project

[日本語](project-core.ja.md)

A target names an application, example, experiment, or test. The [counter example](../../examples/project/Cerune.toml) declares a product and a test that import the same counting function.

```sh
cerune project list --manifest examples/project/Cerune.toml
```

| Target | Kind | Entry relative to the manifest |
| --- | --- | --- |
| count (default) | application | src/main.ceru |
| count-test | test | tests/count.ceru |

The command reads the specified UTF-8 TOML file, up to 65,536 bytes. Targets appear in name order. Append `--json` for the `cerune-project-list-v1` representation of the project, roots, and targets. Errors go to stderr and exit with status 1.

## Manifest fields

- Supply `schema = 1`, `[project].name`, `[sources].roots`, and at least one `[targets.<name>]`. Project and target names use ASCII letters, digits, hyphens, and underscores. Optional `project.version` is a string. Optional `project.default-target` names a declared target.
- Each target has a `kind` (`application`, `example`, `experiment`, or `test`) and an `entry`. Entries are relative `.ceru` paths inside a declared root. Use `/` between components and the root `.` for the manifest directory itself. Duplicate root or entry spellings, parent components, and unsupported keys produce errors.
- Listing describes declarations even when the sources do not exist yet. Checking physical files, imports, symbolic links, and the declaration of `main` belongs to a future `project check`. The caller supplies permission to access files or tools at execution time.

Today, `cerune run examples/project/src/main.ceru` prints `5` and `cerune run examples/project/tests/count.ceru` prints `true`. Both commands use the standalone file entry.

[Project management #338](https://github.com/Cerune-Lang/Cerune/issues/338) · [Testing #339](https://github.com/Cerune-Lang/Cerune/issues/339) · [CLI #340](https://github.com/Cerune-Lang/Cerune/issues/340)
