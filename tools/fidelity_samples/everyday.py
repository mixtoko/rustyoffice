"""Longer everyday documents in OOXML: contract, invoice, minutes, thesis, brochure, CV, report with
charts, budget, timesheet and a pitch with patterns. All of it is made up."""
import os
import random

import calc
import impress
from impress import holder, para, run, shape, slide
from large_samples import WORDS
from samples import CAB, NS_W, OFF, RT, columna, escape, imagen_en_linea
from writer import B, CM, I, TAB, anchored, borders, docx, field, jc, li, p, r, ref, s, sect, shade, styles, tbl, tc, text, tr

PALETTE = ["1A6FD4", "1F9D63", "E8590C", "F2B705", "7B4FD6", "0FA3B1"]
NO_BORDERS = "<w:tblBorders>" + "".join(f'<w:{x} w:val="nil"/>' for x in ("top", "left", "bottom", "right", "insideH", "insideV")) + "</w:tblBorders>"


def chart(kind, cats, series, title="", legend="b", labels=False, stacked="", sheet=""):
    """A chart part: bar, col, line, area, pie, doughnut or scatter; sheet: where the data is (from A1)."""
    def source(tag, sort, a, values):
        pt = "".join(f'<c:pt idx="{i}"><c:v>{escape(str(v))}</c:v></c:pt>' for i, v in enumerate(values))
        form = "<c:formatCode>General</c:formatCode>" if sort == "num" else ""
        inner = f'{form}<c:ptCount val="{len(values)}"/>{pt}'
        x = f"<c:{sort}Ref><c:f>{a}</c:f><c:{sort}Cache>{inner}</c:{sort}Cache></c:{sort}Ref>" if a else f"<c:{sort}Lit>{inner}</c:{sort}Lit>"
        return f"<c:{tag}>{x}</c:{tag}>"
    round_ = kind in ("pie", "doughnut")
    n = len(cats) + 1
    ser = ""
    for k, (name, values) in enumerate(series):
        c = columna(k + 1)
        at = (lambda x: f"{sheet}!{x}") if sheet else (lambda x: "")
        solid = lambda j: f'<a:solidFill><a:srgbClr val="{PALETTE[j % 6]}"/></a:solidFill>'
        look = f'<c:spPr><a:ln w="28575">{solid(k)}</a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="6"/><c:spPr>{solid(k)}</c:spPr></c:marker>' if kind in ("line", "scatter") else "" if round_ else f"<c:spPr>{solid(k)}</c:spPr>"
        if round_:
            look = "".join(f'<c:dPt><c:idx val="{j}"/><c:bubble3D val="0"/><c:spPr>{solid(j)}<a:ln w="19050"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln></c:spPr></c:dPt>' for j in range(len(cats)))
        lab = (f'<c:dLbls><c:showLegendKey val="0"/><c:showVal val="{int(not round_)}"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="{int(round_)}"/><c:showBubbleSize val="0"/></c:dLbls>' if labels else "")
        tx = f'<c:tx><c:strRef><c:f>{at(f"${c}$1")}</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>' if sheet else f"<c:tx><c:v>{name}</c:v></c:tx>"
        x = source("xVal" if kind == "scatter" else "cat", "num" if kind == "scatter" else "str", at(f"$A$2:$A${n}"), cats)
        y = source("yVal" if kind == "scatter" else "val", "num", at(f"${c}$2:${c}${n}"), values)
        ser += f'<c:ser><c:idx val="{k}"/><c:order val="{k}"/>{tx}{look}{lab}{x}{y}</c:ser>'
    group = f'<c:grouping val="{stacked or ("clustered" if kind in ("bar", "col") else "standard")}"/>'
    axes = '<c:axId val="1"/><c:axId val="2"/>'
    plot = {
        "pie": f'<c:pieChart><c:varyColors val="1"/>{ser}<c:firstSliceAng val="0"/></c:pieChart>', "doughnut": f'<c:doughnutChart><c:varyColors val="1"/>{ser}<c:firstSliceAng val="0"/><c:holeSize val="60"/></c:doughnutChart>',
        "line": f'<c:lineChart>{group}<c:varyColors val="0"/>{ser}<c:marker val="1"/>{axes}</c:lineChart>', "area": f'<c:areaChart>{group}<c:varyColors val="0"/>{ser}{axes}</c:areaChart>',
        "scatter": f'<c:scatterChart><c:scatterStyle val="lineMarker"/><c:varyColors val="0"/>{ser}{axes}</c:scatterChart>',
    }.get(kind) or f'<c:barChart><c:barDir val="{kind}"/>{group}<c:varyColors val="0"/>{ser}<c:gapWidth val="60"/>{"<c:overlap val=" + chr(34) + "100" + chr(34) + "/>" if stacked else ""}{axes}</c:barChart>'
    if not round_:
        grid = '<c:majorGridlines><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="D9D9D9"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>'
        tail = '<c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/>'
        first = "valAx" if kind == "scatter" else "catAx"
        plot += (f'<c:{first}><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{"l" if kind == "bar" else "b"}"/>{tail}<c:crossAx val="2"/><c:crosses val="autoZero"/></c:{first}>'
                 f'<c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{"b" if kind == "bar" else "l"}"/>{grid}{tail}<c:crossAx val="1"/><c:crosses val="autoZero"/></c:valAx>')
    head = (f'<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1400" b="0"/></a:pPr><a:r><a:rPr lang="en-US" sz="1400" b="0"/><a:t>{title}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title>' if title else "")
    return (f'{CAB}<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{RT}"><c:roundedCorners val="0"/><c:chart>{head}'
            f'<c:autoTitleDeleted val="{int(not title)}"/><c:plotArea><c:layout/>{plot}</c:plotArea>' + (f'<c:legend><c:legendPos val="{legend}"/><c:overlay val="0"/></c:legend>' if legend else "") + '<c:plotVisOnly val="1"/></c:chart></c:chartSpace>')


def inline_chart(n, w, h):
    return (f'<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{60 + n}" name="Chart {n}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">'
            f'<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdC{n}"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')


def box(n, w, h, x, y, content, fill, wrap="<wp:wrapNone/>", rel=("page", "page"), geo="rect", line="", inset=91440, behind=0, anchor="t", auto=""):
    """A floating text box; measures in EMU."""
    look = f'<a:solidFill><a:srgbClr val="{fill}"/></a:solidFill>' if fill else "<a:noFill/>"
    return ('<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing>'
            f'<wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{n}" behindDoc="{behind}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/>'
            f'<wp:positionH relativeFrom="{rel[0]}"><wp:posOffset>{x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="{rel[1]}"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{w}" cy="{h}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}'
            f'<wp:docPr id="{n}" name="Box {n}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr{" txBox=" + chr(34) + "1" + chr(34) if content else ""}/><wps:spPr>'
            f'<a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{geo}"><a:avLst/></a:prstGeom>{look}<a:ln{line or "><a:noFill/>"}</a:ln></wps:spPr>'
            + (f"<wps:txbx><w:txbxContent>{content}</w:txbxContent></wps:txbx>" if content else "")
            + f'<wps:bodyPr wrap="square" lIns="{inset}" tIns="{inset // 2}" rIns="{inset}" bIns="{inset // 2}" anchor="{anchor}">{auto}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r>')


