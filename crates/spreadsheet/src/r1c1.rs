//! References as `R1C1` instead of `A1`: `R3C2` is `$B$3`, and `R[-1]C` the cell above. Only the way
//! they are shown and typed, if it is chosen: files, and everything else in the engine, have `A1`.
//! What goes through here is the formula as the locale writes it.
use crate::functions::{let_params, ref_a1, tokens, Token};
use crate::parse::{read_ref, Corner};
use crate::{letters, Range, MAX_COLS, MAX_ROWS};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ON: AtomicBool = AtomicBool::new(false);
thread_local! {
    static HERE: Cell<Option<bool>> = const { Cell::new(None) };
}
/// Whether references are shown and typed so.
pub fn on() -> bool {
    HERE.with(Cell::get).unwrap_or_else(|| ON.load(Relaxed))
}
/// For the whole process: what the app decides at start and on Preferences.
pub fn set(on: bool) {
    ON.store(on, Relaxed);
}
/// Only for this thread (tests run in parallel); `None` follows the process again.
pub fn set_for_thread(on: Option<bool>) {
    HERE.with(|h| h.set(on));
}

/// One half of a reference. `at` is the row or the column of the formula.
fn half(o: &mut String, axis: char, x: u32, fixed: bool, at: u32) {
    use std::fmt::Write;
    o.push(axis);
    let _ = match (fixed, x as i64 - at as i64) {
        (true, _) => write!(o, "{}", x + 1),
        (_, 0) => Ok(()),
        (_, d) => write!(o, "[{d}]"),
    };
}
/// The formula with its references as `R1C1`, seen from the cell `at` (row, column).
pub fn from_a1(t: &str, at: (u32, u32)) -> String {
    let v = tokens(t);
    let mut o = String::with_capacity(t.len() + 16);
    let mut i = 0;
    while i < v.len() {
        // In `T1:T4!A1` only the last is a cell.
        if let Some((_, _, n)) = crate::sheet_span::span(&v, i) {
            v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
            i += n;
            continue;
        }
        let called = |k: usize| v.get(k) == Some(&Token::Op("("));
        let own = ref_a1(v[i].text());
        let read = match read_ref(&v, i) {
            // `A1:INDEX(…)`, and one whose name looks like a cell.
            Some((.., 3)) if called(i + 3) => own.map(|a| (a, a, 1)),
            r => r,
        };
        let Some((a, b, n)) = read.filter(|r| matches!(v[i], Token::Ident(_) | Token::Num(_)) && !(r.2 == 1 && called(i + 1))) else {
            o.push_str(v[i].text());
            i += 1;
            continue;
        };
        i += n;
        let cell = |o: &mut String, a: Corner| {
            half(o, 'R', a.2, a.3, at.0);
            half(o, 'C', a.0, a.1, at.1);
        };
        if own.is_some() {
            cell(&mut o, a);
            if n == 3 {
                o.push(':');
                cell(&mut o, b);
            }
            continue;
        }
        // Whole columns or rows; a lone one is written once.
        let columns = v[i - n].text().trim_start_matches('$').starts_with(|c: char| c.is_ascii_alphabetic());
        let one = |a: Corner| {
            let mut o = String::new();
            if columns { half(&mut o, 'C', a.0, a.1, at.1) } else { half(&mut o, 'R', a.2, a.3, at.0) }
            o
        };
        let (a, b) = (one(a), one(b));
        o.push_str(&a);
        if a != b {
            o.push(':');
            o.push_str(&b);
        }
    }
    o
}

