//! What a person types into a cell, according to the locale:
//! `1.234,5` and `31/12/2026` in es-ES, `1,234.5` and `12/31/2026` in en-US.
use ooxml::format::series;
use ooxml::regional::{current, Conventions, Language};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Class {
    Number,
    /// With its number of decimals.
    Percent(u8),
    /// Decimals, the symbol typed and whether it goes before the number.
    Currency(u8, char, bool),
    /// The same with the code of the currency: «12,50 EUR».
    Code(u8, &'static str, bool),
    Thousands(u8),
    Date,
    /// Day and month, without a year.
    DayMonth,
    MonthYear,
    Hour(bool),
    /// With AM or PM, and whether it has seconds.
    Hour12(bool),
    DateTime,
}

/// Groups of a number written as in India: `12,34,567`.
fn lakhs(g: &[&str]) -> bool {
    let n = g.len() - 1;
    g[0].len() <= 2 && g[n].len() == 3 && g[1..n].iter().all(|x| x.len() == 2)
}

fn decimal(t: &str, cv: &Conventions) -> Option<(f64, bool, u8)> {
    let (neg, t) = match t.strip_prefix(['-', '+']) {
        Some(r) => (t.starts_with('-'), r.trim_start()),
        None => (false, t),
    };
    let (m, e) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], Some(&t[i + 1..])),
        None => (t, None),
    };
    // Where thousands go with a space (fr-FR, pt-PT), any space groups them.
    let spaced;
    let m = if cv.thousands.is_whitespace() && m.contains([' ', '\u{202f}']) {
        spaced = m.replace([' ', '\u{202f}'], cv.thousands.encode_utf8(&mut [0; 4]));
        spaced.as_str()
    } else {
        m
    };
    let (int_part, dec) = m.split_once(cv.decimal).unwrap_or((m, ""));
    if int_part.is_empty() && dec.is_empty() || !dec.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let thousands = int_part.contains(cv.thousands);
    let int_part = if thousands {
        let g: Vec<&str> = int_part.split(cv.thousands).collect();
        if g[0].is_empty() || g[0].len() > 3 || !(g[1..].iter().all(|x| x.len() == 3) || cv.indian && lakhs(&g)) {
            return None;
        }
        g.concat()
    } else {
        int_part.into()
    };
    if !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let e: i32 = match e {
        Some(e) => {
            let d = e.strip_prefix(['+', '-']).unwrap_or(e);
            if thousands || d.is_empty() || d.len() > 3 || !d.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            e.parse().ok()?
        }
        None => 0,
    };
    let v: f64 = format!("{}.{}e{e}", if int_part.is_empty() { "0" } else { &int_part }, if dec.is_empty() { "0" } else { dec }).parse().ok()?;
    v.is_finite().then_some((if neg { -v } else { v }, thousands, dec.len().min(9) as u8))
}

