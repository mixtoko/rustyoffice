"""Documents of every day in OOXML: class notes with formulas, catalogue, menu, calendars, payslips,
exam, certificate, a procedure and a company deck with SmartArt. All of it is made up."""
import os
import random

import calc
import impress
from everyday import CHART, NO_BORDERS, box, chart
from impress import INCH, holder, para, run, shape, slide
from large_samples import WORDS
from samples import CAB, OFF, RT, escribir_zip, imagen_en_linea, mfrac, mr, msub, tema
from writer import B, CM, I, TAB, anchored, borders, docx, field, jc, li, p, r, s, sect, shade, styles, tbl, tc, text, tr

DGM = "http://schemas.openxmlformats.org/drawingml/2006/diagram"
DSP = "http://schemas.microsoft.com/office/drawing/2008/diagram"
DRAWN = "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing"
EMU = 12700


# Formulas -----------------------------------------------------------------------------------------
def sup(a, b):
    return f"<m:sSup><m:e>{a}</m:e><m:sup>{b}</m:sup></m:sSup>"


def nary(c, a, b, e, loc="subSup"):
    return f'<m:nary><m:naryPr><m:chr m:val="{c}"/><m:limLoc m:val="{loc}"/></m:naryPr><m:sub>{a}</m:sub><m:sup>{b}</m:sup><m:e>{e}</m:e></m:nary>'


def fenced(e, a="(", b=")"):
    return f'<m:d><m:dPr><m:begChr m:val="{a}"/><m:endChr m:val="{b}"/></m:dPr><m:e>{e}</m:e></m:d>'


def root(e, d=""):
    return f'<m:rad><m:radPr>{"" if d else chr(60) + "m:degHide m:val=" + chr(34) + "1" + chr(34) + "/>"}</m:radPr><m:deg>{d}</m:deg><m:e>{e}</m:e></m:rad>'


def matrix(rows):
    return "<m:m>" + "".join("<m:mr>" + "".join(f"<m:e>{mr(x)}</m:e>" for x in v) + "</m:mr>" for v in rows) + "</m:m>"


def stack(rows):
    return "<m:eqArr>" + "".join(f"<m:e>{x}</m:e>" for x in rows) + "</m:eqArr>"


def func(name, e, under=""):
    f = f"<m:limLow><m:e>{mr(name, True)}</m:e><m:lim>{under}</m:lim></m:limLow>" if under else mr(name, True)
    return f"<m:func><m:fName>{f}</m:fName><m:e>{e}</m:e></m:func>"


def math(e):
    return f"<m:oMath>{e}</m:oMath>"


def shown(e, side="center"):
    return p(f'<m:oMathPara><m:oMathParaPr><m:jc m:val="{side}"/></m:oMathParaPr>{math(e)}</m:oMathPara>')


def notes(path):
    """A class of calculus: formulas in the text and on their own lines, boxed theorems, a table of them."""
    rnd = random.Random(71)
    boxed = lambda c: '<w:pBdr>' + "".join(f'<w:{k} w:val="single" w:sz="8" w:space="6" w:color="{c}"/>' for k in ("top", "left", "bottom", "right")) + f'</w:pBdr>{shade("F3F7FC")}<w:ind w:left="170" w:right="170"/>'
    x2 = sup(mr("x"), mr("2"))
    d = p("Calculus I: limits, derivatives and integrals", s("Title")) + p(r("Week 7", I) + TAB + TAB + r("Ana Roy"), '<w:tabs><w:tab w:val="center" w:pos="4536"/><w:tab w:val="right" w:pos="9072"/></w:tabs>')
    d += p("Limits", s("Heading1")) + p(r("We say that ") + math(func("lim", mr("f(x)"), mr("x→a")) + mr("=L")) + r(" if for every ") + math(mr("ε>0")) + r(" there is a ") + math(mr("δ>0")) + r(" so that ") + math(fenced(mr("f(x)−L"), "|", "|") + mr("<ε")) + r(" whenever ") + math(mr("0<") + fenced(mr("x−a"), "|", "|") + mr("<δ")) + r(". " + text(rnd, 25)))
    d += shown(func("lim", mfrac(mr("sin ", True) + mr("x"), mr("x")), mr("x→0")) + mr("=1,  ") + func("lim", sup(fenced(mr("1+") + mfrac(mr("1"), mr("n"))), mr("n")), mr("n→∞")) + mr("=e"))
    d += p("Derivatives", s("Heading1")) + p(r("Definition. ", B) + r("The derivative of ") + math(mr("f")) + r(" at ") + math(msub(mr("x"), mr("0"))) + r(" is the limit"), boxed("4472C4") + "<w:keepNext/>")
    d += shown(sup(mr("f"), mr("′")) + fenced(msub(mr("x"), mr("0"))) + mr("=") + func("lim", mfrac(mr("f") + fenced(msub(mr("x"), mr("0")) + mr("+h")) + mr("−f") + fenced(msub(mr("x"), mr("0"))), mr("h")), mr("h→0")))
    d += p(text(rnd, 40), jc("both"))
    w = [3024, 3024, 3024]
    deriv = [(sup(mr("x"), mr("n")), mr("n") + sup(mr("x"), mr("n−1")), mfrac(sup(mr("x"), mr("n+1")), mr("n+1"))), (sup(mr("e"), mr("x")), sup(mr("e"), mr("x")), sup(mr("e"), mr("x"))), (func("sin", mr("x")), func("cos", mr("x")), mr("−") + func("cos", mr("x"))),
             (root(mr("x")), mfrac(mr("1"), mr("2") + root(mr("x"))), mfrac(mr("2"), mr("3")) + root(sup(mr("x"), mr("3")))), (func("ln", mr("x")), mfrac(mr("1"), mr("x")), mr("x") + func("ln", mr("x")) + mr("−x"))]
    d += tbl(w, [tr([tc(p(r(h, B), jc("center")), w[0], shade("D9E2F3")) for h in ("Function", "Derivative", "Primitive")], "<w:tblHeader/>")] + [tr([tc(p(math(e), jc("center")), w[0], '<w:vAlign w:val="center"/>') for e in v]) for v in deriv], jc("center") + borders())
    d += p("", '<w:spacing w:after="0"/>') + p("Integrals", s("Heading1")) + p(r("Theorem. ", B) + r("If ") + math(mr("F")) + r(" is a primitive of ") + math(mr("f")) + r(" on ") + math(fenced(mr("a,b"), "[", "]")) + r(", then ") + math(nary("∫", mr("a"), mr("b"), mr("f(x) dx")) + mr("=F(b)−F(a)")) + r("."), boxed("C00000"))
    d += shown(nary("∫", mr("0"), mr("∞"), sup(mr("e"), mr("−") + x2) + mr(" dx")) + mr("=") + mfrac(root(mr("π")), mr("2")))
    d += shown(nary("∑", mr("k=1"), mr("n"), sup(mr("k"), mr("2")), "undOvr") + mr("=") + mfrac(mr("n(n+1)(2n+1)"), mr("6")))
    d += p("Systems and matrices", s("Heading1")) + p(text(rnd, 22))
    d += shown(fenced(stack([mr("2x+3y−z=5"), mr("x−y+4z=0"), mr("5x+2z=−1")]), "{", "") + mr("  ⟹  ") + fenced(matrix([["2", "3", "−1"], ["1", "−1", "4"], ["5", "0", "2"]])) + fenced(matrix([["x"], ["y"], ["z"]])) + mr("=") + fenced(matrix([["5"], ["0"], ["−1"]])))
    d += p("Exercises", s("Heading2"))
    for i, e in enumerate([mfrac(x2 + mr("−1"), mr("x−1")), root(x2 + mr("+1"), mr("3")), sup(fenced(func("sin", mr("3x"))), mr("2")), mfrac(func("ln", mr("x")), x2)]):
        d += li(r("Find the derivative of ") + math(mr("y=") + e) + r(". " + text(rnd, 6 + i)), 2)
    d += p("Remember", s("Heading2")) + "".join(li(text(rnd, 9), 1, i % 2) for i in range(5))
    docx(path, d + sect(refs='<w:footerReference w:type="default" r:id="rId_footer1"/>'), parts={"footer1": p(field("PAGE", "1"), s("Header") + jc("center"))})


