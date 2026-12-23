//! Outlines and lines cut around the areas, so that no point of them is left inside.
use super::Area;

type P = (f32, f32);
/// Points, and whether they are closed.
pub(super) type Contours = Vec<(Vec<P>, bool)>;

/// Something that only touches the edge is not inside.
const TOUCH: f32 = 0.02;

fn shrunk(a: Area, by: f32) -> Area {
    let (x, y) = (by.min((a[2] - a[0]) / 4.), by.min((a[3] - a[1]) / 4.));
    [a[0] + x, a[1] + y, a[2] - x, a[3] - y]
}
fn grown(a: Area, by: f32) -> Area {
    [a[0] - by, a[1] - by, a[2] + by, a[3] + by]
}
/// The part of a segment that is inside, from 0 to 1.
fn within(a: P, b: P, r: Area) -> Option<(f32, f32)> {
    let (mut t0, mut t1) = (0f64, 1f64);
    for (p, d, lo, hi) in [(a.0, b.0 as f64 - a.0 as f64, r[0], r[2]), (a.1, b.1 as f64 - a.1 as f64, r[1], r[3])] {
        let (lo, hi) = (lo as f64 - p as f64, hi as f64 - p as f64);
        if d == 0. {
            if lo >= 0. || hi <= 0. {
                return None;
            }
            continue;
        }
        let (u, v) = if d > 0. { (lo / d, hi / d) } else { (hi / d, lo / d) };
        (t0, t1) = (t0.max(u), t1.min(v));
    }
    (t0 < t1).then_some((t0 as f32, t1 as f32))
}
/// The sides of an outline; with `closes`, also the one back to its first point.
fn sides(v: &[P], closes: bool) -> impl Iterator<Item = (P, P)> + '_ {
    let back = (closes && v.len() > 1).then(|| (v[v.len() - 1], v[0]));
    v.windows(2).map(|w| (w[0], w[1])).chain(back)
}
fn has(v: &[(Vec<P>, bool)], q: P) -> bool {
    // Either rule: with any outline around it, it may be painted.
    v.iter().any(|(c, _)| {
        let mut odd = false;
        for (a, b) in sides(c, true) {
            if (a.1 <= q.1) != (b.1 <= q.1) && a.0 + (q.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) > q.0 {
                odd = !odd;
            }
        }
        odd
    })
}
/// Whether what these outlines enclose may reach into an area.
pub(super) fn fill_meets(v: &[(Vec<P>, bool)], areas: &[Area]) -> bool {
    areas.iter().any(|a| {
        let r = shrunk(*a, TOUCH);
        v.iter().any(|(c, _)| sides(c, true).any(|(a, b)| within(a, b, r).is_some())) || has(v, ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2.))
    })
}
/// The same for a line along them that takes `half` at each side.
pub(super) fn stroke_meets(v: &[(Vec<P>, bool)], areas: &[Area], half: f32) -> bool {
    areas.iter().any(|a| {
        let r = shrunk(grown(*a, half), TOUCH);
        v.iter().any(|(c, closes)| sides(c, *closes).any(|(a, b)| within(a, b, r).is_some()))
    })
}

