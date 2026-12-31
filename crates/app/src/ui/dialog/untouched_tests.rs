//! The dialogs of a sheet opened over values they do not offer: accepting them as they are
//! changes nothing.
use super::super::tests::Bench;
use super::*;
use ::spreadsheet::Range;

const SHEET: &str = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="13.7109375" customWidth="1"/></cols><sheetData><row r="1" ht="33.75" customHeight="1"><c r="A1" s="1"><v>45999.5123456</v></c><c r="B1" s="2" t="inlineStr"><is><t>web</t></is></c></row><row r="2"><c r="A2"><v>3</v></c></row></sheetData><conditionalFormatting sqref="A1:A9"><cfRule type="cellIs" dxfId="0" priority="3" stopIfTrue="1" operator="between"><formula>45998</formula><formula>46000.5</formula></cfRule></conditionalFormatting><conditionalFormatting sqref="B1:B9"><cfRule type="iconSet" priority="2"><iconSet iconSet="5Quarters" showValue="0" reverse="1"><cfvo type="percent" val="0"/><cfvo type="num" val="20" gte="0"/><cfvo type="percent" val="40"/><cfvo type="formula" val="$A$2"/><cfvo type="percentile" val="80"/></iconSet></cfRule></conditionalFormatting><conditionalFormatting sqref="C1:C9"><cfRule type="timePeriod" dxfId="0" priority="4" timePeriod="lastWeek"><formula>TRUE</formula></cfRule></conditionalFormatting><dataValidations count="3"><dataValidation type="date" errorStyle="warning" imeMode="off" allowBlank="0" showInputMessage="1" showErrorMessage="1" errorTitle="et" error="line1_x000a_line2" promptTitle="pt" prompt="p1_x000a_p2" sqref="A1:A9"><formula1>45999.25</formula1><formula2>46100.75</formula2></dataValidation><dataValidation type="time" operator="lessThan" showErrorMessage="1" sqref="C1"><formula1>0.500001</formula1></dataValidation><dataValidation type="list" showDropDown="1" showErrorMessage="1" sqref="D1"><formula1>"a; b,c,  d"</formula1></dataValidation></dataValidations><hyperlinks><hyperlink ref="B1" r:id="rId1" tooltip="ayuda" display="web"/></hyperlinks><printOptions verticalCentered="1" gridLinesSet="0"/><pageMargins left="0.11" right="0.22" top="0.33" bottom="0.44" header="0.05" footer="0.06"/><pageSetup paperSize="70" scale="77" firstPageNumber="5" fitToWidth="3" fitToHeight="4" pageOrder="overThenDown" orientation="landscape" blackAndWhite="1" draft="1" cellComments="asDisplayed" useFirstPageNumber="1" errors="dash" horizontalDpi="300" copies="3"/><headerFooter differentFirst="1" scaleWithDoc="0" alignWithMargins="0"><oddHeader>&amp;L&amp;"Arial,Bold"&amp;14&amp;KFF0000Uno&amp;C&amp;P de &amp;N&amp;R&amp;D &amp;T</oddHeader><oddFooter>&amp;L&amp;Z&amp;F&amp;C&amp;A</oddFooter><firstHeader>&amp;Cprimera</firstHeader></headerFooter></worksheet>"#;
const STYLES: &str = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="[$-409]mmm\ d&quot;, &quot;yyyy;@"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><outline/><shadow/><u val="singleAccounting"/><vertAlign val="superscript"/><sz val="13.5"/><color theme="4" tint="0.3"/><name val="Cambria"/><scheme val="major"/></font></fonts><fills count="4"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="darkGrid"><fgColor rgb="FFFF0000"/><bgColor rgb="FFFFFF00"/></patternFill></fill><fill><gradientFill degree="90"><stop position="0"><color rgb="FFFF0000"/></stop><stop position="1"><color rgb="FF0000FF"/></stop></gradientFill></fill></fills><borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border><border diagonalUp="1"><left style="mediumDashDot"><color theme="4"/></left><right/><top style="hair"><color auto="1"/></top><bottom style="double"><color rgb="FF00FF00"/></bottom><diagonal style="thin"><color rgb="FF0000FF"/></diagonal></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="164" fontId="1" fillId="2" borderId="1" xfId="0" applyAlignment="1" applyProtection="1"><alignment horizontal="distributed" vertical="distributed" indent="3" readingOrder="2" textRotation="123" justifyLastLine="1"/><protection locked="0"/></xf><xf numFmtId="49" fontId="0" fillId="3" borderId="0" xfId="0" applyAlignment="1"><alignment vertical="justify" wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles><dxfs count="1"><dxf><font><u val="double"/><color theme="5"/></font><numFmt numFmtId="170" formatCode="0.000"/><fill><patternFill patternType="lightUp"><fgColor rgb="FF00FF00"/><bgColor rgb="FFFF00FF"/></patternFill></fill><border><left style="thin"><color rgb="FF123456"/></left></border></dxf></dxfs></styleSheet>"#;

