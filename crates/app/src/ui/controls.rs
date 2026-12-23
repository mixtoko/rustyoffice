//! The form controls of a sheet with the mouse and the keyboard: using them, which changes their
//! cell, and making, arranging and removing them.
use super::data_tools::{Group, Tool};
use super::dialog::form::{range_text, Form, Item, Values};
use super::*;
use crate::sheet_view::controls::Part;
use ::spreadsheet::controls::{corners, Control, Kind, KINDS};
use ::spreadsheet::Range;

/// What is held of a control while the mouse moves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Hold {
    /// The thumb of a bar, this far from its beginning.
    Thumb(f32),
    Move,
    Size,
}
/// How each kind that can be made is called, and its size.
const NEW: [(&str, (f64, f64)); 7] = [
    ("Casilla de verificación", (140., 22.)),
    ("Botón de opción", (140., 22.)),
    ("Cuadro de grupo", (200., 110.)),
    ("Cuadro de lista", (140., 90.)),
    ("Lista desplegable", (140., 24.)),
    ("Control de número", (20., 40.)),
    ("Barra de desplazamiento", (180., 20.)),
];
/// The longest list that a menu shows.
const MENU: u32 = 500;

fn cmd(t: Tool) -> Action {
    Action::Data(data::DataAction::Tool(t))
}
/// A range as a control says it: `$B$2`, with its sheet if it is another one.
fn formula(l: &::spreadsheet::Workbook, here: usize, (i, r): (usize, Range)) -> String {
    let t = ::spreadsheet::names::absolute_ref(l, i, r);
    if i == here { t.rsplit_once('!').map_or(t.clone(), |x| x.1.to_string()) } else { t }
}

