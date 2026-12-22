"""Longer everyday documents in OpenDocument: contract, thesis with contents, notes and index,
leaflet in columns, CV, budget with conditional formatting and charts, and a deck with patterns."""
import os
import random
import zipfile

from large_samples import WORDS
from opendocument import BASE, NS, PIC, flat, h, p, page, pp, style, tp
from samples import columna, escape
from writer import text

Q = chr(34)
OUTLINE = ('<text:outline-style style:name="Outline">' + "".join(
    f'<text:outline-level-style text:level="{i}" style:num-format="1"{f" text:display-levels={Q}{i}{Q}" if i > 1 else ""} style:num-suffix="."><style:list-level-properties text:list-level-position-and-space-mode="label-alignment">'
    f'<style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="{i * .6 + .4:.1f}cm" fo:text-indent="-{i * .6 + .4:.1f}cm" fo:margin-left="{i * .6 + .4:.1f}cm"/></style:list-level-properties></text:outline-level-style>' for i in (1, 2, 3)) + '</text:outline-style>')


def span(t, st):
    return f'<text:span text:style-name="{st}">{t}</text:span>'


def frame(st, x, y, w, hh, inner, n, anchor="paragraph", a=""):
    return f'<draw:frame draw:style-name="{st}" draw:name="Frame{n}" text:anchor-type="{anchor}"{a} svg:x="{x}cm" svg:y="{y}cm" svg:width="{w}cm" svg:height="{hh}cm" draw:z-index="{n}">{inner}</draw:frame>'


IMG = f'<draw:image draw:mime-type="image/png">{PIC}</draw:image>'
NUMBER = '<text:page-number text:select-page="current">1</text:page-number>'


def masters(*v):
    """(name, layout, header, footer, next)."""
    return "".join(f'<style:master-page style:name="{n}" style:page-layout-name="{lay}"{f" style:next-style-name={Q}{nx}{Q}" if nx else ""}>{f"<style:header>{a}</style:header>" if a else ""}{f"<style:footer>{b}</style:footer>" if b else ""}</style:master-page>' for n, lay, a, b, nx in v)


def table(name, widths, rows, st="Cell"):
    """rows: lists of (text or paragraphs, cell style, attributes); the first row repeats."""
    cell = lambda c: "<table:covered-table-cell/>" if c is None else f'<table:table-cell table:style-name="{c[1] or st}" office:value-type="string"{c[2] if len(c) > 2 else ""}>{c[0] if c[0].startswith("<") else p(c[0], "Table_20_Contents")}</table:table-cell>'
    r = [f'<table:table-row table:style-name="{name}.1">{"".join(cell(c if c is None or isinstance(c, tuple) else (c, "")) for c in x)}</table:table-row>' for x in rows]
    return f'<table:table table:name="{name}" table:style-name="{name}">' + "".join(f'<table:table-column table:style-name="{name}.{chr(65 + i)}"/>' for i in range(len(widths))) + f"<table:table-header-rows>{r[0]}</table:table-header-rows>{''.join(r[1:])}</table:table>"


def table_styles(name, widths, align="center", row='style:min-row-height="0.6cm"'):
    return (style(name, "table", f'<style:table-properties style:width="{sum(widths)}cm" table:align="{align}" fo:margin-top="0.2cm" fo:margin-bottom="0.3cm"/>') + style(f"{name}.1", "table-row", f'<style:table-row-properties {row} fo:keep-together="always"/>')
            + "".join(style(f"{name}.{chr(65 + i)}", "table-column", f'<style:table-column-properties style:column-width="{w}cm"/>') for i, w in enumerate(widths)))


COMMON = (style("B", "text", tp('fo:font-weight="bold"')) + style("I", "text", tp('fo:font-style="italic"')) + style("U", "text", tp('style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color"')) + style("Just", "paragraph", pp('fo:text-align="justify"'), "Text_20_body")
          + style("Mid", "paragraph", pp('fo:text-align="center"'), "Text_20_body") + style("Right", "paragraph", pp('fo:text-align="end"'), "Text_20_body") + style("TR", "paragraph", pp('fo:text-align="end"'), "Table_20_Contents") + style("TM", "paragraph", pp('fo:text-align="center"') + tp('fo:font-weight="bold"'), "Table_20_Contents")
          + style("Cell", "table-cell", '<style:table-cell-properties fo:padding="0.1cm" fo:border="0.5pt solid #7f7f7f"/>') + style("Head", "table-cell", '<style:table-cell-properties fo:padding="0.1cm" fo:background-color="#e2efda" fo:border="0.5pt solid #7f7f7f" style:vertical-align="middle"/>') + style("Bare", "table-cell", '<style:table-cell-properties fo:padding="0.1cm" fo:border="none"/>')
          + style("Pic", "graphic", '<style:graphic-properties style:wrap="none" style:vertical-pos="top" style:vertical-rel="paragraph" style:horizontal-pos="center" style:horizontal-rel="paragraph"/>', "Graphics"))


