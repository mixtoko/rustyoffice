use super::*;
use ooxml::font_features::Group;
use crate::edit_tests::{editor_with, texts};
use crate::layout_tests::{p, reread};

fn align(e: &Editor) -> Align {
    let v: Vec<Align> = e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.prop.align) } else { None }).collect();
    v[0]
}

#[test]
fn the_last_line_of_a_justified_paragraph() {
    let mut e = editor_with(&p("Texto"));
    let all = (e.start(), e.final_());
    let steps = [(Align::JustifiedAll, "<w:jc w:val=\"distribute\"/>"), (Align::JustifiedCenter, "ro:last=\"center\""), (Align::Justified, "<w:jc w:val=\"both\"/>"), (Align::Center, "<w:jc w:val=\"center\"/>")];
    for (a, written) in steps {
        e.paragraphs_with(all, &ParaFormat::Align(a)).unwrap();
        assert_eq!(align(&e), a);
        let (again, x) = reread(&mut e, "word/document.xml");
        assert!(x.contains(written), "{x}");
        assert_eq!(align(&again), a);
        testdir::package::check("last-line", &e.bytes().unwrap());
    }
    for (a, _) in steps[..3].iter().rev() {
        e.undo(false).unwrap();
        assert_eq!(align(&e), *a);
    }
    e.undo(true).unwrap();
    assert_eq!((align(&e), texts(&e)), (Align::JustifiedCenter, vec!["Texto".to_string()]));
}

fn letters(e: &Editor) -> PropC {
    let Block::Paragraph(p) = &e.doc.sections[0].blocks[0] else { panic!() };
    p.chunks[0].prop.as_ref().clone()
}
fn run(rpr: &str) -> String {
    format!("<w:p><w:r><w:rPr>{rpr}</w:rPr><w:t>Texto 12</w:t></w:r></w:p>")
}
const NEW: &str = "xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";

#[test]
fn what_the_font_is_asked_for_goes_in_the_words_of_word() {
    let mut e = editor_with(&p("Texto"));
    let all = (e.start(), e.final_());
    e.format_value(all, &[CharFormat::Features(Group::Figures, "onum".into()), CharFormat::Features(Group::Ligatures, "liga=1&clig=1&dlig".into()), CharFormat::Features(Group::Sets, "ss01&ss12".into()), CharFormat::Features(Group::Other, "smcp".into())]).unwrap();
    assert_eq!(letters(&e).features.as_deref(), Some("dlig&onum&ss01&ss12&smcp"));
    let (again, x) = reread(&mut e, "word/document.xml");
    for t in ["w14:val=\"oldStyle\"/>", "w14:val=\"standardContextualDiscretional\"/>", "<w14:styleSet w14:id=\"1\"/><w14:styleSet w14:id=\"12\"/>", "w:val=\"smcp\"/>"] {
        assert!(x.contains(t), "{t}: {x}");
    }
    let root = &x[..x.find("<w:body").unwrap()];
    assert!(root.contains("Ignorable=") && root.contains("w14") && root.contains("xmlns:ro"), "{root}");
    assert_eq!(letters(&again), letters(&e));
    testdir::package::check("features", &e.bytes().unwrap());
    // One group more leaves the others.
    e.format_value(all, &[CharFormat::Features(Group::Figures, "onum=0".into())]).unwrap();
    assert_eq!(letters(&e).features.as_deref(), Some("dlig&ss01&ss12&smcp"));
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert_eq!(letters(&e).features, None);
    e.undo(true).unwrap();
    assert_eq!(letters(&e).features.as_deref(), Some("dlig&onum&ss01&ss12&smcp"));
    let b = e.pick_format(all).unwrap();
    e.format_value(all, &[CharFormat::Clear]).unwrap();
    assert_eq!(letters(&e).features, None);
    e.brush(all, &b).unwrap();
    assert_eq!(letters(&e).features.as_deref(), Some("dlig&onum&ss01&ss12&smcp"));
}

#[test]
fn features_in_the_name_of_the_font() {
    let e = editor_with(&run("<w:rFonts w:ascii=\"Carlito:onum&amp;smcp\" w:hAnsi=\"Carlito:onum&amp;smcp\"/>"));
    assert_eq!((&*letters(&e).font, letters(&e).features.as_deref()), ("Carlito", Some("!onum&smcp")));
    let mut e = e;
    let all = (e.start(), e.final_());
    // Changed, they go to the words of Word and the name is only the name.
    e.format_value(all, &[CharFormat::Features(Group::Figures, "lnum".into())]).unwrap();
    assert_eq!((&*letters(&e).font, letters(&e).features.as_deref()), ("Carlito", Some("!smcp&lnum")));
    let (_, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("w:ascii=\"Carlito\"") && x.contains("w14:val=\"lining\""), "{x}");
    // Another font goes without them, unless they are typed.
    e.format_value(all, &[CharFormat::Font("Caladea".into())]).unwrap();
    assert_eq!((&*letters(&e).font, letters(&e).features), ("Caladea", None));
    e.format_value(all, &[CharFormat::Font("Caladea:tnum".into())]).unwrap();
    assert_eq!((&*letters(&e).font, letters(&e).features.as_deref()), ("Caladea", Some("!tnum")));
}

