//! Columns, bars, lines and areas with volume. Everything is in a box measured in categories: along
//! the categories, along the values and towards the back.
use ooxml::light_sort::LightSort as _;
use super::axes::{crop_lines, depth, in_lines, longest as most_long, stack_up, too_deep};
use super::*;
use ooxml::chart::{Body, Solid};

/// The most faces of one chart. With more points than that, only the greatest of each few are drawn.
const MAX_FACES: usize = 40_000;
/// Categories that can be told apart on any paper.
const MAX_ACROSS: usize = 2_000;

/// A place in the box: along the categories, along the values and towards the back.
type P = [f32; 3];

/// How a chart is drawn with volume, if it is.
pub(super) fn of(g: &Chart) -> Option<(&Group, &Solid)> {
    let s = g.groups.iter().find_map(|q| Some((q, q.solid.as_ref()?)))?;
    let fits = |q: &Group| matches!(q.kind, Kind::Bars { .. } | Kind::Lines | Kind::Area);
    (g.table.is_none() && g.groups.iter().all(fits)).then_some(s)
}

/// How the box is seen.
struct Seen {
    horizontal: bool,
    /// Its size: along the categories, the values and the depth.
    size: P,
    /// With right angles, how much what is behind moves.
    lean: Option<(f32, f32)>,
    /// Sines and cosines.
    turn: (f32, f32),
    tilt: (f32, f32),
    /// The size of the box from the eye, in radians; none if it is from too far to tell.
    wide: f32,
    /// From how far that is.
    far: f32,
    by: f32,
    at: (f32, f32),
}
impl Seen {
    /// A box with that many categories and that depth, that fills the room there is.
    fn new(q: &Group, k: &Solid, horizontal: bool, (across, deep): (f32, f32), (w, h): (f32, f32)) -> Seen {
        let tilt = q.tilt.filter(|t| t.is_finite()).unwrap_or(15.).clamp(-90., 90.).to_radians().sin_cos();
        let turn = Some(q.angle).filter(|a| a.is_finite()).unwrap_or(0.).to_radians().sin_cos();
        let wide = (k.perspective.min(200) as f32 / 2.).to_radians();
        let mut s = Seen { horizontal, size: [across, across, deep], lean: k.square.then_some((turn.0, tilt.0)), turn, tilt, wide, far: f32::MAX, by: 1., at: (0., 0.) };
        // How long the values are, for a height that is `k` times the width.
        let own = k.height.map(|h| h as f32 / 100.);
        let long = |k: f32| if horizontal { across / k } else { across * k };
        if let Some((kx, ky)) = s.lean {
            let (kx, ky) = (kx.abs(), ky.abs());
            // What is seen of the depth never takes more than what is in front.
            let (along, other) = if horizontal { (ky, kx) } else { (kx, ky) };
            let (total, room) = if horizontal { (h, w) } else { (w, h) };
            let mut z = if along * deep > across * 0.8 { across * 0.8 / along } else { deep };
            let by = |z: f32| total / (across + along * z);
            for _ in 0..80 {
                if other * z * by(z) <= room * 0.42 {
                    break;
                }
                z *= 0.92;
            }
            let free = (room / by(z).max(1e-6) - other * z).max(across * 1e-3);
            (s.size[1], s.size[2]) = (own.map_or(free, long), z);
        } else {
            s.size[2] = deep.min(across * 4.);
            let wanted = w / h.max(0.01);
            // Without a height it is the one that fills the room, but it is never a plate nor a tower.
            let wide = across.max(s.size[2]) / across;
            let (mut low, mut high) = if horizontal { (0.4f32, 2.5f32) } else { (0.35 * wide, 2.5 * wide) };
            for _ in 0..if own.is_some() { 0 } else { 24 } {
                let k = (low * high).sqrt();
                s.size[1] = long(k);
                s.step_back();
                let b = s.bounds();
                if (b[1] - b[0]) / (b[3] - b[2]).max(1e-6) > wanted { low = k } else { high = k }
            }
            s.size[1] = long(own.unwrap_or((low * high).sqrt()));
            s.step_back();
        }
        let b = s.bounds();
        s.by = (w / (b[1] - b[0]).max(1e-6)).min(h / (b[3] - b[2]).max(1e-6));
        s.at = ((w - (b[0] + b[1]) * s.by) / 2., (h - (b[2] + b[3]) * s.by) / 2.);
        s
    }
    /// So far that the whole box is in what is seen.
    fn step_back(&mut self) {
        let half = self.size.iter().map(|v| v * v).sum::<f32>().sqrt() / 2.;
        let k = (self.wide / 2.).tan();
        self.far = if k < 0.01 { f32::MAX } else { (half / k).max(half * 1.3) };
    }
    /// On the paper, without its scale. What goes down is positive.
    fn flat(&self, p: P) -> (f32, f32) {
        let ([x, y], z) = (if self.horizontal { [p[1], p[0]] } else { [p[0], p[1]] }, p[2]);
        if let Some((kx, ky)) = self.lean {
            return (x + z * kx, -(y + z * ky));
        }
        let [w, h] = if self.horizontal { [self.size[1], self.size[0]] } else { [self.size[0], self.size[1]] };
        let (x, y, z) = (x - w / 2., y - h / 2., z - self.size[2] / 2.);
        let back = z * self.turn.1 - x * self.turn.0;
        let (x, up, back) = (x * self.turn.1 + z * self.turn.0, y * self.tilt.1 + back * self.tilt.0, back * self.tilt.1 - y * self.tilt.0);
        let k = if self.far == f32::MAX { 1. } else { self.far / (self.far + back).max(self.far * 0.05) };
        (x * k, -up * k)
    }
    fn at(&self, p: P) -> (f32, f32) {
        let (x, y) = self.flat(p);
        (self.at.0 + x * self.by, self.at.1 + y * self.by)
    }
    fn bounds(&self) -> [f32; 4] {
        let corner = |i: usize| self.flat([0, 1, 2].map(|k| if i >> k & 1 == 1 { self.size[k] } else { 0. }));
        (0..8).map(corner).fold([f32::MAX, f32::MIN, f32::MAX, f32::MIN], |b, p| [b[0].min(p.0), b[1].max(p.0), b[2].min(p.1), b[3].max(p.1)])
    }
    /// Where the eye is, or towards where if it is too far.
    fn eye(&self) -> Eye {
        let (x, y, z) = match self.lean {
            Some((kx, ky)) => (kx, ky, -1.),
            None => (self.tilt.1 * self.turn.0, self.tilt.0, -self.tilt.1 * self.turn.1),
        };
        let v = if self.horizontal { [y, x, z] } else { [x, y, z] };
        if self.lean.is_some() || self.far == f32::MAX {
            return Eye { at: v, near: false };
        }
        Eye { at: [0, 1, 2].map(|k| self.size[k] / 2. + v[k] * self.far), near: true }
    }
}

