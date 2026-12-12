# Drawing a frame and waiting for input

[日本語](gui.ja.md) · [Run the counter](../../examples/gui/README.en.md) · [Module source](../../src/standard/gui.ceru)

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

## Drawing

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

Invalid UTF-8 and oversized lines follow the standard input stop rules. The host accepts one response per frame. Extra activations during processing and stale frame numbers are ignored. Closing the page sends Q and EOF. After five seconds the host requests termination if the child is still running. The browser closes on process exit.

## Observation and scope

Host option `--observe` writes frame number, kind and target ID to stderr. `snapshot()` returns an immutable copy of the latest 256 entries. Both omit search text and frame bodies. Use `emit-sources` to read the bundled source and `emit-ir` to inspect its input and drawing operations. Saved frames contain user-supplied text.


## Animation and input

The browser uses DOM and SVG. The [Qt presenter](../../tools/gui/qt_host.py) creates widgets and paints on the Qt main thread. A reader thread forwards complete frames. Each presenter returns at most one event per frame. A tick becomes eligible after the specified delay following presentation. Input cancels the pending tick. Request another with `after(id, ms)` outside the layout, once per frame (16–60000 ms). Step the simulation on TICK, never on a redraw alone. This gives reproducible step order, with no fixed frame rate guarantee.

| Request | Input | Event |
| --- | --- | --- |
| checkbox / slider (0 to maximum) | V, ID, value | CHANGE, x is 0 or 1 for a checkbox |
| after | F, ID | TICK |
| key_canvas with keyboard focus | K, ID, direction | KEY, x is LEFT, UP, RIGHT or DOWN (1–4) |
| load_setting / save_setting | S, ID, value, status | SETTING, x holds the value, y holds the status |

Canvas `text` uses a baseline in pixels. `rounded` takes a corner radius. `opacity` sets alpha from 0 to 100 for subsequent shapes and resets to 100 on the next canvas. Qt uses scrollbars for large layouts. Use CSS for the browser or a trusted local Qt style sheet (`--qt-style FILE.qss`) for Qt. Select `column("menu")` with `QWidget#menu`. The host expands `@paper`, `@ink` and `@accent` to the three frame colors. Compare events and coordinates across displays, since fonts and native controls vary.

## Remembering a preference

Use a dedicated file per application with `--settings FILE`. The application sends a single request between begin and present. The last visible view stays in place. The reply carries OK (0), MISSING (1), DISABLED (2) or FAILED (3). A failed load returns the caller's fallback. A save must check status before reporting success.

The host accepts a local JSON file with schema `cerune-settings-v1` and a values object. Up to 256 keys may contain 1–64 lower-case ASCII letters, digits, dots or hyphens, starting with a letter. Values are integers from 0 through 999999999. Use a trusted directory and a single writer. A sibling temporary file replaces a valid store after writing. An unrelated file is rejected. Store presentation preferences only. The trace omits names and values.

[Orbit](../../examples/gui/README.en.md) exercises both displays. [Project studies](../../experiments/gui/README.en.md) use local code and artifacts. GPU rendering and a display driver inside LiseOS remain future work.
