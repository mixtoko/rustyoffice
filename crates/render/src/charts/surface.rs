//! Surfaces: a sheet over the points, seen from the side or from above, coloured by its height.
use super::*;

/// The most squares drawn each way: nobody could see more of them.
const MOST: usize = 90;
/// And the most pieces in which their bands cut them: with more, there are fewer squares.
const MAX_PIECES: usize = 40_000;

/// The surface of a chart, if it is one.
pub(super) fn of(g: &Chart) -> Option<&Group> {
    g.groups.iter().find(|q| matches!(q.kind, Kind::Surface { .. }))
}
fn scale(g: &Chart, q: &Group) -> Scale {
    let (a, b) = q.series.iter().flat_map(|s| s.values.iter().flatten()).filter(|v| v.is_finite()).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
    Scale::new(&g.y, a, b, 5.)
}
fn color(g: &Chart, q: &Group, band: usize) -> Color {
    q.bands.iter().find(|b| b.0 == band).map_or_else(|| g.palette(band), |b| b.1)
}
/// The bands, from the highest one, as Excel lists them.
pub(super) fn entries<'a>(g: &Chart, q: &Group) -> Vec<(String, Sample<'a>)> {
    let s = scale(g, q);
    let texts = s.texts(g.y.format.as_deref(), false, g.y.units.as_ref().map_or(1., |u| u.by));
    texts.windows(2).enumerate().take(60).map(|(i, w)| (format!("{}-{}", w[0], w[1]), Sample::Box(color(g, q, i)))).rev().collect()
}

/// From a place in the box, each one between 0 and 1, to the paper.
struct Seen {
    turn: (f32, f32),
    tilt: (f32, f32),
    /// Its corner and how much each unit measures.
    at: (f32, f32),
    by: (f32, f32),
}
impl Seen {
    /// Across, up and towards the back; what comes out goes down.
    fn flat(&self, [x, y, z]: [f32; 3]) -> (f32, f32) {
        let (x, y, z) = (x - 0.5, (y - 0.5) * 0.6, z - 0.5);
        let back = z * self.turn.1 - x * self.turn.0;
        (x * self.turn.1 + z * self.turn.0, -(y * self.tilt.1 + back * self.tilt.0))
    }
    fn at(&self, p: [f32; 3]) -> (f32, f32) {
        let (x, y) = self.flat(p);
        (self.at.0 + x * self.by.0, self.at.1 + y * self.by.1)
    }
}

