//! Format Cells (Ctrl+1): numbers, alignment, font, borders, fill and protection.
use super::*;
use ::spreadsheet::styles::{Fancy, HAlign, VAlign, PATTERNS};
use ::spreadsheet::{Restyle, BorderSide, Range};
use ooxml::format::Format as Code;

const PAGES: [&str; 6] = ["Números", "Alineación", "Fuente", "Bordes", "Relleno", "Protección"];
const CATEGORIES: [&str; 11] = ["General", "Número", "Moneda", "Contabilidad", "Fecha", "Hora", "Porcentaje", "Fracción", "Científico", "Texto", "Personalizado"];
const NEGATIVES: [&str; 4] = ["-1.234,10", "-1.234,10 en rojo", "(1.234,10)", "(1.234,10) en rojo"];
const CURRENCIES: [&str; 16] = ["€", "$", "£", "Sin símbolo", "¥", "CHF", "R$", "kr", "zł", "Kč", "Ft", "lei", "TL", "₹", "EUR", "USD"];
/// What each currency puts before and after the number.
fn symbol(i: usize) -> (String, String) {
    match i {
        3 => Default::default(),
        1 | 2 | 4 | 13 => (format!("\"{}\"", CURRENCIES[i]), String::new()),
        6 => ("\"R$\"\\ ".into(), String::new()),
        i => (String::new(), format!("\\ \"{}\"", CURRENCIES[i % CURRENCIES.len()])),
    }
}
/// The currencies with their country (`[$€-C0A]`), as the plain ones.
fn plain(code: &str) -> String {
    let (mut o, mut rest) = (String::new(), code);
    while let Some(i) = rest.find("[$") {
        let Some(end) = rest[i..].find(']').map(|k| i + k) else { break };
        let s = rest[i + 2..end].split('-').next().unwrap_or("");
        o += &rest[..i];
        if s.is_empty() {
            o += &rest[i..=end];
        } else {
            o += &format!("\"{s}\"");
        }
        rest = &rest[end + 1..];
    }
    // A space is the same with its bar and without it.
    o += rest;
    let mut r = String::with_capacity(o.len() + 4);
    for (i, c) in o.char_indices() {
        // But not the one that `* ` repeats.
        if c == ' ' && o[i + 1..].starts_with('"') && !o[..i].ends_with(['\\', '*', '_']) {
            r.push('\\');
        }
        r.push(c);
    }
    r
}
const DATES: [&str; 10] = ["dd/mm/yyyy", "d/m/yy", "dd/mm/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "d \"de\" mmmm \"de\" yyyy", "dddd, d \"de\" mmmm \"de\" yyyy", "yyyy-mm-dd", "dd/mm/yyyy h:mm"];
const DATES_US: [&str; 10] = ["m/d/yyyy", "m/d/yy", "mm/dd/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "mmmm d, yyyy", "dddd, mmmm d, yyyy", "yyyy-mm-dd", "m/d/yyyy h:mm"];
const DATES_GB: [&str; 10] = ["dd/mm/yyyy", "d/m/yy", "dd/mm/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "d mmmm yyyy", "dddd, d mmmm yyyy", "yyyy-mm-dd", "dd/mm/yyyy hh:mm"];
/// Date formats as the locale writes them.
fn dates() -> &'static [&'static str; 10] {
    super::super::locale_ui::cell_dates(&DATES, &DATES_US, &DATES_GB)
}
const HOURS: [&str; 8] = ["h:mm", "h:mm:ss", "hh:mm", "h:mm AM/PM", "h:mm:ss AM/PM", "[h]:mm:ss", "mm:ss", "mm:ss.0"];
const HOURS_12: [&str; 8] = ["h:mm AM/PM", "h:mm:ss AM/PM", "h:mm", "h:mm:ss", "hh:mm", "[h]:mm:ss", "mm:ss", "mm:ss.0"];
/// Time formats, first those of the locale.
fn hours() -> &'static [&'static str; 8] {
    if ooxml::regional::current().twelve_hours() { &HOURS_12 } else { &HOURS }
}
const FRACTIONS: [&str; 9] = ["# ?/?", "# ??/??", "# ???/???", "# ?/2", "# ?/4", "# ?/8", "# ??/16", "# ?/10", "# ??/100"];
const HORIZONTAL: [(&str, HAlign); 7] = [
    ("General", HAlign::General),
    ("Izquierda", HAlign::Left),
    ("Centro", HAlign::Center),
    ("Derecha", HAlign::Right),
    ("Rellenar", HAlign::Fill),
    ("Justificar", HAlign::Justify),
    ("Centrar en la selección", HAlign::CenterContinuous),
];
const VERTICAL: [(&str, VAlign); 3] = [("Arriba", VAlign::Top), ("Centro", VAlign::Center), ("Abajo", VAlign::Bottom)];
const STROKES: [(&str, Stroke); 13] = [
    ("Fino", Stroke::Thin), ("Medio", Stroke::Medium), ("Grueso", Stroke::Thick), ("Doble", Stroke::Double), ("Puntos", Stroke::Points), ("Rayas", Stroke::Dashed),
    ("Muy fino", Stroke::Hair),
    ("Raya y punto", Stroke::DashDot),
    ("Raya y dos puntos", Stroke::DashDotDot),
    ("Rayas gruesas", Stroke::MediumDashed),
    ("Raya y punto gruesos", Stroke::MediumDashDot),
    ("Raya y dos puntos gruesos", Stroke::MediumDashDotDot),
    ("Raya y punto inclinados", Stroke::SlantDashDot),
];
/// The second is double and the third of accounting.
const UNDERLINES: [(&str, bool, bool); 5] = [("Ninguno", false, false), ("Simple", false, false), ("Doble", true, false), ("Contable", false, true), ("Contable doble", true, true)];
const SIDES: [&str; 8] = ["Izquierda", "Derecha", "Arriba", "Abajo", "Diagonal ↘", "Diagonal ↗", "Interior horizontal", "Interior vertical"];
const POSITIONS: [&str; 3] = ["Normal", "Superíndice", "Subíndice"];

