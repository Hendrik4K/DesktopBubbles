# Testet und baut DesktopBubbles und packt die portable ZIP nach artifacts.
#   .\Build.ps1                 Tests, EXE, Ordner und ZIP
#   .\Build.ps1 -NoTests -NoZip nur EXE und Ordner
# Braucht Rust (stable-x86_64-pc-windows-gnullvm) und llvm-mingw (UCRT, x86_64) im PATH.
param([string]$OutputName = 'DesktopBubbles-win-x64', [switch]$NoTests, [switch]$NoZip)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$manifest = Join-Path $root 'Cargo.toml'
$target = 'x86_64-pc-windows-gnullvm'
foreach ($tool in 'cargo', 'windres', 'llvm-objdump') {
    if (!(Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool fehlt im PATH. Voraussetzungen: README.de.md, Abschnitt Selbst bauen." }
}
$output = Join-Path $root "artifacts\$OutputName"
if (Test-Path -LiteralPath $output) { throw "Den Ausgabeordner gibt es schon: $output. Bitte umbenennen oder -OutputName angeben." }

# Fehlermeldungen in der EXE nennen Quelldateien. Die Ordner dieses PCs gehören dort nicht hinein.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$before = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$rustupHome=rustup", "--remap-path-prefix=$root=.") -join [char]0x1f
try {
    if (!$NoTests) {
        cargo test --locked --manifest-path $manifest
        if ($LASTEXITCODE -ne 0) { throw 'Tests fehlgeschlagen.' }
    }
    cargo build --release --locked --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) { throw 'cargo build ist gescheitert.' }
} finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }

$exe = Join-Path $root 'target\release\DesktopBubbles.exe'
$bytes = [IO.File]::ReadAllBytes($exe)
foreach ($encoding in [Text.Encoding]::Latin1, [Text.Encoding]::Unicode) {
    if ($encoding.GetString($bytes).Contains($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase)) { throw 'Die EXE enthält den Benutzerordner dieses PCs.' }
}
# Die EXE muss allein laufen: nur Bibliotheken, die zu Windows gehören
$needs = llvm-objdump -p $exe | Select-String 'DLL Name:\s*(\S+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }
if (!$needs) { throw 'Die Importe der EXE sind nicht lesbar.' }
$foreign = $needs | Where-Object { $_ -notmatch '^(api|ext)-ms-' -and !(Test-Path -LiteralPath (Join-Path $env:SystemRoot "System32\$_")) }
if ($foreign) { throw "Die EXE braucht fremde Bibliotheken: $($foreign -join ', ')" }

New-Item -ItemType Directory -Path (Join-Path $output 'licenses') -Force | Out-Null
Copy-Item -LiteralPath $exe, (Join-Path $root 'LICENSE'), (Join-Path $root 'tools\installer\portable.flag') -Destination $output

# Lizenztexte aller Pakete, die in die EXE eingehen oder sie mitbauen
$tree = cargo tree --manifest-path $manifest --locked --target $target -e normal,build --prefix none -f '{p}' | ForEach-Object { ($_ -split ' ')[0..1] -join ' ' } | Sort-Object -Unique
$meta = cargo metadata --manifest-path $manifest --locked --filter-platform $target --format-version 1 | ConvertFrom-Json
$version = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
$text = [Text.StringBuilder]::new("DesktopBubbles $version enthält oder nutzt beim Bauen diese Rust-Pakete:`r`n")
$missing = @()
foreach ($p in $meta.packages | Where-Object { $_.source -and "$($_.name) v$($_.version)" -in $tree } | Sort-Object name, version) {
    $files = Get-ChildItem -LiteralPath (Split-Path $p.manifest_path) -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)' }
    if (!$files) { $missing += "$($p.name) $($p.version) ($($p.license))" }
    [void]$text.Append("`r`n================================================================`r`n$($p.name) $($p.version) · $($p.license) · $($p.repository)`r`n")
    foreach ($f in $files) { [void]$text.Append("`r`n--- $($f.Name)`r`n" + [IO.File]::ReadAllText($f.FullName).Trim() + "`r`n") }
}
[IO.File]::WriteAllText((Join-Path $output 'licenses\Rust-Pakete.txt'), $text.ToString(), [Text.UTF8Encoding]::new($true))
if ($missing) { Write-Warning "Ohne beiliegenden Lizenztext: $($missing -join '; ')" }

if (!$NoZip) {
    $zip = "$output.zip"
    if (Test-Path -LiteralPath $zip) { throw "Die ZIP gibt es schon: $zip" }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($output, $zip, [IO.Compression.CompressionLevel]::SmallestSize, $false)
    (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash | Set-Content -LiteralPath "$zip.sha256"
    "ZIP: $zip"
}
"DesktopBubbles ${version}: $(Join-Path $output 'DesktopBubbles.exe')"
"Bibliotheken: $($needs -join ', ')"
