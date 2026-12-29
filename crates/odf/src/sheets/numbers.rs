//! Number formats: ODF data styles (`number:*-style`) ↔ Excel codes.
use ooxml::light_sort::LightSort as _;
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::HashMap;

mod blanks;
pub mod whole;
pub use blanks::{code, style};
use blanks::BLANK;

/// Most common languages: (language, country, Windows LCID).
const LOCALES: &[(&str, &str, u32)] = &[
    ("es", "ES", 0x0C0A),
    ("es", "MX", 0x080A),
    ("es", "AR", 0x2C0A),
    ("es", "CO", 0x240A),
    ("es", "CL", 0x340A),
    ("es", "US", 0x540A),
    ("ca", "ES", 0x0403),
    ("gl", "ES", 0x0456),
    ("eu", "ES", 0x042D),
    ("en", "US", 0x0409),
    ("en", "GB", 0x0809),
    ("de", "DE", 0x0407),
    ("fr", "FR", 0x040C),
    ("it", "IT", 0x0410),
    ("pt", "PT", 0x0816),
    ("pt", "BR", 0x0416),
    ("ja", "JP", 0x0411),
    ("zh", "CN", 0x0804),
    ("en", "IN", 0x4009),
    ("hi", "IN", 0x0439),
    ("bn", "IN", 0x0445),
    ("pa", "IN", 0x0446),
    ("gu", "IN", 0x0447),
    ("or", "IN", 0x0448),
    ("ta", "IN", 0x0449),
    ("te", "IN", 0x044A),
    ("kn", "IN", 0x044B),
    ("ml", "IN", 0x044C),
    ("as", "IN", 0x044D),
    ("mr", "IN", 0x044E),
    ("sa", "IN", 0x044F),
    ("kok", "IN", 0x0457),
    ("es", "PE", 0x280A),
    ("es", "VE", 0x200A),
    ("es", "UY", 0x380A),
    ("es", "EC", 0x300A),
    ("en", "CA", 0x1009),
    ("en", "AU", 0x0C09),
    ("en", "NZ", 0x1409),
    ("en", "IE", 0x1809),
    ("en", "ZA", 0x1C09),
    ("de", "AT", 0x0C07),
    ("de", "CH", 0x0807),
    ("fr", "BE", 0x080C),
    ("fr", "CA", 0x0C0C),
    ("fr", "CH", 0x100C),
    ("it", "CH", 0x0810),
    ("nl", "NL", 0x0413),
    ("nl", "BE", 0x0813),
    ("sv", "SE", 0x041D),
    ("da", "DK", 0x0406),
    ("nb", "NO", 0x0414),
    ("nn", "NO", 0x0814),
    ("fi", "FI", 0x040B),
    ("is", "IS", 0x040F),
    ("pl", "PL", 0x0415),
    ("cs", "CZ", 0x0405),
    ("sk", "SK", 0x041B),
    ("sl", "SI", 0x0424),
    ("hr", "HR", 0x041A),
    ("hu", "HU", 0x040E),
    ("ro", "RO", 0x0418),
    ("bg", "BG", 0x0402),
    ("ru", "RU", 0x0419),
    ("uk", "UA", 0x0422),
    ("el", "GR", 0x0408),
    ("tr", "TR", 0x041F),
    ("lt", "LT", 0x0427),
    ("lv", "LV", 0x0426),
    ("et", "EE", 0x0425),
    ("he", "IL", 0x040D),
    ("ar", "SA", 0x0401),
    ("ar", "EG", 0x0C01),
    ("fa", "IR", 0x0429),
    ("ko", "KR", 0x0412),
    ("zh", "TW", 0x0404),
    ("th", "TH", 0x041E),
    ("vi", "VN", 0x042A),
    ("id", "ID", 0x0421),
];

/// Excel code for an ODF data style; `None` if it is the general one.
pub fn to_excel(name: &str, styles: &HashMap<String, Node>) -> Option<String> {
    let n = styles.get(name)?;
    let maps: Vec<(String, String)> = n
        .all_items("map")
        .filter_map(|m| Some((m.attr("condition")?.replace(' ', ""), m.attr("apply-style-name")?.to_string())))
        .take(3)
        .collect();
    let custom = section(n);
    if maps.is_empty() {
        // Alone, a code with nothing would be the general one.
        return custom.map(|c| if c.is_empty() { "\"\"".into() } else { c }).filter(|c| c != "General");
    }
    let another = |k: &str| styles.get(k).and_then(section).unwrap_or_else(|| "General".into());
    let cond = |c: &str| c.strip_prefix("value()").map(String::from);
    let custom = custom.unwrap_or_else(|| "General".into());
    let cs: Vec<String> = maps.iter().filter_map(|m| cond(&m.0)).collect();
    if cs.len() != maps.len() {
        return Some(custom);
    }
    let code = match cs.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..] {
        // What Calc writes for "positive;negative" and "positive;negative;zero".
        [">=0"] | [">0"] => format!("{};{}", another(&maps[0].1), custom),
        [">0", "<0"] => format!("{};{};{}", another(&maps[0].1), another(&maps[1].1), custom),
        // The style itself is that of texts.
        [">0", "<0", "=0"] => format!("{};{};{};{}", another(&maps[0].1), another(&maps[1].1), another(&maps[2].1), custom),
        _ => {
            let mut v: Vec<String> = maps.iter().zip(&cs).take(2).map(|(m, c)| format!("[{c}]{}", another(&m.1))).collect();
            v.push(custom);
            v.join(";")
        }
    };
    Some(code)
}

/// What a data style says when its date has the order of the country where it is seen.
const OF_SYSTEM: &str = " number:automatic-order=\"true\"";

/// The data style `x` of a built-in format, marked if it is one of the dates that change with the
/// country, so that other programs also write it as there.
pub fn of_system(id: u32, x: String) -> String {
    match x.find('>') {
        // LibreOffice only takes it for that of the country with two figures for the day and the month.
        Some(i) if matches!(id, 14 | 22) && x.starts_with("<number:date-style") => {
            let rest = x[i..].replace("<number:day/>", "<number:day number:style=\"long\"/>").replace("<number:month/>", "<number:month number:style=\"long\"/>");
            format!("{}{OF_SYSTEM}{rest}", &x[..i])
        }
        _ => x,
    }
}

