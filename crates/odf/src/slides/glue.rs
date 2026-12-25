//! Own glue points of a shape: where connectors can be joined besides its four sides. In ODF
//! they are `draw:glue-point`, measured from the middle (5 cm is half of the side, whatever its
//! size); in the PPTX in memory they travel with the shape (`extras`, key `glue`), and which one
//! each end of a connector uses, with the connector (key `joins`).
use super::dom::El;
use super::model::{Kind, Shape};
use std::collections::HashMap;
use std::fmt::Write;

/// Most points of a shape.
const MAX: usize = 32;
/// Added to the side of a connection for each own point: the first one is `OWN + side`.
const OWN: u32 = 1000;

/// The own point (from 0) of a connection, if it is not one of the four sides.
pub fn own(idx: u32) -> Option<usize> {
    (idx != u32::MAX && idx >= OWN).then(|| (idx / OWN - 1) as usize)
}
/// The side nearest to a point, with the OOXML numbers.
fn side(p: (f64, f64)) -> u32 {
    let d = [p.1.abs(), p.0.abs(), (1. - p.1).abs(), (1. - p.0).abs()];
    (0..4).min_by(|a, b| d[*a as usize].total_cmp(&d[*b as usize])).unwrap_or(0)
}
/// Connection to the own point `k` of a shape.
pub fn connection(points: &[(u32, f64, f64)], k: usize) -> Option<u32> {
    points.get(k).map(|p| OWN * (k as u32 + 1) + side((p.1, p.2)))
}
/// Connection of a file's point `id`.
pub fn by_id(points: &[(u32, f64, f64)], id: u32) -> Option<u32> {
    connection(points, points.iter().position(|p| p.0 == id)?)
}

/// Connection to the point that there is at a place, or to one put there.
pub fn put(points: &mut Vec<(u32, f64, f64)>, (x, y): (f64, f64)) -> Option<u32> {
    let k = points.iter().position(|g| (g.1 - x).hypot(g.2 - y) < 0.01).unwrap_or(points.len());
    if k == points.len() {
        if k >= MAX {
            return None;
        }
        points.push((points.iter().map(|g| g.0).max().unwrap_or(3).saturating_add(1), x, y));
    }
    connection(points, k)
}

type Sites = &'static [(f64, f64)];
/// The sites of the preset of a shape, when they are not the four sides.
pub fn sites(f: &Shape) -> Option<Sites> {
    match &f.kind {
        Kind::Geom { prst, .. } => ooxml::shapes::sites(prst),
        _ => None,
    }
}
/// The connections of a PPTX, which number the sites of each preset in its own way, to the four
/// sides. What is not in the middle of a side becomes a point of the shape.
pub fn from_sites(shapes: &mut [Shape]) {
    type Found = HashMap<u32, (Sites, bool, bool, Vec<(u32, f64, f64)>)>;
    fn find(v: &[Shape], m: &mut Found) {
        for f in v {
            if let (Some(i), Some(s)) = (f.id, sites(f)) {
                m.insert(i, (s, f.bbox.fh, f.bbox.fv, f.glue.clone()));
            }
            if let Kind::Group(h) = &f.kind {
                find(h, m);
            }
        }
    }
    fn join(v: &mut [Shape], m: &mut Found) {
        for f in v {
            if let Kind::Group(h) = &mut f.kind {
                join(h, m);
            }
            // Those with a label say the side.
            if f.text.is_some() {
                continue;
            }
            let Some(l) = &mut f.link else { continue };
            for (id, idx) in [&mut l.begin, &mut l.end].into_iter().flatten() {
                let Some((s, fh, fv, glue)) = m.get_mut(id) else { continue };
                let k = (*idx % OWN) as usize;
                let side = ooxml::shapes::side_of_site(s, k) as u32;
                if own(*idx).is_some() {
                    *idx = *idx / OWN * OWN + side;
                    continue;
                }
                *idx = side;
                let Some(p) = s.get(k).filter(|p| !ooxml::shapes::is_middle(**p)) else { continue };
                let q = |b: bool, x: f64| if b { 1. - x } else { x };
                let p = (q(*fh, p.0), q(*fv, p.1));
                let n = glue.iter().position(|g| (g.1 - p.0).hypot(g.2 - p.1) < 0.01).unwrap_or(glue.len());
                if n == glue.len() {
                    if n == MAX {
                        continue;
                    }
                    glue.push((n as u32 + 4, p.0, p.1));
                }
                *idx = OWN * (n as u32 + 1) + side;
            }
        }
    }
    fn put(v: &mut [Shape], m: &Found) {
        for f in v {
            if let Some(x) = f.id.and_then(|i| m.get(&i)) {
                f.glue = x.3.clone();
            }
            if let Kind::Group(h) = &mut f.kind {
                put(h, m);
            }
        }
    }
    let mut m = HashMap::new();
    find(shapes, &mut m);
    if !m.is_empty() {
        join(shapes, &mut m);
        put(shapes, &m);
    }
}
/// The number in a PPTX of a connection to `f`.
pub fn site(f: &Shape, idx: u32) -> u32 {
    let side = if own(idx).is_some() { idx % OWN } else { idx };
    let Some(s) = sites(f) else { return side };
    let q = |b: bool, x: f64| if b { 1. - x } else { x };
    let there = own(idx).and_then(|k| f.glue.get(k)).and_then(|p| ooxml::shapes::site_at(s, (q(f.bbox.fh, p.1), q(f.bbox.fv, p.2))));
    there.unwrap_or_else(|| ooxml::shapes::site_of_side(s, side as u8 % 4)) as u32
}

