#!/usr/bin/env python3
"""Writes the sample documents used for the README screenshots.

Everything is made up and generated here (standard library only), so the files are
deterministic and small:

  samples.py OUT_DIR

writes OUT_DIR/report.docx, budget.xlsx, pitch.pptx and flowchart.odg. The pivot table
of budget.xlsx is added afterwards by RustyCalc's own engine:
`cargo run --example pivot_sample -p spreadsheet -- OUT_DIR/budget.xlsx` (tools/muestras.sh
runs both).
"""
import math
import os
import struct
import sys
import zipfile
import zlib
from xml.sax.saxutils import escape

FECHA = (2026, 12, 1, 9, 0, 0)


def escribir_zip(ruta, partes, primero_sin_comprimir=None):
    """Writes the parts with a fixed date so the output is reproducible."""
    with zipfile.ZipFile(ruta, "w") as z:
        for nombre, datos in partes:
            if isinstance(datos, str):
                datos = datos.encode("utf-8")
            info = zipfile.ZipInfo(nombre, FECHA)
            guardado = nombre == primero_sin_comprimir or nombre.endswith(".png")
            info.compress_type = zipfile.ZIP_STORED if guardado else zipfile.ZIP_DEFLATED
            z.writestr(info, datos)


# ---------------------------------------------------------------- picture

def png(w, h, pixel):
    """A tiny PNG encoder: pixel(x, y) -> (r, g, b)."""
    filas = bytearray()
    for y in range(h):
        filas.append(0)
        for x in range(w):
            filas.extend(pixel(x, y))
    trozo = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + trozo(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + trozo(b"IDAT", zlib.compress(bytes(filas), 9)) + trozo(b"IEND", b""))


def mezcla(a, b, t):
    t = max(0.0, min(1.0, t))
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def paisaje(w=480, h=300):
    """A flat-style landscape: sky, sun, three rows of hills and a field of solar panels."""
    cielo_a, cielo_b = (255, 183, 120), (120, 170, 235)
    sol = (w * 0.72, h * 0.38, h * 0.13)
    colinas = [
        (0.55, 0.06, 0.013, 1.0, (122, 160, 196)),
        (0.66, 0.05, 0.021, 2.1, (74, 128, 120)),
        (0.78, 0.04, 0.017, 4.0, (46, 98, 78)),
    ]

    def pixel(x, y):
        c = mezcla(cielo_b, cielo_a, y / (h * 0.7))
        d = math.hypot(x - sol[0], y - sol[1])
        if d < sol[2]:
            c = (255, 236, 170)
        elif d < sol[2] * 1.6:
            c = mezcla((255, 220, 160), c, (d - sol[2]) / (sol[2] * 0.6))
        for base, amp, frec, fase, color in colinas:
            borde = h * (base - amp * math.sin(x * frec + fase) - amp * 0.5 * math.sin(x * frec * 2.7 + fase))
            if y >= borde:
                c = mezcla(color, (20, 50, 40), (y - borde) / (h * 0.9))
        # Solar panels: tilted dark blue rows on the front hill.
        if y > h * 0.84:
            fila = int((y - h * 0.84) / 9)
            dentro = (y - h * 0.84) % 9 < 6 and (x + fila * 5) % 46 < 40
            if dentro:
                c = mezcla((40, 70, 140), (90, 140, 210), ((x + fila * 5) % 46) / 40)
        return c

    return png(w, h, pixel)


# ---------------------------------------------------------------- shared XML bits

CAB = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
PKG = "http://schemas.openxmlformats.org/package/2006/relationships"
RT = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def rels(lista):
    s = "".join(f'<Relationship Id="{i}" Type="{RT}/{t}" Target="{d}"/>' for i, t, d in lista)
    return f'{CAB}<Relationships xmlns="{PKG}">{s}</Relationships>'


def tipos(defecto, partes):
    d = "".join(f'<Default Extension="{e}" ContentType="{t}"/>' for e, t in
                [("rels", "application/vnd.openxmlformats-package.relationships+xml"), ("xml", "application/xml")] + defecto)
    p = "".join(f'<Override PartName="/{n}" ContentType="{t}"/>' for n, t in partes)
    return f'{CAB}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">{d}{p}</Types>'


def nucleo(titulo, autor="RustyOffice samples"):
    return (f'{CAB}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" '
            'xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" '
            'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">'
            f'<dc:title>{escape(titulo)}</dc:title><dc:creator>{escape(autor)}</dc:creator>'
            '<dcterms:created xsi:type="dcterms:W3CDTF">2026-12-01T09:00:00Z</dcterms:created>'
            '</cp:coreProperties>')


CORE = "application/vnd.openxmlformats-package.core-properties+xml"
OFF = "application/vnd.openxmlformats-officedocument"


def columna(c):
    s = ""
    c += 1
    while c:
        c, r = divmod(c - 1, 26)
        s = chr(65 + r) + s
    return s


def grafico_columnas(categorias, series, ref_hoja=None, titulo=None, colores=None, fuente="Calibri", lineas=False):
    """A clustered column chart (or a line chart) with cached values.
    series: [(name, [values], (name_ref, values_ref) or None)]"""
    colores = colores or ["1A6FD4", "1F9D63", "E8590C", "F2B705", "7B4FD6", "0FA3B1"]
    cat_ref = ref_hoja
    puntos_cat = "".join(f'<c:pt idx="{i}"><c:v>{escape(c)}</c:v></c:pt>' for i, c in enumerate(categorias))
    ser = ""
    for k, (nombre, valores, refs) in enumerate(series):
        cache_v = "".join(f'<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>' for i, v in enumerate(valores))
        if refs:
            tx = f'<c:tx><c:strRef><c:f>{refs[0]}</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{escape(nombre)}</c:v></c:pt></c:strCache></c:strRef></c:tx>'
            cat = f'<c:cat><c:strRef><c:f>{cat_ref}</c:f><c:strCache><c:ptCount val="{len(categorias)}"/>{puntos_cat}</c:strCache></c:strRef></c:cat>'
            val = f'<c:val><c:numRef><c:f>{refs[1]}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{len(valores)}"/>{cache_v}</c:numCache></c:numRef></c:val>'
        else:
            tx = f'<c:tx><c:v>{escape(nombre)}</c:v></c:tx>'
            cat = f'<c:cat><c:strLit><c:ptCount val="{len(categorias)}"/>{puntos_cat}</c:strLit></c:cat>'
            val = f'<c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val="{len(valores)}"/>{cache_v}</c:numLit></c:val>'
        color = colores[k % len(colores)]
        if lineas:
            guion = '<a:prstDash val="dash"/>' if k else ""
            simbolo = "none" if k else "circle"
            ser += (f'<c:ser><c:idx val="{k}"/><c:order val="{k}"/>{tx}'
                    f'<c:spPr><a:ln w="31750" cap="rnd"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill>'
                    f'{guion}</a:ln></c:spPr>'
                    f'<c:marker><c:symbol val="{simbolo}"/><c:size val="6"/>'
                    f'<c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr></c:marker>'
                    f'{cat}{val}<c:smooth val="0"/></c:ser>')
        else:
            ser += (f'<c:ser><c:idx val="{k}"/><c:order val="{k}"/>{tx}'
                    f'<c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr>'
                    f'<c:invertIfNegative val="0"/>{cat}{val}</c:ser>')
    texto = lambda tam, color, negrita="0": (f'<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{tam}" b="{negrita}">'
                                             f'<a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="{fuente}"/></a:defRPr></a:pPr>'
                                             '<a:endParaRPr lang="en-US"/></a:p></c:txPr>')
    tit = ""
    if titulo:
        tit = (f'<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1400" b="1"/></a:pPr>'
               f'<a:r><a:rPr lang="en-US" sz="1400" b="1"><a:solidFill><a:srgbClr val="404040"/></a:solidFill><a:latin typeface="{fuente}"/></a:rPr>'
               f'<a:t>{escape(titulo)}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/>')
    rejilla = '<c:majorGridlines><c:spPr><a:ln w="6350"><a:solidFill><a:srgbClr val="E3E6EA"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>'
    sin_linea = '<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>'
    return (f'{CAB}<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" '
            'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
            f'xmlns:r="{RT}"><c:roundedCorners val="0"/><c:chart>{tit}<c:plotArea><c:layout/>'
            + (f'<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{ser}<c:marker val="1"/>'
               '<c:axId val="1001"/><c:axId val="1002"/></c:lineChart>' if lineas else
               f'<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{ser}'
               '<c:gapWidth val="80"/><c:overlap val="-10"/><c:axId val="1001"/><c:axId val="1002"/></c:barChart>') +
            f'<c:catAx><c:axId val="1001"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/>'
            f'<c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/>'
            f'<c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="BFC5CC"/></a:solidFill></a:ln></c:spPr>{texto(1000, "595959")}'
            '<c:crossAx val="1002"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx>'
            f'<c:valAx><c:axId val="1002"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/>{rejilla}'
            f'<c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/>'
            f'{sin_linea}{texto(1000, "595959")}<c:crossAx val="1001"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx>'
            f'</c:plotArea><c:legend><c:legendPos val="b"/><c:overlay val="0"/>{texto(1000, "404040")}</c:legend>'
            '<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart>'
            '<c:spPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>'
            '</c:chartSpace>')


