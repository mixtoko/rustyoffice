use super::*;
use crate::edit::Axis2;

fn book(csv: &str) -> (Workbook, Editor) {
    let mut q = crate::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let v = csv.lines().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, v).unwrap();
    (l, e)
}
const LIST: &str = "Zona;Producto;Ventas\nNorte;Mesa;10\nSur;Mesa;200\nEste;Silla;30\nNorte;Silla;400\nSur;Cama;5\nOeste;Mesa;60";
const DATA: Range = Range { f0: 0, c0: 0, f1: 6, c1: 2 };

fn is(col: u32, op: Comparison, value: &str) -> Line {
    Line { or: false, col, what: Criterion::Conditions { y: false, list: vec![Condition { op, value: value.into() }] } }
}
fn or(x: Line) -> Line {
    Line { or: true, ..x }
}
fn shown(l: &Workbook) -> Vec<u32> {
    (2..=l.sheets[0].used.0).filter(|f| l.sheets[0].height.size(f - 1) > 0.).collect()
}
fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
}
use Comparison::*;

/// (Zone = Norte and sales > 100) or product = Cama: no column filter of Excel says it.
#[test]
fn several_columns_joined_by_or() {
    let (mut l, mut e) = book(LIST);
    let lines = [is(0, Equals, "norte"), is(2, Greater, "100"), or(is(1, Equals, "Cama"))];
    assert_eq!(e.standard_filter(&mut l, 0, Whose::New(DATA), &lines, &[], Destination::InPlace, false), Ok(2));
    assert_eq!(shown(&l), [5, 6]);
    let g = l.sheets[0].filter.clone().unwrap();
    assert!(g.criteria.is_empty() && g.any.len() == 2 && g.active() && (0..3).all(|c| g.uses(c)));
    assert_eq!(l.filter_lines(&l.sheets[0], &g), Some((lines.to_vec(), vec![])));
    // Saved, though Excel only knows which rows are seen.
    let m = reread(&mut e, &l);
    assert_eq!((m.sheets[0].filter.as_ref(), shown(&m)), (Some(&g), vec![5, 6]));
    // One step.
    e.undo(&mut l, false).unwrap();
    assert!(l.sheets[0].filter.is_none() && shown(&l).len() == 6 && e.done.len() == 1);
    e.undo(&mut l, true).unwrap();
    assert_eq!(shown(&l), [5, 6]);
    // It goes with the rows, and a column of the list adds to it.
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    let g = l.sheets[0].filter.clone().unwrap();
    assert_eq!((g.range.a1().as_str(), g.any.len()), ("A3:C9", 2));
    e.filter_column(&mut l, 0, 0, Some(vec!["Sur".into()])).unwrap();
    assert_eq!(shown(&l), [2, 3, 8]);
    assert_eq!(reread(&mut e, &l).sheets[0].filter, l.sheets[0].filter);
    // Its conditions go with their columns.
    let was = l.sheets[0].filter.clone();
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    let g = l.sheets[0].filter.clone().unwrap();
    assert!(g.any.len() == 2 && g.uses(0) && !g.uses(1) && g.uses(2) && g.uses(3) && shown(&l) == [2, 3, 8]);
    assert_eq!(reread(&mut e, &l).sheets[0].filter, l.sheets[0].filter);
    e.undo(&mut l, false).unwrap();
    assert_eq!(l.sheets[0].filter, was);
    e.show_all_rows(&mut l, 0).unwrap();
    assert!(!l.sheets[0].filter.as_ref().unwrap().active() && shown(&l).len() == 8);
    let b = e.bytes(&l).unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(!x.contains("urn:rustyoffice:filter") && !x.contains("filterMode"), "{x}");
}