def contract(path):
    """Clauses with outline numbers, a list of letters, tabs with leaders and a table for signing."""
    rnd = random.Random(71)
    lst = ('<text:list-style style:name="Letters">' + "".join(f'<text:list-level-style-number text:level="{i}" style:num-format="{f}" style:num-suffix=")"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.7cm" fo:margin-left="{1 + .7 * i:.1f}cm"/></style:list-level-properties></text:list-level-style-number>' for i, f in [(1, "a"), (2, "i"), (3, "1")]) + "</text:list-style>")
    auto = (COMMON + lst + page("L", margin="2.5cm") + style("Tit", "paragraph", pp('fo:text-align="center" fo:margin-bottom="0.8cm" fo:border-bottom="1pt solid #000000" fo:padding-bottom="0.2cm"') + tp('fo:font-size="18pt" fo:font-weight="bold" fo:letter-spacing="0.05cm" fo:text-transform="uppercase"'), "Standard", ' style:master-page-name="Standard"')
            + style("Item", "paragraph", pp('fo:text-align="justify" fo:margin-bottom="0.1cm"'), "Text_20_body", ' style:list-style-name="Letters"') + style("Party", "paragraph", pp('fo:margin-left="1cm" fo:margin-right="1cm" fo:text-align="justify"'), "Text_20_body")
            + style("Fill", "paragraph", pp("", '<style:tab-stops><style:tab-stop style:position="16cm" style:type="right" style:leader-style="solid" style:leader-text="_"/></style:tab-stops>'), "Text_20_body") + style("Sign", "table-cell", '<style:table-cell-properties fo:padding="0.1cm" fo:border-left="none" fo:border-right="none" fo:border-bottom="none" fo:border-top="0.75pt solid #000000"/>')
            + table_styles("Pay", [7, 4, 4]) + table_styles("Sig", [7.5, 7.5], row='style:row-height="2.2cm"'))
    b = p("Lease of a dwelling", "Tit") + p("Exampleton, 1 December 2026", "Right") + p(span("Together", "B"), "Text_20_body")
    b += p(f'{span("Ana Roy", "B")}, {text(rnd, 20).lower()[:-1]}, the {span("Landlord", "B")}.', "Party") + p(f'{span("Luis Vega", "B")}, {text(rnd, 24).lower()[:-1]}, the {span("Tenant", "B")}.', "Party")
    for i, t in enumerate(["Object", "Term", "Rent", "Deposit", "Costs", "Works", "Use of the dwelling", "End of the lease"]):
        b += h(t, 1)
        for j in range(2 + i % 2):
            b += h(text(rnd, 3)[:-1], 2) + p(text(rnd, 45 + 12 * j) + " " + span(text(rnd, 5), "U"), "Just")
        if i % 3 == 1:
            b += '<text:list text:style-name="Letters">' + "".join(f"<text:list-item>{p(text(rnd, 16), 'Item')}" + (f"<text:list>{''.join(f'<text:list-item>{p(text(rnd, 9), chr(73) + 'tem')}</text:list-item>' for _ in range(2))}</text:list>" if k == 1 else "") + "</text:list-item>" for k in range(4)) + "</text:list>"
        if t == "Rent":
            b += table("Pay", [7, 4, 4], [[(p(x, "TM"), "Head") for x in ("Item", "From", "Amount")]] + [[a, c, (p(d, "TR"), "")] for a, c, d in [("Rent", "January 2027", "850.00 €"), ("Parking", "January 2027", "60.00 €"), ("Community and rubbish collection", "March 2027", "45.50 €")]])
    b += p("Name:<text:tab/>", "Fill") + p("Address:<text:tab/>", "Fill") + p("Signed in duplicate by both parties.", "Mid")
    b += table("Sig", [7.5, 7.5], [[(p("The Landlord", "TM"), "Bare"), (p("The Tenant", "TM"), "Bare")], [(p("Ana Roy", "TM"), "Sign"), (p("Luis Vega", "TM"), "Sign")]])
    flat(path, "text", BASE + OUTLINE, auto, masters(("Standard", "L", p("Lease of a dwelling<text:tab/><text:tab/>Ref. 114", "Header"), p(f"<text:tab/>{NUMBER} / <text:page-count>4</text:page-count>", "Header"), "")), b)