def bookmark(n, name, x):
    return f'<w:bookmarkStart w:id="{n}" w:name="{name}"/>{x}<w:bookmarkEnd w:id="{n}"/>'


def control(x, extra=""):
    return f"<w:sdt><w:sdtPr>{extra or '<w:text/>'}</w:sdtPr><w:sdtContent>{x}</w:sdtContent></w:sdt>"


def check(on):
    return control(r("☒" if on else "☐", '<w:rFonts w:ascii="MS Gothic" w:eastAsia="MS Gothic" w:hAnsi="MS Gothic" w:hint="eastAsia"/>'),
                   extra=f'<w14:checkbox><w14:checked w14:val="{int(on)}"/><w14:checkedState w14:val="2612" w14:font="MS Gothic"/><w14:uncheckedState w14:val="2610" w14:font="MS Gothic"/></w14:checkbox>')


def seq(kind, n):
    return r(f"{kind} ") + field(f"SEQ {kind} \\* ARABIC", str(n))


def contract(path):
    """Numbered clauses bound to styles, references between them, exact spacing and signatures."""
    rnd = random.Random(51)
    lvl = lambda i, fmt, t, left, hang, st="", pr="", suff="": (f'<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="{fmt}"/>{st and f"<w:pStyle w:val={chr(34)}{st}{chr(34)}/>"}{suff and f"<w:suff w:val={chr(34)}{suff}{chr(34)}/>"}<w:lvlText w:val="{t}"/><w:lvlJc w:val="left"/>'
                                                              f'<w:pPr><w:ind w:left="{left}" w:hanging="{hang}"/></w:pPr>{pr and f"<w:rPr>{pr}</w:rPr>"}</w:lvl>')
    num = (f'{CAB}<w:numbering {NS_W}><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="multilevel"/>' + lvl(0, "decimal", "Clause %1.", 0, 0, "Heading1", "<w:b/><w:caps/>", "space") + lvl(1, "decimal", "%1.%2", 709, 709, "Clause2") + lvl(2, "lowerLetter", "(%3)", 1276, 567, "Clause3")
           + lvl(3, "lowerRoman", "(%4)", 1843, 567, "Clause4") + '</w:abstractNum><w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="singleLevel"/>' + lvl(0, "upperLetter", "%1.", 567, 567, pr=B)
           + '</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num></w:numbering>')
    para_ = lambda i, n: (f'<w:style w:type="paragraph" w:customStyle="1" w:styleId="Clause{n}"><w:name w:val="Clause {n}"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="{i}"/><w:numId w:val="1"/></w:numPr><w:spacing w:after="120"/><w:jc w:val="both"/></w:pPr></w:style>')
    sty = styles("Times New Roman", 22, 120, 276, extra=para_(1, 2) + para_(2, 3) + para_(3, 4), head_font="Times New Roman", head_color="000000")
    sty = sty.replace('<w:keepNext/><w:keepLines/><w:spacing w:before="240" w:after="60"/>', '<w:keepNext/><w:keepLines/><w:numPr><w:numId w:val="1"/></w:numPr><w:spacing w:before="360" w:after="120"/>', 1)
    d = p(r("Services agreement", '<w:b/><w:caps/><w:spacing w:val="40"/><w:sz w:val="32"/>'), jc("center") + '<w:spacing w:after="360"/>')
    d += p(r("In Exampleton, on ") + control(r("1 December 2026", '<w:u w:val="single"/>')) + r("."), jc("right"))
    d += p(r("Between", B), "<w:keepNext/>")
    for a, b in (("the Client", "Helios Ltd"), ("the Supplier", "Borealis Works")):
        d += p(r(b, B) + r(", " + text(rnd, 22).lower()[:-1] + " (hereinafter, “") + r(a, B) + r("”).", ""), jc("both") + '<w:ind w:left="567" w:right="567"/>')
    d += p(r("Recitals", "<w:b/><w:smallCaps/>"), jc("center") + '<w:spacing w:before="240"/>')
    for _ in range(3):
        d += p(text(rnd, 34), '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>' + jc("both"))
    for i, h in enumerate(["Object", "Term", "Price and payment", "Duties of the supplier", "Confidentiality", "Data protection", "Liability", "Termination", "Notices", "Governing law"]):
        d += p(bookmark(100 + i, f"_Ref{1000 + i}", r(h)), s("Heading1"))
        for j in range(2 + i % 3):
            x = r(text(rnd, 30 + 9 * j))
            if j == 1:
                x += r(" See ") + field(f"REF _Ref{1000 + (i + 3) % 10} \\r \\h", f"Clause {(i + 3) % 10 + 1}.") + r(", “") + r("Services", B) + r("”.")
            d += p(x, s("Clause2"))
            if j == 0 and i % 2:
                for k in range(3):
                    d += p(text(rnd, 14), s("Clause3"))
                    if k == 1:
                        d += p(text(rnd, 8), s("Clause4")) + p(text(rnd, 12), s("Clause4"))
        if h == "Price and payment":
            w = [4200, 2100, 2100]
            d += tbl(w, [tr([tc(p(r(x, B)), w[k], shade("E7E6E6")) for k, x in enumerate(["Milestone", "Date", "Amount"])], "<w:cantSplit/><w:tblHeader/>")]
                     + [tr([tc(a, w[0]), tc(b, w[1]), tc(p(c, jc("right")), w[2])], "<w:cantSplit/>") for a, b, c in [("Signature", "1 Dec 2026", "3,000.00 €"), ("Delivery of the first phase", "1 Mar 2027", "4,500.00 €"), ("Acceptance", "1 Jun 2027", "4,500.00 €")]],
                     '<w:tblInd w:w="709" w:type="dxa"/>' + borders()) + p("", '<w:spacing w:after="0" w:line="240" w:lineRule="exact"/>')
    d += p("In witness whereof, the parties sign this agreement in duplicate.", "<w:keepNext/>" + '<w:spacing w:before="480"/>')
    w = [4535, 4537]
    line = '<w:tcBorders><w:top w:val="single" w:sz="6" w:space="0" w:color="auto"/></w:tcBorders>'
    d += tbl(w, [tr([tc(p(r(x, B), "<w:keepNext/>" + jc("center")), w[k]) for k, x in enumerate(["For the Client", "For the Supplier"])], '<w:cantSplit/><w:trHeight w:val="1701"/>'),
                 tr([tc(p(x, jc("center")), w[k], line) for k, x in enumerate(["Ana Roy, director", "Luis Vega, manager"])], "<w:cantSplit/>")], jc("center") + NO_BORDERS)
    foot = p(r("Initials: ______") + TAB + r("Page ") + field("PAGE", "1") + r(" of ") + field("NUMPAGES", "5") + TAB + r("Ref. 2026/114"), s("Header") + '<w:pBdr><w:top w:val="single" w:sz="6" w:space="6" w:color="auto"/></w:pBdr>')
    docx(path, d + sect(margins=(1701, 1417, 1417, 1417), refs='<w:headerReference w:type="default" r:id="rId_header1"/><w:footerReference w:type="default" r:id="rId_footer1"/>'), sty,
         {"header1": p(r("Services agreement", "<w:i/><w:sz w:val=\"18\"/>"), s("Header") + jc("right")), "footer1": foot}, num=num)


