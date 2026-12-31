//! What a format code leaves blank: `_)` takes the width of a bracket and `?` that of a digit.
//!
//! LibreOffice writes the first as spaces and says which letters they stand for in
//! `loext:blank-width-char`. The code as it was goes in `ro:code`, for what ODF has no way to say.
use super::{to_excel, to_odf};
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::HashMap;

/// Inside a literal, the letter after it only gives its width. XML cannot bring it.
pub(super) const BLANK: char = '\u{1}';

/// How many spaces LibreOffice gives to a letter, from `!` to `~`; to the rest, two.
const WIDTHS: &[u8; 94] = b"1122321111211112222222222112222322222232122233323222223222111221222221221121322221212222221112";
fn width(c: char) -> usize {
    match c {
        ' ' => 1,
        '!'..='~' => (WIDTHS[c as usize - '!' as usize] - b'0') as usize,
        _ => 2,
    }
}

/// Without the letters that are not seen.
pub(super) fn seen(t: &str) -> String {
    let mut o = String::new();
    let mut c = t.chars();
    while let Some(x) = c.next() {
        if x == BLANK {
            c.next();
        } else {
            o.push(x);
        }
    }
    o
}

/// The attribute and the text of an element for `t`.
pub(super) fn odf(t: &str) -> (String, String) {
    if !t.contains(BLANK) {
        return (String::new(), escape(t));
    }
    let (mut text, mut all, mut n) = (String::new(), String::new(), 0);
    let mut c = t.chars();
    while let Some(x) = c.next() {
        if x != BLANK {
            text.push(x);
            n += 1;
            continue;
        }
        let Some(x) = c.next() else { break };
        if !all.is_empty() {
            all.push('_');
        }
        all.push(x);
        if n > 0 {
            all.push_str(&n.to_string());
        }
        text.extend(std::iter::repeat_n(' ', width(x)));
        n += width(x);
    }
    (format!(" loext:blank-width-char=\"{}\"", escape(&all)), escape(&text))
}

/// The text of an element with the letters its spaces stand for.
pub(super) fn read(n: &Node) -> String {
    let t = n.text.replace(BLANK, "");
    let Some(all) = n.attr("blank-width-char").filter(|a| a.len() <= super::MAX_CODE) else { return t };
    let t: Vec<char> = t.chars().take(super::MAX_CODE).collect();
    let (mut o, mut at) = (String::new(), 0);
    let mut c = all.chars().peekable();
    while let Some(x) = c.next() {
        let mut place = 0usize;
        while let Some(d) = c.peek().and_then(|d| d.to_digit(10)) {
            place = place.saturating_mul(10).saturating_add(d as usize);
            c.next();
        }
        // What parts it from the next one.
        c.next();
        let place = place.clamp(at, t.len().max(at));
        o.extend(&t[at..place]);
        at = place;
        let spaces = t[at..].iter().take(width(x)).take_while(|c| **c == ' ').count();
        if spaces > 0 && x != BLANK {
            o.push(BLANK);
            o.push(x);
            at += spaces;
        }
    }
    o.extend(&t[at..]);
    o
}

/// A code as it is read again from what is written for it.
fn again(code: &str) -> Option<String> {
    let n = Node::read(format!("<r>{}</r>", to_odf("N", code)?).as_bytes()).ok()?;
    let all: HashMap<String, Node> = n.children.into_iter().filter_map(|h| Some((h.attr("name")?.to_string(), h))).collect();
    to_excel("N", &all)
}

/// The data style of a code, with the code itself if reading it again would not give the same.
pub fn style(name: &str, code: &str) -> Option<String> {
    // Only spaces: they are what is seen instead of the number.
    if !code.is_empty() && code.trim().is_empty() {
        return to_odf(name, &format!("\"{code}\""));
    }
    let code = code.trim();
    let mut x = to_odf(name, code)?;
    if code.len() <= super::MAX_CODE && again(code).as_deref() != Some(code) {
        let main = format!(" style:name=\"{}\"", escape(name));
        if let Some(i) = x.find(&main) {
            x.insert_str(i + main.len(), &format!(" ro:code=\"{}\"", escape(code)));
        }
    }
    Some(x)
}

