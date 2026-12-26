//! What each thing drawn in a chart is part of, for the mouse: a series, a point, an axis, the legend…
//! It comes from the very commands that draw it, and is only noted down when somebody asks.
use super::{Which, D};
use crate::Command;
use ooxml::chart::{Chart, Modern};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The background of the chart, and that of its data.
    Area,
    Wall,
    Title(Which),
    Legend,
    Table,
    /// That of the categories, that of the values and the second one.
    Axis(usize),
    Grid(usize),
    /// By its place in the chart, and that of the point in it.
    Series(usize),
    Point(usize, usize),
    Labels(usize),
    Label(usize, usize),
    Trend(usize),
    Errors(usize),
}
impl Part {
    /// The series of a point, and the labels one is of.
    pub fn whole(self) -> Part {
        match self {
            Part::Point(s, _) => Part::Series(s),
            Part::Label(s, _) => Part::Labels(s),
            p => p,
        }
    }
}

type P = (f32, f32);
/// Left, top, right and bottom.
type Bounds = [f32; 4];

/// What is noted down while drawing.
#[derive(Default)]
pub(super) struct Log {
    tags: Vec<Tag>,
    regions: Vec<(Part, [f32; 4])>,
    /// Where the points of the lines are.
    dots: Vec<(usize, usize, P)>,
}
/// These commands are that part. The quiet ones are pressed, but not outlined.
#[derive(Clone, Copy)]
pub(super) struct Tag {
    from: usize,
    to: usize,
    part: Part,
    quiet: bool,
}

impl D<'_> {
    /// What has been drawn since `from` is that.
    #[inline]
    pub(super) fn tag(&mut self, from: usize, part: Part) {
        if self.log.is_some() {
            self.note(from, part, false);
        }
    }
    #[inline]
    pub(super) fn tag_quiet(&mut self, from: usize, part: Part) {
        if self.log.is_some() {
            self.note(from, part, true);
        }
    }
    #[cold]
    fn note(&mut self, from: usize, part: Part, quiet: bool) {
        let to = self.o.len();
        if let Some(l) = self.log.as_mut().filter(|_| from < to) {
            l.tags.push(Tag { from, to, part, quiet });
        }
    }
    pub(super) fn region(&mut self, part: Part, r: [f32; 4]) {
        if let Some(l) = &mut self.log {
            l.regions.push((part, r));
        }
    }
    /// Where the points of a series are, if somebody asks.
    pub(super) fn dots(&mut self, series: usize, at: impl Iterator<Item = (usize, P)>) {
        if let Some(l) = &mut self.log {
            l.dots.extend(at.map(|(i, p)| (series, i, p)));
        }
    }
    /// Takes away what has been drawn since `from`, to put it over what comes next.
    pub(super) fn hold(&mut self, from: usize) -> (Vec<Command>, Vec<Tag>) {
        let mut tags = vec![];
        if let Some(l) = &mut self.log {
            l.tags.retain(|t| {
                let held = t.from >= from;
                if held {
                    tags.push(Tag { from: t.from - from, to: t.to - from, ..*t });
                }
                !held
            });
        }
        (self.o.split_off(from), tags)
    }
    pub(super) fn put_back(&mut self, (v, tags): (Vec<Command>, Vec<Tag>)) {
        let n = self.o.len();
        self.o.extend(v);
        if let Some(l) = &mut self.log {
            l.tags.extend(tags.into_iter().map(|t| Tag { from: t.from + n, to: t.to + n, ..t }));
        }
    }
}

enum Shape {
    Fill(Vec<P>),
    /// Points, whether it is closed, and half of its thickness.
    Line(Vec<P>, bool, f32),
    Text(Vec<P>),
}
impl Shape {
    fn points(&self) -> &[P] {
        let (Shape::Fill(v) | Shape::Line(v, ..) | Shape::Text(v)) = self;
        v
    }
}
struct Item {
    part: Part,
    quiet: bool,
    shapes: Vec<Shape>,
    bounds: Bounds,
}

/// What the parts of a chart are and where, from its corner.
pub struct Parts {
    /// As they are painted.
    items: Vec<Item>,
    regions: Vec<(Part, [f32; 4])>,
    dots: Vec<(usize, usize, P)>,
}

/// How a chosen part is marked.
#[derive(Default, Debug, PartialEq)]
pub struct Marked {
    /// Lines, and whether each one is closed.
    pub lines: Vec<(Vec<P>, bool)>,
    pub grips: Vec<P>,
}

const NOTHING: Bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
/// More outlines than these tell nothing.
const MOST_LINES: usize = 1_000;
const MOST_GRIPS: usize = 200;