// Fields.
const DECIMALS: u8 = 1;
const CODE: u8 = 2;
const INDENT: u8 = 3;
const ROTATION: u8 = 4;
const SIZE: u8 = 5;
const FONT: u8 = 6;
const LEADING: u8 = 7;

/// Everything the dialog lets you choose. Compared with how it was so only what was touched changes.
#[derive(Clone, PartialEq)]
struct Values {
    category: usize,
    /// Digits that the whole part always has.
    leading: usize,
    thousands: bool,
    negatives: usize,
    currency: usize,
    date: usize,
    time: usize,
    fraction: usize,
    h_align: usize,
    v_align: usize,
    wrap_text: bool,
    shrink: bool,
    grouping: bool,
    bold: bool,
    italic: bool,
    underline: usize,
    strike: bool,
    position: usize,
    color: Option<u32>,
    sides: [Option<(Stroke, u32)>; 8],
    fill: Option<u32>,
    /// A pattern or a gradient instead of that colour.
    fancy: Option<Fancy>,
    locked: bool,
    hidden: bool,
}
/// The ways of filling a cell.
const FILLS: [&str; 3] = ["Un solo color", "Trama", "Degradado"];
/// Name of each one of `PATTERNS`.
const PATTERN_NAMES: [&str; PATTERNS.len()] = [
    "Gris al 75 %", "Gris al 50 %", "Gris al 25 %", "Gris al 12,5 %", "Gris al 6,25 %", "Franjas horizontales", "Franjas verticales", "Franjas hacia abajo", "Franjas hacia arriba", "Cuadros", "Cruces gruesas",
    "Líneas horizontales", "Líneas verticales", "Líneas hacia abajo", "Líneas hacia arriba", "trama::Cuadrícula", "Cruces finas",
];
/// Where a gradient goes: its degrees, or the rectangle it comes out of.
const WAYS: [(&str, f32, Option<[f32; 4]>); 11] = [
    ("De arriba abajo", 90., None), ("De abajo arriba", 270., None), ("De izquierda a derecha", 0., None), ("De derecha a izquierda", 180., None),
    ("Diagonal hacia abajo", 45., None), ("Diagonal hacia arriba", 315., None), ("Desde el centro", 0., Some([0.5; 4])),
    ("Desde la esquina superior izquierda", 0., Some([0.; 4])), ("Desde la esquina superior derecha", 0., Some([1., 0., 1., 0.])), ("Desde la esquina inferior izquierda", 0., Some([0., 1., 0., 1.])), ("Desde la esquina inferior derecha", 0., Some([1.; 4])),
];
/// Which of those a gradient has. `None`: another one, that stays until one is chosen.
fn way(degrees: f32, from: Option<[f32; 4]>) -> Option<usize> {
    WAYS.iter().position(|w| w.2 == from && (from.is_some() || w.1 == degrees))
}

pub(in super::super) struct Format {
    sheet: usize,
    range: Range,
    page: usize,
    v: Values,
    before: Values,
    /// Fields as they were on opening.
    fields0: Vec<(u8, String)>,
    touched: [bool; 8],
    /// Those that were there and only take another line, or another colour.
    lined: [[bool; 2]; 8],
    stroke: usize,
    border_color: u32,
    code0: String,
    /// Cell value for the preview.
    value: Option<f64>,
    text: String,
    /// The codes that the book already has, and the usual ones.
    used: Vec<String>,
    f1904: bool,
}

/// The whole part of a number with at least those digits.
fn whole_part(leading: usize, thousands: bool) -> String {
    let n = leading.min(15);
    if !thousands {
        return if n == 0 { "#".into() } else { "0".repeat(n) };
    }
    let total = n.max(4);
    let mut s = String::new();
    for i in 0..total {
        if i > 0 && (total - i) % 3 == 0 {
            s.push(',');
        }
        s.push(if total - i > n { '#' } else { '0' });
    }
    s
}
/// Codes that are always there to start from, after those of the book.
const USUAL: [&str; 21] = ["General", "0", "0.00", "#,##0", "#,##0.00", "#,##0;[Red]-#,##0", "#,##0.00;[Red]-#,##0.00", "0%", "0.00%", "0.00E+00", "# ?/?", "00000", "dd/mm/yyyy", "d-mmm-yy", "mmm-yy", "dddd", "dd/mm/yyyy hh:mm", "hh:mm", "[h]:mm", "mm:ss", "@"];
/// A code as the language writes it: `dd/mm/aaaa`.
fn local(code: &str) -> String {
    ooxml::format_local::to_local(code, ooxml::regional::current())
}
/// Format code with those options.
fn generate(v: &Values, dec: usize, own: &str) -> String {
    let d = if dec > 0 { format!(".{}", "0".repeat(dec.min(15))) } else { String::new() };
    let num = format!("{}{d}", whole_part(v.leading, v.thousands));
    let negatives = |p: &str| match v.negatives {
        1 => format!("{p};[Red]\\-{p}"),
        2 => format!("{p}_);\\({p}\\)"),
        3 => format!("{p}_);[Red]\\({p}\\)"),
        _ => p.to_string(),
    };
    match v.category {
        1 => negatives(&num),
        2 => {
            let p = format!("#,##0{d}");
            let (before, after) = symbol(v.currency);
            let p = format!("{before}{p}{after}");
            if v.negatives % 2 == 1 { format!("{p};[Red]\\-{p}") } else { p }
        }
        3 => {
            let q = "?".repeat(dec.min(15));
            let (a, b) = symbol(v.currency);
            let zero = if dec > 0 { format!("\"-\"{q}") } else { "\"-\"".into() };
            format!("_-{a}* #,##0{d}{b}_-;\\-{a}* #,##0{d}{b}_-;_-{a}* {zero}{b}_-;_-@_-")
        }
        4 => dates()[v.date % DATES.len()].into(),
        5 => hours()[v.time % hours().len()].into(),
        6 => format!("0{d}%"),
        7 => FRACTIONS[v.fraction % FRACTIONS.len()].into(),
        8 => format!("0{d}E+00"),
        9 => "@".into(),
        10 => own.to_string(),
        _ => "General".into(),
    }
}