/// What is at one side of an upright or level line. Cutting each outline apart keeps what they
/// enclose together, whatever the rule.
fn half(v: &[P], axis: usize, limit: f32, below: bool) -> Vec<P> {
    let of = |p: P| if axis == 0 { p.0 } else { p.1 };
    let keep = |p: P| if below { of(p) <= limit } else { of(p) >= limit };
    let mut o = Vec::with_capacity(v.len() + 4);
    for (a, b) in sides(v, true) {
        if keep(a) {
            o.push(a);
        }
        if keep(a) != keep(b) {
            let t = (limit as f64 - of(a) as f64) / (of(b) as f64 - of(a) as f64);
            let q = |a: f32, b: f32| (a as f64 + (b as f64 - a as f64) * t) as f32;
            o.push(if axis == 0 { (limit, q(a.1, b.1)) } else { (q(a.0, b.0), limit) });
        }
    }
    o
}
/// To hundredths, without points that say nothing, and from a point that does not depend on where
/// it began: that could be under an area.
fn settled(v: Vec<P>) -> Vec<P> {
    let mut o: Vec<P> = Vec::with_capacity(v.len());
    for p in v {
        let p = ((p.0 * 100.).round() / 100., (p.1 * 100.).round() / 100.);
        if o.last() != Some(&p) {
            o.push(p);
        }
        // A point between two others of the same upright or level line, also there and back.
        while let [.., a, b, c] = o[..] {
            if a.0 == b.0 && b.0 == c.0 || a.1 == b.1 && b.1 == c.1 {
                let n = o.len();
                o.remove(n - 2);
                if a == c {
                    o.pop();
                }
            } else {
                break;
            }
        }
    }
    while o.len() > 1 && o.first() == o.last() {
        o.pop();
    }
    if o.len() < 3 {
        return vec![];
    }
    let first = (0..o.len()).min_by(|a, b| o[*a].0.total_cmp(&o[*b].0).then(o[*a].1.total_cmp(&o[*b].1))).unwrap_or(0);
    o.rotate_left(first);
    // The ends may be on one line too.
    while let [a, .., y, z] = o[..] {
        if o.len() > 3 && (a.0 == y.0 && y.0 == z.0 || a.1 == y.1 && y.1 == z.1) {
            o.pop();
        } else {
            break;
        }
    }
    o
}
/// The outlines around the areas, in pieces that do not share points: each one is painted apart.
/// They overlap by `lap` where that is not inside an area.
pub(super) fn fills(v: &[(Vec<P>, bool)], areas: &[Area], lap: f32) -> Vec<Contours> {
    let mut pieces: Vec<Contours> = vec![v.iter().map(|c| (c.0.clone(), true)).collect()];
    for a in areas {
        let mut next = vec![];
        for p in pieces {
            if !fill_meets(&p, &[*a]) {
                next.push(p);
                continue;
            }
            let cut = |v: &Contours, axis: usize, limit: f32, below: bool| -> Contours { v.iter().map(|c| half(&c.0, axis, limit, below)).filter(|c| c.len() > 2).map(|c| (c, true)).collect() };
            let middle = cut(&cut(&p, 0, a[0] - lap, false), 0, a[2] + lap, true);
            next.extend([cut(&p, 0, a[0], true), cut(&middle, 1, a[1], true), cut(&middle, 1, a[3], false), cut(&p, 0, a[2], false)].into_iter().filter(|c| !c.is_empty()));
        }
        pieces = next;
    }
    pieces.into_iter().map(|c| c.into_iter().map(|c| (settled(c.0), true)).filter(|c| c.0.len() > 2).collect::<Contours>()).filter(|c| !c.is_empty()).collect()
}
/// The same for a rectangle: left, top, right and bottom.
pub(super) fn rects(r: Area, areas: &[Area], lap: f32) -> Vec<Area> {
    let mut v = vec![r];
    for a in areas {
        let s = shrunk(*a, TOUCH);
        let mut next = vec![];
        for r in v {
            // It may have no width at all, and still be seen as a line.
            if r[0] >= s[2] || r[2] <= s[0] || r[1] >= s[3] || r[3] <= s[1] {
                next.push(r);
                continue;
            }
            let (y0, y1) = (r[1].max(a[1] - lap), r[3].min(a[3] + lap));
            let parts = [[r[0], r[1], r[2], a[1]], [r[0], y0, a[0], y1], [a[2], y0, r[2], y1], [r[0], a[3], r[2], r[3]]];
            next.extend(parts.into_iter().filter(|p| p[2] >= p[0] && p[3] >= p[1] && (p[2] > p[0] || r[2] == r[0]) && (p[3] > p[1] || r[3] == r[1])));
        }
        v = next;
    }
    v
}
/// The lines around the areas, `half` away from them: what is left of a cut outline is not closed.
pub(super) fn strokes(v: &[(Vec<P>, bool)], areas: &[Area], half: f32) -> Contours {
    let mut o: Contours = v.to_vec();
    for a in areas {
        // A little more than half, or it would touch the area.
        let r = grown(*a, half + 0.01);
        let mut next: Contours = vec![];
        for (c, closes) in o {
            if !stroke_meets(&[(c.clone(), closes)], &[*a], half) {
                next.push((c, closes));
                continue;
            }
            let mut pieces: Contours = vec![];
            let mut now: Vec<P> = vec![];
            for (a, b) in sides(&c, closes) {
                let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                match within(a, b, r) {
                    None => {
                        if now.is_empty() {
                            now.push(a);
                        }
                        now.push(b);
                    }
                    Some((t0, t1)) => {
                        if t0 > 0. {
                            if now.is_empty() {
                                now.push(a);
                            }
                            now.push(at(t0));
                        }
                        if now.len() > 1 {
                            pieces.push((std::mem::take(&mut now), false));
                        }
                        now.clear();
                        if t1 < 1. {
                            now.extend([at(t1), b]);
                        }
                    }
                }
            }
            if now.len() > 1 {
                // The end of a closed one goes on where it began, if that is seen.
                match pieces.first_mut().filter(|p| closes && p.0.first() == now.last()) {
                    Some(p) => {
                        now.extend(p.0.drain(1..));
                        p.0 = now;
                    }
                    None => pieces.push((now, false)),
                }
            }
            pieces.iter_mut().flat_map(|p| &mut p.0).for_each(|p| *p = ((p.0 * 100.).round() / 100., (p.1 * 100.).round() / 100.));
            pieces.iter_mut().for_each(|p| p.0.dedup());
            pieces.retain(|p| p.0.len() > 1);
            next.extend(pieces);
        }
        o = next;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(v: &[Contours]) -> f32 {
        v.iter().flatten().map(|(c, _)| sides(c, true).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f32>().abs() / 2.).sum()
    }
    const A: Area = [40., 40., 60., 50.];

    #[test]
    fn around_an_area() {
        let square = vec![(vec![(0., 0.), (100., 0.), (100., 100.), (0., 100.)], true)];
        let v = fills(&square, &[A], 0.);
        assert_eq!(v.len(), 4);
        assert!((area(&v) - (10_000. - 200.)).abs() < 0.1 && !v.iter().any(|p| fill_meets(p, &[A])));
        // Nothing of one that is all inside, and one that is far away stays whole.
        assert!(fills(&[(vec![(45., 42.), (55., 42.), (50., 48.)], true)], &[A], 0.3).is_empty());
        assert!(!fill_meets(&[(vec![(60., 40.), (80., 40.), (80., 50.), (60., 50.)], true)], &[A]));
    }
    #[test]
    fn where_it_began_does_not_show() {
        let hidden = |k: usize, inner: &[P]| {
            let mut v = vec![(10., 42.), (40., 42.)];
            v.extend(inner);
            v.extend([(40., 48.), (10., 48.)]);
            v.rotate_left(k);
            fills(&[(v, true)], &[A], 0.3)
        };
        let one = hidden(0, &[(55., 45.)]);
        assert_eq!(one.len(), 1);
        for k in 0..5 {
            assert_eq!(hidden(k, &[(55., 45.)]), one);
        }
        for k in 0..6 {
            assert_eq!(hidden(k, &[(45., 41.), (52., 49.)]), one);
        }
    }
    #[test]
    fn lines() {
        let v = strokes(&[(vec![(0., 45.), (100., 45.)], false)], &[A], 1.);
        assert_eq!(v, [(vec![(0., 45.), (38.99, 45.)], false), (vec![(61.01, 45.), (100., 45.)], false)]);
        // A closed one that begins outside is a single piece.
        let v = strokes(&[(vec![(0., 0.), (50., 0.), (50., 45.), (0., 45.)], true)], &[A], 1.);
        assert_eq!(v.len(), 1);
        assert!(!stroke_meets(&v, &[A], 1.));
        assert_eq!(rects([0., 45., 100., 45.], &[A], 0.3).len(), 2);
        assert_eq!(rects([0., 0., 100., 100.], &[A], 0.).iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum::<f32>(), 9800.);
    }
}
