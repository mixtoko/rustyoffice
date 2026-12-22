//! Adjust handles of the preset shapes: where the yellow handles go and which adjust values a
//! handle gives when it is dragged. Positions follow what `geometry::preset` draws.
use crate::geometry::{self, Point};
use std::f32::consts::PI;

/// Adjust values by name, in OOXML units (100 000 is one; 60 000 is one degree).
pub type Adjusts = [(String, f64)];

/// A value that moves along one axis: `at = from + scale * value`.
#[derive(Clone, Copy)]
struct Axis {
    name: &'static str,
    from: f32,
    scale: f32,
    lo: f32,
    hi: f32,
}
#[derive(Clone, Copy)]
enum Grip {
    /// Moves on one axis, at a fixed place of the other.
    X(Axis, f32),
    Y(Axis, f32),
    Both(Axis, Axis),
    /// An angle, and maybe a thickness (`s * value`) measured from the ellipse of the box.
    Polar(&'static str, Option<(&'static str, f32)>),
    /// The value that brings a point of the outline (its number) closest, by trying.
    Outline(&'static str, usize, f32),
}
/// How the handles of a family are turned from its horizontal, rightward member.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    No,
    Left,
    Down,
    Up,
}

/// The adjust values of a preset, with what they are when the file does not say.
fn values(name: &str) -> &'static [(&'static str, f64)] {
    match name {
        "roundRect" | "round1Rect" | "snip1Rect" | "plaque" | "foldedCorner" => &[("adj", 16667.)],
        "round2SameRect" | "round2DiagRect" | "snip2SameRect" => &[("adj1", 16667.), ("adj2", 0.)],
        "snip2DiagRect" => &[("adj1", 0.), ("adj2", 16667.)],
        "snipRoundRect" => &[("adj1", 16667.), ("adj2", 16667.)],
        "triangle" | "moon" => &[("adj", 50000.)],
        "parallelogram" | "trapezoid" | "plus" | "donut" | "can" | "cube" => &[("adj", 25000.)],
        "hexagon" => &[("adj", 25000.), ("vf", 115470.)],
        "octagon" => &[("adj", 29289.)],
        "homePlate" | "chevron" | "diagStripe" => &[("adj", 50000.)],
        "frame" | "bevel" => &[("adj", 12500.)],
        "noSmoking" => &[("adj", 18750.)],
        "teardrop" => &[("adj", 100_000.)],
        "smileyFace" => &[("adj", 4653.)],
        "star4" => &[("adj", 12500.)],
        "star5" => &[("adj", 19098.), ("hf", 105146.), ("vf", 110557.)],
        "star6" => &[("adj", 28868.), ("hf", 115470.)],
        "star7" => &[("adj", 34601.), ("hf", 102572.), ("vf", 105210.)],
        "star10" => &[("adj", 42533.), ("hf", 105146.)],
        "star8" | "star12" | "star16" | "star24" | "star32" => &[("adj", 37500.)],
        "rightArrow" | "leftArrow" | "upArrow" | "downArrow" | "notchedRightArrow" | "stripedRightArrow" | "leftRightArrow" | "upDownArrow" => &[("adj1", 50000.), ("adj2", 50000.)],
        "rightArrowCallout" | "leftArrowCallout" | "upArrowCallout" | "downArrowCallout" => &[("adj1", 25000.), ("adj2", 25000.), ("adj3", 25000.), ("adj4", 64977.)],
        "quadArrow" => &[("adj1", 22500.), ("adj2", 22500.), ("adj3", 22500.)],
        "bentArrow" => &[("adj1", 25000.), ("adj2", 25000.), ("adj3", 25000.), ("adj4", 43750.)],
        "bentUpArrow" | "leftUpArrow" | "leftRightUpArrow" => &[("adj1", 25000.), ("adj2", 25000.), ("adj3", 25000.)],
        "mathPlus" | "mathMinus" => &[("adj1", 23520.)],
        "mathEqual" => &[("adj1", 23520.), ("adj2", 11760.)],
        "mathDivide" => &[("adj1", 23520.), ("adj2", 5880.), ("adj3", 11760.)],
        "wedgeRectCallout" | "wedgeEllipseCallout" | "cloudCallout" => &[("adj1", -20833.), ("adj2", 62500.)],
        "wedgeRoundRectCallout" => &[("adj1", -20833.), ("adj2", 62500.), ("adj3", 16667.)],
        "pie" => &[("adj1", 0.), ("adj2", 16_200_000.)],
        "chord" => &[("adj1", 2_700_000.), ("adj2", 16_200_000.)],
        "arc" => &[("adj1", 16_200_000.), ("adj2", 0.)],
        "blockArc" => &[("adj1", 10_800_000.), ("adj2", 0.), ("adj3", 25000.)],
        "halfFrame" => &[("adj1", 33333.), ("adj2", 33333.)],
        "corner" => &[("adj1", 50000.), ("adj2", 50000.)],
        "wave" => &[("adj1", 12500.), ("adj2", 0.)],
        "doubleWave" => &[("adj1", 6250.), ("adj2", 0.)],
        "leftBracket" | "rightBracket" | "bracePair" => &[("adj", 8333.)],
        "bracketPair" => &[("adj", 16667.)],
        "leftBrace" | "rightBrace" => &[("adj1", 8333.), ("adj2", 50000.)],
        "bentConnector3" | "curvedConnector3" => &[("adj1", 50000.)],
        "bentConnector4" => &[("adj1", 50000.), ("adj2", 50000.)],
        "bentConnector5" => &[("adj1", 50000.), ("adj2", 50000.), ("adj3", 50000.)],
        _ => &[],
    }
}
/// Whether a preset has handles.
pub fn has_handles(name: &str) -> bool {
    !values(name).is_empty()
}
/// The adjust values of a shape, all of them and in order: those of `aj`, or the usual ones. Any
/// others it has are kept after them.
pub fn complete(name: &str, aj: &Adjusts) -> Vec<(String, f64)> {
    let known = values(name);
    // The first one is written both ways.
    let same = |a: &str, b: &str| a == b || matches!((a, b), ("adj", "adj1") | ("adj1", "adj"));
    let mut v: Vec<(String, f64)> = known.iter().map(|k| (k.0.to_string(), aj.iter().find(|a| same(&a.0, k.0)).map_or(k.1, |a| a.1))).collect();
    v.extend(aj.iter().filter(|a| !known.iter().any(|k| same(&a.0, k.0))).cloned());
    v
}
fn value(v: &Adjusts, name: &str) -> f32 {
    v.iter().find(|a| a.0 == name).map_or(0., |a| a.1) as f32
}

