//! Drawing charts from their stored data.
use crate::{Face, Color, Fonts, Command, Dash};
use ooxml::format::Format;
use ooxml::chart::{Grouping, Chart, Group, Pos, Series, Kind};
use ooxml::theme::{mix, tint};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

const GRAY: Color = 0x595959;
const GRID_COLOR: Color = 0xD9D9D9;

struct D<'a> {
    o: Vec<Command>,
    f: &'a mut Fonts,
    c: Arc<Face>,
    n: Arc<Face>,
    /// Normal text size.
    t: f32,
}
#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl D<'_> {
    fn width(&mut self, s: &str, t: f32) -> f32 {
        let c = self.c.clone();
        self.f.width(&c, s) * t
    }
    /// `anchor`: 0 left, 0.5 centre, 1 right.
    fn text(&mut self, s: &str, x: f32, y: f32, t: f32, anchor: f32, color: Color, bold: bool) {
        let c = if bold { self.n.clone() } else { self.c.clone() };
        let shape = self.f.shape_text(&c, s);
        let x = x - shape.width * t * anchor;
        self.o.push(Command::Text { x, y, size: t, color, shape, rotation: 0. });
    }
    fn vertical(&mut self, s: &str, x: f32, y: f32, t: f32) {
        let shape = self.f.shape_text(&self.c.clone(), s);
        let y = y + shape.width * t / 2.;
        self.o.push(Command::Text { x, y, size: t, color: GRAY, shape, rotation: 90. });
    }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, g: f32, color: Color) {
        self.o.push(Command::Line { x0, y0, x1, y1, thickness: g, color, dash: Dash::Solid });
    }
    fn crop(&mut self, s: &str, t: f32, max: f32) -> String {
        if self.width(s, t) <= max {
            return s.into();
        }
        let mut v: Vec<char> = s.chars().take(200).collect();
        while v.len() > 1 {
            v.pop();
            let p: String = v.iter().collect::<String>() + "…";
            if self.width(&p, t) <= max {
                return p;
            }
        }
        String::new()
    }
}

fn color(g: &Chart, s: &Series, i: usize) -> Color {
    s.color.unwrap_or_else(|| palette_color(g, i))
}
fn palette_color(g: &Chart, i: usize) -> Color {
    let n = g.colors.len().max(1);
    let c = g.colors.get(i % n).copied().unwrap_or(0x4472C4);
    match i / n % 3 {
        0 => c,
        1 => tint(c, -0.4),
        _ => tint(c, 0.4),
    }
}

/// Round bounds and step for an axis.
pub fn scale(min: f64, max: f64, fixed: (Option<f64>, Option<f64>), marks: f64) -> (f64, f64, f64) {
    let (mut a, mut b) = (min, max);
    if !(a.is_finite() && b.is_finite()) || a > b {
        (a, b) = (0., 1.);
    }
    // The axis starts at zero unless the data is very concentrated.
    if a > 0. && (b - a) > b * 0.16667 {
        a = 0.;
    }
    if b < 0. && (b - a) > -a * 0.16667 {
        b = 0.;
    }
    a = fixed.0.unwrap_or(a);
    b = fixed.1.unwrap_or(b);
    if b <= a {
        b = a + if a == 0. { 1. } else { a.abs() };
    }
    let raw = (b - a) / marks.max(1.);
    let p = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.].into_iter().map(|k| k * p).find(|k| *k >= raw * 0.999).unwrap_or(p * 10.);
    let a2 = if fixed.0.is_some() { a } else { (a / step).floor() * step };
    let b2 = if fixed.1.is_some() {
        b
    } else {
        let t = (b / step).ceil() * step;
        if t - b < step * 0.05 && b != 0. { t + step } else { t }
    };
    (a2, b2, step)
}

fn num_cats(g: &Group) -> usize {
    g.series.iter().map(|s| s.values.len().max(s.categories.len())).max().unwrap_or(0)
}