def bill(path):
    """The invoice of a template: header table with the logo, percent widths, controls and totals."""
    rnd = random.Random(52)
    pct = lambda x: x.replace('<w:tblW w:w="9638" w:type="dxa"/>', '<w:tblW w:w="5000" w:type="pct"/>')
    small, grey = '<w:sz w:val="18"/>', '<w:color w:val="595959"/><w:sz w:val="18"/>'
    zero = '<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>'
    head = pct(tbl([5600, 4038], [tr([tc(p(imagen_en_linea("rIdP", 3 * CM, int(1.875 * CM), 71, "Logo", "x"), zero), 5600), tc(p(r("Borealis Works", '<w:b/><w:sz w:val="28"/><w:color w:val="1F3864"/>'), zero + jc("right")) + "".join(p(r(x, grey), zero + jc("right")) for x in ["12 Example Street, Exampleton", "VAT EX-0000000", "billing@example.com"]), 4038)])], NO_BORDERS))
    d = p(r("Invoice", '<w:sz w:val="56"/><w:color w:val="1F3864"/>'), '<w:spacing w:before="240" w:after="120"/>')
    w = [4819, 2409, 2410]
    label = lambda a, b: p(r(a, '<w:b/><w:caps/><w:sz w:val="16"/><w:color w:val="1F3864"/>'), zero) + p(control(r(b)), zero)
    d += pct(tbl(w, [tr([tc(label("Bill to", "Helios Ltd") + p(r("4 Sample Avenue", small), zero) + p(r("Exampleton", small), zero), w[0], '<w:vMerge w:val="restart"/>'), tc(label("Number", "2026-0147"), w[1]), tc(label("Date", "1 December 2026"), w[2])]),
                     tr([tc("", w[0], "<w:vMerge/>"), tc(label("Order", "PO-5521"), w[1]), tc(label("Due", "31 December 2026"), w[2])], '<w:trHeight w:val="700"/>')], NO_BORDERS)) + p("", zero)
    w = [800, 4438, 1100, 1600, 1700]
    line = '<w:tcBorders><w:bottom w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/></w:tcBorders>'
    rows, total = [tr([tc(p(r(x, '<w:b/><w:color w:val="FFFFFF"/>'), zero + (jc("right") if k > 1 else "")), w[k], shade("1F3864") + '<w:vAlign w:val="center"/>') for k, x in enumerate(["No.", "Description", "Units", "Price", "Amount"])], '<w:trHeight w:val="454"/><w:tblHeader/>')], 0
    for i in range(1, 15):
        q, u = rnd.randint(1, 20), rnd.randint(500, 30000) / 100
        total += q * u
        rows.append(tr([tc(p(str(i), zero), w[0], line), tc(p(r(text(rnd, 3)[:-1]), zero) + (p(r(text(rnd, 9), grey), zero) if i % 3 == 0 else ""), w[1], line)] + [tc(p(x, zero + jc("right")), w[k + 2], line) for k, x in enumerate([str(q), f"{u:,.2f}", f"{q * u:,.2f}"])], "<w:cantSplit/>"))
    for a, b, bold in [("Subtotal", total, ""), ("Tax 21 %", total * .21, ""), ("Total due", total * 1.21, B)]:
        rows.append(tr([tc(p("", zero), sum(w[:2]), '<w:gridSpan w:val="2"/>'), tc(p(r(a, bold), zero + jc("right")), w[2] + w[3], '<w:gridSpan w:val="2"/>' + (shade("DEEAF6") if bold else "")), tc(p(r(f"{b:,.2f} €", bold), zero + jc("right")), w[4], shade("DEEAF6") if bold else "")]))
    mar = '<w:tblCellMar><w:top w:w="57" w:type="dxa"/><w:left w:w="85" w:type="dxa"/><w:bottom w:w="57" w:type="dxa"/><w:right w:w="85" w:type="dxa"/></w:tblCellMar>'
    d += pct(tbl(w, rows, NO_BORDERS + '<w:tblLayout w:type="fixed"/>' + mar))
    d += p(r("Payment details", B), '<w:spacing w:before="360" w:after="60"/><w:keepNext/>') + p(r("Bank transfer to EX00 0000 0000 0000 0000, quoting the number of the invoice. ") + r(text(rnd, 30)), '<w:pBdr><w:left w:val="single" w:sz="24" w:space="8" w:color="1F3864"/></w:pBdr>' + shade("F2F2F2") + '<w:ind w:left="200"/>')
    foot = p(r(text(rnd, 24), '<w:sz w:val="14"/><w:color w:val="7F7F7F"/>'), jc("center") + zero)
    docx(path, d + sect(margins=(2552, 1134, 1134, 1134), refs='<w:headerReference w:type="default" r:id="rId_header1"/><w:footerReference w:type="default" r:id="rId_footer1"/>'), parts={"header1": head + p("", s("Header")), "footer1": foot})


def minutes(path):
    """Minutes of a meeting: check boxes, attendance, agenda, decisions and tasks."""
    rnd = random.Random(53)
    d = p(r("Minutes of the meeting"), s("Title")) + p(r("Board of the neighbours’ association", '<w:i/><w:color w:val="595959"/>'), '<w:pBdr><w:bottom w:val="single" w:sz="12" w:space="4" w:color="C55A11"/></w:pBdr>')
    w = [1800, 2736, 1800, 2736]
    cells = lambda *v: tr([tc(p(r(x, B if i % 2 == 0 else "")), w[i], shade("FBE4D5") if i % 2 == 0 else "") for i, x in enumerate(v)])
    d += tbl(w, [cells("Date", "1 December 2026", "Place", "Room 4"), cells("Starts", "18:00", "Ends", "20:15"), cells("Chair", "Ana Roy", "Secretary", "Luis Vega")], '<w:tblStyle w:val="TableGrid"/>') + p()
    d += p("Attendance", s("Heading2"))
    d += p(check(1) + r(" Ana Roy") + TAB + check(1) + r(" Luis Vega") + TAB + check(0) + r(" Marta Sol") + TAB + check(1) + r(" Ivan Peña"), "<w:tabs>" + "".join(f'<w:tab w:val="left" w:pos="{x}"/>' for x in (2268, 4536, 6804)) + "</w:tabs>")
    d += p("Agenda", s("Heading2"))
    topics = ["Approval of the previous minutes", "Accounts of the year", "Repairs of the roof", "Questions"]
    for t in topics:
        d += li(t, 2, 0, "<w:contextualSpacing/>")
    for i, t in enumerate(topics, 1):
        d += p(f"{i}. {t}", s("Heading2"))
        d += p(text(rnd, 55), jc("both"))
        for k in range(i):
            d += li(r(rnd.choice(["Ana", "Luis", "Ivan"]) + ": ", B) + r(text(rnd, 18)), 1, k % 2)
        d += p(r("Decision: ", '<w:b/><w:color w:val="C55A11"/>') + r(text(rnd, 16)) + r(f" (in favour {5 - i % 3}, against {i % 3})", I), '<w:pBdr><w:top w:val="single" w:sz="4" w:space="3" w:color="C55A11"/><w:left w:val="single" w:sz="4" w:space="3" w:color="C55A11"/>'
               '<w:bottom w:val="single" w:sz="4" w:space="3" w:color="C55A11"/><w:right w:val="single" w:sz="4" w:space="3" w:color="C55A11"/></w:pBdr><w:spacing w:before="120"/>')
    d += p("Tasks", s("Heading2"))
    w = [3900, 1700, 1700, 1772]
    look = '<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/>'
    d += tbl(w, [tr([tc(x, w[i]) for i, x in enumerate(["Task", "Who", "Until", "State"])], "<w:tblHeader/>")] + [tr([tc(text(rnd, 6 + i % 9), w[0]), tc(rnd.choice(["Ana", "Luis", "Ivan"]), w[1]), tc(f"{i + 3} Jan 2027", w[2]), tc(p(check(i % 3 == 0) + r(" done")), w[3])]) for i in range(9)],
             '<w:tblStyle w:val="GridTable4"/>').replace("</w:tblPr>", look + "</w:tblPr>", 1)
    d += p(r("Next meeting: ", B) + r("12 January 2027, 18:00"), '<w:spacing w:before="240"/>')
    d += p(r("The secretary") + TAB + r("The chair"), '<w:tabs><w:tab w:val="right" w:pos="9072"/></w:tabs><w:spacing w:before="1200"/>')
    docx(path, d + sect(refs='<w:footerReference w:type="default" r:id="rId_footer1"/>'), styles("Arial", 20, 120, 264, head_font="Arial", head_color="C55A11"), {"footer1": p(field("PAGE", "1"), s("Header") + jc("center"))})