def thesis(path):
    """Cover, contents, chapters with mirrored pages, notes, captions, bibliography and index."""
    rnd = random.Random(72)
    chapters = ["Introduction", "State of the art", "Method", "Results", "Conclusions"]
    lay = lambda n, extra="", fmt="1": page(n, margin="2.5cm", extra=f' style:num-format="{fmt}"{extra}')
    auto = (COMMON + lay("L0") + lay("L1", fmt="i") + lay("L2").replace('<style:page-layout style:name="L2"', '<style:page-layout style:name="L2" style:page-usage="mirrored"') + style("Cover", "paragraph", pp('fo:text-align="center" fo:margin-top="7cm" fo:margin-bottom="1cm"') + tp('fo:font-size="30pt" fo:font-weight="bold"'), "Standard", ' style:master-page-name="First"')
            + style("Front", "paragraph", pp('style:page-number="1"'), "Heading", ' style:master-page-name="Front"') + style("FrontB", "paragraph", pp('fo:break-before="page"'), "Heading") + style("Ch1", "paragraph", pp('style:page-number="1"'), "Heading_20_1", ' style:master-page-name="Main"') + style("Ch", "paragraph", pp('fo:break-before="page"'), "Heading_20_1")
            + style("Quo", "paragraph", pp('fo:margin-left="2cm" fo:margin-right="1cm" fo:text-align="justify"') + tp('fo:font-size="10pt" fo:font-style="italic"'), "Text_20_body") + style("Cap", "paragraph", pp('fo:text-align="center" fo:margin-bottom="0.4cm"') + tp('fo:font-size="10pt" fo:font-style="italic"'), "Standard") + style("Bib", "paragraph", pp('fo:margin-left="1cm" fo:text-indent="-1cm" fo:margin-bottom="0.15cm"'), "Standard")
            + style("Idx", "section", '<style:section-properties><style:columns fo:column-count="2" fo:column-gap="1cm"><style:column style:rel-width="1*" fo:start-indent="0cm" fo:end-indent="0.5cm"/><style:column style:rel-width="1*" fo:start-indent="0.5cm" fo:end-indent="0cm"/></style:columns></style:section-properties>')
            + style("Sec", "section", "<style:section-properties/>") + table_styles("T1", [4, 3, 3, 3]) + style("Top", "table-cell", '<style:table-cell-properties fo:padding="0.08cm" fo:border-left="none" fo:border-right="none" fo:border-top="1.5pt solid #000000" fo:border-bottom="0.75pt solid #000000"/>'))
    toc, body, words, notes, page_ = "", "", {}, 0, 1
    for i, c in enumerate(chapters, 1):
        toc += p(f"{i}. {c}<text:tab/>{page_}", "Contents_20_1")
        body += (f'<text:h text:style-name="Ch1" text:outline-level="1">{c}</text:h>' if i == 1 else f'<text:h text:style-name="Ch" text:outline-level="1">{c}</text:h>') + p(text(rnd, 30), "Quo")
        for j in range(1, 4):
            t = text(rnd, 4)[:-1]
            toc += p(f"{i}.{j}. {t}<text:tab/>{page_}", "Contents_20_2")
            body += h(t, 2)
            for k in range(4):
                notes += 1
                w = rnd.choice(WORDS)
                words.setdefault(w, set()).add(page_)
                kind = "footnote" if notes % 5 else "endnote"
                note = f'<text:note text:id="n{notes}" text:note-class="{kind}"><text:note-citation>{notes if kind == "footnote" else "i"}</text:note-citation><text:note-body>{p(text(rnd, 8 + notes % 20), "Footnote")}</text:note-body></text:note>'
                body += p(f'{text(rnd, 38)}{note} <text:alphabetical-index-mark text:string-value="{w}"/>{text(rnd, 24)}', "Just")
            if j == 1:
                body += p(frame("Pic", 0, 0, 9, 5.6, IMG, 100 + i), "Mid") + p(f'Figure <text:sequence text:ref-name="f{i}" text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">{i}</text:sequence>: {text(rnd, 6)}', "Cap")
            if j == 3:
                body += table("T1", [4, 3, 3, 3], [[(p(x, "TM"), "Top") for x in ("Sample", "n", "Mean", "Error")]] + [[(text(rnd, 1)[:-1], "Bare")] + [(p(f"{rnd.random():.3f}", "TR"), "Bare") for _ in range(3)] for _ in range(4)]) + p(f'Table <text:sequence text:ref-name="t{i}" text:name="Table" text:formula="ooow:Table+1" style:num-format="1">{i}</text:sequence>: {text(rnd, 5)}', "Cap")
            page_ += 1
    b = '<text:sequence-decls><text:sequence-decl text:display-outline-level="0" text:name="Table"/><text:sequence-decl text:display-outline-level="0" text:name="Figure"/></text:sequence-decls>'
    b += p("A thesis about nothing", "Cover") + p("Ana Roy", "Mid") + p("University of Exampleton, 2026", "Mid") + p("Abstract", "Front") + "".join(p(text(rnd, 70), "Just") for _ in range(3))
    b += f'<text:table-of-content text:style-name="Sec" text:protected="true" text:name="Contents1"><text:table-of-content-source text:outline-level="2"><text:index-title-template text:style-name="FrontB">Contents</text:index-title-template></text:table-of-content-source><text:index-body><text:index-title text:style-name="Sec" text:name="Contents1_Head">{p("Contents", "FrontB")}</text:index-title>{toc}</text:index-body></text:table-of-content>'
    b += body + p("Bibliography", "FrontB") + "".join(p(f"[{i}]<text:tab/>Roy, A. ({2000 + i}). {span(text(rnd, 7), 'I')} {text(rnd, 5)}", "Bib") for i in range(1, 19)) + p("Index", "FrontB")
    b += f'<text:section text:style-name="Idx" text:name="Index">{"".join(p(f"{w}, {", ".join(map(str, sorted(v)))}", "Standard") for w, v in sorted(words.items()))}</text:section>'
    flat(path, "text", BASE + OUTLINE, auto, masters(("Standard", "L0", "", "", ""), ("First", "L0", "", "", "Front"), ("Front", "L1", "", p(f"<text:tab/>{NUMBER}", "Header"), ""),
                                                     ("Main", "L2", p('A thesis about nothing<text:tab/><text:tab/><text:chapter text:display="name" text:outline-level="1">Introduction</text:chapter>', "Header"), p(f"<text:tab/>{NUMBER}", "Header"), "")), b)


