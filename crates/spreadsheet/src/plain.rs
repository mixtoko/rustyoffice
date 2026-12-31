//! Formulas with nothing but numbers, texts, functions and references to their own sheet or to
//! another one, which is nearly all of them: their references are changed as they are read, without
//! cutting them in tokens.
use crate::functions::ref_a1;
use crate::parse::{col_a1, sheet_name, Corner};
use crate::{letters, Range, MAX_ROWS};

/// A reference, as it is found.
pub(crate) struct Found<'a> {
    pub text: &'a str,
    /// What the formula says before it, with its `!`.
    pub sheet: Option<&'a str>,
    pub a: Corner,
    pub b: Option<Corner>,
    /// `A:B`: the two corners are the first cell and the last one.
    pub columns: bool,
}
impl Found<'_> {
    pub fn range(&self) -> Range {
        self.b.map_or(Range::single(self.a.2, self.a.0), |b| crate::parse::bbox(&self.a, &b))
    }
    /// Whether it is of the sheet `name`. `own`: the formula is in it.
    pub fn of(&self, name: &str, own: bool) -> bool {
        self.sheet.map_or(own, |s| match s.strip_suffix('!') {
            Some(s) if s.is_ascii() && name.is_ascii() && !s.starts_with('\'') => s.eq_ignore_ascii_case(name),
            _ => sheet_name(s).to_lowercase() == name.to_lowercase(),
        })
    }
}

/// The formula with each reference as `each` writes it: a cell, some whole columns, or with `pairs`
/// also the two cells of a range. `None` if there is anything that needs a closer look.
pub(crate) fn rewrite(f: &str, pairs: bool, mut each: impl FnMut(&mut String, Found)) -> Option<String> {
    let b = f.as_bytes();
    let mut o = String::with_capacity(f.len() + 8);
    let at = |i: usize| b.get(i).copied().unwrap_or(0);
    let word = |i: usize| i + b[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'.')).count();
    // Up to where it has been copied.
    let (mut i, mut done) = (0, 0);
    let mut sheet = None;
    // Of the sheets that are named with others, `T1:T4!A1`, or next to something strange.
    let apart = |i: usize| i == 0 || !(b[i - 1].is_ascii_alphanumeric() || matches!(b[i - 1], b':' | b'.' | b'"' | b'!'));
    while i < b.len() {
        if sheet.is_some() && !matches!(b[i], b'A'..=b'Z' | b'a'..=b'z' | b'$') {
            return None;
        }
        match b[i] {
            b'\'' if apart(i) => {
                let mut end = i + 1;
                while at(end) != b'\'' || at(end + 1) == b'\'' {
                    if end >= b.len() || matches!(b[end], b':' | b'[') {
                        return None;
                    }
                    end += 1 + (b[end] == b'\'') as usize;
                }
                if at(end + 1) != b'!' {
                    return None;
                }
                sheet = Some(&f[i..end + 2]);
                i = end + 2;
            }
            b'"' => {
                // One written twice is two texts together.
                i += 2 + b[i + 1..].iter().position(|c| *c == b'"')?;
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'$' => {
                let end = word(i);
                if !(b.get(end).is_none_or(u8::is_ascii)) {
                    return None;
                }
                if at(end) == b'!' {
                    if sheet.is_some() || !apart(i) || f[i..end].contains('$') {
                        return None;
                    }
                    sheet = Some(&f[i..end + 1]);
                    i = end + 1;
                    continue;
                }
                let a = if at(end) == b'(' { None } else { ref_a1(&f[i..end]) };
                let Some(a) = a else {
                    if at(end) == b':' {
                        // `A:B`, but not `$1:3`.
                        let until = word(end + 1);
                        let (p, q) = (col_a1(&f[i..end])?, col_a1(&f[end + 1..until])?);
                        if at(until) == b'!' || b.get(until).is_some_and(|c| !c.is_ascii()) {
                            return None;
                        }
                        o.push_str(&f[done..i]);
                        each(&mut o, Found { text: &f[i..until], sheet: sheet.take(), a: (p.0, p.1, 0, true), b: Some((q.0, q.1, MAX_ROWS - 1, true)), columns: true });
                        (i, done) = (until, until);
                        continue;
                    }
                    // A name of that sheet.
                    if sheet.is_some() {
                        return None;
                    }
                    i = end;
                    continue;
                };
                let mut until = end;
                let mut z = None;
                if pairs && at(end) == b':' {
                    let k = word(end + 1);
                    if at(k) == b'!' {
                        return None;
                    }
                    // `A1:1B` are other tokens.
                    z = ref_a1(&f[end + 1..k]);
                    if z.is_some() {
                        until = k;
                    }
                }
                o.push_str(&f[done..i]);
                each(&mut o, Found { text: &f[i..until], sheet: sheet.take(), a, b: z, columns: false });
                (i, done) = (until, until);
            }
            b'0'..=b'9' | b'.' => {
                while at(i).is_ascii_digit() || at(i) == b'.' {
                    i += 1;
                }
                let sign = matches!(at(i + 1), b'+' | b'-') as usize;
                if matches!(at(i), b'E' | b'e') && at(i + 1 + sign).is_ascii_digit() {
                    i += 1 + sign;
                    while at(i).is_ascii_digit() {
                        i += 1;
                    }
                }
                if at(i) == b':' {
                    return None;
                }
            }
            b'\'' | b'!' | b'[' | b']' | b'#' | b'\\' | 0x80.. => return None,
            _ => i += 1,
        }
    }
    if sheet.is_some() {
        return None;
    }
    o.push_str(&f[done..]);
    Some(o)
}

