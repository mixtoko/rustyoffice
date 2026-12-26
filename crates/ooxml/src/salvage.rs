//! What can still be read of a DOCX, XLSX or PPTX that is cut short: a download that stopped, a
//! memory stick that was taken out. The list of what a ZIP has is at its end, so without the end
//! nobody opens it, but each part says its own name before its content.
use crate::{resolve, Package, MAX_PART, MAX_TOTAL};
use std::collections::BTreeMap;
use std::io::Read;

const MAIN: [&str; 3] = ["word/document.xml", "xl/workbook.xml", "ppt/presentation.xml"];
/// Parts and levels of an XML that are followed.
const MOST: usize = 20_000;
const DEEP: usize = 2_000;

/// The package with the whole parts, and with what there is of the last one. `None` if the main
/// one is not there: there is nothing to show without it.
pub fn salvage(b: &[u8]) -> Option<Vec<u8>> {
    let mut parts = read(b);
    let main = *MAIN.iter().find(|m| parts.contains_key(**m))?;
    fill(&mut parts, main);
    let mut q = Package::new(&[]);
    for (n, b) in parts {
        q.set(&n, b);
    }
    q.write().ok()
}

/// The parts, one after another, as their own headers say.
fn read(b: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut parts = BTreeMap::new();
    let (mut at, mut left) = (0, MAX_TOTAL / 2);
    let two = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize);
    let four = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    while let Some(i) = b.get(at..).and_then(|x| memchr::memmem::find(x, b"PK\x03\x04")) {
        let i = at + i;
        at = i + 4;
        let Some((flags, method, packed, name, extra)) = (|| Some((two(i + 6)?, two(i + 8)?, four(i + 18)?, two(i + 26)?, two(i + 28)?)))() else { break };
        let start = i + 30 + name + extra;
        let (Some(name), Some(content)) = (b.get(i + 30..i + 30 + name), b.get(start..)) else { break };
        let Ok(name) = std::str::from_utf8(name) else { continue };
        let encrypted = flags & 1 == 1;
        // The size may go after it, and then only what is compressed says where it ends.
        let told = (flags & 8 == 0).then_some(packed);
        let (out, used, whole) = match (method, told) {
            (0, Some(n)) if !encrypted && n as u64 <= MAX_PART.min(left) => (content[..n.min(content.len())].to_vec(), n.min(content.len()), n <= content.len()),
            (8, _) if !encrypted => {
                let mut z = flate2::read::DeflateDecoder::new(content);
                let mut out = vec![];
                let most = MAX_PART.min(left);
                let whole = (&mut z).take(most + 1).read_to_end(&mut out).is_ok() && out.len() as u64 <= most;
                (out, (z.total_in() as usize).min(content.len()), whole)
            }
            _ => continue,
        };
        left = left.saturating_sub(out.len() as u64);
        at = start + used;
        let xml = [".xml", ".rels", ".vml"].iter().any(|e| name.to_ascii_lowercase().ends_with(e));
        let out = if whole { Some(out) } else { xml.then(|| mended(&out)).flatten() };
        if let Some(out) = out.filter(|_| !name.ends_with('/') && !name.contains("..")) {
            parts.entry(name.trim_start_matches('/').to_string()).or_insert(out);
        }
        if left == 0 || parts.len() >= MOST {
            break;
        }
    }
    parts
}

/// An XML that is cut, up to its last whole tag and with everything closed.
fn mended(b: &[u8]) -> Option<Vec<u8>> {
    let mut open: Vec<&[u8]> = vec![];
    let (mut at, mut end, mut any) = (0, 0, false);
    while let Some(i) = memchr::memchr(b'<', b.get(at..)?) {
        let i = at + i;
        let rest = &b[i..];
        let until = |s: &[u8]| memchr::memmem::find(rest, s).map(|n| n + s.len());
        let long = if rest.starts_with(b"<!--") {
            until(b"-->")
        } else if rest.starts_with(b"<![CDATA[") {
            until(b"]]>")
        } else if rest.starts_with(b"<?") {
            until(b"?>")
        } else {
            tag_end(rest)
        };
        let Some(long) = long else { break };
        let tag = &rest[..long];
        match tag.get(1) {
            Some(b'!' | b'?') => {}
            Some(b'/') => {
                open.pop()?;
            }
            _ => {
                any = true;
                if !tag.ends_with(b"/>") {
                    let name = &tag[1..];
                    let n = name.iter().position(|c| c.is_ascii_whitespace() || *c == b'>').unwrap_or(name.len());
                    open.push(&name[..n]);
                    if open.len() > DEEP {
                        return None;
                    }
                }
            }
        }
        at = i + long;
        end = at;
        // The root is closed: what follows is of no use.
        if any && open.is_empty() {
            break;
        }
    }
    if !any {
        return None;
    }
    let mut out = b[..end].to_vec();
    for n in open.iter().rev() {
        out.extend(b"</");
        out.extend(*n);
        out.push(b'>');
    }
    Some(out)
}
/// Where a tag ends, whatever its attributes say.
fn tag_end(b: &[u8]) -> Option<usize> {
    let mut quote = None;
    for (i, c) in b.iter().enumerate() {
        match (quote, c) {
            (None, b'>') => return Some(i + 1),
            (None, b'"' | b'\'') => quote = Some(*c),
            (Some(q), c) if q == *c => quote = None,
            _ => {}
        }
    }
    None
}

