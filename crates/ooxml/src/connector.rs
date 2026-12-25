//! Connectors: which way they go between the shapes they are glued to, and how they follow them. The
//! slides, the drawings and the sheets share it; everything is in points.
//!
//! The kinds are those of LibreOffice Draw: standard (elbow), straight and curved. An elbow or curved connector
//! leaves each shape perpendicular to the side it is glued to, so it is drawn horizontal first from a left or right
//! site and vertical first (a quarter turn of the OOXML preset) from a top or bottom one.

/// Most own glue points of a shape.
pub const MAX_GLUE: usize = 32;
/// Added to the side of a connection that is kept when the shapes move, instead of taking the
/// side that faces the other end: chosen by hand, or of another program, which always says the
/// side. Past every `glue_site`.
pub const FIXED: u8 = 160;

/// Place of a shape in points, with its rotation in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Xf {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
    pub fh: bool,
    pub fv: bool,
}
impl Xf {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn rotated(&self, p: (f32, f32)) -> (f32, f32) {
        rotate_point(p, self.center(), self.rot)
    }
    /// Connection site in points.
    pub fn position(&self, k: u8) -> (f32, f32) {
        let (cx, cy) = self.center();
        let p = match k % 4 {
            0 => (cx, self.y),
            1 => (self.x, cy),
            2 => (cx, self.y + self.h),
            _ => (self.x + self.w, cy),
        };
        self.rotated(p)
    }
    /// The side of the page a connection looks to, which is another one if the shape is turned.
    pub fn seen(&self, k: u8) -> u8 {
        // Clockwise: top, right, bottom, left.
        let quarters = (self.rot / 90.).round() as i32;
        (k as i32 - quarters).rem_euclid(4) as u8
    }
    /// Ends of a line drawn in this box: its flips say which corner is the start.
    pub fn ends(&self) -> [(f32, f32); 2] {
        let a = (if self.fh { self.x + self.w } else { self.x }, if self.fv { self.y + self.h } else { self.y });
        let b = (if self.fh { self.x } else { self.x + self.w }, if self.fv { self.y } else { self.y + self.h });
        [self.rotated(a), self.rotated(b)]
    }
    /// Box of a line from `a` to `b`, without rotation.
    pub fn from_ends(a: (f32, f32), b: (f32, f32)) -> Xf {
        Xf { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 }
    }
    /// The same line, as a level one that is turned.
    pub fn along(a: (f32, f32), b: (f32, f32)) -> Xf {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let w = dx.hypot(dy);
        Xf { x: (a.0 + b.0 - w) / 2., y: (a.1 + b.1) / 2., w, h: 0., rot: dy.atan2(dx).to_degrees().rem_euclid(360.), fh: false, fv: false }
    }
    /// Axis-aligned box around the rotated shape.
    pub fn bounding_box(&self) -> [f32; 4] {
        let c = [(self.x, self.y), (self.x + self.w, self.y), (self.x + self.w, self.y + self.h), (self.x, self.y + self.h)].map(|p| self.rotated(p));
        let (x0, y0) = c.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let (x1, y1) = c.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        [x0, y0, x1 - x0, y1 - y0]
    }
}

pub fn rotate_point(p: (f32, f32), c: (f32, f32), degrees: f32) -> (f32, f32) {
    if degrees == 0. {
        return p;
    }
    let (s, k) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * k - dy * s, c.1 + dx * s + dy * k)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectorKind {
    /// Elbow connector, LibreOffice's default.
    #[default]
    Standard,
    Straight,
    Curved,
}

impl ConnectorKind {
    pub const ALL: [ConnectorKind; 3] = [ConnectorKind::Standard, ConnectorKind::Straight, ConnectorKind::Curved];
    /// Kind of an OOXML connector preset.
    pub fn of_preset(prst: &str) -> Option<ConnectorKind> {
        if prst.starts_with("bentConnector") {
            Some(ConnectorKind::Standard)
        } else if prst.starts_with("curvedConnector") {
            Some(ConnectorKind::Curved)
        } else if matches!(prst, "straightConnector1" | "line") {
            Some(ConnectorKind::Straight)
        } else {
            None
        }
    }
    /// Family of presets of a routed kind (the number of bends is added by `route`).
    fn family(self) -> Option<&'static str> {
        match self {
            ConnectorKind::Standard => Some("bentConnector"),
            ConnectorKind::Curved => Some("curvedConnector"),
            ConnectorKind::Straight => None,
        }
    }
}

/// Whether a connection site leaves its shape vertically (top or bottom).
pub fn vertical(site: u8) -> bool {
    site.is_multiple_of(2)
}

