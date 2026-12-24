//! Conditional formatting icons and sparklines, drawn inside their cell.
use crate::Rect;
use render::{Command, Dash, Figure, Paint};
use spreadsheet::conditional::BarDrawn;
use spreadsheet::sparklines::{Class, Group, Sparkline};
use spreadsheet::Workbook;

const RED: u32 = 0xD63A2F;
const YELLOW: u32 = 0xF0B323;
const GREEN: u32 = 0x3DA34B;
const GRAY: u32 = 0x8C8C8C;
const BLACK: u32 = 0x262626;
const STAR: u32 = 0xE8A317;

fn circle(o: &mut Vec<Command>, cx: f32, cy: f32, r: f32, color: u32) {
    let points = (0..20).map(|i| {
        let a = i as f32 * std::f32::consts::TAU / 20.;
        (cx + r * a.cos(), cy + r * a.sin())
    });
    o.push(Command::Polygon { points: points.collect(), color });
}
/// Pie wedge: the fraction `k` of a circle, from the top and clockwise.
fn pie_wedge(o: &mut Vec<Command>, cx: f32, cy: f32, r: f32, k: f32, color: u32) {
    let n = (24. * k).ceil().max(1.) as usize;
    let mut v = vec![(cx, cy)];
    for i in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k * i as f32 / n as f32;
        v.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    o.push(Command::Polygon { points: v, color });
}
/// Arrow pointing towards `degrees` (0 up, 90 right, 180 down).
fn arrow(o: &mut Vec<Command>, cx: f32, cy: f32, s: f32, degrees: f32, color: u32) {
    let shape = [(0., -0.5), (0.45, -0.02), (0.17, -0.02), (0.17, 0.5), (-0.17, 0.5), (-0.17, -0.02), (-0.45, -0.02)];
    let (sn, cs) = degrees.to_radians().sin_cos();
    let points = shape.iter().map(|(x, y)| (cx + (x * cs - y * sn) * s, cy + (x * sn + y * cs) * s)).collect();
    o.push(Command::Polygon { points, color });
}
fn rule(o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), thickness: f32, color: u32) {
    o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color, dash: Dash::Solid });
}
/// Cross, exclamation mark or check mark, in white or in its colour.
fn symbol(o: &mut Vec<Command>, cx: f32, cy: f32, r: f32, which: u8, color: u32) {
    let g = (r * 0.32).max(1.);
    match which {
        0 => {
            rule(o, (cx - r * 0.45, cy - r * 0.45), (cx + r * 0.45, cy + r * 0.45), g, color);
            rule(o, (cx - r * 0.45, cy + r * 0.45), (cx + r * 0.45, cy - r * 0.45), g, color);
        }
        1 => {
            rule(o, (cx, cy - r * 0.6), (cx, cy + r * 0.15), g, color);
            o.push(Command::Rect { x: cx - g / 2., y: cy + r * 0.38, w: g, h: g, color });
        }
        _ => {
            rule(o, (cx - r * 0.5, cy), (cx - r * 0.12, cy + r * 0.4), g, color);
            rule(o, (cx - r * 0.12, cy + r * 0.4), (cx + r * 0.55, cy - r * 0.45), g, color);
        }
    }
}

/// Data bar, from the edge or from its axis.
pub fn data_bar(o: &mut Vec<Command>, m: &BarDrawn, b: Rect, px: f32) {
    let (x, w, y, h) = (b[0] + px, b[2] - 3. * px, b[1] + px, b[3] - 3. * px);
    let (from, to) = (x + w * m.from.clamp(0., 1.), x + w * m.to.clamp(0., 1.));
    let (left, wide) = (from.min(to), (to - from).abs());
    if wide > 0. && h > 0. {
        if m.gradient {
            let corners = vec![(left, y), (left + wide, y), (left + wide, y + h), (left, y + h)];
            let fill = Paint::Linear { a: (from, y), b: (to, y), stops: vec![(0., m.color, 1.), (1., 0xFFFFFF, 1.)] };
            o.push(Command::Figure(Box::new(Figure { contours: vec![(corners, true)], fill: Some(fill), stroke: None })));
        } else {
            o.push(Command::Rect { x: left, y, w: wide, h, color: m.color });
        }
    }
    if let Some(color) = m.axis {
        o.push(Command::Line { x0: from, y0: b[1], x1: from, y1: b[1] + b[3] - px, thickness: px, color, dash: Dash::Solid });
    }
}

