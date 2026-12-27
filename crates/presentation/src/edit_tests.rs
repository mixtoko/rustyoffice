use super::*;
use crate::transition::{Direction, Kind};

fn reread(b: Vec<u8>) -> crate::Presentation {
    crate::read(&mut Package::from_bytes(b).unwrap(), &mut Fonts::default(), &mut |_| {}).unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    String::from_utf8(q.part(n).unwrap()).unwrap()
}
/// First shape with text on a slide: (shape, body).
fn subtitle(e: &mut Editor, i: usize) -> (u32, u32) {
    let v = e.draw(i, &mut Fonts::default()).unwrap().1;
    let f = v.iter().find(|f| f.placeholder.as_deref() == Some("subTitle")).unwrap();
    (f.id, f.text.as_ref().unwrap().body)
}
fn title(e: &mut Editor, i: usize) -> (u32, u32) {
    let (_, v) = e.draw(i, &mut Fonts::default()).unwrap();
    let f = v.iter().find(|f| f.text.is_some()).unwrap();
    (f.id, f.text.as_ref().unwrap().body)
}
fn write(e: &mut Editor, i: usize, s: &str) {
    let (f, c) = title(e, i);
    let end = BodyPos { p: 0, i: 0 };
    e.write(i, f, c, end, end, s, &[]).unwrap();
    e.close_group();
}
const P0: BodyPos = BodyPos { p: 0, i: 0 };

#[test]
fn new_saves_and_reads() {
    let mut e = Editor::blank();
    assert_eq!(e.num(), 1);
    assert_eq!(e.layouts().len(), 10);
    assert!(!e.is_modified());
    // Empty placeholders show their sample text, which is not saved.
    let (page_idx, v) = e.draw(0, &mut Fonts::default()).unwrap();
    assert!(v.iter().any(|f| !f.track.is_empty() && f.placeholder.as_deref() == Some("ctrTitle")), "{:?}", v.iter().map(|f| &f.placeholder).collect::<Vec<_>>());
    assert!(page_idx.texts.is_empty());
    let b = e.bytes().unwrap();
    let p = reread(b.clone());
    assert_eq!(p.pages.len(), 1);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(!part(&b, "ppt/slides/slide1.xml").contains("Haga clic"));
}

#[test]
fn slides_new_duplicated_moved_and_deleted() {
    let mut e = Editor::blank();
    write(&mut e, 0, "Uno");
    let i = e.new_slide(Some(0), 1).unwrap();
    assert_eq!(i, 1);
    write(&mut e, 1, "Dos");
    e.set_notes(1, "Nota de dos\nsegunda línea").unwrap();
    let j = e.duplicate(1).unwrap();
    assert_eq!((j, e.num()), (2, 3));
    assert_eq!(e.notes(2), "Nota de dos\nsegunda línea");
    e.move_slide(0, 2).unwrap();
    e.hide(0, true).unwrap();
    e.set_transition(1, Transition { kind: Kind::Push, dir: Direction::Left, ms: 500 }).unwrap();
    let b = e.bytes().unwrap();
    let p = reread(b.clone());
    let texts: Vec<String> = p.pages.iter().map(|g| g.text()).collect();
    assert_eq!(texts, ["Dos\n", "Dos\n", "Uno\n"]);
    assert_eq!(p.hidden_items, [true, false, false]);
    assert_eq!(p.notes, ["Nota de dos\nsegunda línea", "Nota de dos\nsegunda línea", ""]);
    assert_eq!(p.transitions[1].kind, Kind::Push);
    let kinds = part(&b, "[Content_Types].xml");
    assert!(kinds.contains("/ppt/slides/slide2.xml") && kinds.contains("/ppt/slides/slide3.xml") && kinds.contains("notesSlide"));
    // Deleting removes the part, its notes and its relationships.
    e.delete_slide(2).unwrap();
    let b = e.bytes().unwrap();
    let p = reread(b.clone());
    assert_eq!(p.pages.len(), 2);
    let q = Package::from_bytes(b).unwrap();
    assert!(!q.exists("ppt/slides/slide1.xml"), "la original, que era «Uno»");
    assert_eq!(q.names().filter(|n| n.starts_with("ppt/notesslides/") && !n.contains("_rels")).count(), 2);
    // A presentation is never left without slides.
    e.delete_slide(0).unwrap();
    assert!(e.delete_slide(0).is_err());
}

