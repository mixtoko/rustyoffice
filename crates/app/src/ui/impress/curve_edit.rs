//! Curves with the mouse: drawing them (curve, polygon, polyline), changing their points, and
//! making one shape of several. While dragging, only the outline over the page changes; the
//! shape is written once, when the button is released.
use ooxml::light_sort::LightSort as _;
use super::*;
use presentation::boolean::BoolOp;
use presentation::curve::{Contour, Curve, Node, NodeKind, Pt, MAX_NODES};
use render::Dash;

/// How near, in pixels, a point is taken.
const NEAR: f32 = 6.;
/// Most marks drawn at a time.
const MAX_MARKS: usize = 4000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum CurveCmd {
    /// The menu with all of these.
    Menu,
    /// Draw a curve, a polygon or a polyline.
    Pen(u8),
    /// The points of the chosen shape, shown or not.
    Points,
    ToCurve,
    /// Corner, smooth, symmetric.
    Kind(u8),
    Straight(bool),
    /// Adds a point where the menu was opened.
    Add,
    Delete,
    Open,
    Close,
    CombineMenu,
    /// `COMBINE`
    Combine(u8),
    /// Cuts shapes where they overlap.
    Fragment,
    /// Asks for the shapes between two (`shape_tools`), or how much some lean.
    Blend,
    Slant,
    /// The width, the height or both of the first shape chosen.
    SameSize(bool, bool),
    /// Each segment a line of its own, and lines joined end to end.
    Apart,
    Together,
}
pub(super) const PENS: [&str; 3] = ["Curva", "Polígono", "Polilínea"];
const COMBINE: [(&str, BoolOp); 4] = [("Unir", BoolOp::Merge), ("Restar", BoolOp::Subtract), ("Intersecar", BoolOp::Intersect), ("Combinar", BoolOp::Combine)];

pub(super) fn curve(c: CurveCmd) -> Action {
    obj(OpO::Curve(c))
}
pub(super) fn help(c: CurveCmd) -> &'static str {
    match c {
        CurveCmd::Menu => "Curvas, polígonos, puntos y combinar formas",
        _ => "",
    }
}

/// What is being dragged.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Grab {
    /// The handles of the point just drawn.
    Pen,
    Nodes { from: (f32, f32), first: (f32, f32), d: (f32, f32) },
    Handle { node: (usize, usize), after: bool, to: (f32, f32), free: bool },
    Frame { from: (f32, f32), until: (f32, f32), add: bool },
}
/// A curve being drawn, point by point. With clicks alone it goes smoothly through them.
#[derive(Clone, Debug, Default)]
pub(in crate::ui) struct Pen {
    kind: u8,
    nodes: Vec<Node>,
    /// The mouse, where the next point would go.
    mouse: Pt,
}
impl Pen {
    /// Forgets the points put, to begin somewhere else.
    pub(super) fn restart(&mut self) {
        self.nodes.clear();
    }
}
/// A shape whose points are shown.
#[derive(Clone, Debug)]
pub(in crate::ui) struct Points {
    pub id: u32,
    slide: usize,
    show: u64,
    pub curve: Curve,
    pub sel: Vec<(usize, usize)>,
    /// Where the menu was opened: contour, segment and parameter.
    place: Option<(usize, usize, f64)>,
}
#[derive(Clone, Debug, Default)]
pub(in crate::ui) struct Curves {
    pub pen: Option<Pen>,
    pub points: Option<Points>,
}

/// Entries of the align menu that make shapes as big as the first one chosen.
pub(super) fn size_items() -> Vec<bar::Choice> {
    vec![rule(), op("Igualar anchos", "", curve(CurveCmd::SameSize(true, false))), op("Igualar altos", "", curve(CurveCmd::SameSize(false, true))), op("Igualar anchos y altos", "", curve(CurveCmd::SameSize(true, true)))]
}
/// What makes other shapes of those chosen, that are `n`.
fn combine_items(n: usize) -> Vec<bar::Choice> {
    let mut v: Vec<bar::Choice> = COMBINE.iter().enumerate().map(|(k, o)| op(crate::lang::trc("forma", o.0), "", curve(CurveCmd::Combine(k as u8))).only_if(n > 1)).collect();
    v.extend([op("Fragmentar", "", curve(CurveCmd::Fragment)).only_if(n > 0), rule(), op("Disolvencia…", "", curve(CurveCmd::Blend)).only_if(n == 2)]);
    v
}
/// Toolbar icon: a curve with its two points.
pub(super) fn icon(o: &mut Vec<Command>, x: f32, y: f32, t: &Theme) {
    let c = Contour { nodes: vec![Node { p: (-6., 5.), before: (-6., 5.), after: (-6., -7.) }, Node { p: (6., -5.), before: (6., 7.), after: (6., -5.) }], closed: false, part: 0 };
    for w in c.flat(0.2).windows(2) {
        o.push(Command::Line { x0: x + w[0].0 as f32, y0: y + w[0].1 as f32, x1: x + w[1].0 as f32, y1: y + w[1].1 as f32, thickness: 1.4, color: t.text, dash: Dash::Solid });
    }
    for (a, b) in [(-6., 5.), (6., -5.)] {
        o.push(Command::Rect { x: x + a - 2.2, y: y + b - 2.2, w: 4.4, h: 4.4, color: t.accent });
    }
}
fn f64s(p: (f32, f32)) -> Pt {
    (p.0 as f64, p.1 as f64)
}