#[derive(Clone, Copy)]
struct Eye {
    at: P,
    near: bool,
}
impl Eye {
    /// Whether it is on the outer side of a face.
    fn sees(&self, at: P, normal: P) -> bool {
        let k: f32 = (0..3).map(|k| normal[k] * if self.near { self.at[k] - at[k] } else { self.at[k] }).sum();
        k > 1e-6
    }
    /// What is greater is nearer, along one of the directions.
    fn closer(&self, k: usize, v: f32) -> f32 {
        if self.near { -(v - self.at[k]).abs() } else { v * self.at[k] }
    }
    /// Which of the two ends of a direction is farther.
    fn back(&self, k: usize, size: f32) -> f32 {
        if self.closer(k, size) > self.closer(k, 0.) { 0. } else { size }
    }
}

/// The light comes from the front and from above.
fn shade(c: Color, normal: P, horizontal: bool) -> Color {
    let (x, y) = if horizontal { (normal[1], normal[0]) } else { (normal[0], normal[1]) };
    let z = normal[2];
    let all = (x * x + y * y + z * z).max(1e-12);
    let k = (z * z + x * x * if x > 0. { 0.72 } else { 0.8 } + y * y * if y > 0. { 0.88 } else { 0.6 }) / all;
    mix(0, c, k as f64)
}
fn face(d: &mut D, points: Vec<(f32, f32)>, color: Color) {
    // Its own border hides the join with the next one.
    let stroke = Some(crate::Stroke { thickness: 0.5, color, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() });
    d.o.push(Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(color, 1.)), stroke })));
}

