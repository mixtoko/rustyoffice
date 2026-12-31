//! Pivot table panel: fields to filters, columns, rows and values.
use super::data::{DataAction, Panel, ROW_H};
use super::*;
use ::spreadsheet::pivot::{self as din, Data as Value, Definition, Function, Item, Order, Show, Top};
use super::dialog::form::{Form, Item as Row, Values};
use ::spreadsheet::pivot::By;
use ::spreadsheet::{Target, Range};
use ooxml::groups::{Unit, UNITS};

pub(super) struct PivotPanel {
    pub tab: u64,
    pub def: Definition,
    names: Vec<String>,
    /// Whether the first value of each field is a number, and not a date.
    numbers: Vec<bool>,
    /// Sheet and index of the table being changed; if none, a new one is created.
    changes: Option<(usize, usize)>,
    selected: usize,
    from: usize,
    /// Field whose items are being chosen, with its items and whether they are shown.
    items: Option<(usize, Vec<(Item, bool)>)>,
    /// The field that is being dragged, or `VALUES`.
    pub grabbed: Option<usize>,
    add_sheet: bool,
    pub cell: TextField,
    pub focus: bool,
    /// Rows of the list on the left, which depend on the window.
    shown: usize,
}
/// The names of the values, that go in the rows or in the columns as one more field.
pub(super) const VALUES: usize = usize::MAX;
const WIDTH: f32 = 660.;
const HEIGHT: f32 = 504.;
const LIST: usize = 13;
const NOTHING: &str = "Pon al menos un campo en filas, columnas o valores";
const BOXES: [&str; 4] = ["Filtros", "Columnas", "Filas", "Valores"];

fn unit_label(u: Unit) -> &'static str {
    use crate::lang::tr;
    match u {
        Unit::Years => tr("Años"),
        Unit::Quarters => tr("Trimestres"),
        Unit::Months => tr("Meses"),
        Unit::Days => tr("Días"),
        Unit::Hours => tr("Horas"),
        Unit::Minutes => tr("Minutos"),
        Unit::Seconds => tr("Segundos"),
    }
}
fn show_label(s: Show) -> &'static str {
    use crate::lang::tr;
    match s {
        Show::Plain => tr("El valor"),
        Show::OfTotal => tr("% del total"),
        Show::OfRow => tr("% de la fila"),
        Show::OfColumn => tr("% de la columna"),
    }
}
fn value_label(names: &[String], v: &Value) -> String {
    let s = v.name.clone().unwrap_or_else(|| trf!("{} de {}", crate::lang::tr(v.function.name().trim_end_matches('.')), names.get(v.field).map_or("", |n| n)));
    if v.show == Show::Plain { s } else { format!("{s} ({})", show_label(v.show)) }
}
/// The fields there are, and whether the first value of each one is a number that is not a date.
fn names_of(l: &::spreadsheet::Workbook, def: &Definition) -> (Vec<String>, Vec<bool>) {
    let names = din::fields(l, def);
    let h = &l.sheets[def.sheet];
    let numbers = (0..names.len()).map(|i| i < def.width() && h.cell(def.origin.f0 + 1, def.origin.c0 + i as u32).is_some_and(|x| x.kind == ::spreadsheet::Kind::Num && !l.styles.format(x.style).is_date())).collect();
    (names, numbers)
}
/// How the dates between two go together if nobody says it: the years and the months only tell
/// something if there are several.
fn usual_units(min: f64, max: f64, f1904: bool) -> std::collections::BTreeSet<Unit> {
    let [a, b] = [min, max].map(|x| ooxml::format::date(x as i64, f1904));
    match (a.0 == b.0, a.1 == b.1) {
        (true, true) => [].into(),
        (true, false) => [Unit::Months].into(),
        _ => [Unit::Months, Unit::Years].into(),
    }
}

