//! Moves of the keyboard by sentences, and what is written with several keys.
use super::*;
use document::edit::{Selection, TextPos};

/// The longest code of a character, with its `U+`.
const LONGEST: usize = 8;

impl WordView {
    /// From the cursor to the end of its sentence, or to where it starts.
    pub fn rest_of_sentence(&self, back: bool) -> Option<Selection> {
        let s = self.current_selection()?;
        if s.0 != s.1 {
            return Some(s);
        }
        let t = self.with_editor(|e| e.logical(s.1.p))?;
        let at = s.1.i as usize;
        let to = if back { sentence_start(&t, at) } else { sentence_end(&t, at) };
        let to = TextPos { i: to as u32, ..s.1 };
        Some(if back { (to, s.1) } else { (s.1, to) })
    }
    /// The sentence that was clicked is chosen, besides what already was. Not if something is, there.
    pub fn choose_sentence(&mut self) -> bool {
        let Some((from, at)) = self.current_selection().filter(|_| self.editor().is_some()) else { return false };
        let Some(t) = self.with_editor(|e| e.logical(at.p)).filter(|t| from == at && !t.trim().is_empty()) else { return false };
        let (a, b) = sentence_around(&t, at.i as usize);
        let more = self.more().to_vec();
        self.go_to_pos((TextPos { i: a as u32, ..at }, TextPos { i: b as u32, ..at }));
        self.set_ranges(more, None);
        true
    }
}
/// The full stop, the exclamation and the question mark of Chinese and Japanese, and the Arabic question mark.
const WIDE: [u32; 3] = [0x3002, 0xFF01, 0xFF1F];
const ARABIC: u32 = 0x61F;
/// What an object is in the text of its paragraph.
const OBJECT: u32 = 0xFFFC;

/// Shortened words that do not end a sentence when a name or a number follows.
const SHORT: [&str; 33] = [
    "sr", "sra", "srta", "sres", "sras", "dr", "dra", "dres", "d", "dª", "dña", "prof", "ing", "lic", "arq", "ud", "uds", "vd", "vds", "excmo", "excma", "ilmo", "ilma", "mr", "mrs", "ms", "st", "núm", "pág", "art", "cap", "fig", "avda",
];
/// The full stop at the end of `before` is that of a shortened word, and the sentence goes on.
fn shortened(before: &str, next: char) -> bool {
    let word = before.trim_end_matches('.').rsplit(|c: char| c.is_whitespace() || matches!(c, '(' | '«' | '"' | '“' | '¿' | '¡')).next().unwrap_or_default();
    let mut letters = word.chars();
    // An initial: «A. Pérez».
    let initial = matches!((letters.next(), letters.next()), (Some(c), None) if c.is_uppercase());
    (next.is_uppercase() || next.is_numeric()) && (initial || SHORT.contains(&word.to_lowercase().as_str()))
}

