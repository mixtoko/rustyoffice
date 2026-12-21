"""Workbooks in XLSX: formats, invoices, conditional formatting, printing, tables and overflow."""
import os
import random

from large_samples import WORDS
from samples import CAB, OFF, RT, columna, escribir_zip, escape, grafico_columnas, rels, tipos
from writer import IMAGE

SML = OFF + ".spreadsheetml"
NS = f'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RT}"'


class Styles:
    """Collects cell formats as they are used."""

    def __init__(self):
        self.fonts = ['<font><sz val="11"/><name val="Calibri"/><family val="2"/></font>']
        self.fills = ['<fill><patternFill patternType="none"/></fill>', '<fill><patternFill patternType="gray125"/></fill>']
        self.borders = ["<border><left/><right/><top/><bottom/><diagonal/></border>"]
        self.numbers, self.xfs, self.dxfs = [], ['<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'], []

    @staticmethod
    def index(v, x):
        if x not in v:
            v.append(x)
        return v.index(x)

    def __call__(self, num=None, bold=0, italic=0, size=11, color=None, font="Calibri", fill=None, border=None, align="", under="", strike=0):
        f = self.index(self.fonts, "<font>" + "<b/>" * bold + "<i/>" * italic + "<strike/>" * strike + (f'<u val="{under}"/>' if under else "") + f'<sz val="{size}"/>'
                       + (f'<color rgb="FF{color}"/>' if color else "") + f'<name val="{font}"/><family val="2"/></font>')
        fi = self.index(self.fills, fill if fill and fill.startswith("<") else f'<fill><patternFill patternType="solid"><fgColor rgb="FF{fill}"/><bgColor indexed="64"/></patternFill></fill>') if fill else 0
        if isinstance(border, str) and not border.startswith("<"):
            border = "".join(f'<{x} style="{border}"><color auto="1"/></{x}>' for x in ("left", "right", "top", "bottom")) + "<diagonal/>"
        b = self.index(self.borders, f"<border>{border}</border>") if border else 0
        n = 0 if num is None else num if isinstance(num, int) else 164 + self.index(self.numbers, num)
        return self.index(self.xfs, f'<xf numFmtId="{n}" fontId="{f}" fillId="{fi}" borderId="{b}" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">' + (f"<alignment {align}/>" if align else "") + "</xf>")

    def xml(self):
        part = lambda n, v: f'<{n} count="{len(v)}">{"".join(v)}</{n}>' if v else ""
        return (f'{CAB}<styleSheet {NS}>' + part("numFmts", [f'<numFmt numFmtId="{164 + i}" formatCode="{escape(x, {chr(34): "&quot;"})}"/>' for i, x in enumerate(self.numbers)])
                + part("fonts", self.fonts) + part("fills", self.fills) + part("borders", self.borders) + '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
                + part("cellXfs", self.xfs) + '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>' + part("dxfs", self.dxfs) + '</styleSheet>')


def cell(c, row, v, st=0):
    a = f'r="{columna(c)}{row}"' + (f' s="{st}"' if st else "")
    if v is None:
        return f"<c {a}/>"
    if isinstance(v, tuple):  # (formula, value)
        t = ' t="str"' if isinstance(v[1], str) else ""
        return f"<c {a}{t}><f>{escape(v[0])}</f><v>{escape(str(v[1]))}</v></c>"
    if isinstance(v, bool):
        return f'<c {a} t="b"><v>{int(v)}</v></c>'
    if isinstance(v, str):
        return f'<c {a} t="inlineStr"><is><t xml:space="preserve">{escape(v)}</t></is></c>'
    return f"<c {a}><v>{v}</v></c>"


