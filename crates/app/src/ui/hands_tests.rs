//! What hands expect of a text: lists with the sign that is typed, the left margin, going back to the
//! last change and typing over.
use super::habits::{habit, Habit};
use super::tests::Bench;
use super::*;

const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ..NONE };

fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_lowercase().next().unwrap()) };
        b.app.key(k, NONE, (c != '\n').then(|| c.to_string()).as_deref());
    }
    b.paint();
}
fn press(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, None);
    b.paint();
}
fn writer(s: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.spell.autocorrect = true;
    b.app.spell.auto.rules.sentence_case = false;
    write(&mut b, s);
    b
}
fn view(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v
}
/// Each paragraph, with the mark of its list.
fn texts(b: &Bench) -> Vec<String> {
    let mut t = vec![];
    document::paragraphs(&view(b).editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(format!("{}{}", p.mark.as_ref().map_or(String::new(), |m| format!("{}>", m.text)), p.logical())));
    t
}
fn chosen(b: &Bench) -> String {
    view(b).copy()
}

#[test]
fn lists_with_the_sign_that_is_typed() {
    for (typed, marks) in [("1) ", ["1)", "2)"]), ("a) ", ["a)", "b)"]), ("a. ", ["a.", "b."]), ("i. ", ["i.", "ii."]), ("i) ", ["i)", "ii)"]), ("(a) ", ["(a)", "(b)"]), ("(1) ", ["(1)", "(2)"]), ("A) ", ["A)", "B)"]), ("1. ", ["1.", "2."])] {
        let mut b = writer(&format!("{typed}uno\ndos"));
        assert_eq!(texts(&b), [format!("{}>uno", marks[0]), format!("{}>dos", marks[1])], "{typed}");
        // Twice Enter leaves the list.
        write(&mut b, "\n\nfin");
        assert_eq!(texts(&b)[2], "fin", "{typed}");
    }
    // Its letter is not the first one of a sentence, but that of the text is.
    let mut b = writer("");
    b.app.spell.auto.rules.sentence_case = true;
    write(&mut b, "a) uno dos\n\ny a la vez");
    assert_eq!(texts(&b), ["a)>Uno dos", "Y a la vez"]);
    // The list is a step of its own.
    let mut b = writer("a) ");
    b.app.make(Action::Undo);
    assert_eq!(texts(&b), ["a) "]);
    // Not in the middle of a text, nor the initial of a name.
    for s in ["vaya a) ", "A. ", "b) ", "e. "] {
        assert_eq!(texts(&writer(s)), [s]);
    }
}
#[test]
fn a_list_goes_on_with_its_sign() {
    let mut b = writer("a) uno\n\nmedio\n");
    write(&mut b, "a) otra");
    assert_eq!(texts(&b), ["a)>uno", "medio", "a)>otra"]);
}

#[test]
fn the_next_number_goes_on_with_the_list_above() {
    // An exam: a question, its answers, something in the middle, and the next question.
    let mut b = writer("1) uno\n\nmedio\n");
    write(&mut b, "2) dos\ntres");
    assert_eq!(texts(&b), ["1)>uno", "medio", "2)>dos", "3)>tres"]);
    let mut b = writer("a) uno\ndos\n\nmedio\n");
    write(&mut b, "c) tres");
    assert_eq!(texts(&b), ["a)>uno", "b)>dos", "medio", "c)>tres"]);
    // It is a step of its own.
    let mut b = writer("1. uno\n\nmedio\n");
    write(&mut b, "2. ");
    b.app.make(Action::Undo);
    assert_eq!(texts(&b), ["1.>uno", "medio", "2. "]);
    // Neither another number, nor with another sign.
    for s in ["4) ", "2. ", "(2) "] {
        let mut b = writer("1) uno\n\nmedio\n");
        write(&mut b, s);
        assert_eq!(texts(&b)[2], s);
    }
}

