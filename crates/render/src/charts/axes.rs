//! Everything with a horizontal and a vertical axis.
use ooxml::light_sort::LightSort;
use super::dates::Dates;
use super::fit::{moving, Fit};
use super::*;

/// The plot area. Places are measured along the categories and along the values, from the corner
/// where both start, so horizontal bars are drawn like the vertical ones.
#[derive(Clone, Copy)]
struct Plot {
    r: Area,
    horizontal: bool,
}
impl Plot {
    fn along(&self) -> f32 {
        if self.horizontal { self.r.h } else { self.r.w }
    }
    fn up(&self) -> f32 {
        if self.horizontal { self.r.w } else { self.r.h }
    }
    fn at(&self, c: f32, v: f32) -> (f32, f32) {
        let r = &self.r;
        if self.horizontal { (r.x + v, r.y + r.h - c) } else { (r.x + c, r.y + r.h - v) }
    }
}

const LINE_COLOR: Color = 0xBFBFBF;
/// From where to where a little mark goes: inwards, negative.
fn reach(m: Marks, long: f32) -> (f32, f32) {
    match m {
        Marks::None => (0., 0.),
        Marks::In => (-long, 0.),
        Marks::Out => (0., long),
        Marks::Cross => (-long, long),
    }
}
/// Leaves room, besides the margin of the chart, for what the first and the last text of an axis stick out of it.
fn stick_out(room: &mut [f32; 4], [first, last]: [f32; 2], reversed: bool, t: f32) {
    let ends = if reversed { [last, first] } else { [first, last] };
    for (side, out) in room.iter_mut().zip(ends) {
        *side = side.max(out - t * 0.7);
    }
}

/// The part of the height that leaning names may take. If they need more they are written in lines
/// or, if they cannot be, cut: more would leave little for the chart.
const NAMES: f32 = 0.4;
/// The least and the most lines of a name.
const LINES: [usize; 2] = [2, 4];

/// The names in lines of that width, cut if they need too many. `None` if a word does not fit in
/// one, or if there is no height for them.
pub(super) fn in_lines(d: &mut D, names: &[String], ink: &Ink, wide: f32, high: f32) -> Option<Vec<String>> {
    let most = (((high * NAMES / ink.t - 1.5) / 1.2).max(0.) as usize + 1).min(LINES[1]);
    if most < LINES[0] {
        return None;
    }
    let space = d.width(" ", ink);
    names.iter().map(|name| {
        let (mut o, mut long, mut lines) = (String::new(), 0., 1);
        for word in name.split_whitespace() {
            let w = d.width(word, ink);
            if w > wide {
                return None;
            }
            if o.is_empty() {
                long = w;
            } else if long + space + w <= wide {
                o.push(' ');
                long += space + w;
            } else if lines < most {
                o.push('\n');
                (long, lines) = (w, lines + 1);
            } else {
                // The last word that is seen makes room for the dots.
                let last = o.rfind('\n').map_or(0, |i| i + 1);
                let cut = d.crop(&format!("{} {word}", &o[last..]), ink, wide);
                o.replace_range(last.., &cut);
                break;
            }
            o.push_str(word);
        }
        Some(o)
    }).collect()
}
/// Each of its lines, cut to that width.
pub(super) fn crop_lines(d: &mut D, s: &str, ink: &Ink, wide: f32) -> String {
    s.split('\n').map(|l| d.crop(l, ink, wide)).collect::<Vec<_>>().join("\n")
}
/// Whether leaning names of that length take too much of the height.
pub(super) fn too_deep(long: f32, t: f32, turn: f32, high: f32) -> bool {
    depth(long, t, turn) > high * NAMES
}
/// How long the names may be if nobody has said how they turn.
pub(super) fn longest(t: f32, turn: f32, high: f32) -> f32 {
    ((high * NAMES - t) / turn.to_radians().sin().abs().max(0.01)).max(0.)
}
/// Room for texts of that width and size under the plot area, turned that much.
pub(super) fn depth(long: f32, t: f32, turn: f32) -> f32 {
    let (sn, cs) = turn.to_radians().sin_cos();
    if turn == 0. { t * 1.5 } else { long * sn.abs() + t * (0.7 + 0.7 * cs) }
}

/// A label: its text, its centre, its width, its letters and what it is.
type Written = (String, f32, f32, f32, Ink, Part);

/// Start and end values of each point, already stacked.
pub(super) fn stack_up(g: &Group, n: usize) -> Vec<Vec<Option<(f64, f64)>>> {
    let stacked = g.grouping != Grouping::No && g.kind.stacks();
    let tot: Vec<f64> = if stacked { (0..n).map(|i| g.series.iter().filter_map(|s| s.values.get(i).copied().flatten()).map(f64::abs).sum()).collect() } else { vec![] };
    let (mut pos, mut neg) = (vec![0f64; n], vec![0f64; n]);
    g.series
        .iter()
        .map(|s| {
            (0..n)
                .map(|i| {
                    let mut v = s.values.get(i).copied().flatten()?;
                    if !stacked {
                        return Some((0., v));
                    }
                    if g.grouping == Grouping::Pct {
                        v = if tot[i] > 0. { v / tot[i] } else { 0. };
                    }
                    // Only bars go down from the axis on their own.
                    let b = if v >= 0. || !matches!(g.kind, Kind::Bars { .. }) { &mut pos[i] } else { &mut neg[i] };
                    let a = *b;
                    *b += v;
                    Some((a, *b))
                })
                .collect()
        })
        .collect()
}

/// How far each error bar goes, down and up, for the value `v` of the point `i`.
struct Reach<'a> {
    e: &'a ErrorBars,
    fixed: f64,
    /// Standard deviations are measured from the mean, not from each point.
    mean: Option<f64>,
}
impl Reach<'_> {
    fn new<'a>(e: &'a ErrorBars, values: impl Iterator<Item = f64> + Clone) -> Reach<'a> {
        let mut center = None;
        let fixed = match e.size {
            ErrorSize::Fixed(v) => v,
            ErrorSize::Deviation(_) | ErrorSize::StandardError => {
                let n = values.clone().count().max(1) as f64;
                let mean = values.clone().sum::<f64>() / n;
                let dev = (values.map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.).max(1.)).sqrt();
                center = matches!(e.size, ErrorSize::Deviation(_)).then_some(mean);
                if let ErrorSize::Deviation(k) = e.size { dev * k } else { dev / n.sqrt() }
            }
            _ => 0.,
        };
        Reach { e, fixed, mean: center }
    }
    fn of(&self, i: usize, v: f64) -> (f64, f64) {
        let own = |x: &[Option<f64>]| x.get(i).or(x.first().filter(|_| x.len() == 1)).copied().flatten().unwrap_or(0.).abs();
        let (down, up) = match &self.e.size {
            ErrorSize::Percent(p) => (v.abs() * p / 100., v.abs() * p / 100.),
            ErrorSize::Custom(plus, minus) => (own(minus), own(plus)),
            _ => (self.fixed, self.fixed),
        };
        let off = self.mean.map_or(0., |m| m - v);
        (if self.e.minus { down } else { 0. } - off, if self.e.plus { up } else { 0. } + off)
    }
}

fn x_of(s: &Series, i: usize) -> f64 {
    s.xs.get(i).copied().unwrap_or(i as f64 + 1.)
}