def thesis(path):
    """Front matter in roman numerals, contents, list of figures, notes, formulas, bibliography and index."""
    rnd = random.Random(54)
    hdr = lambda k, t, n: f'<w:{k}Reference w:type="{t}" r:id="rId_{n}"/>'
    margins = (1701, 1417, 1701, 1984)
    d = p(r("University of Exampleton", "<w:smallCaps/>"), jc("center") + '<w:spacing w:before="1200" w:after="2400"/>') + p(r("On the made-up nature of samples"), s("Title") + jc("center")) + p(r("Doctoral thesis", '<w:sz w:val="32"/>'), jc("center") + '<w:spacing w:before="600" w:after="3000"/>') + p(r("Ana Roy", B), jc("center")) + p("2026", jc("center"))
    d += p("", sect(margins=margins, extra='<w:vAlign w:val="center"/>'))
    d += p("Abstract", s("Heading1").replace("Heading1", "Front")) + "".join(p(text(rnd, 70), jc("both")) for _ in range(3))
    chapters = ["Introduction", "State of the art", "Materials", "Experiments", "Conclusions"]
    toc, body, fig, tab, note, page = "", "", [], [], 0, 1
    words = {}
    for i, c in enumerate(chapters, 1):
        toc += p(r(f"{i}") + TAB + r(c) + TAB + r(str(page)), s("TOC1") + '<w:tabs><w:tab w:val="left" w:pos="440"/></w:tabs>')
        body += p(c, s("Heading1") + "<w:pageBreakBefore/>")
        body += p(r(text(rnd, 12), I), '<w:ind w:left="4000"/>' + jc("right"))
        for j in range(1, 4):
            t = text(rnd, 4)[:-1]
            toc += p(r(f"{i}.{j}") + TAB + r(t) + TAB + r(str(page)), s("TOC2") + '<w:tabs><w:tab w:val="left" w:pos="880"/></w:tabs>')
            body += p(t, s("Heading2"))
            for k in range(4):
                x = r(text(rnd, 40))
                if k % 2 == 0:
                    note += 1
                    word = rnd.choice(WORDS)
                    words.setdefault(word, set()).add(page)
                    x += ref(note) + '<w:r><w:fldChar w:fldCharType="begin"/></w:r>' f'<w:r><w:instrText xml:space="preserve"> XE "{word}" </w:instrText></w:r>' '<w:r><w:fldChar w:fldCharType="end"/></w:r>'
                x += r(" " + text(rnd, 25)) + (r(" [") + r(str(k + j)) + r("]") if k % 3 == 0 else "")
                body += p(x, jc("both") + '<w:ind w:firstLine="284"/>')
            if j == 1:
                fig.append((len(fig) + 1, text(rnd, 6), page))
                body += p(imagen_en_linea("rIdP", 9 * CM, int(5.625 * CM), 200 + i, "Figure", "x"), "<w:keepNext/>" + jc("center")) + p(seq("Figure", len(fig)) + r(". " + fig[-1][1]), s("Caption") + jc("center"))
            if j == 2:
                frac = '<m:f><m:num><m:r><m:t>a+b</m:t></m:r></m:num><m:den><m:r><m:t>2c</m:t></m:r></m:den></m:f>'
                body += p(f'<m:oMathPara><m:oMath><m:r><m:t>x=</m:t></m:r>{frac}<m:r><m:t>+</m:t></m:r><m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e><m:sSup><m:e><m:r><m:t>y</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:e></m:rad></m:oMath></m:oMathPara>')
            if j == 3:
                tab.append((len(tab) + 1, text(rnd, 5), page))
                w = [2500, 1500, 1500, 1500]
                edge = lambda k, e: f'<w:tcBorders><w:{e} w:val="single" w:sz="{k}" w:space="0" w:color="auto"/></w:tcBorders>'
                body += p(seq("Table", len(tab)) + r(". " + tab[-1][1]), s("Caption") + jc("center") + "<w:keepNext/>")
                rows = [["Sample", "n", "Mean", "Error"]] + [[text(rnd, 2)[:-1], str(rnd.randint(9, 99)), f"{rnd.random():.3f}", f"±{rnd.random() / 10:.3f}"] for _ in range(4)]
                body += tbl(w, [tr([tc(p(x, '<w:spacing w:after="0"/>' + (jc("right") if q else "")), w[q], edge(12, "top").replace("</w:tcBorders>", '<w:bottom w:val="single" w:sz="6" w:space="0" w:color="auto"/></w:tcBorders>') if a == 0 else edge(12, "bottom") if a == 4 else "") for q, x in enumerate(row)]) for a, row in enumerate(rows)], jc("center") + NO_BORDERS) + p()
            page += 1
    front = lambda t: p(t, '<w:pStyle w:val="Front"/>')
    d += p('<w:r><w:br w:type="page"/></w:r>') + front("Contents") + toc
    d += front("Figures") + "".join(p(r(f"Figure {a}. {b}") + TAB + r(str(c)), s("TOC1")) for a, b, c in fig)
    d += p("", sect(margins=margins, refs=hdr("footer", "default", "footer1"), extra='<w:pgNumType w:fmt="lowerRoman" w:start="1"/>'))
    d += body
    d += front("Bibliography").replace('"Front"/>', '"Front"/><w:pageBreakBefore/>') + "".join(p(r(f"[{i}]") + TAB + r(f"{rnd.choice(['Roy, A.', 'Vega, L.', 'Sol, M.'])} ({2000 + i}). ") + r(text(rnd, 8), I) + r(f" {text(rnd, 3)} https://example.com/{i}"), '<w:tabs><w:tab w:val="left" w:pos="567"/></w:tabs><w:ind w:left="567" w:hanging="567"/>') for i in range(1, 22))
    d += front("Index") + p("", sect(margins=margins, refs=hdr("header", "default", "header1") + hdr("header", "even", "header2") + hdr("footer", "default", "footer2") + hdr("footer", "even", "footer2"), extra='<w:pgNumType w:start="1"/>'))
    idx = sorted(words.items())
    d += "".join(p(r(a) + r(", " + ", ".join(map(str, sorted(b)))), '<w:ind w:left="220" w:hanging="220"/><w:spacing w:after="0"/>') for a, b in idx)
    extra = '<w:style w:type="paragraph" w:customStyle="1" w:styleId="Front"><w:name w:val="Front heading"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="480" w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/></w:rPr></w:style>'
    sty = styles("Cambria", 22, 120, 300, extra, "Cambria", "000000").replace('<w:outlineLvl w:val="0"/>', '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="5"/></w:numPr><w:outlineLvl w:val="0"/>', 1).replace('<w:outlineLvl w:val="1"/>', '<w:numPr><w:ilvl w:val="1"/><w:numId w:val="5"/></w:numPr><w:outlineLvl w:val="1"/>', 1)
    line = '<w:pBdr><w:bottom w:val="single" w:sz="4" w:space="1" w:color="auto"/></w:pBdr>'
    docx(path, d + sect(margins=margins, kind="continuous", extra='<w:cols w:num="2" w:space="567"/>'), sty,
         {"header1": p(TAB + TAB + field('STYLEREF "heading 1"', "Introduction"), s("Header") + line), "header2": p(r("On the made-up nature of samples", I), s("Header") + line), "footer1": p(field("PAGE", "i"), s("Header") + jc("center")), "footer2": p(field("PAGE", "1"), s("Header") + jc("center"))},
         [text(rnd, 8 + 7 * (i % 5)) for i in range(note)], settings="<w:evenAndOddHeaders/>")


