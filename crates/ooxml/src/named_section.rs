//! Named sections of a text document (`text:section` in ODF). Word has nothing like them, so in
//! WordprocessingML each one is a block content control that says in its tag what it is: the name
//! is its title, and Word respects its lock. The text of a hidden one is hidden text as well.
use crate::tree::{insert, Child, Elem};

/// `w:tag` of the content control.
pub const TAG: &str = "rustyoffice.section";
const HIDDEN: &str = ".hidden";
/// Word takes no longer titles.
pub const MAX_NAME: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedSection {
    pub name: String,
    pub hidden: bool,
    pub protected: bool,
}
impl NamedSection {
    /// From the `w:val` of the tag, the title and the lock of a content control.
    pub fn read(tag: Option<&str>, alias: Option<&str>, lock: Option<&str>) -> Option<NamedSection> {
        let rest = tag?.strip_prefix(TAG)?;
        if !rest.is_empty() && rest != HIDDEN {
            return None;
        }
        Some(NamedSection { name: clean_name(alias.unwrap_or("")), hidden: rest == HIDDEN, protected: matches!(lock, Some("sdtContentLocked" | "contentLocked")) })
    }
    /// The one a content control is, if any.
    pub fn of(sdt: &Elem) -> Option<NamedSection> {
        let p = sdt.child("sdtPr").filter(|_| sdt.is("sdt"))?;
        let val = |k: &str| p.child(k).and_then(|x| x.attr("val"));
        NamedSection::read(val("tag").as_deref(), val("alias").as_deref(), val("lock").as_deref())
    }
    /// Its `w:sdtPr`.
    pub fn properties(&self, id: u32) -> String {
        format!(
            "<w:sdtPr><w:alias w:val=\"{}\"/><w:tag w:val=\"{TAG}{}\"/><w:id w:val=\"{id}\"/>{}</w:sdtPr>",
            crate::tree::escape(&self.name),
            if self.hidden { HIDDEN } else { "" },
            if self.protected { "<w:lock w:val=\"sdtContentLocked\"/>" } else { "" }
        )
    }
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
    fn names_and_tags() {
        let s = NamedSection { name: "A \"b\" & c".into(), hidden: true, protected: true };
        let x = format!("<w:sdt>{}<w:sdtContent/></w:sdt>", s.properties(7));
        assert_eq!(NamedSection::of(&Tree::read(x.as_bytes()).unwrap().root), Some(s));
        assert_eq!(NamedSection::read(Some("other"), Some("x"), None), None);
        assert_eq!(NamedSection::read(Some("rustyoffice.sections"), Some("x"), None), None);
        assert_eq!(clean_name("  a\n b\t"), "a b");
        assert_eq!(clean_name(&"ñ".repeat(200)).chars().count(), MAX_NAME);
    }
}
