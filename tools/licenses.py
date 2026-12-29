#!/usr/bin/env python3
"""Collects the licence texts of everything shipped into crates/server/web/licenses.txt."""
import json, pathlib, subprocess
root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version=1", "--locked"], cwd=root))
texts, kinds = {}, {}
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if not p["source"]:
        continue
    kinds.setdefault(p["license"] or "see licence file", []).append(p["name"])
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")):
            texts.setdefault(f.read_text(errors="replace").strip(), []).append(f"{p['name']} {p['version']}")
for f in sorted((root / "crates/server/web/vendor").glob("*.LICENSE")):
    texts.setdefault(f.read_text().strip(), []).append(f.stem)
line = "\n\n" + "=" * 72 + "\n"
out = "Cognicon\nCopyright (C) 2027 Ultima Nobis\n\n" + (root / "LICENSE").read_text().strip()
out += line + "Cognicon includes the following open-source software.\n"
out += "".join(f"\n{k}: {', '.join(sorted(set(v)))}\n" for k, v in sorted(kinds.items()))
for text, names in texts.items():
    out += line + ", ".join(names) + "\n\n" + text
(root / "crates/server/web/licenses.txt").write_text(out + "\n")
print(*sorted(kinds), sep="\n")
