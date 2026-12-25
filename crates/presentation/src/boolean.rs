//! Merging, subtracting, intersecting and combining shapes, and cutting them where they overlap.
//!
//! The outlines are flattened on an integer grid, remembering the curve and the parameters each
//! piece comes from, and split at every crossing until they only meet at their ends. A piece
//! belongs to the result when only one of its sides is inside of it; those left are chained, and
//! the ones that follow each other on the same curve become a curve again.
use ooxml::light_sort::LightSort as _;
use crate::curve::{at, steps, stretch, Contour, Curve, Node, Pt};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Merge,
    /// The first one without the others.
    Subtract,
    Intersect,
    /// Where an odd number of them is: the overlaps become holes.
    Combine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolError {
    /// Nothing is left, or there is nothing closed to work with.
    Empty,
    /// Too many points or crossings.
    TooComplex,
}
/// Most shapes at a time.
pub const MAX_SHAPES: usize = 200;
/// Most straight pieces before and after they are split.
const MAX_EDGES: usize = 40_000;
const MAX_SPLIT: usize = 200_000;
/// Most pieces some shapes are cut into.
pub const MAX_PIECES: usize = 2000;
/// Units of the grid in a point.
const GRID: f64 = 256.;
/// How far the flattened outline may be from the curve, in points.
const TOLERANCE: f64 = 0.01;

type Grid = (i64, i64);
/// Which shapes are on a side.
type Set = [u64; 4];
#[derive(Clone, Copy)]
struct Edge {
    a: Grid,
    b: Grid,
    own: Set,
    /// Segment it comes from, and its parameters at both ends.
    seg: u32,
    ta: f64,
    tb: f64,
    /// Not yet compared with the others.
    fresh: bool,
}

fn grid(p: Pt) -> Grid {
    ((p.0 * GRID).round() as i64, (p.1 * GRID).round() as i64)
}
fn point(p: Grid) -> Pt {
    (p.0 as f64 / GRID, p.1 as f64 / GRID)
}
fn cross(o: Grid, a: Grid, b: Grid) -> i64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}
fn xor(a: Set, b: Set) -> Set {
    std::array::from_fn(|i| a[i] ^ b[i])
}

/// The operation on some shapes, each in the coordinates of the page and from the back one to
/// the front one.
pub fn combine(shapes: &[Curve], op: BoolOp) -> Result<Curve, BoolError> {
    combine_within(shapes, op, MAX_EDGES)
}

/// The same with at most `most` straight pieces, and a few times more once they are split.
pub fn combine_within(shapes: &[Curve], op: BoolOp, most: usize) -> Result<Curve, BoolError> {
    let most = most.min(MAX_EDGES);
    let contours = run(&filled_areas(shapes, most)?, op, most)?;
    Ok(Curve { contours, parts: vec![(true, true)] })
}
/// The closed contours of each shape.
fn filled_areas(shapes: &[Curve], most: usize) -> Result<Vec<Vec<Contour>>, BoolError> {
    if shapes.len() > MAX_SHAPES || !shapes.iter().all(|c| c.is_valid()) {
        return Err(BoolError::TooComplex);
    }
    // A shape drawn in several filled parts is all of them together.
    let mut whole = vec![];
    for c in shapes {
        let filled: Vec<usize> = (0..c.parts.len()).filter(|p| c.parts[*p].0 && c.contours.iter().any(|x| x.closed && x.part == *p)).collect();
        let part = |p: usize| c.contours.iter().filter(|x| x.closed && x.part == p).cloned().collect::<Vec<_>>();
        match filled[..] {
            [] => return Err(BoolError::Empty),
            [p] => whole.push(part(p)),
            _ => whole.push(run(&filled.iter().take(MAX_SHAPES).map(|p| part(*p)).collect::<Vec<_>>(), BoolOp::Merge, most)?),
        }
    }
    Ok(whole)
}

/// The closed contours of a shape, those of all its filled parts as one.
pub fn outline(c: &Curve) -> Result<Vec<Contour>, BoolError> {
    filled_areas(std::slice::from_ref(c), MAX_EDGES)?.pop().ok_or(BoolError::Empty)
}

