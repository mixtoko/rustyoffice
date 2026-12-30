//! The objects over the cells with the mouse, the keyboard and the menus: choosing one or several,
//! and moving, sizing, copying, ordering, aligning and grouping them.
use ooxml::light_sort::LightSort as _;
use super::clip_io::Picture;
use super::data_tools::{Group, Tool};
use super::dialog::form::{Form, Item as Field, Values};
use super::*;
use crate::clip::{self, Render};
use crate::sheet_view::picked::{end_of, Grip, TURNS};
use ::spreadsheet::objects_copy::Copied;
use ::spreadsheet::objects_many::{Hold, Item, Order};

/// What can be asked of what is chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Ask {
    Order(Order),
    Group,
    Ungroup,
    /// Left, centre, right, top, middle and bottom.
    Align(u8),
    /// The same gap between them: across, or down.
    Spread(bool),
    FitCell,
    Hold(Hold),
    Place,
    Duplicate,
    /// The mouse chooses objects until Esc, and draws a box around several.
    Arrow,
}
/// What happens to the choice if what is held is let go without moving it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Then {
    Nothing,
    /// Only that one stays.
    Only,
    /// It is not chosen any more.
    Leave,
    /// With Ctrl, the link that all of it has is followed, and what was chosen stays so. `had`: it was too.
    Follow { had: bool },
}
/// Several copied at once, whole for the workbooks of this window.
pub(super) struct Several {
    tab: u64,
    /// What the clipboard has to say for them to be these.
    mark: Vec<u8>,
    what: Copied,
}
struct Out {
    mark: Vec<u8>,
    picture: Picture,
}
impl Render for Out {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::SHAPES, clip::PNG]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        if mime == clip::SHAPES { Some(self.mark.clone()) } else { self.picture.render(mime) }
    }
}
const HOLDS: [(&str, Hold); 3] = [("Mover y cambiar de tamaño con las celdas", Hold::Cells), ("Mover con las celdas sin cambiar de tamaño", Hold::Moves), ("No mover ni cambiar con las celdas", Hold::Nothing)];

const fn ask(a: Ask) -> Action {
    Action::Data(data::DataAction::Tool(Tool::Objects(a)))
}
fn numbers(v: &[Item]) -> Vec<usize> {
    v.iter().filter_map(|x| x.object()).collect()
}
/// What an area over the cells says of one of its objects, not of what floats over the window.
pub(super) fn of_an_object(a: Option<Action>) -> bool {
    matches!(a, Some(Action::Data(data::DataAction::Tool(Tool::Control(_) | Tool::Slicer(..) | Tool::ClearSlicer(_) | Tool::Period(..) | Tool::TimeLevels(_) | Tool::ScrollSlicer(..) | Tool::PivotField(..)))))
}

/// Duplicating has the keys that fill cells down, or underline twice, when no object is chosen.
pub(super) fn shares_key(a: Action) -> Action {
    if a == ask(Ask::Duplicate) {
        calc_cells::order(calc_cells::CellsOp::Fill(::spreadsheet::cells::Side::Down))
    } else if a == Action::WriterLayout(writer_layout::Am::Duplicate) {
        keys::DOUBLE
    } else if a == Action::Letters(letters::Op::Brush) {
        keys::COPY_LOOK
    } else {
        a
    }
}

impl App {
    pub(super) fn picks(&self) -> Vec<Item> {
        if let Some(View::Sheet(v)) = self.view() { v.picks() } else { vec![] }
    }
    fn choose_items(&mut self, v: Vec<Item>) {
        if let Some(s) = self.sheet_view() {
            s.pick(v);
        }
    }

    // ---------- Mouse ----------

