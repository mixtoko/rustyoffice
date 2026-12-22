"""What workbooks use less, one of each: for the round trips of `tools/roundtrip.py`."""
import os

import calc
from calc import A4, MARGINS, NS, Styles, book, col, merge, sheet
from samples import CAB

X14 = 'xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"'


def looks(path):
    s = Styles()
    grad = '<fill><gradientFill degree="90"><stop position="0"><color rgb="FFFF0000"/></stop><stop position="1"><color rgb="FF0000FF"/></stop></gradientFill></fill>'
    v = [("wrapped and distributed", s(align='horizontal="distributed" vertical="distributed" wrapText="1"')), ("indent 3", s(align='horizontal="left" indent="3"')), ("right indent 2", s(align='horizontal="right" indent="2"')),
         ("shrunk to fit in its cell", s(align='shrinkToFit="1"')), ("45 up", s(align='textRotation="45"')), ("45 down", s(align='textRotation="135"')), ("stacked", s(align='textRotation="255"')), ("across", s(align='horizontal="centerContinuous"')),
         ("filled", s(align='horizontal="fill"')), ("right to left", s(align='readingOrder="2"')), ("double accounting", s(under="doubleAccounting")), ("single accounting", s(under="singleAccounting")), ("struck", s(strike=1)),
         ("pattern", s(fill='<fill><patternFill patternType="lightUp"><fgColor rgb="FFFF0000"/><bgColor rgb="FFFFFF00"/></patternFill></fill>')), ("gradient", s(fill=grad)), ("both diagonals", s(border='<left/><right/><top/><bottom/><diagonal style="thin"><color rgb="FFFF0000"/></diagonal>')),
         ("hair", s(border="hair")), ("medium dash dot dot", s(border="mediumDashDotDot"))]
    s.borders = [b.replace("<border><left/><right/><top/><bottom/><diagonal style", '<border diagonalUp="1" diagonalDown="1"><left/><right/><top/><bottom/><diagonal style') for b in s.borders]
    rows = {i + 1: {0: (t, k)} for i, (t, k) in enumerate(v)}
    codes = ['[<100]"low "0;[>=1000]0.0,"k";0', "# ?/?", "# ??/16", "0.00E+00", "##0.0E+0", "[h]:mm:ss", "[mm]:ss", "mm:ss.0", 'd "de" mmmm "de" yyyy', "[$-409]mmmm d, yyyy", "[$-F800]dddd, mmmm dd, yyyy", "dddd", "h:mm AM/PM", "yyyy-mm-dd hh:mm", "[$£-809]#,##0.00", "[$USD] #,##0",
             '_-* #,##0.00 €_-;-* #,##0.00 €_-;_-* "-"?? €_-;_-@_-', "00000", '"No." 0', "0%;[Red]-0%", "0.0##", "#,##0,,", '@" sir"', "[Blue]0;[Color10]-0;;", "??0.0?", ";;;", "(000) 000-0000", "0*-", "mmm-yy", "[$-C0A]d\\-mmm;@", 'General" m"', "0.00%", "$#,##0.00_);[Red]($#,##0.00)", "\\+0;\\-0;0", "[ss]", "e", "ggge", "0\"°\"C"]
    for i, c in enumerate(codes):
        rows.setdefault(i + 1, {})[2] = (c, 0)
        rows[i + 1][3] = ("Ana" if "@\" sir" in c else 1234.5678 if i % 2 else -0.4567, s(c))
        rows[i + 1][4] = (45678.625, s(c))
    book(path, s, [("Looks", sheet(rows, col(1, 1, 22) + col(3, 3, 40) + col(4, 5, 24), after=MARGINS + A4), "")])