def leaflet(path):
    """Landscape in three columns, with frames, shapes, a coloured page and a sidebar."""
    rnd = random.Random(73)
    cols = '<style:columns fo:column-count="3" fo:column-gap="1.2cm">' + "".join(f'<style:column style:rel-width="1*" fo:start-indent="{a}cm" fo:end-indent="{b}cm"/>' for a, b in ((0, .4), (.4, .4), (.4, 0))) + "</style:columns>"
    auto = (COMMON + page("L", "29.7cm", "21cm", "1.2cm", ' style:print-orientation="landscape" fo:background-color="#fbf7ee"', False, cols) + style("First", "paragraph", tp('fo:color="#7b2d26"'), "Heading_20_1", ' style:master-page-name="Standard"') + style("H", "paragraph", tp('fo:color="#7b2d26"'), "Heading_20_2") + style("Col", "paragraph", pp('fo:break-before="column"') + tp('fo:color="#7b2d26"'), "Heading_20_1")
            + style("Price", "paragraph", pp('fo:margin-bottom="0.1cm"', '<style:tab-stops><style:tab-stop style:position="8cm" style:type="right" style:leader-style="dotted" style:leader-text="."/></style:tab-stops>'), "Standard") + style("Note", "paragraph", pp('fo:background-color="#7b2d26" fo:padding="0.2cm" fo:border="none" fo:text-align="center" fo:margin-top="0.3cm" fo:margin-bottom="0.3cm"') + tp('fo:color="#ffffff" fo:font-weight="bold"'), "Standard")
            + style("Fr", "graphic", '<style:graphic-properties style:wrap="none" style:vertical-pos="from-top" style:vertical-rel="paragraph" style:horizontal-pos="center" style:horizontal-rel="paragraph" fo:background-color="#f0dfc0" draw:fill="solid" draw:fill-color="#f0dfc0" fo:padding="0.2cm" fo:border="1pt solid #7b2d26" style:shadow="#808080 0.15cm 0.15cm"/>', "Graphics")
            + style("Side", "graphic", '<style:graphic-properties style:wrap="parallel" style:number-wrapped-paragraphs="no-limit" style:vertical-pos="from-top" style:vertical-rel="paragraph" style:horizontal-pos="left" style:horizontal-rel="paragraph" fo:margin-right="0.3cm" fo:margin-bottom="0.1cm" fo:padding="0cm" fo:border="none"/>', "Graphics")
            + style("Star", "graphic", '<style:graphic-properties draw:stroke="solid" svg:stroke-color="#7b2d26" svg:stroke-width="0.05cm" draw:fill="solid" draw:fill-color="#e9b44c" draw:textarea-vertical-align="middle" style:wrap="run-through" style:run-through="foreground" style:vertical-pos="from-top" style:vertical-rel="page" style:horizontal-pos="from-left" style:horizontal-rel="page"/>'))
    b = p(f'<draw:custom-shape text:anchor-type="paragraph" draw:z-index="50" draw:style-name="Star" svg:x="24.5cm" svg:y="15.5cm" svg:width="3.6cm" svg:height="3.6cm"><text:p>New</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="ellipse" draw:enhanced-path="U 10800 10800 10800 10800 0 360 Z N"/></draw:custom-shape>The old bakery', "First")
    b += "".join(p(text(rnd, 42), "Just") for _ in range(2)) + p(frame("Pic", 0, 0, 7.6, 4.75, IMG, 1), "Text_20_body") + p("Open from seven to two", "Note") + "".join(p(text(rnd, 35), "Just") for _ in range(2))
    b += p("Our bread", "Col")
    for i in range(4):
        b += p(text(rnd, 2)[:-1], "H") + p(frame("Side", 0, .1, 2.4, 1.5, IMG, 10 + i) + text(rnd, 34), "Text_20_body")
    b += p("Prices", "Col") + "".join(p(f"{text(rnd, 2)[:-1]}<text:tab/>{rnd.randint(100, 900) / 100:.2f} €", "Price") for _ in range(14))
    b += p(frame("Fr", 0, .4, 7, 2.6, f'<draw:text-box fo:min-height="2.6cm">{p(span("Orders", "B"), "Mid")}{p(text(rnd, 12), "Text_20_body")}</draw:text-box>', 30), "Text_20_body") + p(text(rnd, 24), "Text_20_body")
    flat(path, "text", BASE, auto, masters(("Standard", "L", "", "", "")), b)


def resume(path):
    """A CV with a coloured frame down the side of the page and the text beside it."""
    rnd = random.Random(74)
    auto = (COMMON + page("L", margin="1.5cm", hf=False) + style("Name", "paragraph", pp('fo:margin-left="6.6cm"') + tp('fo:font-size="26pt" fo:color="#264653"'), "Standard", ' style:master-page-name="Standard"') + style("Sec", "paragraph", pp('fo:margin-left="6.6cm" fo:margin-top="0.4cm" fo:margin-bottom="0.1cm" fo:border-bottom="1pt solid #2a9d8f" fo:keep-with-next="always"') + tp('fo:font-weight="bold" fo:color="#2a9d8f"'), "Standard")
            + style("Txt", "paragraph", pp('fo:margin-left="6.6cm" fo:margin-bottom="0.1cm" fo:text-align="justify"') + tp('fo:font-size="10pt"'), "Standard") + style("Job", "paragraph", pp('fo:margin-left="6.6cm" fo:margin-top="0.15cm"', '<style:tab-stops><style:tab-stop style:position="11.4cm" style:type="right"/></style:tab-stops>') + tp('fo:font-size="11pt" fo:font-weight="bold"'), "Standard")
            + style("W", "paragraph", pp('fo:margin-bottom="0.15cm"') + tp('fo:color="#ffffff" fo:font-size="10pt"'), "Standard") + style("WT", "paragraph", pp('fo:margin-top="0.4cm" fo:margin-bottom="0.15cm" fo:border-bottom="0.5pt solid #ffffff"') + tp('fo:color="#ffffff" fo:font-weight="bold"'), "Standard")
            + style("Bar", "graphic", '<style:graphic-properties style:wrap="run-through" style:run-through="background" style:vertical-pos="from-top" style:vertical-rel="page" style:horizontal-pos="from-left" style:horizontal-rel="page" fo:background-color="#264653" draw:fill="solid" draw:fill-color="#264653" fo:padding="0.7cm" fo:border="none"/>', "Graphics"))
    side = p(frame("Pic", 0, 0, 4, 2.5, IMG, 3), "W") + "".join(p(a, "WT") + "".join(p(x, "W") for x in v) for a, v in [("Contact", ["000 000 000", "ana@example.com", "Exampleton"]), ("Languages", ["English ●●●●●", "Catalan ●●●●○", "Esperanto ●●○○○"]), ("Tools", [text(rnd, 2)[:-1] for _ in range(6)])])
    b = p(frame("Bar", 0, 0, 7.2, 29.7, f"<draw:text-box>{side}</draw:text-box>", 1) + "Ana Roy", "Name") + p("Designer of made-up things", "Txt") + p("Profile", "Sec") + p(text(rnd, 50), "Txt") + p("Experience", "Sec")
    for y in (2022, 2019, 2015, 2011):
        b += p(f"{text(rnd, 3)[:-1]}<text:tab/>{y} – {y + 3}", "Job") + p(text(rnd, 36), "Txt")
    b += p("Education", "Sec") + "".join(p(f"{text(rnd, 4)[:-1]}<text:tab/>{y}", "Job") + p(text(rnd, 8), "Txt") for y in (2010, 2008)) + p("Interests", "Sec") + p(text(rnd, 22), "Txt")
    flat(path, "text", BASE, auto, masters(("Standard", "L", "", "", "")), b)