# Text documents -----------------------------------------------------------------------------------
def catalogue(path):
    """Products with their photo: a cover with a picture to the edge and tables of three by three."""
    rnd = random.Random(72)
    cm = lambda v: int(v * CM)
    white = lambda t, z, x="": p(r(t, f'<w:color w:val="FFFFFF"/><w:sz w:val="{z}"/>{x}'), '<w:spacing w:after="0"/>')
    d = p(anchored("rIdP", cm(21), cm(13.1), 0, 0, "<wp:wrapNone/>", 1, ("page", "page"), 1) + box(2, cm(12), cm(4.5), cm(0), cm(14.5), white("Spring catalogue", 72, B) + white("2027 collection", 32), "1F9D63", inset=360000, anchor="ctr"))
    d += p(r("Everything for the house and the garden", '<w:sz w:val="28"/>'), '<w:spacing w:before="11400"/>') + p(text(rnd, 45)) + p('<w:r><w:br w:type="page"/></w:r>')
    w = [3024, 3024, 3024]
    for k, name in enumerate(["Kitchen", "Garden", "Lights"]):
        d += p(name, s("Heading1") + '<w:pBdr><w:bottom w:val="single" w:sz="12" w:space="1" w:color="1F9D63"/></w:pBdr>')
        cells = lambda i: [tc(p(imagen_en_linea("rIdP", cm(4.6), cm(2.9), 100 + k * 9 + i * 3 + j, "Photo", "photo"), jc("center") + '<w:spacing w:before="60" w:after="60"/>')
                              + p(r(text(rnd, 2)[:-1], B), '<w:spacing w:after="0"/>') + p(r(text(rnd, 8), '<w:sz w:val="17"/><w:color w:val="595959"/>'), '<w:spacing w:after="40" w:line="240" w:lineRule="auto"/>')
                              + p(r(f"Ref. {rnd.randint(1000, 9999)}", '<w:sz w:val="16"/>') + TAB + r(f"{rnd.randint(5, 90)}.95 €", B + '<w:color w:val="C00000"/><w:sz w:val="26"/>'), '<w:tabs><w:tab w:val="right" w:pos="2700"/></w:tabs><w:spacing w:after="60"/>'), w[j]) for j in range(3)]
        d += tbl(w, [tr(cells(i), "<w:cantSplit/>") for i in range(2 + k % 2)], borders(color="BFBFBF")) + p(text(rnd, 20), '<w:spacing w:before="120"/>')
    foot = p(r("Helios Home") + TAB + TAB + field("PAGE", "2"), s("Header") + shade("E2EFDA"))
    docx(path, d + sect(refs='<w:footerReference w:type="default" r:id="rId_footer1"/>', extra="<w:titlePg/>"), parts={"footer1": foot})


def menu(path):
    """The menu of a restaurant: page border, dotted leaders, two columns and ornaments."""
    rnd = random.Random(73)
    edge = '<w:pgBorders w:offsetFrom="page">' + "".join(f'<w:{k} w:val="thinThickSmallGap" w:sz="24" w:space="24" w:color="7F6000"/>' for k in ("top", "left", "bottom", "right")) + "</w:pgBorders>"
    dish = lambda n, right: p(r(n) + TAB + r(f"{rnd.randint(6, 28)},{rnd.choice(['00', '50'])} €", B), f'<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="{right}"/></w:tabs><w:spacing w:before="60" w:after="0"/>')
    about = lambda n: p(r(text(rnd, n), I + '<w:sz w:val="18"/><w:color w:val="7F7F7F"/>'), '<w:spacing w:after="60" w:line="240" w:lineRule="auto"/>')
    head = lambda t: p(r(t, '<w:smallCaps/><w:color w:val="7F6000"/><w:spacing w:val="30"/><w:sz w:val="32"/>'), jc("center") + '<w:keepNext/><w:spacing w:before="240" w:after="60"/>')
    d = p(r("The Old Mill", '<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:i/><w:sz w:val="80"/>'), jc("center") + '<w:spacing w:after="0"/>') + p(r("· menu of the season ·", '<w:caps/><w:spacing w:val="60"/><w:sz w:val="18"/>'), jc("center"))
    d += p("", '<w:pBdr><w:bottom w:val="double" w:sz="6" w:space="1" w:color="7F6000"/></w:pBdr><w:spacing w:after="60"/>')
    for t in ("Starters", "Fish"):
        d += head(t)
        for _ in range(4):
            d += dish(text(rnd, 4)[:-1], 9072) + about(9)
    d += p("", "").replace("<w:p>", "<w:p><w:pPr><w:spacing w:after=\"0\"/>" + sect(margins=(1134, 1417, 1134, 1417), extra=edge, kind="nextPage") + "</w:pPr>", 1)
    for t in ("Meat", "Desserts", "Wines"):
        d += head(t)
        for _ in range(6):
            d += dish(text(rnd, 3)[:-1], 4111)
        d += about(10)
    d += p("", "").replace("<w:p>", '<w:p><w:pPr><w:spacing w:after="0"/>' + sect(margins=(1134, 1417, 1134, 1417), extra=edge + '<w:cols w:num="2" w:sep="1" w:space="850"/>', kind="continuous") + "</w:pPr>", 1)
    d += p(r("Allergens: ", B) + r("G gluten, L milk, H eggs, P fish, N nuts. " + text(rnd, 12)), jc("center") + borders_of("7F6000") + '<w:spacing w:before="240"/>') + p(r("VAT included. ", I) + r("★ ★ ★", '<w:color w:val="BF9000"/>'), jc("center"))
    docx(path, d + sect(margins=(1134, 1417, 1134, 1417), extra=edge, kind="continuous"), styles("Calibri", 22, 120, 259))