def settings(path):
    s = Styles()
    rows = {r: {c: r * c for c in range(8)} for r in range(1, 31)}
    tall = {r: ' outlineLevel="1"' for r in range(4, 8)} | {5: ' outlineLevel="2" hidden="1"', 6: ' outlineLevel="2" hidden="1"', 7: ' outlineLevel="1" collapsed="1"', 9: ' hidden="1"', 10: ' ht="40" customHeight="1"'}
    view = lambda a, inside="": f'<sheetViews><sheetView workbookViewId="0" {a}>{inside}</sheetView></sheetViews>'
    protect = '<sheetProtection sheet="1" objects="1" scenarios="1" formatCells="0" insertRows="0" sort="0" autoFilter="0" selectLockedCells="1"/><protectedRanges><protectedRange sqref="B2:C4" name="Mine"/></protectedRanges>'
    scen = '<scenarios current="0" show="0"><scenario name="Best" locked="1" count="2" user="Ana" comment="Made up"><inputCells r="B2" val="5"/><inputCells r="B3" val="7"/></scenario></scenarios>'
    foot = '<headerFooter differentOddEven="1" scaleWithDoc="0" alignWithMargins="0"><oddHeader>&amp;L&amp;"Arial,Bold Italic"&amp;14&amp;KC00000Big&amp;C&amp;UUnder&amp;U no&amp;R&amp;D &amp;T</oddHeader><oddFooter>&amp;L&amp;Z&amp;F&amp;R&amp;P+1</oddFooter><evenHeader>&amp;Ceven</evenHeader></headerFooter>'
    page = '<printOptions horizontalCentered="1" verticalCentered="1" headings="1"/><pageMargins left="1" right="0.5" top="1.2" bottom="0.9" header="0.4" footer="0.2"/><pageSetup paperSize="8" scale="85" firstPageNumber="5" orientation="landscape" pageOrder="overThenDown" blackAndWhite="1" draft="1" cellComments="atEnd" errors="blank" useFirstPageNumber="1"/>'
    sheets = [
        ("Frozen", sheet(rows, tall and '<col min="2" max="3" width="9" customWidth="1" outlineLevel="1" hidden="1"/><col min="4" max="4" width="9" customWidth="1" collapsed="1"/>', tall, props='<sheetPr codeName="First"><tabColor rgb="FF00B050"/><outlinePr summaryBelow="0" summaryRight="0"/></sheetPr>',
                         views=view('showGridLines="0" zoomScale="85" tabSelected="1"', '<pane xSplit="1" ySplit="2" topLeftCell="E8" activePane="bottomRight" state="frozen"/><selection pane="bottomRight" activeCell="E9" sqref="E9:F10"/>'), after=page + foot + '<rowBreaks count="1" manualBreakCount="1"><brk id="12" max="16383" man="1"/></rowBreaks><colBreaks count="1" manualBreakCount="1"><brk id="5" max="1048575" man="1"/></colBreaks>'), ""),
        ("Split & 'quoted'", sheet(rows, views=view('showZeros="0" showRowColHeaders="0" rightToLeft="1"', '<pane xSplit="3000" ySplit="1500" topLeftCell="C5" activePane="bottomRight"/>'), before=protect + scen, after=MARGINS + A4), ""),
        ("Formulas", sheet(rows, views=view('showFormulas="1" view="pageBreakPreview"'), after=MARGINS + '<pageSetup paperSize="1" fitToWidth="2" fitToHeight="3"/>', props='<sheetPr><tabColor theme="4"/><pageSetUpPr fitToPage="1"/></sheetPr>'), ""),
        ("Hidden", sheet(rows, after=MARGINS + A4), ' state="hidden"'), ("Very hidden", sheet(rows, after=MARGINS + A4), ' state="veryHidden"')]
    name = lambda n, f, a="": f'<definedName name="{n}"{a}>{f}</definedName>'
    names = (name("_xlnm.Print_Area", "Frozen!$A$1:$F$20,Frozen!$H$1:$H$5", ' localSheetId="0"') + name("_xlnm.Print_Titles", "Frozen!$A:$B,Frozen!$1:$2", ' localSheetId="0"') + name("Constant", "0.21") + name("Hers", "Frozen!$B$2", ' hidden="1"')
             + name("Local", "Formulas!$A$1", ' localSheetId="2"') + name("Of_formula", "SUM(Frozen!$A$1:$A$9)*2", ' comment="Twice the sum"') + name("Relative", "Frozen!A1") + name("Text", '"a&amp;b"'))
    book(path, s, sheets, names)


