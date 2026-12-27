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
        if from == 0 && to >= wide {
            if block.rows.len() == all.len() {
                return Some(self.remove_table(s.0));
            }
            return Some(self.remove_rows(s));
        }
        // Only where each row has its own cells in those columns, and no others.
        let same = |r: &Vec<(usize, usize)>| r.iter().filter(|p| p.0 < to && p.1 > from).eq(all[0].iter().filter(|p| p.0 < to && p.1 > from));
        if block.rows.len() < all.len() || !all.iter().all(same) {
            return None;
        }
        Some(self.remove_columns(s))
    }
    /// The rows that are chosen, or that of the cursor, all at once: one by one, each of them
    /// makes the whole table again.
    pub fn remove_rows(&mut self, s: Selection) -> R<Selection> {
        let s = self.normalized(s);
        let (t, end) = (self.in_table_of(s.0.p)?, self.in_table_of(s.1.p)?);
        if t.table.id != end.table.id {
            return Err("elige celdas de una misma tabla".into());
        }
        let odd = "esta tabla tiene una estructura que no se puede cambiar aquí";
        let (from, to) = (t.row.min(end.row), t.row.max(end.row) + 1);
        let chosen = t.table.children.get(from..to).ok_or(odd)?;
        if chosen.iter().any(|h| matches!(h, Child::E(x) if x.is("sdt"))) || !matches!(chosen.first(), Some(Child::E(x)) if x.is("tr")) {
            return Err(odd.into());
        }
        if rows(&t.table).all(|(k, _)| (from..to).contains(&k)) {
            return self.remove_table(s.0);
        }
        self.step((s.0, s.0), false, |e| {
            let super::table_layout::InTable { parent, i, mut table, .. } = t;
            let mut after = table.children.split_off(to);
            let chosen = table.children.split_off(from);
            let mut gone = table.clone();
            gone.children = chosen;
            let target = e.past(&gone, s.0.p)?;
            let mut last: Option<Elem> = None;
            for h in std::mem::take(&mut gone.children) {
                let Child::E(mut r) = h else {
                    table.children.push(h);
                    continue;
                };
                if !r.is("tr") {
                    table.children.push(Child::E(r));
                    continue;
                }
                let stays = e.doc.track_changes && !e.is_own_row(&r);
                if stays {
                    e.strike_one(&mut r, false);
                }
                let mut r = Child::E(r);
                // Merges that started in one that goes now start in the next one.
                if let Some(l) = last.take() {
                    resolve::hand_over(&l, std::iter::once(&mut r));
                }
                match r {
                    Child::E(r) if !stays => last = Some(r),
                    r => table.children.push(r),
                }
            }
            if let Some(l) = last {
                resolve::hand_over(&l, after.iter_mut());
            }
            table.children.append(&mut after);
            table_styles::forget_places(&mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            e.near(s.0, Some(target))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tracked_wide_tests::*;
    use super::*;

    /// A table of three columns; in the first one the rows go two by two, merged.
    fn table(n: usize) -> Vec<u8> {
        let row = |i: usize| {
            let merged = if i % 2 == 0 { "<w:vMerge w:val=\"restart\"/>" } else { "<w:vMerge/>" };
            format!("<w:tr>{}{}{}</w:tr>", cell(merged, &p(&r(&format!("a{i}")))), cell("", &p(&r(&format!("b{i}")))), cell("", &p(&r(&format!("c{i}")))))
        };
        bytes_of(&format!("{}<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{}</w:tbl>{}", p(&r("before")), (0..n).map(row).collect::<String>(), p(&r("after"))))
    }
    fn at(e: &Editor, t: &str) -> TextPos {
        TextPos { p: *e.ids.iter().find(|p| e.logical(**p) == t).unwrap(), i: 0 }
    }
    fn written(e: &mut Editor) -> String {
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        String::from_utf8(q.part("word/document.xml").unwrap()).unwrap()
    }
    #[test]
    fn rows_at_once_are_as_one_by_one() {
        let bytes = table(9);
        for tracks in [false, true] {
            for (a, b) in [(0, 0), (0, 2), (1, 4), (3, 3), (4, 8), (2, 5)] {
                let begin = || {
                    let mut e = Editor::new(bytes.clone()).unwrap();
                    e.doc.track_changes = tracks;
                    e
                };
                let (mut x, mut y) = (begin(), begin());
                let was = written(&mut x);
                let s = (at(&x, &format!("a{a}")), at(&x, &format!("c{b}")));
                let s = x.remove_rows(s).unwrap();
                let last = (a..=b).map(|k| y.table(at(&y, &format!("a{k}")), false, true).unwrap()).last().unwrap();
                let plain = |s: String| s.split("w:date=\"").map(|p| p.split_once('Z').map_or(p, |x| x.1).to_string()).collect::<String>();
                assert_eq!(plain(written(&mut x)), plain(written(&mut y)), "{tracks} {a}-{b}");
                assert_eq!(x.logical(s.0.p), y.logical(last.0.p), "{tracks} {a}-{b}");
                x.undo(false);
                assert_eq!(written(&mut x), was, "a single step");
            }
        }
    }
    #[test]
    fn thousands_of_rows_cost_what_they_are() {
        let bytes = table(4000);
        for tracks in [false, true] {
            for n in [500, 2000] {
                let mut e = Editor::new(bytes.clone()).unwrap();
                e.doc.track_changes = tracks;
                let s = (at(&e, "a100"), at(&e, &format!("c{}", 99 + n)));
                let t = testdir::CpuTimer::start();
                e.delete_whole_cells(s).unwrap().unwrap();
                let t = t.elapsed();
                println!("{n} rows, tracked {tracks}: {t:?}");
                assert!(t.as_secs_f32() < 2., "{n} rows, tracked {tracks}: {t:?}");
            }
        }
    }
}
