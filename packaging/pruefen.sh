#!/bin/sh
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine im Container nach dem Installieren und nach dem Entfernen auf.
if [ "$1" = installiert ]; then
  # alle Ordner, nicht nur die größten: Welche das sind, hängt vom System ab
  platzwart-cli -n 99 /usr | grep -F share/
  # der kurze Befehl startet dasselbe
  platzwart -n 99 /usr | grep -F share/
  test "$(platzwart --version)" = "$(platzwart-cli --version)"
fi
