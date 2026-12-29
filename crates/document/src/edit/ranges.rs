//! Several selections at once: formatting, deleting, copying and writing over all of them. The view
//! lends the other ones together with the main one, and only what works on the main one sees them.
use super::*;

/// The main selection and all of them, in order and without touching each other.
#[derive(Default)]
pub(super) struct Ranges {
    main: Option<Selection>,
    all: Vec<Selection>,
}
/// What is selected of a paragraph: from, until (or the end, if it is more), and if its mark is selected too.
pub(super) type Pieces = Vec<(u32, u32, bool)>;

impl Editor {
    /// The selections besides `main` for what comes next, until `drop_ranges`.
    pub fn lend_ranges(&mut self, main: Selection, more: &[Selection]) {
        self.ranges = Ranges::default();
        self.came_from = Some((main, self.step_mark()));
        if !more.is_empty() {
            let all = self.in_order(std::iter::once(main).chain(more.iter().copied()));
            self.ranges = Ranges { main: Some(main), all };
        }
    }
    /// The operation is over, and left `sel` selected.
    pub fn drop_ranges(&mut self, sel: Option<Selection>) {
        self.ranges = Ranges::default();
        let Some((_, mark)) = self.came_from.take() else { return };
        if let (Some(s), Some(u)) = (sel, self.done.last_mut().filter(|u| u.id >= mark)) {
            u.after = s;
        }
    }
    /// Sorted, with those that touch made one, and without empty ones.
    fn in_order(&self, v: impl Iterator<Item = Selection>) -> Vec<Selection> {
        let k = |x: TextPos| (self.order.get(&x.p).copied().unwrap_or(0), x.i);
        let mut v: Vec<Selection> = v.filter(|s| s.0 != s.1 && self.exists(s.0) && self.exists(s.1)).map(|s| self.normalized(s)).collect();
        v.light_sort_by_key(|s| k(s.0));
        let mut o: Vec<Selection> = vec![];
        for s in v {
            match o.last_mut() {
                Some(u) if k(s.0) <= k(u.1) => {
                    if k(s.1) > k(u.1) {
                        u.1 = s.1;
                    }
                }
                _ => o.push(s),
            }
        }
        o
    }
    /// All of them if `s` is the main one and there are more.
    pub(super) fn ranges_of(&self, s: Selection) -> Option<Vec<Selection>> {
        self.ranges.main.filter(|m| *m == s || self.normalized(*m) == s).map(|_| self.ranges.all.clone())
    }
    /// The paragraphs selected, each with its parts.
    pub(super) fn pieces(&self, s: Selection) -> Vec<(u32, Pieces)> {
        let mut o: Vec<(u32, Pieces)> = vec![];
        for s in self.ranges_of(s).unwrap_or_else(|| vec![s]) {
            let (a, b) = self.reach(s);
            for p in self.spans((a, b)) {
                let d = if p == a.p { a.i } else { 0 };
                let piece = if p != b.p {
                    (d, u32::MAX, d == 0)
                } else {
                    let n = self.len(p);
                    (d, b.i, d == 0 && b.i == n && (n == 0 || a.p != b.p))
                };
                match o.last_mut() {
                    Some(u) if u.0 == p => u.1.push(piece),
                    _ => o.push((p, vec![piece])),
                }
            }
        }
        o
    }
    /// Whether all the letters selected are like that. Without any, `None`.
    pub fn every_letter(&self, s: Selection, f: impl Fn(&PropC) -> bool) -> Option<bool> {
        let mut any = None;
        for s in self.ranges_of(s).unwrap_or_else(|| vec![s]) {
            let (a, b) = self.reach(s);
            for p in self.spans((a, b)) {
                let (from, to) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { u32::MAX });
                let mut i = 0;
                for t in self.paragraph(p).iter().flat_map(|p| &p.chunks) {
                    let n = i + t.content.len() as u32;
                    if n > from && i < to && matches!(t.content, RunContent::Text(_)) {
                        if !f(&t.prop) {
                            return Some(false);
                        }
                        any = Some(true);
                    }
                    i = n;
                }
            }
        }
        any
    }
    /// Whether all the paragraphs selected are like that, without looking at the empty ones unless
    /// all are.
    pub fn every_paragraph(&self, s: Selection, f: impl Fn(&Paragraph) -> bool) -> bool {
        let v = self.selected_paragraphs(s);
        let empty = |p: &Paragraph| p.chunks.is_empty();
        let all_empty = v.iter().filter_map(|p| self.paragraph(*p)).all(empty);
        v.iter().filter_map(|p| self.paragraph(*p)).all(|p| f(p) || empty(p) && !all_empty)
    }
    /// Whether several places are selected at once.
    pub fn has_ranges(&self) -> bool {
        self.ranges.main.is_some()
    }
    pub(super) fn selected_paragraphs(&self, s: Selection) -> Vec<u32> {
        match self.ranges_of(s) {
            None => self.spans(self.normalized(s)),
            Some(_) => self.pieces(s).into_iter().map(|x| x.0).collect(),
        }
    }
    /// Deletes all of them, within a step. Returns where the first one was.
    pub(super) fn delete_ranges(&mut self, v: &[Selection]) -> R<TextPos> {
        let first = v.first().ok_or("no hay nada que borrar")?.0;
        // From the last to the first, so the places of those left stay valid. The text of a paragraph
        // is read again only if it was already changed here.
        let mut changed: HashSet<u32> = HashSet::new();
        let mut i = v.len();
        while i > 0 {
            i -= 1;
            let (a, b) = v[i];
            if changed.contains(&a.p) || changed.contains(&b.p) {
                self.reread()?;
                changed.clear();
            }
            if a.p != b.p {
                changed.extend(self.spans((a, b)));
                self.delete_sel((a, b))?;
                continue;
            }
            let mut f = self.fonts(a.p);
            let (pp, k, mut e) = self.place(a.p)?;
            let mut s = (a, b);
            loop {
                if self.doc.track_changes {
                    self.strike_at(&mut e, &mut f, s.0.i, s.1.i);
                } else {
                    delete_in(&mut e, &f, s.0.i, s.1.i);
                }
                match i.checked_sub(1).map(|j| v[j]).filter(|x| x.0.p == a.p && x.1.p == a.p) {
                    Some(x) => (s, i) = (x, i - 1),
                    None => break,
                }
            }
            changed.insert(a.p);
            self.set_paragraph(pp, k, e);
        }
        Ok(first)
    }
    /// Without the text of all of them, before writing or pasting where the first one was.
    pub(super) fn emptied(&mut self, s: Selection) -> R<Option<Selection>> {
        let Some(v) = self.ranges_of(s) else { return Ok(None) };
        self.ranges = Ranges::default();
        self.step(s, false, |e| e.delete_ranges(&v).map(|x| (x, x))).map(Some)
    }
    /// Several selections, one after another.
    pub fn copy_ranges(&self, v: &[Selection]) -> Option<Clip> {
        let v = self.in_order(v.iter().copied());
        let from = self.part_at(v.first()?.0.p);
        let mut o: Vec<Elem> = v.iter().filter_map(|s| self.copy(*s)).flat_map(|c| c.0).collect();
        // It is pasted between two halves of a paragraph.
        if o.len() > 1 {
            for last in [false, true] {
                if o.get(if last { o.len() - 1 } else { 0 }).is_some_and(|e| !e.is("p")) {
                    let p = Elem::new(0, &format!("{}:p", self.pre));
                    o.insert(if last { o.len() } else { 0 }, p);
                }
            }
        }
        (!o.is_empty()).then_some(Clip(o, from, true, vec![]))
    }
    pub fn excerpt_ranges(&self, v: &[Selection]) -> Excerpt {
        let mut v = self.in_order(v.iter().copied()).into_iter().map(|s| self.excerpt(s));
        let mut o = v.next().unwrap_or_default();
        v.for_each(|x| o.0.extend(x.0));
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::{editor_with, texts};

    /// By paragraph and characters.
    fn at(e: &Editor, v: &[(usize, u32, usize, u32)]) -> Vec<Selection> {
        v.iter().map(|(p, a, q, b)| (TextPos { p: e.ids[*p], i: *a }, TextPos { p: e.ids[*q], i: *b })).collect()
    }
    fn three() -> Editor {
        editor_with("<w:p><w:r><w:t>uno dos tres</w:t></w:r></w:p><w:p><w:r><w:t>cuatro</w:t></w:r></w:p><w:p><w:r><w:t>cinco seis</w:t></w:r></w:p>")
    }
    fn lend(e: &mut Editor, v: &[Selection]) -> Selection {
        let (main, more) = v.split_last().unwrap();
        e.lend_ranges(*main, more);
        *main
    }

    #[test]
    fn formats_all_of_them() {
        let mut e = three();
        let v = at(&e, &[(2, 0, 2, 5), (0, 0, 0, 3), (0, 4, 0, 7)]);
        let s = lend(&mut e, &v);
        assert_eq!(e.format_value(s, &[CharFormat::Bold(true)]).unwrap(), s);
        let bold = |e: &Editor| {
            let mut o = vec![];
            for p in &e.ids {
                o.extend(e.paragraph(*p).unwrap().chunks.iter().filter(|t| t.prop.bold).filter_map(|t| if let RunContent::Text(x) = &t.content { Some(x.clone()) } else { None }));
            }
            o
        };
        assert_eq!(bold(&e), ["uno", "dos", "cinco"]);
        e.paragraphs_with(s, &ParaFormat::Align(Align::Center)).unwrap();
        let center: Vec<bool> = e.ids.iter().map(|p| e.paragraph(*p).unwrap().prop.align == Align::Center).collect();
        assert_eq!(center, [true, false, true]);
        // One step each, and without them only the main one.
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert!(bold(&e).is_empty());
        e.drop_ranges(None);
        e.format_value(s, &[CharFormat::Bold(true)]).unwrap();
        assert_eq!(bold(&e), ["dos"]);
    }

    /// What was selected comes back, though the order was about the section or the whole document.
    #[test]
    fn undoing_selects_what_was_selected() {
        let ops: [fn(&mut Editor, Selection) -> R<Selection>; 3] = [
            |e, s| e.page(s, ooxml::paper::Page::Margins(1)),
            |e, s| e.as_one(|e| {
                let a = e.start();
                e.title_page((a, a), true)?;
                e.format_value(s, &[CharFormat::Bold(true)])
            }),
            |e, _| {
                let a = e.start();
                e.write((a, a), "x", &[])
            },
        ];
        for (k, op) in ops.into_iter().enumerate() {
            let mut e = three();
            let s = at(&e, &[(2, 0, 2, 5)])[0];
            e.lend_ranges(s, &[]);
            let after = op(&mut e, s).unwrap();
            e.drop_ranges(Some(after));
            assert_eq!(e.undo(false), Some(s), "{k}");
            assert_eq!(e.undo(true), Some(after), "{k}");
            assert!(!e.can().1);
        }
    }

    #[test]
    fn deletes_writes_and_copies() {
        for tracked in [false, true] {
            let mut e = three();
            e.doc.track_changes = tracked;
            let v = at(&e, &[(0, 0, 0, 4), (0, 8, 1, 2), (1, 3, 1, 5), (2, 5, 2, 10), (1, 5, 1, 6)]);
            let s = lend(&mut e, &v);
            e.delete(s).unwrap();
            e.resolve_changes((e.start(), e.start()), &e.list_changes(), true).ok();
            assert_eq!(texts(&e), ["dos a", "cinco"], "{tracked}");
        }
        let mut e = three();
        let v = at(&e, &[(0, 0, 0, 3), (2, 6, 2, 10)]);
        let c = e.copy_ranges(&v).unwrap();
        let s = lend(&mut e, &v);
        let end = e.write(s, "X", &[]).unwrap();
        assert_eq!(texts(&e), ["X dos tres", "cuatro", "cinco "]);
        assert_eq!(end.1.i, 1);
        e.undo(false).unwrap();
        assert_eq!(texts(&e), texts(&three()));
        let s = (e.end_of(e.ids[2]), e.end_of(e.ids[2]));
        e.paste(s, &c).unwrap();
        assert_eq!(texts(&e), ["uno dos tres", "cuatro", "cinco seisuno", "seis"]);
        // Over several, pasted once.
        let s = lend(&mut e, &v);
        e.paste_text(s, "a\nb").unwrap();
        assert_eq!(texts(&e), ["a", "b dos tres", "cuatro", "cinco uno", "seis"]);
        assert_eq!(e.excerpt_ranges(&at(&e, &[(0, 0, 0, 1), (2, 0, 2, 3)])).0.len(), 2);
    }

    #[test]
    fn those_that_touch_are_one() {
        let e = three();
        let v = e.in_order(at(&e, &[(1, 2, 0, 4), (0, 6, 0, 8), (1, 2, 1, 3), (2, 1, 2, 1)]).into_iter());
        assert_eq!(v, at(&e, &[(0, 4, 1, 3)]));
    }
}
