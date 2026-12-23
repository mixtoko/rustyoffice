//! What is pasted, made part of the document: nothing in it can have the number of something that is
//! still there, and what can only be in the text does not go to a header or a note.
use super::*;

/// Copied text leaves behind what may only be once in a document.
fn without_marks(z: &mut Elem) {
    z.children.retain(|h| !matches!(h, Child::E(e) if matches!(e.local(), "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "commentReference")));
    z.remove_attr("paraId");
    z.remove_attr("textId");
}
fn first_paragraph(e: &Elem) -> Option<&Elem> {
    if e.is("p") { Some(e) } else { e.elems().find_map(first_paragraph) }
}
/// Whether a header, a footer or the notes have marks that can only be in the text.
pub(super) fn marks_out_of_place(root: &Elem) -> bool {
    let header = root.is("hdr") || root.is("ftr");
    let mut any = false;
    if header || root.is("footnotes") || root.is("endnotes") {
        root.walk(&mut |x| any |= is_note(x) || header && matches!(x.local(), "commentReference" | "commentRangeStart" | "commentRangeEnd"));
    }
    any
}
/// The notes marked in the text: whether each one is an endnote, and its number.
fn notes_in_text(root: &Elem) -> HashSet<(bool, String)> {
    let mut v = HashSet::new();
    root.walk(&mut |x| {
        if is_note(x) {
            v.extend(x.attr("id").map(|i| (x.is("endnoteReference"), i)));
        }
    });
    v
}
/// Changes the `w:id` of a note, or of its mark, however the prefix is called.
fn number(x: &mut Elem, n: i64) {
    if let Some((k, _)) = x.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) {
        x.set_attr(&k, &n.to_string());
    }
}

impl Editor {
    /// Makes copied text a part of the document, to be put next to paragraph `at`.
    pub(super) fn make_own(&mut self, v: &mut [Elem], at: u32) -> R<()> {
        let (mut notes, mut numbered) = (false, false);
        for y in v.iter_mut() {
            y.walk_mut(&mut |z| {
                z.remove("sectPr");
                without_marks(z);
                notes |= is_note(z);
                numbered |= matches!(z.local(), "docPr" | "sdtPr");
            });
        }
        if numbered {
            self.numbers_of_its_own(v);
        }
        if notes && !self.in_body(at) {
            let used = notes_in_text(&self.tree.root);
            self.notes_as_words(v, &used);
        } else if notes {
            self.copy_notes(v)?;
        }
        Ok(())
    }
    /// Other programs do not open a document with a note marked in a header, or in another note,
    /// nor with a comment in a header, and up to 0.5.0 they could be put there. The comment
    /// goes to the start of the text, and of a note that is nowhere else what it says stays.
    pub(super) fn marks_to_their_place(&mut self) {
        let mut comments: Vec<String> = vec![];
        let used = std::cell::OnceCell::new();
        for k in 0..self.others.len() {
            if !marks_out_of_place(&self.others[k].tree.root) {
                continue;
            }
            let mut root = self.others[k].tree.root.clone();
            if root.is("hdr") || root.is("ftr") {
                root.walk_mut(&mut |z| {
                    z.children.retain(|h| {
                        let Child::E(e) = h else { return true };
                        if e.is("commentReference") {
                            comments.extend(e.attr("id").filter(|i| !comments.contains(i)));
                        }
                        !matches!(e.local(), "commentRangeStart" | "commentRangeEnd" | "commentReference")
                    })
                });
            }
            let used = used.get_or_init(|| notes_in_text(&self.tree.root));
            self.notes_as_words(std::slice::from_mut(&mut root), used);
            self.others[k].tree.root = root;
            self.others[k].dirty = true;
            self.moved_marks = true;
        }
        self.tree.root.walk(&mut |x| {
            if x.is("commentReference") {
                comments.retain(|c| x.attr("id").as_ref() != Some(c));
            }
        });
        let marks: Vec<Child> = comments.iter().map(|id| Child::E(self.xml(&format!("<w:r><w:commentReference w:id=\"{}\"/></w:r>", ooxml::tree::escape(id))))).collect();
        let first = self.tree.root.child("body").and_then(|b| b.elems().find(|p| p.is("p")).or_else(|| b.elems().find_map(|x| first_paragraph(x)))).map(|p| p.id);
        if let Some(p) = first.filter(|_| !marks.is_empty()).and_then(|p| self.tree.root.find_mut(p)) {
            let k = after_ppr(p);
            p.children.splice(k..k, marks);
        }
    }
    /// Puts what the notes say instead of their marks, or nothing if they are still in the text.
    fn notes_as_words(&mut self, v: &mut [Elem], used: &HashSet<(bool, String)>) {
        let mut said: HashMap<(bool, String), String> = HashMap::new();
        for p in &self.others {
            for n in p.tree.root.elems().filter(|x| matches!(x.local(), "footnote" | "endnote") && x.attr("type").is_none()) {
                let Some(key) = n.attr("id").map(|i| (n.is("endnote"), i)).filter(|k| !used.contains(k)) else { continue };
                let mut o = String::new();
                for q in n.elems() {
                    q.walk(&mut |x| match x.local() {
                        "t" => o += &x.text(),
                        "tab" | "br" | "p" if !o.ends_with(' ') => o.push(' '),
                        _ => {}
                    });
                }
                if !o.trim().is_empty() {
                    said.insert(key, format!(" ({})", o.trim()));
                }
            }
        }
        for y in v {
            y.walk_mut(&mut |z| {
                if !z.elems().any(is_note) {
                    return;
                }
                for h in &mut z.children {
                    let Child::E(e) = h else { continue };
                    if let Some(s) = Some(&*e).filter(|e| is_note(e)).and_then(|e| said.get(&(e.is("endnoteReference"), e.attr("id")?))) {
                        let mut t = self.e("t", &[]);
                        set_t(&mut t, s);
                        *e = t;
                    }
                }
                z.children.retain(|h| !matches!(h, Child::E(e) if is_note(e)));
                if let Some(r) = z.child_mut("rPr") {
                    r.remove("vertAlign");
                    r.remove("rStyle");
                }
            });
        }
    }
    /// Drawings and content controls: what was cut keeps its number, and a copy gets another.
    fn numbers_of_its_own(&mut self, v: &mut [Elem]) {
        let (mut drawings, mut controls): (HashSet<String>, HashSet<String>) = Default::default();
        for r in [&self.tree.root].into_iter().chain(self.others.iter().map(|p| &p.tree.root)) {
            r.walk(&mut |x| match x.local() {
                "docPr" => drawings.extend(x.attr("id")),
                "sdtPr" => controls.extend(x.child("id").and_then(|i| i.attr("val"))),
                _ => {}
            });
        }
        let mut max = self.max_docpr();
        for y in v {
            y.walk_mut(&mut |x| match x.local() {
                "docPr" if x.attr("id").is_none_or(|i| !drawings.insert(i)) => {
                    max += 1;
                    x.set_attr("id", &max.to_string());
                }
                // Word gives one to those without it.
                "sdtPr" if x.child("id").and_then(|i| i.attr("val")).is_some_and(|i| !controls.insert(i)) => {
                    x.remove("id");
                }
                _ => {}
            });
        }
    }
    /// The note of a copied mark is copied too, or changing one would change both.
    fn copy_notes(&mut self, v: &mut [Elem]) -> R<()> {
        let mut used = notes_in_text(&self.tree.root);
        let mut copies: Vec<(bool, String, i64)> = vec![];
        for last in [false, true] {
            let mut next = 0i64;
            for p in &self.others {
                for n in p.tree.root.elems().filter(|x| x.is(if last { "endnote" } else { "footnote" })) {
                    next = next.max(n.attr("id").and_then(|i| i.parse().ok()).unwrap_or(0));
                }
            }
            for y in v.iter_mut() {
                y.walk_mut(&mut |x| {
                    if !is_note(x) || x.is("endnoteReference") != last {
                        return;
                    }
                    let Some(id) = x.attr("id").filter(|i| !used.insert((last, i.clone()))) else { return };
                    next = next.saturating_add(1);
                    number(x, next);
                    copies.push((last, id, next));
                });
            }
        }
        for (last, from, to) in copies {
            let k = self.notes_part(last)?;
            let Some(n) = self.others[k].tree.root.elems().find(|x| x.attr("id").as_ref() == Some(&from)).cloned() else { continue };
            let mut n = self.tree.copy(&n);
            number(&mut n, to);
            n.walk_mut(&mut without_marks);
            self.numbers_of_its_own(std::slice::from_mut(&mut n));
            self.add_to_part(k, n);
        }
        Ok(())
    }
}