# ---------------------------------------------------------------- RustyWriter: report.docx

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
NS_W = (f'xmlns:w="{W}" xmlns:r="{RT}" '
        'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" '
        'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
        'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" '
        'xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" '
        'xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" '
        'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" '
        'xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"')

AZUL = "1A5FB4"
AZUL_OSCURO = "12355B"
NARANJA = "D9622B"


def r(texto, rpr=""):
    esp = ' xml:space="preserve"' if texto != texto.strip() else ""
    return f'<w:r>{"<w:rPr>" + rpr + "</w:rPr>" if rpr else ""}<w:t{esp}>{escape(texto)}</w:t></w:r>'


def p(contenido, estilo=None, ppr=""):
    est = f'<w:pStyle w:val="{estilo}"/>' if estilo else ""
    return f'<w:p><w:pPr>{est}{ppr}</w:pPr>{contenido}</w:p>'


def ins(texto, i, autor="Daniel Okafor"):
    return f'<w:ins w:id="{i}" w:author="{autor}" w:date="2026-11-30T10:12:00Z">{r(texto)}</w:ins>'


def borrado(texto, i, autor="Daniel Okafor"):
    esp = ' xml:space="preserve"' if texto != texto.strip() else ""
    return f'<w:del w:id="{i}" w:author="{autor}" w:date="2026-11-30T10:12:00Z"><w:r><w:delText{esp}>{escape(texto)}</w:delText></w:r></w:del>'


def mr(t, normal=False):
    sty = '<m:rPr><m:sty m:val="p"/></m:rPr>' if normal else ""
    return f'<m:r>{sty}<w:rPr><w:rFonts w:ascii="Cambria Math" w:hAnsi="Cambria Math"/></w:rPr><m:t>{escape(t)}</m:t></m:r>'


def msub(base, sub):
    return f'<m:sSub><m:e>{base}</m:e><m:sub>{sub}</m:sub></m:sSub>'


def mfrac(num, den):
    return f'<m:f><m:num>{num}</m:num><m:den>{den}</m:den></m:f>'


def ecuaciones():
    cagr = (mr("CAGR", True) + mr("=") +
            '<m:sSup><m:e><m:d><m:e>' + mfrac(msub(mr("V"), mr("2026")), msub(mr("V"), mr("2022"))) +
            '</m:e></m:d></m:e><m:sup>' + mfrac(mr("1"), mr("n")) + '</m:sup></m:sSup>' + mr("−1"))
    energia = (mr("E") + mr("=") +
               '<m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub>' + mr("i=1") + '</m:sub><m:sup>' + mr("N") + '</m:sup><m:e>' +
               msub(mr("P"), mr("i")) + mr("·") + msub(mr("H"), mr("i")) + mr("·") + mr("η") + '</m:e></m:nary>')
    return [f'<w:p><w:pPr><w:jc w:val="center"/></w:pPr><m:oMathPara><m:oMath>{e}</m:oMath></m:oMathPara></w:p>' for e in (cagr, energia)]


def imagen_en_linea(rid, w_emu, h_emu, ident, nombre, alt):
    return (f'<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w_emu}" cy="{h_emu}"/>'
            f'<wp:docPr id="{ident}" name="{nombre}" descr="{escape(alt)}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">'
            f'<pic:pic><pic:nvPicPr><pic:cNvPr id="{ident}" name="{nombre}"/><pic:cNvPicPr/></pic:nvPicPr>'
            f'<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
            f'<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w_emu}" cy="{h_emu}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr>'
            '</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')


def caja_anclada(ident, x_emu, y_emu, w_emu, h_emu, relleno, parrafos, prst="roundRect"):
    """A floating shape with text, square wrapping, positioned from the margin."""
    return (f'<w:r><w:drawing><wp:anchor distT="91440" distB="91440" distL="182880" distR="0" simplePos="0" relativeHeight="2" '
            f'behindDoc="0" locked="0" layoutInCell="1" allowOverlap="0"><wp:simplePos x="0" y="0"/>'
            f'<wp:positionH relativeFrom="margin"><wp:posOffset>{x_emu}</wp:posOffset></wp:positionH>'
            f'<wp:positionV relativeFrom="paragraph"><wp:posOffset>{y_emu}</wp:posOffset></wp:positionV>'
            f'<wp:extent cx="{w_emu}" cy="{h_emu}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/>'
            f'<wp:docPr id="{ident}" name="Key fact"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">'
            f'<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w_emu}" cy="{h_emu}"/></a:xfrm>'
            f'<a:prstGeom prst="{prst}"><a:avLst><a:gd name="adj" fmla="val 10000"/></a:avLst></a:prstGeom>'
            f'<a:solidFill><a:srgbClr val="{relleno}"/></a:solidFill><a:ln><a:noFill/></a:ln></wps:spPr>'
            f'<wps:txbx><w:txbxContent>{parrafos}</w:txbxContent></wps:txbx>'
            '<wps:bodyPr lIns="137160" tIns="91440" rIns="137160" bIns="91440" anchor="ctr"/></wps:wsp>'
            '</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>')


def tabla_cifras():
    filas = [
        ("Metric", "2025", "2026", "Change"),
        ("Installed capacity (MWp)", "18.4", "26.9", "+46%"),
        ("Energy generated (GWh)", "21.7", "31.2", "+44%"),
        ("Member households", "3,150", "4,420", "+40%"),
        ("CO₂ avoided (tonnes)", "9,800", "14,100", "+44%"),
        ("Average bill saving per home", "$212", "$247", "+17%"),
        ("Community fund grants", "$84,000", "$131,500", "+57%"),
    ]
    anchos = [4200, 1600, 1600, 1600]
    borde = f'<w:top w:val="single" w:sz="4" w:color="C9D3DF"/><w:bottom w:val="single" w:sz="4" w:color="C9D3DF"/>'
    xml = ('<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/><w:jc w:val="center"/>'
           f'<w:tblBorders>{borde}<w:insideH w:val="single" w:sz="4" w:color="C9D3DF"/></w:tblBorders>'
           '<w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="120" w:type="dxa"/><w:bottom w:w="60" w:type="dxa"/><w:right w:w="120" w:type="dxa"/></w:tblCellMar>'
           '<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr>'
           '<w:tblGrid>' + "".join(f'<w:gridCol w:w="{a}"/>' for a in anchos) + '</w:tblGrid>')
    for k, fila in enumerate(filas):
        cab = k == 0
        trpr = '<w:trPr><w:tblHeader/></w:trPr>' if cab else ""
        xml += f'<w:tr>{trpr}'
        for c, valor in enumerate(fila):
            relleno = AZUL if cab else ("EEF3F9" if k % 2 == 0 else "FFFFFF")
            rpr = '<w:b/><w:color w:val="FFFFFF"/>' if cab else ('<w:b/><w:color w:val="1F7A4D"/>' if c == 3 else "")
            jc = "left" if c == 0 else "right"
            xml += (f'<w:tc><w:tcPr><w:tcW w:w="{anchos[c]}" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{relleno}"/></w:tcPr>'
                    f'<w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:jc w:val="{jc}"/></w:pPr>{r(valor, rpr)}</w:p></w:tc>')
        xml += '</w:tr>'
    return xml + '</w:tbl>'