/// Recognises a code among the ones the dialog can build. Returns the options and the decimals.
fn recognise(code: &str, base: &Values) -> Option<(Values, usize)> {
    let mut v = base.clone();
    let code = &plain(code);
    for cat in 0..10 {
        v.category = cat;
        let (decs, other_ones): (std::ops::RangeInclusive<usize>, usize) = match cat {
            1 => (0..=10, 8 * 11),
            2 => (0..=10, 2 * CURRENCIES.len()),
            3 => (0..=10, CURRENCIES.len()),
            4 => (0..=0, DATES.len()),
            5 => (0..=0, hours().len()),
            6 | 8 => (0..=10, 1),
            7 => (0..=0, FRACTIONS.len()),
            _ => (0..=0, 1),
        };
        for d in decs {
            for k in 0..other_ones {
                match cat {
                    // One digit first, which is the usual.
                    1 => (v.leading, v.thousands, v.negatives) = ((k / 8 + 1) % 11, k / 4 % 2 == 1, k % 4),
                    2 => (v.currency, v.negatives) = (k / 2, k % 2),
                    3 => v.currency = k,
                    4 => v.date = k,
                    5 => v.time = k,
                    7 => v.fraction = k,
                    _ => {}
                }
                if cat != 1 {
                    v.leading = 1;
                }
                if generate(&v, d, "").eq_ignore_ascii_case(code) {
                    return Some((v, d));
                }
            }
        }
    }
    None
}

fn kind_of(f: &Option<Fancy>) -> usize {
    match f {
        None => 0,
        Some(Fancy::Pattern { .. }) => 1,
        Some(Fancy::Gradient { .. }) => 2,
    }
}

