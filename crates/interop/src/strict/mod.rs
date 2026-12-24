//! Whether Word, Excel and PowerPoint would have something to say against a file. They do not open
//! one, or offer to repair it, for things that the readers here and LibreOffice let pass: a child
//! out of its order, an identifier that is there twice, a reference to something that is not there.
//!
//! These are not all the rules of ECMA-376 (transitional), only those about what we write that are
//! easy to break: `order.rs` has the order of the children of the elements that are edited most, and
//! the other modules what one part says of another.
mod chart;
mod order;
mod sheet;
mod slides;
pub mod tree;
mod word;

use std::collections::{BTreeMap, HashMap, HashSet};
use tree::Element;

pub struct Rel {
    /// The last word of its type.
    pub kind: String,
    /// The part, from the root; as it is written, if it is outside.
    pub to: String,
    pub outside: bool,
}
/// The parts of a file as trees, with the relationships of each one by their identifier.
pub struct Book {
    pub parts: BTreeMap<String, Element>,
    pub rels: HashMap<String, BTreeMap<String, Rel>>,
}
impl Book {
    /// The part that a relationship of another points to.
    fn to(&self, from: &str, id: &str) -> Option<(&str, &Element)> {
        self.parts.get_key_value(&self.rels.get(from)?.get(id)?.to).map(|(n, e)| (n.as_str(), e))
    }
    /// Those of a kind.
    fn of<'a>(&'a self, from: &str, kind: &'a str) -> impl Iterator<Item = (&'a str, &'a Element)> + 'a {
        self.rels.get(from).into_iter().flat_map(|m| m.values()).filter(move |r| r.kind == kind && !r.outside).filter_map(|r| self.parts.get_key_value(&r.to).map(|(n, e)| (n.as_str(), e)))
    }
    fn read(b: &[u8], bad: &mut Bad) -> Result<Book, String> {
        let mut o = Book { parts: BTreeMap::new(), rels: HashMap::new() };
        for (n, d) in testdir::package::parts(b)? {
            if !n.ends_with(".xml") && !n.ends_with(".rels") || n == "[Content_Types].xml" {
                continue;
            }
            let e = match Element::read(&d) {
                Ok(e) => e,
                Err(e) => {
                    bad.say(&n, e);
                    continue;
                }
            };
            let Some((dir, file)) = n.strip_suffix(".rels").map(|x| x.rsplit_once('/').unwrap_or(("", x))) else {
                o.parts.insert(n, e);
                continue;
            };
            let dir = dir.strip_suffix("_rels").unwrap_or(dir).trim_end_matches('/');
            let m = e.children.iter().map(|r| {
                let (outside, to) = (r.get("TargetMode") == Some("External"), r.get("Target").unwrap_or_default());
                let kind = r.get("Type").unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string();
                (r.get("Id").unwrap_or_default().to_string(), Rel { kind, to: if outside { to.into() } else { ooxml::resolve(dir, to) }, outside })
            });
            let n = if dir.is_empty() { file.to_string() } else { format!("{dir}/{file}") };
            o.rels.insert(n, m.collect());
        }
        Ok(o)
    }
}

/// What is wrong in a file, once each: how many times goes with it.
struct Bad(BTreeMap<String, usize>);
impl Bad {
    fn say(&mut self, part: &str, what: impl std::fmt::Display) {
        *self.0.entry(format!("{part}: {what}")).or_default() += 1;
    }
    /// Says those that are there twice.
    fn twice<T: std::hash::Hash + Eq + std::fmt::Display>(&mut self, part: &str, what: &str, v: impl IntoIterator<Item = T>) {
        let mut seen = HashSet::new();
        for x in v {
            if let Some(x) = seen.replace(x) {
                self.say(part, format!("{what} {x} is there twice"));
            }
        }
    }
}

/// What is of others has to be in an extension, or the document has to say that it can be ignored.
fn foreign(part: &str, e: &Element, bad: &mut Bad) {
    if e.name == "ext" {
        return;
    }
    if let Some(n) = &e.foreign {
        bad.say(part, format!("nothing says that {n} of <{}> can be ignored", e.name));
    }
    e.children.iter().for_each(|c| foreign(part, c, bad));
}