/// One of the areas some shapes are cut into, in one piece and with its holes.
#[derive(Clone, Debug)]
pub struct Piece {
    pub curve: Curve,
    pub area: f64,
    on: Set,
}
impl Piece {
    /// Whether it is a part of the shape `k`.
    pub fn is_of(&self, k: usize) -> bool {
        self.on.get(k / 64).is_some_and(|b| b >> (k % 64) & 1 == 1)
    }
}
/// Cuts shapes along the outlines of the others: together, the pieces cover what they did, and
/// none is over another.
pub fn fragment(shapes: &[Curve]) -> Result<Vec<Piece>, BoolError> {
    let (e, segs) = pieces(&filled_areas(shapes, MAX_EDGES)?, MAX_EDGES)?;
    let mut areas: std::collections::BTreeMap<Set, Vec<Edge>> = Default::default();
    for (x, up) in e.iter().zip(above_all(&e)) {
        let down = xor(up, x.own);
        for (own, over) in [(up, true), (down, false)] {
            if own != [0; 4] {
                areas.entry(own).or_default().push(turned(x, over));
            }
        }
    }
    let mut o = vec![];
    for (on, e) in areas {
        let (outer, holes): (Vec<Loop>, Vec<Loop>) = chain(e).into_iter().partition(|l| l.area > 0.);
        if o.len() + outer.len() > MAX_PIECES {
            return Err(BoolError::TooComplex);
        }
        let mut own: Vec<Vec<&Loop>> = outer.iter().map(|l| vec![l]).collect();
        let boxes: Vec<[i64; 4]> = outer.iter().map(Loop::bounds).collect();
        for h in &holes {
            // Contours meet at their points at most, so the middle of a side is not on another one.
            let m = (h.edges[0].a.0 + h.edges[0].b.0, h.edges[0].a.1 + h.edges[0].b.1);
            let around = |k: &usize| {
                let b = boxes[*k];
                2 * b[0] <= m.0 && m.0 <= 2 * b[2] && 2 * b[1] <= m.1 && m.1 <= 2 * b[3] && outer[*k].holds(m)
            };
            if let Some(k) = (0..outer.len()).filter(around).min_by(|a, b| outer[*a].area.abs().total_cmp(&outer[*b].area.abs())) {
                own[k].push(h);
            }
        }
        o.extend(own.into_iter().map(|v| Piece { area: v.iter().map(|l| l.area).sum(), curve: Curve { contours: v.iter().map(|l| contour(&l.edges, &segs)).collect(), parts: vec![(true, true)] }, on }));
    }
    if o.is_empty() { Err(BoolError::Empty) } else { Ok(o) }
}

type Segs = Vec<([Pt; 4], bool)>;
/// The outlines of the shapes in pieces that only meet at their ends.
fn pieces(shapes: &[Vec<Contour>], most: usize) -> Result<(Vec<Edge>, Segs), BoolError> {
    let mut segs: Segs = vec![];
    let mut v: Vec<Edge> = vec![];
    for (s, contours) in shapes.iter().enumerate() {
        let mut own = [0; 4];
        own[s / 64] = 1 << (s % 64);
        for c in contours {
            for i in 0..c.segments() {
                let (q, straight) = c.segment(i);
                let n = if straight { 1 } else { steps(q, TOLERANCE) };
                let mut a = grid(q[0]);
                for k in 0..n {
                    let t = (k + 1) as f64 / n as f64;
                    let b = grid(if k + 1 == n { q[3] } else { at(q, t) });
                    if a != b {
                        v.push(Edge { a, b, own, seg: segs.len() as u32, ta: k as f64 / n as f64, tb: t, fresh: true });
                    }
                    a = b;
                }
                segs.push((q, straight));
            }
            if v.len() > most {
                return Err(BoolError::TooComplex);
            }
        }
    }
    split_all(&mut v, most * (MAX_SPLIT / MAX_EDGES))?;
    // The same piece twice in a shape is not there; of several shapes, it belongs to all.
    let mut seen: HashMap<(Grid, Grid), usize> = HashMap::with_capacity(v.len());
    let mut e: Vec<Edge> = Vec::with_capacity(v.len());
    for mut x in v {
        if x.a > x.b {
            (x.a, x.b, x.ta, x.tb) = (x.b, x.a, x.tb, x.ta);
        }
        match seen.entry((x.a, x.b)) {
            std::collections::hash_map::Entry::Occupied(o) => {
                let k = *o.get();
                e[k].own = xor(e[k].own, x.own);
            }
            std::collections::hash_map::Entry::Vacant(o) => {
                o.insert(e.len());
                e.push(x);
            }
        }
    }
    e.retain(|x| x.own != [0; 4]);
    Ok((e, segs))
}
/// A piece turned so that the inside, above it or not, stays on the same hand.
fn turned(x: &Edge, above: bool) -> Edge {
    // `a` is at the left, or below if it is vertical and then "above" is its right side.
    let mut x = *x;
    if above == (x.a.0 == x.b.0) {
        (x.a, x.b, x.ta, x.tb) = (x.b, x.a, x.tb, x.ta);
    }
    x
}