def brochure(path):
    """A sheet folded in three: landscape, three columns, coloured boxes and a page border."""
    rnd = random.Random(55)
    white = '<w:color w:val="FFFFFF"/>'
    wide, tall = 29.7 / 3, 21
    d = p(box(501, int(wide * CM), int(tall * CM), int(2 * wide * CM), 0, "", "17406D", behind=1) + box(502, int((wide - 2) * CM), 5 * CM, int((2 * wide + 1) * CM), 4 * CM, p(r("Summer courses", '<w:b/><w:sz w:val="56"/>' + white), jc("center") + '<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>') + p(r("Exampleton school of arts", '<w:sz w:val="26"/>' + white), jc("center")), "", anchor="ctr")
          + anchored("rIdP", int(6 * CM), int(3.75 * CM), int((2 * wide + 1.95) * CM), 11 * CM, "<wp:wrapNone/>", 503, ("page", "page")) + r("Who we are"), s("Heading1"))
    d += "".join(p(text(rnd, 45), jc("both")) for _ in range(2)) + p(r("Open all year", '<w:b/><w:color w:val="17406D"/>'), shade("DCE6F2") + jc("center") + '<w:spacing w:before="200" w:after="200"/>')
    d += "".join(li(text(rnd, 5), 1) for _ in range(5)) + p('<w:r><w:br w:type="column"/></w:r>' + r("Prices"), s("Heading1"))
    w = [2700, 1500]
    d += tbl(w, [tr([tc(a, w[0]), tc(p(b, jc("right")), w[1])]) for a, b in [("Drawing", "120 €"), ("Painting", "150 €"), ("Sculpture", "190 €"), ("Photography", "95 €")]], '<w:tblStyle w:val="GridTable4"/>').replace("</w:tblPr>", '<w:tblLook w:val="0480" w:firstRow="0" w:lastRow="0" w:firstColumn="1" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/></w:tblPr>', 1)
    d += p() + p(text(rnd, 30)) + p(box(504, int(7 * CM), int(2.2 * CM), 0, int(.3 * CM), p(r("Call us: ", B) + r("000 000 000"), jc("center")), "FFE699", "<wp:wrapTopAndBottom/>", ("column", "paragraph"), "roundRect", ' w="12700"><a:solidFill><a:srgbClr val="BF9000"/></a:solidFill>', anchor="ctr") + r(text(rnd, 14)))
    d += p('<w:r><w:br w:type="page"/></w:r>' + r("Courses"), s("Heading1"))
    for i in range(7):
        d += p(text(rnd, 2)[:-1], s("Heading2")) + p((anchored("rIdP", int(2.4 * CM), int(1.5 * CM), 0, int(.1 * CM), '<wp:wrapSquare wrapText="right"/>', 510 + i) if i % 3 == 0 else "") + r(text(rnd, 42)))
    edge = '<w:pgBorders w:offsetFrom="page">' + "".join(f'<w:{x} w:val="single" w:sz="12" w:space="20" w:color="17406D"/>' for x in ("top", "left", "bottom", "right")) + "</w:pgBorders>"
    docx(path, d + sect(16838, 11906, (850, 850, 850, 850), land=True, extra=edge + '<w:cols w:num="3" w:space="1134"/>'), styles("Calibri", 21, 100, 252, head_color="17406D"), background='<w:background w:color="FFFDF5"/>', settings="<w:displayBackgroundShape/>")


