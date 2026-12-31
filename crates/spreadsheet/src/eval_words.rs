//! Text, regular expressions, calendar and information functions that LibreOffice adds, or
//! that Excel only has in some languages.
use super::*;
use search::{Options, Pattern};

/// Asian characters count as two in the functions ending in B.
fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F)
}
fn width(t: &str) -> usize {
    t.chars().map(|c| 1 + wide(c) as usize).sum()
}
/// First `n` bytes; half a character is a space.
fn left_b(t: &str, n: usize) -> String {
    let (mut o, mut k) = (String::new(), 0);
    for c in t.chars() {
        if k >= n {
            break;
        }
        k += 1 + wide(c) as usize;
        o.push(if k > n { ' ' } else { c });
    }
    o
}
fn right_b(t: &str, n: usize) -> String {
    let back: String = t.chars().rev().collect();
    left_b(&back, n).chars().rev().collect()
}

/// Half width katakana from U+FF61, with the full width ones they stand for.
const KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";
fn to_half(t: &str) -> String {
    let mut o = String::new();
    for c in t.chars() {
        let x = c as u32;
        if (0xFF01..=0xFF5E).contains(&x) {
            o.extend(char::from_u32(x - 0xFEE0));
        } else if x == 0x3000 {
            o.push(' ');
        } else if !(0x3001..=0x30FF).contains(&x) {
            // Nearly all of them: they are not looked for among the kana.
            o.push(c);
        } else if let Some(i) = KANA.chars().position(|k| k == c) {
            o.extend(char::from_u32(0xFF61 + i as u32));
        } else if let Some((i, mark)) = KANA.chars().enumerate().find_map(|(i, k)| (1..=2).find(|m| voiced(k, *m) == Some(c)).map(|m| (i, m))) {
            o.extend(char::from_u32(0xFF61 + i as u32));
            o.extend(char::from_u32(0xFF9D + mark));
        } else {
            o.push(c);
        }
    }
    o
}
/// The kana with its voicing mark (1, dakuten; 2, handakuten), if it exists.
fn voiced(k: char, mark: u32) -> Option<char> {
    let x = k as u32;
    let takes = match mark {
        1 if k == 'ウ' => return Some('ヴ'),
        1 => "カキクケコサシスセソタチツテトハヒフヘホ".contains(k),
        _ => "ハヒフヘホ".contains(k),
    };
    if takes { char::from_u32(x + mark) } else { None }
}
fn to_full(t: &str) -> String {
    let mut o = String::new();
    let mut c = t.chars().peekable();
    while let Some(k) = c.next() {
        let x = k as u32;
        if (0x21..=0x7E).contains(&x) {
            o.extend(char::from_u32(x + 0xFEE0));
        } else if k == ' ' {
            o.push('\u{3000}');
        } else if (0xFF61..=0xFF9F).contains(&x) {
            let full = KANA.chars().nth((x - 0xFF61) as usize).unwrap_or(k);
            let mark = c.peek().map_or(0, |m| (*m as u32).wrapping_sub(0xFF9D));
            match voiced(full, mark).filter(|_| mark == 1 || mark == 2) {
                Some(v) => {
                    c.next();
                    o.push(v);
                }
                None => o.push(full),
            }
        } else {
            o.push(k);
        }
    }
    o
}

/// An amount in Thai words.
fn baht(x: f64) -> String {
    const DIGITS: [&str; 10] = ["", "หนึ่ง", "สอง", "สาม", "สี่", "ห้า", "หก", "เจ็ด", "แปด", "เก้า"];
    const POWERS: [&str; 6] = ["", "สิบ", "ร้อย", "พัน", "หมื่น", "แสน"];
    let block = |t: &str| {
        let mut o = String::new();
        let tens = t.len() > 1 && t.as_bytes()[t.len() - 2] != b'0';
        for (i, b) in t.bytes().enumerate() {
            let (d, p) = ((b - b'0') as usize, t.len() - 1 - i);
            o += match (d, p) {
                (0, _) => continue,
                (1, 1) => "",
                (2, 1) => "ยี่",
                (1, 0) if tens => "เอ็ด",
                _ => DIGITS[d],
            };
            o += POWERS[p];
        }
        o
    };
    let t = format!("{:.2}", round(x.abs(), 2., 0));
    let (whole, cents) = t.split_at(t.len() - 3);
    let cents = &cents[1..];
    if whole == "0" && cents == "00" {
        return "ศูนย์บาทถ้วน".into();
    }
    let mut o = String::from(if x < 0. { "ลบ" } else { "" });
    if whole != "0" {
        let first = (whole.len() - 1) % 6 + 1;
        o += &block(&whole[..first]);
        for i in (first..whole.len()).step_by(6) {
            o += "ล้าน";
            o += &block(&whole[i..i + 6]);
        }
        o += "บาท";
    }
    if cents == "00" { o + "ถ้วน" } else { o + &block(cents) + "สตางค์" }
}

