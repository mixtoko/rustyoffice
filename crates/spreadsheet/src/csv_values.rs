//! What the fields of a CSV are: numbers, amounts, dates and times become values with the format
//! that shows them as they were written, and the rest stays as text. Going back, a field whose
//! value has not changed is written with its original letters.
use crate::{Cell, Kind, Sheet, Workbook};
use ooxml::regional::current;

/// How a value was written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Look {
    /// Decimals, whether thousands are grouped and what comes with the figure.
    Number { decimals: u8, grouped: bool, with: With },
    Date(Date),
    /// Two digits for the hour, and seconds.
    Time(bool, bool),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum With {
    Nothing,
    Percent(bool),
    /// Symbol, before the figure, with a space between.
    Symbol(char, bool, bool),
    /// The code of a currency after the figure, with a space between.
    Code(&'static str, bool),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Date {
    pub(crate) order: Order,
    sep: u8,
    /// Two digits for the day and the month, and for the year.
    pads: [bool; 3],
    /// A time after it, with what separates them, two digits for the hour and seconds.
    time: Option<(u8, bool, bool)>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Order {
    Dmy,
    Mdy,
    Ymd,
}

impl Look {
    /// Shown as it is with no format.
    pub fn is_plain(self) -> bool {
        matches!(self, Look::Number { decimals: 0, grouped: false, with: With::Nothing })
    }
    /// The same with its thousands grouped.
    pub fn grouped(self) -> Option<Look> {
        match self {
            Look::Number { decimals, with, .. } if !self.is_plain() => Some(Look::Number { decimals, with, grouped: true }),
            _ => None,
        }
    }
    /// Format code; `None` is General.
    pub fn code(self) -> Option<String> {
        Some(match self {
            Look::Number { decimals: 0, grouped: false, with: With::Nothing } => return None,
            Look::Number { decimals, grouped, with } => {
                let mut s = String::from(if grouped { "#,##0" } else { "0" });
                if decimals > 0 {
                    s.push('.');
                    s.extend(std::iter::repeat_n('0', decimals as usize));
                }
                match with {
                    With::Nothing => s,
                    With::Percent(space) => s + if space { "\\ %" } else { "%" },
                    With::Symbol(c, true, space) => format!("\"{c}\"{}{s}", if space { "\\ " } else { "" }),
                    With::Symbol(c, false, space) => format!("{s}{}\"{c}\"", if space { "\\ " } else { "" }),
                    With::Code(c, space) => format!("{s}{}\"{c}\"", if space { "\\ " } else { "" }),
                }
            }
            Look::Time(two, seconds) => clock(two, seconds).into(),
            Look::Date(d) => {
                let (day, month, year) = (if d.pads[0] { "dd" } else { "d" }, if d.pads[1] { "mm" } else { "m" }, if d.pads[2] { "yy" } else { "yyyy" });
                let v = match d.order {
                    Order::Dmy => [day, month, year],
                    Order::Mdy => [month, day, year],
                    Order::Ymd => [year, month, day],
                };
                let sep = match d.sep {
                    b'/' => "/",
                    b'-' => "-",
                    _ => "\\.",
                };
                let s = v.join(sep);
                match d.time {
                    None => s,
                    Some((b'T', two, seconds)) => format!("{s}\"T\"{}", clock(two, seconds)),
                    Some((_, two, seconds)) => format!("{s}\\ {}", clock(two, seconds)),
                }
            }
        })
    }
}
fn clock(two: bool, seconds: bool) -> &'static str {
    match (two, seconds) {
        (false, false) => "h:mm",
        (true, false) => "hh:mm",
        (false, true) => "h:mm:ss",
        (true, true) => "hh:mm:ss",
    }
}

fn digits(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())
}
fn small(t: &str) -> Option<u32> {
    if t.len() <= 2 && digits(t) { t.parse().ok() } else { None }
}

