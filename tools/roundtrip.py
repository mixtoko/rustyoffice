#!/usr/bin/env python3
"""What a text document or a workbook loses when it goes through other formats and comes back.

  roundtrip.py RUSTYOFFICE_BINARY WORK_DIR FILE... [--via EXT[,EXT...]] [--jobs N] [--list N] [--each] [--json OUT]

Each file is saved with us (`--convert`) as OOXML, then in each format of --via in turn (by default the
OpenDocument one) and as OOXML again, and the content of the first and of the last OOXML is compared: the
format in force of every letter, paragraph and cell once the styles are solved, the numbers of the lists,
tables, sections, fields, notes, comments, changes, form fields, pictures, charts, names, validations,
protection, printing... Files that are already OOXML are taken as they are, so that what only the first
step loses is seen too.

It prints one line per kind of difference: how many times, in how many files, and what it was and is. What
the program said it would lose is printed at the end. For how it looks, use `fidelity.py --save --as EXT`.
Only the standard library; the files are read as data, and nothing is opened on the screen.
"""
import argparse
import collections
import concurrent.futures
import difflib
import json
import os
import posixpath
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

sys.dont_write_bytecode = True
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
import fidelity  # noqa: E402

TEXT, SHEETS = {"docx", "docm", "dotx", "odt", "ott", "fodt", "doc", "rtf"}, {"xlsx", "xlsm", "xltx", "ods", "ots", "fods", "xls", "xlsb", "csv"}
LIMIT = 256 << 20  # of one part of a package
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
MC = "{http://schemas.openxmlformats.org/markup-compatibility/2006}"


def local(e):
    return e.tag.rsplit("}", 1)[-1] if isinstance(e.tag, str) else ""


def attrs(e):
    return {k.rsplit("}", 1)[-1]: v for k, v in e.attrib.items()}


def number(v, default=0.0):
    try:
        return float(v)
    except (TypeError, ValueError):
        return default


class Package:
    def __init__(self, path):
        self.zip = zipfile.ZipFile(path)
        self.names = set(self.zip.namelist())

    def xml(self, name):
        if name not in self.names or self.zip.getinfo(name).file_size > LIMIT:
            return None
        try:
            return ET.fromstring(self.zip.read(name))
        except ET.ParseError:
            return None

    def rels(self, name):
        """{id: (kind, target, is external)}"""
        d, b = posixpath.split(name)
        x = self.xml(f"{d}/_rels/{b}.rels" if d else f"_rels/{b}.rels")
        o = {}
        for r in x if x is not None else []:
            out = r.get("TargetMode") == "External"
            t = r.get("Target", "")
            o[r.get("Id")] = (r.get("Type", "").rsplit("/", 1)[-1], t if out else posixpath.normpath(posixpath.join("/", d, t)).lstrip("/"), out)
        return o

    def properties(self, put):
        for part in ("docProps/core.xml", "docProps/custom.xml"):
            x = self.xml(part)
            for e in x if x is not None else []:
                if local(e) not in ("modified", "created", "lastModifiedBy", "revision", "lastPrinted"):
                    v = "".join(e.itertext()).strip()
                    if v:
                        put("properties", e.get("name") or local(e), v)


class Found:
    """Things of a document: (kind, where, what) -> value. Measures are floats, compared with a margin."""

    def __init__(self):
        self.d = {}
        self.n = collections.Counter()

    def put(self, kind, what, value, where=""):
        self.d[kind, where, what] = value

    def add(self, kind, what, value):
        """One more of a kind: they are told apart by their order."""
        self.put(kind, what, value, self.n[kind, what])
        self.n[kind, what] += 1


# ------------------------------------------------------------------ DOCX

ON = {"b", "i", "caps", "smallCaps", "strike", "dstrike", "vanish", "outline", "shadow", "emboss", "imprint", "noProof", "rtl", "bCs", "iCs", "webHidden", "specVanish",
      "keepNext", "keepLines", "pageBreakBefore", "widowControl", "contextualSpacing", "bidi", "suppressAutoHyphens", "suppressLineNumbers", "snapToGrid", "mirrorIndents",
      "adjustRightInd", "autoSpaceDE", "autoSpaceDN", "kinsoku", "wordWrap", "overflowPunct", "topLinePunct"}
USUAL = {"widowControl": "1", "snapToGrid": "1", "adjustRightInd": "1", "autoSpaceDE": "1", "autoSpaceDN": "1", "kinsoku": "1", "wordWrap": "1", "overflowPunct": "1",
         "sz": 20.0, "szCs": 20.0, "jc": "left", "u": "none", "color": "auto", "vertAlign": "baseline", "w": "100", "highlight": "none", "shd": "none", "line": ("auto", 240.0),
         "textAlignment": "auto", "outlineLvl": "9", "em": "none", "effect": "none", "spacing": 0.0, "position": 0.0, "kern": 0.0}


STYLED = "of the table style"


def on(e):
    return "0" if attrs(e).get("val", "1") in ("0", "false", "off", "none") else "1"


def plain_colour(c):
    c = (c or "auto").upper()
    return "auto" if c in ("AUTO", "000000") else c


def border(e):
    a = attrs(e)
    if a.get("val", "nil") in ("nil", "none"):
        return "none"
    return a["val"], number(a.get("sz")), plain_colour(a.get("color")), number(a.get("space"))


def fill(e):
    a = attrs(e)
    f = a.get("fill", "auto").upper()
    if a.get("val") == "solid":
        f = a.get("color", "auto").upper()
    return "none" if f in ("AUTO", "") else f


def char_props(r):
    o = {}
    for e in r if r is not None else []:
        t, a = local(e), attrs(e)
        if t in ON:
            o[t] = on(e)
        elif t in ("sz", "szCs", "position", "spacing", "kern"):
            o[t] = number(a.get("val"))
        elif t == "rFonts":
            o.update({"font." + k: v for k, v in a.items() if k in ("ascii", "eastAsia", "cs", "asciiTheme")})
        elif t == "lang":
            o.update({"lang." + k: v for k, v in a.items() if k == "val"})
        elif t == "shd":
            o[t] = fill(e)
        elif t == "u":
            o[t] = a.get("val", "single")
            o["u.color"] = plain_colour(a.get("color"))
        elif t == "color":
            o[t] = plain_colour(a.get("val"))
        elif t == "bdr":
            o[t] = border(e)
        elif t in ("highlight", "vertAlign", "w", "em", "effect"):
            o[t] = a.get("val", "")
        elif t not in ("rStyle", "rPrChange", "ins", "del", "lang", "moveFrom", "moveTo"):
            o[t] = " ".join(f"{k}={v}" for k, v in sorted(a.items()))
    return o


def para_props(p):
    o = {}
    for e in p if p is not None else []:
        t, a = local(e), attrs(e)
        if t in ON:
            o[t] = on(e)
        elif t == "ind":
            for k, n in (("left", "left"), ("start", "left"), ("right", "right"), ("end", "right")):
                if k in a:
                    o["ind." + n] = number(a[k])
            if "hanging" in a or "firstLine" in a:
                o["ind.first"] = -number(a["hanging"]) if "hanging" in a else number(a["firstLine"])
        elif t == "spacing":
            for k in ("before", "after"):
                if k in a:
                    o[k] = number(a[k])
                if a.get(k + "Autospacing") in ("1", "true", "on"):
                    o[k] = "auto"
            if "line" in a:
                o["line"] = (a.get("lineRule", "auto"), number(a["line"]))
        elif t == "jc":
            o[t] = {"start": "left", "end": "right"}.get(a.get("val"), a.get("val"))
        elif t == "tabs":
            for x in e:
                b = attrs(x)
                k = ("tabs", round(number(b.get("pos")) / 20))
                kind = {"start": "left", "end": "right", "num": "left"}.get(b.get("val"), b.get("val"))
                o[k] = None if kind == "clear" else (kind, b.get("leader", "none"))
        elif t == "pBdr":
            o.update({"border." + local(x): border(x) for x in e})
        elif t == "shd":
            o[t] = fill(e)
        elif t == "framePr":
            o[t] = " ".join(f"{k}={v}" for k, v in sorted(a.items()) if k in ("dropCap", "lines", "wrap", "hAnchor", "vAnchor"))
        elif t not in ("pStyle", "numPr", "rPr", "sectPr", "pPrChange", "cnfStyle", "divId"):
            o[t] = a.get("val", "")
    return o


