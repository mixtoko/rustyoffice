//! Pointing at cells from a dialog: with the keyboard in a field for cells, a click or a drag on
//! the sheet behind writes them in it, also from another sheet. Dialogs move by their title, to
//! see what they cover.
use super::data::{DataAction, Panel};
use super::dialog::form::range_text;
use super::dialog::Act;
use super::*;
use ::spreadsheet::names::absolute_ref;
use ::spreadsheet::{Range, MAX_COLS, MAX_ROWS};

/// What a field takes from the cells that are pointed at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Points {
    No,
    /// The first of them.
    Cell,
    Range,
    /// One range or more: with Ctrl, one more after this.
    Several(&'static str),
    /// The same, of the sheet the dialog was opened in.
    Here,
    /// With its sheet and its dollars.
    Name,
    /// Within a formula: with the dollars, and an equals sign before if there is nothing.
    Formula,
    /// Within a formula that has no sign.
    Argument,
    /// Whole rows, as `1:2`, and columns.
    Rows,
    Columns,
}
struct Pointed {
    field: FieldId,
    how: Points,
    /// The field without what is being pointed at, to put another in its place, and with it.
    base: TextField,
    after: String,
    from: (u32, u32),
}
#[derive(Default)]
pub(super) struct Pointer {
    now: Option<Pointed>,
    /// The tab and the sheet the dialog was opened in, if another sheet was looked at.
    home: Option<(u64, usize)>,
    /// The box of the dialog that was painted, how far it was moved, and its title.
    pub frame: Option<Rect>,
    moved: (f32, f32),
    title: String,
}
/// Height of the title of a dialog, to hold it.
const TITLE: f32 = 40.;