impl PivotPanel {
    fn len(&self) -> usize {
        self.items.as_ref().map_or(self.names.len(), |e| e.1.len())
    }
    pub fn scroll(&mut self, w: &mut wheel::Wheel, d: f64) {
        let max = self.len().saturating_sub(self.shown) as i64;
        self.from = (self.from as i64 + w.rows(("pivot", 0), d, 3)).clamp(0, max) as usize;
    }
    fn show(&mut self) {
        let n = self.len();
        self.selected = self.selected.min(n.saturating_sub(1));
        if self.selected < self.from {
            self.from = self.selected;
        } else if self.selected >= self.from + self.shown {
            self.from = self.selected + 1 - self.shown;
        }
    }
    /// Leaves what is dragged in a box: before the field `at`, or after all of them. The names of the
    /// values are `VALUES`.
    pub fn drop_at(&mut self, c: usize, k: u8, at: Option<usize>) {
        let to = |d: &Definition, k: u8| at.and_then(|at| d.axis(k == 2).iter().position(|x| x.unwrap_or(VALUES) == at));
        if c == VALUES {
            if matches!(k, 1 | 2) && at != Some(VALUES) {
                // Its place counts without itself.
                let place = to(&self.def, k);
                let own = self.def.axis(k == 2).iter().position(Option::is_none);
                self.def.place_values(k == 2, place.map_or(usize::MAX, |p| p - own.is_some_and(|o| o < p) as usize));
            }
            return;
        }
        if at == Some(c) {
            return;
        }
        self.set(c, k);
        let d = &mut self.def;
        // A formula is always a value.
        if k == 3 || d.calculated(c).is_some() {
            return;
        }
        if at == Some(VALUES) && matches!(k, 1 | 2) {
            // Before the values, that were the last thing there or not.
            let n = if k == 2 { d.rows.len() } else { d.columns.len() };
            let p = d.position.unwrap_or(n - 1).min(n - 1);
            let list = if k == 2 { &mut d.rows } else { &mut d.columns };
            list.pop();
            list.insert(p, c);
            d.place_values(k == 2, p + 1);
            return;
        }
        let list = match k {
            0 => &mut d.filters,
            1 => &mut d.columns,
            2 => &mut d.rows,
            _ => return,
        };
        // The values stay between the same fields.
        if let Some(p) = at.and_then(|at| list.iter().position(|x| *x == at)).filter(|_| list.last() == Some(&c)) {
            list.pop();
            list.insert(p, c);
            if k != 0 && d.on_rows == (k == 2) {
                d.position = d.position.map(|x| x + (p < x) as usize);
            }
        }
    }
    /// Moves a field into a box.
    pub fn set(&mut self, c: usize, k: u8) {
        let d = &mut self.def;
        let calculated = d.calculated(c).is_some();
        if k == 3 || calculated {
            let f = if calculated || self.numbers.get(c) == Some(&true) { Function::Sum } else { Function::Count };
            d.values.push(Value::new(c, f));
            return;
        }
        let used = |d: &Definition, c: &usize| [&d.rows, &d.columns, &d.filters].iter().any(|v| v.contains(c));
        // Dates in groups bring theirs, before them, when they are placed for the first time.
        let mut with = d.with_column(c);
        if used(d, &c) || with.iter().any(|c| used(d, c)) {
            with.clear();
        }
        d.leave_axis(c);
        d.rows.retain(|x| *x != c);
        d.columns.retain(|x| *x != c);
        d.filters.retain(|x| *x != c);
        let to = match k {
            0 => &mut d.filters,
            1 => &mut d.columns,
            _ => &mut d.rows,
        };
        to.extend(with);
        to.push(c);
    }
    fn in_use(&self, c: usize) -> bool {
        self.def.on_any(c)
    }
    /// Puts a field where one of its kind goes, or takes it away if it is somewhere.
    fn toggle(&mut self, c: usize) {
        if c >= self.names.len() {
        } else if self.in_use(c) {
            self.def.remove(c);
        } else {
            self.set(c, if self.numbers.get(c) == Some(&true) { 3 } else { 2 });
        }
    }
    /// Nothing is anywhere yet but in the filters.
    fn is_empty(&self) -> bool {
        self.def.rows.is_empty() && self.def.columns.is_empty() && self.def.values.is_empty()
    }
    /// What the values are called while they are chosen.
    fn value_label(&self, v: &Value) -> String {
        value_label(&self.names, v)
    }
    fn bbox(&self, k: u8) -> Vec<String> {
        let d = &self.def;
        let n = |c: usize| self.name(c).to_string();
        match k {
            0 => d.filters.iter().map(|c| n(*c)).collect(),
            1 | 2 => d.axis(k == 2).iter().map(|c| c.map_or_else(|| crate::lang::trc("menú", BOXES[3]).to_string(), n)).collect(),
            _ => d.values.iter().map(|v| self.value_label(v)).collect(),
        }
    }
    /// The name of a field in the table.
    pub(super) fn name(&self, c: usize) -> &str {
        self.def.names.get(&c).or(self.names.get(c)).map_or("", |n| n)
    }
    fn remove(&mut self, k: u8, i: usize) {
        let d = &mut self.def;
        match k {
            0 if i < d.filters.len() => drop(d.filters.remove(i)),
            1 | 2 => match d.axis(k == 2).get(i) {
                Some(Some(c)) => {
                    let c = *c;
                    d.leave_axis(c);
                    if k == 2 { &mut d.rows } else { &mut d.columns }.retain(|x| *x != c);
                }
                // The names of the values have to be somewhere: they go to the other one.
                Some(None) => d.place_values(k == 1, usize::MAX),
                None => {}
            },
            3 => d.remove_value(i),
            _ => {}
        }
    }
    /// Keeps the choice made in the item list and goes back to the fields.
    fn go_back(&mut self) {
        if let Some((c, v)) = self.items.take() {
            let listed: std::collections::BTreeSet<String> = v.iter().map(|x| x.0.key()).collect();
            // Groups without data are not in the list: they stay as they were.
            let unseen = self.def.hidden.get(&c).filter(|_| self.def.by(c).is_some()).cloned().unwrap_or_default().into_iter().filter(|k| !listed.contains(k));
            let hidden: std::collections::BTreeSet<String> = unseen.collect::<Vec<_>>().into_iter().chain(v.iter().filter(|x| !x.1).map(|x| x.0.key())).collect();
            if hidden.is_empty() {
                self.def.hidden.remove(&c);
            } else {
                self.def.hidden.insert(c, hidden);
            }
            self.selected = c;
            self.from = 0;
            self.show();
        }
    }
}

