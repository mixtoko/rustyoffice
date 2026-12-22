//! Small streaming XML reader with limits, and a light tree for small parts.
use crate::Error;
use memchr::{memchr, memchr2, memmem};
use std::borrow::Cow;
use std::io::Read;
use std::ops::Range;

const BLOCK: usize = 64 * 1024;
const MAX_TOKEN: usize = 64 << 20;
pub const MAX_DEPTH: usize = 256;
/// Elements and attributes kept in trees per part (about 600 MB).
const MAX_NODES: usize = 6_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ev {
    Open,
    Close,
    Text,
    End,
}

/// Each `next` invalidates the data of the previous event.
pub struct Reader<R> {
    r: R,
    buf: Vec<u8>,
    pos: usize,
    eof: bool,
    name: Range<usize>,
    data: Range<usize>,
    cdata: bool,
    pending_end: bool,
    depth: usize,
    nodes: usize,
    /// Where the attributes of a node are gathered, to keep each list with the room it needs.
    gathered: Vec<(Box<str>, Box<str>)>,
}

pub fn local(n: &[u8]) -> &[u8] {
    match memchr(b':', n) {
        Some(i) => &n[i + 1..],
        None => n,
    }
}

thread_local! {
    static LOOSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Whether this thread has read some `&` that starts nothing since the last time it was asked: other
/// programs do not open that.
pub fn loose_amps_seen() -> bool {
    LOOSE.take()
}
pub fn unescape(b: &[u8]) -> Cow<'_, str> {
    let s = String::from_utf8_lossy(b);
    if memchr(b'&', b).is_none() {
        return s;
    }
    let mut o = String::with_capacity(s.len());
    let mut rest: &str = &s;
    while let Some(i) = rest.find('&') {
        o.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|c| c == b';');
        let c = end.and_then(|f| match &rest[1..f] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            e => {
                let e = e.strip_prefix('#')?;
                let n = match e.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => e.parse().ok()?,
                };
                char::from_u32(n)
            }
        });
        match (c, end) {
            (Some(c), Some(f)) => {
                o.push(c);
                rest = &rest[f + 1..];
            }
            _ => {
                LOOSE.set(true);
                o.push('&');
                rest = &rest[1..];
            }
        }
    }
    o.push_str(rest);
    Cow::Owned(o)
}

