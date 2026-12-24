//! What is recorded can always be read again, and what a file says has limits.
use super::tests::{all, item, open, seen_with, through_ods, with_changes, INFO};
use super::*;
use crate::edit::{Axis2, Editor};
use ooxml::Package;
use std::fmt::Write as _;

fn book() -> (Workbook, Editor) {
    let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
    e.sign_as("Eva Autora");
    e.write(&mut l, 0, (0..600).map(|f| (f, 0, format!("{f}"))).collect()).unwrap();
    (l, e)
}
/// The part that a workbook has with these changes in it.
fn read(changes: &str) -> Option<(Workbook, Editor)> {
    let (mut l, mut e) = book();
    e.record_changes(&mut l, true).unwrap();
    let b = e.bytes(&l).unwrap();
    let s = item(&b).1;
    let (a, z) = s.split_once("</track>").unwrap();
    let s = format!("{}<author>Ana</author>{changes}</track>{z}", a.replace("next=\"1\"", "next=\"900000\""));
    let (mut l, e) = open(&b);
    let t = Track::read(s.as_bytes(), &mut l)?;
    l.changes = Some(Arc::new(t));
    Some((l, e))
}
/// Deletions one inside another, as many as there are: from two rows, one up and two more.
#[test]
fn deletions_inside_deletions() {
    let (mut l, mut e) = book();
    let first = seen_with(&l, false);
    e.record_changes(&mut l, true).unwrap();
    for k in 0..250 {
        e.insert(&mut l, 0, Axis2::Rows, 300 - k, -2).unwrap();
    }
    let last = seen_with(&l, false);
    let b = e.bytes(&l).unwrap();
    for b in [b.clone(), through_ods(&b, true), through_ods(&b, false)] {
        let (mut l, mut e) = open(&b);
        assert_eq!(all(&l).len(), 250, "{:?}", l.warnings);
        assert_eq!(seen_with(&l, false), last);
        assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0);
        assert_eq!(seen_with(&l, false), first);
    }
}
/// A text with letters of several formats has them when it is back, also from the file.
#[test]
fn letters_of_several_formats() {
    let (mut l, mut e) = book();
    let mut text = crate::rich::Rich::new("negrita", e.cell_letters(&l, 0, 0, 0).unwrap());
    text.format(2, 5, &[crate::stylize::Restyle::Bold(true)]);
    text.format(3, 6, &[crate::stylize::Restyle::Color(Some(0xAA3311))]);
    e.write_rich(&mut l, 0, vec![(0, 0, crate::rich::Typed::Rich(text.clone())), (8, 3, crate::rich::Typed::Rich(text))]).unwrap();
    let b = e.bytes(&l).unwrap();
    let letters = |l: &Workbook, f: u32, c: u32| l.rich_runs(l.sheets[0].cell(f, c).unwrap()).map(|v| v.iter().map(|r| (r.begin, r.font.bold, r.font.color)).collect::<Vec<_>>());
    let (mut l, mut e) = open(&through_ods(&b, true));
    e.sign_as("Eva");
    let first = letters(&l, 0, 0);
    assert!(first.as_ref().is_some_and(|v| v.len() > 2));
    e.record_changes(&mut l, true).unwrap();
    // One is changed, and the other one deleted.
    e.write(&mut l, 0, vec![(0, 0, "otro".into())]).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 8, -1).unwrap();
    let mut b = e.bytes(&l).unwrap();
    // Read again without what was read before, the texts of the workbook have other numbers.
    let (mut l, mut e) = open(&b);
    let texts = l.texts.clone();
    l.texts = Default::default();
    let mut other = crate::rich::Rich::new("cursiva", e.cell_letters(&l, 0, 0, 0).unwrap());
    other.format(1, 3, &[crate::stylize::Restyle::Italic(true)]);
    e.untracked(|e| e.write_rich(&mut l, 0, vec![(1, 5, crate::rich::Typed::Rich(other))])).unwrap();
    super::rebind(&mut l, &texts);
    assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0);
    assert_eq!((letters(&l, 0, 0), letters(&l, 8, 3)), (first.clone(), first.clone()));
    for ods in [false, true, true, false] {
        if ods {
            b = through_ods(&b, true);
        }
        let (mut l, mut e) = open(&b);
        b = e.bytes(&l).unwrap();
        assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0);
        assert_eq!((letters(&l, 0, 0), letters(&l, 8, 3)), (first.clone(), first.clone()), "{ods}");
        assert_eq!(letters(&open(&e.bytes(&l).unwrap()).0, 0, 0), first);
    }
}
/// Rejecting an insertion of several sheets takes all of them away, and the rest stay where they are.
#[test]
fn several_sheets_inserted() {
    let changes = format!("><table:insertion table:id=\"ct1\" table:type=\"table\" table:position=\"0\" table:count=\"2\">{INFO}</table:insertion><table:cell-content-change table:id=\"ct2\"><table:cell-address table:column=\"0\" table:row=\"1\" table:table=\"2\"/>{INFO}<table:previous><table:change-track-table-cell office:value-type=\"float\" office:value=\"77\"/></table:previous></table:cell-content-change>");
    let sheets = |e: &mut Editor, l: &mut Workbook| {
        for k in 0..3 {
            e.add_sheet(l, k).unwrap();
        }
        // The one that was there is the third one.
        e.move_sheet(l, 0, 2).unwrap();
    };
    let (mut l, mut e) = super::tests::with_changes_after(&changes, sheets).unwrap();
    let names: Vec<String> = l.sheets.iter().map(|h| h.name.clone()).collect();
    assert_eq!(names[2], "Uno");
    let mut again = (l.clone(), Editor::new(e.bytes(&l).unwrap(), false).unwrap());
    // Only the insertion.
    assert_eq!(again.1.decide(&mut again.0, &[1], false).unwrap().done, 1);
    assert_eq!(again.0.sheets.iter().map(|h| h.name.clone()).collect::<Vec<_>>(), names[2..]);
    assert!(matches!(&again.0.changes.as_ref().unwrap().list[0].what, What::Cell { at, .. } if at.now() == Some((0, 1, 0))), "{:?}", again.0.changes);
    assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0);
    assert_eq!(l.sheets.iter().map(|h| h.name.clone()).collect::<Vec<_>>(), names[2..]);
    assert_eq!(l.visible(&l.sheets[0], 1, 0), "77");
}
/// Accepting or rejecting all leaves nothing of who changed what, also of what was already decided.
#[test]
fn nothing_of_the_decided_is_left() {
    let cell = |id: usize, state: &str, v: &str| format!("<table:cell-content-change table:id=\"ct{id}\"{state}><table:cell-address table:column=\"0\" table:row=\"{id}\" table:table=\"0\"/>{INFO}<table:previous><table:change-track-table-cell office:value-type=\"string\"><text:p>{v}</text:p></table:change-track-table-cell></table:previous></table:cell-content-change>");
    let old = " table:acceptance-state=\"accepted\"";
    let some = [
        format!(">{}{}", cell(1, old, "secreto"), cell(2, " table:acceptance-state=\"rejected\"", "secreto")),
        format!(">{}{}<table:rejection table:id=\"ct3\">{INFO}</table:rejection>", cell(1, old, "secreto"), cell(2, "", "secreto")),
        format!("><table:rejection table:id=\"ct3\">{INFO}</table:rejection>"),
    ];
    for x in some.iter().flat_map(|x| [x.clone(), format!(" table:track-changes=\"false\"{x}")]) {
        for accept in [true, false] {
            let (mut l, mut e) = with_changes(&x).unwrap();
            assert!(!all(&l).is_empty());
            e.decide_all(&mut l, accept).unwrap();
            assert!(all(&l).is_empty());
            let b = e.bytes(&l).unwrap();
            let ods = crate::for_ods(&b).unwrap().unwrap_or(b.clone());
            for b in [b, odf::sheets::from_xlsx(&ods).unwrap().bytes] {
                let mut q = Package::from_bytes(b).unwrap();
                for n in q.names().map(String::from).collect::<Vec<_>>() {
                    let s = String::from_utf8_lossy(&q.part(&n).unwrap()).into_owned();
                    // What was rejected now is in its cell again.
                    assert!(!s.contains("Eva") && (!accept && x.contains("<table:rejection") || !s.contains("secreto")), "{n} {accept} {x}");
                }
            }
        }
    }
}
/// A file cannot ask for more than there is: arrays, lines said more than once and deletions that
/// would not fit.
#[test]
fn what_a_file_may_ask_for() {
    let cell = |k: u32, fill: &str| format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"cell\" at=\"0.{k}.0\" fill=\"{fill}\"><f>A1</f></c>");
    assert!(read(&(1..4).map(|k| cell(k, "1000 1000")).collect::<String>()).is_some());
    assert!(read(&(1..2000).map(|k| cell(k, "1000 1000")).collect::<String>()).is_none());
    assert!(read(&cell(1, "4000 1000")).is_none());
    let insertion = |v: &str| format!("<c i=\"1\" a=\"0\" t=\"\" k=\"in\" x=\"r\" h=\"0\" v=\"{v}\"/><c i=\"2\" a=\"0\" t=\"\" k=\"out\" x=\"r\" h=\"0\" at=\"3\" tie=\"0\" n=\"200000\"/>");
    assert!(read(&insertion("0@2+10 20@2+30 5+1")).is_some());
    for v in ["0@2+200000 0@2+200000", "0@2+20 19@2+5", "5+3 7+2"] {
        assert!(read(&insertion(v)).is_none(), "{v}");
    }
    let end = "0;0+5;0+2;";
    assert!(read(&format!("<c i=\"1\" a=\"0\" t=\"\" k=\"move\" from=\"{end}\" to=\"0;9+5 9+5;0+2;\"/>")).is_none());
}
/// Lines that would be more than a sheet has are not put back, and nothing goes round.
#[test]
fn more_lines_than_a_sheet_has() {
    let n = 5000;
    let out = |k: u32, at: &str| format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"out\" x=\"r\" h=\"0\" at=\"{at}\" tie=\"0\" n=\"1000000\"/>");
    let inside: String = (1..=n).map(|k| out(k, &if k == n { "700".into() } else { format!("5@{}", k + 1) })).collect();
    let beside: String = (1..=n).map(|k| format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"out\" x=\"r\" h=\"0\" at=\"700\" tie=\"{k}\" n=\"1000000\"/>")).collect();
    let time = testdir::CpuTimer::start();
    for x in [inside, beside] {
        let (mut l, mut e) = read(&x).unwrap();
        // From the first one, so that each one is still inside the next.
        for id in 1..20 {
            let _ = e.decide(&mut l, &[id], false);
            assert!(l.changes.as_ref().unwrap().is_sound(&l));
        }
        println!("one by one: {:?}", time.elapsed());
        let r = e.decide_all(&mut l, false);
        println!("all: {:?} {r:?}", time.elapsed());
        assert!(r.as_ref().is_ok_and(|r| r.left > 0) || r.is_err(), "{r:?}");
        assert!(l.changes.as_ref().unwrap().is_sound(&l));
        e.bytes(&l).unwrap();
    }
    // Without the cap on the work it takes minutes; with it, some 5 to 25 seconds without optimizing.
    assert!(time.elapsed().as_secs() < 60, "{:?}", time.elapsed());
}
/// What was noted of the last rows falls off the sheet when others are put before them.
#[test]
fn at_the_end_of_the_sheet() {
    let (mut l, mut e) = book();
    e.record_changes(&mut l, true).unwrap();
    let last = crate::MAX_ROWS - 1;
    e.write(&mut l, 0, vec![(last, 2, "5".into()), (3, 3, "=SUM(C1048570:C1048576)".into())]).unwrap();
    e.delete(&mut l, 0, Range::single(last, 2)).unwrap();
    let clip = Editor::copy(&l, 0, Range { f0: 1, c0: 0, f1: 3, c1: 0 }, String::new(), true);
    e.paste(&mut l, 0, Range::single(last - 2, 5), &clip, false).unwrap();
    e.delete(&mut l, 0, Range { f0: last - 2, f1: last, c0: 5, c1: 5 }).unwrap();
    // What is empty no longer takes the last rows.
    (l, e) = open(&e.bytes(&l).unwrap());
    for _ in 0..3 {
        e.insert(&mut l, 0, Axis2::Rows, 2, 1).unwrap();
        assert!(l.changes.as_ref().unwrap().is_sound(&l), "{:?}", l.changes);
        e.insert(&mut l, 0, Axis2::Rows, 100, -2).unwrap();
        assert!(l.changes.as_ref().unwrap().is_sound(&l));
    }
    let b = e.bytes(&l).unwrap();
    assert_eq!(all(&open(&b).0), all(&l));
    e.decide_all(&mut l, false).unwrap();
    e.bytes(&l).unwrap();
}
/// A whole column pasted some rows below, or a row some columns further, goes out of the sheet by its
/// empty end. That end was recorded, and the workbook could not be saved.
#[test]
fn whole_lines_put_further_on() {
    let all = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };
    for (de, to) in [(Range { c1: 0, ..all }, (1, 2)), (Range { f1: 0, ..all }, (2, 1))] {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(0, 0, "1".into()), (4, 5, "=SUM(A1:A9)+A1".into())]).unwrap();
        let before = seen_with(&l, true);
        e.record_changes(&mut l, true).unwrap();
        let clip = Editor::copy(&l, 0, de, String::new(), true);
        e.paste(&mut l, 0, Range::single(to.0, to.1), &clip, false).unwrap();
        let t = l.changes.clone().unwrap();
        assert_eq!(t.flaw(&l), None);
        let b = e.bytes(&l).unwrap();
        let (mut l, mut e) = open(&b);
        assert_eq!(l.changes.as_ref().map(|t| t.list.len()), Some(t.list.len()));
        e.decide_all(&mut l, false).unwrap();
        assert_eq!(seen_with(&l, true), before);
        // With a formula that reads them whole it would not be the same again: nothing is done.
        e.write(&mut l, 0, vec![(4, 6, "=SUM(A:A)+SUM(1:1)".into())]).unwrap();
        let before = seen_with(&l, true);
        let clip = Editor::copy(&l, 0, de, String::new(), true);
        assert_eq!(e.paste(&mut l, 0, Range::single(to.0, to.1), &clip, false).unwrap_err(), NOT_NOW);
        assert_eq!(seen_with(&l, true), before);
    }
}
/// The titles of a table are the names of its columns: they come back with what else there was.
#[test]
fn titles_of_tables_come_back() {
    type Do = fn(&mut Editor, &mut Workbook);
    let some: [(&str, Do); 5] = [
        ("title", |e, l| e.write(l, 0, vec![(2, 4, "=SUM(1,2)".into())]).and_then(|_| e.write(l, 0, vec![(0, 1, "Cost".into())])).unwrap()),
        ("titles that change places", |e, l| e.write(l, 0, vec![(0, 0, "Qty".into()), (0, 1, "Name".into()), (3, 1, "9".into())]).unwrap()),
        ("twice", |e, l| {
            e.write(l, 0, vec![(0, 1, "Cost".into())]).unwrap();
            e.write(l, 0, vec![(0, 1, "Price".into()), (1, 0, "z".into())]).unwrap();
        }),
        ("deleted column", |e, l| e.insert(l, 0, Axis2::Columns, 1, -1).unwrap()),
        ("deleted column with another title", |e, l| {
            e.write(l, 0, vec![(0, 1, "Cost".into())]).unwrap();
            e.insert(l, 0, Axis2::Columns, 1, -1).unwrap();
        }),
    ];
    for (what, f) in some {
        let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
        let v = [["Name", "Qty", "Day"], ["a", "1", "4"], ["b", "2", "5"], ["c", "3", "6"]];
        e.write(&mut l, 0, v.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let t = e.create_table(&mut l, 0, Range { f0: 0, f1: 3, c0: 0, c1: 2 }, true, None).unwrap();
        e.write(&mut l, 0, vec![(0, 5, format!("=SUM({t}[Day])"))]).unwrap();
        if !what.starts_with("deleted") {
            e.write(&mut l, 0, vec![(1, 5, format!("=SUM({t}[Qty])"))]).unwrap();
        }
        let columns = |l: &Workbook| l.sheets[0].tables[0].columns.clone();
        let (before, titles) = (seen_with(&l, true), columns(&l));
        e.record_changes(&mut l, true).unwrap();
        f(&mut e, &mut l);
        let after = seen_with(&l, true);
        let b = e.bytes(&l).unwrap();
        let (mut m, mut d) = open(&b);
        for (l, e) in [(&mut l, &mut e), (&mut m, &mut d)] {
            let done = e.decide_all(l, false).unwrap();
            assert_eq!((done.left, done.why), (0, None), "{what}");
            assert_eq!(columns(l), titles, "{what}");
            assert_eq!(seen_with(l, true), before, "{what}");
        }
        e.undo(&mut l, false).unwrap();
        assert_eq!(seen_with(&l, true), after, "{what}");
    }
}
/// With something at the very end they do not fit: nothing is done, and the workbook can be saved.
#[test]
fn whole_lines_that_do_not_fit_further_on() {
    let (rows, cols) = (crate::MAX_ROWS - 1, crate::MAX_COLS - 1);
    for (de, to, end) in [
        (Range { f0: 0, f1: rows, c0: 0, c1: 0 }, (1, 2), (rows, 0)),
        (Range { f0: 0, f1: rows, c0: 0, c1: 0 }, (1, 2), (rows, 7)),
        (Range { f0: 0, f1: 0, c0: 0, c1: cols }, (2, 1), (0, cols)),
        (Range { f0: 0, f1: 0, c0: 0, c1: cols }, (2, 1), (9, cols)),
    ] {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(end.0, end.1, "end".into())]).unwrap();
        let before = seen_with(&l, true);
        e.record_changes(&mut l, true).unwrap();
        let clip = Editor::copy(&l, 0, de, String::new(), true);
        let r = e.paste(&mut l, 0, Range::single(to.0, to.1), &clip, false);
        assert_eq!(l.changes.as_ref().and_then(|t| t.flaw(&l)), None);
        assert!(r.is_err());
        assert_eq!(seen_with(&l, true), before);
        e.bytes(&l).unwrap();
    }
}
/// The part is found however many others there are, and taken away.
#[test]
fn among_many_parts_of_others() {
    let mut q = crate::blank::template("Uno");
    for k in 0..250 {
        ooxml::parts::add_part(&mut q, "xl/workbook.xml", &format!("customXml/before{k}.xml"), b"<a/>".to_vec(), "customXml", "application/xml").unwrap();
    }
    let (mut l, mut e) = open(&q.write().unwrap());
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    let (mut l, mut e) = open(&e.bytes(&l).unwrap());
    assert_eq!(all(&l).len(), 1);
    e.record_changes(&mut l, false).unwrap();
    e.decide_all(&mut l, true).unwrap();
    let b = e.bytes(&l).unwrap();
    assert!(!in_file(&b));
    let left = Package::from_bytes(b).unwrap().names().filter(|n| n.to_ascii_lowercase().starts_with("customxml/before")).count();
    assert_eq!(left, 250);
}
/// The dates of a workbook that now counts them from another day are not the ones that were noted.
#[test]
fn another_first_date() {
    let (mut l, mut e) = book();
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    assert!(in_file(&b));
    let mut q = Package::from_bytes(b).unwrap();
    let s = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
    q.set("xl/workbook.xml", s.replacen("<bookViews", "<workbookPr date1904=\"1\"/><bookViews", 1).into_bytes());
    let (l, _) = open(&q.write().unwrap());
    assert!(l.f1904 && l.changes.is_none() && l.warnings.iter().any(|w| w == part::FOREIGN));
}
/// All the heights of a deleted sheet are kept.
#[test]
fn many_heights() {
    let (mut l, mut e) = book();
    e.add_sheet(&mut l, 0).unwrap();
    let h = Arc::make_mut(&mut l.sheets[0]);
    h.height.set(0, 299_999, 31.);
    e.record_changes(&mut l, true).unwrap();
    e.remove_sheet(&mut l, 0).unwrap();
    assert_eq!(l.changes.as_ref().unwrap().looks.iter().filter(|x| x.axis == Axis::Rows).count(), 300_000);
    e.decide_all(&mut l, false).unwrap();
    assert_eq!(l.sheets[0].height.size(299_999), 31.);
}
/// What each change needs of the others is not said when it is too much for others.
#[test]
fn too_much_for_others() {
    let mut x = String::new();
    for k in 1..=1000 {
        let _ = write!(x, "<c i=\"{k}\" a=\"0\" t=\"\" k=\"move\" from=\"0;0+500;0+9;\" to=\"0;0+500;10+9;\"/>");
    }
    for k in 1001..=6000 {
        let _ = write!(x, "<c i=\"{k}\" a=\"0\" t=\"\" k=\"cell\" at=\"0.{}.1\"/>", k % 500);
    }
    let (l, _) = read(&x).unwrap();
    assert!(standard::write(l.changes.as_ref().unwrap(), &l).is_none());
}
/// Thousands of rows that are not together go and come back at once; and what would take too long is
/// left for later, saying so.
#[test]
fn thousands_of_rows() {
    let (mut l, mut e) = book();
    let n = 4000;
    e.write(&mut l, 0, (0..2 * n).map(|f| (f, 0, format!("{f}"))).collect()).unwrap();
    let first = seen_with(&l, false);
    e.record_changes(&mut l, true).unwrap();
    let time = testdir::CpuTimer::start();
    e.remove_rows_at(&mut l, 0, (0..n).map(|f| 2 * f).collect()).unwrap();
    e.insert_rows_at(&mut l, 0, (0..n).collect()).unwrap();
    assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0);
    assert_eq!(seen_with(&l, false), first);
    assert!((0..2 * n).all(|f| l.visible(&l.sheets[0], f, 0) == f.to_string()));
    assert!(time.elapsed().as_secs() < 10, "{:?}", time.elapsed());
}
/// A log that could not be read again is not saved as if nothing had happened.
#[test]
fn never_saved_if_it_cannot_be_read() {
    let (mut l, mut e) = book();
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    let good = l.changes.clone();
    let t = Arc::make_mut(l.changes.as_mut().unwrap());
    let What::Cell { at, .. } = &mut Arc::make_mut(&mut t.list[0]).what else { panic!() };
    at.sheet = Line::at(9);
    // Not even with a password, that does not let anybody accept them.
    for key in [None, Some("a key".into())] {
        Arc::make_mut(l.changes.as_mut().unwrap()).key = key;
        assert_eq!(e.bytes(&l).unwrap_err(), part::UNREADABLE);
        assert_eq!(e.fork().unwrap().bytes(&l).unwrap_err(), part::UNREADABLE);
        // But there is always a way.
        let (b, (), without) = e.bytes_or_without(&l, |_| ()).unwrap();
        let read = open(&b).0;
        assert!(without && l.changes.is_some() && read.changes.is_none() && read.warnings.is_empty(), "{:?}", read.warnings);
        assert_eq!(seen_with(&read, true), seen_with(&l, true));
        // The same from an editor that is not needed after.
        assert_eq!(e.fork().unwrap().into_bytes(&l).unwrap_err(), part::UNREADABLE);
        let mut l3 = l.clone();
        assert!(e.fork().unwrap().into_bytes_or_without(&mut l3).unwrap() == (b, true) && l3.changes.is_none());
        let was = l.changes.clone();
        e.drop_changes(&mut l).unwrap();
        assert!(l.changes.is_none());
        e.bytes(&l).unwrap();
        e.undo(&mut l, false);
        // Whether they are recorded is not one of the things that are undone.
        assert_eq!(format!("{:?}", l.changes.as_ref().unwrap().list), format!("{:?}", was.unwrap().list));
    }
    l.changes = good;
    let (b, (), without) = e.bytes_or_without(&l, |_| ()).unwrap();
    assert!(!without && e.fork().unwrap().into_bytes_or_without(&mut l.clone()).unwrap() == (b.clone(), false));
    // What was written with them, without them.
    let b = Editor::without_log(Arc::new(b)).unwrap();
    let read = open(&b).0;
    assert!(read.changes.is_none() && read.warnings.is_empty() && !crate::changes::any(&mut Package::from_bytes(b.to_vec()).unwrap()));
    assert_eq!(seen_with(&read, true), seen_with(&l, true));
}
/// Each kind of cell there may be in a file is deleted, written over, moved and taken with its row; it can
/// always be saved, in the two formats, and it comes back as it was.
#[test]
fn odd_cells_are_recorded_and_saved() {
    use super::tests::{ODD_ERRORS, ODD_TEXTS};
    let mut cells: Vec<String> = ODD_ERRORS.map(|x| format!("t=\"e\"><v>{x}</v>")).into();
    cells.extend((0..ODD_TEXTS.len()).map(|k| format!("t=\"s\"><v>{k}</v>")));
    cells.extend(ODD_TEXTS.map(|t| format!("t=\"inlineStr\"><is>{t}</is>")));
    cells.extend(["t=\"b\"><v>0</v>", "t=\"e\"><v></v>", "t=\"n\"><v>1e300</v>", "t=\"d\"><v>2026-05-04</v>", "t=\"str\"><v></v>", "t=\"e\"><f>1+1</f><v>#BUSY!</v>", "><f t=\"array\" ref=\"A{r}:B{r}\">C1:D1</f><v>0</v>"].map(String::from));
    for name in ["Uno", "a&#13;b", "a&#10;b&#9;c", "a&#13;&#10;b", " x ", "_x000D_", "'", "&#xFFFD;"] {
        let mut q = Package::from_bytes(crate::blank::template("Uno").write().unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
        q.set("xl/workbook.xml", s.replace("name=\"Uno\"", &format!("name=\"{name}\"")).into_bytes());
        let part = crate::reader::parts(&mut q, "xl/workbook.xml").unwrap()[0].clone();
        let rows: String = cells.iter().enumerate().map(|(k, x)| format!("<row r=\"{0}\"><c r=\"A{0}\" {1}</c></row>", 3 * k + 1, x.replace("{r}", &(3 * k + 1).to_string()))).collect();
        q.set(&part, format!("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows}</sheetData></worksheet>").into_bytes());
        q.set("xl/sharedStrings.xml", format!("<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">{}</sst>", ODD_TEXTS.map(|t| format!("<si>{t}</si>")).concat()).into_bytes());
        ooxml::parts::add_relationship(&mut q, "xl/workbook.xml", "xl/sharedStrings.xml", "sharedStrings").unwrap();
        let b = q.write().unwrap();
        for way in 0..4 {
            let (mut l, mut e) = open(&b);
            if way == 0 {
                assert_eq!(l.visible(&l.sheets[0], 3 * 16, 0), "#PYTHON!");
            }
            let first = seen_with(&l, false);
            e.record_changes(&mut l, true).unwrap();
            for k in (0..cells.len() as u32).rev() {
                let r = Range { f0: 3 * k, c0: 0, f1: 3 * k, c1: 1 };
                match way {
                    0 => e.delete(&mut l, 0, r).unwrap(),
                    // An array is not written over by parts, nor goes with a row.
                    1 | 2 if k as usize == cells.len() - 1 => {}
                    1 => e.write(&mut l, 0, vec![(3 * k, 0, "otra cosa".into())]).unwrap(),
                    2 => e.insert(&mut l, 0, Axis2::Rows, 3 * k, -1).unwrap(),
                    _ => {
                        // Over what there is, and what comes is odd as well.
                        let clip = Editor::copy(&l, 0, r, String::new(), true);
                        e.paste(&mut l, 0, Range::single(3 * k + 1, 0), &clip, false).unwrap();
                    }
                }
            }
            let n = all(&l).len();
            assert!(n >= cells.len() - 4, "{name} {way}: {n}");
            let x = e.bytes(&l).unwrap_or_else(|x| panic!("{name} {way}: {x}"));
            for (ods, b) in [(false, x.clone()), (true, through_ods(&x, true)), (true, through_ods(&x, false))] {
                let (mut l, mut e) = open(&b);
                assert_eq!(all(&l).len(), n, "{name} {way} {ods}: {:?}", l.warnings);
                assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0);
                // Going through the other format changes some of them, whatever is recorded.
                if !ods {
                    super::tests::same(&first.replace("Error(7)", "Error(2)"), &seen_with(&l, false), &format!("{name} {way}"));
                }
                e.bytes(&l).unwrap();
            }
        }
    }
}
/// Those that cannot be read, or that go no further, are always told.
#[test]
fn what_is_left_is_told() {
    let (mut l, mut e) = book();
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    assert_eq!(crate::for_ods_and(&b).unwrap().1, Vec::<String>::new());
    let (mut q, s) = item(&b);
    q.set("customXml/item1.xml", s.replace("k=\"cell\"", "k=\"other\"").into_bytes());
    let broken = q.write().unwrap();
    assert_eq!(open(&broken).0.warnings, [part::BROKEN]);
    // On its way to OpenDocument it is not in the file any more.
    assert_eq!(crate::for_ods_and(&broken).unwrap().1, [part::BROKEN]);
    // The part of an OpenDocument file, with nothing of the standard next to it.
    let (mut l, mut e) = book();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    q.set(part::FROM_ODS, b"<track/>".to_vec());
    l = open(&q.write().unwrap()).0;
    assert!(l.changes.is_none());
    assert_eq!(l.warnings, [part::BROKEN]);
}
/// A formula in a cell that an array fills is not read, and it is told.
#[test]
fn formulas_over_an_array() {
    let sheet = |b1: &str| {
        let mut q = Package::from_bytes(crate::blank::template("Uno").write().unwrap()).unwrap();
        let part = crate::reader::parts(&mut q, "xl/workbook.xml").unwrap()[0].clone();
        q.set(&part, format!("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\"><c r=\"A1\"><f t=\"array\" ref=\"A1:B1\">C1:D1</f><v>0</v></c><c r=\"B1\">{b1}<v>0</v></c></row></sheetData></worksheet>").into_bytes());
        open(&q.write().unwrap()).0.sheets[0].warnings.clone()
    };
    assert_eq!(sheet(""), Vec::<String>::new());
    let told = sheet("<f>1+1</f>");
    assert!(told.len() == 1 && told[0].contains("matricial"), "{told:?}");
}
/// Cells and moves in turns: each group of cells goes over all the others.
#[test]
fn cells_and_moves_in_turns() {
    let n = 20_000;
    let one = |k: usize| if k % 2 == 1 { format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"cell\" at=\"0.{k}.9\" y=\"n\"><v>1</v></c>") } else { format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"move\" from=\"0;{k}+1;20+1;\" to=\"0;{k}+1;22+1;\"/>") };
    let (mut l, mut e) = read(&(1..=n).map(one).collect::<String>()).unwrap();
    crate::in_place::UNCHECKED.set(true);
    let time = testdir::CpuTimer::start();
    let r = e.decide_all(&mut l, false).unwrap();
    println!("{:?} {r:?}", time.elapsed());
    assert!(r.done > 100 && r.done + r.left == n && r.why.as_ref().is_some_and(|w| w.contains("demasiados")), "{r:?}");
    assert!(time.elapsed().as_secs() < 15, "{:?}", time.elapsed());
    crate::in_place::UNCHECKED.set(false);
}
/// What is typed again after undoing it, once nothing is recorded any more, still says who did it.
#[test]
fn redone_without_recording() {
    let (mut l, mut e) = book();
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    e.record_changes(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert!(l.changes.is_none());
    e.undo(&mut l, true).unwrap();
    let (l, _) = open(&e.bytes(&l).unwrap());
    let t = l.changes.as_ref().unwrap();
    assert_eq!((t.list.len(), t.author(&t.list[0])), (1, "Eva Autora"));
}

/// What would not be as it was after rejecting it is not deleted while changes are recorded, and
/// what is deleted comes back whole.
#[test]
fn deletions_that_could_not_come_back() {
    // Cells to write before, on sheet and cell; what is deleted, and whether it can be.
    type Cells = &'static [(usize, u32, u32, &'static str)];
    enum Gone {
        Cols(u32, i64),
        Rows(u32, i64),
        Some(&'static [u32]),
        Sheet,
    }
    use Gone::*;
    let some: [(&str, Cells, Gone, bool); 26] = [
        ("nobody names it", &[(0, 0, 6, "=SUM(T[Day])"), (0, 1, 6, "=SUM(B2:B5)+SUM(A:A)")], Cols(1, 1), true),
        ("a column", &[(0, 0, 6, "=SUM(T[Qty])")], Cols(1, 1), false),
        ("from another sheet", &[(1, 0, 0, "=SUM(T[Qty])")], Cols(1, 1), false),
        ("the first of several", &[(1, 0, 0, "=SUM(T[[Qty]:[Day]])")], Cols(1, 1), false),
        ("one between others", &[(1, 0, 0, "=COUNTA(T[[Name]:[Day]])")], Cols(1, 1), true),
        ("this row", &[(0, 2, 6, "=T[@Qty]*2")], Cols(1, 1), false),
        ("its title", &[(0, 0, 6, "=T[[#Headers],[Qty]]")], Cols(1, 1), false),
        ("another column", &[(0, 0, 6, "=SUM(T[Qty])")], Cols(2, 1), true),
        ("the last column", &[], Cols(3, 1), true),
        ("the first column", &[], Cols(0, 1), true),
        ("the whole table", &[(1, 0, 0, "=ROWS(T)")], Cols(0, 4), false),
        ("columns out of it", &[(1, 0, 0, "=SUM(T[Qty])")], Cols(5, 1), true),
        ("rows in the middle", &[(1, 0, 0, "=SUM(T[Qty])")], Rows(2, 2), true),
        ("the first row of data", &[(1, 0, 0, "=SUM(T[Qty])")], Rows(1, 1), true),
        ("the last row", &[], Rows(4, 1), true),
        ("the last row, that somebody reads", &[(1, 0, 0, "=SUM(T[Qty])"), (1, 1, 0, "=ROWS(T)")], Rows(4, 1), true),
        ("the last column, of a table named as a whole", &[(1, 0, 0, "=COLUMNS(T)")], Cols(3, 1), true),
        ("the first columns", &[(1, 0, 0, "=SUM(T[Day])")], Cols(0, 2), true),
        ("rows up to the last one", &[], Rows(3, 2), true),
        ("rows apart", &[(1, 0, 0, "=SUM(T[Qty])")], Some(&[1, 3]), true),
        ("rows apart with the last one", &[], Some(&[1, 4]), true),
        ("rows below", &[(1, 0, 0, "=SUM(T[Qty])")], Rows(7, 3), true),
        ("the sheet, named from another", &[(1, 0, 0, "=SUM(T[Qty])")], Sheet, false),
        ("the sheet, named as a whole", &[(1, 0, 0, "=ROWS(T)")], Sheet, false),
        ("the sheet, named from itself", &[(0, 0, 6, "=SUM(T[Qty])")], Sheet, false),
        ("the sheet, that nobody names", &[(1, 0, 0, "=SUM(Uno!B2:B5)")], Sheet, true),
    ];
    for (what, cells, gone, can) in some {
        let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
        e.add_sheet(&mut l, 0).unwrap();
        let v = [["Name", "Qty", "Day", "Of"], ["a", "1", "4", "x"], ["b", "2", "5", "y"], ["c", "3", "6", "z"], ["d", "4", "7", "w"]];
        e.write(&mut l, 0, v.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let t = e.create_table(&mut l, 0, Range { f0: 0, f1: 4, c0: 0, c1: 3 }, true, None).unwrap();
        let x = crate::tables_edit::Settings { name: "T".into(), ..crate::tables_edit::Settings::of(l.table_named(&t).map(|(i, k)| &l.sheets[i].tables[k]).unwrap()) };
        e.set_table(&mut l, 0, 0, &x).unwrap();
        for (i, f, c, x) in cells {
            e.write(&mut l, *i, vec![(*f, *c, x.to_string())]).unwrap();
        }
        let table = |l: &Workbook| l.sheets[0].tables.first().map(|t| (t.range, t.columns.clone()));
        let (before, was) = (seen_with(&l, true), table(&l));
        e.record_changes(&mut l, true).unwrap();
        let r = match gone {
            Cols(c, n) => e.insert(&mut l, 0, Axis2::Columns, c, -n),
            Rows(f, n) => e.insert(&mut l, 0, Axis2::Rows, f, -n),
            Some(v) => e.remove_rows_at(&mut l, 0, v.to_vec()),
            Sheet => e.remove_sheet(&mut l, 0),
        };
        if !can {
            assert_eq!(r.unwrap_err(), NOT_NOW, "{what}");
            assert_eq!((seen_with(&l, true), table(&l)), (before, was), "{what}");
            continue;
        }
        r.expect(what);
        let done = e.decide_all(&mut l, false).unwrap();
        assert_eq!((done.left, done.why), (0, None), "{what}");
        assert_eq!(seen_with(&l, true), before, "{what}");
        if !matches!(gone, Sheet) {
            assert_eq!(table(&l), was, "{what}");
        }
    }
}
/// The same with names, lists of validations and conditional formats that look at what is deleted.
#[test]
fn deletions_of_what_names_and_rules_look_at() {
    use crate::rules::{Definition, NewRule};
    let list = |f: &str, r: Range| crate::validation::Validation { ranges: vec![r], class: crate::validation::Class::List, f1: f.into(), dropdown: true, blank: true, ..Default::default() };
    let rule = |f: &str, r: Range| NewRule { ranges: vec![r], source: crate::rules::RuleSource::New(Definition { kind: "expression".into(), formulas: vec![f.into()], ..Default::default() }, None) };
    let on = |s: &str| Range::read(s).unwrap();
    // What there is on sheet 1 of the two there are, what is deleted from the first one, and whether it can be.
    type Do<'a> = Box<dyn Fn(&mut Editor, &mut Workbook) + 'a>;
    let some: Vec<(&str, Do, (Axis2, u32, i64), bool)> = vec![
        ("list", Box::new(|e, l| e.validate(l, 1, on("A1:A9"), Some(list("Hoja1!$C$2:$C$5", on("A1:A9")))).unwrap()), (Axis2::Columns, 2, 1), false),
        ("end of a list", Box::new(|e, l| e.validate(l, 1, on("A1:A9"), Some(list("Hoja1!$C$2:$C$5", on("A1:A9")))).unwrap()), (Axis2::Rows, 4, 1), false),
        ("middle of a list", Box::new(|e, l| e.validate(l, 1, on("A1:A9"), Some(list("Hoja1!$C$2:$C$5", on("A1:A9")))).unwrap()), (Axis2::Rows, 2, 1), true),
        ("list of the same sheet", Box::new(|e, l| e.validate(l, 0, on("F1:F9"), Some(list("$C$2:$C$5", on("F1:F9")))).unwrap()), (Axis2::Columns, 2, 1), false),
        ("format", Box::new(|e, l| e.conditional(l, 1, vec![rule("A1>Hoja1!$C$2", on("A1:A9"))]).unwrap()), (Axis2::Columns, 2, 1), false),
        ("format of the same row", Box::new(|e, l| e.conditional(l, 0, vec![rule("$C1>2", on("A1:A9"))]).unwrap()), (Axis2::Rows, 3, 1), true),
        ("name", Box::new(|e, l| e.define_name(l, None, "mine", None, "=Hoja1!$C$2:$C$5").unwrap()), (Axis2::Columns, 2, 1), true),
    ];
    for (what, f, (axis, at, n), can) in some {
        let (mut l, mut e) = open(&crate::blank::template("Hoja1").write().unwrap());
        e.add_sheet(&mut l, 0).unwrap();
        e.write(&mut l, 0, (0..9).map(|f| (f, 2, format!("{f}"))).collect()).unwrap();
        f(&mut e, &mut l);
        let looks = |l: &Workbook| l.sheets.iter().map(|h| format!("{:?} {:?}", h.validations.iter().map(|v| (&v.ranges, &v.f1)).collect::<Vec<_>>(), h.conditional.iter().map(|c| (&c.ranges, &c.def.formulas)).collect::<Vec<_>>())).collect::<Vec<_>>();
        let before = (seen_with(&l, true), looks(&l));
        e.record_changes(&mut l, true).unwrap();
        let r = e.insert(&mut l, 0, axis, at, -n);
        if can {
            r.expect(what);
            assert_eq!(e.decide_all(&mut l, false).unwrap().left, 0, "{what}");
        } else {
            assert_eq!(r.unwrap_err(), NOT_NOW, "{what}");
        }
        assert_eq!((seen_with(&l, true), looks(&l)), before, "{what}");
    }
}
