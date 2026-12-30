//! The lines of a sheet glued to its shapes, pictures and charts: where they can be joined, and how they
//! follow them. Points are in pixels of the sheet; as in Excel, an end stays on the site it was put on.
use crate::edit::{Editor, R};
use crate::objects::{anchor, bbox};
use crate::objects_many::{frame_of, prefix, put_anchor, set_frame, DML};
use crate::shapes::{Outline, Shape};
use crate::{Anchor, Content, Object, Range, Sheet, Workbook};
use ooxml::connector::{follow, route, same_side, around, ConnectorKind, Joined, Line, Way, Xf, FIXED};
use ooxml::shapes as preset;
use ooxml::tree::{Child, Elem, Tree};
use std::collections::HashMap;

type P = (f64, f64);
/// Points in a pixel: the ways of the connectors are worked out in points.
const PT: f64 = 0.75;
/// The middle of each side, as Excel numbers them.
const SIDES: &[P] = &[(0.5, 0.), (0., 0.5), (0.5, 1.), (1., 0.5)];
/// Something has moved from here on.
const MOVED: f64 = 0.3;

/// What an end is glued to: an object, in a group one of its members, and which of its sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Join {
    pub object: usize,
    pub member: usize,
    pub site: usize,
}
/// What there is to glue an end to at some point.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    /// With the nearest of its sites.
    pub join: Join,
    pub at: P,
    pub sites: Vec<P>,
}