def resume(path):
    """A CV in two columns made with a table, with a box at the top and bars of skills."""
    rnd = random.Random(56)
    blue, zero = "2E5C6E", '<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>'
    d = p(box(601, 21 * CM, int(3.6 * CM), 0, 0, p(r("Ana Roy", '<w:sz w:val="60"/><w:color w:val="FFFFFF"/>'), zero + jc("center")) + p(r("Designer of made-up things", '<w:caps/><w:spacing w:val="60"/><w:color w:val="FFFFFF"/>'), zero + jc("center")), blue, "<wp:wrapTopAndBottom/>", anchor="ctr"), zero)
    title = lambda t: p(r(t, f'<w:b/><w:caps/><w:color w:val="{blue}"/>'), f'<w:keepNext/><w:pBdr><w:bottom w:val="single" w:sz="8" w:space="1" w:color="{blue}"/></w:pBdr><w:spacing w:before="200" w:after="80"/>')
    side = p(imagen_en_linea("rIdP", 4 * CM, int(2.5 * CM), 602, "Photo", "x"), jc("center")) + title("Contact") + "".join(p(r(a + " ", '<w:rFonts w:ascii="Wingdings" w:hAnsi="Wingdings"/>') + r(b, '<w:sz w:val="18"/>'), zero) for a, b in [("\uf028", "000 000 000"), ("\uf02a", "ana@example.com"), ("\uf046", "example.com/ana")])
    side += title("Skills")
    for a, n in [("Drawing", 5), ("Planning", 4), ("Writing", 3), ("Music", 2)]:
        w = [380] * 5
        side += p(r(a, '<w:sz w:val="18"/>'), zero) + tbl(w, [tr([tc(p("", '<w:spacing w:after="0" w:line="80" w:lineRule="exact"/>'), 380, shade(blue if k < n else "BFCDD3")) for k in range(5)], '<w:trHeight w:val="120" w:hRule="exact"/>')], NO_BORDERS)
    side += title("Languages") + "".join(li(x, 1, 0, '<w:ind w:left="284" w:hanging="284"/>') for x in ["English", "Catalan", "Esperanto"])
    main = title("Profile") + p(text(rnd, 45), jc("both")) + title("Experience")
    for y in (2022, 2018, 2015, 2012):
        main += p(r(text(rnd, 3)[:-1], B) + TAB + r(f"{y} – {y + 3}", f'<w:color w:val="{blue}"/>'), '<w:tabs><w:tab w:val="right" w:pos="6400"/></w:tabs>' + '<w:spacing w:after="0"/><w:keepNext/>') + p(r("Helios Ltd, Exampleton", I), '<w:spacing w:after="40"/>') + "".join(li(text(rnd, 13), 1, 0, '<w:ind w:left="284" w:hanging="284"/><w:contextualSpacing/>') for _ in range(3))
    main += title("Education") + "".join(p(r(f"{y}", B) + TAB + r(text(rnd, 7)), '<w:tabs><w:tab w:val="left" w:pos="900"/></w:tabs><w:ind w:left="900" w:hanging="900"/>') for y in (2011, 2009, 2006)) + title("Interests") + p(text(rnd, 25))
    w = [3300, 6900]
    d += tbl(w, [tr([tc(side, w[0], shade("E9EFF1")), tc(main, w[1])])], NO_BORDERS + '<w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="170" w:type="dxa"/><w:right w:w="170" w:type="dxa"/></w:tblCellMar>')
    docx(path, d + p("", '<w:spacing w:after="0" w:line="20" w:lineRule="exact"/>') + sect(margins=(850, 850, 850, 850)), styles("Calibri", 20, 80, 252))


def charts(path):
    """A quarterly report with charts of every usual kind beside its text."""
    rnd = random.Random(57)
    q, regions = ["Q1", "Q2", "Q3", "Q4"], ["North", "South", "East", "West", "Centre"]
    v = lambda n, a=20, b=100: [rnd.randint(a, b) for _ in range(n)]
    parts = [chart("col", q, [("2025", v(4)), ("2026", v(4))], "Income by quarter"), chart("line", [f"{m}/26" for m in range(1, 13)], [("Visits", v(12)), ("Orders", v(12, 5, 60))], "Visits and orders", "r"), chart("pie", regions, [("Share", v(5))], "Share by region", "r", True),
             chart("bar", regions, [("Plan", v(5)), ("Real", v(5))], "Plan against real", "t", stacked="stacked"), chart("area", q, [("Costs", v(4, 60, 90)), ("Margin", v(4, 10, 40))], "", "b", stacked="stacked"), chart("doughnut", ["Done", "Pending"], [("State", [72, 28])], "State", "b", True),
             chart("scatter", [1, 2, 3, 5, 8, 13], [("Trend", [2, 3.5, 4, 6.5, 9, 13.5])], "Trend", "")]
    d = p("Quarterly report", s("Title")) + p(text(rnd, 40), jc("both"))
    wide = lambda n, h=6: p(inline_chart(n, int(15.9 * CM), int(h * CM)), "<w:keepNext/>" + jc("center")) + p(seq("Figure", n) + r(". " + text(rnd, 6)), s("Caption") + jc("center"))
    d += p("Income", s("Heading1")) + p(text(rnd, 60), jc("both")) + wide(1) + p(text(rnd, 45), jc("both")) + wide(2) + p("Regions", s("Heading1")) + p(text(rnd, 50), jc("both"))
    w = [4536, 4536]
    d += tbl(w, [tr([tc(p(inline_chart(n, int(7.6 * CM), int(5.5 * CM)), jc("center")), w[k]) for k, n in enumerate(pair)], "<w:cantSplit/>") for pair in ((3, 4), (5, 6))], borders(color="D9D9D9")) + p()
    d += p("Outlook", s("Heading1")) + p(text(rnd, 80), jc("both")) + wide(7, 7) + "".join(li(text(rnd, 12), 1) for _ in range(4))
    docx(path, d + sect(refs='<w:footerReference w:type="default" r:id="rId_footer1"/>'), parts={"footer1": p(r("Quarterly report") + TAB + TAB + field("PAGE", "1"), s("Header"))}, charts=parts)


