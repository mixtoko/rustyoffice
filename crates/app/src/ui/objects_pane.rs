//! The list of the objects of a page or of a sheet, the one in front first: to choose also those under
//! others, hide them, put them over the next one and say what they are called. That of a slide is
//! `impress::object_pane`, and it is painted here too.
use super::dialog::{Content, Control, Dialog};
use super::objects::Ask;
use super::writer_layout::PANEL_WIDTH;
use super::*;
use ::spreadsheet::objects_many::{Item, Order};
use document::edit::Depth;
use ooxml::listed::{Object, ObjectKind};
use std::rc::Rc;

const HEIGHT: f32 = 28.;
const NAME: u8 = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pane {
    /// Over the panel, where there is nothing to press.
    Nothing,
    /// Shows it or puts it away.
    Toggle,
    Pick(u32),
    Eye(u32),
    /// All of them seen, or none.
    All(bool),
    /// Over the next one of the list, or under it.
    Step(bool),
    Rename,
}
/// One of the list, and what can be done with it.
#[derive(Clone)]
pub(super) struct Row {
    pub what: Object,
    /// It can be hidden and goes over others.
    pub floats: bool,
    /// Behind the text of the page.
    pub behind: bool,
}
/// What the list was made of: the tab, its version, the sheet or the page, and how many are seen there.
type Seen = (u64, u64, usize, usize);
#[derive(Default)]
pub(super) struct Listing {
    from: usize,
    seen: Option<(Seen, Rc<Vec<Row>>)>,
    /// The tab whose editor was asked for already.
    asked: Option<u64>,
    /// One that is hidden and chosen in the list: on the page there is nothing to choose.
    held: Option<(u64, u32)>,
}
/// How the list is painted: its first row, and what the parts of a row do.
pub(super) struct Doing {
    pub from: usize,
    pub pick: fn(u32) -> Action,
    pub eye: fn(u32) -> Action,
}
const fn pane(p: Pane) -> Action {
    Action::ObjectsPane(p)
}

