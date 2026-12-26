use super::*;
use render::Fonts;

/// A new presentation with its masters listed.
fn blank() -> Editor {
    let mut e = Editor::blank();
    e.ensure_masters();
    e
}
fn reread(b: Vec<u8>) -> crate::Presentation {
    crate::read(&mut Package::from_bytes(b).unwrap(), &mut Fonts::default(), &mut |_| {}).unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    String::from_utf8(q.part(n).unwrap()).unwrap()
}
/// Box of the placeholder of a type on a slide or pseudo-slide.
fn bbox(e: &mut Editor, i: usize, kind: &str) -> [f32; 4] {
    let (_, v) = e.draw(i, &mut Fonts::default()).unwrap();
    v.iter().find(|f| f.placeholder.as_deref() == Some(kind)).unwrap_or_else(|| panic!("{kind}: {:?}", v.iter().map(|f| &f.placeholder).collect::<Vec<_>>())).bbox
}
fn id_of(e: &mut Editor, i: usize, kind: &str) -> u32 {
    let (_, v) = e.draw(i, &mut Fonts::default()).unwrap();
    v.iter().find(|f| f.placeholder.as_deref() == Some(kind)).unwrap().id
}

#[test]
fn list_of_masters_layouts_and_themes() {
    let e = blank();
    let v = e.masters();
    assert_eq!(v.iter().filter(|x| x.class == Class::Master).count(), 1);
    assert_eq!(v.iter().filter(|x| x.class == Class::Layout).count(), 10);
    assert_eq!(v.iter().filter(|x| x.class == Class::Theme).count(), 1);
    assert_eq!(v[0].class, Class::Master);
    assert!(v[1..11].iter().all(|x| x.master == 0));
    assert_eq!(v[1].name, "Diapositiva de título");
}

#[test]
fn moving_master_title_moves_slide_titles() {
    let mut e = blank();
    // "Título y objetos" inherits the title's place from the master.
    let i = e.new_slide(Some(0), 1).unwrap();
    let before = bbox(&mut e, i, "title");
    let show = e.version(i);
    let id = id_of(&mut e, MASTER, "title");
    let c = bbox(&mut e, MASTER, "title");
    assert_eq!(c, before);
    e.set_boxes(MASTER, &[(id, [c[0] + 50., c[1] + 20., c[2] - 100., c[3]])]).unwrap();
    assert_ne!(e.version(i), show, "every slide is drawn again");
    let after = bbox(&mut e, i, "title");
    assert!((after[0] - before[0] - 50.).abs() < 0.1 && (after[1] - before[1] - 20.).abs() < 0.1, "{before:?} {after:?}");
    // The layout in between shows it too.
    let k = e.master_of(i).unwrap();
    assert!((bbox(&mut e, k, "title")[0] - after[0]).abs() < 0.1);
    let b = e.bytes().unwrap();
    assert!(part(&b, "ppt/slideMasters/slideMaster1.xml").contains(&format!("x=\"{}\"", emu(c[0] + 50.))));
    // Undone, the original master comes back, also in what is saved.
    assert!(e.undo(false));
    assert_eq!(bbox(&mut e, i, "title"), before);
    let b2 = e.bytes().unwrap();
    assert!(!part(&b2, "ppt/slideMasters/slideMaster1.xml").contains(&format!("x=\"{}\"", emu(c[0] + 50.))));
    assert!(e.undo(true));
    assert_eq!(bbox(&mut e, i, "title"), after);
}

#[test]
fn text_box_on_master_shows_on_all() {
    let mut e = blank();
    e.new_slide(Some(0), 4).unwrap();
    let id = e.insert_text_box(MASTER, [20., 20., 200., 30.]).unwrap();
    let (_, v) = e.draw(MASTER, &mut Fonts::default()).unwrap();
    let c = v.iter().find(|f| f.id == id).and_then(|f| f.text.as_ref()).map(|t| t.body).unwrap();
    e.write(MASTER, id, c, BodyPos::default(), BodyPos::default(), "Logo", &[]).unwrap();
    let b = e.bytes().unwrap();
    let p = reread(b);
    // Not on the title slide's layout? It shows the master's shapes too.
    assert!(p.pages.iter().all(|g| g.text().contains("Logo")), "{:?}", p.pages.iter().map(|g| g.text()).collect::<Vec<_>>());
}

