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
    run(&mut b, Op::AuthorMenu);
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
/// The workbook of `book` with the changes that another program wrote in its ODS.
fn with_track(changes: &str) -> Bench {
    let mut b = book();
    let l = b.app.sheet_view().unwrap().workbook.clone();
    let x = b.app.tabs[0].editor.as_mut().unwrap().bytes(&l).unwrap();
    let path = std::path::Path::new;
    let (o, _) = crate::formats::for_saving(path("a.ods"), path("a.xlsx"), x).unwrap();
    let mut q = ooxml::Package::from_bytes(o).unwrap();
    let s = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let i = s.find("<office:spreadsheet").unwrap();
    let i = i + s[i..].find('>').unwrap() + 1;
    let s = format!("{}<table:tracked-changes>{changes}</table:tracked-changes>{}", &s[..i], &s[i..]);
    q.set("content.xml", s.into_bytes());
    b.open("b.ods", &q.write().unwrap());
    b.wait();
    b.paint();
    if b.app.calc.changes.is_none() {
        run(&mut b, Op::List);
    }
    b
}
fn info(author: usize) -> String {
    format!("<office:change-info><dc:creator>A{author:03}</dc:creator><dc:date>2026-05-04T10:00:00</dc:date></office:change-info>")
}
/// Those that another program had decided still say who did what: they can be taken out.
#[test]
fn decided_in_another_program() {
    let one = |k: usize, state: &str| format!("<table:cell-content-change table:id=\"ct{k}\"{state}><table:cell-address table:column=\"0\" table:row=\"{k}\" table:table=\"0\"/>{}<table:previous><table:change-track-table-cell office:value-type=\"float\" office:value=\"{k}\"/></table:previous></table:cell-content-change>", info(k));
    let old = " table:acceptance-state=\"accepted\"";
    let mut b = with_track(&(one(1, old) + &one(2, old)));
    let p = b.app.calc.changes.as_ref().unwrap();
    assert_eq!((p.pending, p.decided), (0, 2));
    let on: Vec<String> = b.app.changes_menu().iter().filter(|c| !c.off).filter_map(|c| c.order.as_ref().map(|_| c.text.clone())).collect();
    assert!(on.iter().any(|s| s == "Aceptar todos") && !on.iter().any(|s| s == "Rechazar todos"), "{on:?}");
    run(&mut b, Op::All(true));
    assert!(b.app.track().is_none_or(|t| t.list().is_empty()));
    assert!(b.app.tabs[b.app.current].note.as_ref().unwrap().starts_with("Ya no queda"));
    // Deciding on all those shown is on all of them, also from the list.
    for accept in [true, false] {
        let mut b = with_track(&(one(1, old) + &one(2, "")));
        run(&mut b, Op::Decide(accept));
        assert!(b.app.track().is_none_or(|t| t.list().is_empty()));
    }
}
/// With many changes at the same place, one line; and nothing goes over all of them in each frame.
#[test]
fn many_changes() {
    let deleted = |k: usize| format!("<table:deletion table:id=\"ct{k}\" table:type=\"row\" table:position=\"3\" table:table=\"0\">{}</table:deletion>", info(k % 900));
    let typed = |k: usize| format!("<table:cell-content-change table:id=\"ct{k}\"><table:cell-address table:column=\"0\" table:row=\"{}\" table:table=\"0\"/>{}<table:previous><table:change-track-table-cell office:value-type=\"float\" office:value=\"{k}\"/></table:previous></table:cell-content-change>", k % 5000, info(k % 900));
    let n = 60_000;
    let x: String = (1..=n).map(|k| if k <= n / 2 { deleted(k) } else { typed(k) }).collect();
    let mut b = with_track(&x);
    let said = b.app.sheet_view().unwrap().workbook.warnings.clone();
    assert_eq!(b.app.calc.changes.as_ref().unwrap().pending, n, "{said:?}");
    run(&mut b, Op::MarkAll);
    let frames = |b: &mut Bench, from: Option<usize>| {
        let t = testdir::CpuTimer::start();
        for k in 0..20 {
            if let Some(f) = from {
                b.app.calc.changes.as_mut().unwrap().from = f + k * 3;
            }
            b.paint();
        }
        t.elapsed().as_secs_f64() * 50.
    };
    let (still, wheel) = (frames(&mut b, None), frames(&mut b, Some(n / 2)));
    let sheet = b.app.sheet_view().unwrap();
    let (l, i) = (sheet.workbook.clone(), sheet.idx as u32);
    let all = Range { f0: 0, c0: 0, f1: 60, c1: 30 };
    let m = &mut sheet.changes.marks;
    m.update(l.changes.as_ref().unwrap());
    assert_eq!(m.drawn(l.changes.as_ref().unwrap(), i, &all).len(), 1);
    println!("a frame {still:.2} ms, and with the wheel {wheel:.2} ms");
    // The menu has those with more changes, and says so.
    run(&mut b, Op::AuthorMenu);
    let Some(bar::List::Options(v)) = b.app.menu.as_ref().map(|m| &m.what) else { panic!() };
    let last = v.last().unwrap();
    assert!(v.len() == MOST_AUTHORS + 2 && last.off && last.text == "Solo los 300 con más cambios", "{}", last.text);
    run(&mut b, Op::Author(1));
    assert!(b.app.calc.changes.as_ref().unwrap().author.is_some());
}

mod without_log {
    use super::*;
    use crate::recovery::Store;
    use encryption::office;

