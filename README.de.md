<p align="right"><a href="README.de.md"><img src="docs/screenshots/flag-de.svg" height="22" alt="Deutsch" title="Deutsch"></a>&nbsp;<a href="README.md"><img src="docs/screenshots/flag-gb.svg" height="22" alt="English" title="English"></a></p>

# DesktopBubbles – App-Ordner für Windows 11

**Ordner wie am iPhone, für Windows. Im Liquid-Glass-Style von iOS 27.**

<p align="center"><img src="docs/badges/windows.svg" alt="Windows 11"> <a href="https://github.com/Hendrik4K/DesktopBubbles/releases/latest"><img src="docs/badges/version.svg" alt="Version 26.12.30"></a> <a href="LICENSE"><img src="docs/badges/lizenz.svg" alt="Lizenz MIT"></a> <img src="docs/badges/ohne-admin.svg" alt="ohne Adminrechte"> <a href="https://github.com/Hendrik4K/DesktopBubbles/actions/workflows/windows.yml"><img src="https://github.com/Hendrik4K/DesktopBubbles/actions/workflows/windows.yml/badge.svg?branch=main" alt="CI"></a></p>

<p align="center"><img src="docs/screenshots/desktopbubbles-demo.webp" width="820" alt="Demo: Photoshop-Verknüpfung in eine Bubble ziehen, Ordner öffnen, Symbole tauschen und wieder schließen"></p>

Ordner wie auf dem Smartphone, nur für deinen PC. Pack all deine Launcher oder Kreativprogramme in eine Bubble: Ein Klick öffnet sie, du wählst die App, und sobald du mit der Maus weg bist, schließt sie sich auf Wunsch von selbst. Liquid Glass, Matt oder Milchglas als Hintergrund, Intensität, Größe, Name an oder aus: Du wählst frei.

<p align="center"><a href="https://github.com/Hendrik4K/DesktopBubbles/releases/latest/download/DesktopBubbles-win-x64.zip"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/badges/download-portable-de-dark.svg"><img src="docs/badges/download-portable-de.svg" height="64" alt="Portable ZIP – ohne Installation"></picture></a>&nbsp;<a href="https://github.com/Hendrik4K/DesktopBubbles/releases/latest/download/DesktopBubbles-Setup.exe"><img src="docs/badges/download-windows-de.svg" height="64" alt="Download für Windows 11"></a></p>

<table>
  <tr>
    <th>Vorher → Nachher</th>
    <th>Bubbles &amp; Verwaltung</th>
  </tr>
  <tr>
    <td width="34%" valign="middle"><img src="docs/screenshots/desktopbubbles-before-after.gif" width="100%" alt="Desktop aufräumen: sieben einzelne Gaming-Launcher landen in einem kompakten App-Ordner, der per Klick seine Verknüpfungen zeigt"></td>
    <td width="66%" valign="middle"><img src="docs/screenshots/desktopbubbles-desktop-settings.png" width="100%" alt="Eine große und eine kleine Bubble auf dem Desktop neben den Einstellungen mit Vorschau, Reglern und Bubble-Leiste"></td>
  </tr>
</table>

<details>
<summary><b>🚀 Schnellstart</b></summary>

1. Oben auf **Download für Windows 11** klicken und den Installer starten. Er installiert nur für dich, ohne Adminrechte, und braucht keine weitere Software. Meldet Windows SmartScreen „Der Computer wurde durch Windows geschützt“: **Weitere Informationen → Trotzdem ausführen** (der Installer ist nicht code-signiert).
2. **DesktopBubbles** über die Windows-Suche starten und mit **Neu** eine Bubble anlegen.
3. Verknüpfungen vom Desktop auf die Bubble ziehen.
4. Bubble anklicken, App auswählen. Fertig.

**Du bist ein entspannter Typ oder ein entspanntes Girl?** Dann gib einfach diesen Prompt an deinen KI-Agenten (z. B. Claude Code oder Codex auf deinem PC). Er prüft, was schon da ist, holt den Installer, vergleicht die Prüfsumme und fragt dich bei allem, was er ändern will.

