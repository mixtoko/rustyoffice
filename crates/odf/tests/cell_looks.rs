//! Every kind of border, underline and number of digits, written and read in both formats.
use ooxml::Package;
use spreadsheet::edit::Editor;
use spreadsheet::styles::Stroke;
use spreadsheet::{BorderSide, Range, Restyle, Workbook};

fn read(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}

const STROKES: [Stroke; 13] = [
    Stroke::Thin,
    Stroke::Medium,
    Stroke::Thick,
    Stroke::Double,
    Stroke::Points,
    Stroke::Dashed,
    Stroke::Hair,
    Stroke::DashDot,
    Stroke::DashDotDot,
    Stroke::MediumDashed,
    Stroke::MediumDashDot,
    Stroke::MediumDashDotDot,
    Stroke::SlantDashDot,
];
const UNDERLINES: [Restyle; 5] = [
    Restyle::Underline(false),
    Restyle::Underline(true),
    Restyle::Underlined { double: true, accounting: false },
    Restyle::Underlined { double: false, accounting: true },
    Restyle::Underlined { double: true, accounting: true },
];
const CODES: [&str; 3] = ["00000", "00,000.0", "#,##0.00\\ \"kr\""];

/// Column A has the borders, B the underlines and C the numbers.
fn check(l: &Workbook, what: &str) {
    let h = &l.sheets[0];
    for (i, s) in STROKES.iter().enumerate() {
        let b = l.styles.border(l.styles.style(h.style(i as u32, 0)));
        assert_eq!(b.bottom, Some((*s, 0x112233)), "{what}");
    }
    for (i, looks) in [(false, false, false), (true, false, false), (true, true, false), (true, false, true), (true, true, true)].into_iter().enumerate() {
        let f = l.styles.font(l.styles.style(h.style(i as u32, 1)));
        assert_eq!((f.underline, f.double, f.accounting), looks, "{what}");
    }
    for (i, c) in CODES.iter().enumerate() {
        assert_eq!(l.styles.format(h.style(i as u32, 2)).local_code(), *c, "{what}");
        assert!(l.styles.codes().iter().any(|x| x == c), "{what}");
    }
}

#[test]
fn borders_underlines_and_digits() {
    let mut q = spreadsheet::blank::template("S");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let cells = (0..13).flat_map(|f| (0..3).map(move |c| (f, c, "12".to_string()))).collect();
    e.write(&mut l, 0, cells).unwrap();
    e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: 12, c1: 2 }, &|f, c| match c {
        // The next cell shares the line: only every row has its own.
        0 => vec![Restyle::Border(BorderSide::Down, Some((STROKES[f as usize], 0x112233)))],
        1 => UNDERLINES.get(f as usize).cloned().into_iter().collect(),
        _ => CODES.get(f as usize).map(|c| Restyle::Format(c.to_string())).into_iter().collect(),
    })
    .unwrap();
    check(&l, "edited");
    e.undo(&mut l, false).unwrap();
    assert_eq!(l.styles.border(l.styles.style(l.sheets[0].style(3, 0))).bottom, None);
    e.undo(&mut l, true).unwrap();
    check(&l, "redone");
    let b = e.bytes(&l).unwrap();
    check(&read(&b), "xlsx");
    let ods = odf::sheets::from_xlsx(&b).unwrap().bytes;
    check(&read(&odf::sheets::to_xlsx(&ods).unwrap().bytes), "ods");
}

/// The two lines have their widths, and those that only LibreOffice writes are double too.
#[test]
fn double_lines_as_libreoffice_has_them() {
    let mut q = spreadsheet::blank::template("S");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let double = Some((Stroke::Double, 0));
    e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: 0, c1: 2 }, &|_, c| match c {
        0 => [BorderSide::Left, BorderSide::Right, BorderSide::Up, BorderSide::Down].map(|s| Restyle::Border(s, double)).to_vec(),
        2 => vec![Restyle::Border(BorderSide::DiagDown, double)],
        _ => vec![],
    })
    .unwrap();
    let ods = odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
    let mut p = Package::from_bytes(ods.clone()).unwrap();
    let x = String::from_utf8(p.part("content.xml").unwrap()).unwrap();
    for a in ["style:border-line-width=\"0.018cm", "style:diagonal-tl-br-widths=\"0.018cm"] {
        assert!(x.contains(a), "{x}");
    }
    let sides = |b: &[u8]| {
        let l = read(&odf::sheets::to_xlsx(b).unwrap().bytes);
        let b = l.styles.border(l.styles.style(l.sheets[0].style(0, 0)));
        [b.left, b.right, b.up, b.bottom]
    };
    assert_eq!(sides(&ods), [double; 4]);
    for kind in ["double-thin", "thinthick-smallgap", "thickthin-largegap"] {
        p.set("content.xml", x.replace("pt double ", &format!("pt {kind} ")).into_bytes());
        assert_eq!(sides(&p.write().unwrap()), [double; 4], "{kind}");
    }
}

/// Excel writes "is not blank" as different from a space, and LibreOffice has a condition for it.
#[test]
fn filters_by_blank_cells() {
    use spreadsheet::filter::{Comparison, Condition, Criterion};
    let mut q = spreadsheet::blank::template("S");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, [(0, 0, "t"), (0, 1, "u"), (1, 0, "a"), (1, 1, "1"), (2, 1, "2"), (3, 0, "b"), (3, 1, "3")].map(|(f, c, t)| (f, c, t.to_string())).to_vec()).unwrap();
    for (op, value, hidden, name) in [(Comparison::NotEquals, " ", [false, true, false], "!empty"), (Comparison::Equals, "", [true, false, true], "empty")] {
        let k = Criterion::Conditions { y: true, list: vec![Condition { op, value: value.into() }] };
        let area = l.sheets[0].filter.is_none().then_some(Range { f0: 0, c0: 0, f1: 3, c1: 1 });
        e.filter_by(&mut l, 0, 0, Some(k), area).unwrap();
        let rows = |l: &Workbook| [1, 2, 3].map(|f| l.sheets[0].height.size(f) == 0.);
        assert_eq!(rows(&l), hidden, "{name}");
        let ods = odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
        let x = Package::from_bytes(ods.clone()).unwrap().part("content.xml").unwrap();
        assert!(String::from_utf8_lossy(&x).contains(&format!("table:operator=\"{name}\"")), "{name}");
        let back = read(&odf::sheets::to_xlsx(&ods).unwrap().bytes);
        assert_eq!(rows(&back), hidden, "{name} back");
        let Some(Criterion::Conditions { list, .. }) = back.sheets[0].filter.as_ref().and_then(|g| g.criteria.get(&0)) else { panic!("{name}: no condition") };
        assert_eq!((list[0].op, list[0].value.trim()), (op, ""), "{name}");
    }
}