def chart(kind, title, ranges, labels, w, hh, data):
    """A chart as an object: kind is bar, line or circle; ranges are the ones of the series."""
    auto = ('<style:style style:name="ch" style:family="chart"><style:graphic-properties draw:stroke="none" draw:fill-color="#ffffff"/></style:style><style:style style:name="pl" style:family="chart"><style:chart-properties chart:data-label-number="' + ("percentage" if kind == "circle" else "none") + '"/></style:style>'
            '<style:style style:name="ax" style:family="chart"><style:chart-properties chart:display-label="true"/><style:graphic-properties svg:stroke-color="#b3b3b3"/><style:text-properties fo:font-size="9pt"/></style:style><style:style style:name="gr" style:family="chart"><style:graphic-properties svg:stroke-color="#d9d9d9"/></style:style><style:style style:name="ti" style:family="chart"><style:text-properties fo:font-size="13pt"/></style:style>'
            + "".join(f'<style:style style:name="s{i}" style:family="chart"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.07cm" svg:stroke-color="{c}" draw:fill="solid" draw:fill-color="{c}"/></style:style>' for i, c in enumerate(["#2a9d8f", "#e76f51", "#e9c46a", "#264653", "#8ab17d"])))
    size = f'svg:width="{w}cm" svg:height="{hh}cm"'
    axes = '<chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="ax">' + (f'<chart:categories table:cell-range-address="{labels}"/>' if labels else "") + '</chart:axis><chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="ax"><chart:grid chart:style-name="gr" chart:class="major"/></chart:axis>'
    ser = "".join(f'<chart:series chart:style-name="s{i}" chart:values-cell-range-address="{v}" chart:label-cell-address="{n}" chart:class="chart:{kind}">' + (f'{"".join(f"<chart:data-point chart:style-name={Q}s{k}{Q}/>" for k in range(4))}' if kind == "circle" else f'<chart:data-point chart:repeated="{len(data)}"/>') + "</chart:series>" for i, (n, v) in enumerate(ranges))
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<office:document-content {NS} xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:chart><chart:chart {size} chart:class="chart:{kind}" chart:style-name="ch">'
            f'<chart:title chart:style-name="ti"><text:p>{title}</text:p></chart:title><chart:legend chart:legend-position="end"/><chart:plot-area chart:style-name="pl" chart:data-source-has-labels="both">{axes}{ser}</chart:plot-area></chart:chart></office:chart></office:body></office:document-content>')


