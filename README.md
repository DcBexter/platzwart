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

Platzwart ist in Rust geschrieben und arbeitet auf vielen Prozessorkernen zugleich. Gemessen auf einem Ryzen 9 9950X3D mit zwei gewöhnlichen SATA-SSDs (Samsung 860 EVO), Ordner für Ordner gelesen und ohne Administratorrechte:

| Laufwerk | Erstes Einlesen | Erneutes Einlesen |
|---|---|---|
| 620.000 Dateien, 930 GB | 2,2 s | 0,3 s |
| 3,1 Millionen Dateien, 700 GB | 17 s | 4 bis 9 s |

Beim erneuten Einlesen war Platzwart damit schneller als WizTree, WinDirStat, TreeSize Free und SpaceSniffer: [zum Vergleich](BENCHMARKS.md).

- **Der passende Weg für jedes Laufwerk:** Mit Administratorrechten liest das Programm ganze NTFS-Laufwerke auf NVMe-SSDs und Festplatten direkt aus der Dateitabelle. Andere SSDs liest es Ordner für Ordner, das war in unseren Messungen schneller. Festplatten haben wir nicht gemessen.
- **Suchen ohne Warten:** Ein Name ist unter 2,4 Millionen Dateien in etwa einer Hundertstelsekunde gefunden.
- **Immer bedienbar:** Das Fenster reagiert auch, während Duplikate gesucht oder Dateien gelöscht werden.

Wie schnell es bei Ihnen geht, hängt von Laufwerk, Prozessor und Virenscanner ab. Die gebrauchte Zeit steht nach dem Einlesen rechts oben im Fenster.

## Herunterladen

- **Windows 10/11:** [Platzwart-Setup.exe](../../releases/latest/download/Platzwart-Setup.exe) herunterladen, starten und auf **Installieren** klicken. Beim ersten Mal fragt das Setup, ob nur für Sie oder für alle Benutzer dieses Computers. Danach liegt das Programm auf dem Desktop und im Startmenü. Warnt Windows vorher: „Weitere Informationen“ → „Trotzdem ausführen“.
- **Windows ohne Installation:** [Platzwart.exe](../../releases/latest/download/Platzwart.exe) herunterladen und starten.
- **Ubuntu ab 22.04, Debian ab 12:** [Platzwart-Linux-amd64.deb](../../releases/latest/download/Platzwart-Linux-amd64.deb) herunterladen und mit `sudo apt install ./Platzwart-Linux-amd64.deb` installieren.
- **Fedora, openSUSE, dazu Red Hat, AlmaLinux und Rocky Linux ab 9:** [Platzwart-Linux-x86_64.rpm](../../releases/latest/download/Platzwart-Linux-x86_64.rpm) herunterladen und mit `sudo dnf install ./Platzwart-Linux-x86_64.rpm` installieren, in openSUSE mit `sudo zypper install --allow-unsigned-rpm ./Platzwart-Linux-x86_64.rpm`.
- **Nur fürs Windows-Terminal:** [platzwart-cli.exe](../../releases/latest/download/platzwart-cli.exe) herunterladen und dort starten.
- **Anderes Linux:** [Platzwart-Linux-x86_64.tar.gz](../../releases/latest/download/Platzwart-Linux-x86_64.tar.gz) entpacken und `bin/platzwart --window` starten.

## So geht’s

1. Laufwerk oder Ordner wählen. Das geht auch mit einem Rechtsklick im Explorer: **Speicherplatz mit Platzwart anzeigen**, in Windows 11 unter „Weitere Optionen anzeigen“. Bei ganzen NTFS-Laufwerken fragt Windows nach Administratorrechten: Damit findet das Programm auch, was in gesperrten Ordnern liegt.
2. In der Liste oder auf der Kachelkarte nachsehen, was viel Platz belegt. Jede Kachel ist eine Datei, ihre Größe der belegte Platz, ihre Farbe der Dateityp.
3. Was Sie nicht mehr brauchen, anklicken und mit **Papierkorb** (Entf) oder **Löschen** (Umschalt+Entf) entfernen. Das lässt sich unten im Fenster abbrechen, was schon gelöscht ist, bleibt gelöscht.
4. Doch noch gebraucht? **Rückgängig** (Strg+Z) holt zurück, was zuletzt in den Papierkorb kam, auch mehrmals hintereinander. Nach dem Beenden des Programms geht das nur noch im Papierkorb selbst.

## Im Terminal

Die Terminal-Version liest mit demselben Kern wie das Fenster ein und braucht keinen Desktop, läuft also auch über SSH. Sie ist im Windows-Installer und in den Linux-Paketen enthalten.

```
platzwart               # Laufwerk wählen
platzwart D:\Fotos      # Ordner gleich einlesen
platzwart -l D:\Fotos   # nur eine kurze Liste ausgeben
platzwart -lf -n 50 D:\ # die 50 größten Dateien
platzwart -d D:\Fotos   # doppelte Dateien finden
platzwart update        # neueste Version installieren
```

