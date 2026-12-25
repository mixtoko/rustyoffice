use super::*;

fn fonts() -> Fonts {
    Fonts::default()
}
fn kinds(v: &[Issue]) -> Vec<(usize, &'static str)> {
    let name = |p: Problem| match p {
        Problem::NoTitle => "document",
        Problem::NoSlideTitle => "title",
        Problem::NoAltText => "alt",
        Problem::NoHeaderRow => "header",
        Problem::MergedCells => "merged",
        Problem::ReadingOrder => "order",
        Problem::LowContrast { .. } => "contrast",
        Problem::BareLink => "link",
        _ => "?",
    };
    v.iter().map(|i| (i.place.map_or(99, |p| p.slide), name(i.problem))).collect()
}
fn write(e: &mut Editor, i: usize, c: [f32; 4], s: &str, f: &[TextFormat]) -> u32 {
    let id = e.insert_text_box(i, c).unwrap();
    e.write(i, id, 0, BodyPos::default(), BodyPos::default(), s, f).unwrap();
    id
}

#[test]
fn found_and_put_right() {
    let mut f = fonts();
    let mut e = Editor::blank();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
    assert_eq!(kinds(&e.check_accessibility(&mut f, "", false)), [(99, "document"), (0, "title")]);
    e.set_slide_title(0, "  Uno ").unwrap();
    assert!(e.check_accessibility(&mut f, "T", false).is_empty());
    // A slide without a place for the title, with everything wrong.
    let blank = e.layouts().iter().position(|n| n == "En blanco").unwrap();
    let k = e.new_slide(Some(0), blank).unwrap();
    let (w, h) = e.size_of(k);
    write(&mut e, k, [w * 0.1, h * 0.7, w * 0.3, 40.], "abajo", &[]);
    write(&mut e, k, [w * 0.1, h * 0.4, w * 0.3, 40.], "arriba", &[TextFormat::Color(Some(0xE0E0E0))]);
    let picture = e.insert_image(k, png, "png", 8, 4).unwrap();
    let table = e.insert_table(k, 2, 2).unwrap();
    let mut l = e.table_look(k, table).unwrap();
    l.flags[0] = false;
    e.set_table_look(k, table, &l, false).unwrap();
    let v = e.check_accessibility(&mut f, "T", false);
    let mut seen = kinds(&v);
    seen.sort_unstable();
    assert_eq!(seen, [(k, "alt"), (k, "contrast"), (k, "header"), (k, "order"), (k, "title")], "{v:?}");
    assert_eq!(v.iter().find(|i| i.problem == Problem::ReadingOrder).unwrap().text, "abajo → arriba");
    // A drawing has neither titles nor an order.
    assert_eq!(kinds(&e.check_accessibility(&mut f, "T", true)).len(), 3);
    let before = e.edition();
    e.fix_accessibility(&mut f, &v).unwrap();
    assert_ne!(e.edition(), before);
    let mut left = kinds(&e.check_accessibility(&mut f, "T", false));
    left.sort_unstable();
    assert_eq!(left, [(k, "alt"), (k, "title")]);
    e.undo(false);
    assert_eq!(e.check_accessibility(&mut f, "T", false), v);
    e.undo(true);
    e.set_labels(k, picture, &["Imagen".into(), String::new(), "Un punto".into()]).unwrap();
    e.set_slide_title(k, "Dos").unwrap();
    assert!(e.check_accessibility(&mut f, "T", false).is_empty(), "{:?}", e.check_accessibility(&mut f, "T", false));
    // The title is the first thing, also after saving.
    let mut g = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(g.title(k), "Dos");
    assert!(g.check_accessibility(&mut f, "T", false).is_empty());
}

#[test]
fn what_would_be_covered_is_left_as_it_is() {
    let mut f = fonts();
    let mut e = Editor::blank();
    e.set_slide_title(0, "Uno").unwrap();
    let (w, h) = e.size_of(0);
    // A light text on a dark box is read well, and on the white page it would not be.
    let dark = e.insert_shape(0, 0, [w * 0.05, h * 0.5, w * 0.4, h * 0.2]).unwrap();
    e.write(0, dark, 0, BodyPos::default(), BodyPos::default(), "bajo", &[]).unwrap();
    let cover = e.insert_shape(0, 0, [w * 0.05, h * 0.2, w * 0.4, h * 0.55]).unwrap();
    write(&mut e, 0, [w * 0.1, h * 0.25, w * 0.2, 30.], "encima", &[TextFormat::Color(Some(0xFFFFFF))]);
    let v = e.check_accessibility(&mut f, "T", false);
    assert_eq!(kinds(&v), [(0, "order")], "{v:?} {cover}");
    assert!(e.fix_accessibility(&mut f, &v).is_err());
    assert_eq!(e.check_accessibility(&mut f, "T", false), v);
}

#[test]
fn links_with_words() {
    let mut f = fonts();
    let mut e = Editor::blank();
    e.set_slide_title(0, "Uno").unwrap();
    let id = write(&mut e, 0, [50., 400., 300., 40.], "ve a https://a.es/x ya", &[]);
    let body = e.draw(0, &mut f).unwrap().1.iter().find(|v| v.id == id).unwrap().text.as_ref().unwrap().body;
    let at = |i| BodyPos { p: 0, i };
    e.link(0, id, body, at(5), at(19), Some(&ClickAction::Web("https://a.es/x".into()))).unwrap();
    let v = e.check_accessibility(&mut f, "T", false);
    assert_eq!(kinds(&v), [(0, "link")], "{v:?}");
    let (body, a, b) = v[0].place.unwrap().text.unwrap();
    assert_eq!((a, b, v[0].text.as_str()), (at(5), at(19), "https://a.es/x"));
    assert!(e.set_link_text(0, id, body, a, b, " ").is_err());
    e.set_link_text(0, id, body, a, b, "la página").unwrap();
    assert!(e.check_accessibility(&mut f, "T", false).is_empty());
    let (_, s) = e.shape_label(0, id).unwrap();
    assert_eq!(s, "ve a la página ya");
    assert!(matches!(e.link_range(0, body, at(8)), Some((ClickAction::Web(u), ..)) if u == "https://a.es/x"));
}
