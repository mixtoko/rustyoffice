//! Going around in the text of a shape with the keys and the mouse: the same in a slide and over
//! the cells of a sheet. Everything is in points of the shape before turning it.
use super::{Key, Mods};
use ooxml::text_edit::{whole, BodyPos, TextFormat};
use presentation::{Checkpoint, GlyphInfo, TextView};

/// Neighbouring letter in a text, or the start or end of the word. Always between two letters,
/// also from inside one.
fn neighbor(t: &str, i: usize, d: i32, word: bool) -> usize {
    if word {
        return ooxml::word_ends::next_word(t, i, d);
    }
    let i = whole(t, i);
    if d < 0 { t[..i].char_indices().next_back().map_or(0, |x| x.0) } else { t[i..].chars().next().map_or(t.len(), |c| i + c.len_utf8()) }
}
/// The word at a place of a text.
pub(crate) fn word_at(s: &str, i: usize) -> (usize, usize) {
    ooxml::word_ends::word_at(s, i)
}
/// Where the cursor goes: x, top and height.
pub(crate) fn cursor_pos(tv: &TextView, pos: BodyPos) -> Option<(f32, f32, f32)> {
    let hs = || tv.checkpoints.iter().filter(|h| h.para == pos.p);
    // They are in the order they are seen: with right-to-left text the last one is not the end.
    let h = hs().find(|h| h.begin <= pos.i && pos.i < h.end).or_else(|| hs().filter(|h| h.end <= pos.i).max_by_key(|h| h.end)).or_else(|| hs().next())?;
    Some((h.x + h.x_of(pos.i), h.y, h.h))
}
/// The place of the text at a point.
pub(crate) fn pos_at(tv: &TextView, (x, y): (f32, f32)) -> BodyPos {
    let far = |h: &Checkpoint| if y < h.y { h.y - y } else if y > h.y + h.h { y - h.y - h.h } else { 0. };
    let Some(m) = tv.checkpoints.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else { return BodyPos::default() };
    // Past the ends of the line, its start or its end, by the direction of the paragraph.
    let rtl = tv.paragraphs.get(m.para).is_some_and(|q| q.rtl);
    let (first, last) = tv.line_ends(m.para, m.line).unwrap_or_default();
    let side = |end: bool| if end { last } else { first };
    for (k, h) in tv.checkpoints.iter().filter(|h| h.para == m.para && h.line == m.line).enumerate() {
        if x < h.x + h.shape.width * h.size {
            let i = match x <= h.x {
                true if k == 0 => side(rtl),
                true => if h.shape.rtl { h.end } else { h.begin },
                false => h.byte_at(x - h.x).min(h.end),
            };
            return BodyPos { p: h.para, i: i.min(last) };
        }
    }
    BodyPos { p: m.para, i: side(!rtl) }
}
/// The letters before the cursor or, if something is chosen, at its start.
pub(crate) fn letter_at(tv: &TextView, cur: BodyPos, anchor: BodyPos) -> Option<GlyphInfo> {
    let d = cur.min(anchor);
    let i = if cur == anchor { d.i.saturating_sub(1) } else { d.i };
    let here = tv.checkpoints.iter().filter(|h| h.para == d.p).find(|h| h.begin <= i && i < h.end.max(h.begin + 1));
    here.map(|h| h.letter.clone()).or_else(|| tv.paragraphs.get(d.p).map(|p| p.letter.clone()))
}
/// What makes the letters between two places larger or smaller, each one a step from its own size.
pub(crate) fn steps(tv: &TextView, a: BodyPos, b: BodyPos, d: i32) -> Vec<(BodyPos, BodyPos, Vec<TextFormat>)> {
    let mut v: Vec<_> = tv.checkpoints.iter().filter(|h| h.para >= a.p && h.para <= b.p && h.begin < h.end).map(|h| (h.para, h.begin, h.letter.size)).collect();
    v.sort_by_key(|h| (h.0, h.1));
    let mut o = vec![];
    for (p, para) in tv.paragraphs.iter().enumerate().take(b.p + 1).skip(a.p) {
        let here = &v[v.partition_point(|h| h.0 < p)..v.partition_point(|h| h.0 <= p)];
        let (first, last) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { usize::MAX });
        // Each size goes as far as the next one begins.
        let mut parts: Vec<(usize, f32)> = vec![(first, here.iter().rev().find(|h| h.1 <= first).or(here.first()).map_or(para.letter.size, |h| h.2))];
        for h in here.iter().filter(|h| h.1 > first && h.1 < last) {
            if parts.last().is_some_and(|x| x.1 != h.2) {
                parts.push((h.1, h.2));
            }
        }
        for (k, (i, size)) in parts.iter().enumerate() {
            let end = parts.get(k + 1).map_or(last, |x| x.0);
            o.push((BodyPos { p, i: *i }, BodyPos { p, i: end }, vec![TextFormat::Size(ooxml::letter_sizes::step(*size, d))]));
        }
    }
    o
}
/// The boxes of what is chosen.
pub(crate) fn marks(tv: &TextView, a: BodyPos, b: BodyPos) -> Vec<[f32; 4]> {
    let mut v = vec![];
    for h in tv.checkpoints.iter().filter(|h| a != b && h.para >= a.p && h.para <= b.p) {
        let lo = if h.para == a.p { a.i.max(h.begin) } else { h.begin };
        let hi = if h.para == b.p { b.i.min(h.end) } else { h.end };
        let rest = if h.para < b.p && hi == h.end { h.size * 0.3 } else { 0. };
        if lo > hi || lo == hi && rest == 0. {
            continue;
        }
        // From right to left, it starts on the right.
        let (from, to) = (h.x_of(lo), h.x_of(hi));
        let (x0, x1) = if to < from { (h.x + to - rest, h.x + from) } else { (h.x + from, h.x + to + rest) };
        v.push([x0, h.y, x1 - x0, h.h]);
    }
    v
}

