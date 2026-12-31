use crate::edit::{Editor, Axis2};
use crate::styles::HAlign;
use crate::eval::{cell_value, Value};
use crate::{Restyle, Workbook, Range};
use ooxml::Package;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn open(b: &[u8]) -> (Workbook, Editor) {
    let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b.to_vec(), false).unwrap())
}
fn empty() -> (Workbook, Editor) {
    let b = crate::blank::template("Hoja1").write().unwrap();
    open(&b)
}
fn put(e: &mut Editor, l: &mut Workbook, v: &[(&str, &str)]) {
    for (c, t) in v {
        let p = crate::cell_ref(c).unwrap();
        e.write(l, 0, vec![(p.0, p.1, t.to_string())]).unwrap();
    }
}
fn ve(l: &Workbook, i: usize, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.visible(&l.sheets[i], p.0, p.1)
}
fn f(l: &Workbook, i: usize, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.sheets[i].formula(p.0, p.1).unwrap_or_default()
}
/// Everything that is visible, to compare two workbooks.
fn all(l: &Workbook) -> String {
    let mut o = String::new();
    for h in &l.sheets {
        o += &format!("[{} {:?} {:?} {:?} {:?}]", h.name, h.merged, h.frozen, h.width.list().collect::<Vec<_>>(), h.height.list().map(|a| (a.0, a.1, a.2.round())).collect::<Vec<_>>());
        for (f, c) in h.in_range(Range { f0: 0, c0: 0, f1: u32::MAX, c1: u32::MAX }) {
            let e = l.styles.style(c.style);
            o += &format!("{}{}={:?}|{:?}|{:?}{:?}{:?}\n", crate::letters(c.col as u32), f + 1, l.editable(h, f, c.col as u32), cell_value(l, h, f, c.col as u32), l.styles.font(e), e.fill, e.h);
        }
    }
    o
}
fn saved(e: &mut Editor, l: &Workbook) -> Workbook {
    open(&e.bytes(l).unwrap()).0
}

#[test]
fn writes_computes_and_saves() {
    let (mut l, mut e) = empty();
    assert!(!e.is_modified());
    put(&mut e, &mut l, &[("A1", "10"), ("A2", "2,5"), ("A3", "=SUMA(A1:A2)"), ("B3", "=A3*2"), ("C1", "Niño <&> \u{1}x"), ("C2", "'00123"), ("C3", "25 %"), ("C4", "17/12/2026"), ("C5", "VERDADERO"), ("C6", "12,50 €"), ("D1", "a\nb")]);
    assert_eq!((ve(&l, 0, "A3"), ve(&l, 0, "B3"), ve(&l, 0, "C2")), ("12,5".into(), "25".into(), "00123".into()));
    assert_eq!((ve(&l, 0, "C3"), ve(&l, 0, "C4"), ve(&l, 0, "C5"), ve(&l, 0, "C6")), ("25%".into(), "17/12/2026".into(), "VERDADERO".into(), "12,50 €".into()));
    put(&mut e, &mut l, &[("A1", "20")]);
    assert_eq!(ve(&l, 0, "B3"), "45");
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
    assert_eq!(f(&g, 0, "A3"), "SUM(A1:A2)");
    e.mark_saved();
    assert!(!e.is_modified());
    e.undo(&mut l, false).unwrap();
    assert!(e.is_modified());
    assert_eq!((ve(&l, 0, "A1"), ve(&l, 0, "B3")), ("10".into(), "25".into()));
    assert_eq!(all(&saved(&mut e, &l)), all(&l));
    e.undo(&mut l, true).unwrap();
    assert!(!e.is_modified());
    assert_eq!(ve(&l, 0, "B3"), "45");
    while e.undo(&mut l, false).is_some() {}
    assert_eq!(l.sheets[0].num_cells(), 0);
    assert!(e.write(&mut l, 0, vec![(0, 0, "=SUMA(".into()), (1, 0, "x".into())]).is_err());
    assert_eq!(l.sheets[0].num_cells(), 0);
}

const ODD: &str = r#"<?xml version="1.0"?><x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:raro="urn:raro"><x:sheetPr raro:a="1"/><x:dimension ref="A1:C4"/><x:cols><x:col min="1" max="5" width="20" customWidth="1" raro:z="9"/></x:cols><x:sheetData raro:d="1"><!-- <x:row> --><x:row r="1" spans="1:3" raro:f="1"><x:c r="A1" raro:c="1"><x:v>1</x:v></x:c><x:c r="B1"><x:f t="shared" ref="B1:B4" si="0">A1*2</x:f><x:v>2</x:v></x:c><x:c r="C1" t="inlineStr"><x:is><x:r><x:t>dos </x:t></x:r><x:r><x:t>tramos</x:t></x:r></x:is></x:c></x:row><x:row r="2"><x:c r="A2"><x:v>2</x:v></x:c><x:c r="B2"><x:f t="shared" si="0"/><x:v>4</x:v></x:c></x:row><x:row r="4" ht="40" customHeight="1"><x:c r="A4"><x:v>4</x:v></x:c><x:c r="B4"><x:f t="shared" si="0"/><x:v>8</x:v></x:c><x:extLst><raro:q/></x:extLst></x:row></x:sheetData><x:mergeCells count="1"><x:mergeCell ref="E1:F2"/></x:mergeCells><x:extLst><x:ext uri="{A}"><raro:cosa t="&amp;"/></x:ext></x:extLst></x:worksheet>"#;

#[test]
fn keeps_the_unknown() {
    let mut q = crate::blank::template("Hoja1");
    q.set("xl/worksheets/sheet1.xml", ODD.into());
    q.set("custom/datos.bin", vec![1, 2, 3]);
    let (mut l, mut e) = open(&q.write().unwrap());
    put(&mut e, &mut l, &[("A2", "5"), ("B1", "=A1*3"), ("C3", "nuevo")]);
    assert_eq!((ve(&l, 0, "B2"), ve(&l, 0, "B4"), ve(&l, 0, "B1")), ("10".into(), "8".into(), "3".into()));
    e.style(&mut l, 0, r("A4"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    for x in ["raro:a=\"1\"", "raro:z=\"9\"", "raro:d=\"1\"", "<!-- <x:row> -->", "raro:f=\"1\"", "<x:c r=\"A1\" raro:c=\"1\"><x:v>1</x:v></x:c>", "<x:t>dos </x:t>", "<x:extLst><raro:q/></x:extLst>", "<raro:cosa t=\"&amp;\"/>", "<x:f>A2*2</x:f>", "<x:f>A4*2</x:f>", "ht=\"40\""] {
        assert!(s.contains(x), "falta {x} en {s}");
    }
    assert!(!s.contains("spans") && !s.contains("t=\"shared\""));
    assert_eq!(q.part("custom/datos.bin").unwrap(), [1, 2, 3]);
    // Inserting a row moves everything, merged cells too.
    e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
    assert_eq!((f(&l, 0, "B4"), ve(&l, 0, "B4"), l.sheets[0].merged.clone()), ("A4*2".into(), "10".into(), vec![r("E1:F4")]));
    let s = String::from_utf8(Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(s.contains("raro:f=\"1\"") && s.contains("<raro:q/>") && s.contains("<x:t>dos </x:t>"));
}

#[test]
fn formats() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1234,5"), ("B2", "x")]);
    let z = r("A1:B2");
    e.style(&mut l, 0, z, &|_, _| vec![Restyle::Bold(true), Restyle::Fill(Some(0xFFEE00)), Restyle::HAlign(HAlign::Center), Restyle::Color(Some(0x112233)), Restyle::Size(14.)]).unwrap();
    e.style(&mut l, 0, r("A1"), &|_, _| vec![Restyle::Format("#,##0.00\\ \"€\"".into()), Restyle::Borders([Some(true); 4])]).unwrap();
    let scan = |l: &Workbook| {
        let s = l.styles.style(l.sheets[0].style(0, 0)).clone();
        let fu = l.styles.font(&s).clone();
        (ve(l, 0, "A1"), fu.bold, fu.size, fu.color, s.fill, s.h, l.styles.border(&s).left.is_some())
    };
    let ok = ("1.234,50 €".to_string(), true, 14., Some(0x112233), Some(0xFFEE00), HAlign::Center, true);
    assert_eq!(scan(&l), ok);
    assert_eq!(scan(&saved(&mut e, &l)), ok);
    e.style(&mut l, 0, r("A1"), &|_, _| vec![Restyle::Decimals(-1), Restyle::Bold(false)]).unwrap();
    assert_eq!((ve(&l, 0, "A1"), scan(&l).1), ("1.234,5 €".into(), false));
    // Whole columns and rows.
    let col = Range { f0: 0, c0: 1, f1: crate::MAX_ROWS - 1, c1: 2 };
    e.style(&mut l, 0, col, &|_, _| vec![Restyle::Italic(true)]).unwrap();
    e.style(&mut l, 0, Range { f0: 4, c0: 0, f1: 4, c1: crate::MAX_COLS - 1 }, &|_, _| vec![Restyle::Strike(true)]).unwrap();
    for l in [&l, &saved(&mut e, &l)] {
        let fu = |f, c| l.styles.font(l.styles.style(l.sheets[0].style(f, c))).clone();
        assert!(fu(1, 1).italic && fu(1, 1).bold && fu(900, 2).italic && !fu(900, 3).italic);
        assert!(fu(4, 2).strike && fu(4, 2).italic && fu(4, 9).strike && !fu(4, 9).italic);
    }
    e.width(&mut l, 0, 1, 1, 133.).unwrap();
    e.height(&mut l, 0, 7, 8, 50.).unwrap();
    e.merge(&mut l, 0, r("D1:E2")).unwrap();
    e.freeze(&mut l, 0, 1, 1).unwrap();
    let g = saved(&mut e, &l);
    assert_eq!((g.sheets[0].width.size(1), g.sheets[0].height.size(8).round(), g.sheets[0].frozen, g.sheets[0].merged.len()), (133., 50., (1, 1), 1));
    assert!(g.styles.font(g.styles.style(g.sheets[0].style(900, 1))).italic);
    while e.undo(&mut l, false).is_some() {}
    assert_eq!((l.sheets[0].num_cells(), l.sheets[0].frozen, l.sheets[0].width.size(1)), (0, (0, 0), 64.));
    assert_eq!(all(&saved(&mut e, &l)), all(&l));
}

#[test]
fn decimals() {
    use crate::stylize::with_decimals as d;
    assert_eq!((d("General", 1), d("0.00%", 1), d("0.0", -1)), ("0.0".into(), "0.000%".into(), "0".into()));
    assert_eq!(d("#,##0.00\\ \"€\";[Red]-#,##0.00\\ \"€\"", -1), "#,##0.0\\ \"€\";[Red]-#,##0.0\\ \"€\"");
    assert_eq!(d("dd/mm/yyyy", 1), "dd/mm/yyyy");
}

#[test]
fn copy_move_and_fill() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1"), ("A2", "2"), ("B1", "=A1*10"), ("C1", "=B1+$A$1"), ("D1", "lunes 1")]);
    e.fill_in(&mut l, 0, r("B1"), r("B1:B4")).unwrap();
    e.fill_in(&mut l, 0, r("A1:A2"), r("A1:A4")).unwrap();
    e.fill_in(&mut l, 0, r("D1"), r("D1:D3")).unwrap();
    assert_eq!((f(&l, 0, "B4"), ve(&l, 0, "B4"), ve(&l, 0, "A4"), ve(&l, 0, "D3")), ("A4*10".into(), "40".into(), "4".into(), "lunes 3".into()));
    let c = Editor::copy(&l, 0, r("B1:C1"), String::new(), false);
    assert_eq!(e.paste(&mut l, 0, r("B6"), &c, false).unwrap(), r("B6:C6"));
    assert_eq!((f(&l, 0, "B6"), f(&l, 0, "C6")), ("A6*10".into(), "B6+$A$1".into()));
    let c = Editor::copy(&l, 0, r("B1"), String::new(), false);
    e.paste(&mut l, 0, r("F1:F3"), &c, true).unwrap();
    assert_eq!((f(&l, 0, "F2"), ve(&l, 0, "F2")), ("".into(), "10".into()));
    // When cutting, formulas follow what was moved.
    let c = Editor::copy(&l, 0, r("A1:A4"), String::new(), true);
    e.paste(&mut l, 0, r("H2"), &c, false).unwrap();
    assert_eq!((f(&l, 0, "B1"), f(&l, 0, "C1"), ve(&l, 0, "C1"), ve(&l, 0, "A1")), ("H2*10".into(), "B1+$H$2".into(), "11".into(), "".into()));
    assert_eq!(all(&saved(&mut e, &l)), all(&l));
    e.undo(&mut l, false).unwrap();
    assert_eq!((f(&l, 0, "B1"), ve(&l, 0, "C1"), ve(&l, 0, "A1")), ("A1*10".into(), "11".into(), "1".into()));
    assert_eq!(e.paste_text(&mut l, 0, (9, 0), "a\t1,5\r\n\"x\ny\"\t=SUMA(\r\n").unwrap(), r("A10:B11"));
    assert_eq!((ve(&l, 0, "B10"), ve(&l, 0, "A11"), ve(&l, 0, "B11")), ("1,5".into(), "x\ny".into(), "=SUMA(".into()));
}

#[test]
fn sorts() {
    let (mut l, mut e) = empty();
    for (i, (a, b)) in [("pera", "3"), ("Árbol", "1"), ("", "9"), ("casa", "2")].iter().enumerate() {
        put(&mut e, &mut l, &[(&format!("A{}", i + 1), a), (&format!("B{}", i + 1), b), (&format!("C{}", i + 1), &format!("=B{}*2", i + 1))]);
    }
    e.sort(&mut l, 0, r("A1:C4"), 1, true).unwrap();
    assert_eq!(["B1", "B2", "B3", "B4", "C4"].map(|c| ve(&l, 0, c)), ["9", "3", "2", "1", "2"]);
    assert_eq!(f(&l, 0, "C4"), "B4*2");
    e.sort(&mut l, 0, r("A1:C4"), 0, false).unwrap();
    assert_eq!(["A1", "A2", "A3", "A4"].map(|c| ve(&l, 0, c)), ["Árbol", "casa", "pera", ""]);
}

#[test]
fn structure() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "=SUMA(A1:A3)"), ("B1", "=FILA()")]);
    assert_eq!(e.add_sheet(&mut l, 0).unwrap(), 1);
    e.write(&mut l, 1, vec![(0, 0, "=Hoja1!A4*2".into()), (1, 0, "=Hoja1!A2".into())]).unwrap();
    assert_eq!(ve(&l, 1, "A1"), "12");
    e.insert(&mut l, 0, Axis2::Rows, 1, 1).unwrap();
    assert_eq!((f(&l, 0, "A5"), f(&l, 1, "A1"), f(&l, 1, "A2")), ("SUM(A1:A4)".into(), "Hoja1!A5*2".into(), "Hoja1!A3".into()));
    e.insert(&mut l, 0, Axis2::Rows, 2, -1).unwrap();
    assert_eq!((f(&l, 0, "A4"), ve(&l, 0, "A4"), ve(&l, 1, "A1"), ve(&l, 1, "A2")), ("SUM(A1:A3)".into(), "4".into(), "8".into(), "#¡REF!".into()));
    e.insert(&mut l, 0, Axis2::Columns, 0, 1).unwrap();
    assert_eq!((f(&l, 0, "B4"), ve(&l, 0, "C1")), ("SUM(B1:B3)".into(), "1".into()));
    e.rename(&mut l, 0, "Mis datos").unwrap();
    assert_eq!((f(&l, 1, "A1"), ve(&l, 1, "A1")), ("'Mis datos'!B4*2".into(), "8".into()));
    assert!(e.rename(&mut l, 0, "hoja2").is_err() && e.rename(&mut l, 0, "a/b").is_err());
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
    e.remove_sheet(&mut l, 0).unwrap();
    assert_eq!((l.sheets.len(), ve(&l, 0, "A1")), (1, "#¡REF!".into()));
    assert!(e.remove_sheet(&mut l, 0).is_err());
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    assert!(!q.exists("xl/worksheets/sheet1.xml") && !String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap().contains("sheet1.xml"));
    for _ in 0..2 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!((l.sheets.len(), l.sheets[0].name.as_str(), ve(&l, 1, "A1")), (2, "Hoja1", "8".into()));
    while e.undo(&mut l, false).is_some() {}
    assert_eq!((l.sheets.len(), l.sheets[0].num_cells()), (1, 0));
}

