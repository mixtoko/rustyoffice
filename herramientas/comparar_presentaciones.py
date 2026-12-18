#!/usr/bin/env python3
"""Compara el PDF de RustyOffice con el de LibreOffice. Solo enseña cifras: ni nombres ni textos.
Uso: comparar_presentaciones.py BINARIO archivo.pptx...   (necesita soffice, pdftotext y pdftoppm)"""
import collections, os, shutil, subprocess, sys, tempfile

def palabras(p, n):
    t = subprocess.run(["pdftotext", "-f", str(n), "-l", str(n), p, "-"], capture_output=True, text=True).stdout
    return collections.Counter(t.split())

def pixeles(p, n):
    b = subprocess.run(["pdftoppm", "-f", str(n), "-l", str(n), "-scale-to-x", "320", "-scale-to-y", "180", "-gray", p], capture_output=True).stdout
    return b[-320 * 180:]

binario, archivos = os.path.abspath(sys.argv[1]), sys.argv[2:]
with tempfile.TemporaryDirectory() as d:
    for i, a in enumerate(archivos, 1):
        c = f"{d}/a.pptx"
        shutil.copy(a, c)
        r = subprocess.run([binario, "--pdf", c, f"{d}/n.pdf"], capture_output=True)
        subprocess.run(["soffice", f"-env:UserInstallation=file://{d}/perfil", "--headless", "--convert-to", "pdf", "--outdir", d, c], capture_output=True)
        if r.returncode or not os.path.exists(f"{d}/a.pdf"):
            print(f"#{i}: no se pudo comparar")
            continue
        n = [int(l.split()[1]) for f in ("n", "a") for l in subprocess.run(["pdfinfo", f"{d}/{f}.pdf"], capture_output=True, text=True).stdout.splitlines() if l.startswith("Pages")]
        faltan = total = 0
        dif = []
        for k in range(1, min(n) + 1):
            x, y = palabras(f"{d}/n.pdf", k), palabras(f"{d}/a.pdf", k)
            total += sum(y.values())
            faltan += sum((y - x).values())
            p, q = pixeles(f"{d}/n.pdf", k), pixeles(f"{d}/a.pdf", k)
            dif.append((sum(abs(u - v) for u, v in zip(p, q)) / max(len(p), 1) / 2.55, k))
        peor = sorted(dif, reverse=True)[:4]
        print(f"#{i}: páginas {n[0]}/{n[1]}, palabras que faltan {faltan} de {total}, diferencia media {sum(x[0] for x in dif) / max(len(dif), 1):.1f} %, peores " + ", ".join(f"p{k} {v:.0f} %" for v, k in peor))
        os.remove(f"{d}/a.pdf")