/// What Excel can say is said as it does.
#[test]
fn as_filters_of_columns() {
    let (mut l, mut e) = book(LIST);
    let mut set = |lines: &[Line], whose| {
        let n = e.standard_filter(&mut l, 0, whose, lines, &[], Destination::InPlace, false).unwrap();
        let g = l.sheets[0].filter.clone().unwrap();
        assert!(g.any.is_empty(), "{g:?}");
        assert_eq!(reread(&mut e, &l).sheets[0].filter.as_ref(), Some(&g));
        (n, g.criteria, l.filter_lines(&l.sheets[0], l.sheets[0].filter.as_ref().unwrap()).unwrap().0)
    };
    let lines = vec![is(1, Equals, "Mesa"), is(2, Greater, "20"), is(2, LessThan, "100")];
    let (n, g, back) = set(&lines, Whose::New(DATA));
    assert_eq!((n, g.len(), back), (1, 2, lines));
    let lines = vec![is(2, LessThan, "10"), or(is(2, GreaterOrEqual, "200"))];
    let (n, g, back) = set(&lines, Whose::Sheet);
    assert_eq!((n, g.len(), back), (3, 1, lines));
    // Three values of a column are a list of them; and numbers, as they are seen.
    let (n, g, back) = set(&[is(0, Equals, "sur"), or(is(0, Equals, "Norte")), or(is(0, Equals, "Este"))], Whose::Sheet);
    assert_eq!((n, back.len()), (5, 3));
    assert_eq!(g[&0], Criterion::Values(["este", "norte", "sur"].map(String::from).into()));
    assert!(back.contains(&or(is(0, Equals, "Norte"))), "{back:?}");
    let (n, g, _) = set(&[is(2, Equals, "10"), or(is(2, Equals, "200")), or(is(2, Equals, "5"))], Whose::Sheet);
    assert_eq!((n, &g[&2]), (3, &Criterion::Values(["10", "200", "5"].map(String::from).into())));
}

