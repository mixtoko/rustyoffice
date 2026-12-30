//! Conditional formatting: the sheet's list of rules and the editor for each one.
use super::*;
use ::spreadsheet::functions::{to_spanish, to_english};
use ::spreadsheet::rules::{has_value, AxisPlace, Bar, Definition, Format as RuleFormat, Limit, NewRule, RuleSource, ICONS};
use ::spreadsheet::{r1c1, Range};

const KINDS: [&str; 11] = [
    "Valor de la celda",
    "Texto",
    "Fechas",
    "Duplicados o únicos",
    "Superiores o inferiores",
    "Comparado con la media",
    "Vacías o con errores",
    "Fórmula",
    "Escala de colores",
    "Barra de datos",
    "Conjunto de iconos",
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
const TEXTS: [(&str, &str); 4] = [("contiene", "containsText"), ("no contiene", "notContainsText"), ("empieza por", "beginsWith"), ("termina en", "endsWith")];
const PERIODS: [(&str, &str); 10] = [
    ("hoy", "today"),
    ("ayer", "yesterday"),
    ("mañana", "tomorrow"),
    ("últimos 7 días", "last7Days"),
    ("esta semana", "thisWeek"),
    ("la semana pasada", "lastWeek"),
    ("la semana que viene", "nextWeek"),
    ("este mes", "thisMonth"),
    ("el mes pasado", "lastMonth"),
    ("el mes que viene", "nextMonth"),
];
const DUPLICATES: [(&str, &str); 2] = [("duplicados", "duplicateValues"), ("únicos", "uniqueValues")];
const ENDS: [&str; 2] = ["superiores", "inferiores"];
const AVERAGES: [&str; 4] = ["por encima de la media", "por debajo de la media", "igual o por encima", "igual o por debajo"];
const EMPTY: [(&str, &str); 4] = [("vacías", "containsBlanks"), ("no vacías", "notContainsBlanks"), ("con errores", "containsErrors"), ("sin errores", "notContainsErrors")];
const SCALES: [&str; 2] = ["2 colores", "3 colores"];
const ICON_NAMES: [&str; ICONS.len()] = [
    "3 flechas",
    "3 flechas grises",
    "3 banderas",
    "3 semáforos",
    "3 semáforos con marco",
    "3 señales",
    "3 símbolos en círculo",
    "3 símbolos",
    "4 flechas",
    "4 flechas grises",
    "4 de rojo a negro",
    "4 barras",
    "4 semáforos",
    "5 flechas",
    "5 flechas grises",
    "5 barras",
    "5 cuartos",
    "3 estrellas",
    "3 triángulos",
    "5 cuadros",
];
const STYLES: [(&str, Option<u32>, Option<u32>, bool); 7] = [
    ("Relleno rojo claro y texto rojo oscuro", Some(0xFFC7CE), Some(0x9C0006), false),
    ("Relleno amarillo y texto marrón", Some(0xFFEB9C), Some(0x9C5700), false),
    ("Relleno verde y texto verde oscuro", Some(0xC6EFCE), Some(0x006100), false),
    ("Relleno rojo claro", Some(0xFFC7CE), None, false),
    ("Texto rojo", None, Some(0xC00000), false),
    ("Negrita", None, None, true),
    ("Personalizado", None, None, false),
];

/// What a limit counts as.
const LIMITS: [(&str, &str); 6] = [("el menor valor", "min"), ("el mayor valor", "max"), ("número", "num"), ("por ciento", "percent"), ("percentil", "percentile"), ("fórmula", "formula")];
/// For the ends of a bar, also the one with the zero in it.
const AUTOMATIC: [(&str, &str); 2] = [("automático", "autoMin"), ("automático", "autoMax")];
const PLACES: [(&str, AxisPlace); 3] = [("automático", AxisPlace::Automatic), ("en el centro", AxisPlace::Middle), ("ninguno", AxisPlace::None)];
const DEVIATIONS: [&str; 4] = ["sin contar desviaciones", "a más de 1 desviación típica", "a más de 2 desviaciones típicas", "a más de 3 desviaciones típicas"];

// Fields.
/// The value of each limit, from here on; its kind is in the same place from `LIMIT_KIND`.
const LIMIT: u8 = 40;
const LIMIT_KIND: u8 = 50;
const PAST: u8 = 60;
const RANGE: u8 = 1;
const V1: u8 = 2;
const V2: u8 = 3;
const TEXT: u8 = 4;
const COUNT: u8 = 5;
const FORMULA: u8 = 6;

fn kind_of(d: &Definition) -> usize {
    match d.kind.as_str() {
        "cellIs" => 0,
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => 1,
        "timePeriod" => 2,
        "duplicateValues" | "uniqueValues" => 3,
        "top10" => 4,
        "aboveAverage" => 5,
        "containsBlanks" | "notContainsBlanks" | "containsErrors" | "notContainsErrors" => 6,
        "expression" => 7,
        "colorScale" => 8,
        "dataBar" => 9,
        "iconSet" => 10,
        _ => 7,
    }
}

/// Whether those cells have dates, and if they count from 1904: what they are compared with is one too.
fn dates_in(l: &::spreadsheet::Workbook, h: &::spreadsheet::Sheet, ranges: &[Range]) -> Option<bool> {
    let r = ranges.first()?;
    (r.f0..=r.f1).take(20).any(|f| l.date_format(h.style(f, r.c0)).is_some()).then_some(l.f1904)
}
fn as_date(n: f64, dates: Option<bool>) -> Option<String> {
    // Up to the end of 9999, which with the other calendar comes four years before: the rest is only a number.
    let f1904 = dates.filter(|d| (1. ..if *d { 2_957_004. } else { 2_958_466. }).contains(&n))?;
    Some(validation::show(&n.to_string(), ::spreadsheet::validation::Class::Date, f1904, (0, 0)))
}
/// Value of a comparison as the user types it; `at` is the first cell of the rule.
fn from_formula(f: &str, dates: Option<bool>, at: (u32, u32)) -> String {
    if let Ok(n) = f.trim().parse::<f64>() {
        if let Some(t) = as_date(n, dates) {
            return t;
        }
        return crate::regional::decimal(n.to_string());
    }
    if let Some(t) = f.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return t.replace("\"\"", "\"");
    }
    r1c1::shown(format!("={}", to_spanish(f)), at)
}
/// And the other way round: number, quoted text or formula in English.
fn to_formula(s: &str, f1904: bool, at: (u32, u32)) -> Result<String, String> {
    let t = &r1c1::typed(s.trim(), at);
    if t.is_empty() {
        return Err("Falta un valor".into());
    }
    if let Some(f) = t.strip_prefix('=') {
        let f = to_english(f)?;
        ::spreadsheet::eval::compile(&f).ok_or("Esa fórmula no se entiende")?;
        return Ok(f);
    }
    if let Some(n) = quantity(t, Some(f1904)) {
        return Ok(n.to_string());
    }
    Ok(format!("\"{}\"", t.replace('"', "\"\"")))
}
/// A limit from what is chosen and typed.
fn to_limit(l: &Limit, typed: &str, f1904: bool, at: (u32, u32)) -> Result<Limit, String> {
    let of = |kind: &str, value: String| Ok(Limit { kind: kind.into(), value, past: l.past });
    if !has_value(&l.kind) {
        return of(&l.kind, String::new());
    }
    let t = typed.trim();
    if t.is_empty() {
        return Err("Falta un valor".into());
    }
    // The number may be calculated: it is still a percentage, if it was one.
    if l.kind == "formula" || t.starts_with('=') {
        let f = to_english(&r1c1::reference(t.trim_start_matches('='), at))?;
        ::spreadsheet::eval::compile(&f).ok_or("Esa fórmula no se entiende")?;
        return of(&l.kind, f);
    }
    let n = if l.kind == "num" { quantity(t, Some(f1904)) } else { number(t.trim_end_matches('%')) }.ok_or("Escribe un número, o una fórmula que empiece por =")?;
    if l.kind != "num" && !(0. ..=100.).contains(&n) {
        return Err("Los porcentajes y los percentiles van de 0 a 100".into());
    }
    of(&l.kind, n.to_string())
}
fn limit_text(l: &Limit, dates: Option<bool>, at: (u32, u32)) -> String {
    match l.value.parse::<f64>() {
        _ if l.value.is_empty() => String::new(),
        Ok(n) if l.kind == "num" && as_date(n, dates).is_some() => as_date(n, dates).unwrap_or_default(),
        Ok(n) => crate::regional::decimal(n.to_string()),
        Err(_) => r1c1::shown(format!("={}", to_spanish(&l.value)), at),
    }
}
/// The first cell of a rule, which its formulas are of.
fn first(v: &[Range]) -> (u32, u32) {
    v.first().map_or((0, 0), |r| (r.f0, r.c0))
}
/// Some ranges as they are typed; `at` is the cursor.
pub(super) fn read_ranges(s: &str, at: (u32, u32)) -> Result<Vec<Range>, String> {
    let t = r1c1::reference(s, at).replace(['$'], "").replace([';', ','], " ").to_uppercase();
    let v: Option<Vec<Range>> = t.split_whitespace().map(Range::read).collect();
    v.filter(|v| !v.is_empty() && v.len() <= 1000).ok_or_else(|| "Ese rango no vale: escríbelo como A1:B10".into())
}
pub(super) fn ranges_text(v: &[Range]) -> String {
    v.iter().map(|r| ::spreadsheet::r1c1::cells(*r)).collect::<Vec<_>>().join(" ")
}

