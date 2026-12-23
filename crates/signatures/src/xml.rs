//! A strict XML reader for signatures: a tokenizer with namespaces, and a small tree.
//!
//! Strict because what is canonicalized and hashed must be exactly what the file says: no
//! DOCTYPE (so no entities other than the five predefined ones and no defaulted attributes),
//! UTF-8 only, no duplicate attributes, every prefix bound, one root. Anything else is an error
//! and makes the signature fail; nothing is guessed. Depth and counts are bounded.
use ooxml::light_sort::LightSort as _;
use crate::Error;
use std::borrow::Cow;

pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub depth: usize,
    /// Elements, text pieces and the like, at most.
    pub nodes: usize,
    pub attributes: usize,
}

impl Limits {
    /// For signature documents.
    pub const SIGNATURE: Limits = Limits { depth: 64, nodes: 200_000, attributes: 64 };
    /// For the parts of a document being hashed: as deep as the readers of the suite allow.
    pub const PART: Limits = Limits { depth: 256, nodes: usize::MAX, attributes: 4096 };
}

fn bad(w: impl Into<String>) -> Error {
    Error::Malformed(format!("XML: {}", w.into()))
}

/// A namespace URI, shared by every name in its scope (one long URI is not copied for each).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ns(std::sync::Arc<str>);

impl std::ops::Deref for Ns {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}
impl From<&str> for Ns {
    fn from(s: &str) -> Ns {
        Ns(s.into())
    }
}
impl Ns {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl PartialEq<str> for Ns {
    fn eq(&self, o: &str) -> bool {
        &*self.0 == o
    }
}
impl PartialEq<&str> for Ns {
    fn eq(&self, o: &&str) -> bool {
        &*self.0 == *o
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    /// As written: `prefix:local` or `local`.
    pub name: String,
    pub value: String,
    /// The namespace of a prefixed attribute; empty for unprefixed ones.
    pub ns: Ns,
}

impl Attr {
    pub fn local(&self) -> &str {
        self.name.rsplit_once(':').map_or(&self.name, |x| x.1)
    }
    pub fn prefix(&self) -> &str {
        self.name.split_once(':').map_or("", |x| x.0)
    }
}

/// A start tag with its namespaces worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub name: String,
    pub ns: Ns,
    /// The namespace declarations of this element, (prefix, URI); "" is the default one.
    pub decls: Vec<(String, String)>,
    /// The other attributes.
    pub attrs: Vec<Attr>,
    pub empty: bool,
}

impl Start {
    pub fn local(&self) -> &str {
        self.name.rsplit_once(':').map_or(&self.name, |x| x.1)
    }
    pub fn prefix(&self) -> &str {
        self.name.split_once(':').map_or("", |x| x.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Start(Start),
    End,
    Text(String),
    Pi(String, String),
    Comment(String),
}

/// The tokenizer. `scope()` gives the namespaces in scope of the element just started.
pub struct Parser<'a> {
    s: &'a str,
    at: usize,
    /// Names of the open elements, and how many declarations each pushed.
    open: Vec<(String, usize)>,
    /// Namespace bindings in scope, innermost last.
    bindings: Vec<(Ns, Ns)>,
    limits: Limits,
    nodes: usize,
    root_seen: bool,
    pending_end: bool,
}

fn is_name_char(c: char) -> bool {
    !(c.is_whitespace() || matches!(c, '<' | '>' | '/' | '=' | '"' | '\'' | '&' | '?' | '!' | '[' | ']' | '(' | ')' | ',' | ';' | '\0'))
}

fn check_name(n: &str) -> Result<(), Error> {
    let ok = !n.is_empty() && n.chars().all(is_name_char) && !n.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') && n.matches(':').count() <= 1 && !n.starts_with(':') && !n.ends_with(':');
    if ok {
        Ok(())
    } else {
        Err(bad(format!("bad name {:?}", n.chars().take(40).collect::<String>())))
    }
}

/// Expands the references of text or of an attribute value; `attr`: also normalizes
/// whitespace as XML 1.0 does for attributes of type CDATA.
fn expand(raw: &str, attr: bool) -> Result<Cow<'_, str>, Error> {
    let needs = raw.bytes().any(|b| b == b'&' || b == b'\r' || attr && (b == b'\n' || b == b'\t'));
    if !needs {
        return Ok(Cow::Borrowed(raw));
    }
    let mut out = String::with_capacity(raw.len());
    let mut it = raw.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '&' => {
                let rest = &raw[i + 1..];
                let end = rest.find(';').filter(|&e| e <= 12).ok_or_else(|| bad("bad reference"))?;
                let r = &rest[..end];
                let ch = match r {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ if r.starts_with("#x") => u32::from_str_radix(&r[2..], 16).ok().and_then(char::from_u32).ok_or_else(|| bad("bad character reference"))?,
                    _ if r.starts_with('#') => r[1..].parse::<u32>().ok().and_then(char::from_u32).ok_or_else(|| bad("bad character reference"))?,
                    _ => return Err(bad("undeclared entity")),
                };
                if ch == '\0' {
                    return Err(bad("NUL character"));
                }
                out.push(ch);
                for _ in 0..end + 1 {
                    it.next();
                }
            }
            '\r' => {
                // Line ends: CR LF and a lone CR are LF.
                if it.peek().is_some_and(|x| x.1 == '\n') {
                    it.next();
                }
                out.push(if attr { ' ' } else { '\n' });
            }
            '\n' | '\t' if attr => out.push(' '),
            _ => out.push(c),
        }
    }
    Ok(Cow::Owned(out))
}