/// The value of a field and how it was written, if it is not just text. `mark` is the decimal
/// separator of the file. Codes with leading zeros and long card or account numbers are text, and so are
/// whole figures after a plus, which are phone numbers more often than amounts.
pub(crate) fn value(t: &str, mark: u8) -> Option<(f64, Look)> {
    let t = t.trim();
    // Most text is told by its first byte: figures start with a digit, a sign or a symbol.
    if !t.bytes().next().is_some_and(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'$' | b'(' | 0x80..)) || t.len() > 40 || !t.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    // What accountants and banks write for less than nothing: «(1,200.00)» and «1.200,00-».
    if let Some(r) = t.strip_prefix('(').map_or_else(|| t.strip_suffix('-'), |r| r.strip_suffix(')')) {
        let r = r.trim();
        return if r.starts_with(['-', '+', '(']) || r.ends_with(['-', ')']) { None } else { value(r, mark) }.filter(|x| matches!(x.1, Look::Number { .. })).map(|(v, l)| (0. - v, l));
    }
    let plus = t.starts_with('+');
    let (neg, r) = match t.strip_prefix(['-', '+', '\u{2212}']) {
        Some(r) => (!plus, r),
        None => (false, t),
    };
    if let Some(v) = scientific(r, mark) {
        return Some((if neg { -v } else { v }, Look::Number { decimals: 0, grouped: false, with: With::Nothing }));
    }
    let mut with = With::Nothing;
    let mut n = r;
    if let Some(x) = r.strip_suffix('%') {
        with = With::Percent(x.ends_with(SPACES));
        n = x.trim_end();
    } else if let Some(c) = r.chars().next().filter(|c| matches!(c, '€' | '$' | '£')) {
        let x = &r[c.len_utf8()..];
        with = With::Symbol(c, true, x.starts_with(SPACES));
        n = x.trim_start();
    } else if let Some(c) = r.chars().next_back().filter(|c| matches!(c, '€' | '$' | '£')) {
        let x = &r[..r.len() - c.len_utf8()];
        with = With::Symbol(c, false, x.ends_with(SPACES));
        n = x.trim_end();
    } else if let Some((x, c, false)) = crate::input::currency_code(r, false) {
        with = With::Code(c, r.len() > x.len() + 3);
        n = x;
    }
    // «1 234» alone may be anything; with decimals or a currency it is an amount.
    if let Some((v, decimals, grouped)) = figure(n, mark).filter(|x| x.1 > 0 || with != With::Nothing || !n.contains(' ')) {
        if plus && decimals == 0 {
            return None;
        }
        let v = if matches!(with, With::Percent(_)) { v / 100. } else { v };
        // What the general format shows the same has no format, so that it hides no decimals typed later.
        // Nor has one with more figures than a number shows, as other programs write a third.
        let general = with == With::Nothing && !grouped && (!n.ends_with('0') && n.len() <= 10 || n.len() > 16);
        return Some((if neg { -v } else { v }, Look::Number { decimals: if general { 0 } else { decimals }, grouped, with }));
    }
    if neg || plus || with != With::Nothing {
        return None;
    }
    if let Some((v, two, seconds)) = time(t) {
        return Some((v, Look::Time(two, seconds)));
    }
    let (d, h) = match t.find([' ', 'T']) {
        Some(i) => (&t[..i], Some((t.as_bytes()[i], time(&t[i + 1..])?))),
        None => (t, None),
    };
    let (v, mut look) = date(d)?;
    look.time = h.map(|(c, x)| (c, x.1, x.2));
    Some((v + h.map_or(0., |x| x.1.0), Look::Date(look)))
}
const POWERS: [f64; 16] = [1., 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15];
/// A field of only digits, with a minus and decimals or not, read from the start of `b` in one go,
/// and its length. The same `value` gives for its text; `None` leaves the field to it.
// In the loop that reads a file, whoever else calls it: the call costs as much as the figure.
#[inline(always)]
pub(crate) fn plain_figure(b: &[u8], mark: u8, sep: u8) -> Option<(f64, Look, usize)> {
    let neg = b.first() == Some(&b'-');
    let begin = neg as usize;
    let (mut i, mut whole) = (begin, 0u64);
    let digit = |i: usize| b.get(i).map(|x| x.wrapping_sub(b'0')).filter(|d| *d < 10);
    // Seventeen at most: more than fifteen are not a number, and none of these overflows.
    while let Some(d) = digit(i).filter(|_| i < 17) {
        whole = whole * 10 + d as u64;
        i += 1;
    }
    let int = i - begin;
    if int == 0 || int > 1 && b[begin] == b'0' {
        return None;
    }
    let mut decimals = 0;
    if mark != sep && b.get(i) == Some(&mark) {
        let first = i + 1;
        i = first;
        while let Some(d) = digit(i).filter(|_| i < 19) {
            whole = whole * 10 + d as u64;
            i += 1;
        }
        decimals = i - first;
        if decimals == 0 {
            return None;
        }
    }
    let ends = match b.get(i) {
        None | Some(b'\n') => true,
        Some(b'\r') => matches!(b.get(i + 1), None | Some(b'\n')),
        Some(x) => *x == sep,
    };
    if !ends || int + decimals > 15 || sep.is_ascii_digit() || sep == b'-' {
        return None;
    }
    let v = if decimals == 0 { whole as f64 } else { whole as f64 / POWERS[decimals] };
    let general = b[i - 1] != b'0' && i - begin <= 10;
    let look = Look::Number { decimals: if general { 0 } else { decimals as u8 }, grouped: false, with: With::Nothing };
    Some((if neg { -v } else { v }, look, i))
}
/// The same as `value`, sooner for what is only digits.
#[inline(never)]
pub(crate) fn value_of(t: &str, mark: u8) -> Option<(f64, Look)> {
    match plain_figure(t.as_bytes(), mark, b'\n') {
        Some((v, look, len)) if len == t.len() => Some((v, look)),
        _ => value(t, mark),
    }
}
/// Those that go between a figure and its symbol or, in many countries, between its thousands.
const SPACES: [char; 4] = [' ', '\u{a0}', '\u{202f}', '\u{2009}'];
/// Digits with their decimals, and thousands if they are grouped as they should: with the other mark,
/// with a space or, as the Swiss do, with an apostrophe.
fn figure(t: &str, mark: u8) -> Option<(f64, u8, bool)> {
    let (int, dec) = match t.split_once(mark as char) {
        Some((a, b)) if digits(b) => (a, b),
        Some(_) => return None,
        None => (t, ""),
    };
    let other = if mark == b',' { '.' } else { ',' };
    let group = int.chars().find(|c| !c.is_ascii_digit()).filter(|c| *c == other || SPACES.contains(c) || matches!(c, '\'' | '\u{2019}'));
    let grouped = group.is_some();
    let joined;
    let int = if let Some(group) = group {
        let mut p = int.split(group);
        if !p.next().is_some_and(|x| digits(x) && x.len() <= 3 && !x.starts_with('0')) || !p.all(|x| x.len() == 3 && digits(x)) {
            return None;
        }
        joined = int.replace(group, "");
        joined.as_str()
    } else {
        int
    };
    // Fifteen digits are all a number holds. Those lost after the decimal mark are not worth making it a text.
    if !digits(int) || int.len() > 1 && int.starts_with('0') || int.len() > 15 {
        return None;
    }
    if int.len() + dec.len() > 15 {
        return Some((format!("{int}.{dec}").parse().ok()?, dec.len().min(30) as u8, grouped));
    }
    // Up to fifteen digits and a power of ten are exact, and so their quotient is the nearest number.
    let whole = int.bytes().chain(dec.bytes()).fold(0u64, |n, b| n * 10 + (b - b'0') as u64);
    let v = if dec.is_empty() { whole as f64 } else { whole as f64 / POWERS[dec.len()] };
    Some((v, dec.len() as u8, grouped))
}
/// «1.5E+10» and «2e-07». Without a decimal mark or a sign, as «12E4», it is more often a code.
pub(crate) fn scientific(t: &str, mark: u8) -> Option<f64> {
    let (n, power) = t.split_once(['E', 'e'])?;
    let (int, dec) = n.split_once(mark as char).map_or((n, None), |(a, b)| (a, Some(b)));
    let bare = power.strip_prefix(['+', '-']).unwrap_or(power);
    let signed = bare.len() < power.len();
    if !(signed || dec.is_some()) || !digits(int) || int.len() > 15 || dec.is_some_and(|d| !digits(d)) || !digits(bare) {
        return None;
    }
    let dec = dec.unwrap_or("0");
    let v: f64 = format!("{int}.{dec}e{power}").parse().ok()?;
    // Too big or too small to be one.
    let none = int.bytes().chain(dec.bytes()).all(|b| b == b'0');
    (v.is_finite() && (v != 0. || none)).then_some(v)
}
fn time(t: &str) -> Option<(f64, bool, bool)> {
    let mut p = t.split(':');
    let (h, m, s) = (p.next()?, p.next()?, p.next());
    if p.next().is_some() || m.len() != 2 || s.is_some_and(|s| s.len() != 2) {
        return None;
    }
    let (hours, minutes, seconds) = (small(h)?, small(m)?, s.map_or(Some(0), small)?);
    if hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }
    Some(((hours * 3600 + minutes * 60 + seconds) as f64 / 86400., h.len() == 2, s.is_some()))
}
fn date(t: &str) -> Option<(f64, Date)> {
    let sep = t.bytes().find(|b| !b.is_ascii_digit())?;
    if !matches!(sep, b'/' | b'-' | b'.') {
        return None;
    }
    let mut p = t.split(sep as char);
    let v = [p.next()?, p.next()?, p.next()?];
    if p.next().is_some() {
        return None;
    }
    // A year in front is always year, month and day; otherwise it is as the locale writes it.
    let (order, [d, m, y]) = match v {
        [a, b, c] if a.len() == 4 => (Order::Ymd, [c, b, a]),
        [a, b, c] if current().day_first => (Order::Dmy, [a, b, c]),
        [a, b, c] => (Order::Mdy, [b, a, c]),
    };
    let year = match y.len() {
        4 if digits(y) => y.parse().ok()?,
        2 => small(y).map(|n| if n < 30 { 2000 + n as i64 } else { 1900 + n as i64 })?,
        _ => return None,
    };
    let v = ooxml::format::series(year, small(m)?, small(d)?, false)?;
    Some((v, Date { order, sep, pads: [d.len() == 2, m.len() == 2, y.len() == 2], time: None }))
}

