## Neu in 0.9.0

- Kleine Verbesserungen im Hintergrund

## New in 0.9.0

- Small improvements behind the scenes

## Für Entwickler

- Der Menüpunkt „Was ist neu?“ öffnet das Fenster aus `rust_bausteine::update` statt der Seite auf GitHub.

## Neu in 0.8.3

- **Kleine Fenster:** Passt ein Menü nicht ins Fenster, verdeckt es die Menüleiste nicht mehr. Mausrad und Pfeiltasten rollen bis zum letzten Eintrag.
- Kleine Verbesserungen im Hintergrund

## New in 0.8.3

- **Small windows:** A menu that does not fit into the window no longer covers the menu bar. The mouse wheel and the arrow keys scroll to its last entry.
- Small improvements behind the scenes

## Neu in 0.8.2

- **Titelleiste:** Sie behält unter Windows ihre Farbe, auch wenn sich in Windows eine Einstellung ändert.
- **Updates:** Reißt die Verbindung ab, meldet das Programm es nach 15 Sekunden, statt bis zu einer halben Stunde zu warten.
- **Kleine Fenster:** Die Knöpfe im Über-Fenster werden nicht mehr abgeschnitten.
- **Ränder:** Leere Kästchen, Felder und Knöpfe heben sich deutlicher vom Hintergrund ab.
- **Schneller da, weniger Arbeitsspeicher:** Das Fenster öffnet sich schneller, und das Programm braucht deutlich weniger Arbeitsspeicher.
- Kleine Verbesserungen im Hintergrund
- **Neuerungen:** Die Stichworte im Update-Fenster sind fett und so schneller zu finden.
- **Vorlesen:** Wird das Fenster mit allen Versionen vorgelesen, nennt jeder Knopf seine Version.
- **Kleine Fenster:** Die Knöpfe im Über-Fenster werden nicht mehr abgeschnitten, und die Tabulatortaste rollt dort zu allem, was sie erreicht.
- **Fedora, openSUSE und Arch:** Dateinamen in weiteren Schriften, etwa Georgisch, erscheinen auch dort, wenn DejaVu installiert ist.

## New in 0.8.2

- **Title bar:** On Windows it keeps its colour, even when a setting changes in Windows.
- **Updates:** When the connection breaks off, the program says so after 15 seconds instead of waiting for up to half an hour.
- **Small windows:** The buttons of the About window are no longer cut off.
- **Borders:** Empty checkboxes, fields and buttons stand out more clearly from the background.
- **Opens faster, less memory:** The window opens faster, and the program needs much less memory.
- Small improvements behind the scenes
- **What is new:** The key words in the update window are bold and quicker to find.
- **Screen readers:** In the window with all versions, every button says which version it installs.
- **Small windows:** The buttons of the About window are no longer cut off, and the Tab key scrolls to everything it reaches there.
- **Fedora, openSUSE and Arch:** File names in further scripts such as Georgian show there too when DejaVu is installed.

## Neu in 0.8.1

- **Laufwerke sofort da:** Die Laufwerke am Computer erscheinen sofort, auch wenn ein Netzlaufwerk ausgeschaltet ist. Netzlaufwerke kommen einzeln dazu, sobald sie antworten.
- **Sicheres Löschen:** Führt ein Ordner seit dem Einlesen woandershin, wird dort nichts gelöscht. Die Ordner anderer Menschen in `C:\Users` und deren `AppData` bleiben stehen, auch wenn ein anderes Konto die Administratorrechte bestätigt hat. Unter Linux gilt das mit `sudo` für `/home`, und Ordner, in denen ein Laufwerk eingehängt ist, bleiben immer stehen. Liegt eine Datei in einem Ordner, dessen Name mit einem Punkt oder Leerzeichen endet, kommt nicht mehr die gleichnamige Datei aus dem Nachbarordner in den Papierkorb.
- **Nach dem Löschen:** Wird der eingelesene Ordner selbst gelöscht, erscheint wieder die Auswahl der Laufwerke. Lassen sich mehrere Ordner nur zum Teil löschen, wird jeder davon neu eingelesen.
- **Verständliche Fehler:** Es steht da, wenn ein anderes Programm eine Datei benutzt, ein Netzlaufwerk nicht erreichbar ist, es irgendwo keinen Papierkorb gibt oder jemand eine Datei statt eines Ordners angibt. Im Terminal steht der Grund jetzt vor dem Pfad und ist auch in schmalen Fenstern zu sehen.
- **Lange Pfade:** Im Fenster verdrängen sie Größe, Anzahl und Karte nicht mehr. Die Frage vor dem Löschen zeigt dort immer den ganzen Namen und kürzt den Pfad vorn.
- **Große Auswahl:** Viele ausgewählte Einträge bremsen das Fenster viel weniger.
- **Blasse Schrift:** Im dunklen Design ist sie auch in ausgewählten Zeilen gut lesbar.
- **Suche nach Updates:** `PLATZWART_NO_UPDATE_CHECK=1` schaltet sie jetzt auch im Fenster ab.

