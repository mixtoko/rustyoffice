//! Consolidating: one table out of several, by position or by the titles of rows and columns.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::functions::quote_sheet;
use crate::{Kind, Range, Workbook};
use std::collections::HashMap;

/// What can be done with the numbers, with its name in the interface and as a function.
pub const FUNCTIONS: [(&str, &str); 11] = [
    ("Suma", "SUM"),
    ("Cuenta", "COUNTA"),
    ("Promedio", "AVERAGE"),
    ("Máximo", "MAX"),
    ("Mínimo", "MIN"),
    ("Producto", "PRODUCT"),
    ("Contar números", "COUNT"),
    ("Desviación estándar", "STDEV.S"),
    ("Desviación estándar de la población", "STDEV.P"),
    ("Varianza", "VAR.S"),
    ("Varianza de la población", "VAR.P"),
];

#[derive(Clone, Debug, Default)]
pub struct Consolidation {
    pub sources: Vec<(usize, Range)>,
    /// Of `FUNCTIONS`.
    pub function: usize,
    /// The first row, or the first column, has titles: what has the same ones goes together.
    pub top: bool,
    pub left: bool,
    /// Formulas that read the sources instead of values.
    pub links: bool,
}
/// Cells read at most.
const MAX: u64 = 2_000_000;

fn result(k: usize, v: &[f64], count: usize) -> Value {
    let n = v.len() as f64;
    let sum: f64 = v.iter().sum();
    let var = |d: f64| {
        let m = sum / n;
        v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / d
    };
    let div = Value::Error(1);
    let x = match FUNCTIONS[k.min(FUNCTIONS.len() - 1)].1 {
        "SUM" => sum,
        "COUNTA" => count as f64,
        "COUNT" => n,
        "AVERAGE" if v.is_empty() => return div,
        "AVERAGE" => sum / n,
        "MAX" => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "MIN" => v.iter().copied().fold(f64::INFINITY, f64::min),
        "PRODUCT" if v.is_empty() => 0.,
        "PRODUCT" => v.iter().product(),
        "STDEV.S" | "VAR.S" if v.len() < 2 => return div,
        "STDEV.P" | "VAR.P" if v.is_empty() => return div,
        "STDEV.S" => var(n - 1.).sqrt(),
        "STDEV.P" => var(n).sqrt(),
        "VAR.S" => var(n - 1.),
        _ => var(n),
    };
    Value::Num(if x.is_finite() { x } else { 0. })
}

/// Titles in the order they appear, with where each one goes.
#[derive(Default)]
struct Titles {
    list: Vec<String>,
    index: HashMap<String, usize>,
}
impl Titles {
    fn place(&mut self, t: String) -> usize {
        *self.index.entry(t.to_lowercase()).or_insert_with(|| {
            self.list.push(t);
            self.list.len() - 1
        })
    }
}