/// The handles of a preset in a box of `w` by `h`, with the turn of its family.
fn grips(name: &str, v: &Adjusts, w: f32, h: f32) -> (Vec<Grip>, Turn) {
    use Grip::*;
    let s = w.min(h).max(1e-3);
    let (cx, cy) = (w / 2., h / 2.);
    let ax = |name, from, scale, lo, hi| Axis { name, from, scale, lo, hi };
    let n = |k: &str| value(v, k) / 100_000.;
    let first = values(name).first().map_or("adj", |a| a.0);
    // Corners measured with the short side, up to half of it.
    let left = |k, y| X(ax(k, 0., s, 0., 0.5), y);
    let right = |k, y| X(ax(k, w, -s, 0., 0.5), y);
    let mut turn = Turn::No;
    let g = match name {
        "roundRect" | "plaque" | "octagon" | "plus" => vec![left("adj", 0.)],
        "round1Rect" | "snip1Rect" => vec![right("adj", 0.)],
        "round2SameRect" | "snip2SameRect" => vec![left("adj1", 0.), left("adj2", h)],
        "round2DiagRect" | "snip2DiagRect" | "snipRoundRect" => vec![left("adj1", 0.), right("adj2", 0.)],
        "bevel" => vec![left("adj", cy)],
        "frame" | "donut" | "noSmoking" => vec![left("adj", cy)],
        "foldedCorner" => vec![right("adj", h)],
        "triangle" => vec![X(ax("adj", 0., w, 0., 1.), 0.)],
        "parallelogram" => vec![X(ax("adj", 0., s, 0., w / s), 0.)],
        "trapezoid" | "hexagon" => vec![X(ax("adj", 0., s, 0., cx / s), 0.)],
        "homePlate" | "chevron" => vec![X(ax("adj", w, -s, 0., w / s), 0.)],
        "can" => vec![Y(ax("adj", 0., s, 0., h / s), cx)],
        "cube" => vec![Y(ax("adj", 0., s, 0., 1.), 0.)],
        "moon" => vec![X(ax("adj", 0., w, 0., 0.875), cy)],
        "teardrop" => vec![X(ax("adj", cx, cx, 0., 2.), 0.)],
        "diagStripe" => vec![Y(ax("adj", 0., h, 0., 1.), 0.)],
        "smileyFace" => vec![Y(ax("adj", h * 0.72, h * 1.025, -0.04653, 0.04653), cx)],
        _ if name.starts_with("star") && name != "star" => vec![Outline("adj", 1, 0.5)],
        "rightArrow" | "leftArrow" | "upArrow" | "downArrow" | "notchedRightArrow" | "stripedRightArrow" | "leftRightArrow" | "upDownArrow" => {
            turn = match name {
                "leftArrow" => Turn::Left,
                "downArrow" | "upDownArrow" => Turn::Down,
                "upArrow" => Turn::Up,
                _ => Turn::No,
            };
            let (l, g) = if matches!(turn, Turn::Up | Turn::Down) { (h, w) } else { (w, h) };
            let shaft = |x| Y(ax("adj1", g / 2., -g / 2., 0., 1.), x);
            match name {
                "leftRightArrow" | "upDownArrow" => vec![shaft(l / 2.), X(ax("adj2", 0., s, 0., l / 2. / s), 0.)],
                _ => vec![shaft(0.), X(ax("adj2", l, -s, 0., l / s), 0.)],
            }
        }
        "rightArrowCallout" | "leftArrowCallout" | "upArrowCallout" | "downArrowCallout" => {
            turn = match &name[..2] {
                "le" => Turn::Left,
                "do" => Turn::Down,
                "up" => Turn::Up,
                _ => Turn::No,
            };
            let (l, g) = if matches!(turn, Turn::Up | Turn::Down) { (h, w) } else { (w, h) };
            let t = s * n("adj3");
            vec![
                Y(ax("adj1", g / 2., -s / 2., 0., 2. * n("adj2").max(0.)), l - t),
                Y(ax("adj2", g / 2., -s, n("adj1").max(0.) / 2., g / 2. / s), l),
                X(ax("adj3", l, -s, 0., l * (1. - n("adj4")).max(0.) / s), 0.),
                X(ax("adj4", 0., l, 0., 1. - (t / l.max(1e-3)).clamp(0., 1.)), 0.),
            ]
        }
        "quadArrow" => vec![
            X(ax("adj1", cx, -s / 2., 0., 2. * n("adj2").max(0.)), s * n("adj3")),
            X(ax("adj2", cx, -s, n("adj1").max(0.) / 2., 0.5), 0.),
            Y(ax("adj3", 0., s, 0., 0.5 - (n("adj1") / 2.).clamp(0., 0.5)), w),
        ],
        "bentArrow" => vec![
            X(ax("adj1", 0., s, 0., 2. * n("adj2").max(0.)), h),
            Y(ax("adj2", 0., 2. * s, n("adj1").max(0.) / 2., 0.5), w - s * n("adj3")),
            X(ax("adj3", w, -s, 0., 0.5), 0.),
            X(ax("adj4", 0., s, 0., (w / s - n("adj3")).max(0.)), 0.),
        ],
        "bentUpArrow" => vec![
            Y(ax("adj1", h, -s, 0., 2. * n("adj2").max(0.)), 0.),
            X(ax("adj2", w, -2. * s, n("adj1").max(0.) / 2., 0.5), s * n("adj3")),
            Y(ax("adj3", 0., s, 0., 0.5), w),
        ],
        "leftUpArrow" => vec![
            X(ax("adj1", w - s * n("adj2"), -s / 2., 0., 2. * n("adj2").max(0.)), s * n("adj3")),
            X(ax("adj2", w, -2. * s, n("adj1").max(0.) / 2., 0.5), 0.),
            Y(ax("adj3", 0., s, 0., (1. - 2. * n("adj2")).max(0.)), w),
        ],
        "leftRightUpArrow" => vec![
            X(ax("adj1", cx, -s / 2., 0., 2. * n("adj2").max(0.)), s * n("adj3")),
            X(ax("adj2", cx, -s, n("adj1").max(0.) / 2., 0.5), 0.),
            Y(ax("adj3", 0., s, 0., 0.5), w),
        ],
        "mathPlus" => vec![Y(ax("adj1", cy, -s / 2., 0., 0.7349), w * 0.13255)],
        "mathMinus" => vec![Y(ax("adj1", cy, -h / 2., 0., 1.), w * 0.13255)],
        "mathDivide" => vec![Y(ax("adj1", cy, -h / 2., 0., 0.3675), w * 0.13255)],
        "mathEqual" => vec![
            Y(ax("adj1", cy - h * n("adj2") / 2., -h, 0., 0.3675), w * 0.13255),
            Y(ax("adj2", cy, -h / 2., 0., (1. - 2. * n("adj1")).max(0.)), w * 0.86745),
        ],
        "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" | "cloudCallout" => vec![Both(ax("adj1", cx, w, -20., 20.), ax("adj2", cy, h, -20., 20.))],
        "pie" | "chord" | "arc" => vec![Polar("adj1", None), Polar("adj2", None)],
        "blockArc" => vec![Polar("adj1", None), Polar("adj2", Some(("adj3", 0.5)))],
        "halfFrame" => vec![
            Y(ax("adj1", 0., s, 0., h / s), w - s * n("adj1") * w / h.max(1e-3)),
            X(ax("adj2", 0., s, 0., w / s), h - s * n("adj2") * h / w.max(1e-3)),
        ],
        "corner" => vec![Y(ax("adj1", h, -s, 0., h / s), w), X(ax("adj2", 0., s, 0., w / s), 0.)],
        "wave" => vec![Y(ax("adj1", 0., h, 0., 0.2), 0.)],
        "doubleWave" => vec![Y(ax("adj1", 0., h, 0., 0.125), 0.)],
        "leftBracket" => vec![Y(ax("adj", 0., s, 0., cy / s), 0.)],
        "rightBracket" => vec![Y(ax("adj", 0., s, 0., cy / s), w)],
        "bracketPair" => vec![left("adj", 0.)],
        "bracePair" => vec![Y(ax("adj", 0., s, 0., 0.25), s * n("adj"))],
        "leftBrace" => vec![Y(ax("adj1", 0., s, 0., h / 4. / s), cx), Y(ax("adj2", 0., h, 0., 1.), 0.)],
        "rightBrace" => vec![Y(ax("adj1", 0., s, 0., h / 4. / s), cx), Y(ax("adj2", 0., h, 0., 1.), w)],
        "bentConnector3" | "curvedConnector3" => vec![X(ax(first, 0., w, -10., 10.), cy)],
        "bentConnector4" => vec![X(ax("adj1", 0., w, -10., 10.), h * n("adj2") / 2.), Y(ax("adj2", 0., h, -10., 10.), w * (1. + n("adj1")) / 2.)],
        "bentConnector5" => vec![
            X(ax("adj1", 0., w, -10., 10.), h * n("adj2") / 2.),
            Y(ax("adj2", 0., h, -10., 10.), w * (n("adj3") + n("adj1")) / 2.),
            X(ax("adj3", 0., w, -10., 10.), h * (1. + n("adj2")) / 2.),
        ],
        _ => vec![],
    };
    (g, turn)
}
impl Turn {
    /// From the horizontal member to the shape, and back: every turn undoes itself but `Up`.
    fn out(self, (x, y): Point, w: f32, h: f32) -> Point {
        match self {
            Turn::No => (x, y),
            Turn::Left => (w - x, y),
            Turn::Down => (y, x),
            Turn::Up => (y, h - x),
        }
    }
    fn back(self, (x, y): Point, w: f32, h: f32) -> Point {
        match self {
            Turn::Up => (h - y, x),
            _ => self.out((x, y), w, h),
        }
    }
}
/// A point of the outline of a preset with these values.
fn outline(name: &str, v: &Adjusts, w: f32, h: f32, k: usize) -> Option<Point> {
    let aj = |n: &str| v.iter().find(|a| a.0 == n).map(|a| a.1 as f32);
    geometry::preset(name, &aj, w, h)?.first()?.contours.first()?.0.get(k).copied()
}
fn at(name: &str, g: &Grip, v: &Adjusts, w: f32, h: f32) -> Point {
    let on = |a: &Axis| a.from + a.scale * (value(v, a.name) / 100_000.).clamp(a.lo.min(a.hi), a.hi);
    match g {
        Grip::X(a, y) => (on(a), *y),
        Grip::Y(a, x) => (*x, on(a)),
        Grip::Both(a, b) => (on(a), on(b)),
        Grip::Polar(k, r) => {
            let t = value(v, k) / 60_000. * PI / 180.;
            let less = r.map_or(0., |(k, hi)| w.min(h) * (value(v, k) / 100_000.).clamp(0., hi));
            let (rx, ry) = (w / 2. - less, h / 2. - less);
            let q = (t.sin() * rx).atan2(t.cos() * ry);
            (w / 2. + rx * q.cos(), h / 2. + ry * q.sin())
        }
        Grip::Outline(_, k, _) => outline(name, v, w, h, *k).unwrap_or((w / 2., h / 2.)),
    }
}