/// A text with the cursor in it: how it is laid out, the length of its paragraphs, and what one says.
pub(crate) struct Around<'a> {
    pub tv: &'a TextView,
    pub long: &'a [usize],
    pub says: &'a mut dyn FnMut(usize) -> String,
}
impl Around<'_> {
    fn len(&self, p: usize) -> usize {
        self.long.get(p).copied().unwrap_or(0)
    }
    fn end(&self) -> BodyPos {
        let p = self.long.len().saturating_sub(1);
        BodyPos { p, i: self.len(p) }
    }
    /// Where one letter or one word goes, also to another paragraph; `None` at the ends.
    fn beside(&mut self, c: BodyPos, d: i32, word: bool) -> Option<BodyPos> {
        if d < 0 {
            return if c.i > 0 {
                Some(BodyPos { p: c.p, i: neighbor(&(self.says)(c.p), c.i, -1, word) })
            } else {
                (c.p > 0).then(|| BodyPos { p: c.p - 1, i: self.len(c.p - 1) })
            };
        }
        if c.i < self.len(c.p) {
            Some(BodyPos { p: c.p, i: neighbor(&(self.says)(c.p), c.i, 1, word) })
        } else {
            (c.p + 1 < self.long.len()).then_some(BodyPos { p: c.p + 1, i: 0 })
        }
    }
    /// Where a key takes the cursor, and the column it aims for when going up and down. `None` if it
    /// is not a key that moves it.
    pub fn moved(&mut self, k: Key, m: Mods, cur: BodyPos, anchor: BodyPos, column: Option<f32>) -> Option<(BodyPos, Option<f32>)> {
        // In right-to-left text the arrows still go where they point.
        let rtl = self.tv.checkpoints.iter().find(|h| h.para == cur.p && h.begin <= cur.i && cur.i <= h.end).is_some_and(|h| h.shape.rtl);
        let to = match (k, rtl) {
            (Key::Left, false) | (Key::Right, true) if cur != anchor && !m.shift => cur.min(anchor),
            (Key::Right, false) | (Key::Left, true) if cur != anchor && !m.shift => cur.max(anchor),
            (Key::Left, false) | (Key::Right, true) => self.beside(cur, -1, m.ctrl).unwrap_or(cur),
            (Key::Right, _) | (Key::Left, _) => self.beside(cur, 1, m.ctrl).unwrap_or(cur),
            (Key::Home, _) if m.ctrl => BodyPos::default(),
            (Key::End, _) if m.ctrl => self.end(),
            (Key::Home | Key::End, _) => {
                let ends = self.tv.line_around(cur.p, cur.i);
                BodyPos { p: cur.p, i: ends.map_or(cur.i, |(a, b)| if k == Key::Home { a } else { b }) }
            }
            (Key::Up | Key::Down, _) => {
                let Some((x, y, h)) = cursor_pos(self.tv, cur) else { return Some((cur, column)) };
                let x = column.unwrap_or(x);
                let y = if k == Key::Up { y - h * 0.5 } else { y + h * 1.5 };
                let to = if self.tv.checkpoints.iter().any(|q| y >= q.y && y <= q.y + q.h) {
                    pos_at(self.tv, (x, y))
                } else if k == Key::Up {
                    BodyPos::default()
                } else {
                    self.end()
                };
                return Some((to, Some(x)));
            }
            _ => return None,
        };
        Some((to, None))
    }
    /// What Backspace or Delete take: what is chosen or, if nothing is, what is beside the cursor.
    pub fn erased(&mut self, back: bool, word: bool, cur: BodyPos, anchor: BodyPos) -> Option<(BodyPos, BodyPos)> {
        if cur != anchor {
            return Some((cur.min(anchor), cur.max(anchor)));
        }
        let to = self.beside(cur, if back { -1 } else { 1 }, word)?;
        Some((cur.min(to), cur.max(to)))
    }
}
