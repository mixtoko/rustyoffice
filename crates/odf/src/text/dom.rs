//! XML tree with mixed content and the usual prefixes, for reading ODF and DOCX.
//!
//! ODF mixes text and elements inside a paragraph (`a <text:s/>b`), so the exact order of the
//! children is needed. Prefixes are changed to the usual ones (`text:`, `w:`…) according to the
//! declared namespace, so we do not depend on what the file's author called them.
use ooxml::xml::unescape;

const MAX_DEPTH: usize = 256;
const MAX_NODES: usize = 8_000_000;

#[derive(Debug, Default, Clone)]
pub struct E {
    /// With the normalised prefix.
    pub n: String,
    pub a: Vec<(String, String)>,
    pub h: Vec<H>,
}
#[derive(Debug, Clone)]
pub enum H {
    E(E),
    T(String),
}

const NAMESPACES: &[(&str, &str)] = &[
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
    ("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0", "fo"),
    ("urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0", "svg"),
    ("urn:oasis:names:tc:opendocument:xmlns:meta:1.0", "meta"),
    ("urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0", "number"),
    ("urn:oasis:names:tc:opendocument:xmlns:form:1.0", "form"),
    ("urn:oasis:names:tc:opendocument:xmlns:config:1.0", "config"),
    ("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0", "manifest"),
    ("urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0", "loext"),
    ("urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0", "field"),
    ("http://schemas.microsoft.com/office/word/2010/wordml", "w14"),
    ("http://schemas.microsoft.com/office/word/2012/wordml", "w15"),
    ("http://openoffice.org/2010/draw", "drawooo"),
    ("http://www.w3.org/1999/xlink", "xlink"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://purl.org/dc/terms/", "dcterms"),
    ("http://schemas.openxmlformats.org/wordprocessingml/2006/main", "w"),
    ("http://purl.oclc.org/ooxml/wordprocessingml/main", "w"),
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "r"),
    ("http://purl.oclc.org/ooxml/officeDocument/relationships", "r"),
    ("http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing", "wp"),
    ("http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing", "wp"),
    ("http://schemas.openxmlformats.org/drawingml/2006/main", "a"),
    ("http://purl.oclc.org/ooxml/drawingml/main", "a"),
    ("http://schemas.openxmlformats.org/drawingml/2006/picture", "pic"),
    ("http://purl.oclc.org/ooxml/drawingml/picture", "pic"),
    ("http://schemas.microsoft.com/office/word/2010/wordprocessingShape", "wps"),
    ("http://schemas.microsoft.com/office/word/2010/wordprocessingGroup", "wpg"),
    ("http://schemas.openxmlformats.org/markup-compatibility/2006", "mc"),
    ("urn:schemas-microsoft-com:vml", "v"),
    ("http://schemas.openxmlformats.org/officeDocument/2006/math", "m"),
    ("http://schemas.openxmlformats.org/package/2006/metadata/core-properties", "cp"),
];

impl E {
    pub fn is(&self, n: &str) -> bool {
        self.n == n
    }
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.a.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
    }
    pub fn elems(&self) -> impl Iterator<Item = &E> {
        self.h.iter().filter_map(|h| if let H::E(e) = h { Some(e) } else { None })
    }
    pub fn child(&self, n: &str) -> Option<&E> {
        self.elems().find(|e| e.n == n)
    }
    pub fn children<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a E> {
        self.elems().filter(move |e| e.n == n)
    }
    pub fn path(&self, p: &[&str]) -> Option<&E> {
        p.iter().try_fold(self, |e, n| e.child(n))
    }
    /// First descendant with that name.
    pub fn find(&self, n: &str) -> Option<&E> {
        self.elems().find_map(|e| if e.n == n { Some(e) } else { e.find(n) })
    }
    /// All the text inside, concatenated.
    pub fn text(&self) -> String {
        let mut o = String::new();
        self.text_into(&mut o);
        o
    }
    fn text_into(&self, o: &mut String) {
        for h in &self.h {
            match h {
                H::T(t) => o.push_str(t),
                H::E(e) => e.text_into(o),
            }
        }
    }
}

/// Elements of a table with a name of their own inside a shape, as ODF has none there.
const IN_SHAPES: [&str; 7] = ["table", "table-column", "table-columns", "table-row", "table-header-rows", "table-cell", "covered-table-cell"];

