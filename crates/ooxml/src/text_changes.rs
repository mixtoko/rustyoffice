//! What changes from a text to another one, word by word: for what is not touched to keep its format.
use std::ops::Range;

/// Most pairs of words compared; past them, all that is between the ends that match has changed.
const MOST: usize = 1 << 20;

/// The words of a text, each other sign on its own, and where they are.
fn words(s: &str) -> Vec<Range<usize>> {
    let mut v: Vec<Range<usize>> = vec![];
    let mut inside = false;
    for (i, c) in s.char_indices() {
        let letter = c.is_alphanumeric();
        match v.last_mut() {
            Some(w) if inside && letter => w.end = i + c.len_utf8(),
            _ => v.push(i..i + c.len_utf8()),
        }
        inside = letter;
    }
    v
}
/// How many bytes two texts start with that are the same, in whole letters.
fn start(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).map(|x| x.0.len_utf8()).sum()
}
fn end(a: &str, b: &str) -> usize {
    a.chars().rev().zip(b.chars().rev()).take_while(|(x, y)| x == y).map(|x| x.0.len_utf8()).sum()
}

/// The stretches of `old` that are others in `new`, in order and with what they are there.
pub fn changes(old: &str, new: &str) -> Vec<(Range<usize>, Range<usize>)> {
    let (x, y) = (words(old), words(new));
    let same = |i: usize, j: usize| old[x[i].clone()] == new[y[j].clone()];
    let a = (0..x.len().min(y.len())).take_while(|i| same(*i, *i)).count();
    let z = (0..x.len().min(y.len()) - a).take_while(|i| same(x.len() - 1 - i, y.len() - 1 - i)).count();
    let (n, m) = (x.len() - a - z, y.len() - a - z);
    // Pairs of words that go on being the same, in order, with the two ends of the texts.
    let mut pairs: Vec<(usize, usize)> = (0..a).map(|i| (i, i)).collect();
    if n.saturating_mul(m) <= MOST {
        // How many match from each pair on.
        let mut t = vec![0u16; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * (m + 1) + j] = if same(a + i, a + j) { t[(i + 1) * (m + 1) + j + 1].saturating_add(1) } else { t[(i + 1) * (m + 1) + j].max(t[i * (m + 1) + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if same(a + i, a + j) {
                pairs.push((a + i, a + j));
                (i, j) = (i + 1, j + 1);
            } else if t[(i + 1) * (m + 1) + j] >= t[i * (m + 1) + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..z).rev().map(|k| (x.len() - 1 - k, y.len() - 1 - k)));
    let mut out: Vec<(Range<usize>, Range<usize>)> = vec![];
    let (mut p, mut q) = (0, 0);
    for (u, w) in pairs.into_iter().map(|(i, j)| (x[i].clone(), y[j].clone())).chain([(old.len()..old.len(), new.len()..new.len())]) {
        if p < u.start || q < w.start {
            // Of a word, only its letters that change.
            let (s, t) = (&old[p..u.start], &new[q..w.start]);
            let k = start(s, t);
            let e = end(&s[k..], &t[k..]);
            let (mut c, mut d) = (p + k..u.start - e, q + k..w.start - e);
            // A new line goes on with what is before it.
            if c.is_empty() && new[d.clone()].ends_with('\n') && old[..c.start].ends_with('\n') && new[..d.start].ends_with('\n') {
                (c, d) = (c.start - 1..c.end - 1, d.start - 1..d.end - 1);
            }
            out.push((c, d));
        }
        (p, q) = (u.end, w.end);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(old: &str, new: &str) -> Vec<(String, String)> {
        let v = changes(old, new);
        let mut t = old.to_string();
        for (a, b) in v.iter().rev() {
            t.replace_range(a.clone(), &new[b.clone()]);
        }
        assert_eq!(t, new, "{old:?} {v:?}");
        v.into_iter().map(|(a, b)| (old[a].to_string(), new[b].to_string())).collect()
    }
    fn is(old: &str, new: &str, v: &[(&str, &str)]) {
        assert_eq!(put(old, new), v.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect::<Vec<_>>());
    }

    #[test]
    fn only_what_changes() {
        is("one two three", "one two three", &[]);
        is("one two three", "1 two 3", &[("one", "1"), ("three", "3")]);
        is("one two", "one twos", &[("", "s")]);
        is("año", "años y más", &[("", "s y más")]);
        is("a\nb", "a\nnew\nb", &[("", "\nnew")]);
        is("a\nnew\nb", "a\nb", &[("new\n", "")]);
        is("", "x", &[("", "x")]);
        is("x\ny", "", &[("x\ny", "")]);
        assert_eq!(changes("a\nb", "a\nnew\nb")[0].0, 1..1);
    }
    #[test]
    fn any_two_texts() {
        let v = ["", "\n", "\n\n", "é", "è", "aé b", "aè b\n", "a\n\nb", "uno dos tres", "tres dos uno", "dos\nuno\n", "😀 a😁", "😁a 😀"];
        for a in v {
            for b in v {
                put(a, b);
            }
        }
        // Too long to look at every pair.
        put(&"a b ".repeat(3000), &format!("x{}y", "b a ".repeat(3000)));
    }
}
