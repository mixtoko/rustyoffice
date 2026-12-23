//! The formats of the date and time fields. PPTX numbers them (`datetime1` to `datetime13`); ODF
//! spells each one in a data style. LibreOffice knows those it writes itself, which are these.
use super::dom::El;
use std::fmt::Write as _;

/// The usual date and the usual time.
pub const DATE: u8 = 1;
pub const TIME: u8 = 10;

/// The parts of each format: the names of `number:` and whether they are long (upper case) or a
/// name (`O_` and `o_`), and what goes between them.
const FORMATS: [(u8, &str); 13] = [
    (1, "D.O.Y"),
    (2, "W, d. O_ Y"),
    (3, "d. O_ Y"),
    (4, "d. O_ Y"),
    (5, "d. o_ Y"),
    (6, "d. O_ Y"),
    (7, "d. o_ Y"),
    (8, "D.O.Y"),
    (9, "D.O.Y"),
    (10, "h:n"),
    (11, "h:n:sa"),
    (12, "h:na"),
    (13, "h:n:sa"),
];

/// The number of a kind of field, if it is a date or a time.
pub fn of_pptx(kind: &str) -> Option<u8> {
    Some(kind.strip_prefix("datetime")?.parse().ok().filter(|n| (1..=13).contains(n)).unwrap_or(DATE))
}
pub fn is_time(n: u8) -> bool {
    n >= TIME
}
pub fn style_name(n: u8) -> String {
    format!("{}{n}", if is_time(n) { "Hora" } else { "Fecha" })
}
/// `number:date-style` or `number:time-style` of a format.
pub fn style(n: u8) -> String {
    let f = FORMATS.iter().find(|f| f.0 == n).map_or(FORMATS[0].1, |f| f.1);
    let tag = if is_time(n) { "number:time-style" } else { "number:date-style" };
    // The time with seconds is the usual one of LibreOffice: it has the half of the day, not shown.
    let order = if n == 11 { " number:automatic-order=\"true\"" } else { "" };
    let mut o = format!("<{tag} style:name=\"{}\"{order}>", style_name(n));
    let mut text = String::new();
    let mut parts = f.chars().peekable();
    while let Some(c) = parts.next() {
        let name = matches!(parts.peek(), Some('_'));
        if name {
            parts.next();
        }
        let e = match c.to_ascii_lowercase() {
            'w' => "day-of-week",
            'd' => "day",
            'o' => "month",
            'y' => "year",
            'h' => "hours",
            'n' => "minutes",
            's' => "seconds",
            'a' => "am-pm",
            _ => {
                text.push(c);
                continue;
            }
        };
        if !text.is_empty() {
            let _ = write!(o, "<number:text>{text}</number:text>");
            text.clear();
        }
        let _ = write!(o, "<number:{e}{}{}/>", if c.is_ascii_uppercase() { " number:style=\"long\"" } else { "" }, if name { " number:textual=\"true\"" } else { "" });
    }
    let _ = write!(o, "</{tag}>");
    o
}
/// The format nearest to a data style.
pub fn of_style(e: &El) -> u8 {
    if let Some(n) = e.attr("style:name").and_then(|s| (1..=13).find(|n| style_name(*n) == s)) {
        return n;
    }
    let at = |n: &str| e.elems().position(|x| x.is(n));
    let has = |n: &str| at(n).is_some();
    let clock = (has("number:hours"), has("number:seconds"), has("number:am-pm"));
    if !has("number:day") && !has("number:month") && !has("number:year") {
        return match clock {
            (_, true, true) if e.attr("number:automatic-order") == Some("true") => 11,
            (_, true, true) => 13,
            (_, false, true) => 12,
            (_, true, false) => 11,
            _ => TIME,
        };
    }
    if clock.0 {
        return if clock.1 { 9 } else { 8 };
    }
    let month = e.child("number:month");
    let long = month.is_some_and(|m| m.attr("number:style") == Some("long"));
    if month.is_none_or(|m| m.attr("number:textual") != Some("true")) {
        return DATE;
    }
    match (has("number:day-of-week"), at("number:day"), long) {
        (true, ..) => 2,
        (_, None, true) => 6,
        (_, None, false) => 7,
        (_, Some(_), false) => 5,
        (_, day, true) => if day < at("number:month") { 3 } else { 4 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_goes_and_comes_back() {
        for (n, _) in FORMATS {
            let x = style(n).replacen("style:name", "xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" style:name", 1);
            let e = super::super::dom::read(x.as_bytes()).unwrap();
            assert_eq!(of_style(&e), n, "{x}");
        }
        // Those that another program wrote, with its own names.
        for (n, _) in FORMATS.iter().filter(|f| !matches!(f.0, 4 | 6..=9)) {
            let x = style(*n).replacen(&style_name(*n), "D1\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0", 1);
            assert_eq!(of_style(&super::super::dom::read(x.as_bytes()).unwrap()), *n, "{x}");
        }
        assert_eq!((of_pptx("datetimeFigureOut"), of_pptx("datetime12"), of_pptx("datetime99"), of_pptx("slidenum")), (Some(1), Some(12), Some(1), None));
    }
}