#[test]
fn slide_and_master_background() {
    let mut e = blank();
    e.new_slide(Some(0), 1).unwrap();
    e.set_background(MASTER, Background::Color(0x203040)).unwrap();
    e.set_background(0, Background::Color(0xFFEE00)).unwrap();
    assert_eq!(e.background_color(0), Some(0xFFEE00));
    let color = |p: &Page| match p.commands.first() {
        Some(Command::Rect { color, .. }) => *color,
        o => panic!("{o:?}"),
    };
    let f = &mut Fonts::default();
    assert_eq!(color(&e.page(0, f).unwrap()), 0xFFEE00);
    assert_eq!(color(&e.page(1, f).unwrap()), 0x203040);
    e.set_background(0, Background::Inherited).unwrap();
    assert_eq!(color(&e.page(0, f).unwrap()), 0x203040);
    assert_eq!(e.background_color(0), None);
    // A picture as background.
    let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
    e.set_background(1, Background::Image(png, "png".into())).unwrap();
    assert!(e.page(1, f).unwrap().commands.iter().any(|o| matches!(o, Command::Image { .. })));
    let b = e.bytes().unwrap();
    let p = reread(b.clone());
    assert_eq!(color(&p.pages[0]), 0x203040);
    assert!(part(&b, "[Content_Types].xml").contains("/ppt/media/fondo1.png") || part(&b, "[Content_Types].xml").contains("Extension=\"png\""));
    assert!(e.set_background(MASTER + 11, Background::Color(0)).is_err(), "a theme has no background");
    // That picture behind all of them, as one step.
    e.background_on_all(1).unwrap();
    assert!(!e.has_background(0) && !e.has_background(1) && e.has_background(MASTER));
    let b = e.bytes().unwrap();
    let p = reread(b.clone());
    assert!(p.warnings.is_empty() && p.pages.iter().all(|g| g.commands.iter().any(|o| matches!(o, Command::Image { .. }))), "{:?}", p.warnings);
    assert!(part(&b, "ppt/slideMasters/_rels/slideMaster1.xml.rels").contains("fondo1.png"));
    assert!(e.undo(false) && e.has_background(1) && !e.has_background(0));
    // One without a background of its own shows that of the master, and so do all then.
    e.background_on_all(0).unwrap();
    assert!(!e.has_background(1) && color(&e.page(1, f).unwrap()) == 0x203040);
}

