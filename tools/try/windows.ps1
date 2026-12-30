# Umodo on Windows, with keys that no keyboard has (F13 to F24), so it can be tried while somebody works on the computer: its
# windows are beside the screens, and nothing else is taken from other programs.
#   powershell -File tools/try/windows.ps1 <umodo.exe> <umodo-demo.exe> <folder to make>
# With -Entries it also puts itself among the programs that start at login and into the Start menu for a moment, and looks
# whether both are gone afterwards.
param([Parameter(Mandatory)][string]$Umodo, [Parameter(Mandatory)][string]$Demo, [Parameter(Mandatory)][string]$To, [switch]$Entries)
Add-Type 'using System; using System.Runtime.InteropServices; public static class Keys { [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e); }'
$PSNativeCommandArgumentPassing = 'Legacy' # PowerShell 7 hands words on in another way than 5
$script:good = 0; $script:bad = 0
function Check($what, [scriptblock]$is) {
    foreach ($n in 1..40) { if (& $is) { $script:good++; "ok    $what"; return }; Start-Sleep -Milliseconds 50 }
    $script:bad++; "WRONG $what"
}
function U { (& $Umodo --home $To @args 2>&1 | Out-String).Trim() }
function World { U ask world | ConvertFrom-Json }
function Key([int]$n, [int]$up) { [Keys]::keybd_event(0x7C + $n - 13, 0, $up * 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 25 }
function Tap([int]$n) { Key $n 0; Key $n 1 }
function Set-It($name, $value) { [void](U ask set (@{ app = 'umodo'; name = $name; value = $value } | ConvertTo-Json -Compress).Replace('"', '\"')) }
function Menus { @((World).menus) -join ',' }

if (-not (Test-Path (Join-Path $To 'umodo.json'))) { & $Demo $To | Out-Null }
$keys = @'
{"umodo": "keys/1", "title": "Try", "keys": [
  {"hotkey": "F13", "id": "one", "title": "One key", "does": {"menu": "Umodo"}},
  {"hotkey": "F14+F15", "id": "two", "title": "Two keys", "does": {"menu": "Windows"}},
  {"hotkey": "F17", "type": "twice", "id": "twice", "title": "Once or twice", "does": {"menu": "Text"}, "does-twice": {"menu": "Go"}}
]}
'@
[IO.File]::WriteAllText((Join-Path $To 'your-stuff\assets\hotkeys\Try.ukeys'), $keys)
$p = Start-Process $Umodo -ArgumentList '--home', "`"$To`"", '--shy', '--hidden', '--for', '90' -PassThru
Check 'it answers' { (World).hotkeys -eq $true }
Set-It 'hotkeys-on' $true
Start-Sleep -Milliseconds 700
Tap 13; Check 'a key opens a menu' { (Menus) -eq 'Umodo' }
Tap 13; Check 'and closes it' { (Menus) -eq '' }
Key 14 0; Tap 15; Key 14 1; Check 'a key while another one is held' { (Menus) -eq 'Windows' }
Key 14 0; Tap 15; Key 14 1; Check 'and again' { (Menus) -eq '' }
Tap 15; Start-Sleep -Milliseconds 200; Check 'without the other one, nothing happens' { (Menus) -eq '' }
Tap 17; Check 'a key pressed once' { (Menus) -eq 'Text' }
Tap 17; Check 'and once more' { (Menus) -eq '' }
Start-Sleep -Milliseconds 400
Tap 17; Tap 17; Check 'pressed twice, it does something else' { (Menus) -eq 'Go' }
Tap 17; Tap 17; Check 'and again' { (Menus) -eq '' }
Set-It 'hotkeys-on' $false
Tap 13; Start-Sleep -Milliseconds 200; Check 'turned off, keys do nothing' { (Menus) -eq '' }
[void](U quit); Check 'it ends' { $p.HasExited }

if ($Entries) {
    $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    $menu = [Environment]::GetFolderPath('Programs')
    $at = { @((Get-Item $run).GetValueNames() | Where-Object { [string](Get-Item $run).GetValue($_) -like "*$To*" }).Count }
    $in = { $s = New-Object -ComObject WScript.Shell; @(Get-ChildItem $menu -Filter 'Umodo*.lnk' | Where-Object { $l = $s.CreateShortcut($_.FullName); "$($l.TargetPath) $($l.Arguments)" -like "*$To*" }).Count }
    $p = Start-Process $Umodo -ArgumentList '--home', "`"$To`"", '--hidden', '--for', '60' -PassThru
    Check 'it answers again' { (World).hotkeys -eq $true }
    Check 'nothing of it is in the system' { (& $at) -eq 0 -and (& $in) -eq 0 }
    Set-It 'start-with-system' $true; Set-It 'in-programs' $true
    Check 'it starts at login' { (& $at) -eq 1 }
    Check 'it is in the Start menu' { (& $in) -eq 1 }
    Set-It 'start-with-system' $false; Set-It 'in-programs' $false
    Check 'and no longer starts at login' { (& $at) -eq 0 }
    Check 'nor is it in the Start menu' { (& $in) -eq 0 }
    [void](U quit); Check 'it ends' { $p.HasExited }
}
"$script:good right, $script:bad wrong"