#[test]
fn undo_redo_and_change_mark() {
    let mut e = Editor::blank();
    let (f, c) = title(&mut e, 0);
    let mut pos = P0;
    for ch in ["H", "o", "l", "a"] {
        pos = e.write(0, f, c, pos, pos, ch, &[]).unwrap().1;
    }
    assert!(e.is_modified());
    assert_eq!(e.text_between(0, c, P0, BodyPos { p: 0, i: 9 }), "Hola");
    // What is typed in a row is undone at once.
    assert!(e.undo(false));
    assert_eq!(e.text_between(0, c, P0, BodyPos { p: 0, i: 9 }), "");
    assert!(!e.is_modified());
    assert!(e.undo(true));
    assert_eq!(e.text_between(0, c, P0, BodyPos { p: 0, i: 9 }), "Hola");
    e.mark_saved();
    assert!(!e.is_modified());
    e.new_slide(Some(0), 0).unwrap();
    assert!(e.is_modified());
    e.undo(false);
    assert!(!e.is_modified() && e.num() == 1);
    assert_eq!(e.can(), (true, true));
    // A new change discards what was undone.
    e.hide(0, true).unwrap();
    assert_eq!(e.can(), (true, false));
}

#[test]
fn shapes_move_color_copy_and_order() {
    let mut e = Editor::blank();
    let r = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    let l = e.insert_shape(0, 6, [10., 10., 100., 50.]).unwrap();
    let t = e.insert_text_box(0, [300., 300., 200., 40.]).unwrap();
    e.set_boxes(0, &[(r, [50., 60., 70., 80.])]).unwrap();
    e.set_color(0, &[r], false, Some(0x00FF00)).unwrap();
    e.set_color(0, &[r], true, None).unwrap();
    e.z_order(0, &[t], false).unwrap();
    let (_, v) = e.draw(0, &mut Fonts::default()).unwrap();
    let fr = v.iter().find(|f| f.id == r).unwrap();
    assert_eq!(fr.bbox, [50., 60., 70., 80.]);
    assert!(v.iter().find(|f| f.id == l).unwrap().line);
    assert_eq!(v[0].id, t, "al fondo");
    let page_idx = e.draw(0, &mut Fonts::default()).unwrap().0;
    assert!(page_idx.commands.iter().any(|o| matches!(o, Command::Figure(f) if matches!(f.fill, Some(render::figure::Paint::Solid(0x00FF00, _))))) || page_idx.commands.iter().any(|o| matches!(o, Command::Rect { color: 0x00FF00, .. })));
    // Copy and paste into another slide, with new identifiers.
    let rec = e.copy(0, &[(r, fr.bbox), (l, [10., 10., 100., 0.])]).unwrap();
    e.new_slide(Some(0), 5).unwrap();
    let new_items = e.paste(1, &rec).unwrap();
    assert_eq!(new_items.len(), 2);
    e.delete_shapes(0, &[r]).unwrap();
    let b = e.bytes().unwrap();
    let s1 = part(&b, "ppt/slides/slide1.xml");
    let s2 = part(&b, "ppt/slides/slide2.xml");
    assert!(!s1.contains("00FF00") && s2.contains("00FF00"), "{s2}");
    assert!(s2.contains("x=\"635000\" y=\"762000\""), "{s2}");
    let ids: Vec<&str> = s2.split("cNvPr id=\"").skip(1).map(|t| t.split('"').next().unwrap()).collect();
    assert_eq!(ids.len(), 3, "el grupo y las dos pegadas");
    let unique: BTreeSet<&&str> = ids.iter().collect();
    assert_eq!(ids.len(), unique.len(), "{ids:?}");
    assert!(reread(b).warnings.is_empty());
}

