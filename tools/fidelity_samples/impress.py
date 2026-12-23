"""Presentations in PPTX: placeholders that inherit from layout and master, lists, shapes, tables, pictures."""
import os
import random

from large_samples import WORDS
from samples import CAB, NS_P, OFF, escribir_zip, grafico_columnas, rels, tema, tipos
from writer import IMAGE, text

PML = OFF + ".presentationml"
INCH = 914400
CLR = ('bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" '
       'accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"')
NV = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'


def xfrm(x, y, w, h, extra="", tag="a:xfrm"):
    e = [int(v * INCH) for v in (x, y, w, h)]
    return f'<{tag}{extra}><a:off x="{e[0]}" y="{e[1]}"/><a:ext cx="{e[2]}" cy="{e[3]}"/></{tag}>'


def fill(c):
    if c is None:
        return "<a:noFill/>"
    return c if c.startswith("<") else f'<a:solidFill><a:{"srgbClr" if len(c) == 6 and c[0] in "0123456789ABCDEF" else "schemeClr"} val="{c}"/></a:solidFill>'


def run(t, pr="", inner=""):
    return f'<a:r><a:rPr lang="en-US"{pr}>{inner}</a:rPr><a:t>{t}</a:t></a:r>'


def para(c, pr="", inner=""):
    if not c.startswith("<") and c:
        c = run(c)
    return f"<a:p>{f'<a:pPr{pr}>{inner}</a:pPr>' if pr or inner else ''}{c}</a:p>"


def shape(n, box=None, prst="rect", f="accent2", line=None, content="", body=' wrap="square" anchor="ctr"', inner="", ph="", rot="", adj="", effect=""):
    geo = f'<a:prstGeom prst="{prst}"><a:avLst>{adj}</a:avLst></a:prstGeom>' if not ph else ""
    look = f"{fill(f)}{line or '<a:ln><a:noFill/></a:ln>'}{effect}" if not ph else ""
    return (f'<p:sp><p:nvSpPr><p:cNvPr id="{n}" name="Shape {n}"/><p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{xfrm(*box, rot) if box else ""}{geo}{look}</p:spPr>'
            f'<p:txBody><a:bodyPr{body}>{inner}</a:bodyPr><a:lstStyle/>{content or para("")}</p:txBody></p:sp>')


def ph(kind, idx=None):
    return f'<p:ph{f" type={chr(34)}{kind}{chr(34)}" if kind else ""}{f" idx={chr(34)}{idx}{chr(34)}" if idx is not None else ""}/>'


def holder(n, kind, content, idx=None, box=None, body=""):
    return shape(n, box, ph=ph(kind, idx), content=content, body=body)


def slide(shapes, layout=2, bg="", extra=()):
    return (f'{CAB}<p:sld {NS_P}><p:cSld>{bg}<p:spTree>{NV}{"".join(shapes)}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>', layout, extra)


def picture(n, rid, box, crop="", geo="rect", rot=""):
    return (f'<p:pic><p:nvPicPr><p:cNvPr id="{n}" name="Picture"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{rid}"/>{crop}<a:stretch><a:fillRect/></a:stretch></p:blipFill>'
            f'<p:spPr>{xfrm(*box, rot)}<a:prstGeom prst="{geo}"><a:avLst/></a:prstGeom></p:spPr></p:pic>')


def frame(n, box, uri, x):
    return (f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{n}" name="Frame {n}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>{xfrm(*box, tag="p:xfrm")}'
            f'<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/{uri}">{x}</a:graphicData></a:graphic></p:graphicFrame>')


def conn(n, b, extra, l, k="line"):
    return f'<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="{n}" name="Line {n}"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{xfrm(*b, extra)}<a:prstGeom prst="{k}"><a:avLst/></a:prstGeom>{l}</p:spPr></p:cxnSp>'