fn normalize_newlines(s: &str) -> Cow<'_, str> {
    if s.contains('\r') {
        Cow::Owned(s.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(s)
    }
}

impl<'a> Parser<'a> {
    /// A parser for UTF-8 bytes; anything else is refused.
    pub fn new(b: &'a [u8], limits: Limits) -> Result<Parser<'a>, Error> {
        let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
        if b.starts_with(&[0xFE, 0xFF]) || b.starts_with(&[0xFF, 0xFE]) {
            return Err(Error::Unsupported("XML in UTF-16".into()));
        }
        let s = std::str::from_utf8(b).map_err(|_| bad("not UTF-8"))?;
        let mut p = Parser { s, at: 0, open: vec![], bindings: vec![], limits, nodes: 0, root_seen: false, pending_end: false };
        if s.starts_with("<?xml") && s[5..].starts_with(|c: char| c.is_whitespace()) {
            let end = s.find("?>").ok_or_else(|| bad("unterminated declaration"))?;
            let decl = &s[5..end];
            if let Some(i) = decl.find("encoding") {
                let v = decl[i + 8..].trim_start().trim_start_matches('=').trim_start();
                let mut chars = v.chars();
                let q = chars.next().unwrap_or('"');
                let enc = chars.as_str().split(q).next().unwrap_or("");
                if !enc.eq_ignore_ascii_case("utf-8") && !enc.eq_ignore_ascii_case("utf8") {
                    return Err(Error::Unsupported(format!("XML encoding {}", enc.chars().take(20).collect::<String>())));
                }
            }
            p.at = end + 2;
        }
        Ok(p)
    }

    /// The URI a prefix is bound to here ("" for the default namespace when there is none).
    pub fn resolve(&self, prefix: &str) -> Option<&str> {
        if prefix == "xml" {
            return Some(XML_NS);
        }
        self.bindings.iter().rev().find(|b| b.0 == prefix).map(|b| b.1.as_str()).or(if prefix.is_empty() { Some("") } else { None })
    }

    pub(crate) fn resolve_ns(&self, prefix: &str) -> Option<Ns> {
        match self.bindings.iter().rev().find(|b| b.0 == prefix) {
            _ if prefix == "xml" => Some(Ns::from(XML_NS)),
            Some(b) => Some(b.1.clone()),
            None => prefix.is_empty().then(Ns::default),
        }
    }

    /// Every binding in scope, innermost value for each prefix, sorted by prefix.
    pub fn scope(&self) -> Vec<(Ns, Ns)> {
        let mut v: Vec<(Ns, Ns)> = vec![];
        for (p, u) in self.bindings.iter().rev() {
            if !v.iter().any(|x| x.0 == *p) {
                v.push((p.clone(), u.clone()));
            }
        }
        v.light_sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
        v
    }

    pub fn depth(&self) -> usize {
        self.open.len()
    }

    fn count(&mut self) -> Result<(), Error> {
        self.nodes += 1;
        if self.nodes > self.limits.nodes {
            return Err(bad("too many nodes"));
        }
        Ok(())
    }

    /// The next event; `None` at the end of a well-formed document.
    pub fn next(&mut self) -> Result<Option<Event>, Error> {
        if self.pending_end {
            self.pending_end = false;
            self.close();
            return Ok(Some(Event::End));
        }
        let s = self.s;
        loop {
            if self.at >= s.len() {
                if !self.open.is_empty() {
                    return Err(bad("unclosed element"));
                }
                if !self.root_seen {
                    return Err(bad("no root element"));
                }
                return Ok(None);
            }
            let rest = &s[self.at..];
            if !rest.starts_with('<') {
                let end = memchr::memchr(b'<', rest.as_bytes()).unwrap_or(rest.len());
                let raw = &rest[..end];
                self.at += end;
                if self.open.is_empty() {
                    if raw.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')) {
                        continue;
                    }
                    return Err(bad("text outside the root element"));
                }
                if raw.contains("]]>") {
                    return Err(bad("]]> in text"));
                }
                self.count()?;
                return Ok(Some(Event::Text(expand(raw, false)?.into_owned())));
            }
            if let Some(r) = rest.strip_prefix("<!--") {
                let end = r.find("-->").ok_or_else(|| bad("unterminated comment"))?;
                self.at += 4 + end + 3;
                self.count()?;
                return Ok(Some(Event::Comment(normalize_newlines(&r[..end]).into_owned())));
            }
            if let Some(r) = rest.strip_prefix("<![CDATA[") {
                if self.open.is_empty() {
                    return Err(bad("CDATA outside the root element"));
                }
                let end = r.find("]]>").ok_or_else(|| bad("unterminated CDATA"))?;
                self.at += 9 + end + 3;
                self.count()?;
                return Ok(Some(Event::Text(normalize_newlines(&r[..end]).into_owned())));
            }
            if rest.starts_with("<!") {
                // DOCTYPE and anything like it: entities and defaulted attributes would change
                // what is canonicalized.
                return Err(Error::Unsupported("XML with a document type declaration".into()));
            }
            if let Some(r) = rest.strip_prefix("<?") {
                let end = r.find("?>").ok_or_else(|| bad("unterminated processing instruction"))?;
                let body = &r[..end];
                self.at += 2 + end + 2;
                let (target, data) = match body.find(|c: char| c.is_whitespace()) {
                    Some(i) => (&body[..i], body[i..].trim_start()),
                    None => (body, ""),
                };
                check_name(target)?;
                if target.eq_ignore_ascii_case("xml") {
                    return Err(bad("misplaced XML declaration"));
                }
                self.count()?;
                return Ok(Some(Event::Pi(target.into(), normalize_newlines(data).into_owned())));
            }
            if let Some(r) = rest.strip_prefix("</") {
                let end = r.find('>').ok_or_else(|| bad("unterminated end tag"))?;
                let name = r[..end].trim_end();
                self.at += 2 + end + 1;
                match self.open.last() {
                    Some((n, _)) if n == name => {}
                    _ => return Err(bad("end tag does not match")),
                }
                self.close();
                return Ok(Some(Event::End));
            }
            return self.start_tag().map(Some);
        }
    }