def informe(ruta):
    vinetas = lambda t: p(t, "ListParagraph", '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>')
    dato = ('<w:p><w:pPr><w:spacing w:after="0"/><w:jc w:val="center"/></w:pPr>'
            '<w:r><w:rPr><w:b/><w:color w:val="FFFFFF"/><w:sz w:val="56"/></w:rPr><w:t>+46%</w:t></w:r></w:p>'
            '<w:p><w:pPr><w:spacing w:after="0"/><w:jc w:val="center"/></w:pPr>'
            '<w:r><w:rPr><w:color w:val="FFFFFF"/><w:sz w:val="20"/></w:rPr><w:t>solar capacity in one year</w:t></w:r></w:p>')
    cuerpo = [
        p(r("ANNUAL REPORT 2026", f'<w:b/><w:color w:val="{NARANJA}"/><w:spacing w:val="40"/><w:sz w:val="22"/>'), None, '<w:spacing w:after="40"/>'),
        p(r("Helios Community Solar"), "Title"),
        p(r("Clean energy owned by the people who use it"), "Subtitle"),
        p(caja_anclada(10, 4114800, 0, 1645920, 1188720, NARANJA, dato) +
          r("Helios is a cooperative of 4,420 households that builds and runs solar farms on "
            "unused land around the valley. This report sums up a year in which we connected two new sites, ") +
          borrado("almost ", 1) + ins("more than ", 2) +
          r("doubled our community fund and kept the average member bill ") +
          '<w:commentRangeStart w:id="0"/>' + r("17% lower than last year") + '<w:commentRangeEnd w:id="0"/>' +
          '<w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="0"/></w:r>' + r(".")),
        p(r("1. Highlights"), "Heading1"),
        vinetas(r("Two new sites: ") + r("Mill Creek", "<w:b/>") + r(" (5.2 MWp) and ") + r("Old Quarry", "<w:b/>") + r(" (3.3 MWp), both on time and under budget.")),
        vinetas(r("A 2 MWh battery at Mill Creek now shifts midday output to the evening peak.")),
        vinetas(r("Member turnout at the general assembly reached 61%, the highest since 2019.")),
        vinetas(r("$131,500 in grants to local schools, the food bank and the youth football club.")),
        p(imagen_en_linea("rIdImg", 4206240, 2628900, 11, "Picture 1", "Rows of solar panels on a green hill at sunset"), None, '<w:jc w:val="center"/><w:spacing w:before="120" w:after="60"/>'),
        p(r("Figure 1. The Old Quarry site at sunset, two weeks after connection."), "Caption"),
        p(r("2. Key figures"), "Heading1"),
        p(r("Every figure below comes from the meters at each site and from the audited accounts. "
            "Change is measured against the 2025 report.")),
        tabla_cifras(),
        p(r("3. How we measure growth"), "Heading1"),
        p(r("Capacity grows in steps, so we report the compound annual growth rate over the last four years, "
            "where ") + r("V", "<w:i/>") + r(" is the installed capacity at the end of each year and ") + r("n", "<w:i/>") + r(" the number of years:")),
        ecuaciones()[0],
        p(r("Yearly energy is the sum over every array of its peak power ") + r("P", "<w:i/>") +
          r(", its equivalent sun hours ") + r("H", "<w:i/>") + r(" and the inverter efficiency η:")),
        ecuaciones()[1],
        p(r("3.1 Outlook for 2027"), "Heading2"),
        p(r("The board will ask the assembly to approve a third site and a second battery. If both go ahead, "
            "Helios will cover the yearly electricity use of every member household for the first time.")),
    ]
    sect = ('<w:sectPr><w:headerReference w:type="default" r:id="rIdHdr"/><w:footerReference w:type="default" r:id="rIdFtr"/>'
            '<w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1300" w:right="1300" w:bottom="1300" w:left="1300" w:header="600" w:footer="600" w:gutter="0"/></w:sectPr>')
    documento = f'{CAB}<w:document {NS_W}><w:body>{"".join(cuerpo)}{sect}</w:body></w:document>'

    def estilo(i, nombre, ppr="", rpr="", tipo="paragraph", base="Normal", sig="Normal"):
        b = f'<w:basedOn w:val="{base}"/>' if base and i != base else ""
        return (f'<w:style w:type="{tipo}" w:styleId="{i}"><w:name w:val="{nombre}"/>{b}<w:next w:val="{sig}"/><w:qFormat/>'
                f'<w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>')

    estilos = (f'{CAB}<w:styles {NS_W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/>'
               '<w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault>'
               '<w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>'
               + estilo("Normal", "Normal", base=None, rpr='<w:color w:val="262A30"/>')
               + estilo("Title", "Title", '<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>', f'<w:b/><w:color w:val="{AZUL_OSCURO}"/><w:sz w:val="64"/>')
               + estilo("Subtitle", "Subtitle", '<w:pBdr><w:bottom w:val="single" w:sz="12" w:space="8" w:color="' + NARANJA + '"/></w:pBdr><w:spacing w:after="280"/>',
                        '<w:i/><w:color w:val="5A6472"/><w:sz w:val="30"/>')
               + estilo("Heading1", "heading 1", f'<w:keepNext/><w:spacing w:before="360" w:after="120"/><w:outlineLvl w:val="0"/>',
                        f'<w:b/><w:color w:val="{AZUL}"/><w:sz w:val="34"/>')
               + estilo("Heading2", "heading 2", f'<w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="1"/>',
                        f'<w:b/><w:color w:val="{NARANJA}"/><w:sz w:val="26"/>')
               + estilo("Caption", "caption", '<w:jc w:val="center"/><w:spacing w:after="240"/>', '<w:i/><w:color w:val="5A6472"/><w:sz w:val="18"/>')
               + estilo("ListParagraph", "List Paragraph", '<w:ind w:left="720"/><w:spacing w:after="80"/>')
               + estilo("Header", "header", '<w:jc w:val="right"/><w:spacing w:after="0"/>', '<w:color w:val="7A8594"/><w:sz w:val="18"/>')
               + estilo("Footer", "footer", '<w:jc w:val="center"/><w:spacing w:after="0"/>', '<w:color w:val="7A8594"/><w:sz w:val="18"/>')
               + estilo("CommentText", "annotation text", rpr='<w:sz w:val="20"/>')
               + '<w:style w:type="character" w:styleId="CommentReference"><w:name w:val="annotation reference"/><w:rPr><w:sz w:val="16"/></w:rPr></w:style>'
               + '</w:styles>')
    numeracion = (f'{CAB}<w:numbering {NS_W}><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>'
                  f'<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="●"/><w:lvlJc w:val="left"/>'
                  f'<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:color w:val="{NARANJA}"/><w:sz w:val="18"/></w:rPr></w:lvl>'
                  '</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>')
    comentarios = (f'{CAB}<w:comments {NS_W}><w:comment w:id="0" w:author="Maya Chen" w:date="2026-11-28T16:40:00Z" w:initials="MC">'
                   '<w:p><w:pPr><w:pStyle w:val="CommentText"/></w:pPr><w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:annotationRef/></w:r>'
                   + r("Check against the final billing export before we print. Finance quoted 16.8% last week.") +
                   '</w:p></w:comment></w:comments>')
    ajustes = f'{CAB}<w:settings {NS_W}><w:trackRevisions/><w:defaultTabStop w:val="720"/><w:compat/></w:settings>'
    cabecera = (f'{CAB}<w:hdr {NS_W}>' + p(r("Helios Community Solar  ·  Annual Report 2026"), "Header") + '</w:hdr>')
    campo = lambda instr: (f'<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {instr} </w:instrText></w:r>'
                           '<w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>')
    pie = f'{CAB}<w:ftr {NS_W}>' + p(r("Page ") + campo("PAGE") + r(" of ") + campo("NUMPAGES"), "Footer") + '</w:ftr>'
    wml = OFF + ".wordprocessingml"
    partes = [
        ("[Content_Types].xml", tipos([("png", "image/png")], [
            ("word/document.xml", wml + ".document.main+xml"), ("word/styles.xml", wml + ".styles+xml"),
            ("word/numbering.xml", wml + ".numbering+xml"), ("word/comments.xml", wml + ".comments+xml"),
            ("word/settings.xml", wml + ".settings+xml"), ("word/header1.xml", wml + ".header+xml"),
            ("word/footer1.xml", wml + ".footer+xml"), ("docProps/core.xml", CORE)])),
        ("_rels/.rels", rels([("rId1", "officeDocument", "word/document.xml")]).replace(
            "</Relationships>", f'<Relationship Id="rId2" Type="{PKG}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>')),
        ("word/_rels/document.xml.rels", rels([("rIdSty", "styles", "styles.xml"), ("rIdNum", "numbering", "numbering.xml"),
                                               ("rIdCom", "comments", "comments.xml"), ("rIdSet", "settings", "settings.xml"),
                                               ("rIdHdr", "header", "header1.xml"), ("rIdFtr", "footer", "footer1.xml"),
                                               ("rIdImg", "image", "media/image1.png")])),
        ("word/document.xml", documento),
        ("word/styles.xml", estilos),
        ("word/numbering.xml", numeracion),
        ("word/comments.xml", comentarios),
        ("word/settings.xml", ajustes),
        ("word/header1.xml", cabecera),
        ("word/footer1.xml", pie),
        ("word/media/image1.png", paisaje()),
        ("docProps/core.xml", nucleo("Helios Community Solar - Annual Report 2026", "Maya Chen")),
    ]
    escribir_zip(ruta, partes)


# ---------------------------------------------------------------- RustyCalc: budget.xlsx

MESES = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
REGIONES = ["North", "South", "East", "West"]


def ventas():
    """Monthly sales per region, with a seasonal curve and a fixed pseudo-random wobble."""
    v = []
    semilla = 7
    for m in range(12):
        fila = []
        for k, base in enumerate([420, 355, 288, 312]):
            semilla = (semilla * 1103515245 + 12345) % 2**31
            ruido = ((semilla % 400) - 200) / 10
            temporada = 1 + 0.22 * math.sin((m - 3) / 12 * 2 * math.pi) + 0.012 * m * (k + 1)
            fila.append(int(round(base * temporada + ruido)))
        v.append(fila)
    return v