#[test]
fn csv() {
    let ida = |b: &[u8], v: &[(u32, u32, &str)]| {
        let mut l = crate::csv::read(crate::csv::decode(b.to_vec()), "a".into());
        let mut e = Editor::new(b.to_vec(), true).unwrap();
        for (f, c, t) in v {
            e.write(&mut l, 0, vec![(*f, *c, t.to_string())]).unwrap();
        }
        (e.bytes(&l).unwrap(), l, e)
    };
    assert_eq!(ida("a;b\r\n\"x\";  2 ;\r\n\r\n".as_bytes(), &[(1, 1, "a;b")]).0, b"a;b\r\n\"x\";\"a;b\";\r\n\r\n");
    assert_eq!(ida(b"a,b\n1,2", &[(3, 1, "di \"no\""), (0, 0, "")]).0, b",b\n1,2\n\n,\"di \"\"no\"\"\"");
    assert_eq!(ida(b"a\xf1o;1\n", &[(0, 1, "\u{20ac}")]).0, b"a\xf1o;\x80\n");
    assert_eq!(ida(b"a\xf1o;1\n", &[(0, 1, "\u{3b1}")]).0, "\u{feff}año;α\n".as_bytes());
    assert_eq!(ida(b"\xff\xfea\0;\0b\0", &[(0, 1, "c")]).0, b"\xff\xfea\0;\0c\0");
    assert_eq!(ida(b"", &[(0, 0, "x")]).0, b"x\n");
    let (_, mut l, mut e) = ida(b"a;00123\n1,5;=x\n", &[]);
    assert!(e.style(&mut l, 0, r("A1"), &|_, _| vec![Restyle::Bold(true)]).is_err() && e.add_sheet(&mut l, 0).is_err());
    e.to_excel(&mut l).unwrap();
    assert_eq!((cell_value(&l, &l.sheets[0], 1, 0), cell_value(&l, &l.sheets[0], 0, 1), ve(&l, 0, "B2")), (Value::Num(1.5), Value::Txt("00123".into()), "=x".into()));
    assert_eq!(all(&saved(&mut e, &l)), all(&l));
}

/// A CSV is a normal workbook while it is edited, and saving it only touches what changed.
#[test]
fn csv_as_workbook() {
    let b = b"fecha;concepto;importe;parte;tel\n05/01/2026;Luz;1.234,50;12,5%;0034\n3/2/2026;Agua;20,00 \xe2\x82\xac;5%;912\n2026-03-01T08:05;=SUM(A1);-7;1e5;1.2.3\n";
    let mut l = crate::csv::read(crate::csv::decode(b.to_vec()), "a".into());
    let shown: String = (1..4).flat_map(|f| (0..5).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c) + "|").collect();
    assert_eq!(shown, "05/01/2026|Luz|1.234,50|12,5%|0034|3/2/2026|Agua|20,00 \u{20ac}|5%|912|2026-03-01T08:05|=SUM(A1)|-7|1e5|1.2.3|");
    let mut e = Editor::new(b.to_vec(), true).unwrap();
    e.to_excel(&mut l).unwrap();
    assert!(!e.is_modified() && e.csv_losses(&l).is_empty());
    assert_eq!(e.csv_bytes(&l).unwrap(), b);
    assert_eq!((cell_value(&l, &l.sheets[0], 1, 0), cell_value(&l, &l.sheets[0], 1, 3), ve(&l, 0, "B4")), (Value::Num(46027.), Value::Num(0.125), "=SUM(A1)".into()));
    // Values, formulas and formats, as in any workbook; the XLSX has them all.
    e.write(&mut l, 0, vec![(4, 0, "4/3/2026".into()), (4, 2, "=SUMA(C2:C4)".into())]).unwrap();
    assert_eq!(e.csv_losses(&l).len(), 1);
    e.style(&mut l, 0, r("A1"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    assert_eq!((ve(&l, 0, "C5"), e.csv_losses(&l).len()), ("1.247,50".into(), 2));
    assert_eq!(all(&saved(&mut e, &l)), all(&l));
    let text = String::from_utf8(e.csv_bytes(&l).unwrap()).unwrap();
    assert!(text.starts_with(std::str::from_utf8(b).unwrap()), "{text}");
    assert!(text.ends_with("\n04/03/2026;;1.247,50;;\n"), "{text}");
    while e.undo(&mut l, false).is_some() {}
    assert_eq!(e.csv_bytes(&l).unwrap(), b);
    // With points in the file, what is new is written with points; deleted columns go away.
    let mut l = crate::csv::read("a,b,c\n1.5,2.25,x\n".into(), "a".into());
    let mut e = Editor::new(b"a,b,c\n1.5,2.25,x\n".to_vec(), true).unwrap();
    e.to_excel(&mut l).unwrap();
    e.write(&mut l, 0, vec![(1, 0, "3,75".into())]).unwrap();
    assert_eq!(e.csv_bytes(&l).unwrap(), b"a,b,c\n3.75,2.25,x\n");
    e.style(&mut l, 0, r("A2"), &|_, _| vec![Restyle::Format("0.0".into())]).unwrap();
    assert_eq!((ve(&l, 0, "A2"), e.csv_bytes(&l).unwrap()), ("3,8".into(), b"a,b,c\n3.75,2.25,x\n".to_vec()));
    e.write(&mut l, 0, vec![(0, 2, String::new()), (1, 2, String::new())]).unwrap();
    assert_eq!(e.csv_bytes(&l).unwrap(), b"a,b\n3.75,2.25\n");
}

/// A formula in a cell without a format takes the one of what it adds up.
#[test]
fn formulas_take_the_format_of_their_cells() {
    let (mut l, mut e) = empty();
    let mut put = |a: &str, t: &str| {
        let p = crate::cell_ref(a).unwrap();
        e.write(&mut l, 0, vec![(p.0, p.1, t.into())]).unwrap();
        ve(&l, 0, a)
    };
    for (a, t) in [("A1", "importe"), ("A2", "10,50 €"), ("A3", "2 €"), ("B2", "01/02/2026"), ("B3", "15/02/2026"), ("C2", "21%"), ("D2", "3"), ("E2", "8:15"), ("E3", "10:30")] {
        put(a, t);
    }
    let v = ["=SUMA(A1:A3)", "=A2*C2", "=A2+A2*C2", "=A2/D2", "=A2/A3", "=B2+30", "=B3-B2", "=D2*2", "=BUSCARV(\"x\";A1:B3;2;0)", "=SI(D2>1;A2;0)", "=100+C2", "=C2+C2", "=FECHA(2026;2;20)-B3", "=B3-FECHA(2026;2;10)", "=(B3-B2)/7", "=E3-E2", "=A2/A9", "=A3"];
    let got: Vec<String> = v.iter().map(|t| put("F1", "") + &put(&format!("G{}", v.iter().position(|x| x == t).unwrap() + 1), t)).collect();
    assert_eq!(got, ["12,50 €", "2,21 €", "12,71 €", "3,50 €", "5,25", "03/03/2026", "14", "6", "#N/D", "10,50 €", "100,21", "42%", "5", "5", "2", "2:15", "#¡DIV/0!", "2,00 €"]);
    // A cell with its own format keeps it.
    e.style(&mut l, 0, r("H1"), &|_, _| vec![Restyle::Format("0.000".into())]).unwrap();
    e.write(&mut l, 0, vec![(0, 7, "=A2".into())]).unwrap();
    assert_eq!(ve(&l, 0, "H1"), "10,500");
}

/// A chart of some columns does not cover the ones beside them.
#[test]
fn a_new_chart_goes_past_the_data() {
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, (0..8).map(|i| (i / 4, i % 4, format!("{i}"))).collect()).unwrap();
    let n = e.insert_chart(&mut l, 0, r("A1:B2"), 0).unwrap();
    let crate::Anchor::OneCell(p, ..) = &l.sheets[0].objects[n].anchor else { panic!() };
    assert_eq!(p.col, 4);
}