/// Start and end values of each point, already stacked.
fn stack_up(g: &Group, n: usize) -> Vec<Vec<Option<(f64, f64)>>> {
    let tot: Vec<f64> = (0..n)
        .map(|i| g.series.iter().filter_map(|s| s.values.get(i).copied().flatten()).map(f64::abs).sum())
        .collect();
    let (mut pos, mut neg) = (vec![0f64; n], vec![0f64; n]);
    g.series
        .iter()
        .map(|s| {
            (0..n)
                .map(|i| {
                    let mut v = s.values.get(i).copied().flatten()?;
                    if g.grouping == Grouping::No {
                        return Some((0., v));
                    }
                    if g.grouping == Grouping::Pct {
                        v = if tot[i] > 0. { v / tot[i] } else { 0. };
                    }
                    let b = if v >= 0. || g.kind == Kind::Area { &mut pos[i] } else { &mut neg[i] };
                    let a = *b;
                    *b += v;
                    Some((a, *b))
                })
                .collect()
        })
        .collect()
}

pub fn draw(g: &Chart, x: f32, y: f32, w: f32, h: f32, f: &mut Fonts) -> Vec<Command> {
    let mut o = draw_gray(g, x, y, w, h, f);
    if let Some(c) = g.text {
        for q in &mut o {
            if let Command::Text { color, .. } = q {
                if *color == GRAY {
                    *color = c;
                }
            }
        }
    }
    o
}
fn draw_gray(g: &Chart, x: f32, y: f32, w: f32, h: f32, f: &mut Fonts) -> Vec<Command> {
    let (c, n) = (f.find("Carlito", false, false), f.find("Carlito", true, false));
    let t = (w.min(h) / 22.).clamp(7., 12.);
    let mut d = D { o: vec![], f, c, n, t };
    d.o.push(Command::Clip { x, y, w: w + 1., h: h + 1. });
    if !g.transparent {
        d.o.push(Command::Rect { x, y, w, h, color: 0xFFFFFF });
    }
    if !g.transparent {
        d.o.extend(crate::frame(x, y, w, h, 1., GRID_COLOR));
    }
    let m = t * 0.8;
    let mut a = Area { x: x + m, y: y + m, w: w - 2. * m, h: h - 2. * m };
    let single = !g.no_title && g.groups.len() == 1 && g.groups[0].series.len() == 1;
    let title = g.title.clone().or_else(|| single.then(|| g.groups[0].series[0].name.clone())).filter(|t| !t.is_empty());
    if let Some(s) = title {
        let tt = t * 1.4;
        for l in s.lines().take(3) {
            let l = d.crop(l, tt, a.w);
            d.text(&l, a.x + a.w / 2., a.y + tt, tt, 0.5, GRAY, false);
            a.y += tt * 1.3;
            a.h -= tt * 1.3;
        }
        a.y += t * 0.4;
        a.h -= t * 0.4;
    }
    let circular = g.groups.iter().find(|q| matches!(q.kind, Kind::Circular { .. }));
    if let Some(p) = g.legend {
        let mut e: Vec<(String, Color)> = vec![];
        if let Some(q) = circular {
            if let Some(s) = q.series.first() {
                for i in 0..num_cats(q).min(60) {
                    let c = s.point_colors.iter().find(|k| k.0 == i).map_or_else(|| palette_color(g, i), |k| k.1);
                    e.push((s.categories.get(i).cloned().unwrap_or_else(|| (i + 1).to_string()), c));
                }
            }
        } else {
            for (i, s) in g.groups.iter().flat_map(|q| &q.series).enumerate().take(60) {
                let label = if s.name.is_empty() { format!("Serie {}", i + 1) } else { s.name.clone() };
                e.push((label, color(g, s, i)));
            }
        }
        legend(&mut d, &mut a, p, &e);
    }
    if a.w > t * 3. && a.h > t * 3. {
        match circular {
            Some(q) => pastel(&mut d, g, q, a),
            None => axes(&mut d, g, a),
        }
    }
    d.o.push(Command::EndClip);
    d.o
}