/// How the rule reads in the list.
fn describe(d: &Definition, dates: Option<bool>, at: (u32, u32)) -> String {
    let query = |v: &[(&str, &str)], k: &str| v.iter().find(|x| x.1 == k).map_or(k.to_string(), |x| crate::lang::tr(x.0).to_string());
    let f = |i: usize| d.formulas.get(i).map(|x| from_formula(x, dates, at)).unwrap_or_default();
    match d.kind.as_str() {
        "cellIs" if matches!(d.operator.as_str(), "between" | "notBetween") => trf!("Valor {} {} y {}", query(&OPERATORS, &d.operator), f(0), f(1)),
        "cellIs" => trf!("Valor {} {}", query(&OPERATORS, &d.operator), f(0)),
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => trf!("Texto que {} «{}»", query(&TEXTS, &d.kind), d.text),
        "timePeriod" => trf!("Fecha de {}", query(&PERIODS, &d.operator)),
        "duplicateValues" => "Valores duplicados".into(),
        "uniqueValues" => "Valores únicos".into(),
        "top10" => format!("{} {}", crate::lang::tr(if d.bottom { "Inferiores" } else { "Superiores" }), if d.pct { crate::regional::percent(d.range) } else { d.range.to_string() }),
        "aboveAverage" => {
            let t = trf!("{}{} de la media", crate::lang::tr(if d.same { "Igual o " } else { "" }), crate::lang::tr(if d.over { "por encima" } else { "por debajo" }));
            if d.deviations > 0 { format!("{t} ({} {} σ)", if d.over { '+' } else { '−' }, d.deviations) } else { t }
        }
        "containsBlanks" | "notContainsBlanks" | "containsErrors" | "notContainsErrors" => trf!("Celdas {}", query(&EMPTY, &d.kind)),
        "expression" => trf!("Fórmula: {}", f(0)),
        "colorScale" => trf!("Escala de {} colores", d.colors.len().max(2)),
        "dataBar" => crate::lang::tr("Barra de datos").into(),
        "iconSet" => trf!("Iconos: {}", crate::lang::tr(ICONS.iter().position(|x| x.0 == d.icons).map_or(d.icons.as_str(), |i| ICON_NAMES[i]))),
        t => trf!("Regla «{}» (se conserva)", t),
    }
}

#[derive(Clone)]
struct Item {
    ranges: Vec<Range>,
    /// Number in the file, if it is one of the rules that were already there.
    order: Option<u32>,
    def: Definition,
    format: Option<RuleFormat>,
    /// No longer as it was read.
    changed: bool,
    /// Its cells have dates: `dates_in`.
    dates: Option<bool>,
}

pub(in super::super) struct Manager {
    sheet: usize,
    items: Vec<Item>,
    selected: usize,
    is_modified: bool,
    /// What was selected on opening, for new rules.
    selection: Range,
    /// Opened only to create one: it is applied as soon as it returns.
    direct: bool,
}

