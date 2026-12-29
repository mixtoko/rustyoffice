//! Excel number and date formats, displayed according to the locale.
use crate::regional::{current, separates, Conventions, Regional};
use crate::theme::Color;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Formatted {
    pub text: String,
    pub color: Option<Color>,
    /// Position (in bytes) and character that fills the leftover width (`*x`).
    pub fill: Option<(usize, char)>,
}

#[derive(Clone, Debug, PartialEq)]
enum P {
    Lit(String),
    Dig(char),
    Point,
    Pct,
    Exp(bool),
    Bar,
    Year(usize),
    Month(usize),
    Day(usize),
    Hour(usize),
    Min(usize),
    Sec(usize),
    SubSec(usize),
    AmPm,
    TotH(usize),
    TotM(usize),
    TotS(usize),
    Text,
    General,
    Fill(char),
}

#[derive(Clone, Debug, Default)]
struct Section {
    cond: Option<(&'static str, f64)>,
    color: Option<Color>,
    /// Whose month and day names a `[$-409]` tag fixes; `None`, those of the locale.
    language: Option<Regional>,
    thousands: bool,
    /// Lakhs and crores (`#,##,##0`, `[$-4009]`) or threes (`[$-409]`), whatever the locale does.
    indian: Option<bool>,
    scale: i32,
    p: Vec<P>,
    places: Places,
}
/// Where the pieces of a section are, found once: a big sheet asks for each one of its cells.
#[derive(Clone, Copy, Debug, Default)]
struct Places {
    date: bool,
    fraction: bool,
    /// It has `@` or General.
    whole: bool,
    text: bool,
    /// The decimal point and the exponent, or past the end.
    point: usize,
    exp: usize,
    /// Digits before the point, after it and of the exponent.
    ne: usize,
    nd: usize,
    exp_dig: usize,
    percents: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Format {
    s: Vec<Section>,
    /// The code has something that is not understood: General is used.
    pub unknown: bool,
    code: Box<str>,
    /// Built-in id drawn as the locale writes it (short date, currency…), or 0.
    system: u8,
}

/// Built-in formats, with the Spanish variants.
pub fn builtin(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "#,##0 \"€\";-#,##0 \"€\"",
        6 => "#,##0 \"€\";[Red]-#,##0 \"€\"",
        7 => "#,##0.00 \"€\";-#,##0.00 \"€\"",
        8 => "#,##0.00 \"€\";[Red]-#,##0.00 \"€\"",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "dd/mm/yyyy",
        15 => "dd-mmm-yy",
        16 => "dd-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "dd/mm/yyyy h:mm",
        37 => "#,##0;-#,##0",
        38 => "#,##0;[Red]-#,##0",
        39 => "#,##0.00;-#,##0.00",
        40 => "#,##0.00;[Red]-#,##0.00",
        41 => "_-* #,##0_-;-* #,##0_-;_-* \"-\"_-;_-@_-",
        42 => "_-* #,##0 \"€\"_-;-* #,##0 \"€\"_-;_-* \"-\" \"€\"_-;_-@_-",
        43 => "_-* #,##0.00_-;-* #,##0.00_-;_-* \"-\"??_-;_-@_-",
        44 => "_-* #,##0.00 \"€\"_-;-* #,##0.00 \"€\"_-;_-* \"-\"?? \"€\"_-;_-@_-",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

fn split(c: &str) -> Vec<String> {
    let (mut v, mut a, mut q, mut xml_escape, mut in_brackets) = (vec![], String::new(), false, false, false);
    for ch in c.chars() {
        if xml_escape {
            xml_escape = false;
        } else if q {
            q = ch != '"';
        } else {
            match ch {
                '\\' => xml_escape = true,
                '"' => q = true,
                '[' => in_brackets = true,
                ']' => in_brackets = false,
                ';' if !in_brackets => {
                    v.push(std::mem::take(&mut a));
                    continue;
                }
                _ => {}
            }
        }
        a.push(ch);
    }
    v.push(a);
    v
}

fn color(n: &str) -> Option<Color> {
    Some(match n.to_ascii_lowercase().as_str() {
        "black" => 0,
        "red" => 0xFF0000,
        "green" => 0x00FF00,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "magenta" => 0xFF00FF,
        "cyan" => 0x00FFFF,
        "white" => 0xFFFFFF,
        l if l.starts_with("color") => match l[5..].trim().parse().ok()? {
            3 => 0xFF0000,
            5 => 0x0000FF,
            10 => 0x008000,
            _ => 0,
        },
        _ => return None,
    })
}

/// Whose names the locale of a tag asks for (`407`, German of Germany), if they are known.
fn tag_language(lcid: u32) -> Option<Regional> {
    use Regional::*;
    // Below, the language; above, the country and the calendar.
    Some(match lcid & 0x3FF {
        0x03 => CaEs,
        0x07 => DeDe,
        0x09 => EnUs,
        0x0A => EsEs,
        0x0C => FrFr,
        0x10 => ItIt,
        0x13 => NlNl,
        0x15 => PlPl,
        0x16 if lcid & 0xFFFF == 0x0416 => PtBr,
        0x16 => PtPt,
        0x2D => EuEs,
        0x56 => GlEs,
        _ => return None,
    })
}

/// Languages of India in `[$-4009]` tags: Hindi, Bengali, Punjabi, Gujarati, Odia, Tamil, Telugu,
/// Kannada, Malayalam, Assamese, Marathi, Sanskrit, Konkani and English.
const INDIA: [u32; 14] = [0x439, 0x445, 0x446, 0x447, 0x448, 0x449, 0x44A, 0x44B, 0x44C, 0x44D, 0x44E, 0x44F, 0x457, 0x4009];

/// Whether the locale of a tag (`4009`, `4000439`, `en-IN`) is one of India.
pub fn indian_locale(tag: &str) -> bool {
    let t = tag.trim();
    let named = |(l, c): (&str, &str)| c.eq_ignore_ascii_case("in") && l.len() >= 2 && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    t.rsplit_once('-').is_some_and(named) || u32::from_str_radix(t, 16).is_ok_and(|l| INDIA.contains(&(l & 0xFFFF)))
}

/// Whether the integer part of a code (`#,##,##0`) groups its last three digits and then by pairs.
pub fn indian_groups(int_part: &str) -> bool {
    let digits = |s: &str| s.chars().filter(|c| matches!(c, '0' | '#' | '?')).count();
    let mut g = int_part.rsplit(',');
    let last = g.next().map(digits);
    let before = g.next().map(digits);
    last == Some(3) && before == Some(2) && g.next().is_some_and(|x| digits(x) > 0)
}

fn section(t: &str) -> Option<Section> {
    let c: Vec<char> = t.chars().collect();
    let mut s = Section::default();
    // Digits and separators of the integer part, to see how it groups.
    let mut shape = String::new();
    let lit = |p: &mut Vec<P>, ch: &str| match p.last_mut() {
        Some(P::Lit(l)) => l.push_str(ch),
        _ => p.push(P::Lit(ch.into())),
    };
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let rep = |x: char| c[i..].iter().take_while(|y| y.eq_ignore_ascii_case(&x)).count();
        let mut n = 1;
        match ch {
            '"' => {
                let f = c[i + 1..].iter().position(|x| *x == '"').unwrap_or(c.len() - i - 1);
                lit(&mut s.p, &c[i + 1..i + 1 + f].iter().collect::<String>());
                n = f + 2;
            }
            '\\' => {
                if let Some(x) = c.get(i + 1) {
                    lit(&mut s.p, &x.to_string());
                }
                n = 2;
            }
            '_' => {
                lit(&mut s.p, " ");
                n = 2;
            }
            '*' => {
                s.p.push(P::Fill(*c.get(i + 1).unwrap_or(&' ')));
                n = 2;
            }
            '[' => {
                let f = c[i..].iter().position(|x| *x == ']')?;
                let d: String = c[i + 1..i + f].iter().collect();
                n = f + 1;
                let l = d.to_ascii_lowercase();
                if let Some(r) = d.strip_prefix('$') {
                    let (symbol, loc) = r.split_once('-').unwrap_or((r, ""));
                    match loc.to_ascii_uppercase().as_str() {
                        "F800" | "X-SYSDATE" => {
                            return section(&long_date(current()));
                        }
                        "F400" | "X-SYSTIME" => return section("h:mm:ss"),
                        l => {
                            s.language = u32::from_str_radix(l, 16).ok().and_then(tag_language).or_else(|| Regional::from_code(l));
                        }
                    }
                    // A currency says which one it is, not how to group: as LibreOffice does.
                    if symbol.is_empty() && !loc.is_empty() {
                        s.indian = Some(indian_locale(loc));
                    }
                    lit(&mut s.p, symbol);
                } else if let Some(x) = color(&d) {
                    s.color = Some(x);
                } else if !l.is_empty() && l.chars().all(|x| x == 'h') {
                    s.p.push(P::TotH(l.len()));
                } else if !l.is_empty() && l.chars().all(|x| x == 'm') {
                    s.p.push(P::TotM(l.len()));
                } else if !l.is_empty() && l.chars().all(|x| x == 's') {
                    s.p.push(P::TotS(l.len()));
                } else {
                    let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|o| d.starts_with(o))?;
                    s.cond = Some((op, d[op.len()..].trim().parse().ok()?));
                }
            }
            '0' | '#' | '?' => {
                if !s.p.contains(&P::Point) {
                    shape.push(ch);
                }
                s.p.push(P::Dig(ch));
            }
            '.' => {
                let zeros = c[i + 1..].iter().take_while(|x| **x == '0').count();
                if zeros > 0 && matches!(last_date(&s.p), Some(P::Sec(_) | P::TotS(_))) {
                    s.p.push(P::SubSec(zeros));
                    n = 1 + zeros;
                } else {
                    s.p.push(P::Point);
                }
            }
            ',' => {
                let before = matches!(s.p.last(), Some(P::Dig(_)));
                let commas = rep(',');
                n = commas;
                let continues = matches!(c.get(i + commas), Some('0' | '#' | '?'));
                if before && continues {
                    s.thousands = true;
                    if !s.p.contains(&P::Point) {
                        shape.push(',');
                    }
                } else if before {
                    s.scale += commas as i32;
                } else {
                    lit(&mut s.p, ",");
                }
            }
            '%' => s.p.push(P::Pct),
            'E' | 'e' if matches!(c.get(i + 1), Some('+' | '-')) => {
                s.p.push(P::Exp(c[i + 1] == '+'));
                n = 2;
            }
            '/' => s.p.push(P::Bar),
            '@' => s.p.push(P::Text),
            'y' | 'Y' | 'e' => {
                n = rep(ch);
                s.p.push(P::Year(if ch == 'e' { 4 } else { n }));
            }
            'm' | 'M' => {
                n = rep('m');
                s.p.push(P::Month(n));
            }
            'd' | 'D' => {
                n = rep('d');
                s.p.push(P::Day(n));
            }
            'h' | 'H' => {
                n = rep('h');
                s.p.push(P::Hour(n));
            }
            's' | 'S' => {
                n = rep('s');
                s.p.push(P::Sec(n));
            }
            'a' | 'A' => {
                let r: String = c[i..].iter().take(5).collect::<String>().to_ascii_uppercase();
                if r == "AM/PM" {
                    n = 5;
                } else if r.starts_with("A/P") {
                    n = 3;
                } else {
                    return None;
                }
                s.p.push(P::AmPm);
            }
            'G' | 'g' => {
                let r: String = c[i..].iter().take(7).collect();
                if !r.eq_ignore_ascii_case("general") {
                    return None;
                }
                n = 7;
                s.p.push(P::General);
            }
            c if c.is_ascii_alphabetic() => return None,
            c => lit(&mut s.p, &c.to_string()),
        }
        i += n;
    }
    if indian_groups(&shape) {
        s.indian = Some(true);
    }
    // `m` means minutes after an hour or before seconds.
    let idx: Vec<usize> = (0..s.p.len()).filter(|i| is_date(&s.p[*i])).collect();
    for (k, i) in idx.iter().enumerate() {
        if let P::Month(n) = s.p[*i] {
            let before = k > 0 && matches!(s.p[idx[k - 1]], P::Hour(_) | P::TotH(_));
            let after = idx.get(k + 1).is_some_and(|j| matches!(s.p[*j], P::Sec(_) | P::TotS(_)));
            if n <= 2 && (before || after) {
                s.p[*i] = P::Min(n);
            }
        }
    }
    s.places = Places::of(&s.p);
    Some(s)
}

impl Places {
    fn of(v: &[P]) -> Places {
        let place = |f: fn(&P) -> bool| v.iter().position(f).unwrap_or(usize::MAX);
        let (point, exp) = (place(|p| *p == P::Point), place(|p| matches!(p, P::Exp(_))));
        let digits = |r: &dyn Fn(usize) -> bool| v.iter().enumerate().filter(|(i, p)| matches!(p, P::Dig(_)) && r(*i)).count();
        Places {
            date: v.iter().any(is_date),
            fraction: v.contains(&P::Bar) && v.iter().any(|p| matches!(p, P::Dig(_))),
            whole: v.contains(&P::General) || v.contains(&P::Text),
            text: v.contains(&P::Text),
            point,
            exp,
            ne: digits(&|i| i < point.min(exp)),
            nd: digits(&|i| i > point && i < exp),
            exp_dig: digits(&|i| i > exp),
            percents: v.iter().filter(|p| **p == P::Pct).count() as i32,
        }
    }
}

fn is_date(p: &P) -> bool {
    use P::*;
    matches!(
        p,
        Year(_) | Month(_) | Day(_) | Hour(_) | Min(_) | Sec(_) | SubSec(_) | AmPm | TotH(_) | TotM(_) | TotS(_)
    )
}
fn last_date(p: &[P]) -> Option<&P> {
    p.iter().rev().find(|x| is_date(x))
}

/// Writes a number with this many figures at least, without going through `format!`.
fn put_figures(o: &mut String, mut n: u64, width: usize) {
    let mut b = [b'0'; 20];
    let mut i = b.len();
    while n > 0 {
        i -= 1;
        b[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    for _ in b.len()..width {
        o.push('0');
    }
    for c in &b[i.min(b.len().saturating_sub(width))..] {
        o.push(*c as char);
    }
}

/// Decimal digits rounded half up, as Excel does (15 significant digits): those of the whole part,
/// none for zero, followed by the decimals, and how many the first ones are.
fn round(v: f64, dec: usize) -> (String, usize) {
    round_usual(v.abs(), dec).unwrap_or_else(|| round_any(v, dec))
}
const POWERS: [u64; 20] = {
    let mut t = [1; 20];
    let mut i = 1;
    while i < t.len() {
        t[i] = t[i - 1] * 10;
        i += 1;
    }
    t
};
/// The same for the numbers of nearly every cell, with whole numbers: a big sheet has millions.
fn round_usual(v: f64, dec: usize) -> Option<(String, usize)> {
    if v == 0. {
        return Some(("0".repeat(dec), 0));
    }
    if !(0.01..1e15).contains(&v) {
        return None;
    }
    // The 15 digits, as a number: v × 10^p.
    let (mut ten, mut p) = (0.1, 16);
    while v >= ten {
        (ten, p) = (if ten < 1. { 1. } else { ten * 10. }, p - 1);
    }
    let bits = v.to_bits();
    let (m, right) = (bits & ((1 << 52) - 1) | 1 << 52, 1075 - (bits >> 52) as i32);
    let x = m as u128 * POWERS[p] as u128;
    let (whole, rest, half) = (x >> right, x & ((1 << right) - 1), 1 << (right - 1));
    // In the middle, whatever the standard library does.
    if rest == half {
        return None;
    }
    let (mut n, mut kept) = ((whole + (rest > half) as u128) as u64, p);
    if p > dec {
        let unit = POWERS[p - dec];
        n = n / unit + (n % unit >= unit / 2) as u64;
        kept = dec;
    }
    let (whole, rest) = (n / POWERS[kept], n % POWERS[kept]);
    let mut o = String::with_capacity(16 + dec);
    put_figures(&mut o, whole, 0);
    let int_part = o.len();
    put_figures(&mut o, rest, kept);
    o.extend(std::iter::repeat_n('0', dec - kept));
    Some((o, int_part))
}
fn round_any(v: f64, dec: usize) -> (String, usize) {
    let s = format!("{:.14e}", v.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let mut d: Vec<u8> = m.bytes().filter(|b| *b != b'.').map(|b| b - b'0').collect();
    let mut point = e + 1;
    if point < 0 {
        let mut z = vec![0; (-point) as usize];
        z.append(&mut d);
        d = z;
        point = 0;
    }
    let mut int_part = point as usize;
    let cut = int_part + dec;
    if d.len() > cut {
        let rise = d[cut] >= 5;
        d.truncate(cut);
        if rise {
            let mut i = cut;
            loop {
                if i == 0 {
                    d.insert(0, 1);
                    int_part += 1;
                    break;
                }
                i -= 1;
                if d[i] == 9 {
                    d[i] = 0;
                } else {
                    d[i] += 1;
                    break;
                }
            }
        }
    }
    d.resize(int_part + dec, 0);
    let zeros = d[..int_part].iter().take_while(|x| **x == 0).count();
    (d[zeros..].iter().map(|x| (x + b'0') as char).collect(), int_part - zeros)
}

/// General format with a maximum number of digits.
pub fn general(v: f64, max: usize) -> String {
    if !v.is_finite() {
        return "#¡NUM!".into();
    }
    if v == 0. {
        return "0".into();
    }
    let max = max.max(1);
    let a = v.abs();
    let symbol = if v < 0. { "-" } else { "" };
    let int_part = if a < 1. { 1 } else { a.log10().floor() as usize + 1 };
    // In a cell the available space counts; in the formula bar, the significant digits.
    let bar = max >= 15;
    if int_part > max || a < 1e-9 {
        let s = format!("{:.*e}", if bar { 14 } else { max.saturating_sub(6).min(5) }, a);
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        let e: i32 = e.parse().unwrap_or(0);
        let g = if e < 0 { '-' } else { '+' };
        return format!("{symbol}{}E{g}{:02}", m.replace('.', current().decimal.encode_utf8(&mut [0; 4])), e.abs());
    }
    let dec = if bar {
        (max as i32 - 1 - a.log10().floor() as i32).clamp(0, 24) as usize
    } else {
        max.saturating_sub(int_part).min(9)
    };
    let (digits, int_part) = round(v, dec);
    let (e, f) = digits.split_at(int_part);
    let f = f.trim_end_matches('0');
    if e.is_empty() && f.is_empty() {
        return "0".into();
    }
    let mut o = String::with_capacity(digits.len() + 4);
    o.push_str(symbol);
    o.push_str(if e.is_empty() { "0" } else { e });
    if !f.is_empty() {
        o.push(current().decimal);
        o.push_str(f);
    }
    o
}


/// Serial number of a valid date.
pub fn series(y: i64, m: u32, d: u32, f1904: bool) -> Option<f64> {
    let leap_year = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [31, if leap_year || y == 1900 && !f1904 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > days[m as usize - 1] {
        return None;
    }
    if y == 1900 && m == 2 && d == 29 {
        return Some(60.);
    }
    let (y2, m2) = if m <= 2 { (y - 1, m as i64 + 9) } else { (y, m as i64 - 3) };
    let (era, yoe) = (y2.div_euclid(400), y2.rem_euclid(400));
    let n = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d as i64 - 1 - 719468;
    // Excel believes 1900 was a leap year.
    let s = n + if f1904 { 24107 } else if n + 25569 < 61 { 25568 } else { 25569 };
    (s >= 0).then_some(s as f64)
}

/// (year, month, day, weekday with 0 = Sunday)
pub fn date(series: i64, f1904: bool) -> (i64, u32, u32, usize) {
    if !f1904 && series == 60 {
        return (1900, 2, 29, 3);
    }
    // Days since 1970-01-01
    let d = if f1904 {
        series - 24107
    } else if series < 60 {
        series - 25568
    } else {
        series - 25569
    };
    let z = d + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + (month <= 2) as i64;
    // Excel carries the 1900 bug over to the weekday too.
    let weekday = if f1904 { (series + 5).rem_euclid(7) } else { (series + 6).rem_euclid(7) };
    (year, month, day, weekday as usize)
}

/// The same as people see it: Excel calls the day before the first one 0 January 1900.
pub fn calendar(series: i64, f1904: bool) -> (i64, u32, u32, usize) {
    if series == 0 && !f1904 { (1900, 1, 0, 6) } else { date(series, f1904) }
}

impl Format {
    pub fn parse(c: &str) -> Format {
        let c = if c.is_empty() { "General" } else { c };
        match split(c).iter().take(4).map(|s| section(s)).collect::<Option<Vec<_>>>() {
            Some(s) => {
                let system = if s.len() == 1 && says_long_date(c) { LONG_DATE } else { 0 };
                Format { s, unknown: false, code: c.into(), system }
            }
            None => Format { s: vec![section("General").unwrap_or_default()], unknown: true, code: c.into(), system: 0 },
        }
    }
    /// A built-in format by its id; the ones that depend on the locale are drawn as it says,
    /// as Excel and LibreOffice do with the system short date or currency.
    pub fn builtin(id: u32) -> Format {
        let mut f = Format::parse(builtin(id).unwrap_or("General"));
        if crate::regional::depends(id) {
            f.system = id as u8;
        }
        f
    }
    /// The same format as the current locale writes it, if it depends on the locale.
    fn local(&self) -> Option<&'static Format> {
        if self.system == 0 {
            return None;
        }
        let r = current().regional;
        if self.system == LONG_DATE {
            return locals(r).last();
        }
        crate::regional::local_builtin(self.system as u32, r)?;
        Some(&locals(r)[self.system as usize])
    }
    /// The code to show for editing: the locale's own for a built-in that depends on it.
    pub fn local_code(&self) -> &str {
        match self.system {
            0 | LONG_DATE => &self.code,
            id => crate::regional::local_builtin(id as u32, current().regional).unwrap_or(&self.code),
        }
    }

    pub fn is_date(&self) -> bool {
        self.s.first().is_some_and(|s| s.p.iter().any(is_date))
    }

    /// The time of a day, without the day.
    pub fn is_time(&self) -> bool {
        let has = |f: fn(&P) -> bool| self.s.first().is_some_and(|s| s.p.iter().any(f));
        has(|p| matches!(p, P::Hour(_) | P::Min(_) | P::Sec(_) | P::TotH(_) | P::TotM(_) | P::TotS(_))) && !has(|p| matches!(p, P::Year(_) | P::Month(_) | P::Day(_)))
    }
    /// A month, with its year or not, without the day.
    pub fn is_month(&self) -> bool {
        let has = |f: fn(&P) -> bool| self.s.first().is_some_and(|s| s.p.iter().any(f));
        has(|p| matches!(p, P::Month(_))) && !has(|p| matches!(p, P::Day(_) | P::Hour(_) | P::Min(_) | P::Sec(_)))
    }

    /// `@`: whatever is typed is always text.
    pub fn is_text(&self) -> bool {
        self.code.trim() == "@"
    }
    pub fn is_percent(&self) -> bool {
        let mut q = false;
        self.code.chars().any(|c| {
            q ^= c == '"';
            c == '%' && !q
        })
    }
    pub fn code(&self) -> &str {
        &self.code
    }
    pub fn is_general(&self) -> bool {
        self.s.len() == 1 && self.s[0].p == [P::General]
    }

    pub fn text(&self, t: &str) -> Formatted {
        if let Some(f) = self.local() {
            return f.text(t);
        }
        let s = if self.s.len() >= 4 {
            Some(&self.s[3])
        } else {
            self.s.last().filter(|s| s.p.contains(&P::Text))
        };
        let Some(s) = s else { return Formatted { text: t.into(), ..Default::default() } };
        let mut o = Formatted { color: s.color, ..Default::default() };
        for p in &s.p {
            match p {
                P::Lit(l) => o.text.push_str(l),
                P::Text => o.text.push_str(t),
                P::Fill(c) => o.fill = Some((o.text.len(), *c)),
                _ => {}
            }
        }
        o
    }

    pub fn number(&self, v: f64, f1904: bool) -> Formatted {
        if let Some(f) = self.local() {
            return f.number(v, f1904);
        }
        // The text section does not count for numbers.
        let mut n = self.s.len().min(3);
        if n > 1 && n == self.s.len() && self.s[n - 1].places.text {
            n -= 1;
        }
        if n == 0 {
            return Formatted { text: general(v, 11), ..Default::default() };
        }
        let only_neg = |c: &Option<(&str, f64)>| matches!(c, Some((op, x)) if *op == "<" && *x <= 0. || matches!(*op, "<=" | "=") && *x < 0.);
        let con = self.s[..n].iter().any(|s| s.cond.is_some());
        let (i, abs) = if con {
            let i = self.s[..n].iter().position(|s| match s.cond {
                Some((op, x)) => match op {
                    "<" => v < x,
                    ">" => v > x,
                    "<=" => v <= x,
                    ">=" => v >= x,
                    "=" => v == x,
                    _ => v != x,
                },
                None => true,
            });
            match i {
                Some(i) => {
                    let after_positive = i == 1 && self.s[1].cond.is_none() && matches!(self.s[0].cond, Some((">" | ">=", x)) if x == 0.);
                    (i, only_neg(&self.s[i].cond) || after_positive)
                }
                None => return Formatted { text: "########".into(), ..Default::default() },
            }
        } else if v < 0. && n >= 2 {
            (1, true)
        } else if v == 0. && n >= 3 {
            (2, true)
        } else {
            (0, false)
        };
        let s = &self.s[i];
        let mut o = Formatted { text: String::with_capacity(16), color: s.color, fill: None };
        if s.places.date {
            s.date(v, f1904, &mut o, !abs);
        } else if s.places.fraction {
            s.fraction(v, &mut o, !abs);
        } else {
            s.num(v, &mut o, !abs);
        }
        o
    }
}

/// Space as wide as a digit, for `?`.
const FIGURE_SPACE: char = '\u{2007}';

impl Section {
    fn num(&self, v: f64, o: &mut Formatted, symbol: bool) {
        let cv = current();
        let indian = self.indian.unwrap_or(cv.indian);
        let Places { point, exp, ne, nd, exp_dig, percents, whole, .. } = self.places;
        let mut a = v.abs();
        if percents != 0 || self.scale != 0 {
            a = a * 100f64.powi(percents) / 1000f64.powi(self.scale);
        }
        let mut e = 0i32;
        if exp != usize::MAX && a != 0. {
            let step = ne.max(1) as i32;
            e = a.log10().floor() as i32;
            e = e.div_euclid(step) * step;
            let m = a / 10f64.powi(e);
            if round(m, nd).1 > step as usize {
                e += step;
            }
            a /= 10f64.powi(e);
        }
        let (digits, int_part) = round(a, nd);
        let (int_part, dec) = digits.split_at(int_part);
        let zero = int_part.is_empty() && dec.bytes().all(|b| b == b'0');
        let has_digits = ne + nd > 0;
        if symbol && v < 0. && (!zero && has_digits || whole) {
            o.text.push('-');
        }
        let int_part = int_part.as_bytes();
        let dec = dec.as_bytes();
        let next = dec.iter().rposition(|b| *b != b'0').map_or(0, |i| i + 1);
        let (mut ie, mut id) = (0, 0);
        let mut exp_done = false;
        for (i, p) in self.p.iter().enumerate() {
            match p {
                P::Lit(l) => o.text.push_str(l),
                P::Dig(c) if i < point.min(exp) => {
                    let right = ne - ie - 1;
                    let mut put = |pos: usize, by: char| {
                        if pos < int_part.len() {
                            o.text.push(int_part[int_part.len() - 1 - pos] as char);
                        } else {
                            match by {
                                '0' => o.text.push('0'),
                                '?' => o.text.push(FIGURE_SPACE),
                                _ => return,
                            }
                        }
                        if self.thousands && separates(pos, indian) && (pos < int_part.len() || by == '0') {
                            o.text.push(cv.thousands);
                        }
                    };
                    if ie == 0 {
                        for pos in (ne..int_part.len()).rev() {
                            put(pos, '#');
                        }
                    }
                    put(right, *c);
                    ie += 1;
                }
                P::Dig(c) if i > point && i < exp => {
                    if id < next || *c == '0' {
                        o.text.push(dec[id] as char);
                    } else if *c == '?' {
                        o.text.push(FIGURE_SPACE);
                    }
                    id += 1;
                }
                P::Dig(_) => {
                    if !exp_done {
                        exp_done = true;
                        o.text.push_str(&format!("{:0w$}", e.abs(), w = exp_dig));
                    }
                }
                P::Point => {
                    if ne == 0 && !int_part.is_empty() {
                        o.text.push_str(&String::from_utf8_lossy(int_part));
                    }
                    o.text.push(cv.decimal)
                }
                P::Pct => o.text.push('%'),
                P::Exp(more) => {
                    o.text.push('E');
                    if e < 0 {
                        o.text.push('-');
                    } else if *more {
                        o.text.push('+');
                    }
                }
                P::Bar => o.text.push('/'),
                P::Text | P::General => o.text.push_str(&general(v.abs(), 11)),
                P::Fill(c) => o.fill = Some((o.text.len(), *c)),
                _ => {}
            }
        }
    }

    fn fraction(&self, v: f64, o: &mut Formatted, symbol: bool) {
        let b = self.p.iter().position(|p| *p == P::Bar).unwrap_or(0);
        let mut groups = 0;
        let mut inside = false;
        for p in &self.p[..b] {
            let d = matches!(p, P::Dig(_));
            if d && !inside {
                groups += 1;
            }
            inside = d;
        }
        let nd = self.p[b..].iter().filter(|p| matches!(p, P::Dig(_))).count();
        // Fixed denominator, and where whatever follows the fraction starts.
        let mut fixed = None;
        let mut following = self.p.iter().rposition(|p| matches!(p, P::Dig(_))).map_or(b, |i| i.max(b)) + 1;
        let mut rest = "";
        if nd == 0 {
            if let Some((i, P::Lit(l))) = self.p.iter().enumerate().skip(b + 1).find(|(_, p)| matches!(p, P::Lit(l) if !l.trim().is_empty())) {
                let t = l.trim_start();
                let k = t.bytes().take_while(u8::is_ascii_digit).count();
                fixed = t[..k].parse::<u64>().ok();
                (following, rest) = (i + 1, &t[k..]);
            }
        }
        let a = v.abs();
        let has_int_part = groups > 1;
        let mut int_part = if has_int_part { a.floor() } else { 0. };
        let f = a - int_part;
        let (mut num, den) = match fixed.filter(|d| *d > 0) {
            Some(d) => ((f * d as f64).round(), d),
            None => {
                let max = 10u64.pow(nd.clamp(1, 4) as u32) - 1;
                let mut best = (f.round(), 1, (f - f.round()).abs());
                for d in 2..=max {
                    let n = (f * d as f64).round();
                    let err = (f - n / d as f64).abs();
                    if err < best.2 - 1e-12 {
                        best = (n, d, err);
                    }
                }
                (best.0, best.1)
            }
        };
        if has_int_part && num == den as f64 {
            int_part += 1.;
            num = 0.;
        }
        if symbol && v < 0. && (int_part > 0. || num > 0.) {
            o.text.push('-');
        }
        for p in self.p.iter().take_while(|p| !matches!(p, P::Dig(_) | P::Bar)) {
            if let P::Lit(l) = p {
                o.text.push_str(l);
            }
        }
        if has_int_part && num == 0. {
            o.text.push_str(&format!("{int_part:.0}"));
        } else if has_int_part && int_part > 0. {
            o.text.push_str(&format!("{int_part:.0} {num:.0}/{den}"));
        } else {
            o.text.push_str(&format!("{num:.0}/{den}"));
        }
        o.text.push_str(rest);
        for p in self.p.iter().skip(following) {
            match p {
                P::Lit(l) => o.text.push_str(l),
                P::Fill(c) => o.fill = Some((o.text.len(), *c)),
                _ => {}
            }
        }
    }

    fn date(&self, v: f64, f1904: bool, o: &mut Formatted, symbol: bool) {
        let total = self.p.iter().any(|p| matches!(p, P::TotH(_) | P::TotM(_) | P::TotS(_)));
        // Excel has no days before 1900. With their year they are seen as LibreOffice does.
        let before = v < 0. && v > -657_435. && !f1904 && !total && self.p.iter().any(|p| matches!(p, P::Year(_)));
        if !(0. ..2958466.).contains(&v) && !total && !before || v.abs() > 1e9 {
            o.text = "########".into();
            return;
        }
        if symbol && v < 0. && !before {
            o.text.push('-');
        }
        let sub = self.p.iter().find_map(|p| if let P::SubSec(n) = p { Some((*n).min(3)) } else { None });
        let unit = 10i64.pow(3 - sub.unwrap_or(0) as u32);
        // The days before are counted from the first one that is seen well.
        const EARLY: i64 = 700_000;
        let mut ms = ((if before { v + EARLY as f64 } else { v.abs() }) * 86_400_000.).round() as i64;
        if self.p.iter().any(|p| matches!(p, P::Sec(_) | P::TotS(_))) {
            ms = (ms + unit / 2) / unit * unit;
        } else {
            ms = (ms + 500) / 1000 * 1000;
        }
        let day = ms / 86_400_000;
        let secs = ms / 1000;
        let (h, mi, s) = (secs / 3600 % 24, secs / 60 % 60, secs % 60);
        let (a, me, d, weekday) = match day - EARLY {
            // Nobody counted 29 February 1900 here, neither in the days of the week.
            n if before && n < 0 => {
                let (a, me, d, weekday) = date(n - 1, false);
                (a, me, d, (weekday + 1) % 7)
            }
            n => calendar(if before { n } else { day }, f1904),
        };
        let ap = self.p.contains(&P::AmPm);
        let w = |o: &mut Formatted, x: i64, n: usize| match u64::try_from(x) {
            Ok(x) => put_figures(&mut o.text, x, n.max(1)),
            _ => o.text.push_str(&format!("{x:0n$}")),
        };
        let cv: &Conventions = self.language.map_or_else(current, Regional::conventions);
        let days = &cv.days;
        let with_day = self.p.iter().any(|p| matches!(p, P::Day(1 | 2)));
        for p in &self.p {
            match p {
                P::Lit(l) => o.text.push_str(l),
                P::Year(n) if *n <= 2 => w(o, a % 100, 2),
                P::Year(_) => w(o, a, 4),
                P::Month(n) => match n {
                    1 | 2 => w(o, me as i64, *n),
                    3 => o.text.push_str(cv.months_short[me as usize - 1]),
                    5 => o.text.extend(cv.months[me as usize - 1].chars().take(1).flat_map(char::to_uppercase)),
                    _ => o.text.push_str(cv.month_name(me as usize - 1, with_day)),
                },
                P::Day(n) => match n {
                    1 | 2 => w(o, d as i64, *n),
                    3 => o.text.push_str(cv.days_short[weekday]),
                    _ => o.text.push_str(days[weekday]),
                },
                P::Hour(n) => w(o, if ap { (h + 11) % 12 + 1 } else { h }, (*n).min(2)),
                P::Min(n) => w(o, mi, (*n).min(2)),
                P::Sec(n) => w(o, s, (*n).min(2)),
                P::SubSec(n) => {
                    let f = format!("{:03}", ms % 1000);
                    o.text.push(current().decimal);
                    o.text.push_str(&f[..(*n).min(3)]);
                }
                P::TotH(n) => w(o, secs / 3600, (*n).min(9)),
                P::TotM(n) => w(o, secs / 60, (*n).min(9)),
                P::TotS(n) => w(o, secs, (*n).min(9)),
                P::AmPm => o.text.push_str(if h < 12 { "AM" } else { "PM" }),
                P::Bar => o.text.push('/'),
                P::Point => o.text.push('.'),
                P::Dig(c) => o.text.push(if *c == '0' { '0' } else { ' ' }),
                P::Fill(c) => o.fill = Some((o.text.len(), *c)),
                _ => {}
            }
        }
    }
}

/// Instead of the id of a built-in: the long date of the system, `[$-F800]`.
const LONG_DATE: u8 = u8::MAX;
fn says_long_date(code: &str) -> bool {
    code.get(..8).is_some_and(|c| c.eq_ignore_ascii_case("[$-F800]")) || code.get(..12).is_some_and(|c| c.eq_ignore_ascii_case("[$-X-SYSDATE"))
}
/// With the day of the week, as each language writes it.
fn long_date(c: &crate::regional::Conventions) -> String {
    match c.code.split('-').next() {
        Some("fr" | "it" | "nl") => format!("dddd {}", c.long_date),
        Some("eu") => format!("{}\", \"dddd", c.long_date),
        _ => format!("dddd\", \"{}", c.long_date),
    }
}

/// The locale-dependent built-ins of one locale, parsed once, and the long date of its system.
fn locals(r: crate::regional::Regional) -> &'static [Format] {
    use std::sync::OnceLock;
    static T: [OnceLock<Vec<Format>>; crate::regional::Regional::ALL.len()] = [const { OnceLock::new() }; crate::regional::Regional::ALL.len()];
    T[r as usize].get_or_init(|| (0..50).map(|id| crate::regional::local_builtin(id, r).unwrap_or("General").to_string()).chain([long_date(r.conventions())]).map(|c| Format::parse(&c)).collect())
}

pub fn format_value(v: f64, code: &str, f1904: bool) -> Formatted {
    Format::parse(code).number(v, f1904)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(v: f64, c: &str) -> String {
        format_value(v, c, false).text.replace(FIGURE_SPACE, " ")
    }
    /// Read in one language and seen in another, too.
    #[test]
    fn the_long_date_of_the_system_in_each_language() {
        use crate::regional::{Regional, with_regional};
        for code in ["[$-F800]dddd, mmmm dd, yyyy", "[$-x-sysdate]dddd, mmmm dd, yyyy"] {
            let f = with_regional(Regional::EsEs, || Format::parse(code));
            let of = |r: Regional| with_regional(r, || f.number(45366.6, false).text);
            assert_eq!(of(Regional::EsEs), "viernes, 15 de marzo de 2024");
            assert_eq!(of(Regional::EnUs), "Friday, March 15, 2024");
            assert_eq!(of(Regional::DeDe), "Freitag, 15. März 2024");
            assert_eq!(of(Regional::FrFr), "vendredi 15 mars 2024");
            assert_eq!(of(Regional::ItIt), "venerdì 15 marzo 2024");
            assert_eq!(of(Regional::NlNl), "vrijdag 15 maart 2024");
            assert_eq!(of(Regional::EuEs), "2024(e)ko martxoaren 15(a), ostirala");
            assert_eq!(f.local_code(), code);
            assert!(f.is_date());
        }
    }
    #[test]
    fn usual_numbers_are_rounded_like_any() {
        let mut k = 7u64;
        let mut next = || {
            k = k.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            k >> 11
        };
        let mut usual = 0;
        for i in 0..200_000 {
            let r = next();
            let v = match i % 6 {
                0 => (r % 1_000_000) as f64 / 100.,
                1 => (r % 10_000_000) as f64,
                2 => r as f64 / (1u64 << 53) as f64 * 10f64.powi((r % 20) as i32 - 3),
                3 => (r % 100_000) as f64 / 1000. + 0.0005,
                4 => 10f64.powi((r % 18) as i32 - 3) - f64::from(r as u32 % 3) * 1e-3,
                _ => f64::from_bits(10f64.powi((r % 19) as i32 - 3).to_bits() - r % 3),
            };
            let dec = (next() % 25) as usize;
            if let Some(x) = round_usual(v.abs(), dec) {
                usual += 1;
                assert_eq!(x, round_any(v, dec), "{v:?} {dec}");
            }
        }
        assert!(usual > 150_000, "{usual}");
        for (v, dec) in [(0., 0), (0., 3), (0.5, 0), (9.995, 2), (999_999_999_999_999., 0), (99_999_999_999_999.9, 0), (0.1, 1), (1., 0), (0.01, 1), (0.05, 1)] {
            assert_eq!(round(v, dec), round_any(v, dec), "{v}");
        }
    }
    #[test]
    fn numbers() {
        assert_eq!(t(1234.5, "#,##0.00"), "1.234,50");
        assert_eq!(t(0.256, "0%"), "26%");
        assert_eq!(t(1234567., "#,##0"), "1.234.567");
        assert_eq!(t(-1234567.891, "#,##0.0"), "-1.234.567,9");
        assert_eq!(t(1.005, "0.00"), "1,01");
        assert_eq!(t(999.995, "0.00"), "1000,00");
        assert_eq!(t(5., "000"), "005");
        assert_eq!(t(0., "#"), "");
        assert_eq!(t(0.5, "#.##"), ",5");
        assert_eq!(t(12345., "0,"), "12");
        assert_eq!(t(12345678., "0.0,,\"M\""), "12,3M");
        assert_eq!(t(5., "0,000"), "0.005");
        assert_eq!(t(42.1, "#,##0.00 [$€-C0A]"), "42,10 €");
        assert_eq!(t(123456789., "000-000-000"), "123-456-789");
        assert_eq!(t(-0.001, "0.00"), "0,00");
    }
    #[test]
    fn sections() {
        let f = format_value(-5., "0;[Red](0)", false);
        assert_eq!((f.text.as_str(), f.color), ("(5)", Some(0xFF0000)));
        assert_eq!(t(0., "0;-0;\"cero\""), "cero");
        assert_eq!(t(150., "[>100]\"alto\";\"bajo\""), "alto");
        assert_eq!(t(50., "[>100]\"alto\";\"bajo\""), "bajo");
        assert_eq!(Format::parse("0;0;0;\"<\"@\">\"").text("a").text, "<a>");
        let c = format_value(3., builtin(44).unwrap(), false);
        assert_eq!((c.text.as_str(), c.fill), (" 3,00 € ", Some((1, ' '))));
    }
    #[test]
    fn signs() {
        assert_eq!(t(-1234.56, "#,##0.00 \"€\";@"), "-1.234,56 €");
        assert_eq!(t(-5., "0.00;@"), "-5,00");
        assert_eq!(t(-5., "@"), "-5");
        assert_eq!(t(-5., "0;(0);0;@"), "(5)");
        assert_eq!(t(0., "0.0;-0.0;@"), "0,0");
        assert_eq!(t(-0.0625, "[h]:mm;-[h]:mm"), "-1:30");
        assert_eq!(t(-0.0625, "[h]:mm"), "-1:30");
        assert_eq!(t(-0.06, "[<0]-0.00;0.00"), "-0,06");
        assert_eq!(t(-5., "[>=1000]0,\"K\";0"), "-5");
        assert_eq!(t(-5., "[>=0]0;(0)"), "(5)");
        assert_eq!(Format::parse("0.00;@").text("a").text, "a");
        assert_eq!(t(1.25, "# ?/?\" kg\""), "1 1/4 kg");
        assert_eq!(t(-0.5, "\"x \"# ?/8"), "-x 4/8");
        assert_eq!(general(0.123456789012, 15), "0,123456789012");
        assert_eq!(general(0.1 + 0.2, 15), "0,3");
        assert_eq!(general(1234567.891, 15), "1234567,891");
        assert_eq!(general(123456789012345678., 15), "1,23456789012346E+17");
    }
    #[test]
    fn dates() {
        assert_eq!(t(45000., "dd/mm/yyyy"), "15/03/2023");
        assert_eq!(t(60., "dd/mm/yyyy"), "29/02/1900");
        assert_eq!(t(1., "dd/mm/yyyy"), "01/01/1900");
        assert_eq!(t(61., "dd/mm/yyyy"), "01/03/1900");
        assert_eq!(format_value(0., "dd/mm/yyyy", true).text, "01/01/1904");
        assert_eq!(t(45000., "dddd d \"de\" mmmm"), "miércoles 15 de marzo");
        assert_eq!(t(45000., "[$-409]ddd mmm"), "Wed Mar");
        // The names of any language that is known, by its number or by its name.
        for (tag, x) in [("407", "Mittwoch 15 März"), ("807", "Mittwoch 15 März"), ("40C", "mercredi 15 mars"), ("410", "mercoledì 15 marzo"), ("413", "woensdag 15 maart"), ("415", "środa 15 marca"), ("de-DE", "Mittwoch 15 März"), ("416", "quarta-feira 15 março"), ("456", "mércores 15 marzo"), ("80A", "miércoles 15 marzo"), ("41D", "miércoles 15 marzo"), ("1010407", "Mittwoch 15 März")] {
            assert_eq!(t(45000., &format!("[$-{tag}]dddd d mmmm")), x, "{tag}");
        }
        assert_eq!(t(45000.5, "dd/mm/yy h:mm"), "15/03/23 12:00");
        assert_eq!(t(0.75, "h:mm AM/PM"), "6:00 PM");
        assert_eq!(t(1.5, "[h]:mm:ss"), "36:00:00");
        assert_eq!(t(0.999999999, "h:mm:ss"), "0:00:00");
        assert_eq!(t(0.0000144, "mm:ss.0"), "00:01,2");
        assert_eq!(t(-1., "dd/mm"), "########");
        assert_eq!(t(-1., "h:mm"), "########");
        // As LibreOffice counts them.
        assert_eq!(t(-1., "ddd dd/mm/yyyy"), "vie 29/12/1899");
        assert_eq!(t(-1234.567, "dd/mm/yyyy hh:mm"), "12/08/1896 10:23");
        assert_eq!(t(-1234.567, "yyyy-mm-dd;-0"), "-1235");
        assert_eq!(t(-600_000., "yyyy"), "0257");
        assert_eq!(t(-700_000., "yyyy"), "########");
    }
    #[test]
    fn fractions_and_scientific() {
        assert_eq!(t(0.5, "# ?/?"), "1/2");
        assert_eq!(t(2.25, "# ?/?"), "2 1/4");
        assert_eq!(t(3., "# ?/?"), "3");
        assert_eq!(t(12345., "0.00E+00"), "1,23E+04");
        assert_eq!(t(0.00012, "0.0E+0"), "1,2E-4");
        assert_eq!(t(9.999, "0.00E+00"), "1,00E+01");
        assert_eq!(t(12345., "##0.0E+0"), "12,3E+3");
    }
    #[test]
    fn follows_locale() {
        use crate::regional::{with_regional, Regional::*};
        with_regional(EnUs, || {
            assert_eq!(t(1234.5, "#,##0.00"), "1,234.50");
            assert_eq!(t(-1234567.891, "#,##0.0"), "-1,234,567.9");
            assert_eq!(t(0.256, "0.0%"), "25.6%");
            assert_eq!((t(1.1, "General"), general(1234567.891, 15), t(12345., "0.00E+00")), ("1.1".into(), "1234567.891".into(), "1.23E+04".into()));
            assert_eq!(t(45000., "dddd d mmmm"), "Wednesday 15 March");
            // A tag fixes the names; the separators follow the locale, as in Excel.
            assert_eq!(t(45000., "[$-C0A]mmmm"), "marzo");
            assert_eq!(t(0.0000144, "mm:ss.0"), "00:01.2");
            // Built-ins that depend on the locale: short date and currency.
            let (date, currency) = (Format::builtin(14), Format::builtin(7));
            assert_eq!((date.number(46387., false).text, currency.number(-1200.5, false).text), ("12/31/2026".into(), "($1,200.50)".into()));
            assert_eq!(date.local_code(), "m/d/yyyy");
            // A code written in the file is not a built-in: kept as it is.
            assert_eq!(t(46387., "dd/mm/yyyy"), "31/12/2026");
        });
        with_regional(EnGb, || assert_eq!((Format::builtin(14).number(46387., false).text, Format::builtin(8).number(3., false).text), ("31/12/2026".into(), "£3.00".into())));
        let date = Format::builtin(14);
        assert_eq!((date.number(46387., false).text, date.local_code(), date.code()), ("31/12/2026".into(), "dd/mm/yyyy", "dd/mm/yyyy"));
        assert_eq!(Format::builtin(4).number(1234.5, false).text, "1.234,50");
    }
    #[test]
    fn lakhs_and_crores() {
        use crate::regional::{with_regional, Regional::*};
        let v = 123456789.5;
        with_regional(EnIn, || {
            for (n, r) in [(0., "0"), (999., "999"), (1000., "1,000"), (99999., "99,999"), (100000., "1,00,000"), (1234567., "12,34,567"), (-12345678., "-1,23,45,678")] {
                assert_eq!(t(n, "#,##0"), r);
            }
            assert_eq!(t(v, "#,##0.00"), "12,34,56,789.50");
            assert_eq!(t(12., "0,000,000"), "00,00,012");
            assert_eq!(Format::builtin(7).number(v, false).text, "₹12,34,56,789.50");
            assert_eq!(t(v, "0.00"), "123456789.50");
            // The code's own language wins; a currency's does not count.
            assert_eq!((t(v, "[$-409]#,##0"), t(v, "[$€-407]#,##0")), ("123,456,790".into(), "€12,34,56,790".into()));
        });
        with_regional(EnUs, || {
            for c in ["#,##,##0", "##,##,##0", "[$-4009]#,##0", "[$-4000439]#,##0", "[$-en-IN]#,##0", "[$-hi-IN]#,##,##0", "[$-409]#,##,##0"] {
                assert_eq!(t(v, c), "12,34,56,790", "{c}");
            }
            assert_eq!(t(-1234567., "[$₹-4009]#,##,##0.00;[Red]-[$₹-4009]#,##,##0.00"), "-₹12,34,567.00");
            assert_eq!(t(1234567890., "#,##,##0,"), "12,34,568");
            for c in ["#,##0", "#,###,##0", "[$₹-4009]#,##0", "##,##0", "#,##0.0,,", "[$-IN]#,##0", "[$-ñ-IN]#,##0"] {
                assert!(!Format::parse(c).s[0].indian.unwrap_or(false), "{c}");
            }
        });
        assert_eq!(t(v, "#,##,##0.00"), "12.34.56.789,50");
    }
    #[test]
    fn general_and_rare() {
        assert_eq!(t(1.1, "General"), "1,1");
        assert_eq!(t(-3., "General"), "-3");
        assert_eq!(t(0.1 + 0.2, "General"), "0,3");
        assert_eq!(t(123456789012., "General"), "1,23457E+11");
        assert_eq!(t(1. / 3., "General"), "0,333333333");
        assert!(Format::parse("xyz").unknown);
        for c in ["", "[", "\"", "\\", "*", "_", ";;;", "[$", "[h", "E+", "/", "0/0", "?/", "[<]0", ".", ",", "0E+", "#.#E+#"] {
            for v in [0., -1.5, 1e300, -1e300, 1e-300, f64::NAN, f64::INFINITY] {
                let f = Format::parse(c);
                f.number(v, false);
                f.text("ñ");
            }
        }
    }
}
