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
