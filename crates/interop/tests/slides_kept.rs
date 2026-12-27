//! What the slides changed at random found, one thing at a time: what is left after a change, and what a
//! presentation or a drawing has to keep in ODF.
use interop::slides::put;
use interop::{strict, PNG};
use presentation::animation::Effect;
use presentation::edit::*;
use presentation::transition::Direction;
use presentation::{FillLook, Gradient, ShapeView};
use render::{Command, Fonts, Paint};

const BOX: [f32; 4] = [100., 200., 200., 100.];
const P0: BodyPos = BodyPos { p: 0, i: 0 };

fn views(e: &mut Editor, i: usize) -> Vec<ShapeView> {
    e.draw(i, &mut Fonts::default()).unwrap().1
}
fn place(e: &mut Editor, i: usize, kind: &str) -> ShapeView {
    views(e, i).into_iter().find(|s| s.placeholder.as_deref() == Some(kind)).unwrap()
}
fn slide(b: &[u8], n: usize) -> String {
    String::from_utf8(testdir::package::parts(b).unwrap().into_iter().find(|p| p.0 == format!("ppt/slides/slide{n}.xml")).unwrap().1).unwrap()
}
fn sound(e: &mut Editor) -> Vec<u8> {
    let b = e.bytes().unwrap();
    let v = strict::problems(&b);
    assert!(v.is_empty(), "{v:?}");
    b
}
/// The same presentation, or drawing, saved in ODF and opened; and what was warned.
fn through_odf(e: &mut Editor, drawing: bool) -> (Editor, Vec<String>) {
    let b = sound(e);
    let o = if drawing { odf::slides::from_pptx_drawing(&b) } else { odf::slides::from_pptx(&b) }.unwrap();
    (Editor::new(odf::slides::to_pptx(&o.bytes).unwrap().bytes).unwrap(), o.warnings)
}
fn letters(e: &mut Editor, i: usize) -> Vec<(String, f32, f32, f32)> {
    let p = e.page(i, &mut Fonts::default()).unwrap();
    p.commands.iter().filter_map(|c| if let Command::Text { x, y, size, shape, .. } = c { Some((shape.text.to_string(), *x, *y, *size)) } else { None }).collect()
}
fn with_text(e: &mut Editor, t: &str) -> (u32, u32) {
    let id = e.insert_text_box(0, BOX).unwrap();
    (id, e.write(0, id, 0, P0, P0, t, &[]).unwrap().0)
}
fn footer() -> Footer {
    Footer { date: Some(FooterDate::Fixed("24 de mayo".into())), number: true, text: Some("Pie".into()) }
}

// ---------- After a change ----------

#[test]
fn another_footer_keeps_its_look_and_its_effects() {
    let mut e = Editor::blank();
    e.set_footer(&[0], &footer(), false).unwrap();
    let id = place(&mut e, 0, "ftr").id;
    e.set_color(0, &[id], false, Some(0xFFEE00)).unwrap();
    e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    e.set_footer(&[0], &Footer { text: Some("Otro".into()), ..footer() }, false).unwrap();
    assert_eq!(e.footer(0).text.as_deref(), Some("Otro"));
    assert_eq!(e.animation_list(0).len(), 1);
    assert!(slide(&sound(&mut e), 1).contains("FFEE00"));
    // Without it, what was of it goes too.
    e.set_footer(&[0], &Footer::default(), false).unwrap();
    assert!(e.animation_list(0).is_empty());
    sound(&mut e);
}

#[test]
fn effects_go_with_a_group_undone_and_with_the_place_of_another_layout() {
    let mut e = Editor::blank();
    let v: Vec<(u32, [f32; 4])> = [10., 200.].map(|x| (e.insert_shape(0, 0, [x, 10., 50., 50.]).unwrap(), [x, 10., 50., 50.])).into();
    let g = e.group_shapes(0, &v).unwrap();
    e.set_effect(0, &[g], Some((Effect::Fade, false))).unwrap();
    e.ungroup(0, g).unwrap();
    assert!(e.animation_list(0).is_empty());
    sound(&mut e);
    let id = place(&mut e, 0, "subTitle").id;
    e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    e.change_layout(0, 4).unwrap();
    assert!(e.animation_list(0).is_empty());
    sound(&mut e);
}

#[test]
fn a_connector_pasted_alone_is_joined_to_nothing() {
    let mut e = Editor::blank();
    let b = [100., 100., 60., 40.];
    let a = e.insert_shape(0, 0, b).unwrap();
    let c = e.insert_line(0, (160., 120.), (300., 200.), ["none", "none"], [Some(Union { shape: a, position: 3 }), None]).unwrap();
    let clip = e.copy(0, &[(c, [160., 120., 140., 80.])]).unwrap();
    e.delete_shapes(0, &[a]).unwrap();
    let n = e.paste(0, &clip).unwrap()[0];
    assert!(e.joins(0, n).iter().all(Option::is_none));
    sound(&mut e);
}

