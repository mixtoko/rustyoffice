use super::super::super::shared::panes::tests::long;
use super::super::super::tests::Bench;
use super::*;
use crate::ui::writer::Extra;

fn doc(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v
}
fn hide(b: &mut Bench, on: bool) {
    b.app.writer_layout.no_blank = Some(on);
    b.paint();
}
/// Where a word is on the screen: lines are found by their number.
fn at(b: &Bench, s: &str) -> (f32, f32) {
    let v = doc(b);
    let (i, t) = v.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.texts.iter().find(|t| *t.shape.text == *s)?))).unwrap();
    let (x, y) = v.origin(i);
    (x + (t.x + 1.) * v.k(), y + (t.y + t.h / 2.) * v.k())
}
fn chosen(b: &Bench) -> String {
    doc(b).copy()
}

#[test]
fn the_text_goes_on_from_page_to_page() {
    let mut b = long(200);
    let pages: Vec<(f32, usize, String)> = doc(&b).pages.iter().map(|p| (p.height, p.commands.len(), p.label.clone())).collect();
    let long_bar = b.app.bar(true).unwrap().2;
    hide(&mut b, true);
    assert!(b.app.bar(true).unwrap().2 < long_bar * 0.9);
    // The last line of a page and the first of the next, nearly together.
    let v = doc(&b);
    let (last, first) = (v.pages[0].texts.last().unwrap().shape.text.to_string(), v.pages[1].texts[4].shape.text.to_string());
    b.app.wheel(0., (at(&b, &first).1 - 300.) as f64, Mods::default());
    b.paint();
    let (a, c) = (at(&b, &last), at(&b, &first));
    let step = doc(&b).pages[1].texts[5].y - doc(&b).pages[1].texts[0].y;
    assert!(c.1 - a.1 > 0. && c.1 - a.1 < (step + 50.) * doc(&b).k(), "{a:?} {c:?}");
    // A click goes where it is seen, and the mouse chooses through both.
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, Mods::default(), 1);
    b.app.move_to(c.0 + 300., c.1);
    b.paint();
    b.app.release(c.0 + 300., c.1);
    assert_eq!(chosen(&b).trim_end().lines().collect::<Vec<_>>(), [&*last, &*format!("Línea número {first}")]);
    // Down and up with the keys, always in sight.
    b.click(a.0, a.1);
    assert_eq!(doc(&b).cursor_page(), 1);
    b.key(Key::Down, false);
    assert!(doc(&b).cursor_page() == 2 && doc(&b).cursor_in_sight());
    for _ in 0..60 {
        b.key(Key::Down, false);
        assert!(doc(&b).cursor_in_sight());
    }
    b.key(Key::PageDown, false);
    assert!(doc(&b).cursor_in_sight());
    // What is found is seen.
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    let v = b.app.vw_layout().unwrap();
    v.find("Línea número 150");
    b.paint();
    let y = at(&b, "150").1;
    assert!(y > b.app.content[1] && y < b.app.content[1] + b.app.content[3], "{y}");
    // Neither the pages nor what is printed are others.
    b.app.as_printed();
    assert_eq!(doc(&b).pages.iter().map(|p| (p.height, p.commands.len(), p.label.clone())).collect::<Vec<_>>(), pages);
    hide(&mut b, false);
    assert_eq!(b.app.bar(true).unwrap().2, long_bar);
}
#[test]
fn a_header_and_a_note() {
    let mut b = long(200);
    b.app.enter_edge(false, true);
    b.app.paste("Cabecera\nde\ntres\ncuatro\ncinco líneas");
    b.app.make(Action::Writer(Extra::ExitHeaderFooter));
    b.app.make(Action::Writer(Extra::Note(false)));
    b.app.paste("la nota");
    hide(&mut b, true);
    let g = &doc(&b).pages[0];
    let (top, bottom) = g.between_edges();
    let y = |s: &str| g.texts.iter().find(|t| *t.shape.text == *s).unwrap();
    // The header is long, and goes whole; the note stays.
    assert!(top > g.margin[0] && top >= y("cinco").y + y("cinco").h - 0.1 && top <= y("0").y, "{top}");
    assert!(bottom >= y("nota").y + y("nota").h);
    assert!(doc(&b).cursor_in_sight());
    // The header is written with its margin in sight, and then it hides again.
    b.app.enter_edge(false, true);
    b.paint();
    assert!(!doc(&b).hides_blank() && doc(&b).cursor_in_sight() && !doc(&b).story_boxes().is_empty());
    let (x, y) = at(&b, "5");
    b.click(x, y);
    assert!(doc(&b).hides_blank() && !doc(&b).editing_story());
    let s = doc(&b).current_selection().unwrap().1;
    assert_eq!(doc(&b).editor().unwrap().logical(s.p), "Línea número 5");
    // With nothing in the headers, a page that is written on goes on as it was.
    b.app.paste("más ");
    b.paint();
    assert!(doc(&b).hides_blank() && doc(&b).cursor_in_sight());
}
#[test]
fn twice_between_two_pages() {
    let mut b = long(200);
    b.app.writer_layout.no_blank = Some(false);
    b.app.wheel(0., 700., Mods::default());
    b.paint();
    for on in [true, false] {
        let v = doc(&b);
        let (x, _) = v.origin(1);
        let area = b.app.content;
        let y = (0..area[3] as usize).map(|i| area[1] + i as f32).find(|y| v.on_blank(x + 50., *y)).unwrap();
        let was = v.current_selection();
        b.app.move_to(x + 50., y);
        b.app.press(x + 50., y, Mods::default(), 2);
        b.app.release(x + 50., y);
        b.paint();
        assert_eq!((doc(&b).hides_blank(), doc(&b).current_selection()), (on, was));
    }
    // And the order, that says when it is not seen.
    b.action(Action::WriterLayout(Am::Blank));
    b.paint();
    assert!(doc(&b).hides_blank());
    b.app.make(Action::WriterLayout(Am::WebView));
    b.paint();
    assert!(!doc(&b).hides_blank());
    b.app.make(Action::WriterLayout(Am::WebView));
    b.paint();
    assert!(doc(&b).hides_blank());
}