def libro(ruta):
    cadenas = []

    def s(t):
        if t not in cadenas:
            cadenas.append(t)
        return cadenas.index(t)

    def celda(ref, valor=None, estilo=0, formula=None, texto=False):
        st = f' s="{estilo}"' if estilo else ""
        if texto:
            return f'<c r="{ref}"{st} t="s"><v>{s(valor)}</v></c>'
        f = f"<f>{escape(formula)}</f>" if formula else ""
        v = f"<v>{valor}</v>" if valor is not None else ""
        return f'<c r="{ref}"{st}>{f}{v}</c>'

    datos = ventas()
    # Some months beat the target and some miss it, so the icon set has something to say.
    factor = [0.97, 1.02, 1.05, 0.99, 0.96, 1.01, 0.98, 1.06, 0.97, 1.03, 1.08, 0.95]
    objetivo = [int(round(sum(f) * factor[m] / 10) * 10) for m, f in enumerate(datos)]
    # Sheet 1: monthly sales by region.
    filas = []
    filas.append(f'<row r="1" ht="30" customHeight="1">{celda("A1", "Helios Gear - Sales by region, 2026", 1, texto=True)}</row>')
    filas.append(f'<row r="2">{celda("A2", "Figures in thousands of US dollars. Targets set by the board in January.", 2, texto=True)}</row>')
    cab = ["Month"] + REGIONES + ["Total", "Target", "vs target"]
    filas.append('<row r="4" ht="22" customHeight="1">' + "".join(celda(f"{columna(c)}4", t, 3, texto=True) for c, t in enumerate(cab)) + '</row>')
    for m in range(12):
        n = 5 + m
        cs = [celda(f"A{n}", MESES[m], 4, texto=True)]
        cs += [celda(f"{columna(1 + k)}{n}", datos[m][k], 5) for k in range(4)]
        total = sum(datos[m])
        cs.append(celda(f"F{n}", total, 5, f"SUM(B{n}:E{n})"))
        cs.append(celda(f"G{n}", objetivo[m], 5))
        cs.append(celda(f"H{n}", round(total / objetivo[m], 6), 6, f"F{n}/G{n}"))
        filas.append(f'<row r="{n}">{"".join(cs)}</row>')
    n = 17
    tot = [sum(datos[m][k] for m in range(12)) for k in range(4)]
    cs = [celda("A17", "Total", 7, texto=True)]
    cs += [celda(f"{columna(1 + k)}17", tot[k], 8, f"SUM({columna(1 + k)}5:{columna(1 + k)}16)") for k in range(4)]
    cs.append(celda("F17", sum(tot), 8, "SUM(F5:F16)"))
    cs.append(celda("G17", sum(objetivo), 8, "SUM(G5:G16)"))
    cs.append(celda("H17", round(sum(tot) / sum(objetivo), 6), 9, "F17/G17"))
    filas.append(f'<row r="17" ht="20" customHeight="1">{"".join(cs)}</row>')
    filas.append(f'<row r="19">{celda("A19", "Best month", 10, texto=True)}<c r="B19" s="11" t="str"><f>INDEX(A5:A16,MATCH(MAX(F5:F16),F5:F16,0))</f><v>{MESES[max(range(12), key=lambda m: sum(datos[m]))]}</v></c></row>')
    filas.append(f'<row r="20">{celda("A20", "Average", 10, texto=True)}{celda("B20", round(sum(tot) / 12, 4), 12, "AVERAGE(F5:F16)")}</row>')
    hoja1 = (f'{CAB}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RT}">'
             '<sheetPr><tabColor rgb="FF1A6FD4"/></sheetPr><dimension ref="A1:H20"/>'
             '<sheetViews><sheetView tabSelected="1" workbookViewId="0" zoomScale="100">'
             '<pane ySplit="4" topLeftCell="A5" activePane="bottomLeft" state="frozen"/>'
             '<selection pane="bottomLeft" activeCell="F5" sqref="F5"/></sheetView></sheetViews>'
             '<sheetFormatPr defaultRowHeight="15"/>'
             '<cols><col min="1" max="1" width="12" customWidth="1"/><col min="2" max="7" width="12.5" customWidth="1"/>'
             '<col min="8" max="8" width="12" customWidth="1"/></cols>'
             f'<sheetData>{"".join(filas)}</sheetData>'
             '<autoFilter ref="A4:H16"/>'
             '<conditionalFormatting sqref="F5:F16"><cfRule type="dataBar" priority="1"><dataBar>'
             '<cfvo type="min"/><cfvo type="max"/><color rgb="FF5B9BD5"/></dataBar></cfRule></conditionalFormatting>'
             '<conditionalFormatting sqref="H5:H16"><cfRule type="iconSet" priority="2"><iconSet iconSet="3Arrows">'
             '<cfvo type="percent" val="0"/><cfvo type="num" val="0.98"/><cfvo type="num" val="1.02"/></iconSet></cfRule></conditionalFormatting>'
             '<conditionalFormatting sqref="B5:E16"><cfRule type="colorScale" priority="3"><colorScale>'
             '<cfvo type="min"/><cfvo type="max"/><color rgb="FFFFFFFF"/><color rgb="FF8CCB9E"/></colorScale></cfRule></conditionalFormatting>'
             '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>'
             '<pageSetup orientation="landscape" paperSize="9"/>'
             '<drawing r:id="rId1"/></worksheet>')
    dibujo = (f'{CAB}<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" '
              f'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{RT}">'
              '<xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>9</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>'
              '<xdr:to><xdr:col>17</xdr:col><xdr:colOff>300000</xdr:colOff><xdr:row>20</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>'
              '<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>'
              '<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">'
              '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame>'
              '<xdr:clientData/></xdr:twoCellAnchor>'
              '<xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>21</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>'
              '<xdr:to><xdr:col>8</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>38</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>'
              '<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="3" name="Chart 2"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>'
              '<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">'
              '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId2"/></a:graphicData></a:graphic></xdr:graphicFrame>'
              '<xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>')
    hoja_ref = "'Sales 2026'"
    series = [(REGIONES[k], [datos[m][k] for m in range(12)],
               (f"{hoja_ref}!${columna(1 + k)}$4", f"{hoja_ref}!${columna(1 + k)}$5:${columna(1 + k)}$16")) for k in range(4)]
    grafico = grafico_columnas(MESES, series, f"{hoja_ref}!$A$5:$A$16", "Monthly sales by region")
    grafico2 = grafico_columnas(MESES, [("Total", [sum(f) for f in datos], (f"{hoja_ref}!$F$4", f"{hoja_ref}!$F$5:$F$16")),
                                        ("Target", objetivo, (f"{hoja_ref}!$G$4", f"{hoja_ref}!$G$5:$G$16"))],
                                f"{hoja_ref}!$A$5:$A$16", "Total sales against target", ["1A6FD4", "E8590C"], lineas=True)
    # Sheet 2: order lines, the source of the pivot table.
    productos = [("Trail backpack", 89), ("Rain jacket", 149), ("Camp stove", 59), ("Headlamp", 29), ("Sleeping bag", 119)]
    canales = ["Online", "Store", "Partner"]
    pedidos = []
    semilla = 11
    for i in range(60):
        semilla = (semilla * 1103515245 + 12345) % 2**31
        reg = REGIONES[semilla % 4]
        prod, precio = productos[(semilla >> 3) % 5]
        canal = canales[(semilla >> 7) % 3]
        uds = 5 + (semilla >> 11) % 40
        dia = 46023 + (i * 6) % 365  # 2026-01-01 onwards, as an Excel serial
        pedidos.append((dia, reg, prod, canal, uds, uds * precio))
    filas2 = ['<row r="1">' + "".join(celda(f"{columna(c)}1", t, 3, texto=True) for c, t in
                                      enumerate(["Date", "Region", "Product", "Channel", "Units", "Revenue"])) + '</row>']
    for i, (dia, reg, prod, canal, uds, ing) in enumerate(pedidos):
        n = i + 2
        filas2.append(f'<row r="{n}">{celda(f"A{n}", dia, 13)}{celda(f"B{n}", reg, 4, texto=True)}{celda(f"C{n}", prod, 4, texto=True)}'
                      f'{celda(f"D{n}", canal, 4, texto=True)}{celda(f"E{n}", uds, 14)}{celda(f"F{n}", ing, 5)}</row>')
    hoja2 = (f'{CAB}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RT}">'
             '<sheetPr><tabColor rgb="FF1F9D63"/></sheetPr><dimension ref="A1:F61"/>'
             '<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>'
             '<sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="12" customWidth="1"/>'
             '<col min="2" max="2" width="11" customWidth="1"/><col min="3" max="3" width="16" customWidth="1"/>'
             '<col min="4" max="6" width="12.5" customWidth="1"/></cols>'
             f'<sheetData>{"".join(filas2)}</sheetData><autoFilter ref="A1:F61"/>'
             '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>')
    hoja3 = (f'{CAB}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RT}">'
             '<sheetPr><tabColor rgb="FFE8590C"/></sheetPr><sheetViews><sheetView workbookViewId="0"/></sheetViews>'
             '<sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="18" customWidth="1"/><col min="2" max="6" width="12" customWidth="1"/></cols>'
             f'<sheetData><row r="1">{celda("A1", "Revenue by product and region", 1, texto=True)}</row></sheetData>'
             '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>')
    cad = "".join(f"<si><t>{escape(t)}</t></si>" for t in cadenas)
    compartidas = (f'{CAB}<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{len(cadenas)}" '
                   f'uniqueCount="{len(cadenas)}">{cad}</sst>')
    fino = '<left style="thin"><color rgb="FFD5DBE3"/></left><right style="thin"><color rgb="FFD5DBE3"/></right><top style="thin"><color rgb="FFD5DBE3"/></top><bottom style="thin"><color rgb="FFD5DBE3"/></bottom><diagonal/>'
    estilos = (f'{CAB}<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
               '<numFmts count="3"><numFmt numFmtId="164" formatCode="&quot;$&quot;0"/><numFmt numFmtId="166" formatCode="yyyy-mm-dd"/><numFmt numFmtId="165" formatCode="0%"/></numFmts>'
               '<fonts count="6">'
               '<font><sz val="11"/><color rgb="FF262A30"/><name val="Calibri"/><family val="2"/></font>'
               '<font><b/><sz val="16"/><color rgb="FF12355B"/><name val="Calibri"/><family val="2"/></font>'
               '<font><i/><sz val="10"/><color rgb="FF6B7480"/><name val="Calibri"/><family val="2"/></font>'
               '<font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/><family val="2"/></font>'
               '<font><b/><sz val="11"/><color rgb="FF12355B"/><name val="Calibri"/><family val="2"/></font>'
               '<font><b/><sz val="11"/><color rgb="FF262A30"/><name val="Calibri"/><family val="2"/></font>'
               '</fonts>'
               '<fills count="4"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>'
               '<fill><patternFill patternType="solid"><fgColor rgb="FF1A5FB4"/><bgColor indexed="64"/></patternFill></fill>'
               '<fill><patternFill patternType="solid"><fgColor rgb="FFE3ECF7"/><bgColor indexed="64"/></patternFill></fill></fills>'
               f'<borders count="3"><border><left/><right/><top/><bottom/><diagonal/></border><border>{fino}</border>'
               '<border><left/><right/><top style="thin"><color rgb="FF12355B"/></top><bottom style="double"><color rgb="FF12355B"/></bottom><diagonal/></border></borders>'
               '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
               '<cellXfs count="15">'
               '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'                                   # 0
               '<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"><alignment vertical="center"/></xf>'  # 1 title
               '<xf numFmtId="0" fontId="2" fillId="0" borderId="0" xfId="0" applyFont="1"/>'                    # 2 subtitle
               '<xf numFmtId="0" fontId="3" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center" vertical="center"/></xf>'  # 3 header
               '<xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>'                  # 4 text
               '<xf numFmtId="164" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1"/>'  # 5 money
               '<xf numFmtId="165" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1"/>'  # 6 percent
               '<xf numFmtId="0" fontId="4" fillId="3" borderId="2" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>'  # 7 total label
               '<xf numFmtId="164" fontId="4" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1"/>'  # 8
               '<xf numFmtId="165" fontId="4" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1"/>'  # 9
               '<xf numFmtId="0" fontId="5" fillId="0" borderId="0" xfId="0" applyFont="1"/>'                    # 10 bold label
               '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment horizontal="right"/></xf>'  # 11
               '<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>'          # 12
               '<xf numFmtId="166" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1"/>'  # 13 date
               '<xf numFmtId="1" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1"/>'  # 14 integer
               '</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>')
    libro_xml = (f'{CAB}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RT}">'
                 '<bookViews><workbookView activeTab="0"/></bookViews><sheets>'
                 '<sheet name="Sales 2026" sheetId="1" r:id="rId1"/><sheet name="Orders" sheetId="2" r:id="rId2"/>'
                 '<sheet name="Pivot" sheetId="3" r:id="rId3"/></sheets>'
                 '<definedNames><definedName name="_xlnm._FilterDatabase" localSheetId="0" hidden="1">\'Sales 2026\'!$A$4:$H$16</definedName>'
                 '<definedName name="_xlnm._FilterDatabase" localSheetId="1" hidden="1">Orders!$A$1:$F$61</definedName></definedNames>'
                 '<calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>')
    sml = OFF + ".spreadsheetml"
    partes = [
        ("[Content_Types].xml", tipos([], [
            ("xl/workbook.xml", sml + ".sheet.main+xml"),
            ("xl/worksheets/sheet1.xml", sml + ".worksheet+xml"), ("xl/worksheets/sheet2.xml", sml + ".worksheet+xml"),
            ("xl/worksheets/sheet3.xml", sml + ".worksheet+xml"),
            ("xl/sharedStrings.xml", sml + ".sharedStrings+xml"), ("xl/styles.xml", sml + ".styles+xml"),
            ("xl/drawings/drawing1.xml", OFF + ".drawing+xml"), ("xl/charts/chart1.xml", OFF + ".drawingml.chart+xml"),
            ("xl/charts/chart2.xml", OFF + ".drawingml.chart+xml"),
            ("docProps/core.xml", CORE)])),
        ("_rels/.rels", rels([("rId1", "officeDocument", "xl/workbook.xml")]).replace(
            "</Relationships>", f'<Relationship Id="rId2" Type="{PKG}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>')),
        ("xl/workbook.xml", libro_xml),
        ("xl/_rels/workbook.xml.rels", rels([("rId1", "worksheet", "worksheets/sheet1.xml"), ("rId2", "worksheet", "worksheets/sheet2.xml"),
                                             ("rId3", "worksheet", "worksheets/sheet3.xml"),
                                             ("rId4", "sharedStrings", "sharedStrings.xml"), ("rId5", "styles", "styles.xml")])),
        ("xl/worksheets/sheet1.xml", hoja1),
        ("xl/worksheets/_rels/sheet1.xml.rels", rels([("rId1", "drawing", "../drawings/drawing1.xml")])),
        ("xl/worksheets/sheet2.xml", hoja2),
        ("xl/worksheets/sheet3.xml", hoja3),
        ("xl/drawings/drawing1.xml", dibujo),
        ("xl/drawings/_rels/drawing1.xml.rels", rels([("rId1", "chart", "../charts/chart1.xml"), ("rId2", "chart", "../charts/chart2.xml")])),
        ("xl/charts/chart1.xml", grafico),
        ("xl/charts/chart2.xml", grafico2),
        ("xl/sharedStrings.xml", compartidas),
        ("xl/styles.xml", estilos),
        ("docProps/core.xml", nucleo("Helios Gear - Sales 2026")),
    ]
    escribir_zip(ruta, partes)


