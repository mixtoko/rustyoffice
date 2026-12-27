//! Where the words of a text begin and end, for the keys and the mouse: the signs around a word are
//! not part of it.

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Space,
    Letter,
    Sign,
    /// What is not text (`\u{1}`): each one by itself.
    Object,
}
/// Accents and joiners: they are of what is before them.
fn joined(c: char) -> bool {
    matches!(c as u32, 0xAD | 0x300..=0x36F | 0x200C..=0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0x20D0..=0x20FF)
}
fn before(t: &str, i: usize) -> Option<char> {
    t.get(..i)?.chars().next_back()
}
fn at(t: &str, i: usize) -> Option<char> {
    t.get(i..)?.chars().next()
}
/// What the letter `c`, which is at `i`, is.
fn class(t: &str, i: usize, c: char) -> Class {
    if joined(c) {
        let of = t.get(..i).unwrap_or("").char_indices().rev().take(64).find(|x| !joined(x.1));
        return of.map_or(Class::Letter, |(k, c)| class(t, k, c));
    }
    let around = |f: fn(char) -> bool| before(t, i).is_some_and(|c| f(c) || joined(c)) && at(t, i + c.len_utf8()).is_some_and(f);
    match c {
        '\u{1}' => Class::Object,
        '_' => Class::Letter,
        // "l'aigua", "col·legi", "3,14".
        '\'' | '’' | '·' if around(char::is_alphabetic) => Class::Letter,
        '.' | ',' if around(char::is_numeric) => Class::Letter,
        c if c.is_whitespace() => Class::Space,
        c if c.is_alphanumeric() => Class::Letter,
        _ => Class::Sign,
    }
}
fn end(t: &str, i: usize) -> usize {
    let Some(c) = at(t, i) else { return t.len() };
    let of = class(t, i, c);
    if of == Class::Object {
        return i + c.len_utf8();
    }
    t[i..].char_indices().map(|(k, c)| (i + k, c)).find(|(k, c)| class(t, *k, *c) != of).map_or(t.len(), |x| x.0)
}
fn begin(t: &str, i: usize) -> usize {
    let Some(c) = before(t, i) else { return 0 };
    let last = i - c.len_utf8();
    let of = class(t, last, c);
    if of == Class::Object {
        return last;
    }
    t[..i].char_indices().rev().take_while(|(k, c)| class(t, *k, *c) == of).last().map_or(i, |x| x.0)
}

/// The word that a place touches or, if there is none, the signs or the spaces there.
pub fn word_at(t: &str, i: usize) -> (usize, usize) {
    let i = crate::text_edit::whole(t, i);
    let next = at(t, i).map(|c| class(t, i, c));
    let last = before(t, i).map(|c| class(t, i - c.len_utf8(), c));
    // At the end of a word, or of some signs before a space, it is of them.
    let back = match (last, next) {
        (Some(_), None) => true,
        (Some(a), Some(b)) => a != b && (a == Class::Letter || a == Class::Sign && b == Class::Space),
        _ => false,
    };
    if back { (begin(t, i), i) } else { (if last == next && next != Some(Class::Object) { begin(t, i) } else { i }, end(t, i)) }
}
/// The word that a place is in the middle of, and not at one of its ends: what a format asked for with
/// nothing selected is for. In the scripts that do not separate words there is no telling which.
pub fn inside_word(t: &str, i: usize) -> Option<(usize, usize)> {
    let i = crate::text_edit::whole(t, i);
    let (a, b) = word_at(t, i);
    let letter = at(t, a).is_some_and(|c| class(t, a, c) == Class::Letter);
    (letter && a < i && i < b && !t[a..b].contains(unseparated)).then_some((a, b))
}
/// Whether `c` is of a script written without spaces between its words.
pub fn unseparated(c: char) -> bool {
    matches!(c as u32, 0xE00..=0xEFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3040..=0x30FF | 0x3400..=0x9FFF | 0x20000..=0x3FFFF)
}
/// Where the next word begins, or this one, going back. Some signs together are as a word.
pub fn next_word(t: &str, i: usize, d: i32) -> usize {
    let mut i = crate::text_edit::whole(t, i);
    let space = |c: Option<char>| c.is_some_and(char::is_whitespace);
    if d < 0 {
        if space(before(t, i)) {
            i = begin(t, i);
        }
        return begin(t, i);
    }
    if !space(at(t, i)) {
        let object = at(t, i) == Some('\u{1}');
        i = end(t, i);
        if object {
            return i;
        }
    }
    if space(at(t, i)) { end(t, i) } else { i }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_without_its_signs() {
        let t = "El gato, (la rata). ¿Què? l'aigua 3,14 e\u{301}l dogs' a\u{1}b";
        let word = |s: &str, k: usize| {
            let (a, b) = word_at(t, t.find(s).unwrap() + k);
            &t[a..b]
        };
        assert_eq!([word("gato", 0), word("gato", 2), word("gato", 4)], ["gato"; 3]);
        assert_eq!([word("rata", 0), word("rata", 4), word("rata", 5)], ["rata", "rata", ")."]);
        assert_eq!([word("Què", 0), word("l'ai", 1), word("3,14", 1), word("e\u{301}l", 1), word("dogs", 1)], ["Què", "l'aigua", "3,14", "e\u{301}l", "dogs"]);
        assert_eq!([word("\u{1}", 0), word("\u{1}", 1)], ["a", "b"]);
        assert_eq!((word_at("", 0), word_at("a", 9), word_at("ñ", 1), word_at("\u{1}", 0), word_at("a  b", 2)), ((0, 0), (0, 1), (0, 2), (0, 1), (1, 3)));
    }
    #[test]
    fn from_word_to_word() {
        let t = "El gato, (la rata).  Fin\u{1}y";
        let stops = |mut i: usize, d: i32| {
            let mut v = vec![];
            loop {
                let n = next_word(t, i, d);
                if n == i {
                    return v;
                }
                (i, _) = (n, v.push(n));
            }
        };
        let there = stops(0, 1);
        assert_eq!(there, [3, 7, 9, 10, 13, 17, 21, 24, 25, 26]);
        let mut back = stops(t.len(), -1);
        back.reverse();
        assert_eq!(back, [&[0], &there[..there.len() - 1]].concat());
    }
    /// Any text, however broken: always between two letters and always further.
    #[test]
    fn it_always_goes_on() {
        for t in ["\u{301}\u{301}a", "\u{200d}", "👨‍👩‍👧 👍🏽!", "'''", "a'\u{301}b", "\u{ad}\u{ad} x"] {
            for i in 0..=t.len() + 1 {
                let (a, b) = word_at(t, i);
                assert!(a < b && t.is_char_boundary(a) && t.is_char_boundary(b), "{t:?} {i}");
                let k = crate::text_edit::whole(t, i);
                assert!(next_word(t, i, 1) > k || k == t.len(), "{t:?} {i}");
                assert!(next_word(t, i, -1) < k || k == 0, "{t:?} {i}");
            }
        }
    }
}
