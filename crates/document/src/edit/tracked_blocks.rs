//! With the changes tracked, what edits whole blocks and not a text: paragraphs that are moved or
//! sorted, tables, rows and cells. What was there stays, struck out, and what takes its place is new.
use super::*;

/// The paragraphs in some blocks, in order.
fn paragraphs(v: &[Elem]) -> Vec<u32> {
    let mut ids = vec![];
    v.iter().for_each(|x| x.walk(&mut |y| if y.is("p") { ids.push(y.id) }));
    ids
}
fn elems(v: Vec<Child>) -> Vec<Elem> {
    v.into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }).collect()
}

/// How much there is in it that is not struck out: letters, pictures, notes and the like.
fn live(e: &Elem) -> usize {
    match e.local() {
        "del" | "moveFrom" | "delText" | "tcPr" | "trPr" | "pPr" | "rPr" | "tblPr" => 0,
        "t" => e.text().chars().count(),
        "tab" | "br" | "drawing" | "pict" | "object" | "footnoteReference" | "endnoteReference" | "sym" | "oMath" | "fldChar" | "noBreakHyphen" => 1,
        _ => e.elems().map(live).sum(),
    }
}
/// Paragraphs whose end is struck out are one with the next, for what is copied to be as it is seen.
pub(super) fn joined(mut v: Vec<Elem>) -> Vec<Elem> {
    let mut k = v.len().saturating_sub(1);
    while k > 0 {
        k -= 1;
        if v[k].is("p") && v[k + 1].is("p") && resolve::mark_change(&v[k]).is_some_and(resolve::deletes) {
            let mut all = Elem::new(0, "body");
            all.children.extend(v.drain(k..k + 2).map(Child::E));
            resolve::resolve(&mut all, true);
            v.splice(k..k, elems(all.children));
            k = k.min(v.len().saturating_sub(1));
        }
    }
    v
}
/// The same in each cell: a paragraph that is only there struck out would be an empty line of the copy.
pub(super) fn join_cells(t: &mut Elem) {
    t.walk_mut(&mut |c| {
        if !c.is("tc") || !c.elems().any(|x| resolve::mark_change(x).is_some_and(resolve::deletes)) {
            return;
        }
        let (pr, rest): (Vec<Child>, Vec<Child>) = std::mem::take(&mut c.children).into_iter().partition(|h| matches!(h, Child::E(y) if y.is("tcPr")));
        c.children = pr;
        c.children.extend(joined(elems(rest)).into_iter().map(Child::E));
    });
}
impl Editor {
    /// A block that is there only because its deletion is not accepted yet.
    pub(super) fn is_gone(&self, e: &Elem) -> bool {
        match e.local() {
            "p" => resolve::mark_change(e).is_some_and(resolve::deletes) && runs(&self.fonts(e.id)).all(|(_, x)| x.deleted || x.len == 0),
            "tr" => e.child("trPr").is_some_and(|q| q.child("del").is_some()),
            _ => whole_text::struck_table(e),
        }
    }
    /// Copies of some blocks that go to another place, to be put at `at`, with their own notes, comments and names; and which
    /// paragraph of the copy is each one of theirs.
    pub(super) fn copies(&mut self, v: &[Elem], at: u32) -> R<(Vec<Elem>, HashMap<u32, u32>)> {
        let mut new: Vec<Elem> = v.iter().map(|x| self.tree.copy(x)).collect();
        let ids = paragraphs(v).into_iter().zip(paragraphs(&new)).collect();
        self.names_to_move(&mut new, false);
        self.make_own(&mut new, at)?;
        Ok((new, ids))
    }
    /// Where a place is in a copy: what was struck out is not in it.
    pub(super) fn in_copy(&self, s: TextPos, ids: &HashMap<u32, u32>) -> TextPos {
        let Some(p) = ids.get(&s.p) else { return s };
        let gone: u32 = runs(&self.fonts(s.p)).filter(|(a, x)| x.deleted && *a < s.i).map(|(a, x)| x.len.min(s.i - a)).sum();
        TextPos { p: *p, i: s.i - gone }
    }
    /// Where a place is in some blocks once they are [`joined`], without what is struck out.
    pub(super) fn in_line(&self, s: TextPos, v: &[Elem]) -> TextPos {
        let Some(k) = v.iter().position(|x| x.id == s.p) else { return self.in_copy(s, &HashMap::from([(s.p, s.p)])) };
        let goes_on = |x: &Elem| x.is("p") && resolve::mark_change(x).is_some_and(resolve::deletes);
        let first = (0..k).rev().take_while(|j| goes_on(&v[*j])).last().unwrap_or(k);
        let last = (k..v.len()).find(|j| !goes_on(&v[*j]) || v.get(j + 1).is_none_or(|x| !x.is("p"))).unwrap_or(k);
        let before: u32 = v[first..k].iter().map(|x| self.shown_text(x.id).len() as u32).sum();
        let i = before + self.in_copy(s, &HashMap::from([(s.p, s.p)])).i;
        // The one that stays of them all.
        let p = joined(v[first..=last].to_vec()).first().map_or(s.p, |x| x.id);
        TextPos { p, i }
    }
    /// The text of a paragraph without what is struck out.
    pub(super) fn shown_text(&self, p: u32) -> String {
        let t = self.logical(p);
        runs(&self.fonts(p)).filter(|(_, x)| !x.deleted).filter_map(|(a, x)| t.get(a as usize..(a + x.len) as usize)).collect()
    }
    /// The rows and cells this author has deleted that the ends of a selection are in, and how much there is to be seen in each.
    pub(super) fn struck_rows_at(&self, sel: Selection) -> Vec<(u32, usize)> {
        if !self.doc.track_changes || !self.doc.has_changes {
            return vec![];
        }
        let struck = |x: &&Elem| {
            let m = match x.local() {
                "tr" => x.child("trPr").and_then(|q| q.child("del")),
                "tc" => x.child("tcPr").and_then(|q| q.child("cellDel")),
                _ => None,
            };
            m.is_some_and(|m| self.is_own(m))
        };
        let mut v: Vec<(u32, usize)> = vec![];
        for p in std::iter::once(sel.0.p).chain((sel.1.p != sel.0.p).then_some(sel.1.p)) {
            let (r, Some(c)) = (self.root(p), self.path(p)) else { continue };
            for x in (0..c.len()).filter_map(|k| r.at_path(&c[..k])).filter(struck) {
                if !v.iter().any(|y| y.0 == x.id) {
                    v.push((x.id, live(x)));
                }
            }
        }
        v
    }
    /// What is written in a row or a column that was deleted would be lost with it on accepting: it
    /// stays, with what it had still struck out.
    pub(super) fn revive_rows(&mut self, rows: Vec<(u32, usize)>) -> R<()> {
        for (id, was) in rows {
            let root = &self.tree.root;
            let Some(mut path) = root.path(id) else { continue };
            if root.at_path(&path).is_some_and(|x| x.is("tc") && live(x) > was) {
                self.revive_column(id);
                continue;
            }
            let Some(mut x) = root.at_path(&path).filter(|x| live(x) > was).cloned() else { continue };
            let Some(i) = path.pop() else { continue };
            let Some(parent) = root.at_path(&path).map(|x| x.id) else { continue };
            if let Some(q) = x.child_mut("trPr") {
                q.remove("del");
            }
            self.touched.insert(id);
            self.subst(parent, i, 1, vec![Child::E(x)]);
        }
        Ok(())
    }
    /// All the cells of a column go or none does.
    fn revive_column(&mut self, cell: u32) {
        let root = &self.tree.root;
        let Some(path) = root.path(cell) else { return };
        let Some(k) = (0..path.len()).rev().find(|k| root.at_path(&path[..*k]).is_some_and(|x| x.is("tbl"))) else { return };
        let Some(mut t) = root.at_path(&path[..k]).cloned() else { return };
        let Some(parent) = k.checked_sub(1).and_then(|k| root.at_path(&path[..k])).map(|x| x.id) else { return };
        let Some(v) = crate::compare::table_cells::columns(&t).into_iter().find(|v| v.contains(&cell)) else { return };
        t.walk_mut(&mut |x| if x.is("tc") && v.contains(&x.id) {
            x.child_mut("tcPr").map(|q| q.remove("cellDel"));
        });
        self.touched.insert(t.id);
        self.subst(parent, path[k - 1], 1, vec![Child::E(t)]);
    }
    /// Strikes out some blocks whole. What this author had just inserted goes.
    pub(super) fn struck_blocks(&mut self, v: Vec<Child>) -> Vec<Child> {
        let mut o = vec![];
        for h in v {
            let mut e = match h {
                Child::E(e) => e,
                h => {
                    o.push(h);
                    continue;
                }
            };
            match e.local() {
                "p" => {
                    let new = self.is_new(&e);
                    let mut f = self.fonts(e.id);
                    let empty = anchors::empty_anchors(&e);
                    let n = len(&f);
                    if self.strike_at(&mut e, &mut f, 0, n) > 0 {
                        anchors::drop_emptied(&mut e, &empty);
                    }
                    if new {
                        continue;
                    }
                    let mut own = HashSet::new();
                    e.walk(&mut |x| if x.is("commentRangeStart") { own.extend(x.attr("id")) });
                    self.strike_rest(&mut e, &own);
                    self.mark_paragraph(&mut e, "del");
                }
                "tbl" => {
                    if !self.strike_table(&mut e, false) {
                        continue;
                    }
                }
                "sdt" | "customXml" => {
                    let c = if e.is("sdt") { e.child_mut("sdtContent") } else { Some(&mut e) };
                    if let Some(c) = c {
                        c.children = self.struck_blocks(std::mem::take(&mut c.children));
                        if !c.elems().any(|x| !x.local().ends_with("Pr")) {
                            continue;
                        }
                    }
                }
                _ => {}
            }
            self.touched.insert(e.id);
            o.push(Child::E(e));
        }
        o
    }
    /// What takes no room in the text goes with the paragraph too, but for the signs of the comments
    /// that do not begin in it: LibreOffice would delete all that they are about.
    fn strike_rest(&mut self, e: &mut Elem, comments: &HashSet<String>) {
        for h in e.children.iter_mut() {
            let Child::E(x) = h else { continue };
            if x.is("r") && x.child("commentReference").and_then(|c| c.attr("id")).is_some_and(|id| !comments.contains(&id)) {
                continue;
            }
            if x.is("r") {
                let mut w = self.rev_mark("del");
                let mut r = std::mem::replace(x, Elem::new(0, "r"));
                resolve::mark_deleted(&mut r);
                w.children.push(Child::E(r));
                *x = w;
            } else if matches!(x.local(), "hyperlink" | "fldSimple" | "smartTag" | "sdt" | "sdtContent" | "ins" | "moveTo") {
                self.strike_rest(x, comments);
            }
        }
    }
    /// Puts some blocks in the place of others. With the changes tracked, after them.
    pub(super) fn replace_blocks(&mut self, parent: u32, i: usize, n: usize, new: Vec<Child>, at: u32) -> R<()> {
        if !self.doc.track_changes {
            self.subst(parent, i, n, new);
            return Ok(());
        }
        let mut new = elems(new);
        self.names_to_move(&mut new, false);
        self.make_own(&mut new, at)?;
        self.put_struck(parent, i, n, new);
        Ok(())
    }
    /// The same with what is already a copy.
    pub(super) fn put_struck(&mut self, parent: u32, i: usize, n: usize, mut new: Vec<Elem>) {
        let old = self.root(parent).find(parent).and_then(|x| x.children.get(i..i + n)).map(|v| v.to_vec()).unwrap_or_default();
        let table = old.iter().any(|h| matches!(h, Child::E(x) if x.is("tbl")));
        let mut v = self.struck_blocks(old);
        self.mark_pasted(&mut new, false);
        v.extend(new.into_iter().map(Child::E));
        let to = i + v.len();
        self.subst(parent, i, n, v);
        if table && to == i {
            self.end_before(parent, i, false);
        }
        let ends = self.root(parent).find(parent).and_then(|x| self.loose_end(&x.children, to));
        for (k, x) in ends.map(|v| self.moved_marks(v)).unwrap_or_default() {
            self.subst(parent, k, 1, vec![Child::E(x)]);
        }
    }
    /// A paragraph whose end is struck out and that a table followed was one alone; once the table
    /// goes, or is accepted that it does, it would be joined to what is after it. A new end keeps them apart;
    /// also with nothing seen in it, if it `stays` for what is going to be written.
    pub(super) fn end_before(&mut self, parent: u32, at: usize, stays: bool) {
        let Some(e) = self.root(parent).find(parent) else { return };
        let block = |h: &&Child| matches!(h, Child::E(x) if resolve::is_block(x));
        let is = |h: Option<&Child>| matches!(h, Some(Child::E(x)) if x.is("p"));
        if !is(e.children.get(at..).unwrap_or_default().iter().find(block)) {
            return;
        }
        let goes_on = |h: &&Child| matches!(h, Child::E(x) if x.is("p") && resolve::mark_change(x).is_some_and(resolve::deletes));
        let struck = |h: &&Child| matches!(h, Child::E(x) if x.is("tbl") && whole_text::struck_table(x));
        let seen = e.children[..at].iter().rev().filter(block).skip_while(struck).take_while(goes_on).any(|h| matches!(h, Child::E(x) if stays || live(x) > 0));
        if seen {
            let mut p = self.e("p", &[]);
            self.mark_paragraph(&mut p, "ins");
            self.touched.insert(p.id);
            self.subst(parent, at, 0, vec![Child::E(p)]);
        }
    }
    /// The end of the last paragraph of a cell, or of one before a table, cannot come or go: when
    /// that paragraph does, what changes is the end of the one before. Only among paragraphs alike,
    /// as the one that stays has the format of the last.
    fn settle_end(&mut self, v: &mut [Child]) {
        let ends = self.loose_end(v, v.len());
        for (k, x) in ends.map(|v| self.moved_marks(v)).unwrap_or_default() {
            v[k] = Child::E(x);
        }
    }
    /// The paragraphs that end like that beside a place, each with the mark it has to have. Only
    /// those that have come or gone are gone through, and the one before them.
    fn loose_end(&self, v: &[Child], at: usize) -> Option<Vec<(usize, Elem, Option<Elem>)>> {
        const MOST: usize = 1000;
        let sign = |x: &Elem| matches!(x.local(), "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "proofErr");
        // Its own mark, if all of it came or went with it.
        let whole = |x: &Elem| -> Option<Elem> {
            let mut marks = x.child("pPr")?.child("rPr")?.elems().filter(|m| changes::is_rev(m));
            let m = marks.next().filter(|m| self.is_own(m))?;
            let same = |y: &Elem| y.local() == m.local() && self.is_own(y) || y.is("pPr") || sign(y);
            (marks.next().is_none() && x.elems().all(same)).then(|| m.clone())
        };
        let mut end = at;
        while let Some(h) = v.get(end) {
            match h {
                Child::E(x) if x.is("p") => drop(whole(x)?),
                Child::E(x) if !sign(x) => break,
                _ => {}
            }
            end += 1;
            if end - at > MOST {
                return None;
            }
        }
        let (mut row, mut marks) = (vec![], vec![]);
        for k in (end.saturating_sub(MOST)..end).rev() {
            match &v[k] {
                Child::E(x) if x.is("p") => {
                    row.push((k, x));
                    match whole(x) {
                        Some(m) => marks.push(m),
                        None => break,
                    }
                }
                Child::E(x) if !sign(x) => return None,
                _ => {}
            }
        }
        if marks.is_empty() || row.len() == marks.len() {
            return None;
        }
        let look = |x: &Elem| {
            let q = x.child("pPr").map(|q| {
                let mut q = q.clone();
                changes::drop_marks(&mut q);
                if q.child("rPr").is_some_and(|r| r.children.is_empty()) {
                    q.remove("rPr");
                }
                q
            });
            q.iter().flat_map(|q| q.elems()).map(|y| format!("{:?}", y.to_node())).collect::<Vec<_>>()
        };
        let before = row[marks.len()].1;
        let first = look(before);
        let q = before.child("pPr");
        let plain = !q.and_then(|q| q.child("rPr")).is_some_and(|r| r.elems().any(changes::is_rev));
        if !plain || q.is_some_and(|q| q.child("sectPr").is_some() || q.child("pPrChange").is_some()) || row.iter().any(|x| look(x.1) != first) {
            return None;
        }
        Some(row.into_iter().zip(std::iter::once(None).chain(marks.into_iter().map(Some))).map(|((k, x), m)| (k, x.clone(), m)).collect())
    }
    fn moved_marks(&mut self, v: Vec<(usize, Elem, Option<Elem>)>) -> Vec<(usize, Elem)> {
        let mut o = vec![];
        for (k, mut x, m) in v {
            if x.child("pPr").is_none() {
                let q = self.e("pPr", &[]);
                x.children.insert(0, Child::E(q));
            }
            if let Some(q) = x.child_mut("pPr") {
                changes::drop_marks(q);
                if let Some(m) = m {
                    if q.child("rPr").is_none() {
                        let r = self.e("rPr", &[]);
                        insert(q, r, PPR_ORDER);
                    }
                    if let Some(r) = q.child_mut("rPr") {
                        r.children.insert(0, Child::E(m));
                    }
                }
            }
            o.push((k, x));
        }
        o
    }
    /// A row that is new, with all it holds.
    pub(super) fn mark_row(&mut self, r: &mut Elem) {
        clear_changes(r);
        self.mark_cells(r);
        self.row_properties(r);
        let w = self.rev_mark("ins");
        if let Some(q) = r.child_mut("trPr") {
            q.children.push(Child::E(w));
        }
    }
    /// Deletes a row, or leaves it struck out. Returns whether it is still there.
    pub(super) fn strike_row(&mut self, table: &mut Elem, k: usize) -> bool {
        let Some(Child::E(r)) = table.children.get_mut(k) else { return false };
        if self.doc.track_changes && !self.is_own_row(r) {
            self.strike_one(r, false);
            return true;
        }
        table.children.remove(k);
        false
    }
    /// The rest of the rows struck out, and new ones in their place, at the end of the table.
    pub(super) fn put_rows(&mut self, table: &mut Elem, old: &[usize], new: Vec<Elem>) {
        // From the first one on: each paragraph is looked for from the one before it.
        let mut gone = 0;
        for k in old {
            gone += !self.strike_row(table, *k - gone) as usize;
        }
        let end = old.last().map_or(table.children.len(), |k| k + 1 - gone);
        let new: Vec<Child> = new
            .into_iter()
            .map(|mut r| {
                self.mark_row(&mut r);
                Child::E(r)
            })
            .collect();
        table.children.splice(end..end, new);
    }
    /// What a cell, or another holder of text, has now, instead of what it had.
    pub(super) fn put_in_cell(&mut self, c: &mut Elem, new: Vec<Child>) {
        let (keep, old): (Vec<Child>, Vec<Child>) = std::mem::take(&mut c.children).into_iter().partition(|h| matches!(h, Child::E(y) if y.is("tcPr")));
        c.children = keep;
        if !self.doc.track_changes {
            c.children.extend(new);
            return;
        }
        let old = self.struck_blocks(old);
        c.children.extend(old);
        let mut new = elems(new);
        self.mark_pasted(&mut new, false);
        c.children.extend(new.into_iter().map(Child::E));
        self.settle_end(&mut c.children);
    }
    /// Where the cursor goes when something that begins `from` a paragraph, or with it, goes: to what
    /// comes after, though it stays there struck out.
    pub(super) fn past(&self, e: &Elem, from: u32) -> R<u32> {
        let its: HashSet<u32> = paragraphs(std::slice::from_ref(e)).into_iter().collect();
        let k = self.order.get(&from).copied().unwrap_or(0);
        let left = |p: &&u32| !its.contains(p);
        let after = self.ids.iter().filter(left).nth(k);
        after.or_else(|| self.ids.iter().rev().find(left)).copied().ok_or_else(|| "el documento se quedaría sin texto".into())
    }
    /// The first paragraph of an element.
    pub(super) fn first_in(&self, e: &Elem) -> Option<u32> {
        paragraphs(std::slice::from_ref(e)).first().copied()
    }
    /// Strikes out a stretch of a paragraph and puts a copy of it after, in the link `h` or in none.
    /// Returns where the copy is.
    pub(super) fn redo_stretch(&mut self, x: &mut Elem, (a, b): (u32, u32), h: Option<Elem>) -> R<u32> {
        let (p, mut f) = (x.id, self.fonts(x.id));
        let mut y = x.clone();
        let kb = self.split_to_top(&mut y, &f, b);
        let n = y.children.len();
        let ka = self.split_to_top(&mut y, &f, a);
        let mut inside = h.unwrap_or_else(|| self.e("p", &[]));
        inside.children.clear();
        fn take(v: Vec<Child>, o: &mut Vec<Child>) {
            for h in v {
                match h {
                    // No links inside links.
                    Child::E(e) if matches!(e.local(), "hyperlink" | "ins" | "moveTo") => take(e.children, o),
                    Child::E(e) if matches!(e.local(), "r" | "sdt" | "fldSimple" | "smartTag" | "oMath" | "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd") => o.push(Child::E(e)),
                    _ => {}
                }
            }
        }
        take(y.children[ka..kb + y.children.len() - n].to_vec(), &mut inside.children);
        clear_changes(&mut inside);
        whole_text::whole_fields(std::slice::from_mut(&mut inside));
        let mut inside = self.tree.copy(&inside);
        self.names_to_move(std::slice::from_mut(&mut inside), false);
        self.make_own(std::slice::from_mut(&mut inside), p)?;
        let end = b - self.strike_at(x, &mut f, a, b);
        if inside.is("p") {
            links::unlinked(&mut inside);
            let v = elems(inside.children);
            return Ok(if v.is_empty() { end } else { self.put_new(x, &mut f, end, v) });
        }
        self.paint_link(&mut inside);
        self.wrap_inserted(&mut inside);
        open_at(x, &f, end);
        Ok(self.put_outside(x, &f, end, inside, false))
    }
}
