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
    assert!(time.elapsed().as_secs() < 20, "{:?}", time.elapsed());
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
    
    assert_eq!(e.bytes(&l).unwrap_err(), part::UNREADABLE);
    l.changes = good;
    e.bytes(&l).unwrap();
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
