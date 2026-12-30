## Neu in 0.19.3

- **Setup für alle Benutzer (Windows):** Es fragt nicht mehr nach dem Ordner, das Programm kommt immer in den Programmordner von Windows. Bestehende Installationen bleiben, wo sie sind. Wer nur für das eigene Konto installiert, wählt den Ordner weiter selbst.
- **Updates:** Suchen und Laden enden sofort mit „Abbrechen“ oder Esc. In kleinen Fenstern bleiben alle Knöpfe sichtbar, nur der Text rollt.
- **Alles sortieren:** Bei Ordnern, Dateien, Dateitypen und Duplikaten sortiert jetzt jede Spalte. Im Terminal wechselt die Taste t die Spalte, und ein großes T dreht die Reihenfolge um.
- **Esc bricht ab:** Einlesen, Vergleichen und Löschen enden damit wie mit dem Knopf „Abbrechen“.
- **Duplikate sicherer löschen:** Kurz vor dem Löschen sieht das Programm nach, ob die Datei, die bleiben soll, noch da und unverändert ist. Sonst bleiben auch die anderen.
- **Duplikate suchen:** Das braucht weniger Speicher, und das Fenster stockt nicht mehr, wenn ein Ordner neu eingelesen wurde.
- **Bildschirmleser und Tastatur:** Fenster, Fortschritt und Spaltenköpfe haben einen Namen, Ergebnisse werden angesagt. Ein Rahmen oder eine farbige Linie zeigt, welcher Spaltenkopf oder welche Trennlinie gerade gewählt ist. Auf farbigen Knöpfen ist der Rahmen deutlicher.
- **Schmale Terminals:** Namen von Laufwerken und Ordnern bleiben lesbar, Meldungen enden nicht mehr mitten im Wort.
- **Cloud-Dateien und Verknüpfungen (Windows):** Das Programm erkennt sie jetzt auch dann immer, wenn es mit Administratorrechten ein ganzes Laufwerk einliest.
- **Kein endloses Warten:** Geht im Hintergrund etwas schief, sagt die Ansicht das und bleibt bedienbar.
- **Ungewöhnliche Namen:** Zeilenumbrüche und unsichtbare Zeichen für die Schreibrichtung erscheinen im Fenster als Ersatzzeichen.
- **Pakete installieren (Linux):** Wer die Frage nach dem Passwort schließt, bekommt keine Fehlermeldung mehr.
- **Einstellungen:** Sind sie ein Link auf eine Datei, die gerade fehlt, bleibt der Link beim Speichern erhalten.
- **Bildschirmleser:** Bei Kästchen, Knöpfen und Auswahlpunkten neben einer Beschriftung wird jetzt beides vorgelesen, die Beschriftung und der eigene Text. Ein Knopf, der ein Tastenkürzel zeigt, nennt also auch das Kürzel.

## New in 0.19.3

- **Setup for all users (Windows):** It no longer asks for the folder, the program always goes into the program folder of Windows. Existing installations stay where they are. If you install only for your own account, you still choose the folder.
- **Updates:** Searching and downloading stop at once with “Cancel” or Esc. In small windows all buttons stay visible, only the text scrolls.
- **Sort everything:** For folders, files, file types and duplicates every column can now be sorted. In the terminal the key t changes the column, and a capital T reverses the order.
- **Esc cancels:** It stops reading, comparing and deleting, just like the “Cancel” button.
- **Delete duplicates more safely:** Right before deleting, the program checks that the file you keep is still there and unchanged. If not, the others stay as well.
- **Look for duplicates:** This needs less memory, and the window no longer stalls after a folder was read again.
- **Screen readers and keyboard:** Windows, progress and column titles have a name, results are announced. A frame or a coloured line shows which column title or dividing line is chosen at the moment. On coloured buttons the frame is easier to see.
- **Narrow terminals:** Names of drives and folders stay readable, messages no longer end in the middle of a word.
- **Cloud files and links (Windows):** The program now always recognises them, also when it reads a whole drive with administrator rights.
- **No endless waiting:** If something goes wrong in the background, the view says so and still reacts.
- **Unusual names:** Line breaks and invisible characters for the writing direction appear as a substitute character in the window.
- **Installing packages (Linux):** Closing the question for the password no longer leads to an error message.
- **Settings:** If they are a link to a file that is missing at the moment, the link is kept when saving.
- **Screen readers:** For checkboxes, buttons and options beside a label, both are now read aloud: the label and their own text. So a button that shows a shortcut also says which one it is.

