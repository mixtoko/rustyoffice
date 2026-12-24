//! Drawing operations shared by RustyImpress and RustyDraw: lines, arrows and connectors that
//! follow their shapes, freeform lines, any preset shape, rotation, line style and grouping.
//! Everything goes through `make`, so each operation is one undo step.
use super::*;
use std::collections::HashMap;

/// End of a connector glued to a shape: the shape (its element in the slide tree) and the
/// connection site, with the OOXML rectangle convention: 0 top, 1 left, 2 bottom, 3 right; from
/// 4 on, a glue point of its own (`glue_site`); plus `FIXED`, a side chosen by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Union {
    pub shape: u32,
    pub position: u8,
}

#[path = "line_names.rs"]
mod line_names;
pub use line_names::*;

/// Place of a shape in slide points, with its rotation in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Xf {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
    pub fh: bool,
    pub fv: bool,
}
impl Xf {
    fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub(super) fn rotated(&self, p: (f32, f32)) -> (f32, f32) {
        rotate_point(p, self.center(), self.rot)
    }
    /// Connection site in slide points.
    pub fn position(&self, k: u8) -> (f32, f32) {
        let (cx, cy) = self.center();
        let p = match k % 4 {
            0 => (cx, self.y),
            1 => (self.x, cy),
            2 => (cx, self.y + self.h),
            _ => (self.x + self.w, cy),
        };
        self.rotated(p)
    }
    /// The side of the page a connection looks to, which is another one if the shape is turned.
    fn seen(&self, k: u8) -> u8 {
        // Clockwise: top, right, bottom, left.
        let quarters = (self.rot / 90.).round() as i32;
        (k as i32 - quarters).rem_euclid(4) as u8
    }
    /// Ends of a line drawn in this box: its flips say which corner is the start.
    pub fn ends(&self) -> [(f32, f32); 2] {
        let a = (if self.fh { self.x + self.w } else { self.x }, if self.fv { self.y + self.h } else { self.y });
        let b = (if self.fh { self.x } else { self.x + self.w }, if self.fv { self.y } else { self.y + self.h });
        [self.rotated(a), self.rotated(b)]
    }
    /// Box of a line from `a` to `b`, without rotation.
    pub fn from_ends(a: (f32, f32), b: (f32, f32)) -> Xf {
        Xf { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 }
    }
    /// The same line, as a level one that is turned.
    pub fn along(a: (f32, f32), b: (f32, f32)) -> Xf {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let w = dx.hypot(dy);
        Xf { x: (a.0 + b.0 - w) / 2., y: (a.1 + b.1) / 2., w, h: 0., rot: dy.atan2(dx).to_degrees().rem_euclid(360.), fh: false, fv: false }
    }
    /// Axis-aligned box around the rotated shape.
    pub(super) fn bounding_box(&self) -> [f32; 4] {
        let c = [(self.x, self.y), (self.x + self.w, self.y), (self.x + self.w, self.y + self.h), (self.x, self.y + self.h)].map(|p| self.rotated(p));
        let (x0, y0) = c.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let (x1, y1) = c.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        [x0, y0, x1 - x0, y1 - y0]
    }
}

pub(crate) fn rotate_point(p: (f32, f32), c: (f32, f32), degrees: f32) -> (f32, f32) {
    if degrees == 0. {
        return p;
    }
    let (s, k) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * k - dy * s, c.1 + dx * s + dy * k)
}

