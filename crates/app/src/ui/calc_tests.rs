//! UI tests of RustyCalc's sheet tools: protection, names, filters and printing.
use super::dialog::{Open, Act};
use super::tests::Bench;
use super::*;
use ::spreadsheet::Range;

fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        b.app.key(Key::Char(c.to_lowercase().next().unwrap_or(c)), Mods::default(), Some(&t));
    }
}
fn sheet(b: &Bench) -> &::spreadsheet::Sheet {
    let Some(View::Sheet(v)) = b.app.view() else { panic!("not a sheet") };
    &v.workbook.sheets[v.idx]
}
fn workbook(b: &Bench) -> &::spreadsheet::Workbook {
    let Some(View::Sheet(v)) = b.app.view() else { panic!("not a sheet") };
    &v.workbook
}
fn open(b: &mut Bench, a: Open) {
    b.paint();
    b.app.dialog_action(Act::Open(a));
    b.paint();
}

#[test]
fn protect_sheet_with_password() {
    let mut b = Bench::new();
    b.action(Action::New);
    open(&mut b, Open::Protect(Some(0)));
    assert!(b.app.dialog.is_some());
    write(&mut b, "clave");
    b.key(Key::Tab, false);
    write(&mut b, "otra");
    b.key(Key::Enter, false);
    // Different passwords: the dialog stays and says so.
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.as_deref() == Some("Las contraseñas no coinciden")));
    write(&mut b, "clave");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert!(sheet(&b).protected && sheet(&b).keys.any());
    // The typed text is never drawn.
    write(&mut b, "x");
    assert!(!b.app.is_editing(), "locked cells cannot be edited");
    // The menu now offers to unprotect; a wrong password keeps it.
    open(&mut b, Open::Unprotect(Some(0)));
    write(&mut b, "mala");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_some() && sheet(&b).protected);
    write(&mut b, "clave");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none() && !sheet(&b).protected);
}

#[test]
fn protect_structure_without_password() {
    let mut b = Bench::new();
    b.action(Action::New);
    open(&mut b, Open::Protect(None));
    b.key(Key::Enter, false);
    assert!(workbook(&b).structure);
    let n = workbook(&b).sheets.len();
    b.app.make(Action::NewSheet);
    assert_eq!(workbook(&b).sheets.len(), n, "no sheet can be added");
    // Without a password it is removed at once.
    open(&mut b, Open::Unprotect(None));
    assert!(b.app.dialog.is_none() && !workbook(&b).structure);
}

fn selection(b: &Bench) -> Range {
    let Some(View::Sheet(v)) = b.app.view() else { panic!("not a sheet") };
    v.selection().unwrap().0
}
/// Clicks the Name Box and types into it.
fn bbox(b: &mut Bench, s: &str) {
    b.paint();
    b.app.dialog_action(Act::Name(super::dialog::NameOp::Rect));
    assert_eq!(b.app.focus, Some(FieldId::Rect));
    write(b, s);
    b.key(Key::Enter, false);
    b.paint();
}

#[test]
fn filled_dates_can_be_read() {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, "4/1/2027");
    b.key(Key::Enter, false);
    let before = sheet(&b).width.size(2);
    bbox(&mut b, "a1:c1");
    b.key(Key::Char('j'), true);
    assert!(sheet(&b).width.size(2) > before);
    // It is part of the same step.
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&b).width.size(2), before);
    assert_eq!(workbook(&b).visible(sheet(&b), 0, 2), "");
}
#[test]
fn name_box() {
    let mut b = Bench::new();
    b.action(Action::New);
    // A reference goes there.
    bbox(&mut b, "c3:d5");
    assert_eq!(selection(&b), Range::read("C3:D5").unwrap());
    // A new name is defined for the selection, and then shown in the box.
    bbox(&mut b, "Zona");
    assert_eq!(workbook(&b).name("Zona", 0).map(|n| n.formula.as_str()), Some("Hoja1!$C$3:$D$5"));
    bbox(&mut b, "a1");
    assert_eq!(selection(&b), Range::single(0, 0));
    bbox(&mut b, "zona");
    assert_eq!(selection(&b), Range::read("C3:D5").unwrap());
    bbox(&mut b, "a1:a2; b4");
    assert_eq!(b.app.ranges(), ["A1:A2", "B4"].map(|r| Range::read(r).unwrap()));
    bbox(&mut b, "zona");
    // Something that is neither says so and changes nothing.
    bbox(&mut b, "1x");
    assert_eq!(selection(&b), Range::read("C3:D5").unwrap());
    assert_eq!(workbook(&b).names.len(), 1);
    // Typed in a formula, the name gives its value.
    bbox(&mut b, "a1");
    write(&mut b, "=SUMA(Zona)+1");
    b.key(Key::Enter, false);
    assert_eq!(workbook(&b).visible(sheet(&b), 0, 0), "1");
}