#[test]
fn text_with_format_and_bullets() {
    let mut e = Editor::blank();
    let (f, c) = subtitle(&mut e, 0);
    let (c, pos) = e.write(0, f, c, P0, P0, "Hola mundo", &[]).unwrap();
    let (c, pos) = e.split(0, f, c, pos, pos).unwrap();
    e.write(0, f, c, pos, pos, "segunda", &[TextFormat::Bold(true)]).unwrap();
    e.format_value(0, f, c, BodyPos { p: 0, i: 5 }, BodyPos { p: 0, i: 10 }, &TextFormat::Color(Some(0xC00000))).unwrap();
    e.paragraphs(0, f, c, 0, 1, ParaFormat::Align(2), &[(0, 0), (0, 0)]).unwrap();
    e.paragraphs(0, f, c, 1, 1, ParaFormat::Bullet(1), &[(0, 0)]).unwrap();
    e.paragraphs(0, f, c, 1, 1, ParaFormat::Level(1), &[(0, 1)]).unwrap();
    e.paragraphs(0, f, c, 0, 0, ParaFormat::Direction(true, 2), &[(0, 0)]).unwrap();
    assert_eq!(e.long(0, c), [10, 7]);
    let b = e.bytes().unwrap();
    let s = part(&b, "ppt/slides/slide1.xml");
    assert_eq!(s.matches("rtl=\"1\"").count(), 1, "{s}");
    assert!(s.contains("C00000") && s.contains("b=\"1\"") && s.contains("algn=\"r\"") && s.contains("lvl=\"1\"") && s.contains("buChar"), "{s}");
    let p = reread(b);
    assert_eq!(p.pages[0].text(), "Hola mundo\n•\tsegunda\n");
    // One without bullets that says its own indent moves too, and back.
    e.paragraphs(0, f, c, 0, 0, ParaFormat::Indent { left: Some(10.), first: Some(0.) }, &[(0, 0)]).unwrap();
    let mut left = |d: i32, level: u8| {
        e.paragraphs(0, f, c, 0, 0, ParaFormat::Level(d), &[(level as usize, 0)]).unwrap();
        let s = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
        s.split("marL=\"").nth(1).and_then(|x| x.split('"').next()).unwrap().to_string()
    };
    assert_eq!([left(1, 0), left(1, 1), left(-1, 2), left(-1, 1), left(-1, 0)], ["584200", "1041400", "584200", "127000", "127000"]);
    // Typing in a shape without text creates its body.
    let r = e.insert_shape(0, 2, [0., 0., 100., 100.]).unwrap();
    let (c2, _) = e.write(0, r, 0, P0, P0, "Dentro", &[]).unwrap();
    assert_ne!(c2, 0);
    let (o, fv) = e.draw_shape(0, r, &mut Fonts::default()).unwrap();
    assert_eq!(fv.id, r);
    assert!(o.iter().any(|o| matches!(o, Command::Text { .. })));
}

/// The template has its bullets in Arial: the numbers go in the letters of the text.
#[test]
fn numbers_are_in_the_letters_of_the_text() {
    let mut e = Editor::blank();
    let (f, c) = subtitle(&mut e, 0);
    e.write(0, f, c, P0, P0, "uno", &[]).unwrap();
    let faces = |e: &mut Editor| {
        let p = e.page(0, &mut Fonts::default()).unwrap();
        let face = |s: &str| p.texts.iter().find(|t| t.shape.text.trim() == s).map(|t| t.shape.faces[0].family.clone());
        (face("1."), face("uno"))
    };
    e.paragraphs(0, f, c, 0, 0, ParaFormat::Number("arabicPeriod", 1), &[(0, 0)]).unwrap();
    let (n, t) = faces(&mut e);
    assert!(n.is_some() && n == t, "{n:?} {t:?}");
    let s = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
    assert!(s.contains("<a:buFontTx/><a:buAutoNum"), "{s}");
    // Back to a bullet, only its own font is left.
    e.paragraphs(0, f, c, 0, 0, ParaFormat::Bullet(1), &[(0, 0)]).unwrap();
    let s = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
    assert!(!s.contains("buFontTx") && s.contains("<a:buFont typeface=\"Arial\"/><a:buChar"), "{s}");
}