/// Many random changes: what is saved is always what is visible, and undo goes back to the start.
#[test]
fn random_edits() {
    let mut s = 12345u64;
    let mut random = move |n: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % n
    };
    for roundtrip in 0..25 {
        let (mut l, mut e) = if roundtrip % 2 == 0 {
            empty()
        } else {
            let mut q = crate::blank::template("Hoja1");
            q.set("xl/worksheets/sheet1.xml", ODD.into());
            open(&q.write().unwrap())
        };
        let start = all(&l);
        let mut states = vec![];
        for _ in 0..40 {
            let i = random(l.sheets.len() as u64) as usize;
            let (f, c) = (random(8) as u32, random(6) as u32);
            let g = Range { f0: f, c0: c, f1: f + random(3) as u32, c1: c + random(3) as u32 };
            let before = all(&l);
            let v = e.version();
            let r = match random(12) {
                0..=2 => e.write(&mut l, i, vec![(f, c, random(100).to_string())]),
                3 | 4 => e.write(&mut l, i, vec![(f, c, format!("=SUMA(A{}:{}{})+{}{}", random(6) + 1, crate::letters(random(5) as u32), random(8) + 1, crate::letters(random(6) as u32), random(8) + 1))]),
                5 => e.delete(&mut l, i, g),
                6 => e.style(&mut l, i, g, &|f, _| vec![Restyle::Bold(f % 2 == 0)]),
                7 => e.insert(&mut l, i, if f % 2 == 0 { Axis2::Rows } else { Axis2::Columns }, c, if random(2) == 0 { 1 } else { -1 }),
                8 => {
                    let c = Editor::copy(&l, i, g, String::new(), random(2) == 0);
                    e.paste(&mut l, i, Range::single(random(8) as u32, random(6) as u32), &c, false).map(|_| ())
                }
                9 => e.fill_in(&mut l, i, Range { f1: f, ..g }, Range { f1: f + 3, ..g }),
                10 => e.add_sheet(&mut l, i).map(|_| ()),
                _ => e.rename(&mut l, i, &format!("Hoja {}", random(1000))),
            };
            match r {
                Ok(()) => {
                    if e.version() != v {
                        states.push(before);
                    }
                }
                Err(_) => assert_eq!(before, all(&l)),
            }
            if random(6) == 0 {
                assert_eq!(all(&saved(&mut e, &l)), all(&l));
            }
        }
        let end = all(&l);
        assert_eq!(all(&saved(&mut e, &l)), end);
        for x in states.iter().rev() {
            e.undo(&mut l, false).unwrap();
            assert_eq!(&all(&l), x);
        }
        assert_eq!(all(&l), start);
        assert_eq!(all(&saved(&mut e, &l)), start);
        while e.undo(&mut l, true).is_some() {}
        assert_eq!(all(&l), end);
        assert_eq!(all(&saved(&mut e, &l)), end);
    }
}
#[test]
fn legacy_and_modern_comments() {
    let mut q = crate::blank::template("H");
    let rel = |t: &str| format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{t}");
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships><Relationship Id='a' Type='{}' Target='../c.xml'/><Relationship Id='b' Type='{}' Target='../t.xml'/></Relationships>", rel("comments"), rel("threadedComment")).into_bytes());
    q.set("xl/c.xml", "<comments><authors><author>Ana</author></authors><commentList><comment ref='B2' authorId='0'><text><r><t>Mira</t></r></text></comment><comment ref='C3' authorId='0'><text><t>relleno</t></text></comment></commentList></comments>".into());
    q.set("xl/t.xml", "<ThreadedComments><threadedComment ref='C3' personId='1'><text>Hola</text></threadedComment><threadedComment ref='C3'><text>Adiós</text></threadedComment></ThreadedComments>".into());
    q.set("xl/persons/person.xml", "<personList><person id='1' displayName='Eva'/></personList>".into());
    let (l, _) = open(&q.write().unwrap());
    let v: Vec<(&(u32, u32), &str)> = l.sheets[0].comments.iter().map(|c| (c.0, c.1.as_str())).collect();
    assert_eq!(v, [(&(1, 1), "Ana:\nMira"), (&(2, 2), "Eva:\nHola\n\nAdiós")]);
}
/// A paper without a number is still there after changing something else of the page, and goes when another is chosen.
#[test]
fn a_paper_of_its_own_is_kept() {
    use ooxml::paper::Page;
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "x")]);
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
    // Beside the number that a new sheet has.
    q.set("xl/worksheets/sheet1.xml", x.replace("<pageSetup ", "<pageSetup paperWidth=\"100mm\" paperHeight=\"15cm\" ").into_bytes());
    let (mut l, mut e) = open(&q.write().unwrap());
    let size = |b: &[u8]| open(b).0.sheets[0].print.paper;
    let near = |a: (f32, f32), b: (f32, f32)| assert!((a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1, "{a:?} {b:?}");
    near(l.sheets[0].print.paper, (283.46, 425.2));
    e.page(&mut l, 0, Page::Gridlines(true)).unwrap();
    near(size(&e.bytes(&l).unwrap()), (283.46, 425.2));
    e.page(&mut l, 0, Page::Rotated(true)).unwrap();
    near(size(&e.bytes(&l).unwrap()), (425.2, 283.46));
    e.page(&mut l, 0, Page::Paper(6)).unwrap();
    near(size(&e.bytes(&l).unwrap()), (708.7, 498.9));
}
#[test]
fn paper_saves_and_undoes() {
    use ooxml::paper::Page;
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "x")]);
    let before = l.sheets[0].print.clone();
    for p in [Page::Paper(1), Page::Rotated(true), Page::Margins(2), Page::Fit(Some((1, 0))), Page::Gridlines(true)] {
        e.page(&mut l, 0, p).unwrap();
    }
    let i = open(&e.bytes(&l).unwrap()).0.sheets[0].print.clone();
    assert_eq!((i.paper.0.round(), i.paper.1.round(), i.fit, i.gridlines), (1191., 842., Some((1, 0)), true));
    assert_eq!(ooxml::paper::margins([i.margin[2], i.margin[1], i.margin[3], i.margin[0]], true), Some(2));
    e.page(&mut l, 0, Page::Fit(None)).unwrap();
    assert_eq!(open(&e.bytes(&l).unwrap()).0.sheets[0].print.fit, None);
    for _ in 0..6 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(l.sheets[0].print, before);
}
#[test]
fn header_and_footer() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "x")]);
    e.set_header_footer(&mut l, 0, false, "Pérez & hijos", false).unwrap();
    e.set_header_footer(&mut l, 0, true, "12 uvas", true).unwrap();
    let i = open(&e.bytes(&l).unwrap()).0.sheets[0].print.clone();
    assert_eq!(i.area(false), ("Pérez & hijos".into(), false, false));
    assert_eq!(i.area(true), ("12 uvas".into(), true, false));
    assert!(e.set_header_footer(&mut l, 0, true, &"a".repeat(300), true).is_err());
    let unusual = crate::Print { footer: "&L&\"Arial,Bold\"&12Hola&R&D".into(), ..i };
    assert_eq!(unusual.area(true), ("Hola".into(), false, true));
}
fn column(l: &Workbook, c: &str, n: u32) -> Vec<String> {
    (1..=n).map(|f| ve(l, 0, &format!("{c}{f}"))).collect()
}
#[test]
fn filter_hidden_rows_are_untouched() {
    let make = || {
        let (mut l, mut e) = empty();
        let v = [("A1", "tipo"), ("B1", "n"), ("C1", "doble"), ("A2", "rojo"), ("A3", "azul"), ("A4", "rojo"), ("A5", "verde"), ("B2", "3"), ("B3", "2"), ("B4", "1"), ("B5", "4"), ("C2", "=B2*2"), ("C3", "=B3*2"), ("C4", "=B4*2"), ("C5", "=B5*2"), ("A6", "fin")];
        put(&mut e, &mut l, &v);
        e.filter_values(&mut l, 0, Some(r("A1:C5"))).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["rojo".into(), "verde".into()])).unwrap();
        (l, e)
    };
    let (mut l, mut e) = make();
    e.delete(&mut l, 0, r("B2:B5")).unwrap();
    assert_eq!(column(&l, "B", 5), ["n", "", "2", "", ""]);
    e.undo(&mut l, false);
    // Copying brings only what is visible, with the formulas adjusted to their new row.
    let c = Editor::copy(&l, 0, r("A2:C5"), String::new(), false);
    e.paste(&mut l, 0, r("A10"), &c, false).unwrap();
    assert_eq!((column(&l, "A", 13)[9..].to_vec(), f(&l, 0, "C11"), ve(&l, 0, "C11")), (vec!["rojo".into(), "rojo".into(), "verde".into(), "".into()], "B11*2".into(), "2".into()));
    e.style(&mut l, 0, r("A2:A5"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    let bold = |l: &Workbook, f: u32| l.styles.font(l.styles.style(l.sheets[0].style(f, 0))).bold;
    assert_eq!((bold(&l, 1), bold(&l, 2), bold(&l, 3)), (true, false, true));
    e.sort(&mut l, 0, r("A2:C5"), 1, false).unwrap();
    assert_eq!(column(&l, "B", 5), ["n", "1", "2", "3", "4"]);
    let (mut l, mut e) = make();
    e.mark_saved();
    e.remove_rows(&mut l, 0, 1, 4).unwrap();
    assert_eq!(column(&l, "A", 4), ["tipo", "azul", "fin", ""]);
    e.undo(&mut l, false);
    assert_eq!(column(&l, "A", 6), ["tipo", "rojo", "azul", "rojo", "verde", "fin"]);
    assert!(!e.is_modified());
    e.fill_in(&mut l, 0, r("B2"), r("B2:B5")).unwrap();
    assert_eq!(column(&l, "B", 5), ["n", "3", "2", "3", "3"]);
}
/// The handle counted the rows that the filter hides: B9, B10, B12.
#[test]
fn filling_a_filtered_list_copies() {
    use crate::fill::{can_go_on, Filled};
    let make = |v: &[(&str, &str)]| {
        let (mut l, mut e) = empty();
        put(&mut e, &mut l, &[("A1", "tipo"), ("B1", "sitio"), ("C1", "n"), ("A2", "x"), ("A3", "no"), ("A4", "x"), ("A5", "no"), ("A6", "x"), ("A7", "x")]);
        put(&mut e, &mut l, v);
        e.filter_values(&mut l, 0, Some(r("A1:C7"))).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["x".into()])).unwrap();
        (l, e)
    };
    let (mut l, mut e) = make(&[("B2", "B9"), ("C2", "=ROW()*2+A1")]);
    e.fill_in(&mut l, 0, r("B2:C2"), r("B2:C7")).unwrap();
    assert_eq!(column(&l, "B", 7), ["sitio", "B9", "", "B9", "", "B9", "B9"]);
    assert_eq!((f(&l, 0, "C4"), f(&l, 0, "C7")), ("ROW()*2+A3".into(), "ROW()*2+A6".into()));
    assert_eq!(can_go_on(&l, 0, r("B2"), r("B2:B7")), Some((false, true)));
    // Asked for, the series goes along what is seen.
    e.fill_as(&mut l, 0, r("B2"), r("B2:B7"), Filled::Series, true).unwrap();
    assert_eq!(column(&l, "B", 7), ["sitio", "B9", "", "B10", "", "B11", "B12"]);
    // What is hidden among the cells it starts from does not count either, up or down.
    let (mut l, mut e) = make(&[("B2", "1"), ("B3", "50"), ("B4", "2")]);
    e.fill_in(&mut l, 0, r("B2:B4"), r("B2:B7")).unwrap();
    assert_eq!(column(&l, "B", 7), ["sitio", "1", "50", "2", "", "1", "2"]);
    let (mut l, mut e) = make(&[("B6", "a"), ("B7", "b")]);
    e.fill_in(&mut l, 0, r("B6:B7"), r("B2:B7")).unwrap();
    assert_eq!(column(&l, "B", 7), ["sitio", "a", "", "b", "", "a", "b"]);
    let (mut l, mut e) = make(&[("B2", "5")]);
    e.fill_copy(&mut l, 0, r("B2"), r("B2:B7")).unwrap();
    assert_eq!(column(&l, "B", 7), ["sitio", "5", "", "6", "", "7", "8"]);
}
/// One cell pasted over a filtered column went into the rows that are not seen too.
#[test]
fn pasting_a_row_in_a_filtered_list_leaves_what_is_hidden() {
    use crate::paste::{Paste, Special};
    let make = || {
        let (mut l, mut e) = empty();
        put(&mut e, &mut l, &[("A1", "tipo"), ("B1", "n"), ("C1", "m"), ("A2", "x"), ("A3", "no"), ("A4", "x"), ("A5", "no"), ("A6", "x"), ("B3", "50"), ("B5", "=A5"), ("E1", "7"), ("F1", "=E1*2")]);
        e.style(&mut l, 0, r("E1"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        e.filter_values(&mut l, 0, Some(r("A1:C6"))).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["x".into()])).unwrap();
        (l, e)
    };
    let bold = |l: &Workbook| (1..6).map(|f| l.styles.font(l.styles.style(l.sheets[0].style(f, 1))).bold).collect::<Vec<_>>();
    let (mut l, mut e) = make();
    let c = Editor::copy(&l, 0, r("E1:F1"), String::new(), false);
    e.paste(&mut l, 0, r("B2:C6"), &c, false).unwrap();
    assert_eq!((column(&l, "B", 6), column(&l, "C", 6)), (["n", "7", "50", "7", "no", "7"].map(String::from).to_vec(), ["m", "14", "", "14", "", "14"].map(String::from).to_vec()));
    assert_eq!((bold(&l), f(&l, 0, "C6"), f(&l, 0, "B5")), (vec![true, false, true, false, true], "B6*2".into(), "A5".into()));
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, "B", 6), ["n", "", "50", "", "no", ""]);
    let c = Editor::copy(&l, 0, r("E1"), String::new(), false);
    e.paste(&mut l, 0, r("B2:B6"), &c, true).unwrap();
    assert_eq!((column(&l, "B", 6), bold(&l)), (["n", "7", "50", "7", "no", "7"].map(String::from).to_vec(), vec![false; 5]));
    for what in [Paste::All, Paste::Values, Paste::Formulas, Paste::Formats] {
        let (mut l, mut e) = make();
        e.paste_special(&mut l, 0, r("B2:B6"), &c, Special { what, ..Default::default() }).unwrap();
        assert_eq!((ve(&l, 0, "B3"), ve(&l, 0, "B5"), f(&l, 0, "B5")), ("50".into(), "no".into(), "A5".into()), "{what:?}");
        assert_eq!((bold(&l)[1], bold(&l)[3]), (false, false), "{what:?}");
        assert_eq!(ve(&l, 0, "B6"), if what == Paste::Formats { "" } else { "7" }, "{what:?}");
    }
    // Several rows, or a single cell, go where they are told.
    let (mut l, mut e) = make();
    e.paste(&mut l, 0, r("B3"), &c, false).unwrap();
    assert_eq!(ve(&l, 0, "B3"), "7");
}
/// A total goes on reading as many rows above as it did, also when some that are not seen stay.
#[test]
fn formulas_of_rows_that_were_not_together() {
    let (mut l, mut e) = empty();
    let v = [("A1", "tipo"), ("B1", "n"), ("A2", "azul"), ("A3", "azul"), ("A4", "azul"), ("A5", "rojo"), ("B2", "1"), ("B3", "2"), ("B4", "3"), ("B5", "4"), ("A6", "rojo"), ("B6", "=SUM(B2:B5)")];
    put(&mut e, &mut l, &v);
    e.filter_values(&mut l, 0, Some(r("A1:B5"))).unwrap();
    e.filter_column(&mut l, 0, 0, Some(vec!["rojo".into()])).unwrap();
    let c = Editor::copy(&l, 0, r("A1:B6"), String::new(), false);
    e.paste(&mut l, 0, r("A11"), &c, false).unwrap();
    assert_eq!((column(&l, "A", 13)[10..].to_vec(), f(&l, 0, "B13")), (vec!["tipo".into(), "rojo".into(), "rojo".into()], "SUM(B9:B12)".into()));
    // A link goes to the row that was seen.
    e.paste_special(&mut l, 0, r("D11"), &c, crate::paste::Special { link: true, ..Default::default() }).unwrap();
    assert!(f(&l, 0, "E12").ends_with("!$B$5"), "{}", f(&l, 0, "E12"));
    // The same with several ranges at once.
    e.filter_column(&mut l, 0, 0, None).unwrap();
    let c = Editor::copy_many(&l, 0, &[r("A1:B1"), r("A6:B6")], String::new()).unwrap();
    e.paste(&mut l, 0, r("H20"), &c, false).unwrap();
    assert_eq!(f(&l, 0, "I21"), "SUM(I17:I20)");
}
#[test]
fn sheet_named_with_entities_or_lowercase() {
    let mut l0 = empty();
    l0.1.rename(&mut l0.0, 0, "Año").unwrap();
    let i = l0.1.add_sheet(&mut l0.0, 0).unwrap();
    put(&mut l0.1, &mut l0.0, &[("A5", "50")]);
    l0.1.write(&mut l0.0, i, vec![(0, 0, "=Año!A5".into())]).unwrap();
    let b = l0.1.bytes(&l0.0).unwrap();
    for other in ["A&#241;o!A5", "año!A5"] {
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let p = q.names().find(|n| n.contains("sheet2")).unwrap().to_string();
        let s = String::from_utf8(q.part(&p).unwrap()).unwrap();
        assert!(s.contains("Año!A5"), "{s}");
        q.set(&p, s.replace("Año!A5", other).into_bytes());
        let (mut l, mut e) = open(&q.write().unwrap());
        e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        assert_eq!((f(&l, i, "A1").to_lowercase(), ve(&l, i, "A1")), ("año!a6".into(), "50".into()), "{other}");
    }
}
#[test]
fn moving_cells_carries_names_and_rules() {
    let mut q = crate::blank::template("H");
    let p = q.names().find(|n| n.ends_with("workbook.xml")).unwrap().to_string();
    let s = String::from_utf8(q.part(&p).unwrap()).unwrap();
    q.set(&p, s.replace("</sheets>", "</sheets><definedNames><definedName name=\"Total\">H!$A$3</definedName></definedNames>").into_bytes());
    let h = q.names().find(|n| n.contains("sheet1.xml") && !n.contains("rels")).unwrap().to_string();
    let s = String::from_utf8(q.part(&h).unwrap()).unwrap();
    let cf = "<conditionalFormatting sqref=\"C1:C5\"><cfRule type=\"expression\" priority=\"1\"><formula>$A$3&gt;1</formula></cfRule></conditionalFormatting>";
    let s = if s.contains("<pageMargins") { s.replace("<pageMargins", &format!("{cf}<pageMargins")) } else { s.replace("</worksheet>", &format!("{cf}</worksheet>")) };
    q.set(&h, s.into_bytes());
    let (mut l, mut e) = open(&q.write().unwrap());
    put(&mut e, &mut l, &[("A3", "30"), ("B1", "=Total*2"), ("B2", "=A3+1")]);
    assert_eq!(ve(&l, 0, "B1"), "60");
    let c = Editor::copy(&l, 0, r("A3"), String::new(), true);
    e.paste(&mut l, 0, r("A10"), &c, false).unwrap();
    assert_eq!((ve(&l, 0, "B1"), ve(&l, 0, "B2"), l.names[0].formula.as_str()), ("60".into(), "31".into(), "H!$A$10"));
    put(&mut e, &mut l, &[("A10", "5")]);
    assert_eq!(ve(&l, 0, "B1"), "10");
    let x = String::from_utf8(Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part(&h).unwrap()).unwrap();
    assert!(x.contains("<formula>$A$10&gt;1"), "{x}");
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!((ve(&l, 0, "A3"), l.names[0].formula.as_str()), ("30".into(), "H!$A$3"));
}
#[test]
fn dynamic_array_keeps_its_mark() {
    let mut q = crate::blank::template("H");
    let h = q.names().find(|n| n.contains("sheet1.xml") && !n.contains("rels")).unwrap().to_string();
    q.set(&h, b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"C1\" cm=\"1\"><f t=\"array\" ref=\"C1:C2\">_xlfn.UNIQUE(A1:A2)</f><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"C2\"><v>2</v></c></row></sheetData></worksheet>".to_vec());
    let (mut l, mut e) = open(&q.write().unwrap());
    put(&mut e, &mut l, &[("A2", "7")]);
    let x = String::from_utf8(Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part(&h).unwrap()).unwrap();
    assert!(x.contains("cm=\"1\"") && x.contains("t=\"array\" ref=\"C1:C2\""), "{x}");
}
#[test]
fn indexed_lookups_stay_current() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "3"), ("A2", "pera"), ("A3", "=A1*3"), ("A4", "Pera"), ("A5", "7")]);
    put(&mut e, &mut l, &[("B1", "=COINCIDIR(9;A1:A5;0)"), ("B2", "=CONTAR.SI(A1:A5;\"pera\")"), ("B3", "=SUMAR.SI(A1:A5;9;A1:A5)"), ("B4", "=BUSCARV(7;A1:A5;1;FALSO)"), ("B5", "=COINCIDIR(5;A1:A5)")]);
    let v = |l: &Workbook| ["B1", "B2", "B3", "B4", "B5"].map(|c| ve(l, 0, c));
    assert_eq!(v(&l), ["3", "2", "9", "7", "1"]);
    // Changes a cell that is both data and a formula of the table: everything is recalculated with it.
    put(&mut e, &mut l, &[("A1", "4")]);
    assert_eq!(v(&l), ["#N/D", "2", "0", "7", "1"]);
    put(&mut e, &mut l, &[("A2", "12")]);
    assert_eq!(v(&l), ["#N/D", "1", "0", "7", "1"]);
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!(v(&l), ["3", "2", "9", "7", "1"]);
}
#[test]
fn array_formulas_stay_current() {
    let mut p = crate::blank::template("Hoja1");
    let n = p.names().find(|n| n.contains("worksheets/")).unwrap().to_string();
    let x = String::from_utf8(p.part(&n).unwrap()).unwrap();
    let data = "<sheetData>\
        <row r='1'><c r='A1'><v>3</v></c><c r='B1'><f t='array' ref='B1:B3'>A1:A3*2</f><v>6</v></c><c r='C1'><f t='array' ref='C1'>SUM(A1:A3*A1:A3)</f><v>14</v></c>\
        <c r='D1' cm='1'><f t='array' ref='D1:D3'>_xlfn._xlws.SORT(A1:A3)</f><v>1</v></c></row>\
        <row r='2'><c r='A2'><v>1</v></c><c r='B2'><v>2</v></c><c r='D2'><v>2</v></c></row>\
        <row r='3'><c r='A3'><v>2</v></c><c r='B3'><v>4</v></c><c r='D3'><v>3</v></c><c r='E3'><f>SUM(B1:B3)</f><v>12</v></c></row></sheetData>";
    let x = x.replacen("<sheetData/>", data, 1);
    p.set(&n, x.into_bytes());
    let (mut l, mut e) = open(&p.write().unwrap());
    let v = |l: &Workbook| ["B1", "B2", "B3", "C1", "D1", "D2", "D3", "E3"].map(|c| ve(l, 0, c)).join(" ");
    assert_eq!(v(&l), "6 2 4 14 1 2 3 12");
    put(&mut e, &mut l, &[("A2", "10")]);
    assert_eq!(v(&l), "6 20 4 113 2 3 10 30");
    assert!(e.write(&mut l, 0, vec![(2, 1, "1".into())]).is_err());
    e.undo(&mut l, false);
    assert_eq!(v(&l), "6 2 4 14 1 2 3 12");
}

