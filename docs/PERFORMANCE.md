# Ressourcen und Messmethodik

DesktopBubbles verwendet keine dauerhafte Render-Schleife und kein regelmäßiges Hardware-/Shell-Polling. Seit 1.4.0 startet die Ressourcenmessung ausschließlich durch Tracking starten. Erst danach läuft ein Sekundentimer für den eigenen Prozess bei sichtbarer, nicht minimierter Verwaltung. Stoppen schaltet ihn ab, erneuter Start beginnt mit leerer Serie. Beim Schließen wird er freigegeben. Weitere Timer speichern nach Änderungen, bündeln Wiederherstellungsereignisse oder laufen nur während der Hover-Interaktion. Der Icon-STA wartet blockierend auf Arbeit.

Die nachfolgenden Werte sind lokale Momentaufnahmen und keine Zusage für andere PCs oder Spiele. Die abschließenden Rohberichte stehen unter `docs/results`.

## Version 26.12.04 · Messung vom 05.12.2026

Verglichen werden die Release-Builds 26.12.04 und 26.11.26 auf demselben PC (Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren), direkt nacheinander. Auf dem PC liefen nebenbei normale Programme, die Werte streuen deshalb etwas.

### Glas-Effekte vorher und nachher

Ein kleines Messprogramm ruft die Glas-Routinen der App direkt auf, mit gleichen künstlichen Bildern für beide Versionen. Jede Zeile ist der Median aus 41 Wiederholungen (Bewegung 9, Milchglas 7). Je Version gab es 5 abwechselnde Läufe; die Tabelle zeigt den Median dieser 5 Läufe.

| Messung | 26.11.26 | 26.12.04 | Änderung |
| --- | ---: | ---: | ---: |
| Milchglas-Weichzeichner, Ordner 1050 × 750 | 109,5 ms | 13,1 ms | −88 % |
| Liquid Glass, 60 Bewegungsbilder (Ordner wächst 300 → 1050 px) | 87,7 ms | 65,3 ms | −26 % |
| Liquid Glass, ein Bewegungsbild 600 × 430 | 1,25 ms | 0,69 ms | −45 % |
| Liquid Glass, ruhender Ordner 1050 × 750 | 12,2 ms | 10,1 ms | −17 % |
| Liquid Glass, Hintergrund vorbereiten 1400 × 1000 | 17,9 ms | 14,0 ms | −22 % |
| Liquid Glass, Hintergrund vorbereiten Miniatur 186 × 186 | 1,39 ms | 1,68 ms | +21 % |

Der Milchglas-Ordner öffnet damit spürbar schneller; vorher dauerte allein der Weichzeichner so lange wie gut sechs Bilder bei 60 Hz. Die Miniatur-Vorbereitung ist minimal langsamer, liegt aber in beiden Versionen bei 1 bis 2 ms und damit im Rauschen. Rohdaten: `glass-bench-v26.12.04.txt`.

### Gesamte App nach Interaktionen

Windows-Test (`Test-Windows.ps1`) mit 194 Prüfungen, 60 Öffnungszyklen und zehnsekündiger Prozessmessung danach.

| Messgröße | 26.11.26 | 26.12.04 |
| --- | ---: | ---: |
| CPU alle Prozessoren / ein Prozessor | 0,1367 % / 2,1874 % | 0,0586 % / 0,9374 % |
| Working Set / Private Bytes | 287,98 / 206,63 MiB | 289,89 / 206,77 MiB |
| Managed Heap | 11,92 MiB | 10,91 MiB |
| Handles vor/nach Leerlaufmessung | 1111 / 1068 | 1109 / 1072 |
| Handles vor/nach 60 Öffnungszyklen | 956 / 955 | 997 / 950 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 227,49 / 295,40 ms | 236,75 / 462,14 ms |
| GPU und Gaming-Frametimes | Nicht gemessen | Nicht gemessen |

Beide Versionen liegen beim Speicher gleichauf; der CPU-Leerlauf ist in beiden sehr niedrig, der Unterschied liegt bei zehn Sekunden Messfenster im Rauschen. Die Zyklen öffnen einen normalen Ordner ohne Milchglas und ohne Liquid Glass, deshalb wirkt die Optimierung dort nicht.

