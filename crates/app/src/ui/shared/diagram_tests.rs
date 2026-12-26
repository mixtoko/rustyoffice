use super::super::super::tests::Bench;
use super::*;

fn bench(kind: usize) -> Bench {
    let mut b = Bench::new();
    match kind {
        0 => drop(b.app.make(Action::NewDocument)),
        1 => drop(b.app.make(Action::New)),
        2 => b.app.new_presentation(),
        _ => b.app.new_drawing(),
    }
    b.paint();
    b
}
fn typed(b: &mut Bench, s: &str) {
    for c in s.chars() {
        match c {
            '\t' => drop(b.app.key(Key::Tab, Mods::default(), None)),
            '\r' => drop(b.app.key(Key::Tab, Mods { shift: true, ..Default::default() }, None)),
            '\n' => drop(b.app.key(Key::Enter, Mods::default(), None)),
            c => drop(b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()))),
        }
        b.paint();
    }
}
fn text(b: &Bench) -> String {
    b.app.dialog.as_ref().unwrap().text(TEXTS).to_string()
}
fn accept(b: &mut Bench) {
    b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
}
/// The chosen one.
fn chosen(b: &mut Bench) -> Option<Diagram> {
    let id = b.app.selected_object_id();
    match b.app.tabs.first_mut().map(|p| (&mut p.view, &mut p.editor))? {
        (View::Word(v), _) => v.with_editor(|e| e.diagram(id?)).flatten(),
        (View::Slides(v), _) => {
            let i = v.current;
            v.editor.as_mut()?.diagram(i, *v.sel.first()?)
        }
        (View::Sheet(v), Some(e)) => match v.picks()[..] {
            [::spreadsheet::objects_many::Item::Object(k)] => e.diagram(&v.workbook, v.idx, k),
            _ => None,
        },
        _ => None,
    }
}
const ASK: Action = Action::Shared(Cmd::Diagram);