impl App {
    /// In a document or a sheet; there is room for one panel.
    pub(super) fn has_objects_pane(&self) -> bool {
        self.object_pane
            && match self.view() {
                Some(View::Word(v)) => v.slides.is_none() && !self.writer_layout.right_panel() && !self.is_reading(),
                Some(View::Sheet(_)) => !self.writer_layout.checks() && self.calc.changes.is_none() && !self.calc.watching.open,
                _ => false,
            }
    }
    pub(super) fn objects_pane_cmd(&mut self, p: Pane) {
        match p {
            Pane::Nothing => {}
            Pane::Toggle => {
                let on = !self.has_objects_pane();
                self.object_pane = on;
                self.listing = Listing::default();
                if on {
                    self.writer_layout.close_right_panel();
                    self.calc.changes = None;
                    self.calc.watching.open = false;
                }
            }
            Pane::Pick(id) => self.pick_listed(id),
            Pane::Eye(id) => match self.listed_here().iter().find(|x| x.what.id == id).map(|x| (x.floats, x.what.hidden)) {
                Some((true, hidden)) => self.hide_listed(vec![id], !hidden),
                Some(_) => self.notify("Lo que va en la línea del texto no se puede ocultar: cambia antes su ajuste"),
                None => {}
            },
            Pane::All(seen) => {
                let ids: Vec<u32> = self.listed_here().iter().filter(|x| x.floats && x.what.hidden == seen).map(|x| x.what.id).collect();
                if !ids.is_empty() {
                    self.hide_listed(ids, !seen);
                }
            }
            Pane::Step(up) => self.step_listed(up),
            Pane::Rename => {
                let chosen = self.chosen_listed();
                let one = self.listed_here().iter().find(|x| chosen.last() == Some(&x.what.id)).map(|x| (x.what.id, x.what.name.clone()));
                match one {
                    Some((id, name)) => self.open_dialog(Box::new(Rename(id)), vec![(NAME, name)], NAME),
                    None => self.notify("Elige antes un objeto"),
                }
            }
        }
        self.mark();
    }
    /// A double click on a row asks for its name.
    pub(super) fn pane_double(&mut self, a: Action) -> bool {
        match a {
            Action::ObjectsPane(Pane::Pick(_)) => self.objects_pane_cmd(Pane::Rename),
            _ => return false,
        }
        true
    }
    /// The page that the list is of: that of what is chosen, or that of the cursor.
    fn listed_page(&mut self) -> usize {
        let of = self.refreshed_selection().map(|o| o.page_idx);
        self.vw_layout().map_or(0, |v| of.unwrap_or_else(|| v.page_here()))
    }
    fn listed_here(&mut self) -> Rc<Vec<Row>> {
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return Default::default() };
        let ready = match &self.tabs[self.current].view {
            View::Word(v) => v.editor().is_some(),
            _ => self.tabs[self.current].editor.is_some(),
        };
        if !ready && self.listing.asked != Some(tab) && !self.tabs[self.current].is_loading {
            self.listing.asked = Some(tab);
            if self.is_word_layout() {
                let _ = self.load_word();
            } else {
                self.load_editing();
            }
        }
        let page = if self.is_word_layout() { self.listed_page() } else { 0 };
        let p = &mut self.tabs[self.current];
        let (key, new): (Seen, Box<dyn FnOnce() -> Vec<Row> + '_>) = match (&p.view, &mut p.editor) {
            (View::Word(v), _) if v.editor().is_some() => ((tab, v.version().unwrap_or(0), page, v.pages.get(page).map_or(0, |g| g.objects.len())), Box::new(move || v.objects_listed(page).into_iter().map(|x| Row { what: x.what, floats: x.floats, behind: x.behind }).collect())),
            (View::Sheet(v), Some(e)) => ((tab, e.version(), v.idx, 0), Box::new(move || e.listed(&v.workbook, v.idx).into_iter().map(|what| Row { what, floats: true, behind: false }).collect())),
            _ => return Default::default(),
        };
        match &self.listing.seen {
            Some((k, list)) if *k == key => list.clone(),
            _ => {
                let list = Rc::new(new());
                self.listing.seen = Some((key, list.clone()));
                list
            }
        }
    }
    /// Those chosen, by the number they have in the list.
    fn chosen_listed(&mut self) -> Vec<u32> {
        if let Some(View::Sheet(v)) = self.view() {
            return v.picks().iter().filter_map(|i| Some(i.object()? as u32)).collect();
        }
        let tab = self.tabs.get(self.current).map(|p| p.id);
        let mut v: Vec<u32> = self.all_chosen().iter().map(|o| o.id).collect();
        if let Some((_, id)) = self.listing.held.filter(|h| v.is_empty() && Some(h.0) == tab) {
            v.push(id);
        }
        v
    }
    fn pick_listed(&mut self, id: u32) {
        let several = self.mods.ctrl || self.mods.shift;
        if matches!(self.view(), Some(View::Sheet(_))) {
            if !self.confirm_cell(0, 0) {
                return;
            }
            self.focus = None;
            let Some(v) = self.sheet_view() else { return };
            let mut all = if several { v.picks() } else { vec![] };
            let i = Item::Object(id as usize);
            match all.iter().position(|x| *x == i) {
                Some(k) => {
                    all.remove(k);
                }
                None => all.push(i),
            }
            v.pick(all);
            v.reveal_picks();
            return;
        }
        self.listing.held = None;
        let page = self.listed_page();
        let Some(ov) = self.vw_layout().and_then(|v| v.find_object(id, page)) else {
            // Hidden: only its row is chosen.
            self.leave_chosen(vec![]);
            self.listing.held = self.tabs.get(self.current).map(|p| (p.id, id));
            return;
        };
        let mut all = if several { self.all_chosen() } else { vec![] };
        match all.iter().position(|o| o.id == id) {
            Some(k) => {
                all.remove(k);
            }
            None => {
                // Several go together only if they float on the same page.
                all.retain(|o| o.floating && ov.floating && o.page_idx == ov.page_idx);
                all.push(ov);
            }
        }
        self.leave_chosen(all);
        if let Some(v) = self.vw_layout() {
            v.reveal_object(ov);
        }
    }
    fn hide_listed(&mut self, ids: Vec<u32>, on: bool) {
        if matches!(self.view(), Some(View::Sheet(_))) {
            let items: Vec<usize> = ids.iter().map(|k| *k as usize).collect();
            let mut picks = self.picks();
            if self.edit(|e, v| e.hide_items(&mut v.workbook, v.idx, &items, on)).is_some() && on {
                picks.retain(|i| !i.object().is_some_and(|k| items.contains(&k)));
            }
            if let Some(v) = self.sheet_view() {
                v.pick(picks);
            }
            return;
        }
        self.listing.held = None;
        self.edit_word(|e, s| e.hide_objects(s, &ids, on));
    }
    /// What is chosen goes past the next one of the list.
    fn step_listed(&mut self, up: bool) {
        if matches!(self.view(), Some(View::Sheet(_))) {
            return self.objects_ask(Ask::Order(if up { Order::Forward } else { Order::Backward }));
        }
        let (list, chosen) = (self.listed_here(), self.chosen_listed());
        let [id] = chosen[..] else { return self.notify(if chosen.is_empty() { "Elige antes un objeto" } else { "Elige solo un objeto" }) };
        let Some(at) = list.iter().position(|x| x.what.id == id) else { return };
        if !list[at].floats {
            return self.notify("un objeto en la línea del texto no tapa a otros: cambia antes su ajuste");
        }
        let next = if up { at.checked_sub(1) } else { Some(at + 1) }.and_then(|k| list.get(k)).filter(|x| x.floats && x.behind == list[at].behind);
        if let Some(other) = next.map(|x| x.what.id) {
            self.edit_word(|e, s| e.object_depth(s, id, Depth::Past(other)));
        }
    }

    // ---------- What is seen ----------

    /// Before laying out the window: the list takes its room from the page or the sheet.
    pub(super) fn reserve_objects_pane(&mut self) -> bool {
        let on = self.has_objects_pane() && self.content[2] > PANEL_WIDTH + 200.;
        if on {
            self.content[2] -= PANEL_WIDTH;
        }
        on
    }
    /// Where it is, if it fits in the window.
    fn objects_pane_box(&self, ah: f32) -> Rect {
        let c = self.whole();
        [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, (ah - FOOTER_HEIGHT - c[1]).max(1.)]
    }
    pub(super) fn objects_pane_wheel(&mut self, dy: f64) -> bool {
        let h = self.whole()[1] + self.whole()[3] + 200.;
        if !self.has_objects_pane() || !inside(self.objects_pane_box(h), self.mouse.0, self.mouse.1) {
            return false;
        }
        let n = self.wheel.rows(("objects", 0), dy, 3);
        self.listing.from = (self.listing.from as i64 + n).max(0) as usize;
        true
    }
    pub(super) fn paint_objects_pane(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let c = self.objects_pane_box(ah);
        if !self.has_objects_pane() || c[0] >= aw - 1. {
            return;
        }
        let rows = self.listed_here();
        self.side_header(o, c, "Objetos", pane(Pane::Nothing), pane(Pane::Toggle), t);
        let buttons = [(super::menus::named("panel::Adelante"), pane(Pane::Step(true))), (super::menus::named("panel::Atrás"), pane(Pane::Step(false))), ("Mostrar todo", pane(Pane::All(true))), ("Ocultar todo", pane(Pane::All(false))), ("Cambiar el nombre…", pane(Pane::Rename))];
        let y = self.pane_buttons(o, c, &buttons, t);
        let chosen = self.chosen_listed();
        let doing = Doing { from: self.listing.from, pick: |id| pane(Pane::Pick(id)), eye: |id| pane(Pane::Eye(id)) };
        self.listing.from = self.paint_object_rows(o, c, y, &rows, &chosen, doing, t);
    }
    /// The buttons over the list, two in each line. Returns where the list begins.
    pub(super) fn pane_buttons(&mut self, o: &mut Vec<Command>, c: Rect, v: &[(&str, Action)], t: &Theme) -> f32 {
        let half = (c[2] - 18.) / 2.;
        for (k, (label, a)) in v.iter().enumerate() {
            self.button(o, label, c[0] + 6. + (k % 2) as f32 * (half + 6.), c[1] + 34. + (k / 2) as f32 * 30., 26., *a, t);
        }
        c[1] + 38. + v.len().div_ceil(2) as f32 * 30.
    }
    /// The rows from `y` down. Returns the first one, as far as it can go.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_object_rows(&mut self, o: &mut Vec<Command>, c: Rect, mut y: f32, rows: &[Row], chosen: &[u32], doing: Doing, t: &Theme) -> usize {
        if rows.is_empty() {
            self.raw_clipped(o, crate::lang::tr("Aquí no hay objetos"), c[0] + 12., y + 12., c[2] - 24., 12., t.muted);
            return 0;
        }
        let fit = ((c[1] + c[3] - y) / HEIGHT).floor().max(1.) as usize;
        let from = doing.from.min(rows.len().saturating_sub(fit));
        for row in rows.iter().skip(from).take(fit) {
            let x = &row.what;
            let r = [c[0] + 2., y, c[2] - 4., HEIGHT];
            let on = chosen.contains(&x.id);
            if on || inside(r, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: if on { t.active_header } else { t.over } });
            }
            access::row(r, on);
            self.areas.push((r, (doing.pick)(x.id)));
            let color = if x.hidden { t.muted } else { t.text };
            let said = if x.name.is_empty() { crate::lang::tr(kind_name(x.kind)) } else { &x.name };
            let room = c[2] - 50.;
            let wide = if x.text.is_empty() { room } else { room * 0.5 - 6. };
            self.raw_clipped(o, said, r[0] + 10., y + HEIGHT / 2., wide, 13., color);
            if !x.text.is_empty() {
                self.raw_clipped(o, &x.text, r[0] + 10. + room * 0.5, y + HEIGHT / 2., room * 0.5, 12., t.muted);
            }
            if row.floats {
                let q = [c[0] + c[2] - 30., y + 3., 24., 22.];
                if inside(q, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
                }
                eye(o, q[0] + 12., q[1] + 11., !x.hidden, color);
                access::named_of(q, "Mostrar u ocultar", said);
                self.areas.push((q, (doing.eye)(x.id)));
            }
            y += HEIGHT;
        }
        from
    }
}