fn format_of(d: &::spreadsheet::styles::Dxf) -> RuleFormat {
    RuleFormat { fill: d.fill, color: d.color, bold: d.bold == Some(true), italic: d.italic == Some(true), underline: d.underline == Some(true), strike: d.strike == Some(true) }
}

impl App {
    /// The sheet's list of rules, with the first one that touches the selection chosen.
    pub(in super::super) fn open_conditional(&mut self, fresh: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, range, _)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        if h.protected {
            self.warn("La hoja está protegida");
            return;
        }
        let dxf = &v.workbook.styles.dxf;
        let items: Vec<Item> = h
            .conditional
            .iter()
            .map(|r| Item { ranges: r.ranges.clone(), order: Some(r.order), def: r.def.clone(), format: r.dxf.and_then(|i| dxf.get(i)).map(format_of), changed: false, dates: dates_in(&v.workbook, &h, &r.ranges) })
            .collect();
        let touches = |r: &Range| r.f0 <= range.f1 && r.f1 >= range.f0 && r.c0 <= range.c1 && r.c1 >= range.c0;
        let selected = items.iter().position(|x| x.ranges.iter().any(touches)).unwrap_or(0);
        let g = Manager { sheet, items, selected, is_modified: false, selection: range, direct: fresh };
        self.open_dialog(Box::new(g), vec![], 1);
        if fresh {
            if let Some(d) = &mut self.dialog {
                d.only_on_top = true;
            }
            self.dialog_action(Act::Button(2));
        }
    }
    /// The dialog of a new rule, already of a kind and with its operator.
    pub(in super::super) fn open_rule(&mut self, kind: u8, how: u8) {
        self.open_conditional(true);
        if self.dialog.is_some() {
            self.dialog_action(Act::Choose(10, kind as u16));
            self.dialog_action(Act::Choose(11, how as u16));
            // What is left to say, with the keyboard already there.
            if let (Some(d), Some(f)) = (&mut self.dialog, [(0, V1), (1, TEXT), (4, COUNT)].iter().find(|x| x.0 == kind)) {
                d.focus = f.1;
            }
        }
    }
    /// Takes away the rules of what is selected, which go on in the cells around it, or all.
    pub(in super::super) fn remove_rules(&mut self, all: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, ..)) = self.active() else { return };
        let gone = self.ranges();
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        if h.protected {
            return self.warn("La hoja está protegida");
        }
        let mut v: Vec<NewRule> = vec![];
        for r in h.conditional.iter().filter(|_| !all) {
            let ranges = gone.iter().fold(r.ranges.clone(), |left, g| left.into_iter().flat_map(|x| ::spreadsheet::areas::subtract(x, *g)).collect());
            if !ranges.is_empty() {
                v.push(NewRule { ranges, source: RuleSource::Equals(r.order) });
            }
        }
        let same = v.len() == h.conditional.len() && v.iter().zip(&h.conditional).all(|(a, b)| a.ranges == b.ranges);
        if same {
            return self.notify("Ahí no hay reglas de formato condicional");
        }
        drop(h);
        self.edit(|e, w| e.conditional(&mut w.workbook, sheet, v));
    }
    pub(in super::super) fn warn(&mut self, s: &str) {
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = Some(s.into());
        }
    }
}