pub(super) fn book() -> Bench {
    let mut q = ::spreadsheet::blank::template("Hoja1");
    q.set("xl/worksheets/sheet1.xml", SHEET.as_bytes().to_vec());
    q.set("xl/styles.xml", STYLES.as_bytes().to_vec());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.org/a?b=1" TargetMode="External"/></Relationships>"#.to_vec());
    let mut b = Bench::new();
    b.open("odd.xlsx", &q.write().unwrap());
    // From here on the sheet is written by the program, not as it came.
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(8, 8, "x".into())]));
    b
}
/// The parts of the file as it would be saved.
pub(super) fn parts(b: &mut Bench) -> Vec<(String, String)> {
    let i = b.app.current;
    let p = &mut b.app.tabs[i];
    let View::Sheet(v) = &p.view else { panic!() };
    let bytes = p.editor.as_mut().unwrap().bytes(&v.workbook).unwrap();
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    ["xl/worksheets/sheet1.xml", "xl/styles.xml", "xl/workbook.xml"].map(|n| (n.to_string(), String::from_utf8(q.part(n).unwrap().to_vec()).unwrap())).into()
}
/// What a sheet loses and gains between two versions, whatever the order of its attributes.
fn only(a: &str, b: &str) -> String {
    let tags = |s: &str| {
        let one = |t: &str| {
            let v: Vec<&str> = t.trim_end_matches(['>', '/']).split('"').collect();
            let mut v: Vec<String> = v.chunks(2).map(|c| c.join("\"").trim().to_string()).collect();
            v.sort();
            v.join(" ")
        };
        s.split_inclusive('>').map(one).collect::<Vec<_>>()
    };
    let mut there = tags(b);
    tags(a).into_iter().filter(|t| there.iter().position(|x| x == t).map(|i| there.remove(i)).is_none()).collect::<Vec<_>>().join("|")
}
fn at(b: &mut Bench, cell: &str) {
    let r = ::spreadsheet::cell_ref(cell).unwrap();
    b.app.sheet_view().unwrap().go_to_cell(r.0, r.1);
}
fn set(b: &mut Bench, id: u8, t: &str) {
    b.app.dialog.as_mut().unwrap().set(id, t);
}
fn text(b: &Bench, id: u8) -> String {
    b.app.dialog.as_ref().unwrap().text(id).to_string()
}
fn accept(b: &mut Bench) {
    b.app.dialog_action(Act::Accept);
    b.wait();
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().map(|d| d.note.clone()));
}
/// What changes in the sheet.
fn changed(b: &mut Bench, f: impl FnOnce(&mut Bench)) -> (String, String) {
    let was = parts(b);
    f(b);
    b.paint();
    accept(b);
    let now = parts(b);
    (only(&was[0].1, &now[0].1), only(&now[0].1, &was[0].1))
}