/// `R[-1]C2`: its row and its column, each fixed or not, as they are written.
type Read = (Option<(i64, bool)>, Option<(i64, bool)>);
fn read(t: &str) -> Option<Read> {
    // Most words are not.
    if !t.starts_with(['R', 'r', 'C', 'c']) {
        return None;
    }
    let mut rest = t;
    let mut axis = |c: char| -> Option<Option<(i64, bool)>> {
        let Some(r) = rest.strip_prefix(c).or_else(|| rest.strip_prefix(c.to_ascii_lowercase())) else { return Some(None) };
        let (n, after) = match r.strip_prefix('[') {
            Some(r) => {
                let (n, after) = r.split_once(']')?;
                let digits = n.strip_prefix(['-', '+']).unwrap_or(n);
                if digits.is_empty() || digits.len() > 7 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                ((n.parse().ok()?, false), after)
            }
            None => {
                let end = r.bytes().take_while(u8::is_ascii_digit).count();
                match &r[..end] {
                    "" => ((0, false), r),
                    n if n.len() <= 7 => ((n.parse::<i64>().ok()? - 1, true), &r[end..]),
                    _ => return None,
                }
            }
        };
        rest = after;
        Some(Some(n))
    };
    let r = (axis('R')?, axis('C')?);
    rest.is_empty().then_some(r)
}
/// The formula with its references as `A1`, where it is in the cell `at` (row, column). Those that
/// already are so stay.
pub fn to_a1(t: &str, at: (u32, u32)) -> String {
    let v = tokens(t);
    // `LET(r;…)`: what it names is not the row.
    let params = let_params(&v).0;
    let mut o = String::with_capacity(t.len() + 16);
    let place = |(n, fixed): (i64, bool), at: u32, max: u32| {
        let x = if fixed { n } else { at as i64 + n };
        (0..max as i64).contains(&x).then_some((x as u32, if fixed { "$" } else { "" }))
    };
    let column = |c: (i64, bool)| place(c, at.1, MAX_COLS).map(|(c, d)| format!("{d}{}", letters(c)));
    let row = |r: (i64, bool)| place(r, at.0, MAX_ROWS).map(|(r, d)| format!("{d}{}", r + 1));
    let reference = |i: usize| match v.get(i) {
        Some(Token::Ident(t)) if v.get(i + 1) != Some(&Token::Op("(")) => read(t).filter(|_| !params.contains(&t.to_uppercase())),
        _ => None,
    };
    let mut i = 0;
    while i < v.len() {
        if let Some((_, _, n)) = crate::sheet_span::span(&v, i) {
            v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
            i += n;
            continue;
        }
        let two = || reference(i + 2).filter(|_| v.get(i + 1) == Some(&Token::Op(":")));
        let (text, n) = match reference(i) {
            Some((Some(r), Some(c))) => (row(r).zip(column(c)).map(|(r, c)| {
                // `$B$3`: the column goes first.
                c + &r
            }), 1),
            Some((Some(a), None)) => match two() {
                Some((Some(b), None)) => (row(a).zip(row(b)).map(|(a, b)| format!("{a}:{b}")), 3),
                _ => (row(a).map(|a| format!("{a}:{a}")), 1),
            },
            Some((None, Some(a))) => match two() {
                Some((None, Some(b))) => (column(a).zip(column(b)).map(|(a, b)| format!("{a}:{b}")), 3),
                _ => (column(a).map(|a| format!("{a}:{a}")), 1),
            },
            _ => (Some(v[i].text().to_string()), 1),
        };
        o.push_str(text.as_deref().unwrap_or("#REF!"));
        i += n;
    }
    o
}

