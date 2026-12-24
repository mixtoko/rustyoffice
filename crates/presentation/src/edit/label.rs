//! The label of a connector. PresentationML has no text in `p:cxnSp`, so a connector that is
//! written on turns into a shape with the outline of a connector, and what its ends are glued to
//! goes in our extension of the shape (`ends`), as `shape:site,shape:site`.
use super::stroke::{cnv, connector, xf_of};
use super::*;

/// Whether an element is a connector, with a label or without.
pub(super) fn is_connector(e: &Elem) -> bool {
    e.is("cxnSp") || e.is("sp") && connector::preset_of(e).is_some_and(|p| p.contains("Connector") && ooxml::shapes::is_line(&p))
}
/// What the ends of a connector with a label are glued to: number of the shape and side.
pub(super) fn ends(s: &str) -> [Option<(u32, u8)>; 2] {
    let mut v = s.split(',').map(|e| {
        let (id, k) = e.split_once(':')?;
        Some((id.parse().ok()?, k.parse::<u8>().ok()? % 4))
    });
    [v.next().flatten(), v.next().flatten()]
}
fn ends_text(v: [Option<(u32, u8)>; 2]) -> String {
    v.map(|e| e.map_or(String::new(), |(id, k)| format!("{id}:{k}"))).join(",")
}
/// The shapes whose connection sites are not just the middle of their sides, by their number.
pub(super) type Sites = std::collections::HashMap<u32, &'static [(f64, f64)]>;
pub(super) fn sites_of(root: &Elem) -> Sites {
    // A shape has no others in it: what it is made of is not gone over.
    fn go_to(e: &Elem, m: &mut Sites) {
        for e in e.elems() {
            match e.local() {
                "sp" => {
                    let s = e.child("spPr").and_then(|p| p.child("prstGeom")).and_then(|g| g.attr("prst")).and_then(|p| ooxml::shapes::sites(&p));
                    if let (Some(s), Some(id)) = (s, cnv(e)) {
                        m.insert(id, s);
                    }
                }
                "cxnSp" | "pic" => {}
                _ => go_to(e, m),
            }
        }
    }
    #[cfg(test)]
    super::at_once_tests::COPIES.set(super::at_once_tests::COPIES.get() + 1);
    let mut m = Sites::new();
    go_to(root, &mut m);
    m
}
/// The ends of a connector as the file has them, with the side of each shape.
pub(super) fn glued(e: &Elem, sites: &Sites) -> [Option<(u32, u8)>; 2] {
    if !e.is("cxnSp") {
        return glue::attr(e, "ends").map_or([None; 2], |s| ends(&s));
    }
    let c = e.child("nvCxnSpPr").and_then(|n| n.child("cNvCxnSpPr"));
    ["stCxn", "endCxn"].map(|k| {
        let u = c?.child(k)?;
        let id = u.attr("id")?.parse().ok()?;
        let idx = u.attr("idx").and_then(|i| i.parse::<u8>().ok()).unwrap_or(0);
        Some((id, sites.get(&id).map_or(idx % 4, |s| ooxml::shapes::side_of_site(s, idx as usize))))
    })
}
/// Glues the ends of a connector, or lets them go.
pub(super) fn glue_ends(a: &mut Tree, f: &mut Elem, v: [Option<(u32, u8)>; 2], sites: &Sites, pa: &str, pp: &str) {
    if v == glued(f, sites) {
        return;
    }
    if !f.is("cxnSp") {
        if let Some(e) = page::odf_ext_mut(a, f, pp) {
            match v {
                [None, None] => e.remove_attr("ends"),
                _ => e.set_attr("ends", &ends_text(v)),
            }
        }
        return;
    }
    let pre = f.prefix().to_string();
    let Some(nv) = f.child_mut("nvCxnSpPr") else { return };
    if nv.child("cNvCxnSpPr").is_none() {
        let c = a.new(&format!("{pre}{}cNvCxnSpPr", if pre.is_empty() { "" } else { ":" }));
        insert(nv, c, &["cNvPr", "cNvCxnSpPr", "nvPr"]);
    }
    let Some(c) = nv.child_mut("cNvCxnSpPr") else { return };
    for (k, u) in ["stCxn", "endCxn"].into_iter().zip(v) {
        c.remove(k);
        if let Some((id, idx)) = u {
            let mut el = a.new(&format!("{pa}:{k}"));
            el.set_attr("id", &id.to_string());
            el.set_attr("idx", &sites.get(&id).map_or(idx as usize, |s| ooxml::shapes::site_of_side(s, idx)).to_string());
            insert(c, el, &["cxnSpLocks", "stCxn", "endCxn", "extLst"]);
        }
    }
}
/// `p:cxnSp` to `p:sp`, with nothing else changed.
pub(super) fn to_shape(s: &mut Elem) {
    let p = s.prefix().to_string();
    let n = |l: &str| if p.is_empty() { l.to_string() } else { format!("{p}:{l}") };
    s.name = n("sp").into();
    if let Some(nv) = s.child_mut("nvCxnSpPr") {
        nv.name = n("nvSpPr").into();
        if let Some(c) = nv.child_mut("cNvCxnSpPr") {
            let mut e = Elem::new(c.id, &n("cNvSpPr"));
            std::mem::swap(c, &mut e);
        }
    }
}
/// Gets a connector ready to be written on.
pub(super) fn write_on(x: &mut Tree, shape: u32, pa: &str) -> R<()> {
    let pp = x.root.prefix().to_string();
    let mut f = Editor::shape_mut(x, shape)?.clone();
    // Where the sites are only matters to one that is glued.
    let loose = glued(&f, &Sites::new()) == [None; 2];
    let sites = if loose { Sites::new() } else { sites_of(&x.root) };
    let v = glued(&f, &sites);
    to_shape(&mut f);
    // A plain line has no label anywhere else.
    if connector::preset_of(&f).as_deref() == Some("line") {
        connector::set_preset(&mut f, "straightConnector1");
    }
    glue_ends(x, &mut f, v, &sites, pa, &pp);
    *Editor::shape_mut(x, shape)? = f;
    Ok(())
}
/// Attributes of `a:bodyPr` for a new label.
pub(super) const BODY: &str = " wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" upright=\"1\"";

