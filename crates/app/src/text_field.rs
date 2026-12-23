//! Text being typed: cursor, selection and the usual keys.
use crate::ui::{Mods, Key};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextField {
    pub text: String,
    pub cur: usize,
    pub anchor: usize,
}
impl TextField {
    pub fn new(s: &str) -> TextField {
        TextField { text: s.into(), cur: s.len(), anchor: s.len() }
    }
    pub fn all(&mut self) {
        (self.anchor, self.cur) = (0, self.text.len());
    }
    pub fn range(&self) -> (usize, usize) {
        (self.cur.min(self.anchor), self.cur.max(self.anchor))
    }
    /// Chooses the word the cursor touches. False if there is none.
    pub fn word(&mut self) -> bool {
        let part = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '_');
        let a = self.text[..self.cur].char_indices().rev().take_while(|x| part(x.1)).last().map_or(self.cur, |x| x.0);
        let b = self.text[self.cur..].find(|c| !part(c)).map_or(self.text.len(), |k| self.cur + k);
        if a < b {
            (self.anchor, self.cur) = (a, b);
        }
        a < b
    }
    pub fn selected(&self) -> &str {
        let (a, b) = self.range();
        &self.text[a..b]
    }
    pub fn set(&mut self, i: usize, extend: bool) {
        let mut i = i.min(self.text.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        self.cur = i;
        if !extend {
            self.anchor = i;
        }
    }
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.range();
        // More than fits in a cell is of no use.
        let s: String = s.chars().take(32_768).collect();
        self.text.replace_range(a..b, &s);
        self.set(a + s.len(), false);
    }
    fn neighbor(&self, i: usize, d: i32, word: bool) -> usize {
        let t = &self.text;
        let letter = |c: char| c.is_alphanumeric() || c == '_';
        if d < 0 {
            let mut v = t[..i].char_indices().rev().peekable();
            let Some((mut p, _)) = v.next() else { return 0 };
            if word {
                let mut inside = t[p..].starts_with(letter);
                for (q, c) in v {
                    if inside && !letter(c) {
                        break;
                    }
                    inside |= letter(c);
                    p = q;
                }
            }
            p
        } else {
            let mut v = t[i..].char_indices().map(|(p, c)| (p + i, c));
            let Some((p, c)) = v.next() else { return t.len() };
            if !word {
                return p + c.len_utf8();
            }
            let mut outside = !letter(c);
            for (q, c) in v {
                if outside && letter(c) {
                    return q;
                }
                outside |= !letter(c);
            }
            t.len()
        }
    }
    fn line(&self, i: usize) -> (usize, usize) {
        let a = self.text[..i].rfind('\n').map_or(0, |k| k + 1);
        (a, self.text[i..].find('\n').map_or(self.text.len(), |k| i + k))
    }
    /// Moves up or down a line, if there is one.
    fn vertical(&mut self, d: i32, m: Mods) -> bool {
        let (a, b) = self.line(self.cur);
        let col = self.text[a..self.cur].chars().count();
        let (x, y) = if d < 0 {
            if a == 0 {
                return false;
            }
            self.line(a - 1)
        } else {
            if b == self.text.len() {
                return false;
            }
            self.line(b + 1)
        };
        let i = self.text[x..y].char_indices().nth(col).map_or(y, |c| x + c.0);
        self.set(i, m.shift);
        true
    }
    /// Returns whether the key was meant for the field.
    pub fn key(&mut self, k: Key, m: Mods, text: Option<&str>) -> bool {
        let (a, b) = self.range();
        match k {
            Key::Left | Key::Right => {
                // In a line that begins right to left, the next letter is on the left.
                let (s, e) = self.line(self.cur);
                let d = if (k == Key::Left) != render::bidi::starts_rtl(&self.text[s..e]) { -1 } else { 1 };
                if a != b && !m.shift {
                    self.set(if d < 0 { a } else { b }, false);
                } else {
                    self.set(self.neighbor(self.cur, d, m.ctrl), m.shift);
                }
            }
            Key::Up => return self.vertical(-1, m),
            Key::Down => return self.vertical(1, m),
            Key::Home => self.set(if m.ctrl { 0 } else { self.line(self.cur).0 }, m.shift),
            Key::End => self.set(if m.ctrl { self.text.len() } else { self.line(self.cur).1 }, m.shift),
            Key::Backspace | Key::Delete => {
                if a == b {
                    self.anchor = self.neighbor(self.cur, if k == Key::Backspace { -1 } else { 1 }, m.ctrl);
                }
                self.insert("");
            }
            Key::Char('a') if m.ctrl => self.all(),
            Key::Char(_) if !m.ctrl && !m.alt => {
                let s: String = text.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if !s.is_empty() {
                    self.insert(&s);
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_word_under_the_cursor() {
        let mut c = TextField::new("uno niño, tres");
        c.set(6, false);
        assert!(c.word());
        assert_eq!(c.selected(), "niño");
        c.set(0, false);
        assert!(c.word());
        assert_eq!(c.selected(), "uno");
        let mut c = TextField::new("a  b");
        c.set(2, false);
        assert!(!c.word());
    }
    /// The arrows go to the side they point to.
    #[test]
    fn arrows_from_right_to_left() {
        let mut c = TextField::new("שלום\nabc");
        c.set(0, false);
        c.key(Key::Right, Mods::default(), None);
        assert_eq!(c.cur, 0);
        c.key(Key::Left, Mods::default(), None);
        assert_eq!(c.cur, 2);
        c.key(Key::Right, Mods::default(), None);
        assert_eq!(c.cur, 0);
        c.set("שלום\n".len(), false);
        c.key(Key::Right, Mods::default(), None);
        assert_eq!(&c.text[c.cur..], "bc");
    }
    #[test]
    fn types_and_moves() {
        let mut c = TextField::new("año nuevo");
        let n = Mods::default();
        let ctrl = Mods { ctrl: true, ..n };
        let may = Mods { shift: true, ..n };
        c.key(Key::Left, ctrl, None);
        c.key(Key::Char('e'), n, Some("é"));
        assert_eq!(c.text, "año énuevo");
        c.key(Key::Home, n, None);
        c.key(Key::Right, n, None);
        c.key(Key::Right, may, None);
        assert_eq!(c.selected(), "ñ");
        c.key(Key::Char('n'), n, Some("n"));
        c.key(Key::Delete, ctrl, None);
        assert_eq!(c.text, "anénuevo");
        c.key(Key::Char('a'), ctrl, None);
        c.key(Key::Backspace, n, None);
        c.key(Key::Backspace, n, None);
        assert_eq!(c.text, "");
        c.insert("uno\ndós\nx");
        assert!(c.key(Key::Up, n, None) && c.key(Key::End, n, None));
        assert_eq!(&c.text[c.cur..], "\nx");
        assert!(c.key(Key::Up, n, None) && !c.key(Key::Up, n, None));
        c.key(Key::Char('a'), ctrl, None);
        c.key(Key::Right, ctrl, None);
        assert_eq!(c.cur, c.text.len());
    }
}
