//! Multiple operations (the «data tables» of Excel): what some formulas give for a list of
//! values of one cell, or for the values of two.
use crate::arrays::{Array, Fill};
use crate::edit::{Content, Editor, R};
use crate::eval::{cell_value, Value};
use crate::recalc::{Pos, Snapshot};
use crate::{letters, Kind, Range, Workbook};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DataTable {
    /// The results, without the row above and the column on the left.
    pub range: Range,
    /// Cell that takes the values of the row above.
    pub row: Option<(u32, u32)>,
    /// Cell that takes the values of the column on the left.
    pub col: Option<(u32, u32)>,
}
/// Results at most: each one is a calculation of what depends on the cell.
const MAX: u32 = 20_000;
/// Cells that all of them may read when a table is made: it would be computed again at each change.
const MAX_WORK: u64 = 2_000_000_000;

impl DataTable {
    /// Reads the attributes of an `f` with `t="dataTable"`.
    pub(crate) fn read(attr: &dyn Fn(&str) -> Option<String>) -> Option<DataTable> {
        let range = attr("ref").and_then(|r| Range::read(&r))?;
        if range.f0 == 0 || range.c0 == 0 || (range.f1 - range.f0 + 1) as u64 * (range.c1 - range.c0 + 1) as u64 > MAX as u64 {
            return None;
        }
        let on = |k: &str| attr(k).is_some_and(|v| v == "1" || v == "true");
        let cell = |k: &str| attr(k).and_then(|r| crate::cell_ref(&r));
        let (a, b) = (cell("r1"), cell("r2"));
        Some(match (on("dt2D"), on("dtr")) {
            (true, _) => DataTable { range, row: Some(a?), col: Some(b?) },
            (_, true) => DataTable { range, row: Some(a?), col: None },
            _ => DataTable { range, row: None, col: Some(a?) },
        })
    }
    pub(crate) fn write(&self, pre: &str) -> String {
        let name = |p: (u32, u32)| format!("{}{}", letters(p.1), p.0 + 1);
        let (a, b) = match (self.row, self.col) {
            (Some(a), Some(b)) => (format!(" dt2D=\"1\" dtr=\"1\" r1=\"{}\"", name(a)), format!(" r2=\"{}\"", name(b))),
            (Some(a), None) => (format!(" dt2D=\"0\" dtr=\"1\" r1=\"{}\"", name(a)), String::new()),
            (_, b) => (format!(" dt2D=\"0\" dtr=\"0\" r1=\"{}\"", name(b.unwrap_or((0, 0)))), String::new()),
        };
        format!("<{pre}f t=\"dataTable\" ref=\"{}\"{a}{b}/>", self.range.a1())
    }
    /// The results and what they are computed from.
    fn frame(&self) -> Range {
        Range { f0: self.range.f0 - 1, c0: self.range.c0 - 1, ..self.range }
    }
    fn reads(&self, f: u32, c: u32) -> bool {
        Some((f, c)) == self.row || Some((f, c)) == self.col || self.frame().contains(f, c) && !self.range.contains(f, c)
    }
}

/// Computes the tables that a change touches; `photos` gets what was in them before.
pub(crate) fn refresh(e: &mut Editor, l: &mut Workbook, changed: &[Pos], photos: &mut Vec<Snapshot>) -> R<()> {
    for i in 0..l.sheets.len() {
        for t in l.sheets[i].data_tables.clone() {
            if changed.iter().any(|p| p.0 == i && t.reads(p.1, p.2)) || photos.iter().any(|p| p.pos.0 == i && t.reads(p.pos.1, p.pos.2)) {
                let new = e.compute_table(l, i, &t, u64::MAX)?;
                for p in new {
                    if !photos.iter().any(|q| q.pos == p.pos) {
                        photos.push(p);
                    }
                }
            }
        }
    }
    Ok(())
}

