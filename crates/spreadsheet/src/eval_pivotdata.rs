//! GETPIVOTDATA: a value of a PivotTable, found in the cells it shows (as Excel does: what
//! the table does not show cannot be asked for).
use super::*;

/// The table as its cells tell it: the data, and the items each row and column belongs to.
struct Shown {
    /// First row and column of the data.
    data: (u32, u32),
    row_fields: Vec<String>,
    col_fields: Vec<String>,
    /// There is a row with the names of the values.
    several: bool,
    /// Where the name of the only value is.
    title: String,
}

const MAX_CELLS: u64 = 1_000_000;

fn is_total(t: &str) -> bool {
    let t = t.to_lowercase();
    ["total", "result", "ergebnis", "résultat", "risultato"].iter().any(|x| t.contains(x))
}
/// `Suma de Ventas` and `Ventas` are the same value; so is `Sum - Ventas`.
fn same_value(title: &str, wanted: &str) -> bool {
    let (t, w) = (title.trim().to_lowercase(), wanted.trim().to_lowercase());
    t == w || !w.is_empty() && t.strip_suffix(&w).is_some_and(|r| r.ends_with(' ') || r.ends_with('\''))
}

impl<'a> Ctx<'a> {
    /// `None` when the table is not laid out in a way that says which field each item is of.
    fn shown(&self, h: &Sheet, r: Range) -> Option<Shown> {
        let text = |f: u32, c: u32| cell_value(self.workbook, h, f, c).txt();
        let filled = |f: u32| (r.c0..=r.c1).all(|c| !text(f, c).is_empty());
        // Without anything in columns the first row already has all the names; otherwise they
        // are in the last one of the headers, the next with something in the first column.
        let names = if filled(r.f0) { r.f0 } else { (r.f0 + 1..=r.f1).take(64).find(|f| !text(*f, r.c0).is_empty())? };
        let levels = names - r.f0;
        if levels == 0 {
            let c = r.c1;
            return Some(Shown { data: (names + 1, c), row_fields: (r.c0..c).map(|c| text(names, c)).collect(), col_fields: vec![], several: false, title: text(names, c) });
        }
        // The names of the column fields start where the data does.
        let c = (r.c0 + 1..=r.c1).find(|c| !text(r.f0, *c).is_empty())?;
        let title = text(r.f0, r.c0);
        let several = title.is_empty();
        let rows: Vec<String> = (r.c0..c).map(|c| text(names, c)).collect();
        // A single row of totals, without row fields.
        let (rows, first) = if names == r.f1 { (vec![], names) } else { (rows, names + 1) };
        let levels = first - r.f0 - 1;
        let col_fields = (0..levels - (several as u32).min(levels)).map(|i| text(r.f0, c + i)).collect::<Vec<_>>();
        if rows.iter().chain(&col_fields).any(String::is_empty) {
            return None;
        }
        Some(Shown { data: (first, c), row_fields: rows, col_fields, several, title })
    }