Die Öffnungszeit ist seit 1.8.0 nicht mehr mit den älteren Werten (bis 1.7.0 etwa 45 bis 52 ms) vergleichbar; warum, steht im nächsten Abschnitt. Rohdaten: `windows-smoke-v26.12.04.json`, `windows-smoke-v26.11.26.json` und die zugehörigen `resources-…-after-interactions.json`.

### Öffnen eines Ordners, nachgemessen am 05.12.2026

Mit Zeitstempeln an jedem Schritt zwischen Klick und Start der Bewegung (nicht im Release enthalten) hat sich gezeigt: Die Zeit bis Dispatcher-Idle enthält **nicht** die federnde Bewegung selbst. Die läuft danach noch rund 600 ms über `CompositionTarget.Rendering`. Gemessen wird die Vorbereitung bis zum ersten Bewegungsbild. Seit 1.8.0 braucht die Bewegung ein zweites, durchsichtiges Fenster über dem Ordner. Typischer Ablauf vorher, in ms ab Klick:

| Schritt | Zeit |
| --- | ---: |
| Ordnerfenster anlegen, bis `Loaded` | 33–47 |
| Symbole einsetzen, Position berechnen, Glas-Schnappschuss | bis ≈ 50–65 |
| Bewegungsfenster neu anlegen und erstmals zeigen | +60–90 |
| Ordnerfenster fertig zeigen, DWM hat das erste Bild | bis ≈ 150–220 |

Ohne Animation dauert das Öffnen nur etwa 65–90 ms. Teuer war also das Anlegen des Bewegungsfensters bei jedem Klick.

**Änderung (unveröffentlicht):** Das Bewegungsfenster wird einmal im Leerlauf angelegt und danach wiederverwendet. Nach jeder Bewegung wird es versteckt, geleert und auf ein Pixel verkleinert. Höchstens zwei warten bereit, damit auch der Wechsel zwischen zwei Ordnern (einer faltet zu, der nächste öffnet) kein neues Fenster braucht. Gleicher PC, Windows-Test mit 198 Prüfungen, zwei Läufe:

| Messgröße | 26.12.04 | Unveröffentlicht |
| --- | ---: | ---: |
| Öffnen bis Dispatcher-Idle, Median / Maximum (60 Zyklen) | 236,75 / 462,14 ms | 166,0–168,4 / 219,4–233,3 ms |
| Klick bis erstes Bewegungsbild, Median aus 8 Öffnungen | ≈ 175 ms | ≈ 125 ms |
| Handles vor/nach 60 Öffnungszyklen | 997 / 950 | 1047–1057 / 1000 |

Die beiden wartenden Fenster kosten dauerhaft etwa 50 Handles und je ein unsichtbares 1 × 1-Pixel-Fenster. Sie wachsen nicht weiter, das prüft der Windows-Test. Der verbleibende Hauptanteil ist das Anlegen des Ordnerfensters selbst (≈ 35–45 ms) und das erste Zeichnen beider Fenster. Rohdaten: `windows-smoke-oeffnen-20261205.json` mit `…-diagnostics.json`.

## Version 1.4.1 nach Interaktionen · 24.10.2026

92 native Prüfungen und 60 Öffnungszyklen; Verwaltung und Raster danach geschlossen, Tracking aus. Zehnsekündige lokale Prozessmessung, Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU alle Prozessoren / ein Prozessor | 0,0293 % / 0,4680 % |
| Working Set / Private Bytes | 224,32 / 126,93 MiB |
| Managed Heap | 10,68 MiB |
| Handles vor/nach Leerlaufmessung | 1082 / 1082 |
| Handles vor/nach 60 Öffnungszyklen | 964 / 964 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 47,09 / 60,67 ms |

Diese Momentaufnahme dient der Einordnung dieses Testlaufs, nicht als Vergleichsmessung zwischen Versionen.
## Version 1.4.0 nach Interaktionen · 24.10.2026

Finale portable EXE nach 87 nativen Prüfungen und 60 Öffnungszyklen. Verwaltung geschlossen, Raster geschlossen; Tracking aus. 10,004 Sekunden, Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU alle Prozessoren / ein Prozessor | 0,0195 % / 0,3124 % |
| Working Set / Private Bytes | 207,50 / 107,55 MiB |
| Managed Heap | 10,13 MiB |
| Handles vor/nach Leerlaufmessung | 1047 / 1047 |
| Handles vor/nach 60 Öffnungszyklen | 929 / 929 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 45,39 / 70,12 ms |
| GPU / Gaming | Nicht gemessen |

