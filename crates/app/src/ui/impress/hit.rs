//! What is under the pointer. A shape is taken by what it draws: its filling, its outline or its text.
//! What shows through it, or past its rounded corners, is still within reach.
use super::mouse::over;
use super::paint::rotate;
use super::*;

/// How far a point is from a segment.
fn to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l > 0. { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0., 1.) } else { 0. };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}
/// Whether an odd number of the sides of a contour are to the right of a point.
fn odd(c: &[(f32, f32)], p: (f32, f32)) -> bool {
    let n = c.len();
    (0..n).filter(|&i| {
        let (a, b) = (c[i], c[(i + 1) % n]);
        (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0
    }).count() % 2 == 1
}
fn near_contour(c: &[(f32, f32)], closed: bool, p: (f32, f32), tol: f32) -> bool {
    let last = closed.then(|| c.last().zip(c.first())).flatten();
    c.windows(2).any(|w| to_segment(p, w[0], w[1]) <= tol) || last.is_some_and(|(a, b)| to_segment(p, *a, *b) <= tol)
}
/// Whether a point is on what an order draws, or as near as `tol`.
fn on(c: &Command, p: (f32, f32), tol: f32) -> bool {
    match c {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } => p.0 >= x - tol && p.0 <= x + w + tol && p.1 >= y - tol && p.1 <= y + h + tol,
        Command::Line { x0, y0, x1, y1, thickness, .. } => to_segment(p, (*x0, *y0), (*x1, *y1)) <= tol + thickness / 2.,
        Command::Polygon { points, .. } => odd(points, p) || near_contour(points, true, p, tol),
        Command::Figure(g) => {
            let out = g.stroke.as_ref().map_or(0., |s| s.thickness / 2.) + tol;
            // Several contours leave holes where they are one inside another.
            g.fill.is_some() && g.contours.iter().filter(|c| odd(&c.0, p)).count() % 2 == 1 || g.contours.iter().any(|c| near_contour(&c.0, c.1, p, out))
        }
        Command::Text { x, y, size, shape, rotation, .. } => {
            // Counter-clockwise, about the start of its baseline.
            let (s, k) = rotation.to_radians().sin_cos();
            let (dx, dy) = (p.0 - x, p.1 - y);
            let (dx, dy) = (dx * k - dy * s, dx * s + dy * k);
            dx >= -tol && dx <= shape.width * size + tol && dy >= -size - tol && dy <= size * 0.3 + tol
        }
        Command::Clip { .. } | Command::EndClip | Command::ScreenOnly(_) => false,
    }
}
/// Whether all of the box of a shape is taken as part of it when there is nothing else there: one with
/// text, an empty placeholder, a chart. Not an outline, nor a group, which are only what is drawn.
fn whole(f: &ShapeView, drawn: &[Command]) -> bool {
    let written = f.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.end > h.begin));
    !f.group && (written || !f.track.is_empty() || !f.cells.is_empty() || drawn.is_empty() || drawn.iter().any(|c| !matches!(c, Command::Figure(_) | Command::Polygon { .. } | Command::Line { .. })))
}

impl SlidesView {
    fn drawn(&self, f: &ShapeView) -> &[Command] {
        self.sheet.as_ref().and_then(|h| h.page.commands.get(f.commands.0..f.commands.1)).unwrap_or(&[])
    }
    fn touches(&self, f: &ShapeView, p: (f32, f32), tol: f32) -> bool {
        // A callout points out of its box.
        let points_out = f.adjust.as_ref().is_some_and(|a| a.0.contains("allout"));
        if f.line || f.framed || !f.track.is_empty() || !f.cells.is_empty() {
            return over(f, p.0, p.1, tol);
        }
        (points_out || over(f, p.0, p.1, tol)) && self.drawn(f).iter().any(|c| on(c, p, tol))
    }
    /// Whether a click on a chosen shape is for its text: on the letters, or anywhere in one that is
    /// only text. Elsewhere the shape stays chosen, for the keys that move it or delete it.
    pub(super) fn on_letters(&self, f: &ShapeView, p: (f32, f32)) -> bool {
        if !self.drawn(f).iter().any(|c| !matches!(c, Command::Text { .. } | Command::Clip { .. } | Command::EndClip | Command::ScreenOnly(_))) {
            return true;
        }
        let Some(t) = &f.text else { return false };
        let p = rotate(p, f, -f.text_rotation());
        let tol = 4. / self.position.k.max(0.01);
        t.checkpoints.iter().filter(|h| h.end > h.begin).any(|h| p.1 >= h.y - tol && p.1 <= h.y + h.h + tol && p.0 >= h.x - tol && p.0 <= h.x + h.shape.width * h.size + tol)
    }
    /// Topmost shape under a point of the slide: the one that draws something there, or else the one
    /// whose box it is in, if it is more than an outline.
    pub(in crate::ui) fn shape_at(&self, sx: f32, sy: f32) -> Option<u32> {
        self.shape_below(sx, sy, None)
    }
    /// The same under the shape `top`, if it is one of them.
    pub(super) fn shape_below(&self, sx: f32, sy: f32, top: Option<u32>) -> Option<u32> {
        let tol = 4. / self.position.k.max(0.01);
        let fs = self.shapes();
        let fs = &fs[..top.and_then(|t| fs.iter().position(|f| f.id == t)).unwrap_or(fs.len())];
        let mut drawn = fs.iter().rev().find(|f| self.touches(f, (sx, sy), tol));
        // Letters pointed at go before a line that only passes near, such as those of a table.
        let one = tol / 4.;
        if drawn.is_some_and(|f| !self.touches(f, (sx, sy), one)) {
            let on_text = |f: &&ShapeView| f.text.is_some() && over(f, sx, sy, one) && self.drawn(f).iter().any(|c| matches!(c, Command::Text { .. }) && on(c, (sx, sy), one));
            drawn = fs.iter().rev().find(on_text).or(drawn);
        }
        drawn.or_else(|| fs.iter().rev().find(|f| over(f, sx, sy, tol) && whole(f, self.drawn(f)))).map(|f| f.id)
    }
}

