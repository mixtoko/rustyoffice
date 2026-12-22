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
                    let byte = |x: u32| if t.source.fixed { if x > t.source.begin { t.shape.text.len() } else { 0 } } else { (x - t.source.begin) as usize };
                    let piece = (q, byte(a), byte(b));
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
