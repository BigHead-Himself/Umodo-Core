# The bridge to Photoshop. It talks in lines of JSON over its input and output, and asks the Photoshop that is open
# through COM. It never starts Photoshop itself.
$ErrorActionPreference = 'Stop'
$utf = New-Object System.Text.UTF8Encoding $false
$in = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $utf)
$out = New-Object System.IO.StreamWriter([Console]::OpenStandardOutput(), $utf)
$out.AutoFlush = $true
function Say($o) { $out.WriteLine((ConvertTo-Json $o -Compress -Depth 9)) }

$script:ps = $null
function Get-Photoshop {
    if ($null -eq $script:ps) {
        if (-not (Get-Process -Name Photoshop -ErrorAction SilentlyContinue)) { throw "Photoshop isn't open" }
        try { $script:ps = [Runtime.InteropServices.Marshal]::GetActiveObject('Photoshop.Application') } catch { $script:ps = New-Object -ComObject Photoshop.Application }
    }
    return $script:ps
}
# 3: no windows that ask something.
function Invoke-Js($code) { (Get-Photoshop).DoJavaScript($code, $null, 3) }
function Quote($s) { ConvertTo-Json ([string]$s) -Compress }

# Whoever holds Photoshop keeps it from ending when its window is closed.
function Drop-Photoshop {
    if ($null -ne $script:ps) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($script:ps); $script:ps = $null }
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
}

$tools = @'
var umodoText = function (s) { return '"' + String(s).replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\n/g, '\\n').replace(/\r/g, '\\n') + '"'; };
'@
$look = $tools + @'
(function () {
    if (!app.documents.length) return '{"c":[],"v":{}}';
    var d = app.activeDocument, l = d.activeLayer, c = ['"photoshop:document"'];
    if (l && l.typename === 'ArtLayer' && l.kind === LayerKind.TEXT) c.push('"photoshop:text-layer"');
    try { d.selection.bounds; c.push('"photoshop:selection"'); } catch (e) {}
    return '{"c":[' + c.join(',') + '],"v":{"document":' + umodoText(d.name) + ',"layer":' + umodoText(l ? l.name : '') + '}}';
})();
'@
$layers = $tools + @'
(function () {
    var out = [];
    var walk = function (set, deep) {
        for (var i = 0; i < set.layers.length; i++) {
            var l = set.layers[i];
            out.push('{"name":' + umodoText(l.name) + ',"visible":' + l.visible + ',"group":' + (l.typename === 'LayerSet') + ',"deep":' + deep + '}');
            if (l.typename === 'LayerSet') walk(l, deep + 1);
        }
    };
    walk(app.activeDocument, 0);
    return '[' + out.join(',') + ']';
})();
'@

function Invoke-Doo($what, $w) {
    switch ($what) {
        'ping' { return @{} }
        'run-script' { return @{ value = [string](Invoke-Js $w.code) } }
        'action' { [void](Invoke-Js "app.doAction($(Quote $w.name), $(Quote $w.set))"); return @{} }
        'new-layer' {
            $n = if ($w.name) { "; l.name = $(Quote $w.name)" } else { '' }
            [void](Invoke-Js "var l = app.activeDocument.artLayers.add()$n")
            return @{}
        }
        # One by one: a list that comes out of ConvertFrom-Json as a whole is written as an object with a Count.
        'layers' { return @{ layers = @(ConvertFrom-Json (Invoke-Js $layers) | ForEach-Object { $_ }) } }
        'save-copy' {
            [void](Invoke-Js "app.activeDocument.saveAs(new File($(Quote $w.to)), new PNGSaveOptions(), true, Extension.LOWERCASE)")
            return @{}
        }
    }
    throw "The bridge to Photoshop doesn't know `"$what`""
}

$script:last = ''
$script:hello = $false
function Look {
    try {
        if (-not $script:hello) { Say @{ hello = @{ version = [string](Get-Photoshop).Version } }; $script:hello = $true }
        $r = ConvertFrom-Json (Invoke-Js $look)
        $c = @($r.c); $v = $r.v
    } catch { $c = @('photoshop:document', 'photoshop:busy'); $v = @{} }
    $s = ConvertTo-Json @{ c = $c; v = $v } -Compress
    if ($s -ne $script:last) { $script:last = $s; Say @{ contexts = $c; variables = $v } }
}

$front = $false
$read = $in.ReadLineAsync()
while ($true) {
    # It is only asked while it is in front, so that it isn't kept from its work.
    while (-not $read.Wait(1500)) { if ($front) { Look; Drop-Photoshop } }
    $line = $read.Result
    if ($null -eq $line) { break }
    $read = $in.ReadLineAsync()
    try { $m = ConvertFrom-Json $line } catch { continue }
    if ($null -ne $m.front) { $front = [bool]$m.front; if ($front) { Look; Drop-Photoshop }; continue }
    try { Say @{ id = $m.id; gives = (Invoke-Doo $m.run $m.with) } }
    catch { Say @{ id = $m.id; problem = $_.Exception.Message } }
    Drop-Photoshop
}
Drop-Photoshop
