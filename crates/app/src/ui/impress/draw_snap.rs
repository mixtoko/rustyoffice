//! While moving, drawing or sizing shapes their edges and centres snap to the grid, to the guides, or to those of
//! the other shapes and of the page, with a line where they meet; and, in RustyDraw, rulers (centimetres or inches) along the top and
//! the left of the canvas, marking the extent of the chosen shapes.
use super::*;
use presentation::edit::Guide;

#[path = "guides_dialog.rs"]
mod guides_dialog;

/// Distance, in pixels, at which an edge snaps.
const SNAP_PX: f32 = 6.;
/// Width of the rulers, in pixels.
const RULER: f32 = 16.;
const PT_CM: f32 = 72. / 2.54;

/// Nearest candidate to any of `moving`, within `tol`: the shift and the line.
fn nearest(moving: [f32; 3], candidates: &[f32], tol: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for m in moving {
        for c in candidates {
            let d = c - m;
            if d.abs() <= tol && best.is_none_or(|b| d.abs() < b.0.abs()) {
                best = Some((d, *c));
            }
        }
    }
    best
}

/// Orders of the grid, the snapping and the guides.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum SnapCmd {
    Menu,
    Grid,
    /// To the edges and middles of the other shapes and of the page.
    Shapes,
    /// Shows the guides, or hides them.
    Guides,
    /// A new guide in the middle of the page; vertical or not.
    Add(bool),
    /// Two vertical ones that make three equal columns, for a leaflet folded in three.
    Thirds,
    Clear,
    /// All of them, with their places in figures.
    Places,
    /// How far apart the dots of the grid are.
    Step,
}
fn order(c: SnapCmd) -> Action {
    obj(OpO::Snap(c))
}
/// What things stick to while they are moved.
#[derive(Default, Debug)]
pub(in crate::ui) struct Snaps {
    /// Snap to the grid, and show it.
    pub grid: bool,
    /// Shapes snap to the others and to the page; off by default, as in LibreOffice.
    pub shapes: bool,
    pub hide_guides: bool,
    /// Lines of the snap under way, in page points: vertical or not, and where.
    pub marks: Vec<(bool, f32)>,
}

/// Entries of the menus.
pub(in crate::ui) fn items(v: &SlidesView) -> Vec<bar::Choice> {
    let s = &v.extra.snaps;
    let check = |on: bool, n: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(n));
    let mut o = vec![
        op(check(s.grid, "Ajustar a la rejilla"), "", order(SnapCmd::Grid)),
        op("Distancia de la rejilla…", "", order(SnapCmd::Step)),
        op(check(s.shapes, "Ajustar a las formas"), "", order(SnapCmd::Shapes)),
        op(check(!s.hide_guides, "Guías"), "", order(SnapCmd::Guides)),
        op("Guía vertical nueva", "", order(SnapCmd::Add(true))),
        op("Guía horizontal nueva", "", order(SnapCmd::Add(false))),
        op("Guías para un tríptico", "", order(SnapCmd::Thirds)),
        op("Posición de las guías…", "", order(SnapCmd::Places)),
    ];
    if !v.guides().is_empty() {
        o.push(op("Quitar las guías", "", order(SnapCmd::Clear)));
    }
    o
}

