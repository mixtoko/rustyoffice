#!/usr/bin/env python3
"""Builds crates/render/fonts/Symbols.ttf, the small symbol font bundled with RustyOffice.

The bundled UI font (Carlito) lacks the arrows, triangles, check marks and boxes the interface
uses. Without this font each of them sends the app to fontconfig, which costs 10 to 20 ms
before the first frame. Every outline here is drawn from simple geometry in this script, so
the font is part of RustyOffice and shares its license (MPL-2.0).

Needs fontTools. Run: python3 tools/symbols.py
"""
import math, os
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

EM = 2048
# Centre of Carlito's minus sign: symbols that sit on the math axis are centred on it.
EJE = 620
SALIDA = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "crates", "render", "fonts", "Symbols.ttf")


def area(p):
    return sum(p[i][0] * p[(i + 1) % len(p)][1] - p[(i + 1) % len(p)][0] * p[i][1] for i in range(len(p))) / 2


def lleno(p):
    """Outer contour: clockwise in TrueType (y up)."""
    return p if area(p) < 0 else p[::-1]


def hueco(p):
    return p[::-1] if area(p) < 0 else p


def circulo(cx, cy, r, n=40, ry=None, giro=0.0):
    ry = r if ry is None else ry
    c, s = math.cos(giro), math.sin(giro)
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        x, y = r * math.cos(a), ry * math.sin(a)
        pts.append((cx + x * c - y * s, cy + x * s + y * c))
    return pts


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]


def trazo(pts, g, punta=True):
    """A polyline of width `g` as overlapping convex pieces (filled with the non-zero rule)."""
    out = []
    h = g / 2
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        d = math.hypot(x1 - x0, y1 - y0)
        if d == 0:
            continue
        ux, uy = (x1 - x0) / d, (y1 - y0) / d
        nx, ny = -uy * h, ux * h
        # Square ends half a width long, so pieces overlap at the joins.
        e = h if punta else 0
        a = (x0 - ux * e, y0 - uy * e)
        b = (x1 + ux * e, y1 + uy * e)
        out.append(lleno([(a[0] + nx, a[1] + ny), (b[0] + nx, b[1] + ny), (b[0] - nx, b[1] - ny), (a[0] - nx, a[1] - ny)]))
    # Round joins: a small polygon at every inner vertex.
    for p in pts[1:-1]:
        out.append(lleno(circulo(p[0], p[1], h, 16)))
    return out


def encoger(p, t):
    """The triangle `p` moved inwards by `t` (scaled about its incentre)."""
    (ax, ay), (bx, by), (cx, cy) = p
    a, b, c = math.dist(p[1], p[2]), math.dist(p[0], p[2]), math.dist(p[0], p[1])
    s = a + b + c
    ix, iy = (a * ax + b * bx + c * cx) / s, (a * ay + b * by + c * cy) / s
    r = 2 * abs(area(p)) / s
    k = (r - t) / r
    return [(ix + (x - ix) * k, iy + (y - iy) * k) for x, y in p]


def triangulo(direccion, cx, cy, w, h):
    """Triangle pointing in `direccion` (u, d, l, r); `w` across the base, `h` from base to tip."""
    if direccion == "u":
        return [(cx - w / 2, cy - h / 2), (cx, cy + h / 2), (cx + w / 2, cy - h / 2)]
    if direccion == "d":
        return [(cx - w / 2, cy + h / 2), (cx + w / 2, cy + h / 2), (cx, cy - h / 2)]
    if direccion == "r":
        return [(cx - h / 2, cy - w / 2), (cx - h / 2, cy + w / 2), (cx + h / 2, cy)]
    return [(cx + h / 2, cy - w / 2), (cx - h / 2, cy), (cx + h / 2, cy + w / 2)]


def estrella(cx, cy, R, r):
    return [(cx + (R if i % 2 == 0 else r) * math.cos(math.pi / 2 + i * math.pi / 5), cy + (R if i % 2 == 0 else r) * math.sin(math.pi / 2 + i * math.pi / 5)) for i in range(10)]


