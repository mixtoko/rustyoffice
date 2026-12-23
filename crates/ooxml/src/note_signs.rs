//! The signs around the number of a note: `(1)`, `1.`… Word writes them in the text of each note,
//! next to the number, where there may be text of the note too; ODF says them once for all.
use std::collections::BTreeMap;

/// The most letters of a sign.
pub const MOST: usize = 10;

/// Whether it is a sign, and not text of the note: a little, without letters or digits.
pub fn is_sign(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= MOST && !s.chars().any(|c| c.is_alphanumeric() || c.is_control())
}
/// The signs of the notes, given what each one has before and after its number: those that more of
/// them have. One with text there does not say which they are.
pub fn common(notes: impl Iterator<Item = [String; 2]>) -> [String; 2] {
    let mut count: BTreeMap<[String; 2], usize> = BTreeMap::new();
    for v in notes.filter(|v| v.iter().all(|s| s.is_empty() || is_sign(s))) {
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
    let cut = |v: &[&str], s: &str, after: bool| without(&v.iter().map(|x| x.to_string()).collect::<Vec<_>>(), s, after).join("|");
    assert_eq!((cut(&["]", "- é"], "]-", true), cut(&["é [", "("], "[(", false), cut(&["é"], ")", true)), ("| é".into(), "é |".into(), "é".into()));
}
