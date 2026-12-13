# Drawing the same frame on CPU and GPU

[日本語](gpu-rendering.ja.md) · [Drawing and input](gui.en.md) · [Waves source](../../examples/gallery/waves.ceru)

Replay the moving surface, change its cross section and camera, and save three PNGs. Compare all pixels on each repaint. The default renderer and earlier kits use the CPU.

## Run the comparison

The [v0.10.0 kit](../distribution/compiler/README.en.md) includes the native GUI with GPU support. The following steps use a source build. Build from the repository root and choose a fresh output directory.

```sh
cargo build --release --locked
cargo build --release --locked --manifest-path tools/gui/native/Cargo.toml --features gpu --bin cerune-gui
```

On Windows with Direct3D 12, run this command.

```powershell
tools/gui/native/target/release/cerune-gui.exe --renderer compare --gpu-api dx12 --observe --size 680x620 --smooth --replay examples/gallery/waves.txt --out target/waves-dx12 --program target/release/cerune.exe -- run-vm examples/gallery/waves.ceru
```

On Linux, follow the [GUI setup](../../examples/gui/README.en.md) and supply Vulkan and a font. On macOS use `metal` and a local TrueType font.

```sh
tools/gui/native/target/release/cerune-gui --renderer compare --gpu-api vulkan --observe --size 680x620 --smooth --font /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf --replay examples/gallery/waves.txt --out target/waves-vk --program target/release/cerune -- run-vm examples/gallery/waves.ceru
```

| Selection | Source of displayed pixels |
| --- | --- |
| `--renderer cpu` (default) | CPU, with no GPU setup required |
| `--renderer gpu` | Pixels read back from the requested API |
| `--renderer compare` | GPU pixels after comparison against the CPU reference |

GPU modes require `--gpu-api`. The default `--gpu-device hardware` selects the first integrated or discrete adapter. Request a software implementation with `--gpu-device software`. An unavailable adapter fails before launching the application. A rendering failure reports the frame and preserves previous output. The same options work with a window, replay and `--film WIDTHxHEIGHT`.

## Follow commands to pixels

```text
gui-v1 → read one frame → compute layout and glyph coverage once
                                         ↓
                        command index, clip, shape, color, opacity
                            ├─ CPU → reference pixels ──────────────┐
                            └─ ordered lists per 16×16 tile         │
                               → upload → shader → readback → compare RGB
```

[Draw operations](../../tools/gui/native/src/raster.rs) carry the zero-based command index in the input frame. Multiple shapes from a widget or string retain the originating index. The frame and command index are the provenance available in gui-v1. Comparison runs the program, processes each event and performs each settings write once.

[Tile lists](../../tools/gui/native/src/renderer/gpu/scene.rs) keep intersecting operations in submission order. The [shader](../../tools/gui/native/src/renderer/gpu/raster.wgsl) evaluates rectangles, rounded corners, circles, lines, triangles and glyph coverage per pixel, blending each channel with integer arithmetic. With `--smooth`, circles and lines use four samples at ±¼ pixel along each axis. Projected 3D geometry uses the same primitives. The [wgpu adapter](../../tools/gui/native/src/renderer/gpu/device.rs) selects a device, manages buffers, uploads data, runs the shader and reads pixels. A future direct API adapter can use the same tile lists and comparison.

With `--observe`, standard error includes the following records.

| Prefix | Fields |
| --- | --- |
| `renderer-v1` | Adapter, device type, API, driver, shader SHA-256 and tolerance |
| `raster-v1` | Frame, repaint index, dimensions, SHA-256 over operations, masks and origins, transfer sizes, timing and comparison |

Tolerance defaults to 0. With `--tolerance 1`, each RGB channel can differ by one. The report includes exact equality, changed pixels, maximum channel difference and pixels over tolerance. For the first pixel over tolerance (or first difference if all pass), it gives coordinates, both colors and candidate command indices. A difference above tolerance stops the run even when tracing is off.

## Waves measurements

A GeForce RTX 3070 on Windows replayed the Native build at 680×620 with `--smooth`. Total time is the median of five launches after one warm-up, including PNG output and exit, with comparison off. The last four columns are medians across 65 repaints in comparison mode, excluding the first repaint of each run. All times are in milliseconds.

| Renderer | Launch to exit | CPU reference | Upload | Dispatch | Readback |
| --- | ---: | ---: | ---: | ---: | ---: |
| CPU | 276 | — | — | — | — |
| Vulkan | 594 | 1.83 | 0.62 | 1.28 | 1.44 |
| Direct3D 12 | 730 | 1.89 | 1.70 | 2.54 | 2.72 |

All 14 repaints matched exactly on both APIs. Host timings include waiting for completion. CPU time sums the reference work per primitive. At this size, upload and readback alone took longer than CPU drawing. The Linux package check uses [software Vulkan](../../scripts/check-gui-gpu.cjs). Hardware Metal timings are still open.

To keep integer arithmetic in range, the GPU path accepts endpoints and centers from −8191 to 8191, radii up to 8191, strokes up to 8192 and rectangle sides up to 16384 pixels. Each frame allows 262144 shapes, 8388608 tile entries and 32 MiB of glyph masks. The device storage binding limit also applies to the image. A diagnostic identifies the limit so the caller can adjust the scene or choose a different renderer.
