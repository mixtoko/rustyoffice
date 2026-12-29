//! Validations of an ODS that Excel does not take: a written list with commas in its values, which there
//! separate them, and messages longer than its own. Here they are kept as they are, and a mark in the
//! workbook says that a file for others needs them changed.
use super::escaped;
use ooxml::Package;
use std::sync::Arc;

/// In the workbook that has some of them.
pub(super) const MARK: &str = " ro:validations=\"ods\"";
const COMMAS: &str = "Las listas de validación con comas en sus valores se parten por ellas en Excel";
const LONG: &str = "Los mensajes de las validaciones se cortan: Excel los admite de 255 letras como mucho y sus títulos de 32";
/// The longest that Office takes ([MS-OI29500] 2.1.613), without decoding.
const LIMITS: [(&str, usize); 4] = [("promptTitle", 32), ("prompt", 255), ("errorTitle", 32), ("error", 224)];

/// The list of a validation as Excel writes it, or as an array if a value has a comma: Excel cannot
/// say it, and here it means the same.
pub(super) fn list(v: &[String]) -> String {
    let quoted = |t: &str| t.replace('"', "\"\"");
    if v.iter().any(|x| x.contains(',')) {
        let v: Vec<String> = v.iter().map(|x| format!("\"{}\"", quoted(x))).collect();
        return format!("{{{}}}", v.join(";"));
    }
    format!("\"{}\"", quoted(&v.join(",")))
}
/// The values of one of those lists.
pub(super) fn values(f: &str) -> Option<Vec<String>> {
    if let Some(l) = f.strip_prefix('"').and_then(|x| x.strip_suffix('"')).filter(|l| !l.replace("\"\"", "").contains('"')) {
        return Some(l.replace("\"\"", "\"").split(',').map(|x| x.trim().to_string()).collect());
    }
    let mut rest = f.strip_prefix('{')?.strip_suffix('}')?;
    let mut v = vec![];
    loop {
        let (mut t, mut end) = (String::new(), None);
        let mut letters = rest.strip_prefix('"')?.char_indices().peekable();
        while let Some((i, c)) = letters.next() {
            match c {
                '"' if letters.peek().is_some_and(|n| n.1 == '"') => {
                    letters.next();
                    t.push('"');
                }
                '"' => {
                    end = Some(i + 2);
                    break;
                }
                _ => t.push(c),
            }
        }
        v.push(t);
        rest = &rest[end?..];
        match rest.strip_prefix(';') {
            Some(r) => rest = r,
            None => return rest.is_empty().then_some(v),
        }
    }
}
/// If a validation, as it is written for Excel, is one that it does not take.
pub(super) fn is_one(xml: &str) -> bool {
    changed(xml).is_some()
}

/// The text of an attribute with its breaks, as it is counted.
fn plain(v: &str) -> String {
    let mut t = ooxml::xml::unescape(v.as_bytes()).into_owned();
    ooxml::unescape(&mut t);
    t
}
/// The validations of `xml` as Excel takes them, and what they lose, if any changes.
fn changed(xml: &str) -> Option<(String, [bool; 2])> {
    let (mut o, mut rest, mut lost) = (String::new(), xml, [false; 2]);
    while let Some(i) = rest.find("dataValidation ") {
        let end = i + rest[i..].find('>')?;
        let mut tag = rest[..end].to_string();
        for (k, most) in LIMITS {
            let k = format!(" {k}=\"");
            let Some(a) = tag[i..].find(&k).map(|a| i + a + k.len()) else { continue };
            let b = a + tag[a..].find('"')?;
            let t = plain(&tag[a..b]);
            if t.encode_utf16().count() > most {
                let mut cut = String::new();
                let mut n = 1;
                for c in t.chars() {
                    n += c.len_utf16();
                    if n > most {
                        break;
                    }
                    cut.push(c);
                }
                cut.push('…');
                tag.replace_range(a..b, &escaped(&super::read_ods::in_attribute(&cut)));
                lost[1] = true;
            }
        }
        o.push_str(&tag);
        rest = &rest[end..];
        // Its first formula, before the next validation.
        let next = rest.find("dataValidation ").unwrap_or(rest.len());
        if let Some(a) = rest[..next].find(">{").map(|a| a + 1) {
            let b = a + rest[a..].find('<')?;
            if let Some(v) = values(&ooxml::xml::unescape(rest[a..b].as_bytes())) {
                o.push_str(&rest[..a]);
                o.push_str(&escaped(&format!("\"{}\"", v.join(",").replace('"', "\"\""))));
                rest = &rest[b..];
                lost[0] = true;
            }
        }
    }
    o.push_str(rest);
    (lost != [false; 2]).then_some((o, lost))
}