def borders_of(c):
    return "<w:pBdr>" + "".join(f'<w:{k} w:val="dashed" w:sz="6" w:space="4" w:color="{c}"/>' for k in ("top", "left", "bottom", "right")) + "</w:pBdr>"


def calendar(path):
    """A month on a landscape page: rows of an exact height and big numbers."""
    rnd = random.Random(74)
    w = [2040] * 7
    fixed = lambda c, z, x="": r(str(c), f'<w:sz w:val="{z}"/>{x}')
    flat = '<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>'
    d = tbl([7140, 7140], [tr([tc(p(fixed("February", 96, '<w:color w:val="1F3864"/>'), flat), 7140, '<w:vAlign w:val="bottom"/>'), tc(p(fixed("2027", 96, '<w:color w:val="8EAADB"/>'), flat + jc("right")), 7140, '<w:vAlign w:val="bottom"/>')])], NO_BORDERS)
    d += p(fixed("Things to do this month: " + text(rnd, 12), 20, I), '<w:spacing w:after="120"/>')
    rows = [tr([tc(p(fixed(x, 20, B + '<w:color w:val="FFFFFF"/>'), flat + jc("center")), w[0], shade("1F3864")) for x in ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]])]
    for k in range(4):
        days = [k * 7 + j + 1 for j in range(7)]
        rows.append(tr([tc(p(fixed(n, 28, B), flat + jc("right")) + (p(fixed(text(rnd, 4), 16), flat) if rnd.random() < .4 else ""), w[0], shade("EAF1F8") if j > 4 else "") for j, n in enumerate(days)], '<w:cantSplit/><w:trHeight w:val="1440" w:hRule="exact"/>'))
    d += tbl(w, rows, borders(color="8EAADB") + '<w:tblLayout w:type="fixed"/>') + p(r("Notes", B), '<w:spacing w:before="120" w:after="0"/>')
    d += "".join(p(TAB, '<w:tabs><w:tab w:val="right" w:leader="underscore" w:pos="14200"/></w:tabs><w:spacing w:after="0"/>') for _ in range(2))
    docx(path, d + sect(16838, 11906, (850, 1276, 850, 1276), land=True))


def payslip(path):
    """A payslip: a dense form of tables glued to each other, with small letters."""
    f8 = '<w:sz w:val="16"/>'
    flat = '<w:spacing w:after="0" w:line="240" w:lineRule="auto"/>'
    c = lambda t, w, pr="", x="", al="left": tc(p(r(t, f8 + x) if t else "", flat + jc(al)), w, pr)
    thin = borders(sz=6)
    d = p(r("Payslip", B + '<w:sz w:val="28"/>'), jc("center") + flat) + p("", flat)
    d += tbl([4819, 4819], [tr([tc("".join(p(r(a, f8 + B) + r(b, f8), flat) for a, b in v), 4819) for v in ([("Company: ", "Helios Ltd"), ("Address: ", "1 Made-up Street"), ("Tax number: ", "B00000000"), ("Social security: ", "00/0000000/00")], [("Worker: ", "Ana Roy"), ("Tax number: ", "00000000T"), ("Group: ", "Technician"), ("Since: ", "1/3/2019")])])], thin)
    d += p("", flat + '<w:rPr><w:sz w:val="8"/></w:rPr>')
    w = [900, 4600, 1300, 1419, 1419]
    d += tbl(w, [tr([c("Period: 1 December 2026 to 31 December 2026", sum(w[:3]), '<w:gridSpan w:val="3"/>'), c("Total of days: 30", sum(w[3:]), '<w:gridSpan w:val="2"/>', B, "right")]),
                 tr([c(x, w[k], shade("D9D9D9"), B, "center") for k, x in enumerate(["Code", "Concept", "Price", "Earned", "Withheld"])])]
             + [tr([c(x, w[k], '<w:tcBorders><w:top w:val="nil"/><w:bottom w:val="nil"/></w:tcBorders>', "", "left" if k == 1 else "right") for k, x in enumerate(v)]) for v in
                [("001", "Base salary", "1,450.00", "1,450.00", ""), ("012", "Agreement plus", "120.00", "120.00", ""), ("020", "Seniority", "64.50", "64.50", ""), ("150", "Extra pay, share of", "241.67", "241.67", ""), ("", "", "", "", ""), ("900", "Common contingencies, 4.70 %", "1,876.17", "", "88.18"), ("901", "Unemployment, 1.55 %", "1,876.17", "", "29.08"), ("902", "Training, 0.10 %", "1,876.17", "", "1.88"), ("950", "Income tax, 14.20 %", "1,876.17", "", "266.42"), ("", "", "", "", ""), ("", "", "", "", "")]]
             + [tr([c("Totals", sum(w[:3]), '<w:gridSpan w:val="3"/>', B, "right"), c("1,876.17", w[3], "", B, "right"), c("385.56", w[4], "", B, "right")]), tr([c("Net to be paid", sum(w[:3]), '<w:gridSpan w:val="3"/><w:tcBorders><w:left w:val="nil"/><w:bottom w:val="nil"/></w:tcBorders>', B, "right"), c("1,490.61 €", sum(w[3:]), '<w:gridSpan w:val="2"/>' + shade("FFF2CC"), B + '<w:sz w:val="24"/>', "center")])], thin)
    d += p("", flat)
    d += tbl([3212, 3213, 3213], [tr([c("Signature and stamp of the company", 3212), c("Received", 3213), c("Bank account: ES00 0000 0000 00** **** 0000", 3213)], '<w:trHeight w:val="1134" w:hRule="atLeast"/>')], thin)
    d += p(r("Bases of contribution", B + f8), flat + '<w:spacing w:before="120"/>')
    v = [("1. Common contingencies", "1,876.17", "23.60", "442.78"), ("2. Professional contingencies", "1,876.17", "1.50", "28.14"), ("Unemployment", "1,876.17", "5.50", "103.19"), ("Training", "1,876.17", "0.60", "11.26"), ("Guarantee fund", "1,876.17", "0.20", "3.75"), ("3. Tax base", "1,876.17", "", "")]
    w = [4638, 1700, 1600, 1700]
    d += tbl(w, [tr([c(x, w[k], '<w:tcBorders><w:bottom w:val="single" w:sz="6" w:space="0" w:color="auto"/></w:tcBorders>', B, "left" if k == 0 else "right") for k, x in enumerate(["Concept", "Base", "Rate", "Company"])])] + [tr([c(x, w[k], "", "", "left" if k == 0 else "right") for k, x in enumerate(a)]) for a in v], borders(sz=6, sides="top left bottom right"))
    docx(path, d + sect(margins=(1134, 1134, 1134, 1134)))


