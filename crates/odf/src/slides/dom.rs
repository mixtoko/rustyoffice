//! Small XML tree that keeps the order of text mixed with elements (ODF requires it).
//!
//! Prefixes are normalised by their namespace: `draw:frame` is always `draw:frame`
//! even if the file declares it with another prefix.
use ooxml::xml::unescape;
use std::sync::Arc;

const MAX_DEPTH: usize = 200;
const MAX_NODES: usize = 4_000_000;

/// Of an element or of an attribute: the same few are in every shape, and each is kept once.
pub type Name = Arc<str>;
#[derive(Debug, Clone, Default)]
pub struct El {
    /// With the normalised prefix.
    pub n: Name,
    pub a: Vec<(Name, String)>,
    pub h: Vec<Node>,
}
#[derive(Debug, Clone)]
pub enum Node {
    E(El),
    T(String),
}

/// Usual prefixes for each known namespace.
const NAMESPACES: &[(&str, &str)] = &[
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
    ("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0", "fo"),
    ("http://www.w3.org/1999/xlink", "xlink"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("urn:oasis:names:tc:opendocument:xmlns:meta:1.0", "meta"),
    ("urn:oasis:names:tc:opendocument:xmlns:presentation:1.0", "presentation"),
    ("urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0", "svg"),
    ("urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0", "smil"),
    ("urn:oasis:names:tc:opendocument:xmlns:animation:1.0", "anim"),
    ("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0", "manifest"),
    ("urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0", "loext"),
    ("urn:oasis:names:tc:opendocument:xmlns:script:1.0", "script"),
    ("http://www.w3.org/2001/xml-events", "dom"),
    ("http://openoffice.org/2009/office", "officeooo"),
    (super::extras::URI, "ro"),
    ("urn:oasis:names:tc:opendocument:xmlns:config:1.0", "config"),
    ("http://openoffice.org/2010/draw", "drawooo"),
    ("http://schemas.openxmlformats.org/drawingml/2006/main", "a"),
    ("http://schemas.openxmlformats.org/presentationml/2006/main", "p"),
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "r"),
    ("http://schemas.openxmlformats.org/markup-compatibility/2006", "mc"),
    ("http://schemas.openxmlformats.org/package/2006/relationships", ""),
];

impl El {
    pub fn new(n: &str) -> El {
        El { n: n.into(), ..Default::default() }
    }
    pub fn is(&self, n: &str) -> bool {
        &*self.n == n
    }
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.a.iter().find(|(x, _)| &**x == k).map(|(_, v)| v.as_str())
    }
    pub fn elems(&self) -> impl DoubleEndedIterator<Item = &El> {
        self.h.iter().filter_map(|h| if let Node::E(e) = h { Some(e) } else { None })
    }
    pub fn child(&self, n: &str) -> Option<&El> {
        self.elems().find(|e| e.is(n))
    }
    pub fn all_items<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a El> {
        self.elems().filter(move |e| e.is(n))
    }
    pub fn path(&self, p: &[&str]) -> Option<&El> {
        p.iter().try_fold(self, |e, n| e.child(n))
    }
    /// First descendant with that name.
    pub fn find(&self, n: &str) -> Option<&El> {
        self.elems().find_map(|e| if e.is(n) { Some(e) } else { e.find(n) })
    }
    /// All the text inside, concatenated.
    pub fn text(&self) -> String {
        let mut o = String::new();
        self.join(&mut o);
        o
    }
    fn join(&self, o: &mut String) {
        for h in &self.h {
            match h {
                Node::T(t) => o.push_str(t),
                Node::E(e) => e.join(o),
            }
        }
    }
}

/// Longest attribute of a style. It is read again for each paragraph or shape that has the style, so in a
/// broken file a number with a million digits took a minute.
const MAX_LOOK: usize = 2000;
pub fn drop_endless<K: AsRef<str>>(name: &str, a: &mut Vec<(K, String)>) {
    // Not the condition of a `style:map`, that may have a list, nor the address of a picture.
    let is_look = name.starts_with("style:") && !matches!(name, "style:map" | "style:background-image") || name.ends_with("-properties");
    // What is kept of another format has its own limit, and is read once.
    let endless = |a: &(K, String)| a.1.len() > MAX_LOOK && !matches!(a.0.as_ref(), "ro:word" | "ro:ppt");
    if is_look && a.iter().any(endless) {
        a.retain(|a| !endless(a));
    }
}