    /// A press on an object, on a control to arrange it or on the handles of what is chosen.
    pub(super) fn objects_press(&mut self, a: Option<Action>, m: Mods, x: f32, y: f32, times: u32) -> bool {
        let over = of_an_object(a);
        if !(a.is_none() || over) || self.menu.is_some() || self.dialog.is_some() || self.is_editing() || !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        let sx = self.sheet_x(x, y);
        let arrow = self.calc.arrow;
        let Some(v) = self.sheet_view() else { return false };
        if !inside(v.body(), sx, y) || v.split_at(sx, y).is_some() || v.border_at(sx, y).is_some() || v.break_at(sx, y).is_some() {
            return false;
        }
        let picks = v.picks();
        let grip = v.grip_at(sx, y);
        // A control and the buttons of a slicer are used, unless they are being arranged.
        // With Alt, the one behind the chosen one; after the last, the first again.
        let behind = picks.first().copied().filter(|_| m.alt && picks.len() == 1).filter(|i| v.holds(*i, sx, y)).and_then(|i| v.item_below(sx, y, Some(i)));
        let item = behind.or_else(|| v.item_at(sx, y)).filter(|i| match i {
            _ if arrow => true,
            Item::Control(k) => v.is_picture(*k) || m.ctrl || m.shift && !picks.is_empty() || picks.contains(i),
            Item::Object(_) => !over,
        });
        if grip.is_none() && item.is_none() && !arrow {
            return false;
        }
        if !self.confirm_cell(0, 0) {
            return true;
        }
        self.focus = None;
        self.pressed = (sx, y);
        if let Some(grip) = grip {
            self.dnd = Drag::Object { grip, item: picks[picks.len() - 1], then: Then::Nothing, copies: false };
            return true;
        }
        let Some(item) = item else {
            let add = m.ctrl || m.shift;
            if !add {
                self.choose_items(vec![]);
            }
            self.dnd = Drag::Marquee { add };
            return true;
        };
        if times == 2 && self.double_click_item(item, sx, y) {
            return true;
        }
        let (had, many) = (picks.contains(&item), m.ctrl || m.shift);
        let mut v = if had || many { picks } else { vec![] };
        let follows = m.ctrl && !m.shift && !m.alt && !arrow && times == 1 && self.sheet_view().is_some_and(|v| v.item_at(sx, y) == Some(item) && v.object_link_at(sx, y).is_some());
        let then = match (many, had) {
            _ if follows => Then::Follow { had },
            (true, true) => Then::Leave,
            (false, true) if v.len() > 1 => Then::Only,
            _ => Then::Nothing,
        };
        // The one that was pressed is the main one.
        v.retain(|i| *i != item);
        v.push(item);
        self.choose_items(v);
        // Ctrl is what takes a control that is used with a click: only once chosen it copies it.
        let copies = !m.ctrl || had || item.object().is_some();
        self.dnd = Drag::Object { grip: (0, 0), item, then, copies };
        true
    }
    fn double_click_item(&mut self, item: Item, x: f32, y: f32) -> bool {
        if let Item::Control(k) = item {
            self.choose_items(vec![item]);
            if !self.double_click_object(x, y) {
                self.edit_control(k);
            }
            return true;
        }
        if self.double_click_chart(x, y) || self.go_to_seen(item) {
            return true;
        }
        self.choose_items(vec![item]);
        if self.enter_shape_text(Some((x, y))) {
            // What is dragged from here is chosen in the text.
            if !self.sheet_equation_click(x, y) {
                self.dnd = Drag::ShapeText;
            }
        } else if self.on_shape() {
            self.edit_shape();
        } else if self.chosen_slicer().is_some() {
            self.open_slicer_settings();
        } else {
            return false;
        }
        true
    }
    /// Whether the corners keep the proportion: those of a picture do, and Shift says otherwise.
    fn keeps(&self, shift: bool) -> bool {
        let Some(View::Sheet(v)) = self.view() else { return shift };
        let Some(h) = v.sheet() else { return shift };
        let pictures = v.picks().iter().all(|i| match i {
            Item::Object(k) => h.objects.get(*k).is_some_and(|o| matches!(o.content, ::spreadsheet::Content::Image(_))),
            Item::Control(k) => v.is_picture(*k),
        });
        pictures != shift
    }
    fn dragged(&self, grip: Grip, x: f32, y: f32) -> Vec<(Item, [f64; 4])> {
        let mut d = (x - self.pressed.0, y - self.pressed.1);
        if let Some(View::Sheet(v)) = self.view() {
            d = v.moved(self.pressed, (x, y));
        }
        if grip == TURNS || end_of(grip).is_some() {
            return vec![];
        }
        if d.0.abs() < 4. && d.1.abs() < 4. {
            return vec![];
        }
        let (still, keep) = (grip == (0, 0), self.mods.shift);
        // Moved with Shift, only across or only down.
        if still && keep {
            if d.0.abs() > d.1.abs() { d.1 = 0. } else { d.0 = 0. }
        }
        let corner = grip.0 != 0 && grip.1 != 0;
        let keep = !still && if corner { self.keeps(keep) } else { keep };
        if let Some(View::Sheet(v)) = self.view() { v.drag_from(grip, d, keep, self.mods.alt) } else { vec![] }
    }
    /// How much what is chosen is turned with the mouse there: one is left at that angle, and several
    /// are turned that much.
    fn turned_to(&self, x: f32, y: f32) -> Option<(Vec<usize>, f32)> {
        let Some(View::Sheet(v)) = self.view() else { return None };
        let moved = (x - self.pressed.0).abs().max((y - self.pressed.1).abs()) >= 4.;
        let which = v.turnable().map(|t| vec![t.0]).or_else(|| v.turnable_together())?;
        Some((which, v.angle_to(x, y, self.mods.shift)?)).filter(|_| moved)
    }
    /// Esc with the mouse still down: everything stays where it was, and chosen.
    pub(super) fn drop_drag(&mut self) -> bool {
        let dragging = matches!(self.dnd, Drag::Object { .. });
        if dragging {
            self.dnd = Drag::No;
            // The key may have gone to another document.
            for v in self.tabs.iter_mut().filter_map(|p| if let View::Sheet(v) = &mut p.view { Some(v) } else { None }) {
                v.picked.ghosts.clear();
                v.picked.line = None;
                v.picked.sites.clear();
            }
        }
        dragging
    }
    pub(super) fn objects_drag(&mut self, grip: Grip, x: f32, y: f32) -> (bool, Cursor) {
        if grip == TURNS {
            let to = self.turned_to(x, y);
            if let Some(v) = self.sheet_view() {
                let side = if v.rtl() { -1. } else { 1. };
                v.picked.ghosts = match to {
                    Some((k, turn)) if k.len() > 1 => v.sheet().and_then(|h| h.turned_together(&k, turn)).unwrap_or_default().iter().map(|s| (s.to, s.turn * side)).collect(),
                    to => to.and_then(|t| Some((v.box_of(&v.picks())?, t.1 * side))).into_iter().collect(),
                };
            }
            return (true, Cursor::Hand);
        }
        if let Some(end) = end_of(grip) {
            self.drag_end(end, x, y);
            return (true, Cursor::Crosshair);
        }
        let to = self.dragged(grip, x, y);
        let mut lean = 0.;
        if let Some(v) = self.sheet_view() {
            v.picked.ghosts = to.into_iter().map(|t| (t.1, v.leans(t.0))).collect();
            lean = v.lean();
        }
        (true, if grip == (0, 0) { Cursor::Hand } else { grip_cursor(grip, lean) })
    }
    /// What was held with Ctrl by its link: moved, it is copied as any other. Returns where it leads if it was not.
    pub(super) fn follow_release(&mut self, (item, had): (Item, bool), copies: bool, x: f32, y: f32) -> Option<std::sync::Arc<str>> {
        if !self.dragged((0, 0), x, y).is_empty() {
            self.objects_release((0, 0), (item, Then::Nothing), copies, x, y);
            return None;
        }
        let v = self.sheet_view()?;
        v.picked.ghosts.clear();
        let to = v.object_link_at(x, y)?.target.clone();
        if !had {
            let mut picks = v.picks();
            picks.retain(|i| *i != item);
            self.choose_items(picks);
        }
        Some(to)
    }
    pub(super) fn objects_release(&mut self, grip: Grip, (item, then): (Item, Then), copies: bool, x: f32, y: f32) {
        if grip == TURNS {
            let (to, picks) = (self.turned_to(x, y), self.picks());
            if let Some(v) = self.sheet_view() {
                v.picked.ghosts.clear();
            }
            if let Some((k, turn)) = to {
                self.edit(|e, v| match k[..] {
                    [k] => e.turn_shape(&mut v.workbook, v.idx, k, turn),
                    _ => e.turn_together(&mut v.workbook, v.idx, &k, turn),
                });
                self.choose_items(picks);
            }
            return;
        }
        if let Some(end) = end_of(grip) {
            return self.release_end(end, x, y);
        }
        let to = self.dragged(grip, x, y);
        let copy = copies && self.mods.ctrl;
        let Some(v) = self.sheet_view() else { return };
        v.picked.ghosts.clear();
        let mut picks = v.picks();
        let Some((first, b)) = to.first().copied() else {
            match then {
                Then::Only => self.choose_items(vec![item]),
                Then::Leave => {
                    picks.retain(|i| *i != item);
                    self.choose_items(picks);
                }
                Then::Nothing | Then::Follow { .. } => {}
            }
            return;
        };
        if copy && grip == (0, 0) {
            let from = v.sheet().and_then(|h| h.item_box(first)).unwrap_or(b);
            return self.copy_beside((b[0] - from[0], b[1] - from[1]));
        }
        self.place_picks(to);
    }
    /// Where the end of a line that is held goes with the mouse there; with Shift, in steps of 45 degrees.
    fn end_to(&self, end: usize, x: f32, y: f32) -> Option<(usize, (f64, f64))> {
        let Some(View::Sheet(v)) = self.view() else { return None };
        if (x - self.pressed.0).abs().max((y - self.pressed.1).abs()) < 4. {
            return None;
        }
        let (k, mut p) = (v.lone_line()?, v.sheet_point(x, y)?);
        if self.mods.shift {
            let from = v.sheet()?.line_ends(k)?[1 - end];
            let d = super::impress::transform::straight((0., 0.), ((p.0 - from.0) as f32, (p.1 - from.1) as f32), true);
            p = (from.0 + f64::from(d.0), from.1 + f64::from(d.1));
        }
        Some((k, (p.0.max(0.), p.1.max(0.))))
    }
    fn drag_end(&mut self, end: usize, x: f32, y: f32) {
        let to = self.end_to(end, x, y);
        self.show_sites(to.map(|t| t.1).as_slice(), to.map(|t| t.0));
        if let Some(v) = self.sheet_view() {
            let ends = to.and_then(|(k, p)| {
                let h = v.sheet()?;
                // The other one, if it is glued, is on its site: which one it is, the drawing says when it is let go.
                let ::spreadsheet::Content::Shape(s) = &h.objects.get(k)?.content else { return None };
                let mut joins = [None; 2];
                joins[1 - end] = s.joins[1 - end].and_then(|_| h.join_near(h.line_ends(k)?[1 - end], 2., Some(k))).map(|n| n.join);
                h.drop_end(k, end, p, joins, v.sticks())
            });
            v.picked.line = ends.map(|e| (e.0[0], e.0[1]));
        }
    }
    fn release_end(&mut self, end: usize, x: f32, y: f32) {
        let to = self.end_to(end, x, y);
        if let Some(v) = self.sheet_view() {
            v.picked.line = None;
            v.picked.sites.clear();
        }
        let Some((k, p)) = to else { return };
        self.edit(|e, v| {
            let joins = e.line_joins(&v.workbook, v.idx, k);
            let to = v.sheet().and_then(|h| h.drop_end(k, end, p, joins, v.sticks()));
            to.map_or(Ok(()), |(ends, joins)| e.set_line_ends(&mut v.workbook, v.idx, k, ends, joins))
        });
        self.choose_items(vec![Item::Object(k)]);
    }
    pub(super) fn marquee_drag(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let b = self.marquee(x, y);
        if let Some(v) = self.sheet_view() {
            v.ghost = Some(b);
        }
        (true, Cursor::Crosshair)
    }
    fn marquee(&self, x: f32, y: f32) -> Rect {
        let (a, b) = self.pressed;
        [x.min(a), y.min(b), (x - a).abs(), (y - b).abs()]
    }
    pub(super) fn marquee_release(&mut self, add: bool, x: f32, y: f32) {
        let b = self.marquee(x, y);
        let Some(v) = self.sheet_view() else { return };
        v.ghost = None;
        let mut picks = if add { v.picks() } else { vec![] };
        picks.extend(v.items_inside(b).into_iter().filter(|i| !picks.contains(i)).collect::<Vec<_>>());
        v.pick(picks);
    }
    /// The cursor over an object or a handle.
    pub(super) fn objects_cursor(v: &crate::sheet_view::SheetView, x: f32, y: f32) -> Option<Cursor> {
        if v.over_writing(x, y) {
            return Some(Cursor::Text);
        }
        v.grip_at(x, y).map(|g| grip_cursor(g, v.lean())).or_else(|| v.object_at(x, y).map(|_| Cursor::Arrow))
    }

