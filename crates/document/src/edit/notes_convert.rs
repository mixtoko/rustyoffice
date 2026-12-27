//! Footnotes that become endnotes, and the other way round: one of them or all.
use super::*;
use super::links::R_NS;
use crate::compare::{rels_of, Rel};

const KINDS: [&str; 2] = ["footnote", "endnote"];

/// The elements that say what kind of note it is, and its styles, as those of the other kind.
fn turn(e: &mut Elem, to: &str, styles: &HashMap<String, String>) {
    e.walk_mut(&mut |x| {
        let name = match x.local() {
            "footnoteRef" | "endnoteRef" => format!("{to}Ref"),
            "footnoteReference" | "endnoteReference" => format!("{to}Reference"),
            "footnote" | "endnote" => to.to_string(),
            "pStyle" | "rStyle" => {
                if let Some(s) = x.attr("val").and_then(|v| styles.get(&v)) {
                    let k = x.attributes().into_iter().find(|a| a.0.ends_with("val")).map_or("w:val".into(), |a| a.0);
                    x.set_attr(&k, s);
                }
                return;
            }
            _ => return,
        };
        let pre = x.prefix();
        x.name = if pre.is_empty() { name } else { format!("{pre}:{name}") }.into();
    });
}

impl Editor {
    /// The note a place is about: the one it is in the text of, or the one of the mark beside it.
    /// Says also whether it is an endnote.
    pub fn note_here(&self, at: TextPos) -> Option<(usize, bool)> {
        let k = if self.in_body(at.p) {
            let mut begin = 0;
            self.paragraph(at.p)?.chunks.iter().find_map(|c| {
                let n = c.content.len() as u32;
                let here = begin <= at.i && at.i <= begin + n;
                begin += n;
                match c.content {
                    RunContent::Note(k) if here => Some(k),
                    _ => None,
                }
            })?
        } else {
            (*self.groups.get(&at.p)? as usize).checked_sub(1)?
        };
        Some((k, self.doc.notes.get(k)?.final_))
    }
    /// The styles of the notes of one kind, with those that the document has for the other.
    fn styles_of_the_other(&mut self, to_end: bool) -> HashMap<String, String> {
        let Some(n) = self.styles_node() else { return HashMap::new() };
        let named = |name: &str| {
            let is = |s: &&ooxml::xml::Node| s.child("name").and_then(|x| x.attr("val")).is_some_and(|v| v.eq_ignore_ascii_case(name));
            n.all_items("style").find(is).and_then(|s| s.attr("styleId")).map(String::from)
        };
        let (from, to) = (KINDS[!to_end as usize], KINDS[to_end as usize]);
        ["text", "reference"].iter().filter_map(|w| Some((named(&format!("{from} {w}"))?, named(&format!("{to} {w}"))?))).collect()
    }
    /// Turns the footnotes into endnotes, or the endnotes into footnotes: only the one of that place in
    /// `Document::notes`, or all. It goes once over the document and once over the notes.
    pub fn convert_notes(&mut self, sel: Selection, to_end: bool, only: Option<usize>) -> R<Converted> {
        let (from, to) = (KINDS[!to_end as usize], KINDS[to_end as usize]);
        let only = only.and_then(|k| self.doc.notes.get(k)).map(|n| n.id.clone());
        let mut marks = vec![];
        marks_in(&self.tree.root, &format!("{from}Reference"), &mut marks);
        marks.retain_mut(|m| {
            m.notes.retain(|i| only.as_ref().is_none_or(|o| o == i));
            !m.notes.is_empty()
        });
        if marks.is_empty() {
            return Err(if to_end { "no hay notas al pie" } else { "no hay notas al final" }.into());
        }
        let (a, b) = (self.notes_part(!to_end)?, self.notes_part(to_end)?);
        let (part, other) = (self.others[a].name.clone(), self.others[b].name.clone());
        let rels = rels_of(&mut self.q, &part);
        let styles = self.styles_of_the_other(to_end);
        let clash = clashing(&self.others[a].tree.root, &self.others[b].tree.root);
        let mut next = self.others[b].tree.root.elems().filter_map(|x| x.attr("id")?.parse::<i64>().ok()).max().unwrap_or(0).max(0);
        // Where each note is, among those of its part.
        let mut places: HashMap<String, usize> = HashMap::new();
        for (i, x) in self.others[a].tree.root.children.iter().enumerate() {
            looked(1);
            if let Child::E(x) = x {
                if let Some(id) = x.attr("id").filter(|_| x.is(from)) {
                    places.entry(id).or_insert(i);
                }
            }
        }
        // What each note becomes. A note may have several marks: they go on being of the same one.
        let mut made: Vec<Elem> = vec![];
        let mut gone: Vec<usize> = vec![];
        let mut numbers: HashMap<String, String> = HashMap::new();
        let mut left: HashSet<&str> = HashSet::new();
        let mut used: Vec<String> = vec![];
        for id in marks.iter().flat_map(|m| &m.notes) {
            if numbers.contains_key(id) || left.contains(id.as_str()) {
                continue;
            }
            // A mark of nothing goes on being so.
            let Some(&i) = places.get(id) else { continue };
            let Some(Child::E(n)) = self.others[a].tree.root.children.get(i) else { continue };
            let names = super::mend::relationships_in(n);
            // What it asks for is not in the file: in the other part that name may be of something else.
            if names.iter().any(|r| !rels.contains_key(r)) || (!clash.is_empty() && prefixes_in(n).iter().any(|p| clash.contains(p))) {
                left.insert(id);
                continue;
            }
            used.extend(names);
            next += 1;
            numbers.insert(id.clone(), next.to_string());
            let mut n = n.clone();
            turn(&mut n, to, &styles);
            set_id(&mut n, &next.to_string());
            made.push(n);
            gone.push(i);
        }
        let left = left.len();
        if made.is_empty() {
            return Err("esas notas tienen algo que no se puede llevar".into());
        }
        let ids = self.carry_links(&other, &rels, used)?;
        if !ids.is_empty() {
            let r = |x: &mut Elem| {
                if x.has_attrs_of("r") {
                    for (k, v) in x.attributes().into_iter().filter(|a| a.0.starts_with("r:")) {
                        if let Some(new) = ids.get(&v) {
                            x.set_attr(&k, new);
                        }
                    }
                }
            };
            made.iter_mut().for_each(|n| n.walk_mut(&mut |x| r(x)));
        }
        for (k, v) in names_missing(&self.others[a].tree.root, &self.others[b].tree.root) {
            self.others[b].tree.root.set_attr(&k, &v);
        }
        self.q.refresh();
        let n = made.len();
        let sel = self.step(sel, false, |e| {
            // Those of the part at once: one by one, each would move all the ones after it.
            gone.sort_unstable();
            let (first, last) = (gone[0], gone[gone.len() - 1]);
            let r = &e.others[a].tree.root;
            let out: HashSet<usize> = gone.into_iter().collect();
            let kept = (first..=last).filter(|i| !out.contains(i)).filter_map(|i| r.children.get(i).cloned()).collect();
            e.subst(r.id, first, last - first + 1, kept);
            let r = &e.others[b].tree.root;
            e.subst(r.id, r.children.len(), 0, made.into_iter().map(Child::E).collect());
            // A run that has another inside comes before it, and is changed first.
            for m in marks {
                let up = e.path(m.parent).and_then(|p| e.tree.root.at_path(&p));
                let Some(Child::E(mut x)) = up.and_then(|p| p.children.get(m.at).cloned()) else { continue };
                if mark_with(&mut x, to, &numbers, &styles) {
                    e.subst(m.parent, m.at, 1, vec![Child::E(x)]);
                }
            }
            e.pending.all = true;
            e.reread()?;
            Ok(sel)
        })?;
        Ok(Converted { sel, done: n, left })
    }
    /// The relationships of the notes that go, in the part where they go: the new name of each one.
    fn carry_links(&mut self, part: &str, rels: &HashMap<String, Rel>, used: Vec<String>) -> R<HashMap<String, String>> {
        let mut seen = HashSet::new();
        let used: Vec<(String, &Rel)> = used.into_iter().filter(|r| seen.insert(r.clone())).filter_map(|r| rels.get(&r).map(|x| (r, x))).collect();
        if used.is_empty() {
            return Ok(HashMap::new());
        }
        let file = ooxml::parts::rels_path(part);
        if !self.q.exists(&file) {
            self.q.set(&file, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        ooxml::parts::edit(&mut self.q, &file, |t| {
            let taken = ooxml::parts::used_ids(&t.root);
            let mut free = (1..).map(|i| format!("rId{i}")).filter(|i| !taken.contains(i));
            let pre = t.root.prefix().to_string();
            let tag = if pre.is_empty() { "Relationship".to_string() } else { format!("{pre}:Relationship") };
            let mut ids = HashMap::new();
            for (old, r) in used {
                let id = free.next().unwrap_or_default();
                let mut e = t.new(&tag);
                e.set_attr("Id", &id);
                e.set_attr("Type", &r.kind);
                e.set_attr("Target", &if r.external { r.target.to_string() } else { format!("/{}", r.target.trim_start_matches('/')) });
                if r.external {
                    e.set_attr("TargetMode", "External");
                }
                t.root.children.push(Child::E(e));
                ids.insert(old, id);
            }
            Ok(ids)
        })
        .map_err(err)
    }
}
/// What came out of [`Editor::convert_notes`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Converted {
    pub sel: Selection,
    pub done: usize,
    /// Those that had to stay as they were.
    pub left: usize,
}
/// A run with marks of notes (or a mark alone), by its place, and the notes they are of.
struct Mark {
    parent: u32,
    at: usize,
    notes: Vec<String>,
}
fn marks_in(e: &Elem, reference: &str, v: &mut Vec<Mark>) {
    let id = |x: &Elem| if x.is(reference) { x.attr("id") } else { None };
    for (at, x) in e.children.iter().enumerate() {
        looked(1);
        let Child::E(x) = x else { continue };
        let notes: Vec<String> = if x.is("r") { x.elems().filter_map(id).collect() } else if e.is("r") { vec![] } else { id(x).into_iter().collect() };
        if !notes.is_empty() {
            v.push(Mark { parent: e.id, at, notes });
        }
        marks_in(x, reference, v);
    }
}
/// Puts to the marks of a run the numbers of their notes. If one of them stays, the run keeps its style.
fn mark_with(x: &mut Elem, to: &str, numbers: &HashMap<String, String>, styles: &HashMap<String, String>) -> bool {
    let from = format!("{}Reference", KINDS[(to == KINDS[0]) as usize]);
    let mut done = false;
    let mut whole = true;
    let mut one = |m: &mut Elem| {
        if !m.is(&from) {
            return;
        }
        match m.attr("id").and_then(|i| numbers.get(&i)) {
            Some(n) => {
                turn(m, to, styles);
                set_id(m, n);
                done = true;
            }
            None => whole = false,
        }
    };
    if x.is("r") {
        x.children.iter_mut().for_each(|c| if let Child::E(m) = c { one(m) });
    } else {
        one(x);
    }
    if done && whole {
        if let Some(Child::E(pr)) = x.children.iter_mut().find(|c| matches!(c, Child::E(p) if p.is("rPr"))) {
            turn(pr, to, styles);
        }
    }
    done
}
fn names_of(root: &Elem) -> impl Iterator<Item = (String, String)> {
    root.attributes().into_iter().filter(|a| a.0.starts_with("xmlns:"))
}
/// Prefixes that are of something else in the other part.
fn clashing(a: &Elem, b: &Elem) -> HashSet<String> {
    // The names of the relationships are looked for with their usual prefix.
    let odd = |k: &str, v: &str| v == R_NS && k != "xmlns:r";
    let mut c: HashSet<String> = names_of(a).filter(|(k, v)| odd(k, v) || b.plain_attr(k).is_some_and(|x| x != *v)).map(|(k, _)| k["xmlns:".len()..].to_string()).collect();
    if a.plain_attr("xmlns") != b.plain_attr("xmlns") {
        c.insert(String::new());
    }
    c
}
fn prefixes_in(n: &Elem) -> HashSet<String> {
    let mut v = HashSet::new();
    n.walk(&mut |x| {
        v.insert(x.prefix().to_string());
        v.extend(x.attributes().into_iter().filter_map(|(k, _)| k.split_once(':').map(|x| x.0.to_string())));
    });
    v
}
/// What the root of the second part needs to have the notes of the first: their prefixes, and which of
/// them may be not understood.
fn names_missing(a: &Elem, b: &Elem) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = names_of(a).filter(|(k, _)| b.plain_attr(k).is_none()).collect();
    let list = |e: &Elem| e.attributes().into_iter().find(|x| x.0.ends_with(":Ignorable"));
    if let Some((k, new)) = list(a) {
        let (name, had) = list(b).unwrap_or((k, String::new()));
        let mut all: Vec<&str> = had.split_whitespace().collect();
        let n = all.len();
        for p in new.split_whitespace() {
            if !all.contains(&p) {
                all.push(p);
            }
        }
        if all.len() > n {
            v.push((name, all.join(" ")));
        }
    }
    v
}
fn set_id(x: &mut Elem, id: &str) {
    if let Some((k, _)) = x.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) {
        x.set_attr(&k, id);
    }
}
#[cfg(test)]
thread_local! {
    /// How many elements were looked at in search of notes and marks.
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
fn looked(_n: usize) {
    #[cfg(test)]
    LOOKED.set(LOOKED.get() + _n);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three footnotes, the second with a link, and an endnote.
    fn noted() -> Editor {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "uno dos tres cuatro", &[]).unwrap();
        let p = e.start().p;
        for (i, t, end) in [(19, "fin", true), (12, "c", false), (7, "b", false), (3, "a", false)] {
            let s = e.insert_note((TextPos { p, i }, TextPos { p, i }), end).unwrap();
            let s = e.write(s, t, &[]).unwrap();
            if t == "b" {
                let from = TextPos { i: s.1.i - 1, ..s.1 };
                e.set_link((from, s.1), "https://example.org/", "b").unwrap();
            }
        }
        e
    }
    fn said(e: &Editor) -> Vec<(bool, String)> {
        let mut v = vec![];
        for c in &e.paragraph(e.start().p).unwrap().chunks {
            let RunContent::Note(k) = c.content else { continue };
            let n = &e.doc.notes[k];
            let mut t = String::new();
            // After its number.
            paragraphs(&n.blocks, &mut |p| t += p.text().trim());
            v.push((n.final_, t.split_whitespace().last().unwrap_or("").to_string()));
        }
        v
    }
    fn want(v: [(bool, &str); 4]) -> Vec<(bool, String)> {
        v.map(|x| (x.0, x.1.to_string())).to_vec()
    }

    #[test]
    fn all_of_them_and_back() {
        let mut e = noted();
        let first = want([(false, "a"), (false, "b"), (false, "c"), (true, "fin")]);
        assert_eq!(said(&e), first);
        let s = (e.start(), e.start());
        assert_eq!(e.convert_notes(s, true, None).unwrap().done, 3);
        let ends = want([(true, "a"), (true, "b"), (true, "c"), (true, "fin")]);
        assert_eq!(said(&e), ends);
        assert!(e.convert_notes(s, true, None).is_err());
        // One step.
        e.undo(false).unwrap();
        assert_eq!(said(&e), first);
        e.undo(true).unwrap();
        assert_eq!(said(&e), ends);
        // Saved and read again, with its link.
        let b = e.bytes().unwrap();
        let mut e = Editor::new(b).unwrap();
        assert_eq!(said(&e), ends);
        let mut links = vec![];
        for n in &e.doc.notes {
            paragraphs(&n.blocks, &mut |p| links.extend(p.chunks.iter().filter_map(|c| c.prop.link.clone())));
        }
        assert_eq!(links.len(), 1);
        assert_eq!(&*links[0], "https://example.org/");
        let s = (e.start(), e.start());
        assert_eq!(e.convert_notes(s, false, None).unwrap().done, 4);
        assert_eq!(said(&e), want([(false, "a"), (false, "b"), (false, "c"), (false, "fin")]));
    }
    #[test]
    fn only_the_one_here() {
        let mut e = noted();
        let p = e.start().p;
        assert_eq!(e.note_here(TextPos { p, i: 1 }), None);
        let (k, end) = e.note_here(TextPos { p, i: 8 }).unwrap();
        assert!(!end);
        // From its text it is the same one.
        let inside = e.note_text(TextPos { p, i: 8 }, true).unwrap();
        assert_eq!(e.note_here(inside), Some((k, false)));
        // The cursor may stay in the text of the note.
        let c = e.convert_notes((inside, inside), true, Some(k)).unwrap();
        assert_eq!((c.done, c.left, e.exists(c.sel.1)), (1, 0, true));
        assert_eq!(said(&e), want([(false, "a"), (true, "b"), (false, "c"), (true, "fin")]));
    }
    /// A long document with `n` footnotes, one in each third paragraph.
    fn long(n: usize) -> Editor {
        let mut e = noted();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let get = |q: &mut Package, p: &str| String::from_utf8(q.part(p).unwrap()).unwrap();
        let (mut body, mut notes) = (get(&mut q, "word/document.xml"), get(&mut q, "word/footnotes.xml"));
        let (mut b, mut t) = (String::new(), String::new());
        for k in 100..100 + n {
            b += &format!("<w:p><w:r><w:t>Un párrafo con su nota</w:t></w:r><w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:footnoteReference w:id=\"{k}\"/></w:r></w:p>");
            b += "<w:p><w:r><w:t>Otro, sin ella.</w:t></w:r></w:p><w:p><w:r><w:t>Y otro más.</w:t></w:r></w:p>";
            t += &format!("<w:footnote w:id=\"{k}\"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space=\"preserve\"> Nota {k}</w:t></w:r></w:p></w:footnote>");
        }
        body.insert_str(body.find("<w:sectPr").unwrap_or_else(|| body.find("</w:body>").unwrap()), &b);
        notes.insert_str(notes.find("</w:footnotes>").unwrap(), &t);
        q.set("word/document.xml", body.into_bytes());
        q.set("word/footnotes.xml", notes.into_bytes());
        Editor::new(q.write().unwrap()).unwrap()
    }
    #[test]
    fn work_grows_as_the_notes() {
        let work = |n: usize| {
            let mut e = long(n);
            let s = (e.start(), e.start());
            let before = LOOKED.get();
            assert_eq!(e.convert_notes(s, true, None).unwrap().done, n + 3);
            let looked = LOOKED.get() - before;
            // One change for each part, and one for each mark.
            assert_eq!(e.done.last().unwrap().changes.len(), n + 3 + 2);
            assert_eq!(said(&e), want([(true, "a"), (true, "b"), (true, "c"), (true, "fin")]));
            looked
        };
        let (a, b) = (work(100), work(400));
        assert!(b < a * 9 / 2, "{a} {b}");
    }
    /// The marks of the document and what they lead to: their kind, and whether there is a note.
    fn marks(b: &[u8]) -> Vec<(bool, bool)> {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let mut ids = |p: &str| -> HashSet<String> { q.part(p).map(|b| Tree::read(&b).unwrap().root.elems().filter_map(|x| x.attr("id")).collect()).unwrap_or_default() };
        let notes = [ids("word/footnotes.xml"), ids("word/endnotes.xml")];
        let mut v = vec![];
        Tree::read(&q.part("word/document.xml").unwrap()).unwrap().root.walk(&mut |x| {
            let end = x.is("endnoteReference");
            if end || x.is("footnoteReference") {
                v.push((end, notes[end as usize].contains(&x.attr("id").unwrap())));
            }
        });
        v
    }
    fn changed(e: &mut Editor, part: &str, f: impl Fn(String) -> String) -> Editor {
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let t = String::from_utf8(q.part(part).unwrap()).unwrap();
        let new = f(t.clone());
        assert_ne!(t, new);
        q.set(part, new.into_bytes());
        Editor::new(q.write().unwrap()).unwrap()
    }
    #[test]
    fn a_link_of_any_kind_goes_too() {
        // A picture that is outside, with the prefixes that only its part has.
        let mut e = changed(&mut noted(), "word/_rels/footnotes.xml.rels", |t| t.replace("relationships/hyperlink", "relationships/image"));
        let mut e = changed(&mut e, "word/footnotes.xml", |t| t.replacen("<w:footnotes ", "<w:footnotes xmlns:zz=\"urn:zz\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"zz\" ", 1).replacen("<w:r>", "<w:r zz:a=\"1\">", 3));
        let s = (e.start(), e.start());
        let c = e.convert_notes(s, true, None).unwrap();
        assert_eq!((c.done, c.left), (3, 0));
        let b = e.bytes().unwrap();
        assert_eq!(marks(&b), [(true, true); 4]);
        let mut q = Package::from_bytes(b).unwrap();
        let rels = rels_of(&mut q, "word/endnotes.xml");
        assert!(rels.values().any(|r| r.external && r.kind.ends_with("/image") && r.target == "https://example.org/"));
        let t = String::from_utf8(q.part("word/endnotes.xml").unwrap()).unwrap();
        assert!(t.contains("xmlns:zz=\"urn:zz\"") && t.contains("Ignorable=\"zz\""));
    }
    #[test]
    fn what_cannot_go_stays_with_its_mark() {
        // Two marks in the same run, one of the note with the link.
        let mut e = changed(&mut noted(), "word/document.xml", |t| {
            let at = |t: &str, k: usize| t.match_indices("<w:footnoteReference ").nth(k).map(|x| x.0).unwrap();
            let (i, j) = (at(&t, 1), at(&t, 0));
            let mark = t[i..].split_inclusive("/>").next().unwrap().to_string();
            format!("{}{mark}{}", &t[..j], &t[j..].replacen(&mark, "", 1))
        });
        // The link asks for something that is not there.
        let mut e = changed(&mut e, "word/_rels/footnotes.xml.rels", |t| t.replace("rId", "gone"));
        let s = (e.start(), e.start());
        let c = e.convert_notes(s, true, None).unwrap();
        assert_eq!((c.done, c.left), (2, 1));
        // Alone, it says so, and nothing changes.
        let steps = e.done.len();
        assert!(e.convert_notes(s, true, None).is_err());
        assert_eq!(e.done.len(), steps);
        let b = e.bytes().unwrap();
        assert_eq!(marks(&b), [(false, true), (true, true), (true, true), (true, true)]);
        e.undo(false).unwrap();
        assert_eq!(marks(&e.bytes().unwrap()), [(false, true), (false, true), (false, true), (true, true)]);
    }
    #[test]
    #[ignore = "measures"]
    fn cost_of_all() {
        for n in [1000, 5000, 20000] {
            let mut e = long(n);
            let s = (e.start(), e.start());
            let t = std::time::Instant::now();
            assert_eq!(e.convert_notes(s, true, None).unwrap().done, n + 3);
            let a = t.elapsed();
            let t = std::time::Instant::now();
            e.undo(false).unwrap();
            let b = t.elapsed();
            let t = std::time::Instant::now();
            e.write(s, "x", &[]).unwrap();
            let c = t.elapsed();
            let t = std::time::Instant::now();
            e.write(s, "y", &[]).unwrap();
            eprintln!("{n}: all {a:?}, undo {b:?}, a letter {c:?}, another {:?}", t.elapsed());
        }
    }
}