/// Reads a whole XML document. The data is untrusted: depth and node limits, no DOCTYPE.
pub fn read(b: &[u8]) -> Result<El, String> {
    read_whole(b).map(|x| x.0)
}
/// The same, and `true` if it ended too soon: there is more after it, which is not in it.
pub fn read_whole(b: &[u8]) -> Result<(El, bool), String> {
    let s = String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b));
    let s: &str = &s;
    let bad = || "XML dañado".to_string();
    let mut stack: Vec<El> = vec![];
    // File prefix → normalised prefix. Almost always everything is declared on the root.
    let mut prefixes: Vec<(String, String)> = vec![];
    let mut nodes = 0usize;
    let mut gathered = vec![];
    let mut names = Names::default();
    let mut i = 0;
    let bs = s.as_bytes();
    while i < bs.len() {
        if bs[i] != b'<' {
            let f = s[i..].find('<').map_or(bs.len(), |f| i + f);
            if let Some(p) = stack.last_mut() {
                let t = unescape(&bs[i..f]);
                match p.h.last_mut() {
                    Some(Node::T(x)) => x.push_str(&t),
                    _ => put(p, Node::T(t.into_owned())),
                }
            }
            i = f;
            continue;
        }
        let r = &s[i..];
        if r.starts_with("<!--") {
            i += r.find("-->").ok_or_else(bad)? + 3;
        } else if let Some(c) = r.strip_prefix("<![CDATA[") {
            let f = c.find("]]>").ok_or_else(bad)?;
            if let Some(p) = stack.last_mut() {
                p.h.push(Node::T(c[..f].to_string()));
            }
            i += 9 + f + 3;
        } else if r.starts_with("<?") {
            i += r.find("?>").ok_or_else(bad)? + 2;
        } else if r.starts_with("<!") {
            return Err("XML con DOCTYPE".into());
        } else if let Some(c) = r.strip_prefix("</") {
            let f = c.find('>').ok_or_else(bad)?;
            i += 2 + f + 1;
            let mut e = stack.pop().ok_or_else(bad)?;
            if e.n.ends_with("-properties") && !e.h.is_empty() {
                join_theme(&mut e);
            }
            match stack.last_mut() {
                Some(p) => put(p, Node::E(e)),
                None => return Ok((e, ooxml::tree::goes_on(&s[i..]))),
            }
        } else {
            // Opening tag: the quotes of the attributes must be skipped.
            let mut q = 0u8;
            let f = r.bytes().position(|c| {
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
            });
            let f = f.ok_or_else(bad)?;
            i += f + 1;
            let t = &r[1..f];
            let (t, is_blank) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
            let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
            let mut e = El { n: names.get(&t[..k]), a: attributes(&t[k..], &mut names, &mut gathered), h: vec![] };
            nodes += 1 + e.a.len();
            if nodes > MAX_NODES || stack.len() >= MAX_DEPTH {
                return Err("XML demasiado grande o profundo".into());
            }
            for (k, v) in &e.a {
                let p = if &**k == "xmlns" { Some("") } else { k.strip_prefix("xmlns:") };
                if let Some(p) = p {
                    if let Some((_, canon)) = NAMESPACES.iter().find(|(u, _)| u == v) {
                        if p != *canon {
                            prefixes.retain(|x| x.0 != p);
                            prefixes.push((p.to_string(), canon.to_string()));
                        }
                    }
                }
            }
            if !prefixes.is_empty() {
                e.n = names.get(&normal(&e.n, &prefixes, true));
                for (k, _) in e.a.iter_mut() {
                    if k.contains(':') && !k.starts_with("xmlns") {
                        *k = names.get(&normal(k, &prefixes, false));
                    }
                }
            }
            drop_endless(&e.n, &mut e.a);
            if is_blank {
                if e.is("loext:gradient-stop") {
                    join_stop(&mut e);
                }
                match stack.last_mut() {
                    Some(p) => put(p, Node::E(e)),
                    None => return Ok((e, ooxml::tree::goes_on(&s[i..]))),
                }
            } else {
                stack.push(e);
            }
        }
    }
    Err(bad())
}

/// The same for a stop of a gradient, that has it in an attribute.
fn join_stop(e: &mut El) {
    let of = e.attr(crate::theme_color::BESIDE).and_then(|v| v.parse::<u8>().ok()).map(|k| format!("@{k}"));
    if let (Some(s), Some(c)) = (of, e.a.iter_mut().find(|a| &*a.0 == "loext:color-value")) {
        c.1.push_str(&s);
    }
}
/// A colour that says beside it that it is of the theme says it after itself.
pub fn join_theme(e: &mut El) {
    let v: Vec<_> = e.elems().filter_map(|x| crate::theme_color::joined(&x.n, &|k| x.attr(k), x.elems().filter_map(|t| Some((t.attr("loext:type")?, t.attr("loext:value")?))))).collect();
    for (k, s) in v {
        e.a.iter_mut().filter(|a| &*a.0 == k).for_each(|a| a.1.push_str(&s));
    }
}