/// The built-in format of a short date marked so, alone (14) or with its hour (22).
pub fn system_date(n: &Node) -> Option<u32> {
    let own = n.attr("number:language").is_some() || n.attr("number:format-source").is_some();
    if !n.is("date-style") || own || n.attr("number:automatic-order") != Some("true") {
        return None;
    }
    let mut seen = String::new();
    for p in &n.children {
        let long = p.attr("number:style") == Some("long");
        match &*p.name {
            "text" => {}
            "day" => seen.push('d'),
            "month" if p.attr("number:textual") != Some("true") => seen.push('m'),
            "year" if long => seen.push('y'),
            // With two figures it is a chosen one, that LibreOffice also marks.
            "hours" if !long => seen.push('h'),
            "minutes" => seen.push('n'),
            _ => return None,
        }
    }
    match seen.as_str() {
        "dmy" | "mdy" | "ymd" => Some(14),
        "dmyhn" | "mdyhn" | "ymdhn" => Some(22),
        _ => None,
    }
}

fn color_excel(c: &str) -> Option<&'static str> {
    let c = ooxml::theme::hex(c)?;
    let (r, g, b) = ((c >> 16) as i32, (c >> 8 & 255) as i32, (c & 255) as i32);
    let colors = [
        ("Black", 0, 0, 0),
        ("White", 255, 255, 255),
        ("Red", 255, 0, 0),
        ("Green", 0, 255, 0),
        ("Blue", 0, 0, 255),
        ("Yellow", 255, 255, 0),
        ("Magenta", 255, 0, 255),
        ("Cyan", 0, 255, 255),
    ];
    colors.iter().min_by_key(|x| (x.1 - r).pow(2) + (x.2 - g).pow(2) + (x.3 - b).pow(2)).map(|x| x.0)
}

/// Literal text in an Excel code.
fn literal(t: &str, o: &mut String, pct: bool, date: bool) {
    let mut letters = t.chars();
    while let Some(ch) = letters.next() {
        match ch {
            BLANK => {
                // A quote would join those of the texts around.
                let c = letters.next().filter(|c| *c != '"');
                o.extend(c.map_or([' ', ' '], |c| ['_', c]).into_iter().take(1 + usize::from(c.is_some())));
            }
            '%' if pct => o.push('%'),
            '/' if date => o.push('/'),
            ' ' | '-' | '(' | ')' | ':' | '+' | '$' | '€' | '£' | '¥' => o.push(ch),
            '"' => o.push_str("\\\""),
            _ => {
                o.push('"');
                o.push(ch);
                o.push('"');
            }
        }
    }
    // Consecutive quotes: "a""b" is read as two pieces; they are joined.
    let together = o.replace("\"\"", "");
    *o = together;
}

/// Code of a language and country in Excel's tags.
fn lcid(language: Option<&str>, country: Option<&str>) -> Option<u32> {
    LOCALES.iter().find(|l| Some(l.0) == language && Some(l.1) == country).map(|l| l.2)
}

fn whole(min: usize, groups: bool) -> String {
    if !groups {
        return if min == 0 { "#".into() } else { "0".repeat(min) };
    }
    let mut s = "#".repeat(4usize.saturating_sub(min)) + &"0".repeat(min);
    let k = s.len() - 3;
    s.insert(k, ',');
    s
}

/// The integer part `e` with at least `min` digits, its thousands grouped again (`Some`: whether
/// as in India): `#,##0` as `#,##,##0`.
fn widen(e: &str, min: usize, groups: Option<bool>) -> String {
    let digits: Vec<char> = e.chars().filter(|c| *c != ',').collect();
    let n = digits.len().max(min);
    let mut s = String::new();
    for i in 0..n {
        s.push(if i < n - digits.len() { '#' } else { digits[i + digits.len() - n] });
        if groups.is_some_and(|indian| ooxml::regional::separates(n - 1 - i, indian)) {
            s.push(',');
        }
    }
    s
}