#[test]
fn as_all_new_documents_of_word_say_it_nothing_is_asked() {
    let e = editor_with(&run(&format!("<w14:ligatures {NEW} w14:val=\"standardContextual\"/>")));
    assert_eq!(letters(&e), letters(&editor_with(&run(""))));
    assert_eq!(letters(&editor_with(&run(&format!("<w14:ligatures {NEW} w14:val=\"none\"/>")))).features.as_deref(), Some("liga=0&clig=0"));
}

#[test]
fn transparent_letters_and_their_colour() {
    let mut e = editor_with(&run("<w:color w:val=\"FF0000\"/>"));
    let all = (e.start(), e.final_());
    e.format_value(all, &[CharFormat::Opacity(40, None)]).unwrap();
    assert_eq!((letters(&e).fx.opacity, letters(&e).color), (40, Some(0xFF0000)));
    // The colour of the fill, which is the one Word paints, goes with that of the text.
    e.format_value(all, &[CharFormat::Color(Some(0x00FF00))]).unwrap();
    let (again, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("w14:val=\"00FF00\"><w14:alpha w14:val=\"60000\"/>") && !x.contains("FF0000"), "{x}");
    assert_eq!((letters(&again).fx.opacity, letters(&again).color), (40, Some(0x00FF00)));
    testdir::package::check("faded", &e.bytes().unwrap());
    e.format_value(all, &[CharFormat::Opacity(100, None)]).unwrap();
    assert_eq!(letters(&e).fx.opacity, 100);
    e.undo(false).unwrap();
    assert_eq!(letters(&e).fx.opacity, 40);
}

/// LibreOffice leaves out the letters that are faded and have no colour of their own: Word says which one it is.
#[test]
fn faded_letters_say_their_colour() {
    let mut e = editor_with(&run(""));
    let all = (e.start(), e.final_());
    e.format_value(all, &[CharFormat::Opacity(40, None)]).unwrap();
    let (again, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("<w:color w:val=\"000000\" w:themeColor=\"text1\"/>") && x.contains("w14:val=\"tx1\""), "{x}");
    assert_eq!(letters(&again).fx.opacity, 40);
    // Also when the colour is taken away.
    e.format_value(all, &[CharFormat::Color(Some(0xFF0000))]).unwrap();
    e.format_value(all, &[CharFormat::Color(None)]).unwrap();
    let (_, x) = reread(&mut e, "word/document.xml");
    assert!(x.matches("<w:color ").count() == 1 && x.contains("w:themeColor=\"text1\"") && !x.contains("FF0000"), "{x}");
    testdir::package::check("faded-auto", &e.bytes().unwrap());
}

#[test]
fn turned_letters() {
    let mut e = editor_with(&run("<w:eastAsianLayout w:id=\"1\" w:vert=\"1\" w:vertCompress=\"1\"/>"));
    assert_eq!((letters(&e).fx.turn, letters(&e).fx.fit), (90, false));
    let all = (e.start(), e.final_());
    for (d, fit) in [(270, true), (90, true), (0, false), (270, false)] {
        e.format_value(all, &[CharFormat::Turn(d, fit)]).unwrap();
        let (again, _) = reread(&mut e, "word/document.xml");
        assert_eq!((letters(&again).fx.turn, letters(&again).fx.fit), (d, fit));
    }
    testdir::package::check("turned", &e.bytes().unwrap());
}

#[test]
fn the_grid_of_a_page_and_who_does_not_follow_it() {
    use crate::edit::PageSetup;
    let mut e = editor_with(&p("Texto"));
    let s = (e.start(), e.start());
    let was = PageSetup::from_section(&e.doc.sections[0]);
    assert_eq!(was.grid, 0.);
    assert!(e.page_format(s, &PageSetup { grid: 0.5, ..was.clone() }).is_err());
    e.page_format(s, &PageSetup { grid: 20., ..was.clone() }).unwrap();
    e.paragraph_format(s, &ParaChange { no_grid: Some(true), ..Default::default() }, None).unwrap();
    let (again, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("<w:docGrid w:type=\"lines\" w:linePitch=\"400\"/>") && x.contains("<w:snapToGrid w:val=\"0\"/>"), "{x}");
    let of = |e: &Editor| (e.doc.sections[0].grid, e.paragraph(e.start().p).unwrap().prop.no_grid);
    assert_eq!(of(&again), (20., true));
    testdir::package::check("grid", &e.bytes().unwrap());
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert_eq!(of(&e), (0., false));
    e.undo(true).unwrap();
    assert_eq!(of(&e), (20., false));
    // Off again, the rest of what it says stays.
    e.page_format(s, &was).unwrap();
    assert_eq!(of(&e).0, 0.);
}