## Für Entwickler

- rust-bausteine v0.5.0.

## Neu in 0.19.2

- **Vorlesen unter Linux:** Fehlerhafte Nachrichten anderer Programme trennen nicht mehr die Verbindung zum Bildschirmvorleser und belegen nicht mehr übermäßig viel Speicher.
- Kleine Verbesserungen im Hintergrund

## New in 0.19.2

- **Screen readers on Linux:** Faulty messages from other programs no longer cut the connection to the screen reader or use up large amounts of memory.
- Small improvements behind the scenes

## Für Entwickler

- rust-bausteine v0.4.19.
- `zbus` 5.19.2 und `zvariant` 5.15.2 gegen RUSTSEC-2026-0740 und RUSTSEC-2026-0741.

## Neu in 0.19.1

- **Vorlesen unter Linux:** Eine ungewöhnliche Nachricht eines anderen Programms trennt nicht mehr die Verbindung zum Bildschirmvorleser.

## New in 0.19.1

- **Screen readers on Linux:** An unusual message from another program no longer cuts the connection to the screen reader.

## Für Entwickler

- `zbus` 5.19.1 gegen RUSTSEC-2026-0724.

## Neu in 0.19.0

- **Aufgeräumtes Fenster:** Oben stehen nur noch Laufwerke, Neu einlesen und Rückgängig. Was mit der Auswahl geht, steht unten bei der Auswahl. So bleibt mehr Platz für Listen und Kachelkarte.
- **Mehr im Terminal:** `o` öffnet eine Datei oder einen Ordner, `e` zeigt sie im Dateimanager, `c` kopiert den Pfad, und mit `g` lässt sich bei den Laufwerken ein Ordner eintippen.
- **Dateien aus der Cloud:** Liegt etwas in OneDrive oder einer anderen Cloud, steht das dabei, und beim Löschen kommt ein Hinweis, dass es dort überall verschwindet.
- **Gesperrte Ordner in Linux:** Verrät ein Ordner nur die Namen seiner Dateien, gilt er selbst als nicht lesbar. Bisher zählte jede Datei darin als eigener Ordner.
- **Duplikate gezielter suchen:** Die Suche lässt sich auf den gewählten Ordner beschränken, und die Funde lassen sich nach jeder Spalte sortieren.
- **Duplikate schneller markieren:** Im Fenster gibt es dafür ein Menü: alle bis auf die neueste oder die älteste, oder alle in einem bestimmten Ordner. Von jeder Datei bleibt eine übrig. Darüber steht, wie viele Dateien zu viel sind.
- **Gesperrte Ordner:** Die Ansicht sagt, wie viele Ordner sich nicht lesen ließen.
- **Löschfrage im Terminal:** Ein Ja zählt erst, wenn die ganze Frage zu sehen war. Ist das Terminal dafür zu klein, steht das da.
- **Netzlaufwerke:** Antwortet eines nicht, bleibt das Programm beim Einlesen trotzdem bedienbar.
- Wird beim Löschen inzwischen bekannt, dass von weiteren Duplikaten keines übrig bliebe, kommt die Frage noch einmal.

## New in 0.19.0

