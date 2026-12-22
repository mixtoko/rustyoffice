"""Text documents in DOCX: what people write every day, in the markup Word uses."""
import os
import random

from large_samples import WORDS
from samples import CAB, CORE, NS_W, OFF, PKG, escribir_zip, imagen_en_linea, nucleo, paisaje, rels, tipos

WML = OFF + ".wordprocessingml"
CM = 360000


def text(rnd, n):
    t = " ".join(rnd.choice(WORDS) for _ in range(n))
    return t[0].upper() + t[1:] + "."


def r(t, pr=""):
    return f'<w:r>{pr and f"<w:rPr>{pr}</w:rPr>"}<w:t xml:space="preserve">{t}</w:t></w:r>'


TAB = "<w:r><w:tab/></w:r>"
B, I = "<w:b/>", "<w:i/>"


def p(c="", pr=""):
    if c and not c.startswith("<"):
        c = r(c)
    return f"<w:p>{pr and f'<w:pPr>{pr}</w:pPr>'}{c}</w:p>"


def s(style):
    return f'<w:pStyle w:val="{style}"/>'


def jc(a):
    return f'<w:jc w:val="{a}"/>'


def field(code, shown):
    return ('<w:r><w:fldChar w:fldCharType="begin"/></w:r>' f'<w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r>'
            '<w:r><w:fldChar w:fldCharType="separate"/></w:r>' f'{r(shown)}<w:r><w:fldChar w:fldCharType="end"/></w:r>')


def tc(c, w, pr=""):
    if not c.endswith("</w:p>"):
        c = p(c)
    return f'<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/>{pr}</w:tcPr>{c}</w:tc>'


def tr(cells, pr=""):
    return f'<w:tr>{pr and f"<w:trPr>{pr}</w:trPr>"}{"".join(cells)}</w:tr>'


def borders(kind="single", sz=4, color="auto", sides="top left bottom right insideH insideV"):
    return "<w:tblBorders>" + "".join(f'<w:{x} w:val="{kind}" w:sz="{sz}" w:space="0" w:color="{color}"/>' for x in sides.split()) + "</w:tblBorders>"


def tbl(widths, rows, pr=None, w=None):
    pr = borders() if pr is None else pr
    return (f'<w:tbl><w:tblPr>{pr if "tblStyle" in pr[:12] else ""}<w:tblW w:w="{w or sum(widths)}" w:type="dxa"/>{"" if "tblStyle" in pr[:12] else pr}</w:tblPr><w:tblGrid>'
            + "".join(f'<w:gridCol w:w="{x}"/>' for x in widths) + f"</w:tblGrid>{''.join(rows)}</w:tbl>")


def shade(c):
    return f'<w:shd w:val="clear" w:color="auto" w:fill="{c}"/>'


def sect(w=11906, h=16838, margins=(1417, 1417, 1417, 1417), refs="", extra="", land=False, kind=""):
    t, rt, b, l = margins
    return (f'<w:sectPr>{refs}{kind and f"""<w:type w:val="{kind}"/>"""}<w:pgSz w:w="{w}" w:h="{h}"{" w:orient=" + chr(34) + "landscape" + chr(34) if land else ""}/>'
            f'<w:pgMar w:top="{t}" w:right="{rt}" w:bottom="{b}" w:left="{l}" w:header="708" w:footer="708" w:gutter="0"/>{extra}</w:sectPr>')


def anchored(rid, w, h, x, y, wrap, n, rel=("column", "paragraph"), behind=0):
    """A floating picture; measures in EMU."""
    pic = imagen_en_linea(rid, w, h, n, f"Picture {n}", "landscape")
    a = pic.index("<a:graphic>")
    return (f'<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{n}" behindDoc="{behind}" '
            'locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/>'
            f'<wp:positionH relativeFrom="{rel[0]}">{x if isinstance(x, str) else f"<wp:posOffset>{x}</wp:posOffset>"}</wp:positionH>'
            f'<wp:positionV relativeFrom="{rel[1]}">{y if isinstance(y, str) else f"<wp:posOffset>{y}</wp:posOffset>"}</wp:positionV>'
            f'<wp:extent cx="{w}" cy="{h}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="{n}" name="Picture {n}"/>'
            + pic[a:].replace("</wp:inline>", "</wp:anchor>"))