/// A formula written in a cell, to tell its copies in others: those that say the same with their
/// references moved with them. Most formulas of a big sheet are copies of the one above.
pub(crate) struct Original {
    pub at: (u32, u32),
    text: String,
    /// What there is before each reference, and the reference.
    marks: Vec<(std::ops::Range<usize>, Mark)>,
    /// Where what follows the last one starts.
    rest: usize,
}
enum Mark {
    Cell(Corner),
    Columns(Corner, Corner),
}
/// The letters, digits and signs that go together from there on.
fn word_end(b: &[u8], i: usize) -> usize {
    const ONE: [bool; 256] = {
        let (mut t, mut i) = ([false; 256], 0);
        while i < 256 {
            let c = i as u8;
            t[i] = c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'.');
            i += 1;
        }
        t
    };
    i + b[i..].iter().take_while(|c| ONE[**c as usize]).count()
}
impl Original {
    /// `None` if there is anything in it that needs a closer look.
    pub fn new(at: (u32, u32), text: &str) -> Option<Original> {
        let (mut marks, mut done) = (vec![], 0);
        let start = text.as_ptr() as usize;
        rewrite(text, false, |_, x| {
            let from = x.text.as_ptr() as usize - start;
            let mark = match x.b {
                Some(b) => Mark::Columns(x.a, b),
                None => Mark::Cell(x.a),
            };
            marks.push((done..from, mark));
            done = from + x.text.len();
        })?;
        Some(Original { at, text: text.to_string(), marks, rest: done })
    }
    /// Whether `f`, in that cell, is a copy of it.
    pub fn is_copy(&self, (row, col): (u32, u32), f: &str) -> bool {
        let (o, b) = (self.text.as_bytes(), f.as_bytes());
        let same = |x: u32, y: u32, fixed: bool, dx: u32, dy: u32| if fixed { x == y } else { x as i64 - dx as i64 == y as i64 - dy as i64 };
        let mut i = 0;
        for (before, mark) in &self.marks {
            let before = &o[before.clone()];
            if !b[i..].starts_with(before) {
                return false;
            }
            i += before.len();
            let end = word_end(b, i);
            let Some(word) = f.get(i..end) else { return false };
            let equal = match mark {
                Mark::Cell(a) => ref_a1(word).is_some_and(|x| (x.1, x.3) == (a.1, a.3) && same(a.2, x.2, a.3, self.at.0, row) && same(a.0, x.0, a.1, self.at.1, col)),
                Mark::Columns(p, q) => {
                    if b.get(end) != Some(&b':') {
                        return false;
                    }
                    let from = end + 1;
                    i = from;
                    let column = |t: Option<&str>, a: &Corner| t.and_then(col_a1).is_some_and(|x| x.1 == a.1 && same(a.0, x.0, a.1, self.at.1, col));
                    column(Some(word), p) && column(f.get(from..word_end(b, from)), q)
                }
            };
            if !equal {
                return false;
            }
            i = word_end(b, i);
        }
        b[i..] == o[self.rest..]
    }
}