#[test]
fn a_look_takes_the_place_of_a_picture() {
    let mut e = Editor::blank();
    let v = [10., 200.].map(|x| e.insert_shape(0, 0, [x, 10., 50., 50.]).unwrap());
    e.set_color(0, &[v[0]], false, None).unwrap();
    e.set_picture_fill(0, &[v[1]], PNG.to_vec(), "png").unwrap();
    let look = e.pick_look(0, v[0], None, None, None).unwrap();
    e.put_look(0, &[v[1]], &look).unwrap();
    assert!(!slide(&sound(&mut e), 1).contains("blipFill"));
}

#[test]
fn a_title_has_no_levels() {
    let mut e = Editor::blank();
    let t = place(&mut e, 0, "ctrTitle");
    let body = e.write(0, t.id, t.text.unwrap().body, P0, P0, "Informe", &[]).unwrap().0;
    let was = letters(&mut e, 0);
    e.paragraphs(0, t.id, body, 0, 0, ParaFormat::Level(1), &[(0, 0)]).unwrap();
    assert_eq!(letters(&mut e, 0), was);
}

#[test]
fn saving_again_gives_the_same_and_so_does_redoing() {
    let mut e = Editor::blank();
    e.set_notes(0, "Notas").unwrap();
    e.add_comment(0, "Ana", "Mira", (20., 20.)).unwrap();
    assert!(e.bytes().unwrap() == e.bytes().unwrap(), "the names of the parts change");
    e.set_theme(2).unwrap();
    let mut other = Editor::blank();
    e.apply_design(&mut other, None).unwrap();
    let last = e.bytes().unwrap();
    while e.undo(false) {}
    while e.undo(true) {}
    let parts = |b: &[u8]| testdir::package::parts(b).unwrap().into_iter().collect::<std::collections::BTreeMap<_, _>>();
    let (a, b) = (parts(&last), parts(&e.bytes().unwrap()));
    assert!(a.keys().eq(b.keys()));
    assert_eq!(a.iter().filter(|(k, v)| b[*k] != **v).map(|x| x.0).collect::<Vec<_>>(), Vec::<&String>::new());
}

/// Flipping a group is flipping what it has: the pictures are mirrored, and the letters are written as those
/// of a shape flipped by itself.
#[test]
fn a_flipped_group_is_seen_as_its_shapes_flipped() {
    let seen = |group: bool, horizontal: bool| {
        let mut e = Editor::blank_drawing();
        let id = with_text(&mut e, "una\ndos").0;
        let mut ids = vec![id, e.insert_image(0, PNG.to_vec(), "png", 160, 120).unwrap()];
        let v: Vec<(u32, [f32; 4])> = views(&mut e, 0).iter().filter(|s| ids.contains(&s.id)).map(|s| (s.id, s.bbox)).collect();
        if group {
            ids = vec![e.group_shapes(0, &v).unwrap()];
        } else {
            // Where they are after going to the other side of what both take.
            let k = if horizontal { 0 } else { 1 };
            let (a, z) = v.iter().fold((f32::MAX, f32::MIN), |m, (_, b)| (m.0.min(b[k]), m.1.max(b[k] + b[k + 2])));
            let there: Vec<_> = v.iter().map(|(id, b)| (*id, { let mut b = *b; b[k] = a + z - b[k] - b[k + 2]; b })).collect();
            e.set_boxes(0, &there).unwrap();
        }
        e.flip_shapes(0, &ids, horizontal).unwrap();
        let p = e.page(0, &mut Fonts::default()).unwrap();
        p.commands.iter().filter_map(|c| match c {
            Command::Text { x, y, shape, rotation, .. } => Some(format!("{} {x:.1} {y:.1} {rotation:.1}", shape.text)),
            Command::Image { x, y, w, h, .. } => Some(format!("picture {x:.1} {y:.1} {w:.1} {h:.1}")),
            Command::Figure(f) => matches!(f.fill, Some(Paint::Image { .. })).then(|| format!("{:.1?} {:.1?}", f.contours, if let Some(Paint::Image { m, .. }) = &f.fill { m.map(|v| (v * 10.).round()) } else { [0.; 6] })),
            _ => None,
        }).collect::<Vec<_>>()
    };
    for horizontal in [true, false] {
        let (a, b) = (seen(true, horizontal), seen(false, horizontal));
        assert!(!a.is_empty());
        assert_eq!(a, b, "{horizontal}");
    }
}

// ---------- In ODF ----------