fn is_formula(t: &str) -> bool {
    let t = t.trim_start();
    t.starts_with('=') || t.starts_with("{=")
}
/// A formula as it is shown: as it was, unless `R1C1` is chosen and it is one.
pub fn shown(t: String, at: (u32, u32)) -> String {
    if on() && is_formula(&t) { from_a1(&t, at) } else { t }
}
/// What was typed in the cell `at`, with its references as `A1`.
pub fn typed(t: &str, at: (u32, u32)) -> String {
    if on() && is_formula(t) { to_a1(t, at) } else { t.into() }
}
/// Some cells that were typed on their own, as `A1`.
pub fn reference(t: &str, at: (u32, u32)) -> String {
    if on() { to_a1(t, at) } else { t.into() }
}
/// The name of some cells as it is typed in a dialog: `A1`, or `R1C1` if it is chosen.
pub fn cells(r: Range) -> String {
    if on() { name(r) } else { r.a1() }
}
/// Whole rows, from 0: `1:2`, or `R1:R2`.
pub fn rows(a: u32, b: u32) -> String {
    if on() { format!("R{}:R{}", a + 1, b + 1) } else { format!("{}:{}", a + 1, b + 1) }
}
/// Whole columns, from 0: `A:B`, or `C1:C2`.
pub fn columns(a: u32, b: u32) -> String {
    if on() { format!("C{}:C{}", a + 1, b + 1) } else { format!("{}:{}", letters(a), letters(b)) }
}
/// A reference with the names of its sheet and its cells, as it is shown in a dialog.
pub fn shown_reference(t: &str) -> String {
    if on() { from_a1(t, (0, 0)) } else { t.into() }
}
/// The name of a column in its heading.
pub fn column(c: u32) -> String {
    if on() { (c + 1).to_string() } else { letters(c) }
}
/// The name of some cells: `B3`, `B3:C5`, `B:C` or `3:5`.
pub fn name(r: Range) -> String {
    let (columns, rows) = (r.f0 == 0 && r.f1 == MAX_ROWS - 1, r.c0 == 0 && r.c1 == MAX_COLS - 1);
    if !on() {
        return match (columns, rows) {
            (true, false) => format!("{}:{}", letters(r.c0), letters(r.c1)),
            (false, true) => format!("{}:{}", r.f0 + 1, r.f1 + 1),
            _ => r.a1(),
        };
    }
    let one = |f: u32, c: u32| match (columns, rows) {
        (true, false) => format!("C{}", c + 1),
        (false, true) => format!("R{}", f + 1),
        _ => format!("R{}C{}", f + 1, c + 1),
    };
    let (a, b) = (one(r.f0, r.c0), one(r.f1, r.c1));
    if a == b { a } else { format!("{a}:{b}") }
}

