"""The same kinds of document in OpenDocument, as LibreOffice users make them (flat XML)."""
import base64
import os
import random

from large_samples import WORDS
from samples import escape
from writer import IMAGE, text

NAMES = {"office": "office", "style": "style", "text": "text", "table": "table", "draw": "drawing", "fo": "xsl-fo-compatible", "svg": "svg-compatible", "number": "datastyle", "presentation": "presentation", "calcext": "", "loext": ""}
NS = " ".join(f'xmlns:{k}="urn:oasis:names:tc:opendocument:xmlns:{v}:1.0"' for k, v in NAMES.items() if v) + (
    ' xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0" '
    'xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" office:version="1.3"')
PIC = f'<office:binary-data>{base64.b64encode(IMAGE).decode()}</office:binary-data>'
FONTS = '<office:font-face-decls>' + "".join(f'<style:font-face style:name="{f}" svg:font-family="&apos;{f}&apos;"/>' for f in ["Liberation Sans", "Liberation Serif", "Liberation Mono", "OpenSymbol"]) + '</office:font-face-decls>'


def flat(path, kind, styles, automatic, master, body):
    with open(path, "w", encoding="utf-8") as f:
        f.write(f'<?xml version="1.0" encoding="UTF-8"?>\n<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.{kind}">{FONTS}<office:styles>{styles}</office:styles>'
                f'<office:automatic-styles>{automatic}</office:automatic-styles><office:master-styles>{master}</office:master-styles><office:body><office:{kind}>{body}</office:{kind}></office:body></office:document>')


def style(name, family, props="", parent="", extra=""):
    return f'<style:style style:name="{name}" style:family="{family}"{f" style:parent-style-name={chr(34)}{parent}{chr(34)}" if parent else ""}{extra}>{props}</style:style>'


def pp(a, inner=""):
    return f"<style:paragraph-properties {a}>{inner}</style:paragraph-properties>"


def tp(a):
    return f"<style:text-properties {a}/>"


def h(t, level=1):
    return f'<text:h text:style-name="Heading_20_{level}" text:outline-level="{level}">{t}</text:h>'


def p(t="", st="Standard"):
    return f'<text:p text:style-name="{st}">{t}</text:p>'


def page(name, w="21cm", hh="29.7cm", margin="2cm", extra="", hf=True, inner=""):
    x = '<style:header-style><style:header-footer-properties fo:min-height="0cm" fo:margin-bottom="0.5cm"/></style:header-style><style:footer-style><style:header-footer-properties fo:min-height="0cm" fo:margin-top="0.5cm"/></style:footer-style>' if hf else ""
    return f'<style:page-layout style:name="{name}"><style:page-layout-properties fo:page-width="{w}" fo:page-height="{hh}" fo:margin-top="{margin}" fo:margin-bottom="{margin}" fo:margin-left="{margin}" fo:margin-right="{margin}"{extra}>{inner}</style:page-layout-properties>{x}</style:page-layout>'


BASE = ('<style:default-style style:family="paragraph"><style:paragraph-properties fo:orphans="2" fo:widows="2" style:tab-stop-distance="1.25cm"/><style:text-properties style:font-name="Liberation Serif" fo:font-size="12pt" fo:language="en" fo:country="US"/></style:default-style>'
        '<style:default-style style:family="graphic"/><style:default-style style:family="table"><style:table-properties table:border-model="collapsing"/></style:default-style>'
        + style("Standard", "paragraph", extra=' style:class="text"') + style("Text_20_body", "paragraph", pp('fo:margin-top="0cm" fo:margin-bottom="0.247cm" fo:line-height="115%"'), "Standard", ' style:display-name="Text body"')
        + style("Heading", "paragraph", pp('fo:margin-top="0.423cm" fo:margin-bottom="0.212cm" fo:keep-with-next="always"') + tp('style:font-name="Liberation Sans" fo:font-size="14pt"'), "Standard")
        + "".join(style(f"Heading_20_{i}", "paragraph", tp(f'fo:font-size="{z}" fo:font-weight="bold"'), "Heading", f' style:display-name="Heading {i}" style:default-outline-level="{i}" style:next-style-name="Text_20_body"') for i, z in [(1, "18pt"), (2, "16pt"), (3, "14pt")])
        + style("Header", "paragraph", pp("", '<style:tab-stops><style:tab-stop style:position="8.5cm" style:type="center"/><style:tab-stop style:position="17cm" style:type="right"/></style:tab-stops>'), "Standard")
        + style("Table_20_Contents", "paragraph", parent="Standard", extra=' style:display-name="Table Contents"') + style("Footnote", "paragraph", pp('fo:margin-left="0.6cm" fo:text-indent="-0.6cm"') + tp('fo:font-size="10pt"'), "Standard")
        + "".join(style(f"Contents_20_{i}", "paragraph", pp(f'fo:margin-left="{.5 * (i - 1)}cm"', f'<style:tab-stops><style:tab-stop style:position="{17 - .5 * (i - 1)}cm" style:type="right" style:leader-style="dotted" style:leader-text="."/></style:tab-stops>'), "Standard", f' style:display-name="Contents {i}"') for i in (1, 2))
        + style("Graphics", "graphic", '<style:graphic-properties text:anchor-type="paragraph" style:wrap="none" style:vertical-pos="top" style:vertical-rel="paragraph" style:horizontal-pos="center" style:horizontal-rel="paragraph"/>')
        + '<text:notes-configuration text:note-class="footnote" style:num-format="1" text:start-value="0" text:footnotes-position="page"/>')