/// Box and preset of a connector of `kind` from `a` to `b`, glued at sites `s0` and `s1` (a free
/// end takes the direction of the other one).
pub fn route(kind: ConnectorKind, a: (f32, f32), b: (f32, f32), s0: Option<u8>, s1: Option<u8>) -> (Xf, String) {
    let Some(family) = kind.family() else { return (Xf::from_ends(a, b), "straightConnector1".into()) };
    let v0 = s0.or(s1).is_some_and(vertical);
    let v1 = s1.or(s0).is_some_and(vertical);
    let prst = format!("{family}{}", if v0 == v1 { 3 } else { 2 });
    if !v0 {
        return (Xf::from_ends(a, b), prst);
    }
    // A quarter turn clockwise: the preset's first (horizontal) leg becomes vertical. The flips
    // put the start of the unrotated box where, once turned, it lands on `a`.
    let c = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    let (w, h) = ((b.1 - a.1).abs(), (b.0 - a.0).abs());
    (Xf { x: c.0 - w / 2., y: c.1 - h / 2., w, h, rot: 90., fh: a.1 > c.1, fv: a.0 < c.0 }, prst)
}

/// How far from the shapes a connector goes round them, as in LibreOffice: half a centimetre.
pub const ROUND: f32 = 72. / 5.08;

/// The side both ends are glued to, when it is the same one: the connector goes out and comes
/// back, as in the loops of a flowchart.
pub fn same_side(sites: [Option<u8>; 2]) -> Option<u8> {
    sites[0].filter(|s| sites[1].is_some_and(|t| t % 4 == s % 4)).map(|s| s % 4)
}
/// Box and adjust value of a connector that leaves both shapes by `side` and goes `out` points
/// further than the one that sticks out most.
pub fn around(kind: ConnectorKind, a: (f32, f32), mut b: (f32, f32), side: u8, out: Option<f32>) -> (Xf, i64) {
    let along = |p: (f32, f32)| if vertical(side) { p.1 } else { p.0 };
    // The leg is a part of the width of the box, which cannot be none.
    if (along(b) - along(a)).abs() < 0.1 {
        let to = along(a) + 0.1;
        if vertical(side) { b.1 = to } else { b.0 = to }
    }
    let (p, q) = (along(a), along(b));
    let out = out.unwrap_or(ROUND);
    let edge = if side < 2 { p.min(q) - out } else { p.max(q) + out };
    (route(kind, a, b, Some(side), Some(side)).0, ((edge - p) / (q - p) * 100_000.).round() as i64)
}
/// How far a connector that goes round now is from its shapes, by its box and its adjust value.
pub fn out_of(g: &Xf, bend: f32, side: u8) -> Option<f32> {
    let along = |p: (f32, f32)| if vertical(side) { p.1 } else { p.0 };
    let [p, q] = g.ends().map(along);
    let edge = p + (q - p) * bend / 100_000.;
    Some(if side < 2 { p.min(q) - edge } else { edge - p.max(q) }).filter(|o| (2. ..2000.).contains(o))
}
/// The side a point is nearest to: 0 top, 1 left, 2 bottom, 3 right.
fn side(p: (f32, f32)) -> u8 {
    let d = [p.1, p.0, 1. - p.1, 1. - p.0];
    (0..4u8).min_by(|a, b| d[*a as usize].total_cmp(&d[*b as usize])).unwrap_or(0)
}
/// Connection number of an own point (`k` from 0) at `p`: `4 * (k + 1)` plus its side, so that
/// the remainder of 4 is always a side.
pub fn glue_site(k: usize, p: (f32, f32), flip: (bool, bool)) -> u8 {
    (k.min(MAX_GLUE - 1) as u8 + 1) * 4 + side(flipped(p, flip))
}
pub fn flipped(p: (f32, f32), (h, v): (bool, bool)) -> (f32, f32) {
    (if h { 1. - p.0 } else { p.0 }, if v { 1. - p.1 } else { p.1 })
}
impl Xf {
    /// The side closest to `p`.
    pub fn nearest(&self, p: (f32, f32)) -> u8 {
        (0..4u8).min_by(|a, b| {
            let d = |k: u8| {
                let q = self.position(k);
                (q.0 - p.0).hypot(q.1 - p.1)
            };
            d(*a).total_cmp(&d(*b))
        }).unwrap_or(0)
    }
    /// Any connection of a shape with these own points: where it is, and its number.
    pub fn site(&self, k: u8, glue: &[(f32, f32)]) -> Option<((f32, f32), u8)> {
        let own = (k / 4) as usize;
        let p = glue.get(own.checked_sub(1)?)?;
        let q = flipped(*p, (self.fh, self.fv));
        Some((self.rotated((self.x + q.0 * self.w, self.y + q.1 * self.h)), glue_site(own - 1, *p, (self.fh, self.fv))))
    }
}

