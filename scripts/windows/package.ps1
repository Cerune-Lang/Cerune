# Build from the same closed set of files that passed the kit smoke test.
param(
    [Parameter(Mandatory)][string]$Kit,
    [Parameter(Mandatory)][string]$OutputDir,
    [string]$Compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
)
$ErrorActionPreference = 'Stop'
$Kit = (Get-Item -LiteralPath $Kit).FullName
$OutputDir = (Get-Item -LiteralPath $OutputDir).FullName
$manifest = Get-Content -LiteralPath "$Kit\cerune-kit.json" -Encoding UTF8 -Raw | ConvertFrom-Json
$version = $manifest.version
if ($manifest.target -cne 'x86_64-pc-windows-msvc' -or $version -cnotmatch '^\d+\.\d+\.\d+$') {
    throw 'Expected a Windows x64 release kit'
}
$expected = @('cerune-kit.json') + @($manifest.files.PSObject.Properties.Name)
$actual = @(Get-ChildItem -LiteralPath $Kit -Force -Recurse | ForEach-Object {
    if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected link in kit' }
    if (!$_.PSIsContainer) { $_.FullName.Substring($Kit.Length + 1).Replace('\', '/') }
})
if (Compare-Object -CaseSensitive $expected $actual) { throw 'Unexpected files in kit' }
& "$Kit\cerune.exe" doctor
if ($LASTEXITCODE) { throw 'The kit failed verification' }

if (!(Test-Path -LiteralPath $Compiler -PathType Leaf)) {
    $Compiler = (Get-Command ISCC.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
}
$installer = Join-Path $OutputDir "Cerune-$version-Setup-x64.exe"
# Inno Setup verifies the old kit without executing an installed program.
# Its list is derived from the kit manifest, plus the manifest itself.
$receipt = Join-Path ([IO.Path]::GetTempPath()) ("cerune-" + [guid]::NewGuid() + ".sha256")
try {
    $lines = @((Get-FileHash -LiteralPath "$Kit\cerune-kit.json").Hash + '  cerune-kit.json')
    $lines += $manifest.files.PSObject.Properties | ForEach-Object {
        $_.Value + '  ' + $_.Name.Replace('/', '\')
    }
    [IO.File]::WriteAllLines($receipt, [string[]]$lines, [Text.Encoding]::UTF8)
    $receiptHash = (Get-FileHash -LiteralPath $receipt).Hash
    & $Compiler /Q "/DKitVersion=$version" "/DKit=$Kit" "/DReceipt=$receipt" "/DReceiptHash=$receiptHash" "/O$OutputDir" "$PSScriptRoot\setup.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup compilation failed' }
} finally {
    if (Test-Path -LiteralPath $receipt -PathType Leaf) { Remove-Item -LiteralPath $receipt }
}

foreach ($file in "$Kit\cerune.exe","$Kit\gui\cerune-gui.exe","$Kit\gui\cerune-print.exe",$installer) {
    $icons = llvm-readobj --coff-resources $file | Select-String -SimpleMatch 'Type: GROUP_ICON'
    if ($LASTEXITCODE -or !$icons) { throw "Missing Windows icon in $file" }
}
$hash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$installer.sha256" -Value "$hash  $(Split-Path -Leaf $installer)" -Encoding ascii
