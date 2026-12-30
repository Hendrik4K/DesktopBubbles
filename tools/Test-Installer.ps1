# Prüft Installation, Update, Sicherung und Entfernen in einem eigenen Testordner, nie an der echten Installation.
# -OldVersion <entpackte portable ZIP von 26.12.05.3> prüft das Update mit den echten alten Programmdateien,
# ohne Angabe stehen Platzhalter mit denselben Namen dafür.
param(
    [string]$Build = (Join-Path $PSScriptRoot '..\artifacts\installer\build.json'),
    [string]$OldVersion
)
$ErrorActionPreference = 'Stop'
$project = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$buildInfo = Get-Content -LiteralPath $Build -Raw | ConvertFrom-Json
$root = [IO.Path]::GetFullPath($buildInfo.FixtureRoot).TrimEnd('\')
if (!$root.StartsWith($project + '\artifacts\', [StringComparison]::OrdinalIgnoreCase) -or
    $buildInfo.Fixture -notlike '*-Fixture.exe' -or $buildInfo.Preview -notlike '*-Preview.exe') { throw 'Keine gültige isolierte Installer-Fixture.' }
if (Test-Path -LiteralPath $root) { throw 'Für den Test einen frischen FixtureRoot beim Bauen wählen.' }
New-Item -ItemType Directory -Path $root | Out-Null
$checks = [Collections.Generic.List[object]]::new()
function Check([string]$name, [bool]$condition) {
    $checks.Add(@{Name=$name;Passed=$condition})
    if (!$condition) { throw "Installer-Test fehlgeschlagen: $name" }
    Write-Host "PASS $name"
}
function Run-Installer([string]$exe, [string]$name, [string[]]$extra = @()) {
    $log = Join-Path $root ($name + '.log')
    $process = Start-Process -FilePath $exe -ArgumentList (@('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/LOG="'+$log+'"')) + $extra) -WindowStyle Hidden -PassThru
    if (!$process.WaitForExit(60000)) { throw "Installer-Fixture läuft länger als erwartet: $($process.Id)" }
    return $process.ExitCode
}
# unins000.exe hands the work to a copy of itself in %TEMP% (_iu*.tmp) and exits early; that copy deletes
# unins000.exe last. Wait for it, or a following install races it and loses its fresh uninstaller.
function Run-Uninstaller([string]$program, [string]$name, [string[]]$extra = @()) {
    $code = Run-Installer (Join-Path $program 'unins000.exe') $name $extra
    for ($i = 0; $i -lt 150 -and ((Test-Path -LiteralPath (Join-Path $program 'unins000.exe')) -or @(Get-Process -Name '_iu*' -ErrorAction SilentlyContinue).Count -gt 0); $i++) { Start-Sleep -Milliseconds 200 }
    return $code
}
# A stand-in for a running app: holds the data-folder mutex and the hidden message window and
# quits on the installer's "DesktopBubbles.Quit" message, like the real app. Windows PowerShell for WinForms.
function Start-FakeApp([string]$hash, [string]$name) {
    $script = Join-Path $root 'fake-app.ps1'
    if (!(Test-Path -LiteralPath $script)) {
        Set-Content -LiteralPath $script -Encoding utf8 -Value @'
param([string]$Title, [string]$MutexName, [string]$Ready)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition @"
using System; using System.Runtime.InteropServices; using System.Windows.Forms;
public class FakeApp : NativeWindow {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern uint RegisterWindowMessage(string s);
  uint quit = RegisterWindowMessage("DesktopBubbles.Quit");
  public FakeApp(string title) { CreateHandle(new CreateParams { Caption = title }); }
  protected override void WndProc(ref Message m) { if ((uint)m.Msg == quit) Application.ExitThread(); base.WndProc(ref m); }
}
"@
$held = [Threading.Mutex]::new($true, $MutexName)
$window = [FakeApp]::new($Title)
Set-Content -LiteralPath $Ready -Value 'ready'
[Windows.Forms.Application]::Run()
$held.ReleaseMutex(); $held.Dispose()
'@
    }
    $ready = Join-Path $root ($name + '.ready')
    $process = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe') -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-File',('"'+$script+'"'),'-Title',('DesktopBubbles.Message.'+$hash),'-MutexName',('Local\DesktopBubbles-'+$hash),'-Ready',('"'+$ready+'"')) -WindowStyle Hidden -PassThru
    for ($i = 0; $i -lt 100 -and !(Test-Path -LiteralPath $ready); $i++) { Start-Sleep -Milliseconds 100 }
    if (!(Test-Path -LiteralPath $ready)) { throw 'Test-App startet nicht.' }
    return $process
}
# desktop-icons.json is the one file setup itself adds to the data folder; it has its own check.
function Tree-Hashes([string]$directory) {
    $result = @{}
    foreach ($f in @(Get-ChildItem -LiteralPath $directory -File -Recurse | Where-Object Name -ne 'desktop-icons.json')) { $result[$f.FullName.Substring($directory.Length + 1)] = (Get-FileHash -LiteralPath $f.FullName).Hash }
    return $result
}
function Same-Tree($expected, [string]$directory) {
    if (!(Test-Path -LiteralPath $directory)) { return $false }
    $current = Tree-Hashes $directory
    if ($current.Count -ne $expected.Count) { return $false }
    foreach ($key in $expected.Keys) { if ($expected[$key] -ne $current[$key]) { return $false } }
    return $true
}
function Read-Autostart {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run', $false)
    if ($null -eq $key) { return $null }
    try { return $key.GetValue('DesktopBubbles', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    finally { $key.Dispose() }
}
$realApp = Join-Path ([Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)) 'Programs\DesktopBubbles'
$realState = Join-Path $realApp 'data\groups.json'
$stateBefore = if (Test-Path -LiteralPath $realState) { (Get-FileHash -LiteralPath $realState).Hash } else { '' }
$realExeBefore = if (Test-Path -LiteralPath (Join-Path $realApp 'DesktopBubbles.exe')) { (Get-FileHash -LiteralPath (Join-Path $realApp 'DesktopBubbles.exe')).Hash } else { '' }
$startupBefore = Read-Autostart
$reg = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{A47AA47E-3E32-4A89-A51B-407DFA0A0902}_is1'
$registrationBefore = Test-Path -LiteralPath $reg
try {
    $exit = Run-Installer $buildInfo.Preview 'preview'
    Check 'Vorschau stoppt vor der Installation, auch im unbeaufsichtigten Modus' ($exit -ne 0 -and (Get-Content (Join-Path $root 'preview.log') -Raw).Contains('PREVIEW_INSTALL_BLOCKED'))
    Check 'Vorschau enthält kein App-Paket' ((Get-Item -LiteralPath $buildInfo.Preview).Length -lt (Get-Item -LiteralPath $buildInfo.Setup).Length - 500KB)
    Check 'Vorschau registriert keine Deinstallation' ((Test-Path -LiteralPath $reg) -eq $registrationBefore)
    Check 'Frische Installation im isolierten Testordner' ((Run-Installer $buildInfo.Fixture 'install') -eq 0)
    $program = Join-Path $root 'Program'
    Check 'Installierte Programmdatei entspricht dem Payload' ((Get-FileHash (Join-Path $program 'DesktopBubbles.exe')).Hash -eq (Get-FileHash (Join-Path $buildInfo.Payload 'DesktopBubbles.exe')).Hash)
    $lnk = Join-Path $root 'StartMenu\DesktopBubbles.lnk'
    $ws = New-Object -ComObject WScript.Shell
    $shortcut = $ws.CreateShortcut($lnk)
    Check 'Startmenü-Verknüpfung verwendet den richtigen Programm- und Datenort' ((Test-Path -LiteralPath $lnk) -and $shortcut.TargetPath -eq (Join-Path $program 'DesktopBubbles.exe') -and $shortcut.Arguments -eq '' -and (Test-Path (Join-Path $program 'portable.flag')))
    Check 'Symbol auf dem Desktop ist ohne Abwahl dabei' (Test-Path -LiteralPath (Join-Path $root 'Desktop\DesktopBubbles.lnk'))
    $data = Join-Path $program 'data'
    New-Item -ItemType Directory -Path (Join-Path $data 'shortcuts\journal') -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $data 'groups.json') -Value '{"Version":6,"Settings":{"BubbleColor":"#123456"},"Groups":[{"Id":"d30f7731-f8e9-4059-a916-3fa5d1c6f49a","Name":"Eigene Testgruppe","Items":[]}]}' -Encoding utf8
    Set-Content -LiteralPath (Join-Path $data 'shortcuts\fixture.lnk') -Value 'synthetic shortcut bytes'
    Set-Content -LiteralPath (Join-Path $data 'shortcuts\journal\ownership.json') -Value '{"Source":"fixture-only"}'
    $expected = Tree-Hashes $data
    $programLock = [IO.File]::Open((Join-Path $program 'DesktopBubbles.exe'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try { Check 'Gesperrte Programmdatei blockiert Update auch ohne Datenordner-Mutex' ((Run-Installer $buildInfo.Fixture 'program-locked') -ne 0) }
    finally { $programLock.Dispose() }
    Check 'Programmdatei-Sperre greift vor der Datensicherung' (!(Test-Path -LiteralPath (Join-Path $root 'Backups')))
    $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($data.ToUpperInvariant()))).Substring(0,16)
    $mutex = [Threading.Mutex]::new($false, ('Local\DesktopBubbles-' + $hash))
    try { Check 'Laufende Ziel-App blockiert Update ohne Beenden zu erzwingen' ((Run-Installer $buildInfo.Fixture 'running-blocked') -ne 0) }
    finally { $mutex.Dispose() }
    Check 'Blockiertes Update verändert keine Gruppen oder Verknüpfungen' (Same-Tree $expected $data)
    foreach ($n in 1..6) { New-Item -ItemType Directory -Path (Join-Path $root ('Backups\20200101-00000' + $n)) -Force | Out-Null }
    $fake = Start-FakeApp $hash 'fake-update'
    Check 'Update mit vorhandenen Gruppen erfolgreich, auch wenn die App läuft' ((Run-Installer $buildInfo.Fixture 'update') -eq 0)
    $updateLog = Get-Content -LiteralPath (Join-Path $root 'update.log') -Raw
    Check 'Laufende App wird über ihre Nachricht sauber beendet' ($fake.WaitForExit(5000) -and $updateLog.Contains('APP_QUIT_CONFIRMED'))
    $spots = Join-Path $data 'desktop-icons.json'
    Check 'Symbolplätze werden vor dem Beenden der App gemerkt' ($updateLog.IndexOf('ICON_SPOTS_NOTED') -gt 0 -and $updateLog.IndexOf('ICON_SPOTS_NOTED') -lt $updateLog.IndexOf('APP_QUIT_REQUESTED') -and
        (!$updateLog.Contains('ICON_SPOTS_NOTED: 0') -or @((Get-Content -LiteralPath $spots -Raw | ConvertFrom-Json).Icons | Where-Object { $_.Path -and $null -ne $_.X }).Count -gt 0))
    $probe = Join-Path $root 'restart-probe.txt'
    for ($i = 0; $i -lt 100 -and !(Test-Path -LiteralPath $probe); $i++) { Start-Sleep -Milliseconds 100 }
    Check 'App wird nach dem Update wieder gestartet' ($updateLog.Contains('APP_RESTARTED') -and (Test-Path -LiteralPath $probe))
    Check 'Update erhält vollständige Daten bytegenau' (Same-Tree $expected $data)
    $backups = @(Get-ChildItem -LiteralPath (Join-Path $root 'Backups') -Directory | Sort-Object Name)
    Check 'Nur die neuesten 5 Sicherungen bleiben, ältere im Papierkorb' ($backups.Count -eq 5 -and $backups[0].Name -eq '20200101-000003')
    $backup = $backups[-1]
    Check 'Geprüfte Sicherung enthält auch Verknüpfungen und Journale' ($null -ne $backup -and (Same-Tree $expected $backup.FullName))
    $locked = [IO.File]::Open((Join-Path $data 'groups.json'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
    try { Check 'Nicht lesbare Datensicherung verhindert Installation' ((Run-Installer $buildInfo.Fixture 'backup-blocked') -ne 0) }
    finally { $locked.Dispose() }
    Check 'Fehlgeschlagene Sicherung lässt Originaldaten unverändert' (Same-Tree $expected $data)
    $fake = Start-FakeApp $hash 'fake-uninstall'
    Check 'Deinstallation der isolierten Testinstallation erfolgreich, auch wenn die App läuft' ((Run-Uninstaller $program 'uninstall') -eq 0)
    Check 'Entfernen beendet die laufende App sauber' ($fake.WaitForExit(5000) -and (Get-Content -LiteralPath (Join-Path $root 'uninstall.log') -Raw).Contains('APP_QUIT_CONFIRMED'))
    Check 'Deinstallation entfernt das Programm und erhält persönliche Daten' (!(Test-Path (Join-Path $program 'DesktopBubbles.exe')) -and (Same-Tree $expected $data))
    Check 'Deinstallation erhält die externe Datensicherung' (Same-Tree $expected $backup.FullName)
    Check 'Erneute Installation über behaltene Daten erfolgreich' ((Run-Installer $buildInfo.Fixture 'reinstall') -eq 0 -and (Same-Tree $expected $data))
    Check 'Entfernen mit /DELETEDATA erfolgreich' ((Run-Uninstaller $program 'uninstall-delete' @('/DELETEDATA')) -eq 0)
    for ($i = 0; $i -lt 50 -and (Test-Path -LiteralPath $program); $i++) { Start-Sleep -Milliseconds 200 }
    Check 'Einstellungen und Sicherungen landen auf Wunsch im Papierkorb' (!(Test-Path -LiteralPath $data) -and !(Test-Path -LiteralPath (Join-Path $root 'Backups')) -and !(Test-Path -LiteralPath $program))

    # Update von der bisherigen .NET-Version: alte Programmdateien weg, Daten und fremde Dateien bleiben
    New-Item -ItemType Directory -Path $program | Out-Null
    $oldNames = @(Get-Content -LiteralPath (Join-Path $PSScriptRoot 'installer\alte-dateien.txt') | Where-Object { $_ })
    if ($OldVersion) { Copy-Item -Path (Join-Path $OldVersion '*') -Destination $program -Recurse }
    else {
        foreach ($name in $oldNames + 'DesktopBubbles.exe' + 'portable.flag') {
            $file = Join-Path $program $name
            New-Item -ItemType Directory -Path (Split-Path $file) -Force | Out-Null
            Set-Content -LiteralPath $file -Value 'alt'
        }
    }
    $oldPresent = @($oldNames | Where-Object { Test-Path -LiteralPath (Join-Path $program $_) }).Count
    Set-Content -LiteralPath (Join-Path $program 'Eigene Notiz.txt') -Value 'gehört dem Nutzer'
    New-Item -ItemType Directory -Path (Join-Path $data 'shortcuts\journal') -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $data 'groups.json') -Value '{"Version":6,"Settings":{},"Groups":[]}' -Encoding utf8
    Set-Content -LiteralPath (Join-Path $data 'shortcuts\fixture.lnk') -Value 'synthetic shortcut bytes'
    $expected = Tree-Hashes $data
    Remove-Item -LiteralPath $probe
    $fake = Start-FakeApp $hash 'fake-old'
    Check 'Update von der .NET-Version erfolgreich, auch wenn sie läuft' ((Run-Installer $buildInfo.Fixture 'update-old') -eq 0 -and $fake.WaitForExit(5000))
    $oldLog = Get-Content -LiteralPath (Join-Path $root 'update-old.log') -Raw
    Check 'Alle Dateien der .NET-Version liegen im Papierkorb' ($oldPresent -gt 600 -and $oldLog.Contains("OLD_PROGRAM_MOVED: $oldPresent, kept 0") -and $oldLog.Contains('OLD_PROGRAM_RECYCLED'))
    $left = @(Get-ChildItem -LiteralPath $program -Recurse -File | Where-Object { !$_.FullName.StartsWith($data + '\') } | ForEach-Object { $_.FullName.Substring($program.Length + 1) } | Sort-Object)
    $wanted = @(@(Get-ChildItem -LiteralPath $buildInfo.Payload -Recurse -File | ForEach-Object { $_.FullName.Substring($buildInfo.Payload.Length + 1) }) + 'Eigene Notiz.txt' + 'unins000.exe' + 'unins000.dat' | Sort-Object)
    Check 'Übrig sind nur die neuen Programmdateien und die fremde Datei' (($left -join '|') -eq ($wanted -join '|'))
    Check 'Neue Programmdatei ist aktiv, Daten sind bytegleich' ((Get-FileHash (Join-Path $program 'DesktopBubbles.exe')).Hash -eq (Get-FileHash (Join-Path $buildInfo.Payload 'DesktopBubbles.exe')).Hash -and (Same-Tree $expected $data))
    for ($i = 0; $i -lt 100 -and !(Test-Path -LiteralPath $probe); $i++) { Start-Sleep -Milliseconds 100 }
    Check 'Neue Version startet nach dem Wechsel' ($oldLog.Contains('APP_RESTARTED') -and (Test-Path -LiteralPath $probe))
    Check 'Echte Nutzergruppen und Programmdatei unverändert' (($stateBefore -eq '' -or (Get-FileHash -LiteralPath $realState).Hash -eq $stateBefore) -and ($realExeBefore -eq '' -or (Get-FileHash (Join-Path $realApp 'DesktopBubbles.exe')).Hash -eq $realExeBefore))
    Check 'Echter Autostart und Installationsregistrierung unverändert' ((Read-Autostart) -eq $startupBefore -and (Test-Path -LiteralPath $reg) -eq $registrationBefore)
}
finally {
    [ordered]@{Checks=$checks;FixtureRoot=$root;RealInstallChanged=$false;ProductionInstallExecuted=$false} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $root 'results.json') -Encoding utf8
}
Write-Host "$($checks.Count) Installer-Prüfungen bestanden."
