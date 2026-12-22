//! A list seen one record at a time: a row of titles and, below, a row for each record.
use crate::edit::{Axis2, Editor, R};
use crate::{Range, Workbook, MAX_ROWS};

impl Editor {
    /// One more record below the list, with the formats and the formulas of the last one.
    /// `values`: the texts of its columns; `None`, what the formula gives. Returns the list.
    pub fn add_record(&mut self, l: &mut Workbook, i: usize, list: Range, values: &[Option<String>]) -> R<Range> {
        let new = Range { f0: list.f1 + 1, f1: list.f1 + 1, ..list };
        if new.f0 >= MAX_ROWS {
            return Err("No cabe en la hoja".into());
        }
        let h = l.sheets.get(i).ok_or("la hoja ya no está")?;
        if h.in_range(new).any(|(_, x)| x.kind != crate::Kind::Blank || x.formula) {
            return Err("Debajo de la lista hay otras cosas: no cabe otro registro".into());
        }
        let table = h.tables.iter().position(|t| t.range == list && !t.totals);
        self.joined(l, |e, l| {
            if list.f1 > list.f0 {
                let last = Range { f0: list.f1, ..list };
                let mut what = Self::copy(l, i, last, String::new(), false);
                what.notes.clear();
                e.paste(l, i, new, &what, false)?;
            }
            let v = values.iter().zip(list.c0..=list.c1).filter_map(|(t, c)| Some((new.f0, c, t.clone()?))).collect();
            e.write(l, i, v)?;
            let list = Range { f1: new.f1, ..list };
            if let Some(k) = table.filter(|k| l.sheets[i].tables.get(*k).is_some_and(|t| t.range != list)) {
                e.resize_table(l, i, k, list)?;
            }
            Ok(list)
        })
    }
    /// Takes a record out: those below go up. Returns the list.
    pub fn remove_record(&mut self, l: &mut Workbook, i: usize, list: Range, row: u32) -> R<Range> {
        if row <= list.f0 || row > list.f1 {
            return Err("la fila ya no está".into());
        }
        self.remove_cells(l, i, Range { f0: row, f1: row, ..list }, Axis2::Rows)?;
        Ok(Range { f1: list.f1 - 1, ..list })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;

    #[test]
    fn records_are_added_and_removed() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let t = |s: &str| s.to_string();
        e.write(&mut l, 0, vec![(0, 0, t("Cosa")), (0, 1, t("Precio")), (0, 2, t("Doble")), (1, 0, t("a")), (1, 1, t("5")), (1, 2, t("=B2*2")), (3, 5, t("aparte"))]).unwrap();
        let list = Range::read("A1:C2").unwrap();
        let list = e.add_record(&mut l, 0, list, &[Some(t("b")), Some(t("7")), None]).unwrap();
        assert_eq!(list, Range::read("A1:C3").unwrap());
        let see = |l: &Workbook, f, c| l.visible(&l.sheets[0], f, c);
        assert_eq!((see(&l, 2, 0), see(&l, 2, 2)), (t("b"), t("14")));
        let list = e.remove_record(&mut l, 0, list, 1).unwrap();
        assert_eq!((see(&l, 1, 0), see(&l, 1, 2), see(&l, 3, 5)), (t("b"), t("14"), t("aparte")));
        e.undo(&mut l, false).unwrap();
        // The record goes in one step.
        e.undo(&mut l, false).unwrap();
        assert_eq!((see(&l, 1, 0), see(&l, 2, 0), see(&l, 2, 2)), (t("a"), t(""), t("")));
        e.write(&mut l, 0, vec![(2, 1, t("x"))]).unwrap();
        assert!(e.add_record(&mut l, 0, Range::read("A1:C2").unwrap(), &[None, None, None]).is_err());
        assert!(e.remove_record(&mut l, 0, list, 0).is_err());
    }
}