#[test]
fn manage_names() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.key(Key::F3, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    assert!(b.app.dialog.is_some());
    // Name first; what it refers to is the selection already.
    write(&mut b, "Tasa");
    b.app.dialog_action(Act::Button(20));
    assert_eq!(workbook(&b).name("Tasa", 0).map(|n| n.formula.as_str()), Some("Hoja1!$A$1"));
    // Change its scope to the sheet.
    b.app.dialog_action(Act::Choose(10, 0));
    b.app.dialog_action(Act::Choose(3, 1));
    b.app.dialog_action(Act::Button(21));
    let n = workbook(&b).names.iter().find(|n| n.name == "Tasa").cloned();
    assert_eq!(n.map(|n| n.sheet), Some(Some(0)));
    // A name already there cannot be added again.
    b.app.dialog_action(Act::Button(20));
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    b.app.dialog_action(Act::Choose(10, 0));
    b.app.dialog_action(Act::Button(22));
    assert!(workbook(&b).names.is_empty());
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none());
}

#[test]
fn enter_keeps_the_name_that_is_written() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.key(Key::F3, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    write(&mut b, "Tasa");
    b.key(Key::Enter, false);
    b.paint();
    assert!(workbook(&b).name("Tasa", 0).is_some() && b.app.dialog.is_some());
    // Another name is one more, and does not take the place of the first.
    write(&mut b, "2");
    b.key(Key::Enter, false);
    b.paint();
    assert!(workbook(&b).name("Tasa", 0).is_some() && workbook(&b).name("Tasa2", 0).is_some());
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
}

#[test]
fn standard_filter() {
    let mut b = Bench::new();
    b.action(Action::New);
    for t in ["Nombre y apellidos", "Ana", "Berta", "Carlos", "Bea"] {
        write(&mut b, t);
        b.key(Key::Enter, false);
    }
    bbox(&mut b, "a2");
    let before = sheet(&b).width.size(0);
    // The line offered for a column is not a condition until something is said in it.
    open(&mut b, Open::Standard(u32::MAX));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()) && sheet(&b).filter.is_none());
    b.key(Key::Esc, false);
    // Without a filter, the data around the cursor gets one.
    open(&mut b, Open::Standard(u32::MAX));
    write(&mut b, "b");
    b.app.dialog_action(Act::Choose(50, 6));
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    let views = |b: &Bench| (1..5).filter(|f| sheet(b).height.size(*f) > 0.).collect::<Vec<u32>>();
    assert_eq!(views(&b), [2, 4]);
    // The title is still read with its button.
    assert!(sheet(&b).width.size(0) > before + 18.);
    // Opened again it shows the condition, and a second one narrows it.
    open(&mut b, Open::Standard(0));
    assert_eq!(b.app.dialog.as_ref().map(|d| d.text(60).to_string()).as_deref(), Some("b"));
    b.app.dialog_action(Act::Choose(41, 1));
    b.app.dialog_action(Act::Choose(51, 1));
    b.app.dialog.as_mut().unwrap().set(61, "BEA");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(views(&b), [2]);
    // The largest values need a whole number.
    open(&mut b, Open::Standard(0));
    b.app.dialog_action(Act::Choose(50, 14));
    b.app.dialog.as_mut().unwrap().set(60, "dos");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    b.key(Key::Esc, false);
    // Joined by OR, and copied to another place without touching the filter.
    open(&mut b, Open::Standard(0));
    b.app.dialog_action(Act::Choose(31, 1));
    b.app.dialog_action(Act::Choose(51, 0));
    b.app.dialog.as_mut().unwrap().set(61, "carlos");
    b.app.dialog_action(Act::Toggle(1));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    b.app.dialog.as_mut().unwrap().set(2, "D1");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    assert_eq!(views(&b), [2]);
    assert_eq!((0..5).map(|f| workbook(&b).visible(&sheet(&b), f, 3)).collect::<Vec<_>>().join(","), "Nombre y apellidos,Berta,Carlos,Bea,");
    // Removing them shows all.
    open(&mut b, Open::Standard(0));
    b.app.dialog_action(Act::Button(20));
    assert!(b.app.dialog.is_none());
    assert_eq!(views(&b), [1, 2, 3, 4]);
}

