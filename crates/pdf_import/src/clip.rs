//! Clipping by any path: what is painted is cut to the part that shows. Fills are cut with the
//! suite's own shape operations, which keep curves as curves; lines, where they leave the path.
use crate::content::Seg;
use crate::file::File;
use presentation::boolean::{combine_within, BoolError, BoolOp};
use presentation::curve::{at, steps, stretch, Contour, Curve, Node, Pt};

/// Most straight pieces of the paths of one cut; larger ones are left whole.
const MOST: usize = 1500;

/// What shows, if it is not just a box. `curve` never leaves the box of the clip.
#[derive(Debug)]
pub struct Region {
    curve: Curve,
    flat: Vec<Vec<Pt>>,
    pub bbox: [f64; 4],
}

/// Result of cutting something.
pub enum Cut {
    /// It all shows, or it is too complex to cut.
    Whole,
    Nothing,
    Part(Vec<Seg>),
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

/// Two shapes cut one by the other, counted as work.
fn meet(f: &File, a: &Curve, b: &Curve) -> Result<Curve, BoolError> {
    let n = pieces(a) + pieces(b);
    if n > MOST || !f.spend(256 + n * n) {
        return Err(BoolError::TooComplex);
    }
    combine_within(&[a.clone(), b.clone()], BoolOp::Intersect, MOST)
}

impl Region {
    fn new(curve: Curve) -> Region {
        let flat = curve.contours.iter().map(|c| c.flat(0.05)).collect();
        Region { flat, bbox: curve.bounds(), curve }
    }
    /// The region of a clipping path inside a box and another region.
    pub fn of(f: &File, path: &[Seg], within: [f64; 4], old: Option<&Region>) -> Result<Region, Cut> {
        let mut c = curve(path, true);
        let mut cut = |b: &Curve| match meet(f, &c, b) {
            Ok(x) => {
                c = x;
                Ok(())
            }
            Err(BoolError::Empty) => Err(Cut::Nothing),
            // The new one alone.
            Err(BoolError::TooComplex) => Ok(()),
        };
        if let Some(o) = old {
            cut(&o.curve)?;
        }
        let b = c.bounds();
        if b[0] < within[0] - 0.01 || b[1] < within[1] - 0.01 || b[2] > within[2] + 0.01 || b[3] > within[3] + 0.01 {
            match meet(f, &c, &curve(&box_segs(within), true)) {
                Ok(x) => c = x,
                Err(BoolError::Empty) => return Err(Cut::Nothing),
                Err(BoolError::TooComplex) => {}
            }
        }
        if !c.is_valid() || pieces(&c) > MOST {
            return Err(Cut::Whole);
        }
        Ok(Region::new(c))
    }
    /// The same, seen through a box.
    pub fn within(&self, f: &File, b: [f64; 4]) -> Result<Region, Cut> {
        Region::of(f, &segs(&self.curve), b, None)
    }
    pub fn segs(&self) -> Vec<Seg> {
        segs(&self.curve)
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
}

/// What of a filled path shows through a box and a region.
pub fn fill(f: &File, path: &[Seg], clip: [f64; 4], region: Option<&Region>) -> Cut {
    if let (Some(b), None) = (as_box(path), region) {
        let b = crate::content::intersect(b, clip);
        return if b[0] >= b[2] || b[1] >= b[3] { Cut::Nothing } else { Cut::Part(box_segs(b)) };
    }
    if let (Some(b), Some(r)) = (as_box(path), region) {
        // The path covers all of it: the usual way of painting a picture or a gradient.
        if b[0] <= r.bbox[0] + 0.01 && b[1] <= r.bbox[1] + 0.01 && b[2] >= r.bbox[2] - 0.01 && b[3] >= r.bbox[3] - 0.01 {
            return Cut::Part(r.segs());
        }
    }
    let own;
    let r = match region {
        Some(r) => &r.curve,
        None => {
            own = curve(&box_segs(clip), true);
            &own
        }
    };
    let c = curve(path, true);
    if !c.is_valid() {
        return Cut::Whole;
    }
    match meet(f, &c, r) {
        Ok(c) => Cut::Part(segs(&c)),
        Err(BoolError::Empty) => Cut::Nothing,
        Err(BoolError::TooComplex) => Cut::Whole,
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
    let edges: usize = r.flat.iter().map(|v| v.len()).sum();
    let n = pieces(&c);
    if !c.is_valid() || n > 20_000 || !f.spend(n * edges * 2) {
        return Cut::Whole;
    }
    let mut out: Vec<Seg> = vec![];
    let mut cut = false;
    for c in &c.contours {
        let mut on = false;
        let mut whole = true;
        let begin = out.len();
        for i in 0..c.segments() {
            let (q, straight) = c.segment(i);
            let n = if straight { 1 } else { steps(q, 0.05) };
            let mut ts = vec![0.];
            let mut a = q[0];
            for k in 0..n {
                let b = if k + 1 == n { q[3] } else { at(q, (k + 1) as f64 / n as f64) };
                for v in &r.flat {
                    for (j, p) in v.iter().enumerate() {
                        if let Some(t) = crossing(a, b, *p, v[(j + 1) % v.len()]) {
                            ts.push((k as f64 + t) / n as f64);
                        }
                    }
                }
                a = b;
            }
            ts.sort_unstable_by(f64::total_cmp);
            ts.push(1.);
            for w in ts.windows(2).filter(|w| w[1] - w[0] > 1e-6) {
                let m = (w[0] + w[1]) / 2.;
                let point = |t: f64| if straight { (q[0].0 + (q[3].0 - q[0].0) * t, q[0].1 + (q[3].1 - q[0].1) * t) } else { at(q, t) };
                if !r.holds(point(m)) {
                    (on, whole, cut) = (false, false, true);
                    continue;
                }
                if !on {
                    let p = point(w[0]);
                    out.push(Seg::M(p.0, p.1));
                    on = true;
                }
                let e = point(w[1]);
                out.push(if straight { Seg::L(e.0, e.1) } else { piece(stretch(q, w[0], w[1]), false) });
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
        Cut::Part(out)
    }
}

/// Where `ab` crosses `cd`, along `ab`.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<f64> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let k = r.0 * s.1 - r.1 * s.0;
    if k == 0. {
        return None;
    }
    let q = (c.0 - a.0, c.1 - a.1);
    let (t, u) = ((q.0 * s.1 - q.1 * s.0) / k, (q.0 * r.1 - q.1 * r.0) / k);
    ((0. ..=1.).contains(&t) && (0. ..=1.).contains(&u)).then_some(t)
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