impl Format {
    fn code(&self, c: &HashMap<u8, TextField>) -> String {
        let dec = c.get(&DECIMALS).and_then(|x| number(&x.text)).unwrap_or(0.).clamp(0., 15.) as usize;
        let leading = c.get(&LEADING).and_then(|x| number(&x.text)).unwrap_or(1.).clamp(0., 15.) as usize;
        // What nobody has touched stays as the file has it.
        let typed = c.get(&CODE).map_or("", |x| x.text.as_str());
        let own = match [&self.code0].into_iter().chain(&self.used).find(|x| typed == local(x)) {
            Some(x) => x.clone(),
            None => ooxml::format_local::from_shown(typed, ooxml::regional::current()),
        };
        generate(&Values { leading, ..self.v.clone() }, dec, &own)
    }
    fn sample(&self, c: &HashMap<u8, TextField>, text: Option<String>) -> Box<Preview> {
        let v = &self.v;
        let size = c.get(&SIZE).and_then(|x| number(&x.text)).unwrap_or(11.).clamp(1., 409.) as f32;
        Box::new(Preview {
            width: 300.,
            gradient: None,
            height: 64.,
            text: text.unwrap_or_else(|| if self.text.is_empty() { "AaBbYyZz".into() } else { self.text.clone() }),
            font: c.get(&FONT).map(|x| x.text.trim().to_string()).unwrap_or_default(),
            size,
            bold: v.bold,
            italic: v.italic,
            underline: v.underline > 0,
            double: UNDERLINES[v.underline % 5].1,
            strike: v.strike,
            color: v.color,
            fill: v.fill,
            fancy: v.fancy.clone(),
            align: match HORIZONTAL[v.h_align % 7].1 {
                HAlign::Center | HAlign::CenterContinuous => 1,
                HAlign::Right => 2,
                _ => 0,
            },
            rotation: if v.grouping { 0. } else { c.get(&ROTATION).and_then(|x| number(&x.text)).unwrap_or(0.).clamp(-90., 90.) as f32 },
            indent: c.get(&INDENT).and_then(|x| number(&x.text)).unwrap_or(0.).clamp(0., 15.) as f32 * 9.,
            borders: [v.sides[0], v.sides[1], v.sides[2], v.sides[3], v.sides[4], v.sides[5]],
            interior: [v.sides[6], v.sides[7]],
        })
    }
    fn multiple(&self) -> bool {
        (self.range.f0, self.range.c0) != (self.range.f1, self.range.c1)
    }
    fn preview(&self, c: &HashMap<u8, TextField>) -> String {
        let k = Code::parse(&self.code(c));
        let v = match (self.value, self.v.category) {
            (Some(x), _) => x,
            (None, 4 | 5) => ::spreadsheet::eval::today(self.f1904) + 0.5625,
            (None, 7) => 1.25,
            (None, 6) => 0.1234,
            (None, _) if !self.text.is_empty() => return k.text(&self.text).text,
            _ => -1234.5678,
        };
        k.number(v, self.f1904).text
    }
    fn rows_of(&self, c: &HashMap<u8, TextField>) -> Vec<Vec<Control>> {
        let v = &self.v;
        let mut f = vec![vec![Control::Tabs { id: 0, options: PAGES.to_vec(), selected: self.page }]];
        let rot = |s: &str| Control::Label(s.into());
        let bbox = |id: u8, s: &str, on: bool| Control::Checkbox { id, text: s.into(), on };
        let list = |id: u8, width: f32, v: &[&str], e: usize| Control::Dropdown { id, width, options: v.iter().map(|s| s.to_string()).collect(), selected: e };
        match self.page {
            0 => {
                let mut right: Vec<Vec<Control>> = vec![];
                let dec = || vec![rot("Decimales"), Control::TextField { id: DECIMALS, width: 60. }];
                match v.category {
                    1 => {
                        right.push(dec());
                        right.push(vec![rot("Cifras enteras como mínimo"), Control::TextField { id: LEADING, width: 60. }]);
                        right.push(vec![bbox(11, "Separador de miles", v.thousands)]);
                        right.push(vec![rot("Negativos"), Control::Dropdown { id: 12, width: 170., options: NEGATIVES.iter().map(|s| crate::regional::sample(crate::lang::tr(s))).collect(), selected: v.negatives }]);
                    }
                    2 => {
                        right.push(dec());
                        right.push(vec![rot("Símbolo"), list(13, 120., &CURRENCIES, v.currency)]);
                        right.push(vec![bbox(11, "Negativos en rojo", v.negatives % 2 == 1)]);
                    }
                    3 => {
                        right.push(dec());
                        right.push(vec![rot("Símbolo"), list(13, 120., &CURRENCIES, v.currency)]);
                    }
                    4 | 5 | 7 => {
                        let (id, lv, e): (u8, &[&str], usize) = match v.category {
                            4 => (14, dates(), v.date),
                            5 => (15, hours(), v.time),
                            _ => (16, &FRACTIONS, v.fraction),
                        };
                        let x = if v.category == 7 { 1.25 } else { self.value.filter(|x| *x >= 0.).unwrap_or_else(|| ::spreadsheet::eval::today(self.f1904) + 0.5625) };
                        let ops = lv.iter().map(|k| Code::parse(k).number(x, self.f1904).text).collect();
                        right.push(vec![Control::List { id, width: 300., rows: 7, options: ops, selected: e }]);
                    }
                    6 | 8 => right.push(dec()),
                    10 => {
                        right.push(vec![rot("Código")]);
                        right.push(vec![Control::TextField { id: CODE, width: 300. }]);
                        if !self.used.is_empty() {
                            let now = c.get(&CODE).and_then(|t| self.used.iter().position(|x| local(x) == t.text));
                            right.push(vec![rot("Los que usa el libro y los más usados")]);
                            right.push(vec![Control::List { id: 17, width: 300., rows: 7, options: self.used.iter().map(|x| local(x)).collect(), selected: now.unwrap_or(0) }]);
                        }
                    }
                    _ => {}
                }
                let preview = self.preview(c);
                right.insert(0, vec![Control::Preview(Box::new(Preview { width: 340., height: 44., text: preview, font: "Carlito".into(), size: 11., align: 2, ..Default::default() }))]);
                f.push(vec![Control::List { id: 10, width: 160., rows: 11, options: CATEGORIES.iter().map(|s| s.to_string()).collect(), selected: v.category }, Control::Column(340., right)]);
                if v.category != 10 {
                    f.push(vec![Control::Muted(trf!("Código: {}", local(&self.code(c))))]);
                }
            }
            1 => {
                f.push(vec![rot("Horizontal"), list(20, 210., &HORIZONTAL.map(|x| x.0), v.h_align), rot("Sangría"), Control::TextField { id: INDENT, width: 50. }]);
                f.push(vec![rot("Vertical    "), list(21, 210., &VERTICAL.map(|x| x.0), v.v_align)]);
                f.push(vec![bbox(22, "Ajustar texto", v.wrap_text), bbox(23, "Reducir hasta ajustar", v.shrink)]);
                f.push(vec![rot("Girar (grados, de -90 a 90)"), Control::TextField { id: ROTATION, width: 60. }, bbox(24, "Texto apilado", v.grouping)]);
                let mut p = self.sample(c, None);
                p.height = 110.;
                f.push(vec![Control::Preview(p)]);
            }
            2 => {
                f.push(vec![rot("Fuente"), Control::Combo { id: FONT, width: 240., kind: picker::Kind::Font }, rot("Tamaño"), Control::Combo { id: SIZE, width: 76., kind: picker::Kind::Size }]);
                f.push(vec![bbox(31, "Negrita", v.bold), bbox(32, "Cursiva", v.italic), bbox(34, "Tachado", v.strike), rot("Color"), Control::Color { id: 36, color: v.color }]);
                f.push(vec![rot("Subrayado"), list(33, 150., &UNDERLINES.map(|x| x.0), v.underline), rot("Posición"), list(35, 130., &POSITIONS, v.position)]);
                f.push(vec![Control::Preview(self.sample(c, None))]);
            }
            3 => {
                let mut b = vec![Control::Button { id: 50, text: "Ninguno".into() }, Control::Button { id: 51, text: "Contorno".into() }];
                if self.multiple() {
                    b.push(Control::Button { id: 52, text: "Interior".into() });
                }
                b.push(Control::Button { id: 53, text: "Todos".into() });
                f.push(b);
                let n = if self.multiple() { 8 } else { 6 };
                for para in (0..n).collect::<Vec<_>>().chunks(2) {
                    f.push(para.iter().map(|i| bbox(40 + *i as u8, SIDES[*i], v.sides[*i].is_some())).collect());
                }
                f.push(vec![rot("Línea"), list(48, 200., &STROKES.map(|x| x.0), self.stroke), rot("Color"), Control::Color { id: 49, color: Some(self.border_color) }]);
                f.push(vec![Control::Preview(self.sample(c, Some(String::new())))]);
            }
            4 => {
                f.push(vec![rot("Relleno"), list(61, 170., &FILLS, kind_of(&v.fancy))]);
                let two = |a: &str, b: &str, c: [u32; 2]| vec![rot(a), Control::Color { id: 63, color: Some(c[0]) }, rot(b), Control::Color { id: 64, color: Some(c[1]) }];
                match &v.fancy {
                    None => f.push(vec![rot("Color de fondo"), Control::Color { id: 60, color: v.fill }]),
                    Some(Fancy::Pattern { kind, front, back }) => {
                        f.push(vec![rot("Trama"), list(62, 210., &PATTERN_NAMES, PATTERNS.iter().position(|k| k.0 == *kind).unwrap_or(0))]);
                        f.push(two("Color de la trama", "Color de fondo", [*front, *back]));
                    }
                    Some(Fancy::Gradient { degrees, from, stops }) => {
                        let now = way(*degrees, *from);
                        let mut names: Vec<&str> = WAYS.iter().map(|w| w.0).collect();
                        if now.is_none() {
                            names.push("El que tiene");
                        }
                        f.push(vec![rot("Sentido"), list(65, 260., &names, now.unwrap_or(WAYS.len()))]);
                        f.push(two("Primer color", "Último color", [stops[0].1, stops[stops.len() - 1].1]));
                    }
                }
                f.push(vec![Control::Preview(self.sample(c, None))]);
            }
            _ => {
                f.push(vec![bbox(70, "Bloqueada", v.locked)]);
                f.push(vec![bbox(71, "Ocultar la fórmula", v.hidden)]);
                f.push(vec![Control::Muted("Solo tiene efecto cuando la hoja está protegida.".into())]);
            }
        }
        f
    }
}