/// Copied letters keep their format, level, bullets and links, on another slide too.
#[test]
fn copied_text_goes_with_its_format() {
    let mut e = Editor::blank();
    let (f, c) = subtitle(&mut e, 0);
    let (c, _) = e.write(0, f, c, P0, P0, "Hola mundo\nsegunda\ntercera", &[]).unwrap();
    let at = |p, i| BodyPos { p, i };
    e.format_value(0, f, c, at(0, 5), at(0, 10), &TextFormat::Bold(true)).unwrap();
    e.paragraphs(0, f, c, 1, 1, ParaFormat::Bullet(1), &[(0, 0)]).unwrap();
    e.paragraphs(0, f, c, 1, 1, ParaFormat::Level(1), &[(0, 1)]).unwrap();
    let c = e.link(0, f, c, at(2, 0), at(2, 7), Some(&crate::ClickAction::Web("https://example.org/a".into()))).unwrap();
    // From the middle of the first word in bold to the middle of the link.
    let clip = e.copy_text(0, c, at(0, 7), at(2, 4)).unwrap();
    assert_eq!(clip.text, "ndo\nsegunda\nterc");
    let before = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
    // In another slide, in the middle of a text.
    e.duplicate(0).unwrap();
    let r = e.insert_text_box(1, [100., 300., 300., 80.]).unwrap();
    let (c2, _) = e.write(1, r, 0, P0, P0, "AB", &[]).unwrap();
    let (c2, end) = e.paste_text(1, r, c2, at(0, 1), at(0, 1), &clip, false).unwrap();
    assert_eq!((e.lines_of(1, c2).unwrap(), end), (vec!["Ando".to_string(), "segunda".into(), "tercB".into()], at(2, 4)));
    assert_eq!(e.link_range(1, c2, at(2, 2)).map(|l| (l.0, l.1, l.2)), Some((crate::ClickAction::Web("https://example.org/a".into()), at(2, 0), at(2, 4))));
    let bytes = e.bytes().unwrap();
    let slide = |n: &str| part(&bytes, n);
    let new = ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"].map(slide).into_iter().find(|s| s.contains("tercB") || s.contains(">terc<")).unwrap();
    let boxed = &new[new.find("txBox=").unwrap()..];
    assert!(boxed.contains("buChar") && boxed.contains("lvl=\"1\""), "{boxed}");
    assert_eq!(boxed.matches("b=\"1\"").count(), 1, "{boxed}");
    assert_eq!(part(&bytes, "ppt/slides/slide1.xml"), before, "copying changes nothing");
    // Over a whole text, as when it is cut and pasted back.
    let all = e.copy_text(0, c, P0, at(2, 7)).unwrap();
    let (c, end) = e.paste_text(0, f, c, P0, at(2, 7), &all, false).unwrap();
    assert_eq!(end, at(2, 7));
    assert_eq!(e.copy_text(0, c, P0, at(2, 7)).unwrap().text, all.text);
    let again = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
    for x in ["b=\"1\"", "lvl=\"1\"", "buChar", "hlinkClick"] {
        assert_eq!(again.matches(x).count(), before.matches(x).count(), "{x}");
    }
}

