//! Bezier curves as they are edited: contours of points with their two handles. The kind of a
//! point (corner, smooth, symmetric) is read from its handles, so files need nothing more than
//! the curve itself.
use render::geometry::GeomPath;

pub type Pt = (f64, f64);
/// Most points of a curve that is edited or drawn.
pub const MAX_NODES: usize = 20_000;

/// A point; a handle on it means that side has none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub p: Pt,
    pub before: Pt,
    pub after: Pt,
}
/// Points put one after another, all of them corners, joined by a smooth curve that goes through
/// them, as the curves of PowerPoint. With a handle of its own in any of them they stay as they are.
pub fn through(nodes: &mut [Node], closed: bool) {
    let n = nodes.len();
    if n < 3 || nodes.iter().any(|x| x.before != x.p || x.after != x.p) {
        return;
    }
    let p: Vec<Pt> = nodes.iter().map(|x| x.p).collect();
    let far = |a: Pt, b: Pt| (a.0 - b.0).hypot(a.1 - b.1);
    for i in 0..n {
        if !closed && (i == 0 || i == n - 1) {
            continue;
        }
        let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]);
        let long = far(a, b);
        if long < 1e-6 {
            continue;
        }
        // Along the line between its neighbours, a third of the way to each one.
        let d = ((b.0 - a.0) / long, (b.1 - a.1) / long);
        let (back, on) = (far(a, p[i]) / 3., far(p[i], b) / 3.);
        nodes[i].before = (p[i].0 - d.0 * back, p[i].1 - d.1 * back);
        nodes[i].after = (p[i].0 + d.0 * on, p[i].1 + d.1 * on);
    }
    if !closed {
        // The ends look at the handle of their neighbour, so that the first and the last piece bend too.
        for (i, h) in [(0, nodes[1].before), (n - 1, nodes[n - 2].after)] {
            let half = ((p[i].0 + h.0) / 2., (p[i].1 + h.1) / 2.);
            if i == 0 {
                nodes[i].after = half;
            } else {
                nodes[i].before = half;
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Corner,
    /// The handles are in line.
    Smooth,
    /// And of the same length.
    Symmetric,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contour {
    pub nodes: Vec<Node>,
    pub closed: bool,
    /// Which of the parts of the shape it is in.
    pub part: usize,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    pub contours: Vec<Contour>,
    /// Whether each part has fill and line.
    pub parts: Vec<(bool, bool)>,
}

pub fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}
fn dist(a: Pt, b: Pt) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
/// A cubic at `t`.
pub fn at(c: [Pt; 4], t: f64) -> Pt {
    let u = 1. - t;
    let k = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
    let f = |g: fn(&Pt) -> f64| c.iter().zip(k).map(|(p, k)| g(p) * k).sum();
    (f(|p| p.0), f(|p| p.1))
}
/// A cubic cut in two at `t`.
pub fn split(c: [Pt; 4], t: f64) -> ([Pt; 4], [Pt; 4]) {
    let (a, b, d) = (lerp(c[0], c[1], t), lerp(c[1], c[2], t), lerp(c[2], c[3], t));
    let (e, f) = (lerp(a, b, t), lerp(b, d, t));
    let m = lerp(e, f, t);
    ([c[0], a, e, m], [m, f, d, c[3]])
}
/// The stretch of a cubic between two parameters (backwards if the second is smaller).
pub fn stretch(c: [Pt; 4], t0: f64, t1: f64) -> [Pt; 4] {
    if t0 > t1 {
        let r = stretch(c, t1, t0);
        return [r[3], r[2], r[1], r[0]];
    }
    let right = split(c, t0).1;
    split(right, if t0 >= 1. { 1. } else { ((t1 - t0) / (1. - t0)).clamp(0., 1.) }).0
}

impl Node {
    pub fn corner(p: Pt) -> Node {
        Node { p, before: p, after: p }
    }
    pub fn kind(&self) -> NodeKind {
        let (a, b) = ((self.before.0 - self.p.0, self.before.1 - self.p.1), (self.after.0 - self.p.0, self.after.1 - self.p.1));
        let (la, lb) = (a.0.hypot(a.1), b.0.hypot(b.1));
        // What a file rounds away still counts as in line.
        if la < 1e-3 || lb < 1e-3 || (a.0 * b.0 + a.1 * b.1) >= 0. || (a.0 * b.1 - a.1 * b.0).abs() > la * lb * 0.02 + 0.03 * la.max(lb) {
            NodeKind::Corner
        } else if (la - lb).abs() <= 0.06 + 0.005 * la.max(lb) {
            NodeKind::Symmetric
        } else {
            NodeKind::Smooth
        }
    }
    fn shift(&mut self, d: Pt) {
        for q in [&mut self.p, &mut self.before, &mut self.after] {
            *q = (q.0 + d.0, q.1 + d.1);
        }
    }
}
impl Contour {
    pub fn segments(&self) -> usize {
        match self.nodes.len() {
            0 | 1 => 0,
            n => n - !self.closed as usize,
        }
    }
    /// Segment `i` as a cubic, and whether it is straight.
    pub fn segment(&self, i: usize) -> ([Pt; 4], bool) {
        let (a, b) = (self.nodes[i], self.nodes[(i + 1) % self.nodes.len()]);
        ([a.p, a.after, b.before, b.p], a.after == a.p && b.before == b.p)
    }
    /// Points of the outline, flattened: `tol` is how far it may be from the curve.
    pub fn flat(&self, tol: f64) -> Vec<Pt> {
        let mut v: Vec<Pt> = self.nodes.first().map(|n| n.p).into_iter().collect();
        for i in 0..self.segments() {
            let (c, straight) = self.segment(i);
            let n = if straight { 1 } else { steps(c, tol) };
            v.extend((1..=n).map(|k| if k == n { c[3] } else { at(c, k as f64 / n as f64) }));
        }
        v
    }
}
/// Straight pieces that follow a cubic within `tol`.
pub fn steps(c: [Pt; 4], tol: f64) -> usize {
    let d = |a: Pt, b: Pt, e: Pt| (a.0 - 2. * b.0 + e.0).hypot(a.1 - 2. * b.1 + e.1);
    let m = d(c[0], c[1], c[2]).max(d(c[1], c[2], c[3]));
    (0.75 * m / tol.max(1e-6)).sqrt().ceil().clamp(1., 200.) as usize
}

impl Curve {
    /// Of outlines read with their curves (`preset_curves`, `custom_curves`).
    pub fn from_paths(v: &[GeomPath]) -> Curve {
        let mut o = Curve::default();
        for g in v {
            let part = o.parts.len();
            o.parts.push((g.fill, g.line));
            for (k, (pts, closed)) in g.contours.iter().enumerate() {
                let curves: std::collections::HashSet<usize> = g.curves.iter().filter(|c| c.0 == k).map(|c| c.1).collect();
                let q = |i: usize| (pts[i].0 as f64, pts[i].1 as f64);
                let mut nodes: Vec<Node> = vec![];
                let mut i = 0;
                while i < pts.len() {
                    if curves.contains(&i) && i + 2 < pts.len() {
                        if let Some(l) = nodes.last_mut() {
                            l.after = q(i);
                        }
                        nodes.push(Node { p: q(i + 2), before: q(i + 1), after: q(i + 2) });
                        i += 3;
                        continue;
                    }
                    if nodes.last().is_none_or(|l| dist(l.p, q(i)) > 1e-4) {
                        nodes.push(Node::corner(q(i)));
                    }
                    i += 1;
                }
                // The end on the start is one point.
                if *closed && nodes.len() > 2 && dist(nodes[0].p, nodes[nodes.len() - 1].p) < 0.02 {
                    let l = nodes.pop().expect("there are more than two");
                    let d = (nodes[0].p.0 - l.p.0, nodes[0].p.1 - l.p.1);
                    if l.before != l.p {
                        nodes[0].before = (l.before.0 + d.0, l.before.1 + d.1);
                    }
                }
                if nodes.len() > 1 {
                    o.contours.push(Contour { nodes, closed: *closed, part });
                }
            }
        }
        o
    }
    pub fn len(&self) -> usize {
        self.contours.iter().map(|c| c.nodes.len()).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.contours.iter().all(|c| c.nodes.len() < 2)
    }
    pub fn node(&self, (c, n): (usize, usize)) -> Option<&Node> {
        self.contours.get(c)?.nodes.get(n)
    }
    fn node_mut(&mut self, (c, n): (usize, usize)) -> Option<&mut Node> {
        self.contours.get_mut(c)?.nodes.get_mut(n)
    }
    pub fn transform(&mut self, f: impl Fn(Pt) -> Pt) {
        for n in self.contours.iter_mut().flat_map(|c| &mut c.nodes) {
            // Handles that are not there stay so.
            let (b, a) = (n.before == n.p, n.after == n.p);
            n.p = f(n.p);
            n.before = if b { n.p } else { f(n.before) };
            n.after = if a { n.p } else { f(n.after) };
        }
    }
    /// The box around the curve itself, not around its handles: x0, y0, x1, y1.
    pub fn bounds(&self) -> [f64; 4] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut add = |p: Pt| b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)];
        for c in &self.contours {
            c.nodes.iter().for_each(|n| add(n.p));
            for i in 0..c.segments() {
                let (s, straight) = c.segment(i);
                if straight {
                    continue;
                }
                for g in [|p: Pt| p.0, |p: Pt| p.1] {
                    let v = s.map(g);
                    // Where the derivative is zero.
                    let (a, b, c) = (-v[0] + 3. * v[1] - 3. * v[2] + v[3], 2. * (v[0] - 2. * v[1] + v[2]), v[1] - v[0]);
                    let r = if a.abs() < 1e-9 {
                        [if b.abs() < 1e-12 { -1. } else { -c / b }, -1.]
                    } else {
                        let d = (b * b - 4. * a * c).max(-1.);
                        if d < 0. { [-1.; 2] } else { [(-b + d.sqrt()) / (2. * a), (-b - d.sqrt()) / (2. * a)] }
                    };
                    r.into_iter().filter(|t| (0. ..=1.).contains(t)).for_each(|t| add(at(s, t)));
                }
            }
        }
        if b[0] > b[2] { [0.; 4] } else { b }
    }
    /// Anything that is not a number, or absurdly far, is not a curve.
    pub fn is_valid(&self) -> bool {
        let ok = |p: Pt| p.0.abs() < 1e6 && p.1.abs() < 1e6;
        !self.is_empty() && self.len() <= MAX_NODES && self.contours.iter().all(|c| c.part < self.parts.len() && c.nodes.iter().all(|n| ok(n.p) && ok(n.before) && ok(n.after)))
    }
    /// The nearest place of the outline: contour, segment, parameter and distance.
    pub fn nearest(&self, p: Pt) -> Option<(usize, usize, f64, f64)> {
        let mut best: Option<(usize, usize, f64, f64)> = None;
        for (k, c) in self.contours.iter().enumerate() {
            for i in 0..c.segments() {
                let (s, straight) = c.segment(i);
                let n = if straight { 1 } else { 24 };
                let mut a = s[0];
                for j in 0..n {
                    let b = at(s, (j + 1) as f64 / n as f64);
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let l = dx * dx + dy * dy;
                    let u = if l > 0. { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0., 1.) } else { 0. };
                    let d = dist(p, lerp(a, b, u));
                    if best.is_none_or(|x| d < x.3) {
                        best = Some((k, i, (j as f64 + u) / n as f64, d));
                    }
                    a = b;
                }
            }
        }
        // A straight one is walked at an even pace.
        best
    }

    // ---------- Changes ----------

    /// Moves some points with their handles.
    pub fn move_nodes(&mut self, which: &[(usize, usize)], d: Pt) {
        for w in which {
            if let Some(n) = self.node_mut(*w) {
                n.shift(d);
            }
        }
    }
    /// Takes a handle somewhere else; the other one follows as the kind of the point says, or
    /// not at all if `free`.
    pub fn move_handle(&mut self, which: (usize, usize), after: bool, to: Pt, free: bool) {
        let Some(n) = self.node_mut(which) else { return };
        let kind = if free { NodeKind::Corner } else { n.kind() };
        let other = if after { n.before } else { n.after };
        let d = (to.0 - n.p.0, to.1 - n.p.1);
        let l = d.0.hypot(d.1);
        let k = match kind {
            NodeKind::Corner => None,
            NodeKind::Smooth => (l > 1e-6).then(|| dist(other, n.p) / l),
            NodeKind::Symmetric => Some(1.),
        };
        let other = k.map_or(other, |k| (n.p.0 - d.0 * k, n.p.1 - d.1 * k));
        (n.before, n.after) = if after { (other, to) } else { (to, other) };
    }
    /// Adds a point on a segment, without changing the line. Returns it.
    pub fn insert_node(&mut self, c: usize, i: usize, t: f64) -> Option<(usize, usize)> {
        if self.len() >= MAX_NODES {
            return None;
        }
        let q = self.contours.get_mut(c).filter(|q| i < q.segments())?;
        let (s, straight) = q.segment(i);
        let t = t.clamp(0.001, 0.999);
        let n = q.nodes.len();
        let node = if straight {
            Node::corner(lerp(s[0], s[3], t))
        } else {
            let (a, b) = split(s, t);
            q.nodes[i].after = a[1];
            q.nodes[(i + 1) % n].before = b[2];
            Node { p: a[3], before: a[2], after: b[1] }
        };
        q.nodes.insert(i + 1, node);
        Some((c, i + 1))
    }
    /// Removes points. Contours left with fewer than two (three, if closed) go too.
    pub fn delete_nodes(&mut self, which: &[(usize, usize)]) {
        for (k, c) in self.contours.iter_mut().enumerate() {
            let mut i = 0;
            c.nodes.retain(|_| {
                i += 1;
                !which.contains(&(k, i - 1))
            });
            if c.nodes.len() == 2 && c.segment(0).1 {
                c.closed = false;
            }
        }
        self.contours.retain(|c| c.nodes.len() > 1);
    }
    pub fn set_kind(&mut self, which: &[(usize, usize)], kind: NodeKind) {
        for w in which {
            let Some(c) = self.contours.get_mut(w.0) else { continue };
            let n = c.nodes.len();
            if w.1 >= n {
                continue;
            }
            let near = |i: Option<usize>| i.map(|i| c.nodes[i].p);
            let (prev, next) = (near(if w.1 > 0 { Some(w.1 - 1) } else { c.closed.then_some(n - 1) }), near(if w.1 + 1 < n { Some(w.1 + 1) } else { c.closed.then_some(0) }));
            let x = &mut c.nodes[w.1];
            if kind == NodeKind::Corner {
                // The handles stay where they are, but free: enough out of line to be told apart.
                if x.kind() != NodeKind::Corner {
                    let d = (x.after.0 - x.p.0, x.after.1 - x.p.1);
                    let (s, k) = 6f64.to_radians().sin_cos();
                    x.after = (x.p.0 + d.0 * k - d.1 * s, x.p.1 + d.0 * s + d.1 * k);
                }
                continue;
            }
            let (Some(prev), Some(next)) = (prev, next) else { continue };
            let (mut la, mut lb) = (dist(x.before, x.p), dist(x.after, x.p));
            // Without a handle, a third of the way to the next point.
            if la < 1e-3 {
                la = dist(prev, x.p) / 3.;
            }
            if lb < 1e-3 {
                lb = dist(next, x.p) / 3.;
            }
            let unit = |a: Pt, b: Pt| {
                let l = dist(a, b).max(1e-9);
                ((b.0 - a.0) / l, (b.1 - a.1) / l)
            };
            let (a, b) = (if x.before == x.p { unit(prev, x.p) } else { unit(x.before, x.p) }, if x.after == x.p { unit(x.p, next) } else { unit(x.p, x.after) });
            let mut d = (a.0 + b.0, a.1 + b.1);
            if d.0.hypot(d.1) < 1e-6 {
                d = (-a.1, a.0);
            }
            let l = d.0.hypot(d.1);
            let d = (d.0 / l, d.1 / l);
            if kind == NodeKind::Symmetric {
                la = (la + lb) / 2.;
                lb = la;
            } else if (la - lb).abs() <= 0.06 + 0.005 * la.max(lb) {
                // Smooth but not symmetric.
                lb = la * 0.9 - 0.1;
            }
            x.before = (x.p.0 - d.0 * la, x.p.1 - d.1 * la);
            x.after = (x.p.0 + d.0 * lb, x.p.1 + d.1 * lb);
        }
    }
    /// Makes straight or curved the segments between chosen points (after the only one, if one).
    pub fn set_straight(&mut self, which: &[(usize, usize)], straight: bool) {
        for (k, c) in self.contours.iter_mut().enumerate() {
            let own: Vec<usize> = which.iter().filter(|w| w.0 == k).map(|w| w.1).collect();
            let n = c.nodes.len();
            for i in 0..c.segments() {
                let j = (i + 1) % n;
                if !(own.contains(&i) && own.contains(&j) || own == [i]) {
                    continue;
                }
                let (a, b) = (c.nodes[i].p, c.nodes[j].p);
                if straight {
                    (c.nodes[i].after, c.nodes[j].before) = (a, b);
                } else if c.segment(i).1 {
                    (c.nodes[i].after, c.nodes[j].before) = (lerp(a, b, 1. / 3.), lerp(a, b, 2. / 3.));
                }
            }
        }
    }
    /// Cuts the outline at a point: a closed contour opens there, an open one becomes two.
    pub fn open_at(&mut self, (c, i): (usize, usize)) -> bool {
        let Some(q) = self.contours.get_mut(c).filter(|q| i < q.nodes.len()) else { return false };
        if q.closed {
            q.nodes.rotate_left(i);
            let mut end = q.nodes[0];
            end.after = end.p;
            q.nodes[0].before = q.nodes[0].p;
            q.nodes.push(end);
            q.closed = false;
            return true;
        }
        if i == 0 || i + 1 == q.nodes.len() {
            return false;
        }
        let mut rest = q.nodes.split_off(i);
        let mut end = rest[0];
        end.after = end.p;
        rest[0].before = rest[0].p;
        q.nodes.push(end);
        let part = q.part;
        self.contours.insert(c + 1, Contour { nodes: rest, closed: false, part });
        true
    }
    /// Closes contours; ends that are together become one point.
    pub fn close(&mut self, c: usize) -> bool {
        let Some(q) = self.contours.get_mut(c).filter(|q| !q.closed && q.nodes.len() > 2) else { return false };
        q.closed = true;
        let l = q.nodes[q.nodes.len() - 1];
        if dist(l.p, q.nodes[0].p) < 0.5 {
            q.nodes.pop();
            let d = (q.nodes[0].p.0 - l.p.0, q.nodes[0].p.1 - l.p.1);
            q.nodes[0].before = if l.before == l.p { q.nodes[0].p } else { (l.before.0 + d.0, l.before.1 + d.1) };
        }
        true
    }

    // ---------- Files ----------

    /// The paths of a `custGeom` whose measurements are `k` a point, from (`x0`, `y0`).
    pub(crate) fn path_list(&self, a: &str, x0: f64, y0: f64, w: f64, h: f64, k: f64) -> String {
        use std::fmt::Write;
        let v = |x: f64| (x * k).round().clamp(-2e12, 2e12) as i64;
        let mut o = String::new();
        for (part, (fill, line)) in self.parts.iter().enumerate() {
            let own: Vec<&Contour> = self.contours.iter().filter(|c| c.part == part && c.nodes.len() > 1).collect();
            if own.is_empty() {
                continue;
            }
            // An open line has nothing to fill.
            let fill = *fill && own.iter().any(|c| c.closed);
            let _ = write!(o, "<{a}:path w=\"{}\" h=\"{}\"{}{}>", v(w).max(1), v(h).max(1), if fill { "" } else { " fill=\"none\"" }, if *line { "" } else { " stroke=\"0\"" });
            for c in own {
                let pt = |p: Pt| format!("<{a}:pt x=\"{}\" y=\"{}\"/>", v(p.0 - x0), v(p.1 - y0));
                let _ = write!(o, "<{a}:moveTo>{}</{a}:moveTo>", pt(c.nodes[0].p));
                for i in 0..c.segments() {
                    let (s, straight) = c.segment(i);
                    let last = c.closed && i + 1 == c.segments();
                    let _ = match straight {
                        true if last => Ok(()),
                        true => write!(o, "<{a}:lnTo>{}</{a}:lnTo>", pt(s[3])),
                        false => write!(o, "<{a}:cubicBezTo>{}{}{}</{a}:cubicBezTo>", pt(s[1]), pt(s[2]), pt(s[3])),
                    };
                }
                if c.closed {
                    let _ = write!(o, "<{a}:close/>");
                }
            }
            let _ = write!(o, "</{a}:path>");
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Curve {
        Curve { contours: vec![Contour { nodes: [(0., 0.), (10., 0.), (10., 10.), (0., 10.)].map(Node::corner).to_vec(), closed: true, part: 0 }], parts: vec![(true, true)] }
    }
    fn near(a: Pt, b: Pt) -> bool {
        dist(a, b) < 1e-6
    }
    #[test]
    fn presets_become_curves() {
        let v = render::geometry::preset_curves("ellipse", &|_| None, 200., 100.).unwrap();
        let c = Curve::from_paths(&v);
        assert_eq!((c.contours.len(), c.contours[0].nodes.len(), c.contours[0].closed), (1, 4, true));
        assert!(c.contours[0].nodes.iter().all(|n| n.kind() == NodeKind::Symmetric), "{:?}", c.contours[0]);
        let b = c.bounds();
        assert!((b[0].abs() + b[1].abs() + (b[2] - 200.).abs() + (b[3] - 100.).abs()) < 0.1, "{b:?}");
        // The handles are outside of the box of the curve.
        let mut d = c.clone();
        d.move_handle((0, 0), true, (-80., -90.), true);
        assert!(d.bounds()[0] > -60.);
    }
    #[test]
    fn a_point_added_leaves_the_line_as_it_was() {
        let v = render::geometry::preset_curves("ellipse", &|_| None, 200., 100.).unwrap();
        let mut c = Curve::from_paths(&v);
        let p = at(c.contours[0].segment(1).0, 0.3);
        let (k, i, t, d) = c.nearest(p).unwrap();
        assert!(k == 0 && i == 1 && (t - 0.3).abs() < 0.01 && d < 0.2);
        let whole = c.contours[0].segment(1).0;
        let n = c.insert_node(0, 1, 0.3).unwrap();
        assert_eq!((n, c.len()), ((0, 2), 5));
        assert!(near(c.node(n).unwrap().p, p));
        assert!(near(at(c.contours[0].segment(1).0, 0.5), at(whole, 0.15)) && near(at(c.contours[0].segment(2).0, 0.5), at(whole, 0.65)));
        // On the last one too, which goes to the first point.
        let mut s = square();
        assert_eq!(s.insert_node(0, 3, 0.5), Some((0, 4)));
        assert_eq!(s.node((0, 4)).unwrap().p, (0., 5.));
        assert_eq!(s.insert_node(0, 9, 0.5), None);
    }
    #[test]
    fn kinds_of_points() {
        let mut c = square();
        let w = [(0, 1)];
        assert_eq!(c.node(w[0]).unwrap().kind(), NodeKind::Corner);
        c.set_kind(&w, NodeKind::Smooth);
        assert_eq!(c.node(w[0]).unwrap().kind(), NodeKind::Smooth);
        c.set_kind(&w, NodeKind::Symmetric);
        assert_eq!(c.node(w[0]).unwrap().kind(), NodeKind::Symmetric);
        // The other handle follows.
        c.move_handle(w[0], true, (14., 3.), false);
        let n = *c.node(w[0]).unwrap();
        assert!(near(n.before, (6., -3.)) && n.kind() == NodeKind::Symmetric);
        c.move_handle(w[0], true, (10., 8.), true);
        assert!(near(c.node(w[0]).unwrap().before, (6., -3.)) && c.node(w[0]).unwrap().kind() == NodeKind::Corner);
        c.set_kind(&w, NodeKind::Smooth);
        c.set_kind(&w, NodeKind::Corner);
        assert_eq!(c.node(w[0]).unwrap().kind(), NodeKind::Corner);
        c.set_straight(&[(0, 0), (0, 1), (0, 2)], true);
        assert_eq!(c, square());
        c.set_straight(&[(0, 3)], false);
        assert!(!c.contours[0].segment(3).1 && c.contours[0].segment(2).1);
    }
    #[test]
    fn open_close_and_delete() {
        let mut c = square();
        assert!(c.open_at((0, 2)));
        assert_eq!((c.contours[0].closed, c.len()), (false, 5));
        assert_eq!(c.node((0, 0)).unwrap().p, (10., 10.));
        assert!(!c.open_at((0, 0)) && c.open_at((0, 2)));
        assert_eq!((c.contours.len(), c.contours[0].nodes.len(), c.contours[1].nodes.len()), (2, 3, 3));
        let mut c = square();
        c.open_at((0, 0));
        assert!(c.close(0) && !c.close(0) && !c.close(7));
        assert_eq!(c, square());
        c.delete_nodes(&[(0, 0), (0, 3)]);
        assert_eq!((c.len(), c.contours[0].closed), (2, false));
        c.delete_nodes(&[(0, 0)]);
        assert!(c.is_empty() && !c.is_valid() && c.bounds() == [0.; 4]);
    }
}