- **Tidier window:** At the top there are only the drives, reading again and undo. What you can do with the selection is at the bottom beside it. That leaves more room for the lists and the tile map.
- **More in the terminal:** `o` opens a file or folder, `e` shows it in the file manager, `c` copies the path, and `g` at the drives lets you type a folder.
- **Files in a cloud:** What is kept in OneDrive or another cloud says so, and before deleting you are told that it disappears everywhere.
- **Locked folders on Linux:** If a folder only tells the names of its files, the folder itself counts as not readable. So far every file in it counted as a folder of its own.
- **Look for duplicates where it matters:** The search can be limited to the chosen folder, and what it finds can be sorted by every column.
- **Mark duplicates faster:** The window has a menu for it: all but the newest or the oldest, or all in a certain folder. One of each file stays. Above the list you see how many files are superfluous.
- **Locked folders:** The view says how many folders could not be read.
- **Question before deleting in the terminal:** A yes only counts once the whole question was on the screen. If the terminal is too small for that, it says so.
- **Network drives:** If one does not answer, the program still reacts while reading it.
- If it turns out in the meantime that none would be left of further duplicates, the question comes once more.

## Für Entwickler

- Einlesen, Listen, Kachelkarte und Duplikate kommen aus `space`, `space-window` und `space-terminal` von rust-bausteine. Hier bleiben Löschen, Menüs, Updates und die Ausgabe als Liste.
- `--show dups` sucht für `--screenshot` auch gleich nach Duplikaten.
- In den Papierkorb geht immer nur eines nach dem anderen. Wo es noch keinen gibt, legten ihn sonst zwei Tests zugleich an.

## Neu in 0.18.1

- Kleine Verbesserungen im Hintergrund

## New in 0.18.1

- Small improvements behind the scenes

## Für Entwickler

- rust-bausteine v0.4.15.

## Neu in 0.18.0

- **Updates über das Setup:** Wurde Platzwart in Windows mit dem Setup installiert, bringt ein Update jetzt alles mit, auch den Eintrag im Menü des Explorers, und in den Windows-Einstellungen steht die richtige Version. Ihre Antworten von der ersten Installation gelten weiter. Gefragt wird nur, wenn eine Option neu dazukommt. Das gilt ab dem Update nach diesem.
- **Für alle Benutzer:** Das Setup fragt beim ersten Mal, ob es Platzwart nur für Sie oder für alle Benutzer dieses Computers installiert. Für alle braucht es Administratorrechte, auch bei jedem Update.
- **Befehl im Terminal abwählbar:** Ob `platzwart` in jedem Terminal startet, ist im Setup jetzt ein Häkchen.
- **Updates über das Setup:** Wurde das Programm in Windows mit dem Setup installiert, bringt ein Update jetzt alles mit, auch neue Menüpunkte und Verknüpfungen, und in den Windows-Einstellungen steht die richtige Version. Ihre Antworten von der ersten Installation gelten weiter. Gefragt wird nur, wenn eine Option neu dazukommt.
- **Für alle Benutzer:** Das Setup fragt beim ersten Mal, ob es nur für Sie oder für alle Benutzer dieses Computers installiert. Für alle braucht es Administratorrechte, auch bei jedem Update.

## New in 0.18.0

- **Updates through the setup:** If Platzwart was installed with the setup on Windows, an update now brings everything along, including the entry in the Explorer menu, and the Windows settings show the right version. Your answers from the first installation still apply. You are only asked when there is a new option. This starts with the update after this one.
- **For all users:** The first time, the setup asks whether to install Platzwart just for you or for all users of this computer. For all users it needs administrator rights, also for every update.
- **Terminal command is optional:** Whether `platzwart` starts in any terminal is now a checkbox in the setup.
- **Updates through the setup:** If the program was installed with the setup on Windows, an update now brings everything along, including new menu items and shortcuts, and the Windows settings show the right version. Your answers from the first installation still apply. You are only asked when there is a new option.
- **For all users:** The first time, the setup asks whether to install just for you or for all users of this computer. For all users it needs administrator rights, also for every update.

