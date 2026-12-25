//! Merging and splitting cells and tables with the changes tracked. Word and LibreOffice know of
//! rows that come and go, and not of cells that are merged: the rows that change are struck out,
//! and there are new ones after them.
use super::*;
use super::table_layout::{cells, rows, vmerge};

/// A cell of a row goes on with the one above it.
fn goes_on(r: &Elem) -> bool {
    cells(r).any(|c| vmerge(c) == Some(false))
}
fn row(t: &Elem, k: usize) -> Option<&Elem> {
    if let Child::E(r) = t.children.get(k)? { Some(r) } else { None }
}

impl Editor {
    /// Two states of a table with the same rows: the ones that are not alike are struck out as they
    /// were, and then come the others. Also which paragraph is each one of theirs. Without
    /// tracking it is the second one.
    pub(super) fn note_rows(&mut self, mut was: Elem, now: Elem, at: u32) -> R<(Elem, HashMap<u32, u32>)> {
        let ks: Vec<usize> = rows(&was).map(|x| x.0).collect();
        let alike = |k: &usize| row(&was, *k) == row(&now, *k);
        let (Some(mut a), Some(mut b)) = (ks.iter().position(|k| !alike(k)), ks.iter().rposition(|k| !alike(k))) else { return Ok((now, HashMap::new())) };
        if !self.doc.track_changes || was.children.len() != now.children.len() {
            return Ok((now, HashMap::new()));
        }
        // Cells merged with others above or below go with them.
        let merged = |n: usize| [&was, &now].into_iter().any(|t| row(t, ks[n]).is_some_and(goes_on));
        while a > 0 && merged(a) {
            a -= 1;
        }
        while b + 1 < ks.len() && merged(b + 1) {
            b += 1;
        }
        let these = &ks[a..=b];
        if these.iter().filter_map(|k| row(&was, *k)).all(|r| self.is_own_row(r)) {
            return Ok((now, HashMap::new()));
        }
        let new: Vec<Elem> = these.iter().filter_map(|k| row(&now, *k)).filter(|r| !self.is_gone(r)).cloned().collect();
        let (new, ids) = self.copies(&new, at)?;
        self.put_rows(&mut was, these, new);
        table_styles::forget_places(&mut was);
        Ok((was, ids))
    }
    /// The rows from one on are struck out, and are in a new table after an empty paragraph.
    pub(super) fn split_tracked(&mut self, (parent, i): (u32, usize), t: Elem, rs: &[usize], from: usize, sel: Selection) -> R<Selection> {
        let rest: Vec<usize> = rs.iter().copied().filter(|k| *k >= from).collect();
        let mut b = t.childless();
        b.children = t.children.iter().enumerate().filter(|(k, h)| match h {
            Child::E(x) if x.is("tr") => *k >= from && !self.is_gone(x),
            _ => true,
        }).map(|x| x.1.clone()).collect();
        // If others have deleted all of them, there is nothing to be in it.
        let b = Some(b).filter(|b| rows(b).next().is_some());
        let (mut v, _) = self.copies(b.as_slice(), sel.1.p)?;
        let mut a = t;
        self.put_rows(&mut a, &rest, vec![]);
        table_styles::forget_places(&mut a);
        for b in &mut v {
            table_styles::forget_places(b);
            self.not_over_others(b);
        }
        let p = self.e("p", &[]);
        let s = TextPos { p: p.id, i: 0 };
        v.insert(0, p);
        self.mark_pasted(&mut v, false);
        let v = std::iter::once(a).chain(v).map(Child::E).collect();
        self.subst(parent, i, 1, v);
        Ok((s, s))
    }
    /// The rows of the next one are struck out there and new at the end of the first.
    pub(super) fn join_tracked(&mut self, (parent, i, j): (u32, usize, usize), mut a: Elem, next: &Elem, sel: Selection) -> R<Selection> {
        let more: Vec<Elem> = next.elems().filter(|r| r.is("tr") && !self.is_gone(r)).cloned().collect();
        let (more, _) = self.copies(&more, sel.1.p)?;
        self.put_rows(&mut a, &[], more);
        table_styles::forget_places(&mut a);
        self.subst(parent, i, 1, vec![Child::E(a)]);
        self.put_struck(parent, i + 1, j - i, vec![]);
        Ok(sel)
    }
}