def budget(path):
    """An ODS package: styles, conditional formatting of every kind, two charts, print titles."""
    rnd = random.Random(75)
    months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    cs = lambda n, props="", ds="", parent="Default": f'<style:style style:name="{n}" style:family="table-cell" style:parent-style-name="{parent}"{f" style:data-style-name={Q}{ds}{Q}" if ds else ""}>{props}</style:style>'
    cp = lambda a: f"<style:table-cell-properties {a}/>"
    hair = 'fo:border-bottom="0.5pt solid #d9d9d9"'
    data = ('<number:number-style style:name="N0P0" style:volatile="true"><number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/></number:number-style><number:number-style style:name="N0"><style:text-properties fo:color="#ff0000"/><number:text>-</number:text><number:number number:decimal-places="0" number:min-integer-digits="1" number:grouping="true"/><style:map style:condition="value()&gt;=0" style:apply-style-name="N0P0"/></number:number-style>'
            '<number:percentage-style style:name="N1"><number:number number:decimal-places="1" number:min-integer-digits="1"/><number:text> %</number:text></number:percentage-style>')
    auto = (data + "".join(style(n, "table-column", f'<style:table-column-properties style:column-width="{w}cm"/>') for n, w in [("a", 5), ("m", 1.55), ("t", 2.1)]) + style("ro", "table-row", '<style:table-row-properties style:row-height="0.5cm" style:use-optimal-row-height="true"/>') + style("rh", "table-row", '<style:table-row-properties style:row-height="0.9cm" style:use-optimal-row-height="false"/>')
            + style("ta", "table", '<style:table-properties table:display="true"/>', extra=' style:master-page-name="Default"') + style("gr", "graphic", '<style:graphic-properties draw:stroke="none" draw:fill="none"/>')
            + cs("ti", tp('fo:font-size="16pt" fo:font-weight="bold" fo:color="#264653"')) + cs("he", cp('fo:background-color="#264653" style:vertical-align="middle"') + pp('fo:text-align="center"') + tp('fo:color="#ffffff" fo:font-weight="bold"')) + cs("gp", cp('fo:background-color="#d8ebe8"') + tp('fo:font-weight="bold"')) + cs("nm", cp(hair) + pp('fo:margin-left="0.35cm"')) + cs("nu", cp(hair), "N0") + cs("pc", cp(hair), "N1")
            + cs("su", cp('fo:background-color="#d8ebe8" fo:border-top="0.75pt solid #264653"') + tp('fo:font-weight="bold"'), "N0") + cs("to", cp('fo:border-top="1.5pt solid #264653" fo:border-bottom="2.5pt double #264653"') + tp('fo:font-weight="bold"'), "N0"))
    base = ('<style:default-style style:family="table-cell"><style:paragraph-properties style:tab-stop-distance="1.25cm"/><style:text-properties style:font-name="Liberation Sans" fo:font-size="9pt" fo:language="en" fo:country="US"/></style:default-style><style:style style:name="Default" style:family="table-cell"/>'
            + cs("Bad", cp('fo:background-color="#ffc7ce"') + tp('fo:color="#9c0006"')) + cs("Good", cp('fo:background-color="#c6efce"') + tp('fo:color="#006100"')))
    t = lambda x, st="", a="": f'<table:table-cell{f" table:style-name={Q}{st}{Q}" if st else ""} office:value-type="string"{a}><text:p>{escape(x)}</text:p></table:table-cell>'
    v = lambda x, st, f="": f'<table:table-cell table:style-name="{st}"{f" table:formula={Q}of:={f}{Q}" if f else ""} office:value-type="{"percentage" if st == "pc" else "float"}" office:value="{x}"><text:p>{x}</text:p></table:table-cell>'
    row = lambda c, st="ro": f'<table:table-row table:style-name="{st}">{c}</table:table-row>'
    rows, n, subs, sums = "", 4, [], []
    for g, items in [("Income", ["Fees", "Grants", "Sales"]), ("Staff", ["Wages", "Training"]), ("Premises", ["Rent", "Power", "Cleaning"]), ("Events", ["Concert", "Fair", "Printing"])]:
        rows += row(t(g, "gp") + '<table:table-cell table:style-name="gp" table:number-columns-repeated="14"/>')
        first, acc = n + 1, [0] * 12
        inner = ""
        for x in items:
            n += 1
            vals = [rnd.randint(50, 1500) * (2 if g == "Income" else -1) for _ in months]
            acc = [a + b for a, b in zip(acc, vals)]
            inner += row(t(x, "nm") + "".join(v(y, "nu") for y in vals) + v(sum(vals), "nu", f"SUM([.B{n}:.M{n}])") + v(round(rnd.random() / 2, 4), "pc"))
        n += 1
        rows += f"<table:table-row-group>{inner}</table:table-row-group>" + row(t(f"Total {g.lower()}", "su") + "".join(v(y, "su", f"SUM([.{columna(i + 1)}{first}:.{columna(i + 1)}{n - 1}])") for i, y in enumerate(acc + [sum(acc)])) + '<table:table-cell table:style-name="su"/>')
        subs.append(n)
        sums.append(acc)
        n += 1
    balance = [sum(c) for c in zip(*sums)]
    rows += row(t("Balance", "to") + "".join(v(y, "to", "+".join(f"[.{columna(i + 1)}{k}]" for k in subs)) for i, y in enumerate(balance + [sum(balance)])))
    cf = lambda rng, x: f'<calcext:conditional-format calcext:target-range-address="{rng}">{x}</calcext:conditional-format>'
    entry = lambda k, val, c="": f'<calcext:{"color-scale-entry" if c else "formatting-entry"} calcext:value="{val}" calcext:type="{k}"{f" calcext:color={Q}{c}{Q}" if c else ""}/>'
    first = f"Budget.B{n}"
    fmts = "<calcext:conditional-formats>" + cf(f"Budget.B{n}:Budget.M{n}", f'<calcext:condition calcext:apply-style-name="Bad" calcext:value="&lt;0" calcext:base-cell-address="{first}"/><calcext:condition calcext:apply-style-name="Good" calcext:value="&gt;=0" calcext:base-cell-address="{first}"/>')
    fmts += cf("Budget.B5:Budget.M7", f'<calcext:color-scale>{entry("minimum", 0, "#f8696b")}{entry("percentile", 50, "#ffeb84")}{entry("maximum", 0, "#63be7b")}</calcext:color-scale>') + cf(f"Budget.O5:Budget.O{n - 1}", f'<calcext:data-bar calcext:max-length="90" calcext:min-length="0" calcext:negative-color="#ff0000" calcext:positive-color="#2a9d8f" calcext:axis-color="#000000">{entry("auto-minimum", 0)}{entry("auto-maximum", 0)}</calcext:data-bar>')
    fmts += cf("Budget.N10:Budget.N11", f'<calcext:icon-set calcext:icon-set-type="3Arrows">{entry("percent", 0)}{entry("percent", 33)}{entry("percent", 67)}</calcext:icon-set>') + "</calcext:conditional-formats>"
    obj = lambda k, x, w: f'<draw:frame draw:style-name="gr" draw:name="Chart{k}" draw:z-index="{k}" table:end-cell-address="Budget.{x[1]}{n + 17}" table:end-x="0cm" table:end-y="0cm" svg:width="{w}cm" svg:height="7.5cm" svg:x="0cm" svg:y="0.3cm"><draw:object xlink:href="./Object {k}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>'
    c1 = chart("bar", "Balance by month", [(f"Budget.A{n}", f"Budget.B{n}:Budget.M{n}")], "Budget.B3:Budget.M3", 12.8, 7.5, balance)
    c2 = chart("line", "Income and staff", [(f"Budget.A{subs[0]}", f"Budget.B{subs[0]}:Budget.M{subs[0]}"), (f"Budget.A{subs[1]}", f"Budget.B{subs[1]}:Budget.M{subs[1]}")], "Budget.B3:Budget.M3", 12, 7.5, balance)
    b = ('<table:table table:name="Budget" table:style-name="ta"><table:table-column table:style-name="a"/><table:table-column table:style-name="m" table:number-columns-repeated="12"/><table:table-column table:style-name="t" table:number-columns-repeated="2"/>' + row(t("Budget of the association", "ti")) + row("<table:table-cell/>")
         + f'<table:table-header-rows>{row("".join(t(x, "he") for x in ["Item", *months, "Total", "Share"]), "rh")}</table:table-header-rows>' + rows + row("<table:table-cell/>") + row(f'<table:table-cell>{obj(1, "AG", 12.8)}</table:table-cell><table:table-cell table:number-columns-repeated="6"/><table:table-cell>{obj(2, "HO", 12)}</table:table-cell>') + fmts + "</table:table>")
    region = lambda k, x: f"<style:region-{k}><text:p>{x}</text:p></style:region-{k}>"
    lay = page("pm", "29.7cm", "21cm", "1.5cm", ' style:print-orientation="landscape" style:scale-to-X="1" style:scale-to-Y="0" style:table-centering="horizontal"')
    master = '<style:master-page style:name="Default" style:page-layout-name="pm"><style:header>' + region("left", "The association") + region("right", "<text:sheet-name>x</text:sheet-name>") + "</style:header><style:footer><text:p>Page <text:page-number>1</text:page-number></text:p></style:footer></style:master-page>"
    head = f'<?xml version="1.0" encoding="UTF-8"?>\n<office:document-%s {NS}>'
    mani = '<manifest:file-entry manifest:full-path="{}" manifest:media-type="{}"/>'
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr(zipfile.ZipInfo("mimetype"), "application/vnd.oasis.opendocument.spreadsheet", zipfile.ZIP_STORED)
        z.writestr("content.xml", head % "content" + f"<office:automatic-styles>{auto}</office:automatic-styles><office:body><office:spreadsheet>{b}</office:spreadsheet></office:body></office:document-content>")
        z.writestr("styles.xml", head % "styles" + f"<office:styles>{base}</office:styles><office:automatic-styles>{lay}</office:automatic-styles><office:master-styles>{master}</office:master-styles></office:document-styles>")
        z.writestr("Object 1/content.xml", c1)
        z.writestr("Object 2/content.xml", c2)
        z.writestr("META-INF/manifest.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">' + mani.format("/", "application/vnd.oasis.opendocument.spreadsheet") + mani.format("content.xml", "text/xml") + mani.format("styles.xml", "text/xml")
                   + "".join(mani.format(f"Object {k}/", "application/vnd.oasis.opendocument.chart") + mani.format(f"Object {k}/content.xml", "text/xml") for k in (1, 2)) + "</manifest:manifest>")


