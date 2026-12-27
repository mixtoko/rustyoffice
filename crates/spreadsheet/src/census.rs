//! What a sheet has, or the whole workbook: how many of each thing.
use crate::{Content, Kind, Sheet, Workbook};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Census {
    /// Cells that say something, and those of them that work it out.
    pub cells: usize,
    pub formulas: usize,
    pub tables: usize,
    pub pivots: usize,
    pub charts: usize,
    pub pictures: usize,
    /// Any other thing over the cells.
    pub others: usize,
    pub comments: usize,
    pub links: usize,
}
impl Census {
    pub fn of(h: &Sheet) -> Census {
        let mut n = Census { tables: h.tables.len(), pivots: h.pivots.len(), comments: h.comments.keys().filter(|k| !h.threads.contains_key(k)).count() + h.threads.len(), links: h.links.len(), ..Census::default() };
        for i in 0..h.rows.len() {
            for c in h.row_range(i) {
                n.cells += (c.formula || c.kind != Kind::Blank) as usize;
                n.formulas += c.formula as usize;
            }
        }
        for o in &h.objects {
            match o.content {
                Content::Chart(_) => n.charts += 1,
                Content::Image(_) => n.pictures += 1,
                _ => n.others += 1,
            }
        }
        n
    }
    pub fn whole(l: &Workbook) -> Census {
        l.sheets.iter().map(|h| Census::of(h)).fold(Census::default(), |a, b| Census { cells: a.cells + b.cells, formulas: a.formulas + b.formulas, tables: a.tables + b.tables, pivots: a.pivots + b.pivots, charts: a.charts + b.charts, pictures: a.pictures + b.pictures, others: a.others + b.others, comments: a.comments + b.comments, links: a.links + b.links })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::{workbook, SALES};

    #[test]
    fn counts_what_there_is() {
        let (mut l, mut e) = workbook(SALES);
        let n = Census::of(&l.sheets[0]);
        assert!(n.cells == 27 && n.pivots == 0, "{n:?}");
        e.write(&mut l, 0, vec![(20, 0, "=1+1".into()), (21, 0, "x".into())]).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        e.write(&mut l, 1, vec![(0, 0, "7".into())]).unwrap();
        let after = Census::of(&l.sheets[0]);
        assert_eq!((after.cells, after.formulas), (n.cells + 2, n.formulas + 1));
        assert_eq!(Census::whole(&l).cells, n.cells + 3);
    }
}
