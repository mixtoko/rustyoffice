//! The shapes and the controls of a sheet are drawn with the mouse where they go, as in the slides and
//! the texts: a click leaves one of a usual size and Enter puts it on the chosen cells.
use super::*;
use super::dialog::drawings::{new_shape, usual_size};
use super::impress::transform::straight;
use ::spreadsheet::joints::Join;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::protection::Permission;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum What {
    /// Which of the shapes of the menu.
    Shape(u8),
    /// Which of the controls that can be made.
    Control(u8),
}
/// What the next drag over the cells draws.
pub(super) struct Drawing {
    tab: u64,
    sheet: usize,
    what: What,
    /// Where it was begun, in pixels of the sheet.
    from: Option<(f64, f64)>,
}
/// From where to where something goes when it is drawn from `a` to `b`: with Shift, a square box or a line
/// in steps of 45 degrees; with Alt, from its centre.
pub(super) fn aimed(a: (f32, f32), b: (f32, f32), m: Mods, line: bool) -> ((f32, f32), (f32, f32)) {
    let b = if m.shift { straight(a, b, line) } else { b };
    (if m.alt { (2. * a.0 - b.0, 2. * a.1 - b.1) } else { a }, b)
}
/// The first of the shapes of the menu that is a connector: over a shape, its ends are always glued.
const CONNECTORS: usize = 16;
type Ends = ((f64, f64), (f64, f64));