/// Where the sentences of a text end, each with its closing marks and the space after it.
fn ends(t: &str) -> impl Iterator<Item = usize> + '_ {
    let mut c = t.char_indices().peekable();
    std::iter::from_fn(move || {
        while let Some((at, x)) = c.next() {
            let wide = x == '\n' || WIDE.contains(&(x as u32));
            if !wide && x as u32 != ARABIC && !matches!(x, '.' | '!' | '?' | '…') {
                continue;
            }
            while c.next_if(|n| matches!(n.1, '.' | '!' | '?' | '…' | '"' | '\'' | '»' | '”' | '’' | ')' | ']')).is_some() {}
            let mark = c.peek().map_or(t.len(), |n| n.0);
            let mut spaces = 0;
            while c.next_if(|n| n.1 == ' ' || n.1 == '\u{A0}').is_some() {
                spaces += 1;
            }
            // «p. m.», «¿Qué?, dijo»: what goes on in small letters is still the same one.
            if let Some((_, n)) = c.peek().filter(|_| !wide && spaces > 0) {
                if n.is_lowercase() || x == '.' && mark == at + 1 && shortened(&t[..mark], *n) {
                    continue;
                }
            }
            // Not in the middle of a number or an address.
            if wide || spaces > 0 || c.peek().is_none() {
                return Some(c.peek().map_or(t.len(), |n| n.0));
            }
        }
        None
    })
}
pub fn sentence_end(t: &str, at: usize) -> usize {
    ends(t).find(|e| *e > at).unwrap_or(t.len()).max(at)
}
pub fn sentence_start(t: &str, at: usize) -> usize {
    ends(t).take_while(|e| *e < at).last().unwrap_or(0)
}
/// The sentence that has the letter there.
fn sentence_around(t: &str, at: usize) -> (usize, usize) {
    let end = sentence_end(t, at);
    let start = if at >= t.len() { sentence_start(t, at) } else { ends(t).take_while(|e| *e <= at).last().unwrap_or(0) };
    (start, end)
}
/// The code that is written before the cursor becomes its character, and a character its code: how
/// many bytes go, and what comes instead.
pub fn swap_code(before: &str) -> Option<(usize, String)> {
    let hex = before.bytes().rev().take(LONGEST).take_while(u8::is_ascii_hexdigit).count();
    let digits = &before[before.len() - hex..];
    let marked = before[..before.len() - hex].ends_with("U+") || before[..before.len() - hex].ends_with("u+");
    let character = |d: &str| u32::from_str_radix(d, 16).ok().and_then(char::from_u32).filter(|c| !c.is_control() && !matches!(*c as u32, 0xFFFE | 0xFFFF));
    if marked && (1..=6).contains(&hex) {
        return character(digits).map(|c| (hex + 2, c.to_string()));
    }
    // Without the mark, as many as a code has.
    if (4..=6).contains(&hex) {
        if let Some(c) = character(digits) {
            return Some((hex, c.to_string()));
        }
    }
    let c = before.chars().next_back().filter(|c| !c.is_control() && *c as u32 != OBJECT)?;
    Some((c.len_utf8(), format!("U+{:04X}", c as u32)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sentences() {
        let t = "Uno dos. ¿Tres? Vale 3.5 euros (o no). Fin";
        assert_eq!(&t[sentence_start(t, 5)..sentence_end(t, 5)], "Uno dos. ");
        for (at, sentence) in [(0, "Uno dos. "), (5, "Uno dos. "), ("Uno dos. ".len(), "¿Tres? ")] {
            let (a, b) = sentence_around(t, at);
            assert_eq!(&t[a..b], sentence);
        }
        let at = t.find("3.5").unwrap() + 2;
        assert_eq!(&t[sentence_start(t, at)..sentence_end(t, at)], "Vale 3.5 euros (o no). ");
        assert_eq!((sentence_end(t, t.len()), sentence_start("", 0), sentence_end("", 0)), (t.len(), 0, 0));
        // At the start of one, back takes the one before.
        assert_eq!(sentence_start(t, "Uno dos. ".len()), 0);
    }
    #[test]
    fn a_shortened_word_does_not_end_a_sentence() {
        let t = "Vino el Sr. López a las 5 p. m. con A. Pérez. Sí. Fue a las 5 p. m. Nada más… o no.\nfin";
        let mut a = 0;
        let v: Vec<&str> = ends(t).map(|b| &t[std::mem::replace(&mut a, b)..b]).collect();
        assert_eq!(v, ["Vino el Sr. López a las 5 p. m. con A. Pérez. ", "Sí. ", "Fue a las 5 p. m. ", "Nada más… o no.\n"]);
    }
    #[test]
    fn codes() {
        assert_eq!(swap_code("vale 20ac"), Some((4, "€".into())));
        assert_eq!(swap_code("U+e1"), Some((4, "á".into())));
        assert_eq!(swap_code("á"), Some((2, "U+00E1".into())));
        // Not a character: the last letter gives its code.
        assert_eq!(swap_code("d800"), Some((1, "U+0030".into())));
        assert_eq!((swap_code(""), swap_code("U+7")), (None, None));
    }
}
