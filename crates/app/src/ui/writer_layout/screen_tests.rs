use super::super::super::shared::panes::tests::long;
use super::super::super::tests::Bench;
use super::*;

fn doc(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v
}
fn wl(a: Am) -> Action {
    Action::WriterLayout(a)
}
fn seen(b: &Bench) -> String {
    doc(b).pages.iter().flat_map(|p| &p.texts).map(|t| &*t.shape.text).collect()
}
fn key(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
}

#[test]
fn codes_in_place_of_what_they_show() {
    let mut b = long(3);
    key(&mut b, Key::End);
    b.app.make(Action::Writer(crate::ui::writer::Extra::TextField(2)));
    b.app.paste("zz");
    let (paper, bytes) = (seen(&b), doc(&b).editor().unwrap().version());
    assert!(!paper.contains("DATE"));
    b.app.key(Key::F9, Mods { alt: true, ..Default::default() }, None);
    b.paint();
    assert!(seen(&b).contains("{ DATE"), "{}", seen(&b));
    // Over it in one step, and it is chosen whole before it is deleted.
    key(&mut b, Key::Left);
    key(&mut b, Key::Left);
    let end = doc(&b).current_selection().unwrap().1.i;
    key(&mut b, Key::Left);
    let from = doc(&b).current_selection().unwrap().1.i;
    let long = doc(&b).editor().unwrap().doc.codes(doc(&b).current_selection().unwrap().1.p)[0].clone();
    assert_eq!((from, end), (long.from, long.until));
    assert!(end > from);
    key(&mut b, Key::Right);
    key(&mut b, Key::Backspace);
    let s = doc(&b).current_selection().unwrap();
    assert_eq!((s.0.i, s.1.i, doc(&b).editor().unwrap().version()), (from, end, bytes));
    key(&mut b, Key::Backspace);
    b.paint();
    assert!(!seen(&b).contains("DATE"));
    b.app.make(Action::Undo);
    b.paint();
    assert!(seen(&b).contains("{ DATE"));
    // Printed, it is as always.
    b.app.as_printed();
    assert_eq!(seen(&b), paper);
    b.paint();
    assert!(seen(&b).contains("{ DATE"));
    b.action(wl(Am::AllCodes));
    b.paint();
    assert_eq!(seen(&b), paper);
}
#[test]
fn without_pages_as_wide_as_the_window() {
    let mut b = long(200);
    let all = seen(&b);
    let paper: Vec<(f32, f32)> = doc(&b).pages.iter().map(|p| (p.width, p.height)).collect();
    b.app.wheel(0., 2500., Mods::default());
    b.paint();
    b.action(wl(Am::WebView));
    b.paint();
    let v = doc(&b);
    assert_eq!(seen(&b), all);
    assert!((v.pages[0].width * v.k() - b.app.content[2]).abs() < 2., "{} {:?}", v.pages[0].width * v.k(), b.app.content);
    // One line after another, over the cuts too.
    let y: Vec<f64> = v.pages.iter().enumerate().flat_map(|(i, p)| p.texts.iter().filter(|t| t.shape.text.starts_with("Línea")).map(move |t| (i, t.y))).map(|(i, y)| (v.origin(i).1 + y * v.k()) as f64).collect();
    let step = y[1] - y[0];
    assert!(y.len() == 200 && y.windows(2).all(|w| (w[1] - w[0] - step).abs() < 1.), "{step} {y:?}");
    // Where it was, more or less, and written there; there is nothing to go to at the side.
    assert!(b.app.bar(true).unwrap().0 > 1000.);
    let (x, _, whole) = b.app.bar(false).unwrap();
    assert!(x == 0. && whole <= b.app.content[2] as f64 + 1.);
    b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
    b.app.paste(" último");
    b.paint();
    assert!(seen(&b).ends_with("último") && doc(&b).cursor().is_some());
    // What asks for pages has them.
    b.app.as_printed();
    assert_eq!(doc(&b).pages.iter().map(|p| (p.width, p.height)).collect::<Vec<_>>(), paper);
    b.paint();
    assert!(doc(&b).pages[0].width != paper[0].0);
    b.action(Action::Shared(crate::ui::shared::Cmd::Reading(crate::ui::shared::reading::ReadOp::Toggle)));
    b.paint();
    assert_eq!(doc(&b).pages.len(), paper.len());
    key(&mut b, Key::Esc);
    b.paint();
    assert!(b.app.is_web() && doc(&b).pages[0].width != paper[0].0);
    // Seen whole, it has pages again.
    b.action(wl(Am::WebView));
    b.paint();
    assert!(!b.app.is_web() && doc(&b).pages.len() == paper.len());
}
/// At the end of the text, far from the foot of its page: the view goes there with the cursor.
#[test]
fn a_note_being_written_is_still_seen() {
    let mut b = long(200);
    b.app.make(Action::Writer(crate::ui::writer::Extra::Note(false)));
    b.app.paste("la nota");
    b.paint();
    assert!(doc(&b).cursor_in_sight());
    for _ in 0..2 {
        b.action(wl(Am::WebView));
        b.paint();
        assert!(doc(&b).cursor_in_sight(), "web: {}", b.app.is_web());
    }
    // One that was not seen moves nothing.
    b.app.wheel(0., 4000., Mods::default());
    b.paint();
    assert!(!doc(&b).cursor_in_sight());
    b.action(wl(Am::WebView));
    b.paint();
    assert!(!doc(&b).cursor_in_sight());
}
#[test]
fn it_follows_the_window_and_the_zoom() {
    let mut b = long(60);
    b.action(wl(Am::WebView));
    b.paint();
    let w = doc(&b).pages[0].width;
    b.app.wheel(0., -1., Mods { ctrl: true, ..Default::default() });
    b.paint();
    let v = doc(&b);
    assert!(v.pages[0].width != w && (v.pages[0].width * v.k() - b.app.content[2]).abs() < 2.);
    // Two panes, one text.
    b.action(Action::Shared(crate::ui::shared::Cmd::Split));
    b.paint();
    b.paint();
    assert!(b.app.other_pane().is_some() && doc(&b).is_web());
    // A header needs its page.
    b.app.enter_edge(false, true);
    b.paint();
    assert!(!b.app.is_web());
}