def budget(path):
    """A budget of twelve months with groups, conditional formatting, charts and printing titles."""
    rnd = random.Random(58)
    st = calc.Styles()
    dxf = lambda c, f: st.dxfs.append(f'<dxf><font><b/><color rgb="FF{c}"/></font><fill><patternFill><bgColor rgb="FF{f}"/></patternFill></fill></dxf>') or len(st.dxfs) - 1
    bad, good = dxf("9C0006", "FFC7CE"), dxf("006100", "C6EFCE")
    money = '#,##0;[Red]\\-#,##0;"–"'
    head, group, name = st(bold=1, color="FFFFFF", fill="1F3864", align='horizontal="center" vertical="center" wrapText="1"', border="thin"), st(bold=1, fill="D9E2F3"), st(align='horizontal="left" indent="2"')
    num, sub, pct = st(money, border="hair"), st(money, bold=1, fill="D9E2F3"), st("0.0%", border="hair")
    months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    rows = {1: {0: ("Household budget 2026", st(bold=1, size=20, color="1F3864"))}, 2: {0: ("Amounts in euros; every figure is made up", st(italic=1, color="7F7F7F"))}, 4: {i: (x, head) for i, x in enumerate(["Item", *months, "Total", "Share", "Trend"])}}
    heights = {1: ' ht="30" customHeight="1"', 4: ' ht="32" customHeight="1"'}
    n, subs = 5, []
    for g, items in [("Income", ["Salary", "Extra work", "Interest"]), ("Home", ["Rent", "Power", "Water", "Internet", "Repairs and small purchases for the house"]), ("Food", ["Market", "Restaurants"]), ("Transport", ["Fuel", "Bus", "Insurance"]), ("Leisure", ["Books", "Travel", "Sports"])]:
        rows[n] = {0: (g, group)} | {c: (None, group) for c in range(1, 16)}
        first, n = n + 1, n + 1
        for x in items:
            vals = [0 if rnd.random() < .15 else rnd.randint(20, 900) * (3 if g == "Income" else -1) for _ in months]
            rows[n] = {0: (x, name)} | {c + 1: (y, num) for c, y in enumerate(vals)} | {13: ((f"SUM(B{n}:M{n})", sum(vals)), num), 14: (rnd.random() / 3, pct), 15: rnd.randint(-10, 10)}
            heights[n] = ' outlineLevel="1"'
            n += 1
        rows[n] = {0: (f"Total {g.lower()}", sub)} | {c: ((f"SUM({columna(c)}{first}:{columna(c)}{n - 1})", sum(rows[k][c][0][1] if c == 13 else rows[k][c][0] for k in range(first, n))), sub) for c in range(1, 14)} | {14: (None, sub), 15: (None, sub)}
        subs.append(n)
        n += 2
    total = st('#,##0 "€"', bold=1, border='<left/><right/><top style="medium"><color auto="1"/></top><bottom style="double"><color auto="1"/></bottom><diagonal/>')
    rows[n] = {0: ("Balance", total)} | {c: (("+".join(f"{columna(c)}{k}" for k in subs), sum(rows[k][c][0][1] for k in subs)), total) for c in range(1, 14)}
    rule = lambda sq, i, x: f'<conditionalFormatting sqref="{sq}"><cfRule priority="{i}" {x}</conditionalFormatting>'
    cf = (rule(f"B{n}:M{n}", 1, f'type="cellIs" dxfId="{bad}" operator="lessThan"><formula>0</formula></cfRule><cfRule priority="2" type="cellIs" dxfId="{good}" operator="greaterThanOrEqual"><formula>0</formula></cfRule>')
          + rule(f"O6:O{n - 2}", 3, 'type="dataBar"><dataBar><cfvo type="num" val="0"/><cfvo type="max"/><color rgb="FF63C384"/></dataBar></cfRule>')
          + rule(f"P6:P{n - 2}", 4, 'type="iconSet"><iconSet iconSet="5ArrowsGray" showValue="0"><cfvo type="percent" val="0"/><cfvo type="percent" val="20"/><cfvo type="percent" val="40"/><cfvo type="percent" val="60"/><cfvo type="percent" val="80"/></iconSet></cfRule>')
          + rule("B12:M16", 5, 'type="colorScale"><colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FFF8CBAD"/><color rgb="FFFFFFFF"/></colorScale></cfRule>'))
    widths = calc.col(1, 1, 24) + calc.col(2, 13, 8.7) + calc.col(14, 14, 10.7) + calc.col(15, 16, 8)
    view = '<sheetViews><sheetView showGridLines="0" workbookViewId="0"><pane xSplit="1" ySplit="4" topLeftCell="B5" activePane="bottomRight" state="frozen"/></sheetView></sheetViews>'
    hf = '<headerFooter><oddHeader>&amp;L&amp;"Calibri,Italic"&amp;9Household budget&amp;R&amp;A</oddHeader><oddFooter>&amp;CPage &amp;P of &amp;N</oddFooter></headerFooter>'
    page = calc.MARGINS + '<pageSetup paperSize="9" orientation="landscape" fitToHeight="0"/>' + hf + '<drawing r:id="rIdD"/>'
    c1 = chart("col", months, [("Balance", [rows[n][c][0][1] for c in range(1, 13)])], "Balance by month", "")
    c2 = chart("doughnut", ["Home", "Food", "Transport", "Leisure"], [("Spent", [-rows[k][13][0][1] for k in subs[1:]])], "Where it goes", "r", True)
    summary = {1: {i: (x, head) for i, x in enumerate(["Month", "Plan", "Real", "Gap"])}} | {i + 2: {0: m, 1: (3000, num), 2: ((f"Budget!{columna(i + 1)}{n}", rows[n][i + 1][0][1]), num), 3: ((f"C{i + 2}-B{i + 2}", rows[n][i + 1][0][1] - 3000), num)} for i, m in enumerate(months)}
    calc.book(path, st, [("Budget", calc.sheet(rows, widths, heights, cf + page, "", view, '<sheetPr><tabColor rgb="FF1F3864"/><outlinePr summaryBelow="1"/><pageSetUpPr fitToPage="1"/></sheetPr>'), ""), ("Summary", calc.sheet(summary, calc.col(1, 4, 12), after=calc.MARGINS + calc.A4), "")],
              '<definedName name="_xlnm.Print_Titles" localSheetId="0">Budget!$A:$A,Budget!$4:$4</definedName>',
              (calc.drawing([((0, n + 1, 8, n + 18), calc.chart("rIdC1", 3)), ((8, n + 1, 16, n + 18), calc.chart("rIdC2", 4))]), [("rIdC1", "chart", "../charts/chart1.xml"), ("rIdC2", "chart", "../charts/chart2.xml")]),
              [((f"rIdUnused{i}", "chart"), f"xl/charts/chart{i}.xml", x, OFF + ".drawingml.chart+xml") for i, x in enumerate((c1, c2), 1)])


def timesheet(path):
    """Hours of a month: times, turned headings, merged cells, patterns of fill, rich text and wrapping."""
    rnd = random.Random(59)
    st = calc.Styles()
    turned = st(bold=1, fill="E2EFDA", border="thin", align='textRotation="90" horizontal="center" vertical="bottom"')
    pattern = lambda k: st(fill=f'<fill><patternFill patternType="{k}"><fgColor rgb="FFA6A6A6"/><bgColor rgb="FFFFFFFF"/></patternFill></fill>', border="thin")
    hour, total, mid = st("h:mm", border="thin"), st("[h]:mm", bold=1, border="thin", fill="E2EFDA"), st(border="thin", align='horizontal="center" vertical="center" wrapText="1"')
    rows = {1: {0: ("Hours of December 2026", st(bold=1, size=16, align='horizontal="center"'))}, 2: {i: (x, turned) for i, x in enumerate(["Week", "Day", "Morning in", "Morning out", "Afternoon in", "Afternoon out", "Hours of the day", "Remarks"])}}
    merges = ["A1:H1"]
    for d in range(1, 32):
        n, wd = d + 2, (d + 1) % 7
        rows[n] = {0: (f"Week {(d + 1) // 7 + 49}" if wd == 2 or d == 1 or wd == 0 else None, mid), 1: (46356 + d, st('ddd d', border="thin"))}
        if wd in (0, 1) and d > 1:
            rows[n] |= {c: (None, pattern("lightUp")) for c in range(2, 8)}
        else:
            a, b, c, e = 8 / 24 + rnd.randint(0, 4) / 96, 13 / 24, 14.5 / 24, 17 / 24 + rnd.randint(0, 6) / 96
            rows[n] |= {2: (a, hour), 3: (b, hour), 4: (c, hour), 5: (e, hour), 6: ((f"D{n}-C{n}+F{n}-E{n}", b - a + e - c), hour), 7: (text(rnd, 4) if d % 4 else text(rnd, 13), st(border="thin", align='wrapText="1" vertical="top"'))}
    rows[34] = {0: ("Total", total), 6: (("SUM(G3:G33)", sum(v[6][0][1] for v in rows.values() if isinstance(v.get(6), tuple) and isinstance(v[6][0], tuple))), total)} | {c: (None, total) for c in (1, 2, 3, 4, 5, 7)}
    rows[37] = {0: ("Signature of the worker", st(border='<left/><right/><top style="thin"><color auto="1"/></top><bottom/><diagonal/>')), 1: (None, st(border='<left/><right/><top style="thin"><color auto="1"/></top><bottom/><diagonal/>')), 5: ("Signature of the company", 0)}
    valid = '<dataValidations count="1"><dataValidation type="time" allowBlank="1" showErrorMessage="1" sqref="C3:F33"><formula1>0</formula1><formula2>0.999</formula2></dataValidation></dataValidations>'
    calc.book(path, st, [("December", calc.sheet(rows, calc.col(1, 1, 9) + calc.col(2, 7, 8) + calc.col(8, 8, 34), {2: ' ht="84" customHeight="1"'}, calc.merge(*merges, "A3:A8", "A9:A15", "A16:A22", "A23:A29", "A30:A33") + valid + '<printOptions horizontalCentered="1" verticalCentered="1"/>' + calc.MARGINS + calc.A4), ""),
                         ("Codes", calc.sheet({r_: {0: k, 1: (None, pattern(k))} for r_, k in enumerate(["darkGray", "mediumGray", "lightGray", "gray125", "gray0625", "darkHorizontal", "darkVertical", "darkDown", "darkUp", "darkGrid", "darkTrellis", "lightHorizontal", "lightVertical", "lightDown", "lightUp", "lightGrid", "lightTrellis"], 1)}, calc.col(1, 2, 18), after=calc.MARGINS + calc.A4), "")])


