//! View of an Excel workbook: only what is visible is prepared.
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use crate::text::{compose, Run};
use crate::{inside, Rect, Theme};
use render::{frame, Fonts, Canvas, Command, Dash, Painter};
use spreadsheet::styles::{HAlign, VAlign, Side, Stroke};
use spreadsheet::{Anchor, Cell, Content, Axis, Sheet, Workbook, Range, Kind, MAX_COLS, MAX_ROWS};
use spreadsheet::shape_words::InShape;
use spreadsheet::split::Panes;
use std::sync::Arc;

mod decorations;
mod in_cell;
pub use in_cell::paint_fancy;
mod shapes;
pub mod shape_links;
pub mod hits;
pub mod writing;
pub mod equations;
pub mod overlay;
pub mod spelling;
pub mod slicers;
pub mod controls;
pub mod timelines;
mod split;
mod multi;
mod mirror;
mod page_view;
pub use page_view::Margin;

/// Something over the cells: its box on the screen, which one it is, and the part of the sheet that
/// shows it, frozen or not. Out of that part it is not seen.
struct Placed(Rect, usize, Rect, f32);
impl Placed {
    fn holds(&self, x: f32, y: f32) -> bool {
        self.holds_anywhere(x, y) && inside(self.2, x, y)
    }
    /// The same, also out of that part.
    fn holds_anywhere(&self, x: f32, y: f32) -> bool {
        // A line may have no height, or no width: it is held from nearby.
        let [a, b, w, h] = self.0;
        let (e, f) = ((4. - w / 2.).max(0.), (4. - h / 2.).max(0.));
        // Where that point would be if it was not turned.
        let p = turned((x, y), (a + w / 2., b + h / 2.), -self.3);
        inside([a - e, b - f, w + 2. * e, h + 2. * f], p.0, p.1)
    }
    /// The box that it is seen in, turned as it is.
    fn seen(&self) -> Rect {
        around_turned(self.0, self.3)
    }
}

#[derive(Clone, Debug)]
struct State {
    /// Scroll offset of the scrolling area, in sheet pixels.
    x: f64,
    y: f64,
    anchor: (u32, u32),
    cur: (u32, u32),
    /// The other ranges of a multiple selection.
    others: Vec<Range>,
    zoom: f32,
    /// Scroll of the left and top panes of a split window, in sheet pixels.
    sx: f64,
    sy: f64,
    /// The pane in use, if it is split now; where the second one was, kept while it is seen by pages.
    panes: Panes,
    /// Seen by pages: `x` and `y` go along them, with their margins.
    paged: bool,
    /// The cell to go to, and whether the cursor has to be seen, once the pages are known.
    to: Option<(u32, u32)>,
    reveal: bool,
}
impl State {
    fn new(h: &Sheet) -> State {
        State { x: 0., y: 0., anchor: (0, 0), cur: (0, 0), others: vec![], zoom: h.zoom.clamp(0.25, 4.), sx: 0., sy: 0., panes: h.panes, paged: h.page_layout, to: None, reveal: false }
    }
    /// Scrolls to where that cell is the first one in view.
    fn place(&mut self, h: &Sheet, origin: (u32, u32)) {
        if self.paged {
            self.to = Some(origin);
            return;
        }
        self.to = None;
        self.x = (h.width.pos(origin.1) - h.width.pos(h.frozen.1)).max(0.);
        self.y = (h.height.pos(origin.0) - h.height.pos(h.frozen.0)).max(0.);
        self.place_second(h);
    }
}
/// How long the pointer stays on a cell before its link is found out if it takes going through many others.
const LINK_REST: Duration = Duration::from_millis(250);
/// The link that a formula makes, the last that was asked for.
struct LastLink {
    cell: (usize, u32, u32),
    /// What could be spent on finding it out.
    most: u64,
    link: Option<spreadsheet::Link>,
    /// It takes more: when it is to be found out all the same, if the pointer is still there.
    due: Option<Instant>,
    /// That time has come.
    rested: bool,
}
#[cfg(test)]
thread_local!(pub static LINKS_WORKED_OUT: StdCell<usize> = const { StdCell::new(0) });
pub struct SheetView {
    pub workbook: Workbook,
    /// The last one that was asked for; forgotten with any change of the workbook.
    last_link: RefCell<Option<LastLink>>,
    pub idx: usize,
    /// The other sheets chosen with it, in order.
    group: Vec<usize>,
    est: Vec<State>,
    /// Search results in order: sheet, row and column. All of this sheet, unless `everywhere`.
    pub matches: Vec<(usize, u32, u32)>,
    /// And those in the texts of the shapes.
    pub in_shapes: Vec<InShape>,
    /// While what to look for is typed: the cell from where, and the one that shows what was found.
    sought: Option<((usize, u32, u32), (usize, u32, u32))>,
    pub everywhere: bool,
    /// Searches what the formulas say instead of their results.
    pub in_formulas: bool,
    /// Searches only there: a sheet and some of its cells.
    pub only: Option<Only>,
    /// Texts, numbers and formulas each in a colour of its own.
    pub colors: bool,
    /// The row and the column of the active cell are marked.
    pub cross: bool,
    pub changes: changes::Seen,
    /// The current one, among all of them (`hit`).
    pub which: usize,
    area: Rect,
    e: f32,
    /// Charts already prepared, by sheet, number and size.
    /// What was drawn of each object: its size, the commands and the chart, that others may show too.
    /// By sheet, object and, in a group, its place in it from 1.
    charts: HashMap<(usize, usize, usize), (f32, f32, Vec<Command>, std::sync::Arc<ooxml::chart::Chart>, u32)>,
    /// How many times the sheet has been drawn: by the last one that used them, charts are forgotten.
    turn: u32,
    pub letters: shapes::Letters,
    cameras: cameras::Cameras,
    /// What is drawn is for the window, where the misspelled words are underlined.
    marking: bool,
    slicers: slicers::Slicers,
    pub timelines: timelines::Timelines,
    /// Conditional formatting already computed for the current sheet.
    effects: CondFormats,
    /// What the formulas of that formatting look up, for as long as the workbook is the same.
    lookups: spreadsheet::eval::Cache,
    /// Some conditional formatting is still to be computed: a repaint is needed.
    pub partial: bool,
    /// Ranges marked with a dashed outline: what was copied and the reference being typed.
    pub marks: Vec<(Range, u32)>,
    /// The cells that the formula being typed names, each in its colour.
    pub named: Vec<(Range, u32)>,
    /// How far the fill would reach while dragging.
    pub fill: Option<Range>,
    /// Charts keep their data separately: after an edit they are rebuilt from the cells' data.
    edited: bool,
    /// Painted for paper: no selection, no grid and no hurry.
    paper: bool,
    /// How much wider the columns are there: see `on_print`.
    wider: f64,
    /// Filter buttons in view, with their column.
    pub buttons: Vec<(Rect, u32)>,
    /// Outline buttons in view.
    pub outline_buttons: Vec<(Rect, OutlineButton)>,
    /// Images and charts in view.
    bboxes: Vec<Placed>,
    /// The controls in view.
    control_boxes: Vec<Placed>,
    pub held: controls::Held,
    /// The selected one.
    pub selected: Option<usize>,
    pub picked: picked::Picked,
    places: places::Places,
    found: beyond::Found,
    /// The box being drawn around some of them.
    pub ghost: Option<Rect>,
    /// Dependency graph built in the background once read, for the editor.
    pub graph: Option<spreadsheet::recalc::PendingGraph>,
    /// Read entirely: start that graph at the first frame (not when only exporting a PDF).
    pub build_graph: bool,
    /// Spelling of the visible text cells.
    pub spell: spelling::SheetMisspellings,
    /// Split position while its line is being dragged, before it is applied.
    pub division_tmp: Option<(f32, f32)>,
    /// Page breaks and traced formulas, drawn over the cells.
    pub overlay: overlay::Overlay,
    /// The text of a shape that is being written.
    pub writing: Option<Box<writing::Writing>>,
    /// A table being typed with Tab and Enter.
    entry: Option<entry::Entry>,
    /// The cells that were selected when one of them began to be typed, if there were several.
    pub typed_over: Vec<Range>,
    /// The cell being written in: its own text is not seen under it, nor past it.
    pub under_field: Option<(usize, u32, u32)>,
    /// Columns widened by the program to fit a number: they can be widened again.
    grown: std::collections::HashSet<(usize, u32)>,
}
/// Side of an object's resize handle.
const HANDLE_SIZE: f32 = 9.;
mod paper;
mod beyond;
pub mod changes;
mod as_object;
pub mod cameras;
pub mod pages;
pub mod picked;
mod group;
pub mod places;
mod outline;
mod entry;
mod zoom;
mod looks;
pub use outline::OutlineButton;
type CondFormats = HashMap<(u32, u32), Option<spreadsheet::conditional::Effect>>;
type Spans = Vec<(u32, f64, f64)>;
/// Rows or columns that go together on the screen: a pane of the window, or a page.
struct Band {
    spans: Spans,
    /// What there is of the sheet at `at` on the screen.
    from: f64,
    at: f64,
    z: f64,
    e: f32,
    /// Where they are seen: from where, and how long.
    pane: (f32, f32),
}
impl Band {
    fn to(&self, p: f64) -> f32 {
        (((self.at + (p - self.from) * self.z) * self.e as f64).round() / self.e as f64) as f32
    }
}

/// Visible rows or columns: index, position and size in sheet pixels.
fn visible(e: &Axis, from: f64, len: f64, cap: u32) -> Spans {
    let mut v = vec![];
    if len <= 0. {
        return v;
    }
    let mut i = e.index(from, cap);
    while i < cap && v.len() < 5000 {
        let p = e.pos(i);
        if p >= from + len {
            break;
        }
        let t = e.size(i);
        if t > 0. {
            v.push((i, p, t));
            i += 1;
        } else {
            // Skips hidden runs in one go.
            let j = e.index(p, cap);
            if j <= i {
                i += 1;
                if e.size(i.min(cap - 1)) == 0. && e.pos(cap) <= p {
                    break;
                }
            } else {
                i = j;
            }
        }
    }
    v
}

struct Geo {
    header: (f32, f32),
    frozen: (u32, u32),
    /// On-screen size of the frozen area.
    fixed: (f32, f32),
    z: f32,
    /// Outline margin beside the row headers and above the column headers.
    margin: (f32, f32),
    /// Sheet position where the left and top panes start: 0 when frozen, their own
    /// scroll in a split window.
    begin: (f64, f64),
    /// Rows and columns the top and left panes can show: the frozen ones, or all.
    cap: (u32, u32),
}

/// The frame of the active cell with the sides that touch the edge of its pane moved in, where they
/// are seen: under the headers, or the line of the frozen ones, there was nothing left of them.
/// Lines go half to each side of where they are.
fn whole_frame([x, y, w, h]: Rect, pane: Rect, px: f32) -> Rect {
    let side = |a: f32, len: f32, p: f32, room: f32| {
        let (mut from, mut to) = (a, a + len);
        if (from - p).abs() <= 2. * px {
            from = p + 1.;
        }
        // The frozen line is drawn over the last pixel.
        if (to - p - room).abs() <= 2. * px {
            to = p + room - px - 1.;
        }
        (from, to - from)
    };
    let ((x, w), (y, h)) = (side(x, w, pane[0], pane[2]), side(y, h, pane[1], pane[3]));
    [x, y, w, h]
}
/// Room for a number with the letters another program has in place of these, which may be wider:
/// LibreOffice shows it as `###` if it does not fit.
/// How much the row and the column of the active cell are tinted.
pub const CROSS: f32 = 0.09;
const OTHER_LETTERS: f32 = 1.08;