fn section(n: &Node) -> Option<String> {
    let kind = &*n.name;
    if kind == "boolean-style" {
        return Some("General".into());
    }
    let mut o = String::new();
    if let Some(c) = n.child("text-properties").and_then(|t| t.attr("color")).and_then(color_excel) {
        o.push_str(&format!("[{c}]"));
    }
    let pct = kind == "percentage-style";
    let date = kind == "date-style" || kind == "time-style";
    let no_cap = n.attr("truncate-on-overflow") == Some("false");
    // ODF has no sizes for the groups: a style of India has its thousands in lakhs and crores.
    // Excel takes one locale per section, so with that of a currency the code alone says it.
    let indian = n.attr("country") == Some("IN") && n.children.iter().any(|h| &*h.name == "number" && h.attr("grouping") == Some("true"));
    if indian && !n.children.iter().any(|h| &*h.name == "currency-symbol" && lcid(h.attr("language"), h.attr("country")).is_some()) {
        o.push_str(&format!("[$-{:X}]", lcid(n.attr("language"), Some("IN")).unwrap_or(0x4009)));
    }
    // The names of months and days are in the language of the style.
    let named = |h: &Node| &*h.name == "day-of-week" || (&*h.name == "month" && h.attr("textual") == Some("true"));
    if let (true, Some(l)) = (date && n.children.iter().any(named), lcid(n.attr("language"), n.attr("country"))) {
        o.push_str(&format!("[$-{l:X}]"));
    }
    let mut hours_seen = false;
    let mut found_any = false;
    for h in &n.children {
        let num = |k: &str| h.num::<usize>(k);
        let len = h.attr("style") == Some("long");
        match &*h.name {
            "number" => {
                // Without decimals given, as many as the number has.
                let bare = ["decimal-places", "grouping", "display-factor"].iter().all(|k| h.attr(k).is_none()) && h.children.is_empty();
                if bare && !pct && !date && num("min-integer-digits").unwrap_or(1) <= 1 {
                    o.push_str("General");
                    found_any = true;
                    continue;
                }
                let d = num("decimal-places").unwrap_or(0).min(30);
                // Before there was a least number of them, an empty replacement said that none is needed.
                let least = if h.attr("decimal-replacement") == Some("") { 0 } else { d };
                let m = num("min-decimal-places").unwrap_or(least).min(d);
                let mut e = whole(num("min-integer-digits").unwrap_or(1).min(30), h.attr("grouping") == Some("true"));
                // Those of the integer part that are blank instead of a zero.
                let blank = num("max-blank-integer-digits").unwrap_or(0).min(30);
                if blank > 0 {
                    e = e.chars().scan(0, |n, c| { let q = c == '0' && *n < blank; *n += usize::from(q); Some(if q { '?' } else { c }) }).collect();
                }
                // Text placed among the digits (`number:embedded-text`).
                let mut embedded: Vec<(usize, String)> =
                    h.all_items("embedded-text").filter_map(|t| Some((t.num::<usize>("position")?, blanks::read(t)))).collect();
                embedded.light_sort_by_key(|x| std::cmp::Reverse(x.0));
                embedded.retain(|x| x.0 <= 30);
                // The first text has a digit before it: what does not fit goes there, not after it.
                let groups = (h.attr("grouping") == Some("true")).then_some(indian);
                if indian || !embedded.is_empty() {
                    e = widen(&e, embedded.first().map_or(0, |x| x.0 + 1).max(if indian { 6 } else { 0 }), groups);
                }
                for (p, t) in embedded {
                    let digits = e.chars().filter(|c| matches!(c, '0' | '#' | '?')).count();
                    if p <= digits {
                        // Position counting digits from the right.
                        let mut views = 0;
                        let mut cut = 0;
                        for (i, c) in e.char_indices().rev() {
                            if matches!(c, '0' | '#' | '?') {
                                views += 1;
                            }
                            if views == p {
                                cut = i;
                                break;
                            }
                        }
                        let mut l = String::new();
                        literal(&t, &mut l, false, false);
                        // A separator only counts between digits; where it goes is drawn all the same.
                        if e[..cut].ends_with(',') {
                            cut -= 1;
                            e.remove(cut);
                        }
                        e.insert_str(cut, &l);
                    }
                }
                o.push_str(&e);
                if d > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(m));
                    o.push_str(&if h.attr("decimal-replacement") == Some(" ") { "?" } else { "#" }.repeat(d - m));
                }
                match h.num::<f64>("display-factor") {
                    Some(f) if (f - 1000.).abs() < 0.5 => o.push(','),
                    Some(f) if (f - 1e6).abs() < 0.5 => o.push_str(",,"),
                    _ => {}
                }
                found_any = true;
            }
            "scientific-number" => {
                let d = num("decimal-places").unwrap_or(0).min(30);
                let min = num("min-integer-digits").unwrap_or(1).clamp(1, 30);
                // The exponent goes in steps: `##0.0E+0`.
                o.push_str(&"#".repeat(num("exponent-interval").unwrap_or(1).min(30).saturating_sub(min)));
                o.push_str(&"0".repeat(min));
                if d > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(d));
                }
                o.push_str(if h.attr("forced-exponent-sign") == Some("false") { "E-" } else { "E+" });
                o.push_str(&"0".repeat(num("min-exponent-digits").unwrap_or(2).clamp(1, 5)));
                found_any = true;
            }
            "fraction" => {
                if let Some(e) = num("min-integer-digits") {
                    o.push_str(if e == 0 { "#" } else { "0" });
                    o.push(' ');
                }
                o.push_str(&"?".repeat(num("min-numerator-digits").unwrap_or(1).clamp(1, 5)));
                o.push('/');
                match num("denominator-value") {
                    Some(v) if v > 0 => o.push_str(&v.to_string()),
                    _ => o.push_str(&"?".repeat(num("min-denominator-digits").unwrap_or(1).clamp(1, 5))),
                }
                found_any = true;
            }
            "text" => literal(&blanks::read(h), &mut o, pct, date),
            "currency-symbol" => {
                let s = h.text.trim();
                let lcid = lcid(h.attr("language"), h.attr("country")).map(|l| format!("-{l:X}")).unwrap_or_default();
                if s.is_empty() && lcid.is_empty() {
                    continue;
                }
                o.push_str(&format!("[${}{lcid}]", s.replace(']', "")));
            }
            "text-content" => {
                o.push('@');
                found_any = true;
            }
            "fill-character" => {
                if let Some(c) = h.text.chars().next() {
                    o.push('*');
                    o.push(c);
                }
            }
            "day" => o.push_str(if len { "dd" } else { "d" }),
            "month" => o.push_str(match (h.attr("textual") == Some("true"), len) {
                (true, true) => "mmmm",
                (true, false) => "mmm",
                (false, true) => "mm",
                (false, false) => "m",
            }),
            "year" => o.push_str(if len { "yyyy" } else { "yy" }),
            "day-of-week" => o.push_str(if len { "dddd" } else { "ddd" }),
            "hours" => {
                let t = if len { "hh" } else { "h" };
                if no_cap && !hours_seen {
                    o.push_str(&format!("[{t}]"));
                } else {
                    o.push_str(t);
                }
                hours_seen = true;
            }
            "minutes" => {
                let t = if len { "mm" } else { "m" };
                if no_cap && !hours_seen {
                    o.push_str(&format!("[{t}]"));
                    hours_seen = true;
                } else {
                    o.push_str(t);
                }
            }
            "seconds" => {
                let t = if len { "ss" } else { "s" };
                if no_cap && !hours_seen {
                    o.push_str(&format!("[{t}]"));
                    hours_seen = true;
                } else {
                    o.push_str(t);
                }
                let d = num("decimal-places").unwrap_or(0).min(3);
                if d > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(d));
                }
            }
            "am-pm" => o.push_str("AM/PM"),
            _ => {}
        }
        if date {
            found_any = true;
        }
    }
    // Of a day it only says its quarter, its week or its era: without anything of Excel, it would not be seen.
    let of_a_day = |h: &Node| matches!(&*h.name, "quarter" | "week-of-year" | "era");
    if kind == "date-style" && n.children.iter().any(of_a_day) && n.children.iter().all(|h| of_a_day(h) || matches!(&*h.name, "text" | "text-properties")) {
        return Some("yyyy\\-mm\\-dd".into());
    }
    if !found_any {
        // Only text: the number is not shown, as in ODF. An empty one says that nothing is.
        if o.is_empty() && n.child("text").is_none() {
            return None;
        }
    }
    Some(o)
}

/// What is known about an Excel code, to choose the ODF value type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Class {
    Number,
    Percent,
    Currency,
    Date,
    Hour,
    Text,
}

/// A piece of a section of an Excel code.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Lit(String),
    /// `places`: all the digits of the integer part, 0 for General. `blank`: those of the integer
    /// part that leave their room when they are not there (`?`), and whether the decimals do.
    Digits { int_part: usize, places: usize, groups: bool, dec: usize, min_dec: usize, factor: u32, blank: (usize, bool) },
    /// `step`: the exponent is a multiple of it. `minus`: it only has a sign below zero (`E-`).
    Scientific { int_part: usize, step: usize, dec: usize, exp: usize, minus: bool },
    Fraction { int_part: Option<usize>, num: usize, den: Result<u32, usize> },
    Currency(String, Option<u32>),
    Date(&'static str, bool),
    Seconds(usize),
    AmPm,
    At,
    Fill(char),
}

