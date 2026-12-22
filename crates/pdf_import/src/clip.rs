//! Clipping by any path: what is painted is cut to the part that shows. Fills are cut with the
//! suite's own shape operations, which keep curves as curves; lines, where they leave the path.
use crate::content::Seg;
use crate::file::File;
use presentation::boolean::{combine_within, BoolError, BoolOp};
use presentation::curve::{at, steps, stretch, Contour, Curve, Node, Pt};
use std::rc::Rc;

/// Most straight pieces of the paths of one cut with their curves; larger ones are cut as lines
/// by a box, and roughly by anything else.
const MOST: usize = 1500;
/// How far from a curve its lines may be, in points, and most lines in a path.
const FLAT: f64 = 0.05;
const MAX_LINES: usize = 1 << 20;
/// The boxes of a rough cut: smallest side, in points, most of them along the larger side of
/// the shape, and most in all once joined.
const CELL: f64 = 0.25;
const MAX_CELLS: f64 = 1024.;
const MAX_BOXES: usize = 6000;
/// Work for each line that crosses a row of them.
const CROSS_WORK: usize = 8;
/// Work of cutting two shapes, however small, and for each of their pieces.
const MEET_WORK: usize = 2048;
const PIECE_WORK: usize = 512;

/// What shows, if it is not just a box. It never leaves the box of the clip.
#[derive(Debug)]
pub struct Region {
    /// With its curves, unless it has too many pieces to cut with them.
    curve: Option<Curve>,
    flat: Vec<Vec<Pt>>,
    /// Lines in `flat`.
    edges: usize,
    pub bbox: [f64; 4],
    /// The path, for all that is painted through it.
    segs: Rc<Vec<Seg>>,
    /// It is not exactly what the file asks for.
    pub rough: bool,
}

/// Result of cutting something.
#[derive(Debug)]
pub enum Cut {
    /// It all shows.
    Whole,
    Nothing,
    Part(Rc<Vec<Seg>>),
    /// The same, not exactly: too complex, or no work left (nothing then). Never more than what
    /// the clip lets through, but for the size of a box of the rough cut.
    Rough(Rc<Vec<Seg>>),
}

/// The box of a path that is one upright rectangle.
pub fn as_box(segs: &[Seg]) -> Option<[f64; 4]> {
    let mut p: Vec<Pt> = vec![];
    for (i, s) in segs.iter().enumerate() {
        match *s {
            Seg::M(x, y) if i == 0 => p.push((x, y)),
            Seg::L(x, y) if p.len() < 6 => p.push((x, y)),
            Seg::Z if i + 1 == segs.len() => {}
            _ => return None,
        }
    }
    let near = |a: Pt, b: Pt| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
    if p.len() == 5 && near(p[0], p[4]) {
        p.pop();
    }
    let [a, b, c, d] = p[..] else { return None };
    let side = |a: Pt, b: Pt, k: bool| if k { (a.0 - b.0).abs() < 0.01 } else { (a.1 - b.1).abs() < 0.01 };
    let ok = [true, false].into_iter().any(|k| side(a, b, k) && side(b, c, !k) && side(c, d, k) && side(d, a, !k));
    ok.then(|| [a.0.min(c.0), a.1.min(c.1), a.0.max(c.0), a.1.max(c.1)])
}

pub fn box_segs(b: [f64; 4]) -> Vec<Seg> {
    vec![Seg::M(b[0], b[1]), Seg::L(b[2], b[1]), Seg::L(b[2], b[3]), Seg::L(b[0], b[3]), Seg::Z]
}