impl App {
    pub(super) fn start_drawing(&mut self, what: What) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let (tab, csv) = (p.id, p.editor.as_ref().is_some_and(|e| e.is_csv()));
        let Some(v) = self.sheet_view() else { return };
        let (sheet, closed) = (v.idx, v.sheet().is_some_and(|h| h.forbids(Permission::Objects)));
        // Said before drawing it, not after.
        if closed {
            return self.warn("La hoja está protegida");
        }
        if csv {
            return self.warn("Un CSV no guarda formas: guárdalo como Excel u ODS");
        }
        v.pick(vec![]);
        self.focus = None;
        self.calc.arrow = false;
        self.drop_pencil();
        self.calc.drawing = Some(Drawing { tab, sheet, what, from: None });
        self.notify("Arrastra en la hoja para dibujarlo. Un clic lo pone con el tamaño normal; Intro, en la celda; Esc lo deja.");
    }
    /// Whether the mouse draws in the sheet that is seen.
    pub(super) fn draws_over(&self) -> bool {
        let (Some(d), Some(p)) = (&self.calc.drawing, self.tabs.get(self.current)) else { return false };
        matches!(&p.view, View::Sheet(v) if p.id == d.tab && v.idx == d.sheet)
    }
    pub(super) fn drop_drawing(&mut self) {
        if self.calc.drawing.take().is_none() {
            return;
        }
        if self.dnd == Drag::Draw {
            self.dnd = Drag::No;
        }
        self.show_drawn(None);
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = None;
        }
    }
    /// An order while something waits to be drawn: the ones that only change what is seen leave it.
    pub(super) fn drawing_order(&mut self, a: Action) {
        if !matches!(a, Action::Zoom(_) | Action::Fit | Action::CloseMenu | Action::MenuOff | Action::Bar(_) | Action::ScrollSheetTabs(_)) {
            self.drop_drawing();
        }
    }
    pub(super) fn draw_over_press(&mut self, a: Option<Action>, x: f32, y: f32) -> bool {
        if !self.draws_over() || !(a.is_none() || objects::of_an_object(a)) || self.menu.is_some() || self.dialog.is_some() {
            return false;
        }
        if self.is_editing() {
            self.drop_drawing();
            return false;
        }
        let x = self.sheet_x(x, y);
        let Some(at) = self.sheet_view().filter(|v| v.over_cells(x, y)).and_then(|v| v.sheet_point(x, y)) else { return false };
        self.pressed = (x, y);
        if let Some(d) = &mut self.calc.drawing {
            d.from = Some(at);
        }
        self.dnd = Drag::Draw;
        true
    }
    /// From where to where it goes with the mouse there. `None` if it was only a click.
    fn drawn_ends(&self, x: f32, y: f32) -> Option<Ends> {
        let (d, Some(View::Sheet(v))) = (self.calc.drawing.as_ref()?, self.view()) else { return None };
        if (x - self.pressed.0).hypot(y - self.pressed.1) < 4. {
            return None;
        }
        let (from, to) = (d.from?, v.sheet_point(x, y)?);
        let (a, b) = aimed((0., 0.), ((to.0 - from.0) as f32, (to.1 - from.1) as f32), self.mods, d.what.is_line());
        // The sheet begins there.
        let inside = |p: (f32, f32)| ((from.0 + f64::from(p.0)).max(0.), (from.1 + f64::from(p.1)).max(0.));
        Some((inside(a), inside(b)))
    }
    fn show_drawn(&mut self, to: Option<Ends>) {
        let line = self.calc.drawing.as_ref().is_some_and(|d| d.what.is_line());
        let shape = self.calc.drawing.as_ref().and_then(|d| if let What::Shape(k) = d.what { Some(k as usize) } else { None });
        self.show_sites(&to.filter(|_| line).map_or(vec![], |t| vec![t.0, t.1]), None);
        let to = to.map(|t| shape.and_then(|k| self.glued(k, t)).map_or(t, |g| (g.0[0], g.0[1])));
        if let Some(v) = self.sheet_view() {
            v.picked.line = to.filter(|_| line);
            v.picked.ghosts = to.filter(|_| !line).map(|e| (box_of(e), 0.)).into_iter().collect();
        }
    }
    pub(super) fn draw_over_drag(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let to = self.drawn_ends(x, y);
        self.show_drawn(to);
        (true, Cursor::Crosshair)
    }
    pub(super) fn draw_over_release(&mut self, x: f32, y: f32) {
        let to = self.drawn_ends(x, y);
        let Some(Drawing { what, from: Some(from), .. }) = self.calc.drawing else { return };
        self.drop_drawing();
        let to = to.unwrap_or_else(|| {
            let (w, h) = what.size();
            (from, (from.0 + w, from.1 + h))
        });
        match what {
            What::Shape(k) => self.put_shape(k as usize, to),
            What::Control(k) => self.new_control(k as usize, Some(box_of(to))),
        }
    }
    /// Enter puts it on the cells and Esc drops it. The arrows look for the cell, and with anything else
    /// it is not wanted any more. Says whether the key was used.
    pub(super) fn draw_over_key(&mut self, k: Key) -> bool {
        if self.calc.drawing.is_none() || self.focus.is_some() {
            return false;
        }
        if habits::moves(k) && self.dnd != Drag::Draw {
            return false;
        }
        let what = self.calc.drawing.as_ref().map(|d| d.what).filter(|_| self.draws_over() && k == Key::Enter);
        let used = matches!(k, Key::Enter | Key::Esc) && self.draws_over();
        self.drop_drawing();
        match what {
            Some(What::Shape(k)) => self.shape_on_cells(k as usize),
            Some(What::Control(k)) => self.new_control(k as usize, None),
            None => {}
        }
        used
    }
    /// The box of the chosen cells, if there are several, or the corner of the one there is.
    pub(super) fn chosen_cells_box(&mut self) -> Option<([f64; 4], bool)> {
        let (_, r, (f, c)) = self.active()?;
        let h = self.sheet_view()?.sheet()?;
        let several = (r.f0, r.c0) != (r.f1, r.c1) && r.f1 - r.f0 < 200 && r.c1 - r.c0 < 50;
        let r = if several { r } else { ::spreadsheet::Range::single(f, c) };
        let (x, y) = (h.width.pos(r.c0), h.height.pos(r.f0));
        Some(([x, y, h.width.pos(r.c1 + 1) - x, h.height.pos(r.f1 + 1) - y], several))
    }
    fn shape_on_cells(&mut self, k: usize) {
        let Some(([x, y, w, h], several)) = self.chosen_cells_box() else { return };
        let (from, (sw, sh)) = ((x + 8., y + 8.), usual_size(k));
        self.put_shape(k, if several { ((x, y), (x + w, y + h)) } else { (from, (from.0 + sw, from.1 + sh)) });
    }
    /// The ends of a line where it is drawn, and what they are glued to.
    fn glued(&self, k: usize, (a, b): Ends) -> Option<([(f64, f64); 2], [Option<Join>; 2])> {
        let (s, Some(View::Sheet(v))) = (new_shape(k), self.view()) else { return None };
        s.line.then(|| v.sheet().map(|h| h.drop_ends([a, b], v.sticks(), k >= CONNECTORS)))?
    }
    /// Shows where a line can be glued at some points. Says whether something changed.
    pub(super) fn show_sites(&mut self, at: &[(f64, f64)], except: Option<usize>) -> bool {
        let Some(v) = self.sheet_view() else { return false };
        let near = v.sheet().map_or(vec![], |h| at.iter().filter_map(|p| h.join_near(*p, v.sticks(), except)).flat_map(|n| n.sites).collect());
        std::mem::replace(&mut v.picked.sites, near) != v.picked.sites
    }
    /// The same with the mouse over the sheet and a line to draw.
    pub(super) fn hover_sites(&mut self, x: f32, y: f32) -> bool {
        let Some(What::Shape(k)) = self.calc.drawing.as_ref().map(|d| d.what) else { return false };
        if !new_shape(k as usize).line || !self.draws_over() {
            return false;
        }
        let at = self.sheet_view().filter(|v| v.over_cells(x, y)).and_then(|v| v.sheet_point(x, y));
        self.show_sites(at.as_slice(), None)
    }
    /// Puts one there and leaves it chosen; a text box, with the cursor inside.
    fn put_shape(&mut self, k: usize, to: Ends) {
        let s = new_shape(k);
        let glued = self.glued(k, to);
        let Some(n) = self.edit(|e, v| match glued {
            Some((ends, joins)) => e.insert_line(&mut v.workbook, v.idx, ends, joins, &s),
            None => e.insert_shape(&mut v.workbook, v.idx, box_of(to), &s),
        }) else { return };
        if let Some(v) = self.sheet_view() {
            v.pick(vec![Item::Object(n)]);
            v.reveal_picks();
        }
        if k == 0 {
            self.enter_shape_text(None);
        }
    }
}
impl What {
    fn is_line(self) -> bool {
        matches!(self, What::Shape(k) if new_shape(k as usize).line)
    }
    fn size(self) -> (f64, f64) {
        match self {
            What::Shape(k) => usual_size(k as usize),
            What::Control(k) => controls::usual_size(k as usize),
        }
    }
}
fn box_of((a, b): Ends) -> [f64; 4] {
    [a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()]
}