Rohdaten: `resources-v1.4.0-after-interactions.json`, `windows-smoke-v1.4.0.json`. Kurztest, keine Zusage für andere PCs oder langfristige Leckfreiheit. Der separat gestartete Diagnosebericht ist unabhängig vom freiwilligen Tracking. Historische Werte folgen.

## Version 1.3.1 nach Interaktionen · 24.10.2026

Finale portable EXE nach 80 nativen Prüfungen und 60 Öffnungszyklen. Eigene Alpha-Ordnerfläche statt DWM-Backdrop. Verwaltung ausgeblendet, Raster geschlossen. 10,011 Sekunden, Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU alle Prozessoren / ein Prozessor | 0,0195 % / 0,3122 % |
| Working Set / Private Bytes | 225,10 / 120,40 MiB |
| Managed Heap | 10,25 MiB |
| Handles vor/nach Leerlaufmessung | 1076 / 1076 |
| Handles vor/nach 60 Öffnungszyklen | 956 / 956 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 40,83 / 59,53 ms |
| GPU / Gaming | Nicht gemessen |

Rohdaten: `resources-v1.3.1-after-interactions.json`, `windows-smoke-v1.3.1.json`. Öffnen ist hier teurer als in einigen früheren Kurzläufen; weder die Einblendanimation noch die physische Displaylatenz sind darin vollständig enthalten. Kein Langzeit-Lecknachweis. Die eigene Alpha-Darstellung zeichnet ereignisgesteuert und hat keinen permanenten Blur-/Screenshot-/Render-Timer. Historische Werte folgen.

## Version 1.3.0 nach Interaktionen · 24.10.2026

Finale portable EXE nach 74 nativen Prüfungen und 60 Öffnungszyklen. Verwaltung ausgeblendet, Raster geschlossen. 10,014 Sekunden, Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU alle Prozessoren / ein Prozessor | 0,0195 % / 0,3121 % |
| Working Set / Private Bytes | 218,34 / 117,10 MiB |
| Managed Heap | 7,12 MiB |
| Handles vor/nach Leerlaufmessung | 1083 / 1083 |
| Handles vor/nach 60 Öffnungszyklen | 963 / 963 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 22,73 / 35,40 ms |
| GPU / Gaming | Nicht gemessen |

Rohdaten: `resources-v1.3.0-after-interactions.json`, `windows-smoke-v1.3.0.json`. Kurztest, keine Langzeit- oder physische Displaylatenz-Zusage. Die folgenden Abschnitte dokumentieren ältere Messungen und die Methodik.

## Version 1.2.0 nach Interaktionen · 24.10.2026

Finale portable EXE, 65 native Prüfungen einschließlich Farbauswahl, Live-Leiste, Datei- und COM-Übergaben; zwei Desktop-Bubbles und 60 Öffnungszyklen. Verwaltung ausgeblendet, Raster geschlossen. Messfenster 10,011 Sekunden, Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU bezogen auf alle Prozessoren / einen Prozessor | 0,0195 % / 0,3122 % |
| Working Set / Private Bytes | 216,37 / 112,97 MiB |
| Managed Heap | 9,42 MiB |
| Handles vor/nach Leerlaufmessung | 1054 / 1054 |
| Handles vor/nach 60 Öffnungszyklen | 933 / 934 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 27,14 / 46,42 ms |
| GPU und Gaming-Frametimes | Nicht gemessen |

Rohdaten: `resources-v1.2.0-after-interactions.json`, `windows-smoke-v1.2.0.json`. Das ist ein aufgewärmter Kurztest, kein Kaltstart- oder Langzeit-Lecknachweis. Die nachfolgenden älteren Messungen bleiben historische Werte.

## Live-Leiste und Aussagekraft