## Neu in 0.17.0

- **Neues Programm-Icon:** Neben dem P mit der Kappe liegt jetzt die Kachelkarte statt des Besens.

## New in 0.17.0

- **New program icon:** Next to the P with the cap there is now the tile map instead of the broom.

## Neu in 0.16.0

- **Mehr Linux-Systeme:** Platzwart läuft jetzt auch auf Red Hat Enterprise Linux, AlmaLinux und Rocky Linux ab Version 9.
- Kleine Verbesserungen im Hintergrund

## New in 0.16.0

- **More Linux systems:** Platzwart now also runs on Red Hat Enterprise Linux, AlmaLinux and Rocky Linux from version 9.
- Small improvements behind the scenes

## Neu in 0.15.0

- **Rechtsklick im Explorer:** Ordner und Laufwerke haben den neuen Menüpunkt „Speicherplatz mit Platzwart anzeigen“, in Windows 11 unter „Weitere Optionen anzeigen“. Im Setup lässt er sich abwählen. Wer Platzwart schon hat, führt dafür einmal `Platzwart-Setup.exe` aus, ein Update allein richtet ihn nicht ein.
- **Linux:** Im Dateimanager steht Platzwart bei Ordnern unter „Öffnen mit“.

## New in 0.15.0

- **Right click in Explorer:** Folders and drives have a new menu item “Show disk usage with Platzwart”, in Windows 11 under “Show more options”. You can leave it out in the setup. If you already have Platzwart, run `Platzwart-Setup.exe` once to get it, an update alone does not add it.
- **Linux:** The file manager lists Platzwart under “Open with” for folders.

## Neu in 0.14.0

- **Anzahl der Duplikate:** Über den gefundenen Duplikaten steht jetzt auch, wie viele Dateien zu viel sind, nicht nur wie viele GB. Gezählt wird ohne die eine Datei, die von jeder Gruppe bleibt.
- **Duplikate sortieren:** Ein Klick auf „Name“, „Größe“, „Belegt“ oder „Geändert“ sortiert jetzt auch die Duplikate. Gleiche Dateien bleiben dabei zusammen. „Belegt“ stellt wie bisher nach oben, was am meisten bringt.

## New in 0.14.0

- **Number of duplicates:** Above the duplicates that were found you can now also read how many files are to spare, not only how many GB. The one file that stays of each group is not counted.
- **Sort duplicates:** A click on “Name”, “Size”, “Allocated” or “Modified” now sorts the duplicates too. Files that are the same stay together. “Allocated” puts first what brings the most, as before.

## Neu in 0.13.0

- **Duplikate nur in einem Ordner:** Wer unter „Ordner“ einen Ordner anklickt und dann zu „Duplikate“ wechselt, durchsucht nur diesen. Neu eingelesen wird dafür nichts. Der Knopf nennt den Ordner, daneben steht „Alles durchsuchen“. Es geht auch mit einem Rechtsklick auf den Ordner.
- **Hinweise neben den Reitern:** Dort steht jetzt, für welche Ordner die Liste gilt. Über gefundenen Duplikaten steht, wo gesucht wurde.

## New in 0.13.0

- **Duplicates in just one folder:** Click a folder under “Folders”, then go to “Duplicates”, and only that folder is searched. Nothing has to be read again. The button names the folder, with “Search everything” beside it. A right click on the folder works too.
- **Hints beside the tabs:** They now say which folders the list is about. Above the duplicates that were found you can read where they were looked for.

## Neu in 0.12.0

