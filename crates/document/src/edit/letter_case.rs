//! Upper and lower case of text that is already written.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterCase {
    Upper,
    Lower,
    /// Only the first letter of each sentence.
    Sentence,
    /// The first letter of each word.
    Title,
    /// Each letter the other way round.
    Toggle,
}

/// Ends a sentence, so the next letter starts another one.
fn ends_sentence(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '\n' | '。' | '！' | '？')
}

impl LetterCase {
    /// `t[a..b]` with this case. What goes before decides whether a word or a sentence starts.
    pub fn apply(self, t: &str, a: usize, b: usize) -> String {
        let inside = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’');
        let before = &t[..a];
        let mut word = before.chars().next_back().is_some_and(inside);
        // A sentence starts at the beginning, or when a full stop and a space come before.
        let mut sentence = true;
        let mut spaces = false;
        for c in before.chars().rev().take(400) {
            if c.is_alphanumeric() || ends_sentence(c) && !spaces && c != '\n' {
                sentence = false;
                break;
            }
            if ends_sentence(c) {
                break;
            }
            spaces |= c.is_whitespace();
        }
        // After a stop, waiting for the space that confirms it: 3.5 or rust.org are not sentences.
        let mut stop = before.chars().next_back().is_some_and(ends_sentence);
        let mut o = String::with_capacity(b - a);
        let mut it = t[a..b].char_indices().peekable();
        while let Some((i, c)) = it.next() {
            let up = match self {
                LetterCase::Upper => true,
                LetterCase::Lower => false,
                LetterCase::Sentence => sentence,
                LetterCase::Title => !word,
                LetterCase::Toggle => c.is_lowercase(),
            };
            if up {
                // One letter that becomes two (ß) only when everything is in capitals.
                let mut u = c.to_uppercase();
                match (u.len(), self) {
                    (1, _) => o.extend(u.next()),
                    (_, LetterCase::Upper) => o.extend(u),
                    _ => o.push(c),
                }
            } else if c == 'Σ' && word && !t[a + i + c.len_utf8()..].starts_with(char::is_alphabetic) {
                o.push('ς');
            } else {
                o.extend(c.to_lowercase());
            }
            word = inside(c);
            if c.is_alphanumeric() {
                (sentence, stop) = (false, false);
            } else if ends_sentence(c) {
                stop = true;
                sentence |= c == '\n';
            } else if c.is_whitespace() && stop {
                sentence = true;
            }
        }
        o
    }
    /// The one that follows for a text, when going round with a key: lower case, first letter
    /// of the sentence, of each word, capitals.
    pub fn next(t: &str) -> LetterCase {
        let equal = |k: LetterCase| k.apply(t, 0, t.len()) == t;
        if equal(LetterCase::Upper) {
            LetterCase::Lower
        } else if equal(LetterCase::Lower) {
            LetterCase::Sentence
        } else if equal(LetterCase::Sentence) && !equal(LetterCase::Title) {
            LetterCase::Title
        } else {
            LetterCase::Upper
        }
    }
    /// This one, or the next in the round if it leaves `t[a..b]` as it is: a word in the
    /// middle of a sentence has no capital to gain from it.
    pub fn or_next(self, t: &str, a: usize, b: usize) -> LetterCase {
        if self == LetterCase::Sentence && self.apply(t, a, b) == t[a..b] { LetterCase::Title } else { self }
    }
}

/// The word around a position of a text.
pub(super) fn word_at(t: &str, i: usize) -> Option<(usize, usize)> {
    let inside = |c: char| is_word_char(c) || matches!(c, '\'' | '’');
    let a = i - t[..i].chars().rev().take_while(|c| inside(*c)).map(char::len_utf8).sum::<usize>();
    let b = i + t[i..].chars().take_while(|c| inside(*c)).map(char::len_utf8).sum::<usize>();
    (a < b).then_some((a, b))
}