def styles(font="Calibri", size=22, after=160, line=259, extra="", head_font="Calibri", head_color="2F5496"):
    head = "".join(
        f'<w:style w:type="paragraph" w:styleId="Heading{i}"><w:name w:val="heading {i}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/>'
        f'<w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{b}" w:after="{a}"/><w:outlineLvl w:val="{i - 1}"/></w:pPr>'
        f'<w:rPr><w:rFonts w:ascii="{head_font}" w:hAnsi="{head_font}"/><w:color w:val="{head_color}"/><w:sz w:val="{z}"/></w:rPr></w:style>'
        for i, z, b, a in [(1, 32, 240, 60), (2, 26, 160, 40), (3, 24, 120, 40)])
    toc = "".join(
        f'<w:style w:type="paragraph" w:styleId="TOC{i}"><w:name w:val="toc {i}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/>'
        f'<w:pPr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9062"/></w:tabs><w:spacing w:after="100"/><w:ind w:left="{220 * (i - 1)}"/></w:pPr></w:style>' for i in (1, 2, 3))
    return (f'{CAB}<w:styles {NS_W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}" w:cs="{font}"/>'
            f'<w:sz w:val="{size}"/><w:szCs w:val="{size}"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="{after}" w:line="{line}" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>'
            '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>'
            '<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/></w:style>'
            '<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/>'
            '<w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>'
            '<w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:basedOn w:val="TableNormal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:tblPr>'
            + borders() + '</w:tblPr></w:style>'
            '<w:style w:type="table" w:styleId="GridTable4"><w:name w:val="Grid Table 4 Accent 1"/><w:basedOn w:val="TableNormal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>'
            '<w:tblPr><w:tblStyleRowBandSize w:val="1"/><w:tblStyleColBandSize w:val="1"/>' + borders(color="8EAADB") + '</w:tblPr>'
            '<w:tblStylePr w:type="firstRow"><w:rPr><w:b/><w:color w:val="FFFFFF"/></w:rPr><w:tcPr>' + shade("4472C4") + '</w:tcPr></w:tblStylePr>'
            '<w:tblStylePr w:type="lastRow"><w:rPr><w:b/></w:rPr><w:tcPr><w:tcBorders><w:top w:val="double" w:sz="4" w:space="0" w:color="4472C4"/></w:tcBorders></w:tcPr></w:tblStylePr>'
            '<w:tblStylePr w:type="firstCol"><w:rPr><w:b/></w:rPr></w:tblStylePr>'
            '<w:tblStylePr w:type="band1Horz"><w:tcPr>' + shade("D9E2F3") + '</w:tcPr></w:tblStylePr></w:style>'
            '<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/><w:contextualSpacing/></w:pPr><w:rPr><w:spacing w:val="-10"/><w:kern w:val="28"/><w:sz w:val="56"/></w:rPr></w:style>'
            '<w:style w:type="paragraph" w:styleId="Header"><w:name w:val="header"/><w:basedOn w:val="Normal"/><w:pPr><w:tabs><w:tab w:val="center" w:pos="4536"/><w:tab w:val="right" w:pos="9072"/></w:tabs><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:style>'
            '<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="720"/><w:contextualSpacing/></w:pPr></w:style>'
            '<w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="200" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:i/><w:color w:val="44546A"/><w:sz w:val="18"/></w:rPr></w:style>'
            '<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="200"/><w:ind w:left="864" w:right="864"/><w:jc w:val="center"/></w:pPr><w:rPr><w:i/><w:color w:val="404040"/></w:rPr></w:style>'
            '<w:style w:type="paragraph" w:styleId="FootnoteText"><w:name w:val="footnote text"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:sz w:val="20"/></w:rPr></w:style>'
            '<w:style w:type="character" w:styleId="FootnoteReference"><w:name w:val="footnote reference"/><w:rPr><w:vertAlign w:val="superscript"/></w:rPr></w:style>'
            f'{head}{toc}{extra}</w:styles>')


def numbering():
    def lvl(i, fmt, t, left, hang=360, font="", extra="", pr=""):
        return (f'<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="{fmt}"/>{extra}<w:lvlText w:val="{t}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="{hang}"/></w:pPr>'
                + (f'<w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:hint="default"/>{pr}</w:rPr>' if font else pr and f"<w:rPr>{pr}</w:rPr>") + '</w:lvl>')
    bul = [("\uf0b7", "Symbol"), ("o", "Courier New"), ("\uf0a7", "Wingdings")]
    abstract = [
        "".join(lvl(i, "bullet", *(bul[i % 3][0], 720 * (i + 1)), font=bul[i % 3][1]) for i in range(9)),
        "".join(lvl(i, ["decimal", "lowerLetter", "lowerRoman"][i % 3], f"%{i + 1}.", 720 * (i + 1)) for i in range(9)),
        "".join(lvl(i, "decimal", ".".join(f"%{k + 1}" for k in range(i + 1)) + ("." if i == 0 else ""), 360 + 432 * i, 360 + 72 * i) for i in range(9)),
        "".join(lvl(i, ["upperRoman", "upperLetter", "decimal"][i % 3], f"%{i + 1})", 567 * (i + 1), 567, pr='<w:b/><w:color w:val="C00000"/>') for i in range(9)),
        "".join(lvl(i, "decimal", ".".join(f"%{k + 1}" for k in range(i + 1)), 432 + 144 * i, 432 + 144 * i, extra=f'<w:pStyle w:val="Heading{i + 1}"/>' if i < 3 else "") for i in range(9)),
    ]
    return (f'{CAB}<w:numbering {NS_W}>' + "".join(f'<w:abstractNum w:abstractNumId="{i}"><w:multiLevelType w:val="multilevel"/>{x}</w:abstractNum>' for i, x in enumerate(abstract))
            + "".join(f'<w:num w:numId="{i + 1}"><w:abstractNumId w:val="{i}"/></w:num>' for i in range(len(abstract)))
            + '<w:num w:numId="6"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num></w:numbering>')


def li(t, num, lvl=0, pr=""):
    return p(t, f'{s("ListParagraph")}<w:numPr><w:ilvl w:val="{lvl}"/><w:numId w:val="{num}"/></w:numPr>{pr}')


