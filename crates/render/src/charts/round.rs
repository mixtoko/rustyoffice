//! Pies and rings.
use super::*;
use std::f32::consts::{PI, TAU};

/// Angles (in turns) of each slice; they add up to 1.
pub fn pie_slices(s: &Series) -> Vec<f64> {
    let v: Vec<f64> = s.values.iter().map(|v| v.unwrap_or(0.).abs()).collect();
    let tot: f64 = v.iter().sum();
    if tot > 0. && tot.is_finite() { v.iter().map(|x| x / tot).collect() } else { vec![] }
}

/// Where the slices of a pie go.
struct Pie {
    at: (f32, f32),
    r: f32,
    /// How flat it is seen, and how thick.
    flat: f32,
    thick: f32,
}
impl Pie {
    fn point(&self, t: f32, r: f32) -> (f32, f32) {
        (self.at.0 + r * t.cos(), self.at.1 + r * self.flat * t.sin())
    }
    fn moved(&self, t: f32, r: f32) -> Pie {
        Pie { at: self.point(t, r), ..*self }
    }
}
/// One of them: which point it is, where it starts and how much it takes, in turns.
type Slice = (Option<usize>, f32, f32);

fn arc(p: &Pie, r: f32, from: f32, angle: f32) -> impl DoubleEndedIterator<Item = (f32, f32)> + '_ {
    let n = ((angle.abs() * r / 4.).ceil() as usize).clamp(2, 200);
    (0..=n).map(move |j| p.point(from + angle * j as f32 / n as f32, r))
}

/// The label of a slice, in the middle of `angle`.
#[allow(clippy::too_many_arguments)]
fn written(d: &mut D, p: &Pie, t: &str, l: &Labels, ink: &Ink, over: Ink, mid: f32, (part, ri): (f32, f32)) {
    if ri == 0. && l.pos == Some(LabelPos::Outside) {
        let m = p.point(mid, p.r + ink.t * 0.7);
        let side = (0.5 - mid.cos() * 0.9).clamp(0., 1.);
        // Several lines grow away from the pie.
        let grow = ink.t * 0.6 * t.matches('\n').count() as f32 * mid.sin();
        // In front of a cake there is its side.
        let front = if mid.sin() > 0. { p.thick } else { 0. };
        d.block(t, m.0, m.1 + grow + front, ink, side);
    } else if part > 0.02 {
        let at = if ri > 0. { (p.r + ri) / 2. } else { p.r * match l.pos {
            Some(LabelPos::Center) => 0.5,
            Some(LabelPos::InsideEnd) => 0.84,
            _ => 0.68,
        } };
        let m = p.point(mid, at);
        d.block(t, m.0, m.1, &over, 0.5);
    }
}
fn label_of(s: &Series, i: usize) -> Option<&Labels> {
    s.point_labels.iter().find(|p| p.0 == i).map_or(Some(&s.labels), |p| p.1.as_ref()).filter(|l| l.any())
}