/// What is typed over a link that was chosen is all in it, and what comes after moving is not.
#[test]
fn a_link_written_over_goes_on_being_it() {
    let mut e = Editor::blank();
    let (f, c) = title(&mut e, 0);
    let (c, _) = e.write(0, f, c, P0, P0, "Ver la web", &[]).unwrap();
    let at = |i: usize| BodyPos { p: 0, i };
    let mut c = e.link(0, f, c, at(4), at(10), Some(&crate::ClickAction::Web("https://example.org/a".into()))).unwrap();
    let mut from = at(4);
    let mut until = at(10);
    for l in ["ñ", "u", " ", "v"] {
        (c, until) = e.write(0, f, c, from, until, l, &[]).unwrap();
        from = until;
    }
    let link = |e: &mut Editor| e.link_range(0, c, at(6)).map(|x| (x.1, x.2));
    assert_eq!(link(&mut e), Some((at(4), at(9))));
    // Going back does not end it.
    let (c, until) = e.delete_text(0, f, c, at(8), until).unwrap();
    let (c, until) = e.write(0, f, c, until, until, "w", &[]).unwrap();
    assert_eq!(link(&mut e), Some((at(4), at(9))));
    assert!(e.undo(false) && e.undo(false));
    e.close_group();
    e.write(0, f, c, until, until, "z", &[]).unwrap();
    assert_eq!(link(&mut e), Some((at(4), at(9))));
    // The letters are undone together.
    assert!(e.undo(false) && e.undo(false));
    assert_eq!(link(&mut e), Some((at(4), at(10))));
}
/// Correcting what is written does not end it, and is undone alone.
#[test]
fn a_link_written_over_is_corrected() {
    let mut e = Editor::blank();
    let (f, c) = title(&mut e, 0);
    let (c, _) = e.write(0, f, c, P0, P0, "la web", &[]).unwrap();
    let at = |i: usize| BodyPos { p: 0, i };
    let mut c = e.link(0, f, c, P0, at(6), Some(&crate::ClickAction::Web("https://example.org/a".into()))).unwrap();
    let (mut from, mut until) = (P0, at(6));
    for l in ["q", "e", "u", " "] {
        (c, until) = e.write(0, f, c, from, until, l, &[]).unwrap();
        from = until;
    }
    let (c, d) = e.correct(0, f, c, (P0, at(3)), "Aquel", &[], until).unwrap();
    assert_eq!(d, at(6));
    let (c, _) = e.write(0, f, c, d, d, "x", &[]).unwrap();
    assert_eq!((e.logical(0, c, 0), e.link_range(0, c, at(2)).map(|x| (x.1, x.2))), ("Aquel x".into(), Some((P0, at(7)))));
    assert!(e.undo(false) && e.undo(false));
    assert_eq!(e.logical(0, c, 0), "qeu ");
    // Of a text with no link none comes.
    let (c, d) = e.write(0, f, c, at(4), at(4), "\ny", &[]).unwrap();
    let (c, d) = e.correct(0, f, c, (BodyPos { p: 1, i: 0 }, d), "Y", &[], d).unwrap();
    e.write(0, f, c, d, d, "z", &[]).unwrap();
    assert!(e.link_range(0, c, BodyPos { p: 1, i: 1 }).is_none());
}
#[test]
fn links_set_read_and_removed() {
    let mut e = Editor::blank();
    let (f, c) = title(&mut e, 0);
    let (c, _) = e.write(0, f, c, P0, P0, "Ver la web", &[]).unwrap();
    let (a, b) = (BodyPos { p: 0, i: 4 }, BodyPos { p: 0, i: 10 });
    let c = e.link(0, f, c, a, b, Some(&crate::ClickAction::Web("https://example.org/a?b=1&c=2".into()))).unwrap();
    assert_eq!(e.link_range(0, c, BodyPos { p: 0, i: 6 }).map(|l| l.0), Some(crate::ClickAction::Web("https://example.org/a?b=1&c=2".into())));
    assert_eq!(e.link_range(0, c, BodyPos { p: 0, i: 2 }), None);
    assert_eq!(e.link_range(0, c, BodyPos { p: 0, i: 10 }).map(|x| (x.1, x.2)), Some((a, b)), "at its end too");
    let bytes = e.bytes().unwrap();
    let rels = part(&bytes, "ppt/slides/_rels/slide1.xml.rels");
    assert!(rels.contains("TargetMode=\"External\"") && rels.contains("relationships/hyperlink"), "{rels}");
    let p = reread(bytes);
    assert_eq!(p.pages[0].links.len(), 1);
    assert_eq!(&*p.pages[0].links[0].target, "https://example.org/a?b=1&c=2");
    // One step to undo, and taking it away.
    assert!(e.undo(false));
    assert_eq!(e.link_range(0, c, BodyPos { p: 0, i: 6 }), None);
    assert!(e.undo(true));
    e.link(0, f, c, a, b, None).unwrap();
    assert_eq!(e.link_range(0, c, BodyPos { p: 0, i: 6 }), None);
    assert!(reread(e.bytes().unwrap()).pages[0].links.is_empty());
}

