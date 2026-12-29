# Lays out Umodo with all of its main apps and a made-up main folder, to try it without touching anything of one's own. The
# made-up world has a clock that stands still (2026-11-18, 14:30 UTC), so it looks the same on any day.
#
#   pwsh -File tools/alpha.ps1 -To <folder> [-Apps <folder with the checkouts of the main apps>] [-NoBuild] [-Shortcut] [-Empty]
#
# The folder is a whole main folder: Umodo.exe at its top starts the version in core/<version>, the made-up person's things are
# in your-stuff, the main apps in packages. It can be moved, copied and deleted as one thing, and Umodo writes nothing outside
# of it, because its settings say so. -Shortcut makes an entry in the Start menu. Laying it out again makes all of it anew.
# -Empty: the same without the made-up world, as somebody gets it who starts with Umodo. It takes its hotkeys and starts with
# the system, unless its settings are changed.
param([Parameter(Mandatory)][string]$To, [string]$Apps = (Join-Path $PSScriptRoot '..\apps'), [string]$Drawdoo, [string]$Mindoo,
    [string]$Version = '0.1.0', [switch]$NoBuild, [switch]$Shortcut, [switch]$Empty)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Drawdoo) { $Drawdoo = Join-Path $Apps 'drawdoo' }
if (-not $Mindoo) { $Mindoo = Join-Path $Apps 'mindoo' }
function Out-Of($folder) { Join-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $folder 'target' }) 'release' }
function Build-In($folder, [string[]]$what) {
    if ($NoBuild) { return }
    Push-Location $folder
    try { cargo build --release --locked @what; if ($LASTEXITCODE) { throw "cargo build failed in $folder ($LASTEXITCODE)" } } finally { Pop-Location }
}

Build-In $root @('-p', 'umodo', '-p', 'umodo-pack', '-p', 'umodo-demo')
$built = Out-Of $root
if (Test-Path $To) {
    if (Get-ChildItem $To | Select-Object -First 1) { if ($Empty -or -not (Test-Path (Join-Path $To 'local\demo.txt'))) { throw "$To isn't a made-up one" } }
    $inside = (Resolve-Path $To).Path.TrimEnd('\') + '\'
    if (Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith($inside, 'OrdinalIgnoreCase') }) { throw 'It is running. Quit it first (the icon beside the clock, or: Umodo.exe quit).' }
    Remove-Item $To -Recurse -Force
}
if ($Empty) {
    New-Item -ItemType Directory -Force $To | Out-Null
    [IO.File]::WriteAllText((Join-Path (Resolve-Path $To).Path 'umodo.json'), "{`"umodo`":`"main/1`",`"core`":`"$Version`",`"keep`":3}")
} else {
    & (Join-Path $built 'umodo-demo.exe') $To | Out-Null
    if ($LASTEXITCODE) { throw "umodo-demo failed ($LASTEXITCODE)" }
}
$To = (Resolve-Path $To).Path
$program = Join-Path $To 'Umodo.exe'
$code = Join-Path $To "core\$((Get-Content (Join-Path $To 'umodo.json') -Raw | ConvertFrom-Json).core)\code"
New-Item -ItemType Directory -Force $code | Out-Null
Copy-Item (Join-Path $built 'umodo.exe') $program
Copy-Item (Join-Path $built 'umodo.exe') $code

$pack = Join-Path $built 'umodo-pack.exe'
foreach ($app in 'tracker', 'calendar', 'training', 'mofoods') {
    $folder = Join-Path $Apps $app
    Build-In $folder @()
    & $pack (Join-Path (Out-Of $folder) "$app.exe") --to $To --version $Version
    if ($LASTEXITCODE) { throw "umodo-pack failed for $app ($LASTEXITCODE)" }
}
foreach ($folder in $Drawdoo, $Mindoo) { & (Join-Path $folder 'pack.ps1') -To $To -Pack $pack -Version $Version -NoBuild:$NoBuild }

if ($Shortcut) {
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut((Join-Path $shell.SpecialFolders('Programs') 'Umodo Alpha.lnk'))
    ($link.TargetPath, $link.WorkingDirectory, $link.Description) = ($program, $To, 'Umodo with a made-up main folder')
    $link.Save()
}
"Umodo is in $To"