- **Rückgängig:** Der neue Knopf neben „Papierkorb“ holt zurück, was zuletzt in den Papierkorb kam, auch mehrmals hintereinander. Es geht auch mit Strg+Z. Die Dateien liegen dann wieder an ihrem alten Platz und stehen auch unter „Duplikate“ wieder in ihrer Gruppe. Endgültig Gelöschtes lässt sich nicht zurückholen.
- **Duplikate nach Ordner markieren:** Das neue Menü „Markieren“ nennt die Ordner, in denen Duplikate liegen. Ein Klick markiert alle in diesem Ordner, von denen es anderswo noch eine Kopie gibt.
- **Älteste Datei behalten:** Im selben Menü lassen sich außer „Alle bis auf die neueste“ auch „Alle bis auf die älteste“ markieren.
- **Schmale Fenster:** „Öffnen“, „Pfad“ und „Eigenschaften“ stehen dort jetzt unter „Mehr“, damit die Werkzeugleiste in eine Zeile passt.

## New in 0.12.0

- **Undo:** The new button next to “Recycle” brings back what went to the recycle bin last, also several times in a row. Ctrl+Z works too. The files are then back in their old place and show in their group under “Duplicates” again. What was deleted for good cannot be brought back.
- **Mark duplicates by folder:** The new menu “Mark” lists the folders with duplicates in them. One click marks all files in that folder that still have a copy elsewhere.
- **Keep the oldest file:** Besides “All but the newest”, the same menu can also mark “All but the oldest”.
- **Narrow windows:** “Open”, “Path” and “Properties” are now under “More” there, so that the tool bar fits in one row.

## Neu in 0.11.0

- **Sicheres Löschen:** Systemordner bleiben auch dann stehen, wenn man sie neu einliest oder über ein mit `subst` angelegtes Laufwerk, `C$` oder `ADMIN$` öffnet. Unter Linux gilt das auch für die Ordner von Nix, Snap, Flatpak und OSTree.
- **Duplikate:** Fenster und Terminal warnen jetzt in jeder Ansicht, wenn von einer gefundenen Gruppe keine Datei übrig bliebe, auch nachdem Kopien gelöscht oder einzelne Ordner neu eingelesen wurden. Hat sich eine gefundene Datei oder ihre letzte Kopie seit dem Einlesen geändert, bleibt sie stehen, auch der gewählte Ordner, in dem sie liegt.
- **Löschfrage im Terminal:** Alle Warnungen und Tasten sind auch in kleinen Terminals zu sehen. Reicht der Platz nicht, wird nichts gelöscht.
- **Nicht lesbare Ordner:** Fenster und Terminal-Liste sagen jetzt, was in der Summe fehlt.
- **Tastatur und Vorlesen:** Die Listen im Fenster lassen sich ganz mit der Tastatur bedienen, und es ist zu sehen, wo man gerade ist. Bildschirmvorleser nennen auch Größe, Anteil und Sortierung.
- **Schmale Fenster:** Kein Knopf wird mehr abgeschnitten. Was in der Werkzeugleiste keinen Platz hat, steht unter „Mehr“. Im Terminal haben Namen mehr Platz, und gekürzte sind an „…“ zu erkennen.
- **Alle Tasten im Terminal:** Die Taste `?` zeigt sie auf einen Blick.
- **Netzlaufwerke:** Das Fenster bleibt bedienbar, wenn eines nicht antwortet.
- **Suche nach Updates:** Einmal abgeschaltet, bleibt sie aus, auch wenn die Datei mit den Einstellungen beschädigt ist.
- **Verknüpfte Ordner:** Ihr Inhalt zählt nach dem neuen Einlesen nicht mehr doppelt.
- **Sparsamer:** Das Einlesen unter Windows und die Suche nach Duplikaten brauchen weniger Rechenzeit, große Laufwerke auch weniger Arbeitsspeicher.
- **Immer dasselbe Ergebnis:** Hat eine Datei mehrere Namen, zählt sie bei jedem Einlesen im selben Ordner. Bisher konnten die Größen einzelner Ordner schwanken.
- **Für Skripte:** Eine Liste mit `-f` oder `-d` braucht ein Laufwerk oder einen Ordner. Fehlt die Angabe, endet `platzwart-cli` mit einem Fehler (Exit-Code 2), statt die Laufwerke auszugeben.