/// The path as contours. Those that are not closed are, if `close`.
fn curve(segs: &[Seg], close: bool) -> Curve {
    let mut o = Curve { contours: vec![], parts: vec![(true, true)] };
    let mut nodes: Vec<Node> = vec![];
    let mut end = |nodes: &mut Vec<Node>, closed: bool| {
        let mut n = std::mem::take(nodes);
        // The end on the start is one point.
        if closed && n.len() > 2 {
            let (a, b) = (n[0], n[n.len() - 1]);
            if (a.p.0 - b.p.0).abs() < 1e-3 && (a.p.1 - b.p.1).abs() < 1e-3 {
                n.pop();
                n[0].before = if b.before == b.p { a.p } else { b.before };
            }
        }
        if n.len() > 1 {
            o.contours.push(Contour { nodes: n, closed, part: 0 });
        }
    };
    let mut start = (0., 0.);
    for s in segs {
        match *s {
            Seg::M(x, y) => {
                end(&mut nodes, close);
                start = (x, y);
                nodes.push(Node::corner(start));
            }
            Seg::L(x, y) => {
                if nodes.is_empty() {
                    nodes.push(Node::corner(start));
                }
                if nodes.last().is_some_and(|n| n.p != (x, y)) {
                    nodes.push(Node::corner((x, y)));
                }
            }
            Seg::C(a, b, c, d, x, y) => {
                if nodes.is_empty() {
                    nodes.push(Node::corner(start));
                }
                if let Some(l) = nodes.last_mut() {
                    l.after = (a, b);
                }
                nodes.push(Node { before: (c, d), ..Node::corner((x, y)) });
            }
            Seg::Z => end(&mut nodes, true),
        }
    }
    end(&mut nodes, close);
    o
}

fn segs(c: &Curve) -> Vec<Seg> {
    let mut o = vec![];
    for c in &c.contours {
        let Some(n) = c.nodes.first() else { continue };
        o.push(Seg::M(n.p.0, n.p.1));
        for i in 0..c.segments() {
            let (q, straight) = c.segment(i);
            if straight && c.closed && i + 1 == c.segments() {
                break;
            }
            o.push(piece(q, straight));
        }
        if c.closed {
            o.push(Seg::Z);
        }
    }
    o
}
fn piece(q: [Pt; 4], straight: bool) -> Seg {
    if straight { Seg::L(q[3].0, q[3].1) } else { Seg::C(q[1].0, q[1].1, q[2].0, q[2].1, q[3].0, q[3].1) }
}

/// Straight pieces of a curve, roughly as they are cut.
fn pieces(c: &Curve) -> usize {
    c.contours.iter().map(|c| (0..c.segments()).map(|i| c.segment(i)).map(|(q, s)| if s { 1 } else { steps(q, 0.01) }).sum::<usize>()).sum()
}

/// The path as closed lines, its curves in short pieces. `None` if it is of no use, or work
/// ran out.
fn lines(f: &File, segs: &[Seg]) -> Option<Vec<Vec<Pt>>> {
    let c = curve(segs, true);
    let ok = |p: Pt| p.0.abs() < 1e9 && p.1.abs() < 1e9;
    if !c.contours.iter().all(|c| c.nodes.iter().all(|n| ok(n.p) && ok(n.before) && ok(n.after))) {
        return None;
    }
    let n: usize = c.contours.iter().map(|c| (0..c.segments()).map(|i| c.segment(i)).map(|(q, s)| if s { 1 } else { steps(q, FLAT) }).sum::<usize>()).sum();
    // Too many: the curves of such a path are small.
    let each = if n > MAX_LINES { 2 } else { usize::MAX };
    if !f.spend(n.min(MAX_LINES)) {
        return None;
    }
    let flat = |c: &Contour| {
        let mut v = Vec::with_capacity(c.nodes.len());
        for i in 0..c.segments() {
            let (q, straight) = c.segment(i);
            let n = if straight { 1 } else { steps(q, FLAT).min(each) };
            v.extend((0..n).map(|k| if k == 0 { q[0] } else { at(q, k as f64 / n as f64) }));
        }
        v
    };
    Some(c.contours.iter().map(flat).collect())
}