/// A point of the left margin beside a text.
fn beside(b: &Bench, what: &str) -> (f32, f32) {
    let v = view(b);
    let (i, t) = v.pages.iter().enumerate().find_map(|(i, g)| Some((i, g.texts.iter().find(|t| t.shape.text.contains(what))?))).unwrap();
    let c = v.to_screen(i, [t.x, t.y, t.w, t.h]);
    (c[0] - 20., c[1] + c[3] / 2.)
}
fn click(b: &mut Bench, (x, y): (f32, f32), m: Mods, times: u32) {
    for n in 1..=times {
        b.app.press(x, y, m, n);
        b.app.release(x, y);
    }
    b.paint();
}
#[test]
fn the_left_margin_chooses_lines_and_paragraphs() {
    let long = "palabra ".repeat(30);
    let mut b = writer(&format!("primero\n{long}fin\núltimo"));
    let at = beside(&b, "primero");
    click(&mut b, at, NONE, 1);
    assert_eq!(chosen(&b), "primero");
    let line = beside(&b, "palabra");
    click(&mut b, line, NONE, 1);
    let one = chosen(&b);
    assert!(one.starts_with("palabra") && !one.contains("fin") && one.len() < long.len(), "{one}");
    click(&mut b, line, NONE, 2);
    assert_eq!(chosen(&b), format!("{long}fin"));
    click(&mut b, line, NONE, 3);
    assert_eq!(chosen(&b), format!("primero\n{long}fin\núltimo"));
    // With Shift, up to there.
    let last = beside(&b, "último");
    click(&mut b, line, NONE, 1);
    click(&mut b, last, SHIFT, 1);
    assert_eq!(chosen(&b), format!("{long}fin\núltimo"));
    // Dragged, whole lines one way and the other.
    b.app.press(line.0, line.1, NONE, 1);
    b.app.move_to(last.0, last.1);
    assert_eq!(chosen(&b), format!("{long}fin\núltimo"));
    b.app.move_to(at.0, at.1);
    assert_eq!(chosen(&b), format!("primero\n{one}"));
    b.app.release(at.0, at.1);
    // What is chosen is typed over.
    click(&mut b, last, NONE, 1);
    write(&mut b, "x");
    assert_eq!(texts(&b)[2], "x");
}
/// A picture or a box that goes into the margin is still what a click takes.
#[test]
fn what_is_in_the_margin_is_taken() {
    use document::edit::{NewShape, ShapeKind};
    let lines = "palabra\n".repeat(12);
    for (kind, text) in [(ShapeKind::TextBox, "caja"), (ShapeKind::Rectangle, "")] {
        for (x, w) in [(20., 40.), (20., 120.)] {
            let mut b = writer(&lines);
            let f = NewShape { kind, fill: Some(0xFF00), shape_outline: Some((1., 0)), text: text.into(), width: w, height: 40., x: Some(x), y: 40. };
            b.app.edit_word(|e, _| e.insert_shape((e.start(), e.start()), &f));
            press(&mut b, Key::Esc, NONE);
            press(&mut b, Key::Esc, NONE);
            let at = beside(&b, "palabra");
            click(&mut b, at, NONE, 1);
            assert_eq!(chosen(&b), "palabra");
            assert!(!b.app.object_selected());
            let c = view(&b).object_places()[0];
            assert!(c[0] < at.0, "it is in the margin: {c:?} {at:?}");
            // In it, and at the very edge.
            for x in [c[0] + 15., c[0] + 2.] {
                click(&mut b, at, NONE, 1);
                b.app.press(x, c[1] + c[3] / 2., NONE, 1);
                b.app.release(x, c[1] + c[3] / 2.);
                b.paint();
                assert!(b.app.object_selected() && chosen(&b).is_empty(), "{kind:?} {w} {x}");
            }
            // And under it, the line.
            click(&mut b, (c[0] + 15., c[1] + c[3] + 30.), NONE, 1);
            assert_eq!(chosen(&b), "palabra");
        }
    }
}
#[test]
fn beside_a_table_its_rows() {
    let mut b = writer("antes\n");
    b.app.make(Action::Table(2, 2));
    for s in ["uno", "dos", "tres", "cuatro"] {
        write(&mut b, s);
        press(&mut b, Key::Tab, NONE);
    }
    let at = beside(&b, "uno");
    click(&mut b, at, NONE, 1);
    assert_eq!(chosen(&b), "uno\tdos");
}
#[test]
fn back_to_the_last_change() {
    let mut b = writer("uno\ndos\ntres");
    let at = |b: &Bench| {
        let (v, p) = (view(b), view(b).cursor_pos().unwrap());
        (v.editor().unwrap().paragraph(p.p).unwrap().logical(), p.i)
    };
    press(&mut b, Key::Home, Mods { ctrl: true, ..NONE });
    press(&mut b, Key::F5, SHIFT);
    assert_eq!(at(&b), ("tres".into(), 4));
    press(&mut b, Key::F5, SHIFT);
    assert_eq!(at(&b), ("dos".into(), 3));
    press(&mut b, Key::F5, SHIFT);
    press(&mut b, Key::F5, SHIFT);
    assert_eq!(at(&b), ("tres".into(), 4));
    // The paragraph is gone, and it is not gone to.
    b.app.make(Action::All);
    press(&mut b, Key::Delete, NONE);
    press(&mut b, Key::F5, SHIFT);
    assert_eq!(at(&b).1, 0);
    assert!(b.app.dialog.is_none());
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.make(habit(Habit::LastChange));
    assert!(b.app.tabs[0].note.is_some());
}
/// What was changed is not there any more, and in its place there is a letter of two bytes.
#[test]
fn the_last_change_was_inside_a_letter() {
    let mut b = writer("ú");
    press(&mut b, Key::Home, NONE);
    write(&mut b, "a");
    b.app.make(Action::Undo);
    for _ in 0..3 {
        press(&mut b, Key::F5, SHIFT);
        press(&mut b, Key::Left, Mods { ctrl: true, ..NONE });
        press(&mut b, Key::Right, NONE);
        write(&mut b, "é");
        b.app.make(Action::Undo);
    }
    assert_eq!(texts(&b), ["ú"]);
}
#[test]
fn insert_types_over() {
    let mut b = writer("casa niño");
    b.app.spell.autocorrect = false;
    press(&mut b, Key::Home, NONE);
    press(&mut b, Key::Insert, NONE);
    let said = |b: &Bench| b.app.areas.iter().any(|a| a.1 == habit(Habit::Overtype));
    assert!(said(&b));
    write(&mut b, "pero");
    assert_eq!(texts(&b), ["pero niño"]);
    // All that was typed in a row is undone at once.
    b.app.make(Action::Undo);
    assert_eq!(texts(&b), ["casa niño"]);
    b.app.make(Action::Redo);
    // Past the end it goes on, and what is selected goes as always.
    press(&mut b, Key::End, NONE);
    write(&mut b, "s\n");
    assert_eq!(texts(&b), ["pero niños", ""]);
    press(&mut b, Key::Insert, NONE);
    assert!(!said(&b));
    press(&mut b, Key::Home, Mods { ctrl: true, ..NONE });
    write(&mut b, "x");
    assert_eq!(texts(&b)[0], "xpero niños");
}