# ---------------------------------------------------------------- RustyImpress: pitch.pptx

P = "http://schemas.openxmlformats.org/presentationml/2006/main"
A = "http://schemas.openxmlformats.org/drawingml/2006/main"
NS_P = f'xmlns:a="{A}" xmlns:r="{RT}" xmlns:p="{P}"'
ANCHO, ALTO = 12192000, 6858000
PULG = 914400


def tema(nombre="Helios"):
    colores = [("dk1", "sysClr", 'val="windowText" lastClr="1B1F2A"'), ("lt1", "sysClr", 'val="window" lastClr="FFFFFF"'),
               ("dk2", "srgbClr", 'val="14213D"'), ("lt2", "srgbClr", 'val="EEF2F7"'),
               ("accent1", "srgbClr", 'val="E8590C"'), ("accent2", "srgbClr", 'val="1A6FD4"'),
               ("accent3", "srgbClr", 'val="1F9D63"'), ("accent4", "srgbClr", 'val="F2B705"'),
               ("accent5", "srgbClr", 'val="7B4FD6"'), ("accent6", "srgbClr", 'val="0FA3B1"'),
               ("hlink", "srgbClr", 'val="1A6FD4"'), ("folHlink", "srgbClr", 'val="7B4FD6"')]
    cs = "".join(f"<a:{n}><a:{t} {v}/></a:{n}>" for n, t, v in colores)
    relleno = '<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>'
    linea = '<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>'
    return (f'{CAB}<a:theme xmlns:a="{A}" name="{nombre}"><a:themeElements><a:clrScheme name="{nombre}">{cs}</a:clrScheme>'
            '<a:fontScheme name="Helios"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>'
            '<a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme>'
            f'<a:fmtScheme name="Helios"><a:fillStyleLst>{relleno * 3}</a:fillStyleLst><a:lnStyleLst>{linea * 3}</a:lnStyleLst>'
            '<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>'
            f'<a:bgFillStyleLst>{relleno * 3}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>')