def docx(path, body, sty=None, parts=None, notes=None, endnotes=None, settings="", comments=None, charts=(), background="", num=None):
    """parts: {"header1": xml, "footer1": xml...}, reachable as rId_header1; charts: their parts, as rIdC1, rIdC2..."""
    parts = parts or {}
    rel = [("rIdS", "styles", "styles.xml"), ("rIdN", "numbering", "numbering.xml"), ("rIdSet", "settings", "settings.xml"), ("rIdP", "image", "media/image1.png")]
    ct = [("word/document.xml", WML + ".document.main+xml"), ("word/styles.xml", WML + ".styles+xml"), ("word/numbering.xml", WML + ".numbering+xml"),
          ("word/settings.xml", WML + ".settings+xml"), ("docProps/core.xml", CORE)]
    z = []
    for n, x in parts.items():
        k = n.rstrip("0123456789")
        tag = "hdr" if k == "header" else "ftr"
        rel.append((f"rId_{n}", k, f"{n}.xml"))
        ct.append((f"word/{n}.xml", f"{WML}.{k}+xml"))
        z += [(f"word/{n}.xml", f"{CAB}<w:{tag} {NS_W}>{x}</w:{tag}>"), (f"word/_rels/{n}.xml.rels", rels([("rIdP", "image", "media/image1.png")]))]
    for kind, v in (("footnote", notes), ("endnote", endnotes)):
        if v:
            rel.append((f"rId{kind}", kind + "s", kind + "s.xml"))
            ct.append((f"word/{kind}s.xml", f"{WML}.{kind}s+xml"))
            x = (f'<w:{kind} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{kind}><w:{kind} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{kind}>'
                 + "".join(f'<w:{kind} w:id="{i + 1}">' + p(f'<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:{kind}Ref/></w:r>{r(" " + t)}', s("FootnoteText")) + f"</w:{kind}>" for i, t in enumerate(v)))
            z.append((f"word/{kind}s.xml", f"{CAB}<w:{kind}s {NS_W}>{x}</w:{kind}s>"))
    if comments:
        rel.append(("rIdC", "comments", "comments.xml"))
        ct.append(("word/comments.xml", WML + ".comments+xml"))
        z.append(("word/comments.xml", f'{CAB}<w:comments {NS_W}>' + "".join(f'<w:comment w:id="{i}" w:author="Ana Roy" w:initials="AR" w:date="2026-12-01T09:00:00Z">{p(t)}</w:comment>' for i, t in enumerate(comments)) + "</w:comments>"))
    for i, x in enumerate(charts, 1):
        rel.append((f"rIdC{i}", "chart", f"charts/chart{i}.xml"))
        ct.append((f"word/charts/chart{i}.xml", OFF + ".drawingml.chart+xml"))
        z.append((f"word/charts/chart{i}.xml", x))
    escribir_zip(path, [
        ("[Content_Types].xml", tipos([("png", "image/png")], ct)),
        ("_rels/.rels", rels([("rId1", "officeDocument", "word/document.xml")]).replace(
            "</Relationships>", f'<Relationship Id="rId2" Type="{PKG}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>')),
        ("word/document.xml", f"{CAB}<w:document {NS_W}>{background}<w:body>{body}</w:body></w:document>"),
        ("word/_rels/document.xml.rels", rels(rel)), ("word/styles.xml", sty or styles()), ("word/numbering.xml", num or numbering()),
        ("word/settings.xml", f'{CAB}<w:settings {NS_W}>{settings}<w:defaultTabStop w:val="708"/><w:compat><w:compatSetting w:name="compatibilityMode" '
                              'w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>'),
        ("word/media/image1.png", IMAGE), ("docProps/core.xml", nucleo("Sample")), *z])


IMAGE = paisaje(240, 150)


def ref(n, kind="footnote"):
    return f'<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:{kind}Reference w:id="{n}"/></w:r>'


def report(path):
    rnd = random.Random(1)
    heads, body = [], ""
    for i in range(1, 7):
        t = f"{i} " + ["Summary", "Background", "Method", "Results", "Discussion", "Next steps"][i - 1]
        heads.append((1, t, i + 2))
        body += p(t, s("Heading1") + ("<w:pageBreakBefore/>" if i in (1, 4) else ""))
        for j in range(1, 4):
            h = f"{i}.{j} {text(rnd, 4)[:-1]}"
            heads.append((2, h, i + 2))
            body += p(h, s("Heading2"))
            for k in range(3):
                x = r(text(rnd, 25)) + r(" ") + r(text(rnd, 6), B) + r(" " + text(rnd, 18))
                if k == 1:
                    x += ref((i - 1) * 3 + j)
                body += p(x, jc("both"))
            if j == 2:
                w = [2400, 2200, 2200, 2272]
                body += tbl(w, [tr([tc(c, w[n]) for n, c in enumerate(["Region", "Sales", "Target", "Share"])], "<w:tblHeader/>")]
                            + [tr([tc(c if n == 0 else p(c, jc("right")), w[n]) for n, c in enumerate(row)]) for row in
                               [("North", "1,204", "1,100", "31 %"), ("South", "987", "1,000", "25 %"), ("East", "1,010", "950", "26 %"), ("Total", "3,201", "3,050", "100 %")]],
                            '<w:tblStyle w:val="GridTable4"/>').replace("</w:tblPr>", '<w:tblLook w:val="04E0" w:firstRow="1" w:lastRow="1" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr>', 1)
                body += p(r(f"Table {i}. ") + r(text(rnd, 7)), s("Caption") + '<w:spacing w:before="120"/>')
            if j == 3 and i % 2:
                body += p(imagen_en_linea("rIdP", 10 * CM, int(6.25 * CM), 10 + i, "Figure", "landscape"), "<w:keepNext/>" + jc("center"))
                body += p(r(f"Figure {i}. ") + r(text(rnd, 6)), s("Caption") + jc("center"))
    toc = p("Contents", s("Title"))
    for n, (lv, t, page) in enumerate(heads):
        c = r(t) + TAB + r(str(page))
        if n == 0:
            c = ('<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \\o "1-3" \\h \\z \\u </w:instrText></w:r>'
                 '<w:r><w:fldChar w:fldCharType="separate"/></w:r>') + c
        toc += p(c, s(f"TOC{lv}"))
    toc += p('<w:r><w:fldChar w:fldCharType="end"/></w:r>')
    cover = (p("", '<w:spacing w:before="3000"/>') + p(r("Annual report"), s("Title") + jc("center")) + p(r("Made for the comparison", '<w:sz w:val="32"/><w:color w:val="7F7F7F"/>'), jc("center"))
             + p(r("December 2026"), jc("center") + '<w:spacing w:before="6000"/>') + p('<w:r><w:br w:type="page"/></w:r>'))
    foot = p(r("Annual report") + TAB + TAB + r("Page ") + field("PAGE", "2") + r(" of ") + field("NUMPAGES", "9"),
             s("Header") + '<w:pBdr><w:top w:val="single" w:sz="4" w:space="4" w:color="808080"/></w:pBdr>')
    refs = '<w:headerReference w:type="default" r:id="rId_header1"/><w:headerReference w:type="first" r:id="rId_header2"/><w:footerReference w:type="default" r:id="rId_footer1"/><w:footerReference w:type="first" r:id="rId_footer2"/>'
    docx(path, cover + toc + body + sect(refs=refs, extra="<w:titlePg/>"), parts={
        "header1": p(r("Helios Ltd", I) + TAB + TAB + r("Internal"), s("Header")), "header2": p("", s("Header")), "footer1": foot, "footer2": p("", s("Header"))},
        notes=[text(rnd, 9 + i % 14) for i in range(18)])


