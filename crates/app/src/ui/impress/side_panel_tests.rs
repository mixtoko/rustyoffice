use super::super::objects::{obj, OpO};
use super::*;
use crate::ui::tests::Bench;

/// A drawing or a presentation with that many squares and the panel open.
fn bench(drawing: bool, n: u32) -> (Bench, Vec<u32>) {
    let mut b = Bench::new();
    if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
    b.app.prepare_slides().unwrap();
    let mut ids = vec![];
    b.app.with_slides(|v, _| {
        for k in 0..n {
            ids.push(v.editor.as_mut().unwrap().insert_shape(v.current, 0, [50. + 100. * k as f32, 50., 80., 60.])?);
        }
        Ok(())
    });
    b.paint();
    assert!(!b.app.has_side_panel(), "not by itself in a narrow window");
    toggle(&mut b);
    (b, ids)
}
fn toggle(b: &mut Bench) {
    b.app.make(super::super::object_pane::object(super::super::object_pane::ObjectCmd::Properties));
    b.paint();
}
fn choose(b: &mut Bench, ids: &[u32]) {
    let v = b.app.slides().unwrap();
    v.leave_text();
    v.sel = ids.to_vec();
    b.paint();
}
fn sections(b: &Bench) -> Vec<Section> {
    b.app.side.parts.iter().map(|p| p.0).collect()
}
fn open(b: &mut Bench, s: Section) {
    if !b.app.side_is_open(s) {
        b.app.make(side(SideAct::Fold(s)));
        b.paint();
    }
    assert!(b.app.side_is_open(s), "{s:?}");
}
fn act(b: &mut Bench, s: Section, a: Act) {
    b.app.make(side(SideAct::In(s, a)));
    b.paint();
}
fn text(b: &mut Bench, s: Section, id: u8) -> String {
    b.app.side.part(s).unwrap().text(id).to_string()
}
fn undo_steps(b: &mut Bench) -> usize {
    b.app.slides().unwrap().editor.as_ref().unwrap().undo_steps()
}
fn shape(b: &mut Bench, id: u32) -> ShapeView {
    b.paint();
    b.app.slides().unwrap().shape(id).unwrap().clone()
}
fn click_at(b: &mut Bench, s: Section, id: u8, n: usize) {
    for _ in 0..n {
        b.paint();
        let c = b.app.side.place(s, id).unwrap();
        b.click(c[0] + c[2] - 8., c[1] + 6.);
    }
}
const X: u8 = 10;
const WIDTH: u8 = 12;