/// The decimal separator of a file, from its first fields; without a clue, the one that goes
/// with its field separator.
pub(crate) fn decimal_mark(s: &str, sep: u8) -> u8 {
    decimal_clue(s, sep).unwrap_or(if sep == b',' { b'.' } else { current().decimal as u8 })
}
/// The same, if some figure tells it.
pub(crate) fn decimal_clue(s: &str, sep: u8) -> Option<u8> {
    let (mut comma, mut point) = (0, 0);
    let mut end = s.len().min(64 * 1024);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    for t in s[..end].split([sep as char, '\n', '"']) {
        // Most fields have none, and looking at the rest takes longer.
        if !t.bytes().any(|b| matches!(b, b',' | b'.')) {
            continue;
        }
        let t = t.trim();
        let t = crate::input::currency_code(t, false).map_or(t, |x| x.0);
        let t = t.trim_start_matches(['-', '(', '€', '$', '£']).trim_end_matches(['%', '€', '$', '£', ')', '-']).trim();
        let t = t.split_once(['E', 'e']).filter(|x| digits(x.1.trim_start_matches(['+', '-']))).map_or(t, |x| x.0);
        let Some(i) = t.rfind([',', '.']).filter(|i| *i > 0 && t.len() < 30) else { continue };
        let (a, b) = (&t[..i], &t[i + 1..]);
        // Three digits may be thousands.
        if digits(b) && b.len() != 3 && a.chars().all(|x| x.is_ascii_digit() || matches!(x, '.' | ',' | '\'' | '\u{2019}') || SPACES.contains(&x)) && !a.contains(t.as_bytes()[i] as char) {
            if t.as_bytes()[i] == b',' { comma += 1 } else { point += 1 }
        }
    }
    match (comma, point) {
        (0, 0) => None,
        (c, p) if c == p => Some(current().decimal as u8),
        (c, p) => Some(if c > p { b',' } else { b'.' }),
    }
}