def table(n, box, widths, rows, style="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}", look=' firstRow="1" bandRow="1"', height=.4):
    """rows: lists of cells, each a text or (text, attributes, properties)."""
    c = lambda v: (f'<a:tc{v[1]}><a:txBody><a:bodyPr/><a:lstStyle/>{para(v[0])}</a:txBody>{v[2] or "<a:tcPr/>"}</a:tc>' if isinstance(v, tuple) else
                   f'<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{para(v)}</a:txBody><a:tcPr/></a:tc>')
    return frame(n, box, "table", f'<a:tbl><a:tblPr{look}>{f"<a:tableStyleId>{style}</a:tableStyleId>" if style else ""}</a:tblPr><a:tblGrid>' + "".join(f'<a:gridCol w="{int(w * INCH)}"/>' for w in widths)
                 + "</a:tblGrid>" + "".join(f'<a:tr h="{int(height * INCH)}">{"".join(map(c, r))}</a:tr>' for r in rows) + "</a:tbl>")


def pptx(path, slides, size=(13.333, 7.5), bg='<p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>', decoration="", charts=()):
    """charts: chart parts besides the first one, reachable as rIdC2, rIdC3..."""
    W, H = size
    title, body = (.92, .4, W - 1.84, 1.45), (.92, 2, W - 1.84, H - 2.74)
    foot = [(5, "dt", 10, (.92, H - .55, 3, .4), "l", "1/12/2026"), (6, "ftr", 11, (W / 2 - 2.25, H - .55, 4.5, .4), "ctr", ""), (7, "sldNum", 12, (W - 3.92, H - .55, 3, .4), "r", "")]
    num = '<a:fld id="{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}" type="slidenum"><a:rPr lang="en-US"/><a:t>‹#›</a:t></a:fld>'
    small = [holder(n, k, para(num if k == "sldNum" else t) if t or k == "sldNum" else "", i, b).replace("<a:lstStyle/>", f'<a:lstStyle><a:lvl1pPr algn="{al}"><a:defRPr sz="1200"><a:solidFill><a:srgbClr val="898989"/></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>')
             for n, k, i, b, al, t in foot]
    geo = lambda x: x.replace("</a:xfrm>", '</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>', 1)
    levels = "".join(f'<a:lvl{i + 1}pPr marL="{228600 + 457200 * i}" indent="-228600" algn="l"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPts val="{1000 if i == 0 else 500}"/></a:spcBef><a:buFont typeface="Arial"/><a:buChar char="•"/>'
                     f'<a:defRPr sz="{z}"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl{i + 1}pPr>' for i, z in enumerate([2800, 2400, 2000, 1800, 1800]))
    master = (f'{CAB}<p:sldMaster {NS_P}><p:cSld>{bg}<p:spTree>{NV}{decoration}' + geo(holder(2, "title", para("Title"), None, title, ' anchor="ctr"').replace('anchor="ctr">', 'anchor="ctr"><a:normAutofit/>'))
              + geo(holder(3, "body", "".join(para(f"Level {i + 1}", f' lvl="{i}"') for i in range(5)), 1, body).replace("<a:bodyPr>", "<a:bodyPr><a:normAutofit/>")) + "".join(map(geo, small)) + f'</p:spTree></p:cSld><p:clrMap {CLR}/>'
              '<p:sldLayoutIdLst>' + "".join(f'<p:sldLayoutId id="{2147483649 + i}" r:id="rId{i + 1}"/>' for i in range(4)) + '</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn="l"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:buNone/>'
              '<a:defRPr sz="4400"><a:solidFill><a:schemeClr val="tx2"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle>'
              f'<p:bodyStyle>{levels}</p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>')
    plain = [holder(n, k, "", i) for n, k, i, *_ in foot]
    half = (W - 2) / 2
    lay = lambda name, kind, x: f'{CAB}<p:sldLayout {NS_P} type="{kind}" preserve="1"><p:cSld name="{name}"><p:spTree>{NV}{x}{"".join(plain)}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>'
    layouts = [
        lay("Title Slide", "title", holder(2, "ctrTitle", "", None, (W / 8, 1.23, W * .75, 2.6), ' anchor="b"').replace("<a:lstStyle/>", '<a:lstStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="6000"/></a:lvl1pPr></a:lstStyle>')
            + holder(3, "subTitle", "", 1, (W / 8, 3.94, W * .75, 1.8)).replace("<a:lstStyle/>", '<a:lstStyle><a:lvl1pPr marL="0" indent="0" algn="ctr"><a:buNone/><a:defRPr sz="2400"/></a:lvl1pPr></a:lstStyle>')),
        lay("Title and Content", "obj", holder(2, "title", "") + holder(3, None, "", 1)),
        lay("Two Content", "twoObj", holder(2, "title", "") + holder(3, None, "", 1, (.92, 2, half, H - 2.74)) + holder(4, None, "", 2, (1.08 + half, 2, half, H - 2.74))),
        lay("Blank", "blank", "")]
    d = lambda i: f"ppt/slides/slide{i + 1}.xml"
    ct = [("ppt/presentation.xml", PML + ".presentation.main+xml"), ("ppt/slideMasters/slideMaster1.xml", PML + ".slideMaster+xml"), ("ppt/theme/theme1.xml", OFF + ".theme+xml"), ("ppt/charts/chart1.xml", OFF + ".drawingml.chart+xml")]
    ct += [(f"ppt/charts/chart{i}.xml", OFF + ".drawingml.chart+xml") for i in range(2, len(charts) + 2)]
    ct += [(f"ppt/slideLayouts/slideLayout{i + 1}.xml", PML + ".slideLayout+xml") for i in range(4)] + [(d(i), PML + ".slide+xml") for i in range(len(slides))]
    n = len(slides)
    z = [("[Content_Types].xml", tipos([("png", "image/png")], ct)), ("_rels/.rels", rels([("rId1", "officeDocument", "ppt/presentation.xml")])),
         ("ppt/presentation.xml", f'{CAB}<p:presentation {NS_P}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdM"/></p:sldMasterIdLst><p:sldIdLst>' + "".join(f'<p:sldId id="{256 + i}" r:id="rIdS{i}"/>' for i in range(n))
          + f'</p:sldIdLst><p:sldSz cx="{int(W * INCH)}" cy="{int(H * INCH)}"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:defaultTextStyle></p:presentation>'),
         ("ppt/_rels/presentation.xml.rels", rels([("rIdM", "slideMaster", "slideMasters/slideMaster1.xml"), ("rIdT", "theme", "theme/theme1.xml")] + [(f"rIdS{i}", "slide", f"slides/slide{i + 1}.xml") for i in range(n)])),
         ("ppt/slideMasters/slideMaster1.xml", master), ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels([(f"rId{i + 1}", "slideLayout", f"../slideLayouts/slideLayout{i + 1}.xml") for i in range(4)] + [("rId9", "theme", "../theme/theme1.xml")])),
         ("ppt/theme/theme1.xml", tema()), ("ppt/media/image1.png", IMAGE),
         ("ppt/charts/chart1.xml", grafico_columnas(["Q1", "Q2", "Q3", "Q4"], [("2025", [410, 520, 610, 760], None), ("2026", [820, 1050, 1240, 1690], None)], titulo="Revenue"))]
    z += [(f"ppt/charts/chart{i}.xml", x) for i, x in enumerate(charts, 2)]
    for i, x in enumerate(layouts):
        z += [(f"ppt/slideLayouts/slideLayout{i + 1}.xml", x), (f"ppt/slideLayouts/_rels/slideLayout{i + 1}.xml.rels", rels([("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]))]
    for i, (x, l, _) in enumerate(slides):
        z += [(d(i), x), (f"ppt/slides/_rels/slide{i + 1}.xml.rels", rels([("rId1", "slideLayout", f"../slideLayouts/slideLayout{l}.xml"), ("rIdP", "image", "../media/image1.png"), ("rIdC", "chart", "../charts/chart1.xml")] + [(f"rIdC{k}", "chart", f"../charts/chart{k}.xml") for k in range(2, len(charts) + 2)]))]
    escribir_zip(path, z)


NUM = '<a:fld id="{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}" type="slidenum"><a:rPr lang="en-US"/><a:t>2</a:t></a:fld>'
FOOT = [holder(20, "dt", para("1 December 2026"), 10), holder(21, "ftr", para("Helios Ltd"), 11), holder(22, "sldNum", para(NUM), 12)]


def talk(path):
    """What most decks are: titles, lists on several levels, two columns, footers."""
    rnd = random.Random(21)
    deep = "".join(para(text(rnd, n), f' lvl="{v}"' if v else "") for n, v in [(7, 0), (9, 1), (6, 1), (8, 2), (5, 3), (6, 4), (10, 0), (4, 1)])
    many = "".join(para(text(rnd, 11)) for _ in range(9))
    bg = '<p:bg><p:bgPr><a:gradFill><a:gsLst><a:gs pos="0"><a:schemeClr val="tx2"/></a:gs><a:gs pos="100000"><a:schemeClr val="accent2"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill><a:effectLst/></p:bgPr></p:bg>'
    white = '<a:solidFill><a:schemeClr val="bg1"/></a:solidFill>'
    pptx(path, [
        slide([holder(2, "ctrTitle", para(run("Results of the year", "", white))), holder(3, "subTitle", para(run("Helios Ltd, December 2026", "", white)), 1)], 1, bg),
        slide([holder(2, "title", para("What we did")), holder(3, None, deep, 1), *FOOT]),
        slide([holder(2, "title", para("Two columns and a title long enough to need a second line in this font size")), holder(3, None, "".join(para(text(rnd, 8)) for _ in range(4)), 1), holder(4, None, "".join(para(text(rnd, 5)) for _ in range(3)), 2), *FOOT], 3),
        slide([holder(2, "title", para("Shrunk to fit")), shape(3, ph=ph(None, 1), content=many, body="", inner='<a:normAutofit fontScale="70000" lnSpcReduction="20000"/>'), *FOOT]),
        slide([holder(2, "title", para("Numbers")), holder(3, None, "".join(para(text(rnd, 6), f' marL="514350" indent="-514350"{v}', f'<a:buFont typeface="+mj-lt"/><a:buAutoNum type="{t}"/>') for t, v in [("arabicPeriod", "")] * 3 + [("alphaLcParenR", ' lvl="1"')] * 2 + [("arabicPeriod", "")]), 1)]),
        slide([holder(2, "title", para("Chart and text")), frame(5, (.92, 2, 6, 4.6), "chart", '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdC"/>'), holder(4, None, "".join(para(text(rnd, 9)) for _ in range(3)), 2)], 3)])


def shapes(path):
    ln = lambda c, w=1.5, dash="", ends="": f'<a:ln w="{int(w * 12700)}">{fill(c)}{f"<a:prstDash val={chr(34)}{dash}{chr(34)}/>" if dash else ""}{ends}</a:ln>'
    kinds = ["rect", "roundRect", "ellipse", "triangle", "rtTriangle", "parallelogram", "trapezoid", "diamond", "pentagon", "hexagon", "octagon", "plus", "star5", "star8", "rightArrow", "leftRightArrow", "upArrow", "bentArrow", "chevron", "homePlate",
             "wedgeRoundRectCallout", "cloud", "heart", "sun", "moon", "lightningBolt", "can", "cube", "donut", "blockArc", "smileyFace", "foldedCorner", "bevel", "frame", "flowChartDecision", "flowChartDocument", "flowChartTerminator", "leftBrace", "rightBracket", "wave"]
    s1 = [shape(10 + i, (.4 + i % 8 * 1.6, .3 + i // 8 * 1.42, 1.35, 1.1), k, f"accent{1 + i % 6}", ln("tx1", 1)) for i, k in enumerate(kinds)]
    grad = '<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FFFFFF"/></a:gs><a:gs pos="50000"><a:schemeClr val="accent2"/></a:gs><a:gs pos="100000"><a:schemeClr val="tx2"/></a:gs></a:gsLst>%s</a:gradFill>'
    white = '<a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill>'
    t = lambda x, a="ctr", z=1600: para(run(x, f' sz="{z}"', white), f' algn="{a}"')
    s2 = [shape(10, (.5, .4, 2.6, 1.4), f=grad % '<a:lin ang="0" scaled="0"/>'), shape(11, (3.4, .4, 2.6, 1.4), f=grad % '<a:lin ang="2700000" scaled="0"/>'), shape(12, (6.3, .4, 2.6, 1.4), "ellipse", grad % '<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>'),
          shape(13, (9.2, .4, 3.6, 1.4), f='<a:solidFill><a:schemeClr val="accent1"><a:lumMod val="40000"/><a:lumOff val="60000"/></a:schemeClr></a:solidFill>', line=ln("accent1", 4.5, "sysDash"), content=para(run("Tinted, dashed", ' sz="1600"'), ' algn="ctr"')),
          shape(14, (.8, 2.3, 2.4, 1), f="accent3", content=t("Turned 30°"), rot=' rot="1800000"'), shape(15, (3.8, 2.3, 2.2, 1.1), "rightArrow", "accent5", content=t("Flipped"), rot=' flipH="1"'), shape(16, (6.4, 2.2, 1, 1.6), f="accent6", content=t("Vertical"), body=' vert="vert270" anchor="ctr"'),
          shape(17, (7.8, 2.2, 2.4, 1.4), f="tx2", content=t("Top left", "l"), body=' anchor="t" lIns="0" tIns="0"'), shape(18, (10.4, 2.2, 2.4, 1.4), f="tx2", content=t("Bottom right", "r"), body=' anchor="b"'),
          shape(19, (.5, 4, 2.6, 1.2), "roundRect", "bg1", ln("tx1", .75), para(run("Shadow", ' sz="1600"'), ' algn="ctr"'), effect='<a:effectLst><a:outerShdw blurRad="50800" dist="76200" dir="2700000" algn="tl"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst>'),
          shape(20, (3.4, 4, 2, 1.2), f='<a:solidFill><a:srgbClr val="FF0000"><a:alpha val="50000"/></a:srgbClr></a:solidFill>'), shape(21, (4.4, 4.5, 2, 1.2), "ellipse", '<a:solidFill><a:srgbClr val="0000FF"><a:alpha val="50000"/></a:srgbClr></a:solidFill>')]
    s2 += [conn(30, (7, 4.2, 2.5, 0), "", ln("tx1", 2, "", '<a:tailEnd type="triangle"/>')), conn(31, (7, 4.6, 2.5, .8), ' flipV="1"', ln("accent1", 3, "dash", '<a:headEnd type="oval"/><a:tailEnd type="stealth" w="lg" len="lg"/>')), conn(32, (10, 4.2, 2.5, 1.2), "", ln("accent2", 2), "bentConnector3")]
    inner = "".join(shape(40 + i, (i * 1, i * .5, 1, .5), f=f"accent{i + 1}", content=t(str(i + 1))) for i in range(3))
    s2.append(f'<p:grpSp><p:nvGrpSpPr><p:cNvPr id="39" name="Group"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm rot="600000"><a:off x="{INCH}" y="{int(5.7 * INCH)}"/><a:ext cx="{int(4.5 * INCH)}" cy="{int(1.5 * INCH)}"/><a:chOff x="0" y="0"/><a:chExt cx="{3 * INCH}" cy="{int(1.5 * INCH)}"/></a:xfrm></p:grpSpPr>{inner}</p:grpSp>')
    s2.append(shape(50, (7, 5.8, 5.5, 1.3), f="lt2", content=para(run("Two columns of text in one box, which go on from the first to the second when the first one is full.", ' sz="1400"')), body=' numCol="2" spcCol="180000" anchor="t"'))
    pptx(path, [slide(s1, 4), slide(s2, 4)])


def content(path):
    rnd = random.Random(23)
    bd = '<a:tcPr anchor="ctr"><a:lnL w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:lnL><a:lnR w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:lnR><a:lnT w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:lnT><a:lnB w="28575"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:lnB><a:solidFill><a:srgbClr val="FFF2CC"/></a:solidFill></a:tcPr>'
    t1 = table(5, (.92, 1.9, 7, 2), [2.2, 1.6, 1.6, 1.6], [["Region", "2025", "2026", "Change"], ["North", "120", "143", "+19 %"], ["South", "95", "101", "+6 %"], [("A longer text that needs two lines", "", ""), "1", "2", ("own", "", bd)]])
    t2 = table(6, (.92, 4.6, 7, 1.6), [1.75] * 4, [[("Merged across", ' gridSpan="2"', ""), ("", ' hMerge="1"', ""), "c", ("Down", ' rowSpan="2"', '<a:tcPr anchor="ctr"/>')], ["a", "b", "c", ("", ' vMerge="1"', "")], ["d", "e", "f", "g"]], "{2D5ABB26-0587-4C30-8999-92F81FD0307C}", "")
    t3 = table(7, (8.4, 1.9, 4, 2), [2, 2], [["None", "x"], ["y", "z"], ["1", "2"]], "{5940675A-B579-460E-94D1-54222C63F5DA}")
    rich = shape(8, (.9, .4, 5.5, 6.4), f=None, body=' wrap="square" anchor="t"', content=para(run("Formats: ", ' sz="2000" b="1"') + run("italic ", ' sz="2000" i="1"') + run("underlined ", ' sz="2000" u="sng"') + run("struck ", ' sz="2000" strike="sngStrike"') + run("H", ' sz="2000"') + run("2", ' sz="2000" baseline="-25000"') + run("O m", ' sz="2000"') + run("2", ' sz="2000" baseline="30000"') + run(" CAPS", ' sz="2000" cap="all"') + run(" spaced", ' sz="2000" spc="300"'))
                 + "".join(para(run(text(rnd, 14), ' sz="1400"'), a, i) for a, i in [(' algn="l"', ""), (' algn="ctr"', ""), (' algn="r"', ""), (' algn="just"', ""), ("", '<a:lnSpc><a:spcPct val="150000"/></a:lnSpc>'), ("", '<a:lnSpc><a:spcPts val="1400"/></a:lnSpc>'), ("", '<a:spcBef><a:spcPts val="1800"/></a:spcBef><a:spcAft><a:spcPts val="1800"/></a:spcAft>'), (' marL="400000" indent="-400000"', '<a:buFont typeface="Wingdings"/><a:buChar char="&#252;"/>'), (' marL="400000" indent="-400000"', '<a:buClr><a:srgbClr val="FF0000"/></a:buClr><a:buSzPct val="150000"/><a:buChar char="–"/>')])
                 + para(run("a", ' sz="1400"') + run("\tb\tc", ' sz="1400"'), "", '<a:tabLst><a:tab pos="1800000" algn="l"/><a:tab pos="4500000" algn="r"/></a:tabLst>') + para(run("Font of its own", ' sz="1800"', '<a:latin typeface="Times New Roman"/>') + "<a:br/>" + run("after a break", ' sz="1800"')))
    grow = shape(9, (7, .5, 5, .8), f="lt2", line='<a:ln w="9525"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln>', body=' wrap="square" anchor="t"', inner="<a:spAutoFit/>", content=para(text(rnd, 12)))
    nowrap = shape(10, (7, 3, 1.5, .5), f="accent4", body=' wrap="none" anchor="t"', inner="<a:spAutoFit/>", content=para("No wrap, wider than its box"))
    pptx(path, [
        slide([holder(2, "title", para("Tables")), t1, t2, t3], 2),
        slide([rich, grow, nowrap], 4),
        slide([picture(5, "rIdP", (.5, .5, 4, 2.5)), picture(6, "rIdP", (5, .5, 3, 3), '<a:srcRect l="20000" r="17500"/>', "ellipse"), picture(7, "rIdP", (8.6, .8, 4, 2.5), "", "roundRect", ' rot="900000"'), picture(8, "rIdP", (.5, 3.6, 4, 2.5), "", "rect", ' flipH="1"'),
               shape(9, (5, 4, 7.5, 3), f='<a:blipFill><a:blip r:embed="rIdP"/><a:tile tx="0" ty="0" sx="50000" sy="50000" flip="none" algn="tl"/></a:blipFill>')], 4)])


def classic(path):
    """4:3, with a decorated master and a dark background."""
    rnd = random.Random(24)
    deco = shape(30, (0, 0, 10, .3), f="accent1") + shape(31, (0, 7.2, 10, .3), f="accent4")
    pptx(path, [slide([holder(2, "ctrTitle", para("Classic deck")), holder(3, "subTitle", para(text(rnd, 8)), 1)], 1),
                slide([holder(2, "title", para(text(rnd, 5))), holder(3, None, "".join(para(text(rnd, 12)) for _ in range(5)), 1), *FOOT]),
                slide([holder(2, "title", para(text(rnd, 4))), picture(5, "rIdP", (1, 2, 8, 5))])], (10, 7.5), '<p:bg><p:bgPr><a:solidFill><a:srgbClr val="EAF1F8"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>', deco)


def write(d):
    for f in (talk, shapes, content, classic):
        f(os.path.join(d, f"i-{f.__name__}.pptx"))