def roman(n):
    o = ""
    for v, s in ((1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")):
        while n >= v:
            o, n = o + s, n - v
    return o


def shown(n, kind):
    n = min(max(n, 0), 9999)
    if kind in ("lowerRoman", "upperRoman"):
        return roman(n) if kind[0] == "l" else roman(n).upper()
    if kind in ("lowerLetter", "upperLetter"):
        s = chr(97 + (n - 1) % 26) * ((n - 1) // 26 + 1) if n else ""
        return s if kind[0] == "l" else s.upper()
    return "" if kind == "none" else f"{n:02}" if kind == "decimalZero" else str(n)


class Docx:
    def __init__(self, path):
        self.k = Package(path)
        root = next((t for kind, t, _ in self.k.rels("").values() if kind == "officeDocument"), "word/document.xml")
        self.main, self.base = root, posixpath.dirname(root)
        self.f = Found()
        self.paras = []  # (where, text, props of the paragraph, props of each letter)
        self.styles, self.default = {}, ({}, {})
        x = self.k.xml(self.base + "/styles.xml")
        for s in x if x is not None else []:
            if local(s) == "docDefaults":
                self.default = (para_props(s.find(f"{W}pPrDefault/{W}pPr")), char_props(s.find(f"{W}rPrDefault/{W}rPr")))
            elif local(s) == "style":
                v = lambda n, s=s: None if s.find(W + n) is None else s.find(W + n).get(W + "val")
                self.styles[s.get(W + "styleId")] = {"name": (v("name") or "").lower(), "base": v("basedOn"), "p": para_props(s.find(W + "pPr")), "r": char_props(s.find(W + "rPr")),
                                                     "num": self.num_of(s.find(W + "pPr")), "default": s.get(W + "default") == "1", "kind": s.get(W + "type")}
        self.normal = next((k for k, s in self.styles.items() if s["default"] and s["kind"] == "paragraph"), None)
        self.solved, self.in_styled = {}, False
        self.lists()
        self.rels = {}
        self.read()

    @staticmethod
    def num_of(ppr):
        n = ppr.find(W + "numPr") if ppr is not None else None
        if n is None:
            return None
        v = lambda t: None if n.find(W + t) is None else n.find(W + t).get(W + "val")
        return v("numId"), v("ilvl")

    def lists(self):
        self.abstract, self.nums, self.count, self.used = {}, {}, {}, set()
        x = self.k.xml(self.base + "/numbering.xml")
        level = lambda l: {"kind": self.val(l, "numFmt", "decimal"), "text": self.val(l, "lvlText", ""), "start": int(number(self.val(l, "start", "0"))), "suff": self.val(l, "suff", "tab"),
                           "jc": self.val(l, "lvlJc", "left"), "p": para_props(l.find(W + "pPr")), "r": char_props(l.find(W + "rPr")), "restart": self.val(l, "lvlRestart", "")}
        for e in x if x is not None else []:
            if local(e) == "abstractNum":
                self.abstract[e.get(W + "abstractNumId")] = {l.get(W + "ilvl"): level(l) for l in e.findall(W + "lvl")}
            elif local(e) == "num":
                over = {}
                for o in e.findall(W + "lvlOverride"):
                    s, l = o.find(W + "startOverride"), o.find(W + "lvl")
                    over[o.get(W + "ilvl")] = (None if s is None else int(number(s.get(W + "val"))), None if l is None else level(l))
                self.nums[e.get(W + "numId")] = (self.val(e, "abstractNumId", ""), over)

    @staticmethod
    def val(e, t, default):
        x = e.find(W + t)
        return default if x is None else x.get(W + "val", default)

    def style(self, i):
        """What a style gives with those it comes from: paragraph, letters and list."""
        if i in self.solved:
            return self.solved[i]
        chain, at = [], i
        while at in self.styles and at not in chain and len(chain) < 50:
            chain.append(at)
            at = self.styles[at]["base"]
        p, r, n = {}, {}, None
        for s in reversed(chain):
            p.update(self.styles[s]["p"])
            r.update(self.styles[s]["r"])
            if self.styles[s]["num"]:
                a, b = self.styles[s]["num"], n or (None, None)
                n = (a[0] or b[0], a[1] or b[1])
        self.solved[i] = p, r, n
        return self.solved[i]

    def label(self, num):
        """The number a paragraph of a list shows, and what its level gives."""
        i, l = num[0], num[1] or "0"
        if i in (None, "0") or i not in self.nums:
            return None, {}, {}
        a, over = self.nums[i]
        levels = dict(self.abstract.get(a, {}))
        for k, (_, other) in over.items():
            if other:
                levels[k] = other
        if l not in levels:
            return None, {}, {}
        c = self.count.setdefault(a, {})
        if i not in self.used:
            self.used.add(i)
            for k, (s, _) in over.items():
                if s is not None:
                    c.pop(k, None)
                    levels[k] = dict(levels[k], start=s) if k in levels else levels.get(k)
                    self.count.setdefault((a, "start"), {})[k] = s
        starts = self.count.get((a, "start"), {})
        first = lambda k: starts.get(k, levels[k]["start"]) if k in levels else 1
        c[l] = c[l] + 1 if l in c else first(l)
        for k in list(c):
            if int(k) > int(l):
                del c[k]
        v = levels[l]
        if v["kind"] == "bullet":
            t = "bullet " + v["text"]
        else:
            t = re.sub(r"%(\d)", lambda m: shown(c.get(str(int(m[1]) - 1), first(str(int(m[1]) - 1))), levels.get(str(int(m[1]) - 1), v)["kind"]), v["text"])
        return (t, v["suff"], v["jc"]), v["p"], v["r"]

    # -- walking

    def read(self):
        f, x = self.f, self.k.xml(self.main)
        body = x.find(W + "body") if x is not None else None
        if body is None:
            raise ValueError("no body")
        self.notes = {}
        for kind in ("footnotes", "endnotes", "comments"):
            t = next((t for k, t, _ in self.k.rels(self.main).values() if k == kind), None)
            n = self.k.xml(t) if t else None
            self.notes[kind] = {e.get(W + "id"): (e, t) for e in n} if n is not None else {}
        b = x.find(W + "background")
        f.put("page", "background", "none" if b is None else (b.get(W + "color") or "").upper())
        self.blocks(body, "body", self.main)
        s = body.find(W + "sectPr")
        if s is not None:
            self.section(s)
        for i, (e, part) in self.notes["comments"].items():
            f.add("comment", "", (e.get(W + "author"), e.get(W + "date", "")[:16], self.plain(e)))
            self.blocks(e, "comment", part)
        t = next((t for k, t, _ in self.k.rels(self.main).values() if k == "settings"), None)
        s = self.k.xml(t) if t else None
        for e in s if s is not None else []:
            n = local(e)
            if n in ("rsids", "compat", "zoom", "proofState", "themeFontLang", "clrSchemeMapping", "shapeDefaults", "mathPr", "hdrShapeDefaults", "attachedTemplate", "footnotePr", "endnotePr", "docId",
                     "decimalSymbol", "listSeparator", "characterSpacingControl", "attachedSchema", "defaultTableStyle"):
                continue
            a = attrs(e)
            if n in ("defaultTabStop", "hyphenationZone"):
                if abs(number(a.get("val")) - 715) > 12 and a.get("val") != "0":
                    f.put("settings", n, number(a.get("val")))
            elif n == "docVars":
                f.put("settings", n, tuple(sorted((attrs(v).get("name"), attrs(v).get("val")) for v in e)))
            elif len(e) == 0 and a.get("val") not in ("0", "false"):
                f.put("settings", n, a.get("val", "1").replace("true", "1") if len(a) < 2 else " ".join(f"{k}={v}" for k, v in sorted(a.items()) if k not in ("hash", "salt", "hashValue", "saltValue")))
        for s in self.styles.values():
            if s["kind"] == "paragraph" and s["name"]:
                f.put("style names", s["name"], "there")
        self.k.properties(f.put)

    @staticmethod
    def plain(e):
        return " ".join("".join(t.text or "" for t in p.iter(W + "t")) for p in e.iter(W + "p")).strip()

    def section(self, s):
        """Its own way of saying the usual is not a difference: `pgNumType` decimal, one column..."""
        f, g = self.f, lambda k, v: self.f.add("section", k, v)
        for e in s:
            t, a = local(e), attrs(e)
            if t == "pgSz":
                g("size", (number(a.get("w")), number(a.get("h")), a.get("orient", "portrait")))
            elif t == "pgMar":
                for k, v in a.items():
                    g("margin." + k, number(v))
            elif t == "cols":
                n = [c for c in e if local(c) == "col"]
                g("columns", a.get("num", "1"))
                if a.get("num", "1") != "1":
                    g("columns.space", number(a.get("space")))
                    g("columns.line", a.get("sep", "0"))
                    g("columns.widths", tuple(number(attrs(c).get("w")) for c in n))
            elif t == "pgBorders":
                for x in e:
                    g("border." + local(x), border(x))
            elif t in ("headerReference", "footerReference"):
                part = self.k.rels(self.main).get(e.get(R + "id"), ("", "", 0))[1]
                x = self.k.xml(part)
                if x is not None:
                    g(f"{t}.{a.get('type')}", self.plain(x))
                    self.blocks(x, t[:6], part)
            elif t in ("footnotePr", "endnotePr"):
                for x in e:
                    g(f"{t}.{local(x)}", attrs(x).get("val"))
            elif t in ("docGrid", "textDirection"):
                continue
            elif t == "pgNumType":
                g("page numbers", (a.get("fmt", "decimal"), a.get("start", "")))
            elif t in ("titlePg", "bidi", "rtlGutter", "formProt", "noEndnote"):
                if on(e) == "1":
                    g(t, "1")
            else:
                g(t, " ".join(f"{k}={v}" for k, v in sorted(a.items())))
        if s.find(W + "type") is None:
            g("type", "val=nextPage")
        if s.find(W + "cols") is None:
            g("columns", "1")
        if s.find(W + "pgNumType") is None:
            g("page numbers", ("decimal", ""))

    def blocks(self, e, where, part):
        for x in e:
            t = local(x)
            if t == "p":
                self.para(x, where, part)
            elif t == "tbl":
                self.table(x, where, part)
            elif t == "sdt":
                self.control(x)
                c = x.find(W + "sdtContent")
                if c is not None:
                    self.blocks(c, where, part)
            elif t in ("ins", "del", "moveFrom", "moveTo", "customXml", "smartTag"):
                self.blocks(x, where, part)
            elif t.startswith("bookmarkStart"):
                self.f.put("bookmark", x.get(W + "name"), "there")

    def control(self, x):
        p = x.find(W + "sdtPr")
        o = {}
        for e in p if p is not None else []:
            t, a = local(e), attrs(e)
            if t in ("id", "rPr", "placeholder", "dataBinding"):
                continue
            if t in ("comboBox", "dropDownList"):
                a = tuple((attrs(i).get("displayText"), attrs(i).get("value")) for i in e)
            elif t in ("checkbox", "date"):
                a = tuple(sorted((k, v) for i in [e, *e] for k, v in attrs(i).items() if k in ("val", "fullDate")))
            else:
                a = a.get("val", a.get("docPartGallery", ""))
            o[t] = a
        self.f.add("control", "", tuple(sorted(o.items(), key=str)))

    def table(self, x, where, part):
        f, o = self.f, {}
        p = x.find(W + "tblPr")
        base, margins = {}, {"top": 0.0, "bottom": 0.0, "left": 108.0, "right": 108.0}
        # What a table style gives, which other formats write in each cell, is not solved here.
        styled = p is not None and self.styles.get(self.val(p, "tblStyle", ""), {}).get("base") is not None
        for e in p if p is not None else []:
            t, a = local(e), attrs(e)
            if t in ("tblW", "tblInd", "tblCellSpacing"):
                o[t] = (a.get("type", "dxa"), number(a.get("w"))) if a.get("type") not in ("auto",) else "auto"
            elif t == "jc":
                o[t] = {"start": "left", "end": "right"}.get(a.get("val"), a.get("val"))
            elif t in ("tblCaption", "tblDescription", "bidiVisual"):
                o[t] = a.get("val", "1")
            elif t == "tblpPr":
                o["floating"] = "1"
            elif t == "tblCellMar":
                margins.update({{"start": "left", "end": "right"}.get(local(b), local(b)): number(attrs(b).get("w")) for b in e})
            elif t == "tblBorders":
                base = {local(b): border(b) for b in e}
        o["jc"], o["tblInd"] = o.get("jc", "left"), o.get("tblInd", ("dxa", 0.0))
        g = [number(c.get(W + "w")) for c in x.findall(f"{W}tblGrid/{W}gridCol")]
        o["grid"] = tuple(g)
        rows = [r for r in x.iter(W + "tr") if self.parent_table(x, r)]
        o["rows"] = str(len(rows))
        for k, v in o.items():
            f.add("table", k, v)
        for n, r in enumerate(rows):
            q = r.find(W + "trPr")
            for t in ("tblHeader", "cantSplit"):
                e = q.find(W + t) if q is not None else None
                f.add("row", t, "0" if e is None else on(e))
            h = q.find(W + "trHeight") if q is not None else None
            f.add("row", "height", "none" if h is None else (attrs(h).get("hRule", "atLeast"), number(attrs(h).get("val"))))
            cells = [c for c in r.iter(W + "tc") if self.owner(r, c, "tr")]
            for m, c in enumerate(cells):
                q, a = c.find(W + "tcPr"), {"gridSpan": "1", "vMerge": "none", "shd": "none", "vAlign": "top", "textDirection": "lrTb", **{"margin." + k: STYLED if styled else v for k, v in margins.items()}}
                for side in ("top", "bottom", "left", "right"):
                    inner = {"top": n > 0, "bottom": n < len(rows) - 1, "left": m > 0, "right": m < len(cells) - 1}[side]
                    a["border." + side] = base.get(("insideH" if side in ("top", "bottom") else "insideV") if inner else side, "none")
                for e in q if q is not None else []:
                    t, v = local(e), attrs(e)
                    if t == "tcBorders":
                        a.update({"border." + {"start": "left", "end": "right"}.get(local(b), local(b)): border(b) for b in e})
                    elif t == "tcMar":
                        a.update({"margin." + {"start": "left", "end": "right"}.get(local(b), local(b)): number(attrs(b).get("w")) for b in e})
                    elif t == "shd":
                        a[t] = fill(e)
                    elif t == "vMerge":
                        a[t] = v.get("val", "continue")
                    elif t in ("gridSpan", "vAlign", "textDirection"):
                        a[t] = v.get("val", "")
                if a["vMerge"] == "continue":
                    a = {"vMerge": "continue", "gridSpan": a["gridSpan"]}
                for k, v in a.items():
                    f.add("cell", k, STYLED if styled and v == "none" and k != "vMerge" else v)
                before, self.in_styled = self.in_styled, styled
                self.blocks(c, "cell", part)
                self.in_styled = before

    @staticmethod
    def owner(top, x, tag):
        """Whether `x` is of `top` and not of something nested in it."""
        if not hasattr(top, "_"):
            pass
        for e in top:
            if e is x:
                return True
            if local(e) in ("sdt", "sdtContent", "ins", "del", "customXml", "smartTag") and Docx.owner(e, x, tag):
                return True
        return False

    @staticmethod
    def parent_table(x, r):
        return Docx.owner(x, r, "tbl")

    def para(self, x, where, part):
        f = self.f
        q = x.find(W + "pPr")
        name = self.val(q, "pStyle", None) if q is not None else None
        name = name if name in self.styles else self.normal
        sp, sr, sn = self.style(name)
        own = self.num_of(q)
        num = (own[0] or (sn or (None, None))[0], own[1] or (sn or (None, None))[1]) if own else sn
        if num and not num[1] and sn:
            num = (num[0], sn[1])
        label, lp, lr = self.label(num) if num else (None, {}, {})
        p = dict(self.default[0])
        # The list of the style is under the style; the one of the paragraph, over it.
        for d in (sp, lp) if own else (lp, sp):
            p.update(d)
        p.update(para_props(q))
        base = {**self.default[1], **sr}
        mark = {**base, **char_props(q.find(W + "rPr") if q is not None else None)}
        if label:
            p["number"] = label
            for k in ("b", "i", "color", "sz", "font.ascii"):
                p["number." + k] = {**mark, **lr}.get(k, USUAL.get(k, "0" if k in ON else ""))
        p["style"] = self.styles.get(name, {}).get("name", "") or "normal"
        if self.in_styled:
            own = {**self.style(name)[0], **para_props(q)}
            p.update({k: STYLED for k in ("before", "after", "line", "jc") if k not in own})
            base = {**{k: STYLED for k in ("b", "i", "color", "sz", "caps") if k not in sr}, **base}
            base.update({k: STYLED for k in ("b", "i", "color", "sz", "caps") if k not in sr})
        k = len(self.paras)
        self.paras.append(None)
        self.text, self.look = [], []
        saved = []
        self.inline(x, base, part, where, saved)
        self.paras[k] = (where, "".join(self.text), p, self.look)
        for fn in saved:
            fn()
        s = q.find(W + "sectPr") if q is not None else None
        if s is not None:
            self.section(s)

    def inline(self, x, base, part, where, later):
        f = self.f
        for e in x:
            t = local(e)
            if t == "r":
                q = e.find(W + "rPr")
                s = q.find(W + "rStyle") if q is not None else None
                own = self.style(s.get(W + "val"))[1] if s is not None else {}
                look = {**base, **own, **char_props(q)}
                if s is not None:
                    look["style"] = self.styles.get(s.get(W + "val"), {}).get("name", "")
                if q is not None and q.find(W + "rPrChange") is not None:
                    f.add("change", "format", q.find(W + "rPrChange").get(W + "author"))
                self.run(e, look, part, where, later)
            elif t == "hyperlink":
                r = self.k.rels(part).get(e.get(R + "id"))
                f.add("link", "", (r[1] if r else "") + ("#" + e.get(W + "anchor") if e.get(W + "anchor") else ""))
                self.inline(e, base, part, where, later)
            elif t in ("ins", "del", "moveFrom", "moveTo"):
                f.add("change", {"moveFrom": "del", "moveTo": "ins"}.get(t, t), (e.get(W + "author"), e.get(W + "date", "")[:16], "".join(i.text or "" for i in e.iter() if local(i) in ("t", "delText"))))
                self.inline(e, base, part, where, later)
            elif t == "fldSimple":
                self.field(e.get(W + "instr", ""))
                self.inline(e, base, part, where, later)
            elif t == "sdt":
                self.control(e)
                c = e.find(W + "sdtContent")
                if c is not None:
                    self.inline(c, base, part, where, later)
            elif t in ("smartTag", "customXml", "dir", "bdo"):
                self.inline(e, base, part, where, later)
            elif t == "bookmarkStart":
                f.put("bookmark", e.get(W + "name"), "there")
            elif t in ("oMath", "oMathPara"):
                f.add("equation", "", "".join(i.text or "" for i in e.iter() if local(i) == "t"))
            elif t == "pPr" and e.find(W + "pPrChange") is not None:
                f.add("change", "paragraph", e.find(W + "pPrChange").get(W + "author"))

    def field(self, i):
        i = " ".join(i.split())
        if i:
            self.f.add("field", i.split(" ")[0].upper(), i)

    def run(self, r, look, part, where, later):
        f = self.f
        for e in r:
            t = local(e)
            if t == "AlternateContent":
                c = e.find(MC + "Choice")
                self.run(c if c is not None else (e.find(MC + "Fallback") if e.find(MC + "Fallback") is not None else []), look, part, where, later)
                continue
            s = {"t": e.text or "", "delText": e.text or "", "tab": "\t", "ptab": "\t", "noBreakHyphen": "\u2011", "softHyphen": "\u00ad", "cr": "\n", "sym": "\ufffc"}.get(t)
            if t == "br":
                kind = e.get(W + "type", "textWrapping")
                s = "\n" if kind == "textWrapping" else ""
                if not s:
                    f.add("break", kind, "there")
            if t == "sym":
                f.add("symbol", "", (e.get(W + "font"), (e.get(W + "char") or "").upper()[-2:]))
            if s:
                self.text.append(s)
                self.look.extend([look] * len(s))
            elif t == "fldChar":
                self.code = [] if e.get(W + "fldCharType") == "begin" else getattr(self, "code", [])
                if e.get(W + "fldCharType") in ("separate", "end") and self.code:
                    self.field("".join(self.code))
                    self.code = []
                d = e.find(W + "ffData")
                if d is not None:
                    f.add("old form field", "", tuple((local(i), attrs(i).get("val", "")) for i in d.iter() if len(i) == 0 and local(i) not in ("enabled", "calcOnExit", "sizeAuto")))
            elif t == "instrText":
                self.code = getattr(self, "code", []) + [e.text or ""]
            elif t in ("footnoteReference", "endnoteReference"):
                n = self.notes[t.replace("Reference", "s")].get(e.get(W + "id"))
                if n is not None:
                    self.text.append("\ufff9")
                    self.look.append(look)
                    f.add("note", t[:-9], self.plain(n[0]))
                    later.append(lambda n=n, t=t: self.blocks(n[0], t[:-9], n[1]))
            elif t in ("drawing", "pict", "object"):
                self.drawing(e, t, part, where, later)

    def drawing(self, e, t, part, where, later):
        f = self.f
        box = next((i for i in e if local(i) in ("inline", "anchor")), None)
        o = {"kind": t}
        if box is not None:
            o["kind"] = local(box)
            for i in box:
                a = attrs(i)
                if local(i) == "extent":
                    o["width"], o["height"] = number(a.get("cx")) / 635, number(a.get("cy")) / 635
                elif local(i) == "docPr":
                    o["alt"] = a.get("descr", "")
                    o["title"] = a.get("title", "")
                elif local(i) in ("positionH", "positionV"):
                    o[local(i)] = (a.get("relativeFrom"), *((local(j), number(j.text) / 635 if local(j) == "posOffset" else j.text) for j in i))
                elif local(i).startswith("wrap") and local(i) != "wrapPolygon":
                    o["wrap"] = local(i).replace("Tight", "Square").replace("Through", "Square") + ("" if a.get("wrapText", "bothSides") == "bothSides" else " " + a["wrapText"])
            if local(box) == "anchor":
                o["behind"] = box.get("behindDoc", "0")
        # What a text box has inside is its own.
        stack, seen, texts = [e], collections.Counter(), []
        while stack:
            i = stack.pop()
            n = local(i)
            if n == "Fallback":
                continue
            if n == "txbxContent":
                texts.append(i)
                continue
            if n in ("wsp", "wgp", "pic", "chart", "relIds", "imagedata", "OLEObject", "cxnSp"):
                seen[n] += 1
            if n == "prstGeom":
                f.add("shape", "geometry", i.get("prst"))
            if n in ("srcRect",) and i.attrib:
                f.add("shape", "crop", tuple(number(i.get(k)) / 1000 * 20 for k in "ltrb"))
            if n == "xfrm" and any(i.get(k, "0") not in ("0", "false") for k in ("rot", "flipH", "flipV")):
                f.add("shape", "turn", (number(i.get("rot")) / 60000 * 20, i.get("flipH", "0"), i.get("flipV", "0")))
            if n in ("wsp", "pic"):
                p = next((j for j in i if local(j) == "spPr"), None)
                for j in p if p is not None else []:
                    if local(j) in ("solidFill", "gradFill", "blipFill", "pattFill", "noFill"):
                        c = next((attrs(z).get("val") for z in j.iter() if local(z) in ("srgbClr", "schemeClr")), "")
                        f.add("shape", "fill", (local(j), c))
                    elif local(j) == "ln":
                        c = next((attrs(z).get("val") for z in j.iter() if local(z) in ("srgbClr", "schemeClr")), "")
                        f.add("shape", "line", "none" if any(local(z) == "noFill" for z in j) else (number(j.get("w"), 9525) / 635, c))
                    elif local(j) == "effectLst" and len(j):
                        f.add("shape", "effects", " ".join(local(z) for z in j))
            stack.extend(reversed(list(i)))
        o["content"] = " ".join(f"{k}*{v}" for k, v in sorted(seen.items()))
        for k, v in o.items():
            f.add("drawing", k, v)
        for c in texts:
            later.append(lambda c=c: self.blocks(c, "text box", part))


def compare_docx(a, b, out):
    key = lambda v: [(p[0], " ".join(p[1].split())) for p in v if p[1].strip()]
    pa, pb = [p for p in a.paras if p[1].strip()], [p for p in b.paras if p[1].strip()]
    # Each place on its own: the parts can be in another order.
    for where in sorted({p[0] for p in pa + pb}):
        va, vb = [p for p in pa if p[0] == where], [p for p in pb if p[0] == where]
        for op, i, j, k, l in difflib.SequenceMatcher(None, key(va), key(vb), autojunk=False).get_opcodes():
            if op != "equal":
                for p in range(max(j - i, l - k)):
                    x, y = va[i + p][1] if i + p < j else None, vb[k + p][1] if k + p < l else None
                    out(f"text of {where}", "", x, y)
                continue
            for x, y in zip(va[i:j], vb[k:l]):
                both(x[2], y[2], "paragraph", out, x[1][:40])
                complex_ = any("\u0590" <= c <= "\u08ff" for c in x[1])
                if x[1] != y[1]:
                    out("text", "spaces", x[1], y[1])
                    continue
                done = set()
                for n, (c, d) in enumerate(zip(x[3], y[3])):
                    if c is d or (id(c), id(d)) in done or x[1][n].isspace():
                        continue
                    done.add((id(c), id(d)))
                    if not complex_:
                        c, d = ({k: v for k, v in i.items() if not k.endswith(("Cs", ".cs"))} for i in (c, d))
                    both(c, d, "letters", out, x[1][:40])
    empty = lambda v: sum(not p[1].strip() for p in v)
    if empty(a.paras) != empty(b.paras):
        out("empty paragraphs", "", str(empty(a.paras)), str(empty(b.paras)))


def usual(k, v):
    return v if v is not None else USUAL.get(k, "0" if k in ON else 0.0 if k.__class__ is str and (k.startswith("ind.") or k in ("before", "after")) else "none" if str(k).startswith("border.") else None)


def both(x, y, kind, out, where):
    for k in {**x, **y}:
        v, w = usual(k, x.get(k)), usual(k, y.get(k))
        if not same(v, w):
            out(kind, k if isinstance(k, str) else k[0], v if isinstance(k, str) else (k[1], v), w if isinstance(k, str) else (k[1], w), where)


def same(a, b):
    if a is STYLED or b is STYLED:
        return True
    if isinstance(a, float) and isinstance(b, float):
        return abs(a - b) <= max(3.0, 0.005 * abs(a))
    if isinstance(a, tuple) and isinstance(b, tuple):
        return len(a) == len(b) and all(map(same, a, b))
    return a == b


# ------------------------------------------------------------------ XLSX

S = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
BUILT_IN = {0: "General", 1: "0", 2: "0.00", 3: "#,##0", 4: "#,##0.00", 9: "0%", 10: "0.00%", 11: "0.00E+00", 12: "# ?/?", 13: "# ??/??", 14: "mm-dd-yy", 15: "d-mmm-yy", 16: "d-mmm", 17: "mmm-yy",
            18: "h:mm AM/PM", 19: "h:mm:ss AM/PM", 20: "h:mm", 21: "h:mm:ss", 22: "m/d/yy h:mm", 37: "#,##0 ;(#,##0)", 38: "#,##0 ;[Red](#,##0)", 39: "#,##0.00;(#,##0.00)", 40: "#,##0.00;[Red](#,##0.00)",
            45: "mm:ss", 46: "[h]:mm:ss", 47: "mmss.0", 48: "##0.0E+0", 49: "@"}


def flat(e, skip=()):
    """An element as text, without namespaces and in order."""
    a = " ".join(f"{k}={v}" for k, v in sorted(attrs(e).items()) if k not in skip and k not in ("uid", "id", "space"))
    inside = "".join(flat(i, skip) for i in e if local(i) != "extLst")
    return f"<{local(e)}{' ' + a if a else ''}>{(e.text or '').strip()}{inside}"


def colour(e, theme):
    if e is None:
        return "auto"
    a = attrs(e)
    if "rgb" in a:
        return a["rgb"][-6:].upper()
    if "theme" in a:
        c = theme.get(int(number(a["theme"])), "?")
        t = number(a.get("tint"))
        return c if not t else f"{c}{t:+.2f}"
    return "auto" if a.get("auto") or a.get("indexed") in ("64", "65") else "indexed " + a.get("indexed", "?")


class Xlsx:
    def __init__(self, path):
        self.k, self.f = Package(path), Found()
        k, f = self.k, self.f
        main = next((t for kind, t, _ in k.rels("").values() if kind == "officeDocument"), "xl/workbook.xml")
        wb, rels = k.xml(main), k.rels(main)
        part = lambda kind: next((t for n, t, _ in rels.values() if n == kind), "")
        t = k.xml(part("theme"))
        scheme = next((e for e in t.iter() if local(e) == "clrScheme"), []) if t is not None else []
        colours = [next(iter(e)) for e in scheme if len(e)]
        colours = [(c.get("lastClr") or c.get("val") or "").upper() for c in colours]
        self.theme = dict(enumerate([colours[i] for i in (1, 0, 3, 2, *range(4, len(colours)))])) if len(colours) >= 4 else {}
        x = k.xml(part("sharedStrings"))
        self.strings = [self.rich(e) for e in x] if x is not None else []
        self.read_styles(k.xml(part("styles")))
        self.sheets = []
        for e in wb:
            n = local(e)
            if n == "sheets":
                for s in e:
                    f.put("sheet", "state", s.get("state", "visible"), s.get("name"))
                    self.sheets.append((s.get("name"), rels.get(s.get(R + "id"), ("", "", 0))[1]))
                f.put("sheet", "order", " | ".join(s[0] for s in self.sheets))
            elif n == "definedNames":
                for d in e:
                    a = attrs(d)
                    s = a.get("localSheetId")
                    f.put("name", a.get("name", "").replace("_xlnm.", ""), (norm(d.text or ""), a.get("hidden", "0"), a.get("comment", "")), s or "")
            elif n in ("workbookProtection", "calcPr"):
                a = attrs(e)
                for i in ("lockStructure", "lockWindows", "iterate", "iterateCount", "iterateDelta", "fullPrecision", "calcMode", "workbookPassword", "workbookAlgorithmName"):
                    if a.get(i, "0") != "0":
                        f.put("workbook", i, a[i] if "assword" not in i else "there")
            elif n == "workbookPr" and attrs(e).get("date1904", "0") in ("1", "true"):
                f.put("workbook", "date1904", "1")
        for kind, target, out in rels.values():
            if kind == "externalLink":
                f.add("external book", "", next((r[1].rsplit("/", 1)[-1] for r in k.rels(target).values()), ""))
        for name, target in self.sheets:
            self.sheet(name, target)
        k.properties(f.put)

    def rich(self, e):
        runs = [r for r in e if local(r) == "r"]
        if not runs:
            return "".join(t.text or "" for t in e if local(t) == "t"), ()
        o = []
        for r in runs:
            p = next((i for i in r if local(i) == "rPr"), None)
            v = {local(i): "" for i in ()}
            for i in p if p is not None else []:
                n = local(i)
                if n in ("b", "i", "strike", "u", "vertAlign", "sz", "rFont"):
                    v[n] = i.get("val", "1")
                elif n == "color":
                    v[n] = colour(i, self.theme)
            o.append(("".join(t.text or "" for t in r if local(t) == "t"), v))
        return "".join(t for t, _ in o), tuple((t, tuple(sorted((a, b) for a, b in v.items() if a in ("b", "i", "strike", "u", "vertAlign", "color")))) for t, v in o)

    def read_styles(self, x):
        self.look, self.dxf = [], []
        if x is None:
            return
        g = lambda n: next((e for e in x if local(e) == n), [])
        codes = dict(BUILT_IN)
        codes.update({int(number(e.get("numFmtId"))): e.get("formatCode", "") for e in g("numFmts")})
        fonts, fills, edges = [self.font(e) for e in g("fonts")], [self.fill(e) for e in g("fills")], [self.edges(e) for e in g("borders")]
        get = lambda v, i: v[int(number(i))] if int(number(i)) < len(v) else {}
        self.named = {}
        for e in g("cellStyles"):
            self.named[e.get("xfId")] = e.get("name")
        for e in g("cellXfs"):
            o = {"format": code(codes.get(int(number(e.get("numFmtId"))), "?")), **get(fonts, e.get("fontId")), "fill": get(fills, e.get("fillId")) or "none", **get(edges, e.get("borderId"))}
            for i in e:
                a = attrs(i)
                if local(i) == "alignment":
                    o.update({"align." + k: v for k, v in a.items() if v not in ("0", "general", "bottom", "false")})
                elif local(i) == "protection":
                    o["locked"], o["hidden"] = a.get("locked", "1"), a.get("hidden", "0")
            o["style"] = self.named.get(e.get("xfId"), "Normal")
            if e.get("quotePrefix", "0") in ("1", "true"):
                o["quote"] = "1"
            self.look.append(o)
        for e in g("dxfs"):
            o = {}
            for i in e:
                n = local(i)
                o.update({"numFmt": lambda: {"format": code(i.get("formatCode", ""))}, "font": lambda: {k: v for k, v in self.font(i).items() if k in {"b", "i", "strike", "u", "color"} & ({local(j) for j in i})},
                          "fill": lambda: {"fill": self.fill(i, True)}, "border": lambda: {k: v[0] if isinstance(v, tuple) else v for k, v in self.edges(i).items()}}.get(n, dict)())
            self.dxf.append(tuple(sorted(o.items(), key=str)))

    def font(self, e):
        o = {"b": "0", "i": "0", "strike": "0", "u": "none", "color": "auto", "size": "", "font": "", "vertAlign": "baseline"}
        for i in e:
            n, v = local(i), i.get("val")
            if n in ("b", "i", "strike"):
                o[n] = "0" if v in ("0", "false") else "1"
            elif n in ("u", "vertAlign"):
                o[n] = v or "single"
            elif n == "color":
                o[n] = colour(i, self.theme)
            elif n == "sz":
                o["size"] = f"{number(v):g}"
            elif n == "name":
                o["font"] = v
        if o["color"] in ("000000", self.theme.get(1)):
            o["color"] = "auto"
        return o

    def fill(self, e, dxf=False):
        for i in e:
            if local(i) == "patternFill":
                p = i.get("patternType", "solid" if dxf else "none")
                c = {local(j): colour(j, self.theme) for j in i}
                if p == "none":
                    return "none"
                if p == "solid":
                    return c.get("bgColor" if dxf and "bgColor" in c else "fgColor", "auto")
                return p, c.get("fgColor", "auto"), c.get("bgColor", "auto")
            if local(i) == "gradientFill":
                return "gradient", *(colour(next(iter(j)), self.theme) for j in i if len(j))
        return "none"

    def edges(self, e):
        o = {}
        for i in e:
            n = {"start": "left", "end": "right"}.get(local(i), local(i))
            if n in ("vertical", "horizontal"):
                continue
            c = next((colour(j, self.theme) for j in i), "auto")
            o["border." + n] = (i.get("style"), "auto" if c == "000000" else c) if i.get("style", "none") != "none" else "none"
        d = o.get("border.diagonal", "none")
        o["border.diagonal"] = "none" if d == "none" else (*d, e.get("diagonalUp", "0"), e.get("diagonalDown", "0"))
        return o

    def sheet(self, name, target):
        k, f = self.k, self.f
        x = k.xml(target)
        if x is None:
            return
        rels = k.rels(target)
        put = lambda kind, what, v: f.put(kind, what, v, name)
        shared, last = {}, [0, 0]
        for e in x:
            n, a = local(e), attrs(e)
            if n == "sheetData":
                for r in e:
                    b = attrs(r)
                    i = int(b.get("r", last[0] + 1))
                    last = [i, 0]
                    for t in ("hidden", "outlineLevel", "collapsed"):
                        if b.get(t, "0") not in ("0", "false"):
                            put("rows", f"{t}@{i}", b[t].replace("true", "1"))
                    if b.get("customHeight") in ("1", "true") and "ht" in b:
                        put("rows", f"height@{i}", number(b["ht"]) * 20)
                    for c in r:
                        self.cell(c, i, last, name, shared)
            elif n == "sheetPr":
                for i in e:
                    if local(i) == "tabColor":
                        put("sheet", "tab colour", colour(i, self.theme))
                    elif local(i) in ("pageSetUpPr", "outlinePr"):
                        for p, v in attrs(i).items():
                            put("sheet", p, v.replace("true", "1").replace("false", "0"))
            elif n == "sheetViews":
                for v in list(e)[:1]:
                    for p, w in attrs(v).items():
                        if p in ("showGridLines", "showRowColHeaders", "showZeros", "rightToLeft", "zoomScale", "showFormulas", "view", "tabSelected"):
                            if w not in (("1", "true") if p in ("showGridLines", "showRowColHeaders", "showZeros") else ("0", "false", "100", "normal")):
                                put("view", p, w)
                    for i in v:
                        if local(i) == "pane":
                            put("view", "pane", tuple(i.get(q, "") for q in ("xSplit", "ySplit", "topLeftCell", "state")))
                        elif local(i) == "selection" and i.get("sqref") not in (None, "A1") and v.find(S + "pane") is None:
                            put("view", "selection", i.get("sqref"))
            elif n == "sheetFormatPr":
                if "defaultRowHeight" in a:
                    put("sheet", "default row height", number(a["defaultRowHeight"]) * 20)
            elif n == "cols":
                for c in e:
                    b = attrs(c)
                    if int(b["max"]) - int(b["min"]) > 1000 and "hidden" not in b:
                        continue
                    for i in range(int(b["min"]), min(int(b["max"]), int(b["min"]) + 100) + 1):
                        if "width" in b and b.get("hidden", "0") in ("0", "false"):
                            put("columns", f"width@{i}", number(b["width"]) * 100)
                        for t in ("hidden", "outlineLevel", "collapsed"):
                            if b.get(t, "0") not in ("0", "false"):
                                put("columns", f"{t}@{i}", b[t].replace("true", "1"))
            elif n == "mergeCells":
                put("merged", "", tuple(sorted(c.get("ref") for c in e)))
            elif n == "conditionalFormatting":
                for r in e:
                    b = attrs(r)
                    v = {t: b[t] for t in ("type", "operator", "stopIfTrue", "percent", "bottom", "rank", "text", "timePeriod", "aboveAverage", "stdDev", "equalAverage") if b.get(t, "0") not in ("0", "false")}
                    if "dxfId" in b and int(b["dxfId"]) < len(self.dxf):
                        v["look"] = self.dxf[int(b["dxfId"])]
                    v["inside"] = tuple(norm(i.text or "") if local(i) == "formula" else flat(i, ("indexed", "auto")).replace("=FF", "=") for i in r if local(i) != "extLst")
                    if b.get("type") in ("containsText", "notContainsText", "beginsWith", "endsWith", "containsBlanks", "notContainsBlanks", "containsErrors", "notContainsErrors", "timePeriod"):
                        v.pop("inside")
                    # The rules are told apart by their cells; their order, by priority, goes apart.
                    self.many(name, "conditional format", " ".join(sorted(a.get("sqref", "").split())), v)
            elif n == "dataValidations":
                for d in e:
                    b = attrs(d)
                    v = {t: w for t, w in b.items() if t not in ("sqref", "uid", "allowBlank", "xr") and w not in ("0", "false", "stop", "between")}
                    v["blank"] = b.get("allowBlank", "0").replace("true", "1").replace("false", "0")
                    v.update({local(i): norm(i.text or "") for i in d})
                    self.many(name, "validation", " ".join(sorted(b.get("sqref", "").split())), v)
            elif n == "autoFilter":
                put("filter", a.get("ref"), "".join(flat(i) for i in e))
            elif n in ("sheetProtection",):
                for p, v in a.items():
                    if p in ("hashValue", "saltValue", "password", "spinCount", "algorithmName"):
                        put("protection", "password", "there")
                    else:
                        put("protection", p, v.replace("true", "1").replace("false", "0"))
            elif n == "protectedRanges":
                for p in e:
                    put("protection", "range " + p.get("name", ""), p.get("sqref"))
            elif n in ("pageMargins", "printOptions", "pageSetup"):
                for p, v in a.items():
                    if p != "id":
                        put("page", p, number(v) * 1440 if n == "pageMargins" else v.replace("true", "1").replace("false", "0"))
            elif n == "headerFooter":
                for p in ("differentOddEven", "differentFirst"):
                    if a.get(p, "0") not in ("0", "false"):
                        put("page", p, "1")
                for i in e:
                    if (i.text or "").strip():
                        put("page", local(i), i.text)
            elif n in ("rowBreaks", "colBreaks"):
                put("page", n, " ".join(b.get("id", "") for b in e if b.get("man", "0") in ("1", "true")))
            elif n == "hyperlinks":
                for h in e:
                    b = attrs(h)
                    r = rels.get(h.get(R + "id"), ("", "", 0))[1]
                    put("link", b.get("ref"), (r + ("#" + b["location"] if b.get("location") else ""), b.get("tooltip", "")))
            elif n == "scenarios":
                put("scenarios", "", "".join(flat(i, ("user",)) for i in e))
            elif n == "dataConsolidate":
                put("consolidate", "", flat(e))
            elif n in ("sortState", "ignoredErrors", "phoneticPr", "customSheetViews", "picture", "oleObjects", "controls"):
                put("other", n, "there")
            elif n == "extLst":
                for i in e.iter():
                    if local(i) in ("sparkline", "slicer", "timelineRef"):
                        f.add("extra", local(i), "".join((j.text or "") for j in i) or "there")
                    elif local(i) == "sparklineGroup":
                        f.add("extra", "sparklines", flat(ET.Element("g", {p: v for p, v in attrs(i).items() if p in ("type", "markers", "high", "low", "first", "last", "negative", "displayXAxis", "minAxisType", "maxAxisType") and v not in ("0", "line", "individual")})))
        for kind, t, out in rels.values():
            y = k.xml(t) if not out else None
            if y is None:
                continue
            if kind == "comments":
                who = [e.text or "" for e in y.iter(S + "author")]
                for c in y.iter(S + "comment"):
                    text = "".join(i.text or "" for i in c.iter(S + "t"))
                    put("comment", c.get("ref"), text)
                    put("comment author", c.get("ref"), who[int(number(c.get("authorId")))] if who else "")
            elif kind == "threadedComment":
                for c in y:
                    f.add("threaded comment", c.get("ref"), "".join(i.text or "" for i in c))
            elif kind == "table":
                b = attrs(y)
                put("table", b.get("displayName"), tuple([b.get("ref"), b.get("headerRowCount", "1"), b.get("totalsRowCount", "0")]))
                for c in y.iter(S + "tableColumn"):
                    d = attrs(c)
                    put("table column", f"{b.get('displayName')}[{d.get('name')}]", (d.get("totalsRowFunction", ""), d.get("totalsRowLabel", ""), "".join(norm(i.text or "") for i in c if local(i) == "calculatedColumnFormula")))
                for c in y.iter(S + "tableStyleInfo"):
                    put("table style", b.get("displayName"), flat(c))
                for c in y.iter(S + "autoFilter"):
                    put("table filter", b.get("displayName"), "".join(flat(i) for i in c))
            elif kind == "pivotTable":
                f.add("pivot", "where", (y.get("name"), next((l.get("ref") for l in y if local(l) == "location"), "")))
                for l in y:
                    if local(l) in ("rowFields", "colFields", "pageFields", "dataFields", "pivotTableStyleInfo", "filters", "calculatedItems"):
                        f.add("pivot", local(l), "".join(flat(i, ("baseField", "baseItem", "hier", "numFmtId")) for i in l) or flat(l))
                c = next((c for z, c, _ in k.rels(t).values() if z == "pivotCacheDefinition"), None)
                c = k.xml(c) if c else None
                if c is not None:
                    f.add("pivot", "source", "".join(flat(i) for i in c if local(i) == "cacheSource"))
                    f.add("pivot", "fields", " | ".join(i.get("name", "") for i in c.iter(S + "cacheField")))
            elif kind == "drawing":
                self.drawing(y, t, name)

    def many(self, name, kind, cells, v):
        k = self.f.n[name, kind, cells]
        self.f.n[name, kind, cells] += 1
        for t, w in v.items():
            self.f.put(kind, t, w, f"{name}!{cells} {k}")

    def cell(self, c, row, last, name, shared):
        a = c.attrib
        ref = a.get("r") or f"{letters(last[1])}{row}"
        last[1] = column(ref) + 1
        v = f = None
        rich = ()
        t = a.get("t", "n")
        for i in c:
            n = local(i)
            if n == "v":
                v = i.text or ""
            elif n == "f":
                f = i
            elif n == "is":
                v, rich = self.rich(i)
        if t == "s" and v is not None:
            v, rich = self.strings[int(v)] if int(number(v)) < len(self.strings) else ("?", ())
        put = lambda k, x: self.f.put("cell", k, x, f"{name}!{ref}")
        if v is not None and not (v == "" and f is None):
            put("value", ("number", float(f"{number(v):.12g}") * 1e6) if t == "n" else (("text" if t in ("s", "str", "inlineStr") else t), v))
        if rich:
            put("rich text", rich)
        if f is not None:
            text = f.text or ""
            if f.get("t") == "shared":
                if text:
                    shared[f.get("si")] = (ref, text)
                elif f.get("si") in shared:
                    text = moved(*shared[f.get("si")], ref)
            put("formula", norm(text) + (f" {{{f.get('ref')}}}" if f.get("t") == "array" else ""))
        look = self.look[int(number(a.get("s")))] if int(number(a.get("s"))) < len(self.look) else {}
        for k, x in look.items():
            if x not in ("0", "none", "auto", "", "baseline", "General", "Normal") and not (k == "locked" and x == "1"):
                self.f.put("cell look", k, x, f"{name}!{ref}")

    def drawing(self, y, part, name):
        f, rels = self.f, self.k.rels(part)
        for e in y:
            o = {}
            for i in e.iter():
                n, a = local(i), attrs(i)
                if n in ("from", "to") and n not in o:
                    v = {local(j): j.text for j in i}
                    o[n] = f"{letters(int(number(v.get('col'))))}{int(number(v.get('row'))) + 1}"
                elif n == "cNvPr" and "alt" not in o:
                    o["alt"], o["name"] = a.get("descr", ""), a.get("name", "")
                    o["macro"] = "there" if e.find(".//*[@macro]") is not None and next(j.get("macro") for j in e.iter() if j.get("macro") is not None) else ""
                elif n in ("pic", "sp", "graphicFrame", "grpSp", "cxnSp") and "kind" not in o:
                    o["kind"] = n
                elif n == "hlinkClick" and "link" not in o:
                    o["link"] = rels.get(i.get(R + "id"), ("", "", 0))[1]
                elif n == "prstGeom":
                    o["shape"] = a.get("prst")
                elif n == "t":
                    o["text"] = o.get("text", "") + (i.text or "")
                elif n == "chart" and i.get(R + "id"):
                    self.chart(self.k.xml(rels.get(i.get(R + "id"), ("", "", 0))[1]))
            for k, v in o.items():
                f.add("drawing", k, v)

    def chart(self, x):
        if x is None:
            return
        f = self.f
        kinds = [local(e) for e in x.iter() if local(e).endswith("Chart") and local(e) != "chart"]
        f.add("chart", "kinds", " ".join(kinds))
        text = lambda e: "".join(t.text or "" for t in e.iter() if local(t) == "t")
        for e in x.iter():
            n = local(e)
            if n == "title":
                f.add("chart", "title", text(e))
            elif n == "ser":
                f.add("chart", "series", " ".join(norm(i.text or "") for i in e.iter() if local(i) == "f"))
                f.add("chart", "series colour", next((attrs(j).get("val", "") for i in e if local(i) == "spPr" for j in i.iter() if local(j) in ("srgbClr", "schemeClr")), ""))
                f.add("chart", "trend, errors and labels", " ".join(local(i) for i in e if local(i) in ("trendline", "errBars", "dLbls", "dPt", "marker")))
            elif n in ("grouping", "barDir", "legendPos", "scatterStyle", "dispBlanksAs", "gapWidth", "overlap", "holeSize", "firstSliceAng", "min", "max", "majorUnit", "logBase", "orientation", "crossBetween"):
                f.add("chart", n, attrs(e).get("val", ""))


def letters(c):
    o = ""
    c += 1
    while c:
        c, r = divmod(c - 1, 26)
        o = chr(65 + r) + o
    return o


def column(ref):
    n = 0
    for c in ref:
        if c.isalpha():
            n = n * 26 + ord(c.upper()) - 64
    return n - 1


def moved(origin, text, to):
    dc, dr = column(to) - column(origin), int(re.sub(r"\D", "", to)) - int(re.sub(r"\D", "", origin))

    def go(m):
        if m[1]:
            return m[1]
        return m[2] + (m[3] if m[2] else letters(column(m[3]) + dc)) + m[4] + (m[5] if m[4] else str(int(m[5]) + dr))
    return re.sub(r"(\"[^\"]*\"|'[^']*'|[A-Za-z_.][\w.]*\(|[A-Za-z_]\w{3,}(?![\w(])(?<![0-9]))|(?<![\w.$])(\$?)([A-Za-z]{1,3})(\$?)(\d+)(?![\w(])", go, text)


def norm(f):
    """A formula without what does not change it."""
    f = f.strip().replace("_xlfn.", "").replace("_xlws.", "").replace("_xlpm.", "")
    return re.sub(r"\s+(?=(?:[^\"]*\"[^\"]*\")*[^\"]*$)", "", re.sub(r"'([A-Za-z_]\w*)'!", r"\1!", f)).replace("$", "$")


def code(c):
    """A number format without the marks that change nothing."""
    c = re.sub(r"\\(.)", r"\1", c.replace('"', "").replace("[$-409]", ""))
    return re.sub(r";@$", "", c) or "General"


# ------------------------------------------------------------------ the whole

def read(path):
    return Docx(path) if path.endswith("docx") else Xlsx(path)


def differences(a, b):
    v = []
    out = lambda kind, what, x, y, where="": v.append((kind, what, x, y, where))
    x, y = read(a), read(b)
    if isinstance(x, Docx):
        compare_docx(x, y, out)
    # What only differs in its order is paired first, or one missing would move all the others.
    ordered = lambda f: collections.OrderedDict((k, w) for k, w in f.d.items())
    da, db = ordered(x.f), ordered(y.f)
    counted = {(k[0], k[2]) for k in {**da, **db} if isinstance(k[1], int)}
    for kind, what in sorted(counted, key=str):
        va, vb = ([w for k, w in d.items() if (k[0], k[2]) == (kind, what) and isinstance(k[1], int)] for d in (da, db))
        if len(va) == len(vb):
            pairs = zip(va, vb)
        else:
            q = difflib.SequenceMatcher(None, [str(i) for i in va], [str(i) for i in vb], autojunk=False)
            pairs = [(va[i + p] if i + p < j else None, vb[k + p] if k + p < l else None) for op, i, j, k, l in q.get_opcodes() if op != "equal" for p in range(max(j - i, l - k))]
        for p, q in pairs:
            if not same(p, q):
                out(kind, what, p, q)
    for k in {**da, **db}:
        if not isinstance(k[1], int) and not same(da.get(k), db.get(k)):
            out(k[0], k[2].split("@")[0], da.get(k), db.get(k), f"{k[1]} {k[2]}")
    return v


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("binary")
    a.add_argument("work")
    a.add_argument("files", nargs="+")
    a.add_argument("--via", help="formats it goes through, separated by commas (odt or ods)")
    a.add_argument("--jobs", type=int, default=6)
    a.add_argument("--list", type=int, default=2, help="how many examples of each kind of difference")
    a.add_argument("--each", action="store_true", help="one list per file")
    a.add_argument("--json")
    o = a.parse_args()
    binary, work = os.path.realpath(o.binary), os.path.realpath(o.work)
    os.makedirs(work, exist_ok=True)
    env = fidelity.environment(work)
    said, broken = collections.defaultdict(set), []

    def convert(source, target, name):
        if os.path.exists(target):
            os.remove(target)
        code, error = fidelity.run([binary, "--convert", source, target], env, 180)
        if code or not os.path.exists(target):
            raise ValueError(f"to {os.path.splitext(target)[1]}: {error}")
        for l in error.splitlines():
            said[l.strip()].add(name)

    def one(job):
        i, f = job
        name, ext = os.path.basename(f), os.path.splitext(f)[1][1:].lower()
        if ext not in TEXT | SHEETS:
            return name, None
        home = "docx" if ext in TEXT else "xlsx"
        via = o.via.split(",") if o.via else ["odt" if home == "docx" else "ods"]
        try:
            first = f
            if ext != home:
                first = os.path.join(work, f"{i}.first.{home}")
                convert(f, first, name)
            at = first
            for k, e in enumerate([*via, home]):
                to = os.path.join(work, f"{i}.{k}.{e}")
                convert(at, to, name)
                at = to
            return name, differences(first, at)
        except (ValueError, KeyError, TypeError, IndexError, AttributeError, zipfile.BadZipFile, RecursionError) as e:
            broken.append(f"{name}: {type(e).__name__} {e}")
            return name, None

    with concurrent.futures.ThreadPoolExecutor(o.jobs) as pool:
        rows = [r for r in pool.map(one, enumerate(map(os.path.realpath, o.files))) if r[1] is not None]
    brief = lambda v: "nothing" if v is None else (s if len(s := str(v).replace("\n", "\\n")) < 90 else s[:87] + "...")

    def show(rows):
        kinds = collections.defaultdict(list)
        for name, v in rows:
            for kind, what, x, y, where in v:
                kinds[kind, str(what)].append((name, x, y, where))
        for (kind, what), v in sorted(kinds.items()):
            gone = sum(y is None for _, _, y, _ in v)
            print(f"{kind}{' ' + what if what else ''}: {len(v)} in {len({n for n, *_ in v})} files{f', {gone} lost' if gone else ''}")
            for (x, y), n in collections.Counter((brief(x), brief(y)) for _, x, y, _ in v).most_common(o.list):
                k = next(k for k in v if (brief(k[1]), brief(k[2])) == (x, y))
                print(f"    {n} x  {x}  ->  {y}   ({k[0]}{': ' + brief(k[3]) if k[3] else ''})")

    if o.each:
        for r in rows:
            print(f"\n=== {r[0]}: {len(r[1])}")
            show([r])
    else:
        show(rows)
    print(f"\n{len(rows)} files, {sum(not v for _, v in rows)} the same, {sum(len(v) for _, v in rows)} differences")
    for l, v in sorted(said.items()):
        print(f"said ({len(v)}): {l}")
    for l in broken:
        print("FAILED", l)
    if o.json:
        with open(o.json, "w") as f:
            json.dump({n: [list(map(str, d)) for d in v] for n, v in rows}, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