```text
Hilf mir, DesktopBubbles (github.com/Hendrik4K/DesktopBubbles) auf diesem Windows-PC zu installieren.
Prüfe zuerst nur und frag mich vor jeder Änderung:
1. Läuft hier Windows 11 64 Bit? Ist DesktopBubbles schon installiert oder läuft eine portable Version?
2. Lade den neuesten Installer (DesktopBubbles-Setup-*.exe) aus den GitHub-Releases, vergleiche seine SHA256 mit der .sha256-Datei daneben und starte ihn erst nach meinem OK. Adminrechte braucht er nicht.
3. Läuft Version 26.12.05 oder älter, sag mir, dass ich sie vorher über das Tray-Symbol beende; neuere Versionen beendet der Installer selbst und startet sie danach wieder. Meine Bubbles bleiben dabei erhalten.
4. Verschiebe, kopiere oder lösche keine Verknüpfungen auf meinem Desktop, das mache ich selbst per Drag & Drop.
5. Sag mir am Ende, wie ich DesktopBubbles starte, eine Bubble anlege und Verknüpfungen hineinziehe.
```

Die App wartet danach im Infobereich der Taskleiste; ein Klick auf das Seifenblasen-Symbol öffnet die Verwaltung. **Tray → Beenden** beendet sie ganz. Lieber ohne Installation? Oben auf **Portable ZIP** klicken und in einen beschreibbaren Ordner entpacken und `DesktopBubbles.exe` starten.

**Selbst bauen (für Bastler):** Windows 11 x64, PowerShell 7, Rust mit der Toolchain `stable-x86_64-pc-windows-gnullvm` und [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) (UCRT, x86_64) im `PATH`.

```powershell
.\Build.ps1
.\tools\Get-InnoSetup.ps1
.\tools\Build-Installer.ps1 -Payload .\artifacts\DesktopBubbles-win-x64
```

`Build.ps1` führt die Tests aus, baut die portable Ausgabe und packt sie als ZIP mit SHA-256-Prüfsumme. Mehr unter [Aufbau und Entwicklung](docs/DEVELOPMENT.md), [Prüfstand](docs/TESTS.md) und [Release](docs/RELEASE.md).

</details>

<details open>
<summary><b>💡 Was es kann</b></summary>

- **Bedienung wie vom Smartphone gewohnt**<br>Bubble anklicken, App wählen, fertig. Verknüpfungen, Programme, Ordner, Webadressen und Store-Apps nach Gaming, Arbeit, Kreativ oder was du willst gruppieren. Die Programme selbst bleiben, wo sie sind.
- **Style-Auswahl: Liquid Glass, Matt, Klar oder Milchglas**<br>Liquid Glass bricht den echten Hintergrund an den Kanten wie eine Linse, die Stärke ist einstellbar. Milchglas zeichnet ihn weich. Die Symbole bleiben immer scharf.
- **Anpassbare Ordner**<br>Halten, bis alles wackelt, dann Symbole tauschen. Ordner springen mit Schwung aus der Miniatur auf. Farbe je Bubble oder für alle (Farbkreis, HEX, Pipette), Größe für alle oder je Bubble, Transparenz bis 100 Prozent, Name an oder aus, Hell, Dunkel oder wie Windows. Die Einstellungen zeigen alles live auf deinem eigenen Hintergrundbild, und eine Kette verbindet Bubble und Ordner, wenn beide gleich aussehen sollen.
- **Seiten**<br>Passen nicht alle Symbole auf eine Seite, bekommt der Ordner weitere, mit Punkten wie am Handy. Blättern per Wischen, Mausrad oder Pfeiltasten. Wie viele Seiten eine Bubble füllen darf, stellst du ein.
- **Automation**<br>Verlässt du den Ordner, fällt er nach einstellbaren Sekunden wie eine Tür hinter dir zu. Legt ein Programm-Update seine Verknüpfung wieder auf den Desktop, wandert sie von selbst zurück in ihre Bubble.
- **Drag & Drop**<br>Rein in die Bubble, raus auf den Desktop, rüber in eine andere Bubble.
- **Sprache**<br>Deutsch und Englisch, umschaltbar mit einem Klick in den Einstellungen.
- **Dezent**<br>Kein Konto, keine Telemetrie, keine Adminrechte, still im Infobereich. Wer wissen will, was die App kostet, startet die Messleiste für CPU und RAM.

<ins>Warum es das gibt:</ins> Mein Desktop war voller Launcher, und eine schlichte Ordnerlösung wie auf dem Handy gab es für Windows nicht. Also habe ich sie gebaut und stelle sie allen zur Verfügung.

</details>

<details>
<summary><b>📷 Mehr Bilder</b></summary>

<!-- Platz für weitere GIFs: Kette verbinden und trennen, Farbwähler mit Pipette, Sprachschalter, Messleiste -->
<p align="center"><img src="docs/screenshots/desktopbubbles-liquid-glass-desktop.webp" width="820" alt="DesktopBubbles mit Liquid Glass auf einem Windows-11-Desktop: ein geöffneter gläserner Ordner mit Gaming-Launchern und eine Bubble mit Adobe-Apps, daneben die Einstellungen"></p>

