//! Standard filter: up to eight conditions on any of the columns, joined by AND and OR.
use super::*;
use ::spreadsheet::filter::{Comparison, Condition, Criterion};
use ::spreadsheet::filter_more::Destination;
use ::spreadsheet::standard_filter::{escape, Line, Whose, MAX_LINES};

/// What the condition lists offer, in order.
const CONDITIONS: [&str; 14] = [
    "es igual a",
    "no es igual a",
    "es mayor que",
    "es mayor o igual que",
    "es menor que",
    "es menor o igual que",
    "empieza por",
    "no empieza por",
    "termina en",
    "no termina en",
    "contiene",
    "no contiene",
    "está vacía",
    "no está vacía",
];
/// The first of the two that need no value.
const BLANK: usize = 12;
/// These take a number of items or a percent.
const BEST: [&str; 4] = ["los N mayores", "los N menores", "el N % mayor", "el N % menor"];

const COPY: u8 = 1;
const TO: u8 = 2;
const UNIQUE: u8 = 3;
const REMOVE: u8 = 20;
// The controls of each line, by its number.
const JOIN: u8 = 30;
const COLUMN: u8 = 40;
const OP: u8 = 50;
const VALUE: u8 = 60;

/// The opposite of [`escape`], if `s` has no wildcard of its own.
fn unescaped(s: &str) -> Option<String> {
    let mut o = String::new();
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match x {
            '~' => o.push(c.next()?),
            '*' | '?' => return None,
            x => o.push(x),
        }
    }
    Some(o)
}

/// The entry of [`CONDITIONS`] and the value as typed, for a condition of the file.
fn read(k: &Condition) -> (usize, String) {
    let v = k.value.as_str();
    let same = k.op == Comparison::Equals;
    if v.trim().is_empty() && matches!(k.op, Comparison::Equals | Comparison::NotEquals) {
        return (BLANK + !same as usize, String::new());
    }
    let simple = |op: usize| (op, unescaped(v).unwrap_or_else(|| v.to_string()));
    match k.op {
        Comparison::Equals | Comparison::NotEquals => {
            let base = if same { 0 } else { 1 };
            let inside = v.strip_prefix('*').and_then(|r| r.strip_suffix('*')).filter(|r| !r.ends_with('~')).and_then(unescaped);
            if let Some(r) = inside {
                return (if same { 10 } else { 11 }, r);
            }
            if let Some(r) = v.strip_suffix('*').filter(|r| !r.ends_with('~')).and_then(unescaped) {
                return (if same { 6 } else { 7 }, r);
            }
            if let Some(r) = v.strip_prefix('*').and_then(unescaped) {
                return (if same { 8 } else { 9 }, r);
            }
            // A pattern of its own (`a?c`) stays as it is.
            (base, v.to_string())
        }
        Comparison::Greater => simple(2),
        Comparison::GreaterOrEqual => simple(3),
        Comparison::LessThan => simple(4),
        Comparison::LessOrEqual => simple(5),
    }
}

/// The condition for an entry of [`CONDITIONS`] and what the user typed.
fn condition(op: usize, text: &str) -> Condition {
    let t = text.trim();
    // Numbers are written as the file has them, with a point.
    let number = || ::spreadsheet::input::number(t, 0., false).map(|n| n.0.to_string());
    let (op, value) = match op {
        0 => (Comparison::Equals, number().unwrap_or_else(|| t.to_string())),
        1 => (Comparison::NotEquals, number().unwrap_or_else(|| t.to_string())),
        2 => (Comparison::Greater, number().unwrap_or_else(|| t.to_string())),
        3 => (Comparison::GreaterOrEqual, number().unwrap_or_else(|| t.to_string())),
        4 => (Comparison::LessThan, number().unwrap_or_else(|| t.to_string())),
        5 => (Comparison::LessOrEqual, number().unwrap_or_else(|| t.to_string())),
        6 => (Comparison::Equals, format!("{}*", escape(t))),
        7 => (Comparison::NotEquals, format!("{}*", escape(t))),
        8 => (Comparison::Equals, format!("*{}", escape(t))),
        9 => (Comparison::NotEquals, format!("*{}", escape(t))),
        10 => (Comparison::Equals, format!("*{}*", escape(t))),
        BLANK => (Comparison::Equals, String::new()),
        // As Excel writes it.
        13 => (Comparison::NotEquals, " ".into()),
        _ => (Comparison::NotEquals, format!("*{}*", escape(t))),
    };
    Condition { op, value }
}

