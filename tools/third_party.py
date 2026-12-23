#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES.txt: the libraries inside the program and their licences.

  third_party.py            writes the file again
  third_party.py --check    fails if a library is missing from it, is no longer used or has
                            changed its licence

The list comes from `cargo metadata` for the systems with packages, without what only builds or
tests the program. When a library offers several licences, the first of PREFERENCE is taken, and
its text is the one that comes with the library; equal texts are written once. Versions are left
out, so updating a library does not change the file.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FILE = ROOT / "THIRD-PARTY-LICENSES.txt"
TARGETS = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
           "x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc", "x86_64-apple-darwin", "aarch64-apple-darwin"]
PREFERENCE = ["MIT", "Zlib", "ISC", "BSD-2-Clause", "BSD-3-Clause", "Unicode-3.0", "Apache-2.0", "MPL-2.0"]
# How to recognise the text of each licence among the files of a library.
SIGN = {
    "MIT": "Permission is hereby granted, free of charge",
    "Zlib": "This software is provided 'as-is'",
    "ISC": "Permission to use, copy, modify, and",
    "BSD-2-Clause": "Redistribution and use in source and binary forms",
    "BSD-3-Clause": "Redistribution and use in source and binary forms",
    "Unicode-3.0": "UNICODE LICENSE V3",
    "Apache-2.0": "Apache License",
    "MPL-2.0": "Mozilla Public License",
}
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def libraries():
    """(name, licence expression) -> (address, folders), of what ends up in the program."""
    found = {}
    for target in TARGETS:
        m = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
                                      cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
        packages = {p["id"]: p for p in m["packages"]}
        nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
        own = set(m["workspace_members"])
        queue = [i for i, p in packages.items() if p["name"] == "rustyoffice" and i in own]
        seen = set()
        while queue:
            i = queue.pop()
            # What a procedural macro uses runs only while building.
            if i in seen or any("proc-macro" in t["kind"] for t in packages[i]["targets"]):
                continue
            seen.add(i)
            queue += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
        for i in sorted(seen - own):
            p = packages[i]
            address = p["repository"] or p["homepage"] or "https://crates.io/crates/" + p["name"]
            _, folders = found.setdefault((p["name"], p["license"] or "?"), (address, {}))
            folders[p["version"]] = (Path(p["manifest_path"]).parent, p["authors"])
    return found


def chosen(expression):
    """The licences whose text is needed: one of each alternative, all of what is joined by AND."""
    out = []
    for part in re.split(r"\s+AND\s+", expression.replace("/", " OR ")):
        options = [o.split(" WITH ")[0].strip() for o in part.strip("() ").split(" OR ")]
        pick = next((p for p in PREFERENCE if p in options), None)
        if pick is None:
            sys.exit(f"third_party.py: licence not known: {expression}")
        out.append(pick)
    return out


def text_of(folder, licence):
    files = sorted(f for f in folder.iterdir() if f.is_file() and re.match(r"(?i)(un)?licen[sc]e|copying|notice", f.name))
    # A file named after the licence goes first.
    files.sort(key=lambda f: licence.split("-")[0].lower() not in f.name.lower())
    for f in files:
        t = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
        if SIGN[licence].lower() in " ".join(t.split()).lower():
            return "\n".join(l.rstrip() for l in t.split("\n"))
    return None


def index_line(name, licence, address):
    return f"{name} | {licence} | {address}"


def main():
    libs = libraries()
    index = [index_line(n, l, a) for (n, l), (a, _) in sorted(libs.items())]
    if "--check" in sys.argv[1:]:
        have = {l for l in FILE.read_text(encoding="utf-8").split("\n") if l.count(" | ") == 2}
        wrong = have.symmetric_difference(index)
        for l in sorted(wrong):
            print(("no longer used: " if l in have else "missing: ") + l)
        if wrong:
            sys.exit("Run tools/third_party.py")
        return
    texts = {}
    for (name, expression), (_, folders) in sorted(libs.items()):
        for licence in chosen(expression):
            for _, (folder, authors) in sorted(folders.items()):
                t = text_of(folder, licence)
                if t is None and licence == "Apache-2.0":
                    # Its text is the same for everybody: that of another library.
                    t = next((t for _, (_, fs) in sorted(libs.items()) for _, (f, _) in sorted(fs.items()) if (t := text_of(f, licence))), None)
                if t is None:
                    if licence != "MIT":
                        sys.exit(f"third_party.py: {name} comes without the text of {licence}")
                    # The library declares the licence but does not bring its text.
                    who = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in authors) or f"the authors of {name}"
                    t = f"Copyright (c) {who}\n\n{MIT}"
                texts.setdefault((licence, t), set()).add(name)
    out = ["RustyOffice is under the Mozilla Public License 2.0 (see LICENSE). The program contains the",
           "libraries below, each under its own licence; their texts follow the list. Libraries under the",
           "Mozilla Public License can be downloaded as source code from the address given. The standard",
           "library of Rust, under MIT or Apache-2.0 (https://github.com/rust-lang/rust), is in it too.",
           "", "The Carlito and Caladea fonts are under the SIL Open Font License 1.1 (see LICENSE-Carlito.txt and",
           "LICENSE-Caladea.txt).", "",
           "The built-in styles of pivot tables were taken from presetTableStyles.xml as it comes with Apache POI",
           "(https://github.com/apache/poi), under Apache-2.0, and written in another way. Apache POI, copyright",
           "The Apache Software Foundation, includes software developed at The Apache Software Foundation",
           "(https://www.apache.org/).", "", *index]
    for (licence, t), names in sorted(texts.items(), key=lambda x: (x[0][0], sorted(x[1]))):
        out += ["", "=" * 80, f"{licence}: {', '.join(sorted(names))}", "=" * 80, "", t]
    FILE.write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"{len(index)} libraries, {len(texts)} texts, {FILE.stat().st_size // 1024} KB")


main()