#[test]
fn the_levels_are_typed_with_tab() {
    let mut b = bench(2);
    b.app.make(ASK);
    b.paint();
    typed(&mut b, "Boss\n\tOne\n\tTwo\n\rThree");
    assert_eq!(text(&b), "Boss\n    One\n        Two\n    Three");
    // Backspace before the first letter takes a level away.
    b.app.key(Key::Home, Mods::default(), None);
    (0..4).for_each(|_| drop(b.app.key(Key::Right, Mods::default(), None)));
    b.app.key(Key::Backspace, Mods::default(), None);
    assert!(text(&b).ends_with("\nThree"));
    // All of the lines that are chosen, and no deeper than there are levels.
    b.app.dialog.as_mut().unwrap().fields.get_mut(&TEXTS).unwrap().all();
    (0..9).for_each(|_| typed(&mut b, "\t"));
    assert!(text(&b).lines().all(|l| l.starts_with(&" ".repeat(16)) && !l.starts_with(&" ".repeat(17))), "{}", text(&b));
    (0..9).for_each(|_| typed(&mut b, "\r"));
    assert_eq!(text(&b), "Boss\nOne\nTwo\nThree");
    // What is pasted brings its tabs, and Ctrl+Tab goes on.
    b.app.dialog.as_mut().unwrap().fields.get_mut(&TEXTS).unwrap().all();
    b.app.paste_dialog("A\n\tB\r\n\t\tC");
    assert_eq!(text(&b), "A\n    B\n        C");
    b.app.key(Key::Tab, Mods { ctrl: true, ..Default::default() }, None);
    assert_ne!(b.app.dialog.as_ref().unwrap().focus, TEXTS);
    b.app.dialog_action(Act::Button(UP));
    b.paint();
    assert_eq!(text(&b), "A\n    B\n    C");
    assert_eq!(b.app.dialog.as_ref().unwrap().focus, TEXTS);
}
#[test]
fn it_goes_into_each_program_and_is_changed_there() {
    for kind in 0..4 {
        let mut b = bench(kind);
        b.app.make(ASK);
        b.paint();
        typed(&mut b, "Plan\n\tThink\n\rDo\nCheck");
        b.app.dialog_action(Act::Choose(KIND, 1));
        b.paint();
        accept(&mut b);
        let d = chosen(&mut b).unwrap_or_else(|| panic!("{kind}: {:?}", b.app.tabs[0].note));
        assert_eq!((d.kind, to_lines(&d.items)), (Kind::Process, "Plan\n    Think\nDo\nCheck".into()), "{kind}");
        // Again on it: what it says is there, and accepting it as it is leaves it so.
        b.app.make(ASK);
        b.paint();
        assert_eq!(text(&b), to_lines(&d.items), "{kind}");
        typed(&mut b, "\nMend");
        b.app.dialog_action(Act::Choose(KIND, 2));
        accept(&mut b);
        let d = chosen(&mut b).unwrap();
        assert_eq!((d.kind, d.items.len()), (Kind::Cycle, 5), "{kind}");
        assert!(b.app.diagram_choice().is_some());
        // One step for each.
        b.app.make(Action::Undo);
        b.paint();
        let bytes = b.app.tabs[0].bytes().unwrap();
        testdir::package::check("a diagram", &bytes);
        b.app.make(Action::Undo);
        b.paint();
        assert!(!b.app.tabs[0].is_modified(), "{kind}");
    }
}
#[test]
fn accepting_it_untouched_changes_nothing() {
    for kind in 0..4 {
        let mut b = bench(kind);
        b.app.make(ASK);
        b.paint();
        typed(&mut b, "One\nTwo");
        accept(&mut b);
        let before = b.app.tabs[0].bytes().unwrap();
        b.app.make(ASK);
        b.paint();
        accept(&mut b);
        assert!(before == b.app.tabs[0].bytes().unwrap(), "{kind}");
    }
}
#[test]
fn a_text_box_becomes_one() {
    let mut b = bench(2);
    let list = |b: &mut Bench| {
        b.app.with_slides(|v, f| {
            let e = v.editor.as_mut().unwrap();
            let id = e.insert_text_box(0, [60., 400., 200., 100.])?;
            let body = e.draw(0, f)?.1.iter().find(|s| s.id == id).unwrap().text.as_ref().unwrap().body;
            e.write(0, id, body, Default::default(), Default::default(), "First\nSecond\nThird", &[])?;
            e.close_group();
            v.sel = vec![id];
            Ok(id)
        }).unwrap()
    };
    let id = list(&mut b);
    b.paint();
    assert!(b.app.diagram_choice().is_none());
    b.app.make(Action::Shared(Cmd::ToDiagram));
    b.paint();
    assert_eq!(text(&b), "First\nSecond\nThird");
    accept(&mut b);
    assert_eq!(chosen(&mut b).unwrap().items.len(), 3);
    let v = b.app.slides().unwrap();
    let (w, h) = v.sizes();
    let (s, page) = (v.shapes(), [0., 0., w, h]);
    assert!(s.iter().all(|s| s.id != id));
    let c = s.iter().find(|s| s.group).unwrap().bbox;
    assert!(c[0] == 60. && c[1] + c[3] <= page[3] + 0.1 && c[2] >= LEAST.0 && c[3] >= LEAST.1, "{c:?}");
    b.app.make(Action::Undo);
    b.paint();
    assert!(b.app.slides().unwrap().shapes().iter().any(|s| s.id == id), "one step");
    // With nothing written it is said.
    b.app.slides().unwrap().sel.clear();
    b.app.make(Action::Shared(Cmd::ToDiagram));
    assert!(b.app.dialog.is_none() && b.app.tabs[0].note.is_some());
}
#[test]
fn what_cannot_be_is_said() {
    let mut b = bench(1);
    b.app.make(ASK);
    b.paint();
    let no = |b: &mut Bench| {
        b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
        b.paint();
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    };
    no(&mut b);
    b.app.paste_dialog(&"word\n".repeat(61));
    no(&mut b);
    assert!(!b.app.tabs[0].is_modified());
}
#[test]
fn it_is_still_a_list_after_opendocument() {
    use ooxml::Package;
    for kind in Kind::ALL {
        let d = Diagram { kind, items: from_lines("Plan & do\n    Think\n    Ask\nCheck\nMend") };
        let mut b = bench(0);
        b.app.make(ASK);
        b.paint();
        b.app.paste_dialog(&to_lines(&d.items));
        b.app.dialog_action(Act::Choose(KIND, kind as u16));
        accept(&mut b);
        let t = odf::text::to_docx(&odf::text::from_docx(&b.app.tabs[0].bytes().unwrap()).unwrap().bytes).unwrap().bytes;
        let e = document::edit::Editor::new(t).unwrap();
        assert_eq!(e.drawn_groups().first().and_then(|id| e.diagram(*id)).as_ref(), Some(&d), "text");

        let mut b = bench(1);
        b.app.make(ASK);
        b.paint();
        b.app.paste_dialog(&to_lines(&d.items));
        b.app.dialog_action(Act::Choose(KIND, kind as u16));
        accept(&mut b);
        let x = odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&b.app.tabs[0].bytes().unwrap()).unwrap().bytes).unwrap().bytes;
        let l = ::spreadsheet::Workbook::from_package(&mut Package::from_bytes(x.clone()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(::spreadsheet::edit::Editor::new(x, false).unwrap().diagram(&l, 0, 0).as_ref(), Some(&d), "sheet");

        let mut b = bench(2);
        b.app.make(ASK);
        b.paint();
        b.app.paste_dialog(&to_lines(&d.items));
        b.app.dialog_action(Act::Choose(KIND, kind as u16));
        accept(&mut b);
        let x = odf::slides::to_pptx(&odf::slides::from_pptx(&b.app.tabs[0].bytes().unwrap()).unwrap().bytes).unwrap().bytes;
        let mut e = presentation::edit::Editor::new(x).unwrap();
        let ids: Vec<u32> = e.draw(0, &mut b.app.fonts).unwrap().1.iter().filter(|s| s.group).map(|s| s.id).collect();
        assert_eq!(ids.first().and_then(|id| e.diagram(0, *id)).as_ref(), Some(&d), "slides");
    }
}
#[test]
fn typing_in_a_long_one() {
    let mut b = bench(2);
    b.app.make(ASK);
    b.paint();
    let long: String = (1..=60).map(|k| format!("{}Task number {k} of the project, with a text that is rather long\n", if k % 4 == 1 { "" } else { "    " })).collect();
    b.app.paste_dialog(long.trim_end());
    for kind in 0..5 {
        b.app.dialog_action(Act::Choose(KIND, kind));
        b.app.dialog.as_mut().unwrap().focus = TEXTS;
        let before = text(&b);
        let t = testdir::CpuTimer::start();
        for c in "eight me".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        let each = t.elapsed() / 8;
        assert_ne!(text(&b), before);
        println!("{kind}: {each:?} for each letter");
        assert!(each.as_millis() < 150, "{kind}: {each:?}");
    }
}
/// The menu of a picture or of a shape of a sheet does not read the file again to know whether it is one.
#[test]
fn the_menu_of_another_object_reads_nothing() {
    let mut made = bench(1);
    made.app.make(ASK);
    made.paint();
    typed(&mut made, "One\nTwo");
    accept(&mut made);
    let k = made.app.dialog_edit(|e, v| e.insert_shape(&mut v.workbook, v.idx, [20., 500., 80., 40.], &::spreadsheet::shapes::Shape::new("rect"))).unwrap();
    let t = testdir::TempDir::new("diagram-menu");
    let p = t.join("a.xlsx");
    std::fs::write(&p, made.app.tabs[0].bytes().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    b.paint();
    let at = b.app.current;
    let mut entries = |k: usize| {
        b.app.sheet_view().unwrap().pick(vec![::spreadsheet::objects_many::Item::Object(k)]);
        let v = b.app.arrange_entries();
        (v.iter().any(|o| o.order == Some(ASK)), b.app.tabs[at].editor.is_some())
    };
    assert_eq!(entries(k), (false, false));
    assert_eq!(entries(0), (true, true));
}

#[test]
fn the_kinds_have_their_names() {
    for l in crate::lang::Lang::ALL {
        crate::lang::set_global(l);
        let mut b = bench(2);
        b.app.make(ASK);
        for k in 0..Kind::ALL.len() {
            b.app.make(Action::Dialog(Act::Choose(KIND, k as _)));
            b.paint();
        }
        let names: Vec<&str> = NAMES.iter().map(|n| crate::ui::menus::named(n)).collect();
        assert!(names.iter().all(|n| !n.is_empty() && !n.contains("::")), "{names:?}");
    }
    assert_eq!(sentence("écrivez"), "Écrivez");
}