#[test]
fn a_link_takes_the_colour_it_is_given() {
    use crate::text_edit::TextFormat;
    let mut e = Editor::blank();
    let (f, c) = title(&mut e, 0);
    let (c, end) = e.write(0, f, c, P0, P0, "Ver la web", &[]).unwrap();
    let c = e.link(0, f, c, P0, end, Some(&crate::ClickAction::Web("https://example.org".into()))).unwrap();
    let ink = |e: &mut Editor| reread(e.bytes().unwrap()).pages[0].commands.iter().find_map(|c| if let Command::Text { color, .. } = c { Some(*color) } else { None }).unwrap();
    let theirs = ink(&mut e);
    e.format_value(0, f, c, P0, end, &TextFormat::Color(Some(0x00AA00))).unwrap();
    assert_eq!(ink(&mut e), 0x00AA00);
    // Another colour does not say it twice, and it stays when the link goes somewhere else.
    e.format_value(0, f, c, P0, end, &TextFormat::Color(Some(0xAA0000))).unwrap();
    e.link(0, f, c, P0, end, Some(&crate::ClickAction::Web("https://example.org/b".into()))).unwrap();
    let x = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
    assert_eq!((ink(&mut e), x.matches("hlinkClr").count()), (0xAA0000, x.matches("<a:hlinkClick").count()));
    e.format_value(0, f, c, P0, end, &TextFormat::Color(None)).unwrap();
    assert!(ink(&mut e) == theirs && !part(&e.bytes().unwrap(), "ppt/slides/slide1.xml").contains("extLst><a:ext uri=\"{A12"));
}

#[test]
fn image_and_table() {
    let mut e = Editor::blank();
    // 1×1 PNG.
    let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
    let n = e.done.len();
    e.insert_image(0, png, "png", 400, 300).unwrap();
    assert_eq!(e.done.len(), n + 1, "relación e imagen en un solo paso");
    e.insert_table(0, 2, 3).unwrap();
    let b = e.bytes().unwrap();
    let q = Package::from_bytes(b.clone()).unwrap();
    assert!(q.exists("ppt/media/imagen1.png"));
    assert!(part(&b, "ppt/slides/_rels/slide1.xml.rels").contains("../media/imagen1.png"));
    assert!(part(&b, "[Content_Types].xml").contains("image/png"));
    let p = reread(b);
    assert!(p.pages[0].commands.iter().any(|o| matches!(o, Command::Image { .. })));
    e.undo(false);
    e.undo(false);
    assert!(!e.is_modified());
}

#[test]
fn unknown_is_copied_verbatim() {
    let mut q = template::fresh();
    q.set("customXml/item1.xml", b"<raro xmlns='x'><dato/></raro>".to_vec());
    let b0 = q.write().unwrap();
    let mut e = Editor::new(b0.clone()).unwrap();
    write(&mut e, 0, "Algo");
    let b = e.bytes().unwrap();
    assert_eq!(part(&b, "customXml/item1.xml"), "<raro xmlns='x'><dato/></raro>");
    assert_eq!(part(&b, "ppt/slideMasters/slideMaster1.xml"), part(&b0, "ppt/slideMasters/slideMaster1.xml"));
    // Saving twice in a row gives the same result.
    assert_eq!(b, e.bytes().unwrap());
}

#[test]
fn notes_without_notes_master() {
    let mut q = template::fresh();
    // No notes master, like some files made by other programs.
    let pres = String::from_utf8(q.part("ppt/presentation.xml").unwrap()).unwrap();
    let pres = pres.replace("<p:notesMasterIdLst><p:notesMasterId r:id=\"rId3\"/></p:notesMasterIdLst>", "");
    q.set("ppt/presentation.xml", pres.into_bytes());
    let r = String::from_utf8(q.part("ppt/_rels/presentation.xml.rels").unwrap()).unwrap();
    let r = r.replace("<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/>", "");
    assert!(!r.contains("notesMaster\""));
    q.set("ppt/_rels/presentation.xml.rels", r.into_bytes());
    q.delete("ppt/notesMasters/notesMaster1.xml");
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    e.set_notes(0, "Hola & adiós <3").unwrap();
    let b = e.bytes().unwrap();
    assert_eq!(reread(b.clone()).notes, ["Hola & adiós <3"]);
    assert!(part(&b, "ppt/presentation.xml").contains("notesMasterIdLst"));
}

