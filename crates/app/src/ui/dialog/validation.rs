//! Data validation: the dialog, the arrow of the lists, the input message
//! and the warning when typing a value that is not allowed.
use super::super::calc_tables::total_in;
use super::*;
use ::spreadsheet::functions::{to_spanish, to_english};
use ::spreadsheet::validation::{subtract, Warning, Class, Validation};
use ::spreadsheet::{r1c1, Range};
use ooxml::format::Format as Code;

const PAGES: [&str; 3] = ["Criterio", "Mensaje de entrada", "Mensaje de error"];
const CLASSES: [(&str, Class); 8] = [
    ("Cualquier valor", Class::Any),
    ("Número entero", Class::Whole),
    ("Número decimal", Class::Decimal),
    ("Lista", Class::List),
    ("Fecha", Class::Date),
    ("Hora", Class::Hour),
    ("Longitud del texto", Class::TextLength),
    ("Fórmula propia", Class::Own),
];
const OPERATORS: [(&str, &str); 8] = [
    ("entre", "between"),
    ("no entre", "notBetween"),
    ("igual a", "equal"),
    ("distinto de", "notEqual"),
    ("mayor que", "greaterThan"),
    ("menor que", "lessThan"),
    ("mayor o igual que", "greaterThanOrEqual"),
    ("menor o igual que", "lessThanOrEqual"),
];
const ALERTS: [(&str, Warning); 3] = [("Detener", Warning::Stop), ("Advertencia", Warning::Warn), ("Información", Warning::Inform)];

/// The values of a list that its menu shows.
const MOST: usize = 500;

const V1: u8 = 1;
const V2: u8 = 2;
const SOURCE: u8 = 3;
const INPUT_TITLE: u8 = 4;
const INPUT_MSG: u8 = 5;
const TITLE_ERROR: u8 = 6;
const MSG_ERROR: u8 = 7;

struct ValidationDialog {
    sheet: usize,
    range: Range,
    page: usize,
    class: usize,
    op: usize,
    blank: bool,
    arrow: bool,
    input: bool,
    error: bool,
    warning: usize,
    f1904: bool,
    /// The one there already was, which can be removed, as it is for the first cell chosen.
    existing: Option<Validation>,
    /// Its fields as they were shown.
    shown: Vec<(u8, String)>,
    /// Also in the other cells that have it.
    others: bool,
}

/// Dates are shown in the order in which they are read, with their time if they have one.
fn code_of(c: Class, n: f64) -> String {
    match c {
        Class::Date if n.fract() != 0. => format!("{} hh:mm:ss", ::ooxml::regional::current().short_date),
        Class::Date => ::ooxml::regional::current().short_date.into(),
        _ => "hh:mm:ss".into(),
    }
}
/// A limit as it is typed: number, date or time, or a formula.
pub(super) fn show(f: &str, c: Class, f1904: bool, at: (u32, u32)) -> String {
    if f.is_empty() {
        return String::new();
    }
    match f.trim().parse::<f64>().ok().filter(|n| n.is_finite()) {
        Some(n) if matches!(c, Class::Date | Class::Hour) => Code::parse(&code_of(c, n)).number(n, f1904).text,
        Some(n) => crate::regional::decimal(n.to_string()),
        None => r1c1::shown(format!("={}", to_spanish(f)), at),
    }
}
fn read_limit(s: &str, f1904: bool, at: (u32, u32)) -> Result<String, String> {
    let t = r1c1::typed(s.trim(), at);
    let t = t.as_str();
    if t.is_empty() {
        return Err("Falta un valor".into());
    }
    if let Some(f) = t.strip_prefix('=') {
        let f = to_english(f)?;
        ::spreadsheet::eval::compile(&f).ok_or("Esa fórmula no se entiende")?;
        return Ok(f);
    }
    let today = ::spreadsheet::eval::today(f1904);
    ::spreadsheet::input::number(t, today, f1904).map(|x| x.0.to_string()).ok_or_else(|| trf!("«{}» no es un número, una fecha ni una hora", t))
}
/// Source of the list: values separated by semicolons, or a range with =.
fn show_source(f: &str, at: (u32, u32)) -> String {
    match f.trim().strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        Some(t) => t.replace("\"\"", "\"").split(',').map(str::trim).collect::<Vec<_>>().join(&::ooxml::regional::current().separator.to_string()),
        None if f.is_empty() => String::new(),
        None => r1c1::shown(format!("={}", to_spanish(f)), at),
    }
}
/// `name` says what is a name of the book.
fn read_source(s: &str, name: &dyn Fn(&str) -> bool, at: (u32, u32)) -> Result<String, String> {
    let typed = r1c1::typed(s.trim(), at);
    // Without the =, values can look like cells: only a range is one.
    let alone = r1c1::reference(&typed, at);
    let t = if is_range(&alone) && !name(&typed) { alone.as_str() } else { typed.as_str() };
    // A range or a name alone is one also without the =, as in LibreOffice.
    if is_range(t) || name(t) {
        return to_english(t);
    }
    if let Some(f) = t.strip_prefix('=') {
        return to_english(f);
    }
    // `;` always; `,` too where it separates arguments.
    let sep = ::ooxml::regional::current().separator;
    let v: Vec<&str> = t.split([';', sep]).map(str::trim).filter(|x| !x.is_empty()).collect();
    if v.is_empty() {
        return Err("Escribe los valores separados por punto y coma, o un rango como =$A$1:$A$9".into());
    }
    let s = format!("\"{}\"", v.join(",").replace('"', "\"\""));
    if s.len() > 257 {
        return Err("La lista escrita no puede pasar de 255 caracteres: usa un rango".into());
    }
    Ok(s)
}

