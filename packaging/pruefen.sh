#!/bin/sh
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine im Container nach dem Installieren und nach dem Entfernen auf.
if [ "$1" = installiert ]; then
  platzwart-cli -n 3 /usr | grep -F share/
  # der kurze Befehl startet dasselbe
  platzwart -n 3 /usr | grep -F share/
  test "$(platzwart --version)" = "$(platzwart-cli --version)"
fi