#[test]
fn broken_data_does_not_break() {
    assert!(Editor::new(b"no es un zip".to_vec()).is_err());
    let mut e = Editor::blank();
    assert!(e.set_boxes(0, &[(99_999, [0.; 4])]).is_err());
    assert!(!e.is_modified(), "un cambio fallido no deja paso");
    assert!(e.draw(7, &mut Fonts::default()).is_err());
    assert!(e.text(0, 99_999, 0, false, |_, _, _| ()).is_err());
    e.move_slide(5, 0).unwrap();
    assert_eq!(relative("ppt/slides", "ppt/media/a.png"), "../media/a.png");
    assert_eq!(relative("ppt", "ppt/slides/s.xml"), "slides/s.xml");
}

/// Found by the fuzzer: a slide or relationship identifier at the top of the range overflowed
/// when the editor worked out the next free one.
#[test]
fn identifiers_at_the_top_are_refused() {
    let mut e = Editor::blank();
    e.new_slide(None, 0).unwrap();
    let b = e.bytes().unwrap();
    let pres = part(&b, "ppt/presentation.xml");
    let rels = part(&b, "ppt/_rels/presentation.xml.rels");
    let sid = pres.split("<p:sldId id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let rid = rels.split("Id=\"rId").nth(1).unwrap().split('"').next().unwrap().to_string();
    let with = |pres: &str, rels: &str| {
        let mut q = Package::from_bytes(b.clone()).unwrap();
        q.set("ppt/presentation.xml", pres.as_bytes().to_vec());
        q.set("ppt/_rels/presentation.xml.rels", rels.as_bytes().to_vec());
        Editor::from_package(Package::from_bytes(q.write().unwrap()).unwrap())
    };
    for n in ["4294967295", "4294967294", "4293967296"] {
        let p = pres.replacen(&format!("id=\"{sid}\""), &format!("id=\"{n}\""), 1);
        assert!(with(&p, &rels).is_err(), "sldId {n}");
        let r = rels.replace(&format!("\"rId{rid}\""), &format!("\"rId{n}\""));
        let p = pres.replace(&format!("\"rId{rid}\""), &format!("\"rId{n}\""));
        assert!(with(&p, &r).is_err(), "rId{n}");
    }
    // Large identifiers that leave room are fine.
    let p = pres.replacen(&format!("id=\"{sid}\""), "id=\"2147483647\"", 1);
    let mut e = with(&p, &rels).unwrap();
    e.new_slide(None, 0).unwrap();
    assert_eq!(reread(e.bytes().unwrap()).pages.len(), 3);
}

#[test]
fn fontwork_is_inserted_bent_and_flat_while_typing() {
    let mut f = Fonts::default();
    let mut e = Editor::blank();
    let s = render::fontwork::GALLERY[1];
    let id = e.insert_fontwork(0, &s, "Hola", [100., 100., 300., 120.]).unwrap();
    let (p, shapes) = e.draw(0, &mut f).unwrap();
    let v = shapes.iter().find(|x| x.id == id).unwrap();
    assert_eq!(v.fontwork.as_ref().map(|w| w.0.as_str()), Some("textArchUp"));
    let figures = |p: &Page| p.commands.iter().filter(|c| matches!(c, render::Command::Figure(_))).count();
    assert!(figures(&p) >= 4, "one figure per letter");
    // Typing in it: plain text, which can be edited as any other.
    e.set_flat(Some(id));
    let (p, _) = e.draw(0, &mut f).unwrap();
    assert_eq!(figures(&p), 0);
    e.set_flat(None);
    // Its handles change the warp, and back to plain text.
    e.set_warp(0, id, Some("textWave1"), &[("adj1".into(), 10000.), ("adj2".into(), 0.)]).unwrap();
    let (_, shapes) = e.draw(0, &mut f).unwrap();
    let w = shapes.iter().find(|x| x.id == id).and_then(|x| x.fontwork.clone()).unwrap();
    assert_eq!(w, ("textWave1".to_string(), vec![("adj1".to_string(), 10000.), ("adj2".to_string(), 0.)]));
    assert!(e.undo(false));
    let (_, shapes) = e.draw(0, &mut f).unwrap();
    assert_eq!(shapes.iter().find(|x| x.id == id).and_then(|x| x.fontwork.clone()).map(|w| w.0), Some("textArchUp".to_string()));
    // Saved and read again, it is still there.
    let b = e.bytes().unwrap();
    let mut e = Editor::new(b).unwrap();
    let (_, shapes) = e.draw(0, &mut f).unwrap();
    assert!(shapes.iter().any(|x| x.fontwork.is_some()));
    assert!(e.insert_fontwork(0, &render::fontwork::Style { preset: "ellipse", ..s }, "x", [0., 0., 1., 1.]).is_err());
}
#[test]
fn what_changes_nothing_is_not_a_change() {
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    e.mark_saved();
    // Already in front, where it was, with the transition it had, and shown.
    e.z_order(0, &[id], true).unwrap();
    e.set_boxes(0, &[(id, [10., 10., 50., 50.])]).unwrap();
    let t = e.transition(0);
    e.set_transition(0, t).unwrap();
    e.hide(0, false).unwrap();
    assert!(!e.is_modified());
    e.hide(0, true).unwrap();
    assert!(e.is_modified());
    assert!(e.undo(false) && !e.hidden(0) && !e.is_modified());
    // What can be done again still can.
    e.z_order(0, &[id], true).unwrap();
    assert!(e.can().1);
}