/// Everything Office may complain about in a DOCX, XLSX or PPTX; empty if there is nothing.
/// Of an ODF or an EPUB, only what is wrong in the package.
pub fn problems(b: &[u8]) -> Vec<String> {
    let mut v = testdir::package::problems(b);
    if !testdir::package::parts(b).is_ok_and(|p| p.iter().any(|p| p.0 == "[Content_Types].xml")) {
        return v;
    }
    let mut bad = Bad(BTreeMap::new());
    match Book::read(b, &mut bad) {
        Ok(o) => {
            for (n, e) in o.parts.iter().filter(|p| !p.0.starts_with("customXml/")) {
                order::check(n, e, &mut bad);
                if ["word/", "xl/", "ppt/"].iter().any(|d| n.starts_with(d)) {
                    foreign(n, e, &mut bad);
                }
            }
            chart::check(&o, &mut bad);
            match o.of("", "officeDocument").next().map(|m| (m.0, m.1, m.1.name.as_str())) {
                Some((n, e, "document")) => word::check(&o, n, e, &mut bad),
                Some((n, e, "workbook")) => sheet::check(&o, n, e, &mut bad),
                Some((n, e, "presentation")) => slides::check(&o, n, e, &mut bad),
                _ => bad.say("the file", "has no main part"),
            }
        }
        Err(e) => bad.say("the file", e),
    }
    v.extend(bad.0.into_iter().map(|(e, n)| if n > 1 { format!("{e} (×{n})") } else { e }));
    v
}

/// For the tests: `what` names the file.
pub fn check(what: &str, b: &[u8]) {
    let v = problems(b);
    assert!(v.is_empty(), "{what}: Office may not open it:\n{}", v.join("\n"));
}

#[cfg(test)]
mod tests {
    use super::problems;
    use document::edit::Editor;

    /// Each of these is a fault that some version had, or nearly.
    #[test]
    fn faults_are_found() {
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        let s = e.write(s, "Hola", &[]).unwrap();
        e.insert_note(s, false).unwrap();
        let good = e.bytes().unwrap();
        assert_eq!(problems(&good), Vec::<String>::new());
        let broken = |part: &str, from: &str, to: &str| {
            let mut q = ooxml::Package::from_bytes(good.clone()).unwrap();
            let x = String::from_utf8(q.part(part).unwrap()).unwrap();
            assert!(x.contains(from), "{from} in {x}");
            q.set(part, x.replacen(from, to, 1).into_bytes());
            problems(&q.write().unwrap()).join("\n")
        };
        let (doc, notes) = ("word/document.xml", "word/footnotes.xml");
        for (part, from, to, what) in [
            (doc, "<w:pgSz ", "<w:cols/><w:pgSz ", "<pgSz> goes before <cols>"),
            (doc, "<w:sectPr>", "<w:p><w:r><w:commentReference w:id=\"7\"/></w:r></w:p><w:sectPr>", "<commentReference> 7 is not there"),
            (doc, "<w:sectPr>", "<w:p><w:pPr><w:pStyle w:val=\"Nadie\"/></w:pPr></w:p><w:sectPr>", "the paragraph style Nadie is not there"),
            (doc, "<w:sectPr>", "<w:tbl><w:tblGrid/><w:tr><w:tc/></w:tr></w:tbl><w:p/><w:sectPr>", "a cell does not end in a paragraph"),
            (doc, "<w:sectPr>", "<w:p><w:pPr><x:own xmlns:x=\"urn:x\"/></w:pPr></w:p><w:sectPr>", "<own> cannot be in <pPr>"),
            (notes, "</w:p></w:footnote></w:footnotes>", "<w:r><w:footnoteReference w:id=\"1\"/></w:r></w:p></w:footnote></w:footnotes>", "<footnoteReference> can only be in the text"),
        ] {
            let said = broken(part, from, to);
            assert!(said.contains(what), "{what}: {said}");
        }
        // What the document says that others can go past, wherever it is.
        let ignorable = format!("<w:p xmlns:x=\"urn:x\" xmlns:mc=\"{}\" mc:Ignorable=\"x\"><w:pPr><x:own/></w:pPr></w:p><w:sectPr>", super::tree::MC);
        assert_eq!(broken(doc, "<w:sectPr>", &ignorable), "");
    }
}
