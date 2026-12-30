# Prüfstand

Die Rust-Version, Punkt für Punkt verglichen mit dem Original: Version 26.12.05.3 (C#, .NET 8, WPF). Stand: 30.12.2026.

**Zeichen**

| Zeichen | Bedeutung |
|---|---|
| ✔ | gebaut und geprüft |
| ○ | gebaut, aber nicht (oder nicht unter echten Bedingungen) geprüft |
| △ | gebaut, verhält sich etwas anders als das Original |
| ✗ | fehlt |

**Belege:** S = Selbsttest der laufenden App (`--smoke-test`), V = seine Verwaltungsteile auf einem unsichtbaren Desktop (`tests/verwaltung.rs`), T = automatischer Test (`cargo test`), B = Bildvergleich mit dem Original, P = eigener Prüflauf.
Der Selbsttest bedient das Programm mit simulierten Klicks und Tasten in eigenen Fenstern und mit einem Ersatz-Desktop. Eine echte Maus und der echte Desktop kommen darin nicht vor. Wo „P mit echter Maus“ steht, lief eine Testinstanz mit eigenem Datenordner auf dem echten Desktop und wurde mit echten Mausbewegungen, Klicks und Tasten bedient (30.12.2026).
Zuletzt lief er vollständig mit größeren Bubbles und eigenen Größen (30.12.2026): 270 von 270 Prüfungen bestanden. Die Prüfungen zu Sortieren und Fokuswechsel ließ er aus, weil Windows dem Ordner den Eingabefokus nicht gab; mit einem früheren Bau von 26.12.30 bestanden sie. Halten, Tauschen und Esc prüft `tests/seiten.rs` zusätzlich. Mit echter Maus ist das neue Einstellungsfenster noch ungeprüft; der Lauf mit echter Maus war vorher, noch ohne das feste 3×3-Raster. Danach korrigiert und bisher nur mit `tests/verwaltung.rs` und `tests/seiten.rs` geprüft: Klick auf angeschnittene Bubbles und Ablegen in der Leiste, Umbenennen von zwei Stellen aus, Zurücksetzen mit sofortigem Weitergehen, Tabulatortaste nach dem Zurücksetzen, Mausrad mit getragenem Symbol und Wischen bei stockendem Programm.

## 1. Bubbles auf dem Desktop

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Miniatur mit 3×3-Symbolen, Name darunter, Name aus- und einblendbar | ✔ | S, B |
| Eigenes Fenster, gehört dem Desktop, nicht in Taskleiste oder Alt+Tab, nimmt keinen Fokus | ✔ | S |
| Öffnen per Klick, Mini-Bubble solange ausgeblendet | ✔ | S |
| Miniatur ziehen, Platz wird gemerkt und wieder eingenommen | ✔ | S; mit echter Maus ○ |
| Glas bricht beim Ziehen laufend den Hintergrund | ○ | nur als Code |
| Bubble-Menü: Umbenennen, Name anzeigen, Auf dem Desktop finden, Hinzufügen ▸, Entfernen, Einstellungen | ✔ | S (Menü samt Untermenü) |
| „Auf dem Desktop finden“ mit Minimieren aller Fenster | ○ | hätte beim Test offene Fenster minimiert, deshalb ausgelassen |
| Wiederherstellen nach Bildschirmwechsel | ✔ | S (ausgelöst, kein echter Wechsel) |
| Wiederherstellen nach Explorer-Neustart | ○ | P: Meldung simuliert; Explorer selbst nicht neu gestartet |
| Zurückkommen, wenn ein anderes Programm die Bubbles minimiert | ✔ | S; P am echten Desktop; im Original nicht vorhanden △ |
| Win+D, virtuelle Desktops | ○ | |
| Mehrere Monitore mit verschiedener Skalierung | ○ | nur mit 100 % geprüft |

## 2. Geöffneter Ordner

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Federbewegung aus der Miniatur, fliegende Symbole, Umkehr mitten in der Bewegung | ✔ | S; gleiche Federwerte wie im Original |
| Mittig über der Bubble, immer im Arbeitsbereich | ✔ | S |
| Schließen: Esc, Klick daneben, leere Stelle, Fokuswechsel | ✔ | S |
| Klick daneben schließt auch, wenn Windows dem Ordner den Vordergrund verweigert | ✔ | T auf einem eigenen Windows-Desktop, der den Vordergrund immer verweigert; im Original nicht vorhanden △ |
| Klick auf den leeren Desktop schließt jedes Mal sofort | ✔ | T; S; P mit echter Maus, 5 von 5 an verschiedenen Stellen |
| Automatisch schließen nach 1–120 s ohne Maus | ✔ | S |
| Halten (500 ms) → Sortieren mit Wackeln, zwei Plätze tauschen, Esc beendet zuerst das Sortieren | ✔ | S |
| Tab, Pfeiltasten, Leertaste | ✔ | S; links und rechts blättern bei mehreren Seiten △ |
| Umschalt+Tab, Enter | ✔ | S |
| Symbolmenü: Starten, Zurück zum Desktop, Aus Gruppe löschen | ✔ | S |
| Größe, Rundung, Transparenz bis 100 % | ✔ | S, B |
| Bubbles bis 204 px, Marke und Einrasten beim Standard, Zurücksetzen, am Rand wieder am alten Platz | △ | S, V, T; das Original endet bei 144 px |
| Eigene Größe je Bubble, unabhängig von der Kette | △ | S, V, T; im Original nicht vorhanden |
| Symbole aus passender Vorlage in jeder Größe | △ | T, Bilder in vier Größen; auf einem Bildschirm mit mehr als 100 % ○ |
| Immer gleich großer Ordner mit 3 Reihen, gefüllt von oben links; zweite Seite und Punkte erst ab dem zehnten Symbol | △ | T mit 0 bis 19 Einträgen; das Original wächst mit dem Inhalt |
| Seiten mit Punkten statt Bildlaufleiste: Mausrad, Punkte, Pfeiltasten, Tab über alle Seiten | △ | T mit 31 Einträgen, S mit 93; P mit echter Maus; das Original scrollt |
| Wischen läuft mit, rastet ein, federt am Ende, startet nichts; senkrecht oder weit hinaus zieht heraus | ✔ | T; Wischen P mit echter Maus; Herausziehen über den Desktop mit echter Maus und Touch ○ |
| Punkte mittig zwischen der letzten Reihe und dem unteren Rand | △ | T in fünf Größen, mit Bildern |
| Sortieren über Seitengrenzen: am Rand warten blättert | ✔ | T; P mit echter Maus |
| Grenze für neue Einträge, Desktop-Original bleibt bei voller Bubble liegen, übervolle und alte Daten laden vollständig | ✔ | T |
| Seiten bei hohem Kontrast, 150 und 200 % Skalierung und auf kleinen Bildschirmen | ✔ | T mit vorgegebenen Werten und Bildern; auf einem echten Bildschirm dieser Art ○ |

## 3. Aussehen

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Klar und Matt | ✔ | S, B |
| Spiegelung stehender Bubbles folgt dem Desktop: Start, Hintergrundbild, Auflösung, Aufwachen, Dateien auf dem Desktop | ✔ | T mit vorgegebenem Desktopbild und simulierten Windows-Meldungen; echter Wechsel und echter Ruhezustand nicht geprüft |
| Liquid Glass mit Stärke, bricht den echten Hintergrund | ✔ | S; Bildvergleich nur auf schwarzem Hintergrundbild möglich |
| Milchglas | ✔ | S |
| Farbe je Bubble oder für alle, Farbkreis, Sättigung, Helligkeit, Deckkraft, HEX | ✔ | S, B |
| Pipette | ○ | Knopf geprüft, Farbaufnahme vom Bildschirm nicht |
| Akzentfarbe, Hell, Dunkel, wie Windows, eigene Farbe und Deckkraft je Modus | ✔ | S, B |
| Umschalten, wenn Windows zwischen Hell und Dunkel wechselt | ○ | Windows-Einstellung nicht angefasst |

## 4. Einträge

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| `.lnk`, `.url`, Programme, Dateien, Ordner, Webadressen, Store-Apps | ✔ | S, T |
| Verknüpfungen lesen (Ziel, Argumente, Ordner) | ✔ | P: alle Startmenü-Einträge des Test-PCs, 0 Abweichungen |
| Auswahl „Installierte App“ mit Suche | ✔ | S; P: gleiche Apps wie im Original |
| Dateien oder Ordner über das Windows-Auswahlfenster hinzufügen | ○ | Fenster nicht bedient |
| Webadresse hinzufügen, falsche Adresse ablehnen | ✔ | S |
| Starten mit Argumenten und Arbeitsordner | ✔ | S (Testprogramm) |
| Starten von Store-Apps und Programmen mit Adminabfrage | ○ | |
| Hineinziehen, herausziehen auf den Desktop, in eine andere Bubble ziehen | ✔ | S über die echten Ziehen-Schnittstellen; mit echter Maus ○ |
| Defekte Einträge erkennen und löschen | ✔ | S |

## 5. Verknüpfungen sicher aufbewahren

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Übernahme: erst kopieren und prüfen, dann speichern, dann Original entfernen | ✔ | T, S |
| Fehler, gesperrte oder geänderte Originale lassen alles, wie es war | ✔ | T, S |
| Fortsetzen nach Abbruch mitten in der Übernahme | ✔ | T |
| Rückgabe auf den Desktop, nie überschreiben | ✔ | T, S |
| Beim Beenden zurücklegen, beim Start wieder abholen, Position merken | ✔ | T; P: am echten Desktop, ausgelöst durch den Installer |
| Andere Desktop-Symbole behalten beim Beenden und beim Update ihren Platz | ○ | Reihenfolge der Züge und Merkdatei T; echtes Update P: 34 von 34 Symbolen am selben Platz. Dabei verschob Explorer keines, das Zurückschieben selbst ist deshalb am echten Desktop ungeprüft; im Original nicht vorhanden △ |
| Neu angelegte Verknüpfungen von Updates wieder einsammeln | ✔ | S |
| Doppelte vom öffentlichen Desktop entfernen | ○ | Löschbefehl geprüft (T), auch mit Sonderzeichen im Namen; die Adminabfrage selbst nicht |
| Kopiermodus (Original bleibt liegen) | ✔ | T |

## 6. Verwaltung

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Bubble-Leiste, Neu, Umbenennen, Entfernen, Reiter | ✔ | V; anderer Aufbau als im Original △ |
| Bubble-Leiste ziehen, Stift und F2 zum Umbenennen in der Leiste | ✔ | V; im Original nicht vorhanden △ |
| Wechsel zwischen Bubble, Ordner und Fenster ohne Zucken der Regler | ✔ | V (Bildvergleich jedes Bildes mit dem Endbild) |
| Bubble, Ordner und Fenster live auf dem eigenen Hintergrundbild | ✔ | V; P: echtes Hintergrundbild über Windows geholt. Diashow, einfarbiger Hintergrund und Bild über mehrere Bildschirme ○; im Original nicht vorhanden △ |
| Bubble und Ordner verbinden und trennen | ✔ | T, V; im Original nicht vorhanden △ |
| Strg+N legt eine Bubble an | ✔ | S |
| Tabulatortaste, Umschalt+Tab, Enter, Leertaste, Pfeiltasten in Auswahlen | ✔ | V; Reihenfolge von oben nach unten △ |
| Regler, Schalter und Farbwahl | ✔ | V; Knöpfe unter „Start & Desktop“ und „Daten“ nur auf Vorhandensein |
| Deutsch und Englisch, sofort umschaltbar | ✔ | V |
| Messleiste für CPU, RAM und Zeit | ✔ | V |
| Sicherung exportieren und importieren (`.bubbles`, ältere `.json`), Grenzen, Schutz vor manipulierten Archiven | ✔ | T, S; Windows-Auswahlfenster ○ |
| Verknüpfungen zurücklegen, neu verbinden, Diagnosebericht | ✔ | S |
| Programmordner und Datenordner öffnen | ○ | |
| Auswahl von Farbmodus und Glas | △ | alle Werte nebeneinander statt in einer Liste zum Aufklappen |

## 7. Infobereich

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Symbol, Linksklick öffnet die Verwaltung | ✔ | S (Menü) |
| Menü mit Versionszeile, Buchstabenbewegung, Einträgen, Beenden | ✔ | S, B |
| Suche nach Updates | ○ | Ablauf mit nachgestellter Antwort geprüft, keine echte Anfrage |

## 8. Start, Daten, Betrieb

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Gleiche `groups.json` (Schema 6) und `.bak`, Umstellung älterer Fassungen | ✔ | T: Kopie einer echten Konfiguration wird bytegleich zurückgeschrieben |
| Defekte Konfiguration wird aus der Sicherung geholt | ✔ | T |
| Portable Version, `--data-dir`, Ausweichen bei schreibgeschütztem Ordner | ✔ | T, S |
| Schalter `--background`, `--portable`, `--smoke-test`, `--appearance-only`, `--design-preview`, `--measure-idle`, `--launch-probe` | ✔ | P, S |
| Endcodes 0 bis 4 | ✔ | P; dabei Fehler beim Beenden gefunden und behoben |
| Nur eine Instanz, zweiter Start öffnet die Verwaltung | ✔ | P |
| Sauber beenden, wenn der Installer es verlangt | ✔ | P |
| Mit Windows starten | ✔ | T; P: echter Neustart des PCs. Ein- und Ausschalten in den Einstellungen dabei nicht bedient |
| Abmelden von Windows | △ | legt die Verknüpfungen erst beim endgültigen Abmelden zurück; P: echtes Herunterfahren, danach alle wieder in ihren Bubbles |
| Diagnosebericht | △ | nennt „Rust …“ statt .NET, Wert für .NET-Speicher ist 0 |
| Installer | ✔ | P: Testordner (Installieren, Update auch von der C#-Version, Entfernen) und echtes Update ohne Fenster; sichtbare Seiten ○ |

## 9. Bildschirmleser (Windows-Bedienungshilfen)

| Funktion | Stand | Beleg / Anmerkung |
|---|---|---|
| Verwaltung: Namen, Hinweise, Werte, Reihenfolge | ✔ | S über die Windows-Schnittstelle |
| Farbauswahl, Eingabefenster, Menüs, Infobereich-Menü, Miniatur, offener Ordner | ✔ | S über die Windows-Schnittstelle; Namen aus dem Quelltext des Originals |
| Bedienen: drücken, einstellen, auswählen, aufklappen, Text setzen | ✔ | S |
| Meldung, wenn die Auswahl wandert | ✔ | P: gleiche Meldungen wie im Original |
| Installierte Apps auswählen | ○ | gemeldet werden nur die gerade sichtbaren Zeilen |
| Buchstabenweises Mitlesen in Textfeldern | △ | der ganze Text wird gemeldet, die Schreibmarke nicht |
| Mit einem echten Vorleseprogramm | ○ | nicht ausprobiert |

Ganz fehlt nichts mehr.
