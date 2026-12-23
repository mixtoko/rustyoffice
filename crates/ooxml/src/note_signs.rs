//! The signs around the number of a note: `(1)`, `1.`… Word writes them in the text of each note,
//! next to the number, where there may be text of the note too; ODF says them once for all.
//! They may be words, as in `Note 1:`: then they are told from the text because every note has them.
use std::collections::BTreeMap;

/// The most letters of a sign, and of one with words.
pub const MOST: usize = 10;
pub const MOST_WORDS: usize = 30;

/// Whether it is a sign, and not text of the note: a little, without letters or digits.
pub fn is_sign(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= MOST && !s.chars().any(|c| c.is_alphanumeric() || c.is_control())
}
/// Whether it may go before the number (`after` false) or after it, words and all.
pub fn can_be(s: &str, after: bool) -> bool {
    let beside = if after { s.chars().next() } else { s.chars().last() };
    s.chars().count() <= MOST_WORDS && !s.chars().any(char::is_control) && !beside.is_some_and(char::is_numeric)
}
/// Whether what each of these notes has around its number are words for all of them.
fn are_words([before, after]: &[String; 2], notes: usize) -> bool {
    let words = |s: &str| s.chars().any(char::is_alphanumeric);
    // With only one note, what goes after its number is its text, if it is not like `1st`.
    let short = !after.starts_with(char::is_whitespace) && after.chars().filter(|c| c.is_alphanumeric()).count() <= 2;
    (words(before) || words(after)) && can_be(before, false) && can_be(after, true) && (notes > 1 || !words(after) || short)
}
/// The signs of the notes, given what each one has before and after its number: those that more of
/// them have. One with text there does not say which they are.
pub fn common(notes: impl Iterator<Item = [String; 2]>) -> [String; 2] {
    let notes: Vec<[String; 2]> = notes.collect();
    if let Some(v) = notes.first().filter(|v| notes.iter().all(|x| x == *v) && are_words(v, notes.len())) {
        return v.clone().map(|s| if s.trim().is_empty() { String::new() } else { s });
    }
    let mut count: BTreeMap<[String; 2], usize> = BTreeMap::new();
    for v in notes.into_iter().filter(|v| v.iter().all(|s| s.is_empty() || is_sign(s))) {
        *count.entry(v).or_default() += 1;
    }
    count.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0))).map(|x| x.0).unwrap_or_default()
}
/// The texts next to the number, without the sign that is next to it; what is not the sign stays.
/// They go in order: those before the number (`after` false) or after it.
pub fn without(texts: &[String], sign: &str, after: bool) -> Vec<String> {
    let whole = texts.concat();
    let mut v = texts.to_vec();
    if sign.is_empty() || !(if after { whole.starts_with(sign) } else { whole.ends_with(sign) }) {
        return v;
    }
    let mut left = sign.len();
    for k in 0..v.len() {
        let k = if after { k } else { v.len() - 1 - k };
        let n = left.min(v[k].len());
        v[k] = if after { v[k].split_off(n) } else { v[k][..v[k].len() - n].to_string() };
        left -= n;
    }
    v
}

#[test]
fn only_signs_are_signs() {
    assert!([")", ".", " ]", "*", "†", "+&"].iter().all(|s| is_sign(s)));
    assert!(!["", " ", " Ibíd.", "2", "Nota ", "-----------", "\n)"].iter().any(|s| is_sign(s)));
    let of = |v: &[[&str; 2]]| common(v.iter().map(|x| x.map(String::from))).join("|");
    assert_eq!(of(&[["", ")"], ["", " Ibíd."], ["", " "]]), "|)");
    assert_eq!(of(&[["", "*"], ["", ""], ["", ""]]), "|");
    // Words, if all of them have the same.
    assert_eq!(of(&[["Nota ", ":"]]), "Nota |:");
    assert_eq!(of(&[["Nota ", " "], ["Nota ", " "]]), "Nota |");
    assert_eq!(of(&[["Nota ", ":"], ["", ":"]]), "|:");
    assert_eq!(of(&[["", "º"]]), "|º");
    assert_eq!(of(&[["", " del autor"], ["", " del autor"]]), "| del autor");
    for v in [["", " Ibíd."], ["", "Texto"], ["2", ""], ["", "3º"]] {
        assert_eq!(of(&[v]), "|", "{v:?}");
    }
    let cut = |v: &[&str], s: &str, after: bool| without(&v.iter().map(|x| x.to_string()).collect::<Vec<_>>(), s, after).join("|");
    assert_eq!((cut(&["]", "- é"], "]-", true), cut(&["é [", "("], "[(", false), cut(&["é"], ")", true)), ("| é".into(), "é |".into(), "é".into()));
}