fn month(t: &str, cv: &Conventions) -> Option<u32> {
    let t = t.trim_end_matches(['.', ',']).to_lowercase();
    if t == "set" && cv.language == Language::Es {
        return Some(9);
    }
    let n = t.chars().count();
    cv.months
        .iter()
        .zip(cv.months_short)
        .map(|(m, c)| (m.to_lowercase(), c.trim_end_matches('.').to_lowercase()))
        .position(|(m, c)| m == t || c == t || (3..=4).contains(&n) && m.starts_with(&t))
        .or_else(|| cv.months_after_day?.iter().position(|m| *m == t))
        .map(|i| i as u32 + 1)
}
fn year(t: &str) -> Option<i64> {
    let n: i64 = t.parse().ok()?;
    match t.len() {
        1 | 2 => Some(if n < 30 { 2000 + n } else { 1900 + n }),
        4 => (1900..=9999).contains(&n).then_some(n),
        _ => None,
    }
}
fn date(t: &str, today: f64, f1904: bool, cv: &Conventions) -> Option<(f64, Class)> {
    let t = t.trim();
    // «Friday, December 25, 2026», if it is that day.
    if let Some((w, rest)) = t.split_once(' ').filter(|x| x.0.chars().next().is_some_and(char::is_alphabetic)) {
        let w = w.trim_end_matches([',', '.']).to_lowercase();
        let is = |d: &str| d.trim_end_matches('.').to_lowercase() == w;
        if let Some(k) = (0..7).find(|k| is(cv.days[*k]) || is(cv.days_short[*k])) {
            let d = date(rest, today, f1904, cv).filter(|(v, c)| *c == Class::Date && ooxml::format::date(*v as i64, f1904).3 == k);
            // «mar 2026» is not a Tuesday.
            if d.is_some() {
                return d;
            }
        }
    }
    // A German dot separates numbers only («31.12.2026»): in «31. Dezember» the space does.
    let dot = (cv.date_separator != '/' && !t.contains(' ')).then_some(cv.date_separator);
    let sep = ['/', '-'].into_iter().chain(dot).find(|s| t.contains(*s)).or_else(|| t.contains(' ').then_some(' '))?;
    // «31 de diciembre de 2025», «31. Dezember 2025», «31.12.2025», «31.12.».
    let p: Vec<&str> = t.split(sep).map(|x| x.trim().trim_end_matches(',')).map(|x| if sep == ' ' { x.trim_end_matches('.') } else { x }).filter(|x| *x != "de" && !x.is_empty()).collect();
    // «1er janvier».
    let num = |t: &str| Some(if cv.language == Language::Fr && t == "1er" { "1" } else { t }).filter(|t| t.len() <= 2 && !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).and_then(|t| t.parse::<u32>().ok());
    let m = |t: &str| num(t).filter(|n| (1..=12).contains(n)).or_else(|| month(t, cv));
    // With numbers only the locale says which is the day; a month name says it itself.
    let day_first = |a: &str, b: &str| if month(a, cv).is_some() { false } else if month(b, cv).is_some() { true } else { cv.day_first };
    match p[..] {
        [y, b, c] if y.len() == 4 && (sep == '-' || sep == '/' && cv.short_date.starts_with('y')) => Some((series(year(y)?, num(b)?, num(c)?, f1904)?, Class::Date)),
        [d, b, y] if day_first(d, b) => Some((series(year(y)?, m(b)?, num(d)?, f1904)?, Class::Date)),
        [b, d, y] => Some((series(year(y)?, m(b)?, num(d)?, f1904)?, Class::Date)),
        // «3/4» is a date; «3 4» is not.
        [a, b] if sep != ' ' || month(b, cv).is_some() || month(a, cv).is_some() => {
            let (dd, mm) = if day_first(a, b) { (a, b) } else { (b, a) };
            if let (Some(d), Some(me)) = (num(dd), m(mm)) {
                let y = ooxml::format::date(today as i64, f1904).0;
                if let Some(s) = series(y, me, d, f1904) {
                    return Some((s, Class::DayMonth));
                }
            }
            // Month and year: «ene-2025», «Jan 2025».
            let (me, y) = if a.len() == 4 { (b, a) } else { (a, b) };
            (y.len() == 4).then_some(())?;
            Some((series(year(y)?, m(me)?, 1, f1904)?, Class::MonthYear))
        }
        _ => None,
    }
}
fn time(t: &str) -> Option<(f64, Class)> {
    let t = t.trim();
    // «2:30 PM», «2:30pm».
    let (t, late) = match t.len().checked_sub(2).and_then(|i| t.get(i..)).map(str::to_ascii_lowercase).as_deref() {
        Some("am") => (t[..t.len() - 2].trim_end(), Some(false)),
        Some("pm") => (t[..t.len() - 2].trim_end(), Some(true)),
        _ => (t, None),
    };
    let mut p: Vec<&str> = t.split(':').collect();
    // «10:30:15.123», as many programs write the time in what they export.
    let part = match p[..] {
        [_, _, s] => s.split_once(['.', ',']),
        _ => None,
    };
    if let Some((s, d)) = part {
        if s.is_empty() || d.len() > 9 {
            return None;
        }
        p[2] = s;
    }
    let part: f64 = match part {
        Some((_, d)) if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) => return None,
        Some((_, d)) => format!("0.{d}").parse().ok()?,
        None => 0.,
    };
    if !(2..=3).contains(&p.len()) || p.iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let n: Vec<f64> = p.iter().filter_map(|x| x.parse().ok()).collect();
    if n[1] >= 60. || n.get(2).is_some_and(|s| *s >= 60.) {
        return None;
    }
    let h = match late {
        Some(_) if !(1. ..=12.).contains(&n[0]) => return None,
        Some(pm) => n[0] % 12. + if pm { 12. } else { 0. },
        None => n[0],
    };
    Some(((h * 3600. + n[1] * 60. + n.get(2).unwrap_or(&0.) + part) / 86400., if late.is_some() { Class::Hour12(n.len() == 3) } else { Class::Hour(n.len() == 3) }))
}

