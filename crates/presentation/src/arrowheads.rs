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
        let times = |k: &str| match e.attr(k) { Some("sm") => 2., Some("lg") => 5., _ => 3. } * t.thickness.max(ooxml::shapes::LEAST_HEADED);
        let (width, len, centered) = tips.and_then(|v2| exact(v2, lns, e, v)).unwrap_or_else(|| (times("w"), times("len"), false));
        let width = width / 2.;
        // Towards where the line comes into it: the end of a curve may look elsewhere.
        let away = |q: &(f32, f32)| (q.0 - a.0).hypot(q.1 - a.1);
        let near = (len * 0.8).max(0.5);
        let Some(b) = (1..p.len()).filter_map(along).find(|q| away(q) > near).or_else(|| (1..p.len()).filter_map(along).filter(|q| away(q) > 0.5).last()) else { continue };
        let l = away(&b);
        let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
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
/// The bit at each end of a connector of lines of ODF, in points, as its `svg:d` says them: it goes along with the
/// shape in `skews` (`odf::slides::connectors`).
pub(crate) fn stubs(shape: &Node) -> Option<[(f32, f32); 2]> {
    let e = crate::layers::odf_ext(shape).filter(|e| e.attr("lines").is_some())?;
    let d = e.attr("skews")?.split('|').nth(1)?;
    // From one letter to the next one.
    let bit = |s: &str| {
        let v = s.get(1..)?.parse::<f32>().ok().filter(|v| v.abs() <= 1e5)? * 72. / 2540.;
        match s.as_bytes()[0] {
            b'h' => Some((v, 0.)),
            b'v' => Some((0., v)),
            _ => None,
        }
    };
    let last = d.rfind(|c: char| c.is_ascii_alphabetic())?;
    let first = d.strip_prefix('M').and_then(|v| v.find(|c: char| c.is_ascii_alphabetic()).map(|k| k + 1))?;
    let until = d[first + 1..].find(|c: char| c.is_ascii_alphabetic()).map(|k| first + 1 + k)?;
    (until < last).then_some(())?;
    let end = bit(&d[last..])?;
    Some([bit(&d[first..until])?, (-end.0, -end.1)])
}
/// A straight line with those bits.
pub(crate) fn elbow(c: &mut [Contour], [from, to]: [(f32, f32); 2]) {
    if let [(p, false)] = c {
        if let [a, b] = p[..] {
            *p = vec![a, (a.0 + from.0, a.1 + from.1), (b.0 + to.0, b.1 + to.1), b];
        }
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
fn a_connector_of_lines_has_its_bits() {
    let of = |lines: &str, d: &str| stubs(&Node::read(format!("<sp><nvSpPr><nvPr><extLst><ext uri='urn:rustyoffice:odf'><odf {lines} skews='|{d}|straightConnector1'/></ext></extLst></nvPr></nvSpPr></sp>").as_bytes()).unwrap());
    let v = of("lines='1'", "M22900 17850v254l3200 2000h-508").unwrap();
    assert!((v[0].0, v[1].1) == (0., 0.) && (v[0].1 - 7.2).abs() < 1e-3 && (v[1].0 - 14.4).abs() < 1e-3, "{v:?}");
    for (lines, d) in [("", "M0 0v254l3200 2000h-508"), ("lines='1'", "M0 0l3200 2000"), ("lines='1'", ""), ("lines='1'", "Mv"), ("lines='1'", "M0 0v254"), ("lines='1'", "M0 0v254l3 3hNaN"), ("lines='1'", "M0 0v999999l3 3h4")] {
        assert_eq!(of(lines, d), None, "{d}");
    }
    let mut c = [(vec![(0., 0.), (100., 50.)], false)];
    elbow(&mut c, [(0., 7.), (14., 0.)]);
    assert_eq!(c[0].0, [(0., 0.), (0., 7.), (114., 50.), (100., 50.)]);
}
/// Where a curve comes into the head, and not its last bit.
#[test]
fn a_head_looks_along_what_it_covers() {
    let ln = Node::read(b"<ln w='12700'><tailEnd type='triangle' w='lg' len='lg'/></ln>").unwrap();
    let mut c = [(vec![(0., 0.), (99., 0.), (100., -1.)], false)];
    let mut o = vec![];
    let t = Stroke { thickness: 2., color: 0, alpha: 1., dash: render::Dash::Solid, cap: Default::default(), join: Default::default() };
    draw(&[&ln], None, &mut c, &t, true, &mut o);
    let Some(Command::Figure(f)) = o.first() else { panic!() };
    let back = (f.contours[0].0[1].0 + f.contours[0].0[2].0) / 2.;
    assert!((back - 90.).abs() < 0.2, "{back}");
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