/// Closed lines cut to a box, side by side of it (the border closes what is cut).
fn in_box(mut v: Vec<Vec<Pt>>, b: [f64; 4]) -> Vec<Vec<Pt>> {
    for side in 0..4 {
        // How far inside a point is.
        let d = |p: Pt| [p.0 - b[0], p.1 - b[1], b[2] - p.0, b[3] - p.1][side];
        for c in &mut v {
            if c.iter().all(|p| d(*p) >= 0.) {
                continue;
            }
            let mut o = Vec::with_capacity(c.len());
            for (i, q) in c.iter().enumerate() {
                let p = c[(i + c.len() - 1) % c.len()];
                let (dp, dq) = (d(p), d(*q));
                if (dp >= 0.) != (dq >= 0.) {
                    let t = dp / (dp - dq);
                    let mut x = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                    if side % 2 == 0 { x.0 = b[side] } else { x.1 = b[side] }
                    o.push(x);
                }
                if dq >= 0. {
                    o.push(*q);
                }
            }
            *c = o;
        }
    }
    v.retain(|c| c.len() > 2);
    v
}

fn box_of(v: &[Vec<Pt>]) -> [f64; 4] {
    v.iter().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
}
fn closed(v: &[Vec<Pt>]) -> Vec<Seg> {
    let mut o = Vec::with_capacity(v.iter().map(|c| c.len() + 1).sum());
    for c in v {
        o.extend(c.iter().enumerate().map(|(i, p)| if i == 0 { Seg::M(p.0, p.1) } else { Seg::L(p.0, p.1) }));
        o.push(Seg::Z);
    }
    o
}

/// The cells of a grid over a box whose middle is inside some closed lines.
struct Grid {
    row: usize,
    rows: usize,
    bits: Vec<u64>,
}

impl Grid {
    fn of(f: &File, v: &[Vec<Pt>], b: [f64; 4], cell: f64) -> Option<Grid> {
        let size = |a: f64, z: f64| ((z - a) / cell).ceil().clamp(1., MAX_CELLS) as usize;
        let (w, rows) = (size(b[0], b[2]), size(b[1], b[3]));
        let row = w.div_ceil(64);
        let mut bits = vec![0u64; row * rows];
        let mut work = bits.len() * CROSS_WORK;
        for c in v {
            for (i, p) in c.iter().enumerate() {
                let q = c[(i + 1) % c.len()];
                let (top, low) = if p.1 < q.1 { (*p, q) } else { (q, *p) };
                // The rows whose middle is between the two ends.
                let at = |y: f64| ((y - b[1]) / cell - 0.5).ceil().clamp(0., rows as f64) as usize;
                let slope = (low.0 - top.0) / (low.1 - top.1);
                for y in at(top.1)..at(low.1) {
                    let x = top.0 + (b[1] + (y as f64 + 0.5) * cell - top.1) * slope;
                    let x = ((x - b[0]) / cell - 0.5).ceil().max(0.);
                    // Everything to its right changes: marked where it starts.
                    if x < w as f64 {
                        bits[y * row + x as usize / 64] ^= 1 << (x as usize % 64);
                    }
                    work += CROSS_WORK;
                }
            }
            work += c.len();
            if work > 1 << 16 && !f.spend(std::mem::take(&mut work)) {
                return None;
            }
        }
        for line in bits.chunks_exact_mut(row) {
            let mut on = 0;
            for x in line.iter_mut() {
                for k in [1, 2, 4, 8, 16, 32] {
                    *x ^= *x << k;
                }
                *x ^= on;
                on = if *x >> 63 == 1 { !0 } else { 0 };
            }
            if w % 64 != 0 {
                line[row - 1] &= (1 << (w % 64)) - 1;
            }
        }
        f.spend(work).then_some(Grid { row, rows, bits })
    }