impl App {
    pub(in crate::ui) fn snap_cmd(&mut self, c: SnapCmd) {
        if let SnapCmd::Add(_) | SnapCmd::Thirds | SnapCmd::Clear | SnapCmd::Places = c {
            if let Err(e) = self.prepare_slides() {
                return self.notify(e);
            }
        }
        let Some(v) = self.slides() else { return };
        match c {
            SnapCmd::Menu => {
                let o = items(v);
                self.menu_op(Op::Extra(OpX::Obj(OpO::Snap(c))), o);
            }
            SnapCmd::Grid => v.extra.snaps.grid = !v.extra.snaps.grid,
            SnapCmd::Shapes => v.extra.snaps.shapes = !v.extra.snaps.shapes,
            SnapCmd::Guides => v.extra.snaps.hide_guides = !v.extra.snaps.hide_guides,
            SnapCmd::Add(vertical) => {
                let (w, h) = v.sizes();
                let mut g = v.guides();
                // Not over another one.
                let mut at = if vertical { w } else { h } / 2.;
                while g.iter().any(|x| x.vertical == vertical && (x.at - at).abs() < 1.) {
                    at += PT_CM;
                }
                g.push(Guide { vertical, at });
                v.extra.snaps.hide_guides = false;
                self.put_guides(g);
            }
            SnapCmd::Thirds => {
                let (w, mut g) = (v.sizes().0, v.guides());
                for at in [w / 3., w * 2. / 3.] {
                    if !g.iter().any(|x| x.vertical && (x.at - at).abs() < 0.1) {
                        g.push(Guide { vertical: true, at });
                    }
                }
                v.extra.snaps.hide_guides = false;
                self.put_guides(g);
            }
            SnapCmd::Clear => self.put_guides(vec![]),
            SnapCmd::Step => self.open_grid_step(),
            SnapCmd::Places => self.open_guides(),
        }
    }
    fn put_guides(&mut self, g: Vec<Guide>) {
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_guides(g));
    }
    /// A guide is dropped: outside of the page, it goes away.
    pub(in crate::ui) fn guide_release(&mut self, k: Option<usize>, vertical: bool, at: f32) {
        let Some(v) = self.slides() else { return };
        let (w, h) = v.sizes();
        let mut g = v.guides();
        let before = g.clone();
        let inside = at >= 0. && at <= if vertical { w } else { h };
        match k {
            Some(k) if k < g.len() && !inside => {
                g.remove(k);
            }
            Some(k) if k < g.len() => g[k].at = at,
            None if inside => g.push(Guide { vertical, at }),
            _ => {}
        }
        if g != before {
            self.put_guides(g);
        }
    }
}

