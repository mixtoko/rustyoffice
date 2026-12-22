//! Lossless XML tree, to edit one part and give back the rest exactly as it was.
use crate::xml::{unescape, local, Node, MAX_DEPTH};
use crate::Error;

#[derive(Clone, Debug)]
pub struct Elem {
    /// Unique within its tree and never zero.
    pub id: u32,
    /// With prefix.
    pub name: Box<str>,
    /// As written, with the leading space.
    attrs: Box<str>,
    pub children: Vec<Child>,
}
#[derive(Clone, Debug)]
pub enum Child {
    E(Elem),
    /// Escaped text, CDATA, comments and processing instructions.
    T(Box<str>),
}
#[derive(Clone, Debug)]
pub struct Tree {
    before: Box<str>,
    pub root: Elem,
    next: u32,
    /// Groups being edited from inside, the outer one first. Never written: it is only for the editor.
    pub scope: Vec<u32>,
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' => o.push(c),
            '\r' => o.push_str("&#13;"),
            // XML 1.0 does not allow the other control characters.
            c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
    o
}

/// Inserts a child where it belongs according to `order`.
pub fn insert(parent: &mut Elem, e: Elem, order: &[&str]) {
    let k = |n: &str| order.iter().position(|x| *x == n).unwrap_or(order.len());
    let is_own = k(e.local());
    let i = parent.children.iter().rposition(|h| matches!(h, Child::E(x) if k(x.local()) <= is_own)).map_or(0, |i| i + 1);
    parent.children.insert(i, Child::E(e));
}