fn legend(d: &mut D, a: &mut Area, p: Pos, e: &[(String, Color)]) {
    let t = d.t;
    let side = matches!(p, Pos::Right | Pos::Left);
    let max = if side { a.w * 0.33 } else { a.w };
    let e: Vec<(String, Color, f32)> = e
        .iter()
        .map(|(s, c)| {
            let s = d.crop(s, t, max - t * 1.6);
            let an = d.width(&s, t) + t * 2.2;
            (s, *c, an)
        })
        .collect();
    let sample = |d: &mut D, x: f32, y: f32, s: &str, c: Color| {
        d.o.push(Command::Rect { x, y: y - t * 0.6, w: t * 0.6, h: t * 0.6, color: c });
        d.text(s, x + t, y, t, 0., GRAY, false);
    };
    if side {
        let an = e.iter().map(|x| x.2).fold(0., f32::max);
        let height = t * 1.5;
        let fit = ((a.h / height) as usize).max(1);
        let x = if p == Pos::Right { a.x + a.w - an + t } else { a.x };
        let mut y = a.y + (a.h - e.len().min(fit) as f32 * height) / 2. + t;
        for (s, c, _) in e.iter().take(fit) {
            sample(d, x, y, s, *c);
            y += height;
        }
        a.w -= an;
        if p == Pos::Left {
            a.x += an;
        }
    } else {
        let mut rows: Vec<Vec<&(String, Color, f32)>> = vec![vec![]];
        let mut x = 0.;
        for k in &e {
            if x + k.2 > a.w && x > 0. {
                rows.push(vec![]);
                x = 0.;
            }
            x += k.2;
            rows.last_mut().unwrap().push(k);
        }
        rows.truncate(((a.h * 0.3 / (t * 1.5)) as usize).max(1));
        let height = rows.len() as f32 * t * 1.5 + t * 0.3;
        let mut y = if p == Pos::Bottom { a.y + a.h - height + t * 1.3 } else { a.y + t };
        for f in rows {
            let mut x = a.x + (a.w - f.iter().map(|k| k.2).sum::<f32>()) / 2.;
            for k in f {
                sample(d, x, y, &k.0, k.1);
                x += k.2;
            }
            y += t * 1.5;
        }
        a.h -= height;
        if p == Pos::Top {
            a.y += height;
        }
    }
}

/// Angles (in turns) of each slice; they add up to 1.
pub fn pie_slices(s: &Series) -> Vec<f64> {
    let v: Vec<f64> = s.values.iter().map(|v| v.unwrap_or(0.).abs()).collect();
    let tot: f64 = v.iter().sum();
    if tot > 0. { v.iter().map(|x| x / tot).collect() } else { vec![] }
}

fn pastel(d: &mut D, g: &Chart, q: &Group, a: Area) {
    let Some(s) = q.series.first() else { return };
    let stub = q.kind == Kind::Circular { stub: true };
    let r = a.w.min(a.h) / 2. * 0.92;
    let (cx, cy) = (a.x + a.w / 2., a.y + a.h / 2.);
    let ri = if stub { r * 0.55 } else { 0. };
    let mut begin = -PI / 2.;
    for (i, k) in pie_slices(s).into_iter().enumerate() {
        let angle = k as f32 * TAU;
        if angle <= 0. {
            continue;
        }
        let end = begin + angle;
        let n = ((angle * r / 4.).ceil() as usize).clamp(2, 200);
        let point = |t: f32, r: f32| (cx + r * t.cos(), cy + r * t.sin());
        let mut p: Vec<_> = (0..=n).map(|j| point(begin + angle * j as f32 / n as f32, r)).collect();
        if stub {
            p.extend((0..=n).rev().map(|j| point(begin + angle * j as f32 / n as f32, ri)));
        } else {
            p.push((cx, cy));
        }
        let c = s.point_colors.iter().find(|x| x.0 == i).map_or_else(|| palette_color(g, i), |x| x.1);
        d.o.push(Command::Polygon { points: p, color: c });
        let (b1, b2) = (point(begin, r), point(begin, ri));
        d.line(b2.0, b2.1, b1.0, b1.1, 1., 0xFFFFFF);
        if s.labels && k > 0.03 {
            let m = point(begin + angle / 2., if stub { (r + ri) / 2. } else { r * 0.68 });
            d.text(&format!("{:.0} %", k * 100.), m.0, m.1 + d.t * 0.35, d.t, 0.5, contrast(c), true);
        }
        begin = end;
    }
}

