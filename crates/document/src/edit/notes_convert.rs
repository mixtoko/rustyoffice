//! Footnotes that become endnotes, and the other way round: one of them or all.
use super::*;
use crate::compare::{rels_of, Rel};

const KINDS: [&str; 2] = ["footnote", "endnote"];

fn is_link(r: &Rel) -> bool {
    r.kind.ends_with("/hyperlink")
}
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
    /// `Document::notes`, or all. Returns how many.
    pub fn convert_notes(&mut self, sel: Selection, to_end: bool, only: Option<usize>) -> R<(Selection, usize)> {
        let (from, to) = (KINDS[!to_end as usize], KINDS[to_end as usize]);
        let only = only.and_then(|k| self.doc.notes.get(k)).map(|n| n.id.clone());
        let reference = format!("{from}Reference");
        let mut marks: Vec<(u32, String)> = vec![];
        self.tree.root.walk(&mut |x| {
            if x.is(&reference) {
                marks.extend(x.attr("id").filter(|i| only.as_ref().is_none_or(|o| o == i)).map(|i| (x.id, i)));
            }
        });
        if marks.is_empty() {
            return Err(if to_end { "no hay notas al pie" } else { "no hay notas al final" }.into());
        }
        let (a, b) = (self.notes_part(!to_end)?, self.notes_part(to_end)?);
        let (part, other) = (self.others[a].name.clone(), self.others[b].name.clone());
        let rels = rels_of(&mut self.q, &part);
        let styles = self.styles_of_the_other(to_end);
        let mut next = self.others[b].tree.root.elems().filter_map(|x| x.attr("id")?.parse::<i64>().ok()).max().unwrap_or(0).max(0);
        // What each note becomes. A note may have several marks: they go on being of the same one.
        let mut made: Vec<(u32, Elem)> = vec![];
        let mut numbers: HashMap<String, String> = HashMap::new();
        let mut ids: HashMap<String, String> = HashMap::new();
        for (_, id) in &marks {
            if numbers.contains_key(id) {
                continue;
            }
            let Some(n) = self.others[a].tree.root.elems().find(|x| x.is(from) && x.attr("id").as_deref() == Some(id)).cloned() else { continue };
            let used = super::mend::relationships_in(&n);
            // A linked file of another kind stays in the part that names it, and its note with it.
            if used.iter().any(|r| rels.get(r).is_some_and(|r| r.external && !is_link(r))) {
                continue;
            }
            for r in used {
                if ids.contains_key(&r) {
                    continue;
                }
                let Some(x) = rels.get(&r) else { continue };
                let new = if x.external { self.relationship(&other, &x.target)? } else { ooxml::parts::add_relationship(&mut self.q, &other, &x.target, &x.kind).map_err(err)? };
                ids.insert(r, new);
            }
            next += 1;
            numbers.insert(id.clone(), next.to_string());
            let was = n.id;
            let mut n = n;
            turn(&mut n, to, &styles);
            set_id(&mut n, &next.to_string());
            n.walk_mut(&mut |x| {
                if x.has_attrs_of("r") {
                    for (k, v) in x.attributes().into_iter().filter(|a| a.0.starts_with("r:")) {
                        if let Some(new) = ids.get(&v) {
                            x.set_attr(&k, new);
                        }
                    }
                }
            });
            made.push((was, n));
        }
        if made.is_empty() {
            return Err("esas notas tienen algo que no se puede llevar".into());
        }
        self.q.refresh();
        let n = made.len();
        let s = self.step(sel, false, |e| {
            for (was, new) in made {
                e.change_elem(was, None);
                e.add_to_part(b, new);
            }
            for (mark, id) in marks {
                let Some(new) = numbers.get(&id) else { continue };
                // With its run, that may have the style of the marks.
                let Some(path) = e.tree.root.path(mark) else { continue };
                let run = path.split_last().and_then(|p| e.tree.root.at_path(p.1)).filter(|r| r.is("r")).or_else(|| e.tree.root.at_path(&path));
                let Some(mut x) = run.cloned() else { continue };
                turn(&mut x, to, &styles);
                if let Some(m) = x.find_mut(mark) {
                    set_id(m, new);
                }
                e.change_elem(x.id, Some(x));
            }
            e.pending.all = true;
            e.reread()?;
            Ok(sel)
        })?;
        Ok((s, n))
    }
}
fn set_id(x: &mut Elem, id: &str) {
    if let Some((k, _)) = x.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) {
        x.set_attr(&k, id);
    }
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
        assert_eq!(e.convert_notes(s, true, None).unwrap().1, 3);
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
        assert_eq!(e.convert_notes(s, false, None).unwrap().1, 4);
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
        let (s, n) = e.convert_notes((inside, inside), true, Some(k)).unwrap();
        assert_eq!((n, e.exists(s.1)), (1, true));
        assert_eq!(said(&e), want([(false, "a"), (true, "b"), (false, "c"), (true, "fin")]));
    }
}
