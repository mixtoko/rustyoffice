#!/usr/bin/env python3
"""Writes big documents with what real ones have, to profile the slow paths (never the user's
files). Deterministic, standard library only:

  large_samples.py OUT_DIR

  long.docx    about 500 pages: headings, justified text, lists, a table every few paragraphs,
               a picture every 40 and footnotes
  formulas.xlsx  100,000 rows with running sums, IF, SUMIF and VLOOKUP over a second sheet, and
               totals over whole columns
  deck.pptx    200 slides with a master, bullets, tables, shapes and pictures
"""
import os, random, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from samples import escribir_zip, paisaje  # noqa: E402

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
A = "http://schemas.openxmlformats.org/drawingml/2006/main"
P = "http://schemas.openxmlformats.org/presentationml/2006/main"
S = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
WORDS = ("house table report quarter sales project team client invoice order warehouse review budget target result "
         "also according after year signal small action during between about for with the of that one by as more this "
         "each new previous next important general data chart page chapter section available office waffle first").split()


def words(rnd, n):
    return " ".join(rnd.choice(WORDS) for _ in range(n))


def rels(items):
    return (HEAD + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            + "".join(f'<Relationship Id="{i}" Type="{R}/{t}" Target="{d}"/>' for i, t, d in items) + "</Relationships>")


def types(parts):
    base = "application/vnd.openxmlformats-officedocument."
    return (HEAD + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
            '<Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>'
            + "".join(f'<Override PartName="/{p}" ContentType="{base}{t}"/>' for p, t in parts) + "</Types>")


def docx(path):
    rnd = random.Random(1)
    run = lambda t, pr="": f'<w:r>{pr and f"<w:rPr>{pr}</w:rPr>"}<w:t xml:space="preserve">{t}</w:t></w:r>'
    para = lambda c, pr="": f"<w:p>{pr and f'<w:pPr>{pr}</w:pPr>'}{c}</w:p>"
    pic = lambda i: (f'<w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">'
                     f'<wp:extent cx="3600000" cy="2250000"/><wp:docPr id="{i}" name="Picture {i}"/><a:graphic xmlns:a="{A}">'
                     '<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic '
                     'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="0" name="p"/>'
                     '<pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdP"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
                     '<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3600000" cy="2250000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/>'
                     '</a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')
    d, notes = [], []
    for i in range(2300):
        if i % 12 == 0:
            d.append(para(run(f"Chapter {i // 12 + 1}: {words(rnd, 3)}"), f'<w:pStyle w:val="Heading{1 + i // 12 % 3}"/>'))
        if i % 9 == 4:
            for _ in range(3):
                d.append(para(run(words(rnd, 12)), '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>'))
        if i % 15 == 7:
            cell = lambda t: f'<w:tc><w:tcPr><w:tcW w:w="2125" w:type="dxa"/></w:tcPr>{para(run(t))}</w:tc>'
            row = lambda: "<w:tr>" + "".join(cell(words(rnd, 3)) for _ in range(4)) + "</w:tr>"
            line = "".join(f'<w:{s} w:val="single" w:sz="4" w:color="808080"/>' for s in ("top", "left", "bottom", "right", "insideH", "insideV"))
            d.append(f'<w:tbl><w:tblPr><w:tblW w:w="8500" w:type="dxa"/><w:tblBorders>{line}</w:tblBorders></w:tblPr><w:tblGrid>'
                     + '<w:gridCol w:w="2125"/>' * 4 + "</w:tblGrid>" + "".join(row() for _ in range(6)) + "</w:tbl>")
        if i % 40 == 20:
            d.append(para(pic(i + 1), '<w:jc w:val="center"/>'))
        note = ""
        if i % 25 == 3:
            notes.append(words(rnd, 15))
            note = f'<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="{len(notes)}"/></w:r>'
        d.append(para(run(words(rnd, 45) + " ") + run(words(rnd, 3) + " ", "<w:b/>") + run(words(rnd, 30) + " ") + run(words(rnd, 2), "<w:i/>")
                      + note + run(" " + words(rnd, 25) + "."), '<w:jc w:val="both"/>'))
    body = (HEAD + f'<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body>' + "".join(d)
            + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" '
              'w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>')
    fn = (HEAD + f'<w:footnotes xmlns:w="{W}"><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>'
          '<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>'
          + "".join(f'<w:footnote w:id="{i}">{para(run(t))}</w:footnote>' for i, t in enumerate(notes, 1)) + "</w:footnotes>")
    head = "".join(f'<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/>'
                   f'<w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="{n - 1}"/></w:pPr>'
                   f'<w:rPr><w:rFonts w:ascii="Cambria" w:hAnsi="Cambria"/><w:b/><w:sz w:val="{36 - 4 * n}"/></w:rPr></w:style>' for n in (1, 2, 3))
    styles = (HEAD + f'<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/>'
              '<w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault>'
              f'</w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{head}</w:styles>')
    num = (HEAD + f'<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/>'
           '<w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>'
           '<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>')
    w = "wordprocessingml."
    escribir_zip(path, [
        ("[Content_Types].xml", types([("word/document.xml", w + "document.main+xml"), ("word/styles.xml", w + "styles+xml"),
                                       ("word/numbering.xml", w + "numbering+xml"), ("word/footnotes.xml", w + "footnotes+xml")])),
        ("_rels/.rels", rels([("rId1", "officeDocument", "word/document.xml")])),
        ("word/document.xml", body),
        ("word/_rels/document.xml.rels", rels([("rId1", "styles", "styles.xml"), ("rId2", "numbering", "numbering.xml"),
                                               ("rId3", "footnotes", "footnotes.xml"), ("rIdP", "image", "media/p.png")])),
        ("word/styles.xml", styles), ("word/numbering.xml", num), ("word/footnotes.xml", fn), ("word/media/p.png", paisaje())])