impl App {
    fn control_of(&mut self, k: usize) -> Option<Control> {
        self.sheet_view()?.sheet()?.controls.get(k).cloned()
    }
    fn hold_control(&mut self, k: Option<(usize, bool)>) {
        if let Some(v) = self.sheet_view() {
            v.held.focus = k.map(|(k, arrange)| (v.idx, k, arrange));
            v.held.sliding = None;
            if k.is_some() {
                v.selected = None;
            }
        }
    }
    /// The entries of Insert > Control.
    pub(super) fn control_entries(&mut self) -> Vec<bar::Choice> {
        let mut v: Vec<bar::Choice> = NEW.iter().enumerate().map(|(k, n)| op(format!("{}…", crate::lang::tr(n.0)), "", cmd(Tool::NewControl(k as u8)))).collect();
        let any = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.controls.iter().any(|c| usable(c.kind)));
        v.extend([rule(), op("Usar los controles con el teclado", "", cmd(Tool::UseControls)).only_if(any)]);
        v
    }

    // ---------- Using them ----------

    /// A press on a control, or on the one that is being arranged. Anywhere else, they let go.
    pub(super) fn control_press(&mut self, a: Option<Action>, m: Mods, x: f32, y: f32, times: u32) -> bool {
        let over = match a {
            Some(Action::Data(data::DataAction::Tool(Tool::Control(k)))) => Some(k as usize),
            _ => None,
        };
        let sx = self.sheet_x(x, y);
        let held = self.sheet_view().and_then(|v| v.held_control());
        if over.is_some() || a.is_none() {
            // A box has cells inside: it only answers to what arranges it.
            let at = self.sheet_view().and_then(|v| v.held_control().filter(|h| h.1 && v.on_control_corner(h.0, sx, y)).map(|h| h.0).or_else(|| v.control_at(sx, y)));
            if let Some(k) = at.filter(|k| m.ctrl || held == Some((*k, true))) {
                self.menu = None;
                if !self.confirm_cell(0, 0) || !self.can_edit() {
                    return true;
                }
                self.hold_control(Some((k, true)));
                if times == 2 {
                    self.edit_control(k);
                    return true;
                }
                let size = self.sheet_view().is_some_and(|v| v.on_control_corner(k, sx, y));
                self.pressed = (sx, y);
                self.dnd = Drag::Control { k, how: if size { Hold::Size } else { Hold::Move } };
                return true;
            }
        }
        let Some(k) = over else {
            if held.is_some() && self.menu.is_none() {
                self.hold_control(None);
            }
            return false;
        };
        self.menu = None;
        self.focus = None;
        if !self.confirm_cell(0, 0) || !self.can_edit() {
            return true;
        }
        self.hold_control(Some((k, false)));
        let Some(part) = self.sheet_view().map(|v| v.control_part(k, sx, y)) else { return true };
        let Some(c) = self.control_of(k) else { return true };
        match part {
            Part::Item(n) => self.choose_control(k, n.into()),
            Part::Step(d) if c.kind == Kind::List => {
                if let Some(v) = self.sheet_view() {
                    v.scroll_control(k, d);
                }
            }
            Part::Step(d) => self.step_control(k, d.into(), false),
            Part::Page(d) => self.step_control(k, d.into(), true),
            Part::Thumb(at) => self.dnd = Drag::Control { k, how: Hold::Thumb(at) },
            Part::Whole => self.press_control(k),
        }
        true
    }
    pub(super) fn control_drag(&mut self, k: usize, how: Hold, x: f32, y: f32) -> (bool, Cursor) {
        let d = (x - self.pressed.0, y - self.pressed.1);
        let Some(v) = self.sheet_view() else { return (true, Cursor::Arrow) };
        match how {
            Hold::Thumb(at) => v.slide_control(k, at, x, y),
            how => v.ghost = v.drag_control(k, how == Hold::Size, d).map(|c| c.0),
        }
        (true, if how == Hold::Size { Cursor::Crosshair } else { Cursor::Hand })
    }
    /// All that was dragged is one step to undo.
    pub(super) fn control_release(&mut self, k: usize, how: Hold, x: f32, y: f32) {
        let d = (x - self.pressed.0, y - self.pressed.1);
        let Some(v) = self.sheet_view() else { return };
        v.ghost = None;
        if let Hold::Thumb(_) = how {
            if let Some((_, n)) = v.held.sliding.take() {
                self.choose_control(k, n.into());
            }
        } else if d.0.abs() >= 4. || d.1.abs() >= 4. {
            self.place_control(k, how == Hold::Size, d);
        }
    }
    /// What a control does when it is pressed, without saying where.
    pub(super) fn press_control(&mut self, k: usize) {
        let Some(c) = self.control_of(k) else { return };
        match c.kind {
            Kind::Button => self.notify("RustyOffice no ejecuta macros: este botón no hace nada"),
            Kind::Drop => self.open_control(k, &c),
            Kind::Check | Kind::Radio => {
                self.edit(|e, v| e.press_control(&mut v.workbook, v.idx, k));
            }
            _ => self.hold_control(Some((k, false))),
        }
    }
    /// The list of a drop-down one.
    fn open_control(&mut self, k: usize, c: &Control) {
        let spot = self.areas.iter().find(|a| a.1 == cmd(Tool::Control(k as u16))).map(|a| a.0);
        let Some(v) = self.sheet_view() else { return };
        let now = v.workbook.control_choice(v.idx, c);
        // A long one opens around what it has.
        let skip = if v.workbook.control_count(v.idx, c) <= MENU { 0 } else { now.saturating_sub(MENU / 2) };
        let items = v.workbook.control_items(v.idx, c, skip, MENU);
        if items.is_empty() {
            return self.notify("La lista está vacía: sus celdas se eligen en Editar el control");
        }
        let several: Vec<bool> = self.sheet_view().map(|v| (skip + 1..).zip(&items).map(|(n, _)| v.workbook.control_picked(v.idx, c, n)).collect()).unwrap_or_default();
        let entry = |(n, t): (u32, String)| op(format!("{} {t}", if several.get((n - skip - 1) as usize) == Some(&true) { "✓" } else { "    " }), "", cmd(Tool::Choose(k as u16, n)));
        let (x, y) = spot.map_or(self.mouse, |b| (b[0], b[1] + b[3] + 1.));
        self.open_menu(x, y, (skip + 1..).zip(items).map(entry).collect());
        if let Some(m) = &mut self.menu {
            m.which = now.checked_sub(skip + 1).map(|n| n as usize);
        }
    }
    /// Chooses one of a list, from 1, or puts a bar in a number.
    pub(super) fn choose_control(&mut self, k: usize, n: i64) {
        let Some(c) = self.control_of(k) else { return };
        if c.multi {
            let n = n.clamp(0, u32::MAX.into()) as u32;
            self.go_in_list(k, n);
            self.edit(|e, v| e.pick_control(&mut v.workbook, v.idx, k, n));
            return;
        }
        let was = self.sheet_view().map_or(0, |v| v.workbook.control_choice(v.idx, &c));
        self.edit(|e, v| e.set_control(&mut v.workbook, v.idx, k, n));
        if let Some(v) = self.sheet_view() {
            v.show_choice(k, was);
        }
    }
    /// Puts the keyboard in a line of a list where several can be chosen.
    fn go_in_list(&mut self, k: usize, n: u32) {
        let Some(v) = self.sheet_view() else { return };
        let was = if v.held.line.0 == k { v.held.line.1 } else { 0 };
        v.held.line = (k, n);
        v.show_choice(k, was);
    }
    /// Some steps of a bar, or of its pages.
    fn step_control(&mut self, k: usize, d: i64, page: bool) {
        let Some(c) = self.control_of(k) else { return };
        let Some(now) = self.sheet_view().map(|v| v.bar_value(k, &c)) else { return };
        self.choose_control(k, now.round() as i64 + d * i64::from(c.step[page as usize].max(1)));
    }
    /// The keys of the control that has the keyboard. The ones it does not know go to the cells,
    /// and it lets go.
    pub(super) fn control_key(&mut self, k: Key, m: Mods) -> bool {
        let Some((i, arrange)) = self.sheet_view().and_then(|v| v.held_control()) else { return false };
        let Some(c) = self.control_of(i) else { return false };
        if m.ctrl {
            return false;
        }
        if k == Key::Esc {
            self.hold_control(None);
            return true;
        }
        if arrange {
            let d = match k {
                Key::Delete | Key::Backspace => {
                    self.remove_control(i);
                    return true;
                }
                Key::Enter => {
                    self.edit_control(i);
                    return true;
                }
                Key::Left => (-8., 0.),
                Key::Right => (8., 0.),
                Key::Up => (0., -8.),
                Key::Down => (0., 8.),
                _ => {
                    self.hold_control(None);
                    return false;
                }
            };
            self.place_control(i, m.shift, d);
            return true;
        }
        if k == Key::Tab {
            self.next_control(Some(i), m.shift);
            return true;
        }
        let list = matches!(c.kind, Kind::List | Kind::Drop);
        let bar = matches!(c.kind, Kind::Spin | Kind::Scroll);
        // Up is the one before in a list, and more in a number.
        let up = if c.kind == Kind::Spin { 1 } else { -1 };
        let now = self.sheet_view().map_or(0, |v| i64::from(v.workbook.control_choice(v.idx, &c)));
        if c.multi && c.kind == Kind::List {
            let Some((at, count)) = self.sheet_view().map(|v| (if v.held.line.0 == i { v.held.line.1 } else { 0 }, v.workbook.control_count(v.idx, &c))) else { return false };
            let to = match k {
                Key::Up => at.saturating_sub(1),
                Key::Down => at.saturating_add(1),
                Key::PageUp => at.saturating_sub(8),
                Key::PageDown => at.saturating_add(8),
                Key::Home => 1,
                Key::End => count,
                Key::Char(' ') | Key::Enter => {
                    if at > 0 {
                        self.choose_control(i, at.into());
                    }
                    return true;
                }
                _ => {
                    self.hold_control(None);
                    return false;
                }
            };
            if count > 0 {
                self.go_in_list(i, to.clamp(1, count));
            }
            return true;
        }
        match k {
            Key::Char(' ') | Key::Enter if matches!(c.kind, Kind::Check | Kind::Radio | Kind::Button | Kind::Drop) => self.press_control(i),
            Key::Down | Key::F4 if c.kind == Kind::Drop && (m.alt || k == Key::F4) => self.press_control(i),
            Key::Up if list => self.choose_control(i, (now - 1).max(1)),
            Key::Down if list => self.choose_control(i, now + 1),
            Key::PageUp if list => self.choose_control(i, (now - 8).max(1)),
            Key::PageDown if list => self.choose_control(i, now + 8),
            Key::Home if list => self.choose_control(i, 1),
            Key::End if list => self.choose_control(i, i64::from(u32::MAX)),
            Key::Up | Key::Left if bar => self.step_control(i, if k == Key::Left { -1 } else { up }, false),
            Key::Down | Key::Right if bar => self.step_control(i, if k == Key::Right { 1 } else { -up }, false),
            Key::PageUp if bar => self.step_control(i, up, true),
            Key::PageDown if bar => self.step_control(i, -up, true),
            Key::Home if bar => self.choose_control(i, i64::MIN),
            Key::End if bar => self.choose_control(i, i64::MAX),
            Key::Up | Key::Down | Key::Left | Key::Right if c.kind == Kind::Radio => {
                // The next one of its group.
                let v: Vec<usize> = self.sheet_view().and_then(|v| v.sheet()).map(|h| h.controls.iter().enumerate().filter(|x| x.1.kind == Kind::Radio && x.1.group == c.group).map(|x| x.0).collect()).unwrap_or_default();
                let at = v.iter().position(|x| *x == i).unwrap_or(0);
                let to = v[(at + if matches!(k, Key::Down | Key::Right) { 1 } else { v.len() - 1 }) % v.len().max(1)];
                self.show_control(to);
                self.press_control(to);
            }
            _ => {
                self.hold_control(None);
                return false;
            }
        }
        true
    }
    fn show_control(&mut self, k: usize) {
        self.hold_control(Some((k, false)));
        if let Some(v) = self.sheet_view() {
            v.reveal_control(k);
        }
    }
    /// Gives the keyboard to the first control or to the one that follows, by rows.
    pub(super) fn next_control(&mut self, from: Option<usize>, back: bool) {
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let mut v: Vec<usize> = (0..h.controls.len()).filter(|k| usable(h.controls[*k].kind)).collect();
        v.sort_by_key(|k| (h.controls[*k].anchor[2], h.controls[*k].anchor[0]));
        let n = v.len();
        let at = from.and_then(|k| v.iter().position(|x| *x == k));
        let to = match at {
            Some(at) => (at + if back { n - 1 } else { 1 }) % n,
            None => 0,
        };
        if let Some(k) = v.get(to) {
            self.show_control(*k);
        }
    }

    // ---------- Making and arranging them ----------

    fn place_control(&mut self, k: usize, size: bool, d: (f32, f32)) {
        let Some((v, mut c)) = self.sheet_view().and_then(|v| v.drag_control(k, size, d)).zip(self.control_of(k)) else { return };
        c.anchor = v.1;
        self.edit(|e, v| e.change_control(&mut v.workbook, v.idx, k, &c));
        self.hold_control(Some((k, true)));
    }
    pub(super) fn remove_control(&mut self, k: usize) {
        self.hold_control(None);
        self.edit(|e, v| e.remove_control(&mut v.workbook, v.idx, k));
    }
    /// The menu of the right button over a control.
    pub(super) fn control_menu(&mut self, x: f32, y: f32) -> bool {
        let sx = self.sheet_x(x, y);
        let Some(k) = self.sheet_view().and_then(|v| v.control_at(sx, y)) else { return false };
        let Some(c) = self.control_of(k) else { return false };
        // The cells inside of a box have their own menu.
        if c.kind == Kind::Group && !self.sheet_view().is_some_and(|v| v.on_group_edge(k, sx, y)) {
            return false;
        }
        self.hold_control(Some((k, true)));
        let k = k as u16;
        self.open_menu(x, y, vec![op("Editar el control…", "", cmd(Tool::EditControl(k))).only_if(c.kind != Kind::Edit), op("Eliminar", "Supr", cmd(Tool::RemoveControl(k)))]);
        true
    }
    /// Asks for what a new control needs, and puts it on the selected cells.
    pub(super) fn new_control(&mut self, n: usize) {
        let Some(((name, size), kind)) = NEW.get(n).copied().zip(KINDS.get(n).copied()) else { return };
        let Some((i, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let several = (r.f0, r.c0) != (r.f1, r.c1) && r.f1 - r.f0 < 200 && r.c1 - r.c0 < 50;
        let list = matches!(kind, Kind::List | Kind::Drop);
        let filled = several && h.in_range(r).any(|x| x.1.kind != ::spreadsheet::Kind::Blank);
        let mut new = Control { kind, ..Default::default() };
        let mut at = [h.width.pos(c) + 2., h.height.pos(f) + 2., size.0, size.1];
        if list && filled {
            // The selected cells are what it has, and it goes beside them.
            new.source = formula(&v.workbook, i, (i, r));
            at[0] = h.width.pos(r.c1 + 1) + 8.;
        } else if several {
            at = [h.width.pos(r.c0), h.height.pos(r.f0), h.width.pos(r.c1 + 1) - h.width.pos(r.c0), h.height.pos(r.f1 + 1) - h.height.pos(r.f0)];
        }
        new.anchor = corners(&h, at);
        if matches!(kind, Kind::Spin | Kind::Scroll) {
            new.value = [0, 0, 100];
        }
        if matches!(kind, Kind::Check | Kind::Radio | Kind::Group) {
            new.text = crate::lang::tr(["Casilla", "Opción", "Grupo"][n]).to_string();
        }
        self.control_dialog(name, new, None);
    }
    pub(super) fn edit_control(&mut self, k: usize) {
        let Some(c) = self.control_of(k).filter(|c| c.kind != Kind::Edit) else { return };
        self.control_dialog("Editar el control", c, Some(k));
    }
    fn control_dialog(&mut self, title: &'static str, c: Control, k: Option<usize>) {
        let Some(v) = self.sheet_view() else { return };
        let i = v.idx;
        // The cells as they are typed; a name, as it is.
        let shown = |f: &str| match ::spreadsheet::names::range_of(&v.workbook, f, i) {
            Some(r) if v.workbook.names.iter().all(|n| !n.name.eq_ignore_ascii_case(f)) => range_text(&v.workbook, i, r),
            _ => f.to_string(),
        };
        let before = [shown(&c.link), shown(&c.source)];
        let (mut items, mut texts) = (vec![], vec![]);
        if texts_of(&c) {
            // Enter accepts, unless it already has lines.
            items.push(if c.text.contains('\n') { Item::Lines(1, "Texto", 3) } else { Item::Text(1, "Texto", 250., "") });
            texts.push((1, c.text.clone()));
        }
        if matches!(c.kind, Kind::List | Kind::Drop) {
            items.push(Item::Text(3, "Celdas de la lista", 200., ""));
            texts.push((3, before[1].clone()));
        }
        if usable(c.kind) && c.kind != Kind::Button {
            items.push(Item::Text(2, "Celda vinculada", 200., "vacía: ninguna"));
            texts.push((2, before[0].clone()));
            items.push(Item::Note(match c.kind {
                Kind::Check => "La celda dice VERDADERO o FALSO.",
                Kind::Radio => "La celda dice cuál está elegida de las que van juntas: 1, 2, 3…",
                Kind::List | Kind::Drop => "La celda dice qué línea de la lista está elegida: 1, 2, 3…",
                _ => "La celda dice el número.",
            }));
        }
        let bar = matches!(c.kind, Kind::Spin | Kind::Scroll);
        if bar {
            for (id, name, n) in [(4, "Mínimo", c.value[1]), (5, "Máximo", c.value[2]), (6, "Incremento", c.step[0]), (7, "Incremento por página", c.step[1])] {
                if id != 7 || c.kind == Kind::Scroll {
                    items.push(Item::Text(id, name, 80., ""));
                    texts.push((id, n.to_string()));
                }
            }
        }
        let new = k.is_none();
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut n = c.clone();
            if texts_of(&n) {
                n.text = v.raw(1).trim_end().to_string();
            }
            for (id, old, f) in [(2, &before[0], &mut n.link), (3, &before[1], &mut n.source)] {
                if v.text(id) == old || id == 3 && !matches!(c.kind, Kind::List | Kind::Drop) || id == 2 && !usable(c.kind) {
                    continue;
                }
                let Some((h, r)) = v.maybe_range(app, id)? else {
                    f.clear();
                    continue;
                };
                // One cell for the link, and one column for the list.
                let r = if id == 2 { Range::single(r.f0, r.c0) } else { Range { c1: r.c0, ..r } };
                *f = app.sheet_view().map(|v| formula(&v.workbook, i, (h, r))).unwrap_or_default();
            }
            if bar {
                let whole = |id: u8| -> Result<i32, String> {
                    let x = v.number(id)?;
                    if x.fract() == 0. && x.abs() <= 1e9 { Ok(x as i32) } else { Err("Escribe un número entero".into()) }
                };
                (n.value[1], n.value[2]) = (whole(4)?, whole(5)?);
                n.step[0] = whole(6)?.max(1);
                if c.kind == Kind::Scroll {
                    n.step[1] = whole(7)?.max(1);
                }
                n.value[0] = n.value[0].clamp(n.value[1].min(n.value[2]), n.value[2]);
            }
            let k = match k {
                Some(k) => {
                    app.dialog_edit(|e, w| e.change_control(&mut w.workbook, i, k, &n))?;
                    k
                }
                None => app.dialog_edit(|e, w| e.insert_control(&mut w.workbook, i, n))?,
            };
            app.hold_control(Some((k, true)));
            if new {
                app.notify("Arrástralo a su sitio y pulsa fuera de él para empezar a usarlo");
            }
            Ok(())
        };
        self.open_form(Form::new(title, items, Box::new(apply)), texts);
    }
    pub(super) fn control_tool(&mut self, t: Tool) {
        match t {
            Tool::Control(k) => self.press_control(k as usize),
            Tool::Choose(k, n) => self.choose_control(k as usize, n.into()),
            Tool::NewControl(n) => self.new_control(n as usize),
            Tool::EditControl(k) => self.edit_control(k as usize),
            Tool::RemoveControl(k) => self.remove_control(k as usize),
            Tool::UseControls => self.next_control(None, false),
            _ => {}
        }
    }
}
/// The menu that has them all.
pub(super) const MENU_OF: Tool = Tool::Menu(Group::Controls);
fn usable(k: Kind) -> bool {
    !matches!(k, Kind::Label | Kind::Group | Kind::Edit)
}
fn texts_of(c: &Control) -> bool {
    matches!(c.kind, Kind::Check | Kind::Radio | Kind::Group | Kind::Button | Kind::Label)
}
