//! The master view from the user's side: masters and layouts edited like slides, backgrounds
//! and designs.
use super::*;
use crate::ui::tests::Bench;
use presentation::edit::{MasterKind, MASTER, THEMES};

fn presentation() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    b.paint();
    b
}
fn vl(b: &mut Bench) -> &mut SlidesView {
    b.app.slides().expect("no es una presentación")
}
fn key(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
    b.paint();
}
/// Box of the first placeholder of a kind in what is in view.
fn bbox(b: &mut Bench, kind: &str) -> [f32; 4] {
    b.paint();
    let v = vl(b);
    let id = v.shapes().iter().find(|f| f.placeholder.as_deref() == Some(kind)).map(|f| f.id).expect("marcador");
    v.shape(id).unwrap().bbox
}
fn goes_to_master(b: &mut Bench) {
    let v = vl(b);
    let k = v.editor.as_ref().unwrap().masters().iter().position(|p| p.class == MasterKind::Master).unwrap();
    v.current = MASTER + k;
    b.paint();
}

#[test]
fn master_is_edited_on_canvas() {
    let mut b = presentation();
    // A "Title and content" slide: its title is where the master's is.
    b.app.make(Action::Impress(Op::New(1)));
    b.paint();
    assert_eq!(vl(&mut b).current, 1);
    let before = bbox(&mut b, "title");
    b.app.make(Action::Impress(Op::Mode(2)));
    b.paint();
    assert!(vl(&mut b).in_master());
    assert!(vl(&mut b).current >= MASTER, "a layout is in view");
    assert!(vl(&mut b).master_status().is_some_and(|s| s.contains(':')));
    // On the master itself, the title moved with the keyboard.
    goes_to_master(&mut b);
    let in_master = bbox(&mut b, "title");
    key(&mut b, Key::Tab);
    assert!(!vl(&mut b).sel.is_empty(), "Tab chooses a shape of the master");
    let ids: Vec<u32> = vl(&mut b).shapes().iter().filter(|f| f.placeholder.as_deref() == Some("title")).map(|f| f.id).collect();
    vl(&mut b).sel = ids;
    for _ in 0..4 {
        key(&mut b, Key::Down);
    }
    let moved = bbox(&mut b, "title");
    assert!(moved[1] > in_master[1], "the master's title moved");
    // Slide-only orders say why they do nothing.
    let n = vl(&mut b).num();
    b.app.make(Action::Impress(Op::New(1)));
    assert_eq!(vl(&mut b).num(), n);
    assert!(vl(&mut b).in_master());
    // Esc undoes the choice; one more does not leave the view.
    key(&mut b, Key::Esc);
    key(&mut b, Key::Esc);
    assert!(vl(&mut b).in_master() && vl(&mut b).sel.is_empty());
    b.app.make(Action::Impress(Op::Mode(0)));
    b.paint();
    assert!(!vl(&mut b).in_master());
    assert_eq!(vl(&mut b).current, 1);
    let after = bbox(&mut b, "title");
    assert!(after[1] > before[1], "the slide follows its master: {before:?} -> {after:?}");
    // Saved: the master changed, the slide did not need to.
    let bytes = b.app.tabs[0].bytes().unwrap();
    assert_eq!(Editor::new(bytes).unwrap().num(), 2);
    // Undo brings the master back.
    b.app.make(Action::Undo);
    b.paint();
    let undone = bbox(&mut b, "title");
    assert!(undone[1] < after[1]);
}