fn run(shapes: &[Vec<Contour>], op: BoolOp, most: usize) -> Result<Vec<Contour>, BoolError> {
    let (e, segs) = pieces(shapes, most)?;
    let n = shapes.len() as u32;
    let inside = |s: Set| {
        let k: u32 = s.iter().map(|b| b.count_ones()).sum();
        match op {
            BoolOp::Merge => k > 0,
            BoolOp::Subtract => k == 1 && s[0] & 1 == 1,
            BoolOp::Intersect => k == n,
            BoolOp::Combine => k % 2 == 1,
        }
    };
    let above = above_all(&e);
    let mut keep: Vec<Edge> = vec![];
    for (x, up) in e.iter().zip(above) {
        let (u, d) = (inside(up), inside(xor(up, x.own)));
        if u != d {
            keep.push(turned(x, u));
        }
    }
    let o: Vec<Contour> = chain(keep).iter().map(|l| contour(&l.edges, &segs)).collect();
    if o.is_empty() { Err(BoolError::Empty) } else { Ok(o) }
}

/// Splits the pieces where they cross or touch, until they only meet at their ends.
fn split_all(v: &mut Vec<Edge>, most: usize) -> Result<(), BoolError> {
    // Rounding a crossing may move a piece over another one, so it is looked at again; it
    // settles in two or three turns.
    for _ in 0..40 {
        v.light_sort_by_key(|e| e.a.0.min(e.b.0));
        let mut cuts: Vec<(u32, Grid)> = vec![];
        let mut active: Vec<u32> = vec![];
        for i in 0..v.len() {
            let e = v[i];
            let (x0, y0, y1) = (e.a.0.min(e.b.0), e.a.1.min(e.b.1), e.a.1.max(e.b.1));
            active.retain(|j| {
                let f = &v[*j as usize];
                f.a.0.max(f.b.0) >= x0
            });
            for j in &active {
                let f = &v[*j as usize];
                if (e.fresh || f.fresh) && f.a.1.min(f.b.1) <= y1 && f.a.1.max(f.b.1) >= y0 {
                    crossing(i as u32, &e, *j, f, &mut cuts);
                }
            }
            if cuts.len() > most {
                return Err(BoolError::TooComplex);
            }
            active.push(i as u32);
        }
        v.iter_mut().for_each(|e| e.fresh = false);
        if cuts.is_empty() {
            return Ok(());
        }
        cuts.light_sort();
        cuts.dedup();
        if v.len() + cuts.len() > most {
            return Err(BoolError::TooComplex);
        }
        let mut k = 0;
        while k < cuts.len() {
            let i = cuts[k].0 as usize;
            let e = v[i];
            let d = ((e.b.0 - e.a.0) as f64, (e.b.1 - e.a.1) as f64);
            let l = d.0 * d.0 + d.1 * d.1;
            let mut own: Vec<(f64, Grid)> = vec![];
            while k < cuts.len() && cuts[k].0 as usize == i {
                let p = cuts[k].1;
                own.push(((((p.0 - e.a.0) as f64 * d.0 + (p.1 - e.a.1) as f64 * d.1) / l).clamp(0., 1.), p));
                k += 1;
            }
            own.light_sort_by(|a, b| a.0.total_cmp(&b.0));
            own.push((1., e.b));
            let (mut a, mut ta) = (e.a, e.ta);
            let mut first = true;
            for (u, p) in own {
                let t = if p == e.b { e.tb } else { e.ta + (e.tb - e.ta) * u };
                if p == a {
                    continue;
                }
                let x = Edge { a, b: p, ta, tb: t, fresh: true, ..e };
                if first { v[i] = x } else { v.push(x) }
                first = false;
                (a, ta) = (p, t);
            }
        }
    }
    Ok(())
}

