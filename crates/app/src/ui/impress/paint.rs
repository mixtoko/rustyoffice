//! Drawing of the editing view: thumbnails, slide, selection marks, notes and bar.
use ooxml::light_sort::LightSort as _;
use super::*;
use render::Dash;

const INK: u32 = 0x1A6FD4;
const NOTES_SIZE: f32 = 14.;

impl SlidesView {
    /// Splits the space: thumbnails on the left, the slide and the notes below it.
    fn measure(&mut self, area: Rect) {
        let [x, y, w, h] = area;
        let pw = (w * 0.16).clamp(110., 210.).min(w * 0.45);
        let nh = if self.in_master() {
            super::master::MASTER_BAR_HEIGHT
        } else if self.without_notes {
            0.
        } else {
            (h * 0.2).clamp(54., 170.).min(h * 0.4)
        };
        let (sw, sh) = self.sizes();
        let canvas = [x + pw, y, (w - pw).max(1.), (h - nh).max(1.)];
        let k = ((canvas[2] - 40.) / sw).min((canvas[3] - 36.) / sh).max(0.01);
        let mw = (pw - 40.).max(20.);
        let mh = mw * self.cell_ratio();
        self.position = TextPos {
            panel: [x, y, pw, h],
            canvas,
            notes: [x + pw, y + h - nh, (w - pw).max(1.), nh],
            ox: (canvas[0] + (canvas[2] - sw * k) / 2.).round(),
            oy: (canvas[1] + (canvas[3] - sh * k) / 2.).round(),
            k,
            mini: (mw, mh),
            step: mh + 16.,
        };
        self.place(k);
        self.notes_page_layout();
        self.place_heads();
        let total = self.mini_y(self.num());
        self.scroll_off = self.scroll_off.min((total - h + 10.).max(0.)).max(0.);
    }
    pub fn paint(&mut self, l: &mut Canvas, painter: &mut Painter, f: &mut Fonts, area: Rect, e: f32, t: &Theme) {
        self.ensure(f);
        self.sync_points();
        // Without the panel in view, undoing or moving slides does not scroll it.
        let away = std::mem::replace(&mut self.extra.panel_away, self.extra.mode != Mode::Normal);
        if self.extra.mode == Mode::Sorter {
            return self.paint_mode(l, painter, f, area, e, t);
        }
        if self.extra.mode == Mode::Outline {
            return self.paint_outline(l, painter, f, area, e, t);
        }
        self.measure(area);
        if away && !self.in_master() {
            self.show_thumbnail();
        }
        if self.in_master() {
            self.paint_master_panel(l, painter, f, e, t);
        } else {
            self.paint_panel(l, painter, f, e, t);
        }
        // Zoomed in, the slide stays inside its area.
        let lz = self.position.canvas;
        l.push_clip(lz[0] * e, lz[1] * e, lz[2] * e, lz[3] * e);
        self.paint_notes_page(l, e, t);
        self.paint_slide(l, painter, e);
        if self.extra.tone != tone::Tone::Color {
            l.grey(lz[0] * e, lz[1] * e, lz[2] * e, lz[3] * e);
        }
        let mut o = vec![];
        self.layer(&mut o, t);
        self.badges(&mut o, f, t);
        self.motion_layer(&mut o, t);
        self.media_marks(&mut o);
        self.crop_layer(&mut o);
        self.cells_layer(&mut o, t);
        self.comments_layer(&mut o, f, t);
        self.drawing_layer(&mut o, t);
        self.curve_layer(&mut o, t);
        self.draw_overlays(&mut o, f, t);
        painter.paint(l, &o, e, 0., 0.);
        l.pop_clip();
    }
    fn paint_panel(&mut self, l: &mut Canvas, painter: &mut Painter, f: &mut Fonts, e: f32, t: &Theme) {
        let s = self.position;
        let [x, y, w, h] = s.panel;
        l.rect(x * e, y * e, w * e, h * e, t.bar);
        l.rect((x + w) * e - 1., y * e, 1., h * e, t.line);
        l.push_clip(x * e, y * e, w * e, h * e);
        let (mw, mh) = s.mini;
        let cell = ((mw * e).round() as usize, (mh * e).round() as usize);
        if self.thumbs_width != cell {
            self.thumbnails.clear();
            self.thumbs_width = cell;
        }
        let n = self.num();
        let face = f.find("Carlito", false, false);
        let mut o = vec![];
        let first = self.minis(|i| self.mini_y(i) + s.step <= self.scroll_off);
        for i in first..n {
            let ty = y + self.mini_y(i) - self.scroll_off;
            if ty > y + h {
                break;
            }
            if self.closed(i).is_some() {
                continue;
            }
            let [tx, ty, mw, mh] = page_sizes::within([x + 28., ty, mw, mh], self.size_of(i));
            let (wp, hp) = ((mw * e).round() as usize, (mh * e).round() as usize);
            let show = self.show(i);
            if !self.thumbnails.contains_key(&show) {
                if let Some(p) = self.page(i, f) {
                    self.keep_thumbnail(show, &p, (wp, hp), painter);
                }
            }
            // Round it from the pixels of the picture: placed by itself, it is covered here and there.
            let (b, color) = if i == self.current { (3., t.accent) } else if self.is_picked(i) { (2., t.accent) } else { (1., t.line) };
            let b = (b * e).round().max(1.);
            l.rect((tx * e).round() - b, (ty * e).round() - b, wp as f32 + 2. * b, hp as f32 + 2. * b, color);
            if let Some(m) = self.thumbnails.get(&show) {
                l.dump((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            let hidden = self.hidden(i);
            if hidden {
                l.overlay(tx * e, ty * e, mw * e, mh * e, t.bar, 0.55);
                o.push(Command::Line { x0: tx, y0: ty + mh, x1: tx + mw, y1: ty, thickness: 1., color: t.muted, dash: Dash::Solid });
            }
            let num = f.shape_text(&face, &(i + 1).to_string());
            let color = if self.is_picked(i) { t.accent } else if hidden { t.muted } else { t.text };
            o.push(Command::Text { x: x + 22. - num.width * 13., y: ty + 12., size: 13., color, shape: num, rotation: 0. });
        }
        self.paint_heads(&mut o, f, t);
        if let Gesture::Mini { de, a, moved: true } = self.gesture {
            let ty = y + self.gap_y(a, de) - self.scroll_off - 8.;
            o.push(Command::Rect { x: x + 8., y: ty - 1.5, w: w - 16., h: 3., color: t.accent });
        }
        if let Gesture::Section { a, moved: true, .. } = self.gesture {
            let ty = y + self.mini_top(a) - self.scroll_off - 4.;
            o.push(Command::Rect { x: x + 8., y: ty - 1.5, w: w - 16., h: 3., color: t.accent });
        }
        painter.paint(l, &o, e, 0., 0.);
        l.pop_clip();
        // Thumbnails of versions that no longer exist.
        if self.thumbnails.len() > 2 * n + 64 {
            let alive: std::collections::HashSet<u64> = (0..n).map(|i| self.show(i)).collect();
            self.thumbnails.retain(|v, _| alive.contains(v));
        }
    }
    fn paint_slide(&mut self, l: &mut Canvas, painter: &mut Painter, e: f32) {
        let s = self.position;
        let (sw, sh) = self.sizes();
        let ke = s.k * e;
        let (x0, y0, w, h) = (s.ox * e, s.oy * e, sw * ke, sh * ke);
        l.overlay(x0 + 2. * e, y0 + 3. * e, w, h, 0, 0.2);
        let page_idx = match &self.sheet {
            Some(hj) => Some(hj.page.clone()),
            None => {
                let i = self.current;
                let show = self.show(i);
                (show >= 1).then(|| self.read_cells.get(show as usize - 1).cloned()).flatten()
            }
        };
        let Some(page_idx) = page_idx else {
            l.rect(x0, y0, w, h, 0xFFFFFF);
            return;
        };
        let d = match self.gesture {
            Gesture::Move { d, .. } if d != (0., 0.) => d,
            _ => (0., 0.),
        };
        self.paint_beside(l, painter, &page_idx, d, (ke, x0, y0));
        l.push_clip(x0, y0, w, h);
        l.rect(x0, y0, w, h, 0xFFFFFF);
        let mut moved: Vec<(usize, usize)> = if d != (0., 0.) { self.shapes().iter().filter(|f| self.sel.contains(&f.id)).map(|f| f.commands).collect() } else { vec![] };
        moved.light_sort();
        let cmds = &page_idx.commands;
        let group = self.group_range().filter(|g| g.0 <= g.1 && g.1 <= cmds.len());
        let mut prompts = self.prompts(&page_idx, !moved.is_empty());
        let marks = if moved.is_empty() { self.underline(&page_idx, ke / e) } else { vec![] };
        if !self.paint_dragging(l, painter, &page_idx, &moved, &prompts, d, (ke, x0, y0), group) {
            let mut a = 0;
            let mut cmds = &cmds[..];
            if let Some(g) = group {
                group_edit::surroundings(l, painter, cmds, g, (sw, sh), (ke, x0, y0));
                (a, cmds) = (g.0, &cmds[..g.1]);
            }
            // The red lines go with their text, and the prompts with their placeholder: under what covers them.
            prompts.still.extend(marks.into_iter().filter(|m| m.0 > a && m.0 <= cmds.len()));
            // What is being moved, in its place in the stack and offset.
            for s in prompts::stretches(cmds, a, &moved, &prompts.still, &prompts.moving) {
                let d = if s.moves { d } else { (0., 0.) };
                s.with(|c| self.paint_toned(l, painter, c, (ke, x0 + d.0 * ke, y0 + d.1 * ke)));
            }
        }
        l.pop_clip();
    }
    /// What sticks out of the slide, or was left beside it, before the slide covers its part.
    fn paint_beside(&self, l: &mut Canvas, painter: &mut Painter, page: &Page, d: (f32, f32), (ke, x0, y0): (f32, f32, f32)) {
        // While a group is being edited the rest is shown faded, and only on the slide.
        if self.group_range().is_some() {
            return;
        }
        let (sw, sh) = self.sizes();
        for fv in self.shapes() {
            let d = if d != (0., 0.) && self.sel.contains(&fv.id) { d } else { (0., 0.) };
            let [x, y, w, h] = fv.bbox;
            let out = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().any(|p| {
                let p = if fv.rotation != 0. { rotate(*p, fv, fv.rotation) } else { *p };
                let (x, y) = (p.0 + d.0, p.1 + d.1);
                x < 0. || y < 0. || x > sw || y > sh
            });
            if let Some(cmds) = page.commands.get(fv.commands.0..fv.commands.1).filter(|_| out) {
                self.paint_toned(l, painter, cmds, (ke, x0 + d.0 * ke, y0 + d.1 * ke));
            }
        }
    }
    /// From the slide to the screen, with the shape's rotation.
    pub(in crate::ui) fn to_screen(&self, fv: Option<&ShapeView>, p: (f32, f32)) -> (f32, f32) {
        let p = match fv.filter(|f| f.rotation != 0.) {
            Some(f) => rotate(p, f, f.rotation),
            None => p,
        };
        (self.position.ox + p.0 * self.position.k, self.position.oy + p.1 * self.position.k)
    }
    /// Marks on the slide: the selection, its handles, the cursor and the text selection.
    fn layer(&self, o: &mut Vec<Command>, t: &Theme) {
        let s = self.position;
        let d = match self.gesture {
            Gesture::Move { d, .. } => d,
            _ => (0., 0.),
        };
        let line = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), color: u32, p: Dash| o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.2, color, dash: p });
        let mut chosen = self.sel.clone();
        chosen.light_sort();
        for fv in self.shapes() {
            let type_text = self.text.as_ref().is_some_and(|x| x.shape == fv.id);
            if chosen.binary_search(&fv.id).is_err() && !type_text || self.editing_points() {
                continue;
            }
            if fv.line && !type_text {
                // A line is taken by its ends.
                if fv.lock.any() {
                    protect::marks(o, &self.screen_endpoints(fv), t);
                    continue;
                }
                for (px, py) in self.screen_endpoints(fv) {
                    let (px, py) = (px + d.0 * s.k, py + d.1 * s.k);
                    o.push(Command::Rect { x: px - 4., y: py - 4., w: 8., h: 8., color: t.accent });
                    o.push(Command::Rect { x: px - 3., y: py - 3., w: 6., h: 6., color: 0xFFFFFF });
                }
                continue;
            }
            if fv.line {
                continue;
            }
            let [x, y, w, h] = fv.bbox;
            let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|p| self.to_screen(Some(fv), (p.0 + d.0, p.1 + d.1))).collect();
            let master = if type_text { Dash::Dashed } else { Dash::Solid };
            for k in 0..4 {
                line(o, c[k], c[(k + 1) % 4], t.accent, master);
            }
            if self.extra.crop == Some(fv.id) {
                continue;
            }
            if fv.lock.size && !type_text {
                if self.sel.len() == 1 {
                    protect::marks(o, &self.handles(fv), t);
                }
            } else if !type_text && self.gesture == Gesture::Nothing || matches!(self.gesture, Gesture::Move { .. }) && !type_text {
                for (px, py) in self.handles(fv).into_iter().filter(|_| self.sel.len() == 1) {
                    let (px, py) = (px + d.0 * s.k, py + d.1 * s.k);
                    o.push(Command::Rect { x: px - 4., y: py - 4., w: 8., h: 8., color: t.accent });
                    o.push(Command::Rect { x: px - 3., y: py - 3., w: 6., h: 6., color: 0xFFFFFF });
                }
                if let Some((gx, gy)) = self.rotation_handle(fv).filter(|_| self.sel.len() == 1) {
                    let (gx, gy) = (gx + d.0 * s.k, gy + d.1 * s.k);
                    let (ax, ay) = self.handles(fv)[1];
                    line(o, (ax + d.0 * s.k, ay + d.1 * s.k), (gx, gy), t.accent, Dash::Solid);
                    o.push(Command::Polygon { points: circle(gx, gy, 5.), color: t.accent });
                    o.push(Command::Polygon { points: circle(gx, gy, 3.5), color: 0xFFFFFF });
                }
            }
            if type_text {
                self.text_marks(o, fv);
            }
        }
        match self.gesture {
            Gesture::Size { bbox, id, .. } => {
                let now = ShapeView { bbox, rotation: self.shape(id).map_or(0., |f| f.rotation), ..Default::default() };
                let [x, y, w, h] = bbox;
                let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|p| self.to_screen(Some(&now), *p)).collect();
                for k in 0..4 {
                    line(o, c[k], c[(k + 1) % 4], t.accent, Dash::Dashed);
                }
            }
            Gesture::Rotate { id, g, .. } => {
                if let Some(fv) = self.shape(id) {
                    let [x, y, w, h] = fv.bbox;
                    let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|p| rotate(*p, fv, g)).map(|p| (s.ox + p.0 * s.k, s.oy + p.1 * s.k)).collect();
                    for k in 0..4 {
                        line(o, c[k], c[(k + 1) % 4], t.accent, Dash::Dashed);
                    }
                }
            }
            Gesture::Frame { from, until } => {
                let (a, b) = (self.to_screen(None, from), self.to_screen(None, until));
                let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                o.push(Command::Overlay { x, y, w, h, color: t.accent, alpha: 0.12 });
                o.extend(render::frame(x, y, w, h, 1., t.accent));
            }
            _ => {}
        }
        self.table_line_mark(o, t);
        self.warp_marks(o);
        self.together_marks(o, d, t);
        self.slant_marks(o, t);
    }
    /// Where the text chosen is on the screen, or the cursor if there is none.
    pub(in crate::ui) fn chosen_text_box(&self) -> Option<Rect> {
        let (t, tv) = (self.text.as_ref()?, self.current_text_view()?);
        let (a, b) = t.range();
        let mut v = text_moves::marks(tv, a, b);
        if v.is_empty() {
            let (x, y, h) = text_moves::cursor_pos(tv, t.cur)?;
            v = vec![[x, y, 1., h]];
        }
        let fv = self.shape(t.shape)?;
        let points: Vec<(f32, f32)> = v.iter().flat_map(|[x, y, w, h]| [(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)]).map(|p| self.to_screen(None, rotate(p, fv, fv.text_rotation()))).collect();
        let (mut r, mut s) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for p in points {
            (r, s) = ((r.0.min(p.0), r.1.min(p.1)), (s.0.max(p.0), s.1.max(p.1)));
        }
        Some([r.0, r.1, s.0 - r.0, s.1 - r.1])
    }
    pub(super) fn text_marks(&self, o: &mut Vec<Command>, fv: &ShapeView) {
        let (Some(t), Some(tv)) = (&self.text, self.current_text_view()) else { return };
        let k = self.position.k;
        let (a, b) = t.range();
        if fv.text_rotation() == 0. {
            for [x, y, w, h] in text_moves::marks(tv, a, b) {
                let p = self.to_screen(None, (x, y));
                // Over white that is the blue alone, and over a shape of that blue it is still seen.
                for (color, alpha) in [(0xFFFFFF, 0.25), (INK, 0.3)] {
                    o.push(Command::Overlay { x: p.0, y: p.1, w: w * k, h: h * k, color, alpha });
                }
            }
        }
        // The box of the search, for example, has the only cursor while the keys are for it.
        if let Some((x, y, h)) = text_moves::cursor_pos(tv, t.cur).filter(|_| !self.extra.elsewhere) {
            let on = |p| self.to_screen(None, rotate(p, fv, fv.text_rotation()));
            let (a, b) = (on((x, y)), on((x, y + h)));
            // Edged in white: shapes are filled with that same blue when they are drawn.
            for (thickness, color) in [(3.6, 0xFFFFFF), (1.6, INK)] {
                o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color, dash: Dash::Solid });
            }
        }
    }
    /// Handle to turn a shape, above its top side. Tables do not turn.
    pub(in crate::ui) fn rotation_handle(&self, fv: &ShapeView) -> Option<(f32, f32)> {
        if !fv.cells.is_empty() || fv.line || fv.lock.any() || self.text.is_some() {
            return None;
        }
        let [x, y, w, _] = fv.bbox;
        Some(self.to_screen(Some(fv), (x + w / 2., y - 22. / self.position.k.max(0.01))))
    }
    /// Order of the effects of each animated shape, as Impress shows them while editing.
    fn badges(&mut self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        if self.editor.is_none() {
            return;
        }
        let mut effects = self.visible_effects().to_vec();
        // Read left to right; the paragraphs that come in with the same click share the number.
        effects.dedup();
        effects.reverse();
        if effects.is_empty() {
            return;
        }
        let face = f.find("Carlito", false, false);
        let mut placed: Vec<(u32, f32)> = vec![];
        for (id, click, output) in effects {
            let Some(fv) = self.shape(id) else { continue };
            let (x, y) = self.to_screen(None, (fv.bbox[0], fv.bbox[1]));
            let dx = placed.iter().filter(|p| p.0 == id).map(|p| p.1).sum::<f32>();
            let shape = f.shape_text(&face, &(click + 1).to_string());
            let w = shape.width * 11. + 8.;
            let (bx, by) = (x - w - 3. - dx, y);
            o.push(Command::Rect { x: bx, y: by, w, h: 15., color: if output { 0xC0504D } else { t.accent } });
            o.push(Command::Text { x: bx + 4., y: by + 11.5, size: 11., color: 0xFFFFFF, shape, rotation: 0. });
            placed.push((id, w + 2.));
        }
    }
    /// Handles of a shape, on screen: corners and sides in clockwise order.
    pub(in crate::ui) fn handles(&self, fv: &ShapeView) -> [(f32, f32); 8] {
        let [x, y, w, h] = fv.bbox;
        let p = [(x, y), (x + w / 2., y), (x + w, y), (x + w, y + h / 2.), (x + w, y + h), (x + w / 2., y + h), (x, y + h), (x, y + h / 2.)];
        p.map(|q| self.to_screen(Some(fv), q))
    }
}