/// The menu on the canvas has nothing that is only of the slides: it gave a warning and no more.
#[test]
fn the_menu_of_a_master() {
    let mut b = presentation();
    let menu = |b: &mut Bench, at: (f32, f32)| {
        let v = vl(b);
        let c = v.position.canvas;
        let (x, y) = (c[0] + c[2] * at.0, c[1] + c[3] * at.1);
        b.app.right_click(x, y);
        let Some(super::bar::List::Options(o)) = b.app.menu.as_ref().map(|m| &m.what) else { panic!("a menu") };
        let v: Vec<String> = o.iter().filter(|o| o.order.is_some()).map(|o| o.text.clone()).collect();
        b.app.menu = None;
        v
    };
    let only = ["Diapositiva nueva", "Transición…", "Diseño…", "Propiedades de la diapositiva…"];
    let slide = menu(&mut b, (0.02, 0.02));
    assert!(only.iter().all(|t| slide.iter().any(|x| x == t)), "{slide:?}");
    b.app.make(Action::Impress(Op::Mode(2)));
    goes_to_master(&mut b);
    let master = menu(&mut b, (0.02, 0.02));
    assert_eq!(master, slide.into_iter().filter(|t| !only.contains(&&**t)).collect::<Vec<_>>());
    let shape = menu(&mut b, (0.5, 0.25));
    assert!(shape.iter().any(|t| t == "Cortar") && !shape.iter().any(|t| t == "Animación…"), "{shape:?}");
}
#[test]
fn background_of_slide_and_all() {
    let mut b = presentation();
    b.app.make(Action::Impress(Op::Master(OpP::Background(Some(0x1F3864)))));
    let col = |b: &mut Bench, i: usize| vl(b).editor.as_mut().unwrap().background_color(i);
    assert_eq!(col(&mut b, 0), Some(0x1F3864));
    b.app.make(Action::Impress(Op::Master(OpP::BackgroundAll)));
    assert_eq!(col(&mut b, 0), None, "the slide takes it from its master");
    let master = {
        let v = vl(&mut b);
        let e = v.editor.as_mut().unwrap();
        let k = e.master_of(0).unwrap();
        MASTER + e.masters()[k - MASTER].master
    };
    assert_eq!(col(&mut b, master), Some(0x1F3864));
    // A new slide gets it too.
    b.app.make(Action::Impress(Op::New(1)));
    b.paint();
    assert_eq!(col(&mut b, 1), None);
    // One undo step for all of it.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(col(&mut b, 0), Some(0x1F3864));
    assert_ne!(col(&mut b, master), Some(0x1F3864));
    // The menu lists the colours.
    b.app.make(Action::Impress(Op::Master(OpP::BackgroundMenu)));
    assert!(b.app.menu.is_some());
}

#[test]
fn colors_and_fonts_of_a_layout() {
    let mut b = presentation();
    b.app.make(Action::Impress(Op::Master(OpP::Theme(1))));
    let bytes = b.app.tabs[0].bytes().unwrap();
    let mut p = ooxml::Package::from_bytes(bytes).unwrap();
    // The slide master's theme, not the notes master's.
    let themes: Vec<String> = p.names().filter(|n| n.contains("theme/theme") && n.ends_with(".xml")).map(String::from).collect();
    let x = themes.iter().map(|n| String::from_utf8(p.part(n).unwrap()).unwrap()).find(|x| !x.contains("name=\"Notas\"")).unwrap();
    assert!(x.contains(&format!("{:06X}", THEMES[1].1[4])), "accent 1 of the design");
    assert!(x.contains(THEMES[1].2));
}

#[test]
fn a_background_image() {
    let mut b = presentation();
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0, 0, 0, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0, 0, 0x03, 0x01, 0x01, 0, 0x18, 0xDD, 0x8D, 0xB0, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let tmp = testdir::TempDir::new("master-background");
    let path = tmp.join("background.png");
    std::fs::write(&path, png).unwrap();
    let id = b.app.tabs[0].id;
    let o = b.app.make(Action::Impress(Op::Master(OpP::BackgroundImage)));
    assert_eq!(o, Some(WindowCommand::Image(id)));
    b.app.slides_image(id, path.clone());
    std::fs::remove_file(&path).unwrap();
    assert!(vl(&mut b).sel.is_empty(), "not inserted as a picture");
    let bytes = b.app.tabs[0].bytes().unwrap();
    let p = ooxml::Package::from_bytes(bytes).unwrap();
    assert!(p.names().any(|n| n.starts_with("ppt/media/fondo")));
    // And behind all of them, those that come later too.
    b.app.make(Action::Impress(Op::Master(OpP::BackgroundAll)));
    b.app.make(Action::Impress(Op::New(1)));
    b.paint();
    let v = vl(&mut b);
    assert!((0..2).all(|i| !v.editor.as_mut().unwrap().has_background(i)));
    assert!(v.editor.as_mut().unwrap().draw(1, &mut render::Fonts::default()).unwrap().0.commands.iter().any(|c| matches!(c, render::Command::Image { .. })));
}