/// A whole number and a fraction, as in «3 1/4» or «0 1/2» («1/2» alone is a date): its value, and
/// the format it is seen with.
pub(crate) fn fraction(t: &str) -> Option<(f64, &'static str)> {
    let (neg, t) = t.strip_prefix('-').map_or((false, t), |r| (true, r));
    let (whole, rest) = t.split_once(' ')?;
    let (a, b) = rest.trim_start().split_once('/')?;
    let n = |t: &str, most: usize| (t.len() <= most && !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<f64>().ok()).flatten();
    let (w, a, b) = (n(whole, 9)?, n(a, 3)?, n(b, 3).filter(|b| *b > 0.)?);
    let v = w + a / b;
    Some((if neg { -v } else { v }, if b < 10. { "# ?/?" } else if b < 100. { "# ??/??" } else { "# ???/???" }))
}

/// The currencies whose code after a figure, or before it, makes an amount of it.
pub(crate) const CODES: [&str; 4] = ["EUR", "USD", "GBP", "CHF"];
/// What an amount with the code of its currency leaves without it, and whether the code goes first.
/// `any_case` is for what a person types.
#[inline]
pub(crate) fn currency_code(t: &str, any_case: bool) -> Option<(&str, &'static str, bool)> {
    // Nearly every figure of a file: with a digit at each end there is no code.
    let letter = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphabetic);
    if letter(t.as_bytes().last()) || letter(t.as_bytes().first()) { with_code(t, any_case) } else { None }
}
fn with_code(t: &str, any_case: bool) -> Option<(&str, &'static str, bool)> {
    let is = |x: &str| CODES.into_iter().find(|c| if any_case { c.eq_ignore_ascii_case(x) } else { *c == x });
    let figure = |x: &str| x.bytes().any(|b| b.is_ascii_digit()) && !x.bytes().any(|b| b.is_ascii_alphabetic());
    let n = t.len().checked_sub(3)?;
    if let Some((r, c)) = t.get(n..).and_then(is).and_then(|c| Some((t.get(..n)?.trim_end(), c))).filter(|x| figure(x.0)) {
        return Some((r, c, false));
    }
    let (c, r) = (is(t.get(..3)?)?, t.get(3..)?.trim_start());
    figure(r).then_some((r, c, true))
}
/// Whether taking it as a number would lose some of its figures, as those of an account: a spreadsheet keeps 15.
/// Only those before the decimals count: of the others, the last ones are not worth making it a text.
pub fn loses_digits(t: &str) -> bool {
    let t = t.trim();
    // A date with its time is not one.
    if t.len() < 16 || t.len() > 60 || t.contains(':') {
        return false;
    }
    let whole = t.split(current().decimal).next().unwrap_or(t);
    if whole.contains(['e', 'E']) && whole.bytes().filter(u8::is_ascii_alphabetic).count() == 1 {
        return false;
    }
    let digits: Vec<u8> = whole.bytes().filter(u8::is_ascii_digit).collect();
    digits.len() > 15 && (digits[0] == b'0' || digits[15..].iter().any(|b| *b != b'0'))
}
/// [`number`], and also what only a cell takes as one: «12,50 EUR».
pub fn typed(t: &str, today: f64, f1904: bool) -> Option<(f64, Class)> {
    let t = t.trim();
    number(t, today, f1904).or_else(|| {
        let (r, code, before) = currency_code(t, true).filter(|_| t.len() <= 60)?;
        let (v, _, d) = decimal(r, current())?;
        Some((v, Class::Code(if d > 0 { 2 } else { 0 }, code, before)))
    })
}