/// The code of a data style: the one it was written from, unless it has been changed since.
pub fn code(name: &str, styles: &HashMap<String, Node>) -> Option<String> {
    let now = to_excel(name, styles);
    let own = styles.get(name)?.attr("ro:code").filter(|c| c.len() <= super::MAX_CODE);
    match own {
        Some(c) if again(c) == now => Some(c.to_string()),
        _ => now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(xml: &str) -> HashMap<String, Node> {
        let n = Node::read(format!("<r>{xml}</r>").as_bytes()).unwrap();
        n.children.into_iter().map(|h| (h.attr("name").unwrap().to_string(), h)).collect()
    }

    #[test]
    fn as_libreoffice_writes_them() {
        for (code, has) in [
            ("#,##0_-", "<number:text loext:blank-width-char=\"-\"> </number:text>"),
            ("_€0", "<number:text loext:blank-width-char=\"€\">  </number:text>"),
            ("0_€_-", "<number:text loext:blank-width-char=\"€_-2\">   </number:text>"),
            ("0_x0", "<number:embedded-text number:position=\"1\" loext:blank-width-char=\"x\">  </number:embedded-text>"),
            ("??0.00", "number:min-integer-digits=\"3\" loext:max-blank-integer-digits=\"2\""),
            ("0.0??", "number:decimal-places=\"3\" number:min-decimal-places=\"1\" number:min-integer-digits=\"1\" number:decimal-replacement=\" \""),
            // Zero is seen as the dash; any program can show that.
            ("0_);-0_);\"-\"??_)", "<number:text loext:blank-width-char=\"01_03_)5\">-     </number:text>"),
        ] {
            let x = to_odf("N", code).unwrap();
            assert!(x.contains(has), "{code}: {x}");
        }
        for code in ["#,##0_-", "_€0", "0_€_-", "0_x0", "??0.00", "0.0??", "00_)", "_-* #,##0.00_-"] {
            assert_eq!(to_excel("N", &styles(&to_odf("N", code).unwrap())).as_deref(), Some(code));
        }
    }

    #[test]
    fn codes_come_back_as_they_were() {
        let all = [
            "_(* #,##0.00_);_(* (#,##0.00);_(* \"-\"??_);_(@_)", "[$-F800]dddd, mmmm dd, yyyy", "[$-F400]h:mm:ss AM/PM", "# ??/??", "[Color12]0", "mmmmm", "0*-",
            "_-* #,##0.00 [$€-C0A]_-;-* #,##0.00 [$€-C0A]_-;_-* \"-\"?? [$€-C0A]_-;_-@_-", "0.0?%", "0\\ \"x\"", "???", "??.??", "0_\"", "0__",
        ];
        for c in all {
            assert_eq!(code("N", &styles(&style("N", c).unwrap())).as_deref(), Some(c));
        }
        // Not needed when the style says it all.
        assert!(!style("N", "#,##0.00").unwrap().contains("ro:code"));
        // Another program changed the style and left the attribute.
        let other = style("N", "[Color12]0").unwrap().replace("min-integer-digits=\"1\"", "min-integer-digits=\"3\"");
        assert!(code("N", &styles(&other)).unwrap().ends_with("000"));
    }

    #[test]
    fn broken_places() {
        let n = |a: &str, t: &str| read(&Node::read(format!("<t blank-width-char=\"{a}\">{t}</t>").as_bytes()).unwrap());
        assert_eq!(n("-99999999999999999999999_)1", "a b"), "a b");
        assert_eq!(n(")1_-0", "a  b"), "a\u{1})\u{1}-b");
        assert_eq!(n("", "  "), "  ");
        assert_eq!(n("€_-", " "), "\u{1}€");
    }
}