/// Black letters on a dark blue nobody reads: text and background change places in the map of the colours.
#[test]
fn text_is_read_on_a_dark_background() {
    let mut e = blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    let title = |e: &mut Editor, i: usize| {
        let (_, v) = e.draw(i, &mut Fonts::default()).unwrap();
        let (id, body) = v.iter().find_map(|f| Some((f.id, f.text.as_ref()?.body))).unwrap();
        (id, body)
    };
    for i in 0..3 {
        let (id, c) = title(&mut e, i);
        e.write(i, id, c, BodyPos::default(), BodyPos::default(), "Hola", &[]).unwrap();
    }
    let ink = |e: &mut Editor| {
        let p = reread(e.bytes().unwrap());
        let of = |g: &Page| g.commands.iter().find_map(|o| if let Command::Text { color, .. } = o { Some(*color) } else { None }).unwrap();
        p.pages.iter().map(of).collect::<Vec<u32>>()
    };
    let (black, white) = (0, 0xFFFFFF);
    // One with a light background of its own keeps its letters when the master goes dark.
    e.set_background(2, Background::Color(0xFFEE00)).unwrap();
    assert_eq!(ink(&mut e), [black, black, black]);
    e.set_background(MASTER, Background::Color(0x1F3864)).unwrap();
    assert_eq!(ink(&mut e), [white, white, black]);
    // As one step.
    assert!(e.undo(false) && e.background_color(MASTER).is_none());
    assert_eq!(ink(&mut e), [black, black, black]);
    assert!(e.undo(true));
    assert_eq!(ink(&mut e), [white, white, black]);
    // Without that background it is again as those of the master, and with another light one it is read.
    e.set_background(2, Background::Inherited).unwrap();
    assert_eq!(ink(&mut e), [white, white, white]);
    e.set_background(1, Background::Color(0xFFFFFF)).unwrap();
    assert_eq!(ink(&mut e), [white, black, white]);
    // A dark gradient, on a single slide of a light presentation, and then on all of them.
    e.set_background(MASTER, Background::Inherited).unwrap();
    e.set_background(1, Background::Fill(FillLook::Gradient(crate::Gradient::two(0x101010, 0x303050)))).unwrap();
    assert_eq!(ink(&mut e), [black, white, black]);
    e.background_on_all(1).unwrap();
    assert_eq!(ink(&mut e), [white, white, white]);
    // One in the middle is left alone: both are read.
    e.set_background(MASTER, Background::Color(0xF2F2F2)).unwrap();
    assert_eq!(ink(&mut e), [black, black, black]);
}

#[test]
fn applying_theme_changes_colors_and_fonts() {
    let mut e = blank();
    e.set_theme(2).unwrap();
    let b = e.bytes().unwrap();
    let t = part(&b, "ppt/theme/theme1.xml");
    assert!(t.contains("549E39") && t.contains("typeface=\"Georgia\""), "{t}");
    assert!(t.contains("<a:dk1><a:srgbClr val=\"000000\"/></a:dk1>"));
    assert!(t.find("<a:dk1>").unwrap() < t.find("<a:folHlink>").unwrap());
    assert!(reread(b).warnings.is_empty());
    assert!(e.undo(false));
    let b = e.bytes().unwrap();
    assert!(!part(&b, "ppt/theme/theme1.xml").contains("549E39"));
}

#[test]
fn masters_load_lazily_and_survive_undo() {
    let mut e = Editor::blank();
    assert!(e.masters().is_empty(), "opening does not parse the masters");
    e.new_slide(Some(0), 1).unwrap();
    let k = e.master_of(1).unwrap();
    assert!(!e.masters().is_empty());
    // Undoing to a step from before they were listed keeps them drawable.
    assert!(e.undo(false));
    assert!(e.draw(k, &mut Fonts::default()).is_ok());
    assert!(e.undo(true));
    assert!(e.draw(k, &mut Fonts::default()).is_ok());
}
/// A page with a gradient or a pattern is read back as it was put.
#[test]
fn a_background_with_a_gradient_or_a_pattern() {
    let mut e = blank();
    assert_eq!(e.background_look(0), FillLook::Nothing);
    let mut g = crate::Gradient { angle: 90., ..crate::Gradient::two(0x1F3864, 0xFFC000) };
    g.stops = crate::Stops::new(&[(0., 0x1F3864, 1.), (0.4, 0xFF0000, 1.), (1., 0xFFC000, 1.)]).unwrap();
    let round = crate::Gradient { spread: crate::Spread::Radial, focus: [0.25, 0.5, 0.25, 0.5], ..crate::Gradient::two(1, 2) };
    let mirrored = crate::Gradient { spread: crate::Spread::Mirrored, angle: 45., ..crate::Gradient::two(3, 4) };
    for f in [FillLook::Solid(0x123456), FillLook::Gradient(g), FillLook::Gradient(round), FillLook::Gradient(mirrored), FillLook::Pattern { prst: "wave", front: 1, back: 0xFFFFFF }] {
        e.set_background(0, Background::Fill(f)).unwrap();
        assert_eq!(e.background_look(0), f);
    }
    e.set_background(0, Background::Fill(FillLook::Nothing)).unwrap();
    assert!(!e.has_background(0));
}
