//! Slicers of tables and pivot tables: clicking their buttons and making new ones.
use super::data_tools::Tool;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use ::spreadsheet::slicers::{styles, Cross, Settings, DEFAULT_STYLE, MAX_COLUMNS};
use ::spreadsheet::Of;

const FIELDS: u8 = 1;

/// Data > Slicer: the columns that will have one.
struct NewSlicers {
    time: bool,
    /// The fields of a pivot table there are to choose from, by their place in it.
    places: Vec<usize>,
    of: Of,
    names: Vec<String>,
    on: Vec<bool>,
    last: usize,
}
impl Content for NewSlicers {
    fn title(&self) -> String {
        if self.time { "Insertar escala de tiempo" } else { "Insertar segmentación de datos" }.into()
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = self.names.iter().zip(&self.on).map(|(n, on)| if *on { format!("✓ {n}") } else { format!("    {n}") }).collect();
        vec![vec![Control::Label(if self.time { "Campos con fechas para filtrar por periodos" } else { "Columnas para filtrar con botones" }.into())], vec![Control::List { id: FIELDS, width: 340., rows: 10, options, selected: self.last }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(FIELDS, i) = a {
            let i = i as usize;
            if let Some(x) = self.on.get_mut(i) {
                *x = !*x;
                self.last = i;
            }
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let mut which: Vec<usize> = self.on.iter().enumerate().filter(|x| *x.1).map(|x| x.0).collect();
        if matches!(self.of, Of::Pivot { .. }) {
            which = which.iter().filter_map(|i| self.places.get(*i).copied()).collect();
        }
        if let (true, Of::Pivot { sheet, pivot, .. }) = (self.time, &self.of) {
            return app.dialog_edit(|e, v| e.insert_timelines(&mut v.workbook, *sheet, *pivot, &which)).map(|_| ());
        }
        match &mut self.of {
            Of::Table { columns, .. } => *columns = which,
            Of::Pivot { fields, .. } => *fields = which,
        }
        let of = &self.of;
        app.dialog_edit(|e, v| e.insert_slicers(&mut v.workbook, of)).map(|_| ())
    }
}

const CAPTION: u8 = 2;
const SHOW: u8 = 3;
const COLUMNS: u8 = 4;
const HEIGHT: u8 = 5;
const ORDER: u8 = 6;
const EMPTY: u8 = 7;
const STYLE: u8 = 8;
const COLOR: u8 = 9;
const KINDS: [&str; 3] = ["Claro", "Oscuro", "Otro"];
const ORDERS: [&str; 2] = ["De menor a mayor", "De mayor a menor"];
/// What is done with the values the other filters leave without data.
const EMPTIES: [(&str, Cross); 3] = [("Al final y atenuados", Cross::AtBottom), ("En su sitio y atenuados", Cross::InPlace), ("Como los demás", Cross::None)];

/// The title, columns, buttons, order and style of a slicer.
struct SlicerDialog {
    object: usize,
    now: Settings,
    /// The styles of the workbook, which are chosen as the built-in ones.
    own: Vec<String>,
    /// To make a new style with it.
    color: Option<u32>,
    time: bool,
}
impl SlicerDialog {
    /// The names of the list, and what each one is in the file.
    fn styles(&self) -> Vec<(String, String)> {
        let own = self.own.iter().map(|n| (crate::lang::own(n), n.clone()));
        let built: Vec<_> = if self.time { ::spreadsheet::timelines::styles().collect() } else { styles().collect() };
        own.chain(built.into_iter().map(|(n, k, i)| (format!("{} {i}", crate::lang::tr(KINDS[k])), n))).collect()
    }
    fn read(&self, d: &Dialog) -> Result<Settings, String> {
        if self.time {
            return Ok(Settings { caption: d.text(CAPTION).trim().into(), ..self.now.clone() });
        }
        let columns = d.text(COLUMNS).trim().parse().ok().filter(|n| (1..=MAX_COLUMNS).contains(n)).ok_or("El número de columnas va de 1 a 100")?;
        let points = measures::read(d.text(HEIGHT)).filter(|v| (0. ..=1500.).contains(v)).ok_or("El tamaño tiene que ser un número")?;
        let row = points as f64 * 96. / 72.;
        // What was not touched stays exactly as it was.
        let row = if d.text(HEIGHT) == height(self.now.row) { self.now.row } else { row };
        Ok(Settings { caption: d.text(CAPTION).trim().into(), columns, row, ..self.now.clone() })
    }
}
fn height(px: f64) -> String {
    measures::show((px * 72. / 96.) as f32)
}
impl Content for SlicerDialog {
    fn follows_theme(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        if self.time { "Ajustes de la escala de tiempo" } else { "Ajustes de la segmentación" }.into()
    }
    fn width(&self) -> f32 {
        470.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let drop = |id, options: Vec<String>, selected| Control::Dropdown { id, width: 220., options, selected };
        let names = |v: &[&str]| v.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        let list = self.styles();
        let style = self.now.style.as_deref().unwrap_or(if self.time { ::spreadsheet::timelines::DEFAULT_STYLE } else { DEFAULT_STYLE });
        let selected = list.iter().position(|x| x.1 == style).unwrap_or(0);
        let columns = d.text(COLUMNS).trim().parse().unwrap_or(1);
        let mut v = vec![
            vec![Control::Label("Título".into()), Control::TextField { id: CAPTION, width: 220. }],
            vec![Control::Checkbox { id: SHOW, text: "Mostrar el título".into(), on: self.now.show_caption }],
            vec![Control::Label(crate::lang::trc("menú", "Columnas").into()), Control::TextField { id: COLUMNS, width: 60. }, Control::Label("Alto de los botones".into()), Control::TextField { id: HEIGHT, width: 70. }, Control::Label(measures::unit().symbol().into())],
            vec![Control::Label("Orden".into()), drop(ORDER, names(&ORDERS), self.now.descending as usize)],
            vec![Control::Label("Valores sin datos".into()), drop(EMPTY, names(&EMPTIES.map(|x| x.0)), EMPTIES.iter().position(|x| x.1 == self.now.cross).unwrap_or(0))],
            vec![Control::Label("Estilo".into())],
            vec![Control::List { id: STYLE, width: 200., rows: 9, options: list.into_iter().map(|x| x.0).collect(), selected }, Control::SlicerStyle(self.now.style.clone(), if self.time { 0 } else { columns.max(1) })],
            vec![Control::Label("Estilo nuevo con el color".into()), Control::Color { id: COLOR, color: self.color }],
        ];
        if self.time {
            // It has no buttons, and its styles are only the built-in ones.
            v.drain(2..5);
            v.pop();
        }
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(SHOW) => self.now.show_caption = !self.now.show_caption,
            Act::Choose(ORDER, i) => self.now.descending = i == 1,
            Act::Choose(EMPTY, i) => self.now.cross = EMPTIES[(i as usize).min(2)].1,
            Act::Color(COLOR, c) => self.color = c,
            Act::Choose(STYLE, i) => {
                if let Some((_, n)) = self.styles().into_iter().nth(i as usize) {
                    self.now.style = Some(n);
                    self.color = None;
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let new = self.read(d)?;
        let o = self.object;
        let base = crate::lang::tr("Estilo propio");
        match self.color {
            Some(c) => app.dialog_edit(|e, v| e.paint_slicer(&mut v.workbook, v.idx, o, &new, base, c))?,
            None => app.dialog_edit(|e, v| e.change_slicer(&mut v.workbook, v.idx, o, &new))?,
        }
        if let Some(v) = app.sheet_view() {
            v.selected = Some(o);
        }
        Ok(())
    }
}
pub(super) fn settings_entry() -> bar::Choice {
    op("Ajustes de la segmentación…", "", Action::Data(data::DataAction::Tool(Tool::SlicerSettings)))
}

impl App {
    /// The slicer that is chosen in the sheet.
    pub(super) fn chosen_slicer(&mut self) -> Option<usize> {
        let v = self.sheet_view()?;
        v.selected.filter(|o| v.workbook.slicer(v.idx, *o).is_some())
    }
    pub(super) fn open_slicer_settings(&mut self) {
        let Some(object) = self.chosen_slicer() else { return self.notify("Elige antes una segmentación pulsando en su título") };
        if !self.can_edit() {
            return;
        }
        let Some((now, time, mut own)) = self.sheet_view().and_then(|v| {
            let s = v.workbook.slicer(v.idx, object)?;
            let own: Vec<String> = if s.time.is_some() { vec![] } else { v.workbook.styles.slicer_styles.iter().map(|s| s.name.clone()).collect() };
            Some((Settings::of(s), s.time.is_some(), own))
        }) else {
            return;
        };
        // One that is not known can be kept.
        let built = |n: &str| styles().chain(::spreadsheet::timelines::styles()).any(|x| x.0 == n);
        if let Some(n) = now.style.clone().filter(|n| !built(n) && !own.contains(n)) {
            own.insert(0, n);
        }
        let fields = vec![(CAPTION, now.caption.clone()), (COLUMNS, now.columns.to_string()), (HEIGHT, height(now.row))];
        self.open_dialog(Box::new(SlicerDialog { object, now, own, color: None, time }), fields, CAPTION);
    }
    /// The columns to choose from, of the table or the pivot table under the cursor.
    pub(super) fn open_slicers(&mut self, time: bool) {
        let Some((i, _, (f, c))) = self.active() else { return };
        let mut places = vec![];
        let (of, names) = if let Some((sheet, pivot)) = self.pivot_here() {
            let Some(d) = self.edit(|e, v| e.read_pivot(&v.workbook, sheet, pivot)) else { return };
            let Some(v) = self.sheet_view() else { return };
            let names = ::spreadsheet::pivot::fields(&v.workbook, &d);
            places = (0..names.len()).filter(|c| d.calculated(*c).is_none()).collect();
            if time {
                places = v.workbook.date_fields(&d);
                if places.is_empty() {
                    return self.notify("La tabla dinámica no tiene ningún campo que solo tenga fechas");
                }
            }
            let names = places.iter().filter_map(|c| names.get(*c).cloned()).collect::<Vec<_>>();
            (Of::Pivot { sheet, pivot, fields: vec![] }, names)
        } else if time {
            return self.notify("Pon el cursor en una tabla dinámica");
        } else {
            let Some(v) = self.sheet_view() else { return };
            let Some((k, t)) = v.workbook.table_at(i, f, c) else {
                return self.notify("Pon el cursor en una tabla o en una tabla dinámica");
            };
            (Of::Table { sheet: i, table: k, columns: vec![] }, t.columns.clone())
        };
        let on = vec![time && names.len() == 1; names.len()];
        self.open_dialog(Box::new(NewSlicers { time, places, of, names, on, last: 0 }), vec![], FIELDS);
    }
    /// What can be clicked of the slicers in view.
    pub(super) fn slicer_areas(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        let controls = v.control_spots();
        self.areas.extend(controls.into_iter().map(|(c, k)| (c, Action::Data(data::DataAction::Tool(Tool::Control(k as u16))))));
        let Some(v) = self.sheet_view() else { return };
        let list = v.slicer_spots();
        let cmd = |t| Action::Data(data::DataAction::Tool(t));
        for (i, s) in list {
            let i = i as u16;
            self.areas.extend(s.buttons.into_iter().map(|(c, n)| (c, cmd(Tool::Slicer(i, n as u16)))));
            self.areas.extend(s.clear.map(|c| (c, cmd(Tool::ClearSlicer(i)))));
            self.areas.extend(s.up.map(|c| (c, cmd(Tool::ScrollSlicer(i, false)))));
            self.areas.extend(s.down.map(|c| (c, cmd(Tool::ScrollSlicer(i, true)))));
        }
        self.time_areas();
    }
    fn time_areas(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        let list = v.time_spots();
        let cmd = |t| Action::Data(data::DataAction::Tool(t));
        for (i, s) in list {
            let i = i as u16;
            self.areas.extend(s.periods.into_iter().map(|(c, n)| (c, cmd(Tool::Period(i, n as u16)))));
            self.areas.extend(s.clear.map(|c| (c, cmd(Tool::ClearSlicer(i)))));
            self.areas.extend(s.level.map(|c| (c, cmd(Tool::TimeLevels(i)))));
            self.areas.extend(s.back.map(|c| (c, cmd(Tool::ScrollSlicer(i, false)))));
            self.areas.extend(s.forth.map(|c| (c, cmd(Tool::ScrollSlicer(i, true)))));
        }
    }
    /// Pressing a step of a timeline begins to sweep it.
    pub(super) fn time_press(&mut self, a: Option<Action>, shift: bool) -> bool {
        let Some(Action::Data(data::DataAction::Tool(Tool::Period(i, n)))) = a else { return false };
        self.menu = None;
        if !self.confirm_cell(0, 0) || !self.can_edit() {
            return true;
        }
        let (object, from) = (i as usize, n as usize);
        if let Some(v) = self.sheet_view() {
            v.timelines.ghost = Some((object, from, from));
        }
        self.dnd = Drag::Time { object, from, extend: shift };
        true
    }
    /// The steps up to the mouse; past the side of the timeline it moves.
    pub(super) fn time_drag(&mut self, object: usize, from: usize, x: f32, y: f32) -> (bool, Cursor) {
        let _ = y;
        if let Some(v) = self.sheet_view() {
            let near = |c: &Rect| if x < c[0] { c[0] - x } else { (x - c[0] - c[2]).max(0.) };
            let to = v.time_spots().into_iter().find(|s| s.0 == object).and_then(|s| s.1.periods.into_iter().min_by(|a, b| near(&a.0).total_cmp(&near(&b.0))));
            if let Some((c, to)) = to {
                v.timelines.ghost = Some((object, from, to));
                let step = if x > c[0] + c[2] + 8. { 1 } else if x < c[0] - 8. { -1 } else { 0 };
                if step != 0 {
                    v.scroll_timeline(object, step, false);
                }
            }
        }
        (true, Cursor::Hand)
    }
    pub(super) fn time_release(&mut self, object: usize, from: usize, extend: bool) {
        let to = self.sheet_view().and_then(|v| v.timelines.ghost.take()).filter(|g| g.0 == object).map_or(from, |g| g.2);
        self.choose_periods(object, from, to, extend);
    }
    pub(super) fn choose_periods(&mut self, i: usize, a: usize, b: usize, extend: bool) {
        let Some(span) = self.sheet_view().and_then(|v| v.days_of(i, a, b)) else { return };
        self.edit(|e, v| e.choose_span(&mut v.workbook, v.idx, i, Some(span), extend));
    }
    /// The list of years, quarters, months and days.
    pub(super) fn time_levels(&mut self, i: u16) {
        let now = self.sheet_view().and_then(|v| v.workbook.slicer(v.idx, i as usize)?.time.as_ref().map(|t| t.level as usize));
        let v = crate::sheet_view::timelines::NAMES.iter().enumerate().map(|(k, n)| {
            let n = crate::lang::tr(n);
            op(if now == Some(k) { format!("✓ {n}") } else { n.to_string() }, "", Action::Data(data::DataAction::Tool(Tool::TimeLevel(i, k as u8))))
        });
        let v = v.collect();
        let a = Action::Data(data::DataAction::Tool(Tool::TimeLevels(i)));
        let (x, y) = self.areas.iter().find(|z| z.1 == a).map_or(self.mouse, |z| (z.0[0], z.0[1] + z.0[3] + 1.));
        self.open_menu(x, y, v);
    }
    pub(super) fn time_level(&mut self, i: usize, k: u8) {
        let Some(level) = ::spreadsheet::timelines::LEVELS.get(k as usize) else { return };
        self.edit(|e, v| e.time_level(&mut v.workbook, v.idx, i, *level));
    }
    /// A button of a slicer: only it or, with Ctrl, it as well.
    pub(super) fn slicer_click(&mut self, i: usize, n: usize) {
        let toggle = self.ctrl_pressed;
        self.edit(|e, v| e.choose_slicer(&mut v.workbook, v.idx, i, n, toggle));
    }
    pub(super) fn clear_slicer(&mut self, i: usize) {
        self.edit(|e, v| e.clear_slicer(&mut v.workbook, v.idx, i));
    }
    /// The wheel over a slicer moves its buttons.
    pub(super) fn slicer_wheel(&mut self, dy: f64) -> bool {
        let (x, y) = self.mouse;
        let x = self.sheet_x(x, y);
        let Some(View::Sheet(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        if let Some(k) = v.control_at(x, y).filter(|k| dy != 0. && v.scroll_control(*k, 0)) {
            v.scroll_control(k, self.wheel.rows(("control", k), dy, 3) as i32);
            return true;
        }
        let Some(i) = v.slicer_under(x, y) else { return false };
        let n = self.wheel.rows(("slicer", i), dy, 2);
        if n != 0 {
            v.scroll_slicer(i, n as isize, false);
        }
        true
    }
}

#[cfg(test)]
#[path = "slicers_tests.rs"]
mod tests;