def report(path):
    rnd = random.Random(31)
    outline = ('<text:outline-style style:name="Outline">' + "".join(f'<text:outline-level-style text:level="{i}" style:num-format="1"{f" text:display-levels={chr(34)}{i}{chr(34)}" if i > 1 else ""} style:num-suffix=" "><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab"/></style:list-level-properties></text:outline-level-style>' for i in (1, 2)) + '</text:outline-style>')
    auto = (page("L1") + page("L2", "29.7cm", "21cm", extra=' style:print-orientation="landscape"') + style("Just", "paragraph", pp('fo:text-align="justify"'), "Text_20_body") + style("Land", "paragraph", pp('fo:break-before="page"'), "Heading_20_1", ' style:master-page-name="Landscape"')
            + style("Back", "paragraph", "", "Heading_20_1", ' style:master-page-name="Standard"') + style("Center", "paragraph", pp('fo:text-align="center" fo:margin-top="6cm"') + tp('fo:font-size="28pt" fo:font-weight="bold"'), "Standard", ' style:master-page-name="First"')
            + style("B", "text", tp('fo:font-weight="bold"')) + style("I", "text", tp('fo:font-style="italic" fo:color="#c00000"'))
            + style("G1", "graphic", '<style:graphic-properties style:wrap="parallel" style:number-wrapped-paragraphs="no-limit" style:vertical-pos="from-top" style:horizontal-pos="right" style:horizontal-rel="paragraph" fo:margin-left="0.3cm" fo:margin-bottom="0.2cm" fo:border="0.06pt solid #000000" fo:padding="0.1cm"/>', "Graphics")
            + style("G2", "graphic", "", "Graphics") + style("Sect", "section", '<style:section-properties text:dont-balance-text-columns="false"><style:columns fo:column-count="2" fo:column-gap="0.8cm"><style:column-sep style:width="0.02cm" style:color="#808080" style:height="100%"/><style:column style:rel-width="1*" fo:start-indent="0cm" fo:end-indent="0.4cm"/><style:column style:rel-width="1*" fo:start-indent="0.4cm" fo:end-indent="0cm"/></style:columns></style:section-properties>')
            + style("Toc", "section", "<style:section-properties/>") + style("T", "table", '<style:table-properties style:width="17cm" table:align="margins"/>') + style("T.A", "table-column", '<style:table-column-properties style:column-width="5cm" style:rel-column-width="5*"/>') + style("T.B", "table-column", '<style:table-column-properties style:column-width="4cm" style:rel-column-width="4*"/>')
            + style("T.H", "table-cell", '<style:table-cell-properties fo:background-color="#1f3864" fo:padding="0.1cm" fo:border="0.5pt solid #1f3864"/>') + style("T.C", "table-cell", '<style:table-cell-properties fo:padding="0.1cm" fo:border="0.5pt solid #000000" style:vertical-align="middle"/>')
            + style("TH", "paragraph", pp('fo:text-align="center"') + tp('fo:color="#ffffff" fo:font-weight="bold"'), "Table_20_Contents") + style("TR", "paragraph", pp('fo:text-align="end"'), "Table_20_Contents"))
    hf = f'<style:header>{p("Annual report<text:tab/><text:tab/><text:date style:data-style-name=&quot;x&quot; text:fixed=&quot;true&quot;>1 December 2026</text:date>".replace("&quot;", chr(34)), "Header")}</style:header><style:footer>{p("<text:tab/>Page <text:page-number text:select-page=" + chr(34) + "current" + chr(34) + ">1</text:page-number> of <text:page-count>5</text:page-count>", "Header")}</style:footer>'
    master = f'<style:master-page style:name="Standard" style:page-layout-name="L1">{hf}</style:master-page><style:master-page style:name="First" style:display-name="First Page" style:page-layout-name="L1" style:next-style-name="Standard"/><style:master-page style:name="Landscape" style:page-layout-name="L2">{hf}</style:master-page>'
    note = lambda n: f'<text:note text:id="n{n}" text:note-class="footnote"><text:note-citation>{n}</text:note-citation><text:note-body>{p(text(rnd, 12), "Footnote")}</text:note-body></text:note>'
    pic = lambda st, w, hh, n, anchor="paragraph": f'<draw:frame draw:style-name="{st}" draw:name="Image{n}" text:anchor-type="{anchor}" svg:x="0cm" svg:y="0.2cm" svg:width="{w}cm" svg:height="{hh}cm" draw:z-index="{n}"><draw:image draw:mime-type="image/png">{PIC}</draw:image></draw:frame>'
    cell = lambda x, st="T.C", ps="Table_20_Contents", a="": f'<table:table-cell table:style-name="{st}" office:value-type="string"{a}>{p(x, ps)}</table:table-cell>'
    tab = ('<table:table table:name="T" table:style-name="T"><table:table-column table:style-name="T.A"/><table:table-column table:style-name="T.B" table:number-columns-repeated="3"/><table:table-header-rows><table:table-row>' + "".join(cell(x, "T.H", "TH") for x in ["Region", "2025", "2026", "Change"]) + "</table:table-row></table:table-header-rows>"
           + "".join("<table:table-row>" + cell(a) + "".join(cell(x, ps="TR") for x in b) + "</table:table-row>" for a, b in [("North", ["1,100", "1,204", "9 %"]), ("South, which has a longer name than the others", ["1,000", "987", "-1 %"])])
           + '<table:table-row>' + cell("Merged across two", a=' table:number-columns-spanned="2"') + "<table:covered-table-cell/>" + cell("x") + cell("Two rows", a=' table:number-rows-spanned="2"') + "</table:table-row><table:table-row>" + cell("a") + cell("b") + cell("c") + "<table:covered-table-cell/></table:table-row></table:table>")
    heads = ["Summary", "Sales", "By region", "Costs", "People"]
    toc = ('<text:table-of-content text:style-name="Toc" text:protected="true" text:name="Contents"><text:table-of-content-source text:outline-level="2"/><text:index-body>' + "".join(p(f"{i + 1} {t}<text:tab/>{i // 2 + 2}", "Contents_20_1") for i, t in enumerate(heads)) + "</text:index-body></text:table-of-content>")
    b = p("Annual report", "Center") + f'<text:h text:style-name="Back" text:outline-level="1">{heads[0]}</text:h>' + toc
    b += "".join(p(text(rnd, 40) + f' <text:span text:style-name="B">{text(rnd, 4)}</text:span> ' + text(rnd, 20) + (note(i) if i in (1, 2, 4) else ""), "Just") for i in range(1, 6))
    b += h(heads[1]) + p(pic("G1", 5, 3.1, 1) + text(rnd, 70), "Just") + p(text(rnd, 50), "Just") + h(heads[2], 2) + tab + p("", "Text_20_body") + p(pic("G2", 9, 5.6, 2), "Text_20_body") + p(f'<text:span text:style-name="I">{text(rnd, 9)}</text:span>', "Text_20_body")
    b += h("In two columns", 2) + '<text:section text:style-name="Sect" text:name="Two">' + "".join(p(text(rnd, 45), "Just") for _ in range(4)) + "</text:section>" + p(text(rnd, 30), "Text_20_body")
    b += f'<text:h text:style-name="Land" text:outline-level="1">{heads[3]}</text:h>' + "".join(p(text(rnd, 60), "Text_20_body") for _ in range(3))
    b += f'<text:h text:style-name="Back" text:outline-level="1">{heads[4]}</text:h>' + "".join(p(text(rnd, 60), "Text_20_body") for _ in range(3))
    flat(path, "text", BASE + outline, auto, master, b)