impl Editor {
    /// Without anything selected, the word at the cursor.
    pub fn selection_or_word(&self, sel: Selection) -> Selection {
        if sel.0 != sel.1 {
            return sel;
        }
        let s = sel.1;
        let t = self.logical(s.p);
        // What is struck out in the middle of a word does not divide it.
        let gone: Vec<(u32, u32)> = runs(&self.fonts(s.p)).filter(|(_, x)| x.deleted && x.len > 0).map(|(a, x)| (a, a + x.len)).collect();
        let before = |i: u32| gone.iter().map(|(a, b)| i.min(*b).saturating_sub(*a)).sum::<u32>();
        let shown = if gone.is_empty() { t } else { self.shown_text(s.p) };
        let Some((a, b)) = word_at(&shown, ((s.i - before(s.i)) as usize).min(shown.len())) else { return sel };
        // Where it begins, past what is struck out there; and where it ends, before it.
        let back = |i: usize, past: bool| gone.iter().fold(i as u32, |i, (a, b)| if *a < i || past && *a == i { i + b - a } else { i });
        (TextPos { i: back(a, true), ..s }, TextPos { i: back(b, false), ..s })
    }
    /// The word that a position is inside of, and not at one of its ends. Where words are not
    /// apart from each other there is no telling which.
    pub fn word_around(&self, s: TextPos) -> Option<Selection> {
        let w = self.selection_or_word((s, s));
        (w.0.i < s.i && s.i < w.1.i && !self.logical(s.p).get(w.0.i as usize..w.1.i as usize)?.contains(ooxml::word_ends::unseparated)).then_some(w)
    }
    /// Changes the case of the selection, or of the word at the cursor. Without one, the
    /// next one in the round. Returns the text that changed, still selected.
    pub fn letter_case(&mut self, sel: Selection, case: Option<LetterCase>) -> R<Selection> {
        let (a, b) = self.reach(self.selection_or_word(sel));
        if a == b {
            return Ok(sel);
        }
        let v = self.spans((a, b));
        let limits = |e: &Self, p: u32| (if p == a.p { a.i as usize } else { 0 }, if p == b.p { b.i as usize } else { e.len(p) as usize });
        let case = case.unwrap_or_else(|| {
            // The first texts are enough to know how it is now.
            let mut t = String::new();
            for p in &v {
                let (d, h) = limits(self, *p);
                t.push_str(&self.logical(*p)[d..h]);
                t.push('\n');
                if t.len() > 4000 {
                    break;
                }
            }
            match v[..] {
                [p] => {
                    let (d, h) = limits(self, p);
                    LetterCase::next(&t).or_next(&self.logical(p), d, h)
                }
                _ => LetterCase::next(&t),
            }
        });
        let empty = sel.0 == sel.1;
        self.step(sel, false, |e| {
            let (mut end, before) = (b, e.len(b.p));
            let mut cursor = sel.1;
            for p in v {
                let t = e.logical(p);
                let (d, h) = limits(e, p);
                let f = e.fonts(p);
                let (pp, i, mut x) = e.place(p)?;
                let homes = many::Homes::of(&x);
                let ranges: Vec<_> = runs(&f)
                    .filter(|(_, y)| y.id != 0 && y.text && !y.deleted && (!homes.alternates || alternate(&x, y.id).is_none()))
                    .map(|(k, y)| ((k as usize).max(d), ((k + y.len) as usize).min(h), k as usize, y.id))
                    .filter(|r| r.0 < r.1)
                    .collect();
                let mut done = vec![];
                // From the end, so what is still to be done does not move.
                for (from, to, begin, id) in ranges.into_iter().rev() {
                    let s = case.apply(&t, from, to);
                    if s == t[from..to] {
                        continue;
                    }
                    let mut one = Done { from: from as u32, to: to as u32, at: 0, gone: (to - from) as u32, len: s.len() as u32 };
                    if e.doc.track_changes {
                        let (gone, at) = e.replace_in(&mut x, &f, from as u32, to as u32, &s);
                        (one.gone, one.at) = (gone, at.saturating_sub(one.from));
                    } else if let Some(y) = homes.find_mut(&mut x, id) {
                        let mut v = y.text();
                        v.replace_range(from - begin..to - begin, &s);
                        set_t(y, &v);
                    }
                    done.insert(0, one);
                }
                if p == cursor.p {
                    cursor.i = carried_along(&done, cursor.i);
                }
                if !done.is_empty() {
                    e.set_paragraph(pp, i, x);
                }
            }
            e.reread()?;
            // With track changes, what was there is still in the text, struck out.
            end.i = (b.i + e.len(b.p)).saturating_sub(before).min(e.len(b.p));
            cursor.i = cursor.i.min(e.len(cursor.p));
            Ok(if empty { (cursor, cursor) } else { (a, end) })
        })
    }
}