    /// Rectangles that cover what is set; `None` if they are more than `most`.
    fn boxes(&self, b: [f64; 4], cell: f64, most: usize) -> Option<Vec<Vec<Pt>>> {
        let mut o = vec![];
        // Those of the row before, still growing: from, to and first row.
        let mut open: Vec<(usize, usize, usize)> = vec![];
        for y in 0..=self.rows {
            let mut runs: Vec<(usize, usize, usize)> = vec![];
            let mut was = 0;
            for i in 0..if y < self.rows { self.row } else { 0 } {
                let x = self.bits[y * self.row + i];
                // Where it changes from cell to cell.
                let mut t = x ^ (x << 1 | was);
                was = x >> 63;
                while t != 0 {
                    let at = i * 64 + t.trailing_zeros() as usize;
                    t &= t - 1;
                    match runs.last_mut() {
                        Some(r) if r.1 == usize::MAX => r.1 = at,
                        _ => runs.push((at, usize::MAX, y)),
                    }
                }
            }
            if let Some(r) = runs.last_mut().filter(|r| r.1 == usize::MAX) {
                r.1 = self.row * 64;
            }
            let mut k = 0;
            for r in &mut runs {
                while k < open.len() && (open[k].0, open[k].1) < (r.0, r.1) {
                    k += 1;
                }
                if open.get(k).is_some_and(|p| (p.0, p.1) == (r.0, r.1)) {
                    r.2 = open[k].2;
                    open[k].2 = usize::MAX;
                }
            }
            let (px, py) = (|v: usize| (b[0] + v as f64 * cell).min(b[2]), |v: usize| (b[1] + v as f64 * cell).min(b[3]));
            for (x0, x1, from) in open.iter().filter(|p| p.2 != usize::MAX) {
                if o.len() >= most {
                    return None;
                }
                let (l, t, r, z) = (px(*x0), py(*from), px(*x1), py(y));
                o.push(vec![(l, t), (r, t), (r, z), (l, z)]);
            }
            open = runs;
        }
        Some(o)
    }
}

/// What two shapes share, roughly: in small boxes. For those too complex to cut as they are.
fn rough(f: &File, a: &[Vec<Pt>], b: &[Vec<Pt>], within: [f64; 4]) -> Vec<Vec<Pt>> {
    let area = [box_of(a), box_of(b)].into_iter().fold(within, crate::content::intersect);
    let (w, h) = (area[2] - area[0], area[3] - area[1]);
    if !(w > 0. && h > 0.) {
        return vec![];
    }
    let mut cell = CELL.max(w.max(h) / MAX_CELLS);
    for _ in 0..8 {
        let (Some(mut x), Some(y)) = (Grid::of(f, a, area, cell), Grid::of(f, b, area, cell)) else { break };
        x.bits.iter_mut().zip(&y.bits).for_each(|(x, y)| *x &= y);
        if let Some(v) = x.boxes(area, cell, MAX_BOXES) {
            return v;
        }
        cell *= 2.;
    }
    vec![]
}

/// Two shapes cut one by the other, counted as work.
fn meet(f: &File, a: &Curve, b: &Curve) -> Result<Curve, BoolError> {
    let n = pieces(a) + pieces(b);
    if !f.spend(MEET_WORK + if n > MOST { n } else { n * (n + PIECE_WORK) }) || n > MOST {
        return Err(BoolError::TooComplex);
    }
    combine_within(&[a.clone(), b.clone()], BoolOp::Intersect, MOST)
}