#[test]
fn edited_master_survives_odp() {
    let mut b = presentation();
    b.app.make(Action::Impress(Op::New(1)));
    b.app.make(Action::Impress(Op::Master(OpP::Background(Some(0x1F3864)))));
    b.app.make(Action::Impress(Op::Master(OpP::BackgroundAll)));
    b.app.make(Action::Impress(Op::Master(OpP::Theme(3))));
    // A box on the master, moved title.
    b.app.make(Action::Impress(Op::Mode(2)));
    goes_to_master(&mut b);
    let ids: Vec<u32> = vl(&mut b).shapes().iter().filter(|f| f.placeholder.as_deref() == Some("title")).map(|f| f.id).collect();
    vl(&mut b).sel = ids;
    for _ in 0..6 {
        key(&mut b, Key::Down);
    }
    let and_master = bbox(&mut b, "title")[1];
    b.app.make(Action::Impress(Op::Mode(0)));
    b.paint();
    let slide_y = bbox(&mut b, "title")[1];
    let bytes = b.app.tabs[0].bytes().unwrap();
    let odp = odf::slides::from_pptx(&bytes).unwrap();
    let roundtrip = odf::slides::to_pptx(&odp.bytes).unwrap();
    let mut e = Editor::new(roundtrip.bytes).unwrap();
    assert_eq!(e.num(), 2);
    let k = e.master_of(1).unwrap();
    let master = MASTER + e.masters()[k - MASTER].master;
    let background = e.background_color(master).or_else(|| e.background_color(k)).or_else(|| e.background_color(1));
    assert_eq!(background, Some(0x1F3864), "background kept through ODP");
    let mut f = std::mem::take(&mut b.app.fonts);
    let shapes = e.draw(1, &mut f).unwrap().1;
    b.app.fonts = f;
    let t = shapes.iter().find(|x| x.placeholder.as_deref() == Some("title")).expect("title");
    assert!((t.bbox[1] - slide_y).abs() < 1., "title where the master put it: {} vs {slide_y} ({and_master})", t.bbox[1]);
}