/// The same, only if there is one right there: what is glued to another point is not at any site.
pub fn exact_site(f: &Shape, idx: u32) -> Option<u32> {
    let Some(k) = own(idx) else { return Some(site(f, idx)) };
    let p = f.glue.get(k)?;
    let q = |b: bool, x: f64| if b { 1. - x } else { x };
    let s = sites(f).unwrap_or(&[(0.5, 0.), (0., 0.5), (0.5, 1.), (1., 0.5)]);
    ooxml::shapes::site_at(s, (q(f.bbox.fh, p.1), q(f.bbox.fv, p.2))).map(|k| k as u32)
}

/// The points of a shape of an ODF.
pub fn read(e: &El) -> Vec<(u32, f64, f64)> {
    points(e.all_items("draw:glue-point").map(|g| ["draw:id", "svg:x", "svg:y"].map(|k| g.attr(k))))
}
/// The same from the number and the place of each one.
pub(crate) fn points<'a>(v: impl Iterator<Item = [Option<&'a str>; 3]>) -> Vec<(u32, f64, f64)> {
    v.take(MAX)
        .filter_map(|[id, x, y]| {
            let id = id?.trim().parse::<u32>().ok().filter(|i| *i > 3)?;
            let v = |s: Option<&str>| {
                let s = s.unwrap_or("0");
                // Aligned to a side they are real lengths, which are not known without the size.
                let f = match s.trim().strip_suffix('%') {
                    Some(p) => p.trim().parse::<f64>().ok().filter(|v| v.is_finite())? / 100.,
                    None => super::read_odp::length(s)? as f64 / 3_600_000.,
                };
                Some((f + 0.5).clamp(0., 1.))
            };
            Some((id, v(x)?, v(y)?))
        })
        .collect()
}
/// `draw:glue-point` of a shape.
pub fn write(f: &Shape) -> String {
    let mut o = String::new();
    for (k, p) in f.glue.iter().take(MAX).enumerate() {
        let c = |v: f64| format!("{:.3}cm", (v - 0.5) * 10.);
        let _ = write!(o, "<draw:glue-point draw:id=\"{}\" svg:x=\"{}\" svg:y=\"{}\"/>", k + 4, c(p.1), c(p.2));
    }
    o
}
/// The same points in its `draw:enhanced-geometry`: LibreOffice looks there for those of a `draw:custom-shape`,
/// and gives them the same numbers. Before the ones that it had.
pub fn in_geometry(f: &Shape, x: String) -> String {
    if f.glue.is_empty() {
        return x;
    }
    let attr = |k: &str| x.split('>').next()?.split_once(&format!(" {k}=\"")).map(|v| v.1.split('"').next().unwrap_or(""));
    let v: Vec<f64> = attr("svg:viewBox").unwrap_or("").split_whitespace().filter_map(|n| n.parse().ok()).collect();
    let [left, top, w, h] = v[..] else { return x };
    let q = |b: bool, x: f64| if b { 1. - x } else { x };
    let ours = f.glue.iter().take(MAX).map(|p| format!("{} {}", (left + w * q(f.bbox.fh, p.1)).round(), (top + h * q(f.bbox.fv, p.2)).round())).collect::<Vec<_>>().join(" ");
    match attr("draw:glue-points") {
        Some(had) if had.strip_prefix(&*ours).is_some_and(|r| r.is_empty() || r.starts_with(' ')) => x,
        Some(had) if !had.trim().is_empty() => x.replacen(&format!(" draw:glue-points=\"{had}\""), &format!(" draw:glue-points=\"{ours} {had}\""), 1),
        Some(had) => x.replacen(&format!(" draw:glue-points=\"{had}\""), &format!(" draw:glue-points=\"{ours}\""), 1),
        None => x.replacen("<draw:enhanced-geometry", &format!("<draw:enhanced-geometry draw:glue-points=\"{ours}\""), 1),
    }
}
/// What travels in the PPTX of the points of a shape and of the ends of a connector. The
/// fractions are those of the shape without its flips.
pub fn to_extras(f: &Shape) -> Vec<(String, String)> {
    let mut v = f.extras.clone();
    if !f.glue.is_empty() {
        let q = |b: bool, x: f64| if b { 1. - x } else { x };
        v.push(("glue".into(), f.glue.iter().take(MAX).map(|p| format!("{:.4},{:.4}", q(f.bbox.fh, p.1), q(f.bbox.fv, p.2))).collect::<Vec<_>>().join(";")));
    }
    if let Some(l) = &f.link {
        let k = [l.begin, l.end].map(|x| x.and_then(|x| own(x.1)));
        if k.iter().any(Option::is_some) {
            v.push(("joins".into(), k.map(|k| k.map_or(String::new(), |k| (k + 1).to_string())).join(",")));
        }
    }
    v
}
/// The other way, once the shape has its box and its link.
pub fn from_extras(f: &mut Shape) {
    if let Some(i) = f.extras.iter().position(|e| e.0 == "glue") {
        let s = f.extras.remove(i).1;
        let q = |b: bool, x: f64| if b { 1. - x } else { x };
        f.glue = s
            .split(';')
            .take(MAX)
            .enumerate()
            .filter_map(|(k, p)| {
                let (x, y) = p.split_once(',')?;
                let n = |s: &str| s.parse::<f64>().ok().filter(|v| (0. ..=1.).contains(v));
                Some((k as u32 + 4, q(f.bbox.fh, n(x)?), q(f.bbox.fv, n(y)?)))
            })
            .collect();
    }
    if let Some(i) = f.extras.iter().position(|e| e.0 == "joins") {
        let s = f.extras.remove(i).1;
        let mut k = s.split(',').map(|n| n.parse::<u32>().ok().filter(|n| (1..=MAX as u32).contains(n)));
        if let Some(l) = &mut f.link {
            for end in [&mut l.begin, &mut l.end] {
                if let (Some(k), Some(e)) = (k.next().flatten(), end) {
                    e.1 = OWN * k + e.1 % 100;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::{Kind, Link};
    use super::*;
    #[test]
    fn points_go_and_come_back() {
        let e = super::super::dom::read(b"<draw:rect xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"><draw:glue-point draw:id=\"7\" svg:x=\"-5cm\" svg:y=\"2.5cm\"/><draw:glue-point draw:id=\"2\"/><draw:glue-point draw:id=\"9\" svg:x=\"25%\" svg:y=\"bad\"/></draw:rect>").unwrap();
        let g = read(&e);
        assert_eq!(g, [(7, 0., 0.75)]);
        assert_eq!((by_id(&g, 7), by_id(&g, 4)), (Some(1001), None));
        let mut f = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
        (f.glue, f.bbox.fh) = (g, true);
        assert_eq!(write(&f), "<draw:glue-point draw:id=\"4\" svg:x=\"-5.000cm\" svg:y=\"2.500cm\"/>");
        f.link = Some(Link { begin: None, end: Some((3, 1001)) });
        let x = to_extras(&f);
        assert_eq!(x, [("glue".to_string(), "1.0000,0.7500".to_string()), ("joins".into(), ",1".into())]);
        let mut b = Shape::fresh(f.kind.clone());
        (b.extras, b.link, b.bbox.fh) = (x, Some(Link { begin: None, end: Some((3, 1)) }), true);
        from_extras(&mut b);
        assert_eq!((b.glue, b.link, b.extras.len()), (vec![(4, 0., 0.75)], f.link, 0));
        assert_eq!((own(3), own(u32::MAX), own(2003)), (None, None, Some(1)));
    }
}
