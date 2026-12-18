//! Hatch fills drawn as hatches: the lines of an OOXML `pattFill` preset (or the exact ODF hatch a
//! RustyDraw shape carries) clipped to the shape's contours, as plain line orders so the screen,
//! PDF and SVG all show them.
use dibujo::{Color, Orden, Patron};
use ooxml::xml::Nodo;

/// Lines of a hatch: angles in degrees (counterclockwise), distance and width in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hatch {
    pub angles: Vec<f32>,
    pub distance: f32,
    pub width: f32,
    pub color: Color,
}

/// Most lines drawn for one shape: a hostile distance must not stall a frame.
const MAX_LINES: usize = 4000;

/// The hatch of a `pattFill` preset, exact if the shape carries it (`urn:rustyoffice:odf`).
pub(crate) fn of_pattern(prst: &str, color: Color, shape: &Nodo) -> Option<Hatch> {
    let (mut angle, mut distance, mut lines) = preset(prst)?;
    let exact = shape.hijos.first().and_then(|n| n.hijo("nvPr")).and_then(|n| n.hijo("extLst")).and_then(|l| l.todos("ext").find(|e| e.atr("uri") == Some("urn:rustyoffice:odf"))).and_then(|e| e.hijo("odf")).and_then(|o| o.atr("hatch"));
    if let Some(v) = exact {
        let mut it = v.split_whitespace();
        if let (Some(a), Some(d), Some(l)) = (it.next().and_then(|x| x.parse::<f32>().ok()), it.next().and_then(|x| x.parse::<f32>().ok()), it.next().and_then(|x| x.parse::<u8>().ok())) {
            // Only while the preset still says the same (it may have been changed by hand).
            if a.is_finite() && nearest(a, l) == nearest(angle, lines) {
                (angle, distance, lines) = (a, d / 12_700., l.clamp(1, 3));
            }
        }
    }
    let angles = match lines {
        1 => vec![angle],
        2 => vec![angle, angle + 90.],
        _ => vec![angle, angle + 45., angle + 90.],
    };
    let width = if prst.starts_with("dk") || prst.starts_with("wd") { 1.5 } else if prst.starts_with("lt") { 0.5 } else { 0.75 };
    Some(Hatch { angles, distance: distance.clamp(0.5, 300.), width, color })
}
fn nearest(angle: f32, lines: u8) -> (bool, i32) {
    let a = ((angle.rem_euclid(180.) / 45.).round() as i32) % 4;
    (lines > 1, if lines > 1 { a % 2 } else { a })
}
/// Angle, distance (points) and lines of a hatch preset; `None` for dotted and other patterns.
fn preset(prst: &str) -> Option<(f32, f32, u8)> {
    let base = ["lt", "dk", "nar", "wd", "dash", "sm", "lg"].iter().find_map(|p| prst.strip_prefix(p).filter(|r| r.starts_with(|c: char| c.is_ascii_uppercase()))).unwrap_or(prst);
    let (angle, lines) = match base.to_ascii_lowercase().as_str() {
        "horz" => (0., 1),
        "vert" => (90., 1),
        "updiag" => (45., 1),
        "dndiag" => (135., 1),
        "cross" | "grid" => (0., 2),
        "diagcross" => (45., 2),
        _ => return None,
    };
    let d = if prst.starts_with("nar") || prst.starts_with("sm") { 1.5 } else if prst.starts_with("lg") || prst.starts_with("wd") { 6. } else { 3. };
    Some((angle, d, lines))
}
/// Whether a preset is drawn as lines (its background is then a plain fill).
pub(crate) fn is_hatch(prst: &str) -> bool {
    preset(prst).is_some()
}

/// The hatch lines inside `contours` (even-odd), as line orders.
pub(crate) fn lines(contours: &[(Vec<(f32, f32)>, bool)], h: &Hatch, o: &mut Vec<Orden>) {
    let mut n = 0;
    for a in &h.angles {
        let (s, c) = a.to_radians().sin_cos();
        // Along the lines and across them (y grows downwards, angles go counterclockwise).
        let (u, v) = ((c, -s), (s, c));
        let across = |p: (f32, f32)| p.0 * v.0 + p.1 * v.1;
        let (lo, hi) = contours.iter().flat_map(|c| c.0.iter()).map(|p| across(*p)).fold((f32::MAX, f32::MIN), |m, x| (m.0.min(x), m.1.max(x)));
        if lo > hi {
            return;
        }
        let mut k = (lo / h.distance).ceil();
        while k * h.distance <= hi {
            n += 1;
            if n > MAX_LINES {
                return;
            }
            let d = k * h.distance;
            let mut ts = vec![];
            for (pts, _) in contours {
                for i in 0..pts.len() {
                    let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                    let (dp, dq) = (across(p) - d, across(q) - d);
                    if (dp > 0.) != (dq > 0.) {
                        let t = dp / (dp - dq);
                        let x = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                        ts.push(x.0 * u.0 + x.1 * u.1);
                    }
                }
            }
            ts.sort_by(f32::total_cmp);
            for w in ts.chunks_exact(2) {
                let at = |t: f32| (u.0 * t + v.0 * d, u.1 * t + v.1 * d);
                let (a, b) = (at(w[0]), at(w[1]));
                o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: h.width, color: h.color, patron: Patron::Continuo });
            }
            k += 1.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hatch_lines_stay_inside_the_shape() {
        let square = vec![(vec![(0., 0.), (30., 0.), (30., 30.), (0., 30.)], true)];
        let h = Hatch { angles: vec![0.], distance: 10., width: 1., color: 0 };
        let mut o = vec![];
        lines(&square, &h, &mut o);
        // Lines at y = 10 and 20 (0 and 30 are on the border and may or may not count).
        let ys: Vec<f32> = o.iter().filter_map(|x| if let Orden::Linea { y0, x0, x1, .. } = x { assert!((x1 - x0).abs() > 29.); Some(*y0) } else { None }).collect();
        assert!(ys.contains(&10.) && ys.contains(&20.), "{ys:?}");
        let mut o = vec![];
        lines(&square, &Hatch { angles: vec![45., 135.], ..h.clone() }, &mut o);
        for x in &o {
            let Orden::Linea { x0, y0, x1, y1, .. } = x else { panic!() };
            for p in [(x0, y0), (x1, y1)] {
                assert!((-0.01..=30.01).contains(p.0) && (-0.01..=30.01).contains(p.1), "{x:?}");
            }
        }
        assert!(o.len() > 4);
        // A tiny distance stops at the cap.
        let mut o = vec![];
        lines(&square, &Hatch { distance: 0.0001, ..h.clone() }, &mut o);
        assert!(o.len() <= MAX_LINES);
        let shape = Nodo::leer(b"<sp><nvSpPr><nvPr><extLst><ext uri='urn:rustyoffice:odf'><odf hatch='30 63500 3'/></ext></extLst></nvPr></nvSpPr></sp>").unwrap();
        let h = of_pattern("diagCross", 0, &shape).unwrap();
        assert_eq!((h.angles, h.distance), (vec![30., 75., 120.], 5.));
        assert_eq!(of_pattern("horz", 0, &shape).unwrap().angles, vec![0.]);
        assert!(of_pattern("pct20", 0, &shape).is_none());
    }
}
