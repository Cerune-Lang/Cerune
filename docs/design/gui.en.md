# Drawing a frame and waiting for input

[日本語](gui.ja.md) · [Run the counter](../../examples/gui/README.en.md) · [Module source](../../src/standard/gui.ceru)

[Pointer capture, selection and replay tests](gui-interaction.en.md) · [CPU and GPU comparison](gpu-rendering.en.md)

## Two presses

```text
Cerune main                            Host
count = 0  → begin … present ────────→ show 0 and a button
           ← next_event ←───────────── press Enter on button 1
count = 1  → begin … present ────────→ show 1 and a button
           ← next_event ←───────────── click button 1
count = 2  → begin … present ────────→ show 2 and a button
return     ← next_event ←───────────── close the window
```

Of the [options in issues #254–257](https://github.com/Cerune-Lang/Cerune/issues/256), the first implementation delivers events as values. Direct callbacks would need per-platform rules for reentry, threads and lifetimes after unregistering. Chrome handles DOM focus, keyboard controls, text layout and SVG. Application code uses ordinary Cerune functions, loops and value copies.

## From a cube edge to the screen

```text
[x, y, z] → std:draw::space rotation, near clipping and perspective
                                           ↓
[pen samples] ────────────────→ std:draw lines and triangles
                                           ↓
[std:gui buttons and sliders] → one command stream → Windows pixels / Linux and macOS windows or PNG / browser SVG
```

[2D](../../src/standard/draw.ceru) uses integer coordinates. In `compose(a, b)`, b acts first. Linear coefficients use 1000 for unit scale. A turn has 72 steps. Integer division truncates toward zero in both composition and application. Rotate original points at each step to avoid accumulating rounding errors.

[3D](../../src/standard/draw_space.ceru) uses increasing z away from the camera. Clip lines and triangles at `near`, then offset the centre by `x * focal / z` to the right and `y * focal / z` down. Nonpositive near or focal values skip the primitive. Keep intermediate calculations within i64 and projected coordinates within ±1000000. Draw opaque faces far to near. Draw order alone cannot resolve intersecting surfaces. In the [Armillary](../../examples/gallery/print.ceru) still, the example computes the height of each surface at each sample and shades the nearest one.

## Windows and other displays

The [drawing library](../../tools/gui/native/src/lib.rs) uses `no_std` with `alloc`. Supply 32-bit XRGB rows, stride in pixels and glyph coverage. Cerune computes wrapping, widget placement, hit testing and blending. The [Windows adapter](../../tools/gui/native/src/win.rs) provides input, glyph masks and presentation. A LiseOS port needs allocation, fonts, input, display transfer and timing.

On Windows, `--size 480x360` requests a client area of 480×360 layout units. The window presents it at 480×360 pixels at 100% (96 DPI) and 720×540 at 150% (144 DPI). On a [scale change](https://learn.microsoft.com/en-us/windows/win32/hidpi/wm-dpichanged), the host applies the rectangle suggested by Windows and maps the center of each displayed pixel back to the widget. `--observe` reports DPI and layout dimensions. Replay still produces a 480×360 PNG.

[Linux and macOS replay](../../examples/gui/README.en.md) takes the event sequence from `--replay` and one font from `--font`. The [glyph adapter](../../tools/gui/native/src/font.rs) uses the Rust crate ab_glyph to calculate coverage for each character. Choose a font with Japanese glyphs for Japanese text. Glyph widths affect line breaks and widget positions, so use the same OS, font, dimensions and initial settings when comparing PNGs. Each recorded `tick` advances the animation by one step.

With [`--display wayland`](../../tools/gui/native/src/linux/wayland.rs), the host acknowledges the compositor's size before sending the first frame. While the compositor holds both pixel buffers, the host retains the latest complete image. Each `wl_buffer.release` makes that buffer available for another transfer.

```text
Click / key → select widget → send event to Cerune → drawing commands → pixels
Replay      → select widget → send event to Cerune → drawing commands → PNG
```

[`--display x11`](../../tools/gui/native/src/linux/x11.rs) uses 24-bit TrueColor in 32-bit pixels with native byte order. It sends whole rows within the server's request limit and keeps a complete pixmap on the server to repaint exposed areas. The [Xvfb test](../../tools/gui/native/tests/x11.rs) compares every pixel before and after repaint and checks that Cerune receives each action exactly once and in order. Key handling covers the first group of the core map, Shift and Caps Lock for ASCII letters.

The [macOS AppKit adapter](../../tools/gui/native/src/appkit.m) copies the finished pixels for display. Each point corresponds to one pixel, with mouse coordinates measured from the top left. On Apple Silicon, CI replays [seven examples](../../tools/gui/native/tests/replay.rs) through HIR, MIR, SSA and VM and compares PNGs within each environment. A [hidden window test](../../tools/gui/native/tests/appkit.m) exercises image retention, resize, click, committed characters (日 and 🌙) and close. IME composition, Retina sharpness and focus between windows still need hardware checks.

A [private Wayland test server](../../tools/gui/native/tests/wayland.rs) resizes Counter from 320×350 to 400×380, clicks and presses Enter. It compares every pixel against the replay PNG showing a count of 2, then requests closure. Keys use the XKB map sent by the compositor. [#472](https://github.com/Cerune-Lang/Cerune/issues/472) tracks Japanese IME composition and display scaling.

Pass `--style FILE.json` to style named groups. For instance `{"menu":{"width":220,"gap":8,"pad":12,"panel":true}}` draws a menu 220 pixels wide. Use `grow` to share spare row width, `font` for text height, `accent` for emphasis and `lightInk` and `darkInk` for integer RGB colors on light and dark backgrounds. Tab and Shift+Tab change focus. The wheel scrolls.

[Replay tests](../../tools/gui/native/tests/replay.rs) use display pixels relative to a widget and exercise hit testing. When motion outpaces drawing, the latest pending move wins. Across displays compare delivered input and commands because fonts and edge coverage vary.

## Drawing

[Koi](../../examples/gallery/koi.ceru) draws ripples and scales with these commands.

| Call in `std:draw` | Order on gui-v1 |
| --- | --- |
| `path(borrow points, closed, width, color)` | Lines (23) join 2–4,096 points in order. A closed path adds a line from the last point to the first. |
| `indexed_image(origin, width, height, zoom, borrow pixels, borrow palette)` | Read up to 4,096 pixels row by row from the top left. Each run of the same color becomes one rectangle (21). A u8 index selects one of 1–256 palette entries. A value of −1 leaves the background visible. |

Both calls validate coordinates, dimensions and colors before sending any commands. Invalid arguments return `false` and success returns `true`. Each frame can contain 16,384 commands including controls. Native `--smooth` samples circles and lines at four offsets (±¼ pixel on each axis) and blends the color in proportion to the number of samples inside. Use the same setting when comparing replays.

Pass a title and background, foreground and accent colors to `begin`. Use `rgb(r, g, b)` to construct colors. Close each group and canvas with `end()`.

| Call | Effect |
| --- | --- |
| `row` / `column` | Arrange children horizontally or vertically. Part names start with a lowercase letter and use up to 64 lowercase ASCII letters, digits or hyphens. |
| `label` / `number` | Show text or a signed 64-bit integer |
| `button` / `action` | Activate a control. An action has a selected state and contains text or graphics until end. |
| `input` | Submit a single line of up to 4096 UTF-8 bytes with Enter |
| `canvas` | Define width and height. Coordinates start at the top left, increasing right and down. Draw with rect, circle, line and triangle. |
| `present` | Complete the frame and flush stdout |

Use `--style <file.css>` for a trusted local stylesheet. Select a part with `[data-part="name"]` and read `--paper`, `--ink` and `--accent`. Interactive IDs must be unique within a frame and range from 1 to 999999999. Decorative canvases use 0.

## gui-v1 and shutdown

The [host](../../tools/gui/host.mjs) starts the selected presenter and a Cerune process. Reserve stdout for frames and stdin for events. Each command consists of an array of nine integers, LF, a UTF-8 body of the byte length in the last field, and LF. The first number identifies the command. The [decoder](../../tools/gui/protocol.mjs) checks frame size (4 MiB), command count (16384), nesting (64 levels), IDs and order before presenting a complete frame.

| Input, each item terminated by LF | next_event result |
| --- | --- |
| A, ID | ACTIVATE |
| P, ID, x, y | POINTER in canvas coordinates after scaling. Keyboard activation uses the centre. |
| R, width, height | RESIZE with the latest dimensions after continuous resizing |
| T, ID, text | SUBMIT |
| Q or EOF before an event | CLOSE |
| Unknown command or truncated input | INVALID. End the loop. |

Invalid UTF-8 and oversized lines follow the standard input stop rules. The host accepts one response per frame. In the browser, extra activations during processing and stale frame numbers are ignored. Closing the page sends Q and EOF. After five seconds the host requests termination if the child is still running. The browser closes on process exit.

## Observation and scope

Host option `--observe` writes frame number, kind, target ID and command count on presentation to stderr. In the browser, `snapshot()` returns an immutable copy of the latest 256 entries. Both omit search text and frame bodies. Use `emit-sources` to read the bundled source and `emit-ir` to inspect its input and drawing operations. Saved frames contain user-supplied text.


## Animation and input

The browser uses DOM and SVG. On Windows, Linux and macOS, Cerune paints the pixels and transfers them to a window. Each presenter returns at most one event per frame. A tick becomes eligible after the specified delay following presentation. Input cancels the pending tick. Request another with `after(id, ms)` outside the layout, once per frame (16–60000 ms). Step the simulation on TICK, never on a redraw alone. This gives reproducible step order, with no fixed frame rate guarantee.

| Request | Input | Event |
| --- | --- | --- |
| checkbox / slider (0 to maximum) | V, ID, value | CHANGE, x is 0 or 1 for a checkbox |
| sketch | D, M or U followed by ID, x, y | PRESS, DRAG or RELEASE in canvas coordinates |
| after | F, ID | TICK |
| key_canvas with keyboard focus | K, ID, direction | KEY, x is LEFT, UP, RIGHT or DOWN (1–4) |
| load_setting / save_setting | S, ID, value, status | SETTING, x holds the value, y holds the status |

Canvas `text` uses a baseline in pixels. `rounded` takes a corner radius. `opacity` sets alpha from 0 to 100 for subsequent shapes and resets to 100 on the next canvas.

## Drag to adjust the lens

Drag **Focal length** from left to right in [Prism](../../examples/gui/cube.ceru). Lens changes from 140 to 440 while the button is down. Use the `x` of each `CHANGE` to draw the next preview. For a file or network operation, let the user commit the preview with a Save button.

```text
Press → retain ID → move → map to current width → CHANGE → redraw
                     ↑                                        │
                     └──────────── still held ────────────────┘
Release → apply final position → clear capture
Cancel  → keep delivered value → clear capture
```

- Coordinates received outside the control clamp to 0 or the maximum. Repeated positions producing the same integer send one change. Right and Up add one. Left and Down subtract one.
- A held pointer defers timer delivery. Recalculate positions after scrolling or redrawing. Losing capture or focus, removing the target or changing its type, label or maximum cancels the gesture. Previously accepted moves keep their order.
- In the [replay](../../examples/gui/cube.txt), `move 5 10 20` uses control coordinates. `move-to 900 700` and `up-at 900 700` use the top left of the view. `cancel` ends capture and `blur` also clears keyboard focus.

## Confirming an edit

Choose Clear in [Ink](../../examples/gui/ink.ceru). The drawing stays visible while the two confirmation buttons accept input. Press Tab once and Enter to keep drawing, or Tab twice and Enter to clear the strokes. Resizing preserves this choice of actions.

Change the interval to 321 ms and save during a resize in [Orbit](../../examples/gui/orbit.ceru). The browser sends the interval change, waits for the next frame and then sends the Save click. Only adjacent changes to the same slider collapse to the last queued value. Each new frame must still match the control type, ID, label and allowed range for a pending action to reach the program.

## Selecting text

In [Studio](../../examples/gallery/studio.ceru), type 月🌙光 in Caption, press Left and then Shift+Left to select 🌙. Shift+Home and Shift+End extend the selection to either end. Use Ctrl+A/C/X/V (Command on macOS) to select all, copy, cut or paste. The native window keeps its own clipboard until it closes. Exchange with the OS clipboard remains future work. The browser accepts a single line through its standard paste event. If the edited text would exceed 4,096 UTF-8 bytes, the field keeps its text and selection. Enter submits the result.

The [replay test](../../tools/gui/native/tests/replay.rs) selects 🌙 with `key shift-left`, then runs `key cut`, `key home` and `key paste` to produce 🌙月光. Use `key select-all` and `key copy` to copy the result. Use test data for shared captures since the PNG includes the field.

## Remembering a preference

Use a dedicated file per application with `--settings FILE`. The application sends a single request between begin and present. The last visible view stays in place. The reply carries OK (0), MISSING (1), DISABLED (2) or FAILED (3). A failed load returns the caller's fallback. A save must check status before reporting success.

In [Studio](../../examples/gallery/studio.ceru), choose Night and press Save theme. Open the same settings file on the next run to see “Restored Night”. If the file is unreadable, Studio opens in Day mode and reports the problem. If a save fails, check the destination directory and file. You can keep using the preview.

The host accepts a local JSON file with schema `cerune-settings-v1` and a values object. Up to 256 keys may contain 1–64 lower-case ASCII letters, digits, dots or hyphens, starting with a letter. Values are integers from 0 through 999999999. Use a trusted directory and a single writer. A sibling temporary file replaces a valid store after writing. An unrelated file is rejected. Store presentation preferences only. The trace omits names and values.

[Orbit](../../examples/gui/README.en.md) exercises both displays. [Project studies](../../experiments/gui/README.en.md) use local code and artifacts. GPU rendering and a display driver inside LiseOS remain future work.

## Sending a row at a time

[Waves](../../examples/gallery/waves.ceru) splits the surface into 16 rows. Each row contains 20 quads. Each quad takes two triangles, two opacity changes and three lines.

```text
20 × 7 commands → submit(borrow row) → format numbers and line feeds → one print
16 rows and a cross section → present() → flush → display → next event
```

[std:draw::batch](../../src/standard/draw_batch.ceru) checks up to 256 discs, segments, facets and opacity changes in order. An empty submission succeeds. Invalid count, opcode, coordinates (±1 million), radius, width, color or opacity returns false before sending the row. A write failure stops with io-v1 at the print site and reports requested and accepted bytes. Accepted bytes remain visible. Formatting requires dynamic array and string storage.

[Waves measurements](waves-measurements.en.md) compare first-frame time and peak resident memory on four executors. A future direct connection should first reproduce command order and failure locations in replay. The [offline example](../../examples/gallery/print.ceru) supplies RGB bands of up to 32 rows to a [PNG writer](../../tools/gui/native/src/bin/cerune-print.rs) that checks their lengths.

## Color and editing

- `mix` interpolates RGB channels over 0–100%. `cubic` samples a cubic Bézier curve at i/n for n in 1–4096. `diffuse` blends shadow and light colors using a normal and light direction scaled to length 1000.
- `choice` marks the selected button. Windows fields support Left, Right, Home, End, Delete and Backspace at Unicode scalar positions. PageUp and PageDown scroll the view. Browser redraws preserve the selection and its direction. If the viewport changes during composition, the browser reports the latest size once before resuming timers. The [test](../../tools/gui/motion.test.mjs) selects the middle of “月🌙光” backwards and checks the sequence with observation on and off.
- On Windows each window retains its own pending input and image. Composition pauses timers and suppresses Enter activation while committed text arrives through `WM_CHAR`. Losing focus discards an incomplete UTF-16 pair. A [two-window test](../../tools/gui/native/src/win.rs) verifies that closing one hidden window preserves the other window’s input. Candidate display and live IME composition still need hardware checks.
- [Studio](../../examples/gallery/studio.ceru) previews and saves a theme. With observation off each snapshot entry retains the three fields frame, kind and target.

## Moving a PNG on a transparent surface

[cerune-sprite](../../tools/gui/native/src/bin/cerune-sprite.rs) uses images selected at launch.

```text
Host  ─── tick plus LF ───→ Program
      ←── 1 24 0 plus LF ── Second image, 24 pixels right of the anchor
```

```sh
cargo build --release --locked --manifest-path tools/gui/native/Cargo.toml --bin cerune-sprite
cerune-sprite --replay events.txt last.png first.png second.png -- cerune project run demo --manifest Cerune.toml --allow-read . --route vm
```

Add the built command to PATH and prepare images and a project with a registered `demo`. Choose a trusted program after `--`. The first input is `start`, followed by one input per line of the file. For instance, write `tick`, `hold` and `release` on successive lines to advance a beat, press and release. End each reply with LF and `flush();`, then exit on EOF. Replay logs the input, image index and offsets to stdout and saves the final sprite as a new PNG.

| Item | Details |
| --- | --- |
| Images | One to sixteen static RGBA8 PNGs, up to 4096 pixels per side and 4194304 pixels each. Average integer blocks to fit the longer side within 384 pixels and set alpha below 8 to zero. |
| Reply | Zero-based image number and two offsets in ±2048, separated by spaces, up to 64 bytes including LF. The host waits three seconds. |
| Replay | Up to 65536 bytes and 4096 lines. Other inputs include `cancel`, `tap` and `signal 0` through `signal 255`. |
| Windows | Replace `--replay events.txt last.png` with `--window` to show a [transparent window](../../tools/gui/native/src/bin/sprite/windows.rs) above other windows. A tick arrives roughly every 33 ms. Left drag pauses ticks. Releasing in place sends `tap`. Right click closes. Placement stays in the primary work area. |
| External input | Use `--window --signals` to accept one `signal N` per line from a dedicated pipe. The application assigns meanings to the numbers. |
