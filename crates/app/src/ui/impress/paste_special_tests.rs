use super::*;
use crate::clip::{Memory, Offer, Render};
use crate::ui::dialog::Act;
use crate::ui::tests::Bench;

/// What another program copies: a text and its formats.
struct Given(Vec<(&'static str, Vec<u8>)>);
impl Render for Given {
    fn formats(&self) -> Vec<&'static str> {
        self.0.iter().map(|f| f.0).collect()
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        self.0.iter().find(|f| f.0 == mime).map(|f| f.1.clone())
    }
}
fn offer(t: &str, f: Vec<(&'static str, Vec<u8>)>) -> Arc<Offer> {
    Offer::new(t.into(), Some(Arc::new(Given(f))))
}
fn copy(b: &mut Bench) -> Arc<Offer> {
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    Offer::new(s, b.app.take_extra())
}
/// Asks as what to paste it: what is offered.
fn ask(b: &mut Bench, o: &Arc<Offer>) -> Vec<Kind> {
    let kinds = b.app.kinds_there(&mut Memory(Some(o.clone())));
    assert_eq!(b.app.make(super::super::deck::deck(DeckCmd::PasteSpecial)), Some(WindowCommand::Paste));
    b.app.paste_from(&mut Memory(Some(o.clone())));
    b.paint();
    kinds
}
/// The same, and pastes it as `k`.
fn paste(b: &mut Bench, o: &Arc<Offer>, k: Kind) {
    let n = ask(b, o).iter().position(|x| *x == k).unwrap_or_else(|| panic!("{k:?} is not there"));
    b.app.dialog_action(Act::Choose(LIST, n as u16));
    b.app.dialog_action(Act::Accept);
    let a = b.app.shared.chosen.take().unwrap();
    assert_eq!(b.app.make(a), Some(WindowCommand::Paste));
    b.app.paste_from(&mut Memory(Some(o.clone())));
    b.paint();
}
fn deck() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b
}
fn png() -> Vec<u8> {
    clip::encode_png(&image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255]))).unwrap()
}
fn xml(b: &mut Bench) -> String {
    let mut q = ooxml::Package::from_bytes(b.app.tabs[b.app.current].bytes().unwrap()).unwrap();
    String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap()
}

#[test]
fn a_table_of_another_program() {
    let html = b"<table><tr><td><b>Zona</b></td><td>1</td></tr><tr><td>Sur</td><td>2</td></tr></table>".to_vec();
    let o = offer("Zona\t1\nSur\t2\n", vec![(clip::HTML, html), (clip::PNG, png())]);
    let mut b = deck();
    assert_eq!(ask(&mut b, &o), [Kind::Table, Kind::Sheet, Kind::Picture, Kind::Letters, Kind::Plain]);
    b.app.dialog = None;
    paste(&mut b, &o, Kind::Table);
    assert_eq!(xml(&mut b).matches("<a:tbl>").count(), 1);
    paste(&mut b, &o, Kind::Picture);
    assert_eq!(xml(&mut b).matches("<p:pic>").count(), 1);
    paste(&mut b, &o, Kind::Plain);
    let s = xml(&mut b);
    assert!(s.matches("<a:tbl>").count() == 1 && s.matches("Zona").count() == 2 && s.matches("b=\"1\"").count() <= 1, "{s}");
    b.app.slides().unwrap().leave_text();
    paste(&mut b, &o, Kind::Sheet);
    assert_eq!(xml(&mut b).matches("<p:oleObj").count(), 2, "one object, in its two ways: {:?}", b.app.tabs[0].note);
    // The next ordinary paste does not ask.
    assert!(b.app.shared.special.is_none() && b.app.dialog.is_none());
}

#[test]
fn shapes_of_here_as_letters_or_as_a_picture() {
    let mut b = deck();
    let id = b.app.slides().unwrap().shapes().iter().find(|f| f.text.is_some()).unwrap().id;
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "Un gato", &[])?;
        v.sel = vec![id];
        Ok(())
    });
    b.paint();
    let o = copy(&mut b);
    let before = b.app.slides().unwrap().shapes().len();
    assert_eq!(ask(&mut b, &o)[..2], [Kind::Shapes, Kind::Picture]);
    b.app.dialog = None;
    paste(&mut b, &o, Kind::Shapes);
    let s = xml(&mut b);
    assert_eq!((s.matches("Un gato").count(), b.app.slides().unwrap().shapes().len()), (2, before + 1));
    paste(&mut b, &o, Kind::Plain);
    let v = b.app.slides().unwrap();
    assert!(v.text.is_some() && v.copied_text() == Some("Un gato"), "{:?}", v.copied_text());
    v.leave_text();
    paste(&mut b, &o, Kind::Picture);
    assert_eq!(xml(&mut b).matches("<p:pic>").count(), 1);
}

#[test]
fn slides_with_one_design_or_the_other() {
    let mut b = deck();
    b.app.slides().unwrap().sel.clear();
    let o = copy(&mut b);
    assert_eq!(ask(&mut b, &o), [Kind::Slides(true), Kind::Slides(false), Kind::Picture]);
    b.app.dialog = None;
    paste(&mut b, &o, Kind::Slides(false));
    let v = b.app.slides().unwrap();
    assert_eq!((v.num(), v.editor.as_ref().unwrap().masters().iter().filter(|m| m.class == presentation::edit::MasterKind::Master).count()), (2, 1));
    assert!(!b.app.values_only);
}

#[test]
fn nothing_or_something_else() {
    let mut b = deck();
    let none = Offer::new(String::new(), None);
    assert!(ask(&mut b, &none).is_empty() && b.app.dialog.is_none() && b.app.tabs[0].note.is_some());
    // What was there when it was asked is not there any more.
    let o = offer("a\tb", vec![(clip::HTML, b"<table><tr><td>a</td><td>b</td></tr></table>".to_vec())]);
    b.app.shared.special = Some(Special::As(Kind::Table));
    let before = b.app.slides().unwrap().shapes().len();
    b.app.paste_from(&mut Memory(Some(Offer::text("other"))));
    b.paint();
    assert_eq!(b.app.slides().unwrap().shapes().len(), before);
    // The notes only take letters.
    b.app.slides().unwrap().notes_field = Some(Default::default());
    assert_eq!(ask(&mut b, &o), [Kind::Plain]);
}