impl Elem {
    /// Empty element. The caller answers for the identifier not being repeated.
    pub fn new(id: u32, name: &str) -> Elem {
        Elem { id, name: name.into(), attrs: "".into(), children: vec![] }
    }
    /// Its attributes, with their prefix.
    pub fn attributes(&self) -> Vec<(String, String)> {
        self.list().iter().map(|a| (a.0.to_string(), unescape(a.1.as_bytes()).into_owned())).collect()
    }
    /// The same element without content.
    pub fn childless(&self) -> Elem {
        Elem { id: self.id, name: self.name.clone(), attrs: self.attrs.clone(), children: vec![] }
    }
    pub fn local(&self) -> &str {
        self.name.rsplit(':').next().unwrap_or("")
    }
    pub fn prefix(&self) -> &str {
        self.name.split_once(':').map_or("", |p| p.0)
    }
    pub fn is(&self, n: &str) -> bool {
        self.local() == n
    }
    /// Prefix with which a namespace was declared here.
    pub fn namespace(&self, uri: &str) -> Option<String> {
        self.list().into_iter().find(|a| a.1 == uri).and_then(|a| a.0.strip_prefix("xmlns:").map(String::from))
    }
    pub fn elems(&self) -> impl DoubleEndedIterator<Item = &Elem> {
        self.children.iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None })
    }
    pub fn elems_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Elem> {
        self.children.iter_mut().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None })
    }
    pub fn child(&self, n: &str) -> Option<&Elem> {
        self.elems().find(|e| e.is(n))
    }
    pub fn child_mut(&mut self, n: &str) -> Option<&mut Elem> {
        self.elems_mut().find(|e| e.is(n))
    }
    pub fn remove(&mut self, n: &str) -> bool {
        let a = self.children.len();
        self.children.retain(|h| !matches!(h, Child::E(e) if e.is(n)));
        a != self.children.len()
    }
    /// Attributes as written: names with their prefix, values still escaped.
    pub fn list(&self) -> Vec<(&str, &str)> {
        let mut v = vec![];
        let mut r: &str = &self.attrs;
        while let Some(i) = r.find('=') {
            let k = r[..i].trim();
            let Some(q) = r[i + 1..].find(['"', '\'']) else { break };
            let begin = i + 1 + q + 1;
            let Some(f) = r[begin..].find(r.as_bytes()[begin - 1] as char) else { break };
            v.push((k, &r[begin..begin + f]));
            r = &r[begin + f + 1..];
        }
        v
    }
    /// By full name or, if not found, without prefix.
    pub fn attr(&self, n: &str) -> Option<String> {
        let l = self.list();
        let v = l.iter().find(|a| a.0 == n).or_else(|| l.iter().find(|a| local(a.0.as_bytes()) == n.as_bytes()))?.1;
        Some(unescape(v.as_bytes()).into_owned())
    }
    /// Attribute written exactly so, without prefix (`Id` does not find `x:Id`).
    pub fn plain_attr(&self, n: &str) -> Option<String> {
        self.list().into_iter().find(|a| a.0 == n).map(|a| unescape(a.1.as_bytes()).into_owned())
    }
    /// Changes the attribute if it exists, keeping whatever prefix it has; otherwise adds it as `n`.
    pub fn set_attr(&mut self, n: &str, v: &str) {
        let mut o = String::with_capacity(self.attrs.len() + n.len() + v.len() + 4);
        let mut done = false;
        let sin = local(n.as_bytes()).to_vec();
        for (k, x) in self.list() {
            if !done && (k == n || !k.starts_with("xmlns") && local(k.as_bytes()) == sin) {
                done = true;
                o += &format!(" {k}=\"{}\"", escape(v));
            } else if x.contains('"') {
                o += &format!(" {k}='{x}'");
            } else {
                o += &format!(" {k}=\"{x}\"");
            }
        }
        if !done {
            o += &format!(" {n}=\"{}\"", escape(v));
        }
        self.attrs = o.into();
    }
    pub fn remove_attr(&mut self, n: &str) {
        let mut o = String::new();
        for (k, x) in self.list() {
            if k != n && local(k.as_bytes()) != n.as_bytes() {
                let q = if x.contains('"') { '\'' } else { '"' };
                o += &format!(" {k}={q}{x}{q}");
            }
        }
        self.attrs = o.into();
    }
    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|h| match h {
                Child::T(t) if t.starts_with("<![CDATA[") => Some(t[9..t.len() - 3].to_string()),
                Child::T(t) if t.starts_with("<!--") || t.starts_with("<?") => None,
                Child::T(t) => Some(unescape(t.as_bytes()).into_owned()),
                _ => None,
            })
            .collect()
    }
    pub fn set_text(&mut self, s: &str) {
        self.children.retain(|h| matches!(h, Child::E(_)));
        if !s.is_empty() {
            self.children.insert(0, Child::T(escape(s).into()));
        }
    }
    pub fn find(&self, id: u32) -> Option<&Elem> {
        if self.id == id {
            return Some(self);
        }
        self.elems().find_map(|e| e.find(id))
    }
    pub fn find_mut(&mut self, id: u32) -> Option<&mut Elem> {
        if self.id == id {
            return Some(self);
        }
        self.elems_mut().find_map(|e| e.find_mut(id))
    }
    /// Child positions from here down to the element.
    pub fn path(&self, id: u32) -> Option<Vec<usize>> {
        if self.id == id {
            return Some(vec![]);
        }
        self.children.iter().enumerate().find_map(|(i, h)| match h {
            Child::E(e) => e.path(id).map(|mut c| {
                c.insert(0, i);
                c
            }),
            _ => None,
        })
    }
    pub fn at_path(&self, path: &[usize]) -> Option<&Elem> {
        path.iter().try_fold(self, |e, i| match e.children.get(*i) {
            Some(Child::E(x)) => Some(x),
            _ => None,
        })
    }
    pub fn at_path_mut(&mut self, path: &[usize]) -> Option<&mut Elem> {
        path.iter().try_fold(self, |e, i| match e.children.get_mut(*i) {
            Some(Child::E(x)) => Some(x),
            _ => None,
        })
    }
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Elem)) {
        f(self);
        self.elems().for_each(|e| e.walk(f));
    }
    pub fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Elem)) {
        f(self);
        self.elems_mut().for_each(|e| e.walk_mut(f));
    }
    pub fn write(&self, o: &mut String) {
        o.push('<');
        o.push_str(&self.name);
        o.push_str(&self.attrs);
        if self.children.is_empty() {
            o.push_str("/>");
            return;
        }
        o.push('>');
        for h in &self.children {
            match h {
                Child::E(e) => e.write(o),
                Child::T(t) => o.push_str(t),
            }
        }
        o.push_str("</");
        o.push_str(&self.name);
        o.push('>');
    }
    /// The same tree in the form the readers use, with the identifiers.
    pub fn to_node(&self) -> Node {
        let a = self.list().into_iter().map(|(k, v)| (k.into(), unescape(v.as_bytes()).into())).collect();
        Node::from_parts(local(self.name.as_bytes()), a, self.elems().map(Elem::to_node).collect(), self.text(), self.id)
    }
}

