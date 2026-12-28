//! Results of looking for a format, on the pages.
use super::*;

type Ranges = std::collections::HashMap<u32, Vec<(u32, u32)>>;

impl WordView {
    /// Whether all of a result has the format. The marks of the lists do not count.
    pub(super) fn in_ranges(p: &Page, r: &[(usize, usize, usize)], ok: &Ranges) -> bool {
        let mut any = false;
        r.iter().all(|(q, a, b)| {
            let t = &p.texts[*q];
            if t.source.p == 0 {
                return true;
            }
            any = true;
            ok.get(&t.source.p).is_some_and(|v| search::covers(v, t.position(*a), t.position(*b)))
        }) && any
    }
    /// Looks only in what is selected now, or again everywhere. Says if there was something selected.
    pub fn search_selection(&mut self, on: bool) -> bool {
        let v = if on { [self.more_texts(), self.selection().into_iter().collect()].concat() } else { vec![] };
        let Some(e) = &mut self.editing else { return !on };
        if on {
            return e.ed.look_within(&v);
        }
        e.ed.look_everywhere();
        true
    }
    /// The stretches of each paragraph where it is looked for, if it is not everywhere.
    pub fn within(&self) -> Option<&Ranges> {
        self.editing.as_ref()?.ed.within()
    }
    /// What is selected goes on from one paragraph to another.
    pub fn selects_paragraphs(&self) -> bool {
        self.selection().is_ok_and(|s| s.0.p != s.1.p)
    }
    pub(super) fn cut_to_within(&self, mut ok: Ranges) -> Ranges {
        let Some(w) = self.within() else { return ok };
        ok.retain(|p, v| {
            let w = w.get(p).map_or(&[][..], |w| w);
            *v = v.iter().flat_map(|x| w.iter().map(|w| (x.0.max(w.0), x.1.min(w.1)))).filter(|x| x.0 < x.1).collect();
            !v.is_empty()
        });
        ok
    }
    /// Selects all the text with any of these formats, as if it had been looked for. Returns how much.
    pub fn select_with(&mut self, v: &[search::Format]) -> usize {
        let Some(e) = &self.editing else { return 0 };
        let mut ok = Ranges::new();
        v.iter().for_each(|f| ok.extend(e.ed.format_ranges(f)));
        let found = std::mem::take(&mut self.matches);
        self.find_ranges(&ok);
        let n = self.select_matches();
        self.matches = found;
        n
    }
    /// Selects everything found, to give it a format or delete it. Returns how many.
    pub fn select_matches(&mut self) -> usize {
        let mut v: Vec<(Pos, Pos)> = vec![];
        for (i, m) in &self.matches {
            let (Some(a), Some(b)) = (m.first(), m.last()) else { continue };
            let s = (Pos { page_idx: *i, txt: a.0, byte: a.1 }, Pos { page_idx: *i, txt: b.0, byte: b.2 });
            // All in the same story: what is in a header or a note is not selected along with the text.
            let here = |p: Pos| self.position(p).is_some_and(|p| self.accepts(p.p));
            if here(s.0) && here(s.1) {
                v.push(s);
            }
        }
        let n = v.len();
        if let Some(last) = v.pop() {
            self.sel = Some(last);
            self.set_ranges(v, None);
        }
        n
    }
    /// Everything that has the format: a result for each stretch in a paragraph and page.
    pub(super) fn find_ranges(&mut self, ok: &Ranges) {
        for (i, g) in self.pages.iter().enumerate() {
            let mut last = None;
            for (q, t) in g.texts.iter().enumerate() {
                for (k, (a, b)) in ok.get(&t.source.p).into_iter().flatten().enumerate() {
                    let (a, b) = ((*a).max(t.source.begin), (*b).min(t.until()));
                    if a >= b {
                        continue;
                    }
                    let piece = (q, t.byte_of(a), t.byte_of(b));
                    if self.matches.len() >= search::MAX_MATCHES {
                        return;
                    }
                    match self.matches.last_mut().filter(|_| last == Some((t.source.p, k))) {
                        Some(m) => m.1.push(piece),
                        None => self.matches.push((i, vec![piece])),
                    }
                    last = Some((t.source.p, k));
                }
            }
        }
    }
}