pub(super) fn draw(d: &mut D, g: &Chart, mut a: Area) {
    let t = d.t;
    if g.groups.is_empty() {
        let ink = d.ink(&g.font, &g.font, 1., false);
        d.text(ooxml::word("Gráfico no compatible"), a.x + a.w / 2., a.y + a.h / 2., &ink, 0.5);
        return;
    }
    let horizontal = g.groups.iter().any(|q| q.kind == Kind::Bars { horizontal: true });
    let xy = g.groups.iter().all(|q| q.kind.is_xy());
    let n = g.groups.iter().map(num_cats).max().unwrap_or(0).max(1);
    let formats = [&g.y, &g.y2].map(|a| a.format.as_deref());
    let table = if horizontal || xy { None } else { under::Table::new(d, g, n, formats, &a) };
    // The columns of a table follow each other whatever their dates are.
    let dates = if table.is_some() || xy { None } else { Dates::new(g) };
    // From edge to edge. The columns of a table have each point in their middle.
    let edge = g.from_the_axis() && table.is_none();
    let levels = if xy { vec![] } else { under::levels(g, n) };
    let data: Vec<_> = g.groups.iter().map(|q| stack_up(q, n)).collect();
    let second = g.groups.iter().any(|q| q.secondary);
    let axis = |k: usize| if k == 1 { &g.y2 } else { &g.y };
    // The letters along each axis: categories (or horizontal numbers), values and second values.
    let ix = d.ink(&g.x.font, &g.font, 1., false);
    let iv = [d.ink(&g.y.font, &g.font, 1., false), d.ink(&g.y2.font, &g.font, 1., false)];
    // Marks for the length there is, more or less.
    let len = if horizontal { a.w } else { a.h };
    let marks = [0, 1].map(|k| (len / (iv[k].t * if horizontal { 5. } else { 1.9 })).clamp(2., 10.) as f64);
    let bubbles = g.groups.iter().any(|q| q.kind == Kind::Bubbles);
    let pct = [0, 1].map(|k| g.groups.iter().any(|q| q.secondary as usize == k && q.grouping == Grouping::Pct && q.kind.stacks()));
    let scale_of = |k: usize, marks: f64| {
        let (mut mn, mut mx) = (f64::MAX, f64::MIN);
        let log = axis(k).log.is_some();
        for (q, v) in g.groups.iter().zip(&data).filter(|x| x.0.secondary as usize == k) {
            for p in v.iter().flatten().flatten().filter(|p| !log || p.1 > 0.) {
                mn = mn.min(p.1);
                mx = mx.max(p.1);
            }
            for (s, v) in q.series.iter().zip(v).filter(|x| !x.0.errors.is_empty()) {
                for e in s.errors.iter().filter(|e| !e.horizontal) {
                    let r = Reach::new(e, s.values.iter().flatten().copied());
                    for (i, p) in v.iter().enumerate() {
                        let Some(p) = p else { continue };
                        let (a, b) = r.of(i, s.values[i].unwrap_or(0.));
                        if !log || p.1 - a > 0. {
                            mn = mn.min(p.1 - a);
                        }
                        mx = mx.max(p.1 + b);
                    }
                }
            }
            if matches!(q.kind, Kind::Bars { .. } | Kind::Area) && !log {
                mn = mn.min(0.);
                mx = mx.max(0.);
            }
        }
        if bubbles && mn < mx && !log {
            // Room for the bubbles of the edges.
            let extra = (mx - mn) * 0.12;
            (mn, mx) = (if mn >= 0. { (mn - extra).max(0.) } else { mn - extra }, mx + extra);
        }
        let mut b = axis(k).clone();
        if pct[k] {
            b.min = b.min.or((mn >= 0.).then_some(0.));
            b.max = b.max.or(Some(1.));
        }
        Scale { top: g.x.at_end && k == 0, cross: g.x.cross.filter(|_| k == 0), ..Scale::new(&b, mn, mx, marks) }
    };
    let mut scales = [0, 1].map(|k| scale_of(k, marks[k]));
    let cats = if xy { vec![] } else { categories(g, n) };
    let across = xy.then(|| {
        let all = || g.series().flat_map(|s| (0..s.values.len()).map(|i| x_of(s, i))).filter(|v| g.x.log.is_none() || *v > 0.);
        let (mut p, mut q) = all().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        if g.x.log.is_none() && p < q {
            // Trend lines that go on past the data.
            let far = |f: &dyn Fn(&ooxml::chart::Trend) -> f64| g.series().flat_map(|s| &s.trends).map(f).fold(0., f64::max).min((q - p) * 10.);
            (p, q) = (p - far(&|t| t.backward), q + far(&|t| t.forward));
        }
        if bubbles && p < q && g.x.log.is_none() {
            let extra = (q - p) * 0.08;
            (p, q) = (if p >= 0. { (p - extra).max(0.) } else { p - extra }, q + extra);
        }
        Scale::new(&g.x, p, q, (a.w / (ix.t * 5.)).clamp(2., 10.) as f64)
    });

    // Which side each axis goes on: at the start (left or bottom) or at the end.
    let end = |own: &Axis, other_reversed: bool| match own.ticks {
        Ticks::High => !other_reversed,
        Ticks::Low => other_reversed,
        _ => own.at_end != other_reversed,
    };
    let (xe, ye) = (end(&g.x, g.y.reversed), end(&g.y, g.x.reversed));
    let y2e = !ye;
    let by = |a: &Axis| a.units.as_ref().map_or(1., |u| u.by);
    let shown = |a: &Axis| !a.hidden && a.ticks != Ticks::None;
    // How far up the line of the categories goes and how far along that of the values, from 0 to 1,
    // if they are not at an edge. Their texts go with them, unless they are sent elsewhere.
    let between = |k: f32| Some(k).filter(|k| (0.02..=0.98).contains(k));
    let x_line = |s: &Scale| between(s.at(s.base()));
    let y_line = match (&across, g.y.cross) {
        (Some(x), c) if x.log.is_none() || c.is_some() => between(x.at(c.unwrap_or(if g.y.at_end { x.v1 } else { 0. }).clamp(x.v0, x.v1))),
        (None, Some(c)) if dates.is_some() => dates.as_ref().and_then(|d| between((d.place(c) / if edge { (d.count - 1.).max(1.) } else { d.count }) as f32)).map(|k| if g.x.reversed { 1. - k } else { k }),
        (None, Some(c)) => between(((c - 1.) / if edge { (n - 1).max(1) } else { n } as f64) as f32).map(|k| if g.x.reversed { 1. - k } else { k }),
        _ => None,
    };
    let inside = |a: &Axis, k: Option<f32>| k.filter(|_| a.ticks == Ticks::Next && !a.hidden);
    let mut title = |d: &mut D, which: Which, x: &Axis, vertical: bool, end: bool| {
        let Some(s) = x.title.as_ref().filter(|_| !x.hidden).map(|s| s.replace('\n', " ")).filter(|s| !s.is_empty()) else { return };
        let ink = d.ink(&x.title_font, &g.font, 1., true);
        let t = ink.t;
        let s = d.crop(&s, &ink, if vertical { a.h } else { a.w });
        let room = t * 1.6;
        if vertical {
            d.title_up(which, &s, if end { a.x + a.w - t * 0.2 } else { a.x + t }, a.y + a.h / 2., &ink);
            a.w -= room;
            a.x += if end { 0. } else { room };
        } else {
            d.title(which, &s, a.x + a.w / 2., if end { a.y + t } else { a.y + a.h - t * 0.2 }, &ink);
            a.h -= room;
            a.y += if end { room } else { 0. };
        }
    };
    title(d, Which::X, &g.x, horizontal, xe);
    title(d, Which::Y, &g.y, !horizontal, ye);
    if second {
        title(d, Which::Y2, &g.y2, !horizontal, y2e);
    }

    // What the numbers are divided by, in small letters at the end of its axis.
    for (x, vertical, end) in [(&g.x, false, xe), (&g.y, !horizontal, ye), (&g.y2, !horizontal, y2e)].into_iter().filter(|x| (x.0 != &g.x || xy) && (second || !std::ptr::eq(x.0, &g.y2))) {
        let Some(s) = x.units.as_ref().filter(|u| u.shown && !x.hidden).map(|u| u.label().replace('\n', " ")) else { continue };
        let ink = d.ink(&Font::default(), &g.font, 1., false);
        let s = d.crop(&s, &ink, if vertical { a.h } else { a.w });
        let (room, half) = (ink.t * 1.5, d.width(&s, &ink) / 2.);
        let from = d.o.len();
        if vertical {
            d.vertical(&s, if end { a.x + a.w - ink.t * 0.2 } else { a.x + ink.t }, a.y + half + ink.t * 0.3, &ink);
            a.w -= room;
            a.x += if end { 0. } else { room };
        } else {
            d.text(&s, a.x + a.w - half - ink.t * 0.3, if end { a.y + ink.t } else { a.y + a.h - ink.t * 0.2 }, &ink, 0.5);
            a.h -= room;
            a.y += if end { room } else { 0. };
        }
        d.tag(from, Part::Axis(if std::ptr::eq(x, &g.x) { 0 } else if std::ptr::eq(x, &g.y) { 1 } else { 2 }));
    }

    let some = dates.as_ref().map(Dates::some);
    // Room for the texts at each side: before and after, along each direction.
    let texts_of = |k: usize, s: &Scale| if (k == 0 || second) && shown(axis(k)) { s.texts(axis(k).format.as_deref(), pct[k], by(axis(k))) } else { vec![] };
    let mut texts = [0, 1].map(|k| texts_of(k, &scales[k]));
    let wide = |d: &mut D, v: &[String], ink: &Ink| if v.is_empty() { 0. } else { v.iter().take(200).map(|s| d.width(s, ink)).fold(0., f32::max) + ink.t * 0.6 };
    let mut room = [t * 0.5, t * 0.5, t * 0.5, t * 0.5]; // left, right, top, bottom
    // The groups of the categories go after their names: how much each level takes, and where the first starts.
    let level = ix.t * 1.5;
    let deeper = if shown(&g.x) || table.is_some() { level * levels.len() as f32 } else { 0. };
    let mut names_deep = 0.;
    // Degrees the texts under the plot area turn, and how long they may be.
    let (mut x_turn, mut x_long) = (0f32, 0f32);
    let tallest = a.h * 0.5;
    // The names, if they go in several lines.
    let mut lines: Option<Vec<String>> = None;
    if horizontal {
        if shown(&g.x) {
            names_deep = wide(d, some.as_ref().unwrap_or(&cats), &ix).min(a.w * 0.35 + ix.t * 0.6);
            let cat_room = (names_deep + deeper).min(a.w * 0.6);
            let k = inside(&g.x, x_line(&scales[0])).map_or(0., |k| if g.y.reversed { 1. - k } else { k });
            room[xe as usize] = (cat_room - k * (a.w - cat_room)).max(room[xe as usize]);
        }
        for (k, e) in [(0, ye), (1, y2e)] {
            if !texts[k].is_empty() {
                let turn = axis(k).turn.unwrap_or(0.);
                let long = wide(d, &texts[k], &iv[k]);
                room[if e { 2 } else { 3 }] = depth(long, iv[k].t, turn).min(tallest);
                if turn == 0. {
                    let ends = [texts[k].first(), texts[k].last()].map(|s| s.map_or(0., |s| d.width(s, &iv[k]) / 2.));
                    stick_out(&mut room, ends, axis(k).reversed, t);
                }
            }
        }
    } else {
        for (k, e) in [(0, ye), (1, y2e)] {
            if !texts[k].is_empty() {
                let wide = wide(d, &texts[k], &iv[k]);
                let at = inside(&g.y, y_line).filter(|_| k == 0).map_or(0., |k| if g.x.reversed { 1. - k } else { k });
                room[e as usize] = (wide - at * (a.w - wide)).max(room[e as usize]);
            }
        }
        if let Some(t) = &table {
            // The names of the categories are its header.
            (names_deep, room[0]) = (level, room[0].max(t.names_wide));
            room[3] = room[3].max(level + deeper + t.height() + ix.t * 0.3);
        } else if shown(&g.x) {
            let names = across.as_ref().map(|x| x.texts(g.x.format.as_deref(), false, by(&g.x)));
            let names = names.as_ref().or(some.as_ref()).unwrap_or(&cats);
            let long = names.iter().take(500).map(|s| d.width(s, &ix)).fold(0., f32::max);
            let band = (a.w - room[0] - room[1]) / names.len().max(1) as f32;
            // Names that do not fit lean, if there is room for them that way.
            // Over the names of their groups they stand up: leaning they would go into those beside.
            let (turn, least) = if levels.is_empty() { (45., 1.6) } else { (90., 1.15) };
            let lean = !xy && dates.is_none() && long + ix.t * 0.3 > band && band >= ix.t * least;
            x_turn = g.x.turn.unwrap_or(if lean { turn } else { 0. });
            if lean && (x_turn == 0. || g.x.turn.is_none() && too_deep(long, ix.t, x_turn, a.h)) {
                lines = in_lines(d, &cats, &ix, band * 0.92, a.h);
                if lines.is_some() {
                    x_turn = 0.;
                }
            }
            let (sn, cs) = x_turn.to_radians().sin_cos();
            x_long = if x_turn == 0. { long } else { long.min(((tallest - ix.t) / sn.abs().max(0.01)).max(0.)) };
            if g.x.turn.is_none() && x_turn != 0. {
                x_long = x_long.min(longest(ix.t, x_turn, a.h));
            }
            let more = lines.iter().flatten().map(|s| s.matches('\n').count()).max().unwrap_or(0);
            names_deep = depth(x_long, ix.t, x_turn) + ix.t * 1.2 * more as f32;
            let deep = names_deep + deeper;
            let k = inside(&g.x, x_line(&scales[0])).map_or(0., |k| if g.y.reversed { 1. - k } else { k });
            let edge = &mut room[if xe { 2 } else { 3 }];
            *edge = (deep - k * (a.h - deep)).max(*edge);
            if x_turn == 0. && across.is_some() {
                let ends = [names.first(), names.last()].map(|s| s.map_or(0., |s| d.width(s, &ix) / 2.));
                stick_out(&mut room, ends, g.x.reversed, t);
            } else if let Some(own) = dates.as_ref().filter(|_| x_turn == 0.) {
                // Only the last one that is written, which may be far from the end.
                let long = a.w - room[0] - room[1];
                let step = own.step((x_long + ix.t * 0.7) as f64 / long.max(1.) as f64 * own.count);
                if let Some((at, s)) = own.marks(step).last() {
                    let place = if g.from_the_axis() { at / (own.count - 1.).max(1.) } else { (at + 0.5) / own.count };
                    stick_out(&mut room, [0., d.width(s, &ix) / 2. - (1. - place as f32) * long], g.x.reversed, t);
                }
            }
            // The first one, or the last one, sticks out.
            if x_turn != 0. {
                let side = &mut room[((x_turn > 0.) == xe) as usize];
                *side = side.max((x_long * cs - band / 2.).min(a.w * 0.25));
            }
        }
    }
    // The title and the names may leave less height than it seemed: then, fewer marks.
    let high = a.h - room[2] - room[3];
    for (k, e) in [(0, ye), (1, y2e)] {
        let fit = (high / (iv[k].t * 1.9)).clamp(1., 10.) as f64;
        if !horizontal && !texts[k].is_empty() && fit < marks[k] {
            scales[k] = scale_of(k, fit);
            texts[k] = texts_of(k, &scales[k]);
            if k == 1 || inside(&g.y, y_line).is_none() {
                room[e as usize] = room[e as usize].max(wide(d, &texts[k], &iv[k]));
            }
        }
    }
    let r = Area { x: a.x + room[0], y: a.y + room[2], w: a.w - room[0] - room[1], h: a.h - room[2] - room[3] };
    if r.w <= t || r.h <= t {
        return;
    }
    let p = Plot { r, horizontal };
    let (along, up) = (p.along(), p.up());
    look(d, &g.wall, [r.x, r.y, r.w, r.h], (None, None));
    d.region(Part::Wall, [r.x, r.y, r.w, r.h]);

    // Grid and texts of the values.
    let rule = |d: &mut D, k: f32, values: bool, color: Color| {
        let (a, b) = if values { (p.at(0., k * up), p.at(along, k * up)) } else { (p.at(k * along, 0.), p.at(k * along, up)) };
        d.line(a.0, a.1, b.0, b.1, 1., color);
    };
    // The main lines, which may let what is behind be seen. The veil is only that of the colour that was read.
    let main = |d: &mut D, k: f32, values: bool, x: &Axis| {
        let color = x.grid_color.unwrap_or(GRID_COLOR);
        let veil = x.grid_veil.filter(|v| mix(0xFFFFFF, v.0, v.1 as f64) == color);
        rule(d, k, values, veil.map_or(color, |v| v.0));
        if let (Some((color, alpha)), Some(Command::Line { x0, y0, x1, y1, thickness, .. })) = (veil, d.o.last()) {
            let contours = vec![(vec![(*x0, *y0), (*x1, *y1)], false)];
            let stroke = Some(crate::Stroke { thickness: *thickness, color, alpha, dash: Dash::Solid, cap: Default::default(), join: Default::default() });
            d.o.pop();
            d.o.push(Command::Figure(Box::new(Figure { contours, fill: None, stroke })));
        }
    };
    for k in [1, 0].into_iter().filter(|k| *k == 0 || second) {
        let (s, x) = (&scales[k], axis(k));
        let from = d.o.len();
        if x.minor_grid {
            s.minor().iter().for_each(|v| rule(d, s.at(*v), true, mix(0xFFFFFF, x.grid_color.unwrap_or(GRID_COLOR), 0.45)));
        }
        let marks = s.marks();
        if x.grid {
            marks.iter().for_each(|v| main(d, s.at(*v), true, x));
        }
        d.tag(from, Part::Grid(k + 1));
        let from = d.o.len();
        let (mut e, mut start) = if k == 0 { (ye, ye as u8 as f32) } else { (y2e, y2e as u8 as f32) };
        let line = y_line.filter(|_| k == 0);
        // The line and its little marks.
        if !x.hidden {
            let at = line.unwrap_or(if k == 0 { (g.y.at_end != g.x.reversed) as u8 as f32 } else { y2e as u8 as f32 });
            let color = match x.line {
                AxisLine::Color(c) => Some(c),
                AxisLine::Automatic => Some(LINE_COLOR),
                AxisLine::None => None,
            };
            if let Some(c) = color {
                rule(d, at, false, c);
            }
            let out = if at > 0.98 { 1. } else { -1. };
            let minor = if x.minor_marks == Marks::None { vec![] } else { s.minor() };
            for (m, v, long) in [(x.marks, &marks, 0.35), (x.minor_marks, &minor, 0.2)] {
                let (a, b) = reach(m, t * long);
                for v in v.iter().filter(|_| m != Marks::None) {
                    let (a, b) = (p.at(at * along + a * out, s.at(*v) * up), p.at(at * along + b * out, s.at(*v) * up));
                    d.line(a.0, a.1, b.0, b.1, 1., color.unwrap_or(LINE_COLOR));
                }
            }
        }
        if let Some(at) = inside(x, line) {
            (e, start) = (g.x.reversed, at);
        }
        let (ink, t) = (&iv[k], iv[k].t);
        let mut last = f32::MAX;
        for (v, text) in marks.iter().zip(&texts[k]) {
            let q = p.at(start * along, s.at(*v) * up);
            if horizontal {
                d.beside(text, q.0, q.1, ink, x.turn.unwrap_or(0.), e);
            } else if (q.1 - last).abs() >= t * 0.95 {
                // With the step of the file they may not fit: some are skipped.
                last = q.1;
                d.text(text, q.0 + if e { t * 0.4 } else { -t * 0.4 }, q.1 + t * 0.35, ink, !e as u8 as f32);
            }
        }
        d.tag(from, Part::Axis(k + 1));
    }
    // Those of the categories, or of the horizontal numbers.
    let below = d.o.len();
    let count = dates.as_ref().map_or(n as f64, |d| d.count);
    let band = (along as f64 / count) as f32;
    let slot = |i: usize| dates.as_ref().map_or(i as f64, |d| d.at.get(i).copied().unwrap_or(0.));
    // Where a category starts, and its middle.
    let begins = |at: f64| (at / count * along as f64) as f32;
    let flip = |c: f32| if g.x.reversed && !xy { along - c } else { c };
    let middle = |at: f64| flip(if edge { if count > 1. { (at / (count - 1.) * along as f64) as f32 } else { along / 2. } } else { begins(at + 0.5) });
    let center = |i: usize| middle(slot(i));
    let xpos = |s: &Series, i: usize| match &across {
        Some(x) => x.at(x_of(s, i)) * along,
        None => center(i),
    };
    let base_line = scales[0].at(scales[0].base());
    let (xe, start) = match inside(&g.x, x_line(&scales[0])) {
        Some(k) => (g.y.reversed, k),
        None => (xe, xe as u8 as f32),
    };
    let edge_y = r.y + r.h * (1. - start);
    let edge_x = r.x + r.w * start;
    let mut last_date: Option<f32> = None;
    if let Some(x) = &across {
        if g.x.minor_grid {
            x.minor().iter().for_each(|v| rule(d, x.at(*v), false, mix(0xFFFFFF, GRID_COLOR, 0.45)));
            d.tag(below, Part::Grid(0));
        }
        let texts = x.texts(g.x.format.as_deref(), false, by(&g.x));
        for (v, s) in x.marks().iter().zip(texts) {
            let from = d.o.len();
            if g.x.grid {
                main(d, x.at(*v), false, &g.x);
                d.tag(from, Part::Grid(0));
            }
            if shown(&g.x) {
                let from = d.o.len();
                d.beside(&s, r.x + x.at(*v) * along, edge_y, &ix, x_turn, xe);
                d.tag(from, Part::Axis(0));
            }
        }
    } else if let Some(own) = &dates {
        let need = if horizontal { ix.t * 1.3 } else if x_turn == 0. { x_long + ix.t * 0.7 } else { ix.t * 1.15 / x_turn.to_radians().sin().abs().max(0.01) };
        for (at, s) in own.marks(own.step((need / band) as f64)) {
            let from = d.o.len();
            if g.x.grid {
                main(d, if edge { middle(at) } else { flip(begins(at)) } / along, false, &g.x);
                d.tag(from, Part::Grid(0));
            }
            // With the step of the file they may not fit.
            let c = middle(at);
            if !shown(&g.x) || last_date.is_some_and(|l: f32| (l - c).abs() < need * 0.9) {
                continue;
            }
            last_date = Some(c);
            let from = d.o.len();
            if horizontal {
                let (t, q) = (ix.t, p.at(c, 0.));
                d.text(&s, edge_x + if xe { t * 0.4 } else { -t * 0.4 }, q.1 + t * 0.35, &ix, !xe as u8 as f32);
            } else {
                d.beside(&s, r.x + c, edge_y, &ix, x_turn, xe);
            }
            d.tag(from, Part::Axis(0));
        }
    } else {
        if g.x.grid {
            let every = (n / MAX_MARKS).max(1);
            // Between the names, or on them if they are on the marks.
            let steps = if edge { (n - 1).max(1) } else { n };
            (0..=steps).step_by(every).for_each(|i| main(d, i as f32 / steps as f32, false, &g.x));
            d.tag(below, Part::Grid(0));
        }
        let from = d.o.len();
        if let Some(own) = &table {
            let head = r.y + r.h;
            let brk = ((ix.t * 2. / band).ceil() as usize).max(1);
            for i in (0..n).step_by(brk) {
                let s = d.crop(&cats[i], &ix, band * brk as f32 * 0.96);
                d.text(&s, r.x + center(i), head + ix.t * 1.1, &ix, 0.5);
            }
            d.tag(from, Part::Axis(0));
            let from = d.o.len();
            own.draw(d, g, (r.x, band, n), (head, head + level, head + level + deeper), &center);
            d.tag(from, Part::Table);
        } else if !shown(&g.x) {
        } else if horizontal {
            let t = ix.t;
            let brk = ((t * 1.1 / band).ceil() as usize).max(1);
            for i in (0..n).step_by(brk) {
                let s = d.crop(&cats[i], &ix, names_deep - t * 0.4);
                let q = p.at(center(i), 0.);
                d.text(&s, edge_x + if xe { t * 0.4 } else { -t * 0.4 }, q.1 + t * 0.35, &ix, !xe as u8 as f32);
            }
        } else if let Some(lines) = &lines {
            for (i, s) in lines.iter().enumerate() {
                let s = crop_lines(d, s, &ix, band);
                d.beside(&s, r.x + center(i), edge_y, &ix, 0., xe);
            }
        } else {
            let sn = x_turn.to_radians().sin().abs();
            let flat = x_long + ix.t * 0.3;
            let brk = if x_turn == 0. { flat.min(ix.t * 9.) } else { flat.min(ix.t * 1.15 / sn.max(0.01)) };
            let brk = ((brk / band).ceil() as usize).max(1);
            for i in (0..n).step_by(brk) {
                let s = d.crop(&cats[i], &ix, if x_turn == 0. { band * brk as f32 * 0.98 } else { x_long + 0.1 });
                d.beside(&s, r.x + center(i), edge_y, &ix, x_turn, xe);
            }
        }
        if table.is_none() {
            d.tag(from, Part::Axis(0));
        }
    }

    // The groups of the categories, with a line between each two.
    let from = d.o.len();
    if deeper > 0. {
        let ends = |a: usize, b: usize| {
            let half = if edge { along / (n - 1).max(1) as f32 } else { band } / 2.;
            let (p, q) = (center(a), center(b));
            ((p.min(q) - half).max(0.), (p.max(q) + half).min(along))
        };
        // From the plot area outwards.
        let out = if xe && table.is_none() { -1. } else { 1. };
        let sides = if horizontal { (edge_x, -out) } else { (if table.is_some() { r.y + r.h } else { edge_y }, out) };
        for (k, spans) in levels.iter().enumerate() {
            let from = names_deep + level * k as f32;
            let mut last: Option<f32> = None;
            for (a, b, name) in spans {
                let (c0, c1) = ends(*a, *b);
                // Too many to be told apart.
                if last.is_some_and(|l| (c1 - l).abs() < 3.) {
                    continue;
                }
                last = Some(c1);
                let mid = sides.0 + sides.1 * (from + level * 0.5);
                let far = sides.0 + sides.1 * (from + level);
                for c in [c0, c1] {
                    if horizontal {
                        d.line(sides.0, r.y + r.h - c, far, r.y + r.h - c, 1., LINE_COLOR);
                    } else {
                        d.line(r.x + c, sides.0, r.x + c, far, 1., LINE_COLOR);
                    }
                }
                let name = d.crop(name, &ix, c1 - c0 - ix.t * 0.3);
                let c = (c0 + c1) / 2.;
                if horizontal {
                    d.vertical(&name, mid + ix.t * 0.35, r.y + r.h - c, &ix);
                } else {
                    d.text(&name, r.x + c, mid + ix.t * 0.35, &ix, 0.5);
                }
            }
        }
    }

    d.tag(from, Part::Axis(0));

    // Along an axis in the middle they go over the bars that cross it, not under them.
    let over = if 0. < start && start < 1. { d.hold(below) } else { Default::default() };

    // What leaves the area because of the limits of the axes is cut.
    let limited = |a: &Axis| a.min.is_some() || a.max.is_some();
    let cut = limited(&g.x) && (xy || dates.is_some()) || limited(&g.y) || second && limited(&g.y2) || g.series().any(|s| !s.trends.is_empty());
    if cut {
        d.o.push(Command::Clip { x: r.x - 1., y: r.y - 1., w: r.w + 2., h: r.h + 2. });
    }
    let mut first = 0;
    let mut groups: Vec<(usize, usize)> = g.groups.iter().enumerate().map(|(i, q)| {
        first += q.series.len();
        (i, first - q.series.len())
    }).collect();
    // Lines are painted on top of bars and areas, and the second axis on top of the first.
    groups.light_sort_by_key(|(i, _)| {
        let q = &g.groups[*i];
        let k = match q.kind {
            Kind::Area => 0,
            Kind::Bars { .. } => 1,
            _ => 2,
        };
        (k, q.secondary)
    });
    let mut labels: Vec<Written> = vec![];
    let plain = d.ink(&g.font, &g.font, 1., false);
    // Bars of the same axis share the room of the category.
    let slots = |q: &Group| if q.grouping == Grouping::No { q.series.len() } else { 1 };
    let total = |second: bool| g.groups.iter().filter(|q| matches!(q.kind, Kind::Bars { .. }) && q.secondary == second).map(slots).sum::<usize>().max(1);
    let mut used = [0; 2];
    for (gi, first) in groups {
        let q = &g.groups[gi];
        let side = q.secondary as usize;
        let s_axis = &scales[side];
        let up_to = |v: f64| s_axis.at(v) * up;
        let base = up_to(s_axis.base());
        if q.kind == Kind::Stock {
            let from = d.o.len();
            stock(d, q, &p, band, &center, &up_to);
            d.tag(from, Part::Series(first));
        } else if across.is_none() && (q.drops || q.spans || q.candles) {
            joined(d, q, &data[gi], &p, (band, base), &center, &up_to);
        }
        if !q.links.is_empty() {
            let half = band / (1. + q.gap as f32 / 100.) / 2.;
            for i in 0..q.links.len().min(n).saturating_sub(1).min(2_000) {
                let v = up_to(q.links[i]);
                let side = if g.x.reversed { -half } else { half };
                let (a, b) = (p.at(center(i) + side, v), p.at(center(i + 1) - side, v));
                d.line(a.0, a.1, b.0, b.1, 1f32.max(d.t * 0.08), 0x7F7F7F);
            }
        }
        for (on, s) in q.series.iter().enumerate() {
            let c = color_of(g, s, first + on);
            let v = &data[gi][on];
            let own_color = |i: usize| {
                s.point_color(i).unwrap_or_else(|| if q.vary && q.series.len() == 1 && s.color.is_none() { g.palette(i) } else { c })
            };
            // Where the labels and the error bars of each point go: along, and from where to where.
            let mut tops: Vec<(usize, f32, f32, f32)> = vec![];
            let extras = s.labels.any() || !s.point_labels.is_empty() || !s.errors.is_empty();
            match q.kind {
                Kind::Bars { .. } => {
                    let m = total(q.secondary) as f32;
                    let overlap = if q.grouping == Grouping::No { q.overlap as f32 / 100. } else { 0. };
                    let thick = band / (m - (m - 1.) * overlap + q.gap as f32 / 100.).max(0.1);
                    let step = thick * (1. - overlap);
                    let k = used[side] + if q.grouping == Grouping::No { on } else { 0 };
                    let begin = (band - thick - step * (m - 1.)) / 2. + k as f32 * step;
                    let wide = thick.max(0.6);
                    let mut last = (f32::MIN, 0., 0.);
                    // Where the last one goes, with those of before that it makes a single one with.
                    let mut run: Option<([f32; 4], u32)> = None;
                    // Bars this thin are drawn wider, each over the next. Their edge is not seen, but for that of the long ones.
                    let strip = thick < 0.6 && (s.edge.is_none() || !p.horizontal);
                    for (i, u) in v.iter().enumerate() {
                        let Some((u, w)) = u else { continue };
                        let c0 = if g.x.reversed { along - (begins(slot(i)) + begin) - wide } else { begins(slot(i)) + begin };
                        let (v0, v1) = (if *u == 0. { base } else { up_to(*u) }, up_to(*w));
                        let (lo, hi) = (v0.min(v1), v0.max(v1));
                        // Many bars on the same dots: those hidden by the last one are not drawn.
                        if (c0 - last.0).abs() < 0.2 && lo >= last.1 && hi <= last.2 {
                            continue;
                        }
                        last = (c0, lo, hi);
                        let (a, b) = (p.at(c0, lo), p.at(c0 + wide, hi));
                        let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (b.0 - a.0).abs(), (b.1 - a.1).abs());
                        let mut from = d.o.len();
                        if !s.is_hollow(i) {
                            let color = own_color(i);
                            let mut at = [c0, c0 + wide, lo, hi];
                            if let Some((r, _)) = run.filter(|(r, k)| strip && *k == color && (r[2], r[3]) == (lo, hi) && c0 <= r[1] && c0 + wide >= r[0]) {
                                d.o.pop();
                                from -= 1;
                                (at[0], at[1]) = (at[0].min(r[0]), at[1].max(r[1]));
                            }
                            let (a, b) = (p.at(at[0], lo), p.at(at[1], hi));
                            d.o.push(Command::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), color });
                            run = Some((at, color));
                        }
                        // Around thousands of them there would be nothing else.
                        if let Some(c) = s.edge.filter(|_| w > 3. && h > 0.) {
                            d.o.extend(crate::frame(x, y, w, h, 0.75, c));
                        }
                        d.tag(from, Part::Point(first + on, i));
                        if extras {
                            tops.push((i, c0 + wide / 2., v0, v1));
                        }
                    }
                }
                Kind::Area => {
                    let pts: Vec<(usize, f64, f64)> = v.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p.0, p.1))).collect();
                    if pts.len() > 1 && !s.hollow {
                        let floor = |v: f64| if v == 0. { base } else { up_to(v) };
                        let mut o: Vec<_> = pts.iter().map(|k| p.at(center(k.0), up_to(k.2))).collect();
                        o.extend(pts.iter().rev().map(|k| p.at(center(k.0), floor(k.1))));
                        let c = if q.grouping == Grouping::No && q.series.len() > 1 { mix(0xFFFFFF, c, 0.8) } else { c };
                        d.o.push(Command::Polygon { points: o, color: c });
                        d.tag(d.o.len() - 1, Part::Series(first + on));
                    }
                    if extras {
                        tops.extend(pts.iter().map(|k| (k.0, center(k.0), up_to(k.1), up_to(k.2))));
                    }
                }
                Kind::Bubbles => {
                    let most = g.groups.iter().filter(|q| q.kind == Kind::Bubbles).flat_map(|q| q.series.iter().flat_map(|s| &s.sizes)).copied().fold(0., f64::max);
                    let full = r.w.min(r.h) * 0.125;
                    // The big ones first, so they do not hide the others.
                    let size = |i: usize| s.sizes.get(i).copied().unwrap_or(1.);
                    let mut order: Vec<usize> = (0..v.len()).filter(|i| v[*i].is_some() && size(*i) > 0.).collect();
                    ooxml::light_sort::sort_positions(&mut order, &mut |a, b| size(b).total_cmp(&size(a)));
                    for i in order {
                        let Some((_, w)) = v[i] else { continue };
                        let k = if most > 0. { full * (size(i) / most).sqrt() as f32 } else { full };
                        let (cx, cy) = p.at(xpos(s, i), up_to(w));
                        let sides = (k as usize * 2).clamp(12, 60);
                        let points = (0..sides).map(|j| (cx + k * (j as f32 * TAU / sides as f32).cos(), cy + k * (j as f32 * TAU / sides as f32).sin())).collect();
                        let stroke = Some(crate::Stroke { thickness: 1., color: 0xFFFFFF, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() });
                        d.o.push(Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(own_color(i), 0.75)), stroke })));
                        d.tag(d.o.len() - 1, Part::Point(first + on, i));
                        if extras {
                            tops.push((i, xpos(s, i), up_to(w), up_to(w)));
                        }
                    }
                }
                _ => {
                    let point = |i: usize, w: f64| p.at(xpos(s, i), up_to(w));
                    let from = d.o.len();
                    line(d, g, q, (s, first + on), v, c, &own_color, &point);
                    d.tag(from, Part::Series(first + on));
                    if q.kind != Kind::Stock {
                        let seen = |p: &(f32, f32)| p.0 >= r.x - 1. && p.0 <= r.x + r.w + 1. && p.1 >= r.y - 1. && p.1 <= r.y + r.h + 1.;
                        d.dots(first + on, v.iter().enumerate().filter_map(|(i, w)| Some((i, point(i, (*w)?.1)))).filter(|x| seen(&x.1)));
                    }
                    if extras {
                        tops.extend(v.iter().enumerate().filter_map(|(i, w)| w.map(|w| (i, xpos(s, i), up_to(w.1), up_to(w.1)))));
                    }
                }
            }
            let from = d.o.len();
            for e in &s.errors {
                let thin = 1f32.max(t * 0.09);
                let color = e.color.unwrap_or(GRAY);
                let cap = if e.cap { t * 0.25 } else { 0. };
                let values = s.values.iter().flatten().copied();
                let r = if e.horizontal { Reach::new(e, s.xs.iter().copied()) } else { Reach::new(e, values) };
                for (i, at, _, v1) in tops.iter().take(5_000) {
                    let (a, b) = match (&across, e.horizontal, v[*i]) {
                        (Some(x), true, _) => {
                            let (lo, hi) = r.of(*i, x_of(s, *i));
                            (p.at(x.at(x_of(s, *i) - lo) * along, *v1), p.at(x.at(x_of(s, *i) + hi) * along, *v1))
                        }
                        (_, false, Some((_, w))) => {
                            let (lo, hi) = r.of(*i, s.values[*i].unwrap_or(0.));
                            (p.at(*at, up_to(w - lo)), p.at(*at, up_to(w + hi)))
                        }
                        _ => continue,
                    };
                    d.line(a.0, a.1, b.0, b.1, thin, color);
                    let flat = e.horizontal != horizontal;
                    for (k, on) in [(a, e.minus), (b, e.plus)] {
                        if cap > 0. && on {
                            if flat {
                                d.line(k.0, k.1 - cap, k.0, k.1 + cap, thin, color);
                            } else {
                                d.line(k.0 - cap, k.1, k.0 + cap, k.1, thin, color);
                            }
                        }
                    }
                }
            }
            d.tag(from, Part::Errors(first + on));
            if s.labels.any() || !s.point_labels.is_empty() {
                let format = Some(axis(side).format.as_deref().filter(|_| !pct[side]).unwrap_or("General"));
                let writer = Writer { by: if pct[side] { 1. } else { by(axis(side)) }, ..Writer::new(s, format) };
                let inks = Inks::new(d, s, &g.font);
                let stacked = q.grouping != Grouping::No && q.kind.stacks();
                let mut last = [f32::MIN; 4];
                for (i, at, v0, v1) in tops {
                    if d.labels == 0 {
                        break;
                    }
                    if dates.is_some() && !(-0.5..=along + 0.5).contains(&at) {
                        continue;
                    }
                    if v[i].is_some_and(|w| !s_axis.holds(w.1)) {
                        continue;
                    }
                    let text = writer.text(s, i, s.values[i], None);
                    if text.is_empty() {
                        continue;
                    }
                    let l = s.point_labels.iter().find(|p| p.0 == i).and_then(|p| p.1.as_ref()).unwrap_or(&s.labels);
                    let bar = matches!(q.kind, Kind::Bars { .. });
                    let usual = match q.kind {
                        Kind::Bars { .. } if !stacked => LabelPos::Outside,
                        Kind::Bars { .. } | Kind::Area | Kind::Bubbles => LabelPos::Center,
                        // As Office does when the file does not say.
                        _ => LabelPos::Right,
                    };
                    let pos = l.pos.unwrap_or(usual);
                    let ink = inks.of(i);
                    let t = ink.t;
                    let (w, high) = d.size(&text, ink);
                    let more = (high - t) / 2.;
                    let sign = if v1 < v0 { -1. } else { 1. };
                    // Centre of the label.
                    let half = if horizontal { w / 2. } else { t * 0.4 + more };
                    let gap = t * 0.35 + half;
                    let (mut x, mut y) = match pos {
                        LabelPos::Center | LabelPos::Best if bar || q.kind == Kind::Area => p.at(at, (v0 + v1) / 2.),
                        LabelPos::InsideEnd => p.at(at, v1 - sign * gap),
                        LabelPos::InsideBase => p.at(at, v0 + sign * gap),
                        LabelPos::Outside => p.at(at, v1 + sign * gap),
                        _ => p.at(at, v1),
                    };
                    match pos {
                        LabelPos::Top => y -= t * 0.9 + more,
                        LabelPos::Bottom => y += t * 0.9 + more,
                        LabelPos::Left => x -= w / 2. + t * 0.6,
                        LabelPos::Right => x += w / 2. + t * 0.6,
                        _ => {}
                    }
                    let inside = matches!(pos, LabelPos::Center | LabelPos::InsideEnd | LabelPos::InsideBase | LabelPos::Best) && (bar || matches!(q.kind, Kind::Area | Kind::Bubbles));
                    // One on top of another would not be read.
                    let b = [x - w / 2., y - high * 0.5, x + w / 2., y + high * 0.5];
                    if b[0] < last[2] && b[2] > last[0] && b[1] < last[3] && b[3] > last[1] {
                        continue;
                    }
                    last = b;
                    d.labels -= 1;
                    labels.push((text, x, y, w, if inside { inks.inside(i, own_color(i)) } else { ink.clone() }, Part::Label(first + on, i)));
                }
            }
            if !s.trends.is_empty() {
                let from = d.o.len();
                trends(d, (s, first + on), c, &across, (&p, s_axis), &center, (n, dates.as_ref()), &mut labels, &plain);
                d.tag(from, Part::Trend(first + on));
            }
        }
        if matches!(q.kind, Kind::Bars { .. }) {
            used[side] += slots(q);
        }
    }
    if cut {
        d.o.push(Command::EndClip);
    }
    // The line of the categories, at zero.
    let from = d.o.len();
    if !g.x.hidden {
        let color = match g.x.line {
            AxisLine::Color(c) => Some(c),
            AxisLine::Automatic => Some(LINE_COLOR),
            AxisLine::None => None,
        };
        if let Some(c) = color {
            rule(d, base_line, true, c);
        }
        let out = if base_line > 0.98 { 1. } else { -1. };
        let places = |minor: bool| -> Vec<f32> {
            match &across {
                Some(x) => if minor { x.minor() } else { x.marks() }.iter().map(|v| x.at(*v) * along).collect(),
                None if dates.is_some() => {
                    let place = |at: f64| if edge { middle(at) } else { flip(begins(at)) };
                    dates.iter().flat_map(|d| if minor { d.minor() } else { d.marks(d.step((x_long.max(t) / band) as f64)).into_iter().map(|m| m.0).collect() }).map(place).collect()
                }
                None if minor => vec![],
                None => {
                    let k = if edge { (n - 1).max(1) } else { n };
                    (0..=k).step_by((n / MAX_MARKS).max(1)).map(|i| i as f32 / k as f32 * along).collect()
                }
            }
        };
        for (m, minor) in [(g.x.marks, false), (g.x.minor_marks, true)].into_iter().filter(|m| m.0 != Marks::None) {
            let (a, b) = reach(m, t * if minor { 0.2 } else { 0.35 });
            for x in places(minor) {
                let (a, b) = (p.at(x, base_line * up + a * out), p.at(x, base_line * up + b * out));
                d.line(a.0, a.1, b.0, b.1, 1., color.unwrap_or(LINE_COLOR));
            }
        }
    }
    d.tag(from, Part::Axis(0));
    d.put_back(over);
    for (s, x, y, _, ink, part) in labels {
        let from = d.o.len();
        d.block(&s, x, y, &ink, 0.5);
        d.tag(from, part);
    }
}

