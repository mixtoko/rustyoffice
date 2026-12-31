//! Drawing charts from their stored data.
use crate::{Color, Command, Dash, Face, Figure, Fonts, Paint};
use ooxml::chart::{Axis, AxisLine, Bit, Blanks, Chart, ErrorBars, ErrorSize, Font, Group, Grouping, Kind, LabelPos, Labels, Look, Marker, Marks, Modern, Pos, Series, Step, Symbol, Ticks, TrendKind};
use ooxml::format::Format;
use ooxml::theme::mix;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;

mod axes;
mod dates;
pub mod fit;
mod net;
pub mod pick;
use pick::Part;
mod round;
mod solid;
mod surface;
mod titles;
pub use titles::{titles, titles_under, TitleAt, Which};
mod tree;
mod under;
pub use round::pie_slices;

const GRAY: Color = 0x595959;
const GRID_COLOR: Color = 0xD9D9D9;
/// Labels of the points of one chart: beyond this nobody could read them.
const MAX_LABELS: usize = 1_000;

/// Finished charts, the last ones used: one that did not change is not drawn again.
#[derive(Default)]
pub struct Cache {
    v: VecDeque<Entry>,
    cmds: usize,
}
struct Entry {
    chart: Chart,
    /// Width, height, what a point measures and the room left at the top.
    size: (f32, f32, f32, f32),
    /// The decimal sign is that of the language.
    language: &'static str,
    /// At the origin.
    cmds: Vec<Command>,
}
const MAX_KEPT: usize = 24;
const MAX_KEPT_CMDS: usize = 100_000;

struct D<'a> {
    o: Vec<Command>,
    f: &'a mut Fonts,
    /// Size of a text that does not say it, that everything else is in proportion to.
    t: f32,
    /// What a point (1/72 inch) measures.
    unit: f32,
    /// The largest letters that make sense in this chart.
    most: f32,
    labels: usize,
    titles: Vec<TitleAt>,
    /// What each thing is part of, only if somebody asks.
    log: Option<Box<pick::Log>>,
}
/// What comes out of drawing a chart.
struct Made {
    cmds: Vec<Command>,
    titles: Vec<TitleAt>,
    log: Option<Box<pick::Log>>,
}
/// How some texts are written.
#[derive(Clone)]
struct Ink {
    face: Arc<Face>,
    t: f32,
    color: Color,
}
#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl D<'_> {
    /// The letters of some texts: what they say, or else what the chart does. Titles are larger than
    /// the rest by `factor`, and `bold` if nobody says otherwise.
    fn ink(&mut self, own: &Font, all: &Font, factor: f32, bold: bool) -> Ink {
        let f = own.over(all);
        let size = own.size.map(|s| s * self.unit).or(all.size.map(|s| s * self.unit * factor.min(1.2)));
        Ink {
            face: self.f.find(f.name.as_deref().unwrap_or("Carlito"), f.bold.unwrap_or(bold), f.italic.unwrap_or(false)),
            t: size.map_or(self.t * factor, |t| t.clamp(1., self.most)),
            color: f.color.unwrap_or(GRAY),
        }
    }
    fn width(&mut self, s: &str, ink: &Ink) -> f32 {
        self.f.width(&ink.face, s) * ink.t
    }
    /// `anchor`: 0 left, 0.5 centre, 1 right.
    fn text(&mut self, s: &str, x: f32, y: f32, ink: &Ink, anchor: f32) {
        let shape = self.f.shape_text(&ink.face, s);
        let x = x - shape.width * ink.t * anchor;
        self.o.push(Command::Text { x, y, size: ink.t, color: ink.color, shape, rotation: 0. });
    }
    /// Width and height of a text that may have several lines.
    fn size(&mut self, s: &str, ink: &Ink) -> (f32, f32) {
        (s.split('\n').map(|l| self.width(l, ink)).fold(0., f32::max), ink.t * (1. + 1.2 * s.matches('\n').count() as f32))
    }
    /// A text of one or more lines, with its middle at `y`.
    fn block(&mut self, s: &str, x: f32, y: f32, ink: &Ink, anchor: f32) {
        let top = y + ink.t * (0.35 - 0.6 * s.matches('\n').count() as f32);
        for (i, l) in s.split('\n').enumerate() {
            self.text(l, x, top + ink.t * 1.2 * i as f32, ink, anchor);
        }
    }
    fn vertical(&mut self, s: &str, x: f32, y: f32, ink: &Ink) {
        let shape = self.f.shape_text(&ink.face, s);
        let y = y + shape.width * ink.t / 2.;
        self.o.push(Command::Text { x, y, size: ink.t, color: ink.color, shape, rotation: 90. });
    }
    /// A text under a mark of the axis (or over it, if the axis is on `top`), turned that many
    /// degrees to the left. `edge` is the side of the plot area.
    fn beside(&mut self, s: &str, x: f32, edge: f32, ink: &Ink, turn: f32, top: bool) {
        let t = ink.t;
        if turn == 0. {
            let more = 1.2 * t * s.matches('\n').count() as f32;
            let first = if top { edge - t * 0.5 - more } else { edge + t * 1.2 };
            return s.split('\n').enumerate().for_each(|(i, l)| self.text(l, x, first + 1.2 * t * i as f32, ink, 0.5));
        }
        let shape = self.f.shape_text(&ink.face, s);
        let (sn, cs) = turn.to_radians().sin_cos();
        // The nearest end, at half the height of the letters.
        let (mut x, mut y) = (x + sn * t * 0.35, if top { edge - t * 0.5 } else { edge + t * 0.5 } + cs * t * 0.35);
        if (turn > 0.) != top {
            x -= shape.width * t * cs;
            y += shape.width * t * sn;
        }
        self.o.push(Command::Text { x, y, size: t, color: ink.color, shape, rotation: turn });
    }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, g: f32, color: Color) {
        self.o.push(Command::Line { x0, y0, x1, y1, thickness: g, color, dash: Dash::Solid });
    }
    /// Lines through many points, each with whether it is closed.
    fn path(&mut self, contours: Vec<(Vec<(f32, f32)>, bool)>, thickness: f32, color: Color, dash: Dash) {
        let contours: Vec<_> = contours.into_iter().filter(|c| c.0.len() > 1).collect();
        if !contours.is_empty() {
            self.o.push(Command::Figure(Box::new(Figure { contours, fill: None, stroke: Some(crate::Stroke { thickness, color, alpha: 1., dash, cap: Default::default(), join: Default::default() }) })));
        }
    }
    /// Size of a point (1/72 inch) on this chart, in proportion to its texts.
    fn point(&self) -> f32 {
        self.t * 0.1
    }
    /// Thickness of the line of a series.
    fn stroke_of(&self, s: &Series) -> f32 {
        match s.width {
            // The usual one is 2.25.
            Some(w) => (w * self.point()).clamp(0.5, 40.),
            None => (self.t * 0.18).max(1.2),
        }
    }
    /// The mark of a point of the `nth` series, if it has one.
    fn mark(&mut self, (s, nth): (&Series, usize), usual: bool, i: usize, (x, y): (f32, f32), color: Color) {
        let symbol = match s.marker.map(|m| m.symbol) {
            Some(Symbol::None) => return,
            None if !usual => return,
            // Each series its own, as in Excel.
            Some(Symbol::Auto) | None => AUTOMATIC[nth % AUTOMATIC.len()],
            Some(k) => k,
        };
        let m = s.marker.unwrap_or_default();
        let color = s.point_color(i).or(m.color).unwrap_or(color);
        let k = m.size.unwrap_or(7.) * self.point() / 2.;
        let thin = (k * 0.35).max(0.8);
        let mut bars = |v: &[[f32; 4]]| v.iter().for_each(|b| self.line(x + b[0] * k, y + b[1] * k, x + b[2] * k, y + b[3] * k, thin, color));
        // The usual one, that there may be thousands of.
        if symbol == Symbol::Circle {
            static ROUND: std::sync::OnceLock<[(f32, f32); 12]> = std::sync::OnceLock::new();
            let round = ROUND.get_or_init(|| std::array::from_fn(|j| ((j as f32 * TAU / 12.).cos(), (j as f32 * TAU / 12.).sin())));
            return self.o.push(Command::Polygon { points: round.iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect(), color });
        }
        let points = match symbol {
            Symbol::Square => vec![(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)],
            Symbol::Diamond => vec![(0., -1.25), (1.25, 0.), (0., 1.25), (-1.25, 0.)],
            Symbol::Triangle => vec![(0., -1.1), (1.1, 0.9), (-1.1, 0.9)],
            Symbol::X => return bars(&[[-1., -1., 1., 1.], [-1., 1., 1., -1.]]),
            Symbol::Plus => return bars(&[[-1., 0., 1., 0.], [0., -1., 0., 1.]]),
            Symbol::Star => return bars(&[[-1., -1., 1., 1.], [-1., 1., 1., -1.], [0., -1., 0., 1.]]),
            Symbol::Dash => return bars(&[[-1., 0., 1., 0.]]),
            // A dot.
            _ => (0..8).map(|j| ((j as f32 * TAU / 8.).cos() * 0.5, (j as f32 * TAU / 8.).sin() * 0.5)).collect(),
        };
        self.o.push(Command::Polygon { points: points.into_iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect(), color });
    }
    fn crop(&mut self, s: &str, ink: &Ink, max: f32) -> String {
        if self.width(s, ink) <= max {
            return s.into();
        }
        let mut v: Vec<char> = s.chars().take(200).collect();
        while v.len() > 1 {
            v.pop();
            let p: String = v.iter().collect::<String>() + "…";
            if self.width(&p, ink) <= max {
                return p;
            }
        }
        String::new()
    }
}