impl Editor {
    /// Writes the results of a table, if they do not read more than `most`. Returns what was there.
    fn compute_table(&mut self, l: &mut Workbook, i: usize, t: &DataTable, most: u64) -> R<Vec<Snapshot>> {
        let before = std::mem::replace(&mut self.in_tables, true);
        let r = self.table_results(l, i, t, most).and_then(|v| self.change_unrecorded(l, vec![(i, v)]));
        self.in_tables = before;
        r
    }
    #[allow(clippy::type_complexity)]
    fn table_results(&mut self, l: &mut Workbook, i: usize, t: &DataTable, most: u64) -> R<Vec<(u32, u32, Option<Content>, Option<u16>)>> {
        let r = t.range;
        let inputs: Vec<(u32, u32)> = t.row.into_iter().chain(t.col).collect();
        let old: Vec<_> = inputs.iter().map(|p| (p.0, p.1, Some(Editor::content(l, i, p.0, p.1)), None)).collect();
        let value = |l: &Workbook, f: u32, c: u32| cell_value(l, &l.sheets[i], f, c);
        let mut out = Vec::with_capacity(((r.f1 - r.f0 + 1) * (r.c1 - r.c0 + 1)) as usize);
        let mut result = Ok(());
        let put = |out: &mut Vec<_>, f: u32, c: u32, v: Value| out.push((f, c, Some(Content::from_value(if matches!(v, Value::Empty) { Value::Num(0.) } else { v })), None));
        let begun = crate::recalc::worked();
        let set = |s: &mut Editor, l: &mut Workbook, v: Vec<((u32, u32), Value)>| {
            if crate::recalc::worked().wrapping_sub(begun) > most {
                return Err("Tardaría demasiado en calcularse: las fórmulas leen muchas celdas para tantos resultados".to_string());
            }
            s.change_unrecorded(l, vec![(i, v.into_iter().map(|(p, v)| (p.0, p.1, Some(Content::from_value(v)), None)).collect())]).map(|_| ())
        };
        match (t.row, t.col) {
            (Some(a), Some(b)) => {
                'all: for f in r.f0..=r.f1 {
                    for c in r.c0..=r.c1 {
                        let v = vec![(a, value(l, r.f0 - 1, c)), (b, value(l, f, r.c0 - 1))];
                        result = set(self, l, v);
                        if result.is_err() {
                            break 'all;
                        }
                        put(&mut out, f, c, value(l, r.f0 - 1, r.c0 - 1));
                    }
                }
            }
            (Some(a), None) => {
                for c in r.c0..=r.c1 {
                    let v = value(l, r.f0 - 1, c);
                    result = set(self, l, vec![(a, v)]);
                    if result.is_err() {
                        break;
                    }
                    (r.f0..=r.f1).for_each(|f| put(&mut out, f, c, value(l, f, r.c0 - 1)));
                }
            }
            (None, Some(b)) => {
                for f in r.f0..=r.f1 {
                    let v = value(l, f, r.c0 - 1);
                    result = set(self, l, vec![(b, v)]);
                    if result.is_err() {
                        break;
                    }
                    (r.c0..=r.c1).for_each(|c| put(&mut out, f, c, value(l, r.f0 - 1, c)));
                }
            }
            _ => {}
        }
        self.change_unrecorded(l, vec![(i, old)])?;
        result?;
        Ok(out)
    }
    /// Multiple operations over `r`, whose first row and column have the values and the formulas:
    /// with one input cell, the formulas are on the other side; with two, there is one, in the corner.
    pub fn insert_data_table(&mut self, l: &mut Workbook, i: usize, r: Range, row: Option<(u32, u32)>, col: Option<(u32, u32)>) -> R<()> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if self.is_csv() {
            return Err("Un CSV no guarda operaciones múltiples: guárdalo como Excel u ODS".into());
        }
        if r.f0 == r.f1 || r.c0 == r.c1 {
            return Err("Elige también la fila y la columna con los valores y las fórmulas".into());
        }
        let t = DataTable { range: Range { f0: r.f0 + 1, c0: r.c0 + 1, ..r }, row, col };
        if (r.f1 - r.f0) as u64 * (r.c1 - r.c0) as u64 > MAX as u64 {
            return Err("Son demasiados resultados: caben 20.000".into());
        }
        let inputs: Vec<(u32, u32)> = row.into_iter().chain(col).collect();
        if inputs.is_empty() {
            return Err("Indica al menos una celda de entrada".into());
        }
        if inputs.iter().any(|p| r.contains(p.0, p.1)) {
            return Err("Las celdas de entrada tienen que estar fuera de la tabla".into());
        }
        if row == col {
            return Err("Las dos celdas de entrada no pueden ser la misma".into());
        }
        if inputs.iter().any(|p| h.cell(p.0, p.1).is_some_and(|c| c.formula)) {
            return Err("Las celdas de entrada tienen que tener valores, no fórmulas".into());
        }
        let formula = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| x.formula);
        let good = match (row, col) {
            (Some(_), Some(_)) => formula(r.f0, r.c0),
            (Some(_), None) => (r.f0 + 1..=r.f1).any(|f| formula(f, r.c0)),
            _ => (r.c0 + 1..=r.c1).any(|c| formula(r.f0, c)),
        };
        if !good {
            return Err(match (row, col) {
                (Some(_), Some(_)) => "La fórmula tiene que estar en la esquina de arriba a la izquierda",
                (Some(_), None) => "Las fórmulas tienen que estar en la primera columna",
                _ => "Las fórmulas tienen que estar en la primera fila",
            }
            .into());
        }
        if h.arrays.iter().any(|a| crate::areas::intersect(a.range, t.range).is_some()) {
            return Err("Ahí ya hay una fórmula matricial u otras operaciones múltiples".into());
        }
        self.not_recording(l)?;
        // The results are seen as their formula is: a payment, in euros.
        let of = |f: u32, c: u32| match (row, col) {
            (Some(_), Some(_)) => (r.f0, r.c0),
            (Some(_), None) => (f, r.c0),
            _ => (r.f0, c),
        };
        let code = |p: (u32, u32)| Some(l.styles.format(h.style(p.0, p.1))).filter(|f| !f.is_general() && !f.is_text()).map(|f| f.code().to_string());
        let mut codes: HashMap<(u32, u32), String> = HashMap::new();
        for (f, c) in (t.range.f0..=t.range.f1).flat_map(|f| (t.range.c0..=t.range.c1).map(move |c| (f, c))).filter(|p| l.styles.format(h.style(p.0, p.1)).is_general()) {
            if let Some(x) = code(of(f, c)) {
                codes.insert((f, c), x);
            }
        }
        self.joined(l, |s, l| {
            if !codes.is_empty() {
                s.style_many(l, i, &[t.range], &|_, f, c| codes.get(&(f, c)).map(|x| crate::Restyle::Format(x.clone())).into_iter().collect())?;
            }
            s.whole(l, (i, r), |s, l| {
                let h = Arc::make_mut(&mut l.sheets[i]);
                h.data_tables.push(t);
                let p = (t.range.f0, t.range.c0);
                h.arrays.set(p, Some(Array { range: t.range, fill: Fill::Table, ..Array::single(p.0, p.1) }));
                s.compute_table(l, i, &t, MAX_WORK).map(|_| ())
            })
        })
    }
    /// Turns the multiple operations that touch `r` into plain values.
    pub fn remove_data_tables(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        let touches = |t: &DataTable| t.range.f0 <= r.f1 && t.range.f1 >= r.f0 && t.range.c0 <= r.c1 && t.range.c1 >= r.c0;
        let gone: Vec<DataTable> = l.sheets.get(i).into_iter().flat_map(|h| h.data_tables.iter().copied().filter(touches)).collect();
        if gone.is_empty() {
            return Err("No hay operaciones múltiples en esas celdas".into());
        }
        self.whole(l, (i, r), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.data_tables.retain(|t| !gone.contains(t));
            gone.iter().for_each(|t| h.arrays.set((t.range.f0, t.range.c0), None));
            let v = gone.iter().flat_map(|t| (t.range.f0..=t.range.f1).flat_map(|f| (t.range.c0..=t.range.c1).map(move |c| (f, c))));
            let v = v.map(|(f, c)| (f, c, Some(Content::from_value(cell_value(l, &l.sheets[i], f, c))), None)).collect();
            s.change_unrecorded(l, vec![(i, v)]).map(|_| ())
        })
    }
}
impl Workbook {
    /// Is the result of a cell a number?
    pub(crate) fn number_at(&self, i: usize, f: u32, c: u32) -> Option<f64> {
        self.sheets.get(i)?.cell(f, c).filter(|x| x.kind == Kind::Num).map(|x| f64::from_bits(x.datum)).filter(|x| x.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
    }
    fn n(l: &Workbook, a: &str) -> Option<f64> {
        let p = crate::cell_ref(a).unwrap();
        l.number_at(0, p.0, p.1)
    }

    /// Its results have the format of the formula, in the same step.
    #[test]
    fn results_look_like_their_formula() {
        let (mut l, mut e) = workbook(&["2,00 €;;;1;2", "5;;1;;", ";;2;;"]);
        e.write(&mut l, 0, vec![(0, 2, "=A1*A2".into())]).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 0, 2), "10,00 €");
        e.insert_data_table(&mut l, 0, Range::read("C1:E3").unwrap(), Some((0, 0)), Some((1, 0))).unwrap();
        assert_eq!([l.visible(&l.sheets[0], 1, 3), l.visible(&l.sheets[0], 2, 4)], ["1,00 €", "4,00 €"]);
        e.undo(&mut l, false);
        assert_eq!((l.visible(&l.sheets[0], 1, 3).as_str(), l.sheets[0].data_tables.len()), ("", 0));
        assert!(l.styles.format(l.sheets[0].style(1, 3)).is_general());
    }

    /// Of a data table that was copied whole only the first result came: the others were empty, without a word.
    #[test]
    fn a_copy_has_all_the_results() {
        let (mut l, mut e) = workbook(&["2;;;=A1*10+A2;;;;", "5;;1;;;;;", ";;2;;;;;", ";;3;;;;;"]);
        let r = |s| Range::read(s).unwrap();
        e.insert_data_table(&mut l, 0, r("C1:D4"), None, Some((0, 0))).unwrap();
        for (from, to, at) in [("C1:D4", "F1", ["G2", "G3", "G4"]), ("D2:D4", "I2", ["I2", "I3", "I4"])] {
            let c = Editor::copy(&l, 0, r(from), String::new(), false);
            e.paste(&mut l, 0, r(to), &c, false).unwrap();
            assert_eq!(at.map(|a| n(&l, a)), [Some(15.), Some(25.), Some(35.)], "{from}");
        }
        // The table goes on, and what was copied is not it.
        e.write(&mut l, 0, vec![(1, 0, "6".into()), (3, 6, "1".into())]).unwrap();
        assert_eq!(["D2", "D4", "G2", "G4"].map(|a| n(&l, a)), [Some(16.), Some(36.), Some(15.), Some(1.)]);
        let k = Editor::copy(&l, 0, r("C1:D4"), String::new(), true);
        assert!(e.paste(&mut l, 0, r("C10"), &k, false).is_err());
        assert_eq!((n(&l, "D4"), n(&l, "D13"), l.sheets[0].data_tables.len()), (Some(36.), None, 1));
    }

    #[test]
    fn one_and_two_inputs() {
        // A1, A2: inputs. C1: the formula. C1:D4 one variable; F1:H3 two.
        let (mut l, mut e) = workbook(&["2;;;=A1*10+A2;;=A1*10+A2;1;2", "5;;1;;;7;;", ";;2;;;8;;", ";;3;;;;;"]);
        let r = |s| Range::read(s).unwrap();
        assert!(e.insert_data_table(&mut l, 0, r("C1:D4"), None, None).is_err());
        assert!(e.insert_data_table(&mut l, 0, r("C1:D4"), Some((0, 0)), None).is_err());
        e.insert_data_table(&mut l, 0, r("C1:D4"), None, Some((0, 0))).unwrap();
        assert_eq!([n(&l, "D2"), n(&l, "D3"), n(&l, "D4")], [Some(15.), Some(25.), Some(35.)]);
        assert_eq!((n(&l, "A1"), n(&l, "D1")), (Some(2.), Some(25.)));
        // Two: the row above goes to A1, the column to A2.
        e.insert_data_table(&mut l, 0, r("F1:H3"), Some((0, 0)), Some((1, 0))).unwrap();
        assert_eq!([n(&l, "G2"), n(&l, "H2"), n(&l, "G3"), n(&l, "H3")], [Some(17.), Some(27.), Some(18.), Some(28.)]);
        // Their cells cannot be written, and they follow what they read, in one step.
        assert!(e.write(&mut l, 0, vec![(1, 3, "9".into())]).is_err());
        e.write(&mut l, 0, vec![(1, 0, "100".into())]).unwrap();
        assert_eq!((n(&l, "D2"), n(&l, "G2")), (Some(110.), Some(17.)));
        e.write(&mut l, 0, vec![(1, 2, "4".into())]).unwrap();
        assert_eq!(n(&l, "D2"), Some(140.));
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!((n(&l, "D2"), n(&l, "A2")), (Some(15.), Some(5.)));
        let b = reread(&mut e, &l);
        assert_eq!(b.sheets[0].data_tables, l.sheets[0].data_tables);
        assert_eq!(n(&b, "H3"), Some(28.));
        // A row above moves everything.
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        assert_eq!(l.sheets[0].data_tables[0], DataTable { range: r("D3:D5"), row: None, col: Some((1, 0)) });
        e.undo(&mut l, false);
        e.remove_data_tables(&mut l, 0, r("D3")).unwrap();
        assert_eq!((l.sheets[0].data_tables.len(), n(&l, "D3")), (1, Some(25.)));
        assert_eq!(reread(&mut e, &l).sheets[0].data_tables.len(), 1);
        e.write(&mut l, 0, vec![(1, 3, "9".into())]).unwrap();
    }
}