/// A line with its marks.
#[allow(clippy::too_many_arguments)]
fn line(d: &mut D, g: &Chart, q: &Group, (s, nth): (&Series, usize), v: &[Option<(f64, f64)>], c: Color, own: &impl Fn(usize) -> Color, at: &impl Fn(usize, f64) -> (f32, f32)) {
    let wide = d.stroke_of(s);
    // A single point would not be seen, unless there was no line to see either.
    let alone = v.len() <= 1 && (s.line || s.marker.is_none());
    let marks = q.markers || q.kind == Kind::Dispersion && !s.line && s.marker.is_none() || alone;
    let lone = alone && s.marker.is_none_or(|m| m.symbol == Symbol::None);
    let marked = marks || s.marker.is_some();
    let mut dots: Vec<(usize, (f32, f32))> = Vec::with_capacity(if marked { v.len() } else { 0 });
    let show = |i: usize, p: Option<(f64, f64)>| match p {
        Some(p) => Some(at(i, p.1)),
        None if g.blanks == Blanks::Zero => Some(at(i, 0.)),
        None => None,
    };
    if s.line {
        // Without anything special, each stretch on its own; two points on the same dot are one.
        let stepped = q.step != Step::No && matches!(q.kind, Kind::Lines | Kind::Dispersion);
        let plain = !s.dashed && !s.smooth && !stepped;
        let one_color = s.point_colors.is_empty();
        let gap = g.blanks != Blanks::Span;
        let mut runs: Vec<Vec<(f32, f32)>> = vec![vec![]];
        let mut ant: Option<(f32, f32)> = None;
        for (i, p) in v.iter().enumerate() {
            let Some(p) = show(i, *p) else {
                if gap && i < s.values.len() {
                    ant = None;
                    runs.push(vec![]);
                }
                continue;
            };
            if marked {
                dots.push((i, p));
            }
            if plain && !one_color {
                if let Some(a) = ant {
                    if near(a, p) {
                        continue;
                    }
                    d.line(a.0, a.1, p.0, p.1, wide, own(i));
                }
            } else if let Some(r) = runs.last_mut() {
                r.push(p);
            }
            ant = Some(p);
        }
        runs.iter_mut().for_each(thin);
        if plain {
            for r in runs {
                let mut ant = None;
                for p in r {
                    match ant {
                        Some((x, y)) if near((x, y), p) => continue,
                        Some((x, y)) => d.line(x, y, p.0, p.1, wide, c),
                        None => {}
                    }
                    ant = Some(p);
                }
            }
        } else {
            let runs = runs.into_iter().filter(|r| r.len() > 1).map(|r| (if stepped { steps(&r, q.step) } else if s.smooth { curve(&r) } else { r }, false)).collect();
            d.path(runs, wide, c, if s.dashed { Dash::Dashed } else { Dash::Solid });
        }
    } else if marked {
        dots.extend(v.iter().enumerate().filter_map(|(i, p)| Some((i, show(i, *p)?))));
    }
    if marked {
        let dot = Series { marker: Some(Marker { symbol: Symbol::Circle, ..Default::default() }), ..Default::default() };
        let mut ant = (f32::MIN, f32::MIN);
        for (i, p) in dots {
            if near(ant, p) {
                continue;
            }
            ant = p;
            d.mark((if lone { &dot } else { s }, nth), marks, i, p, own(i));
        }
    }
}

