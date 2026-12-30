# Getting started with Cerune

[日本語](getting-started.ja.md) · [What changed in v0.13.0](distribution/v0.13.0-notes.en.md)

Print `Hello, Cerune!` in your terminal, then create and test a small app. The release includes the tools for both tasks.

## 1. Install for your OS

Save the download and its SHA-256 file from the [official release](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.13.0) in an empty folder. Open a terminal there. If the checksum fails, check the source and both file names before proceeding.

### Windows x64

[Cerune-0.13.0-Setup-x64.exe](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/Cerune-0.13.0-Setup-x64.exe.sha256)

[Compare the hash](https://learn.microsoft.com/powershell/module/microsoft.powershell.utility/get-filehash) in PowerShell.

```powershell
$file = 'Cerune-0.13.0-Setup-x64.exe'
$expected = ((Get-Content -LiteralPath "$file.sha256" -Raw) -split '\s+')[0]
(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $expected
```

When you see `True`, open the downloaded `.exe`. Leave the PATH option checked to register `%LOCALAPPDATA%\Programs\Cerune` and its `gui` directory for your account. Close the terminal application and reopen it.

### Linux and macOS

| OS | `target` · SHA-256 |
| --- | --- |
| Linux x64 | [`x86_64-unknown-linux-gnu`](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-x86_64-unknown-linux-gnu.tar.gz) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-x86_64-unknown-linux-gnu.tar.gz.sha256) |
| Linux ARM64 | [`aarch64-unknown-linux-gnu`](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-unknown-linux-gnu.tar.gz) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-unknown-linux-gnu.tar.gz.sha256) |
| macOS Apple Silicon | [`aarch64-apple-darwin`](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-apple-darwin.tar.gz) · [SHA-256](https://github.com/Cerune-Lang/Cerune/releases/download/v0.13.0/cerune-kit-0.13.0-aarch64-apple-darwin.tar.gz.sha256) |

Use x64 for `uname -m` output of `x86_64` and ARM64 for `aarch64` or `arm64`. Substitute the target from the table on the first line.

```sh
target=x86_64-unknown-linux-gnu
file="cerune-kit-0.13.0-$target.tar.gz"
if [ "$(uname -s)" = Darwin ]; then
  shasum -a 256 -c "$file.sha256"
else
  sha256sum -c "$file.sha256"
fi && tar -xzf "$file" &&
  ./cerune-kit/cerune install --user --path
```

`--path` uses `SHELL` to choose the Bash startup files (`.bashrc` and the active login file) or Zsh's `.zshrc`. Open a new terminal. To continue in this one, run `export PATH="$HOME/.local/share/cerune/bin:$PATH"` once.

For another shell, linked configuration files or custom access controls, omit `--path` and add `$HOME/.local/share/cerune/bin` yourself. See [startup files and manual installation](distribution/compiler/README.en.md).

**Publisher verification**  SHA-256 checks file integrity. The v0.13.0 Windows installer has no publisher signature. The macOS binaries have no Developer ID signature or notarization. If your OS warns you, check the download source and your device policy. [Apple's guidance](https://support.apple.com/en-us/102445)

## 2. Check the version and files

```sh
cerune --version
cerune doctor
```

Look for `cerune 0.13.0` and a `kit:` line with the target and verified file count. If an older version starts, use `where.exe cerune` on Windows or `type -a cerune` on Linux and macOS to find which directory takes precedence.

## 3. Run a program

Create a workspace outside the installation directory. Save this line as `hello.ceru` in UTF-8.

```cerune
print("Hello, Cerune!");
```

Run the following command in that directory to see `Hello, Cerune!`.

```sh
cerune run hello.ceru
```

## 4. Create a project

Start in a directory with no existing `hello` folder.

```sh
cerune project init hello
cd hello
cerune project list --manifest Cerune.toml
cerune project check --manifest Cerune.toml --allow-read .
cerune project run count --manifest Cerune.toml --allow-read .
cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .
```

The `count` app registered in `Cerune.toml` adds 1 to 4 and prints `5`. The `--allow-read .` flag grants access to source files under the current directory. Three cases run six times in total. The overflow case passes when the output before the stop, the reason and the source location all match.

| Next step | Tools |
| --- | --- |
| Explore and format code | [Examples](../examples/README.en.md), `cerune fmt` and `cerune project fmt` |
| Connect an editor | Start the [language server](design/formatting.en.md) with `cerune lsp` |
| Run a GUI | [Studio](../examples/gui/README.en.md) and `cerune-gui`. Linux needs libxkbcommon, XKB layouts and a font. Windows also includes `cerune-print`. |
| Build an executable | [Native builds](design/native-build.en.md) use Clang and the OS development tools on x64 Windows and Linux. |

## 5. Update or uninstall

Save your work and close Cerune processes first. If you edited a bundled example, copy your work outside the installation and restore the original file.

| Installation | Update | Remove |
| --- | --- | --- |
| Windows Setup | Run the new installer | Select Cerune in [Settings → Apps → Installed apps](https://support.microsoft.com/windows/4b55f974-2cc6-2d2b-d092-5905080eaf98) |
| Linux or macOS `--user` | Extract the new kit into an empty folder and repeat `install --user --path` | `cerune uninstall --user` |
| A directory you chose | Install into a new directory and switch PATH | Remove your manual PATH entry, check your files and delete the old directory |

Uninstall removes the PATH entries added by setup. Reopen your terminal to check. If WSL 1 cannot move the running executable, run `./cerune-kit/cerune uninstall --user` from the extracted download.

**Coming from v0.12.0**  Keep your manual installation and projects while installing the new version. Repeat step 2 and run your existing project tests. You can still invoke the old compiler by its full path. Read the [migration notes](distribution/v0.13.0-notes.en.md) before rebuilding saved IR or VM programs or approving changed sources.