/// Notes where each of two pieces has to be cut because of the other.
fn crossing(i: u32, e: &Edge, j: u32, f: &Edge, cuts: &mut Vec<(u32, Grid)>) {
    let (o1, o2) = (cross(e.a, e.b, f.a), cross(e.a, e.b, f.b));
    let (o3, o4) = (cross(f.a, f.b, e.a), cross(f.a, f.b, e.b));
    let within = |e: &Edge, p: Grid| p != e.a && p != e.b && p.0 >= e.a.0.min(e.b.0) && p.0 <= e.a.0.max(e.b.0) && p.1 >= e.a.1.min(e.b.1) && p.1 <= e.a.1.max(e.b.1);
    // An end on the other piece.
    for (k, x, p, o) in [(i, e, f.a, o1), (i, e, f.b, o2), (j, f, e.a, o3), (j, f, e.b, o4)] {
        if o == 0 && within(x, p) {
            cuts.push((k, p));
        }
    }
    if o1.signum() * o2.signum() < 0 && o3.signum() * o4.signum() < 0 {
        let t = o3 as f64 / (o3 as f64 - o4 as f64);
        let p = (e.a.0 + ((e.b.0 - e.a.0) as f64 * t).round() as i64, e.a.1 + ((e.b.1 - e.a.1) as f64 * t).round() as i64);
        if p != e.a && p != e.b {
            cuts.push((i, p));
        }
        if p != f.a && p != f.b {
            cuts.push((j, p));
        }
    }
}

/// The shapes that are over the middle of each piece (at its right, for the vertical ones).
fn above_all(e: &[Edge]) -> Vec<Set> {
    let (Some(x0), Some(x1)) = (e.iter().map(|e| e.a.0).min(), e.iter().map(|e| e.b.0).max()) else { return vec![] };
    let n = (e.len() / 8).clamp(1, 256) as i64;
    let w = (x1 - x0) / n + 1;
    let mut slots: Vec<Vec<u32>> = vec![vec![]; n as usize];
    for (i, e) in e.iter().enumerate().filter(|(_, e)| e.a.0 != e.b.0) {
        for k in (e.a.0 - x0) / w..=(e.b.0 - x0) / w {
            slots[k as usize].push(i as u32);
        }
    }
    e.iter()
        .enumerate()
        .map(|(i, m)| {
            // Twice the middle, to stay on whole numbers.
            let (x, y) = (m.a.0 + m.b.0, m.a.1 + m.b.1);
            let mut s = [0; 4];
            for j in &slots[((x / 2 - x0) / w).clamp(0, n - 1) as usize] {
                let f = &e[*j as usize];
                if *j as usize == i || 2 * f.a.0 > x || 2 * f.b.0 <= x {
                    continue;
                }
                let c = (f.b.0 - f.a.0) * (y - 2 * f.a.1) - (f.b.1 - f.a.1) * (x - 2 * f.a.0);
                if c < 0 {
                    s = xor(s, f.own);
                }
            }
            s
        })
        .collect()
}