def exam(path):
    """An exam: name box, points at the right, options with letters, gaps and lines to write on."""
    rnd = random.Random(75)
    w = [5500, 3572]
    d = tbl(w, [tr([tc(p(r("Name and surname:", B)), w[0]), tc(p(r("Date:", B)), w[1])], '<w:trHeight w:val="567"/>'), tr([tc(p(r("Group:", B)), w[0]), tc(p(r("Mark:", B), jc("right")), w[1], '<w:shd w:val="pct10" w:color="auto" w:fill="FFFFFF"/>')], '<w:trHeight w:val="567"/>')], borders("double", 6))
    d += p(r("Natural science, second term", B + '<w:sz w:val="28"/>'), jc("center") + '<w:spacing w:before="240"/>')
    q = '<w:numPr><w:ilvl w:val="{}"/><w:numId w:val="2"/></w:numPr>'
    at = '<w:tabs><w:tab w:val="right" w:pos="9072"/></w:tabs>'
    for i in range(3):
        d += p(r(text(rnd, 12)[:-1] + "?") + TAB + r(f"({i + 1} points)", I), "<w:keepNext/>" + q.format(0) + at)
        d += "".join(p(text(rnd, 5), q.format(1) + '<w:contextualSpacing/>') for _ in range(4))
    d += p(r("Fill in the gaps: ") + r(text(rnd, 5)[:-1] + " ") + r("\u00a0" * 24, '<w:u w:val="single"/>') + r(" " + text(rnd, 6).lower()[:-1] + " ") + r("____________") + r(" and " + text(rnd, 7).lower()), q.format(0))
    d += p("Match each word with its picture.", q.format(0))
    w = [3024] * 3
    d += tbl(w, [tr([tc(p(imagen_en_linea("rIdP", 1260000, 788000, 80 + i, "Photo", "photo"), jc("center")), w[0]) for i in range(3)]), tr([tc(p(r("☐ ", '<w:rFonts w:ascii="Segoe UI Symbol" w:hAnsi="Segoe UI Symbol"/>') + r(rnd.choice(WORDS)), jc("center")), w[0]) for _ in range(3)])], NO_BORDERS)
    d += p(r("Explain in your own words. ") + TAB + r("(3 points)", I), q.format(0) + at)
    d += "".join(p(TAB, '<w:tabs><w:tab w:val="right" w:leader="underscore" w:pos="9072"/></w:tabs><w:spacing w:after="0" w:line="480" w:lineRule="auto"/>') for _ in range(6))
    docx(path, d + sect(refs='<w:headerReference w:type="default" r:id="rId_header1"/>'), parts={"header1": p(r("Exampleton School") + TAB + TAB + r("Page ") + field("PAGE", "1") + r(" of ") + field("NUMPAGES", "2"), s("Header"))})


def certificate(path):
    """Landscape, centred on the page, with a frame, big letters and two signatures."""
    big = lambda t, z, x="", b=0: p(r(t, f'<w:sz w:val="{z}"/>{x}'), jc("center") + f'<w:spacing w:before="{b}" w:after="120"/>')
    font = '<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/>'
    d = p(box(5, 26 * CM, int(17.4 * CM), int(1.85 * CM), int(1.8 * CM), "", "", geo="frame", behind=1, line=' w="38100"><a:solidFill><a:srgbClr val="BF9000"/></a:solidFill>').replace('<a:prstGeom prst="frame"><a:avLst/>', '<a:prstGeom prst="frame"><a:avLst><a:gd name="adj1" fmla="val 2500"/></a:avLst>'), '<w:spacing w:after="0"/>')
    d += big("Certificate of attendance", 72, font + "<w:smallCaps/>") + big("This is to certify that", 28, I, 240) + big("Marta Sol", 88, font + '<w:color w:val="1F3864"/>') + big("has completed the course", 28, I) + big("Spreadsheets for everyone, 20 hours", 40, B)
    d += big("Exampleton, 18 December 2026", 24, "", 360)
    w = [6000, 6000]
    d += tbl(w, [tr([tc(p(x, jc("center")), 6000, f'<w:tcBorders><w:top w:val="{"single" if x else "nil"}" w:sz="8" w:space="0" w:color="auto"/></w:tcBorders>') for x in ("The director", "The teacher")])], jc("center") + '<w:tblCellSpacing w:w="300" w:type="dxa"/>' + NO_BORDERS)
    docx(path, d + sect(16838, 11906, (1984, 1417, 1417, 1417), land=True, extra='<w:vAlign w:val="center"/>'))


# SmartArt -----------------------------------------------------------------------------------------
def tree(items):
    """[(text, parent index)] -> the points and links of a data model."""
    pts = '<dgm:pt modelId="100" type="doc"><dgm:prSet loTypeId="{LO}" loCatId="{CAT}" qsTypeId="urn:microsoft.com/office/officeart/2005/8/quickstyle/simple1" csTypeId="urn:microsoft.com/office/officeart/2005/8/colors/accent1_2"/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></dgm:t></dgm:pt>'
    links, order = "", {}
    for i, (t, up) in enumerate(items):
        k = order[up] = order.get(up, -1) + 1
        pts += f'<dgm:pt modelId="{i + 1}"><dgm:prSet phldrT="[Text]"/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{t}</a:t></a:r></a:p></dgm:t></dgm:pt>'
        pts += "".join(f'<dgm:pt modelId="{b + i}" type="{ty}" cxnId="{400 + i}"><dgm:prSet/><dgm:spPr/><dgm:t><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></dgm:t></dgm:pt>' for b, ty in ((200, "parTrans"), (300, "sibTrans")))
        links += f'<dgm:cxn modelId="{400 + i}" srcId="{100 if up is None else up + 1}" destId="{i + 1}" srcOrd="{k}" destOrd="0" parTransId="{200 + i}" sibTransId="{300 + i}"/>'
    return pts, links


