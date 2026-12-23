//! Tracked changes over the cells: a frame around those that changed, lines at the rows and columns
//! that came or went, in the colour of whoever did it, and what is said of them under the mouse.
use super::*;
use ::spreadsheet::changes::{Axis, Marks, What};

/// Said at once of a cell, at most.
const MAX_SAID: usize = 3;

#[derive(Default)]
pub struct Seen {
    pub hidden: bool,
    pub marks: Marks,
}
/// How a pane places the cells: the rows and columns in it, with their place and size, the place in
/// the window of one of a row or a column, and its edges.
pub(super) struct Pane<'a> {
    pub rows: &'a [(u32, f64, f64)],
    pub cols: &'a [(u32, f64, f64)],
    pub bbox: &'a dyn Fn(&Range) -> Rect,
    pub x: &'a dyn Fn(f64) -> f32,
    pub y: &'a dyn Fn(f64) -> f32,
    pub edges: [f32; 4],
    pub px: f32,
    pub z: f32,
}

impl SheetView {
    /// Of the workbook as it is now.
    pub fn change_marks(&mut self) -> Option<&Marks> {
        let t = self.workbook.changes.clone()?;
        self.changes.marks.update(&t);
        Some(&self.changes.marks)
    }
    pub(super) fn paint_changes(&mut self, h: &Sheet, vis: &Range, p: &Pane, o: &mut Vec<Command>) {
        if self.workbook.changes.is_none() || self.changes.hidden {
            return;
        }
        let Some(t) = self.workbook.changes.clone() else { return };
        let i = self.idx as u32;
        let Some(marks) = self.change_marks() else { return };
        let color = |k: u32| t.list().get(k as usize).map_or(0, |c| layout::author_color(t.author(c)));
        let [x0, y0, x1, y1] = p.edges;
        let line = p.px.max(1.);
        for (_, r, k) in marks.others.iter().filter(|m| m.0 == i && m.1.f0 <= vis.f1 && m.1.f1 >= vis.f0 && m.1.c0 <= vis.c1 && m.1.c1 >= vis.c0) {
            let c = color(*k);
            let place = |rows: bool, n: u32| if rows { (p.y)(h.height.pos(n)).clamp(y0, y1) } else { (p.x)(h.width.pos(n)).clamp(x0, x1) };
            match t.list().get(*k as usize).map(|c| &c.what) {
                Some(What::Insert { axis, .. }) => {
                    let rows = *axis == Axis::Rows;
                    let (a, b) = if rows { (r.f0, r.f1) } else { (r.c0, r.c1) };
                    let (a, b) = (place(rows, a), place(rows, b + 1));
                    let [x, y, w, hh] = if rows { [x0, a, x1 - x0, b - a] } else { [a, y0, b - a, y1 - y0] };
                    o.push(Command::Overlay { x, y, w, h: hh, color: c, alpha: 0.08 });
                    for q in [a, b] {
                        o.push(if rows { Command::Rect { x: x0, y: q - p.px, w: x1 - x0, h: line, color: c } } else { Command::Rect { x: q - p.px, y: y0, w: line, h: y1 - y0, color: c } });
                    }
                }
                Some(What::Delete(d)) => {
                    let rows = d.axis == Axis::Rows;
                    let q = place(rows, if rows { r.f0 } else { r.c0 }) - 1.5;
                    o.push(if rows { Command::Rect { x: x0, y: q, w: x1 - x0, h: 3., color: c } } else { Command::Rect { x: q, y: y0, w: 3., h: y1 - y0, color: c } });
                }
                _ => {
                    let b = (p.bbox)(r);
                    let (a, q) = ((b[0].max(x0 - 9.), b[1].max(y0 - 9.)), ((b[0] + b[2]).min(x1 + 9.), (b[1] + b[3]).min(y1 + 9.)));
                    o.extend(render::frame(a.0 - p.px, a.1 - p.px, q.0 - a.0, q.1 - a.1, 2. * line, c));
                }
            }
        }
        let mut one = |f: u32, c: u32, k: u32| {
            // Of a merged one, what is seen is its first cell.
            let b = (p.bbox)(&h.merged_at(f, c).unwrap_or(Range::single(f, c)));
            if b[2] < 1. || b[3] < 1. {
                return;
            }
            let color = color(k);
            o.extend(render::frame(b[0] - p.px, b[1] - p.px, b[2], b[3], line, color));
            let s = (5. * p.z).min(b[2]).min(b[3]);
            o.push(Command::Polygon { points: vec![(b[0], b[1]), (b[0] + s, b[1]), (b[0], b[1] + s)], color });
        };
        if marks.cells.len() < p.rows.len() * p.cols.len() {
            let mut v: Vec<_> = marks.cells.iter().filter(|(k, _)| k.0 == i && vis.contains(k.1, k.2)).collect();
            v.sort_unstable();
            v.into_iter().for_each(|(p, k)| one(p.1, p.2, *k));
        } else {
            for (f, ..) in p.rows {
                for (c, ..) in p.cols {
                    if let Some(k) = marks.cells.get(&(i, *f, *c)) {
                        one(*f, *c, *k);
                    }
                }
            }
        }
    }
    /// The changes seen at a cell, the last ones first.
    pub fn changes_at(&self, f: u32, c: u32) -> Vec<u32> {
        let (Some(_), false) = (&self.workbook.changes, self.changes.hidden) else { return vec![] };
        let (i, m) = (self.idx as u32, &self.changes.marks);
        let mut v: Vec<u32> = m.others.iter().filter(|m| m.0 == i && m.1.contains(f, c)).map(|m| m.2).chain(m.cells.get(&(i, f, c)).copied()).collect();
        v.sort_unstable_by(|a, b| b.cmp(a));
        v
    }
    /// The comment of a cell and what is said of its changes.
    pub(super) fn with_changes(&self, note: Option<String>, f: u32, c: u32) -> Option<String> {
        let Some(t) = &self.workbook.changes else { return note };
        let said = self.changes_at(f, c).into_iter().take(MAX_SAID).filter_map(|k| crate::ui::change_said(&self.workbook, t, k as usize));
        let v: Vec<String> = note.into_iter().chain(said).collect();
        (!v.is_empty()).then(|| v.join("\n\n"))
    }
}