impl App {
    /// Where a box goes: where it would, moved as it was with the mouse.
    pub(super) fn placed(&mut self, title: &str, [x, y, w, h]: Rect, [aw, ah]: [f32; 2]) -> (f32, f32) {
        let p = &mut self.pointer;
        if p.title != title {
            (p.title, p.moved) = (title.to_string(), (0., 0.));
        }
        // Some of the title is always in sight.
        let nx = (x + p.moved.0).clamp((80. - w).min(x), (aw - 80.).max(x));
        let ny = (y + p.moved.1).clamp(y.min(0.), (ah - TITLE).max(y));
        p.moved = (nx - x, ny - y);
        p.frame = Some([nx, ny, w, h]);
        (nx, ny)
    }
    /// The field with the keyboard, if it takes cells.
    fn pointed_field(&self) -> Option<(FieldId, Points)> {
        let Some(View::Sheet(_)) = self.view() else { return None };
        if let Some(d) = &self.dialog {
            let id = d.focus;
            return Some((FieldId::Dialog(id), d.points()?));
        }
        match self.data.panel.as_ref()? {
            Panel::GoalSeek(p) => p.points(),
            Panel::Pivot(p) => p.focus,
            _ => false,
        }
        .then(|| self.data_focused().map(|i| (FieldId::Data(i), Points::Cell)))
        .flatten()
    }
    /// Whether the mouse is over the sheet behind a dialog that takes its cells.
    pub(super) fn over_pointed(&self, x: f32, y: f32) -> bool {
        self.menu.is_none()
            && self.prompt.is_none()
            && matches!(self.area(x, y), Some(Action::Dialog(Act::Nothing) | Action::Data(DataAction::Focus(u8::MAX))))
            && self.pointer.frame.is_some_and(|c| !inside(c, x, y))
            && inside(self.content, x, y)
            && self.pointed_field().is_some()
    }
    /// A press on a dialog or on what is behind it.
    pub(super) fn pointer_press(&mut self, a: Option<Action>, x: f32, y: f32, m: Mods) -> bool {
        if self.menu.is_some() || self.prompt.is_some() || !matches!(a, Some(Action::Dialog(Act::Nothing) | Action::Data(DataAction::Focus(u8::MAX)))) {
            return false;
        }
        let Some(c) = self.pointer.frame else { return false };
        if inside(c, x, y) {
            if y >= c[1] + TITLE {
                return false;
            }
            self.dnd = Drag::Panel { by: (x - self.pointer.moved.0, y - self.pointer.moved.1) };
            return true;
        }
        let Some((field, how)) = self.pointed_field() else { return false };
        if let Some(i) = self.areas.iter().rev().filter(|z| inside(z.0, x, y)).find_map(|z| if let Action::Sheet(i) = z.1 { Some(i) } else { None }) {
            self.look_at_sheet(i, how);
            return true;
        }
        if !inside(self.content, x, y) {
            return false;
        }
        let x = self.pointed_x(x, y);
        let Some((a, b)) = self.sheet_view().and_then(|v| v.place(x, y)).and_then(sheet::ends) else { return false };
        let last = self.pointer.now.take().filter(|p| p.field == field);
        let Some(f) = self.field(field) else { return false };
        let mut base = f.clone();
        match how {
            Points::Several(_) | Points::Here if m.ctrl => base.set(base.text.len(), false),
            Points::Several(s) if s != "\n" => base.all(),
            Points::Several(_) | Points::Formula | Points::Argument => {
                // Another cell instead of the one before.
                if let Some(p) = last.filter(|p| p.after == base.text) {
                    base = p.base;
                }
            }
            _ => base.all(),
        }
        if m.ctrl && !base.text.trim_end().is_empty() {
            match how {
                Points::Several(s) if !base.text.ends_with(s) => base.insert(s),
                Points::Here => base.insert(" "),
                _ => {}
            }
        }
        self.pointer.now = Some(Pointed { field, how, base, after: String::new(), from: a });
        self.point_to(b);
        self.dnd = Drag::Pointing;
        true
    }
    fn pointed_x(&self, x: f32, y: f32) -> f32 {
        match self.view() {
            Some(View::Sheet(v)) if v.rtl() && (inside(v.body(), x, y) || inside(v.view_area(), x, y)) => v.mirror_x(x),
            _ => x,
        }
    }
    pub(super) fn pointer_drag(&mut self, x: f32, y: f32) {
        let x = self.pointed_x(x, y);
        if let Some((_, b)) = self.sheet_view().and_then(|v| v.place(x, y)).and_then(sheet::ends) {
            self.point_to(b);
        }
    }
    pub(super) fn panel_drag(&mut self, by: (f32, f32), x: f32, y: f32) {
        self.pointer.moved = (x - by.0, y - by.1);
    }
    /// From where it was pressed to this cell.
    fn point_to(&mut self, b: (u32, u32)) {
        let home = self.pointer.home.map(|h| h.1);
        let Some(Pointed { how, base, from, field, .. }) = &self.pointer.now else { return };
        let (how, mut base, a, field) = (*how, base.clone(), *from, *field);
        let Some(v) = self.sheet_view() else { return };
        let (i, here) = (v.idx, home.unwrap_or(v.idx));
        let r = Range { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) };
        // A merged cell is one.
        let whole = v.sheet().and_then(|h| h.merged_at(r.f0, r.c0)).filter(|m| *m == r || r.is_single());
        let r = if how == Points::Cell { Range::single(r.f0, r.c0) } else { whole.map_or(r, |m| Range::single(m.f0, m.c0)) };
        let columns = |r: Range| format!("{}:{}", ::spreadsheet::letters(r.c0), ::spreadsheet::letters(r.c1));
        let rows = |r: Range| format!("{}:{}", r.f0 + 1, r.f1 + 1);
        let absolute = |r| {
            let t = absolute_ref(&v.workbook, i, r);
            if i == here { t.rsplit_once('!').map(|x| x.1.to_string()).unwrap_or(t) } else { t }
        };
        let t = match how {
            Points::No => return,
            Points::Cell | Points::Range | Points::Several(_) | Points::Here => range_text(&v.workbook, here, (i, r)),
            Points::Argument if r.f0 == 0 && r.f1 == MAX_ROWS - 1 && i == here => columns(r),
            Points::Argument if r.c0 == 0 && r.c1 == MAX_COLS - 1 && i == here => rows(r),
            Points::Argument => range_text(&v.workbook, here, (i, r)),
            Points::Name => format!("={}", absolute_ref(&v.workbook, i, r)),
            Points::Formula if base.text.is_empty() || base.selected() == base.text => format!("={}", absolute(r)),
            Points::Formula => absolute(r),
            Points::Rows => rows(r),
            Points::Columns => columns(r),
        };
        v.fill = Some(r);
        base.insert(&t);
        let after = base.text.clone();
        if let Some(f) = self.field(field) {
            *f = base;
        }
        if let (FieldId::Dialog(id), Some(d)) = (field, &mut self.dialog) {
            d.is_typed(id);
            d.note = None;
        }
        if let Some(p) = &mut self.pointer.now {
            p.after = after;
        }
    }
    /// Another sheet, to point at its cells; the dialog comes back to its own when it does something.
    fn look_at_sheet(&mut self, i: usize, how: Points) {
        if matches!(how, Points::Here | Points::Rows | Points::Columns) {
            return;
        }
        let tab = self.current_tab();
        let Some(v) = self.sheet_view() else { return };
        let from = v.idx;
        v.fill = None;
        if i != from {
            v.go_to_sheet(i);
            self.pointer.home.get_or_insert((tab, from));
        }
    }
    /// Nothing is being pointed at any more: the sheet is as the dialog found it.
    pub(super) fn stop_pointing(&mut self) {
        let home = self.pointer.home.take();
        let had = self.pointer.now.take().is_some();
        if !had && home.is_none() {
            return;
        }
        let tab = self.current_tab();
        if let Some(v) = self.sheet_view() {
            v.fill = None;
            if let Some((_, i)) = home.filter(|h| h.0 == tab && h.1 != v.idx) {
                v.go_to_sheet(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    /// The middle of a cell of the sheet on screen.
    fn at(b: &mut Bench, f: u32, c: u32) -> (f32, f32) {
        b.paint();
        let View::Sheet(v) = &b.app.tabs[b.app.current].view else { panic!() };
        let [x0, y0, w, h] = v.view_area();
        let find = |t: &dyn Fn(f32) -> bool, from: f32, to: f32| (from as i32..to as i32).map(|k| k as f32).filter(|k| t(*k)).collect::<Vec<_>>();
        let xs = find(&|x| v.place(x, y0 + h / 2.).is_some_and(|d| d.1 == Some(c)), x0, x0 + w);
        let ys = find(&|y| v.place(x0 + w / 2., y).is_some_and(|d| d.0 == Some(f)), y0, y0 + h);
        (xs[xs.len() / 2], ys[ys.len() / 2])
    }
    fn drag(b: &mut Bench, from: (u32, u32), to: (u32, u32), m: Mods) {
        let (p, q) = (at(b, from.0, from.1), at(b, to.0, to.1));
        b.app.press(p.0, p.1, m, 1);
        b.app.move_to(q.0, q.1);
        b.app.release(q.0, q.1);
        b.paint();
    }
    /// Out of the way, with the mouse on its title.
    fn aside(b: &mut Bench) {
        b.paint();
        let c = b.app.pointer.frame.unwrap();
        b.app.press(c[0] + 5., c[1] + 5., Mods::default(), 1);
        b.app.move_to(c[0] + 305., c[1] + 105.);
        b.app.release(c[0] + 305., c[1] + 105.);
        b.paint();
        let d = b.app.pointer.frame.unwrap();
        assert!(d[0] > c[0] + 100. && d[1] > c[1] + 50., "{c:?} {d:?}");
    }
    fn text(b: &Bench, id: u8) -> String {
        b.app.dialog.as_ref().unwrap().text(id).to_string()
    }

    #[test]
    fn cells_are_pointed_at_from_goal_seek() {
        let mut b = Bench::table();
        b.a("C1");
        b.type_chars("=B2*2");
        b.a("C1");
        b.action(Action::Data(DataAction::GoalSeek));
        aside(&mut b);
        for (k, t) in [(Key::Char('5'), "5"), (Key::Char('0'), "0")] {
            b.app.key(k, Mods::default(), Some(t));
        }
        // A value is typed: the sheet does nothing, and the panel does not go away.
        drag(&mut b, (1, 0), (1, 0), Mods::default());
        b.app.key(Key::Tab, Mods::default(), None);
        drag(&mut b, (1, 1), (2, 1), Mods::default());
        let Some(Panel::GoalSeek(p)) = &b.app.data.panel else { panic!() };
        assert_eq!((p.fields[1].text.as_str(), p.fields[2].text.as_str()), ("50", "B2"));
        b.key(Key::Enter, false);
        b.key(Key::Enter, false);
        assert_eq!((b.cell("B2"), b.cell("C1")), ("25".into(), "50".into()));
    }
    #[test]
    fn ranges_are_pointed_at_also_in_another_sheet() {
        let mut b = Bench::table();
        b.action(Action::NewSheet);
        let was = b.app.sheet_view().unwrap().idx;
        b.app.open_solver();
        aside(&mut b);
        drag(&mut b, (0, 0), (0, 0), Mods::default());
        assert_eq!(text(&b, 1), "A1");
        // Several, with Ctrl; without it, another in its place.
        b.app.dialog.as_mut().unwrap().focus = 4;
        drag(&mut b, (0, 0), (1, 1), Mods::default());
        drag(&mut b, (2, 1), (0, 0), Mods::default());
        assert_eq!(text(&b, 4), "A1:B3");
        drag(&mut b, (3, 0), (3, 0), Mods { ctrl: true, ..Default::default() });
        assert_eq!(text(&b, 4), "A1:B3; A4");
        // Another sheet says its name, and the dialog comes back to its own.
        b.app.dialog.as_mut().unwrap().focus = 1;
        b.paint();
        let other = 1 - was;
        let c = b.app.areas.iter().find(|z| z.1 == Action::Sheet(other)).unwrap().0;
        b.app.press(c[0] + 4., c[1] + 4., Mods::default(), 1);
        b.app.release(c[0] + 4., c[1] + 4.);
        assert_eq!(b.app.sheet_view().unwrap().idx, other);
        drag(&mut b, (1, 1), (1, 1), Mods::default());
        let name = b.app.sheet_view().unwrap().workbook.sheets[other].name.clone();
        assert_eq!(text(&b, 1), format!("{}!B2", ::spreadsheet::functions::quote_sheet(&name)));
        b.key(Key::Esc, false);
        let v = b.app.sheet_view().unwrap();
        assert!(v.idx == was && v.fill.is_none());
        assert!(b.app.dialog.is_none());
    }
}