impl Content for Manager {
    fn title(&self) -> String {
        "Formato condicional".into()
    }
    fn width(&self) -> f32 {
        600.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let ops: Vec<String> = self.items.iter().map(|x| format!("{}  —  {}", describe(&x.def, x.dates, first(&x.ranges)), ranges_text(&x.ranges))).collect();
        let mut f = vec![];
        if ops.is_empty() {
            f.push(vec![Control::Muted("Esta hoja no tiene reglas. Pulsa «Nueva» para crear una.".into())]);
        } else {
            f.push(vec![Control::List { id: 1, width: 568., rows: 8, options: ops, selected: self.selected }]);
            f.push(vec![Control::Muted("Se aplican de arriba abajo; la primera manda si dos dan el mismo formato.".into())]);
        }
        let b = |id: u8, s: &str| Control::Button { id, text: s.into() };
        let mut v = vec![b(2, "Nueva…")];
        if !self.items.is_empty() {
            v.extend([b(3, "Editar…"), b(4, "Borrar"), b(5, "Subir"), b(6, "Bajar")]);
        }
        f.push(v);
        f
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let n = self.items.len();
        match a {
            Act::Choose(1, i) => self.selected = (i as usize).min(n.saturating_sub(1)),
            Act::Button(2) => {
                let (r, c) = CfRule::fresh(self.selection);
                d.over(Box::new(r), c, V1);
            }
            Act::Button(3) if n > 0 => {
                let x = self.items[self.selected].clone();
                let (r, c) = CfRule::edit(self.selected, x);
                d.over(Box::new(r), c, RANGE);
            }
            Act::Button(4) if n > 0 => {
                self.items.remove(self.selected);
                self.selected = self.selected.min(self.items.len().saturating_sub(1));
                self.is_modified = true;
            }
            Act::Button(5) if self.selected > 0 => {
                self.items.swap(self.selected, self.selected - 1);
                self.selected -= 1;
                self.is_modified = true;
            }
            Act::Button(6) if self.selected + 1 < n => {
                self.items.swap(self.selected, self.selected + 1);
                self.selected += 1;
                self.is_modified = true;
            }
            _ => {}
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(x) = x.downcast::<(Option<usize>, Item)>() else { return };
        let (i, item) = *x;
        match i {
            Some(i) if i < self.items.len() => {
                self.items[i] = item;
                self.selected = i;
            }
            // New ones go first: they take precedence over the existing ones.
            _ => {
                self.items.insert(0, item);
                self.selected = 0;
            }
        }
        self.is_modified = true;
        if self.direct {
            match self.accept(app, d) {
                Ok(()) => d.close = true,
                Err(e) => d.note = Some(e),
            }
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if !self.is_modified {
            return Ok(());
        }
        let v: Vec<NewRule> = self
            .items
            .iter()
            .map(|x| NewRule {
                ranges: x.ranges.clone(),
                source: match x.order {
                    Some(o) if !x.changed => RuleSource::Equals(o),
                    _ => RuleSource::New(x.def.clone(), x.format.clone()),
                },
            })
            .collect();
        let sheet = self.sheet;
        app.edit(|e, w| e.conditional(&mut w.workbook, sheet, v)).map(|_| ()).ok_or_else(|| note(app))
    }
}

/// The reason for the last failure, or a general one.
pub(in super::super) fn note(app: &App) -> String {
    app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_else(|| "No se ha podido hacer".into())
}

/// Editor for one rule.
struct CfRule {
    /// The rule being edited; without it, the rule is new.
    index: Option<usize>,
    order: Option<u32>,
    kind: usize,
    op: usize,
    pct: bool,
    colors: [u32; 3],
    icons: usize,
    reverse: bool,
    only: bool,
    stop: bool,
    /// Of the scale, the bar or the icons; the values, in their fields.
    limits: Vec<Limit>,
    /// None in a bar of Excel 2007 nobody has touched.
    bar: Option<Bar>,
    /// Those of the rule chosen one by one, until another set is chosen.
    own_icons: Vec<(String, u8)>,
    f1904: bool,
    dates: Option<bool>,
    deviations: usize,
    style: usize,
    format: RuleFormat,
    /// As it was on opening, so a rule that does not change is not rewritten.
    initial: Option<(Definition, Option<RuleFormat>)>,
    /// Where the cursor is, for the cells that are typed from it.
    cursor: (u32, u32),
}

impl CfRule {
    fn base() -> CfRule {
        CfRule {
            index: None,
            order: None,
            kind: 0,
            op: 4,
            pct: false,
            colors: [0xF8696B, 0xFFEB84, 0x63BE7B],
            icons: 0,
            reverse: false,
            only: false,
            stop: false,
            limits: vec![],
            bar: Some(Bar::default()),
            own_icons: vec![],
            f1904: false,
            dates: None,
            deviations: 0,
            style: 0,
            format: RuleFormat { fill: STYLES[0].1, color: STYLES[0].2, ..Default::default() },
            initial: None,
            cursor: (0, 0),
        }
    }
    fn fresh(r: Range) -> (CfRule, Vec<(u8, String)>) {
        (CfRule::base(), vec![(RANGE, ::spreadsheet::r1c1::cells(r)), (COUNT, "10".into())])
    }
    fn edit(i: usize, x: Item) -> (CfRule, Vec<(u8, String)>) {
        let d = &x.def;
        let mut r = CfRule::base();
        r.index = Some(i);
        r.order = x.order;
        r.kind = kind_of(d);
        (r.dates, r.f1904) = (x.dates, x.dates == Some(true));
        let pos = |v: &[(&str, &str)], k: &str| v.iter().position(|x| x.1 == k).unwrap_or(0);
        r.op = match r.kind {
            0 => pos(&OPERATORS, &d.operator),
            1 => pos(&TEXTS, &d.kind),
            2 => pos(&PERIODS, &d.operator),
            3 => pos(&DUPLICATES, &d.kind),
            4 => d.bottom as usize,
            5 => (!d.over) as usize + 2 * d.same as usize,
            6 => pos(&EMPTY, &d.kind),
            8 => (d.colors.len() >= 3) as usize,
            _ => 0,
        };
        r.pct = d.pct;
        match (r.kind, &d.colors[..]) {
            (8, [a, b, c, ..]) => r.colors = [*a, *b, *c],
            (8, [a, c]) => (r.colors[0], r.colors[2]) = (*a, *c),
            (9, [a, ..]) => r.colors[0] = *a,
            _ => {}
        }
        if r.kind == 9 && d.colors.is_empty() {
            r.colors[0] = 0x638EC6;
        }
        r.icons = ICONS.iter().position(|x| x.0 == d.icons).unwrap_or(0);
        (r.reverse, r.only, r.stop) = (d.reverse, d.icon_only, d.stop);
        if r.kind == 9 {
            r.bar = d.bar.clone();
        }
        r.own_icons = d.own_icons.clone();
        r.deviations = d.deviations as usize;
        r.limits = d.limits(r.count());
        r.format = x.format.clone().unwrap_or_default();
        r.style = STYLES.iter().position(|e| e.1 == r.format.fill && e.2 == r.format.color && e.3 == r.format.bold && !r.format.italic && !r.format.underline && !r.format.strike).unwrap_or(STYLES.len() - 1);
        let at = first(&x.ranges);
        let f = |k: usize| d.formulas.get(k).map(|x| from_formula(x, r.dates, at)).unwrap_or_default();
        let mut fields = vec![
            (RANGE, ranges_text(&x.ranges)),
            (V1, if r.kind == 0 { f(0) } else { String::new() }),
            (V2, if r.kind == 0 { f(1) } else { String::new() }),
            (TEXT, d.text.clone()),
            (COUNT, crate::regional::decimal(d.range.to_string())),
            (FORMULA, if r.kind == 7 { f(0) } else { String::new() }),
        ];
        fields.extend(r.limits.iter().enumerate().map(|(i, l)| (LIMIT + i as u8, limit_text(l, r.dates, at))));
        // What would come out without touching anything: if it is the same on accepting, the original is copied.
        let c: HashMap<u8, TextField> = fields.iter().map(|(k, s)| (*k, TextField::new(s))).collect();
        r.initial = r.definition(&c).ok().map(|d| (d, r.with_format()));
        if x.changed {
            r.initial = None;
        }
        (r, fields)
    }
    /// How many limits it has.
    fn count(&self) -> usize {
        match self.kind {
            8 => 2 + self.op % 2,
            9 => 2,
            10 => ICONS[self.icons % ICONS.len()].1 as usize,
            _ => 0,
        }
    }
    /// The usual limits, when what they are of changes.
    fn usual_limits(&mut self, d: &mut Dialog) {
        let kind = ["colorScale", "dataBar", "iconSet"].get(self.kind.wrapping_sub(8)).copied().unwrap_or("");
        self.limits = Definition { kind: kind.into(), bar: self.bar.clone(), ..Default::default() }.limits(self.count());
        let at = read_ranges(d.text(RANGE), self.cursor).map_or((0, 0), |v| first(&v));
        for (i, l) in self.limits.iter().enumerate() {
            d.fields.insert(LIMIT + i as u8, TextField::new(&limit_text(l, self.dates, at)));
        }
    }
    /// The bar with everything it can have. One of Excel 2007 has no axis and never fills the cell.
    fn whole_bar(&mut self) -> &mut Bar {
        self.bar.get_or_insert(Bar { place: AxisPlace::None, length: [10., 90.], ..Default::default() })
    }
    /// What each limit can be. Only the ends of a bar can be automatic.
    fn limit_kinds(&self, i: usize) -> Vec<(&'static str, &'static str)> {
        let bar = (self.kind == 9).then(|| AUTOMATIC[i.min(1)]);
        bar.into_iter().chain(LIMITS).collect()
    }
    /// The kind of a limit and, if it has one, its value.
    fn limit_controls(&self, i: usize) -> Vec<Control> {
        let Some(l) = self.limits.get(i) else { return vec![] };
        let kinds = self.limit_kinds(i);
        let k = kinds.iter().position(|x| x.1 == l.kind).unwrap_or_else(|| kinds.iter().position(|x| x.1 == "num").unwrap_or(0));
        let mut v = vec![Control::Dropdown { id: LIMIT_KIND + i as u8, width: 150., options: kinds.iter().map(|x| x.0.into()).collect(), selected: k }];
        if has_value(&l.kind) {
            v.push(Control::TextField { id: LIMIT + i as u8, width: 130. });
        }
        v
    }
    fn with_format(&self) -> Option<RuleFormat> {
        (self.kind < 8).then(|| self.format.clone())
    }
    fn definition(&self, c: &HashMap<u8, TextField>) -> Result<Definition, String> {
        let t = |k: u8| c.get(&k).map_or("", |x| x.text.as_str());
        let at = read_ranges(t(RANGE), self.cursor).map_or((0, 0), |v| first(&v));
        let mut d = Definition { stop: self.stop, ..Default::default() };
        match self.kind {
            0 => {
                let (_, op) = OPERATORS[self.op % OPERATORS.len()];
                d.kind = "cellIs".into();
                d.operator = op.into();
                d.formulas.push(to_formula(t(V1), self.f1904, at)?);
                if self.op < 2 {
                    d.formulas.push(to_formula(t(V2), self.f1904, at)?);
                }
            }
            1 => {
                if t(TEXT).is_empty() {
                    return Err("Escribe el texto que se busca".into());
                }
                d.kind = TEXTS[self.op % 4].1.into();
                d.text = t(TEXT).into();
            }
            2 => {
                d.kind = "timePeriod".into();
                d.operator = PERIODS[self.op % PERIODS.len()].1.into();
            }
            3 => d.kind = DUPLICATES[self.op % 2].1.into(),
            4 => {
                d.kind = "top10".into();
                let n = number(t(COUNT)).filter(|n| *n >= 1. && *n <= if self.pct { 100. } else { 1000. }).ok_or("Escribe cuántos, de 1 a 1000 (o a 100 %)")?;
                (d.range, d.pct, d.bottom) = (whole(n)?, self.pct, self.op % 2 == 1);
            }
            5 => {
                d.kind = "aboveAverage".into();
                (d.over, d.same) = (self.op % 2 == 0, self.op >= 2);
                d.deviations = if d.same { 0 } else { self.deviations as u32 };
            }
            6 => d.kind = EMPTY[self.op % 4].1.into(),
            7 => {
                d.kind = "expression".into();
                let f = t(FORMULA).trim();
                if f.is_empty() {
                    return Err("Escribe una fórmula que dé VERDADERO o FALSO".into());
                }
                let f = to_english(&r1c1::reference(f.trim_start_matches('='), at))?;
                ::spreadsheet::eval::compile(&f).ok_or("Esa fórmula no se entiende")?;
                d.formulas.push(f);
            }
            8 => {
                d.kind = "colorScale".into();
                d.colors = if self.op % 2 == 1 { self.colors.to_vec() } else { vec![self.colors[0], self.colors[2]] };
            }
            9 => {
                d.kind = "dataBar".into();
                d.colors = vec![self.colors[0]];
            }
            _ => {
                d.kind = "iconSet".into();
                d.icons = ICONS[self.icons % ICONS.len()].0.into();
                (d.reverse, d.icon_only) = (self.reverse, self.only);
                d.own_icons = self.own_icons.clone();
            }
        }
        for (i, l) in self.limits.iter().enumerate().take(self.count()) {
            d.limits.push(to_limit(l, t(LIMIT + i as u8), self.f1904, at)?);
        }
        if self.kind == 9 {
            (d.icon_only, d.bar) = (self.only, self.bar.clone());
        }
        Ok(d)
    }
}

impl Content for CfRule {
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            LIMIT..=u8::MAX if id < LIMIT + 3 => (f64::MIN, f64::MAX),
            _ => return None,
        })
    }
    fn title(&self) -> String {
        if self.index.is_some() { "Editar regla" } else { "Nueva regla" }.into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            RANGE => Points::Here,
            V1 | V2 | FORMULA => Points::Formula,
            _ => Points::No,
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let list = |id: u8, width: f32, v: Vec<&str>, e: usize| Control::Dropdown { id, width, options: v.into_iter().map(String::from).collect(), selected: e };
        let names = |v: &[(&'static str, &'static str)]| v.iter().map(|x| x.0).collect::<Vec<_>>();
        let rot = |s: &str| Control::Label(s.into());
        let field = |id: u8, width: f32| Control::TextField { id, width };
        let mut f = vec![
            vec![rot("Se aplica a"), field(RANGE, 200.), Control::Checkbox { id: 19, text: "Detener si se cumple".into(), on: self.stop }],
            vec![rot("Dar formato a las celdas con"), list(10, 250., KINDS.to_vec(), self.kind)],
        ];
        let op = self.op;
        match self.kind {
            0 => {
                let mut v = vec![rot("Valor"), list(11, 170., names(&OPERATORS), op % 8), field(V1, 110.)];
                if op < 2 {
                    v.extend([rot("y"), field(V2, 110.)]);
                }
                f.push(v);
                f.push(vec![Control::Muted("Un número, un texto o una fórmula que empiece por =".into())]);
            }
            1 => f.push(vec![rot("Texto que"), list(11, 150., names(&TEXTS), op % 4), field(TEXT, 220.)]),
            2 => f.push(vec![rot("Fecha de"), list(11, 210., names(&PERIODS), op % 10)]),
            3 => f.push(vec![rot("Valores"), list(11, 150., names(&DUPLICATES), op % 2)]),
            4 => f.push(vec![list(11, 130., ENDS.to_vec(), op % 2), field(COUNT, 70.), Control::Checkbox { id: 12, text: "en %".into(), on: self.pct }]),
            5 => {
                let mut v = vec![rot("Valores"), list(11, 210., AVERAGES.to_vec(), op % 4)];
                if op < 2 {
                    v.push(list(20, 230., DEVIATIONS.to_vec(), self.deviations.min(3)));
                }
                f.push(v);
            }
            6 => f.push(vec![rot("Celdas"), list(11, 150., names(&EMPTY), op % 4)]),
            7 => {
                f.push(vec![rot("Fórmula"), field(FORMULA, 420.)]);
                f.push(vec![Control::Muted("Como si fuera la de la primera celda del rango, p. ej. =$B2>100".into())]);
            }
            8 => {
                f.push(vec![rot("Escala de"), list(11, 120., SCALES.to_vec(), op % 2)]);
                let names: &[(&str, usize)] = if op % 2 == 1 { &[("Mínimo", 0), ("Medio", 1), ("Máximo", 2)] } else { &[("Mínimo", 0), ("Máximo", 2)] };
                for (i, (name, color)) in names.iter().enumerate() {
                    let mut v = vec![rot(name), Control::Color { id: 13 + *color as u8, color: Some(self.colors[*color]) }];
                    v.extend(self.limit_controls(i));
                    f.push(v);
                }
            }
            9 => {
                let b = self.bar.clone().unwrap_or(Bar { place: AxisPlace::None, ..Default::default() });
                f.push(vec![rot("Color de la barra"), Control::Color { id: 13, color: Some(self.colors[0]) }, rot("Negativos"), Control::Color { id: 21, color: Some(b.negative) }]);
                for (i, name) in ["Mínimo", "Máximo"].into_iter().enumerate() {
                    let mut v = vec![rot(name)];
                    v.extend(self.limit_controls(i));
                    f.push(v);
                }
                let place = PLACES.iter().position(|x| x.1 == b.place).unwrap_or(0);
                f.push(vec![rot("Eje"), list(22, 150., PLACES.iter().map(|x| x.0).collect(), place), Control::Color { id: 23, color: Some(b.axis) }]);
                f.push(vec![Control::Checkbox { id: 24, text: "Con degradado".into(), on: b.gradient }, Control::Checkbox { id: 18, text: "Solo la barra".into(), on: self.only }]);
            }
            _ => {
                f.push(vec![rot("Iconos"), list(16, 220., ICON_NAMES.to_vec(), self.icons)]);
                f.push(vec![Control::Checkbox { id: 17, text: "Al revés".into(), on: self.reverse }, Control::Checkbox { id: 18, text: "Solo el icono".into(), on: self.only }]);
                // The first one is for whatever does not reach the second.
                for i in (1..self.limits.len()).rev() {
                    let k = if self.reverse { self.limits.len() - i } else { i + 1 };
                    let mut v = vec![Control::Label(trf!("Icono {} si es", k)), list(PAST + i as u8, 60., vec!["≥", ">"], self.limits[i].past as usize)];
                    v.extend(self.limit_controls(i));
                    f.push(v);
                }
            }
        }
        if self.kind < 8 {
            let x = &self.format;
            let letter = |s, a| crate::ui::locale_ui::format_letter(s, a).to_string();
            f.push(vec![rot("Formato"), list(30, 330., STYLES.iter().map(|e| e.0).collect(), self.style)]);
            f.push(vec![
                rot("Relleno"),
                Control::Color { id: 31, color: x.fill },
                rot("Texto"),
                Control::Color { id: 32, color: x.color },
                Control::Checkbox { id: 33, text: letter("N", Action::Bold), on: x.bold },
                Control::Checkbox { id: 34, text: letter("K", Action::Italic), on: x.italic },
                Control::Checkbox { id: 35, text: letter("S", Action::Underline), on: x.underline },
            ]);
            f.push(vec![Control::Preview(Box::new(Preview {
                width: 260.,
                height: 36.,
                text: "AaBbCc 123".into(),
                font: "Carlito".into(),
                size: 11.,
                bold: x.bold,
                italic: x.italic,
                underline: x.underline,
                strike: x.strike,
                color: x.color,
                fill: x.fill,
                align: 1,
                ..Default::default()
            }))]);
        }
        f
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let personal = |r: &mut CfRule| r.style = STYLES.len() - 1;
        match a {
            Act::Choose(10, i) => {
                self.kind = i as usize % KINDS.len();
                self.op = match self.kind {
                    0 => 4,
                    _ => 0,
                };
                // Bars are blue until another colour is chosen, and scales begin in red.
                let (red, blue) = (0xF8696B, 0x638EC6);
                match self.kind {
                    9 if self.colors[0] == red => self.colors[0] = blue,
                    8 if self.colors[0] == blue => self.colors[0] = red,
                    _ => {}
                }
                self.usual_limits(d);
                // What there is to type, if there is only that.
                if let Some(f) = [(0, V1), (1, TEXT), (7, FORMULA)].iter().find(|x| x.0 == self.kind && !d.by_key) {
                    d.focus = f.1;
                }
            }
            Act::Choose(11, i) => {
                self.op = i as usize;
                if self.kind == 8 {
                    self.usual_limits(d);
                }
            }
            Act::Choose(20, i) => self.deviations = (i as usize).min(3),
            Act::Color(21, Some(c)) => {
                let b = self.whole_bar();
                (b.negative, b.alike) = (c, false);
            }
            Act::Choose(22, i) => self.whole_bar().place = PLACES[i as usize % PLACES.len()].1,
            Act::Color(23, Some(c)) => self.whole_bar().axis = c,
            Act::Toggle(24) => {
                let b = self.whole_bar();
                b.gradient = !b.gradient;
            }
            Act::Choose(k, i) if (LIMIT_KIND..LIMIT_KIND + 5).contains(&k) => {
                let n = (k - LIMIT_KIND) as usize;
                let kind = self.limit_kinds(n).get(i as usize).map_or("num", |x| x.1);
                if let Some(l) = self.limits.get_mut(n) {
                    l.kind = kind.into();
                }
                if kind.starts_with("auto") {
                    self.whole_bar();
                }
            }
            Act::Choose(k, i) if (PAST..PAST + 5).contains(&k) => {
                if let Some(l) = self.limits.get_mut((k - PAST) as usize) {
                    l.past = i == 1;
                }
            }
            Act::Toggle(12) => self.pct = !self.pct,
            Act::Color(k @ 13..=15, Some(c)) => {
                self.colors[(k - 13) as usize] = c;
                if let Some(b) = self.bar.as_mut().filter(|b| b.alike && k == 13) {
                    b.negative = c;
                }
            }
            Act::Choose(16, i) => {
                let n = self.count();
                self.icons = i as usize % ICONS.len();
                self.own_icons.clear();
                if self.count() != n {
                    self.usual_limits(d);
                }
            }
            Act::Toggle(17) => self.reverse = !self.reverse,
            Act::Toggle(18) => self.only = !self.only,
            Act::Toggle(19) => self.stop = !self.stop,
            Act::Choose(30, i) => {
                self.style = i as usize % STYLES.len();
                let e = STYLES[self.style];
                if self.style + 1 < STYLES.len() {
                    self.format = RuleFormat { fill: e.1, color: e.2, bold: e.3, ..Default::default() };
                }
            }
            Act::Color(31, c) => {
                self.format.fill = c;
                personal(self);
            }
            Act::Color(32, c) => {
                self.format.color = c;
                personal(self);
            }
            Act::Toggle(33) => {
                self.format.bold = !self.format.bold;
                personal(self);
            }
            Act::Toggle(34) => {
                self.format.italic = !self.format.italic;
                personal(self);
            }
            Act::Toggle(35) => {
                self.format.underline = !self.format.underline;
                personal(self);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.cursor = app.active().map_or((0, 0), |a| a.2);
        let ranges = read_ranges(d.text(RANGE), self.cursor)?;
        self.f1904 = app.sheet_view().is_some_and(|v| v.workbook.f1904);
        let def = self.definition(&d.fields)?;
        let format = self.with_format();
        let dates = app.sheet_view().and_then(|v| dates_in(&v.workbook, &*v.sheet()?, &ranges));
        let same = self.initial.as_ref().is_some_and(|(a, b)| *a == def && *b == format);
        let item = Item { ranges, order: self.order, def, format, changed: !same || self.order.is_none(), dates };
        d.returns = Some(Box::new((self.index, item)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;
    #[test]
    fn values_and_ranges() {
        assert_eq!(to_formula("1,5", false, (0, 0)).unwrap(), "1.5");
        assert_eq!(to_formula("hola", false, (0, 0)).unwrap(), "\"hola\"");
        assert_eq!(to_formula("=SUMA(A1:A3)", false, (0, 0)).unwrap(), "SUM(A1:A3)");
        assert!(to_formula("", false, (0, 0)).is_err());
        // As in a cell, dates and percentages too.
        assert_eq!(["1.000", "1.5", "10%", "1.200,50 €", "1/1/2026"].map(|s| to_formula(s, false, (0, 0)).unwrap()), ["1000", "1.5", "0.1", "1200.5", "46023"]);
        assert_eq!(to_formula("1/1/2026", true, (0, 0)).unwrap(), "44561");
        assert_eq!(to_limit(&Limit::new("percent", ""), "50 %", false, (0, 0)).unwrap(), Limit::new("percent", "50"));
        assert_eq!(from_formula("1.5", None, (0, 0)), "1,5");
        assert_eq!(from_formula("\"hola\"", None, (0, 0)), "hola");
        assert_eq!(from_formula("SUM(A1:A3)", None, (0, 0)), "=SUMA(A1:A3)");
        assert_eq!(read_ranges("a1:b2; $C$3", (0, 0)).unwrap().len(), 2);
        assert!(read_ranges("hola", (0, 0)).is_err());
    }
    #[test]
    fn dates_come_back_as_dates() {
        assert_eq!(["46023", "0.5", "-3", "1e9", "46023.25"].map(|f| from_formula(f, Some(false), (0, 0))), ["01/01/2026", "0,5", "-3", "1000000000", "01/01/2026 06:00:00"]);
        for f1904 in [false, true] {
            for n in ["1", "46023", "46023.25", "2957003", "2958465", "2958466"] {
                assert_eq!(to_formula(&from_formula(n, Some(f1904), (0, 0)), f1904, (0, 0)).unwrap(), n);
            }
        }
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("When\n1/1/2026\n1/2/2026\n");
        b.app.sheet_view().unwrap().choose(Range::read("A1:A3").unwrap());
        b.app.open_conditional(true);
        if let Some(d) = &mut b.app.dialog {
            d.set(V1, "15/1/2026");
        }
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        b.app.open_conditional(false);
        b.app.dialog_action(Act::Button(3));
        assert_eq!(b.app.dialog.as_ref().unwrap().text(V1), "15/01/2026");
        // Accepted as it is, it is the same rule.
        b.app.dialog_action(Act::Accept);
        b.app.dialog_action(Act::Accept);
        let v = b.app.sheet_view().unwrap();
        assert_eq!(v.sheet().unwrap().conditional[0].def.formulas, ["46037"]);
    }
    /// The list of the ribbon opens the dialog half filled, and takes the rules away.
    #[test]
    fn rules_from_the_list_and_taken_away() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("1\n2\n3\n4\n5\n");
        let choose = |b: &mut Bench, r: &str| b.app.sheet_view().unwrap().choose(Range::read(r).unwrap());
        let rules = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().conditional.iter().map(|r| (r.def.kind.clone(), ranges_text(&r.ranges))).collect::<Vec<_>>();
        choose(&mut b, "A1:A5");
        for (kind, how) in [(0, 5), (4, 1), (9, 0)] {
            b.app.open_rule(kind, how);
            if let Some(d) = b.app.dialog.as_mut().filter(|_| kind == 0) {
                d.set(V1, "3");
            }
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none(), "{kind}");
        }
        let v = b.app.sheet_view().unwrap().sheet().unwrap().conditional.iter().map(|r| (r.def.operator.clone(), r.def.bottom)).collect::<Vec<_>>();
        assert!(v.contains(&("lessThan".into(), false)) && v.iter().any(|x| x.1));
        assert_eq!(rules(&mut b).len(), 3);
        // Those of the cells around what is selected stay.
        choose(&mut b, "A2:A3");
        b.app.remove_rules(false);
        let left = rules(&mut b);
        assert!(left.iter().all(|r| r.1 == left[0].1 && r.1.contains("A4:A5") && !r.1.contains("A1:A5")), "{left:?}");
        b.app.make(Action::Undo);
        assert!(rules(&mut b).iter().all(|r| r.1 == "A1:A5"));
        b.app.make(Action::Redo);
        // Nowhere near them, nothing is done.
        choose(&mut b, "C1");
        let undos = rules(&mut b);
        b.app.remove_rules(false);
        assert_eq!(rules(&mut b), undos);
        b.app.remove_rules(true);
        assert!(rules(&mut b).is_empty());
        b.app.make(Action::Undo);
        assert_eq!(rules(&mut b).len(), 3);
    }
    fn fields(v: Vec<(u8, String)>) -> HashMap<u8, TextField> {
        v.into_iter().map(|(k, s)| (k, TextField::new(&s))).collect()
    }
    #[test]
    fn limits_are_kept_and_typed() {
        let limits = vec![Limit::new("num", "1.5"), Limit::new("formula", "SUM(A1:A3)"), Limit { past: true, ..Limit::new("percentile", "90") }];
        for def in [
            Definition { kind: "iconSet".into(), icons: "3Flags".into(), limits: limits.clone(), ..Default::default() },
            Definition { kind: "colorScale".into(), colors: vec![1, 2, 3], limits: limits.clone(), ..Default::default() },
            Definition { kind: "dataBar".into(), colors: vec![1], limits: limits[..2].to_vec(), ..Default::default() },
            Definition { kind: "aboveAverage".into(), over: true, deviations: 2, ..Default::default() },
        ] {
            let item = Item { ranges: vec![Range::read("A1:A5").unwrap()], order: Some(0), def: def.clone(), format: None, changed: false, dates: None };
            let (r, c) = CfRule::edit(0, item);
            let c = fields(c);
            assert_eq!(r.definition(&c).unwrap(), def);
            if def.kind == "iconSet" {
                assert_eq!((c[&LIMIT].text.as_str(), c[&(LIMIT + 1)].text.as_str()), ("1,5", "=SUMA(A1:A3)"));
            }
        }
        let l = |kind: &str| Limit::new(kind, "");
        for kind in ["num", "percent", "percentile", "formula"] {
            assert_eq!(to_limit(&l(kind), "=A1*2", false, (0, 0)).unwrap(), Limit::new(kind, "A1*2"));
        }
        assert_eq!(to_limit(&l("max"), "tonterías", false, (0, 0)).unwrap(), l("max"));
        for (kind, bad) in [("num", "hola"), ("percent", "101"), ("percentile", "-1"), ("formula", "=)("), ("num", "")] {
            assert!(to_limit(&l(kind), bad, false, (0, 0)).is_err(), "{kind} {bad}");
        }
    }
    #[test]
    fn a_scale_and_its_limits_from_the_dialog() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.paint();
        b.app.paste("1\n2\n3\n40\n");
        b.app.open_conditional(true);
        b.paint();
        let act = |b: &mut crate::ui::tests::Bench, a: Act| {
            b.app.dialog_action(a);
            b.paint();
        };
        // Choosing what there is to type goes to it; going through the list with the keys stays there.
        for (k, f) in [(7, FORMULA), (1, TEXT), (0, V1), (3, 10)] {
            act(&mut b, Act::Choose(10, k));
            assert_eq!(b.app.dialog.as_ref().unwrap().focus, f);
        }
        b.app.dialog.as_mut().unwrap().focus = 10;
        for _ in 0..4 {
            b.key(Key::Down, false);
        }
        assert_eq!(b.app.dialog.as_ref().unwrap().focus, 10);
        act(&mut b, Act::Choose(10, 7));
        b.key(Key::Char('z'), false);
        assert_eq!(b.app.dialog.as_ref().unwrap().fields[&FORMULA].text, "z");
        act(&mut b, Act::Choose(10, 8));
        act(&mut b, Act::Choose(LIMIT_KIND, 2));
        b.app.dialog.as_mut().unwrap().set(LIMIT, "2");
        act(&mut b, Act::Choose(LIMIT_KIND + 1, 3));
        b.app.dialog.as_mut().unwrap().set(LIMIT + 1, "150");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "150 %");
        b.app.dialog.as_mut().unwrap().set(LIMIT + 1, "50");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none());
        let v = b.app.sheet_view().unwrap();
        let d = &v.workbook.sheets[0].conditional[0].def;
        assert_eq!((d.kind.as_str(), &d.limits[..]), ("colorScale", &[Limit::new("num", "2"), Limit::new("percent", "50")][..]));
        // Every kind with all its controls, inside the dialog.
        b.app.open_conditional(true);
        for k in 0..KINDS.len() as u16 {
            act(&mut b, Act::Choose(10, k));
            if k == 10 {
                act(&mut b, Act::Choose(16, 13));
                assert!(b.app.dialog.as_ref().unwrap().bboxes.contains_key(&(LIMIT + 4)));
            }
        }
    }
    #[test]
    fn unchanged_rule_is_copied() {
        let item = Item {
            ranges: vec![Range::read("A1:A5").unwrap()],
            order: Some(3),
            def: Definition { kind: "cellIs".into(), operator: "greaterThan".into(), formulas: vec!["5".into()], over: true, range: 10., ..Default::default() },
            format: Some(RuleFormat { fill: Some(0xFFC7CE), color: Some(0x9C0006), ..Default::default() }),
            changed: false,
            dates: None,
        };
        let (r, c) = CfRule::edit(0, item);
        let c: HashMap<u8, TextField> = c.into_iter().map(|(k, s)| (k, TextField::new(&s))).collect();
        assert_eq!(r.style, 0);
        assert_eq!(r.initial.as_ref().map(|x| &x.0), r.definition(&c).ok().as_ref());
    }
}