impl SlidesView {
    pub(in crate::ui) fn guides(&self) -> Vec<Guide> {
        self.editor.as_ref().map(|e| e.guides()).unwrap_or_default()
    }
    /// How near something has to be to stick, in slide points.
    fn reach(&self) -> f32 {
        SNAP_PX / self.position.k.max(0.01)
    }
    fn shown_guides(&self) -> Vec<Guide> {
        if self.extra.snaps.hide_guides { vec![] } else { self.guides() }
    }
    /// A coordinate on the nearest guide, or on the grid.
    pub(in crate::ui) fn snap_axis(&self, vertical: bool, v: f32) -> f32 {
        let near = self.shown_guides().into_iter().filter(|g| g.vertical == vertical).map(|g| g.at).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()));
        match near {
            Some(g) if (g - v).abs() <= self.reach() => g,
            _ if self.grid() => stroke::round(v),
            _ => v,
        }
    }
    /// The edge of another shape or of the page near `v`, for what is being drawn or sized.
    fn edge_near(&self, vertical: bool, v: f32) -> Option<f32> {
        if !self.extra.snaps.shapes || self.grid() {
            return None;
        }
        let (sw, sh) = self.sizes();
        let shapes = self.shapes();
        // As when moving: a page with thousands only snaps to the first ones.
        let others = shapes.iter().filter(|f| !self.sel.contains(&f.id)).take(2000).map(|f| f.bbox);
        let edges = others.flat_map(|[x, y, w, h]| if vertical { [x, x + w] } else { [y, y + h] });
        let near = edges.chain([0., if vertical { sw } else { sh }]).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))?;
        ((near - v).abs() <= self.reach()).then_some(near)
    }
    /// A coordinate on the edge of another shape, or else where `snap_axis` says.
    pub(in crate::ui) fn snap_edge(&self, vertical: bool, v: f32) -> f32 {
        let s = self.snap_axis(vertical, v);
        if s != v { s } else { self.edge_near(vertical, v).unwrap_or(v) }
    }
    /// A corner of what is being drawn, with the lines to show for the edges it is on.
    pub(in crate::ui) fn snap_corner(&mut self, p: (f32, f32)) -> (f32, f32) {
        let q = (self.snap_edge(true, p.0), self.snap_edge(false, p.1));
        let on = [(true, q.0), (false, q.1)];
        self.extra.snaps.marks = on.into_iter().filter(|(vertical, at)| self.edge_near(*vertical, *at) == Some(*at)).collect();
        q
    }
    pub(in crate::ui) fn shows_rulers(&self) -> bool {
        self.drawing.as_ref().map_or(self.extra.rulers, |d| !d.hide_rulers)
    }
    /// Starts moving the guide under the mouse, or a new one from a ruler.
    pub(in crate::ui) fn guide_grab(&self, x: f32, y: f32) -> Option<Gesture> {
        let [lx, ly, ..] = self.position.canvas;
        let at = self.to_slide(x, y);
        if self.shows_rulers() {
            let (left, top) = (x < lx + RULER, y < ly + RULER);
            if left != top {
                return Some(Gesture::Guide { k: None, vertical: left, at: if left { at.0 } else { at.1 } });
            }
        }
        let near = 4. / self.position.k.max(0.01);
        let g = self.shown_guides();
        let k = g.iter().rposition(|g| (g.at - if g.vertical { at.0 } else { at.1 }).abs() <= near)?;
        Some(Gesture::Guide { k: Some(k), vertical: g[k].vertical, at: g[k].at })
    }
    /// The move `d` of the chosen shapes, snapped to other shapes, to the page and to the
    /// guides. Leaves the lines to show while moving.
    pub(in crate::ui) fn snap_objects(&mut self, d: (f32, f32)) -> (f32, f32) {
        self.extra.snaps.marks.clear();
        let guides = self.shown_guides();
        let others = self.extra.snaps.shapes && !self.grid();
        if !others && guides.is_empty() {
            return d;
        }
        let (sw, sh) = self.sizes();
        let shapes = self.shapes();
        let selected = shapes.iter().filter(|f| self.sel.contains(&f.id)).map(|f| f.bbox);
        let Some(b) = selected.map(|c| [c[0], c[1], c[0] + c[2], c[1] + c[3]]).reduce(|a, c| [a[0].min(c[0]), a[1].min(c[1]), a[2].max(c[2]), a[3].max(c[3])]) else { return d };
        let line = |vertical: bool| guides.iter().filter(move |g| g.vertical == vertical).map(|g| g.at);
        let (mut xs, mut ys): (Vec<f32>, Vec<f32>) = (line(true).collect(), line(false).collect());
        if others {
            xs.extend([0., sw / 2., sw]);
            ys.extend([0., sh / 2., sh]);
            // The other shapes; a page with thousands only snaps to the first ones.
            for f in shapes.iter().filter(|f| !self.sel.contains(&f.id)).take(2000) {
                let [x, y, w, h] = f.bbox;
                xs.extend([x, x + w / 2., x + w]);
                ys.extend([y, y + h / 2., y + h]);
            }
        }
        let tol = self.reach();
        let mx = [b[0] + d.0, (b[0] + b[2]) / 2. + d.0, b[2] + d.0];
        let my = [b[1] + d.1, (b[1] + b[3]) / 2. + d.1, b[3] + d.1];
        let (sx, sy) = (nearest(mx, &xs, tol), nearest(my, &ys, tol));
        self.extra.snaps.marks = sx.map(|g| (true, g.1)).into_iter().chain(sy.map(|g| (false, g.1))).collect();
        (d.0 + sx.map_or(0., |g| g.0), d.1 + sy.map_or(0., |g| g.0))
    }
    /// The dots of the grid, only in view and never closer than 8 pixels.
    pub(in crate::ui) fn grid_layer(&self, o: &mut Vec<Command>) {
        if !self.grid() {
            return;
        }
        let s = self.position;
        let (sw, sh) = self.sizes();
        let step = units::grid_step();
        let step = step * (8. / (step * s.k)).max(1.).ceil();
        let l = s.canvas;
        let (i0, i1) = (((l[0] - s.ox) / s.k / step).floor().max(0.) as i32, ((l[0] + l[2] - s.ox) / s.k / step).ceil().min(sw / step) as i32);
        let (j0, j1) = (((l[1] - s.oy) / s.k / step).floor().max(0.) as i32, ((l[1] + l[3] - s.oy) / s.k / step).ceil().min(sh / step) as i32);
        for i in i0..=i1 {
            for j in j0..=j1 {
                let q = (s.ox + i as f32 * step * s.k, s.oy + j as f32 * step * s.k);
                o.push(Command::Rect { x: q.0 - 0.5, y: q.1 - 0.5, w: 1.2, h: 1.2, color: 0x8C939D });
            }
        }
    }

    /// The guides, those of the move under way, and the rulers.
    pub(in crate::ui) fn draw_overlays(&self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        let s = self.position;
        let l = s.canvas;
        let line = |o: &mut Vec<Command>, vertical: bool, at: f32, color: u32| {
            let (x0, y0, x1, y1) = if vertical { let x = s.ox + at * s.k; (x, l[1], x, l[1] + l[3]) } else { let y = s.oy + at * s.k; (l[0], y, l[0] + l[2], y) };
            o.push(Command::Line { x0, y0, x1, y1, thickness: 1., color, dash: Dash::Dashed });
        };
        let moving = match self.gesture {
            Gesture::Guide { k, vertical, at } => {
                line(o, vertical, at, t.accent);
                k
            }
            _ => None,
        };
        self.margin_lines(o);
        for (_, g) in self.shown_guides().iter().enumerate().filter(|g| Some(g.0) != moving) {
            line(o, g.vertical, g.at, 0x4FA3A5);
        }
        if matches!(self.gesture, Gesture::Move { .. } | Gesture::Create { .. }) {
            for (vertical, at) in &self.extra.snaps.marks {
                line(o, *vertical, *at, 0xD9622B);
            }
        }
        if self.shows_rulers() {
            self.rulers(o, f, t);
        }
    }

    /// The margins of the pages of a drawing, if it has any.
    fn margin_lines(&self, o: &mut Vec<Command>) {
        let m = self.editor.as_ref().map_or(self.read_margins, |e| e.margins());
        if self.drawing.is_none() || m == [0.; 4] {
            return;
        }
        let (s, (w, h)) = (self.position, self.sizes());
        let (x0, y0, x1, y1) = (s.ox + m[0] * s.k, s.oy + m[1] * s.k, s.ox + (w - m[2]) * s.k, s.oy + (h - m[3]) * s.k);
        if x1 > x0 && y1 > y0 {
            o.extend(render::frame(x0, y0, x1 - x0, y1 - y0, 1., 0xC8CDD3));
        }
    }
    fn scale(&self) -> ooxml::drawing_scale::Scale {
        self.editor.as_ref().map_or(self.read_scale, |e| e.scale())
    }
    fn rulers(&self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        let s = self.position;
        let [lx, ly, lw, lh] = s.canvas;
        let (sw, sh) = self.sizes();
        o.push(Command::Rect { x: lx, y: ly, w: lw, h: RULER, color: t.bar });
        o.push(Command::Rect { x: lx, y: ly, w: RULER, h: lh, color: t.bar });
        // The page, lighter; the chosen shapes, marked.
        let clip = |a: f32, b: f32, lo: f32, hi: f32| (a.max(lo), b.min(hi));
        let (px0, px1) = clip(s.ox, s.ox + sw * s.k, lx + RULER, lx + lw);
        let (py0, py1) = clip(s.oy, s.oy + sh * s.k, ly + RULER, ly + lh);
        if px1 > px0 {
            o.push(Command::Rect { x: px0, y: ly + 2., w: px1 - px0, h: RULER - 4., color: t.field });
        }
        if py1 > py0 {
            o.push(Command::Rect { x: lx + 2., y: py0, w: RULER - 4., h: py1 - py0, color: t.field });
        }
        let sel: Vec<[f32; 4]> = self.shapes().iter().filter(|f| self.sel.contains(&f.id)).map(|f| f.bbox).collect();
        if let Some(b) = sel.iter().map(|c| [c[0], c[1], c[0] + c[2], c[1] + c[3]]).reduce(|a, c| [a[0].min(c[0]), a[1].min(c[1]), a[2].max(c[2]), a[3].max(c[3])]) {
            let (a, z) = clip(s.ox + b[0] * s.k, s.ox + b[2] * s.k, lx + RULER, lx + lw);
            if z > a {
                o.push(Command::Rect { x: a, y: ly + 2., w: z - a, h: RULER - 4., color: t.active_header });
            }
            let (a, z) = clip(s.oy + b[1] * s.k, s.oy + b[3] * s.k, ly + RULER, ly + lh);
            if z > a {
                o.push(Command::Rect { x: lx + 2., y: a, w: RULER - 4., h: z - a, color: t.active_header });
            }
        }
        o.push(Command::Rect { x: lx, y: ly + RULER - 1., w: lw, h: 1., color: t.line });
        o.push(Command::Rect { x: lx + RULER - 1., y: ly, w: 1., h: lh, color: t.line });
        // Numbers every 1, 2, 5 or 10 units, never closer than 36 pixels; ticks every one
        // (or ten to a number, or one) if they are at least 5 pixels apart.
        let scale = Some(self.scale()).filter(|c| c.paper != c.real);
        let (cm, step, minor) = match scale {
            // With a scale, in what is drawn: a metre may be a lot of paper, or very little.
            Some(c) => scaled_ticks(c.on_paper(1.) * s.k),
            None => {
                let cm = units::unit().points() * s.k;
                let step = [1., 2., 5., 10., 20., 50., 100., 200., 500.].into_iter().find(|p| p * cm >= 36.).unwrap_or(1000.);
                (cm, step, if cm >= 5. { 1. } else if step >= 10. && step / 10. * cm >= 5. { step / 10. } else { step })
            }
        };
        let every = ((step / minor).round() as i64).max(1);
        let decimals = if step >= 1. { 0 } else { (-step.log10() - 1e-3).ceil() as usize };
        let comma = if ooxml::text_language().starts_with("en") { "." } else { "," };
        let face = f.find("Carlito", false, false);
        let size = 9.;
        for horizontal in [true, false] {
            let (o0, from, until) = if horizontal { (s.ox, lx + RULER, lx + lw) } else { (s.oy, ly + RULER, ly + lh) };
            let (i0, i1) = (((from - o0) / cm / minor).floor() as i64, ((until - o0) / cm / minor).ceil() as i64);
            for i in i0.max(-10_000)..=i1.min(10_000) {
                let v = i as f32 * minor;
                let at = o0 + v * cm;
                if at < from || at > until {
                    continue;
                }
                let number = i % every == 0;
                let len = if number { 6. } else { 3. };
                if horizontal {
                    o.push(Command::Rect { x: at, y: ly + RULER - 1. - len, w: 1., h: len, color: t.muted });
                } else {
                    o.push(Command::Rect { x: lx + RULER - 1. - len, y: at, w: len, h: 1., color: t.muted });
                }
                if number && v != 0. || number && i == 0 {
                    let shape = f.shape_text(&face, &format!("{v:.decimals$}").replace('.', comma));
                    if horizontal {
                        o.push(Command::Text { x: at + 2., y: ly + 9., size, color: t.muted, shape, rotation: 0. });
                    } else {
                        o.push(Command::Text { x: lx + 9., y: at - 2., size, color: t.muted, shape, rotation: 90. });
                    }
                }
            }
        }
        o.push(Command::Rect { x: lx, y: ly, w: RULER, h: RULER, color: t.bar });
    }
}