impl App {
    /// Opens the dialog with the format of the active cell.
    /// The format of the cells, at one of its pages.
    pub(in super::super) fn open_format(&mut self, page: usize) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, range, (f, c))) = self.active() else { return };
        let Some(vh) = self.sheet_view() else { return };
        let Some(h) = vh.sheet() else { return };
        let l = &vh.workbook;
        let est = l.styles.style(h.style(f, c)).clone();
        let fu = l.styles.font(&est).clone();
        let b = l.styles.border(&est).clone();
        let code0 = l.styles.format(h.style(f, c)).local_code().to_string();
        // A file without a styles part has no code at all: that is General.
        let code0 = if code0.trim().is_empty() { "General".to_string() } else { code0 };
        let (value, text) = match h.cell(f, c) {
            Some(x) if x.kind == ::spreadsheet::Kind::Num => (l.number(x), String::new()),
            Some(x) if matches!(x.kind, ::spreadsheet::Kind::SharedStr | ::spreadsheet::Kind::Inline) => (None, l.raw(&h, x).chars().take(60).collect()),
            _ => (None, String::new()),
        };
        let multiple = (range.f0, range.c0) != (range.f1, range.c1);
        let mut v = Values {
            category: 0,
            leading: 1,
            thousands: true,
            negatives: 0,
            currency: 0,
            date: 0,
            time: 0,
            fraction: 0,
            h_align: HORIZONTAL.iter().position(|x| x.1 == est.h).unwrap_or(0),
            v_align: VERTICAL.iter().position(|x| x.1 == est.v).unwrap_or(2),
            wrap_text: est.wrap_text,
            shrink: est.shrink,
            grouping: est.rotation == 255,
            bold: fu.bold,
            italic: fu.italic,
            underline: if fu.underline { UNDERLINES.iter().rposition(|x| (x.1, x.2) == (fu.double, fu.accounting)).unwrap_or(1) } else { 0 },
            strike: fu.strike,
            position: match fu.position {
                1 => 1,
                -1 => 2,
                _ => 0,
            },
            color: fu.color,
            sides: [b.left, b.right, b.up, b.bottom, b.diag.filter(|_| b.diag_down), b.diag.filter(|_| b.diag_up), None, None],
            fill: est.fill,
            fancy: est.fancy.as_deref().cloned(),
            locked: !est.unlocked,
            hidden: est.hidden,
        };
        if multiple {
            // The inner ones, as the active cell sees them along its bottom and right edges.
            v.sides[6] = b.bottom;
            v.sides[7] = b.right;
        }
        let mut used = l.styles.codes();
        let more: Vec<String> = USUAL.iter().filter(|c| !used.iter().any(|x| local(x) == local(c))).map(|c| c.to_string()).collect();
        used.extend(more);
        let mut dec = 2;
        match recognise(&code0, &v) {
            Some((x, d)) => {
                v = x;
                dec = d.max(if v.category == 0 { 2 } else { 0 });
            }
            None => v.category = 10,
        }
        let rotation = if est.rotation == 255 { 0 } else { est.rotation };
        let fields = vec![
            (DECIMALS, dec.to_string()),
            (CODE, local(&code0)),
            (INDENT, est.indent.to_string()),
            (ROTATION, rotation.to_string()),
            (SIZE, crate::regional::decimal(format!("{}", fu.size))),
            (FONT, fu.name.clone()),
            (LEADING, v.leading.to_string()),
        ];
        let stroke = v.sides.iter().flatten().next().map_or(0, |x| STROKES.iter().position(|t| t.1 == x.0).unwrap_or(0));
        let border_color = v.sides.iter().flatten().next().map_or(0, |x| x.1);
        let fmt = Format { sheet, range, page, before: v.clone(), v, fields0: fields.clone(), touched: [false; 8], lined: [[false; 2]; 8], stroke, border_color, code0, value, text, used, f1904: l.f1904 };
        self.open_dialog(Box::new(fmt), fields, 10);
    }
}