def art(kind, items, w, h):
    """The five parts of a SmartArt of `w` x `h` points, as Office saves them: (data, layout, style, colours, drawing)."""
    lo, cat = {"process": ("process1", "process"), "list": ("vList2", "list"), "org": ("orgChart1", "hierarchy"), "cycle": ("cycle2", "cycle")}[kind]
    pts, links = tree(items)
    data = (f'{CAB}<dgm:dataModel xmlns:dgm="{DGM}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dgm:ptLst>{pts.replace("{LO}", "urn:microsoft.com/office/officeart/2005/8/layout/" + lo).replace("{CAT}", cat)}</dgm:ptLst><dgm:cxnLst>{links}</dgm:cxnLst><dgm:bg/><dgm:whole/>'
            f'<dgm:extLst><a:ext uri="http://schemas.microsoft.com/office/drawing/2008/diagram"><dsp:dataModelExt xmlns:dsp="{DSP}" relId="{{DRAWN}}" minVer="http://schemas.openxmlformats.org/drawingml/2006/diagram"/></a:ext></dgm:extLst></dgm:dataModel>')
    n, out = [0], []

    def sp(t, x, y, w_, h_, geo="roundRect", size=16, rot=0, fill="accent1", more=(), adj=10000):
        n[0] += 1
        q = lambda v: int(round(v * EMU))
        c = lambda v: f'<a:solidFill><a:schemeClr val="{v}"><a:hueOff val="0"/><a:satOff val="0"/><a:lumOff val="0"/><a:alphaOff val="0"/></a:schemeClr></a:solidFill>'
        para_ = lambda x, a, z, col: (f'<a:p><a:pPr marL="{0 if a == "ctr" else 114300}" lvl="{0 if a == "ctr" else 1}" indent="{0 if a == "ctr" else -114300}" algn="{a}" defTabSz="711200"><a:lnSpc><a:spcPct val="90000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:spcAft><a:spcPct val="{35000 if a == "ctr" else 15000}"/></a:spcAft>'
                                     + ("<a:buNone/>" if a == "ctr" else '<a:buChar char="•"/>') + f'</a:pPr><a:r><a:rPr lang="en-US" sz="{z * 100}" kern="1200"/><a:t>{x}</a:t></a:r></a:p>')
        look = f'{c(fill)}<a:ln w="12700" cap="flat" cmpd="sng" algn="ctr">{c("lt1")}<a:prstDash val="solid"/></a:ln><a:effectLst/>' if fill else f'<a:noFill/><a:ln w="12700" cap="flat" cmpd="sng" algn="ctr">{c("accent1")}</a:ln><a:effectLst/>'
        body = "".join([para_(t, "ctr", size, "lt1")] if t and not more else ([para_(t, "ctr", size, "lt1")] if t else []) + [para_(x, "l", max(size - 3, 8), "dk1") for x in more])
        out.append(f'<dsp:sp modelId="{{00000000-0000-0000-0000-{n[0]:012}}}"><dsp:nvSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm{f" rot={chr(34)}{int(rot * 60000)}{chr(34)}" if rot else ""}><a:off x="{q(x)}" y="{q(y)}"/><a:ext cx="{q(w_)}" cy="{q(h_)}"/></a:xfrm>'
                   f'<a:prstGeom prst="{geo}"><a:avLst>{f"<a:gd name={chr(34)}adj{chr(34)} fmla={chr(34)}val {adj}{chr(34)}/>" if geo == "roundRect" else ""}</a:avLst></a:prstGeom>{look}</dsp:spPr>'
                   f'<dsp:style><a:lnRef idx="2"><a:scrgbClr r="0" g="0" b="0"/></a:lnRef><a:fillRef idx="1"><a:scrgbClr r="0" g="0" b="0"/></a:fillRef><a:effectRef idx="0"><a:scrgbClr r="0" g="0" b="0"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="{"lt1" if fill == "accent1" else "tx1"}"/></a:fontRef></dsp:style>'
                   + (f'<dsp:txBody><a:bodyPr spcFirstLastPara="0" vert="horz" wrap="square" lIns="60960" tIns="60960" rIns="60960" bIns="60960" numCol="1" spcCol="1270" anchor="{"t" if more else "ctr"}" anchorCtr="0"><a:noAutofit/></a:bodyPr><a:lstStyle/>{body}</dsp:txBody><dsp:txXfrm><a:off x="{q(x + 2)}" y="{q(y + 2)}"/><a:ext cx="{q(w_ - 4)}" cy="{q(h_ - 4)}"/></dsp:txXfrm>' if body else "") + "</dsp:sp>")

    top = [i for i, x in enumerate(items) if x[1] is None]
    under = lambda i: [k for k, x in enumerate(items) if x[1] == i]
    if kind == "process":
        k = len(top)
        bw = w / (k + .4 * (k - 1))
        bh = min(h, bw * .6)
        for j, i in enumerate(top):
            sp(items[i][0], j * bw * 1.4, (h - bh) / 2, bw, bh, size=max(10, int(bw / 7)))
            if j < k - 1:
                sp("", (j * 1.4 + 1.1) * bw, h / 2 - bw * .125, bw * .21, bw * .25, "rightArrow", fill="accent2")
    elif kind == "list":
        lines = sum(1.6 + 1.25 * len(under(i)) for i in top)
        u, y = h / lines, 0
        for i in top:
            sp(items[i][0], 0, y, w, u * 1.3, size=max(9, int(u * .62)), adj=16667)
            y += u * 1.4
            if under(i):
                sp("", 0, y, w, u * 1.2 * len(under(i)), "rect", int(u * .62), fill="lt1", more=[items[k][0] for k in under(i)])
                y += u * 1.25 * len(under(i))
            y += u * .2
    elif kind == "org":
        boss, rest = top[0], under(top[0])
        bw = min(w / len(rest) * .85, 130)
        bh, gap = bw / 2, w / len(rest)
        rows = 2 + max(len(under(i)) for i in rest)
        step = (h - bh) / (rows - 1)
        sp(items[boss][0], (w - bw) / 2, 0, bw, bh, "rect", int(bw / 9))
        for j, i in enumerate(rest):
            x = gap * j + (gap - bw) / 2
            sp("", min(x + bw / 2, w / 2), bh, abs(x + bw / 2 - w / 2) or .1, .1, "line", fill="")
            sp("", x + bw / 2, bh, .1, step - bh, "line", fill="")
            sp(items[i][0], x, step, bw, bh, "rect", int(bw / 9))
            for m, a in enumerate(under(i)):
                sp(items[a][0], x + bw * .12, step * (m + 2), bw * .95, bh, "rect", int(bw / 9))
    else:
        from math import cos, pi, sin
        k = len(top)
        dd = min(w, h) * .3
        rr = (min(w, h) - dd) / 2
        for j, i in enumerate(top):
            a = -pi / 2 + 2 * pi * j / k
            sp(items[i][0], w / 2 + rr * cos(a) - dd / 2, h / 2 + rr * sin(a) - dd / 2, dd, dd, "ellipse", int(dd / 7))
            b = a + pi / k
            sp("", w / 2 + rr * cos(b) - dd * .13, h / 2 + rr * sin(b) - dd * .16, dd * .26, dd * .32, "rightArrow", rot=(b + pi / 2) * 180 / pi % 360, fill="accent2")
    drawing = (f'{CAB}<dsp:drawing xmlns:dgm="{DGM}" xmlns:dsp="{DSP}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>{"".join(out)}</dsp:spTree></dsp:drawing>')
    ns = f'xmlns:dgm="{DGM}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"'
    return [data, f'{CAB}<dgm:layoutDef {ns} uniqueId="urn:microsoft.com/office/officeart/2005/8/layout/{lo}"><dgm:title val=""/><dgm:desc val=""/><dgm:catLst><dgm:cat type="{cat}" pri="1000"/></dgm:catLst><dgm:layoutNode name="root"><dgm:varLst/><dgm:alg type="composite"/><dgm:shape><dgm:adjLst/></dgm:shape><dgm:presOf/><dgm:constrLst/><dgm:ruleLst/></dgm:layoutNode></dgm:layoutDef>',
            f'{CAB}<dgm:styleDef {ns} uniqueId="urn:microsoft.com/office/officeart/2005/8/quickstyle/simple1"><dgm:title val=""/><dgm:desc val=""/><dgm:catLst><dgm:cat type="simple" pri="10100"/></dgm:catLst><dgm:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></dgm:scene3d></dgm:styleDef>',
            f'{CAB}<dgm:colorsDef {ns} uniqueId="urn:microsoft.com/office/officeart/2005/8/colors/accent1_2"><dgm:title val=""/><dgm:desc val=""/><dgm:catLst><dgm:cat type="accent1" pri="11200"/></dgm:catLst></dgm:colorsDef>', drawing]