fn num(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.) as f32
}
fn is_true(v: Option<String>) -> bool {
    matches!(v.as_deref(), Some("1" | "true"))
}
/// Own place of an element, if it says it.
pub(crate) fn xf_of(s: &Elem) -> Option<Xf> {
    let x = xfrm_of(s)?;
    let (o, e) = (x.child("off"), x.child("ext"));
    o?;
    Some(Xf {
        x: num(o, "x") / EMU,
        y: num(o, "y") / EMU,
        w: num(e, "cx").max(0.) / EMU,
        h: num(e, "cy").max(0.) / EMU,
        rot: (num(Some(x), "rot") / 60_000.).rem_euclid(360.),
        fh: is_true(x.attr("flipH")),
        fv: is_true(x.attr("flipV")),
    })
}
/// Writes the whole place of an element: position, size, rotation and flips.
pub(super) fn set_xf(a: &mut Tree, s: &mut Elem, g: Xf, pa: &str) {
    set_xfrm(a, s, [g.x, g.y, g.w, g.h], pa);
    let content = match s.local() {
        "grpSp" => "grpSpPr",
        "graphicFrame" => return,
        _ => "spPr",
    };
    let Some(x) = s.child_mut(content).and_then(|c| c.child_mut("xfrm")) else { return };
    let rot = (g.rot.rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000;
    if rot == 0 {
        x.remove_attr("rot");
    } else {
        x.set_attr("rot", &rot.to_string());
    }
    for (k, v) in [("flipH", g.fh), ("flipV", g.fv)] {
        if v {
            x.set_attr(k, "1");
        } else {
            x.remove_attr(k);
        }
    }
}
/// `cNvPr id` of a shape.
pub(super) fn cnv(e: &Elem) -> Option<u32> {
    e.elems().find(|h| h.local().starts_with("nv"))?.child("cNvPr")?.attr("id")?.parse().ok()
}
/// Absolute place of every shape with a `cNvPr id`, inside groups too (group rotation is not
/// followed: a connector to a shape inside a rotated group ends at its unrotated site).
fn boxes_by_cnv(t: &Elem) -> HashMap<u32, Xf> {
    fn go_to(t: &Elem, m: &mut HashMap<u32, Xf>, step: [f32; 6], depth: usize) {
        if depth > 20 {
            return;
        }
        for s in t.elems() {
            let Some(g) = xf_of(s) else { continue };
            let [ox, oy, cx, cy, sx, sy] = step;
            let g2 = Xf { x: (g.x - cx) * sx + ox, y: (g.y - cy) * sy + oy, w: g.w * sx, h: g.h * sy, ..g };
            if let Some(id) = cnv(s) {
                m.insert(id, g2);
            }
            if s.is("grpSp") {
                let x = xfrm_of(s);
                let (co, ce) = (x.and_then(|x| x.child("chOff")), x.and_then(|x| x.child("chExt")));
                let (chx, chy) = (num(co, "x") / EMU, num(co, "y") / EMU);
                let (chw, chh) = (num(ce, "cx") / EMU, num(ce, "cy") / EMU);
                let k = |a: f32, b: f32| if b > 0. { (a / b).min(1e4) } else { 1. };
                go_to(s, m, [g2.x, g2.y, chx, chy, k(g2.w, chw), k(g2.h, chh)], depth + 1);
            }
        }
    }
    let mut m = HashMap::new();
    go_to(t, &mut m, [0., 0., 0., 0., 1., 1.], 0);
    m
}
/// Glued ends of a connector: (`stCxn`, `endCxn`) as (`cNvPr id`, site).
fn joins_of(e: &Elem, sites: &label::Sites) -> [Option<(u32, u8)>; 2] {
    let own = glue::joins_attr(e);
    let [a, b] = label::glued(e, sites);
    [a.map(|u| (u.0, u.1 + 4 * own[0])), b.map(|u| (u.0, u.1 + 4 * own[1]))]
}
/// Site of `g` closest to `p`.
fn nearest_site(g: &Xf, p: (f32, f32)) -> u8 {
    (0..4u8).min_by(|a, b| {
        let d = |k: u8| {
            let q = g.position(k);
            (q.0 - p.0).hypot(q.1 - p.1)
        };
        d(*a).total_cmp(&d(*b))
    }).unwrap_or(0)
}

/// Moves the glued ends of the connectors of a slide whose shapes have moved, choosing on each
/// shape the site that faces the other end unless the side is kept. A shape that is gone lets go
/// of that end.
pub(crate) fn reconnect(a: &mut Tree) {
    reconnect_all_of(a, &[]);
}
/// Where the file says that the ends of a connector are: some shapes have sites that are not in
/// the middle of a side.
fn true_site(c: &Elem, end: usize, g: &Xf, sites: &[(f64, f64)]) -> Option<(f32, f32)> {
    let u = c.child("nvCxnSpPr")?.child("cNvCxnSpPr")?.child(["stCxn", "endCxn"][end])?;
    let (x, y) = *sites.get(u.attr("idx")?.parse::<usize>().ok()?)?;
    let (x, y) = (if g.fh { 1. - x } else { x } as f32, if g.fv { 1. - y } else { y } as f32);
    Some(g.rotated((g.x + x * g.w, g.y + y * g.h)))
}
/// The same, and those of `fresh` in any case.
fn reconnect_all_of(a: &mut Tree, fresh: &[u32]) {
    let Some(t) = scoped(a) else { return };
    // Nothing is glued: the shapes are not gone over for each one that changes.
    if !t.elems().any(|e| matches!(e.local(), "cxnSp" | "sp") && joins_of(e, &label::Sites::new()).iter().any(Option::is_some)) {
        return;
    }
    // Those out of the group being edited are still there.
    let bboxes = boxes_by_cnv(tree_of(&a.root).unwrap_or(t));
    let glue: HashMap<u32, Vec<(f32, f32)>> = t.elems().filter_map(|e| Some((cnv(e)?, glue::glue_of(e)))).filter(|g| !g.1.is_empty()).collect();
    let own_sites = label::sites_of(&a.root);
    let (mut changes, mut shifted) = (vec![], vec![]);
    for c in t.elems().filter(|e| matches!(e.local(), "cxnSp" | "sp")) {
        let u = joins_of(c, &own_sites);
        if u.iter().all(Option::is_none) {
            continue;
        }
        let Some(g) = xf_of(c) else { continue };
        let [mut p0, mut p1] = g.ends();
        let targets = u.map(|x| x.and_then(|(id, _)| bboxes.get(&id).copied().map(|g| (id, g))));
        // Nothing it is glued to has moved, or both together: it goes as it did.
        if !fresh.contains(&c.id) && (0..2).all(|k| u[k].is_none() || targets[k].is_some()) {
            let moved = |k: usize, p: (f32, f32)| {
                let ((id, g), at) = (targets[k]?, u[k]?.1);
                let by = |q: (f32, f32)| (q.0 - p.0, q.1 - p.1);
                let own = glue.get(&id).and_then(|v| Some(g.site(at, v)?.0));
                if at >= 4 && at < glue::FIXED && own.is_none() {
                    // That point is gone.
                    return Some([(f32::NAN, 0.); 2]);
                }
                let side = by(own.unwrap_or_else(|| g.position(at % 4)));
                Some([side, own_sites.get(&id).and_then(|s| true_site(c, k, &g, s)).map_or(side, by)])
            };
            let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1;
            let (d0, d1) = (moved(0, p0), moved(1, p1));
            let free = |d: Option<[(f32, f32); 2]>| d.is_none_or(|d| d.iter().any(|d| near(*d, (0., 0.))));
            if free(d0) && free(d1) {
                continue;
            }
            if let (Some(d0), Some(d1)) = (d0, d1) {
                if let Some(by) = d0.into_iter().find(|a| d1.iter().any(|b| near(*a, *b))) {
                    shifted.push((c.id, Xf { x: g.x + by.0, y: g.y + by.1, ..g }));
                    continue;
                }
            }
        }
        let kind = connector::preset_of(c).and_then(|p| connector::ConnectorKind::of_preset(&p)).unwrap_or_default();
        // Glued to the same side of both, which is never the nearest: somebody wanted it so.
        // The sides as they are seen, with their shapes turned.
        let seen = |ends: [Option<(u32, u8)>; 2]| [0, 1].map(|k| Some(targets[k]?.1.seen(ends[k]?.1)));
        let round = connector::same_side(seen(u)).filter(|_| kind != connector::ConnectorKind::Straight && targets.iter().all(Option::is_some));
        // First guess each end from the other shape's centre (or the free end).
        let scan = |k: usize, p: (f32, f32)| targets[k].map_or(p, |(_, g)| g.center());
        // The one of its own it was put on, or the side that faces `p`.
        let place = |end: usize, id: u32, g: &Xf, p: (f32, f32)| {
            // A side chosen by hand is kept.
            if let Some((_, k)) = u[end].filter(|x| x.1 >= glue::FIXED) {
                return (g.position(k % 4), k);
            }
            let own = u[end].and_then(|x| g.site(x.1, glue.get(&id)?));
            own.unwrap_or_else(|| {
                let k = u[end].filter(|_| round.is_some()).map_or_else(|| nearest_site(g, p), |x| x.1 % 4);
                (g.position(k), k)
            })
        };
        let (m0, m1) = (scan(0, p0), scan(1, p1));
        let mut positions = [None, None];
        if let Some((id, g)) = targets[0] {
            let (p, k) = place(0, id, &g, m1);
            p0 = p;
            positions[0] = Some((id, k));
        }
        if let Some((id, g)) = targets[1] {
            let (p, k) = place(1, id, &g, p0);
            p1 = p;
            positions[1] = Some((id, k));
        }
        // The start again, now that the end is known.
        if let Some((id, g)) = targets[0] {
            let (p, k) = place(0, id, &g, if targets[1].is_some() { p1 } else { m0 });
            p0 = p;
            positions[0] = Some((id, k));
        }
        let sites = seen(positions);
        let (mut g, prst) = connector::route(kind, p0, p1, sites[0], sites[1]);
        let mut bend = None;
        if let Some(side) = connector::same_side(sites).filter(|_| kind != connector::ConnectorKind::Straight) {
            let (box_, v) = connector::around(kind, p0, p1, side, connector::out_of(c, side));
            (g, bend) = (box_, Some(v));
        }
        changes.push((c.id, (g, prst, bend), positions));
    }
    if changes.is_empty() && shifted.is_empty() {
        return;
    }
    let pa = prefix(&mut a.root, A, "a");
    for (id, g) in shifted {
        let Some(mut f) = scoped(a).and_then(|t| t.elems().find(|e| e.id == id)).cloned() else { continue };
        set_xf(a, &mut f, g, &pa);
        label::place(&mut f);
        if let Some(d) = scoped_mut(a).and_then(|t| t.elems_mut().find(|e| e.id == id)) {
            *d = f;
        }
    }
    let pp = a.root.prefix().to_string();
    for (id, (g, prst, bend), positions) in changes {
        let Some(mut f) = scoped(a).and_then(|t| t.elems().find(|e| e.id == id)).cloned() else { continue };
        if connector::preset_of(&f).is_some_and(|p| p != prst && !matches!(p.as_str(), "line" | "straightConnector1")) {
            connector::set_preset(&mut f, &prst);
        }
        set_xf(a, &mut f, g, &pa);
        if let Some(v) = bend {
            connector::set_bend(a, &mut f, v, &pa);
        }
        label::glue_ends(a, &mut f, positions.map(|p| p.map(|(id, k)| (id, k % 4))), &own_sites, &pa, &pp);
        label::place(&mut f);
        glue::set_joins(a, &mut f, positions.map(|p| p.map_or(glue::FIXED / 4, |p| p.1 / 4)), &pp);
        if let Some(d) = scoped_mut(a).and_then(|t| t.elems_mut().find(|e| e.id == id)) {
            *d = f;
        }
    }
}

/// Theme style of new shapes: line, fill and font references, as `insert_shape` writes them.
pub(super) fn style(p: &str, a: &str, ln: u32, fill: u32, letter: &str) -> String {
    format!("<{p}:style><{a}:lnRef idx=\"{ln}\"><{a}:schemeClr val=\"accent1\">{}</{a}:schemeClr></{a}:lnRef><{a}:fillRef idx=\"{fill}\"><{a}:schemeClr val=\"accent1\"/></{a}:fillRef><{a}:effectRef idx=\"0\"><{a}:schemeClr val=\"accent1\"/></{a}:effectRef><{a}:fontRef idx=\"minor\"><{a}:schemeClr val=\"{letter}\"/></{a}:fontRef></{p}:style>", if ln == 2 { format!("<{a}:shade val=\"50000\"/>") } else { String::new() })
}
pub(super) fn xfrm_txt(a: &str, g: Xf) -> String {
    let rot = (g.rot.rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000;
    let mut at = String::new();
    if rot != 0 {
        at += &format!(" rot=\"{rot}\"");
    }
    if g.fh {
        at += " flipH=\"1\"";
    }
    if g.fv {
        at += " flipV=\"1\"";
    }
    format!("<{a}:xfrm{at}><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{a}:xfrm>", emu(g.x), emu(g.y), emu(g.w.max(0.)), emu(g.h.max(0.)))
}
fn valid(p: (f32, f32)) -> bool {
    p.0.is_finite() && p.1.is_finite() && p.0.abs() < 1e6 && p.1.abs() < 1e6
}

/// The shapes of a group, with the place where the group shows them.
pub(super) fn carry_out(x: &mut Tree, group: Elem, pa: &str) -> Vec<Elem> {
    let g = xf_of(&group).unwrap_or_default();
    let xf = xfrm_of(&group);
    let (co, ce) = (xf.and_then(|x| x.child("chOff")), xf.and_then(|x| x.child("chExt")));
    let (chx, chy, chw, chh) = (num(co, "x") / EMU, num(co, "y") / EMU, num(ce, "cx") / EMU, num(ce, "cy") / EMU);
    let sx = if chw > 0. { g.w / chw } else { 1. };
    let sy = if chh > 0. { g.h / chh } else { 1. };
    let center = g.center();
    let mut loose = vec![];
    for h in group.children {
        let Child::E(mut f) = h else { continue };
        if !matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame" | "AlternateContent") {
            continue;
        }
        for s in sites_mut(&mut f) {
            let Some(c) = xf_of(s) else { continue };
            let (cx, cy) = c.center();
            let mut p = ((cx - chx) * sx + g.x, (cy - chy) * sy + g.y);
            let (mut fh, mut fv, mut rot) = (c.fh, c.fv, c.rot);
            if g.fh {
                p.0 = 2. * center.0 - p.0;
                fh = !fh;
                rot = 360. - rot;
            }
            if g.fv {
                p.1 = 2. * center.1 - p.1;
                fv = !fv;
                rot = 360. - rot;
            }
            let p = rotate_point(p, center, g.rot);
            let (w, h) = (c.w * sx, c.h * sy);
            let n = Xf { x: p.0 - w / 2., y: p.1 - h / 2., w, h, rot: (rot + g.rot).rem_euclid(360.), fh, fv };
            set_xf(x, s, n, pa);
        }
        loose.push(f);
    }
    loose
}

impl Editor {
    /// A new drawing: one blank A4 landscape page.
    pub fn blank_drawing() -> Editor {
        Self::from_package(template::drawing()).expect("plantilla propia")
    }
    /// Inserts XML of a new shape in front, as one change together with `after`.
    pub(super) fn insert_with(&mut self, i: usize, make: impl FnOnce(&str, &str, u32) -> R<String>, after: impl FnOnce(&mut Tree)) -> R<u32> {
        let active = self.drawn_on();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            let pa = prefix(&mut x.0.root, A, "a");
            let n = next_cnv(&x.0.root);
            let s = make(&pp, &pa, n)?;
            let mut f = x.0.from_text(&s);
            layers::assign(&mut x.0, &mut f, &pp, active.as_deref());
            let id = f.id;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len());
            t.children.insert(k, Child::E(f));
            after(&mut x.0);
            Ok(id)
        })
    }
    /// `cNvPr id` of each shape of a slide by its tree element.
    fn cnv_of(&mut self, i: usize, ids: &[u32]) -> R<Vec<Option<u32>>> {
        let x = self.xml(i)?;
        let t = scoped(&x.0).ok_or("diapositiva sin formas")?;
        Ok(ids.iter().map(|id| t.elems().find(|e| e.id == *id).and_then(cnv)).collect())
    }
    /// A line from `a` to `b` in slide points. `arrowheads`: arrowhead at the start and at the end
    /// (`ARROWHEADS` types). Glued ends become a connector that follows its shapes.
    pub fn insert_line(&mut self, i: usize, a: (f32, f32), b: (f32, f32), arrowheads: [&str; 2], joins: [Option<Union>; 2]) -> R<u32> {
        self.insertar_linea_geo(i, a, b, arrowheads, joins, None)
    }
    /// `insert_line` with a given connector preset (`connector::route` decides it).
    fn insertar_linea_geo(&mut self, i: usize, a: (f32, f32), b: (f32, f32), arrowheads: [&str; 2], joins: [Option<Union>; 2], geo: Option<&str>) -> R<u32> {
        if !valid(a) || !valid(b) {
            return Err("ese sitio no vale".into());
        }
        let ids: Vec<u32> = joins.iter().flatten().map(|u| u.shape).collect();
        let cnvs = self.cnv_of(i, &ids)?;
        let mut k = cnvs.into_iter();
        let glue: Vec<Option<(u32, u8)>> = joins.iter().map(|u| u.and_then(|u| Some((k.next().flatten()?, u.position % 4)))).collect();
        let own = [0, 1].map(|k| joins[k].map_or(glue::FIXED / 4, |u| u.position / 4));
        let sites = label::sites_of(&self.xml(i)?.0.root);
        let connector = glue.iter().any(Option::is_some);
        let g = Xf::from_ends(a, b);
        let arrowheads = arrowheads.map(|p| ARROWHEADS.iter().find(|x| x.1 == p).map_or("none", |x| x.1));
        self.insert_with(
            i,
            |p, a, n| {
                let mut c = String::new();
                for (k, u) in ["stCxn", "endCxn"].iter().zip(&glue) {
                    if let Some((id, idx)) = u {
                        let idx = sites.get(id).map_or(*idx as usize, |s| ooxml::shapes::site_of_side(s, *idx));
                        c += &format!("<{a}:{k} id=\"{id}\" idx=\"{idx}\"/>");
                    }
                }
                let mut ln = String::new();
                for (k, t) in ["headEnd", "tailEnd"].iter().zip(arrowheads) {
                    if t != "none" {
                        ln += &format!("<{a}:{k} type=\"{t}\" w=\"lg\" len=\"lg\"/>");
                    }
                }
                let own = match glue::joins_text(own) {
                    t if t.is_empty() => format!("<{p}:nvPr/>"),
                    t => format!("<{p}:nvPr><{p}:extLst><{p}:ext uri=\"{0}\"><ro:odf xmlns:ro=\"{0}\"{t}/></{p}:ext></{p}:extLst></{p}:nvPr>", page::ODF_URI),
                };
                let (name, geo) = if connector || geo.is_some() { ("Conector", geo.unwrap_or("straightConnector1")) } else if arrowheads.iter().any(|p| *p != "none") { ("Flecha", "straightConnector1") } else { ("Línea", "line") };
                let name = ooxml::word(name);
                Ok(format!("<{p}:cxnSp><{p}:nvCxnSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvCxnSpPr>{c}</{p}:cNvCxnSpPr>{own}</{p}:nvCxnSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"{geo}\"><{a}:avLst/></{a}:prstGeom><{a}:ln w=\"19050\">{ln}</{a}:ln></{p}:spPr>{}</{p}:cxnSp>", xfrm_txt(a, g), style(p, a, 1, 0, "tx1")))
            },
            |x| {
                let last = scoped(x).and_then(|t| t.elems().filter(|e| e.is("cxnSp")).last()).map(|e| e.id);
                reconnect_all_of(x, last.as_slice());
            },
        )
    }
    /// Moves the ends of a line. `joins`: what each end is glued to now (`None`, free).
    pub fn set_ends(&mut self, i: usize, id: u32, a: (f32, f32), b: (f32, f32), joins: [Option<Union>; 2]) -> R<()> {
        if !valid(a) || !valid(b) {
            return Err("ese sitio no vale".into());
        }
        self.free(i, &[id])?;
        let ids: Vec<u32> = joins.iter().flatten().map(|u| u.shape).collect();
        let cnvs = self.cnv_of(i, &ids)?;
        let mut k = cnvs.into_iter();
        let glue: Vec<Option<(u32, u8)>> = joins.iter().map(|u| u.and_then(|u| Some((k.next().flatten()?, u.position % 4)))).collect();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            if !matches!(f.local(), "cxnSp" | "sp") {
                return Err("no es una línea".into());
            }
            // The text of a line that is turned goes along it.
            let along = f.is("sp") && connector::preset_of(&f).as_deref() == Some("line") && xf_of(&f).is_some_and(|g| g.rot != 0. && g.h == 0.);
            set_xf(&mut x.0, &mut f, if along { Xf::along(a, b) } else { Xf::from_ends(a, b) }, &pa);
            let pp = x.0.root.prefix().to_string();
            if label::is_connector(&f) {
                let sites = label::sites_of(&x.0.root);
                // Round the shapes no more, or now.
                if let Some(p) = connector::preset_of(&f).filter(|_| label::glued(&f, &sites) != [glue[0], glue[1]]) {
                    connector::set_preset(&mut f, &p);
                }
                label::glue_ends(&mut x.0, &mut f, [glue[0], glue[1]], &sites, &pa, &pp);
            }
            glue::set_joins(&mut x.0, &mut f, joins.map(|u| u.map_or(glue::FIXED / 4, |u| u.position / 4)), &pp);
            *Self::shape_mut(&mut x.0, id)? = f;
            reconnect_all_of(&mut x.0, &[id]);
            Ok(())
        })
    }
    /// A freehand line or polygon through `points` (slide points).
    pub fn insert_freeform(&mut self, i: usize, points: &[(f32, f32)], closed: bool) -> R<u32> {
        let v: Vec<(f32, f32)> = points.iter().copied().filter(|p| valid(*p)).take(20_000).collect();
        if v.len() < 2 {
            return Err("hacen falta al menos dos puntos".into());
        }
        let (x0, y0) = v.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let (x1, y1) = v.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        let g = Xf { x: x0, y: y0, w: (x1 - x0).max(0.), h: (y1 - y0).max(0.), ..Default::default() };
        self.insert_with(
            i,
            |p, a, n| {
                let (w, h) = (emu(g.w), emu(g.h));
                let pt = |q: &(f32, f32)| format!("<{a}:pt x=\"{}\" y=\"{}\"/>", emu(q.0 - x0), emu(q.1 - y0));
                let mut path = format!("<{a}:moveTo>{}</{a}:moveTo>", pt(&v[0]));
                for q in &v[1..] {
                    path += &format!("<{a}:lnTo>{}</{a}:lnTo>", pt(q));
                }
                if closed {
                    path += &format!("<{a}:close/>");
                }
                let fill = if closed { "" } else { " fill=\"none\"" };
                let geo = format!("<{a}:custGeom><{a}:avLst/><{a}:gdLst/><{a}:ahLst/><{a}:cxnLst/><{a}:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><{a}:pathLst><{a}:path w=\"{w}\" h=\"{h}\"{fill}>{path}</{a}:path></{a}:pathLst></{a}:custGeom>");
                let (name, est, ln) = if closed { ("Polígono", style(p, a, 2, 1, "lt1"), String::new()) } else { ("Línea a mano alzada", style(p, a, 1, 0, "tx1"), format!("<{a}:noFill/><{a}:ln w=\"19050\"/>")) };
                let name = ooxml::word(name);
                Ok(format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}{geo}{ln}</{p}:spPr>{est}</{p}:sp>", xfrm_txt(a, g)))
            },
            |_| {},
        )
    }
    /// Any preset shape (`rect`, `ellipse`, `star5`…) in a box of slide points.
    pub fn insert_geometry(&mut self, i: usize, name: &str, prst: &str, c: [f32; 4]) -> R<u32> {
        let lang = crate::text_language();
        if !c.iter().all(|v| v.is_finite() && v.abs() < 1e6) || prst.is_empty() || !prst.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("esa forma no vale".into());
        }
        let g = Xf { x: c[0], y: c[1], w: c[2].max(1.), h: c[3].max(1.), ..Default::default() };
        let name = ooxml::tree::escape(name);
        self.insert_with(
            i,
            |p, a, n| Ok(format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"{prst}\"><{a}:avLst/></{a}:prstGeom></{p}:spPr>{}<{p}:txBody><{a}:bodyPr rtlCol=\"0\" anchor=\"ctr\"/><{a}:lstStyle/><{a}:p><{a}:pPr algn=\"ctr\"/><{a}:endParaRPr lang=\"{lang}\" dirty=\"0\"/></{a}:p></{p}:txBody></{p}:sp>", xfrm_txt(a, g), style(p, a, 2, 1, "lt1"))),
            |_| {},
        )
    }
    /// Flips shapes horizontally or vertically.
    pub fn flip_shapes(&mut self, i: usize, ids: &[u32], horizontal: bool) -> R<()> {
        self.free(i, ids)?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    let Some(g) = xf_of(s).filter(|_| matches!(s.local(), "sp" | "cxnSp" | "pic" | "grpSp")) else { continue };
                    // Mirroring a rotated shape also mirrors its angle.
                    let g = if horizontal { Xf { fh: !g.fh, rot: (360. - g.rot).rem_euclid(360.), ..g } } else { Xf { fv: !g.fv, rot: (360. - g.rot).rem_euclid(360.), ..g } };
                    set_xf(&mut x.0, s, g, &pa);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            reconnect(&mut x.0);
            Ok(())
        })
    }
    /// Line width in points and dash (`DASHES`), each only if given.
    pub fn set_line(&mut self, i: usize, ids: &[u32], width: Option<f32>, dash: Option<&str>) -> R<()> {
        let dash = dash.map(|g| DASHES.iter().find(|x| x.1 == g).map_or("solid", |x| x.1));
        self.change_ln(i, ids, |a, ln, pa| {
            if let Some(w) = width {
                ln.set_attr("w", &emu(w.clamp(0., 200.)));
            }
            if let Some(g) = dash {
                ln.remove("prstDash");
                ln.remove("custDash");
                let mut d = a.new(&format!("{pa}:prstDash"));
                d.set_attr("val", g);
                insert(ln, d, LN_ORDER);
            }
        })
    }
    /// Arrowheads at the start and the end of lines (`ARROWHEADS` types), each only if given.
    pub fn set_arrowheads(&mut self, i: usize, ids: &[u32], begin: Option<&str>, end: Option<&str>) -> R<()> {
        let t = |p: Option<&str>| p.map(|p| ARROWHEADS.iter().find(|x| x.1 == p).map_or("none", |x| x.1));
        let (begin, end) = (t(begin), t(end));
        self.change_ln(i, ids, |a, ln, pa| {
            for (k, v) in [("headEnd", begin), ("tailEnd", end)] {
                let Some(v) = v else { continue };
                // Large heads: the medium ones are hard to see on thin lines. One that was there
                // keeps its size.
                let old = ln.child(k).filter(|e| !matches!(e.attr("type").as_deref(), None | Some("none")));
                let size = ["w", "len"].map(|s| old.map_or("lg".to_string(), |e| e.attr(s).unwrap_or("med".into())));
                ln.remove(k);
                if v != "none" {
                    let mut e = a.new(&format!("{pa}:{k}"));
                    e.set_attr("type", v);
                    e.set_attr("w", &size[0]);
                    e.set_attr("len", &size[1]);
                    insert(ln, e, LN_ORDER);
                }
            }
        })
    }
    /// Ends (`LINE_CAPS`), corners (`LINE_JOINS`) and sizes of the heads (`HEAD_SIZES`), each only
    /// if given.
    pub(super) fn finish_line(&mut self, i: usize, ids: &[u32], cap: Option<&str>, join: Option<&str>, sizes: [Option<&str>; 2]) -> R<()> {
        self.change_ln(i, ids, |a, ln, pa| {
            if let Some(c) = cap {
                ln.set_attr("cap", c);
            }
            if let Some(j) = join {
                for x in LINE_JOINS {
                    ln.remove(x.1);
                }
                let mut e = a.new(&format!("{pa}:{j}"));
                if j == "miter" {
                    e.set_attr("lim", "800000");
                }
                insert(ln, e, LN_ORDER);
            }
            for (k, size) in ["headEnd", "tailEnd"].iter().zip(sizes) {
                if let (Some(e), Some(s)) = (ln.child_mut(k), size) {
                    e.set_attr("w", s);
                    e.set_attr("len", s);
                }
            }
        })
    }
    fn change_ln(&mut self, i: usize, ids: &[u32], change: impl Fn(&mut Tree, &mut Elem, &str)) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    if !matches!(s.local(), "sp" | "cxnSp" | "pic") {
                        continue;
                    }
                    let pre = s.prefix().to_string();
                    if s.child("spPr").is_none() {
                        let sp = x.0.new(&if pre.is_empty() { "spPr".into() } else { format!("{pre}:spPr") });
                        insert(s, sp, SP_ORDER);
                    }
                    let mut sp = s.child("spPr").cloned().expect("spPr");
                    if sp.child("ln").is_none() {
                        let ln = x.0.new(&format!("{pa}:ln"));
                        insert(&mut sp, ln, SPPR_ORDER);
                    }
                    change(&mut x.0, sp.child_mut("ln").expect("ln"), &pa);
                    *s.child_mut("spPr").expect("spPr") = sp;
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// Groups shapes. `shapes`: each shape with its box as drawn (shapes that inherit their place
    /// get it written). Returns the group.
    pub fn group_shapes(&mut self, i: usize, shapes: &[(u32, [f32; 4])]) -> R<u32> {
        if shapes.len() < 2 {
            return Err("para agrupar hacen falta dos formas o más".into());
        }
        self.free(i, &shapes.iter().map(|s| s.0).collect::<Vec<_>>())?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            let pa = prefix(&mut x.0.root, A, "a");
            let n = next_cnv(&x.0.root);
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let ids: Vec<u32> = shapes.iter().map(|f| f.0).collect();
            if t.elems().filter(|f| ids.contains(&f.id)).any(|f| placeholder_of(f).is_some()) {
                return Err("los marcadores de posición no se pueden agrupar".into());
            }
            // Effects of shapes inside a group cannot be played.
            let removed = crate::animation::ids_of(t, &ids);
            // In their stacking order, at the place of the topmost one.
            let pos: Vec<usize> = t.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(f) if ids.contains(&f.id) && matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame"))).map(|(k, _)| k).collect();
            if pos.len() < 2 {
                return Err("para agrupar hacen falta dos formas o más".into());
            }
            let mut children = vec![];
            for k in pos.iter().rev() {
                if let Child::E(f) = t.children.remove(*k) {
                    children.push(f);
                }
            }
            children.reverse();
            let position = pos[pos.len() - 1] + 1 - pos.len();
            let mut bboxes = vec![];
            for f in &mut children {
                let g = match xf_of(f) {
                    Some(g) => g,
                    None => {
                        let c = shapes.iter().find(|x| x.0 == f.id).map_or([0.; 4], |x| x.1);
                        for s in sites_mut(f) {
                            set_xfrm(&mut x.0, s, c, &pa);
                        }
                        Xf { x: c[0], y: c[1], w: c[2], h: c[3], ..Default::default() }
                    }
                };
                bboxes.push(g.bounding_box());
            }
            let x0 = bboxes.iter().map(|c| c[0]).fold(f32::MAX, f32::min);
            let y0 = bboxes.iter().map(|c| c[1]).fold(f32::MAX, f32::min);
            let x1 = bboxes.iter().map(|c| c[0] + c[2]).fold(f32::MIN, f32::max);
            let y1 = bboxes.iter().map(|c| c[1] + c[3]).fold(f32::MIN, f32::max);
            let (off, ext) = (format!("x=\"{}\" y=\"{}\"", emu(x0), emu(y0)), format!("cx=\"{}\" cy=\"{}\"", emu(x1 - x0), emu(y1 - y0)));
            let called = ooxml::word("Grupo");
            let s = format!("<{pp}:grpSp><{pp}:nvGrpSpPr><{pp}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{pp}:cNvGrpSpPr/><{pp}:nvPr/></{pp}:nvGrpSpPr><{pp}:grpSpPr><{pa}:xfrm><{pa}:off {off}/><{pa}:ext {ext}/><{pa}:chOff {off}/><{pa}:chExt {ext}/></{pa}:xfrm></{pp}:grpSpPr></{pp}:grpSp>");
            let mut group = x.0.from_text(&s);
            group.children.extend(children.into_iter().map(Child::E));
            let id = group.id;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            t.children.insert(position.min(t.children.len()), Child::E(group));
            crate::animation::prune(&mut x.0.root, &removed);
            Ok(id)
        })
    }
    /// Whether a shape is a group that can be undone.
    pub fn is_group(&mut self, i: usize, id: u32) -> bool {
        self.xml(i).ok().and_then(|x| scoped(&x.0)).is_some_and(|t| t.elems().any(|e| e.id == id && e.is("grpSp")))
    }
    /// Takes the shapes out of a group, where the group showed them. Returns them.
    pub fn ungroup(&mut self, i: usize, id: u32) -> R<Vec<u32>> {
        self.free(i, &[id])?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.id == id && f.is("grpSp"))).ok_or("no es un grupo")?;
            let Child::E(group) = t.children.remove(k) else { return Err("no es un grupo".into()) };
            // Its effects go with it: they were of the whole.
            let own = cnv(&group).map(|n| n.to_string());
            crate::animation::prune(&mut x.0.root, &own.into_iter().collect());
            let loose = carry_out(&mut x.0, group, &pa);
            let ids: Vec<u32> = loose.iter().map(|f| f.id).collect();
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let k = k.min(t.children.len());
            t.children.splice(k..k, loose.into_iter().map(Child::E));
            reconnect(&mut x.0);
            Ok(ids)
        })
    }
    /// Place of a shape as written (for lines: their ends come from its flips).
    pub fn site_of(&mut self, i: usize, id: u32) -> Option<([f32; 4], f32, bool, bool)> {
        let x = self.xml(i).ok()?;
        let g = xf_of(scoped(&x.0)?.elems().find(|e| e.id == id)?)?;
        Some(([g.x, g.y, g.w, g.h], g.rot, g.fh, g.fv))
    }
    /// What each end of a connector is glued to: the shape's element and the site.
    pub fn joins(&mut self, i: usize, id: u32) -> [Option<Union>; 2] {
        let Ok(x) = self.xml(i) else { return [None, None] };
        let Some(t) = scoped(&x.0) else { return [None, None] };
        let Some(c) = t.elems().find(|e| e.id == id) else { return [None, None] };
        joins_of(c, &label::sites_of(&x.0.root)).map(|u| {
            let (cid, position) = u?;
            let shape = t.elems().find(|e| cnv(e) == Some(cid))?.id;
            Some(Union { shape, position })
        })
    }
}

#[cfg(test)]
#[path = "stroke_tests.rs"]
mod tests;
#[path = "connector.rs"]
pub(super) mod connector;
pub use connector::{ConnectorKind, Leg};
#[path = "fill.rs"]
mod fill;
pub use fill::{FillStyle, HATCHES};