/// How near two points are for what is drawn at them to be one.
const NEAR: f32 = 0.3;
fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < NEAR && (a.1 - b.1).abs() < NEAR
}

/// Leaves, of the points that follow each other on the same upright line, the first, the highest, the
/// lowest and the last: a line through them all covers the same.
fn thin(v: &mut Vec<(f32, f32)>) {
    let (mut i, mut kept) = (0, 0);
    while i < v.len() {
        let x = v[i].0;
        let n = 1 + v[i + 1..].iter().take_while(|p| (p.0 - x).abs() < NEAR).count();
        let (mut low, mut high) = (i, i);
        for k in i..i + n {
            if v[k].1 < v[low].1 {
                low = k;
            }
            if v[k].1 > v[high].1 {
                high = k;
            }
        }
        let end = i + n - 1;
        let mut last = None;
        for k in [i, low.min(high), low.max(high), end] {
            if last != Some(k) {
                v[kept] = v[k];
                kept += 1;
            }
            last = Some(k);
        }
        i = end + 1;
    }
    v.truncate(kept);
}

/// A line that goes from each point to the next by steps.
fn steps(p: &[(f32, f32)], how: Step) -> Vec<(f32, f32)> {
    let mut o = Vec::with_capacity(p.len() * 3);
    o.extend(p.first());
    for w in p.windows(2) {
        let (a, b) = (w[0], w[1]);
        match how {
            Step::No => {}
            Step::Start => o.push((b.0, a.1)),
            Step::End => o.push((a.0, b.1)),
            Step::CenterX => o.extend([((a.0 + b.0) / 2., a.1), ((a.0 + b.0) / 2., b.1)]),
            Step::CenterY => o.extend([(a.0, (a.1 + b.1) / 2.), (b.0, (a.1 + b.1) / 2.)]),
        }
        o.push(b);
    }
    o
}

