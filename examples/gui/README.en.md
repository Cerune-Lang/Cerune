# Draw and interact

[日本語](README.md) · [Source](counter.ceru) · [Events and drawing](../../docs/design/gui.en.md)

Run at the repository root. [Release builds and gallery](../gallery/README.en.md)

| Sample | Try it |
| --- | --- |
| [Ink](ink.ceru) | Drag to draw. Radial repeats the stroke every 30 degrees. Clear opens a confirmation. Keep drawing returns to the sketch. Clear all resets the path with `array_empty::<Sample>()` and reserves space for 128 points. |
| [Prism](cube.ceru) | Select the cube and turn with arrow keys. Toggle Glass and adjust focal length. |
| [Orbit](orbit.ceru) | Pause, step through the animation and save the interval. |
| [Counter](counter.ceru) | Press a button and place a point. |

<img src="ink.png" width="42%" alt="Twelve rotated strokes"> <img src="prism.png" width="42%" alt="Cube in perspective">

## Replay Studio from a release archive

The [distribution test](../../.github/workflows/compiler-archive-smoke.yml) pairs the compiler and GUI from the same run. Put the compiler on PATH. Save the GUI archive and its `.sha256` together and pick the instructions for your OS. For Linux arm64 replace `x86_64` with `aarch64` in the filename. Use the Apple Silicon archive on macOS. Linux keyboard input uses libxkbcommon and XKB keymaps.

```sh
# Linux x64
archive=cerune-gui-x86_64-unknown-linux-gnu.tar.gz
font=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
sha256sum -c "$archive.sha256"
```

```sh
# macOS Apple Silicon
archive=cerune-gui-aarch64-apple-darwin.tar.gz
font="/System/Library/Fonts/Supplemental/Arial.ttf"
shasum -a 256 -c "$archive.sha256"
```

After a successful check, extract into a new directory and replay the actions.

```sh
mkdir studio-test && tar -xzf "$archive" -C studio-test && cd studio-test
./cerune-gui --font "$font" --size 680x620 --settings studio.json \
  --replay gallery/studio.txt --out frames -- run gallery/studio.ceru
```

Look for the day and night views in `frames/studio.png` and `frames/night.png` and a value of 1 for `studio.night` in `studio.json`. CI repeats the actions with a fresh store and `--observe` and compares both PNGs and the settings. Windows x64 runs the same check from a ZIP. Linux and macOS packages contain the GUI and gallery. Choose a local font at launch.

## Replay and display on Linux and WSL 2

Use this checkout's development build of `cerune-gui` to replay the [Ink gestures](ink.txt). Start at the repository root with Rust and a trusted TrueType font that covers the text in your application. Choose a new output directory.

On Ubuntu, install `libxkbcommon-dev` for the build and `xkb-data` and `fonts-dejavu-core` for the tests below.

```sh
cargo build --locked --bin cerune
cargo build --locked --manifest-path tools/gui/native/Cargo.toml --bin cerune-gui
export CERUNE="$PWD/target/debug/cerune"
export CERUNE_GUI_TEST_FONT=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
tools/gui/native/target/debug/cerune-gui --font "$CERUNE_GUI_TEST_FONT" \
  --size 520x590 --observe --replay examples/gui/ink.txt --out target/ink-linux \
  -- run examples/gui/ink.ceru
cargo test --locked --manifest-path tools/gui/native/Cargo.toml
```

The first `save` writes the twelve strokes to `ink.png`. After clearing the checkbox, the next save writes `single.png`. Linux replay draws in memory and runs without a display.

With a Wayland compositor, use the same build and environment to open [Counter](counter.ceru).

```sh
tools/gui/native/target/debug/cerune-gui --display wayland --font "$CERUNE_GUI_TEST_FONT" \
  --size 400x380 --observe -- run examples/gui/counter.ceru
```