/// Two corners of a sheet, with its name or without it: `$A$1:$A$9`. An hour is not one.
fn is_range(t: &str) -> bool {
    let (sheet, cells) = t.rsplit_once('!').map_or(("x", t), |x| x);
    let corner = |c: &str| c.contains(|x: char| x.is_ascii_alphabetic()) && ::spreadsheet::cell_ref(&c.replace('$', "")).is_some();
    !sheet.is_empty() && !t.contains([';', '"']) && cells.split_once(':').is_some_and(|(a, b)| corner(a) && corner(b))
}

impl App {
    pub(in super::super) fn open_validation(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, range, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        if h.protected {
            return self.warn("La hoja está protegida");
        }
        let f1904 = v.workbook.f1904;
        let existing = h.validation(f, c).map(|x| x.at((range.f0, range.c0)));
        let x = existing.clone().unwrap_or(Validation { blank: true, dropdown: true, ..Default::default() });
        let class = CLASSES.iter().position(|k| k.1 == x.class).unwrap_or(0);
        let op = OPERATORS.iter().position(|k| k.1 == x.operator).unwrap_or(0);
        let (te, me) = x.input.clone().or_else(|| x.quiet[0].clone()).unwrap_or_default();
        let (tr, mr) = x.error.clone().or_else(|| x.quiet[1].clone()).unwrap_or_default();
        let mut d = ValidationDialog {
            sheet,
            range,
            page: 0,
            class,
            op,
            blank: x.blank,
            arrow: x.dropdown,
            // As in Excel, whoever writes a message wants it seen; only one that was there and was quiet stays so.
            input: x.input.is_some() || x.quiet[0].is_none(),
            error: existing.is_none() || x.error.is_some(),
            warning: ALERTS.iter().position(|k| k.1 == x.warning).unwrap_or(0),
            f1904,
            existing,
            shown: vec![],
            others: false,
        };
        let at = (range.f0, range.c0);
        let (v1, v2) = if x.class == Class::List { (String::new(), String::new()) } else { (show(&x.f1, x.class, f1904, at), show(&x.f2, x.class, f1904, at)) };
        let fields = vec![(V1, v1), (V2, v2), (SOURCE, if x.class == Class::List { show_source(&x.f1, at) } else { String::new() }), (INPUT_TITLE, te), (INPUT_MSG, me), (TITLE_ERROR, tr), (MSG_ERROR, mr)];
        d.shown = fields.clone();
        self.open_dialog(Box::new(d), fields, 10);
    }
}

impl ValidationDialog {
    /// The cells with the same validation that are not chosen.
    fn rest(&self) -> Vec<Range> {
        self.existing.iter().flat_map(|x| &x.ranges).flat_map(|g| subtract(*g, self.range)).collect()
    }
}