pub fn contrast(c: Color) -> Color {
    let l = (c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114;
    if l > 150_000 { 0x262626 } else { 0xFFFFFF }
}

fn axes(d: &mut D, g: &Chart, mut a: Area) {
    let t = d.t;
    if g.groups.is_empty() {
        d.text("Gráfico no compatible", a.x + a.w / 2., a.y + a.h / 2., t, 0.5, GRAY, false);
        return;
    }
    let horizontal = g.groups.iter().any(|q| q.kind == Kind::Bars { horizontal: true });
    let dispersion = g.groups.iter().all(|q| q.kind == Kind::Dispersion);
    let n = g.groups.iter().map(num_cats).max().unwrap_or(0).max(1);
    let data: Vec<_> = g.groups.iter().map(|q| stack_up(q, n)).collect();
    let (mut mn, mut mx) = (f64::MAX, f64::MIN);
    for (q, v) in g.groups.iter().zip(&data) {
        for p in v.iter().flatten().flatten() {
            mn = mn.min(p.1);
            mx = mx.max(p.1);
        }
        if !matches!(q.kind, Kind::Lines | Kind::Dispersion) {
            mn = mn.min(0.);
            mx = mx.max(0.);
        }
    }
    let pct = g.groups.iter().any(|q| q.grouping == Grouping::Pct);
    let len = if horizontal { a.w } else { a.h };
    let marks = (len / (t * if horizontal { 5. } else { 2.6 })).clamp(2., 10.) as f64;
    let fixed = if pct { (g.min.or((mn >= 0.).then_some(0.)), g.max.or(Some(1.))) } else { (g.min, g.max) };
    let (v0, v1, step) = scale(mn, mx, fixed, marks);
    let fmt = match &g.val_format {
        Some(c) if !c.eq_ignore_ascii_case("general") => Format::parse(c),
        _ if pct => Format::parse("0%"),
        _ => Format::parse("General"),
    };
    let num_ticks = (((v1 - v0) / step + 1e-6).floor() as usize).min(100);
    let mark = |i: usize| v0 + step * i as f64;
    let label_texts: Vec<String> = (0..=num_ticks)
        .map(|i| {
            let v = mark(i);
            fmt.number(if v.abs() < step * 1e-9 { 0. } else { v }, false).text.trim().to_string()
        })
        .collect();
    if let Some(s) = &g.cat_title {
        let s = d.crop(s, t, if horizontal { a.h } else { a.w });
        if horizontal {
            d.vertical(&s, a.x + t, a.y + a.h / 2., t);
            a.x += t * 1.6;
            a.w -= t * 1.6;
        } else {
            d.text(&s, a.x + a.w / 2., a.y + a.h - t * 0.2, t, 0.5, GRAY, false);
            a.h -= t * 1.6;
        }
    }
    if let Some(s) = &g.val_title {
        let s = d.crop(s, t, if horizontal { a.w } else { a.h });
        if horizontal {
            d.text(&s, a.x + a.w / 2., a.y + a.h - t * 0.2, t, 0.5, GRAY, false);
            a.h -= t * 1.6;
        } else {
            d.vertical(&s, a.x + t, a.y + a.h / 2., t);
            a.x += t * 1.6;
            a.w -= t * 1.6;
        }
    }
    let cats: Vec<String> = (0..n)
        .map(|i| {
            g.groups
                .iter()
                .flat_map(|q| &q.series)
                .find_map(|s| s.categories.get(i).filter(|c| !c.is_empty()).cloned())
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    let (mut x0v, mut x1v, mut xstep) = (0., 1., 1.);
    if dispersion {
        let xs = || g.groups.iter().flat_map(|q| &q.series).flat_map(|s| {
            (0..s.values.len()).map(|i| s.xs.get(i).copied().unwrap_or(i as f64 + 1.))
        });
        let (p, q) = xs().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        (x0v, x1v, xstep) = scale(p, q, (None, None), (a.w / (t * 5.)).clamp(2., 10.) as f64);
    }
    let val_label_w = label_texts.iter().map(|s| d.width(s, t)).fold(0., f32::max) + t * 0.6;
    let an_cat = if horizontal { cats.iter().take(200).map(|s| d.width(s, t)).fold(0., f32::max).min(a.w * 0.35) + t * 0.6 } else { 0. };
    let left = if horizontal { an_cat } else { val_label_w };
    let r = Area { x: a.x + left, y: a.y + t * 0.5, w: a.w - left - t * 0.5, h: a.h - t * 2. };
    if r.w <= t || r.h <= t {
        return;
    }
    let pos = |v: f64| {
        let k = ((v - v0) / (v1 - v0)).clamp(0., 1.) as f32;
        if horizontal { r.x + k * r.w } else { r.y + r.h - k * r.h }
    };
    for (i, s) in label_texts.iter().enumerate() {
        let p = pos(mark(i));
        if horizontal {
            d.line(p, r.y, p, r.y + r.h, 1., GRID_COLOR);
            d.text(s, p, r.y + r.h + t * 1.2, t, 0.5, GRAY, false);
        } else {
            d.line(r.x, p, r.x + r.w, p, 1., GRID_COLOR);
            d.text(s, r.x - t * 0.4, p + t * 0.35, t, 1., GRAY, false);
        }
    }
    let xpos = |v: f64| r.x + ((v - x0v) / (x1v - x0v)).clamp(0., 1.) as f32 * r.w;
    let band = if horizontal { r.h } else { r.w } / n as f32;
    let center = |i: usize| (i as f32 + 0.5) * band;
    if dispersion {
        let mut v = x0v;
        for _ in 0..=100 {
            if v > x1v + xstep * 1e-6 {
                break;
            }
            let s = ooxml::format::general(if v.abs() < xstep * 1e-9 { 0. } else { v }, 8);
            d.text(&s, xpos(v), r.y + r.h + t * 1.2, t, 0.5, GRAY, false);
            v += xstep;
        }
    } else if horizontal {
        let brk = ((t * 1.1 / band).ceil() as usize).max(1);
        for i in (0..n).step_by(brk) {
            let s = d.crop(&cats[i], t, an_cat - t * 0.4);
            d.text(&s, r.x - t * 0.4, r.y + r.h - center(i) + t * 0.35, t, 1., GRAY, false);
        }
    } else {
        let max = cats.iter().take(500).map(|s| d.width(s, t)).fold(0., f32::max) + t * 0.6;
        let brk = ((max.min(t * 9.) / band).ceil() as usize).max(1);
        for i in (0..n).step_by(brk) {
            let s = d.crop(&cats[i], t, band * brk as f32 * 0.98);
            d.text(&s, r.x + center(i), r.y + r.h + t * 1.2, t, 0.5, GRAY, false);
        }
    }
    let zero = pos(0f64.clamp(v0, v1));
    let num_bars: usize = g
        .groups
        .iter()
        .filter(|q| matches!(q.kind, Kind::Bars { .. }))
        .map(|q| if q.grouping == Grouping::No { q.series.len() } else { 1 })
        .sum::<usize>()
        .max(1);
    let (mut idx, mut bar) = (0, 0);
    // Lines are painted on top of bars and areas.
    let mut order: Vec<usize> = (0..g.groups.len()).collect();
    let base: Vec<usize> = g
        .groups
        .iter()
        .map(|q| {
            let b = idx;
            idx += q.series.len();
            b
        })
        .collect();
    order.sort_by_key(|i| match g.groups[*i].kind {
        Kind::Area => 0,
        Kind::Bars { .. } => 1,
        _ => 2,
    });
    for gi in order {
        let q = &g.groups[gi];
        for (on, s) in q.series.iter().enumerate() {
            let c = color(g, s, base[gi] + on);
            let v = &data[gi][on];
            match q.kind {
                Kind::Bars { .. } => {
                    let thick = band * 0.72 / num_bars as f32;
                    let k = if q.grouping == Grouping::No { bar + on } else { bar };
                    for (i, p) in v.iter().enumerate() {
                        let Some((u, w)) = p else { continue };
                        let col = s.point_colors.iter().find(|x| x.0 == i).map_or(c, |x| x.1);
                        let begin = center(i) - band * 0.36 + k as f32 * thick;
                        let (p0, p1) = (if *u == 0. { zero } else { pos(*u) }, pos(*w));
                        let (lo, hi) = (p0.min(p1), p0.max(p1));
                        let an = (thick * 0.96).max(0.6);
                        if horizontal {
                            d.o.push(Command::Rect { x: lo, y: r.y + r.h - begin - an, w: hi - lo, h: an, color: col });
                        } else {
                            d.o.push(Command::Rect { x: r.x + begin, y: lo, w: an, h: hi - lo, color: col });
                        }
                        if s.labels && n * num_bars <= 60 {
                            let x = fmt.number(s.values[i].unwrap_or(0.), false).text;
                            let middle = q.grouping != Grouping::No;
                            let cc = if middle { contrast(col) } else { GRAY };
                            if horizontal {
                                let (px, an) = if middle { ((lo + hi) / 2., 0.5) } else { (hi + t * 0.3, 0.) };
                                d.text(x.trim(), px, r.y + r.h - begin - thick / 2. + t * 0.35, t, an, cc, false);
                            } else {
                                let py = if middle { (lo + hi) / 2. + t * 0.35 } else { lo - t * 0.3 };
                                d.text(x.trim(), r.x + begin + thick / 2., py, t, 0.5, cc, false);
                            }
                        }
                    }
                }
                Kind::Area => {
                    let p: Vec<(usize, f64, f64)> = v.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p.0, p.1))).collect();
                    if p.len() > 1 {
                        let px = |i: usize| r.x + i as f32 / (n - 1) as f32 * r.w;
                        let mut pts: Vec<_> = p.iter().map(|k| (px(k.0), pos(k.2))).collect();
                        pts.extend(p.iter().rev().map(|k| (px(k.0), pos(k.1.clamp(v0.min(0.), v1)))));
                        let c = if q.grouping == Grouping::No && q.series.len() > 1 { mix(0xFFFFFF, c, 0.8) } else { c };
                        d.o.push(Command::Polygon { points: pts, color: c });
                    }
                }
                _ => {
                    let mut ant: Option<(f32, f32)> = None;
                    let g = (t * 0.18).max(1.2);
                    let points = q.kind == Kind::Dispersion;
                    for (i, p) in v.iter().enumerate() {
                        let Some((_, w)) = p else {
                            ant = None;
                            continue;
                        };
                        let px = if points {
                            xpos(s.xs.get(i).copied().unwrap_or(i as f64 + 1.))
                        } else {
                            r.x + center(i)
                        };
                        let py = pos(*w);
                        if let Some(a) = ant.filter(|_| s.line) {
                            d.line(a.0, a.1, px, py, g, c);
                        }
                        if points || n <= 1 {
                            let k = t * 0.28;
                            let pts = (0..12).map(|j| (px + k * (j as f32 * TAU / 12.).cos(), py + k * (j as f32 * TAU / 12.).sin()));
                            d.o.push(Command::Polygon { points: pts.collect(), color: c });
                        }
                        if s.labels && n <= 40 {
                            let x = fmt.number(*w, false).text;
                            d.text(x.trim(), px, py - t * 0.5, t, 0.5, GRAY, false);
                        }
                        ant = Some((px, py));
                    }
                }
            }
        }
        if matches!(q.kind, Kind::Bars { .. }) {
            bar += if q.grouping == Grouping::No { q.series.len() } else { 1 };
        }
    }
    if horizontal {
        d.line(zero, r.y, zero, r.y + r.h, 1., 0xBFBFBF);
    } else {
        d.line(r.x, zero, r.x + r.w, zero, 1., 0xBFBFBF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scales() {
        assert_eq!(scale(0., 9.5, (None, None), 5.), (0., 10., 2.));
        assert_eq!(scale(3., 95., (None, None), 5.), (0., 100., 20.));
        assert_eq!(scale(0., 1., (Some(0.), Some(1.)), 5.), (0., 1., 0.2));
        for (a, b) in [(f64::NAN, 1.), (f64::MAX, f64::MIN), (0., 0.), (5., 5.), (-3., -3.), (1e300, 1e300)] {
            let (x, y, p) = scale(a, b, (None, None), 5.);
            assert!(x < y && p > 0., "{a} {b} {x} {y} {p}");
        }
    }
    #[test]
    fn pie_adds_up_to_one_turn() {
        let s = Series { values: vec![Some(1.), None, Some(2.), Some(-1.)], ..Default::default() };
        assert!((pie_slices(&s).iter().sum::<f64>() - 1.).abs() < 1e-12);
        assert!(pie_slices(&Series::default()).is_empty());
    }
    #[test]
    fn all_kinds() {
        let mut f = Fonts::default();
        for kind in [Kind::Bars { horizontal: true }, Kind::Bars { horizontal: false }, Kind::Lines, Kind::Area, Kind::Circular { stub: true }, Kind::Dispersion] {
            for ap in [Grouping::No, Grouping::Yes, Grouping::Pct] {
                for v in [vec![], vec![Some(1.)], vec![Some(1.), None, Some(-3.)], vec![Some(0.); 3]] {
                    let s = Series { name: "S".into(), values: v, labels: true, line: true, ..Default::default() };
                    let g = Chart {
                        groups: vec![Group { kind, grouping: ap, series: vec![s.clone(), s] }],
                        legend: Some(Pos::Bottom),
                        cat_title: Some("x".into()),
                        val_title: Some("y".into()),
                        ..Default::default()
                    };
                    for (w, h) in [(400., 300.), (20., 10.), (0., 0.)] {
                        draw(&g, 0., 0., w, h, &mut f);
                    }
                }
            }
        }
    }
}