/// Writes a reference to a cell with the marks of another.
pub(crate) fn push_ref(o: &mut String, like: &Corner, f: u32, c: u32) {
    if like.1 {
        o.push('$');
    }
    push_column(o, c);
    if like.3 {
        o.push('$');
    }
    push_number(o, f + 1);
}
/// The same for whole columns.
pub(crate) fn push_columns(o: &mut String, a: &Corner, b: &Corner, p: u32, q: u32) {
    o.push_str(if a.1 { "$" } else { "" });
    push_column(o, p);
    o.push_str(if b.1 { ":$" } else { ":" });
    push_column(o, q);
}
/// The name of a cell, as A1.
pub(crate) fn push_cell(o: &mut String, f: u32, c: u32) {
    push_column(o, c);
    push_number(o, f + 1);
}
fn push_column(o: &mut String, c: u32) {
    if c < 26 {
        o.push((b'A' + c as u8) as char);
    } else {
        o.push_str(&letters(c));
    }
}
fn push_number(o: &mut String, mut n: u32) {
    let mut b = [0u8; 10];
    let mut i = b.len();
    loop {
        i -= 1;
        b[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    o.push_str(std::str::from_utf8(&b[i..]).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use crate::edit::Axis2;
    use crate::functions::{shift, shift_tokens};
    use crate::structure::{fix, fix_tokens, Op};

    /// A formula is a copy of another one if copying that one gives it, and only then.
    #[test]
    fn copies_of_a_formula() {
        const P: [&str; 30] = [
            "Otra!", "'Hoja 1'!", "$A:$C", "B:F", "$C:D", "A1", "$B$7", "C$12", "$D3", "AB20", "a5", ":", ",", "+", "(", ")", "SUM(", "LOG10(", "1", "2.5", "1E5", "\"A1\"", "\"a\"\"b\"", " ", "Tasa", "$2:4", "#REF!", "A1048577", "<=", "A20:B21",
        ];
        let mut n = 7u64;
        let mut rnd = move |k: usize| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 33) as usize % k
        };
        let (mut yes, mut no) = (0, 0);
        for _ in 0..60_000 {
            let f: String = (0..=rnd(6)).map(|_| P[rnd(P.len())]).collect();
            let Some(o) = super::Original::new((30, 5), &f) else { continue };
            assert!(o.is_copy((30, 5), &f), "{f}");
            let to = (rnd(60) as u32, rnd(12) as u32);
            let by = (to.0 as i64 - 30, to.1 as i64 - 5);
            // What it is there, or at the cell beside, or with something changed.
            let g = match rnd(4) {
                0 => shift_tokens(&f, by.0, by.1 + 1),
                1 => format!("{}1", shift_tokens(&f, by.0, by.1)),
                _ => shift_tokens(&f, by.0, by.1),
            };
            let copy = o.is_copy(to, &g);
            if copy {
                assert_eq!(g.to_uppercase(), shift_tokens(&f, by.0, by.1).to_uppercase(), "{f}");
                yes += 1;
            } else {
                // One with nothing out of the sheet is always found, but for the strange ones.
                no += 1;
            }
        }
        assert!(yes > 5_000 && no > 3_000, "{yes} {no}");
        let o = super::Original::new((1, 6), "G1+F2*$A$1+SUM(Otra!B2:C9)&\"a\"").unwrap();
        assert!(o.is_copy((2, 6), "G2+F3*$A$1+SUM(Otra!B3:C10)&\"a\"") && o.is_copy((1, 7), "H1+G2*$A$1+SUM(Otra!C2:D9)&\"a\""));
        for f in ["G2+F3*$A$1+SUM(Otra!B3:C9)&\"a\"", "G2+F3*$A$1+SUM(Otra!B3:C10)&\"b\"", "G2+F3*$A$1+SUM(Otra!B3:C10)", "G2+F3*A$1+SUM(Otra!B3:C10)&\"a\"", "G2+F3*$A$1+SUM(Otra!B3:C10)&\"a\"&1", ""] {
            assert!(!o.is_copy((2, 6), f), "{f}");
        }
    }

    /// Pieces put together in any order give what cutting them in tokens gives.
    #[test]
    fn as_with_tokens() {
        const P: [&str; 52] = [
            "Otra!", "'Hoja 1'!", "HOJA!", "Hoja!", "$A:$C", "B:F", "A1", "$B$7", "C$12", "$D3", "XFD1048576", "AB20", "a5", ":", ":", ",", "+", "(", ")", "SUM(", "LOG10(", "LOG10", "1", "2.5", "1E5", "1E+3", ".5", ".", "\"A1\"", "\"a\"\"b\"", "\"", " ", "_x", "Tasa", "A:B", "$2:4", "Otra!", "'Hoja 1'!", "'a''b'!", "'x:y'!", "#REF!",
            "#N/A", "{1,2;3}", "Tabla1[Uno]", "[1]Hoja!A2", "é", "A1048577", "<=", "%", "A1#", "\\", "T1:T4!",
        ];
        let mut n = 11u64;
        let mut rnd = move |k: usize| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 33) as usize % k
        };
        let mut quick = 0;
        for turn in 0..60_000 {
            let few = if turn % 2 == 0 { 32 } else { P.len() };
            let f: String = (0..1 + rnd(7)).map(|_| P[rnd(few)]).collect();
            let (en, k) = (rnd(12) as u32, rnd(9) as i64 - 4);
            let op = match rnd(5) {
                0 => Op::Rows(vec![1, 3, 3, en + 4]),
                1 => Op::Gone(vec![1, en + 2, en + 5]),
                2 => Op::Move { de: crate::Range { f0: 0, c0: 0, f1: en, c1: 3 }, df: 5, dc: 1, areas: false },
                3 => Op::Rename("Otro".into()),
                x => Op::Shift { axis: if x + rnd(2) == 4 { Axis2::Rows } else { Axis2::Columns }, en, n: if k == 0 { 1 } else { k } },
            };
            let name = ["Hoja 1", "Hoja"][rnd(2)];
            for own in [true, false] {
                assert_eq!(fix(&f, own, name, &op), fix_tokens(&f, own, name, &op), "{f} {op:?} {own}");
            }
            let (df, dc) = (rnd(9) as i64 - 4, rnd(5) as i64 - 2);
            assert_eq!(shift(&f, df, dc), shift_tokens(&f, df, dc), "{f} {df} {dc}");
            quick += super::rewrite(&f, true, |_, _| {}).is_some() as u32;
        }
        assert!(quick > 20_000, "{quick}");
    }
}