def sp(ident, nombre, x, y, w, h, prst="rect", relleno=None, linea=None, parrafos="", ph=None, ancla="t", ins=91440, girar=0, extra_geom=""):
    """A slide shape. relleno/linea are DrawingML fragments (e.g. a solidFill)."""
    nv = f'<p:nvPr><p:ph type="{ph}"/></p:nvPr>' if ph else "<p:nvPr/>"
    rot = f' rot="{girar * 60000}"' if girar else ""
    geo = f'<a:prstGeom prst="{prst}"><a:avLst>{extra_geom}</a:avLst></a:prstGeom>'
    rel = relleno if relleno is not None else "<a:noFill/>"
    lin = linea if linea is not None else "<a:ln><a:noFill/></a:ln>"
    cuerpo = (f'<p:txBody><a:bodyPr wrap="square" lIns="{ins}" tIns="{ins // 2}" rIns="{ins}" bIns="{ins // 2}" anchor="{ancla}"><a:normAutofit/></a:bodyPr>'
              f'<a:lstStyle/>{parrafos or "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>"}</p:txBody>')
    return (f'<p:sp><p:nvSpPr><p:cNvPr id="{ident}" name="{nombre}"/><p:cNvSpPr/>{nv}</p:nvSpPr>'
            f'<p:spPr><a:xfrm{rot}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>{geo}{rel}{lin}</p:spPr>{cuerpo}</p:sp>')


def solido(c, alfa=None):
    a = f'<a:alpha val="{alfa}"/>' if alfa else ""
    if c.startswith("accent") or c in ("dk1", "dk2", "lt1", "lt2", "tx1", "bg1"):
        return f'<a:solidFill><a:schemeClr val="{c}">{a}</a:schemeClr></a:solidFill>'
    return f'<a:solidFill><a:srgbClr val="{c}">{a}</a:srgbClr></a:solidFill>'


def ap(texto, tam=1800, color="tx1", negrita=False, alin="l", cursiva=False, vineta=False, antes=0):
    b = ' b="1"' if negrita else ""
    i = ' i="1"' if cursiva else ""
    vin = ('<a:buClr><a:schemeClr val="accent1"/></a:buClr><a:buFont typeface="Arial"/><a:buChar char="•"/>' if vineta else "<a:buNone/>")
    marg = ' marL="342900" indent="-342900"' if vineta else ""
    esp = f'<a:spcBef><a:spcPts val="{antes}"/></a:spcBef>' if antes else ""
    col = solido(color)
    return (f'<a:p><a:pPr algn="{alin}"{marg}>{esp}{vin}</a:pPr><a:r><a:rPr lang="en-US" sz="{tam}"{b}{i} dirty="0">{col}'
            f'<a:latin typeface="Calibri"/></a:rPr><a:t>{escape(texto)}</a:t></a:r></a:p>')


def diapositiva(formas, fondo=None, transicion="fade"):
    bg = f'<p:bg><p:bgPr>{fondo}<a:effectLst/></p:bgPr></p:bg>' if fondo else ""
    tr = {"fade": '<p:transition spd="med"><p:fade/></p:transition>',
          "push": '<p:transition spd="med"><p:push dir="u"/></p:transition>',
          "wipe": '<p:transition spd="med"><p:wipe dir="r"/></p:transition>'}[transicion]
    return (f'{CAB}<p:sld {NS_P}><p:cSld>{bg}<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>'
            '<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>'
            f'{"".join(formas)}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{tr}</p:sld>')


def titulo_diapositiva(texto, sub=None):
    f = [sp(2, "Title", int(0.6 * PULG), int(0.45 * PULG), int(11 * PULG), int(0.9 * PULG), ph="title", ancla="b",
            parrafos=ap(texto, 3600, "dk2", True))]
    f.append(sp(3, "Accent bar", int(0.7 * PULG), int(1.42 * PULG), int(0.9 * PULG), int(0.07 * PULG), relleno=solido("accent1")))
    if sub:
        f.append(sp(4, "Kicker", int(0.6 * PULG), int(1.55 * PULG), int(11 * PULG), int(0.5 * PULG), parrafos=ap(sub, 1600, "7A8594")))
    return f


def imagen_diapositiva(ident, rid, x, y, w, h, alt, prst="roundRect"):
    return (f'<p:pic><p:nvPicPr><p:cNvPr id="{ident}" name="Picture {ident}" descr="{escape(alt)}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>'
            f'<p:blipFill><a:blip r:embed="{rid}"/><a:srcRect/><a:stretch><a:fillRect/></a:stretch></p:blipFill>'
            f'<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{prst}"><a:avLst><a:gd name="adj" fmla="val 8000"/></a:avLst></a:prstGeom></p:spPr></p:pic>')