def deck(path):
    """A deck whose master has a pattern, with bitmap, hatch and gradient fills."""
    rnd = random.Random(76)
    grads = [("linear", 30), ("axial", 0), ("radial", 0), ("ellipsoid", 45), ("square", 20), ("rectangular", 0)]
    hatches = [("single", 0), ("single", 450), ("double", 450), ("triple", 0)]
    defs = "".join(f'<draw:gradient draw:name="G{i}" draw:style="{k}" draw:cx="50%" draw:cy="50%" draw:start-color="#264653" draw:end-color="#e9c46a" draw:start-intensity="100%" draw:end-intensity="100%" draw:angle="{a}deg" draw:border="10%"/>' for i, (k, a) in enumerate(grads))
    defs += "".join(f'<draw:hatch draw:name="H{i}" draw:style="{k}" draw:color="#2a9d8f" draw:distance="0.25cm" draw:rotation="{a}"/>' for i, (k, a) in enumerate(hatches)) + f'<draw:fill-image draw:name="Tile">{PIC}</draw:fill-image>'
    defs += '<draw:stroke-dash draw:name="Dash" draw:style="rect" draw:dots1="1" draw:dots1-length="0.4cm" draw:distance="0.2cm"/><draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>'
    none = 'draw:stroke="none" draw:fill="none" draw:auto-grow-height="false"'
    base = (defs + '<style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465a4" draw:fill-color="#729fcf"/><style:text-properties style:font-name="Liberation Sans" fo:font-size="18pt" fo:language="en" fo:country="US"/></style:default-style>'
            + style("standard", "graphic", '<style:graphic-properties draw:stroke="solid" svg:stroke-width="0cm" draw:fill="solid" draw:textarea-horizontal-align="justify" draw:textarea-vertical-align="middle" draw:auto-grow-height="false" fo:padding="0.2cm" fo:wrap-option="wrap"/>')
            + style("Main-title", "presentation", f'<style:graphic-properties {none} draw:textarea-vertical-align="middle"/>' + tp('fo:font-size="36pt" fo:font-weight="bold" fo:color="#264653"')) + style("Main-subtitle", "presentation", f'<style:graphic-properties {none} draw:textarea-vertical-align="middle"/>' + tp('fo:font-size="24pt"'))
            + style("Main-outline1", "presentation", f'<style:graphic-properties {none}><text:list-style style:name="Main-outline1">' + "".join(f'<text:list-level-style-bullet text:level="{i}" text:bullet-char="{"■–•"[i - 1]}"><style:list-level-properties text:space-before="{.7 * (i - 1):.1f}cm" text:min-label-width="0.7cm"/><style:text-properties style:font-name="Liberation Sans" fo:color="#e76f51" fo:font-size="60%"/></text:list-level-style-bullet>' for i in (1, 2, 3)) + "</text:list-style></style:graphic-properties>" + pp('fo:margin-bottom="0.35cm"') + tp('fo:font-size="24pt"'))
            + "".join(style(f"Main-outline{i}", "presentation", tp(f'fo:font-size="{z}pt"'), f"Main-outline{i - 1}") for i, z in ((2, 20), (3, 18))))
    auto = (page("PM", "33.867cm", "19.05cm", "0cm", hf=False) + style("Back", "drawing-page", '<style:drawing-page-properties draw:background-size="border" draw:fill="hatch" draw:fill-hatch-name="H1" draw:fill-hatch-solid="true" draw:fill-color="#f4f9f8"/>')
            + style("dp", "drawing-page", '<style:drawing-page-properties presentation:background-visible="true" presentation:background-objects-visible="true" presentation:display-page-number="true" presentation:display-footer="false" presentation:display-date-time="false"/>')
            + style("dpg", "drawing-page", '<style:drawing-page-properties draw:fill="gradient" draw:fill-gradient-name="G0" presentation:background-visible="true" presentation:background-objects-visible="false"/>') + style("dpb", "drawing-page", '<style:drawing-page-properties draw:fill="bitmap" draw:fill-image-name="Tile" style:repeat="stretch" presentation:background-visible="true" presentation:background-objects-visible="false"/>')
            + style("sheet", "graphic", '<style:graphic-properties draw:stroke="none" draw:fill-color="#ffffff"/>', "standard") + style("num", "presentation", f"<style:graphic-properties {none}/>" + pp('fo:text-align="end"') + tp('fo:font-size="12pt"')) + style("pt", "presentation", "", "Main-title") + style("po", "presentation", "", "Main-outline1") + style("W", "text", tp('fo:color="#ffffff"')) + style("C", "paragraph", pp('fo:text-align="center"'))
            + "".join(style(f"g{i}", "graphic", f'<style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G{i}"/>' + tp('fo:color="#ffffff" fo:font-size="14pt"'), "standard") for i in range(6)) + "".join(style(f"h{i}", "graphic", f'<style:graphic-properties draw:fill="hatch" draw:fill-hatch-name="H{i}"{" draw:fill-hatch-solid=" + Q + "true" + Q + " draw:fill-color=" + Q + "#ffe699" + Q if i == 2 else ""}/>', "standard") for i in range(4))
            + style("b1", "graphic", '<style:graphic-properties draw:fill="bitmap" draw:fill-image-name="Tile" style:repeat="repeat" draw:fill-image-width="2cm" draw:fill-image-height="1.25cm"/>', "standard") + style("b2", "graphic", '<style:graphic-properties draw:fill="bitmap" draw:fill-image-name="Tile" style:repeat="stretch"/>', "standard")
            + style("step", "graphic", '<style:graphic-properties draw:stroke="none" draw:fill-color="#2a9d8f"/>' + tp('fo:color="#ffffff" fo:font-size="16pt"'), "standard") + style("arr", "graphic", '<style:graphic-properties draw:stroke="dash" draw:stroke-dash="Dash" svg:stroke-width="0.1cm" svg:stroke-color="#e76f51" draw:marker-end="Arrow" draw:marker-end-width="0.5cm"/>', "standard"))
    at = lambda x, y, w, hh: f'svg:x="{x}cm" svg:y="{y}cm" svg:width="{w}cm" svg:height="{hh}cm"'
    fr = lambda st, cls, b, x, a="": f'<draw:frame presentation:style-name="{st}" draw:layer="layout" {at(*b)} presentation:class="{cls}"{a}><draw:text-box>{x}</draw:text-box></draw:frame>'
    para = lambda t: f'<text:p text:style-name="C">{t}</text:p>'
    shape = lambda st, b, t="", kind="rectangle", path_="M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N": f'<draw:custom-shape draw:style-name="{st}" draw:layer="layout" {at(*b)}>{para(t)}<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="{kind}" draw:enhanced-path="{path_}"/></draw:custom-shape>'
    T, O = (2, 1, 29.8, 2.6), (2, 4.2, 29.8, 12.4)
    hold = ' presentation:placeholder="true"'
    master = ('<draw:layer-set><draw:layer draw:name="layout"/><draw:layer draw:name="background"/><draw:layer draw:name="backgroundobjects"/></draw:layer-set><style:master-page style:name="Main" style:page-layout-name="PM" draw:style-name="Back">' + shape("sheet", (1.2, .8, 31.4, 17.4)).replace('"layout"', '"backgroundobjects"')
              + fr("Main-title", "title", T, "", hold) + fr("Main-outline1", "outline", O, "", hold) + fr("num", "page-number", (26, 17, 6, 1), "<text:p><text:page-number>&lt;number&gt;</text:page-number></text:p>") + "</style:master-page>")
    pages, k = "", 0
    for st, x in [
        ("dpg", fr("pt", "title", (3, 6, 27.8, 4), f"<text:p>{span('The association in figures', 'W')}</text:p>")),
        ("dp", fr("pt", "title", T, "<text:p>Agenda</text:p>") + fr("po", "outline", O, "".join("<text:list><text:list-item>" * lv + f"<text:p>{text(rnd, 7)}</text:p>" + "</text:list-item></text:list>" * lv for lv in (1, 2, 2, 1, 1, 3, 1)))),
        ("dp", fr("pt", "title", T, "<text:p>Gradients and hatches</text:p>") + "".join(shape(f"g{i}", (2 + 5 * i, 4.2, 4.6, 3.6), grads[i][0]) for i in range(6)) + "".join(shape(f"h{i}", (2 + 5 * i, 8.4, 4.6, 3.6)) for i in range(4)) + shape("b1", (2, 12.6, 9.6, 3.8)) + shape("b2", (12, 12.6, 9.6, 3.8))),
        ("dp", fr("pt", "title", T, "<text:p>Steps</text:p>") + "".join(shape("step", (2 + 7.7 * i, 7, 5.6, 3.4), t, "ellipse" if i % 2 else "rectangle", "U 10800 10800 10800 10800 0 360 Z N" if i % 2 else "M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N") for i, t in enumerate(["Ask", "Decide", "Do", "Review"]))
         + "".join(f'<draw:line draw:style-name="arr" draw:layer="layout" svg:x1="{7.7 * i + 7.7:.1f}cm" svg:y1="8.7cm" svg:x2="{7.7 * i + 9.6:.1f}cm" svg:y2="8.7cm"/>' for i in range(3))),
        ("dpb", shape("step", (9, 7, 15.8, 5), "Thank you")),
    ]:
        k += 1
        pages += f'<draw:page draw:name="page{k}" draw:style-name="{st}" draw:master-page-name="Main">{x}</draw:page>'
    flat(path, "presentation", base, auto, master, pages)


def write(d):
    for f, e in ((contract, "fodt"), (thesis, "fodt"), (leaflet, "fodt"), (resume, "fodt"), (budget, "ods"), (deck, "fodp")):
        f(os.path.join(d, f"f-{f.__name__}.{e}"))