impl Region {
    fn new(curve: Curve) -> Region {
        let flat: Vec<Vec<Pt>> = curve.contours.iter().map(|c| c.flat(FLAT)).collect();
        let edges = flat.iter().map(|v| v.len()).sum();
        let segs = Rc::new(segs(&curve));
        Region { flat, edges, bbox: curve.bounds(), segs, curve: (pieces(&curve) <= MOST).then_some(curve), rough: false }
    }
    fn of_lines(flat: Vec<Vec<Pt>>, rough: bool) -> Result<Region, Cut> {
        if flat.is_empty() {
            return Err(if rough { Cut::Rough(Rc::default()) } else { Cut::Nothing });
        }
        Ok(Region { curve: None, edges: flat.iter().map(|v| v.len()).sum(), bbox: box_of(&flat), segs: Rc::new(closed(&flat)), flat, rough })
    }
    /// The region of a clipping path inside a box and another region.
    pub fn of(f: &File, path: &[Seg], within: [f64; 4], old: Option<&Region>) -> Result<Region, Cut> {
        if !f.spend(path.len() + old.map_or(0, |o| o.edges)) {
            return Err(Cut::Rough(Rc::default()));
        }
        match Region::exact(f, curve(path, true), within, old) {
            Ok(c) => return Ok(Region::new(c)),
            Err(BoolError::Empty) => return Err(Cut::Nothing),
            Err(BoolError::TooComplex) => {}
        }
        let Some(v) = lines(f, path) else { return Err(Cut::Rough(Rc::default())) };
        match old {
            None => Region::of_lines(in_box(v, within), false),
            Some(o) => Region::of_lines(rough(f, &v, &o.flat, within), true),
        }
    }
    fn exact(f: &File, mut c: Curve, within: [f64; 4], old: Option<&Region>) -> Result<Curve, BoolError> {
        if c.is_empty() {
            return Err(BoolError::Empty);
        }
        if let Some(o) = old {
            c = meet(f, &c, o.curve.as_ref().ok_or(BoolError::TooComplex)?)?;
        }
        let b = c.bounds();
        if b[0] < within[0] - 0.01 || b[1] < within[1] - 0.01 || b[2] > within[2] + 0.01 || b[3] > within[3] + 0.01 {
            c = meet(f, &c, &curve(&box_segs(within), true))?;
        }
        if c.is_valid() { Ok(c) } else { Err(BoolError::TooComplex) }
    }
    /// The same, seen through a box.
    pub fn within(&self, f: &File, b: [f64; 4]) -> Result<Region, Cut> {
        Region::of(f, &self.segs, b, None)
    }
    pub fn segs(&self) -> Rc<Vec<Seg>> {
        self.segs.clone()
    }
    fn holds(&self, p: Pt) -> bool {
        let mut o = false;
        for v in &self.flat {
            for (i, a) in v.iter().enumerate() {
                let b = v[(i + 1) % v.len()];
                if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                    o = !o;
                }
            }
        }
        o
    }
    /// The parts of a line inside, along it, added to `out`. `ts` is only room to work.
    fn along(&self, a: Pt, b: Pt, ts: &mut Vec<f64>, mut out: impl FnMut(f64, f64)) {
        let d = (b.0 - a.0, b.1 - a.1);
        let l = d.0 * d.0 + d.1 * d.1;
        if l < 1e-18 {
            if self.holds(a) {
                out(0., 1.);
            }
            return;
        }
        ts.clear();
        // Which side of the whole line a point is on, and where along it.
        let side = |p: Pt| d.0 * (p.1 - a.1) - d.1 * (p.0 - a.0);
        let place = |p: Pt| (d.0 * (p.0 - a.0) + d.1 * (p.1 - a.1)) / l;
        for v in &self.flat {
            let Some(mut p) = v.last().copied() else { continue };
            let mut sp = side(p);
            for q in v {
                let sq = side(*q);
                // A corner on the line is on one of the sides, always the same: counted once.
                if (sp > 0.) != (sq > 0.) {
                    let (x, y) = (place(p), place(*q));
                    ts.push(x + (y - x) * sp / (sp - sq));
                }
                (p, sp) = (*q, sq);
            }
        }
        // Inside after an odd number of borders.
        let mut inside = ts.iter().filter(|t| **t <= 0.).count() % 2 == 1;
        ts.retain(|t| *t > 0. && *t < 1.);
        ts.sort_unstable_by(f64::total_cmp);
        ts.push(1.);
        let mut from = 0.;
        for t in ts.iter() {
            if inside && t - from > 1e-6 {
                out(from, *t);
            }
            (inside, from) = (!inside, *t);
        }
    }
}