/// Icon `i` (0 is the one for the lowest value) of set `k` of `spreadsheet::rules::ICONS`.
pub fn icon(o: &mut Vec<Command>, k: u8, i: u8, b: Rect, px: f32) {
    let Some((name, n)) = spreadsheet::rules::ICONS.get(k as usize).copied() else { return };
    let s = (b[3] - 4. * px).min(b[2] - 4. * px).min(16. * px * 1.25).max(0.);
    if s < 4. * px {
        return;
    }
    let (cx, cy, r) = (b[0] + 2. * px + s / 2., b[1] + b[3] / 2., s / 2.);
    let i = i.min(n - 1);
    let three = [RED, YELLOW, GREEN];
    match name {
        "3Arrows" | "3ArrowsGray" | "4Arrows" | "4ArrowsGray" | "5Arrows" | "5ArrowsGray" => {
            let angles: &[f32] = match n {
                3 => &[180., 90., 0.],
                4 => &[180., 135., 45., 0.],
                _ => &[180., 135., 90., 45., 0.],
            };
            let color = if name.ends_with("Gray") {
                GRAY
            } else if i == 0 {
                RED
            } else if i == n - 1 {
                GREEN
            } else {
                YELLOW
            };
            arrow(o, cx, cy, s, angles[i as usize], color);
        }
        "3Flags" => {
            let c = three[i as usize];
            o.push(Command::Rect { x: cx - r * 0.6, y: cy - r * 0.8, w: (r * 0.15).max(px), h: r * 1.6, color: BLACK });
            o.push(Command::Polygon { points: vec![(cx - r * 0.45, cy - r * 0.8), (cx + r * 0.7, cy - r * 0.4), (cx - r * 0.45, cy)], color: c });
        }
        "3TrafficLights2" => {
            o.push(Command::Rect { x: cx - r, y: cy - r, w: s, h: s, color: BLACK });
            circle(o, cx, cy, r * 0.72, three[i as usize]);
        }
        "3TrafficLights1" => circle(o, cx, cy, r * 0.9, three[i as usize]),
        "4TrafficLights" => circle(o, cx, cy, r * 0.9, [BLACK, RED, YELLOW, GREEN][i as usize]),
        "4RedToBlack" => circle(o, cx, cy, r * 0.9, [BLACK, GRAY, 0xF4A6A6, RED][i as usize]),
        "3Signs" => match i {
            0 => o.push(Command::Polygon { points: vec![(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)], color: RED }),
            1 => o.push(Command::Polygon { points: vec![(cx, cy - r * 0.9), (cx + r, cy + r * 0.8), (cx - r, cy + r * 0.8)], color: YELLOW }),
            _ => circle(o, cx, cy, r * 0.9, GREEN),
        },
        "3Symbols" => {
            circle(o, cx, cy, r * 0.95, three[i as usize]);
            symbol(o, cx, cy, r * 0.8, i, 0xFFFFFF);
        }
        "3Symbols2" => symbol(o, cx, cy, r, i, three[i as usize]),
        "4Rating" | "5Rating" => {
            // Four signal bars; they fill up according to the value.
            let filled = if n == 4 { i + 1 } else { i };
            let w = s / 4.;
            for k in 0..4u8 {
                let h = s * (k as f32 + 1.) / 4.;
                let color = if k < filled { 0x2F6EBA } else { 0xC9D6E8 };
                o.push(Command::Rect { x: cx - r + k as f32 * w, y: cy + r - h, w: w - px, h, color });
            }
        }
        "3Stars" => {
            // Empty, half full and full.
            let star = |r: f32| (0..10).map(move |k| {
                let (a, d) = ((k as f32 * 36. - 90.).to_radians(), if k % 2 == 0 { r } else { r * 0.42 });
                (cx + d * a.cos(), cy + r * 0.05 + d * a.sin())
            });
            o.push(Command::Polygon { points: star(r).collect(), color: if i == 0 { GRAY } else { STAR } });
            if i < 2 {
                let inside = r - 1.8 * px.max(r * 0.12);
                let points = star(inside).enumerate().filter(|p| i == 0 || p.0 <= 5).map(|p| p.1);
                o.push(Command::Polygon { points: points.collect(), color: 0xFFFFFF });
            }
        }
        "3Triangles" => match i {
            0 => o.push(Command::Polygon { points: vec![(cx - r * 0.9, cy - r * 0.5), (cx + r * 0.9, cy - r * 0.5), (cx, cy + r * 0.5)], color: RED }),
            1 => o.push(Command::Rect { x: cx - r * 0.9, y: cy - r * 0.2, w: r * 1.8, h: r * 0.4, color: YELLOW }),
            _ => o.push(Command::Polygon { points: vec![(cx - r * 0.9, cy + r * 0.5), (cx + r * 0.9, cy + r * 0.5), (cx, cy - r * 0.5)], color: GREEN }),
        },
        "5Boxes" => {
            // Bottom left, bottom right, top right and top left.
            for (k, (x, y)) in [(0., 1.), (1., 1.), (1., 0.), (0., 0.)].into_iter().enumerate() {
                let color = if (k as u8) < i { 0x2F6EBA } else { 0xC9D6E8 };
                o.push(Command::Rect { x: cx - r + x * r, y: cy - r + y * r, w: r - px, h: r - px, color });
            }
        }
        "5Quarters" => {
            circle(o, cx, cy, r * 0.9, BLACK);
            circle(o, cx, cy, r * 0.9 - px.max(1.), 0xFFFFFF);
            if i > 0 {
                pie_wedge(o, cx, cy, r * 0.9, i as f32 / 4., BLACK);
            }
        }
        _ => {}
    }
}

