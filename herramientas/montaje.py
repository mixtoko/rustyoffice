#!/usr/bin/env python3
"""Montages and optimisation for the README images (run by herramientas/capturas.sh).

  montaje.py DIR                      hero.png and social-preview.png from the screenshots
                                      in DIR, then every PNG in DIR is optimised
  montaje.py DIR --chart RESULTS.md   also performance.png, from the table printed by
                                      herramientas/comparar_libreoffice.py

Needs Pillow; the chart needs matplotlib, the logo rsvg-convert.
"""
import io
import os
import re
import subprocess
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FUENTES = os.path.join(RAIZ, "crates", "dibujo", "fuentes")
OXIDO = "#D9622B"
AZUL = "#3A78C2"


def fuente(nombre, tam):
    return ImageFont.truetype(os.path.join(FUENTES, nombre), tam)


def degradado(w, h, a, b):
    """Diagonal gradient from colour a (top left) to b (bottom right)."""
    base = Image.new("RGB", (w, h), a)
    g = Image.linear_gradient("L")
    mascara = ImageChops.add(g.resize((w, h)), g.transpose(Image.Transpose.TRANSPOSE).resize((w, h)), scale=2)
    return Image.composite(Image.new("RGB", (w, h), b), base, mascara)


def ventana(img, ancho, radio=14):
    """The screenshot scaled to `ancho`, with rounded corners, as RGBA."""
    h = round(img.height * ancho / img.width)
    v = img.convert("RGB").resize((ancho, h), Image.LANCZOS).convert("RGBA")
    m = Image.new("L", v.size, 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, v.width - 1, v.height - 1), radio, fill=255)
    v.putalpha(m)
    return v