def flyer(path):
    """Lists, frames, borders, drop cap, tabs and shapes."""
    rnd = random.Random(32)
    align = lambda i: f'<style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="{.635 * (i + 1):.3f}cm" fo:text-indent="-0.635cm" fo:margin-left="{.635 * (i + 1):.3f}cm"/></style:list-level-properties>'
    lists = ('<text:list-style style:name="LB">' + "".join(f'<text:list-level-style-bullet text:level="{i}" text:bullet-char="{"•◦▪"[(i - 1) % 3]}">{align(i)}<style:text-properties style:font-name="OpenSymbol"/></text:list-level-style-bullet>' for i in (1, 2, 3)) + "</text:list-style>"
             '<text:list-style style:name="LN">' + "".join(f'<text:list-level-style-number text:level="{i}" style:num-suffix="{x}" style:num-format="{f}">{align(i)}</text:list-level-style-number>' for i, x, f in [(1, ".", "1"), (2, ")", "a"), (3, ".", "i")]) + "</text:list-style>")
    auto = (page("L1", margin="1.5cm", extra=' fo:background-color="#fffdf5" fo:border="2pt solid #7f6000" fo:padding="0.5cm"', hf=False) + lists + style("Drop", "paragraph", pp('fo:text-align="justify"', '<style:drop-cap style:lines="3" style:length="1" style:distance="0.1cm"/>'), "Text_20_body")
            + style("Box", "paragraph", pp('fo:padding="0.2cm" fo:border="1pt solid #c55a11" fo:background-color="#fbe5d6" style:shadow="none" fo:margin-left="1cm" fo:margin-right="1cm"'), "Text_20_body") + style("Line", "paragraph", pp('fo:border-bottom="2pt double #000000" fo:padding-bottom="0.1cm" fo:border-left="none" fo:border-right="none" fo:border-top="none"'), "Text_20_body")
            + style("Tabs", "paragraph", pp("", '<style:tab-stops><style:tab-stop style:position="4cm"/><style:tab-stop style:position="10cm" style:type="center"/><style:tab-stop style:position="16cm" style:type="right" style:leader-style="dotted" style:leader-text="."/></style:tab-stops>'), "Standard")
            + style("Prop", "paragraph", pp('fo:line-height="150%" fo:text-indent="1cm"'), "Text_20_body") + style("Fixed", "paragraph", pp('fo:line-height="0.4cm"'), "Text_20_body") + style("Li", "paragraph", parent="Standard", extra=' style:list-style-name="LB"') + style("Ln", "paragraph", parent="Standard", extra=' style:list-style-name="LN"')
            + style("F", "graphic", '<style:graphic-properties style:wrap="parallel" style:vertical-pos="from-top" style:vertical-rel="paragraph" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" fo:background-color="#deebf7" fo:border="0.75pt solid #2e75b6" fo:padding="0.15cm" fo:margin="0.2cm"/>')
            + style("S", "graphic", '<style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#385723" draw:fill="solid" draw:fill-color="#a9d18e" draw:textarea-vertical-align="middle" style:wrap="none" style:vertical-pos="from-top" style:vertical-rel="paragraph" style:horizontal-pos="from-left" style:horizontal-rel="paragraph"/>' + pp('fo:text-align="center"'))
            + style("Many", "text", tp('style:text-underline-style="wave" style:text-underline-width="auto" style:text-underline-color="#ff0000"')) + style("Sup", "text", tp('style:text-position="super 58%"')) + style("Sub", "text", tp('style:text-position="sub 58%"')) + style("SC", "text", tp('fo:font-variant="small-caps"')) + style("Hi", "text", tp('fo:background-color="#ffff00"')) + style("St", "text", tp('style:text-line-through-style="solid"')) + style("Sp", "text", tp('fo:letter-spacing="0.1cm"')) + style("Up", "text", tp('fo:text-transform="uppercase"')))
    span = lambda s_, t: f'<text:span text:style-name="{s_}">{t}</text:span>'

    def items(st, tree):
        one = lambda x: f"<text:list-item>{p(x, st)}</text:list-item>" if isinstance(x, str) else f'<text:list-item>{p(x[0], st)}<text:list>{"".join(map(one, x[1]))}</text:list></text:list-item>'
        return f'<text:list text:style-name="{"LB" if st == "Li" else "LN"}">{"".join(map(one, tree))}</text:list>'
    b = h("Summer fair") + p("O" + text(rnd, 70).lower(), "Drop") + p("Boxed: " + text(rnd, 25), "Box") + p(text(rnd, 8), "Line")
    b += items("Li", ["Music", ("Food", ["Bread", ("Drinks", ["Water", "Juice"])]), text(rnd, 35)]) + p() + items("Ln", ["First", ("Second", ["one", "two", ("three", ["x", "y"])]), "Third"])
    b += p("Name<text:tab/>left<text:tab/>centre<text:tab/>12.50", "Tabs") + p("Another<text:tab/>second<text:tab/>c<text:tab/>1,250.00", "Tabs")
    b += p(" ".join([span("Many", "wavy"), "x" + span("Sup", "2"), "H" + span("Sub", "2") + "O", span("SC", "Small Capitals"), span("Hi", "marked"), span("St", "struck"), span("Sp", "spaced"), span("Up", "upper case")]), "Text_20_body")
    b += p(text(rnd, 45), "Prop") + p(text(rnd, 45), "Fixed")
    b += p(f'<draw:frame draw:style-name="F" draw:name="Frame1" text:anchor-type="paragraph" svg:x="9cm" svg:y="0.3cm" svg:width="6cm" draw:z-index="1"><draw:text-box fo:min-height="2.5cm">{p("In a frame", "Heading_20_3")}{p(text(rnd, 14))}</draw:text-box></draw:frame>' + text(rnd, 90), "Text_20_body")
    b += p(f'<draw:custom-shape draw:style-name="S" draw:name="Shape1" text:anchor-type="paragraph" svg:x="1cm" svg:y="0.2cm" svg:width="6cm" svg:height="2cm" draw:z-index="2">{p("A shape")}<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="ellipse" draw:enhanced-path="U 10800 10800 10800 10800 0 360 Z N"/></draw:custom-shape>'
           f'<draw:line draw:style-name="S" draw:name="Line1" text:anchor-type="paragraph" svg:x1="8cm" svg:y1="0.5cm" svg:x2="15cm" svg:y2="2cm" draw:z-index="3"/>', "Standard") + p("After the shapes. " + text(rnd, 30), "Text_20_body")
    flat(path, "text", BASE, auto, '<style:master-page style:name="Standard" style:page-layout-name="L1"/>', b)


