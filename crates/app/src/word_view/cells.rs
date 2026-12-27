//! A selection that goes from one cell of a table to another takes whole cells: which paragraphs
//! those are, to show them, copy them and count them.
use super::*;
use document::edit::{Selection, TextPos};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

pub type Chosen = Option<Rc<HashSet<u32>>>;
/// The last answer: it only changes with the selection or the document.
#[derive(Default)]
pub(super) struct Cells(RefCell<Option<((Pos, Pos), u64, Chosen)>>, Cell<Option<((Pos, Pos), u64, Option<(Pos, Pos)>)>>);

/// The cells of a page that are chosen whole, with their text. They are asked for with each frame:
/// a grid over the page says which cells may be at a point, without looking at them all.
struct Whole {
    cells: Vec<[f32; 4]>,
    on: Vec<bool>,
    /// The first of each square, and for each cell in a square, the next one there.
    first: Vec<u32>,
    more: Vec<(u32, u32)>,
    square: (f32, f32),
}
impl Whole {
    const SIDE: usize = 64;
    fn new(chosen: &HashSet<u32>, g: &Page) -> Whole {
        const SIDE: usize = Whole::SIDE;
        let cells: Vec<[f32; 4]> = g.tables.iter().flat_map(|t| t.cells.iter().map(|c| c.bbox)).collect();
        let square = ((g.width / SIDE as f32).max(1.), (g.height / SIDE as f32).max(1.));
        let mut w = Whole { on: vec![false; cells.len()], cells, first: vec![0; SIDE * SIDE], more: vec![(0, 0)], square };
        for (i, b) in w.cells.iter().enumerate() {
            let ((x0, y0), (x1, y1)) = (w.place(b[0] - 1., b[1] - 1.), w.place(b[0] + b[2] + 1., b[1] + b[3] + 1.));
            for k in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| y * SIDE + x)) {
                w.more.push((i as u32, w.first[k]));
                w.first[k] = w.more.len() as u32 - 1;
            }
        }
        // One with something that is not chosen is not whole, nor is one with nothing.
        let mut not = vec![false; w.cells.len()];
        for t in g.texts.iter().filter(|t| t.source.p != 0) {
            let own = chosen.contains(&t.source.p);
            let (x, y) = (t.x, t.y + t.h / 2.);
            let mut k = w.first[w.square_of(x, y)];
            while k != 0 {
                let (i, next) = w.more[k as usize];
                if holds(w.cells[i as usize], x, y) {
                    let v = if own { &mut w.on } else { &mut not };
                    v[i as usize] = true;
                }
                k = next;
            }
        }
        w.on.iter_mut().zip(not).for_each(|(on, not)| *on &= !not);
        w
    }
    fn place(&self, x: f32, y: f32) -> (usize, usize) {
        ((x / self.square.0).clamp(0., Whole::SIDE as f32 - 1.) as usize, (y / self.square.1).clamp(0., Whole::SIDE as f32 - 1.) as usize)
    }
    fn square_of(&self, x: f32, y: f32) -> usize {
        let (x, y) = self.place(x, y);
        y * Whole::SIDE + x
    }
    /// Those that are whole and may be at a point.
    fn near(&self, x: f32, y: f32) -> impl Iterator<Item = usize> + '_ {
        let mut k = self.first[self.square_of(x, y)];
        std::iter::from_fn(move || {
            (k != 0).then(|| {
                let (i, next) = self.more[k as usize];
                k = next;
                i as usize
            })
        })
        .filter(|i| self.on[*i])
    }
    fn has(&self, t: &PageText) -> bool {
        let (x, y) = (t.x, t.y + t.h / 2.);
        self.near(x, y).any(|i| holds(self.cells[i], x, y))
    }
    /// Without those of a table that is inside of one of them.
    fn outer(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        let inside = |b: [f32; 4], d: [f32; 4]| b[0] >= d[0] - 1. && b[1] >= d[1] - 1. && b[0] + b[2] <= d[0] + d[2] + 1. && b[1] + b[3] <= d[1] + d[3] + 1.;
        self.cells.iter().enumerate().filter(|(i, _)| self.on[*i]).filter(move |(i, b)| !self.near(b[0] + b[2] / 2., b[1] + b[3] / 2.).any(|j| j != *i && inside(**b, self.cells[j]) && (j < *i || !inside(self.cells[j], **b)))).map(|x| *x.1)
    }
}
fn holds(b: [f32; 4], x: f32, y: f32) -> bool {
    x >= b[0] - 1. && x <= b[0] + b[2] + 1. && y >= b[1] && y <= b[1] + b[3]
}

