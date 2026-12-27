//! Links of cells to files, text to columns with its kinds, and the ranges that a protected sheet lets write.
use super::dialog::{Act, Open};
use super::tests::Bench;
use super::*;
use ::spreadsheet::Range;

#[path = "../../../spreadsheet/src/cell_pictures_example.rs"]
mod example;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn view(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
fn shown(b: &mut Bench, a: &str) -> String {
    let v = view(b);
    v.workbook.visible(&v.workbook.sheets[v.idx], r(a).f0, r(a).c0)
}
fn target(b: &mut Bench, a: &str) -> Option<String> {
    view(b).sheet().unwrap().link_at(r(a).f0, r(a).c0).map(|k| k.target.clone())
}
fn open(b: &mut Bench, a: &str, o: Open) {
    view(b).choose(r(a));
    b.action(Action::Dialog(Act::Open(o)));
    assert!(b.app.dialog.is_some(), "{a} {o:?} {:?}", b.app.tabs[b.app.current].note);
}
fn set(b: &mut Bench, id: u8, t: &str) {
    b.app.dialog.as_mut().unwrap().set(id, t);
}
/// Accepts the dialog, and what it says if it stays.
fn accept(b: &mut Bench) -> Option<String> {
    b.app.dialog_action(Act::Accept);
    b.wait();
    b.paint();
    b.app.dialog.as_ref().and_then(|d| d.note.clone())
}

/// The pointer over a cell with a link of a formula works it out once, whatever it is asked for and however it moves
/// inside, and never when it would cost too much: that is for when it stays there, once, or for the click.
#[test]
fn links_of_formulas_are_not_worked_out_at_each_move() {
    use crate::sheet_view::LINKS_WORKED_OUT as TIMES;
    let mut b = Bench::new();
    b.action(Action::New);
    let mut cells: Vec<(u32, u32, String)> = (0..30_000).map(|f| (f, 5, "1".into())).collect();
    cells.extend([(1, 0, "=HYPERLINK(\"#A\"&5+4)".into()), (3, 0, "=HYPERLINK(\"#C\"&SUM(F1:F30000)-29995)".into())]);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells)).unwrap();
    b.paint();
    let place = |b: &mut Bench, a: &str| {
        let q = view(b).bbox(r(a));
        (q[0] + 5., q[1] + q[3] / 2.)
    };
    let times = |b: &mut Bench, a: &str, moves: usize| {
        let (x, y) = place(b, a);
        TIMES.set(0);
        for k in 0..moves {
            b.app.move_to(x + k as f32, y);
        }
        TIMES.get()
    };
    assert_eq!((times(&mut b, "A2", 20), b.app.target.clone()), (1, Some("#A9".into())));
    assert_eq!((times(&mut b, "A4", 20), b.app.target.clone()), (1, None));
    // Another content of the workbook is another link.
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(1, 0, "=HYPERLINK(\"#B7\")".into())])).unwrap();
    assert_eq!((times(&mut b, "A2", 3), b.app.target.clone()), (1, Some("#B7".into())));
    // It stays there: it is found out then, and not again while it moves inside.
    assert_eq!((times(&mut b, "A4", 3), b.app.target.clone()), (1, None));
    let due = b.app.next_tick().unwrap();
    assert_eq!((b.app.rested(), b.app.target.clone()), (None, None));
    std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
    TIMES.set(0);
    assert_eq!((b.app.rested(), b.app.target.clone(), b.app.next_tick()), (Some(Cursor::Hand), Some("#C5".into()), None));
    assert_eq!((times(&mut b, "A4", 20), b.app.target.clone(), b.app.rested()), (0, Some("#C5".into()), None));
    // If it has gone to another place, nothing is.
    times(&mut b, "B4", 1);
    times(&mut b, "A4", 1);
    times(&mut b, "C4", 1);
    assert_eq!(b.app.next_tick(), None);
    times(&mut b, "A4", 1);
    b.app.move_to(-1., -1.);
    std::thread::sleep(b.app.next_tick().unwrap().saturating_duration_since(std::time::Instant::now()));
    TIMES.set(0);
    assert_eq!((b.app.rested(), b.app.target.clone(), TIMES.get(), b.app.next_tick()), (Some(Cursor::Arrow), None, 0, None));
    // The click finds out what the pointer did not.
    let (x, y) = place(&mut b, "A4");
    let ctrl = Mods { ctrl: true, ..Mods::default() };
    b.app.press(x, y, ctrl, 1);
    b.app.release(x, y);
    assert_eq!(view(&mut b).selection().unwrap().0.a1(), "C5");
}

