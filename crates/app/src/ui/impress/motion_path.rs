//! Motion paths drawn by hand over the slide.
use super::*;

impl App {
    /// The next line drawn is the path of the shape picked, or of an effect it already has.
    pub(super) fn draw_path(&mut self, effect: Option<(u32, usize)>) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(id) = effect.map(|e| e.0).or_else(|| self.affected().first().copied()) else { return self.notify("Elige una forma para animarla") };
        let Some(v) = self.slides() else { return };
        v.leave_text();
        v.extra.path = Some((id, effect.map(|e| e.1)));
        v.gesture = Gesture::Nothing;
        self.notify("Dibuja la trayectoria con el ratón (Esc para dejarlo)");
    }
    /// The line is drawn: `points` in the slide's points.
    pub(super) fn finish_path(&mut self, points: &[(f32, f32)]) {
        let Some(v) = self.slides() else { return };
        let Some((id, effect)) = v.extra.path.take() else { return };
        let (w, h) = v.sizes();
        let points: Vec<(f32, f32)> = stroke::simplify(points, 0.8 / v.position.k.max(0.01)).iter().map(|p| (p.0 / w.max(1.), p.1 / h.max(1.))).collect();
        self.with_slides(|v, _| {
            let i = v.current;
            v.sel = vec![id];
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            match effect {
                Some(k) => e.set_drawn_path(i, k, &points),
                None => e.add_drawn_path(i, id, &points),
            }
        });
    }
}
impl SlidesView {
    /// Where what is picked goes with its motion paths: a dot where each one starts, an arrow
    /// where it ends.
    pub(super) fn motion_layer(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if self.editor.is_none() || self.text.is_some() || self.sel.is_empty() || !matches!(self.gesture, Gesture::Nothing) {
            return;
        }
        let sel = self.sel.clone();
        if !self.visible_effects().iter().any(|e| sel.contains(&e.0)) {
            return;
        }
        let (i, show) = (self.current, self.show(self.current));
        if self.extra.motions.as_ref().is_none_or(|x| x.0 != i || x.1 != show) {
            let v = self.editor.as_mut().map(|e| e.motions(i)).unwrap_or_default();
            self.extra.motions = Some((i, show, v));
        }
        let ((w, h), s) = (self.sizes(), self.position);
        for (id, path) in self.extra.motions.iter().flat_map(|x| &x.2).filter(|m| sel.contains(&m.0)) {
            let Some([bx, by, bw, bh]) = self.shape(*id).map(|f| f.bbox) else { continue };
            let at = |p: &(f32, f32)| (s.ox + (bx + bw / 2. + p.0 * w) * s.k, s.oy + (by + bh / 2. + p.1 * h) * s.k);
            let v: Vec<(f32, f32)> = path.points.iter().map(at).collect();
            for w in v.windows(2) {
                o.push(Command::Line { x0: w[0].0, y0: w[0].1, x1: w[1].0, y1: w[1].1, thickness: 1.5, color: t.accent, dash: render::Dash::Solid });
            }
            let (Some(a), Some(b)) = (v.first(), v.last()) else { continue };
            o.push(Command::Polygon { points: paint::circle(a.0, a.1, 4.), color: t.accent });
            // Which way it goes at its end, from far enough not to be the shake of a hand.
            let Some(p) = v.iter().rev().find(|p| (p.0 - b.0).hypot(p.1 - b.1) > 5.) else { continue };
            let l = (b.0 - p.0).hypot(b.1 - p.1);
            let (x, y) = ((b.0 - p.0) / l, (b.1 - p.1) / l);
            o.push(Command::Polygon { points: vec![*b, (b.0 - 10. * x - 5. * y, b.1 - 10. * y + 5. * x), (b.0 - 10. * x + 5. * y, b.1 - 10. * y - 5. * x)], color: t.accent });
        }
    }
    /// The path while it is being drawn.
    pub(super) fn path_layer(&self, o: &mut Vec<Command>, t: &Theme) {
        let (Some(_), Gesture::Freehand { points }) = (self.extra.path, &self.gesture) else { return };
        let s = self.position;
        for w in points.windows(2) {
            o.push(Command::Line { x0: s.ox + w[0].0 * s.k, y0: s.oy + w[0].1 * s.k, x1: s.ox + w[1].0 * s.k, y1: s.oy + w[1].1 * s.k, thickness: 1.5, color: t.accent, dash: render::Dash::Solid });
        }
    }
}