def presentacion(ruta):
    blanco = "FFFFFF"
    # Slide 1: title on a dark background, with the picture on the right.
    s1 = diapositiva([
        sp(2, "Glow 1", int(-1.2 * PULG), int(4.6 * PULG), int(4 * PULG), int(4 * PULG), "ellipse", solido("1C3F7A")),
        sp(3, "Glow 2", int(4.3 * PULG), int(-1.5 * PULG), int(2.6 * PULG), int(2.6 * PULG), "ellipse", solido("1A2C52")),
        sp(4, "Kicker", int(0.8 * PULG), int(1.6 * PULG), int(6 * PULG), int(0.5 * PULG), parrafos=ap("SERIES A  ·  DECEMBER 2026", 1400, "accent4", True)),
        sp(5, "Title", int(0.8 * PULG), int(2.05 * PULG), int(6.4 * PULG), int(1.6 * PULG), ph="ctrTitle", ancla="t",
           parrafos=ap("Helios Gear", 6000, blanco, True)),
        sp(6, "Subtitle", int(0.8 * PULG), int(3.35 * PULG), int(5.6 * PULG), int(1.2 * PULG), ph="subTitle",
           parrafos=ap("Outdoor gear powered by the sun, sold direct to people who live outside.", 2000, "C9D3E3")),
        sp(7, "Button", int(0.8 * PULG), int(4.9 * PULG), int(2.4 * PULG), int(0.55 * PULG), "roundRect", solido("accent1"),
           parrafos=ap("helios-gear.example", 1400, blanco, True, "ctr"), ancla="ctr"),
        imagen_diapositiva(8, "rIdImg", int(7.4 * PULG), int(1.6 * PULG), int(5.2 * PULG), int(3.25 * PULG),
                           "Solar panels on a green hill at sunset"),
    ], fondo=solido("dk2"), transicion="fade")
    # Slide 2: three cards with the problem in numbers.
    tarjetas = []
    datos = [("accent1", "68%", "of campers carry a power bank that runs out before the trip ends."),
             ("accent2", "3.4 kg", "average weight of the batteries and chargers in a week-long pack."),
             ("accent3", "$1.9 bn", "spent every year on single-use batteries for outdoor gear.")]
    for k, (color, cifra, texto) in enumerate(datos):
        x = int((0.7 + k * 4.05) * PULG)
        tarjetas.append(sp(10 + k * 3, f"Card {k + 1}", x, int(2.4 * PULG), int(3.7 * PULG), int(3.6 * PULG), "roundRect", solido("lt2"),
                           extra_geom='<a:gd name="adj" fmla="val 6000"/>'))
        tarjetas.append(sp(11 + k * 3, f"Band {k + 1}", x, int(2.4 * PULG), int(3.7 * PULG), int(0.14 * PULG), "rect", solido(color)))
        tarjetas.append(sp(12 + k * 3, f"Text {k + 1}", x + int(0.2 * PULG), int(2.75 * PULG), int(3.3 * PULG), int(3.0 * PULG),
                           parrafos=ap(cifra, 4400, color, True) + ap(texto, 1800, "404A57", antes=600)))
    s2 = diapositiva(titulo_diapositiva("The problem", "Power runs out exactly where there is no socket.") + tarjetas, transicion="push")
    # Slide 3: traction, a chart and three bullets.
    s3_formas = titulo_diapositiva("Traction", "Revenue doubled in 2026 with no paid advertising.") + [
        '<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="20" name="Revenue chart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>'
        f'<p:xfrm><a:off x="{int(0.6 * PULG)}" y="{int(2.2 * PULG)}"/><a:ext cx="{int(7.2 * PULG)}" cy="{int(4.6 * PULG)}"/></p:xfrm>'
        '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">'
        '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdChart"/></a:graphicData></a:graphic></p:graphicFrame>',
        sp(21, "Points", int(8.2 * PULG), int(2.4 * PULG), int(4.4 * PULG), int(4 * PULG),
           parrafos=ap("$4.8 M revenue in 2026, up from $2.3 M", 2000, "dk2", vineta=True)
           + ap("41% of sales from returning customers", 2000, "dk2", vineta=True, antes=1200)
           + ap("Stocked by 120 outdoor stores in 9 countries", 2000, "dk2", vineta=True, antes=1200)),
    ]
    s3 = diapositiva(s3_formas, transicion="wipe")
    # Slide 4: roadmap with chevrons.
    pasos = [("accent2", "Q1 2027", "Solar backpack v2"), ("accent3", "Q2 2027", "Retail in the US"),
             ("accent6", "Q3 2027", "Rental programme"), ("accent1", "Q4 2027", "Break even")]
    hojas = []
    for k, (color, cuando, que) in enumerate(pasos):
        x = int((0.6 + k * 3.05) * PULG)
        prst = "homePlate" if k == 0 else "chevron"
        hojas.append(sp(30 + k * 2, f"Step {k + 1}", x, int(2.6 * PULG), int(3.25 * PULG), int(1.1 * PULG), prst, solido(color),
                        parrafos=ap(cuando, 2200, blanco, True, "ctr"), ancla="ctr"))
        hojas.append(sp(31 + k * 2, f"Detail {k + 1}", x + int(0.2 * PULG), int(3.95 * PULG), int(2.8 * PULG), int(1.2 * PULG),
                        parrafos=ap(que, 2000, "dk2", True, "ctr") + ap(["Lighter, 30% more power", "Two distributors signed", "Gear for weekend trips", "Cash flow positive"][k], 1500, "7A8594", alin="ctr", antes=300)))
    hojas.append(sp(40, "Ask", int(3.4 * PULG), int(5.55 * PULG), int(5.6 * PULG), int(0.75 * PULG), "roundRect", solido("dk2"),
                    parrafos=ap("Raising $6 M to get there", 2200, blanco, True, "ctr"), ancla="ctr"))
    s4 = diapositiva(titulo_diapositiva("Roadmap", "Four steps to profit, one per quarter.") + hojas, transicion="push")
    diapos = [s1, s2, s3, s4]
    notas_txt = [
        "Welcome everyone. Thirty seconds on who we are: three engineers who got tired of dead power banks on the trail.",
        "Pause after each number. The 68% comes from our own survey of 2,100 campers in spring 2026.",
        "Point at Q4: the holiday season. Mention that returning customers cost us nothing to acquire.",
        "End on the ask. Offer the data room link and stop talking.",
    ]
    grafico = grafico_columnas(["Q1", "Q2", "Q3", "Q4"], [("2025", [410, 520, 610, 760], None), ("2026", [820, 1050, 1240, 1690], None)],
                               titulo="Revenue by quarter ($ thousands)", colores=["9AA7B8", "E8590C"])
    maestro = (f'{CAB}<p:sldMaster {NS_P}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree>'
               '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'
               + sp(2, "Title Placeholder 1", int(0.6 * PULG), int(0.45 * PULG), int(11 * PULG), int(0.9 * PULG), ph="title")
               + '</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" '
               'accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>'
               '<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>'
               '<p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="3600" b="1"><a:solidFill><a:schemeClr val="tx2"/></a:solidFill>'
               '<a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr sz="2000">'
               '<a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:bodyStyle>'
               '<p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>')
    diseno = (f'{CAB}<p:sldLayout {NS_P} type="titleOnly" preserve="1"><p:cSld name="Title Only"><p:spTree>'
              '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'
              + sp(2, "Title 1", int(0.6 * PULG), int(0.45 * PULG), int(11 * PULG), int(0.9 * PULG), ph="title")
              + '</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>')
    maestro_notas = (f'{CAB}<p:notesMaster {NS_P}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'
                     + sp(2, "Notes Placeholder 1", 685800, 4400550, 5486400, 3600450, ph="body")
                     + '</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" '
                     'accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:notesMaster>')

    def notas(k):
        return (f'{CAB}<p:notes {NS_P}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'
                '<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr>'
                '<p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>'
                + sp(3, "Notes Placeholder 2", 685800, 4400550, 5486400, 3600450, ph="body", parrafos=ap(notas_txt[k], 1200, "tx1"))
                + '</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>')

    pres = (f'{CAB}<p:presentation {NS_P} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdM"/></p:sldMasterIdLst>'
            '<p:notesMasterIdLst><p:notesMasterId r:id="rIdN"/></p:notesMasterIdLst><p:sldIdLst>'
            + "".join(f'<p:sldId id="{256 + k}" r:id="rIdS{k + 1}"/>' for k in range(len(diapos)))
            + f'</p:sldIdLst><p:sldSz cx="{ANCHO}" cy="{ALTO}"/><p:notesSz cx="6858000" cy="9144000"/>'
            '<p:defaultTextStyle><a:lvl1pPr><a:defRPr sz="1800"><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:defaultTextStyle></p:presentation>')
    pml = OFF + ".presentationml"
    partes_tipos = [("ppt/presentation.xml", pml + ".presentation.main+xml"), ("ppt/slideMasters/slideMaster1.xml", pml + ".slideMaster+xml"),
                    ("ppt/slideLayouts/slideLayout1.xml", pml + ".slideLayout+xml"), ("ppt/theme/theme1.xml", OFF + ".theme+xml"),
                    ("ppt/theme/theme2.xml", OFF + ".theme+xml"), ("ppt/notesMasters/notesMaster1.xml", pml + ".notesMaster+xml"),
                    ("ppt/charts/chart1.xml", OFF + ".drawingml.chart+xml"), ("docProps/core.xml", CORE)]
    partes_tipos += [(f"ppt/slides/slide{k + 1}.xml", pml + ".slide+xml") for k in range(len(diapos))]
    partes_tipos += [(f"ppt/notesSlides/notesSlide{k + 1}.xml", pml + ".notesSlide+xml") for k in range(len(diapos))]
    partes = [
        ("[Content_Types].xml", tipos([("png", "image/png")], partes_tipos)),
        ("_rels/.rels", rels([("rId1", "officeDocument", "ppt/presentation.xml")]).replace(
            "</Relationships>", f'<Relationship Id="rId2" Type="{PKG}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>')),
        ("ppt/presentation.xml", pres),
        ("ppt/_rels/presentation.xml.rels", rels([("rIdM", "slideMaster", "slideMasters/slideMaster1.xml"), ("rIdT", "theme", "theme/theme1.xml"),
                                                  ("rIdN", "notesMaster", "notesMasters/notesMaster1.xml")]
                                                 + [(f"rIdS{k + 1}", "slide", f"slides/slide{k + 1}.xml") for k in range(len(diapos))])),
        ("ppt/slideMasters/slideMaster1.xml", maestro),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels([("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId2", "theme", "../theme/theme1.xml")])),
        ("ppt/slideLayouts/slideLayout1.xml", diseno),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels([("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])),
        ("ppt/theme/theme1.xml", tema()),
        ("ppt/theme/theme2.xml", tema("Notes")),
        ("ppt/notesMasters/notesMaster1.xml", maestro_notas),
        ("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels([("rId1", "theme", "../theme/theme2.xml")])),
        ("ppt/charts/chart1.xml", grafico),
        ("ppt/media/image1.png", paisaje()),
        ("docProps/core.xml", nucleo("Helios Gear - Series A")),
    ]
    for k, d in enumerate(diapos):
        extra = []
        if k == 0:
            extra.append(("rIdImg", "image", "../media/image1.png"))
        if k == 2:
            extra.append(("rIdChart", "chart", "../charts/chart1.xml"))
        partes.append((f"ppt/slides/slide{k + 1}.xml", d))
        partes.append((f"ppt/slides/_rels/slide{k + 1}.xml.rels", rels([("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"),
                                                                       ("rIdNotes", "notesSlide", f"../notesSlides/notesSlide{k + 1}.xml")] + extra)))
        partes.append((f"ppt/notesSlides/notesSlide{k + 1}.xml", notas(k)))
        partes.append((f"ppt/notesSlides/_rels/notesSlide{k + 1}.xml.rels", rels([("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"),
                                                                                 ("rId2", "slide", f"../slides/slide{k + 1}.xml")])))
    escribir_zip(ruta, partes)


# ---------------------------------------------------------------- RustyDraw: flowchart.odg

NS_ODF = ('xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" '
          'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" '
          'xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" '
          'xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" '
          'xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" office:version="1.3"')


def diagrama(ruta):
    # Graphic styles: one per colour, plus the connector and the labels.
    def estilo_forma(n, relleno, borde, texto="FFFFFF"):
        return (f'<style:style style:name="{n}" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#{relleno}" '
                f'draw:stroke="solid" svg:stroke-color="#{borde}" svg:stroke-width="0.05cm" draw:textarea-vertical-align="middle" '
                f'draw:textarea-horizontal-align="center" fo:padding="0.15cm"/>'
                f'<style:paragraph-properties fo:text-align="center"/><style:text-properties fo:color="#{texto}" fo:font-size="13pt" '
                f'fo:font-weight="bold" style:font-name="Carlito" fo:font-family="Carlito"/></style:style>')

    auto = (estilo_forma("gInicio", "1F9D63", "167A4C") + estilo_forma("gPaso", "1A6FD4", "1356A8") +
            estilo_forma("gDecision", "F2B705", "C99700", "3A2E00") + estilo_forma("gAlerta", "E8590C", "B8460A") +
            estilo_forma("gDato", "7B4FD6", "5E3AA8") + estilo_forma("gFin", "14213D", "0B1426") +
            '<style:style style:name="gFlecha" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#4A5563" '
            'svg:stroke-width="0.06cm" draw:marker-end="Arrow" draw:marker-end-width="0.45cm" draw:fill="none" draw:textarea-vertical-align="bottom" fo:padding-top="0cm" fo:padding-bottom="0cm"/>'
            '<style:text-properties fo:color="#4A5563" fo:font-size="12pt" fo:font-weight="bold" style:font-name="Carlito" fo:font-family="Carlito"/></style:style>'
            '<style:style style:name="gTitulo" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none" '
            'draw:textarea-vertical-align="top"/><style:paragraph-properties fo:text-align="start"/>'
            '<style:text-properties fo:color="#14213D" fo:font-size="24pt" fo:font-weight="bold" style:font-name="Carlito" fo:font-family="Carlito"/></style:style>'
            '<style:style style:name="gNota" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none" '
            'draw:textarea-vertical-align="top"/><style:paragraph-properties fo:text-align="start"/>'
            '<style:text-properties fo:color="#6B7480" fo:font-size="12pt" style:font-name="Carlito" fo:font-family="Carlito"/></style:style>'
            '<style:style style:name="gCarril" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#EEF2F7" '
            'draw:stroke="dash" draw:stroke-dash="Dash" svg:stroke-color="#B8C2CF" svg:stroke-width="0.03cm" draw:textarea-vertical-align="top" fo:padding="0.2cm"/>'
            '<style:paragraph-properties fo:text-align="start"/><style:text-properties fo:color="#6B7480" fo:font-size="11pt" fo:font-weight="bold" '
            'style:font-name="Carlito" fo:font-family="Carlito"/></style:style>'
            '<style:style style:name="gNotaCaja" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#FFF4C2" '
            'draw:stroke="solid" svg:stroke-color="#E0C24A" svg:stroke-width="0.03cm" draw:textarea-vertical-align="middle" fo:padding="0.25cm"/>'
            '<style:paragraph-properties fo:text-align="center"/><style:text-properties fo:color="#5C4A00" fo:font-size="12pt" fo:font-style="italic" '
            'style:font-name="Carlito" fo:font-family="Carlito"/></style:style>'
            '<style:style style:name="dp1" style:family="drawing-page"><style:drawing-page-properties draw:fill="solid" draw:fill-color="#FFFFFF"/></style:style>')

    formas = []

    def forma(ident, tipo, x, y, w, h, est, texto):
        formas.append(f'<draw:custom-shape draw:id="{ident}" draw:name="{escape(texto)}" draw:style-name="{est}" svg:x="{x}cm" svg:y="{y}cm" '
                      f'svg:width="{w}cm" svg:height="{h}cm"><text:p>{escape(texto)}</text:p>'
                      f'<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="{tipo}"/></draw:custom-shape>')
        return (x, y, w, h)

    puntos = {}

    def punto(c, lado):
        x, y, w, h = c
        return {0: (x + w / 2, y), 1: (x + w, y + h / 2), 2: (x + w / 2, y + h), 3: (x, y + h / 2)}[lado]

    # The label of a line that goes down is beside its beginning, not at the arrow.
    auto += auto[auto.index('<style:style style:name="gFlecha"'):].split("</style:style>")[0].replace('"gFlecha"', '"gBaja"').replace('vertical-align="bottom"', 'vertical-align="top"').replace('fo:padding-top="0cm"', 'fo:padding-top="0.25cm"') + "</style:style>"

    def flecha(a, la, b, lb, texto=None, tipo="standard", estilo="gFlecha"):
        (x1, y1), (x2, y2) = punto(puntos[a], la), punto(puntos[b], lb)
        t = f"<text:p>{escape(texto)}</text:p>" if texto else ""
        formas.append(f'<draw:connector draw:style-name="{estilo}" draw:type="{tipo}" draw:start-shape="{a}" draw:start-glue-point="{la}" '
                      f'draw:end-shape="{b}" draw:end-glue-point="{lb}" svg:x1="{x1:.2f}cm" svg:y1="{y1:.2f}cm" svg:x2="{x2:.2f}cm" svg:y2="{y2:.2f}cm">{t}</draw:connector>')

    formas.append('<draw:frame draw:style-name="gTitulo" svg:x="1.2cm" svg:y="0.8cm" svg:width="18cm" svg:height="1.3cm"><draw:text-box>'
                  '<text:p>Order fulfillment process</text:p></draw:text-box></draw:frame>')
    formas.append('<draw:frame draw:style-name="gNota" svg:x="1.2cm" svg:y="2.0cm" svg:width="18cm" svg:height="0.9cm"><draw:text-box>'
                  '<text:p>Helios Gear warehouse · updated December 2026</text:p></draw:text-box></draw:frame>')
    formas.append('<draw:rect draw:style-name="gCarril" svg:x="1.0cm" svg:y="3.2cm" svg:width="27.7cm" svg:height="7.2cm"><text:p>WAREHOUSE</text:p></draw:rect>')
    formas.append('<draw:rect draw:style-name="gCarril" svg:x="1.0cm" svg:y="10.9cm" svg:width="27.7cm" svg:height="6.2cm"><text:p>SUPPLIER</text:p></draw:rect>')
    puntos["s"] = forma("s", "flowchart-terminator", 1.8, 5.9, 3.6, 1.8, "gInicio", "Order received")
    puntos["v"] = forma("v", "flowchart-process", 7.0, 5.7, 4.0, 2.2, "gPaso", "Check payment")
    puntos["d"] = forma("d", "flowchart-decision", 12.8, 5.2, 4.6, 3.2, "gDecision", "In stock?")
    puntos["p"] = forma("p", "flowchart-process", 19.2, 5.7, 3.8, 2.2, "gPaso", "Pick and pack")
    puntos["e"] = forma("e", "flowchart-terminator", 24.6, 5.9, 3.4, 1.8, "gFin", "Shipped")
    puntos["r"] = forma("r", "flowchart-data", 12.6, 12.4, 5.0, 2.2, "gDato", "Purchase order")
    puntos["a"] = forma("a", "flowchart-process", 19.2, 12.4, 3.8, 2.2, "gAlerta", "Receive stock")
    formas.append('<draw:custom-shape draw:style-name="gNotaCaja" svg:x="2.0cm" svg:y="12.1cm" svg:width="7.6cm" svg:height="2.8cm">'
                  '<text:p>Reorder when stock falls below two weeks of sales.</text:p>'
                  '<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="flowchart-document"/></draw:custom-shape>')
    flecha("s", 1, "v", 3)
    flecha("v", 1, "d", 3)
    flecha("d", 1, "p", 3, "Yes")
    flecha("p", 1, "e", 3)
    flecha("d", 2, "r", 0, "No", estilo="gBaja")
    flecha("r", 1, "a", 3)
    flecha("a", 0, "p", 2)
    contenido = (f'{CAB}<office:document-content {NS_ODF}><office:automatic-styles>{auto}</office:automatic-styles>'
                 '<office:body><office:drawing><draw:page draw:name="Process" draw:style-name="dp1" draw:master-page-name="Default">'
                 f'{"".join(formas)}</draw:page></office:drawing></office:body></office:document-content>')
    estilos = (f'{CAB}<office:document-styles {NS_ODF}><office:font-face-decls><style:font-face style:name="Carlito" svg:font-family="Carlito"/></office:font-face-decls>'
               '<office:styles><draw:marker draw:name="Arrow" draw:display-name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>'
               '<draw:stroke-dash draw:name="Dash" draw:display-name="Dash" draw:style="rect" draw:dots1="1" draw:dots1-length="0.2cm" draw:distance="0.15cm"/>'
               '<style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465A4" draw:fill-color="#729FCF"/>'
               '<style:text-properties style:font-name="Carlito" fo:font-family="Carlito" fo:font-size="14pt"/></style:default-style></office:styles>'
               '<office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:margin-top="1cm" fo:margin-bottom="1cm" '
               'fo:margin-left="1cm" fo:margin-right="1cm" fo:page-width="29.7cm" fo:page-height="21cm" style:print-orientation="landscape"/></style:page-layout>'
               '<style:style style:name="Mdp1" style:family="drawing-page"><style:drawing-page-properties draw:fill="none"/></style:style></office:automatic-styles>'
               '<office:master-styles><style:master-page style:name="Default" style:page-layout-name="PM1" draw:style-name="Mdp1"/></office:master-styles>'
               '</office:document-styles>')
    meta = (f'{CAB}<office:document-meta {NS_ODF}><office:meta><dc:title>Order fulfillment process</dc:title>'
            '<meta:initial-creator>RustyOffice samples</meta:initial-creator></office:meta></office:document-meta>')
    manifiesto = (f'{CAB}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">'
                  '<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.graphics"/>'
                  '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>'
                  '<manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>'
                  '<manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/></manifest:manifest>')
    escribir_zip(ruta, [("mimetype", "application/vnd.oasis.opendocument.graphics"), ("META-INF/manifest.xml", manifiesto),
                        ("content.xml", contenido), ("styles.xml", estilos), ("meta.xml", meta)], primero_sin_comprimir="mimetype")


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    d = sys.argv[1]
    os.makedirs(d, exist_ok=True)
    informe(os.path.join(d, "report.docx"))
    libro(os.path.join(d, "budget.xlsx"))
    presentacion(os.path.join(d, "pitch.pptx"))
    diagrama(os.path.join(d, "flowchart.odg"))
    for n in ("report.docx", "budget.xlsx", "pitch.pptx", "flowchart.odg"):
        print(f"{n}: {os.path.getsize(os.path.join(d, n)) // 1024} KB")


if __name__ == "__main__":
    main()
