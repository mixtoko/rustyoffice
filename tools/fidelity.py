#!/usr/bin/env python3
"""Compares what RustyOffice and LibreOffice show for the same files, worst first.

  fidelity.py RUSTYOFFICE_BINARY WORK_DIR FILE... [--save [--as EXT] | --import] [--jobs N] [--sheets N] [--json OUT]

Without --save: our PDF of each file (`--pdf`) against LibreOffice's.
With --save: each file is opened and saved with us in its own format (`--convert`; the ones we
only read, as OOXML), and LibreOffice's PDF of the saved file is compared with the one of the
original, which shows what saving loses. --as EXT saves all of them in that format (rtf, odt...).
With --import: the files are PDFs; each is converted to ODG with us (`--convert`) and our PDF of
that drawing is compared with the PDF itself, which shows what importing a PDF loses.

For each file: pages of each PDF, words that are not on the same page, words missing from the
whole document and difference between the pages at low resolution. The score is 0 for the same
document and 100 for the worst: 40 for the number of pages, 40 for the words and 20 for the
picture. --sheets N leaves in WORK_DIR/sheets a picture of the N worst files, each page of the
first PDF (ours, or the saved file) above LibreOffice's.

LibreOffice runs with throwaway profiles and with the fonts RustyOffice carries, so that both
have the same letters. Its PDFs are kept in WORK_DIR by content, for the next run. Needs soffice,
pdftotext, pdftoppm and magick. It prints names and figures, never the content of a file.
"""
import argparse
import collections
import concurrent.futures
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys

TEXT_PAGES, IMAGE_PAGES = 200, 12
FONTS = os.path.join(os.path.dirname(os.path.dirname(os.path.realpath(__file__))), "crates", "render", "fonts")
# What each format is saved as; the ones we only read, in the format Save As offers.
SAVED = {"ott": "odt", "ots": "ods", "otp": "odp", "otg": "odg", "fodt": "odt", "fods": "ods", "fodp": "odp", "fodg": "odg",
         "doc": "docx", "rtf": "docx", "xls": "xlsx", "ppt": "pptx"}


def run(cmd, env, limit):
    try:
        r = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=limit)
        return r.returncode, r.stderr.decode("utf-8", "replace").strip()[-200:]
    except subprocess.TimeoutExpired:
        return -1, "timeout"


def environment(work):
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS")}
    for k in ("CONFIG", "STATE", "DATA", "CACHE"):
        env[f"XDG_{k}_HOME"] = os.path.join(work, "xdg", k.lower())
    os.makedirs(env["XDG_CACHE_HOME"], exist_ok=True)
    conf = os.path.join(work, "fonts.conf")
    with open(conf, "w") as f:
        f.write('<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd"><fontconfig>'
                f'<include>/etc/fonts/fonts.conf</include><dir>{FONTS}</dir>'
                f'<cachedir>{env["XDG_CACHE_HOME"]}/fontconfig</cachedir></fontconfig>')
    # PAPERSIZE: LibreOffice takes the paper of documents that do not say it from the locale
    # (Letter in en_US); RustyOffice, A4.
    env.update(FONTCONFIG_FILE=conf, LANG="en_US.UTF-8", LC_ALL="en_US.UTF-8", PAPERSIZE="a4", SAL_USE_VCLPLUGIN="svp", TMPDIR=work)
    return env


def digest(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:20]


