//! The options part of the Sort dialog: case sensitive, natural order, custom order (weekdays,
//! months) and direction (rows, or columns left to right).
use super::*;
use ::spreadsheet::sort_options::SortOptions;

const CASE: u8 = 20;
const NATURAL: u8 = 21;
const CUSTOM: u8 = 22;
const DIRECTION: u8 = 23;

/// The first of the controls of the keys: column and direction of each one.
pub(in super::super) const SORT_KEY: u8 = 100;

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