impl<R: Read> Reader<R> {
    pub fn new(r: R) -> Result<Self, Error> {
        let mut l = Reader {
            r,
            buf: Vec::new(),
            pos: 0,
            eof: false,
            name: 0..0,
            data: 0..0,
            cdata: false,
            pending_end: false,
            depth: 0,
            nodes: 0,
            gathered: vec![],
        };
        l.read_more()?;
        match l.buf.get(..2) {
            Some([0xFF, 0xFE]) => l.from_utf16(u16::from_le_bytes)?,
            Some([0xFE, 0xFF]) => l.from_utf16(u16::from_be_bytes)?,
            _ => {}
        }
        if l.buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
            l.pos = 3;
        }
        Ok(l)
    }

    fn from_utf16(&mut self, f: fn([u8; 2]) -> u16) -> Result<(), Error> {
        while !self.eof {
            self.read_more()?;
            if self.buf.len() > MAX_TOKEN {
                return Err(Error::Large);
            }
        }
        let u: Vec<u16> = self.buf[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect();
        self.buf = String::from_utf16_lossy(&u).into_bytes();
        Ok(())
    }

    /// Appends data at the end without moving what was already read.
    fn read_more(&mut self) -> Result<(), Error> {
        let n = self.buf.len();
        if n - self.pos.min(n) > MAX_TOKEN {
            return Err(Error::Large);
        }
        self.buf.resize(n + BLOCK, 0);
        let mut read = 0;
        while read < BLOCK {
            match self.r.read(&mut self.buf[n + read..]) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(k) => read += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.buf.truncate(n);
                    return Err(Error::from_io(e));
                }
            }
        }
        self.buf.truncate(n + read);
        Ok(())
    }

    fn find(&mut self, from: usize, needle: &[u8]) -> Result<usize, Error> {
        let mut d = from;
        loop {
            if d <= self.buf.len() {
                if let Some(i) = memmem::find(&self.buf[d..], needle) {
                    return Ok(d + i);
                }
            }
            if self.eof {
                return Err(Error::Corrupt("XML incompleto".into()));
            }
            d = self.buf.len().saturating_sub(needle.len()).max(from);
            self.read_more()?;
        }
    }

    /// Position of the `>` that closes the tag, without being fooled by quotes.
    fn tag_end(&mut self) -> Result<usize, Error> {
        let mut i = self.pos + 1;
        let mut quote = 0u8;
        loop {
            while i < self.buf.len() {
                let c = self.buf[i];
                if quote != 0 {
                    match memchr(quote, &self.buf[i..]) {
                        Some(k) => {
                            i += k;
                            quote = 0;
                        }
                        None => {
                            i = self.buf.len();
                            continue;
                        }
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    return Ok(i);
                }
                i += 1;
            }
            if self.eof {
                return Err(Error::Corrupt("XML incompleto".into()));
            }
            self.read_more()?;
        }
    }

    pub fn next(&mut self) -> Result<Ev, Error> {
        if self.pending_end {
            self.pending_end = false;
            self.depth -= 1;
            return Ok(Ev::Close);
        }
        loop {
            if self.pos >= BLOCK {
                let p = self.pos;
                self.buf.copy_within(p.., 0);
                self.buf.truncate(self.buf.len() - p);
                self.pos = 0;
            }
            while self.buf.len() - self.pos < 9 && !self.eof {
                self.read_more()?;
            }
            if self.pos >= self.buf.len() {
                if self.depth > 0 {
                    return Err(Error::Corrupt("XML incompleto".into()));
                }
                return Ok(Ev::End);
            }
            if self.buf[self.pos] != b'<' {
                let begin = self.pos;
                let mut d = begin;
                let end = loop {
                    if let Some(i) = memchr(b'<', &self.buf[d..]) {
                        break d + i;
                    }
                    if self.eof {
                        break self.buf.len();
                    }
                    d = self.buf.len();
                    self.read_more()?;
                };
                self.pos = end;
                self.data = begin..end;
                self.cdata = false;
                return Ok(Ev::Text);
            }
            let r = &self.buf[self.pos..];
            if r.starts_with(b"<!--") {
                self.pos = self.find(self.pos + 4, b"-->")? + 3;
            } else if r.starts_with(b"<![CDATA[") {
                let begin = self.pos + 9;
                let f = self.find(begin, b"]]>")?;
                self.data = begin..f;
                self.cdata = true;
                self.pos = f + 3;
                return Ok(Ev::Text);
            } else if r.starts_with(b"<?") {
                self.pos = self.find(self.pos + 2, b"?>")? + 2;
            } else if r.starts_with(b"<!") {
                // OOXML forbids DOCTYPE: this avoids entity expansion.
                return Err(Error::Corrupt("XML con DOCTYPE".into()));
            } else {
                let f = self.tag_end()?;
                let mut begin = self.pos + 1;
                self.pos = f + 1;
                let closes = self.buf.get(begin) == Some(&b'/');
                if closes {
                    begin += 1;
                }
                let begin = begin.min(f);
                let is_blank = !closes && f > begin && self.buf[f - 1] == b'/';
                let end = if is_blank { f - 1 } else { f };
                let name_end = self.buf[begin..end]
                    .iter()
                    .position(|c| c.is_ascii_whitespace())
                    .map_or(end, |i| begin + i);
                let l = local(&self.buf[begin..name_end]).len();
                self.name = name_end - l..name_end;
                self.data = name_end..end;
                if closes {
                    if self.depth == 0 {
                        return Err(Error::Corrupt("XML mal cerrado".into()));
                    }
                    self.depth -= 1;
                    return Ok(Ev::Close);
                }
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(Error::Corrupt("XML demasiado profundo".into()));
                }
                self.pending_end = is_blank;
                return Ok(Ev::Open);
            }
        }
    }

    /// Whether what follows starts with `b`.
    pub fn is_next(&mut self, b: &[u8]) -> Result<bool, Error> {
        self.bring(b.len())?;
        Ok(self.buf[self.pos..].starts_with(b))
    }
    fn bring(&mut self, n: usize) -> Result<(), Error> {
        while self.buf.len() - self.pos < n && !self.eof {
            self.read_more()?;
        }
        Ok(())
    }
    /// After an `Open`, the XML up to its end tag, `end`, if it is at most `max` long and nothing
    /// inside it (another one of the same name, a comment, a CDATA) could take that tag.
    pub fn until(&mut self, end: &[u8], max: usize) -> Result<Option<&[u8]>, Error> {
        if self.pending_end {
            return Ok(None);
        }
        // Nearly always it is already here.
        let mut at = memmem::find(&self.buf[self.pos..self.buf.len().min(self.pos + max)], end);
        if at.is_none() {
            self.bring(max)?;
            at = memmem::find(&self.buf[self.pos..self.buf.len().min(self.pos + max)], end);
        }
        let Some(n) = at else { return Ok(None) };
        let inside = &self.buf[self.pos..self.pos + n];
        let another = [b"<", &end[2..end.len() - 1]].concat();
        if [b"<!", b"<?", &another[..]].iter().any(|x| memmem::find(inside, x).is_some()) {
            return Ok(None);
        }
        Ok(Some(&self.buf[self.pos..self.pos + n + end.len()]))
    }
    /// After an `Open`: if `b`, which goes up to its end tag, comes next, it is skipped and the element is over.
    pub fn skip_if(&mut self, b: &[u8]) -> Result<bool, Error> {
        let same = !self.pending_end && self.is_next(b)?;
        if same {
            self.pos += b.len();
            self.depth -= 1;
        }
        Ok(same)
    }

    /// Name without prefix.
    pub fn name(&self) -> &[u8] {
        &self.buf[self.name.clone()]
    }

    pub fn text(&self) -> Cow<'_, str> {
        let b = &self.buf[self.data.clone()];
        if self.cdata {
            String::from_utf8_lossy(b)
        } else {
            unescape(b)
        }
    }

    pub fn attributes(&self) -> Attrs<'_> {
        Attrs(&self.buf[self.data.clone()])
    }

    /// Unescaped raw value; for numbers and references.
    pub fn attr_bool(&self, n: &[u8]) -> Option<&[u8]> {
        self.attributes().find(|(k, _)| *k == n).map(|(_, v)| v)
    }

    pub fn attr(&self, n: &str) -> Option<Cow<'_, str>> {
        self.attr_bool(n.as_bytes()).map(unescape)
    }

    pub fn attr_num<T: std::str::FromStr>(&self, n: &str) -> Option<T> {
        std::str::from_utf8(self.attr_bool(n.as_bytes())?).ok()?.trim().parse().ok()
    }

    /// After an `Open`, gathers the text up to its end tag.
    pub fn text_until_end(&mut self) -> Result<String, Error> {
        let mut o = String::new();
        let mut p = 1;
        while p > 0 {
            match self.next()? {
                Ev::Open => p += 1,
                Ev::Close => p -= 1,
                Ev::Text => o.push_str(&self.text()),
                Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
            }
        }
        Ok(o)
    }

    /// After an `Open`, builds the tree of that element.
    pub fn node(&mut self) -> Result<Node, Error> {
        let mut gathered = std::mem::take(&mut self.gathered);
        gathered.extend(self.attributes().map(|(k, v)| (String::from_utf8_lossy(k).into(), unescape(v).into())));
        let attributes = gathered.drain(..).collect();
        self.gathered = gathered;
        let mut n = Node {
            name: String::from_utf8_lossy(self.name()).into(),
            attributes,
            children: Vec::new(),
            text: String::new(),
            id: 0,
        };
        self.nodes += 1 + n.attributes.len();
        if self.nodes > MAX_NODES {
            return Err(Error::Large);
        }
        loop {
            match self.next()? {
                Ev::Open => {
                    let c = self.node()?;
                    // Most have only one, and a vector starts with room for four.
                    if n.children.is_empty() {
                        n.children.reserve_exact(1);
                    }
                    n.children.push(c);
                }
                Ev::Close => return Ok(n),
                Ev::Text => n.text.push_str(&self.text()),
                Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
            }
        }
    }
}