/// Draws the sparkline in its cell's box.
pub fn sparkline(o: &mut Vec<Command>, l: &Workbook, current: usize, m: &Sparkline, b: Rect, px: f32, z: f32) {
    let v = m.values(l, current);
    let g: &Group = &m.group;
    let p = 3. * px;
    let (x0, y0, w, h) = (b[0] + p, b[1] + p, b[2] - 2. * p, b[3] - 2. * p);
    if v.is_empty() || w < 4. * px || h < 4. * px {
        return;
    }
    let nums: Vec<f64> = v.iter().flatten().copied().collect();
    if nums.is_empty() {
        return;
    }
    let (mut lo, mut hi) = nums.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(*x), a.1.max(*x)));
    let (height, low) = (hi, lo);
    if g.class == Class::Column {
        lo = lo.min(0.);
        hi = hi.max(0.);
    }
    lo = g.min.unwrap_or(lo);
    hi = g.max.unwrap_or(hi);
    let n = v.len();
    let y = |x: f64| -> f32 {
        if hi > lo {
            y0 + h - ((x.clamp(lo, hi) - lo) / (hi - lo)) as f32 * h
        } else {
            y0 + h / 2.
        }
    };
    let last = v.iter().rposition(|x| x.is_some());
    let first = v.iter().position(|x| x.is_some());
    // Own colour of the highlighted points.
    let mark = |i: usize, x: f64| -> Option<u32> {
        (Some(i) == last).then_some(g.last).flatten()
            .or((Some(i) == first).then_some(g.first).flatten())
            .or((x == height).then_some(g.height).flatten())
            .or((x == low).then_some(g.low).flatten())
            .or((x < 0.).then_some(g.negative).flatten())
    };
    o.push(Command::Clip { x: b[0], y: b[1], w: b[2], h: b[3] });
    match g.class {
        Class::Line => {
            if let Some(e) = g.axis.filter(|_| lo < 0. && hi > 0.) {
                o.push(Command::Rect { x: x0, y: y(0.), w, h: px, color: e });
            }
            let step = if n > 1 { w / (n - 1) as f32 } else { 0. };
            let px_ = |i: usize| x0 + i as f32 * step + if n == 1 { w / 2. } else { 0. };
            let thickness = (g.thickness * 96. / 72. * z).max(px);
            let mut before: Option<(f32, f32)> = None;
            for (i, x) in v.iter().enumerate() {
                match x {
                    Some(x) => {
                        let q = (px_(i), y(*x));
                        if let Some(a) = before {
                            rule(o, a, q, thickness, g.series);
                        }
                        before = Some(q);
                    }
                    None => before = None,
                }
            }
            let t = (2.5 * px * z.max(1.)).max(2. * px);
            for (i, x) in v.iter().enumerate() {
                let Some(x) = x else { continue };
                if let Some(c) = mark(i, *x).or(g.bookmarks) {
                    o.push(Command::Rect { x: px_(i) - t, y: y(*x) - t, w: 2. * t, h: 2. * t, color: c });
                }
            }
        }
        Class::Column | Class::WinLoss => {
            let width = w / n as f32;
            let bar = (width * 0.8).max(px);
            let zero = if g.class == Class::WinLoss { y0 + h / 2. } else { y(0.) };
            for (i, x) in v.iter().enumerate() {
                let Some(x) = *x else { continue };
                let (a, z) = if g.class == Class::WinLoss {
                    match x.partial_cmp(&0.) {
                        Some(std::cmp::Ordering::Greater) => (y0, zero),
                        Some(std::cmp::Ordering::Less) => (zero, y0 + h),
                        _ => continue,
                    }
                } else {
                    let t = y(x);
                    (t.min(zero), t.max(zero).max(t.min(zero) + px))
                };
                let color = mark(i, x).unwrap_or(g.series);
                o.push(Command::Rect { x: x0 + i as f32 * width + (width - bar) / 2., y: a, w: bar, h: z - a, color });
            }
            if let Some(e) = g.axis {
                o.push(Command::Rect { x: x0, y: zero, w, h: px, color: e });
            }
        }
    }
    o.push(Command::EndClip);
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every icon of every set is painted, and not as the others of its set.
    #[test]
    fn all_the_icons_are_painted() {
        for (k, (name, n)) in spreadsheet::rules::ICONS.iter().enumerate() {
            let mut before = vec![];
            for i in 0..*n {
                let mut o = vec![];
                icon(&mut o, k as u8, i, [0., 0., 60., 20.], 1.);
                let o = format!("{o:?}");
                assert!(o != "[]" && !before.contains(&o), "{name} {i}");
                before.push(o);
            }
        }
    }
}