</details>

<details>
<summary><b>🖱️ Bedienung</b></summary>

| Aktion | So geht's |
| --- | --- |
| Öffnen / schließen | Miniatur anklicken; Esc oder Klick daneben schließt sofort |
| Blättern (ab zwei Seiten) | Gedrückt halten und nach links oder rechts wischen, auch über einem Symbol; Mausrad, Pfeiltaste links / rechts oder Klick auf einen Punkt |
| Bubble verschieben | Geschlossene Miniatur ziehen |
| Einträge hinzufügen | Per Drag & Drop oder Rechtsklick auf die Miniatur → Hinzufügen |
| Plätze tauschen | Symbol ½ Sekunde halten, bis alles wackelt, dann auf einem anderen Symbol loslassen; am linken oder rechten Rand warten blättert |
| In eine andere Bubble | Ohne Haltepause direkt auf die andere Bubble ziehen |
| Zurück auf den Desktop | Symbol hinausziehen oder Rechtsklick → Zurück zum Desktop |
| Herausziehen bei mehreren Seiten | Nach oben oder unten losziehen, dann in jede Richtung; oder seitlich deutlich über den Ordner hinaus |
| Mehr Platz | Einstellungen → Ordner → Zusätzliche Seiten (Standard 3, also 36 Symbole bei drei Spalten) |
| Nur aus der Gruppe entfernen | Rechtsklick auf Symbol → Aus Gruppe löschen (klappt auch bei defektem Ziel) |
| Bubble wiederfinden | In den Einstellungen Rechtsklick auf die Bubble in der unteren Leiste → Auf dem Desktop finden |
| Aussehen ändern | In den Einstellungen Bubble, Ordner oder Fenster in der Vorschau anklicken; die Regler stehen darunter |
| Bubble und Ordner gleich einstellen | Kette zwischen beiden anklicken; noch ein Klick trennt sie |
| Tastatur | Tab / Umschalt+Tab und Pfeile hoch / runter wählen, Pfeile links / rechts blättern (bei einer Seite: wählen), Enter / Leertaste startet; Strg+N legt eine Bubble an, F2 benennt die ausgewählte in der unteren Leiste um |

Persönliche Desktop-Verknüpfungen werden zuerst geprüft kopiert, danach entfernt die App das Original vom Desktop. Wer nur kopieren will, schaltet **Einstellungen → Start & Desktop → Desktop-Originale nach Übernahme entfernen** aus. Programme, Dateien und Ordner werden nie verschoben. Beim Zurücklegen entsteht zuerst die neue Verknüpfung auf dem Desktop, erst dann verschwindet der Eintrag. Details: [Verknüpfungen und Rückgabe](docs/SHORTCUTS.md).

</details>

<details>
<summary><b>🧰 Voraussetzungen, Daten und Updates</b></summary>

**Voraussetzungen:** Windows 11 x64. Mehr braucht die App nicht.

**Deine Daten** liegen bei der installierten Version unter `%LOCALAPPDATA%\Programs\DesktopBubbles\data`. **Einstellungen → Daten → Datenordner öffnen** zeigt immer den tatsächlich genutzten Ordner. Dort kannst du auch Sicherungen (`.bubbles`) exportieren und importieren und einen lokalen Diagnosebericht speichern. Alle Verknüpfungen auf den Desktop zurücklegen geht unter **Einstellungen → Start & Desktop**.

**Updates:** Einfach den neuen Installer starten. Er beendet ein laufendes DesktopBubbles sauber und startet es danach wieder (bis Version 26.12.05 vorher noch **Tray → Beenden**). Deine Bubbles bleiben erhalten, der Installer sichert sie vorher. Beim Wechsel von einer Version bis 26.12.05.3 kommen deren Programmdateien in den Papierkorb, weil die App sie nicht mehr braucht. Eine automatische Update-Installation gibt es nicht; das Tray-Menü kann aber nach neuen Versionen suchen.

**Deinstallieren:** Vorher **Einstellungen → Start & Desktop → Verknüpfungen auf Desktop zurücklegen** ausführen, sonst liegen übernommene Verknüpfungen nur noch im Datenordner. Danach fragt die Deinstallation **Einstellungen auch löschen?** Mit „Nein“ (vorgewählt) bleiben deine Daten, und eine spätere Installation macht dort weiter; mit „Ja“ kommen sie in den Papierkorb.

