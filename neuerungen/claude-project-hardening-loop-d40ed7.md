## Neu

- **Laufwerke sofort da:** Die Laufwerke am Computer erscheinen sofort, auch wenn ein Netzlaufwerk ausgeschaltet ist. Netzlaufwerke kommen einzeln dazu, sobald sie antworten.
- **Sicheres Löschen:** Führt ein Ordner seit dem Einlesen woandershin, wird dort nichts gelöscht. Die Ordner anderer Menschen in `C:\Users` und deren `AppData` bleiben stehen, auch wenn ein anderes Konto die Administratorrechte bestätigt hat. Unter Linux gilt das mit `sudo` für `/home`, und Ordner, in denen ein Laufwerk eingehängt ist, bleiben immer stehen. Liegt eine Datei in einem Ordner, dessen Name mit einem Punkt oder Leerzeichen endet, kommt nicht mehr die gleichnamige Datei aus dem Nachbarordner in den Papierkorb.
- **Nach dem Löschen:** Wird der eingelesene Ordner selbst gelöscht, erscheint wieder die Auswahl der Laufwerke. Lassen sich mehrere Ordner nur zum Teil löschen, wird jeder davon neu eingelesen.
- **Verständliche Fehler:** Es steht da, wenn ein anderes Programm eine Datei benutzt, ein Netzlaufwerk nicht erreichbar ist, es irgendwo keinen Papierkorb gibt oder jemand eine Datei statt eines Ordners angibt. Im Terminal steht der Grund jetzt vor dem Pfad und ist auch in schmalen Fenstern zu sehen.
- **Lange Pfade:** Im Fenster verdrängen sie Größe, Anzahl und Karte nicht mehr. Die Frage vor dem Löschen zeigt dort immer den ganzen Namen und kürzt den Pfad vorn.
- **Große Auswahl:** Viele ausgewählte Einträge bremsen das Fenster viel weniger.
- **Blasse Schrift:** Im dunklen Design ist sie auch in ausgewählten Zeilen gut lesbar.
- **Suche nach Updates:** `PLATZWART_NO_UPDATE_CHECK=1` schaltet sie jetzt auch im Fenster ab.

## New

- **Drives at once:** The drives at this computer appear at once, even when a network drive is switched off. Network drives are added one by one as soon as they answer.
- **Safe deleting:** If a folder leads somewhere else since it was read, nothing is deleted there. Other people's folders in `C:\Users` and their `AppData` stay, even when another account confirmed the administrator rights. On Linux the same goes for `/home` with `sudo`, and folders in which a drive is mounted always stay. If a file lies in a folder whose name ends with a dot or a space, the file of the same name in the folder next to it no longer goes to the recycle bin instead.
- **After deleting:** When the folder that was read is itself deleted, the choice of drives appears again. When several folders can only be deleted in part, each of them is read again.
- **Clear errors:** You are told when another program is using a file, when a network drive cannot be reached, when there is no recycle bin in a place and when you name a file instead of a folder. In the terminal the reason now comes before the path and can be seen in narrow windows too.
- **Long paths:** In the window they no longer push size, count and map out of place. The question before deleting there always shows the whole name and shortens the path at its beginning.
- **Large selection:** Many selected entries slow the window down much less.
- **Pale text:** In the dark design it is easy to read in selected rows too.
- **Looking for updates:** `PLATZWART_NO_UPDATE_CHECK=1` now switches it off in the window too.