/// A fixed colour that LibreOffice says to be of the theme: it gives it what its style says of its own one, so
/// the colour that is seen is not the one of the theme. `ok` tells those that are.
pub fn only_theme(e: &mut El, ok: &dyn Fn(u32) -> bool) {
    for (_, v) in e.a.iter_mut().filter(|a| a.1.starts_with('#') && a.1.contains('@')) {
        if crate::theme_color::parse(v).is_some_and(|c| !ok(c)) {
            v.truncate(v.find('@').unwrap_or(v.len()));
        }
    }
    for h in &mut e.h {
        if let Node::E(x) = h {
            only_theme(x, ok);
        }
    }
}

fn normal(n: &str, prefixes: &[(String, String)], element: bool) -> String {
    let (p, l) = n.split_once(':').unwrap_or(("", n));
    if p.is_empty() && !element {
        return n.into();
    }
    match prefixes.iter().find(|x| x.0 == p) {
        Some((_, c)) if c.is_empty() => l.into(),
        Some((_, c)) => format!("{c}:{l}"),
        None => n.into(),
    }
}

/// The last names seen, each in the place its length and some of its letters give it. Two that
/// share a place only take more memory.
struct Names([Option<Name>; 256]);
impl Default for Names {
    fn default() -> Self {
        Names([const { None }; 256])
    }
}
impl Names {
    fn get(&mut self, n: &str) -> Name {
        let b = n.as_bytes();
        let at = |i: usize| b.get(i).map_or(0, |c| *c as usize);
        let half = b.len() / 2;
        let place = &mut self.0[(b.len() + at(b.len().wrapping_sub(1)) * 7 + at(half) * 31 + at(half + half / 2) * 101) % 256];
        match place {
            Some(x) if **x == *n => x.clone(),
            _ => place.insert(n.into()).clone(),
        }
    }
}
/// With no room to spare: there may be millions of them. `v` is only to gather them.
fn attributes(mut r: &str, names: &mut Names, v: &mut Vec<(Name, String)>) -> Vec<(Name, String)> {
    while let Some(i) = r.find('=') {
        let k = r[..i].trim();
        let rest = r[i + 1..].trim_start();
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(f) = rest[1..].find(q) else { break };
        v.push((names.get(k), unescape(&rest.as_bytes()[1..1 + f]).into_owned()));
        r = &rest[1 + f + 1..];
    }
    let mut o = Vec::with_capacity(v.len());
    o.append(v);
    o
}
fn put(e: &mut El, n: Node) {
    // Most have only one, and a vector starts with room for four.
    if e.h.is_empty() {
        e.h.reserve_exact(1);
    }
    e.h.push(n);
}

/// Text escaped for XML (content and attributes).
pub fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' => o.push(c),
            // XML 1.0 does not allow the other control characters.
            c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
    o
}

/// XML text being written, and the language of what is written in it (none, that of the program).
#[derive(Default)]
pub struct Xml(pub String, pub Option<super::language::Lang>, pub Option<String>);
impl Xml {
    /// The attribute of a run in that language, or in its own.
    pub fn lang(&self, own: Option<super::language::Lang>) -> String {
        if own == Some(super::language::Lang::NONE) {
            return self.lang(None) + " noProof=\"1\"";
        }
        match own.or(self.1) {
            Some(l) => format!(" lang=\"{}\"", l.as_str()),
            None => format!(" lang=\"{}\"", ooxml::text_language()),
        }
    }
    pub fn text(&mut self, t: &str) {
        self.0.push_str(&xml_escape(t));
    }
    pub fn raw(&mut self, t: &str) {
        self.0.push_str(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_text_and_prefixes() {
        let x = read("<?xml version='1.0'?><o:raiz xmlns:o='urn:oasis:names:tc:opendocument:xmlns:text:1.0' o:a='1 &amp; 2'>uno <o:s>dos</o:s> tres<![CDATA[<x>]]></o:raiz>".as_bytes()).unwrap();
        assert_eq!(&*x.n, "text:raiz");
        assert_eq!(x.attr("text:a"), Some("1 & 2"));
        assert_eq!(x.text(), "uno dos tres<x>");
        assert!(matches!(&x.h[1], Node::E(e) if e.is("text:s")));
        assert!(read(b"<!DOCTYPE a><a/>").is_err());
        assert!(read(b"<a><b>").is_err());
        assert!(read("<a>".repeat(1000).as_bytes()).is_err());
        assert!(read(b"").is_err());
    }
}
