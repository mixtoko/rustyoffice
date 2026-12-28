//! The pictures that a document only names, which are in files outside of it. Nothing here reads them:
//! who shows the document asks for permission, reads those that may be, and leaves them here. They are
//! only seen: they are not saved, and the next time that it is opened they are not there.
use crate::Package;
use std::collections::HashMap;
use std::sync::Arc;

/// By what the document says of where they are.
pub type Linked = Arc<HashMap<String, Arc<Vec<u8>>>>;

/// The names that are taken from a document, and how long.
pub const MAX: usize = 200;
const MAX_NAME: usize = 4096;
const MAX_PARTS: usize = 20_000;

/// After the name of a picture that should be inside of the document and is not there.
pub const MISSING: &str = "#missing";
/// Said of a document with some that are not shown.
pub const UNSEEN: &str = "Las imágenes enlazadas fuera del documento no se ven.";
const LOST: &str = "Falta alguna imagen dentro del archivo.";

/// What is said of the document that has one that is not shown.
pub fn warning(target: &str) -> &'static str {
    if target.ends_with(MISSING) { LOST } else { UNSEEN }
}
/// What its box says: what it is, and where it is.
pub fn label(target: &str) -> String {
    let (what, t) = match target.strip_suffix(MISSING) {
        Some(t) => (crate::word("Imagen no encontrada"), t),
        None => (crate::word("Imagen enlazada"), target),
    };
    // It is painted: an address of a MB would be so each time.
    match (t.char_indices().nth(150), t.char_indices().nth_back(49)) {
        (Some((a, _)), Some((b, _))) if b > a => format!("{what}: {}…{}", &t[..a], &t[b..]),
        _ => format!("{what}: {t}"),
    }
}

/// The relationship of the picture of an `a:blip`: the one that the document has, or else the one outside.
pub fn named(blip: &crate::xml::Node) -> Option<&str> {
    blip.rel("embed").filter(|i| !i.is_empty()).or(blip.rel("link"))
}

impl Package {
    /// The pictures outside that some part of the document names, in order and each one once.
    pub fn linked_names(&mut self) -> Vec<String> {
        let mut parts: Vec<String> = self.names().filter(|n| n.ends_with(".rels")).take(MAX_PARTS).map(|n| n.replace("_rels/", "").trim_end_matches(".rels").to_string()).collect();
        parts.sort_unstable();
        let mut v: Vec<String> = vec![];
        for p in parts {
            for r in self.relationships(&p).into_values() {
                if r.external && r.kind == "image" && !r.target.ends_with(MISSING) && r.target.len() <= MAX_NAME && !v.contains(&r.target) {
                    v.push(r.target);
                    if v.len() == MAX {
                        return v;
                    }
                }
            }
        }
        v
    }
    /// The one that has been read for this name.
    pub fn linked(&self, name: &str) -> Option<Arc<Vec<u8>>> {
        self.linked.get(name).cloned()
    }
    pub fn set_linked(&mut self, l: Linked) {
        self.linked = l;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_endless_address_is_said_short() {
        let t = label(&format!("http://a/{}/é.png", "é".repeat(100_000)));
        assert!(t.chars().count() < 260 && t.contains("http://a/é") && t.contains('…') && t.ends_with("/é.png"), "{t}");
        for n in [0, 49, 50, 150, 199, 200, 201] {
            assert!(label(&"é".repeat(n)).chars().filter(|c| *c == 'é').count() == n.min(200), "{n}");
        }
    }

    #[test]
    fn they_are_named_and_never_saved() {
        let rel = |i: usize, kind: &str, to: &str, out: bool| format!("<Relationship Id=\"r{i}\" Type=\"x/{kind}\" Target=\"{to}\"{}/>", if out { " TargetMode=\"External\"" } else { "" });
        let one = format!("<R>{}{}{}{}</R>", rel(1, "image", "file:///a.png", true), rel(2, "image", "in.png", false), rel(3, "hyperlink", "b.png", true), rel(4, "image", "file:///a.png", true));
        let many = format!("<R>{}{}</R>", rel(0, "image", &"x".repeat(5000), true), (1..300).map(|i| rel(i, "image", &format!("{i}.png"), true)).collect::<String>());
        let mut q = Package::new(&[("word/_rels/document.xml.rels", &one), ("a.xml", "<a/>")]);
        assert_eq!(q.linked_names(), ["file:///a.png"]);
        assert!(q.linked("file:///a.png").is_none());
        q.set_linked(Arc::new(HashMap::from([("file:///a.png".to_string(), Arc::new(b"SEEN".to_vec()))])));
        assert_eq!(**q.linked("file:///a.png").unwrap(), *b"SEEN");
        assert!(q.fork().unwrap().linked("file:///a.png").is_some());
        let b = q.write().unwrap();
        assert!(!b.windows(4).any(|w| w == b"SEEN") && Package::from_bytes(b).unwrap().linked("file:///a.png").is_none());
        q.set("ppt/slides/_rels/s.xml.rels", many.into_bytes());
        assert_eq!(q.linked_names().len(), MAX);
    }
}
