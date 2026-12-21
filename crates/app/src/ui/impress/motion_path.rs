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
    /// The path while it is being drawn.
    pub(super) fn path_layer(&self, o: &mut Vec<Command>, t: &Theme) {
        let (Some(_), Gesture::Freehand { points }) = (self.extra.path, &self.gesture) else { return };
        let s = self.position;
        for w in points.windows(2) {
            o.push(Command::Line { x0: s.ox + w[0].0 * s.k, y0: s.oy + w[0].1 * s.k, x1: s.ox + w[1].0 * s.k, y1: s.oy + w[1].1 * s.k, thickness: 1.5, color: t.accent, dash: render::Dash::Solid });
        }
    }
}
