# List the entries declared by a project

[日本語](project-core.ja.md)

A target names an application, example, experiment, or test. The [counter example](../../examples/project/Cerune.toml) declares a product and two tests that import the same counting function.

```sh
cerune project list --manifest examples/project/Cerune.toml
```

| Target | Kind | Entry relative to the manifest |
| --- | --- | --- |
| count (default) | application | src/main.ceru |
| count-overflow | test | tests/overflow.ceru |
| count-test | test | tests/count.ceru |

The command reads the specified UTF-8 TOML file, up to 65,536 bytes. Targets appear in name order. Append `--json` for the `cerune-project-list-v1` representation of the project, roots, and targets. If `Cerune.toml` includes `[syntax]`, the `syntax` field also lists the spelling settings. Errors go to stderr and exit with status 1.

## Create a counter project

```sh
cerune project init my-counter
cd my-counter
cerune project run count --manifest Cerune.toml --allow-read . -- -2
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

Choose a new directory under an existing parent. The CLI writes `src`, `tests`, and the manifests `Cerune.toml`, `Cerune.test.toml` and `Cerune.release.toml` from its bundled counter example. The directory can have any valid name. The template names the project `counter` and the application `count`. An existing file or directory produces an error before any write. The example prints `-1`, and all three test cases pass.

Since v0.13.0, the template has included formatted sources. Running `cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --check` on the newly created file returns exit code 0. The addition checked by `next-overflow` is at line 2, column 12 of `src/counter.ceru`. The [template from v0.11.0 and v0.12.0](../../tests/fixtures/project-v0.11.0/src/counter.ceru) places it at line 1, column 41. Keep the source files and `Cerune.test.toml` together in existing projects.

## Choose a let spelling for a project

Since Cerune v0.13.0, projects can choose whether declarations start with `let` and whether to write `infer` for inferred types. Append this [Syntax Profile](syntax-profile.en.md) to the `Cerune.toml` created above to require both words.

```toml
[syntax]
let = "required"
infer = "required"
```

Replace `src/counter.ceru` with this example. The declaration starts out with both words omitted.

```cerune
pub fn next(value: i64) -> i64 {
    n: = value + 1;
    return n;
}
```

Inspect the settings and check the counter.

```sh
cerune project list --manifest Cerune.toml --json
cerune project check --manifest Cerune.toml --allow-read .
```

The first command should show `"required"` for both `syntax.let` and `syntax.infer`. The v0.14.0 development compiler also shows the default `"either"` for `syntax.blocks`, `syntax.conditions` and `syntax.function_bodies`. The check points to `n` on line 2, column 5 and suggests adding `let`. If you change the line to `let n: = value + 1;` and repeat the check, it points to the colon on line 2, column 10 and suggests adding `infer`.

Preview the formatted source, look for `let n: infer = value + 1;` and save with `--write`. After `--check` succeeds, the last command prints `5`.

```sh
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --check
cerune project run count --manifest Cerune.toml --allow-read .
```

For `let` and `infer`, choose `"required"` to include the word, `"forbidden"` to omit it or `"optional"` to accept both spellings and preserve the original during formatting. These two settings default to `"optional"`. Omitting the entire `[syntax]` table applies all five defaults and omits `syntax` from the JSON returned by `project list`.

Changing these settings moves the addition `value + 1` that can overflow. The column numbers below assume four spaces of indentation.

| `syntax.let` | `syntax.infer` | Formatted line 2 | First column of `value` |
| --- | --- | --- | --- |
| `"forbidden"` | `"forbidden"` | `n: = value + 1;` | 10 |
| `"forbidden"` | `"required"` | `n: infer = value + 1;` | 16 |
| `"required"` | `"forbidden"` | `let n: = value + 1;` | 14 |
| `"required"` | `"required"` | `let n: infer = value + 1;` | 20 |

Run `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` to compare the actual position with line 2, column 12 expected by `next-overflow`. For this exercise, change the position in `stop` in `Cerune.test.toml` to `line = 2, column = 20` and run the tests again. HIR, MIR, SSA and the VM all print `counting` and report `integer-overflow` at the same addition.

## Use indentation in the counter

The v0.14.0 development compiler also lets you [choose braces or indentation](syntax-profile.en.md#choosing-braces-or-indentation) for function and loop bodies. Add the `blocks` line to the existing `[syntax]` table in `Cerune.toml`.

```toml
[syntax]
let = "required"
infer = "required"
blocks = "indent"
```

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read .
```

`project check` points to the `{` on line 6, column 19 of `src/main.ceru` and suggests indentation. The next command previews just the file you name. In the preview of `src/counter.ceru`, the return type is followed by a colon and the two lines in the function body are indented four spaces.

```cerune
pub fn next(value: i64) -> i64:
    let n: infer = value + 1;
    return n;
```

The application and both tests import `counter.ceru`. Save all four files by running `project fmt` with `--write` once for each one.

```sh
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt tests/count.ceru --manifest Cerune.toml --allow-read . --write
cerune project fmt tests/overflow.ceru --manifest Cerune.toml --allow-read . --write
cerune project check --manifest Cerune.toml --allow-read .
cerune project run count --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

`project check` reports `OK` for all three targets and `project run` prints `5`. In `src/main.ceru`, the `fn` and `if` bodies use indentation while the `match` and its arms keep their braces. The addition `value + 1` still starts on line 2, column 20, so the updated `next-overflow` test passes.

To return to braces, set `blocks = "braces"` and format the same four files. Choose `"either"` to preserve the spelling of each block. [Editor formatting and diagnostics](formatting.en.md#checking-project-spelling) also use the project setting. To check a dependency’s spelling, open it with its own `Cerune.toml`.

### Add parentheses to the counter’s conditions

Start with the indented counter. In `Cerune.toml`, add `conditions = "parenthesized"` below `blocks = "indent"`. Find the first condition that needs [parentheses around the entire test](syntax-profile.en.md#choosing-parentheses-around-conditions) and preview the edits.

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project fmt src/main.ceru --manifest Cerune.toml --allow-read .
```

The diagnostic points to the start of `env::arg_count()` in `src/main.ceru`, line 7, column 8. The `()` in the call encloses the argument list. The formatter wraps the whole comparison, giving `if (env::arg_count() == 0):` on line 7 and `if (env::arg_count() == 1):` on line 10.

Add `--write` to the `project fmt` command to save, then repeat `project check`. Running `project run count` still prints `5`. Set `conditions = "bare"` and format again to get `if env::arg_count() == 0:`. Choose `"either"` to preserve each condition’s spelling. If you use `project lsp`, restart the server after changing the settings.

### Return the counter value with an expression