/// The new box of a turned shape: the drag goes along its own sides, and what is not held stays
/// where it is on the page.
pub(super) fn resized_turned(f: &ShapeView, c: [f32; 4], handle: u8, d: (f32, f32), ratio: bool, centered: bool) -> [f32; 4] {
    let (s, k) = f.rotation.to_radians().sin_cos();
    let [x, y, w, h] = transform::resized(c, handle, (d.0 * k + d.1 * s, d.1 * k - d.0 * s), ratio, centered);
    let was = ShapeView { bbox: c, ..Default::default() };
    let m = rotate((x + w / 2., y + h / 2.), &was, f.rotation);
    [m.0 - w / 2., m.1 - h / 2., w, h]
}
/// Whether a side was taken past the opposite one, across and down.
pub(super) fn crossed(f: &ShapeView, c: [f32; 4], handle: u8, d: (f32, f32), centered: bool) -> (bool, bool) {
    let (s, k) = f.rotation.to_radians().sin_cos();
    let twice = if centered { 2. } else { 1. };
    let d = ((d.0 * k + d.1 * s) * twice, (d.1 * k - d.0 * s) * twice);
    let past = |start: bool, end: bool, d: f32, l: f32| start && d > l || end && d < -l;
    (past(matches!(handle, 0 | 6 | 7), matches!(handle, 2..=4), d.0, c[2]), past(matches!(handle, 0..=2), matches!(handle, 4..=6), d.1, c[3]))
}

impl App {
    /// The text box just drawn, once it is left with nothing written in it.
    pub(super) fn drop_empty_box(&mut self) {
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let Some((_, id, step)) = v.extra.fresh.take().filter(|f| f.0 == i) else { return };
        let body = v.shape(id).and_then(|f| f.text.as_ref()).map(|t| t.body);
        let empty = body.is_some_and(|b| v.editor.as_mut().and_then(|e| e.lines_of(i, b)).is_some_and(|l| l.iter().all(|l| l.is_empty())));
        if empty {
            self.with_slides(|v, _| {
                v.sel.retain(|s| *s != id);
                v.editor.as_mut().ok_or("no se puede editar")?.take_back(i, id, step)
            });
        }
    }
    /// A handle was let go: the shape in its new box, mirrored if it was taken past the other side.
    pub(super) fn size_release(&mut self, id: u32, bbox: [f32; 4], flip: (bool, bool)) {
        self.with_slides(|v, _| {
            let i = v.current;
            let Some(f) = v.shape(id) else { return Ok(()) };
            // Letters are never left upside down.
            let written = f.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.end > h.begin)) || v.drawn(f).iter().any(|c| matches!(c, Command::Text { .. }));
            let (across, down, turn) = (flip.0, flip.1 && !written, f.rotation);
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                e.set_boxes(i, &[(id, bbox)])?;
                for h in [(across, true), (down, false)].into_iter().filter(|x| x.0).map(|x| x.1) {
                    e.flip_shapes(i, &[id], h)?;
                }
                // Along its own sides: its angle stays.
                if across != down && turn != 0. { e.rotate_shapes(i, &[(id, bbox, turn)]) } else { Ok(()) }
            })
        });
    }
}

#[cfg(test)]
#[path = "hit_tests.rs"]
mod tests;