#[test]
fn accepting_as_it_is_changes_nothing() {
    type Go = fn(&mut App);
    let go: [(&str, &str, Go); 9] = [
        ("format", "A1", |a| a.open_format(0)),
        ("format", "B1", |a| a.open_format(0)),
        ("validation", "A1", |a| a.open_validation()),
        ("validation", "C1", |a| a.open_validation()),
        ("validation", "D1", |a| a.open_validation()),
        ("link", "B1", |a| a.open_link_at(2)),
        ("print", "A1", |a| a.open_sheet_print(false)),
        ("header", "A1", |a| a.open_sheet_header(false)),
        ("rule", "C1", |a| a.open_conditional(false)),
    ];
    for (n, cell, f) in go {
        let mut b = book();
        at(&mut b, cell);
        let r = changed(&mut b, |b| {
            f(&mut b.app);
            assert!(b.app.dialog.is_some(), "{n}");
        });
        assert_eq!(r, Default::default(), "{n} {cell}");
    }
}

#[test]
fn a_change_of_a_validation_leaves_the_rest() {
    let mut b = book();
    at(&mut b, "A2");
    let (_, new) = changed(&mut b, |b| {
        b.app.open_validation();
        // With its time, and its messages with their line breaks.
        assert!(text(b, 1).ends_with(" 06:00:00"), "{}", text(b, 1));
        assert_eq!((text(b, 5), text(b, 7)), ("p1\np2".into(), "line1\nline2".into()));
        set(b, 4, "otro");
    });
    // Only for that cell; what was not touched, exact.
    assert!(new.contains("formula1") && new.contains("sqref=\"A2") && new.contains("sqref=\"A1 A3:A9") && new.contains("p1_x000a_p2"), "{new}");
    let sheet = &parts(&mut b)[0].1;
    assert_eq!((sheet.matches(">45999.25<").count(), sheet.matches(">46100.75<").count()), (2, 2), "{sheet}");
    // In all of those that have it.
    at(&mut b, "A5");
    changed(&mut b, |b| {
        b.app.open_validation();
        b.app.dialog_action(Act::Toggle(21));
        set(b, 4, "todas");
    });
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    for (f, t) in [(0, "todas"), (1, "otro"), (2, "todas"), (8, "todas")] {
        assert_eq!(h.validation(f, 0).unwrap().input.as_ref().unwrap().0, t, "{f}");
    }
    // Without the warning, anything can be typed; and so it is when opened again.
    at(&mut b, "C1");
    let (_, new) = changed(&mut b, |b| {
        b.app.open_validation();
        b.app.dialog_action(Act::Toggle(15));
    });
    assert!(!new.contains("showErrorMessage") && !new.contains("\"0.5\""), "{new}");
    assert!(b.app.sheet_view().unwrap().sheet().unwrap().validation(0, 2).unwrap().error.is_none());
    // What was written of a message that is not to be shown is there the next time.
    let (_, new) = changed(&mut b, |b| {
        b.app.open_validation();
        b.app.dialog_action(Act::Toggle(14));
        set(b, 4, "Help");
        set(b, 6, "Oh");
    });
    assert!(new.contains("promptTitle=\"Help") && new.contains("errorTitle=\"Oh") && !new.contains("showInputMessage"), "{new}");
    b.app.open_validation();
    assert_eq!((text(&b, 4), text(&b, 6)), ("Help".into(), "Oh".into()));
}

/// A formula is written for the first cell of its rule: from another one it is seen for that one.
#[test]
fn a_formula_of_a_validation_seen_from_another_cell() {
    use ::spreadsheet::validation::{Class, Validation};
    let mut b = book();
    let r = Range { f0: 10, f1: 19, c0: 4, c1: 4 };
    b.app.edit(|e, v| e.validate(&mut v.workbook, 0, r, Some(Validation { class: Class::Own, f1: "F11>0".into(), error: Some(Default::default()), ..Default::default() })));
    at(&mut b, "E15");
    changed(&mut b, |b| {
        b.app.open_validation();
        assert_eq!(text(b, 1), "=F15>0");
        set(b, 1, "=F15>7");
        b.app.dialog_action(Act::Toggle(21));
    });
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    let v = h.validation(10, 4).unwrap();
    assert_eq!((v.f1.as_str(), v.at((14, 4)).f1.as_str()), ("F11>7", "F15>7"));
    // Taken from the first cell, the rest go on looking at their own.
    b.app.edit(|e, v| e.validate(&mut v.workbook, 0, Range::single(10, 4), None));
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    assert!(h.validation(10, 4).is_none());
    assert_eq!(h.validation(11, 4).unwrap().f1, "F12>7");
}