/// Reads a whole XML document. No DOCTYPE (avoids expanding entities), with depth and size limits.
pub fn read(b: &[u8]) -> Result<E, String> {
    read_whole(b).map(|x| x.0)
}
/// The same, and `true` if it ended too soon: there is more after it, which is not in it.
pub fn read_whole(b: &[u8]) -> Result<(E, bool), String> {
    let bad = |s: &str| format!("XML dañado: {s}");
    let s = String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b));
    let s: &str = &s;
    // File prefix → normal prefix. The declarations are almost always on the root,
    // so one table for the whole file is enough.
    let mut mapping: Vec<(String, String)> = vec![];
    let mut stack: Vec<E> = vec![];
    let mut nodes = 0usize;
    let mut i = 0;
    while i < s.len() {
        let r = &s[i..];
        if !r.starts_with('<') {
            let n = r.find('<').unwrap_or(r.len());
            if let Some(p) = stack.last_mut() {
                let t = unescape(r[..n].as_bytes());
                if let Some(H::T(x)) = p.h.last_mut() {
                    x.push_str(&t);
                } else {
                    p.h.push(H::T(t.into_owned()));
                }
            }
            i += n;
            continue;
        }
        if r.starts_with("<!--") {
            i += r.find("-->").ok_or_else(|| bad("comentario sin cerrar"))? + 3;
            continue;
        }
        if let Some(c) = r.strip_prefix("<![CDATA[") {
            let f = c.find("]]>").ok_or_else(|| bad("CDATA sin cerrar"))?;
            if let Some(p) = stack.last_mut() {
                match p.h.last_mut() {
                    Some(H::T(x)) => x.push_str(&c[..f]),
                    _ => p.h.push(H::T(c[..f].to_string())),
                }
            }
            i += 9 + f + 3;
            continue;
        }
        if r.starts_with("<?") {
            i += r.find("?>").ok_or_else(|| bad("instrucción sin cerrar"))? + 2;
            continue;
        }
        if r.starts_with("<!") {
            return Err(bad("tiene DOCTYPE"));
        }
        let mut q = 0u8;
        let f = r
            .bytes()
            .position(|c| {
                if q != 0 {
                    if c == q {
                        q = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    q = c;
                } else if c == b'>' {
                    return true;
                }
                false
            })
            .ok_or_else(|| bad("etiqueta sin cerrar"))?;
        i += f + 1;
        let t = &r[1..f];
        if let Some(n) = t.strip_prefix('/') {
            let e = stack.pop().ok_or_else(|| bad("cierre de más"))?;
            let _ = n;
            match stack.last_mut() {
                Some(p) => p.h.push(H::E(e)),
                None => return Ok((e, ooxml::tree::goes_on(&s[i..]))),
            }
            continue;
        }
        let (t, is_blank) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
        let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
        let raw_attrs = attributes(&t[k..]);
        for (a, v) in &raw_attrs {
            let p = if a == "xmlns" { Some("") } else { a.strip_prefix("xmlns:") };
            if let Some(p) = p {
                if let Some((_, c)) = NAMESPACES.iter().find(|(u, _)| *u == v.as_str()) {
                    mapping.retain(|(x, _)| x != p);
                    mapping.push((p.to_string(), c.to_string()));
                }
            }
        }
        let normal = |n: &str, elem: bool| -> String {
            let (p, l) = n.split_once(':').unwrap_or(("", n));
            // An unprefixed attribute has no namespace.
            if p.is_empty() && !elem {
                return n.to_string();
            }
            match mapping.iter().find(|(x, _)| x == p) {
                Some((_, c)) if c != p => format!("{c}:{l}"),
                _ => n.to_string(),
            }
        };
        let mut e = E { n: normal(&t[..k], true), a: raw_attrs.into_iter().filter(|(a, _)| !a.starts_with("xmlns")).map(|(a, v)| (normal(&a, false), v)).collect(), h: vec![] };
        // The tables that LibreOffice writes inside a shape are as the others.
        if let Some(n) = e.n.strip_prefix("loext:").filter(|n| IN_SHAPES.contains(n)) {
            e.n = format!("table:{n}");
        }
        crate::slides::dom::drop_endless(&e.n, &mut e.a);
        nodes += 1 + e.a.len();
        if stack.len() >= MAX_DEPTH {
            return Err("El documento está anidado demasiado hondo.".into());
        }
        if nodes > MAX_NODES {
            return Err("El documento es demasiado grande.".into());
        }
        if is_blank {
            match stack.last_mut() {
                Some(p) => p.h.push(H::E(e)),
                None => return Ok((e, ooxml::tree::goes_on(&s[i..]))),
            }
        } else {
            stack.push(e);
        }
    }
    Err(bad("incompleto"))
}

fn attributes(mut r: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    while let Some(i) = r.find('=') {
        let k = r[..i].trim();
        let Some(q) = r[i + 1..].find(['"', '\'']) else { break };
        let begin = i + 1 + q + 1;
        let Some(f) = r[begin..].find(r.as_bytes()[begin - 1] as char) else { break };
        v.push((k.to_string(), unescape(r[begin..begin + f].as_bytes()).into_owned()));
        r = &r[begin + f + 1..];
    }
    v
}

/// Escapes text and attributes.
pub fn xml_escape(s: &str) -> String {
    ooxml::tree::escape(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_goes_on_after_its_end_is_said() {
        let cut = |x: &str| (read_whole(x.as_bytes()).unwrap().1, crate::slides::dom::read_whole(x.as_bytes()).unwrap().1);
        for x in ["<a><b/></a>", "<a/>\n", "<?xml version=\"1.0\"?><a>x</a> <!-- <b/> --><?c d?>\n"] {
            assert_eq!(cut(x), (false, false), "{x}");
        }
        for x in ["<a><b/></b></a>", "<a><b>1</b></b><b>2</b></a>", "<a/><b/>", "<a/><!-- <b/>"] {
            assert_eq!(cut(x), (true, true), "{x}");
        }
    }
    #[test]
    fn mixed_and_prefixes() {
        let x = r#"<?xml version="1.0"?><o:doc xmlns:o="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:t="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><t:p t:style-name="P&amp;1">a <t:s t:c="2"/>b<![CDATA[<c>]]></t:p></o:doc>"#;
        let e = read(x.as_bytes()).unwrap();
        assert_eq!(e.n, "office:doc");
        let p = e.child("text:p").unwrap();
        assert_eq!(p.attr("text:style-name"), Some("P&1"));
        assert_eq!(p.h.len(), 3);
        assert_eq!(p.text(), "a b<c>");
        assert!(read(b"<!DOCTYPE x><x/>").is_err());
        assert!(read("<a>".repeat(400).as_bytes()).is_err());
        assert!(read(b"<a").is_err());
    }
}
