"""What is used less, one of each: for the round trips of `tools/roundtrip.py`, where a text says what it has."""
import os

from writer import TAB, borders, docx, field, jc, numbering, p, r, ref, s, sect, shade, styles, tbl, tc, tr

HIM = 'w:author="Ana Roy" w:date="2026-12-01T09:00:00Z"'


def letters(path):
    v = [(f"underline {u}", f'<w:u w:val="{u}" w:color="C00000"/>') for u in ("thick", "dotted", "dash", "dotDash", "dotDotDash", "dashLong", "wavyDouble", "wavyHeavy", "dashedHeavy", "dottedHeavy")]
    v += [(f"highlight {c}", f'<w:highlight w:val="{c}"/>') for c in ("green", "darkBlue", "lightGray")]
    v += [(f"mark {e}", f'<w:em w:val="{e}"/>') for e in ("dot", "comma", "circle", "underDot")]
    v += [("embossed", "<w:emboss/>"), ("engraved", "<w:imprint/>"), ("outlined", "<w:outline/>"), ("shadowed", "<w:shadow/>"), ("boxed", '<w:bdr w:val="double" w:sz="6" w:space="1" w:color="4472C4"/>'),
          ("no proofing", "<w:noProof/>"), ("French", '<w:lang w:val="fr-FR"/>'), ("kerned", '<w:kern w:val="28"/>'), ("half wide", '<w:w w:val="50"/>'), ("lowered", '<w:position w:val="-8"/>'),
          ("hidden", "<w:vanish/>"), ("struck red", '<w:strike/><w:color w:val="FF0000"/>'), ("strong style", '<w:rStyle w:val="Strong"/>'), ("not bold in strong", '<w:rStyle w:val="Strong"/><w:b w:val="0"/>'),
          ("caps in superscript", '<w:caps/><w:vertAlign w:val="superscript"/>'), ("white on black", '<w:color w:val="FFFFFF"/>' + shade("000000"))]
    d = "".join(p(r("Letters ") + r(t, pr) + r(" and after")) for t, pr in v)
    d += p(r("Theme colour", '<w:color w:val="4472C4" w:themeColor="accent1"/>') + r(" symbol ") + '<w:r><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>' + r("a\u00a0hard space, a\u2011hard hyphen, a so\u00adft one, \u2003an em space"))
    d += p('<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="center"/><w:hps w:val="10"/><w:hpsRaise w:val="20"/><w:hpsBaseText w:val="22"/><w:lid w:val="ja-JP"/></w:rubyPr>'
           f'<w:rt>{r("kana")}</w:rt><w:rubyBase>{r("base")}</w:rubyBase></w:ruby></w:r>')
    d += p(r("All bold and big", '<w:b/><w:sz w:val="40"/>'), "<w:rPr><w:b/><w:sz w:val=\"40\"/></w:rPr>")
    docx(path, d + sect(), styles(extra='<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/><w:color w:val="1F3864"/></w:rPr></w:style>'))