/// Pieces that go round an area, or round a hole of it if `area` has the other sign.
struct Loop {
    edges: Vec<Edge>,
    area: f64,
}
impl Loop {
    fn bounds(&self) -> [i64; 4] {
        self.edges.iter().fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, e| [b[0].min(e.a.0), b[1].min(e.a.1), b[2].max(e.a.0), b[3].max(e.a.1)])
    }
    /// Whether a point is inside, given twice as far.
    fn holds(&self, (x, y): Grid) -> bool {
        let mut o = false;
        for e in &self.edges {
            let (a, b) = if e.a.1 < e.b.1 { (e.a, e.b) } else { (e.b, e.a) };
            if 2 * a.1 <= y && y < 2 * b.1 {
                o ^= (x - 2 * a.0) * (b.1 - a.1) < (b.0 - a.0) * (y - 2 * a.1);
            }
        }
        o
    }
}
/// Joins the pieces in closed contours.
fn chain(e: Vec<Edge>) -> Vec<Loop> {
    let mut from: HashMap<Grid, Vec<u32>> = HashMap::with_capacity(e.len());
    for (i, x) in e.iter().enumerate() {
        from.entry(x.a).or_default().push(i as u32);
    }
    let mut used = vec![false; e.len()];
    let mut o = vec![];
    for i in 0..e.len() {
        if used[i] {
            continue;
        }
        let mut own = vec![e[i]];
        used[i] = true;
        let begin = e[i].a;
        let mut closed = false;
        while let Some(last) = own.last().copied() {
            if last.b == begin {
                closed = true;
                break;
            }
            // Of several ways, the sharpest turn: contours that touch at a point stay apart.
            let d = ((last.b.1 - last.a.1) as f64).atan2((last.b.0 - last.a.0) as f64);
            let turn = |k: &u32| {
                let x = &e[*k as usize];
                (((x.b.1 - x.a.1) as f64).atan2((x.b.0 - x.a.0) as f64) - d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            };
            let next = from.get(&last.b).into_iter().flatten().filter(|k| !used[**k as usize]).max_by(|a, b| turn(a).total_cmp(&turn(b)));
            let Some(k) = next else { break };
            used[*k as usize] = true;
            own.push(e[*k as usize]);
        }
        let area: f64 = own.iter().map(|x| x.a.0 as f64 * x.b.1 as f64 - x.a.1 as f64 * x.b.0 as f64).sum::<f64>() / 2. / GRID / GRID;
        // What rounding leaves is thrown away.
        if own.len() > 2 && area.abs() > 0.02 && (closed || own.len() > 8) {
            o.push(Loop { edges: own, area });
        }
    }
    o
}

fn contour(v: &[Edge], segs: &[([Pt; 4], bool)]) -> Contour {
    let follows = |a: &Edge, b: &Edge| a.seg == b.seg && (a.tb - b.ta).abs() < 1e-3 && (a.tb >= a.ta) == (b.tb >= b.ta);
    let n = v.len();
    // It begins where a curve does.
    let s = (0..n).find(|i| !follows(&v[(i + n - 1) % n], &v[*i])).unwrap_or(0);
    let mut nodes: Vec<Node> = vec![];
    let mut first_before = None;
    let mut i = 0;
    while i < n {
        let a = &v[(s + i) % n];
        let mut b = a;
        i += 1;
        while i < n && follows(b, &v[(s + i) % n]) {
            b = &v[(s + i) % n];
            i += 1;
        }
        let (p, q) = (point(a.a), point(b.b));
        let mut before = q;
        let (curve, straight) = segs[a.seg as usize];
        let mut x = Node { before: first_before.unwrap_or(p), ..Node::corner(p) };
        if !straight {
            let c = stretch(curve, a.ta, b.tb);
            x.after = (c[1].0 + p.0 - c[0].0, c[1].1 + p.1 - c[0].1);
            before = (c[2].0 + q.0 - c[3].0, c[2].1 + q.1 - c[3].1);
        }
        first_before = Some(before);
        nodes.push(x);
    }
    if let Some(b) = first_before {
        nodes[0].before = b;
    }
    Contour { nodes, closed: true, part: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(p: &[Pt]) -> Curve {
        Curve { contours: vec![Contour { nodes: p.iter().map(|p| Node::corner(*p)).collect(), closed: true, part: 0 }], parts: vec![(true, true)] }
    }
    fn rect(x: f64, y: f64, w: f64, h: f64) -> Curve {
        poly(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
    }
    fn preset(n: &str, x: f64, y: f64, w: f64, h: f64) -> Curve {
        let mut c = Curve::from_paths(&render::geometry::preset_curves(n, &|_| None, w as f32, h as f32).unwrap());
        c.transform(|p| (p.0 + x, p.1 + y));
        c
    }
    fn area(c: &Curve) -> f64 {
        c.contours
            .iter()
            .map(|c| {
                let v = c.flat(0.001);
                (0..v.len()).map(|i| (v[i].0 * v[(i + 1) % v.len()].1 - v[i].1 * v[(i + 1) % v.len()].0) / 2.).sum::<f64>()
            })
            .sum::<f64>()
            .abs()
    }
    fn flats(c: &Curve) -> Vec<Vec<Pt>> {
        c.contours.iter().filter(|c| c.closed).map(|c| c.flat(0.02)).collect()
    }
    fn holds(c: &Curve, p: Pt) -> bool {
        inside(&flats(c), p)
    }
    fn inside(c: &[Vec<Pt>], p: Pt) -> bool {
        let mut o = false;
        for v in c {
            for i in 0..v.len() {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                    o = !o;
                }
            }
        }
        o
    }
    const ALL: [BoolOp; 4] = [BoolOp::Merge, BoolOp::Subtract, BoolOp::Intersect, BoolOp::Combine];

    #[test]
    fn two_squares() {
        let v = [rect(0., 0., 100., 100.), rect(50., 50., 100., 100.)];
        let r = ALL.map(|o| combine(&v, o).unwrap());
        assert_eq!(r.each_ref().map(|c| area(c).round()), [17500., 7500., 2500., 15000.]);
        // Without points that are not needed.
        assert_eq!(r.each_ref().map(Curve::len), [8, 6, 4, 12]);
        // Side by side, with a side in common.
        let v = [rect(0., 0., 100., 100.), rect(100., 20., 50., 50.)];
        let m = combine(&v, BoolOp::Merge).unwrap();
        assert_eq!((m.contours.len(), area(&m).round()), (1, 12500.));
        assert_eq!(combine(&v, BoolOp::Intersect), Err(BoolError::Empty));
        // The same one twice.
        let v = [rect(0., 0., 100., 100.), rect(0., 0., 100., 100.)];
        assert_eq!(combine(&v, BoolOp::Merge).unwrap().len(), 4);
        assert_eq!(combine(&v, BoolOp::Subtract), Err(BoolError::Empty));
        // One inside of the other: a hole.
        let v = [rect(0., 0., 100., 100.), rect(20., 20., 10., 10.)];
        let m = combine(&v, BoolOp::Subtract).unwrap();
        assert_eq!((m.contours.len(), area(&m).round()), (2, 9900.));
        assert!(!holds(&m, (25., 25.)) && holds(&m, (50., 50.)));
    }
    #[test]
    fn curves_stay_curves() {
        let v = [preset("ellipse", 0., 0., 100., 100.), rect(50., -10., 100., 120.)];
        let m = combine(&v, BoolOp::Subtract).unwrap();
        assert!((area(&m) - 3927.).abs() < 3., "{}", area(&m));
        assert_eq!((m.contours.len(), m.len()), (1, 3), "{m:?}");
        // Two circles: four pieces of each at most, and still curved.
        let v = [preset("ellipse", 0., 0., 100., 100.), preset("ellipse", 60., 13., 100., 100.)];
        let m = combine(&v, BoolOp::Merge).unwrap();
        assert!(m.len() <= 10 && (0..m.len()).all(|i| !m.contours[0].segment(i).1), "{m:?}");
        assert!(m.is_valid());
    }
    #[test]
    fn many_parts_and_no_area() {
        // The can has its lid drawn apart; both are the shape.
        let v = [preset("can", 0., 0., 100., 100.), rect(-10., 50., 120., 60.)];
        assert!(holds(&combine(&v, BoolOp::Subtract).unwrap(), (50., 10.)));
        let mut open = rect(0., 0., 10., 10.);
        open.contours[0].closed = false;
        assert_eq!(combine(&[open, rect(0., 0., 5., 5.)], BoolOp::Merge), Err(BoolError::Empty));
        let bad = poly(&[(0., 0.), (f64::NAN, 1.), (3., 3.)]);
        assert_eq!(combine(&[bad, rect(0., 0., 5., 5.)], BoolOp::Merge), Err(BoolError::TooComplex));
        // Two combs with too many crossings are refused, and soon.
        let comb = |t: bool| poly(&(0..3000).flat_map(|i| [(i as f64, 0.), (i as f64 + 0.5, 3000.)]).map(|p| if t { (p.1, p.0) } else { p }).collect::<Vec<_>>());
        assert_eq!(combine(&[comb(false), comb(true)], BoolOp::Merge), Err(BoolError::TooComplex));
    }
    #[test]
    fn cut_where_they_overlap() {
        let sizes = |v: &[Curve]| {
            let mut s: Vec<f64> = fragment(v).unwrap().iter().map(|p| p.area.round()).collect();
            s.sort_by(f64::total_cmp);
            s
        };
        assert_eq!(sizes(&[rect(0., 0., 100., 100.), rect(50., 50., 100., 100.)]), [2500., 7500., 7500.]);
        // A cross: what is left of each bar is in two parts.
        let cross = [rect(0., 40., 100., 20.), rect(40., 0., 20., 100.)];
        assert_eq!(sizes(&cross), [400., 800., 800., 800., 800.]);
        let v = fragment(&cross).unwrap();
        assert_eq!(v.iter().map(|p| (p.is_of(0), p.is_of(1), p.curve.len())).filter(|p| *p == (true, true, 4)).count(), 1);
        // One inside of the other: a ring and what it had in the middle.
        let v = fragment(&[rect(0., 0., 100., 100.), rect(20., 20., 10., 10.)]).unwrap();
        assert_eq!(v.iter().map(|p| (p.area.round(), p.curve.contours.len())).collect::<Vec<_>>(), [(9900., 2), (100., 1)]);
        // Two frames far apart in the same shape: each hole goes with its own.
        let mut frames = rect(0., 0., 100., 100.);
        for r in [rect(20., 20., 10., 10.), rect(200., 0., 50., 50.), rect(210., 10., 20., 20.)] {
            frames.contours.extend(r.contours);
        }
        let v = fragment(&[frames]).unwrap();
        assert_eq!(v.iter().map(|p| p.curve.contours.len()).collect::<Vec<_>>(), [2, 2]);
        assert_eq!(v.iter().map(|p| p.area.round() as i64).sum::<i64>(), 9900 + 2100);
        // Too many pieces.
        let bars = |t: bool| (0..60).map(move |i| if t { rect(0., i as f64 * 3., 200., 1.) } else { rect(i as f64 * 3., 0., 1., 200.) });
        let v: Vec<Curve> = bars(false).chain(bars(true)).collect();
        assert!(matches!(fragment(&v), Err(BoolError::TooComplex)));
        assert!(matches!(fragment(&[]), Err(BoolError::Empty)));
    }
    #[test]
    fn random_shapes_against_samples() {
        let mut s = 12345u64;
        let mut rnd = move |n: u64| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s % n
        };
        for turn in 0..160 {
            let k = 2 + rnd(3) as usize;
            let coarse = turn % 3 == 0;
            let v: Vec<Curve> = (0..k)
                .map(|_| {
                    if turn % 4 == 1 {
                        let n = ["ellipse", "star5", "heart", "donut", "roundRect", "cloud"][rnd(6) as usize];
                        return preset(n, rnd(60) as f64, rnd(60) as f64, 20. + rnd(60) as f64, 20. + rnd(60) as f64);
                    }
                    // Self-crossing polygons; on few places, so that sides and points coincide.
                    let n = 3 + rnd(12);
                    let mut c = poly(&(0..n).map(|_| if coarse { ((rnd(6) * 20) as f64, (rnd(6) * 20) as f64) } else { (rnd(25600) as f64 / 256., rnd(25600) as f64 / 256.) }).collect::<Vec<_>>());
                    if turn % 4 == 2 {
                        for x in &mut c.contours[0].nodes {
                            x.after = (x.p.0 + rnd(40) as f64 - 20., x.p.1 + rnd(40) as f64 - 20.);
                        }
                    }
                    c
                })
                .collect();
            let w: Vec<_> = v.iter().map(flats).collect();
            for op in ALL {
                let r = combine(&v, op).unwrap_or_default();
                assert!(r.contours.iter().all(|c| c.closed && c.nodes.len() > 1));
                let (mut wrong, f) = (0, flats(&r));
                for i in 0..40 {
                    for j in 0..40 {
                        let p = (i as f64 * 3.1 + 0.137, j as f64 * 3.1 + 0.211);
                        let m: Vec<bool> = w.iter().map(|c| inside(c, p)).collect();
                        let n = m.iter().filter(|b| **b).count();
                        let want = match op {
                            BoolOp::Merge => n > 0,
                            BoolOp::Subtract => m[0] && n == 1,
                            BoolOp::Intersect => n == m.len(),
                            BoolOp::Combine => n % 2 == 1,
                        };
                        wrong += (want != inside(&f, p)) as usize;
                    }
                }
                assert!(wrong <= 4, "turn {turn} {op:?}: {wrong}");
            }
            // Each place is in one piece, of just the shapes that are there.
            let v = fragment(&v).unwrap_or_default();
            let drawn: Vec<_> = v.iter().map(|p| flats(&p.curve)).collect();
            let mut wrong = 0;
            for i in 0..40 {
                for j in 0..40 {
                    let p = (i as f64 * 3.1 + 0.137, j as f64 * 3.1 + 0.211);
                    let m: Vec<bool> = w.iter().map(|c| inside(c, p)).collect();
                    let there: Vec<usize> = (0..v.len()).filter(|k| inside(&drawn[*k], p)).collect();
                    let right = match there[..] {
                        [] => m.iter().all(|b| !b),
                        [k] => (0..m.len()).all(|s| v[k].is_of(s) == m[s]),
                        _ => false,
                    };
                    wrong += !right as usize;
                }
            }
            assert!(wrong <= 4, "turn {turn}, in pieces: {wrong}");
        }
    }
}