#[test]
fn it_says_what_is_chosen() {
    let (mut b, ids) = bench(false, 2);
    assert_eq!(sections(&b), [Section::Layout, Section::Background, Section::Transition]);
    choose(&mut b, &ids[..1]);
    assert_eq!(sections(&b), [Section::Place, Section::Fill, Section::Line, Section::Effects, Section::Letters, Section::Paragraph, Section::Style]);
    assert!(!b.app.side_is_open(Section::Effects));
    let table = b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_table(0, 2, 2)).unwrap();
    choose(&mut b, &[table]);
    assert_eq!(sections(&b), [Section::Table, Section::Place, Section::Letters, Section::Paragraph]);
    // It takes its room from the slide, and it is alone there.
    let wide = b.app.content[2];
    b.app.make(super::super::object_pane::object(super::super::object_pane::ObjectCmd::Pane));
    b.paint();
    assert!(!b.app.has_side_panel() && b.app.content[2] == wide);
    toggle(&mut b);
    assert!(b.app.has_side_panel() && !b.app.object_pane && b.app.content[2] == wide);
    toggle(&mut b);
    assert_eq!(b.app.content[2], wide + PANEL_WIDTH);
    let (mut b, _) = bench(true, 0);
    assert_eq!(sections(&b), [Section::Page, Section::Background]);
    // The name of the page has no arrows.
    open(&mut b, Section::Page);
    let d = b.app.side.part(Section::Page).unwrap();
    let name = d.stops().next().unwrap();
    assert!(d.is_field(name) && !d.is_number(name));
}
/// All sections open are drawn whole for every kind of thing, and nothing is left by building them.
#[test]
fn every_section_opens() {
    let (mut b, ids) = bench(false, 1);
    let table = b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_table(0, 2, 2)).unwrap();
    for sel in [vec![], vec![ids[0]], vec![table], vec![ids[0], table]] {
        choose(&mut b, &sel);
        let steps = undo_steps(&mut b);
        for s in sections(&b) {
            open(&mut b, s);
            let d = b.app.side.part(s).unwrap();
            assert!(d.stops().count() > 0, "{s:?}");
        }
        assert!(b.app.dialog.is_none() && b.app.menu.is_none());
        assert!(b.app.tabs[0].note.is_none(), "{:?}", b.app.tabs[0].note);
        assert_eq!(undo_steps(&mut b), steps);
    }
}
#[test]
fn a_run_of_clicks_is_one_step() {
    let (mut b, ids) = bench(true, 1);
    choose(&mut b, &ids);
    let (steps, was) = (undo_steps(&mut b), shape(&mut b, ids[0]).bbox);
    click_at(&mut b, Section::Place, X, 5);
    let now = shape(&mut b, ids[0]).bbox;
    assert!((now[0] - was[0] - 0.5 * 72. / 2.54).abs() < 0.2, "{was:?} {now:?}");
    assert_eq!(undo_steps(&mut b), steps + 1);
    // Another number is another one, and so is the same one after that.
    click_at(&mut b, Section::Place, WIDTH, 2);
    click_at(&mut b, Section::Place, X, 2);
    assert_eq!(undo_steps(&mut b), steps + 3);
    for _ in 0..3 {
        b.app.make(Action::Undo);
    }
    assert_eq!(shape(&mut b, ids[0]).bbox, was);
    b.app.make(Action::Redo);
    assert_eq!(shape(&mut b, ids[0]).bbox, now);
    // Dragging from the arrow.
    b.app.make(Action::Undo);
    b.paint();
    let steps = undo_steps(&mut b);
    let c = b.app.side.place(Section::Place, X).unwrap();
    let (x, y) = (c[0] + c[2] - 8., c[1] + 6.);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 1);
    for k in 1..9 {
        b.app.move_to(x, y - 4. * k as f32);
        b.paint();
    }
    b.app.release(x, y - 32.);
    assert_eq!(undo_steps(&mut b), steps + 1);
    let moved = shape(&mut b, ids[0]).bbox[0] - was[0];
    assert!((moved - 0.9 * 72. / 2.54).abs() < 0.2, "{moved}");
}
#[test]
fn what_differs_is_blank_and_stays() {
    let (mut b, ids) = bench(true, 2);
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        e.set_fill(0, &ids[..1], &presentation::FillLook::Solid(0xFF0000), 0.)?;
        e.set_fill(0, &ids[1..], &presentation::FillLook::Solid(0x00FF00), 0.5)?;
        e.set_boxes(0, &[(ids[1], [300., 200., 40., 60.])])
    });
    choose(&mut b, &ids);
    assert_eq!(text(&mut b, Section::Place, WIDTH), "");
    assert_ne!(text(&mut b, Section::Place, WIDTH + 1), "");
    assert_eq!(text(&mut b, Section::Fill, 13), "");
    // Only how much is seen through them.
    let c = b.app.side.place(Section::Fill, 13).unwrap();
    b.click(c[0] + 5., c[1] + 14.);
    for k in ['2', '0'] {
        b.key(Key::Char(k), false);
    }
    b.key(Key::Enter, false);
    let fills: Vec<_> = ids.iter().map(|id| shape(&mut b, *id).look).map(|l| (l.fill, l.transparency)).collect();
    assert_eq!(fills.iter().map(|f| f.0).collect::<Vec<_>>(), [presentation::FillLook::Solid(0xFF0000), presentation::FillLook::Solid(0x00FF00)]);
    assert!(fills.iter().all(|f| (f.1.unwrap() - 0.2).abs() < 0.01), "{fills:?}");
    // And one colour for both.
    act(&mut b, Section::Fill, Act::Color(11, Some(0x0000FF)));
    for id in &ids {
        assert_eq!(shape(&mut b, *id).look.fill, presentation::FillLook::Solid(0x0000FF));
    }
}
#[test]
fn the_keyboard_goes_round_it() {
    let (mut b, ids) = bench(true, 1);
    choose(&mut b, &ids);
    let was = shape(&mut b, ids[0]).bbox;
    // F6 gets there after the bars.
    let mut n = 0;
    while !b.app.in_side_panel() {
        b.app.key(Key::F6, Mods::default(), None);
        b.paint();
        n += 1;
        assert!(n < 8);
    }
    assert_eq!(b.app.focus, Some(FieldId::Side(Section::Place, HEAD)));
    b.key(Key::Tab, false);
    assert_eq!(b.app.focus, Some(FieldId::Side(Section::Place, X)));
    // What is typed is put when leaving the field, and Esc leaves it as it was.
    b.key(Key::Char('5'), false);
    b.key(Key::Esc, false);
    assert_eq!(shape(&mut b, ids[0]).bbox, was);
    b.key(Key::Char('5'), false);
    b.key(Key::Tab, false);
    assert!((shape(&mut b, ids[0]).bbox[0] - 5. * 72. / 2.54).abs() < 0.1);
    assert_eq!(b.app.focus, Some(FieldId::Side(Section::Place, X + 1)));
    b.key(Key::Up, false);
    assert!((shape(&mut b, ids[0]).bbox[1] - was[1] - 0.1 * 72. / 2.54).abs() < 0.2);
    // What makes no sense says so and changes nothing.
    let now = shape(&mut b, ids[0]).bbox;
    b.key(Key::Char('x'), false);
    b.key(Key::Enter, false);
    assert!(b.app.tabs[0].note.is_some());
    assert_eq!(shape(&mut b, ids[0]).bbox, now);
    // All of it can be reached, and it comes back to where it was.
    let from = b.app.focus;
    let all = b.app.side_stops().len();
    for _ in 0..all {
        b.key(Key::Tab, false);
        let Some(FieldId::Side(s, id)) = b.app.focus else { panic!() };
        let c = b.app.side.place(s, id).unwrap();
        assert!(c[1] >= b.app.content[1] && c[1] + c[3] < 600., "{s:?} {id} {c:?}");
    }
    assert_eq!(b.app.focus, from);
    b.key(Key::Esc, false);
    assert_eq!(b.app.focus, None);
    b.key(Key::Delete, false);
    assert!(b.app.slides().unwrap().shapes().is_empty(), "the keys are for the slide again");
}
/// With a text being written, the letters change and the writing goes on.
#[test]
fn the_letters_of_a_text() {
    let (mut b, _) = bench(false, 0);
    b.app.make(Action::Impress(Op::TextBox));
    b.app.paste_slides("uno dos", false);
    b.paint();
    assert_eq!(sections(&b)[..2], [Section::Letters, Section::Paragraph]);
    b.key(Key::Char('a'), true);
    act(&mut b, Section::Letters, Act::Toggle(70));
    assert!(b.app.letters_now().unwrap().bold);
    act(&mut b, Section::Letters, Act::Toggle(70));
    assert!(!b.app.letters_now().unwrap().bold);
    open(&mut b, Section::Paragraph);
    act(&mut b, Section::Paragraph, Act::Choose(19, 1));
    let v = b.app.slides().unwrap();
    assert_eq!(v.current_text_view().unwrap().paragraphs[0].align, 1);
    assert!(v.text.is_some());
    // Typing does not make again what is of the shape.
    b.key(Key::End, false);
    b.key(Key::Char('s'), false);
    assert_eq!(b.app.slides().unwrap().current_text_view().unwrap().paragraphs.len(), 1);
}
#[test]
fn lists_and_colours_answer_here() {
    let (mut b, ids) = bench(false, 1);
    choose(&mut b, &ids);
    open(&mut b, Section::Line);
    // The list of dashes opens over the panel, and its choice is of the panel.
    act(&mut b, Section::Line, Act::Palette(11));
    assert_eq!(b.app.picker.open.as_ref().unwrap().target, Target::Side(Section::Line, 11));
    b.app.picker.open = None;
    b.app.make(side(SideAct::In(Section::Letters, Act::DropDown(75))));
    let Some(bar::List::Options(v)) = b.app.menu.as_ref().map(|m| &m.what) else { panic!() };
    let a = v[1].order.unwrap();
    assert_eq!(a, side(SideAct::In(Section::Letters, Act::Choose(75, 1))));
    b.app.menu = None;
    b.app.make(a);
    assert_eq!(b.app.letters_now().unwrap().position, 1);
    assert!(b.app.dialog.is_none());
    // The rest is in the same dialog as always.
    b.app.make(side(SideAct::More(Section::Place)));
    assert!(b.app.dialog.is_some());
    b.app.dialog_action(Act::Cancel);
    b.app.make(obj(OpO::Object(super::super::object_pane::ObjectCmd::Nothing)));
}
#[test]
fn closed_it_does_nothing() {
    let (mut b, ids) = bench(true, 1);
    toggle(&mut b);
    b.app.side.seen = None;
    choose(&mut b, &ids);
    assert!(b.app.side.seen.is_none() && b.app.side.heads.is_empty());
}
/// A style with the look of a shape, put in another one, updated and removed: from the panel and the dialogs.
#[test]
fn styles_of_shapes() {
    use presentation::FillLook::Solid;
    use super::super::object_pane::{object, ObjectCmd};
    let (mut b, ids) = bench(true, 3);
    let paint = |b: &mut Bench, k: usize, c| b.app.with_slides(|v, _| v.editor.as_mut().unwrap().set_fill(v.current, &ids[k..k + 1], &Solid(c), 0.)).unwrap();
    paint(&mut b, 0, 0xFF0000);
    let words = |b: &mut Bench| -> Vec<String> {
        open(b, Section::Style);
        let d = b.app.side.parts.iter_mut().find(|p| p.0 == Section::Style).unwrap().1.as_mut().unwrap();
        d.brief().into_iter().flatten().find_map(|c| if let Control::Dropdown { options, selected, .. } = c { Some([vec![options.get(selected).cloned().unwrap_or_default()], options].concat()) } else { None }).unwrap()
    };
    let new = |b: &mut Bench, name: &str| {
        act(b, Section::Style, Act::Button(super::super::object_styles::NEW));
        assert!(b.app.dialog.is_some());
        b.app.dialog.as_mut().unwrap().set(10, name);
        b.app.make(Action::Dialog(Act::Accept));
        b.paint();
    };
    choose(&mut b, &ids[..1]);
    open(&mut b, Section::Style);
    let steps = undo_steps(&mut b);
    new(&mut b, "Aviso");
    assert!(b.app.dialog.is_none());
    assert_eq!(undo_steps(&mut b), steps + 1);
    assert_eq!(words(&mut b)[0], "Aviso");
    // The name is taken.
    new(&mut b, "Aviso");
    assert!(b.app.dialog.is_some());
    b.app.make(Action::Dialog(Act::Cancel));
    choose(&mut b, &ids[1..]);
    act(&mut b, Section::Style, Act::Choose(10, 1));
    assert_eq!(undo_steps(&mut b), steps + 2);
    assert_eq!([1, 2].map(|k| shape(&mut b, ids[k]).look.fill), [Solid(0xFF0000), Solid(0xFF0000)]);
    choose(&mut b, &ids);
    assert_eq!(words(&mut b)[0], "Aviso");
    // Updated from one of them, they all change.
    paint(&mut b, 0, 0x0000FF);
    choose(&mut b, &ids[..1]);
    act(&mut b, Section::Style, Act::Button(11));
    assert_eq!([0, 1, 2].map(|k| shape(&mut b, ids[k]).look.fill), [Solid(0x0000FF), Solid(0x0000FF), Solid(0x0000FF)]);
    // Without a style in one, the field of all is empty.
    choose(&mut b, &ids[2..]);
    act(&mut b, Section::Style, Act::Choose(10, 0));
    choose(&mut b, &ids);
    assert_eq!(words(&mut b)[0], "");
    // From the menu.
    b.app.make(object(ObjectCmd::Style));
    assert!(b.app.dialog.is_some());
    b.app.make(Action::Dialog(Act::Choose(10, 1)));
    b.app.make(Action::Dialog(Act::Button(12)));
    b.app.make(Action::Dialog(Act::Accept));
    b.paint();
    assert_eq!(words(&mut b).len(), 2);
    assert_eq!(shape(&mut b, ids[1]).look.fill, Solid(0x0000FF));
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(words(&mut b).len(), 3);
    // With nothing chosen there is nothing to say.
    choose(&mut b, &[]);
    b.app.make(object(ObjectCmd::NewStyle));
    assert!(b.app.dialog.is_none());
}
/// A PPTX has no styles of shapes: it is said. In ODP they are the ones of the file.
#[test]
fn saving_styles_says_who_sees_them() {
    let d = testdir::TempDir::new("shape-styles");
    for (name, said) in [("a.pptx", true), ("a.odp", false)] {
        for with in [true, false] {
            let (mut b, ids) = bench(false, 1);
            if with {
                choose(&mut b, &ids);
                open(&mut b, Section::Style);
                act(&mut b, Section::Style, Act::Button(super::super::object_styles::NEW));
                b.app.dialog.as_mut().unwrap().set(10, "Aviso");
                b.app.make(Action::Dialog(Act::Accept));
            }
            let (id, p) = (b.app.tabs[0].id, d.join(format!("{with}-{name}")));
            b.app.save_to(id, p.clone());
            b.wait();
            assert_eq!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains(crate::lang::message(presentation::edit::STYLES_UNSEEN).trim_end_matches('.'))), said && with, "{name}: {:?}", b.app.tabs[0].note);
            let mut b = Bench::new();
            b.app.open(p);
            b.wait();
            b.app.prepare_slides().unwrap();
            assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().object_styles().len(), with as usize, "{name}");
        }
    }
}

