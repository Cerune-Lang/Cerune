# Run at the repository root. Exercise the extracted host and compiler together.
param([Parameter(Mandatory)][string]$Compiler, [Parameter(Mandatory)][string]$OutputDir)
$ErrorActionPreference = 'Stop'
$manifest = 'tools/gui/native/Cargo.toml'
$target = 'x86_64-pc-windows-msvc'
cargo build --locked --features gpu --release --manifest-path $manifest --target $target
if ($LASTEXITCODE) { throw 'GUI build failed' }
$root = Join-Path 'target' ('gui-package-' + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $root 'stage'
$licenses = Join-Path $stage 'licenses'
New-Item -ItemType Directory -Path $licenses | Out-Null
New-Item -ItemType Directory -Path $OutputDir | Out-Null
Copy-Item -LiteralPath "tools/gui/native/target/$target/release/cerune-gui.exe","tools/gui/native/target/$target/release/cerune-print.exe",'LICENSE-MIT','LICENSE-APACHE' -Destination $stage
# Copy only the gallery in this commit. A developer's local previews may be private.
git -c core.autocrlf=false archive --format=zip -o "$root/gallery.zip" HEAD examples/gallery
if ($LASTEXITCODE) { throw 'Cannot read the gallery from HEAD' }
Expand-Archive -LiteralPath "$root/gallery.zip" -DestinationPath "$root/sources"
Copy-Item -LiteralPath "$root/sources/examples/gallery" -Destination $stage -Recurse
$metadata = cargo metadata --locked --features gpu --manifest-path $manifest --filter-platform $target --format-version 1
if ($LASTEXITCODE) { throw 'GUI dependencies unavailable' }
$notices = 'tools/gui/native/licenses'
$index = Get-Content -LiteralPath "$notices/index.json" -Raw | ConvertFrom-Json
foreach ($package in ($metadata | ConvertFrom-Json).packages) {
    if (!$package.source) { continue }
    $files = @(Get-ChildItem -File -LiteralPath (Split-Path $package.manifest_path) |
        Where-Object { $_.Name -match '^(LICENSE|COPYING|NOTICE)' })
    $key = "$($package.name)-$($package.version)"
    if (!$files.Count -and $index.$key) {
        $files = @(Get-Item -LiteralPath (Join-Path $notices $index.$key))
    }
    if (!$files.Count) { throw "No notice for $($package.name)" }
    foreach ($notice in $files) {
        $name = "$($package.name)-$($package.version)-$($notice.Name)"
        # ZIP timestamps begin in 1980. Some crate notices are dated 1973.
        $copy = Join-Path $licenses $name
        [IO.File]::WriteAllBytes($copy, [IO.File]::ReadAllBytes($notice.FullName))
    }
}
$name = "cerune-gui-$target.zip"
$zip = Join-Path $OutputDir $name
Compress-Archive -Path "$stage/*" -DestinationPath $zip
$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$zip.sha256" -Value "$hash  $name" -Encoding ascii
$expected = (Get-Content -LiteralPath "$zip.sha256" -Raw).Trim()
$actualHash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
if ($expected -cne "$actualHash  $name") { throw 'GUI archive checksum mismatch' }
$extracted = Join-Path $root 'extracted'
Expand-Archive -LiteralPath $zip -DestinationPath $extracted
foreach ($notice in (Get-ChildItem -LiteralPath $licenses -File)) {
    $copy = Join-Path "$extracted/licenses" $notice.Name
    if ((Get-FileHash -LiteralPath $notice.FullName).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
        throw "Packaged license differs for $($notice.Name)"
    }
}
# Source spans count bytes. Check unfiltered files so CRLF changes cannot pass silently.
$examples = @(git ls-files -- 'examples/gallery/*.ceru')
if ($LASTEXITCODE -or !$examples.Count) { throw 'No gallery sources' }
foreach ($example in $examples) {
    $blob = git rev-parse "HEAD:$example"
    if ($LASTEXITCODE) { throw "Missing source at HEAD for $example" }
    $copy = Join-Path "$extracted/gallery" (Split-Path -Leaf $example)
    $actual = git hash-object --no-filters -- $copy
    if ($LASTEXITCODE -or $blob -ne $actual) { throw "Packaged source differs from Git for $example" }
}
$hostExe = Join-Path $extracted 'cerune-gui.exe'
$source = Join-Path $extracted 'gallery/studio.ceru'
foreach ($mode in 'quiet','trace') {
    $options = @('--size','680x620','--replay',"$extracted/gallery/studio.txt",'--settings',"$root/$mode.json",'--out',"$root/$mode")
    if ($mode -eq 'trace') { $options += '--observe' }
    & $hostExe @options --program $Compiler '--' run $source
    if ($LASTEXITCODE) { throw "Studio replay failed in $mode" }
}
$prefs = Get-Content -LiteralPath "$root/quiet.json" -Raw | ConvertFrom-Json
if ($prefs.values.'studio.night' -ne 1 -or
    (Get-FileHash "$root/quiet.json").Hash -ne (Get-FileHash "$root/trace.json").Hash) {
    throw 'Studio did not save the same night setting'
}
foreach ($file in 'studio.png','night.png') {
    $a = Get-FileHash -LiteralPath "$root/quiet/$file"
    $b = Get-FileHash -LiteralPath "$root/trace/$file"
    if ($a.Hash -ne $b.Hash) { throw "Observation changed $file" }
}
& $Compiler build native "$extracted/gallery/print.ceru" --target $target --linker (Get-Command clang.exe).Source -o "$root/renderer"
if ($LASTEXITCODE) { throw 'Offline renderer build failed' }
& "$extracted/cerune-print.exe" "$root/renderer/program.exe" 96 54 2 0 "$root/planet.png"
if ($LASTEXITCODE) { throw 'Offscreen rendering failed' }
foreach ($item in 'waves','bloom','solstice','tides','skip','koi','halo','cut') {
    $paint = @()
    if ($item -in 'koi','halo') { $paint = @('--smooth') }
    & $Compiler build native "$extracted/gallery/$item.ceru" --target $target --linker (Get-Command clang.exe).Source -o "$root/$item"
    if ($LASTEXITCODE) { throw "Gallery build failed for $item" }
    & $hostExe @paint --replay "$extracted/gallery/$item.txt" --size 680x620 --out "$root/$item/frames" --program "$root/$item/program.exe" '--'
    if ($LASTEXITCODE) { throw "Gallery replay failed for $item" }
}
Write-Output "$name $hash"

# Render the large stills independently at their final resolutions.
& $Compiler emit-c "$extracted/gallery/print.ceru" -o "$root/image.c"
if ($LASTEXITCODE) { throw 'C emission failed' }
clang.exe -O3 "$root/image.c" -o "$root/image.exe"
if ($LASTEXITCODE) { throw 'C compilation failed' }
& "$extracted/cerune-print.exe" "$root/image.exe" 96 54 2 0 "$root/preview.png"
if ($LASTEXITCODE -or (Get-FileHash "$root/planet.png").Hash -ne (Get-FileHash "$root/preview.png").Hash) {
    throw 'C and Native disagree on the reference image'
}
& "$extracted/cerune-print.exe" "$root/renderer/program.exe" 96 54 2 2 "$root/rings.png"
if ($LASTEXITCODE) { throw 'Native ring rendering failed' }
& "$extracted/cerune-print.exe" "$root/image.exe" 96 54 2 3 "$root/reversed.png"
if ($LASTEXITCODE -or (Get-FileHash "$root/rings.png").Hash -ne (Get-FileHash "$root/reversed.png").Hash) {
    throw 'C and Native disagree at the ring crossings'
}
foreach ($scene in 0,1) {
    $w,$h,$image = if ($scene -eq 0) { 7680,4320,'cerune-planet-8k.png' } else { 3840,2160,'cerune-julia-4k.png' }
    $path = Join-Path $OutputDir $image
    & "$extracted/cerune-print.exe" "$root/image.exe" $w $h 2 $scene $path
    if ($LASTEXITCODE) { throw "Render failed for $image" }
    $digest = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$path.sha256" -Value "$digest  $image" -Encoding ascii
}
