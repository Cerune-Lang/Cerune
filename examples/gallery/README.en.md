# Cerune gallery

[日本語](README.md) · [Start with a button](../gui/README.en.md) · [Measurements](../../docs/distribution/v0.9.0-readiness.en.md)

[![Planet with lighting and a shadow on the rings](images/planet.png)](print.ceru)

[Full 8K PNG](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-planet-8k.png) · [4K Julia set](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-julia-4k.png)

## Try the controls

Koi and Armillary are new in the v0.9.1 candidate. On Windows, Linux or macOS, [set up matching compiler and GUI archives](../gui/README.en.md) to try the candidate.

On Windows x64 put the [v0.9.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.9.0) compiler on PATH. Unzip the matching `cerune-gui-x86_64-pc-windows-msvc.zip` and start in the extracted directory. For dense scenes build a Native executable with Clang and the Windows SDK.

```powershell
$env:CERUNE = (Get-Command cerune.exe).Source
.\cerune-gui.exe --size 680x620 --settings studio.json -- run gallery/studio.ceru
$clang = (Get-Command clang.exe).Source
cerune build native gallery/waves.ceru --target x86_64-pc-windows-msvc --linker $clang -o waves
.\cerune-gui.exe --size 680x620 --program .\waves\program.exe --
```

| Source | What to try |
| --- | --- |
| [Koi](koi.ceru) (development version) | Tap to move the ripples. Play animates the pond. Left and Right step through the cycle. [Animation](images/koi-motion.png) |
| [Bloom](bloom.ceru) | Move Twist to unfurl eight petals made of recursive branches |
| [Tides](tides.ceru) | Select Play and drag vertically to steer 5,184 particles on cubic Bézier curves |
| [Solstice](solstice.ceru) | Tilt the rings, select the planet and turn the light with Left and Right |
| [Waves](waves.ceru) | Use the arrows for phase and camera tilt. Slide Section to sample a row. [Animation](images/waves-motion.png) |
| [Skip](skip.ceru) | Select Play and keep the light bouncing with clicks or arrow keys. [Animation](images/skip-motion.png) |
| [Studio](studio.ceru) | Caption a chart of measured replay times. Switch and save day and night themes |

<img src="images/bloom.png" width="47%" alt="Recursive flower"> <img src="images/tides.png" width="47%" alt="Streamlines">

<img src="images/solstice.png" width="47%" alt="Moving light"> <img src="images/waves.png" width="47%" alt="Wave and section">

<img src="images/skip.png" width="47%" alt="Paddle game"> <img src="images/night.png" width="47%" alt="Chart at night">

### Koi · animate a pond (development version)

[![Three koi and water lilies. Open the still to play the animation twice](images/koi.png)](images/koi-motion.png)

Digits select the colors on each fish. Shifting just the tail columns makes them swim. Each ripple joins 36 rotated and scaled points. Compare the [drawing steps](../../docs/design/gui.en.md#drawing) with the [recorded actions](koi.txt).

Build from the repository root on Windows x64 with Chrome and Node.js 22 or later. The script prints the output directory.

```powershell
cargo build --locked --profile dist --bin cerune
cargo build --locked --manifest-path tools/gui/native/Cargo.toml --release
$env:CERUNE = (Resolve-Path target/dist/cerune.exe).Path
$env:CERUNE_GUI_LINKER = (Get-Command clang.exe).Source
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/gallery.mjs --only=koi --animate --measure --measure-browser
```

- Native replay covered startup, the first frame, Play, 36 updates without timer waits and shutdown. After one warmup per mode, five alternating runs gave medians of 1,018 ms by default and 1,027 ms with `--smooth` for circles and lines. Both took about 1.0–1.1 seconds.
- With the same program and an 80 ms timer, 36 intervals between DOM replacements in headless Chrome ranged from 120.0 to 141.2 ms with a median of 124.4 ms. Computing, transferring and preparing the next frame add to the wait. The animation shows every other frame of the 72-frame cycle for 160 ms each.

## Make a print

[print.ceru](print.ceru) uses width, height, samples per axis and a scene number (0 for the planet, 1 for Julia). These commands average four RGB samples at quarter-pixel offsets around each center. Choose up to 7680×4320, width at most three times height, and 1–4 samples per axis.

```powershell
cerune build native gallery/print.ceru --target x86_64-pc-windows-msvc --linker $clang -o pixels
.\cerune-print.exe .\pixels\program.exe 1920 1080 2 0 planet.png
.\cerune-print.exe .\pixels\program.exe 3840 2160 2 1 julia.png
```

![Julia set evaluated with fixed-point arithmetic](images/julia.png)

Use a trusted executable and a new output name. The writer launches it with a fresh temporary directory for each band of up to 32 rows. Arguments are width, height, first row, row count, sample grid and scene. Write `tile.rgb` from the top left with one byte per RGB channel. The writer publishes the PNG after checking the length of every band.

### Armillary · intersecting rings (development version)

[![Three engraved rings cross in front of and behind one another around a pearl against a star field](images/armillary.png)](print.ceru)

The teal ring crosses in front of the blue one at the top and behind it on the opposite side. Each sample recovers the radius in the ring’s plane and the height toward the viewer. Shade the highest surface, breaking ties by the lower ring index. Scenes 2 and 3 visit the rings in opposite orders.

Use the development [print.ceru](print.ceru) from the repository root with `cerune-print.exe` on PATH.

```powershell
cerune build native examples/gallery/print.ceru --target x86_64-pc-windows-msvc --linker (Get-Command clang.exe).Source -o target/rings
cerune-print.exe .\target\rings\program.exe 1920 1080 2 3 target/reverse.png
cerune emit-c examples/gallery/print.ceru -o target/rings.c
clang.exe -O3 target/rings.c -o target/rings.exe
cerune-print.exe .\target\rings.exe 1920 1080 2 2 target/forward.png
Get-FileHash target/reverse.png,target/forward.png
```

Both Full HD PNGs had the same SHA-256. The [regression test](../../tools/gui/native/tests/print.rs) checks colors at two crossings and compares bands of 7 and 9 rows with a single 16-row image on HIR, MIR, SSA and the VM.

Windows x64, Cerune v0.9.0 and Clang 22.1.8. One run per row, recomputing a 2×2 grid per pixel. Times include startup for each 32-row band and PNG output. Peak working sets cover the writer and the largest band process individually. The preview uses 960×540 with a 3×3 grid.

| Pixels | Route | Seconds | PNG writer (bytes) | Renderer (bytes) |
| --- | --- | ---: | ---: | ---: |
| 1920×1080 | C | 3.290 | 5,517,312 | 6,832,128 |
| 1920×1080 | Native | 18.212 | 5,779,456 | 7,311,360 |
| 2560×1440 | C | 5.137 | 5,591,040 | 7,880,704 |
| 3840×2160 | C | 10.095 | 5,705,728 | 9,965,568 |
| 7680×4320 | C | 31.948 | 6,111,232 | 16,232,448 |

## Browser and replay

Run this at the repository root with Node.js and Chrome. The matching txt files are Windows interaction scripts. See [replay and PNG instructions](../gui/README.en.md).

```sh
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/host.mjs --observe -- run examples/gallery/bloom.ceru
```