Die Leiste zeigt nach ausdrücklichem Start ausschließlich den DesktopBubbles-Prozess. Stoppen hält die letzten Werte fest; erneuter Start verwirft alte Intervalle. Vor dem Start werden weder RAM noch CPU als aktuelle Messwerte angezeigt. CPU-Intervalle entstehen aus zusätzlicher `Process.TotalProcessorTime` geteilt durch monotone verstrichene Zeit und Zahl logischer Prozessoren. Angezeigt wird der nach Intervalldauer gewichtete Mittelwert der aktiven Messung, daneben aktueller Working Set in MiB. Die aktive Dauer schließt Pausen und ausgeblendete/minimierte Verwaltung aus; nach Wiederaufnahme beginnt eine neue Baseline. Die Kurve zeigt höchstens 90 letzte CPU-Intervalle mit automatischer Skalierung, keine feste 100-%-Achse.

„Schwankung ±… Prozentpunkte“ ist die zeitgewichtete Standardabweichung der beobachteten Intervalle. Sie ist weder Messfehler noch Konfidenzintervall oder Prozent-Genauigkeit. Mehr Laufzeit erfasst mehr Situationen; Genauigkeit steigt nicht zwangsläufig monoton. Scheduler, Timerauflösung, JIT/GC, App-Interaktion und die kleine Anzeige-Last beeinflussen Werte. Keine GPU- oder Gesamtsystemmessung. Die Anzeige unter zwei Sekunden warnt vor kurzer Messung.

## Version 1.1.0 nach Interaktionen · 24.10.2026

Abschließende portable EXE, zwei eigenständige Desktop-Bubbles, 60 Öffnungszyklen und native Speicher-/Launch-/Rückgabeprüfungen. Verwaltung ausgeblendet, Raster geschlossen. Messfenster 10,014 Sekunden, Windows 10.0.26300.0, .NET 8.0.32, 16 logische Prozessoren.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU bezogen auf alle Prozessoren / einen Prozessor | 0,0195 % / 0,3121 % |
| Working Set / Private Bytes | 223,54 / 152,90 MiB |
| Managed Heap | 6,01 MiB |
| Handles vor/nach Leerlaufmessung | 1074 / 1074 |
| Handles vor/nach 60 Öffnungszyklen | 955 / 956 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 28,41 / 35,42 ms |
| GPU und Gaming-Frametimes | Nicht gemessen |

Rohdaten: `resources-v1.1.0-after-interactions.json` und `windows-smoke-v1.1.0.json`. Der größere Windows-Test lädt auch die neue Speicherverwaltung. Ein zusätzlicher Handle im Kurztest ist kein Langzeit-Lecknachweis. Die folgenden älteren Messungen bleiben als historische Vergleichswerte erhalten; sie sind keine neuen Kaltstartwerte für 1.1.0.

## Portable Ausgabe nach Interaktionen, 23.10.2026

Windows 10.0.26300.0, x64, .NET 8.0.32, 16 logische Prozessoren. Zwei eingebettete Gruppen; nach 60 Öffnen-/Schließen-Zyklen, App-Liste und visuellen Prüfungen. Einstellungsfenster ausgeblendet, App-Raster geschlossen. Messfenster 10,012 Sekunden.

| Messgröße | Ergebnis |
| --- | ---: |
| CPU bezogen auf alle 16 logischen Prozessoren | 0,0293 % |
| CPU bezogen auf einen logischen Prozessor | 0,4682 % |
| Working Set | 210,5 MiB |
| Private Bytes | 114,3 MiB |
| Managed Heap, Momentaufnahme | 5,31 MiB |
| Handles vor/nach der Leerlaufmessung | 1047 / 1047 |
| Handles vor/nach 60 Öffnungszyklen | 911 / 919 |
| Öffnen bis Dispatcher-Idle, Median / Maximum | 24,20 / 41,61 ms |
| GPU, Gaming-Frametimes | Nicht gemessen |

Die WPF-/CLR-/Grafiklaufzeit dominiert den Working Set. Etwa 210 MiB nach dem umfangreichen Test sind **kein** extrem niedriger RAM-Wert. Im Zyklentest kamen acht Handles hinzu; frühere Läufe zeigten keine Differenz. Der Test begrenzt die kurzfristige Differenz, beweist aber keine langfristige Leckfreiheit. Der Icon-Cache ist begrenzt; Working Set und Managed Heap sind unterschiedliche Kennzahlen und dürfen nicht gleichgesetzt werden. Es wird kein künstliches Working-Set-Trimmen verwendet.

## Kaltstart ohne Einstellungsfenster

