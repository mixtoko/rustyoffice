use super::super::tests::Bench;
use super::*;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn write(b: &mut Bench, author: &str, a: &str, t: &str) {
    b.app.edit(|e, v| {
        e.sign_as(author);
        e.write(&mut v.workbook, v.idx, vec![(r(a).f0, r(a).c0, t.to_string())])
    });
    b.paint();
}
fn book() -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, "Eva", "A1", "uno");
    write(&mut b, "Eva", "B2", "3");
    b
}
fn run(b: &mut Bench, o: Op) {
    b.app.make(order(o));
    b.paint();
}
fn shown(b: &mut Bench, a: &str) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[v.idx], r(a).f0, r(a).c0)
}
fn texts(b: &Bench) -> Vec<String> {
    let p = b.app.calc.changes.as_ref().unwrap();
    p.shown.iter().map(|i| p.texts[i].clone()).collect()
}
fn id(b: &Bench, k: usize) -> u32 {
    b.app.calc.changes.as_ref().unwrap().shown[k]
}

#[test]
fn recorded_from_the_keyboard_seen_and_decided() {
    let mut b = book();
    assert!(b.app.track().is_none());
    b.app.key(Key::Char('c'), Mods { ctrl: true, shift: true, ..Default::default() }, None);
    b.paint();
    assert!(b.app.track().unwrap().recording());
    assert!(b.app.tabs[0].note.as_ref().unwrap().starts_with("Se registran los cambios"));
    let width = b.app.content[2];
    run(&mut b, Op::List);
    assert_eq!(b.app.content[2], width - PANEL_WIDTH);
    write(&mut b, "Ana", "B2", "=1+1");
    write(&mut b, "Luis", "A1", "dos");
    b.app.edit(|e, v| e.insert(&mut v.workbook, 0, ::spreadsheet::edit::Axis2::Rows, 0, 2));
    b.paint();
    assert_eq!(texts(&b), ["B4: 3 → =1+1", "A3: uno → dos", "Insertado: filas 1-2"]);
    // Under the mouse, and in the colour of whoever did it.
    let v = b.app.sheet_view().unwrap();
    let place = v.bbox(r("B4"));
    let said = v.comment_at(place[0] + 5., place[1] + 5.).unwrap();
    assert!(said.starts_with("Ana · ") && said.ends_with("\nAntes: 3"), "{said}");
    let place = v.bbox(r("C1"));
    assert!(v.comment_at(place[0] + 5., place[1] + 5.).unwrap().contains("Insertado: filas 1-2"));
    run(&mut b, Op::Show);
    assert!(b.app.sheet_view().unwrap().comment_at(place[0] + 5., place[1] + 5.).is_none());
    run(&mut b, Op::Show);
    // By author; then only what is seen is decided on.
    run(&mut b, Op::Author(1));
    assert_eq!(texts(&b), ["B4: 3 → =1+1"]);
    run(&mut b, Op::Kind(2));
    assert!(texts(&b).is_empty());
    run(&mut b, Op::Kind(0));
    run(&mut b, Op::Date(1));
    assert_eq!(texts(&b).len(), 1);
    run(&mut b, Op::Decide(false));
    assert_eq!((shown(&mut b, "B4"), shown(&mut b, "A3")), ("3".into(), "dos".into()));
    // Nobody else is left with that name.
    assert_eq!(texts(&b), ["A3: uno → dos", "Insertado: filas 1-2"]);
    b.key(Key::Char('z'), true);
    b.paint();
    assert_eq!((shown(&mut b, "B4"), texts(&b).len()), ("2".into(), 3));
    let i = id(&b, 1);
    run(&mut b, Op::GoTo(i));
    assert_eq!(b.app.sheet_view().unwrap().selection().unwrap().0, r("A3"));
    run(&mut b, Op::Here(false));
    assert_eq!(shown(&mut b, "A3"), "uno");
    // No more are recorded: what there is stays in sight.
    run(&mut b, Op::List);
    run(&mut b, Op::Record);
    assert!(!b.app.track().unwrap().recording());
    assert_eq!(texts(&b).len(), 2);
    let i = id(&b, 0);
    run(&mut b, Op::Mark(i));
    run(&mut b, Op::Decide(true));
    assert_eq!(texts(&b), ["Insertado: filas 1-2"]);
    run(&mut b, Op::All(false));
    assert!(b.app.track().is_none());
    assert_eq!((shown(&mut b, "A1"), shown(&mut b, "B2")), ("uno".into(), "2".into()));
}
#[test]
fn goes_from_one_to_the_next() {
    let mut b = book();
    run(&mut b, Op::Next(1));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("No hay cambios registrados"));
    run(&mut b, Op::Record);
    for a in ["C3", "A1", "D9"] {
        write(&mut b, "Ana", a, "x");
    }
    b.app.sheet_view().unwrap().choose(r("F20"));
    let mut seen = vec![];
    for d in [1, 1, 1, 1, -1, -1] {
        run(&mut b, Op::Next(d));
        seen.push(b.app.sheet_view().unwrap().selection().unwrap().0.a1());
    }
    assert_eq!(seen, ["C3", "A1", "D9", "C3", "D9", "A1"]);
    let menu = |b: &mut Bench| b.app.changes_menu().iter().filter(|c| c.order.is_some() && !c.off).count();
    assert_eq!(menu(&mut b), 10);
    b.app.sheet_view().unwrap().choose(r("F20"));
    assert_eq!(menu(&mut b), 7);
}
#[test]
fn what_does_not_come_back_is_said() {
    let mut b = book();
    run(&mut b, Op::Record);
    b.app.edit(|e, v| e.insert(&mut v.workbook, 0, ::spreadsheet::edit::Axis2::Rows, 0, -1));
    b.paint();
    run(&mut b, Op::List);
    assert_eq!(texts(&b), ["Eliminado: 1 fila antes de 1"]);
    run(&mut b, Op::All(false));
    assert_eq!(shown(&mut b, "A1"), "uno");
    assert!(b.app.tabs[0].note.as_ref().unwrap().contains("no están en el registro"));
}
/// They come back from both formats, and the file for others says that they are not seen there.
#[test]
fn saved_in_both_formats() {
    let mut b = book();
    run(&mut b, Op::Record);
    write(&mut b, "Ana", "A1", "dos");
    let l = b.app.sheet_view().unwrap().workbook.clone();
    let x = b.app.tabs[0].editor.as_mut().unwrap().bytes(&l).unwrap();
    let path = std::path::Path::new;
    let (o, said) = crate::formats::for_saving(path("a.ods"), path("a.xlsx"), x.clone()).unwrap();
    assert!(said.is_empty(), "{said:?}");
    for (name, bytes) in [("a.xlsx", x), ("a.ods", o)] {
        b.open(name, &bytes);
        b.wait();
        b.paint();
        if b.app.calc.changes.is_none() {
            run(&mut b, Op::List);
        }
        assert_eq!(texts(&b), ["A1: uno → dos"], "{name}");
    }
    // From an ODS, that is said of an XLSX.
    write(&mut b, "Ana", "B9", "x");
    let p = &mut b.app.tabs[b.app.current];
    let (View::Sheet(v), Some(e)) = (&p.view, &mut p.editor) else { panic!() };
    let x = e.bytes(&v.workbook).unwrap();
    let (_, said) = crate::formats::for_saving(path("b.xlsx"), &p.path, x).unwrap();
    assert!(said.iter().any(|s| s.contains("solo los ve RustyCalc")), "{said:?}");
}