<details>
<summary>🆘 <b>Für Umsteiger:</b> portable Version, eigene Datenordner und Autostart</summary>

Die portable Version speichert neben der EXE in `data\` (über `portable.flag`). Ist dieser Ordner nicht beschreibbar, etwa unter Program Files, weicht sie nach `%LOCALAPPDATA%\DesktopBubbles\profiles\<Kennung>` aus. Eigene Speicherorte gehen mit `--data-dir "D:\Mein Ordner"`, `--background` startet ohne Verwaltung.

Vorschau, portable und installierte Version können verschiedene Datenordner haben, die nie automatisch zusammengeführt werden. Beim Umstieg den Ordner mit deinen neuesten Bubbles komplett übernehmen oder vorher exportieren und danach importieren. **Mit Windows starten** danach in genau der Version einschalten, die bleiben soll. Mehr dazu: [Sicher umsteigen](docs/STARTUP.md), [Installer und Datenerhalt](docs/INSTALLER.md).

</details>

</details>

<details>
<summary><b>⚡ Technik und Sicherheit</b></summary>

**So funktioniert's**

- Geschrieben in Rust, direkt auf Windows-Schnittstellen (Win32, Direct2D), ohne .NET und ohne Browser-Runtime. Bis Version 26.12.05.3 war es C# mit WPF. Die Rust-Version braucht im Vergleich etwa ein Viertel des Arbeitsspeichers. Die Bubbles sind eigene kleine Fenster, die dem Desktop gehören, keine Explorer-Icons. Keine Hooks, keine Explorer-Patches, nichts, was immer im Vordergrund klebt.
- **Glas-Effekte:** Für Liquid Glass und Milchglas nimmt die App beim Öffnen einen kleinen Ausschnitt des Bildschirms hinter dem Ordner auf und verarbeitet ihn im Arbeitsspeicher. Die Stelle unter der eigenen Miniatur füllt sie mit dem Desktopbild, das Windows ohne die Bubbles liefert. So bleibt die Miniatur auch in Bildschirmaufnahmen wie OBS durchgehend sichtbar. Geschlossene Bubbles spiegeln allein dieses Desktopbild; die App erneuert es nur nach einem Anlass, etwa dem Start oder einem neuen Hintergrundbild.
- **Messleiste:** misst nur den eigenen Prozess und nur, solange du sie laufen lässt. Methodik: [Leistung](docs/PERFORMANCE.md).

**Sicherheit und Privatsphäre**

- Kein Konto, keine Telemetrie, keine automatischen Uploads. Netzwerkzugriffe entstehen nur, wenn du einen Weblink öffnest oder im Tray nach Updates suchst.
- Bildschirmausschnitte für die Glas-Effekte bleiben im Arbeitsspeicher. Sie werden nie gespeichert oder übertragen.
- Installation nur im eigenen Benutzerprofil, ohne Adminrechte. Autostart nur auf deinen Klick, über `HKCU\…\Run`.
- Verknüpfungen werden geprüft kopiert, bevor ein Original verschwindet. Bei Namenskonflikten gibt es einen neuen Namen, bei Fehlern bleibt alles, wie es war.
- Diagnoseberichte bleiben lokal. Wenn du einen in ein Issue hängst, schau vorher nach privaten Pfaden.

**Bekannte Grenzen**

- Normale Fenster dürfen die Bubbles überdecken; die Desktop-Anbindung gilt noch als experimentell.
- Mehrere Monitore mit gemischter Skalierung, virtuelle Desktops, Cloud- und Netzwerkpfade sowie UAC-Sonderfälle sind noch nicht umfassend getestet. Erfahrungen dazu gern unter [Issues](https://github.com/Hendrik4K/DesktopBubbles/issues).

</details>

<details>
<summary><b>🖼️ Bilder und Marken</b></summary>

Der Quellcode steht unter der [MIT-Lizenz](LICENSE). Das Seifenblasen-Logo, die Demo-GIFs und Desktop-Aufnahmen gehören **nicht** dazu. App-Symbole in den Bildern stammen aus der Windows-Shell; Steam, Epic Games, Adobe, Apple, iOS und weitere Namen sind Marken ihrer Inhaber. DesktopBubbles ist ein privates Hobbyprojekt und mit keinem dieser Unternehmen verbunden. Die Lizenztexte der verwendeten Rust-Pakete liegen im Ordner `licenses` neben der App. [Branding](assets/README.md), [Änderungen](CHANGELOG.md).

</details>
