use super::*;
use render::Fonts;

fn texts(e: &mut Editor, i: usize) -> String {
    let p = e.page(i, &mut Fonts::default()).unwrap();
    p.texts.iter().map(|t| &*t.shape.text).collect::<Vec<_>>().join("|")
}

#[test]
fn footer_date_and_number_on_all_but_title() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    assert!(e.is_title_slide(0) && !e.is_title_slide(1));
    let p = Footer { date: Some(FooterDate::Auto(3)), number: true, text: Some("Curso <2026>".into()) };
    e.set_footer(&[0, 1, 2], &p, true).unwrap();
    assert_eq!(e.footer(0), Footer::default(), "not on the title slide");
    assert_eq!(e.footer(1), p);
    let t = texts(&mut e, 2);
    assert!(t.contains("Curso <2026>") && t.contains(&date_shown(3)), "{t}");
    assert!(t.split('|').any(|s| s == "3"), "slide number: {t}");
    // Saved as PowerPoint does, with the layout's idx.
    let b = e.bytes().unwrap();
    let mut q = Package::from_bytes(b).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.starts_with("ppt/slides/slide")).map(String::from).collect();
    let xs: Vec<String> = names.iter().map(|n| String::from_utf8(q.part(n).unwrap()).unwrap()).collect();
    assert_eq!(xs.iter().filter(|x| x.contains("type=\"ftr\"")).count(), 2);
    assert!(xs.iter().any(|x| x.contains("type=\"sldNum\" sz=\"half\" idx=\"12\"") && x.contains("type=\"slidenum\"") && x.contains("type=\"datetime3\"") && x.contains("Curso &lt;2026&gt;")));
    // Changed again: a fixed date and no number; undone in one step.
    let p2 = Footer { date: Some(FooterDate::Fixed("1 de enero".into())), number: false, text: None };
    e.set_footer(&[1, 2], &p2, false).unwrap();
    assert_eq!(e.footer(2), p2);
    assert!(texts(&mut e, 2).contains("1 de enero"));
    assert!(e.undo(false));
    assert_eq!(e.footer(2), p);
    assert!(e.undo(false));
    assert_eq!(e.footer(1), Footer::default());
}

#[test]
fn new_slides_have_the_footer_of_the_others() {
    let mut e = Editor::blank();
    let k = e.layout_with(&["title", "obj"]);
    let one = e.new_slide(Some(0), k).unwrap();
    assert_eq!(e.footer(one), Footer::default());
    let f = Footer { number: true, text: Some("Report".into()), ..Default::default() };
    e.set_footer(&[0, 1], &f, true).unwrap();
    // After the title slide, which has none, and at the end.
    assert_eq!(e.new_slide(Some(0), k).unwrap(), 1);
    let last = e.new_slide(Some(2), k).unwrap();
    assert_eq!((e.footer(0), e.footer(1), e.footer(last)), (Footer::default(), f.clone(), f));
    // In the same step.
    assert!(e.undo(false));
    assert_eq!(e.num(), 3);
}

/// LibreOffice writes the date and the footer with the letters of the first run of those of the
/// layout, and with its own when there is none.
#[test]
fn layouts_have_letters_for_the_date_and_the_footer() {
    let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("ppt/slideLayouts/slideLayout2.xml").unwrap()).unwrap();
    for kind in ["dt", "ftr"] {
        let s = x.split("<p:sp>").find(|s| s.contains(&format!("type=\"{kind}\""))).unwrap();
        assert!(s.contains("<a:t> </a:t></a:r>"), "{s}");
    }
}

/// Its master has no places for them: they were there and nobody saw them.
#[test]
fn a_drawing_shows_its_footer() {
    let mut e = Editor::blank_drawing();
    let f = Footer { date: Some(FooterDate::Auto(3)), number: true, text: Some("Curso".into()) };
    e.set_footer(&[0], &f, false).unwrap();
    assert_eq!(e.footer(0), f);
    let t = texts(&mut e, 0);
    assert_eq!(t, format!("{}|Curso|1", date_shown(3)));
    let (w, h) = e.size_of(0);
    let p = e.page(0, &mut Fonts::default()).unwrap();
    assert!(p.texts.iter().all(|t| t.x > 0. && t.x < w && t.y > h * 0.8 && t.y < h), "at the foot of the page");
}

/// With only the title slide there was nowhere to put it, and it was lost without a word.
#[test]
fn the_slides_to_come_have_the_footer_asked_for_with_only_a_title_slide() {
    let f = Footer { date: Some(FooterDate::Fixed("May <3>".into())), number: true, text: Some("Own &[title]".into()) };
    let mut e = Editor::blank();
    let k = e.layout_with(&["title", "obj"]);
    e.set_footer(&[0], &f, true).unwrap();
    assert_eq!((e.footer(0), e.footer_to_come()), (Footer::default(), f.clone()));
    // It is saved with the presentation, as PowerPoint does, and the title slide does not show it.
    let b = e.bytes().unwrap();
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let x = String::from_utf8(q.part("ppt/slideLayouts/slideLayout2.xml").unwrap()).unwrap();
    assert!(x.contains("<p:hf hdr=\"0\"/>") && x.contains("May &lt;3&gt;"), "{x}");
    let mut e2 = Editor::new(b).unwrap();
    assert!(!texts(&mut e2, 0).contains("May"));
    for e in [&mut e, &mut e2] {
        let one = e.new_slide(Some(0), k).unwrap();
        assert_eq!(e.footer(one), f);
        assert!(texts(e, one).contains("May <3>"));
        // Those others say what there is from then on.
        e.set_footer(&[0, 1], &Footer::default(), true).unwrap();
        let two = e.new_slide(Some(1), k).unwrap();
        assert_eq!(e.footer(two), Footer::default());
        for _ in 0..3 {
            assert!(e.undo(false));
        }
        assert_eq!((e.num(), e.footer_to_come()), (1, f.clone()));
    }
    // One step, and taken away by asking for none.
    assert!(e.undo(false));
    assert_eq!(e.footer_to_come(), Footer::default());
    let n = Footer { number: true, ..Default::default() };
    e2.set_footer(&[0], &n, true).unwrap();
    assert_eq!(e2.footer_to_come(), n);
    e2.set_footer(&[0], &Footer::default(), true).unwrap();
    assert_eq!(e2.footer_to_come(), Footer::default());
    let one = e2.new_slide(Some(0), k).unwrap();
    assert_eq!(e2.footer(one), Footer::default());
}