impl SheetView {
    pub fn fresh(workbook: Workbook) -> Self {
        let est = workbook.sheets.iter().map(|h| State::new(h)).collect();
        let mut idx = workbook.active.min(workbook.sheets.len().saturating_sub(1));
        if workbook.sheets.get(idx).is_some_and(|h| h.hidden) {
            idx = workbook.sheets.iter().position(|h| !h.hidden).unwrap_or(idx);
        }
        let mut v = SheetView { writing: None, last_link: Default::default(), workbook, idx, group: vec![], est, matches: vec![], in_shapes: vec![], sought: None, everywhere: false, in_formulas: false, only: None, colors: false, cross: false, changes: Default::default(), which: 0, area: [0.; 4], e: 1., charts: HashMap::new(), turn: 0, letters: Default::default(), cameras: Default::default(), marking: false, slicers: Default::default(), timelines: Default::default(), effects: Default::default(), lookups: Default::default(), partial: false, marks: vec![], named: vec![], fill: None, edited: false, paper: false, wider: 1., buttons: vec![], outline_buttons: vec![], control_boxes: vec![], held: Default::default(), bboxes: vec![], selected: None, picked: Default::default(), places: Default::default(), found: Default::default(), ghost: None, graph: None, build_graph: false, spell: Default::default(), entry: None, typed_over: vec![], under_field: None, grown: Default::default(), division_tmp: None, overlay: Default::default() };
        for i in 0..v.est.len() {
            v.restore_position(i);
        }
        v
    }
    /// Positions the sheet where it was saved, if its data is already there.
    fn restore_position(&mut self, i: usize) {
        let h = &self.workbook.sheets[i];
        if !h.loaded {
            return;
        }
        let (f, c) = h.origin;
        let (mut y, mut x) = (h.height.pos(f) - h.height.pos(h.frozen.0), h.width.pos(c) - h.width.pos(h.frozen.1));
        // It never opens on an empty area.
        if f > h.used.0 || c > h.used.1 {
            (x, y) = (0., 0.);
        }
        let s = &mut self.est[i];
        s.zoom = h.zoom.clamp(0.25, 4.);
        s.paged = h.page_layout;
        s.panes = h.panes;
        s.place(h, if (x, y) == (0., 0.) { h.frozen } else { (f, c) });
        let first = (if y > 0. && x >= 0. { f } else { 0 }, if x > 0. { c } else { 0 });
        // What is typed goes where one was, unless that is not shown.
        let away = (f > h.used.0 || c > h.used.1) && h.origin != h.frozen;
        let cur = h.cursor.filter(|_| !away).unwrap_or(first);
        s.anchor = cur;
        s.cur = cur;
        s.others.clear();
    }
    /// Tells the workbook where one is, for saving it.
    pub fn tell_place(&mut self) {
        self.workbook.active = self.idx;
        let places = self.est.iter().take(self.workbook.sheets.len()).enumerate().map(|(i, s)| spreadsheet::place::Place {
            // The active cell: with a whole column selected, the other end is its last one.
            cursor: s.anchor,
            origin: self.origin(i),
            paged: s.paged,
            panes: self.panes(i),
        });
        self.workbook.places = places.collect();
    }
    /// Switches to a more complete version of the same workbook.
    pub fn update(&mut self, l: Workbook) {
        let before: Vec<bool> = self.workbook.sheets.iter().map(|h| h.loaded).collect();
        if l.sheets.len() != self.est.len() {
            *self = Self::fresh(l);
            return;
        }
        self.graph = None;
        self.settle();
        self.workbook = l;
        self.last_link.take();
        self.overlay = Default::default();
        self.edited = false;
        self.selected = None;
        self.marks.clear();
        self.named.clear();
        self.forget_effects();
        for (i, a) in before.into_iter().enumerate() {
            if !a {
                self.restore_position(i);
            }
        }
        self.charts.clear();
        self.cameras.changed();
        self.letters.clear();
        self.slicers.changed();
        self.timelines.changed();
    }
    /// The cells have changed, or are those of another sheet.
    fn forget_effects(&mut self) {
        self.effects.clear();
        self.lookups = Default::default();
    }
    /// Sheet names, for `after_edit`.
    pub fn names(&self) -> Vec<String> {
        self.workbook.sheets.iter().map(|h| h.name.clone()).collect()
    }
    /// Updates whatever depends on the workbook's content.
    pub fn after_edit(&mut self, before: &[String]) {
        self.edited = true;
        self.last_link.take();
        self.selected = None;
        self.overlay.invalidate();
        self.overlay.arrows.clear();
        self.forget_effects();
        self.charts.clear();
        self.cameras.changed();
        self.letters.clear();
        self.slicers.changed();
        self.timelines.changed();
        let now = self.names();
        if now != before {
            self.group.clear();
        }
        // Also when one has only changed places: each keeps its cursor, its scroll and its zoom.
        if now.len() != before.len() || now != before && now.iter().all(|n| before.contains(n)) {
            self.est = self.workbook.sheets.iter().map(|h| before.iter().position(|n| *n == h.name).and_then(|i| self.est.get(i).cloned()).unwrap_or_else(|| State::new(h))).collect();
            let i = before.get(self.idx).and_then(|n| now.iter().position(|x| x == n)).unwrap_or(self.idx);
            self.idx = i.min(now.len().saturating_sub(1));
        }
        if self.sheet().is_some_and(|h| h.hidden) {
            self.idx = self.workbook.sheets.iter().position(|h| !h.hidden).unwrap_or(0);
        }
        self.clamp_scroll();
    }
    /// On-screen place of a range. It may be outside the view.
    pub fn bbox(&self, r: Range) -> Rect {
        self.bbox_in(r, self.active_pane())
    }
    /// The same in one of the panes of a split window: top or not, left or not.
    fn bbox_in(&self, r: Range, first: (bool, bool)) -> Rect {
        let Some(h) = self.sheet() else { return [0.; 4] };
        let (g, s) = (self.geo(&h), &self.est[self.idx]);
        let z = g.z as f64;
        if let Some(p) = self.pages() {
            let axis = |e: &Axis, v: &page_view::Strips, a: u32, b: u32, begin: f32, d: f64| {
                let from = v.laid(e.pos(a));
                ((begin as f64 + (from - d) * z) as f32, ((v.laid_end(e.pos(b + 1)) - from).max(0.) * z) as f32)
            };
            let (x, w) = axis(&h.width, &p.cols, r.c0, r.c1, self.area[0] + g.header.0, s.x);
            let (y, a) = axis(&h.height, &p.rows, r.f0, r.f1, self.area[1] + g.header.1, s.y);
            return [x, y, w, a];
        }
        let axis = |e: &Axis, a: u32, b: u32, begin: f32, frozen: u32, fixed: f32, d: f64, own: Option<f64>| {
            let p = e.pos(a);
            let x = if let Some(from) = own { begin as f64 + (p - from) * z } else if a < frozen { begin as f64 + p * z } else { (begin + fixed) as f64 + (p - e.pos(frozen) - d) * z };
            (x as f32, ((e.pos(b + 1) - p) * z) as f32)
        };
        let (x, w) = axis(&h.width, r.c0, r.c1, self.area[0] + g.header.0, g.frozen.1, g.fixed.0, s.x, first.1.then_some(s.sx));
        let (y, a) = axis(&h.height, r.f0, r.f1, self.area[1] + g.header.1, g.frozen.0, g.fixed.1, s.y, first.0.then_some(s.sy));
        [x, y, w, a]
    }
    /// Cell area, without the headers.
    pub fn body(&self) -> Rect {
        let Some(h) = self.sheet() else { return self.area };
        let c = self.geo(&h).header;
        [self.area[0] + c.0, self.area[1] + c.1, self.area[2] - c.0, self.area[3] - c.1]
    }
    /// Column (or row) whose end edge is under the mouse, in the headers.
    pub fn border_at(&self, x: f32, y: f32) -> Option<(bool, u32)> {
        let c = self.body();
        if !inside(self.area, x, y) {
            return None;
        }
        let (rows, p) = if y < c[1] && x > c[0] {
            (false, x)
        } else if x < c[0] && y > c[1] {
            (true, y)
        } else {
            return None;
        };
        for d in [-4., 4.] {
            let q = if rows { self.place(x, y + d) } else { self.place(x + d, y) };
            let Some(i) = q.and_then(|q| if rows { q.0 } else { q.1 }) else { continue };
            let b = self.bbox_in(if rows { Range { f0: i, c0: 0, f1: i, c1: 0 } } else { Range { f0: 0, c0: i, f1: 0, c1: i } }, self.pane_at(x, y));
            let end = if rows { b[1] + b[3] } else { b[0] + b[2] };
            if (end - p).abs() <= 4. {
                return Some((rows, i));
            }
        }
        None
    }
    pub fn on_handle(&self, x: f32, y: f32) -> bool {
        let Some((r, _)) = self.selection() else { return false };
        if r.f1 - r.f0 == MAX_ROWS - 1 || r.c1 - r.c0 == MAX_COLS - 1 || self.multi() {
            return false;
        }
        let (b, c) = (self.bbox_in(r, self.pane_at(x, y)), self.body());
        // Less towards the inside of a cell seen from afar, which has to have where to click.
        let near = |p: f32, len: f32| p <= 5. && p >= -(len / 4.).min(5.);
        inside(c, x, y) && near(x - b[0] - b[2], b[2]) && near(y - b[1] - b[3], b[3])
    }
    /// Object under the mouse.
    pub fn object_at(&self, x: f32, y: f32) -> Option<usize> {
        if !inside(self.body(), x, y) {
            return None;
        }
        self.bboxes.iter().rev().find(|c| c.holds(x, y)).map(|c| c.1)
    }
    /// The chart under the mouse, also one inside a group.
    pub fn chart_at(&self, x: f32, y: f32) -> Option<spreadsheet::ChartAt> {
        let object = self.object_at(x, y)?;
        let h = self.workbook.sheets.get(self.idx)?;
        match &h.objects.get(object)?.content {
            Content::Chart(_) => Some(object.into()),
            Content::Group(v) => {
                let (b, _) = self.object_boxes(object).find(|b| inside(b.1, x, y))?;
                // From right to left the group is drawn the other way round in its box.
                let x = if h.rtl { 2. * b[0] + b[2] - x } else { x };
                let over = v.placed(b).enumerate().filter(|(_, (b, c))| matches!(&**c, Content::Chart(_)) && inside(*b, x, y)).last()?;
                Some(spreadsheet::ChartAt { object, member: Some(over.0) })
            }
            _ => None,
        }
    }
    /// Where object `i` is on screen, if it is in view.
    pub fn object_box(&self, i: usize) -> Option<Rect> {
        let pane = self.pane_body();
        let of = |own: bool| self.bboxes.iter().find(|c| c.1 == i && (!own || inside(pane, c.2[0] + c.2[2] / 2., c.2[1] + c.2[3] / 2.)));
        of(true).or_else(|| of(false)).map(|c| c.0)
    }
    /// The same in each part of the sheet where it is, and that part: one that is frozen covers the rest.
    pub fn object_boxes(&self, i: usize) -> impl Iterator<Item = (Rect, Rect)> + '_ {
        self.bboxes.iter().filter(move |c| c.1 == i).map(|c| (c.0, c.2))
    }
    /// Scrolls just enough for the object to be visible.
    pub fn reveal_object(&mut self, i: usize) {
        let Some(h) = self.sheet() else { return };
        let Some(o) = h.objects.get(i) else { return };
        self.reveal_box(&h, spreadsheet::objects::bbox(&h, &o.anchor));
    }
    /// The same for a box in pixels of the sheet.
    fn reveal_box(&mut self, h: &spreadsheet::Sheet, c: [f64; 4]) {
        let frozen = self.geo(h).frozen;
        for (vertical, a, len, begin) in [(false, c[0], c[2], h.width.pos(frozen.1)), (true, c[1], c[3], h.height.pos(frozen.0))] {
            let (pos, vis, _) = self.bar(vertical);
            let (a, len) = match self.pages() {
                Some(p) => {
                    let v = if vertical { &p.rows } else { &p.cols };
                    (v.laid(a), (v.laid_end(a + len) - v.laid(a)).max(0.))
                }
                None => (a - begin, len),
            };
            // What starts in the frozen part is always seen.
            if a >= 0. && (a < pos || a + len > pos + vis) {
                self.scroll_to(vertical, (a + len + 24. - vis).min(a - 12.).max(0.));
            }
        }
    }
    /// Width that just fits the contents of a column, in sheet pixels.
    pub fn autofit_width(&self, c: u32, f: &mut Fonts) -> f32 {
        let Some(h) = self.sheet() else { return 64. };
        let (mut w, l) = (0f32, &self.workbook);
        let mut measure = |x: &::spreadsheet::Cell| {
            let e = l.styles.style(x.style);
            let fu = l.styles.font(e);
            let face = f.find(&fu.name, fu.bold, fu.italic);
            let t = l.text(&h, x).formatted.text;
            let a = t.lines().take(50).map(|s| f.width(&face, s)).fold(0f32, f32::max);
            // A number that does not fit is not cut: it is not seen.
            let a = if l.text(&h, x).number.is_some() { a * OTHER_LETTERS } else { a };
            a * fu.size * 96. / 72. + 7. + e.indent as f32 * 9.
        };
        for (fi, x) in h.in_range(Range { f0: 0, c0: c, f1: MAX_ROWS - 1, c1: c }).filter(|x| x.1.kind != Kind::Blank).take(20_000) {
            if h.merged_at(fi, c).is_some_and(|m| m.c1 > m.c0) {
                continue;
            }
            w = w.max(measure(x));
        }
        // The titles of a filter, with room for their button.
        for (_, g) in filters(&h).filter(|(_, g)| c >= g.range.c0 && c <= g.range.c1) {
            if let Some(x) = h.cell(g.range.f0, c).filter(|x| x.kind != Kind::Blank) {
                w = w.max(measure(x) + FILTER_ROOM);
            }
        }
        if w == 0. { 64. } else { w.ceil().clamp(16., 1000.) }
    }
    pub fn choose(&mut self, r: Range) {
        self.leave_entry((r.f1, r.c1));
        if let Some(s) = self.est.get_mut(self.idx) {
            s.anchor = (r.f0, r.c0);
            s.cur = (r.f1, r.c1);
            s.others.clear();
        }
    }
    /// Chooses what has just been pasted: if it starts out of sight, it is seen from its first cell.
    pub fn choose_pasted(&mut self, r: Range) {
        self.choose(Range::single(r.f0, r.c0));
        self.focus();
        self.choose(r);
    }
    /// Several ranges at once, from the first one.
    pub fn choose_all(&mut self, mut v: Vec<Range>) {
        if v.is_empty() {
            return;
        }
        let first = v.remove(0);
        self.choose(first);
        if let Some(s) = self.est.get_mut(self.idx) {
            s.others = v;
        }
        self.focus();
    }
    pub fn sheet(&self) -> Option<Arc<Sheet>> {
        self.workbook.sheets.get(self.idx).cloned()
    }
    pub fn go_to_sheet(&mut self, i: usize) {
        if i < self.workbook.sheets.len() {
            self.leave_group(i);
            if i != self.idx {
                self.settle();
            }
            self.idx = i;
            self.selected = None;
            self.overlay.invalidate();
            self.forget_effects();
            self.charts.clear();
            self.letters.clear();
            self.slicers.changed();
        self.timelines.changed();
        }
    }
    pub fn adjacent_sheet(&mut self, d: i32) {
        let n = self.workbook.sheets.len() as i32;
        let mut i = self.idx as i32 + d;
        while i >= 0 && i < n {
            if !self.workbook.sheets[i as usize].hidden {
                return self.go_to_sheet(i as usize);
            }
            i += d;
        }
    }
    pub fn zoom(&self) -> f32 {
        self.est.get(self.idx).map_or(1., |e| e.zoom)
    }
    pub fn set_zoom(&mut self, z: f32) {
        if let Some(e) = self.est.get_mut(self.idx) {
            e.zoom = z.clamp(0.25, 4.);
        }
        self.clamp_scroll();
    }

    fn geo(&self, h: &Sheet) -> Geo {
        let z = self.zoom();
        let paged = self.is_paged();
        let s = &self.est[self.idx];
        let end = if h.division.0 > 0. && !paged { s.y.max(s.sy) } else { s.y } + self.area[3] as f64 / z as f64;
        let end = self.pages().map_or(end + h.height.pos(h.frozen.0), |p| p.rows.sheet(end));
        let digits = (h.height.index(end, MAX_ROWS) + 1).to_string().len().max(3);
        let margin = outline::margin(h, z);
        let mut header = ((digits as f32 * 7.5 + 12.) * z.max(0.7) + margin.0, 20. * z.max(0.7) + margin.1);
        if !h.headers {
            header = margin;
        }
        let mut frozen = if paged { (0, 0) } else { h.frozen };
        let mut fixed = ((h.width.pos(frozen.1) * z as f64) as f32, (h.height.pos(frozen.0) * z as f64) as f32);
        // Frozen panes that fill the window would make the rest impossible to see.
        if fixed.0 > (self.area[2] - header.0) * 0.8 {
            (frozen.1, fixed.0) = (0, 0.);
        }
        if fixed.1 > (self.area[3] - header.1) * 0.8 {
            (frozen.0, fixed.1) = (0, 0.);
        }
        let mut g = Geo { header, frozen, fixed, z, margin, begin: (0., 0.), cap: frozen };
        if !paged {
            self.split_geo(h, &mut g);
        }
        g
    }

    /// Position, visible part and total, in sheet pixels: of the pane in use, if there are several.
    pub fn bar(&self, vertical: bool) -> (f64, f64, f64) {
        let Some(h) = self.sheet() else { return (0., 1., 1.) };
        let g = self.geo(&h);
        let s = &self.est[self.idx];
        let (axis, pos, fixed_layout, in_use, cap, len) = if vertical {
            (&h.height, s.y, g.frozen.0, h.used.0, MAX_ROWS, self.area[3] - g.header.1 - g.fixed.1)
        } else {
            (&h.width, s.x, g.frozen.1, h.used.1, MAX_COLS, self.area[2] - g.header.0 - g.fixed.0)
        };
        let first = self.active_pane();
        let (pos, len) = match vertical {
            true if first.0 => (s.sy, g.fixed.1),
            false if first.1 => (s.sx, g.fixed.0),
            _ => (pos, len),
        };
        let vis = (len / g.z).max(1.) as f64;
        if let Some(p) = self.pages() {
            let v = if vertical { &p.rows } else { &p.cols };
            let last = h.objects.iter().map(|o| ends(o.anchor, &h, vertical, 1.).1).fold(axis.pos(in_use.min(cap)), f64::max);
            let total = (v.page_end(last) + vis * 0.6).max(pos + vis).min(v.end().max(vis));
            return (pos, vis, total.max(vis));
        }
        let begin = axis.pos(fixed_layout);
        let mut end = axis.pos(in_use.min(cap));
        for o in &h.objects {
            let (_, b) = ends(o.anchor, &h, vertical, 1.);
            end = end.max(b);
        }
        let sheet_extent = (axis.pos(cap) - begin).max(vis);
        let total = (end - begin + vis * 0.6).max(pos + vis).min(sheet_extent);
        (pos, vis, total.max(vis))
    }
    pub fn scroll_to(&mut self, vertical: bool, p: f64) {
        let (_, vis, total) = self.bar(vertical);
        self.put_scroll(vertical, p.clamp(0., (total - vis).max(0.)));
    }
    pub fn shift(&mut self, dx: f64, dy: f64) {
        let z = self.zoom() as f64;
        let (x, y) = (self.scrolled(false), self.scrolled(true));
        // As far as the sheet goes, not only what is written: in an empty one there is where to go too.
        for (vertical, p, d) in [(false, x, dx), (true, y, dy)] {
            if d > 0. {
                let end = self.sheet().map_or(0., |h| {
                    let (axis, frozen, cap) = if vertical { (&h.height, h.frozen.0, MAX_ROWS) } else { (&h.width, h.frozen.1, MAX_COLS) };
                    match self.pages() {
                        Some(p) => if vertical { p.rows.end() } else { p.cols.end() },
                        None => axis.pos(cap) - axis.pos(frozen),
                    }
                });
                let p = (p + d / z).min(end - self.bar(vertical).1).max(p);
                self.put_scroll(vertical, p);
            } else {
                self.scroll_to(vertical, p + d / z);
            }
        }
    }
    fn clamp_scroll(&mut self) {
        let was = self.active_pane();
        for first in [(!was.0, !was.1), was] {
            // The others, only if there are.
            if first == was || self.is_split() {
                self.use_pane(first);
                self.shift(0., 0.);
            }
        }
    }

    pub fn paint(&mut self, l: &mut Canvas, p: &mut Painter, f: &mut Fonts, area: Rect, e: f32, t: &Theme) {
        if std::mem::take(&mut self.build_graph) {
            self.graph = spreadsheet::recalc::prepare(&self.workbook);
        }
        self.area = area;
        self.e = e;
        self.forget_charts();
        self.partial = false;
        self.spell.start();
        self.letters.links.clear();
        self.buttons.clear();
        self.bboxes.clear();
        self.control_boxes.clear();
        self.forget_frames();
        if self.effects.len() > 100_000 {
            self.effects.clear();
        }
        let Some(h) = self.sheet() else { return };
        if self.is_paged() {
            self.lay_pages(&h, f);
            self.paint_pages(&h, l, p, f, t);
            self.partial |= self.spell.is_missing();
            return;
        }
        let g = self.geo(&h);
        let z = g.z as f64;
        let s = self.est[self.idx].clone();
        let mut o: Vec<Command> = vec![];
        let [ax, ay, aw, ah] = area;
        o.push(Command::Clip { x: ax, y: ay, w: aw, h: ah });
        o.push(Command::Rect { x: ax, y: ay, w: aw, h: ah, color: 0xFFFFFF });
        let (ox, oy) = (ax + g.header.0, ay + g.header.1);
        let (pf, pc) = (h.height.pos(g.frozen.0), h.width.pos(g.frozen.1));
        let rest = (aw - g.header.0 - g.fixed.0, ah - g.header.1 - g.fixed.1);
        let ff = visible(&h.height, g.begin.1, g.fixed.1 as f64 / z, g.cap.0);
        let fc = visible(&h.width, g.begin.0, g.fixed.0 as f64 / z, g.cap.1);
        let mf = visible(&h.height, pf + s.y, rest.1 as f64 / z, MAX_ROWS);
        let mc = visible(&h.width, pc + s.x, rest.0 as f64 / z, MAX_COLS);
        // On-screen origin of the sheet's position 0, for each area.
        let red = |v: f64| ((v * e as f64).round() / e as f64) as f32;
        let y_of = |fixed_layout: bool, p: f64| red(oy as f64 + if fixed_layout { (p - g.begin.1) * z } else { g.fixed.1 as f64 + (p - pf - s.y) * z });
        let x_of = |fixed_layout: bool, p: f64| red(ox as f64 + if fixed_layout { (p - g.begin.0) * z } else { g.fixed.0 as f64 + (p - pc - s.x) * z });
        for (vf, vc, kf, kc) in [(&mf, &mc, false, false), (&ff, &mc, true, false), (&mf, &fc, false, true), (&ff, &fc, true, true)] {
            if vf.is_empty() || vc.is_empty() {
                continue;
            }
            let area = [
                ox + if kc { 0. } else { g.fixed.0 },
                oy + if kf { 0. } else { g.fixed.1 },
                if kc { g.fixed.0 } else { rest.0 },
                if kf { g.fixed.1 } else { rest.1 },
            ];
            o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
            self.area(&h, vf, vc, &|p| x_of(kc, p), &|p| y_of(kf, p), g.z, f, &mut o, t);
            o.push(Command::EndClip);
        }
        // Separator of the frozen area, or the bars of a split window.
        self.paint_split_bars(&g, &mut o);
        if g.fixed.0 > 0. {
            let x = ox + g.fixed.0;
            o.push(Command::Rect { x: x - 1. / e, y: ay, w: 1. / e, h: ah, color: 0x9AA0A6 });
        }
        if g.fixed.1 > 0. {
            let y = oy + g.fixed.1;
            o.push(Command::Rect { x: ax, y: y - 1. / e, w: aw, h: 1. / e, color: 0x9AA0A6 });
        }
        let rows = [Band { spans: ff, from: g.begin.1, at: oy as f64, z, e, pane: (oy, g.fixed.1) }, Band { spans: mf, from: pf + s.y, at: oy as f64 + g.fixed.1 as f64, z, e, pane: (oy + g.fixed.1, rest.1) }];
        let cols = [Band { spans: fc, from: g.begin.0, at: ox as f64, z, e, pane: (ox, g.fixed.0) }, Band { spans: mc, from: pc + s.x, at: ox as f64 + g.fixed.0 as f64, z, e, pane: (ox + g.fixed.0, rest.0) }];
        if h.headers {
            self.headers(&g, &s, &rows, &cols, f, &mut o, t);
        }
        self.paint_outline(&h, &g, &rows, &cols, f, &mut o, t);
        o.push(Command::EndClip);
        self.partial |= self.spell.is_missing();
        if h.rtl {
            mirror::commands(&mut o, area);
            self.mirror_buttons();
        }
        p.paint(l, &o, e, 0., 0.);
    }

    #[allow(clippy::too_many_arguments)]
    fn headers(&self, g: &Geo, s: &State, rows: &[Band], cols: &[Band], f: &mut Fonts, o: &mut Vec<Command>, t: &Theme) {
        let [ax, ay, aw, ah] = self.area;
        let (cw, ch) = g.header;
        let px = 1. / self.e;
        let chosen = self.header_spans(s);
        let within = |v: &[(u32, u32)], i: u32| v.get(v.partition_point(|x| x.1 < i)).is_some_and(|x| x.0 <= i);
        let face = f.find("Carlito", false, false);
        let size = 13. * g.z.max(0.7);
        o.push(Command::Rect { x: ax, y: ay, w: aw, h: ch, color: t.bar });
        o.push(Command::Rect { x: ax, y: ay, w: cw, h: ah, color: t.bar });
        let mut single = |o: &mut Vec<Command>, c: Rect, text: String, marked: bool, column: bool| {
            let [x, y, w, h] = c;
            if marked {
                o.push(Command::Rect { x, y, w, h, color: t.active_header });
            }
            let shape = f.shape_text(&face, &text);
            let an = shape.width * size;
            if an <= w + 2. && h > size * 0.6 {
                let base = y + h / 2. + face.x_height * size * 0.65;
                o.push(Command::Text { x: x + (w - an) / 2., y: base, size, color: t.text, shape, rotation: 0. });
            }
            o.push(if column {
                Command::Rect { x: x + w - px, y, w: px, h, color: t.line }
            } else {
                Command::Rect { x, y: y + h - px, w, h: px, color: t.line }
            });
        };
        for k in cols {
            o.push(Command::Clip { x: k.pane.0, y: ay, w: k.pane.1, h: ch });
            for (c, p, q) in &k.spans {
                let (a, b) = (k.to(*p), k.to(p + q));
                single(o, [a, ay + g.margin.1, b - a, ch - g.margin.1], spreadsheet::r1c1::column(*c), within(&chosen.1, *c), true);
            }
            o.push(Command::EndClip);
        }
        for k in rows {
            o.push(Command::Clip { x: ax, y: k.pane.0, w: cw, h: k.pane.1 });
            for (n, p, q) in &k.spans {
                let (a, b) = (k.to(*p), k.to(p + q));
                single(o, [ax + g.margin.0, a, cw - g.margin.0, b - a], (n + 1).to_string(), within(&chosen.0, *n), false);
            }
            o.push(Command::EndClip);
        }
        o.push(Command::Rect { x: ax, y: ay + ch - px, w: aw, h: px, color: t.line });
        o.push(Command::Rect { x: ax + cw - px, y: ay, w: px, h: ah, color: t.line });
    }

    #[allow(clippy::too_many_arguments)]
    fn area(&mut self, h: &Arc<Sheet>, vf: &Spans, vc: &Spans, xd: &dyn Fn(f64) -> f32, yd: &dyn Fn(f64) -> f32, z: f32, f: &mut Fonts, o: &mut Vec<Command>, t: &Theme) {
        let px = 1. / self.e;
        // Whole pages on paper, a pane of the window on screen.
        let pane = match o.last() {
            Some(Command::Clip { x, y, w, h }) => [*x, *y, *w, *h],
            _ => self.area,
        };
        let vis = Range { f0: vf[0].0, c0: vc[0].0, f1: vf[vf.len() - 1].0, c1: vc[vc.len() - 1].0 };
        let bbox = |r: &Range| {
            let (x0, y0) = (xd(h.width.pos(r.c0)), yd(h.height.pos(r.f0)));
            [x0, y0, xd(h.width.pos(r.c1 + 1)) - x0, yd(h.height.pos(r.f1 + 1)) - y0]
        };
        let (x0, y0) = (xd(vc[0].1), yd(vf[0].1));
        let (x1, y1) = (xd(vc[vc.len() - 1].1 + vc[vc.len() - 1].2), yd(vf[vf.len() - 1].1 + vf[vf.len() - 1].2));
        let paper = self.paper;
        let gridlines = if paper && !self.cameras.alone { h.print.gridlines } else { h.gridlines };
        if gridlines {
            for (_, p, q) in vf {
                o.push(Command::Rect { x: x0, y: yd(p + q) - px, w: x1 - x0, h: px, color: 0xE1E1E1 });
            }
            for (_, p, q) in vc {
                o.push(Command::Rect { x: xd(p + q) - px, y: y0, w: px, h: y1 - y0, color: 0xE1E1E1 });
            }
        }
        let comb: Vec<Range> =
            h.merged.iter().filter(|r| r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0).copied().collect();
        let in_merge = |f, c| comb.iter().find(|r| r.contains(f, c)).copied();
        let l = self.workbook.clone();
        let idx = self.idx;
        // A rule may look at thousands of cells: what is computed is kept, and what there is no time
        // to compute in this frame is left for the next one.
        let (done, is_missing) = (RefCell::new(std::mem::take(&mut self.effects)), StdCell::new(false));
        let lookups = std::mem::take(&mut self.lookups);
        let start = Instant::now();
        let effect = |f: u32, c: u32| {
            if h.conditional.is_empty() {
                return None;
            }
            if let Some(e) = done.borrow().get(&(f, c)) {
                return e.clone();
            }
            if !paper && start.elapsed() > Duration::from_millis(25) {
                is_missing.set(true);
                return None;
            }
            let e = spreadsheet::conditional::effect_with(&l, h, f, c, Some(&lookups));
            done.borrow_mut().insert((f, c), e.clone());
            e
        };
        // Backgrounds.
        let paint_fill = |fi: u32, c: u32, b: Rect, o: &mut Vec<Command>, force: bool| {
            let ef = effect(fi, c);
            let ruled = ef.as_ref().and_then(|e| e.dxf.fill);
            let style = l.styles.style(h.style(fi, c));
            let color = ruled.or(style.fill).or_else(|| table(&l, h, fi, c).and_then(|t| t.fill));
            let fancy = style.fancy.as_deref().filter(|_| ruled.is_none());
            if fancy.is_some_and(|f| paint_fancy(o, f, [b[0] - px, b[1] - px, b[2] + px, b[3] + px], z, (xd(0.), yd(0.)))) {
            } else if let Some(color) = color.or(force.then_some(0xFFFFFF)) {
                o.push(Command::Rect { x: b[0] - px, y: b[1] - px, w: b[2] + px, h: b[3] + px, color });
            }
            if let Some(m) = ef.as_ref().and_then(|e| e.bar) {
                decorations::data_bar(o, &m, b, px);
            }
            if let Some((k, i)) = ef.and_then(|e| e.icon) {
                let k0 = o.len();
                decorations::icon(o, k, i, b, px);
                if h.rtl {
                    // The picture itself is not turned over.
                    let side = (b[3] - 4. * px).min(b[2] - 4. * px).min(20. * px);
                    mirror::commands(&mut o[k0..], [b[0] + 2. * px, 0., side, 0.]);
                }
            }
            if let Some(m) = h.sparklines.is_empty().then_some(None).unwrap_or_else(|| h.sparkline(fi, c)) {
                decorations::sparkline(o, &l, idx, m, b, px, z);
            }
        };
        for (fi, p, q) in vf {
            let (y, y2) = (yd(*p), yd(p + q));
            for (c, p, q) in vc {
                if comb.is_empty() || in_merge(*fi, *c).is_none() {
                    let x = xd(*p);
                    paint_fill(*fi, *c, [x, y, xd(p + q) - x, y2 - y], o, false);
                }
            }
        }
        for r in &comb {
            let mut b = bbox(r);
            if gridlines {
                b[2] -= px;
                b[3] -= px;
            }
            paint_fill(r.f0, r.c0, b, o, true);
        }
        self.paint_under(h, &vis, xd, yd, z, f, o);
        // The titles of filtered columns leave room for the button.
        let headers: Vec<Range> = if paper { vec![] } else { filters(h).map(|x| x.1.range).filter(|r| r.f0 >= vis.f0 && r.f0 <= vis.f1).collect() };
        let button = |f: u32, c: u32, b: Rect| if headers.iter().any(|r| r.f0 == f && c >= r.c0 && c <= r.c1) { button_side(b, z).map_or(0., |k| k + 2.) } else { 0. };
        // Texts. Also those of neighbouring cells outside the view that overflow into it.
        for (fi, p, q) in vf {
            let (y, y2) = (yd(*p), yd(p + q));
            let v = h.row(*fi);
            let full = |x: &&Cell| x.kind != Kind::Blank;
            let a = v.partition_point(|x| (x.col as u32) < vis.c0);
            let b = v.partition_point(|x| x.col as u32 <= vis.c1);
            let left = v[..a].iter().rev().find(full);
            let right = v[b..].iter().find(full);
            let mut inside: Vec<&Cell> = left.into_iter().chain(v[a..b].iter().filter(full)).chain(right).collect();
            inside.retain(|x| in_merge(*fi, x.col as u32).is_none());
            for x in &inside {
                let c = x.col as u32;
                let w = h.width.size(c);
                if w <= 0. {
                    continue;
                }
                let p = h.width.pos(c);
                let (bx, bx2) = (xd(p), xd(p + w));
                let i = v.partition_point(|y| (y.col as u32) < c);
                let next = v[i + 1..].iter().find(full).map_or(f32::INFINITY, |n| xd(h.width.pos(n.col as u32)));
                let ant = v[..i].iter().rev().find(full).map_or(f32::NEG_INFINITY, |n| xd(h.width.pos(n.col as u32 + 1)));
                let b = [bx, y, bx2 - bx, y2 - y];
                self.cell(h, *fi, x, b, (ant, next), button(*fi, c, b), z, effect(*fi, c), f, o);
            }
        }
        for r in &comb {
            if let Some(x) = h.cell(r.f0, r.c0).filter(|x| x.kind != Kind::Blank) {
                let b = bbox(r);
                let room = if r.c0 == r.c1 { button(r.f0, r.c0, b) } else { 0. };
                self.cell(h, r.f0, x, b, (b[0], b[0] + b[2]), room, z, effect(r.f0, r.c0), f, o);
            }
        }
        // Borders.
        for (fi, p, q) in vf {
            let (y, y2) = (yd(*p), yd(p + q));
            for (c, p, q) in vc {
                let e = l.styles.style(h.style(*fi, *c));
                let ef = effect(*fi, *c).and_then(|e| e.dxf.border);
                let b = ef.as_ref().unwrap_or_else(|| l.styles.border(e));
                let tb = table(&l, h, *fi, *c).filter(|t| t.borders.iter().any(Option::is_some));
                if tb.is_none() && b.left.is_none() && b.right.is_none() && b.up.is_none() && b.bottom.is_none() && b.diag.is_none() {
                    continue;
                }
                let (x, x2) = (xd(*p), xd(p + q));
                let m = if comb.is_empty() { None } else { in_merge(*fi, *c) };
                let border = |k: bool| m.is_none() || k;
                let (x, x2, y, y2) = (x - px / 2., x2 - px / 2., y - px / 2., y2 - px / 2.);
                if let Some(t) = tb {
                    let [left, right, up, down] = t.borders;
                    for (side, own, a, z) in [(left, &b.left, (x, y), (x, y2)), (right, &b.right, (x2, y), (x2, y2)), (up, &b.up, (x, y), (x2, y)), (down, &b.bottom, (x, y2), (x2, y2))] {
                        if own.is_none() && side.is_some() {
                            stroke(o, &side, a, z, px);
                        }
                    }
                }
                if border(m.is_some_and(|m| m.c0 == *c)) {
                    stroke(o, &b.left, (x, y), (x, y2), px);
                }
                if border(m.is_some_and(|m| m.c1 == *c)) {
                    stroke(o, &b.right, (x2, y), (x2, y2), px);
                }
                if border(m.is_some_and(|m| m.f0 == *fi)) {
                    stroke(o, &b.up, (x, y), (x2, y), px);
                }
                if border(m.is_some_and(|m| m.f1 == *fi)) {
                    stroke(o, &b.bottom, (x, y2), (x2, y2), px);
                }
                if m.is_none() && b.diag_down {
                    stroke(o, &b.diag, (x, y), (x2, y2), px);
                }
                if m.is_none() && b.diag_up {
                    stroke(o, &b.diag, (x, y2), (x2, y), px);
                }
            }
        }
        self.effects = done.into_inner();
        self.lookups = lookups;
        self.partial |= is_missing.get();
        // Search results.
        let a = self.matches.partition_point(|x| (x.0, x.1) < (self.idx, vis.f0));
        let b = self.matches.partition_point(|x| (x.0, x.1) <= (self.idx, vis.f1));
        let current = if a < b { self.current_hit() } else { None };
        for (i, fi, c) in self.matches[a..b].iter().filter(|x| x.2 >= vis.c0 && x.2 <= vis.c1) {
            let b = bbox(&in_merge(*fi, *c).unwrap_or(Range { f0: *fi, c0: *c, f1: *fi, c1: *c }));
            let color = if current == Some(hits::Hit::Cell(*i, *fi, *c)) { 0xFF8C00 } else { 0xFFE000 };
            o.push(Command::Overlay { x: b[0], y: b[1], w: b[2], h: b[3], color, alpha: 0.3 });
            o.extend(frame(b[0], b[1], b[2] - px, b[3] - px, 1.5, color));
        }
        // On paper, also what comes out of the shapes and the comments that are printed there.
        let beyond = if paper && !self.cameras.alone { self.beyond(h, self.wider, f) } else { Default::default() };
        // Objects.
        for (i, ob) in h.objects.iter().enumerate().filter(|o| !o.1.hidden) {
            let ((a, b), (c, d)) = (ends(ob.anchor, h, false, self.wider), ends(ob.anchor, h, true, 1.));
            let (x, y) = (xd(a), yd(c));
            let (w, hh) = (xd(b) - x, yd(d) - y);
            // As the sheet has it: from right to left it leans to the other side there.
            let turn = ob.content.turn().unwrap_or(0.) * if h.rtl { -1. } else { 1. };
            let mut s = around_turned([x, y, w, hh], turn);
            if let Some([a, c, w, t]) = beyond.of(i) {
                let (x, y, right, bottom) = (xd(a), yd(c), xd(a + w), yd(c + t));
                let (x, y) = (x.min(s[0]), y.min(s[1]));
                s = [x, y, right.max(s[0] + s[2]) - x, bottom.max(s[1] + s[3]) - y];
            }
            if s[0] > x1 || s[1] > y1 || s[0] + s[2] < x0 || s[1] + s[3] < y0 || (w < 1. || hh < 1.) && !is_flat_line(ob, h) {
                continue;
            }
            let k0 = o.len();
            self.marking = !paper && !ob.is_art();
            let seen = (self.spell.seen_in_shapes.borrow().len(), self.letters.links.len());
            self.object(i, &ob.content, [x, y, w, hh], z, f, o);
            self.marking = false;
            if h.rtl {
                let words = &mut self.spell.seen_in_shapes.borrow_mut()[seen.0..];
                let all = words.iter_mut().map(|s| &mut s.0).chain(self.letters.links[seen.1..].iter_mut().map(|l| &mut l.corners));
                all.flatten().for_each(|p| p.0 = 2. * x + w - p.0);
                mirror::commands(&mut o[k0..], [x, y, w, hh]);
            }
            if !paper {
                if let Some(now) = self.hit_object(i) {
                    o.extend(frame(x, y, w, hh, 1.5, if now { 0xFF8C00 } else { 0xFFE000 }));
                }
                self.bboxes.push(Placed([x, y, w, hh], i, pane, turn));
            }
        }
        for (k, c) in h.controls.iter().enumerate().filter(|c| c.1.printed || !paper) {
            let a = spreadsheet::controls::anchor(c);
            let ((a, b), (c0, d)) = (ends(a, h, false, self.wider), ends(a, h, true, 1.));
            let (x, y) = (xd(a), yd(c0));
            let (w, hh) = (xd(b) - x, yd(d) - y);
            if x > x1 || y > y1 || x + w < x0 || y + hh < y0 || w < 2. || hh < 2. {
                continue;
            }
            let k0 = o.len();
            self.paint_control(k, c, [x, y, w, hh], z, f, o);
            if h.rtl {
                mirror::commands(&mut o[k0..], [x, y, w, hh]);
            }
            if !paper {
                self.control_boxes.push(Placed([x, y, w, hh], k, pane, 0.));
                self.paint_held(k, [x, y, w, hh], o, t);
            }
        }
        if paper {
            return self.paint_notes(h, &beyond, xd, yd, [x0, y0, x1, y1], z, f, o);
        }
        self.paint_picks(h, xd, yd, [x0, y0, x1, y1], o, t);
        if let Some([x, y, w, hh]) = self.ghost {
            o.push(Command::Overlay { x, y, w, h: hh, color: t.accent, alpha: 0.12 });
            o.extend(frame(x, y, w, hh, 1.5, t.accent));
        }
        // The numbers kept as texts, in green and at the other end.
        for (fi, top, tall) in vf {
            let v = h.row(*fi);
            let v = &v[v.partition_point(|x| (x.col as u32) < vis.c0)..];
            for x in v.iter().take_while(|x| x.col as u32 <= vis.c1).filter(|x| l.number_as_text(h, *fi, x)) {
                let c = x.col as u32;
                let b = match (in_merge(*fi, c), vc.binary_search_by_key(&c, |v| v.0)) {
                    (None, Ok(i)) => [xd(vc[i].1), yd(*top), vc[i].2 as f32 * z, *tall as f32 * z],
                    (m, _) => bbox(&m.unwrap_or(Range::single(*fi, c))),
                };
                let (x, y, k) = (b[0], b[1], (6. * z).min(b[2]).min(b[3]));
                // By lines: there may be one in each row, and a polygon costs far more to draw.
                let n = (k / px).round() as usize;
                o.extend((0..n).map(|i| Command::Rect { x, y: y + i as f32 * px, w: (n - i) as f32 * px, h: px, color: 0x1E8E3E }));
            }
        }
        for (p, _) in h.comments.range((vis.f0, 0)..=(vis.f1, u32::MAX)).filter(|x| x.0.1 >= vis.c0 && x.0.1 <= vis.c1) {
            let b = bbox(&in_merge(p.0, p.1).unwrap_or(Range::single(p.0, p.1)));
            let (x, y, k) = (b[0] + b[2] - px, b[1], (7. * z).min(b[2]).min(b[3]));
            // The notes, in red; those with answers, in another colour, and grey once resolved.
            let color = h.threads.get(p).map_or(0xE02B20, |t| if t.done { 0x909090 } else { 0x7A4FD0 });
            o.push(Command::Polygon { points: vec![(x - k, y), (x, y), (x, y + k)], color });
        }
        self.paint_changes(h, &vis, &changes::Pane { rows: vf, cols: vc, bbox: &bbox, x: &xd, y: &yd, edges: [x0, y0, x1, y1], px, z }, o);
        for (tag, g) in filters(h).filter(|(_, g)| g.range.f0 >= vis.f0 && g.range.f0 <= vis.f1) {
            for c in g.range.c0.max(vis.c0)..=g.range.c1.min(vis.c1) {
                let b = bbox(&in_merge(g.range.f0, c).unwrap_or(Range::single(g.range.f0, c)));
                let Some(k) = button_side(b, z).filter(|_| h.width.size(c) > 0.) else { continue };
                let q = [b[0] + b[2] - k - 2., b[1] + b[3] - k - 2., k, k];
                let active = g.uses(c);
                o.push(Command::Rect { x: q[0], y: q[1], w: k, h: k, color: if active { t.accent } else { 0xF3F4F6 } });
                o.extend(frame(q[0], q[1], k, k, px, if active { t.accent } else { 0x9AA0A6 }));
                let (x, y, u) = (q[0] + k / 2., q[1] + k / 2., k * 0.24);
                // Arrow, or funnel if the column is filtered.
                let points = if active { vec![(x - u, y - u), (x + u, y - u), (x + u * 0.3, y + u * 0.1), (x + u * 0.3, y + u * 1.2), (x - u * 0.3, y + u * 0.9), (x - u * 0.3, y + u * 0.1)] } else { vec![(x - u, y - u * 0.5), (x + u, y - u * 0.5), (x, y + u * 0.7)] };
                o.push(Command::Polygon { points, color: if active { 0xFFFFFF } else { 0x4B5058 } });
                let [cx, cy, cw, ch] = self.body();
                if q[0] >= cx && q[1] >= cy && q[0] + k <= cx + cw && q[1] + k <= cy + ch {
                    self.buttons.push((q, c | tag));
                }
            }
        }
        self.paint_overlay(h, &vis, xd, yd, z, o);
        // Selection.
        let s = &self.est[self.idx];
        let r = self.extend(h, range(s));
        if self.cross {
            let c = bbox(&in_merge(s.cur.0, s.cur.1).unwrap_or(Range::single(s.cur.0, s.cur.1)));
            for b in [[x0, c[1], x1 - x0, c[3]], [c[0], y0, c[2], y1 - y0]] {
                o.push(Command::Overlay { x: b[0], y: b[1], w: b[2], h: b[3], color: t.accent, alpha: CROSS });
            }
        }
        let several = !s.others.is_empty();
        if several {
            self.paint_ranges(h, vis, r, &bbox, px, o, t);
        }
        if r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0 {
            let b = bbox(&r);
            if !several && (r.f0 != r.f1 || r.c0 != r.c1) {
                o.push(Command::Overlay { x: b[0], y: b[1], w: b[2], h: b[3], color: t.accent, alpha: 0.14 });
            }
            let q = whole_frame([b[0] - px, b[1] - px, b[2] + px, b[3] + px], pane, px);
            o.extend(frame(q[0], q[1], q[2], q[3], 2., t.accent));
            if !several {
                o.push(Command::Rect { x: b[0] + b[2] - 4., y: b[1] + b[3] - 4., w: 7., h: 7., color: 0xFFFFFF });
                o.push(Command::Rect { x: b[0] + b[2] - 3., y: b[1] + b[3] - 3., w: 6., h: 6., color: t.accent });
            }
        }
        // The array the active cell is part of.
        if let Some(r) = h.array(s.cur.0, s.cur.1).map(|a| a.range).filter(|r| !r.is_single() && r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0) {
            let b = bbox(&r);
            o.extend(frame(b[0] - px, b[1] - px, b[2] + px, b[3] + px, px.max(1.), t.accent));
        }
        for (r, color) in self.named.iter().copied().filter(|(r, _)| r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0) {
            let b = bbox(&r);
            o.push(Command::Overlay { x: b[0], y: b[1], w: b[2], h: b[3], color, alpha: 0.08 });
            o.extend(frame(b[0], b[1], b[2] - px, b[3] - px, 1.5, color));
        }
        for (r, color) in self.marks.iter().copied().chain(self.fill.map(|r| (r, t.accent))) {
            if r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0 {
                let b = bbox(&r);
                let (x, y, x2, y2) = (b[0], b[1], b[0] + b[2] - px, b[1] + b[3] - px);
                for (a, b) in [((x, y), (x2, y)), ((x, y2), (x2, y2)), ((x, y), (x, y2)), ((x2, y), (x2, y2))] {
                    o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 2., color, dash: Dash::Dashed });
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cell(&self, h: &Sheet, fi: u32, c: &Cell, b: Rect, mut lim: (f32, f32), button: f32, z: f32, ef: Option<spreadsheet::conditional::Effect>, f: &mut Fonts, o: &mut Vec<Command>) {
        if !self.paper && self.under_field == Some((self.idx, fi, c.col as u32)) {
            return;
        }
        if matches!(c.kind, Kind::Bool | Kind::Error) && self.in_cell(h, c, b, z, ef.as_ref().and_then(|e| e.dxf.color), o) {
            return;
        }
        let l = &self.workbook;
        let est = l.styles.style(c.style);
        let fu = l.styles.font(est);
        let mut tc = l.text(h, c);
        if h.show_formulas && c.formula {
            // As text: at the left and whole.
            tc = spreadsheet::CellText { formatted: ooxml::format::Formatted { text: spreadsheet::r1c1::shown(l.edit_text(h, fi, c.col as u32), (fi, c.col as u32)), ..Default::default() }, align: HAlign::Left, number: None };
        }
        let mut text = tc.formatted.text;
        if text.is_empty() || !h.zeros && tc.number == Some(0.) {
            return;
        }
        if ef.as_ref().is_some_and(|e| e.no_value) {
            return;
        }
        let dxf = ef.map(|e| e.dxf);
        let tab = table(l, h, fi, c.col as u32);
        let color = tc.formatted.color.or(dxf.as_ref().and_then(|d| d.color)).or(fu.color.filter(|c| *c != 0 || tab.is_none())).or(tab.as_ref().and_then(|t| t.color)).unwrap_or(0);
        // As LibreOffice does: formulas in green, numbers in blue and the rest in black.
        let color = match () {
            _ if !self.colors || self.paper => color,
            _ if c.formula => 0x006400,
            _ if tc.number.is_some() => 0x0000FF,
            _ => 0,
        };
        let pt = |p: f32| p * 96. / 72. * z;
        let bold = dxf.as_ref().and_then(|d| d.bold).unwrap_or(fu.bold || tab.is_some_and(|t| t.bold));
        let italic = dxf.as_ref().and_then(|d| d.italic).unwrap_or(fu.italic);
        let face = f.find(&fu.name, bold, italic);
        let mut base = Run {
            text: String::new(),
            face,
            size: pt(fu.size),
            color,
            underline: dxf.as_ref().and_then(|d| d.underline).unwrap_or(fu.underline && !fu.accounting),
            strike: dxf.as_ref().and_then(|d| d.strike).unwrap_or(fu.strike),
            rise: 0.,
        };
        if fu.position != 0 {
            base.size *= 0.65;
            base.rise = if fu.position > 0 { 0.5 } else { -0.2 };
        }
        let pad = 2.5 * z;
        let indent = est.indent as f32 * 9. * z;
        // The text stops where the button of the filter begins, unless a number would not fit.
        let whole = b;
        let mut b = b;
        let room = b[2] - button;
        if button > 0. && est.rotation == 0 && room > 2. * button.min(12.) && (tc.number.is_none() || f.width(&base.face, &text) * base.size <= room - pad - indent) {
            b[2] = room;
            lim.1 = lim.1.min(b[0] + room);
        }
        let mut width = (b[2] - 2. * pad - indent).max(1.);
        // As it is seen: numbers on the right, and text on the side where it begins.
        let align = match est.h {
            HAlign::General if est.rotation != 0 && tc.number.is_none() => HAlign::Left,
            HAlign::General if tc.number.is_none() && render::bidi::starts_rtl(&text) => HAlign::Right,
            // Of an error that does not fit, how it begins.
            HAlign::General if c.kind == Kind::Error && f.width(&base.face, &text) * base.size > width => HAlign::Left,
            HAlign::General => tc.align,
            a => a,
        };
        // A right-to-left sheet is mirrored afterwards.
        let align = match align {
            HAlign::Left if h.rtl => HAlign::Right,
            HAlign::Right if h.rtl => HAlign::Left,
            a => a,
        };
        let mut shape = None;
        if tc.number.is_some() && est.rotation == 0 {
            let fmt = l.styles.format(c.style);
            let s = f.shape_text(&base.face, &text);
            if s.width * base.size <= width + pad {
                shape = Some(s);
            }
            if shape.is_none() && !est.shrink {
                // A number does not overflow: it is rounded or shown as hash marks.
                let v = tc.number.unwrap_or(0.);
                let short = fmt.is_general().then(|| (1..15).rev().map(|n| ooxml::format::general(v, n)).find(|s| f.width(&base.face, s) * base.size <= width + pad)).flatten();
                text = short.unwrap_or_else(|| {
                    let u = f.width(&base.face, "#") * base.size;
                    "#".repeat(((width + pad) / u.max(0.1)).floor().clamp(1., 400.) as usize)
                });
            } else if let Some((i, ch)) = tc.formatted.fill.filter(|r| text.is_char_boundary(r.0)) {
                // Accounting format: symbol on one side and figure on the other.
                let (a, d) = text.split_at(i);
                let (fa, fd) = (f.shape_text(&base.face, a), f.shape_text(&base.face, d));
                let y = self.baseline_y(est.v, b, &base);
                let x = b[0] + pad;
                let xd = b[0] + b[2] - pad - fd.width * base.size;
                let stub = xd - x - fa.width * base.size;
                let w = f.width(&base.face, &ch.to_string()) * base.size;
                if ch != ' ' && w > 0. && stub > w {
                    let r = f.shape_text(&base.face, &ch.to_string().repeat((stub / w).min(400.) as usize));
                    o.push(Command::Text { x: x + fa.width * base.size, y, size: base.size, color, shape: r, rotation: 0. });
                }
                let fa_width = fa.width * base.size;
                o.push(Command::Text { x, y, size: base.size, color, shape: fa, rotation: 0. });
                let right = xd + fd.width * base.size;
                o.push(Command::Text { x: xd, y, size: base.size, color, shape: fd, rotation: 0. });
                if fu.underline || base.underline {
                    underlines(o, fu, (x, right), y, base.size, color, true);
                }
                if base.strike {
                    o.extend([(x, x + fa_width), (xd, right)].map(|x| strike(x, y, base.size, color)));
                }
                return;
            }
        }
        if align == HAlign::Fill && est.rotation == 0 && !text.contains('\n') {
            // As many times as it fits whole.
            let w = shape.as_ref().map_or_else(|| f.width(&base.face, &text), |s| s.width) * base.size;
            let times = if w > 0. { (width / w).min((2000 / text.len()) as f32) as usize } else { 0 };
            if times > 1 {
                (text, shape) = (text.repeat(times), None);
            }
            lim = (b[0], b[0] + b[2]);
        }
        let wraps = tc.number.is_none() && (est.wrap_text || align == HAlign::Justify);
        let marks = (est.rotation == 0 && !self.paper && !c.formula && matches!(c.kind, Kind::SharedStr | Kind::Inline) && !h.pivots().iter().any(|r| r.contains(fi, c.col as u32))).then(|| self.spell.marks(l.raw(h, c))).flatten();
        // Nearly every cell of a sheet: one line of one run with nothing else, drawn as the general way
        // below would, without making the lines and runs that it needs.
        let simple = est.rotation == 0 && b[2] == whole[2] && !h.rtl && !wraps && !est.shrink && align != HAlign::CenterContinuous && marks.is_none()
            && fu.position == 0 && !base.underline && !fu.underline && !base.strike
            && text.len() <= 4000 && !text.bytes().any(|b| b == b'\n' || b == b'\r') && !render::bidi::has_rtl(&text) && l.rich_runs(c).is_none();
        #[cfg(test)]
        let simple = simple && !NO_SHORT_CUT.get();
        if simple {
            let shape = shape.unwrap_or_else(|| f.shape_text(&base.face, &text));
            let w = shape.width * base.size;
            let asc = ((base.face.ascent + base.face.line_gap) * base.size).max(0.);
            let total = asc + (base.face.descent * base.size).max(0.);
            let y = match est.v {
                VAlign::Top => b[1] + 0.5 * z,
                VAlign::Center => b[1] + (b[3] - total) / 2.,
                VAlign::Bottom => b[1] + b[3] - total - 0.5 * z,
            };
            let overflows = w > b[2] - pad || total > b[3];
            if overflows {
                let (a, d) = if tc.number.is_some() { (b[0], b[0] + b[2]) } else { (lim.0.max(-1e5).min(b[0]), lim.1.min(1e5).max(b[0] + b[2])) };
                let (a, d) = match align {
                    HAlign::Right => (a, b[0] + b[2]),
                    HAlign::Center => (a, d),
                    _ => (b[0], d),
                };
                o.push(Command::Clip { x: a, y: b[1], w: d - a, h: b[3] });
            }
            let x = match align {
                HAlign::Right => b[0] + b[2] - pad - indent - w,
                HAlign::Center => b[0] + (b[2] - w) / 2.,
                _ => b[0] + pad + indent,
            };
            o.push(Command::Text { x, y: y + asc, size: base.size, color, shape, rotation: 0. });
            if overflows {
                o.push(Command::EndClip);
            }
            return;
        }
        let mut runs = vec![];
        match l.rich_runs(c).filter(|_| text == l.raw(h, c)) {
            Some(r) => {
                let begin = r.first().map_or(0, |x| x.begin);
                if let Some(s) = text.get(..begin).filter(|s| !s.is_empty()) {
                    runs.push(Run { text: s.into(), ..base.clone() });
                }
                for (i, x) in r.iter().enumerate() {
                    let end = r.get(i + 1).map_or(text.len(), |y| y.begin);
                    let Some(s) = text.get(x.begin..end).filter(|s| !s.is_empty()) else { continue };
                    let q = &x.font;
                    if q.size <= 0. {
                        runs.push(Run { text: s.into(), ..base.clone() });
                        continue;
                    }
                    let mut size = pt(q.size);
                    let mut rise = 0.;
                    if q.position != 0 {
                        size *= 0.65;
                        rise = if q.position > 0 { 0.5 } else { -0.2 };
                    }
                    runs.push(Run {
                        text: s.into(),
                        face: f.find(&q.name, q.bold, q.italic),
                        size,
                        color: q.color.unwrap_or(color),
                        underline: q.underline,
                        strike: q.strike,
                        rise,
                    });
                }
            }
            None => runs.push(Run { text, ..base.clone() }),
        }
        if est.rotation == 255 {
            let s: String = runs.iter().flat_map(|t| t.text.chars()).filter(|c| *c != '\n').take(500).collect();
            let step = base.face.height() * base.size;
            let total = step * s.chars().count() as f32;
            let mut y = match est.v {
                VAlign::Top => b[1] + pad,
                VAlign::Center => b[1] + (b[3] - total) / 2.,
                VAlign::Bottom => b[1] + b[3] - total - pad,
            }
            .max(b[1]);
            o.push(Command::Clip { x: b[0], y: b[1], w: b[2], h: b[3] });
            for ch in s.chars() {
                let shape = f.shape_text(&base.face, &ch.to_string());
                let w = shape.width * base.size;
                let (x, line) = (b[0] + (b[2] - w) / 2., y + base.face.ascent * base.size);
                o.push(Command::Text { x, y: line, size: base.size, color, shape, rotation: 0. });
                text_lines(o, fu, &base, (x, x + w), line);
                y += step;
            }
            o.push(Command::EndClip);
            return;
        }
        if est.rotation != 0 {
            self.rotated(est.rotation as f32, align, est.v, &runs, &base, fu, b, pad, f, o);
            return;
        }
        let mut ls = compose(&runs, wraps.then_some(width), b[3], f);
        if wraps && b[2] < whole[2] && ls.iter().map(|l| l.height()).sum::<f32>() > b[3] {
            // Better below the button than with a line less.
            b = whole;
            width = (b[2] - 2. * pad - indent).max(1.);
            ls = compose(&runs, Some(width), b[3], f);
        }
        if wraps && align == HAlign::Justify {
            for l in &mut ls {
                l.goes_on |= est.spread;
                l.justify(width);
            }
        }
        let more = |ls: &[crate::text::Line]| ls.iter().map(|l| l.width).fold(0f32, f32::max);
        if est.shrink && !wraps && more(&ls) > width {
            let k = (width / more(&ls)).max(0.1);
            runs.iter_mut().for_each(|t| t.size *= k);
            ls = compose(&runs, None, b[3], f);
        }
        let (mut bx, mut bw) = (b[0], b[2]);
        if align == HAlign::CenterContinuous {
            // Centred across the following empty cells with the same alignment.
            let mut k = c.col as u32 + 1;
            while k < MAX_COLS && h.cell(fi, k).is_some_and(|x| x.kind == Kind::Blank && l.styles.style(x.style).h == HAlign::CenterContinuous) {
                bw += (h.width.size(k) as f32) * z;
                k += 1;
            }
            bx = b[0];
        }
        let total: f32 = ls.iter().map(|l| l.height()).sum();
        let w = more(&ls);
        if align == HAlign::Center && w + 2. * (button + pad) <= whole[2] {
            // It does not reach the button: in the middle of the cell.
            bw = whole[2];
        }
        let mut y = match est.v {
            VAlign::Top => b[1] + 0.5 * z,
            VAlign::Center => b[1] + (b[3] - total) / 2.,
            VAlign::Bottom => b[1] + b[3] - total - 0.5 * z,
        };
        if wraps || ls.len() > 1 {
            y = y.max(b[1]);
        }
        let overflows = w > bw - pad || total > b[3];
        if overflows {
            let (a, d) = if wraps || tc.number.is_some() { (b[0], b[0] + b[2]) } else { (lim.0.max(-1e5).min(b[0]), lim.1.min(1e5).max(b[0] + b[2])) };
            let (a, d) = match align {
                HAlign::Right => (a, b[0] + b[2]),
                HAlign::Center | HAlign::CenterContinuous => (a, d),
                _ => (b[0], d),
            };
            o.push(Command::Clip { x: a, y: b[1], w: d - a, h: b[3] });
        }
        let mut positions = vec![];
        for n in &ls {
            let x = match align {
                HAlign::Right => bx + bw - pad - indent - n.width,
                HAlign::Center | HAlign::CenterContinuous => bx + (bw - n.width) / 2.,
                // A single word has nothing to spread.
                HAlign::Justify if est.spread && wraps => bx + pad + indent + (width - n.width) / 2.,
                _ => bx + pad + indent,
            };
            let k = o.len();
            n.paint(&runs, x, y + n.asc, o);
            if fu.underline && (fu.double || fu.accounting) {
                // Those of accounting are as wide as the cell.
                let ends = if fu.accounting && !overflows { (b[0] + pad, b[0] + b[2] - pad) } else { (x, x + n.width) };
                underlines(o, fu, ends, y + n.asc, base.size, color, fu.accounting);
            }
            if h.rtl {
                // The whole sheet is mirrored afterwards: the words of the line keep their order.
                mirror::commands(&mut o[k..], [x, 0., n.width, 0.]);
            }
            if marks.is_some() {
                positions.push((x, y + n.asc));
            }
            y += n.height();
        }
        if let Some(m) = marks.filter(|_| runs.iter().map(|t| t.text.as_str()).collect::<String>() == l.raw(h, c)) {
            spelling::underline_misspelled(&self.spell, &m, &ls, &runs, &positions, ((fi, c.col as u32), h.rtl), 1. / self.e, o);
        }
        if overflows {
            o.push(Command::EndClip);
        }
    }

    fn baseline_y(&self, v: VAlign, b: Rect, t: &Run) -> f32 {
        let (a, d) = ((t.face.ascent + t.face.line_gap) * t.size, t.face.descent * t.size);
        match v {
            VAlign::Top => b[1] + a,
            VAlign::Center => b[1] + (b[3] - a - d) / 2. + a,
            VAlign::Bottom => b[1] + b[3] - d - 0.5,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rotated(&self, rotation: f32, align: HAlign, v: VAlign, runs: &[Run], base: &Run, fu: &spreadsheet::styles::Font, b: Rect, pad: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        let s: String = runs.iter().map(|t| t.text.as_str()).collect::<String>().replace(['\n', '\r'], " ");
        let shape = f.shape_text(&base.face, &s);
        let (w, asc, desc) = (shape.width * base.size, base.face.ascent * base.size, base.face.descent * base.size);
        let h = asc + desc;
        let (sn, cs) = rotation.to_radians().sin_cos();
        let (bw, bh) = (w * cs.abs() + h * sn.abs(), w * sn.abs() + h * cs.abs());
        let cx = match align {
            HAlign::Right => b[0] + b[2] - pad - bw / 2.,
            HAlign::Center | HAlign::CenterContinuous => b[0] + b[2] / 2.,
            _ => b[0] + pad + bw / 2.,
        };
        let cy = match v {
            VAlign::Top => b[1] + pad + bh / 2.,
            VAlign::Center => b[1] + b[3] / 2.,
            VAlign::Bottom => b[1] + b[3] - pad - bh / 2.,
        };
        let (px, py) = (-w / 2., asc - h / 2.);
        let upright = rotation.abs() == 90.;
        if upright || bh > b[3] {
            o.push(Command::Clip { x: if upright { b[0] } else { b[0] - bw }, y: b[1], w: if upright { b[2] } else { b[2] + 2. * bw }, h: b[3] });
        }
        let place = |x: f32, y: f32| (cx + x * cs + y * sn, cy - x * sn + y * cs);
        let (x, y) = place(px, py);
        o.push(Command::Text { x, y, size: base.size, color: base.color, shape, rotation });
        // The lines of the text turn with it.
        let k = o.len();
        text_lines(o, fu, base, (px, px + w), py);
        for c in &mut o[k..] {
            if let Command::Line { x0, y0, x1, y1, .. } = c {
                ((*x0, *y0), (*x1, *y1)) = (place(*x0, *y0), place(*x1, *y1));
            }
        }
        if upright || bh > b[3] {
            o.push(Command::EndClip);
        }
    }

    #[cfg(test)]
    pub fn commands_of_object(&mut self, i: usize) -> Vec<Command> {
        let mut o = vec![];
        let c = self.workbook.sheets[self.idx].objects[i].content.clone();
        self.object(i, &c, [0., 0., 100., 80.], 1., &mut Fonts::default(), &mut o);
        o
    }
    /// An object of the sheet in view drawn alone, of that size and with its corner at the origin.
    pub fn drawn_object(&mut self, i: usize, w: f32, h: f32, f: &mut Fonts) -> Vec<Command> {
        let mut o = vec![];
        if let Some(c) = self.sheet().and_then(|h| h.objects.get(i).map(|o| o.content.clone())) {
            self.object(i, &c, [0., 0., w, h], 1., f, &mut o);
        }
        o
    }
    /// Before drawing the sheet again: when there are many charts, only those seen lately are kept.
    fn forget_charts(&mut self) {
        self.turn = self.turn.wrapping_add(1);
        if self.charts.len() > 60 {
            let now = self.turn;
            self.charts.retain(|_, g| now.wrapping_sub(g.4) <= 2);
        }
    }
    /// The height that the field buttons of a pivot chart take from it.
    pub fn buttons_room(&self, g: &ooxml::chart::Chart, i: usize) -> f32 {
        if g.pivot.is_some() && self.workbook.pivot_chart_fields(self.idx, i).is_some_and(|x| !x.1.is_empty()) { 24. } else { 0. }
    }
    #[allow(clippy::too_many_arguments)]
    fn chart(&mut self, i: usize, member: usize, g: &std::sync::Arc<ooxml::chart::Chart>, [x, y, w, h]: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        // Kept while it measures the same.
        let k = (self.idx, i, member);
        if self.charts.get(&k).is_none_or(|g| (g.0, g.1) != (w, h)) {
            // With what the cells say: the copy in the file may be older.
            let same = self.charts.iter().find(|(q, e)| q.0 == k.0 && (e.0, e.1) == (w, h) && std::sync::Arc::ptr_eq(&e.3, g)).map(|(_, e)| e.2.clone());
            let v = same.unwrap_or_else(|| render::charts::draw_under(&self.workbook.drawn_chart(g, self.idx), [0., 0., w, h], z * 96. / 72., self.buttons_room(g, i), f));
            self.charts.insert(k, (w, h, v, g.clone(), self.turn));
        }
        if let Some(g) = self.charts.get_mut(&k) {
            g.4 = self.turn;
            let mut v = g.2.clone();
            v.iter_mut().for_each(|q| layout::translate(q, x, y));
            o.extend(v);
        }
    }
    fn object(&mut self, i: usize, c: &Content, b: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        let [x, y, w, h] = b;
        match c {
            Content::Image(d) => {
                let theme = &self.workbook.styles.theme;
                if let Some(s) = d.behind() {
                    shapes::draw(&s, b, z, &mut self.letters, None, theme, f, o);
                }
                let data = match &d.camera {
                    None if d.outside.is_some() => {
                        render::stub(o, f, x, y, w, h, d.outside.as_deref().unwrap_or(""));
                        cameras::Seen::Drawn
                    }
                    Some(c) => self.camera(c, d, b, f, o),
                    None => cameras::Seen::Picture(d.data.clone()),
                };
                if let cameras::Seen::Picture(data) = data {
                    let look = render::look::Filter::of(&data, &d.look);
                    let c = render::look::command(b, data, d.crop, look);
                    o.push(if d.turn == 0. && d.flip == (false, false) { c } else { leaning(c, b, d.turn, d.flip) });
                }
                if let Some(s) = d.around() {
                    shapes::draw(&s, b, z, &mut self.letters, None, &self.workbook.styles.theme, f, o);
                }
            }
            Content::Chart(g) => self.chart(i, 0, g, b, z, f, o),
            Content::Shape(_) if self.draw_writing(i, 0, b, z, f, o) => {}
            Content::Shape(s) => shapes::draw(self.workbook.with_its_cell(self.idx, s).as_ref().unwrap_or(s), b, z, &mut self.letters, self.marking.then(|| (&self.spell, InShape { sheet: self.idx, object: i, ..Default::default() })), &self.workbook.styles.theme, f, o),
            Content::Group(v) => {
                let here = self.writing.as_ref().filter(|w| w.object == i).map(|w| w.member);
                for (k, (b, c)) in v.placed(b).enumerate() {
                    match &*c {
                        Content::Shape(_) if here == Some(k) && self.draw_writing(i, k, b, z, f, o) => {}
                        // Its own shape, and not the one of the group with that place.
                        Content::Shape(s) => shapes::draw(self.workbook.with_its_cell(self.idx, s).as_ref().unwrap_or(s), b, z, &mut self.letters, self.marking.then(|| (&self.spell, InShape { sheet: self.idx, object: i, member: k, ..Default::default() })), &self.workbook.styles.theme, f, o),
                        Content::Chart(g) => self.chart(i, k + 1, g, b, z, f, o),
                        c => self.object(i, c, b, z, f, o),
                    }
                }
            }
            Content::Slicer(s) => self.draw_slicer(i, s, b, z, f, o),
            Content::Other(n) => render::stub(o, f, x, y, w, h, &crate::lang::message(n)),
        }
    }

    // ---------- Selection ----------

    fn extend(&self, h: &Sheet, mut r: Range) -> Range {
        if h.merged.is_empty() || r.f1 - r.f0 == MAX_ROWS - 1 || r.c1 - r.c0 == MAX_COLS - 1 {
            return r;
        }
        for _ in 0..20 {
            let a = r;
            for m in &h.merged {
                if m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0 {
                    r = Range { f0: r.f0.min(m.f0), c0: r.c0.min(m.c0), f1: r.f1.max(m.f1), c1: r.c1.max(m.c1) };
                }
            }
            if a == r {
                break;
            }
        }
        r
    }
    pub fn selection(&self) -> Option<(Range, (u32, u32))> {
        let h = self.sheet()?;
        let s = self.est.get(self.idx)?;
        Some((self.extend(&h, range(s)), s.anchor))
    }

    /// Cell under the mouse. `None` on an axis means the header.
    pub fn place(&self, x: f32, y: f32) -> Option<(Option<u32>, Option<u32>)> {
        let h = self.sheet()?;
        let (px, py) = self.point_of(&h, x, y);
        Some((py.map(|p| h.height.index(p, MAX_ROWS)), px.map(|p| h.width.index(p, MAX_COLS))))
    }
    /// The same in pixels of the sheet, across and down; what is over the headers has none.
    fn point_of(&self, h: &Sheet, x: f32, y: f32) -> (Option<f64>, Option<f64>) {
        let g = self.geo(h);
        let s = &self.est[self.idx];
        let z = g.z as f64;
        if let Some(v) = self.pages() {
            let axis = |p: f32, header: f32, v: &page_view::Strips, d: f64| (p >= header).then(|| v.sheet(d + (p - header) as f64 / z));
            return (axis(x - self.area[0], g.header.0, &v.cols, s.x), axis(y - self.area[1], g.header.1, &v.rows, s.y));
        }
        let axis = |p: f32, header: f32, fixed: f32, frozen: u32, e: &Axis, d: f64, begin: f64| {
            if p < header {
                return None;
            }
            let q = p - header;
            Some(if q < fixed { begin + q as f64 / z } else { e.pos(frozen) + d + (q - fixed) as f64 / z })
        };
        (
            axis(x - self.area[0], g.header.0, g.fixed.0, g.frozen.1, &h.width, s.x, g.begin.0),
            axis(y - self.area[1], g.header.1, g.fixed.1, g.frozen.0, &h.height, s.y, g.begin.1),
        )
    }
    /// Where a point of the window is in the sheet, in its pixels. Over the headers, where it begins.
    pub fn sheet_point(&self, x: f32, y: f32) -> Option<(f64, f64)> {
        let h = self.sheet()?;
        let g = self.geo(&h);
        let p = self.point_of(&h, x.max(self.area[0] + g.header.0), y.max(self.area[1] + g.header.1));
        p.0.zip(p.1)
    }
    /// Whether there are cells under a point, not headers nor the bars of a split window.
    pub fn over_cells(&self, x: f32, y: f32) -> bool {
        inside(self.body(), x, y) && self.split_at(x, y).is_none() && self.margin_at(x, y).is_none() && self.place(x, y).is_some_and(|p| p.0.is_some() && p.1.is_some())
    }
    pub fn press(&mut self, x: f32, y: f32, extend: bool) {
        self.selected = None;
        let Some(d) = self.place(x, y) else { return };
        self.leave_entry((d.0.unwrap_or(MAX_ROWS), d.1.unwrap_or(MAX_COLS)));
        let s = &mut self.est[self.idx];
        let (a, b) = match d {
            (None, None) => ((0, 0), (MAX_ROWS - 1, MAX_COLS - 1)),
            (None, Some(c)) => ((0, c), (MAX_ROWS - 1, c)),
            (Some(f), None) => ((f, 0), (f, MAX_COLS - 1)),
            (Some(f), Some(c)) => ((f, c), (f, c)),
        };
        if !extend {
            s.anchor = a;
            s.others.clear();
        }
        s.cur = b;
    }
    pub fn drag(&mut self, x: f32, y: f32) {
        let a = self.pane_area();
        // Past the edge, the sheet scrolls.
        let outside = |p: f32, i: f32, t: f32| if p < i { p - i } else if p > i + t { p - i - t } else { 0. };
        let (dx, dy) = (outside(x, a[0], a[2]), outside(y, a[1], a[3]));
        if dx != 0. || dy != 0. {
            self.shift(dx as f64 * 0.6, dy as f64 * 0.6);
        }
        let Some(h) = self.sheet() else { return };
        let header = self.geo(&h).header;
        let from = (a[0].max(self.area[0] + header.0), a[1].max(self.area[1] + header.1));
        let (x, y) = (x.clamp(from.0, (a[0] + a[2] - 2.).max(from.0)), y.clamp(from.1, (a[1] + a[3] - 2.).max(from.1)));
        if let Some((Some(f), Some(c))) = self.place(x, y) {
            let s = &mut self.est[self.idx];
            if s.cur.0 != MAX_ROWS - 1 || s.anchor.0 != 0 {
                s.cur.0 = f;
            }
            if s.cur.1 != MAX_COLS - 1 || s.anchor.1 != 0 {
                s.cur.1 = c;
            }
            if s.cur.0 == MAX_ROWS - 1 && s.anchor.0 == 0 {
                s.cur.1 = c;
            } else if s.cur.1 == MAX_COLS - 1 && s.anchor.1 == 0 {
                s.cur.0 = f;
            }
        }
    }
    pub fn comment_at(&self, x: f32, y: f32) -> Option<String> {
        let h = self.sheet().filter(|h| !h.comments.is_empty() || self.workbook.changes.is_some())?;
        let (Some(f), Some(c)) = self.place(x, y)? else { return None };
        let p = h.merged_at(f, c).map_or((f, c), |r| (r.f0, r.c0));
        self.with_changes(self.comment_of(&h, p), p.0, p.1)
    }
    /// The note of a cell, or all that was said there.
    pub fn comment_of(&self, h: &Sheet, p: (u32, u32)) -> Option<String> {
        h.threads.get(&p).map(|t| crate::ui::told(t)).or_else(|| h.comments.get(&p).map(|t| t.chars().take(4000).collect()))
    }
    pub fn link_at(&self, x: f32, y: f32) -> Option<String> {
        self.whole_link_at(x, y, spreadsheet::eval::LINK_OVER).map(|k| k.target)
    }
    /// The one that is followed with a click: what it costs to know is paid once.
    pub fn link_pressed_at(&self, x: f32, y: f32) -> Option<String> {
        self.whole_link_at(x, y, spreadsheet::eval::LINK_FOLLOWED).map(|k| k.target)
    }
    /// What was written to be read with the pointer over the link there.
    pub fn link_tip_at(&self, x: f32, y: f32) -> Option<String> {
        self.whole_link_at(x, y, spreadsheet::eval::LINK_OVER).map(|k| k.tip).filter(|t| !t.trim().is_empty())
    }
    fn whole_link_at(&self, x: f32, y: f32, most: u64) -> Option<spreadsheet::Link> {
        if !inside(self.area, x, y) {
            return None;
        }
        let (f, c) = self.place(x, y)?;
        let h = self.sheet()?;
        let (mut f, mut c) = (f?, c?);
        if let Some(r) = h.merged_at(f, c) {
            (f, c) = (r.f0, r.c0);
        }
        h.link_at(f, c).cloned().or_else(|| self.formula_link((self.idx, f, c), &h, most))
    }
    /// That of a formula. It is asked for several times each time the pointer moves: it is worked out once for each
    /// cell, until the workbook changes.
    fn formula_link(&self, at: (usize, u32, u32), h: &Sheet, most: u64) -> Option<spreadsheet::Link> {
        let mut most = most;
        if let Some(x) = self.last_link.borrow().as_ref().filter(|x| x.cell == at) {
            if x.rested {
                most = spreadsheet::eval::LINK_FOLLOWED;
            }
            if x.most >= most || x.link.is_some() {
                return x.link.clone();
            }
        }
        #[cfg(test)]
        LINKS_WORKED_OUT.with(|n| n.set(n.get() + 1));
        let r = spreadsheet::eval::link_or_cost(&self.workbook, h, at.1, at.2, most);
        let due = (r.is_err() && most < spreadsheet::eval::LINK_FOLLOWED).then(|| Instant::now() + LINK_REST);
        let link = r.unwrap_or(None);
        self.last_link.replace(Some(LastLink { cell: at, most, link: link.clone(), due, rested: false }));
        link
    }
    /// When to look for the link that was left because of what it costs.
    pub fn link_due(&self) -> Option<Instant> {
        self.last_link.borrow().as_ref()?.due
    }
    /// That time has come: it is looked for, once, the next time it is asked for. Says if it was so.
    pub fn link_rests(&self, now: Instant) -> bool {
        let mut l = self.last_link.borrow_mut();
        let Some(l) = l.as_mut().filter(|l| l.due.is_some_and(|t| t <= now)) else { return false };
        (l.due, l.rested) = (None, true);
        true
    }
    pub fn go_to_cell(&mut self, f: u32, c: u32) {
        self.leave_entry((f, c));
        if let Some(s) = self.est.get_mut(self.idx) {
            s.anchor = (f.min(MAX_ROWS - 1), c.min(MAX_COLS - 1));
            s.cur = s.anchor;
            s.others.clear();
        }
        self.scroll_to_cursor(true);
    }
    /// Follows an internal link of the form `#Sheet!A1`.
    pub fn go_to_reference(&mut self, r: &str) {
        let r = r.trim_start_matches('#');
        // Also the name of some cells, which says where they are.
        let named = self.workbook.name(r, self.idx).map(|n| n.formula.clone()).filter(|f| f.contains('!'));
        let r = named.as_deref().unwrap_or(r);
        if let Some((n, _)) = r.rsplit_once('!') {
            let n = n.trim_matches('\'').replace("''", "'");
            match self.workbook.sheets.iter().position(|h| h.name.eq_ignore_ascii_case(&n)) {
                Some(i) => self.go_to_sheet(i),
                None => return,
            }
        }
        if let Some(r) = Range::read(&r.replace('$', "")) {
            self.go_to_cell(r.f0, r.c0);
        }
    }
    /// Scrolls just enough for the moving end of the selection to be visible.
    pub fn focus(&mut self) {
        self.scroll_to_cursor(false);
    }
    /// With `jump`, going back to a cell of the first screen shows that screen, with its titles.
    fn scroll_to_cursor(&mut self, jump: bool) {
        let Some(h) = self.sheet() else { return };
        let g = self.geo(&h);
        let (f, c) = self.est[self.idx].cur;
        let z = g.z as f64;
        let pages = self.pages().and(self.overlay.pages.clone());
        if self.is_paged() && pages.is_none() {
            self.est[self.idx].reveal = true;
            return;
        }
        let show = |e: &Axis, i: u32, frozen: u32, d: f64, vis: f64, v: Option<&page_view::Strips>| {
            if i < frozen {
                return d;
            }
            let (a, b) = match v {
                Some(v) => (v.start(e.pos(i)), v.laid_end(e.pos(i) + e.size(i))),
                None => (e.pos(i) - e.pos(frozen), e.pos(i) - e.pos(frozen) + e.size(i)),
            };
            if a < d {
                // One that is seen in part only has to be brought whole.
                if jump && b <= vis && b <= d { 0. } else { a }
            } else if b > d + vis {
                (b - vis).min(a)
            } else {
                d
            }
        };
        let anchor = self.est[self.idx].anchor;
        let [_, _, w, t] = self.pane_body();
        if f < MAX_ROWS - 1 || anchor.0 != 0 {
            let p = show(&h.height, f, g.frozen.0, self.scrolled(true), ((t - 14.) as f64 / z).max(1.), pages.as_ref().map(|p| &*p.rows));
            self.put_scroll(true, p);
        }
        if c < MAX_COLS - 1 || anchor.1 != 0 {
            let p = show(&h.width, c, g.frozen.1, self.scrolled(false), ((w - 14.) as f64 / z).max(1.), pages.as_ref().map(|p| &*p.cols));
            self.put_scroll(false, p);
        }
    }
    pub fn move_to(&mut self, df: i64, dc: i64, extend: bool, brk: bool) {
        let Some(h) = self.sheet() else { return };
        let (f, c) = self.est[self.idx].cur;
        let full = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| x.kind != Kind::Blank);
        let step = |i: u32, d: i64, max: u32, e: &Axis| {
            let mut n = i as i64 + d;
            let s = d.signum();
            while n > 0 && n < max as i64 - 1 && e.size(n as u32) == 0. {
                n += s;
            }
            let n = n.clamp(0, max as i64 - 1) as u32;
            if e.size(n) == 0. { i } else { n }
        };
        // Like Excel: jumps to the edge of the data block.
        let border = |i: u32, d: i64, max: u32, any: &dyn Fn(u32) -> bool, in_use: u32| {
            let s = d.signum();
            let mut n = i as i64;
            let inside = |n: i64| n >= 0 && n < max as i64;
            if inside(n + s) && any(n as u32) && any((n + s) as u32) {
                while inside(n + s) && any((n + s) as u32) {
                    n += s;
                }
                return n as u32;
            }
            n += s;
            while inside(n) && !any(n as u32) {
                if s > 0 && n > in_use as i64 {
                    return max - 1;
                }
                n += s;
            }
            n.clamp(0, max as i64 - 1) as u32
        };
        // When leaving a merged cell, movement starts from its edge.
        let m = h.merged_at(f, c).filter(|_| !extend);
        let (bf, bc) = m.map_or((f, c), |m| (if df > 0 { m.f1 } else { m.f0 }, if dc > 0 { m.c1 } else { m.c0 }));
        let (mut nf, mut nc) = (f, c);
        if df != 0 {
            nf = if brk { border(f, df, MAX_ROWS, &|k| full(k, c), h.used.0) } else { step(bf, df, MAX_ROWS, &h.height) };
        }
        if dc != 0 {
            nc = if brk { border(c, dc, MAX_COLS, &|k| full(f, k), h.used.1) } else { step(bc, dc, MAX_COLS, &h.width) };
        }
        self.set_cursor(nf, nc, extend);
    }
    pub fn set_cursor(&mut self, f: u32, c: u32, extend: bool) {
        self.leave_entry((f, c));
        let s = &mut self.est[self.idx];
        s.cur = (f, c);
        if !extend {
            s.anchor = s.cur;
            s.others.clear();
        }
        self.focus();
    }
    pub fn page(&mut self, d: i64, extend: bool) {
        let Some(h) = self.sheet() else { return };
        let (_, vis, _) = self.bar(true);
        let (f, c) = self.est[self.idx].cur;
        let (p, d_y) = (h.height.pos(f), d as f64 * vis * 0.9);
        let p = self.pages().map_or((p + d_y).max(0.), |v| v.rows.sheet(v.rows.laid(p) + d_y));
        self.shift(0., d as f64 * vis * 0.9 * self.zoom() as f64);
        self.set_cursor(h.height.index(p, MAX_ROWS), c, extend);
    }
    /// A screen to the right or to the left, with the cursor.
    pub fn page_sideways(&mut self, forward: bool) {
        let Some(h) = self.sheet() else { return };
        let d = self.bar(false).1 * if forward { 0.9 } else { -0.9 };
        let (f, c) = self.est[self.idx].cur;
        let p = h.width.pos(c);
        let p = self.pages().map_or((p + d).max(0.), |v| v.cols.sheet(v.cols.laid(p) + d));
        self.shift(d * self.zoom() as f64, 0.);
        self.set_cursor(f, h.width.index(p, MAX_COLS), false);
    }
    /// The end of the selection that moves.
    pub fn moving_cell(&self) -> (u32, u32) {
        self.est.get(self.idx).map_or((0, 0), |s| s.cur)
    }
    pub fn start(&mut self, all: bool, extend: bool) {
        let f = if all { 0 } else { self.est[self.idx].cur.0 };
        self.set_cursor(f, 0, extend);
    }
    pub fn end(&mut self, extend: bool) {
        let Some(h) = self.sheet() else { return };
        self.set_cursor(h.used.0.saturating_sub(1), h.used.1.saturating_sub(1), extend);
    }
    pub fn all(&mut self) {
        let s = &mut self.est[self.idx];
        s.anchor = (0, 0);
        s.cur = (MAX_ROWS - 1, MAX_COLS - 1);
        s.others.clear();
    }

    /// How many rows of the list under the cursor, or of the first one, its filter shows.
    pub fn rows_shown(&self) -> Option<String> {
        let cur = self.est.get(self.idx)?.cur;
        let (n, all) = self.workbook.sheets.get(self.idx)?.rows_filtered(cur)?;
        Some(trf!("{} de {} filas", n, all))
    }
    /// What is asked for of the selection: a bit for each of average, count, count of numbers,
    /// minimum, maximum and sum.
    pub fn summary(&self, wanted: u8) -> Option<String> {
        let (h, (r, _)) = (self.sheet()?, self.selection()?);
        let several = self.multi();
        if !several && (r.f0 == r.f1 && r.c0 == r.c1 || h.merged_at(r.f0, r.c0) == Some(r)) {
            return None;
        }
        // Dates apart from the other figures, which they would make senseless.
        let mut n = 0u64;
        let mut sums = [(0u64, 0f64, None); 2];
        let mut ends = [(f64::INFINITY, f64::NEG_INFINITY); 2];
        let mut dates: Vec<Option<bool>> = vec![];
        // Most cells look like the one before: with a million, asking for each one would be seen.
        let mut last = None;
        // What is in two ranges counts once.
        let ranges = if several { spreadsheet::areas::disjoint(&self.selections()) } else { vec![r] };
        // Rows and columns that are not seen do not count, as in other programs.
        let mut row = (u32::MAX, true);
        let gone: Vec<bool> = (0..h.used.1).map(|c| h.width.size(c) <= 0.).collect();
        for (f, c) in ranges.iter().flat_map(|r| h.in_range(*r)) {
            if row.0 != f {
                row = (f, h.height.size(f) > 0.);
            }
            if !row.1 || gone.get(c.col as usize) == Some(&true) {
                continue;
            }
            n += (c.kind != Kind::Blank) as u64;
            if let Some(v) = self.workbook.number(c) {
                let day = match last {
                    Some((x, day)) if x == c.style => day,
                    _ => {
                        let i = c.style as usize;
                        dates.resize(dates.len().max(i + 1), None);
                        *dates[i].get_or_insert_with(|| self.workbook.date_format(c.style).is_some())
                    }
                };
                last = Some((c.style, day));
                let (k, s, style) = &mut sums[day as usize];
                *k += 1;
                *s += v;
                let e = &mut ends[day as usize];
                *e = (e.0.min(v), e.1.max(v));
                style.get_or_insert(c.style);
            }
        }
        let which = (sums[0].0 == 0) as usize;
        let ((k, s, style), (min, max)) = (sums[which], ends[which]);
        if n == 0 {
            return None;
        }
        // As the first figure is written: amounts add up to an amount.
        let format = style.and_then(|x| self.workbook.total_format(x));
        let date = style.and_then(|x| self.workbook.date_format(x)).filter(|_| k > 0);
        let g = |v: f64| match (&date, &format) {
            (Some(f), _) => f.number(v, self.workbook.f1904).text.trim().to_string(),
            (_, Some(f)) => f.number(v, false).text.trim().to_string(),
            _ => ooxml::format::general(v, 11),
        };
        // Dates have a middle one, but adding them up says nothing.
        let mean = s / k as f64;
        let has = |i: u8| wanted & 1 << i != 0 && (k > 0 || i == 1) && (i != 5 || date.is_none());
        let parts = [
            has(0).then(|| trf!("Promedio: {}", g(if date.is_some() { mean.floor() } else { mean }))),
            has(1).then(|| trf!("Recuento: {}", n)),
            has(2).then(|| trf!("Números: {}", k)),
            has(3).then(|| trf!("Mínimo: {}", g(min))),
            has(4).then(|| trf!("Máximo: {}", g(max))),
            has(5).then(|| trf!("Suma: {}", g(s))),
        ];
        let v: Vec<String> = parts.into_iter().flatten().collect();
        (!v.is_empty()).then(|| v.join("    "))
    }

    /// The sheets that are searched: this one, or all those in view.
    pub fn searched(&self) -> Vec<usize> {
        if let Some(o) = &self.only {
            return vec![o.sheet];
        }
        if !self.everywhere {
            return vec![self.idx];
        }
        (0..self.workbook.sheets.len()).filter(|i| *i == self.idx || !self.workbook.sheets[*i].hidden).collect()
    }
    /// Only what some texts say has changed: what was selected to search in it is still the same.
    pub fn same_places(&mut self, before: u64, now: u64) {
        self.only.iter_mut().filter(|o| o.moves == Some(before)).for_each(|o| o.moves = Some(now));
    }
    /// Where it is searched and in what.
    pub fn scope(&self) -> Scope {
        Scope { sheets: self.searched(), only: self.only.as_ref().map(|x| x.ranges.clone()), formulas: self.in_formulas }
    }
}

/// The cells that were selected to search only in them, or the shapes.
pub struct Only {
    pub sheet: usize,
    pub ranges: Vec<Range>,
    pub objects: Vec<usize>,
    /// The `moves` of the editor then: after another one they may be other cells. None if the
    /// file has been read again.
    pub moves: Option<u64>,
}
/// What a search looks at.
#[derive(Clone, Default)]
pub struct Scope {
    pub sheets: Vec<usize>,
    pub only: Option<Vec<Range>>,
    pub formulas: bool,
}

/// Search results in those sheets; stops as soon as `stop` is true.
pub fn found(l: &Workbook, scope: &Scope, p: &search::Pattern, stop: &std::sync::atomic::AtomicBool) -> Vec<(usize, u32, u32)> {
    let mut v = vec![];
    for i in &scope.sheets {
        let Some(h) = l.sheets.get(*i) else { continue };
        v.extend(l.find_within(h, p, scope.only.as_deref(), scope.formulas, stop).into_iter().map(|(f, c)| (*i, f, c)));
        if v.len() >= search::MAX_MATCHES {
            v.truncate(search::MAX_MATCHES);
            break;
        }
    }
    v
}

/// The lines under a text that its letters do not draw: the first one, only if asked for, and
/// the second one of a double.
fn underlines(o: &mut Vec<Command>, f: &spreadsheet::styles::Font, (x0, x1): (f32, f32), base: f32, size: f32, color: u32, first: bool) {
    let thickness = (size / 15.).max(0.6);
    let y = base + size * 0.12;
    for y in first.then_some(y).into_iter().chain(f.double.then_some(y + 2. * thickness)) {
        o.push(Command::Line { x0, y0: y, x1, y1: y, thickness, color, dash: Dash::Solid });
    }
}

fn strike((x0, x1): (f32, f32), base: f32, size: f32, color: u32) -> Command {
    let y = base - size * 0.27;
    Command::Line { x0, y0: y, x1, y1: y, thickness: (size / 15.).max(0.6), color, dash: Dash::Solid }
}
/// All the lines of a text that is not laid out in pieces, where those of accounting are as wide as it.
fn text_lines(o: &mut Vec<Command>, f: &spreadsheet::styles::Font, t: &Run, ends: (f32, f32), base: f32) {
    if f.underline || t.underline {
        underlines(o, f, ends, base, t.size, t.color, true);
    }
    if t.strike {
        o.push(strike(ends, base, t.size, t.color));
    }
}

/// Where what an object shows begins and ends across and down, as it is turned.
fn seen_ends(o: &spreadsheet::Object, h: &Sheet, wider: f64) -> ((f64, f64), (f64, f64)) {
    let ((a, b), (c, d)) = (ends(o.anchor, h, false, wider), ends(o.anchor, h, true, 1.));
    let turn = f64::from(o.content.turn().unwrap_or(0.));
    if turn == 0. {
        return ((a, b), (c, d));
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (w, t) = ((b - a) * cos.abs() + (d - c) * sin.abs(), (b - a) * sin.abs() + (d - c) * cos.abs());
    (((a + b - w) / 2., (a + b + w) / 2.), ((c + d - t) / 2., (c + d + t) / 2.))
}
/// The box around one that is turned about its centre.
fn around_turned([x, y, w, h]: Rect, degrees: f32) -> Rect {
    if degrees == 0. {
        return [x, y, w, h];
    }
    let (s, k) = degrees.to_radians().sin_cos();
    let (nw, nh) = ((w * k).abs() + (h * s).abs(), (w * s).abs() + (h * k).abs());
    [x + (w - nw) / 2., y + (h - nh) / 2., nw, nh]
}
/// A picture that fills a box, turned over in it and then about its centre.
fn leaning(c: Command, [x, y, w, h]: Rect, degrees: f32, flip: (bool, bool)) -> Command {
    use render::figure::{Figure, Paint};
    let mut f = match c {
        Command::Figure(f) => f,
        Command::Image { data, clip, .. } => {
            let fill = Paint::Image { data, clip, m: [w, 0., 0., h, x, y], alpha: 1., look: Default::default() };
            Box::new(Figure { contours: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)], fill: Some(fill), stroke: None })
        }
        c => return c,
    };
    let over = |p: f32, a: f32, len: f32, on: bool| if on { 2. * a + len - p } else { p };
    f.transform(&|(a, b)| turned((over(a, x, w, flip.0), over(b, y, h, flip.1)), (x + w / 2., y + h / 2.), degrees));
    Command::Figure(f)
}
/// A point turned about another, clockwise.
fn turned((x, y): (f32, f32), (cx, cy): (f32, f32), degrees: f32) -> (f32, f32) {
    let (s, k) = degrees.to_radians().sin_cos();
    (cx + (x - cx) * k - (y - cy) * s, cy + (x - cx) * s + (y - cy) * k)
}
fn range(s: &State) -> Range {
    Range { f0: s.anchor.0.min(s.cur.0), c0: s.anchor.1.min(s.cur.1), f1: s.anchor.0.max(s.cur.0), c1: s.anchor.1.max(s.cur.1) }
}

/// Whether an object is a line that goes straight across or down, and not something whose cells are hidden.
fn is_flat_line(o: &spreadsheet::Object, h: &Sheet) -> bool {
    matches!(&o.content, Content::Shape(s) if s.line) && match &o.anchor {
        Anchor::TwoCell(p, q) | Anchor::OnSide(p, q) => {
            let seen = |x: &spreadsheet::Axis, a: u32, b: u32| if a == b { x.size(a) > 0. } else { x.pos(b) - x.pos(a) >= 1. };
            seen(&h.width, p.col, q.col) && seen(&h.height, p.row, q.row)
        }
        _ => true,
    }
}
/// Start and end of an object on an axis, in sheet pixels. The columns are `wider` times what they
/// are there: one that has its own size, and not that of its cells, does not grow with them.
fn ends(a: Anchor, h: &Sheet, vertical: bool, wider: f64) -> (f64, f64) {
    let b = spreadsheet::objects::bbox(h, &a);
    let k = vertical as usize;
    // Lying on its side, it is the box of its cells that grows, or that begins in the one it moves with.
    if let (Anchor::OnSide(..) | Anchor::OneCellOnSide(..), false) = (a, wider == 1.) {
        let ([x, y, w, t], grows) = (b, matches!(a, Anchor::OnSide(..)));
        let across = if grows { t } else { t / wider };
        let center = [x + (w - t) / 2. + across / 2., y + t / 2.][k];
        let long = if vertical { if grows { t * wider } else { t } } else { w / wider };
        return (center - long / 2., center + long / 2.);
    }
    let grows = vertical || matches!(a, Anchor::TwoCell(..));
    (b[k], b[k] + b[k + 2] / if grows { 1. } else { wider })
}

/// Thickness and dashes of each kind of border.
pub fn line_look(t: Stroke) -> (f32, Dash) {
    match t {
        Stroke::Thin | Stroke::Double => (1., Dash::Solid),
        Stroke::Medium => (2., Dash::Solid),
        Stroke::Thick => (3., Dash::Solid),
        // Those of a hairline are closer.
        Stroke::Points => (1., Dash::Pattern(&[2, 2])),
        Stroke::Dashed => (1., Dash::Dashed),
        Stroke::Hair => (0.5, Dash::Points),
        Stroke::DashDot => (1., Dash::Pattern(&[8, 3, 3, 3])),
        Stroke::DashDotDot => (1., Dash::Pattern(&[8, 3, 3, 3, 3, 3])),
        Stroke::MediumDashed => (2., Dash::Dashed),
        Stroke::MediumDashDot | Stroke::SlantDashDot => (2., Dash::Pattern(&[4, 2, 1, 2])),
        Stroke::MediumDashDotDot => (2., Dash::Pattern(&[4, 2, 1, 2, 1, 2])),
    }
}

fn stroke(o: &mut Vec<Command>, l: &Side, a: (f32, f32), b: (f32, f32), px: f32) {
    let Some((t, color)) = l else { return };
    let (g, dash) = line_look(*t);
    let thickness = f32::max(g, px);
    let mut put = |d: f32| {
        let (dx, dy) = if a.0 == b.0 { (d, 0.) } else { (0., d) };
        o.push(Command::Line { x0: a.0 + dx, y0: a.1 + dy, x1: b.0 + dx, y1: b.1 + dy, thickness, color: *color, dash });
    };
    if *t == Stroke::Double {
        put(-1.);
        put(1.);
    } else {
        put(0.);
    }
}

/// The filters with buttons of a sheet: its own, and those of its tables with their mark.
fn filters(h: &Sheet) -> impl Iterator<Item = (u32, &spreadsheet::filter::Filter)> {
    let tables = h.tables.iter().enumerate().filter_map(|(k, t)| t.filter.as_ref().map(|g| ((k as u32 + 1) << 16, g)));
    h.filter.iter().map(|g| (0, g)).chain(tables)
}
/// What the filter button takes of a title, at 100%.
const FILTER_ROOM: f32 = 18.;
/// Side of the filter button of a cell, if there is room for one.
fn button_side(b: Rect, z: f32) -> Option<f32> {
    Some((16. * z.max(0.8)).min(b[3] - 2.).min(b[2] - 2.)).filter(|k| *k >= 7.)
}

/// How a cell of a table looks with the table's style.
fn table(l: &Workbook, h: &Sheet, f: u32, c: u32) -> Option<spreadsheet::table_styles::Look> {
    h.styled(&l.styles, f, c)
}

// To compare the short way of drawing a cell with the general one.
#[cfg(test)]
thread_local!(static NO_SHORT_CUT: StdCell<bool> = const { StdCell::new(false) });

#[cfg(test)]
mod cell_tests {
    use super::*;
    use spreadsheet::Restyle;

    /// The short way of most cells draws exactly what the general one does, whatever the format.
    #[test]
    fn the_short_way_draws_the_same() {
        let texts = ["12", "-1234567.891", "0", "una frase bastante larga para una celda", "x", "a\nb", "TRUE", "=1/0", "=\"\"", "=A1*3", "שלום", "0.00001234", "Ünï", " "];
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..140u32).map(|i| (i, i % 4, texts[i as usize % texts.len()].to_string())).collect()).unwrap();
        let mut q = 5u32;
        let mut next = |n: u32| {
            q = q.wrapping_mul(1664525).wrapping_add(1013904223);
            (q >> 16) % n
        };
        for i in 0..140 {
            let rare = |n: u32| n == 0;
            let look = vec![
                Restyle::HAlign([HAlign::General, HAlign::Left, HAlign::Center, HAlign::Right, HAlign::Justify, HAlign::CenterContinuous][next(6) as usize]),
                Restyle::VAlign([VAlign::Top, VAlign::Center, VAlign::Bottom][next(3) as usize]),
                Restyle::Size([8., 11., 11., 30.][next(4) as usize]),
                Restyle::Bold(rare(next(3))),
                Restyle::Fit(rare(next(6))),
                Restyle::Shrink(rare(next(8))),
                Restyle::Strike(rare(next(12))),
                Restyle::Underline(rare(next(12))),
                Restyle::Position(if rare(next(12)) { 1 } else { 0 }),
                Restyle::Indent(next(6) / 5 * 3),
                Restyle::Rotation(if rare(next(12)) { 45 } else { 0 }),
                Restyle::Format(["General", "0.00", "#,##0", "_(* #,##0.00_)", "0%"][next(5) as usize].into()),
            ];
            e.style(&mut l, 0, Range { f0: i, c0: 0, f1: i, c1: 3 }, &|_, _| look.clone()).unwrap();
        }
        let mut simple = 0;
        for (width, z, paper) in [(64., 1., false), (30., 1., true), (150., 0.75, true), (9., 1.3, false)] {
            e.width(&mut l, 0, 0, 3, width).unwrap();
            let mut f = Fonts::default();
            let mut draw = |general: bool| {
                NO_SHORT_CUT.set(general);
                let mut v = SheetView::fresh(l.clone());
                v.paper = paper;
                let h = v.sheet().unwrap();
                let o = v.on_paper(&h, Range { f0: 0, c0: 0, f1: 139, c1: 3 }, (None, None), z, &mut f).commands;
                NO_SHORT_CUT.set(false);
                o
            };
            let (a, b) = (draw(false), draw(true));
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(&b) {
                assert_eq!(format!("{a:?}"), format!("{b:?}"));
            }
            simple += a.iter().filter(|c| matches!(c, Command::Text { .. })).count();
        }
        assert!(simple > 300, "{simple}");
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[test]
    fn the_frame_of_a_cell_next_to_the_edge_is_whole() {
        let pane = [40., 100., 500., 20.];
        // The first cell of a frozen row: under the headers and over the line.
        assert_eq!(whole_frame([39., 99., 81., 21.], pane, 1.), [41., 101., 79., 17.]);
        // One in the middle of the pane, and a selection that goes on in another one.
        assert_eq!(whole_frame([139., 104., 81., 10.], pane, 1.), [139., 104., 81., 10.]);
        assert_eq!(whole_frame([139., 99., 81., 200.], pane, 1.), [139., 101., 81., 198.]);
    }
}