#[test]
fn first_edit_with_prepared_graph() {
    let (mut l, mut e) = empty();
    let n = 6_000u32;
    let v: Vec<(u32, u32, String)> = (0..n).flat_map(|i| [(i, 0, format!("{i}")), (i, 1, format!("=A{}*2", i + 1))]).collect();
    e.write(&mut l, 0, v).unwrap();
    let b = e.bytes(&l).unwrap();
    let (mut l, mut e) = open(&b);
    e.receive_graph(crate::recalc::prepare(&l));
    put(&mut e, &mut l, &[("A10", "100")]);
    assert_eq!((ve(&l, 0, "B10"), ve(&l, 0, "B11")), ("200".into(), "20".into()));
    // A graph made from a workbook that changed since is not used.
    let (mut l, mut e) = open(&b);
    let pending = crate::recalc::prepare(&l);
    put(&mut e, &mut l, &[("A1", "7")]);
    e.receive_graph(pending);
    put(&mut e, &mut l, &[("A2", "8"), ("B3", "=A1+A2")]);
    put(&mut e, &mut l, &[("A1", "1")]);
    assert_eq!((ve(&l, 0, "B1"), ve(&l, 0, "B2"), ve(&l, 0, "B3")), ("2".into(), "16".into(), "9".into()));
}

#[test]
fn long_chains_recompute_whole() {
    // Enough formulas to be read by several threads, each depending on the one before (B) or
    // after it (C), with an error in the middle that must reach only those that need it.
    let (mut l, mut e) = empty();
    let n = 9_000u32;
    let v: Vec<(u32, u32, String)> = (0..n)
        .flat_map(|i| [(i, 0, "1".into()), (i, 1, if i == 0 { "=A1".into() } else { format!("=B{i}+A{}", i + 1) }), (i, 2, format!("=C{}+A{}", i + 2, i + 1))])
        .collect();
    e.write(&mut l, 0, v).unwrap();
    assert_eq!((ve(&l, 0, "B9000"), ve(&l, 0, "C1")), ("9000".into(), "9000".into()));
    put(&mut e, &mut l, &[("A1", "11"), ("A9000", "101")]);
    assert_eq!((ve(&l, 0, "B1"), ve(&l, 0, "B9000"), ve(&l, 0, "C1"), ve(&l, 0, "C9000")), ("11".into(), "9110".into(), "9110".into(), "101".into()));
    put(&mut e, &mut l, &[("A4000", "=1/0")]);
    assert_eq!((ve(&l, 0, "B3999"), ve(&l, 0, "C4001")), ("4009".into(), "5100".into()));
    assert!(ve(&l, 0, "B9000").starts_with('#') && ve(&l, 0, "C1").starts_with('#'));
}

/// A big file is checked on another thread while something else is done with it.
#[test]
fn nothing_comes_out_of_a_wrong_file() {
    let (mut l, mut e) = empty();
    let mut x = 7u64;
    let v = (0..40_000u32).map(|i| {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (i / 8, i % 8, (x >> 20).to_string())
    });
    e.write(&mut l, 0, v.collect()).unwrap();
    let (b, seen) = e.bytes_and(&l, |b| b.to_vec()).unwrap();
    assert!(b.len() > 256 << 10 && b == seen);
    assert_eq!(b, e.bytes(&l).unwrap());
    // On screen there is something that has not been written.
    let mut other = l.clone();
    std::sync::Arc::make_mut(&mut other.sheets[0]).set_value(3, 3, Value::Num(1.5));
    assert!(e.bytes_and(&other, |_| ()).unwrap_err().contains("D4"));
}

/// A number too big for a cell was infinite, and then the workbook could not be saved.
#[test]
fn a_number_too_big_does_not_stop_saving() {
    let mut q = crate::blank::template("Hoja1");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let v = ["=1E399", "=-1E399", "={1E399;2}", "=1E300*1E300", "=2*3", "=SUM(A1:A2)", "1E399"];
    e.write(&mut l, 0, v.iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect()).unwrap();
    let shown = |l: &Workbook| (0..v.len()).map(|f| l.visible(&l.sheets[0], f as u32, 0)).collect::<Vec<_>>();
    let before = shown(&l);
    assert_eq!((&before[0], &before[1], &before[4]), (&"#¡NUM!".to_string(), &"#¡NUM!".to_string(), &"6".to_string()));
    let b = e.bytes(&l).unwrap();
    let m = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(shown(&m), before);
}

/// Columns of a damaged file that share some: the first one has them, on opening and after saving.
#[test]
fn columns_over_each_other() {
    let (mut l, mut e) = empty();
    e.width(&mut l, 0, 0, 0, 70.).unwrap();
    let b = e.bytes(&l).unwrap();
    let mut q = Package::from_bytes(b).unwrap();
    let n = q.names().find(|n| n.ends_with("sheet1.xml")).unwrap().to_string();
    let x = String::from_utf8(q.part(&n).unwrap().to_vec()).unwrap();
    let (i, j) = (x.find("<cols>").unwrap(), x.find("</cols>").unwrap());
    // The second one starts before; the one in the middle has no style of its own.
    let cols = "<cols><col min=\"4\" max=\"9\" width=\"30\" style=\"1\"/><col min=\"2\" max=\"5\" width=\"20\"/><col min=\"3\" max=\"3\" width=\"40\"/>";
    q.set(&n, format!("{}{cols}{}", &x[..i], &x[j..]).into_bytes());
    let looks = |l: &Workbook| (0..10).map(|c| (l.sheets[0].width.size(c), l.sheets[0].style(50, c))).collect::<Vec<_>>();
    let (mut l, mut e) = open(&q.write().unwrap());
    let before = looks(&l);
    assert_eq!(before[1..9].iter().map(|x| x.0).collect::<Vec<_>>(), [140., 140., 140., 140., 210., 210., 210., 210.]);
    assert_eq!(before[1..9].iter().map(|x| x.1).collect::<Vec<_>>(), [0, 0, 0, 0, 1, 1, 1, 1]);
    e.width(&mut l, 0, 12, 12, 70.).unwrap();
    assert_eq!(looks(&open(&e.bytes(&l).unwrap()).0), before);
}

/// Letters that make a row or a column grow, undone, leave them as they were: also in the file.
#[test]
fn undoing_gives_back_heights_and_widths() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "123456"), ("A3", "7")]);
    let sizes = |l: &Workbook| (l.sheets[0].height.size(0).round(), l.sheets[0].height.size(2).round(), l.sheets[0].width.size(0).round());
    let usual = sizes(&l);
    let col = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: 0 };
    for r in [Range::single(0, 0), col] {
        e.style(&mut l, 0, r, &|_, _| vec![Restyle::Size(40.)]).unwrap();
        e.grow_widths(&mut l, 0, &[(0, 0, 300.)]).unwrap();
        let big = sizes(&l);
        assert!(big.0 > usual.0 * 2. && big.2 > usual.2 && (r.f1 == 0 || big.1 > usual.1 * 2.), "{big:?}");
        assert_eq!(sizes(&open(&e.bytes(&l).unwrap()).0), big);
        assert!(e.undo(&mut l, false).is_some());
        assert_eq!(sizes(&l), usual);
        let after = e.bytes(&l).unwrap();
        assert_eq!(sizes(&open(&after).0), usual);
        let part = |b: &[u8]| Package::from_bytes(b.to_vec()).unwrap().part("xl/worksheets/sheet1.xml").unwrap();
        let x = String::from_utf8(part(&after)).unwrap();
        assert!(!x.contains("<col") && !x.contains(" ht="), "{x}");
        assert!(e.undo(&mut l, true).is_some());
        assert_eq!(sizes(&l), big);
        e.undo(&mut l, false);
    }
}

/// The file opens on the sheet that was in front, and only that one is selected.
#[test]
fn it_opens_on_the_sheet_that_was_in_front() {
    let (mut l, mut e) = empty();
    e.add_sheet(&mut l, 1).unwrap();
    e.undo(&mut l, false);
    assert_eq!(e.undo(&mut l, true).map(|x| x.0), Some(1));
    for i in [1, 0, 1] {
        l.active = i;
        let b = e.bytes(&l).unwrap();
        assert_eq!(open(&b).0.active, i);
        let mut q = Package::from_bytes(b).unwrap();
        let parts: Vec<String> = q.names().filter(|n| n.starts_with("xl/worksheets/sheet")).map(|n| n.to_string()).collect();
        let selected: Vec<bool> = parts.iter().map(|p| String::from_utf8(q.part(p).unwrap()).unwrap().contains("tabSelected=\"1\"")).collect();
        assert_eq!(selected.iter().filter(|x| **x).count(), 1, "{selected:?}");
    }
}
/// The results that follow from what is typed are kept apart when they are many, also if some cannot be computed that way.
#[test]
fn many_results_come_back_when_what_changed_them_is_undone() {
    use crate::{edit::What, recalc::runs::{BACK, LITTLE}};
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, vec![(0, 0, "1".into()), (0, 1, "a".into()), (0, 2, "=A$1*2".into()), (1, 1, "=B1&REPT(\"x\",$A$1)".into())]).unwrap();
    e.fill_side(&mut l, 0, Range { f0: 0, c0: 2, f1: 40, c1: 2 }, crate::cells::Side::Down).unwrap();
    e.fill_side(&mut l, 0, Range { f0: 1, c0: 1, f1: 40, c1: 1 }, crate::cells::Side::Down).unwrap();
    let seen = |l: &Workbook| (0..42).flat_map(|f| (0..3).map(move |c| (f, c))).map(|(f, c)| format!("{:?} {:?}", l.sheets[0].snapshot((0, f, c)), crate::eval::cell_value(l, &l.sheets[0], f, c))).collect::<Vec<_>>();
    let mut all = vec![seen(&l)];
    let before = BACK.get();
    LITTLE.set(true);
    // With 800 the second column is too much text, and stops half way; the formula is typed over one of those that are copies.
    for (f, c, t) in [(0, 0, "2"), (0, 0, "800"), (0, 0, "3"), (0, 0, "text"), (9, 2, "=A$1*3"), (0, 0, "2")] {
        e.write(&mut l, 0, vec![(f, c, t.into())]).unwrap();
        all.push(seen(&l));
        assert!(t.starts_with('=') || matches!(&e.done.last().unwrap().what, What::Several(v) if matches!(v[1].what, What::Results(_))), "{t}");
    }
    assert!(BACK.get() > before);
    for _ in 0..2 {
        for v in all.iter().rev().skip(1) {
            e.undo(&mut l, false);
            assert_eq!(&seen(&l), v);
        }
        for v in &all[1..] {
            e.undo(&mut l, true);
            assert_eq!(&seen(&l), v);
        }
    }
    let (saved, _) = open(&e.bytes(&l).unwrap());
    (0..41).for_each(|f| assert_eq!(crate::eval::cell_value(&saved, &saved.sheets[0], f, 2), crate::eval::cell_value(&l, &l.sheets[0], f, 2)));
}
/// Also the second time that sheets whose rows are compressed apart are saved: their parts go back to
/// what they said, and two sheets selected are a group in Excel.
#[test]
fn only_one_sheet_is_selected_however_many_times_it_is_saved() {
    let (mut l, mut e) = empty();
    e.add_sheet(&mut l, 1).unwrap();
    let start = e.bytes(&l).unwrap();
    for changed in [&[0][..], &[1], &[0, 1]] {
        let (mut l, mut e) = open(&start);
        for i in changed {
            e.write(&mut l, *i, vec![(0, 0, "7".into())]).unwrap();
        }
        for (n, active) in [1, 1, 1, 0, 0, 1, 1].into_iter().enumerate() {
            l.active = active;
            let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let selected: Vec<bool> = e.parts.iter().map(|p| String::from_utf8(q.part(p).unwrap()).unwrap().contains("tabSelected=\"1\"")).collect();
            assert_eq!(selected, [active == 0, active == 1], "{changed:?}, {n}");
        }
        // Without the one in front, the other one is.
        e.remove_sheet(&mut l, 1).unwrap();
        let x = Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part(&e.parts[0]).unwrap();
        assert!(String::from_utf8(x).unwrap().contains("tabSelected=\"1\""), "{changed:?}");
    }
}

