<h1 align="center"><img src="packaging/logo.png" alt="Platzwart" width="800"></h1>

<p align="center">
<a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/DcBexter/platzwart?label=Version" alt="Version"></a>
<a href="../../actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/platzwart/ci.yml?branch=main&amp;label=Build" alt="Build"></a>
<a href="../../actions/workflows/github-code-scanning/codeql"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/platzwart/github-code-scanning%2Fcodeql?label=Sicherheit" alt="Sicherheit"></a>
<a href="../../releases"><img src="https://img.shields.io/github/downloads/DcBexter/platzwart/total?label=Downloads" alt="Downloads"></a>
<a href="https://ko-fi.com/DcBexter"><img src="https://img.shields.io/badge/Ko--fi-unterst%C3%BCtzen-FF5E5B?logo=kofi&amp;logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center"><b>Zeigt in Sekunden, welche Dateien und Ordner am meisten Platz belegen</b><br>
Für Windows und Linux, auf Deutsch und Englisch, kostenlos und ohne Anmeldung</p>

Platzwart liest ein Laufwerk ein und zeigt als Liste und als Karte, was darauf wie viel Platz belegt. Was davon weg kann, entscheiden Sie: Das Programm löscht nichts von selbst und verwendet keine KI.

## Außerordentlich schnell

Platzwart ist in Rust geschrieben und nutzt alle Kerne des Prozessors. Gemessen auf einem Ryzen 9 9950X3D mit zwei gewöhnlichen SATA-SSDs (Samsung 860 EVO), Ordner für Ordner gelesen und ohne Administratorrechte:

| Laufwerk | Erstes Einlesen | Erneutes Einlesen |
|---|---|---|
| 620.000 Dateien, 930 GB | 2,2 s | 0,3 s |
| 3,1 Millionen Dateien, 700 GB | 17 s | 4 bis 9 s |

Beim erneuten Einlesen war Platzwart damit schneller als WizTree, WinDirStat, TreeSize Free und SpaceSniffer: [zum Vergleich](BENCHMARKS.md).

- **Dateitabelle statt Ordner:** Mit Administratorrechten liest das Programm bei NTFS-Laufwerken direkt die Dateitabelle. Wie lange das dauert, hängt von der Größe der Tabelle ab. In den Zahlen oben ist es nicht enthalten.
- **Suchen ohne Warten:** Ein Name ist unter 2,4 Millionen Dateien in etwa einer Hundertstelsekunde gefunden.
- **Immer bedienbar:** Das Fenster reagiert auch, während Duplikate gesucht oder Dateien gelöscht werden.

Wie schnell es bei Ihnen geht, hängt von Laufwerk, Prozessor und Virenscanner ab. Die gebrauchte Zeit steht nach dem Einlesen rechts oben im Fenster.

## Herunterladen

- **Windows 10/11:** [Platzwart-Setup.exe](../../releases/latest/download/Platzwart-Setup.exe) herunterladen, starten und auf **Installieren** klicken. Danach liegt das Programm auf dem Desktop und im Startmenü. Warnt Windows vorher: „Weitere Informationen“ → „Trotzdem ausführen“.
- **Windows ohne Installation:** [Platzwart.exe](../../releases/latest/download/Platzwart.exe) herunterladen und starten.
- **Ubuntu ab 22.04, Debian ab 12:** [Platzwart-Linux-amd64.deb](../../releases/latest/download/Platzwart-Linux-amd64.deb) herunterladen und mit `sudo apt install ./Platzwart-Linux-amd64.deb` installieren.
- **Fedora, openSUSE:** [Platzwart-Linux-x86_64.rpm](../../releases/latest/download/Platzwart-Linux-x86_64.rpm) herunterladen und mit `sudo dnf install ./Platzwart-Linux-x86_64.rpm` installieren, in openSUSE mit `sudo zypper install --allow-unsigned-rpm ./Platzwart-Linux-x86_64.rpm`.
- **Nur fürs Windows-Terminal:** [platzwart-cli.exe](../../releases/latest/download/platzwart-cli.exe) herunterladen und dort starten.
- **Anderes Linux:** [Platzwart-Linux-x86_64.tar.gz](../../releases/latest/download/Platzwart-Linux-x86_64.tar.gz) entpacken und `bin/platzwart` starten.

## So geht’s

1. Laufwerk oder Ordner wählen. Bei ganzen Laufwerken fragt Windows nach Administratorrechten: Damit liest das Programm die Dateitabelle direkt.
2. In der Liste oder auf der Kachelkarte nachsehen, was viel Platz belegt. Jede Kachel ist eine Datei, ihre Größe der belegte Platz, ihre Farbe der Dateityp.
3. Was Sie nicht mehr brauchen, anklicken und mit **Papierkorb** (Entf) oder **Löschen** (Umschalt+Entf) entfernen. Das lässt sich unten im Fenster abbrechen, was schon gelöscht ist, bleibt gelöscht.