impl App {
    /// Pivot table under the cursor: sheet and index.
    pub(super) fn pivot_here(&mut self) -> Option<(usize, usize)> {
        let (sheet, _, (f, c)) = self.active()?;
        let v = self.sheet_view()?;
        ::spreadsheet::edit::Editor::pivot_at(&v.workbook, sheet, f, c).map(|k| (sheet, k))
    }
    /// The pivot table all of what is selected is in.
    pub(super) fn on_pivot(&mut self) -> Option<usize> {
        let (sheet, k) = self.pivot_here()?;
        let v = self.ranges();
        let l = &self.sheet_view()?.workbook;
        let at = |f, c| ::spreadsheet::edit::Editor::pivot_at(l, sheet, f, c) == Some(k);
        v.iter().all(|r| at(r.f0, r.c0) && at(r.f1, r.c1)).then_some(k)
    }
    pub(super) fn open_pivot(&mut self) {
        let Some((sheet, r, (f, c))) = self.sheet_and_selection() else { return };
        let changes = self.pivot_here();
        let def = match changes {
            Some((h, k)) => match self.edit(|e, v| e.read_pivot(&v.workbook, h, k)) {
                Some(d) => d,
                None => return,
            },
            None => {
                let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
                let origin = if let Some(t) = ::spreadsheet::pivot::source_at(&h, r) { t } else if (r.f0, r.c0) == (r.f1, r.c1) { super::sheet::whole_block(&h, f, c) } else { Range { f1: r.f1.min(h.used.0.max(1) - 1), c1: r.c1.min(h.used.1.max(1) - 1), ..r } };
                // Chosen beyond the data, nothing is left.
                if origin.f1 <= origin.f0 || origin.c1 < origin.c0 {
                    return self.notify("Pon el cursor en una tabla con títulos y datos, o elígela entera");
                }
                Definition::fresh(sheet, origin)
            }
        };
        let Some(v) = self.sheet_view() else { return };
        let (names, numbers) = names_of(&v.workbook, &def);
        let cell = TextField::new(&format!("{}{}", ::spreadsheet::letters((def.origin.c1 + 2).min(::spreadsheet::MAX_COLS - 1)), def.origin.f0 + 1));
        self.data.panel = Some(Panel::Pivot(PivotPanel { tab: self.current_tab(), def, names, numbers, changes, selected: 0, from: 0, items: None, grabbed: None, add_sheet: true, cell, focus: false, shown: LIST }));
    }
    pub(super) fn refresh_pivot(&mut self) {
        let Some((h, k)) = self.pivot_here() else { return self.notify("Pon el cursor en una tabla dinámica") };
        // Rows added under the source would be left out without a word.
        let more = self.pivot_growth(h, k).map_or(0, |d| d.1);
        if more > 0 {
            self.prompt = Some(super::file::Prompt {
                de: Some(self.current_tab()),
                text: if more == 1 { "Hay una fila más debajo de los datos de la tabla dinámica".into() } else { trf!("Hay {} filas más debajo de los datos de la tabla dinámica", more) },
                detail: "Al incluirlas, también cuentan a partir de ahora.".into(),
                buttons: vec![("Incluir", Action::Data(DataAction::RefreshWith(true))), ("Dejar fuera", Action::Data(DataAction::RefreshWith(false))), ("Cancelar", Action::Cancelled)],
            });
            return;
        }
        self.refresh_pivot_with(false);
    }
    /// The definition of a table with the rows under its source, and how many they are.
    fn pivot_growth(&mut self, h: usize, k: usize) -> Option<(Definition, u32)> {
        // Also when it is the first thing done with the file.
        if !self.can_edit() {
            return None;
        }
        let p = self.tabs.get_mut(self.current)?;
        let (View::Sheet(v), Some(e)) = (&p.view, &mut p.editor) else { return None };
        let mut d = e.read_pivot(&v.workbook, h, k).ok()?;
        let n = d.rows_below(&v.workbook);
        d.origin.f1 += n;
        Some((d, n))
    }
    pub(super) fn refresh_pivot_with(&mut self, more: bool) {
        let Some((h, k)) = self.pivot_here() else { return };
        let grown = if more { self.pivot_growth(h, k) } else { None };
        let done = self.edit(|e, v| match &grown {
            Some((d, _)) => e.change_pivot(&mut v.workbook, h, k, d).map(|_| ()),
            None => e.refresh_pivot(&mut v.workbook, h, k),
        });
        if done.is_some() {
            self.notify("Tabla dinámica actualizada");
        }
    }
    pub(super) fn remove_pivot(&mut self) {
        let Some((h, k)) = self.pivot_here() else { return };
        self.edit(|e, v| e.remove_pivot(&mut v.workbook, h, k));
    }
    pub(super) fn toggle_pivot_item(&mut self) {
        let Some((sheet, _, (f, c))) = self.active() else { return };
        self.edit(|e, v| e.toggle_pivot_item(&mut v.workbook, sheet, f, c));
    }
    /// The rows the active value comes from, in a new sheet. Returns whether it was one; if not,
    /// it is only said when it was asked for by name.
    pub(super) fn pivot_details(&mut self, asked: bool) -> bool {
        if self.pivot_here().is_none() {
            return false;
        }
        let Some((sheet, _, (f, c))) = self.active() else { return false };
        let made = self.sheet_view().is_some_and(|v| v.workbook.sheets[sheet].cell(f, c).is_some_and(|x| x.kind == ::spreadsheet::Kind::Num));
        if !made && !asked {
            return false;
        }
        if let Some((i, _)) = self.edit(|e, v| e.pivot_details(&mut v.workbook, sheet, f, c)) {
            if let Some(v) = self.sheet_view() {
                v.go_to_sheet(i);
            }
        }
        true
    }
    /// What two clicks do in the list of fields; in that of the items each one counts.
    pub(super) fn pivot_double(&self, a: Action) -> Option<Action> {
        match (a, &self.data.panel) {
            (Action::Data(DataAction::DField(i)), Some(Panel::Pivot(p))) if p.items.is_none() => Some(Action::Data(DataAction::DToggle(i))),
            _ => None,
        }
    }
    /// What can be done with a field of the list, with the right button.
    pub(super) fn pivot_field_menu(&mut self, i: u16, x: f32, y: f32) {
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return };
        if p.items.is_some() || i as usize >= p.names.len() {
            return;
        }
        p.selected = i as usize;
        let used = p.in_use(p.selected);
        let to = |k: u8, s: &'static str, key: &'static str| op(s, key, Action::Data(DataAction::DBox(k)));
        let v = vec![to(2, "Añadir a Filas", "3"), to(1, "Añadir a Columnas", "2"), to(3, "Añadir a Valores", "4"), to(0, "Añadir a Filtros", "1"), rule(), op("Quitar de la tabla", "Supr", Action::Data(DataAction::DToggle(i))).only_if(used)];
        self.open_menu(x, y, v);
    }
    /// Opens the item list of a field, to choose which ones count.
    fn items_of(&mut self, c: usize) {
        let Some(Panel::Pivot(p)) = &self.data.panel else { return };
        let def = p.def.clone();
        let Some(v) = self.sheet_view() else { return };
        let list = din::items(&v.workbook, &def, c);
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return };
        let hidden = p.def.hidden.get(&c);
        p.items = Some((c, list.into_iter().map(|i| { let on = !hidden.is_some_and(|s| s.contains(&i.key())); (i, on) }).collect()));
        (p.selected, p.from) = (0, 0);
    }
    pub(super) fn pivot_action(&mut self, a: DataAction) {
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return };
        p.focus = false;
        let mut open = None;
        match a {
            DataAction::DField(i) => {
                let i = i as usize;
                if let Some((_, v)) = &mut p.items {
                    if let Some(x) = v.get_mut(i) {
                        x.1 = !x.1;
                    }
                    p.selected = i;
                } else {
                    p.selected = i;
                    p.grabbed = Some(i);
                }
            }
            DataAction::DToggle(i) => {
                (p.selected, p.grabbed) = ((i as usize).min(p.names.len().saturating_sub(1)), None);
                p.toggle(i as usize);
            }
            DataAction::DValues => p.grabbed = Some(VALUES),
            DataAction::DBox(k) => {
                if p.items.is_none() && p.selected < p.names.len() {
                    let c = p.selected;
                    p.set(c, k);
                }
            }
            DataAction::DRemove(k, i) => p.remove(k, i as usize),
            DataAction::DFunction(i) => {
                return self.value_options(i as usize);
            }
            DataAction::DItem(i) => {
                if let Some((_, v)) = &mut p.items {
                    match i {
                        Some(i) => {
                            if let Some(x) = v.get_mut(i as usize) {
                                x.1 = !x.1;
                            }
                        }
                        None => {
                            let on = !v.iter().all(|x| x.1);
                            v.iter_mut().for_each(|x| x.1 = on);
                        }
                    }
                } else {
                    // From a box: opens the items of that field.
                    open = i;
                }
            }
            DataAction::DBack => p.go_back(),
            DataAction::DOption(k) => match k {
                0 => p.def.total_rows = !p.def.total_rows,
                1 => p.def.total_columns = !p.def.total_columns,
                2 => {
                    let on = !p.def.form.subtotal;
                    p.def.each_form(|f| f.subtotal = on);
                }
                3 => p.add_sheet = true,
                _ => {
                    p.add_sheet = false;
                    p.focus = true;
                    p.cell.all();
                }
            },
            _ => {}
        }
        if let Some(c) = open {
            self.items_of(c as usize);
        }
    }
    /// The definition being changed, and the field: that of the panel, or that under the cursor.
    fn chosen_field(&mut self) -> Option<(Definition, usize)> {
        if let Some(Panel::Pivot(p)) = &self.data.panel {
            return (p.items.is_none() && p.selected < p.names.len()).then(|| (p.def.clone(), p.selected));
        }
        let (sheet, _, (f, c)) = self.active()?;
        let Some((_, k)) = self.pivot_here() else {
            self.notify("Pon el cursor en una tabla dinámica");
            return None;
        };
        let field = self.edit(|e, v| e.pivot_field_at(&v.workbook, sheet, f, c))?;
        let Some(field) = field else {
            self.notify("Pon el cursor en un campo de las filas, de las columnas o de los filtros");
            return None;
        };
        Some((self.edit(|e, v| e.read_pivot(&v.workbook, sheet, k))?, field))
    }
    /// Makes a calculated field, or changes the one chosen in the panel.
    pub(super) fn pivot_formula(&mut self) {
        let (d, field) = if let Some(Panel::Pivot(p)) = &self.data.panel {
            (p.def.clone(), Some(p.selected).filter(|f| p.def.calculated(*f).is_some()))
        } else {
            let Some((h, k)) = self.pivot_here() else { return self.notify("Pon el cursor en una tabla dinámica") };
            let Some(d) = self.edit(|e, v| e.read_pivot(&v.workbook, h, k)) else { return };
            (d, None)
        };
        let Some(v) = self.sheet_view() else { return };
        let cv = ooxml::regional::current();
        let names = din::fields(&v.workbook, &d);
        let (name, formula) = match field {
            Some(f) => (names[f].clone(), d.calculated_text(&v.workbook, f, cv).unwrap_or_default()),
            None => (String::new(), "=".into()),
        };
        let items = vec![
            Row::Text(1, "Nombre", 300., ""),
            Row::Text(2, "Fórmula", 300., ""),
            Row::Note("Se calcula con lo que suman los otros campos en cada celda de la tabla. Un nombre con espacios puede ir entre comillas simples."),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut d = d.clone();
            let l = &app.sheet_view().ok_or("No hay ninguna hoja")?.workbook;
            let k = d.set_calculated(l, field, v.text(1), v.text(2), cv)?;
            if field.is_none() {
                d.values.push(Value::new(k, Function::Sum));
            }
            app.set_pivot(d)?;
            if let Some(Panel::Pivot(p)) = &mut app.data.panel {
                p.selected = k;
                p.show();
            }
            Ok(())
        };
        let mut f = Form::new("Campo calculado", items, Box::new(apply));
        (f.width, f.labels) = (460., 90.);
        self.open_form(f, vec![(1, name), (2, formula)]);
    }
    /// Takes away the calculated field chosen in the panel.
    pub(super) fn drop_formula(&mut self) {
        let Some((mut d, field)) = self.chosen_field() else { return };
        let Some(v) = self.sheet_view() else { return };
        if let Err(m) = d.remove_calculated(&v.workbook, field).and_then(|_| self.set_pivot(d)) {
            self.notify(m);
        }
    }
    /// Says what a change of a table could not keep.
    pub(super) fn say_unkept(&mut self, lost: &[&'static str]) {
        if let Some(m) = lost.first() {
            self.notify(*m);
        }
    }
    /// Leaves a definition in the panel, or in the table under the cursor.
    fn set_pivot(&mut self, d: Definition) -> Result<(), String> {
        if !matches!(self.data.panel, Some(Panel::Pivot(_))) {
            let (h, k) = self.pivot_here().ok_or("Pon el cursor en una tabla dinámica")?;
            let lost = self.dialog_edit(|e, v| e.change_pivot(&mut v.workbook, h, k, &d))?;
            self.say_unkept(&lost);
            return Ok(());
        }
        let v = self.sheet_view().ok_or("No hay ninguna hoja")?;
        let (names, numbers) = names_of(&v.workbook, &d);
        if let Some(Panel::Pivot(p)) = &mut self.data.panel {
            (p.def, p.names, p.numbers) = (d, names, numbers);
            p.show();
        }
        Ok(())
    }
    /// Runs something that may put a field in the rows or the columns: a column of dates goes there by
    /// months, and by years if there are several, as nobody wants one row for each day.
    pub(super) fn placing<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let placed = |s: &Self| match &s.data.panel {
            Some(Panel::Pivot(p)) => Some([&p.def.rows[..], &p.def.columns].concat()),
            _ => None,
        };
        let before = placed(self);
        let r = f(self);
        let Some((before, now)) = before.zip(placed(self)) else { return r };
        let new = now.into_iter().find(|c| !before.contains(c));
        let def = match &self.data.panel {
            Some(Panel::Pivot(p)) => new.map(|c| (c, p.def.clone())),
            _ => None,
        };
        if let Some(((c, mut d), v)) = def.zip(self.sheet_view()) {
            if c < d.width() && !d.in_groups(c) {
                if let Some(units) = d.groupable(&v.workbook, c).and_then(|(dates, min, max)| dates.then(|| usual_units(min, max, v.workbook.f1904))) {
                    if !units.is_empty() && d.group_dates(&v.workbook, c, &units, None, None, 1.).is_ok() {
                        let _ = self.set_pivot(d);
                    }
                }
            }
        }
        r
    }
    pub(super) fn pivot_groups(&mut self, on: bool) {
        let Some((mut d, field)) = self.chosen_field() else { return };
        let Some(v) = self.sheet_view() else { return };
        if !on {
            if !d.in_groups(field) {
                return self.notify("Ese campo no está agrupado");
            }
            d.ungroup(&v.workbook, field);
            if let Err(m) = self.set_pivot(d) {
                self.notify(m);
            }
            return;
        }
        let Some((dates, min, max)) = d.groupable(&v.workbook, field) else {
            return self.notify("Solo se agrupan los campos que tienen únicamente fechas o números");
        };
        let column = d.column(field);
        let f1904 = v.workbook.f1904;
        let (mut from, mut to, mut every) = (None, None, 0.);
        if let Some(&By::Steps { start, end, step, .. }) = d.by(column) {
            (from, to, every) = (start, end, step);
        }
        let show = move |x: Option<f64>| x.map_or(String::new(), |x| if dates { ooxml::format::format_value(x, ooxml::regional::current().short_date, f1904).text } else { ooxml::format::general(x, 15) });
        let mut items = vec![];
        if dates {
            let mut now = d.units(column);
            if now.is_empty() {
                now = usual_units(min, max, f1904);
                now.insert(Unit::Months);
            }
            items.extend(UNITS.iter().rev().enumerate().map(|(i, u)| Row::Check(10 + i as u8, unit_label(u.0), now.contains(&u.0))));
        }
        items.extend([Row::Text(1, "Desde", 130., "Vacío: el primero"), Row::Text(2, "Hasta", 130., "Vacío: el último"), Row::Text(3, if dates { "Cada cuántos días" } else { "Cada" }, 130., "")]);
        if every <= 0. {
            // About ten of them.
            every = if dates { 1. } else { 10f64.powf((max - min).max(1.).log10().ceil() - 1.) };
        }
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let bound = |id: u8| -> Result<Option<f64>, String> {
                if v.text(id).is_empty() {
                    return Ok(None);
                }
                ::spreadsheet::input::number(v.text(id), 0., f1904).map(|x| Some(x.0)).ok_or_else(|| if dates { "Escribe una fecha" } else { "Escribe un número" }.to_string())
            };
            let (from, to) = (bound(1)?, bound(2)?);
            let mut d = d.clone();
            let l = &app.sheet_view().ok_or("No hay ninguna hoja")?.workbook;
            if dates {
                let units: std::collections::BTreeSet<Unit> = UNITS.iter().rev().enumerate().filter(|(i, _)| v.on(10 + *i as u8)).map(|x| x.1.0).collect();
                let step = if units.len() == 1 && units.contains(&Unit::Days) { v.number(3)? } else { 1. };
                d.group_dates(l, column, &units, from, to, step)?;
            } else {
                d.group_numbers(l, column, from, to, v.number(3)?)?;
            }
            app.set_pivot(d)
        };
        let mut f = Form::new("Agrupar un campo", items, Box::new(apply));
        (f.width, f.labels) = (460., 140.);
        if dates {
            // Several days go together only when there is nothing else.
            f.visible = |v, id| id != 3 || (10..10 + UNITS.len() as u8).all(|k| v.on(k) == (UNITS[UNITS.len() - 1 - (k - 10) as usize].0 == Unit::Days));
        }
        self.open_form(f, vec![(1, show(from)), (2, show(to)), (3, ooxml::format::general(every, 15))]);
    }
    /// How a value of the panel is computed and shown.
    fn value_options(&mut self, i: usize) {
        use crate::lang::tr;
        let Some(Panel::Pivot(p)) = &self.data.panel else { return };
        let Some(v) = p.def.values.get(i) else { return };
        let functions: Vec<Function> = Function::all().collect();
        let title = v.name.clone().unwrap_or_default();
        let items = vec![
            Row::Choice(1, "Operación", functions.iter().map(|f| tr(f.name()).to_string()).collect(), functions.iter().position(|f| *f == v.function).unwrap_or(0)),
            Row::Choice(2, "Mostrar como", Show::ALL.iter().map(|s| show_label(*s).to_string()).collect(), Show::ALL.iter().position(|s| *s == v.show).unwrap_or(0)),
            Row::Text(3, "Título", 180., "Vacío: el de siempre"),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let Some(Panel::Pivot(p)) = &mut app.data.panel else { return Ok(()) };
            let (name, show) = (v.text(3), Show::ALL[v.choice(2)]);
            if p.names.iter().any(|n| n.eq_ignore_ascii_case(name)) && !name.is_empty() {
                return Err("Un campo ya se llama así: elige otro título".into());
            }
            if let Some(x) = p.def.values.get_mut(i) {
                if x.show != show {
                    x.format = None;
                }
                let function = functions[v.choice(1)];
                // A title that was there speaks of what was done before.
                let stale = function != x.function && x.name.as_deref() == Some(name);
                (x.function, x.show, x.name) = (function, show, (!name.is_empty() && !stale).then(|| name.to_string()));
            }
            Ok(())
        };
        let mut f = Form::new("Opciones del valor", items, Box::new(apply));
        (f.width, f.labels) = (460., 130.);
        self.open_form(f, vec![(3, title)]);
    }
    /// How the items of a field are sorted, and whether only the biggest ones stay.
    pub(super) fn pivot_order(&mut self) {
        use crate::lang::tr;
        let Some((d, field)) = self.chosen_field() else { return };
        if !d.rows.contains(&field) && !d.columns.contains(&field) {
            return self.notify("Pon antes el campo en las filas o en las columnas");
        }
        let Some(v) = self.sheet_view() else { return };
        let names = din::fields(&v.workbook, &d);
        let values: Vec<String> = d.values.iter().map(|x| crate::lang::own(&x.name.clone().unwrap_or_else(|| value_label(&names, x)))).collect();
        let (order, top) = (d.order.get(&field).copied().unwrap_or(Order { descending: false, by: None }), d.top.get(&field).copied());
        let by = std::iter::once(tr("Su nombre").to_string()).chain(values.iter().cloned()).collect();
        let mut items = vec![Row::Choice(1, "Ordenar por", by, order.by.map_or(0, |b| b + 1)), Row::Check(2, "De mayor a menor", order.descending)];
        if !values.is_empty() {
            let which = ["Todos", "Los mayores", "Los menores"].iter().map(|s| tr(s).to_string()).collect();
            items.extend([Row::Choice(3, "Mostrar", which, top.map_or(0, |t| 1 + t.smallest as usize)), Row::Text(4, "Cuántos", 70., ""), Row::Choice(5, "Según", values, top.map_or(0, |t| t.by))]);
        }
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut d = d.clone();
            let new = Order { descending: v.on(2), by: v.choice(1).checked_sub(1) };
            let changed = new != order;
            d.order.insert(field, new);
            d.top.remove(&field);
            if v.choice(3) > 0 {
                let count = v.number(4)?;
                if !(1. ..=1e6).contains(&count) || count.fract() != 0. {
                    return Err("Escribe cuántos elementos quieres, de 1 en adelante".into());
                }
                d.top.insert(field, Top { count: count as u32, smallest: v.choice(3) == 2, by: v.choice(5) });
            }
            // Asked for by its name, it no longer goes as somebody put it.
            if new.by.is_none() && (changed || d.top.get(&field) == top.as_ref()) {
                d.by_hand.remove(&field);
                d.by_letters.remove(&field);
            }
            app.set_pivot(d)
        };
        let mut f = Form::new("Ordenar un campo", items, Box::new(apply));
        (f.width, f.labels) = (420., 130.);
        f.visible = |v, id| !matches!(id, 4 | 5) || v.choice(3) > 0;
        self.open_form(f, vec![(4, top.map_or(10, |t| t.count).to_string())]);
    }
    pub(super) fn accept_pivot(&mut self) {
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return };
        if p.items.is_some() {
            p.go_back();
            return;
        }
        if p.is_empty() {
            return self.notify(NOTHING);
        }
        let (d, changes, fresh, cell) = (p.def.clone(), p.changes, p.add_sheet, p.cell.text.trim().to_string());
        let target = if fresh {
            Target::NewSheet
        } else {
            let Some(v) = self.sheet_view() else { return };
            let (sheet, r) = match cell.rsplit_once('!') {
                Some((n, r)) => (v.workbook.sheet_index(n.trim_matches('\'')), r),
                None => (Some(v.idx), cell.as_str()),
            };
            match (sheet, ::spreadsheet::cell_ref(r)) {
                (Some(h), Some((f, c))) => Target::Cell(h, f, c),
                _ => return self.notify("Escribe la celda donde va la tabla, como H1"),
            }
        };
        let r = match changes {
            Some((h, k)) => self.edit(|e, v| {
                let lost = e.change_pivot(&mut v.workbook, h, k, &d)?;
                Ok((h, v.workbook.sheets[h].pivots().get(k).copied().unwrap_or(Range::single(0, 0)), lost))
            }).map(|(h, r, lost)| {
                self.say_unkept(&lost);
                (h, r)
            }),
            None => self.edit(|e, v| e.create_pivot(&mut v.workbook, &d, target)),
        };
        let Some((h, r)) = r else { return };
        self.data.panel = None;
        if let Some(v) = self.sheet_view() {
            v.go_to_sheet(h);
            v.go_to_cell(r.f0, r.c0);
        }
    }
    pub(super) fn pivot_key(&mut self, k: Key, m: Mods, text: Option<&str>) {
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return };
        if p.focus && !matches!(k, Key::Enter | Key::Esc | Key::Tab) {
            p.cell.key(k, m, text);
            return;
        }
        match k {
            Key::Esc if p.focus => p.focus = false,
            Key::Esc if p.items.is_some() => p.go_back(),
            Key::Esc => self.close_data(),
            Key::Enter => {
                self.stop_pointing();
                self.accept_pivot()
            }
            Key::Tab if p.changes.is_none() => {
                p.focus = !p.focus;
                p.add_sheet = !p.focus && p.add_sheet;
                p.cell.all();
            }
            Key::Up => {
                p.selected = p.selected.saturating_sub(1);
                p.show();
            }
            Key::Down => {
                p.selected += 1;
                p.show();
            }
            Key::Delete | Key::Backspace if p.items.is_none() => {
                let c = p.selected;
                p.def.remove(c);
            }
            Key::Char(' ') => {
                if let Some((_, v)) = &mut p.items {
                    if let Some(x) = v.get_mut(p.selected) {
                        x.1 = !x.1;
                    }
                }
            }
            Key::Char(c @ '1'..='4') if p.items.is_none() && p.selected < p.names.len() => {
                let e = p.selected;
                p.set(e, c as u8 - b'1');
            }
            Key::Char('g') if p.items.is_none() => self.pivot_groups(true),
            Key::Char('o') if p.items.is_none() => self.pivot_order(),
            Key::Char('d') if p.items.is_none() => self.open_pivot_design(),
            // The names of the values, to the rows or to the columns.
            Key::Char('v') if p.items.is_none() && p.def.values.len() > 1 => p.def.place_values(!p.def.on_rows, usize::MAX),
            Key::Char('f') if p.items.is_none() => self.pivot_formula(),
            Key::Char('e') if p.items.is_none() => {
                let c = p.selected;
                self.items_of(c);
            }
            _ => {}
        }
    }
    pub(super) fn paint_pivot(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let of = match &self.data.panel {
            Some(Panel::Pivot(PivotPanel { items: Some((c, _)), def, .. })) => Some((*c, def.clone())),
            _ => None,
        };
        let dated = of.zip(self.sheet_view()).and_then(|((c, d), v)| d.dated(&v.workbook, c));
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return };
        // In a low window the lists are shorter.
        let width = WIDTH.min(aw - 4.);
        // In a narrow one, the options go one below another, under the buttons of the list.
        let narrow = width < 600.;
        let full = HEIGHT + if narrow { 100. } else { 0. };
        let short = (full + 4. - ah).clamp(0., 160.);
        let height = full - short;
        p.shown = LIST - (short / ROW_H).ceil() as usize - p.items.is_some() as usize;
        p.from = p.from.min(p.len().saturating_sub(p.shown));
        let rows = p.shown;
        let title = if p.changes.is_some() { "Cambiar la tabla dinámica" } else { "Tabla dinámica" };
        let shown_names: Vec<String> = (0..p.names.len()).map(|c| p.name(c).to_string()).collect();
        let (names, def, items, selected, from, changes, fresh, cell, focus) = (shown_names, p.def.clone(), p.items.clone(), p.selected, p.from, p.changes, p.add_sheet, p.cell.clone(), p.focus);
        let empty = p.is_empty();
        let bboxes: Vec<Vec<String>> = (0..4).map(|k| p.bbox(k)).collect();
        let grabbed = p.grabbed.map(|c| if c == VALUES { crate::lang::trc("menú", BOXES[3]).to_string() } else { p.name(c).to_string() });
        let (x, y) = self.panel_frame(o, aw, ah, width, height, title, t);
        let origin = trf!("Datos: {}", ::spreadsheet::r1c1::cells(def.origin));
        let w = self.width(&origin, 13., false);
        self.label(o, &origin, x + width - 12. - w, y + 22., 13., t.muted, false);
        // Left list: fields, or the items of one.
        let (lx, ly, lw) = (x + 12., y + 44., (width * 0.32).min(210.));
        let total = items.as_ref().map_or(names.len(), |e| e.1.len());
        match &items {
            Some((c, v)) => {
                let w = self.framed_button(o, "← Campos", lx - 2., ly - 4., 24., Action::Data(DataAction::DBack), t);
                self.raw_clipped(o, &names[*c], lx + w + 4., ly + 8., lw - w - 4., SIZE, t.text);
                let all_items = v.iter().all(|x| x.1);
                self.panel_checkbox(o, lx, ly + 24., "(Todos)", all_items, Action::Data(DataAction::DItem(None)), t);
            }
            None => {
                self.label(o, "Campos", lx, ly + 8., SIZE, t.muted, false);
            }
        }
        let y0 = ly + if items.is_some() { 48. } else { 24. };
        o.push(Command::Rect { x: lx - 2., y: y0 - 2., w: lw + 4., h: rows as f32 * ROW_H + 4., color: t.field });
        o.extend(render::frame(lx - 2., y0 - 2., lw + 4., rows as f32 * ROW_H + 4., 1., t.line));
        for i in from..(from + rows).min(total) {
            let yy = y0 + (i - from) as f32 * ROW_H;
            let c = [lx, yy, lw, ROW_H];
            if i == selected {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.active_header });
            } else if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            match &items {
                Some((_, v)) => {
                    let (it, on) = &v[i];
                    self.paint_check(o, [lx + 4., yy + 4., 14., 14.], *on, t);
                    self.raw_clipped(o, &def.item_shown(dated.as_ref(), items.as_ref().map_or(0, |x| x.0), it), lx + 24., yy + 11., lw - 28., SIZE, t.text);
                }
                None => {
                    let in_use = def.on_any(i);
                    let n = if names[i].is_empty() { crate::lang::tr("(sin título)") } else { &names[i] };
                    self.raw_clipped(o, n, lx + 6., yy + 11., lw - 12., SIZE, if in_use && i != selected { t.accent } else { t.text });
                }
            }
            access::row(c, i == selected);
            self.areas.push((c, Action::Data(DataAction::DField(i as u16))));
        }
        if total > rows {
            let (h, g) = (rows as f32 * ROW_H, (rows as f32 * ROW_H * rows as f32 / total as f32).max(14.));
            let k = from as f32 / (total - rows) as f32;
            o.push(Command::Rect { x: lx + lw - 4., y: y0 + (h - g) * k, w: 4., h: g, color: t.muted });
        }
        // The four boxes.
        let cx = lx + lw + 18.;
        let (cw, ch) = ((x + width - 20. - cx) / 2., 150. - short / 2.);
        let fit = ((ch - 22.) / ROW_H) as usize;
        let axes = [def.axis(false), def.axis(true)];
        for k in 0..4u8 {
            let bx = cx + (k % 2) as f32 * (cw + 8.);
            let by = ly + (k / 2) as f32 * (ch + 10.);
            self.label(o, &format!("{} ({})", crate::lang::trc("menú", BOXES[k as usize]), k + 1), bx, by + 8., SIZE, t.muted, false);
            let c = [bx, by + 20., cw, ch - 20.];
            let over = inside(c, self.mouse.0, self.mouse.1);
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over && grabbed.is_some() { t.active_header } else { t.field } });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
            access::named(c, crate::lang::trc("menú", BOXES[k as usize]));
            self.areas.push((c, Action::Data(DataAction::DBox(k))));
            for (i, s) in bboxes[k as usize].iter().enumerate().take(fit) {
                let the_values = matches!(k, 1 | 2) && axes[k as usize - 1].get(i) == Some(&None);
                let yy = c[1] + 2. + i as f32 * ROW_H;
                let field = match k {
                    0 => def.filters.get(i),
                    1 | 2 => axes[k as usize - 1].get(i).and_then(Option::as_ref),
                    _ => def.values.get(i).map(|v| &v.field),
                };
                let filtered = field.is_some_and(|c| def.hidden.contains_key(c) || k != 0 && def.top.contains_key(c)) && k < 3;
                let e = [bx + 2., yy, cw - 26., ROW_H];
                if inside(e, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: e[0], y: e[1], w: e[2], h: e[3], color: t.over });
                }
                let s = if k == 3 { format!("{s} ▾") } else if filtered { trf!("{} (filtrado)", s) } else { s.clone() };
                self.raw_clipped(o, &s, bx + 8., yy + 11., cw - 34., SIZE, if the_values { t.muted } else { t.text });
                let a = if the_values { DataAction::DValues } else if k == 3 { DataAction::DFunction(i as u16) } else { DataAction::DItem(field.map(|c| *c as u16)) };
                self.areas.push((e, Action::Data(a)));
                let q = [bx + cw - 22., yy + 2., 18., 18.];
                if inside(q, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
                }
                if the_values {
                    // It cannot be taken away, but it goes to the other box.
                    self.label(o, if k == 1 { "↓" } else { "↑" }, q[0] + 5., q[1] + 9., SIZE, t.muted, false);
                } else {
                    Self::cross(o, q[0] + 9., q[1] + 9., 4., t.muted);
                }
                self.areas.push((q, Action::Data(DataAction::DRemove(k, i as u16))));
            }
            if bboxes[k as usize].len() > fit {
                self.label(o, &format!("y {} más", bboxes[k as usize].len() - fit), bx + 8., c[1] + c[3] - 10., 12., t.muted, false);
            }
        }
        // Options.
        let mut oy = ly + 2. * (ch + 10.) + 4.;
        let bottom = y0 + rows as f32 * ROW_H + 6.;
        let left = if narrow { lx } else { cx };
        if narrow {
            oy = oy.max(bottom + 62.);
        }
        let mut ox = left;
        ox += self.panel_checkbox(o, ox, oy, "Total de filas", def.total_rows, Action::Data(DataAction::DOption(0)), t);
        ox += self.panel_checkbox(o, ox, oy, "Total de columnas", def.total_columns, Action::Data(DataAction::DOption(1)), t);
        if narrow {
            (ox, oy) = (left, oy + ROW_H);
        }
        self.panel_checkbox(o, ox, oy, "Subtotales", def.form.subtotal, Action::Data(DataAction::DOption(2)), t);
        oy += ROW_H + 6.;
        if changes.is_none() {
            let mut ox = left;
            ox += self.label(o, "Dónde:", ox, oy + 11., SIZE, t.muted, false) + 12.;
            ox += self.panel_option(o, ox, oy, "Hoja nueva", fresh, Action::Data(DataAction::DOption(3)), t);
            ox += self.panel_option(o, ox, oy, "En la celda", !fresh, Action::Data(DataAction::DOption(4)), t);
            self.panel_field(o, &cell, [ox, oy - 1., 96., 24.], 0, focus, t);
        }
        let hint = crate::lang::tr("Haz doble clic en un campo para ponerlo o quitarlo, arrástralo a una caja, o elígelo y pulsa el número de la caja. Pulsa un campo de una caja para elegir sus elementos.");
        let lines = self.lines(hint, width - 24., 12., 3);
        for (i, l) in lines.iter().enumerate() {
            self.raw_label(o, l, x + 12., y + height - 52. - (lines.len() - 1 - i) as f32 * 14., 12., t.muted, false);
        }
        if items.is_none() {
            let can = def.in_groups(selected);
            let by = bottom;
            if def.calculated(selected).is_some() {
                self.framed_button(o, "Cambiar la fórmula…", lx - 2., by, 25., Action::Data(DataAction::DFormula(true)), t);
                self.framed_button(o, "Quitar el campo", lx - 2., by + 28., 25., Action::Data(DataAction::DFormula(false)), t);
            } else {
            let gw = self.framed_button(o, "Agrupar…", lx - 2., by, 25., Action::Data(DataAction::DGroups(true)), t);
            if can {
                self.framed_button(o, "Desagrupar", lx + gw + 4., by, 25., Action::Data(DataAction::DGroups(false)), t);
            }
            let mut ox = lx - 2.;
            if def.rows.contains(&selected) || def.columns.contains(&selected) {
                ox += self.framed_button(o, "Ordenar…", ox, by + 28., 25., Action::Data(DataAction::DOrder), t) + 6.;
            }
            self.framed_button(o, "Campo calculado…", ox, by + 28., 25., Action::Data(DataAction::DFormula(true)), t);
            }
        }
        if items.is_none() {
            self.framed_button(o, "Diseño…", x + 12., y + height - 40., 25., Action::Data(DataAction::DDesign), t);
        }
        if empty && items.is_none() {
            // Nothing to accept yet, and why.
            let (right, yb) = (x + width - 12., y + height - 42.);
            let w = self.width("Cancelar", SIZE, false) + 28.;
            self.dialog_button(o, "Cancelar", right - w, yb, false, Action::Data(DataAction::Cancel), t);
            let w2 = self.width("Aceptar", SIZE, false) + 28.;
            let bx = right - w - 8. - w2;
            o.push(Command::Rect { x: bx, y: yb, w: w2, h: 30., color: t.field });
            o.extend(render::frame(bx, yb, w2, 30., 1., t.line));
            self.label(o, "Aceptar", bx + w2 / 2., yb + 15., SIZE, t.muted, true);
            let from = x + 12. + self.width("Diseño…", SIZE, false) + 32.;
            let why = self.lines(crate::lang::tr(NOTHING), bx - 12. - from, 12., 2);
            for (i, s) in why.iter().enumerate() {
                self.raw_label(o, s, from, yb + 15. + (i as f32 - (why.len() - 1) as f32 / 2.) * 14., 12., t.text, false);
            }
        } else {
            self.foot_buttons(o, x + width - 12., y + height - 42., &[("Aceptar", Action::Data(DataAction::Accept)), ("Cancelar", Action::Data(DataAction::Cancel))], t);
        }
        // The dragged field follows the mouse.
        if let Some(s) = grabbed.filter(|_| (self.mouse.0 - self.pressed.0).abs() >= 4. || (self.mouse.1 - self.pressed.1).abs() >= 4.) {
            let w = self.raw_width(&s, SIZE, false) + 16.;
            let (mx, my) = (self.mouse.0 + 8., self.mouse.1 + 4.);
            o.push(Command::Overlay { x: mx, y: my, w, h: ROW_H, color: t.accent, alpha: 0.25 });
            self.raw_label(o, &s, mx + 8., my + 11., SIZE, t.text, false);
        }
    }
}