## New in 0.8.1

- **Drives at once:** The drives at this computer appear at once, even when a network drive is switched off. Network drives are added one by one as soon as they answer.
- **Safe deleting:** If a folder leads somewhere else since it was read, nothing is deleted there. Other people's folders in `C:\Users` and their `AppData` stay, even when another account confirmed the administrator rights. On Linux the same goes for `/home` with `sudo`, and folders in which a drive is mounted always stay. If a file lies in a folder whose name ends with a dot or a space, the file of the same name in the folder next to it no longer goes to the recycle bin instead.
- **After deleting:** When the folder that was read is itself deleted, the choice of drives appears again. When several folders can only be deleted in part, each of them is read again.
- **Clear errors:** You are told when another program is using a file, when a network drive cannot be reached, when there is no recycle bin in a place and when you name a file instead of a folder. In the terminal the reason now comes before the path and can be seen in narrow windows too.
- **Long paths:** In the window they no longer push size, count and map out of place. The question before deleting there always shows the whole name and shortens the path at its beginning.
- **Large selection:** Many selected entries slow the window down much less.
- **Pale text:** In the dark design it is easy to read in selected rows too.
- **Looking for updates:** `PLATZWART_NO_UPDATE_CHECK=1` now switches it off in the window too.

## Neu in 0.8.0

- **Duplikate im Terminal:** Die Taste `u` findet Dateien mit gleichem Inhalt, `a` markiert alle bis auf die neueste. `platzwart -d` öffnet die Ansicht direkt, `platzwart -ld` gibt eine Liste aus.
- **Endgültig löschen im Terminal:** Umschalt+Entf löscht nach einer Rückfrage ohne Papierkorb.
- **Über im Terminal:** Die Taste `?` zeigt Version, Lizenz und Links. Dort lässt sich die Suche nach Updates abschalten, auch für das Fenster, und eine neue Version installieren.

## New in 0.8.0

- **Duplicates in the terminal:** The key `u` finds files with the same content, `a` marks all but the newest. `platzwart -d` opens the view directly, `platzwart -ld` prints a list.
- **Delete for good in the terminal:** Shift+Del deletes without the recycle bin after asking.
- **About in the terminal:** The key `?` shows version, licence and links. There you can switch off looking for updates, for the window too, and install a new version.

## Neu in 0.7.0

- **Kurzer Befehl auch in Linux:** `platzwart` startet im Terminal jetzt überall die Version fürs Terminal. Das Fenster öffnet sich wie bisher über das Menü oder mit `platzwart --window`.

## New in 0.7.0

- **Short command on Linux too:** In a terminal `platzwart` now starts the version for the terminal everywhere. The window opens from the menu as before, or with `platzwart --window`.

## Neu in 0.6.0

- **Kurzer Befehl im Terminal:** Unter Windows startet `platzwart` jetzt die Version fürs Terminal, `platzwart-cli` geht weiterhin. Wer schon eine frühere Version hat, installiert dafür einmal mit `Platzwart-Setup.exe` und öffnet ein neues Terminal.
- **Einstellungen gehen nicht mehr verloren:** Ist die Datei beschädigt, wird sie aufgehoben und das Programm sagt Bescheid. Ist sie beim Start gesperrt, bleibt sie unverändert.
- **Schneller mit Administratorrechten:** SATA-SSDs werden deutlich schneller eingelesen.
- **Genauere Größen:** Eine Datei mit mehreren Namen (Hardlinks) zählt unter Windows nur noch einmal.
- **Neuerungen im Terminal:** `platzwart-cli update` zeigt vor der Installation, was seit der installierten Version neu ist.
- **Kästchen in Menüs:** Leere Kästchen und Auswahlpunkte sind in Menüs wieder zu sehen.
- Kleine Verbesserungen im Hintergrund

## New in 0.6.0

- **Short command in the terminal:** On Windows `platzwart` now starts the version for the terminal, `platzwart-cli` still works. If you already have an earlier version, install once with `Platzwart-Setup.exe` and open a new terminal.
- **Settings no longer get lost:** A damaged file is kept and the program tells you. If the file is locked at the start, it stays unchanged.
- **Faster with administrator rights:** SATA SSDs are read much faster.
- **More accurate sizes:** On Windows, a file with several names (hard links) counts only once.
- **What is new in the terminal:** Before installing, `platzwart-cli update` shows what is new since the installed version.
- **Checkboxes in menus:** Empty checkboxes and option buttons can be seen in menus again.
- Small improvements behind the scenes

## Neu in 0.5.1

- **Installation:** Beim ersten Mal lässt sich der Ordner wählen. Danach bleibt es bei diesem Ordner.
- **Hinweis auf neue Versionen:** Gibt es eine neue Version, öffnet sich nach dem Start einmal ein Fenster dazu.

## New in 0.5.1

- **Installation:** The first time you can choose the folder. After that it stays the same.
- **Notice about new versions:** When there is a new version, a window about it opens once after the start.
