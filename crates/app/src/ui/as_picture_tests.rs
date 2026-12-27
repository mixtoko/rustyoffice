use super::super::tests::Bench;
use super::*;
use crate::clip::{Memory, Offer, Ready, HTML};

struct Rubbish;
impl clip::Render for Rubbish {
    fn formats(&self) -> Vec<&'static str> {
        vec![HTML, clip::PNG, clip::SHAPES]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        Some(match mime {
            HTML => b"<table><tr><td".to_vec(),
            clip::PNG => b"no".to_vec(),
            _ => b"RO-WRITER\0rubbish".to_vec(),
        })
    }
}
fn document() -> Bench {
    let mut b = Bench::new();
    b.app.new_document();
    b.wait();
    b.paint();
    b
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
fn paste(b: &mut Bench, m: &mut Memory) {
    let a = Action::Shared(shared::Cmd::Object(embedded::Op::Picture));
    assert_eq!(b.action(a), Some(WindowCommand::Paste));
    b.app.paste_from(m);
    b.paint();
}
/// Text of the document, and its pictures with their size in points.
fn there(b: &mut Bench) -> (String, Vec<(f32, f32)>) {
    let Some(View::Word(v)) = b.app.view() else { panic!("not a document") };
    let e = v.editor().unwrap();
    let mut pictures = vec![];
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| pictures.extend(p.chunks.iter().filter_map(|c| match &c.content {
        document::RunContent::Object(o) if matches!(o.drawing, document::Drawing::Image { .. }) => Some((o.width, o.height)),
        _ => None,
    })));
    (document::export::plain_text(&e.doc), pictures)
}

#[test]
fn text_cells_and_a_picture() {
    let html = |h: &str, t: &str| Memory(Some(Offer::new(t.into(), Some(Arc::new(Ready(HTML, Arc::new(h.as_bytes().to_vec())))))));
    let mut b = document();
    write(&mut b, "ab");
    paste(&mut b, &mut Memory(Some(Offer::new("una línea\notra".into(), None))));
    let (t, one) = there(&mut b);
    assert!(!t.contains("línea") && one.len() == 1 && one[0].0 < 100. && one[0].1 > 15., "{t} {one:?}");
    // A single step to undo.
    b.app.make(Action::Undo);
    assert_eq!(there(&mut b).1.len(), 0);
    assert!(there(&mut b).0.contains("ab"));
    let rows: String = (0..6).map(|i| format!("<tr><td>celda {i}</td><td>{i}</td></tr>")).collect();
    paste(&mut b, &mut html(&format!("<table>{rows}</table>"), "celda 0\t0"));
    let (t, v) = there(&mut b);
    assert!(!t.contains("celda") && v.len() == 1 && v[0].1 > 60., "{t} {v:?}");
    // Next time it is pasted as always.
    b.app.paste_from(&mut html("<p>normal</p>", "normal"));
    assert!(there(&mut b).0.contains("normal"));
    // As it was written, and not wider than the text.
    let long = "palabra ".repeat(300);
    paste(&mut b, &mut Memory(Some(Offer::new(long, None))));
    let v = there(&mut b).1;
    assert!(v.last().unwrap().0 <= 500. && v.last().unwrap().1 > 100., "{v:?}");
    // The file has them.
    let bytes = b.app.tabs[0].bytes().unwrap();
    testdir::package::check("pasted as pictures", &bytes);
    let mut q = ooxml::Package::from_bytes(odf::text::to_docx(&odf::text::from_docx(&bytes).unwrap().bytes).unwrap().bytes).unwrap();
    let d = document::Document::from_package(&mut q).unwrap();
    let mut n = 0;
    document::paragraphs(&d.sections[0].blocks, &mut |p| n += p.chunks.iter().filter(|c| matches!(&c.content, document::RunContent::Object(_))).count());
    assert_eq!(n, v.len());
}
#[test]
fn what_is_copied_here_with_its_look() {
    let mut b = document();
    write(&mut b, "grande");
    b.app.make(Action::All);
    b.app.make(Action::Bold);
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    let mut m = Memory(Some(Offer::new(s, b.app.take_extra())));
    b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
    paste(&mut b, &mut m);
    let (t, v) = there(&mut b);
    assert_eq!((t.matches("grande").count(), v.len()), (1, 1));
}
#[test]
fn nothing_and_too_much() {
    let mut b = document();
    paste(&mut b, &mut Memory(None));
    assert!(there(&mut b).1.is_empty() && !b.app.shared.as_picture);
    let start = std::time::Instant::now();
    paste(&mut b, &mut Memory(Some(Offer::new("x\n".repeat(20_000), None))));
    assert!(there(&mut b).1.is_empty() && b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("demasiado largo")), "{:?}", b.app.tabs[0].note);
    assert!(start.elapsed().as_secs() < 60);
    // A page that is not one.
    let mut m = Memory(Some(Offer::new("a".into(), Some(Arc::new(Rubbish)))));
    paste(&mut b, &mut m);
    assert!(there(&mut b).1.len() <= 1);
}
