//! Splits a text into words to check, with LibreOffice's default rules:
//! web addresses, e-mails, numbers, words with digits and acronyms are not checked.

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

/// Words to check in a text, as byte ranges.
pub fn words(s: &str) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut begin = 0;
    for t in s.split(|c: char| c.is_whitespace() || c == '\u{200b}') {
        let base = begin;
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
            if revisable(&t[i..end]) {
                v.push((base + i, base + end));
            }
        }
    }
    v
}
