# Keeping the control under drag

[日本語](gui-interaction.ja.md) · [GUI commands](gui.en.md) · [Roadmap](language-roadmap.en.md)

Drag the lens in [Prism](../../examples/gui/cube.ceru) over Reset and let go. The lens changes. To reset, start a new press on Reset.

## What you can try

| Version | Interaction | Example |
| --- | --- | --- |
| v0.9.0 | Buttons, checkboxes, drawing strokes, arrow keys and timers | Start and end a stroke in Ink |
| v0.9.1 | Live slider updates, motion outside a control, cancellation, keyboard selection and capture across redraws | Lens in Prism and Caption in Studio |
| v0.9.2 in development | Native hover, mouse selection and replay assertions. Browser defers a resize during text selection | Resize while selecting text in Studio, then replace it |
| Next v0.9.2 experiments | Timeline selection, moving items between controls and reporting cancellation to the app | Choose a clip interval and move a clip |

## Keep the pressed ID and measure the current position

```text
Idle ── enter ──▶ Hover ── press ──▶ Pressed ── move ──▶ Dragging
  ▲                 │                   │                    │
  └──── leave ──────┘                   ├── release ─────────┴─▶ Released
                                        └── lose target or focus ─▶ Cancelled
```

Touch can start directly at Pressed. Pressed and Dragging retain the initial control ID. Released and Cancelled let replay inspect the last ID. A new press begins the next operation.

1. [Native input](../../tools/gui/native/src/input.rs) compares the press with the rectangles on screen. For sliders and sketch SVGs, the [browser](../../tools/gui/render.mjs) captures on the main element, which survives redraws.
2. Continue outside the window while the OS delivers coordinates. Use the new control position after wheel or page scrolling. Clamp sliders to the endpoints and sketch positions to the closest point inside the canvas. Release inside a button to activate it.
3. Check ID, kind and label across frames. Check the slider maximum and the canvas coordinate dimensions and input mode as well. Give a new ID to a control with a different purpose. Reusing all of these attributes makes two items appear identical to the host.
4. A held control delays the timer. The new frame's after request determines the next deadline. Use Save to commit accepted changes. Rendering speed affects how many intermediate previews appear.

## Where the events come from

| Display | Motion | Examples that end capture |
| --- | --- | --- |
| Windows | SetCapture and DPI-adjusted positions | WM_CAPTURECHANGED, WM_KILLFOCUS |
| Linux X11 | Motion from button press to release | Normal FocusOut |
| Linux Wayland | Coordinates from the compositor | Device removal, keyboard Leave |
| macOS | AppKit mouseDragged | windowDidResignKey |
| Browser | First primary pointer, same slider for mouse and touch | pointercancel, lostpointercapture, blur |

Native uses OS mouse input. Browser touch tests use an emulated device in Chrome. Multiple fingers, pressure and dragging between windows still need physical testing.

## Replay in Studio

The [replay test](../../tools/gui/native/tests/replay.rs) compares images, events and settings on the same host across HIR, MIR, SSA, VM and Native where available. It also compares HIR images with observation off and on. This excerpt presses at the left of Caption and releases outside the field.

```text
move 4
phase hover 4
down 4 1 12
phase pressed 4
move-to 820 400
phase dragging 4
resize 720 660
phase dragging 4
up-at 820 400
phase released 4
type 曇
enter
expect 曇
```

`phase` reads the host state and stops replay on mismatch. The app receives the resize and the text submitted with Enter. Native maps painted glyph advances to UTF-8 offsets and supports backward selection. The browser sends the resize after selection ends. Scripts and images can contain typed text. Use test data for shared recordings.

## Next experiments

- **Recording input**. Native keeps the last adjacent motion and reserves room for release and focus loss in a 256-entry queue. The browser combines adjacent slider changes or sketch moves on one control. Save keeps its position. A full queue can drop ordinary input. Record accepted order, merged counts and overflow counts without text, then replay the accepted sequence.
- **Timeline and drop**. Use the initial and current times to select an interval. Track a dragged item ID and a candidate destination ID together. Commit once on release over a valid destination. Discard the preview on Escape, destination removal or display switch. Start with IDs within one app.
- **Cancellation**. A gui-v1 sketch receives PRESS, DRAG and RELEASE. Host cancellation can leave an app waiting for RELEASE, so start a fresh stroke at the next PRESS. For edits that need a commit, negotiate support for a cancellation event and reason before sending one.
- **Text and keys**. Test auto-scrolling at the ends of long fields, selection of combining sequences and keyboard-only range selection and movement.
