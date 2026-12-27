//! What Enter and Backspace do with a whole table or part of it, as in Word and LibreOffice.
use super::table_grid::places;
use super::table_layout::{cells, rows};
use super::*;

impl Editor {
    /// Enter at the very start of a table that nothing goes before puts a paragraph over it: there
    /// is no other way to write there. `None` anywhere else.
    pub fn split_over_table(&mut self, (a, cur): Selection) -> Option<R<Selection>> {
        if a != cur || cur.i > 0 {
            return None;
        }
        let t = self.in_table_of(cur.p).ok()?;
        let first = rows(&t.table).next().and_then(|r| cells(r.1).next()).and_then(|c| c.elems().find(|x| !x.is("tcPr"))).filter(|x| x.is("p"))?.id;
        let over = &self.root(cur.p).find(t.parent)?.children[..t.i];
        if first != cur.p || over.iter().any(|h| matches!(h, Child::E(x) if x.is("p") || x.is("tbl") || x.is("sdt"))) {
            return None;
        }
        Some(self.step((cur, cur), false, |e| {
            let p = e.e("p", &[]);
            let s = TextPos { p: p.id, i: 0 };
            let mut v = vec![p];
            if e.doc.track_changes {
                e.mark_pasted(&mut v, false);
            }
            e.subst(t.parent, t.i, 0, v.into_iter().map(Child::E).collect());
            Ok((s, s))
        }))
    }
    /// Backspace over whole rows, whole columns or the whole table takes them away, and not only
    /// their text. `None` if the selection is not that.
    pub fn delete_whole_cells(&mut self, s: Selection) -> Option<R<Selection>> {
        let (s, block) = (self.normalized(s), self.cell_block(s.0.p, s.1.p)?);
        let at = *block.rows.first()?.first()?.first()?;
        let t = self.in_table_of(at).ok()?;
        let all: Vec<_> = rows(&t.table).map(|r| places(r.1)).collect();
        let (from, to) = block.columns();
        let wide = all.iter().filter_map(|r| r.last()).map(|p| p.1).max()?;
        let begin = |r: &Vec<Vec<u32>>| r.first().and_then(|c| c.first()).map(|p| TextPos { p: *p, i: 0 });
        if from == 0 && to >= wide {
            if block.rows.len() == all.len() {
                return Some(self.remove_table(s.0));
            }
            let v: Vec<TextPos> = block.rows.iter().map(begin).collect::<Option<_>>()?;
            return Some(self.as_one(|e| v.into_iter().try_fold(s, |_, p| e.table(p, false, true))));
        }
        // Only where each row has its own cells in those columns, and no others.
        let same = |r: &Vec<(usize, usize)>| r.iter().filter(|p| p.0 < to && p.1 > from).eq(all[0].iter().filter(|p| p.0 < to && p.1 > from));
        if block.rows.len() < all.len() || !all.iter().all(same) {
            return None;
        }
        let v: Vec<TextPos> = block.rows[0].iter().map(|c| c.first().map(|p| TextPos { p: *p, i: 0 })).collect::<Option<_>>()?;
        Some(self.as_one(|e| v.into_iter().try_fold(s, |_, p| e.table(p, true, true))))
    }
}