fn color_of(g: &Chart, s: &Series, i: usize) -> Color {
    s.color.unwrap_or_else(|| g.palette(i))
}

/// Writes the labels of the points of a series.
struct Writer {
    /// What the axis divides its numbers by.
    by: f64,
    format: Format,
    percent: Format,
    separator: String,
}
impl Writer {
    /// `axis`: the format of the values, if the labels do not have theirs.
    fn new(s: &Series, axis: Option<&str>) -> Writer {
        let own = s.labels.format.as_deref().filter(|f| !f.eq_ignore_ascii_case("general"));
        let general = || Format::parse("General");
        let is_percent = own.is_some_and(|f| f.contains('%'));
        Writer {
            by: 1.,
            format: own.filter(|_| !(s.labels.percent && is_percent)).or(axis).map_or_else(general, Format::parse),
            percent: Format::parse(own.filter(|_| is_percent).unwrap_or("0 %")),
            separator: s.labels.separator.clone().unwrap_or_else(|| "; ".into()),
        }
    }
    fn text(&self, s: &Series, i: usize, v: Option<f64>, part: Option<f64>) -> String {
        let l = s.point_labels.iter().find(|p| p.0 == i).map_or(Some(&s.labels), |p| p.1.as_ref());
        let Some(l) = l else { return String::new() };
        self.of(l, s, i, v, part)
    }
    fn of(&self, l: &Labels, s: &Series, i: usize, v: Option<f64>, part: Option<f64>) -> String {
        // No more is drawn, and the same name may be in many labels.
        let short = |t: &str| t.chars().take(200).collect::<String>();
        let category = || {
            let x = s.xs.get(i).map(|x| ooxml::format::general(*x, 8));
            s.categories.get(i).filter(|c| !c.is_empty()).map(|t| short(t)).or(x).unwrap_or_else(|| (i + 1).to_string())
        };
        let value = || v.map(|v| self.format.number(v / self.by, false).text.trim().to_string());
        let percent = || part.map(|p| self.percent.number(p, false).text.trim().to_string());
        let cell = || s.label_cells.get(i).filter(|c| !c.is_empty()).map(|t| short(t));
        if !l.text.is_empty() {
            let of = |b: &Bit| match b {
                Bit::Text(t) => Some(t.clone()),
                Bit::Value => value(),
                Bit::Category => Some(category()),
                Bit::Series => Some(short(&s.name)),
                Bit::Percent => percent(),
                Bit::Cell => cell(),
            };
            return tidy(&l.text.iter().filter_map(of).collect::<String>());
        }
        let mut o: Vec<String> = vec![];
        if l.cells {
            o.extend(cell());
        }
        if l.series {
            o.push(short(&s.name));
        }
        if l.category {
            o.push(category());
        }
        if l.value {
            o.extend(value());
        }
        if l.percent {
            o.extend(percent());
        }
        // Each piece on one line: a title is the place for long texts.
        o.iter_mut().for_each(|t| *t = t.replace(['\n', '\r'], " "));
        tidy(&o.join(&self.separator))
    }
}

/// A few lines, and not too long.
fn tidy(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c != '\r').take(200).collect();
    s.trim_end_matches('\n').split('\n').take(6).collect::<Vec<_>>().join("\n")
}