## Im Terminal

`platzwart-cli` liest mit demselben Kern wie das Fenster ein und braucht keinen Desktop, läuft also auch über SSH. Es ist im Windows-Installer und in den Linux-Paketen enthalten. In Windows danach ein neues Terminal öffnen.

```
platzwart-cli               # Laufwerk wählen
platzwart-cli D:\Fotos      # Ordner gleich einlesen
platzwart-cli -l D:\Fotos   # nur eine kurze Liste ausgeben
platzwart-cli -lf -n 50 D:\ # die 50 größten Dateien
platzwart-cli update        # neueste Version installieren
```

```
╭ Platzwart D:\ ───────────────────────────────────── 620.000 Dateien · 930,0 GB · 2,2 s ╮
│ ▸ Spiele\                    412,0 GB ██████████▋░░░░░░░░░░░░░  44,3 %                  │
│   Videos\                    231,0 GB ██████░░░░░░░░░░░░░░░░░░  24,8 %                  │
│   Backup.zip                 118,0 GB ███░░░░░░░░░░░░░░░░░░░░░  12,7 %                  │
╰ ↑↓←→ bewegen  / suchen  f Dateien  r neu  Entf Papierkorb  q Ende ─────────────── 1/14 ╯
```

- Wird die Ausgabe umgeleitet, kommt immer die Liste, ohne Farben und Balken.
- Die Dateitabelle liest es in Windows nur in einem Terminal, das als Administrator läuft. Selbst danach fragen kann es nicht.
- Duplikate, Kachelkarte und endgültiges Löschen gibt es nur im Fenster.
- Gibt es eine neue Version, sagt es Bescheid. Ein Update erneuert immer beide Programme, wenn sie im selben Ordner liegen, egal von welchem es ausgeht.

## Gut zu wissen

- **Dateien** listet die größten Dateien auf und sucht nach Namen, auch mit `*` und `?`.
- **Duplikate** vergleicht den Inhalt, nicht nur Name und Größe.
- Systemordner und ganze Laufwerke lassen sich nicht aus Versehen löschen.
- **Datenschutz:** Alles bleibt auf dem eigenen Computer. Ins Internet geht das Programm nur, um bei GitHub nach Updates zu suchen. Das lässt sich unter **Hilfe → Über** abschalten, das gilt auch für `platzwart-cli`. Ohne Fenster geht es mit der Umgebungsvariable `PLATZWART_NO_UPDATE_CHECK=1`.
- **Entfernen:** in Windows unter **Einstellungen → Apps**, in Ubuntu und Debian mit `sudo apt remove platzwart`, in Fedora mit `sudo dnf remove platzwart`, sonst die Programmdatei löschen. Die Einstellungen bleiben erhalten, sie liegen in `%APPDATA%\Platzwart`, unter Linux in `~/.config/platzwart`.

## Einblicke

<table>
<tr>
<td width="50%" align="center"><img src="packaging/bildschirm.png" alt="Ordnerliste, Dateitypen und bunte Kachelkarte eines Ordners mit 85 GB"><br><b>Kachelkarte</b><br>Große Brocken fallen sofort auf, auch wenn sie tief in Unterordnern stecken.</td>
<td width="50%" align="center"><img src="packaging/duplikate.png" alt="Gefundene Duplikate in Gruppen, alle bis auf die neueste Datei sind markiert"><br><b>Duplikate</b><br>Zeigt, was doppelt da ist und wie viel Platz es zurückbringt. Ein Klick markiert alles bis auf die neueste Datei.</td>
</tr>
<tr>
<td width="50%" align="center"><img src="packaging/dateien.png" alt="Liste der größten Dateien mit Ordner, Größe und Datum"><br><b>Größte Dateien</b><br>Die größten Dateien stehen oben, egal in welchem Ordner sie liegen.</td>
<td width="50%" align="center"><img src="packaging/dateitypen.png" alt="Kachelkarte im hellen Aussehen, nur die mp4-Dateien sind farbig"><br><b>Dateitypen</b><br>Ein Klick auf einen Typ, und auf der Karte leuchten nur noch diese Dateien.</td>
</tr>
</table>

---

[MIT-Lizenz](LICENSE) · [Lizenzen der Bibliotheken](../../releases/latest/download/LIZENZEN.txt) · [Fehler melden](../../issues) · [Sicherheitslücke melden](SECURITY.md) · [Mitentwickeln](CONTRIBUTING.md) · [Weitere Programme](https://dcbexter.github.io)
