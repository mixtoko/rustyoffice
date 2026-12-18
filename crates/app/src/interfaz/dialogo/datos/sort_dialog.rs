//! The options part of the Sort dialog: case sensitive, natural order, custom order (weekdays,
//! months) and direction (rows, or columns left to right).
use super::*;
use ::hoja::fill::LISTS;
use ::hoja::sort_options::SortOptions;

const CASE: u8 = 20;
const NATURAL: u8 = 21;
const CUSTOM: u8 = 22;
const DIRECTION: u8 = 23;

/// Names of the rows, to sort columns by them: «Row 3», or the label in the first column.
pub(super) fn row_names(l: &::hoja::Libro, h: &Hoja, r: Rango, labels: bool) -> Vec<String> {
    (r.f0..=r.f1)
        .take(MAX_COLUMNAS)
        .map(|f| {
            let t = if labels { l.visible(h, f, r.c0) } else { String::new() };
            if t.trim().is_empty() { trf!("Fila {}", f + 1) } else { t.chars().take(30).collect() }
        })
        .collect()
}

pub(super) fn option_rows(o: &SortOptions) -> Vec<Vec<Control>> {
    let mut lists = vec!["(ninguno)".to_string()];
    lists.extend(LISTS.iter().map(|l| format!("{}, …", l[..3].join(", "))));
    vec![
        vec![Control::Casilla { id: CASE, texto: "Distinguir mayúsculas y minúsculas".into(), si: o.case_sensitive }],
        vec![Control::Casilla { id: NATURAL, texto: "Orden natural (2 antes que 10)".into(), si: o.natural }],
        vec![Control::Rotulo("Orden personalizado ".into()), Control::Desplegable { id: CUSTOM, ancho: 290., opciones: lists, elegida: o.custom.map_or(0, |i| i + 1) }],
        vec![
            Control::Rotulo("Dirección                   ".into()),
            Control::Desplegable { id: DIRECTION, ancho: 290., opciones: vec!["De arriba abajo (filas)".into(), "De izquierda a derecha (columnas)".into()], elegida: o.columns as usize },
        ],
    ]
}

/// Applies a click on the options. True when the direction changed, so the keys start again.
pub(super) fn touch(o: &mut SortOptions, a: Act) -> bool {
    match a {
        Act::Marcar(CASE) => o.case_sensitive = !o.case_sensitive,
        Act::Marcar(NATURAL) => o.natural = !o.natural,
        Act::Elegir(CUSTOM, i) => o.custom = (i > 0 && (i as usize) <= LISTS.len()).then(|| i as usize - 1),
        Act::Elegir(DIRECTION, i) => {
            let columns = i == 1;
            let changed = columns != o.columns;
            o.columns = columns;
            return changed;
        }
        _ => {}
    }
    false
}
