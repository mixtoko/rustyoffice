//! Results that go from one paragraph to another, or are an empty one. They are looked for in the
//! text of the document and not in that of the pages, where they may be cut or have nothing to show.
use super::*;
use std::collections::HashMap;

impl WordView {
    /// Says whether it has been looked for: before there is an editor, only the pages are there.
    pub(super) fn find_across(&mut self, pattern: &search::Pattern) -> bool {
        let format = self.format.clone();
        let Some(e) = &mut self.editing else { return false };
        e.ed.format = format;
        let found = e.ed.find_across(pattern);
        // Where the pieces of each paragraph are. A header is on many pages: on the first one.
        let mut at: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
        for (i, g) in self.pages.iter().enumerate() {
            for (q, t) in g.texts.iter().enumerate().filter(|x| x.1.source.p != 0) {
                let v = at.entry(t.source.p).or_default();
                if !e.ed.in_story(t.source.p) || v.first().is_none_or(|x| x.0 == i) {
                    v.push((i, q));
                }
            }
        }
        let place = |(p, a, b): (u32, u32, u32)| -> Vec<(usize, (usize, usize, usize))> {
            let v = at.get(&p).map_or(&[][..], |v| v);
            let of = |(i, q): (usize, usize)| (i, q, &self.pages[i].texts[q]);
            if a == b {
                let last = v.iter().map(|x| of(*x)).filter(|x| x.2.source.begin <= a && a <= x.2.until()).last();
                return last.map(|(i, q, t)| (i, (q, t.byte_of(a), t.byte_of(a)))).into_iter().collect();
            }
            let part = |(i, q, t): (usize, usize, &PageText)| {
                let (a, b) = (a.max(t.source.begin), b.min(t.until()));
                (a < b).then(|| (i, (q, t.byte_of(a), t.byte_of(b))))
            };
            v.iter().filter_map(|x| part(of(*x))).collect()
        };
        for hit in found.into_iter().take(search::MAX_MATCHES) {
            let v: Vec<_> = hit.into_iter().flat_map(place).collect();
            let Some(page) = v.first().map(|x| x.0) else { continue };
            // Of one that goes on, what is on its first page.
            self.matches.push((page, v.into_iter().take_while(|x| x.0 == page).map(|x| x.1).collect()));
        }
        // As they are read: the text of each page, and then its header and its footer.
        let story = |m: &(usize, Vec<(usize, usize, usize)>)| m.1.first().is_some_and(|q| e.ed.in_story(self.pages[m.0].texts[q.0].source.p));
        let key: Vec<_> = self.matches.iter().map(|m| (m.0, story(m), m.1.first().copied())).collect();
        let mut order: Vec<usize> = (0..key.len()).collect();
        order.light_sort_by_key(|k| key[*k]);
        let mut old: Vec<_> = std::mem::take(&mut self.matches).into_iter().map(Some).collect();
        self.matches = order.into_iter().filter_map(|k| old[k].take()).collect();
        true
    }
}