/// Where the handles of a preset go, in its box of `w` by `h` without flips.
pub fn handles(name: &str, aj: &Adjusts, w: f32, h: f32) -> Vec<Point> {
    let v = complete(name, aj);
    let (g, turn) = grips(name, &v, w, h);
    g.iter().map(|g| turn.out(at(name, g, &v, w, h), w, h)).collect()
}

/// The value nearest to a place, by sampling and then narrowing.
fn nearest(lo: f32, hi: f32, far: &dyn Fn(f32) -> f32) -> f32 {
    let mut best = (lo, far(lo));
    let mut step = (hi - lo) / 48.;
    for i in 1..=48 {
        let x = lo + step * i as f32;
        let d = far(x);
        if d < best.1 {
            best = (x, d);
        }
    }
    for _ in 0..16 {
        step /= 2.;
        for x in [best.0 - step, best.0 + step] {
            let x = x.clamp(lo, hi);
            let d = far(x);
            if d < best.1 {
                best = (x, d);
            }
        }
    }
    best.0
}

/// All the adjust values of a preset after dragging its handle `k` to `to`.
pub fn drag(name: &str, aj: &Adjusts, w: f32, h: f32, k: usize, to: Point) -> Vec<(String, f64)> {
    let mut v = complete(name, aj);
    let (g, turn) = grips(name, &v, w, h);
    let Some(g) = g.get(k).copied() else { return v };
    if !to.0.is_finite() || !to.1.is_finite() {
        return v;
    }
    let to = turn.back(to, w, h);
    let set = |v: &mut Vec<(String, f64)>, k: &str, x: f32| {
        if let Some(a) = v.iter_mut().find(|a| a.0 == k) {
            a.1 = x.round() as f64;
        }
    };
    let axis = |v: &mut Vec<(String, f64)>, a: &Axis, p: f32| {
        // A flat box gives no way to measure.
        if a.scale.abs() > 0.1 {
            set(v, a.name, ((p - a.from) / a.scale).clamp(a.lo.min(a.hi), a.hi) * 100_000.);
        }
    };
    match &g {
        Grip::X(a, _) => axis(&mut v, a, to.0),
        Grip::Y(a, _) => axis(&mut v, a, to.1),
        Grip::Both(a, b) => {
            axis(&mut v, a, to.0);
            axis(&mut v, b, to.1);
        }
        Grip::Polar(k, r) => {
            let t = (to.1 - h / 2.).atan2(to.0 - w / 2.).to_degrees().rem_euclid(360.);
            // Whole degrees, as they are typed.
            set(&mut v, k, t.round() % 360. * 60_000.);
            if let Some((k, hi)) = r {
                let x = nearest(0., *hi, &|x| {
                    let mut t = v.clone();
                    set(&mut t, k, x * 100_000.);
                    let p = at(name, &g, &t, w, h);
                    (p.0 - to.0).hypot(p.1 - to.1)
                });
                set(&mut v, k, x * 100_000.);
            }
        }
        Grip::Outline(k, _, hi) => {
            let x = nearest(0., *hi, &|x| {
                let mut t = v.clone();
                set(&mut t, k, x * 100_000.);
                let p = at(name, &g, &t, w, h);
                (p.0 - to.0).hypot(p.1 - to.1)
            });
            set(&mut v, k, x * 100_000.);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[&str] = &[
        "roundRect", "round1Rect", "snip1Rect", "plaque", "foldedCorner", "round2SameRect", "round2DiagRect", "snip2SameRect", "snip2DiagRect", "snipRoundRect", "triangle", "moon", "parallelogram", "trapezoid", "plus", "donut", "can", "cube",
        "hexagon", "octagon", "homePlate", "chevron", "diagStripe", "frame", "bevel", "noSmoking", "teardrop", "smileyFace", "star4", "star5", "star6", "star7", "star8", "star10", "star12", "star16", "star24", "star32", "rightArrow", "leftArrow",
        "upArrow", "downArrow", "notchedRightArrow", "stripedRightArrow", "leftRightArrow", "upDownArrow", "rightArrowCallout", "leftArrowCallout", "upArrowCallout", "downArrowCallout", "quadArrow", "bentArrow", "bentUpArrow", "leftUpArrow",
        "leftRightUpArrow", "mathPlus", "mathMinus", "mathEqual", "mathDivide", "wedgeRectCallout", "wedgeRoundRectCallout", "wedgeEllipseCallout", "cloudCallout", "pie", "chord", "arc", "blockArc", "halfFrame", "corner", "wave", "doubleWave",
        "leftBracket", "rightBracket", "bracketPair", "bracePair", "leftBrace", "rightBrace", "bentConnector3", "bentConnector4", "bentConnector5", "curvedConnector3",
    ];

    fn drawn(name: &str, v: &Adjusts, w: f32, h: f32) -> Vec<geometry::GeomPath> {
        geometry::preset(name, &|n| v.iter().find(|a| a.0 == n).map(|a| a.1 as f32), w, h).unwrap()
    }
    #[test]
    fn the_usual_values_are_those_the_shape_is_drawn_with() {
        for n in ALL {
            assert!(has_handles(n), "{n}");
            assert_eq!(drawn(n, &[], 200., 120.), drawn(n, &complete(n, &[]), 200., 120.), "{n}");
        }
    }
    #[test]
    fn a_handle_goes_where_it_is_dragged_and_changes_the_shape() {
        for (w, h) in [(200., 120.), (90., 160.)] {
            for n in ALL {
                let hs = handles(n, &[], w, h);
                assert!(!hs.is_empty(), "{n}");
                for (k, p) in hs.iter().enumerate() {
                    // Without moving, everything stays.
                    let same = drag(n, &[], w, h, k, *p);
                    let q = handles(n, &same, w, h)[k];
                    assert!((q.0 - p.0).hypot(q.1 - p.1) < 1., "{n} {k}: {p:?} {q:?}");
                    // One of the four ways has to change it, with the handle following along that way (some
                    // slide across it too, as the corner of a half frame does).
                    let changed = [(9., 0.), (-9., 0.), (0., 9.), (0., -9.)].iter().any(|d| {
                        let to = (p.0 + d.0, p.1 + d.1);
                        let v = drag(n, &same, w, h, k, to);
                        let q = handles(n, &v, w, h)[k];
                        (if d.1 == 0. { q.0 - to.0 } else { q.1 - to.1 }).abs() < 8.9 && drawn(n, &v, w, h) != drawn(n, &same, w, h)
                    });
                    assert!(changed, "{n} {k}");
                }
            }
        }
    }
    #[test]
    fn handles_lie_on_the_outline() {
        // Those whose handle marks a point of the drawing, not a measure beside it.
        for n in ["roundRect", "triangle", "chevron", "rightArrow", "leftArrow", "upArrow", "downArrow", "star5", "star8", "pie", "corner", "cube", "homePlate", "downArrowCallout", "bentUpArrow", "wedgeRectCallout", "halfFrame"] {
            let v = complete(n, &[]);
            let near = |p: Point| {
                drawn(n, &v, 200., 120.).iter().flat_map(|g| &g.contours).any(|(c, closed)| {
                    let m = c.len();
                    (0..if *closed { m } else { m - 1 }).any(|i| {
                        let (a, b) = (c[i], c[(i + 1) % m]);
                        let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
                        let t = (((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / l / l).clamp(0., 1.);
                        (a.0 + t * (b.0 - a.0) - p.0).hypot(a.1 + t * (b.1 - a.1) - p.1) < 0.6
                    })
                })
            };
            let hs = handles(n, &v, 200., 120.);
            assert!(near(hs[0]), "{n} {hs:?}");
        }
    }
    #[test]
    fn hostile_values_and_flat_boxes_do_not_panic() {
        for n in ALL {
            let v: Vec<(String, f64)> = complete(n, &[]).into_iter().map(|a| (a.0, 1e18)).collect();
            for (w, h) in [(0., 0.), (0., 50.), (50., 0.), (1e7, 1.)] {
                for (k, _) in handles(n, &v, w, h).into_iter().enumerate() {
                    let r = drag(n, &v, w, h, k, (f32::MAX, -1e9));
                    assert!(r.iter().all(|a| a.1.is_finite()));
                    drag(n, &v, w, h, k, (f32::NAN, 0.));
                }
            }
        }
    }
}
