//! The whole of the text a paragraph is in, and deleting from inside a table to outside it.
use super::*;

/// What holds a text of its own.
fn is_text(e: &Elem) -> bool {
    matches!(e.local(), "body" | "txbxContent" | "hdr" | "ftr" | "footnote" | "endnote")
}
fn holds_blocks(e: &Elem) -> bool {
    is_text(e) || matches!(e.local(), "tc" | "sdtContent")
}

/// Some blocks that a selection takes: see [`Editor::across`].
pub(super) struct Across {
    parent: u32,
    first: usize,
    last: usize,
    /// Whether the selection begins in a paragraph of theirs, and not in a table.
    from_paragraph: bool,
    /// The paragraph that is left, if any is.
    stays: Option<usize>,
}

/// Without the fields of which only one end was copied: what they showed stays as text.
pub(super) fn whole_fields(v: &mut [Elem]) {
    let (mut open, mut out): (Vec<Vec<u32>>, HashSet<u32>) = (vec![], HashSet::new());
    for e in v.iter() {
        e.walk(&mut |x| match x.local() {
            "fldChar" => match x.attr("fldCharType").as_deref() {
                Some("begin") => open.push(vec![x.id]),
                Some("end") => {
                    if open.pop().is_none() {
                        out.insert(x.id);
                    }
                }
                _ => match open.last_mut() {
                    Some(f) => f.push(x.id),
                    None => drop(out.insert(x.id)),
                },
            },
            "instrText" => match open.last_mut() {
                Some(f) => f.push(x.id),
                None => drop(out.insert(x.id)),
            },
            _ => {}
        });
    }
    out.extend(open.into_iter().flatten());
    if !out.is_empty() {
        v.iter_mut().for_each(|e| e.walk_mut(&mut |x| x.children.retain(|h| !matches!(h, Child::E(y) if out.contains(&y.id)))));
    }
}

/// A table with every row deleted.
pub(super) fn struck_table(t: &Elem) -> bool {
    t.is("tbl") && t.child("tr").is_some() && t.elems().filter(|r| !r.local().ends_with("Pr") && !r.is("tblGrid")).all(|r| r.is("tr") && r.child("trPr").is_some_and(|q| q.child("del").is_some()))
}

