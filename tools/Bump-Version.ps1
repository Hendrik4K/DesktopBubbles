# Setzt die Version auf das Release-Datum: JJ.MM.TT (26.12.01 = 1. Dezember 2026).
# Das Jahr steht vorn, damit Update-Suche, GitHub-Tag und Installer Neueres als größer erkennen.
# Ein zweites Release am selben Tag bekommt eine vierte Zahl (26.12.01.2, .3, ...).
# Maßgeblich ist VERSION in src\app.rs. Cargo erlaubt nur drei Zahlen ohne führende Nullen (26.12.1).
param([datetime]$Date = (Get-Date))
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$utf8 = [Text.UTF8Encoding]::new($false)
function Replace-Once([string]$file, [string]$pattern, [string]$value) {
    $path = Join-Path $root $file
    $text = [IO.File]::ReadAllText($path, $utf8)
    if ([regex]::Matches($text, $pattern).Count -ne 1) { throw "Versionsangabe in $file nicht eindeutig gefunden." }
    [IO.File]::WriteAllText($path, [regex]::Replace($text, $pattern, $value), $utf8)
}
$source = [IO.File]::ReadAllText((Join-Path $root 'src\app.rs'), $utf8)
if ($source -notmatch 'VERSION: &str = "([\d.]+)"') { throw 'Keine VERSION in src\app.rs gefunden.' }
$current = [version]$Matches[1]
$day = [version]::new($Date.Year % 100, $Date.Month, $Date.Day)
$display = '{0}.{1:00}.{2:00}' -f $day.Major, $day.Minor, $day.Build
if ($current.Major -eq $day.Major -and $current.Minor -eq $day.Minor -and $current.Build -eq $day.Build) {
    $display += ".$([math]::Max($current.Revision, 1) + 1)"
} elseif ($current -gt $day) {
    throw "Die aktuelle Version $current ist neuer als das Datum $($Date.ToString('dd.MM.yyyy'))."
}
$cargo = "$($day.Major).$($day.Minor).$($day.Build)"
Replace-Once 'src\app.rs' '(?<=VERSION: &str = ")[\d.]+(?=")' $display
Replace-Once 'Cargo.toml' '(?<=\[package\]\r?\nname = "desktopbubbles"\r?\nversion = ")[^"]+(?=")' $cargo
Replace-Once 'Cargo.lock' '(?<=name = "desktopbubbles"\r?\nversion = ")[^"]+(?=")' $cargo
Write-Host "DesktopBubbles $display (Tag v$display)" -ForegroundColor Cyan
$display