#[test]
fn a_link_keeps_its_help_and_it_can_be_changed() {
    let mut b = book();
    at(&mut b, "B1");
    let (_, new) = changed(&mut b, |b| {
        b.app.open_link_at(2);
        assert_eq!(text(b, 3), "ayuda");
        set(b, 2, "https://example.org/other");
    });
    assert!(new.contains("tooltip=\"ayuda"), "{new}");
    let (_, new) = changed(&mut b, |b| {
        b.app.open_link_at(2);
        set(b, 3, "ver más");
    });
    assert!(new.contains("tooltip=\"ver más"), "{new}");
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().link_at(0, 1).unwrap().tip, "ver más");
}

#[test]
fn paper_and_margins_in_figures() {
    let mut b = book();
    let was = b.app.sheet_view().unwrap().sheet().unwrap().print.clone();
    b.app.open_sheet_print(true);
    b.paint();
    // A6, lying: another paper goes on lying.
    b.app.dialog_action(Act::Choose(14, 1));
    assert_eq!((text(&b, 16), text(&b, 17)), ("42".into(), "29,7".into()));
    b.app.dialog_action(Act::Choose(15, 0));
    assert_eq!((text(&b, 16), text(&b, 17)), ("29,7".into(), "42".into()));
    // One of its own.
    set(&mut b, 16, "20 cm");
    set(&mut b, 17, "50");
    set(&mut b, 19, "40");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()), "the margins leave no room");
    set(&mut b, 19, "1,5");
    set(&mut b, 22, "0,8");
    accept(&mut b);
    let now = b.app.sheet_view().unwrap().sheet().unwrap().print.clone();
    let cm = 72. / 2.54;
    let near = |a: f32, b: f32| (a - b * cm).abs() < 0.1;
    assert!(near(now.paper.0, 20.) && near(now.paper.1, 50.) && near(now.margin[1], 1.5) && near(now.margin[4], 0.8), "{now:?}");
    // What was not touched is exact, and so are the other options.
    assert_eq!((now.margin[0], now.margin[2], now.margin[5], now.fit, now.first_page), (was.margin[0], was.margin[2], was.margin[5], was.fit, was.first_page));
    let x = &parts(&mut b)[0].1;
    assert!(x.contains("paperWidth=") && x.contains("left=\"0.1100\"") && x.contains("orientation=\"portrait\""), "{x}");
    b.app.make(Action::Undo);
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().print, was);
}

#[test]
fn letters_of_the_header() {
    let mut b = book();
    let (gone, new) = changed(&mut b, |b| {
        b.app.open_sheet_header(false);
        b.paint();
        // The zone of the centre: twelve points, in italics and blue.
        assert_eq!((text(b, 70), text(b, 71)), (String::new(), String::new()));
        set(b, 71, "12");
        b.app.dialog_action(Act::Toggle(21));
        b.app.dialog_action(Act::Color(23, Some(0x0000FF)));
        // Those of the left one, chosen in the list; and back.
        b.app.dialog_action(Act::Choose(24, 0));
        b.paint();
        assert_eq!((text(b, 70), text(b, 71)), ("Arial".into(), "14".into()));
        b.app.dialog_action(Act::Choose(24, 1));
        b.paint();
        assert_eq!(text(b, 71), "12");
    });
    assert!(gone.contains("oddHeader") || new.contains("&K0000FF"), "{gone} / {new}");
    let h = b.app.sheet_view().unwrap().sheet().unwrap().print.header.clone();
    assert_eq!(h, "&L&\"Arial,Bold\"&14&KFF0000Uno&C&12&K0000FF&\"-,Italic\"&P de &N&R&D &T");
}