    fn close(&mut self) {
        if let Some((_, n)) = self.open.pop() {
            let keep = self.bindings.len() - n;
            self.bindings.truncate(keep);
        }
    }

    fn start_tag(&mut self) -> Result<Event, Error> {
        let s = self.s;
        let begin = self.at + 1;
        let mut i = begin;
        let b = s.as_bytes();
        while i < b.len() && is_name_char(b[i] as char) || i < b.len() && b[i] >= 0x80 {
            i += 1;
        }
        let name = &s[begin..i];
        check_name(name)?;
        if self.open.is_empty() && self.root_seen {
            return Err(bad("more than one root element"));
        }
        if self.open.len() >= self.limits.depth {
            return Err(bad("too deep"));
        }
        let mut raw_attrs: Vec<(&str, Cow<str>)> = vec![];
        let empty;
        loop {
            while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            match b.get(i) {
                None => return Err(bad("unterminated start tag")),
                Some(b'>') => {
                    empty = false;
                    i += 1;
                    break;
                }
                Some(b'/') if b.get(i + 1) == Some(&b'>') => {
                    empty = true;
                    i += 2;
                    break;
                }
                _ => {}
            }
            if !raw_attrs.is_empty() && !matches!(b[i - 1], b' ' | b'\t' | b'\r' | b'\n') {
                return Err(bad("attributes without space between them"));
            }
            let a0 = i;
            while i < b.len() && (is_name_char(b[i] as char) || b[i] >= 0x80) {
                i += 1;
            }
            let an = &s[a0..i];
            check_name(an)?;
            while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if b.get(i) != Some(&b'=') {
                return Err(bad("attribute without value"));
            }
            i += 1;
            while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            let q = *b.get(i).ok_or_else(|| bad("unterminated start tag"))?;
            if q != b'"' && q != b'\'' {
                return Err(bad("unquoted attribute"));
            }
            let v0 = i + 1;
            let v1 = v0 + memchr::memchr(q, &b[v0..]).ok_or_else(|| bad("unterminated attribute"))?;
            let raw = &s[v0..v1];
            if raw.contains('<') {
                return Err(bad("< in an attribute"));
            }
            i = v1 + 1;
            if raw_attrs.iter().any(|x| x.0 == an) {
                return Err(bad("duplicate attribute"));
            }
            if raw_attrs.len() >= self.limits.attributes {
                return Err(bad("too many attributes"));
            }
            raw_attrs.push((an, expand(raw, true)?));
        }
        self.at = i;
        self.count()?;
        let mut decls = vec![];
        let mut attrs = vec![];
        for (n, v) in raw_attrs {
            if n == "xmlns" {
                decls.push((String::new(), v.into_owned()));
            } else if let Some(p) = n.strip_prefix("xmlns:") {
                if v.is_empty() {
                    return Err(bad("prefix bound to nothing"));
                }
                if p == "xmlns" || (p == "xml") != (v == XML_NS) || v == XMLNS_NS {
                    return Err(bad("reserved prefix"));
                }
                decls.push((p.to_string(), v.into_owned()));
            } else {
                attrs.push(Attr { name: n.to_string(), value: v.into_owned(), ns: Ns::default() });
            }
        }
        // The xml prefix may be declared (to its only URI): it is not rendered by C14N.
        decls.retain(|d| d.0 != "xml");
        self.bindings.extend(decls.iter().map(|(p, u)| (Ns(p.as_str().into()), Ns(u.as_str().into()))));
        self.open.push((name.to_string(), decls.len()));
        self.root_seen = true;
        let prefix = name.split_once(':').map_or("", |x| x.0);
        let ns = self.resolve_ns(prefix).ok_or_else(|| bad("unbound prefix"))?;
        for a in &mut attrs {
            let p = a.prefix();
            if !p.is_empty() {
                a.ns = self.resolve_ns(p).ok_or_else(|| bad("unbound prefix"))?;
            }
        }
        for (j, a) in attrs.iter().enumerate() {
            if !a.ns.is_empty() && attrs[..j].iter().any(|x| x.ns == a.ns && x.local() == a.local()) {
                return Err(bad("duplicate attribute"));
            }
        }
        if empty {
            self.pending_end = true;
        }
        Ok(Event::Start(Start { name: name.to_string(), ns, decls, attrs, empty }))
    }
}