    /// A workbook in a file, big enough to be saved behind or not, with changes that could not be read again.
    fn spoiled(d: &Path, name: &str, big: bool, key: bool) -> (Bench, PathBuf) {
        let p = d.join(name);
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.join(format!("copies-{name}"))));
        b.app.common.recovery.autosave = Some(false);
        b.action(Action::New);
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, (0..if big { 6000 } else { 6 }).map(|i| (i / 6, i % 6 + 1, i.to_string())).collect()));
        b.app.write_to(p.clone());
        assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
        run(&mut b, Op::Record);
        write(&mut b, "Ana", "B2", "cambiado");
        b.app.edit(|_, v| {
            ::spreadsheet::changes::Track::spoil(&mut v.workbook, key);
            Ok(())
        });
        (b, p)
    }
    fn read(b: Vec<u8>) -> (String, bool, Vec<String>) {
        let b = if odf::kind(&b).is_some() { odf::sheets::to_xlsx(&b).unwrap().bytes } else { b };
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        (l.visible(&l.sheets[0], 1, 1), l.changes.is_some(), l.warnings.clone())
    }
    fn answers(b: &Bench) -> Vec<Action> {
        b.app.prompt.as_ref().map(|p| p.buttons.iter().map(|x| x.1).collect()).unwrap_or_default()
    }
    fn good(p: &Path) {
        assert_eq!(read(std::fs::read(p).unwrap()), ("cambiado".into(), false, vec![]), "{p:?}");
    }

    /// It is asked, whoever makes the file, and nothing of the workbook is lost.
    #[test]
    fn there_is_always_a_way_to_save() {
        let d = testdir::TempDir::new("without-log");
        for (k, (ext, big, key)) in [("xlsx", false, false), ("xlsx", false, true), ("ods", false, true), ("xlsx", true, false), ("ods", true, true)].into_iter().enumerate() {
            let (mut b, p) = spoiled(&d, &format!("a{k}.{ext}"), big, key);
            let before = std::fs::read(&p).unwrap();
            b.action(Action::Save);
            assert_eq!(b.app.tabs[0].saving.is_some(), big);
            b.app.finish_saving();
            assert_eq!(answers(&b), [Action::WithoutLog, Action::SaveAs, Action::Save, Action::Cancelled], "{ext} {big}: {:?}", b.app.tabs[0].note);
            assert!(std::fs::read(&p).unwrap() == before && b.app.tabs[0].is_modified());
            b.app.reply(Action::WithoutLog);
            b.app.finish_saving();
            assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
            good(&p);
            // They are still there to be undone.
            b.action(Action::Undo);
            assert_eq!(b.app.track().unwrap().list().len(), 1);
        }
    }
    /// The password chosen for another file goes on being for it.
    #[test]
    fn with_the_password_that_was_chosen() {
        let d = testdir::TempDir::new("without-log-key");
        for own in [false, true] {
            let (mut b, p) = spoiled(&d, "a.xlsx", false, true);
            let p = if own { p } else { d.join("b.xlsx") };
            let id = b.app.tabs[0].id;
            b.app.handle_event(SavePurpose::SetPassword.answer(id, Some(p.clone())));
            crate::ui::password::tests::choose_password(&mut b, "uno");
            assert_eq!(answers(&b)[0], Action::WithoutLog, "{:?}", b.app.tabs[0].note);
            b.app.reply(Action::WithoutLog);
            let b = std::fs::read(&p).unwrap();
            assert_eq!(read(office::decrypt(&b, "uno").unwrap()), ("cambiado".into(), false, vec![]), "{own}");
        }
    }
    /// Nobody is there to be asked, or there is another file: it goes without them, saying so.
    #[test]
    fn what_is_not_asked_goes_without_them() {
        let d = testdir::TempDir::new("without-log-alone");
        let told = |b: &Bench| b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("el archivo va sin él"));
        let tick = |b: &mut Bench| {
            b.paint();
            b.app.common.recovery.activity = None;
            b.app.handle_event(Event::Recover);
            b.app.finish_saving();
            b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(std::time::Duration::from_secs(20));
            b.paint();
        };
        for big in [false, true] {
            // A recovery copy.
            let (mut b, p) = spoiled(&d, &format!("a{big}.xlsx"), big, true);
            tick(&mut b);
            assert!(told(&b) && b.app.track().is_some(), "{:?}", b.app.tabs[0].note);
            let copy = std::fs::read_dir(d.join(format!("copies-a{big}.xlsx"))).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "xlsx")).unwrap();
            good(&copy.path());
            // Once is enough.
            b.app.tabs[0].note = None;
            write(&mut b, "Ana", "C3", "7");
            tick(&mut b);
            assert!(!told(&b));
            // A copy that is asked for.
            b.app.shared.files.copying = true;
            let c = d.join(&format!("copy{big}.xlsx"));
            b.app.write_to(c.clone());
            b.app.shared.files.copying = false;
            good(&c);
            assert!(told(&b));
            assert!(b.app.shared.files.lost.iter().any(|x| x == ::spreadsheet::changes::LEFT_OUT) && b.app.track().is_some());
            // What saves itself.
            b.app.common.recovery.autosave = Some(true);
            write(&mut b, "Ana", "C3", "8");
            tick(&mut b);
            assert!(told(&b) && !b.app.tabs[0].is_modified() && b.app.prompt.is_none(), "{:?}", b.app.tabs[0].note);
            good(&p);
        }
    }
}
