#!/bin/sh
pwsh -NoProfile -NonInteractive -Command - <<'EOF'
$t = Get-CimInstance Win32_Process -Filter "Name='Obsidian.exe'" | Where-Object { $_.CommandLine -like '*obs-ud*' }
$t | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 1500
$all = Get-CimInstance Win32_Process -Filter "Name='Obsidian.exe'"
"killed test procs: " + @($t).Count + "; remaining test: " + @($all | Where-Object { $_.CommandLine -like '*obs-ud*' }).Count + "; user's Obsidian procs untouched: " + @($all | Where-Object { $_.CommandLine -notlike '*obs-ud*' }).Count
EOF