/// F4: the references that `sel` touches go through `R[1]C[1]`, `R1C1`, `R1C[1]` and `R[1]C1`, in the
/// order those of `A1` do. Returns the text and where what changed is.
pub fn cycle(t: &str, sel: (usize, usize), at: (u32, u32)) -> Option<(String, usize, usize)> {
    let v = tokens(t);
    let params = let_params(&v).0;
    let (mut o, mut from, mut state, mut ends) = (String::with_capacity(t.len() + 8), 0, None, None);
    for (i, x) in v.iter().enumerate() {
        let s = x.text();
        let to = from + s.len();
        let touched = from <= sel.1 && to >= sel.0 && (sel.0 == sel.1 || from < sel.1 && to > sel.0);
        let r = match x {
            Token::Ident(_) if touched && v.get(i + 1) != Some(&Token::Op("(")) && !params.contains(&s.to_uppercase()) => read(s),
            _ => None,
        };
        from = to;
        let Some((r, c)) = r else {
            o.push_str(s);
            continue;
        };
        let fixed = |x: Option<(i64, bool)>| x.is_some_and(|x| x.1);
        // Whether the row and the column are fixed.
        let (fr, fc) = *state.get_or_insert(match (r.is_some() && c.is_some(), fixed(r), fixed(c)) {
            (false, r, c) => (!(r || c), !(r || c)),
            (_, false, false) => (true, true),
            (_, true, true) => (true, false),
            (_, true, false) => (false, true),
            (_, false, true) => (false, false),
        });
        let begin = o.len();
        for (axis, x, fix, at) in [('R', r, fr, at.0), ('C', c, fc, at.1)] {
            let Some((n, was)) = x else { continue };
            let k = if was { n } else { at as i64 + n };
            half(&mut o, axis, u32::try_from(k).ok()?, fix, at);
        }
        ends = Some((ends.map_or(begin, |e: (usize, usize)| e.0), o.len()));
    }
    ends.map(|(a, b)| (o, a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let at = (4, 2);
        for (a, r) in [
            ("=C5", "=RC"),
            ("=$B$3", "=R3C2"),
            ("=SUMA(A1:B$2;$C4)*2", "=SUMA(R[-4]C[-2]:R2C[-1];R[-1]C3)*2"),
            ("=SUMA(C:C)+SUMA($A:B)", "=SUMA(C)+SUMA(C1:C[-1])"),
            ("=SUMA(5:5)+SUMA($1:7)", "=SUMA(R)+SUMA(R1:R[2])"),
            ("='Hoja 1'!D6&\"A1\"", "='Hoja 1'!R[1]C[1]&\"A1\""),
            ("=SUMA(Ene:Dic!A1)", "=SUMA(Ene:Dic!R[-4]C[-2])"),
            ("=LOG10(A1)+D5#", "=LOG10(R[-4]C[-2])+RC[1]#"),
            ("=A1:INDICE(B2:B9;2)", "=R[-4]C[-2]:INDICE(R[-3]C[-1]:R[4]C[-1];2)"),
            ("=LET(r;2;r*A1)", "=LET(r;2;r*R[-4]C[-2])"),
            ("=Tabla1[[#Todo];[C1]]", "=Tabla1[[#Todo];[C1]]"),
            ("={1,5;2}*XFD1048576", "={1,5;2}*R[1048571]C[16381]"),
            ("{=A1*1,5}", "{=R[-4]C[-2]*1,5}"),
        ] {
            assert_eq!(from_a1(a, at), r);
            assert_eq!(to_a1(r, at), a);
        }
    }
    #[test]
    fn typed_as_it_comes() {
        let at = (4, 2);
        // In small letters, with a sign, and those of A1.
        assert_eq!(to_a1("=r[+1]c1+B7", at), "=$A6+B7");
        // Out of the sheet, and what only looks like one.
        assert_eq!(to_a1("=R[-9]C+C[16382]", at), "=#REF!+#REF!");
        assert_eq!(to_a1("=R0C1+R1048577C1", at), "=#REF!+#REF!");
        for t in ["=Rojo", "=R1C1x", "=R[x]C", "=R[]C", "=C[Coste]", "=R(1)", "=R[1.5]C", "=R[", "=R99999999C1", "="] {
            assert_eq!(to_a1(t, at), t);
        }
    }
    #[test]
    fn off_as_it_was() {
        assert_eq!((shown("=A1".into(), (0, 0)), typed("=R1C1", (0, 0)), column(27)), ("=A1".into(), "=R1C1".into(), "AB".into()));
        let names = |v: [&str; 4]| v.map(|t| name(crate::names::range_of_ref(&crate::Workbook::default(), t, 0).map(|r| r.1).unwrap_or(Range::single(9, 9))));
        let all = ["B3", "B3:C5", "B:C", "3:3"];
        assert_eq!(names(all), all);
        set_for_thread(Some(true));
        assert_eq!(names(all), ["R3C2", "R3C2:R5C3", "C2:C3", "R3"]);
        assert_eq!((shown("=A1".into(), (0, 0)), shown("A1".into(), (0, 0)), typed("{R1C1}", (0, 0)), column(27)), ("=RC".into(), "A1".into(), "{R1C1}".into(), "28".into()));
        set_for_thread(None);
    }
    #[test]
    fn f4_goes_round() {
        let mut t = "=R[1]C[-1]*2".to_string();
        for want in ["=R6C2*2", "=R6C[-1]*2", "=R[1]C2*2", "=R[1]C[-1]*2"] {
            t = cycle(&t, (4, 4), (4, 2)).unwrap().0;
            assert_eq!(t, want);
        }
        assert_eq!(cycle("=SUMA(RC:R[1]C)", (6, 14), (4, 2)).unwrap(), ("=SUMA(R5C3:R6C3)".into(), 6, 15));
        assert_eq!(cycle("=SUMA(C[1])", (7, 7), (4, 2)).unwrap().0, "=SUMA(C4)");
        assert_eq!(cycle("=2*x", (3, 3), (4, 2)), None);
    }
    #[test]
    fn at_random() {
        const P: [&str; 24] = ["R", "C", "[", "]", "-1", "1", "A1", "$B$2", ":", "!", "'", "\"", "(", ")", ";", "{", "}", "#", "ñ", "Hoja1!", ",", "R1C1", "LET(", " "];
        let mut n = 7u32;
        for _ in 0..40_000 {
            let t: String = (0..9).map(|_| {
                n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                P[(n >> 16) as usize % P.len()]
            }).collect();
            let _ = (from_a1(&t, (3, 3)), to_a1(&t, (0, 0)), cycle(&t, (0, t.len() / 2), (1, 1)));
        }
    }
}