/// One bar: where it is, how thick at each end and what it looks like.
struct Bar {
    /// Along the categories, along the values (from its base to its end) and to the back.
    c: (f32, f32),
    v: (f32, f32),
    z: (f32, f32),
    /// What is left of its thickness at its base and at its end.
    taper: (f32, f32),
    /// Sides of the section; four are those of a box.
    sides: usize,
    color: Color,
}
/// The corners of a section of one unit, from its middle.
fn section(sides: usize) -> Vec<(f32, f32)> {
    if sides == 4 {
        return vec![(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    }
    (0..sides).map(|i| (i as f32 + 0.5) / sides as f32 * TAU).map(|a| (a.cos() * 0.5, a.sin() * 0.5)).collect()
}
impl Bar {
    fn draw(&self, d: &mut D, s: &Seen, eye: Eye, section: &[(f32, f32)]) {
        let (c, z) = ((self.c.0 + self.c.1) / 2., (self.z.0 + self.z.1) / 2.);
        let (w, h) = (self.c.1 - self.c.0, self.z.1 - self.z.0);
        let ring = |v: f32, k: f32| section.iter().map(|p| [c + p.0 * w * k, v, z + p.1 * h * k]).collect::<Vec<P>>();
        let (a, b) = (ring(self.v.0, self.taper.0), ring(self.v.1, self.taper.1));
        let long = self.v.1 - self.v.0;
        let up = if long < 0. { -1. } else { 1. };
        let n = section.len();
        // The ends: only one of them can be seen.
        for (ring, k, at, out) in [(&a, self.taper.0, self.v.0, -up), (&b, self.taper.1, self.v.1, up)] {
            let normal = [0., out, 0.];
            if k > 1e-3 && eye.sees([c, at, z], normal) {
                face(d, ring.iter().map(|p| s.at(*p)).collect(), shade(self.color, normal, s.horizontal));
            }
        }
        if long.abs() < 1e-6 {
            return;
        }
        for i in 0..n {
            let j = (i + 1) % n;
            // Outwards from the side, leaning if one end is thinner than the other.
            let (e, f) = (((section[j].0 - section[i].0) * w, (section[j].1 - section[i].1) * h), ((section[i].0 + section[j].0) / 2. * w, (section[i].1 + section[j].1) / 2. * h));
            let mut normal = [e.1, 0., -e.0];
            if normal[0] * f.0 + normal[2] * f.1 < 0. {
                normal = normal.map(|v| -v);
            }
            normal[1] = (normal[0] * f.0 + normal[2] * f.1) * (self.taper.0 - self.taper.1) / long;
            let from = if self.taper.0 >= self.taper.1 { a[i] } else { b[i] };
            if !eye.sees(from, normal) {
                continue;
            }
            let mut points = vec![s.at(a[i]), s.at(a[j])];
            if self.taper.0 <= 1e-3 {
                points.pop();
            }
            points.push(s.at(b[j]));
            if self.taper.1 > 1e-3 {
                points.push(s.at(b[i]));
            }
            face(d, points, shade(self.color, normal, s.horizontal));
        }
    }
}

/// A value of an area: where it is, and from where to where it goes.
type Cut = (f32, f32, f32);
/// The upper side, the lower one and the ends of an area.
fn slab(d: &mut D, s: &Seen, eye: Eye, v: &[Cut], (z0, z1): (f32, f32), color: Color) {
    // Where it goes through its own base, it is cut.
    let mut all: Vec<Cut> = Vec::with_capacity(v.len());
    for w in v.windows(2) {
        all.push(w[0]);
        let (p, q) = (w[0].2 - w[0].1, w[1].2 - w[1].1);
        if p * q < 0. {
            let k = p / (p - q);
            let at = |a: f32, b: f32| a + (b - a) * k;
            all.push((at(w[0].0, w[1].0), at(w[0].1, w[1].1), at(w[0].2, w[1].2)));
        }
    }
    all.extend(v.last());
    let mut order: Vec<usize> = (1..all.len()).collect();
    let near = |i: usize| eye.closer(0, (all[i - 1].0 + all[i].0) / 2.);
    order.light_sort_by(|a, b| near(*a).total_cmp(&near(*b)));
    let quad = |d: &mut D, a: (f32, f32), b: (f32, f32), normal: P| {
        if eye.sees([a.0, a.1, z0], normal) {
            face(d, [[a.0, a.1, z0], [b.0, b.1, z0], [b.0, b.1, z1], [a.0, a.1, z1]].map(|p| s.at(p)).to_vec(), shade(color, normal, s.horizontal));
        }
    };
    let ends = [(all[0], -1f32), (all[all.len() - 1], 1.)];
    let turned = if all[0].0 <= all[all.len() - 1].0 { 1. } else { -1. };
    for i in order {
        let (a, b) = (all[i - 1], all[i]);
        let (high, low) = (|c: Cut| (c.0, c.1.max(c.2)), |c: Cut| (c.0, c.1.min(c.2)));
        let slope = |a: (f32, f32), b: (f32, f32), up: f32| [-(b.1 - a.1) * up * turned, (b.0 - a.0) * up * turned, 0.];
        quad(d, low(a), low(b), slope(low(a), low(b), -1.));
        quad(d, high(a), high(b), slope(high(a), high(b), 1.));
    }
    for (c, side) in ends {
        if (c.1 - c.2).abs() > 1e-6 {
            quad(d, (c.0, c.1), (c.0, c.2), [side * turned, 0., 0.]);
        }
    }
}

/// What is drawn of a series, in the order of the file.
struct Row<'a> {
    q: &'a Group,
    s: &'a Series,
    /// Its place in its group and in the chart.
    on: usize,
    nth: usize,
    /// Its place towards the back.
    deep: usize,
    v: Vec<Option<(f64, f64)>>,
}

pub(super) fn draw(d: &mut D, g: &Chart, (first, solid): (&Group, &Solid), mut a: Area) {
    let n = g.groups.iter().map(num_cats).max().unwrap_or(0);
    let count = g.series().count();
    if n == 0 || count == 0 {
        return;
    }
    let horizontal = g.groups.iter().any(|q| q.kind == Kind::Bars { horizontal: true });
    let edge = g.from_the_axis() && n > 1;
    // With too many points, the greatest one of each few.
    let shown = n.min(MAX_ACROSS).min((MAX_FACES / 6 / count).max(2));
    let starts = |k: usize| k * n / shown;
    let greatest = |s: &Series, k: usize| (starts(k)..starts(k + 1)).filter(|i| s.values.get(*i).copied().flatten().is_some_and(f64::is_finite)).max_by(|a, b| s.values[*a].map(f64::abs).partial_cmp(&s.values[*b].map(f64::abs)).unwrap_or(std::cmp::Ordering::Equal));
    let less = (shown < n).then(|| g.groups.iter().map(|q| {
        let series = q.series.iter().map(|s| Series { values: (0..shown).map(|k| greatest(s, k).and_then(|i| s.values[i])).collect(), ..Default::default() }).collect();
        Group { kind: q.kind, grouping: q.grouping, series, ..Default::default() }
    }).collect::<Vec<_>>());
    let mut rows: Vec<Row> = vec![];
    let mut deep = 0;
    for (i, q) in g.groups.iter().enumerate() {
        let apart = q.solid.as_ref().map_or(!matches!(q.kind, Kind::Bars { .. }), |s| s.deep) && q.grouping == Grouping::No;
        let data = stack_up(less.as_ref().map_or(q, |l| &l[i]), shown);
        for ((on, s), v) in q.series.iter().enumerate().zip(data) {
            rows.push(Row { q, s, on, nth: rows.len(), deep: if apart { deep + on } else { deep }, v });
        }
        deep += if apart { q.series.len() } else { usize::from(!q.series.is_empty()) };
    }

    // The letters, the numbers and the names.
    let (names_ink, up) = (d.ink(&g.x.font, &g.font, 1., false), d.ink(&g.y.font, &g.font, 1., false));
    let t = d.t;
    let long = if horizontal { a.w } else { a.h } * 0.8;
    let marks = (long / (up.t * if horizontal { 5. } else { 1.9 })).clamp(2., 10.) as f64;
    let pct = g.groups.iter().any(|q| q.grouping == Grouping::Pct && q.kind.stacks());
    let scale = {
        let log = g.y.log.is_some();
        let (mut low, mut high) = rows.iter().flat_map(|r| r.v.iter().flatten()).filter(|p| p.1.is_finite() && (!log || p.1 > 0.)).fold((f64::MAX, f64::MIN), |b, p| (b.0.min(p.1), b.1.max(p.1)));
        if g.groups.iter().any(|q| q.kind != Kind::Lines) && !log {
            (low, high) = (low.min(0.), high.max(0.));
        }
        let mut axis = g.y.clone();
        if pct {
            axis.min = axis.min.or((low >= 0.).then_some(0.));
            axis.max = axis.max.or(Some(1.));
        }
        Scale { top: g.x.at_end, cross: g.x.cross, ..Scale::new(&axis, low, high, marks) }
    };
    let by = g.y.units.as_ref().map_or(1., |u| u.by);
    let seen_axis = |x: &Axis| !x.hidden && x.ticks != Ticks::None;
    let numbers: Vec<(f32, String)> = scale.marks().iter().map(|v| scale.at(*v)).zip(scale.texts(g.y.format.as_deref(), pct, by)).collect();
    let names = categories(g, n);
    let levels = under::levels(g, n);
    let series_names: Vec<String> = if deep > 1 && seen_axis(&g.x) {
        let mut v = vec![String::new(); deep];
        let of = |r: &Row| if r.s.name.is_empty() { format!("Serie {}", r.nth + 1) } else { r.s.name.chars().take(60).collect() };
        rows.iter().rev().for_each(|r| v[r.deep] = of(r));
        v
    } else {
        vec![]
    };

    // Room for what is written around.
    for (which, x, upright) in [(Which::X, &g.x, horizontal), (Which::Y, &g.y, !horizontal)] {
        let units = x.units.as_ref().filter(|u| u.shown && std::ptr::eq(x, &g.y)).map(|u| (d.ink(&Font::default(), &g.font, 1., false), u.label(), false));
        let title = x.title.clone().map(|s| (d.ink(&x.title_font, &g.font, 1., true), s, true));
        for (ink, s, title) in title.into_iter().chain(units).filter(|x| !x.1.is_empty()).filter(|_| !x.hidden) {
            let s = d.crop(&s.replace('\n', " "), &ink, if upright { a.h } else { a.w });
            let room = ink.t * 1.6;
            if upright {
                if title {
                    d.title_up(which, &s, a.x + ink.t, a.y + a.h / 2., &ink);
                } else {
                    d.vertical(&s, a.x + ink.t, a.y + a.h / 2., &ink);
                }
                (a.x, a.w) = (a.x + room, a.w - room);
            } else {
                if title {
                    d.title(which, &s, a.x + a.w / 2., a.y + a.h - ink.t * 0.2, &ink);
                } else {
                    d.text(&s, a.x + a.w / 2., a.y + a.h - ink.t * 0.2, &ink, 0.5);
                }
                a.h -= room;
            }
        }
    }
    let wide = |d: &mut D, v: &mut dyn Iterator<Item = &String>, ink: &Ink| v.take(200).map(|s| d.width(s, ink)).fold(0., f32::max);
    let longest = if seen_axis(&g.x) { wide(d, &mut names.iter(), &names_ink) } else { 0. };
    let number_wide = if seen_axis(&g.y) { wide(d, &mut numbers.iter().map(|x| &x.1), &up) } else { 0. };
    let beside = if series_names.is_empty() { 0. } else { wide(d, &mut series_names.iter(), &names_ink).min(a.w * 0.2) + t * 0.8 };
    let level = names_ink.t * 1.5 * if seen_axis(&g.x) { levels.len() as f32 } else { 0. };
    let left = if horizontal { longest.min(a.w * 0.35) + level } else { number_wide } + t * 0.8;
    // The names of the series go along the side that is in front.
    let turned = first.angle.to_radians().sin_cos();
    let to_right = if solid.square { turned.0 >= 0. } else { (turned.0 >= 0.) == (turned.1 >= 0.) };
    let (own_left, beside) = (left, if to_right { beside } else { 0. });
    let left = if to_right { left } else { left.max(wide(d, &mut series_names.iter(), &names_ink).min(a.w * 0.2) + t * 0.8) };
    let (mut turn, mut names_long) = (0., longest);
    // The names, if they go in several lines, and what those after the first one take.
    let (mut lines, mut more_lines): (Option<Vec<String>>, f32) = (None, 0.);
    let below = if horizontal {
        if seen_axis(&g.y) { up.t * 1.6 } else { 0. }
    } else if seen_axis(&g.x) {
        let band = (a.w - left - beside) * 0.85 / n as f32;
        let lean = longest + names_ink.t * 0.3 > band && band >= names_ink.t * 1.6;
        turn = g.x.turn.unwrap_or(if lean { 45. } else { 0. });
        if lean && (turn == 0. || g.x.turn.is_none() && too_deep(longest, names_ink.t, turn, a.h)) {
            lines = in_lines(d, &names, &names_ink, band * 0.92, a.h);
            if lines.is_some() {
                turn = 0.;
            }
        }
        if turn != 0. {
            names_long = longest.min(a.h * 0.4 / turn.to_radians().sin().abs().max(0.1));
            if g.x.turn.is_none() {
                names_long = names_long.min(most_long(names_ink.t, turn, a.h));
            }
        }
        more_lines = names_ink.t * 1.2 * lines.iter().flatten().map(|s| s.matches('\n').count()).max().unwrap_or(0) as f32;
        depth(names_long, names_ink.t, turn).min(a.h * 0.5) + more_lines + level
    } else {
        0.
    };
    let m = Area { x: a.x + left, y: a.y + t * 0.5, w: a.w - left - beside.max(t * 0.5), h: a.h - below - t * 0.7 };
    if m.w < t || m.h < t {
        return;
    }

    // Each row is as deep as a bar is wide, more or less.
    let across = if edge { shown - 1 } else { shown } as f32;
    let slots = |q: &Group| if q.grouping != Grouping::No || q.solid.as_ref().is_some_and(|s| s.deep) { 1 } else { q.series.len().max(1) };
    let thick = |q: &Group| match q.kind {
        Kind::Bars { .. } => 1. / (slots(q) as f32 + q.gap as f32 / 100.),
        _ => 1. / (1. + solid.gap_depth as f32 / 100.),
    };
    let share = 1. / (1. + solid.gap_depth as f32 / 100.);
    let widest = g.groups.iter().map(thick).fold(0., f32::max);
    let least = across * if g.groups.iter().all(|q| matches!(q.kind, Kind::Bars { .. })) { 0.03 } else { 0.1 };
    let row = (widest / share * solid.depth as f32 / 100.).max(least);
    let mut s = Seen::new(first, solid, horizontal, (across, row * deep as f32), (m.w, m.h));
    s.at = (s.at.0 + m.x, s.at.1 + m.y);
    let eye = s.eye();
    let [_, high, far] = s.size;
    let row = far / deep as f32;
    let height = |v: f64| scale.at(v).clamp(0., 1.) * high;
    let along = |k: f32| if g.x.reversed { across - k } else { k };
    let middle = |i: usize| along(if edge { i as f32 } else { i as f32 + 0.5 });

    // The walls at the back, with a line for each number.
    let (back_c, back_z) = (eye.back(0, across), eye.back(2, far));
    let back_v = eye.back(1, high);
    let paint = |own: &Look, other: &Look| match (own.fill, other.fill) {
        (AxisLine::Color(c), _) | (AxisLine::Automatic, AxisLine::Color(c)) => Some(c),
        _ => None,
    };
    // For horizontal bars the floor is at the end of the categories, and a wall at that of the values.
    let of_c = [[back_c, 0., 0.], [back_c, high, 0.], [back_c, high, far], [back_c, 0., far]];
    let of_v = [[0., back_v, 0.], [across, back_v, 0.], [across, back_v, far], [0., back_v, far]];
    let of_z = [[0., 0., back_z], [across, 0., back_z], [across, high, back_z], [0., high, back_z]];
    let (side, floor) = if horizontal { (of_v, of_c) } else { (of_c, of_v) };
    let flat = |v: [P; 4]| v.map(|p| s.at(p)).to_vec();
    let outline = |k: &Look| match k.line {
        AxisLine::Color(c) => Some(c),
        _ => None,
    };
    for (wall, look, usual) in [(of_z, &solid.wall, &g.wall), (side, &solid.wall, &g.wall), (floor, &solid.floor, &Look::default())] {
        if let Some(c) = paint(look, usual) {
            face(d, flat(wall), c);
        }
        if let Some(c) = outline(look) {
            d.path(vec![(flat(wall), true)], 0.75, c, Dash::Solid);
        }
    }
    d.region(Part::Wall, [m.x, m.y, m.w, m.h]);
    let from = d.o.len();
    let rule = |d: &mut D, v: Vec<P>, c: Color| d.path(vec![(v.into_iter().map(|p| s.at(p)).collect(), false)], 0.75, c, Dash::Solid);
    if g.y.grid {
        for (h, _) in &numbers {
            let v = h * high;
            rule(d, vec![[back_c, v, far - back_z], [back_c, v, back_z], [across - back_c, v, back_z]], g.y.grid_color.unwrap_or(GRID_COLOR));
        }
    }
    d.tag(from, Part::Grid(1));
    let from = d.o.len();
    if g.x.grid {
        for i in (0..=shown).step_by((shown / MAX_MARKS).max(1)).filter(|i| *i as f32 <= across) {
            let c = i as f32;
            rule(d, vec![[c, back_v, far - back_z], [c, back_v, back_z], [c, high - back_v, back_z]], g.x.grid_color.unwrap_or(GRID_COLOR));
        }
    }
    d.tag(from, Part::Grid(0));
    d.path(vec![(flat(floor), true)], 0.75, GRID_COLOR, Dash::Solid);

    // Where those that end in the greatest one would.
    let most = rows.iter().flat_map(|r| r.v.iter().flatten()).filter(|p| p.1.is_finite()).fold((0f64, 0f64), |b, p| (b.0.min(p.1), b.1.max(p.1)));
    // From the back to the front: the rows, and in each one, what is farther first.
    let mut order: Vec<usize> = (0..deep).collect();
    order.light_sort_by(|a, b| eye.closer(2, (*a as f32 + 0.5) * row).total_cmp(&eye.closer(2, (*b as f32 + 0.5) * row)));
    let own_color = |r: &Row, i: usize| {
        let c = color_of(g, r.s, r.nth);
        r.s.point_color(i).unwrap_or_else(|| if r.q.vary && r.q.series.len() == 1 && r.s.color.is_none() { g.palette(i) } else { c })
    };
    let point = |s: &Series, k: usize| if shown < n { greatest(s, k).unwrap_or(starts(k)) } else { k };
    let bars = rows.iter().filter(|r| matches!(r.q.kind, Kind::Bars { .. })).count() * shown;
    let round = ((MAX_FACES / bars.max(1)).saturating_sub(2) * 2).clamp(6, if bars > 400 { 12 } else { 28 }) & !1;
    let sections = [section(4), section(round)];
    // Where each label goes, and how far its bar gets.
    let mut tops: Vec<(usize, usize, P)> = vec![];
    for z in order {
        let of_row: Vec<usize> = (0..rows.len()).filter(|r| rows[*r].deep == z).collect();
        let Some(q) = of_row.first().map(|r| rows[*r].q) else { continue };
        let z0 = (z as f32 + 0.5 - share / 2.) * row;
        let z = (z0, z0 + share * row);
        match q.kind {
            Kind::Bars { .. } => {
                let w = thick(q);
                let start = 0.5 - w * slots(q) as f32 / 2.;
                let mut all: Vec<(f32, f32, Bar, Part)> = vec![];
                // For the ones that get thinner: the whole of each pile.
                let mut whole = vec![(0f64, 0f64); shown];
                for r in of_row.iter().map(|r| &rows[*r]) {
                    for (i, (_, v)) in r.v.iter().enumerate().filter_map(|(i, v)| Some((i, (*v)?))) {
                        whole[i] = (whole[i].0.min(v), whole[i].1.max(v));
                    }
                }
                for r in of_row.iter().map(|r| &rows[*r]) {
                    let body = r.s.body.or(r.q.solid.as_ref().map(|s| s.body)).unwrap_or_default();
                    let slot = if slots(q) == 1 { 0 } else { r.on };
                    for (k, v) in r.v.iter().enumerate() {
                        let Some((from, to)) = *v else { continue };
                        let i = point(r.s, k);
                        if !to.is_finite() || r.s.is_hollow(i) {
                            continue;
                        }
                        let at = |v: f64| if v == 0. { height(scale.base()) } else { height(v) };
                        let c = along(k as f32 + start + w * slot as f32);
                        let c = if g.x.reversed { (c - w, c) } else { (c, c + w) };
                        // Where it would end in a tip.
                        let piled = r.q.grouping != Grouping::No;
                        let tip = match body {
                            Body::Box | Body::Cylinder => None,
                            Body::Cone | Body::Pyramid if piled => Some(if to < 0. { whole[k].0 } else { whole[k].1 }),
                            Body::Cone | Body::Pyramid => Some(to),
                            _ => Some(if to < 0. { most.0 } else { most.1 }),
                        };
                        let left = |v: f64| tip.filter(|t| *t != 0.).map_or(1., |t| (1. - v / t).clamp(0., 1.) as f32);
                        let sides = if matches!(body, Body::Box | Body::Pyramid | Body::PyramidToMax) { 4 } else { round };
                        let v = (at(from), at(to));
                        let bar = Bar { c, v, z, taper: (left(from), left(to)), sides, color: own_color(r, i) };
                        all.push((eye.closer(0, (c.0 + c.1) / 2.), eye.closer(1, (v.0 + v.1) / 2.), bar, Part::Point(r.nth, i)));
                        if r.s.labels.any() || !r.s.point_labels.is_empty() {
                            let front = if back_z == 0. { z.1 } else { z.0 };
                            let inside = piled || r.s.labels.pos == Some(LabelPos::Center);
                            tops.push((r.nth, i, [(c.0 + c.1) / 2., if inside { (v.0 + v.1) / 2. } else { v.1 }, front]));
                        }
                    }
                }
                all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                for (_, _, bar, part) in all {
                    let from = d.o.len();
                    bar.draw(d, &s, eye, &sections[usize::from(bar.sides != 4)]);
                    d.tag(from, part);
                }
            }
            _ => {
                let mut fronts: Vec<(Vec<(f32, f32)>, Color, Part)> = vec![];
                // Seen from above, each one is over the one before.
                let from_above = eye.back(1, high) == 0.;
                let piled: Vec<usize> = if from_above { of_row } else { of_row.into_iter().rev().collect() };
                for r in piled.into_iter().map(|r| &rows[r]).filter(|r| !r.s.hollow) {
                    let c = color_of(g, r.s, r.nth);
                    let lines = r.q.kind == Kind::Lines;
                    let floor = |v: f64| if v == 0. { height(scale.base()) } else { height(v) };
                    let points = r.v.iter().enumerate().map(|(k, v)| match v {
                        Some((a, b)) if b.is_finite() => Some((middle(k), floor(*a), if *b == 0. { floor(0.) } else { height(*b) })),
                        // There, an area goes down to its base.
                        _ if !lines || g.blanks == Blanks::Zero => Some((middle(k), floor(0.), floor(0.))),
                        _ => None,
                    });
                    let mut runs: Vec<Vec<Cut>> = vec![vec![]];
                    for p in points {
                        match p {
                            Some(p) => runs.last_mut().expect("there is one").push(p),
                            None if g.blanks == Blanks::Span => {}
                            None => runs.push(vec![]),
                        }
                    }
                    if r.s.labels.any() || !r.s.point_labels.is_empty() {
                        let front = if back_z == 0. { z.1 } else { z.0 };
                        tops.extend(r.v.iter().enumerate().filter_map(|(k, v)| Some((k, (*v)?))).map(|(k, v)| (r.nth, point(r.s, k), [middle(k), if lines { height(v.1) } else { (floor(v.0) + height(v.1)) / 2. }, front])));
                    }
                    for run in runs.into_iter().filter(|v| v.len() > 1) {
                        let (from, part) = (d.o.len(), Part::Series(r.nth));
                        if lines {
                            ribbon(d, &s, eye, &run, z, c);
                            d.tag(from, part);
                        } else {
                            slab(d, &s, eye, &run, z, c);
                            d.tag_quiet(from, part);
                            let front = if back_z == 0. { z.1 } else { z.0 };
                            let edge = run.iter().map(|p| s.at([p.0, p.2, front])).chain(run.iter().rev().map(|p| s.at([p.0, p.1, front]))).collect();
                            fronts.push((edge, c, part));
                        }
                    }
                }
                for (edge, c, part) in fronts {
                    let from = d.o.len();
                    face(d, edge, c);
                    d.tag(from, part);
                }
            }
        }
    }
    labels(d, g, &rows, (pct, by), tops, &s);

    // What is written along the edges in front.
    let front = far - back_z;
    let from = d.o.len();
    if seen_axis(if horizontal { &g.x } else { &g.y }) {
        // The leftmost of the two edges where a wall ends.
        let ink = if horizontal { &names_ink } else { &up };
        let place = |h: f32, side: bool| if horizontal { [h, if side { back_v } else { high - back_v }, if side { front } else { back_z }] } else { [if side { back_c } else { across - back_c }, h, if side { front } else { back_z }] };
        let side = s.at(place(0., true)).0 <= s.at(place(0., false)).0;
        let list: Vec<(f32, &String)> = if horizontal {
            (0..n).step_by((n / 1_000).max(1)).map(|i| (along((if edge { i as f32 } else { i as f32 + 0.5 }) * across / if edge { (n - 1) as f32 } else { n as f32 }), &names[i])).collect()
        } else {
            numbers.iter().map(|x| (x.0 * high, &x.1)).collect()
        };
        let mut last: Option<f32> = None;
        for (h, name) in list {
            let p = s.at(place(h, side));
            if last.is_some_and(|l| (l - p.1).abs() < ink.t * 1.05) {
                continue;
            }
            last = Some(p.1);
            let name = d.crop(name, ink, own_left - level - ink.t * 0.4);
            d.text(&name, p.0 - ink.t * 0.4, p.1 + ink.t * 0.35, ink, 1.);
        }
    }
    d.tag(from, Part::Axis(usize::from(!horizontal)));
    let from = d.o.len();
    // Seen from below, the lowest edge of the floor is that of the back.
    let low = if s.at([0., 0., front]).1 + 0.01 >= s.at([0., 0., back_z]).1 { front } else { back_z };
    let ends = |k: f32| if horizontal { [0., k, low] } else { [k, 0., low] };
    if horizontal && seen_axis(&g.y) {
        let mut last = f32::MIN;
        let mut list: Vec<((f32, f32), &String)> = numbers.iter().map(|x| (s.at(ends(x.0 * high)), &x.1)).collect();
        list.light_sort_by(|a, b| a.0 .0.total_cmp(&b.0 .0));
        for (p, name) in list {
            let half = d.width(name, &up) / 2.;
            if p.0 - half > last {
                d.text(name, p.0, p.1 + up.t * 1.3, &up, 0.5);
                last = p.0 + half + up.t * 0.3;
            }
        }
    } else if !horizontal && seen_axis(&g.x) {
        let ink = &names_ink;
        let (p, q) = (s.at(ends(0.)), s.at(ends(across)));
        let band = ((q.0 - p.0).abs() / if edge { (n - 1) as f32 } else { n as f32 }).max(1e-3);
        let sn = turn.to_radians().sin().abs();
        let need = if turn == 0. { (names_long + ink.t * 0.3).min(ink.t * 9.) } else { (names_long + ink.t * 0.3).min(ink.t * 1.15 / sn.max(0.01)) };
        let every = if lines.is_some() { 1 } else { ((need / band).ceil() as usize).max(1) };
        let at = |i: f32| s.at(ends(along(i * across / if edge { (n - 1) as f32 } else { n as f32 })));
        let mid = |i: usize| if edge { i as f32 } else { i as f32 + 0.5 };
        for i in (0..n).step_by(every) {
            let name = match &lines {
                Some(v) => crop_lines(d, &v[i], ink, band),
                None => d.crop(&names[i], ink, if turn == 0. { band * every as f32 * 0.98 } else { names_long + 0.1 }),
            };
            let p = at(mid(i));
            d.beside(&name, p.0, p.1, ink, turn, false);
        }
        // The groups of the categories, under their names.
        for (k, spans) in levels.iter().enumerate() {
            let under = depth(names_long, ink.t, turn) + more_lines + ink.t * 1.5 * k as f32;
            let mut last = f32::MIN;
            for (from, to, name) in spans {
                let (p, q) = (at(mid(*from)), at(mid(*to)));
                let x = (p.0 + q.0) / 2.;
                let name = d.crop(name, ink, (q.0 - p.0).abs() + band);
                let half = d.width(&name, ink) / 2.;
                if x - half > last {
                    d.text(&name, x, p.1.max(q.1) + under + ink.t, ink, 0.5);
                    last = x + half;
                }
            }
        }
    }
    d.tag(from, Part::Axis(usize::from(horizontal)));
    if !series_names.is_empty() {
        let c = if horizontal { [0., high - back_v] } else { [across - back_c, 0.] };
        let at: Vec<(f32, f32)> = (0..series_names.len()).map(|i| s.at([c[0], c[1], (i as f32 + 0.5) * row])).collect();
        for i in spread(&at.iter().map(|p| p.1).collect::<Vec<_>>(), names_ink.t * 1.05) {
            let (p, name) = (at[i], &series_names[i]);
            let name = d.crop(name, &names_ink, if to_right { beside } else { left } - t * 0.6);
            d.text(&name, p.0 + if to_right { t * 0.5 } else { -t * 0.5 }, p.1 + names_ink.t * 0.6, &names_ink, if to_right { 0. } else { 1. });
        }
    }
}

/// Which of some names, one after another at those heights, are written so that none touches the
/// next: as many as fit, evenly, with the first and the last among them.
fn spread(at: &[f32], least: f32) -> Vec<usize> {
    let [first, .., last] = at else { return (0..at.len()).collect() };
    let most = ((last - first).abs() / least).min(at.len() as f32) as usize + 1;
    let of = |m: usize| (0..m).map(move |k| (k * (at.len() - 1) + (m - 1) / 2) / (m - 1));
    (2..=most.min(at.len())).rev().find(|m| of(*m).zip(of(*m).skip(1)).all(|(a, b)| (at[a] - at[b]).abs() >= least)).map_or(vec![0], |m| of(m).collect())
}

/// A line with depth: a ribbon through its points.
fn ribbon(d: &mut D, s: &Seen, eye: Eye, v: &[Cut], (z0, z1): (f32, f32), color: Color) {
    let mut order: Vec<usize> = (1..v.len()).collect();
    let near = |i: usize| eye.closer(0, (v[i - 1].0 + v[i].0) / 2.);
    order.light_sort_by(|a, b| near(*a).total_cmp(&near(*b)));
    for i in order {
        let (a, b) = (v[i - 1], v[i]);
        let up = [-(b.2 - a.2), b.0 - a.0, 0.];
        let up = if up[1] < 0. { up.map(|v| -v) } else { up };
        let normal = if eye.sees([a.0, a.2, z0], up) { up } else { up.map(|v| -v) };
        let c = shade(color, normal, s.horizontal);
        let p = [[a.0, a.2, z0], [b.0, b.2, z0], [b.0, b.2, z1], [a.0, a.2, z1]].map(|p| s.at(p));
        face(d, p.to_vec(), c);
        // Its edges, for it to be seen also from its side.
        let dark = mix(0, color, 0.6);
        d.line(p[0].0, p[0].1, p[1].0, p[1].1, 0.75, dark);
        d.line(p[3].0, p[3].1, p[2].0, p[2].1, 0.75, dark);
    }
}

fn labels(d: &mut D, g: &Chart, rows: &[Row], (pct, by): (bool, f64), mut tops: Vec<(usize, usize, P)>, seen: &Seen) {
    tops.light_sort_by_key(|x| x.0);
    let mut last = usize::MAX;
    let mut with: Option<(Writer, Inks)> = None;
    let mut taken: Vec<[f32; 4]> = vec![];
    for (nth, i, at) in tops {
        let r = &rows[nth];
        if nth != last {
            let format = Some(g.y.format.as_deref().filter(|_| !pct).unwrap_or("General"));
            with = Some((Writer { by: if pct { 1. } else { by }, ..Writer::new(r.s, format) }, Inks::new(d, r.s, &g.font)));
            last = nth;
        }
        let Some((writer, inks)) = &with else { continue };
        if d.labels == 0 {
            return;
        }
        let v = r.s.values.get(i).copied().flatten();
        let text = writer.text(r.s, i, v, None);
        if text.is_empty() {
            continue;
        }
        let bar = matches!(r.q.kind, Kind::Bars { .. });
        let over = if r.q.kind == Kind::Area || bar && r.q.grouping != Grouping::No { Some(r.s.point_color(i).unwrap_or_else(|| color_of(g, r.s, r.nth))) } else { None };
        let ink = over.map_or_else(|| inks.of(i).clone(), |c| inks.inside(i, c));
        let (w, h) = d.size(&text, &ink);
        let (mut x, mut y) = seen.at(at);
        if over.is_none() {
            // Beyond the end of the bar, or over the line.
            let sign = if v.is_some_and(|v| v < 0.) && bar { -1. } else { 1. };
            if seen.horizontal { x += sign * (w / 2. + ink.t * 0.4) } else { y -= sign * (h / 2. + ink.t * 0.3) }
        }
        let b = [x - w / 2., y - h / 2., x + w / 2., y + h / 2.];
        if taken.iter().rev().take(200).any(|l| b[0] < l[2] && b[2] > l[0] && b[1] < l[3] && b[3] > l[1]) {
            continue;
        }
        taken.push(b);
        d.labels -= 1;
        let from = d.o.len();
        d.block(&text, x, y, &ink, 0.5);
        d.tag(from, Part::Label(nth, i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(kind: Kind, grouping: Grouping, series: Vec<Vec<Option<f64>>>, solid: Solid, (tilt, angle): (f32, f32)) -> Chart {
        let series = series.into_iter().enumerate().map(|(k, values)| Series { name: format!("s{k}"), line: true, values, ..Default::default() }).collect();
        Chart { groups: vec![Group { kind, grouping, series, tilt: Some(tilt), angle, solid: Some(solid), ..Default::default() }], y: Axis { grid: true, ..Default::default() }, x: Axis { grid: true, ..Default::default() }, legend: Some(Pos::Bottom), ..Default::default() }
    }
    fn make(g: &Chart) -> Vec<Command> {
        draw_new(g, 0., 0., 400., 300., &mut Fonts::default())
    }
    /// The faces of that colour, or of a shade of it, with their place.
    fn faces(v: &[Command]) -> Vec<(Vec<(f32, f32)>, Color)> {
        v.iter().filter_map(|c| match c {
            Command::Figure(f) => match f.fill {
                Some(Paint::Solid(c, _)) => Some((f.contours[0].0.clone(), c)),
                _ => None,
            },
            _ => None,
        }).collect()
    }
    const KINDS: [Kind; 4] = [Kind::Bars { horizontal: false }, Kind::Bars { horizontal: true }, Kind::Lines, Kind::Area];

    #[test]
    fn from_every_side_and_inside() {
        let ordinary = || vec![vec![Some(3.), None, Some(-2.), Some(5.)], vec![Some(1.), Some(4.), Some(2.), Some(-1.)], vec![Some(0.); 4]];
        let odd = || vec![vec![Some(1e300), Some(-1e300), Some(1e-300)], vec![Some(f64::MAX), Some(f64::MIN)], vec![Some(f64::NAN), Some(f64::INFINITY)], vec![]];
        for kind in KINDS {
            for grouping in [Grouping::No, Grouping::Yes, Grouping::Pct] {
                for view in [(15., 20.), (0., 0.), (90., 45.), (-90., 180.), (-20., 300.), (30., 130.), (f32::NAN, 90.)] {
                    for (k, (body, _)) in Body::ALL.into_iter().enumerate() {
                        let s = Solid { body, deep: k % 2 == 0, square: k % 3 == 0, perspective: k as u32 * 40, gap_depth: k as u32 * 100, height: (k == 5).then_some(500), depth: [100, 2000, 20][k % 3], ..Default::default() };
                        for v in [ordinary(), odd(), vec![vec![Some(1.)]], vec![vec![]]] {
                            let mut g = chart(kind, grouping, v, s.clone(), view);
                            g.x.reversed = k == 1;
                            g.y.reversed = k == 2;
                            for (p, _) in faces(&make(&g)) {
                                assert!(p.iter().all(|p| (-1. ..=401.).contains(&p.0) && (-1. ..=301.).contains(&p.1)), "{kind:?} {grouping:?} {view:?} {k} {p:?}");
                            }
                        }
                    }
                }
            }
        }
    }
    /// A box from the front shows its front, its side and its top; and what is in front is drawn after.
    #[test]
    fn faces_and_their_order() {
        let one = |body, view| faces(&make(&Chart { legend: None, ..chart(KINDS[0], Grouping::No, vec![vec![Some(4.)]], Solid { body, ..Default::default() }, view) })).len();
        assert_eq!([one(Body::Box, (15., 20.)), one(Body::Box, (0., 0.)), one(Body::Box, (15., 0.))], [3, 1, 2]);
        // Of a pyramid, two of its sides.
        assert_eq!(one(Body::Pyramid, (15., 20.)), 2);
        assert!(one(Body::Cylinder, (15., 20.)) > 8);
        let g = Chart::default();
        let of = |deep: bool, view: (f32, f32), square: bool| {
            let v = faces(&make(&chart(KINDS[0], Grouping::No, vec![vec![Some(4.)], vec![Some(3.)]], Solid { deep, square, ..Default::default() }, view)));
            [0, 1].map(|k| v.iter().position(|f| f.1 == g.palette(k)))
        };
        // The second series is behind the first one; seen from the other side, in front of it.
        let [a, b] = of(true, (15., 20.), false);
        assert!(b < a, "{a:?} {b:?}");
        let [a, b] = of(true, (15., 200.), false);
        assert!(a.is_some() && a < b, "{a:?} {b:?}");
    }
    /// Of the names of the series, the first and the last are always there if two fit.
    #[test]
    fn names_that_do_not_fit_are_spread() {
        assert_eq!(spread(&[0., 10., 20.], 10.), [0, 1, 2]);
        assert_eq!(spread(&[20., 10., 0.], 11.), [0, 2]);
        assert_eq!(spread(&[0., 10., 20., 30., 40., 50., 60.], 20.), [0, 2, 4, 6]);
        assert_eq!((spread(&[0., 1., 2.], 5.), spread(&[3.], 5.), spread(&[], 5.)), (vec![0], vec![0], vec![]));
        assert_eq!(spread(&[f32::NAN; 3], 5.), [0]);
        let mut fewer = false;
        for kind in [Kind::Lines, KINDS[0], Kind::Area] {
            for h in (120..600).step_by(20) {
                let g = Chart { legend: None, ..chart(kind, Grouping::No, vec![vec![Some(3.), Some(4.)]; 7], Solid { deep: true, ..Default::default() }, (15., 20.)) };
                let v = draw_new(&g, 0., 0., 1.4 * h as f32, h as f32, &mut Fonts::default());
                let said: Vec<String> = v.iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).filter(|t| t.starts_with('s')).collect();
                assert!(said.first().is_some_and(|t| t == "s0") && said.last().is_some_and(|t| t == "s6"), "{kind:?} {h}: {said:?}");
                fewer |= said.len() < 7;
            }
        }
        assert!(fewer);
    }
    #[test]
    fn many_points_and_series() {
        for kind in KINDS {
            for (series, points) in [(200, 3_000), (1, 60_000), (3, 5_000)] {
                for body in [Body::Box, Body::Cylinder] {
                    let v = (0..series).map(|k| (0..points).map(|i| Some(((i * 7 + k) % 100) as f64)).collect()).collect();
                    let g = chart(kind, Grouping::No, v, Solid { body, deep: true, ..Default::default() }, (15., 20.));
                    let t = testdir::CpuTimer::start();
                    let n = make(&g).len();
                    assert!(n < MAX_FACES * 3 / 2, "{kind:?} {series} {points}: {n}");
                    assert!(t.elapsed().as_millis() < 1_500, "{kind:?} {series} {points}: {:?}", t.elapsed());
                }
            }
        }
    }
    /// With its table of data it goes on being drawn flat, and the names go where they are.
    #[test]
    fn what_is_written() {
        let said = |g: &Chart| make(g).iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).collect::<Vec<_>>();
        let mut g = chart(KINDS[0], Grouping::No, vec![vec![Some(4.), Some(2.)], vec![Some(3.), Some(1.)]], Solid { deep: true, ..Default::default() }, (15., 20.));
        g.groups[0].series[0].categories = vec!["ene".into(), "feb".into()];
        g.groups[0].series[0].labels.value = true;
        g.groups[0].series[0].labels.series = true;
        let v = said(&g);
        for x in ["ene", "feb", "0", "4", "s0", "s1", "s0; 4", "s0; 2"] {
            assert!(v.iter().any(|t| t == x), "{x}: {v:?}");
        }
        g.table = Some(Default::default());
        assert!(of(&g).is_none() && said(&g).iter().any(|t| t == "ene"));
    }
}