/// What of a filled path shows through a box and a region.
pub fn fill(f: &File, path: &[Seg], clip: [f64; 4], region: Option<&Region>) -> Cut {
    if !f.spend(path.len() + region.map_or(0, |r| r.edges)) {
        return Cut::Rough(Rc::default());
    }
    if let (Some(b), None) = (as_box(path), region) {
        let b = crate::content::intersect(b, clip);
        return if b[0] >= b[2] || b[1] >= b[3] { Cut::Nothing } else { Cut::Part(Rc::new(box_segs(b))) };
    }
    if let (Some(b), Some(r)) = (as_box(path), region) {
        // The path covers all of it: the usual way of painting a picture or a gradient.
        if b[0] <= r.bbox[0] + 0.01 && b[1] <= r.bbox[1] + 0.01 && b[2] >= r.bbox[2] - 0.01 && b[3] >= r.bbox[3] - 0.01 {
            return Cut::Part(r.segs());
        }
    }
    let own;
    let r = match region {
        Some(r) => r.curve.as_ref(),
        None => {
            own = curve(&box_segs(clip), true);
            Some(&own)
        }
    };
    let c = curve(path, true);
    if c.is_empty() {
        return Cut::Nothing;
    }
    if let (true, Some(r)) = (c.is_valid(), r) {
        match meet(f, &c, r) {
            Ok(c) => return Cut::Part(Rc::new(segs(&c))),
            Err(BoolError::Empty) => return Cut::Nothing,
            Err(BoolError::TooComplex) => {}
        }
    }
    let Some(v) = lines(f, path) else { return Cut::Rough(Rc::default()) };
    match region {
        None => match in_box(v, clip) {
            v if v.is_empty() => Cut::Nothing,
            v => Cut::Part(Rc::new(closed(&v))),
        },
        Some(r) => Cut::Rough(Rc::new(closed(&rough(f, &v, &r.flat, clip)))),
    }
}

