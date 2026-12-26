//! Splits a text into words to check, with LibreOffice's default rules:
//! web addresses, e-mails, numbers, words with digits and acronyms are not checked. Neither are
//! the units of a number («600 mm», «0,15 €/kWh»), which dictionaries do not have.

/// Symbols of units, sorted. They are the same in every language.
pub(crate) const UNITS: [&str; 56] = [
    "Ah", "GB", "GHz", "GWh", "Hz", "KB", "MB", "MHz", "MPa", "MWh", "Mb", "Nm", "Pa", "TB", "Wh", "cc", "cg", "cl", "cm", "dB", "dL", "dam", "dg", "dl", "dm", "hPa", "ha", "hg", "hl", "hm",
    "kB", "kHz", "kJ", "kN", "kPa", "kV", "kW", "kWh", "kcal", "kg", "km", "lm", "lx", "mA", "mAh", "mL", "mV", "mW", "mg", "ml", "mm", "mol", "ms", "nm", "px", "rpm",
];

/// Part of a word (digits too, so the whole word can be discarded later).
fn letter(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c)
}
/// Does not change the word: soft hyphen and invisible joiners.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200d}' | '\u{2060}')
}
/// Joins two pieces of the same word if there are letters on both sides.
fn union(c: char) -> bool {
    matches!(c, '\'' | '’' | '-' | '\u{2011}')
}

fn is_address(t: &str) -> bool {
    let starts = |p: &str| t.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p));
    if t.contains("://") || starts("www.") || starts("mailto:") || t.contains('\\') {
        return true;
    }
    if let Some(i) = t.find('@') {
        if t[i + 1..].contains('.') && i > 0 {
            return true;
        }
    }
    t.starts_with('/') && t.matches('/').count() >= 2
}

/// Worth checking: no digits or ordinals («nº»), two letters or more, not all in capitals and not too long.
pub fn revisable(w: &str) -> bool {
    if w.len() > crate::MAX_WORD || w.chars().any(|c| c.is_numeric() || matches!(c, 'º' | 'ª') || c >= '\u{2e80}') {
        return false;
    }
    let letters = w.chars().filter(|c| c.is_alphabetic()).count();
    letters >= 2 && !w.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)
}

/// What is checked besides the words that [`revisable`] says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extra {
    /// Those written in capitals.
    pub capitals: bool,
    /// Those with some digit among their letters.
    pub numbers: bool,
}
impl Extra {
    fn takes(self, w: &str) -> bool {
        if revisable(w) {
            return true;
        }
        if self == Extra::default() || w.len() > crate::MAX_WORD || w.chars().any(|c| matches!(c, 'º' | 'ª') || c >= '\u{2e80}') {
            return false;
        }
        let (digits, capitals) = (w.chars().any(char::is_numeric), w.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase));
        w.chars().filter(|c| c.is_alphabetic()).count() >= 2 && (self.numbers || !digits) && (self.capitals || !capitals)
    }
}

/// Words to check in a text, as byte ranges.
pub fn words(s: &str) -> Vec<(usize, usize)> {
    words_of(s, Extra::default())
}
/// The same, with those that are not usually checked.
pub fn words_of(s: &str, extra: Extra) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut begin = 0;
    // The last word was a number.
    let mut counted = false;
    for t in s.split(|c: char| c.is_whitespace() || c == '\u{200b}') {
        let base = begin;
        let after_number = std::mem::replace(&mut counted, t.ends_with(|c: char| c.is_ascii_digit()));
        begin += t.len() + s[base + t.len()..].chars().next().map_or(0, char::len_utf8);
        if t.is_empty() || is_address(t) {
            continue;
        }
        // Without copying: it is walked with two characters of lookahead.
        let mut it = t.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if !letter(c) {
                continue;
            }
            let mut end = i + c.len_utf8();
            loop {
                while let Some(&(j, d)) = it.peek().filter(|x| letter(x.1) || invisible(x.1)) {
                    end = j + d.len_utf8();
                    it.next();
                }
                // An apostrophe or hyphen followed by a letter continues the word.
                let mut another = it.clone();
                match (another.next(), another.next()) {
                    (Some((_, u)), Some((j, d))) if union(u) && letter(d) => {
                        end = j + d.len_utf8();
                        it = another;
                    }
                    _ => break,
                }
            }
            let is_unit = || (after_number && i == 0 || t[..i].ends_with('/')) && UNITS.binary_search(&&t[i..end]).is_ok();
            if extra.takes(&t[i..end]) && !is_unit() {
                v.push((base + i, base + end));
            }
        }
    }
    v
}
