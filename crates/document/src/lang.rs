//! Language of the text (`w:lang`), stored as a small number so `PropC` does not grow.
use std::sync::{Arc, Mutex};

/// No language in the file: the document's applies.
pub const UNSPECIFIED: u16 = 0;
/// `w:noProof`: not checked.
pub const NO_PROOFING: u16 = 1;
/// A file with thousands of made-up languages does not fill memory.
const MAX: usize = 512;

static TABLE: Mutex<Vec<Arc<str>>> = Mutex::new(Vec::new());

/// Number of a code such as `es-ES`.
pub fn number(s: &str) -> u16 {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("x-none") || s.len() > 20 {
        return UNSPECIFIED;
    }
    if s.eq_ignore_ascii_case("zxx") {
        return NO_PROOFING;
    }
    let Ok(mut t) = TABLE.lock() else { return UNSPECIFIED };
    if let Some(i) = t.iter().position(|x| x.eq_ignore_ascii_case(s)) {
        return i as u16 + 2;
    }
    if t.len() >= MAX {
        return UNSPECIFIED;
    }
    t.push(s.into());
    t.len() as u16 + 1
}

/// Code of a number; nothing for the two special ones.
pub fn name(n: u16) -> Option<Arc<str>> {
    let i = n.checked_sub(2)? as usize;
    TABLE.lock().ok()?.get(i).cloned()
}

/// The text of the body that says no language, until there is enough to tell which one it is.
pub fn undeclared(d: &crate::Document) -> Vec<&str> {
    let (mut v, mut long) = (vec![], 0);
    for s in &d.sections {
        crate::paragraphs(&s.blocks, &mut |p| {
            for t in &p.chunks {
                if let (crate::RunContent::Text(x), UNSPECIFIED, true) = (&t.content, t.prop.lang, long < 40_000) {
                    long += x.len();
                    v.push(&**x);
                }
            }
        });
    }
    v
}

/// Language tag most used in the text of the body.
pub fn main_language(d: &crate::Document) -> Option<String> {
    let mut count: std::collections::HashMap<u16, usize> = Default::default();
    for s in &d.sections {
        crate::paragraphs(&s.blocks, &mut |p| {
            for t in &p.chunks {
                if let crate::RunContent::Text(x) = &t.content {
                    *count.entry(t.prop.lang).or_default() += x.len();
                }
            }
        });
    }
    let (n, _) = count.into_iter().filter(|(n, _)| *n >= 2).max_by_key(|(n, c)| (*c, *n))?;
    let tag = name(n)?;
    let ok = !tag.is_empty() && tag.len() < 36 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ok.then(|| tag.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_numbers() {
        let a = number("es-ES");
        assert!(a >= 2);
        assert_eq!(number("ES-es"), a);
        assert_eq!(name(a).as_deref(), Some("es-ES"));
        assert_ne!(number("en-US"), a);
        assert_eq!(number("zxx"), NO_PROOFING);
        assert_eq!(number(" "), UNSPECIFIED);
        assert_eq!(name(UNSPECIFIED), None);
        assert_eq!(name(NO_PROOFING), None);
    }
    #[test]
    fn lang_and_noproof_in_format() {
        let e = crate::styles::Styles::read(None, Default::default());
        let rpr = |x: &str| ooxml::xml::Node::read(format!("<w:rPr xmlns:w=\"w\">{x}</w:rPr>").as_bytes()).unwrap();
        let mut c = crate::PropC::default();
        e.apply_char(&mut c, &rpr(r#"<w:lang w:val="en-US" w:eastAsia="zh-CN"/>"#));
        assert_eq!(name(c.lang).as_deref(), Some("en-US"));
        // noProof before lang in the same rPr: noProof wins.
        e.apply_char(&mut c, &rpr(r#"<w:noProof/><w:lang w:val="es-ES"/>"#));
        assert_eq!(c.lang, NO_PROOFING);
        // Removing it lets the language count again.
        e.apply_char(&mut c, &rpr(r#"<w:noProof w:val="0"/><w:lang w:val="ca-ES"/>"#));
        assert_eq!(name(c.lang).as_deref(), Some("ca-ES"));
        // x-none does not erase what was there.
        e.apply_char(&mut c, &rpr(r#"<w:lang w:val="x-none"/>"#));
        assert_eq!(name(c.lang).as_deref(), Some("ca-ES"));
    }
}