#[test]
fn footers_with_something_of_their_own_are_kept_in_odf() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.set_footer(&[0, 1], &footer(), false).unwrap();
    let ids = ["dt", "ftr", "sldNum"].map(|k| place(&mut e, 0, k).id);
    e.set_color(0, &[ids[0]], false, Some(0xFFEE00)).unwrap();
    e.set_boxes(0, &[(ids[1], [40., 60., 300., 30.])]).unwrap();
    e.set_effect(0, &[ids[2]], Some((Effect::Fade, false))).unwrap();
    let mut r = through_odf(&mut e, false).0;
    assert_eq!([r.footer(0), r.footer(1)], [footer(), footer()]);
    let v = ["dt", "ftr", "sldNum"].map(|k| place(&mut r, 0, k));
    assert!((v[1].bbox[0] - 40.).abs() < 0.1 && (v[1].bbox[1] - 60.).abs() < 0.1, "{:?}", v[1].bbox);
    assert_eq!(r.animation_list(0).iter().map(|a| (a.shape, a.effect)).collect::<Vec<_>>(), [(Some(v[2].id), Some(Effect::Fade))]);
    assert!(slide(&r.bytes().unwrap(), 1).to_uppercase().contains("FFEE00"));
}

/// The master, the layout or neither may have a place for them.
#[test]
fn footers_that_the_master_does_not_have_are_seen_in_odf() {
    for without in [&["slideLayouts/"][..], &["slideMasters/"], &["slideLayouts/", "slideMasters/"]] {
        let mut e = Editor::blank();
        e.set_footer(&[0], &footer(), false).unwrap();
        let ids = ["dt", "ftr", "sldNum"].map(|k| place(&mut e, 0, k).id);
        e.set_boxes(0, &[(ids[0], [20., 460., 200., 30.]), (ids[1], [240., 460., 200., 30.]), (ids[2], [460., 460., 200., 30.])]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let names: Vec<String> = q.names().filter(|n| without.iter().any(|w| n.contains(w)) && !n.contains("_rels")).map(String::from).collect();
        for n in names {
            let s = String::from_utf8(q.part(&n).unwrap()).unwrap();
            let own = |p: &str| ["dt", "ftr", "sldNum"].iter().any(|k| p.contains(&format!("type=\"{k}\"")));
            let v: Vec<String> = s.split("<p:sp>").enumerate().map(|(k, p)| match p.split_once("</p:sp>") {
                Some((a, rest)) if k > 0 => if own(a) { rest.to_string() } else { format!("<p:sp>{p}") },
                _ => p.to_string(),
            }).collect();
            q.set(&n, v.concat().into_bytes());
        }
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let mut r = through_odf(&mut e, false).0;
        assert_eq!(r.footer(0), footer(), "{without:?}");
        let (was, now) = (letters(&mut e, 0), letters(&mut r, 0));
        assert_eq!(was.len(), 3, "{was:?}");
        assert_eq!(was.len(), now.len(), "{without:?} {now:?}");
        for (a, b) in was.iter().zip(&now) {
            assert!(a.0 == b.0 && [a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 0.5), "{without:?} {a:?} {b:?}");
        }
    }
}

#[test]
fn tables_and_charts_keep_their_effects_in_odf() {
    let mut e = Editor::blank();
    put(&mut e, 0, "chart").unwrap();
    e.insert_table(0, 2, 2).unwrap();
    let ids: Vec<u32> = views(&mut e, 0).iter().filter(|s| s.placeholder.is_none()).map(|s| s.id).collect();
    e.set_effect(0, &ids, Some((Effect::Wipe(Direction::Up), false))).unwrap();
    let n = e.animation_list(0).len();
    assert!(n >= 2);
    assert_eq!(through_odf(&mut e, false).0.animation_list(0).len(), n);
}

#[test]
fn letters_are_the_same_in_odf() {
    let mut e = Editor::blank();
    let (id, b) = with_text(&mut e, "alto bajo");
    e.format_value(0, id, b, P0, BodyPos { p: 0, i: 4 }, &TextFormat::Baseline(30)).unwrap();
    // The second level of a subtitle, which has its own size and no bullet.
    let t = place(&mut e, 0, "subTitle");
    let body = e.write(0, t.id, t.text.unwrap().body, P0, P0, "Segundo", &[]).unwrap().0;
    e.paragraphs(0, t.id, body, 0, 0, ParaFormat::Level(1), &[(0, 0)]).unwrap();
    // On smaller slides everything is made smaller, and loose letters are too.
    e.set_slide_size(720., 540., true).unwrap();
    let (was, now) = (letters(&mut e, 0), letters(&mut through_odf(&mut e, false).0, 0));
    assert!(was.iter().any(|l| l.0 == "alto" && l.3 < 12.) && was.iter().all(|l| !l.0.contains('•')), "{was:?}");
    assert_eq!(was.len(), now.len(), "{now:?}");
    for (a, b) in was.iter().zip(&now) {
        assert!(a.0 == b.0 && [a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 0.05), "{a:?} {b:?}");
    }
}

#[test]
fn text_goes_on_wrapping_in_what_was_made_a_curve() {
    let mut e = Editor::blank_drawing();
    let (id, _) = with_text(&mut e, "Una línea larga que no cabe en su cuadro de ninguna manera");
    e.to_curves(0, &[id]).unwrap();
    let rows = |e: &mut Editor| letters(e, 0).iter().map(|l| l.2 as i32).collect::<std::collections::BTreeSet<_>>().len();
    let n = rows(&mut e);
    assert!(n > 1);
    assert_eq!(rows(&mut through_odf(&mut e, true).0), n);
}

#[test]
fn a_fontwork_without_letters_is_not_seen_in_odf() {
    let mut e = Editor::blank_drawing();
    put(&mut e, 0, "wordart").unwrap();
    let s = views(&mut e, 0)[0].clone();
    let t = s.text.unwrap();
    let end = e.text_end(0, t.body);
    e.delete_text(0, s.id, t.body, P0, end).unwrap();
    let seen = |e: &mut Editor| e.page(0, &mut Fonts::default()).unwrap().commands.len();
    assert_eq!(seen(&mut through_odf(&mut e, true).0), seen(&mut e));
}

#[test]
fn what_odf_cannot_say_is_warned_about() {
    let mut e = Editor::blank();
    put(&mut e, 0, "wordart").unwrap();
    let v: Vec<ShapeView> = views(&mut e, 0).into_iter().filter(|s| s.placeholder.is_none()).collect();
    assert!(!through_odf(&mut e, false).1.iter().any(|w| w.contains("Fontwork")));
    e.set_color(0, &[v[0].id], false, Some(0xFFEE00)).unwrap();
    assert!(through_odf(&mut e, false).1.iter().any(|w| w.contains("Fontwork")));
    let t = e.insert_table(0, 2, 2).unwrap();
    let s = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    let v: Vec<(u32, [f32; 4])> = views(&mut e, 0).iter().filter(|f| [t, s].contains(&f.id)).map(|s| (s.id, s.bbox)).collect();
    let g = e.group_shapes(0, &v).unwrap();
    let said = |e: &mut Editor| through_odf(e, false).1.iter().any(|w| w.contains("tablas giradas"));
    assert!(!said(&mut e));
    let b = views(&mut e, 0).iter().find(|s| s.id == g).unwrap().bbox;
    e.rotate_shapes(0, &[(g, b, 30.)]).unwrap();
    assert!(said(&mut e));
}

/// In ODF a gradient goes by the box that the turned shape takes: it is still seen as it was.
#[test]
fn the_gradient_of_a_turned_shape_is_as_long_in_odf() {
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, BOX).unwrap();
    e.set_fill(0, &[id], &FillLook::Gradient(Gradient { angle: 90., ..Gradient::two(0xFF0000, 0x0000FF) }), 0.).unwrap();
    e.rotate_shapes(0, &[(id, BOX, 30.)]).unwrap();
    // Where it begins and ends to change.
    let ends = |e: &mut Editor| {
        let p = e.page(0, &mut Fonts::default()).unwrap();
        p.commands.iter().find_map(|c| match c {
            Command::Figure(f) => match &f.fill {
                Some(Paint::Linear { a, b, stops }) => {
                    let from = stops.iter().rev().find(|s| s.1 == 0xFF0000).unwrap().0;
                    let until = stops.iter().find(|s| s.1 == 0x0000FF).unwrap().0;
                    let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                    let (p, q) = (at(from), at(until));
                    Some((q.0 - p.0).hypot(q.1 - p.1))
                }
                _ => None,
            },
            _ => None,
        }).unwrap()
    };
    let (was, now) = (ends(&mut e), ends(&mut through_odf(&mut e, false).0));
    assert!((was - 100.).abs() < 1. && (was - now).abs() < 1., "{was} {now}");
}

#[test]
fn a_small_picture_is_cropped_as_finely_in_odf() {
    let mut e = Editor::blank();
    let id = e.insert_image(0, PNG.to_vec(), "png", 16, 16).unwrap();
    let b = views(&mut e, 0).iter().find(|s| s.id == id).unwrap().bbox;
    e.set_crop(0, id, [0.1, 0., 0.25, 0.1], b).unwrap();
    let crop = |e: &mut Editor| {
        let s = slide(&e.bytes().unwrap(), 1);
        let s = s.split("<a:srcRect").nth(1).unwrap().split('>').next().unwrap().to_string();
        ["l", "r", "b"].map(|k| s.split(&format!(" {k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<i64>().unwrap())
    };
    let (was, now) = (crop(&mut e), crop(&mut through_odf(&mut e, false).0));
    assert!(was.iter().zip(now).all(|(a, b)| (a - b).abs() < 3), "{was:?} {now:?}");
}