def tables(path):
    rnd = random.Random(2)
    d = p("Tables", s("Heading1"))
    # Merged cells, alignment, own borders and shading.
    w = [1500, 1900, 1900, 1900, 1872]
    vm = lambda a: f'<w:vMerge{a}/>'
    d += tbl(w, [
        tr([tc(p(r("Schedule", B), jc("center")), sum(w), '<w:gridSpan w:val="5"/>' + shade("1F3864")).replace("<w:b/>", '<w:b/><w:color w:val="FFFFFF"/>')], '<w:trHeight w:val="567"/>'),
        tr([tc(p("Team"), w[0], vm(' w:val="restart"') + shade("D9D9D9") + '<w:vAlign w:val="center"/>'), tc(p("Morning", jc("center")), w[1] + w[2], '<w:gridSpan w:val="2"/>'), tc(p("Afternoon", jc("center")), w[3] + w[4], '<w:gridSpan w:val="2"/>')]),
        tr([tc("", w[0], vm("") + shade("D9D9D9"))] + [tc(p(x, jc("center")), w[i + 1], shade("F2F2F2")) for i, x in enumerate(["9 to 11", "11 to 13", "14 to 16", "16 to 18"])]),
        tr([tc("Red", w[0]), tc(text(rnd, 8), w[1] + w[2] + w[3], '<w:gridSpan w:val="3"/>'), tc("-", w[4], '<w:vAlign w:val="bottom"/>')], '<w:cantSplit/><w:trHeight w:val="850" w:hRule="exact"/>'),
        tr([tc("Blue", w[0]), tc(text(rnd, 5), w[1], '<w:tcBorders><w:top w:val="double" w:sz="6" w:space="0" w:color="C00000"/><w:left w:val="single" w:sz="18" w:space="0" w:color="C00000"/><w:bottom w:val="dashed" w:sz="8" w:space="0" w:color="C00000"/><w:right w:val="nil"/></w:tcBorders>'),
            tc(text(rnd, 5), w[2], '<w:textDirection w:val="btLr"/>'), tc(text(rnd, 5), w[3]), tc(p("right", jc("right")) + p("two", jc("right")), w[4])], '<w:trHeight w:val="1400"/>')])
    d += p(text(rnd, 30), '<w:spacing w:before="240"/>')
    # Centred, narrow, without borders except lines between rows.
    w = [2500, 1500]
    d += tbl(w, [tr([tc(a, w[0]), tc(p(b, jc("right")), w[1])]) for a, b in [("Net", "1,000.00"), ("Tax 21 %", "210.00"), ("Total", "1,210.00")]], jc("center") + borders(sides="top bottom insideH", color="7F7F7F"))
    d += p()
    # Nested table and cell margins.
    inner = tbl([1200, 1200], [tr([tc("a", 1200), tc("b", 1200)]), tr([tc("c", 1200), tc("d", 1200)])], borders(kind="dotted", color="4472C4"))
    mar = '<w:tblCellMar><w:top w:w="150" w:type="dxa"/><w:left w:w="250" w:type="dxa"/><w:bottom w:w="150" w:type="dxa"/><w:right w:w="250" w:type="dxa"/></w:tblCellMar>'
    d += tbl([5000, 4072], [tr([tc(p("Outside, before") + inner + p("Outside, after"), 5000), tc(p(text(rnd, 25)), 4072)])], borders(sz=8) + mar)
    d += p()
    # A long one, with the header repeated and rows of different height.
    w = [700, 3000, 3500, 1872]
    look = '<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/>'
    d += tbl(w, [tr([tc(x, w[i]) for i, x in enumerate(["No.", "Item", "Notes", "Amount"])], "<w:cantSplit/><w:tblHeader/>")]
             + [tr([tc(str(i), w[0]), tc(text(rnd, 3), w[1]), tc(text(rnd, 3 + i * 7 % 17), w[2]), tc(p(f"{rnd.randint(10, 9999)}.{rnd.randint(0, 99):02}", jc("right")), w[3])]) for i in range(1, 46)],
             '<w:tblStyle w:val="GridTable4"/>').replace("</w:tblPr>", look + "</w:tblPr>", 1)
    d += p("After the table.")
    # Automatic widths in percent.
    d += tbl([3000, 3000, 3072], [tr([tc("One", 3000), tc("Two", 3000), tc("Three", 3072)])]).replace('w:w="9072" w:type="dxa"', 'w:w="5000" w:type="pct"')
    docx(path, d + p() + sect())