/// A small circle as a polygon.
pub(super) fn circle(x: f32, y: f32, r: f32) -> Vec<(f32, f32)> {
    (0..16).map(|k| (k as f32 * std::f32::consts::TAU / 16.).sin_cos()).map(|(s, c)| (x + r * c, y + r * s)).collect()
}
/// Rotates a point around the centre of the shape.
pub(in crate::ui) fn rotate(p: (f32, f32), f: &ShapeView, degrees: f32) -> (f32, f32) {
    let [x, y, w, h] = f.bbox;
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let (s, c) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p.0 - cx, p.1 - cy);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}
/// Where the notes' text goes, the same typing in them or not.
fn notes_box(n: Rect, face: &Arc<render::Face>, size: f32) -> Rect {
    let step = face.height() * size;
    [n[0] + 12., n[1] + 8., (n[2] - 24.).max(step), (n[3] - 14.).max(step)]
}
pub(super) fn notes_byte_at(v: &mut SlidesView, n: Rect, x: f32, y: f32, f: &mut Fonts) -> usize {
    let (font, size) = v.notes_type(NOTES_SIZE);
    let face = f.find(&font, false, false);
    let c = notes_box(n, &face, size);
    let r = v.notes_laid_out(c[2], &font, size, f);
    let down = v.notes_down(r.len(), r.step, c[3], None);
    r.byte_at(x - c[0], y - c[1] - 1. + down)
}

