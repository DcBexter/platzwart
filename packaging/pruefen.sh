#!/bin/sh
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine im Container nach dem Installieren und nach dem Entfernen auf.
if [ "$1" = installiert ]; then
  platzwart-cli -n 3 /usr | grep -F share/
fi