#[test]
fn what_is_said_of_a_change() {
    let mut b = book();
    run(&mut b, Op::Record);
    write(&mut b, "Ana", "B2", "4");
    run(&mut b, Op::List);
    let i = id(&b, 0);
    run(&mut b, Op::GoTo(i));
    run(&mut b, Op::Note);
    b.app.dialog.as_mut().unwrap().set(1, "¿Seguro?");
    b.key(Key::Enter, true);
    assert!(b.app.dialog.is_none());
    let t = b.app.track().unwrap();
    assert_eq!(t.get(i).unwrap().note.as_deref(), Some("¿Seguro?"));
    let v = b.app.sheet_view().unwrap();
    let place = v.bbox(r("B2"));
    assert!(v.comment_at(place[0] + 5., place[1] + 5.).unwrap().ends_with("«¿Seguro?»"));
}
/// The list and the panel that checks the accessibility are in the same place.
#[test]
fn one_panel_at_a_time() {
    use super::super::writer_layout::{check_ui::CheckOp, Am};
    let mut b = book();
    let width = b.app.content[2];
    run(&mut b, Op::Record);
    write(&mut b, "Ana", "B2", "4");
    run(&mut b, Op::List);
    b.app.make(Action::WriterLayout(Am::Check(CheckOp::Toggle)));
    b.paint();
    assert!(b.app.writer_layout.checks() && !b.app.has_changes_panel());
    assert_eq!(b.app.content[2], width - PANEL_WIDTH);
    run(&mut b, Op::List);
    assert!(!b.app.writer_layout.checks() && b.app.has_changes_panel());
    assert_eq!(b.app.content[2], width - PANEL_WIDTH);
    run(&mut b, Op::List);
    assert_eq!(b.app.content[2], width);
    // What was recorded is in sight when no more is, whatever there was.
    b.app.make(Action::WriterLayout(Am::Check(CheckOp::Toggle)));
    run(&mut b, Op::Record);
    assert!(b.app.has_changes_panel());
}
