# Vergleich mit anderen Programmen

Wie lange dauert es, ein ganzes Laufwerk einzulesen? Gemessen am 23. und 24. Dezember 2026, jeweils der Median in Sekunden, weniger ist besser. Gemessen haben wir selbst, mit [tools/benchmark.ps1](tools/benchmark.ps1) lässt es sich nachprüfen.

## Ohne Administratorrechte

Alle Programme lesen Ordner für Ordner. Windows hat die Ordner schon im Arbeitsspeicher (erneutes Einlesen).

| Programm mit Fenster | 620.000 Dateien | 3,1 Millionen Dateien |
|---|---:|---:|
| **Platzwart** | **0,6** | **5,4** |
| WizTree 4.35 | 1,1 | 8,6 |
| WinDirStat 2.9.3 | 1,4 | 18 |
| TreeSize Free 4.8.1 | 3,2 | 20 |
| SpaceSniffer 2.2 | 11 | 67 |

| Ohne Fenster | 620.000 Dateien | 3,1 Millionen Dateien |
|---|---:|---:|
| **Platzwart** | **0,3** | **4,7** |
| dua 3.1.1 | 0,3 | 6,5 |
| gdu 6.0.0 | 0,7 | 6,6 |
| dust 1.2.8 | 7,9 | 58 |

An zwei Stellen ist der Abstand klein, die Spannen der einzelnen Läufe überschneiden sich: Bei 620.000 Dateien ist dua gleich schnell. Bei 3,1 Millionen Dateien brauchte WizTree 5,8 bis 8,7 Sekunden, Platzwart mit Fenster 4,8 bis 5,9.

## Mit Administratorrechten

Hier dürfen die Programme die Dateitabelle (MFT) des Laufwerks lesen. Platzwart nutzt sie nur bei NVMe-SSDs und Festplatten. Die beiden SATA-SSDs hier liest es auch mit Administratorrechten Ordner für Ordner, und die hat Windows schon im Arbeitsspeicher.

| Programm | 620.000 Dateien | 3,1 Millionen Dateien |
|---|---:|---:|
| **Platzwart** | **0,5** | **4,8** |
| TreeSize Free 4.8.1 | 4,0 | 21 |
| WizTree 4.35 | 4,9 | 66 |
| WinDirStat 2.9.3 | 5,6 | 68 |

Platzwart wurde für diese Tabelle später und allein gemessen, nicht im Wechsel mit den anderen. Auf dem größeren Laufwerk lagen da rund 3,2 Millionen Dateien.

Bis Version 0.5.1 las auch Platzwart hier die Tabelle, jedes Mal frisch vom Laufwerk, und brauchte 2,1 und 16 Sekunden (gemessen mit 0.2.1). Sie ist 1,6 GB groß beim kleineren Laufwerk und 20 GB beim größeren. 20 GB sind ungewöhnlich viel, eine Dateitabelle wächst nur und wird nach dem Löschen nicht kleiner. Auch WizTree und WinDirStat waren beim erneuten Einlesen Ordner für Ordner schneller als mit der Dateitabelle.

## So wurde gemessen

- **Rechner:** Ryzen 9 9950X3D, 64 GB RAM, Windows 11 Pro, Defender eingeschaltet, zwei SATA-SSDs Samsung 860 EVO 1 TB mit NTFS.
- **Platzwart** 0.2.1 ohne Administratorrechte. Mit Administratorrechten der Stand nach 0.5.1, ab dem der Typ des Laufwerks den Leseweg bestimmt. Seitdem zählen Dateien mit mehreren Namen auch beim Lesen der Ordner nur einmal, das kostet keine messbare Zeit.
- **Läufe:** ein Durchgang zum Aufwärmen, dann fünf Läufe, bei Programmen über 10 Sekunden drei. Die Programme wechseln sich ab.
- **Störungen:** Jeder Lauf wartet, bis der Rechner ruht. Rechnete nebenher etwas anderes, zählt der Lauf nicht und wird wiederholt.
- **Anfang und Ende:** vom Start des Programms, der also mitzählt, bis das Ergebnis feststeht. WizTree und WinDirStat laufen mit ihren Exportbefehlen, das Schreiben der Datei zählt nicht mit. SpaceSniffer meldet das Ende in der Titelzeile. Bei TreeSize Free und Platzwart mit Fenster ist es der Moment, ab dem sie nicht mehr lesen und rechnen.

Nicht gemessen: das erste Einlesen nach dem Start des Rechners im Vergleich, Festplatten und Linux. Auf dem größeren Laufwerk wurde zwischen den Läufen gearbeitet, die Zahl der Dateien schwankte dort um etwa ein Prozent.