Click **Add one**, then press Enter. The count reaches 2. Resize the window and look for `event R target 0` in the terminal. Select **Close** to exit. For X11, change `--display wayland` to `--display x11`. Interactive display on WSL 2 requires a display server such as WSLg.

## Replay and display on macOS

Use Rust and Xcode Command Line Tools. These commands replay Ink and then open Counter with the development build. You can substitute a local TrueType font. Choose a new output directory.

```sh
cargo build --locked --bin cerune
cargo build --locked --manifest-path tools/gui/native/Cargo.toml --bin cerune-gui
export CERUNE="$PWD/target/debug/cerune"
export CERUNE_GUI_TEST_FONT="/System/Library/Fonts/Supplemental/Arial.ttf"
tools/gui/native/target/debug/cerune-gui --font "$CERUNE_GUI_TEST_FONT" \
  --size 520x590 --replay examples/gui/ink.txt --out target/ink-mac \
  -- run examples/gui/ink.ceru
tools/gui/native/target/debug/cerune-gui --font "$CERUNE_GUI_TEST_FONT" \
  --size 400x380 --observe --display appkit -- run examples/gui/counter.ceru
```

Click **Add one** and press Enter to reach 2. Select **Close** to exit. See [Events and drawing](../../docs/design/gui.en.md) for CI coverage.

## Draw directly on Windows

Build both executables with Rust. At runtime they use Cerune and Windows APIs.

```powershell
cargo build --locked --bin cerune
cargo build --locked --release --manifest-path tools/gui/native/Cargo.toml
$env:CERUNE = (Resolve-Path target/debug/cerune.exe).Path
$gui = "tools/gui/native/target/release/cerune-gui.exe"
& $gui --size 560x650 -- run examples/gui/cube.ceru
```

Replay the [pen strokes](ink.txt) in memory. Choose a new directory. The final test compares PNGs for four samples across HIR, MIR, SSA and VM on the same machine.

```powershell
& $gui --observe --size 520x590 --replay examples/gui/ink.txt --out target/ink -- run examples/gui/ink.ceru
cargo test --locked --manifest-path tools/gui/native/Cargo.toml
```

Set `$env:CERUNE_GUI_LINKER = (Get-Command clang.exe).Source` before testing to compare executables produced by `build native` as well.

Try the [cube script](cube.txt) as well. The [Orbit script](orbit.txt) checks saving, so add `--settings target/orbit.json` before the first `--`.

For generated C, LLVM, direct assembly, QBE and WAT, install Clang and QBE 1.3 and adjust the QBE path below. The [comparison script](../../scripts/check-gui-generated.ps1) keeps the generated files in a fresh directory and checks each PNG against its HIR SHA-256.

```powershell
cargo build --locked --manifest-path experiments/wat_host/Cargo.toml --target-dir target/wat-host
./scripts/check-gui-generated.ps1 -Qbe C:/tools/qbe.exe -WatHost target/wat-host/debug/cerune-wat-host.exe
```

## Press a button twice in a browser

From the repository root, use Node.js 22 or later and Google Chrome. Set `CERUNE` to the built executable or put this build of `cerune` on PATH. The final command opens a new window.

```sh
cargo build --locked --bin cerune
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/host.mjs -- run examples/gui/counter.ceru
```

Press Add one twice for 0 → 1 → 2. Click the drawing to move the point. Use Close to exit. Tab selects a control and Enter activates it. On the drawing, Enter selects its centre.

To replay the same two clicks without a window, send this LF-terminated input to `cerune run examples/gui/counter.ceru`.

```text
A
1
A
1
Q
```

Standard output contains three frames. In each line starting with `[13,`, the second number is the count, successively 0, 1 and 2.

## Play and step through a drawing

[Orbit](orbit.ceru) requests one tick per frame. Select the dial and use the arrow keys to pause and step. Change the interval, press Save interval and launch again.

```sh
node tools/gui/host.mjs --settings target/orbit.json -- run examples/gui/orbit.ceru
```
