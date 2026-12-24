# DesktopBubbles veröffentlichen

Ausgabe für Windows 11 x64 als Benutzer-Installer und portable ZIP, Projektcode unter MIT. App und Installer sind nicht codesigniert, es gibt keinen automatischen Updater.

## Versionsnummer

Die Version ist das Release-Datum in der Form Jahr.Monat.Tag: 26.12.01 ist der 1. Dezember 2026. Das Jahr steht vorn, damit Update-Suche, GitHub und Installer Neueres als größer erkennen. Ein zweites Release am selben Tag bekommt eine vierte Zahl (26.12.01.2). Maßgeblich ist `VERSION` in `src/app.rs`; `Cargo.toml` trägt dieselben ersten drei Zahlen ohne führende Nullen.

## Ablauf je Release

1. `tools/Bump-Version.ps1` setzt die Version auf heute. `docs/badges/version.svg`, den Badge-Text in beiden READMEs und den Kopf im `CHANGELOG.md` von Hand mitziehen.
2. `Build.ps1`, Selbsttest und Installer-Test laufen lassen. Hendrik testet die Version auf dem eigenen Desktop; weiter erst nach dem „passt“.
3. Push und Release nur mit Hendriks ausdrücklichem OK, jedes Mal einzeln.
4. Commit anlegen, dann `tools/Package-Release.ps1`: Das Skript stellt Setup, portable ZIP und Quellcode mit SHA-256-Dateien zusammen, dazu `DesktopBubbles-Setup.exe` und `DesktopBubbles-win-x64.zip` mit festem Namen. Auf diese beiden zeigen die Download-Knöpfe der README.
5. Alle Dateien nach privaten Resten durchsuchen: Name, Mailadresse, IP-Adressen, lokale Pfade, Schlüssel. Keine `.pdb`, keine Fixture, keine Testordner hochladen.
6. Pushen, die Prüfung auf GitHub abwarten, dann `gh release create v26.12.01 <Dateien> --target <volle Commit-SHA> --latest --title "DesktopBubbles 26.12.01"`. Der Release-Text ist zweisprachig (**Deutsch:** … / **English:** …) und hat eine Installer-Zeile: pro Benutzer, keine Adminrechte, nicht signiert, SmartScreen fragt eventuell einmal.
7. Hochgeladene Dateien wieder herunterladen und die SHA-256 vergleichen.
8. Das vorherige Release entfernen; auf GitHub bleibt nur das neueste.
