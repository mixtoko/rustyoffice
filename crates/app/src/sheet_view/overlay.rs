//! What is drawn over the cells without being part of the workbook: the page break view, with its
//! lines to drag, and the arrows of the formula tracer.
use super::*;

/// How a sheet is cut into pages: each printed area with its rows and columns, and the scale.
pub(super) struct PageLayout {
    pub areas: Vec<(Range, Vec<(u32, u32)>, Vec<(u32, u32)>)>,
    pub scale: f32,
}

/// An arrow of the tracer.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrow {
    pub from: Range,
    pub to: (u32, u32),
    /// Sheet the precedents are in, when it is another one: only a sign is drawn by the cell.
    pub outside: bool,
    pub error: bool,
}

#[derive(Default)]
pub struct Overlay {
    /// The page break view is on.
    pub breaks: bool,
    /// Computed once for each version of the sheet.
    layout: Option<Option<PageLayout>>,
    /// Break line being dragged: rows or columns, where it was and where it is now.
    pub dragged: Option<(bool, u32, u32)>,
    /// Arrows by sheet.
    pub arrows: Vec<(usize, Arrow)>,
    /// Those of the sheet in view, if it is seen by pages, and whether it has changed since.
    pub(super) pages: Option<Arc<page_view::Pages>>,
    pub(super) stale: bool,
    /// The name of the file, for the headers and footers.
    pub file: String,
}
impl Overlay {
    /// The sheet has changed or is another one.
    pub fn invalidate(&mut self) {
        self.layout = None;
        self.dragged = None;
        self.stale = true;
    }
}

const MANUAL: u32 = 0x1F5FD0;
const TRACE: u32 = 0x1F5FD0;
const TRACE_ERROR: u32 = 0xD03020;

