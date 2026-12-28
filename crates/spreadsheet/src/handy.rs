//! What is asked for with the right button and done at once: the rows like this cell, and objects that
//! go to another sheet.
use crate::edit::{Editor, R};
use crate::filter::Criterion;
use crate::objects_many::Item;
use crate::{Range, Workbook};

/// In what the rows that stay are like the cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alike {
    Value,
    Background,
    Letters,
}

impl Editor {
    /// Leaves only the rows that have in that column what the cell has. If its table or the sheet has no
    /// filter yet, `new` is the list that gets one. One step.
    pub fn filter_like(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), what: Alike, new: Range) -> R<()> {
        let h = l.sheets.get(i).ok_or("Esa hoja ya no existe")?;
        let table = h.tables.iter().position(|t| t.range.contains(f, c));
        // Away from the list that has the filter there is nothing to filter.
        let list = match table {
            Some(k) => h.tables[k].range,
            None => h.filter.as_ref().map_or(new, |g| g.range),
        };
        if f <= list.f0 || table.is_some() && f > list.f1 || c < list.c0 || c > list.c1 {
            return Err("Elige una celda de los datos, debajo de su título".into());
        }
        let by = match what {
            Alike::Value => {
                let t = l.visible(h, f, c).trim().to_lowercase();
                Criterion::Values([t].into())
            }
            Alike::Background | Alike::Letters => {
                let background = what == Alike::Background;
                let color = l.shown_color(h, f, c, background);
                return self.whole(l, (i, list), |s, l| {
                    s.unrecorded(|s| match table {
                        Some(k) => s.filter_table_color(l, i, k, c, background, color),
                        None => {
                            if l.sheets[i].filter.is_none() {
                                s.filter_values(l, i, Some(new))?;
                            }
                            s.filter_by_color(l, i, c, background, color)
                        }
                    })
                });
            }
        };
        match table {
            Some(k) => self.filter_table(l, i, k, c, Some(by)),
            None => self.filter_by(l, i, c, Some(by), Some(new)),
        }
    }
    /// Takes some objects to another sheet, to the same place, or to a new one after theirs. Their
    /// charts go on reading the same cells. One step. Returns the sheet and what they are there.
    pub fn move_items_to(&mut self, l: &mut Workbook, i: usize, items: &[Item], to: Option<usize>) -> R<(usize, Vec<Item>)> {
        if to == Some(i) || to.is_some_and(|j| j >= l.sheets.len()) {
            return Err("Esa hoja ya no existe".into());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let v = s.copy_items(l, i, items);
                if v.is_empty() || v.left_out > 0 {
                    return Err("Este objeto no se puede copiar".into());
                }
                let j = match to {
                    Some(j) => j,
                    None => s.add_sheet(l, i)?,
                };
                let [x, y, ..] = v.bbox();
                let new = s.paste_items(l, j, if to.is_none() { (20., 20.) } else { (x, y) }, &v, true, "Datos del gráfico")?;
                s.remove_items(l, i, items)?;
                Ok((j, new))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Content;

    fn list() -> (Editor, Workbook) {
        let (l, e) = crate::pivot::tests::workbook(&["fruta;kilos", "pera;1", "uva;2", "Pera;3", ";4"]);
        (e, l)
    }
    const ALL: Range = Range { f0: 0, c0: 0, f1: 4, c1: 1 };
    fn seen(l: &Workbook) -> Vec<u32> {
        (1..5).filter(|f| !l.sheets[0].filtered(*f)).collect()
    }

    #[test]
    fn the_rows_like_a_cell() {
        let (mut e, mut l) = list();
        assert!(e.filter_like(&mut l, 0, (0, 0), Alike::Value, ALL).is_err());
        e.filter_like(&mut l, 0, (1, 0), Alike::Value, ALL).unwrap();
        assert_eq!(seen(&l), [1, 3]);
        // The filter comes with it, and goes with it.
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].filter.is_none());
        assert_eq!(seen(&l), [1, 2, 3, 4]);
        // A blank one is like the other blank ones.
        e.filter_like(&mut l, 0, (4, 0), Alike::Value, ALL).unwrap();
        assert_eq!(seen(&l), [4]);
        // On top of the one there is.
        e.filter_like(&mut l, 0, (4, 1), Alike::Value, ALL).unwrap();
        assert_eq!(l.sheets[0].filter.as_ref().unwrap().criteria.len(), 2);
    }
    #[test]
    fn the_rows_of_a_colour() {
        let (mut e, mut l) = list();
        for f in [2, 4] {
            e.style(&mut l, 0, Range { f0: f, c0: 0, f1: f, c1: 1 }, &|_, _| vec![crate::Restyle::Fill(Some(0xFFFF00))]).unwrap();
        }
        e.filter_like(&mut l, 0, (2, 1), Alike::Background, ALL).unwrap();
        assert_eq!(seen(&l), [2, 4]);
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].filter.is_none() && seen(&l).len() == 4);
        // Those without one.
        e.filter_like(&mut l, 0, (1, 1), Alike::Background, ALL).unwrap();
        assert_eq!(seen(&l), [1, 3]);
    }
    #[test]
    fn a_chart_goes_to_another_sheet() {
        let (mut e, mut l) = list();
        let k = e.insert_chart(&mut l, 0, ALL, 0).unwrap();
        let reads = |l: &Workbook, i: usize| l.sheets[i].objects.iter().filter(|o| matches!(o.content, Content::Chart(_))).count();
        let (j, v) = e.move_items_to(&mut l, 0, &[Item::Object(k)], None).unwrap();
        assert_eq!((j, v.len(), l.sheets.len()), (1, 1, 2));
        assert_eq!((reads(&l, 0), reads(&l, 1)), (0, 1));
        // It goes on reading where it did.
        e.write(&mut l, 0, vec![(1, 1, "70".into())]).unwrap();
        let q = e.bytes(&l).unwrap();
        let back = Workbook::from_package(&mut ooxml::Package::from_bytes(q).unwrap(), &mut |_| {}).unwrap();
        assert_eq!((reads(&back, 0), reads(&back, 1)), (0, 1));
        let Content::Chart(c) = &back.sheets[1].objects[0].content else { panic!() };
        assert!(format!("{c:?}").contains("70"), "{c:?}");
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.sheets.len(), reads(&l, 0)), (1, 1));
        assert!(e.move_items_to(&mut l, 0, &[Item::Object(0)], Some(0)).is_err());
    }
}
