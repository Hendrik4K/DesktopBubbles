# Stellt die Dateien für ein Release zusammen: Setup, portable ZIP, Quellcode, je mit SHA-256,
# dazu Setup und ZIP mit festem Namen für die Download-Knöpfe der README. Lädt nichts hoch.
param(
    [string]$Portable = (Join-Path $PSScriptRoot '..\artifacts\DesktopBubbles-win-x64.zip'),
    [string]$Build = (Join-Path $PSScriptRoot '..\artifacts\installer\build.json'),
    [string]$Output
)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (git -C $root status --porcelain) { throw 'Es gibt nicht gesicherte Änderungen. Der Quellcode muss zum Commit passen.' }
$info = Get-Content -LiteralPath $Build -Raw | ConvertFrom-Json
$version = $info.Version
if (!$Output) { $Output = Join-Path $root "artifacts\release-v$version" }
if (Test-Path -LiteralPath $Output) { throw "Den Release-Ordner gibt es schon: $Output" }
# Setup und ZIP müssen dieselbe EXE enthalten
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Portable).Path)
try {
    $stream = $zip.GetEntry('DesktopBubbles.exe').Open()
    try { $packed = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash } finally { $stream.Dispose() }
    if ($zip.Entries.FullName -match '^data[\\/]') { throw 'Die ZIP enthält einen Datenordner.' }
} finally { $zip.Dispose() }
if ($packed -ne (Get-FileHash -LiteralPath (Join-Path $info.Payload 'DesktopBubbles.exe')).Hash) { throw 'Setup und ZIP enthalten verschiedene Programmdateien.' }
New-Item -ItemType Directory -Path $Output | Out-Null
$files = @("DesktopBubbles-Setup-$version.exe", "DesktopBubbles-win-x64-v$version.zip", "DesktopBubbles-Source-v$version.zip")
Copy-Item -LiteralPath $info.Setup -Destination (Join-Path $Output $files[0])
Copy-Item -LiteralPath $Portable -Destination (Join-Path $Output $files[1])
git -C $root archive --format=zip "--prefix=DesktopBubbles-$version/" -o (Join-Path $Output $files[2]) HEAD
if ($LASTEXITCODE -ne 0) { throw 'Der Quellcode ließ sich nicht packen.' }
foreach ($file in $files) { (Get-FileHash -LiteralPath (Join-Path $Output $file) -Algorithm SHA256).Hash | Set-Content -LiteralPath (Join-Path $Output "$file.sha256") }
Copy-Item -LiteralPath (Join-Path $Output $files[0]) -Destination (Join-Path $Output 'DesktopBubbles-Setup.exe')
Copy-Item -LiteralPath (Join-Path $Output $files[1]) -Destination (Join-Path $Output 'DesktopBubbles-win-x64.zip')
Get-ChildItem -LiteralPath $Output | Select-Object Name, Length