/// A lookup counts columns and rows inside of its range: what is inserted there changes its result.
#[test]
fn lookups_after_inserting_inside_of_what_they_read() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "a"), ("B1", "1"), ("C1", "2"), ("A2", "b"), ("B2", "3"), ("C2", "4"), ("E1", "=BUSCARV(\"b\";A1:C2;3;0)"), ("E2", "=INDICE(A1:C2;2;2)"), ("E3", "=COINCIDIR(\"b\";A1:A2;0)"), ("E4", "=E3*10")]);
    let seen = |l: &Workbook, v: [&str; 4]| v.map(|c| ve(l, 0, c));
    assert_eq!(seen(&l, ["E1", "E2", "E3", "E4"]), ["4", "3", "2", "20"]);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    assert_eq!(seen(&l, ["F1", "F2", "F3", "F4"]), ["3", "0", "2", "20"]);
    e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
    assert_eq!(seen(&l, ["F1", "F4", "F5", "F6"]), ["3", "0", "4", "40"]);
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
}

/// The same with a table, also when the formula names its own row of this one or of another one.
#[test]
fn lookups_in_a_table_after_inserting_inside_of_it() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "Id"), ("B1", "Precio"), ("C1", "Uds"), ("D1", "Fila"), ("E1", "Dos"), ("A2", "1"), ("B2", "10"), ("C2", "5"), ("A3", "2"), ("B3", "20"), ("C3", "6"), ("A4", "3"), ("B4", "30"), ("C4", "7")]);
    let t = e.create_table(&mut l, 0, Range::read("A1:E4").unwrap(), true, None).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.write(&mut l, 1, vec![(0, 0, "Id".into()), (0, 1, "Busca".into()), (1, 0, "2".into()), (2, 0, "3".into())]).unwrap();
    let u = e.create_table(&mut l, 1, Range::read("A1:B3").unwrap(), true, None).unwrap();
    e.write(&mut l, 1, vec![(1, 1, format!("=BUSCARV({u}[@Id];{t};2;0)")), (0, 6, format!("=BUSCARV(2;{t};2;0)")), (1, 6, format!("=INDICE({t};2;2)"))]).unwrap();
    put(&mut e, &mut l, &[("D3", &format!("=INDICE({t}[@[Id]:[Uds]];1;3)")), ("E3", &format!("=INDICE({t}[Precio];{t}[@Id]+1)")), ("H1", &format!("=INDICE({t}[Precio];2)"))]);
    let seen = |l: &Workbook, v: [&str; 3]| (v.map(|c| ve(l, 0, c)), ["B2", "G1", "G2"].map(|c| ve(l, 1, c)));
    assert_eq!(seen(&l, ["D3", "E3", "H1"]), (["6".into(), "30".into(), "20".into()], ["20", "20", "20"].map(String::from)));
    e.insert(&mut l, 0, Axis2::Rows, 2, 1).unwrap();
    assert_eq!(seen(&l, ["D4", "E4", "H1"]), (["6".into(), "20".into(), "0".into()], ["20", "20", "0"].map(String::from)));
    e.undo(&mut l, false);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    assert_eq!(seen(&l, ["E3", "F3", "I1"]), (["20".into(), "30".into(), "20".into()], ["0", "0", "0"].map(String::from)));
}

/// A table with nothing but data, named whole: nothing in it is computed again.
#[test]
fn a_table_of_data_after_inserting_inside_of_it() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "Id"), ("B1", "Precio"), ("A2", "1"), ("B2", "10"), ("A3", "2"), ("B3", "20"), ("A4", "3"), ("B4", "30")]);
    let t = e.create_table(&mut l, 0, Range::read("A1:B4").unwrap(), true, None).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    // A name of the table, and one of that name.
    e.define_name(&mut l, None, "Todo", None, &t).unwrap();
    e.define_name(&mut l, None, "Otro", None, "Todo").unwrap();
    e.write(&mut l, 1, vec![(0, 0, format!("=INDICE({t};2;2)")), (1, 0, format!("=BUSCARV(2;{t};2;0)")), (2, 0, format!("=INDICE({t}[Precio];2)")), (3, 0, "=INDICE(Otro;2;2)".into())]).unwrap();
    let seen = |l: &Workbook| ["A1", "A2", "A3", "A4"].map(|c| ve(l, 1, c));
    assert_eq!(seen(&l), ["20", "20", "20", "20"]);
    e.insert(&mut l, 0, Axis2::Rows, 2, 1).unwrap();
    assert_eq!(seen(&l), ["0", "20", "0", "0"]);
    e.undo(&mut l, false);
    e.insert(&mut l, 0, Axis2::Rows, 2, -1).unwrap();
    assert_eq!(seen(&l), ["30", "#N/D", "30", "30"]);
    e.undo(&mut l, false);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    assert_eq!(seen(&l), ["0", "0", "20", "0"]);
}

/// A name may be of cells, of a table, of one of its columns, of another name or of a list of values.
#[test]
fn names_of_tables_and_of_other_names() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "Id"), ("B1", "Precio"), ("A2", "1"), ("B2", "10"), ("A3", "2"), ("B3", "20"), ("A4", "3"), ("B4", "30")]);
    let t = e.create_table(&mut l, 0, Range::read("A1:B4").unwrap(), true, None).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    let sheet = l.sheets[0].name.clone();
    for (n, is) in [("Todo", &*t), ("Col", &format!("{t}[Precio]")), ("Otro", "Todo"), ("Rango", &format!("{sheet}!$A$2:$B$4")), ("Rango2", "Rango"), ("Doble", &format!("{t}[Precio]*2")), ("Lista", "{1;2;3}"), ("Vuelta", "Vuelta2"), ("Vuelta2", "Vuelta")] {
        e.define_name(&mut l, None, n, None, is).unwrap();
    }
    let v = [
        ("SUMA(Col)", "60"), ("SUMA(Todo)", "66"), ("SUMA(Otro)", "66"), ("SUMA(Rango)", "66"), ("SUMA(Rango2)", "66"), ("SUMA(Doble)", "120"), ("SUMA(Lista)", "6"),
        ("INDICE(Col;2)", "20"), ("INDICE(Otro;2;2)", "20"), ("BUSCARV(3;Rango2;2;0)", "30"), ("COINCIDIR(20;Col;0)", "2"), ("CONTAR.SI(Col;\">15\")", "2"), ("SUMAPRODUCTO(Col;Col)", "1400"), ("MAX(Col)-1", "29"),
        ("FILAS(Todo)", "3"), ("INDICE(Lista;2)", "2"), ("SUMAPRODUCTO(Col*2)", "120"),
    ];
    for (k, (f, r)) in v.iter().enumerate() {
        e.write(&mut l, 1, vec![(k as u32, 9, format!("={f}"))]).unwrap();
        assert_eq!(ve(&l, 1, &format!("J{}", k + 1)), *r, "{f}");
    }
    e.write(&mut l, 1, vec![(40, 9, "=SUMA(Vuelta)".into())]).unwrap();
    // What they read changes, and they do too.
    put(&mut e, &mut l, &[("B2", "110")]);
    assert_eq!(["J1", "J3", "J5", "J6"].map(|c| ve(&l, 1, c)), ["160", "166", "166", "320"]);
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
}

/// Only what reads other cells is computed again: a book with many lookups takes no longer for a row above them.
#[test]
fn what_is_computed_again_after_inserting() {
    use crate::structure::Op;
    let (mut l, mut e) = empty();
    e.add_sheet(&mut l, 0).unwrap();
    put(&mut e, &mut l, &[("A1", "1"), ("A2", "2"), ("A3", "4"), ("A4", "8")]);
    let name = l.sheets[0].name.clone();
    let texts = [format!("=SUMA({name}!A2:A3)"), format!("=SUMA({name}!A2:INDICE({name}!A1:A4;3))"), format!("=SUMA('{name}'!$A$1:$A$4;B9)"), format!("={name}!A3*2"), "=SUMA(B7:B8)".into(), "=SUMA(B7:INDICE(B8;1))".into()];
    e.write(&mut l, 1, texts.iter().enumerate().map(|(k, t)| (k as u32, 0, t.clone())).collect()).unwrap();
    let rows = |l: &Workbook, op: Op, i: usize| crate::structure::looks_at_places(l, i, &op).into_iter().map(|p| p.1).collect::<Vec<_>>();
    let shift = |en, n| Op::Shift { axis: Axis2::Rows, en, n };
    assert_eq!(rows(&l, shift(8, 1), 0), [0u32; 0]);
    // The second is a range that only computing it says.
    assert_eq!(rows(&l, shift(0, 1), 0), [1]);
    assert_eq!(rows(&l, shift(2, 1), 0), [0, 1, 2]);
    assert_eq!(rows(&l, shift(2, -1), 0), [0, 1, 2, 3]);
    assert_eq!(rows(&l, shift(6, 1), 1), [5]);
    assert_eq!(rows(&l, shift(7, 1), 1), [4, 5]);
    e.insert(&mut l, 0, Axis2::Rows, 2, 1).unwrap();
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
}

/// `Hoja1:Hoja2!A1:A2` stays when the rows of one of them move, and there are other cells there.
#[test]
fn the_same_cells_of_several_sheets_after_inserting() {
    let (mut l, mut e) = empty();
    e.add_sheet(&mut l, 0).unwrap();
    e.add_sheet(&mut l, 1).unwrap();
    for i in 0..2 {
        e.write(&mut l, i, vec![(0, 0, "1".into()), (1, 0, "2".into()), (2, 0, "4".into())]).unwrap();
    }
    let (a, b) = (l.sheets[0].name.clone(), l.sheets[1].name.clone());
    e.write(&mut l, 2, vec![(0, 0, format!("=SUMA({a}:{b}!A1:A2)")), (1, 0, "=A1*10".into())]).unwrap();
    assert_eq!((ve(&l, 2, "A1"), ve(&l, 2, "A2")), ("6".into(), "60".into()));
    e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
    assert_eq!((ve(&l, 2, "A1"), ve(&l, 2, "A2")), ("4".into(), "40".into()));
    e.insert(&mut l, 1, Axis2::Rows, 0, -1).unwrap();
    assert_eq!((ve(&l, 2, "A1"), ve(&l, 2, "A2")), ("7".into(), "70".into()));
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
}

/// Cut cells go to another sheet with everything that names them, from any sheet.
#[test]
fn cells_cut_to_another_sheet() {
    let (mut l, mut e) = empty();
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "La otra").unwrap();
    put(&mut e, &mut l, &[("A1", "2"), ("A2", "3"), ("A3", "=A1*A2"), ("A4", "=A3+$A$3"), ("B1", "=SUMA(A1:A2)"), ("B2", "=SUMA(A1:A4)"), ("B3", "=Hoja1!A3")]);
    e.write(&mut l, 1, vec![(0, 0, "=Hoja1!A3*10".into()), (1, 0, "=SUMA(Hoja1!$A$1:$A$2)".into())]).unwrap();
    e.define_name(&mut l, None, "Uno", None, "Hoja1!$A$1").unwrap();
    e.write(&mut l, 0, vec![(5, 0, "=Uno".into())]).unwrap();
    e.set_comment(&mut l, 0, (0, 0), Some("ojo".into())).unwrap();
    let before = all(&l);
    let cut = |l: &Workbook, a: &str| Editor::copy(l, 0, r(a), String::new(), true);
    // The formula alone: what it reads stays.
    let c = cut(&l, "A3");
    e.paste(&mut l, 1, r("D5"), &c, false).unwrap();
    assert_eq!((f(&l, 1, "D5"), f(&l, 0, "A4"), f(&l, 0, "B3"), f(&l, 1, "A1")), ("Hoja1!A1*Hoja1!A2".into(), "'La otra'!D5+'La otra'!$D$5".into(), "'La otra'!D5".into(), "'La otra'!D5*10".into()));
    assert_eq!((ve(&l, 1, "D5"), ve(&l, 0, "A3"), ve(&l, 0, "A4"), ve(&l, 1, "A1"), ve(&l, 0, "B2")), ("6".into(), String::new(), "12".into(), "60".into(), "17".into()));
    e.undo(&mut l, false).unwrap();
    assert_eq!(all(&l), before);
    // All of it, with its name and its note.
    let c = cut(&l, "A1:A3");
    e.paste(&mut l, 1, r("D5"), &c, false).unwrap();
    assert_eq!((f(&l, 1, "D7"), f(&l, 0, "B1"), f(&l, 0, "B2"), f(&l, 1, "A2")), ("D5*D6".into(), "SUM('La otra'!D5:D6)".into(), "SUM(A1:A4)".into(), "SUM('La otra'!$D$5:$D$6)".into()));
    assert_eq!((ve(&l, 0, "A6"), ve(&l, 1, "A1"), l.names[0].formula.as_str()), ("2".into(), "60".into(), "'La otra'!$D$5"));
    assert_eq!((l.sheets[0].comments.len(), l.sheets[1].comments.get(&(4, 3)).map(String::as_str)), (0, Some("ojo")));
    let g = saved(&mut e, &l);
    assert_eq!(all(&g), all(&l));
    e.undo(&mut l, false).unwrap();
    assert_eq!((all(&l), l.sheets[0].comments.len(), l.names[0].formula.as_str()), (before, 1, "Hoja1!$A$1"));
}