/// What of a line shows, by its middle.
pub fn stroke(f: &File, path: &[Seg], clip: [f64; 4], region: Option<&Region>) -> Cut {
    let own;
    let r = match region {
        Some(r) => r,
        None => {
            // A line along the border of the box still shows.
            own = Region::new(curve(&box_segs([clip[0] - 0.05, clip[1] - 0.05, clip[2] + 0.05, clip[3] + 0.05]), true));
            &own
        }
    };
    let c = curve(path, false);
    let ok = |p: Pt| p.0.abs() < 1e9 && p.1.abs() < 1e9;
    let n: usize = c.contours.iter().map(|c| (0..c.segments()).map(|i| c.segment(i)).map(|(q, s)| if s { 1 } else { steps(q, FLAT) }).sum::<usize>()).sum();
    if !c.contours.iter().all(|c| c.nodes.iter().all(|n| ok(n.p) && ok(n.before) && ok(n.after))) || !f.spend(path.len() + n.saturating_mul(r.edges * 2)) {
        return Cut::Rough(Rc::default());
    }
    let mut out: Vec<Seg> = vec![];
    let mut cut = false;
    let (mut ts, mut shown) = (vec![], Vec::<(f64, f64)>::new());
    for c in &c.contours {
        let mut on = false;
        let mut whole = true;
        let begin = out.len();
        for i in 0..c.segments() {
            let (q, straight) = c.segment(i);
            let n = if straight { 1 } else { steps(q, FLAT) };
            shown.clear();
            let mut a = q[0];
            for k in 0..n {
                let b = if k + 1 == n { q[3] } else { at(q, (k + 1) as f64 / n as f64) };
                r.along(a, b, &mut ts, |x, y| {
                    let (x, y) = ((k as f64 + x) / n as f64, (k as f64 + y) / n as f64);
                    match shown.last_mut() {
                        Some(l) if x - l.1 < 1e-9 => l.1 = y,
                        _ => shown.push((x, y)),
                    }
                });
                a = b;
            }
            let point = |t: f64| if straight { (q[0].0 + (q[3].0 - q[0].0) * t, q[0].1 + (q[3].1 - q[0].1) * t) } else { at(q, t) };
            let mut end = 0.;
            for (x, y) in &shown {
                if *x > 1e-6 {
                    (on, whole, cut) = (false, false, true);
                }
                if !on {
                    let p = point(*x);
                    out.push(Seg::M(p.0, p.1));
                    on = true;
                }
                let e = point(*y);
                out.push(if straight { Seg::L(e.0, e.1) } else { piece(stretch(q, *x, *y), false) });
                end = *y;
            }
            if end < 1. - 1e-6 {
                (on, whole, cut) = (false, false, true);
            }
        }
        if whole && c.closed && out.len() > begin {
            out.push(Seg::Z);
        }
    }
    if !cut {
        Cut::Whole
    } else if out.is_empty() {
        Cut::Nothing
    } else {
        Cut::Part(Rc::new(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(s: &[Seg]) -> [i32; 4] {
        curve(s, false).bounds().map(|v| v.round() as i32)
    }
    fn file() -> File {
        File::open(crate::tests::simple_pdf(""), None).unwrap()
    }
    const DIAMOND: [Seg; 5] = [Seg::M(50., 0.), Seg::L(100., 50.), Seg::L(50., 100.), Seg::L(0., 50.), Seg::Z];
    const PAGE: [f64; 4] = [0., 0., 600., 800.];

    #[test]
    fn boxes() {
        assert_eq!(as_box(&box_segs([1., 2., 3., 4.])), Some([1., 2., 3., 4.]));
        assert_eq!(as_box(&DIAMOND), None);
        let f = file();
        let Cut::Part(p) = fill(&f, &box_segs([0., 0., 50., 50.]), [10., 10., 90., 20.], None) else { panic!() };
        assert_eq!(as_box(&p), Some([10., 10., 50., 20.]));
        assert!(matches!(fill(&f, &box_segs([0., 0., 5., 5.]), [10., 10., 90., 20.], None), Cut::Nothing));
    }

    #[test]
    fn fills_and_lines_by_a_path() {
        let f = file();
        let r = Region::of(&f, &DIAMOND, PAGE, None).ok().unwrap();
        // All of it, half of it, none of it.
        let Cut::Part(p) = fill(&f, &box_segs([-10., -10., 200., 200.]), PAGE, Some(&r)) else { panic!() };
        assert_eq!((bounds(&p), p.len()), ([0, 0, 100, 100], 5));
        let Cut::Part(p) = fill(&f, &box_segs([50., -10., 200., 200.]), PAGE, Some(&r)) else { panic!() };
        assert_eq!(bounds(&p), [50, 0, 100, 100]);
        assert!(matches!(fill(&f, &box_segs([0., 0., 20., 20.]), PAGE, Some(&r)), Cut::Nothing));
        let Cut::Part(p) = stroke(&f, &[Seg::M(-50., 50.), Seg::L(300., 50.)], PAGE, Some(&r)) else { panic!() };
        assert_eq!((bounds(&p), p.len()), ([0, 50, 100, 50], 2));
        assert!(matches!(stroke(&f, &[Seg::M(40., 50.), Seg::L(60., 50.)], PAGE, Some(&r)), Cut::Whole));
        // A clip inside another, and one that leaves nothing.
        let r2 = Region::of(&f, &DIAMOND.map(|s| match s { Seg::M(x, y) => Seg::M(x + 50., y), Seg::L(x, y) => Seg::L(x + 50., y), s => s }), PAGE, Some(&r)).ok().unwrap();
        assert_eq!(r2.bbox.map(|v| v.round()), [50., 25., 100., 75.]);
        assert!(matches!(r.within(&f, [0., 0., 10., 10.]), Err(Cut::Nothing)));
        assert_eq!(r.within(&f, [0., 0., 50., 50.]).ok().unwrap().bbox.map(|v| v.round()), [0., 0., 50., 50.]);
    }

    #[test]
    fn curves_stay_curves() {
        let f = file();
        let k = 27.6;
        let circle = [Seg::M(100., 50.), Seg::C(100., 50. + k, 50. + k, 100., 50., 100.), Seg::C(50. - k, 100., 0., 50. + k, 0., 50.), Seg::C(0., 50. - k, 50. - k, 0., 50., 0.), Seg::C(50. + k, 0., 100., 50. - k, 100., 50.), Seg::Z];
        let r = Region::of(&f, &circle, PAGE, None).ok().unwrap();
        let Cut::Part(p) = fill(&f, &box_segs([0., 0., 50., 100.]), PAGE, Some(&r)) else { panic!() };
        assert_eq!((bounds(&p), p.iter().filter(|s| matches!(s, Seg::C(..))).count()), ([0, 0, 50, 100], 2));
    }
}