    pub(super) fn pivot_data(&self, a: &[Expr]) -> R {
        let (h, f, c) = self.pivot_cell(a)?;
        match cell_value(self.workbook, h, f, c) {
            Empty => Err(REF),
            Error(e) => Err(e),
            v => Ok(v),
        }
    }
    /// The cell of the table where what is asked for is.
    pub(crate) fn pivot_cell(&self, a: &[Expr]) -> Result<(&'a Sheet, u32, u32), u8> {
        if a.len() < 2 {
            return Err(VALUE);
        }
        let wanted = match self.eval(&a[0]) {
            Error(e) => return Err(e),
            v => v.txt(),
        };
        let (h, at) = self.range(&a[1]).ok_or(REF)??;
        let r = *h.pivots.iter().find(|r| at.f0 <= r.f1 && r.f0 <= at.f1 && at.c0 <= r.c1 && r.c0 <= at.c1).ok_or(REF)?;
        if a.len() % 2 != 0 {
            return Err(VALUE);
        }
        let mut pairs = vec![];
        for p in a[2..].chunks(2) {
            match (self.eval(&p[0]), self.eval(&p[1])) {
                (Error(e), _) | (_, Error(e)) => return Err(e),
                (f, i) => pairs.push((f.txt().to_lowercase(), i)),
            }
        }
        let size = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
        if let Some(l) = h.pivot_layouts.iter().find(|l| l.range == r) {
            let same = |a: &Value, b: &Value| compare(a, b) == Some(Ordering::Equal) || a.txt().to_lowercase() == b.txt().to_lowercase();
            if !self.spend((l.rows.lines.len() + l.cols.lines.len()) as u64) {
                return Err(REF);
            }
            let (rows, cols) = l.find(&wanted, &pairs, &same).ok_or(REF)?;
            // The heading of a group has nothing when its subtotal is below.
            let mut cells = rows.iter().take(8).flat_map(|f| cols.iter().take(8).map(move |c| (*f, *c)));
            return cells.find(|(f, c)| !matches!(cell_value(self.workbook, h, *f, *c), Empty)).map(|(f, c)| (h, f, c)).ok_or(REF);
        }
        let t = match self.shown(h, r) {
            Some(t) if size <= MAX_CELLS && self.spend((r.f1 - r.f0 + r.c1 - r.c0) as u64) => t,
            _ => {
                self.doubt();
                return Err(REF);
            }
        };
        // The items asked for, from the outermost field inwards.
        let place = |fields: &[String]| -> Vec<&Value> { fields.iter().map_while(|f| pairs.iter().find(|p| p.0 == f.to_lowercase()).map(|p| &p.1)).collect() };
        let (rows, cols) = (place(&t.row_fields), place(&t.col_fields));
        if rows.len() + cols.len() != pairs.len() {
            // A field it does not show, or an inner one without the outer one: there is no such
            // cell. In a compact table the names of the fields are not there to know.
            let known = |f: &str| t.row_fields.iter().chain(&t.col_fields).any(|x| x.to_lowercase() == f);
            if !pairs.iter().all(|p| known(&p.0)) {
                self.doubt();
            }
            return Err(REF);
        }
        if !t.several && !same_value(&t.title, &wanted) {
            return Err(REF);
        }
        let row = self.line(&rows, t.row_fields.len(), (t.data.0, r.f1), &|f, i| cell_value(self.workbook, h, f, r.c0 + i as u32), &|_| true);
        let heading = |c: u32, f: u32| cell_value(self.workbook, h, f, c).txt();
        // The value a column is of: in the last header, or in the heading of its total.
        let of_value = |c: u32| !t.several || (r.f0..t.data.0).any(|f| same_value(&heading(c, f), &wanted));
        let col = self.line(&cols, t.col_fields.len(), (t.data.1, r.c1), &|c, i| cell_value(self.workbook, h, r.f0 + 1 + i as u32, c), &of_value);
        Ok((h, row.ok_or(REF)?, col.ok_or(REF)?))
    }
    /// The row (or column) of these items: one per level from the outermost; with fewer than
    /// `levels`, their total.
    fn line(&self, items: &[&Value], levels: usize, (from, to): (u32, u32), at: &dyn Fn(u32, usize) -> Value, valid: &dyn Fn(u32) -> bool) -> Option<u32> {
        if levels == 0 {
            return (from..=to).find(|k| valid(*k));
        }
        let mut path: Vec<Value> = vec![];
        for k in from..=to {
            // Labels are only written when they change.
            let written = (0..levels).find(|i| !matches!(at(k, *i), Empty));
            if let Some(i) = written {
                let v = at(k, i);
                let alone = (i + 1..levels).all(|j| matches!(at(k, j), Empty));
                let t = v.txt();
                let own = path.get(i).map(Value::txt).filter(|p| !p.is_empty());
                if alone && i + 1 < levels && own.is_some_and(|p| t.len() > p.len() && t.contains(&p)) {
                    path.truncate(i + 1);
                } else if i == 0 && alone && is_total(&t) && (k..=to).all(|k| (0..levels).all(|j| j == 0 || matches!(at(k, j), Empty))) {
                    path.clear();
                } else {
                    path.truncate(i);
                    path.extend((i..levels).map(|j| at(k, j)).take_while(|v| !matches!(v, Empty)));
                }
            }
            if path.len() == items.len() && valid(k) && path.iter().zip(items).all(|(a, b)| compare(a, b) == Some(Ordering::Equal) || a.txt().to_lowercase() == b.txt().to_lowercase()) {
                return Some(k);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::{tests::{workbook, SALES}, Data, Definition, Function};

    /// The format it takes from the table is not looked for at any price.
    #[test]
    fn its_format_does_not_cost_too_much() {
        let (mut l, mut e) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.rows = vec![0];
        let mut v = Data::new(2, Function::Sum);
        v.format = Some(2);
        d.values = vec![v];
        e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 10, 0)).unwrap();
        e.write(&mut l, 0, (0..300).flat_map(|f| (0..200).map(move |c| (100 + f, 20 + c, "1".to_string()))).collect()).unwrap();
        let code = |f: &str| crate::inherit::code(&l, 0, &format!("GETPIVOTDATA({f},A11)"));
        assert_eq!(code("\"Ventas\"").as_deref(), Some("0.00"));
        assert_eq!(code("IF(SUM(U101:U400)>0,\"Ventas\")").as_deref(), Some("0.00"));
        assert_eq!(code("IF(SUM(U101:HL400)>0,\"Ventas\")"), None);
    }

    #[test]
    fn columns_fit_their_totals() {
        let (mut l, mut e) = workbook(&["Zona;Mes;Importe", "Sur;a;1234567891", "Sur;b;2", "Norte;b;3"]);
        let mut d = Definition::fresh(0, Range::read("A1:C4").unwrap());
        (d.rows, d.columns, d.values) = (vec![0], vec![1], vec![Data::new(2, Function::Sum)]);
        let (i, r) = e.create_pivot(&mut l, &d, crate::pivot_edit::Target::NewSheet).unwrap();
        let w = |l: &Workbook, c: u32| l.sheets[i].width.size(r.c0 + c);
        assert!(w(&l, 1) >= 80. && w(&l, 2) < w(&l, 1), "{} {}", w(&l, 1), w(&l, 2));
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets.len(), 1);
    }

