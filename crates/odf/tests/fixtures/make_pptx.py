#!/usr/bin/env python3
"""PPTX de prueba hecho a mano, para sacar de él ODP realistas con LibreOffice.

Uso: make_pptx.py salida.pptx [--large N]   (--grande también vale)
Con --large, N diapositivas con título, lista y una foto JPEG distinta (para medir).
Luego: soffice -env:UserInstallation=file:///TMP --headless --convert-to odp salida.pptx
"""
import struct
import sys
import zipfile
import zlib

P = 'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"'
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
CM = 360000


def png(w, h, rgb):
    raw = b"".join(b"\x00" + bytes(rgb) * w for _ in range(h))

    def ch(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b"")


def rels(v):
    r = "".join(f'<Relationship Id="rId{i + 1}" Type="{R}/{t}" Target="{d}"/>' for i, (t, d) in enumerate(v))
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{r}</Relationships>'


def xfrm(x, y, w, h, extra=""):
    return f"<a:xfrm{extra}><a:off x=\"{int(x * CM)}\" y=\"{int(y * CM)}\"/><a:ext cx=\"{int(w * CM)}\" cy=\"{int(h * CM)}\"/></a:xfrm>"


ID = [10]


def nv(nombre, ph=""):
    ID[0] += 1
    return f'<p:nvSpPr><p:cNvPr id="{ID[0]}" name="{nombre}"/><p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr>'


def run(t, rpr="", hijos=""):
    return f"<a:r><a:rPr lang=\"es-ES\" {rpr}>{hijos}</a:rPr><a:t>{t}</a:t></a:r>"


def par(*runs, ppr=""):
    return f"<a:p>{ppr}{''.join(runs)}</a:p>"


def sp(nombre, geo, texto="", ph="", relleno="", linea="", body="<a:bodyPr/>"):
    tx = f"<p:txBody>{body}<a:lstStyle/>{texto or '<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>'}</p:txBody>"
    return f"<p:sp>{nv(nombre, ph)}<p:spPr>{geo}{relleno}{linea}</p:spPr>{tx}</p:sp>"


def ph(tipo, idx=None):
    t = f' type="{tipo}"' if tipo else ""
    i = f' idx="{idx}"' if idx is not None else ""
    return f"<p:ph{t}{i}/>"


def rect(x, y, w, h, prst="rect", extra="", av=""):
    return xfrm(x, y, w, h, extra) + f'<a:prstGeom prst="{prst}"><a:avLst>{av}</a:avLst></a:prstGeom>'


def solido(c):
    return f'<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>'


def ln(w, c, extra=""):
    return f'<a:ln w="{w}">{solido(c)}{extra}</a:ln>'


def cuerpo_sld(formas, mas="", fondo=""):
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sld {P}{mas}><p:cSld>{fondo}<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{formas}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>'


TEMA = f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Prueba"><a:themeElements><a:clrScheme name="Prueba"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2><a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2><a:accent3><a:srgbClr val="9BBB59"/></a:accent3><a:accent4><a:srgbClr val="8064A2"/></a:accent4><a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6><a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme><a:fontScheme name="Prueba"><a:majorFont><a:latin typeface="Carlito"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Carlito"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Prueba"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"""


def patron():
    t = sp("Título", xfrm(1.5, 1, 22.4, 2.5), ph=ph("title"))
    c = sp("Contenido", xfrm(1.5, 4, 22.4, 9.5), ph=ph("body", 1))
    lv = "".join(f'<a:lvl{i}pPr marL="{342900 + 457200 * (i - 1)}" indent="-342900"><a:buFont typeface="Arial"/><a:buChar char="•"/><a:defRPr sz="{2800 - 400 * min(i - 1, 3)}"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl{i}pPr>' for i in range(1, 10))
    return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldMaster {P}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{t}{c}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/><p:sldLayoutId id="2147483650" r:id="rId2"/><p:sldLayoutId id="2147483651" r:id="rId3"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4400"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{lv}</p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>"""


def diseno(tipo, nombre, formas):
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldLayout {P} type="{tipo}" preserve="1"><p:cSld name="{nombre}"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{formas}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>'