pub(super) fn draw(d: &mut D, g: &Chart, q: &Group, a: Area) {
    let stub = q.kind == Kind::Circular { stub: true };
    let before = g.groups.iter().take_while(|x| !std::ptr::eq(*x, q)).map(|q| q.series.len()).sum::<usize>();
    // A pie shows one series; a ring, one inside another.
    let shown: Vec<&Series> = q.series.iter().take(if stub { 50 } else { 1 }).collect();
    let Some(first) = shown.first() else { return };
    let outside = |s: &Series| !stub && s.labels.any() && s.labels.pos == Some(LabelPos::Outside);
    let inks: Vec<Inks> = shown.iter().map(|s| Inks::new(d, s, &g.font)).collect();
    let texts: Vec<Vec<String>> = shown.iter().map(|s| texts(s)).collect();
    // What the labels take around it.
    let (mut side, mut top) = (0., 0.);
    if shown.iter().any(|s| outside(s)) {
        let ink = inks[0].of(usize::MAX);
        let wide = texts[0].iter().map(|t| d.size(t, ink).0).fold(0., f32::max).min(a.w * 0.25);
        let lines = texts[0].iter().map(|t| t.matches('\n').count()).max().unwrap_or(0) as f32;
        (side, top) = (wide + ink.t * 0.6, ink.t * (1.6 + lines * 1.2));
    }
    if let Some(k) = q.split.as_ref().filter(|_| !stub) {
        return apart(d, g, q, k, (first, &inks[0], &texts[0], before), a, (side, top));
    }
    let (flat, thick) = match q.tilt.filter(|_| q.is_cake()) {
        Some(t) => (t.to_radians().sin().clamp(0.2, 1.), 0.22 * t.to_radians().cos()),
        None => (1., 0.),
    };
    // With the thickness in proportion to the radius.
    let high = 2. * flat + thick;
    let mut r = (a.w / 2.).min(a.h / high) * 0.92;
    if side > 0. {
        r = ((a.h - 2. * top) / high).min(a.w / 2. - side).max(r * 0.3).min(r);
    }
    // Those that are pulled out need room.
    let away = |s: &Series, i: usize| s.point_explosion.iter().find(|p| p.0 == i).map_or(s.explosion, |p| p.1) as f32 / 100.;
    let most = shown.last().map_or(0., |s| s.point_explosion.iter().map(|p| p.1).max().unwrap_or(0).max(s.explosion) as f32 / 100.);
    r /= 1. + most;
    let whole = Pie { at: (a.x + a.w / 2., a.y + a.h / 2. - thick * r / 2.), r, flat, thick: thick * r };
    let hole = if stub { r * q.hole as f32 / 100. } else { 0. };
    let ring = (r - hole) / shown.len() as f32;
    let turn = if q.counterclockwise { -1. } else { 1. };
    for (nth, s) in shown.iter().enumerate() {
        let k2 = if q.inwards { shown.len() - 1 - nth } else { nth };
        let (ri, r) = (hole + ring * k2 as f32, hole + ring * (k2 + 1) as f32);
        // Only the outer ring can be pulled out.
        let last = k2 == shown.len() - 1;
        let mut begin = q.angle.to_radians() - PI / 2.;
        let mut slices: Vec<(usize, f32, f32)> = vec![];
        for (i, k) in pie_slices(s).into_iter().enumerate().filter(|x| x.1 > 0.) {
            slices.push((i, begin, k as f32));
            begin += turn * k as f32 * TAU;
        }
        let away = |i: usize| if last { away(s, i) * r } else { 0. };
        let place = |i: usize, mid: f32| Pie { r, ..if away(i) == 0. { whole.moved(0., 0.) } else { whole.moved(mid, away(i)) } };
        let color = |i: usize| s.point_color(i).unwrap_or_else(|| g.palette(i));
        if thick > 0. {
            sides(d, before + nth, &slices, turn, &place, &|i| (!s.is_hollow(i)).then(|| color(i)), &|i| away(i) > 0.);
        }
        for (i, begin, k) in slices {
            let angle = turn * k * TAU;
            let mid = begin + angle / 2.;
            let p = place(i, mid);
            let c = color(i);
            let from = d.o.len();
            if !s.is_hollow(i) {
                let mut points: Vec<_> = arc(&p, r, begin, angle).collect();
                let (b1, b2) = (points[0], if ri > 0. { p.point(begin, ri) } else { p.at });
                if ri > 0. {
                    let n = points.len() - 1;
                    points.extend((0..=n).rev().map(|j| p.point(begin + angle * j as f32 / n as f32, ri)));
                } else {
                    points.push(p.at);
                }
                d.o.push(Command::Polygon { points, color: c });
                d.line(b2.0, b2.1, b1.0, b1.1, 1., 0xFFFFFF);
                d.tag(from, Part::Point(before + nth, i));
            }
            let from = d.o.len();
            if let (Some(l), Some(t)) = (label_of(s, i), texts[nth].get(i).filter(|t| !t.is_empty())) {
                written(d, &p, t, l, inks[nth].of(i), inks[nth].inside(i, c), mid, (k, ri));
                d.tag(from, Part::Label(before + nth, i));
            }
        }
        // The border between rings.
        if stub && ri > hole {
            let c = (0..=48).map(|j| whole.point(j as f32 * TAU / 48., ri)).collect();
            d.path(vec![(c, false)], 1., 0xFFFFFF, Dash::Solid);
        }
    }
}

