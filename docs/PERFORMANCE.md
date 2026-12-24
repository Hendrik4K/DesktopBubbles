# Leistung und Messmethodik

DesktopBubbles hat keine dauernde Zeichenschleife und fragt nichts regelmäßig ab. Die Messleiste misst nur den eigenen Prozess, und nur zwischen **Tracking starten** und **Stoppen**. Alle Werte hier sind lokale Momentaufnahmen und keine Zusage für andere PCs.

## Rust-Version gegen die bisherige C#-Version 26.12.05.3

Gleicher PC (Windows 11, 16 logische Prozessoren), gleiches Messskript, 4 Test-Bubbles, Startzeit als Median aus 5 Starts, gemessen im Dezember 2026. „Kern“ meint einen einzelnen Prozessorkern.

| Messung | C# | Rust | C#, Liquid Glass | Rust, Liquid Glass |
| --- | ---: | ---: | ---: | ---: |
| Arbeitsspeicher | 185,3 MiB | 44,9 MiB | 186,7 MiB | 45,7 MiB |
| Rechenzeit im Leerlauf | 0 % | 0 % | 0,284 % eines Kerns | 0 % |
| Startzeit | 708 ms | 101 ms | 705 ms | 100 ms |

| Weitere Werte | C# | Rust |
| --- | ---: | ---: |
| Verwaltung offen, Arbeitsspeicher | 208,7 MiB | 56,2 MiB |
| Ordner öffnen, Median | 134 ms | 28 ms |
| Programmdateien | 178,5 MB | 2,6 MB |

- Auf dem stärker belegten PC dauerte der Start der Rust-Version rund 130 bis 140 ms.
- Das Öffnen misst der Selbsttest der jeweiligen Version. Die Verfahren sind fast, aber nicht ganz gleich.
- Mit mehr Bubbles und Einträgen steigt der Speicherbedarf.
- Die Grafiklast ist nicht gemessen. Gezeichnet wird mit Direct2D ohne Grafikkarte.
