## Neu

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

## New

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