KINDS = ["Data", "Layout", "QuickStyle", "Colors", "Drawing"]


def with_art(path, arts, folder, owner):
    """Adds the SmartArts to a package already written; owner: [the part each one is in]."""
    import zipfile
    with zipfile.ZipFile(path) as z:
        parts = [(i.filename, z.read(i).decode() if i.filename.endswith((".xml", ".rels")) else z.read(i)) for i in z.infolist()]
    types, more, links = "", [], {}
    for k, v in enumerate(arts, 1):
        for name, x in zip(KINDS, v):
            f = f"{folder}/diagrams/{name[0].lower() + name[1:]}{k}.xml"
            ct = "application/vnd.ms-office.drawingml.diagramDrawing+xml" if name == "Drawing" else f"{OFF}.drawingml.diagram{'Style' if name == 'QuickStyle' else name}+xml"
            types += f'<Override PartName="/{f}" ContentType="{ct}"/>'
            more.append((f, x.replace("{DRAWN}", f"rIdA{k}4")))
        up = "" if folder == "word" else "../"
        links.setdefault(owner[k - 1], []).extend(f'<Relationship Id="rIdA{k}{i}" Type="{DRAWN if n == "Drawing" else RT + "/diagram" + n}" Target="{up}diagrams/{n[0].lower() + n[1:]}{k}.xml"/>' for i, n in enumerate(KINDS))
    if folder != "ppt":  # The decks have a theme of their own.
        types += f'<Override PartName="/{folder}/theme/theme1.xml" ContentType="{OFF}.theme+xml"/>'
        more.append((f"{folder}/theme/theme1.xml", tema()))
        links[{"word": "word/document.xml", "xl": "xl/workbook.xml"}[folder]] = links.get("word/document.xml", []) + [f'<Relationship Id="rIdTh" Type="{RT}/theme" Target="theme/theme1.xml"/>']
    out = []
    for n, x in parts:
        if n == "[Content_Types].xml":
            x = x.replace("</Types>", types + "</Types>")
        for o, v in links.items():
            if n == f"{os.path.dirname(o)}/_rels/{os.path.basename(o)}.rels":
                x = x.replace("</Relationships>", "".join(v) + "</Relationships>")
        out.append((n, x))
    escribir_zip(path, out + more)


def ids(k):
    return f'<dgm:relIds xmlns:dgm="{DGM}" xmlns:r="{RT}" r:dm="rIdA{k}0" r:lo="rIdA{k}1" r:qs="rIdA{k}2" r:cs="rIdA{k}3"/>'


STEPS = [("Order", None), ("Check", None), ("Prepare", None), ("Deliver", None)]
AREAS = [("Sales", None), ("Shops in the city", 0), ("Orders by post", 0), ("Service", None), ("Repairs", 3), ("Warranty", 3)]
BOARD = [("Ana Roy, director", None), ("Luis Vega, sales", 0), ("Marta Sol, works", 0), ("Ivan Peña, finance", 0), ("Shops", 1), ("Web", 1), ("Workshop", 2), ("Payroll", 3)]
WHEEL = [("Plan", None), ("Do", None), ("Check", None), ("Act", None)]


def procedure(path):
    """A quality procedure: SmartArt in the text, a group of shapes and numbered steps."""
    rnd = random.Random(76)
    inline = lambda k, w, h: p(f'<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w * EMU}" cy="{h * EMU}"/><wp:docPr id="{90 + k}" name="Diagram {k}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{DGM}">{ids(k)}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')
    d = p("Procedure for orders", s("Title")) + p("Summary", s("Heading1")) + p(text(rnd, 40)) + inline(1, 430, 110) + p(r("Figure 1. Steps of an order", I), jc("center"))
    d += p("Who does what", s("Heading1")) + p(text(rnd, 25)) + inline(2, 430, 230)
    d += p("Steps", s("Heading1")) + "".join(li(text(rnd, 14), 2, i % 3 == 2) for i in range(7)) + p("Areas", s("Heading1")) + inline(3, 400, 190) + p(text(rnd, 30))
    docx(path, d + sect())
    with_art(path, [art("process", STEPS, 430, 110), art("org", BOARD, 430, 230), art("list", AREAS, 400, 190)], "word", ["word/document.xml"] * 3)


