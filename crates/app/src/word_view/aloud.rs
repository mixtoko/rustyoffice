//! Reading aloud, seen from the pages: where it begins, the word that is being said, and the view
//! that goes after it.
use super::*;
use document::edit::TextPos;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// What is to be read: from a place, up to another one, or only some paragraphs of a table.
pub(crate) struct Stretch {
    pub from: TextPos,
    pub until: Option<TextPos>,
    pub only: Option<HashSet<u32>>,
}
#[derive(Default)]
pub struct Aloud {
    word: Option<(TextPos, TextPos)>,
    /// The page of the last word: the next one is there or beside it.
    page: usize,
    /// A paragraph with a word that is on no page: the next ones are not looked for in all of them.
    lost: Option<u32>,
}

impl WordView {
    /// What is selected or, without a selection, from the cursor on. If there is none, from what is seen.
    pub(crate) fn to_read(&self) -> Option<Stretch> {
        if let Some((a, b)) = self.ordered_ends() {
            let (from, until) = (self.pos_near(a, false)?, self.pos_near(b, true)?);
            let only = self.chosen_cells().map(|c| (*c).clone());
            let until = Some(until).filter(|_| only.is_none());
            return Some(Stretch { from, until, only });
        }
        let from = self.sel.and_then(|s| self.position(s.1)).or_else(|| {
            let top = |i: usize, t: &PageText| self.top(i) + (t.y * self.k()) as f64 >= self.y;
            let ours = |p: u32| self.editing.as_ref().is_none_or(|e| e.ed.in_body(p));
            let all = (self.page_at(self.y)..self.pages.len()).flat_map(|i| self.pages[i].texts.iter().map(move |t| (i, t)));
            all.into_iter().find(|(i, t)| t.source.p != 0 && top(*i, t) && ours(t.source.p)).map(|(_, t)| TextPos { p: t.source.p, i: t.source.begin })
        })?;
        Some(Stretch { from, until: None, only: None })
    }
    /// What says what a field or a page number shows. Those of a paragraph are looked for once.
    pub(crate) fn shown(&self) -> impl Fn(TextPos) -> Option<String> + '_ {
        let last = RefCell::new((0, HashMap::new()));
        move |s| {
            let mut l = last.borrow_mut();
            if l.0 != s.p {
                *l = (s.p, self.shown_in(s.p));
            }
            l.1.get(&s.i).cloned()
        }
    }
    /// What each field of a paragraph shows, by its place in it.
    fn shown_in(&self, p: u32) -> HashMap<u32, String> {
        let mut v = HashMap::<u32, String>::new();
        for i in self.pages_with(p) {
            // Pieces in a row are of the same field; if it is painted again, it is the same.
            let mut open = None;
            for t in &self.pages[i].texts {
                let s = &t.source;
                if s.p != p || !s.fixed {
                    open = None;
                } else if open == Some(s.begin) || !v.contains_key(&s.begin) {
                    open = Some(s.begin);
                    v.entry(s.begin).or_default().push_str(&t.shape.text);
                } else {
                    open = None;
                }
            }
        }
        v
    }
    /// The word that is being said, or none. The view goes to it if it went with the one before, and
    /// so it stays where somebody has taken it, unless it is `asked`.
    pub(crate) fn say_word(&mut self, word: Option<(TextPos, TextPos)>, asked: bool) {
        let before = self.aloud.word.and_then(|w| self.aloud_box(w, false));
        self.aloud.word = word;
        let Some(w) = word else {
            self.aloud.lost = None;
            return;
        };
        let Some((i, c)) = self.aloud_box(w, asked || self.aloud.lost != Some(w.0.p)) else {
            self.aloud.lost = Some(w.0.p);
            return;
        };
        self.aloud.page = i;
        let height = self.area[3] as f64;
        let ends = |(i, c): (usize, Rect)| {
            let y = self.top(i) + (c[1] * self.k()) as f64;
            (y, y + (c[3] * self.k()) as f64)
        };
        let seen = |b| {
            let (a, z) = ends(b);
            z > self.y && a < self.y + height
        };
        let (y, end) = ends((i, c));
        if !asked && !before.is_none_or(seen) || y >= self.y + 8. && end <= self.y + height - 60. {
            return;
        }
        if self.is_reading() && !self.reads_wide() {
            // By whole pages.
            if !seen((i, c)) {
                self.go_to_page(i);
            }
            return;
        }
        self.scroll_to(true, y - height / 4.);
    }
    /// The page and the box of the start of a word: near the last one or, if so asked, on any page.
    fn aloud_box(&self, w: (TextPos, TextPos), all: bool) -> Option<(usize, Rect)> {
        let near = self.aloud.page.saturating_sub(1)..(self.aloud.page + 2).min(self.pages.len());
        let of = |i: usize| self.pages[i].texts.iter().find(|t| said(t, w).is_some()).map(|t| (i, [t.x, t.y, t.w, t.h]));
        near.clone().find_map(of).or_else(|| (0..self.pages.len()).filter(|i| all && !near.contains(i)).find_map(of))
    }
    pub(super) fn paint_aloud(&self, g: &Page, o: &mut Vec<Command>) {
        let Some(w) = self.aloud.word else { return };
        for t in &g.texts {
            if let Some((a, b)) = said(t, w) {
                o.push(layout::turned_box(t.part(edit::x_of(t, a), edit::x_of(t, b)), t.angle.degrees(), 0xFFB000, 0.45));
            }
        }
    }
}
/// The bytes of a piece of text that are of a word.
fn said(t: &PageText, (a, b): (TextPos, TextPos)) -> Option<(usize, usize)> {
    if t.source.p != a.p || a.p == 0 || t.source.begin >= b.i || t.until() <= a.i {
        return None;
    }
    Some((t.byte_of(a.i), t.byte_of(b.i.min(t.until()))))
}
#[cfg(test)]
impl WordView {
    pub(crate) fn said_word(&self) -> Option<(TextPos, TextPos)> {
        self.aloud.word
    }
    pub(crate) fn scrolled(&self) -> f64 {
        self.y
    }
}