struct Section {
    color: Option<&'static str>,
    cond: Option<String>,
    pieces: Vec<Piece>,
    pct: bool,
    elapsed_hours: bool,
    /// Language of India whose thousands it has, by its tag or by how the digits are grouped.
    indian: Option<u32>,
    /// Language of the names of its months and days.
    language: Option<u32>,
    /// The long date of the system (`[$-F800]`).
    system: bool,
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

fn parse_section(s: &str) -> Section {
    let mut x = Section { color: None, cond: None, pieces: vec![], pct: false, elapsed_hours: false, indian: None, language: None, system: false };
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut lit = String::new();
    let flush_literal = |lit: &mut String, p: &mut Vec<Piece>| {
        if !lit.is_empty() {
            p.push(Piece::Lit(std::mem::take(lit)));
        }
    };
    // To tell minutes from months.
    let mut after_hour = false;
    while i < c.len() {
        let ch = c[i];
        match ch {
            '"' => {
                let mut j = i + 1;
                while j < c.len() && c[j] != '"' {
                    lit.push(c[j]);
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            '\\' => {
                if let Some(n) = c.get(i + 1) {
                    lit.push(*n);
                }
                i += 2;
                continue;
            }
            BLANK => {}
            '_' => {
                if let Some(n) = c.get(i + 1).filter(|n| **n != BLANK) {
                    lit.extend([BLANK, *n]);
                }
                i += 2;
                continue;
            }
            '*' => {
                flush_literal(&mut lit, &mut x.pieces);
                if let Some(n) = c.get(i + 1) {
                    x.pieces.push(Piece::Fill(*n));
                }
                i += 2;
                continue;
            }
            '[' => {
                let j = c[i..].iter().position(|&k| k == ']').map_or(c.len(), |p| i + p);
                let inside: String = c[i + 1..j.min(c.len())].iter().collect();
                let l = inside.to_ascii_lowercase();
                if let Some(m) = inside.strip_prefix('$') {
                    let (symbol, loc) = m.split_once('-').unwrap_or((m, ""));
                    let lcid = u32::from_str_radix(loc.trim(), 16).ok().map(|v| v & 0xFFFF);
                    if !symbol.is_empty() {
                        flush_literal(&mut lit, &mut x.pieces);
                        x.pieces.push(Piece::Currency(symbol.into(), lcid));
                    } else if ooxml::format::indian_locale(loc) {
                        x.indian = Some(lcid.unwrap_or(0x4009));
                    } else if lcid == Some(0xF800) || loc.eq_ignore_ascii_case("x-sysdate") {
                        x.system = true;
                    } else if lcid == Some(0xF400) || loc.eq_ignore_ascii_case("x-systime") {
                        // The time of the system: ODF can only say one, that seen here.
                        return parse_section("h:mm:ss");
                    } else {
                        x.language = lcid.or_else(|| loc.split_once('-').and_then(|(l, c)| self::lcid(Some(l), Some(c))));
                    }
                } else if matches!(l.as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    flush_literal(&mut lit, &mut x.pieces);
                    x.elapsed_hours = true;
                    let t = match &l[..1] {
                        "h" => ("hh", "h"),
                        "m" => ("min2", "min1"),
                        _ => ("ss", "s"),
                    };
                    if t.0 == "ss" {
                        x.pieces.push(Piece::Seconds(0));
                    } else {
                        x.pieces.push(Piece::Date(if l.len() > 1 { t.0 } else { t.1 }, true));
                    }
                    after_hour = true;
                } else if l.starts_with(['<', '>', '=']) {
                    x.cond = Some(inside.clone());
                } else if let Some(k) = ["black", "white", "red", "green", "blue", "yellow", "magenta", "cyan"].iter().position(|k| *k == l) {
                    x.color = Some(["Black", "White", "Red", "Green", "Blue", "Yellow", "Magenta", "Cyan"][k]);
                } else if let Some(n) = l.strip_prefix("color") {
                    x.color = match n.trim() {
                        "3" => Some("Red"),
                        "5" => Some("Blue"),
                        "10" => Some("Green"),
                        _ => Some("Black"),
                    };
                }
                i = j + 1;
                continue;
            }
            '@' => {
                flush_literal(&mut lit, &mut x.pieces);
                x.pieces.push(Piece::At);
            }
            '%' => {
                x.pct = true;
                lit.push('%');
            }
            '0' | '#' | '?' | '.' | ',' => {
                // A block of digits: integer, decimals, exponent or fraction.
                let begin = i;
                let mut j = i;
                while j < c.len() && matches!(c[j], '0' | '#' | '?' | '.' | ',' | '/' | 'E' | 'e' | '+' | '-' | ' ' | '1'..='9') {
                    if matches!(c[j], 'E' | 'e') && !matches!(c.get(j + 1), Some('+' | '-')) {
                        break;
                    }
                    if matches!(c[j], '+' | '-') && !matches!(c.get(j.wrapping_sub(1)), Some('E' | 'e')) {
                        break;
                    }
                    if c[j] == ' ' && !(c[j + 1..].iter().take_while(|k| matches!(k, '#' | '0' | '?' | '1'..='9')).count() > 0 && c[j + 1..].contains(&'/')) {
                        break;
                    }
                    j += 1;
                }
                if c[begin..j].iter().all(|k| matches!(k, '.' | ',')) {
                    lit.extend(&c[begin..j]);
                    i = j;
                    continue;
                }
                flush_literal(&mut lit, &mut x.pieces);
                let b: String = c[begin..j].iter().collect();
                x.pieces.push(block(&b));
                if ooxml::format::indian_groups(b.split('.').next().unwrap_or("")) {
                    x.indian = x.indian.or(Some(0x4009));
                }
                i = j;
                continue;
            }
            _ => {
                let l = ch.to_ascii_lowercase();
                if matches!(l, 'y' | 'd' | 'h' | 's' | 'm' | 'e' | 'b' | 'g') || (l == 'a' && (c[i..].starts_with(&['A', 'M']) || c[i..].starts_with(&['a', 'm']) || c[i..].starts_with(&['A', '/']) || c[i..].starts_with(&['a', '/']))) {
                    let rep = c[i..].iter().take_while(|k| k.to_ascii_lowercase() == l).count();
                    if l == 'g' && c[i..].iter().collect::<String>().to_ascii_lowercase().starts_with("general") {
                        flush_literal(&mut lit, &mut x.pieces);
                        x.pieces.push(Piece::Digits { int_part: 1, places: 0, groups: false, dec: 0, min_dec: 0, factor: 0, blank: (0, false) });
                        i += 7;
                        continue;
                    }
                    if l == 'a' {
                        flush_literal(&mut lit, &mut x.pieces);
                        x.pieces.push(Piece::AmPm);
                        let s: String = c[i..].iter().take(5).collect();
                        i += if s.to_ascii_uppercase() == "AM/PM" { 5 } else { 3 };
                        continue;
                    }
                    if matches!(l, 'b' | 'g') {
                        lit.push(ch);
                        i += 1;
                        continue;
                    }
                    flush_literal(&mut lit, &mut x.pieces);
                    let p = match l {
                        'y' | 'e' => Piece::Date(if rep > 2 || l == 'e' { "yyyy" } else { "yy" }, false),
                        'd' => Piece::Date(["d", "dd", "ddd", "dddd"][rep.clamp(1, 4) - 1], false),
                        'h' => {
                            after_hour = true;
                            Piece::Date(if rep > 1 { "hh" } else { "h" }, false)
                        }
                        's' => {
                            // Tenths: `ss.00`.
                            let mut d = 0;
                            if c.get(i + rep) == Some(&'.') {
                                d = c[i + rep + 1..].iter().take_while(|k| **k == '0').count();
                            }
                            x.pieces.push(Piece::Seconds(d));
                            i += rep + if d > 0 { d + 1 } else { 0 };
                            continue;
                        }
                        _ => {
                            if after_hour || c[i + rep..].iter().find(|k| k.is_ascii_alphabetic()).is_some_and(|k| k.eq_ignore_ascii_case(&'s')) {
                                Piece::Date(if rep > 1 { "min2" } else { "min1" }, false)
                            } else {
                                Piece::Date(["m", "mm", "mmm", "mmmm", "mmmmm"][rep.clamp(1, 5) - 1], false)
                            }
                        }
                    };
                    if !matches!(l, 'h' | 'm') {
                        after_hour = false;
                    }
                    x.pieces.push(p);
                    i += rep;
                    continue;
                }
                lit.push(ch);
            }
        }
        i += 1;
    }
    flush_literal(&mut lit, &mut x.pieces);
    x
}

fn block(b: &str) -> Piece {
    let count = |s: &str| s.chars().filter(|k| matches!(k, '0' | '#' | '?')).count();
    let zeros = |s: &str| s.chars().filter(|k| *k == '0').count();
    if let Some(p) = b.find(['E', 'e']) {
        let (m, e) = (&b[..p], &b[p + 2..]);
        let (int_part, dec) = m.split_once('.').unwrap_or((m, ""));
        return Piece::Scientific { int_part: zeros(int_part).max(1), step: count(int_part).max(1), dec: count(dec), exp: count(e).max(1), minus: b[p + 1..].starts_with('-') };
    }
    if let Some((left, den)) = b.split_once('/') {
        let (int_part, num) = match left.trim().rsplit_once(' ') {
            Some((e, n)) => (Some(zeros(e)), n),
            None => (None, left.trim()),
        };
        let den = den.trim();
        let den = match den.parse::<u32>() {
            Ok(v) if v > 0 => Ok(v),
            _ => Err(count(den).max(1)),
        };
        return Piece::Fraction { int_part, num: count(num).max(1), den };
    }
    let factor = b.len() - b.trim_end_matches(',').len();
    let b = b.trim_end_matches(',');
    let (int_part, dec) = b.split_once('.').unwrap_or((b, ""));
    Piece::Digits { int_part: zeros(int_part), places: count(int_part), groups: int_part.contains(','), dec: count(dec), min_dec: zeros(dec), factor: factor as u32, blank: (int_part.matches('?').count(), dec.ends_with('?')) }
}

impl Section {
    fn class(&self) -> Class {
        let mut date = false;
        let mut time = false;
        for p in &self.pieces {
            match p {
                Piece::Date(t, _) => {
                    if t.starts_with('h') || t.starts_with("min") {
                        time = true;
                    } else {
                        date = true;
                    }
                }
                Piece::Seconds(_) | Piece::AmPm => time = true,
                Piece::At => return Class::Text,
                Piece::Currency(..) => return Class::Currency,
                _ => {}
            }
        }
        if date {
            Class::Date
        } else if time {
            Class::Hour
        } else if self.pct {
            Class::Percent
        } else if self.pieces.iter().any(|p| matches!(p, Piece::Lit(l) if blanks::seen(l).contains(['€', '$', '£', '¥']))) {
            Class::Currency
        } else {
            Class::Number
        }
    }
}

/// Longest Excel code converted: Excel takes 255 characters, and some steps of the parser
/// look ahead through the rest of the code (seconds for a megabyte-long one).
const MAX_CODE: usize = 1024;

/// Value kind of an Excel code (to choose the `office:value-type`).
pub fn class(code: &str) -> Class {
    if code.len() > MAX_CODE {
        return Class::Number;
    }
    let s = split(code);
    parse_section(s.first().map_or("", |s| s.as_str())).class()
}

/// ODF data style for an Excel code: the XML of one or more elements, the main one
/// named `name`. `None` if it is the general one.
pub fn to_odf(name: &str, code: &str) -> Option<String> {
    let code = code.trim();
    // Longer than Excel allows: written as the general format.
    if code.is_empty() || code.eq_ignore_ascii_case("general") || code.len() > MAX_CODE {
        return None;
    }
    let mut secs: Vec<Section> = split(code).iter().map(|s| parse_section(s)).collect();
    for s in &mut secs {
        // With only a colour or a condition, the number is shown as it is.
        if s.pieces.is_empty() && (s.color.is_some() || s.cond.is_some()) {
            s.pieces.push(Piece::Digits { int_part: 1, places: 0, groups: false, dec: 0, min_dec: 0, factor: 0, blank: (0, false) });
        }
    }
    // In the section of zero the digits that leave their room are never there.
    if secs.iter().all(|s| s.cond.is_none()) {
        for p in secs.iter_mut().skip(2).take(1).flat_map(|s| &mut s.pieces) {
            if let Piece::Digits { int_part: 0, places, dec: 0, blank: (n, _), .. } = p {
                if *n > 0 && *n == *places {
                    *p = Piece::Lit([BLANK, '0'].iter().collect::<String>().repeat(*n));
                }
            }
        }
    }
    let explicit = secs.iter().any(|s| s.cond.is_some());
    // The fourth section is for text: the main style is that of texts, and links the other three.
    if explicit || secs.get(3).is_some_and(|s| s.class() != Class::Text && !s.pieces.is_empty()) {
        secs.truncate(3);
    }
    secs.truncate(4);
    let mut o = String::new();
    let n = secs.len();
    if n == 1 {
        write_style(&mut o, name, &secs[0], &[]);
        return Some(o);
    }
    // The first sections go separately, and the last one is the main one and links them.
    let mut maps = vec![];
    for (k, s) in secs[..n - 1].iter().enumerate() {
        let sub = format!("{name}P{k}");
        let cond = match (&s.cond, k, n, explicit) {
            (Some(c), ..) => format!("value(){c}"),
            (None, 0, 2, _) => "value()>=0".into(),
            (None, 0, _, _) => "value()>0".into(),
            (None, 1, _, _) => "value()<0".into(),
            (None, 2, _, _) => "value()=0".into(),
            _ => continue,
        };
        // Excel shows the absolute value in the negative section.
        write_style(&mut o, &sub, s, &[]);
        maps.push((cond, sub));
    }
    let last = &secs[n - 1];
    // An empty fourth section hides the texts.
    write_style(&mut o, name, last, &maps);
    Some(o)
}

fn lang(lcid: u32) -> Option<(&'static str, &'static str)> {
    LOCALES.iter().find(|l| l.2 == lcid).map(|l| (l.0, l.1))
}

/// Digits with text among them (`000\-00`, `##\,##\,##0`) as a single number and the texts, each
/// with how many digits it has to its right. `None` if there is nothing among the digits.
fn embedded(p: &[Piece]) -> Option<(Piece, Vec<(usize, &str)>, usize)> {
    let mut texts: Vec<(usize, &str)> = vec![];
    let Some(&Piece::Digits { mut int_part, mut places, mut groups, mut dec, mut min_dec, mut factor, mut blank }) = p.first() else { return None };
    let mut used = 1;
    while let (true, [Piece::Lit(t), Piece::Digits { int_part: i, places: n, groups: g, dec: d, min_dec: m, factor: f, blank: b }, ..]) = (places > 0 && dec == 0 && factor == 0, &p[used..]) {
        if *n == 0 {
            break;
        }
        texts.iter_mut().for_each(|x| x.0 += n);
        texts.push((*n, t));
        (int_part, places, groups) = (int_part + i, places + n, groups || *g);
        (dec, min_dec, factor, blank) = (*d, *m, *f, (blank.0 + b.0, b.1));
        used += 2;
    }
    (!texts.is_empty()).then_some((Piece::Digits { int_part, places, groups, dec, min_dec, factor, blank }, texts, used))
}

fn write_style(o: &mut String, name: &str, s: &Section, maps: &[(String, String)]) {
    let class = if maps.len() == 3 { Class::Text } else { s.class() };
    let tag = match class {
        Class::Date => "date-style",
        Class::Hour => "time-style",
        Class::Percent => "percentage-style",
        Class::Currency => "currency-style",
        Class::Text => "text-style",
        Class::Number => "number-style",
    };
    o.push_str(&format!("<number:{tag} style:name=\"{}\"", escape(name)));
    if s.indian.is_some() && s.pieces.iter().any(|p| matches!(p, Piece::Digits { groups: true, .. })) {
        let (l, c) = s.indian.and_then(lang).unwrap_or(("en", "IN"));
        o.push_str(&format!(" number:language=\"{l}\" number:country=\"{c}\""));
    } else if let (Class::Date, Some((l, c))) = (class, s.language.and_then(lang)) {
        o.push_str(&format!(" number:language=\"{l}\" number:country=\"{c}\""));
    }
    if s.system && class == Class::Date {
        o.push_str(" number:automatic-order=\"true\" number:format-source=\"language\"");
    }
    if s.elapsed_hours {
        o.push_str(" number:truncate-on-overflow=\"false\"");
    }
    o.push('>');
    if let Some(c) = s.color {
        let hex = match c {
            "Black" => "#000000",
            "White" => "#ffffff",
            "Red" => "#ff0000",
            "Green" => "#00ff00",
            "Blue" => "#0000ff",
            "Yellow" => "#ffff00",
            "Magenta" => "#ff00ff",
            _ => "#00ffff",
        };
        o.push_str(&format!("<style:text-properties fo:color=\"{hex}\"/>"));
    }
    let mut text = String::new();
    let close = |o: &mut String, t: &mut String| {
        if !t.is_empty() {
            let (blank, x) = blanks::odf(t);
            o.push_str(&format!("<number:text{blank}>{x}</number:text>"));
            t.clear();
        }
    };
    if s.pieces.is_empty() {
        o.push_str("<number:text/>");
    }
    let mut number_done = false;
    let mut skip = 0;
    for (k, p) in s.pieces.iter().enumerate() {
        if k < skip {
            continue;
        }
        let joined = if number_done { None } else { embedded(&s.pieces[k..]) };
        let (p, among) = match &joined {
            Some((d, t, n)) => {
                skip = k + n;
                (d, &t[..])
            }
            None => (p, &[][..]),
        };
        match p {
            Piece::Lit(l) => text.push_str(l),
            Piece::Fill(c) => {
                close(o, &mut text);
                o.push_str(&format!("<number:fill-character>{}</number:fill-character>", escape(&c.to_string())));
            }
            // General: as many decimals as the number has.
            Piece::Digits { places: 0, .. } if !number_done && !matches!(class, Class::Date | Class::Hour | Class::Text) => {
                close(o, &mut text);
                o.push_str("<number:number number:min-integer-digits=\"1\"/>");
                number_done = true;
            }
            Piece::Digits { int_part, groups, dec, min_dec, factor, blank, .. } if !number_done && !matches!(class, Class::Date | Class::Hour | Class::Text) => {
                close(o, &mut text);
                o.push_str(&format!("<number:number number:decimal-places=\"{dec}\" number:min-decimal-places=\"{min_dec}\" number:min-integer-digits=\"{}\"", int_part + blank.0));
                if blank.0 > 0 {
                    o.push_str(&format!(" loext:max-blank-integer-digits=\"{}\"", blank.0));
                }
                if blank.1 {
                    o.push_str(" number:decimal-replacement=\" \"");
                }
                if *groups {
                    o.push_str(" number:grouping=\"true\"");
                }
                if *factor > 0 {
                    o.push_str(&format!(" number:display-factor=\"{}\"", 1000u64.pow((*factor).min(3))));
                }
                if among.is_empty() {
                    o.push_str("/>");
                } else {
                    o.push('>');
                    for (n, t) in among {
                        let (blank, x) = blanks::odf(t);
                        o.push_str(&format!("<number:embedded-text number:position=\"{n}\"{blank}>{x}</number:embedded-text>"));
                    }
                    o.push_str("</number:number>");
                }
                number_done = true;
            }
            Piece::Scientific { int_part, step, dec, exp, minus } if !number_done => {
                close(o, &mut text);
                o.push_str(&format!("<number:scientific-number number:decimal-places=\"{dec}\" number:min-integer-digits=\"{int_part}\" number:min-exponent-digits=\"{exp}\""));
                if step > int_part {
                    o.push_str(&format!(" number:exponent-interval=\"{step}\""));
                }
                if *minus {
                    o.push_str(" number:forced-exponent-sign=\"false\"");
                }
                o.push_str("/>");
                number_done = true;
            }
            Piece::Fraction { int_part, num, den } if !number_done => {
                close(o, &mut text);
                o.push_str("<number:fraction");
                if let Some(e) = int_part {
                    o.push_str(&format!(" number:min-integer-digits=\"{e}\""));
                }
                o.push_str(&format!(" number:min-numerator-digits=\"{num}\""));
                match den {
                    Ok(v) => o.push_str(&format!(" number:denominator-value=\"{v}\" number:min-denominator-digits=\"{}\"", v.to_string().len())),
                    Err(d) => o.push_str(&format!(" number:min-denominator-digits=\"{d}\"")),
                }
                o.push_str("/>");
                number_done = true;
            }
            Piece::Currency(symbol, lcid) => {
                close(o, &mut text);
                o.push_str("<number:currency-symbol");
                if let Some((l, p)) = lcid.and_then(lang) {
                    o.push_str(&format!(" number:language=\"{l}\" number:country=\"{p}\""));
                }
                o.push_str(&format!(">{}</number:currency-symbol>", escape(symbol)));
            }
            Piece::At => {
                close(o, &mut text);
                o.push_str("<number:text-content/>");
            }
            Piece::Date(t, _) => {
                close(o, &mut text);
                let len = |b: bool| if b { " number:style=\"long\"" } else { "" };
                let e = match *t {
                    "d" | "dd" => format!("<number:day{}/>", len(*t == "dd")),
                    "ddd" | "dddd" => format!("<number:day-of-week{}/>", len(*t == "dddd")),
                    "m" | "mm" => format!("<number:month{}/>", len(*t == "mm")),
                    "mmm" | "mmmm" | "mmmmm" => format!("<number:month number:textual=\"true\"{}/>", len(*t != "mmm")),
                    "yy" | "yyyy" => format!("<number:year{}/>", len(*t == "yyyy")),
                    "h" | "hh" => format!("<number:hours{}/>", len(*t == "hh")),
                    "min1" | "min2" => format!("<number:minutes{}/>", len(*t != "min1")),
                    _ => String::new(),
                };
                // Within a time, `mm` means minutes.
                let e = if class == Class::Hour && e.starts_with("<number:month") && !e.contains("textual") {
                    e.replace("number:month", "number:minutes")
                } else {
                    e
                };
                o.push_str(&e);
            }
            Piece::Seconds(d) => {
                close(o, &mut text);
                o.push_str(&format!("<number:seconds number:style=\"long\" number:decimal-places=\"{d}\"/>"));
            }
            Piece::AmPm => {
                close(o, &mut text);
                o.push_str("<number:am-pm/>");
            }
            _ => {}
        }
    }
    close(o, &mut text);
    for (c, a) in maps {
        o.push_str(&format!("<style:map style:condition=\"{}\" style:apply-style-name=\"{}\"/>", escape(c), escape(a)));
    }
    o.push_str(&format!("</number:{tag}>"));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn styles(xml: &str) -> HashMap<String, Node> {
        let n = Node::read(format!("<r>{xml}</r>").as_bytes()).unwrap();
        n.children.into_iter().map(|h| (h.attr("name").unwrap().to_string(), h)).collect()
    }
    fn ida(xml: &str) -> String {
        let e = styles(xml);
        to_excel("N", &e).unwrap_or_default()
    }
    #[test]
    fn the_date_of_the_system() {
        let read = |x: &str| system_date(&Node::read(x.as_bytes()).unwrap());
        let of = |id, code| of_system(id, style("N", code).unwrap());
        assert_eq!((read(&of(14, "m/d/yyyy")), read(&of(14, "dd.mm.yyyy")), read(&of(22, "dd/mm/yyyy h:mm"))), (Some(14), Some(14), Some(22)));
        assert_eq!(read(&of(22, "dd/mm/yyyy hh:mm")), None);
        assert_eq!((read(&style("N", "dd/mm/yyyy").unwrap()), read(&of(14, "dd-mmm-yy")), read(&of(14, "d/m/yy"))), (None, None, None));
        assert_eq!(of(9, "0%"), style("N", "0%").unwrap());
    }
    #[test]
    fn odf_to_excel() {
        assert_eq!(ida("<number:number-style style:name='N'><number:number number:decimal-places='2' number:min-decimal-places='2' number:min-integer-digits='1' number:grouping='true'/></number:number-style>"), "#,##0.00");
        assert_eq!(ida("<number:percentage-style style:name='N'><number:number number:decimal-places='1' number:min-integer-digits='1'/><number:text>%</number:text></number:percentage-style>"), "0.0%");
        assert_eq!(ida("<number:date-style style:name='N'><number:day number:style='long'/><number:text>/</number:text><number:month number:style='long'/><number:text>/</number:text><number:year number:style='long'/></number:date-style>"), "dd/mm/yyyy");
        assert_eq!(ida("<number:time-style style:name='N' number:truncate-on-overflow='false'><number:hours/><number:text>:</number:text><number:minutes number:style='long'/></number:time-style>"), "[h]:mm");
        assert_eq!(ida("<number:number-style style:name='N'><number:scientific-number number:decimal-places='2' number:min-integer-digits='1' number:min-exponent-digits='2'/></number:number-style>"), "0.00E+00");
        assert_eq!(ida("<number:number-style style:name='N'><number:fraction number:min-integer-digits='0' number:min-numerator-digits='1' number:min-denominator-digits='1' number:denominator-value='4'/></number:number-style>"), "# ?/4");
        // Without decimals given it is the general one; text alone shows no number.
        assert_eq!(ida("<number:number-style style:name='N'><number:number number:min-integer-digits='1'/></number:number-style>"), "");
        assert_eq!(ida("<number:number-style style:name='N'><number:number number:min-integer-digits='1'/><number:text> km</number:text></number:number-style>"), "General \"km\"");
        assert_eq!(ida("<number:number-style style:name='N'><number:text>up</number:text></number:number-style>"), "\"up\"");
        assert_eq!(ida("<number:text-style style:name='N'><number:text>(</number:text><number:text-content/><number:text>)</number:text></number:text-style>"), "(@)");
        let m = "<number:currency-style style:name='NP0'><number:number number:decimal-places='2' number:min-integer-digits='1' number:grouping='true'/><number:text> </number:text><number:currency-symbol number:language='es' number:country='ES'>€</number:currency-symbol></number:currency-style>\
            <number:currency-style style:name='N'><style:text-properties fo:color='#ff0000'/><number:text>-</number:text><number:number number:decimal-places='2' number:min-integer-digits='1' number:grouping='true'/><number:text> </number:text><number:currency-symbol number:language='es' number:country='ES'>€</number:currency-symbol><style:map style:condition='value()&gt;=0' style:apply-style-name='NP0'/></number:currency-style>";
        assert_eq!(ida(m), "#,##0.00 [$€-C0A];[Red]-#,##0.00 [$€-C0A]");
    }
    #[test]
    fn the_section_of_texts() {
        for (c, back) in [("0.0;-0.0;0;(@)", "0.0;-0.0;0;(@)"), ("#,##0 ;-#,##0 ;- ; @ ", "#,##0 ;-#,##0 ;- ; @"), ("0;-0;0;\"x\"", "0;-0;0"), ("[>5]0;[<2]0.0;0.00;@", "[>5]0;[<2]0.0;0.00")] {
            assert_eq!(ida(&to_odf("N", c).unwrap()), back, "{c}");
        }
    }
    /// How OpenDocument said, before there was a least number of decimals, that they are only those there are.
    #[test]
    fn decimals_with_an_empty_replacement() {
        let n = |a: &str| ida(&format!("<number:number-style style:name='N'><number:number number:decimal-places='2' number:min-integer-digits='1' {a}/></number:number-style>"));
        assert_eq!((n("number:decimal-replacement=''"), n("number:decimal-replacement='--'"), n("")), ("0.##".into(), "0.00".into(), "0.00".into()));
        assert_eq!(n("number:decimal-replacement='' number:min-decimal-places='1'"), "0.0#");
    }
    /// Found by the fuzzer: a format code of a megabyte took seconds to convert.
    #[test]
    fn huge_codes_are_general() {
        let code = "M0 0L1 1".repeat(125_000);
        let t = testdir::CpuTimer::start();
        assert_eq!(to_odf("N", &code), None);
        assert!(matches!(class(&code), Class::Number));
        assert!(t.elapsed().as_secs_f64() < 0.5, "{:?}", t.elapsed());
        assert!(to_odf("N", &"0".repeat(MAX_CODE)).is_some());
    }
    /// Lakhs and crores: ODF says them with the language of the style, as LibreOffice does.
    #[test]
    fn indian_groups_and_back() {
        for (c, back, tag) in [
            ("#,##,##0", "[$-4009]#,##,##0", " number:language=\"en\" number:country=\"IN\""),
            ("[$-4009]#,##0.00", "[$-4009]#,##,##0.00", " number:language=\"en\" number:country=\"IN\""),
            ("[$-4000439]#,##0", "[$-439]#,##,##0", " number:language=\"hi\" number:country=\"IN\""),
            ("[$₹-4009]#,##,##0.00", "[$₹-4009]#,##,##0.00", " number:language=\"en\" number:country=\"IN\""),
            ("#,##,##0;[Red]-#,##,##0", "[$-4009]#,##,##0;[Red][$-4009]-#,##,##0", "country=\"IN\""),
            // Neither a currency nor a code without thousands changes how it groups.
            ("[$₹-4009]#,##0", "[$₹-4009]#,##0", "<number:currency-style style:name=\"N\">"),
            ("[$-4009]0.0", "0.0", "<number:number-style style:name=\"N\">"),
        ] {
            let x = to_odf("N", c).unwrap();
            assert!(x.contains(tag), "{c}: {x}");
            let v = to_excel("N", &styles(&x)).unwrap().replace('"', "");
            assert_eq!(v, back, "{x}");
            for n in [123456789.5, -1234567.] {
                assert_eq!(ooxml::format::format_value(n, &v, false), ooxml::format::format_value(n, c, false), "{c} {v}");
            }
            // From there on it does not change any more.
            assert_eq!(to_excel("N", &styles(&to_odf("N", &v).unwrap())).unwrap().replace('"', ""), v);
        }
        let w = |e: &str| widen(e, 6, Some(true));
        assert_eq!((w("0,000,000"), w("#,##0"), w("00,000,000")), ("00,00,000".into(), "#,##,##0".into(), "0,00,00,000".into()));
    }
    /// Text among the digits: telephone numbers, and the lakhs Excel only has through conditions.
    #[test]
    fn text_among_the_digits_and_back() {
        for c in ["[>=10000000]##\\,##\\,##\\,##0;[>=100000]##\\,##\\,##0;##,##0", "000\\-00\\-0000", "(000) 000-0000", "#\\.##0.00", "00\" h \"00", "0\"x\"0,000", "[$-4009]#\" lakh \"00,000.0"] {
            let v = to_excel("N", &styles(&to_odf("N", c).unwrap())).unwrap();
            for n in [123456789., 1234567.5, -42., 0.] {
                assert_eq!(ooxml::format::format_value(n, &v, false), ooxml::format::format_value(n, c, false), "{c} → {v}");
            }
            assert_eq!(to_odf("N", &v), to_odf("N", c), "{c} → {v}");
        }
        // Positions out of measure are left out, and General joins nothing.
        let n = |p: &str| ida(&format!("<number:number-style style:name='N'><number:number number:decimal-places='0' number:min-integer-digits='1'><number:embedded-text number:position='{p}'>-</number:embedded-text></number:number></number:number-style>"));
        assert_eq!((n("4000000000"), n("2").replace('"', "")), ("0".into(), "#-#0".into()));
        assert!(!to_odf("N", "General\" - \"0").unwrap().contains("embedded"));
    }
    #[test]
    fn excel_to_odf_and_back() {
        for c in ["0.00", "#,##0", "0%", "0.00E+00", "# ?/?", "@", "#,##0.00 [$€-C0A];[Red]-#,##0.00 [$€-C0A]", "[h]:mm:ss", "yyyy-mm-dd hh:mm", "dddd, d mmmm yyyy", "0.0,", "[>=100]0;[<0]-0.0;0.00"] {
            let x = to_odf("N", c).unwrap();
            let n = Node::read(format!("<r>{x}</r>").as_bytes()).unwrap_or_else(|e| panic!("{c}: {e} {x}"));
            let e: HashMap<String, Node> = n.children.into_iter().map(|h| (h.attr("name").unwrap().to_string(), h)).collect();
            let v = to_excel("N", &e).unwrap();
            // Literals come out in quotes: they are compared without them.
            assert_eq!(v.replace('"', ""), c, "{x}");
        }
        assert_eq!(class("dd/mm/yyyy"), Class::Date);
        assert_eq!(class("h:mm"), Class::Hour);
        assert_eq!(class("0.00%"), Class::Percent);
        assert_eq!(class("#,##0 \"€\""), Class::Currency);
        assert_eq!(class("#,##0.00"), Class::Number);
        assert!(to_odf("N", "General").is_none());
    }
}
