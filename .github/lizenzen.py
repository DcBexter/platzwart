"""Schreibt die Lizenztexte aller verwendeten Bibliotheken und der Symbolschrift nach stdout."""
import json
import pathlib
import subprocess
import sys

sys.stdout.reconfigure(encoding="utf-8", newline="\n")
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1"]))
texte = {pathlib.Path("packaging/symbole-LICENSE.txt").read_text("utf-8").strip(): ["Symbole Phosphor"]}
print("Platzwart enthält folgende Bibliotheken. Die Lizenztexte stehen darunter.")
print("Liegt einer Bibliothek kein eigener Text bei, steht er im angegebenen Repository.\n")
for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if p["id"] in meta["workspace_members"]:
        continue
    name = f'{p["name"]} {p["version"]}'
    print(f'{name}: {p["license"] or "siehe Lizenztext"}, {p["repository"] or "https://crates.io/crates/" + p["name"]}')
    ordner = pathlib.Path(p["manifest_path"]).parent
    for muster in ("LICEN[SC]E*", "COPYING*", "NOTICE*", "COPYRIGHT*", "*/LICEN[SC]E*", "fonts/*.txt"):
        for datei in sorted(ordner.glob(muster)):
            if datei.is_file():
                text = datei.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
                namen = texte.setdefault(text, [])
                if name not in namen:
                    namen.append(name)
for text, namen in texte.items():
    print("\n" + "=" * 80 + "\n" + ", ".join(namen) + "\n" + "=" * 80 + "\n\n" + text)