/// Whether a date or a time that is a number has parts of a second.
pub(crate) fn has_parts_of_second(t: &str) -> bool {
    t.rsplit_once(':').is_some_and(|x| x.1.contains(['.', ',']) && x.0.contains(':'))
}
/// What pages and other programs write of a figure as a person types it: with a hyphen for its minus sign, and its
/// thousands as here when a space parts them. `None` if there is nothing to change, or if it is not surely a figure:
/// «912 345 678» may be a telephone. `any_space` is for where all the spaces come as the usual one.
pub(crate) fn plain_figure(t: &str, any_space: bool) -> Option<String> {
    let t = t.trim();
    if t.len() > 60 || !t.bytes().any(|b| b.is_ascii_digit()) || !t.contains(|c| c == '\u{2212}' || is_space(c) && (any_space || c != ' ')) {
        return None;
    }
    let cv = current();
    let minus = t.contains('\u{2212}');
    let t = if minus { t.replacen('\u{2212}', "-", 1) } else { t.to_string() };
    let c: Vec<char> = t.chars().collect();
    let digit = |k: Option<usize>| k.and_then(|k| c.get(k)).is_some_and(char::is_ascii_digit);
    let parts = |k: usize| is_space(c[k]) && digit(k.checked_sub(1)) && digit(Some(k + 1));
    let spaced = (0..c.len()).any(parts);
    if spaced && !cv.thousands.is_whitespace() && t.contains(cv.thousands) || !spaced && !minus {
        return None;
    }
    let o: String = (0..c.len()).map(|k| if parts(k) { cv.thousands } else { c[k] }).collect();
    let (_, k) = typed(&o, 0., false)?;
    let sure = match k {
        Class::Currency(..) | Class::Code(..) | Class::Percent(_) => true,
        Class::Number | Class::Thousands(_) => minus || o.contains(cv.decimal) || cv.thousands.is_whitespace(),
        _ => false,
    };
    sure.then_some(o)
}
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}')
}

