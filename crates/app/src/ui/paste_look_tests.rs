use super::super::tests::Bench;
use super::*;
use crate::clip::{Memory, Offer, Ready, HTML};
use impress::Op;

const RED: [u32; 12] = [0x111111, 0xFFFFFF, 0x330000, 0xFFEEEE, 0xCC0000, 0xDD5500, 0xAA7700, 0x990033, 0x552200, 0x776600, 0x0000AA, 0x550055];

fn made(new: fn(&mut App)) -> Bench {
    let mut b = Bench::new();
    new(&mut b.app);
    b.wait();
    b.paint();
    b
}
fn red_deck() -> Bench {
    let mut b = made(App::new_presentation);
    b.app.prepare_slides().unwrap();
    b.app.slides().unwrap().editor.as_mut().unwrap().set_colors_and_fonts("x", RED, "Georgia", "Verdana").unwrap();
    b
}
fn copied(b: &mut Bench) -> Memory {
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    Memory(Some(Offer::new(s, b.app.take_extra())))
}
fn a_shape() -> Memory {
    let mut b = red_deck();
    let v = b.app.slides().unwrap();
    let id = v.editor.as_mut().unwrap().insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    v.sel = vec![id];
    b.paint();
    copied(&mut b)
}
fn all_parts(b: &mut Bench) -> String {
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    testdir::package::check("pasted", &bytes);
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    let names: Vec<String> = q.names().map(|n| n.to_string()).filter(|n| n.ends_with(".xml") && ["slides/slide", "word/document", "/drawings/", "/charts/", "/embeddings/"].iter().any(|k| n.contains(k))).collect();
    names.iter().map(|n| String::from_utf8_lossy(&q.part(n).unwrap()).into_owned()).collect()
}
/// Presses the button and one of what it offers.
fn choose(b: &mut Bench, m: &mut Memory, l: Look) {
    b.action(Action::PastedMenu);
    assert_eq!(b.action(Action::PastedAs(l)), Some(WindowCommand::Paste));
    b.app.paste_from(m);
    b.paint();
}
fn offered(b: &mut Bench) -> bool {
    b.paint();
    b.app.areas.iter().any(|z| z.1 == Action::PastedMenu)
}