fn pattern(t: &str, caps: bool) -> Result<Pattern, u8> {
    let (t, caps) = t.strip_prefix("(?i)").map_or((t, caps), |r| (r, false));
    Pattern::new(t, Options { caps, regex: true, ..Default::default() }).map_err(|_| VALUE)
}
/// The replacement as our engine reads it: there `&` is the match, and `\n` a line break.
fn replacement(t: &str) -> String {
    let mut o = String::new();
    let mut c = t.chars();
    while let Some(x) = c.next() {
        match x {
            '&' => o += "\\&",
            '\\' => match c.next() {
                Some(y @ ('$' | '\\' | '&')) => o.extend(['\\', y]),
                Some(y) => o.push(y),
                None => o += "\\\\",
            },
            x => o.push(x),
        }
    }
    o
}
/// Capturing groups of a pattern that is already known to be right.
fn groups(t: &str) -> usize {
    let (mut n, mut class) = (0, false);
    let mut c = t.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '\\' => _ = c.next(),
            '[' => class = true,
            ']' => class = false,
            '(' if !class && c.peek() != Some(&'?') => n += 1,
            _ => {}
        }
    }
    n
}

impl<'a> Ctx<'a> {
    /// The text with only the occurrence number `k` replaced (from the end, if negative).
    fn replace_one(&self, p: &Pattern, t: &str, by: &str, k: i64) -> String {
        let v = p.find_matches(t);
        let i = if k > 0 { k - 1 } else { v.len() as i64 + k };
        match usize::try_from(i).ok().and_then(|i| v.get(i)) {
            Some(m) => format!("{}{}{}", &t[..m.0], p.substitute(t, *m, by), &t[m.1..]),
            None => t.into(),
        }
    }
    pub(super) fn words_scalar(&self, n: &str, v: &[Value]) -> Option<R> {
        let num = |i: usize| self.number(v.get(i).unwrap_or(&Empty));
        let has = |i: usize| v.len() > i && v[i] != Empty;
        let txt = |i: usize| v.get(i).map(Value::txt).unwrap_or_default();
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        let f1904 = self.workbook.f1904;
        let day = |i: usize| num(i).and_then(|x| if (0. ..2_958_466.).contains(&x) { Ok(x.floor() as i64) } else { Err(NUM) });
        let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        // Positions and lengths of the functions ending in B.
        let place = |i: usize, least: f64| num(i).and_then(|x| if x.floor() < least || x > 1e9 { Err(VALUE) } else { Ok(x.floor() as usize) });
        Some((|| match n {
            "ACOTH" => {
                let x = num(0)?;
                if x.abs() <= 1. { Err(NUM) } else { o((1. / x).atanh()) }
            }
            "CSCH" => match num(0)? {
                0. => Err(DIV0),
                x => o(1. / x.sinh()),
            },
            "SECH" => o(1. / num(0)?.cosh()),
            "ROUNDSIG" => {
                let (x, d) = (num(0)?, num(1)?.floor());
                if d < 1. {
                    return Err(VALUE);
                }
                o(if x == 0. { 0. } else { round(x, d - 1. - x.abs().log10().floor(), 0) })
            }
            "COLOR" => {
                let mut r = if has(3) { num(3)?.floor() } else { 0. };
                if !(0. ..=255.).contains(&r) {
                    return Err(VALUE);
                }
                for i in 0..3 {
                    let x = num(i)?.floor();
                    if !(0. ..=255.).contains(&x) {
                        return Err(VALUE);
                    }
                    r = r * 256. + x;
                }
                o(r)
            }
            "RAND.NV" => o(random()),
            "RANDBETWEEN.NV" => {
                let (a, b) = (num(0)?.ceil(), num(1)?.floor());
                if a > b { Err(NUM) } else { o(a + (random() * (b - a + 1.)).floor()) }
            }
            "ASC" => Ok(self.text(to_half(&txt(0)))),
            "JIS" => Ok(self.text(to_full(&txt(0)))),
            "BAHTTEXT" => {
                let x = num(0)?;
                if x.abs() >= 1e15 { Err(NUM) } else { Ok(Txt(baht(x))) }
            }
            "ROT13" => Ok(Txt(txt(0)
                .chars()
                .map(|c| match c {
                    'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
                    'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
                    c => c,
                })
                .collect())),
            "ENCODEURL" => {
                let t = txt(0);
                if t.is_empty() {
                    return Err(VALUE);
                }
                let mut r = String::with_capacity(t.len());
                for b in t.bytes() {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') {
                        r.push(b as char);
                    } else {
                        r += &format!("%{b:02X}");
                    }
                }
                Ok(self.text(r))
            }
            "LENB" => o(width(&txt(0)) as f64),
            "LEFTB" | "RIGHTB" => {
                let k = if v.len() > 1 { place(1, 0.)? } else { 1 };
                Ok(Txt(if n == "LEFTB" { left_b(&txt(0), k) } else { right_b(&txt(0), k) }))
            }
            "MIDB" => {
                let (from, k) = (place(1, 1.)?, place(2, 0.)?);
                let t = left_b(&txt(0), from + k - 1);
                Ok(Txt(right_b(&t, (width(&t) + 1).saturating_sub(from))))
            }
            "REPLACEB" => {
                let t = txt(0);
                let (from, k, all) = (place(1, 1.)?, place(2, 0.)?, width(&t));
                if from > all || from + k - 1 > all {
                    return Err(VALUE);
                }
                Ok(self.text(left_b(&t, from - 1) + &txt(3) + &right_b(&t, all + 1 - from - k)))
            }
            "FINDB" | "SEARCHB" => {
                let from = if v.len() > 2 { place(2, 1.)? } else { 1 };
                let t = txt(1);
                let all = width(&t);
                if from > all + 1 {
                    return Err(VALUE);
                }
                // The one that counts characters does the work on what is left of the text.
                let rest = right_b(&t, all + 1 - from);
                let place = self.scalar_r(if n == "FINDB" { "FIND" } else { "SEARCH" }, &[v[0].clone(), Txt(rest.clone())])?;
                let before: String = rest.chars().take(place.num().unwrap_or(1.) as usize - 1).collect();
                o((width(&before) + from) as f64)
            }
            "REGEX" => {
                let (mut k, mut all) = (1, false);
                match v.get(3) {
                    Some(Txt(t)) if t == "g" => all = true,
                    Some(Txt(t)) if t.is_empty() => {}
                    Some(Txt(_)) => return Err(VALUE),
                    Some(Empty) | None => {}
                    Some(_) => k = place(3, 0.)? as i64,
                }
                let t = txt(0);
                if k == 0 {
                    return Ok(Txt(t));
                }
                let p = pattern(&txt(1), true)?;
                if !has(2) {
                    let m = p.find_matches_up_to(&t, k as usize);
                    return m.get(k as usize - 1).map(|m| Txt(t[m.0..m.1].into())).ok_or(ND);
                }
                let by = replacement(&txt(2));
                Ok(self.text(if all { p.replace(&t, &by).0 } else { self.replace_one(&p, &t, &by, k) }))
            }
            "REGEXTEST" => Ok(Log(pattern(&txt(1), !(has(2) && v[2].as_bool()))?.any(&txt(0)))),
            "REGEXREPLACE" => {
                let (t, p, by) = (txt(0), pattern(&txt(1), !(has(4) && v[4].as_bool()))?, replacement(&txt(2)));
                let k = if has(3) { num(3)?.trunc() as i64 } else { 0 };
                Ok(self.text(if k == 0 { p.replace(&t, &by).0 } else { self.replace_one(&p, &t, &by, k) }))
            }
            "EASTERSUNDAY" => {
                let y = num(0)?.floor();
                let y = if (0. ..30.).contains(&y) { y + 2000. } else if (30. ..100.).contains(&y) { y + 1900. } else { y };
                if !(1583. ..=9956.).contains(&y) {
                    return Err(VALUE);
                }
                // Meeus, Jones and Butcher.
                let y = y as i64;
                let (a, b, c) = (y % 19, y / 100, y % 100);
                let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
                let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
                let m = (a + 11 * h + 22 * l) / 451;
                let k = h + l - 7 * m + 114;
                series(y, (k / 31) as u32, (k % 31 + 1) as u32, f1904).map(Num).ok_or(NUM)
            }
            "DAYSINMONTH" | "DAYSINYEAR" | "ISLEAPYEAR" | "WEEKSINYEAR" => {
                let (y, m, ..) = date(day(0)?, f1904);
                o(match n {
                    "DAYSINMONTH" => match m {
                        2 => 28 + leap(y) as i64,
                        4 | 6 | 9 | 11 => 30,
                        _ => 31,
                    },
                    "DAYSINYEAR" => 365 + leap(y) as i64,
                    "ISLEAPYEAR" => leap(y) as i64,
                    _ => {
                        // A year has 53 weeks if it starts on a Thursday, or on a Wednesday if leap.
                        let first = (y + (y - 1) / 4 - (y - 1) / 100 + (y - 1) / 400) % 7;
                        52 + (first == 4 || first == 3 && leap(y)) as i64
                    }
                } as f64)
            }
            "WEEKS" | "MONTHS" | "YEARS" => {
                let (a, b, mode) = (day(0)?, day(1)?, num(2)?.trunc());
                if mode != 0. && mode != 1. {
                    return Err(NUM);
                }
                let calendar = mode == 1.;
                if n == "WEEKS" {
                    let monday = |d: i64| d - (date(d, f1904).3 as i64 + 6) % 7;
                    return o(if calendar { (monday(b) - monday(a)) / 7 } else { (b - a) / 7 } as f64);
                }
                let ((y1, m1, d1, _), (y2, m2, d2, _)) = (date(a, f1904), date(b, f1904));
                if n == "YEARS" && calendar {
                    return o((y2 - y1) as f64);
                }
                let mut r = (y2 - y1) * 12 + m2 as i64 - m1 as i64;
                if !calendar && a < b && d1 > d2 {
                    r -= 1;
                } else if !calendar && a > b && d1 < d2 {
                    r += 1;
                }
                o(if n == "YEARS" { r / 12 } else { r } as f64)
            }
            "INFO" => match txt(0).to_lowercase().as_str() {
                "system" => Ok(Txt(if cfg!(windows) { "pcdos" } else if cfg!(target_os = "macos") { "mac" } else { "LINUX" }.into())),
                "osversion" => Ok(Txt(std::env::consts::OS.into())),
                "release" => Ok(Txt(env!("CARGO_PKG_VERSION").into())),
                "numfile" => o(1.),
                "recalc" => Ok(Txt(if ooxml::regional::current().language == ooxml::regional::Language::Es { "Automático" } else { "Automatic" }.into())),
                "directory" | "origin" | "memavail" | "memused" | "totmem" => Err(ND),
                _ => Err(VALUE),
            },
            _ => Err(u8::MAX),
        })())
        .filter(|r| *r != Err(u8::MAX))
    }
    /// REGEXEXTRACT: the first match, all of them or the groups of the first one.
    pub(super) fn regex_extract(&self, a: &[Expr]) -> Result<Mat, u8> {
        let v = a.iter().map(|e| self.eval(e)).collect::<Vec<_>>();
        if let Some(Error(e)) = v.iter().find(|x| x.is_error()) {
            return Err(*e);
        }
        let mode = v.get(2).map_or(Ok(0.), |x| self.number(x))?.trunc();
        let (t, what) = (v[0].txt(), v[1].txt());
        let p = pattern(&what, !v.get(3).is_some_and(Value::as_bool))?;
        let m = p.find_matches_up_to(&t, if mode == 1. { 16_384 } else { 1 });
        let first = *m.first().ok_or(ND)?;
        let r: Vec<Value> = match mode {
            0. | 1. => m.iter().map(|m| Txt(t[m.0..m.1].into())).collect(),
            2. => match groups(&what) {
                0 => vec![Txt(t[first.0..first.1].into())],
                k => (1..=k.min(9)).map(|k| Txt(p.substitute(&t, first, &format!("${k}")))).collect(),
            },
            _ => return Err(VALUE),
        };
        Ok(Mat { f: 1, c: r.len(), v: r })
    }
    /// ERRORTYPE: the number LibreOffice gives each error.
    pub(super) fn error_number(&self, a: &[Expr]) -> R {
        match self.eval(&a[0]) {
            Error(e) => Ok(Num(match e {
                0 => 521.,
                DIV0 => 532.,
                VALUE => 519.,
                REF => 524.,
                NAME => 525.,
                NUM => 503.,
                _ => 32767.,
            })),
            _ => Err(ND),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bytes_and_widths() {
        assert_eq!((width("aé"), width("日本"), width("aア")), (2, 4, 3));
        assert_eq!((left_b("日本", 3), right_b("日本", 3)), ("日 ".to_string(), " 本".to_string()));
        assert_eq!(to_half("ＡＢＣ　ガパ"), "ABC ｶﾞﾊﾟ");
        assert_eq!(to_half("aé漢。・゛ヴひ"), "aé漢｡･ﾞｳﾞひ");
        assert_eq!(to_full("ABC ｶﾞﾊﾟ"), "ＡＢＣ　ガパ");
    }
    #[test]
    fn thai_amounts() {
        assert_eq!(baht(21.5), "ยี่สิบเอ็ดบาทห้าสิบสตางค์");
        assert_eq!(baht(0.), "ศูนย์บาทถ้วน");
        assert_eq!(baht(1_000_000.), "หนึ่งล้านบาทถ้วน");
    }
    #[test]
    fn counts_groups() {
        assert_eq!((groups(r"(a)(?:b)\((c)"), groups("[(]x")), (2, 0));
    }
}