def company(path):
    """The deck of a company: SmartArt, icons in groups, a timeline, a map of figures and pictures with frames."""
    rnd = random.Random(77)
    title = lambda t: holder(2, "title", para(t))
    sized = lambda t, z, c="bg1", b=0, al="ctr": para(run(t, f' sz="{z}" b="{b}"', f'<a:solidFill><a:schemeClr val="{c}"/></a:solidFill>'), f' algn="{al}"')
    dia = lambda k, b: impress.frame(5 + k, b, "diagram", ids(k))
    line = lambda n, b, c="tx1", w=2: f'<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="{n}" name="Line {n}"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{impress.xfrm(*b)}<a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="{int(w * 12700)}"><a:solidFill><a:schemeClr val="{c}"/></a:solidFill></a:ln></p:spPr></p:cxnSp>'
    s1 = [impress.picture(4, "rIdP", (0, 0, 13.333, 7.5), '<a:srcRect t="10000" b="0"/>'), shape(5, (0, 4.6, 13.333, 2.9), f='<a:solidFill><a:schemeClr val="tx2"><a:alpha val="70000"/></a:schemeClr></a:solidFill>'), shape(6, (.9, 4.9, 11, 1.2), f=None, content=sized("Helios, a company of made-up things", 4400, b=1, al="l")), shape(7, (.9, 6, 11, .7), f=None, content=sized("Presentation for customers, December 2026", 2000, al="l"))]
    s2 = [title("Contents")] + [x for i, t in enumerate(["Who we are", "What we do", "How we work", "Our figures", "Contact"]) for x in (shape(10 + i, (.92, 2 + i * .95, .75, .75), "ellipse", f"accent{i + 1}", content=sized(str(i + 1), 2000, b=1)), shape(20 + i, (1.9, 2 + i * .95, 8, .75), f=None, content=sized(t, 2400, "tx1", al="l")))]
    s3 = [title("Who we are"), dia(1, (.92, 1.9, 11.5, 4.8))]
    s4 = [title("How we work"), dia(2, (.92, 1.9, 11.5, 2.2)), dia(3, (3.4, 4.2, 6.5, 3))]
    s5 = [title("What we do"), dia(4, (.92, 1.9, 5.6, 4.8)), impress.picture(12, "rIdP", (6.9, 2, 5.4, 3.4)).replace("</p:spPr>", '<a:ln w="76200"><a:solidFill><a:schemeClr val="bg1"/></a:solidFill></a:ln><a:effectLst><a:outerShdw blurRad="101600" dist="50800" dir="2700000" algn="tl"><a:srgbClr val="000000"><a:alpha val="45000"/></a:srgbClr></a:outerShdw></a:effectLst></p:spPr>'), shape(13, (6.9, 5.6, 5.4, .6), f=None, content=sized("Our workshop in Exampleton", 1400, "tx1"))]
    s6 = [title("Our story"), line(9, (.92, 4.2, 11.5, 0), "accent1", 4)]
    for i, (y, t) in enumerate([("2009", "Two friends and a garage"), ("2014", "First shop"), ("2018", "One hundred workers"), ("2022", "Abroad"), ("2026", "A new head office")]):
        x = 1.2 + i * 2.35
        s6 += [shape(20 + i, (x + .75, 4, .4, .4), "ellipse", "bg1", '<a:ln w="38100"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:ln>'), shape(30 + i, (x, 3.2 if i % 2 else 4.6, 1.9, .5), f=None, content=sized(y, 2400, "accent1", 1)), shape(40 + i, (x, 2.3 if i % 2 else 5.1, 1.9, .9), f=None, body=' wrap="square" anchor="b"' if i % 2 else ' wrap="square" anchor="t"', content=sized(t, 1400, "tx1"))]
    g = lambda n, x, c, a, b: (f'<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{n}" name="Group {n}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr>{impress.xfrm(x, 2.2, 3.6, 3.8).replace("</a:xfrm>", f"<a:chOff x={chr(34)}0{chr(34)} y={chr(34)}0{chr(34)}/><a:chExt cx={chr(34)}{4 * INCH}{chr(34)} cy={chr(34)}{4 * INCH}{chr(34)}/></a:xfrm>")}</p:grpSpPr>'
                              + shape(n + 1, (0, .8, 4, 3.2), "round2SameRect", "bg2") + shape(n + 2, (1.2, 0, 1.6, 1.6), "ellipse", c) + shape(n + 3, (1.55, .35, .9, .9), {"accent1": "sun", "accent2": "cube", "accent3": "can"}[c], "bg1", '<a:ln w="9525"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln>') + shape(n + 4, (.2, 1.8, 3.6, .7), f=None, content=sized(a, 2800, "tx1", 1)) + shape(n + 5, (.2, 2.5, 3.6, 1.2), f=None, content=sized(b, 1400, "tx1"), body=' wrap="square" anchor="t"') + "</p:grpSp>")
    s7 = [title("Our figures"), g(100, .92, "accent1", "4.2 M€", text(rnd, 9)), g(110, 4.87, "accent2", "120 towns", text(rnd, 9)), g(120, 8.82, "accent3", "98 %", text(rnd, 9))]
    s8 = [shape(5, (1.5, 1.2, 10.3, 3.6), f=None, body=' wrap="square" anchor="ctr"', content=para(run("“We asked for a chair and got a whole garden.”", ' sz="4000" i="1"', '<a:solidFill><a:schemeClr val="tx2"/></a:solidFill>'), ' algn="ctr"') + sized("A happy customer", 1800, "accent1")), line(6, (5.6, 5, 2.1, 0), "accent1", 3)]
    q = ["Q1", "Q2", "Q3", "Q4"]
    v = lambda n: [rnd.randint(20, 100) for _ in range(n)]
    s9 = [title("Sales and markets"), impress.frame(5, (.92, 1.9, 7.2, 4.8), "chart", CHART.format("rIdC2")), impress.frame(6, (8.3, 1.9, 4.1, 4.8), "chart", CHART.format("rIdC3"))]
    sl = [slide(s1, 4)] + [slide(x + impress.FOOT, 2) for x in (s2, s3, s4, s5, s6, s7)] + [slide(s8, 4), slide(s9 + impress.FOOT, 2)]
    impress.pptx(path, sl, charts=[chart("bar", q, [("2025", v(4)), ("2026", v(4))], "Orders by quarter", labels=True), chart("doughnut", ["North", "South", "East", "West"], [("Share", v(4))], "Markets", "r", True)])
    # The relationships of the SmartArts are in the slides that have them.
    pt = lambda x: x * 72
    with_art(path, [art("org", BOARD, pt(11.5), pt(4.8)), art("process", STEPS, pt(11.5), pt(2.2)), art("cycle", WHEEL, pt(6.5), pt(3)), art("list", AREAS, pt(5.6), pt(4.8))], "ppt", [f"ppt/slides/slide{i}.xml" for i in (3, 4, 4, 5)])