/// Hours over a day, powers of ten and fractions keep the look they are typed with.
#[test]
fn typed_hours_powers_and_fractions() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "25:00"), ("A2", "30:15:20"), ("A3", "12:30"), ("A4", "1e3"), ("A5", "3 1/4"), ("A6", "0 1/2"), ("A7", "2 5/16")]);
    assert_eq!(["A1", "A2", "A3", "A4"].map(|c| ve(&l, 0, c)), ["25:00", "30:15:20", "12:30", "1,00E+03"]);
    assert_eq!(["A5", "A6", "A7"].map(|c| ve(&l, 0, c).trim().to_string()), ["3 1/4", "1/2", "2 5/16"]);
}
/// Totals of rows with dates among other things are numbers.
#[test]
fn a_total_with_dates_is_a_number() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1/2/2026"), ("B1", "3,50 €"), ("C1", "2"), ("D1", "=SUMA(A1:C1)"), ("A2", "1/2/2026"), ("B2", "2"), ("D2", "=SUMA(A2:B2)"), ("E1", "=SUMA(A1:A2)")]);
    assert_eq!(["D1", "D2", "E1"].map(|c| ve(&l, 0, c)), ["46059,5", "03/02/2026", "92108"]);
}
#[test]
fn formulas_that_begin_with_a_sign() {
    let (mut l, mut e) = empty();
    e.define_name(&mut l, None, "Uno", None, "Hoja1!$A$1").unwrap();
    let is = |t: &str| Editor::is_signed_formula(&l, 0, (0, 0), t);
    for t in ["+2+3", "-2*C3", "+C2", "+suma(c2;c3)", "-(1+2)", "+Hoja1!A1", "-Uno", "-A1^2"] {
        assert!(is(t), "{t}");
    }
    for t in ["=1+1", "+5", "-3,5", "-3 1/4", "+34 600 111 222", "-hola", "- dos", "-", "--", "+", "-a1b", "+hola(3)", "-5 €", "+-", "-dos tres"] {
        assert!(!is(t), "{t}");
    }
}
/// A new workbook has nothing that a CSV loses, until there is a chart in it.
#[test]
fn what_a_csv_loses_of_a_new_workbook() {
    let mut q = crate::blank::template("Hoja1");
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    assert!(e.csv_losses(&l).is_empty());
    e.package.set("xl/charts/chart1.xml", b"<c/>".to_vec());
    assert_eq!(e.csv_losses(&l).len(), 1);
}

/// A wrong result that came in the file, computed again, is saved right though nothing was edited.
#[test]
fn computed_again_it_can_be_saved() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "20"), ("A2", "40"), ("A3", "=A1+A2"), ("A4", "=A3*2")]);
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    assert!(x.contains("<v>60</v>"));
    q.set(part, x.replace("<v>60</v>", "<v>10</v>").into_bytes());
    let mut q = Package::from_bytes(q.write().unwrap()).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    assert_eq!((ve(&l, 0, "A3").as_str(), e.is_modified()), ("10", false));
    e.recalculate_all(&mut l).unwrap();
    assert_eq!((ve(&l, 0, "A3").as_str(), ve(&l, 0, "A4").as_str(), e.is_modified()), ("60", "120", true));
    assert_eq!(e.can(), (false, false));
    let g = saved(&mut e, &l);
    assert_eq!((ve(&g, 0, "A3").as_str(), ve(&g, 0, "A4").as_str()), ("60", "120"));
    // Right already: there is nothing to save.
    e.mark_saved();
    e.recalculate_all(&mut l).unwrap();
    assert!(!e.is_modified());
}

/// Merging also centres: undone at once.
#[test]
fn merging_is_one_step() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1")]);
    let r = Range::read("A1:C1").unwrap();
    e.merge(&mut l, 0, r).unwrap();
    let centred = |l: &Workbook| l.styles.style(l.sheets[0].style(0, 0)).h == crate::styles::HAlign::Center;
    assert!(centred(&l) && l.sheets[0].merged == [r]);
    e.undo(&mut l, false).unwrap();
    assert!(!centred(&l) && l.sheets[0].merged.is_empty() && ve(&l, 0, "A1") == "1");
    e.undo(&mut l, true).unwrap();
    assert!(centred(&l) && l.sheets[0].merged == [r]);
}

/// Excel takes numbers of sheets up to 65534: a file may have the last one, or one beyond.
#[test]
fn new_sheets_get_a_number_that_is_free() {
    for (last, next) in [("7", ["8", "9"]), ("65533", ["65534", "1"]), ("4294967295", ["1", "2"])] {
        let mut q = crate::blank::template("H");
        let book = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
        q.set("xl/workbook.xml", book.replace("sheetId=\"1\"", &format!("sheetId=\"{last}\"")).into_bytes());
        let (mut l, mut e) = open(&q.write().unwrap());
        e.add_sheet(&mut l, 0).unwrap();
        e.copy_sheet(&mut l, 0).unwrap();
        let book = String::from_utf8(Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/workbook.xml").unwrap()).unwrap();
        let mut ids: Vec<&str> = book.split("sheetId=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
        ids.sort_by_key(|x| (*x != last, x.parse::<u32>().unwrap() < last.parse().unwrap(), x.parse::<u32>().unwrap()));
        assert_eq!(ids, [last, next[0], next[1]]);
    }
}
/// Bold in a sheet with a format in each cell makes as many new ones, written once.
#[test]
fn many_formats_are_written_together() {
    let (mut l, mut e) = empty();
    let r = |n: u32| Range { f0: 0, c0: 0, f1: n, c1: 1 };
    let size = |f: u32, c: u32| 5. + (f * 2 + c) as f32 * 0.5;
    e.style(&mut l, 0, r(59), &|f, c| vec![Restyle::Size(size(f, c))]).unwrap();
    let n = crate::edit::STYLES_READ.get();
    e.style(&mut l, 0, r(59), &|_, _| vec![Restyle::Bold(true), Restyle::Italic(true)]).unwrap();
    let read = crate::edit::STYLES_READ.get() - n;
    // Of each cell, two fonts and two formats, with those there were of each: 120, twice.
    assert!(read <= 120 * 4 + 250, "{read}");
    let n = crate::edit::STYLES_READ.get();
    // A whole column too.
    e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: 0 }, &|_, _| vec![Restyle::Underline(true)]).unwrap();
    let read = crate::edit::STYLES_READ.get() - n;
    assert!(read <= 60 * 2 + 750, "{read}");
    let (l2, _) = open(&e.bytes(&l).unwrap());
    for l in [&l, &l2] {
        // Each different one is only once.
        let (mut seen, xfs) = (std::collections::HashSet::new(), &l.styles);
        for f in 0..60 {
            seen.extend([l.sheets[0].style(f, 0), l.sheets[0].style(f, 1)]);
        }
        assert!(seen.len() == 120 && xfs.font(xfs.style(0)).size > 5.);
        for (f, c) in [(0, 0), (30, 1), (59, 1), (59, 0)] {
            let s = l.styles.font(l.styles.style(l.sheets[0].style(f, c)));
            assert!(s.bold && s.italic && (s.size - size(f, c)).abs() < 0.01, "{f} {c} {s:?}");
        }
    }
}
/// The formats and their codes are the same ones, and in the same places, asked together or one by one.
#[test]
fn formats_together_or_one_by_one() {
    let what = |f: u32, c: u32| match (f + c) % 5 {
        0 => vec![Restyle::Size(8. + (f % 7) as f32), Restyle::Bold(f % 2 == 0)],
        1 => vec![Restyle::Format(format!("0.{}", "0".repeat(1 + (f % 9) as usize)))],
        2 => vec![Restyle::Fill(Some(f % 6 * 1000)), Restyle::Format("#,##0.00".into())],
        3 => vec![Restyle::Decimals(1), Restyle::Color(Some(f % 3))],
        _ => vec![Restyle::Clear, Restyle::Borders([Some(true), None, Some(f % 2 == 0), None])],
    };
    let all = |l: &Workbook, e: &mut Editor| {
        let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        [q.part("xl/styles.xml").unwrap(), q.part("xl/worksheets/sheet1.xml").unwrap()].map(|b| String::from_utf8(b).unwrap())
    };
    let whole = Range { f0: 0, c0: 0, f1: 24, c1: 3 };
    let ((mut l, mut e), (mut l2, mut e2)) = (empty(), empty());
    for _ in 0..2 {
        e.style(&mut l, 0, whole, &what).unwrap();
        for f in 0..=24 {
            for c in 0..=3 {
                e2.style(&mut l2, 0, Range::single(f, c), &what).unwrap();
            }
        }
    }
    assert_eq!(all(&l, &mut e), all(&l2, &mut e2));
}

/// FILE=big.xlsx cargo test --release -p spreadsheet memory_of_saving -- --ignored --nocapture
/// Peak of each half of a save over what there was open, in MB, and its time (Linux).
#[test]
#[ignore]
fn memory_of_saving() {
    let b = std::fs::read(std::env::var("FILE").unwrap()).unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let mem = |k: &str| std::fs::read_to_string("/proc/self/status").unwrap().lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap() / 1024.;
    let start = || {
        std::fs::write("/proc/self/clear_refs", "5").unwrap();
        (mem("VmRSS:"), std::time::Instant::now())
    };
    for many in [1, 2000] {
        e.write(&mut l, 0, (0..many).map(|f| (f * 40 + 3, 1, format!("{f}"))).collect()).unwrap();
        for _ in 0..3 {
            let (base, t) = start();
            let mut other = e.fork().unwrap();
            let file = other.file(&l).unwrap();
            let (wrote, t1) = (mem("VmHWM:") - base, t.elapsed());
            drop(other);
            let (now, t) = start();
            Editor::verify(&file, &l, |_| ()).unwrap();
            println!("{many} changes: writing +{wrote:.0} MB {t1:?}; checking +{:.0} MB {:?}, {} bytes", mem("VmHWM:") - base.min(now), t.elapsed(), file.len());
        }
    }
}