/// What an end of a connector is glued to.
#[derive(Clone, Copy, Debug)]
pub struct Joined<'a> {
    pub shape: Xf,
    /// The side, or an own point (`glue_site`), or a side that is kept (`FIXED`).
    pub at: u8,
    pub own: &'a [(f32, f32)],
    /// Where the file says that the site is, when it is not in the middle of a side.
    pub said: Option<(f32, f32)>,
    /// Whether it stays exactly there when the shape moves, instead of in the middle of its side.
    pub exact: bool,
}
/// A connector as it is before its shapes move.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub place: Xf,
    pub preset: Option<&'a str>,
    /// Its first adjust value.
    pub bend: Option<f32>,
}
/// Where a connector goes when its shapes have moved.
#[derive(Clone, Debug)]
pub enum Way {
    /// The same way, in another place.
    Moved(Xf),
    New { place: Xf, preset: String, bend: Option<i64>, sites: [Option<u8>; 2] },
}
/// Takes a connector to its shapes, choosing on each one the site that faces the other end unless the side is kept.
/// `None` if it stays as it is. `lost`: one of its shapes is gone; `fresh`: it is worked out again in any case.
pub fn follow(line: &Line, u: [Option<Joined>; 2], lost: bool, fresh: bool) -> Option<Way> {
    let g = line.place;
    let [mut p0, mut p1] = g.ends();
    // Nothing it is glued to has moved, or both together: it goes as it did.
    if !fresh && !lost {
        let moved = |k: usize, p: (f32, f32)| {
            let j = u[k]?;
            let by = |q: (f32, f32)| (q.0 - p.0, q.1 - p.1);
            let own = j.shape.site(j.at, j.own).map(|s| s.0);
            if j.at >= 4 && j.at < FIXED && own.is_none() {
                // That point is gone.
                return Some([(f32::NAN, 0.); 2]);
            }
            let side = by(own.unwrap_or_else(|| j.shape.position(j.at % 4)));
            Some(if j.exact { [j.said.map_or(side, by); 2] } else { [side, j.said.map_or(side, by)] })
        };
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1;
        let (d0, d1) = (moved(0, p0), moved(1, p1));
        let free = |d: Option<[(f32, f32); 2]>| d.is_none_or(|d| d.iter().any(|d| near(*d, (0., 0.))));
        if free(d0) && free(d1) {
            return None;
        }
        if let (Some(d0), Some(d1)) = (d0, d1) {
            if let Some(by) = d0.into_iter().find(|a| d1.iter().any(|b| near(*a, *b))) {
                return Some(Way::Moved(Xf { x: g.x + by.0, y: g.y + by.1, ..g }));
            }
        }
    }
    let kind = line.preset.and_then(ConnectorKind::of_preset).unwrap_or_default();
    // The sides as they are seen, with their shapes turned.
    let seen = |at: [Option<u8>; 2]| [0, 1].map(|k| Some(u[k]?.shape.seen(at[k]?)));
    // Glued to the same side of both, which is never the nearest: somebody wanted it so.
    let round = same_side(seen(u.map(|j| j.map(|j| j.at)))).filter(|_| kind != ConnectorKind::Straight);
    // First guess each end from the other shape's centre (or the free end).
    let scan = |k: usize, p: (f32, f32)| u[k].map_or(p, |j| j.shape.center());
    // The one of its own it was put on, or the side that faces `p`.
    let place = |j: &Joined, p: (f32, f32)| {
        // A side chosen by hand is kept.
        if j.at >= FIXED {
            return (j.said.filter(|_| j.exact).unwrap_or_else(|| j.shape.position(j.at % 4)), j.at);
        }
        j.shape.site(j.at, j.own).unwrap_or_else(|| {
            let k = if round.is_some() { j.at % 4 } else { j.shape.nearest(p) };
            (j.shape.position(k), k)
        })
    };
    let (m0, m1) = (scan(0, p0), scan(1, p1));
    let mut sites = [None, None];
    if let Some(j) = &u[0] {
        let (p, k) = place(j, m1);
        (p0, sites[0]) = (p, Some(k));
    }
    if let Some(j) = &u[1] {
        let (p, k) = place(j, p0);
        (p1, sites[1]) = (p, Some(k));
    }
    // The start again, now that the end is known.
    if let Some(j) = &u[0] {
        let (p, k) = place(j, if u[1].is_some() { p1 } else { m0 });
        (p0, sites[0]) = (p, Some(k));
    }
    let sides = seen(sites);
    let (mut place, preset) = route(kind, p0, p1, sides[0], sides[1]);
    let mut bend = None;
    if let Some(side) = same_side(sides).filter(|_| kind != ConnectorKind::Straight) {
        let (box_, v) = around(kind, p0, p1, side, line.bend.and_then(|b| out_of(&g, b, side)));
        (place, bend) = (box_, Some(v));
    }
    Some(Way::New { place, preset, bend, sites })
}