/// A line of the dialog; what is typed is in its field.
#[derive(Clone, Copy, Default)]
struct Row {
    or: bool,
    /// 0 is none.
    col: usize,
    op: usize,
}
struct Standard {
    sheet: usize,
    whose: Whose,
    /// The columns of the filter and their titles.
    columns: Vec<(u32, String)>,
    lines: [Row; MAX_LINES],
    /// Columns with a filter that is not a condition: they keep it.
    kept: Vec<u32>,
    /// What there is does not fit here.
    too_much: bool,
    copy: bool,
    unique: bool,
    /// The line offered for the column of the cursor, as it was: until something is said in it, it is not a condition.
    offered: Option<(usize, usize)>,
}
impl Standard {
    /// Rows of the dialog: the ones in use and another.
    fn shown(&self) -> usize {
        (self.lines.iter().rposition(|x| x.col > 0).map_or(0, |k| k + 1) + 1).clamp(3, MAX_LINES)
    }
    fn read_lines(&self, d: &Dialog) -> Result<Vec<Line>, String> {
        let mut v = vec![];
        for (k, x) in self.lines.iter().enumerate() {
            let Some((col, _)) = x.col.checked_sub(1).and_then(|c| self.columns.get(c)) else { continue };
            let t = d.text(VALUE + k as u8).trim();
            if t.is_empty() && x.op == 0 && self.offered == Some((k, x.col)) {
                continue;
            }
            let what = if let Some(k) = x.op.checked_sub(CONDITIONS.len()) {
                let n = ::spreadsheet::input::number(t, 0., false).map(|x| x.0).filter(|n| n.fract() == 0.).ok_or("Escribe cuántos, con un número entero")?;
                Criterion::Top { top: k % 2 == 0, percent: k >= 2, n }
            } else {
                Criterion::Conditions { y: false, list: vec![condition(x.op, t)] }
            };
            v.push(Line { or: x.or && !v.is_empty(), col: *col, what });
        }
        Ok(v)
    }
}
impl Content for Standard {
    fn title(&self) -> String {
        "Filtro estándar".into()
    }
    fn width(&self) -> f32 {
        720.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            TO => Points::Cell,
            _ => Points::No,
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let ops: Vec<String> = CONDITIONS.iter().chain(&BEST).map(|s| tr(s)).collect();
        let mut names = vec![tr("(ninguna)")];
        names.extend(self.columns.iter().map(|c| crate::lang::own(&c.1)));
        let mut v: Vec<Vec<Control>> = vec![];
        for (k, x) in self.lines.iter().enumerate().take(self.shown()) {
            let id = k as u8;
            let first = if k == 0 { Control::Label("Mostrar si".into()) } else { Control::Dropdown { id: JOIN + id, width: 106., options: vec![tr("y además"), tr("o bien")], selected: x.or as usize } };
            let mut r = vec![Control::Column(114., vec![vec![first]]), Control::Dropdown { id: COLUMN + id, width: 180., options: names.clone(), selected: x.col }];
            if x.col > 0 {
                r.push(Control::Dropdown { id: OP + id, width: 180., options: ops.clone(), selected: x.op });
                if !(BLANK..CONDITIONS.len()).contains(&x.op) {
                    r.push(Control::TextField { id: VALUE + id, width: 180. });
                }
            }
            v.push(r);
        }
        if self.lines.iter().skip(1).any(|x| x.col > 0 && x.or) {
            v.push(vec![Control::Muted("«Y además» va antes que «o bien»: «A y además B, o bien C» muestra lo que cumple A y B, y lo que cumple C.".into())]);
        }
        v.push(vec![Control::Muted("En los textos, * es cualquier texto y ? cualquier letra con «es igual a» y «no es igual a».".into())]);
        if self.too_much {
            v.push(vec![Control::Muted("El filtro que hay no cabe aquí: al aceptar se cambia por este.".into())]);
        } else if !self.kept.is_empty() && !self.copy {
            let names: Vec<&str> = self.columns.iter().filter(|c| self.kept.contains(&c.0)).map(|c| c.1.as_str()).collect();
            v.push(vec![Control::Text(trf!("Sigue también lo elegido en los botones de: {}.", names.join(", ")))]);
        }
        v.push(vec![Control::Checkbox { id: COPY, text: "Copiar el resultado a otro sitio".into(), on: self.copy }]);
        if self.copy {
            v.push(vec![Control::Label("Primera celda de la copia".into()), Control::TextField { id: TO, width: 180. }, Control::Checkbox { id: UNIQUE, text: "Quitar las filas repetidas".into(), on: self.unique }]);
        }
        if !matches!(self.whose, Whose::New(_)) {
            v.push(vec![Control::Button { id: REMOVE, text: "Quitar todas las condiciones".into() }]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let line = |id: u8, base: u8| id.checked_sub(base).map(usize::from).filter(|k| *k < MAX_LINES);
        match a {
            Act::Choose(id, i) => {
                let i = i as usize;
                if let Some(k) = line(id, JOIN) {
                    self.lines[k].or = i == 1;
                } else if let Some(k) = line(id, COLUMN) {
                    self.lines[k].col = i.min(self.columns.len());
                } else if let Some(k) = line(id, OP) {
                    self.lines[k].op = i.min(CONDITIONS.len() + BEST.len() - 1);
                }
            }
            Act::Toggle(COPY) => self.copy = !self.copy,
            Act::Toggle(UNIQUE) => self.unique = !self.unique,
            Act::Button(REMOVE) => {
                let (sheet, whose) = (self.sheet, self.whose);
                match app.dialog_edit(|e, v| e.standard_filter(&mut v.workbook, sheet, whose, &[], &[], Destination::InPlace, false)) {
                    Ok(_) => d.close = true,
                    Err(e) => d.note = Some(e),
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let lines = self.read_lines(d)?;
        let (sheet, whose) = (self.sheet, self.whose);
        if lines.is_empty() && (self.copy || matches!(whose, Whose::New(_))) {
            return Err("Elige al menos una columna y su condición".into());
        }
        let to = match self.copy {
            true => {
                let (j, r) = form::range(app, d.text(TO).trim())?;
                Destination::Copy(j, r.f0, r.c0)
            }
            false => Destination::InPlace,
        };
        let (kept, unique, copy) = (if self.copy { vec![] } else { self.kept.clone() }, self.unique, self.copy);
        let cells = app.sheet_view().and_then(|v| v.sheet()).map_or(0, |h| h.num_cells() as u64);
        app.dialog_apart(cells, move |e, l| e.standard_filter(l, sheet, whose, &lines, &kept, to, unique), move |app, n| Self::filtered(app, sheet, whose, copy, n)).map(drop)
    }
}
impl Standard {
    /// Tells how many rows are left.
    fn filtered(app: &mut App, sheet: usize, whose: Whose, copy: bool, n: usize) {
        let excel = app.tabs.get(app.current).is_some_and(|p| p.path.extension().is_some_and(|x| ["xlsx", "xlsm", "xltx"].iter().any(|e| x.eq_ignore_ascii_case(e))));
        let any = app.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| {
            let g = match whose {
                Whose::Table(k) => h.tables.get(k).and_then(|t| t.filter.as_ref()),
                _ => h.filter.as_ref(),
            };
            g.is_some_and(|g| !g.any.is_empty())
        });
        let mut said = if n == 1 { crate::lang::tr("1 fila cumple las condiciones").to_string() } else { trf!("{} filas cumplen las condiciones", n) };
        if excel && any && !copy {
            said = format!("{said}. {}", crate::lang::tr("Excel verá estas filas, pero no las condiciones: no sabe unir así varias columnas"));
        }
        if let (Whose::New(r), false) = (whose, copy) {
            app.grow_titles(sheet, r);
        }
        app.notify(said);
    }
}

impl App {
    /// Opens the standard filter on column `col` (with its table, as `calc_tables::tag`), or on the
    /// one of the cursor with `u32::MAX`.
    pub(in super::super) fn open_standard_filter(&mut self, col: u32) {
        self.open_standard_filter_with(col, None);
    }
    /// The same with the condition of that column already chosen.
    pub(in super::super) fn open_standard_filter_with(&mut self, col: u32, asked: Option<usize>) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let l = &v.workbook;
        let (table, col) = match col {
            u32::MAX => (l.table_at(sheet, f, c).map(|t| t.0), c),
            _ => super::super::calc_tables::tagged(col).map_or((None, col), |(k, c)| (Some(k), c)),
        };
        let filter = match table {
            Some(k) => h.tables.get(k).and_then(|t| t.filter.as_ref()),
            None => h.filter.as_ref(),
        };
        let (whose, range) = match (table, filter) {
            (Some(k), Some(g)) => (Whose::Table(k), g.range),
            (Some(_), None) => return self.notify("La tabla no tiene botones de filtro"),
            (None, Some(g)) => (Whose::Sheet, g.range),
            (None, None) => {
                let z = if (r.f0, r.c0) == (r.f1, r.c1) { super::super::sheet::whole_block(&h, f, c) } else { r };
                (Whose::New(z), z)
            }
        };
        if range.f1 <= range.f0 {
            self.notify("El filtro necesita una fila de títulos y datos debajo");
            return;
        }
        let columns: Vec<(u32, String)> = (range.c0..=range.c1.min(range.c0 + 255))
            .map(|k| {
                let t = l.visible(&h, range.f0, k);
                (k, if t.trim().is_empty() { trf!("Columna {}", ::spreadsheet::letters(k)) } else { t })
            })
            .collect();
        let place = |c: u32| columns.iter().position(|x| x.0 == c).map_or(0, |k| k + 1);
        let now = filter.map(|g| l.filter_lines(&h, g));
        let too_much = matches!(now, Some(None));
        let (now, kept) = now.flatten().unwrap_or_default();
        let mut lines = [Row::default(); MAX_LINES];
        let mut fields = vec![(TO, String::new())];
        for (k, x) in now.iter().enumerate().take(MAX_LINES) {
            let (op, text) = match &x.what {
                Criterion::Top { top, percent, n } => (CONDITIONS.len() + (!top) as usize + 2 * *percent as usize, n.to_string()),
                Criterion::Conditions { list, .. } if !list.is_empty() => read(&list[0]),
                _ => continue,
            };
            lines[k] = Row { or: x.or, col: place(x.col), op };
            fields.push((VALUE + k as u8, text));
        }
        // The one asked for is ready to be typed in.
        let line = now.iter().position(|x| x.col == col).unwrap_or(now.len().min(MAX_LINES - 1));
        let mut offered = None;
        if line >= now.len() {
            lines[line].col = place(col).max(1);
            offered = Some((line, lines[line].col));
        }
        if let Some(k) = asked.filter(|k| *k < CONDITIONS.len() + BEST.len()) {
            lines[line].op = k;
        }
        fields.extend((now.len()..MAX_LINES).map(|k| (VALUE + k as u8, String::new())));
        let e = Standard { sheet, whose, columns, lines, kept, too_much, copy: false, unique: false, offered };
        self.open_dialog(Box::new(e), fields, VALUE + line as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_round_trip() {
        for (op, t, value) in [(0, "1,5", "1.5"), (6, "a*b", "a~*b*"), (10, "rojo", "*rojo*"), (9, "és", "*és"), (11, "x", "*x*"), (0, "a?c", "a?c"), (3, "10", "10"), (12, "", ""), (13, "", " ")] {
            let k = condition(op, t);
            assert_eq!(k.value, value, "{op} {t}");
            let back = if op == 0 && t.contains('?') { (0, "a?c".to_string()) } else { (op, if op == 0 { value.into() } else { t.into() }) };
            assert_eq!(read(&k), back, "{op} {t}");
        }
        assert_eq!(escape("~a*"), "~~a~*");
        assert_eq!(unescaped("~~a~*").as_deref(), Some("~a*"));
        assert_eq!(unescaped("a*"), None);
    }
}
