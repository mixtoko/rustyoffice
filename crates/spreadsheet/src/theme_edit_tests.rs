use super::*;
use crate::rules::Definition;
use crate::stylize::Restyle;
use ooxml::theme::picked::plain;
use ooxml::Package;

const NEW: [u32; 12] = [0x101010, 0xFEFEFE, 0x203040, 0xE0E0E0, 0xAA0000, 0x00AA00, 0x0000AA, 0xAAAA00, 0x00AAAA, 0xAA00AA, 0x000080, 0x800080];

fn open(b: &[u8]) -> (Workbook, Editor) {
    let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b.to_vec(), false).unwrap())
}
fn blank() -> (Workbook, Editor) {
    open(&crate::blank::template("H").write().unwrap())
}
fn at(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn fill(l: &Workbook, f: u32, c: u32) -> Option<u32> {
    l.styles.style(l.sheets[0].style(f, c)).fill
}
fn font(l: &Workbook, f: u32, c: u32) -> crate::styles::Font {
    l.styles.font(l.styles.style(l.sheets[0].style(f, c))).clone()
}

#[test]
fn what_is_of_the_theme_changes_and_the_rest_does_not() {
    let (mut l, mut e) = blank();
    let t = l.styles.theme.clone();
    let accent = t.picked(4, 0);
    e.write(&mut l, 0, vec![(0, 0, "a".into()), (1, 0, "2".into()), (2, 0, "=A2*3".into())]).unwrap();
    e.style(&mut l, 0, at("A1"), &|_, _| vec![Restyle::Fill(Some(accent)), Restyle::Color(Some(t.picked(1, 0)))]).unwrap();
    e.style(&mut l, 0, at("B1"), &|_, _| vec![Restyle::Fill(Some(plain(accent))), Restyle::Font("Arial".into())]).unwrap();
    e.style(&mut l, 0, at("C1"), &|_, _| vec![Restyle::Fill(Some(t.picked(5, 80)))]).unwrap();
    e.apply_cell_style(&mut l, 0, at("D1"), "Accent2").unwrap();
    let scale = Definition { kind: "colorScale".into(), colors: vec![t.picked(4, 0), 0x123456], limits: vec![crate::rules::Limit::new("min", ""), crate::rules::Limit::new("max", "")], ..Default::default() };
    e.conditional(&mut l, 0, vec![crate::rules::NewRule { ranges: vec![at("A2:A3")], source: crate::rules::RuleSource::New(scale, None) }]).unwrap();
    assert_eq!(e.colors_and_fonts(&l), (t.colors, "Calibri Light".into(), "Calibri".into()));
    let before = e.bytes(&l).unwrap();
    e.set_colors_and_fonts(&mut l, "Mine", NEW, "Georgia", "Verdana & <co>").unwrap();
    let look = |l: &Workbook| {
        assert_eq!((fill(l, 0, 0), fill(l, 0, 1), fill(l, 0, 3)), (Some(0xAA0000), Some(0x4472C4), Some(0x00AA00)));
        assert_eq!(fill(l, 0, 2), Some(ooxml::theme::tint(0x00AA00, 0.8 - 0.8 / 32_767.)));
        assert_eq!((&*font(l, 0, 0).name, &*font(l, 0, 1).name, font(l, 0, 0).color), ("Verdana & <co>", "Arial", Some(0xFEFEFE)));
        assert_eq!((&*font(l, 5, 5).name, font(l, 5, 5).color), ("Verdana & <co>", Some(0x101010)));
        assert!(format!("{:?}", l.sheets[0].conditional).contains(&0xAA0000.to_string()));
        assert_eq!(l.styles.theme.major, "Georgia");
        let c = l.sheets[0].cell(2, 0).unwrap();
        assert_eq!(f64::from_bits(c.datum), 6.);
    };
    look(&l);
    let b = e.bytes(&l).unwrap();
    let (mut again, mut e2) = open(&b);
    look(&again);
    assert_eq!(e2.colors_and_fonts(&again), (NEW, "Georgia".into(), "Verdana & <co>".into()));
    // Cells go on being computed.
    e.write(&mut l, 0, vec![(1, 0, "5".into())]).unwrap();
    assert_eq!(f64::from_bits(l.sheets[0].cell(2, 0).unwrap().datum), 15.);
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!((fill(&l, 0, 0), &*font(&l, 0, 0).name), (Some(0x4472C4), "Calibri"));
    assert_eq!(open(&e.bytes(&l).unwrap()).0.styles.theme, open(&before).0.styles.theme);
    e.undo(&mut l, true);
    assert_eq!(fill(&l, 0, 0), Some(0xAA0000));
    // The same again is no step.
    let v = e2.version();
    e2.set_colors_and_fonts(&mut again, "Mine", NEW, "Georgia", "Verdana & <co>").unwrap();
    assert_eq!(e2.version(), v);
}

#[test]
fn texts_with_several_formats() {
    let mut q = crate::blank::template("H");
    let runs = "<r><t>one </t></r><r><rPr><b/><sz val=\"11\"/><color theme=\"4\"/><rFont val=\"Calibri\"/><family val=\"2\"/><scheme val=\"minor\"/></rPr><t>rPr> two</t></r><r><rPr><sz val=\"11\"/><color rgb=\"FF123456\"/><rFont val=\"Calibri\"/></rPr><t> three</t></r>";
    ooxml::parts::add_part(&mut q, "xl/workbook.xml", "xl/sharedStrings.xml", format!("<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si>{runs}</si></sst>").into_bytes(), "sharedStrings", "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml").unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"inlineStr\"><is>{runs}</is></c></row></sheetData>")).into_bytes());
    let (mut l, mut e) = open(&q.write().unwrap());
    let look = |l: &Workbook| {
        (0..2).map(|c| l.rich_runs(l.sheets[0].cell(0, c).unwrap()).unwrap().iter().skip(1).map(|r| (r.font.name.clone(), r.font.color)).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let old = vec![("Calibri".to_string(), Some(0x4472C4)), ("Calibri".into(), Some(0x123456))];
    assert_eq!(look(&l), [old.clone(), old.clone()]);
    e.set_colors_and_fonts(&mut l, "Mine", NEW, "Georgia", "Verdana").unwrap();
    let new = vec![("Verdana".to_string(), Some(0xAA0000)), ("Calibri".into(), Some(0x123456))];
    assert_eq!(look(&l), [new.clone(), new.clone()]);
    assert_eq!(look(&open(&e.bytes(&l).unwrap()).0), [new.clone(), new]);
    e.undo(&mut l, false);
    assert_eq!(look(&l), [old.clone(), old.clone()]);
    assert_eq!(look(&open(&e.bytes(&l).unwrap()).0), [old.clone(), old]);
}

/// One made by a program that knows no themes: its usual letters are taken to be those of the text.
#[test]
fn a_workbook_without_a_theme() {
    let mut q = crate::blank::template("H");
    let s = String::from_utf8(q.part("xl/styles.xml").unwrap()).unwrap();
    q.set("xl/styles.xml", s.replace("<scheme val=\"minor\"/>", "").replace("Calibri", "Arial").into_bytes());
    let r = String::from_utf8(q.part("xl/_rels/workbook.xml.rels").unwrap()).unwrap();
    q.set("xl/_rels/workbook.xml.rels", r.replace("/theme\"", "/other\"").into_bytes());
    let b = q.write().unwrap();
    let (mut l, mut e) = open(&b);
    e.style(&mut l, 0, at("A1"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    e.style(&mut l, 0, at("A2"), &|_, _| vec![Restyle::Font("Georgia".into())]).unwrap();
    let (colors, heading, body) = e.colors_and_fonts(&l);
    assert_eq!(body, "Arial");
    e.set_colors_and_fonts(&mut l, "Mine", NEW, &heading, &body).unwrap();
    // Only the colours: the letters are still of nobody.
    assert_eq!((&*font(&l, 0, 0).name, &*l.styles.theme.minor, l.styles.theme.colors), ("Arial", "Calibri", NEW));
    e.set_colors_and_fonts(&mut l, "Mine", colors, &heading, "Verdana").unwrap();
    let (l, _) = open(&e.bytes(&l).unwrap());
    assert_eq!((&*font(&l, 0, 0).name, &*font(&l, 1, 0).name, &*font(&l, 9, 9).name), ("Verdana", "Georgia", "Verdana"));
}

#[test]
fn odd_runs() {
    let one = |s: &str| named_runs(s, "H", "B");
    assert_eq!(one("<rPr><rFont val='x'/><scheme val='major'/></rPr>").as_deref(), Some("<rPr><rFont val='H'/><scheme val='major'/></rPr>"));
    assert_eq!(one("<x:rPr><x:scheme val=\"minor\"/><x:rFont val=\"x\"/></x:rPr><x:rPr/>").as_deref(), Some("<x:rPr><x:scheme val=\"minor\"/><x:rFont val=\"B\"/></x:rPr><x:rPr/>"));
    for s in ["", "<rPr>", "rPr>rPr>", "<rPr><rFont", "<rPr><scheme val='minor'/></rPr>", "<rPr><rFont val='B'/><scheme val='minor'/></rPr>", "<rPr><rFont val=/><scheme val='minor'/></rPr>", "<rPr><rFont val='x'/><scheme val='none'/></rPr>", "</rPr><rPr><ñ></rPr>"] {
        assert_eq!(one(s), None, "{s}");
    }
}

/// A text can say the same as a tag, many times over, and the letters after it are still found.
#[test]
fn texts_that_look_like_tags() {
    let run = |f: &str| format!("<r><rPr><rFont val=\"{f}\"/><scheme val=\"minor\"/></rPr><t>a</t></r>");
    let odd = format!("<si><t>{}</t></si><si>", "rPr>".repeat(1_000_001));
    let t = testdir::CpuTimer::start();
    assert_eq!(named_runs(&(odd.clone() + &run("Calibri")), "H", "B"), Some(odd + &run("B")));
    assert!(t.elapsed() < std::time::Duration::from_millis(1_500), "{:?}", t.elapsed());
}