def letter(path):
    rnd = random.Random(33)
    auto = page("L1", margin="2.5cm") + style("R", "paragraph", pp('fo:text-align="end"'), "Standard") + style("J", "paragraph", pp('fo:text-align="justify"'), "Text_20_body") + style("Sign", "paragraph", pp('fo:margin-top="1.5cm"'), "Text_20_body")
    b = "".join(p(x, "R") for x in ["Ana Roy", "3 Station Road", "Bristol BS2 0AB"]) + p() + "".join(p(x) for x in ["Marlow Outdoor Stores", "Unit 4, Mill Road", "Leeds LS9 8AG"]) + p() + p("1 December 2026", "Text_20_body") + p("Dear Sir or Madam,", "Text_20_body")
    b += "".join(p(text(rnd, 75), "J") for _ in range(4)) + p("Yours faithfully,", "Text_20_body") + p("Ana Roy", "Sign")
    flat(path, "text", BASE, auto, f'<style:master-page style:name="Standard" style:page-layout-name="L1"><style:footer>{p("Helios Ltd, Bristol", "Header")}</style:footer></style:master-page>', b)


def accounts(path):
    rnd = random.Random(34)
    num = lambda n, inner: f'<number:number-style style:name="{n}">{inner}</number:number-style>'
    data = (num("N1", '<number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/>') + '<number:percentage-style style:name="N2"><number:number number:decimal-places="1" number:min-decimal-places="1" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>'
            '<number:date-style style:name="N3"><number:day number:style="long"/><number:text>/</number:text><number:month number:style="long"/><number:text>/</number:text><number:year number:style="long"/></number:date-style>'
            '<number:date-style style:name="N6"><number:day/><number:text> </number:text><number:month number:style="long" number:textual="true"/><number:text> </number:text><number:year number:style="long"/></number:date-style>'
            '<number:currency-style style:name="N4P0" style:volatile="true"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol>€</number:currency-symbol></number:currency-style>'
            '<number:currency-style style:name="N4"><style:text-properties fo:color="#ff0000"/><number:text>-</number:text><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol>€</number:currency-symbol><style:map style:condition="value()&gt;=0" style:apply-style-name="N4P0"/></number:currency-style>'
            '<number:time-style style:name="N5"><number:hours number:style="long"/><number:text>:</number:text><number:minutes number:style="long"/></number:time-style>')
    cs = lambda n, props="", ds="", parent="Default", extra="": f'<style:style style:name="{n}" style:family="table-cell" style:parent-style-name="{parent}"{f" style:data-style-name={chr(34)}{ds}{chr(34)}" if ds else ""}>{props}{extra}</style:style>'
    cp = lambda a: f"<style:table-cell-properties {a}/>"
    thin = 'fo:border="0.75pt solid #808080"'
    auto = (data + "".join(style(n, "table-column", f'<style:table-column-properties style:column-width="{w}cm"/>') for n, w in [("co1", 2.6), ("co2", 6), ("co3", 3.2)]) + style("ro1", "table-row", '<style:table-row-properties style:row-height="0.45cm" style:use-optimal-row-height="true"/>') + style("ro2", "table-row", '<style:table-row-properties style:row-height="1.2cm" style:use-optimal-row-height="false"/>')
            + style("ta1", "table", '<style:table-properties table:display="true" style:writing-mode="lr-tb"/>', extra=' style:master-page-name="Default"') + cs("title", tp('fo:font-size="18pt" fo:font-weight="bold" fo:color="#1f3864"') + pp('fo:text-align="center"'), extra="").replace("<style:text-properties", cp('style:vertical-align="middle" fo:background-color="#deebf7"') + "<style:text-properties", 1)
            + cs("head", cp(f'fo:background-color="#1f3864" {thin}') + pp('fo:text-align="center"') + tp('fo:color="#ffffff" fo:font-weight="bold"')) + cs("date", cp(thin), "N3") + cs("money", cp(thin), "N4") + cs("num", cp(thin), "N1") + cs("pct", cp(thin), "N2") + cs("text", cp(thin)) + cs("time", cp(thin), "N5") + cs("long", cp(thin), "N6")
            + cs("wrap", cp(thin + ' fo:wrap-option="wrap" style:vertical-align="top"')) + cs("rot", cp('style:rotation-angle="45"')) + cs("total", cp('fo:border-top="1.5pt solid #000000" fo:border-bottom="2.5pt double #000000"') + tp('fo:font-weight="bold"'), "N4"))
    t = lambda x, st="", a="": f'<table:table-cell{f" table:style-name={chr(34)}{st}{chr(34)}" if st else ""} office:value-type="string" calcext:value-type="string"{a}><text:p>{escape(x)}</text:p></table:table-cell>'
    v = lambda x, st, shown, kind="float", a="": f'<table:table-cell table:style-name="{st}" office:value-type="{kind}" office:{"date-value" if kind == "date" else "time-value" if kind == "time" else "value"}="{x}"{a}><text:p>{shown}</text:p></table:table-cell>'
    row = lambda c, st="ro1": f'<table:table-row table:style-name="{st}">{c}</table:table-row>'
    rows, total = "", 0
    for i in range(70):
        a = rnd.randint(-50000, 90000) / 100
        total += a
        d = f"2026-{i // 7 + 1:02}-{i % 27 + 1:02}"
        rows += row(v(d, "date", f"{d[8:]}/{d[5:7]}/2026", "date") + t(" ".join(rnd.choice(WORDS) for _ in range(3 if i % 9 else 9)), "wrap" if i % 9 == 0 else "text") + v(a, "money", f"{a:,.2f} €", "currency", ' office:currency="EUR"') + v(round(a / 1000, 4), "pct", f"{a / 10:.1f}%", "percentage") + v(f"PT{i % 24:02}H30M00S", "time", f"{i % 24:02}:30", "time"))
    cf = ('<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="Accounts.C3:Accounts.C72"><calcext:condition calcext:apply-style-name="Bad" calcext:value="&lt;0" calcext:base-cell-address="Accounts.C3"/></calcext:conditional-format>'
          '<calcext:conditional-format calcext:target-range-address="Accounts.D3:Accounts.D72"><calcext:data-bar calcext:max-length="90" calcext:min-length="0" calcext:negative-color="#ff0000" calcext:positive-color="#5b9bd5" calcext:axis-color="#000000"><calcext:formatting-entry calcext:value="0" calcext:type="auto-minimum"/><calcext:formatting-entry calcext:value="0" calcext:type="auto-maximum"/></calcext:data-bar></calcext:conditional-format></calcext:conditional-formats>')
    b = ('<table:table table:name="Accounts" table:style-name="ta1" table:print-ranges="Accounts.A1:Accounts.E73"><table:table-column table:style-name="co1"/><table:table-column table:style-name="co2"/><table:table-column table:style-name="co3" table:number-columns-repeated="3"/><table:table-header-rows>'
         + row(t("Accounts of the year", "title", ' table:number-columns-spanned="5"') + '<table:covered-table-cell table:number-columns-repeated="4"/>', "ro2") + row("".join(t(x, "head") for x in ["Date", "Item", "Amount", "Share", "Time"])) + "</table:table-header-rows>" + rows
         + row(t("") + t("Total") + f'<table:table-cell table:style-name="total" table:formula="of:=SUM([.C3:.C72])" office:value-type="currency" office:currency="EUR" office:value="{total:.2f}"><text:p>{total:,.2f} €</text:p></table:table-cell>') + cf + "</table:table>"
         '<table:table table:name="Second" table:style-name="ta1"><table:table-column table:style-name="co3" table:number-columns-repeated="4"/>' + row(t("Turned", "rot") + t("Plain")) + row(v("2026-12-01", "long", "1 December 2026", "date") + v(1234.5, "num", "1,234.50")) + row(t("Notes with several words that wrap in the cell", "wrap", ' table:number-columns-spanned="2" table:number-rows-spanned="2"') + "<table:covered-table-cell/>") + "</table:table>")
    region = lambda n, x: f"<style:region-{n}><text:p>{x}</text:p></style:region-{n}>"
    master = ('<style:master-page style:name="Default" style:page-layout-name="pm1"><style:header>' + region("left", "Helios Ltd") + region("center", "<text:sheet-name>x</text:sheet-name>") + region("right", "2026") + "</style:header><style:footer><text:p>Page <text:page-number>1</text:page-number> / <text:page-count>2</text:page-count></text:p></style:footer></style:master-page>")
    base = ('<style:default-style style:family="table-cell"><style:paragraph-properties style:tab-stop-distance="1.25cm"/><style:text-properties style:font-name="Liberation Sans" fo:font-size="10pt" fo:language="en" fo:country="US"/></style:default-style><style:style style:name="Default" style:family="table-cell"/>'
            + cs("Bad", cp('fo:background-color="#ffc7ce"') + tp('fo:color="#9c0006"')))
    flat(path, "spreadsheet", base, page("pm1", extra=' style:print-orientation="portrait" style:table-centering="horizontal"') + auto, master, b)


