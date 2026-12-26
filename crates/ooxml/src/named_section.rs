//! Named sections of a text document (`text:section` in ODF). Word has nothing like them, so in
//! WordprocessingML each one is a block content control that says in its tag what it is: the name
//! is its title, and Word respects its lock. The text of a hidden one is hidden text as well.
use crate::key;
use crate::tree::{escape, insert, Child, Elem};

/// `w:tag` of the content control.
pub const TAG: &str = "rustyoffice.section";
const HIDDEN: &str = ".hidden";
/// The attributes of its password in the `w:sdtPr`, with our prefix.
pub const KEY: &str = "sectionKey";
pub const ALGORITHM: &str = "sectionKeyAlgorithm";
/// What its ODT said of it and nobody here changes (`NamedSection::look`), in the same place.
pub const LOOK: &str = "sectionLook";
const MAX_LOOK: usize = 4000;
/// The condition that hides it, and the file its content comes from: with which of its sections, if it
/// is not whole, and its kind as LibreOffice calls it. In the same place.
pub const CONDITION: &str = "sectionCondition";
pub const FILE: &str = "sectionFile";
pub const PART: &str = "sectionFilePart";
pub const FILTER: &str = "sectionFileKind";
/// Letters of each of them.
pub const MAX_SAID: usize = 2000;
/// Word takes no longer titles.
pub const MAX_NAME: usize = 64;

/// Letters of a key or of the name of its algorithm: the longest ones take less than half.
const MAX_KEY: usize = 200;

