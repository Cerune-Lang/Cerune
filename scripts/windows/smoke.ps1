# Run only in a disposable, GitHub-hosted Windows VM, never on a developer's desktop.
param([Parameter(Mandatory)][string]$Kit, [Parameter(Mandatory)][string]$OutputDir)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:SETUP_TEST_RUNNER -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows') { throw 'Requires a disposable Windows runner' }
$root = Join-Path $env:LOCALAPPDATA 'Programs\Cerune'
if ((Test-Path -LiteralPath $root) -or (Test-Path 'HKCU:\Software\Cerune-Lang\Cerune\Setup')) {
    throw 'The test needs a clean user profile'
}

$manifest = Get-Content -LiteralPath "$Kit\cerune-kit.json" -Raw | ConvertFrom-Json
$version = $manifest.version
$setup = Join-Path $OutputDir "Cerune-$version-Setup-x64.exe"
$remove = "$root\unins000.exe"
$profileKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
$original = $profileKey.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
if ($null -ne $original) { $kind = $profileKey.GetValueKind('Path') }
function Test-CerunePath([string]$Expected, [string]$Type) {
    if ($Expected -cne $profileKey.GetValue('Path', $null, 'DoNotExpandEnvironmentNames') -or
        $Type -cne $profileKey.GetValueKind('Path').ToString()) { throw 'Unexpected user PATH or registry type' }
}

function Invoke-CeruneSetup([string]$Exe, [string]$Task = '', [switch]$ExpectFailure) {
    $options = @('/VERYSILENT','/NORESTART','/SUPPRESSMSGBOXES','/SP-')
    if ($Task) { $options += $Task }
    $run = Start-Process -FilePath $Exe -ArgumentList $options -WindowStyle Hidden -Wait -PassThru
    if (($run.ExitCode -ne 0) -ne $ExpectFailure.IsPresent) {
        throw "Unexpected installer exit code $($run.ExitCode)"
    }
}

try {
    # Keep a literal %variable%, empty segment, trailing separator and an unrelated tool.
    $initial = '%USERPROFILE%\Tools;;C:\Tools With Spaces;'
    $profileKey.SetValue('Path', $initial, 'ExpandString')
    New-Item -ItemType Directory -Path $root | Out-Null
    Set-Content -LiteralPath "$root\notes.txt" -Value 'user data'
    Invoke-CeruneSetup $setup -ExpectFailure
    Test-CerunePath $initial ExpandString
    if ((Get-Content -LiteralPath "$root\notes.txt") -cne 'user data') { throw 'Occupied directory changed' }
    Remove-Item -LiteralPath "$root\notes.txt"
    Remove-Item -LiteralPath $root

    Invoke-CeruneSetup $setup
    Test-CerunePath "$root;$root\gui;$initial" ExpandString
    $saved = $env:Path
    try {
        $env:Path = $profileKey.GetValue('Path') + ';' + $saved
        foreach ($exe in 'cerune','cerune-gui','cerune-print') {
            $dir = if ($exe -eq 'cerune') { $root } else { "$root\gui" }
            if ((Get-Command "$exe.exe" -CommandType Application).Source -ne "$dir\$exe.exe") {
                throw "Unable to resolve $exe"
            }
        }
        node scripts/first-project.cjs "$root\cerune.exe" "$env:RUNNER_TEMP\first project" $version
        if ($LASTEXITCODE) { throw 'Installed project failed' }
    } finally { $env:Path = $saved }

    $next = "C:\Other;$root;$root\gui;$initial"
    $profileKey.SetValue('Path', $next, 'ExpandString')
    Set-Content -LiteralPath "$root\preferences.json" -Value '{"zoom": 2}'
    $gallery = "$root\gui\gallery\studio.ceru"
    $savedSource = [IO.File]::ReadAllBytes($gallery)
    [IO.File]::AppendAllText($gallery, '# local change')
    Invoke-CeruneSetup $setup -ExpectFailure
    Invoke-CeruneSetup $remove -ExpectFailure
    if (![IO.File]::ReadAllText($gallery).EndsWith('# local change')) { throw 'Edited gallery changed' }
    Test-CerunePath $next ExpandString
    [IO.File]::WriteAllBytes($gallery, $savedSource)
    Remove-Item -LiteralPath "$root\gui\cerune-print.exe"
    Invoke-CeruneSetup $setup
    Test-CerunePath $next ExpandString
    & "$root\cerune.exe" doctor
    if ($LASTEXITCODE) { throw 'Reinstallation failed' }
    Invoke-CeruneSetup $remove
    Test-CerunePath "C:\Other;$initial" ExpandString
    if ((Get-Content -LiteralPath "$root\preferences.json") -cne '{"zoom": 2}') { throw 'Preference changed' }
    Remove-Item -LiteralPath "$root\preferences.json"
    Remove-Item -LiteralPath $root

    # An existing entry belongs to the user, even when its spelling differs.
    $manual = '"' + $root.ToUpperInvariant() + '\";C:\Example'
    $profileKey.SetValue('Path', $manual, 'String')
    Invoke-CeruneSetup $setup
    Test-CerunePath "$root\gui;$manual" String
    Invoke-CeruneSetup $remove
    Test-CerunePath $manual String
    Invoke-CeruneSetup $setup '/MERGETASKS=!path'
    Test-CerunePath $manual String
    Invoke-CeruneSetup $remove
    Test-CerunePath $manual String
    if (Test-Path -LiteralPath $root) { throw 'Unexpected remnants' }
} finally {
    if ($null -eq $original) { $profileKey.DeleteValue('Path', $false) }
    else { $profileKey.SetValue('Path', $original, $kind) }
    $profileKey.Dispose()
}