#[test]
fn sheet_printing() {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, "x");
    b.key(Key::Enter, false);
    open(&mut b, Open::SheetPrint);
    b.app.dialog_action(Act::Choose(1, 2));
    {
        let d = b.app.dialog.as_mut().unwrap();
        // One page wide and as many high as needed, unless something else is typed.
        assert_eq!((d.text(3), d.text(4)), ("1", ""));
        d.set(5, "$1:$2");
        d.set(6, "a");
    }
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    assert_eq!(sheet(&b).print.fit, Some((1, 0)));
    assert_eq!((workbook(&b).print_area(0).1, workbook(&b).repeated_columns(0)), (Some((0, 1)), Some((0, 0))));
    // Wrong rows keep the dialog open.
    open(&mut b, Open::SheetPrint);
    b.app.dialog.as_mut().unwrap().set(5, "x");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    b.key(Key::Esc, false);
    // A page break before the cursor's row, and away again.
    bbox(&mut b, "c5");
    b.app.set_break(true, true);
    assert_eq!(sheet(&b).print.breaks, (vec![4], vec![]));
    b.app.set_break(false, true);
    b.app.set_break(true, false);
    assert_eq!(sheet(&b).print.breaks, (vec![], vec![2]));
}

#[test]
fn justify_from_the_menu() {
    use ::spreadsheet::styles::HAlign;
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, "a long text");
    b.key(Key::Enter, false);
    bbox(&mut b, "a1");
    let h = |b: &mut Bench| workbook(b).styles.style(sheet(b).style(0, 0)).h;
    b.app.make(Action::HAlign(3));
    assert_eq!(h(&mut b), HAlign::Justify);
    assert!(b.app.menu_with(Action::HAlign(3)).is_some(), "it is in the Format menu");
    b.app.make(Action::Undo);
    assert_ne!(h(&mut b), HAlign::Justify);
}
#[test]
fn insert_image() {
    let mut b = Bench::new();
    b.action(Action::New);
    bbox(&mut b, "b3");
    let mut png = vec![];
    image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let tmp = testdir::TempDir::new("calc-image");
    let r = tmp.join("image.png");
    std::fs::write(&r, &png).unwrap();
    let Some(WindowCommand::Image(id)) = b.app.make(Action::Image) else { panic!("no file is asked for") };
    b.app.handle_event(Event::Image(id, r.clone()));
    std::fs::remove_file(&r).unwrap();
    let o = &sheet(&b).objects;
    assert_eq!(o.len(), 1);
    assert!(matches!(o[0].anchor, ::spreadsheet::Anchor::OneCell(p, w, h) if (p.col, p.row) == (1, 2) && w == 8. && h == 4.));
    b.paint();
}

/// Enter pastes what is marked as copied, once, and then it is an ordinary Enter.
#[test]
fn enter_pastes_what_was_copied() {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, "7");
    b.key(Key::Enter, false);
    let go = |b: &mut Bench, f: u32, c: u32| b.app.sheet_view().unwrap().go_to_cell(f, c);
    let seen = |b: &Bench, f: u32, c: u32| workbook(b).visible(sheet(b), f, c);
    go(&mut b, 0, 0);
    b.app.copy_sheet(false);
    go(&mut b, 0, 2);
    b.key(Key::Enter, false);
    assert_eq!((seen(&b, 0, 0), seen(&b, 0, 2)), ("7".into(), "7".into()));
    go(&mut b, 0, 3);
    b.key(Key::Enter, false);
    assert_eq!(seen(&b, 0, 3), "");
    // Escape forgets it, and what is cut goes away.
    go(&mut b, 0, 0);
    b.app.copy_sheet(true);
    b.key(Key::Esc, false);
    go(&mut b, 0, 3);
    b.key(Key::Enter, false);
    assert_eq!((seen(&b, 0, 0), seen(&b, 0, 3)), ("7".into(), "".into()));
    go(&mut b, 0, 0);
    b.app.copy_sheet(true);
    go(&mut b, 0, 3);
    b.key(Key::Enter, false);
    assert_eq!((seen(&b, 0, 0), seen(&b, 0, 3)), ("".into(), "7".into()));
}