/// The lines from the points of a category to the axis and to one another, and the bars from the
/// first series to the last one.
fn joined(d: &mut D, q: &Group, data: &[Vec<Option<(f64, f64)>>], p: &Plot, (band, base): (f32, f32), center: &dyn Fn(usize) -> f32, up_to: &dyn Fn(f64) -> f32) {
    let thin = 1f32.max(d.t * 0.08);
    let half = (band * 0.2).max(0.5);
    let bodies = q.candles && data.len() > 1;
    let mut last = f32::MIN;
    for i in 0..num_cats(q) {
        let at = |s: &Vec<Option<(f64, f64)>>| s.get(i).copied().flatten().map(|v| v.1);
        let (lo, hi) = data.iter().filter_map(at).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        let c = center(i);
        // Thousands of them on the same dots are one.
        if lo > hi || (c - last).abs() < 0.3 {
            continue;
        }
        last = c;
        let mut l = |a: f32, b: f32| {
            let (a, b) = (p.at(c, a), p.at(c, b));
            d.line(a.0, a.1, b.0, b.1, thin, 0x7F7F7F);
        };
        if q.drops {
            l(base, up_to(hi));
        }
        if q.spans && !q.drops {
            l(up_to(lo), up_to(hi));
        }
        if let (true, Some(a), Some(b)) = (bodies, at(&data[0]), at(&data[data.len() - 1])) {
            let (x, y) = (p.at(c - half, up_to(a)), p.at(c + half, up_to(b)));
            let (x0, y0, w, h) = (x.0.min(y.0), x.1.min(y.1), (x.0 - y.0).abs(), (x.1 - y.1).abs().max(1.));
            d.o.push(Command::Rect { x: x0, y: y0, w, h, color: if b >= a { 0xFFFFFF } else { 0x404040 } });
            d.o.extend(crate::frame(x0, y0, w, h, thin, 0x404040));
        }
    }
}