impl Content for Format {
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            DECIMALS | LEADING | INDENT => (0., 15.),
            ROTATION => (-90., 90.),
            _ => return None,
        })
    }
    fn title(&self) -> String {
        "Formato de celdas".into()
    }
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            10 => "Categoría",
            14..=16 => "Tipo",
            _ => "",
        }
    }
    fn width(&self) -> f32 {
        560.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        self.rows_of(&d.fields)
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let (old_cat, cat, code) = self.change(d, a);
        if cat != old_cat {
            if cat == 10 {
                // What was there, to adjust it.
                d.set(CODE, &local(&code));
            }
            if matches!(cat, 1 | 2 | 3 | 6 | 8) && d.text(DECIMALS).trim().is_empty() {
                d.set(DECIMALS, "2");
            }
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        accept(app, self, d)
    }
}
impl Format {
/// Returns the old and new category, and the code that was there.
fn change(&mut self, d: &mut Dialog, a: Act) -> (usize, usize, String) {
    let f = self;
    let old_cat = f.v.category;
    let code = f.code(&d.fields);
    let v = &mut f.v;
    match a {
        Act::Choose(0, i) => f.page = i as usize % PAGES.len(),
        Act::Choose(10, i) => v.category = i as usize % CATEGORIES.len(),
        Act::Toggle(11) if v.category == 2 => v.negatives = if v.negatives % 2 == 1 { 0 } else { 1 },
        Act::Toggle(11) => v.thousands = !v.thousands,
        Act::Choose(12, i) => v.negatives = i as usize,
        Act::Choose(13, i) => v.currency = i as usize,
        Act::Choose(14, i) => v.date = i as usize,
        Act::Choose(15, i) => v.time = i as usize,
        Act::Choose(16, i) => v.fraction = i as usize,
        Act::Choose(17, i) => {
            if let Some(c) = f.used.get(i as usize) {
                d.set(CODE, &local(c));
            }
        }
        Act::Choose(20, i) => v.h_align = i as usize % HORIZONTAL.len(),
        Act::Choose(21, i) => v.v_align = i as usize % VERTICAL.len(),
        Act::Toggle(22) => v.wrap_text = !v.wrap_text,
        Act::Toggle(23) => v.shrink = !v.shrink,
        Act::Toggle(24) => v.grouping = !v.grouping,
        Act::Toggle(31) => v.bold = !v.bold,
        Act::Toggle(32) => v.italic = !v.italic,
        Act::Choose(33, i) => v.underline = i as usize % UNDERLINES.len(),
        Act::Toggle(34) => v.strike = !v.strike,
        Act::Choose(35, i) => v.position = i as usize % 3,
        Act::Color(36, c) => v.color = c,
        Act::Toggle(k @ 40..=47) => {
            let i = (k - 40) as usize;
            v.sides[i] = if v.sides[i].is_some() { None } else { Some((STROKES[f.stroke].1, f.border_color)) };
            f.touched[i] = true;
        }
        Act::Choose(48, _) | Act::Color(49, Some(_)) => {
            if let Act::Choose(_, i) = a {
                f.stroke = i as usize % STROKES.len();
            }
            if let Act::Color(_, Some(c)) = a {
                f.border_color = c;
            }
            // Lines set here take the new stroke and colour; those that were there, only what is chosen.
            let t = (STROKES[f.stroke].1, f.border_color);
            let which = matches!(a, Act::Color(..)) as usize;
            for (i, l) in v.sides.iter_mut().enumerate() {
                let Some(l) = l else { continue };
                if f.touched[i] {
                    *l = t;
                    continue;
                }
                *l = if which == 0 { (t.0, l.1) } else { (l.0, t.1) };
                f.lined[i][which] = true;
            }
        }
        Act::Button(k @ 50..=53) => {
            let t = Some((STROKES[f.stroke].1, f.border_color));
            let multiple = (f.range.f0, f.range.c0) != (f.range.f1, f.range.c1);
            for i in 0..8 {
                let interior = i >= 6;
                if interior && !multiple {
                    continue;
                }
                let set = match k {
                    50 => Some(false),
                    51 => (i < 4).then_some(true),
                    52 => interior.then_some(true),
                    _ => (i < 4 || interior).then_some(true),
                };
                if let Some(p) = set {
                    v.sides[i] = if p { t } else { None };
                    f.touched[i] = true;
                }
            }
        }
        Act::Color(60, c) => v.fill = c,
        Act::Choose(61, i) if i as usize != kind_of(&v.fancy) => {
            // What it had is what the new one begins with.
            let had = match &v.fancy {
                Some(Fancy::Pattern { front, back, .. }) => [*front, *back],
                Some(Fancy::Gradient { stops, .. }) => [stops[stops.len() - 1].1, stops[0].1],
                None => [v.fill.unwrap_or(0x4472C4), 0xFFFFFF],
            };
            v.fancy = match i {
                1 => Some(Fancy::Pattern { kind: PATTERNS[13].0, front: had[0], back: had[1] }),
                2 => Some(Fancy::Gradient { degrees: WAYS[0].1, from: None, stops: vec![(0., had[1]), (1., had[0])] }),
                _ => None,
            };
            if v.fancy.is_none() {
                v.fill = Some(had[0]);
            }
        }
        Act::Choose(62, i) => {
            if let Some(Fancy::Pattern { kind, .. }) = &mut v.fancy {
                *kind = PATTERNS[i as usize % PATTERNS.len()].0;
            }
        }
        Act::Choose(65, i) => {
            if let (Some(Fancy::Gradient { degrees, from, .. }), Some(w)) = (&mut v.fancy, WAYS.get(i as usize)) {
                (*degrees, *from) = (w.1, w.2);
            }
        }
        Act::Color(k @ (63 | 64), Some(c)) => match &mut v.fancy {
            Some(Fancy::Pattern { front, back, .. }) => *(if k == 63 { front } else { back }) = c,
            Some(Fancy::Gradient { stops, .. }) => {
                let n = if k == 63 { 0 } else { stops.len() - 1 };
                stops[n].1 = c;
            }
            None => {}
        },
        Act::Toggle(70) => v.locked = !v.locked,
        Act::Toggle(71) => v.hidden = !v.hidden,
        _ => {}
    }
    (old_cat, f.v.category, code)
}
}