impl SlidesView {
    /// Keeps the points up to date with the shape (undo, other changes) and drops them when it
    /// is no longer the one chosen.
    pub(in crate::ui) fn sync_points(&mut self) {
        let Some(p) = &self.extra.curves.points else { return };
        let (i, id, slide) = (self.current, p.id, p.slide);
        if slide != i || self.sel != [id] || self.text.is_some() || !matches!(self.extra.mode, Mode::Normal | Mode::Master | Mode::NotesPage) {
            self.extra.curves.points = None;
            return;
        }
        let show = self.show(i);
        if p.show == show {
            return;
        }
        let c = self.editor.as_mut().and_then(|e| e.curve(i, id));
        match (c, &mut self.extra.curves.points) {
            (Some(c), Some(p)) => {
                (p.curve, p.show) = (c, show);
                let c = &p.curve;
                p.sel.retain(|n| c.node(*n).is_some());
            }
            _ => self.extra.curves.points = None,
        }
    }
    fn show_points(&mut self, id: u32) -> bool {
        let (i, show) = (self.current, self.show(self.current));
        let Some(curve) = self.editor.as_mut().and_then(|e| e.curve(i, id)) else { return false };
        self.leave_text();
        self.sel = vec![id];
        self.extra.crop = None;
        self.extra.curves = Curves { pen: None, points: Some(Points { id, slide: i, show, curve, sel: vec![], place: None }) };
        true
    }
    pub(in crate::ui) fn editing_points(&self) -> bool {
        self.extra.curves.points.is_some()
    }
    fn screen_of(&self, p: Pt) -> (f32, f32) {
        let s = self.position;
        (s.ox + p.0 as f32 * s.k, s.oy + p.1 as f32 * s.k)
    }
    /// What is under the mouse among the points: a handle of a chosen point, or a point.
    fn point_at(&self, x: f32, y: f32) -> Option<Hit> {
        let p = self.extra.curves.points.as_ref()?;
        let near = |q: Pt| {
            let q = self.screen_of(q);
            (q.0 - x).abs() <= NEAR && (q.1 - y).abs() <= NEAR
        };
        for w in &p.sel {
            let n = p.curve.node(*w)?;
            for (h, after) in [(n.after, true), (n.before, false)] {
                if h != n.p && near(h) {
                    return Some(Hit::Handle(*w, after));
                }
            }
        }
        let all = || p.curve.contours.iter().enumerate().flat_map(|(c, k)| k.nodes.iter().enumerate().map(move |(i, n)| ((c, i), n.p)));
        all().filter(|n| near(n.1)).last().map(|n| Hit::Node(n.0)).or_else(|| {
            let (sx, sy) = self.to_slide(x, y);
            let (c, i, t, d) = p.curve.nearest(f64s((sx, sy)))?;
            (d * self.position.k as f64 <= NEAR as f64).then_some(Hit::Segment(c, i, t))
        })
    }
    /// Cursor over the points, or while drawing a curve.
    pub(super) fn curve_cursor(&self, x: f32, y: f32) -> Option<Cursor> {
        if self.extra.curves.pen.is_some() {
            return Some(Cursor::Crosshair);
        }
        self.extra.curves.points.as_ref()?;
        Some(match self.point_at(x, y) {
            Some(Hit::Handle(..) | Hit::Node(_)) => Cursor::Crosshair,
            Some(Hit::Segment(..)) => Cursor::Hand,
            None => Cursor::Arrow,
        })
    }
    /// The curve as it is with the drag under way.
    fn dragged(&self) -> Option<std::borrow::Cow<'_, Curve>> {
        use std::borrow::Cow;
        let p = self.extra.curves.points.as_ref()?;
        Some(match self.gesture {
            Gesture::Curve(Grab::Nodes { d, .. }) if d != (0., 0.) => {
                let mut c = p.curve.clone();
                c.move_nodes(&p.sel, f64s(d));
                Cow::Owned(c)
            }
            Gesture::Curve(Grab::Handle { node, after, to, free }) => {
                let mut c = p.curve.clone();
                c.move_handle(node, after, f64s(to), free);
                Cow::Owned(c)
            }
            _ => Cow::Borrowed(&p.curve),
        })
    }
    fn outline(&self, o: &mut Vec<Command>, c: &Contour, color: u32) {
        let v: Vec<(f32, f32)> = c.flat(0.3 / self.position.k.max(0.01) as f64).iter().map(|p| self.screen_of(*p)).collect();
        let [x, y, w, h] = self.position.canvas;
        for s in v.windows(2) {
            let (a, b) = (s[0], s[1]);
            if a.0.max(b.0) >= x && a.0.min(b.0) <= x + w && a.1.max(b.1) >= y && a.1.min(b.1) <= y + h {
                o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.2, color, dash: Dash::Solid });
            }
        }
    }
    /// The points, their handles and the curve being drawn, over the page.
    pub(super) fn curve_layer(&self, o: &mut Vec<Command>, t: &Theme) {
        let line = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), dash| o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1., color: t.accent, dash });
        if let Some(p) = &self.extra.curves.pen {
            let mut c = Contour { nodes: p.nodes.clone(), closed: false, part: 0 };
            if self.gesture != Gesture::Curve(Grab::Pen) && !p.nodes.is_empty() {
                c.nodes.push(Node::corner(p.mouse));
            }
            if p.kind == 0 {
                presentation::curve::through(&mut c.nodes, false);
            }
            self.outline(o, &c, t.accent);
            if let (1, Some(a), Some(b)) = (p.kind, p.nodes.first().filter(|_| c.nodes.len() > 2), c.nodes.last()) {
                line(o, self.screen_of(b.p), self.screen_of(a.p), Dash::Dashed);
            }
            if let Some(n) = p.nodes.last().filter(|n| n.before != n.p) {
                line(o, self.screen_of(n.before), self.screen_of(n.after), Dash::Solid);
                self.dot(o, n.after, false, t);
            }
            for n in p.nodes.iter().rev().take(MAX_MARKS) {
                self.mark(o, n, false, t);
            }
            return;
        }
        let (Some(p), Some(c)) = (&self.extra.curves.points, self.dragged()) else { return };
        for k in &c.contours {
            self.outline(o, k, t.accent);
        }
        for w in p.sel.iter().take(MAX_MARKS) {
            let Some(n) = c.node(*w) else { continue };
            for h in [n.before, n.after] {
                if h != n.p {
                    line(o, self.screen_of(n.p), self.screen_of(h), Dash::Solid);
                    self.dot(o, h, true, t);
                }
            }
        }
        let [x, y, w, h] = self.position.canvas;
        let chosen: std::collections::HashSet<_> = p.sel.iter().copied().collect();
        let all = c.contours.iter().enumerate().flat_map(|(k, c)| c.nodes.iter().enumerate().map(move |(i, n)| ((k, i), n)));
        for (at, n) in all.filter(|(_, n)| inside([x - 5., y - 5., w + 10., h + 10.], self.screen_of(n.p).0, self.screen_of(n.p).1)).take(MAX_MARKS) {
            self.mark(o, n, chosen.contains(&at), t);
        }
        if let Gesture::Curve(Grab::Frame { from, until, .. }) = self.gesture {
            let (a, b) = (self.screen_of(f64s(from)), self.screen_of(f64s(until)));
            let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
            o.push(Command::Overlay { x, y, w, h, color: t.accent, alpha: 0.12 });
            o.extend(render::frame(x, y, w, h, 1., t.accent));
        }
    }
    /// A point: square if it is a corner, round if not; filled if it is chosen.
    fn mark(&self, o: &mut Vec<Command>, n: &Node, chosen: bool, t: &Theme) {
        let (x, y) = self.screen_of(n.p);
        let inner = if chosen { t.accent } else { 0xFFFFFF };
        if n.kind() == NodeKind::Corner {
            o.push(Command::Rect { x: x - 4., y: y - 4., w: 8., h: 8., color: t.accent });
            o.push(Command::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: inner });
        } else {
            o.push(Command::Polygon { points: paint::circle(x, y, 4.6), color: t.accent });
            o.push(Command::Polygon { points: paint::circle(x, y, 3.5), color: inner });
        }
    }
    fn dot(&self, o: &mut Vec<Command>, p: Pt, hollow: bool, t: &Theme) {
        let (x, y) = self.screen_of(p);
        o.push(Command::Polygon { points: paint::circle(x, y, 3.6), color: t.accent });
        if hollow {
            o.push(Command::Polygon { points: paint::circle(x, y, 2.2), color: 0xFFFFFF });
        }
    }
}
#[derive(Clone, Copy, Debug)]
enum Hit {
    Handle((usize, usize), bool),
    Node((usize, usize)),
    Segment(usize, usize, f64),
}