/// A smooth line through the points.
fn curve(p: &[(f32, f32)]) -> Vec<(f32, f32)> {
    // With so many points the stretches are too short for the curve to be seen.
    if p.len() < 3 || p.len() > 2_000 {
        return p.to_vec();
    }
    let mut o = Vec::with_capacity(p.len() * 8);
    o.push(p[0]);
    let length = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    for i in 0..p.len() - 1 {
        let (a, b, c, d) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(p.len() - 1)]);
        // Each end pulls a sixth of the way between its neighbours, but not more than half of the
        // stretch: next to a much longer one, the line would come back on itself.
        let half = length(b, c) / 2.;
        let most = length(a, c).max(length(b, d)) / 6.;
        let pull = if most > half { half / most } else { 1. } / 6.;
        let (e, f) = ((b.0 + (c.0 - a.0) * pull, b.1 + (c.1 - a.1) * pull), (c.0 - (d.0 - b.0) * pull, c.1 - (d.1 - b.1) * pull));
        let steps = ((length(b, e) + length(e, f) + length(f, c)) / 3.).clamp(2., 32.) as usize;
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            let u = 1. - t;
            let at = |b: f32, e: f32, f: f32, c: f32| u * u * u * b + 3. * u * u * t * e + 3. * u * t * t * f + t * t * t * c;
            o.push((at(b.0, e.0, f.0, c.0), at(b.1, e.1, f.1, c.1)));
        }
    }
    o
}