    // ---------- Changes ----------

    /// Puts what is chosen in other places; it stays chosen.
    fn place_picks(&mut self, to: Vec<(Item, [f64; 4])>) {
        let picks = self.picks();
        self.edit(|e, v| e.place_items(&mut v.workbook, v.idx, &to));
        self.choose_items(picks);
    }
    pub(super) fn remove_picks(&mut self) {
        let picks = self.picks();
        if !picks.is_empty() && self.edit(|e, v| e.remove_items(&mut v.workbook, v.idx, &picks)).is_some() {
            self.choose_items(vec![]);
        }
    }
    /// Copies of what is chosen, that much further.
    fn copy_beside(&mut self, by: (f64, f64)) {
        let picks = self.picks();
        match self.edit(|e, v| e.duplicate_items(&mut v.workbook, v.idx, &picks, by)) {
            Some((new, out)) => {
                self.choose_items(new);
                if out > 0 {
                    self.notify("Algunos objetos no se pueden copiar");
                }
            }
            None => self.choose_items(picks),
        }
    }
    /// Ctrl+D with objects chosen. False if there are none.
    pub(super) fn duplicate_picks(&mut self) -> bool {
        let any = !self.picks().is_empty();
        if any {
            self.copy_beside((16., 16.));
        }
        any
    }
    /// Ctrl+A with objects chosen: all of them. False if there are none.
    pub(super) fn all_picks(&mut self) -> bool {
        let Some(v) = self.sheet_view().filter(|v| v.main_pick().is_some()) else { return false };
        let all = v.all_items();
        v.pick(all);
        true
    }
    pub(super) fn objects_ask(&mut self, a: Ask) {
        if a == Ask::Arrow {
            self.calc.arrow = !self.calc.arrow;
            if self.calc.arrow {
                self.notify("Arrastra un recuadro para elegir objetos. Esc para terminar");
            }
            return;
        }
        let picks = self.picks();
        let Some(v) = self.sheet_view() else { return };
        let Some((h, all)) = v.sheet().zip(v.box_of(&picks)) else { return self.notify("Elige antes un objeto pulsando en él") };
        let objects = numbers(&picks);
        let boxes: Vec<(Item, [f64; 4])> = picks.iter().filter_map(|i| Some((*i, h.item_box(*i)?))).collect();
        let back = |v: Vec<usize>| {
            let mut o = v.into_iter().map(Item::Object);
            picks.iter().filter_map(|i| if i.object().is_some() { o.next() } else { Some(*i) }).collect::<Vec<_>>()
        };
        match a {
            Ask::Order(to) => {
                if let Some(now) = self.edit(|e, v| e.order_items(&mut v.workbook, v.idx, &objects, to)) {
                    let now = back(now);
                    return self.choose_items(now);
                }
                self.choose_items(picks);
            }
            Ask::Group => match self.edit(|e, v| e.group_items(&mut v.workbook, v.idx, &objects)) {
                Some(k) => self.choose_items(vec![Item::Object(k)]),
                None => self.choose_items(picks),
            },
            Ask::Ungroup => match self.edit(|e, v| e.ungroup_items(&mut v.workbook, v.idx, &objects)) {
                Some(now) => self.choose_items(now.into_iter().map(Item::Object).collect()),
                None => self.choose_items(picks),
            },
            Ask::Hold(to) => {
                self.edit(|e, v| e.hold_items(&mut v.workbook, v.idx, &objects, to));
                self.choose_items(picks);
            }
            Ask::FitCell => {
                let cell = |b: [f64; 4]| {
                    let p = ::spreadsheet::objects::point(&h, b[0], b[1]);
                    let r = h.merged.iter().find(|r| r.contains(p.row, p.col)).copied().unwrap_or(::spreadsheet::Range::single(p.row, p.col));
                    let (x, y) = (h.width.pos(r.c0), h.height.pos(r.f0));
                    [x, y, h.width.pos(r.c1 + 1) - x, h.height.pos(r.f1 + 1) - y]
                };
                self.place_picks(boxes.into_iter().map(|(i, b)| (i, cell(b))).collect());
            }
            Ask::Align(_) if boxes.len() < 2 => self.notify("Elige antes dos objetos o más"),
            Ask::Align(k) => {
                // The left that is seen is the end of a sheet from right to left.
                let k = if h.rtl && k < 3 { 2 - k } else { k };
                let (axis, part) = ((k / 3) as usize, f64::from(k % 3) / 2.);
                let to = boxes.into_iter().map(|(i, mut b)| {
                    b[axis] = all[axis] + (all[axis + 2] - b[axis + 2]) * part;
                    (i, b)
                });
                self.place_picks(to.collect());
            }
            Ask::Spread(_) if boxes.len() < 3 => self.notify("Elige antes tres objetos o más"),
            Ask::Spread(across) => {
                let axis = usize::from(!across);
                let mut v = boxes;
                v.light_sort_by(|a, b| (a.1[axis] + a.1[axis + 2] / 2.).total_cmp(&(b.1[axis] + b.1[axis + 2] / 2.)));
                let gap = (all[axis + 2] - v.iter().map(|b| b.1[axis + 2]).sum::<f64>()) / (v.len() - 1) as f64;
                let mut at = all[axis];
                for (_, b) in &mut v {
                    b[axis] = at;
                    at += b[axis + 2] + gap;
                }
                self.place_picks(v);
            }
            Ask::Duplicate => {
                self.duplicate_picks();
            }
            Ask::Place => self.open_place(picks, all),
            Ask::Arrow => {}
        }
    }
    /// The entries to arrange what is chosen; `g` says which menu.
    pub(super) fn objects_menu(&mut self, g: Group) -> Vec<bar::Choice> {
        let arrow = self.calc.arrow;
        let picks = self.picks();
        let k = numbers(&picks);
        let Some(View::Sheet(v)) = self.view() else { return vec![] };
        let (l, i) = (&v.workbook, v.idx);
        let marked = |s: &str, on: bool| if on { format!("{} ✓", crate::lang::tr(s)) } else { crate::lang::tr(s).to_string() };
        match g {
            Group::Align => {
                let mut o: Vec<bar::Choice> = ["Izquierda", "Centro", "Derecha", "Arriba", "Medio", "Abajo"].iter().enumerate().map(|(k, n)| op(crate::lang::trc("vertical", n), "", ask(Ask::Align(k as u8))).only_if(picks.len() > 1)).collect();
                o.push(rule());
                o.extend([("Distribuir en horizontal", true), ("Distribuir en vertical", false)].map(|(n, across)| op(n, "", ask(Ask::Spread(across))).only_if(picks.len() > 2)));
                o
            }
            Group::Hold => {
                let now = |to: Hold| !k.is_empty() && l.sheets.get(i).is_some_and(|h| k.iter().all(|k| h.objects.get(*k).is_some_and(|o| o.anchor.hold() == to)));
                HOLDS.map(|(n, to)| op(marked(n, now(to)), "", ask(Ask::Hold(to))).only_if(!k.is_empty())).to_vec()
            }
            _ => {
                let some = !k.is_empty();
                let any = !picks.is_empty();
                let menu = |s: &str, g: Group| op(format!("{} ▸", crate::lang::tr(s)), "", Action::Data(data::DataAction::Tool(Tool::Menu(g))));
                vec![
                    op("Traer al frente", "", ask(Ask::Order(Order::Front))).only_if(some),
                    op("Adelante un puesto", "", ask(Ask::Order(Order::Forward))).only_if(some),
                    op("Atrás un puesto", "", ask(Ask::Order(Order::Backward))).only_if(some),
                    op("Enviar al fondo", "", ask(Ask::Order(Order::Back))).only_if(some),
                    rule(),
                    menu("Alinear y distribuir", Group::Align).only_if(picks.len() > 1),
                    op("Agrupar", "", ask(Ask::Group)).only_if(k.len() > 1 && k.len() == picks.len() && k.iter().all(|k| l.can_join(i, *k))),
                    op("Desagrupar", "", ask(Ask::Ungroup)).only_if(k.iter().any(|k| l.is_group(i, *k))),
                    rule(),
                    op("Ajustar a la celda", "", ask(Ask::FitCell)).only_if(any),
                    menu("Al cambiar las celdas", Group::Hold).only_if(some),
                    op("Posición y tamaño…", "F4", ask(Ask::Place)).only_if(any),
                    op("Duplicar", "Ctrl+D", ask(Ask::Duplicate)).only_if(any),
                    Self::to_sheet_entry().only_if(any),
                    rule(),
                    op(marked("Seleccionar objetos", arrow), "", ask(Ask::Arrow)),
                ]
            }
        }
    }
    /// What the menu of the right button over an object has besides what is its own.
    pub(super) fn arrange_entries(&mut self) -> Vec<bar::Choice> {
        let mut v = vec![
            op(format!("{} ▸", crate::lang::tr("Organizar")), "", Action::Data(data::DataAction::Tool(Tool::Menu(Group::Arrange)))),
            op("Posición y tamaño…", "F4", ask(Ask::Place)),
            op("Duplicar", "Ctrl+D", ask(Ask::Duplicate)),
            Self::to_sheet_entry(),
        ];
        // Only a group may be a diagram: for anything else the file is not read again just to show a menu.
        let group = self.sheet_view().is_some_and(|v| matches!(v.picks()[..], [Item::Object(k)] if v.workbook.is_group(v.idx, k)));
        if group && self.load_editing() {
            v.splice(0..0, self.diagram_choice());
        }
        v
    }
    /// Exact place and size, in the unit of the preferences.
    fn open_place(&mut self, picks: Vec<Item>, b: [f64; 4]) {
        use super::measures;
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let k = numbers(&picks);
        let holds = |to: Hold| k.iter().all(|k| h.objects.get(*k).is_some_and(|o| o.anchor.hold() == to));
        let was = HOLDS.iter().position(|x| holds(x.1));
        let keep = self.keeps(false);
        let shown = b.map(|v| measures::show(v as f32 * 0.75));
        let mut items = vec![Field::Text(1, "Horizontal (cm)", 90., ""), Field::Text(2, "Vertical (cm)", 90., ""), Field::Text(3, "Ancho (cm)", 90., ""), Field::Text(4, "Alto (cm)", 90., ""), Field::Check(5, "Mantener la proporción", keep)];
        if !k.is_empty() {
            let mut names: Vec<String> = HOLDS.iter().map(|x| crate::lang::tr(x.0).to_string()).collect();
            if was.is_none() {
                names.push("…".into());
            }
            items.push(Field::Choice(6, "Al cambiar las celdas", names, was.unwrap_or(3)));
        }
        let mut texts: Vec<(u8, String)> = (1..).zip(shown.clone()).collect();
        // Of several, the one that they share; a number is for each one of them, as in Excel.
        let turns: Option<Vec<f32>> = picks.iter().map(|i| h.objects.get(i.object()?)?.content.turn()).collect();
        let turn = turns.filter(|v| !v.is_empty()).map(|v| v.iter().all(|t| *t == v[0]).then_some(v[0]));
        let angle = |v: f32| crate::regional::decimal(((v * 10.).round() / 10.).to_string());
        let said = turn.map(|t| t.map_or(String::new(), angle));
        if let Some(t) = &said {
            items.insert(5, Field::Text(7, "Giro (°)", 90., ""));
            texts.push((7, t.clone()));
        }
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut to = b;
            for (k, x) in to.iter_mut().enumerate() {
                let s = v.text(k as u8 + 1);
                // What was not touched stays exact.
                if s != shown[k] {
                    *x = f64::from(measures::between(s, if k < 2 { 0. ..=100_000. } else { 0. ..=10_000. })?) / 0.75;
                }
            }
            if v.on(5) && b[2] > 0. && b[3] > 0. {
                match (to[2] != b[2], to[3] != b[3]) {
                    (true, false) => to[3] = b[3] * to[2] / b[2],
                    (false, true) => to[2] = b[2] * to[3] / b[3],
                    _ => {}
                }
            }
            let hold = HOLDS.get(v.choice(6)).map(|x| x.1).filter(|_| !k.is_empty() && was != Some(v.choice(6)));
            let place = if to == b { vec![] } else { app.sheet_view().map(|s| s.fit_items(&picks, to)).unwrap_or_default() };
            let turn = match said.as_ref().filter(|t| v.text(7) != t.as_str()) {
                Some(_) => Some((&k[..], v.number(7)? as f32)),
                None => None,
            };
            if place.is_empty() && hold.is_none() && turn.is_none() {
                return Ok(());
            }
            let done = app.dialog_edit(|e, v| e.settle_items(&mut v.workbook, v.idx, &place, &k, hold, turn));
            app.choose_items(picks.clone());
            done
        };
        let mut f = Form::new("Posición y tamaño", items, Box::new(apply));
        f.labels = 180.;
        self.open_form(f, texts);
    }

    // ---------- Keyboard ----------

    /// The keys of what is chosen. The ones it does not know go on to what they are elsewhere.
    pub(super) fn objects_key(&mut self, k: Key, m: Mods) -> bool {
        if k == Key::Esc && self.calc.arrow {
            self.calc.arrow = false;
            self.choose_items(vec![]);
            return true;
        }
        let picks = self.picks();
        if picks.is_empty() {
            return false;
        }
        let d = match k {
            Key::Delete | Key::Backspace if !m.ctrl => {
                self.remove_picks();
                return true;
            }
            Key::Tab if !m.ctrl && !m.alt => {
                if let Some(v) = self.sheet_view() {
                    v.next_item(m.shift);
                }
                return true;
            }
            Key::F4 if !m.ctrl && !m.alt && !m.shift => {
                if self.can_edit() {
                    self.objects_ask(Ask::Place);
                }
                return true;
            }
            Key::Esc => {
                if !self.drop_drag() {
                    self.choose_items(vec![]);
                }
                return true;
            }
            Key::Left => (-1., 0.),
            Key::Right => (1., 0.),
            Key::Up => (0., -1.),
            Key::Down => (0., 1.),
            _ => return false,
        };
        if m.ctrl {
            return false;
        }
        // Eight pixels of the sheet, or one with Alt.
        let Some(View::Sheet(v)) = self.view() else { return false };
        let step = if m.alt { 1. } else { 8. } * v.zoom();
        let d = (d.0 * step, d.1 * step);
        let grip = if m.shift { (i8::from(d.0 != 0.), i8::from(d.1 != 0.)) } else { (0, 0) };
        let to = v.drag_items(grip, d, false);
        self.place_picks(to);
        if let Some(v) = self.sheet_view() {
            v.reveal_picks();
        }
        true
    }

    // ---------- Clipboard ----------

    /// Copies what is chosen when it is several, or a control. `None` if it is not.
    pub(super) fn copy_picks(&mut self, cut: bool) -> Option<Option<WindowCommand>> {
        let picks = self.picks();
        // A picture alone, as it is: its size, its name, its crop…
        let image = self.lone_picture(&picks);
        // Nor a group with charts, that go on reading the cells of this workbook.
        let one = image.is_some() || self.lone_group_of_charts(&picks);
        if picks.is_empty() || picks.len() == 1 && picks[0].object().is_some() && !one {
            return None;
        }
        if cut && !self.can_edit() {
            return Some(None);
        }
        // For what they have and is not known here.
        self.load_editing();
        let fonts = &mut self.fonts;
        let p = self.tabs.get_mut(self.current)?;
        let View::Sheet(v) = &mut p.view else { return None };
        let (what, group) = match p.editor.as_mut() {
            Some(e) => {
                let group = match picks[0].object().filter(|_| one) {
                    Some(k) => e.loose_shape(&v.workbook, v.idx, k),
                    None => e.loose_group(&v.workbook, v.idx, &picks),
                };
                (e.copy_items(&v.workbook, v.idx, &picks), group.and_then(|s| super::shape_clip::shared(s).bytes(e.theme_part().as_deref())))
            }
            None => (Copied::default(), None),
        };
        if let Some(d) = image.as_ref().filter(|_| what.is_empty() && !cut) {
            self.offer(super::clip_io::Image(d.clone()));
            return Some(Some(WindowCommand::Copy(String::new())));
        }
        if what.is_empty() || cut && what.left_out > 0 {
            self.notify("Algunos objetos no se pueden copiar");
            return Some(None);
        }
        let (commands, w, h) = v.drawn_items(&picks, fonts);
        let edge = 3.;
        let picture = Picture { commands, area: [-edge, -edge, w + 2. * edge, h + 2. * edge], ppi: 96. };
        // Those that are not all shapes are whole only here; for the rest they are a picture.
        let tab = p.id;
        let object = if group.is_none() { self.sheet_object_out(&picture) } else { None };
        let mark = group.or(object).unwrap_or_else(|| {
            self.calc.copies += 1;
            format!("rustyoffice sheet objects {} {}", ooxml::own_number(), self.calc.copies).into_bytes()
        });
        let left_out = what.left_out > 0;
        self.calc.several = Some(Several { tab, mark: mark.clone(), what });
        match image {
            Some(d) => self.offer(clip::Both(Arc::new(clip::Ready(clip::SHAPES, Arc::new(mark))), Arc::new(super::clip_io::Image(d)))),
            None => self.offer(Out { mark, picture }),
        }
        if cut {
            self.remove_picks();
        } else if left_out {
            self.notify("Algunos objetos no se pueden copiar");
        }
        Some(Some(WindowCommand::Copy(String::new())))
    }
    fn lone_group_of_charts(&mut self, picks: &[Item]) -> bool {
        let [one] = picks else { return false };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return false };
        one.object().is_some_and(|k| h.charts().any(|(at, _)| at.object == k && at.member.is_some()))
    }
    /// The data of a picture, if it is all that is chosen.
    fn lone_picture(&mut self, picks: &[Item]) -> Option<Arc<Vec<u8>>> {
        let [one] = picks else { return None };
        match &self.sheet_view()?.sheet()?.objects.get(one.object()?)?.content {
            ::spreadsheet::Content::Image(d) => Some(d.data.clone()),
            _ => None,
        }
    }
    /// Whether these are the last ones copied in this window.
    pub(super) fn copied_here(&self, b: &[u8]) -> bool {
        self.calc.several.as_ref().is_some_and(|s| s.mark == b)
    }
    /// Several copied in this window, in the sheet in view. False if that is not what there is.
    pub(super) fn paste_picks(&mut self, b: &[u8]) -> bool {
        if !matches!(self.view(), Some(View::Sheet(_))) || self.calc.several.as_ref().is_none_or(|s| s.mark != b) {
            return false;
        }
        // With the look of the other workbook, what the clipboard says; there may be more than it can.
        let elsewhere = self.calc.several.as_ref().map(|s| s.tab) != self.tabs.get(self.current).map(|p| p.id);
        if elsewhere && self.keeps_look() && presentation::edit::is_clip(b) {
            return false;
        }
        if elsewhere && presentation::edit::is_clip(b) {
            self.pasting.took = Some(super::paste_look::Took::Themed);
        }
        if !self.can_edit() {
            return true;
        }
        let Some((sheet, _, (f, c))) = self.active() else { return true };
        let Some(s) = self.calc.several.take() else { return true };
        let here = self.tabs.get(self.current).is_some_and(|p| p.id == s.tab);
        let (before, name) = (self.sheets(), crate::lang::tr("Datos del gráfico"));
        let new = self.edit(|e, v| {
            let to = v.workbook.sheets.get(sheet).map_or((0., 0.), |h| (h.width.pos(c), h.height.pos(f)));
            e.paste_items(&mut v.workbook, sheet, to, &s.what, here, name)
        });
        self.calc.several = Some(s);
        if let Some(new) = new {
            self.choose_items(new);
            self.say_new_sheets(before);
        }
        true
    }
}
/// `lean`: how much what is held is turned.
fn grip_cursor(g: Grip, lean: f32) -> Cursor {
    if g == TURNS {
        return Cursor::Hand;
    }
    if end_of(g).is_some() {
        return Cursor::Crosshair;
    }
    // The way it goes on the screen, to the nearest eighth of a turn.
    let way = f32::from(g.1).atan2(f32::from(g.0)) + lean.to_radians();
    let near = |v: f32| (v * 1.3).round() as i8;
    match (near(way.cos()), near(way.sin())) {
        (_, 0) => Cursor::ColResize,
        (0, _) => Cursor::RowResize,
        _ => Cursor::Crosshair,
    }
}

#[cfg(test)]
#[path = "objects_tests.rs"]
mod tests;