Dieselbe portable EXE, dieselben zwei gespeicherten Gruppen, kein geöffnetes Raster und kein erzeugtes Einstellungsfenster. Zwei Sekunden nach Start beginnt ein 15,014 Sekunden langes Messfenster.

| Messgröße | Ergebnis |
| --- | ---: |
| Zusätzliche Prozess-CPU-Zeit im Messfenster | 0 ms, innerhalb der Messauflösung |
| CPU bezogen auf alle Prozessoren / einen Prozessor | 0 % / 0 % |
| Working Set | 143,2 MiB |
| Private Bytes | 72,7 MiB |
| Managed Heap, Momentaufnahme | 3,92 MiB |
| Handles vorher / nachher | 867 / 867 |

Das Ergebnis zeigt einen ruhigen kurzen Leerlauf, keine garantierte dauerhafte 0-%-Auslastung. Die noch vorhandenen Laufzeit- und Grafik-Ressourcen gehören zum WPF-Grundbedarf. GPU und Frametimes wurden auch bei diesem Lauf nicht gemessen.

Die Öffnungszeit endet bei Dispatcher-Idle; sie misst weder eine physische Displaylatenz noch die vollständige Dauer der Einblendanimation. Die Tests enthalten explizite GCs für einen vergleichbaren Lebensdauer-Kurztest. Im normalen Leerlauf erzwingt die Anwendung keine GC-Zyklen.

## Selbst messen

1. Gewünschte Gruppen anlegen, Verwaltungsfenster öffnen.
2. Alle App-Raster schließen, **Zahnrad → Daten & Werkzeuge → Diagnosebericht speichern** drücken und zehn Sekunden keine weiteren Aktionen in DesktopBubbles ausführen. Bei sichtbarer Verwaltung enthält der Bericht auch die Last der Live-Leiste; für Vergleichbarkeit pausieren oder einen Hintergrundlauf verwenden.
3. Diagnose-JSON im angezeigten Datenordner prüfen.
4. Für einen Kaltstart bestehende Testdaten mit `--background --measure-idle --data-dir "..."` verwenden: zwei Sekunden Wartezeit, 15 Sekunden Messfenster, danach reguläres Beenden. Bei leerem Datenbestand öffnet die App die Verwaltung; für einen reinen Hintergrundlauf daher Gruppen vorher anlegen.

Der Diagnosebericht berechnet CPU aus der Differenz von `Process.TotalProcessorTime` und gemessener Wanduhrzeit, auf einen Kern und alle logischen Kerne normiert. RAM, Prozess-Handles sowie GDI-/USER-Objekte werden am Ende abgefragt. Im Hintergrund läuft kein Ressourcenmonitor. Kurzintervalle unterliegen Scheduler-, GC- und Timerauflösungseinflüssen; mehrere längere Messungen sind für belastbare Vergleiche nötig.

GPU-Verbrauch extern über Task-Manager beziehungsweise Windows Performance Recorder prüfen. Für Gaming wiederholbare Szenen mit identischen Einstellungen verwenden und mindestens Frametimes, 1%-Lows und 0,1%-Lows vergleichen; sowohl exklusive als auch randlose Darstellung testen. Hierzu wurden noch keine Messwerte erhoben. Auch ein CPU-Leerlauf nahe null beweist keine unveränderten Spiele-Frametimes.

## Optimierungsoptionen

- Verwaltung nach der Einrichtung schließen; dadurch endet auch die Live-Messung.
- Bei Bedarf die klare Tönung verwenden. Reduzierte Bewegung und hoher Kontrast werden berücksichtigt. Hintergrundweichzeichnung ist seit 1.3.0 eine Checkbox unter Zahnrad; Animationsdauer bleibt ohne UI-Regler.
- Gruppen und Icon-Cache bleiben klein; keine Apps oder Netzwerkdateien zum Zweck einer laufenden Statusprüfung abfragen.
- Für Probleme mit neuer Explorer-Struktur den Fenstermodus verwenden und die Einschränkung bei Win+D beachten.

Falls der gemessene WPF-Grundbedarf für den gewünschten Einsatz zu hoch ist, wäre ein späterer Wechsel der geschlossenen Kacheln auf reine Win32-/Direct2D-Fenster eine mögliche weitere Optimierung. Diese Ausgabe bleibt bewusst bei der tatsächlich implementierten und getesteten WPF-Technik.