fn bounds<'a>(v: impl Iterator<Item = &'a P>) -> Bounds {
    v.fold(NOTHING, |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
}
fn join(a: Bounds, b: Bounds) -> Bounds {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
fn corners([x0, y0, x1, y1]: Bounds) -> Vec<P> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}
fn within(b: Bounds, (x, y): P, slack: f32) -> bool {
    x >= b[0] - slack && x <= b[2] + slack && y >= b[1] - slack && y <= b[3] + slack
}
fn holds(v: &[P], (x, y): P) -> bool {
    let mut inside = false;
    let mut b = v[v.len() - 1];
    for &a in v {
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        b = a;
    }
    inside
}
fn far(a: P, b: P, p: P) -> f32 {
    let d = (b.0 - a.0, b.1 - a.1);
    let long = d.0 * d.0 + d.1 * d.1;
    let k = if long > 0. { (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / long).clamp(0., 1.) } else { 0. };
    (a.0 + d.0 * k - p.0).hypot(a.1 + d.1 * k - p.1)
}
/// The smallest shape without hollows with all those points in it.
fn hull(mut v: Vec<P>) -> Vec<P> {
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    v.dedup();
    if v.len() < 3 {
        return v;
    }
    let turn = |a: P, b: P, c: P| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let side = |v: &mut dyn Iterator<Item = P>| {
        let mut o: Vec<P> = vec![];
        for p in v {
            while o.len() > 1 && turn(o[o.len() - 2], o[o.len() - 1], p) <= 0. {
                o.pop();
            }
            o.push(p);
        }
        o.pop();
        o
    };
    let mut o = side(&mut v.iter().copied());
    o.extend(side(&mut v.iter().rev().copied()));
    o
}

fn shapes_of(c: &Command, o: &mut Vec<Shape>) {
    match c {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } => o.push(Shape::Fill(corners([*x, *y, x + w, y + h]))),
        Command::Line { x0, y0, x1, y1, thickness, .. } => o.push(Shape::Line(vec![(*x0, *y0), (*x1, *y1)], false, thickness / 2.)),
        Command::Polygon { points, .. } if points.len() > 2 => o.push(Shape::Fill(points.clone())),
        Command::Figure(f) => {
            let half = f.stroke.as_ref().map_or(0., |s| s.thickness / 2.);
            o.extend(f.contours.iter().filter(|c| c.0.len() > 1).map(|(v, closed)| if f.fill.is_some() && v.len() > 2 { Shape::Fill(v.clone()) } else { Shape::Line(v.clone(), *closed, half) }));
        }
        Command::Text { x, y, size, shape, rotation, .. } if shape.width > 0. => {
            let (sn, cs) = rotation.to_radians().sin_cos();
            let (w, up, down) = (shape.width * size, size * 0.8, size * 0.25);
            o.push(Shape::Text([(0., -up), (w, -up), (w, down), (0., down)].map(|(a, b)| (x + a * cs + b * sn, y - a * sn + b * cs)).to_vec()));
        }
        _ => {}
    }
}

