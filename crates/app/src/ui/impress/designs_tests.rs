use super::*;
use crate::ui::tests::Bench;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.paint();
    b
}
fn accent(b: &mut Bench, i: usize) -> (u32, String) {
    let c = b.app.slides().unwrap().editor.as_mut().unwrap().colors_and_fonts(i).unwrap();
    (c.0[4], c.1)
}
fn text(b: &mut Bench) -> usize {
    b.app.slides().unwrap().shapes().len()
}

#[test]
fn a_design_for_all_and_for_some() {
    let mut b = bench();
    for _ in 0..3 {
        b.app.make(Action::Impress(Op::New(1)));
    }
    b.paint();
    let had = accent(&mut b, 0);
    b.app.make(Action::Impress(Op::Master(OpP::Designs)));
    b.paint();
    b.app.dialog_action(Act::Choose(LIST, 3));
    b.paint();
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    b.paint();
    assert_eq!(accent(&mut b, 0).0, DESIGNS[3].colors[4]);
    assert_eq!(text(&mut b), 2);
    // Two picked slides: only those.
    let v = b.app.slides().unwrap();
    v.sel.clear();
    (v.extra.picked, v.current) = (vec![1, 2], 2);
    b.app.make(Action::Impress(Op::Master(OpP::Designs)));
    b.app.dialog_action(Act::Choose(LIST, 7));
    b.app.dialog_action(Act::Accept);
    b.paint();
    let each: Vec<u32> = (0..4).map(|i| accent(&mut b, i).0).collect();
    let (x, y) = (DESIGNS[3].colors[4], DESIGNS[7].colors[4]);
    assert_eq!(each, [x, y, y, x]);
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(accent(&mut b, 1), had);
}
#[test]
fn a_logo_that_goes_with_the_design_is_told() {
    for (drawn, told) in [(false, false), (true, true)] {
        let mut b = bench();
        if drawn {
            let e = b.app.slides().unwrap().editor.as_mut().unwrap();
            e.ensure_masters();
            e.insert_text_box(presentation::edit::MASTER, [10., 10., 90., 30.]).unwrap();
        }
        b.app.make(Action::Impress(Op::Master(OpP::Designs)));
        b.app.dialog_action(Act::Choose(LIST, 3));
        b.app.dialog_action(Act::Accept);
        b.paint();
        assert!(b.app.dialog.is_none());
        assert_eq!(b.app.tabs[b.app.current].note.as_ref().is_some_and(|n| n.contains("patr")), told, "{:?}", b.app.tabs[b.app.current].note);
    }
}
#[test]
fn the_design_of_a_file() {
    let mut o = Editor::from_package(designed(5, "Carlito")).unwrap();
    let d = testdir::TempDir::new("design-file");
    for ext in ["pptx", "odp"] {
        let x = o.bytes().unwrap();
        let path = d.join(format!("a.{ext}"));
        std::fs::write(&path, if ext == "odp" { odf::slides::from_pptx(&x).unwrap().bytes } else { x }).unwrap();
        let mut b = bench();
        b.app.make(Action::Impress(Op::Master(OpP::Designs)));
        b.app.dialog_action(Act::Button(FROM_FILE));
        assert!(b.app.dialog.is_none());
        let Some(WindowCommand::Files(id, FilesFor::Design)) = b.app.ask_sound() else { panic!("asks for a file") };
        assert!(b.app.ask_sound().is_none(), "once");
        b.app.slides_files(id, FilesFor::Design, vec![path]);
        b.paint();
        assert_eq!(accent(&mut b, 0).0, DESIGNS[5].colors[4], "{ext} {:?}", b.app.tabs[b.app.current].note);
        assert_eq!(b.app.slides().unwrap().num(), 1);
    }
    let bad = d.join("bad.pptx");
    std::fs::write(&bad, b"nothing").unwrap();
    let mut b = bench();
    let had = accent(&mut b, 0);
    b.app.design_from(&bad);
    assert_eq!(accent(&mut b, 0), had);
    assert!(b.app.tabs[b.app.current].note.is_some());
}
#[test]
fn colors_and_fonts_by_hand() {
    let mut b = bench();
    let had = accent(&mut b, 0);
    b.app.make(Action::Impress(Op::Master(OpP::Colors)));
    b.paint();
    // A set, and one colour and one letter changed on it.
    b.app.dialog_action(Act::Choose(SET, 3));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(HEADING), THEMES[2].2);
    b.app.dialog_action(Act::Color(COLORS + 4, Some(0x123456)));
    b.app.dialog.as_mut().unwrap().set(HEADING, " ");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "a letter has to have a name");
    b.app.dialog.as_mut().unwrap().set(HEADING, "Georgia");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    b.paint();
    assert_eq!(accent(&mut b, 0), (0x123456, "Georgia".into()));
    b.app.make(Action::Undo);
    assert_eq!(accent(&mut b, 0), had);
}

/// The layouts of a new presentation are shown in the language of the interface.
#[test]
fn the_names_of_the_layouts_in_every_language() {
    use crate::lang::{set_global, Lang};
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            set_global(Lang::Es);
        }
    }
    let _back = Back;
    let mut b = bench();
    let names = |b: &mut Bench| b.app.new_slide_options().into_iter().take(6).map(|c| c.text.to_string()).collect::<Vec<_>>();
    let own = names(&mut b);
    set_global(Lang::En);
    assert_eq!(names(&mut b), ["Title Slide", "Title and Content", "Section Header", "Two Content", "Title Only", "Blank"]);
    use Lang::*;
    for l in [De, Fr, It, Pt, PtBr, Ca, Gl, Eu, Nl, Pl] {
        set_global(l);
        let same = names(&mut b).iter().zip(&own).filter(|(a, b)| a == b).count();
        // Two are spelled in Galician as in Spanish, or nearly.
        assert!(same <= 1, "{l:?}: {:?}", names(&mut b));
    }
    assert_eq!(super::layout_name("Azul · En blanco"), "Azul · Pusty");
    // That of somebody else's design is not a word of the interface, even if it is written the same.
    assert!(crate::lang::tr("Contenido") != "Contenido");
    assert_eq!(super::layout_name("Contenido"), "Contenido");
}