/// The side of a cake: what is seen of it is in front. Of the slices that are pulled out, their cuts too.
fn sides(d: &mut D, nth: usize, slices: &[(usize, f32, f32)], turn: f32, place: &dyn Fn(usize, f32) -> Pie, color: &dyn Fn(usize) -> Option<Color>, out: &dyn Fn(usize) -> bool) {
    let mut order: Vec<usize> = (0..slices.len()).collect();
    let mid = |k: usize| slices[k].1 + turn * slices[k].2 * PI;
    // From the back to the front.
    ooxml::light_sort::sort_positions(&mut order, &mut |a, b| mid(a).sin().total_cmp(&mid(b).sin()));
    let any = slices.iter().any(|s| out(s.0));
    for (i, begin, k) in order.iter().map(|k| slices[*k]) {
        let Some(c) = color(i) else { continue };
        let start = d.o.len();
        let angle = turn * k * TAU;
        let p = place(i, begin + angle / 2.);
        let down = |q: (f32, f32)| (q.0, q.1 + p.thick);
        let dark = mix(0x000000, c, 0.7);
        if any {
            for t in [begin, begin + angle] {
                let e = p.point(t, p.r);
                d.o.push(Command::Polygon { points: vec![p.at, e, down(e), down(p.at)], color: mix(0x000000, c, 0.55) });
            }
        }
        // Its angles, from the lowest, and the halves of turn that are in front.
        let (a, b) = if angle < 0. { (begin + angle, begin) } else { (begin, begin + angle) };
        let half = (a / TAU).floor() as i32;
        for n in half - 1..=half + 2 {
            let (from, to) = (a.max(n as f32 * TAU), b.min(n as f32 * TAU + PI));
            if from < to {
                let edge: Vec<_> = arc(&p, p.r, from, to - from).collect();
                let points = edge.iter().copied().chain(edge.iter().rev().map(|q| down(*q))).collect();
                d.o.push(Command::Polygon { points, color: dark });
            }
        }
        d.tag_quiet(start, Part::Point(nth, i));
    }
}