/// All those of a chart of that size, as `draw_under` paints it.
pub fn parts(g: &Chart, (w, h): (f32, f32), unit: f32, room: f32, f: &mut crate::Fonts) -> Parts {
    let made = super::make(g, [0., 0., w, h], unit, room, true, f);
    let Log { tags, regions, dots } = made.log.map(|l| *l).unwrap_or_default();
    // The points were put in the order of their dates.
    let order = g.plain().date_order();
    let point = |i: usize| order.as_ref().and_then(|o| o.get(i).copied()).unwrap_or(i);
    let several = g.series().count().max(1);
    let own = |p: Part| match (&g.modern, p) {
        (None, Part::Point(s, i)) => Part::Point(s, point(i)),
        (None, Part::Label(s, i)) => Part::Label(s, point(i)),
        (Some(Modern::Waterfall { .. } | Modern::Funnel), Part::Point(_, i)) => Part::Point(0, i),
        (Some(Modern::Waterfall { .. } | Modern::Funnel), Part::Label(_, i)) => Part::Label(0, i),
        // A box of each series for each category.
        (Some(Modern::Boxes { .. }), Part::Point(_, i)) => Part::Series(i % several),
        (Some(_), Part::Series(_) | Part::Point(..) | Part::Trend(_) | Part::Errors(_)) => Part::Series(0),
        (Some(_), Part::Labels(_) | Part::Label(..)) => Part::Labels(0),
        (_, p) => p,
    };
    let items = tags.iter().filter_map(|t| {
        let mut shapes = vec![];
        made.cmds.get(t.from..t.to)?.iter().for_each(|c| shapes_of(c, &mut shapes));
        shapes.retain(|s| s.points().iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        let bounds = bounds(shapes.iter().flat_map(|s| s.points()));
        (!shapes.is_empty()).then_some((t.from, Item { part: own(t.part), quiet: t.quiet, shapes, bounds }))
    });
    let mut items: Vec<(usize, Item)> = items.collect();
    items.sort_by_key(|i| i.0);
    let mut items: Vec<Item> = items.into_iter().map(|i| i.1).collect();
    let titles = made.titles.iter().map(|t| {
        let [x, y, w, h] = t.area;
        let bounds = [x, y, x + w, y + h];
        Item { part: Part::Title(t.which), quiet: false, shapes: vec![Shape::Text(corners(bounds))], bounds }
    });
    items.extend(titles);
    let dots = if g.modern.is_some() { vec![] } else { dots.into_iter().map(|(s, i, p)| (s, point(i), p)).collect() };
    Parts { items, regions, dots }
}

impl Item {
    fn hit(&self, p: P, slack: f32) -> bool {
        within(self.bounds, p, slack + 1.) && self.shapes.iter().any(|s| match s {
            Shape::Text(v) => within(bounds(v.iter()), p, 1.) && holds(v, p),
            Shape::Fill(v) => {
                let b = bounds(v.iter());
                // What is thinner than the mouse can aim at takes something from its sides.
                let thin = |a: f32, b: f32| if b - a < 2. * slack { slack / 2. } else { 0. };
                let (dx, dy) = (thin(b[0], b[2]), thin(b[1], b[3]));
                holds(v, p) || (dx > 0. || dy > 0.) && within([b[0] - dx, b[1] - dy, b[2] + dx, b[3] + dy], p, 0.)
            }
            Shape::Line(v, closed, half) => {
                let near = |a: P, b: P| far(a, b, p) <= half + slack;
                v.windows(2).any(|w| near(w[0], w[1])) || *closed && near(v[v.len() - 1], v[0])
            }
        })
    }
}

impl Parts {
    /// What is there, the point or the label if it is one of them. `slack`: how far from a line is still on it.
    pub fn at(&self, x: f32, y: f32, slack: f32) -> Option<Part> {
        let p = (x, y);
        let box_of = |part: Part| self.bounds(part).is_some_and(|b| within(b, p, slack));
        let region = |part: Part| self.regions.iter().any(|r| r.0 == part && x >= r.1[0] && y >= r.1[1] && x <= r.1[0] + r.1[2] && y <= r.1[1] + r.1[3]);
        let found = self.items.iter().rev().find(|i| i.hit(p, slack)).map(|i| i.part);
        // Among the names of an axis, or the entries of the legend, there is nothing else.
        let found = found.or_else(|| (0..3).map(Part::Axis).chain([Part::Legend, Part::Table]).find(|k| box_of(*k) && (!matches!(k, Part::Axis(_)) || !region(Part::Wall))));
        match found {
            Some(Part::Series(s)) => {
                let near = |d: &P| (d.0 - x).hypot(d.1 - y);
                Some(self.dots.iter().filter(|d| d.0 == s).min_by(|a, b| near(&a.2).total_cmp(&near(&b.2))).map_or(Part::Series(s), |d| Part::Point(s, d.1)))
            }
            Some(p) => Some(p),
            None => [Part::Wall, Part::Area].into_iter().find(|p| region(*p)),
        }
    }
    /// The box around a part. It is that of what is written, for an axis.
    pub fn bounds(&self, part: Part) -> Option<Bounds> {
        if let Some((_, r)) = self.regions.iter().find(|r| r.0 == part) {
            return Some([r[0], r[1], r[0] + r[2], r[1] + r[3]]);
        }
        let mine = |i: &&Item| i.part == part || i.part.whole() == part;
        let b = self.items.iter().filter(mine).fold(NOTHING, |b, i| join(b, i.bounds));
        let b = self.dots.iter().filter(|d| part == Part::Point(d.0, d.1)).fold(b, |b, d| join(b, [d.2 .0, d.2 .1, d.2 .0, d.2 .1]));
        (b[0] <= b[2]).then_some(b)
    }
    /// The parts there are, from the outside in, without the points one by one.
    pub fn list(&self) -> Vec<Part> {
        let mut series: Vec<usize> = self.items.iter().filter_map(|i| match i.part.whole() {
            Part::Series(s) | Part::Labels(s) | Part::Trend(s) | Part::Errors(s) => Some(s),
            _ => None,
        }).collect();
        series.sort_unstable();
        series.dedup();
        let first = [Part::Area, Part::Title(Which::Chart), Part::Legend, Part::Wall];
        let axes = [(0, Which::X), (1, Which::Y), (2, Which::Y2)].into_iter().flat_map(|(k, t)| [Part::Axis(k), Part::Title(t), Part::Grid(k)]);
        let series = series.into_iter().flat_map(|s| [Part::Series(s), Part::Labels(s), Part::Trend(s), Part::Errors(s)]);
        let seen: Vec<Part> = self.items.iter().map(|i| i.part.whole()).fold(vec![], |mut v, p| {
            if v.last() != Some(&p) {
                v.push(p);
            }
            v
        });
        let there = |p: &Part| self.regions.iter().any(|r| r.0 == *p) || seen.contains(p);
        first.into_iter().chain(axes).chain([Part::Table]).chain(series).filter(there).collect()
    }
    /// The points of a series that are seen, or those with a label.
    pub fn points(&self, of: Part) -> Vec<usize> {
        let mut v: Vec<usize> = match of.whole() {
            Part::Series(s) => self.items.iter().filter_map(|i| if let Part::Point(k, i) = i.part { (k == s).then_some(i) } else { None }).chain(self.dots.iter().filter(|d| d.0 == s).map(|d| d.1)).collect(),
            Part::Labels(s) => self.items.iter().filter_map(|i| if let Part::Label(k, i) = i.part { (k == s).then_some(i) } else { None }).collect(),
            _ => vec![],
        };
        v.sort_unstable();
        v.dedup();
        v
    }
    /// How a part is shown to be the chosen one; nothing if it is not there.
    pub fn marked(&self, part: Part) -> Marked {
        let mut m = Marked::default();
        let framed = |m: &mut Marked, b: Bounds, out: f32| {
            let v = corners([b[0] - out, b[1] - out, b[2] + out, b[3] + out]);
            m.grips.extend(v.iter().copied());
            m.lines.push((v, true));
        };
        let mine = || self.items.iter().filter(|i| i.part == part || i.part.whole() == part).take(MOST_LINES);
        match part {
            Part::Area | Part::Wall => {
                if let Some(b) = self.bounds(part) {
                    framed(&mut m, b, if part == Part::Area { -4. } else { 0. });
                }
            }
            Part::Title(_) | Part::Legend | Part::Table | Part::Axis(_) | Part::Label(..) => {
                if let Some(b) = self.bounds(part) {
                    framed(&mut m, b, 3.);
                }
            }
            Part::Labels(_) => mine().for_each(|i| m.lines.push((corners([i.bounds[0] - 2., i.bounds[1] - 2., i.bounds[2] + 2., i.bounds[3] + 2.]), true))),
            Part::Grid(_) | Part::Trend(_) | Part::Errors(_) => {
                for i in mine() {
                    for s in &i.shapes {
                        if let Shape::Line(v, closed, _) = s {
                            m.lines.push((v.clone(), *closed));
                            m.grips.extend(v.first().into_iter().chain(v.last()).filter(|_| !closed && !matches!(part, Part::Errors(_))));
                        }
                    }
                }
            }
            Part::Series(s) if self.dots.iter().any(|d| d.0 == s) => m.grips.extend(self.dots.iter().filter(|d| d.0 == s).map(|d| d.2)),
            Part::Point(s, k) if self.dots.iter().any(|d| (d.0, d.1) == (s, k)) => {
                if let Some(b) = self.bounds(part) {
                    framed(&mut m, b, 4.);
                }
            }
            Part::Series(_) | Part::Point(..) => {
                for i in mine().filter(|i| !i.quiet) {
                    let fills: Vec<&Vec<P>> = i.shapes.iter().filter_map(|s| if let Shape::Fill(v) = s { Some(v) } else { None }).collect();
                    let v = match (&fills[..], i.part) {
                        ([], _) => {
                            m.lines.extend(i.shapes.iter().filter_map(|s| if let Shape::Line(v, c, _) = s { Some((v.clone(), *c)) } else { None }));
                            continue;
                        }
                        ([one], _) => vec![(*one).clone()],
                        // The faces of a body.
                        (v, Part::Point(..)) => vec![hull(v.iter().flat_map(|v| v.iter().copied()).collect())],
                        (v, _) => v.iter().map(|v| (*v).clone()).collect(),
                    };
                    for v in v {
                        // The ends of an arc, and not all that make it.
                        if v.len() <= 8 {
                            m.grips.extend(&v);
                        }
                        m.lines.push((v, true));
                    }
                }
            }
        }
        m.lines.truncate(MOST_LINES);
        if m.grips.len() > MOST_GRIPS {
            let every = m.grips.len().div_ceil(MOST_GRIPS);
            m.grips = m.grips.iter().copied().step_by(every).collect();
        }
        m
    }
}

#[cfg(test)]
#[path = "pick_tests.rs"]
mod tests;
