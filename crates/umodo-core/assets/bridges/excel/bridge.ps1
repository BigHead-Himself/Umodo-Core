# The bridge to Excel. It talks in lines of JSON over its input and output, and asks the Excel that is open through COM.
$ErrorActionPreference = 'Stop'
$utf = New-Object System.Text.UTF8Encoding $false
$in = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $utf)
$out = New-Object System.IO.StreamWriter([Console]::OpenStandardOutput(), $utf)
$out.AutoFlush = $true
function Say($o) { $out.WriteLine((ConvertTo-Json $o -Compress -Depth 9)) }

$script:xl = $null
# Whoever holds Excel keeps it from ending when its window is closed, so it is let go after every look.
function Drop-Excel {
    if ($null -ne $script:xl) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($script:xl); $script:xl = $null }
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
}
# Excel takes no calls while a cell is edited or a window waits.
function Is-Busy($e) {
    $x = $e.Exception
    while ($x) {
        if (@(-2147418111, -2147417846, -2146777998) -contains $x.HResult) { return $true }
        $x = $x.InnerException
    }
    return $false
}
function Get-Excel {
    if ($null -ne $script:xl) { return $script:xl }
    $script:xl = [Runtime.InteropServices.Marshal]::GetActiveObject('Excel.Application')
    return $script:xl
}

# The comma keeps PowerShell from taking a range apart into its cells.
function Get-Cells($x, $w) { if ($w.range) { , $x.ActiveSheet.Range([string]$w.range) } else { , $x.Selection } }

function Invoke-Doo($what, $w) {
    if ($what -eq 'ping') { return @{} }
    $x = Get-Excel
    if ($null -eq $x.ActiveWorkbook) { throw 'No workbook is open' }
    $b = $x.ActiveWorkbook
    switch ($what) {
        'sheets' {
            $front = $b.ActiveSheet.Name
            $l = @(foreach ($s in $b.Sheets) { @{ name = $s.Name; hidden = ($s.Visible -ne -1); kind = $(if ($s.Type -eq -4167) { 'sheet' } else { 'chart' }); active = ($s.Name -eq $front) } })
            return @{ sheets = $l }
        }
        'go-to-sheet' {
            $s = $b.Sheets.Item([string]$w.sheet)
            if ($s.Visible -ne -1) { $s.Visible = -1 }
            [void]$s.Activate()
            return @{}
        }
        'add-sheet' {
            $s = $b.Sheets.Add([Type]::Missing, $b.ActiveSheet)
            if ($w.name) { $s.Name = [string]$w.name }
            return @{ sheet = $s.Name }
        }
        'read' {
            $v = (Get-Cells $x $w).Value2
            if ($v -is [Array]) {
                $rows = @(for ($r = 1; $r -le [Math]::Min($v.GetLength(0), 2000); $r++) { , @(for ($c = 1; $c -le $v.GetLength(1); $c++) { $v[$r, $c] }) })
                return @{ value = $rows }
            }
            return @{ value = $v }
        }
        'write' { (Get-Cells $x $w).Value2 = $w.value; return @{} }
        'macro' {
            $r = if ($null -ne $w.with -and "$($w.with)" -ne '') { $x.Run([string]$w.name, $w.with) } else { $x.Run([string]$w.name) }
            return @{ value = $r }
        }
        'save' { [void]$b.Save(); return @{} }
    }
    throw "The bridge to Excel doesn't know `"$what`""
}

$script:last = ''
$script:hello = $false
function Look {
    $c = @(); $v = @{}
    try {
        $x = Get-Excel
        if (-not $script:hello) { Say @{ hello = @{ version = [string]$x.Version } }; $script:hello = $true }
        $b = $x.ActiveWorkbook
        if ($null -ne $b) {
            $c += 'excel:workbook'
            $v = @{ workbook = $b.Name; path = $b.FullName; sheet = $b.ActiveSheet.Name }
            if (-not $x.Ready) { $c += 'excel:in-cell' }
            if ($b.ActiveSheet.Type -ne -4167) { $c += 'excel:chart-sheet' }
            else {
                $a = $x.ActiveCell
                if ($null -ne $a) { $v.cell = $a.Address($false, $false); if ($null -ne $a.ListObject) { $c += 'excel:in-table' } }
            }
        }
    } catch { if (Is-Busy $_) { $c = @('excel:workbook', 'excel:in-cell') } }
    $s = ConvertTo-Json @{ c = $c; v = $v } -Compress
    if ($s -ne $script:last) { $script:last = $s; Say @{ contexts = $c; variables = $v } }
}

$front = $true
$read = $in.ReadLineAsync()
while ($true) {
    # Often while Excel is in front, seldom otherwise.
    while (-not $read.Wait($(if ($front) { 600 } else { 3000 }))) { Look; Drop-Excel }
    $line = $read.Result
    if ($null -eq $line) { break }
    $read = $in.ReadLineAsync()
    try { $m = ConvertFrom-Json $line } catch { continue }
    if ($null -ne $m.front) { $front = [bool]$m.front; Look; Drop-Excel; continue }
    try { Say @{ id = $m.id; gives = (Invoke-Doo $m.run $m.with) } }
    catch { Say @{ id = $m.id; problem = $(if (Is-Busy $_) { 'Excel is busy: a cell is being edited, or a window waits for an answer' } else { $_.Exception.Message }) } }
    Look
    Drop-Excel
}
Drop-Excel