def diapositivas():
    d = []
    # 1. Portada.
    d.append((cuerpo_sld(sp("Título 1", "", par(run("Presentación de prueba")), ph("ctrTitle")) + sp("Subtítulo 2", "", par(run("Subtítulo con acentos: ñandú")), ph("subTitle", 1))) + "</p:sld>", 1, [], None))
    # 2. Título y lista con niveles, notas y transición de fundido.
    lista = par(run("Primero")) + par(run("Segundo nivel"), ppr='<a:pPr lvl="1"/>') + par(run("Tercer nivel"), ppr='<a:pPr lvl="2"/>') + par(run("Cuarto "), run("negrita", 'b="1"'), run(" y "), run("cursiva", 'i="1"'))
    lista += par(run("Numerado uno"), ppr='<a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr>') + par(run("Numerado dos"), ppr='<a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr>') + par(run("Sin viñeta"), ppr='<a:pPr marL="0" indent="0"><a:buNone/></a:pPr>')
    s = cuerpo_sld(sp("Título 1", "", par(run("Lista")), ph("title")) + sp("Contenido 2", "", lista, ph(None, 1)))
    s += '<p:transition spd="slow" advTm="3000"><p:fade/></p:transition></p:sld>'
    d.append((s, 2, [], "Notas del orador uno"))
    # 3. Formas.
    f = sp("Rojo", rect(1, 1, 4, 3), relleno=solido("FF0000"), linea=ln(25400, "000000"))
    f += sp("Elipse", rect(6, 1, 4, 3, "ellipse"), relleno='<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0"><a:srgbClr val="FFFF00"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>', linea="<a:ln><a:noFill/></a:ln>")
    f += sp("Redondo", rect(11, 1, 5, 3, "roundRect"), par(run("Redondo", 'sz="2000"'), ppr='<a:pPr algn="ctr"/>'), relleno=solido("00B050"), body='<a:bodyPr anchor="ctr"/>')
    f += sp("Estrella", rect(17, 1, 3, 3, "star5"), relleno=solido("FFC000"))
    f += sp("Flecha", rect(21, 1, 4, 2, "rightArrow"), relleno=solido("7030A0"))
    f += sp("Girado", rect(1, 6, 4, 2, extra=' rot="1800000"'), relleno=solido("00B0F0"))
    f += sp("Triángulo", rect(6, 6, 3, 3, "rtTriangle", extra=' flipH="1"'), relleno=solido("92D050"))
    f += sp("Propia", xfrm(10, 6, 4, 3) + '<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="400" h="300"><a:moveTo><a:pt x="0" y="300"/></a:moveTo><a:lnTo><a:pt x="200" y="0"/></a:lnTo><a:cubicBezTo><a:pt x="300" y="0"/><a:pt x="400" y="100"/><a:pt x="400" y="300"/></a:cubicBezTo><a:close/></a:path></a:pathLst></a:custGeom>', relleno=solido("FF00FF"))
    texto = par(run("Grande y verde", 'sz="2400" b="1"', solido("00AA00") + '<a:latin typeface="Caladea"/>'), run(" cursiva subrayada", 'i="1" u="sng"'), ppr='<a:pPr algn="r"/>')
    f += sp("Texto", xfrm(15, 6, 9, 2), texto, body='<a:bodyPr wrap="square"><a:spAutoFit/></a:bodyPr>')
    f += f'<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="90" name="Línea"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{xfrm(1, 11, 10, 2)}<a:prstGeom prst="line"><a:avLst/></a:prstGeom>{ln(38100, "C00000", "<a:tailEnd type=\"triangle\"/>")}</p:spPr></p:cxnSp>'
    s = cuerpo_sld(f) + '<p:transition spd="med"><p:push dir="u"/></p:transition></p:sld>'
    d.append((s, 3, [], None))
    # 4. Imágenes, fondo liso y oculta.
    pic = lambda n, x, y, w, h, rec="": f'<p:pic><p:nvPicPr><p:cNvPr id="{n}" name="Imagen {n}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/>{rec}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{xfrm(x, y, w, h)}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>'
    f = pic(40, 1, 1, 8, 6) + pic(41, 10, 1, 6, 6, '<a:srcRect l="25000"/>')
    f += sp("Con imagen", rect(17, 1, 6, 4), relleno='<a:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>')
    fondo = '<p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFF2CC"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>'
    d.append((cuerpo_sld(f, ' show="0"', fondo) + '<p:transition><p:wipe dir="r"/></p:transition></p:sld>', 3, [("image", "../media/a.png")], None))
    # 5. Tabla, grupo y fondo degradado.
    tc = lambda t, c="": f'<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="es-ES"/><a:t>{t}</a:t></a:r></a:p></a:txBody><a:tcPr>{solido(c) if c else ""}</a:tcPr></a:tc>'
    filas = "".join(f'<a:tr h="{CM}">{"".join(tc(t, "4F81BD" if i == 0 else "") for t in fila)}</a:tr>' for i, fila in enumerate([("Nombre", "Valor", "Nota"), ("uno", "1", "a"), ("dos", "2", "b")]))
    tabla = f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="50" name="Tabla"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{CM}" y="{CM}"/><a:ext cx="{12 * CM}" cy="{3 * CM}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1"/><a:tblGrid><a:gridCol w="{4 * CM}"/><a:gridCol w="{4 * CM}"/><a:gridCol w="{4 * CM}"/></a:tblGrid>{filas}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>'
    grupo = f'<p:grpSp><p:nvGrpSpPr><p:cNvPr id="60" name="Grupo"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="{15 * CM}" y="{8 * CM}"/><a:ext cx="{6 * CM}" cy="{3 * CM}"/><a:chOff x="{15 * CM}" y="{8 * CM}"/><a:chExt cx="{6 * CM}" cy="{3 * CM}"/></a:xfrm></p:grpSpPr>{sp("G1", rect(15, 8, 3, 3), relleno=solido("FF0000"))}{sp("G2", rect(18, 8, 3, 3, "ellipse"), par(run("en grupo")), relleno=solido("0000FF"))}</p:grpSp>'
    fondo = '<p:bg><p:bgPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FFFFFF"/></a:gs><a:gs pos="100000"><a:srgbClr val="BDD7EE"/></a:gs></a:gsLst><a:lin ang="5400000"/></a:gradFill><a:effectLst/></p:bgPr></p:bg>'
    d.append((cuerpo_sld(sp("Título", "", par(run("Tabla y grupo")), ph("title")) + tabla + grupo, "", fondo) + "</p:sld>", 4, [], "Notas de la tabla"))
    # 6. Fondo de imagen y texto que se encoge.
    largo = "".join(par(run(f"Línea de texto número {i} bastante larga para llenar")) for i in range(12))
    fondo = '<p:bg><p:bgPr><a:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></a:blipFill><a:effectLst/></p:bgPr></p:bg>'
    s = cuerpo_sld(sp("Encoge", rect(2, 2, 12, 6), largo, body='<a:bodyPr><a:normAutofit fontScale="62500" lnSpcReduction="20000"/></a:bodyPr>', relleno=solido("FFFFFF")), "", fondo)
    d.append((s + "</p:sld>", 4, [("image", "../media/a.png")], None))
    return d