pub(super) fn draw(d: &mut D, g: &Chart, q: &Group, a: Area) {
    let (across, up) = (d.ink(&g.x.font, &g.font, 1., false), d.ink(&g.y.font, &g.font, 1., false));
    let (t, n, deep) = (across.t, num_cats(q), q.series.len());
    if n == 0 || deep == 0 {
        return;
    }
    let s = scale(g, q);
    let (marks, texts) = (s.marks(), s.texts(g.y.format.as_deref(), false, g.y.units.as_ref().map_or(1., |u| u.by)));
    let heights: Vec<f32> = marks.iter().map(|v| s.at(*v)).collect();
    let tilt = q.tilt.unwrap_or(15.).clamp(0., 90.);
    let above = tilt > 80.;
    let mut seen = Seen { turn: q.angle.to_radians().sin_cos(), tilt: tilt.to_radians().sin_cos(), at: (0., 0.), by: (1., 1.) };
    // The sides that are at the back: the numbers go on them.
    let right_back = seen.turn.0 < -1e-4;
    let far = if seen.turn.1 >= 0. { 1. } else { 0. };
    let (back, front) = if right_back { (1., 0.) } else { (0., 1.) };
    let to_right = (front - back) * seen.turn.1 >= -1e-4;

    // Room for what is written around.
    let (names, rows) = (categories(g, n), q.series.iter().enumerate().map(|(i, s)| if s.name.is_empty() { format!("Serie {}", i + 1) } else { s.name.chars().take(60).collect() }).collect::<Vec<String>>());
    let (shown_x, shown_y) = (!g.x.hidden && g.x.ticks != Ticks::None, !above && !g.y.hidden && g.y.ticks != Ticks::None);
    let wide = |d: &mut D, v: &[String], ink: &Ink| v.iter().take(200).map(|s| d.width(s, ink)).fold(0., f32::max);
    let numbers = if shown_y { wide(d, &texts, &up) + t * 0.8 } else { t };
    let sides = wide(d, &rows, &across).min(a.w * 0.2) + t * 0.8;
    let title = |d: &mut D, x: &Axis| x.title.clone().map(|s| (d.ink(&x.title_font, &g.font, 1., true), s));
    let (title_x, title_y) = (title(d, &g.x), title(d, &g.y).filter(|_| !above));
    let mut m = Area { x: a.x + if to_right { numbers } else { numbers.max(sides) }, y: a.y + t * 0.6, w: 0., h: 0. };
    if let Some((ink, s)) = &title_y {
        let s = d.crop(s, ink, a.h);
        d.title_up(Which::Y, &s, a.x + ink.t, a.y + a.h / 2., ink);
        m.x += ink.t * 1.6;
    }
    m.w = a.x + a.w - m.x - sides;
    m.h = a.y + a.h - m.y - if shown_x { t * 1.8 } else { t * 0.4 };
    if let Some((ink, s)) = &title_x {
        let s = d.crop(s, ink, a.w);
        d.title(Which::X, &s, m.x + m.w / 2., a.y + a.h - ink.t * 0.3, ink);
        m.h -= ink.t * 1.5;
    }
    if m.w < t || m.h < t {
        return;
    }
    let corners = (0..8).map(|i| seen.flat([(i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32]));
    let (x0, x1, y0, y1) = corners.fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |b, p| (b.0.min(p.0), b.1.max(p.0), b.2.min(p.1), b.3.max(p.1)));
    seen.by = (m.w / (x1 - x0).max(0.01), m.h / (y1 - y0).max(0.01));
    seen.at = (m.x - x0 * seen.by.0, m.y - y0 * seen.by.1);

    // The walls at the back, with a line for each number.
    let grid = g.y.grid_color.unwrap_or(GRID_COLOR);
    if let AxisLine::Color(color) = g.wall.fill {
        for w in [[[0., 0., far], [1., 0., far], [1., 1., far], [0., 1., far]], [[back, 0., 0.], [back, 0., 1.], [back, 1., 1.], [back, 1., 0.]]] {
            d.o.push(Command::Polygon { points: w.map(|p| seen.at(p)).to_vec(), color });
        }
    }
    let from = d.o.len();
    if !above {
        for h in heights.iter().filter(|_| g.y.grid) {
            d.path(vec![(vec![seen.at([front, *h, far]), seen.at([back, *h, far]), seen.at([back, *h, 1. - far])], false)], 1., grid, Dash::Solid);
        }
        let floor = [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]].map(|p| seen.at(p)).to_vec();
        d.path(vec![(floor, true)], 1., GRID_COLOR, Dash::Solid);
    }
    d.tag(from, Part::Grid(1));
    d.region(Part::Wall, [m.x, m.y, m.w, m.h]);

    // The sheet, from the back to the front.
    let along = |i: usize, n: usize| if n > 1 { i as f32 / (n - 1) as f32 } else { 0.5 };
    let across_at = |i: usize| if g.x.reversed { 1. - along(i, n) } else { along(i, n) };
    let height = |r: usize, c: usize| s.at(q.series[r].values.get(c).copied().flatten().unwrap_or(0.)).clamp(0., 1.);
    let wire = q.kind == Kind::Surface { wire: true };
    let corners = |r: usize, c: usize| [(r, c), (r, c + 1), (r + 1, c + 1), (r + 1, c)];
    let mut most = MOST;
    let (columns, lines) = loop {
        let (columns, lines) = (places(n, most), places(deep, most));
        let pieces = |r: usize, c: usize| {
            let (low, high) = corners(r, c).iter().map(|(r, c)| height(lines[*r], columns[*c])).fold((f32::MAX, f32::MIN), |b, h| (b.0.min(h), b.1.max(h)));
            ((high - low) * heights.len() as f32 * 4.) as usize + 2
        };
        let all: usize = (1..lines.len()).flat_map(|r| (1..columns.len()).map(move |c| (r - 1, c - 1))).map(|(r, c)| pieces(r, c)).sum();
        if all <= MAX_PIECES || most <= 10 {
            break (columns, lines);
        }
        most /= 2;
    };
    let mut cells: Vec<(f32, usize, usize)> = vec![];
    for r in 0..lines.len().saturating_sub(1) {
        for c in 0..columns.len().saturating_sub(1) {
            let (x, z) = (across_at(columns[c]), along(lines[r], deep));
            cells.push((z * seen.turn.1 - x * seen.turn.0, r, c));
        }
    }
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, r, c) in cells {
        let p = corners(r, c).map(|(r, c)| {
            let (r, c) = (lines[r], columns[c]);
            [across_at(c), height(r, c), along(r, deep)]
        });
        let center = [0, 1, 2].map(|k| p.iter().map(|p| p[k]).sum::<f32>() / 4.);
        let edge: Vec<(f32, f32)> = p.map(|p| seen.at(p)).to_vec();
        let (low, high) = p.iter().fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p[1]), b.1.max(p[1])));
        for (band, h) in heights.windows(2).enumerate() {
            let (from, to) = (h[0].min(h[1]), h[0].max(h[1]));
            if high < from || low > to || high == from && low < from {
                continue;
            }
            let color = color(g, q, band);
            let piece = |points: Vec<(f32, f32)>| {
                // Its own border hides the join with the next one.
                let stroke = Some(crate::Stroke { thickness: 0.6, color, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() });
                Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(color, 1.)), stroke }))
            };
            if !wire && from <= low && high <= to {
                d.o.push(piece(edge.clone()));
                break;
            }
            // Four triangles with the middle: the same from any side.
            for i in (0..4).filter(|_| !wire) {
                let v = between(&[p[i], p[(i + 1) % 4], center], from, to);
                if v.len() > 2 {
                    d.o.push(piece(v.into_iter().map(|p| seen.at(p)).collect()));
                }
            }
            if wire {
                // The part of each side that is in this band.
                for i in 0..4 {
                    let v = between(&[p[i], p[(i + 1) % 4]], from, to);
                    if v.len() > 1 {
                        let (a, b) = (seen.at(v[0]), seen.at(v[1]));
                        d.line(a.0, a.1, b.0, b.1, 1.2, color);
                    }
                }
            }
        }
        if !wire && !above {
            d.path(vec![(edge, true)], 0.5, 0x595959, Dash::Solid);
        }
    }

    // What is written: the numbers at the back, the names at the front.
    let from = d.o.len();
    if shown_y {
        let (p, q) = (seen.at([back, 0., 1. - far]).0, seen.at([front, 0., far]).0);
        let (x, z) = if p <= q { (back, 1. - far) } else { (front, far) };
        let mut last = f32::MAX;
        for (h, text) in heights.iter().zip(&texts) {
            let p = seen.at([x, *h, z]);
            if last - p.1 > up.t {
                d.text(text, p.0 - up.t * 0.5, p.1 + up.t * 0.35, &up, 1.);
                last = p.1;
            }
        }
    }
    d.tag(from, Part::Axis(1));
    let from = d.o.len();
    if shown_x {
        let (a, b) = (seen.at([0., 0., 1. - far]), seen.at([1., 0., 1. - far]));
        let room = ((b.0 - a.0).abs() / (n - 1).max(1) as f32).max(0.01);
        let every = ((wide(d, &names, &across).min(m.w / 3.) + t * 0.6) / room).ceil().max(1.) as usize;
        for (i, name) in names.iter().enumerate().step_by(every) {
            let p = seen.at([across_at(i), 0., 1. - far]);
            let name = d.crop(name, &across, (room * every as f32).max(t * 2.).min(m.w / 2.));
            d.text(&name, p.0, p.1 + t * 1.3, &across, 0.5);
        }
        let (a, b) = (seen.at([front, 0., 0.]), seen.at([front, 0., 1.]));
        let room = ((b.1 - a.1).abs().max((b.0 - a.0).abs() * 0.4) / (deep - 1).max(1) as f32).max(0.01);
        let every = (t * 1.2 / room).ceil().max(1.) as usize;
        for (i, name) in rows.iter().enumerate().step_by(every) {
            let p = seen.at([front, 0., along(i, deep)]);
            let name = d.crop(name, &across, sides - t * 0.6);
            d.text(&name, p.0 + if to_right { t * 0.5 } else { -t * 0.5 }, p.1 + t * 0.35, &across, if to_right { 0. } else { 1. });
        }
    }
    d.tag(from, Part::Axis(0));
}
/// Which of `n` points are drawn, the first and the last one among them, for `most` squares.
fn places(n: usize, most: usize) -> Vec<usize> {
    if n <= most + 1 {
        return (0..n).collect();
    }
    (0..=most).map(|i| i * (n - 1) / most).collect()
}
/// The part of a flat shape, or of a line, between two heights.
fn between(v: &[[f32; 3]], from: f32, to: f32) -> Vec<[f32; 3]> {
    let cut = |v: &[[f32; 3]], at: f32, over: bool| {
        let inside = |p: &[f32; 3]| if over { p[1] >= at } else { p[1] <= at };
        let mut o: Vec<[f32; 3]> = vec![];
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            if inside(&a) {
                o.push(a);
            }
            if inside(&a) != inside(&b) && (v.len() > 2 || i == 0) {
                let k = (at - a[1]) / (b[1] - a[1]);
                o.push([a[0] + (b[0] - a[0]) * k, at, a[2] + (b[2] - a[2]) * k]);
            }
        }
        o
    };
    let v = cut(v, from, true);
    if v.is_empty() { v } else { cut(&v, to, false) }
}