/// Pixels of a unit, how many of them there are between numbers and between ticks.
fn scaled_ticks(unit: f32) -> (f32, f32, f32) {
    let step = (-4..7).flat_map(|k| [1., 2., 5.].map(|m| m * 10f32.powi(k))).find(|p| p * unit >= 36.).unwrap_or(1e7);
    (unit, step, [step / 10., step / 5., step / 2.].into_iter().find(|p| p * unit >= 5.).unwrap_or(step))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn three_columns_for_a_leaflet() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.paint();
        for _ in 0..2 {
            b.app.make(order(SnapCmd::Thirds));
        }
        let v = b.app.slides().unwrap();
        let (w, g) = (v.sizes().0, v.guides());
        // Saved in hundredths of a millimetre, or near.
        assert!(g.len() == 2 && g.iter().zip([w / 3., w * 2. / 3.]).all(|(g, at)| g.vertical && (g.at - at).abs() < 0.1), "{g:?}");
        // While one is moved, where it is.
        v.gesture = Gesture::Guide { k: Some(0), vertical: true, at: PT_CM * 9. };
        assert_eq!(v.place_status(), "     X 9 cm");
    }
    /// Just opened, before anything is edited, the rulers measured the paper.
    #[test]
    fn a_drawing_opens_with_its_scale() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        let to = ooxml::drawing_scale::Scale { real: 50, ..Default::default() };
        b.app.with_slides(|v, _| v.editor.as_mut().unwrap().set_scale(to)).unwrap();
        let dir = testdir::TempDir::new("scale");
        let id = b.app.tabs[0].id;
        b.app.save_to(id, dir.join("a.odg"));
        let mut b = Bench::new();
        b.app.open(dir.join("a.odg"));
        b.wait();
        let (v, _) = b.app.slides_view().unwrap();
        assert!(v.editor.is_none() && v.scale().real == 50);
    }
    #[test]
    fn ticks_of_a_drawing_to_scale() {
        // A metre at 1:50 is 2 cm of paper; at 1:1000, one millimetre; and a millimetre at 100:1.
        for (unit, step, minor) in [(75.6, 0.5, 0.1), (3.78, 10., 2.), (378., 0.1, 0.02), (40., 1., 0.2)] {
            let (u, s, m) = scaled_ticks(unit);
            assert!(u == unit && (s / step - 1.).abs() < 1e-3 && (m / minor - 1.).abs() < 1e-3, "{unit}: {s} {m}");
        }
    }

    #[test]
    fn what_is_drawn_or_sized_sticks_to_the_shapes_around() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_geometry(0, "x", "rect", [100., 100., 200., 150.])).unwrap();
        b.paint();
        let drag = |b: &mut Bench, from: (f32, f32), to: (f32, f32)| {
            let s = b.app.slides().unwrap().position;
            let at = |p: (f32, f32)| (s.ox + p.0 * s.k, s.oy + p.1 * s.k);
            let (a, z) = (at(from), at(to));
            b.app.press(a.0, a.1, Mods::default(), 1);
            b.app.move_to(z.0, z.1);
            b.app.release(z.0, z.1);
            b.paint();
            let v = b.app.slides().unwrap();
            v.shape(v.sel[0]).unwrap().bbox
        };
        let near = |a: [f32; 4], z: [f32; 4]| assert!(a.iter().zip(z).all(|(a, z)| (a - z).abs() < 0.1), "{a:?} {z:?}");
        b.app.make(order(SnapCmd::Shapes));
        // The next room of a plan: no crack between them.
        b.app.make(Action::Impress(Op::Drawing(OpD::Herr(5))));
        let r = drag(&mut b, (302., 101.5), (400., 248.5));
        near(r, [300., 100., 100., 150.]);
        // Its lower handle: away, and back to the lower edge of the other one.
        let r = drag(&mut b, (350., 250.), (350., 300.));
        near(r, [300., 100., 100., 200.]);
        let r = drag(&mut b, (350., 300.), (350., 252.));
        near(r, [300., 100., 100., 150.]);
        // Not with it turned off.
        b.app.make(order(SnapCmd::Shapes));
        let r = drag(&mut b, (350., 250.), (350., 252.));
        near(r, [300., 100., 100., 152.]);
    }

    #[test]
    fn guides_grid_and_snapping_in_impress_too() {
        for drawing in [true, false] {
            let mut b = Bench::new();
            if drawing {
                b.app.new_drawing();
            } else {
                b.app.new_presentation();
            }
            b.app.prepare_slides().unwrap();
            let id = b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_geometry(0, "x", "rect", [100., 420., 50., 50.])).unwrap();
            b.paint();
            macro_rules! v {
                () => {
                    b.app.slides().unwrap()
                };
            }
            b.app.make(order(SnapCmd::Add(true)));
            b.app.make(order(SnapCmd::Add(false)));
            b.app.make(order(SnapCmd::Add(true)));
            assert_eq!(v!().guides().len(), 3);
            b.app.make(Action::Undo);
            let (w, h) = v!().sizes();
            assert_eq!(v!().guides(), [Guide { vertical: true, at: w / 2. }, Guide { vertical: false, at: h / 2. }]);
            // A shape sticks to the guide.
            v!().sel = vec![id];
            assert_eq!(v!().snap_objects((w / 2. - 103., 0.)).0, w / 2. - 100.);
            assert_eq!(v!().extra.snaps.marks, [(true, w / 2.)]);
            assert_eq!(v!().snap((w / 2. + 1., 7.)), (w / 2., 7.));
            // The grid, away from the guides.
            b.app.make(order(SnapCmd::Grid));
            assert!((v!().snap((15., 7.)).0 - stroke::GRID).abs() < 0.01);
            b.app.make(order(SnapCmd::Grid));
            // Dragged somewhere else, and out of the page.
            let s = v!().position;
            let y = s.oy + 20. * s.k;
            let x = s.ox + w / 2. * s.k;
            v!().sel.clear();
            for (a, z) in [(x, s.ox + 30. * s.k), (s.ox + 30. * s.k, s.ox - 20.)] {
                b.app.press(a, y, Mods::default(), 1);
                b.app.move_to(z, y);
                b.paint();
                b.app.release(z, y);
                b.paint();
                if z > s.ox {
                    assert!(v!().guides().iter().any(|g| g.vertical && (g.at - 30.).abs() < 1.), "{:?}", v!().guides());
                }
            }
            assert_eq!(v!().guides().len(), 1);
            // From a ruler comes a new one.
            if drawing {
                let c = v!().position.canvas;
                b.app.press(c[0] + 5., c[1] + 200., Mods::default(), 1);
                b.app.move_to(x, c[1] + 200.);
                b.app.release(x, c[1] + 200.);
                assert_eq!(v!().guides().len(), 2);
            }
            b.app.make(order(SnapCmd::Clear));
            assert!(v!().guides().is_empty());
        }
    }
}
