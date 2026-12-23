<h1 align="center"><img src="packaging/logo.svg" alt="Platzwart" width="800"></h1>

<p align="center">
<a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/DcBexter/platzwart?label=Version" alt="Version"></a>
<a href="../../actions/workflows/release.yml"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/platzwart/release.yml?branch=main&amp;label=Build" alt="Build"></a>
<a href="../../actions/workflows/github-code-scanning/codeql"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/platzwart/github-code-scanning%2Fcodeql?label=Sicherheit" alt="Sicherheit"></a>
<a href="../../releases"><img src="https://img.shields.io/github/downloads/DcBexter/platzwart/total?label=Downloads" alt="Downloads"></a>
<a href="https://ko-fi.com/DcBexter"><img src="https://img.shields.io/badge/Ko--fi-unterst%C3%BCtzen-FF5E5B?logo=kofi&amp;logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center"><b>Zeigt, welche Dateien und Ordner am meisten Platz belegen</b><br>
Für Windows und Linux, auf Deutsch und Englisch, kostenlos und ohne Anmeldung</p>

<p align="center"><img src="packaging/bildschirm.png" alt="Ordnerliste und Kachelkarte eines Laufwerks" width="800"></p>

Platzwart liest ein Laufwerk ein und zeigt als Liste und als Karte, was darauf wie viel Platz belegt. Was davon weg kann, entscheiden Sie: Das Programm löscht nichts von selbst und verwendet keine KI.

## Herunterladen

- **Windows 10/11:** [Platzwart-Setup.exe](../../releases/latest/download/Platzwart-Setup.exe) herunterladen, starten und auf **Installieren** klicken. Danach liegt das Programm auf dem Desktop und im Startmenü. Warnt Windows vorher: „Weitere Informationen“ → „Trotzdem ausführen“.
- **Windows ohne Installation:** [Platzwart.exe](../../releases/latest/download/Platzwart.exe) herunterladen und starten.
- **Ubuntu ab 22.04, Debian ab 12:** [Platzwart-Linux-amd64.deb](../../releases/latest/download/Platzwart-Linux-amd64.deb) herunterladen und mit `sudo apt install ./Platzwart-Linux-amd64.deb` installieren.
- **Fedora, openSUSE:** [Platzwart-Linux-x86_64.rpm](../../releases/latest/download/Platzwart-Linux-x86_64.rpm) herunterladen und mit `sudo dnf install ./Platzwart-Linux-x86_64.rpm` installieren, in openSUSE mit `sudo zypper install --allow-unsigned-rpm ./Platzwart-Linux-x86_64.rpm`.
- **Anderes Linux:** [Platzwart-Linux-x86_64.tar.gz](../../releases/latest/download/Platzwart-Linux-x86_64.tar.gz) entpacken und `bin/platzwart` starten.

## So geht’s

1. Laufwerk oder Ordner wählen. Bei ganzen Laufwerken fragt Windows nach Administratorrechten: Damit liest das Programm die Dateitabelle direkt.
2. In der Liste oder auf der Kachelkarte nachsehen, was viel Platz belegt. Jede Kachel ist eine Datei, ihre Größe der belegte Platz, ihre Farbe der Dateityp.
3. Was Sie nicht mehr brauchen, anklicken und mit **Papierkorb** (Entf) oder **Löschen** (Umschalt+Entf) entfernen.

## Gut zu wissen

- **Dateien** listet die größten Dateien auf und sucht nach Namen, auch mit `*` und `?`.
- **Duplikate** vergleicht den Inhalt, nicht nur Name und Größe.
- Systemordner und ganze Laufwerke lassen sich nicht aus Versehen löschen.
- **Datenschutz:** Alles bleibt auf dem eigenen Computer. Ins Internet geht das Programm nur, um bei GitHub nach Updates zu suchen. Das lässt sich unter **Hilfe → Über** abschalten.
- **Entfernen:** in Windows unter **Einstellungen → Apps**, in Ubuntu und Debian mit `sudo apt remove platzwart`, in Fedora mit `sudo dnf remove platzwart`, sonst die Programmdatei löschen. Die Einstellungen bleiben erhalten, sie liegen in `%APPDATA%\Platzwart`, unter Linux in `~/.config/platzwart`.

---

[MIT-Lizenz](LICENSE) · [Lizenzen der Bibliotheken](../../releases/latest/download/LIZENZEN.txt) · [Fehler melden](../../issues) · [Sicherheitslücke melden](SECURITY.md) · [Mitentwickeln](CONTRIBUTING.md)