impl WordView {
    /// The paragraphs of the chosen cells, if the selection is of whole cells.
    pub(super) fn chosen_cells(&self) -> Chosen {
        let (a, b) = self.ordered_ends()?;
        let text = |p: Pos| self.pages.get(p.page_idx)?.texts.get(p.txt);
        let (ta, tb) = (text(a)?, text(b)?);
        // The usual case, without looking at the document.
        if ta.source.p == tb.source.p || !self.in_story && (!self.beside_table(a.page_idx, ta) || !self.beside_table(b.page_idx, tb)) {
            return None;
        }
        let e = &self.editing.as_ref()?.ed;
        let v = e.version();
        if let Some((s, w, c)) = &*self.cells.0.borrow() {
            if (*s, *w) == ((a, b), v) {
                return c.clone();
            }
        }
        let c = self.position(a).zip(self.position(b)).and_then(|(x, y)| e.cell_block(x.p, y.p)).map(|k| Rc::new(k.paragraphs().collect::<HashSet<u32>>()));
        *self.cells.0.borrow_mut() = Some(((a, b), v, c.clone()));
        c
    }
    /// The selection with the whole of the tables that only one of its ends is in, if there are any.
    pub(super) fn with_tables(&self, (a, b): (Pos, Pos)) -> Option<(Pos, Pos)> {
        let text = |p: Pos| self.pages.get(p.page_idx)?.texts.get(p.txt);
        let (ta, tb) = (text(a)?, text(b)?);
        if ta.source.p == tb.source.p || !self.in_story && !self.beside_table(a.page_idx, ta) && !self.beside_table(b.page_idx, tb) {
            return None;
        }
        let e = &self.editing.as_ref()?.ed;
        let v = e.version();
        if let Some((_, _, r)) = self.cells.1.get().filter(|c| (c.0, c.1) == ((a, b), v)) {
            return r;
        }
        let wide = || {
            let s = (self.pos_near(a, false)?, self.pos_near(b, true)?);
            let t = e.spread(s);
            let end = |now: TextPos, was: TextPos, p: Pos| if now == was { Some(p) } else { self.pos_of(now) };
            (t != s).then(|| end(t.0, s.0, a).zip(end(t.1, s.1, b)))?
        };
        let r = wide();
        self.cells.1.set(Some(((a, b), v, r)));
        r
    }
    pub(super) fn beside_table(&self, page_idx: usize, t: &PageText) -> bool {
        self.pages[page_idx].tables.iter().any(|q| {
            let (x, y) = (t.x + t.w / 2. - q.bbox[0], t.y + t.h / 2. - q.bbox[1]);
            x >= -1. && y >= -1. && x <= q.bbox[2] + 1. && y <= q.bbox[3] + 1.
        })
    }
    /// The chosen cells of a page, over it.
    pub(super) fn paint_cells(&self, c: &HashSet<u32>, g: &Page, color: u32, o: &mut Vec<Command>) {
        let whole = Whole::new(c, g);
        o.extend(whole.outer().map(|b| layout::turned_box(b, 0., color, 0.3)));
        for t in g.texts.iter().filter(|t| c.contains(&t.source.p) && !whole.has(t)) {
            let (a, b) = (edit::x_of(t, 0), edit::x_of(t, usize::MAX));
            // An empty one shows too.
            o.push(layout::turned_box(t.part(a.min(b), a.max(b).max(a.min(b) + 4.)), t.angle.degrees(), color, 0.3));
        }
    }
    #[cfg(test)]
    pub fn chosen_for_tests(&self) -> Chosen {
        self.chosen_cells()
    }
    #[cfg(test)]
    pub fn painted_for_tests(&self, c: &HashSet<u32>) -> usize {
        let mut o = vec![];
        self.paint_cells(c, &self.pages[0], 0, &mut o);
        o.len()
    }
    pub(super) fn copied_cells(&self) -> Option<String> {
        self.chosen_cells()?;
        self.editor()?.cells_text(self.current_selection()?)
    }
    /// The width that the text of each column of the table of a paragraph would like, in points.
    pub fn needed_widths(&self, p: u32) -> Option<Vec<f32>> {
        /// Between the text and the edge of its cell, on each side.
        const GAP: f32 = 5.4;
        let e = self.editor()?;
        let mut need: Vec<f32> = vec![];
        // Paragraph being read, height of its line and width without breaking it.
        let mut now: Option<(u32, f32, f32)> = None;
        for g in &self.pages {
            for q in g.tables.iter().filter(|t| e.same_table(t.p, p)) {
                need.resize(need.len().max(q.borders.len().saturating_sub(1)), 0.);
                for t in g.texts.iter().filter(|t| t.source.p != 0) {
                    if t.y < q.bbox[1] - 1. || t.y > q.bbox[1] + q.bbox[3] || !e.same_table(t.source.p, p) {
                        continue;
                    }
                    // Merged ones do not say how wide each column is.
                    let Some((k, 1)) = e.grid_columns_of(t.source.p) else { continue };
                    let before = match now {
                        // On another line there was a space between them.
                        Some((id, y, w)) if id == t.source.p => w + if (y - t.y).abs() < t.h * 0.5 { 0. } else { t.size * 0.25 },
                        _ => 0.,
                    };
                    let w = before + t.w;
                    let indent = e.paragraph(t.source.p).map_or(0., |x| (x.prop.left + x.prop.right + x.prop.first_line.max(0.)).max(0.));
                    if let Some(n) = need.get_mut(k) {
                        *n = n.max(w + indent + 2. * GAP + 1.);
                    }
                    now = if matches!(t.following, After::Line | After::Paragraph) { None } else { Some((t.source.p, t.y, w)) };
                }
            }
        }
        (!need.is_empty()).then_some(need)
    }
    /// Selection as the document has it, ordered or not, with whole cells counted once.
    pub(super) fn count_cells(&self, s: Selection) -> Option<Vec<u32>> {
        self.chosen_cells()?;
        Some(self.editor()?.cell_block(s.0.p, s.1.p)?.paragraphs().collect())
    }
    /// The cursor to the first text of a page.
    pub fn cursor_to_page(&mut self, i: usize) -> bool {
        let Some(txt) = self.pages.get(i).and_then(|g| g.texts.iter().position(|t| t.source.p != 0 && self.accepts(t.source.p))) else { return false };
        self.cursor_moved();
        let p = Pos { page_idx: i, txt, byte: 0 };
        self.sel = Some((p, p));
        self.go_to_page(i);
        true
    }
    /// The page the cursor is on, or the one being looked at.
    pub fn page_here(&self) -> usize {
        self.sel.map_or_else(|| self.page_at(self.y + self.area[3] as f64 / 2.), |s| s.1.page_idx)
    }
    /// Comments at the margin, or none.
    pub fn comments_hidden(&self) -> bool {
        self.no_comments
    }
    pub fn hide_comments(&mut self, hide: bool) {
        self.no_comments = hide;
        self.measure_balloons();
        self.shift(0., 0.);
    }
}
