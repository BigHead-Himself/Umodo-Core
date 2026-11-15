# Opens the real Umodo window, lists every top-level window of the process,
# sends mouse and key messages straight to the window (the real mouse does not move),
# and saves pictures of it.
# Usage: realwin.ps1 -Out <folder> [-Steps "<x,y,kind;...>"] [-KeepLayout] [-NoFocus] [-Wait <ms>]
param(
    [string]$Out,
    [string]$Steps = "",
    [switch]$KeepLayout,
    [switch]$NoFocus,
    [int]$Wait = 2500
)

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    public delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    public static IntPtr L(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }
    public static List<IntPtr> Of(uint pid) {
        var list = new List<IntPtr>();
        EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (q == pid) list.Add(h); return true; }, IntPtr.Zero);
        return list;
    }
    public static string Text(IntPtr h) { var s = new StringBuilder(256); GetWindowText(h, s, 256); return s.ToString(); }
    public static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
}
"@
function Save-Shot([IntPtr]$h, [string]$path) {
    $r = New-Object Win+RECT
    [void][Win]::GetWindowRect($h, [ref]$r)
    $bmp = New-Object System.Drawing.Bitmap ([Math]::Max(1, $r.R - $r.L)), ([Math]::Max(1, $r.B - $r.T))
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    [void][Win]::PrintWindow($h, $dc, 2)
    $g.ReleaseHdc($dc)
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}
function List-Windows([uint32]$procId) {
    foreach ($w in [Win]::Of($procId)) {
        $r = New-Object Win+RECT; [void][Win]::GetWindowRect($w, [ref]$r)
        $c = New-Object Win+RECT; [void][Win]::GetClientRect($w, [ref]$c)
        $ex = [Win]::GetWindowLong($w, -20)
        "  hwnd $w class '$([Win]::Class($w))' title '$([Win]::Text($w))' rect $($r.L),$($r.T)-$($r.R),$($r.B) client $($c.R)x$($c.B) visible $([Win]::IsWindowVisible($w)) iconic $([Win]::IsIconic($w)) exstyle 0x$('{0:X}' -f $ex)"
    }
}
function Main-Window([uint32]$procId) {
    $best = [IntPtr]::Zero; $area = 0
    foreach ($w in [Win]::Of($procId)) {
        if (-not [Win]::IsWindowVisible($w)) { continue }
        $c = New-Object Win+RECT; [void][Win]::GetClientRect($w, [ref]$c)
        if ($c.R * $c.B -gt $area) { $area = $c.R * $c.B; $best = $w }
    }
    return $best
}
[void][Win]::SetProcessDPIAware()