impl App {
    /// Speaker notes below the slide.
    pub(in crate::ui) fn paint_over_slides(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(v) = self.slides() else { return };
        if v.in_master() {
            return self.master_bar(o, t);
        }
        let n = v.position.notes;
        self.paint_holder_icons(o, t);
        let Some(v) = self.slides().filter(|_| n[3] >= 10.) else { return };
        let i = v.current;
        v.sync_notes();
        let field = v.notes_field.clone();
        let text = v.notes_of(i);
        o.push(Command::Rect { x: n[0], y: n[1], w: n[2], h: n[3], color: t.field });
        o.push(Command::Rect { x: n[0], y: n[1], w: n[2], h: 1., color: t.line });
        let (font, size) = v.notes_type(NOTES_SIZE);
        let face = self.fonts.find(&font, false, false);
        let c = notes_box(n, &face, size);
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        o.extend(v.notes_page_edges(&mut self.fonts, t));
        let rich = v.notes_laid_out(c[2], &font, size, &mut self.fonts);
        let caret = field.as_ref().map(|k| (k, wrap::row_of(&rich.starts(), k.cur)));
        let down = v.notes_down(rich.len(), rich.step, c[3], caret);
        match field {
            Some(k) => {
                o.extend(render::frame(n[0] + 2., n[1] + 2., n[2] - 4., n[3] - 4., 1.5, t.accent));
                let e = self.paint_rich_field(o, &k, c, &rich, down, size, t.text, t);
                self.underline_field(o, &k.text, &e, Some(k.cur), Some(i));
                self.drawn_fields.push((FieldId::Notes, e));
                self.areas.push((n, Action::TextField(FieldId::Notes)));
            }
            None => {
                if text.is_empty() {
                    self.label(o, "Haga clic para añadir notas", c[0], c[1] + c[3].min(face.height() * size) / 2., size, t.muted, false);
                } else {
                    let (step, y0) = (rich.step, c[1] + 1. - down);
                    o.push(Command::Clip { x: n[0], y: n[1] + 1., w: n[2], h: n[3] - 1. });
                    rich.paint(o, c[0], y0, t.text, (down / step) as usize..(((n[3] + down) / step).ceil() as usize + 1).min(rich.len()));
                    let e = bar::DrawnField { bbox: [c[0], n[1] + 1., n[2], n[3] - 1.], dx: 0., y0, step, size: size, face: face.clone(), wrap: rich.starts(), rich: Some(rich) };
                    self.underline_field(o, &text, &e, None, Some(i));
                    o.push(Command::EndClip);
                }
                self.areas.push((n, Action::Impress(Op::Notes)));
            }
        }
    }
    /// Format bar of presentations.
    pub(in crate::ui) fn slides_bar(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        use bar::Icon;
        let y = TAB_HEIGHT + BAR_HEIGHT;
        let height = bar::FORMAT_BAR_HEIGHT;
        o.push(Command::Rect { x: 0., y, w: aw, h: height, color: t.bar });
        o.push(Command::Rect { x: 0., y: y + height - 1. / self.e, w: aw, h: 1. / self.e, color: t.line });
        let brush = self.brush.is_some();
        let Some(v) = self.slides() else { return };
        let e = v.appearance();
        let m = y + height / 2.;
        enum B {
            I(Icon, bool, Action),
            T(&'static str, bool, Action),
            L(String, f32, Action),
            /// The last colour, and an arrow for another: the filling or that of the letters.
            C(bool),
            Separator,
        }
        use B::*;
        let p = Action::Impress;
        let size = if e.size > 0. { crate::regional::decimal(format!("{}", (e.size * 10.).round() / 10.)) } else { String::new() };
        let b = vec![
            I(Icon::Undo, false, Action::Undo),
            I(Icon::Redo, false, Action::Redo),
            I(Icon::Brush, brush, Action::Letters(letters::Op::Brush)),
            Separator,
            L("Nueva".into(), 66., p(Op::NewSlideMenu)),
            Separator,
            L(e.font.clone(), 112., Action::FontsMenu),
            T("−", false, Action::Size(-1)),
            L(size, 44., Action::MenuSize),
            T("+", false, Action::Size(1)),
            Separator,
            T("N", e.bold, Action::Bold),
            T("K", e.italic, Action::Italic),
            T("S", e.underline, Action::Underline),
            C(false),
            C(true),
            T("x²", e.position != 0, Action::Letters(letters::Op::Menu)),
            L("Contorno".into(), 86., p(Op::OutlineMenu)),
            Separator,
            I(Icon::Left, e.align == 0, Action::HAlign(0)),
            I(Icon::Center, e.align == 1, Action::HAlign(1)),
            I(Icon::Right, e.align == 2, Action::HAlign(2)),
            I(Icon::Justify, e.align == 3, Action::HAlign(3)),
        ];
        let mut b = b;
        b.extend(super::super::writer_layout::direction::buttons(e.rtl).map(|(s, on, a)| T(s, on, a)));
        b.extend([
            Separator,
            I(Icon::Bullets, e.list == 1, Action::ListText(false)),
            I(Icon::Numbers, e.list == 2, Action::ListText(true)),
            I(Icon::Indent(false), false, Action::Indent(-1)),
            I(Icon::Indent(true), false, Action::Indent(1)),
            L("Lista".into(), 60., p(Op::Extra(super::OpX::Obj(super::OpO::ListMenu)))),
            Separator,
            L("Organizar".into(), 90., p(Op::ArrangeMenu)),
            L("Diseño".into(), 72., p(Op::LayoutMenu)),
            L("Animación".into(), 94., p(Op::AnimationMenu)),
            L("Transición".into(), 94., p(Op::TransitionMenu)),
        ]);
        for b in &mut b {
            if let L(s, w, a) = b {
                if !bar::is_document_cmd(Some(*a)) {
                    *w = w.max(self.width(s, SIZE, false) + 26.);
                }
            }
        }
        let v = b;
        let widths: Vec<f32> = v
            .iter()
            .map(|b| match b {
                I(..) => 29.,
                C(_) => picker::COLOR_BUTTON,
                T(s, _, a) => (self.width(super::super::bar::format_letter(s, *a), SIZE, false) + 14.).max(26.) + 1.,
                L(_, w, _) => w + 2.,
                Separator => 7.,
            })
            .collect();
        let what: Vec<Option<(Action, bool)>> = v
            .iter()
            .map(|b| match b {
                I(_, on, a) | T(_, on, a) => Some((*a, *on)),
                L(_, _, a) => Some((*a, false)),
                C(fill) => Some((Action::MenuColor(*fill), false)),
                Separator => None,
            })
            .collect();
        let mut x = 6.;
        let mut v: Vec<Option<B>> = v.into_iter().map(Some).collect();
        for s in self.fit_bar(crate::ui::shared::buttons::Bar::Slides, &widths, &what, aw) {
            let Some(b) = self.paint_slot(o, &mut x, s, t).and_then(|i| v[i].take()) else { continue };
            let (c, a) = match b {
                Separator => {
                    o.push(Command::Rect { x: x + 3., y: y + 8., w: 1. / self.e, h: height - 16., color: t.line });
                    x += 7.;
                    continue;
                }
                C(fill) => {
                    self.color_button(o, x, fill, t);
                    x += picker::COLOR_BUTTON;
                    continue;
                }
                I(i, active, a) => {
                    let c = self.checkbox(o, x, 28., active, a, t);
                    let gray = a == Action::Undo && !e.can.0 || a == Action::Redo && !e.can.1;
                    self.icon(o, i, c[0] + 14., m, if gray { t.line } else { t.text }, t);
                    x += 29.;
                    (c, a)
                }
                T(s, active, a) => {
                    let s = super::super::bar::format_letter(s, a);
                    let w = (self.width(s, SIZE, false) + 14.).max(26.);
                    let c = self.checkbox(o, x, w, active, a, t);
                    if matches!(a, Action::Bold | Action::Italic) {
                        let face = self.fonts.find("Carlito", a == Action::Bold, a == Action::Italic);
                        let shape = self.fonts.shape_text(&face, s);
                        o.push(Command::Text { x: c[0] + (w - shape.width * 15.) / 2., y: m + 5., size: 15., color: t.text, shape, rotation: 0. });
                    } else {
                        self.label(o, s, c[0] + w / 2., m, 15., t.text, true);
                        if a == Action::Underline {
                            o.push(Command::Line { x0: c[0] + w / 2. - 5., y0: m + 8., x1: c[0] + w / 2. + 5., y1: m + 8., thickness: 1.3, color: t.text, dash: Dash::Solid });
                        }
                    }
                    x += w + 1.;
                    (c, a)
                }
                L(s, w, a) => {
                    let c = self.checkbox(o, x, w, false, a, t);
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1. / self.e, t.line));
                    if super::super::bar::is_document_cmd(Some(a)) {
                        self.raw_clipped(o, &s, x + 6., m, w - 20., SIZE, t.text);
                    } else {
                        self.clipped(o, &s, x + 6., m, w - 20., SIZE, t.text);
                    }
                    let fx = x + w - 9.;
                    for (a0, b0) in [((fx - 3., m - 1.5), (fx, m + 1.5)), ((fx, m + 1.5), (fx + 3., m - 1.5))] {
                        o.push(Command::Line { x0: a0.0, y0: a0.1, x1: b0.0, y1: b0.1, thickness: 1.3, color: t.muted, dash: Dash::Solid });
                    }
                    x += w + 2.;
                    (c, a)
                }
            };
            if let Action::Impress(op) = a {
                if inside(c, self.mouse.0, self.mouse.1) {
                    self.help = Some((op_help(op), c[0], c[1] + c[3]));
                }
            }
        }
        self.more_buttons(o, x, m, t);
    }
}