fn accept(app: &mut App, f: &Format, d: &Dialog) -> Result<(), String> {
    let (v, a) = (&f.v, &f.before);
    let mut x: Vec<Restyle> = vec![];
    let field = |id: u8| d.text(id).trim().to_string();
    let is_modified = |id: u8| f.fields0.iter().find(|c| c.0 == id).is_none_or(|c| c.1.trim() != field(id));
    // What is not a number is not taken for a zero.
    let places = |id: u8| !is_modified(id) || number(&field(id)).is_some_and(|n| n.fract() == 0. && (0. ..=15.).contains(&n));
    if matches!(v.category, 1 | 2 | 3 | 6 | 8) && !places(DECIMALS) {
        return Err("Los decimales van de 0 a 15".into());
    }
    if v.category == 1 && !places(LEADING) {
        return Err("Las cifras enteras van de 0 a 15".into());
    }
    let code = f.code(&d.fields);
    if v.category == 10 && code.trim().is_empty() {
        return Err("Escribe un código de formato".into());
    }
    if Code::parse(&code).unknown {
        return Err("Ese código de formato no se entiende".into());
    }
    if code != f.code0 && (v.category != a.category || is_modified(DECIMALS) || is_modified(LEADING) || is_modified(CODE) || v != a) {
        x.push(Restyle::Format(code));
    }
    if v.h_align != a.h_align {
        x.push(Restyle::HAlign(HORIZONTAL[v.h_align % 7].1));
    }
    if v.v_align != a.v_align {
        x.push(Restyle::VAlign(VERTICAL[v.v_align % 3].1));
    }
    if is_modified(INDENT) {
        let n = number(&field(INDENT)).filter(|n| (0. ..=250.).contains(n)).ok_or("La sangría va de 0 a 250")?;
        x.push(Restyle::Indent(whole(n)? as u32));
    }
    if v.wrap_text != a.wrap_text {
        x.push(Restyle::Fit(v.wrap_text));
    }
    if v.shrink != a.shrink {
        x.push(Restyle::Shrink(v.shrink));
    }
    if v.grouping != a.grouping || is_modified(ROTATION) {
        let g = number(&field(ROTATION)).filter(|n| (-90. ..=90.).contains(n)).ok_or("El giro va de -90 a 90 grados")?;
        x.push(Restyle::Rotation(if v.grouping { 255 } else { whole(g)? as i16 }));
    }
    if is_modified(FONT) && !field(FONT).is_empty() {
        x.push(Restyle::Font(field(FONT)));
    }
    if is_modified(SIZE) {
        let t = number(&field(SIZE)).filter(|n| (1. ..=409.).contains(n)).ok_or("El tamaño va de 1 a 409 puntos")?;
        x.push(Restyle::Size(t as f32));
    }
    for (s, b, k) in [(v.bold, a.bold, Restyle::Bold as fn(bool) -> Restyle), (v.italic, a.italic, Restyle::Italic), (v.strike, a.strike, Restyle::Strike)] {
        if s != b {
            x.push(k(s));
        }
    }
    if v.underline != a.underline {
        let (_, double, accounting) = UNDERLINES[v.underline % 5];
        x.push(if v.underline < 2 { Restyle::Underline(v.underline == 1) } else { Restyle::Underlined { double, accounting } });
    }
    if v.position != a.position {
        x.push(Restyle::Position([0, 1, -1][v.position % 3]));
    }
    if v.color != a.color {
        x.push(Restyle::Color(v.color));
    }
    match &v.fancy {
        Some(f) if v.fancy != a.fancy => x.push(Restyle::Fancy(f.clone())),
        None if v.fill != a.fill || a.fancy.is_some() => x.push(Restyle::Fill(v.fill)),
        _ => {}
    }
    if v.locked != a.locked {
        x.push(Restyle::Locked(v.locked));
    }
    if v.hidden != a.hidden {
        x.push(Restyle::HideFormula(v.hidden));
    }
    let (r, sides, touched, lined) = (f.range, v.sides, f.touched, f.lined);
    if x.is_empty() && !touched.contains(&true) && !lined.as_flattened().contains(&true) {
        return Ok(());
    }
    let ranges = Some(app.ranges()).filter(|v| v.len() > 1).unwrap_or_else(|| vec![r]);
    let all = ranges.clone();
    let what = move |n: usize, fi: u32, c: u32| {
        let r = all[n];
        let mut y = x.clone();
        // Each side of the cell is the outline one or the inner one, depending on where it is.
        let side = |border: bool, ext: usize, int: usize| if border { ext } else { int };
        for (l, k) in [
            (BorderSide::Left, side(c == r.c0, 0, 7)),
            (BorderSide::Right, side(c == r.c1, 1, 7)),
            (BorderSide::Up, side(fi == r.f0, 2, 6)),
            (BorderSide::Down, side(fi == r.f1, 3, 6)),
            (BorderSide::DiagDown, 4),
            (BorderSide::DiagUp, 5),
        ] {
            if touched[k] {
                y.push(Restyle::Border(l, sides[k]));
            } else if let (Some(t), [line, color]) = (sides[k], lined[k]) {
                // Not every cell has it: those without stay without.
                if line || color {
                    y.push(Restyle::BorderLine(l, line.then_some(t.0), color.then_some(t.1)));
                }
            }
        }
        y
    };
    let sheet = f.sheet;
    let cells = app.cells_in(&ranges);
    app.dialog_apart(cells, move |e, l| e.style_many(l, sheet, &ranges, &what), |_, _| ()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognised_codes() {
        let base = Values {
            category: 0,
            leading: 1,
            thousands: false,
            negatives: 0,
            currency: 0,
            date: 0,
            time: 0,
            fraction: 0,
            h_align: 0,
            v_align: 2,
            wrap_text: false,
            shrink: false,
            grouping: false,
            bold: false,
            italic: false,
            underline: 0,
            strike: false,
            position: 0,
            color: None,
            sides: [None; 8],
            fill: None,
            fancy: None,
            locked: true,
            hidden: false,
        };
        // The ones from the format bar come with their category.
        for (k, cat) in [("General", 0), ("#,##0.00", 1), ("#,##0", 1), ("#,##0.00\\ \"€\"", 2), ("0.00%", 6), ("dd/mm/yyyy", 4), ("h:mm", 5), ("@", 9), ("0.00E+00", 8), ("# ?/?", 7)] {
            assert_eq!(recognise(k, &base).map(|x| x.0.category), Some(cat), "{k}");
        }
        let c = super::super::super::sheet::FORMATS[4].1;
        let (v, d) = recognise(c, &base).unwrap();
        assert_eq!((v.category, d, v.currency), (3, 2, 0));
        assert!(recognise("0.0\" kg\"", &base).is_none());
        for (k, cat, currency, leading) in [("00000", 1, 0, 5), ("#", 1, 0, 0), ("00,000.0", 1, 0, 5), ("#,##0.00\\ [$€-C0A]", 2, 0, 1), ("[$$-409]#,##0.00", 2, 1, 1), ("\"R$\"\\ #,##0.00", 2, 6, 1), ("#,##0 \"kr\"", 2, 7, 1)] {
            let v = recognise(k, &base).unwrap_or_else(|| panic!("{k}")).0;
            assert_eq!((v.category, v.currency, v.leading), (cat, currency, leading), "{k}");
        }
        assert!(recognise("[$-F800]dddd, mmmm dd, yyyy", &base).is_none() && recognise("[$", &base).is_none());
        let mut v = base.clone();
        (v.category, v.thousands, v.negatives) = (1, true, 1);
        assert_eq!(generate(&v, 1, ""), "#,##0.0;[Red]\\-#,##0.0");
    }
    #[test]
    fn digits_lines_and_underlines_from_the_dialog() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.app.paste("123\t4\n");
        b.paint();
        b.a("A1");
        let act = |b: &mut crate::ui::tests::Bench, a: Act| {
            b.app.dialog_action(a);
            b.paint();
        };
        let look = |b: &mut crate::ui::tests::Bench| {
            let v = b.app.sheet_view().unwrap();
            let l = &v.workbook;
            let h = &l.sheets[0];
            let s = l.styles.style(h.style(0, 0));
            let f = l.styles.font(s);
            (l.visible(h, 0, 0), l.styles.border(s).bottom, (f.underline, f.double, f.accounting))
        };
        let before = look(&mut b);
        act(&mut b, Act::Open(Open::Format));
        act(&mut b, Act::Choose(10, 1));
        // What is not a number is said, and not taken for a zero.
        for (id, bad) in [(DECIMALS, "abc"), (DECIMALS, ""), (DECIMALS, "1,5"), (LEADING, "2 cm"), (LEADING, "99")] {
            let was = b.app.dialog.as_ref().unwrap().text(id).to_string();
            b.app.dialog.as_mut().unwrap().set(id, bad);
            act(&mut b, Act::Accept);
            assert!(b.app.dialog.is_some(), "{id} {bad}");
            b.app.dialog.as_mut().unwrap().set(id, &was);
        }
        b.app.dialog.as_mut().unwrap().set(LEADING, "5");
        b.app.dialog.as_mut().unwrap().set(DECIMALS, "0");
        act(&mut b, Act::Toggle(11));
        act(&mut b, Act::Choose(0, 2));
        act(&mut b, Act::Choose(33, 4));
        act(&mut b, Act::Choose(0, 3));
        act(&mut b, Act::Choose(48, 7));
        act(&mut b, Act::Toggle(43));
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none());
        let after = look(&mut b);
        assert_eq!(after, ("00123".into(), Some((Stroke::DashDot, 0)), (true, true, true)));
        b.app.make(Action::Undo);
        assert_eq!(look(&mut b), before);
        b.app.make(Action::Redo);
        // What it has is shown, and accepting without changes leaves it so.
        act(&mut b, Act::Open(Open::Format));
        assert_eq!((b.app.dialog.as_ref().unwrap().text(LEADING), b.app.dialog.as_ref().unwrap().text(DECIMALS)), ("5", "0"));
        act(&mut b, Act::Accept);
        assert_eq!(look(&mut b), after);
        // The code is there for another cell.
        b.a("B1");
        act(&mut b, Act::Open(Open::Format));
        act(&mut b, Act::Choose(10, 10));
        let used = b.app.sheet_view().unwrap().workbook.styles.codes();
        let i = used.iter().position(|c| c == "00000").unwrap();
        act(&mut b, Act::Choose(17, i as u16));
        act(&mut b, Act::Accept);
        let v = b.app.sheet_view().unwrap();
        assert_eq!(v.workbook.visible(&v.workbook.sheets[0], 0, 1), "00004");
    }
}