def sheet(rows, cols="", heights=None, after="", before="", views="", props="", fmt='<sheetFormatPr defaultRowHeight="15"/>'):
    """rows: {row: {column: value or (value, style)}}; a formula is the value (formula, result)."""
    heights = heights or {}
    d = "".join(f'<row r="{r}"{heights.get(r, "")}>' + "".join(cell(c, r, *(x if isinstance(x, tuple) else (x,))) for c, x in sorted(rows.get(r, {}).items())) + "</row>"
                for r in sorted(set(rows) | set(heights)))
    return f'{CAB}<worksheet {NS}>{props}{views}{fmt}{cols and f"<cols>{cols}</cols>"}<sheetData>{d}</sheetData>{before}{after}</worksheet>'


def col(a, b, w, extra=""):
    return f'<col min="{a}" max="{b}" width="{w}" customWidth="1"{extra}/>'


def merge(*v):
    return f'<mergeCells count="{len(v)}">' + "".join(f'<mergeCell ref="{x}"/>' for x in v) + "</mergeCells>"


MARGINS = '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>'
A4 = '<pageSetup paperSize="9" orientation="portrait"/>'


def book(path, st, sheets, names="", drawing=None, extra=None):
    """sheets: [(name, xml, attributes)]; drawing: (xml, relations) for the first sheet; extra: more parts of the first sheet."""
    ct = [("xl/workbook.xml", SML + ".sheet.main+xml"), ("xl/styles.xml", SML + ".styles+xml")]
    z, first = [], []
    if drawing:
        ct += [("xl/drawings/drawing1.xml", OFF + ".drawing+xml")]
        first.append(("rIdD", "drawing", "../drawings/drawing1.xml"))
        z += [("xl/drawings/drawing1.xml", drawing[0]), ("xl/drawings/_rels/drawing1.xml.rels", rels(drawing[1])), ("xl/media/image1.png", IMAGE)]
    for rel, name, xml, t in extra or []:
        ct.append((name, t))
        first.append((rel[0], rel[1], "../" + name[3:]))
        z.append((name, xml))
    for i, (_, x, _) in enumerate(sheets):
        ct.append((f"xl/worksheets/sheet{i + 1}.xml", SML + ".worksheet+xml"))
        z.append((f"xl/worksheets/sheet{i + 1}.xml", x))
    if first:
        z.append(("xl/worksheets/_rels/sheet1.xml.rels", rels(first)))
    escribir_zip(path, [("[Content_Types].xml", tipos([("png", "image/png")], ct)), ("_rels/.rels", rels([("rId1", "officeDocument", "xl/workbook.xml")])),
                        ("xl/workbook.xml", f'{CAB}<workbook {NS}><sheets>' + "".join(f'<sheet name="{escape(n)}" sheetId="{i + 1}" r:id="rId{i + 1}"{a}/>' for i, (n, _, a) in enumerate(sheets))
                         + f'</sheets>{names and f"<definedNames>{names}</definedNames>"}</workbook>'),
                        ("xl/_rels/workbook.xml.rels", rels([(f"rId{i + 1}", "worksheet", f"worksheets/sheet{i + 1}.xml") for i in range(len(sheets))] + [("rIdS", "styles", "styles.xml")])),
                        ("xl/styles.xml", st.xml()), *z])


def drawing(anchors):
    return (f'{CAB}<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{RT}">'
            + "".join(f'<xdr:twoCellAnchor><xdr:from><xdr:col>{a}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{b}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{c}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{d}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{x}<xdr:clientData/></xdr:twoCellAnchor>'
                      for (a, b, c, d), x in anchors) + "</xdr:wsDr>")


def picture(rid, n=2):
    return (f'<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{n}" name="Picture"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>'
            '<xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1" cy="1"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>')


def chart(rid, n=3):
    return (f'<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{n}" name="Chart"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm>'
            f'<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{rid}"/></a:graphicData></a:graphic></xdr:graphicFrame>')