impl SheetView {
    /// The workbook is now in a file that measures its columns, or in one that counts digits: its pages change.
    pub fn saved_as(&mut self, measured: bool) {
        if self.workbook.measured != measured {
            self.workbook.measured = measured;
            self.overlay.invalidate();
        }
    }
    pub fn show_breaks(&mut self, on: bool) {
        if on {
            self.set_paged(false);
        }
        self.overlay.breaks = on;
        self.overlay.invalidate();
    }
    fn overlay_layout(&mut self, h: &Arc<Sheet>, f: &mut Fonts) {
        if self.overlay.breaks && self.overlay.layout.is_none() {
            let wider = self.on_print(f);
            let mut h = h.clone();
            if h.print.without != [false; 4] {
                Arc::make_mut(&mut h).on_paper();
            }
            self.overlay.layout = Some(self.page_layout(&h, None, wider, f));
        }
    }
    /// The columns of each page across, as its lines are drawn on the sheet.
    #[cfg(test)]
    pub(super) fn breaks_seen(&mut self, h: &Arc<Sheet>, f: &mut Fonts) -> Vec<(u32, u32)> {
        self.overlay_layout(h, f);
        self.overlay.layout.as_ref().unwrap().as_ref().unwrap().areas[0].2.clone()
    }
    /// The page break line under the mouse: rows or columns, and the row or column after it.
    pub fn break_at(&self, x: f32, y: f32) -> Option<(bool, u32)> {
        let l = self.overlay.layout.as_ref().filter(|_| self.overlay.breaks)?.as_ref()?;
        if !inside(self.body(), x, y) {
            return None;
        }
        for d in [-4f32, 4.] {
            for rows in [true, false] {
                let p = if rows { self.place(x, y + d) } else { self.place(x + d, y) };
                let Some((Some(f), Some(c))) = p else { continue };
                // The line is at the start of the next one, or at the start of this one.
                for i in if rows { [f, f + 1] } else { [c, c + 1] } {
                    let hit = l.areas.iter().any(|(r, fs, cs)| {
                        let within = if rows { c >= r.c0 && c <= r.c1 } else { f >= r.f0 && f <= r.f1 };
                        within && (if rows { fs } else { cs }).binary_search_by_key(&i, |x| x.0).is_ok_and(|k| k > 0)
                    });
                    if !hit {
                        continue;
                    }
                    let b = self.bbox_in(if rows { Range { f0: i, c0: 0, f1: i, c1: 0 } } else { Range { f0: 0, c0: i, f1: 0, c1: i } }, self.pane_at(x, y));
                    if (if rows { b[1] - y } else { b[0] - x }).abs() <= 4. {
                        return Some((rows, i));
                    }
                }
            }
        }
        None
    }
    /// Moves the dragged line to the edge nearest to the mouse; over the headers it is taken away.
    pub fn drag_break(&mut self, x: f32, y: f32) {
        let Some((rows, from, _)) = self.overlay.dragged else { return };
        let to = (|| {
            let (f, c) = self.place(x, y)?;
            let i = if rows { f? } else { c? };
            let b = self.bbox_in(if rows { Range { f0: i, c0: 0, f1: i, c1: 0 } } else { Range { f0: 0, c0: i, f1: 0, c1: i } }, self.pane_at(x, y));
            Some(i + if rows { y > b[1] + b[3] / 2. } else { x > b[0] + b[2] / 2. } as u32)
        })();
        self.overlay.dragged = Some((rows, from, to.unwrap_or(0)));
    }
    /// The number of each page, large and faint, under the texts.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_under(&mut self, h: &Arc<Sheet>, vis: &Range, xd: &dyn Fn(f64) -> f32, yd: &dyn Fn(f64) -> f32, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        if self.paper || !self.overlay.breaks {
            return;
        }
        self.overlay_layout(h, f);
        let Some(Some(l)) = self.overlay.layout.as_ref() else { return };
        let (x_of, y_of) = (|c: u32| xd(h.width.pos(c)), |f: u32| yd(h.height.pos(f)));
        let face = f.find("Carlito", false, false);
        let mut first = 1;
        for (r, rows, cols) in &l.areas {
            if r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0 {
                let (fa, fb) = near(rows, vis.f0, vis.f1);
                let (ca, cb) = near(cols, vis.c0, vis.c1);
                for (j, c) in cols.iter().enumerate().take(cb).skip(ca) {
                    for (i, q) in rows.iter().enumerate().take(fb).skip(fa) {
                        let shape = f.shape_text(&face, &trf!("Página {}", first + j * rows.len() + i));
                        let (x, y, x2, y2) = (x_of(c.0), y_of(q.0), x_of(c.1 + 1), y_of(q.1 + 1));
                        let size = (44. * z).min((x2 - x) * 0.6 / shape.width.max(0.1)).min((y2 - y) * 0.5);
                        if size >= 6. {
                            o.push(Command::Text { x: (x + x2 - shape.width * size) / 2., y: (y + y2) / 2. + size * 0.3, size, color: 0xC9CED6, shape, rotation: 0. });
                        }
                    }
                }
            }
            first += rows.len() * cols.len();
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_overlay(&mut self, h: &Arc<Sheet>, vis: &Range, xd: &dyn Fn(f64) -> f32, yd: &dyn Fn(f64) -> f32, z: f32, o: &mut Vec<Command>) {
        let (x_of, y_of) = (|c: u32| xd(h.width.pos(c)), |f: u32| yd(h.height.pos(f)));
        let (vx0, vy0, vx1, vy1) = (x_of(vis.c0), y_of(vis.f0), x_of(vis.c1 + 1), y_of(vis.f1 + 1));
        if let Some(Some(l)) = self.overlay.layout.as_ref().filter(|_| self.overlay.breaks) {
            // What is not printed, greyed out.
            if let [(r, ..)] = &l.areas[..] {
                let (x0, y0, x1, y1) = (x_of(r.c0).max(vx0), y_of(r.f0).max(vy0), x_of(r.c1 + 1).min(vx1), y_of(r.f1 + 1).min(vy1));
                let mut grey = |x: f32, y: f32, x2: f32, y2: f32| {
                    if x2 > x && y2 > y {
                        o.push(Command::Overlay { x, y, w: x2 - x, h: y2 - y, color: 0x808890, alpha: 0.28 });
                    }
                };
                grey(vx0, vy0, vx1, y0.min(vy1));
                grey(vx0, y1.max(vy0), vx1, vy1);
                grey(vx0, y0, x0.min(vx1), y1);
                grey(x1.max(vx0), y0, vx1, y1);
            }
            for (r, rows, cols) in &l.areas {
                if r.f0 > vis.f1 || r.f1 < vis.f0 || r.c0 > vis.c1 || r.c1 < vis.c0 {
                    continue;
                }
                let (x0, y0, x1, y1) = (x_of(r.c0).max(vx0 - 4.), y_of(r.f0).max(vy0 - 4.), x_of(r.c1 + 1).min(vx1 + 4.), y_of(r.f1 + 1).min(vy1 + 4.));
                let (fa, fb) = near(rows, vis.f0, vis.f1);
                let (ca, cb) = near(cols, vis.c0, vis.c1);
                let mut line = |a: (f32, f32), b: (f32, f32), manual: bool| o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 2., color: MANUAL, dash: if manual { Dash::Solid } else { Dash::Dashed } });
                let moved = |rows: bool, i: u32| self.overlay.dragged.is_some_and(|d| (d.0, d.1) == (rows, i));
                for q in rows[fa..fb].iter().filter(|q| q.0 > r.f0 && !moved(true, q.0)) {
                    line((x0, y_of(q.0)), (x1, y_of(q.0)), h.print.breaks.0.contains(&q.0));
                }
                for c in cols[ca..cb].iter().filter(|c| c.0 > r.c0 && !moved(false, c.0)) {
                    line((x_of(c.0), y0), (x_of(c.0), y1), h.print.breaks.1.contains(&c.0));
                }
                for (a, b) in [((x0, y0), (x1, y0)), ((x0, y1), (x1, y1)), ((x0, y0), (x0, y1)), ((x1, y0), (x1, y1))] {
                    line(a, b, true);
                }
            }
            if let Some((rows, _, i)) = self.overlay.dragged.filter(|d| d.2 > 0) {
                let (a, b) = if rows { ((vx0, y_of(i)), (vx1, y_of(i))) } else { ((x_of(i), vy0), (x_of(i), vy1)) };
                o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 3., color: 0xE08A00, dash: Dash::Solid });
            }
        }
        let idx = self.idx;
        for (_, a) in self.overlay.arrows.iter().filter(|a| a.0 == idx) {
            let color = if a.error { TRACE_ERROR } else { TRACE };
            let center = |f: u32, c: u32| (x_of(c) + (h.width.size(c) as f32 * z / 2.).min(12. * z), y_of(f) + h.height.size(f) as f32 * z / 2.);
            let end = center(a.to.0, a.to.1);
            let start = if a.outside { (end.0 - 26. * z, end.1 - 20. * z) } else { center(a.from.f0, a.from.c0) };
            let (lx, ly, hx, hy) = (start.0.min(end.0), start.1.min(end.1), start.0.max(end.0), start.1.max(end.1));
            if hx < vx0 || hy < vy0 || lx > vx1 || ly > vy1 {
                continue;
            }
            // Cut to what is visible: the other end can be a million rows away.
            let Some((s, e)) = clip(start, end, [vx0 - 40., vy0 - 40., vx1 + 40., vy1 + 40.]) else { continue };
            o.push(Command::Line { x0: s.0, y0: s.1, x1: e.0, y1: e.1, thickness: 1.5, color, dash: if a.outside { Dash::Dashed } else { Dash::Solid } });
            let (dx, dy) = (end.0 - start.0, end.1 - start.1);
            let len = dx.hypot(dy).max(0.1);
            let (ux, uy) = (dx / len, dy / len);
            let k = 9. * z.max(0.7);
            o.push(Command::Polygon { points: vec![end, (end.0 - ux * k - uy * k * 0.45, end.1 - uy * k + ux * k * 0.45), (end.0 - ux * k + uy * k * 0.45, end.1 - uy * k - ux * k * 0.45)], color });
            if a.outside {
                o.push(Command::Rect { x: start.0 - 7., y: start.1 - 5., w: 14., h: 10., color: 0xFFFFFF });
                o.extend(frame(start.0 - 7., start.1 - 5., 14., 10., 1., color));
                o.push(Command::Line { x0: start.0 - 7., y0: start.1 - 1.5, x1: start.0 + 7., y1: start.1 - 1.5, thickness: 1., color, dash: Dash::Solid });
                continue;
            }
            o.push(Command::Rect { x: start.0 - 2.5, y: start.1 - 2.5, w: 5., h: 5., color });
            if (a.from.f0, a.from.c0) != (a.from.f1, a.from.c1) {
                let (x0, y0, x1, y1) = (x_of(a.from.c0).max(vx0 - 4.), y_of(a.from.f0).max(vy0 - 4.), x_of(a.from.c1 + 1).min(vx1 + 4.), y_of(a.from.f1 + 1).min(vy1 + 4.));
                if x1 > x0 && y1 > y0 {
                    o.extend(frame(x0, y0, x1 - x0, y1 - y0, 1.5, color));
                }
            }
        }
    }
}