def xlsx(path, rows=100_000):
    rnd = random.Random(2)
    regions = ["North", "South", "East", "West", "Centre", "Islands"]
    num = lambda r, v, s=0: f'<c r="{r}"{f" s={chr(34)}{s}{chr(34)}" if s else ""}><v>{v}</v></c>'
    fx = lambda r, f, v, s=0: f'<c r="{r}"{f" s={chr(34)}{s}{chr(34)}" if s else ""}><f>{f}</f><v>{v}</v></c>'
    txt = lambda r, t: f'<c r="{r}" t="inlineStr"><is><t>{t}</t></is></c>'
    prices = [round(5 + i * 1.25, 2) for i in range(500)]
    o = ['<row r="1">' + "".join(txt(f"{c}1", t) for c, t in zip("ABCDEFGHI", ["Date", "Region", "Code", "Units", "Price", "Amount", "Running", "Class", "Region sum"])) + "</row>"]
    n, run = rows + 1, 0.0
    for r in range(2, n + 1):
        code, units = rnd.randrange(500), rnd.randrange(1, 100)
        price = prices[code]
        amount = units * price
        run += amount
        # The region sums only on some rows: a real sheet has them in a summary, not in every row.
        extra = fx(f"I{r}", f"SUMIF($B$2:$B${n},B{r},$F$2:$F${n})", 0, 2) if r % 5000 == 0 else ""
        o.append(f'<row r="{r}">' + num(f"A{r}", 45000 + r % 700, 1) + txt(f"B{r}", rnd.choice(regions)) + num(f"C{r}", 1000 + code) + num(f"D{r}", units)
                 + fx(f"E{r}", f"VLOOKUP(C{r},Prices!$A$1:$B$500,2,FALSE)", price, 2) + fx(f"F{r}", f"D{r}*E{r}", round(amount, 2), 2)
                 + (fx(f"G{r}", f"F{r}", round(run, 2), 2) if r == 2 else fx(f"G{r}", f"G{r - 1}+F{r}", round(run, 2), 2))
                 + f'<c r="H{r}" t="str"><f>IF(F{r}&gt;10000,"high",IF(F{r}&gt;1000,"mid","low"))</f><v>{"high" if amount > 10000 else "mid" if amount > 1000 else "low"}</v></c>'
                 + extra + "</row>")
    sheet = HEAD + f'<worksheet xmlns="{S}"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><cols><col min="1" max="9" width="13" customWidth="1"/></cols><sheetData>' + "".join(o) + "</sheetData></worksheet>"
    tab = HEAD + f'<worksheet xmlns="{S}"><sheetData>' + "".join(f'<row r="{i + 1}">{num(f"A{i + 1}", 1000 + i)}{num(f"B{i + 1}", p, 2)}</row>' for i, p in enumerate(prices)) + "</sheetData></worksheet>"
    tot = [("Total", f"SUM(Data!F2:F{n})"), ("Average", f"AVERAGE(Data!F2:F{n})"), ("Largest", f"MAX(Data!F2:F{n})"), ("High", f'COUNTIF(Data!H2:H{n},"high")')]
    tot += [(g, f"SUMIF(Data!B2:B{n},A{i + 5},Data!F2:F{n})") for i, g in enumerate(regions)]
    summary = HEAD + f'<worksheet xmlns="{S}"><sheetData>' + "".join(f'<row r="{i + 1}">{txt(f"A{i + 1}", t)}{fx(f"B{i + 1}", f.replace(chr(34), "&quot;"), 0, 2)}</row>' for i, (t, f) in enumerate(tot)) + "</sheetData></worksheet>"
    xf = lambda f: f'<xf numFmtId="{f}" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>'
    styles = (HEAD + f'<styleSheet xmlns="{S}"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill>'
              '<fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>'
              f'<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3">{xf(0)}{xf(14)}{xf(4)}</cellXfs></styleSheet>')
    names = ["Data", "Prices", "Summary"]
    book = HEAD + f'<workbook xmlns="{S}" xmlns:r="{R}"><sheets>' + "".join(f'<sheet name="{t}" sheetId="{i}" r:id="rId{i}"/>' for i, t in enumerate(names, 1)) + "</sheets></workbook>"
    s = "spreadsheetml."
    escribir_zip(path, [
        ("[Content_Types].xml", types([("xl/workbook.xml", s + "sheet.main+xml"), ("xl/styles.xml", s + "styles+xml")] + [(f"xl/worksheets/sheet{i}.xml", s + "worksheet+xml") for i in (1, 2, 3)])),
        ("_rels/.rels", rels([("rId1", "officeDocument", "xl/workbook.xml")])), ("xl/workbook.xml", book),
        ("xl/_rels/workbook.xml.rels", rels([(f"rId{i}", "worksheet", f"worksheets/sheet{i}.xml") for i in (1, 2, 3)] + [("rId9", "styles", "styles.xml")])),
        ("xl/worksheets/sheet1.xml", sheet), ("xl/worksheets/sheet2.xml", tab), ("xl/worksheets/sheet3.xml", summary), ("xl/styles.xml", styles)])


