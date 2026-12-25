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
use ooxml::NOTES_ANYWHERE as ANYWHERE;

/// Whether a part has marks that can only be in the text. LibreOffice does not open a comment in a
/// note either, but Word does: that counts only with `strict`.
fn out_of_place(root: &Elem, strict: bool) -> bool {
    let header = root.is("hdr") || root.is("ftr");
    let mut any = false;
    if header || root.is("footnotes") || root.is("endnotes") {
        root.walk(&mut |x| any |= is_note(x) || (header || strict) && is_comment(x));
    }
    any
}
pub(super) fn marks_out_of_place(root: &Elem) -> bool {
    out_of_place(root, false)
}
fn is_comment(x: &Elem) -> bool {
    matches!(x.local(), "commentReference" | "commentRangeStart" | "commentRangeEnd")
}
/// Whether a note is an endnote, and its number.
type NoteKey = (bool, String);
/// The notes marked in the text, and whether there are others in its text boxes.
pub(super) fn notes_in_text(root: &Elem) -> (HashSet<NoteKey>, bool) {
    fn go(x: &Elem, v: &mut HashSet<NoteKey>, boxed: &mut bool) {
        for y in x.elems() {
            if y.is("txbxContent") {
                y.walk(&mut |z| *boxed |= is_note(z));
            } else {
                if is_note(y) {
                    v.extend(y.attr("id").map(|i| (y.is("endnoteReference"), i)));
                }
                go(y, v, boxed);
            }
        }
    }
    let (mut v, mut boxed) = (HashSet::new(), false);
    go(root, &mut v, &mut boxed);
    (v, boxed)
}
/// What the notes that are not in the text say.
fn said(parts: &[Part], used: &HashSet<NoteKey>) -> HashMap<NoteKey, String> {
    let mut said = HashMap::new();
    for p in parts {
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
    said
}
/// Puts what the notes say instead of their marks. Each one is said only once, however many marks it
/// has: a small file could ask for more than there is memory.
fn as_words(y: &mut Elem, said: &mut HashMap<NoteKey, String>) {
    y.walk_mut(&mut |z| {
        if !z.elems().any(is_note) {
            return;
        }
        for h in &mut z.children {
            let Child::E(e) = h else { continue };
            if !is_note(e) {
                continue;
            }
            if let Some(s) = e.attr("id").and_then(|i| said.remove(&(e.is("endnoteReference"), i))) {
                let mut t = Elem::new(e.id, &format!("{}:t", e.prefix()));
                set_t(&mut t, &s);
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
fn boxes_as_words(y: &mut Elem, said: &mut HashMap<NoteKey, String>) {
    for x in y.elems_mut() {
        if x.is("txbxContent") {
            as_words(x, said);
        } else {
            boxes_as_words(x, said);
        }
    }
}
/// Other programs do not open a document with a note marked in a header, in another note or in a text
/// box, nor with a comment in a header, and up to 0.5.0 they could be put there. The comment goes to
/// the start of the text, and of a note that is nowhere else what it says stays. `true` if there
/// was any.
fn settle(main: &mut Tree, parts: &mut [Part], strict: bool) -> bool {
    let wrong: Vec<bool> = parts.iter().map(|p| out_of_place(&p.tree.root, strict)).collect();
    let bad = wrong.contains(&true);
    if !bad && !parts.iter().any(|p| p.tree.root.is("footnotes") || p.tree.root.is("endnotes")) {
        return false;
    }
    let (used, boxed) = notes_in_text(&main.root);
    if !bad && !boxed {
        return false;
    }
    let mut said = said(parts, &used);
    let (mut comments, mut known): (Vec<String>, HashSet<String>) = Default::default();
    for (p, _) in parts.iter_mut().zip(wrong).filter(|x| x.1) {
        let root = &mut p.tree.root;
        if strict || root.is("hdr") || root.is("ftr") {
            root.walk_mut(&mut |z| {
                z.children.retain(|h| {
                    let Child::E(e) = h else { return true };
                    if e.is("commentReference") {
                        comments.extend(e.attr("id").filter(|i| known.insert(i.clone())));
                    }
                    !is_comment(e)
                })
            });
        }
        as_words(root, &mut said);
        p.dirty = true;
    }
    if boxed {
        boxes_as_words(&mut main.root, &mut said);
    }
    if comments.is_empty() {
        return true;
    }
    main.root.walk(&mut |x| {
        if x.is("commentReference") {
            if let Some(i) = x.attr("id") {
                known.remove(&i);
            }
        }
    });
    let pre = main.root.prefix().to_string();
    let marks: Vec<Child> = comments.iter().filter(|c| known.contains(*c)).map(|id| Child::E(main.from_text(&format!("<{pre}:r><{pre}:commentReference {pre}:id=\"{}\"/></{pre}:r>", ooxml::tree::escape(id))))).collect();
    let first = main.root.child("body").and_then(|b| b.elems().find(|p| p.is("p")).or_else(|| b.elems().find_map(first_paragraph))).map(|p| p.id);
    if let Some(p) = first.filter(|_| !marks.is_empty()).and_then(|p| main.root.find_mut(p)) {
        let k = after_ppr(p);
        p.children.splice(k..k, marks);
    }
    true
}
/// The settings, if the package says that its notes can be anywhere.
fn anywhere(q: &mut Package) -> Option<(String, Vec<u8>)> {
    let part = q.primary().ok()?;
    let name = q.relationships(&part).values().find(|r| r.kind == "settings" && !r.external)?.target.clone();
    let b = q.part(&name).ok()?;
    b.windows(ANYWHERE.len()).any(|w| w == ANYWHERE.as_bytes()).then(|| (name, b.to_vec()))
}
/// A DOCX to be read by other programs, from one that may be only for this one, and whether notes or
/// comments had to be moved.
pub fn for_word(b: Vec<u8>) -> R<(Vec<u8>, bool)> {
    let b = std::sync::Arc::new(b);
    if let Some(q) = Package::from_shared(b.clone()).ok().and_then(|mut q| anywhere(&mut q).is_some().then_some(q)) {
        return settled(q);
    }
    Ok((std::sync::Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()), false))
}
/// Takes out what the fields of OpenDocument have and nobody sees. Whether there was something.
pub(super) fn leave_out_unseen(root: &mut Elem) -> bool {
    use ooxml::word_fields::{without_unseen, ODF_FIELD};
    let mut any = false;
    root.walk_mut(&mut |x| {
        if x.is("fldSimple") {
            if let Some(i) = x.attr("instr").filter(|i| i.contains(ODF_FIELD)).and_then(|i| without_unseen(&i)) {
                let name = format!("{}:instr", x.prefix());
                x.set_attr(name.trim_start_matches(':'), &i);
                any = true;
            }
        } else if x.is("instrText") {
            if let Some(i) = Some(x.text()).filter(|t| t.contains(ODF_FIELD)).and_then(|t| without_unseen(&t)) {
                x.children = vec![Child::T(ooxml::tree::escape(&i).into())];
                any = true;
            }
        }
    });
    any
}
/// The note that an ODT can have in a tracked change, that is not seen here nor in Word.
const CHANGE_NOTE: &str = "ro:note";
/// Takes them out. Whether there was one.
fn leave_out_notes(root: &mut Elem) -> bool {
    let mut any = false;
    root.walk_mut(&mut |x| {
        if x.plain_attr(CHANGE_NOTE).is_some() {
            x.remove_attr(CHANGE_NOTE);
            any = true;
        }
    });
    any
}
fn settled(mut q: Package) -> R<(Vec<u8>, bool)> {
    let part = q.primary().map_err(err)?;
    let mut main = Tree::read(&q.part(&part).map_err(err)?).map_err(err)?;
    let mut names: Vec<String> = q.relationships(&part).into_values().filter(|r| !r.external && matches!(r.kind.as_str(), "footnotes" | "endnotes" | "header" | "footer")).map(|r| r.target.clone()).collect();
    names.light_sort();
    names.dedup();
    let mut parts = vec![];
    for name in names {
        // One that cannot be read stays as it is.
        let Some(tree) = q.part(&name).ok().and_then(|b| Tree::read(&b).ok()) else { continue };
        parts.push(Part { name, tree, dirty: false });
    }
    let moved = settle(&mut main, &mut parts, true);
    if moved {
        say_ours(&mut main.root);
        q.set(&part, main.write());
        for p in parts.iter_mut().filter(|p| p.dirty) {
            say_ours(&mut p.tree.root);
            q.set(&p.name, p.tree.write());
        }
    }
    let texts: Vec<String> = q.names().filter(|n| n.starts_with("word/") && n.ends_with(".xml")).map(String::from).collect();
    for n in texts {
        let has = |b: &[u8], what: &str| b.windows(what.len()).any(|w| w == what.as_bytes());
        let Some((b, notes)) = q.part(&n).ok().map(|b| (has(&b, CHANGE_NOTE), b)).filter(|(notes, b)| *notes || has(b, ooxml::word_fields::ODF_FIELD)).map(|(notes, b)| (b, notes)) else { continue };
        let mut t = Tree::read(&b).map_err(err)?;
        let fields = leave_out_unseen(&mut t.root);
        if notes && leave_out_notes(&mut t.root) || fields {
            q.set(&n, t.write());
        }
    }
    if let Some((name, b)) = anywhere(&mut q) {
        let mut t = Tree::read(&b).map_err(err)?;
        if let Some(c) = t.root.child_mut("compat") {
            c.children.retain(|h| !matches!(h, Child::E(x) if x.is("compatSetting") && x.attr("name").as_deref() == Some(ANYWHERE)));
        }
        q.set(&name, t.write());
    }
    Ok((q.write().map_err(err)?, moved))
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
        let (mut notes, mut numbered, mut noted) = (false, false, false);
        for y in v.iter_mut() {
            y.walk_mut(&mut |z| {
                z.remove("sectPr");
                notes |= is_note(z);
                noted |= z.plain_attr(CHANGE_NOTE).is_some();
                numbered |= matches!(z.local(), "docPr" | "sdtPr" | "signatureline");
            });
        }
        // Nothing would take it out of this one later.
        if noted && !self.is_held() {
            for y in v.iter_mut() {
                leave_out_notes(y);
            }
        }
        if self.in_body(at) {
            self.copy_comments(v)?;
        }
        self.own_anchors(v, self.in_body(at));
        if numbered {
            self.numbers_of_its_own(v);
        }
        if notes && !self.in_body(at) {
            let mut said = said(&self.others, &notes_in_text(&self.tree.root).0);
            v.iter_mut().for_each(|y| as_words(y, &mut said));
        } else if notes {
            self.copy_notes(v)?;
        }
        Ok(())
    }
    /// See [`settle`]. Not in a document that is only for this program: it may go back to a format
    /// where they can be there.
    pub(super) fn marks_to_their_place(&mut self) {
        if anywhere(&mut self.q).is_none() {
            self.moved_marks = settle(&mut self.tree, &mut self.others, false);
        }
    }
    /// Whether the document is only for this program.
    pub(super) fn is_held(&mut self) -> bool {
        anywhere(&mut self.q).is_some()
    }
    /// The document as a DOCX that other programs open.
    pub fn bytes(&mut self) -> R<Vec<u8>> {
        let b = self.held_bytes()?;
        self.for_others(b)
    }
    pub(super) fn for_others(&mut self, b: Vec<u8>) -> R<Vec<u8>> {
        let wrong = anywhere(&mut self.q).is_some() || self.others.iter().any(|p| marks_out_of_place(&p.tree.root)) || self.others.iter().any(|p| p.tree.root.is("footnotes") || p.tree.root.is("endnotes")) && notes_in_text(&self.tree.root).1;
        if wrong { Ok(settled(Package::from_bytes(b).map_err(err)?)?.0) } else { Ok(b) }
    }
    /// Drawings, content controls and lines to sign on: what was cut keeps its number, and a copy gets another.
    fn numbers_of_its_own(&mut self, v: &mut [Elem]) {
        #[cfg(test)]
        many::WALKS.set(many::WALKS.get() + 1);
        let (mut drawings, mut controls, mut lines): (HashSet<String>, HashSet<String>, HashSet<String>) = Default::default();
        for r in [&self.tree.root].into_iter().chain(self.others.iter().map(|p| &p.tree.root)) {
            r.walk(&mut |x| match x.local() {
                "docPr" => drawings.extend(x.attr("id")),
                "sdtPr" => controls.extend(x.child("id").and_then(|i| i.attr("val"))),
                "signatureline" => lines.extend(x.attr("id")),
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
                // A signature says which line it is for.
                "signatureline" if x.attr("id").is_some_and(|i| !lines.insert(i)) => {
                    x.set_attr("id", &ooxml::signature_line::SignatureLine::default().id);
                }
                _ => {}
            });
        }
    }
    /// The note of a copied mark is copied too, or changing one would change both.
    fn copy_notes(&mut self, v: &mut [Elem]) -> R<()> {
        let mut used = notes_in_text(&self.tree.root).0;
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
        // Where each one is, and the copies: both parts are gone over only once.
        let mut places: [Option<(usize, HashMap<String, usize>)>; 2] = [None, None];
        let (mut parts, mut made) = (vec![], vec![]);
        for (last, from, to) in copies {
            let (k, at) = match &mut places[last as usize] {
                Some(x) => x,
                x => {
                    let k = self.notes_part(last)?;
                    let mut at = HashMap::new();
                    for (i, h) in self.others[k].tree.root.children.iter().enumerate() {
                        if let Child::E(n) = h {
                            n.attr("id").into_iter().for_each(|id| { at.entry(id).or_insert(i); });
                        }
                    }
                    x.insert((k, at))
                }
            };
            let Some(Child::E(n)) = at.get(&from).and_then(|i| self.others[*k].tree.root.children.get(*i)) else { continue };
            let mut n = self.tree.copy(n);
            number(&mut n, to);
            n.walk_mut(&mut without_marks);
            parts.push(*k);
            made.push(n);
        }
        self.numbers_of_its_own(&mut made);
        for (k, n) in parts.into_iter().zip(made) {
            self.add_to_part(k, n);
        }
        Ok(())
    }
}