def flecha(x0, x1, y, g, cabeza, izquierda=False):
    """Horizontal arrow from x0 to x1 (tip at x1, or at x0 if `izquierda`)."""
    if izquierda:
        return trazo([(x0 + g * 0.4, y), (x1, y)], g) + trazo([(x0 + cabeza, y + cabeza), (x0, y), (x0 + cabeza, y - cabeza)], g)
    return trazo([(x0, y), (x1 - g * 0.4, y)], g) + trazo([(x1 - cabeza, y + cabeza), (x1, y), (x1 - cabeza, y - cabeza)], g)


def doble(x0, x1, y, g, derecha=True, izquierda=False):
    """Double-stroke arrow (⇒, ⇐, ⇔)."""
    sep, cab = 190, 330
    a = x0 + (cab * 0.55 if izquierda else 0)
    b = x1 - (cab * 0.55 if derecha else 0)
    out = trazo([(a, y + sep), (b, y + sep)], g, False) + trazo([(a, y - sep), (b, y - sep)], g, False)
    if derecha:
        out += trazo([(x1 - cab, y + cab + 60), (x1, y), (x1 - cab, y - cab - 60)], g)
    if izquierda:
        out += trazo([(x0 + cab, y + cab + 60), (x0, y), (x0 + cab, y - cab - 60)], g)
    return out


def caja(x0, y0, x1, y1, g):
    return [lleno(rect(x0, y0, x1, y1)), hueco(rect(x0 + g, y0 + g, x1 - g, y1 - g))]


CAJA = (150, -20, 1250, 1080)
MARCA = [(380, 560), (620, 300), (1060, 860)]