/// What was in the last row or column is taken away: there is room again, without saving.
#[test]
fn an_emptied_edge_leaves_room() {
    let (rows, cols) = (crate::MAX_ROWS, crate::MAX_COLS);
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1"), ("B2", "2"), ("XFD1", "x"), ("A1048576", "y")]);
    assert_eq!(l.sheets[0].used, (rows, cols));
    assert!(e.insert(&mut l, 0, Axis2::Rows, 0, 1).is_err() && e.insert(&mut l, 0, Axis2::Columns, 0, 1).is_err());
    e.delete(&mut l, 0, r("A1048576")).unwrap();
    assert_eq!(l.sheets[0].used, (2, cols));
    e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
    e.undo(&mut l, false).unwrap();
    e.delete(&mut l, 0, r("XFD1")).unwrap();
    assert_eq!(l.sheets[0].used, (2, 2));
    e.insert(&mut l, 0, Axis2::Columns, 0, 1).unwrap();
    // Undone, it is there again and nothing fits.
    for _ in 0..2 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(l.sheets[0].used, (2, cols));
    assert!(e.insert(&mut l, 0, Axis2::Columns, 0, 1).is_err());
    // A cell that keeps its look has nothing, and one that is not at the edge changes nothing.
    e.style(&mut l, 0, r("XFD1"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    put(&mut e, &mut l, &[("XFD1", ""), ("B1", "3"), ("A2", "")]);
    assert_eq!(l.sheets[0].used, (2, 2));
    let g = saved(&mut e, &l);
    assert_eq!(g.sheets[0].used, l.sheets[0].used);
    e.delete(&mut l, 0, r("A1:XFD1048576")).unwrap();
    assert_eq!(l.sheets[0].used, (0, 0));
}
/// A column whose last cells have only a look goes whole, cut or copied; and so does a row.
#[test]
fn a_whole_column_takes_its_empty_cells() {
    for cut in [false, true] {
        let (mut l, mut e) = empty();
        put(&mut e, &mut l, &[("A1", "1")]);
        e.style(&mut l, 0, r("A1:A6"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let bold = l.sheets[0].style(5, 0);
        let c = Editor::copy(&l, 0, Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: 0 }, String::new(), cut);
        e.paste(&mut l, 0, r("C1"), &c, false).unwrap();
        assert_eq!([0, 5, 6].map(|f| l.sheets[0].style(f, 2)), [bold, bold, 0], "{cut}");
        e.style(&mut l, 0, r("C9:H9"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let c = Editor::copy(&l, 0, Range { f0: 8, c0: 0, f1: 8, c1: crate::MAX_COLS - 1 }, String::new(), cut);
        e.paste(&mut l, 0, r("A12"), &c, false).unwrap();
        assert_eq!([1, 2, 7, 8].map(|c| l.sheets[0].style(11, c)), [0, bold, bold, 0], "{cut}");
        // Pasted lower, what does not fit is not a reason to leave the rest.
        e.style(&mut l, 0, r("C1048576"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let c = Editor::copy(&l, 0, Range { f0: 0, c0: 2, f1: crate::MAX_ROWS - 1, c1: 2 }, String::new(), cut);
        e.paste(&mut l, 0, r("E20"), &c, false).unwrap();
        assert_eq!(l.sheets[0].style(19, 4), l.sheets[0].style(if cut { 19 } else { 0 }, if cut { 4 } else { 2 }));
    }
}
/// Empty cells of the file that say no style, as those of an ODS: they are not left out of what their
/// column or their row takes.
#[test]
fn the_empty_cells_of_the_file_take_the_style_of_their_column() {
    use crate::{MAX_COLS, MAX_ROWS};
    let mut q = crate::blank::template("Hoja1");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let rows = "<sheetData><row r=\"2\"><c r=\"A2\"><v>1</v></c><c r=\"B2\"/></row><row r=\"4\"><c r=\"A4\"/><c r=\"B4\"/><c r=\"C4\"><v>2</v></c></row></sheetData>";
    q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", rows).into_bytes());
    let b = q.write().unwrap();
    for (range, seen) in [(Range { f0: 0, c0: 1, f1: MAX_ROWS - 1, c1: 1 }, [(1, 1), (2, 1), (3, 1)]), (Range { f0: 3, c0: 0, f1: 3, c1: MAX_COLS - 1 }, [(3, 0), (3, 1), (3, 3)])] {
        let (mut l, mut e) = open(&b);
        e.style(&mut l, 0, range, &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let bold = |l: &Workbook| seen.map(|p| l.styles.font(l.styles.style(l.sheets[0].style(p.0, p.1))).bold);
        assert_eq!(bold(&l), [true; 3]);
        assert_eq!(bold(&open(&e.bytes(&l).unwrap()).0), [true; 3], "{range:?}");
        assert!(e.undo(&mut l, false).is_some());
        assert_eq!(bold(&open(&e.bytes(&l).unwrap()).0), [false; 3]);
    }
}
/// They go with their rows and their columns.
#[test]
fn the_empty_cells_of_the_file_move_with_their_rows() {
    use crate::MAX_ROWS;
    let mut q = crate::blank::template("Hoja1");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let rows = "<sheetData><row r=\"2\"><c r=\"A2\"><v>1</v></c><c r=\"B2\"/></row><row r=\"4\"><c r=\"A4\"/><c r=\"B4\"/><c r=\"C4\"><v>2</v></c></row><row r=\"6\"><c r=\"B6\"/></row></sheetData>";
    q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", rows).into_bytes());
    let plain = q.write().unwrap();
    q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", rows).replace("</sheetData>", "</sheetData><mergeCells count=\"1\"><mergeCell ref=\"F1:G1\"/></mergeCells>").into_bytes());
    let merged = q.write().unwrap();
    for (b, how) in [&plain, &merged].into_iter().flat_map(|b| (0..8).map(move |k| (b, k))) {
        let (mut l, mut e) = open(b);
        match how {
            0 => e.insert(&mut l, 0, Axis2::Rows, 1, 2),
            1 => e.insert(&mut l, 0, Axis2::Rows, 0, -1),
            2 => e.insert(&mut l, 0, Axis2::Columns, 0, 1),
            3 => e.insert(&mut l, 0, Axis2::Columns, 0, -1),
            4 => e.insert_cells(&mut l, 0, r("B1:C2"), Axis2::Rows),
            5 => e.remove_cells(&mut l, 0, r("A1:B1"), Axis2::Rows),
            6 => e.insert_cells(&mut l, 0, r("A1:A6"), Axis2::Columns),
            _ => e.drag_cells(&mut l, 0, r("A1:B5"), r("B3:C7"), false).map(|_| ()),
        }
        .unwrap();
        for undone in [false, true] {
            if undone {
                assert!(e.undo(&mut l, false).is_some(), "{how}");
            }
            for c in 0..4 {
                e.style(&mut l, 0, Range { f0: 0, c0: c, f1: MAX_ROWS - 1, c1: c }, &|_, _| vec![Restyle::Bold(true)]).unwrap();
                let seen = open(&e.bytes(&l).unwrap()).0;
                for (f, c) in (0..12).map(|f| (f, c)) {
                    assert!(seen.styles.font(seen.styles.style(seen.sheets[0].style(f, c))).bold, "{how} {undone}: {f} {c}");
                }
                e.undo(&mut l, false).unwrap();
            }
        }
    }
}
/// One with a look of its own, whose last cell in the sheet has another: what is between is not filled with a cell
/// in each row.
#[test]
fn a_whole_column_with_a_cell_at_the_end_is_not_filled() {
    let column = |c: u32| Range { f0: 0, c0: c, f1: crate::MAX_ROWS - 1, c1: c };
    for (how, at) in [(0, "C1"), (1, "C1"), (2, "C1"), (0, "C5"), (1, "C5"), (2, "C5")] {
        let (mut l, mut e) = empty();
        put(&mut e, &mut l, &[("A1", "1"), ("A3", "=A1+1"), ("C9000", "x"), ("C9001", "y")]);
        e.style(&mut l, 0, column(0), &|_, _| vec![Restyle::Fill(Some(0xFFEE00))]).unwrap();
        e.style(&mut l, 0, r("A1048570"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let (column_look, last) = (l.sheets[0].style(50, 0), l.sheets[0].style(1_048_569, 0));
        assert!(column_look != 0 && last != column_look);
        let c = match how {
            0 => Editor::copy(&l, 0, column(0), String::new(), false),
            1 => Editor::copy_later(&std::sync::Arc::new(l.clone()), 0, column(0), String::new(), false),
            _ => Editor::copy(&l, 0, column(0), String::new(), true),
        };
        let f0 = r(at).f0;
        e.paste(&mut l, 0, r(at), &c, false).unwrap();
        let h = &l.sheets[0];
        assert!(h.num_cells() < 20_000, "{how} {at}: {}", h.num_cells());
        // What is written goes, with its look and that of the gaps; and the last one, if it fits.
        assert_eq!([0, 1, 2].map(|f| h.style(f0 + f, 2)), [column_look; 3], "{how} {at}");
        assert_eq!(h.style(1_048_569 + f0, 2), if f0 == 0 { last } else { h.style(1_048_569 + f0, 2) }, "{how} {at}");
        assert_eq!(ve(&l, 0, &format!("C{}", f0 + 3)), "2", "{how} {at}");
        // What was there is not left under it.
        assert_eq!((ve(&l, 0, "C9000"), ve(&l, 0, "C9001")), (String::new(), String::new()), "{how} {at}");
        e.undo(&mut l, false).unwrap();
        assert_eq!((ve(&l, 0, "C9000"), ve(&l, 0, "A3"), l.sheets[0].style(f0, 2)), ("x".into(), "2".into(), 0), "{how} {at}");
    }
}
/// Emptying a long sheet from its end, cell by cell, does not go through all of it each time.
#[test]
fn emptying_from_the_end_is_quick() {
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, (0..60_000).flat_map(|f| [(f, 0, "1".to_string()), (f, 1, "2".to_string())]).collect()).unwrap();
    let mut h = (*l.sheets[0]).clone();
    let t = testdir::CpuTimer::start();
    for f in (59_000..60_000).rev() {
        let c = h.cell(f, 1).map(|c| crate::Cell { kind: crate::Kind::Blank, datum: 0, ..*c });
        h.set_many(vec![(f, 1, c, None)]);
        let c = h.cell(f, 0).map(|c| crate::Cell { kind: crate::Kind::Blank, datum: 0, ..*c });
        h.set_many(vec![(f, 0, c, None)]);
        assert_eq!(h.used, (f, 2));
    }
    assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
}
/// Many cells deleted by pieces are those deleted at once, and one step to undo.
#[test]
fn many_cells_deleted_by_pieces() {
    let cells = |l: &Workbook| l.sheets[0].in_range(Range { f0: 0, c0: 0, f1: 99, c1: 9 }).map(|(f, c)| (f, c.col, c.style, c.formula, cell_value(l, &l.sheets[0], f, c.col as u32))).collect::<Vec<_>>();
    let make = || {
        let (mut l, mut e) = empty();
        let mut v: Vec<_> = (0..500).map(|i| (i / 5, i % 5, i.to_string())).collect();
        v.push((3, 7, "=SUMA(A1:A100)".into()));
        e.write(&mut l, 0, v).unwrap();
        (l, e)
    };
    let r = Range { f0: 10, c0: 1, f1: 95, c1: 20 };
    let ((mut a, mut x), (mut b, mut y)) = (make(), make());
    let before = cells(&a);
    x.delete_by(&mut a, 0, r, usize::MAX).unwrap();
    y.delete_by(&mut b, 0, r, 40).unwrap();
    assert!(cells(&a) == cells(&b) && cells(&a) != before);
    assert_eq!(x.bytes(&a).unwrap(), y.bytes(&b).unwrap());
    for (e, l) in [(&mut x, &mut a), (&mut y, &mut b)] {
        let after = cells(l);
        assert_eq!(e.undo(l, false).unwrap().1, r);
        assert_eq!(cells(l), before);
        e.undo(l, true).unwrap();
        assert_eq!(cells(l), after);
        e.delete(l, 0, Range { f0: 0, c0: 0, f1: 9, c1: 0 }).unwrap();
        assert_eq!(cell_value(l, &l.sheets[0], 3, 7), Value::Num((10..100).map(|f| f as f64 * 5.).sum()));
    }
}
/// Cells put one by one, or a few at a time, are those of making the list again.
#[test]
fn few_cells_put_apart() {
    let cell = |c: u32, n: u64| crate::Cell { datum: n, col: c as u16, style: 0, kind: crate::Kind::Num, formula: false };
    let mut dice = crate::moved_at_random_tests::Dice(55);
    let mut dice = |n: u32| dice.roll(n as usize) as u32;
    let mut h = crate::Sheet::default();
    let mut model = std::collections::BTreeMap::new();
    for f in 0..40 {
        h.set_many((0..5).map(|c| (f, c, Some(cell(c, 1)), None)).collect());
        model.extend((0..5).map(|c| ((f, c), 1)));
    }
    h.repeat_row(40, None);
    h.repeat_row(41, None);
    model.extend((40..42).flat_map(|f| (0..5).map(move |c| ((f, c), 1))));
    let mut apart = 0;
    for k in 2..3000 {
        let v: std::collections::BTreeMap<_, _> = (0..=dice(4)).map(|_| ((dice(60), dice(9)), (dice(4) > 0).then_some(k))).collect();
        let long = h.cells.len();
        h.set_many(v.iter().map(|(p, n)| (p.0, p.1, n.map(|n| cell(p.1, n)), None)).collect());
        apart += (h.cells.len() > long + v.len()) as u32;
        for (p, n) in v {
            match n {
                Some(n) => model.insert(p, n),
                None => model.remove(&p),
            };
        }
        assert!(h.rows.is_sorted_by(|a, b| a.num < b.num));
        assert_eq!(h.num_cells(), model.len());
    }
    let is: Vec<_> = (0..60).flat_map(|f| h.row(f).iter().map(move |c| ((f, c.col as u32), c.datum))).collect();
    assert_eq!(is, model.into_iter().collect::<Vec<_>>());
    assert!(apart > 100, "{apart}");
}
/// A function that does not exist is left as it is written, and says so wherever it goes.
#[test]
fn a_function_that_does_not_exist() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "3"), ("A2", "4"), ("B1", "=SUMMA(A1)"), ("C1", "=B1+1"), ("D1", "=SUMA(A1:A2)")]);
    let bad = "#¿NOMBRE?";
    assert_eq!((ve(&l, 0, "B1"), ve(&l, 0, "C1"), ve(&l, 0, "D1"), f(&l, 0, "B1")), (bad.into(), bad.into(), "7".into(), "SUMMA(A1)".into()));
    assert_eq!(l.unknown_function(0, 0, 1).as_deref(), Some("SUMMA"));
    e.fill_in(&mut l, 0, r("B1"), r("B1:B3")).unwrap();
    let c = Editor::copy(&l, 0, r("B1"), String::new(), false);
    e.paste(&mut l, 0, r("F5"), &c, false).unwrap();
    assert_eq!((ve(&l, 0, "B3"), f(&l, 0, "B3"), ve(&l, 0, "F5")), (bad.into(), "SUMMA(A3)".into(), bad.into()));
    // What it reads changes, and a row comes above.
    put(&mut e, &mut l, &[("A1", "5")]);
    e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
    assert_eq!((ve(&l, 0, "B2"), f(&l, 0, "B2")), (bad.into(), "SUMMA(A2)".into()));
    e.sort(&mut l, 0, r("A2:B3"), 0, false).unwrap();
    assert_eq!((ve(&l, 0, "B2"), ve(&l, 0, "B3")), (bad.into(), bad.into()));
    let again = saved(&mut e, &l);
    assert_eq!(all(&again), all(&l));
    // Corrected, it is computed.
    put(&mut e, &mut l, &[("B2", "=SUMA(A2)")]);
    assert_eq!((ve(&l, 0, "B2"), ve(&l, 0, "C2")), ("4".into(), "5".into()));
    while e.undo(&mut l, false).is_some() {}
    assert_eq!(ve(&l, 0, "B1"), "");
}
/// Around one there is the other value, as in Excel, and it goes on when what it reads changes.
#[test]
fn a_function_that_does_not_exist_inside_another() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "3"), ("B1", "=SI.ERROR(NOEXISTE(1);\"x\")"), ("C1", "=SI.ERROR(NOEXISTE(1);A1)"), ("D1", "=ESERROR(NOEXISTE(A1))"), ("E1", "=SI(A1>2;A1;NOEXISTE(1))")]);
    assert_eq!(["B1", "C1", "D1", "E1"].map(|p| ve(&l, 0, p)), ["x", "3", "VERDADERO", "3"]);
    put(&mut e, &mut l, &[("A1", "7")]);
    assert_eq!(ve(&l, 0, "C1"), "7");
    let again = saved(&mut e, &l);
    assert_eq!(all(&again), all(&l));
}
/// A range that ends in a name that nobody has defined, as in LibreOffice.
#[test]
fn a_range_to_a_name_that_does_not_exist() {
    let (mut l, mut e) = empty();
    let bad = "#¿NOMBRE?";
    let v = [("A1", "3"), ("A2", "4"), ("B1", "=A1:A3A2"), ("B2", "=SUMA(A1:A3A2)"), ("B3", "=fin:A1"), ("B4", "=A1:A2 fin"), ("B5", "=FILAS(A1:A2:fin)"), ("C1", "=SI.ERROR(SUMA(A1:A3A2);7)"), ("C2", "=SI(0;A1:fin;4)"), ("C3", "=SUMA(A1:fin)")];
    put(&mut e, &mut l, &v);
    let seen = |l: &Workbook| ["B1", "B2", "B3", "B4", "B5", "C1", "C2", "C3"].map(|p| ve(l, 0, p));
    assert_eq!(seen(&l), [bad, bad, bad, bad, bad, "7", "4", bad]);
    let again = saved(&mut e, &l);
    assert_eq!(all(&again), all(&l));
    e.recalculate_all(&mut l).unwrap();
    assert_eq!(seen(&l), [bad, bad, bad, bad, bad, "7", "4", bad]);
    // Once there is one with that name, it is computed.
    e.define_name(&mut l, None, "fin", None, "=Hoja1!$A$2").unwrap();
    assert_eq!((ve(&l, 0, "C3"), ve(&l, 0, "B4"), ve(&l, 0, "B5"), ve(&l, 0, "B1")), ("7".into(), "4".into(), "2".into(), bad.into()));
}
/// The ones of a circle show 0, and not their text; who reads them is calculated with that.
#[test]
fn a_circular_formula_shows_a_zero() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "=A1+1"), ("B1", "100"), ("C1", "=SUMA(A1:B1)"), ("D1", "=C1*2"), ("A2", "=B2+1"), ("B2", "=A2*2+B1"), ("C2", "=SUMA(A1:B2)"), ("D2", "=SI.ERROR(C2/A2;\"x\")")]);
    let shown = |l: &Workbook| ["A1", "C1", "D1", "A2", "B2", "C2", "D2"].map(|p| ve(l, 0, p));
    assert_eq!(shown(&l), ["0", "100", "200", "0", "0", "100", "x"]);
    assert_eq!([(0, 0), (0, 2), (0, 3), (1, 0), (1, 1), (1, 2)].map(|p| l.is_circular(0, p.0, p.1)), [true, false, false, true, true, false]);
    // The same when all is calculated at once, on opening and when only one that reads it changes.
    e.recalculate_all(&mut l).unwrap();
    assert_eq!(shown(&l), ["0", "100", "200", "0", "0", "100", "x"]);
    let mut again = saved(&mut e, &l);
    assert_eq!(all(&again), all(&l));
    assert!(again.sheets[0].warnings.iter().any(|w| w == "3 fórmulas que dependen de sí mismas: muestran 0"), "{:?}", again.sheets[0].warnings);
    let mut e2 = Editor::new(e.bytes(&l).unwrap(), false).unwrap();
    put(&mut e2, &mut again, &[("B1", "50")]);
    assert_eq!(shown(&again), ["0", "50", "100", "0", "0", "50", "x"]);
    // A circle closed later, and broken.
    put(&mut e, &mut l, &[("B1", "=D1")]);
    assert_eq!(["B1", "C1", "D1", "C2"].map(|p| ve(&l, 0, p)), ["0", "0", "0", "0"]);
    put(&mut e, &mut l, &[("B1", "5"), ("A1", "1"), ("A2", "1")]);
    assert_eq!(shown(&l), ["1", "6", "12", "1", "7", "14", "14"]);
    while e.undo(&mut l, false).is_some() {}
    assert_eq!(ve(&l, 0, "C1"), "");
}
/// Many formulas down a column that read one in a circle, as they are calculated at once.
#[test]
fn many_that_read_a_circle() {
    let (mut l, mut e) = empty();
    let v = (0..3000u32).flat_map(|f| [(f, 1, f.to_string()), (f, 2, format!("=B{}+$A$1", f + 1))]);
    e.write(&mut l, 0, v.collect()).unwrap();
    put(&mut e, &mut l, &[("A1", "=A1+1")]);
    assert_eq!(["A1", "C1", "C3000"].map(|p| ve(&l, 0, p)), ["0", "0", "2999"]);
    e.recalculate_all(&mut l).unwrap();
    assert_eq!(["A1", "C1", "C3000"].map(|p| ve(&l, 0, p)), ["0", "0", "2999"]);
}
/// A result that a file had for a function of another program is not lost because somebody types another one.
#[test]
fn a_function_of_another_program_keeps_its_result() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "4"), ("B1", "7"), ("C1", "8")]);
    let mut p = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let mut x = String::from_utf8(p.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    for (c, f) in [("B1", "BDP(A1)"), ("C1", "SUM(BDP(A1),1)")] {
        let was = x.find(&format!("<c r=\"{c}\"")).map(|i| x[i..i + x[i..].find("</c>").unwrap() + 4].to_string()).unwrap();
        x = x.replace(&was, &was.replace("<v>", &format!("<f>{f}</f><v>")));
    }
    p.set("xl/worksheets/sheet1.xml", x.into_bytes());
    let b = p.write().unwrap();
    for typed in [false, true] {
        let (mut l, mut e) = open(&b);
        assert_eq!(["B1", "C1"].map(|p| ve(&l, 0, p)), ["7", "8"]);
        if typed {
            put(&mut e, &mut l, &[("D1", "=BDP(1)"), ("E1", "=NOEXISTE(1)"), ("F1", "=SI.ERROR(NOEXISTE(1);\"x\")")]);
            assert_eq!(["B1", "C1", "D1", "E1", "F1"].map(|p| ve(&l, 0, p)), ["7", "8", "#¿NOMBRE?", "#¿NOMBRE?", "x"]);
        }
        let mut seen = vec![];
        e.recalculate(&mut l).unwrap();
        seen.push(["B1", "C1"].map(|p| ve(&l, 0, p)));
        e.recalculate_all(&mut l).unwrap();
        seen.push(["B1", "C1"].map(|p| ve(&l, 0, p)));
        put(&mut e, &mut l, &[("A1", "5")]);
        seen.push(["B1", "C1"].map(|p| ve(&l, 0, p)));
        assert!(seen.iter().flatten().all(|t| t == "7" || t == "8" || t.starts_with('=')), "{seen:?}");
    }
}
/// What a file had in one is not lost when something that it does not read changes.
#[test]
fn a_circular_formula_of_a_file_keeps_its_result() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "4"), ("B1", "=C1+A1"), ("C1", "7")]);
    // Written by a program that repeats them, with their last results.
    let mut p = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(p.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let was = x.find("<c r=\"C1\"").map(|i| x[i..i + x[i..].find("</c>").unwrap() + 4].to_string()).unwrap();
    p.set("xl/worksheets/sheet1.xml", x.replace(&was, "<c r=\"C1\"><f>B1-A1</f><v>7</v></c>").into_bytes());
    let (mut l, mut e) = open(&p.write().unwrap());
    assert_eq!(["B1", "C1"].map(|p| ve(&l, 0, p)), ["11", "7"]);
    put(&mut e, &mut l, &[("A2", "5")]);
    assert_eq!(["B1", "C1"].map(|p| ve(&l, 0, p)), ["11", "7"]);
    let again = saved(&mut e, &l);
    assert_eq!(["B1", "C1"].map(|p| ve(&again, 0, p)), ["11", "7"]);
    // Asked for again, they have none until the change is undone.
    put(&mut e, &mut l, &[("A1", "5")]);
    assert_eq!(["B1", "C1"].map(|p| ve(&l, 0, p)), ["0", "0"]);
    e.undo(&mut l, false).unwrap();
    assert_eq!(["A1", "B1", "C1"].map(|p| ve(&l, 0, p)), ["4", "11", "7"]);
}
/// The error that a file has in a formula that calls what nobody knows is not lost for trying to work it out again,
/// nor is what reads it.
#[test]
fn an_error_of_a_file_that_cannot_be_worked_out_stays() {
    // What is given to one that does not exist is not looked at.
    let (zero, name) = ("#¡DIV/0!", "#¿NOMBRE?");
    for (t, want) in [("=WENN(#¡DIV/0!^(SOMME(9999999999%)))", name), ("=#¡DIV/0!^SOMME(1)", zero), ("=1/0+SOMME(1)", zero), ("=WENN(1/0)", name)] {
        let (mut l, mut e) = empty();
        put(&mut e, &mut l, &[("A1", t), ("B1", "=A1+1"), ("C1", "=IFERROR(A1,\"no\")")]);
        let seen = |l: &Workbook| ["A1", "B1", "C1"].map(|p| (ve(l, 0, p), f(l, 0, p)));
        assert_eq!(seen(&l).map(|x| x.0), [want, want, "no"], "{t}");
        let (l2, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(seen(&l2), seen(&l), "{t}");
        assert!(l2.sheets[0].no_value.is_empty());
    }
}

/// Nobody can type `1:1A1`, but a file that brings it opens, and is saved as it was.
#[test]
fn a_file_with_stuck_references_stays_as_it_was() {
    let mut q = crate::blank::template("Hoja1");
    let was = r#"<c r="A2"><f>SUM(1:1A1)</f><v>7</v></c><c r="B2"><f>INDEX(A1:B1,1,1)A1</f><v>7</v></c>"#;
    let s = format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>7</v></c></row><row r="2">{was}</row></sheetData></worksheet>"#);
    q.set("xl/worksheets/sheet1.xml", s.into());
    let (mut l, mut e) = open(&q.write().unwrap());
    assert_eq!((ve(&l, 0, "A2"), f(&l, 0, "A2")), ("7".into(), "SUM(1:1A1)".into()));
    assert!(e.write(&mut l, 0, vec![(3, 0, "=SUM(1:1A1)".into())]).is_err());
    put(&mut e, &mut l, &[("C5", "=1+1")]);
    let s = String::from_utf8(Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(s.contains("<f>SUM(1:1A1)</f>") && s.contains("<f>INDEX(A1:B1,1,1)A1</f>"), "{s}");
}

/// An order that changes nothing leaves nothing to undo: nor columns that became wider.
#[test]
fn widths_without_a_change_do_not_follow() {
    let mut q = crate::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let was = l.sheets[0].width.size(1);
    e.grow_widths(&mut l, 0, &[(1, 1, 300.)]).unwrap();
    assert_eq!((l.sheets[0].width.size(1), e.can().0), (was, false));
}
/// Each row looks only at the ranges it meets, however many there are in the sheet.
#[test]
fn many_merged_ranges_do_not_slow_the_heights() {
    let mut q = crate::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let n = 5000;
    e.write(&mut l, 0, (0..n).flat_map(|f| (0..18).map(move |c| (f, c, "x".to_string()))).collect()).unwrap();
    std::sync::Arc::make_mut(&mut l.sheets[0]).merged = (0..300_000).map(|k| Range { f0: k, c0: 20, f1: k, c1: 21 }).collect();
    let t = std::time::Instant::now();
    e.grow_rows(&mut l, 0, (0..n).collect());
    let took = t.elapsed();
    assert!(took.as_secs() < 2, "{took:?}");
}
/// A carriage return is not read back from the file: a formula that gives one, or a text that brings it, does not
/// stop the workbook from being saved.
#[test]
fn carriage_returns_do_not_stop_saving() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "=\"a\"&CHAR(13)&CHAR(10)&\"b\""), ("A2", "=CHAR(13)"), ("A3", "=LEN(A1)")]);
    let back = saved(&mut e, &l);
    assert_eq!((ve(&back, 0, "A1").as_str(), ve(&back, 0, "A2").as_str(), ve(&back, 0, "A3").as_str()), ("a\nb", "", "4"));
    assert_eq!(f(&back, 0, "A1"), f(&l, 0, "A1"));
    // From an XML, as it is: its figures are too many for a number.
    let x = b"<r><d a='999999\r\n9999999999'/><d a='b'/></r>";
    let c = crate::brought::choices(x).unwrap();
    let t = crate::brought::extract(x, &c.list[c.best].which).unwrap();
    e.put_brought(&mut l, 0, (5, 0), &t, None).unwrap();
    assert_eq!(ve(&saved(&mut e, &l), 0, "A7"), "999999\n9999999999");
}
/// A number too big to be one is an error, wherever it comes from: no file could say it, and the workbook could
/// not be saved.
#[test]
fn endless_numbers_do_not_stop_saving() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "1E308"), ("A2", "-1E308"), ("A3", "1E308"), ("B1", "2"), ("B2", "1"), ("B3", "7")]);
    let some = ["CORREL(A1:A3,B1:B3)", "SLOPE(A1:A3,B1:B3)", "COVAR(A1:A3,A1:A3)", "FVSCHEDULE(A1,A1:A3)", "SUMX2MY2(A1:A3,B1:B3)", "SUMX2PY2(A1:A3,B1:B3)", "SUMXMY2(A1:A3,B1:B3)"];
    for (k, t) in some.iter().enumerate() {
        e.write(&mut l, 0, vec![(k as u32, 3, format!("={}", crate::functions::to_local(t)))]).unwrap();
    }
    for k in 0..some.len() {
        assert!(ve(&l, 0, &format!("D{}", k + 1)).starts_with('#'), "{}: {}", some[k], ve(&l, 0, &format!("D{}", k + 1)));
    }
    assert_eq!(all(&saved(&mut e, &l)), all(&l));
    // Many at once, that go straight to the file.
    put(&mut e, &mut l, &[("E1", "=SUMAX2MASY2($A$1:$A$3;$B$1:$B$3)")]);
    e.fill_in(&mut l, 0, r("E1"), r("E1:E200000")).unwrap();
    let back = saved(&mut e, &l);
    assert_eq!([ve(&l, 0, "E200000"), ve(&back, 0, "E1"), ve(&back, 0, "E200000")], ["#¡NUM!"; 3]);
}
/// Those that a file already has, that no program writes, do not stop it either.
#[test]
fn endless_numbers_of_a_file() {
    for t in ["1E999", "-1E999", "INF", "NaN"] {
        let (mut l, mut e) = empty();
        put(&mut e, &mut l, &[("A1", "12345"), ("A2", "=A1*2")]);
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let p = "xl/worksheets/sheet1.xml";
        let s = String::from_utf8(q.part(p).unwrap()).unwrap();
        assert!(s.contains("<v>12345</v>") && s.contains("<v>24690</v>"), "{s}");
        q.set(p, s.replace("<v>12345</v>", &format!("<v>{t}</v>")).replace("<v>24690</v>", &format!("<v>{t}</v>")).into_bytes());
        let (mut l, mut e) = open(&q.write().unwrap());
        put(&mut e, &mut l, &[("B1", "1")]);
        let mut e2 = Editor::new(saved_bytes(&mut e, &l, t), false).unwrap();
        let (mut l, _) = open(&e2.bytes(&l).unwrap());
        // Everything is written again.
        e2.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        saved_bytes(&mut e2, &l, t);
    }
}
fn saved_bytes(e: &mut Editor, l: &Workbook, what: &str) -> Vec<u8> {
    e.bytes(l).unwrap_or_else(|m| panic!("{what}: {m}"))
}
/// More than fits in a whole number closed the program, or left it working for ever.
#[test]
fn huge_arguments_end() {
    let (mut l, mut e) = empty();
    let list = [
        ("SUBTOTAL(-1E+308,B1:B2)", "#¡VALOR!"), ("EDATE(1,1E+308)", "#¡NUM!"), ("EDATE(1,-1E+308)", "#¡NUM!"), ("EOMONTH(1,1E+308)", "#¡NUM!"), ("EOMONTH(1,-1E+308)", "#¡NUM!"),
        ("PERMUT(1E+308,1E+308)", "#¡NUM!"), ("PERMUT(5,2)", "20"), ("PERMUT(5,0)", "1"), ("PERMUT(1E+15,2)", "1E+30"),
        ("CHISQ.INV(0.5,1E+308)", "#¡NUM!"), ("CHISQ.INV.RT(0.5,1E+11)", "#¡NUM!"), ("CHISQ.DIST.RT(1,1E+308)", "#¡NUM!"), ("ROUND(CHISQ.INV(0.5,10000000000),-1)", "10000000000"),
        ("GAMMA.INV(0.5,1E+308,1)", "#¡NUM!"), ("GAMMA.DIST(1,1E+308,1,TRUE)", "#¡NUM!"), ("BETA.INV(0.5,1,1E+308)", "#¡NUM!"), ("BETA.DIST(0.5,1E+308,1,TRUE)", "#¡NUM!"),
        ("VDB(1,0,1E+308,0,1E+308)", "#¡NUM!"), ("CUMIPMT(0.1,1E+308,1,1,1E+308,0)", "#¡NUM!"), ("CUMPRINC(0.1,1E+308,1,1,1E+308,0)", "#¡NUM!"),
    ];
    for (k, (t, is)) in list.iter().enumerate() {
        e.write(&mut l, 0, vec![(k as u32, 3, format!("={}", crate::functions::to_local(t)))]).unwrap();
        assert_eq!(ve(&l, 0, &format!("D{}", k + 1)), *is, "{t}");
    }
    saved(&mut e, &l);
}
/// Characters that no XML has are not taken in a name: an ODS lost them, and the sheet had another one.
#[test]
fn names_of_sheets_without_what_no_file_has() {
    let (mut l, mut e) = empty();
    for t in ["a\u{fffe}", "\u{ffff}", "a\u{1}"] {
        assert!(e.rename(&mut l, 0, t).is_err(), "{t:?}");
    }
    e.rename(&mut l, 0, "_x0041_ 😀 & <b>").unwrap();
    assert_eq!(saved(&mut e, &l).sheets[0].name, "_x0041_ 😀 & <b>");
}