impl Content for ValidationDialog {
    fn title(&self) -> String {
        "Validación de datos".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            SOURCE | V1 | V2 => Points::Formula,
            _ => Points::No,
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Label(s.into());
        let list = |id: u8, width: f32, v: Vec<&str>, e: usize| Control::Dropdown { id, width, options: v.into_iter().map(String::from).collect(), selected: e };
        let bbox = |id: u8, s: &str, on: bool| Control::Checkbox { id, text: s.into(), on };
        let mut f = vec![vec![Control::Tabs { id: 0, options: PAGES.to_vec(), selected: self.page }]];
        match self.page {
            0 => {
                let class = CLASSES[self.class].1;
                f.push(vec![rot("Permitir"), list(10, 200., CLASSES.iter().map(|x| x.0).collect(), self.class), bbox(12, "Dejar en blanco", self.blank)]);
                match class {
                    Class::Any => f.push(vec![Control::Muted("Se puede escribir cualquier cosa.".into())]),
                    Class::List => {
                        f.push(vec![rot("Origen"), Control::TextField { id: SOURCE, width: 380. }]);
                        f.push(vec![Control::Muted("Valores separados por punto y coma, o un rango como =$A$1:$A$9".into())]);
                        f.push(vec![bbox(13, "Flecha para desplegar la lista en la celda", self.arrow)]);
                    }
                    Class::Own => {
                        f.push(vec![rot("Fórmula"), Control::TextField { id: V1, width: 380. }]);
                        f.push(vec![Control::Muted("Debe dar VERDADERO; como si fuera la de la primera celda".into())]);
                    }
                    _ => {
                        f.push(vec![rot("Datos"), list(11, 200., OPERATORS.iter().map(|x| x.0).collect(), self.op)]);
                        let (a, b) = if self.op < 2 { ("Mínimo", Some("Máximo")) } else { ("Valor", None) };
                        let mut v = vec![rot(a), Control::TextField { id: V1, width: 140. }];
                        if let Some(b) = b {
                            v.extend([rot(b), Control::TextField { id: V2, width: 140. }]);
                        }
                        f.push(v);
                        let help = match class {
                            Class::Date => "Fechas como 31/12/2025, o una fórmula como =HOY()",
                            Class::Hour => "Horas como 9:30",
                            Class::TextLength => "Número de caracteres",
                            _ => "Números, o una fórmula que empiece por =",
                        };
                        f.push(vec![Control::Muted(help.into())]);
                    }
                }
            }
            1 => {
                f.push(vec![bbox(14, "Mostrar este mensaje al elegir la celda", self.input)]);
                f.push(vec![rot("Título "), Control::TextField { id: INPUT_TITLE, width: 400. }]);
                f.push(vec![rot("Mensaje"), Control::TextField { id: INPUT_MSG, width: 400. }]);
            }
            _ => {
                f.push(vec![bbox(15, "Avisar al escribir un valor que no vale", self.error)]);
                f.push(vec![rot("Estilo "), list(16, 160., ALERTS.iter().map(|x| x.0).collect(), self.warning)]);
                f.push(vec![rot("Título "), Control::TextField { id: TITLE_ERROR, width: 400. }]);
                f.push(vec![rot("Mensaje"), Control::TextField { id: MSG_ERROR, width: 400. }]);
                f.push(vec![Control::Muted(
                    match ALERTS[self.warning].1 {
                        Warning::Stop => "No deja escribirlo.",
                        Warning::Warn => "Pregunta si se quiere dejar así.",
                        Warning::Inform => "Solo lo dice; se puede dejar o cancelar.",
                    }
                    .into(),
                )]);
            }
        }
        if self.existing.is_some() {
            if !self.rest().is_empty() {
                f.push(vec![bbox(21, "También en las demás celdas que tienen esta validación", self.others)]);
            }
            f.push(vec![Control::Button { id: 20, text: "Quitar la validación".into() }]);
        }
        f
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(0, i) => self.page = i as usize % PAGES.len(),
            Act::Choose(10, i) => {
                self.class = i as usize % CLASSES.len();
                // What there is to type, as in conditional formatting.
                if !d.by_key {
                    d.focus = match CLASSES[self.class].1 {
                        Class::Any => 10,
                        Class::List => SOURCE,
                        _ => V1,
                    };
                }
            }
            Act::Choose(11, i) => self.op = i as usize % OPERATORS.len(),
            Act::Toggle(12) => self.blank = !self.blank,
            Act::Toggle(13) => self.arrow = !self.arrow,
            Act::Toggle(14) => self.input = !self.input,
            Act::Toggle(15) => self.error = !self.error,
            Act::Choose(16, i) => self.warning = i as usize % ALERTS.len(),
            Act::Toggle(21) => self.others = !self.others,
            Act::Button(20) => {
                let (sheet, r) = (self.sheet, self.range);
                let others = if self.others { self.rest() } else { vec![] };
                match app.edit(|e, w| e.validate_all(&mut w.workbook, sheet, r, &others, None)) {
                    Some(()) => d.close = true,
                    None => d.note = Some(conditional::note(app)),
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let at = (self.range.f0, self.range.c0);
        let class = CLASSES[self.class].1;
        let t = |id: u8| d.text(id).to_string();
        // What is not touched keeps its exact value, not the one shown.
        let kept = |id: u8| {
            let x = self.existing.as_ref().filter(|x| x.class == class)?;
            let same = self.shown.iter().any(|f| f.0 == id && f.1 == d.text(id)) && !d.text(id).trim().is_empty();
            same.then(|| if id == V2 { x.f2.clone() } else { x.f1.clone() })
        };
        let names = app.sheet_view().map(|v| v.workbook.names.clone());
        let name = |t: &str| names.as_ref().is_some_and(|n| n.iter().any(|x| x.name.to_lowercase() == t.to_lowercase()));
        let mut v = Validation { class, blank: self.blank, dropdown: self.arrow, warning: ALERTS[self.warning].1, ..Default::default() };
        match class {
            Class::Any => {}
            Class::List => v.f1 = kept(SOURCE).map_or_else(|| read_source(&t(SOURCE), &name, at), Ok)?,
            Class::Own => {
                if let Some(f) = kept(V1) {
                    v.f1 = f;
                } else {
                    let f = t(V1);
                    if f.trim().is_empty() {
                        return Err("Escribe la fórmula".into());
                    }
                    let f = to_english(&r1c1::reference(f.trim().trim_start_matches('='), at))?;
                    ::spreadsheet::eval::compile(&f).ok_or("Esa fórmula no se entiende")?;
                    v.f1 = f;
                }
            }
            _ => {
                v.operator = OPERATORS[self.op].1.into();
                v.f1 = kept(V1).map_or_else(|| read_limit(&t(V1), self.f1904, at), Ok)?;
                if self.op < 2 {
                    v.f2 = kept(V2).map_or_else(|| read_limit(&t(V2), self.f1904, at), Ok)?;
                }
            }
        }
        let short = |s: String| s.chars().take(255).collect::<String>();
        let input = (short(t(INPUT_TITLE)), short(t(INPUT_MSG)));
        let error = (short(t(TITLE_ERROR)), short(t(MSG_ERROR)));
        // What was typed is kept even if it is not to be shown.
        let some = |x: (String, String)| Some(x).filter(|x| !x.0.is_empty() || !x.1.is_empty());
        // Without a text there is nothing to show, unless the file said so.
        let was = self.existing.as_ref().is_some_and(|x| x.input.is_some());
        match some(input) {
            Some(x) if self.input => v.input = Some(x),
            None if self.input && was => v.input = Some(Default::default()),
            x => v.quiet[0] = x,
        }
        if self.error && class != Class::Any { v.error = Some(error) } else { v.quiet[1] = some(error) }
        let (sheet, r) = (self.sheet, self.range);
        let remove = class == Class::Any && v.input.is_none() && v.quiet[0].is_none();
        let others = if self.others { self.rest() } else { vec![] };
        // The same one in the same cells: whatever is not shown of it stays.
        if let Some(x) = &self.existing {
            let there = x.ranges.iter().fold(vec![r], |v, g| v.into_iter().flat_map(|p| subtract(p, *g)).collect()).is_empty();
            let operator = if v.operator.is_empty() { x.operator.clone() } else { v.operator.clone() };
            let f2 = if v.f2.is_empty() { x.f2.clone() } else { v.f2.clone() };
            if there && *x == (Validation { ranges: x.ranges.clone(), order: x.order, operator, f2, ..v.clone() }) {
                return Ok(());
            }
        }
        app.edit(|e, w| e.validate_all(&mut w.workbook, sheet, r, &others, (!remove).then_some(v))).ok_or_else(|| conditional::note(app))
    }
}

/// The first values of a list, in some short lines.
fn what_is_valid(list: &[String]) -> String {
    const WIDE: usize = 56;
    let mut lines = vec![crate::lang::tr("La lista de esta celda solo admite estos valores:").to_string(), String::new()];
    for (k, s) in list.iter().enumerate() {
        let short: String = if s.chars().count() > 40 { s.chars().take(39).chain(['…']).collect() } else { s.clone() };
        let short = short.replace(['\n', '\t'], " ");
        let full = lines.len() == 5;
        let Some(last) = lines.last_mut() else { break };
        if last.is_empty() {
            *last = short;
        } else if last.chars().count() + short.chars().count() + 2 <= WIDE {
            last.push_str("; ");
            last.push_str(&short);
        } else if !full {
            last.push(';');
            lines.push(short);
        } else {
            lines.push(trf!("y {} más", list.len() - k));
            break;
        }
    }
    lines.join("\n")
}

/// Warning after typing a value that is not allowed.
struct Message {
    title: String,
    text: String,
    warning: Warning,
}
impl Content for Message {
    fn title(&self) -> String {
        self.title.clone()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v: Vec<Vec<Control>> = self.text.lines().take(8).map(|l| vec![Control::Label(l.chars().take(70).collect())]).collect();
        if self.warning == Warning::Warn {
            v.push(vec![Control::Label("¿Quieres dejarlo así?".into())]);
        }
        v
    }
    fn button(&self) -> Option<&'static str> {
        Some(match self.warning {
            Warning::Stop => "Reintentar",
            Warning::Warn => "Sí",
            Warning::Inform => "Aceptar",
        })
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        match self.warning {
            // Typing stops and the cell stays as it was.
            Warning::Stop => {
                if let Some(p) = app.tabs.get_mut(app.current) {
                    p.cell = None;
                }
            }
            _ => {
                let Some(p) = app.tabs.get_mut(app.current) else { return };
                let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return };
                let before = v.names();
                if let Some((i, r)) = e.revert(&mut v.workbook) {
                    v.after_edit(&before);
                    v.go_to_sheet(i);
                    v.go_to_cell(r.f0, r.c0);
                }
            }
        }
    }
}

