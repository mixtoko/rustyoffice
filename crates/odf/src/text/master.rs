//! Master documents (`.odm`): a text with sections that are other files, its chapters. Here only
//! what the master says; the files are read, and put in their places, by who opens it.
use super::dom::{self, E, H};
use super::*;

const MIME: &[u8] = b"application/vnd.oasis.opendocument.text-master";
/// Around the number of a chapter, in the paragraph that is left in its place.
const MARK: [char; 2] = ['\u{F8E0}', '\u{F8E1}'];

/// A chapter of a master document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chapter {
    /// As it is written: from outside, and not to be trusted.
    pub href: String,
    /// Only a section of that file.
    pub part: bool,
}
/// Whether a file is a master document. The standard puts its kind in the first bytes, which are
/// enough; only an odd file, given whole, is opened to look for it.
pub fn is_master(b: &[u8]) -> bool {
    if b.starts_with(b"PK\x03\x04") && (b.get(30..38) != Some(b"mimetype") || b.get(8..10) != Some(&[0, 0])) {
        return ooxml::Package::from_bytes(b.to_vec()).is_ok_and(|mut q| q.part("mimetype").is_ok_and(|m| m.trim_ascii_start().starts_with(MIME)));
    }
    b.starts_with(b"PK\x03\x04") && b.get(30..38) == Some(b"mimetype") && b.get(28..30).is_some_and(|n| b.get(38 + u16::from_le_bytes([n[0], n[1]]) as usize..).is_some_and(|b| b.starts_with(MIME)))
}
/// The text of the paragraph that marks the place of a chapter.
pub fn chapter_mark(k: usize) -> String {
    format!("{}{k}{}", MARK[0], MARK[1])
}
/// Goes through the linked sections in order, without looking inside them.
fn linked(e: &mut E, f: &mut dyn FnMut(&mut E)) {
    for h in &mut e.h {
        if let H::E(x) = h {
            if x.is("text:section") && x.child("text:section-source").is_some() {
                f(x);
            } else {
                linked(x, f);
            }
        }
    }
}
/// The chapters of a master document, in order.
pub fn chapters(b: &[u8]) -> Result<Vec<Chapter>, String> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let mut root = dom::read(&q.part("content.xml").map_err(|e| e.to_string())?)?;
    let mut v = vec![];
    linked(&mut root, &mut |x| {
        if let Some(s) = x.child("text:section-source") {
            let a = |k: &str| s.attr(k).unwrap_or("").trim().to_string();
            v.push(Chapter { href: a("xlink:href"), part: !a("text:section-name").is_empty() });
        }
    });
    Ok(v)
}
/// The master as DOCX: a paragraph with `chapter_mark` for each chapter there is a file for, and
/// for the others what the master itself keeps of them.
pub fn master_to_docx(b: &[u8], found: &[bool]) -> ConvResult {
    let mut k = 0;
    let doc = odt_read::read_changed(b, &mut |root| {
        linked(root, &mut |x| {
            if found.get(k) == Some(&true) {
                *x = E { n: "text:p".into(), a: vec![], h: vec![H::T(chapter_mark(k))] };
            } else {
                x.h.retain(|h| !matches!(h, H::E(s) if s.is("text:section-source")));
            }
            k += 1;
        })
    })?;
    let bytes = docx_write::write(&doc)?;
    Ok(Converted { bytes, warnings: doc.warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn master(body: &str) -> Vec<u8> {
        let mut q = ooxml::Package::from_bytes(super::super::tests::odt("", "", body, "")).unwrap();
        q.set("mimetype", MIME.to_vec());
        let parts: Vec<(String, Vec<u8>)> = std::iter::once("mimetype".to_string()).chain(q.names().filter(|n| *n != "mimetype").map(String::from).collect::<Vec<_>>()).map(|n| (n.clone(), q.part(&n).unwrap())).collect();
        zip(parts, true).unwrap()
    }
    #[test]
    fn chapters_and_their_places() {
        let s = |href: &str, more: &str, text: &str| format!("<text:section text:name=\"{href}\" text:protected=\"true\"><text:section-source xlink:href=\"{href}\"{more}/>{text}</text:section>");
        let body = format!("<text:p>Title</text:p>{}<text:p>between</text:p>{}{}", s("../a.odt", "", "<text:p>old</text:p>"), s("../b.odt", "", "<text:p>kept</text:p>"), s("../c.odt", " text:section-name=\"X\"", ""));
        let b = master(&body);
        assert!(is_master(&b) && !is_master(&super::super::tests::odt("", "", &body, "")) && !is_master(b"PK\x03\x04"));
        assert_eq!(crate::kind(&b), Some(crate::Kind::Text));
        let v = chapters(&b).unwrap();
        assert_eq!(v.iter().map(|c| (c.href.as_str(), c.part)).collect::<Vec<_>>(), [("../a.odt", false), ("../b.odt", false), ("../c.odt", true)]);
        let r = master_to_docx(&b, &[true, false, false]).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let x = String::from_utf8(ooxml::Package::from_bytes(r.bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
        assert!(x.contains(&chapter_mark(0)) && !x.contains("old") && x.contains("kept") && x.contains("between"), "{x}");
    }
}