#[test]
fn a_shape_in_the_four() {
    let mut m = a_shape();
    let parts = |b: &mut Bench| all_parts(b).to_lowercase();
    for new in [App::new_presentation as fn(&mut App), App::new_drawing, App::new_workbook, App::new_document] {
        let mut b = made(new);
        b.app.paste_from(&mut m);
        assert!(offered(&mut b));
        let x = parts(&mut b);
        assert!(x.contains("accent1") && !x.contains("cc0000"), "{x}");
        choose(&mut b, &mut m, Look::Source);
        let x = parts(&mut b);
        assert!(x.contains("cc0000") && x.matches("cc0000").count() < 6, "{x}");
        assert_eq!(b.app.pasting.last.as_ref().unwrap().now, Look::Source);
        // One step: before it there was nothing.
        b.app.make(Action::Undo);
        assert!(!offered(&mut b));
        let x = parts(&mut b);
        assert!(!x.contains("cc0000") && !x.contains("accent1"), "{x}");
        // Asked for before.
        b.app.make(Action::PasteAs(Look::Source));
        b.app.paste_from(&mut m);
        assert!(offered(&mut b) && parts(&mut b).contains("cc0000"));
        assert!(b.app.pasting.how.is_none());
        choose(&mut b, &mut m, Look::Here);
        assert!(!parts(&mut b).contains("cc0000"));
    }
}
#[test]
fn it_goes_away() {
    let mut m = a_shape();
    let mut b = made(App::new_document);
    b.app.paste_from(&mut m);
    assert!(offered(&mut b));
    b.app.key(Key::Char('a'), Mods::default(), Some("a"));
    assert!(!offered(&mut b));
    b.app.make(Action::Undo);
    assert!(!offered(&mut b));
    // Something else was copied since: what was pasted stays.
    let mut b = made(App::new_presentation);
    b.app.paste_from(&mut m);
    b.action(Action::PastedMenu);
    b.action(Action::PastedAs(Look::Source));
    b.app.paste_from(&mut Memory(Some(Offer::new("other".into(), None))));
    assert!(b.app.tabs[b.app.current].note.is_some());
    assert!(all_parts(&mut b).contains("accent1"));
    // Text alone has nothing to choose.
    let mut b = made(App::new_document);
    b.app.paste_from(&mut Memory(Some(Offer::new("other".into(), None))));
    assert!(!offered(&mut b));
}
#[test]
fn text_of_a_document() {
    let mut a = made(App::new_document);
    a.app.edit_word(|e, s| e.paste_text(s, "one\ntwo"));
    a.app.edit_word(|e, s| e.set_colors_and_fonts(s, "x", RED, "Georgia", "Verdana"));
    a.app.edit_word(|e, _| e.paragraphs_with((e.start(), e.start()), &document::edit::ParaFormat::Style("+heading 1".into())));
    a.app.make(Action::All);
    let mut m = copied(&mut a);
    let looks = |b: &mut Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        v.editor().unwrap().doc.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { p.chunks.first().map(|c| (p.logical().to_string(), c.prop.font.to_string(), c.prop.color.map(ooxml::theme::picked::plain))) } else { None }).filter(|x| !x.0.is_empty()).collect::<Vec<_>>()
    };
    let was = looks(&mut a);
    assert_eq!((was.len(), &*was[0].1), (2, "Georgia"));
    let mut b = made(App::new_document);
    b.app.paste_from(&mut m);
    b.paint();
    assert!(looks(&mut b).iter().all(|l| l.1 != "Georgia" && l.1 != "Verdana"));
    choose(&mut b, &mut m, Look::Source);
    assert_eq!(looks(&mut b), was);
    choose(&mut b, &mut m, Look::Text);
    let v = looks(&mut b);
    assert!(v.len() == 2 && v[0].1 == v[1].1 && v[0].2 == v[1].2, "{v:?}");
    choose(&mut b, &mut m, Look::Here);
    b.app.make(Action::Undo);
    assert_eq!(looks(&mut b), []);
    // Over what was selected, which is selected again.
    b.app.edit_word(|e, s| e.paste_text(s, "abcd"));
    b.app.make(Action::All);
    b.app.paste_from(&mut m);
    b.paint();
    choose(&mut b, &mut m, Look::Source);
    assert_eq!(looks(&mut b), was);
    // In the same document it is as it is there.
    a.app.paste_from(&mut m);
    a.paint();
    assert!(a.app.pasting.last.as_ref().is_none_or(|p| !p.choices.contains(&Look::Source)));
}
#[test]
fn text_of_a_slide() {
    let mut a = red_deck();
    a.app.impress_op(Op::TextBox);
    a.app.in_text(|e, i, t| e.write(i, t.shape, t.body, t.cur, t.cur, "hola", &[]));
    a.app.make(Action::All);
    let mut m = copied(&mut a);
    // Another presentation in the same window.
    a.app.new_presentation();
    a.wait();
    a.paint();
    a.app.impress_op(Op::TextBox);
    a.app.in_text(|e, i, t| e.write(i, t.shape, t.body, t.cur, t.cur, "abcd", &[]));
    a.app.make(Action::All);
    a.app.paste_from(&mut m);
    a.paint();
    let x = all_parts(&mut a);
    assert!(x.contains("hola") && !x.contains("abcd") && !x.contains("Verdana"), "{x}");
    choose(&mut a, &mut m, Look::Source);
    let x = all_parts(&mut a);
    assert!(x.matches("hola").count() == 1 && !x.contains("abcd") && x.contains("Verdana"), "{x}");
    choose(&mut a, &mut m, Look::Text);
    let x = all_parts(&mut a);
    assert!(x.matches("hola").count() == 1 && !x.contains("abcd") && !x.contains("Verdana"), "{x}");
    a.app.make(Action::Undo);
    assert!(all_parts(&mut a).contains("abcd"));
}
#[test]
fn whole_slides() {
    let mut a = red_deck();
    let mut m = copied(&mut a);
    let mut b = made(App::new_presentation);
    let masters = |b: &mut Bench| { let b = b.app.tabs[b.app.current].bytes().unwrap(); ooxml::Package::from_bytes(b).unwrap().names().filter(|n| n.to_lowercase().contains("slidemasters/") && n.ends_with(".xml")).count() };
    b.app.paste_from(&mut m);
    assert!(offered(&mut b));
    assert_eq!((b.app.slides().unwrap().num(), masters(&mut b)), (2, 2));
    choose(&mut b, &mut m, Look::Here);
    assert_eq!((b.app.slides().unwrap().num(), masters(&mut b)), (2, 1));
    choose(&mut b, &mut m, Look::Source);
    assert_eq!((b.app.slides().unwrap().num(), masters(&mut b)), (2, 2));
}
#[test]
fn cells_and_pages() {
    let html = "<table><tr><td style=\"font-weight:bold;background:#ff0000\">1</td><td>x</td></tr></table>";
    let mut m = Memory(Some(Offer::new("1\tx".into(), Some(Arc::new(Ready(HTML, Arc::new(html.as_bytes().to_vec())))))));
    let bold = |b: &mut Bench| b.app.appearance().unwrap().bold;
    let mut b = made(App::new_workbook);
    b.app.paste_from(&mut m);
    b.paint();
    assert!(bold(&mut b));
    choose(&mut b, &mut m, Look::Text);
    assert!(!bold(&mut b));
    choose(&mut b, &mut m, Look::Source);
    assert!(bold(&mut b));
    // In a document.
    let html = "<p><b>hola</b> <i>tú</i></p>";
    let mut m = Memory(Some(Offer::new("hola tú".into(), Some(Arc::new(Ready(HTML, Arc::new(html.as_bytes().to_vec())))))));
    let mut b = made(App::new_document);
    b.app.paste_from(&mut m);
    b.paint();
    let bold = |x: &str| x.contains("<w:b/>") || x.contains("<w:b ");
    let x = all_parts(&mut b);
    assert!(bold(&x), "{x}");
    choose(&mut b, &mut m, Look::Text);
    let x = all_parts(&mut b);
    assert!(x.contains("hola tú") && !bold(&x), "{x}");
}
#[test]
fn a_page_with_the_look_it_had() {
    let html = "<style>.c{text-align:center;font-size:20pt;font-family:Georgia}</style><p class=c>uno <b>dos</b></p>";
    let mut m = Memory(Some(Offer::new("uno dos".into(), Some(Arc::new(Ready(HTML, Arc::new(html.as_bytes().to_vec())))))));
    let mut b = made(App::new_document);
    b.app.paste_from(&mut m);
    b.paint();
    let p = b.app.pasting.last.as_ref().unwrap();
    assert_eq!((p.now, p.choices.clone()), (Look::Here, vec![Look::Source, Look::Here, Look::Text]));
    let x = all_parts(&mut b);
    assert!(x.contains("<w:b w:val=\"1\"/>") && !x.contains("Georgia") && !x.contains("w:val=\"40\""), "{x}");
    choose(&mut b, &mut m, Look::Source);
    let x = all_parts(&mut b);
    assert!(x.contains("<w:b w:val=\"1\"/>") && x.contains("Georgia") && x.contains("<w:sz w:val=\"40\"/>") && x.contains("<w:jc w:val=\"center\"/>"), "{x}");
    choose(&mut b, &mut m, Look::Here);
    assert!(!all_parts(&mut b).contains("Georgia"));
}
/// A chart of a sheet with other colours, in the three.
#[test]
fn a_chart_of_a_workbook() {
    let mut a = made(App::new_workbook);
    a.app.edit(|e, v| {
        e.set_colors_and_fonts(&mut v.workbook, "x", RED, "Georgia", "Verdana")?;
        let t = [["", "Norte"], ["ene", "3"], ["feb", "5"]];
        e.write(&mut v.workbook, 0, t.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect())?;
        e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range { f0: 0, c0: 0, f1: 2, c1: 1 }, ooxml::chart::preset::COLUMNS)
    });
    a.paint();
    a.app.sheet_view().unwrap().selected = Some(0);
    let mut m = copied(&mut a);
    for new in [App::new_presentation as fn(&mut App), App::new_workbook, App::new_document] {
        let mut b = made(new);
        b.app.paste_from(&mut m);
        b.paint();
        assert!(!all_parts(&mut b).to_lowercase().contains("cc0000"));
        choose(&mut b, &mut m, Look::Source);
        assert!(all_parts(&mut b).to_lowercase().contains("cc0000"));
    }
}