#[test]
fn header_and_footer() {
    use super::super::dialog::Act;
    use presentation::edit::{FooterDate, Footer};
    let mut b = presentation();
    b.app.make(Action::Impress(Op::New(1)));
    b.app.make(Action::Impress(Op::New(1)));
    b.app.make(Action::Impress(Op::Master(OpP::Footer)));
    assert!(b.app.dialog.is_some());
    b.paint();
    for k in [10, 11, 13, 14] {
        b.app.make(Action::Dialog(Act::Toggle(k)));
        b.paint();
    }
    // The date is fixed now: a field to write it, and the footer text.
    b.app.dialog.as_mut().unwrap().set(12, "Lunes");
    for c in "Mi curso".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.tabs[0].note);
    let footer = |b: &mut Bench, i: usize| vl(b).editor.as_mut().unwrap().footer(i);
    let expected = Footer { date: Some(FooterDate::Fixed("Lunes".into())), number: true, text: Some("Mi curso".into()) };
    assert_eq!(footer(&mut b, 0), Footer::default(), "not on the title slide");
    assert_eq!(footer(&mut b, 1), expected);
    assert_eq!(footer(&mut b, 2), expected);
    // Only on this one, from the dialog's button: the number goes.
    b.app.make(Action::Impress(Op::Master(OpP::Footer)));
    b.app.make(Action::Dialog(Act::Toggle(13)));
    b.app.make(Action::Dialog(Act::Button(17)));
    assert!(b.app.dialog.is_none());
    assert!(!footer(&mut b, 2).number && footer(&mut b, 1).number);
    // Opened from the title slide it says what the others have: accepting does not take it away.
    vl(&mut b).go_to(0).unwrap();
    b.app.make(Action::Impress(Op::Master(OpP::Footer)));
    b.app.key(Key::Enter, Mods::default(), None);
    assert_eq!(footer(&mut b, 0), Footer::default());
    assert_eq!((footer(&mut b, 1), footer(&mut b, 2)), (expected.clone(), expected.clone()));
    // Through ODP and back. With no colour of its own, LibreOffice would give the boxes its blue.
    let bytes = b.app.tabs[0].bytes().unwrap();
    let odp = odf::slides::from_pptx(&bytes).unwrap();
    let styles = String::from_utf8(ooxml::Package::from_bytes(odp.bytes.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
    let own = styles.split("-backgroundobjects\"><style:graphic-properties").skip(1).map(|x| x.split('>').next().unwrap()).collect::<Vec<_>>();
    assert!(!own.is_empty() && own.iter().all(|x| x.contains("draw:fill=\"none\"") && x.contains("draw:stroke=\"none\"")), "{own:?}");
    let mut e = Editor::new(odf::slides::to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(e.footer(1), expected);
    assert_eq!(e.footer(0), Footer::default());
    // An automatic date stays automatic.
    let auto = Footer { date: Some(FooterDate::Auto(3)), ..expected.clone() };
    e.set_footer(&[1], &auto, false).unwrap();
    let odp = odf::slides::from_pptx(&e.bytes().unwrap()).unwrap();
    let mut e = Editor::new(odf::slides::to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(e.footer(1), auto);
    // Not from the master view.
    b.app.make(Action::Impress(Op::Mode(2)));
    b.app.make(Action::Impress(Op::Master(OpP::Footer)));
    assert!(b.app.dialog.is_none());
}

#[test]
fn emphasis_motion_path_and_with_previous() {
    use presentation::animation::{Effect, Start};
    let mut b = presentation();
    // Something written in the title, so that the shape draws.
    let id = vl(&mut b).shapes().iter().find(|f| f.placeholder.as_deref() == Some("ctrTitle")).unwrap().id;
    let f = vl(&mut b).shape(id).unwrap().clone();
    let c = vl(&mut b).to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
    b.click(c.0, c.1);
    for ch in "Hola".chars() {
        b.app.key(Key::Char(ch.to_ascii_lowercase()), Mods::default(), Some(&ch.to_string()));
    }
    key(&mut b, Key::Esc);
    b.paint();
    vl(&mut b).sel = vec![id];
    b.app.make(Action::Impress(Op::Master(OpP::Emphasis(0))));
    vl(&mut b).sel = vec![id];
    b.app.make(Action::Impress(Op::Master(OpP::Emphasis(2))));
    b.app.make(Action::Impress(Op::AnimationMenu));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    vl(&mut b).sel = vec![id];
    b.app.make(Action::Impress(Op::Master(OpP::Start(2))));
    let p = vl(&mut b).editor.as_mut().unwrap().effects(0);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].iter().map(|a| (a.effect, a.start)).collect::<Vec<_>>(), [(Effect::Pulse, Start::Click), (Effect::MotionPath(250, 0), Start::AfterPrevious)]);
    // In the show, the click plays both and then the shape stays moved.
    assert_eq!(b.app.key(Key::F5, Mods::default(), None), Some(WindowCommand::Fullscreen(true)));
    assert_eq!(b.app.show_steps(0), 1);
    let x = |b: &mut Bench, c: usize| {
        let p = b.app.show_page(0, c).unwrap();
        p.commands.iter().find_map(|o| if let render::Command::Text { x, .. } = o { Some(*x) } else { None }).unwrap()
    };
    let (before, after) = (x(&mut b, 0), x(&mut b, 1));
    assert!(after > before + 100., "{before} -> {after}");
    b.app.key(Key::Right, Mods::default(), None);
    assert!(b.app.animating());
    let mut px = vec![0u32; 640 * 360];
    let mut l = Canvas::new(&mut px, 640, 360);
    assert!(b.app.paint_show(&mut l, 640, 360, 1.));
}

#[test]
fn all_slides_as_png() {
    let mut b = presentation();
    b.app.make(Action::Impress(Op::New(1)));
    b.app.make(Action::Impress(Op::New(1)));
    let Some(WindowCommand::SaveAs { name, .. }) = b.export_png(true) else { panic!("asks where") };
    assert!(name.ends_with(".png"));
    let dir = testdir::TempDir::new("master-png");
    std::fs::create_dir_all(&dir).unwrap();
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Save(id, Some(dir.join("charla-3.png"))));
    let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(v, ["charla-1.png", "charla-2.png", "charla-3.png"], "{:?}", b.app.tabs[0].note);
    // The next export is of one slide again, and nothing is left waiting.
    assert!(vl(&mut b).extra.export.is_none());
}