#[test]
fn copied_to_another_place() {
    let (mut l, mut e) = book(LIST);
    let lines = [is(1, Equals, "Mesa"), is(2, Greater, "20"), or(is(0, Equals, "Norte"))];
    assert_eq!(e.standard_filter(&mut l, 0, Whose::New(DATA), &lines, &[], Destination::Copy(0, 0, 5), false), Ok(4));
    let see = |l: &Workbook, a: &str| { let r = Range::read(a).unwrap(); (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>().join(";") };
    assert_eq!(see(&l, "F1:H6"), "Zona;Producto;Ventas;Norte;Mesa;10;Sur;Mesa;200;Norte;Silla;400;Oeste;Mesa;60;;;");
    assert!(l.sheets[0].filter.is_none() && shown(&l).len() == 6);
    e.undo(&mut l, false).unwrap();
    assert_eq!(see(&l, "F1:H1"), ";;");
    // Only the columns whose titles are there; without repeated rows; and not over the data.
    let two = "A;B\n1;x\n1;x\n2;x";
    let (mut l, mut e) = book(two);
    let r = Range::read("A1:B4").unwrap();
    assert_eq!(e.standard_filter(&mut l, 0, Whose::New(r), &[is(1, Equals, "x")], &[], Destination::Copy(0, 0, 4), true), Ok(2));
    assert!(e.standard_filter(&mut l, 0, Whose::New(r), &[is(1, Equals, "x")], &[], Destination::Copy(0, 2, 1), true).is_err());
}

/// What does not fit in lines is kept or said.
#[test]
fn what_the_columns_already_ask() {
    let (mut l, mut e) = book(LIST);
    e.filter_values(&mut l, 0, Some(DATA)).unwrap();
    e.filter_by(&mut l, 0, 2, Some(Criterion::Top { top: true, percent: false, n: 4. }), None).unwrap();
    e.filter_by_color(&mut l, 0, 0, true, None).unwrap();
    let g = l.sheets[0].filter.clone().unwrap();
    let (lines, kept) = l.filter_lines(&l.sheets[0], &g).unwrap();
    assert_eq!((lines.len(), &kept[..]), (1, &[0][..]));
    // A colour stays with new conditions, joined by AND to all of them.
    let new = [lines[0].clone(), or(is(1, Equals, "Cama"))];
    assert_eq!(e.standard_filter(&mut l, 0, Whose::Sheet, &new, &kept, Destination::InPlace, false), Ok(5));
    let g = l.sheets[0].filter.clone().unwrap();
    assert!(g.criteria.contains_key(&0) && g.any.len() == 2);
    assert_eq!(reread(&mut e, &l).sheets[0].filter, Some(g));
    // No conditions: only what was kept.
    assert_eq!(e.standard_filter(&mut l, 0, Whose::Sheet, &[], &[], Destination::InPlace, false), Ok(6));
    assert!(e.standard_filter(&mut l, 0, Whose::Sheet, &[is(9, Equals, "x")], &[], Destination::InPlace, false).is_err());
}

#[test]
fn in_a_table() {
    let (mut l, mut e) = book(LIST);
    e.create_table(&mut l, 0, DATA, true, None).unwrap();
    // The sheet does not get a second filter over it.
    assert!(e.standard_filter(&mut l, 0, Whose::New(DATA), &[is(0, Equals, "Sur")], &[], Destination::InPlace, false).is_err());
    assert!(e.filter_by(&mut l, 0, 0, Some(Criterion::Values(["sur".to_string()].into())), Some(DATA)).is_err());
    let lines = [is(0, Equals, "Sur"), or(is(2, Greater, "300"))];
    assert_eq!(e.standard_filter(&mut l, 0, Whose::Table(0), &lines, &[], Destination::InPlace, false), Ok(3));
    let g = l.sheets[0].tables[0].filter.clone();
    let m = reread(&mut e, &l);
    assert_eq!((m.sheets[0].tables[0].filter.clone(), shown(&m)), (g, vec![3, 5, 6]));
    // Its conditions go with its columns.
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    let g = l.sheets[0].tables[0].filter.clone().unwrap();
    assert!(g.uses(0) && !g.uses(1) && !g.uses(2) && g.uses(3));
    assert_eq!(reread(&mut e, &l).sheets[0].tables[0].filter, Some(g));
}

/// Broken conditions of a file are left out.
#[test]
fn from_a_broken_file() {
    let (mut l, mut e) = book(LIST);
    e.standard_filter(&mut l, 0, Whose::New(DATA), &[is(0, Equals, "Sur"), or(is(2, Greater, "300"))], &[], Destination::InPlace, false).unwrap();
    let b = e.bytes(&l).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let x = String::from_utf8(ooxml::Package::from_bytes(b.clone()).unwrap().part(part).unwrap()).unwrap();
    let at = x.find("urn:rustyoffice:filter").unwrap();
    let open = |new: String| {
        let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
        q.set(part, format!("{}{new}", &x[..at]).into_bytes());
        Workbook::from_package(&mut q, &mut |_| {}).unwrap().sheets[0].filter.clone().unwrap()
    };
    assert_eq!(open(x[at..].into()).any.len(), 2);
    for (a, b) in [("ref=\"A1:C7\"", "ref=\"A1:C8\""), ("colId=\"0\"", "colId=\"9\""), ("customFilters", "dynamicFilter"), ("ro:any", "ro:other")] {
        let g = open(x[at..].replace(a, b));
        assert!(g.any.is_empty() && g.range == DATA, "{a}");
    }
    let one = &x[at..][x[at..].find("<autoFilter").unwrap()..x[at..].rfind("</autoFilter>").unwrap() + 13];
    let g = open(x[at..].replace(one, &one.repeat(500)));
    assert_eq!(g.any.len(), crate::filter::MAX_BRANCHES);
    assert_eq!(l.filter_lines(&l.sheets[0], &g), None);
}

/// Same filter and same rows seen in the program, in the saved file, and after undoing and redoing it.
fn columns(l: &mut Workbook, e: &mut Editor, at: u32, n: i64, asks: &[u32], rows: &[u32]) {
    let state = |l: &Workbook| (l.sheets[0].filter.clone(), shown(l));
    let was = state(l);
    e.insert(l, 0, Axis2::Columns, at, n).unwrap();
    let now = state(l);
    let g = now.0.as_ref();
    assert_eq!((g.map_or(vec![], |g| (g.range.c0..=g.range.c1).filter(|c| g.uses(*c)).collect::<Vec<_>>()), &now.1[..]), (asks.to_vec(), rows), "{at} {n}");
    assert_eq!(state(&reread(e, l)), now, "{at} {n}");
    e.undo(l, false).unwrap();
    assert_eq!(state(l), was, "{at} {n}");
    assert_eq!(state(&reread(e, l)), was, "{at} {n}");
    e.undo(l, true).unwrap();
    assert_eq!(state(l), now, "{at} {n}");
}
fn greater(n: &str) -> Criterion {
    Criterion::Conditions { y: false, list: vec![Condition { op: Greater, value: n.into() }] }
}

/// What is asked of a column goes with it; without it, the rows that only it hid are seen again.
#[test]
fn columns_put_and_deleted_inside_a_filtered_list() {
    let (mut l, mut e) = book(LIST);
    e.filter_column(&mut l, 0, 0, None).unwrap_err();
    e.filter_by(&mut l, 0, 0, Some(Criterion::Values(["norte".to_string()].into())), Some(DATA)).unwrap();
    e.filter_by(&mut l, 0, 2, Some(greater("30")), None).unwrap();
    assert_eq!(shown(&l), [5]);
    columns(&mut l, &mut e, 1, 2, &[0, 4], &[5]);
    columns(&mut l, &mut e, 2, -1, &[0, 3], &[5]);
    columns(&mut l, &mut e, 0, 1, &[1, 4], &[5]);
    columns(&mut l, &mut e, 4, -1, &[1], &[2, 5]);
    columns(&mut l, &mut e, 1, -1, &[], &[2, 3, 4, 5, 6, 7]);
    let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(x.contains("<autoFilter ref=") && !x.contains("filterMode"), "{x}");
}
/// The highest, a colour, the first and the last column, and the whole list.
#[test]
fn columns_of_other_filters() {
    let start = || {
        let (mut l, mut e) = book(LIST);
        e.filter_by(&mut l, 0, 2, Some(Criterion::Top { top: true, percent: false, n: 2. }), Some(DATA)).unwrap();
        assert_eq!(shown(&l), [3, 5]);
        (l, e)
    };
    let (mut l, mut e) = start();
    columns(&mut l, &mut e, 0, -1, &[1], &[3, 5]);
    columns(&mut l, &mut e, 1, -1, &[], &[2, 3, 4, 5, 6, 7]);
    let (mut l, mut e) = start();
    columns(&mut l, &mut e, 0, -3, &[], &[]);
    assert!(l.sheets[0].filter.is_none() && (0..9).all(|f| l.sheets[0].height.size(f) > 0.));
    // The colour of the cells.
    let (mut l, mut e) = book(LIST);
    e.style(&mut l, 0, Range::read("B3:B4").unwrap(), &|_, _| vec![crate::Restyle::Fill(Some(0xFFFF00))]).unwrap();
    e.filter_values(&mut l, 0, Some(DATA)).unwrap();
    e.filter_by_color(&mut l, 0, 1, true, Some(0xFFFF00)).unwrap();
    columns(&mut l, &mut e, 0, 1, &[2], &[3, 4]);
    columns(&mut l, &mut e, 2, -1, &[], &[2, 3, 4, 5, 6, 7]);
    // Conditions of several columns joined by OR.
    let (mut l, mut e) = book(LIST);
    let lines = [is(0, Equals, "norte"), is(2, Greater, "100"), or(is(1, Equals, "Cama"))];
    e.standard_filter(&mut l, 0, Whose::New(DATA), &lines, &[], Destination::InPlace, false).unwrap();
    columns(&mut l, &mut e, 1, 1, &[0, 2, 3], &[5, 6]);
    columns(&mut l, &mut e, 3, -1, &[0, 2], &[2, 5, 6]);
    // One of the two asks for nothing now: everything passes.
    columns(&mut l, &mut e, 2, -1, &[], &[2, 3, 4, 5, 6, 7]);
}
/// One that is not understood stays in its column, and how the list was sorted too.
#[test]
fn columns_of_a_filter_of_another_program() {
    let (mut l, mut e) = book(LIST);
    e.filter_by(&mut l, 0, 0, Some(Criterion::Values(["sur".to_string()].into())), Some(DATA)).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    let more = r#"<filterColumn colId="2"><iconFilter iconSet="3Arrows" iconId="0"/></filterColumn><sortState ref="A2:C7"><sortCondition ref="C2:C7"/></sortState></autoFilter>"#;
    q.set(part, x.replace("</autoFilter>", more).into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    let mut said = |l: &Workbook| {
        let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap().part(part).unwrap()).unwrap();
        x[x.find("<autoFilter").unwrap()..x.find("</autoFilter>").unwrap()].to_string()
    };
    let x = said(&l);
    assert!(x.contains(r#"<filterColumn colId="3"><iconFilter"#) && x.contains(r#"<sortState ref="A2:D7"><sortCondition ref="D2:D7"/>"#), "{x}");
    // Which rows it hides is not known here.
    assert!(e.insert(&mut l, 0, Axis2::Columns, 0, -1).is_err());
    e.insert(&mut l, 0, Axis2::Columns, 3, -1).unwrap();
    assert_eq!(shown(&l), [3, 6]);
    // Asking for something else does not forget how it was sorted.
    let (mut l, mut e) = book(LIST);
    e.filter_values(&mut l, 0, Some(DATA)).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    let sorted = r#"<sortState ref="A2:C7"><sortCondition ref="C2:C7"/></sortState>"#;
    q.set(part, x.replace(r#"<autoFilter ref="A1:C7"/>"#, &format!(r#"<autoFilter ref="A1:C7">{sorted}</autoFilter>"#)).into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.filter_column(&mut l, 0, 0, Some(vec!["Sur".into()])).unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part(part).unwrap()).unwrap();
    assert!(x.contains(&format!("</filterColumn>{sorted}</autoFilter>")), "{x}");
}
/// The filter of a table, and an advanced one.
#[test]
fn columns_of_tables_and_of_an_advanced_filter() {
    let (mut l, mut e) = book(LIST);
    e.create_table(&mut l, 0, DATA, true, None).unwrap();
    e.filter_table(&mut l, 0, 0, 0, Some(Criterion::Values(["norte".to_string()].into()))).unwrap();
    e.filter_table(&mut l, 0, 0, 2, Some(greater("30"))).unwrap();
    let state = |l: &Workbook| (l.sheets[0].tables[0].filter.clone(), shown(l));
    let was = state(&l);
    for (at, n, rows) in [(1, 1, &[5][..]), (3, -1, &[2, 5]), (0, -1, &[2, 3, 4, 5, 6, 7])] {
        e.insert(&mut l, 0, Axis2::Columns, at, n).unwrap();
        assert_eq!(shown(&l), rows);
        assert_eq!(state(&reread(&mut e, &l)), state(&l), "{at} {n}");
    }
    for _ in 0..3 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(state(&l), was);
    let (mut l, mut e) = book(LIST);
    e.write(&mut l, 0, vec![(0, 5, "Zona".into()), (1, 5, "Sur".into())]).unwrap();
    e.advanced_filter(&mut l, 0, DATA, Some((0, Range { f0: 0, c0: 5, f1: 1, c1: 5 })), Destination::InPlace, false).unwrap();
    assert_eq!(shown(&l), [3, 6]);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    assert_eq!((l.sheets[0].advanced, shown(&l)), (Some(Range { c1: 3, ..DATA }), vec![3, 6]));
    e.insert(&mut l, 0, Axis2::Columns, 0, -4).unwrap();
    assert!((0..7).all(|f| l.sheets[0].height.size(f) > 0.));
}