    #[test]
    fn finds_what_the_table_shows() {
        let (mut l, mut e) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        (d.rows, d.columns, d.values) = (vec![0], vec![1], vec![Data::new(2, Function::Sum)]);
        e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 10, 0)).unwrap();
        let r = l.sheets[0].pivots[0];
        let q = |l: &Workbook, f: &str| {
            let h = &l.sheets[0];
            Ctx::new(l, h, (0, 20), (0, 20)).compute(&crate::parse::compile(f).unwrap())
        };
        assert_eq!((r.f0, r.c0), (10, 0));
        assert_eq!(q(&l, "GETPIVOTDATA(\"Ventas\",A11)"), Some(Num(46.)));
        assert_eq!(q(&l, "GETPIVOTDATA(\"Suma de Ventas\",A11,\"Región\",\"Norte\")"), Some(Num(16.)));
        assert_eq!(q(&l, "GETPIVOTDATA(\"Ventas\",A11,\"Producto\",\"Peras\")"), Some(Num(31.)));
        assert_eq!(q(&l, "GETPIVOTDATA(\"Ventas\",A11,\"Producto\",\"uvas\",\"Región\",\"Este\")"), Some(Num(7.)));
        for bad in ["\"Unidades\",A11", "\"Ventas\",A11,\"Región\",\"Oeste\"", "\"Ventas\",H1"] {
            assert_eq!(q(&l, &format!("GETPIVOTDATA({bad})")), Some(Error(REF)), "{bad}");
        }
    }
    /// What is taken from a table is seen as the table shows it.
    #[test]
    fn with_the_format_of_the_table() {
        let (mut l, mut e) = workbook(&["Zona;Importe", "Sur;1.200,50 €", "Norte;30,00 €"]);
        let mut d = Definition::fresh(0, Range::read("A1:B3").unwrap());
        (d.rows, d.values) = (vec![0], vec![Data::new(1, Function::Sum)]);
        e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 10, 0)).unwrap();
        for (f, x) in [("=IMPORTARDATOSDINAMICOS(\"Importe\";A11)", "1.230,50 €"), ("=IMPORTARDATOSDINAMICOS(\"Importe\";A11;\"Zona\";\"Sur\")*2", "2.401,00 €"), ("=SI.ERROR(IMPORTARDATOSDINAMICOS(\"Importe\";A11;\"Zona\";\"Este\");0)", "0")] {
            e.write(&mut l, 0, vec![(0, 5, f.into())]).unwrap();
            assert_eq!(l.visible(&l.sheets[0], 0, 5), x, "{f}");
            e.undo(&mut l, false);
        }
    }
    #[test]
    fn nested_and_with_several_values() {
        let (mut l, mut e) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        (d.rows, d.values, d.form.subtotal) = (vec![0, 1], vec![Data::new(2, Function::Sum), Data::new(3, Function::Sum)], true);
        e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 10, 0)).unwrap();
        let q = |f: &str| Ctx::new(&l, &l.sheets[0], (0, 20), (0, 20)).compute(&crate::parse::compile(f).unwrap());
        assert_eq!(q("GETPIVOTDATA(\"Unidades\",A11)"), Some(Num(15.)));
        assert_eq!(q("GETPIVOTDATA(\"Ventas\",A11,\"Región\",\"Sur\")"), Some(Num(23.)));
        assert_eq!(q("GETPIVOTDATA(\"Unidades\",A11,\"Región\",\"Sur\",\"Producto\",\"Peras\")"), Some(Num(2.)));
        assert_eq!(q("GETPIVOTDATA(\"Ventas\",A11,\"Producto\",\"Peras\")"), Some(Error(REF)));
    }
}