#[cfg(test)]
mod chart_tests {
    use super::*;

    /// Many frames of one chart are drawn once, and as each of them alone.
    #[test]
    fn a_chart_in_many_frames_is_drawn_once() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..40u32).map(|i| (i, 0, (i * i).to_string())).collect()).unwrap();
        let k = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 39, c1: 0 }, 0).unwrap();
        let one = l.sheets[0].objects[k].clone();
        let spreadsheet::Content::Chart(g) = &one.content else { panic!() };
        // The same one, one that says the same and one of another size.
        let mut apart = one.clone();
        apart.content = spreadsheet::Content::Chart(Arc::new((**g).clone()));
        let mut wide = one.clone();
        if let Anchor::OneCell(_, w, _) = &mut wide.anchor {
            *w += 90.;
        }
        Arc::make_mut(&mut l.sheets[0]).objects.extend([one, apart, wide]);
        let mut v = SheetView::fresh(l);
        let h = v.sheet().unwrap();
        v.on_paper(&h, Range { f0: 0, c0: 0, f1: 60, c1: 20 }, (None, None), 1., &mut Fonts::default());
        let text = |k: usize| format!("{:?}", v.charts[&(0, k, 0)].2);
        assert_eq!(v.charts.len(), 4);
        assert_eq!(text(0), text(1));
        assert_eq!(text(0), text(2));
        assert_ne!((v.charts[&(0, 0, 0)].0, text(0)), (v.charts[&(0, 3, 0)].0, text(3)));
        assert!(Arc::ptr_eq(&v.charts[&(0, 0, 0)].3, &v.charts[&(0, 1, 0)].3));
    }
    /// However many are seen at once, each is drawn only the first time; those left behind go.
    #[test]
    fn many_charts_at_once_are_kept() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "1".into()), (1, 0, "2".into())]).unwrap();
        let k = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 0 }, 0).unwrap();
        let one = l.sheets[0].objects[k].clone();
        Arc::make_mut(&mut l.sheets[0]).objects.extend((1..150).map(|_| one.clone()));
        let mut v = SheetView::fresh(l);
        let h = v.sheet().unwrap();
        let f = &mut Fonts::default();
        let page = |v: &mut SheetView, f0, f: &mut Fonts| v.on_paper(&h, Range { f0, c0: 0, f1: f0 + 60, c1: 20 }, (None, None), 1., f).commands.len();
        let n = page(&mut v, 0, f);
        assert_eq!(v.charts.len(), 150);
        // What is kept is what is used: marked, it is still there after drawing it all again.
        v.charts.values_mut().for_each(|g| g.2.clear());
        for _ in 0..5 {
            assert!(page(&mut v, 0, f) < n);
            assert!(v.charts.len() == 150 && v.charts.values().all(|g| g.2.is_empty()));
        }
        for _ in 0..3 {
            page(&mut v, 500, f);
        }
        assert!(v.charts.is_empty());
    }
}
