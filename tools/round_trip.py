#!/usr/bin/env python3
"""Shows what a presentation or drawing loses on its way to another format and back.

  round_trip.py RUSTYOFFICE_BINARY WORK_DIR FILE... [--through EXT[,EXT...]] [--ours] [--limit N] [--json OUT]

Each file is saved with us in the other format of its kind (PPTX <-> ODP, ODG -> PPTX) and back, or
through the ones --through says. Two things are compared with the file it started from:

- the pages, one by one, of every step: ours against ours and LibreOffice's against LibreOffice's.
  WORK_DIR/pages has a picture of each page that changes, with our pages above and
  LibreOffice's below. --ours leaves LibreOffice out.
- what the first file says and the last, in the same format, does not: elements and attributes of
  each slide (with the styles, in ODF), whatever name or order they have.

What our program warned about is said too. It needs what fidelity.py does.
"""
import argparse
import collections
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

sys.path.insert(0, os.path.dirname(os.path.realpath(__file__)))
sys.dont_write_bytecode = True
import fidelity  # noqa: E402

OTHER = {"pptx": "odp", "odp": "pptx", "odg": "pptx", "fodp": "pptx", "fodg": "pptx", "ppt": "odp"}
BACK = {"fodp": "odp", "fodg": "odg", "ppt": "pptx"}
# Numbers and names that each writer gives as it likes.
SKIP = re.compile(r"(^|:)(id|name|embed|link|style-name|class-names|creationId|z-index|txBox|dirty|err|smtClean|panose|pitchFamily|charset|lang|altLang|language|country|script|display-name)$")
NUMBER = re.compile(r"-?\d+(\.\d+)?")


def short(tag):
    return tag.rsplit("}", 1)[-1]


def rounded(v):
    """The same measure in two roundings is the same."""
    def one(m):
        x = float(m.group())
        return str(int(round(x / 2000)) * 2000) if abs(x) >= 20000 else f"{x:.1f}".rstrip("0").rstrip(".")
    return NUMBER.sub(one, v) if len(v) < 80 else "..."


def words(e):
    """What an element says: its kind, and each of its attributes."""
    yield short(e.tag)
    for k, v in e.attrib.items():
        if not SKIP.search(short(k)):
            yield f"{short(e.tag)} {short(k)}={rounded(v)}"
    if e.text and e.text.strip():
        yield f"{short(e.tag)} “{e.text.strip()[:40]}”"


def said(path):
    """A count of what each slide says, and one more for the document."""
    out, rest = [], collections.Counter()
    with zipfile.ZipFile(path) as z:
        names = set(z.namelist())
        read = lambda n: ET.fromstring(z.read(n))
        if "content.xml" in names:
            styles = {}
            roots = [read(n) for n in ("styles.xml", "content.xml") if n in names]
            for e in roots[-1].iter():
                if short(e.tag) in ("style", "list-style"):
                    n = next((v for k, v in e.attrib.items() if short(k) == "name"), None)
                    styles[n] = [w for x in list(e.iter())[1:] for w in words(x)]
            for page in (e for e in roots[-1].iter() if short(e.tag) == "page"):
                c = collections.Counter()
                for e in page.iter():
                    c.update(words(e))
                    for k, v in e.attrib.items():
                        if short(k) == "style-name":
                            c.update(styles.get(v, ()))
                out.append(c)
        else:
            order = read("ppt/_rels/presentation.xml.rels")
            target = {r.get("Id"): "ppt/" + r.get("Target").lstrip("/").removeprefix("ppt/") for r in order}
            p = read("ppt/presentation.xml")
            for e in p.iter():
                if short(e.tag) == "sldId" and e.attrib.get("id") and len(e.attrib) > 1:
                    n = target.get(next(v for k, v in e.attrib.items() if k.endswith("}id")))
                    if n in names:
                        c = collections.Counter(w for x in read(n).iter() for w in words(x))
                        r = n.replace("slides/", "slides/_rels/") + ".rels"
                        for x in read(r) if r in names else ():
                            if x.get("Type").endswith("notesSlide"):
                                m = "ppt/" + x.get("Target").lstrip("./").removeprefix("ppt/")
                                c.update("notes: " + w for y in read(m).iter() for w in words(y))
                        out.append(c)
            rest.update(w for x in p.iter() if short(x.tag) not in ("sldId", "sldMasterId") for w in words(x))
    return out, rest


def lost(a, b):
    """What a says more times than b; of an element that is gone, not its attributes."""
    d = a - b
    gone = {k for k in d if " " not in k and not b[k]}
    return {k: n for k, n in sorted(d.items()) if " " not in k or k.split(" ")[0] not in gone}


