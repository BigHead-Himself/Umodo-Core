# Puts a new file into the folder for its kind, and says where it went.
$given = [Console]::In.ReadToEnd() | ConvertFrom-Json
$kinds = @{ pdf = "Papers"; png = "Pictures"; jpg = "Pictures"; zip = "Archives"; wav = "Sounds" }

$file = Get-Item -LiteralPath $given.file -ErrorAction Stop
$kind = $kinds[$file.Extension.TrimStart(".").ToLower()]
if (-not $kind) { $kind = "Other" }

$folder = Join-Path $file.DirectoryName $kind
New-Item -ItemType Directory -Force $folder | Out-Null
$to = Join-Path $folder $file.Name
Move-Item -LiteralPath $file.FullName $to

@{ file = $to; kind = $kind } | ConvertTo-Json -Compress