def slides(path):
    rnd = random.Random(35)
    lb = "".join(f'<text:list-level-style-bullet text:level="{i}" text:bullet-char="{"●–●–"[i - 1]}"><style:list-level-properties text:space-before="{.6 * (i - 1) + .3:.1f}cm" text:min-label-width="0.9cm"/><style:text-properties style:font-name="OpenSymbol" fo:color="#1f9d63" fo:font-size="{45 if i % 2 else 75}%"/></text:list-level-style-bullet>' for i in (1, 2, 3, 4))
    outline = "".join(style(f"Main-outline{i}", "presentation", (f'<style:graphic-properties draw:stroke="none" draw:fill="none" draw:auto-grow-height="false" draw:fit-to-size="shrink-to-fit"><text:list-style style:name="Main-outline1">{lb}</text:list-style></style:graphic-properties>' if i == 1 else "")
                            + pp(f'fo:margin-top="{[.5, .4, .3, .2][i - 1]}cm" fo:margin-bottom="0cm" fo:text-indent="0cm"') + tp(f'fo:font-size="{[28, 24, 20, 18][i - 1]}pt" style:font-name="Liberation Sans" fo:color="#333333"'), f"Main-outline{i - 1}" if i > 1 else "") for i in (1, 2, 3, 4))
    grad = '<draw:gradient draw:name="Sky" draw:style="linear" draw:start-color="#dae8f7" draw:end-color="#ffffff" draw:start-intensity="100%" draw:end-intensity="100%" draw:angle="0deg" draw:border="0%"/><draw:hatch draw:name="Hatch" draw:style="single" draw:color="#c55a11" draw:distance="0.2cm" draw:rotation="450"/><draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>'
    base = (grad + '<style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465a4" draw:fill-color="#729fcf" fo:wrap-option="no-wrap"/><style:paragraph-properties/><style:text-properties style:font-name="Liberation Sans" fo:font-size="18pt" fo:language="en" fo:country="US"/></style:default-style>'
            + style("standard", "graphic", '<style:graphic-properties draw:stroke="solid" svg:stroke-width="0cm" draw:fill="solid" draw:textarea-horizontal-align="justify" draw:textarea-vertical-align="middle" draw:auto-grow-height="false" fo:padding-top="0.125cm" fo:padding-bottom="0.125cm" fo:padding-left="0.25cm" fo:padding-right="0.25cm" fo:wrap-option="wrap"/>')
            + style("Main-title", "presentation", '<style:graphic-properties draw:stroke="none" draw:fill="none" draw:textarea-vertical-align="middle" draw:auto-grow-height="false"/>' + pp('fo:text-align="center"') + tp('fo:font-size="40pt" style:font-name="Liberation Sans" fo:color="#1f3864" fo:font-weight="bold"')) + style("Main-subtitle", "presentation", '<style:graphic-properties draw:stroke="none" draw:fill="none" draw:textarea-vertical-align="middle"/>' + pp('fo:text-align="center"') + tp('fo:font-size="28pt"')) + outline)
    auto = (page("PM1", "28cm", "15.75cm", "0cm", hf=False) + '<style:style style:name="Mdp1" style:family="drawing-page"><style:drawing-page-properties draw:background-size="border" draw:fill="gradient" draw:fill-gradient-name="Sky"/></style:style>'
            + style("dp1", "drawing-page", '<style:drawing-page-properties presentation:background-visible="true" presentation:background-objects-visible="true" presentation:display-footer="true" presentation:display-page-number="true" presentation:display-date-time="false"/>') + style("dp2", "drawing-page", '<style:drawing-page-properties draw:fill="solid" draw:fill-color="#1f3864" presentation:background-visible="true" presentation:background-objects-visible="false"/>')
            + style("bar", "graphic", '<style:graphic-properties draw:stroke="none" draw:fill-color="#1f9d63"/>', "standard") + style("pr1", "presentation", '<style:graphic-properties draw:auto-grow-height="false"/>', "Main-title") + style("pr2", "presentation", '<style:graphic-properties draw:auto-grow-height="false"/>', "Main-outline1") + style("prs", "presentation", tp('fo:color="#ffffff"'), "Main-subtitle") + style("W", "paragraph", pp('fo:text-align="center"') + tp('fo:color="#ffffff"')) + style("w", "text", tp('fo:color="#ffffff"'))
            + style("foot", "presentation", '<style:graphic-properties draw:stroke="none" draw:fill="none"/>' + pp('fo:text-align="center"') + tp('fo:font-size="12pt" fo:color="#7f7f7f"'))
            + "".join(style(n, "graphic", f"<style:graphic-properties {a}/>" + pp('fo:text-align="center"') + tp('fo:font-size="16pt"'), "standard") for n, a in [
                ("g1", 'draw:fill="gradient" draw:fill-gradient-name="Sky" svg:stroke-color="#1f3864" svg:stroke-width="0.06cm"'), ("g2", 'draw:fill="hatch" draw:fill-hatch-name="Hatch"'), ("g3", 'draw:fill="none" draw:stroke="dash" svg:stroke-color="#c00000" svg:stroke-width="0.1cm"'),
                ("g4", 'draw:marker-end="Arrow" draw:marker-end-width="0.4cm" svg:stroke-width="0.08cm" svg:stroke-color="#000000"'), ("g5", 'draw:fill-color="#ffd966" draw:opacity="60%" draw:shadow="visible" draw:shadow-offset-x="0.15cm" draw:shadow-offset-y="0.15cm" draw:shadow-color="#808080"'), ("g6", 'draw:stroke="none" draw:fill="none" draw:textarea-vertical-align="top" fo:wrap-option="wrap"')])
            + style("co", "table-column", '<style:table-column-properties style:column-width="5cm"/>') + style("ro", "table-row", '<style:table-row-properties style:row-height="1.1cm"/>') + style("ce1", "table-cell", '<loext:graphic-properties draw:fill="solid" draw:fill-color="#1f3864" fo:padding="0.15cm"/>' + pp('fo:border="1pt solid #ffffff"') + tp('fo:color="#ffffff" fo:font-weight="bold" fo:font-size="16pt"')) + style("ce2", "table-cell", '<loext:graphic-properties draw:fill="solid" draw:fill-color="#dae3f3" fo:padding="0.15cm"/>' + pp('fo:border="1pt solid #ffffff"') + tp('fo:font-size="16pt"')))
    box = lambda x, y, w, hh: f'svg:x="{x}cm" svg:y="{y}cm" svg:width="{w}cm" svg:height="{hh}cm"'
    fr = lambda st, cls, b, inner, a="": f'<draw:frame presentation:style-name="{st}" draw:layer="layout" {box(*b)} presentation:class="{cls}"{a}><draw:text-box>{inner}</draw:text-box></draw:frame>'
    q = lambda t, st="": f'<text:p{f" text:style-name={chr(34)}{st}{chr(34)}" if st else ""}>{t}</text:p>'
    T, O = (1.4, .6, 25.2, 2.6), (1.4, 3.7, 25.2, 9.1)
    master = ('<draw:layer-set><draw:layer draw:name="layout"/><draw:layer draw:name="background"/><draw:layer draw:name="backgroundobjects"/></draw:layer-set><style:master-page style:name="Main" style:page-layout-name="PM1" draw:style-name="Mdp1">'
              + f'<draw:rect draw:style-name="bar" draw:layer="backgroundobjects" {box(0, 0, 28, .4)}><text:p/></draw:rect>' + fr("Main-title", "title", T, "", ' presentation:placeholder="true"') + fr("Main-outline1", "outline", O, "", ' presentation:placeholder="true"')
              + fr("foot", "footer", (9.5, 14.4, 9, 1), q("<presentation:footer/>")) + fr("foot", "page-number", (20, 14.4, 6.6, 1), q("<text:page-number>&lt;number&gt;</text:page-number>")) + "</style:master-page>")

    def tree(v):
        o = ""
        for lvl, t in v:
            o += "<text:list><text:list-item>" * lvl + q(t) + "</text:list-item></text:list>" * lvl
        return o
    pg = lambda n, st, x: f'<draw:page draw:name="page{n}" draw:style-name="{st}" draw:master-page-name="Main" presentation:use-footer-name="ftr1">{x}</draw:page>'
    sh = lambda st, b, kind, t, a="": f'<draw:custom-shape draw:style-name="{st}" draw:layer="layout" {box(*b)}{a}>{q(t)}<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="{kind[0]}" draw:enhanced-path="{kind[1]}"/></draw:custom-shape>'
    R, E, D = ("rectangle", "M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N"), ("ellipse", "U 10800 10800 10800 10800 0 360 Z N"), ("diamond", "M 10800 0 L 21600 10800 10800 21600 0 10800 10800 0 Z N")
    cell = lambda t, st, a="": f'<table:table-cell table:style-name="{st}"{a}>{q(t)}</table:table-cell>'
    tab = f'<draw:frame draw:style-name="standard" draw:layer="layout" {box(1.4, 4, 20, 4.4)}><table:table>' + '<table:table-column table:style-name="co"/>' * 4 + "".join('<table:table-row table:style-name="ro">' + "".join(cell(t, st) for t in r_) + "</table:table-row>" for r_, st in [(["Region", "2025", "2026", "Change"], "ce1"), (["North", "120", "143", "19 %"], "ce2"), (["South", "95", "101", "6 %"], "ce2")]) + "</table:table></draw:frame>"
    b = '<presentation:footer-decl presentation:name="ftr1">Helios Ltd</presentation:footer-decl>'
    b += pg(1, "dp2", fr("pr1", "title", (1.4, 4, 25.2, 3), q('<text:span text:style-name="w">Results of the year</text:span>')) + fr("prs", "subtitle", (1.4, 7.5, 25.2, 3), q('<text:span text:style-name="w">Helios Ltd</text:span>')))
    b += pg(2, "dp1", fr("pr1", "title", T, q("What we did")) + fr("pr2", "outline", O, tree([(1, text(rnd, 9)), (2, text(rnd, 7)), (2, text(rnd, 16)), (3, text(rnd, 5)), (1, text(rnd, 14)), (4, text(rnd, 5)), (1, text(rnd, 4))])))
    b += pg(3, "dp1", fr("pr1", "title", T, q("Table and picture")) + tab + f'<draw:frame draw:style-name="standard" draw:layer="layout" {box(18, 9, 8, 5)}><draw:image draw:mime-type="image/png">{PIC}</draw:image></draw:frame>')
    b += pg(4, "dp1", fr("pr1", "title", T, q("Shapes")) + sh("g1", (1.5, 4, 6, 3), R, "Gradient") + sh("g2", (9, 4, 6, 3), E, "") + sh("g3", (17, 4, 6, 3), D, "Dashed") + sh("g5", (1.5, 9, 6, 3), R, "Shadow, see-through") + f'<draw:line draw:style-name="g4" draw:layer="layout" svg:x1="9cm" svg:y1="12cm" svg:x2="15cm" svg:y2="9cm"/>'
            + sh("standard", (0, 0, 5, 2), R, "Turned", "").replace(box(0, 0, 5, 2), 'svg:width="5cm" svg:height="2cm" draw:transform="rotate (0.5235987) translate (17cm 12cm)"') + f'<draw:frame draw:style-name="g6" draw:layer="layout" {box(23, 9, 4.4, 4)}><draw:text-box>{q(text(rnd, 9))}</draw:text-box></draw:frame>')
    b += pg(5, "dp1", fr("pr1", "title", T, q("Too much text")) + fr("pr2", "outline", O, tree([(1, text(rnd, 17)) for _ in range(9)])))
    flat(path, "presentation", base, auto, master, b)


def write(d):
    for f, e in ((report, "fodt"), (flyer, "fodt"), (letter, "fodt"), (accounts, "fods"), (slides, "fodp")):
        f(os.path.join(d, f"o-{f.__name__}.{e}"))
