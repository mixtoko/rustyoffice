"""One presentation with a slide for each thing that may not survive another format (tools/round_trip.py)."""
import io
import os
import zipfile

from impress import (FOOT, INCH, conn, frame, holder, para, picture, pptx, run, shape, slide, table)
from samples import CAB, NS_P, escribir_zip, grafico_columnas, rels
from writer import IMAGE

RED, BLUE = '<a:solidFill><a:srgbClr val="C00000"/></a:solidFill>', '<a:solidFill><a:srgbClr val="0070C0"/></a:solidFill>'
MC = 'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"'


def title(t):
    return shape(2, (.5, .1, 12, .6), f=None, content=para(run(t, ' sz="1800" b="1"')), body=' wrap="square"').replace('name="Shape 2"', 'name="Caption"')


def grad(stops, way='<a:lin ang="5400000" scaled="0"/>'):
    g = "".join(f'<a:gs pos="{p}"><a:srgbClr val="{c}">{f"<a:alpha val={chr(34)}{a}{chr(34)}/>" if a < 100000 else ""}</a:srgbClr></a:gs>' for p, c, a in stops)
    return f"<a:gradFill><a:gsLst>{g}</a:gsLst>{way}</a:gradFill>"


def group(n, box, inner, child=None, extra="", f=""):
    x, y, w, h = [int(v * INCH) for v in box]
    cx, cy, cw, ch = [int(v * INCH) for v in child or box]
    return (f'<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{n}" name="Group {n}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm{extra}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/>'
            f'<a:chOff x="{cx}" y="{cy}"/><a:chExt cx="{cw}" cy="{ch}"/></a:xfrm>{f}</p:grpSpPr>{"".join(inner)}</p:grpSp>')


def line(c, w=2, dash="", ends="", extra=""):
    return f'<a:ln w="{int(w * 12700)}"{extra}><a:solidFill><a:srgbClr val="{c}"/></a:solidFill>{f"<a:prstDash val={chr(34)}{dash}{chr(34)}/>" if dash else ""}{ends}</a:ln>'


