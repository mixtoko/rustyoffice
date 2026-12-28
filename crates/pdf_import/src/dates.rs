//! Fields of a form that take a date: how it is written, known by the script that nearly all the
//! programs that make forms put in them (`AFDate_FormatEx`). It is not run: only its picture is read.
use ooxml::light_sort::LightSort as _;

/// English, as those scripts have them.
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// Longest picture.
const MAX: usize = 40;

/// The pieces of a picture: a letter and how many, or what goes between.
fn pieces(picture: &str) -> Option<Vec<(char, usize)>> {
    let (mut v, mut parts) = (vec![], [0; 3]);
    let mut rest = picture;
    if rest.len() > MAX {
        return None;
    }
    while let Some(c) = rest.chars().next() {
        let n = rest.chars().take_while(|x| *x == c).count();
        match (c, n) {
            ('d', 1 | 2) => parts[0] += 1,
            ('m', 1..=4) => parts[1] += 1,
            ('y', 2 | 4) => parts[2] += 1,
            (' ' | '/' | '-' | '.' | ',', _) => {}
            _ => return None,
        }
        v.push((c, n));
        rest = &rest[n * c.len_utf8()..];
    }
    (parts == [1; 3]).then_some(v)
}

/// The picture of the date a script asks for or writes, if that is all that it does and it is one
/// that is known here.
pub(crate) fn picture(script: &str) -> Option<String> {
    let s = script.trim().trim_end_matches(';').trim_end();
    let s = s.strip_prefix("AFDate_FormatEx").or_else(|| s.strip_prefix("AFDate_KeystrokeEx"))?;
    let s = s.trim().strip_prefix('(')?.strip_suffix(')')?.trim();
    let q = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let s = s.strip_prefix(q)?.strip_suffix(q)?;
    pieces(s).map(|_| s.to_string())
}

fn days(year: i64, month: usize) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A date typed by somebody, written as `picture` says. The numbers go in its order, with whatever
/// between them, or as `2026-12-21`; the month may be the beginning of its name in English. `None`:
/// it is not a date.
pub fn dated(picture: &str, typed: &str) -> Option<String> {
    let p = pieces(picture)?;
    if typed.len() > 100 {
        return None;
    }
    let mut words: Vec<&str> = vec![];
    let mut from = 0;
    let kind = |c: char| if c.is_ascii_digit() { 1 } else if c.is_alphabetic() { 2 } else { 0 };
    let mut last = 0;
    for (i, c) in typed.char_indices().chain([(typed.len(), ' ')]) {
        let k = kind(c);
        if k != last {
            if last != 0 {
                words.push(&typed[from..i]);
            }
            (from, last) = (i, k);
        }
    }
    let words: [&str; 3] = words.try_into().ok()?;
    let mut order: Vec<char> = p.iter().map(|x| x.0).filter(char::is_ascii_alphabetic).collect();
    if words[0].len() == 4 && words[0].bytes().all(|b| b.is_ascii_digit()) {
        order = vec!['y', 'm', 'd'];
    } else if words[0].starts_with(char::is_alphabetic) || words[1].starts_with(char::is_alphabetic) {
        // The one that is a name is the month, whatever the order was.
        let at = words.iter().position(|w| w.starts_with(char::is_alphabetic))?;
        order.light_sort_by_key(|c| if *c == 'm' { 1 } else { 0 });
        order.pop();
        order.insert(at, 'm');
    }
    let (mut year, mut month, mut day) = (0, 0, 0);
    for (c, w) in order.iter().zip(words) {
        let n = || if w.len() <= 4 { w.parse::<i64>().ok() } else { None };
        match c {
            'd' => day = n()?,
            'y' => {
                year = n()?;
                // As those scripts do.
                year += match w.len() {
                    1 | 2 if year < 50 => 2000,
                    1 | 2 => 1900,
                    _ => 0,
                }
            }
            _ if w.starts_with(char::is_alphabetic) => {
                let w = w.to_lowercase();
                month = 1 + MONTHS.iter().position(|m| w.len() >= 3 && m.to_lowercase().starts_with(&w))?;
            }
            _ => month = usize::try_from(n()?).ok()?,
        }
    }
    if !(1000..10_000).contains(&year) || !(1..=12).contains(&month) || !(1..=days(year, month)).contains(&day) {
        return None;
    }
    let mut o = String::new();
    for (c, n) in p {
        match (c, n) {
            ('d', _) => o += &format!("{day:0n$}"),
            ('m', 1 | 2) => o += &format!("{month:0n$}"),
            ('m', 3) => o += &MONTHS[month - 1][..3],
            ('m', _) => o += MONTHS[month - 1],
            ('y', 2) => o += &format!("{:02}", year % 100),
            ('y', _) => o += &year.to_string(),
            (c, n) => o.extend(std::iter::repeat_n(c, n)),
        }
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_written_as_their_field_says() {
        for (p, typed, want) in [
            ("dd/mm/yyyy", "1/3/26", "01/03/2026"),
            ("dd/mm/yyyy", "2026-03-01", "01/03/2026"),
            ("d.m.yy", "01 03 1999", "1.3.99"),
            ("m/d/yyyy", "12/31/99", "12/31/1999"),
            ("mmmm d, yyyy", "2 mar 2026", "March 2, 2026"),
            ("mmm d, yyyy", "march 2, 2026", "Mar 2, 2026"),
            ("mmm d, yyyy", "3/2/2026", "Mar 2, 2026"),
            ("yyyy-mm-dd", "2028-2-29", "2028-02-29"),
        ] {
            assert_eq!(dated(p, typed).as_deref(), Some(want), "{p} {typed}");
            assert_eq!(dated(p, want).as_deref(), Some(want), "it says the same again");
        }
        for typed in ["", "x", "31/2/2026", "29/2/2026", "1/13/2026", "0/1/2026", "1/1", "1/1/2026/3", "1/1/99999999999", "ñ/ñ/ñ", "ma 1 2026", "1/1/0999", "١/١/٢٠٢٦"] {
            assert_eq!(dated("dd/mm/yyyy", typed), None, "{typed}");
        }
        assert_eq!(dated("hh:mm", "1/1/2026"), None);
    }

    #[test]
    fn only_scripts_that_do_nothing_else_are_known() {
        assert_eq!(picture("AFDate_FormatEx(\"dd/mm/yyyy\");").as_deref(), Some("dd/mm/yyyy"));
        assert_eq!(picture(" AFDate_KeystrokeEx( 'm-d-yy' ) ").as_deref(), Some("m-d-yy"));
        for s in ["", "AFDate_FormatEx(\"dd/mm/yyyy\"); app.alert(1);", "AFDate_FormatEx(\"dd/mm/yyyy\"+x)", "AFDate_FormatEx(\"HH:MM\")", "AFDate_Format(3)", "AFDate_FormatEx(\"", "AFDate_FormatEx(\"dd dd mm yyyy\")", "AFNumber_Format(2)", "AFDate_FormatEx(\"ñ\")"] {
            assert_eq!(picture(s), None, "{s}");
        }
        assert_eq!(picture(&format!("AFDate_FormatEx(\"dd/mm/yyyy{}\")", " ".repeat(100))), None);
    }
}
