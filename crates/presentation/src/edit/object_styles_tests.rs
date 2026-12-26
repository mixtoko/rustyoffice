use super::*;
use crate::FillLook;

fn squares(n: usize) -> (Editor, Vec<u32>) {
    let mut e = Editor::blank_drawing();
    let ids = (0..n).map(|k| e.insert_shape(0, 0, [20. + 90. * k as f32, 20., 80., 60.]).unwrap()).collect();
    (e, ids)
}
fn look(e: &mut Editor, id: u32) -> Look {
    e.pick_look(0, id, None, None, None).unwrap()
}
fn fill(e: &mut Editor, id: u32) -> FillLook {
    e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().look.fill.clone()
}
fn save(e: &mut Editor, name: &str, id: u32) {
    let l = look(e, id);
    e.set_object_style(name, 0, id, &l).unwrap();
}
fn names(e: &Editor) -> Vec<String> {
    e.object_styles().into_iter().map(|s| s.name).collect()
}

#[test]
fn a_style_changes_its_shapes() {
    let (mut e, v) = squares(4);
    let solid = FillLook::Solid;
    e.set_fill(0, &v[..1], &solid(0xFF0000), 0.).unwrap();
    save(&mut e, "Aviso", v[0]);
    e.put_object_style(0, &v[1..3], Some("Aviso")).unwrap();
    assert_eq!([0, 1, 2].map(|k| fill(&mut e, v[k])), [solid(0xFF0000), solid(0xFF0000), solid(0xFF0000)]);
    assert_eq!(e.object_style_of(0, v[1]).as_deref(), Some("Aviso"));
    assert!(e.object_style_of(0, v[3]).is_none());
    // One has something of its own.
    e.set_fill(0, &v[2..3], &solid(0x00FF00), 0.).unwrap();
    e.set_line(0, &v[..1], Some(5.), None).unwrap();
    e.set_fill(0, &v[..1], &solid(0x0000FF), 0.).unwrap();
    let steps = e.undo_steps();
    save(&mut e, "Aviso", v[0]);
    assert_eq!(e.undo_steps(), steps + 1);
    assert_eq!([0, 1, 2].map(|k| fill(&mut e, v[k])), [solid(0x0000FF), solid(0x0000FF), solid(0x00FF00)]);
    let widths: Vec<_> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().filter(|s| v[..3].contains(&s.id)).map(|s| s.look.line.as_ref().map(|l| l.width)).collect();
    assert_eq!(widths, [Some(5.); 3]);
    e.undo(false);
    assert_eq!([0, 1].map(|k| fill(&mut e, v[k])), [solid(0x0000FF), solid(0xFF0000)]);
    e.undo(true);
    // Without it, they stay as they are.
    e.remove_object_style("Aviso").unwrap();
    assert!(names(&e).is_empty() && e.object_style_of(0, v[1]).is_none());
    assert_eq!(fill(&mut e, v[1]), solid(0x0000FF));
    assert!(e.put_object_style(0, &v, Some("Aviso")).is_err());
}
#[test]
fn the_letters_go_too() {
    let (mut e, v) = squares(2);
    for id in &v {
        e.write(0, *id, 0, BodyPos::default(), BodyPos::default(), "uno dos", &[]).unwrap();
    }
    let whole = |e: &mut Editor, id: u32, f: TextFormat| e.format_value(0, id, 0, BodyPos::default(), BodyPos { p: 0, i: 7 }, &f).unwrap();
    whole(&mut e, v[0], TextFormat::Size(30.));
    save(&mut e, "Rótulo", v[0]);
    e.put_object_style(0, &v[1..], Some("Rótulo")).unwrap();
    // A word is made bold in one: it stays so, and follows the size.
    e.format_value(0, v[1], 0, BodyPos::default(), BodyPos { p: 0, i: 3 }, &TextFormat::Bold(true)).unwrap();
    whole(&mut e, v[0], TextFormat::Size(12.));
    whole(&mut e, v[0], TextFormat::Italic(true));
    save(&mut e, "Rótulo", v[0]);
    let x = &e.xml(0).unwrap().0;
    let runs: Vec<_> = tree_of(&x.root).unwrap().find(v[1]).unwrap().child("txBody").unwrap().elems().find(|p| p.is("p")).unwrap().elems().filter(|r| r.is("r")).map(|r| ["sz", "i", "b"].map(|k| r.child("rPr").and_then(|r| r.attr(k)))).collect();
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|r| r[0].as_deref() == Some("1200") && r[1].as_deref() == Some("1")), "{runs:?}");
    assert_eq!(runs.iter().map(|r| r[2].as_deref() == Some("1")).collect::<Vec<_>>(), [true, false]);
}
#[test]
fn they_are_saved_with_the_presentation() {
    let (mut e, v) = squares(2);
    e.set_fill(0, &v[..1], &FillLook::Solid(0xFF0000), 0.).unwrap();
    save(&mut e, "Con \"comillas\" & más", v[0]);
    let b = e.bytes().unwrap();
    let mut e = Editor::new(b).unwrap();
    assert_eq!(names(&e), ["Con \"comillas\" & más"]);
    assert!(e.uses_object_styles() && !e.changed_object_styles());
    let ids: Vec<u32> = e.draw(0, &mut Fonts::default()).unwrap().1.iter().map(|s| s.id).collect();
    assert_eq!(e.object_style_of(0, ids[0]).as_deref(), Some("Con \"comillas\" & más"));
    e.put_object_style(0, &ids[1..], Some("Con \"comillas\" & más")).unwrap();
    assert_eq!(fill(&mut e, ids[1]), FillLook::Solid(0xFF0000));
    // The last one that goes leaves nothing behind.
    e.remove_object_style("Con \"comillas\" & más").unwrap();
    let e = Editor::new(e.bytes().unwrap()).unwrap();
    assert!(names(&e).is_empty() && own_ext(&e.pres.root).is_none());
}
#[test]
fn what_makes_no_sense() {
    let (mut e, v) = squares(1);
    let l = look(&mut e, v[0]);
    for n in ["", "  ", "a\nb", &"x".repeat(LONGEST + 1)] {
        assert!(e.set_object_style(n, 0, v[0], &l).is_err());
    }
    assert!(e.set_object_style("a", 0, 9999, &l).is_err());
    // A loop of styles, each one from the other.
    save(&mut e, "a", v[0]);
    save(&mut e, "b", v[0]);
    e.change_doc(|d| {
        let mut s = d.styles.take().unwrap().to_vec();
        (s[0].parent, s[1].parent) = (Some("b".into()), Some("a".into()));
        d.styles = Some(Arc::new(s));
    }).unwrap();
    e.set_fill(0, &v, &FillLook::Solid(0x123456), 0.).unwrap();
    save(&mut e, "a", v[0]);
    let s = e.object_styles();
    assert_eq!(said(s[0].sample.child("spPr"), &FILLS), said(s[1].sample.child("spPr"), &FILLS));
}
/// A style with colours of the theme changes with them, and so does what has it.
#[test]
fn it_follows_the_theme() {
    let (mut e, v) = squares(4);
    let accent = |k: u32, rgb: u32| (81 + 20 * k) << 24 | rgb;
    e.write(0, v[0], 0, BodyPos::default(), BodyPos::default(), "uno", &[]).unwrap();
    e.write(0, v[1], 0, BodyPos::default(), BodyPos::default(), "dos", &[]).unwrap();
    e.set_color(0, &v[..1], false, Some(accent(1, 0xED7D31))).unwrap();
    e.format_value(0, v[0], 0, BodyPos::default(), BodyPos { p: 0, i: 3 }, &TextFormat::Color(Some(accent(3, 0xFFC000)))).unwrap();
    save(&mut e, "Tema", v[0]);
    e.put_object_style(0, &v[1..3], Some("Tema")).unwrap();
    // Seen the same, but it is not of the theme: it is its own.
    e.set_color(0, &v[2..3], false, Some(0xED7D31)).unwrap();
    let mut colors = e.colors_and_fonts(0).unwrap();
    colors.0[5] = 0x00AA00;
    colors.0[7] = 0x0000AA;
    e.set_colors_and_fonts("Otros", colors.0, &colors.1, &colors.2).unwrap();
    let seen = |e: &mut Editor| [0, 1, 2, 3].map(|k| if let FillLook::Solid(c) = fill(e, v[k]) { c & 0xFF_FFFF } else { 0 });
    let now = seen(&mut e);
    assert_eq!(now[..3], [0x00AA00, 0x00AA00, 0xED7D31]);
    e.put_object_style(0, &v[3..], Some("Tema")).unwrap();
    assert_eq!(seen(&mut e)[3], 0x00AA00);
    // Another colour of the theme in the style, and what follows it.
    e.set_color(0, &v[..1], false, Some(accent(0, 0x4472C4))).unwrap();
    save(&mut e, "Tema", v[0]);
    let now = seen(&mut e);
    assert_eq!((now[1], now[2], now[3]), (now[0], 0xED7D31, now[0]));
    let mut o = String::new();
    e.xml(0).unwrap().0.root.find(v[1]).unwrap().write(&mut o);
    assert!(o.contains("schemeClr val=\"accent1\"") && o.contains("schemeClr val=\"accent4\"") && !o.contains("accent2"), "{o}");
    let b = String::from_utf8(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().part("ppt/presentation.xml").unwrap().to_vec()).unwrap();
    let own = b.split_once("<ro:styles").unwrap().1;
    assert!(own.contains("accent1") && own.contains("accent4") && !own.contains("srgbClr"), "{own}");
}
/// With a usual look for the new shapes: one of them is kept as a style, and a style goes over it.
#[test]
fn over_the_usual_look() {
    let (mut e, v) = squares(2);
    let plain = look(&mut e, v[1]);
    let bare = shape_look(&mut e, v[1]);
    e.set_object_style("Llana", 0, v[1], &plain).unwrap();
    e.set_color(0, &v[..1], false, Some(101 << 24 | 0xED7D31)).unwrap();
    e.set_line(0, &v[..1], Some(6.), None).unwrap();
    e.make_usual(0, v[0]).unwrap();
    let usual = shape_look(&mut e, v[0]);
    let new = [0, 1, 2].map(|k| e.insert_shape(0, 0, [20. + 90. * k as f32, 120., 80., 60.]).unwrap());
    assert_eq!(shape_look(&mut e, new[0]), usual);
    save(&mut e, "De serie", new[0]);
    e.put_object_style(0, &new[1..2], Some("Llana")).unwrap();
    assert_eq!(shape_look(&mut e, new[1]), bare);
    e.put_object_style(0, &v[1..], Some("De serie")).unwrap();
    assert_eq!(shape_look(&mut e, v[1]), usual);
    // Another usual one does not touch who has the style.
    e.set_color(0, &new[2..], false, Some(0x112233)).unwrap();
    e.make_usual(0, new[2]).unwrap();
    assert_eq!(shape_look(&mut e, v[1]), usual);
}
fn shape_look(e: &mut Editor, id: u32) -> (FillLook, Option<(u32, f32)>) {
    let l = e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().look.clone();
    (l.fill.clone(), l.line.as_ref().map(|l| (l.color, l.width)))
}
