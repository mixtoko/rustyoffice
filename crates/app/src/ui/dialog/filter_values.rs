//! Standard filter: one or two conditions on a column, or its largest or smallest values.
use super::*;
use ::spreadsheet::filter::{Comparison, Condition, Criterion};
use ::spreadsheet::Range;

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
/// Only for the first condition: they take a number of items or a percent.
const BEST: [&str; 4] = ["los N mayores", "los N menores", "el N % mayor", "el N % menor"];

const COLUMN: u8 = 1;
const OP1: u8 = 2;
const V1: u8 = 3;
const UNION: u8 = 4;
const OP2: u8 = 5;
const V2: u8 = 6;
const REMOVE: u8 = 20;

/// `*`, `?` and `~` typed by the user are themselves, not wildcards.
fn escape(s: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if matches!(c, '*' | '?' | '~') {
            o.push('~');
        }
        o.push(c);
        o
    })
}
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

struct Standard {
    sheet: usize,
    /// The columns of the filter and their titles.
    columns: Vec<(u32, String)>,
    col: usize,
    /// The range that gets a filter, when it has none yet.
    new: Option<Range>,
    op1: usize,
    y: bool,
    /// 0 is none.
    op2: usize,
}
impl Standard {
    fn criterion(&self, d: &Dialog) -> Result<Criterion, String> {
        let (v1, v2) = (d.text(V1).trim().to_string(), d.text(V2).trim().to_string());
        if self.op1 >= CONDITIONS.len() {
            let k = self.op1 - CONDITIONS.len();
            let n = ::spreadsheet::input::number(&v1, 0., false).map(|x| x.0).filter(|n| n.fract() == 0.).ok_or("Escribe cuántos, con un número entero")?;
            return Ok(Criterion::Top { top: k % 2 == 0, percent: k >= 2, n });
        }
        let mut list = vec![condition(self.op1, &v1)];
        if self.op2 > 0 {
            list.push(condition(self.op2 - 1, &v2));
        }
        Ok(Criterion::Conditions { y: self.y, list })
    }
    /// Takes what the column has now; returns the two values to type.
    fn set(&mut self, app: &mut App) -> (String, String) {
        let (mut op1, mut op2, mut y, mut v1, mut v2) = (0, 0, true, String::new(), String::new());
        let col = self.columns.get(self.col).map(|c| c.0);
        let k = app.sheet_view().and_then(|v| v.sheet()).and_then(|h| h.filter.as_ref().and_then(|g| col.and_then(|c| g.criteria.get(&c).cloned())));
        match k {
            Some(Criterion::Conditions { y: yy, list }) if !list.is_empty() => {
                (op1, v1) = read(&list[0]);
                if let Some(k) = list.get(1) {
                    let (o, v) = read(k);
                    (op2, v2) = (o + 1, v);
                }
                y = yy;
            }
            Some(Criterion::Top { top, percent, n }) => {
                op1 = CONDITIONS.len() + (!top) as usize + 2 * percent as usize;
                v1 = n.to_string();
            }
            _ => {}
        }
        (self.op1, self.op2, self.y) = (op1, op2, y);
        (v1, v2)
    }
}
impl Content for Standard {
    fn title(&self) -> String {
        "Filtro estándar".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let mut ops1: Vec<String> = CONDITIONS.iter().map(|s| tr(s)).collect();
        ops1.extend(BEST.iter().map(|s| tr(s)));
        let mut ops2 = vec![tr("(ninguna)")];
        ops2.extend(CONDITIONS.iter().map(|s| tr(s)));
        let dropdown = |id, width, options, selected| Control::Dropdown { id, width, options, selected };
        let best = self.op1 >= CONDITIONS.len();
        let mut v = vec![
            vec![Control::Label("Columna".into()), dropdown(COLUMN, 300., self.columns.iter().map(|c| c.1.clone()).collect(), self.col)],
            vec![dropdown(OP1, 220., ops1, self.op1)],
        ];
        if !(BLANK..CONDITIONS.len()).contains(&self.op1) {
            v[1].push(Control::TextField { id: V1, width: 280. });
        }
        if !best {
            v.push(vec![dropdown(UNION, 220., vec![tr("y además"), tr("o bien")], (!self.y) as usize)]);
            v.push(vec![dropdown(OP2, 220., ops2, self.op2)]);
            if self.op2 <= BLANK {
                v[3].push(Control::TextField { id: V2, width: 280. });
            }
        }
        v.push(vec![Control::Muted("En los textos, * es cualquier texto y ? cualquier letra con «es igual a» y «no es igual a».".into())]);
        v.push(vec![Control::Button { id: REMOVE, text: "Quitar el filtro de esta columna".into() }]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(COLUMN, i) if (i as usize) < self.columns.len() => {
                self.col = i as usize;
                let (v1, v2) = self.set(app);
                d.set(V1, &v1);
                d.set(V2, &v2);
            }
            Act::Choose(OP1, i) => self.op1 = (i as usize).min(CONDITIONS.len() + BEST.len() - 1),
            Act::Choose(UNION, i) => self.y = i == 0,
            Act::Choose(OP2, i) => self.op2 = (i as usize).min(CONDITIONS.len()),
            Act::Button(REMOVE) => {
                let (sheet, col) = (self.sheet, self.columns[self.col].0);
                if self.new.is_none() && app.edit(|e, v| e.filter_by(&mut v.workbook, sheet, col, None, None)).is_none() {
                    d.note = Some(conditional::note(app));
                    return;
                }
                d.close = true;
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let k = self.criterion(d)?;
        let (sheet, col, new) = (self.sheet, self.columns[self.col].0, self.new);
        app.edit(|e, v| e.filter_by(&mut v.workbook, sheet, col, Some(k), new)).ok_or_else(|| conditional::note(app))?;
        Ok(())
    }
}

impl App {
    /// Opens the standard filter on column `col`, or on the cursor's with `u16::MAX`.
    pub(in super::super) fn open_standard_filter(&mut self, col: u16) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let (range, new) = match &h.filter {
            Some(g) => (g.range, None),
            None => {
                let z = if (r.f0, r.c0) == (r.f1, r.c1) { super::super::sheet::whole_block(&h, f, c) } else { r };
                (z, Some(z))
            }
        };
        if range.f1 <= range.f0 {
            self.notify("El filtro necesita una fila de títulos y datos debajo");
            return;
        }
        let l = &v.workbook;
        let columns: Vec<(u32, String)> = (range.c0..=range.c1.min(range.c0 + 255))
            .map(|k| {
                let t = l.visible(&h, range.f0, k);
                (k, if t.trim().is_empty() { trf!("Columna {}", ::spreadsheet::letters(k)) } else { t })
            })
            .collect();
        let col = if col == u16::MAX { c } else { col as u32 };
        let i = columns.iter().position(|x| x.0 == col).unwrap_or(0);
        let mut e = Standard { sheet, columns, col: i, new, op1: 0, y: true, op2: 0 };
        let (v1, v2) = e.set(self);
        self.open_dialog(Box::new(e), vec![(V1, v1), (V2, v2)], V1);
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