impl App {
    /// After typing into a cell: if its validation does not allow it, warns. False if typing must go on.
    pub(in super::super) fn validate_typed(&mut self, sheet: usize, f: u32, c: u32) -> bool {
        let Some(v) = self.sheet_view() else { return true };
        let Some(h) = v.workbook.sheets.get(sheet).cloned() else { return true };
        let Some(x) = h.validation(f, c) else { return true };
        let value = ::spreadsheet::eval::cell_value(&v.workbook, &h, f, c);
        // Without an error alert, Excel also lets anything be typed.
        if x.class == Class::Any || x.error.is_none() || x.matches(&v.workbook, &h, (f, c), &value) {
            return true;
        }
        let (title, text) = x.error.clone().unwrap_or_default();
        let title = if title.trim().is_empty() { "Valor no válido".to_string() } else { title };
        let text = match text.trim().is_empty().then(|| x.options(&v.workbook, &h, (f, c))) {
            None => text,
            Some(list) if list.is_empty() => "El valor no cumple la validación de esta celda.".to_string(),
            Some(list) => what_is_valid(&list),
        };
        let warning = x.warning;
        if warning == Warning::Stop {
            let Some(p) = self.tabs.get_mut(self.current) else { return true };
            let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return true };
            let before = v.names();
            e.revert(&mut v.workbook);
            v.after_edit(&before);
        }
        self.open_dialog(Box::new(Message { title, text, warning }), vec![], 0);
        warning != Warning::Stop
    }

    /// List arrow and input message of the active cell.
    pub(in super::super) fn paint_validation(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        if self.menu.is_some() || self.dialog.is_some() || self.filter.is_some() || self.prompt.is_some() {
            return;
        }
        let is_editing = self.tabs.get(self.current).is_some_and(|p| p.cell.is_some());
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        if h.validations.is_empty() && h.tables.is_empty() {
            return;
        }
        let Some((_, (f, c))) = v.selection() else { return };
        let x = h.validation(f, c);
        // The totals of a table have a list too, that of their functions.
        if x.is_none() && total_in(&h, f, c).is_none() {
            return;
        }
        let bbox = v.bbox(h.merged_at(f, c).unwrap_or(Range::single(f, c)));
        let body = v.cells_area();
        let outside = bbox[0] + bbox[2] < body[0] || bbox[1] + bbox[3] < body[1] || bbox[0] > body[0] + body[2] || bbox[1] > body[1] + body[3];
        if outside {
            return;
        }
        let (arrow, input) = x.map_or((true, None), |x| (x.class == Class::List && x.dropdown, x.input.clone()));
        if arrow && !is_editing {
            let s = bbox[3].clamp(14., 22.);
            let q = [bbox[0] + bbox[2] + 1., bbox[1] + bbox[3] - s, s, s];
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.field });
            o.extend(render::frame(q[0], q[1], q[2], q[3], 1., t.line));
            o.push(Command::Polygon { points: vec![(q[0] + s / 2. - 4., q[1] + s / 2. - 2.), (q[0] + s / 2. + 4., q[1] + s / 2. - 2.), (q[0] + s / 2., q[1] + s / 2. + 3.)], color: t.text });
            self.areas.push((q, Action::Dialog(Act::List)));
        }
        if let Some((title, msg)) = input.filter(|_| !is_editing) {
            let w = 240f32.min(aw - 20.);
            let mut lines = vec![];
            if !title.trim().is_empty() {
                lines.push((title, true));
            }
            lines.extend(self.lines(&msg, w - 20., SIZE, 8).into_iter().map(|l| (l, false)));
            if lines.is_empty() {
                return;
            }
            let hh = lines.len() as f32 * 18. + 12.;
            let x0 = (bbox[0] + 20.).min(aw - w - 4.).max(2.);
            let y0 = if bbox[1] + bbox[3] + 6. + hh < ah { bbox[1] + bbox[3] + 6. } else { (bbox[1] - hh - 6.).max(2.) };
            o.push(Command::Overlay { x: x0 + 2., y: y0 + 3., w, h: hh, color: 0, alpha: 0.15 });
            o.push(Command::Rect { x: x0, y: y0, w, h: hh, color: if self.dark { t.bar } else { 0xFFFFE1 } });
            o.extend(render::frame(x0, y0, w, hh, 1., t.line));
            for (i, (l, bold)) in lines.iter().enumerate() {
                let y = y0 + 15. + i as f32 * 18.;
                if *bold {
                    let c = self.fonts.find("Carlito", true, false);
                    let shape = self.fonts.shape_text(&c, l);
                    o.push(Command::Text { x: x0 + 10., y: y + 4., size: SIZE, color: t.text, shape, rotation: 0. });
                } else {
                    self.raw_clipped(o, l, x0 + 10., y, w - 16., SIZE, t.text);
                }
            }
        }
    }
    /// Opens the list of the active cell. More than [`MOST`] would not be read in a menu.
    pub(in super::super) fn drop_down_list(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let Some((_, (f, c))) = v.selection() else { return };
        let Some(x) = h.validation(f, c) else { return self.open_total_list() };
        let ops = x.options(&v.workbook, &h, (f, c));
        let bbox = v.bbox(h.merged_at(f, c).unwrap_or(Range::single(f, c)));
        if ops.is_empty() {
            return self.warn("La lista de esta celda está vacía");
        }
        if ops.len() > MOST {
            self.notify(trf!("La lista tiene {} valores y se ven los {} primeros: los demás se pueden escribir en la celda", ops.len(), MOST));
        }
        let v: Vec<bar::Choice> = ops.into_iter().take(MOST).enumerate().map(|(k, s)| op(s, "", Action::Dialog(Act::Value(k as u16)))).collect();
        self.open_menu(bbox[0], bbox[1] + bbox[3] + 1., v);
    }
    /// Writes the value `k` of its list into the active cell.
    pub(in super::super) fn choose_from_list(&mut self, k: u16) {
        let Some((sheet, _, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        if h.validation(f, c).is_none() && total_in(&h, f, c).is_some() {
            return self.choose_total(k as usize);
        }
        let list = h.validation(f, c).map(|x| x.options(&v.workbook, &h, (f, c))).filter(|o| !o.is_empty());
        // Without one, those of Alt+Down: what the column has.
        let list = list.unwrap_or_else(|| ::spreadsheet::autoinput::ColumnIndex::choices(&v.workbook, sheet, c, f).texts().map(String::from).collect());
        let Some(s) = list.into_iter().nth(k as usize) else { return };
        // As literal text: «1/2» from a list must not turn into a date.
        let s = if ::spreadsheet::input::typed(&s, 0., false).is_some() && s.parse::<f64>().is_err() && !s.contains(',') { format!("'{s}") } else { s };
        self.edit(|e, w| e.write(&mut w.workbook, sheet, vec![(f, c, s)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn choosing_the_list_goes_to_what_is_typed() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.paint();
        b.app.open_validation();
        b.paint();
        for (k, f) in [(3, SOURCE), (1, V1), (0, 10), (3, SOURCE)] {
            b.app.dialog_action(Act::Choose(10, k));
            b.paint();
            assert_eq!(b.app.dialog.as_ref().unwrap().focus, f);
        }
        b.key(Key::Char('m'), false);
        assert_eq!(b.app.dialog.as_ref().unwrap().fields[&SOURCE].text, "m");
    }
    /// What can be typed is said when something else is, unless whoever made the list said something.
    #[test]
    fn what_a_list_admits() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.paint();
        let put = |b: &mut crate::ui::tests::Bench, f1: String, said: &str| {
            let r = Range::single(0, 0);
            let v = Validation { ranges: vec![r], class: Class::List, f1, error: Some((String::new(), said.into())), ..Default::default() };
            b.app.edit(|e, w| e.validate(&mut w.workbook, 0, r, Some(v))).unwrap();
            b.app.edit(|e, w| e.write(&mut w.workbook, 0, vec![(0, 0, "other".into())]));
            b.app.validate_typed(0, 0, 0);
            let d = b.app.dialog.take().unwrap();
            let rows = d.content().rows(&d);
            rows.iter().flatten().filter_map(|c| match c { Control::Label(t) => Some(t.clone()), _ => None }).collect::<Vec<_>>()
        };
        assert_eq!(put(&mut b, "\"small,large\"".into(), "")[1..], ["small; large"]);
        assert_eq!(put(&mut b, "\"small,large\"".into(), "Look at the notice"), ["Look at the notice"]);
        let many: Vec<String> = (0..90).map(|k| format!("a value {k}")).collect();
        let v = put(&mut b, format!("\"{}\"", many.join(",")), "");
        assert!(v.len() == 6 && v.iter().all(|t| t.chars().count() < 60) && v[5].contains("72"), "{v:?}");
    }
    #[test]
    fn source_and_limits() {
        // A name that reads as a number that is not one is a name.
        assert_eq!((show("nan", Class::Own, false, (0, 0)).as_str(), show("inf", Class::Whole, false, (0, 0)).as_str()), ("=nan", "=inf"));
        let read_source = |s: &str| read_source(s, &|t| t == "Meses", (0, 0));
        assert_eq!(read_source("sí; no ;quizá").unwrap(), "\"sí,no,quizá\"");
        assert_eq!(show_source("\"sí,no,quizá\"", (0, 0)), "sí;no;quizá");
        assert_eq!(read_source("=$A$1:$A$3").unwrap(), "$A$1:$A$3");
        assert!(read_source(" ; ").is_err());
        // Without the = too, if it can be nothing else.
        for (typed, read) in [("$G$2:$G$5", "$G$2:$G$5"), ("a1:b3", "A1:B3"), ("'Mis datos'!A1:A3", "'Mis datos'!A1:A3"), ("Meses", "Meses"), ("12:30", "\"12:30\""), ("A1", "\"A1\""), ("a:b", "\"a:b\""), ("A1:A2;no", "\"A1:A2,no\"")] {
            assert_eq!(read_source(typed).unwrap(), read, "{typed}");
        }
        assert_eq!(read_limit("1,5", false, (0, 0)).unwrap(), "1.5");
        assert_eq!(read_limit("31/12/2025", false, (0, 0)).unwrap(), "46022");
        assert_eq!(show("46022", Class::Date, false, (0, 0)), "31/12/2025");
        assert_eq!(show("10", Class::Whole, false, (0, 0)), "10");
        assert_eq!(show("TODAY()", Class::Date, false, (0, 0)), "=HOY()");
        assert!(read_limit("hola", false, (0, 0)).is_err());
    }
}