# Workbooks ----------------------------------------------------------------------------------------
def year(path):
    """The twelve months of a year on a page, with their dates worked out and the weekends coloured."""
    import datetime
    st = calc.Styles()
    top, head = st(bold=1, size=28, color="1F3864", align='horizontal="center" vertical="center"'), st(bold=1, color="FFFFFF", fill="1F3864", align='horizontal="center"')
    wd, day = st(bold=1, size=9, color="7F7F7F", align='horizontal="center"', border="<left/><right/><top/><bottom style=\"thin\"><color rgb=\"FFBFBFBF\"/></bottom><diagonal/>"), st("d", size=10, align='horizontal="center"')
    st.dxfs += ['<dxf><font><color rgb="FFC00000"/></font><fill><patternFill><bgColor rgb="FFFBE5D6"/></patternFill></fill></dxf>', '<dxf><font><color rgb="FFFFFFFF"/></font></dxf>']
    rows, merges = {1: {0: (2027, top)}}, ["A1:W1"]
    for m in range(12):
        c0, r0 = m % 3 * 8, 3 + m // 3 * 9
        first = datetime.date(2027, m + 1, 1)
        rows.setdefault(r0, {})[c0] = ((f"DATE($A$1,{m + 1},1)", (first - datetime.date(1899, 12, 30)).days), st("mmmm", bold=1, color="FFFFFF", fill="1F3864", align='horizontal="center"'))
        merges.append(f"{calc.columna(c0)}{r0}:{calc.columna(c0 + 6)}{r0}")
        for j, x in enumerate(["M", "T", "W", "T", "F", "S", "S"]):
            rows.setdefault(r0 + 1, {})[c0 + j] = (x, wd)
        start = first - datetime.timedelta(first.weekday())
        for k in range(42):
            q = start + datetime.timedelta(k)
            a = f"{calc.columna(c0)}{r0}"
            rows.setdefault(r0 + 2 + k // 7, {})[c0 + k % 7] = ((f"{a}-WEEKDAY({a},2)+{k + 1}", (q - datetime.date(1899, 12, 30)).days), day)
    cf = "".join(f'<conditionalFormatting sqref="{calc.columna(c)}{r0 + 2}:{calc.columna(c + 6)}{r0 + 7}"><cfRule type="expression" dxfId="1" priority="{1 + 2 * (i * 3 + c // 8)}" stopIfTrue="1"><formula>MONTH({calc.columna(c)}{r0 + 2})&lt;&gt;MONTH(${calc.columna(c)}${r0})</formula></cfRule><cfRule type="expression" dxfId="0" priority="{2 + 2 * (i * 3 + c // 8)}"><formula>WEEKDAY({calc.columna(c)}{r0 + 2},2)&gt;5</formula></cfRule></conditionalFormatting>' for i, r0 in enumerate((3, 12, 21, 30)) for c in (0, 8, 16))
    cols = "".join(calc.col(c * 8 + 1, c * 8 + 7, 4.3) + (calc.col(c * 8 + 8, c * 8 + 8, 2) if c < 2 else "") for c in range(3))
    x = calc.sheet(rows, cols, {1: ' ht="42" customHeight="1"'}, calc.merge(*merges) + cf + '<printOptions horizontalCentered="1"/>' + calc.MARGINS + '<pageSetup paperSize="9" orientation="portrait" fitToHeight="1"/>', views='<sheetViews><sheetView showGridLines="0" workbookViewId="0"/></sheetViews>', props='<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr>')
    calc.book(path, st, [("2027", x, "")])


def payroll(path):
    """The payroll of a month and the slip of one worker, which looks up the list; a group of shapes and a SmartArt."""
    rnd = random.Random(78)
    st = calc.Styles()
    head = st(bold=1, color="FFFFFF", fill="375623", border="thin", align='horizontal="center" vertical="center" wrapText="1"')
    txt, eur, pct, tot = st(border="hair"), st("#,##0.00 €", border="hair"), st("0.0%", border="hair"), st("#,##0.00 €", bold=1, border="<left/><right/><top style=\"thin\"><color auto=\"1\"/></top><bottom style=\"double\"><color auto=\"1\"/></bottom><diagonal/>")
    rows = {1: {0: ("Payroll of December 2026", st(bold=1, size=16, color="375623"))}, 3: {i: (x, head) for i, x in enumerate(["No.", "Name", "Post", "Base", "Plus", "Hours over", "Gross", "Tax", "Withheld", "Net"])}}
    names = ["Ana Roy", "Luis Vega", "Marta Sol", "Ivan Peña", "Eva Marín", "Pau Riba", "Nora Gil", "Hugo Paz", "Lola Rey", "Iker Sanz", "Olga Vila", "Raúl Mora"]
    total = 0
    for i, n in enumerate(names):
        k, b, a, h, t = i + 4, rnd.randint(1200, 2600), rnd.randint(0, 5) * 50, rnd.randint(0, 9), rnd.randint(8, 24) / 100
        g = b + a + h * 14.5
        total += g
        rows[k] = {0: (i + 1, st("000", border="hair", align='horizontal="center"')), 1: (n, txt), 2: (rnd.choice(["Technician", "Clerk", "Manager"]), txt), 3: (b, eur), 4: (a, eur), 5: (h, txt), 6: ((f"D{k}+E{k}+F{k}*14.5", g), eur), 7: (t, pct), 8: ((f"ROUND(G{k}*(H{k}+6.35%),2)", round(g * (t + .0635), 2)), eur), 9: ((f"G{k}-I{k}", g - round(g * (t + .0635), 2)), eur)}
    e = len(names) + 3
    val = lambda c: sum(rows[k][c][0][1] if isinstance(rows[k][c][0], tuple) else rows[k][c][0] for k in range(4, e + 1))
    rows[e + 1] = {1: ("Total", st(bold=1))} | {c: ((f"SUM({calc.columna(c)}4:{calc.columna(c)}{e})", val(c)), tot) for c in (3, 4, 6, 8, 9)}
    grp = ('<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="9" name="Group"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="900000"/><a:chOff x="0" y="0"/><a:chExt cx="3000000" cy="900000"/></a:xfrm></xdr:grpSpPr>'
           + "".join(f'<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{10 + i}" name="Shape {i}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="{i * 1000000}" y="{i * 150000}"/><a:ext cx="950000" cy="600000"/></a:xfrm><a:prstGeom prst="{g}"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{c}"/></a:solidFill></xdr:spPr><xdr:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="en-US" sz="1100"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>{t}</a:t></a:r></a:p></xdr:txBody></xdr:sp>'
                     for i, (g, c, t) in enumerate([("roundRect", "375623", "Made"), ("rightArrow", "548235", "Checked"), ("ellipse", "A9D18E", "Paid")])) + '</xdr:grpSp>')
    dia = f'<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="20" name="Diagram"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="{DGM}">{ids(1)}</a:graphicData></a:graphic></xdr:graphicFrame>'
    cols = calc.col(1, 1, 6) + calc.col(2, 3, 14) + calc.col(4, 5, 11) + calc.col(6, 6, 8) + calc.col(7, 7, 12) + calc.col(8, 8, 8) + calc.col(9, 10, 12)
    x = calc.sheet(rows, cols, {3: ' ht="32" customHeight="1"'}, calc.MARGINS + '<pageSetup paperSize="9" orientation="landscape" fitToHeight="0"/><drawing r:id="rIdD"/>', props='<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr>')
    line = st(border='<left/><right/><top/><bottom style="dotted"><color auto="1"/></bottom><diagonal/>')
    slip = {1: {0: ("Payslip", st(bold=1, size=18, fill="E2EFDA", align='horizontal="center"'))}, 2: {0: ("Worker number", st(bold=1)), 2: (3, st(border="medium", align='horizontal="center"', fill="FFF2CC"))}}
    r4 = rows[6]
    for i, (n, c, f) in enumerate([("Name", 1, None), ("Post", 2, None), ("Base salary", 3, 1), ("Plus", 4, 1), ("Gross", 6, 1), ("Withheld", 8, 1), ("Net to be paid", 9, 1)]):
        v = r4[c][0][1] if isinstance(r4[c][0], tuple) else r4[c][0]
        slip[4 + i] = {0: (n, line), 1: (None, line), 2: ((f"VLOOKUP($C$2,Payroll!$A$4:$J${e},{c + 1},FALSE)", v), st("#,##0.00 €" if f else None, border='<left/><right/><top/><bottom style="dotted"><color auto="1"/></bottom><diagonal/>', align='horizontal="right"', bold=int(i == 6)))}
    y = calc.sheet(slip, calc.col(1, 2, 14) + calc.col(3, 3, 22), {}, calc.merge("A1:C1") + calc.MARGINS + calc.A4)
    draw = calc.drawing([((1, e + 2, 4, e + 7), grp), ((5, e + 2, 10, e + 9), dia)])
    calc.book(path, st, [("Payroll", x, ""), ("Slip", y, "")], drawing=(draw, [("rIdP", "image", "../media/image1.png")]))
    with_art(path, [art("process", STEPS, 330, 105)], "xl", ["xl/drawings/drawing1.xml"])


def write(d):
    for f, e in ((notes, "docx"), (catalogue, "docx"), (menu, "docx"), (calendar, "docx"), (payslip, "docx"), (exam, "docx"), (certificate, "docx"), (procedure, "docx"), (company, "pptx"), (year, "xlsx"), (payroll, "xlsx")):
        f(os.path.join(d, f"d-{f.__name__}.{e}"))
