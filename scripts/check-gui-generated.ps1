# Compare four private-buffer replays on Windows x64. Run at the repository root.
param(
    [Parameter(Mandatory)][string]$Qbe,
    [Parameter(Mandatory)][string]$WatHost,
    [string]$Clang = 'clang.exe',
    [string]$Compiler = 'target/debug/cerune.exe',
    [string]$Gui = 'tools/gui/native/target/release/cerune-gui.exe'
)
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$output = Join-Path 'target' ('gui-comparison-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $output | Out-Null
Write-Output "Results in $output"

function Invoke-CheckedProgram([string]$File, [string[]]$Arguments) {
    & $File @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$File exited with $LASTEXITCODE" }
}

foreach ($source in 'cube','ink','orbit','studio') {
    $size = @{cube='520x540'; ink='520x590'; orbit='420x550'; studio='680x620'}[$source]
    $folder = if ($source -eq "studio") { "gallery" } else { "gui" }
    $path = "examples/$folder/$source.ceru"
    $prefix = "$output/$source"
    Invoke-CheckedProgram $Compiler @('emit-c',$path,'-o',"$prefix.c")
    Invoke-CheckedProgram $Compiler @('emit-llvm',$path,'--target',$target,'-o',"$prefix.ll")
    Invoke-CheckedProgram $Compiler @('emit-asm',$path,'--target',$target,'-o',"$prefix.asm.s")
    Invoke-CheckedProgram $Compiler @('emit-qbe',$path,'--target',$target,'-o',"$prefix.ssa")
    Invoke-CheckedProgram $Qbe @('-t','amd64_win','-o',"$prefix.qbe.s","$prefix.ssa")
    Invoke-CheckedProgram $Compiler @('emit-wat',$path,'-o',"$prefix.wat")
    $reference = @{}
    foreach ($route in 'hir','c','ll','asm.s','qbe.s','wat') {
        $dir = "$prefix-$route"
        if ($route -eq 'hir') {
            $command = @($Compiler,'--','run',$path)
        } elseif ($route -eq 'wat') {
            $command = @($WatHost,'--',"$prefix.wat",'--')
        } else {
            Invoke-CheckedProgram $Clang @("--target=$target","$prefix.$route",'-o',"$dir.exe")
            $command = @("$dir.exe",'--')
        }
        $options = @('--replay',"examples/$folder/$source.txt",'--size',$size,'--out',$dir,'--settings',"$dir/prefs.json",'--program')
        Invoke-CheckedProgram $Gui ($options + $command)
        $files = @(Get-ChildItem -LiteralPath $dir -Filter '*.png' -File)
        if (!$files.Count -or ($route -ne 'hir' -and $files.Count -ne $reference.Count)) {
            throw "Unexpected captures for $source $route"
        }
        foreach ($file in $files) {
            $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file.FullName).Hash
            if ($route -eq 'hir') { $reference[$file.Name] = $hash }
            if ($reference[$file.Name] -ne $hash) { throw "Mismatch in $route $($file.Name)" }
            Write-Output "$route $($file.Name) $hash"
        }
    }
}