#[test]
fn a_slide_that_a_click_does_not_leave() {
    let mut b = presentation();
    b.app.make(Action::Impress(Op::New(1)));
    vl(&mut b).go_to(0).unwrap();
    vl(&mut b).editor.as_mut().unwrap().set_by_click(&[0], false).unwrap();
    // Kept through ODP.
    let bytes = b.app.tabs[0].bytes().unwrap();
    let odp = odf::slides::from_pptx(&bytes).unwrap();
    let mut e = Editor::new(odf::slides::to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!([0, 1].map(|i| e.by_click(i)), [false, true]);
    b.app.key(Key::F5, Mods::default(), None);
    let mut px = vec![0u32; 320 * 180];
    b.app.paint_show(&mut Canvas::new(&mut px, 320, 180), 320, 180, 1.);
    let at = |b: &Bench| b.app.show.as_ref().map(|p| p.i);
    b.app.show_click(100., 100.);
    assert_eq!(at(&b), Some(0));
    // The keyboard does.
    b.app.key(Key::Right, Mods::default(), None);
    assert_eq!(at(&b), Some(1));
    b.app.key(Key::Left, Mods::default(), None);
    b.app.key(Key::Esc, Mods::default(), None);
    vl(&mut b).go_to(0).unwrap();
    b.app.make(Action::Impress(Op::Master(OpP::Progress(0))));
    b.app.key(Key::F5, Mods::default(), None);
    b.app.paint_show(&mut Canvas::new(&mut px, 320, 180), 320, 180, 1.);
    b.app.show_click(100., 100.);
    assert_eq!(at(&b), Some(1));
}
#[test]
fn auto_advancing_slides() {
    let mut b = presentation();
    b.app.make(Action::Impress(Op::New(1)));
    vl(&mut b).go_to(0).unwrap();
    b.app.make(Action::Impress(Op::Master(OpP::Progress(5))));
    b.app.make(Action::Impress(Op::Master(OpP::AdvanceAll)));
    assert_eq!(vl(&mut b).editor.as_mut().unwrap().advance(1), Some(5000));
    b.app.make(Action::Impress(Op::TransitionMenu));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    // Kept through ODP.
    let bytes = b.app.tabs[0].bytes().unwrap();
    let odp = odf::slides::from_pptx(&bytes).unwrap();
    assert_eq!(Editor::new(odf::slides::to_pptx(&odp.bytes).unwrap().bytes).unwrap().advance(1), Some(5000));
    // A very short time, to see it go on in the show.
    vl(&mut b).editor.as_mut().unwrap().set_advance(&[0], Some(1)).unwrap();
    assert_eq!(b.app.key(Key::F5, Mods::default(), None), Some(WindowCommand::Fullscreen(true)));
    let mut px = vec![0u32; 320 * 180];
    let mut l = Canvas::new(&mut px, 320, 180);
    b.app.paint_show(&mut l, 320, 180, 1.);
    assert!(b.app.show_next_tick().is_some());
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.app.paint_show(&mut l, 320, 180, 1.);
    assert_eq!(b.app.show.as_ref().map(|p| p.i), Some(1));
    // Back to on click.
    b.app.key(Key::Esc, Mods::default(), None);
    vl(&mut b).go_to(0).unwrap();
    b.app.make(Action::Impress(Op::Master(OpP::Progress(0))));
    assert_eq!(vl(&mut b).editor.as_mut().unwrap().advance(0), None);
}

/// A gradient behind the page, from the dialog, and the same one on every page.
#[test]
fn a_gradient_as_background() {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.paint();
    b.app.make(Action::Impress(Op::Master(OpP::BackgroundDialog)));
    b.paint();
    // With none of its own, it says what is seen and what to do.
    let d = b.app.dialog.as_ref().unwrap();
    assert!(d.content().rows(d).iter().flatten().any(|c| matches!(c, crate::ui::dialog::Control::Text(_))));
    // Down twice: a colour, a gradient.
    b.key(Key::Down, false);
    b.key(Key::Down, false);
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let look = |b: &mut Bench, i: usize| b.app.slides().unwrap().editor.as_mut().unwrap().background_look(i);
    assert!(matches!(look(&mut b, 0), presentation::FillLook::Gradient(_)));
    b.app.make(Action::Undo);
    assert_eq!(look(&mut b, 0), presentation::FillLook::Nothing);
    // Opening it and accepting changes nothing.
    let steps = b.app.slides().unwrap().editor.as_ref().unwrap().undo_steps();
    b.app.make(Action::Impress(Op::Master(OpP::BackgroundDialog)));
    b.paint();
    b.key(Key::Enter, false);
    assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().undo_steps(), steps);
}

