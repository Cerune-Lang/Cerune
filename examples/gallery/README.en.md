# Cerune gallery

[日本語](README.md) · [Start with a button](../gui/README.en.md) · [Measurements](../../docs/distribution/v0.9.0-readiness.en.md)

[![Planet with lighting and a shadow on the rings](images/planet.png)](print.ceru)

[Full 8K PNG](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-planet-8k.png) · [4K Julia set](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-julia-4k.png)

## Try the controls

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
| [Bloom](bloom.ceru) | Move Twist to unfurl eight petals made of recursive branches |
| [Tides](tides.ceru) | Select Play and drag vertically to steer 5,184 particles on cubic Bézier curves |
| [Solstice](solstice.ceru) | Tilt the rings, select the planet and turn the light with Left and Right |
| [Waves](waves.ceru) | Use the arrows for phase and camera tilt. Slide Section to sample a row. [Animation](images/waves-motion.png) |
| [Skip](skip.ceru) | Select Play and keep the light bouncing with clicks or arrow keys. [Animation](images/skip-motion.png) |
| [Studio](studio.ceru) | Caption a chart of measured replay times. Switch and save day and night themes |

<img src="images/bloom.png" width="47%" alt="Recursive flower"> <img src="images/tides.png" width="47%" alt="Streamlines">

<img src="images/solstice.png" width="47%" alt="Moving light"> <img src="images/waves.png" width="47%" alt="Wave and section">

<img src="images/skip.png" width="47%" alt="Paddle game"> <img src="images/night.png" width="47%" alt="Chart at night">

## Make a print

[print.ceru](print.ceru) uses width, height, samples per axis and a scene number (0 for the planet, 1 for Julia). These commands average four RGB samples at quarter-pixel offsets around each center. Choose up to 7680×4320, width at most three times height, and 1–4 samples per axis.

```powershell
cerune build native gallery/print.ceru --target x86_64-pc-windows-msvc --linker $clang -o pixels
.\cerune-print.exe .\pixels\program.exe 1920 1080 2 0 planet.png
.\cerune-print.exe .\pixels\program.exe 3840 2160 2 1 julia.png
```

![Julia set evaluated with fixed-point arithmetic](images/julia.png)

Use a trusted executable and a new output name. The writer launches it with a fresh temporary directory for each band of up to 32 rows. Arguments are width, height, first row, row count, sample grid and scene. Write `tile.rgb` from the top left with one byte per RGB channel. The writer publishes the PNG after checking the length of every band.

## Browser and replay

Run this at the repository root with Node.js and Chrome. The matching txt files are Windows interaction scripts. See [replay and PNG instructions](../gui/README.en.md).

```sh
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/host.mjs --observe -- run examples/gallery/bloom.ceru
```