#[test]
fn macros_are_said_not_to_run_and_kept() {
    let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    q.set("ppt/vbaProject.bin", vec![1; 9]);
    let b = q.write().unwrap();
    assert_eq!(reread(b.clone()).warnings, ["las macros no se ejecutan; se conservan al guardar en este formato"]);
    let mut e = Editor::new(b).unwrap();
    write(&mut e, 0, "hola");
    assert_eq!(part_bytes(&e.bytes().unwrap(), "ppt/vbaProject.bin"), vec![1; 9]);
}
fn part_bytes(b: &[u8], n: &str) -> Vec<u8> {
    Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()
}

/// What can be undone has a limit by its size and by its number, and a change made of several goes
/// on being one when it is reached.
#[test]
fn undo_is_limited_and_groups_are_still_one() {
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    let moved = |e: &mut Editor, i: usize| e.set_boxes(0, &[(id, [10., 10. + i as f32, 50., 50.])]);
    (1..600).for_each(|i| moved(&mut e, i).unwrap());
    assert_eq!(e.done.len(), 500);
    let place = |e: &mut Editor| e.draw(0, &mut Fonts::default()).unwrap().1.into_iter().find(|x| x.id == id).unwrap().bbox[1];
    e.group(|e| (700..710).try_for_each(|i| moved(e, i))).unwrap();
    assert_eq!((e.done.len(), place(&mut e)), (500, 719.));
    assert!(e.undo(false));
    assert_eq!(place(&mut e), 609.);
    assert!(e.undo(true));
    // More changes in one than the steps that are kept.
    e.group(|e| (1000..1600).try_for_each(|i| moved(e, i))).unwrap();
    assert_eq!(place(&mut e), 1609.);
    assert!(e.undo(false));
    assert_eq!(place(&mut e), 719.);
    let n = e.done.len();
    assert!(e.all_or_nothing(|e| (2000..2600).try_for_each(|i| moved(e, i)).and(Err("no".into()))).is_err());
    assert_eq!((e.done.len(), place(&mut e)), (n, 719.));
    let each = e.done[200].weight;
    assert!(each > 1000, "{each}");
    e.forget_old_steps(each * 10);
    assert!((9..=12).contains(&e.done.len()), "{}", e.done.len());
}
/// LibreOffice takes how a new slide is from what is written in the placeholders of the master and of
/// each layout: with none, its titles had 18 points and no font.
#[test]
fn placeholders_of_the_master_have_words() {
    let mut e = Editor::blank();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut seen = 0;
    for p in std::iter::once("ppt/slideMasters/slideMaster1.xml".to_string()).chain((1..=6).map(|k| format!("ppt/slideLayouts/slideLayout{k}.xml"))) {
        q.xml(&p).unwrap().walk(&mut |s| {
            let of_text = |n: &ooxml::xml::Node| !matches!(n.attr("type"), Some("dt" | "ftr" | "sldNum"));
            if s.is("sp") && s.find("ph").is_some_and(of_text) {
                assert!(s.find("t").is_some_and(|t| !t.text.trim().is_empty()), "{p}: {:?}", s.find("cNvPr"));
                seen += 1;
            }
        });
    }
    assert_eq!(seen, 12);
}
