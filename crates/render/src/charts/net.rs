//! Radar charts: a net with an axis for each category.
use super::*;
use std::f32::consts::{PI, TAU};

pub(super) fn draw(d: &mut D, g: &Chart, a: Area) {
    let (across, up) = (d.ink(&g.x.font, &g.font, 1., false), d.ink(&g.y.font, &g.font, 1., false));
    let t = across.t;
    let n = g.groups.iter().map(num_cats).max().unwrap_or(0).min(360);
    if n == 0 {
        return;
    }
    let all = || g.groups.iter().filter(|q| matches!(q.kind, Kind::Radar { .. })).flat_map(|q| q.series.iter());
    let (mn, mx) = all().flat_map(|s| s.values.iter().flatten()).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
    let names = categories(g, n);
    let wide = names.iter().take(200).map(|s| d.width(s, &across)).fold(0., f32::max).min(a.w * 0.22);
    let r = (a.h / 2. - t * 1.6).min(a.w / 2. - wide - t * 0.6);
    if r < t {
        return;
    }
    let s = Scale::new(&g.y, mn, mx, (r / (up.t * 1.8)).clamp(2., 10.) as f64);
    let (cx, cy) = (a.x + a.w / 2., a.y + a.h / 2.);
    let turn = if g.groups.iter().any(|q| q.counterclockwise) { -1. } else { 1. };
    let at = |i: usize, k: f32| {
        let w = turn * i as f32 / n as f32 * TAU - PI / 2.;
        (cx + r * k * w.cos(), cy + r * k * w.sin())
    };
    let marks = s.marks();
    let color = g.y.grid_color.unwrap_or(GRID_COLOR);
    let from = d.o.len();
    if g.y.grid {
        for v in &marks {
            let k = s.at(*v);
            d.path(vec![((0..n).map(|i| at(i, k)).collect(), true)], 1., color, Dash::Solid);
        }
    }
    d.tag(from, Part::Grid(1));
    let from = d.o.len();
    let every = (n as f32 * t * 1.2 / (TAU * r)).ceil().max(1.) as usize;
    for (i, name) in names.iter().enumerate() {
        let p = at(i, 1.);
        d.line(cx, cy, p.0, p.1, 1., color);
        if i % every == 0 && !g.x.hidden && g.x.ticks != Ticks::None {
            let q = at(i, 1. + t * 0.7 / r);
            let side = (0.5 - (q.0 - cx) / r * 0.6).clamp(0., 1.);
            let name = d.crop(name, &across, wide);
            d.text(&name, q.0, q.1 + t * 0.35, &across, side);
        }
    }
    d.tag(from, Part::Axis(0));
    let from = d.o.len();
    if !g.y.hidden && g.y.ticks != Ticks::None {
        for (v, text) in marks.iter().zip(s.texts(g.y.format.as_deref(), false, 1.)) {
            d.text(&text, cx - up.t * 0.4, cy - r * s.at(*v) + up.t * 0.35, &up, 1.);
        }
    }
    d.tag(from, Part::Axis(1));
    let mut i = 0;
    for q in g.groups.iter().filter(|q| matches!(q.kind, Kind::Radar { .. })) {
        let filled = q.kind == Kind::Radar { filled: true };
        for x in &q.series {
            let c = color_of(g, x, i);
            let nth = i;
            i += 1;
            let value = |i: usize| x.values.get(i).copied().flatten();
            let points: Vec<Option<(f32, f32)>> = (0..n).map(|i| value(i).or((g.blanks == Blanks::Zero || filled).then_some(0.)).map(|v| at(i, s.at(v)))).collect();
            let from = d.o.len();
            if filled {
                let c = vec![(points.iter().flatten().copied().collect(), true)];
                let stroke = Some(crate::Stroke { thickness: 1.5, color: color_of(g, x, i - 1), alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() });
                d.o.push(Command::Figure(Box::new(crate::Figure { contours: c, fill: Some(Paint::Solid(color_of(g, x, i - 1), 0.55)), stroke })));
            } else if x.line {
                // Closed if no point is missing.
                let runs = if points.iter().all(Option::is_some) || g.blanks == Blanks::Span {
                    vec![(points.iter().flatten().copied().collect(), true)]
                } else {
                    let mut v: Vec<(Vec<(f32, f32)>, bool)> = vec![];
                    let first = points.iter().position(Option::is_none).unwrap_or(0);
                    let mut run = vec![];
                    for k in 1..=n {
                        match points[(first + k) % n] {
                            Some(p) => run.push(p),
                            None => v.push((std::mem::take(&mut run), false)),
                        }
                    }
                    v
                };
                let w = d.stroke_of(x);
                d.path(runs, w, c, if x.dashed { Dash::Dashed } else { Dash::Solid });
            }
            d.tag(from, Part::Series(nth));
            if !filled {
                d.dots(nth, points.iter().enumerate().filter_map(|(i, p)| Some((i, (*p)?))));
            }
            let inks = Inks::new(d, x, &g.font);
            let writer = (x.labels.any() || !x.point_labels.is_empty()).then(|| Writer::new(x, g.y.format.as_deref()));
            for (i, p) in points.iter().enumerate() {
                let Some(p) = p else { continue };
                let from = d.o.len();
                if !filled {
                    d.mark((x, nth), q.markers, i, *p, c);
                    d.tag(from, Part::Series(nth));
                }
                let from = d.o.len();
                if let Some(w) = &writer {
                    let ink = inks.of(i);
                    d.block(&w.text(x, i, value(i), None), p.0, p.1 - ink.t * 0.85, ink, 0.5);
                    d.tag(from, Part::Label(nth, i));
                }
            }
        }
    }
}