def columns(path):
    rnd = random.Random(3)
    cols = lambda n, sep=0: f'<w:cols w:num="{n}" w:space="567"{" w:sep=" + chr(34) + "1" + chr(34) if sep else ""}/>'
    brk = lambda n, sep=0, kind="continuous": p("", sect(extra=cols(n, sep), kind=kind))
    d = p("The Quarterly", s("Title") + jc("center") + '<w:pBdr><w:bottom w:val="double" w:sz="6" w:space="6" w:color="1F3864"/></w:pBdr>')
    d += p(text(rnd, 14), jc("center")) + p("", sect(kind="continuous"))
    for i in range(3):
        d += p(text(rnd, 4)[:-1], s("Heading2"))
        if i == 0:
            d += ('<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap="drop" w:lines="3" w:wrap="around" w:vAnchor="text" w:hAnchor="text"/><w:spacing w:after="0" w:line="805" w:lineRule="exact"/><w:textAlignment w:val="baseline"/></w:pPr>'
                  + r("O", '<w:position w:val="-6"/><w:sz w:val="100"/>') + "</w:p>" + p("nce " + text(rnd, 60), jc("both")))
        d += "".join(p(text(rnd, 45), jc("both") + '<w:ind w:firstLine="284"/><w:spacing w:after="0"/>') for _ in range(3))
    d += brk(2, 1)
    d += p("In brief", s("Heading1"))
    d += brk(1)
    for i in range(6):
        d += p(r(text(rnd, 3)[:-1] + ": ", B) + r(text(rnd, 22)))
        if i == 1:
            d += p('<w:r><w:br w:type="column"/></w:r>' + r(text(rnd, 10)))
    d += brk(3)
    d += p(text(rnd, 40))
    docx(path, d + sect(kind="continuous"), styles("Times New Roman", 22, 120, 240, head_font="Arial", head_color="1F3864"))


def pictures(path):
    rnd = random.Random(4)
    sq = lambda side="bothSides": f'<wp:wrapSquare wrapText="{side}"/>'
    al = lambda a: f"<wp:align>{a}</wp:align>"
    body = lambda n=70: r(text(rnd, n))
    d = p("Pictures and text", s("Heading1"))
    d += p(anchored("rIdP", 5 * CM, int(3.1 * CM), 0, 0, sq(), 21) + body(90), jc("both"))
    d += p(anchored("rIdP", 5 * CM, int(3.1 * CM), al("right"), int(.3 * CM), sq(), 22, ("margin", "paragraph")) + body(90))
    d += p(anchored("rIdP", 6 * CM, int(3.75 * CM), al("center"), int(.5 * CM), "<wp:wrapTopAndBottom/>", 23) + body(40))
    d += p(anchored("rIdP", 4 * CM, int(2.5 * CM), int(6 * CM), int(.6 * CM), sq(), 24) + body(110))
    d += p(anchored("rIdP", 17 * CM, int(3 * CM), 2 * CM, 24 * CM, "<wp:wrapNone/>", 25, ("page", "page"), 1) + body(30))
    box = lambda w, h, x, y, content, fill, n, wrap: (
        '<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor distT="45720" distB="45720" distL="114300" distR="114300" simplePos="0" '
        f'relativeHeight="{n}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{x}</wp:posOffset></wp:positionH>'
        f'<wp:positionV relativeFrom="paragraph"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{w}" cy="{h}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="{n}" name="Box {n}"/>'
        '<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr>'
        f'<a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{fill}"/></a:solidFill><a:ln w="9525"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></wps:spPr>'
        f'<wps:txbx><w:txbxContent>{content}</w:txbxContent></wps:txbx><wps:bodyPr lIns="91440" tIns="45720" rIns="91440" bIns="45720" anchor="t"/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r>')
    d += p("Text boxes", s("Heading2"))
    d += p(box(5 * CM, 3 * CM, 10 * CM, 0, p(r("Remember", B), jc("center")) + p(text(rnd, 10)), "FFF2CC", 31, sq()) + body(90))
    d += p(box(6 * CM, 2 * CM, 0, 0, p(text(rnd, 8)), "DEEBF7", 32, "<wp:wrapTopAndBottom/>") + body(60))
    d += p(imagen_en_linea("rIdP", 3 * CM, int(1.9 * CM), 33, "Inline", "x") + r(" in line with the text ") + imagen_en_linea("rIdP", CM, int(.6 * CM), 34, "Inline", "x") + r(" " + text(rnd, 20)))
    docx(path, d + sect())


