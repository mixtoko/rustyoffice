use super::own_look::*;
use super::transfer::record;
use super::*;
use ooxml::theme::Theme;
use ooxml::theme::picked::plain;
use render::Fonts;

const RED: [u32; 12] = [0x111111, 0xFFFFEE, 0x330000, 0xFFEEEE, 0xCC0000, 0xDD5500, 0xAA7700, 0x990033, 0x552200, 0x776600, 0x0000AA, 0x550055];
/// The letters drawn on a slide (text, font, size, colour), and the colours of its shapes.
fn seen(e: &mut Editor, i: usize) -> (Vec<(String, String, f32, u32)>, Vec<u32>) {
    let (p, _) = e.draw(i, &mut Fonts::default()).unwrap();
    let (mut letters, mut fills) = (vec![], vec![]);
    for c in &p.commands {
        match c {
            Command::Text { shape, size, color, .. } if !shape.text.trim().is_empty() => letters.push((shape.text.trim().to_string(), format!("{} {}", shape.faces[0].family, shape.width), *size, plain(*color))),
            Command::Rect { color, .. } => fills.push(plain(*color)),
            Command::Figure(f) => fills.extend(if let Some(render::Paint::Solid(c, _)) = &f.fill { Some(plain(*c)) } else { None }),
            _ => {}
        }
    }
    (letters, fills)
}
fn slide() -> (Editor, Vec<u32>) {
    let mut e = Editor::blank();
    e.set_colors_and_fonts("x", RED, "Georgia", "Verdana").unwrap();
    let t = Theme { colors: RED, ..Default::default() };
    let s = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    e.write(0, s, 0, BodyPos::default(), BodyPos::default(), "shape", &[]).unwrap();
    let b = e.insert_text_box(0, [100., 300., 200., 100.]).unwrap();
    e.write(0, b, 0, BodyPos::default(), BodyPos::default(), "accent", &[TextFormat::Color(Some(t.picked(5, 0)))]).unwrap();
    let c = e.insert_text_box(0, [400., 300., 200., 100.]).unwrap();
    e.write(0, c, 0, BodyPos::default(), BodyPos::default(), "usual", &[]).unwrap();
    // The title too, that takes its look from the master.
    let title = e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.placeholder.is_some()).unwrap().id;
    e.write(0, title, 0, BodyPos::default(), BodyPos::default(), "title", &[]).unwrap();
    (e, vec![s, b, c, title])
}
fn copied(e: &mut Editor, ids: &[u32]) -> Vec<u8> {
    let all = e.draw(0, &mut Fonts::default()).unwrap().1;
    let v: Vec<_> = ids.iter().map(|id| (*id, all.iter().find(|s| s.id == *id).unwrap().bbox)).collect();
    let c = e.copy(0, &v).unwrap();
    e.clip_bytes(0, &c).unwrap()
}
fn sorted<T: PartialOrd>(mut v: Vec<T>) -> Vec<T> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v
}

#[test]
fn shapes_are_seen_as_they_were() {
    let (mut a, ids) = slide();
    let was = seen(&mut a, 0);
    assert!(was.0.iter().any(|x| x.3 == RED[5]));
    assert_eq!(was.0.len(), 4, "{was:?}");
    let b = copied(&mut a, &ids);
    let mut o = Editor::blank();
    let layout = o.new_slide(None, 1).map(|_| 1).unwrap_or(0);
    let there = seen(&mut o, layout).0.len();
    o.paste_bytes(layout, &with_its_look(&b)).unwrap();
    let now = seen(&mut o, layout);
    let only = |v: Vec<(String, String, f32, u32)>| sorted(v.into_iter().filter(|x| ["shape", "accent", "usual", "title"].contains(&x.0.as_str())).collect());
    assert_eq!(only(now.0), sorted(was.0), "{there}");
    assert!(now.1.contains(&RED[4]), "{:06X?}", now.1);
    testdir::package::check("shapes as they were", &o.bytes().unwrap());
    // Usually they follow the theme they go to.
    let mut o = Editor::blank();
    o.paste_bytes(0, &b).unwrap();
    let now = seen(&mut o, 0);
    assert!(now.0.iter().all(|x| x.3 != RED[5]) && !now.1.contains(&RED[4]), "{now:?}");
    let xml = String::from_utf8(Package::from_bytes(o.bytes().unwrap()).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(!xml.contains("Verdana") && xml.contains("schemeClr"));
}
#[test]
fn a_chart_too() {
    use ooxml::chart::preset;
    let g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let (xml, book) = ooxml::chart::carry::detached(None, &g, &Default::default()).unwrap();
    let mut q = Package::new(&[]);
    q.set("a/theme/x.xml", vec![]);
    let xml = ooxml::chart::parts::arriving(&q, &xml).into_owned();
    assert!(String::from_utf8_lossy(&xml).contains("schemeClr val=\"accent1\""));
    let mut b = ClippedChart { xml, book, size: (300., 200.), description: None }.bytes();
    record(&mut b, 4, ooxml::theme::xml("x", &RED, "Georgia", "Verdana").as_bytes());
    let b = with_its_look(&b);
    let mut o = Editor::blank();
    let id = o.paste_bytes(0, &b).unwrap()[0];
    let g = o.chart(0, id, &mut Fonts::default()).unwrap().0;
    assert_eq!(g.series().next().unwrap().color.map(plain), Some(RED[4]));
}
#[test]
fn letters_as_they_were() {
    let (mut a, ids) = slide();
    let was = seen(&mut a, 0).0;
    for (k, text) in [(0, "shape"), (1, "accent"), (2, "usual"), (3, "title")] {
        let body = a.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == ids[k]).unwrap().text.as_ref().unwrap().body;
        let c = a.copy_text(0, body, BodyPos::default(), BodyPos { p: 0, i: text.len() }).unwrap();
        let mut o = Editor::blank();
        let to = o.insert_text_box(0, [100., 100., 200., 100.]).unwrap();
        o.paste_text(0, to, 0, BodyPos::default(), BodyPos::default(), &c, true).unwrap();
        let now = seen(&mut o, 0).0;
        let old = was.iter().find(|x| x.0 == text).unwrap();
        assert!(now.contains(old), "{old:?} {now:?}");
    }
}
#[test]
fn what_comes_broken() {
    let (mut a, ids) = slide();
    let b = copied(&mut a, &ids);
    for n in (0..b.len()).step_by(41) {
        let _ = with_its_look(&b[..n]);
        let mut c = b.clone();
        c[n] ^= 0x15;
        let c = with_its_look(&c);
        let mut o = Editor::blank();
        if o.paste_bytes(0, &c).is_ok() {
            assert!(o.bytes().is_ok());
        }
    }
}
