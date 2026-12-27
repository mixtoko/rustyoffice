//! The selected text taken to another place.
use super::*;

/// The space that went with some words that were cut or deleted.
#[derive(Clone)]
pub(super) struct Gap {
    /// Where they were.
    at: TextPos,
    /// It was after them, or before.
    after: bool,
    look: Option<Elem>,
}
impl Gap {
    /// Whether it comes back before `s`, that is written there. A sign needs none, nor another space.
    pub(super) fn returns_before(&self, s: &str) -> bool {
        !self.after && s.chars().next().is_some_and(|c| !c.is_whitespace() && !closes(c))
    }
    /// The look of what is written at the start of a paragraph: with no letter before it, it had that of the space.
    pub(super) fn look_at(&self, at: u32) -> Look {
        (at == 0).then(|| self.look.clone())
    }
    pub(super) fn returns_after(&self, s: &str) -> bool {
        self.after && s.chars().next_back().is_some_and(|c| !c.is_whitespace())
    }
}
/// What goes next to the word before it.
fn closes(c: char) -> bool {
    ",.;:!?)]}»”’…".contains(c)
}
fn in_word(c: Option<char>) -> bool {
    c.is_some_and(char::is_alphanumeric)
}

impl Editor {
    /// The text of a paragraph up to a place.
    pub fn text_before(&self, s: TextPos) -> String {
        self.logical(s.p).get(..s.i as usize).unwrap_or("").to_string()
    }
    /// Moves the selection, with its format, to `target`; with `copies` it stays here too.
    pub fn move_text(&mut self, sel: Selection, target: TextPos, copies: bool) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        if a == b || self.normalized((a, target)).0 == a && self.normalized((target, b)).0 == target {
            // Onto itself.
            return Ok(sel);
        }
        let mut clip = self.copy((a, b)).filter(|_| self.cell_block(a.p, b.p).is_none()).ok_or("esa selección no se puede arrastrar: córtala y pégala")?;
        if !copies {
            self.without_floats((a, b), &mut clip);
        }
        self.as_one(|e| {
            let mut to = target;
            if !copies {
                // Where what followed it is now.
                let next = if e.doc.track_changes {
                    // It is still there, crossed out, but what the author had just written.
                    let rest = e.len(b.p).saturating_sub(b.i);
                    let end = e.step((a, b), false, |e| e.strike_words((a, b)).map(|x| (x.1, x.1)))?.1;
                    if e.order.contains_key(&b.p) { TextPos { p: b.p, i: e.len(b.p).saturating_sub(rest) } } else { end }
                } else {
                    e.delete((a, b))?;
                    // In another cell they are not one paragraph now.
                    if a.p != b.p && e.order.contains_key(&b.p) { TextPos { p: b.p, i: 0 } } else { a }
                };
                if to.p == b.p && to.i >= b.i {
                    to = TextPos { p: next.p, i: next.i + to.i - b.i };
                }
                if !e.exists(to) || to.i > e.len(to.p) {
                    return Err("ahí no se puede soltar".into());
                }
            }
            if !copies {
                e.names_to_move(&mut clip.0, true);
            }
            let k = e.order.get(&to.p).copied();
            let end = e.paste((to, to), &clip)?.1;
            // An empty paragraph has been left to what goes in its place.
            if !e.exists(to) {
                to = k.and_then(|k| e.ids.get(k)).map_or(end, |p| TextPos { p: *p, i: 0 });
            }
            // Chosen still, to go on with it.
            Ok((to, end))
        })
    }

    // ---------- Whole words, with the spaces around them ----------

    /// What is before and after a place of a paragraph.
    fn beside(&self, s: TextPos) -> (Option<char>, Option<char>) {
        let t = self.logical(s.p);
        let at = s.i as usize;
        (t.get(..at).and_then(|t| t.chars().next_back()), t.get(at..).and_then(|t| t.chars().next()))
    }
    /// The same without what is struck out, that is no longer there.
    fn left_beside(&self, s: TextPos) -> (Option<char>, Option<char>) {
        let (t, f) = (self.logical(s.p), self.fonts(s.p));
        let struck = |i: usize| runs(&f).any(|(a, x)| x.deleted && (a as usize) <= i && i < (a + x.len) as usize);
        let at = (s.i as usize).min(t.len());
        (t[..at].char_indices().rev().find(|c| !struck(c.0)).map(|c| c.1), t[at..].char_indices().find(|c| !struck(at + c.0)).map(|c| c.1))
    }
    /// Whether whole words of one paragraph are chosen, without the spaces beside them. The signs that end a
    /// sentence may go with the last one.
    pub fn whole_words(&self, sel: Selection) -> bool {
        let (a, b) = self.normalized(sel);
        if a.p != b.p || a == b || self.ranges_of(sel).is_some() {
            return false;
        }
        let ((before, first), (last, after)) = (self.beside(a), self.beside(b));
        let ends = |c: char| ".,;:!?…".contains(c);
        let signed = last.is_some_and(ends) && !after.is_some_and(ends) && {
            let t = self.logical(a.p);
            in_word(t.get(a.i as usize..b.i as usize).and_then(|t| t.trim_end_matches(ends).chars().next_back()))
        };
        in_word(first) && (in_word(last) || signed) && !in_word(before) && !in_word(after)
    }
    /// The words of a selection that is only whole words, without the spaces after them.
    pub fn words_of(&self, sel: Selection) -> Option<Selection> {
        let (a, mut b) = self.normalized(sel);
        if a.p != b.p {
            return None;
        }
        let t = self.logical(b.p);
        b.i = t.get(..b.i as usize)?.trim_end_matches(' ').len() as u32;
        (a.i < b.i && self.ranges_of(sel).is_none() && self.whole_words((a, b))).then_some((a, b))
    }
    /// Some words with the space that would be left over without them, if there is one: the one after them
    /// or, at the end or before a sign, the one before.
    fn with_gap(&self, sel: Selection) -> Selection {
        let (mut a, mut b) = self.normalized(sel);
        // In a field to fill in, only what is in it.
        if self.typing_form(b, true).is_some() {
            return (a, b);
        }
        let (before, after) = (self.beside(a).0, self.beside(b).1);
        if after == Some(' ') && before.is_none_or(|c| " ([{¿¡«“‘".contains(c)) {
            b.i += 1;
        } else if before == Some(' ') && after.is_none_or(closes) {
            a.i -= 1;
        }
        (a, b)
    }
    /// Takes away the space that is left over where some words were.
    fn close_gap(&mut self, at: TextPos) -> R<TextPos> {
        let gap = self.with_gap((at, at));
        if gap.0 != gap.1 {
            self.delete(gap)?;
        }
        Ok(gap.0)
    }
    /// Puts the spaces that some words need where they are now. Where they end up.
    fn set_apart(&mut self, sel: Selection) -> R<Selection> {
        let (mut a, mut b) = self.normalized(sel);
        let ((before, first), (last, after)) = (self.left_beside(a), self.left_beside(b));
        // Inside another word, or in several paragraphs: as they come.
        if a.p != b.p || in_word(before) && in_word(after) {
            return Ok((a, b));
        }
        if in_word(after) && !last.is_some_and(char::is_whitespace) {
            self.write((b, b), " ", &[])?;
        }
        if (in_word(before) || before.is_some_and(|c| ",;:.!?)]}»”…".contains(c))) && !first.is_some_and(char::is_whitespace) {
            self.write((a, a), " ", &[])?;
            (a.i, b.i) = (a.i + 1, b.i + 1);
        }
        Ok((a, b))
    }
    /// Does `f` with some words and the space that is left over or, if that space cannot be touched, only with them.
    fn without_gap(&mut self, sel: Selection, f: impl Fn(&mut Self, Selection) -> R<Selection>) -> R<Selection> {
        let ((a, b), gap) = (self.normalized(sel), self.with_gap(sel));
        if gap == (a, b) {
            return f(self, sel);
        }
        let after = gap.1 != b;
        let space = if after { (b, gap.1) } else { (gap.0, a) };
        let look = self.place(a.p)?.2;
        let look = links::format_typed(&look, &self.fonts(a.p), space.1.i);
        let mark = self.step_mark();
        // What floats there stays, with only the letters and the space going: each by itself.
        let done = if self.around_floats(sel).is_none() {
            f(self, gap)
        } else {
            self.as_one(|e| {
                if after {
                    e.delete(space)?;
                    return f(e, sel);
                }
                let end = f(e, sel)?.1;
                let was = e.len(a.p);
                e.delete(space)?;
                let end = TextPos { i: end.i - (was - e.len(a.p)), ..end };
                Ok((end, end))
            })
        };
        let r = match done {
            Ok(r) => r,
            Err(_) => return f(self, sel),
        };
        if let Some(u) = self.done.last_mut().filter(|u| u.id >= mark && r.0 == r.1) {
            u.gap = Some(Box::new(Gap { at: r.1, after, look }));
        }
        Ok(r)
    }
    /// The space that comes back if something is written at a place: the last thing done was to take away
    /// the words that were there, and the cursor has not moved since.
    pub(super) fn gap_at(&self, sel: Selection) -> Option<Box<Gap>> {
        self.done.last()?.gap.clone().filter(|g| sel == (g.at, g.at) && g.at.i <= self.len(g.at.p))
    }
    /// The cursor has been taken somewhere: what is written next has nothing to do with the last change.
    pub fn cursor_left(&mut self) {
        self.close_group();
        if let Some(u) = self.done.last_mut() {
            u.gap = None;
        }
    }
    /// Puts it back, inside a step. Where it is.
    pub(super) fn put_gap(&mut self, at: TextPos, g: &Gap) -> R<u32> {
        let f = self.fonts(at.p);
        let (pp, i, mut x) = self.place(at.p)?;
        let at = self.insert_as(&mut x, &f, at.i, " ", Some(g.look.clone()));
        self.set_paragraph(pp, i, x);
        self.reread()?;
        Ok(at)
    }
    /// After writing `s` where it was, in the step since `mark`.
    pub(super) fn gap_filled(&mut self, g: Gap, s: &str, mark: u64, at: TextPos, typed: bool) {
        // A space alone does not take its place: the word may come next.
        let waits = g.after && s.chars().all(char::is_whitespace);
        let Some(u) = self.done.last_mut().filter(|u| u.id >= mark) else { return };
        if waits {
            u.gap = Some(Box::new(Gap { at, ..g }));
        } else if typed {
            // The next letters are undone with this one.
            self.first_words = u.id;
        }
    }
    /// Pastes with `f`, and the space that went with the words that were there comes back.
    pub fn paste_in_gap(&mut self, sel: Selection, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        let Some(g) = self.gap_at(sel) else { return f(self) };
        let bare = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
        self.as_one(|e| {
            let r = f(e)?;
            let (from, mut end) = (g.at, r.1);
            // Of what only floats nothing is seen in the text.
            if !e.exists(from) || !e.exists(end) || end == from || e.past_floats(from, 1) == end {
                return Ok(r);
            }
            if g.after {
                if matches!(e.left_beside(end), (b, a) if bare(b) && bare(a)) {
                    e.step((end, end), false, |e| e.put_gap(end, &g).map(|_| (end, end)))?;
                }
            } else if matches!(e.left_beside(from), (b, a) if bare(b) && bare(a) && !a.is_some_and(closes)) {
                e.step((from, from), false, |e| e.put_gap(from, &g).map(|_| (from, from)))?;
                end.i += (end.p == from.p) as u32;
            }
            Ok((end, end))
        })
    }
    /// What is cut of a word goes without what floats anchored in it, that stays: see `around_floats`.
    pub fn copy_to_cut(&self, sel: Selection) -> Option<Clip> {
        let mut c = self.copy(sel)?;
        self.without_floats(sel, &mut c);
        Some(c)
    }
    pub(super) fn without_floats(&self, sel: Selection, clip: &mut Clip) {
        let Some(v) = self.around_floats(sel) else { return };
        let ((a, b), f) = (self.normalized(sel), self.fonts(sel.0.p));
        let Some(e) = clip.0.iter_mut().find(|e| e.id == a.p) else { return };
        let mut until = b.i;
        for r in v.iter().rev() {
            delete_in(e, &f, r.1.i, until);
            until = r.0.i;
        }
        delete_in(e, &f, a.i, until);
    }
    /// Strikes out a selection, or the letters of a word around what floats in it, that stays.
    pub(super) fn strike_words(&mut self, sel: Selection) -> R<Selection> {
        let Some(v) = self.around_floats(sel) else { return self.delete_tracked(sel) };
        let (a, b) = self.normalized(sel);
        let rest = self.len(b.p) - b.i;
        for r in v.iter().rev() {
            self.delete_tracked(*r)?;
            self.reread()?;
        }
        Ok((a, TextPos { p: b.p, i: self.len(b.p) - rest }))
    }
    /// Cuts whole words, and the space that is left over.
    pub fn cut_words(&mut self, sel: Selection) -> R<Selection> {
        self.without_gap(sel, |e, s| e.cut(s))
    }
    /// Deletes whole words, and the space that is left over. `back`, with Backspace.
    pub fn delete_words(&mut self, sel: Selection, back: bool) -> R<Selection> {
        self.without_gap(sel, |e, s| if back { e.delete(s) } else { e.delete_onwards(s) })
    }
    /// Pastes what was copied as whole words, apart from those beside.
    pub fn paste_words(&mut self, sel: Selection, clip: &Clip) -> R<Selection> {
        self.put_words(sel, |e| e.paste(sel, clip))
    }
    /// The same however they are pasted: `f` does it, and ends after them.
    pub fn put_words(&mut self, sel: Selection, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        let a = self.normalized(sel).0;
        self.as_one(|e| {
            let end = e.paste_in_gap(sel, f)?.1;
            if !e.exists(a) || end.p != a.p || end.i <= a.i {
                return Ok((end, end));
            }
            let b = e.set_apart((a, end))?.1;
            Ok((b, b))
        })
    }
    /// `move_text` with whole words.
    pub fn move_words(&mut self, sel: Selection, target: TextPos, copies: bool) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        if target.p == a.p && a.i <= target.i && target.i <= b.i {
            // Onto itself, or onto the space after it.
            return Ok(sel);
        }
        let Some(sel) = self.words_of(sel) else { return self.move_text(sel, target, copies) };
        let b = self.normalized(sel).1;
        let (closes, long) = (!copies && !self.doc.track_changes, self.len(a.p));
        self.as_one(|e| {
            let there = e.move_text(sel, target, copies)?;
            if there == sel {
                return Ok(there);
            }
            let (mut s, mut t) = e.set_apart(there)?;
            if closes && e.exists(a) {
                // Where they were, after what has been put before.
                let before = target.p == a.p && target.i <= a.i;
                let i = if before { a.i + (e.len(a.p) + b.i - a.i).saturating_sub(long) } else { a.i };
                let was = e.len(a.p);
                e.close_gap(TextPos { p: a.p, i })?;
                let less = was - e.len(a.p);
                if target.p == a.p && !before {
                    (s.i, t.i) = (s.i - less, t.i - less);
                }
            }
            Ok((s, t))
        })
    }
}