def lists(path):
    rnd = random.Random(5)
    d = p("Lists", s("Heading1")) + p("Shopping:")
    for t, v in [("Fruit", 0), ("Apples", 1), ("Green", 2), ("Red", 2), ("Pears", 1), ("Bread", 0)]:
        d += li(t, 1, v)
    d += p("Steps, with a long one:", '<w:spacing w:before="200"/>')
    for i, v in enumerate([0, 0, 1, 1, 2, 2, 1, 0]):
        d += li(text(rnd, 5 if i != 1 else 40), 2, v)
    d += p("Starts again:")
    for _ in range(11):
        d += li(text(rnd, 4), 6)
    d += p("Contract:")
    for v in [0, 1, 1, 2, 2, 0, 1]:
        d += li(text(rnd, 16), 3, v)
    d += p("Outline:")
    for v in [0, 1, 2, 2, 1, 0]:
        d += li(text(rnd, 5), 4, v, '<w:spacing w:after="120"/>')
    d += p("Own indents")
    d += li(text(rnd, 30), 1, 0, '<w:ind w:left="2000" w:hanging="700"/>') + li(text(rnd, 30), 1, 0, '<w:ind w:left="0" w:firstLine="400"/>')
    docx(path, d + sect())


def sections(path):
    rnd = random.Random(6)
    ref_ = lambda k, t, n: f'<w:{k}Reference w:type="{t}" r:id="rId_{n}"/>'
    refs = ref_("header", "default", "header1") + ref_("header", "even", "header2") + ref_("header", "first", "header3") + ref_("footer", "default", "footer1") + ref_("footer", "even", "footer2")
    body = lambda n: "".join(p(text(rnd, 60)) for _ in range(n))
    d = p("Portrait", s("Heading1")) + body(14) + p("", sect(refs=refs, extra='<w:pgNumType w:fmt="lowerRoman" w:start="1"/><w:titlePg/>'))
    d += p("Landscape", s("Heading1")) + body(6)
    w = [2000] * 7
    d += tbl(w, [tr([tc(f"{a}{b}", 2000) for a in "ABCDEFG"]) for b in range(1, 6)], '<w:tblStyle w:val="TableGrid"/>')
    d += p("", sect(16838, 11906, land=True, extra='<w:pgNumType w:start="1"/>'))
    d += p("Letter, wide margins", s("Heading1")) + body(5)
    docx(path, d + sect(12240, 15840, (2000, 2800, 2000, 2800), refs=ref_("header", "default", "header4")), parts={
        "header1": p(r("Odd page") + TAB + TAB + field("PAGE", "1"), s("Header")), "header2": p(field("PAGE", "2") + TAB + TAB + r("Even page"), s("Header")),
        "header3": p(r("First page", B), s("Header") + jc("center")), "footer1": p(r("Odd footer"), s("Header") + jc("right")), "footer2": p("Even footer", s("Header")),
        "header4": p(imagen_en_linea("rIdP", 2 * CM, int(1.25 * CM), 41, "Logo", "x") + r("  Three lines of header"), s("Header")) + p("Second line", s("Header")) + p("Third line", s("Header"))},
        settings="<w:evenAndOddHeaders/>")


def invoice(path):
    d = tbl([5000, 4072], [tr([tc(p(r("HELIOS LTD", B + '<w:sz w:val="36"/><w:color w:val="C55A11"/>')) + p("12 Harbour Street") + p("Bristol BS1 4RN"), 5000),
                                tc(p(r("INVOICE", '<w:sz w:val="48"/>'), jc("right")) + p("No. 2026-0148", jc("right")) + p("1 December 2026", jc("right")), 4072)])], borders("nil"))
    tight = '<w:spacing w:after="0"/>'
    d += p("", tight) + p(r("Bill to", B), tight) + "".join(p(x, tight) for x in ["Marlow Outdoor Stores", "Unit 4, Mill Road", "Leeds LS9 8AG"]) + p()
    w = [4700, 1000, 1500, 1872]
    rows = [("Solar charger 20 W", 12, 39.5), ("Backpack, 40 litres, with a rain cover and side pockets", 5, 89.0), ("Lantern", 30, 14.25), ("Delivery", 1, 25.0)]
    head = [tc(p(r(x, B + '<w:color w:val="FFFFFF"/>'), tight + (jc("right") if i else "")), w[i], shade("C55A11")) for i, x in enumerate(["Description", "Qty", "Price", "Amount"])]
    line = lambda c, pr="": tr([tc(p(x, tight + (jc("right") if i else "")), w[i], pr) for i, x in enumerate(c)], '<w:trHeight w:val="400"/>')
    total = sum(a * b for _, a, b in rows)
    d += tbl(w, [tr(head)] + [line((n, str(q), f"£{x:,.2f}", f"£{q * x:,.2f}")) for n, q, x in rows]
             + [tr([tc(p(r(a, b), tight + jc("right")), sum(w[:3]), '<w:gridSpan w:val="3"/><w:tcBorders><w:left w:val="nil"/><w:bottom w:val="nil"/></w:tcBorders>'), tc(p(r(v, b), tight + jc("right")), w[3])])
                for a, v, b in [("Net", f"£{total:,.2f}", ""), ("VAT 20 %", f"£{total * .2:,.2f}", ""), ("Total", f"£{total * 1.2:,.2f}", B)]], borders(color="BFBFBF"))
    d += p("Payment within 30 days to the account below.", '<w:spacing w:before="400"/>')
    d += p(r("IBAN") + TAB + r("GB00 HELI 0000 0000 0000 00"), '<w:tabs><w:tab w:val="left" w:pos="2000"/></w:tabs>' + tight) + p(r("BIC") + TAB + r("HELIGB00"), '<w:tabs><w:tab w:val="left" w:pos="2000"/></w:tabs>' + tight)
    docx(path, d + sect(margins=(1134, 1417, 1134, 1417), refs='<w:footerReference w:type="default" r:id="rId_footer1"/>'),
         parts={"footer1": p(r("Helios Ltd · Company No. 0000000 · hello@helios.example", '<w:sz w:val="16"/><w:color w:val="7F7F7F"/>'), jc("center"))})