/// The pieces of an axis that touch `a..=b`, and the one after them.
fn near(v: &[(u32, u32)], a: u32, b: u32) -> (usize, usize) {
    (v.partition_point(|x| x.1 < a), v.partition_point(|x| x.0 <= b + 1))
}

/// The part of a segment inside a rectangle (left, top, right, bottom).
fn clip(a: (f32, f32), b: (f32, f32), r: [f32; 4]) -> Option<((f32, f32), (f32, f32))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0f32, 1f32);
    for (p, q) in [(-dx, a.0 - r[0]), (dx, r[2] - a.0), (-dy, a.1 - r[1]), (dy, r[3] - a.1)] {
        if p == 0. {
            if q < 0. {
                return None;
            }
        } else if p < 0. {
            t0 = t0.max(q / p);
        } else {
            t1 = t1.min(q / p);
        }
    }
    (t0 <= t1).then(|| ((a.0 + t0 * dx, a.1 + t0 * dy), (a.0 + t1 * dx, a.1 + t1 * dy)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_segments() {
        assert_eq!(clip((0., 0.), (100., 0.), [10., -5., 50., 5.]), Some(((10., 0.), (50., 0.))));
        assert_eq!(clip((0., 10.), (100., 10.), [10., -5., 50., 5.]), None);
    }
}