impl Tree {
    pub fn read(b: &[u8]) -> Result<Tree, Error> {
        let damaged = |s: &str| Error::Corrupt(s.into());
        let s = match b.get(..2) {
            Some([0xFF, 0xFE]) => utf16(&b[2..], u16::from_le_bytes),
            Some([0xFE, 0xFF]) => utf16(&b[2..], u16::from_be_bytes),
            _ => String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b)).into_owned(),
        };
        let mut next = 1u32;
        let mut stack: Vec<Elem> = vec![];
        let mut before = String::new();
        let mut i = 0;
        while i < s.len() {
            let r = &s[i..];
            let n = if !r.starts_with('<') {
                r.find('<').unwrap_or(r.len())
            } else if r.starts_with("<!--") {
                r.find("-->").ok_or_else(|| damaged("XML incompleto"))? + 3
            } else if r.starts_with("<![CDATA[") {
                r.find("]]>").ok_or_else(|| damaged("XML incompleto"))? + 3
            } else if r.starts_with("<?") {
                r.find("?>").ok_or_else(|| damaged("XML incompleto"))? + 2
            } else if r.starts_with("<!") {
                return Err(damaged("XML con DOCTYPE"));
            } else {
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
                let f = f.ok_or_else(|| damaged("XML incompleto"))?;
                i += f + 1;
                let t = &r[1..f];
                let closed = if let Some(n) = t.strip_prefix('/') {
                    let e = stack.pop().ok_or_else(|| damaged("XML mal cerrado"))?;
                    if *e.name != *n.trim() {
                        return Err(damaged("XML mal cerrado"));
                    }
                    Some(e)
                } else {
                    let (t, is_blank) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
                    let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
                    let e = Elem { id: next, name: t[..k].into(), attrs: t[k..].trim_end().into(), children: vec![] };
                    next += 1;
                    if stack.len() >= MAX_DEPTH || next > 20_000_000 {
                        return Err(Error::Large);
                    }
                    if is_blank {
                        Some(e)
                    } else {
                        stack.push(e);
                        None
                    }
                };
                if let Some(e) = closed {
                    match stack.last_mut() {
                        Some(p) => p.children.push(Child::E(e)),
                        None => return Ok(Tree { before: before.into(), root: e, next, scope: vec![] }),
                    }
                }
                continue;
            };
            match stack.last_mut() {
                Some(p) => p.children.push(Child::T(r[..n].into())),
                None if r.starts_with("<?xml") => before = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n".into(),
                None => {}
            }
            i += n;
        }
        Err(damaged("XML incompleto"))
    }
    pub fn new_id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    /// Identifiers from this one on are free.
    pub fn next_id(&self) -> u32 {
        self.next
    }
    /// Leaves out the next `n` identifiers, given to elements made elsewhere.
    pub fn skip_ids(&mut self, n: u32) {
        self.next = self.next.saturating_add(n);
    }
    pub fn new(&mut self, name: &str) -> Elem {
        Elem { id: self.new_id(), name: name.into(), attrs: "".into(), children: vec![] }
    }
    /// Copy with its own identifiers.
    pub fn copy(&mut self, e: &Elem) -> Elem {
        let mut c = e.clone();
        c.walk_mut(&mut |x| {
            x.id = self.next;
            self.next += 1;
        });
        c
    }
    /// Standalone XML fragment with a single element.
    pub fn from_text(&mut self, s: &str) -> Elem {
        let a = Tree::read(s.as_bytes()).expect("XML propio");
        self.copy(&a.root)
    }
    pub fn write(&self) -> Vec<u8> {
        let mut o = self.before.to_string();
        self.root.write(&mut o);
        o.into_bytes()
    }
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:a xmlns:w=\"u\" r:id='a\"b'><w:b  w:v=\"1 &gt; 0\"/> x&amp;y <!-- c --><![CDATA[<z>]]><w:c><d/></w:c></w:a>";
    #[test]
    fn lossless() {
        let a = Tree::read(X.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(a.write()).unwrap(), X);
        assert_eq!(a.root.text(), " x&y <z>");
        let n = a.root.to_node();
        assert_eq!((n.child("b").unwrap().attr("v"), n.rel("id")), (Some("1 > 0"), Some("a\"b")));
        assert!(n.id > 0 && n.child("c").unwrap().id > n.id);
    }
    #[test]
    fn editing() {
        let mut a = Tree::read(X.as_bytes()).unwrap();
        let b = a.root.child_mut("b").unwrap();
        b.set_attr("w:v", "a<\"b\"");
        b.set_attr("w:n", "2");
        assert_eq!((b.attr("v"), b.attr("n")), (Some("a<\"b\"".into()), Some("2".into())));
        b.remove_attr("v");
        b.set_text("uno\u{1} & dos");
        let mut o = String::new();
        b.write(&mut o);
        assert_eq!(o, "<w:b w:n=\"2\">uno &amp; dos</w:b>");
        let c = a.root.child("c").unwrap().clone();
        let d = a.copy(&c);
        assert!(d.id != c.id && a.root.path(c.id).map(|p| a.root.at_path(&p).unwrap().id) == Some(c.id));
    }
    #[test]
    fn garbage() {
        for s in ["", "<", "<a", "<a>", "</a>", "<a></b>", "<a b='>", "<!DOCTYPE a><a/>", "<a><!--", "x"] {
            assert!(Tree::read(s.as_bytes()).is_err(), "{s}");
        }
    }
}
