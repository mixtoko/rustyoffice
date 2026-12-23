//! A document cut into chapters at its headings, each one a document of its own.
use super::outline::EntryKind;
use super::*;

/// A document cut into chapters; the first piece, before the first heading, may be empty.
pub struct Chapters {
    package: Package,
    part: String,
    /// Without what the body has, which is apart.
    tree: Tree,
    all: Vec<Child>,
    /// Title of each chapter, and its first child of the body.
    starts: Vec<(String, usize)>,
}
const REFERENCES: [&str; 2] = ["headerReference", "footerReference"];

impl Editor {
    /// Cuts it at the headings of these first levels of the outline.
    pub fn cut_in_chapters(&mut self, levels: u8) -> R<Chapters> {
        let bytes = self.bytes()?;
        let titles: HashMap<u32, String> = self.outline().into_iter().filter(|e| matches!(e.kind, EntryKind::Title(n) if n < levels)).map(|e| (e.position.p, e.text)).collect();
        let mut tree = self.tree.clone();
        let mut all = tree.root.child_mut("body").map(|b| std::mem::take(&mut b.children)).ok_or("el documento no tiene texto")?;
        // Between them there are only the line breaks of the file.
        all.retain(|h| matches!(h, Child::E(_)));
        let starts = all.iter().enumerate().filter_map(|(i, h)| match h {
            Child::E(x) if x.is("p") => titles.get(&x.id).map(|t| (t.clone(), i)),
            _ => None,
        });
        let starts = starts.collect();
        Ok(Chapters { package: Package::from_bytes(bytes).map_err(|e| e.to_string())?, part: self.part.clone(), tree, all, starts })
    }
}

/// The section that a child of the body ends, if any.
fn section_of(h: &Child) -> Option<&Elem> {
    match h {
        Child::E(x) if x.is("sectPr") => Some(x),
        Child::E(x) if x.is("p") => x.child("pPr")?.child("sectPr"),
        _ => None,
    }
}
impl Chapters {
    pub fn titles(&self) -> impl Iterator<Item = &str> {
        self.starts.iter().map(|s| s.0.as_str())
    }
    /// The document with only what comes before the first chapter (0), or with that chapter.
    pub fn piece(&mut self, k: usize) -> R<Vec<u8>> {
        let body = self.tree.root.child("body").ok_or("el documento no tiene texto")?;
        let all = &self.all;
        let from = if k == 0 { 0 } else { self.starts.get(k - 1).ok_or("no hay más capítulos")?.1 };
        let to = self.starts.get(k).map_or(all.len(), |s| s.1);
        let mut new: Vec<Child> = all[from..to].iter().filter(|h| !matches!(h, Child::E(x) if x.is("sectPr"))).cloned().collect();
        // What it ends with is said by the section it is in, that may end later.
        let last = all[to.saturating_sub(1).max(from)..].iter().find_map(section_of).cloned();
        if let Some(Child::E(p)) = new.last_mut().filter(|h| section_of(h).is_some()) {
            if let Some(q) = p.child_mut("pPr") {
                q.remove("sectPr");
            }
        }
        if !new.iter().any(|h| matches!(h, Child::E(x) if x.is("p"))) {
            let w = body.prefix();
            new.push(Child::E(Elem::new(0, &if w.is_empty() { "p".into() } else { format!("{w}:p") })));
        }
        new.extend(last.map(Child::E));
        // The headers that a section does not say are those of the one before.
        let mut inherited: Vec<Elem> = vec![];
        for s in all[..from].iter().filter_map(section_of) {
            for r in s.elems().filter(|r| REFERENCES.contains(&r.local())) {
                inherited.retain(|i| i.local() != r.local() || i.attr("type") != r.attr("type"));
                inherited.push(r.clone());
            }
        }
        let first = new.iter_mut().find(|h| section_of(h).is_some()).and_then(|h| match h {
            Child::E(x) => if x.is("p") { x.child_mut("pPr")?.child_mut("sectPr") } else { Some(x) },
            Child::T(_) => None,
        });
        if let Some(s) = first {
            inherited.retain(|i| !s.elems().any(|r| r.local() == i.local() && r.attr("type") == i.attr("type")));
            s.children.splice(0..0, inherited.into_iter().map(Child::E));
        }
        let mut tree = self.tree.clone();
        if let Some(b) = tree.root.child_mut("body") {
            b.children = new;
        }
        self.package.refresh();
        self.package.set(&self.part, tree.write());
        self.package.write().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(b: Vec<u8>) -> Vec<String> {
        let e = Editor::new(b).unwrap();
        let mut v = vec![];
        e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut |p| v.push(p.text())));
        v
    }
    #[test]
    fn at_the_headings_with_their_sections() {
        let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let h = |n: u8, s: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
        let p = |s: &str, more: &str| format!("<w:p><w:pPr>{more}</w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
        let body = format!(
            "{}{}{}{}{}{}<w:sectPr><w:pgSz w:w=\"9000\" w:h=\"5000\"/></w:sectPr>",
            p("cover", "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdH\"/><w:pgSz w:w=\"3000\" w:h=\"4000\"/></w:sectPr>"),
            h(0, "One"),
            p("a", "<w:sectPr><w:pgSz w:w=\"5000\" w:h=\"4000\"/></w:sectPr>"),
            h(1, "Inner"),
            h(0, "Two"),
            p("b", "")
        );
        let xml = format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}</w:body></w:document>");
        q.set("word/document.xml", xml.into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let mut c = e.cut_in_chapters(1).unwrap();
        assert_eq!(c.titles().collect::<Vec<_>>(), ["One", "Two"]);
        assert_eq!(text(c.piece(0).unwrap()), ["cover"]);
        assert_eq!(text(c.piece(1).unwrap()), ["One", "a", "Inner"]);
        assert_eq!(text(c.piece(2).unwrap()), ["Two", "b"]);
        assert!(c.piece(3).is_err());
        let x = |b: Vec<u8>| String::from_utf8(Package::from_bytes(b).unwrap().part("word/document.xml").unwrap()).unwrap();
        // Each one with the size of its page, and with the header it had from before.
        let (zero, two) = (x(c.piece(0).unwrap()), x(c.piece(2).unwrap()));
        assert!(zero.contains("w:w=\"3000\"") && zero.matches("sectPr>").count() == 2, "{zero}");
        assert!(two.contains("w:w=\"9000\"") && two.contains("rIdH") && !two.contains("5000\" w:h=\"4000"), "{two}");
        assert_eq!(e.cut_in_chapters(2).unwrap().titles().count(), 3);
        // Nothing to cut at.
        let mut c = Editor::blank().cut_in_chapters(1).unwrap();
        assert_eq!((c.titles().count(), text(c.piece(0).unwrap()).len()), (0, 1));
    }
}