def data(path):
    s = Styles()
    rows = {1: {i: (t, s(bold=1)) for i, t in enumerate(["Zone", "Units", "Day", "Check"])}}
    for r in range(2, 20):
        rows[r] = {0: ["North", "South", "East"][r % 3], 1: r * 7 % 40, 2: (46000 + r, s("yyyy-mm-dd")), 3: ((f"B{r}*2", r * 7 % 40 * 2), 0)}
    rows[21] = {0: ("#N/A", 0), 1: (("NA()", "#N/A"), 0), 2: ((True, 0)), 3: (("1/0", "#DIV/0!"), 0)}
    rows[22] = {0: ("'01 quoted", 0), 1: (("SUMPRODUCT((A2:A19=\"North\")*B2:B19)", 0), 0), 2: (("INDIRECT(\"A\"&ROW())", "x"), 0), 3: (("IFERROR(VLOOKUP(\"x\",A2:B19,2,0),\"none\")", "none"), 0)}
    dv = lambda sq, a, inside: f'<dataValidation sqref="{sq}" {a}>{inside}</dataValidation>'
    v = [dv("F1", 'type="whole" operator="notBetween" allowBlank="1" showErrorMessage="1" errorStyle="warning" errorTitle="Oh" error="Not that"', "<formula1>1</formula1><formula2>5</formula2>"), dv("F2:F4 H2", 'type="list" allowBlank="1" showInputMessage="1" promptTitle="Pick" prompt="One of them"', '<formula1>"a,b c,d"</formula1>'),
         dv("F5", 'type="list" showDropDown="1"', "<formula1>$A$2:$A$9</formula1>"), dv("F6", 'type="date" operator="greaterThan" showErrorMessage="1"', "<formula1>46000</formula1>"), dv("F7", 'type="textLength" operator="lessThanOrEqual" errorStyle="information" showErrorMessage="1"', "<formula1>8</formula1>"),
         dv("F8", 'type="custom" showErrorMessage="1"', "<formula1>ISNUMBER(F8)</formula1>"), dv("F9", 'type="time" operator="lessThan"', "<formula1>0.5</formula1>"), dv("F10", 'type="decimal" operator="notEqual"', "<formula1>1.5</formula1>"), dv("F11", 'showInputMessage="1" prompt="Only a note"', "")]
    flt = '<autoFilter ref="A1:D19"><filterColumn colId="0"><filters><filter val="North"/><filter val="East"/></filters></filterColumn><filterColumn colId="1"><customFilters and="1"><customFilter operator="greaterThan" val="5"/><customFilter operator="lessThan" val="35"/></customFilters></filterColumn></autoFilter>'
    links = '<hyperlinks><hyperlink ref="A24" location="Data!B2" tooltip="Go there" display="there"/><hyperlink ref="A25" location="Constant"/></hyperlinks>'
    s.dxfs += ['<dxf><font><b/><i val="0"/><color rgb="FFFFFFFF"/></font><numFmt numFmtId="200" formatCode="0.0"/><fill><patternFill><bgColor rgb="FFC00000"/></patternFill></fill><border><bottom style="thin"><color rgb="FF000000"/></bottom></border></dxf>', '<dxf><font><strike/><u/></font></dxf>']
    rules = ['type="timePeriod" dxfId="0" timePeriod="lastWeek"><formula>TRUE</formula>', 'type="aboveAverage" dxfId="1" aboveAverage="0" stdDev="1">', 'type="containsBlanks" dxfId="0" stopIfTrue="1"><formula>LEN(TRIM(B2))=0</formula>', 'type="notContainsErrors" dxfId="1"><formula>NOT(ISERROR(B2))</formula>', 'type="beginsWith" dxfId="0" operator="beginsWith" text="No"><formula>LEFT(B2,2)="No"</formula>',
             'type="top10" dxfId="1" percent="1" bottom="1" rank="20">', 'type="uniqueValues" dxfId="0">', 'type="cellIs" operator="between" dxfId="1"><formula>$B$2</formula><formula>B3+1</formula>', 'type="iconSet"><iconSet iconSet="4Rating" showValue="0" reverse="1"><cfvo type="percent" val="0"/><cfvo type="formula" val="$B$2"/><cfvo type="percentile" val="50" gte="0"/><cfvo type="num" val="30"/></iconSet>']
    cf = "".join(f'<conditionalFormatting sqref="B2:B19"><cfRule priority="{i + 1}" {x}</cfRule></conditionalFormatting>' for i, x in enumerate(rules))
    ext = (f'<extLst><ext {X14} uri="{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type="iconSet" priority="20" id="{{A}}"><x14:iconSet iconSet="3Stars"><x14:cfvo type="percent"><xm:f>0</xm:f></x14:cfvo><x14:cfvo type="percent"><xm:f>33</xm:f></x14:cfvo>'
           f'<x14:cfvo type="percent"><xm:f>67</xm:f></x14:cfvo></x14:iconSet></x14:cfRule><xm:sqref>D2:D19</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext><ext {X14} uri="{{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}}"><x14:dataValidations count="1"><x14:dataValidation type="list" allowBlank="1"><x14:formula1><xm:f>Other!$A$1:$A$3</xm:f></x14:formula1>'
           "<xm:sqref>F12</xm:sqref></x14:dataValidation></x14:dataValidations></ext></extLst>")
    rows[24], rows[25] = {0: "A link inside"}, {0: "To a name"}
    rows[27] = {0: ("Merged", s(align='horizontal="center" vertical="center"'))}
    x = sheet(rows, col(1, 6, 14), after=MARGINS + A4 + ext, before=flt + merge("A27:C29") + '<phoneticPr fontId="0"/>' + cf + f'<dataValidations count="{len(v)}">{"".join(v)}</dataValidations>' + links)
    x = x.replace("<sheetData>", "<sheetData>", 1).replace('<c r="A1"', '<c r="A1"', 1)
    rich = '<c r="A31" t="inlineStr"><is><r><t xml:space="preserve">plain </t></r><r><rPr><b/><color rgb="FFFF0000"/><sz val="14"/><rFont val="Arial"/></rPr><t>bold</t></r><r><rPr><vertAlign val="superscript"/><sz val="11"/><rFont val="Calibri"/></rPr><t>2</t></r><r><rPr><i/><u/><strike/></rPr><t xml:space="preserve">\n second line</t></r></is></c>'
    arr = '<c r="B31"><f t="array" ref="B31:B33">A2:A4&amp;"!"</f><v>0</v></c>'
    x = x.replace("</sheetData>", f'<row r="31">{rich}{arr}</row></sheetData>')
    note = (f'{CAB}<comments {NS}><authors><author>Ana Roy</author></authors><commentList><comment ref="B3" authorId="0"><text><r><rPr><b/></rPr><t xml:space="preserve">Ana: </t></r><r><t>look\nhere</t></r></text></comment></commentList></comments>')
    book(path, s, [("Data", x, ""), ("Other", sheet({1: {0: "x"}, 2: {0: "y"}, 3: {0: "z"}}, after=MARGINS + A4), "")], '<definedName name="_xlnm._FilterDatabase" localSheetId="0" hidden="1">Data!$A$1:$D$19</definedName><definedName name="Constant">Data!$A$1</definedName>',
         extra=[(("rIdC", "comments"), "xl/comments1.xml", note, calc.SML + ".comments+xml")])


def write(d):
    for f in (looks, settings, data):
        f(os.path.join(d, f"x-{f.__name__}.xlsx"))