/// The bars of the stock market: from low to high, with the opening and the closing.
fn stock(d: &mut D, q: &Group, p: &Plot, band: f32, center: &dyn Fn(usize) -> f32, up_to: &dyn Fn(f64) -> f32) {
    let n = num_cats(q);
    let four = q.series.len() >= 4;
    let thin = 1f32.max(d.t * 0.1);
    let half = (band * 0.2).clamp(1., d.t * 0.8);
    let dark = 0x404040;
    for i in 0..n {
        let v = |k: usize| q.series.get(k).and_then(|s| s.values.get(i).copied().flatten());
        let all = || (0..q.series.len().min(4)).filter_map(v);
        let (lo, hi) = all().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        if lo > hi {
            continue;
        }
        let c = center(i);
        let l = |d: &mut D, a: (f32, f32), b: (f32, f32)| d.line(a.0, a.1, b.0, b.1, thin, dark);
        l(d, p.at(c, up_to(lo)), p.at(c, up_to(hi)));
        let close = v(if four { 3 } else { 2 });
        let open = if four { v(0) } else { None };
        match (open, close) {
            (Some(o), Some(k)) if q.candles => {
                let (a, b) = (up_to(o.min(k)), up_to(o.max(k)));
                let (x, y) = (p.at(c - half, a), p.at(c + half, b));
                let (x0, y0, w, h) = (x.0.min(y.0), x.1.min(y.1), (x.0 - y.0).abs(), (x.1 - y.1).abs().max(1.));
                d.o.push(Command::Rect { x: x0, y: y0, w, h, color: if k >= o { 0xFFFFFF } else { dark } });
                d.o.extend(crate::frame(x0, y0, w, h, thin, dark));
            }
            _ => {
                if let Some(o) = open {
                    l(d, p.at(c - half, up_to(o)), p.at(c, up_to(o)));
                }
                if let Some(k) = close {
                    l(d, p.at(c, up_to(k)), p.at(c + half, up_to(k)));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn trends(d: &mut D, (s, nth_series): (&Series, usize), c: Color, across: &Option<Scale>, (p, y): (&Plot, &Scale), center: &dyn Fn(usize) -> f32, (n, dates): (usize, Option<&Dates>), labels: &mut Vec<Written>, ink: &Ink) {
    let day = |i: usize| dates.and_then(|d| d.days.get(i).copied()).unwrap_or(i as f64 + 1.);
    let points: Vec<(f64, f64)> = s.values.iter().enumerate().filter_map(|(i, v)| Some((if across.is_some() { x_of(s, i) } else { day(i) }, (*v)?))).collect();
    let (along, up) = (p.along(), p.up());
    // Categories are at 1, 2, 3…
    let next = if dates.is_some() { n - 1 } else { 1 };
    let (c0, c1) = (center(0), if n > 1 { center(next) } else { center(0) + along });
    let (x0, long) = (day(0), if n > 1 && day(next) > day(0) { day(next) - day(0) } else { 1. });
    // Half a category more at each side.
    let ends = (day(0) - 0.5, day(n - 1) + 0.5);
    let place = |x: f64| match across {
        Some(a) => a.at(x) * along,
        None => c0 + ((x - x0) / long) as f32 * (c1 - c0),
    };
    for (nth, t) in s.trends.iter().enumerate() {
        let color = t.color.unwrap_or(c);
        let wide = (d.t * 0.14).max(1.2);
        let mut label = vec![];
        let line: Vec<(f64, f64)> = if let TrendKind::Moving(k) = t.kind {
            let mut v = points.clone();
            v.light_sort_by(|a, b| a.0.total_cmp(&b.0));
            moving(&v, k as usize)
        } else if t.kind == TrendKind::Mean {
            let mean = points.iter().map(|p| p.1).sum::<f64>() / points.len().max(1) as f64;
            let (a, b) = across.map_or(ends, |a| (a.v0, a.v1));
            if points.is_empty() { vec![] } else { vec![(a, mean), (b, mean)] }
        } else {
            let Some(f) = Fit::new(t, &points) else { continue };
            if t.equation {
                label.push(f.equation());
            }
            if t.r2 {
                label.push(f.r2_text());
            }
            let (a, b) = points.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q.0), m.1.max(q.0)));
            // Only what can be seen.
            let (from, to) = across.map_or(ends, |a| (a.v0, a.v1));
            let (a, b) = ((a - t.backward).max(from), (b + t.forward).min(to));
            let steps = if t.kind == TrendKind::Linear && y.log.is_none() && across.is_none_or(|a| a.log.is_none()) { 1 } else { 80 };
            (0..=steps).map(|i| a + (b - a) * i as f64 / steps as f64).filter_map(|x| Some((x, f.at(x)?))).collect()
        };
        let pts: Vec<(f32, f32)> = line.iter().map(|q| p.at(place(q.0), y.at(q.1) * up)).collect();
        let last = pts.last().copied();
        d.path(vec![(pts, false)], wide, color, Dash::Points);
        if let Some((x, yy)) = last.filter(|_| !label.is_empty()) {
            let text = label.join("   ");
            let (w, t) = (d.width(&text, ink), ink.t);
            let r = &p.r;
            let x = (x - w / 2.).clamp(r.x + w / 2., (r.x + r.w - w / 2.).max(r.x + w / 2.));
            let yy = (yy - t * 0.8 - nth as f32 * t * 1.2).min(r.y + r.h - t * 0.4).max(r.y + t);
            labels.push((text, x, yy - t * 0.35, w, ink.clone(), Part::Trend(nth_series)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A short stretch between long ones hardly comes back on itself.
    #[test]
    fn smooth_lines_do_not_make_loops() {
        let p = [(0., 100.), (100., 0.), (110., 30.), (400., 0.)];
        let v = curve(&p);
        assert!(p.iter().all(|q| v.iter().any(|w| (w.0 - q.0).abs() < 0.01 && (w.1 - q.1).abs() < 0.01)));
        // It may swell a little where it is steep.
        let back = v.iter().filter(|w| w.1 < 30. && w.0 > 90.).fold((0f32, 0f32), |(far, most), w| (far.max(w.0), most.max(far - w.0))).1;
        assert!(back < 3., "{back} {v:?}");
    }

    #[test]
    fn a_line_through_many_points_goes_as_far_with_few() {
        let v: Vec<(f32, f32)> = (0..50_000).map(|i| (i as f32 * 0.01, ((i * 7919) % 10_007) as f32 * 0.02)).collect();
        let mut few = v.clone();
        thin(&mut few);
        assert!(few.len() <= 4 * 1700 && few.first() == v.first() && few.last() == v.last(), "{}", few.len());
        assert!(few.windows(2).all(|w| w[0].0 < w[1].0));
        for k in 0..50 {
            let far = |p: &[(f32, f32)]| p.iter().filter(|p| (p.0 / 10.) as usize == k).fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            let (a, b) = (far(&v), far(&few));
            assert!((a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5, "{a:?} {b:?}");
        }
        // Those that are apart stay, and nothing goes wrong with none or with what is not a number.
        for v in [vec![], vec![(1., 1.)], vec![(0., 0.), (1., 5.), (2., 1.)], vec![(0., 1.), (0.1, 3.), (0.2, 0.), (0.25, 2.)]] {
            let mut same = v.clone();
            thin(&mut same);
            assert_eq!(same, v);
        }
        thin(&mut vec![(f32::NAN, 0.), (0., f32::NAN), (f32::INFINITY, 1.)]);
    }

    #[test]
    fn deviations_are_measured_from_the_mean() {
        let e = |size| ErrorBars { horizontal: false, plus: true, minus: true, cap: true, size, color: None };
        let v = [1., 2., 3.];
        // Every point has the same bar, from 1 to 3.
        let dev = e(ErrorSize::Deviation(1.));
        let r = Reach::new(&dev, v.iter().copied());
        for (i, x) in v.iter().enumerate() {
            let (a, b) = r.of(i, *x);
            assert!((x - a - 1.).abs() < 1e-9 && (x + b - 3.).abs() < 1e-9, "{i}: {a} {b}");
        }
        let fixed = e(ErrorSize::Fixed(0.5));
        assert_eq!(Reach::new(&fixed, v.iter().copied()).of(2, 3.), (0.5, 0.5));
    }
}