def cv(path):
    rnd = random.Random(7)
    side, main = 3000, 7466
    tight = '<w:spacing w:after="40" w:line="240" w:lineRule="auto"/>'
    white = '<w:color w:val="FFFFFF"/>'
    left = p(imagen_en_linea("rIdP", 4 * CM, int(2.5 * CM), 51, "Photo", "x"), jc("center"))
    for h, v in [("Contact", ["+44 0000 000000", "ana@roy.example", "Bristol"]), ("Skills", ["Rust", "Analysis", "Writing"]), ("Languages", ["English", "Spanish"])]:
        left += p(r(h.upper(), B + white + '<w:spacing w:val="40"/>'), '<w:spacing w:before="240" w:after="60"/><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="FFFFFF"/></w:pBdr>')
        left += "".join(p(r(x, white + '<w:sz w:val="20"/>'), tight) for x in v)
    right = p(r("Ana Roy", '<w:sz w:val="60"/><w:color w:val="1F3864"/>'), tight) + p(r("Data analyst", '<w:smallCaps/><w:sz w:val="28"/><w:color w:val="7F7F7F"/>'), tight)
    for h in ("Experience", "Education"):
        right += p(r(h, B + '<w:color w:val="1F3864"/><w:sz w:val="26"/>'), '<w:spacing w:before="240" w:after="60"/><w:pBdr><w:bottom w:val="single" w:sz="8" w:space="1" w:color="1F3864"/></w:pBdr>')
        for y in range(3 if h == "Experience" else 2):
            right += p(r(text(rnd, 3)[:-1], B) + TAB + r(f"{2024 - 3 * y} – {2026 - 3 * y}", I), '<w:tabs><w:tab w:val="right" w:pos="7200"/></w:tabs>' + tight)
            right += "".join(li(text(rnd, 12), 1, 0, '<w:ind w:left="360" w:hanging="260"/>' + tight) for _ in range(3))
    d = tbl([side, main], [tr([tc(left, side, shade("1F3864")), tc(right, main)], '<w:trHeight w:val="14500"/>')], '<w:tblLayout w:type="fixed"/>' + '<w:tblCellMar><w:left w:w="170" w:type="dxa"/><w:right w:w="170" w:type="dxa"/></w:tblCellMar>')
    docx(path, d + p("", '<w:spacing w:after="0" w:line="20" w:lineRule="exact"/>') + sect(margins=(720, 720, 720, 720)))


def letter(path):
    rnd = random.Random(8)
    tight = '<w:spacing w:after="0"/>'
    d = "".join(p(x, tight + jc("right")) for x in ["Ana Roy", "3 Station Road", "Bristol BS2 0AB"]) + p()
    d += "".join(p(x, tight) for x in ["Marlow Outdoor Stores", "Unit 4, Mill Road", "Leeds LS9 8AG"]) + p() + p("1 December 2026") + p(r("Subject: " + text(rnd, 6)[:-1], B)) + p("Dear Sir or Madam,")
    d += "".join(p(text(rnd, 70), jc("both")) for _ in range(4)) + p("Yours faithfully,", '<w:spacing w:before="240" w:after="960"/>') + p("Ana Roy")
    d += p(r("Enc.:") + TAB + r("Two copies"), '<w:tabs><w:tab w:val="left" w:pos="1134"/></w:tabs>')
    docx(path, d + sect(margins=(1985, 1701, 1417, 1701)), styles("Times New Roman", 24, 200, 276))