def pegar(lienzo, v, x, y, sombra=28):
    s = Image.new("RGBA", (v.width + sombra * 4, v.height + sombra * 4), (0, 0, 0, 0))
    ImageDraw.Draw(s).rounded_rectangle((sombra * 2, sombra * 2, sombra * 2 + v.width, sombra * 2 + v.height), 16, fill=(0, 0, 0, 120))
    s = s.filter(ImageFilter.GaussianBlur(sombra / 1.6))
    lienzo.alpha_composite(s, (x - sombra * 2, y - sombra * 2 + sombra // 2))
    lienzo.alpha_composite(v, (x, y))


def logo(tam):
    svg = os.path.join(RAIZ, "instalacion", "rustyoffice.svg")
    png = subprocess.run(["rsvg-convert", "-w", str(tam), "-h", str(tam), svg], check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


def heroe(d):
    w, h = 1600, 900
    l = degradado(w, h, (15, 27, 51), (24, 58, 110)).convert("RGBA")
    brillo = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(brillo).ellipse((1050, 500, 1900, 1250), fill=(217, 98, 43, 90))
    l.alpha_composite(brillo.filter(ImageFilter.GaussianBlur(120)))
    abrir = lambda n: Image.open(os.path.join(d, n))
    # Back to front: RustyDraw, RustyImpress, RustyCalc, RustyWriter.
    for nombre, x, y, a in [("draw.png", 70, 40, 760), ("impress.png", 790, 40, 760),
                            ("calc.png", 70, 400, 760), ("writer.png", 560, 250, 900)]:
        pegar(l, ventana(abrir(nombre), a), x, y)
    l.convert("RGB").save(os.path.join(d, "hero.png"))


def social(d):
    w, h = 1280, 640
    l = degradado(w, h, (15, 27, 51), (26, 52, 98)).convert("RGBA")
    brillo = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(brillo).ellipse((-200, 380, 500, 900), fill=(217, 98, 43, 80))
    l.alpha_composite(brillo.filter(ImageFilter.GaussianBlur(110)))
    abrir = lambda n: Image.open(os.path.join(d, n))
    pegar(l, ventana(abrir("calc.png"), 720), 690, 70)
    pegar(l, ventana(abrir("writer.png"), 720), 600, 250)
    t = ImageDraw.Draw(l)
    l.alpha_composite(logo(112), (64, 120))
    t.text((64, 250), "RustyOffice", font=fuente("Carlito-Bold.ttf", 84), fill="white")
    t.text((66, 352), "A fast, lightweight office suite", font=fuente("Carlito-Regular.ttf", 36), fill=(214, 224, 238))
    t.text((66, 396), "written in Rust", font=fuente("Carlito-Regular.ttf", 36), fill=(214, 224, 238))
    t.text((66, 470), "Word, Excel and PowerPoint files", font=fuente("Carlito-Regular.ttf", 26), fill=(160, 178, 204))
    t.text((66, 504), "Linux · Windows · macOS · MPL-2.0", font=fuente("Carlito-Regular.ttf", 26), fill=(160, 178, 204))
    l.convert("RGB").save(os.path.join(d, "social-preview.png"))


def grafico(d, resultados):
    """Two bar charts side by side (time and memory), one bar per app and file."""
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib import font_manager
    for f in ("Carlito-Regular.ttf", "Carlito-Bold.ttf"):
        font_manager.fontManager.addfont(os.path.join(FUENTES, f))
    plt.rcParams.update({"font.family": "Carlito", "font.size": 13})
    filas = {}
    with open(resultados) as f:
        for l in f:
            c = [x.strip() for x in l.strip().strip("|").split("|")]
            # File | App | Window | Ready | own mark | PSS | CPU. The chart shows Ready, or
            # RustyOffice's own "drawn" mark when that is later (CPU ticks are 10 ms), and PSS.
            if len(c) == 7 and re.match(r"^[0-9.]+$", c[3]):
                t = max(float(c[3]), float(c[4]) if re.match(r"^[0-9.]+$", c[4]) else 0)
                filas.setdefault(c[0], {})[c[1]] = (t, float(c[5]))
    archivos = [a for a in filas if {"RustyOffice", "LibreOffice"} <= filas[a].keys()]
    nombres = {"report.docx": "Report (docx)", "long-300-pages.docx": "300 pages (docx)", "rows-100k.xlsx": "100,000 rows (xlsx)",
               "pitch.pptx": "Pitch deck (pptx)", "slides-50-photos.pptx": "50 slides, photos (pptx)"}
    fig, ejes = plt.subplots(1, 2, figsize=(12, 0.62 * len(archivos) + 1.6), dpi=110)
    for k, (eje, titulo, unidad, fmt) in enumerate([(ejes[0], "Time until the document is on screen", "s", "{:.2f} s"),
                                                     (ejes[1], "Memory (PSS) with the document open", "MB", "{:.0f} MB")]):
        y = list(range(len(archivos)))[::-1]
        alto = 0.34
        for j, (app, color) in enumerate([("RustyOffice", OXIDO), ("LibreOffice", AZUL)]):
            v = [filas[a][app][k] for a in archivos]
            pos = [p + (alto / 2 + 0.02 if j == 0 else -alto / 2 - 0.02) for p in y]
            eje.barh(pos, v, height=alto, color=color, label=app)
            for p, x in zip(pos, v):
                eje.text(x + max(max(filas[a]["LibreOffice"][k] for a in archivos) * 0.01, 0.001), p, fmt.format(x),
                         va="center", fontsize=11, color="#333a44")
        eje.set_yticks(y, [nombres.get(a, a) for a in archivos])
        eje.set_title(titulo, loc="left", fontsize=15, fontweight="bold", color="#1b1f2a")
        eje.set_xlabel(unidad, color="#5a6472")
        eje.grid(axis="x", color="#e3e6ea", linewidth=1)
        eje.set_axisbelow(True)
        for s in ("top", "right", "left"):
            eje.spines[s].set_visible(False)
        eje.spines["bottom"].set_color("#c9d0d8")
        eje.tick_params(axis="y", length=0)
        eje.set_xlim(0, max(filas[a]["LibreOffice"][k] for a in archivos) * 1.18)
    ejes[0].legend(loc="lower right", frameon=False)
    fig.tight_layout()
    fig.savefig(os.path.join(d, "performance.png"), facecolor="white")


def optimizar(ruta, paleta=True):
    """Rewrites the PNG as a 256-colour palette when that is clearly smaller. Screenshots
    survive it; the montages' soft gradients would band, so they stay in full colour."""
    img = Image.open(ruta).convert("RGB")
    normal = io.BytesIO()
    img.save(normal, "PNG", optimize=True)
    mejor = normal
    if paleta:
        p = io.BytesIO()
        img.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.FLOYDSTEINBERG).save(p, "PNG", optimize=True)
        if p.tell() < normal.tell() * 0.8:
            mejor = p
    with open(ruta, "wb") as f:
        f.write(mejor.getvalue())


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    d = a[0]
    if "--chart" in a:
        grafico(d, a[a.index("--chart") + 1])
    heroe(d)
    social(d)
    for n in sorted(os.listdir(d)):
        if n.endswith(".png"):
            optimizar(os.path.join(d, n), n not in ("hero.png", "social-preview.png", "performance.png"))


if __name__ == "__main__":
    main()