#[test]
fn a_link_to_a_file() {
    let t = testdir::TempDir::new("cell-file-link");
    std::fs::create_dir(t.join("sub dir")).unwrap();
    std::fs::write(t.join("sub dir/a.pdf"), b"%PDF").unwrap();
    std::fs::write(t.join("run.sh"), b"#!/bin/sh").unwrap();
    std::fs::write(t.join("false.pdf"), b"#!/bin/sh").unwrap();
    let mut b = Bench::new();
    let mut q = ::spreadsheet::blank::template("H");
    std::fs::write(t.join("book.xlsx"), q.write().unwrap()).unwrap();
    b.app.open(t.join("book.xlsx"));
    b.wait();
    // The one that is chosen, from the folder of the workbook.
    open(&mut b, "A1", Open::Link);
    b.app.dialog_action(Act::Button(21));
    let Some(WindowCommand::Files(id, what)) = b.app.books_file() else { panic!("asks for a file") };
    b.app.handle_event(Event::Files(id, what, vec![t.join("sub dir/a.pdf")]));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(2), "sub%20dir/a.pdf");
    assert_eq!(accept(&mut b), None);
    assert_eq!((target(&mut b, "A1").as_deref(), shown(&mut b, "A1").as_str()), (Some("sub%20dir/a.pdf"), "sub dir/a.pdf"));
    // Neither programs, nor what says it is not one, nor other computers, nor other schemes.
    for x in ["run.sh", "false.pdf", "\\\\server\\x\\a.pdf", "file://server/a.pdf", "javascript:alert(1)", "a.html"] {
        open(&mut b, "A2", Open::Link);
        set(&mut b, 2, x);
        assert!(accept(&mut b).is_some(), "{x}");
        b.key(Key::Esc, false);
        assert_eq!(target(&mut b, "A2"), None);
    }
    // One that is not there yet can be written.
    open(&mut b, "A2", Open::Link);
    set(&mut b, 2, "later.ods");
    assert_eq!((accept(&mut b), target(&mut b, "A2").as_deref()), (None, Some("later.ods")));
    // With Ctrl it asks, and nothing is opened until it is said.
    let c = view(&mut b).bbox(r("A1"));
    let (x, y) = (c[0] + 5., c[1] + c[3] / 2.);
    let m = Mods { ctrl: true, ..Default::default() };
    b.app.move_to(x, y);
    b.app.press(x, y, m, 1);
    let o = b.app.release(x, y);
    b.paint();
    assert!(o.is_none() && b.app.dialog.is_some() && b.app.shared.opened_outside.is_none());
    b.key(Key::Esc, false);
    assert!(b.app.shared.opened_outside.is_none());
}

#[test]
fn a_link_that_came_with_the_book_stays() {
    let mut q = ::spreadsheet::blank::template("H");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let s = s.replace("<sheetData/>", "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>x</t></is></c></row></sheetData><hyperlinks><hyperlink ref=\"A1\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"rId9\"/></hyperlinks>");
    q.set("xl/worksheets/sheet1.xml", s.into_bytes());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="file:///\\server\x\run.exe" TargetMode="External"/></Relationships>"#.to_vec());
    let mut b = Bench::new();
    b.open("a.xlsx", &q.write().unwrap());
    let was = target(&mut b, "A1").unwrap();
    open(&mut b, "A1", Open::Link);
    set(&mut b, 3, "help");
    assert_eq!(accept(&mut b), None);
    assert_eq!(target(&mut b, "A1"), Some(was.clone()));
    b.app.ask_file_link(&was);
    assert!(b.app.dialog.is_none());
}