impl Editor {
    /// From the start to the end of the text a paragraph is in: the body, a note, a header, a
    /// footer or a text box. The boxes anchored in it are not ends of it.
    pub fn whole_text(&self, p: u32) -> Option<Selection> {
        let (r, c) = (self.root(p), self.path(p)?);
        let text = (0..c.len()).rev().find_map(|k| r.at_path(&c[..k]).filter(|x| is_text(x)))?;
        let b = self.last_or_first(text, true)?;
        Some((TextPos { p: self.last_or_first(text, false)?, i: 0 }, TextPos { p: b, i: self.len(b) }))
    }
    /// The table a place is in, seen from another one outside it: its ends. `None` if there is
    /// none between them.
    pub fn table_away(&self, at: u32, from: u32) -> Option<Selection> {
        if at == from || !self.same_text(at, from) || self.part_of_id(at) != self.part_of_id(from) {
            return None;
        }
        self.table_between(at, &self.path(at)?, &self.path(from)?)
    }
    fn table_between(&self, at: u32, c: &[usize], from: &[usize]) -> Option<Selection> {
        let r = self.root(at);
        let same = c.iter().zip(from).take_while(|x| x.0 == x.1).count();
        let mut t = None;
        for k in same + 1..c.len() {
            match r.at_path(&c[..k]) {
                Some(x) if x.is("tbl") => {
                    t = Some(x);
                    break;
                }
                Some(x) if x.is("txbxContent") => return None,
                _ => {}
            }
        }
        let t = t?;
        let b = self.last_or_first(t, true)?;
        Some((TextPos { p: self.last_or_first(t, false)?, i: 0 }, TextPos { p: b, i: self.len(b) }))
    }
    /// What a selection takes when one of its ends is in a table and the other out of it: all the
    /// table. In the order it came.
    pub fn spread(&self, s: Selection) -> Selection {
        if s.0.p == s.1.p || !self.same_text(s.0.p, s.1.p) || self.part_of_id(s.0.p) != self.part_of_id(s.1.p) {
            return s;
        }
        // It is asked for several times for each thing that is drawn.
        let v = self.version();
        if let Some((_, _, r)) = self.wide.lock().ok().and_then(|w| *w).filter(|w| (w.0, w.1) == (v, s)) {
            return r;
        }
        let r = self.widened(s);
        if let Ok(mut w) = self.wide.lock() {
            *w = Some((v, s, r));
        }
        r
    }
    fn widened(&self, s: Selection) -> Selection {
        let (Some(ca), Some(cb)) = (self.path(s.0.p), self.path(s.1.p)) else { return s };
        let (a, b) = (self.table_between(s.0.p, &ca, &cb), self.table_between(s.1.p, &cb, &ca));
        if a.is_none() && b.is_none() {
            return s;
        }
        let forwards = self.normalized(s) == s;
        let end = |t: Option<Selection>, p: TextPos, first: bool| t.map_or(p, |t| if first { t.0 } else { t.1 });
        (end(a, s.0, forwards), end(b, s.1, !forwards))
    }
    /// Copies between two places that do not hang from the same element, if what is between is
    /// text and whole tables. It begins and ends with a paragraph.
    pub(super) fn copy_across(&self, a: TextPos, b: TextPos) -> Option<Clip> {
        if self.part_of_id(a.p) != self.part_of_id(b.p) {
            return None;
        }
        let (ca, cb) = (self.path(a.p)?, self.path(b.p)?);
        let n = ca.iter().zip(&cb).take_while(|x| x.0 == x.1).count();
        let parent = self.root(a.p).at_path(&ca[..n]).filter(|x| holds_blocks(x))?;
        let (ia, ib) = (*ca.get(n)?, *cb.get(n)?);
        let mut v: Vec<Elem> = parent.children[ia..=ib].iter().filter_map(|h| if let Child::E(e) = h { Some(e.clone()) } else { None }).collect();
        // An index or a section that is only taken in part: what is taken of it.
        for (last, p) in [(false, a.p), (true, b.p)] {
            while let Some(k) = if last { v.len().checked_sub(1) } else { Some(0) } {
                let Some(e) = v.get_mut(k).filter(|e| e.is("sdt")) else { break };
                let Some(c) = e.child_mut("sdtContent") else { break };
                let mut inner: Vec<Elem> = std::mem::take(&mut c.children).into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }).collect();
                let at = inner.iter().position(|e| e.find(p).is_some())?;
                if last {
                    inner.truncate(at + 1);
                } else {
                    inner.drain(..at);
                }
                v.splice(k..=k, inner);
            }
        }
        let is_end = |e: &Elem, p: u32| e.id == p || e.is("tbl");
        if !is_end(v.first()?, a.p) || !is_end(v.last()?, b.p) {
            return None;
        }
        let last = v.len() - 1;
        if v[last].is("p") {
            drop_marks(&mut v[last], &self.fonts(b.p), (0, b.i), Taken::Last, false);
            delete_in(&mut v[last], &self.fonts(b.p), b.i, self.len(b.p));
        } else {
            v.push(Elem::new(0, &format!("{}:p", self.pre)));
        }
        if v[0].is("p") {
            drop_marks(&mut v[0], &self.fonts(a.p), (a.i, self.len(a.p)), Taken::First, false);
            delete_in(&mut v[0], &self.fonts(a.p), 0, a.i);
        } else {
            v.insert(0, Elem::new(0, &format!("{}:p", self.pre)));
        }
        Some(Clip(v, self.part_at(a.p), true, vec![]))
    }
    /// The first paragraph of an element, or the last one, without going into its boxes.
    pub(super) fn last_or_first(&self, e: &Elem, last: bool) -> Option<u32> {
        let one = |h: &Child| match h {
            Child::E(x) if x.is("p") => self.order.contains_key(&x.id).then_some(x.id),
            Child::E(x) if !x.is("txbxContent") => self.last_or_first(x, last),
            _ => None,
        };
        if last { e.children.iter().rev().find_map(one) } else { e.children.iter().find_map(one) }
    }
    /// What is from one place to another that do not hang from the same element, when what is left
    /// of each one is nothing or a paragraph.
    pub(super) fn across(&self, a: TextPos, b: TextPos) -> Option<Across> {
        if self.part_of_id(a.p) != self.part_of_id(b.p) {
            return None;
        }
        let (ca, cb) = (self.path(a.p)?, self.path(b.p)?);
        let n = ca.iter().zip(&cb).take_while(|x| x.0 == x.1).count();
        let (ia, ib) = (*ca.get(n)?, *cb.get(n)?);
        let parent = self.root(a.p).at_path(&ca[..n]).filter(|x| holds_blocks(x))?;
        let (Child::E(x), Child::E(y)) = (parent.children.get(ia)?, parent.children.get(ib)?) else { return None };
        // The end of a page section inside is not lost with it.
        let ends_section = |e: &Elem| {
            let mut s = false;
            e.walk(&mut |x| s |= x.is("sectPr"));
            s
        };
        let whole_a = a.i == 0 && self.last_or_first(x, false) == Some(a.p) && !ends_section(x);
        let whole_b = b.i >= self.len(b.p) && self.last_or_first(y, true) == Some(b.p) && !ends_section(y);
        if !(x.id == a.p || whole_a) || !(y.id == b.p || whole_b) {
            return None;
        }
        let stays = if y.id == b.p { Some(ib) } else { (x.id == a.p).then_some(ia) };
        Some(Across { parent: parent.id, first: ia, last: ib, from_paragraph: x.id == a.p, stays })
    }
    /// Deletes between two places like those: the tables that are whole inside go too. `None` if a
    /// table is only in part, and then nothing has changed.
    pub(super) fn delete_across(&mut self, a: TextPos, b: TextPos) -> R<Option<TextPos>> {
        let Some(k) = self.across(a, b) else { return Ok(None) };
        let Some(parent) = self.root(k.parent).find(k.parent) else { return Ok(None) };
        let take = |i: usize| if let Child::E(x) = &parent.children[i] { x.clone() } else { unreachable!() };
        let half = |r: std::ops::RangeInclusive<usize>| anchors::half_anchors(&parent.children[r]);
        let (kept, at) = if k.from_paragraph {
            let (mut e, f) = (take(k.first), self.fonts(a.p));
            let empty = anchors::empty_anchors(&e);
            drop_marks(&mut e, &f, (a.i, len(&f)), Taken::First, true);
            delete_in(&mut e, &f, a.i, len(&f));
            e.children.extend(half(k.first + 1..=k.last));
            anchors::drop_emptied(&mut e, &empty);
            (e, a)
        } else if k.stays.is_some() {
            let (mut e, f) = (take(k.last), self.fonts(b.p));
            let empty = anchors::empty_anchors(&e);
            drop_marks(&mut e, &f, (0, b.i), Taken::Last, true);
            delete_in(&mut e, &f, 0, b.i);
            let start = after_ppr(&e);
            e.children.splice(start..start, half(k.first..=k.last - 1));
            anchors::drop_emptied(&mut e, &empty);
            (e, TextPos { p: b.p, i: 0 })
        } else {
            let anchors = half(k.first..=k.last);
            let mut e = self.e("p", &[]);
            e.children = anchors;
            let p = e.id;
            (e, TextPos { p, i: 0 })
        };
        self.touched.insert(kept.id);
        self.subst(k.parent, k.first, k.last - k.first + 1, vec![Child::E(kept)]);
        Ok(Some(at))
    }
    /// With the changes tracked, and the text already struck out: the rows of the tables and the
    /// marks of the paragraphs that go are left deleted too, and what the author had just inserted
    /// goes. `lengths` are those of the paragraphs now. Returns where it begins and ends: not in
    /// a deleted table, where what is typed would go with it.
    pub(super) fn strike_blocks(&mut self, k: Across, mut lengths: HashMap<u32, u32>, (mut a, mut end): Selection) -> Selection {
        let Some(parent) = self.root(k.parent).find(k.parent) else { return (a, end) };
        let mut v: Vec<Child> = parent.children[k.first..=k.last].to_vec();
        let tables = [v.first(), v.last()].map(|h| matches!(h, Some(Child::E(x)) if x.is("tbl")));
        let mut stays = k.stays.map(|s| s - k.first);
        if let (Some(s), Some(Child::E(x))) = (stays, stays.map(|s| &v[s])) {
            if !k.from_paragraph {
                a = TextPos { p: x.id, i: 0 };
            } else if s == 0 {
                end = TextPos { p: x.id, i: lengths.get(&x.id).copied().unwrap_or(0) };
            }
        }
        if stays.is_none() {
            // As when they are not tracked, an empty paragraph is left where it all was.
            let mut e = self.e("p", &[]);
            self.mark_paragraph(&mut e, "ins");
            a = TextPos { p: e.id, i: 0 };
            end = a;
            stays = Some(v.len());
            v.push(Child::E(e));
        }
        // Its end may have been struck out before.
        let ended = matches!(stays.and_then(|s| v.get(s)), Some(Child::E(x)) if resolve::mark_change(x).is_some_and(resolve::deletes));
        self.strike_list(&mut v, stays, &mut lengths, [&mut a, &mut end]);
        v.iter().for_each(|h| if let Child::E(e) = h {
            self.touched.insert(e.id);
        });
        let n = v.len();
        self.subst(k.parent, k.first, k.last - k.first + 1, v);
        // From a paragraph to another they are to be joined; not to what was beyond a table.
        if tables[1] {
            self.end_before(k.parent, k.first + n, ended);
        }
        if tables[0] {
            self.end_before(k.parent, k.first, false);
        }
        (a, end)
    }
    fn strike_list(&mut self, v: &mut Vec<Child>, stays: Option<usize>, lengths: &mut HashMap<u32, u32>, mut at: [&mut TextPos; 2]) {
        for k in (0..v.len()).rev().filter(|k| stays != Some(*k)) {
            let mut e = match &mut v[k] {
                Child::E(e) => std::mem::replace(e, Elem::new(0, "p")),
                _ => continue,
            };
            if e.is("p") {
                let own = e.child("pPr").and_then(|x| x.child("rPr")).and_then(|x| x.child("ins")).is_some_and(|x| self.is_own(x));
                let next = v.get(k + 1).is_some_and(|h| matches!(h, Child::E(x) if x.is("p")));
                let len = lengths.get(&e.id).copied().unwrap_or(0);
                if own && next {
                    if let Child::E(mut n) = v.remove(k + 1) {
                        for t in at.iter_mut().filter(|t| t.p == n.id) {
                            **t = TextPos { p: e.id, i: t.i + len };
                        }
                        lengths.insert(e.id, len + lengths.get(&n.id).copied().unwrap_or(0));
                        self.join_new(&mut e, &mut n);
                    }
                } else if own && len == 0 && k > 0 && self.is_new(&e) {
                    v.remove(k);
                    continue;
                } else if !own || k > 0 && !self.is_new(&e) {
                    // Its mark may be the author's own, and what is struck out in it not.
                    self.mark_paragraph(&mut e, "del");
                }
            } else if e.is("tbl") {
                if !self.strike_table(&mut e, true) {
                    v.remove(k);
                    continue;
                }
            } else if let Some(c) = if e.is("sdt") { e.child_mut("sdtContent") } else { None } {
                self.strike_list(&mut c.children, None, lengths, [&mut TextPos { p: 0, i: 0 }, &mut TextPos { p: 0, i: 0 }]);
            }
            v[k] = Child::E(e);
        }
    }
    pub(super) fn is_own_row(&self, r: &Elem) -> bool {
        r.is("tr") && r.child("trPr").and_then(|p| p.child("ins")).is_some_and(|m| self.is_own(m))
    }
    /// Strikes out a table, but for the rows this author has just inserted, which go. Returns
    /// whether something is left of it. `done`: its text is struck out already.
    pub(super) fn strike_table(&mut self, e: &mut Elem, done: bool) -> bool {
        e.children.retain(|h| !matches!(h, Child::E(r) if self.is_own_row(r)));
        if !e.elems().any(|r| matches!(r.local(), "tr" | "sdt" | "customXml")) {
            return false;
        }
        self.strike_rows(e, done);
        true
    }
    fn strike_rows(&mut self, e: &mut Elem, done: bool) {
        for r in e.elems_mut() {
            if r.is("tr") {
                self.strike_one(r, done);
            } else {
                self.strike_rows(r, done);
            }
        }
    }
    /// Its text is struck out too, as Word does: for LibreOffice the row alone is not enough.
    pub(super) fn strike_one(&mut self, r: &mut Elem, done: bool) {
        self.strike_cells(r, done);
        self.row_properties(r);
        if let Some(q) = r.child_mut("trPr").filter(|q| q.child("del").is_none()) {
            let w = self.rev_mark("del");
            let k = q.children.iter().position(|h| matches!(h, Child::E(x) if x.is("trPrChange"))).unwrap_or(q.children.len());
            q.children.insert(k, Child::E(w));
        }
    }
    pub(super) fn strike_cell(&mut self, c: &mut Elem) {
        let (pr, v): (Vec<Child>, Vec<Child>) = std::mem::take(&mut c.children).into_iter().partition(|h| matches!(h, Child::E(x) if x.is("tcPr")));
        c.children = pr;
        let v = self.struck_blocks(v);
        c.children.extend(v);
        // A cell ends in a paragraph, though it was new.
        if !matches!(c.elems().last(), Some(x) if x.is("p")) {
            let p = self.e("p", &[]);
            c.children.push(Child::E(p));
        }
    }
    fn strike_cells(&mut self, r: &mut Elem, done: bool) {
        for c in r.elems_mut().filter(|c| !c.local().ends_with("Pr")) {
            if done && c.is("p") {
                self.mark_paragraph(c, "del");
            } else if !done && c.is("tc") {
                self.strike_cell(c);
            } else if !matches!(c.local(), "p" | "tblGrid") {
                self.strike_cells(c, done);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::editor_with;

    const TABLE: &str = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>c1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>c2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";

    fn p(t: &str) -> String {
        format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>")
    }
    fn texts(e: &Editor) -> Vec<String> {
        e.ids.iter().map(|p| e.logical(*p)).collect()
    }
    #[test]
    fn all_of_it_goes_with_a_table_at_either_end() {
        for (body, left) in [
            (format!("{TABLE}{}{}", p("dos"), p("tres")), 1),
            (format!("{}{TABLE}{}", p("uno"), p("tres")), 1),
            (format!("{}{TABLE}", p("uno")), 1),
            (format!("{TABLE}{}{TABLE}", p("uno")), 1),
            (format!("<w:sdt><w:sdtContent>{}{}</w:sdtContent></w:sdt>{}", p("uno"), p("dos"), p("tres")), 1),
        ] {
            for tracked in [false, true] {
                let mut e = editor_with(&body);
                let before = texts(&e);
                e.doc.track_changes = tracked;
                let s = e.whole_text(e.ids[1]).unwrap();
                assert_eq!((s.0.p, s.1.p), (e.ids[0], *e.ids.last().unwrap()), "{body}");
                let d = e.delete(s).unwrap();
                assert!(e.order.contains_key(&d.0.p), "{body}");
                if !tracked {
                    assert_eq!(texts(&e), vec![String::new(); left], "{body}");
                    let d = e.write(d, "nuevo", &[]).unwrap();
                    assert_eq!((texts(&e), d.0.i), (vec!["nuevo".to_string()], 5), "{body}");
                    e.undo(false).unwrap();
                }
                e.undo(false).unwrap();
                assert_eq!(texts(&e), before, "{body}");
                // Typing over it all.
                e.doc.track_changes = false;
                let s = e.whole_text(e.ids[0]).unwrap();
                let d = e.write(s, "x", &[]).unwrap();
                assert_eq!((texts(&e), d.0), (vec!["x".to_string()], TextPos { p: e.ids[0], i: 1 }), "{body}");
            }
        }
    }
    #[test]
    fn a_table_in_part_is_only_emptied() {
        let mut e = editor_with(&format!("{TABLE}{}{}", p("dos"), p("tres")));
        let s = (TextPos { p: e.ids[1], i: 0 }, TextPos { p: e.ids[2], i: 1 });
        e.delete(s).unwrap();
        assert_eq!(texts(&e), ["c1", "", "os", "tres"]);
    }
}
