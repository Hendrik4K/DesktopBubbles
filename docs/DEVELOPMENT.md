# Aufbau und Entwicklung

## Bauen und testen

Voraussetzungen: Windows 11 x64, PowerShell 7, Rust mit der Toolchain `stable-x86_64-pc-windows-gnullvm` und [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) (UCRT, x86_64) im `PATH`. Daraus kommen Linker, `windres` und `llvm-objdump`. Gebaut wurde mit Rust 1.100.1; andere Toolchains sind nicht geprüft.

```powershell
cargo test --locked
.\Build.ps1
```

`Build.ps1` lässt die Tests laufen, baut die EXE ohne Pfade des Bau-PCs, prüft, dass sie nur Windows-Bibliotheken braucht, sammelt die Lizenztexte und packt die portable ZIP nach `artifacts`.

Der Selbsttest bedient die echte App in eigenen Fenstern. Er braucht einen interaktiven Desktop, an dem gerade niemand arbeitet, und nutzt nur den angegebenen Ordner samt Ersatz-Desktop darin:

```powershell
.\target\release\DesktopBubbles.exe --smoke-test --data-dir "$env:TEMP\DesktopBubbles-Test"
```

Was geprüft ist und was nicht, steht in [TESTS.md](TESTS.md), der Installer in [INSTALLER.md](INSTALLER.md).

## Aufbau

| Ordner | Aufgabe |
| --- | --- |
| `src/core` | Gruppen, Einstellungen, Seiten, Farben, Geometrie, Bewegung, Sprache; ohne Windows-Fenster |
| `src/infra` | `groups.json` lesen und schreiben, Verknüpfungen sichern und zurückgeben, Sicherungen, Autostart |
| `src/win` | Windows: Zeichnen, Glas, Ziehen und Ablegen, Shell, Desktop, Bedienungshilfen, Update-Suche |
| `src/ui` | Miniatur, Ordner, Verwaltung, Farbauswahl, Menüs, Infobereich |
| `src/app.rs`, `src/start.rs` | Zusammenspiel, Start und Startschalter; `VERSION` steht in `app.rs` |
| `src/smoke.rs` | Selbsttest der laufenden App |
| `tests` | Automatische Tests für Datenformat, Farben, Geometrie, Seiten und Verknüpfungen |
| `tools` | Installer, Installer-Test, Versionsnummer, Release-Dateien |

Miniatur, geöffneter Ordner und Verwaltung sind getrennte Fenster. Die Miniaturen gehören dem Desktop, liegen hinter normalen Fenstern und nehmen keinen Fokus. Gezeichnet wird mit Direct2D in durchscheinende Ebenenfenster, nur bei Änderungen und während einer Bewegung.

## Regeln

- Neue Arbeit immer mit eigenem `--data-dir` testen. Der echte Desktop ist keine Testumgebung.
- Erst eigene Kopie und gespeicherter Verweis, dann Inhaltsprüfung, dann das Original entfernen. Oberflächen löschen keine Desktop-Dateien selbst. [Verknüpfungen](SHORTCUTS.md)
- `groups.json` hat Schema 6. Unbekannte Versionen ablehnen, Umstellungen mit Testdaten prüfen, Sicherungen erhalten.
- Die Glasfläche geschlossener Bubbles kommt aus dem Desktopbild in `src/win/backdrop.rs`. Wer etwas ergänzt, das den Desktop verändert, ruft `App::desktop_changed` auf.
- Wer Dateien auf den Desktop legt, sorgt dafür, dass andere Symbole ihren Platz behalten (`App::park_shortcuts`). Vor und nach dem Einspielen alle Symbolplätze vergleichen.
- Kein dauernd laufender Timer, keine Hooks, keine Eingriffe in den Explorer, nichts dauerhaft im Vordergrund.
- Der offene Ordner schließt beim Klick daneben über `WM_ACTIVATE`. Verweigert Windows ihm den Vordergrund, kommt diese Meldung nie. Nur dann und nur solange er offen ist, lässt er sich Mausknöpfe über Raw Input melden (`src/win/mouse.rs`).
- Oben in der Verwaltung zeichnet `src/ui/stage.rs` Bubble, Ordner und Fenster mit denselben Funktionen wie am Desktop. Das Hintergrundbild dafür holt `src/win/wallpaper.rs`, wenn das Fenster aufgeht, den Bildschirm wechselt oder sich am Desktop etwas ändert.
- Bubble und Ordner können verschieden aussehen. Werte deshalb über `style(Part)`, `color_of(Part, …)` und `opacity_of(Part)` lesen und über `restyle`, `set_color`, `set_transparency` und `set_size` ändern; dort steht auch, was verbunden gilt. Dateien ohne diese Felder bleiben getrennt und sehen aus wie vorher.
- Eine Bubble kann eine eigene Größe haben (`BubbleGroup::size`, in der Datei `MiniatureSize` der Gruppe). Kantenlänge und Rundung einer Bubble deshalb immer über `size_of` und `geometry::bubble_radius` lesen, nie `miniature_size` direkt.
- Symbole kommen mit der gezeichneten Breite aus `shell::icon`; daraus ergibt sich die Vorlage (128 oder 256 px). `Canvas::icon` wählt beim Zeichnen die passende Zwischenstufe.
- Seitenaufteilung, Grenze und die Regel für Wischen gegen Herausziehen stehen in `src/core/pages.rs`. Die Grenze gilt nur für neue Einträge und wird geprüft, bevor eine Verknüpfung kopiert oder entfernt wird. Gezeigt wird immer alles.
- Namen für Bildschirmleser erhalten, hohen Kontrast und reduzierte Bewegung beachten.
- `tests/seiten.rs`, `tests/spiegelung.rs` und `tests/verwaltung.rs` öffnen echte Fenster unsichtbar und stören niemanden; `verwaltung.rs` lässt dort die Verwaltungsteile des Selbsttests laufen. Mit `DB_BILDER=<Ordner>` speichern `seiten.rs` und `verwaltung.rs` Bilder.
- Automatische Tests starten keine Programme des Nutzers und ändern weder Autostart noch echte Verknüpfungen.
- Installeränderungen mit `tools/Test-Installer.ps1` in einer frisch gebauten Fixture prüfen.
- Nur verbreitete Pakete verwenden, `Cargo.lock` mit einchecken.

## Pakete

| Paket | Lizenz |
| --- | --- |
| `windows`, `windows-core`, `windows-numerics` | MIT oder Apache-2.0 |
| `serde_json`, `sha2`, `flate2` | MIT oder Apache-2.0 |
| `zip` | MIT |

Die mitgezogenen Pakete stehen fast alle ebenfalls unter MIT oder Apache-2.0, zum Teil wahlweise auch unter 0BSD, Zlib oder Unlicense. Abweichend: `constant_time_eq` (CC0-1.0, MIT-0 oder Apache-2.0) und das nur beim Bauen genutzte `unicode-ident` (zusätzlich Unicode-3.0).
