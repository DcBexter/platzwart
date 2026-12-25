#!/bin/sh
# Das Programm fürs Terminal gibt es unter Windows auch einzeln, die Update-Funktion lädt es unter diesem Namen.
# Ruft rust-pakete.yml aus DcBexter/rust-bausteine nach dem Bauen auf.
set -eu
if [ "$1" = Windows ]; then
  cp target/release/platzwart-cli.exe dist/
  # von zwei Dateien muss die größte vorn stehen
  probe=$(mktemp -d)
  echo klein > "$probe/a.txt"
  head -c 1048576 /dev/zero > "$probe/gross.bin"
  dist/platzwart-cli.exe -n 1 "$(cygpath -w "$probe")" | grep -F gross.bin
  rm -r "$probe"
fi