## New in 0.11.0

- **Safe deleting:** System folders also stay when you read them again or open them through a drive made with `subst`, `C$` or `ADMIN$`. On Linux the same goes for the folders of Nix, Snap, Flatpak and OSTree.
- **Duplicates:** The window and the terminal now warn in every list when no file of a group they found would be left, even after copies were deleted or single folders were read again. If a file they found or its last copy has changed since it was read, it stays, and so does the chosen folder it lies in.
- **Question before deleting in the terminal:** All warnings and keys can be seen in small terminals too. If there is not enough room, nothing is deleted.
- **Unreadable folders:** The window and the list in the terminal now say what is missing from the sum.
- **Keyboard and screen readers:** The lists in the window can be used entirely with the keyboard, and you can see where you are. Screen readers also say size, share and order.
- **Narrow windows:** No button is cut off any more. What has no room in the tool bar is under “More”. In the terminal names have more room, and shortened ones end with “…”.
- **All keys in the terminal:** The key `?` shows them at a glance.
- **Network drives:** The window keeps responding when one of them does not answer.
- **Looking for updates:** Once switched off it stays off, even if the settings file is damaged.
- **Linked folders:** Their contents no longer count twice after reading them again.
- **Lighter:** Reading on Windows and looking for duplicates take less processor time, large drives also less memory.
- **Always the same result:** A file with several names counts in the same folder every time it is read. Until now the sizes of some folders could vary.
- **For scripts:** A list with `-f` or `-d` needs a drive or folder. Without one, `platzwart-cli` ends with an error (exit code 2) instead of printing the drives.

## Neu in 0.10.0

- **Menüs:** Häkchen und Punkte im Menü „Ansicht“ sind deutlich zu erkennen. Was eingeschaltet ist, ist farbig gefüllt.
- **Werkzeugleiste:** Die Symbole haben jetzt alle die Akzentfarbe, nur das endgültige Löschen bleibt rot.
- **Fenster „Über“:** In kleinen Programmfenstern stehen die Knöpfe zum Schließen und zum Suchen nach Updates immer unten im Blick. Nur der Text darüber wird gescrollt.
- **Menüs:** Häkchen und Punkte sind deutlich zu erkennen. Was eingeschaltet ist, ist farbig gefüllt.
- **Dialoge mit der Tastatur:** Ein Dialog öffnet im ersten Eingabefeld oder auf seinem Hauptknopf, und die Eingabetaste drückt ihn. Fragt er, ob etwas endgültig gelöscht werden soll, liegt sie auf „Abbrechen“. Danach ist man wieder bei dem Knopf, von dem man kam.
- **Menüs mit der Tastatur:** Nach Eingabetaste oder Esc geht es mit Tab beim Menü weiter statt oben im Fenster.
- **Besser zu sehen und zu hören:** Eine geöffnete Auswahl behält ihren Rand, in Menüs ist Ausgewähltes deutlich hervorgehoben, der Balken beim Herunterladen zeigt auch, wie weit es noch ist, und Bildschirmleser nennen auch Kästchen in Zeilen ohne Beschriftung.
- **Klarere Hinweise beim Update:** Ist die Seite gestört, von der die Updates kommen, steht das jetzt da, statt nach der Internetverbindung zu fragen. Bricht eine Suche oder ein Update unerwartet ab, sagt das Fenster es verständlich.
- **Fenster „Über“, „Was ist neu?“ und „Andere Version installieren“:** Sie zeigen immer einen Scrollbalken, wenn es noch mehr zu sehen gibt, und ragen in sehr kleinen Programmfenstern nicht mehr über den Rand.
- **Einstellungen:** Sie werden auch dann gespeichert, wenn mehrere Fenster zugleich speichern und der Rechner stark ausgelastet ist.
- **Update bei mehreren Fenstern:** Lässt es sich nicht einspielen, weil noch ein anderes Fenster des Programms offen ist, steht das jetzt da, mit dem nächsten Schritt. Installieren zwei Fenster gleichzeitig, kommen sie sich nicht mehr in die Quere.
- **Update und Virenscanner:** Hält ein Virenscanner die neue Version kurz fest, wartet das Update, statt abzubrechen. Klappt es am Ende nicht, kommt die bisherige Version zurück, und wenn selbst das nicht geht, sagt das Fenster, dass man das Programm neu herunterladen muss.
- **„Über“ und „Was ist neu?“:** Sie bleiben offen, wenn man sie mit gehaltener Eingabetaste aus dem Menü öffnet. Schließt man sie mit der Tastatur, geht es dort weiter, wo man vorher war.
- **Update-Fenster mit der Tastatur:** Wer „Was ist neu?“ mit der Eingabetaste schließt und sie noch einmal drückt, installiert nicht mehr versehentlich die neue Version, deren Fenster gerade erschienen ist. Geht dieses Fenster nach dem Start auf, während man noch tippt, löst das ebenfalls nichts mehr aus: Außer Esc wirkt darin erst dann eine Taste, wenn man eine Sekunde lang nichts gedrückt hat.
- **Tastatur besser zu sehen:** Knöpfe und Kästchen, die man mit Tab oder den Pfeiltasten erreicht hat, haben jetzt einen deutlichen Rand, ebenso Einträge in aufgeklappten Auswahllisten und „Lizenztext anzeigen“ im Fenster „Über“. Links werden wie bisher unterstrichen.