#[test]
fn columns_of_a_kind_and_another_place() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "7;x;03/04/2024".into()), (1, 0, "8;y;04/04/2024".into())]));
    open(&mut b, "A1:A2", Open::Columns);
    for (k, kind) in [(0, 1), (1, 5), (2, 3)] {
        b.app.dialog_action(Act::Choose(40, k));
        b.app.dialog_action(Act::Choose(41, kind));
        b.paint();
    }
    set(&mut b, 42, "nada");
    assert!(accept(&mut b).is_some());
    set(&mut b, 42, "$C$1");
    assert_eq!(accept(&mut b), None);
    assert!(b.app.dialog.is_none());
    let v = view(&mut b);
    let h = v.sheet().unwrap();
    let number = |f, c| h.cell(f, c).and_then(|x| v.workbook.number(x));
    // The fourth of March: the month is first.
    assert_eq!([number(0, 2), number(0, 3), number(1, 3), number(0, 4)], [None, Some(45355.), Some(45386.), None]);
    assert_eq!((shown(&mut b, "A1"), shown(&mut b, "C2")), ("7;x;03/04/2024".into(), "8".into()));
}

#[test]
fn ranges_of_a_protected_sheet() {
    let mut b = Bench::new();
    b.action(Action::New);
    // Accepting at once makes the one that is offered.
    open(&mut b, "B2:B4", Open::AllowedRanges);
    assert_eq!(accept(&mut b), None);
    assert_eq!(view(&mut b).sheet().unwrap().allowed_ranges.len(), 1);
    b.key(Key::Char('z'), true);
    open(&mut b, "B2:B4", Open::AllowedRanges);
    b.app.dialog_action(Act::Button(13));
    for (id, t) in [(11, "secreto"), (12, "d1 d3"), (1, "clave")] {
        set(&mut b, id, t);
    }
    b.app.dialog_action(Act::Button(13));
    assert_eq!(b.app.dialog.as_ref().unwrap().note, None);
    // Another one with that name is not.
    b.app.dialog_action(Act::Button(13));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    // Its password stays when only its cells change.
    b.app.dialog_action(Act::Choose(10, 1));
    set(&mut b, 12, "D1:D3");
    b.app.dialog_action(Act::Button(14));
    b.paint();
    assert_eq!(accept(&mut b), None);
    open(&mut b, "A1", Open::Protect(Some(0)));
    assert_eq!(accept(&mut b), None);
    let write = |b: &mut Bench, a: &str| {
        view(b).choose(r(a));
        b.write("5");
        let asks = b.app.dialog.is_some();
        if !asks {
            b.key(Key::Enter, false);
        }
        asks
    };
    assert_eq!((write(&mut b, "B3"), shown(&mut b, "B3")), (false, "5".into()));
    assert_eq!((write(&mut b, "A1"), shown(&mut b, "A1")), (false, String::new()));
    assert!(write(&mut b, "D2"));
    set(&mut b, 1, "otra");
    assert!(accept(&mut b).is_some());
    set(&mut b, 1, "clave");
    assert_eq!(accept(&mut b), None);
    assert_eq!((write(&mut b, "D2"), shown(&mut b, "D2")), (false, "5".into()));
    // They are not changed while it is protected.
    b.action(Action::Dialog(Act::Open(Open::AllowedRanges)));
    assert!(b.app.dialog.is_none());
}

/// The pictures of the cells also go to another workbook.
#[test]
fn pictures_of_cells_to_another_workbook() {
    let told = |b: &Bench| b.app.tabs[b.app.current].note.as_deref() == Some(super::calc_more::NO_PICTURES);
    let mut b = Bench::new();
    b.open("a.xlsx", &example::put(::spreadsheet::blank::template("H"), b"\x89PNG\r\n\x1a\nx", "<rv s=\"0\"><v>0</v><v>5</v><v>x</v></rv>"));
    view(&mut b).choose(r("A2:B2"));
    let Some(WindowCommand::Copy(text)) = b.key(Key::Char('c'), true) else { panic!("copies") };
    let mut from = crate::clip::Memory(Some(crate::clip::Offer::new(text, b.app.take_extra())));
    let mut paste = |b: &mut Bench, a: &str| {
        view(b).choose(r(a));
        b.app.paste_from(&mut from);
        b.wait();
    };
    paste(&mut b, "D5");
    let v = view(&mut b);
    assert!(v.workbook.cell_picture(v.sheet().unwrap().cell(4, 4).unwrap()).is_some());
    assert!(!told(&b));
    b.action(Action::New);
    paste(&mut b, "A1");
    let v = view(&mut b);
    assert!(v.workbook.cell_picture(v.sheet().unwrap().cell(0, 1).unwrap()).is_some_and(|p| p.description == "x"));
    assert!(!told(&b), "{:?}", b.app.tabs[b.app.current].note);
}
