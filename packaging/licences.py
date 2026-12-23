#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""Write THIRD-PARTY.md and the licence texts that go into the package.

Run it from the repository after every change of Cargo.lock."""

import json
import os
import re
import subprocess

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform=x86_64-unknown-linux-gnu"],
    check=True, capture_output=True, text=True).stdout)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen, todo = set(), list(meta["workspace_members"])
while todo:
    i = todo.pop()
    if i not in seen:
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
crates = sorted((packages[i] for i in seen if (packages[i]["source"] or "").startswith("registry")),
                key=lambda p: (p["name"], p["version"]))

# For a crate that ships no licence file: the text of the licence its
# Cargo.toml names, with the place the crate comes from.
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
STANDARD = {"MIT": MIT}

texts: dict[str, list[str]] = {}
missing = []
for p in crates:
    d = os.path.dirname(p["manifest_path"])
    files = [f for f in sorted(os.listdir(d))
             if re.match(r"(licen[cs]e|copying|notice|unlicense|copyright)", f, re.I) and os.path.isfile(os.path.join(d, f))]
    if not files and p["license"] in STANDARD:
        t = (f"{p['license']} License\n\nThe crate ships no licence file. Its authors and its source: "
             f"{p['repository'] or 'https://crates.io/crates/' + p['name']}\n\n{STANDARD[p['license']]}")
        texts.setdefault(t, []).append(f"{p['name']} {p['version']}")
    elif not files:
        missing.append(p["name"])
    for f in files:
        t = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip()
        texts.setdefault(t, []).append(f"{p['name']} {p['version']}")

with open("packaging/third-party-licences.txt", "w") as out:
    out.write("Licences of the libraries in the programs of Kosmos.\n")
    for t, names in sorted(texts.items(), key=lambda x: x[1]):
        out.write("\n" + "=" * 78 + "\n" + ", ".join(names) + "\n" + "=" * 78 + "\n\n" + t + "\n")

with open("THIRD-PARTY.md", "w") as out:
    out.write("""# Lizenzen anderer

Kosmos selbst steht unter der [Moritz Open License 1.0](LICENSE). Die Programme enthalten folgende Bibliotheken. Ihre \
Lizenztexte stehen in [third-party-licences.txt](packaging/third-party-licences.txt) und im Paket unter \
`/usr/share/doc/kosmos/`. Die Liste schreibt `packaging/licences.py`.

## Auf dem Medium

Die ISO enthält Pakete von Debian unter deren eigenen Lizenzen, jeweils in `/usr/share/doc/PAKET/copyright`. \
Vor einer Veröffentlichung der ISO zu bedenken: ZFS steht unter der CDDL, der Linux-Kernel unter der GPL-2.0. Debian liefert das Modul deshalb nur als Quelltext. \
Die ISO enthält es zusätzlich fertig gebaut. Ob das zulässig ist, ist umstritten.

Die Konsolenschrift `kosmos16.psf.gz` ist Terminus (SIL Open Font License 1.1) mit zwei ergänzten Blockzeichen. \
`iso/console-font.py` erzeugt sie beim Bau.

## Bibliotheken

| Name | Version | Lizenz |
|---|---|---|
""")
    for p in crates:
        out.write(f"| [{p['name']}](https://crates.io/crates/{p['name']}) | {p['version']} | {p['license']} |\n")
print(len(crates), "libraries; without a licence file:", ", ".join(missing) or "none")
