# Puts another version of Umodo, or of its main apps, beside those that a main folder has. Nothing that is there changes, and
# Umodo may go on running: the button for versions says that there is a newer one, and starts it.
#
#   pwsh -File tools/beside.ps1 -To <main folder> -Version 0.1.1-test.1 [-Core] [-Apps tracker,drawdoo] [-From <folder with the checkouts of the main apps>] [-NoBuild]
#
# -Core: Umodo itself, from this checkout. Umodo.exe at the top of the main folder is replaced too, as it only starts a version.
# A version that is finished has a number like 0.1.1. One that is tried before that has a word behind it: 0.1.1-test.1 is newer
# than 0.1.0 and older than 0.1.1. The same number can't be there twice.
param([Parameter(Mandatory)][string]$To, [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-[a-z]+(\.\d+)?)?$')][string]$Version,
    [switch]$Core, [string[]]$Apps = @(), [string]$From = (Join-Path $PSScriptRoot '..\apps'), [switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$To = (Resolve-Path $To).Path
if (-not (Test-Path (Join-Path $To 'umodo.json'))) { throw "$To isn't a main folder" }
if (-not $Core -and -not $Apps) { throw 'What? -Core, -Apps <names>, or both' }
function Out-Of($folder) { Join-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $folder 'target' }) 'release' }
function Build-In($folder, [string[]]$what) {
    if ($NoBuild) { return }
    Push-Location $folder
    try { cargo build --release --locked @what; if ($LASTEXITCODE) { throw "cargo build failed in $folder ($LASTEXITCODE)" } } finally { Pop-Location }
}

$code = Join-Path $To "core\$Version\code"
if ($Core -and (Test-Path $code)) { throw "Version $Version of Umodo is there already" }
foreach ($app in $Apps) { if (Test-Path (Join-Path $To "packages\apps\main\$app\$Version")) { throw "Version $Version of $app is there already" } }

$env:UMODO_VERSION = $Version
try { if ($Core) { Build-In $root @('-p', 'umodo') } } finally { $env:UMODO_VERSION = $null }
if ($Core) {
    $program = Join-Path (Out-Of $root) 'umodo.exe'
    New-Item -ItemType Directory -Force $code | Out-Null
    Copy-Item $program $code
    Copy-Item $program (Join-Path $To 'Umodo.exe')
    $code
}
if ($Apps) {
    Build-In $root @('-p', 'umodo-pack')
    $pack = Join-Path (Out-Of $root) 'umodo-pack.exe'
    foreach ($app in $Apps) {
        $folder = Join-Path $From $app
        if (Test-Path (Join-Path $folder 'pack.ps1')) { & (Join-Path $folder 'pack.ps1') -To $To -Pack $pack -Version $Version -NoBuild:$NoBuild; continue }
        Build-In $folder @()
        & $pack (Join-Path (Out-Of $folder) "$app.exe") --to $To --version $Version
        if ($LASTEXITCODE) { throw "umodo-pack failed for $app ($LASTEXITCODE)" }
    }
}
