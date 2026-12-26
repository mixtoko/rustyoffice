//! The options part of the Sort dialog: case sensitive, natural order, custom order (weekdays,
//! months) and direction (rows, or columns left to right).
use super::*;
use ::spreadsheet::sort_options::{By, SortKey, SortOptions};
use std::collections::HashMap;

const CASE: u8 = 20;
const NATURAL: u8 = 21;
const CUSTOM: u8 = 22;
const DIRECTION: u8 = 23;

/// The first of the controls of the keys: column and direction of each one.
pub(in super::super) const SORT_KEY: u8 = 100;

/// The colours of a key that sorts by them.
const COLORS: u8 = 120;
const COPY: u8 = 24;
const FORMATS: u8 = 26;
pub(super) const TO: u8 = 25;

/// Column (0 = none) and descending, for each key.
pub(in super::super) type Keys = [(usize, bool); KEYS];

/// A row for each key: `cols` starts with that of none, which the first key does not have.
pub(in super::super) fn key_rows(cols: &[String], keys: &Keys) -> Vec<Vec<Control>> {
    // Three, and one more each time the last one is used.
    let shown = (keys.iter().rposition(|k| k.0 > 0).map_or(0, |k| k + 2)).clamp(3, KEYS);
    let row = |(k, (c, desc)): (usize, &(usize, bool))| {
        let rot = ["Ordenar por  ", "Luego por      ", "Y luego por   "][k.min(2)];
        let (options, selected) = if k == 0 { (cols[1..].to_vec(), c.saturating_sub(1)) } else { (cols.to_vec(), *c) };
        vec![
            Control::Label(rot.into()),
            Control::Dropdown { id: SORT_KEY + k as u8 * 2, width: 180., options, selected },
            Control::Dropdown { id: SORT_KEY + 1 + k as u8 * 2, width: 130., options: vec!["Ascendente".into(), "Descendente".into()], selected: *desc as usize },
        ]
    };
    keys.iter().enumerate().take(shown).map(row).collect()
}
/// Applies a click on them; false if it is not one.
pub(in super::super) fn touch_key(keys: &mut Keys, a: &Act) -> bool {
    let Act::Choose(id, i) = a else { return false };
    let Some(k) = id.checked_sub(SORT_KEY).map(|k| k as usize).filter(|k| *k < 2 * KEYS) else { return false };
    if k % 2 == 0 {
        keys[k / 2].0 = if k == 0 { *i as usize + 1 } else { *i as usize };
    } else {
        keys[k / 2].1 = *i == 1;
    }
    true
}

/// Names of the rows, to sort columns by them: «Row 3», or the label in the first column.
pub(super) fn row_names(l: &::spreadsheet::Workbook, h: &Sheet, r: Range, labels: bool) -> Vec<String> {
    (r.f0..=r.f1)
        .take(MAX_COLUMNS)
        .map(|f| {
            let t = if labels { l.visible(h, f, r.c0) } else { String::new() };
            if t.trim().is_empty() { trf!("Fila {}", f + 1) } else { t.chars().take(30).collect() }
        })
        .collect()
}

pub(super) fn option_rows(o: &SortOptions) -> Vec<Vec<Control>> {
    let mut lists = vec!["(ninguno)".to_string()];
    lists.extend(::spreadsheet::fill::names());
    vec![
        vec![Control::Checkbox { id: CASE, text: "Distinguir mayúsculas y minúsculas".into(), on: o.case_sensitive }],
        vec![Control::Checkbox { id: NATURAL, text: "Orden natural (2 antes que 10)".into(), on: o.natural }],
        vec![Control::Checkbox { id: FORMATS, text: "El formato va con el contenido".into(), on: !o.still_formats }],
        vec![Control::Label("Orden personalizado ".into()), Control::Dropdown { id: CUSTOM, width: 290., options: lists, selected: o.custom.map_or(0, |i| i + 1) }],
        vec![
            Control::Label("Dirección                   ".into()),
            Control::Dropdown { id: DIRECTION, width: 290., options: vec!["De arriba abajo (filas)".into(), "De izquierda a derecha (columnas)".into()], selected: o.columns as usize },
        ],
    ]
}