def pictures(pdf, folder, name, env):
    os.makedirs(folder, exist_ok=True)
    subprocess.run(["pdftoppm", "-r", "50", "-png", pdf, os.path.join(folder, name)], capture_output=True, env=env, timeout=300)
    return sorted((os.path.join(folder, f) for f in os.listdir(folder) if re.fullmatch(re.escape(name) + r"-\d+\.png", f)), key=lambda f: int(f[:-4].rsplit("-", 1)[1]))


def difference(a, b, env):
    size = subprocess.run(["magick", "identify", "-format", "%wx%h!", a], capture_output=True, text=True, env=env).stdout
    # The worst tenth of the page: something small that is gone is not lost in the average.
    r = subprocess.run(["magick", a, "(", b, "-resize", size, ")", "-blur", "0x1", "-compose", "difference", "-composite", "-colorspace", "gray", "-resize", "20x12!", "-format", "%[fx:maxima]", "info:"],
                       capture_output=True, text=True, env=env, timeout=60)
    try:
        return float(r.stdout)
    except ValueError:
        return 1.0


def main():
    a = argparse.ArgumentParser()
    a.add_argument("binary")
    a.add_argument("work")
    a.add_argument("files", nargs="+")
    a.add_argument("--through")
    a.add_argument("--ours", action="store_true")
    a.add_argument("--limit", type=int, default=25)
    a.add_argument("--threshold", type=float, default=0.05)
    a.add_argument("--json")
    o = a.parse_args()
    work = os.path.abspath(o.work)
    env = fidelity.environment(work)
    steps = {}
    for f in map(os.path.abspath, o.files):
        base, e = os.path.splitext(os.path.basename(f))
        e = e[1:].lower()
        way = o.through.split(",") if o.through else [OTHER[e], BACK.get(e, e)]
        folder = os.path.join(work, "steps", os.path.basename(f))
        os.makedirs(folder, exist_ok=True)
        steps[f] = [(f, "")]
        for k, x in enumerate(way, 1):
            to = os.path.join(folder, f"{k}.{x}")
            if os.path.exists(to):
                os.remove(to)
            code, said_ = fidelity.run([o.binary, "--convert", steps[f][-1][0], to], env, 300)
            if code or not os.path.exists(to):
                print(f"{os.path.basename(f)}: step {k} ({x}) FAILED: {said_}")
                break
            steps[f].append((to, said_))
    every = [p for v in steps.values() for p, _ in v]
    theirs = {} if o.ours else fidelity.libreoffice(every, work, env, 4)

    def ours(p):
        to = os.path.join(work, "ours", fidelity.digest(p) + ".pdf")
        os.makedirs(os.path.dirname(to), exist_ok=True)
        fidelity.run([o.binary, "--pdf", p, to], env, 300)
        return p, to
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        mine = dict(pool.map(ours, every))
    result = {}
    for f, v in steps.items():
        name = os.path.basename(f)
        print(f"== {name}")
        for p, w in v[1:]:
            if w:
                print(f"  warned ({os.path.splitext(p)[1][1:]}): {w}")
        sheets = os.path.join(work, "pages", name)
        rows = [[pictures(pdf[p], sheets, f"{who}{k}", env) for k, (p, _) in enumerate(v)] for who, pdf in (("a", mine), ("b", theirs)) if pdf]
        n = max(len(x) for r in rows for x in r)
        changed = {}
        for page in range(n):
            d = [[difference(r[0][page], x[page], env) if page < min(len(r[0]), len(x)) else 1.0 for x in r[1:]] for r in rows]
            if max(max(x, default=0) for x in d) > o.threshold:
                changed[page + 1] = d
                fs = [x[page] if page < len(x) else "xc:gray" for r in rows for x in r]
                subprocess.run(["magick", "montage", *fs, "-tile", f"{len(v)}x", "-geometry", "+4+4", "-background", "#888888", os.path.join(sheets, f"page{page + 1:03}.png")], env=env, capture_output=True)
        for p in os.listdir(sheets):
            if re.fullmatch(r"[ab]\d+-\d+\.png", p):
                os.remove(os.path.join(sheets, p))
        gone = {}
        if len(v) > 1 and os.path.splitext(v[-1][0])[1] == os.path.splitext(f)[1]:
            (x, rx), (y, ry) = said(f), said(v[-1][0])
            gone = {k + 1: lost(s, y[k] if k < len(y) else collections.Counter()) for k, s in enumerate(x)}
            gone["document"] = lost(rx, ry)
        for page in [*range(1, max([n, *(k for k in gone if k != "document")]) + 1), "document"]:
            d, g = changed.get(page), gone.get(page)
            if d or g:
                figures = "  ".join(who + " " + "/".join(f"{x:.2f}" for x in r) for who, r in zip(("ours", "LibreOffice"), d or []))
                print(f"  {page}: {figures}")
                for k, m in list((g or {}).items())[:o.limit]:
                    print(f"      - {k}{f' x{m}' if m > 1 else ''}")
        result[name] = {"changed": changed, "lost": gone}
    if o.json:
        with open(o.json, "w") as f:
            json.dump(result, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
