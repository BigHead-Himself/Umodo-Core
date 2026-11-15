# Tries the Gate 2 daemon without touching the keyboard: starts it, posts it the
# messages its keyboard hook would post (hotkey fired, menu keys), and takes
# pictures of its menu from the screen. Nothing is typed into other windows.
# The menu opens at the mouse pointer, wherever it is, for a few seconds.
# Usage: pwsh tools\daemon-try.ps1 -Out target\shots\real\daemon
param([string]$Out = "target\shots\real\daemon")

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    public delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostThreadMessage(uint thread, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    public static IntPtr Menu(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, p) => {
            uint q; GetWindowThreadProcessId(h, out q);
            var s = new StringBuilder(64); GetClassName(h, s, 64);
            if (q == pid && s.ToString() == "UmodoMenu") { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@
[void][Win]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$log = Join-Path $Out "stdout.txt"
$exe = Join-Path $PSScriptRoot "..\target\debug\umodo-daemon.exe"
$p = Start-Process -FilePath $exe -PassThru -RedirectStandardOutput $log -RedirectStandardError (Join-Path $Out "stderr.txt") -WindowStyle Hidden
$thread = $null
for ($i = 0; $i -lt 50 -and -not $thread; $i++) {
    Start-Sleep -Milliseconds 100
    $line = Get-Content $log -ErrorAction SilentlyContinue | Where-Object { $_ -match "^thread (\d+)" } | Select-Object -First 1
    if ($line -match "^thread (\d+)") { $thread = [uint32]$Matches[1] }
}
if (-not $thread) { "the daemon did not start"; if (-not $p.HasExited) { $p.Kill() }; exit 1 }
$before = [Win]::GetForegroundWindow()
$n = 0
function Post([uint32]$msg, [int]$w) { [void][Win]::PostThreadMessage($thread, $msg, [IntPtr]$w, [IntPtr]0) }
function Shot([string]$what) {
    Start-Sleep -Milliseconds 700
    $script:n++
    $h = [Win]::Menu([uint32]$p.Id)
    if ($h -eq [IntPtr]::Zero -or -not [Win]::IsWindowVisible($h)) { "$($script:n) ${what}: no menu on screen"; return }
    $r = New-Object Win+RECT; [void][Win]::GetWindowRect($h, [ref]$r)
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $g.Dispose()
    $file = Join-Path $Out "menu-$($script:n).png"
    $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    "$($script:n) ${what}: menu at $($r.L),$($r.T) size $($r.R - $r.L) x $($r.B - $r.T), focus unchanged $([Win]::GetForegroundWindow() -eq $before) -> $file"
}
$HOTKEY = 0x8001; $KEY = 0x8002
Post $HOTKEY 0;    Shot "hotkey"
Post $KEY 0x28;    Shot "Down"
Post $KEY 0x44;    Shot "D: about this window"
Post $KEY 0x41;    Start-Sleep -Milliseconds 500; Shot "A: title in capitals (a doo)"
Post $KEY 0x1B;    Shot "Esc"
Post $HOTKEY 0;    Start-Sleep -Milliseconds 300
Post $KEY 0x51
if ($p.WaitForExit(3000)) { "Q: the daemon ended with code $($p.ExitCode)" } else { $p.Kill(); "Q: the daemon did not end; it was stopped" }
"--- what the daemon printed:"
Get-Content $log