def notas(i, texto):
    return f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notes {P}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{sp("Diapo", xfrm(1, 1, 10, 7), ph=ph("sldImg"))}{sp("Notas", xfrm(1, 9, 17, 10), par(run(texto)), ph("body", 1))}</p:spTree></p:cSld></p:notes>'


def grande(n):
    """N diapositivas con título, lista y una foto propia de 1600x1200 (hace falta PIL)."""
    import io
    import random

    from PIL import Image

    d = []
    fotos = []
    for i in range(n):
        r = random.Random(i)
        im = Image.effect_noise((400, 300), 60 + i).convert("RGB").resize((1600, 1200))
        b = io.BytesIO()
        im.save(b, "JPEG", quality=85)
        fotos.append(b.getvalue())
        lista = "".join(par(run(f"Punto {k} de la diapositiva {i + 1}")) for k in range(4))
        f = sp("Título 1", "", par(run(f"Diapositiva {i + 1}")), ph("title")) + sp("Contenido 2", xfrm(1.5, 4, 11, 9.5), lista, ph(None, 1))
        f += f'<p:pic><p:nvPicPr><p:cNvPr id="{40 + i}" name="Foto"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{xfrm(13, 4 + r.random(), 11, 8.25)}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>'
        d.append((cuerpo_sld(f) + "</p:sld>", 2, [("image", f"../media/foto{i + 1}.jpeg")], None))
    return d, fotos