/// The letters of the labels of a series, and of the points that have others.
struct Inks {
    all: Ink,
    own: Vec<(usize, Ink)>,
    /// Without a colour of their own, those over a bar or a slice take the one that is read there.
    colored: bool,
}
impl Inks {
    fn new(d: &mut D, s: &Series, all: &Font) -> Inks {
        let of = s.labels.font.over(all);
        let own = s.point_labels.iter().filter_map(|(i, l)| Some((*i, &l.as_ref()?.font))).filter(|x| !x.1.is_empty() && *x.1 != s.labels.font);
        let own = own.take(MAX_LABELS).map(|(i, f)| (i, d.ink(f, &of, 1., false))).collect();
        Inks { all: d.ink(&s.labels.font, all, 1., false), own, colored: s.labels.font.color.is_some() }
    }
    fn of(&self, i: usize) -> &Ink {
        self.own.iter().find(|x| x.0 == i).map_or(&self.all, |x| &x.1)
    }
    fn inside(&self, i: usize, over: Color) -> Ink {
        let ink = self.of(i).clone();
        if self.colored || ink.color != self.all.color { ink } else { Ink { color: contrast(over), ..ink } }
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
    // Far enough from the last number there is for what is between them, and the marks, to be one.
    const FAR: f64 = f64::MAX / 1000.;
    let near = |v: f64| v.clamp(-FAR, FAR);
    a = near(fixed.0.unwrap_or(a));
    b = near(fixed.1.unwrap_or(b));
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

/// Longest list of marks of an axis.
const MAX_MARKS: usize = 100;

/// From values to a place between 0 and 1.
#[derive(Clone, Copy, Debug)]
struct Scale {
    v0: f64,
    v1: f64,
    step: f64,
    /// Decades (or whatever the base is) between marks.
    log: Option<f64>,
    reversed: bool,
    /// The categories cross it at its top: bars and areas hang from there.
    top: bool,
    /// Or at that value.
    cross: Option<f64>,
    /// Between the finest marks.
    minor: Option<f64>,
}
impl Scale {
    fn new(a: &Axis, min: f64, max: f64, marks: f64) -> Scale {
        if let Some(b) = a.log {
            let positive = |v: Option<f64>| v.filter(|v| *v > 0.);
            let max = positive(a.max).unwrap_or(if max > 0. { b.powf(max.log(b).ceil().min(300.)) } else { b });
            // The caller cannot know which is the smallest positive one: ten decades are plenty.
            let min = positive(a.min).unwrap_or(if min > 0. { b.powf((min.log(b) + 1e-9).floor()) } else { max / b.powi(4) });
            let (v0, v1) = if min < max { (min, max) } else { (max / b, max) };
            let spans = (v1 / v0).log(b).max(1.);
            return Scale { v0, v1, step: (spans / marks.max(1.)).ceil().max(1.), log: Some(b), reversed: a.reversed, top: false, cross: None, minor: None };
        }
        let (mut v0, mut v1, mut step) = scale(min, max, (a.min, a.max), marks);
        if let Some(s) = a.step.filter(|s| (v1 - v0) / s <= MAX_MARKS as f64) {
            let top = if max.is_finite() && max > v0 { max.max(0f64.min(v1)) } else { v1 };
            if a.min.is_none() {
                v0 = (v0 / s).floor() * s;
            }
            if a.max.is_none() {
                v1 = v0 + (((top - v0) / s - 1e-9).ceil()).max(1.) * s;
            }
            step = s;
        }
        Scale { v0, v1, step, log: None, reversed: a.reversed, top: false, cross: None, minor: a.minor_step.filter(|m| *m < step && step / m <= 50.) }
    }
    fn at(&self, v: f64) -> f32 {
        let k = match self.log {
            // There is no logarithm of zero: the bottom.
            Some(_) if v <= 0. => 0.,
            Some(_) => (v / self.v0).ln() / (self.v1 / self.v0).ln(),
            None => (v - self.v0) / (self.v1 - self.v0),
        };
        // Beyond the edges it goes on, for the lines that leave, but not without end.
        let k = if k.is_finite() { k.clamp(-20., 21.) as f32 } else { 0. };
        if self.reversed { 1. - k } else { k }
    }
    fn holds(&self, v: f64) -> bool {
        let e = (self.v1 - self.v0) * 1e-6;
        v >= self.v0 - e && v <= self.v1 + e
    }
    /// Where bars and areas start.
    fn base(&self) -> f64 {
        if let Some(c) = self.cross { c.clamp(self.v0, self.v1) } else if self.top { self.v1 } else if self.log.is_some() { self.v0 } else { 0f64.clamp(self.v0, self.v1) }
    }
    fn marks(&self) -> Vec<f64> {
        match self.log {
            Some(b) => (0..=MAX_MARKS).map(|i| self.v0 * b.powf(self.step * i as f64)).take_while(|v| *v <= self.v1 * (1. + 1e-9)).collect(),
            None => {
                let n = (((self.v1 - self.v0) / self.step + 1e-6).floor() as usize).min(MAX_MARKS);
                (0..=n).map(|i| self.v0 + self.step * i as f64).map(|v| if v.abs() < self.step * 1e-9 { 0. } else { v }).collect()
            }
        }
    }
    fn minor(&self) -> Vec<f64> {
        let m = self.marks();
        if let Some(s) = self.minor {
            let n = (self.step / s - 1e-6).ceil() as usize;
            return m.iter().flat_map(|v| (1..n).map(move |k| v + s * k as f64)).filter(|v| *v < self.v1).take(MAX_MARKS * 5).collect();
        }
        let n = if let Some(b) = self.log { if self.step > 1. { 1 } else { (b as usize).clamp(2, 10) } } else { 5 };
        m.iter().flat_map(|v| (1..n).map(move |k| if self.log.is_some() { v * (k + 1) as f64 } else { v + self.step * k as f64 / 5. })).filter(|v| *v < self.v1).take(MAX_MARKS * 5).collect()
    }
    fn texts(&self, format: Option<&str>, pct: bool, by: f64) -> Vec<String> {
        let f = match format {
            Some(c) if !c.eq_ignore_ascii_case("general") => Format::parse(c),
            _ if pct => Format::parse("0%"),
            _ => Format::parse("General"),
        };
        self.marks().into_iter().map(|v| f.number(v / by, false).text.trim().to_string()).collect()
    }
}

fn num_cats(g: &Group) -> usize {
    g.series.iter().map(|s| s.values.len().max(s.categories.len())).max().unwrap_or(0)
}
fn categories(g: &Chart, n: usize) -> Vec<String> {
    (0..n).map(|i| g.series().find_map(|s| s.categories.get(i).filter(|c| !c.is_empty()).map(|c| c.replace(['\r', '\n'], " "))).unwrap_or_else(|| (i + 1).to_string())).collect()
}

/// The chart, in that place, measured in points. The last ones are kept.
pub fn draw(g: &Chart, x: f32, y: f32, w: f32, h: f32, f: &mut Fonts) -> Vec<Command> {
    draw_at(g, [x, y, w, h], 1., f)
}
/// The same, where a point measures `unit`.
pub fn draw_at(g: &Chart, b: [f32; 4], unit: f32, f: &mut Fonts) -> Vec<Command> {
    draw_under(g, b, unit, 0., f)
}
/// The same, with nothing in that height at the top, where something else goes.
pub fn draw_under(g: &Chart, [x, y, w, h]: [f32; 4], unit: f32, room: f32, f: &mut Fonts) -> Vec<Command> {
    let language = ooxml::regional::current().code;
    let size = (w, h, unit, room);
    let found = f.charts.v.iter().position(|e| e.size == size && e.language == language && e.chart == *g);
    let e = match found.and_then(|i| f.charts.v.remove(i)) {
        Some(e) => e,
        None => {
            let cmds = make(g, [0., 0., w, h], unit, room, false, f).cmds;
            f.charts.cmds += cmds.len();
            Entry { chart: g.clone(), size, language, cmds }
        }
    };
    let mut o = e.cmds.clone();
    o.iter_mut().for_each(|c| crate::translate(c, x, y));
    f.charts.v.push_front(e);
    while f.charts.v.len() > MAX_KEPT || f.charts.cmds > MAX_KEPT_CMDS {
        let Some(e) = f.charts.v.pop_back() else { break };
        f.charts.cmds -= e.cmds.len();
    }
    o
}
/// The same as `draw`, always from the start.
pub fn draw_new(g: &Chart, x: f32, y: f32, w: f32, h: f32, f: &mut Fonts) -> Vec<Command> {
    make(g, [x, y, w, h], 1., 0., false, f).cmds
}
fn make(of: &Chart, [x, y, w, h]: [f32; 4], unit: f32, room: f32, noted: bool, f: &mut Fonts) -> Made {
    let g = &*of.plain();
    let sorted = g.by_date();
    let g = sorted.as_ref().unwrap_or(g);
    // Ten points, as in the other programs, or less if the chart is small.
    let t = (w.min(h) / 14.).clamp(5.5 * unit, 10. * unit);
    let mut d = D { o: vec![], f, t, unit, most: (w.min(h) / 3.).max(1.), labels: MAX_LABELS, titles: vec![], log: noted.then(Box::default) };
    d.o.push(Command::Clip { x, y, w: w + 1., h: h + 1. });
    let see_through = g.area.fill == AxisLine::None;
    look(&mut d, &g.area, [x, y, w, h], (Some(0xFFFFFF), Some(GRID_COLOR).filter(|_| !see_through)));
    d.region(Part::Area, [x, y, w, h]);
    let m = t * 0.8;
    // Not half of it, however small the chart is.
    let room = room.min(h / 3.);
    let mut a = Area { x: x + m, y: y + m + room, w: w - 2. * m, h: h - 2. * m - room };
    if let Some(s) = g.shown_title() {
        let ink = d.ink(&g.title_font, &g.font, 1.8, true);
        let tt = ink.t;
        for l in s.lines().take(3) {
            let l = d.crop(l, &ink, a.w);
            d.title(Which::Chart, &l, a.x + a.w / 2., a.y + tt, &ink);
            a.y += tt * 1.3;
            a.h -= tt * 1.3;
        }
        a.y += t * 0.4;
        a.h -= t * 0.4;
    }
    let circular = g.groups.iter().find(|q| q.kind.is_round());
    if let Some(p) = g.legend {
        let ink = d.ink(&g.legend_font, &g.font, 1., false);
        let from = d.o.len();
        legend(&mut d, &mut a, p, &entries(g, circular), &ink);
        d.tag(from, Part::Legend);
    }
    if a.w > t * 3. && a.h > t * 3. {
        match circular {
            _ if of.modern == Some(Modern::Treemap) => tree::draw(&mut d, of, a),
            Some(q) => round::draw(&mut d, g, q, a),
            None if g.groups.iter().any(|q| matches!(q.kind, Kind::Radar { .. })) => net::draw(&mut d, g, a),
            None if surface::of(g).is_some() => surface::draw(&mut d, g, surface::of(g).expect("it is one"), a),
            None => match solid::of(g) {
                Some(s) => solid::draw(&mut d, g, s, a),
                None => axes::draw(&mut d, g, a),
            },
        }
    }
    d.o.push(Command::EndClip);
    Made { cmds: d.o, titles: d.titles, log: d.log }
}

/// The background and the border of an area; `usual` are those that do not say it.
fn look(d: &mut D, k: &Look, [x, y, w, h]: [f32; 4], usual: (Option<Color>, Option<Color>)) {
    let color = |p, usual| match p {
        AxisLine::Automatic => usual,
        AxisLine::None => None,
        AxisLine::Color(c) => Some(c),
    };
    if let Some(color) = color(k.fill, usual.0) {
        d.o.push(Command::Rect { x, y, w, h, color });
    }
    if let Some(c) = color(k.line, usual.1) {
        d.o.extend(crate::frame(x, y, w, h, 1., c));
    }
}

const AUTOMATIC: [Symbol; 9] = [Symbol::Diamond, Symbol::Square, Symbol::Triangle, Symbol::X, Symbol::Star, Symbol::Circle, Symbol::Plus, Symbol::Dot, Symbol::Dash];

/// How something is shown in the legend.
#[derive(Clone, Copy)]
enum Sample<'a> {
    Box(Color),
    /// Nothing is seen of it.
    Nothing,
    /// The series, its place among all and whether its group has marks.
    Line(Color, Option<(&'a Series, usize, bool)>, bool),
}
fn entries<'a>(g: &'a Chart, circular: Option<&'a Group>) -> Vec<(String, Sample<'a>)> {
    if let Some(q) = surface::of(g) {
        return surface::entries(g, q);
    }
    let mut e = vec![];
    if let Some(q) = circular {
        if let Some(s) = q.series.first() {
            for i in 0..num_cats(q).min(60) {
                // Half of a ring that is a dial, for instance.
                if s.is_hollow(i) && s.categories.get(i).is_none_or(|c| c.is_empty()) {
                    continue;
                }
                let c = s.point_color(i).unwrap_or_else(|| g.palette(i));
                e.push((s.categories.get(i).cloned().unwrap_or_else(|| (i + 1).to_string()), if s.is_hollow(i) { Sample::Nothing } else { Sample::Box(c) }));
            }
        }
        return e;
    }
    let mut trends = vec![];
    let all = g.groups.iter().flat_map(|q| q.series.iter().map(move |s| (q, s)));
    for (i, (q, s)) in all.enumerate().take(60) {
        let label = if s.name.is_empty() { format!("Serie {}", i + 1) } else { s.name.clone() };
        let c = color_of(g, s, i);
        for t in &s.trends {
            trends.push((t.name.clone().unwrap_or_else(|| if t.kind == TrendKind::Mean { format!("{} ({label})", ooxml::word("Media")) } else { format!("f({label})") }), Sample::Line(t.color.unwrap_or(c), None, true)));
        }
        if s.unlisted {
            continue;
        }
        let shown = if q.kind.is_line() && q.solid.is_none() { Sample::Line(c, Some((s, i, q.markers)), s.dashed) } else if s.hollow {
            Sample::Nothing
        } else { Sample::Box(c) };
        e.push((label, shown));
    }
    e.extend(trends);
    e
}

/// The sample of a series, before a text at that height with letters of size `t`.
fn key(d: &mut D, x: f32, y: f32, c: Sample, t: f32) {
    match c {
        Sample::Nothing => {}
        Sample::Box(color) => d.o.push(Command::Rect { x, y: y - t * 0.6, w: t * 0.6, h: t * 0.6, color }),
        Sample::Line(c, s, dashed) => {
            let (y, line) = (y - t * 0.3, s.is_none_or(|s| s.0.line));
            if line {
                let dash = if dashed { Dash::Dashed } else { Dash::Solid };
                d.o.push(Command::Line { x0: x - t * 0.2, y0: y, x1: x + t * 0.8, y1: y, thickness: (t * 0.18).max(1.2), color: c, dash });
            }
            if let Some((s, nth, marks)) = s {
                d.mark((s, nth), marks, usize::MAX, (x + t * 0.3, y), c);
            }
        }
    }
}
fn legend(d: &mut D, a: &mut Area, p: Pos, e: &[(String, Sample)], ink: &Ink) {
    let t = ink.t;
    let side = matches!(p, Pos::Right | Pos::Left);
    let max = if side { a.w * 0.33 } else { a.w };
    let e: Vec<(String, Sample, f32)> = e
        .iter()
        .map(|(s, c)| {
            let s = d.crop(s, ink, max - t * 1.6);
            let an = d.width(&s, ink) + t * 2.2;
            (s, *c, an)
        })
        .collect();
    let sample = |d: &mut D, x: f32, y: f32, s: &str, c: Sample| {
        key(d, x, y, c, t);
        d.text(s, x + t, y, ink, 0.);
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
        let mut rows: Vec<Vec<&(String, Sample, f32)>> = vec![vec![]];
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

/// Black or white, whichever is read on that colour.
pub fn contrast(c: Color) -> Color {
    let l = (c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114;
    if l > 150_000 { 0x262626 } else { 0xFFFFFF }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Thousands of bars that step on each other are painted as the strips that are seen.
    #[test]
    fn bars_thinner_than_a_dot_make_strips() {
        for horizontal in [false, true] {
            let bars = |values: Vec<Option<f64>>| {
                let s = Series { values, color: Some(0x123456), edge: Some(0x654321).filter(|_| !horizontal), ..Default::default() };
                let g = Chart { groups: vec![Group { kind: Kind::Bars { horizontal }, series: vec![s], ..Default::default() }], ..Default::default() };
                draw_new(&g, 0., 0., 400., 300., &mut Fonts::default()).iter().filter_map(|c| if let Command::Rect { x, y, w, h, color: 0x123456 } = c { Some(if horizontal { (*y, *h, *w) } else { (*x, *w, *h) }) } else { None }).collect::<Vec<_>>()
            };
            let all = bars(vec![Some(5.); 2_000]);
            assert_eq!(all.len(), 1, "{all:?}");
            assert!(all[0].1 > 200.);
            // Another height, or a hole that is seen, cuts it.
            let mut v = vec![Some(5.); 2_000];
            v[900..1_100].fill(Some(3.));
            v[1_500..1_600].fill(None);
            let cut = bars(v);
            assert_eq!(cut.len(), 4, "{cut:?}");
            assert!(cut.iter().map(|r| r.1).sum::<f32>() < all[0].1 && (cut[1].2 - all[0].2 * 0.6).abs() < 0.1);
            // Those that have room are one by one.
            assert_eq!(bars(vec![Some(5.); 20]).len(), 20);
        }
    }
    /// The colours of the areas are painted, and a series can be out of the legend.
    #[test]
    fn areas_and_what_is_not_in_the_legend() {
        let s = |name: &str| Series { name: name.into(), values: vec![Some(1.), Some(2.)], ..Default::default() };
        let mut g = Chart { groups: vec![Group { series: vec![s("a"), s("b"), s("c")], ..Default::default() }], legend: Some(Pos::Right), ..Default::default() };
        let rects = |g: &Chart| draw_new(g, 0., 0., 400., 300., &mut Fonts::default()).iter().filter_map(|c| if let Command::Rect { w, color, .. } = c { Some((*w, *color)) } else { None }).collect::<Vec<_>>();
        let usual = rects(&g);
        assert_eq!(usual[0], (400., 0xFFFFFF));
        g.groups[0].series[1].unlisted = true;
        assert_eq!(rects(&g).len(), usual.len() - 1);
        g.area.fill = AxisLine::Color(0x111111);
        g.wall.fill = AxisLine::Color(0x222222);
        let v = rects(&g);
        assert_eq!(v[0], (400., 0x111111));
        assert!(v.iter().any(|r| r.1 == 0x222222 && r.0 > 200. && r.0 < 400.), "{v:?}");
        g.area.fill = AxisLine::None;
        assert!(rects(&g).iter().all(|r| r.0 < 400.));
    }
    /// Rectangles as big as their values and inside their branch, bars that are not seen and what joins the steps.
    #[test]
    fn those_of_office_2016() {
        let f = &mut Fonts::default();
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let all = |v: &[Command]| v.iter().filter_map(|c| if let Command::Rect { x, y, w, h, color } = c { Some((*x, *y, *w, *h, *color)) } else { None }).collect::<Vec<_>>();
        let s = Series { categories: names(&["a", "b", "c", "d"]), levels: vec![names(&["A", "", "B", ""])], values: [30., 10., 40., 20.].map(Some).to_vec(), labels: Labels { category: true, ..Default::default() }, ..Default::default() };
        let one = |m: Modern| Chart { modern: Some(m), no_title: true, groups: vec![Group { gap: 50, series: vec![s.clone()], ..Default::default() }], ..Default::default() };
        let g = one(Modern::Treemap);
        let v = all(&draw_new(&g, 0., 0., 400., 300., f));
        let of = |k: usize| v.iter().filter(|r| r.4 == g.palette(k)).collect::<Vec<_>>();
        // The greatest branch, first: its name and its two leaves, one twice as big as the other.
        let (b, a) = (of(0), of(1));
        assert_eq!((b.len(), a.len()), (3, 3), "{v:?}");
        let size = |r: &(f32, f32, f32, f32, u32)| (r.2 + 1.) * (r.3 + 1.);
        assert!((size(b[1]) / size(b[2]) - 2.).abs() < 0.1 && (size(a[1]) / size(a[2]) - 3.).abs() < 0.15);
        assert!(said(&g).starts_with(&names(&["B", "c", "d", "A", "a", "b"])), "{:?}", said(&g));
        // In a waterfall, a step begins where the one before ended.
        let mut joins = |links: bool| draw_new(&one(Modern::Waterfall { totals: vec![3], links }), 0., 0., 400., 300., f).iter().filter(|c| matches!(c, Command::Line { color: 0x7F7F7F, .. })).count();
        assert_eq!([joins(true), joins(false)], [3, 0]);
        let v = all(&draw_new(&one(Modern::Waterfall { totals: vec![], links: true }), 0., 0., 400., 300., f));
        let bars: Vec<_> = v.iter().filter(|r| r.4 == g.palette(0) && r.2 > 20.).collect();
        assert_eq!(bars.len(), 4, "{v:?}");
        assert!(bars.windows(2).all(|p| (p[0].1 - (p[1].1 + p[1].3)).abs() < 0.5), "{bars:?}");
        // Thousands of points do not take long, nor make thousands of texts.
        let mut g = one(Modern::Treemap);
        let s = &mut g.groups[0].series[0];
        (s.levels, s.categories) = (vec![], (0..30_000).map(|i| i.to_string()).collect());
        s.values = (0..30_000).map(|i| Some((i % 97) as f64)).collect();
        s.point_labels = (0..30_000).map(|i| (i, None)).collect();
        let t = testdir::CpuTimer::start();
        draw_new(&g, 0., 0., 400., 300., f);
        assert!(t.elapsed().as_millis() < 1_500, "{:?}", t.elapsed());
    }
    /// The ends of a box alone are lines, and there is nothing else on it.
    #[test]
    fn a_box_alone_has_no_dots() {
        let of = |mean_line: bool, points: bool| {
            let m = Modern::Boxes { inclusive: false, mean: false, mean_line, points, outliers: true };
            let v = [5., 6.5, 7., 3., 8., 9., 4.5, 6., 6.2, 7.7, 5.5, 2., 10., 6.8];
            let g = Chart { modern: Some(m), no_title: true, groups: vec![Group { series: vec![Series { values: v.map(Some).to_vec(), ..Default::default() }], ..Default::default() }], ..Default::default() };
            draw_new(&g, 0., 0., 400., 300., &mut Fonts::default()).iter().filter(|c| matches!(c, Command::Polygon { .. })).count()
        };
        assert_eq!([of(false, false), of(true, false), of(false, true)], [0, 0, 14]);
        // One point of a line is seen, if it does not say otherwise.
        let g = |line: bool| Chart { groups: vec![Group { kind: Kind::Lines, series: vec![Series { line, values: vec![Some(3.)], marker: Some(Marker { symbol: Symbol::None, ..Default::default() }), ..Default::default() }], ..Default::default() }], ..Default::default() };
        let marks = |g: &Chart| draw_new(g, 0., 0., 400., 300., &mut Fonts::default()).iter().filter(|c| matches!(c, Command::Polygon { .. })).count();
        assert_eq!([marks(&g(true)), marks(&g(false))], [1, 0]);
    }
    /// The texts of a chart, in the order they are written.
    fn said(g: &Chart) -> Vec<String> {
        draw_new(g, 0., 0., 500., 350., &mut Fonts::default()).iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).collect()
    }
    #[test]
    fn labels_by_hand_units_table_and_levels() {
        let t = |v: [&str; 3]| v.map(String::from).to_vec();
        let s = Series { name: "Ventas".into(), categories: t(["ene", "feb", "mar"]), levels: vec![t(["T1", "", "T2"])], values: vec![Some(12_000.), Some(5_000.), None], label_cells: t(["bien", "", "mal"]), ..Default::default() };
        let mut g = Chart { groups: vec![Group { series: vec![s], ..Default::default() }], ..Default::default() };
        let has = |g: &Chart, x: &str| said(g).iter().filter(|t| *t == x).count();
        assert_eq!((has(&g, "ene"), has(&g, "T1"), has(&g, "T2"), has(&g, "12000")), (1, 1, 1, 1), "{:?}", said(&g));
        g.table = Some(Default::default());
        assert_eq!((has(&g, "ene"), has(&g, "T1"), has(&g, "Ventas"), has(&g, "5000")), (1, 1, 2, 1), "{:?}", said(&g));
        g.y.units = Some(ooxml::chart::Units { by: 1000., shown: true, text: None });
        let l = &mut g.groups[0].series[0].labels;
        (l.value, l.cells, l.separator) = (true, true, Some("\n".into()));
        g.groups[0].series[0].point_labels = vec![(1, Some(Labels { text: vec![Bit::Text("Solo ".into()), Bit::Value], value: true, ..Default::default() }))];
        // The table goes on saying the whole numbers.
        let all = said(&g);
        for x in ["Miles", "bien", "12", "Solo 5", "12000"] {
            assert!(all.iter().any(|t| t == x), "{x}: {all:?}");
        }
    }
    /// The groups of the categories are all there also from right to left and from top to bottom,
    /// and the lines of the table do not cross their names.
    #[test]
    fn groups_of_categories_backwards_and_over_a_table() {
        let t = |v: [&str; 6]| v.map(String::from).to_vec();
        // One that has nothing under it does not go on with the group before.
        let few = |v: [&str; 3]| v.map(String::from).to_vec();
        let one = Series { categories: few(["a", "", "c"]), levels: vec![few(["x", "", "y"]), few(["A", "B", "C"])], values: vec![Some(1.); 3], ..Default::default() };
        let one = Chart { groups: vec![Group { series: vec![one], ..Default::default() }], ..Default::default() };
        assert_eq!(under::levels(&one, 3)[0].iter().map(|s| (s.0, s.1)).collect::<Vec<_>>(), [(0, 0), (1, 1), (2, 2)]);
        let s = Series { categories: t(["a", "b", "c", "d", "e", "f"]), levels: vec![t(["T1", "", "T2", "", "T3", ""])], values: vec![Some(1.); 6], ..Default::default() };
        for horizontal in [false, true] {
            for reversed in [false, true] {
                let mut g = Chart { groups: vec![Group { kind: Kind::Bars { horizontal }, series: vec![s.clone()], ..Default::default() }], ..Default::default() };
                g.x.reversed = reversed;
                let all = said(&g);
                assert!(["T1", "T2", "T3"].iter().all(|x| all.iter().any(|t| t == x)), "{horizontal} {reversed}: {all:?}");
            }
        }
        let mut g = Chart { groups: vec![Group { series: vec![s], ..Default::default() }], ..Default::default() };
        g.table = Some(Default::default());
        let v = draw_new(&g, 0., 0., 500., 350., &mut Fonts::default());
        let (tx, ty) = v.iter().find_map(|c| if let Command::Text { shape, x, y, .. } = c { (*shape.text == *"T2").then_some((*x, *y)) } else { None }).unwrap();
        let crossed = v.iter().filter(|c| matches!(c, Command::Line { x0, x1, y0, y1, .. } if x0 == x1 && y0.min(*y1) < ty - 3. && y0.max(*y1) > ty && (x0 - tx).abs() < 12.)).count();
        assert_eq!(crossed, 0);
    }
    #[test]
    fn a_long_name_is_short_in_the_labels() {
        let labels = Labels { text: vec![Bit::Series; 50], ..Default::default() };
        let s = Series { name: "n".repeat(1_000_000), labels, ..Default::default() };
        let w = Writer::new(&s, None);
        let t = testdir::CpuTimer::start();
        for i in 0..200 {
            assert_eq!(w.text(&s, i, Some(1.), None).len(), 200);
        }
        assert!(t.elapsed().as_millis() < 200, "{:?}", t.elapsed());
    }
    #[test]
    fn what_joins_the_points() {
        let s = |v: [f64; 2]| Series { line: true, values: v.map(Some).to_vec(), color: Some(0x123456), ..Default::default() };
        let mut g = Chart { groups: vec![Group { kind: Kind::Lines, markers: false, series: vec![s([1., 4.]), s([3., 2.])], ..Default::default() }], ..Default::default() };
        let count = |g: &Chart| {
            let v = draw_new(g, 0., 0., 400., 300., &mut Fonts::default());
            let upright = v.iter().filter(|c| matches!(c, Command::Line { x0, x1, color: 0x7F7F7F, .. } if x0 == x1)).count();
            (upright, v.iter().filter(|c| matches!(c, Command::Rect { color: 0xFFFFFF | 0x404040, .. })).count())
        };
        let (none, white) = count(&g);
        assert_eq!(none, 0);
        g.groups[0].drops = true;
        assert_eq!(count(&g), (2, white));
        (g.groups[0].drops, g.groups[0].spans, g.groups[0].candles) = (false, true, true);
        assert_eq!(count(&g), (2, white + 2));
        // By steps, across and then up.
        g.groups[0].step = Step::Start;
        let v = draw_new(&g, 0., 0., 400., 300., &mut Fonts::default());
        let paths: Vec<_> = v.iter().filter_map(|c| if let Command::Figure(f) = c { Some(f.contours[0].0.clone()) } else { None }).collect();
        assert!(paths.len() == 2 && paths.iter().all(|p| p.len() == 3 && p[0].1 == p[1].1 && p[1].0 == p[2].0), "{paths:?}");
    }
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
    fn a_frame_without_a_background() {
        let n = |spr: &str| ooxml::xml::Node::read(format!("<c:chartSpace xmlns:c=\"c\" xmlns:a=\"a\"><c:chart/><c:spPr>{spr}</c:spPr></c:chartSpace>").as_bytes()).unwrap();
        let count = |spr: &str, color: u32| {
            let g = ooxml::chart::read(&n(spr), &Default::default());
            draw_new(&g, 0., 0., 200., 100., &mut Fonts::default()).iter().filter(|c| matches!(c, Command::Line { color: k, .. } if *k == color)).count()
        };
        let line = "<a:ln><a:solidFill><a:srgbClr val=\"123456\"/></a:solidFill></a:ln>";
        assert_eq!(count(&format!("<a:noFill/>{line}"), 0x123456), 4);
        assert_eq!(count("<a:noFill/><a:ln><a:noFill/></a:ln>", GRID_COLOR), 0);
        assert_eq!((count(line, 0x123456), count(line, GRID_COLOR)), (4, 0));
    }
    #[test]
    fn pie_adds_up_to_one_turn() {
        let s = Series { values: vec![Some(1.), None, Some(2.), Some(-1.)], ..Default::default() };
        assert!((pie_slices(&s).iter().sum::<f64>() - 1.).abs() < 1e-12);
        assert!(pie_slices(&Series::default()).is_empty());
    }
    #[test]
    fn columns_stand_on_their_day() {
        let dates = [45_658., 45_659., 45_668.];
        let s = Series { values: vec![Some(5.); 3], dates: dates.iter().map(|d| Some(*d)).collect(), date_format: "dd/mm".into(), categories: vec!["a".into(), "b".into(), "c".into()], color: Some(0x123456), ..Default::default() };
        let mut g = Chart { groups: vec![Group { kind: Kind::Bars { horizontal: false }, series: vec![s], ..Default::default() }], ..Default::default() };
        let at = |g: &Chart| -> Vec<f32> {
            draw_new(g, 0., 0., 400., 200., &mut Fonts::default()).iter().filter_map(|c| match c {
                Command::Rect { x, color: 0x123456, .. } => Some(*x),
                _ => None,
            }).collect()
        };
        let x = at(&g);
        assert_eq!(x.len(), 3, "{x:?}");
        assert!(((x[2] - x[1]) / (x[1] - x[0]) - 9.).abs() < 0.2, "{x:?}");
        g.x.time.how = ooxml::chart::How::Texts;
        let x = at(&g);
        assert!(((x[2] - x[1]) / (x[1] - x[0]) - 1.).abs() < 0.05, "{x:?}");
    }
    #[test]
    fn hostile_dates() {
        use ooxml::chart::Span;
        for dates in [vec![Some(0.), Some(2_958_465.)], vec![None, None], vec![Some(f64::MAX), Some(-1.)], vec![Some(5.); 3], vec![]] {
            for kind in [Kind::Bars { horizontal: true }, Kind::Bars { horizontal: false }, Kind::Lines, Kind::Area, Kind::Stock] {
                for span in [None, Some(Span::Days), Some(Span::Years)] {
                    let s = Series { values: vec![Some(1.); 3], dates: dates.clone(), ..Default::default() };
                    let mut g = Chart { groups: vec![Group { kind, series: vec![s], ..Default::default() }], ..Default::default() };
                    (g.x.time.how, g.x.time.base, g.x.time.step) = (ooxml::chart::How::Dates, span, span);
                    for step in [None, Some(1e-9), Some(1e300)] {
                        g.x.step = step;
                        assert!(draw_new(&g, 0., 0., 300., 200., &mut Fonts::default()).len() < 5_000);
                    }
                }
            }
        }
    }
    #[test]
    fn slices_beside_the_pie() {
        use ooxml::chart::{Apart, Split};
        let s = Series { values: [40., 30., 15., 10., 5.].map(Some).to_vec(), ..Default::default() };
        let of = |split: Option<Split>, tilt| {
            let g = Chart { groups: vec![Group { kind: Kind::Circular { stub: false }, series: vec![s.clone()], split, tilt, ..Default::default() }], ..Default::default() };
            draw_new(&g, 0., 0., 400., 200., &mut Fonts::default())
        };
        let slices = |o: &[Command]| o.iter().filter(|c| matches!(c, Command::Polygon { .. })).count();
        let colored = |o: &[Command], k: u32| o.iter().filter(|c| matches!(c, Command::Rect { color, .. } if *color == k)).count();
        assert_eq!(slices(&of(None, None)), 5);
        // Three and the one of the others, and the two of these.
        let pie = Split { apart: Apart::Last(2), ..Default::default() };
        assert_eq!(slices(&of(Some(pie.clone()), None)), 6);
        let bar = of(Some(Split { bar: true, ..pie }), None);
        let g = Chart::default();
        assert_eq!((slices(&bar), colored(&bar, g.palette(3)), colored(&bar, g.palette(4))), (4, 1, 1));
        // All or none of them.
        for apart in [Apart::Last(0), Apart::Last(9), Apart::Value(f64::MAX), Apart::Points(vec![7])] {
            of(Some(Split { apart, size: 200, ..Default::default() }), None);
        }
        // A cake has a side: that of the slices in front.
        let n = slices(&of(None, Some(30.)));
        assert!((6..=10).contains(&n), "{n}");
    }
    #[test]
    fn scales_with_options() {
        let s = |a: &Axis, min, max| {
            let s = Scale::new(a, min, max, 5.);
            (s.v0, s.v1, s.marks().len())
        };
        assert_eq!(s(&Axis { step: Some(3.), ..Default::default() }, 0., 10.), (0., 12., 5));
        assert_eq!(s(&Axis { step: Some(1e-9), ..Default::default() }, 0., 10.).2, 7);
        assert_eq!(s(&Axis { min: Some(2.), max: Some(4.), step: Some(1.), ..Default::default() }, 0., 10.), (2., 4., 3));
        let l = Axis { log: Some(10.), ..Default::default() };
        assert_eq!(s(&l, 3., 2_000.), (1., 10_000., 5));
        let l = Scale::new(&l, 1., 100., 5.);
        assert!((l.at(10.) - 0.5).abs() < 1e-6 && l.at(-4.) == 0.);
        for a in [Axis { log: Some(2.), min: Some(-1.), max: Some(-3.), ..Default::default() }, Axis { min: Some(5.), max: Some(1.), ..Default::default() }] {
            for (p, q) in [(f64::MAX, f64::MIN), (0., 0.), (-1e300, 1e300)] {
                let s = Scale::new(&a, p, q, 5.);
                assert!(s.v0 < s.v1 && s.marks().len() <= MAX_MARKS + 1 && s.at(3.).is_finite(), "{s:?}");
            }
        }
        let s = Scale { top: true, ..Scale::new(&Axis::default(), 0., 9., 5.) };
        assert_eq!((s.base(), s.at(s.base())), (s.v1, 1.));
        let r = Scale::new(&Axis { reversed: true, ..Default::default() }, 0., 9., 5.);
        assert_eq!((r.at(0.), r.at(10.)), (1., 0.));
    }
    const KINDS: [Kind; 13] = [
        Kind::Bars { horizontal: true },
        Kind::Bars { horizontal: false },
        Kind::Lines,
        Kind::Area,
        Kind::Circular { stub: false },
        Kind::Circular { stub: true },
        Kind::Dispersion,
        Kind::Bubbles,
        Kind::Radar { filled: false },
        Kind::Radar { filled: true },
        Kind::Stock,
        Kind::Surface { wire: false },
        Kind::Surface { wire: true },
    ];
    fn every_option(kind: Kind, v: Vec<Option<f64>>) -> Chart {
        use ooxml::chart::{Marker, Trend};
        let all = Labels { value: true, percent: true, category: true, series: true, ..Default::default() };
        let s = Series {
            name: "S".into(),
            sizes: vec![1., -2., 1e300],
            values: v,
            labels: all.clone(),
            point_labels: vec![(1, None), (900, Some(all))],
            line: true,
            smooth: true,
            dashed: true,
            marker: Some(Marker { symbol: Symbol::Star, size: Some(9.), color: None }),
            explosion: 20,
            trends: [TrendKind::Linear, TrendKind::Log, TrendKind::Exp, TrendKind::Power, TrendKind::Poly(3), TrendKind::Moving(2)].map(|k| Trend { equation: true, r2: true, forward: 1e300, ..Trend::new(k) }).to_vec(),
            errors: [ErrorSize::Fixed(1.), ErrorSize::Percent(5.), ErrorSize::Deviation(1.), ErrorSize::StandardError, ErrorSize::Custom(vec![Some(1.)], vec![])].map(|size| ErrorBars { horizontal: kind.is_xy(), plus: true, minus: true, cap: true, size, color: None }).to_vec(),
            ..Default::default()
        };
        let axis = |log| Axis { title: Some("x".into()), reversed: true, log, grid: true, minor_grid: true, turn: log.map(|_| -90.).or(Some(33.)), font: Font { size: Some(4000.), ..Default::default() }, ..Default::default() };
        let q = Group { kind, series: vec![s.clone(), s], angle: 77., counterclockwise: true, markers: true, vary: true, candles: true, ..Default::default() };
        Chart { groups: vec![q.clone(), Group { secondary: true, ..q }], legend: Some(Pos::Bottom), x: axis(None), y: axis(None), y2: axis(Some(10.)), ..Default::default() }
    }
    /// The bands are seen from any side, are said in the legend, and too many points do not take long.
    #[test]
    fn surfaces() {
        let f = &mut Fonts::default();
        let make = |series: usize, points: usize, tilt: f32, angle: f32, wire: bool| {
            let series = (0..series).map(|k| Series { name: format!("s{k}"), values: (0..points).map(|i| Some((i * k) as f64)).collect(), ..Default::default() }).collect();
            Chart { groups: vec![Group { kind: Kind::Surface { wire }, tilt: Some(tilt), angle, bands: vec![(1, 0x123456)], series, ..Default::default() }], y: Axis { grid: true, ..Default::default() }, legend: Some(Pos::Right), ..Default::default() }
        };
        for (tilt, angle) in [(15., 20.), (90., 0.), (30., 200.), (0., 340.)] {
            for wire in [false, true] {
                let g = make(4, 5, tilt, angle, wire);
                let v = draw_new(&g, 0., 0., 400., 300., f);
                let seen = |of: Color| v.iter().any(|c| match c {
                    Command::Figure(x) => !wire && matches!(x.fill, Some(Paint::Solid(c, _)) if c == of),
                    Command::Line { color, .. } => wire && *color == of,
                    _ => false,
                });
                assert!(seen(g.palette(0)) && seen(0x123456) && seen(g.palette(2)), "{tilt} {angle} {wire}");
                // Everything inside.
                for c in &v {
                    if let Command::Figure(x) = c {
                        assert!(x.contours.iter().flat_map(|c| &c.0).all(|p| (0. ..=400.).contains(&p.0) && (0. ..=300.).contains(&p.1)), "{tilt} {angle}");
                    }
                }
            }
        }
        let texts = said(&make(4, 5, 15., 20., false));
        assert!(["10-15", "5-10", "0-5", "s0", "s3", "1", "5"].iter().all(|t| texts.iter().any(|x| x == t)), "{texts:?}");
        let g = make(200, 3000, 15., 20., false);
        let t = testdir::CpuTimer::start();
        draw_new(&g, 0., 0., 400., 300., f);
        assert!(t.elapsed().as_millis() < 1_500, "{:?}", t.elapsed());
        // As many bands as there can be, all of them in every square.
        let mut g = make(200, 200, 15., 20., false);
        g.y.step = Some(12.);
        g.groups[0].series.iter_mut().enumerate().for_each(|(k, s)| s.values = (0..200).map(|i| Some(((i + k) % 2 * 1000) as f64)).collect());
        let n = draw_new(&g, 0., 0., 400., 300., f).len();
        assert!((1_000..60_000).contains(&n), "{n}");
    }
    #[test]
    fn all_kinds() {
        let mut f = Fonts::default();
        for kind in KINDS {
            for ap in [Grouping::No, Grouping::Yes, Grouping::Pct] {
                for v in [vec![], vec![Some(1.)], vec![Some(1.), None, Some(-3.)], vec![Some(0.); 3], vec![Some(1e300), Some(-1e300), Some(1e-300)]] {
                    let mut g = every_option(kind, v);
                    g.groups.iter_mut().for_each(|q| q.grouping = ap);
                    let plain = Chart { groups: vec![Group { kind, grouping: ap, series: vec![Series { line: true, ..g.groups[0].series[0].clone() }], ..Default::default() }], ..Default::default() };
                    for (w, h) in [(400., 300.), (20., 10.), (0., 0.)] {
                        for g in [&g, &plain] {
                            for c in draw(g, 0., 0., w, h, &mut f) {
                                let ok = match &c {
                                    Command::Rect { x, y, w, h, .. } => [x, y, w, h].iter().all(|v| v.is_finite()),
                                    Command::Text { x, y, size, .. } => [x, y, size].iter().all(|v| v.is_finite()),
                                    Command::Line { x0, y0, x1, y1, .. } => [x0, y0, x1, y1].iter().all(|v| v.is_finite()),
                                    Command::Polygon { points, .. } => points.iter().all(|p| p.0.is_finite() && p.1.is_finite()),
                                    Command::Figure(g) => g.contours.iter().flat_map(|c| &c.0).all(|p| p.0.is_finite() && p.1.is_finite()),
                                    _ => true,
                                };
                                assert!(ok, "{kind:?} {ap:?} {c:?} {w}");
                            }
                        }
                    }
                }
            }
        }
    }
    /// The first name of a line chart is under the start of the axis if it says so, and if not half a name away.
    #[test]
    fn lines_can_begin_on_the_axis() {
        let mut f = Fonts::default();
        let mut first = |on_marks| {
            let s = Series { values: vec![Some(1.), Some(2.)], categories: vec!["aa".into(), "bb".into()], line: true, color: Some(1), ..Default::default() };
            let g = Chart { groups: vec![Group { kind: Kind::Lines, series: vec![s], ..Default::default() }], no_title: true, on_marks, ..Default::default() };
            let x = |t: &str, v: &[Command]| v.iter().find_map(|c| if let Command::Text { x, shape, .. } = c { (*shape.text == *t).then_some(*x) } else { None }).unwrap();
            let v = draw_new(&g, 0., 0., 300., 200., &mut f);
            x("bb", &v) - x("aa", &v)
        };
        let (on, between) = (first(Some(true)), first(Some(false)));
        assert!(on > between * 1.6, "{on} {between}");
        assert_eq!(between, first(None));
    }
    /// The lines across the names go through the points when these begin on the axis, and between them if not.
    #[test]
    fn the_grid_goes_with_the_points() {
        let mut f = Fonts::default();
        let mut lines = |on_marks| {
            let s = Series { values: vec![Some(1.); 4], categories: (0..4).map(|i| format!("n{i}")).collect(), line: true, color: Some(1), ..Default::default() };
            let mut g = Chart { groups: vec![Group { kind: Kind::Lines, series: vec![s], ..Default::default() }], no_title: true, on_marks: Some(on_marks), ..Default::default() };
            (g.x.grid, g.x.grid_color) = (true, Some(0x123456));
            draw_new(&g, 0., 0., 300., 200., &mut f).iter().filter(|c| matches!(c, Command::Line { color: 0x123456, .. })).count()
        };
        assert_eq!((lines(true), lines(false)), (4, 5));
    }
    /// A line that lets the paper be seen is not mixed with white, which would shine over something dark.
    #[test]
    fn the_grid_can_be_see_through() {
        let mut f = Fonts::default();
        let mut veils = |grid_color| {
            let s = Series { values: vec![Some(1.); 4], categories: (0..4).map(|i| format!("n{i}")).collect(), color: Some(1), ..Default::default() };
            let mut g = Chart { groups: vec![Group { series: vec![s], ..Default::default() }], no_title: true, ..Default::default() };
            (g.y.grid, g.y.grid_color, g.y.grid_veil) = (true, Some(grid_color), Some((0x204060, 0.5)));
            draw_new(&g, 0., 0., 300., 200., &mut f).iter().filter(|c| matches!(c, Command::Figure(f) if f.stroke.is_some_and(|s| s.color == 0x204060 && s.alpha == 0.5))).count()
        };
        assert!(veils(mix(0xFFFFFF, 0x204060, 0.5)) > 2);
        // Another colour chosen later has none.
        assert_eq!(veils(0x112233), 0);
    }
    /// Stacked, what is below zero takes from the pile of a line, and goes down from the axis in bars.
    #[test]
    fn lines_pile_up_with_what_is_below_zero() {
        let mut f = Fonts::default();
        let mut top = |kind| {
            let s = |v: f64, c| Series { values: vec![Some(v), Some(v)], categories: vec!["a".into(), "b".into()], line: true, color: Some(c), ..Default::default() };
            let g = Chart { groups: vec![Group { kind, grouping: Grouping::Yes, series: vec![s(8., 1), s(-3., 2), s(5., 3)], ..Default::default() }], no_title: true, ..Default::default() };
            let v = draw_new(&g, 0., 0., 300., 200., &mut f);
            [1, 2, 3].map(|n| v.iter().find_map(|c| match c {
                Command::Line { y0, y1, color, .. } if *color == n && y0 == y1 => Some(*y0),
                Command::Rect { y, color, .. } if *color == n => Some(*y),
                _ => None,
            }).unwrap())
        };
        let [a, b, c] = top(Kind::Lines);
        // 8, 5 and 10, from the top.
        assert!(c < a && a < b && ((b - a) - 1.5 * (a - c)).abs() < 1., "{a} {b} {c}");
        let [a, b, c] = top(Kind::Bars { horizontal: false });
        assert!(c < a && a < b, "{a} {b} {c}");
        // From the axis, with the bar of 3 under that of 8.
        assert!((b - a) / (a - c) > 1.55, "{a} {b} {c}");
    }
    /// Marks that nobody chose are one for each series, also in the legend.
    #[test]
    fn automatic_marks_are_told_apart() {
        let mut f = Fonts::default();
        let s = |c| Series { name: "S".into(), values: vec![Some(c as f64), Some(2.)], line: true, color: Some(c), ..Default::default() };
        let mut g = Chart { groups: vec![Group { kind: Kind::Lines, markers: true, series: vec![s(1), s(2), s(3)], ..Default::default() }], no_title: true, legend: Some(Pos::Right), ..Default::default() };
        let mut corners = |g: &Chart| {
            let v = draw_new(g, 0., 0., 400., 200., &mut f);
            [1, 2, 3].map(|n| v.iter().filter_map(|c| if let Command::Polygon { points, color } = c { (*color == n).then_some((points.len(), points[0].0 == points[1].0)) } else { None }).collect::<Vec<_>>())
        };
        let v = corners(&g);
        assert!(v.iter().all(|m| m.len() == 3 && m.iter().all(|x| x.0 == m[0].0)), "{v:?}");
        assert_eq!(v.map(|m| m[0].0), [4, 4, 3]);
        g.groups[0].series[0].marker = Some(Marker { symbol: Symbol::Circle, ..Default::default() });
        assert_eq!(corners(&g)[0][0].0, 12);
    }
    #[test]
    fn an_axis_crosses_where_it_is_told_and_its_texts_follow() {
        use ooxml::chart::Marks;
        let mut f = Fonts::default();
        let line = |v: &[Command], color: Color| v.iter().filter_map(|c| if let Command::Line { x0, y0, x1, y1, color: k, .. } = c { (*k == color).then_some([*x0, *y0, *x1, *y1]) } else { None }).collect::<Vec<_>>();
        let text = |v: &[Command], s: &str| v.iter().find_map(|c| if let Command::Text { y, shape, .. } = c { (*shape.text == *s).then_some(*y) } else { None }).unwrap();
        let axis = |cross| Axis { cross, line: AxisLine::Color(7), marks: Marks::Out, ..Default::default() };
        let s = Series { values: vec![Some(10.), Some(-10.)], categories: vec!["aa".into(), "bb".into()], color: Some(1), ..Default::default() };
        let mut g = Chart { groups: vec![Group { series: vec![s], ..Default::default() }], x: axis(None), no_title: true, ..Default::default() };
        // At zero, in the middle, with the names right under it and a little mark at each side of them.
        let v = draw_new(&g, 0., 0., 300., 200., &mut f);
        let l = line(&v, 7);
        assert_eq!(l.len(), 4);
        assert!((l[0][1] - text(&v, "0")).abs() < 5. && l[1][3] != l[1][1], "{l:?}");
        assert!((text(&v, "aa") - l[0][1]).abs() < 20.);
        // Over the bars that go through them.
        let last = |f: &dyn Fn(&Command) -> bool| v.iter().rposition(f).unwrap();
        assert!(last(&|c| matches!(c, Command::Text { shape, .. } if *shape.text == *"bb")) > last(&|c| matches!(c, Command::Rect { color: 1, .. })));
        // Sent to the bottom, and crossing at -5.
        g.x.ticks = Ticks::Low;
        let low = draw_new(&g, 0., 0., 300., 200., &mut f);
        assert!(text(&low, "aa") > 170.);
        g.x.cross = Some(-5.);
        assert!(line(&draw_new(&g, 0., 0., 300., 200., &mut f), 7)[0][1] > line(&low, 7)[0][1] + 20.);
        // Values that make no sense.
        for cross in [f64::MAX, f64::MIN, 0.5, 3.] {
            for kind in KINDS {
                g.groups[0].kind = kind;
                (g.x, g.y) = (axis(Some(cross)), Axis { minor_step: Some(1e-300), minor_marks: Marks::Cross, minor_grid: true, ..axis(Some(cross)) });
                assert!(draw_new(&g, 0., 0., 300., 200., &mut f).len() < 2_000);
            }
        }
    }
    #[test]
    fn a_chart_that_did_not_change_is_kept() {
        let mut f = Fonts::default();
        let mut g = every_option(Kind::Lines, vec![Some(1.), Some(2.)]);
        let same = |a: &[Command], b: &[Command]| format!("{a:?}") == format!("{b:?}");
        let a = draw(&g, 10., 20., 300., 200., &mut f);
        assert!(same(&a, &draw(&g, 10., 20., 300., 200., &mut f)) && f.charts.v.len() == 1);
        assert_eq!(a.len(), draw_new(&g, 10., 20., 300., 200., &mut f).len());
        assert!(!same(&a, &draw(&g, 0., 20., 300., 200., &mut f)) && f.charts.v.len() == 1);
        g.y.max = Some(9.);
        assert!(!same(&a, &draw(&g, 10., 20., 300., 200., &mut f)) && f.charts.v.len() == 2);
        for i in 0..100 {
            draw(&g, 0., 0., 100. + i as f32, 100., &mut f);
        }
        assert_eq!(f.charts.v.len(), MAX_KEPT);
        assert_eq!(f.charts.cmds, f.charts.v.iter().map(|e| e.cmds.len()).sum::<usize>());
    }
    #[test]
    fn numbers_of_an_axis_never_overlap() {
        let mut f = Fonts::default();
        let s = Series { name: "S".into(), values: vec![Some(4.3), Some(5.)], categories: vec!["A rather long name".into(), "Another one, longer".into()], ..Default::default() };
        let mut g = Chart { title: Some("T".into()), groups: vec![Group { series: vec![s], ..Default::default() }], legend: Some(Pos::Bottom), ..Default::default() };
        g.y.font.color = Some(7);
        for (step, turn) in [(None, None), (None, Some(90.)), (Some(0.1), Some(45.))] {
            (g.y.step, g.x.turn) = (step, turn);
            for h in [90., 130., 165., 300.] {
                let mut v: Vec<(f32, f32)> = draw_at(&g, [0., 0., 360., h], 1., &mut f).iter().filter_map(|c| if let Command::Text { y, size, color: 7, .. } = c { Some((*y, *size)) } else { None }).collect();
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                assert!(v.windows(2).all(|w| w[1].0 - w[0].0 >= w[0].1 * 0.9), "{h} {step:?} {v:?}");
                assert!(h < 165. || v.len() > 1 && v[0].1 == 10., "{h} {v:?}");
            }
        }
    }
    /// Long names go in lines, or are cut if they cannot: they do not flatten the chart.
    #[test]
    fn long_names_leave_room_for_the_chart() {
        let mut f = Fonts::default();
        let seen = |g: &Chart, h: f32, f: &mut Fonts| -> (f32, Vec<(f32, f32, f32, String)>) {
            let v = draw_at(g, [0., 0., 480., h], 1., f);
            // As high as the numbers of the other axis go.
            let up: Vec<f32> = v.iter().filter_map(|c| if let Command::Text { y, color: 8, .. } = c { Some(*y) } else { None }).collect();
            let bars = up.iter().copied().fold(0., f32::max) - up.iter().copied().fold(f32::MAX, f32::min);
            (bars, v.iter().filter_map(|c| if let Command::Text { x, y, shape, size, rotation, color: 7 } = c { Some((*rotation, *x + shape.width * size, *y, shape.text.to_string())) } else { None }).collect())
        };
        let chart = |names: [&str; 4]| {
            let s = Series { name: "S".into(), values: [4., 5., 3., 5.].map(Some).to_vec(), categories: names.map(String::from).to_vec(), ..Default::default() };
            let mut g = Chart { groups: vec![Group { series: vec![s], ..Default::default() }], ..Default::default() };
            (g.x.font.color, g.y.font.color) = (Some(7), Some(8));
            g
        };
        let long = ["Maintenance of the common buildings", "Transport and travel of the staff", "Insurance of all the vehicles", "Rent"];
        let one = ["Internationalisation_of_the_whole_company", "Telecommunications_of_the_whole_company", "Electricity", "Rent"];
        for solid in [None, Some(Default::default())] {
            for h in [160., 220., 300.] {
                let mut g = chart(long);
                g.groups[0].solid = solid.clone();
                let (bars, texts) = seen(&g, h, &mut f);
                assert!(bars > h * 0.3 && texts.iter().all(|t| t.0 == 0. && t.2 < h), "{h} {bars} {texts:?}");
                let words: Vec<String> = texts.iter().map(|t| t.3.clone()).collect();
                assert!(h < 200. || words.join(" ").contains("Transport and") && words.len() > 6, "{words:?}");
                // Words that do not fit in a line lean, and are cut.
                let mut g = chart(one);
                g.groups[0].solid = solid.clone();
                let (bars, texts) = seen(&g, h, &mut f);
                assert!(bars > h * 0.2 && texts.iter().all(|t| t.0 == 45. && t.2 < h), "{h} {bars} {texts:?}");
                assert!(texts[0].3.ends_with('…') || h > 250.);
            }
        }
        // Those that leaned well go on leaning, and those that have been turned stay so.
        let (_, texts) = seen(&chart(["January of the year 2026, all", "February of the year 2026", "March of the year 2026, all", "April"]), 500., &mut f);
        assert!(texts.iter().all(|t| t.0 == 45.), "{texts:?}");
        let mut g = chart(long);
        g.x.turn = Some(90.);
        assert!(seen(&g, 300., &mut f).1.iter().all(|t| t.0 == 90.));
    }
    /// Dates and long numbers centred under the ends of an axis are whole.
    #[test]
    fn the_texts_of_the_ends_fit() {
        let mut f = Fonts::default();
        let day = |k: usize| Some(45_000. + k as f64 * 30.5);
        let s = Series { values: vec![Some(1_000_000_000.); 37], dates: (0..37).map(day).collect(), date_format: "dd/mm/yyyy".into(), ..Default::default() };
        let mut g = Chart { groups: vec![Group { kind: Kind::Lines, series: vec![s], ..Default::default() }], ..Default::default() };
        g.x.font.color = Some(7);
        g.y.font.color = Some(7);
        for (kind, reversed) in [(Kind::Lines, false), (Kind::Lines, true), (Kind::Area, false), (Kind::Dispersion, false), (Kind::Bars { horizontal: true }, false)] {
            (g.groups[0].kind, g.x.reversed) = (kind, reversed);
            for w in [240., 330., 480.] {
                let v = draw_at(&g, [0., 0., w, 200.], 1., &mut f);
                let ends: Vec<(f32, f32)> = v.iter().filter_map(|c| if let Command::Text { x, shape, color: 7, .. } = c { Some((*x, *x + shape.width)) } else { None }).collect();
                assert!(ends.len() > 2 && ends.iter().all(|e| e.0 >= 0. && e.1 <= w), "{kind:?} {reversed} {w} {ends:?}");
            }
        }
    }
    #[test]
    fn letters_and_turns_are_seen() {
        let mut f = Fonts::default();
        let s = Series { name: "S".into(), values: vec![Some(1.), Some(2.)], categories: vec!["A name".into(), "Another".into()], ..Default::default() };
        let mut g = Chart { title: Some("T".into()), groups: vec![Group { series: vec![s], ..Default::default() }], ..Default::default() };
        let texts = |g: &Chart, unit: f32, f: &mut Fonts| -> Vec<(f32, Color, f32)> { draw_at(g, [0., 0., 400. * unit, 300. * unit], unit, f).iter().filter_map(|c| if let Command::Text { size, color, rotation, .. } = c { Some((*size, *color, *rotation)) } else { None }).collect() };
        assert_eq!(texts(&g, 1., &mut f)[0], (18., GRAY, 0.));
        // What the chart says is for all, and each one may say more. Points are points.
        g.font = Font { size: Some(12.), color: Some(5), ..Default::default() };
        g.x.font.color = Some(6);
        g.x.turn = Some(30.);
        for unit in [1., 2.] {
            let v = texts(&g, unit, &mut f);
            assert!((v[0].0 - 14.4 * unit).abs() < 0.01 && v[0].1 == 5);
            assert_eq!(v.iter().filter(|t| **t == (12. * unit, 6, 30.)).count(), 2, "{v:?}");
        }
        // Names that do not fit lean on their own, unless the file says they do not.
        g.x = Axis::default();
        g.groups[0].series[0].categories = vec!["A_name_far_longer_than_its_place".into(); 2];
        g.groups[0].series[0].values = vec![Some(1.); 6];
        assert!(texts(&g, 1., &mut f).iter().any(|t| t.2 == 45.));
        g.x.turn = Some(0.);
        assert!(texts(&g, 1., &mut f).iter().all(|t| t.2 == 0.));
    }
    #[test]
    fn options_are_seen() {
        let mut f = Fonts::default();
        let s = |v: &[f64]| Series { name: "S".into(), values: v.iter().copied().map(Some).collect(), line: true, ..Default::default() };
        let bars = |q: Group, x: Axis, f: &mut Fonts| -> Vec<[f32; 4]> {
            let g = Chart { groups: vec![q], x, ..Default::default() };
            draw(&g, 0., 0., 400., 300., f).iter().skip(2).filter_map(|c| if let Command::Rect { x, y, w, h, .. } = c { Some([*x, *y, *w, *h]) } else { None }).collect()
        };
        let q = || Group { series: vec![s(&[1., 2.]), s(&[2., 4.])], ..Default::default() };
        let a = bars(q(), Axis::default(), &mut f);
        assert_eq!(a.len(), 4);
        // Reversed: a mirror.
        let b = bars(q(), Axis { reversed: true, ..Default::default() }, &mut f);
        assert!(a[0][0] < a[1][0] && b[0][0] > b[1][0]);
        // On top of each other, and wider with less space between them.
        let c = bars(Group { overlap: 100, ..q() }, Axis::default(), &mut f);
        assert!((c[0][0] - c[2][0]).abs() < 0.01 && c[0][2] > a[0][2]);
        assert!(bars(Group { gap: 0, ..q() }, Axis::default(), &mut f)[0][2] > a[0][2]);
        // Two rings have the slices of both series; a pie, only of the first.
        for (stub, n) in [(true, 4), (false, 2)] {
            let g = Chart { groups: vec![Group { kind: Kind::Circular { stub }, ..q() }], ..Default::default() };
            assert_eq!(draw(&g, 0., 0., 400., 300., &mut f).iter().filter(|c| matches!(c, Command::Polygon { .. })).count(), n);
        }
    }
    #[test]
    fn many_coloured_points_do_not_take_long() {
        let s = Series { values: vec![Some(1.); 20_000], point_colors: (0..20_000).map(|i| (i, i as Color)).collect(), ..Default::default() };
        let mut f = Fonts::default();
        for kind in [Kind::Circular { stub: true }, Kind::Bars { horizontal: false }] {
            let g = Chart { groups: vec![Group { kind, series: vec![s.clone(); 24], ..Default::default() }], ..Default::default() };
            let t = testdir::CpuTimer::start();
            draw_new(&g, 0., 0., 400., 300., &mut f);
            assert!(t.elapsed().as_millis() < 2500, "{kind:?} {:?}", t.elapsed());
        }
    }
    #[test]
    fn numbers_as_far_as_they_go() {
        let far = f64::MAX * 0.9;
        for (a, b) in [(-far, far), (-f64::MAX, f64::MAX), (0., f64::MAX), (-f64::MAX, 0.), (f64::MAX, f64::MAX)] {
            for fixed in [(None, None), (Some(-far), Some(far)), (Some(far), None), (None, Some(-far))] {
                let (x, y, p) = scale(a, b, fixed, 5.);
                assert!(x < y && p > 0. && [x, y, p, y - x].iter().all(|v| v.is_finite()), "{a} {b} {fixed:?}: {x} {y} {p}");
            }
        }
        let mut f = Fonts::default();
        for kind in KINDS {
            let s = Series { xs: vec![-far, far], values: vec![Some(-far), Some(far)], line: true, ..Default::default() };
            for cross in [None, Some(0.)] {
                let axis = Axis { cross, ..Default::default() };
                draw_new(&Chart { groups: vec![Group { kind, series: vec![s.clone()], ..Default::default() }], x: axis.clone(), y: axis, ..Default::default() }, 0., 0., 400., 300., &mut f);
            }
        }
    }
}
