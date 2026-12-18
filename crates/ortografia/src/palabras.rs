//! Splits a text into words to check, with LibreOffice's default rules:
//! web addresses, e-mails, numbers, words with digits and acronyms are not checked.

/// Part of a word (digits too, so the whole word can be discarded later).
fn letra(c: char) -> bool {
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

fn es_direccion(t: &str) -> bool {
    let empieza = |p: &str| t.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p));
    if t.contains("://") || empieza("www.") || empieza("mailto:") || t.contains('\\') {
        return true;
    }
    if let Some(i) = t.find('@') {
        if t[i + 1..].contains('.') && i > 0 {
            return true;
        }
    }
    t.starts_with('/') && t.matches('/').count() >= 2
}

/// Worth checking: no digits, two letters or more, not all in capitals and not too long.
pub fn revisable(w: &str) -> bool {
    if w.len() > crate::MAX_PALABRA || w.chars().any(|c| c.is_numeric() || c >= '\u{2e80}') {
        return false;
    }
    let letras = w.chars().filter(|c| c.is_alphabetic()).count();
    letras >= 2 && !w.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)
}

/// Words to check in a text, as byte ranges.
pub fn palabras(s: &str) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut ini = 0;
    for t in s.split(|c: char| c.is_whitespace() || c == '\u{200b}') {
        let base = ini;
        ini += t.len() + s[base + t.len()..].chars().next().map_or(0, char::len_utf8);
        if t.is_empty() || es_direccion(t) {
            continue;
        }
        // Without copying: it is walked with two characters of lookahead.
        let mut it = t.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if !letra(c) {
                continue;
            }
            let mut fin = i + c.len_utf8();
            loop {
                while let Some(&(j, d)) = it.peek().filter(|x| letra(x.1) || invisible(x.1)) {
                    fin = j + d.len_utf8();
                    it.next();
                }
                // An apostrophe or hyphen followed by a letter continues the word.
                let mut otra = it.clone();
                match (otra.next(), otra.next()) {
                    (Some((_, u)), Some((j, d))) if union(u) && letra(d) => {
                        fin = j + d.len_utf8();
                        it = otra;
                    }
                    _ => break,
                }
            }
            if revisable(&t[i..fin]) {
                v.push((base + i, base + fin));
            }
        }
    }
    v
}