def pitch(path):
    """A sales deck: patterns, charts, a process of arrows, big figures, a team and a table."""
    rnd = random.Random(60)
    pat = lambda k, a="accent1", b="bg1": f'<a:pattFill prst="{k}"><a:fgClr><a:schemeClr val="{a}"/></a:fgClr><a:bgClr><a:schemeClr val="{b}"/></a:bgClr></a:pattFill>'
    line = '<a:ln w="9525"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln>'
    sized = lambda t, z, c="bg1", b=0, al="ctr": para(run(t, f' sz="{z}" b="{b}"', f'<a:solidFill><a:schemeClr val="{c}"/></a:solidFill>'), f' algn="{al}"')
    title = lambda t: holder(2, "title", para(t))
    kinds = ["pct5", "pct20", "pct50", "pct75", "ltHorz", "ltVert", "ltDnDiag", "ltUpDiag", "dkHorz", "dkVert", "dkDnDiag", "dkUpDiag", "wdDnDiag", "wdUpDiag", "smGrid", "lgGrid", "cross", "diagCross", "smCheck", "lgCheck", "horzBrick", "diagBrick", "weave", "plaid", "divot", "dotGrid", "solidDmnd", "zigZag", "wave", "trellis", "sphere", "shingle"]
    s1 = [shape(10, (0, 0, 13.333, 7.5), f=pat("wdUpDiag", "accent1", "tx2")), shape(11, (1.5, 2, 10.3, 3.5), "roundRect", "bg1", line, sized("Helios for everyone", 5400, "tx2", 1) + sized("A deck of made-up things", 2400, "tx1"))]
    s2 = [title("Fills with a pattern")] + [shape(10 + i, (.92 + i % 8 * 1.45, 1.9 + i // 8 * 1.3, 1.25, 1), f=pat(k, f"accent{1 + i % 6}"), line=line) for i, k in enumerate(kinds)]
    s3 = [title("How it works")] + [shape(10 + i, (.92 + i * 2.35, 2.3, 2.5, 1.2), "homePlate" if i == 0 else "chevron", f"accent{i + 1}", content=sized(x, 1600)) for i, x in enumerate(["Listen", "Plan", "Build", "Test", "Deliver"])]
    s3 += [shape(20 + i, (.92 + i * 2.35, 3.8, 2.1, 2.6), f=None, body=' wrap="square" anchor="t"', content="".join(para(run(text(rnd, 5), ' sz="1400"'), ' marL="171450" indent="-171450"', '<a:buFont typeface="Arial"/><a:buChar char="•"/>') for _ in range(3))) for i in range(5)]
    s4 = [title("Figures")] + [shape(10 + i, (.92 + i * 3.95, 2.2, 3.6, 3.6), "round2SameRect", f"accent{i + 1}", content=sized(a, 6600, b=1) + sized(b, 1800)) for i, (a, b) in enumerate([("72 %", "of the projects on time"), ("3,201", "customers"), ("×2.4", "growth in two years")])]
    s5 = [title("Results"), impress.frame(5, (.92, 1.9, 5.6, 4.8), "chart", CHART.format("rIdC2")), impress.frame(6, (6.8, 1.9, 5.6, 4.8), "chart", CHART.format("rIdC3"))]
    s6 = [title("Markets"), impress.frame(5, (.92, 1.9, 5.6, 4.8), "chart", CHART.format("rIdC4")), holder(3, None, "".join(para(text(rnd, 9)) for _ in range(4)), 2, (6.8, 1.9, 5.6, 4.8))]
    s7 = [title("Team")] + [x for i, nme in enumerate(["Ana Roy", "Luis Vega", "Marta Sol", "Ivan Peña"]) for x in (impress.picture(10 + i, "rIdP", (1.2 + i * 2.9, 2.1, 2.2, 2.2), '<a:srcRect l="18750" r="18750"/>', "ellipse"), shape(20 + i, (.9 + i * 2.9, 4.5, 2.8, 1.3), f=None, body=' wrap="square" anchor="t"', content=sized(nme, 2000, "tx1", 1) + sized(text(rnd, 3), 1400, "tx1")))]
    s8 = [title("Plans"), impress.table(5, (.92, 1.9, 11.5, 4), [3.5, 2.6, 2.7, 2.7], [["", "Basic", "Standard", "Complete"]] + [[text(rnd, 3)[:-1], *[rnd.choice(["✓", "–"]) for _ in range(3)]] for _ in range(6)] + [["Price", "9 €", "19 €", "39 €"]], height=.5)]
    sl = [slide(s1, 4)] + [slide(x + impress.FOOT, l) for x, l in ((s2, 2), (s3, 2), (s4, 2), (s5, 2), (s6, 3), (s7, 2), (s8, 2))]
    sl.append(slide([holder(2, "ctrTitle", para("Thank you")), holder(3, "subTitle", para("ana@example.com"), 1)], 1, f"<p:bg><p:bgPr>{pat('lgCheck', 'accent2', 'bg2')}<a:effectLst/></p:bgPr></p:bg>"))
    q = ["Q1", "Q2", "Q3", "Q4"]
    v = lambda n: [rnd.randint(20, 100) for _ in range(n)]
    pptx_charts = [chart("col", q, [("Goods", v(4)), ("Services", v(4)), ("Other", v(4))], "Income", stacked="stacked"), chart("line", q, [("2025", v(4)), ("2026", v(4))], "Orders", labels=True), chart("pie", ["North", "South", "East"], [("Share", v(3))], "", "b", True)]
    impress.pptx(path, sl, charts=pptx_charts)


CHART = '<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{}"/>'


def write(d):
    for f, e in ((contract, "docx"), (bill, "docx"), (minutes, "docx"), (thesis, "docx"), (brochure, "docx"), (resume, "docx"), (charts, "docx"), (budget, "xlsx"), (timesheet, "xlsx"), (pitch, "pptx")):
        f(os.path.join(d, f"e-{f.__name__}.{e}"))