def slides():
    """Pairs of a name and what the slide has: shapes, layout, background, what follows cSld, notes."""
    v = []
    add = lambda name, shapes, layout=4, bg="", after="", notes=None, attrs="": v.append((name, [title(name)] + shapes, layout, bg, after, notes, attrs))
    big = lambda t, pr="", inner="": run(t, f' sz="2000"{pr}', inner)
    add("Fills with transparency", [
        shape(10, (.5, 1, 12, 5), f="accent3"),
        shape(11, (1, 1.5, 3, 3), f=grad([(0, "C00000", 100000), (100000, "C00000", 0)])),
        shape(12, (4.5, 1.5, 3, 3), f=grad([(0, "FFFFFF", 80000), (50000, "0070C0", 40000), (100000, "000000", 100000)], '<a:lin ang="0" scaled="0"/>')),
        shape(13, (8, 1.5, 3, 3), "ellipse", grad([(0, "FFFF00", 100000), (100000, "FF0000", 20000)], '<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>')),
        shape(14, (1, 5, 3, .8), f='<a:blipFill><a:blip r:embed="rIdP"><a:alphaModFix amt="40000"/></a:blip><a:stretch><a:fillRect/></a:stretch></a:blipFill>'),
        picture(15, "rIdP", (5, 4.8, 2, 1)).replace('<a:blip r:embed="rIdP"/>', '<a:blip r:embed="rIdP"><a:alphaModFix amt="40000"/></a:blip>')])
    add("Patterns", [shape(10 + i, (.5 + i % 6 * 2.1, 1 + i // 6 * 1.5, 1.9, 1.3), f=f'<a:pattFill prst="{p}"><a:fgClr><a:srgbClr val="C00000"/></a:fgClr><a:bgClr><a:srgbClr val="FFF2CC"/></a:bgClr></a:pattFill>', line=line("000000", 1))
                     for i, p in enumerate("pct5 pct50 ltHorz dkVert ltUpDiag wdDnDiag cross diagCross smGrid lgCheck horzBrick trellis zigZag wave sphere dotGrid plaid shingle".split())])
    add("Group with one fill", [group(10, (1, 1, 6, 3), [shape(11, (1, 1, 3, 3), f="<a:grpFill/>"), shape(12, (4, 1.5, 3, 2), "ellipse", "<a:grpFill/>")], f=BLUE),
                                group(13, (8, 1, 4, 3), [shape(14, (8, 1, 2, 3), f="<a:grpFill/>"), shape(15, (10, 1, 2, 3), f="<a:grpFill/>")], f=grad([(0, "FF0000", 100000), (100000, "0000FF", 100000)], '<a:lin ang="0" scaled="0"/>'))])
    inner = [shape(21, (2, 2, 2, 1), "rightArrow", "accent1", content=para(big("Inner"))), shape(22, (4, 3, 1, 1), "triangle", "accent2", rot=' rot="1800000"')]
    add("Turned groups inside groups", [group(20, (2, 2, 3, 2), inner, extra=' rot="1800000"'),
                                        group(30, (7, 2, 5, 3), [group(31, (7, 2, 2, 2), [s.replace('id="2', 'id="3') for s in inner], (2, 2, 3, 2), ' flipH="1"'), shape(35, (10, 3, 2, 1), f="accent4")], extra=' rot="900000"'),
                                        group(40, (1, 5, 3, 1.5), [s.replace('id="2', 'id="4') for s in inner], (2, 2, 3, 2), ' flipV="1"')])
    add("Lines", [conn(10 + i, (.7, 1 + i * .5, 5, 0), "", line("0070C0", 3, d)) for i, d in enumerate("solid sysDot sysDash dash dashDot lgDash lgDashDot lgDashDotDot".split())]
        + [conn(30 + i, (7, 1 + i * .5, 5, 0), "", line("C00000", 3, "", f'<a:headEnd type="{t}"/><a:tailEnd type="{t}" w="lg" len="lg"/>')) for i, t in enumerate("triangle arrow stealth oval diamond".split())]
        + [conn(40, (7, 4, 5, 0), "", '<a:ln w="38100"><a:solidFill><a:srgbClr val="C00000"><a:alpha val="40000"/></a:srgbClr></a:solidFill></a:ln>'),
           conn(41, (7, 4.5, 5, 0), "", line("00B050", 9, "", "", ' cmpd="dbl"')), shape(42, (7, 5, 2, 1), f=None, line=line("7030A0", 9, "", "<a:round/>")), shape(43, (10, 5, 2, 1), f=None, line=line("7030A0", 9, "", '<a:miter lim="800000"/>')),
           conn(44, (.7, 5.2, 5, 0), "", line("0070C0", 6, "", "", ' cap="rnd"')), conn(45, (.7, 5.7, 5, 0), "", '<a:ln w="38100"><a:solidFill><a:srgbClr val="0070C0"/></a:solidFill><a:custDash><a:ds d="600000" sp="200000"/><a:ds d="100000" sp="200000"/></a:custDash></a:ln>')])
    add("Letters", [shape(10, (.5, 1, 12, 5.5), f=None, body=' wrap="square"', content="".join(para(x) for x in [
        big("Half seen ", "", '<a:solidFill><a:srgbClr val="C00000"><a:alpha val="40000"/></a:srgbClr></a:solidFill>') + big("gradient letters ", ' b="1"', grad([(0, "FF0000", 100000), (100000, "0000FF", 100000)], '<a:lin ang="0" scaled="0"/>')) + big("outlined ", ' b="1"', f'{line("000000", 1)}<a:noFill/>') + big("shadow", "", '<a:solidFill><a:srgbClr val="0070C0"/></a:solidFill><a:effectLst><a:outerShdw blurRad="38100" dist="38100" dir="2700000"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst>'),
        "".join(big(u + " ", f' u="{u}"') for u in "sng dbl heavy dotted dottedHeavy dash dashHeavy dashLong dotDash wavy wavyDbl words".split()),
        big("highlight ", "", '<a:highlight><a:srgbClr val="FFFF00"/></a:highlight>') + big("small caps ", ' cap="small"') + big("double strike ", ' strike="dblStrike"') + big("super", ' baseline="30000"') + big("sub", ' baseline="-25000"') + big(" kerned", ' kern="1200" spc="-150"'),
        big("日本語 ", "", '<a:latin typeface="Arial"/><a:ea typeface="Noto Sans CJK JP"/>') + big("عربي ", ' lang="ar-SA"').replace('lang="en-US" ', "", 1) + big("Symbol &#61656;", "", '<a:sym typeface="Wingdings"/>'),
        big("link", "", '<a:hlinkClick r:id="rIdL"/>') + big(" to slide", "", '<a:hlinkClick r:id="rIdN" action="ppaction://hlinksldjump"/>') + big(" next", "", '<a:hlinkClick r:id="" action="ppaction://hlinkshowjump?jump=nextslide"/>') + big(" tip", "", '<a:hlinkClick r:id="rIdL" tooltip="A tip"/>')]))])
    levels = [('<a:buFont typeface="Wingdings"/><a:buChar char="&#167;"/>', 0), ('<a:buClr><a:srgbClr val="C00000"/></a:buClr><a:buSzPct val="150000"/><a:buChar char="–"/>', 1), ('<a:buSzPts val="1000"/><a:buChar char="»"/>', 2), ('<a:buAutoNum type="romanUcPeriod"/>', 0), ('<a:buAutoNum type="alphaLcParenBoth"/>', 1),
              ('<a:buAutoNum type="alphaLcParenBoth"/>', 1), ('<a:buAutoNum type="romanUcPeriod"/>', 0), ('<a:buAutoNum type="arabicParenR" startAt="5"/>', 0), ('<a:buAutoNum type="circleNumDbPlain"/>', 0), ('<a:buBlip><a:blip r:embed="rIdP"/></a:buBlip>', 0), ("<a:buNone/>", 0)]
    add("Bullets", [shape(10, (.5, 1, 12, 5.8), f=None, body=' wrap="square"', content="".join(para(big(f"Item {i}"), f' lvl="{l}" marL="{342900 + 457200 * l}" indent="-342900"', b) for i, (b, l) in enumerate(levels)))])
    add("Paragraphs", [shape(10, (.5, 1, 6, 5.8), f=None, line=line("808080", 1), body=' wrap="square" anchor="t"', content=
        para(big("Two centimetres in and a hanging line that needs to wrap around"), ' marL="720000" indent="-360000"') + para(big("Right margin of its own, which wraps before the edge of the box"), ' marR="1440000"') + para(big("Half a line before in percent"), "", '<a:spcBef><a:spcPct val="50000"/></a:spcBef><a:spcAft><a:spcPct val="100000"/></a:spcAft>')
        + para(big("Exact lines of 30 points in a paragraph of two lines or more"), "", '<a:lnSpc><a:spcPts val="3000"/></a:lnSpc>') + para(big("شكرا"), ' algn="r" rtl="1"') + para(big("tab") + big("\tleft\t9,5"), "", '<a:tabLst><a:tab pos="1800000" algn="ctr"/><a:tab pos="3600000" algn="dec"/></a:tabLst>') + para("") + para(big("after an empty one"))),
        shape(11, (7, 1, 2.5, 2), f="accent1", body=' wrap="square" anchor="ctr" anchorCtr="1"', content=para(big("Centred box"))), shape(12, (10, 1, 2.5, 2), f="accent1", body=' wrap="square" rot="2700000" anchor="ctr"', content=para(big("Turned text"))),
        shape(13, (7, 3.5, 2.5, 2), f="accent1", body=' wrap="square" vert="wordArtVert"', content=para(big("Stacked"))), shape(14, (10, 3.5, 2.5, 2), f="accent1", rot=' rot="5400000"', body=' wrap="square" upright="1" anchor="ctr"', content=para(big("Upright"))),
        shape(15, (7, 5.8, 5.5, 1.2), f="accent4", body=' wrap="square" numCol="3" spcCol="360000" anchor="t"', content=para(big("Three columns of text in this box, which go on from one to the next when it is full of words.", ' i="1"')))])
    b = lambda c, w=1.5, d="": "".join(f'<a:ln{s} w="{int(w * 12700)}"><a:solidFill><a:srgbClr val="{c}"/></a:solidFill>{f"<a:prstDash val={chr(34)}{d}{chr(34)}/>" if d else ""}</a:ln{s}>' for s in "LRTB")
    fl = lambda x: f"<a:tcPr>{x}</a:tcPr>"
    add("Table cells", [table(10, (.7, 1, 11, 4), [2.2] * 5, [
        [("Dashed", "", fl(b("C00000", 3, "dash"))), ("Dotted", "", fl(b("0070C0", 3, "sysDot"))), ("Turned", "", '<a:tcPr vert="vert270"/>'), ("Down", "", '<a:tcPr vert="vert" anchor="ctr"/>'), ("No line", "", fl("".join(f"<a:ln{s}><a:noFill/></a:ln{s}>" for s in "LRTB")))],
        [("Gradient", "", fl(grad([(0, "FF0000", 100000), (100000, "FFFF00", 100000)]))), ("Picture", "", fl('<a:blipFill><a:blip r:embed="rIdP"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>')), ("Pattern", "", fl('<a:pattFill prst="pct50"><a:fgClr><a:srgbClr val="C00000"/></a:fgClr><a:bgClr><a:srgbClr val="FFFFFF"/></a:bgClr></a:pattFill>')),
         ("Half seen", "", fl('<a:solidFill><a:srgbClr val="C00000"><a:alpha val="30000"/></a:srgbClr></a:solidFill>')), ("Diagonal", "", fl('<a:lnTlToBr w="19050"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:lnTlToBr><a:lnBlToTr w="19050"><a:solidFill><a:srgbClr val="0070C0"/></a:solidFill></a:lnBlToTr>'))],
        [("Two by two", ' gridSpan="2" rowSpan="2"', '<a:tcPr anchor="b" marL="360000"/>'), ("", ' hMerge="1" rowSpan="2"', ""), "c", "d", "e"], [("", ' gridSpan="2" vMerge="1"', ""), ("", ' hMerge="1" vMerge="1"', ""), "h", "i", "j"]], "", "", .9)])
    add("Pictures", [picture(10, "rIdP", (.5, 1, 3, 2), "", "rect", ' flipV="1"'), picture(11, "rIdP", (4, 1, 3, 2), "", "rect", ' rot="1800000" flipH="1"'), picture(12, "rIdP", (7.5, 1, 3, 2), '<a:srcRect l="-10000" t="20000" r="-10000" b="10000"/>'),
                     picture(13, "rIdP", (.5, 4, 3, 2)).replace("</p:spPr>", line("C00000", 6) + "</p:spPr>"), picture(14, "rIdP", (4, 4, 3, 2)).replace('<a:blip r:embed="rIdP"/>', '<a:blip r:embed="rIdP"><a:grayscl/></a:blip>'), picture(15, "rIdP", (7.5, 4, 3, 2)).replace('<a:blip r:embed="rIdP"/>', '<a:blip r:embed="rIdP"><a:lum bright="30000" contrast="-20000"/></a:blip>'),
                     picture(16, "rIdP", (11, 1, 2, 2)).replace("</p:spPr>", '<a:effectLst><a:softEdge rad="127000"/></a:effectLst></p:spPr>'), picture(17, "rIdP", (11, 4, 2, 2)).replace('<a:blip r:embed="rIdP"/>', '<a:blip r:embed="rIdP"><a:duotone><a:srgbClr val="000000"/><a:srgbClr val="00B0F0"/></a:duotone></a:blip>')])
    eff = lambda x: f"<a:effectLst>{x}</a:effectLst>"
    c = '<a:srgbClr val="C00000"><a:alpha val="60000"/></a:srgbClr>'
    add("Effects", [shape(10 + i, (.7 + i % 4 * 3.1, 1.2 + i // 4 * 2.6, 2.5, 1.7), "roundRect", "accent1", content=para(big(n)), effect=x) for i, (n, x) in enumerate([
        ("glow", eff(f'<a:glow rad="139700">{c}</a:glow>')), ("inner", eff(f'<a:innerShdw blurRad="63500" dist="50800" dir="13500000">{c}</a:innerShdw>')), ("outer", eff(f'<a:outerShdw blurRad="50800" dist="101600" dir="2700000" algn="tl">{c}</a:outerShdw>')), ("soft", eff('<a:softEdge rad="112500"/>')),
        ("reflection", eff('<a:reflection blurRad="6350" stA="50000" endA="300" endPos="55000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/>')), ("bevel", '<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d><a:bevelT w="152400" h="101600"/></a:sp3d>'),
        ("scaled", eff(f'<a:outerShdw blurRad="0" dist="0" dir="0" sx="110000" sy="110000" algn="ctr">{c}</a:outerShdw>'))])])
    add("Adjusted shapes", [shape(10 + i, (.5 + i % 6 * 2.1, 1 + i // 6 * 2, 1.8, 1.6), p, "accent2", line("000000", 1), adj="".join(f'<a:gd name="{k}" fmla="val {n}"/>' for k, n in a), rot=r) for i, (p, a, r) in enumerate([
        ("roundRect", [("adj", 40000)], ""), ("rightArrow", [("adj1", 30000), ("adj2", 80000)], ""), ("star5", [("adj", 40000)], ' rot="600000"'), ("pie", [("adj1", 0), ("adj2", 10800000)], ""), ("arc", [("adj1", 10800000), ("adj2", 0)], ""), ("wedgeRectCallout", [("adj1", -80000), ("adj2", 90000)], ""),
        ("blockArc", [("adj1", 10800000), ("adj2", 0), ("adj3", 10000)], ' flipV="1"'), ("round2SameRect", [("adj1", 50000), ("adj2", 0)], ""), ("borderCallout1", [], ""), ("actionButtonHome", [], ""), ("mathPlus", [("adj1", 10000)], ""), ("chartPlus", [], ""),
        ("snip2DiagRect", [("adj1", 0), ("adj2", 40000)], ' flipH="1"'), ("curvedRightArrow", [], ""), ("gear6", [], ""), ("cloudCallout", [("adj1", 60000), ("adj2", 60000)], ""), ("ribbon2", [], ""), ("trapezoid", [("adj", 40000)], ' flipV="1"')])])
    cust = ('<a:custGeom><a:avLst/><a:gdLst><a:gd name="mid" fmla="*/ w 1 2"/><a:gd name="q" fmla="*/ h 3 4"/></a:gdLst><a:ahLst/><a:cxnLst><a:cxn ang="0"><a:pos x="mid" y="t"/></a:cxn></a:cxnLst><a:rect l="l" t="q" r="r" b="b"/><a:pathLst>%s</a:pathLst></a:custGeom>')
    fig = lambda n, box, paths, f="accent5", content="": shape(n, box, f=f, line=line("000000", 1), content=content).replace('<a:prstGeom prst="rect"><a:avLst></a:avLst></a:prstGeom>', cust % paths)
    add("Own outlines", [fig(10, (.7, 1.2, 3, 3), '<a:path><a:moveTo><a:pt x="l" y="b"/></a:moveTo><a:lnTo><a:pt x="mid" y="t"/></a:lnTo><a:lnTo><a:pt x="r" y="b"/></a:lnTo><a:close/></a:path>', content=para(big("Guides"))),
                         fig(11, (5, 1.2, 3, 3), '<a:path w="100" h="100"><a:moveTo><a:pt x="0" y="50"/></a:moveTo><a:arcTo wR="50" hR="50" stAng="10800000" swAng="10800000"/><a:lnTo><a:pt x="50" y="100"/></a:lnTo><a:close/></a:path>'),
                         fig(12, (9, 1.2, 3, 3), '<a:path w="10" h="10" stroke="0"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="10" y="0"/></a:lnTo><a:lnTo><a:pt x="10" y="10"/></a:lnTo><a:close/></a:path><a:path w="10" h="10" fill="none"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="10" y="10"/></a:lnTo></a:path>')])
    hide = lambda s: s.replace('<p:cNvPr id="', '<p:cNvPr hidden="1" id="', 1)
    add("Hidden and named", [shape(10, (1, 1, 3, 2), f="accent1", content=para(big("Seen"))), hide(shape(11, (5, 1, 3, 2), f="accent2", content=para(big("Hidden shape")))), hide(picture(12, "rIdP", (9, 1, 3, 2))), hide(group(13, (1, 4, 4, 2), [shape(14, (1, 4, 4, 2), f="accent4", content=para(big("In a hidden group")))])),
                             shape(15, (6, 4, 3, 2), f="accent5", content=para(big("Described"))).replace('name="Shape 15"', 'name="Logo" descr="What it is" title="A title"')])
    add("Connectors", [shape(10, (1, 1, 2, 1), f="accent1"), shape(11, (6, 4, 2, 1), "ellipse", "accent2"), shape(12, (10, 1, 2, 1), f="accent3"),
                       conn(20, (3, 1.5, 3, 3), "", line("000000"), "bentConnector3").replace("<p:cNvCxnSpPr/>", '<p:cNvCxnSpPr><a:stCxn id="10" idx="3"/><a:endCxn id="11" idx="2"/></p:cNvCxnSpPr>'),
                       conn(21, (8, 1.5, 2, 3), ' flipV="1"', line("000000", 2, "", '<a:tailEnd type="triangle"/>'), "curvedConnector3").replace("<p:cNvCxnSpPr/>", '<p:cNvCxnSpPr><a:stCxn id="11" idx="6"/><a:endCxn id="12" idx="1"/></p:cNvCxnSpPr>'),
                       conn(22, (3, 1.2, 7, 0), "", line("C00000"), "straightConnector1"), conn(23, (1, 5, 3, 1), "", line("0070C0"), "bentConnector2"), conn(24, (1, 6, 3, 1), "", line("0070C0"), "bentConnector4"), conn(25, (9, 5.5, 3, 1), "", line("0070C0"), "curvedConnector5")])
    add("Actions", [shape(10, (1, 1, 3, 1), f="accent1", content=para(big("Web"))).replace('name="Shape 10"/>', 'name="Web"><a:hlinkClick r:id="rIdL" tooltip="Open"/></p:cNvPr>'), shape(11, (5, 1, 3, 1), f="accent1", content=para(big("Last"))).replace('name="Shape 11"/>', 'name="Last"><a:hlinkClick r:id="" action="ppaction://hlinkshowjump?jump=lastslide"/></p:cNvPr>'),
                    shape(12, (9, 1, 3, 1), f="accent1", content=para(big("Hover"))).replace('name="Shape 12"/>', 'name="Hover"><a:hlinkHover r:id="rIdL"/></p:cNvPr>'),
                    frame(13, (1, 3, 6, 3.5), "chart", '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdC"/>').replace('name="Frame 13"/>', 'name="Chart"><a:hlinkClick r:id="rIdL"/></p:cNvPr>'),
                    picture(14, "rIdP", (8, 3, 3, 2)).replace('name="Picture"/>', 'name="Picture"><a:hlinkClick r:id="rIdN" action="ppaction://hlinksldjump"/></p:cNvPr>')])
    dates = [f"datetime{i}" for i in (1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13)] + ["datetimeFigureOut"]
    add("Fields", [shape(10, (.7, 1, 6, 5.8), f=None, body=' wrap="square"', content="".join(para(f'<a:fld id="{{1D8BD707-D9CF-40AE-B4C6-C98DA3205C{i:02}}}" type="{t}"><a:rPr lang="en-US" sz="1600"/><a:t>12/1/2026</a:t></a:fld>') for i, t in enumerate(dates))),
                   shape(11, (7, 1, 5, 2), f=None, body=' wrap="square"', content=para(big("Slide ") + '<a:fld id="{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}" type="slidenum"><a:rPr lang="en-US" sz="2000" b="1"/><a:t>5</a:t></a:fld>'))] + FOOT, 2)
    tr = lambda x, extra="": f'<p:transition{extra}>{x}</p:transition>'
    alt = lambda x, back="<p:fade/>": f'<mc:AlternateContent {MC}><mc:Choice Requires="p14"><p:transition spd="slow" p14:dur="1500">{x}</p:transition></mc:Choice><mc:Fallback><p:transition spd="slow">{back}</p:transition></mc:Fallback></mc:AlternateContent>'
    for name, x in [("Transition by itself", tr('<p:push dir="u"/>', ' spd="slow" advClick="0" advTm="4000"')), ("Transition of 2010", alt('<p14:vortex dir="r"/>')), ("Reveal", alt('<p14:reveal/>')), ("Corners", tr('<p:strips dir="ld"/>')), ("Clock", tr('<p:wheel spokes="3"/>')), ("Split", tr('<p:split orient="vert" dir="in"/>')), ("No click", tr("", ' advClick="0" advTm="2000"'))]:
        add(name, [shape(10, (1, 1, 5, 3), f="accent2")], after=x)
    add("Notes with format", [shape(10, (1, 1, 5, 3), f="accent2")], notes=para(big("Bold", ' b="1"') + big(" red", "", RED) + big(" link", "", '<a:hlinkClick r:id="rIdL"/>')) + para(big("Listed"), ' marL="342900" indent="-342900"', '<a:buChar char="•"/>') + para(big("Second paragraph")))
    add("Hidden slide", [shape(10, (1, 1, 5, 3), f="accent2")], attrs=' show="0" showMasterSp="0"')
    add("Picture behind", [shape(10, (1, 1, 5, 3), f="accent2")], bg='<p:bg><p:bgPr><a:blipFill><a:blip r:embed="rIdP"><a:alphaModFix amt="50000"/></a:blip><a:tile sx="50000" sy="50000" flip="xy" algn="ctr"/></a:blipFill><a:effectLst/></p:bgPr></p:bg>')
    body = lambda x, inner, content: f'<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:spPr>{x}</p:spPr><p:txBody><a:bodyPr{inner}</a:bodyPr><a:lstStyle/>{content}</p:txBody></p:sp>'
    add("Placeholders with looks", [holder(4, "title", para("Own colour behind the title")).replace("<p:spPr></p:spPr>", f"<p:spPr>{BLUE}{line('C00000', 3)}</p:spPr>"),
                                    body("", ' vert="vert" lIns="720000" anchor="b">', para("First") + para("Second", ' lvl="1"'))], 2)
    return v


def write_deck(path):
    v = slides()
    n = len(v)
    pptx(path, [slide(s, l, bg) for _, s, l, bg, *_ in v])
    with zipfile.ZipFile(path) as z:
        parts = {i: z.read(i) for i in z.namelist()}
    types = parts["[Content_Types].xml"].decode()
    more = []
    for i, (_, _, _, _, after, notes, attrs) in enumerate(v, 1):
        k, r = f"ppt/slides/slide{i}.xml", f"ppt/slides/_rels/slide{i}.xml.rels"
        x = parts[k].decode()
        x = x.replace("</p:clrMapOvr></p:sld>", "</p:clrMapOvr>" + after + "</p:sld>").replace("<p:cSld>", f'<p:cSld name="{v[i - 1][0]}">', 1)
        parts[k] = x.replace(f"<p:sld {NS_P}", f"<p:sld {NS_P}{attrs}", 1).encode()
        links = '<Relationship Id="rIdL" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/a?b=1&amp;c=2" TargetMode="External"/>'
        links += f'<Relationship Id="rIdN" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slide{n}.xml"/>'
        if notes:
            links += f'<Relationship Id="rIdNo" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{i}.xml"/>'
            nx = f'{CAB}<p:notes {NS_P}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>' + holder(3, "body", notes, 1) + "</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
            parts[f"ppt/notesSlides/notesSlide{i}.xml"] = nx.encode()
            parts[f"ppt/notesSlides/_rels/notesSlide{i}.xml.rels"] = rels([("rId1", "slide", f"../slides/slide{i}.xml")]).replace("</Relationships>", links.split("/>")[0] + "/></Relationships>").encode()
            more.append(f"/ppt/notesSlides/notesSlide{i}.xml")
        parts[r] = parts[r].decode().replace("</Relationships>", links + "</Relationships>").encode()
    parts["[Content_Types].xml"] = types.replace("</Types>", "".join(f'<Override PartName="{m}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>' for m in more) + "</Types>").encode()
    pres = parts["ppt/presentation.xml"].decode()
    half = n // 2
    sec = "".join(f'<p14:section name="{name}" id="{{0000000{k}-0000-4000-8000-000000000000}}"><p14:sldIdLst>' + "".join(f'<p14:sldId id="{256 + i}"/>' for i in part) + "</p14:sldIdLst></p14:section>" for k, (name, part) in enumerate([("Opening", range(half)), ("Second part", range(half, n))]))
    parts["ppt/presentation.xml"] = pres.replace("</p:presentation>", f'<p:extLst><p:ext uri="{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}"><p14:sectionLst xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main">{sec}</p14:sectionLst></p:ext></p:extLst></p:presentation>').encode()
    escribir_zip(path, list(parts.items()))


def write(d):
    write_deck(os.path.join(d, "i-features.pptx"))