def formats(path):
    s = Styles()
    codes = [("General", [1234.5678, -0.000012, 123456789012, 0.1, 1e25]), ("0", [2.5, -3.49, 0]), ("#,##0.00", [1234567.891, -5, 0]), ("0%", [0.256, 1.5]), ("0.00%", [0.1234]), ("0.00E+00", [123456, 0.00012]),
             ("# ?/?", [1.25, 0.333]), ("# ??/??", [3.14159]), ("#,##0 €;[Red]-#,##0 €", [1500, -1500]), ('_-* #,##0.00 €_-;-* #,##0.00 €_-;_-* "-"?? €_-;_-@_-', [1500.5, -20, 0]),
             ('_($* #,##0.00_);_($* (#,##0.00);_($* "-"??_);_(@_)', [1500.5, -20, 0]), ("dd/mm/yyyy", [46357]), ("d-mmm-yy", [46357]), ("dddd, d mmmm yyyy", [46357]), ("[$-C0A]d mmmm yyyy", [46357]), ("yyyy-mm-dd hh:mm", [46357.6]),
             ("h:mm AM/PM", [0.75]), ("[h]:mm:ss", [1.5]), ("mm:ss.0", [0.01]), ('0.0,"k"', [12345]), ('[>=1000]#,##0;[Blue]0.0', [2000, 3.25]), ('"No. "000', [7]), ("@", ["text 1"]), ('[Green]"up";[Red]"down";"same"', [1, -1, 0]), ("00000", [1234]), ("(000) 000-0000", [5551234567])]
    rows = {1: {0: ("Code", s(bold=1, border="thin", fill="D9D9D9")), 1: ("Values", s(bold=1, border="thin", fill="D9D9D9"))}}
    for i, (c, v) in enumerate(codes):
        rows[i + 2] = {0: (c, s("@"))} | {k + 1: (x, s(c)) for k, x in enumerate(v)}
    r0 = {}
    al = ["left", "center", "right", "fill", "justify", "centerContinuous", "distributed"]
    for i, h in enumerate(al):
        r0[i + 1] = {0: h, 1: ("Some text that is long enough", s(align=f'horizontal="{h}" vertical="center" wrapText="{int(h in ("justify", "distributed"))}"', border="thin")), 2: (12.5, s(align=f'horizontal="{h}"', border="thin"))}
    for i, v in enumerate(["top", "center", "bottom"]):
        r0[9 + i] = {0: (v, s(align=f'vertical="{v}"', border="thin")), 1: ("Wrapped text in a cell that needs several lines to be read", s(align=f'vertical="{v}" wrapText="1"', border="thin")), 2: ("Line one\nLine two", s(align='wrapText="1"', border="thin")),
                     3: ("Shrunk so that it fits", s(align='shrinkToFit="1"', border="thin"))}
    r0[13] = {i: (f"{a}°", s(align=f'textRotation="{a if a >= 0 else 90 - a}"', border="thin")) for i, a in enumerate([45, 90, -45, -90, 0])} | {5: ("Stack", s(align='textRotation="255"', border="thin"))}
    r0[14] = {0: ("Indent 1", s(align='horizontal="left" indent="1"')), 1: ("Indent 3", s(align='horizontal="left" indent="3"')), 2: ("Right 2", s(align='horizontal="right" indent="2"'))}
    r0[15] = {i: (t, s(**k)) for i, (t, k) in enumerate([("Bold", dict(bold=1)), ("Italic", dict(italic=1)), ("Under", dict(under="single")), ("Double", dict(under="double")), ("Struck", dict(strike=1)), ("Red", dict(color="FF0000"))])}
    r0[16] = {i: (t, s(**k)) for i, (t, k) in enumerate([("Arial 14", dict(font="Arial", size=14)), ("Times", dict(font="Times New Roman")), ("Courier", dict(font="Courier New")), ("Small", dict(size=7))])}
    kinds = ["thin", "medium", "thick", "dashed", "dotted", "double", "hair", "mediumDashed", "dashDot", "mediumDashDot", "dashDotDot", "slantDashDot"]
    for i, k in enumerate(kinds):
        r0.setdefault(18 + i // 6 * 2, {})[i % 6] = (k, s(border=k))
    r0[23] = {0: ("Diagonal", s(border='<left/><right/><top/><bottom/><diagonal style="thin"><color auto="1"/></diagonal>'))}
    for i, k in enumerate(["gray125", "lightGray", "darkGray", "darkUp", "lightGrid", "darkHorizontal"]):
        r0.setdefault(25, {})[i] = (k, s(fill=f'<fill><patternFill patternType="{k}"><fgColor rgb="FF4472C4"/><bgColor rgb="FFFFFFFF"/></patternFill></fill>'))
    r0[26] = {0: ("Gradient", s(fill='<fill><gradientFill degree="90"><stop position="0"><color rgb="FFFFFFFF"/></stop><stop position="1"><color rgb="FF4472C4"/></stop></gradientFill></fill>'))}
    book(path, s, [("Numbers", sheet(rows, col(1, 1, 45) + col(2, 6, 22), after=MARGINS + A4), ""), ("Looks", sheet(r0, col(1, 1, 16) + col(2, 6, 14), {13: ' ht="60" customHeight="1"', 9: ' ht="62" customHeight="1"', 10: ' ht="62" customHeight="1"', 11: ' ht="62" customHeight="1"', 5: ' ht="45" customHeight="1"', 7: ' ht="45" customHeight="1"'}, after=MARGINS + A4), "")])


def invoice(path):
    s = Styles()
    money = '#,##0.00\\ "€"'
    head = s(bold=1, color="FFFFFF", fill="1F6F54", align='horizontal="center" vertical="center" wrapText="1"', border="thin")
    rows = {1: {2: ("INVOICE", s(bold=1, size=28, color="1F6F54", align='horizontal="right"'))}, 2: {2: ("Number", s(bold=1, align='horizontal="right"')), 4: ("2026-0148", s(align='horizontal="left"'))},
            3: {2: ("Date", s(bold=1, align='horizontal="right"')), 4: (46357, s("dd/mm/yyyy", align='horizontal="left"'))},
            5: {0: ("Marlow Outdoor Stores", s(bold=1))}, 6: {0: "Unit 4, Mill Road"}, 7: {0: "Leeds LS9 8AG"},
            9: {i: (x, head) for i, x in enumerate(["Description", "Qty", "Unit price", "Discount", "Amount"])}}
    items = [("Solar charger 20 W", 12, 39.5, .1), ("Backpack, 40 litres, with a rain cover and side pockets", 5, 89, 0), ("Lantern", 30, 14.25, .05), ("Delivery", 1, 25, 0)]
    b = dict(border="thin")
    net = 0
    for i, (n, q, u, d) in enumerate(items):
        k = 10 + i
        net += q * u * (1 - d)
        rows[k] = {0: (n, s(align='wrapText="1" vertical="top"', **b)), 1: (q, s(**b)), 2: (u, s(money, **b)), 3: (d, s("0%", **b)), 4: ((f"B{k}*C{k}*(1-D{k})", round(q * u * (1 - d), 4)), s(money, **b))}
    for i, (n, f, v) in enumerate([("Net", "SUM(E10:E13)", net), ("VAT 21 %", "E14*0.21", net * .21), ("Total", "E14+E15", net * 1.21)]):
        rows[14 + i] = {3: (n, s(bold=int(i == 2), align='horizontal="right"')), 4: ((f, round(v, 4)), s(money, bold=int(i == 2), border="<left/><right/><top/><bottom style=\"double\"><color auto=\"1\"/></bottom><diagonal/>" if i == 2 else "thin"))}
    rows[19] = {0: ("Payment within 30 days by bank transfer to the account shown in the contract. Please quote the invoice number so that we can match the payment with your order.", s(italic=1, size=9, align='wrapText="1" vertical="top"', fill="F2F2F2"))}
    book(path, s, [("Invoice", sheet(rows, col(1, 1, 34) + col(2, 2, 8) + col(3, 5, 14), {1: ' ht="42" customHeight="1"', 9: ' ht="30" customHeight="1"', 11: ' ht="30"'},
                                     before=merge("C1:E1", "C2:D2", "C3:D3", "A19:E21"), after='<printOptions horizontalCentered="1"/>' + MARGINS + A4 + '<headerFooter><oddFooter>&amp;L&amp;8Helios Ltd&amp;C&amp;8Page &amp;P of &amp;N&amp;R&amp;8&amp;A</oddFooter></headerFooter><drawing r:id="rIdD"/>'), "")],
         '<definedName name="_xlnm.Print_Area" localSheetId="0">Invoice!$A$1:$E$21</definedName>', (drawing([((0, 0, 1, 3), picture("rIdP"))]), [("rIdP", "image", "../media/image1.png")]))


def conditional(path):
    rnd = random.Random(11)
    s = Styles()
    dxf = lambda c, f: s.dxfs.append(f'<dxf><font><color rgb="FF{c}"/></font><fill><patternFill><bgColor rgb="FF{f}"/></patternFill></fill></dxf>') or len(s.dxfs) - 1
    red, green = dxf("9C0006", "FFC7CE"), dxf("006100", "C6EFCE")
    rows = {1: {i: (x, s(bold=1)) for i, x in enumerate(["Scale 3", "Scale 2", "Bars", "Arrows", "Lights", "> 50", "Top 3", "Repeated", "Formula", "Text"])}}
    for r in range(2, 22):
        rows[r] = {c: rnd.randint(-20 if c == 2 else 0, 100) for c in range(9)} | {9: rnd.choice(["late", "done", "late today"])}
    rng = lambda c: f"{columna(c)}2:{columna(c)}21"
    rule = lambda c, i, x: f'<conditionalFormatting sqref="{rng(c)}"><cfRule priority="{i}" {x}</conditionalFormatting>'
    cf = (rule(0, 1, 'type="colorScale"><colorScale><cfvo type="min"/><cfvo type="percentile" val="50"/><cfvo type="max"/><color rgb="FFF8696B"/><color rgb="FFFFEB84"/><color rgb="FF63BE7B"/></colorScale></cfRule>')
          + rule(1, 2, 'type="colorScale"><colorScale><cfvo type="num" val="0"/><cfvo type="num" val="100"/><color rgb="FFFFFFFF"/><color rgb="FF5B9BD5"/></colorScale></cfRule>')
          + rule(2, 3, 'type="dataBar"><dataBar><cfvo type="min"/><cfvo type="max"/><color rgb="FF638EC6"/></dataBar></cfRule>')
          + rule(3, 4, 'type="iconSet"><iconSet iconSet="3Arrows"><cfvo type="percent" val="0"/><cfvo type="percent" val="33"/><cfvo type="percent" val="67"/></iconSet></cfRule>')
          + rule(4, 5, 'type="iconSet"><iconSet><cfvo type="percent" val="0"/><cfvo type="percent" val="33"/><cfvo type="percent" val="67"/></iconSet></cfRule>')
          + rule(5, 6, f'type="cellIs" dxfId="{red}" operator="greaterThan"><formula>50</formula></cfRule>') + rule(6, 7, f'type="top10" dxfId="{green}" rank="3"/>')
          + rule(7, 8, f'type="duplicateValues" dxfId="{red}"/>') + rule(8, 9, f'type="expression" dxfId="{green}"><formula>MOD(ROW(),2)=0</formula></cfRule>')
          + rule(9, 10, f'type="containsText" dxfId="{red}" operator="containsText" text="late"><formula>NOT(ISERROR(SEARCH("late",J2)))</formula></cfRule>'))
    book(path, s, [("Rules", sheet(rows, col(1, 10, 10), before=cf, after=MARGINS + '<pageSetup paperSize="9" orientation="landscape"/>'), "")])


def printing(path):
    rnd = random.Random(12)
    s = Styles()
    head = s(bold=1, fill="BDD7EE", border="thin")
    rows = {1: {0: ("Stock list", s(bold=1, size=16))}, 2: {i: (x, head) for i, x in enumerate(["Code", "Item", "Store", "Units", "Price", "Value", "Checked", "Notes", "Shelf", "Owner"])}}
    for r in range(3, 143):
        q, u = rnd.randint(1, 500), rnd.randint(100, 9999) / 100
        rows[r] = {0: (r * 7, s("00000")), 1: " ".join(rnd.choice(WORDS) for _ in range(3)).capitalize(), 2: rnd.choice(["North", "South"]), 3: q, 4: (u, s("#,##0.00")), 5: ((f"D{r}*E{r}", round(q * u, 4)), s("#,##0.00")),
                   6: (46000 + r, s("d-mmm-yy")), 7: " ".join(rnd.choice(WORDS) for _ in range(4)), 8: f"{rnd.choice('ABC')}{r % 9}", 9: rnd.choice(["Ana", "Luis"])}
    widths = col(1, 1, 8) + col(2, 2, 26) + col(3, 7, 11) + col(8, 8, 30) + col(9, 10, 9)
    foot = '<headerFooter differentFirst="1"><oddHeader>&amp;L&amp;"Arial,Bold"&amp;12Stock&amp;C&amp;D&amp;R&amp;F</oddHeader><oddFooter>&amp;CPage &amp;P / &amp;N</oddFooter><firstFooter>&amp;CFirst page</firstFooter></headerFooter>'
    foot = foot.replace("&amp;D", "Draft")
    foot2 = foot.replace("&amp;F", "&amp;A").replace(' differentFirst="1"', "")
    names = "".join(f'<definedName name="_xlnm.Print_Titles" localSheetId="{i}">\'{n}\'!$1:$2</definedName>' for i, n in enumerate(["Pages", "One wide", "Grid"]))
    fit = '<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr>'
    small = {r: v for r, v in rows.items() if r < 60}
    book(path, s, [
        ("Pages", sheet(rows, widths, after=MARGINS + '<pageSetup paperSize="9" orientation="portrait"/>' + foot + '<rowBreaks count="1" manualBreakCount="1"><brk id="30" max="16383" man="1"/></rowBreaks>'), ""),
        ("One wide", sheet(rows, widths, props=fit, after=MARGINS + '<pageSetup paperSize="9" fitToHeight="0" orientation="landscape"/>' + foot2), ""),
        ("Grid", sheet(small, widths, after='<printOptions headings="1" gridLines="1"/><pageMargins left="0.25" right="0.25" top="0.5" bottom="0.5" header="0.3" footer="0.3"/><pageSetup paperSize="9" scale="60" pageOrder="overThenDown" orientation="portrait"/>'), "")], names)


def planner(path):
    s = Styles()
    day = s(bold=1, size=14, align='horizontal="left" vertical="top"', border="thin")
    rows, heights = {1: {0: ("December 2026", s(bold=1, size=24, color="FFFFFF", fill="7030A0", align='horizontal="center" vertical="center"'))},
                     2: {i: (x, s(bold=1, fill="E4DFEC", align='horizontal="center"', border="thin")) for i, x in enumerate(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])}}, {1: ' ht="40" customHeight="1"'}
    for i in range(35):
        n = i  # 1 December 2026 is a Tuesday.
        rows.setdefault(3 + i // 7, {})[i % 7] = (n, day) if 1 <= n <= 31 else (None, s(fill="F2F2F2", border="thin"))
        heights[3 + i // 7] = ' ht="70" customHeight="1"'
    rows[4][2] = ("Dentist at nine, then the meeting about the budget with everyone", s(size=9, color="7030A0", align='wrapText="1" vertical="center"', border="medium", fill="FFF2CC"))
    book(path, s, [("Month", sheet(rows, col(1, 7, 17), heights, before=merge("A1:G1", "C4:D4"), after='<printOptions horizontalCentered="1" verticalCentered="1"/>' + MARGINS + '<pageSetup paperSize="9" orientation="landscape"/>'), "")])


def overflow(path):
    s = Styles()
    long = "A text much longer than its column, to see where it stops"
    rows = {1: {0: long}, 2: {0: long, 1: "stop"}, 3: {2: (long, s(align='horizontal="right"'))}, 4: {3: (long, s(align='horizontal="center"'))}, 5: {0: 123456789.123, 1: (123456789.123, s("#,##0.00")), 2: (46357, s("dddd, d mmmm yyyy"))},
            6: {0: ("Wrapped without a fixed height so that the row grows by itself to show everything", s(align='wrapText="1"'))}, 7: {0: True, 1: "#text", 2: "=text", 3: " spaces  kept "},
            9: {0: "Hidden row above"}, 10: {0: ("Merged and wrapped over two rows and three columns, centred", s(align='wrapText="1" horizontal="center" vertical="center"', border="thin", fill="E2EFDA"))},
            12: {i: (None, s(border="thin")) for i in range(5)}, 13: {0: (long, s(fill="FFE699")), 1: (None, s(fill="C6E0B4"))}, 14: {0: ("two\nlines", s(align='wrapText="1"')), 1: "one"}, 16: {5: "Column F after two hidden"}}
    book(path, s, [("Overflow", sheet(rows, col(1, 3, 12) + col(4, 5, 12) + col(7, 8, 9, ' hidden="1"'), {8: ' hidden="1"'}, before=merge("A10:C11"), after=MARGINS + A4), ""),
                   ("Hidden", sheet({1: {0: "not printed"}}, after=MARGINS), ' state="hidden"'), ("Second", sheet({3: {1: "Starts at B3"}, 60: {1: "Second page"}}, after=MARGINS + A4), "")])


def dashboard(path):
    s = Styles()
    regions = ["North", "South", "East", "West"]
    data = {"Q1": [120, 95, 143, 80], "Q2": [132, 101, 150, 77], "Q3": [101, 120, 160, 92]}
    rows = {1: {0: ("Sales by region", s(bold=1, size=18))}, 3: {0: ("Region", 0)} | {i + 1: (q, 0) for i, q in enumerate(data)}}
    for i, x in enumerate(regions):
        rows[4 + i] = {0: x} | {k + 1: data[q][i] for k, q in enumerate(data)}
    table = (f'{CAB}<table {NS} id="1" name="Sales" displayName="Sales" ref="A3:D7" totalsRowShown="0"><autoFilter ref="A3:D7"/><tableColumns count="4">' + "".join(f'<tableColumn id="{i + 1}" name="{x}"/>' for i, x in enumerate(["Region", *data]))
             + '</tableColumns><tableStyleInfo name="TableStyleMedium2" showFirstColumn="0" showLastColumn="0" showRowStripes="1" showColumnStripes="0"/></table>')
    c = grafico_columnas(regions, [(q, v, (f"Sales!${columna(i + 1)}$3", f"Sales!${columna(i + 1)}$4:${columna(i + 1)}$7")) for i, (q, v) in enumerate(data.items())], "Sales!$A$4:$A$7", "Sales by region")
    book(path, s, [("Sales", sheet(rows, col(1, 4, 13), after=MARGINS + A4 + '<drawing r:id="rIdD"/><tableParts count="1"><tablePart r:id="rIdT"/></tableParts>'), "")], "",
         (drawing([((0, 9, 7, 26), chart("rIdC")), ((5, 1, 7, 6), picture("rIdP"))]), [("rIdC", "chart", "../charts/chart1.xml"), ("rIdP", "image", "../media/image1.png")]),
         [(("rIdT", "table"), "xl/tables/table1.xml", table, SML + ".table+xml"), (("rIdUnused", "chart"), "xl/charts/chart1.xml", c, OFF + ".drawingml.chart+xml")])


def write(d):
    for f in (formats, invoice, conditional, printing, planner, overflow, dashboard):
        f(os.path.join(d, f"c-{f.__name__}.xlsx"))