pub struct Attrs<'a>(&'a [u8]);

impl<'a> Iterator for Attrs<'a> {
    type Item = (&'a [u8], &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let b = self.0;
        let begin = b.iter().position(|c| !c.is_ascii_whitespace())?;
        let b = &b[begin..];
        let ig = memchr(b'=', b)?;
        let q = ig + 1 + memchr2(b'"', b'\'', &b[ig + 1..])?;
        let end = q + 1 + memchr(b[q], &b[q + 1..])?;
        self.0 = &b[end + 1..];
        Some((b[..ig].trim_ascii(), &b[q + 1..end]))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: Box<str>,
    attributes: Vec<(Box<str>, Box<str>)>,
    pub children: Vec<Node>,
    pub text: String,
    /// Of the editable element it comes from, or zero.
    pub id: u32,
}

impl Node {
    pub(crate) fn from_parts(name: &[u8], attributes: Vec<(Box<str>, Box<str>)>, children: Vec<Node>, text: String, id: u32) -> Node {
        Node { name: String::from_utf8_lossy(name).into(), attributes, children, text, id }
    }
    pub fn read(b: &[u8]) -> Result<Node, Error> {
        let mut l = Reader::new(b)?;
        loop {
            match l.next()? {
                Ev::Open => return l.node(),
                Ev::End => return Err(Error::Corrupt("XML vacío".into())),
                _ => {}
            }
        }
    }
    pub fn is(&self, n: &str) -> bool {
        &*self.name == n
    }
    pub fn child(&self, n: &str) -> Option<&Node> {
        self.children.iter().find(|h| h.is(n))
    }
    pub fn all_items<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |h| h.is(n))
    }
    pub fn path(&self, p: &[&str]) -> Option<&Node> {
        p.iter().try_fold(self, |n, x| n.child(x))
    }
    /// First descendant with that name, in document order.
    pub fn find(&self, n: &str) -> Option<&Node> {
        self.children.iter().find_map(|h| if h.is(n) { Some(h) } else { h.find(n) })
    }
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        self.children.iter().for_each(|h| h.walk(f));
    }
    /// Whether it has attributes, besides the declarations of its namespaces.
    pub fn has_attributes(&self) -> bool {
        self.attributes.iter().any(|a| !a.0.starts_with("xmlns"))
    }
    /// Attribute by name, with or without prefix (`val` finds `w:val`).
    pub fn attr(&self, n: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| &**k == n)
            .or_else(|| self.attributes.iter().find(|(k, _)| local(k.as_bytes()) == n.as_bytes()))
            .map(|(_, v)| &**v)
    }
    pub fn set_attr(&mut self, n: &str, v: &str) {
        self.attributes.retain(|a| &*a.0 != n);
        self.attributes.push((n.into(), v.into()));
    }
    /// Attribute written exactly so, without prefix (`Id` does not find `x:Id`).
    pub fn plain_attr(&self, n: &str) -> Option<&str> {
        self.attributes.iter().find(|(k, _)| &**k == n).map(|(_, v)| &**v)
    }
    /// Relationship id: only prefixed attributes (`r:id`, not `id`).
    pub fn rel(&self, n: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k.contains(':') && local(k.as_bytes()) == n.as_bytes())
            .map(|(_, v)| &**v)
    }
    pub fn num<T: std::str::FromStr>(&self, n: &str) -> Option<T> {
        self.attr(n)?.trim().parse().ok()
    }
    /// Writes it again, with the prefix `own` for its name and `a:` for those inside, which are
    /// taken as DrawingML.
    pub fn write_as(&self, own: &str, o: &mut String) {
        use std::fmt::Write;
        let _ = write!(o, "<{own}:{}", self.name);
        for (k, v) in self.attributes.iter().filter(|a| !a.0.starts_with("xmlns")) {
            let name = local(k.as_bytes());
            let of_rel = k.contains(':') && matches!(name, b"embed" | b"link" | b"id");
            let _ = write!(o, " {}{}=\"{}\"", if of_rel { "r:" } else { "" }, String::from_utf8_lossy(name), crate::tree::escape(v));
        }
        if self.children.is_empty() && self.text.is_empty() {
            *o += "/>";
            return;
        }
        *o += ">";
        *o += &crate::tree::escape(&self.text);
        self.children.iter().for_each(|c| c.write_as("a", o));
        let _ = write!(o, "</{own}:{}>", self.name);
    }
    /// OOXML-style boolean: an element present without `val` is true.
    pub fn active(&self) -> bool {
        !matches!(self.attr("val"), Some("0" | "false" | "off" | "none"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_tree_and_entities() {
        let n = Node::read("<?xml version='1.0'?><a:x r:id='k' id='3'><b v=\"1 &gt; 0\"/>a&amp;&#241;<![CDATA[<z>]]></a:x>".as_bytes()).unwrap();
        assert_eq!((&*n.name, n.rel("id"), n.attr("id")), ("x", Some("k"), Some("3")));
        assert_eq!(n.child("b").unwrap().attr("v"), Some("1 > 0"));
        assert_eq!(n.text, "a&ñ<z>");
    }
    #[test]
    fn deep_xml_errors() {
        let s = "<a>".repeat(5000);
        assert!(Node::read(s.as_bytes()).is_err());
    }
    #[test]
    fn rejects_doctype_and_truncated() {
        assert!(Node::read(b"<!DOCTYPE a><a/>").is_err());
        assert!(Node::read(b"<a><b>").is_err());
        assert!(Node::read(b"<a b='").is_err());
        assert!(Node::read(b"").is_err());
    }
    #[test]
    fn utf16() {
        let mut b = vec![0xFF, 0xFE];
        "<a>ñ</a>".encode_utf16().for_each(|u| b.extend(u.to_le_bytes()));
        assert_eq!(Node::read(&b).unwrap().text, "ñ");
    }
    #[test]
    fn tags_across_chunks() {
        let mut s = String::from("<r>");
        for i in 0..20000 {
            s += &format!("<c v='{i}'>t{i}</c>");
        }
        s += "</r>";
        let n = Node::read(s.as_bytes()).unwrap();
        assert_eq!(n.children.len(), 20000);
        assert!(n.children.iter().enumerate().all(|(i, c)| c.num("v") == Some(i) && c.text == format!("t{i}")));
    }
}
