//! Arrowheads on the open ends of a line. The line stops inside them: with its square end at their tip
//! it would be seen at both sides, and twice as dark through them when it is transparent.
use ooxml::xml::Node;
use render::figure::{Figure, Paint, Stroke};
use render::Command;

type Contour = (Vec<(f32, f32)>, bool);

/// How wide and how long ODF says that a head is, in points, and whether its middle is where the line
/// ends. `v` is `width;head;head` (`odf::slides::tips`), while the line and that head are the same.
fn exact(v: &str, ln: &[&Node], e: &Node, begin: bool) -> Option<(f32, f32, bool)> {
    let mut parts = v.split(';');
    let width: f64 = parts.next()?.parse().ok()?;
    if (ln.iter().find_map(|l| l.num::<f64>("w"))? - width).abs() > 200. {
        return None;
    }
    let mut n = parts.nth(!begin as usize)?.split(' ');
    let kind = match e.attr("w") { Some("sm") => "-1", Some("lg") => "1", _ => "0" };
    if n.next()? != kind {
        return None;
    }
    let mut size = || n.next()?.parse::<f32>().ok().map(|v| v / 12_700.).filter(|v| (0.01..2000.).contains(v));
    Some((size()?, size()?, n.next() == Some("1")))
}

/// Draws them, and takes what they cover off the ends of the line, unless it goes around something filled.
pub(crate) fn draw(lns: &[&Node], tips: Option<&str>, c: &mut [Contour], t: &Stroke, open: bool, o: &mut Vec<Command>) {
    // Both, before the line gets shorter.
    let mut cut = [0f32; 2];
    for (k, v) in [("headEnd", true), ("tailEnd", false)] {
        let Some(e) = lns.iter().find_map(|l| l.child(k)).filter(|e| !matches!(e.attr("type"), None | Some("none"))) else { continue };
        let Some((p, false)) = (if v { c.first() } else { c.last() }) else { continue };
        let along = |i: usize| p.get(if v { i } else { p.len().checked_sub(i + 1)? }).copied();
        let Some(a) = along(0) else { continue };
        let Some(b) = (1..p.len()).filter_map(along).find(|q| (q.0 - a.0).hypot(q.1 - a.1) > 0.5) else { continue };
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        let times = |k: &str| match e.attr(k) { Some("sm") => 2., Some("lg") => 5., _ => 3. } * t.thickness.max(1.2);
        let (width, len, centered) = tips.and_then(|v2| exact(v2, lns, e, v)).unwrap_or_else(|| (times("w"), times("len"), false));
        let width = width / 2.;
        // The tip is where the line ended.
        let from = if centered { -len / 2. } else { 0. };
        let en = |d: f32, n: f32| (a.0 + ux * d - uy * n, a.1 + uy * d + ux * n);
        let (points, covered) = match e.attr("type") {
            Some("oval") => ((0..16).map(|i| { let q = i as f32 / 16. * std::f32::consts::TAU; en(q.cos() * len / 2., q.sin() * width) }).collect(), 0.),
            Some("diamond") => (vec![en(-len / 2., 0.), en(0., width), en(len / 2., 0.), en(0., -width)], 0.),
            Some("stealth") => (vec![en(from, 0.), en(from + len, width), en(from + len * 0.6, 0.), en(from + len, -width)], from + len * 0.5),
            _ => (vec![en(from, 0.), en(from + len, width), en(from + len, -width)], from + len * 0.8),
        };
        cut[!v as usize] = covered.max(0.);
        o.push(Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(t.color, t.alpha)), stroke: None })));
    }
    if !open {
        return;
    }
    if let Some((p, _)) = c.first_mut().filter(|_| cut[0] > 0.) {
        shorten(p, cut[0]);
    }
    if let Some((p, _)) = c.last_mut().filter(|_| cut[1] > 0.) {
        p.reverse();
        shorten(p, cut[1]);
        p.reverse();
    }
}
/// Takes `left` off the start of a line, though not all of it.
fn shorten(p: &mut Vec<(f32, f32)>, mut left: f32) {
    let long = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let all: f32 = p.windows(2).map(|w| long(w[0], w[1])).sum();
    left = left.min(all * 0.95);
    let mut k = 0;
    while k + 2 < p.len() && long(p[k], p[k + 1]) <= left {
        left -= long(p[k], p[k + 1]);
        k += 1;
    }
    let (Some(a), Some(b)) = (p.get(k).copied(), p.get(k + 1).copied()) else { return };
    let f = (left / long(a, b).max(1e-6)).min(1.);
    p[k] = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
    p.drain(..k);
}

#[test]
fn a_line_is_shortened_along_it() {
    let mut p = vec![(0., 0.), (3., 0.), (3., 4.), (3., 10.)];
    shorten(&mut p, 5.);
    assert_eq!(p, [(3., 2.), (3., 4.), (3., 10.)]);
    let mut p = vec![(0., 0.), (10., 0.)];
    shorten(&mut p, 50.);
    assert_eq!(p, [(9.5, 0.), (10., 0.)]);
    let mut p = vec![(1., 1.)];
    shorten(&mut p, 5.);
    assert_eq!(p, [(1., 1.)]);
}
