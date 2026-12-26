//! The selected text taken to another place.
use super::*;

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
        self.as_one(|e| {
            let mut to = target;
            if !copies {
                // Where what followed it is now.
                let next = if e.doc.track_changes {
                    // It is still there, crossed out, but what the author had just written.
                    let rest = e.len(b.p).saturating_sub(b.i);
                    let end = e.step((a, b), false, |e| e.delete_tracked((a, b)).map(|x| (x.1, x.1)))?.1;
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
    /// Whether whole words of one paragraph are chosen, without the spaces beside them.
    pub fn whole_words(&self, sel: Selection) -> bool {
        let (a, b) = self.normalized(sel);
        if a.p != b.p || a == b || self.ranges_of(sel).is_some() {
            return false;
        }
        let ((before, first), (last, after)) = (self.beside(a), self.beside(b));
        in_word(first) && in_word(last) && !in_word(before) && !in_word(after)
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
        } else if before == Some(' ') && after.is_none_or(|c| ",.;:!?)]}»”’…".contains(c)) {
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
        let (before, after) = (self.beside(a).0, self.beside(b).1);
        // Inside another word, or in several paragraphs: as they come.
        if a.p != b.p || in_word(before) && in_word(after) {
            return Ok((a, b));
        }
        if in_word(after) {
            self.write((b, b), " ", &[])?;
        }
        if in_word(before) || before.is_some_and(|c| ",;:.!?)]}»”…".contains(c)) {
            self.write((a, a), " ", &[])?;
            (a.i, b.i) = (a.i + 1, b.i + 1);
        }
        Ok((a, b))
    }
    /// Does `f` with some words and the space that is left over or, if that space cannot be touched, only with them.
    fn without_gap(&mut self, sel: Selection, f: impl Fn(&mut Self, Selection) -> R<Selection>) -> R<Selection> {
        let gap = self.with_gap(sel);
        // What floats there stays: only the letters are of the word.
        if gap == self.normalized(sel) || self.around_floats(sel).is_some() {
            return f(self, sel);
        }
        f(self, gap).or_else(|_| f(self, sel))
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
            let end = f(e)?.1;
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