def paragraphs(path):
    side = lambda n, k="single": f'<w:{n} w:val="{k}" w:sz="12" w:space="4" w:color="C00000"/>'
    v = [("Space of its own before and after", '<w:spacing w:before="100" w:beforeAutospacing="1" w:after="100" w:afterAutospacing="1"/>'), ("Not split, not hyphenated, no numbers of line", "<w:keepLines/><w:suppressLineNumbers/><w:suppressAutoHyphens/>"),
         ("Widows allowed", '<w:widowControl w:val="0"/>'), ("Between borders, one", f'<w:pBdr>{side("top")}{side("bottom")}{side("between")}</w:pBdr>'), ("Between borders, two", f'<w:pBdr>{side("top")}{side("bottom")}{side("between")}</w:pBdr>'),
         ("Dashed all around", '<w:pBdr>' + "".join(side(n, "dashed") for n in ("top", "left", "bottom", "right")) + "</w:pBdr>"), ("Triple above", f'<w:pBdr>{side("top", "triple")}</w:pBdr>'),
         ("Level 3 of the outline without style", '<w:outlineLvl w:val="2"/>'), ("Negative indents", '<w:ind w:left="-400" w:right="-300" w:firstLine="200"/>'), ("Text distributed", jc("distribute")),
         ("Frame of Word", '<w:framePr w:w="3000" w:h="900" w:hRule="exact" w:hSpace="180" w:wrap="around" w:vAnchor="page" w:hAnchor="page" w:x="7500" w:y="1200"/>'),
         ("Shaded with a pattern", '<w:shd w:val="pct25" w:color="FF0000" w:fill="FFFF00"/>'), ("From right to left", "<w:bidi/>"), ("Contextual spacing", '<w:contextualSpacing/><w:spacing w:before="300" w:after="300"/>')]
    d = "".join(p(t, pr) for t, pr in v)
    d += p(r("Tabs") + TAB + r("bar") + TAB + r("middle dot") + TAB + r("heavy"), '<w:tabs><w:tab w:val="bar" w:pos="1000"/><w:tab w:val="left" w:pos="2000"/><w:tab w:val="right" w:leader="middleDot" w:pos="5000"/><w:tab w:val="right" w:leader="heavy" w:pos="8000"/></w:tabs>')
    d += p("From the style, without the tab of it", s("Mine") + '<w:tabs><w:tab w:val="clear" w:pos="3000"/></w:tabs>') + p("Style with its next and its borders", s("Mine"))
    docx(path, d + sect(), styles(extra='<w:style w:type="paragraph" w:customStyle="1" w:styleId="Mine"><w:name w:val="My own"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:link w:val="MineC"/><w:uiPriority w:val="9"/><w:qFormat/>'
                                  f'<w:pPr><w:pBdr>{side("bottom")}</w:pBdr><w:tabs><w:tab w:val="right" w:pos="3000"/></w:tabs><w:spacing w:before="200"/><w:jc w:val="right"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>'))