/// Applies a click on the options. True when the direction changed, so the keys start again.
pub(super) fn touch(o: &mut SortOptions, a: Act) -> bool {
    match a {
        Act::Toggle(CASE) => o.case_sensitive = !o.case_sensitive,
        Act::Toggle(NATURAL) => o.natural = !o.natural,
        Act::Toggle(FORMATS) => o.still_formats = !o.still_formats,
        Act::Choose(CUSTOM, i) => o.custom = (i as usize).checked_sub(1),
        Act::Choose(DIRECTION, i) => {
            let columns = i == 1;
            let changed = columns != o.columns;
            o.columns = columns;
            return changed;
        }
        _ => {}
    }
    false
}

/// Backgrounds and letters of a column, or of a row.
type Shown = [Vec<Option<u32>>; 2];

pub(super) struct Sort {
    pub sheet: usize,
    pub range: Range,
    pub header: bool,
    /// Column names without and with the header.
    pub names: [Vec<String>; 2],
    pub keys: Keys,
    /// Options, and the row names for sorting left to right (without and with labels).
    pub options: SortOptions,
    pub rows: [Vec<String>; 2],
    /// For each key: by its backgrounds (0) or its letters (1), and which colour goes first.
    colors: [Option<(usize, usize)>; KEYS],
    /// The colours there are, by column or by row.
    shown: HashMap<u32, Shown>,
    /// Whether there may be some, that is known at once.
    may: HashMap<u32, [bool; 2]>,
    copy: bool,
}
impl Sort {
    pub fn new(sheet: usize, range: Range, header: bool, names: [Vec<String>; 2], rows: [Vec<String>; 2], col: usize) -> Self {
        let mut keys = [(0, false); KEYS];
        keys[0].0 = col + 1;
        Sort { sheet, range, header, names, keys, options: Default::default(), rows, colors: [None; KEYS], shown: Default::default(), may: Default::default(), copy: false }
    }
    /// The column or the row of a key.
    fn at(&self, k: usize) -> Option<u32> {
        let first = if self.options.columns { self.range.f0 } else { self.range.c0 };
        Some(first + self.keys[k].0.checked_sub(1)? as u32)
    }
    fn shown(&self, k: usize) -> Option<&Shown> {
        self.shown.get(&self.at(k)?)
    }
    /// Looks for the colours of the keys that sort by them, and whether the others may have some.
    pub fn look(&mut self, l: &::spreadsheet::Workbook) {
        let Some(h) = l.sheets.get(self.sheet) else { return };
        for k in 0..KEYS {
            let Some(at) = self.at(k) else { continue };
            let (r, first) = (self.range, self.header as u32);
            let r = if self.options.columns { Range { f0: at, f1: at, c0: r.c0 + first, c1: r.c1.min(h.used.1.max(1) - 1) } } else { Range { c0: at, c1: at, f0: r.f0 + first, ..r } };
            self.may.entry(at).or_insert_with(|| l.may_have_colors(h, r));
            if let Some((i, n)) = self.colors[k] {
                let v = &self.shown.entry(at).or_insert_with(|| l.colors_in(h, r))[i];
                // The first one that is a colour.
                self.colors[k] = (!v.is_empty()).then(|| (i, if n < v.len() { n } else { v.iter().position(|c| c.is_some()).unwrap_or(0) }));
            }
        }
    }
    /// What the second list of a key offers after the two directions: background or letters, and if last.
    fn ways(&self, k: usize) -> Vec<(usize, bool)> {
        let has = |i: usize| self.at(k).is_some_and(|at| match self.shown.get(&at) {
            Some(s) => !s[i].is_empty(),
            None => self.may.get(&at).is_some_and(|m| m[i]),
        });
        [0, 1].into_iter().filter(|i| has(*i)).flat_map(|i| [(i, false), (i, true)]).collect()
    }
    fn sort_keys(&self) -> Vec<SortKey> {
        let one = |k: usize| {
            let by = match self.colors[k] {
                Some((i, n)) => {
                    let color = *self.shown(k)?[i].get(n)?;
                    if i == 0 { By::Fill(color) } else { By::Letters(color) }
                }
                None => By::Value,
            };
            Some(SortKey { at: self.at(k)?, by, descending: self.keys[k].1 })
        };
        (0..KEYS).filter_map(one).collect()
    }
}
impl Content for Sort {
    fn title(&self) -> String {
        trf!("Ordenar {}", ::spreadsheet::r1c1::cells(self.range))
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut cols = vec!["(ninguna)".to_string()];
        cols.extend(if self.options.columns { &self.rows } else { &self.names }[self.header as usize].iter().map(|n| crate::lang::own(n)));
        let header = if self.options.columns { "La primera columna tiene los rótulos" } else { "La primera fila es el encabezado" };
        let mut f = vec![vec![Control::Checkbox { id: 9, text: header.into(), on: self.header }]];
        for (k, mut row) in key_rows(&cols, &self.keys).into_iter().enumerate() {
            let ways = self.ways(k);
            if let Some(Control::Dropdown { width, options, selected, .. }) = row.last_mut() {
                *width = 180.;
                options.extend(ways.iter().map(|w| ["Color de fondo, primero", "Color de fondo, al final", "Color de letra, primero", "Color de letra, al final"][w.0 * 2 + w.1 as usize].to_string()));
                if let Some(n) = self.colors[k].and_then(|(i, _)| ways.iter().position(|w| *w == (i, self.keys[k].1))) {
                    *selected = n + 2;
                }
            }
            f.push(row);
            if let Some(((i, n), s)) = self.colors[k].zip(self.shown(k)) {
                f.push(vec![Control::Label("Color".into()), Control::Swatches { id: COLORS + k as u8, colors: s[i].clone(), selected: n }]);
                if s[i].len() >= ::spreadsheet::filter_more::MAX_COLORS {
                    f.push(vec![Control::Muted("Solo se ofrecen los 24 primeros colores".into())]);
                }
            }
        }
        f.extend(option_rows(&self.options));
        f.push(vec![Control::Checkbox { id: COPY, text: "Copiar el resultado a otro sitio".into(), on: self.copy }]);
        if self.copy {
            f.push(vec![Control::Label("Primera celda de la copia".into()), Control::TextField { id: TO, width: 180. }]);
        }
        f
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let way = |id: u8| id.checked_sub(SORT_KEY).map(usize::from).filter(|k| *k < 2 * KEYS);
        match a {
            Act::Toggle(9) => {
                self.header = !self.header;
                // That row had its colours too.
                self.shown.clear();
                self.may.clear();
                self.colors = [None; KEYS];
            }
            Act::Toggle(COPY) => {
                self.copy = !self.copy;
                if self.copy {
                    d.focus = TO;
                }
            }
            Act::Choose(id, n) if id.checked_sub(COLORS).is_some_and(|k| (k as usize) < KEYS) => {
                if let Some(x) = &mut self.colors[(id - COLORS) as usize] {
                    x.1 = n as usize;
                }
            }
            Act::Choose(id, n) if way(id).is_some_and(|k| k % 2 == 1) => {
                let k = way(id).unwrap_or(1) / 2;
                match (n as usize).checked_sub(2).and_then(|n| self.ways(k).get(n).copied()) {
                    Some((i, last)) => {
                        self.keys[k].1 = last;
                        if self.colors[k].is_none_or(|x| x.0 != i) {
                            self.colors[k] = Some((i, usize::MAX));
                        }
                    }
                    None => (self.keys[k].1, self.colors[k]) = (n == 1, None),
                }
            }
            a if touch_key(&mut self.keys, &a) => {
                if let Act::Choose(id, _) = a {
                    self.colors[way(id).unwrap_or(0) / 2] = None;
                }
            }
            a => {
                if touch(&mut self.options, a) {
                    self.keys = [(0, false); KEYS];
                    self.keys[0].0 = 1;
                    self.colors = [None; KEYS];
                    self.shown.clear();
                    self.may.clear();
                }
            }
        }
        let asked = self.colors.map(|c| c.is_some());
        if let Some(v) = app.sheet_view() {
            self.look(&v.workbook);
        }
        if (0..KEYS).any(|k| asked[k] && self.colors[k].is_none()) {
            d.note = Some("Todas las celdas de ahí se ven del mismo color".into());
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (keys, sheet, r, header, o) = (self.sort_keys(), self.sheet, self.range, self.header, self.options);
        let to = if self.copy { Some(super::super::form::range(app, d.text(TO).trim())?) } else { None };
        let cells = app.cells_in(&[r]);
        let sorted = move |e: &mut ::spreadsheet::edit::Editor, l: &mut Workbook| match to {
            Some((j, to)) => Ok((j, e.sort_to(l, sheet, r, &keys, header, o, (j, to.f0, to.c0))?)),
            None => e.sort_keys(l, sheet, r, &keys, header, o).map(|_| (sheet, r)),
        };
        app.dialog_apart(cells, sorted, move |app, (j, r)| {
            if let Some(v) = app.sheet_view().filter(|_| j == sheet) {
                v.choose(r);
            }
        }).map(drop)
    }
}
