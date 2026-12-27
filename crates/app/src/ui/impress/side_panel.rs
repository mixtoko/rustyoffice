//! The properties of what is chosen, beside the slide: a section for each thing that can be
//! changed in it, and with nothing chosen, those of the slide.
//!
//! Each section is the dialog that already did it, in a narrow column (`dialog::docked`) and
//! accepted with every change: there is no other way to change things here. «Más…» opens that same
//! dialog whole.
use super::super::dialog::{docked, Act, Content, Control, Dialog};
use super::super::picker::Target;
use super::super::writer_layout::PANEL_WIDTH;
use super::objects::{EFFECTS, PLACE};
use super::*;
use presentation::edit::CellRange;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Section {
    Table,
    Picture,
    Letters,
    Paragraph,
    Place,
    Fill,
    Line,
    Effects,
    Style,
    Page,
    Layout,
    Background,
    Transition,
}
const ALL: [Section; 13] = [Section::Table, Section::Picture, Section::Letters, Section::Paragraph, Section::Place, Section::Fill, Section::Line, Section::Effects, Section::Style, Section::Page, Section::Layout, Section::Background, Section::Transition];
impl Section {
    pub(in crate::ui) fn title(self) -> &'static str {
        match self {
            Section::Table => "Tabla",
            Section::Picture => "Imagen",
            Section::Letters => "Carácter",
            Section::Paragraph => "Párrafo",
            Section::Place => "Posición y tamaño",
            Section::Fill => "Relleno",
            Section::Line => "Línea",
            Section::Effects => "Efectos",
            Section::Style => "Estilo de objeto",
            Section::Page => "Página",
            Section::Layout => "Diseño",
            Section::Background => "Fondo",
            Section::Transition => "Transición",
        }
    }
    /// What it shows does not change while a text is being typed.
    fn of_shape(self) -> bool {
        matches!(self, Section::Place | Section::Fill | Section::Line | Section::Effects | Section::Style | Section::Picture)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum SideAct {
    /// Over the panel, where there is nothing to press.
    Nothing,
    Fold(Section),
    /// The whole dialog.
    More(Section),
    In(Section, Act),
    /// An arrow of a number, up or down.
    Spin(Section, u8, bool),
}
fn side(a: SideAct) -> Action {
    Action::Side(a)
}
/// Among the controls of a section with the keyboard: its title, and the button for the rest.
const HEAD: u8 = 0;
const MORE: u8 = u8::MAX;
const HEAD_HEIGHT: f32 = 28.;
/// The window from which it is there without asking. A slide beside it is then never smaller than
/// beside the sidebar of LibreOffice, which takes no less than 300 points for its own.
const WIDE: f32 = 1280.;
const OPEN_KEY: &str = "panel_propiedades";
const FOLDED_KEY: &str = "propiedades_plegadas";

/// What the sections were made of: file, slide, its version, what is chosen and where it is written.
#[derive(PartialEq, Clone)]
struct Seen {
    tab: u64,
    slide: usize,
    version: u64,
    chosen: Vec<u32>,
    /// The shape, the text in it and what is chosen of it.
    text: Option<(u32, u32, BodyPos, BodyPos)>,
    cells: Option<(u32, CellRange)>,
    mode: Mode,
    group: Vec<u32>,
}
/// How a shape is seen, but for its text.
type Shape = (u32, [f32; 4], f32, presentation::Look);
type Fit = Option<(Vec<Vec<Control>>, f32)>;

#[derive(Default)]
pub(in crate::ui) struct Side {
    /// None until something is known: it depends on the window.
    on: Option<bool>,
    wide: bool,
    folded: Option<Vec<Section>>,
    seen: Option<Seen>,
    /// They have to be made again, even if it is the same.
    pub(super) stale: bool,
    shapes: Vec<Shape>,
    /// In the order they are shown; those that are folded have nothing.
    parts: Vec<(Section, Option<Dialog>)>,
    /// The last file asked for to be edited.
    pub(super) asked: Option<super::early_editor::Asked>,
    /// Why nothing can be changed.
    why: Option<String>,
    heads: Vec<(Section, Rect, Rect)>,
    /// A field with something typed that is not applied yet.
    typed: Option<(Section, u8)>,
    /// The number last changed with its arrows, and the step it left to undo.
    last: Option<(Section, u8, u64)>,
    scroll: f32,
    /// The control that was brought into view.
    shown: Option<(Section, u8)>,
}
impl Side {
    fn part(&mut self, s: Section) -> Option<&mut Dialog> {
        self.parts.iter_mut().find(|p| p.0 == s)?.1.as_mut()
    }
    fn folded(&mut self) -> &mut Vec<Section> {
        self.folded.get_or_insert_with(|| {
            let a = crate::settings::current();
            // The first time, those used the least.
            let Some(v) = a.value(FOLDED_KEY) else { return vec![Section::Effects, Section::Style, Section::Paragraph, Section::Transition] };
            ALL.into_iter().filter(|s| v.split(' ').any(|x| x == format!("{s:?}"))).collect()
        })
    }
    /// Where a control was painted last.
    fn place(&self, s: Section, id: u8) -> Option<Rect> {
        let head = self.heads.iter().find(|h| h.0 == s);
        match id {
            HEAD => head.map(|h| h.1),
            MORE => head.map(|h| h.2),
            _ => self.parts.iter().find(|p| p.0 == s)?.1.as_ref()?.place_of(id),
        }
    }
}

/// The layouts of the presentation, and that of the slide.
struct Layouts {
    names: Vec<String>,
    now: usize,
    was: usize,
}
impl Content for Layouts {
    fn title(&self) -> String {
        "Diseño".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Dropdown { id: 10, width: docked::ROOM - 8., options: self.names.clone(), selected: self.now }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(_, k) = a {
            self.now = k as usize;
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if self.now != self.was {
            app.impress_op(Op::Layout(self.now as u8));
        }
        Ok(())
    }
}

impl App {
    /// It is in view, as far as the window lets it.
    pub(in crate::ui) fn has_side_panel(&self) -> bool {
        let on = self.side.on.unwrap_or(self.side.wide);
        on && !self.object_pane && !self.writer_layout.checks() && !self.is_full() && matches!(self.view(), Some(View::Slides(v)) if matches!(v.extra.mode, Mode::Normal | Mode::Master))
    }
    pub(super) fn toggle_side_panel(&mut self) {
        let on = !self.has_side_panel();
        if on {
            // There is room for one.
            self.object_pane = false;
            self.writer_layout.leave_check();
        } else {
            self.side_commit();
            self.leave_side();
        }
        self.side.on = Some(on);
        self.side.seen = None;
        // Not being able to remember it is no reason to bother.
        let _ = crate::settings::change(|a| a.set(OPEN_KEY, if on { "si" } else { "no" }));
    }
    /// Before laying out the window: it takes its room from the slide.
    pub(super) fn reserve_side(&mut self) {
        if !matches!(self.view(), Some(View::Slides(_))) {
            return;
        }
        if self.side.on.is_none() {
            self.side.wide = self.content[0] + self.content[2] + SCROLLBAR_WIDTH >= WIDE;
            self.side.on = crate::settings::current().value(OPEN_KEY).map(|v| v == "si");
        }
        if self.has_side_panel() && self.content[2] > PANEL_WIDTH + 200. {
            self.content[2] -= PANEL_WIDTH;
        }
    }

    // ---------- What it shows ----------

    fn side_sections(&mut self) -> Vec<Section> {
        let picture = self.look_chosen();
        let styled = self.has_styled();
        let Some(v) = self.slides() else { return vec![] };
        let drawing = v.is_drawing();
        let writing = v.text.as_ref().map(|t| t.shape);
        let shapes: Vec<&ShapeView> = v.shapes().iter().filter(|f| v.sel.contains(&f.id) || writing == Some(f.id)).collect();
        if shapes.is_empty() {
            return match (v.in_master(), drawing) {
                (true, _) => vec![Section::Background],
                (_, true) => vec![Section::Page, Section::Background],
                _ => vec![Section::Layout, Section::Background, Section::Transition],
            };
        }
        let table = v.a_table().is_some();
        let text = shapes.iter().any(|f| f.text.is_some() || !f.cells.is_empty());
        let plain = shapes.iter().any(|f| !f.framed);
        let filled = !picture && shapes.iter().any(|f| !f.framed && !f.line);
        let mut o = vec![];
        let mut add = |on: bool, s: &[Section]| o.extend(s.iter().filter(|_| on));
        add(table, &[Section::Table]);
        add(picture, &[Section::Picture]);
        add(writing.is_some(), &[Section::Letters, Section::Paragraph]);
        add(true, &[Section::Place]);
        add(filled, &[Section::Fill]);
        add(plain, &[Section::Line, Section::Effects]);
        add(text && writing.is_none(), &[Section::Letters, Section::Paragraph]);
        add(styled, &[Section::Style]);
        o
    }
    fn open_section(&mut self, s: Section) {
        match s {
            Section::Table => self.open_table_format(0),
            Section::Picture => self.open_picture_form(),
            Section::Letters => self.dialog_action(Act::Open(super::super::dialog::Open::Letters)),
            Section::Paragraph => self.open_paragraph(),
            Section::Place => self.open_object_format(PLACE),
            Section::Fill => self.open_area_dialog(),
            Section::Line => self.open_line_dialog(),
            Section::Effects => self.open_object_format(EFFECTS),
            Section::Style => self.open_object_styles(false),
            Section::Page => self.open_slide_properties(),
            Section::Background => self.open_background_dialog(),
            Section::Transition => self.open_transition_options(),
            Section::Layout => {
                let Some(v) = self.slides() else { return };
                let i = v.current;
                let Some(e) = v.editor.as_mut() else { return };
                // As many as an order can say.
                let names: Vec<String> = e.layouts().iter().take(256).map(|n| layout_name(n)).collect();
                let now = e.layout_of(i).unwrap_or(names.len());
                self.open_dialog(Box::new(Layouts { names, now, was: now }), vec![], 10);
            }
        }
    }
    /// The dialog of a section, without opening it. What opening it leaves behind is put back.
    fn side_build(&mut self, s: Section) -> Option<Dialog> {
        let (dialog, menu) = (self.dialog.take(), self.menu.take());
        let note = self.tabs.get_mut(self.current).and_then(|p| p.note.take());
        let extra = self.slides().map(|v| (v.extra.crop.take(), v.extra.fill_ask.take(), std::mem::take(&mut v.extra.fill_picture)));
        self.open_section(s);
        let d = self.dialog.take();
        (self.dialog, self.menu) = (dialog, menu);
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = note;
        }
        if let (Some(v), Some(x)) = (self.slides(), extra) {
            (v.extra.crop, v.extra.fill_ask, v.extra.fill_picture) = x;
        }
        d
    }
    /// The sections of what is chosen now, if it is not what they are of.
    fn side_refresh(&mut self) {
        // What is typed is applied first, and what is being dragged is not in its place yet.
        if self.side.typed.is_some() || self.dnd == Drag::Impress {
            return;
        }
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return };
        let Some(v) = self.slides() else { return };
        let slide = v.current;
        let version = v.editor.as_ref().map(|e| e.version(slide));
        let group = v.editor.as_ref().and_then(|e| e.inside_of()).map(|x| x.1.to_vec()).unwrap_or_default();
        let now = Seen { tab, slide, version: version.unwrap_or(u64::MAX), chosen: v.sel.clone(), text: v.text.as_ref().map(|t| (t.shape, t.body, t.anchor, t.cur)), cells: v.chosen_cells(), mode: v.extra.mode, group };
        if version.is_none() {
            self.read_to_edit();
        }
        if self.side.seen.as_ref() == Some(&now) && !self.side.stale {
            return;
        }
        let v = self.slides().expect("they are there");
        let writing = v.text.as_ref().map(|t| t.shape);
        let shapes: Vec<Shape> = v.shapes().iter().filter(|f| now.chosen.contains(&f.id) || writing == Some(f.id)).map(|f| (f.id, f.bbox, f.rotation, f.look)).collect();
        let sections = self.side_sections();
        let same = self.side.seen.as_ref().is_some_and(|s| (s.tab, s.slide, &s.chosen, s.mode, &s.group) == (now.tab, now.slide, &now.chosen, now.mode, &now.group));
        // Typing does not change the shape: only what it says of the text is read again.
        let still = same && !self.side.stale && writing.is_some() && shapes == self.side.shapes;
        if !same {
            self.side.last = None;
        }
        // Until the file is read again to be edited nothing is known.
        self.side.why = version.and_then(|_| self.check_lock().err());
        let ready = version.is_some() && self.side.why.is_none();
        let folded = self.side.folded().clone();
        let mut old = std::mem::take(&mut self.side.parts);
        for s in sections {
            let was = old.iter().position(|p| p.0 == s).and_then(|k| old.swap_remove(k).1);
            if !ready || folded.contains(&s) {
                self.side.parts.push((s, None));
                continue;
            }
            if still && s.of_shape() && was.is_some() {
                self.side.parts.push((s, was));
                continue;
            }
            if let Some(mut d) = self.side_build(s) {
                if let Some(was) = was {
                    d.instead_of(was);
                }
                self.side.parts.push((s, Some(d)));
            }
        }
        (self.side.seen, self.side.shapes, self.side.stale) = (Some(now), shapes, false);
        self.side_sync();
    }
    /// The same after a change, before the window is painted.
    fn side_again(&mut self) {
        self.side.stale = true;
        if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.ensure(&mut self.fonts);
        }
        self.side_refresh();
    }
    /// The keyboard is in one control of one section at most.
    fn side_sync(&mut self) {
        let at = match self.focus {
            Some(FieldId::Side(s, id)) => Some((s, id)),
            _ => None,
        };
        for (s, d) in &mut self.side.parts {
            if let Some(d) = d {
                d.focus = at.filter(|a| a.0 == *s).map_or(HEAD, |a| a.1);
            }
        }
    }

    // ---------- What it does ----------

    /// Runs something of the dialogs on that of a section.
    fn side_run<T>(&mut self, s: Section, f: impl FnOnce(&mut App) -> T) -> Option<T> {
        let k = self.side.parts.iter().position(|p| p.0 == s)?;
        let d = self.side.parts[k].1.take()?;
        let on_top = self.dialog.replace(d);
        let r = f(self);
        let d = std::mem::replace(&mut self.dialog, on_top);
        match self.side.parts.get_mut(k) {
            Some(p) if p.0 == s && d.is_some() => p.1 = d,
            // It closed: another one is made.
            _ => self.side.stale = true,
        }
        // Its lists and colours are answered here.
        if let Some(bar::Menu { what: bar::List::Options(v), .. }) = &mut self.menu {
            for c in v {
                if let Some(Action::Dialog(a)) = c.order {
                    c.order = Some(side(SideAct::In(s, a)));
                }
            }
        }
        if let Some(p) = &mut self.picker.open {
            if let Target::Dialog(i) = p.target {
                p.target = Target::Side(s, i);
            }
        }
        self.side_sync();
        Some(r)
    }
    /// Applies what a section says. `joined`: with the change before, if it was of the same number.
    /// `said`: if it cannot be, the reason is told.
    fn side_apply(&mut self, s: Section, id: u8, joined: bool, said: bool) -> bool {
        let step = |a: &mut App| a.slides().and_then(|v| v.editor.as_ref()?.last_step());
        let before = step(self);
        match self.side_run(s, |a| a.accept_docked()) {
            Some(Err(e)) => {
                if said && !e.is_empty() {
                    self.notify(e);
                }
                return false;
            }
            None => return false,
            Some(Ok(())) => {}
        }
        let after = step(self);
        if after != before {
            if let Some(b) = before.filter(|b| joined && self.side.last == Some((s, id, *b))) {
                if let Some(e) = self.slides().and_then(|v| v.editor.as_mut()) {
                    e.join_to(b);
                }
            }
            self.side.last = after.map(|x| (s, id, x));
        }
        self.side.typed = None;
        self.side_again();
        true
    }
    /// What was typed in a field and not applied yet.
    fn side_commit(&mut self) {
        let Some((s, id)) = self.side.typed.take() else { return };
        if !self.side_apply(s, id, false, true) {
            self.side_again();
        }
    }
    fn leave_side(&mut self) {
        if matches!(self.focus, Some(FieldId::Side(..))) {
            self.focus = None;
            self.side_sync();
        }
    }
    /// Before any other order: what is typed is applied, or left if it is to undo. True if that was all.
    pub(in crate::ui) fn side_before(&mut self, a: Action) -> bool {
        if self.side.typed.is_none() || matches!(a, Action::Side(_)) {
            return false;
        }
        if a == Action::Undo {
            self.side.typed = None;
            self.side_again();
            return true;
        }
        self.side_commit();
        false
    }
    /// A number `n` steps further.
    fn side_step(&mut self, s: Section, id: u8, n: i64) {
        if self.side.typed.is_some_and(|t| t != (s, id)) {
            self.side_commit();
        }
        if n != 0 && self.side.part(s).is_some_and(|d| d.step_field(id, n)) {
            self.side_apply(s, id, true, true);
        }
        self.side_sync();
    }
    /// The panel asked for a picture to fill with: it goes straight to the shapes.
    fn side_asks(&mut self) -> Option<WindowCommand> {
        let v = self.slides()?;
        if v.extra.fill_ask.take() != Some(true) {
            return None;
        }
        self.ask_picture_fill()
    }
    pub(in crate::ui) fn side_cmd(&mut self, a: SideAct) -> Option<WindowCommand> {
        match a {
            SideAct::Nothing => {}
            SideAct::Fold(s) => {
                self.side_commit();
                let ready = self.slides().is_some_and(|v| v.editor.is_some());
                if !ready {
                    if let Err(e) = self.load_slides() {
                        self.notify(e);
                    }
                }
                let v = self.side.folded();
                match v.iter().position(|x| *x == s) {
                    Some(k) => {
                        v.remove(k);
                    }
                    None if ready => v.push(s),
                    // They were all closed because it was not known what they say.
                    None => {}
                }
                let names = v.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>().join(" ");
                // With none, something that is not one: empty is as if nothing had been chosen.
                let _ = crate::settings::change(|a| a.set(FOLDED_KEY, if names.is_empty() { "-".into() } else { names }));
                self.side_again();
            }
            SideAct::More(s) => {
                self.side_commit();
                self.leave_side();
                match s {
                    Section::Layout => return self.make(Action::Impress(Op::Master(OpP::Designs))),
                    s => self.open_section(s),
                }
            }
            SideAct::In(Section::Style, Act::Button(super::object_styles::NEW)) => {
                self.side_commit();
                self.leave_side();
                self.open_object_styles(true);
            }
            SideAct::In(s, a) => {
                self.side_commit();
                self.side_run(s, |app| app.dialog_action(a));
                if let Act::Toggle(id) | Act::Choose(id, _) | Act::Color(id, _) | Act::Button(id) = a {
                    if let Some(c) = self.side_asks() {
                        return Some(c);
                    }
                    self.side_apply(s, id, false, false);
                }
            }
            SideAct::Spin(s, id, up) => self.side_step(s, id, if up { 1 } else { -1 }),
        }
        None
    }
    /// What was chosen in the list of a field.
    pub(in crate::ui) fn side_picked(&mut self, s: Section, id: u8, text: &str) {
        self.side.typed = None;
        self.side_run(s, |a| a.dialog_picked(id, text));
        self.side_apply(s, id, false, true);
    }
    pub(in crate::ui) fn side_field(&mut self, s: Section, id: u8) -> Option<&mut TextField> {
        self.side.part(s).filter(|d| d.is_field(id)).map(|d| d.fields.entry(id).or_default())
    }

    // ---------- The mouse ----------

    /// Before a click does what it does. True if that is all.
    pub(in crate::ui) fn side_press(&mut self, a: Option<Action>, y: f32) -> bool {
        if self.modal() || self.picker.open.is_some() || !self.has_side_panel() {
            return false;
        }
        let to = match a {
            Some(Action::TextField(FieldId::Side(s, id)) | Action::Side(SideAct::Spin(s, id, _))) => Some((s, id)),
            _ => None,
        };
        let at = match self.focus {
            Some(FieldId::Side(s, id)) => Some((s, id)),
            _ => None,
        };
        if at.is_some() && at != to {
            self.side_commit();
            self.leave_side();
        }
        match a {
            Some(Action::TextField(FieldId::Side(s, id))) if at != to => {
                self.side_focus(s, id);
                true
            }
            Some(Action::Side(SideAct::Spin(s, id, up))) => {
                self.side_step(s, id, if up { 1 } else { -1 });
                self.dnd = Drag::Spin { section: s, id, y, done: 0 };
                true
            }
            _ => false,
        }
    }
    /// The arrow of a number is held and the mouse goes up or down.
    pub(in crate::ui) fn side_drag(&mut self, y: f32) {
        let Drag::Spin { section, id, y: from, done } = self.dnd else { return };
        let n = ((from - y) / 4.) as i64;
        if n != done {
            self.dnd = Drag::Spin { section, id, y: from, done: n };
            self.side_step(section, id, n - done);
        }
    }
    fn side_box(&self) -> Rect {
        let c = self.content;
        [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, c[3] + SCROLLBAR_WIDTH]
    }
    pub(super) fn side_wheel(&mut self, dy: f64) -> bool {
        if !self.has_side_panel() || !inside(self.side_box(), self.mouse.0, self.mouse.1) {
            return false;
        }
        if let Some(FieldId::Side(s, _)) = self.focus {
            let mouse = self.mouse;
            if let Some(id) = self.side.part(s).and_then(|d| d.number_under(mouse)) {
                let n = self.wheel.rows(("property", id as usize), dy, 1);
                self.side_step(s, id, -n);
                return true;
            }
        }
        // Painting keeps it within what there is.
        self.side.scroll += self.wheel.pixels(dy);
        true
    }

    // ---------- The keyboard ----------

    fn side_focus(&mut self, s: Section, id: u8) {
        self.focus = Some(FieldId::Side(s, id));
        self.side_sync();
        if let Some(c) = self.side_field(s, id) {
            c.all();
        }
    }
    /// Everything that takes the keyboard, in order.
    fn side_stops(&self) -> Vec<(Section, u8)> {
        let inner = |d: &Option<Dialog>| d.iter().flat_map(|d| d.stops()).collect::<Vec<_>>();
        self.side.parts.iter().flat_map(|(s, d)| [HEAD].into_iter().chain(inner(d)).chain([MORE]).map(|id| (*s, id))).collect()
    }
    /// F6 gets to the panel, by its beginning or its end. False if it is not there.
    pub(in crate::ui) fn side_enter(&mut self, back: bool) -> bool {
        if !self.has_side_panel() || self.side.heads.is_empty() {
            return false;
        }
        let v = self.side_stops();
        let Some((s, id)) = (if back { v.last() } else { v.first() }).copied() else { return false };
        self.side_focus(s, id);
        true
    }
    pub(in crate::ui) fn side_leave(&mut self) {
        self.side_commit();
        self.leave_side();
    }
    pub(in crate::ui) fn in_side_panel(&self) -> bool {
        matches!(self.focus, Some(FieldId::Side(..)))
    }
    fn side_next(&mut self, back: bool) {
        self.side_commit();
        let Some(FieldId::Side(s, id)) = self.focus else { return };
        let v = self.side_stops();
        let n = v.len();
        let k = v.iter().position(|x| *x == (s, id)).map_or(0, |k| (k + if back { n - 1 } else { 1 }) % n);
        if let Some((s, id)) = v.get(k).copied() {
            self.side_focus(s, id);
        }
    }
    /// The keys, while the panel has them. None when it is not for them.
    pub(in crate::ui) fn side_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        let Some(FieldId::Side(s, id)) = self.focus else { return None };
        if !self.has_side_panel() || !self.side.parts.iter().any(|p| p.0 == s) {
            self.leave_side();
            return None;
        }
        let combo = self.areas.iter().find_map(|z| match z.1 {
            Action::Side(a @ SideAct::In(x, Act::Combo(i, _))) if (x, i) == (s, id) => Some(a),
            _ => None,
        });
        let open = self.side.parts.iter().any(|p| p.0 == s && p.1.is_some());
        let (is_text, is_number) = self.side.part(s).map_or((false, false), |d| (d.is_field(id), d.is_number(id)));
        match k {
            Key::Down if combo.is_some() && !m.ctrl => return Some(self.side_cmd(combo?)),
            _ if m.alt => return None,
            Key::Esc if self.side.typed.is_some() => {
                self.side.typed = None;
                self.side_again();
                self.side_focus(s, id);
                return Some(None);
            }
            Key::Esc => {
                self.leave_side();
                return Some(None);
            }
            Key::Tab if !m.ctrl => {
                self.side_next(m.shift);
                return Some(None);
            }
            Key::Enter | Key::Char(' ') if !m.ctrl && id == HEAD => return Some(self.side_cmd(SideAct::Fold(s))),
            Key::Enter | Key::Char(' ') if !m.ctrl && id == MORE => return Some(self.side_cmd(SideAct::More(s))),
            Key::Right | Key::Left if id == HEAD => {
                return Some(if open == (k == Key::Left) { self.side_cmd(SideAct::Fold(s)) } else { None });
            }
            Key::Up | Key::Down if matches!(id, HEAD | MORE) => {
                self.side_next(k == Key::Up);
                return Some(None);
            }
            Key::Up | Key::Down if is_number && super::super::dialog::number_way(k, m).is_some() => {
                self.side_step(s, id, super::super::dialog::number_way(k, m).unwrap_or(0));
                return Some(None);
            }
            Key::Enter if is_text => {
                self.side_commit();
                self.side_focus(s, id);
                return Some(None);
            }
            Key::Char('c' | 'x') if m.ctrl && is_text => {
                let c = self.side_field(s, id)?;
                let said = c.selected().to_string();
                if k == Key::Char('x') && !said.is_empty() {
                    c.put("");
                    self.side.typed = Some((s, id));
                }
                return Some((!said.is_empty()).then_some(WindowCommand::Copy(said)));
            }
            Key::Char('v') if m.ctrl && is_text => return Some(Some(WindowCommand::Paste)),
            Key::Char(c) if m.ctrl && !(is_text && c == 'a') => return None,
            Key::Char(_) | Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::Backspace | Key::Delete | Key::Enter => {}
            _ => return None,
        }
        if matches!(id, HEAD | MORE) {
            return Some(None);
        }
        if is_text {
            let said = |a: &mut App| a.side_field(s, id).map(|c| c.text.clone());
            let was = said(self);
            let r = self.side_run(s, |a| a.dialog_key(k, m, text)).flatten();
            if said(self) != was {
                self.side.typed = Some((s, id));
            }
            return Some(r);
        }
        // In a list, a box or a colour, Enter is as the space.
        let (k, text) = if k == Key::Enter { (Key::Char(' '), Some(" ")) } else { (k, text) };
        self.side_run(s, |a| a.dialog_key(k, m, text));
        if let Some(c) = self.side_asks() {
            return Some(Some(c));
        }
        if self.menu.is_none() && self.picker.open.is_none() {
            self.side_apply(s, id, k != Key::Char(' '), false);
        }
        Some(None)
    }
    pub(in crate::ui) fn paste_side(&mut self, s: &str) -> bool {
        let Some(FieldId::Side(p, id)) = self.focus else { return false };
        let line: String = s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect();
        if let Some(c) = self.side_field(p, id) {
            c.put(&line);
            self.side.typed = Some((p, id));
        }
        true
    }

    // ---------- Drawing ----------

    pub(super) fn paint_side(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        self.side.heads.clear();
        let c = self.content;
        if !self.has_side_panel() || c[0] + c[2] + SCROLLBAR_WIDTH >= aw - 1. {
            return;
        }
        let c = [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, (ah - FOOTER_HEIGHT - c[1]).max(1.)];
        self.side_header(o, c, "Propiedades", side(SideAct::Nothing), super::object_pane::object(super::object_pane::ObjectCmd::Properties), t);
        self.side_refresh();
        let body = [c[0] + 1., c[1] + 33., c[2] - 1., (c[3] - 33.).max(1.)];
        let mut parts = std::mem::take(&mut self.side.parts);
        let mut fits = self.side_fits(&mut parts);
        let why = self.side.why.clone().map(|s| self.lines(&s, docked::ROOM, 13., 6));
        let note = why.as_ref().map_or(0., |v| 12. + v.len() as f32 * 18.);
        let height = note + fits.iter().map(|f| HEAD_HEIGHT + f.as_ref().map_or(0., |f| f.1 + 8.)).sum::<f32>();
        // The control that has just got the keyboard is brought into view.
        let at = match self.focus {
            Some(FieldId::Side(s, id)) => Some((s, id)),
            _ => None,
        };
        let bring = at.filter(|a| self.side.shown != Some(*a));
        self.side.shown = at;
        self.side.scroll = self.side.scroll.clamp(0., (height - body[3]).max(0.));
        for pass in 0..2 {
            let from = (o.len(), self.areas.len(), self.drawn_fields.len());
            self.side.heads.clear();
            self.paint_sections(o, &mut parts, std::mem::take(&mut fits), why.as_deref(), body, t);
            self.side.parts = parts;
            let q = bring.filter(|_| pass == 0).and_then(|(s, id)| self.side.place(s, id));
            parts = std::mem::take(&mut self.side.parts);
            let by = q.map_or(0., |q| if q[1] < body[1] { q[1] - body[1] - 4. } else { (q[1] + q[3] + 4. - body[1] - body[3]).max(0.) });
            if by == 0. {
                break;
            }
            self.side.scroll = (self.side.scroll + by).clamp(0., (height - body[3]).max(0.));
            o.truncate(from.0);
            self.areas.truncate(from.1);
            self.drawn_fields.truncate(from.2);
            fits = self.side_fits(&mut parts);
        }
        self.side.parts = parts;
        if height > body[3] {
            let g = (body[3] * body[3] / height).max(16.);
            o.push(Command::Rect { x: c[0] + c[2] - 5., y: body[1] + (body[3] - g) * self.side.scroll / (height - body[3]), w: 3., h: g, color: t.muted });
        }
    }
    /// The rows of each section that is open, and how tall they are.
    fn side_fits(&mut self, parts: &mut [(Section, Option<Dialog>)]) -> Vec<Fit> {
        parts.iter_mut().map(|(_, d)| d.as_mut().map(|d| d.brief()).map(|rows| self.fit_docked(rows))).collect()
    }
    fn paint_sections(&mut self, o: &mut Vec<Command>, parts: &mut [(Section, Option<Dialog>)], fits: Vec<Fit>, why: Option<&[String]>, body: Rect, t: &Theme) {
        let from = self.areas.len();
        let mouse = self.mouse;
        if !inside(body, mouse.0, mouse.1) {
            self.mouse = (-9., -9.);
        }
        o.push(Command::Clip { x: body[0], y: body[1], w: body[2], h: body[3] });
        let x = body[0] + 11.;
        let mut y = body[1] - self.side.scroll;
        for l in why.into_iter().flatten() {
            self.raw_label(o, l, x, y + 12., 13., t.muted, false);
            y += 18.;
        }
        y += if why.is_some() { 12. } else { 0. };
        for ((s, d), fit) in parts.iter_mut().zip(fits) {
            let s = *s;
            let head = [body[0], y, body[2], HEAD_HEIGHT];
            let more = [body[0] + body[2] - 36., y + 3., 26., HEAD_HEIGHT - 6.];
            o.push(Command::Rect { x: head[0], y: head[1], w: head[2], h: 1. / self.e, color: t.line });
            let over_more = inside(more, self.mouse.0, self.mouse.1);
            if inside(head, self.mouse.0, self.mouse.1) && !over_more {
                o.push(Command::Rect { x: head[0], y: head[1] + 1., w: head[2], h: head[3] - 1., color: t.over });
            }
            // Pointing down when it is open, and to the title when it is not.
            let (ax, ay) = (x + 4., y + HEAD_HEIGHT / 2.);
            let v = if d.is_some() { [(-4., -2.), (0., 2.), (4., -2.)] } else { [(-2., -4.), (2., 0.), (-2., 4.)] };
            for p in v.windows(2) {
                o.push(Command::Line { x0: ax + p[0].0, y0: ay + p[0].1, x1: ax + p[1].0, y1: ay + p[1].1, thickness: 1.4, color: t.muted, dash: render::Dash::Solid });
            }
            self.areas.push((head, side(SideAct::Fold(s))));
            // The unit goes there once, and not in the name of each number.
            let title = match d.as_ref().and_then(|d| d.brief_unit()) {
                Some(u) => format!("{} ({u})", crate::lang::tr(s.title())),
                None => crate::lang::tr(s.title()).to_string(),
            };
            self.raw_label(o, &title, x + 16., y + HEAD_HEIGHT / 2., SIZE, t.text, false);
            if over_more {
                o.push(Command::Rect { x: more[0], y: more[1], w: more[2], h: more[3], color: t.line });
            }
            for k in [-5., 0., 5.] {
                o.push(Command::Rect { x: more[0] + more[2] / 2. + k - 1., y: ay - 1., w: 2., h: 2., color: t.muted });
            }
            self.areas.push((more, side(SideAct::More(s))));
            match self.focus {
                Some(FieldId::Side(q, HEAD)) if q == s => o.extend(render::frame(head[0] + 1., head[1] + 2., head[2] - 2., head[3] - 3., 1., t.accent)),
                Some(FieldId::Side(q, MORE)) if q == s => o.extend(render::frame(more[0], more[1], more[2], more[3], 1., t.accent)),
                _ => {}
            }
            self.side.heads.push((s, head, more));
            y += HEAD_HEIGHT;
            if let (Some(d), Some((rows, h))) = (d, fit) {
                let (areas, fields) = (self.areas.len(), self.drawn_fields.len());
                self.paint_docked(o, d, rows, [x, y], [body[0], body[2]], |id, up| side(SideAct::Spin(s, id, up)), t);
                for z in &mut self.areas[areas..] {
                    match z.1 {
                        Action::Dialog(a) => z.1 = side(SideAct::In(s, a)),
                        Action::TextField(FieldId::Dialog(id)) => z.1 = Action::TextField(FieldId::Side(s, id)),
                        _ => {}
                    }
                }
                for f in &mut self.drawn_fields[fields..] {
                    if let FieldId::Dialog(id) = f.0 {
                        f.0 = FieldId::Side(s, id);
                    }
                }
                y += h + 8.;
            }
        }
        o.push(Command::EndClip);
        self.mouse = mouse;
        self.keep_in_sight(from, body);
    }
    /// What the buttons of the panel are called.
    pub(in crate::ui) fn side_said(a: SideAct) -> &'static str {
        match a {
            SideAct::More(_) => "Más…",
            _ => "",
        }
    }
    /// For a screen reader: the control of an area, and whether a section is open.
    pub(in crate::ui) fn side_control(&self, a: Action) -> Option<super::super::dialog::Info> {
        let (Action::Side(SideAct::In(s, Act::Toggle(id) | Act::DropDown(id) | Act::Palette(id) | Act::Button(id))) | Action::TextField(FieldId::Side(s, id))) = a else { return None };
        let d = self.side.parts.iter().find(|p| p.0 == s)?.1.as_ref()?;
        d.access_controls().0.into_iter().find(|c| c.id == id)
    }
    pub(in crate::ui) fn side_is_open(&self, s: Section) -> bool {
        self.side.parts.iter().any(|p| p.0 == s && p.1.is_some())
    }
    /// The area with the keyboard.
    pub(in crate::ui) fn side_has(&self, a: Action) -> bool {
        let Some(FieldId::Side(s, id)) = self.focus else { return false };
        match a {
            Action::Side(SideAct::Fold(x)) => (x, HEAD) == (s, id),
            Action::Side(SideAct::More(x)) => (x, MORE) == (s, id),
            Action::Side(SideAct::In(x, Act::Toggle(i) | Act::DropDown(i) | Act::Palette(i) | Act::Button(i))) | Action::TextField(FieldId::Side(x, i)) => (x, i) == (s, id),
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "side_panel_tests.rs"]
mod tests;
