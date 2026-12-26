//! A word written twice in a row («el el»), which no dictionary sees.

/// Words that are said twice, by language: in all of them, those of laughing, singing or calling.
const TWICE: [(&str, &[&str]); 9] = [
    ("", &["bla", "ja", "je", "ji", "ha", "he", "hi", "ho", "na", "no", "sí", "tic", "toc", "bye", "pío"]),
    ("en", &["had", "that", "very"]),
    ("fr", &["nous", "vous", "très"]),
    ("de", &["die", "der", "das", "den", "dem", "sie"]),
    ("nl", &["dat", "die", "je", "ze"]),
    ("it", &["via", "man", "piano", "poco", "quasi", "così"]),
    ("pt", &["logo"]),
    ("es", &["muy", "ya", "casi"]),
    ("ca", &["molt", "poc", "gairebé"]),
];

/// The letters of a word that a text ends in, or begins with, if nothing else is stuck to them.
fn last_word(t: &str) -> &str {
    let i = t.char_indices().rev().take_while(|x| x.1.is_alphabetic()).last().map_or(t.len(), |x| x.0);
    if t[..i].ends_with(|c: char| joins(c)) { "" } else { &t[i..] }
}
fn first_word(t: &str) -> &str {
    let i = t.find(|c: char| !c.is_alphabetic()).unwrap_or(t.len());
    let rest = &t[i..];
    // «de de.» ends there, and «de de-más» or «de de'l» go on.
    let goes_on = rest.starts_with(joins) && rest.chars().nth(1).is_some_and(char::is_alphanumeric) || rest.starts_with(['_', '@', '.', '/']) && rest.chars().nth(1).is_some_and(char::is_alphanumeric);
    if goes_on { "" } else { &t[..i] }
}
fn joins(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '’' | '-' | '\u{2011}' | '_' | '@' | '/' | '\u{ad}')
}

/// The words that are the same as the one before, with only spaces between: where each is, in
/// bytes. `twice` says which are often said twice ([`often_twice`]). The second one is never a name
/// («Duran Duran») nor an initial.
pub fn repeated(s: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut begin = 0;
    let mut before = "";
    s.split([' ', '\u{a0}']).filter_map(move |t| {
        let at = begin;
        begin += t.len() + s[at + t.len()..].chars().next().map_or(0, char::len_utf8);
        if t.is_empty() {
            return None;
        }
        let (old, w) = (before, first_word(t));
        before = last_word(t);
        let same = !w.is_empty() && w.len() == old.len() && (w == old || w.chars().eq(old.chars().flat_map(char::to_lowercase)));
        (same && w.chars().all(|c| c.is_lowercase())).then_some((at, at + w.len()))
    })
}
/// Said twice on purpose more than by mistake, in that language.
pub fn often_twice(w: &str, code: &str) -> bool {
    let l = code.split(['-', '_']).next().unwrap_or("");
    TWICE.iter().any(|(x, v)| (x.is_empty() || *x == l) && v.contains(&w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_written_twice() {
        let f = |s: &str| repeated(s).map(|(a, b)| s[a..b].to_string()).collect::<Vec<_>>();
        assert_eq!(f("Mira el el perro de  de casa."), ["el", "de"]);
        assert_eq!(f("El el perro que que\u{a0}que"), ["el", "que", "que"]);
        assert_eq!(f("y así así, y «los los»."), ["así", "los"]);
        for s in ["Duran Duran", "el, el", "el. el", "el\tel", "el\nel", "1 1", "a-el el", "el el-la", "el el.com", "l'el el", "ella el el_x", "", "  ", "AA AA", "dé de"] {
            assert_eq!(f(s), [""; 0], "{s}");
        }
        assert!(often_twice("nous", "fr-FR") && !often_twice("nous", "es-ES") && often_twice("bla", "sv"));
    }
}