/// What `slides_bar` has, in its order: a test says if they differ.
pub(super) fn bar_buttons() -> Vec<Option<Action>> {
    let p = Action::Impress;
    let direction = |left| Action::WriterLayout(crate::ui::writer_layout::Am::Direction(left));
    let groups: [&[Action]; 7] = [
        &[Action::Undo, Action::Redo, Action::Letters(letters::Op::Brush)],
        &[p(Op::NewSlideMenu)],
        &[Action::FontsMenu, Action::Size(-1), Action::MenuSize, Action::Size(1)],
        &[Action::Bold, Action::Italic, Action::Underline, Action::MenuColor(false), Action::MenuColor(true), Action::Letters(letters::Op::Menu), p(Op::OutlineMenu)],
        &[Action::HAlign(0), Action::HAlign(1), Action::HAlign(2), Action::HAlign(3), direction(false), direction(true)],
        &[Action::ListText(false), Action::ListText(true), Action::Indent(-1), Action::Indent(1), p(Op::Extra(super::OpX::Obj(super::OpO::ListMenu)))],
        &[p(Op::ArrangeMenu), p(Op::LayoutMenu), p(Op::AnimationMenu), p(Op::TransitionMenu)],
    ];
    groups.map(|g| g.iter().copied().map(Some).collect::<Vec<_>>()).join(&None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn what_is_beside_the_page_is_seen() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.paint();
        let (w, h) = (1180usize, 800usize);
        let at = |b: &mut Bench, p: (f32, f32)| {
            let mut px = vec![0u32; w * h];
            b.app.paint(&mut px, w, h, 1.);
            let (x, y) = b.app.slides().unwrap().to_screen(None, p);
            px[y as usize * w + x as usize] & 0xFFFFFF
        };
        let empty = at(&mut b, (-6., 100.));
        b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_geometry(0, "x", "rect", [-60., 60., 90., 80.]).map(|_| ()));
        b.app.slides().unwrap().sel.clear();
        let (out, inside) = (at(&mut b, (-6., 100.)), at(&mut b, (10., 100.)));
        assert_ne!(out, empty);
        assert_eq!(out, inside);
        // And goes along when it is moved.
        let v = b.app.slides().unwrap();
        v.sel = vec![v.shapes()[0].id];
        v.gesture = Gesture::Move { from: (0., 0.), d: (300., 0.), shift: false, write: None };
        assert_eq!(at(&mut b, (-6., 100.)), empty);
    }
}