/// What other programs need too: the types and where the main part is, no relationship to parts
/// that did not come, and an empty sheet for each one of those.
fn fill(parts: &mut BTreeMap<String, Vec<u8>>, main: &str) {
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    parts.entry("_rels/.rels".into()).or_insert_with(|| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"{main}\"/></Relationships>").into_bytes());
    let has = |parts: &BTreeMap<String, Vec<u8>>, n: &str| parts.keys().any(|k| k.eq_ignore_ascii_case(n.trim_start_matches('/')));
    let mut sheets = vec![];
    let rels: Vec<String> = parts.keys().filter(|n| n.ends_with(".rels")).cloned().collect();
    for n in rels {
        // `a/_rels/b.xml.rels` is of `a/b.xml`.
        let dir = n.split("_rels/").next().unwrap_or("").trim_end_matches('/').to_string();
        let Some(x) = parts.get(&n).and_then(|b| String::from_utf8(b.clone()).ok()) else { continue };
        let kept = without(&x, "Relationship", |tag| {
            let target = attribute(tag, "Target").unwrap_or("");
            if attribute(tag, "TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("External")) || target.starts_with('#') {
                return true;
            }
            let to = resolve(&dir, target);
            if !has(parts, &to) && attribute(tag, "Type").is_some_and(|t| t.ends_with("/worksheet")) && sheets.len() < 1000 {
                sheets.push(to);
                return true;
            }
            has(parts, &to)
        });
        parts.insert(n, kept.into_bytes());
    }
    for n in sheets {
        parts.entry(n).or_insert_with(|| format!("<worksheet xmlns=\"{MAIN_NS}\"><sheetData/></worksheet>").into_bytes());
    }
    let types = parts.get("[Content_Types].xml").and_then(|b| String::from_utf8(b.clone()).ok());
    let mut types = types.unwrap_or_else(|| "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"emf\" ContentType=\"image/x-emf\"/><Default Extension=\"wmf\" ContentType=\"image/x-wmf\"/></Types>".into());
    types = without(&types, "Override", |tag| attribute(tag, "PartName").is_some_and(|n| has(parts, n)));
    let mut more = String::new();
    for n in parts.keys() {
        if let Some(t) = type_of(n).filter(|_| !types.contains(&format!("\"/{n}\""))) {
            more += &format!("<Override PartName=\"/{n}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}+xml\"/>");
        }
    }
    if let Some(i) = types.rfind("</") {
        types.insert_str(i, &more);
    }
    parts.insert("[Content_Types].xml".into(), types.into_bytes());
}
/// The type of the parts that no document can do without.
fn type_of(n: &str) -> Option<&'static str> {
    let safe = n.bytes().all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c));
    Some(match n {
        _ if !safe => return None,
        "word/document.xml" => "wordprocessingml.document.main",
        "word/styles.xml" => "wordprocessingml.styles",
        "word/numbering.xml" => "wordprocessingml.numbering",
        "word/settings.xml" => "wordprocessingml.settings",
        "word/footnotes.xml" => "wordprocessingml.footnotes",
        "word/comments.xml" => "wordprocessingml.comments",
        "xl/workbook.xml" => "spreadsheetml.sheet.main",
        "xl/styles.xml" => "spreadsheetml.styles",
        "xl/sharedStrings.xml" => "spreadsheetml.sharedStrings",
        "ppt/presentation.xml" => "presentationml.presentation.main",
        _ if n.contains("_rels/") => return None,
        _ if n.starts_with("word/header") => "wordprocessingml.header",
        _ if n.starts_with("word/footer") => "wordprocessingml.footer",
        _ if n.starts_with("xl/worksheets/") => "spreadsheetml.worksheet",
        _ if n.starts_with("ppt/slides/") => "presentationml.slide",
        _ if n.starts_with("ppt/slideLayouts/") => "presentationml.slideLayout",
        _ if n.starts_with("ppt/slideMasters/") => "presentationml.slideMaster",
        _ if n.contains("/theme/") => "theme",
        _ => return None,
    })
}
/// An XML without the elements of a name that `keep` does not want. They have nothing inside.
fn without(x: &str, name: &str, mut keep: impl FnMut(&str) -> bool) -> String {
    let (mut out, mut at) = (String::with_capacity(x.len()), 0);
    let begin = format!("<{name}");
    while let Some(i) = x[at..].find(&begin).map(|i| at + i) {
        let Some(long) = tag_end(&x.as_bytes()[i..]) else { break };
        let tag = &x[i..i + long];
        out += &x[at..i];
        at = i + long;
        // `<Relationships` begins the same.
        if !tag.as_bytes().get(begin.len()).is_some_and(|c| c.is_ascii_whitespace()) || !tag.ends_with("/>") || keep(tag) {
            out += tag;
        }
    }
    out + &x[at..]
}
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let i = tag.find(&format!(" {name}="))? + name.len() + 2;
    let quote = tag[i..].chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let v = &tag[i + 1..];
    v.find(quote).map(|n| &v[..n])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(q: &mut Package, n: &str) -> String {
        String::from_utf8(q.part(n).unwrap().to_vec()).unwrap()
    }
    const DOC: &str = "<w:document xmlns:w=\"w\"><w:body><!-- > --><w:p a=\"1>2\"><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:br/><w:t>two</w:t></w:r></w:p></w:body></w:document>";

    #[test]
    fn a_cut_xml_is_closed() {
        assert_eq!(mended(b"<a><b c='>'>x</b><d"), Some(b"<a><b c='>'>x</b></a>".to_vec()));
        assert_eq!(mended(b"<?xml version=\"1.0\"?><a><b/><c>tex"), Some(b"<?xml version=\"1.0\"?><a><b/><c></c></a>".to_vec()));
        assert_eq!(mended(b"<a/>more<b>"), Some(b"<a/>".to_vec()));
        for bad in [&b""[..], b"text", b"<?xml", b"</a>", b"<"] {
            assert_eq!(mended(bad), None);
        }
        assert_eq!(mended("<a>".repeat(DEEP + 1).as_bytes()), None);
        // At any place, what comes out is an XML.
        for i in 0..DOC.len() {
            if let Some(b) = mended(&DOC.as_bytes()[..i]) {
                crate::xml::Node::read(&b).unwrap_or_else(|e| panic!("{i}: {e}"));
            }
        }
    }
    #[test]
    fn a_cut_package_is_read() {
        let rels = "<Relationships xmlns=\"r\"><Relationship Id=\"a\" Type=\"x/styles\" Target=\"styles.xml\"/><Relationship Id=\"b\" Type=\"x/image\" Target=\"/word/media/a.png\"/><Relationship Id=\"c\" Type=\"x/hyperlink\" Target=\"http://a.b/\" TargetMode=\"External\"/></Relationships>";
        let mut q = Package::new(&[("word/_rels/document.xml.rels", rels), ("word/document.xml", DOC), ("word/styles.xml", "<w:styles xmlns:w=\"w\"></w:styles>")]);
        let noise: Vec<u8> = (0..4000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        q.set("word/z.bin", noise);
        let b = q.write().unwrap();
        let cut = &b[..b.len() * 3 / 4];
        assert!(Package::from_bytes(cut.to_vec()).is_err());
        let mut p = Package::from_bytes(salvage(cut).unwrap()).unwrap();
        assert_eq!(text(&mut p, "word/document.xml"), DOC);
        assert!(p.exists("word/styles.xml") && !p.exists("word/z.bin"));
        let r = text(&mut p, "word/_rels/document.xml.rels");
        assert!(r.contains("styles.xml") && r.contains("http://a.b/") && !r.contains("a.png"), "{r}");
        let t = text(&mut p, "[Content_Types].xml");
        assert!(t.contains("\"/word/document.xml\"") && t.contains("\"/word/styles.xml\""), "{t}");
        assert!(text(&mut p, "_rels/.rels").contains("word/document.xml"));
        // Whatever the cut, and with things changed: it does not break.
        for i in 0..b.len() {
            if let Some(x) = salvage(&b[..i]) {
                Package::from_bytes(x).unwrap();
            }
            let mut c = b.clone();
            c[i] ^= 0x55;
            let _ = salvage(&c);
        }
        assert_eq!(salvage(b"PK\x03\x04"), None);
        assert_eq!(salvage(&[]), None);
    }
    #[test]
    fn a_sheet_that_did_not_come_is_empty() {
        let mut q = Package::new(&[("xl/_rels/workbook.xml.rels", "<Relationships xmlns=\"r\"><Relationship Id=\"a\" Type=\"x/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>"), ("xl/workbook.xml", "<workbook/>")]);
        let b = q.write().unwrap();
        let end = memchr::memmem::find(&b, b"PK\x01\x02").unwrap();
        let mut p = Package::from_bytes(salvage(&b[..end]).unwrap()).unwrap();
        assert!(text(&mut p, "xl/worksheets/sheet1.xml").contains("<sheetData/>"));
    }
}