## New in 0.10.0

- **Menus:** Check marks and dots in the menu "View" are easy to see. What is on is filled with colour.
- **Tool bar:** All signs now have the accent colour, only deleting for good stays red.
- **The window "About":** In small program windows the buttons to close it and to look for updates always stay in sight at the bottom. Only the text above them scrolls.
- **Menus:** Check marks and dots are easy to see. What is on is filled with colour.
- **Dialogs with the keyboard:** A dialog opens in its first field or on its main button, and Enter presses that button. When it asks whether to delete something for good, Enter means "Cancel". Afterwards you are back at the button you came from.
- **Menus with the keyboard:** After Enter or Esc, Tab goes on from the menu instead of from the top of the window.
- **Easier to see and hear:** An open choice keeps its border, what is selected in a menu stands out clearly, the bar of a download also shows how far it still has to go, and screen readers also name checkboxes in rows without a label.
- **Clearer messages when updating:** When the site the updates come from has a problem, the notice now says so instead of asking about the internet connection. If a search or an update breaks off unexpectedly, the window says so in plain words.
- **The windows "About", "What is new?" and "Install another version":** They always show a scroll bar when there is more to see, and in very small program windows they no longer reach beyond the edge.
- **Settings:** They are saved even when several windows save at once on a very busy computer.
- **Updating with several windows:** If an update cannot be installed because another window of the program is still open, the message now says so and names the next step. Two windows installing at the same time no longer get in each other's way.
- **Updates and virus scanners:** If a virus scanner holds the new version for a moment, the update waits instead of giving up. If it does not work out in the end, the version before comes back, and if even that fails, the window says that the program has to be downloaded again.
- **"About" and "What is new?":** They stay open when opened from the menu with Enter held down. Closed with the keyboard, they take you back to where you were.
- **Update windows with the keyboard:** Closing "What is new?" with Enter and pressing it once more no longer installs by accident the new version whose window has just appeared. If that window comes up after the start while you are still typing, this no longer sets anything off either: apart from Esc, no key works in it until you have pressed nothing for a second.
- **Keyboard easier to follow:** Buttons and checkboxes you reach with Tab or the arrow keys now have a clear border, and so do entries in open choice lists and "Show the licence text" in the window "About". Links are underlined as before.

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
