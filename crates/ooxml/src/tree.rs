//! Lossless XML tree, to edit one part and give back the rest exactly as it was.
use crate::fast_hash::FastMap;
use crate::light_sort::LightSort as _;
use crate::xml::{unescape, local, Node, MAX_DEPTH};
use crate::Error;

#[derive(Clone, Debug, PartialEq)]
pub struct Elem {
    /// Unique within its tree and never zero.
    pub id: u32,
    /// With prefix.
    pub name: Box<str>,
    /// As written, with the leading space.
    attrs: Box<str>,
    pub children: Vec<Child>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Child {
    E(Elem),
    /// Escaped text, CDATA, comments and processing instructions.
    T(Box<str>),
}
impl Child {
    pub fn weight(&self) -> usize {
        match self {
            Child::E(e) => e.weight(),
            Child::T(t) => std::mem::size_of::<Child>() + t.len(),
        }
    }
    /// The same, whatever identifiers there are in each.
    pub fn is_like(&self, o: &Child) -> bool {
        match (self, o) {
            (Child::E(a), Child::E(b)) => a.same_head(b) && a.children.len() == b.children.len() && a.children.iter().zip(&b.children).all(|(a, b)| a.is_like(b)),
            (Child::T(a), Child::T(b)) => a == b,
            _ => false,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Tree {
    before: Box<str>,
    pub root: Elem,
    next: u32,
    /// Groups being edited from inside, the outer one first. Never written: it is only for the editor.
    pub scope: Vec<u32>,
}

pub use xml::escape;

/// Inserts a child where it belongs according to `order`.
pub fn insert(parent: &mut Elem, e: Elem, order: &[&str]) {
    let named = |x: &Elem| order.iter().position(|n| *n == x.local());
    let k = |x: &Elem| {
        // An alternative goes where what is in it would, unless the order says its own place.
        let inside = || x.elems().find_map(|c| c.elems().next()).filter(|_| x.is("AlternateContent"));
        named(x).or_else(|| named(inside()?)).unwrap_or(order.len())
    };
    let is_own = k(&e);
    let i = parent.children.iter().rposition(|h| matches!(h, Child::E(x) if k(x) <= is_own)).map_or(0, |i| i + 1);
    parent.children.insert(i, Child::E(e));
}

/// `&` that start nothing, written as they should be; `None` if there are none.
fn loose_amps(s: &str) -> Option<String> {
    let mut o = String::new();
    let mut done = 0;
    for (i, _) in s.match_indices('&') {
        let r = &s[i + 1..];
        let name = r.bytes().take(12).position(|c| c == b';').map_or("", |f| &r[..f]);
        let valid = match name.strip_prefix('#') {
            Some(n) => match n.strip_prefix('x') {
                Some(h) => !h.is_empty() && h.bytes().all(|c| c.is_ascii_hexdigit()),
                None => !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()),
            },
            None => matches!(name, "amp" | "lt" | "gt" | "quot" | "apos"),
        };
        if !valid {
            o.push_str(&s[done..i]);
            o.push_str("&amp;");
            done = i + 1;
        }
    }
    (done > 0).then(|| o + &s[done..])
}

/// What [`Tree::mend`] knows on its way down.
struct Mender<'a> {
    known: &'a [(&'a str, &'a str)],
    /// Prefix of the root, that of nearly everything.
    main: String,
    bound: Vec<String>,
    changed: bool,
}
impl Mender<'_> {
    fn missing(&self, p: &str) -> Option<usize> {
        if p == self.main || p == "xml" || p == "xmlns" || self.bound.iter().any(|b| b == p) {
            return None;
        }
        self.known.iter().position(|k| k.0 == p)
    }
    fn element(&mut self, e: &mut Elem) {
        let had = self.bound.len();
        if e.attrs.contains("xmlns:") {
            self.bound.extend(e.pairs().filter_map(|a| a.0.strip_prefix("xmlns:")).map(String::from));
        }
        let mut lacks: Vec<usize> = self.missing(e.prefix()).filter(|_| e.name.contains(':')).into_iter().collect();
        if !e.attrs.is_empty() {
            for (k, v) in e.pairs() {
                lacks.extend(k.split_once(':').and_then(|k| self.missing(k.0)));
                // Prefixes named in a value: they have to be declared too.
                if k == "Requires" || k.ends_with(":Ignorable") {
                    lacks.extend(v.split_ascii_whitespace().filter_map(|p| self.missing(p)));
                }
            }
            if let Some(a) = loose_amps(&e.attrs) {
                (e.attrs, self.changed) = (a.into(), true);
            }
        }
        if !lacks.is_empty() {
            let mut a = e.attrs.to_string();
            for (_, k) in lacks.iter().enumerate().filter(|(i, k)| !lacks[..*i].contains(k)) {
                let (p, uri) = self.known[*k];
                a += &format!(" xmlns:{p}=\"{uri}\"");
                self.bound.push(p.into());
            }
            (e.attrs, self.changed) = (a.into(), true);
        }
        for h in &mut e.children {
            match h {
                Child::E(x) => self.element(x),
                Child::T(t) if t.starts_with("<") => {}
                Child::T(t) => {
                    if let Some(x) = loose_amps(t) {
                        (*t, self.changed) = (x.into(), true);
                    }
                }
            }
        }
        self.bound.truncate(had);
    }
}

impl Elem {
    /// Bytes of memory it takes, more or less, with all it has inside.
    pub fn weight(&self) -> usize {
        std::mem::size_of::<Child>() + self.name.len() + self.attrs.len() + self.children.iter().map(Child::weight).sum::<usize>()
    }
    /// Of the same name and with the same attributes.
    pub fn same_head(&self, o: &Elem) -> bool {
        self.name == o.name && self.attrs == o.attrs
    }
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
        // Names are short, and this is asked of every element: a search for longer texts takes more.
        self.name.bytes().rposition(|c| c == b':').map_or(&*self.name, |i| &self.name[i + 1..])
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
        self.pairs().collect()
    }
    /// The prefixes used here and inside that nothing declares on the way.
    pub fn undeclared(&self) -> Vec<&str> {
        fn look<'a>(e: &'a Elem, bound: &mut FastMap<&'a str, u32>, o: &mut Vec<&'a str>, seen: &mut FastMap<&'a str, ()>) {
            let own: Vec<&str> = e.pairs().filter_map(|a| a.0.strip_prefix("xmlns:")).collect();
            own.iter().for_each(|p| *bound.entry(p).or_default() += 1);
            let mut used = |p: &'a str| {
                if p != "xml" && bound.get(p).is_none_or(|n| *n == 0) && seen.insert(p, ()).is_none() {
                    o.push(p);
                }
            };
            if let Some((p, _)) = e.name.split_once(':') {
                used(p);
            }
            for (k, v) in e.pairs() {
                let (p, n) = k.split_once(':').unwrap_or(("", k));
                if !matches!(p, "" | "xmlns") {
                    used(p);
                }
                // These say prefixes too.
                if matches!(n, "Ignorable" | "MustUnderstand") && !p.is_empty() || k == "Requires" {
                    v.split_whitespace().for_each(&mut used);
                }
            }
            e.elems().for_each(|h| look(h, bound, o, seen));
            own.iter().for_each(|p| *bound.entry(p).or_default() -= 1);
        }
        let mut o = vec![];
        look(self, &mut FastMap::default(), &mut o, &mut FastMap::default());
        o
    }
    /// Takes along what `root` declares and it uses, to go somewhere else; not the namespaces that
    /// are there too (`common`).
    pub fn declare_from(&mut self, root: &Elem, common: &[&str]) {
        let of = |p: &str| root.pairs().find(|a| a.0.strip_prefix("xmlns:") == Some(p)).map(|a| a.1).filter(|v| !common.contains(v));
        let own: Vec<(String, String)> = self.undeclared().iter().filter_map(|p| Some((format!("xmlns:{p}"), of(p)?.into()))).collect();
        own.iter().for_each(|(k, v)| self.set_attr(k, &unescape(v.as_bytes())));
    }
    /// Whether some attribute may have this prefix; quick, to look for them in a whole document.
    pub fn has_attrs_of(&self, prefix: &str) -> bool {
        self.attrs.match_indices(prefix).any(|(i, p)| self.attrs[..i].ends_with(|c: char| c.is_ascii_whitespace()) && self.attrs[i + p.len()..].starts_with(':'))
    }
    fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        let mut r: &str = &self.attrs;
        std::iter::from_fn(move || {
            let i = r.find('=')?;
            let k = r[..i].trim();
            let begin = i + 1 + r[i + 1..].find(['"', '\''])? + 1;
            let f = r[begin..].find(r.as_bytes()[begin - 1] as char)?;
            let v = &r[begin..begin + f];
            r = &r[begin + f + 1..];
            Some((k, v))
        })
    }
    /// By full name or, if not found, without prefix.
    pub fn attr(&self, n: &str) -> Option<String> {
        let v = self.pairs().find(|a| a.0 == n).or_else(|| self.pairs().find(|a| local(a.0.as_bytes()) == n.as_bytes()))?.1;
        Some(unescape(v.as_bytes()).into_owned())
    }
    /// Attribute written exactly so, without prefix (`Id` does not find `x:Id`).
    pub fn plain_attr(&self, n: &str) -> Option<String> {
        self.pairs().find(|a| a.0 == n).map(|a| unescape(a.1.as_bytes()).into_owned())
    }
    /// Changes the attribute if it exists, keeping whatever prefix it has; otherwise adds it as `n`.
    pub fn set_attr(&mut self, n: &str, v: &str) {
        let mut o = String::with_capacity(self.attrs.len() + n.len() + v.len() + 4);
        let mut done = false;
        let sin = local(n.as_bytes()).to_vec();
        for (k, x) in self.pairs().filter(|a| can_be_a_name(a.0)) {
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
        for (k, x) in self.pairs().filter(|a| can_be_a_name(a.0)) {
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
    /// Where an element is if they are still numbered in the order they were read: only the
    /// children on the way are looked at. The positions to it, from here.
    fn guess(&self, id: u32) -> Option<Vec<usize>> {
        self.halves(id).or_else(|| self.children_one_by_one(id))
    }
    /// Which of its children has this number, without going one by one if they are in order.
    pub fn child_at(&self, id: u32) -> Option<usize> {
        let has = |i: usize| matches!(self.children.get(i), Some(Child::E(e)) if e.id == id);
        let quick = self.halves(id).and_then(|p| p.first().copied()).filter(|i| has(*i));
        quick.or_else(|| (0..self.children.len()).find(|i| has(*i)))
    }
    /// Where an element is, only if those of each one down to it are in order: without looking at all
    /// of them, and with no answer when it would take that.
    pub fn halves(&self, id: u32) -> Option<Vec<usize>> {
        let (mut e, mut path) = (self, vec![]);
        while e.id != id {
            let (mut from, mut to, mut last) = (0, e.children.len(), None);
            while from < to {
                let middle = from + (to - from) / 2;
                // What is not an element goes with the one before it.
                let k = (from..=middle).rev().find_map(|k| if let Child::E(x) = &e.children[k] { Some((k, x)) } else { None });
                match k {
                    Some((k, x)) if x.id > id => to = k,
                    _ => {
                        last = k.or(last);
                        from = middle + 1;
                    }
                }
            }
            let (i, next) = last?;
            path.push(i);
            e = next;
        }
        Some(path)
    }
    fn children_one_by_one(&self, id: u32) -> Option<Vec<usize>> {
        #[cfg(test)]
        tests::SEARCHED.set(tests::SEARCHED.get() + 1);
        let (mut e, mut path) = (self, vec![]);
        while e.id != id {
            let (i, next) = e.children.iter().enumerate().filter_map(|(i, h)| if let Child::E(x) = h { Some((i, x)) } else { None }).filter(|x| x.1.id <= id).max_by_key(|x| x.1.id)?;
            path.push(i);
            e = next;
        }
        Some(path)
    }
    /// Zero, which nothing has, is what is asked for when there is no element: a text not made yet.
    pub fn find(&self, id: u32) -> Option<&Elem> {
        if id == 0 {
            return None;
        }
        match self.guess(id) {
            Some(p) => self.at_path(&p),
            None => self.search(id),
        }
    }
    fn search(&self, id: u32) -> Option<&Elem> {
        #[cfg(test)]
        tests::SEARCHED.set(tests::SEARCHED.get() + 1);
        if self.id == id {
            return Some(self);
        }
        self.elems().find_map(|e| e.search(id))
    }
    pub fn find_mut(&mut self, id: u32) -> Option<&mut Elem> {
        if id == 0 {
            return None;
        }
        match self.guess(id) {
            Some(p) => self.at_path_mut(&p),
            None => self.search_mut(id),
        }
    }
    fn search_mut(&mut self, id: u32) -> Option<&mut Elem> {
        if self.id == id {
            return Some(self);
        }
        self.elems_mut().find_map(|e| e.search_mut(id))
    }
    /// Child positions from here down to the element.
    pub fn path(&self, id: u32) -> Option<Vec<usize>> {
        if id == 0 {
            return None;
        }
        self.guess(id).or_else(|| self.search_path(id))
    }
    fn search_path(&self, id: u32) -> Option<Vec<usize>> {
        if self.id == id {
            return Some(vec![]);
        }
        self.children.iter().enumerate().find_map(|(i, h)| match h {
            Child::E(e) => e.search_path(id).map(|mut c| {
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
        let list = self.list();
        // Each list with the room it needs: a tree has thousands of them.
        let mut a = Vec::with_capacity(list.len());
        a.extend(list.into_iter().map(|(k, v)| (k.into(), unescape(v.as_bytes()).into())));
        let mut children = Vec::with_capacity(self.elems().count());
        children.extend(self.elems().map(Elem::to_node));
        Node::from_parts(local(self.name.as_bytes()), a, children, self.text(), self.id)
    }
}

/// What a damaged file has between two attributes may have a quote on its own: written again among others,
/// the element would not end where it did.
fn can_be_a_name(k: &str) -> bool {
    !k.contains(['"', '\'', '<', '>'])
}
/// Whether there are more elements after what should be a whole document.
pub fn goes_on(mut rest: &str) -> bool {
    loop {
        rest = rest.trim_start();
        let end = if rest.starts_with("<!--") { "-->" } else if rest.starts_with("<?") { "?>" } else { return rest.contains('<') };
        let Some(i) = rest.find(end) else { return true };
        rest = &rest[i + end.len()..];
    }
}

/// Most have only one, and a vector starts with room for four.
fn give(p: &mut Elem, h: Child) {
    if p.children.is_empty() {
        p.children.reserve_exact(1);
    }
    p.children.push(h);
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
        // How deep each open list that is one with its parent is.
        let mut lists: Vec<usize> = vec![];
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
                    if lists.last() == Some(&stack.len()) && stack.last().is_some_and(|p| *p.name == *n.trim()) {
                        lists.pop();
                        continue;
                    }
                    let e = stack.pop().ok_or_else(|| damaged("XML mal cerrado"))?;
                    if *e.name != *n.trim() {
                        return Err(damaged("XML mal cerrado"));
                    }
                    Some(e)
                } else {
                    let (t, is_blank) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
                    let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
                    // The lists of a package inside of themselves, as damaged files have: they are one, for
                    // whoever looks in them and for whoever adds to them, however many there are.
                    if matches!(local(t[..k].as_bytes()), b"Relationships" | b"Types") && stack.last().is_some_and(|p| *p.name == t[..k]) {
                        if !is_blank {
                            lists.push(stack.len());
                        }
                        continue;
                    }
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
                        Some(p) => {
                            give(p, Child::E(e));
                        }
                        // What goes on after its end would be lost on writing it. The lists of a
                        // package are read as far as they go, as everywhere else.
                        None if !e.is("Relationships") && !e.is("Types") && goes_on(&s[i..]) => return Err(damaged("XML mal cerrado")),
                        None => return Ok(Tree { before: before.into(), root: e, next, scope: vec![] }),
                    }
                }
                continue;
            };
            match stack.last_mut() {
                Some(p) => give(p, Child::T(r[..n].into())),
                None if r.starts_with("<?xml") => before = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n".into(),
                None => {}
            }
            i += n;
        }
        Err(damaged("XML incompleto"))
    }
    /// Whether any other program would read it too: this reader takes names with anything in them and
    /// what is between two attributes. For what comes from outside and is going to be written.
    pub fn is_well_formed(&self) -> bool {
        let mut good = true;
        self.root.walk(&mut |e| {
            good = good && is_name(&e.name) && good_attributes(&e.attrs) && e.children.iter().all(|c| !matches!(c, Child::T(t) if !good_text(t)));
        });
        good && self.root.undeclared().is_empty()
    }
    /// Whether it can also be put inside another file: with what would be around it, it cannot be so
    /// deep that the file is refused when it is read again.
    pub fn can_go_inside(&self) -> bool {
        fn depth(e: &Elem) -> usize {
            1 + e.elems().map(depth).max().unwrap_or(0)
        }
        const AROUND: usize = 48;
        depth(&self.root) + AROUND <= MAX_DEPTH && self.is_well_formed()
    }
    pub fn new_id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    /// Makes valid what this reader forgives and others do not: prefixes used without being declared,
    /// if they are among `known` (prefix and namespace), and `&` that start nothing. `true` if there
    /// was something to mend.
    pub fn mend(&mut self, known: &[(&str, &str)]) -> bool {
        let main = self.root.prefix().to_string();
        let declared = main.is_empty() || self.root.pairs().any(|a| a.0.strip_prefix("xmlns:") == Some(&main));
        let mut m = Mender { known, main: if declared { main } else { String::new() }, bound: vec![], changed: false };
        m.element(&mut self.root);
        m.changed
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
        self.number(&mut c);
        c
    }
    /// Gives an element made elsewhere, and all it has inside, identifiers of this tree.
    fn number(&mut self, e: &mut Elem) {
        e.walk_mut(&mut |x| {
            x.id = self.next;
            self.next += 1;
        });
    }
    /// Standalone XML fragment with a single element.
    pub fn from_text(&mut self, s: &str) -> Elem {
        let mut e = Tree::read(s.as_bytes()).expect("XML propio").root;
        self.number(&mut e);
        e
    }
    /// The same with one that comes from a file: a damaged one may not be read again.
    pub fn from_foreign(&mut self, s: &str) -> Option<Elem> {
        let mut e = Tree::read(s.as_bytes()).ok()?.root;
        self.number(&mut e);
        Some(e)
    }
    pub fn write(&self) -> Vec<u8> {
        let mut o = self.before.to_string();
        self.root.write(&mut o);
        o.into_bytes()
    }
}

fn has_control(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || s.contains(['\u{fffe}', '\u{ffff}'])
}
/// Text between two elements; comments and such come whole.
fn good_text(s: &str) -> bool {
    !has_control(s)
        && match s.strip_prefix("<!--") {
            Some(c) => !c.trim_end_matches("-->").contains("--"),
            None if s.starts_with('<') => !s.starts_with("<?xml"),
            None => !s.contains("]]>") && good_amps(s),
        }
}
/// Each `&` starts something every program knows.
fn good_amps(s: &str) -> bool {
    s.split('&').skip(1).all(|r| {
        let Some((e, _)) = r.split_once(';') else { return false };
        let number = |d: &str, base| d.bytes().all(|b| b.is_ascii_alphanumeric()) && u32::from_str_radix(d, base).ok().and_then(char::from_u32).is_some_and(|c| c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}') || matches!(c, '\t' | '\n' | '\r'));
        match e.strip_prefix('#') {
            Some(d) => d.strip_prefix('x').map_or_else(|| number(d, 10), |h| number(h, 16)),
            None => matches!(e, "amp" | "lt" | "gt" | "quot" | "apos"),
        }
    })
}
fn is_name(s: &str) -> bool {
    let part = |s: &str| s.starts_with(|c: char| c.is_alphabetic() || c == '_') && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '\u{b7}'));
    match s.split_once(':') {
        Some((p, n)) => part(p) && part(n),
        None => part(s),
    }
}
/// Attributes as they are in the file: each one after a blank, with its value in quotes, and none twice.
fn good_attributes(mut s: &str) -> bool {
    // The whole of it: a form feed is a blank here, and not in XML.
    if has_control(s) {
        return false;
    }
    let mut names: Vec<&str> = vec![];
    while !s.is_empty() {
        let t = s.trim_ascii_start();
        if t.is_empty() {
            break;
        }
        let Some((name, v)) = t.split_once('=').filter(|_| t.len() < s.len()) else { return false };
        let (name, v) = (name.trim_ascii_end(), v.trim_ascii_start());
        let Some(q) = v.chars().next().filter(|q| matches!(q, '"' | '\'')) else { return false };
        let Some((value, rest)) = v[1..].split_once(q) else { return false };
        if !is_name(name) || value.contains('<') || !good_amps(value) || name.starts_with("xmlns:") && value.is_empty() {
            return false;
        }
        names.push(name);
        s = rest;
    }
    let n = names.len();
    names.light_sort();
    names.dedup();
    names.len() == n
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    thread_local! {
        /// Elements looked at one after another.
        pub(super) static SEARCHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    /// The quote between two attributes of a damaged file went on to the end of what is written.
    #[test]
    fn a_damaged_element_can_be_written_again() {
        for damage in ["k\"=\" ' \" '", "k'=' \" ' \""] {
            let mut t = Tree::read(format!("<a one=\"1\" two='\"' {damage}><b/></a>").as_bytes()).unwrap();
            t.root.set_attr("new", "n");
            t.root.remove_attr("one");
            let again = Tree::read(&t.write()).expect("what is written is read again");
            assert_eq!((again.root.attr("new").as_deref(), again.root.attr("two").as_deref(), again.root.attr("one")), (Some("n"), Some("\""), None), "{damage}");
            assert_eq!(again.root.elems().count(), 1);
        }
    }
    #[test]
    fn what_goes_on_after_its_end_is_not_dropped() {
        assert!(Tree::read(b"<a><b/></a>\n<!-- x --><?y z?>\n").is_ok());
        for x in ["<a><b/></a><b/>", "<a></b></a>", "<a/></a>", "<a/><!-- <c/>"] {
            assert!(Tree::read(x.as_bytes()).is_err(), "{x}");
        }
        assert!(Tree::read(b"<Relationships/></Relationships>").is_ok());
    }
    /// The transition of a slide, or the controls of a sheet: the alternative is where they would be.
    #[test]
    fn an_alternative_has_the_place_of_what_is_in_it() {
        const ORDER: [&str; 4] = ["a", "b", "c", "extLst"];
        let put = |x: &str, n: &str| {
            let mut a = Tree::read(format!("<r xmlns:mc='m'>{x}</r>").as_bytes()).unwrap();
            let e = a.from_text(n);
            insert(&mut a.root, e, &ORDER);
            a.root.elems().map(|e| e.elems().next().and_then(|c| c.elems().next()).unwrap_or(e).local().to_string()).collect::<String>()
        };
        let b = "<mc:AlternateContent><mc:Choice Requires='z'><b/></mc:Choice><mc:Fallback/></mc:AlternateContent>";
        assert_eq!(put(&format!("<a/>{b}"), "<c/>"), "abc");
        assert_eq!(put(&format!("{b}<c/>"), "<a/>"), "abc");
        assert_eq!(put("<a/><c/>", b), "abc");
        // Of an empty one nothing is known: before it.
        assert_eq!(put("<a/><mc:AlternateContent/>", "<b/>"), "abAlternateContent");
    }
    #[test]
    fn elements_are_found_without_looking_at_all() {
        let mut a = Tree::read(format!("<r>{}</r>", "<a><b/>x<c><d/></c></a>".repeat(200)).as_bytes()).unwrap();
        fn all(e: &Elem, at: &mut Vec<usize>, o: &mut Vec<(u32, Vec<usize>)>) {
            o.push((e.id, at.clone()));
            for (i, h) in e.children.iter().enumerate() {
                if let Child::E(e) = h {
                    at.push(i);
                    all(e, at, o);
                    at.pop();
                }
            }
        }
        let check = |a: &mut Tree| {
            let mut o = vec![];
            all(&a.root, &mut vec![], &mut o);
            for (id, path) in o {
                assert_eq!(a.root.path(id), Some(path));
                assert!(a.root.find(id).is_some_and(|e| e.id == id) && a.root.find_mut(id).is_some_and(|e| e.id == id));
            }
            assert!(a.root.find(1_000_000).is_none() && a.root.path(1_000_000).is_none());
        };
        let n = SEARCHED.get();
        let ids: Vec<u32> = a.root.elems().map(|e| e.id).collect();
        assert!(ids.iter().all(|id| a.root.find(*id).is_some()));
        assert_eq!(SEARCHED.get(), n);
        check(&mut a);
        // What was moved or is new is found too.
        let e = a.root.children.remove(150);
        a.root.children.insert(3, e);
        let first = a.root.elems().next().unwrap().clone();
        let new = a.copy(&first);
        a.root.children.insert(0, Child::E(new));
        a.root.children[70..90].reverse();
        check(&mut a);
    }
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:a xmlns:w=\"u\" r:id='a\"b'><w:b  w:v=\"1 &gt; 0\"/> x&amp;y <!-- c --><![CDATA[<z>]]><w:c><d/></w:c></w:a>";
    #[test]
    fn lists_of_a_package_inside_of_themselves() {
        let one = |s: &str| String::from_utf8(Tree::read(s.as_bytes()).unwrap().write()).unwrap();
        assert_eq!(one("<Types><Types x='1'><Types><Default/></Types><Override/></Types><Default/></Types>"), "<Types><Default/><Override/><Default/></Types>");
        assert_eq!(one("<r:Relationships><r:Relationships/><r:Relationship/></r:Relationships>"), "<r:Relationships><r:Relationship/></r:Relationships>");
        // Anything else is as it was.
        for s in ["<p><p><r/></p></p>", "<Types><Default><Types/></Default></Types>"] {
            assert_eq!(one(s), s);
        }
        // However deep: whoever has to take something out of them could not.
        let deep = |n: usize| format!("{}<Default/><Types/><Override><Types/></Override>{}<Default/></Types>", "<Types>".repeat(n), "</Types>".repeat(n - 1));
        assert_eq!(one(&deep(5000)), "<Types><Default/><Override><Types/></Override><Default/></Types>");
        assert!(Tree::read(&deep(3).as_bytes()[..60]).is_err());
    }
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
    fn what_others_would_not_read() {
        let good = |x: &str| Tree::read(x.as_bytes()).unwrap().is_well_formed();
        assert!(!good(X) && good(&X.replacen("xmlns:w", "xmlns:r=\"v\" xmlns:w", 1)));
        assert!(good("<a:b xmlns:a=\"u\" xmlns:ñ='v'\n x = \"1\"\ty='\"' ñ:z_1.a-b=\"&#x41;&#10;\"><_c/>\u{9}</a:b>"));
        for x in ["<a\"b\"/>", "<a b=\"2m name=\"x\" c=\"/>", "<a b=\"1\"c=\"2\"/>", "<a b=\"1\" b=\"2\"/>", "<a b/>", "<a b=1/>", "<a 1b=\"\"/>", "<a:b:c/>", "<a>\u{1}</a>", "<a b=\"\u{2}\"/>", "<a b\u{c}=\"1\"/>", "<a\u{c}b=\"1\"/>", "<a b=\"<\"/>", "<a><:b/></a>", "<a>]]></a>", "<a><?xml version=\"1.0\"?></a>", "<a><!-- a -- b --></a>", "<a>\u{ffff}</a>", "<a>&b;</a>", "<a>& </a>", "<a>&#1;</a>", "<a>&#x+41;</a>", "<a b=\"&\"/>", "<a xmlns:b=\"\"/>"] {
            assert!(!good(x), "{x}");
        }
    }
    #[test]
    fn prefixes_and_who_declares_them() {
        let read = |x: &str| Tree::read(x.as_bytes()).unwrap().root;
        let a = read("<a xmlns:p='P' xmlns:q='Q&amp;1'><p:b q:c='' xml:lang='es'><d xmlns:e='E'><e:f/></d><e:g/><m:h xmlns:m='M' m:Ignorable='q n' Requires='o'/></p:b></a>");
        assert_eq!(a.undeclared(), ["e", "n", "o"]);
        let mut b = a.child("b").unwrap().clone();
        assert_eq!(b.undeclared(), ["p", "q", "e", "n", "o"]);
        b.declare_from(&a, &["P"]);
        assert_eq!((b.undeclared(), b.attr("xmlns:q").as_deref()), (vec!["p", "e", "n", "o"], Some("Q&1")));
        assert!(!Tree::read(b"<a xmln-:c='C'><c:b/></a>").unwrap().is_well_formed());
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
    fn mending() {
        const K: &[(&str, &str)] = &[("p", "up"), ("q", "uq"), ("z", "uz")];
        let mended = |s: &str| {
            let mut a = Tree::read(s.as_bytes()).unwrap();
            let r = a.mend(K);
            assert!(!a.mend(K), "{s}");
            (r, String::from_utf8(a.write()).unwrap())
        };
        // What is fine stays as it was, and so does what is not known.
        for s in [X, "<p:a xmlns:p=\"1\"><p:b/><c q:d=\"1\" xmlns:q=\"2\"><q:e/></c></p:a>", "<a><n:b n:c=\"\"/>&#38;&#x26;&amp;<![CDATA[a & b]]><!-- & --></a>"] {
            assert_eq!(mended(s), (false, s.to_string()));
        }
        // Each where it is used, and not again inside.
        assert_eq!(mended("<a><p:b><p:c/></p:b><p:b/><d q:e=\"1\"/></a>").1, "<a><p:b xmlns:p=\"up\"><p:c/></p:b><p:b xmlns:p=\"up\"/><d q:e=\"1\" xmlns:q=\"uq\"/></a>");
        assert_eq!(mended("<p:a><p:b/></p:a>").1, "<p:a xmlns:p=\"up\"><p:b/></p:a>");
        assert_eq!(mended("<a xmlns:q=\"uq\" q:Ignorable=\"p q\"><b Requires=\"z\"/></a>").1, "<a xmlns:q=\"uq\" q:Ignorable=\"p q\" xmlns:p=\"up\"><b Requires=\"z\" xmlns:z=\"uz\"/></a>");
        assert_eq!(mended("<a b='&x'>R&D &amp; &nbsp; & &#; ñ&</a>").1, "<a b='&amp;x'>R&amp;D &amp; &amp;nbsp; &amp; &amp;#; ñ&amp;</a>");
    }
    #[test]
    fn garbage() {
        for s in ["", "<", "<a", "<a>", "</a>", "<a></b>", "<a b='>", "<!DOCTYPE a><a/>", "<a><!--", "x"] {
            assert!(Tree::read(s.as_bytes()).is_err(), "{s}");
        }
    }
}