struct Rename(u32);
impl Content for Rename {
    fn title(&self) -> String {
        "Cambiar el nombre".into()
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Column(80., vec![vec![Control::Label("Nombre".into())]]), Control::TextField { id: NAME, width: 250. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (id, name) = (self.0, d.text(NAME).to_string());
        if matches!(app.view(), Some(View::Sheet(_))) {
            let picks = app.picks();
            app.edit(|e, v| e.rename_item(&mut v.workbook, v.idx, id as usize, &name));
            if let Some(v) = app.sheet_view() {
                v.pick(picks);
            }
        } else {
            app.edit_word(|e, s| e.rename_object(s, id, &name));
        }
        Ok(())
    }
}

/// What an object without a name is called in the list.
fn kind_name(k: ObjectKind) -> &'static str {
    match k {
        ObjectKind::Text => "Cuadro de texto",
        ObjectKind::Shape => "Forma",
        ObjectKind::Line => "Línea",
        ObjectKind::Picture => "Imagen",
        ObjectKind::Table => "Tabla",
        ObjectKind::Chart => "Gráfico",
        ObjectKind::Group => "Grupo",
        ObjectKind::Other => "Objeto",
    }
}
/// An eye, crossed out when what it stands for is hidden.
fn eye(o: &mut Vec<Command>, x: f32, y: f32, open: bool, color: u32) {
    let mut line = |x0: f32, y0: f32, x1: f32, y1: f32| o.push(Command::Line { x0: x + x0, y0: y + y0, x1: x + x1, y1: y + y1, thickness: 1.2, color, dash: render::Dash::Solid });
    let lid: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 - 4.) * 1.8).map(|a| (a, 4.5 * (1. - (a / 7.2) * (a / 7.2)))).collect();
    for p in lid.windows(2) {
        line(p[0].0, p[0].1, p[1].0, p[1].1);
        line(p[0].0, -p[0].1, p[1].0, -p[1].1);
    }
    if !open {
        line(-6., 6., 6., -6.);
        return;
    }
    let ring: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos()).map(|(s, c)| (1.8 * c, 1.8 * s)).collect();
    ring.windows(2).for_each(|p| line(p[0].0, p[0].1, p[1].0, p[1].1));
}

#[cfg(test)]
#[path = "objects_pane_tests.rs"]
mod tests;