/// Puts the label beside the line: at the right of a leg that goes up or down, over one that goes
/// across, and outside when it goes round its shapes. A margin moves it, so that it is there in
/// every program; other margins than one of these are left alone.
pub(super) fn place(f: &mut Elem) {
    let (Some(prst), Some(g)) = (connector::preset_of(f), xf_of(f)) else { return };
    let bend = connector::bend_of(f).unwrap_or(50_000.) / 100_000.;
    let Some(t) = f.child_mut("txBody") else { return };
    let (mut size, mut long, mut one) = (None, 0, 0);
    t.walk(&mut |e| match e.local() {
        "rPr" | "endParaRPr" if size.is_none() => size = e.attr("sz").and_then(|v| v.parse::<f32>().ok()),
        "p" => one = 0,
        "t" => {
            one += e.text().chars().count();
            long = long.max(one);
        }
        _ => {}
    });
    let size = size.unwrap_or(1800.).clamp(100., 40_000.) / 100.;
    let Some(b) = t.child_mut("bodyPr") else { return };
    const SIDES: [&str; 4] = ["lIns", "tIns", "rIns", "bIns"];
    let had = SIDES.map(|k| b.attr(k).unwrap_or_default());
    if had.iter().any(String::is_empty) || had.iter().filter(|v| *v != "0").count() > 1 {
        return;
    }
    let turned = (g.rot.rem_euclid(180.) - 90.).abs() < 45.;
    // Where the middle leg is from the centre of the box, and whether it goes across.
    let (off, far, across) = match prst.as_bytes().last() {
        // In a single corner the middle of the box is not on the line.
        Some(b'2') => return SIDES.iter().for_each(|k| b.set_attr(k, "0")),
        Some(_) if prst.starts_with("straight") => (0., 0., g.w >= g.h),
        // Its ends are one in front of the other: no middle leg to speak of.
        _ if g.h < size && bend.abs() < 2. => (0., 0., !turned),
        _ => ((bend - 0.5) * if g.fh { -g.w } else { g.w }, g.w / 2. + 1., turned),
    };
    // Half of what the text takes, more or less.
    let (wide, high) = (size * 0.27 * long as f32 + 4., size * 0.72);
    let move_ = if across { off + if off > far { high } else { -high } } else { off + if off < -far { -wide } else { wide } };
    let k = match (across, move_ > 0.) {
        (false, true) => 0,
        (true, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    };
    for (i, name) in SIDES.into_iter().enumerate() {
        b.set_attr(name, &if i == k { emu((move_.abs() * 2.).min(5000.)) } else { "0".into() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::stroke::Xf;
    use render::Fonts;

    fn write(e: &mut Editor, id: u32, s: &str) {
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
    }
    fn middle(e: &mut Editor, id: u32) -> (f32, f32) {
        let (o, _) = e.draw_shape(0, id, &mut Fonts::default()).unwrap();
        let t = o.iter().find_map(|c| if let render::Command::Text { x, y, size, shape, rotation, .. } = c { Some((x + shape.width * size / 2., y - size * 0.35, *rotation)) } else { None });
        let (x, y, r) = t.expect("a text");
        assert_eq!(r, 0., "level");
        (x, y)
    }

    #[test]
    fn a_label_goes_with_its_connector() {
        let mut e = Editor::blank();
        let a = e.insert_shape(0, 0, [100., 50., 100., 40.]).unwrap();
        let b = e.insert_shape(0, 0, [100., 250., 100., 40.]).unwrap();
        for kind in [ConnectorKind::Standard, ConnectorKind::Straight, ConnectorKind::Curved] {
            let u = |shape, position| Some(Union { shape, position });
            let c = e.insertar_conector(0, (150., 90.), (150., 250.), ["none", "triangle"], [u(a, 2), u(b, 0)], kind).unwrap();
            write(&mut e, c, "Yes");
            assert_eq!(e.joins(0, c), [u(a, 2), u(b, 0)], "{kind:?}");
            assert_eq!(e.tipo_conector(0, c), Some(kind));
            let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1);
            let m = middle(&mut e, c);
            assert!(m.1 > 95. && m.1 < 245. && near(m, (150., 170.)) < 40., "{kind:?} {m:?}");
            assert!(m.0 > 158., "beside the line: {kind:?} {m:?}");
            // The shape goes away and both go after it.
            let before = e.site_of(0, c).unwrap().0;
            e.set_boxes(0, &[(b, [400., 250., 100., 40.])]).unwrap();
            assert_ne!(e.site_of(0, c).unwrap().0, before);
            let (g, rot, fh, fv) = e.site_of(0, c).unwrap();
            let [_, end] = Xf { x: g[0], y: g[1], w: g[2], h: g[3], rot, fh, fv }.ends();
            assert!(end.0 >= 399., "{kind:?} {end:?}");
            let c2 = (g[0] + g[2] / 2., g[1] + g[3] / 2.);
            let m = middle(&mut e, c);
            assert!(near(m, c2) < 40., "{kind:?} {m:?} {c2:?}");
            // Copied with its shapes, it is glued to the copies.
            let v = e.draw(0, &mut Fonts::default()).unwrap().1;
            let all: Vec<_> = [a, b, c].iter().map(|id| (*id, v.iter().find(|f| f.id == *id).unwrap().bbox)).collect();
            let copied = e.copy(0, &all).unwrap();
            let ids = e.paste(0, &copied).unwrap();
            assert_eq!(e.joins(0, ids[2]).map(|u| u.unwrap().shape), [ids[0], ids[1]]);
            let mut r = Editor::new(e.bytes().unwrap()).unwrap();
            assert!(!String::from_utf8(r.xml(0).unwrap().0.write()).unwrap().contains("cxnSp"));
            e.delete_shapes(0, &ids).unwrap();
            e.delete_shapes(0, &[c]).unwrap();
            e.set_boxes(0, &[(b, [100., 250., 100., 40.])]).unwrap();
        }
    }
    #[test]
    fn broken_ends_are_no_ends() {
        assert_eq!(ends("3:1,4:7"), [Some((3, 1)), Some((4, 3))]);
        assert_eq!(ends(",4:0"), [None, Some((4, 0))]);
        assert_eq!((ends(""), ends("a:b,99999999999:1"), ends("1")), ([None; 2], [None; 2], [None; 2]));
    }
    #[test]
    fn a_loop_goes_round_its_shapes() {
        let mut f = Fonts::default();
        for (side, kind) in [(1, ConnectorKind::Standard), (3, ConnectorKind::Curved), (0, ConnectorKind::Standard), (2, ConnectorKind::Standard)] {
            let mut e = Editor::blank();
            let boxes = if side % 2 == 1 { [[100., 50., 100., 40.], [100., 250., 100., 40.]] } else { [[100., 200., 100., 40.], [400., 200., 100., 40.]] };
            let [a, b] = boxes.map(|c| e.insert_shape(0, 0, c).unwrap());
            let u = |shape| Some(Union { shape, position: side });
            let c = e.insertar_conector(0, (0., 0.), (10., 10.), ["none", "triangle"], [u(b), u(a)], kind).unwrap();
            write(&mut e, c, "Again");
            assert_eq!(e.joins(0, c), [u(b), u(a)]);
            // The furthest it gets, from its drawing.
            let reach = |e: &mut Editor, f: &mut Fonts| {
                let (o, _) = e.draw_shape(0, c, f).unwrap();
                let v: Vec<(f32, f32)> = o.iter().flat_map(|c| if let render::Command::Figure(g) = c { g.contours.iter().flat_map(|c| c.0.clone()).collect() } else { vec![] }).collect();
                let m = |k: fn(&(f32, f32)) -> f32, up: bool| v.iter().map(k).fold(if up { f32::MIN } else { f32::MAX }, if up { f32::max } else { f32::min });
                [m(|p| p.1, false), m(|p| p.0, false), m(|p| p.1, true), m(|p| p.0, true)][side as usize]
            };
            let edge = [200., 100., 240., 200.][side as usize];
            let sign = if side < 2 { -1. } else { 1. };
            let d = (reach(&mut e, &mut f) - edge) * sign;
            assert!((8. ..20.).contains(&d), "{side} {d}");
            let m = middle(&mut e, c);
            let m = (if side % 2 == 1 { m.0 } else { m.1 } - edge) * sign;
            assert!(m > d, "the label is outside: {side} {m} {d}");
            // One of them sticks out more: round that one.
            let mut other = boxes[0];
            other[if side % 2 == 1 { 0 } else { 1 }] += 30. * sign;
            e.set_boxes(0, &[(a, other)]).unwrap();
            assert_eq!(e.joins(0, c), [u(b), u(a)]);
            let d = (reach(&mut e, &mut f) - edge) * sign;
            assert!((38. ..50.).contains(&d), "{side} {d}");
            let mut r = Editor::new(e.bytes().unwrap()).unwrap();
            r.draw(0, &mut f).unwrap();
        }
    }
}