$exe = "C:\WORKSPACE\UMOD\target\debug\umodo.exe"
$argsList = @()
if ($NoFocus) { $argsList += "--no-focus" }
if (-not $KeepLayout) { $argsList += "--fresh" }
New-Item -ItemType Directory -Force $Out | Out-Null
$env:RUST_BACKTRACE = "1"
$before = [Win]::GetForegroundWindow()
$sp = @{ FilePath = $exe; PassThru = $true; RedirectStandardError = (Join-Path $Out "stderr.txt"); RedirectStandardOutput = (Join-Path $Out "stdout.txt") }
if ($argsList.Count -gt 0) { $sp.ArgumentList = $argsList }
$p = Start-Process @sp
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 60 -and $h -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 250
    $h = Main-Window ([uint32]$p.Id)
}
Start-Sleep -Milliseconds $Wait
"windows of process $($p.Id) after start:"
List-Windows ([uint32]$p.Id)
$h = Main-Window ([uint32]$p.Id)
if ($h -eq [IntPtr]::Zero) { "no visible window"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
$c = New-Object Win+RECT
[void][Win]::GetClientRect($h, [ref]$c)
$dpi = [Win]::GetDpiForWindow($h)
"chosen $h client $($c.R)x$($c.B) dpi $dpi took-focus $([Win]::GetForegroundWindow() -eq $h) foreground-unchanged $([Win]::GetForegroundWindow() -eq $before)"
Save-Shot $h (Join-Path $Out "real-0.png")

# Steps: "x,y,kind" in points of the window's content.
# kind: move, drag (move with the left button held), down, up, rdown, rup, shot, list, wait (x = ms),
# key (x = virtual key code, y = 1 with Alt), main (pick the largest window again).
$scale = $dpi / 96.0
$n = 0
foreach ($step in ($Steps -split ";" | Where-Object { $_ })) {
    $parts = $step.Trim() -split ","
    $kind = $parts[2]
    $x = [int]([double]$parts[0] * $scale); $y = [int]([double]$parts[1] * $scale)
    switch ($kind) {
        "move"  { [void][Win]::PostMessage($h, 0x0200, [IntPtr]0, [Win]::L($x, $y)) }
        "drag"  { [void][Win]::PostMessage($h, 0x0200, [IntPtr]1, [Win]::L($x, $y)) }
        "down"  { [void][Win]::PostMessage($h, 0x0201, [IntPtr]1, [Win]::L($x, $y)) }
        "up"    { [void][Win]::PostMessage($h, 0x0202, [IntPtr]0, [Win]::L($x, $y)) }
        "rdown" { [void][Win]::PostMessage($h, 0x0204, [IntPtr]2, [Win]::L($x, $y)) }
        "rup"   { [void][Win]::PostMessage($h, 0x0205, [IntPtr]0, [Win]::L($x, $y)) }
        "wait"  { Start-Sleep -Milliseconds ([int]$parts[0]) }
        "list"  { "windows now:"; List-Windows ([uint32]$p.Id) }
        "main"  { $h = Main-Window ([uint32]$p.Id); "main window now $h" }
        "key"   {
            $vk = [int]$parts[0]; $alt = $parts[1] -eq "1"
            if ($alt) {
                # WM_SYSKEYDOWN / WM_SYSKEYUP with the Alt bit (29) set
                [void][Win]::PostMessage($h, 0x0104, [IntPtr]0x12, [IntPtr]0x20380001)
                [void][Win]::PostMessage($h, 0x0104, [IntPtr]$vk, [IntPtr]0x20000001)
                Start-Sleep -Milliseconds 60
                [void][Win]::PostMessage($h, 0x0105, [IntPtr]$vk, [IntPtr]([int64]0xE0000001 -band 0xFFFFFFFF))
                [void][Win]::PostMessage($h, 0x0101, [IntPtr]0x12, [IntPtr]([int64]0xC0380001 -band 0xFFFFFFFF))
            } else {
                [void][Win]::PostMessage($h, 0x0100, [IntPtr]$vk, [IntPtr]0x00000001)
                Start-Sleep -Milliseconds 60
                [void][Win]::PostMessage($h, 0x0101, [IntPtr]$vk, [IntPtr]([int64]0xC0000001 -band 0xFFFFFFFF))
            }
        }
        "shot"  { $n++; Start-Sleep -Milliseconds 400; Save-Shot $h (Join-Path $Out "real-$n.png"); "shot $n" }
        "place2" {
            # x,y,place2,w,h: moves and sizes the window titled "Umodo 2" (outer rectangle, pixels), without activating it
            foreach ($w in [Win]::Of([uint32]$p.Id)) {
                if ([Win]::Text($w) -eq "Umodo 2") { [void][Win]::SetWindowPos($w, [IntPtr]::Zero, [int]$parts[0], [int]$parts[1], [int]$parts[3], [int]$parts[4], 0x14); "placed $w" }
            }
        }
        "shots" {
            $n++; Start-Sleep -Milliseconds 400; $k = 0
            foreach ($w in [Win]::Of([uint32]$p.Id)) {
                if ([Win]::Class($w) -eq "Window Class" -and [Win]::IsWindowVisible($w)) { $k++; Save-Shot $w (Join-Path $Out "real-$n-w$k.png"); "shot $n window $k = $w '$([Win]::Text($w))'" }
            }
        }
    }
    Start-Sleep -Milliseconds 120
}
"windows before closing:"
List-Windows ([uint32]$p.Id)
[void][Win]::PostMessage($h, 0x0010, [IntPtr]0, [IntPtr]0)
if (-not $p.WaitForExit(5000)) { $p.Kill(); "had to be ended" } else { "closed with code $($p.ExitCode)" }
"stderr:"; Get-Content (Join-Path $Out "stderr.txt") -ErrorAction SilentlyContinue | Select-Object -First 30
