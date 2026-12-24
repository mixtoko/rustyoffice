//! Hatch fills drawn as hatches: the lines of an OOXML `pattFill` preset (or the exact ODF hatch a
//! RustyDraw shape carries) clipped to the shape's contours, as plain line orders so the screen,
//! PDF and SVG all show them.
use ooxml::light_sort::LightSort as _;
use render::{Color, Command, Dash};
use ooxml::xml::Node;

/// Lines of a hatch: angles in degrees (counterclockwise), distance and width in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hatch {
    pub angles: Vec<f32>,
    pub distance: f32,
    pub width: f32,
    pub color: Color,
    /// One of ODF: it does not turn with its shape and its lines are counted from the box.
    pub exact: bool,
}

/// Most lines drawn for one shape: a hostile distance must not stall a frame.
const MAX_LINES: usize = 4000;
/// How wide the lines of LibreOffice are, in points: these have no width there.
const HAIR: f32 = 0.25;

/// The hatch of a `pattFill` preset, exact if the shape carries it (`urn:rustyoffice:odf`).
pub(crate) fn of_pattern(prst: &str, color: Color, shape: &Node) -> Option<Hatch> {
    exactly(prst, color, crate::layers::odf_ext(shape))
}
/// The same, with what the shape or the cell carries.
pub(crate) fn exactly(prst: &str, color: Color, carried: Option<&Node>) -> Option<Hatch> {
    let (mut angle, mut distance, mut lines) = preset(prst)?;
    let mut still = false;
    let exact = carried.and_then(|o| o.attr("hatch"));
    if let Some(v) = exact {
        let mut it = v.split_whitespace();
        if let (Some(a), Some(d), Some(l)) = (it.next().and_then(|x| x.parse::<f32>().ok()), it.next().and_then(|x| x.parse::<f32>().ok()), it.next().and_then(|x| x.parse::<u8>().ok())) {
            // Only while the preset still says the same (it may have been changed by hand).
            if a.is_finite() && nearest(a, l) == nearest(angle, lines) {
                (angle, distance, lines, still) = (a, d / 12_700., l.clamp(1, 3), true);
            }
        }
    }
    let angles = match lines {
        1 => vec![angle],
        2 => vec![angle, angle + 90.],
        _ => vec![angle, angle + 45., angle + 90.],
    };
    // LibreOffice draws them as thin as they can be.
    let width = if still { HAIR } else if prst.starts_with("dk") || prst.starts_with("wd") { 1.5 } else if prst.starts_with("lt") { 0.5 } else { 0.75 };
    Some(Hatch { angles, distance: distance.clamp(0.5, 300.), width, color, exact: still })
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

/// The lines of a hatch in a shape turned (degrees, clockwise) around a point: those of ODF stay as they were.
pub(crate) fn lines_turned(contours: &[(Vec<(f32, f32)>, bool)], h: &Hatch, turn: f32, (cx, cy): (f32, f32), o: &mut Vec<Command>) {
    if !h.exact || turn == 0. {
        return lines(contours, h, o);
    }
    let (s, c) = turn.to_radians().sin_cos();
    let turned = |p: (f32, f32), s: f32| (cx + (p.0 - cx) * c - (p.1 - cy) * s, cy + (p.0 - cx) * s + (p.1 - cy) * c);
    let seen: Vec<_> = contours.iter().map(|(v, closed)| (v.iter().map(|p| turned(*p, s)).collect::<Vec<_>>(), *closed)).collect();
    let from = o.len();
    lines(&seen, h, o);
    for l in &mut o[from..] {
        if let Command::Line { x0, y0, x1, y1, .. } = l {
            ((*x0, *y0), (*x1, *y1)) = (turned((*x0, *y0), -s), turned((*x1, *y1), -s));
        }
    }
}
/// The hatch lines inside `contours` (even-odd), as line orders.
pub(crate) fn lines(contours: &[(Vec<(f32, f32)>, bool)], h: &Hatch, o: &mut Vec<Command>) {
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
        // From the top of the box that the lines would have if it was turned as them.
        let first = if h.exact {
            let all = || contours.iter().flat_map(|c| c.0.iter());
            let (x0, x1) = all().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
            let (y0, y1) = all().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            across(((x0 + x1) / 2., (y0 + y1) / 2.)) - ((x1 - x0) * s.abs() + (y1 - y0) * c.abs()) / 2.
        } else {
            0.
        };
        let mut k = ((lo - first) / h.distance).ceil().max(if h.exact { 1. } else { f32::MIN });
        while first + k * h.distance <= hi {
            n += 1;
            if n > MAX_LINES {
                return;
            }
            let d = first + k * h.distance;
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
            ts.light_sort_by(f32::total_cmp);
            for w in ts.chunks_exact(2) {
                let at = |t: f32| (u.0 * t + v.0 * d, u.1 * t + v.1 * d);
                let (a, b) = (at(w[0]), at(w[1]));
                o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: h.width, color: h.color, dash: Dash::Solid });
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
        let h = Hatch { angles: vec![0.], distance: 10., width: 1., color: 0, exact: false };
        let mut o = vec![];
        lines(&square, &h, &mut o);
        // Lines at y = 10 and 20 (0 and 30 are on the border and may or may not count).
        let ys: Vec<f32> = o.iter().filter_map(|x| if let Command::Line { y0, x0, x1, .. } = x { assert!((x1 - x0).abs() > 29.); Some(*y0) } else { None }).collect();
        assert!(ys.contains(&10.) && ys.contains(&20.), "{ys:?}");
        let mut o = vec![];
        lines(&square, &Hatch { angles: vec![45., 135.], ..h.clone() }, &mut o);
        for x in &o {
            let Command::Line { x0, y0, x1, y1, .. } = x else { panic!() };
            for p in [(x0, y0), (x1, y1)] {
                assert!((-0.01..=30.01).contains(p.0) && (-0.01..=30.01).contains(p.1), "{x:?}");
            }
        }
        assert!(o.len() > 4);
        // A tiny distance stops at the cap.
        let mut o = vec![];
        lines(&square, &Hatch { distance: 0.0001, ..h.clone() }, &mut o);
        assert!(o.len() <= MAX_LINES);
        let shape = Node::read(b"<sp><nvSpPr><nvPr><extLst><ext uri='urn:rustyoffice:odf'><odf hatch='30 63500 3'/></ext></extLst></nvPr></nvSpPr></sp>").unwrap();
        let h = of_pattern("diagCross", 0, &shape).unwrap();
        assert_eq!((h.angles, h.distance), (vec![30., 75., 120.], 5.));
        assert!(h.exact && h.width < 0.5 && !of_pattern("horz", 0, &shape).unwrap().exact);
        assert_eq!(of_pattern("horz", 0, &shape).unwrap().angles, vec![0.]);
        assert!(of_pattern("pct20", 0, &shape).is_none());
    }
    /// As LibreOffice counts them, and level in a turned shape.
    #[test]
    fn the_lines_of_odf_start_in_the_box_and_do_not_turn() {
        let square = vec![(vec![(5., 5.), (35., 5.), (35., 35.), (5., 35.)], true)];
        let h = Hatch { angles: vec![0.], distance: 8., width: 1., color: 0, exact: true };
        let ys = |turn: f32| {
            let mut o = vec![];
            lines_turned(&square, &h, turn, (20., 20.), &mut o);
            o.iter().map(|x| if let Command::Line { x0, y0, x1, y1, .. } = x { [*x0, *y0, *x1, *y1].map(|v| v.round()) } else { panic!() }).collect::<Vec<_>>()
        };
        assert_eq!(ys(0.).iter().map(|l| (l[1], l[3])).collect::<Vec<_>>(), [(13., 13.), (21., 21.), (29., 29.)]);
        // On its side, they go up and down in the shape.
        let side = ys(90.);
        assert!(side.len() == 3 && side.iter().all(|l| l[0] == l[2] && (l[1] - l[3]).abs() == 30.), "{side:?}");
    }
}

/// How the rows or the columns of a repeated picture are out of step in ODF, which goes along with the shape
/// as `width height part way` (`odf::slides::pictures`).
pub(crate) fn step(v: &str) -> Option<render::tiles::Step> {
    let mut v = v.split(' ').skip(2);
    let part = v.next()?.parse::<f32>().ok().filter(|p| *p > 0. && *p <= 1000.)? / 100.;
    Some(render::tiles::Step { down: v.next()? == "vertical", part })
}
#[test]
fn rows_and_columns_out_of_step() {
    let of = |v: &str| step(v).map(|s| (s.down, s.part));
    assert_eq!((of("25 50 50 vertical"), of("0 0 25 horizontal")), (Some((true, 0.5)), Some((false, 0.25))));
    assert_eq!((of("25 50 0 horizontal"), of("25 50"), of("a b NaN vertical")), (None, None, None));
}