impl Editor {
    /// Writes the consolidated table from cell (`f`, `c`) of sheet `i`. Returns where it is.
    pub fn consolidate(&mut self, l: &mut Workbook, x: &Consolidation, (i, f, c): (usize, u32, u32)) -> R<Range> {
        if x.sources.is_empty() {
            return Err("Añade al menos un rango de datos".into());
        }
        let mut total = 0;
        let mut all: Vec<(usize, Range)> = vec![];
        for (j, r) in &x.sources {
            let h = l.sheets.get(*j).ok_or("No existe esa hoja")?;
            // Whole columns end where the data does.
            let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..*r };
            total += (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
            all.push((*j, r));
        }
        if total > MAX {
            return Err("Son demasiadas celdas para consolidar".into());
        }
        let (dy, dx) = (x.top as u32, x.left as u32);
        let (mut rows, mut cols) = (Titles::default(), Titles::default());
        // For each cell of the result, those of the sources.
        let mut cells: HashMap<(usize, usize), Vec<(usize, u32, u32)>> = HashMap::new();
        let mut size = (0, 0);
        for (j, r) in &all {
            let h = l.sheets[*j].clone();
            if r.f0 + dy > r.f1 || r.c0 + dx > r.c1 {
                return Err(format!("En {} solo hay títulos", r.a1()));
            }
            let across: Vec<Option<usize>> = (r.c0 + dx..=r.c1)
                .map(|c| if x.top { Some(l.visible(&h, r.f0, c)).filter(|t| !t.trim().is_empty()).map(|t| cols.place(t)) } else { Some((c - r.c0 - dx) as usize) })
                .collect();
            for g in r.f0 + dy..=r.f1 {
                let row = if x.left {
                    let t = l.visible(&h, g, r.c0);
                    if t.trim().is_empty() {
                        continue;
                    }
                    rows.place(t)
                } else {
                    (g - r.f0 - dy) as usize
                };
                for (k, col) in across.iter().enumerate() {
                    let Some(col) = col else { continue };
                    let p = (g, r.c0 + dx + k as u32);
                    size = (size.0.max(row + 1), size.1.max(col + 1));
                    if h.cell(p.0, p.1).is_some_and(|x| x.kind != Kind::Blank) {
                        cells.entry((row, *col)).or_default().push((*j, p.0, p.1));
                    }
                }
            }
        }
        if cells.is_empty() {
            return Err("No hay datos que consolidar".into());
        }
        let to = Range { f0: f, c0: c, f1: f + dy + size.0 as u32 - 1, c1: c + dx + size.1 as u32 - 1 };
        if to.f1 >= crate::MAX_ROWS || to.c1 >= crate::MAX_COLS {
            return Err("El resultado no cabe en la hoja".into());
        }
        if all.iter().any(|(j, r)| *j == i && r.f0 <= to.f1 && r.f1 >= to.f0 && r.c0 <= to.c1 && r.c1 >= to.c0) {
            return Err("El resultado taparía los datos: elige otro sitio".into());
        }
        let txt = |t: &str| Some(Content::from_value(Value::Txt(t.into())));
        let mut v = vec![];
        if x.top {
            v.extend(cols.list.iter().enumerate().map(|(k, t)| (f, c + dx + k as u32, txt(t), None)));
        }
        if x.left {
            v.extend(rows.list.iter().enumerate().map(|(k, t)| (f + dy + k as u32, c, txt(t), None)));
        }
        let mut keys: Vec<_> = cells.keys().copied().collect();
        keys.light_sort();
        for k in keys {
            let list = &cells[&k];
            let content = if x.links {
                if list.len() > 250 {
                    return Err("Hay demasiadas celdas con el mismo título para enlazarlas".into());
                }
                let refs: Vec<String> = list.iter().map(|p| {
                    let a = Range::single(p.1, p.2).a1();
                    if p.0 == i { a } else { format!("{}!{a}", quote_sheet(&l.sheets[p.0].name)) }
                }).collect();
                Content { formula: Some(format!("{}({})", crate::catalog::in_file(FUNCTIONS[x.function.min(FUNCTIONS.len() - 1)].1), refs.join(","))), ..Content::empty() }
            } else {
                let nums: Vec<f64> = list.iter().filter_map(|p| l.number_at(p.0, p.1, p.2)).collect();
                // A column of texts is not a sum of nothing.
                if nums.is_empty() && FUNCTIONS[x.function.min(FUNCTIONS.len() - 1)].1 != "COUNTA" {
                    continue;
                }
                Content::from_value(result(x.function, &nums, list.len()))
            };
            v.push((f + dy + k.0 as u32, c + dx + k.1 as u32, Some(content), None));
        }
        self.change(l, i, v, to)?;
        Ok(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    #[test]
    fn by_titles_and_by_position() {
        let (mut l, mut e) = workbook(&["z;ene;feb;;z;feb;mar", "Norte;1;2;;Sur;30;40", "Sur;3;4;;norte;10;"]);
        let r = |s| (0, Range::read(s).unwrap());
        let seen = |l: &Workbook, f: u32, c: u32| l.visible(&l.sheets[0], f, c);
        let mut x = Consolidation { sources: vec![r("A1:C3"), r("E1:G3")], top: true, left: true, ..Default::default() };
        let t = e.consolidate(&mut l, &x, (0, 10, 0)).unwrap();
        assert_eq!(t.a1(), "A11:D13");
        assert_eq!([seen(&l, 10, 1), seen(&l, 10, 3), seen(&l, 11, 0)], ["ene", "mar", "Norte"]);
        assert_eq!([(11, 1), (11, 2), (11, 3), (12, 2), (12, 3)].map(|p| l.number_at(0, p.0, p.1)), [Some(1.), Some(12.), None, Some(34.), Some(40.)]);
        x.links = true;
        x.function = 3;
        e.consolidate(&mut l, &x, (0, 20, 0)).unwrap();
        assert_eq!(l.sheets[0].formula(21, 2).as_deref(), Some("MAX(C2,F3)"));
        let spread = Consolidation { function: FUNCTIONS.iter().position(|f| f.1 == "STDEV.P").unwrap(), ..x.clone() };
        e.consolidate(&mut l, &spread, (0, 40, 0)).unwrap();
        assert_eq!((l.sheets[0].formula(41, 2).as_deref(), l.number_at(0, 41, 2)), (Some("_xlfn.STDEV.P(C2,F3)"), Some(4.)));
        e.write(&mut l, 0, vec![(1, 2, "99".into())]).unwrap();
        assert_eq!(l.number_at(0, 21, 2), Some(99.));
        let x = Consolidation { sources: vec![r("B2:C3"), r("F2:G3")], function: 2, ..Default::default() };
        e.consolidate(&mut l, &x, (0, 30, 0)).unwrap();
        assert_eq!(l.number_at(0, 30, 0), Some(15.5));
        assert!(e.consolidate(&mut l, &x, (0, 2, 2)).is_err());
    }
}