/// The password of a section, as ODF keeps it: its digest in base64 and the address that names the
/// algorithm, that may be missing. Word has nothing like it: in a DOCX they go in attributes of the
/// content control that it ignores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionKey {
    hash: String,
    algorithm: String,
}
impl SectionKey {
    /// For a new password, with the digest LibreOffice writes.
    pub fn new(password: &str) -> SectionKey {
        SectionKey { hash: key::odf(password), algorithm: key::ODF_SHA256.into() }
    }
    /// The one a file has. Nothing if it cannot be a digest.
    pub fn read(hash: &str, algorithm: Option<&str>) -> Option<SectionKey> {
        let (hash, algorithm) = (hash.trim(), algorithm.unwrap_or("").trim());
        let fine = hash.len() <= MAX_KEY && algorithm.len() <= MAX_KEY && !algorithm.chars().any(char::is_control);
        (fine && key::from_base64(hash).is_some_and(|h| !h.is_empty())).then(|| SectionKey { hash: hash.into(), algorithm: algorithm.into() })
    }
    /// Whether that is the password; `None` if the algorithm is not known.
    pub fn opens(&self, password: &str) -> Option<bool> {
        // Without a name it is SHA-1, unless it is as long as the other one.
        let algorithm = match &*self.algorithm {
            "" if key::from_base64(&self.hash).is_some_and(|h| h.len() == 32) => key::ODF_SHA256,
            "" => key::ODF_SHA1,
            a => a,
        };
        key::Keys { odf: Some((self.hash.clone(), algorithm.into(), None)), ..Default::default() }.opener(password)
    }
    /// The attributes of a `text:section`.
    pub fn odt_attributes(&self) -> String {
        let mut o = format!(" text:protection-key=\"{}\"", escape(&self.hash));
        if !self.algorithm.is_empty() {
            o += &format!(" text:protection-key-digest-algorithm=\"{}\"", escape(&self.algorithm));
        }
        o
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedSection {
    pub name: String,
    pub hidden: bool,
    pub protected: bool,
    pub key: Option<SectionKey>,
    /// Its background, its margins, its notes… as the reader of ODT writes them.
    pub look: Option<String>,
    /// It is hidden while this is so, as `text:condition` says it. `hidden` is how it is now.
    pub condition: Option<String>,
    pub link: Option<SectionLink>,
}
/// The file the content of a section comes from. It says a path that is not to be trusted: it is only
/// read when somebody asks for it, having seen which file it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SectionLink {
    /// As ODF writes it: from inside the package, what is beside the document is one folder up.
    pub href: String,
    /// Only a section of that file.
    pub part: String,
    pub filter: String,
}
impl SectionLink {
    /// Nothing if it leads nowhere, or is too long to be one.
    pub fn read(href: Option<&str>, part: Option<&str>, filter: Option<&str>) -> Option<SectionLink> {
        let of = |s: Option<&str>| said(s).unwrap_or_default();
        Some(SectionLink { href: said(href)?, part: of(part), filter: of(filter) })
    }
}
fn said(s: Option<&str>) -> Option<String> {
    s.map(str::trim).filter(|s| !s.is_empty() && s.len() <= MAX_SAID && !s.chars().any(char::is_control)).map(String::from)
}
/// A condition that can be kept.
pub fn condition(s: Option<&str>) -> Option<String> {
    said(s)
}
impl NamedSection {
    /// From the `w:val` of the tag, the title and the lock of a content control, and what its own attributes say.
    pub fn read(tag: Option<&str>, alias: Option<&str>, lock: Option<&str>, own: impl Fn(&'static str) -> Option<String>) -> Option<NamedSection> {
        let rest = tag?.strip_prefix(TAG)?;
        if !rest.is_empty() && rest != HIDDEN {
            return None;
        }
        Some(NamedSection {
            name: clean_name(alias.unwrap_or("")),
            hidden: rest == HIDDEN,
            protected: matches!(lock, Some("sdtContentLocked" | "contentLocked")),
            key: own(KEY).and_then(|k| SectionKey::read(&k, own(ALGORITHM).as_deref())),
            look: own(LOOK).filter(|l| !l.is_empty() && l.len() <= MAX_LOOK),
            condition: condition(own(CONDITION).as_deref()),
            link: own(FILE).and_then(|f| SectionLink::read(Some(&f), own(PART).as_deref(), own(FILTER).as_deref())),
        })
    }
    /// The one a content control is, if any.
    pub fn of(sdt: &Elem) -> Option<NamedSection> {
        let p = sdt.child("sdtPr").filter(|_| sdt.is("sdt"))?;
        let val = |k: &str| p.child(k).and_then(|x| x.attr("val"));
        NamedSection::read(val("tag").as_deref(), val("alias").as_deref(), val("lock").as_deref(), |k| p.attr(k))
    }
    /// Its `w:sdtPr`.
    pub fn properties(&self, id: u32) -> String {
        let mut key = self.key.as_ref().map_or(String::new(), |k| format!(" ro:{KEY}=\"{}\" ro:{ALGORITHM}=\"{}\"", escape(&k.hash), escape(&k.algorithm)));
        if let Some(l) = &self.look {
            key += &format!(" ro:{LOOK}=\"{}\"", escape(l));
        }
        let link = self.link.as_ref().map(|l| [(FILE, &l.href), (PART, &l.part), (FILTER, &l.filter)]);
        for (k, v) in self.condition.iter().map(|c| (CONDITION, c)).chain(link.into_iter().flatten()).filter(|x| !x.1.is_empty()) {
            key += &format!(" ro:{k}=\"{}\"", escape(v));
        }
        if !key.is_empty() {
            let mc = "http://schemas.openxmlformats.org/markup-compatibility/2006";
            key = format!(" xmlns:mc=\"{mc}\" xmlns:ro=\"{}\" mc:Ignorable=\"ro\"{key}", crate::chart::ODF_URI);
        }
        format!(
            "<w:sdtPr{key}><w:alias w:val=\"{}\"/><w:tag w:val=\"{TAG}{}\"/><w:id w:val=\"{id}\"/>{}</w:sdtPr>",
            escape(&self.name),
            if self.hidden { HIDDEN } else { "" },
            if self.protected { "<w:lock w:val=\"sdtContentLocked\"/>" } else { "" }
        )
    }
}
/// Whether some section of a part of a DOCX has a password.
pub fn any_key(xml: &[u8]) -> bool {
    // As `NamedSection::properties` writes it: nobody else does.
    let k = format!(" ro:{KEY}=\"");
    memchr::memmem::find(xml, k.as_bytes()).is_some()
}
/// On one line, without control characters, and not too long.
pub fn clean_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(1000).collect();
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect();
    s.trim_end().to_string()
}

const BEFORE_VANISH: &[&str] = &["rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline", "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish"];

/// Hides the text of what a section holds, or shows it again as it was. What was already hidden
/// on its own is kept apart by how it is written: `true`, and `on` for what said it was not.
/// The new elements have no identifier (0).
pub fn hide_text(e: &mut Elem, on: bool) {
    // Another one hidden inside goes its own way.
    if NamedSection::of(e).is_some_and(|s| s.hidden) {
        return;
    }
    if e.is("p") && !e.name.starts_with("a:") {
        let pre = e.prefix().to_string();
        let q = first_child(e, &pre, "pPr", 0);
        let had = q.child("rPr").is_some();
        if on || had {
            if !had {
                let r = Elem::new(0, &name(&pre, "rPr"));
                let k = q.children.iter().position(|h| matches!(h, Child::E(x) if x.is("sectPr") || x.is("pPrChange"))).unwrap_or(q.children.len());
                q.children.insert(k, Child::E(r));
            }
            if let Some(r) = q.child_mut("rPr") {
                set(r, on, &pre);
            }
        }
        tidy(q, "rPr");
        tidy(e, "pPr");
    } else if e.is("r") && !e.name.starts_with("a:") {
        // In a run of an equation, after its own properties.
        let math = e.name.starts_with("m:");
        let pre = if math { "w".to_string() } else { e.prefix().to_string() };
        let at = usize::from(math && matches!(e.children.first(), Some(Child::E(x)) if x.name.starts_with("m:rPr")));
        let r = first_child(e, &pre, "rPr", at);
        set(r, on, &pre);
        if r.children.is_empty() {
            e.children.remove(at);
        }
    }
    e.elems_mut().filter(|x| !x.is("rPr") && !x.is("pPr")).for_each(|x| hide_text(x, on));
}
fn name(pre: &str, n: &str) -> String {
    if pre.is_empty() { n.into() } else { format!("{pre}:{n}") }
}
/// The properties at the start of an element, which are made if they are not there.
fn first_child<'a>(e: &'a mut Elem, pre: &str, n: &str, at: usize) -> &'a mut Elem {
    let full = name(pre, n);
    if !matches!(e.children.get(at), Some(Child::E(x)) if *x.name == *full) {
        // They may come after some space.
        match e.children.iter().position(|h| matches!(h, Child::E(x) if *x.name == *full)) {
            Some(k) => {
                let x = e.children.remove(k);
                e.children.insert(at, x);
            }
            None => e.children.insert(at, Child::E(Elem::new(0, &full))),
        }
    }
    match &mut e.children[at] {
        Child::E(x) => x,
        Child::T(_) => unreachable!("an element was just put there"),
    }
}
fn tidy(e: &mut Elem, n: &str) {
    if e.child(n).is_some_and(|x| x.children.is_empty() && x.list().is_empty()) {
        e.remove(n);
    }
}
fn set(rpr: &mut Elem, on: bool, pre: &str) {
    let now = rpr.child("vanish").map(|v| v.attr("val"));
    let val = name(pre, "val");
    match (on, now.as_ref().map(Option::as_deref)) {
        (true, None) => insert(rpr, Elem::new(0, &name(pre, "vanish")), BEFORE_VANISH),
        (true, Some(v)) => {
            let own = if matches!(v, Some("0" | "false" | "off")) { "on" } else { "true" };
            if let Some(x) = rpr.child_mut("vanish") {
                x.set_attr(&val, own);
            }
        }
        (false, Some(None)) => {
            rpr.remove("vanish");
        }
        (false, Some(Some(v))) => {
            let off = v == "on";
            if let Some(x) = rpr.child_mut("vanish") {
                if off {
                    x.set_attr(&val, "0");
                } else {
                    x.remove_attr("val");
                }
            }
        }
        (false, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Tree;

    #[test]
    fn hidden_and_shown_again() {
        let xml = "<w:sdtContent><w:p><w:r><w:t>a</w:t></w:r><w:r><w:rPr><w:b/><w:vanish/><w:sz w:val=\"20\"/></w:rPr><w:t>b</w:t></w:r><w:r><w:rPr><w:vanish w:val=\"0\"/></w:rPr><w:t>c</w:t></w:r><m:oMath><m:r><m:rPr/><m:t>x</m:t></m:r></m:oMath></w:p></w:sdtContent>";
        let mut t = Tree::read(xml.as_bytes()).unwrap();
        hide_text(&mut t.root, true);
        let mut o = String::new();
        t.root.write(&mut o);
        assert_eq!(
            o,
            "<w:sdtContent><w:p><w:pPr><w:rPr><w:vanish/></w:rPr></w:pPr><w:r><w:rPr><w:vanish/></w:rPr><w:t>a</w:t></w:r><w:r><w:rPr><w:b/><w:vanish w:val=\"true\"/><w:sz w:val=\"20\"/></w:rPr><w:t>b</w:t></w:r><w:r><w:rPr><w:vanish w:val=\"on\"/></w:rPr><w:t>c</w:t></w:r><m:oMath><m:r><m:rPr/><w:rPr><w:vanish/></w:rPr><m:t>x</m:t></m:r></m:oMath></w:p></w:sdtContent>"
        );
        hide_text(&mut t.root, false);
        o.clear();
        t.root.write(&mut o);
        assert_eq!(o, xml);
    }
    #[test]
    fn keys_of_other_programs() {
        // Both of LibreOffice, for the same password: the second one says no algorithm.
        let new = SectionKey::read("PNdEhh9iB/HiF27QZdCXfDAWnnvloWvTsLNgO9v63/c=", Some("http://www.w3.org/2000/09/xmldsig#sha256")).unwrap();
        let old = SectionKey::read("MwhHSZzPegPmH8myri1lIL1syaE=", None).unwrap();
        for k in [&new, &old, &SectionKey::new("clavé"), &SectionKey { algorithm: String::new(), ..new.clone() }] {
            assert_eq!((k.opens("clavé"), k.opens("clave"), k.opens("")), (Some(true), Some(false), Some(false)), "{k:?}");
        }
        assert_eq!(SectionKey::new("clavé").hash, new.hash);
        assert_eq!(SectionKey::read("AAAA", Some("urn:other")).unwrap().opens("clavé"), None);
        for bad in ["", "no base64!", &"A".repeat(MAX_KEY + 1)] {
            assert_eq!(SectionKey::read(bad, None), None);
        }
    }
    #[test]
    fn names_and_tags() {
        let s = NamedSection { name: "A \"b\" & c".into(), hidden: true, protected: true, key: None, look: Some("a=1;b=\"2\"|&".into()), ..Default::default() };
        let far = NamedSection { condition: Some("ooow:x eq \"a & b\"".into()), link: SectionLink::read(Some("../a%20b.odt"), Some("Uno"), None), ..s.clone() };
        let x = format!("<w:sdt xmlns:w=\"w\">{}<w:sdtContent/></w:sdt>", far.properties(7));
        assert_eq!(NamedSection::of(&Tree::read(x.as_bytes()).unwrap().root), Some(far));
        for bad in ["", " ", "a\nb", &"a".repeat(MAX_SAID + 1)] {
            assert_eq!((SectionLink::read(Some(bad), None, None), condition(Some(bad))), (None, None));
        }
        for key in [None, Some(SectionKey::new("clavé")), SectionKey::read("MwhHSZzPegPmH8myri1lIL1syaE=", None)] {
            let s = NamedSection { key, ..s.clone() };
            let x = format!("<w:sdt xmlns:w=\"w\">{}<w:sdtContent/></w:sdt>", s.properties(7));
            assert_eq!(NamedSection::of(&Tree::read(x.as_bytes()).unwrap().root), Some(s));
        }
        assert_eq!(NamedSection::read(Some("other"), Some("x"), None, |_| None), None);
        assert_eq!(NamedSection::read(Some("rustyoffice.sections"), Some("x"), None, |_| None), None);
        assert_eq!(clean_name("  a\n b\t"), "a b");
        assert_eq!(clean_name(&"ñ".repeat(200)).chars().count(), MAX_NAME);
    }
}