impl App {
    pub(super) fn curve_cmd(&mut self, c: CurveCmd) {
        let ids = self.affected();
        match c {
            CurveCmd::Menu => {
                let v = self.curve_items();
                self.menu_op(Op::Extra(OpX::Obj(OpO::Curve(c))), v);
            }
            CurveCmd::CombineMenu => {
                let v = combine_items(ids.len());
                self.menu_op(Op::Extra(OpX::Obj(OpO::Curve(c))), v);
            }
            CurveCmd::Pen(kind) => {
                if let Err(e) = self.prepare_slides() {
                    return self.notify(e);
                }
                let Some(v) = self.slides() else { return };
                v.leave_text();
                v.sel.clear();
                if let Some(d) = v.drawing.as_mut() {
                    d.herr = Default::default();
                }
                v.gesture = Gesture::Nothing;
                v.extra.curves = Curves { pen: Some(Pen { kind: kind % 3, ..Pen::default() }), points: None };
                self.notify("Pulsa para poner puntos; doble clic o Intro para terminar, Esc para dejarlo");
            }
            CurveCmd::Points => {
                if let Err(e) = self.prepare_slides() {
                    return self.notify(e);
                }
                let f = &mut self.fonts;
                let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
                v.ensure(f);
                if v.extra.curves.points.take().is_some() {
                    return;
                }
                if ids.len() != 1 || !v.show_points(ids[0]) {
                    self.notify("Elige una forma para editar sus puntos");
                }
            }
            CurveCmd::ToCurve => {
                if ids.is_empty() {
                    return self.notify("Elige antes una forma");
                }
                self.with_slides(|v, _| {
                    v.leave_text();
                    v.editor.as_mut().ok_or("no se puede editar")?.to_curves(v.current, &ids)
                });
            }
            CurveCmd::Combine(k) => {
                if ids.len() < 2 {
                    return self.notify("Elige dos formas o más");
                }
                let bool_op = COMBINE[k as usize % COMBINE.len()].1;
                self.with_slides(|v, _| {
                    v.leave_text();
                    let id = v.editor.as_mut().ok_or("no se puede editar")?.combine_shapes(v.current, &ids, bool_op)?;
                    v.sel = vec![id];
                    Ok(())
                });
            }
            CurveCmd::Blend => self.open_blend(),
            CurveCmd::Slant => self.open_slant(),
            CurveCmd::Fragment => {
                if ids.is_empty() {
                    return self.notify("Elige dos formas o más");
                }
                self.with_slides(|v, _| {
                    v.leave_text();
                    v.sel = v.editor.as_mut().ok_or("no se puede editar")?.fragment_shapes(v.current, &ids)?;
                    Ok(())
                });
            }
            CurveCmd::Apart | CurveCmd::Together => {
                if ids.is_empty() {
                    return self.notify("Elige antes una forma");
                }
                self.with_slides(|v, _| {
                    v.leave_text();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    v.sel = if c == CurveCmd::Apart { e.split_lines(v.current, &ids)? } else { vec![e.join_lines(v.current, &ids)?] };
                    Ok(())
                });
            }
            CurveCmd::SameSize(w, h) => {
                if ids.len() < 2 {
                    return self.notify("Elige dos formas o más");
                }
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.same_size(v.current, &ids, w, h));
            }
            CurveCmd::Kind(k) => {
                let kind = [NodeKind::Corner, NodeKind::Smooth, NodeKind::Symmetric][k as usize % 3];
                self.change_points(|p| p.curve.set_kind(&p.sel, kind));
            }
            CurveCmd::Straight(s) => self.change_points(|p| match p.place {
                // The segment under the menu, or those between the points chosen.
                Some((c, i, _)) if p.sel.len() < 2 => {
                    let n = p.curve.contours.get(c).map_or(1, |c| c.nodes.len().max(1));
                    p.curve.set_straight(&[(c, i), (c, (i + 1) % n)], s)
                }
                _ => p.curve.set_straight(&p.sel, s),
            }),
            CurveCmd::Add => self.change_points(|p| {
                let place = p.place.take().or_else(|| {
                    // Without a menu, halfway to the next point.
                    let (c, i) = *p.sel.first()?;
                    Some((c, i.min(p.curve.contours.get(c)?.segments().checked_sub(1)?), 0.5))
                });
                if let Some(n) = place.and_then(|(c, i, t)| p.curve.insert_node(c, i, t)) {
                    p.sel = vec![n];
                }
            }),
            CurveCmd::Delete => self.delete_points(),
            CurveCmd::Open => self.change_points(|p| {
                // From the last one, so that the rest keep their number.
                let mut v = p.sel.clone();
                v.light_sort();
                for n in v.into_iter().rev() {
                    p.curve.open_at(n);
                }
                p.sel.clear();
            }),
            CurveCmd::Close => self.change_points(|p| {
                let all = p.sel.is_empty();
                for c in 0..p.curve.contours.len() {
                    if (all || p.sel.iter().any(|n| n.0 == c)) && p.curve.close(c) {
                        let part = p.curve.contours[c].part;
                        p.curve.parts[part].0 = true;
                    }
                }
            }),
        }
    }
    /// The menu of curves of the toolbars.
    fn curve_items(&mut self) -> Vec<bar::Choice> {
        let on = self.slides().is_some_and(|v| v.editing_points());
        let mut v: Vec<bar::Choice> = PENS.iter().enumerate().map(|(k, n)| op(*n, "", curve(CurveCmd::Pen(k as u8)))).collect();
        v.extend([rule(), op(if on { "Terminar de editar puntos" } else { "Editar puntos" }, "F8", curve(CurveCmd::Points)), op("Convertir en curva", "", curve(CurveCmd::ToCurve)), op("Dividir en líneas", "", curve(CurveCmd::Apart)), op("Conectar líneas", "", curve(CurveCmd::Together)), rule()]);
        v.extend(combine_items(self.affected().len()));
        v
    }
    /// A change to the points in view, written in the shape as one step.
    fn change_points(&mut self, f: impl FnOnce(&mut Points)) {
        let Some(v) = self.slides() else { return };
        v.sync_points();
        let Some(before) = v.extra.curves.points.clone() else { return self.notify("Elige una forma para editar sus puntos") };
        let mut p = before.clone();
        f(&mut p);
        p.place = None;
        if p.curve == before.curve {
            v.extra.curves.points = Some(p);
            return;
        }
        let id = p.id;
        if p.curve.is_empty() {
            v.extra.curves.points = None;
            self.impress_op(Op::DeleteShapes);
            return;
        }
        self.with_slides(|v, fonts| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.set_curve(i, id, &p.curve)?;
            p.show = 0;
            v.extra.curves.points = Some(p);
            v.ensure(fonts);
            v.sync_points();
            Ok(())
        });
    }
    fn delete_points(&mut self) {
        self.change_points(|p| {
            p.curve.delete_nodes(&p.sel);
            p.sel.clear();
        });
    }
    /// Press on the canvas while drawing a curve or changing points. Says if it was for them.
    pub(super) fn curve_click(&mut self, x: f32, y: f32, m: Mods, times: u32) -> bool {
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        if v.extra.curves.pen.is_some() {
            return self.pen_click(x, y, m, times);
        }
        v.ensure(fonts);
        v.sync_points();
        if v.extra.curves.points.is_none() {
            return false;
        }
        let at = v.to_slide(x, y);
        let hit = v.point_at(x, y);
        let handle = |v: &SlidesView, w, after| {
            let n = v.extra.curves.points.as_ref().and_then(|p| p.curve.node(w)).copied();
            n.map_or(at, |n| if after { n.after } else { n.before }.into_f32())
        };
        let to = match hit {
            Some(Hit::Handle(w, after)) => handle(v, w, after),
            _ => at,
        };
        let Some(p) = v.extra.curves.points.as_mut() else { return false };
        p.place = None;
        v.gesture = match hit {
            Some(Hit::Handle(node, after)) => Gesture::Curve(Grab::Handle { node, after, to, free: m.shift }),
            Some(Hit::Node(n)) => {
                match (p.sel.iter().position(|w| *w == n), m.shift) {
                    (Some(k), true) => {
                        p.sel.remove(k);
                        v.gesture = Gesture::Nothing;
                        return true;
                    }
                    (None, true) => p.sel.push(n),
                    (None, false) => p.sel = vec![n],
                    _ => {}
                }
                let first = p.curve.node(n).map_or(at, |n| n.p.into_f32());
                Gesture::Curve(Grab::Nodes { from: at, first, d: (0., 0.) })
            }
            Some(Hit::Segment(c, i, t)) => {
                if times >= 2 {
                    p.place = Some((c, i, t));
                    v.gesture = Gesture::Nothing;
                    self.curve_cmd(CurveCmd::Add);
                    return true;
                }
                // The segment, by its two ends.
                let n = p.curve.contours[c].nodes.len();
                p.sel = vec![(c, i), (c, (i + 1) % n)];
                Gesture::Curve(Grab::Nodes { from: at, first: at, d: (0., 0.) })
            }
            None => Gesture::Curve(Grab::Frame { from: at, until: at, add: m.shift }),
        };
        true
    }
    fn pen_click(&mut self, x: f32, y: f32, m: Mods, times: u32) -> bool {
        let Some(v) = self.slides() else { return false };
        let at = v.pen_place((x, y), m.shift);
        let near = |v: &SlidesView, q: Pt| {
            let q = v.screen_of(q);
            (q.0 - x).abs() <= NEAR && (q.1 - y).abs() <= NEAR
        };
        let first = v.extra.curves.pen.as_ref().and_then(|p| p.nodes.first().copied().filter(|_| p.nodes.len() > 2));
        if first.is_some_and(|n| near(v, n.p)) {
            self.finish_pen(true);
        } else if times >= 2 {
            self.finish_pen(false);
        } else if let Some(p) = &mut v.extra.curves.pen {
            if p.nodes.len() < MAX_NODES {
                p.nodes.push(Node::corner(at));
                p.mouse = at;
                v.gesture = Gesture::Curve(Grab::Pen);
            }
        }
        true
    }
    /// The curve drawn goes to the page. `closed` if it ended on its first point.
    fn finish_pen(&mut self, closed: bool) {
        let Some(v) = self.slides() else { return };
        v.gesture = Gesture::Nothing;
        let Some(p) = v.extra.curves.pen.take() else { return };
        let mut nodes = p.nodes;
        nodes.dedup_by(|b, a| (a.p.0 - b.p.0).abs() + (a.p.1 - b.p.1).abs() < 0.01);
        let closed = (closed || p.kind == 1) && nodes.len() > 2;
        if nodes.len() < 2 {
            return;
        }
        if p.kind == 0 {
            presentation::curve::through(&mut nodes, closed);
        }
        let c = Curve { contours: vec![Contour { nodes, closed, part: 0 }], parts: vec![(closed, true)] };
        self.with_slides(|v, _| {
            let id = v.editor.as_mut().ok_or("no se puede editar")?.insert_curve(v.current, &c)?;
            v.sel = vec![id];
            Ok(())
        });
    }
    /// The mouse moves without a button: the line to the next point follows it. Says if there
    /// is something to draw again.
    pub(in crate::ui) fn pen_moves(&mut self, x: f32, y: f32) -> bool {
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        if v.extra.curves.pen.as_ref().is_none_or(|p| p.nodes.is_empty()) {
            return false;
        }
        let at = v.pen_place((x, y), false);
        if let Some(p) = &mut v.extra.curves.pen {
            p.mouse = at;
        }
        true
    }
    pub(super) fn curve_drag(&mut self, x: f32, y: f32) -> Cursor {
        let still = (x - self.pressed.0).abs() < 3. && (y - self.pressed.1).abs() < 3.;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return Cursor::Arrow };
        let at = v.to_slide(x, y);
        let Gesture::Curve(g) = v.gesture else { return Cursor::Arrow };
        v.gesture = Gesture::Curve(match g {
            Grab::Pen => {
                let curved = v.extra.curves.pen.as_ref().is_some_and(|p| p.kind == 0);
                if let Some(n) = v.extra.curves.pen.as_mut().and_then(|p| p.nodes.last_mut()).filter(|_| curved && !still) {
                    n.after = f64s(at);
                    n.before = (2. * n.p.0 - n.after.0, 2. * n.p.1 - n.after.1);
                }
                g
            }
            Grab::Nodes { from, first, .. } => {
                let to = v.snap((first.0 + at.0 - from.0, first.1 + at.1 - from.1));
                Grab::Nodes { from, first, d: if still { (0., 0.) } else { (to.0 - first.0, to.1 - first.1) } }
            }
            Grab::Handle { node, after, free, .. } if !still => Grab::Handle { node, after, to: v.snap(at), free },
            Grab::Frame { from, add, .. } => Grab::Frame { from, until: at, add },
            g => g,
        });
        Cursor::Crosshair
    }
    pub(super) fn curve_release(&mut self, g: Grab) {
        let Some(v) = self.slides() else { return };
        match g {
            // Dragging the first side of straight lines draws it.
            Grab::Pen => {
                let (x, y) = self.mouse;
                if (x - self.pressed.0).abs() < 3. && (y - self.pressed.1).abs() < 3. {
                    return;
                }
                let Some(v) = self.slides() else { return };
                let at = v.pen_place((x, y), v.extra.mods.shift);
                if let Some(p) = v.extra.curves.pen.as_mut().filter(|p| p.kind != 0 && p.nodes.len() < MAX_NODES) {
                    p.nodes.push(Node::corner(at));
                    p.mouse = at;
                }
            }
            Grab::Nodes { d, .. } => {
                if d != (0., 0.) {
                    self.change_points(|p| p.curve.move_nodes(&p.sel, f64s(d)));
                }
            }
            Grab::Handle { node, after, to, free } => {
                let same = v.extra.curves.points.as_ref().and_then(|p| p.curve.node(node)).is_none_or(|n| f64s(to) == if after { n.after } else { n.before } || to == if after { n.after } else { n.before }.into_f32());
                if !same {
                    self.change_points(|p| p.curve.move_handle(node, after, f64s(to), free));
                }
            }
            Grab::Frame { from, until, add } => {
                let k = v.position.k;
                let click = (from.0 - until.0).hypot(from.1 - until.1) * k < 3.;
                let other = v.shape_at(from.0, from.1);
                let Some(p) = &mut v.extra.curves.points else { return };
                if click {
                    // Outside of the shape, a second click leaves it.
                    if p.sel.is_empty() && other != Some(p.id) {
                        v.extra.curves.points = None;
                        v.sel = other.into_iter().collect();
                    } else {
                        p.sel.clear();
                    }
                    return;
                }
                let (x0, y0, x1, y1) = (from.0.min(until.0) as f64, from.1.min(until.1) as f64, from.0.max(until.0) as f64, from.1.max(until.1) as f64);
                let found = p.curve.contours.iter().enumerate().flat_map(|(c, k)| k.nodes.iter().enumerate().filter(|(_, n)| n.p.0 >= x0 && n.p.0 <= x1 && n.p.1 >= y0 && n.p.1 <= y1).map(move |(i, _)| (c, i)));
                let mut sel: std::collections::BTreeSet<(usize, usize)> = found.collect();
                if add {
                    sel.extend(p.sel.iter());
                }
                p.sel = sel.into_iter().collect();
            }
        }
    }
    /// Keys while drawing a curve or changing points, and F8.
    pub(super) fn curve_key(&mut self, k: Key, m: Mods) -> bool {
        let v = match self.slides() {
            Some(v) => v,
            None => return false,
        };
        if let Some(p) = &mut v.extra.curves.pen {
            match k {
                Key::Esc => (v.extra.curves.pen, v.gesture) = (None, Gesture::Nothing),
                Key::Enter => self.finish_pen(false),
                Key::Backspace | Key::Delete => {
                    p.nodes.pop();
                }
                _ => return false,
            }
            return true;
        }
        if k == Key::F8 && !m.ctrl && !m.alt && !m.shift {
            self.curve_cmd(CurveCmd::Points);
            return true;
        }
        v.sync_points();
        let grid = v.grid();
        let Some(p) = &mut v.extra.curves.points else { return false };
        let step = if m.alt { 1. / v.position.k.max(0.01) } else if m.ctrl { 1. } else if grid { units::grid_step() } else if m.shift { 10. * super::mouse::STEP } else { super::mouse::STEP } as f64;
        let d = match k {
            Key::Left => (-step, 0.),
            Key::Right => (step, 0.),
            Key::Up => (0., -step),
            Key::Down => (0., step),
            Key::Esc => {
                v.extra.curves.points = None;
                return true;
            }
            Key::Delete | Key::Backspace if !p.sel.is_empty() => {
                self.delete_points();
                return true;
            }
            Key::Tab => {
                let all: Vec<(usize, usize)> = p.curve.contours.iter().enumerate().flat_map(|(c, k)| (0..k.nodes.len()).map(move |i| (c, i))).collect();
                let i = p.sel.last().and_then(|n| all.iter().position(|w| w == n)).map_or(0, |i| i as i64 + if m.shift { -1 } else { 1 });
                p.sel = vec![all[i.rem_euclid(all.len().max(1) as i64) as usize]];
                return true;
            }
            Key::Char('a') if m.ctrl && !m.shift && !m.alt => {
                p.sel = p.curve.contours.iter().enumerate().flat_map(|(c, k)| (0..k.nodes.len()).map(move |i| (c, i))).collect();
                return true;
            }
            // Letters would write in the shape.
            Key::Char(_) | Key::Enter if !m.ctrl && !m.alt => return true,
            _ => return false,
        };
        if p.sel.is_empty() {
            return false;
        }
        self.change_points(|p| p.curve.move_nodes(&p.sel, d));
        true
    }
    /// Right click on the points. Says if there is a menu for them.
    pub(super) fn curve_menu(&mut self, x: f32, y: f32) -> bool {
        let Some(v) = self.slides() else { return false };
        if v.extra.curves.pen.is_some() {
            self.finish_pen(false);
            return true;
        }
        v.sync_points();
        if !v.editing_points() || !inside(v.position.canvas, x, y) {
            return false;
        }
        let hit = v.point_at(x, y);
        let Some(p) = &mut v.extra.curves.points else { return false };
        p.place = None;
        match hit {
            Some(Hit::Node(n) | Hit::Handle(n, _)) if !p.sel.contains(&n) => p.sel = vec![n],
            Some(Hit::Segment(c, i, t)) => {
                p.place = Some((c, i, t));
                p.sel.clear();
            }
            _ => {}
        }
        let kind = match p.sel[..] {
            [n] => p.curve.node(n).map(|n| n.kind()),
            _ => None,
        };
        let some = !p.sel.is_empty();
        let segment = p.place.is_some() || p.sel.len() > 1;
        let open = p.curve.contours.iter().any(|c| !c.closed && c.nodes.len() > 2);
        let mut o = vec![];
        if some {
            for (k, (n, x)) in [("Punto de esquina", NodeKind::Corner), ("Punto suave", NodeKind::Smooth), ("Punto simétrico", NodeKind::Symmetric)].into_iter().enumerate() {
                o.push(op(format!("{}{}", if kind == Some(x) { "✓ " } else { "     " }, crate::lang::tr(n)), "", curve(CurveCmd::Kind(k as u8))));
            }
            o.push(rule());
        }
        if p.place.is_some() || some {
            o.push(op("Añadir un punto", "", curve(CurveCmd::Add)));
        }
        if some {
            o.push(op("Eliminar los puntos", "Supr", curve(CurveCmd::Delete)));
        }
        if segment {
            o.extend([op("Segmento recto", "", curve(CurveCmd::Straight(true))), op("Segmento curvo", "", curve(CurveCmd::Straight(false)))]);
        }
        if some {
            o.extend([rule(), op("Abrir la curva aquí", "", curve(CurveCmd::Open))]);
        }
        if open {
            o.push(op("Cerrar la curva", "", curve(CurveCmd::Close)));
        }
        o.extend([rule(), op("Terminar de editar puntos", "F8", curve(CurveCmd::Points))]);
        self.menu_pos = (x, y);
        self.open_menu(x, y, o);
        true
    }
}
impl SlidesView {
    /// Where a point goes: on the grid, and with Shift in line with the last one at 45 degrees.
    fn pen_place(&self, (x, y): (f32, f32), shift: bool) -> Pt {
        let p = self.snap(self.to_slide(x, y));
        let last = self.extra.curves.pen.as_ref().and_then(|p| p.nodes.last());
        let Some(l) = last.filter(|_| shift) else { return f64s(p) };
        let d = (p.0 as f64 - l.p.0, p.1 as f64 - l.p.1);
        let step = std::f64::consts::FRAC_PI_4;
        let (s, c) = ((d.1.atan2(d.0) / step).round() * step).sin_cos();
        let r = d.0.hypot(d.1);
        (l.p.0 + r * c, l.p.1 + r * s)
    }
}
trait IntoF32 {
    fn into_f32(self) -> (f32, f32);
}
impl IntoF32 for Pt {
    fn into_f32(self) -> (f32, f32) {
        (self.0 as f32, self.1 as f32)
    }
}

#[cfg(test)]
#[path = "curve_tests.rs"]
mod tests;