def glifos():
    """{code point: (advance, [contours])}."""
    g = {}
    tri = lambda d, adv, w, h, cx=None, cy=EJE: (adv, [lleno(triangulo(d, adv / 2 if cx is None else cx, cy, w, h))])
    # Small triangles: menus, folding.
    g[0x25B4] = tri("u", 1028, 900, 680, cy=580)
    g[0x25BE] = tri("d", 1028, 900, 680, cy=580)
    g[0x25B8] = tri("r", 1028, 900, 680, cy=580)
    g[0x25C2] = tri("l", 1028, 900, 680, cy=580)
    # Large ones.
    g[0x25B2] = tri("u", 1300, 1100, 950, cy=560)
    g[0x25BC] = tri("d", 1300, 1100, 950, cy=560)
    g[0x25B6] = tri("r", 1250, 1100, 950, cy=560)
    g[0x25C0] = tri("l", 1250, 1100, 950, cy=560)
    for cp, d in ((0x25B3, "u"), (0x25BD, "d")):
        t = triangulo(d, 650, 560, 1100, 950)
        g[cp] = (1300, [lleno(t), hueco(encoger(t, 110))])
    g[0x25A0] = (1237, [lleno(rect(129, 0, 1108, 977))])
    rombo = lambda r: [(618, 560 - r), (618 + r, 560), (618, 560 + r), (618 - r, 560)]
    g[0x25C6] = (1237, [lleno(rombo(560))])
    g[0x25C7] = (1237, [lleno(rombo(560)), hueco(rombo(560 - 155))])
    g[0x2605] = (1300, [lleno(estrella(650, 520, 640, 640 * 0.382))])
    g[0x2606] = (1300, [lleno(estrella(650, 520, 640, 640 * 0.382)), hueco(estrella(650, 520, 640 - 3.236 * 100, 640 * 0.382 - 1.236 * 100))])
    # Ballot boxes.
    g[0x2610] = (1400, caja(*CAJA, 115))
    g[0x2611] = (1400, caja(*CAJA, 115) + trazo(MARCA, 150))
    g[0x2612] = (1400, caja(*CAJA, 115) + trazo([(390, 220), (1010, 840)], 130) + trazo([(390, 840), (1010, 220)], 130))
    # Check marks and crosses.
    check = [(220, 600), (520, 260), (1120, 1060)]
    g[0x2713] = (1300, [lleno(p) for p in trazo(check, 140)])
    g[0x2714] = (1300, [lleno(p) for p in trazo(check, 240)])
    x = lambda a, b, w: trazo([(a, a - 60), (b, b - 60)], w) + trazo([(a, b - 60), (b, a - 60)], w)
    g[0x2715] = (1200, [lleno(p) for p in x(260, 940, 120)])
    g[0x2716] = (1200, [lleno(p) for p in x(260, 940, 220)])
    g[0x2717] = (1200, [lleno(p) for p in trazo([(260, 120), (980, 1080)], 140) + trazo([(260, 1000), (960, 160)], 140)])
    g[0x2718] = (1200, [lleno(p) for p in trazo([(260, 120), (980, 1080)], 240) + trazo([(260, 1000), (960, 160)], 240)])
    # Arrows.
    g[0x21B3] = (1500, [lleno(p) for p in trazo([(300, 1150), (300, 380), (1280, 380)], 140) + trazo([(1000, 660), (1300, 380), (1000, 100)], 140)])
    g[0x21B5] = (1500, [lleno(p) for p in trazo([(1200, 1100), (1200, 380), (240, 380)], 140) + trazo([(520, 660), (220, 380), (520, 100)], 140)])
    g[0x21C4] = (1854, [lleno(p) for p in flecha(120, 1730, 860, 130, 280) + flecha(120, 1730, 380, 130, 280, True)])
    g[0x21D2] = (1854, [lleno(p) for p in doble(120, 1730, EJE, 120)])
    g[0x21D0] = (1854, [lleno(p) for p in doble(120, 1730, EJE, 120, False, True)])
    g[0x21D4] = (2300, [lleno(p) for p in doble(120, 2180, EJE, 120, True, True)])
    g[0x27A2] = (1300, [lleno([(150, 80), (1180, EJE), (150, 1160), (420, EJE)])])
    # Pencil (edit), at 45 degrees: body, then a separate point.
    c, s = math.cos(math.pi / 4), math.sin(math.pi / 4)
    rot = lambda pts: [(700 + x * c - y * s, 560 + x * s + y * c) for x, y in pts]
    g[0x270E] = (1400, [lleno(rot(rect(-260, -150, 700, 150))), lleno(rot([(-330, -150), (-330, 150), (-640, 0)]))])
    # Heart: two circles over a point.
    g[0x2665] = (1300, [lleno(circulo(430, 760, 280)), lleno(circulo(870, 760, 280)), lleno([(170, 680), (650, 60), (1130, 680), (650, 900)])])
    # Eighth note.
    g[0x266A] = (1100, [lleno(circulo(380, 220, 250, 40, 175, 0.45)), lleno(rect(560, 240, 680, 1320)), lleno([(680, 1320), (680, 1100), (980, 880), (1000, 1000)])])
    # Shouldered open box: how a non-breaking space is shown.
    g[0x237D] = (1300, [lleno(p) for p in trazo([(200, 520), (200, 120), (1100, 120), (1100, 520)], 110) + trazo([(450, 120), (450, 330), (850, 330), (850, 120)], 110)])
    # Four diamonds.
    d4 = lambda cx, cy, r: [(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)]
    g[0x2756] = (1400, [lleno(d4(700, 560 + 330, 270)), lleno(d4(700, 560 - 330, 270)), lleno(d4(700 + 330, 560, 270)), lleno(d4(700 - 330, 560, 270))])
    # Ellipses and menu bars.
    g[0x22EE] = (600, [lleno(circulo(300, y, 100, 24)) for y in (150, 620, 1090)])
    g[0x22EF] = (1800, [lleno(circulo(x, EJE, 100, 24)) for x in (360, 900, 1440)])
    g[0x2630] = (1400, [lleno(rect(170, y - 65, 1230, y + 65)) for y in (180, 620, 1060)])
    # Prime and non-breaking hyphen, which Carlito lacks.
    g[0x2032] = (452, [lleno([(240, 1380), (400, 1380), (230, 900), (140, 900)])])
    g[0x2011] = (627, [lleno(rect(75, 504, 553, 653))])
    # The keys of a Mac: Shift, Control, Option and Command.
    g[0x21E7] = (1300, [lleno(p) for p in trazo([(650, 1180), (170, 640), (430, 640), (430, 80), (870, 80), (870, 640), (1130, 640), (650, 1180), (170, 640)], 110)])
    g[0x2303] = (1200, [lleno(p) for p in trazo([(220, 700), (600, 1120), (980, 700)], 130)])
    g[0x2325] = (1500, [lleno(p) for p in trazo([(180, 1040), (560, 1040), (980, 160), (1320, 160)], 120) + trazo([(880, 1040), (1320, 1040)], 120)])
    aro = lambda x, y: trazo(circulo(x, y, 145, 20) + circulo(x, y, 145, 20)[:2], 110, False)
    g[0x2318] = (1500, [lleno(p) for p in trazo([(450, 275), (450, 965)], 110) + trazo([(1050, 275), (1050, 965)], 110) + trazo([(305, 420), (1195, 420)], 110) + trazo([(305, 820), (1195, 820)], 110) + aro(305, 275) + aro(1195, 275) + aro(305, 965) + aro(1195, 965)])
    # Same advances as DejaVu Sans, the usual fallback before, so the interface keeps its layout.
    for cp, adv in ((0x2713, 1716), (0x2610, 1836), (0x2611, 1836), (0x2612, 1836), (0x21C4, 1716), (0x270E, 1716), (0x21B3, 1716),
                    (0x25B2, 1575), (0x25BC, 1575), (0x25B6, 1575), (0x25C0, 1575)):
        g[cp] = (adv, centrar(adv, g[cp][1]))
    return g


