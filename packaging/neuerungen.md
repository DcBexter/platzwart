## Neu in 0.3.0

- **Platzwart im Terminal:** `platzwart-cli` liest genauso schnell ein wie das Fenster und läuft auch über SSH auf Servern ohne Desktop. Mit den Pfeiltasten geht es durch die Ordner, dazu gibt es die Suche, die größten Dateien und den Papierkorb.
- **Kurze Liste:** `platzwart-cli -l Ordner` gibt nur aus, was am meisten Platz belegt, und ist fertig.
- **Update für beide:** `platzwart-cli` sagt Bescheid, wenn es eine neue Version gibt, und installiert sie mit `platzwart-cli update`. Fenster und Terminal werden dabei zusammen erneuert.
- **Netzlaufwerke mit Administratorrechten:** Sie fehlten bisher in der Liste und lassen sich jetzt einlesen.
- **Update in Fedora behoben:** Neuere Fassungen von `rpm` lehnten das Paket ab. Klappt das Update auf diese Version deshalb nicht, das Paket einmal mit `sudo dnf install` installieren.
- `platzwart-cli` ist im Windows-Installer und in den Linux-Paketen enthalten, für Windows gibt es auch die einzelne Datei `platzwart-cli.exe`. Wer in Windows über **Update** von einer älteren Version kommt, führt dafür einmal Platzwart-Setup.exe aus.
