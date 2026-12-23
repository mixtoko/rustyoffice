//! The whole of the text a paragraph is in, and deleting from inside a table to outside it.
use super::*;

/// What holds a text of its own.
fn is_text(e: &Elem) -> bool {
    matches!(e.local(), "body" | "txbxContent" | "hdr" | "ftr" | "footnote" | "endnote")
}
fn holds_blocks(e: &Elem) -> bool {
    is_text(e) || matches!(e.local(), "tc" | "sdtContent")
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
        let is_end = |e: &Elem, p: u32| e.id == p || e.is("tbl");
        if !is_end(v.first()?, a.p) || !is_end(v.last()?, b.p) {
            return None;
        }
        let last = v.len() - 1;
        if v[last].is("p") {
            delete_in(&mut v[last], &self.fonts(b.p), b.i, self.len(b.p));
        } else {
            v.push(Elem::new(0, &format!("{}:p", self.pre)));
        }
        if v[0].is("p") {
            delete_in(&mut v[0], &self.fonts(a.p), 0, a.i);
        } else {
            v.insert(0, Elem::new(0, &format!("{}:p", self.pre)));
        }
        Some(Clip(v, self.part_at(a.p), true))
    }
    /// The first paragraph of an element, or the last one, without going into its boxes.
    fn last_or_first(&self, e: &Elem, last: bool) -> Option<u32> {
        let one = |h: &Child| match h {
            Child::E(x) if x.is("p") => self.order.contains_key(&x.id).then_some(x.id),
            Child::E(x) if !x.is("txbxContent") => self.last_or_first(x, last),
            _ => None,
        };
        if last { e.children.iter().rev().find_map(one) } else { e.children.iter().find_map(one) }
    }
    /// Deletes between two places that do not hang from the same element, when what is left of
    /// each one is nothing or a paragraph: the tables that are whole inside go too. `None` if a
    /// table is only in part, and then nothing has changed.
    pub(super) fn delete_across(&mut self, a: TextPos, b: TextPos) -> R<Option<TextPos>> {
        if self.part_of_id(a.p) != self.part_of_id(b.p) {
            return Ok(None);
        }
        let (Some(ca), Some(cb)) = (self.path(a.p), self.path(b.p)) else { return Ok(None) };
        let n = ca.iter().zip(&cb).take_while(|x| x.0 == x.1).count();
        let (Some(&ia), Some(&ib)) = (ca.get(n), cb.get(n)) else { return Ok(None) };
        let r = self.root(a.p);
        let Some(parent) = r.at_path(&ca[..n]).filter(|x| holds_blocks(x)) else { return Ok(None) };
        let (Some(Child::E(x)), Some(Child::E(y))) = (parent.children.get(ia), parent.children.get(ib)) else { return Ok(None) };
        // The end of a page section inside is not lost with it.
        let ends_section = |e: &Elem| {
            let mut s = false;
            e.walk(&mut |x| s |= x.is("sectPr"));
            s
        };
        let whole_a = a.i == 0 && self.last_or_first(x, false) == Some(a.p) && !ends_section(x);
        let whole_b = b.i >= self.len(b.p) && self.last_or_first(y, true) == Some(b.p) && !ends_section(y);
        if !(x.id == a.p || whole_a) || !(y.id == b.p || whole_b) {
            return Ok(None);
        }
        let parent = parent.id;
        let (kept, at) = if x.id == a.p {
            let (mut e, f) = (x.clone(), self.fonts(a.p));
            delete_in(&mut e, &f, a.i, len(&f));
            (e, a)
        } else if y.id == b.p {
            let (mut e, f) = (y.clone(), self.fonts(b.p));
            delete_in(&mut e, &f, 0, b.i);
            (e, TextPos { p: b.p, i: 0 })
        } else {
            let e = self.e("p", &[]);
            let p = e.id;
            (e, TextPos { p, i: 0 })
        };
        self.touched.insert(kept.id);
        self.subst(parent, ia, ib - ia + 1, vec![Child::E(kept)]);
        Ok(Some(at))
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