def main(salida, n_grande=0):
    d, fotos = grande(n_grande) if n_grande else (diapositivas(), [])
    tipos = [("/ppt/presentation.xml", "presentation.main"), ("/ppt/slideMasters/slideMaster1.xml", "slideMaster"), ("/ppt/theme/theme1.xml", None), ("/ppt/notesMasters/notesMaster1.xml", "notesMaster")]
    tipos += [(f"/ppt/slideLayouts/slideLayout{i}.xml", "slideLayout") for i in (1, 2, 3, 4)]
    tipos += [(f"/ppt/slides/slide{i + 1}.xml", "slide") for i in range(len(d))]
    tipos += [(f"/ppt/notesSlides/notesSlide{i + 1}.xml", "notesSlide") for i, x in enumerate(d) if x[3]]
    ct = "".join(f'<Override PartName="{n}" ContentType="{"application/vnd.openxmlformats-officedocument.theme+xml" if t is None else f"application/vnd.openxmlformats-officedocument.presentationml.{t}+xml"}"/>' for n, t in tipos)
    z = zipfile.ZipFile(salida, "w", zipfile.ZIP_DEFLATED)
    z.writestr("[Content_Types].xml", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/>{ct}</Types>')
    z.writestr("_rels/.rels", rels([("officeDocument", "ppt/presentation.xml")]))
    ids = "".join(f'<p:sldId id="{256 + i}" r:id="rId{i + 4}"/>' for i in range(len(d)))
    z.writestr("ppt/presentation.xml", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentation {P}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId3"/></p:notesMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{int(25.4 * CM)}" cy="{int(14.2875 * CM)}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>')
    z.writestr("ppt/_rels/presentation.xml.rels", rels([("slideMaster", "slideMasters/slideMaster1.xml"), ("theme", "theme/theme1.xml"), ("notesMaster", "notesMasters/notesMaster1.xml")] + [("slide", f"slides/slide{i + 1}.xml") for i in range(len(d))]))
    z.writestr("ppt/theme/theme1.xml", TEMA)
    z.writestr("ppt/slideMasters/slideMaster1.xml", patron())
    z.writestr("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels([("slideLayout", f"../slideLayouts/slideLayout{i}.xml") for i in (1, 2, 3, 4)] + [("theme", "../theme/theme1.xml")]))
    z.writestr("ppt/notesMasters/notesMaster1.xml", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notesMaster {P}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:notesMaster>')
    z.writestr("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels([("theme", "../theme/theme1.xml")]))
    sub = sp("Subtítulo", xfrm(3, 8, 19.4, 3), ph=ph("subTitle", 1))
    lays = [("title", "Diapositiva de título", sp("Título", xfrm(1.9, 4.4, 21.6, 3), ph=ph("ctrTitle")) + sub), ("obj", "Título y objetos", ""), ("blank", "En blanco", ""), ("titleOnly", "Solo el título", sp("Título", "", ph=ph("title")))]
    for i, (t, n, f) in enumerate(lays):
        z.writestr(f"ppt/slideLayouts/slideLayout{i + 1}.xml", diseno(t, n, f))
        z.writestr(f"ppt/slideLayouts/_rels/slideLayout{i + 1}.xml.rels", rels([("slideMaster", "../slideMasters/slideMaster1.xml")]))
    z.writestr("ppt/media/a.png", png(40, 30, (200, 30, 30)))
    for i, b in enumerate(fotos):
        z.writestr(f"ppt/media/foto{i + 1}.jpeg", b, zipfile.ZIP_STORED)
    for i, (s, lay, extra, nota) in enumerate(d):
        r = [("slideLayout", f"../slideLayouts/slideLayout{lay}.xml")] + extra
        if nota:
            r.append(("notesSlide", f"../notesSlides/notesSlide{i + 1}.xml"))
            z.writestr(f"ppt/notesSlides/notesSlide{i + 1}.xml", notas(i, nota))
            z.writestr(f"ppt/notesSlides/_rels/notesSlide{i + 1}.xml.rels", rels([("notesMaster", "../notesMasters/notesMaster1.xml"), ("slide", f"../slides/slide{i + 1}.xml")]))
        # El rId2 de las imágenes tiene que existir aunque haya otra relación antes.
        if extra and len(r) >= 2:
            r = [r[0], r[1]] + r[2:]
        z.writestr(f"ppt/slides/slide{i + 1}.xml", s)
        z.writestr(f"ppt/slides/_rels/slide{i + 1}.xml.rels", rels(r))
    z.close()


if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[2] in ("--large", "--grande") else 0)
