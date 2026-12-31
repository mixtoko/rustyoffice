//! A small grid of cells to type in, for the dialogs. The text of the chosen cell is the field of
//! the dialog with the id of the grid; the content of the dialog keeps the rest.
use super::*;

const ROW: f32 = 24.;

/// What is done to the grid; its dialog gets it in `touch`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum GridOp {
    At(u16, u16),
    Step(i8, i8),
    Scroll(i8),
}
/// Several cells pasted at once: the dialog gets them in `receive`.
pub(super) struct Pasted(pub String);
impl Pasted {
    /// The cells, no more than those.
    pub fn cells(&self, rows: usize, columns: usize) -> Vec<Vec<String>> {
        let s = self.0.replace("\r\n", "\n");
        s.trim_end_matches('\n').split('\n').take(rows).map(|r| r.split('\t').take(columns).map(|c| c.trim_matches('"').chars().filter(|c| !c.is_control()).take(500).collect()).collect()).collect()
    }
}

/// The part of the grid that is seen.
pub(in crate::ui) struct Grid {
    pub id: u8,
    pub widths: Vec<f32>,
    pub top: usize,
    pub left: usize,
    pub cells: Vec<Vec<String>>,
    pub at: (usize, usize),
    /// Rows there are.
    pub rows: usize,
}
impl Grid {
    pub fn height(&self) -> f32 {
        self.cells.len() as f32 * ROW + 1.
    }
    pub fn width(&self) -> f32 {
        self.widths.iter().sum::<f32>() + 1.
    }
}

/// What a key does in the grid; `None` if it is for the text of the cell or for the dialog.
pub(super) fn key(d: &Dialog, k: Key, m: Mods) -> Option<GridOp> {
    let f = d.fields.get(&d.focus)?;
    let whole = f.range() == (0, f.text.len());
    match k {
        Key::Up => Some(GridOp::Step(-1, 0)),
        Key::Down => Some(GridOp::Step(1, 0)),
        Key::Enter if !m.ctrl => Some(GridOp::Step(if m.shift { -1 } else { 1 }, 0)),
        Key::Left if !m.ctrl && !m.shift && whole => Some(GridOp::Step(0, -1)),
        Key::Right if !m.ctrl && !m.shift && (whole || f.cur == f.text.len()) => Some(GridOp::Step(0, 1)),
        // With Ctrl, it goes on to the next control.
        Key::Tab if !m.ctrl => Some(GridOp::Step(0, if m.shift { -1 } else { 1 })),
        _ => None,
    }
}

impl Dialog {
    pub(in crate::ui) fn has_cells(&self, id: u8) -> bool {
        self.order.iter().any(|x| x.0 == id && x.1 == Kind::Grid)
    }
    /// A click on the cell that is already chosen, and not being written in, leaves it chosen: what is
    /// typed next takes the place of what it says.
    pub(in crate::ui) fn keeps_cell(&mut self, id: u8) -> bool {
        let other = self.focus != id;
        let Some(f) = self.fields.get_mut(&id).filter(|f| other || f.range() == (0, f.text.len())) else { return false };
        if !self.order.iter().any(|x| x.0 == id && x.1 == Kind::Grid) {
            return false;
        }
        f.all();
        self.focus = id;
        true
    }
}

impl App {
    pub(super) fn paint_grid(&mut self, o: &mut Vec<Command>, d: &mut Dialog, g: Grid, x: f32, y: f32, t: &Theme) {
        let c = [x, y, g.width(), g.height()];
        o.push(Command::Rect { x, y, w: c[2], h: c[3], color: t.field });
        let mut chosen = None;
        let mut left = x;
        for (j, w) in g.widths.iter().enumerate() {
            for (i, row) in g.cells.iter().enumerate() {
                let q = [left, y + i as f32 * ROW, *w, ROW];
                // The names are not data: they look different.
                if i + g.top == 0 || j + g.left == 0 {
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.bar });
                }
                let at = (i + g.top, j + g.left);
                super::super::access::named(q, &format!("{}{}", ::spreadsheet::letters(at.1 as u32), at.0 + 1));
                if at == g.at {
                    chosen = Some(q);
                    continue;
                }
                if let Some(s) = row.get(j).filter(|s| !s.is_empty()) {
                    self.raw_clipped(o, s, q[0] + 6., q[1] + ROW / 2., w - 12., SIZE, t.text);
                }
                self.areas.push((q, Action::Dialog(Act::Grid(g.id, GridOp::At(at.0 as u16, at.1 as u16)))));
            }
            left += w;
        }
        let line = 1. / self.e;
        let mut left = x;
        for w in g.widths.iter().chain([&0.]) {
            o.push(Command::Rect { x: left, y, w: line, h: c[3], color: t.line });
            left += w;
        }
        for i in 0..=g.cells.len() {
            o.push(Command::Rect { x, y: y + i as f32 * ROW, w: c[2], h: line, color: t.line });
        }
        if g.rows > g.cells.len() {
            let h = (c[3] * g.cells.len() as f32 / g.rows as f32).max(12.);
            let p = (c[3] - h) * g.top as f32 / (g.rows - g.cells.len()) as f32;
            o.push(Command::Rect { x: x + c[2] + 2., y: y + p, w: 3., h, color: t.muted });
        }
        if let Some(q) = chosen {
            let field = d.fields.get(&g.id).cloned().unwrap_or_default();
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.field });
            let b = [q[0] + 6., q[1] + 1., q[2] - 12., q[3] - 2.];
            if d.focus == g.id {
                let face = self.fonts.find("Carlito", false, false);
                let e = self.paint_field(o, &field, b, &face, SIZE, t.text, t);
                self.drawn_fields.push((FieldId::Dialog(g.id), e));
            } else {
                self.raw_clipped(o, &field.text, b[0], q[1] + ROW / 2., b[2], SIZE, t.text);
            }
            o.extend(render::frame(q[0], q[1], q[2] + 1., q[3] + 1., 1.5, if d.focus == g.id { t.accent } else { t.muted }));
            self.areas.push((q, Action::TextField(FieldId::Dialog(g.id))));
        }
        d.order.push((g.id, Kind::Grid, 0, 0));
        d.bboxes.insert(g.id, c);
    }
    pub(super) fn paint_chart_sample(&mut self, o: &mut Vec<Command>, g: &ooxml::chart::Chart, [x, y, w, h]: Rect, real: f32, t: &Theme) {
        let drawn = self.sheet_view().map(|v| {
            let mut g = g.clone();
            v.workbook.axes_as_cells(&mut g, v.idx);
            g
        });
        let g = drawn.as_ref().unwrap_or(g);
        o.push(Command::Rect { x, y, w, h, color: 0xFFFFFF });
        o.push(Command::Clip { x, y, w, h });
        // Its letters as large, beside the rest, as they will be.
        let unit = ((w - 8.) / real.max(1.)).clamp(0.3, 1.5);
        o.extend(render::charts::draw_at(g, [x + 4., y + 4., w - 8., h - 8.], unit, &mut self.fonts));
        o.push(Command::EndClip);
        o.extend(render::frame(x, y, w, h, 1., t.line));
    }
}