/// Number that the text represents, and how to show it, according to the locale.
pub fn number(t: &str, today: f64, f1904: bool) -> Option<(f64, Class)> {
    number_with(t, today, f1904, current())
}
/// [`number`] with those conventions.
pub fn number_with(t: &str, today: f64, f1904: bool, cv: &Conventions) -> Option<(f64, Class)> {
    let t = t.trim();
    if t.is_empty() || t.len() > 60 || !t.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(r) = t.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        return number_with(r, today, f1904, cv).filter(|x| x.0 >= 0. && !matches!(x.1, Class::Date)).map(|x| (-x.0, x.1));
    }
    if let Some(r) = t.strip_suffix('%') {
        let (v, _, d) = decimal(r.trim_end(), cv)?;
        return Some((v / 100., Class::Percent(d)));
    }
    // The locale's currency, and the euro, the dollar and the pound anywhere: «5 €», «$1,200», «-$3», «$-3»,
    // «R$ 5». A symbol of more than one letter comes back as `¤`: the locale's currency.
    for s in [cv.currency, "€", "$", "£"] {
        let (neg, r) = match t.strip_prefix('-') {
            Some(r) if r.trim_start().starts_with(s) => (true, r.trim_start()),
            _ => (false, t),
        };
        let front = r.starts_with(s);
        if let Some(r) = r.strip_suffix(s).or(r.strip_prefix(s)) {
            let (v, _, d) = decimal(r.trim(), cv)?;
            let mut c = s.chars();
            let symbol = match (c.next(), c.next()) {
                (Some(x), None) => x,
                _ => '¤',
            };
            // That of the locale goes where it does there; another, where it is typed.
            let before = if s == cv.currency { cv.currency_first } else { front };
            return Some((if neg { -v } else { v }, Class::Currency(if d > 0 { 2 } else { 0 }, symbol, before)));
        }
    }
    if let Some((v, thousands, d)) = decimal(t, cv) {
        return Some((v, if thousands { Class::Thousands(if d > 0 { 2 } else { 0 }) } else { Class::Number }));
    }
    if let Some(v) = time(t) {
        return Some(v);
    }
    // The time goes last: «1/1/2025 12:00», «Jan 1, 2025 2:30 PM».
    let mut cuts = t.rmatch_indices(' ').map(|(i, _)| i);
    for _ in 0..2 {
        let Some(i) = cuts.next() else { break };
        if let (Some((d, _)), Some((h, _))) = (date(&t[..i], today, f1904, cv), time(&t[i + 1..]).filter(|h| h.0 < 1.)) {
            return Some((d + h, Class::DateTime));
        }
    }
    date(t, today, f1904, cv)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn figures_that_a_number_has_no_room_for() {
        for t in ["00812345670123456789", "1234567890123456", "0000000000001234", "-1.234.567.890.123.456,50", " 12345678901234567 "] {
            assert!(loses_digits(t), "{t}");
        }
        for t in ["08001", "123456789012345", "1234567890123450", "3,14159265358979323846", "1000000000000000000", "1,5E+200", "0,00000000000000000001", "2026-01-05 10:30:15.123", ""] {
            assert!(!loses_digits(t), "{t}");
        }
    }
    #[test]
    fn lakhs_and_crores() {
        use ooxml::regional::{with_regional, Regional};
        let n = |t: &str| number(t, 46000., false);
        with_regional(Regional::EnIn, || {
            assert_eq!(n("12,34,567.50"), Some((1234567.5, Class::Thousands(2))));
            assert_eq!((n("1,00,000"), n("1,234,567")), (Some((100000., Class::Thousands(0))), Some((1234567., Class::Thousands(0)))));
            for t in ["123,45,678", "12,34,56", "1,2,345", ",12,345"] {
                assert_eq!(n(t), None, "{t}");
            }
        });
        with_regional(Regional::EnUs, || assert_eq!(n("12,34,567"), None));
    }
    #[test]
    fn fractions() {
        assert_eq!((fraction("0 1/2"), fraction("-3 1/4"), fraction("2 3/16")), (Some((0.5, "# ?/?")), Some((-3.25, "# ?/?")), Some((2.1875, "# ??/??"))));
        for t in ["1/2", "1 2/0", "1 a/2", "1 2/", "a 1/2", "1 1/2/2026", " 1/2"] {
            assert_eq!(fraction(t), None, "{t}");
        }
    }
    #[test]
    fn figures_as_pages_write_them() {
        use ooxml::regional::{with_regional, Regional};
        let hard = |t: &str| plain_figure(&t.replace('_', "\u{a0}"), false);
        for (t, is) in [("1_234,50_€", "1.234,50\u{a0}€"), ("−12,5", "-12,5"), ("12_345_678,9", "12.345.678,9"), ("−1_234", "-1.234"), ("1\u{202f}234\u{2009}€", "1.234\u{2009}€"), ("€ −5", "€ -5")] {
            assert_eq!(hard(t).as_deref(), Some(is), "{t}");
        }
        // Telephones, codes, dates, spans and figures that are fine as they are.
        for t in ["912_345_678", "28_013", "12,5_€", "10−20", "5−3", "1_23,5", "1.234_567,8", "1 234,50 €", "a_−5", "−", "−x", "2026−01−05", "", "12,5", "3_1/4"] {
            assert_eq!(hard(t), None, "{t}");
        }
        assert_eq!(plain_figure("1 234,50 €", true).as_deref(), Some("1.234,50 €"));
        assert_eq!(plain_figure("912 345 678", true), None);
        with_regional(Regional::EnUs, || assert_eq!((hard("1_234.50").as_deref(), hard("1_234,50")), (Some("1,234.50"), None)));
        assert_eq!(plain_figure(&"−1\u{a0}".repeat(5000), true), None);
    }
    #[test]
    fn parts_of_a_second() {
        let n = |t: &str| number(t, 46000., false);
        let near = |t: &str, v: f64, k: Class| assert!(n(t).is_some_and(|x| (x.0 - v).abs() < 1e-10 && x.1 == k), "{t}: {:?}", n(t));
        let time = (10. * 3600. + 30. * 60. + 15.123) / 86400.;
        near("10:30:15.123", time, Class::Hour(true));
        near("10:30:15,123", time, Class::Hour(true));
        near("2026-01-05 10:30:15.123", 46027. + time, Class::DateTime);
        near("5/1/2026 10:30:15.123", 46027. + time, Class::DateTime);
        for t in ["10:30.5", "10:30:15.", "10:30:.5", "10:30:15.1.2", "10:30:15.1a", "10:30:75.1", "10.5:30:15", "10:30:15.1234567890"] {
            assert_eq!(n(t), None, "{t}");
        }
    }
    #[test]
    fn lee() {
        use Class::*;
        let n = |t: &str| number(t, 46000., false);
        assert_eq!(n("1.234,50"), Some((1234.5, Thousands(2))));
        assert_eq!((n("-3,5"), n("1e3"), n("12,5 %")), (Some((-3.5, Number)), Some((1000., Number)), Some((0.125, Percent(1)))));
        assert_eq!((n("5 €"), n("(3)")), (Some((5., Currency(0, '€', false))), Some((-3., Number))));
        assert_eq!((n("31/12/2025"), n("2025-12-31"), n("31 de diciembre de 2025")), (Some((46022., Date)), Some((46022., Date)), Some((46022., Date))));
        assert_eq!((n("1/2"), n("ene-2025")), (Some((45689., DayMonth)), Some((45658., MonthYear))));
        assert_eq!((n("10:30"), n("1/1/2025 12:00")), (Some((0.4375, Hour(false))), Some((45658.5, DateTime))));
        for t in ["1.5", "12.34,5", "31/2/2025", "a1", "3 4", "1,2,3", "nan", "10:75", "1-2-3-4", "", "%", "2.2024x"] {
            assert_eq!(n(t), None, "{t}");
        }
    }
}