/// The first style can be made from the dialog that has them, and it goes back to it.
#[test]
fn a_style_is_made_from_the_dialog() {
    use super::super::object_pane::{object, ObjectCmd};
    let (mut b, ids) = bench(true, 1);
    choose(&mut b, &ids[..1]);
    b.app.make(object(ObjectCmd::Style));
    b.app.make(Action::Dialog(Act::Button(super::super::object_styles::NEW)));
    b.app.dialog.as_mut().unwrap().set(10, "Aviso");
    b.app.make(Action::Dialog(Act::Accept));
    let d = b.app.dialog.as_mut().expect("the one before");
    let mut now = None;
    d.with_content(|q, d| now = q.rows(d).into_iter().flatten().find_map(|c| if let Control::Dropdown { options, selected, .. } = c { options.get(selected).cloned() } else { None }));
    assert_eq!(now.as_deref(), Some("Aviso"));
    b.app.make(Action::Dialog(Act::Accept));
    assert!(b.app.dialog.is_none());
    assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().object_styles().len(), 1);
}

/// A file that has only been opened: its properties are there without a click in it.
#[test]
fn it_opens_before_anything_is_changed() {
    let d = testdir::TempDir::new("side-early");
    let path = d.join("a.pptx");
    let (mut b, _) = bench(false, 1);
    b.app.convert_to(&path).unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    b.paint();
    assert!(b.app.slides().unwrap().editor.is_none(), "nobody asked for it");
    if !b.app.has_side_panel() {
        toggle(&mut b);
    }
    b.wait_for(|e| matches!(e, Event::Shared(shared::Message::Slides(..))));
    b.paint();
    assert!(b.app.slides().unwrap().editor.is_some() && b.app.side.parts.iter().any(|p| p.1.is_some()));
    assert_eq!(undo_steps(&mut b), 0);
    // One that comes when it is no longer the same file is left.
    let tab = &mut b.app.tabs[0];
    let asked = (tab.id, None);
    let View::Slides(v) = &mut tab.view else { panic!() };
    let e = v.editor.take().unwrap();
    b.app.read_to_edit_done(asked, e);
    assert!(b.app.slides().unwrap().editor.is_none());
}
/// Choosing again what is chosen already, in every control of every section, is not a change.
#[test]
fn what_was_chosen_already_changes_nothing() {
    use presentation::FillLook as F;
    let (mut b, ids) = bench(false, 2);
    let table = b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        e.set_fill(0, &ids[..1], &F::Solid(0xFF0000), 0.)?;
        e.set_fill(0, &ids[1..], &F::Solid(0x00FF00), 0.35)?;
        e.set_boxes(0, &[(ids[1], [300.25, 200.75, 41.3, 60.6])])?;
        e.write(0, ids[0], 0, BodyPos::default(), BodyPos::default(), "uno", &[])?;
        e.insert_table(0, 2, 2)
    });
    let table = table.unwrap();
    let mut tried = 0;
    for chosen in [vec![], vec![ids[0]], vec![ids[1]], ids.clone(), vec![table], vec![ids[0], table]] {
        choose(&mut b, &chosen);
        for s in sections(&b) {
            open(&mut b, s);
            let was = (undo_steps(&mut b), b.app.tabs[b.app.current].bytes().unwrap());
            let d = b.app.side.part(s).unwrap();
            let mut same = vec![];
            for c in d.rows_now().into_iter().flatten() {
                match c {
                    Control::Dropdown { id, options, selected, .. } | Control::List { id, options, selected, .. } if selected < options.len() => same.push(Act::Choose(id, selected as u16)),
                    Control::Tabs { id, options, selected } if selected < options.len() => same.push(Act::Choose(id, selected as u16)),
                    Control::Color { id, color: Some(c) } => same.push(Act::Color(id, Some(c))),
                    _ => {}
                }
            }
            tried += same.len();
            b.app.side_apply(s, HEAD, false, true);
            b.paint();
            assert_eq!(undo_steps(&mut b), was.0, "{s:?} as it is, with {}", chosen.len());
            for a in same {
                act(&mut b, s, a);
                assert_eq!(undo_steps(&mut b), was.0, "{s:?} {a:?} with {}", chosen.len());
                assert!(b.app.tabs[b.app.current].bytes().unwrap() == was.1, "{s:?} {a:?} with {}", chosen.len());
            }
        }
    }
    assert!(tried > 30, "{tried}");
}