def typography(path):
    rnd = random.Random(9)
    d = p("Letters", s("Heading1"))
    d += p("".join(r(t + " ", pr) for t, pr in [
        ("Bold", B), ("italic", I), ("both", B + I), ("underlined", '<w:u w:val="single"/>'), ("double", '<w:u w:val="double"/>'), ("wave", '<w:u w:val="wave" w:color="FF0000"/>'),
        ("words only", '<w:u w:val="words"/>'), ("struck", "<w:strike/>"), ("twice", "<w:dstrike/>"), ("Small Caps", "<w:smallCaps/>"), ("capitals", "<w:caps/>"), ("spaced", '<w:spacing w:val="60"/>'), ("tight", '<w:spacing w:val="-20"/>'),
        ("wide", '<w:w w:val="150"/>'), ("raised", '<w:position w:val="10"/>'), ("H", ""), ("2", '<w:vertAlign w:val="subscript"/>'), ("O, m", ""), ("2", '<w:vertAlign w:val="superscript"/>'), ("yellow", '<w:highlight w:val="yellow"/>'),
        ("shaded", shade("C6E0B4")), ("boxed", '<w:bdr w:val="single" w:sz="4" w:space="0" w:color="auto"/>'), ("big", '<w:sz w:val="48"/>'), ("tiny", '<w:sz w:val="12"/>'), ("mono", '<w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/>'),
        ("red", '<w:color w:val="FF0000"/>'), ("hidden", "<w:vanish/>"), ("outline", "<w:outline/>"), ("shadow", "<w:shadow/>")]))
    d += p("Paragraphs", s("Heading1"))
    for pr in ['<w:spacing w:line="240" w:lineRule="auto"/>', '<w:spacing w:line="360" w:lineRule="auto"/>', '<w:spacing w:line="480" w:lineRule="auto"/>', '<w:spacing w:line="240" w:lineRule="exact"/>', '<w:spacing w:line="500" w:lineRule="atLeast"/>',
               '<w:ind w:left="1000" w:right="1000"/>', '<w:ind w:left="1000" w:hanging="1000"/>', '<w:ind w:firstLine="700"/>', jc("center"), jc("right"), jc("both"), '<w:spacing w:before="600" w:after="600"/>',
               '<w:pBdr><w:top w:val="single" w:sz="12" w:space="4" w:color="4472C4"/><w:left w:val="single" w:sz="12" w:space="4" w:color="4472C4"/><w:bottom w:val="single" w:sz="12" w:space="4" w:color="4472C4"/><w:right w:val="single" w:sz="12" w:space="4" w:color="4472C4"/></w:pBdr>' + shade("DEEBF7"),
               '<w:pBdr><w:left w:val="single" w:sz="48" w:space="8" w:color="ED7D31"/></w:pBdr>']:
        d += p(text(rnd, 34), pr)
    d += p(text(rnd, 25), s("Quote"))
    d += p("Tabs", s("Heading1"))
    tabs = '<w:tabs><w:tab w:val="left" w:pos="1500"/><w:tab w:val="center" w:pos="4000" w:leader="dot"/><w:tab w:val="right" w:pos="6500" w:leader="underscore"/><w:tab w:val="decimal" w:pos="8000" w:leader="hyphen"/></w:tabs><w:spacing w:after="0"/>'
    d += "".join(p(r(a) + TAB + r(b) + TAB + r(c) + TAB + r(e) + TAB + r(f), tabs) for a, b, c, e, f in [("One", "left", "centre", "right", "12.5"), ("Two", "a longer left", "c", "r", "1,234.75"), ("Three", "x", "wide centre", "far right", "0.125")])
    d += p(r("Default") + TAB + r("tab") + TAB + TAB + r("stops"))
    d += p(r("Line one") + "<w:r><w:br/></w:r>" + r("line two after a break, justified") + "<w:r><w:br/></w:r>" + r(text(rnd, 20)), jc("both"))
    for i in range(12):
        d += p(text(rnd, 55), "<w:keepLines/>" + ("<w:keepNext/>" if i % 3 == 0 else ""))
    docx(path, d + sect(), styles("Arial", 20, 120, 264, head_font="Arial"))


def numbered(path):
    """Chapters numbered by the styles, endnotes, cross references and tracked changes."""
    rnd = random.Random(10)
    sty = styles("Georgia", 21, 140, 288, head_font="Georgia")
    for i in (1, 2, 3):
        sty = sty.replace(f'<w:name w:val="heading {i}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>',
                          f'<w:name w:val="heading {i}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:numPr><w:ilvl w:val="{i - 1}"/><w:numId w:val="5"/></w:numPr>')
    d, n = "", 0
    for lv in [1, 2, 3, 3, 2, 1, 2, 2, 3, 1]:
        d += p(text(rnd, 5)[:-1], s(f"Heading{lv}"))
        n += 1
        d += p(r(text(rnd, 30)) + (ref(n // 2, "endnote") if n % 2 == 0 else "") + r(" " + text(rnd, 25)))
        if n == 3:
            d += p(r("Kept, ") + f'<w:ins w:id="90" w:author="Ana Roy" w:date="2026-12-01T09:00:00Z">{r("added, ")}</w:ins><w:del w:id="91" w:author="Ana Roy" w:date="2026-12-01T09:00:00Z"><w:r><w:delText>removed, </w:delText></w:r></w:del>' + r("kept."))
    docx(path, d + sect(), sty, endnotes=[text(rnd, 10) for _ in range(5)])


def form(path):
    line = lambda a, b: p(r(a + ": ") + r(b.ljust(4), '<w:u w:val="single"/>') + TAB, '<w:tabs><w:tab w:val="right" w:leader="underscore" w:pos="9000"/></w:tabs>')
    box = lambda on: f'<w:sdt><w:sdtPr><w14:checkbox><w14:checked w14:val="{int(on)}"/></w14:checkbox></w:sdtPr><w:sdtContent>{r("☒" if on else "☐", "<w:rFonts w:ascii=" + chr(34) + "MS Gothic" + chr(34) + " w:hAnsi=" + chr(34) + "MS Gothic" + chr(34) + " w:eastAsia=" + chr(34) + "MS Gothic" + chr(34) + "/>")}</w:sdtContent></w:sdt>'
    d = p("Registration form", s("Title")) + line("Name", "Ana Roy") + line("Address", "")
    d += p(r("Member  ") + box(True) + r(" Yes   ") + box(False) + r(" No"))
    d += p(r("Country: ") + f'<w:sdt><w:sdtPr><w:dropDownList><w:listItem w:displayText="Spain" w:value="1"/></w:dropDownList></w:sdtPr><w:sdtContent>{r("Spain")}</w:sdtContent></w:sdt>')
    w = [3024] * 3
    d += tbl(w, [tr([tc(x, 3024) for x in ["Date", "Place", "Signature"]]), tr([tc("", 3024)] * 3, '<w:trHeight w:val="1200" w:hRule="atLeast"/>')], '<w:tblStyle w:val="TableGrid"/>')
    d += p() + p(field("DATE \\@ &quot;d MMMM yyyy&quot;", "1 December 2026").replace("DATE", "CREATEDATE"))
    docx(path, d + sect(), styles("Arial", 22))


def write(d):
    for f in (report, tables, columns, pictures, lists, sections, invoice, cv, letter, typography, numbered, form):
        f(os.path.join(d, f"w-{f.__name__}.docx"))