/// A new layout under its master, with a placeholder more; what is taken away comes back.
#[test]
fn a_layout_made_here() {
    use crate::ui::impress::deck::{deck, DeckCmd};
    use presentation::edit::Holder;
    let mut b = presentation();
    // It goes to the master view by itself.
    b.app.make(deck(DeckCmd::NewLayout));
    b.paint();
    assert_eq!(b.app.tabs[0].note, None);
    let of = |b: &mut Bench| {
        let v = vl(b);
        let i = v.current;
        let mut k: Vec<String> = v.shapes().iter().filter_map(|f| f.placeholder.clone()).collect();
        k.sort();
        (v.editor.as_ref().unwrap().masters()[i - MASTER].name.clone(), k)
    };
    assert_eq!(of(&mut b), ("Diseño personalizado".into(), ["dt", "ftr", "sldNum", "title"].map(String::from).to_vec()));
    b.app.make(deck(DeckCmd::HolderMenu));
    let Some(super::bar::List::Options(m)) = b.app.menu.take().map(|m| m.what) else { panic!("a menu") };
    let m: Vec<String> = m.into_iter().map(|o| o.text.to_string()).collect();
    assert!(m.iter().any(|o| o == "Insertar: Imagen") && m.iter().any(|o| o == "✓ Título"), "{m:?}");
    b.app.make(deck(DeckCmd::Holder(Holder::Picture)));
    b.app.make(deck(DeckCmd::Holder(Holder::Date)));
    b.paint();
    assert_eq!(of(&mut b).1, ["ftr", "pic", "sldNum", "title"]);
    b.app.make(deck(DeckCmd::Holder(Holder::Date)));
    b.paint();
    assert_eq!(of(&mut b).1, ["dt", "ftr", "pic", "sldNum", "title"]);
    // No slide has it: as ODP it would be lost, and that is said.
    let odp = |b: &mut Bench| odf::slides::from_pptx(&b.app.tabs[0].bytes().unwrap()).unwrap().warnings.iter().any(|w| w.contains("diseños propios"));
    assert!(odp(&mut b));
    b.app.make(Action::Impress(Op::Mode(0)));
    let v = vl(&mut b);
    let e = v.editor.as_mut().unwrap();
    let k = e.layouts().iter().position(|n| n == "Diseño personalizado").unwrap();
    e.new_slide(Some(0), k).unwrap();
    assert!(!odp(&mut b));
}