/// Whether each style shows its figures as a look does, already compared.
#[derive(Default)]
pub(crate) struct Formats(Vec<(u16, Look, bool)>, Vec<(u16, bool)>);
impl Formats {
    /// Whether a style shows its texts as they are.
    fn texts(&mut self, l: &Workbook, style: u16) -> bool {
        if let Some(x) = self.1.iter().rfind(|x| x.0 == style) {
            return x.1;
        }
        let k = l.styles.format(style);
        let r = k.is_general() || k.is_text();
        self.1.push((style, r));
        r
    }
    fn alike(&mut self, l: &Workbook, style: u16, look: Look) -> bool {
        if let Some(x) = self.0.iter().rfind(|x| x.0 == style && x.1 == look) {
            return x.2;
        }
        let r = l.styles.format(style).code() == look.code().as_deref().unwrap_or("General");
        self.0.push((style, look, r));
        r
    }
}
/// Whether a cell still says what this field did, and shows it the same way.
pub(crate) fn same(l: &Workbook, h: &Sheet, f: u32, x: Option<&Cell>, t: &str, mark: u8, formats: &mut Formats) -> bool {
    match x {
        None => t.is_empty(),
        Some(x) => match x.kind {
            Kind::Blank => t.is_empty(),
            Kind::Num => value_of(t, mark).is_some_and(|v| {
                // Below a thousand there is nothing to group.
                let twin = || v.1.grouped().filter(|_| v.0.abs() < 1000.);
                v.0 == f64::from_bits(x.datum) && (formats.alike(l, x.style, v.1) || twin().is_some_and(|g| formats.alike(l, x.style, g)))
            }),
            Kind::Inline | Kind::SharedStr if formats.texts(l, x.style) && l.raw(h, x) == t => true,
            _ => l.visible(h, f, x.col as u32) == t,
        },
    }
}
/// What a cell shows, with the decimal separator of the file. A figure that its format rounds goes whole.
pub(crate) fn shown(l: &Workbook, h: &Sheet, f: u32, c: u32, mark: u8) -> String {
    let t = l.visible(h, f, c);
    let local = current().decimal;
    let Some(x) = h.cell(f, c).filter(|x| x.kind == Kind::Num && !l.styles.format(x.style).is_date()) else { return t };
    let n = f64::from_bits(x.datum);
    if value(&t, local as u8).is_none_or(|v| (v.0 - n).abs() > n.abs() * 1e-12) {
        // With all its digits written out, it would come back as a text.
        let t = if n != 0. && !(1e-9..1e15).contains(&n.abs()) { format!("{n:E}").replace('E', "E+").replace("E+-", "E-") } else { n.to_string() };
        return t.replace('.', (mark as char).encode_utf8(&mut [0; 4]));
    }
    if local as u32 == mark as u32 {
        return t;
    }
    let (from, to) = if mark == b'.' { (',', '.') } else { ('.', ',') };
    t.chars().map(|c| if c == from { to } else if c == to { from } else { c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    /// French, Swiss and many other files group the thousands with a space or an apostrophe.
    #[test]
    fn thousands_with_a_space_or_an_apostrophe() {
        let v = |t: &str, m: u8| value(t, m);
        for t in ["1\u{202f}234,50\u{a0}€", "1\u{a0}234,50 €", "1 234,50", "\u{2212}1 234,50 €", "€ 1 234,50", "1\u{2009}234,5"] {
            assert_eq!(v(t, b',').map(|x| x.0.abs()), Some(1234.5), "{t}");
        }
        assert_eq!((v("1'234'567.50", b'.').unwrap().0, v("12\u{2019}000", b'.').unwrap().0, v("5\u{202f}%", b',').unwrap().0), (1234567.5, 12000., 0.05));
        assert_eq!(v("1\u{a0}234,50\u{a0}€", b',').unwrap().1.code().unwrap(), "#,##0.00\\ \"€\"");
        for t in ["1 234", "912 345 678", "12 34,5", "1 234'567,5", "0 123,5", "1  234,5", "28 001"] {
            assert_eq!(v(t, b','), None, "{t}");
        }
        assert_eq!(decimal_clue("a\t1\u{202f}234,50\u{a0}€\n", b'\t'), Some(b','));
    }
    /// Banks also write the code of the currency beside each amount.
    #[test]
    fn amounts_with_the_code_of_the_currency() {
        let v = |t: &str| value(t, b',').map(|x| (x.0, x.1.code().unwrap_or_default()));
        assert_eq!(v("-1.234,50 EUR"), Some((-1234.5, "#,##0.00\\ \"EUR\"".into())));
        assert_eq!(v("12USD"), Some((12., "0\"USD\"".into())));
        for t in ["12 eur", "12 EURO", "EUR", "3 1 EUR", "A12 EUR", "12 ABC", "12.EUR", "1,2 EUR EUR"] {
            assert_eq!(v(t), None, "{t}");
        }
        assert_eq!(decimal_clue("a;12,5 EUR\n", b';'), Some(b','));
    }
    /// As other programs write what does not end, what is very big and what is very small.
    #[test]
    fn many_decimals_and_powers_of_ten() {
        let v = |t: &str| value(t, b'.').map(|x| (x.0, x.1.is_plain()));
        for (t, w) in [("0.3333333333333333", 1. / 3.), ("0.30000000000000004", 0.1 + 0.2), ("-1234567.891234567", -1234567.891234567), ("1.0000000000000000", 1.),
            ("1.5E+10", 1.5e10), ("1.5E10", 1.5e10), ("-2e-07", -2e-7), ("1E+20", 1e20), ("1.234567890123456E+15", 1.234567890123456e15), ("0.0e5", 0.), ("0.1000000000000000055511151231257827", 0.1)] {
            assert_eq!(v(t), Some((w, true)), "{t}");
        }
        // Codes, accounts and what no number holds.
        for t in ["12E4", "1E5", "5E", "E+5", "1.5E", "1.5E+", "1.5E+-1", "1.E5", "1E+400", "1E-400", "1.5E5.5", "1E+2 €", "1234567890123456", "1234567890123456.5", "1234567890123456E+2", "1,5E+3", "0x1E+2"] {
            assert_eq!(v(t), None, "{t}");
        }
        assert_eq!(value("1,5E-7", b',').map(|x| x.0), Some(1.5e-7));
        assert_eq!(decimal_clue("a;1,5E-7\n", b';'), Some(b','));
        // Changed cells are written so that they come back as numbers.
        for (n, t) in [(1f64 / 3., "0.3333333333333333"), (1.23456789e20, "1.23456789E+20"), (-1.5e-12, "-1.5E-12"), (1e300, "1E+300")] {
            let mut l = crate::csv::read("a,b\n1,2\n".into(), "x".into());
            Arc::make_mut(&mut l.sheets[0]).cells[2].datum = n.to_bits();
            assert_eq!(shown(&l, &l.sheets[0], 1, 0, b'.'), t);
            assert_eq!(value(t, b'.').map(|x| x.0), Some(n));
        }
    }
    #[test]
    fn below_nothing_as_accountants_write_it() {
        let v = |t: &str| value(t, b'.').map(|x| x.0);
        for (t, w) in [("(1,200.00)", -1200.), ("(12)", -12.), ("( 12.5 )", -12.5), ("($3.00)", -3.), ("(3 €)", -3.), ("$(3)", 0.), ("(5%)", -0.05), ("1,200.50-", -1200.5), ("7 -", -7.), ("(0.00)", 0.)] {
            assert_eq!(v(t), (w != 0. || t == "(0.00)").then_some(w), "{t}");
        }
        assert!(v("(0.00)").is_some_and(|x| x.is_sign_positive()));
        for t in ["(1", "1)", "(-1)", "-1-", "((1))", "(1-)", "(007)", "()", "-", "(01/02/2026)", "10:30-", "(212) 555", "1-2", "(a1)"] {
            assert_eq!(v(t), None, "{t}");
        }
    }
    /// The short way to read a figure gives the same number as the standard library.
    #[test]
    fn figures_are_the_nearest_number() {
        let mut n = 7u64;
        for i in 0..20_000 {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let (int, dec) = (n >> 40 & 0xFFFFFF, format!("{:0w$}", n % 1_000_000, w = 6 + i % 3));
            let t = format!("{int}.{dec}");
            assert_eq!(value(&t, b'.').map(|v| v.0), t.parse().ok(), "{t}");
        }
    }
    /// Reading a figure where it is gives what reading its text does, and leaves the rest.
    #[test]
    fn plain_figures_are_the_same_values() {
        let numbers = ["0", "-0", "7", "-7", "10", "05", "0.5", "-0.50", "00.5", "1.", ".5", "-", "--1", "-.5", "1.2.3", "9208.34", "4483.50", "12345678.9",
            "1234567.89", "123456789012345", "1234567890123456", "12345678901234567890123", "0.12345678901234", "0.123456789012345", "1,234", "1 ", "5%", "1e5", "2024-01-02", "", "x", "1\r"];
        for mark in [b'.', b','] {
            for sep in [b';', b',', b'\t'] {
                for n in numbers {
                    let n = if mark == b',' { n.replace('.', ",") } else { n.to_string() };
                    if n.contains(sep as char) {
                        continue;
                    }
                    for end in ["", "\n", "\r\n", ";", ",", "\t"] {
                        let t = format!("{n}{end}{}", if end.is_empty() { "" } else { "1" });
                        let field = t.split([sep as char, '\n']).next().unwrap_or("").trim_end_matches('\r');
                        if let Some((v, look, len)) = plain_figure(t.as_bytes(), mark, sep) {
                            assert_eq!(field.len(), len, "{t:?}");
                            let slow = value(field, mark).map(|x| (x.0.to_bits(), x.1));
                            assert_eq!(slow, Some((v.to_bits(), look)), "{t:?}");
                        }
                    }
                }
            }
        }
        assert!(plain_figure(b"4483.50,x", b'.', b',').is_some_and(|x| x.0 == 4483.5 && x.2 == 7));
        assert!(plain_figure(b"-12\r\n", b'.', b',').is_some_and(|x| x.0 == -12. && x.2 == 3));
        assert!(plain_figure(b"5012", b'.', b'0').is_none());
    }
}