/// An element of the tree.
#[derive(Clone, Debug)]
pub struct Element {
    pub start: Start,
    pub children: Vec<Node>,
    /// The namespaces in scope here (each prefix once, sorted), for canonicalizing a subset;
    /// shared with the parent when the element declares none.
    pub scope: std::sync::Arc<[(Ns, Ns)]>,
    /// Attributes in the xml namespace inherited from the ancestors (C14N 1.0 copies them to
    /// the apex of a subset).
    pub inherited_xml: std::sync::Arc<[Attr]>,
}

#[derive(Clone, Debug)]
pub enum Node {
    Element(Element),
    Text(String),
    Pi(String, String),
    Comment(String),
}

impl Element {
    pub fn local(&self) -> &str {
        self.start.local()
    }
    pub fn ns(&self) -> &str {
        &self.start.ns
    }
    pub fn is(&self, ns: &str, local: &str) -> bool {
        self.start.ns == ns && self.local() == local
    }
    /// An unprefixed attribute.
    pub fn attr(&self, n: &str) -> Option<&str> {
        self.start.attrs.iter().find(|a| a.ns.is_empty() && a.name == n).map(|a| a.value.as_str())
    }
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|c| match c {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }
    pub fn child(&self, ns: &str, local: &str) -> Option<&Element> {
        self.elements().find(|e| e.is(ns, local))
    }
    pub fn children_named<'a>(&'a self, ns: &'a str, local: &'a str) -> impl Iterator<Item = &'a Element> {
        self.elements().filter(move |e| e.is(ns, local))
    }
    /// The text of the element and its descendants.
    pub fn text(&self) -> String {
        let mut s = String::new();
        fn walk(e: &Element, s: &mut String) {
            for c in &e.children {
                match c {
                    Node::Text(t) => s.push_str(t),
                    Node::Element(x) => walk(x, s),
                    _ => {}
                }
            }
        }
        walk(self, &mut s);
        s
    }
    /// Whether there is anything but elements and whitespace inside.
    pub fn has_mixed_content(&self) -> bool {
        self.children.iter().any(|c| match c {
            Node::Text(t) => !t.trim().is_empty(),
            _ => false,
        })
    }
    /// Visits this element and every element below it.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Element)) {
        f(self);
        for e in self.elements() {
            e.walk(f);
        }
    }
}