def lists(path):
    kinds = [("decimalZero", "%1.", ""), ("ordinal", "%1", ""), ("cardinalText", "%1:", ""), ("upperLetter", "(%1)", '<w:suff w:val="space"/>'), ("lowerRoman", "Part %1 -", '<w:suff w:val="nothing"/>'), ("none", "Always", ""),
             ("decimalEnclosedCircle", "%1", ""), ("bullet", "✓", ""), ("ordinalText", "%1", ""), ("hebrew1", "%1", ""), ("numberInDash", "%1", "")]
    lvl = lambda i, k, t, extra="", left=720, look="", al="left", st=1: (f'<w:lvl w:ilvl="{i}"><w:start w:val="{st}"/><w:numFmt w:val="{k}"/>{extra}<w:lvlText w:val="{t}"/><w:lvlJc w:val="{al}"/>'
                                                                        f'<w:pPr><w:ind w:left="{left}" w:hanging="360"/></w:pPr>{look and f"<w:rPr>{look}</w:rPr>"}</w:lvl>')
    ab, d = [], ""
    for k, t, extra in kinds:
        ab.append(lvl(0, k, t, extra))
        for n in range(3):
            d += p(f"{k} {n + 1}", f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{20 + len(ab)}"/></w:numPr>')
    # Three levels: the third one does not start again, and legal numbering.
    ab.append(lvl(0, "upperRoman", "%1.", look="<w:b/>") + lvl(1, "decimal", "%1.%2", "<w:isLgl/>", 1440, '<w:i/><w:color w:val="00B050"/>') + lvl(2, "lowerLetter", "%3)", '<w:lvlRestart w:val="0"/>', 2160, al="right", st=3))
    n = 20 + len(ab)
    for l, t in [(0, "one"), (1, "one one"), (2, "c"), (2, "d"), (1, "one two"), (2, "e, not c"), (0, "two"), (2, "f, without its second level")]:
        d += p(f"Levels: {t}", f'<w:numPr><w:ilvl w:val="{l}"/><w:numId w:val="{n}"/></w:numPr>')
    d += p("A paragraph between, without number")
    d += p("The list goes on", f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{n}"/></w:numPr>')
    d += p("Starts at seven", f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{n + 1}"/></w:numPr>') + p("Eight", f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{n + 1}"/></w:numPr>')
    num = f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{n}"/></w:numPr>'
    d += p(r("Bold text and mark", "<w:b/>"), num + "<w:rPr><w:b/></w:rPr>") + p(r("Bold text, mark not", "<w:b/>"), num) + p(r("Red mark, text not"), num + '<w:rPr><w:color w:val="FF0000"/></w:rPr>')
    m = f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="21"/></w:numPr>'
    d += p(r("Bold, italic and big, with its mark", '<w:b/><w:i/><w:sz w:val="32"/>'), m + '<w:rPr><w:b/><w:i/><w:sz w:val="32"/></w:rPr>')
    d += p("Numbered by its style", s("Item")) + p("Again", s("Item")) + p("Of that style, without number", s("Item") + '<w:numPr><w:numId w:val="0"/></w:numPr>') + p("With its own indent", s("Item") + '<w:ind w:left="2000" w:hanging="700"/>')
    x = numbering().replace("</w:abstractNum><w:num ", "</w:abstractNum>" + "".join(f'<w:abstractNum w:abstractNumId="{20 + i}"><w:multiLevelType w:val="multilevel"/>{a}</w:abstractNum>' for i, a in enumerate(ab)) + "<w:num ", 1)
    x = x.replace("</w:numbering>", "".join(f'<w:num w:numId="{21 + i}"><w:abstractNumId w:val="{20 + i}"/></w:num>' for i in range(len(ab)))
                  + f'<w:num w:numId="{n + 1}"><w:abstractNumId w:val="{n - 1}"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="7"/></w:lvlOverride></w:num></w:numbering>')
    docx(path, d + sect(), styles(extra='<w:style w:type="paragraph" w:styleId="Item"><w:name w:val="List Number"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style>'), num=x)


def tables(path):
    grid = '<w:tblStyle w:val="TableGrid"/>'
    inner = tbl([900, 900], [tr([tc("a", 900), tc("b", 900)])]) + p("after the inner one")
    d = p("Nested, with text around") + tbl([3000, 3000], [tr([tc("before", 3000) .replace("</w:tc>", inner + "</w:tc>"), tc("side", 3000)])])
    v, c = lambda k="": f'<w:vMerge w:val="{k}"/>' if k else "<w:vMerge/>", lambda n: f'<w:gridSpan w:val="{n}"/>'
    d += p("Merged both ways") + tbl([1500] * 4, [tr([tc("two by two", 3000, c(2) + v("restart")), tc("c", 1500), tc("d", 1500, v("restart"))]), tr([tc("", 3000, c(2) + v()), tc("c2", 1500), tc("", 1500, v())]),
                                                   tr([tc("wide", 6000, c(4))])])
    d += p("Rows that start later and end sooner") + tbl([1500] * 4, [tr([tc("a", 1500), tc("b", 1500), tc("c", 1500), tc("d", 1500)]), tr([tc("starts in b", 3000, c(2)), tc("d", 1500)], '<w:gridBefore w:val="1"/><w:wBefore w:w="1500" w:type="dxa"/>'),
                                                                      tr([tc("ends in b", 3000, c(2))], '<w:gridAfter w:val="2"/><w:wAfter w:w="3000" w:type="dxa"/>')])
    d += p("Turned, aligned, not wrapped, exact") + tbl([2000] * 4, [tr([tc("up", 2000, '<w:textDirection w:val="btLr"/>'), tc("down", 2000, '<w:textDirection w:val="tbRl"/>'), tc("bottom", 2000, '<w:vAlign w:val="bottom"/>'), tc("whole", 2000, '<w:noWrap/><w:vAlign w:val="center"/>')],
                                                                    '<w:cantSplit/><w:trHeight w:val="1400" w:hRule="exact"/><w:tblHeader/>'), tr([tc("x", 2000)] * 4)])
    d += p("Own margins and sides") + tbl([3000] * 2, [tr([tc("room", 3000, '<w:tcBorders><w:top w:val="double" w:sz="6" w:color="C00000"/><w:tl2br w:val="single" w:sz="4" w:color="00B050"/></w:tcBorders>' + shade("FFF2CC") + '<w:tcMar><w:top w:w="200" w:type="dxa"/><w:left w:w="300" w:type="dxa"/></w:tcMar>'),
                                                              tc("no left side", 3000, '<w:tcBorders><w:left w:val="nil"/></w:tcBorders>')])], borders() + '<w:tblCellMar><w:left w:w="200" w:type="dxa"/><w:right w:w="50" w:type="dxa"/></w:tblCellMar>')
    d += p("Centred, half the page") + tbl([2250] * 2, [tr([tc("50 %", 2250)] * 2)], jc("center") + borders()).replace('<w:tblW w:w="4500" w:type="dxa"/>', '<w:tblW w:w="2500" w:type="pct"/>')
    d += p("Floating, with a name and a description") + tbl([1500] * 2, [tr([tc("float", 1500)] * 2)], '<w:tblpPr w:leftFromText="180" w:rightFromText="180" w:vertAnchor="text" w:horzAnchor="margin" w:tblpXSpec="right" w:tblpY="200"/>' + borders() + '<w:tblCaption w:val="Its name"/><w:tblDescription w:val="What it says"/>')
    d += p("Around the floating table") * 4
    d += p("From right to left") + tbl([2000] * 2, [tr([tc("first", 2000), tc("second", 2000)])], "<w:bidiVisual/>" + borders())
    d += p("Of a style, with its parts chosen") + tbl([2000] * 3, [tr([tc(f"r{i}c{j}", 2000) for j in range(3)]) for i in range(4)], '<w:tblStyle w:val="GridTable4"/>' + '<w:tblLook w:val="0460" w:firstRow="1" w:lastRow="1" w:firstColumn="0" w:lastColumn="0" w:noHBand="0" w:noVBand="1"/>')
    d += p("Formula") + tbl([2000], [tr([tc("1200.5", 2000)]), tr([tc("800", 2000)]), tr([tc(p(field('=SUM(ABOVE) \\# "#,##0.00"', "2,000.50")), 2000)])], grid)
    docx(path, d + p() + sect())


def sections(path):
    q = lambda x: f"<w:pPr>{x}</w:pPr>"
    end = lambda x: f"<w:p>{q(x)}</w:p>"
    d = p("Starts on an odd page, numbers by chapter, from five") + end(sect(kind="oddPage", extra='<w:pgNumType w:fmt="upperRoman" w:start="5"/>', refs='<w:headerReference w:type="default" r:id="rId_header1"/>'))
    d += p("Two uneven columns with a line, below") + p("A column", "") + '<w:p><w:r><w:br w:type="column"/></w:r>' + r("the other") + "</w:p>" + end(sect(kind="continuous", extra='<w:cols w:num="2" w:sep="1" w:equalWidth="0"><w:col w:w="3000" w:space="500"/><w:col w:w="5572"/></w:cols>'))
    d += p("One column again, on the same page") + end(sect(kind="continuous"))
    d += p("Landscape, A5, lines numbered by five") + end(sect(11906, 8391, land=True, extra='<w:lnNumType w:countBy="5" w:start="3" w:distance="400" w:restart="newSection"/>'))
    d += p("Even page, borders from the text on the first one") + end(sect(kind="evenPage", extra='<w:pgBorders w:display="firstPage" w:offsetFrom="text">' + "".join(f'<w:{x} w:val="single" w:sz="12" w:space="10" w:color="4472C4"/>' for x in ("top", "left", "bottom", "right")) + "</w:pgBorders>"))
    d += p(r("Notes with letters that start again") + ref(1)) + p(r("Another") + ref(2)) + p(r("At the end") + ref(1, "endnote"))
    last = sect(extra='<w:titlePg/><w:vAlign w:val="bottom"/>').replace("<w:pgSz", '<w:footnotePr><w:numFmt w:val="lowerLetter"/><w:numStart w:val="3"/><w:numRestart w:val="eachSect"/></w:footnotePr><w:pgSz').replace('w:gutter="0"', 'w:gutter="400"')
    docx(path, d + last, parts={"header1": p(r("Page ") + field("PAGE \\* ROMAN", "V"))}, notes=["A first note", "A second note"], endnotes=["An end note"],
         settings='<w:mirrorMargins/><w:evenAndOddHeaders/>', background='<w:background w:color="F2F2F2"/>')


def fields(path):
    v = [("AUTHOR", "Ana"), ("CREATEDATE \\@ \"dd/MM/yyyy\"", "01/12/2026"), ("SAVEDATE \\@ \"dd/MM/yyyy\"", "02/12/2026"), ("PRINTDATE", "03/12/2026"), ("EDITTIME", "12"), ("NUMWORDS", "100"), ("NUMCHARS", "500"), ("NUMPAGES", "1"),
         ("SECTION", "1"), ("SECTIONPAGES", "1"), ("FILENAME \\p", "C:\\x.docx"), ("TITLE", "Sample"), ("SUBJECT", "On fields"), ("KEYWORDS", "one, two"), ("COMMENTS", "A comment"), ("LASTSAVEDBY", "Ana"), ("REVNUM", "3"), ("TEMPLATE", "Normal"),
         ("DOCPROPERTY Company", "Acme"), ("USERNAME", "Ana Roy"), ("USERINITIALS", "AR"), ("DATE \\@ \"dddd, d MMMM yyyy\"", "Tuesday, 1 December 2026"), ("TIME \\@ \"HH:mm\"", "10:30"), ("QUOTE \"said\"", "said"),
         ("INCLUDEPICTURE \"http://example.org/a.png\" \\d", "a picture"), ("ADVANCE \\u 6", ""), ("LISTNUM", ""), ("MACROBUTTON NoMacro Click here", "Click here"), ("FILLIN \"Your name\"", "Ana"), ("ASK Mark \"Which\"", ""), ("SET Total \"5\"", ""),
         ("REF Here \\h", "the target"), ("REF Here \\p \\h", "above"), ("PAGEREF Here \\h", "1"), ("REF Here \\n \\h", "0"), ("SEQ Figure \\* ARABIC", "1"), ("SEQ Figure \\* ROMAN", "II"), ("SEQ Table \\r 5", "5"), ("STYLEREF \"heading 1\"", "Fields"), ("STYLEREF 1 \\n", "1"),
         ("IF 1 = 1 \"yes\" \"no\"", "yes"), ("= 2 + 3 \\# \"0.00\"", "5.00"), ("PAGE \\* roman", "i"), ("HYPERLINK \"http://example.org/\" \\l \"here\" \\o \"The tip\"", "a link"), ("AUTONUM", "1."), ("SYMBOL 252 \\f Wingdings", "ü"),
         ("MERGEFIELD Name \\* Upper \\b \"Dear \"", "«Name»"), ("GREETINGLINE", "Dear"), ("NOTEREF Noted \\h", "1"), ("DOCVARIABLE Var", "value"), ("INFO Title", "Sample")]
    d = p("Fields", s("Heading1")) + p(f'<w:bookmarkStart w:id="1" w:name="Here"/>{r("the target")}<w:bookmarkEnd w:id="1"/>{r(" and a note")}<w:bookmarkStart w:id="2" w:name="Noted"/>{ref(1)}<w:bookmarkEnd w:id="2"/>')
    d += "".join(p(r(f"Field {c.split(' ')[0] if c[0] != '=' else 'sum'}: ") + field(c.replace('"', "&quot;"), t)) for c, t in v)
    d += p(r("Entries") + "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> XE &quot;main:sub&quot; \\b </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>"
           + "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TC &quot;An entry&quot; \\l 2 </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>")
    index = lambda c, lines: p(field(c, "@")).replace(r("@") , "@").split("@")
    for c, t in [('TOC \\o "1-3" \\h \\z \\u', "Fields\t1"), ('TOC \\h \\z \\c "Figure"', "Figure 1\t1"), ('TOC \\t "My own,1,Quote,2"', "Quoted\t1"), ('INDEX \\c "2" \\e " · " \\h "A"', "main, 1"), ('TOA \\c 1', "Law\t1")]:
        a, b = index(c.replace('"', "&quot;"), t)
        x, _, y = t.partition("\t")
        d += p(f"Index {c.split(' ')[0]}") + a + r(x) + (TAB + r(y) if y else "") + b
    docx(path, d + sect(), notes=["A note"], settings='<w:docVars><w:docVar w:name="Var" w:val="value"/></w:docVars>')


def review(path):
    ins = lambda t, n: f'<w:ins w:id="{n}" {HIM}>{r(t)}</w:ins>'
    rm = lambda t, n: f'<w:del w:id="{n}" {HIM}><w:r><w:delText xml:space="preserve">{t}</w:delText></w:r></w:del>'
    d = p(r("Kept ") + ins("added ", 1) + rm("removed ", 2) + r("kept"))
    d += p(r("Bold now", f'<w:b/><w:rPrChange w:id="3" {HIM}><w:rPr/></w:rPrChange>') + r(" and not"))
    d += p("Centred now", jc("center") + f'<w:pPrChange w:id="4" {HIM}><w:pPr/></w:pPrChange>')
    d += p(f'<w:moveFromRangeStart w:id="5" w:name="m1" {HIM}/><w:moveFrom w:id="6" {HIM}>{r("Moved ")}</w:moveFrom><w:moveFromRangeEnd w:id="5"/>' + r("from here"))
    d += p(f'<w:moveToRangeStart w:id="7" w:name="m1" {HIM}/><w:moveTo w:id="8" {HIM}>{r("Moved ")}</w:moveTo><w:moveToRangeEnd w:id="7"/>' + r("to here"))
    d += p(r("Paragraph whose end was added"), f'<w:rPr><w:ins w:id="9" {HIM}/></w:rPr>') + p(r("And whose end was removed"), f'<w:rPr><w:del w:id="10" {HIM}/></w:rPr>') + p("joined to this one")
    d += tbl([2000] * 2, [tr([tc("old row", 2000)] * 2), tr([tc(p(ins("new row", 11)), 2000)] * 2, f'<w:ins w:id="12" {HIM}/>'), tr([tc(p(rm("removed row", 13)), 2000)] * 2, f'<w:del w:id="14" {HIM}/>')])
    c = lambda i: f'<w:commentRangeStart w:id="{i}"/>', lambda i: f'<w:commentRangeEnd w:id="{i}"/><w:r><w:commentReference w:id="{i}"/></w:r>'
    d += p(r("Text ") + c[0](0) + r("with a comment") + c[1](0) + r(" and more")) + p(c[0](1) + r("From this paragraph")) + p(r("to this other") + c[1](1)) + p(r("Only a point") + "<w:r><w:commentReference w:id=\"2\"/></w:r>")
    d += p(f'<w:permStart w:id="1" w:edGrp="everyone"/>{r("Anyone may change this")}<w:permEnd w:id="1"/>')
    docx(path, d + sect(), comments=["First", "Over two paragraphs", "At a point"], settings='<w:trackRevisions/>')


def controls(path):
    sdt = lambda pr, t, name="": f'<w:sdt><w:sdtPr><w:alias w:val="{name} & <x>"/>'.replace("& <x>", "&amp; &lt;x&gt;") + f'<w:tag w:val="t-{name}"/>{pr}</w:sdtPr><w:sdtContent>{r(t)}</w:sdtContent></w:sdt>'
    v = [("rich", "", "Rich"), ("plain", '<w:text w:multiLine="1"/>', "Plain"), ("locked", '<w:lock w:val="sdtContentLocked"/><w:text/>', "Locked"), ("hint", "<w:showingPlcHdr/><w:text/>", "Click here"),
         ("combo", '<w:comboBox w:lastValue="b"><w:listItem w:displayText="Alpha" w:value="a"/><w:listItem w:displayText="Beta" w:value="b"/></w:comboBox>', "Beta"), ("drop", '<w:dropDownList><w:listItem w:displayText="One" w:value="1"/><w:listItem w:displayText="Two" w:value="2"/></w:dropDownList>', "Two"),
         ("date", '<w:date w:fullDate="2026-12-01T00:00:00Z"><w:dateFormat w:val="dd/MM/yyyy"/><w:lid w:val="es-ES"/><w:storeMappedDataAs w:val="dateTime"/><w:calendar w:val="gregorian"/></w:date>', "01/12/2026"),
         ("check", '<w14:checkbox><w14:checked w14:val="1"/><w14:checkedState w14:val="2611" w14:font="Segoe UI Symbol"/><w14:uncheckedState w14:val="2610" w14:font="Segoe UI Symbol"/></w14:checkbox>', "☑"), ("bound", '<w:dataBinding w:xpath="/a/b" w:storeItemID="{1}"/><w:text/>', "Bound"),
         ("shown", '<w15:appearance xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" w15:val="tags"/>', "With tags")]
    d = "".join(p(r(f"Control {n}: ") + sdt(pr, t, n) + r(" after")) for n, pr, t in v)
    d += f'<w:sdt><w:sdtPr><w:alias w:val="Block"/></w:sdtPr><w:sdtContent>{p("Two paragraphs")}{p("in a control")}</w:sdtContent></w:sdt>'
    old = lambda code, data, t: ('<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="F%s"/><w:enabled/><w:calcOnExit w:val="0"/>%s</w:ffData></w:fldChar></w:r><w:r><w:instrText xml:space="preserve"> %s </w:instrText></w:r>'
                                 '<w:r><w:fldChar w:fldCharType="separate"/></w:r>%s<w:r><w:fldChar w:fldCharType="end"/></w:r>' % (code[4:], data, code, r(t)))
    d += p(r("Old text ") + old("FORMTEXT", '<w:helpText w:type="text" w:val="Help"/><w:textInput><w:default w:val="Def"/><w:maxLength w:val="10"/></w:textInput>', "Written") + r(" old box ") + old("FORMCHECKBOX", '<w:checkBox><w:sizeAuto/><w:default w:val="0"/><w:checked/></w:checkBox>', "")
           + r(" old list ") + old("FORMDROPDOWN", '<w:ddList><w:result w:val="1"/><w:listEntry w:val="Red"/><w:listEntry w:val="Blue"/></w:ddList>', ""))
    docx(path, d + sect(), settings='<w:documentProtection w:edit="forms" w:enforcement="1"/>')


NS_D = ('xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" '
        'xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"')


def drawings(path):
    fill = lambda c: f'<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>'
    n = [10]

    def shape(geom, look, w=1800000, h=720000, text="", body="", xfrm=""):
        return (f'<wps:wsp {NS_D}><wps:cNvSpPr/><wps:spPr><a:xfrm{xfrm}><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{look}</wps:spPr>'
                + (f"<wps:txbx><w:txbxContent>{p(text)}</w:txbxContent></wps:txbx>" if text else "") + f"<wps:bodyPr {body}/></wps:wsp>")

    def float_(inside, uri="wordprocessingShape", w=1800000, h=720000, wrap='<wp:wrapSquare wrapText="bothSides"/>', pos=("<wp:posOffset>3000000</wp:posOffset>", "<wp:posOffset>100000</wp:posOffset>"), rel=("column", "paragraph"), more="", behind=0, doc="", dist='distT="0" distB="0" distL="114300" distR="114300"'):
        n[0] += 1
        return (f'<w:r><w:drawing><wp:anchor {dist} simplePos="0" relativeHeight="{n[0]}" behindDoc="{behind}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{rel[0]}">{pos[0]}</wp:positionH>'
                f'<wp:positionV relativeFrom="{rel[1]}">{pos[1]}</wp:positionV><wp:extent cx="{w}" cy="{h}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="{n[0]}" name="Shape {n[0]}" {doc}/><wp:cNvGraphicFramePr/>'
                f'<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/{uri}">{inside}</a:graphicData></a:graphic>{more}</wp:anchor></w:drawing></w:r>')
    line = f'<a:ln w="25400">{fill("1F3864")}<a:prstDash val="dash"/></a:ln>'
    d = p(r("Gradient with an alternative text") + float_(shape("roundRect", f'<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="5400000"/></a:gradFill>{line}', text="Inside"), doc='descr="What it is" title="Its title"'))
    d += p(r("Shadow, half see-through, turned") + float_(shape("ellipse", '<a:solidFill><a:srgbClr val="00B050"><a:alpha val="50000"/></a:srgbClr></a:solidFill><a:effectLst><a:outerShdw blurRad="50800" dist="38100" dir="2700000"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst>', xfrm=' rot="1800000" flipH="1"')))
    d += p(r("Arrow at both ends") + float_(shape("line", f'<a:ln w="19050">{fill("C00000")}<a:headEnd type="oval"/><a:tailEnd type="triangle"/></a:ln>', h=0), h=0, wrap="<wp:wrapNone/>"))
    d += p(r("Text box with its room, at the bottom, vertical") + float_(shape("rect", fill("FFF2CC") + line, text="Room", body='lIns="360000" tIns="180000" rIns="90000" bIns="0" anchor="b" vert="vert270"', h=1440000), h=1440000))
    d += p(r("Centred on the page, text above and below") + float_(shape("star5", fill("FFC000")), wrap="<wp:wrapTopAndBottom/>", pos=("<wp:align>center</wp:align>", "<wp:align>bottom</wp:align>"), rel=("page", "margin")))
    d += p(r("Behind, half the width of the page") + float_(shape("rect", fill("DDDDDD") + "<a:ln><a:noFill/></a:ln>"), wrap="<wp:wrapNone/>", behind=1, more='<wp14:sizeRelH xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" relativeFrom="page"><wp14:pctWidth>50000</wp14:pctWidth></wp14:sizeRelH>'))
    tight = '<wp:wrapTight wrapText="right"><wp:wrapPolygon edited="1"><wp:start x="0" y="0"/><wp:lineTo x="0" y="21600"/><wp:lineTo x="21600" y="10800"/><wp:lineTo x="0" y="0"/></wp:wrapPolygon></wp:wrapTight>'
    d += p(r("Tight, text on the right only, far from it") + float_(shape("rtTriangle", fill("ED7D31")), wrap=tight, dist='distT="90000" distB="90000" distL="270000" distR="270000"'))
    child = lambda x, y, c, t="": shape("rect", fill(c), 800000, 700000, t).replace('<a:off x="0" y="0"/>', f'<a:off x="{x}" y="{y}"/>')
    d += p(r("Group") + float_(f'<wpg:wgp {NS_D}><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm rot="600000"><a:off x="0" y="0"/><a:ext cx="1800000" cy="720000"/><a:chOff x="0" y="0"/><a:chExt cx="1800000" cy="720000"/></a:xfrm></wpg:grpSpPr>{child(0, 0, "4472C4", "one")}{child(1000000, 20000, "70AD47", "two")}</wpg:wgp>', "wordprocessingGroup"))
    d += p(r("Freehand") + float_(shape("rect", fill("7030A0")).replace('<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>', '<a:custGeom><a:avLst/><a:pathLst><a:path w="100" h="100"><a:moveTo><a:pt x="0" y="100"/></a:moveTo><a:cubicBezTo><a:pt x="30" y="0"/><a:pt x="70" y="0"/><a:pt x="100" y="100"/></a:cubicBezTo><a:close/></a:path></a:pathLst></a:custGeom>')))
    from writer import CM, imagen_en_linea
    pic = imagen_en_linea("rIdP", 4 * CM, 2 * CM, 90, "Pic", "alternative")
    d += p(r("Picture cropped, turned, grey, with a border ") + pic.replace("<a:stretch>", '<a:srcRect l="10000" t="5000" r="20000" b="15000"/><a:stretch>', 1).replace('<a:off x="0" y="0"/>', '<a:off x="0" y="0"/>', 1).replace("<a:xfrm>", '<a:xfrm rot="900000">', 1)
           .replace("</a:prstGeom>", f'</a:prstGeom><a:ln w="28575">{fill("C00000")}</a:ln>', 1))
    d += p(r("Drawn the old way ") + '<w:r><w:pict xmlns:v="urn:schemas-microsoft-com:vml"><v:rect style="width:120pt;height:40pt" fillcolor="#ffcc00" strokecolor="#003366"><v:textbox><w:txbxContent>' + p("Old box") + '</w:txbxContent></v:textbox></v:rect></w:pict></w:r>')
    docx(path, d + sect())


def write(d):
    for f in (letters, paragraphs, lists, tables, sections, fields, review, controls, drawings):
        f(os.path.join(d, f"x-{f.__name__}.docx"))