def libreoffice(files, work, env, jobs):
    """PDF of each file by LibreOffice, in batches; the ones a batch leaves out, one by one."""
    out = os.path.join(work, "lo")
    links = os.path.join(work, "lo-in")
    os.makedirs(out, exist_ok=True)
    os.makedirs(links, exist_ok=True)
    pdf, pending = {}, {}
    for f in files:
        # The same bytes may be different documents by their extension (empty files).
        k = digest(f) + os.path.splitext(f)[1].replace(".", "-")
        pdf[f] = os.path.join(out, k + ".pdf")
        if not os.path.exists(pdf[f]):
            link = os.path.join(links, k + os.path.splitext(f)[1])
            shutil.copyfile(f, link)
            pending[link] = pdf[f]

    def batch(a):
        n, group = a
        profile = os.path.join(work, f"profile{n}")
        cmd = ["soffice", f"-env:UserInstallation=file://{profile}", "--headless", "--norestore", "--convert-to", "pdf", "--outdir", out]
        run(cmd + group, env, 60 + 20 * len(group))
        for x in group:
            if not os.path.exists(pending[x]):
                run(cmd + [x], env, 120)
        shutil.rmtree(profile, ignore_errors=True)

    p = sorted(pending)
    n = max(1, min(jobs, (len(p) + 3) // 4))
    with concurrent.futures.ThreadPoolExecutor(n) as pool:
        list(pool.map(batch, enumerate(p[i::n] for i in range(n) if p[i::n])))
    shutil.rmtree(links, ignore_errors=True)
    return pdf


def pages(pdf, env):
    """The words of each page."""
    r = subprocess.run(["pdftotext", "-l", str(TEXT_PAGES), pdf, "-"], capture_output=True, env=env, timeout=120)
    text = r.stdout.decode("utf-8", "replace").replace("\u00ad", "").replace("-\n", "")
    return [collections.Counter(re.findall(r"\w+", p.lower())) for p in text.split("\f")[:-1]]


def total(c):
    return sum(c.values())


def pictures(a, b, n, folder, env):
    """Mean difference of the first pages, 0 to 1, over blurred pages: position and colour of what
    is there, not the shape of the letters."""
    os.makedirs(folder, exist_ok=True)
    for x, name in ((a, "a"), (b, "b")):
        subprocess.run(["pdftoppm", "-r", "40", "-l", str(n), "-png", x, os.path.join(folder, name)], capture_output=True, env=env, timeout=180)
    get = lambda p: sorted((f for f in os.listdir(folder) if f.startswith(p + "-")), key=lambda f: int(f[2:-4]))
    va, vb = get("a"), get("b")
    worst, sum_ = 0.0, 0.0
    for x, y in zip(va, vb):
        size = subprocess.run(["magick", "identify", "-format", "%wx%h!", os.path.join(folder, y)], capture_output=True, text=True, env=env).stdout
        r = subprocess.run(["magick", os.path.join(folder, x), "-resize", size, os.path.join(folder, y), "-blur", "0x2", "-compose", "difference",
                            "-composite", "-colorspace", "gray", "-format", "%[fx:mean]", "info:"], capture_output=True, text=True, env=env, timeout=60)
        try:
            d = min(1.0, float(r.stdout) * 12)
        except ValueError:
            d = 1.0
        worst, sum_ = max(worst, d), sum_ + d
    k = max(len(va), len(vb), 1)
    # The worst page weighs as much as the rest: one broken slide is what is noticed.
    return (worst + (sum_ + abs(len(va) - len(vb))) / k) / 2, va, vb


def sheet(folder, va, vb, output, env):
    """The pages of both PDFs, one above the other."""
    n = min(max(len(va), len(vb)), 6)
    args = []
    for v in (va, vb):
        for i in range(n):
            args.append(os.path.join(folder, v[i]) if i < len(v) else "null:")
    subprocess.run(["magick", "montage", *args, "-tile", f"{n}x2", "-geometry", "+4+4", "-background", "#888", output], capture_output=True, env=env, timeout=120)


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("binary")
    a.add_argument("work")
    a.add_argument("files", nargs="+")
    a.add_argument("--save", action="store_true", help="what opening and saving loses")
    a.add_argument("--as", dest="saved_as", metavar="EXT", help="with --save, the format they are saved in")
    a.add_argument("--import", dest="imported", action="store_true", help="what importing a PDF loses")
    a.add_argument("--jobs", type=int, default=6)
    a.add_argument("--sheets", type=int, default=0)
    a.add_argument("--json")
    o = a.parse_args()
    binary, work = os.path.realpath(o.binary), os.path.realpath(o.work)
    files = [os.path.realpath(f) for f in o.files]
    os.makedirs(work, exist_ok=True)
    env = environment(work)
    tmp = os.path.join(work, "saved" if o.save else "imported" if o.imported else "ours")
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)

    def ours(a):
        i, f = a
        ext = os.path.splitext(f)[1][1:].lower()
        out = os.path.join(tmp, f"{i}.{o.saved_as or SAVED.get(ext, ext) if o.save else 'pdf'}")
        if o.imported:
            odg = os.path.join(tmp, f"{i}.odg")
            code, error = run([binary, "--convert", f, odg], env, 120)
            if code != 0 or not os.path.exists(odg):
                return None, error
        code, error = run([binary, "--convert" if o.save else "--pdf", odg if o.imported else f, out], env, 120)
        return out if code == 0 and os.path.exists(out) else None, error

    with concurrent.futures.ThreadPoolExecutor(o.jobs) as pool:
        made = dict(zip(files, pool.map(ours, enumerate(files))))
    if o.imported:
        lo = {f: f for f in files}
    else:
        lo = libreoffice(files + [m[0] for m in made.values() if o.save and m[0]], work, env, o.jobs)

    def compare(a):
        i, f = a
        out, error = made[f]
        r = {"file": f, "pages": [0, 0], "moved": 0, "missing": 0, "words": 0, "picture": 1.0, "score": 100.0, "note": error}
        first = lo.get(out) if o.save and out else out
        if not os.path.exists(lo[f]):
            return dict(r, note="LibreOffice does not open it", score=-1.0)
        if not first or not os.path.exists(first):
            return r
        folder = os.path.join(work, "pages", ("s" if o.save else "i" if o.imported else "o") + str(i))
        shutil.rmtree(folder, ignore_errors=True)
        try:
            x, y = pages(first, env), pages(lo[f], env)
            words = sum(map(total, y))
            moved = sum(total(q - p) for p, q in zip(x, y)) + sum(map(total, y[len(x):]))
            missing = total(sum(y, collections.Counter()) - sum(x, collections.Counter()))
            extra = total(sum(x, collections.Counter()) - sum(y, collections.Counter()))
            picture, va, vb = pictures(first, lo[f], IMAGE_PAGES, folder, env)
        except subprocess.TimeoutExpired:
            return dict(r, note="timeout")
        k = max(len(x), len(y), 1)
        score = 40 * min(1, 2 * abs(len(x) - len(y)) / k) + 40 * min(1, (moved + extra) / max(words, 1)) + 20 * picture
        return dict(r, pages=[len(x), len(y)], moved=moved, missing=missing, extra=extra, words=words, picture=round(picture, 3),
                    score=round(score, 1), folder=folder, a=va, b=vb, note="")

    with concurrent.futures.ThreadPoolExecutor(o.jobs) as pool:
        rows = list(pool.map(compare, enumerate(files)))
    rows.sort(key=lambda r: (-r["score"], r["file"]))
    print("| Score | Pages (first/LO) | Words | On another page | Missing | Extra | Picture | File |\n|---:|---|---:|---:|---:|---:|---:|---|")
    for r in rows:
        print(f"| {r['score']:.1f} | {r['pages'][0]}/{r['pages'][1]} | {r['words']} | {r['moved']} | {r['missing']} | {r.get('extra', 0)} | {r['picture']:.2f} | "
              f"{os.path.basename(r['file'])} {r['note']}|")
    good = [r for r in rows if r["score"] >= 0]
    if good:
        same = sum(r["pages"][0] == r["pages"][1] for r in good)
        print(f"\n{len(good)} files, mean score {sum(r['score'] for r in good) / len(good):.2f}, median {sorted(r['score'] for r in good)[len(good) // 2]:.1f}, "
              f"{same} with the same number of pages, {sum(r['missing'] == 0 and r['words'] >= 0 and r['pages'][0] > 0 for r in good)} with every word")
    if o.sheets:
        d = os.path.join(work, "sheets")
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
        worst = [r for r in rows if r.get("folder")][:o.sheets]
        for k, r in enumerate(worst):
            sheet(r["folder"], r["a"], r["b"], os.path.join(d, f"{k:02}-{os.path.basename(r['file'])}.png"), env)
    if o.json:
        with open(o.json, "w") as f:
            json.dump([{k: v for k, v in r.items() if k not in ("folder", "a", "b")} for r in rows], f, indent=1)
    shutil.rmtree(os.path.join(work, "pages"), ignore_errors=True)


if __name__ == "__main__":
    main()