/// A whole document: its root, and what is around it.
#[derive(Clone, Debug)]
pub struct Document {
    pub before: Vec<Node>,
    pub root: Element,
    pub after: Vec<Node>,
}

/// Bytes of namespace scopes and inherited xml attributes copied while building a tree, at
/// most (or 16 times the input, if more): documents declare their namespaces once.
const MAX_COPIED: usize = 64 << 20;

impl Document {
    pub fn parse(b: &[u8], limits: Limits) -> Result<Document, Error> {
        let mut p = Parser::new(b, limits)?;
        let mut stack: Vec<Element> = vec![];
        let (mut before, mut after, mut root) = (vec![], vec![], None);
        let mut copied = 0usize;
        while let Some(e) = p.next()? {
            let node = match e {
                Event::Start(s) => {
                    // Shared with the parent unless something changes here, and what is
                    // copied has a ceiling: a long URI or xml attribute is not copied into
                    // every descendant.
                    let parent = stack.last();
                    let inherited_xml = match parent {
                        Some(parent) if parent.start.attrs.iter().any(|a| a.ns == XML_NS) => {
                            let mut v = parent.inherited_xml.to_vec();
                            for a in parent.start.attrs.iter().filter(|a| a.ns == XML_NS) {
                                v.retain(|x| x.local() != a.local());
                                v.push(a.clone());
                            }
                            copied += v.iter().map(|a| a.name.len() + a.value.len()).sum::<usize>();
                            v.into()
                        }
                        Some(parent) => parent.inherited_xml.clone(),
                        None => std::sync::Arc::from([]),
                    };
                    let scope = match parent {
                        Some(parent) if s.decls.is_empty() => parent.scope.clone(),
                        _ => {
                            let v = p.scope();
                            copied += v.len() * std::mem::size_of::<(Ns, Ns)>();
                            v.into()
                        }
                    };
                    if copied > MAX_COPIED.max(16 * b.len()) {
                        return Err(Error::Unsupported("too many namespace declarations".into()));
                    }
                    stack.push(Element { start: s, children: vec![], scope, inherited_xml });
                    continue;
                }
                Event::End => {
                    let e = stack.pop().ok_or_else(|| bad("unbalanced"))?;
                    Node::Element(e)
                }
                Event::Text(t) => Node::Text(t),
                Event::Pi(t, d) => Node::Pi(t, d),
                Event::Comment(c) => Node::Comment(c),
            };
            match stack.last_mut() {
                Some(parent) => parent.children.push(node),
                None => match node {
                    Node::Element(e) => root = Some(e),
                    n if root.is_none() => before.push(n),
                    n => after.push(n),
                },
            }
        }
        Ok(Document { before, root: root.ok_or_else(|| bad("no root"))?, after })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(s: &str) -> Result<Vec<Event>, Error> {
        let mut p = Parser::new(s.as_bytes(), Limits::SIGNATURE)?;
        let mut v = vec![];
        while let Some(e) = p.next()? {
            v.push(e);
        }
        Ok(v)
    }

    /// One long namespace URI is shared by the elements in its scope, not copied into each.
    #[test]
    fn a_long_namespace_is_not_copied_for_each_element() {
        let uri = "u".repeat(1 << 20);
        let x = format!("<a xmlns='{uri}' xml:lang='{uri}'><c>{}</c></a>", "<b/>".repeat(4000));
        let d = Document::parse(x.as_bytes(), Limits::SIGNATURE).unwrap();
        let Some(Node::Element(c)) = d.root.children.first() else { panic!() };
        let mut same = true;
        c.walk(&mut |e| {
            same &= std::sync::Arc::ptr_eq(&e.start.ns.0, &d.root.start.ns.0)
                && std::sync::Arc::ptr_eq(&e.scope, &d.root.scope)
                && (std::ptr::eq(e, c) || std::sync::Arc::ptr_eq(&e.inherited_xml, &c.inherited_xml))
        });
        assert!(same && d.root.ns().len() == 1 << 20 && c.inherited_xml.len() == 1);
        // A new declaration on every element is refused before it adds up.
        let many = format!("<a xmlns:p='{uri}'>{}</a>", "<b xmlns:q='v'/>".repeat(100_000));
        assert!(Document::parse(many.as_bytes(), Limits::SIGNATURE).is_ok());
        let many = format!("<a {}>{}</a>", (0..120).map(|i| format!("xmlns:p{i}='v'")).collect::<Vec<_>>().join(" "), "<b xmlns:q='v'/>".repeat(100_000));
        assert!(Document::parse(many.as_bytes(), Limits::SIGNATURE).is_err());
    }

    #[test]
    fn declarations_with_other_characters_do_not_panic() {
        for d in ["<?xml version=\"1.0\" encoding=é?><a/>", "<?xml encoding=éé?><a/>", "<?xml encoding?><a/>"] {
            assert!(Document::parse(d.as_bytes(), Limits::SIGNATURE).is_err(), "{d}");
        }
    }
    #[test]
    fn namespaces_and_values() {
        let d = Document::parse(br#"<?xml version="1.0" encoding="UTF-8"?><a xmlns="urn:a" xmlns:b="urn:b" b:x="1&amp;&#x9;
2"><b:c y='&lt;'/>t&#13;</a>"#, Limits::SIGNATURE).unwrap();
        assert_eq!(d.root.ns(), "urn:a");
        assert_eq!(d.root.start.attrs[0].ns, "urn:b");
        assert_eq!(d.root.start.attrs[0].value, "1&\t 2");
        let c = d.root.elements().next().unwrap();
        assert!(c.is("urn:b", "c"));
        assert_eq!(c.attr("y"), Some("<"));
        assert_eq!(d.root.text(), "t\r");
        assert_eq!(c.scope.len(), 2);
    }

    #[test]
    fn refuses_what_could_change_the_meaning() {
        for s in [
            "<!DOCTYPE a [<!ENTITY e 'x'>]><a>&e;</a>",
            "<a>&e;</a>",
            "<a x='1' x='2'/>",
            "<a xmlns:p='u' xmlns:q='u' p:x='1' q:x='2'/>",
            "<p:a/>",
            "<a></b>",
            "<a/><b/>",
            "<a>",
            "x<a/>",
            "<a x=1/>",
            "<a x='<'/>",
        ] {
            assert!(events(s).is_err(), "{s}");
        }
        assert!(matches!(Parser::new(b"<?xml version='1.0' encoding='ISO-8859-1'?><a/>", Limits::SIGNATURE), Err(Error::Unsupported(_))));
        let deep = "<a>".repeat(100) + &"</a>".repeat(100);
        assert!(events(&deep).is_err());
    }
}