/// Something that can have a line glued, as it is seen: in a sheet from right to left its place is on the
/// other side, but not what it has inside.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: [f64; 4],
    turn: f32,
    flip: (bool, bool),
    sites: &'static [P],
    /// They are all it has, and in that order.
    known: bool,
}
fn turned(p: P, c: P, degrees: f32) -> P {
    if degrees == 0. {
        return p;
    }
    let (s, k) = f64::from(degrees).to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * k - dy * s, c.1 + dx * s + dy * k)
}
fn far(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
impl Spot {
    fn center(&self) -> P {
        (self.at[0] + self.at[2] / 2., self.at[1] + self.at[3] / 2.)
    }
    fn over(&self, p: P) -> P {
        (if self.flip.0 { 1. - p.0 } else { p.0 }, if self.flip.1 { 1. - p.1 } else { p.1 })
    }
    /// Where a point of it is, from its parts of the width and the height.
    fn place(&self, p: P) -> P {
        let p = self.over(p);
        turned((self.at[0] + p.0 * self.at[2], self.at[1] + p.1 * self.at[3]), self.center(), self.turn)
    }
    /// The other way round.
    fn part(&self, p: P) -> P {
        let p = turned(p, self.center(), -self.turn);
        self.over(((p.0 - self.at[0]) / self.at[2].max(0.01), (p.1 - self.at[1]) / self.at[3].max(0.01)))
    }
    fn holds(&self, p: P, tolerance: f64) -> bool {
        let p = turned(p, self.center(), -self.turn);
        let [x, y, w, h] = self.at;
        p.0 >= x - tolerance && p.0 <= x + w + tolerance && p.1 >= y - tolerance && p.1 <= y + h + tolerance
    }
    /// The side of the box that a point is on, before turning it.
    fn side(&self, part: P) -> u8 {
        preset::side_of_site(&[self.over(part)], 0)
    }
    fn like(&self, o: &Spot) -> bool {
        self.at.iter().zip(&o.at).all(|(a, b)| (a - b).abs() < MOVED) && (self.turn - o.turn).abs() < 0.05 && self.flip == o.flip
    }
    /// In points from there.
    fn xf(&self, from: P) -> Xf {
        let v = |v: f64| (v * PT) as f32;
        Xf { x: v(self.at[0] - from.0), y: v(self.at[1] - from.1), w: v(self.at[2]), h: v(self.at[3]), rot: self.turn, fh: self.flip.0, fv: self.flip.1 }
    }
    fn of(x: &Xf, from: P) -> Spot {
        let v = |v: f32| f64::from(v) / PT;
        Spot { at: [v(x.x) + from.0, v(x.y) + from.1, v(x.w), v(x.h)], turn: x.rot, flip: (x.fh, x.fv), sites: SIDES, known: true }
    }
    fn mirrored(self, rtl: bool) -> Spot {
        let [x, y, w, h] = self.at;
        if rtl { Spot { at: [-x - w, y, w, h], ..self } } else { self }
    }
    /// The ends of a line in it.
    fn ends(&self) -> [P; 2] {
        [self.place((0., 0.)), self.place((1., 1.))]
    }
}
fn seen(p: P, rtl: bool) -> P {
    if rtl { (-p.0, p.1) } else { p }
}
/// How something is, if a line can be glued to it.
fn spot(at: [f64; 4], c: &Content) -> Option<Spot> {
    let (turn, flip, own) = match c {
        Content::Shape(s) if !s.line => (s.rotation, s.flip, if let Outline::Preset(p, _) = &s.outline { preset::sites(p).or(preset::has_four_sites(p).then_some(SIDES)) } else { None }),
        Content::Image(p) => (p.turn, p.flip, Some(SIDES)),
        Content::Chart(_) => (0., (false, false), Some(SIDES)),
        _ => return None,
    };
    Some(Spot { at, turn, flip, sites: own.unwrap_or(SIDES), known: own.is_some() })
}
fn line_of(o: &Object) -> Option<&Shape> {
    if let Content::Shape(s) = &o.content { Some(&**s).filter(|s| s.line) } else { None }
}

impl Sheet {
    fn spots(&self, k: usize) -> Vec<(usize, Spot)> {
        let Some(o) = self.objects.get(k).filter(|o| !o.art) else { return vec![] };
        let at = bbox(self, &o.anchor);
        let v = match &o.content {
            Content::Group(g) => {
                // From its corner: far down a sheet, the numbers of a group are not that exact.
                let inside = g.placed([0., 0., at[2] as f32, at[3] as f32]).enumerate();
                inside.filter_map(|(m, (b, c))| Some((m, spot([at[0] + f64::from(b[0]), at[1] + f64::from(b[1]), f64::from(b[2]), f64::from(b[3])], &c)?))).collect()
            }
            c => spot(at, c).map(|s| (0, s)).into_iter().collect::<Vec<_>>(),
        };
        v.into_iter().map(|(m, s)| (m, s.mirrored(self.rtl))).collect()
    }
    fn spot_of(&self, j: &Join) -> Option<Spot> {
        self.spots(j.object).into_iter().find(|s| s.0 == j.member).map(|s| s.1)
    }
    fn line_spot(&self, k: usize) -> Option<Spot> {
        let o = self.objects.get(k)?;
        let s = line_of(o)?;
        Some(Spot { at: bbox(self, &o.anchor), turn: s.rotation, flip: s.flip, sites: SIDES, known: true }.mirrored(self.rtl))
    }
    /// Where a line begins and ends. `None` if it is not one.
    pub fn line_ends(&self, k: usize) -> Option<[P; 2]> {
        Some(self.line_spot(k)?.ends().map(|p| seen(p, self.rtl)))
    }
    /// What there is to glue the end of a line to at a point, or that near; not in the object `except`.
    pub fn join_near(&self, p: P, tolerance: f64, except: Option<usize>) -> Option<Near> {
        let q = seen(p, self.rtl);
        for k in (0..self.objects.len()).rev().filter(|k| Some(*k) != except && !self.objects[*k].hidden) {
            // Turned, it is never further from its centre than its corners.
            let [x, y, w, h] = bbox(self, &self.objects[k].anchor);
            if far(p, (x + w / 2., y + h / 2.)) > w.hypot(h) / 2. + tolerance * 2. {
                continue;
            }
            let Some((member, s)) = self.spots(k).into_iter().rev().find(|s| s.1.holds(q, tolerance)) else { continue };
            let sites: Vec<P> = s.sites.iter().map(|x| seen(s.place(*x), self.rtl)).collect();
            let site = (0..sites.len()).min_by(|a, b| far(sites[*a], p).total_cmp(&far(sites[*b], p)))?;
            return Some(Near { join: Join { object: k, member, site }, at: sites[site], sites });
        }
        None
    }
    /// The ends of a line that is let go there: one on a site is glued to it. One anywhere else over something is
    /// too if the line goes from one thing to another, or if it is a connector (`free`): then, to the site that
    /// looks to the other end. The others are left where they are, as a line may point to what is inside of a chart.
    pub fn drop_ends(&self, ends: [P; 2], tolerance: f64, free: bool) -> ([P; 2], [Option<Join>; 2]) {
        self.drop_near(ends, ends.map(|p| self.join_near(p, tolerance, None)), [false; 2], tolerance, free)
    }
    /// The same when only the end `end` of the line `k` is moved; `joins` is what it is glued to now.
    pub fn drop_end(&self, k: usize, end: usize, p: P, joins: [Option<Join>; 2], tolerance: f64) -> Option<([P; 2], [Option<Join>; 2])> {
        let mut ends = self.line_ends(k)?;
        ends[end] = p;
        let free = line_of(self.objects.get(k)?).is_some_and(|s| way_of(s).0.and_then(|p| ConnectorKind::of_preset(&p)).is_some_and(|k| k != ConnectorKind::Straight));
        let mut near = [None, None];
        near[end] = self.join_near(p, tolerance, Some(k));
        near[1 - end] = joins[1 - end].and_then(|j| {
            let sites: Vec<P> = self.spot_of(&j).map(|s| s.sites.iter().map(|x| seen(s.place(*x), self.rtl)).collect())?;
            Some(Near { join: j, at: sites.get(j.site).copied().unwrap_or(ends[1 - end]), sites })
        });
        Some(self.drop_near(ends, near, [end == 1, end == 0], tolerance, free))
    }
    fn drop_near(&self, ends: [P; 2], mut near: [Option<Near>; 2], kept: [bool; 2], tolerance: f64, free: bool) -> ([P; 2], [Option<Join>; 2]) {
        let what = |n: &Option<Near>| n.as_ref().map(|n| (n.join.object, n.join.member));
        let mut on = [0, 1].map(|k| kept[k] || near[k].as_ref().is_some_and(|n| far(n.at, ends[k]) <= tolerance));
        if what(&near[0]) == what(&near[1]) && !(on[0] && on[1]) {
            // Inside of only one thing.
            for k in 0..2 {
                if !on[k] {
                    near[k] = None;
                }
            }
        }
        let both = near.iter().all(Option::is_some);
        for k in 0..2 {
            if !(on[k] || free || both) {
                near[k] = None;
            }
            on[k] &= near[k].is_some();
        }
        // Where each end can be.
        let sites = [0, 1].map(|k| match &near[k] {
            Some(n) if on[k] => vec![(Some(n.join), n.at)],
            Some(n) => n.sites.iter().enumerate().map(|(s, p)| (Some(Join { site: s, ..n.join }), *p)).collect(),
            None => vec![(None, ends[k])],
        });
        let all = sites[0].iter().flat_map(|a| sites[1].iter().map(move |b| (a, b)));
        match all.min_by(|x, y| far(x.0.1, x.1.1).total_cmp(&far(y.0.1, y.1.1))) {
            Some((a, b)) => ([a.1, b.1], [a.0, b.0]),
            None => (ends, [None; 2]),
        }
    }
}

/// The number of a shape in the drawing.
pub(crate) fn number(x: &Elem) -> Option<u32> {
    x.elems().find(|e| e.local().starts_with("nv"))?.child("cNvPr")?.attr("id")?.parse().ok()
}
fn drawn(e: &Elem) -> Option<&Elem> {
    let is = |e: &&Elem| ["sp", "cxnSp", "pic", "grpSp", "graphicFrame"].iter().any(|n| e.is(n));
    // The charts of Office 2016 come with something else for the programs that do not know them.
    e.elems().find(is).or_else(|| e.child("AlternateContent")?.child("Choice")?.elems().find(is))
}
/// Where the things that lines are glued to are, each one looked for once: a group places all that it has.
#[derive(Default)]
struct Spots(HashMap<usize, HashMap<usize, Spot>>);
impl Spots {
    fn of(&mut self, h: &Sheet, (k, m): (usize, usize)) -> Option<Spot> {
        self.0.entry(k).or_insert_with(|| h.spots(k).into_iter().collect()).get(&m).copied()
    }
}
/// An end of a line that is glued.
struct End {
    id: u32,
    spot: Spot,
    /// Where, as parts of it.
    part: P,
}
/// A glued line as it was before something was changed.
struct Joint {
    line: u32,
    at: Spot,
    ends: [Option<End>; 2],
}
/// The glued lines of a sheet, to take them after what is changed.
#[derive(Default)]
pub(crate) struct Joints(Vec<Joint>);

/// What each number of the drawing is, and the lines with their object.
fn numbered(t: &Tree, h: &Sheet) -> (HashMap<u32, (usize, usize)>, HashMap<u32, usize>) {
    let (mut all, mut lines) = (HashMap::new(), HashMap::new());
    let of: HashMap<usize, usize> = h.objects.iter().enumerate().map(|(k, o)| (o.n, k)).collect();
    for (n, e) in t.root.elems().enumerate() {
        let (Some(k), Some(x)) = (of.get(&n), drawn(e)) else { continue };
        if x.is("grpSp") {
            let v = ooxml::smartart::members(&x.to_node(), crate::shape_write::size_of(h, &h.objects[*k]), false);
            for (m, (_, x)) in v.iter().enumerate() {
                if let Some(id) = x.children.iter().find(|e| e.name.starts_with("nv")).and_then(|e| e.child("cNvPr")?.num::<u32>("id")) {
                    all.entry(id).or_insert((*k, m));
                }
            }
        } else if let Some(id) = number(x) {
            all.entry(id).or_insert((*k, 0));
            if x.is("cxnSp") {
                lines.entry(id).or_insert(*k);
            }
        }
    }
    (all, lines)
}
/// Every number of the drawing.
fn numbers(t: &Tree) -> std::collections::HashSet<u32> {
    let mut v = std::collections::HashSet::new();
    t.root.walk(&mut |e| v.extend(Some(e).filter(|e| e.is("cNvPr")).and_then(|e| e.attr("id")?.parse::<u32>().ok())));
    v
}
fn any(h: &Sheet) -> bool {
    h.objects.iter().filter_map(line_of).any(|s| s.joins != [None; 2])
}
pub(crate) fn joints(t: &Tree, h: &Sheet) -> Joints {
    if !any(h) {
        return Joints::default();
    }
    let (all, lines) = numbered(t, h);
    let mut spots = Spots::default();
    let mut spot = |id: &u32| all.get(id).and_then(|at| spots.of(h, *at));
    let mut v: Vec<Joint> = lines
        .iter()
        .filter_map(|(id, k)| {
            let s = line_of(&h.objects[*k]).filter(|s| s.joins != [None; 2])?;
            let at = h.line_spot(*k)?;
            let ends = at.ends();
            let mut end = |n: usize| {
                let (id, site) = s.joins[n]?;
                let spot = spot(&id)?;
                let said = spot.sites.get(site as usize).copied();
                // Other shapes have sites that are not known here: then it is where the line ends.
                let there = || Some(spot.part(ends[n])).filter(|p| (-0.03..1.03).contains(&p.0) && (-0.03..1.03).contains(&p.1));
                let known = said.filter(|p| spot.known || far(spot.place(*p), ends[n]) < 3.);
                let part = known.or_else(there).or(said).unwrap_or(SIDES[site as usize % 4]);
                Some(End { id, spot, part })
            };
            Some(Joint { line: *id, at, ends: [end(0), end(1)] })
        })
        .collect();
    ooxml::light_sort::LightSort::light_sort_by_key(&mut v[..], |j| j.line);
    Joints(v)
}
impl Joints {
    /// Takes the lines after their shapes. One that has been moved on its own is let go, as in Excel.
    pub(crate) fn follow(self, t: &mut Tree, h: &mut Sheet) {
        if !any(h) {
            return;
        }
        let (all, lines) = numbered(t, h);
        // What names a shape that is not there would end in the next one with that number.
        let mut every = None;
        for k in lines.values() {
            let Some(s) = line_of(&h.objects[*k]) else { continue };
            // There may be things that are not known here, and have their number.
            let mut there = |id: &u32| all.contains_key(id) || every.get_or_insert_with(|| numbers(t)).contains(id);
            let left = s.joins.map(|j| j.filter(|j| there(&j.0)));
            if left != s.joins {
                glue(t, h, *k, left);
            }
        }
        let mut spots = Spots::default();
        for j in self.0 {
            let Some(k) = lines.get(&j.line).copied() else { continue };
            let (Some(now), Some(s)) = (h.line_spot(k), line_of(&h.objects[k])) else { continue };
            let joins = s.joins;
            let ends = [0, 1].map(|n| {
                let e = j.ends[n].as_ref().filter(|e| joins[n].is_some_and(|x| x.0 == e.id))?;
                Some((spots.of(h, *all.get(&e.id)?)?, e))
            });
            if ends.iter().flatten().all(|(s, e)| s.like(&e.spot)) {
                if !now.like(&j.at) {
                    glue(t, h, k, [None; 2]);
                }
                continue;
            }
            let from = now.center();
            let joined = ends.map(|e| {
                let (s, e) = e?;
                let p = s.place(e.part);
                Some(Joined { shape: s.xf(from), at: FIXED + s.side(e.part), own: &[], said: Some((((p.0 - from.0) * PT) as f32, ((p.1 - from.1) * PT) as f32)), exact: true })
            });
            let (prst, bend) = way_of(s);
            let line = Line { place: now.xf(from), preset: prst.as_deref(), bend };
            match follow(&line, joined, false, false) {
                None => {}
                Some(Way::Moved(g)) => lay(t, h, k, &g, from, None),
                Some(Way::New { place, preset, bend, .. }) => lay(t, h, k, &place, from, Some((&preset, bend))),
            }
        }
    }
}
/// The preset of a line and its first adjust value.
fn way_of(s: &Shape) -> (Option<String>, Option<f32>) {
    match &s.outline {
        Outline::Preset(p, v) => (Some(p.clone()), v.first().map(|v| v.1)),
        Outline::Custom(_) => (None, None),
    }
}
/// Puts a line in a place, as it is seen, and gives it the preset that goes that way.
fn lay(t: &mut Tree, h: &mut Sheet, k: usize, g: &Xf, from: P, way: Option<(&str, Option<i64>)>) {
    let _ = try_lay(t, h, k, g, from, way);
}
fn try_lay(t: &mut Tree, h: &mut Sheet, k: usize, g: &Xf, from: P, way: Option<(&str, Option<i64>)>) -> Option<()> {
    let mut o = h.objects.get(k)?.clone();
    let mut s = line_of(&o)?.clone();
    let mut e = anchor(t, o.n)?.clone();
    let to = Spot::of(g, from).mirrored(h.rtl);
    let new = anchor_for(h, &to, &o.anchor);
    let at = bbox(h, &new);
    {
        let x = e.elems_mut().find(|x| x.is("cxnSp") || x.is("sp"))?;
        let f = frame_of(t, x)?;
        match (to.turn.rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000 {
            0 => f.remove_attr("rot"),
            r => f.set_attr("rot", &r.to_string()),
        }
        for (k, on) in [("flipH", to.flip.0), ("flipV", to.flip.1)] {
            if on { f.set_attr(k, "1") } else { f.remove_attr(k) }
        }
        set_frame(f, at)?;
        if let (Some((prst, bend)), Some(geo)) = (way, x.child_mut("spPr").and_then(|s| s.child_mut("prstGeom"))) {
            let same = way_of(&s).0.is_some_and(|p| p == prst || ConnectorKind::of_preset(&p) == Some(ConnectorKind::Straight));
            if !same || bend.is_some() {
                let pre = prefix(geo);
                if !same {
                    geo.set_attr("prst", prst);
                }
                geo.remove("avLst");
                let v = bend.map_or(String::new(), |v| format!("<{pre}gd name=\"adj1\" fmla=\"val {v}\"/>"));
                let l = t.from_text(&format!("<{pre}avLst>{v}</{pre}avLst>"));
                geo.children.push(Child::E(l));
                let name = if same { way_of(&s).0? } else { prst.to_string() };
                s.outline = Outline::Preset(name, bend.map(|v| ("adj1".to_string(), v as f32)).into_iter().collect());
            }
        }
    }
    put_anchor(t, &mut e, &new, h, None);
    *anchor(t, o.n)? = e;
    (s.rotation, s.flip) = (to.turn.rem_euclid(360.), to.flip);
    (o.anchor, o.content) = (new, Content::Shape(s.into()));
    h.objects[k] = o;
    Some(())
}
/// The anchor of a line, that holds to the cells like the one it had. One that lies on its side may have its own
/// box out of the sheet, though nothing of it is seen there.
fn anchor_for(h: &Sheet, s: &Spot, was: &Anchor) -> Anchor {
    let [x, y, w, t] = s.at;
    let edge = |v: f64| if v > -0.5 { v.max(0.) } else { v };
    let (x, y) = (edge(x), edge(y));
    let new = if x < 0. || y < 0. { Anchor::Absolute(x, y, w, t) } else { Anchor::like(was.hold(), h, [x, y, w, t]) };
    new.lying(h, was.hold(), ooxml::on_its_side(s.turn.into()))
}
/// Says in the drawing and in the sheet what the ends of a line are glued to.
fn glue(t: &mut Tree, h: &mut Sheet, k: usize, joins: [Option<(u32, u32)>; 2]) {
    let _ = try_glue(t, h, k, joins);
}
fn try_glue(t: &mut Tree, h: &mut Sheet, k: usize, joins: [Option<(u32, u32)>; 2]) -> Option<()> {
    let n = h.objects.get(k)?.n;
    // A line may have been written as any other shape, which cannot be glued.
    if let Some(x) = anchor(t, n)?.elems_mut().find(|x| x.is("sp")) {
        if joins == [None; 2] {
            return Some(());
        }
        let pre = prefix(x);
        x.name = format!("{pre}cxnSp").into();
        x.remove("txBody");
        x.remove_attr("textlink");
        let nv = x.child_mut("nvSpPr")?;
        nv.name = format!("{pre}nvCxnSpPr").into();
        if let Some(c) = nv.child_mut("cNvSpPr") {
            c.name = format!("{pre}cNvCxnSpPr").into();
            c.remove_attr("txBox");
            c.children.clear();
        }
    }
    let ends: Vec<Child> = ["stCxn", "endCxn"].iter().zip(joins).filter_map(|(k, j)| Some(Child::E(t.from_text(&format!("<a:{k} xmlns:a=\"{DML}/main\" id=\"{}\" idx=\"{}\"/>", j?.0, j?.1))))).collect();
    let nv = anchor(t, n)?.elems_mut().find(|x| x.is("cxnSp"))?.child_mut("nvCxnSpPr")?;
    let pre = prefix(nv);
    if nv.child("cNvCxnSpPr").is_none() {
        let e = t.new(&format!("{pre}cNvCxnSpPr"));
        anchor(t, n)?.elems_mut().find(|x| x.is("cxnSp"))?.child_mut("nvCxnSpPr")?.children.push(Child::E(e));
    }
    let c = anchor(t, n)?.elems_mut().find(|x| x.is("cxnSp"))?.child_mut("nvCxnSpPr")?.child_mut("cNvCxnSpPr")?;
    c.children.retain(|e| !matches!(e, Child::E(e) if e.is("stCxn") || e.is("endCxn")));
    let at = c.children.iter().position(|e| matches!(e, Child::E(e) if e.is("cxnSpLocks"))).map_or(0, |k| k + 1);
    c.children.splice(at..at, ends);
    if let Content::Shape(s) = &mut h.objects[k].content {
        s.joins = joins;
    }
    Some(())
}
/// The numbers of what some ends are glued to: one that something else also has is changed.
fn name(t: &mut Tree, h: &Sheet, joins: [Option<Join>; 2]) -> [Option<(u32, u32)>; 2] {
    let (mut count, mut top) = (HashMap::<u32, usize>::new(), 1u32);
    t.root.walk(&mut |e| if e.is("cNvPr") {
        if let Some(id) = e.attr("id").and_then(|v| v.parse::<u32>().ok()) {
            *count.entry(id).or_default() += 1;
            top = top.max(id);
        }
    });
    joins.map(|j| {
        let j = j?;
        let o = h.objects.get(j.object)?;
        let x = drawn(anchor(t, o.n)?)?;
        let node = if x.is("grpSp") { ooxml::smartart::members(&x.to_node(), crate::shape_write::size_of(h, o), false).get(j.member)?.1.id } else { x.id };
        let e = anchor(t, o.n)?.find_mut(node)?;
        let id = match number(e).filter(|id| *id > 0 && count.get(id) == Some(&1)) {
            Some(id) => id,
            None => {
                top = top.checked_add(1)?;
                e.elems_mut().find(|e| e.local().starts_with("nv"))?.child_mut("cNvPr")?.set_attr("id", &top.to_string());
                top
            }
        };
        Some((id, j.site as u32))
    })
}
/// The way of a line between two points as they are seen, and its first adjust value.
fn way(h: &Sheet, kind: ConnectorKind, [a, b]: [P; 2], joins: [Option<Join>; 2]) -> (Xf, P, String, Option<i64>) {
    let from = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    let pt = |p: P| (((p.0 - from.0) * PT) as f32, ((p.1 - from.1) * PT) as f32);
    let sides = joins.map(|j| {
        let s = h.spot_of(&j?)?;
        Some(s.xf(from).seen(s.side(*s.sites.get(j?.site)?)))
    });
    let (a, b) = (pt(a), pt(b));
    let (g, prst) = route(kind, a, b, sides[0], sides[1]);
    match same_side(sides).filter(|_| kind != ConnectorKind::Straight) {
        Some(side) => {
            let (g, bend) = around(kind, a, b, side, None);
            (g, from, prst, Some(bend))
        }
        None => (g, from, prst, None),
    }
}
fn sound(ends: &[P; 2]) -> R<()> {
    if ends.iter().all(|p| [p.0, p.1].iter().all(|v| v.is_finite() && v.abs() < 1e8)) { Ok(()) } else { Err("ese sitio no vale".into()) }
}

impl Editor {
    /// A line with the look of `shape` from one point to another, glued to what is said. Returns its number.
    pub fn insert_line(&mut self, l: &mut Workbook, i: usize, ends: [P; 2], joins: [Option<Join>; 2], shape: &Shape) -> R<usize> {
        sound(&ends)?;
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?.clone();
        let kind = way_of(shape).0.and_then(|p| ConnectorKind::of_preset(&p)).unwrap_or(ConnectorKind::Straight);
        let (g, from, prst, bend) = way(&h, kind, ends.map(|p| seen(p, h.rtl)), joins);
        let to = Spot::of(&g, from).mirrored(h.rtl);
        let mut new = Shape { line: true, joins: [None; 2], ..shape.clone() };
        if kind != ConnectorKind::Straight {
            new.outline = Outline::Preset(prst, vec![]);
        }
        (new.rotation, new.flip) = (to.turn, to.flip);
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let k = s.insert_shape(l, i, to.at.map(|v| v.max(0.)), &new)?;
                if joins != [None; 2] || kind != ConnectorKind::Straight {
                    s.lay_line(l, i, k, &g, from, bend, joins)?;
                }
                Ok(k)
            })
        })
    }
    fn lay_line(&mut self, l: &mut Workbook, i: usize, k: usize, g: &Xf, from: P, bend: Option<i64>, joins: [Option<Join>; 2]) -> R<()> {
        self.edit_drawing(l, i, |t, h| {
            let prst = line_of(h.objects.get(k)?).and_then(|s| way_of(s).0);
            try_lay(t, h, k, g, from, prst.as_deref().filter(|_| bend.is_some()).map(|p| (p, bend)))?;
            let joins = name(t, h, joins);
            try_glue(t, h, k, joins)
        })
    }
    /// Moves the ends of a line, glued to what is said.
    pub fn set_line_ends(&mut self, l: &mut Workbook, i: usize, k: usize, ends: [P; 2], joins: [Option<Join>; 2]) -> R<()> {
        sound(&ends)?;
        const BAD: &str = "este objeto no se puede cambiar";
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?.clone();
        let s = h.objects.get(k).and_then(line_of).ok_or(BAD)?;
        let prst = way_of(s).0;
        let kind = prst.as_deref().and_then(ConnectorKind::of_preset).unwrap_or(ConnectorKind::Straight);
        let (g, from, new, bend) = way(&h, kind, ends.map(|p| seen(p, h.rtl)), joins);
        self.edit_drawing(l, i, |t, h| {
            try_lay(t, h, k, &g, from, Some((&new, bend)))?;
            let joins = name(t, h, joins);
            try_glue(t, h, k, joins)
        })
    }
    /// What the ends of a line are glued to now.
    pub fn line_joins(&mut self, l: &Workbook, i: usize, k: usize) -> [Option<Join>; 2] {
        let read = |e: &mut Editor| {
            let h = l.sheets.get(i)?;
            let s = line_of(h.objects.get(k)?).filter(|s| s.joins != [None; 2])?;
            let d = e.drawing(i)?;
            e.package.refresh();
            let t = Tree::read(&e.package.part(&d).ok()?).ok()?;
            let (all, _) = numbered(&t, h);
            Some(s.joins.map(|j| j.and_then(|(id, site)| all.get(&id).map(|(object, member)| Join { object: *object, member: *member, site: site as usize }))))
        };
        read(self).unwrap_or_default()
    }
    /// A change of the drawing that already says where its lines go.
    fn edit_drawing(&mut self, l: &mut Workbook, i: usize, f: impl FnOnce(&mut Tree, &mut Sheet) -> Option<()>) -> R<()> {
        if l.sheets[i].forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            s.drawn += 1;
            let h = std::sync::Arc::make_mut(&mut l.sheets[i]);
            ooxml::parts::edit(&mut s.package, &d, |t| Ok(f(t, h))).map_err(crate::edit::err)?.ok_or_else(|| "este objeto no se puede cambiar".to_string())
        })
    }
    /// Takes the glued lines after their shapes when the cells below are others: `old` is the sheet before.
    pub(crate) fn follow_cells(&mut self, l: &mut Workbook, i: usize, old: &Sheet) -> R<()> {
        let Some(new) = l.sheets.get_mut(i).filter(|h| any(h)) else { return Ok(()) };
        let same = |a: &Object, b: &Object| {
            let (a, b) = (bbox(old, &a.anchor), bbox(new, &b.anchor));
            a.iter().zip(&b).all(|(a, b)| (a - b).abs() < MOVED)
        };
        if old.objects.len() != new.objects.len() || old.objects.iter().zip(&new.objects).any(|(a, b)| a.n != b.n) || old.objects.iter().zip(&new.objects).all(|(a, b)| same(a, b)) && old.rtl == new.rtl {
            return Ok(());
        }
        let Some(d) = self.package.relationships(&self.parts[i]).values().find(|r| r.kind == "drawing" && !r.external).map(|r| r.target.clone()) else { return Ok(()) };
        let h = std::sync::Arc::make_mut(new);
        ooxml::parts::edit(&mut self.package, &d, |t| {
            joints(t, old).follow(t, h);
            Ok(())
        })
        .map_err(crate::edit::err)
    }
}

#[cfg(test)]
#[path = "joints_tests.rs"]
mod tests;