def pptx(path, n=200):
    rnd = random.Random(3)
    emu = 12700
    pics = 20
    body = lambda ps: '<p:txBody><a:bodyPr/><a:lstStyle/>' + "".join(ps) + "</p:txBody>"
    ap = lambda t, sz, b=False, bullet=False: (f'<a:p>{"<a:pPr marL=%s285750%s indent=%s-285750%s><a:buChar char=%s•%s/></a:pPr>" % ((chr(34),) * 6) if bullet else ""}'
                                               f'<a:r><a:rPr lang="en-US" sz="{sz}"{" b=%s1%s" % ((chr(34),) * 2) if b else ""}/><a:t>{t}</a:t></a:r></a:p>')
    frame = lambda x, y, w, h, tag="a": f'<{tag}:xfrm><a:off x="{x * emu}" y="{y * emu}"/><a:ext cx="{w * emu}" cy="{h * emu}"/></{tag}:xfrm>'
    sp = lambda i, x, y, w, h, tx, geom="rect", fill="": (f'<p:sp><p:nvSpPr><p:cNvPr id="{i}" name="Shape {i}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{frame(x, y, w, h)}'
                                                          f'<a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{fill}</p:spPr>{tx}</p:sp>')
    solid = lambda c: f'<a:solidFill><a:schemeClr val="{c}"/></a:solidFill>'
    tree = lambda s: f'<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{s}</p:spTree></p:cSld>'
    ns = f'xmlns:a="{A}" xmlns:r="{R}" xmlns:p="{P}"'
    parts, kinds = [], [("ppt/presentation.xml", "presentationml.presentation.main+xml"), ("ppt/slideMasters/slideMaster1.xml", "presentationml.slideMaster+xml"),
                        ("ppt/slideLayouts/slideLayout1.xml", "presentationml.slideLayout+xml"), ("ppt/theme/theme1.xml", "theme+xml")]
    for i in range(1, n + 1):
        s = [sp(2, 50, 30, 860, 70, body([ap(f"Slide {i}: {words(rnd, 4)}", 3200, True)]))]
        r = [("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]
        s.append(sp(3, 50, 120, 420, 330, body([ap(words(rnd, 9), 1800, bullet=True) for _ in range(5)])))
        if i % 3 == 0:
            r.append(("rId2", "image", f"../media/image{i % pics + 1}.png"))
            s.append(f'<p:pic><p:nvPicPr><p:cNvPr id="4" name="Picture"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>'
                     f'<p:spPr>{frame(500, 130, 400, 250)}<a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom></p:spPr></p:pic>')
        elif i % 3 == 1:
            cell = lambda: f'<a:tc>{body([ap(words(rnd, 2), 1200)]).replace("p:txBody", "a:txBody")}<a:tcPr/></a:tc>'
            s.append(f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Table"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>{frame(500, 130, 400, 240, "p")}'
                     '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1"/><a:tblGrid>'
                     + f'<a:gridCol w="{100 * emu}"/>' * 4 + "</a:tblGrid>" + "".join(f'<a:tr h="{40 * emu}">' + "".join(cell() for _ in range(4)) + "</a:tr>" for _ in range(6))
                     + "</a:tbl></a:graphicData></a:graphic></p:graphicFrame>")
        else:
            for k, g in enumerate(["ellipse", "roundRect", "chevron", "star5", "hexagon", "rightArrow"]):
                s.append(sp(4 + k, 500 + k % 3 * 135, 130 + k // 3 * 130, 120, 110, body([ap(words(rnd, 1), 1200)]), g, solid(f"accent{k + 1}")))
        parts += [(f"ppt/slides/slide{i}.xml", HEAD + f"<p:sld {ns}>{tree(''.join(s))}</p:sld>"), (f"ppt/slides/_rels/slide{i}.xml.rels", rels(r))]
        kinds.append((f"ppt/slides/slide{i}.xml", "presentationml.slide+xml"))
    colors = "".join(f"<a:{k}><a:srgbClr val=\"{v}\"/></a:{k}>" for k, v in zip("dk1 lt1 dk2 lt2 accent1 accent2 accent3 accent4 accent5 accent6 hlink folHlink".split(),
                     "202020 FFFFFF 1F3864 E7E6E6 4472C4 ED7D31 A5A5A5 FFC000 5B9BD5 70AD47 0563C1 954F72".split()))
    fnt = '<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>'
    ph = '<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>'
    theme = (HEAD + f'<a:theme xmlns:a="{A}" name="T"><a:themeElements><a:clrScheme name="T">{colors}</a:clrScheme><a:fontScheme name="T"><a:majorFont>{fnt}</a:majorFont><a:minorFont>{fnt}</a:minorFont></a:fontScheme>'
             f'<a:fmtScheme name="T"><a:fillStyleLst>{ph * 3}</a:fillStyleLst><a:lnStyleLst>{f"<a:ln>{ph}</a:ln>" * 3}</a:lnStyleLst><a:effectStyleLst>{"<a:effectStyle><a:effectLst/></a:effectStyle>" * 3}</a:effectStyleLst>'
             f'<a:bgFillStyleLst>{ph * 3}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>')
    cmap = '<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>'
    master = HEAD + f'<p:sldMaster {ns}>{tree(sp(9, 0, 520, 960, 20, "", fill=solid("accent1")))}{cmap}<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>'
    layout = HEAD + f'<p:sldLayout {ns}>{tree("")}</p:sldLayout>'
    ids = "".join(f'<p:sldId id="{255 + i}" r:id="rId{i}"/>' for i in range(1, n + 1))
    pres = HEAD + f'<p:presentation {ns}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdM"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>'
    media = [(f"ppt/media/image{k + 1}.png", paisaje(960 + 8 * k, 600)) for k in range(pics)]
    escribir_zip(path, [("[Content_Types].xml", types(kinds)), ("_rels/.rels", rels([("rId1", "officeDocument", "ppt/presentation.xml")])), ("ppt/presentation.xml", pres),
                        ("ppt/_rels/presentation.xml.rels", rels([(f"rId{i}", "slide", f"slides/slide{i}.xml") for i in range(1, n + 1)] + [("rIdM", "slideMaster", "slideMasters/slideMaster1.xml")])),
                        ("ppt/slideMasters/slideMaster1.xml", master), ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels([("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId2", "theme", "../theme/theme1.xml")])),
                        ("ppt/slideLayouts/slideLayout1.xml", layout), ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels([("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])),
                        ("ppt/theme/theme1.xml", theme)] + parts + media)


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    os.makedirs(sys.argv[1], exist_ok=True)
    docx(os.path.join(sys.argv[1], "long.docx"))
    xlsx(os.path.join(sys.argv[1], "formulas.xlsx"))
    pptx(os.path.join(sys.argv[1], "deck.pptx"))
