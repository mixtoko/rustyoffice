//! Text round the outline of an object, and not round its box (`ooxml::contour`).
use document::{Anchor, Drawing, Object};

/// Strips an outline is cut in at most. What each line asks is what a few of them have.
const MOST: usize = 400;
/// Strips that its edges cross at most, all of them together: with many tall ones, it is cut in fewer.
const CROSSED: f32 = 40_000.;
/// What the outlines of a page may cost (`Strips::cost`). Those that come after are as their boxes.
/// It is counted by page, and not by document: a page laid out again has to come out the same.
pub(crate) const PER_PAGE: usize = 40_000;
/// A gap inside of the outline that is less than this has no text.
const GAP: f32 = 40.;

/// How far an outline goes at each height, from the corner of the place that it takes with the room
/// it leaves around.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Strips {
    /// How tall each strip is.
    step: f32,
    /// From where to where each one goes; if the text goes in its gaps, each of its parts.
    parts: Vec<[f32; 2]>,
    /// Where those of each strip begin, and the end.
    begins: Vec<u32>,
    /// The room above and below, together: a strip holds for as much more.
    more: f32,
    /// Its parts or, if it is more, an eighth of the strips that its edges crossed.
    pub cost: usize,
}
impl Strips {
    /// Those of an object, and its box from its own corner: left, top, width and height.
    pub fn of(o: &Object, a: &Anchor) -> Option<(Strips, [f32; 4])> {
        let c = a.contour.as_deref()?;
        let flip = match &o.drawing {
            Drawing::Placed(_, _, f) => *f,
            Drawing::Art(a) => a.flip,
            _ => (false, false),
        };
        let place = crate::art::placed(o.drawing.turn(), flip, o.width, o.height);
        let points: Vec<(f32, f32)> = c.points.iter().map(|p| place((p[0] * o.width, p[1] * o.height))).collect();
        let [top, right, bottom, left] = a.distance;
        let ends = |f: &dyn Fn(&(f32, f32)) -> f32| points.iter().map(f).fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        let ((x0, x1), (y0, y1)) = (ends(&|p| p.0), ends(&|p| p.1));
        let h = y1 - y0;
        if !(h.is_finite() && x0.is_finite() && x1.is_finite() && h > 0.) {
            return None;
        }
        let tall: f32 = points.iter().enumerate().map(|(i, p)| (p.1 - points[(i + 1) % points.len()].1).abs()).sum();
        let n = (h.ceil() as usize).clamp(1, MOST).min(((CROSSED * h / tall) as usize).max(64));
        let step = h / n as f32;
        // From the left edge of the place it takes, with the room at its sides already in each part.
        let points: Vec<(f32, f32)> = points.iter().map(|p| (p.0 - x0 + left, p.1 - y0)).collect();
        let mut rows: Vec<Vec<[f32; 2]>> = vec![vec![]; n];
        // Where the edges cross the top of each strip, to know what is inside.
        let mut cross: Vec<Vec<f32>> = vec![vec![]; if c.through { n } else { 0 }];
        for (i, p) in points.iter().enumerate() {
            let q = points[(i + 1) % points.len()];
            let (p, q) = if p.1 <= q.1 { (*p, q) } else { (q, *p) };
            let at = |y: f32| if q.1 - p.1 < 1e-4 { p.0 } else { p.0 + (q.0 - p.0) * ((y - p.1) / (q.1 - p.1)).clamp(0., 1.) };
            let first = ((p.1 / step) as usize).min(n - 1);
            let last = ((q.1 / step).ceil() as usize).clamp(first + 1, n);
            for k in first..last {
                let (a, b) = if q.1 - p.1 < 1e-4 { (p.0, q.0) } else { (at(k as f32 * step), at((k + 1) as f32 * step)) };
                let part = [a.min(b) - left, a.max(b) + right];
                // An edge begins where the one before ends: they are most often one part.
                match rows[k].last_mut().filter(|r| !c.through || part[0] - r[1] < GAP && r[0] - part[1] < GAP) {
                    Some(r) => *r = [r[0].min(part[0]), r[1].max(part[1])],
                    None => rows[k].push(part),
                }
                let y = k as f32 * step;
                if c.through && p.1 <= y && y < q.1 {
                    cross[k].push(at(y));
                }
            }
        }
        for (k, v) in cross.iter_mut().enumerate() {
            v.sort_unstable_by(f32::total_cmp);
            for w in v.chunks_exact(2) {
                let part = [w[0] - left, w[1] + right];
                rows[k].push(part);
                // It is also the bottom of the one above.
                if k > 0 {
                    rows[k - 1].push(part);
                }
            }
        }
        let (mut parts, mut begins) = (vec![], vec![0]);
        for r in &mut rows {
            joined(r);
            parts.append(r);
            begins.push(parts.len() as u32);
        }
        let cost = parts.len().max((tall / step / 8.) as usize);
        Some((Strips { cost, step, parts, begins, more: top + bottom }, [x0 - left, y0 - top, x1 - x0 + left + right, h + top + bottom]))
    }
    /// What it takes from `y` down to `y + height`, from left to right.
    pub fn within(&self, y: f32, height: f32) -> Vec<[f32; 2]> {
        let n = self.begins.len() - 1;
        let first = (((y - self.more) / self.step).floor().max(0.) as usize).min(n);
        let last = (((y + height) / self.step).ceil().max(0.) as usize).clamp(first, n);
        let mut v = self.parts[self.begins[first] as usize..self.begins[last] as usize].to_vec();
        joined(&mut v);
        v
    }
    /// How far down from `y` its next height is where every part leaves room, or its end.
    pub fn next(&self, y: f32, height: f32, leaves: &dyn Fn([f32; 2]) -> bool) -> f32 {
        let end = (self.begins.len() - 1) as f32 * self.step + self.more;
        let step = self.step.max(1.);
        let mut y = y + step;
        while y < end && !self.within(y, height).into_iter().all(leaves) {
            y += step;
        }
        y.min(end)
    }
}
/// In order, and as one those with no room between them.
fn joined(v: &mut Vec<[f32; 2]>) {
    v.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
    v.dedup_by(|b, a| {
        let one = b[0] - a[1] < GAP;
        if one {
            a[1] = a[1].max(b[1]);
        }
        one
    });
}
