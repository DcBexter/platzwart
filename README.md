<h1><img src="packaging/logo.svg" alt="Platzwart" width="800"></h1>

[![Version](https://img.shields.io/github/v/release/DcBexter/platzwart?label=Version)](../../releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/DcBexter/platzwart/release.yml?branch=main&label=Build)](../../actions/workflows/release.yml)
[![Sicherheit](https://img.shields.io/github/actions/workflow/status/DcBexter/platzwart/github-code-scanning%2Fcodeql?label=Sicherheit)](../../actions/workflows/github-code-scanning/codeql)
[![Downloads](https://img.shields.io/github/downloads/DcBexter/platzwart/total?label=Downloads)](../../releases)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-unterst%C3%BCtzen-FF5E5B?logo=kofi&logoColor=white)](https://ko-fi.com/DcBexter)

**Zeigt, was auf dem Laufwerk so viel Platz braucht, und räumt es weg**

Für Windows, auf Deutsch und Englisch, kostenlos und ohne Anmeldung.

## Herunterladen

- **Windows 10/11:** [Platzwart-Setup.exe](../../releases/latest/download/Platzwart-Setup.exe) herunterladen, starten und auf **Installieren** klicken. Danach liegt das Programm auf dem Desktop und im Startmenü. Warnt Windows vorher: „Weitere Informationen“ → „Trotzdem ausführen“.
- **Ohne Installation:** [Platzwart.exe](../../releases/latest/download/Platzwart.exe) herunterladen und starten.

## So geht’s

1. Laufwerk oder Ordner wählen. Bei ganzen Laufwerken fragt Windows nach Administratorrechten: Damit liest das Programm die Dateitabelle direkt.
2. In der Liste oder auf der Kachelkarte anklicken, was weg soll. Jede Kachel ist eine Datei, ihre Größe der belegte Platz, ihre Farbe der Dateityp.
3. **Papierkorb** (Entf) oder **Löschen** (Umschalt+Entf) drücken.

## Gut zu wissen

- **Dateien** listet die größten Dateien auf und sucht nach Namen, auch mit `*` und `?`.
- **Duplikate** vergleicht den Inhalt, nicht nur Name und Größe.
- Windows-Ordner und ganze Laufwerke lassen sich nicht aus Versehen löschen.
- **Datenschutz:** Alles bleibt auf dem eigenen Computer. Ins Internet geht das Programm nur, um bei GitHub nach Updates zu suchen. Das lässt sich unter **Hilfe → Über** abschalten.
- **Entfernen:** in Windows unter **Einstellungen → Apps**, ohne Installation einfach die Programmdatei löschen. Die Einstellungen bleiben erhalten, sie liegen in `%APPDATA%\Platzwart`.

---

[MIT-Lizenz](LICENSE) · [Lizenzen der Bibliotheken](../../releases/latest/download/LIZENZEN.txt) · [Fehler melden](../../issues) · [Sicherheitslücke melden](SECURITY.md) · [Mitentwickeln](CONTRIBUTING.md)
