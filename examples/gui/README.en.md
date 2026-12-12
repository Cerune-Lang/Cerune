# Press a button twice

[日本語](README.md) · [Source](counter.ceru) · [Events and drawing](../../docs/design/gui.en.md)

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

### Qt Widgets

Use Python 3.12 or 3.14 and Node.js 22+. The Qt presenter uses native widgets and QPainter. For offscreen tests on Ubuntu, install `libegl1`, `libgl1`, `libxkbcommon0` and `fonts-dejavu-core`.

```sh
python -m venv target/gui-qt
```

Activate with `target/gui-qt/Scripts/Activate.ps1` in PowerShell or `. target/gui-qt/bin/activate` on Linux. Set `CERUNE` to the compiler as above.

```sh
python -m pip install --only-binary=:all: -r tools/gui/requirements.txt
node tools/gui/host.mjs --backend qt --settings target/orbit.json -- run examples/gui/orbit.ceru
```

Set `CERUNE_PYTHON` to the virtual environment's Python executable to include Qt in `node --test tools/gui/motion.test.mjs`. With `GUI_PREVIEW=1`, the offscreen test saves its own widget to `target/gui-preview/orbit-qt.png`.
