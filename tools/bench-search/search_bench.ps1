# Small search-latency bench on this PC (read-only). Prints JSON lines.
$ErrorActionPreference = 'Continue'
$rg = (Get-Command rg.exe).Source
function T($label, [scriptblock]$sb) {
  $sw = [Diagnostics.Stopwatch]::StartNew(); $n = & $sb; $sw.Stop()
  [pscustomobject]@{test=$label; ms=[math]::Round($sw.Elapsed.TotalMilliseconds); results=$n} | ConvertTo-Json -Compress
}
# Windows Search (indexed) via OLE DB
$conn = New-Object -ComObject ADODB.Connection
$conn.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';")
function WS($sql) { $rs = New-Object -ComObject ADODB.Recordset; $rs.Open($sql, $conn); $c=0; while(-not $rs.EOF){$c++; $rs.MoveNext()}; $rs.Close(); $c }
T 'winsearch: filename LIKE %planning% (whole index)' { WS "SELECT System.ItemPathDisplay FROM SYSTEMINDEX WHERE System.FileName LIKE '%planning%'" }
T 'winsearch: filename LIKE %planning% (whole index, 2nd run)' { WS "SELECT System.ItemPathDisplay FROM SYSTEMINDEX WHERE System.FileName LIKE '%planning%'" }
T 'winsearch: CONTAINS(planning) full-text' { WS "SELECT System.ItemPathDisplay FROM SYSTEMINDEX WHERE CONTAINS('planning')" }
T 'winsearch: scope C:/WORKSPACE (is it indexed?)' { WS "SELECT System.ItemPathDisplay FROM SYSTEMINDEX WHERE SCOPE='file:C:/WORKSPACE'" }
T 'winsearch: scope C:/Users/Anon items' { WS "SELECT System.ItemPathDisplay FROM SYSTEMINDEX WHERE SCOPE='file:C:/Users/Anon'" }
# Unindexed walks of C:\WORKSPACE
T 'walk: Get-ChildItem -Recurse C:\WORKSPACE count all' { (Get-ChildItem -LiteralPath 'C:\WORKSPACE' -Recurse -Force -ErrorAction SilentlyContinue | Measure-Object).Count }
T 'walk: Get-ChildItem -Recurse -Filter *planning*' { (Get-ChildItem -LiteralPath 'C:\WORKSPACE' -Recurse -Force -Filter '*planning*' -ErrorAction SilentlyContinue | Measure-Object).Count }
T 'walk: rg --files --no-ignore --hidden C:\WORKSPACE (count)' { (& $rg --files --no-ignore --hidden 'C:\WORKSPACE' 2>$null | Measure-Object).Count }
T 'walk: rg --files --no-ignore --hidden, 2nd run' { (& $rg --files --no-ignore --hidden 'C:\WORKSPACE' 2>$null | Measure-Object).Count }
T 'walk: rg --files (respects .gitignore)' { (& $rg --files 'C:\WORKSPACE' 2>$null | Measure-Object).Count }
# Content scans
$vault = 'C:\WORKSPACE\N-ALL\UMOD'
T 'content: rg -l -i everything in N-ALL\UMOD notes' { (& $rg -l -i 'everything' $vault 2>$null | Measure-Object).Count }
T 'content: rg -l -i "search" all C:\WORKSPACE text files' { (& $rg -l -i 'search' 'C:\WORKSPACE' 2>$null | Measure-Object).Count }
T 'content: rg -l regex date \d{4}-\d{2}-\d{2} C:\WORKSPACE' { (& $rg -l '\d{4}-\d{2}-\d{2}' 'C:\WORKSPACE' 2>$null | Measure-Object).Count }
T 'content: Select-String -List search in vault *.md' { (Get-ChildItem -LiteralPath $vault -Recurse -Filter *.md | Select-String -Pattern 'everything' -List | Measure-Object).Count }
$conn.Close()
