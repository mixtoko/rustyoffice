//! Function Wizard (Ctrl+F2 and the fx button of the formula bar): pick a function by
//! category or search, fill in its arguments and see each one's value and the result live.
//! Names and separators follow the engine locale; arguments and help, the interface language.
use super::*;
use ::spreadsheet::catalog::Function;
use ::spreadsheet::{r1c1, wizard};
use std::cell::RefCell;
use std::sync::Mutex;

const SEARCH: u8 = 1;
const CATEGORY: u8 = 2;
const LIST: u8 = 3;
/// Argument fields are `ARG + i`.
const ARG: u8 = 10;
/// Argument rows shown at a time; the window follows the focus.
const ROWS: usize = 6;
/// Most arguments the wizard handles (Excel allows 255; nobody types that many here).
const MAX_ARGS: usize = 60;
const LIST_ROWS: usize = 13;

/// Categories of the catalogue with their name; first «all» and «recently used».
const CATEGORIES: &[(char, &str)] = &[
    ('M', "Matemáticas y trigonometría"),
    ('E', "Estadística"),
    ('B', "Búsqueda y referencia"),
    ('T', "Texto"),
    ('F', "Fecha y hora"),
    ('L', "Lógicas"),
    ('I', "Información"),
    ('$', "Financieras"),
    ('D', "Base de datos"),
    ('G', "Ingeniería"),
];
const ALL: usize = 0;
const RECENT: usize = 1;

/// Functions accepted with the wizard in this session, newest first (English names).
static RECENTLY_USED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
const MAX_RECENT: usize = 10;

fn recent() -> Vec<&'static str> {
    RECENTLY_USED.lock().map(|v| v.clone()).unwrap_or_default()
}
fn remember(f: &'static Function) {
    if let Ok(mut v) = RECENTLY_USED.lock() {
        v.retain(|x| *x != f.english);
        v.insert(0, f.english);
        v.truncate(MAX_RECENT);
    }
}

/// Where the result goes on accepting.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    /// Written into the active cell as `=CALL`.
    Cell,
    /// Replaces that byte range of the text being typed in the cell; `equals` puts `=` in front.
    Edit { from: usize, to: usize, equals: bool },
}

pub(in super::super) struct FunctionWizard {
    sheet: usize,
    cell: (u32, u32),
    /// The workbook as it was on opening, to compute without touching it (cheap: shared parts).
    book: ::spreadsheet::Workbook,
    category: usize,
    chosen: Option<&'static Function>,
    target: Target,
    /// Computed texts by formula, so that each frame does not compute again.
    cache: RefCell<Vec<(String, Result<String, String>)>>,
}