/// A workbook that came from an ODS with some of them, as Excel takes it, and what they lose.
pub(crate) fn for_office(b: &Arc<Vec<u8>>) -> Option<crate::Converted> {
    let mut q = Package::from_shared(b.clone()).ok()?;
    let book = String::from_utf8(q.part("xl/workbook.xml").ok()?.to_vec()).ok()?;
    if !book.contains(MARK) {
        return None;
    }
    q.set("xl/workbook.xml", book.replace(MARK, "").into_bytes());
    let sheets: Vec<String> = q.names().filter(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml")).map(String::from).collect();
    let mut lost = [false; 2];
    for n in sheets {
        let Ok(x) = q.part(&n) else { continue };
        let Some(i) = memchr::memmem::find(&x, b"dataValidation ") else { continue };
        let Some((tail, l)) = std::str::from_utf8(&x[i..]).ok().and_then(changed) else { continue };
        lost = [lost[0] | l[0], lost[1] | l[1]];
        let mut new = x[..i].to_vec();
        new.extend_from_slice(tail.as_bytes());
        q.set(&n, new);
    }
    let warnings = [COMMAS, LONG].into_iter().zip(lost).filter(|x| x.1).map(|x| x.0.to_string()).collect();
    Some(crate::Converted { bytes: q.write().ok()?, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheets::tests::{ods, workbook};
    use crate::sheets::{from_xlsx, to_xlsx};

    fn sample(condition: &str, title: &str, text: &str) -> Vec<u8> {
        let v = format!("<table:content-validations><table:content-validation table:name=\"v\" table:condition=\"of:cell-content-is-in-list({condition})\" table:base-cell-address=\"A.A1\"><table:help-message table:title=\"{title}\" table:display=\"true\"><text:p>{text}</text:p></table:help-message></table:content-validation></table:content-validations>");
        ods("", &format!("{v}<table:table table:name=\"A\"><table:table-row><table:table-cell table:content-validation-name=\"v\" office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>"), "", "")
    }
    fn options(xlsx: &[u8]) -> Vec<String> {
        let l = workbook(xlsx);
        l.sheets[0].validations[0].options(&l, &l.sheets[0], (0, 0))
    }

    #[test]
    fn values_with_commas_and_quotes() {
        let o = sample("&quot;Yes, always&quot;;&quot;a &quot;&quot;b&quot;&quot;&quot;;&quot;No&quot;", "", "");
        let x = to_xlsx(&o).unwrap().bytes;
        let all = ["Yes, always", "a \"b\"", "No"];
        assert_eq!(options(&x), all);
        // And from the same format to itself.
        assert_eq!(options(&to_xlsx(&from_xlsx(&x).unwrap().bytes).unwrap().bytes), all);
        // Excel cannot have them, and it is said.
        let c = crate::objects::for_office(&Arc::new(x)).unwrap();
        assert_eq!(c.warnings, [COMMAS]);
        assert_eq!(workbook(&c.bytes).sheets[0].validations[0].f1, "\"Yes, always,a \"\"b\"\",No\"");
        assert!(crate::objects::for_office(&Arc::new(c.bytes)).is_none());
    }
    #[test]
    fn quotes_are_those_of_the_list() {
        for f in ["\"a,\"\"b\"\"\"", "\"a,b\"", "\"\"\"\""] {
            assert_eq!(list(&values(f).unwrap()), f);
        }
        assert_eq!(values("{\"a\";1}"), None);
        assert_eq!(values("{\"a"), None);
    }
    #[test]
    fn long_messages_are_cut_only_for_office() {
        let (title, text) = ("t".repeat(40), format!("{}&amp;é", "x".repeat(300)));
        let x = to_xlsx(&sample("&quot;a&quot;", &title, &text)).unwrap().bytes;
        let said = |x: &[u8]| workbook(x).sheets[0].validations[0].input.clone().unwrap();
        assert_eq!(said(&x), (title, text.replace("&amp;", "&")));
        let c = crate::objects::for_office(&Arc::new(x)).unwrap();
        assert_eq!(c.warnings, [LONG]);
        let (title, text) = said(&c.bytes);
        assert_eq!((title.chars().count(), text.chars().count()), (32, 255));
        // Those that fit are left alone.
        let x = to_xlsx(&sample("&quot;a&quot;", &"t".repeat(32), &"x".repeat(255))).unwrap().bytes;
        assert!(crate::objects::for_office(&Arc::new(x)).is_none());
    }
    #[test]
    fn marks_inside_marks() {
        let x = Arc::new(to_xlsx(&sample("&quot;a,b&quot;", "", "")).unwrap().bytes);
        let mut q = Package::from_shared(x).unwrap();
        let book = String::from_utf8(q.part("xl/workbook.xml").unwrap().to_vec()).unwrap();
        // Taking one out leaves another: it is done once, not once for each.
        let (a, z) = MARK.split_at(5);
        let nested = format!("<!--{}{MARK}{}-->", a.repeat(20_000), z.repeat(20_000));
        q.set("xl/workbook.xml", book.replacen("<workbookPr", &format!("{nested}<workbookPr"), 1).into_bytes());
        let c = crate::objects::for_office(&Arc::new(q.write().unwrap())).unwrap();
        assert_eq!(c.warnings, [COMMAS]);
        assert_eq!(workbook(&c.bytes).sheets.len(), 1);
    }
}