The earlier `next` has two statements. It creates `n` and then returns it. To try [an expression body](syntax-profile.en.md#writing-a-function-as-an-expression), first edit `src/counter.ceru` so that `return` directly evaluates the addition.

```cerune
pub fn next(value: i64) -> i64:
    return value + 1;
```

Add `function_bodies = "expression"` to `[syntax]` in `Cerune.toml`. The first command points to the colon on line 1, column 31. Look for `pub fn next(value: i64) -> i64 => value + 1;` in the preview and save the change.

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read .
cerune project fmt src/counter.ceru --manifest Cerune.toml --allow-read . --write
cerune project run count --manifest Cerune.toml --allow-read .
```

The program still prints `5`. The addition `value + 1` now begins on line 1, column 35. Update `stop` for `next-overflow` in `Cerune.test.toml` to `line = 1, column = 35`. Run `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` to check the overflow position on all four routes.

Formatting with `function_bodies = "block"` and `blocks = "indent"` restores the two lines above. Choose `function_bodies = "either"` to accept both forms.

## Register an existing application

Start in the directory containing the sources. [Paletta](https://github.com/Cerune-Lang/Paletta/blob/3740118d515e49631e40b8039c578ac077abc1be/Cerune.toml) and [Luve](https://github.com/Cerune-Lang/Luve/blob/cd1feae7cc5072f3b37d897906c04fbfac4e8f25/Cerune.toml) show how to add files as a project grows.

| File | What to put in it | How to inspect it |
| --- | --- | --- |
| `Cerune.toml` | Source directories and a name for each application, test or public library | `project list` and `project check --sources` |
| `Cerune.test.toml` | Input, routes, expected output and any expected stop | `project test plan` |
| `Cerune.permissions.toml` | With `run-permissions = true`, the files and registered process names each app may use | `project plan` |
| `Cerune.lock` | Manifests and library sources recorded by `project lock` | `project lock --check` |

For a single existing file, start with this `Cerune.toml`. It registers the [copy example](../../examples/project_permissions/src/copy.ceru) as `copy`. Replace the source directory and entry with your own names.

```toml
schema = 1
[project]
name = "copy-note"
run-permissions = true
[sources]
roots = ["src"]
[targets.copy]
kind = "application"
entry = "src/copy.ceru"
```

Run `cerune project check --manifest Cerune.toml --allow-read .` to check the entry and imports. Before running the program, declare [the files it may open](../../examples/project_permissions/Cerune.permissions.toml) in `Cerune.permissions.toml`.

Give each application its own private `fn main() -> void` and import shared functions from each entry file. In [Luve](https://github.com/Cerune-Lang/Luve/blob/cb0c8cd7034e6da5be87bbb58fb1c9ebe8077b31/README.en.md), choose the application by what the MCP client needs.

| Task | Application | [Readable files](https://github.com/Cerune-Lang/Luve/blob/cb0c8cd7034e6da5be87bbb58fb1c9ebe8077b31/Cerune.permissions.toml) | Child processes |
| --- | --- | --- | --- |
| Look up a language rule | `luve` | Ten manuals in Japanese and English | None |
| Read Cisa and LiseOS results | `luve-evidence` | `program.record.json`, `liseos.entry.json` | None |
| Compare Native and WAT exports | `luve-exports` | `native.json`, `wat.json` | None |
| Verify an example | `luve-check` | Ten manuals, a plan and four examples | `compiler` |

In a Luve checkout with its submodule initialized, inspect the four plans.

```sh
cerune project plan luve --manifest Cerune.toml --route vm
cerune project plan luve-evidence --manifest Cerune.toml --route vm
cerune project plan luve-exports --manifest Cerune.toml --route vm
cerune project plan luve-check --manifest Cerune.toml --route vm
cerune project graph luve-evidence --manifest Cerune.toml --allow-read .
```

All four plans show the same `permissions-sha256` because it covers the entire permissions file. Read the `file-read` and `process-target` rows to see what each application can do. The graph traces `pkg:paletta::evidence` to [the code that checks the reports](https://github.com/Cerune-Lang/Paletta/blob/6f7c8c565c9620c456c897316b583e01acd69889/lib/evidence.ceru).

## Manifest fields

- Supply `schema = 1`, `[project].name`, `[sources].roots`, and at least one `[targets.<name>]`. Project and target names use ASCII letters, digits, hyphens, and underscores. Optional `project.version` is a string. Optional `project.default-target` names a declared target.
- Each target has a `kind` (`application`, `example`, `experiment`, `test`, or `library`) and an `entry`. Entries are relative `.ceru` paths inside a declared root. Use `/` between components and the root `.` for the manifest directory itself. Duplicate root or entry spellings, parent components, and unsupported keys produce errors.
- Listing describes declarations even when the sources do not exist yet. Use `project check` to check files, imports, and entry declarations. The caller supplies permission to access files or tools at execution time.

### Register a library

The [temperature project](../../examples/project_library/Cerune.toml) declares `degrees` with `kind = "library"`. `project check` type-checks a registered library even before any application uses it. An application in the same project can import it by relative path and call its `pub fn fahrenheit`. From `examples/project_library`, run the following commands to convert 20 °C to Fahrenheit. The application prints `68`.

```sh
cerune project check --manifest Cerune.toml --allow-read .
cerune project run weather --manifest Cerune.toml --allow-read .
cerune project build ir weather --manifest Cerune.toml --allow-read . --include-sources -o weather.ir.json
cerune run-image ir weather.ir.json
```

With Cerune v0.13.0, the last two commands save the IR and both source files, then execute the saved IR. The output is again `68`. See [the VM example and supported features](owned-routes.en.md#locate-an-error-in-a-saved-application).

### Use a public function from another project

In the [two-project temperature example](../../examples/project_dependencies/Cerune.toml), the application declares `path = "packages/temperature"` under `[dependencies.units]`. The dependency's own `Cerune.toml` declares a library target named `degrees`. The application writes `import "pkg:units::degrees" as degrees;` and calls `degrees::fahrenheit(20)`. The library chooses which modules to expose. Functions and types used by the application must be declared `pub` in an exposed module.

Run the following commands from `examples/project_dependencies`.

```sh
cerune project plan report --manifest Cerune.toml
cerune project run report --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

The plan lists the dependency alias and declared directory using only the selected manifest. Running the application loads `Cerune.toml` in each declared directory. HIR, MIR, SSA and VM tests all expect `68` followed by a newline. Native build and distribution verification include the loaded library sources in the SHA-256 check.

- Put each local dependency under the declaring project's directory and outside its source roots, for example alongside `src` at `packages/temperature`. The caller grants read access with `--allow-read`.
- Relative imports in a dependency resolve within its source roots. A `pkg:` import uses the aliases of the project containing the import. Two aliases referring to the same library share its public types.
- A graph can include up to 128 projects including the root. Each manifest can occupy up to 65,536 bytes. Existing source read limits apply to compilation.

The application can state which package it expects at a local path or in a Git archive. For example, the [locked temperature example](../../examples/project_dependencies/Cerune.locked.toml) imports `pkg:units::degrees` with these settings.

```toml
[dependencies.units]
path = "packages/temperature"
package = "temperature"
version = "1.0.0"
```

Both `package` and `version` are optional. Each compares the declared text exactly. For example, `1.0` and `1.0.0` are different labels. `project plan` shows the requested values. When Cerune opens the projects it checks every alias, including those declared by dependencies. A missing or different required version stops compilation and lock creation. The lock records the resolved packages and source bytes.

When copying a library directory, include `Cerune.toml`, each directory in `[sources].roots`, each `[targets.*].entry` file and its dependencies. Even if the app calls only one public function, Cerune checks the locations of all declared entries, including tests. To distribute just the library sources, use [`project pack`](#share-a-library-as-one-file).

Cerune v0.13.0 identifies the project and the relative path from the manifest when a location cannot be opened. For example, `project temperature, source root "tests"` points to the `tests` directory in `temperature`. For `project temperature, target check, entry "tests/demo.ceru"`, compare the `entry` under `[targets.check]` with the actual filename.

### Pin local dependency versions and source bytes

Set `lock-dependencies = true` in the application's `[project]` table and keep `Cerune.lock` beside its manifest. Try the [temperature manifest](../../examples/project_dependencies/Cerune.locked.toml) and [its lock file](../../examples/project_dependencies/Cerune.lock).

```console
cd examples/project_dependencies
cerune project lock --manifest Cerune.locked.toml --allow-read . --check
cerune project run report --manifest Cerune.locked.toml --allow-read .
```

First, `--check` verifies the pinned libraries and prints the SHA-256 of the accepted `Cerune.lock`. The following `run` converts a temperature and prints `68`.

To review an update, run these commands in the same directory.

```console
cerune project lock --manifest Cerune.locked.toml --allow-read . --diff
cerune project lock --manifest Cerune.locked.toml --allow-read . -o candidate.lock
```

| Operation | Reads | Result |
| --- | --- | --- |
| `--check` | Pins and local libraries | Verifies versions, contents and resolved imports. A pinned library can still be checked after removing its catalog |
| `--diff` | Installed lock and a fresh local selection | Lists added, removed and changed entries. A catalog update of `units` from 1.10.0 to 1.12.1 shows both versions |
| `-o candidate.lock` | A fresh local selection | Writes a new file. Review its contents and SHA-256 before adopting it as `Cerune.lock` |

Both `--check` and `--diff` are read-only. A fresh selection uses local catalogs and archives. Append `--json` for `cerune-dependency-lock-check-v1` or `cerune-dependency-lock-diff-v1`, respectively. The diff lists `changes` by section and then by key. Whitespace alone can leave `changes` empty while `locked_sha256` and `candidate_sha256` differ because they cover the actual bytes. The reader rejects repeated keys within a JSON object.

| Record | What Cerune checks |
| --- | --- |
| Packages | Direct and transitive aliases and relative paths, project names and versions, exported library names and entries, and SHA-256 of the parsed manifest. Comments and line endings in a manifest can change without changing its settings. |
| Sources and imports | SHA-256 of the exact UTF-8 bytes read from each library and its private modules, and the resolved import paths. A one-byte change in a source file's line ending identifies the affected file. |
| Tests and native distribution | Test results, native build records and verification receipts carry SHA-256 of the actual lock file. |

With a read grant, checking, running, testing and building verify every dependency library before using its recorded text and import destinations. Application sources remain editable. The root project's setting selects verification for the whole graph. Displaying a plan only reads its configuration. The lock file can occupy up to 4 MiB. Reading the library files uses the usual source limits.

## Share a library as one file

From `examples/project_dependencies`, pack the temperature conversion library:

```sh
cerune project pack --manifest packages/temperature/Cerune.toml --allow-read packages/temperature -o temperature.cerupkg
```

`pack` type-checks the exported `degrees` library and writes its entry and imported `scale.ceru` to a new file. The first field on stdout is the SHA-256 of that file.

1. Copy `temperature.cerupkg`, the application's `Cerune.toml`, and `src/main.ceru` into an empty directory, preserving these paths.
2. Replace the copied manifest's `[dependencies.units]` table with the one below. Substitute the approved 64-digit digest for `<SHA-256>`.
3. In the copy, run `cerune project run report --manifest Cerune.toml --allow-read .`. It prints `68`.

```toml
[dependencies.units]
path = "temperature.cerupkg"
sha256 = "<SHA-256>"
package = "temperature"
version = "1.0.0"
```

The UTF-8 JSON format `cerune-source-package-v1` records the public library names, relative paths and text of the files the compiler read, and the destination of each import. It includes sources reached through transitive dependencies. Consumers can import the author's public library targets. Their compiler supplies the virtual standard modules.

Cerune verifies the digest before reading the package in memory. Aliases of identical package bytes share library types. Dependency locks record the package digest and the hashes of its source files. Git archives and source packages read for a project share a 64 MiB limit.

## Select a package by name and version range

Use the `temperature.cerupkg` from the preceding example. Run these commands in `examples/project_dependencies` to publish a catalog and convert 20 Celsius to Fahrenheit. [Example manifest](../../examples/project_dependencies/Cerune.catalog.toml)

```sh
cerune project catalog --allow-read . -o temperature-catalog.json temperature.cerupkg
cerune project run report --manifest Cerune.catalog.toml --allow-read .
cerune project lock --manifest Cerune.catalog.toml --allow-read . -o catalog-candidate.lock
```

`report` prints `68`. In `[dependencies.units]`, `catalog` names a file relative to the manifest declaring the dependency. With `package = "temperature"` and `require = "^1.0"`, Cerune selects the highest listed stable version from 1.0.0 up to but excluding 2.0.0. Package file names are relative to the catalog directory. `project list` and plan commands show the declaration. Execution reads files under the `--allow-read` grant.

Suppose an app requests `temperature` at `^1` and a library requests `~1.2` from the same catalog. Given `1.2.0`, `1.2.3` and `1.8.0`, both use `1.2.3`. Changing the app requirement to `~1.8` produces a diagnostic listing both aliases and requirements. Cerune groups requests by the resolved catalog directory, catalog file name and package name. A different catalog can publish a package with the same name and have its version selected independently.

Catalog entries require full versions such as `1.2.3`. Publishing two versions of the same package with equal precedence, such as `1.2.3+one` and `1.2.3+two`, produces an error. Select prereleases with an explicit prerelease requirement. [Version requirement syntax](https://docs.rs/semver/latest/semver/struct.VersionReq.html)

Inspect `catalog_selections` in `catalog-candidate.lock` for each dependency alias, its requirement, the selected version, file and SHA-256. To adopt the candidate in your project, save it as `Cerune.lock` and set `lock-dependencies = true` under `[project]`. Execution checks the recorded package even if the catalog has since been removed. Run `project lock` against a current catalog to prepare an updated candidate.

Aliases of one package from one catalog must also agree on the version, file and SHA-256 in the lock. If an older lock selected a different release for each alias, use `project lock` to generate a new candidate and review the common release before adopting it.

## Download a library from an HTTPS registry

Serve the files produced by `project pack` and `project catalog` on an HTTPS server, preserving the package paths relative to the catalog. The consumer supplies the catalog URL and curl executable. From a fresh copy of the temperature example, these commands download `temperature` and print `68`.

```sh
cerune project fetch --allow-registry <HTTPS-URL> --package temperature --require "^1.0" --curl <curl-path> -o temperature.cerupkg
cerune project catalog --allow-read . -o temperature-catalog.json temperature.cerupkg
cerune project run report --manifest Cerune.catalog.toml --allow-read .
```

`fetch` reads the catalog, selects the highest matching release, and requests its package file. It saves a new file after receiving HTTP 200 and checking its SHA-256 and embedded package name and version. The JSON on stdout records the catalog URL and SHA-256, requested range, downloaded URL, version and package SHA-256. Checking, testing and building subsequently use local files. Use `project lock` as described above to pin the selected version and run offline.

The initial registry is a static HTTPS server with anonymous access. curl verifies the certificate. Pass `--ca-file <PEM-file>` to trust a private certificate authority. Redirects produce an error. The catalog limit is 64 KiB, the package limit is 64 MiB, and each transfer has a 30-second timeout. curl connects directly with its user configuration and proxy environment disabled.

Run `cargo test --locked --features sqlite --test modules project_fetches_from_https -- --ignored` to try the whole exchange locally. The test uses Node.js, OpenSSL and curl to start a local registry and stops it after downloading. It compares the temperature conversion on four executors. On x64 Windows and Linux it also links a native executable with Clang and checks that it prints `68`.

## Use a library published in Git

The [Git temperature example](../../examples/project_dependencies/Cerune.git.toml) converts 20 Celsius to 68 Fahrenheit using a library at an earlier commit. Run these commands from `examples/project_dependencies`, replacing `<git-path>` with the path to the Git executable.

```sh
cerune project fetch --allow-git https://github.com/Cerune-Lang/Cerune.git --subdir examples/project_dependencies/packages/temperature --rev dfa3fa8ca171d8578f54ddf5e9ed1ee3b6f80b53 --git <git-path> -o temperature.tar
cerune project run report --manifest Cerune.git.toml --allow-read .
```

- **Fetch.** Git fetches the named commit from the authorized HTTPS repository. Cerune saves the Git archive to a new file. Omit `--subdir` for a library with its manifest at the repository root. To use a local repository, replace `--allow-git <URL>` with `--mirror <directory> --url <URL>`. In this case the author supplies the recorded upstream URL. Fetch requests Git protocol v2 and the exact commit ID, even after the branch advances. A remote that cannot supply that ID produces a fetch failure.
- **Pin.** Copy the reported `path` and `git` values into the dependency declaration. The revision is the full commit ID and `sha256` covers the entire tar. A Git version or export attribute that changes the archive bytes produces a different digest for review.
- **Use offline.** Copy the archive together with the project. Checking, running, testing and building then work without Git or a network connection. Cerune compares the tar SHA-256 and the commit ID in Git’s archive header, then extracts regular files and directories into temporary storage. All dependency archives together may occupy 64 MiB. Each tar permits up to 4,096 entries, including the Git header. A dependency lock records the archive pins, the source bytes actually read and the resolved imports.

Aliases for one URL and subdirectory share the same library types when the revision and archive digest match. Conflicting versions are diagnosed during dependency resolution. Use an explicitly selected local mirror for authenticated repositories. [Git archive format](https://git-scm.com/docs/git-archive)

## Check all targets before execution

```sh
cerune project check --manifest examples/project/Cerune.toml --allow-read examples/project
```

Pass the manifest directory to `--allow-read` to authorize reading sources under its declared roots for this invocation. The common frontend follows relative imports and type-checks each target. Virtual standard modules use their bundled definitions.

| Location | Check |
| --- | --- |
| Executable target entries | Exactly one private `fn main() -> void` and no top-level executable statements |
| Libraries and imports | May declare functions, types, constants and imports. Importing an executable target entry, declaring `main`, or using a top-level executable statement produces an error. |
| Filesystem sources | Directory-relative handles restrict reads to regular files under declared roots. Multiple hard links to a source and duplicate physical entries produce errors. |

On success the command prints each target and entry. Append `--json` for a `cerune-project-check-v1` result. Errors go to stderr with exit status 1. Reads have an 8 MiB per-file limit and a shared budget of 64 MiB and 1,024 file reads per invocation. Reading a shared module for another target counts again.

### Run an application with the checked sources

Run the following PowerShell commands at the repository root. `$digest` holds the SHA-256 of all sources loaded for the counter.

```powershell
Set-Location examples/project
$report = cerune project check --manifest Cerune.toml --allow-read . --sources --json | ConvertFrom-Json
$digest = $report.sources.count.source_sha256
cerune project run count --manifest Cerune.toml --allow-read . --source-sha256 "$digest" -- -2
```

A match prints `-1`. Append a blank line to `src/counter.ceru` after checking and repeat only the last command. The CLI exits with status 1 before starting the application and reports the expected and loaded digests on stderr. HIR, MIR, SSA and VM use the same in-memory compilation that passed the comparison.

| Field in `cerune-project-sources-v1` | What it records |
| --- | --- |
| `sources.count.files` | Source ID, name, UTF-8 byte length and content SHA-256 in load order, starting with the entry. For standard modules, `kind` gives the module name and version. |
| `sources.count.source_sha256` | SHA-256 over each file name followed by its text in load order. Each field starts with its byte length as an unsigned little-endian 64-bit integer. Project tests and Native builds record the same digest. |

`--sources` prints the inventory once all targets pass. Source text stays in the compiler. Editing a test-only file outside the imports of `count` leaves its digest unchanged. Use `--permissions-sha256` or a saved grant to check runtime permissions.

With `lock-dependencies = true`, the inventory also reports the SHA-256 of the accepted `Cerune.lock`. Try this example from the repository root.

```sh
cerune project check --manifest examples/project_dependencies/Cerune.locked.toml --allow-read examples/project_dependencies --sources --json
```

Adding a blank line at the end of `Cerune.lock` changes `sources.report.dependency_lock_sha256`, which covers every byte of the file. `sources.report.source_sha256` stays the same when the source names and contents in load order stay the same.

To run the reviewed temperature converter, change into `examples/project_dependencies` in PowerShell and pass both digests.

```powershell
$inventory = cerune project check --manifest Cerune.locked.toml --allow-read . --sources --json | ConvertFrom-Json
$app = $inventory.sources.report
cerune project run report --manifest Cerune.locked.toml --allow-read . --source-sha256 $app.source_sha256 --dependency-lock-sha256 $app.dependency_lock_sha256
```

The program prints `68` when both digests match. Use `--dependency-lock-sha256` with `lock-dependencies = true`. A change to `Cerune.lock` alone causes the check to fail before the application starts.

Project records use `/` in file names such as `src/counter.ceru`. If an older Windows record used `\`, obtain the new digest with `project check --sources`. The digest covers the exact UTF-8 bytes, so changing LF to CRLF changes it.

### Follow imports from an entry file

`project graph` shows the files loaded for one registered target and where each `import` leads. The compiler uses the read grant, dependency resolution and type checks of `project run`, then exits before executing the application. Run these examples from the repository root.

```sh
cerune project graph report --manifest examples/project_dependencies/Cerune.locked.toml --allow-read examples/project_dependencies
cerune project graph packet-store --manifest examples/sqlite/Cerune.toml --allow-read examples/sqlite
```

The [temperature converter](../../examples/project_dependencies/src/main.ceru) starts at `#1`. The name `units` comes from `Cerune.locked.toml`. File `#2` imports `scale.ceru` from its own directory.

```text
#1 src/main.ceru
   └─ pkg:units::degrees → #2 packages/temperature/src/degrees.ceru
                             └─ scale.ceru → #3 packages/temperature/src/scale.ceru
```

In [packet storage](../../examples/sqlite/app/tcp_blob.ceru), both the entry and `std:db::run` import `std:db`. The two lines `#1 -> #3` and `#4 -> #3` point to the same standard module. You can inspect this example without configuring a database or a TCP connection.

Append `--json` for a `cerune-project-graph-v1` report.

| Field | How to read it |
| --- | --- |
| `entry`, `sources` | Entry source ID and the target's file list and hashes from `check --sources`. A single file with no imports or public declarations uses ID 0. |
| `imports` | One entry per declaration in source load order, then declaration order. `from` and `to` are source IDs. Each entry records `path`, `alias`, `public` and the declaration's UTF-8 byte range `[byte_start, byte_end)`. |
| `packages` | The root is `.`. Each package lists its version, dependency aliases and destinations, manifest digest and source IDs. An unused dependency has empty `source_ids`. Git revisions and archive hashes appear where applicable. |
| `catalog_selections` | Requested range, selected version and file for each catalog dependency. Locked projects use the recorded selection. |

## Run an application by name

```sh
cerune project plan count --manifest examples/project/Cerune.toml
cerune project run count --manifest examples/project/Cerune.toml --allow-read examples/project -- -2
```

For this counter, `plan` reads only the manifest. It shows the entry `src/main.ceru` for `count`, the `hir` route, the directory to grant for source reads, and the declared roots `src` and `tests`. Append `--json` for the `cerune-project-run-plan-v1` report.

Both `project plan` and `project run` accept `--route <route>`. HIR is the default. For example, `cerune project run count --manifest examples/project/Cerune.toml --allow-read examples/project --route vm -- -2` executes the registered entry on the bytecode VM and prints `-1`. Each invocation runs the application once. File requests, process registrations and source positions apply on every route. Use the same route names to [compare passes in tests](#replay-the-same-readings-before-and-after-optimization).

Pass a registered target of `kind = "application"` to `run`. It reads the manifest afresh, checks the physical files for all registered entries, then checks the selected entry and its imports and passes that compilation to the IR executor. The example prints `-1`, or `5` with no arguments.

`--allow-read` authorizes compiler source reads. Use `--file-root` for application file access and `--process-config` for subprocesses. As with standalone `run`, `--trace` records execution and everything after the first `--` is an application argument.

### Check which files and child processes an application can use

The [copy example](../../examples/project_permissions/Cerune.toml) sets `run-permissions = true` under `[project]`. The adjacent `Cerune.permissions.toml` lists the names the application requests.

```toml
schema = 1

[run.copy]
file-read = ["note.txt"]
file-create = ["copy.txt"]
```

1. In `examples/project_permissions`, run `cerune project plan copy --manifest Cerune.toml`. The plan lists `note.txt` for reading and `copy.txt` for creation. The `permissions-sha256` value covers the exact bytes of the permissions file you reviewed.
2. Create a working directory called `data` and place a UTF-8 file named `note.txt` inside it. Use a directory where `copy.txt` does not already exist.
3. Substitute the digest from step 1 for `<SHA-256>` below. The app copies the input to `data/copy.txt` and prints its byte count. A changed permissions file stops the command before it reads the application sources.

```sh
cerune project run copy --manifest Cerune.toml --allow-read . --permissions-sha256 <SHA-256> --file-root data
```

To [run the same copy from saved IR or VM images](owned-routes.en.md#grant-file-access-to-a-saved-application), reuse the permissions you reviewed in step 1.

Each omitted list grants zero names. Calls made by an imported library use the running application’s list. File names match exactly, including case. An unlisted read or create operation stops before the OS opens the file. Its `file-v1` record reports `permission-denied`, the source position, and zero transferred bytes. The same check covers text and binary operations.

An application can request a registered child by name with `process-targets = ["formatter"]`. The caller selects its executable with `--process-config <JSON>`. A child is available only when both lists contain its name. Other names return `Unregistered`, which the application can handle. The child itself runs with the OS user's permissions.

For a TCP client, list `tcp-targets = ["echo"]` under the application. A server declares `tcp-listeners = ["inbox"]`. Pass the reviewed `--permissions-sha256` and the operator’s `--tcp-config` to `project run`. Both must list the name. Saved file grants apply only to files. [TCP configuration](tcp-client.en.md)

To call a [C function](c-ffi.en.md), list its registration name in the application’s `ffi-targets = ["hypot"]` and the operator’s `--ffi-config`. Pass `--permissions-sha256` to check the policy on each run.

A named application can also request SQLite operations in the permission file, for example `database = { read = true, write = false, ddl = false }`. Review the plan and pass its digest and `--db-config` to `project run`. The JSON selects the database and can further restrict the requested operations. Saved file grants authorize file connections only. [Run the table-count example](sqlite.en.md#run-a-registered-application-by-name)

Projects that omit `run-permissions` can still connect files and child processes through the launch options. A named `project run` needs a `database` declaration to connect SQLite. When launching a built Native executable, the operator selects the allowed database operations in `--db-config`.

### Save a file approval for later runs

On Windows and Linux you can store reviewed file names and their directory in your own configuration directory. This example approves one hour of VM runs for `copy`. If the earlier example created `copy.txt`, move it aside first so the application can create it.

```sh
cerune project grant create copy-vm --manifest Cerune.toml --target copy --route vm --allow-read . --file-root data --permissions-sha256 <SHA-256> --valid-for 3600
cerune project grant show copy-vm
cerune project run copy --manifest Cerune.toml --allow-read . --route vm --saved-grant copy-vm --file-root data
cerune project grant revoke copy-vm
```

`show` displays the read and create names, application, route, directories, digests, and issue and expiry times (Unix seconds) as JSON. Each run checks the project settings, permission declaration, loaded sources, dependency lock, and compiler executable. Applications with dependencies require `lock-dependencies = true` and a verified `Cerune.lock`. Directory IDs from open handles identify a directory replaced at the same path. The contents of permitted input files can change between runs.

Approvals live in `.cerune-grants-v1` under `LOCALAPPDATA` on Windows or `XDG_CONFIG_HOME` on Linux (the home directory when unset). Use an existing directory under your control outside the project and runtime file directory. Windows checks that the path is under the local application data directory assigned to the account. Linux checks that the effective user owns the directory and that other users lack write permission. After a source or configuration change, revoke the old approval, review the change, and create a new approval. Expiry and revocation apply to subsequent launches. For child processes supply `--permissions-sha256` and `--process-config` at each launch.

## Build a native executable by application name

From `my-counter`, preview the Linux x64 build, build it, then run the counter.

```sh
cerune project build native count --manifest Cerune.toml --plan --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project build native count --manifest Cerune.toml --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
./built/program -2
```

The preview reads only the manifest. Its JSON shows the entry, source roots, required read directory, target, linker, output directory and limits. The build rereads the manifest and checks the named application and its imports using the rules for `project run`. The last command runs the executable and prints `-1` followed by a newline. On Windows x64, select `--target x86_64-pc-windows-msvc`, supply the path to `clang.exe`, and run `.\built\program.exe -2`. Relative linker and output paths use the working directory of the command.

To build the checked sources, set `digest` to `sources.count.source_sha256` from `project check --sources --json`. Insert `--source-sha256 "$digest"` immediately before `--plan` and before `--allow-read` in the respective commands above. Even adding a blank line to the shared `src/counter.ceru` stops the build before it creates the output directory or starts the linker.

| Step | How the digest is used |
| --- | --- |
| `--plan` | Displays the supplied `expected_source_sha256`. The build reads the sources later. |
| `--allow-read .` | Hashes the loaded sources, checks the expected digest, compiles that same input and records the measured `project.source_sha256`. |
| `release native` | Checks the expected digest in the plan, when present, against the measured digest in the build record. |

For a locked application, pass `--dependency-lock-sha256` and the reviewed digest before `--plan` or `--allow-read`. The plan records `expected_dependency_lock_sha256`. The build checks it against the loaded `Cerune.lock` before creating the output directory. Release validation compares it with `project.dependency_lock_sha256` in the build record.

The build manifest records the plan in `project.plan`. Compare its `project.source_sha256` to the `source_sha256` from `project test --json` for the same application sources. Inspect `source-index.json` for the source names and `link-plan.json` and `link-result.json` for the Clang invocation and result. [Generation stages and native build options](native-build.en.md)

### Select the Native transformations by name

The [counter project](../../examples/project/Cerune.toml) declares `backend = "native"` for both `[profiles.baseline]` and `[profiles.inspect]`. Both build the same application.

| `--profile` | `transformations` | Representations in the build directory |
| --- | --- | --- |
| `baseline` | `[]` | HIR → MIR → LIR → Object |
| `inspect` | `["ssa"]` | HIR → MIR → SSA → MIR → LIR → Object. The original MIR, SSA, lowered MIR and their maps are saved. |

These commands package the `inspect` build on x64 Linux. On x64 Windows, select `x86_64-pc-windows-msvc` and supply the path to Clang.

```sh
cd examples/project
cerune project build native count --manifest Cerune.toml --profile inspect --plan --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project build native count --manifest Cerune.toml --profile inspect --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project release verify --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release-inspect.toml --target x86_64-unknown-linux-gnu --allow-read . --build built --receipt inspect.json
cerune project release package --receipt inspect.json --build built --archive count.tar.gz
```

The [release manifest](../../examples/project/Cerune.release-inspect.toml) selects `inspect` in `[native].profile`. Verification and packaging check the profile name, transformations and actual SSA setting against the build manifest. Use a release manifest without a named profile for a build made without one.

The profile selects transformations. Combining `--ssa` with `--profile` is an error. The caller selects the target, linker, output path, source read permission and whether to include source text on the command line.

## Inspect declared test cases

The [test manifest](../../examples/project/Cerune.test.toml) names a target and expectations for each case. `list` shows case names, target names and entries in name order. `plan` adds each route, argument vector, stdin, expected termination and stdout. Both commands read the two supplied configuration files, up to 65,536 bytes each. Cerune v0.13.0 also reads the expected output files named in `stdout_file`. An application case with a SQLite or TCP fixture also reads the project’s `Cerune.permissions.toml`. You can inspect a plan before creating the sources.

```sh
cerune project test list --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml
cerune project test plan --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml
```

| Case | Entry | Planned input and expectation |
| --- | --- | --- |
| `count-unit` | `tests/count.ceru` | HIR with no arguments. Expect the counting function check to print `true\n`. |
| `next-negative` | `src/main.ceru` | VM with the product argument `-2`. Expect the next integer, `-1\n`. |
| `next-overflow` | `tests/overflow.ceru` | All four routes add one to the largest `i64`. Check the prior output and the location of the addition. |

Set `schema = 1`. In each `[tests.<case>]`, `target` names a declared `test` or `application` target. Case names follow target naming rules. Use `route` for one executor (default `hir`), or list executors in execution order under `routes`. An empty list, duplicate routes, or supplying both fields is a configuration error. The optional `args` string array defaults to an empty vector and the optional `stdin` string defaults to empty UTF-8 input followed by EOF. Arguments use the existing runtime count, byte and embedded-NUL checks.

For normal completion, set `termination = "normal"` and specify the expected standard output in `[tests.<case>.expect]`. Append `--json` for the `cerune-project-test-list-v1` inventory. The plan includes inputs and expectations. When any case uses `routes`, `cerune-project-test-plan-v2` shows an ordered array for every case. Existing single-route manifests produce `cerune-project-test-plan-v1` with a scalar `route`.

### Specify multiple lines of expected output

The `elapsed` case in the [timing example](../../examples/project_timing/Cerune.test.toml) prints `sum`, the total `5550` and the elapsed time `77` on successive lines. Each line ends with a one-byte LF, for a total of 12 bytes. The original syntax is `stdout = "sum\n5550\n77\n"`. In Cerune v0.13.0 you can express the same expectation as follows.

```toml
[tests.elapsed.expect]
termination = "normal"
stdout_lines = ["sum", "5550", "77"]
```

Specify exactly one of `stdout`, `stdout_lines` and `stdout_file` in each `[tests.<case>.expect]`. For `termination = "runtime-stop"`, use the same options to specify the output before the stop.

| What to check | Setting | Expected bytes |
| --- | --- | --- |
| Exact line endings | `stdout = "a\r\nb"` | CRLF after `a`, ending immediately after `b` |
| LF after each line | `stdout_lines = ["a", "b"]` | `"a\nb\n"`, including the final LF |
| An empty line | `stdout_lines = ["a", "", "b"]` | `"a\n\nb\n"`, with one blank line between `a` and `b` |
| Zero bytes of output | `stdout = ""` or, in Cerune v0.13.0, `stdout_lines = []` | An empty string. A single empty entry in `stdout_lines = [""]` produces one LF. |
| Long output stored in a file | `stdout_file = "expected/session.stdout"` | Every UTF-8 byte in the file |

Each entry in `stdout_lines` represents the body of one line. An entry containing CR or LF after TOML decoding is a configuration error. To specify a particular line ending or omit the last newline, use `stdout` or `stdout_file`.

The `stdout` field also accepts TOML multiline strings. Saving this example with LF line endings gives the same 12 bytes as `elapsed` above.

```toml
stdout = """
sum
5550
77
"""
```

TOML strips the newline immediately after the opening `"""`. The newline between `77` and the closing `"""` is part of the expected output. To omit the final newline, write `77"""` on the last line.

Saving this multiline string with CRLF produced a 15-byte expectation in Cerune v0.13.0, `"sum\r\n5550\r\n77\r\n"`. To expect the same 12 bytes with either LF or CRLF in the manifest, write `\n` in `stdout` or use `stdout_lines`.

From the repository root, run these commands to inspect `tests.elapsed.expect.stdout` in the plan and check the VM result. The JSON plan includes the full text in `stdout` for all three forms. Use test data suitable for sharing.

```sh
cd examples/project_timing
cerune project test plan --manifest Cerune.toml --tests Cerune.test.toml --json
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --case elapsed --route vm --json
```

### Store long output in a file

The `parser` case in [Ribuné’s test manifest](https://github.com/Cerune-Lang/Ribune/blob/6d7616120329570faf3fa41bf1448dc051563800/Cerune.test.toml) puts 96 lines totaling 586 bytes in a single `stdout` string. The first 48 lines read `true`. Lines 49–51 read `main-parameters`, `duplicate-function` and `mixed-main`. To move this expectation into a file in Cerune v0.13.0, decode `tests.parser.expect.stdout` from the JSON plan and save all 96 lines, including the final LF, in `expected/parser.stdout`. In `[tests.parser.expect]`, replace the output setting with `stdout_file = "expected/parser.stdout"`.

| What to check | Requirements and limits |
| --- | --- |
| Location | Create `expected` beside the file passed to `--tests`. Place a regular file directly in that directory. Use a real directory and file, avoiding symbolic links and multiple hard links. |
| File name | After `expected/`, use one or more ASCII letters, digits, `_` or `-` and append `.stdout`. The name including the extension can take up to 255 bytes. Avoid [reserved file names](file-io.en.md) such as `NUL` or `COM1`. |
| Contents | Save as UTF-8. The comparison includes a leading BOM, CR, LF and any final newline. |
| Size | Up to 65,536 bytes per file and 1 MiB across the test manifest. Each case counts the file’s bytes toward the total, including cases sharing a file. |

### Add tests to an existing project

The `project init` example uses `tests/`. To fit an existing project, follow these steps.

1. Choose a location such as `test/`, `tests/` or the directory containing the implementation. Include that location in `[sources].roots`. Keep local dependency directories outside these roots.
2. Register the `.ceru` entry under `[targets.<name>]`. Use the target name, input and expected result in the test manifest. [Cordette](https://github.com/Cerune-Lang/Cordette/blob/090f2a901818ddc9a3f5e197c80d7a4da3548b30/Cerune.toml) uses [one suite](https://github.com/Cerune-Lang/Cordette/blob/090f2a901818ddc9a3f5e197c80d7a4da3548b30/Cerune.test.toml) for a dedicated calendar test and cases that run the application.
3. Use `project test list` to check case names and `plan` to check routes. Use `project check --sources` to inspect the sources reachable from each target.

Use each tool’s usual test command. The examples below can share a project with a Cerune entry registered at `tests/total.ceru`. At execution time, `cerune project test` checks that every registered entry exists, including those outside the selection, and follows imports from each selected entry.

| Tool | Example and command | Discovery |
|---|---|---|
| [Node.js](https://nodejs.org/docs/latest-v24.x/api/test.html#running-tests-from-the-command-line) | `tests/total.test.mjs` · `node --test` | Node finds `*.test.mjs` by name. Under the singular `test/`, it also runs files such as `helper.mjs`. |
| [Rust](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#tests) | `tests/total.rs` · `cargo test` | By default Cargo builds each Rust file directly under `tests/` as an integration test. |
| [Python](https://docs.python.org/3.14/library/unittest.html#test-discovery) | `tests/test_total.py` · `python -m unittest discover -s tests` | `unittest` looks for `test*.py` starting in the specified directory. [pytest](https://docs.pytest.org/en/stable/explanation/goodpractices.html#conventions-for-python-test-discovery) looks for `test_*.py` and `*_test.py`. |
| [Go](https://pkg.go.dev/cmd/go#hdr-Test_packages) | `sum/total_test.go` · `go test ./...` | Go looks for `*_test.go` in each package, often alongside the implementation. |
| [C#](https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-test) | `tests/TotalTests.cs` · `dotnet test tests/Probe.csproj` | The [SDK](https://learn.microsoft.com/en-us/dotnet/core/project-sdk/overview#default-includes-and-excludes) compiles `.cs` files under a project by default. Put the app and test `.csproj` files in sibling directories such as `src/` and `tests/` to keep test code out of the app. |

### Test an application with an empty SQLite database

The `empty-catalog` case in the [SQLite test manifest](../../examples/sqlite/Cerune.test.toml) gives the table-counting application an empty database. Run this from the repository root to compare `0\n` on HIR, MIR, SSA and the VM.

```sh
cerune project test --manifest examples/sqlite/Cerune.toml --tests examples/sqlite/Cerune.test.toml --allow-read examples/sqlite --case empty-catalog --json
```

In `[tests.<name>.sqlite]`, specify `initial = "empty"`, the allowed `read`, `write` and `ddl` operations, and the SQL execution limits. Each run receives a private database, so a table created by one case or route is absent at the start of the next run. For applications, planning checks the requested operations against the application’s declared permissions. Inspect the fixture and the permission file’s SHA-256 with `project test plan --json`.

The `store-packet` case starts with a row in the database. Set `initial = "tables"` and declare the table under that case's `sqlite.tables`.

```toml
[[tests.store-packet.sqlite.tables]]
name = "packets"
columns = [{ name = "payload", type = "blob" }]
rows = [[{ blob = [1, 2] }]]
expect_rows = [[{ blob = [1, 2] }], [{ blob = [0, 255, 13, 10] }]]
```

Use a compiler built with SQLite support for seeded tests. The runner creates SQLite STRICT tables in a new database, binds the initial cells and inserts the rows in order. The application opens the database with its declared permissions. After execution the runner reopens it read-only and compares the declared tables' column names and types and every row in rowid order. Column types are `integer`, `real`, `text`, `blob` and `any`. Write a cell as `"null"` or a typed value such as `{ integer = 7 }`. An `any` column preserves each cell's SQLite storage class. Real values must be finite.

Use up to 64 ASCII letters, digits or underscores per name. The prefix `sqlite_` is reserved for tables and `rowid`, `_rowid_` and `oid` are reserved for columns. Each case allows 16 tables with up to 32 columns and 256 initial and 256 expected rows per table. The table declarations may occupy 64 KiB in JSON. Use synthetic data suitable for publication because plans and release records include these declarations. Mismatch diagnostics identify the table, row number and, for differing cells, the column name.

The Native candidate and extracted executable each receive a fresh database. A required case with declared tables uses v4 release plans, verification receipts and distribution records. After all rows match, each run records the SHA-256 of the table names and expected rows in JSON as `sqlite_rows_sha256`. SQLite-only runs with empty databases keep v2.

### Test a TCP dialogue

Declare a TCP exchange under `[tests.<name>.tcp]`. Each run starts a new loopback peer. A registered app can use a name in its `tcp-targets` declaration. Write `send` and `expect` steps from the peer's point of view. Each `expect` reads the specified number of bytes and compares their contents. After the final step, the peer ends its write side and checks that the app closes without sending extra bytes. A mismatch identifies the byte offset in the reply. [Runnable dialogue](../../examples/network/README.en.md)

If the test peer fails to start, `project test --json` reports `ERROR`. In `diagnostic`, `TCP test peer (bind)` identifies a failure to bind the listening port, and `TCP test peer (spawn worker)` identifies a failure to start the worker thread. The OS error follows the operation name. A missing or extra reply byte after the application runs produces `FAIL` with the zero-based offset in the reply.

Each case allows up to 64 steps and 16 KiB of declared data in total. Set `send_limit` and `receive_limit` for individual transfers by the app. A release with a required TCP case and no seeded tables uses v3. Plans include the declared test bytes. The extracted executable repeats the exchange with a fresh peer and port.

### Expect a runtime stop

The `next-overflow` case prints `counting` and calls `next` with the largest `i64`. Adding one stops execution at `value + 1` in the imported module.

```toml
[tests.next-overflow]
target = "count-overflow"
routes = ["hir", "mir", "ssa", "vm"]

[tests.next-overflow.expect]
termination = "runtime-stop"
stdout = "counting\n"
stop = { family = "runtime-v1", code = "integer-overflow", source = "src/counter.ceru", line = 2, column = 12 }
```

Use the diagnostic family and reason code reported by `project test --json` in `result.stop`. Arithmetic uses `runtime-v1`, call depth uses `call-v1`, and arguments, file operations and standard I/O use `arguments-v1`, `file-v1` and `io-v1`. The source is the reported project-relative path with `/` separators, or a virtual module name such as `std:io`. Line and column identify the start of the failing expression, both counting from one. Columns count Unicode scalar values. Read `result.stop_origin` for the failing expression’s `node_id`, `source_id`, and half-open UTF-8 byte range `[byte_start, byte_end)`.

For example, compare the node and range to see which operation in `(a + b) / c` failed. A route that identifies a different expression in the same case fails even when the starting line and column agree. Registered tests, the test matrix and required release tests all make this comparison.

## Run the registered cases

In `project test`, options that take a value can appear in any order. For example, reuse `--manifest … --allow-read …` from `project check` and append `--tests …`. Supply each option once at most and put `--json` last. Use a path such as `./--name` for a filename starting with `--`. For `list` and `plan`, put the action first and supply the two file options `--manifest` and `--tests`.

```sh
cerune project test --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml --allow-read examples/project
```

| Case | Route | Expected and observed stdout | Result |
| --- | --- | --- | --- |
| `count-unit` | HIR | `true\n` (5 bytes) | PASS |
| `next-negative` | VM | `-1\n` (3 bytes) | PASS |
| `next-overflow` | HIR, MIR, SSA, VM | `counting\n` (9 bytes) before the expected stop | PASS |

For each route of each case, Cerune starts a fresh worker, checks the registered entry and its imports using the same source permissions as `project check`, and runs that compilation. The program receives the case’s arguments and UTF-8 stdin followed by EOF. Its file and subprocess connections are unconfigured. The worker compares stdout as bytes arrive.

### Locate the first difference in standard output

The v0.13.0 versions of `project test` and `project matrix run` compare expected and actual output byte by byte in UTF-8. For example, expecting `"桜!\nresult=2\n"` and getting `"桜!\nresult=3\n"` gives this message.

```text
stdout differs at byte 12 (line 2, byte 8)
```

The offset from the start of the output counts from zero. Line numbers and byte positions within a line count from one. The character `桜` occupies three UTF-8 bytes, making `桜!\n` five bytes. The next seven bytes, `result=`, also match. The digit differs at offset `5 + 7 = 12`, the eighth byte of line 2.

| First difference | Example message | What to check |
| --- | --- | --- |
| The actual output ends first | `line 4, byte 1, actual output ended` | The expectation for `elapsed` includes an extra blank line after `77`. The program stops after three lines. |
| The expected output ends first | `line 3, byte 3, expected output ended` | The expectation ends at `77` and the program writes another LF. |
| Different line endings | `line 2, expected CRLF, got LF` | The second line ends in LF where CRLF was expected. Check the TOML multiline string, the expected output file and Git’s line ending settings. |

With `--json`, `result.first_difference` gives the offset from the start and `result.stdout_bytes` gives the number of bytes written. Only a first difference of LF versus CRLF adds `result.stdout_line_ending`, as shown here.

```json
{"line":2,"expected":"CRLF","actual":"LF"}
```

The comparison for a candidate executable also uses the original bytes, including line endings. For a missing newline or a lone trailing CR, check the reported line and byte position.

### Read the test results

The result for each case covers both termination and standard output.

| Result | Meaning |
| --- | --- |
| PASS | Termination matched (including the specified reason and position for a stop), and every stdout byte matched. |
| FAIL | Output, termination, stop reason or source position differed. The report includes the number of bytes written before the stop. |
| ERROR | Cerune could not check or lower the program, a worker failed, or the plan or a repeated target’s sources changed. |
| TIMEOUT / CANCELLED | A running worker reached its deadline, or the suite ran out of time before starting the case. |

Before each route runs, the worker compares the test plan and, for locked projects, `Cerune.lock` with the records from the start of the suite. The first source check for each target sets the SHA-256 for later cases and routes using that target. For a release candidate, the application uses the Native build's digest from the first case onward.

A mismatch gives that route an `ERROR` before the worker sets up a test SQLite database or TCP peer. Packaging also rejects a verification record that lists different source digests for the same target.

Cases run in name order. Each case runs its routes in declaration order. The runner allows 10 seconds per worker (including source checks) and 120 seconds for all workers. It continues with later routes and cases after a failure while time remains. Exit status 0 requires at least one case and a PASS on every requested route.

For manifests using `routes`, `--json` returns `cerune-project-test-result-v2`. Each case has an ordered `runs` array with the route and its result. The case has `passed = true` when every route meets its expectation. Existing single-route manifests retain `cerune-project-test-result-v1`. Both formats include the entry, expected and actual byte counts, first difference, and any diagnostic. SHA-256 values identify the resolved declarations and each executed target’s source names and contents. To repeat the second example outside the runner, use `cerune run-vm examples/project/src/main.ceru -- -2`.

### Rerun a case or route

For example, check the overflow stop position on the VM with the following command.

```sh
cerune project test --manifest examples/project/Cerune.toml --tests examples/project/Cerune.test.toml --allow-read examples/project --case next-overflow --route vm --json
```

With only `--case`, the runner executes every route registered for that case. With only `--route`, it executes each case that declares that route. An empty selection is an error. The report uses `cerune-project-test-selection-v1`. In this example, `selected_runs` is 1 and `registered_runs` is 6. The `plan_sha256` identifies the same declarations as a full run.

Cerune v0.13.0 also accepts `--case=next-overflow`. Use `=` for names that start with `-`. For example, `--case=--json --json` selects the case named `--json` and prints the result as JSON.

### Preview a selection

Repeat the same filters when running the tests you previewed. Use `--target` with an [application or test target name](../../examples/project_line_size/Cerune.toml). Add `--case` or `--route` to keep only the combinations matching all filters.

```sh
cd examples/project_line_size
cerune project test preview --manifest Cerune.toml --tests Cerune.test.toml --target line-size --route vm --json
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --target line-size --route vm --json
```

In [this suite](../../examples/project_line_size/Cerune.test.toml), `eof` runs on HIR and `utf8-line` runs on HIR and VM. Selecting VM keeps one of the three runs, `utf8-line` on VM. A filtered run reports `cerune-project-test-selection-v1` even when every run matches.

`preview` reads the configuration files and the files specified by `stdout_file`. It shows case names, target names, entries, routes and counts. Its JSON schema is `cerune-project-test-preview-v1`. Use `plan` to inspect arguments, inputs and expected results.

Pass the preview’s `plan_sha256` to `--plan-sha256` at execution time to check the project and all registered cases. A change to expected output, including a file named in `stdout_file` or a case outside the selection, stops the run before execution. Replacing `stdout` with `stdout_lines` preserves `plan_sha256` when the resulting text and the rest of the settings stay the same. The command line chooses the filters each time. Source contents and the dependency lock are checked at execution time.

## Run selected cases and routes in order

The [counter test matrix](../../examples/project/Cerune.matrix.toml) checks overflow on SSA, the argument `-2` on the VM and the same overflow on HIR. Each `[[jobs]]` entry names a registered `case` and one of its declared `route` values.

```sh
cd examples/project
cerune project matrix plan --manifest Cerune.toml --tests Cerune.test.toml --matrix Cerune.matrix.toml
cerune project matrix run --manifest Cerune.toml --tests Cerune.test.toml --matrix Cerune.matrix.toml --allow-read .
```

`plan` reads the three manifests and the files specified by `stdout_file`. It shows the entries, run order, omitted case/route pairs and plan SHA-256. Pass `--plan-sha256 <displayed digest>` to `run` to catch changes to inputs, expectations or route order before starting a worker.

Jobs run sequentially in fresh processes. A matrix holds up to 128 jobs, with 10 seconds per job and 120 seconds overall. Each route receives the case's arguments and standard input. Runtime files and child processes are disconnected. Both overflow jobs pass when they print `counting\n` and stop with `integer-overflow` at line 2, column 12 of `src/counter.ceru`. After a failed job the remaining results are still recorded, and the command exits with code 1.

Add `--json` for each job’s arguments, standard input, expectation, verdict, the source SHA-256 and the dependency lock SHA-256 when present. The `omitted` list identifies registered pairs outside this matrix. The required distribution tests are declared in `Cerune.release.toml`.

## Test array and string allocation limits

[This example](../../examples/project_limits/src/main.ceru) prints `1`, copies two `i64` values into a dynamic array and prints it, then prints the concatenation of `"ab"` and `"c"`. The array uses 2 × 8 = 16 bytes. The new string uses 3 UTF-8 bytes.

| [Case](../../examples/project_limits/Cerune.test.toml) | `array_heap_limit` | `string_heap_limit` | Lines printed | Outcome |
| --- | ---: | ---: | --- | --- |
| `exact` | 16 | 3 | `1`, `[2, 3]`, `abc` | Normal exit |
| `short-array` | 15 | Default | `1` | Stop at `array_copy`, line 3, column 21 |
| `short-string` | Default | 2 | `1`, `[2, 3]` | Stop at `concat`, line 5, column 11 |

```sh
cd examples/project_limits
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --json
```

Each field accepts an integer from 0 through 67,108,864 bytes. An omitted field keeps its 64 MiB default. Zero catches the first operation that needs a positive number of bytes from that heap. Exceeding either limit stops the run with `allocation-limit-exceeded`. The JSON report shows the specified values for each case, the location of the failing expression and the number of bytes printed before the stop. Changing a limit changes the SHA-256 of the [matrix plan](../../examples/project_limits/Cerune.matrix.toml).

The [release candidate test](../../examples/project_limits/Cerune.release.toml) is `exact`. Add `--array-heap-limit 16 --string-heap-limit 3` to the Native build command. Verification and packaging check each limit specified by the candidate case against the build manifest. The other required cases run on their selected routes with their own limits. If any required case specifies a limit, the release plan, verification receipt and distribution record use v6.

## Replay the same readings before and after optimization

The [sample program](../../examples/project_timing/src/main.ceru) adds 6 to each value from 0 through 99 and sums them to get `4950 + 600 = 5550`. It reads the monotonic clock before and after the loop. Pass `elapsed` to print the difference in nanoseconds.

```sh
cd examples/project_timing
cerune project run measure --manifest Cerune.toml --allow-read . --route ssa -- elapsed
cerune project run measure --manifest Cerune.toml --allow-read . --route ssa-sccp-v1 --clock-samples-ns 0,77 -- elapsed
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read . --json
```

The first run measures elapsed time, which varies with the machine and its workload. The second supplies both readings and always prints `sum`, `5550`, and `77` on separate lines. Use the [repeated timing procedure](../../experiments/timing/README.en.md) to compare performance.

The [test manifest](../../examples/project_timing/Cerune.test.toml) accepts `hir`, `mir`, the original `ssa`, `vm`, and the SSA pass names in `cerune --help` as routes. For example, `ssa-sccp-v1` propagates constants and simplifies branches. Choose `ssa-licm-v1` to [move invariant computations before a loop](ssa-licm.en.md). Inspect the moves in `program.licm.json` from `observe`. Each named pass runs once on the original SSA. A saved file grant applies only to the exact route it names.

| Case | `clock_samples_ns` | Required result on each route |
| --- | --- | --- |
| `elapsed` | `"0,77"` | All three lines match and the program exits normally |
| `short` | `"0"` | After `sum` and a newline, the second read stops at line 16, column 15 with `clock-samples-exhausted`. NodeId and source range must match across routes |

Set `clock_samples_ns` to a comma-separated string of 1 to 10,000 nondecreasing decimal `u64` values starting at zero. Omitting it selects the live clock. Changing the samples or pass name changes the SHA-256 of the [matrix plan](../../examples/project_timing/Cerune.matrix.toml).

The [release plan](../../examples/project_timing/Cerune.release.toml) uses `elapsed` to check the candidate. When the required cases omit heap limits and at least one specifies readings, the plan, verification receipt and distribution record use v5. Both the candidate and the extracted executable receive the same readings. Packaging checks their executable hashes and output. Plans with neither setting retain v1 through v4.

## Read a native application release plan

Use `Cerune.release.toml` to choose the application to distribute, the tests it must pass, and the case to replay against its executable. Choose the application from `Cerune.toml` and the cases from `Cerune.test.toml`. Existing projects can add this file.

```toml
schema = 1

[native]
application = "count"
required-tests = ["count-unit", "next-negative", "next-overflow"]
candidate-test = "next-negative"
```

Run this command in `examples/project` to print the counter plan as JSON. For Windows x64, specify `--target x86_64-pc-windows-msvc`. The plan for this example reads the three named files. Cerune v0.13.0 also reads any files specified by `stdout_file` when planning a release.

```sh
cerune project release plan --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release.toml --target x86_64-unknown-linux-gnu
```

| Plan field | What to look for in the counter example |
| --- | --- |
| `required_tests` | Cases and routes appear in declared order. For `next-overflow`, the plan includes the output before the stop, the integer overflow diagnostic, and its source position. |
| `candidate` | Select one required case that expects the chosen application to complete normally. For `next-negative`, the executable should take the argument `-2`, write `-1\n` to stdout, exit with code 0, and leave stderr empty. |

Run the same command in `examples/project_line_size` to see a second plan. Its application, `line-size`, should count the five bytes in the stdin line `桜\r\n` and print `5\n`. Both plans describe the expected results before execution.

### Save the results for a native candidate

Run these commands from `examples/project_line_size` on x64 Linux. On x64 Windows use `x86_64-pc-windows-msvc` in both commands and supply the installed Clang path to `--linker`.

```sh
cerune project build native line-size --manifest Cerune.toml --allow-read . --target x86_64-unknown-linux-gnu --linker /usr/bin/clang -o built
cerune project release verify --manifest Cerune.toml --tests Cerune.test.toml --release Cerune.release.toml --target x86_64-unknown-linux-gnu --allow-read . --build built --receipt candidate.json
```

1. The build records SHA-256 digests of the application sources and linked executable. Rebuild in a new directory if an older build lacks the executable digest.
2. Verification runs every required case on every declared route in plan order. A case that expects a runtime stop must match the prior output, reason and source position.
3. The verifier checks the application name, entry, target, sources and executable against the build record. It runs a copy of the executable in a temporary directory with the candidate arguments and stdin, allowing up to ten seconds.

On success, `candidate.json` contains the plan, each route result, candidate input, observed output and exit code, and SHA-256 digests of the sources, executable and build manifest. For this example, `桜\r\n` on stdin must produce `5\n` on stdout, empty stderr and exit code zero. Use a new receipt filename outside the build directory. A mismatch produces a diagnostic on stderr and exit code 1.

### Package and run the extracted application

Use the `candidate.json` and `built` directory from the previous example. Run on the OS used to verify the candidate.

```sh
cerune project release package --receipt candidate.json --build built --archive line-size.tar.gz --json
```

1. The command checks that the receipt includes every required case and route, creates the distribution directory using the same steps as `release native`, and checks the executable and build manifest against the candidate digests.
2. It creates a tar.gz, extracts it into a fresh temporary directory, and checks every file against the original `SHA256SUMS`. It also compares the extracted executable and build manifest with the candidate SHA-256 digests.
3. It runs the extracted executable with the recorded arguments and stdin. Matching stdout, stderr and exit code publish the archive at the new path `line-size.tar.gz`.

Packaging the same build again with the same Cerune binary produces the same `tar.gz` SHA-256, even at a different archive path. The tar entries use a fixed modification time and zero user and group IDs. On Linux the executable has mode `0755` and other files have mode `0644`. A fresh build from source can differ because of linker timestamps or paths in the build records.

The JSON on stdout identifies the input receipt and archive by SHA-256. It also records the extracted entry, executable and manifest digests, arguments, input and observed result. A mismatch is reported on stderr. For the counter, run the same command with `--archive count.tar.gz`.

### Verify a counter release candidate

On x64 Windows or Linux, run the following command from the repository root. Supply the Cerune CLI, the project created by `project init`, and the directory containing the native build of its `count` application for the current OS.

This script compares the project's test plan with `examples/project/Cerune.test.toml`. For a counter created with an earlier release, run the script from that release’s repository checkout so it reads the matching template.

```sh
node scripts/verify-project-counter.cjs <cerune-path> <project-directory> <native-build-directory>
```

The script checks that the required counter cases are registered and runs every case on every declared route, including additional cases. It compares the source SHA-256 for `count` with the build record and runs a copy of the executable with `-2`. Exit code 0, the three stdout bytes `-1\n`, and empty stderr produce a JSON receipt containing the full suite results and the SHA-256 of the executable that ran.

### Package the counter and run the extracted executable

```sh
node scripts/verify-project-counter.cjs <cerune-path> <project-directory> <native-build-directory> --package count.tar.gz
```

On x64 Windows or Linux, the script runs the candidate checks above and uses `cerune release native` to create the distribution directory. The host's `tar` compresses the whole directory and extracts it into a fresh directory. The script checks the extracted files against the original `SHA256SUMS`. It compares the executable and build manifest hashes with the candidate receipt before running the extracted counter with `-2`.

Exit code 0, stdout `-1\n`, and empty stderr complete the check. The script saves the archive to the specified new file and prints a JSON report containing the full candidate test results, the extracted run, and the hashes of the executable and archive. The Windows and Linux Native CI jobs save this report as `counter-distribution.json`.

[Project management #338](https://github.com/Cerune-Lang/Cerune/issues/338) · [Testing #339](https://github.com/Cerune-Lang/Cerune/issues/339) · [CLI #340](https://github.com/Cerune-Lang/Cerune/issues/340)
