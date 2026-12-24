//! A part as a tree, with the namespace of each name.
use testdir::package::{events, Event};

pub const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Default, Debug)]
pub struct Element {
    pub ns: String,
    pub name: String,
    /// Namespace, name and value.
    pub attributes: Vec<(String, String, String)>,
    pub children: Vec<Element>,
    pub text: String,
    /// The document tells those who do not know its namespace to go past it (`mc:Ignorable`).
    pub ignored: bool,
    /// What it has, or itself, of a namespace that Office does not know and nothing says that can be ignored.
    pub foreign: Option<String>,
}

/// Namespaces that Office knows.
fn is_known(ns: &str) -> bool {
    ["http://schemas.openxmlformats.org/", "http://schemas.microsoft.com/", "http://purl.", "http://www.w3.org/", "urn:schemas-microsoft-com:"].iter().any(|k| ns.starts_with(k)) || ns.is_empty()
}

impl Element {
    pub fn read(b: &[u8]) -> Result<Element, String> {
        let s = std::str::from_utf8(b).map_err(|_| "not UTF-8")?;
        let mut open = vec![Element::default()];
        // With how deep the element that says each one is.
        let mut ignorable: Vec<(usize, String)> = vec![];
        events(s, &mut |e| match e {
            Event::Open(t) => {
                if t.attrs.iter().any(|a| a.0 == MC && a.1 == "Ignorable") {
                    ignorable.extend(t.named.iter().map(|n| (open.len(), n.to_string())));
                }
                let can_go = |ns: &str| ignorable.iter().any(|n| n.1 == ns);
                let mut names = std::iter::once((t.ns, t.name)).chain(t.attrs.iter().map(|a| (a.0, a.1)));
                let foreign = names.find(|n| !is_known(n.0) && !can_go(n.0)).map(|n| n.1.to_string());
                open.push(Element {
                    ns: t.ns.into(),
                    name: t.name.into(),
                    attributes: t.attrs.iter().map(|a| (a.0.into(), a.1.into(), a.2.clone())).collect(),
                    ignored: can_go(t.ns),
                    foreign,
                    ..Default::default()
                })
            }
            Event::Text(t) => open.last_mut().unwrap().text += &t,
            Event::Close => {
                let e = open.pop().unwrap();
                ignorable.retain(|n| n.0 < open.len());
                open.last_mut().unwrap().children.push(e);
            }
        })?;
        open.pop().and_then(|mut e| e.children.pop()).ok_or_else(|| "nothing in it".into())
    }
    /// An attribute by its name, whatever its namespace.
    pub fn get(&self, n: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.1 == n).map(|a| a.2.as_str())
    }
    pub fn num(&self, n: &str) -> Option<i64> {
        self.get(n)?.parse().ok()
    }
    /// The identifier of a relationship.
    pub fn rel(&self, n: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.0 == REL && a.1 == n).map(|a| a.2.as_str())
    }
    pub fn yes(&self, n: &str) -> bool {
        matches!(self.get(n), Some("1" | "true" | "on"))
    }
    pub fn child(&self, n: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == n)
    }
    pub fn all<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |c| c.name == n)
    }
    /// The children of a child: `under("fonts")` are the fonts.
    pub fn under(&self, n: &str) -> &[Element] {
        self.child(n).map_or(&[], |c| &c.children)
    }
    /// The `val` of a child.
    pub fn val(&self, n: &str) -> Option<&str> {
        self.child(n)?.get("val")
    }
    /// It and all it has, in order.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Element)) {
        f(self);
        self.children.iter().for_each(|c| c.walk(f));
    }
    /// The same without the fallbacks for old programs, that repeat what goes before them.
    pub fn seen<'a>(&'a self, f: &mut dyn FnMut(&'a Element)) {
        if self.ns == MC && self.name == "Fallback" {
            return;
        }
        f(self);
        self.children.iter().for_each(|c| c.seen(f));
    }
    pub fn found<'a>(&'a self, n: &str) -> Vec<&'a Element> {
        let mut v = vec![];
        self.seen(&mut |e| {
            if e.name == n {
                v.push(e)
            }
        });
        v
    }
}