impl FunctionWizard {
    fn functions(&self, d: &Dialog) -> Vec<&'static Function> {
        let search = d.text(SEARCH);
        match self.category {
            RECENT if search.trim().is_empty() => recent().into_iter().filter_map(::spreadsheet::catalog::by_en_name).collect(),
            RECENT | ALL => wizard::list(None, search, crate::lang::engine_language()),
            k => wizard::list(CATEGORIES.get(k - 2).map(|c| c.0), search, crate::lang::engine_language()),
        }
    }
    /// The chosen function if the list shows it, otherwise the first of the list.
    fn current(&self, v: &[&'static Function]) -> Option<&'static Function> {
        self.chosen.filter(|c| v.iter().any(|f| f.english == c.english)).or_else(|| v.first().copied())
    }
    fn args(&self, d: &Dialog, f: &Function) -> Vec<String> {
        let filled = (0..MAX_ARGS).rev().find(|i| !d.text(ARG + *i as u8).trim().is_empty()).map_or(0, |i| i + 1);
        let n = wizard::slots(f, filled, MAX_ARGS).max(filled);
        (0..n).map(|i| r1c1::reference(d.text(ARG + i as u8), self.cell)).collect()
    }
    fn compute(&self, formula: &str) -> Result<String, String> {
        let mut c = self.cache.borrow_mut();
        if let Some(x) = c.iter().find(|x| x.0 == formula) {
            return x.1.clone();
        }
        let r = wizard::evaluate(&self.book, self.sheet, self.cell, formula);
        if c.len() >= 64 {
            c.clear();
        }
        c.push((formula.to_string(), r.clone()));
        r
    }
}

/// Splits a help text into lines of about `n` characters.
fn wrap(s: &str, n: usize, max: usize) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > n {
            v.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    if v.len() > max {
        v.truncate(max);
        if let Some(l) = v.last_mut() {
            l.push('…');
        }
    }
    v
}

impl Content for FunctionWizard {
    fn title(&self) -> String {
        "Asistente de funciones".into()
    }
    fn width(&self) -> f32 {
        780.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn points(&self, id: u8) -> Points {
        match id {
            ARG..70 => Points::Argument,
            _ => Points::No,
        }
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let v = self.functions(d);
        let f = self.current(&v);
        let mut cats = vec!["Todas".to_string(), "Usadas recientemente".to_string()];
        cats.extend(CATEGORIES.iter().map(|c| c.1.to_string()));
        let mut rows = vec![vec![
            Control::Label("Buscar".into()),
            Control::TextField { id: SEARCH, width: 214. },
            Control::Label("Categoría".into()),
            Control::Dropdown { id: CATEGORY, width: 250., options: cats, selected: self.category },
        ]];
        let names: Vec<String> = v.iter().map(|f| f.name().to_string()).collect();
        let chosen = f.and_then(|f| v.iter().position(|x| x.english == f.english)).unwrap_or(0);
        let left = vec![if names.is_empty() {
            vec![Control::Muted("Ninguna función coincide".into())]
        } else {
            vec![Control::List { id: LIST, width: 230., rows: LIST_ROWS, options: names, selected: chosen }]
        }];
        let mut right: Vec<Vec<Control>> = vec![];
        let mut bottom: Vec<Vec<Control>> = vec![];
        if let Some(f) = f {
            let language = crate::lang::engine_language();
            let args = self.args(d, f);
            let syntax: Vec<String> = (0..wizard::slots(f, args.len(), MAX_ARGS).max(f.arguments().len().min(2))).map(|i| wizard::arg_label(f, i, language)).collect();
            let sep = format!("{} ", ::ooxml::regional::current().separator);
            let mut s = format!("{}({})", f.name(), syntax.join(&sep));
            if s.chars().count() > 70 {
                s = s.chars().take(69).collect::<String>() + "…";
            }
            right.push(vec![Control::Muted(s)]);
            for l in wrap(f.help_in(language), 72, 3) {
                right.push(vec![Control::Muted(l)]);
            }
            // The window of argument rows follows the focus, with the next one always visible.
            let focus = d.focus.checked_sub(ARG).map(|i| i as usize).filter(|i| *i < MAX_ARGS);
            let start = focus.map_or(0, |i| (i + 2).saturating_sub(ROWS)).min(args.len().saturating_sub(ROWS));
            for i in start..args.len().min(start + ROWS) {
                let a = &args[i];
                let value = if a.trim().is_empty() {
                    String::new()
                } else {
                    match self.compute(a) {
                        Ok(x) => format!("= {x}"),
                        Err(_) => "?".into(),
                    }
                };
                let label = wizard::arg_label(f, i, language);
                right.push(vec![Control::Column(150., vec![vec![Control::Muted(label)]]), Control::TextField { id: ARG + i as u8, width: 200. }, Control::Muted(value)]);
            }
            for _ in args.len().min(ROWS)..ROWS {
                right.push(vec![Control::Muted(String::new())]);
            }
            let call = wizard::build_call(f, &args);
            let result = match self.compute(&call) {
                Ok(x) => trf!("Resultado: {}", x),
                Err(_) => "Resultado: no se puede calcular todavía".into(),
            };
            bottom.push(vec![Control::Muted(format!("={call}"))]);
            bottom.push(vec![Control::Label(result)]);
        }
        rows.push(vec![Control::Column(242., left), Control::Column(500., right)]);
        rows.extend(bottom);
        rows
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(CATEGORY, i) => {
                self.category = i as usize;
            }
            Act::Choose(LIST, k) => {
                let v = self.functions(d);
                let Some(f) = v.get(k as usize).copied() else { return };
                if self.chosen.map(|c| c.english) != Some(f.english) {
                    self.chosen = Some(f);
                    for i in 0..MAX_ARGS {
                        d.fields.remove(&(ARG + i as u8));
                    }
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = self.functions(d);
        let f = self.current(&v).ok_or("Elige una función")?;
        let args = self.args(d, f);
        // Enter on the search or the list goes to the arguments first when there are some to fill.
        if d.focus < ARG && f.min > 0 && args.iter().all(|a| a.trim().is_empty()) {
            self.chosen = Some(f);
            d.focus = ARG;
            return Err("Escribe los argumentos y pulsa Intro".into());
        }
        let call = wizard::build_call(f, &args);
        remember(f);
        match self.target {
            Target::Edit { from, to, equals } if app.is_editing() => {
                let c = app.tabs.get_mut(app.current).and_then(|p| p.cell.as_mut()).ok_or("")?;
                let (from, to) = (from.min(c.field.text.len()), to.min(c.field.text.len()));
                if !c.field.text.is_char_boundary(from) || !c.field.text.is_char_boundary(to) {
                    return Err("El texto de la celda ha cambiado".into());
                }
                // Its arguments are here as `A1`.
                let call = r1c1::shown(format!("={call}"), c.pos);
                let s = if equals { call } else { call[1..].to_string() };
                c.field.text.replace_range(from..to, &s);
                c.field.set(from + s.len(), false);
                c.arrowhead = None;
                Ok(())
            }
            _ => {
                let (sheet, (r, col)) = (self.sheet, self.cell);
                let text = format!("={call}");
                app.edit(|e, v| e.write(&mut v.workbook, sheet, vec![(r, col, text)])).ok_or_else(|| conditional::note(app))?;
                Ok(())
            }
        }
    }
}

impl App {
    /// The wizard with the functions of a kind, by its place in the list of the dialog.
    pub(in super::super) fn open_functions_of(&mut self, kind: usize) {
        self.open_function_wizard();
        if self.dialog.is_some() {
            self.dialog_action(Act::Choose(CATEGORY, kind as u16));
        }
    }
    /// Opens the wizard on the active cell: with the function of the cell (or of what is
    /// being typed) when it is a single call, its arguments already filled in.
    pub(in super::super) fn open_function_wizard(&mut self) {
        if !self.can_edit() {
            return;
        }
        let editing = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).map(|c| (c.field.text.clone(), c.field.range(), c.sheet, c.pos));
        let Some((sheet, _, cell)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let (sheet, cell) = editing.as_ref().map_or((sheet, cell), |e| (e.2, e.3));
        if editing.is_none() && !v.workbook.is_open(&h, cell.0, cell.1) {
            return self.warn("La hoja está protegida: esta celda no se puede cambiar");
        }
        let book = v.workbook.clone();
        let (text, target) = match &editing {
            Some((t, (a, b), ..)) if t.starts_with('=') => {
                if wizard::split_call(t).is_some() {
                    (t.clone(), Target::Edit { from: 1, to: t.len(), equals: false })
                } else {
                    (String::new(), Target::Edit { from: *a, to: *b, equals: false })
                }
            }
            Some((t, ..)) => (String::new(), Target::Edit { from: 0, to: t.len(), equals: true }),
            None => (book.edit_text(&h, cell.0, cell.1), Target::Cell),
        };
        let text = r1c1::typed(&text, cell);
        let found = wizard::split_call(&text);
        let mut fields = vec![(SEARCH, String::new())];
        let (chosen, category) = match &found {
            Some((f, args)) => {
                fields.extend(args.iter().take(MAX_ARGS).enumerate().map(|(i, a)| (ARG + i as u8, if r1c1::on() { r1c1::from_a1(a, cell) } else { a.clone() })));
                (Some(*f), ALL)
            }
            None => (None, if recent().is_empty() { ALL } else { RECENT }),
        };
        let focus = if found.is_some() { ARG } else { SEARCH };
        let w = FunctionWizard { sheet, cell, book, category, chosen, target, cache: RefCell::new(vec![]) };
        let Some(p) = self.tabs.get(self.current) else { return };
        self.menu = None;
        self.dialog = Some(Dialog::new(p.id, Box::new(w), fields, focus));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_help() {
        assert_eq!(wrap("uno dos tres", 7, 3), vec!["uno dos", "tres"]);
        assert_eq!(wrap("a b c d", 1, 2), vec!["a", "b…"]);
    }
}