- Nach dem Installieren ein neues Terminal öffnen. Wer von 0.5.1 oder früher kommt, führt einmal `Platzwart-Setup.exe` aus, ein Update allein richtet den Befehl nicht ein.
- Aus einem Linux-Terminal öffnet `platzwart --window` das Fenster.
- Wird die Ausgabe umgeleitet, kommt immer die Liste, ohne Farben und Balken. Mit `-f` oder `-d` braucht sie ein Laufwerk oder einen Ordner.
- Gesperrte Ordner liest sie in Windows nur in einem Terminal, das als Administrator läuft. Selbst danach fragen kann sie nicht.
- **Duplikate** zeigt die Taste `u`. `a` markiert alle bis auf die neueste Datei, die Leertaste einzelne.
- **Löschen:** Entf verschiebt in den Papierkorb, Umschalt+Entf löscht endgültig. Beides fragt vorher nach. Kommt die Umschalttaste im Terminal nicht an, geht auch ein großes `D`.
- **Öffnen:** `o` öffnet eine Datei, `e` zeigt sie im Dateimanager, `c` kopiert ihren Pfad. Bei den Laufwerken lässt sich mit `g` ein Ordner eintippen.
- **Alle Tasten** zeigt `?`. Dort lässt sich auch die Suche nach Updates abschalten, sofort suchen und installieren.
- Die Kachelkarte gibt es nur im Fenster.
- Gibt es eine neue Version, sagt sie Bescheid. Ein Update erneuert immer beide Programme, wenn sie im selben Ordner liegen, egal von welchem es ausgeht.

## Gut zu wissen

- **Dateien** listet die größten Dateien auf und sucht nach Namen, auch mit `*` und `?`.
- **Duplikate** vergleicht den Inhalt, nicht nur Name und Größe. Im Fenster durchsucht es nur den Ordner, der unter **Ordner** angeklickt ist, sonst alles. Was gilt, steht auf dem Knopf. **Markieren** wählt im Fenster alle bis auf die neueste oder älteste Datei aus, oder alle in einem Ordner, von denen es anderswo noch eine Kopie gibt. Bliebe von einer gefundenen Gruppe keine Datei übrig, warnt das Programm vor dem Löschen und fragt nach, auch wenn die Nachfrage beim Papierkorb abgeschaltet ist. Das gilt in jeder Ansicht und für ganze Ordner, so lange, bis Sie alles neu einlesen. Dateien, die ein anderes Programm umbenannt oder geändert hat, gehören nach dem Einlesen ihres Ordners erst mit einer neuen Suche wieder dazu. Hat sich eine gefundene Datei oder die Kopie, die bleiben soll, seit dem Einlesen geändert, wird sie nicht gelöscht, auch nicht mit ihrem Ordner.
- Systemordner und ganze Laufwerke lassen sich nicht aus Versehen löschen.
- Ordner, die nicht lesbar waren, fehlen in der Summe. Wie viele es sind, steht oben im Fenster und unter der Liste im Terminal. Bei ganzen Laufwerken nennt das Fenster statt der Anzahl die Größe, sobald mehr als ein Hundertstel fehlt.
- **Datenschutz:** Alles bleibt auf dem eigenen Computer. Ins Internet geht das Programm nur zu GitHub: beim Start, um nach Updates zu suchen (nach einer gelungenen Suche erst nach sechs Stunden wieder), und wenn Sie Updates oder Neuerungen laden. GitHub sieht dabei die IP-Adresse und die Programmversion. Die Suche lässt sich unter **Hilfe → Über** abschalten, im Terminal mit der Taste `?`. Der Schalter gilt für beide. Außerdem geht es mit der Umgebungsvariable `PLATZWART_NO_UPDATE_CHECK=1`.
- **Entfernen:** in Windows unter **Einstellungen → Apps**, in Ubuntu und Debian mit `sudo apt remove platzwart`, in Fedora und Red Hat mit `sudo dnf remove platzwart`, in openSUSE mit `sudo zypper remove platzwart`, sonst die Programmdatei löschen. Die Einstellungen bleiben erhalten, sie liegen in `%APPDATA%\Platzwart`, unter Linux in `~/.config/platzwart`.

## Einblicke

<table>
<tr>
<td width="50%" align="center"><img src="packaging/bildschirm.png" alt="Ordnerliste, Dateitypen und bunte Kachelkarte eines Ordners mit 84 GB"><br><b>Kachelkarte</b><br>Große Brocken fallen sofort auf, auch wenn sie tief in Unterordnern stecken.</td>
<td width="50%" align="center"><img src="packaging/duplikate.png" alt="Gefundene Duplikate in Gruppen, mit Ordner, Größe und Datum jeder Datei"><br><b>Duplikate</b><br>Zeigt, was doppelt da ist und wie viel Platz es zurückbringt. Zwei Klicks markieren alles bis auf die neueste Datei.</td>
</tr>
<tr>
<td colspan="2" align="center"><img src="packaging/terminal.png" alt="Ordner eines Verzeichnisses mit 86 GB im Terminal, nach Größe sortiert und mit Balken"><br><b>Terminal</b><br>Dieselbe Übersicht ohne Fenster, mit den Pfeiltasten durch alle Ordner, auch über SSH.</td>
</tr>
</table>

---

[MIT-Lizenz](LICENSE) · [Lizenzen der Bibliotheken](../../releases/latest/download/LIZENZEN.txt) · [Fehler melden](../../issues) · [Sicherheitslücke melden](SECURITY.md) · [Mitentwickeln](CONTRIBUTING.md) · [Weitere Programme](https://dcbexter.github.io)