/// A pie with some of its slices as only one, and what is in it beside: in another pie or in a bar.
fn apart(d: &mut D, g: &Chart, q: &Group, k: &ooxml::chart::Split, (s, inks, texts, nth): (&Series, &Inks, &[String], usize), a: Area, (side, top): (f32, f32)) {
    let parts = pie_slices(s);
    let gone = k.of(s);
    let rest: f64 = parts.iter().zip(&gone).filter(|x| *x.1).map(|x| x.0).sum();
    let color = |i: usize| s.point_color(i).unwrap_or_else(|| g.palette(i));
    // Radius of the first one, and that of the second: `size` of it.
    let size = k.size as f32 / 100.;
    let gap = size * q.gap as f32 / 100.;
    let second = rest > 0.;
    let wide = if !second { 2. } else if k.bar { 2. + gap + size } else { 2. + gap + 2. * size };
    let full = (a.w / wide).min(a.h / 2. / size.max(1.)) * 0.94;
    let r = if side > 0. { ((a.w - 2. * side) / wide).min((a.h / 2. - top) / size.max(1.)).max(full * 0.3).min(full) } else { full };
    let (left, y) = (a.x + (a.w - wide * r) / 2., a.y + a.h / 2.);
    let p = Pie { at: (left + r, y), r, flat: 1., thick: 0. };
    // The slice with the others looks at them.
    let mut slices: Vec<Slice> = vec![];
    let mut begin = if second { rest as f32 * PI } else { q.angle.to_radians() - PI / 2. };
    for (i, v) in parts.iter().enumerate().filter(|x| !gone[x.0] && *x.1 > 0.) {
        slices.push((Some(i), begin, *v as f32));
        begin += *v as f32 * TAU;
    }
    let half = rest as f32 * PI;
    if second {
        slices.push((None, -half, rest as f32));
    }
    let other = parts.len();
    let slice = |d: &mut D, p: &Pie, (i, begin, part): Slice, turns: f32| {
        let angle = turns * TAU;
        let c = color(i.unwrap_or(other));
        let from = d.o.len();
        if !i.is_some_and(|i| s.is_hollow(i)) {
            let mut points: Vec<_> = arc(p, p.r, begin, angle).collect();
            let b = points[0];
            points.push(p.at);
            d.o.push(Command::Polygon { points, color: c });
            d.line(p.at.0, p.at.1, b.0, b.1, 1., 0xFFFFFF);
        }
        d.tag(from, i.map_or(Part::Series(nth), |i| Part::Point(nth, i)));
        let from = d.o.len();
        let text = match i {
            Some(i) => texts.get(i).cloned().unwrap_or_default(),
            None => others(s, &gone, rest),
        };
        let at = i.unwrap_or(usize::MAX);
        if let Some(l) = i.map_or(Some(&s.labels).filter(|l| l.any()), |i| label_of(s, i)).filter(|_| !text.is_empty()) {
            // The one that looks at the others has them where its label would go.
            let l = if i.is_none() { Labels { pos: None, ..l.clone() } } else { l.clone() };
            written(d, p, &text, &l, inks.of(at), inks.inside(at, c), begin + angle / 2., (part.max(turns * 0.5), 0.));
            d.tag(from, i.map_or(Part::Labels(nth), |i| Part::Label(nth, i)));
        }
    };
    for x in slices {
        slice(d, &p, x, x.2);
    }
    if !second {
        return;
    }
    let (r2, x2) = (r * size, left + 2. * r + gap * r);
    let ends = [p.point(-half.min(PI / 2.), r), p.point(half.min(PI / 2.), r)];
    let apart = parts.iter().enumerate().filter(|x| gone[x.0] && *x.1 > 0.);
    if k.bar {
        let mut top = y - r2;
        for (i, v) in apart {
            let high = (v / rest) as f32 * 2. * r2;
            let c = color(i);
            let from = d.o.len();
            if !s.is_hollow(i) {
                d.o.push(Command::Rect { x: x2, y: top, w: r2, h: high, color: c });
                d.line(x2, top, x2 + r2, top, 1., 0xFFFFFF);
            }
            d.tag(from, Part::Point(nth, i));
            let from = d.o.len();
            if let (Some(l), Some(t)) = (label_of(s, i), texts.get(i).filter(|t| !t.is_empty())) {
                let (ink, middle) = (inks.of(i), top + high / 2.);
                if l.pos == Some(LabelPos::Outside) {
                    d.block(t, x2 + r2 + ink.t * 0.4, middle, ink, 0.);
                } else if high >= ink.t {
                    d.block(t, x2 + r2 / 2., middle, &inks.inside(i, c), 0.5);
                }
                d.tag(from, Part::Label(nth, i));
            }
            top += high;
        }
    } else {
        let p2 = Pie { at: (x2 + r2, y), r: r2, flat: 1., thick: 0. };
        let mut begin = -PI / 2.;
        for (i, v) in apart {
            let turns = (v / rest) as f32;
            slice(d, &p2, (Some(i), begin, *v as f32), turns);
            begin += turns * TAU;
        }
    }
    if k.lines {
        let x = if k.bar { x2 } else { x2 + r2 };
        for (e, sign) in ends.into_iter().zip([-1., 1.]) {
            d.line(e.0, e.1, x, y + sign * r2, 1f32.max(d.t * 0.08), 0x7F7F7F);
        }
    }
}
/// What the slice with the others says.
fn others(s: &Series, gone: &[bool], rest: f64) -> String {
    if !s.labels.any() {
        return String::new();
    }
    let sum = s.values.iter().zip(gone).filter(|x| *x.1).filter_map(|x| *x.0).map(f64::abs).sum();
    let one = Series { categories: vec![ooxml::word("Otros").to_string()], values: vec![Some(sum)], name: s.name.clone(), labels: Labels { text: vec![], cells: false, ..s.labels.clone() }, ..Default::default() };
    Writer::new(s, None).text(&one, 0, Some(sum), Some(rest))
}
/// Label of each slice.
fn texts(s: &Series) -> Vec<String> {
    if !s.labels.any() && s.point_labels.is_empty() {
        return vec![];
    }
    let p = pie_slices(s);
    let writer = Writer::new(s, None);
    (0..p.len()).map(|i| writer.text(s, i, s.values[i], Some(p[i]))).collect()
}
