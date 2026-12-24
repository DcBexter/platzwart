#!/bin/sh
# Das Programm fürs Terminal gibt es unter Windows auch einzeln, die Update-Funktion lädt es unter diesem Namen.
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine nach dem Bauen auf.
set -eu
if [ "$1" = Windows ]; then
  cp target/release/platzwart-cli.exe dist/
  dist/platzwart-cli.exe -n 3 "$(cygpath -w "$PWD/src")" | grep -F view.rs
fi