/// Another line or another colour is for the borders that there are: a cell without one gets none, and what
/// was not chosen of each stays as it was.
#[test]
fn the_line_of_the_borders_of_several_cells() {
    use ::spreadsheet::styles::Stroke;
    use ::spreadsheet::{BorderSide as S, Restyle};
    let r = Range::read("F20:F23").unwrap();
    let sides = |b: &mut Bench| -> Vec<[Option<(Stroke, u32)>; 5]> {
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        (r.f0..=r.f1).map(|f| v.workbook.styles.border(v.workbook.styles.style(h.style(f, r.c0)))).map(|b| [b.left, b.right, b.up, b.bottom, b.diag]).collect()
    };
    let (green, blue, red) = (0x00FF00, 0x0000FF, 0x123456);
    let mut b = book();
    b.app.edit(|e, v| {
        e.style(&mut v.workbook, 0, r, &|f, _| match f - r.f0 {
            0 => vec![Restyle::Border(S::Left, Some((Stroke::Medium, green))), Restyle::Border(S::DiagUp, Some((Stroke::Thin, blue)))],
            2 => vec![Restyle::Border(S::Left, Some((Stroke::Double, blue))), Restyle::Border(S::Right, Some((Stroke::Thin, blue)))],
            3 => vec![Restyle::Border(S::DiagDown, Some((Stroke::Thin, green)))],
            _ => vec![],
        })
    });
    let was = sides(&mut b);
    assert_eq!(was[1], [None; 5]);
    let go = |b: &mut Bench, a: Act| {
        b.app.sheet_view().unwrap().choose(r);
        b.app.open_format(3);
        b.app.dialog_action(a);
        accept(b);
        sides(b)
    };
    let painted = go(&mut b, Act::Color(49, Some(red)));
    let mut want = was.clone();
    (want[0][0], want[0][4], want[2][0]) = (Some((Stroke::Medium, red)), Some((Stroke::Thin, red)), Some((Stroke::Double, red)));
    assert_eq!(painted, want);
    let lined = go(&mut b, Act::Choose(48, 0));
    let line = lined[0][0].unwrap().0;
    assert!(line != Stroke::Medium);
    (want[0][0], want[0][4], want[2][0]) = (Some((line, red)), Some((line, red)), Some((line, red)));
    assert_eq!(lined, want);
    // One that is put is for all.
    let put = go(&mut b, Act::Toggle(41));
    assert!(put.iter().all(|c| c[1] == Some((line, red))), "{put:?}");
}

/// What there is no half of is refused with its decimals: it was rounded, and nothing said it.
#[test]
fn numbers_without_halves_are_not_rounded() {
    type Go = fn(&mut App);
    let go: [(&str, u8, Go); 4] = [("indent", 3, |a| a.open_format(0)), ("turn", 4, |a| a.open_format(0)), ("first page", 12, |a| a.open_sheet_print(false)), ("letters of the header", 71, |a| a.open_sheet_header(false))];
    for (n, id, f) in go {
        let mut b = book();
        at(&mut b, "A2");
        f(&mut b.app);
        b.paint();
        set(&mut b, id, "2,5");
        b.app.dialog_action(Act::Accept);
        assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.clone()).as_deref(), Some("Escribe un número entero"), "{n}");
        set(&mut b, id, "3");
        accept(&mut b);
    }
    // Nor is one below zero taken for zero.
    let mut b = book();
    b.app.open_sheet_print(false);
    set(&mut b, 12, "-3");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
}

/// Each way of spacing the lines that the dialog of the paragraph has is the one that is put.
#[test]
fn every_line_spacing_is_the_one_chosen() {
    use document::LineRule::*;
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    for (i, height, want) in [(7, "2", Added(2.)), (5, "14", Exact(14.)), (7, "2", Added(2.)), (6, "14", AtLeast(14.)), (4, "1,15", Multiple(1.15)), (3, "1,15", Multiple(2.))] {
        b.app.make(Action::Writer(crate::ui::writer::Extra::Paragraph));
        b.app.dialog_action(Act::Choose(24, i));
        assert_eq!(text(&b, 7), height, "{i}");
        accept(&mut b);
        let now = b.app.writer_editor(|e| e.doc.sections[0].blocks.iter().find_map(|x| if let document::Block::Paragraph(p) = x { Some(p.prop.line_spacing) } else { None })).flatten().unwrap();
        assert_eq!(format!("{now:?}"), format!("{want:?}"));
    }
}