def centrar(adv, contornos):
    xs = [x for c in contornos for x, _ in c]
    dx = (adv - max(xs) - min(xs)) / 2
    return [[(x + dx, y) for x, y in c] for c in contornos]


def construir():
    g = glifos()
    nombres = [".notdef"] + [f"uni{cp:04X}" for cp in sorted(g)]
    fb = FontBuilder(EM, isTTF=True)
    fb.setupGlyphOrder(nombres)
    fb.setupCharacterMap({cp: f"uni{cp:04X}" for cp in g})
    pens = {}
    p = TTGlyphPen(None)
    for c in (lleno(rect(100, 0, 900, 1300)), hueco(rect(200, 100, 800, 1200))):
        p.moveTo(c[0])
        for q in c[1:]:
            p.lineTo(q)
        p.closePath()
    pens[".notdef"] = p.glyph()
    metricas = {".notdef": (1000, 100)}
    for cp, (adv, contornos) in g.items():
        p = TTGlyphPen(None)
        xs = []
        for c in contornos:
            c = [(round(x), round(y)) for x, y in c]
            xs += [x for x, _ in c]
            p.moveTo(c[0])
            for q in c[1:]:
                p.lineTo(q)
            p.closePath()
        n = f"uni{cp:04X}"
        pens[n] = p.glyph()
        metricas[n] = (adv, min(xs))
    fb.setupGlyf(pens)
    fb.setupHorizontalMetrics(metricas)
    # Same vertical metrics as Carlito, so a symbol never changes a line's height.
    fb.setupHorizontalHeader(ascent=1950, descent=-550)
    fb.setupNameTable({"familyName": "RustyOffice Symbols", "styleName": "Regular", "copyright": "RustyOffice contributors, MPL-2.0", "version": "Version 1.0"})
    fb.setupOS2(sTypoAscender=1536, sTypoDescender=-512, sTypoLineGap=452, usWinAscent=1950, usWinDescent=550, sxHeight=978, sCapHeight=1314, fsType=0)
    fb.setupPost()
    fb.setupHead(unitsPerEm=EM, created=0, modified=0)
    fb.save(SALIDA)
    print(f"{SALIDA}: {len(g)} symbols, {os.path.getsize(SALIDA)} bytes")


if __name__ == "__main__":
    construir()
