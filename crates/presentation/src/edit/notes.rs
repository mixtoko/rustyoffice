//! Speaker notes: typing and format on top of the original notes part, so that what is not
//! understood stays as it was.
use super::*;
use crate::notes::{difference, theme_of, Notes};

/// Longest notes that can be written, in letters, unless they were longer.
const MAX_LETTERS: usize = 100_000;
/// Stands for the notes among the bodies being typed in: no element has it.
const TYPED: u32 = Match::NOTES;

/// The text body of the notes placeholder; made if there is none.
fn body_id(a: &mut Tree) -> Option<u32> {
    let lang = crate::text_language();
    let place = |a: &Tree| tree_of(&a.root).and_then(|t| t.elems().find(|s| placeholder_of(s).is_some_and(|m| m.0 == "body")).map(|s| (s.id, s.child("txBody").map(|b| b.id))));
    let pa = prefix(&mut a.root, A, "a");
    let pp = a.root.prefix().to_string();
    let empty = format!("<{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle/><{pa}:p><{pa}:endParaRPr lang=\"{lang}\"/></{pa}:p></{pp}:txBody>");
    match place(a) {
        Some((_, Some(b))) => return Some(b),
        Some((shape, None)) => {
            let n = a.from_text(&empty);
            insert(a.root.find_mut(shape)?, n, SP_ORDER);
        }
        None => {
            let next = next_cnv(&a.root);
            let called = ooxml::word("Notas");
            let s = a.from_text(&format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{next}\" name=\"{called}\"/><{pp}:cNvSpPr/><{pp}:nvPr><{pp}:ph type=\"body\" idx=\"1\"/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr/>{empty}</{pp}:sp>"));
            tree_mut(&mut a.root)?.children.push(Child::E(s));
        }
    }
    place(a)?.1
}
/// The text of a body as one string, and the position of a byte of it.
fn whole(tx: &Elem) -> String {
    text_edit::text_between(tx, BodyPos::default(), BodyPos { p: usize::MAX - 1, i: usize::MAX })
}
fn position(tx: &Elem, at: usize) -> BodyPos {
    position_from(&starts(tx), at)
}
/// Where each paragraph starts in that string, and where the last one ends.
fn starts(tx: &Elem) -> Vec<usize> {
    let mut at = 0;
    let mut v = vec![0];
    for n in text_edit::lengths(tx) {
        at += n + 1;
        v.push(at);
    }
    v
}
fn position_from(starts: &[usize], at: usize) -> BodyPos {
    let last = starts.len().saturating_sub(2);
    let p = starts.partition_point(|s| *s <= at).saturating_sub(1).min(last);
    let len = starts.get(p + 1).map_or(0, |n| n - 1 - starts[p]);
    BodyPos { p, i: (at - starts[p]).min(len) }
}
fn fresh() -> Tree {
    let (picture, notes) = (ooxml::word("Imagen de la diapositiva"), ooxml::word("Notas"));
    let ps = &format!("<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"{picture} 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"{notes} 2\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody></p:sp>");
    let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:notes {NS}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>", template::tree("", ps));
    Tree::read(crate::in_text_language(x).as_bytes()).expect("own notes")
}

impl Editor {
    /// The notes of a slide with their format.
    pub fn rich_notes(&mut self, i: usize) -> Notes {
        if i >= MASTER {
            return Notes::from("");
        }
        let part = self.notes_part(i);
        let edited = self.state.slides.get(i).and_then(|d| d.notes.clone());
        let read = if edited.is_some() { crate::notes::read_whole } else { crate::notes::read };
        let node = match edited {
            Some(t) => t.root.to_node(),
            None => {
                let Some(p) = &part else { return Notes::from("") };
                self.q.refresh();
                match self.q.xml(p) {
                    Ok(x) => x,
                    Err(_) => return Notes::from(""),
                }
            }
        };
        let q = &mut self.q;
        read(&node, &mut || part.as_deref().map(|p| theme_of(q, p)).unwrap_or_default())
    }
    pub fn notes(&mut self, i: usize) -> String {
        self.rich_notes(i).text
    }
    /// Only their text, kept while they are not changed: looking for something asks for all of them
    /// at every letter.
    pub(super) fn notes_text(&mut self, i: usize) -> Arc<str> {
        let part = match self.state.slides.get(i) {
            Some(d) if d.notes.is_none() => self.notes_part(i),
            Some(_) => return self.notes(i).into(),
            None => None,
        };
        let Some(part) = part else { return "".into() };
        if let Some(t) = self.note_texts.get(&part) {
            return t.clone();
        }
        let t: Arc<str> = self.notes(i).into();
        self.note_texts.insert(part, t.clone());
        t
    }
    /// Another text (unless `keep`), another look or both for what was found in the notes of a
    /// slide, given from the last to the first. All at once: there may be thousands.
    pub(super) fn replace_in_notes(&mut self, v: &[(&Match, String)], keep: bool, format: &[TextFormat]) -> R<()> {
        let Some(i) = v.first().map(|x| x.0.slide) else { return Ok(()) };
        let text = self.notes_text(i);
        let lines: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(k, _)| k + 1)).collect();
        let place = |x: &Match| {
            let line = *lines.get(x.from.p)?;
            let r = line + x.from.i..line + x.until.i;
            text.get(r.clone()).map(|_| r)
        };
        let places: Vec<_> = v.iter().map(|(x, _)| place(x)).collect::<Option<_>>().ok_or("las notas han cambiado")?;
        self.in_notes(i, false, |a, tx, pre| {
            let starts = starts(tx);
            for (r, (_, by)) in places.iter().zip(v) {
                let (from, mut until) = (position_from(&starts, r.start), position_from(&starts, r.end));
                if !keep {
                    until = text_edit::replace(a, tx, from, until, by, &[], pre);
                }
                if from != until {
                    format.iter().for_each(|f| text_edit::format_value(a, tx, from, until, f, pre));
                }
            }
        })
    }
    /// The notes part of a slide as it is now, or a new one.
    pub(super) fn notes_tree(&mut self, i: usize) -> R<Arc<Tree>> {
        if let Some(t) = self.state.slides.get(i).ok_or("no existe esa diapositiva")?.notes.clone() {
            return Ok(t);
        }
        match self.notes_part(i).filter(|p| self.q.exists(p)) {
            Some(p) => Ok(Arc::new(Tree::read(&self.q.part(&p).map_err(err)?).map_err(err)?)),
            None => Ok(Arc::new(fresh())),
        }
    }
    /// A copy for another slide, with the relationships it uses and the folder they start from.
    /// `None` if there is nothing in them.
    pub(super) fn notes_copy(&mut self, i: usize) -> Option<(Arc<Tree>, (Tree, String))> {
        let part = self.notes_part(i);
        if part.is_none() && self.d(i)?.notes.is_none() {
            return None;
        }
        let t = self.notes_tree(i).ok()?;
        let drawn = tree_of(&t.root).is_some_and(|s| s.elems().any(|e| !e.is("nvGrpSpPr") && !e.is("grpSpPr") && !e.is("extLst") && placeholder_of(e).is_none()));
        if !drawn && self.notes(i).trim().is_empty() {
            return None;
        }
        let (mut rels, dir) = match &part {
            Some(p) => (self.q.part(&rels_path(p)).ok().and_then(|b| Tree::read(&b).ok()).unwrap_or_else(empty_rels), dir_of(p).to_string()),
            None => (self.d(i)?.notes_rels.as_deref().cloned().unwrap_or_else(empty_rels), NOTES_DIR.to_string()),
        };
        // The slide and the notes master are those of the copy, unless something leads there.
        let mut used = HashSet::new();
        t.root.walk(&mut |e| used.extend(e.list().into_iter().filter(|a| a.0.contains(':')).map(|a| a.1.to_string())));
        rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_none_or(|i| !used.contains(&*i))));
        Some((t, (rels, dir)))
    }
    fn in_notes(&mut self, i: usize, typed: bool, op: impl FnOnce(&mut Tree, &mut Elem, &str)) -> R<()> {
        let mut t = self.notes_tree(i)?;
        let a = Arc::make_mut(&mut t);
        let b = body_id(a).ok_or("las notas están dañadas")?;
        with_body(a, b, op).ok_or("las notas están dañadas")?;
        self.make(typed.then_some((i, TYPED)), |e| {
            Arc::make_mut(&mut e.state.slides[i]).notes = Some(t);
            Ok(())
        })
    }
    /// Writes the notes of a slide; what does not change keeps its format.
    pub fn set_notes(&mut self, i: usize, text: &str) -> R<()> {
        self.write_notes(i, text, false)
    }
    /// What was just done to the notes goes on with the next letters.
    pub fn notes_go_on(&mut self, i: usize) {
        let key = self.d(i).map(|d| (d.sid as u64, TYPED));
        if let Some(u) = self.done.last_mut() {
            u.opened = key;
        }
    }
    /// The same while typing: undone at once with what was typed before.
    pub fn type_notes(&mut self, i: usize, text: &str) -> R<()> {
        self.write_notes(i, text, true)
    }
    fn write_notes(&mut self, i: usize, text: &str, typed: bool) -> R<()> {
        let now = self.notes(i);
        // Those of a file may be longer: what they have is not cut.
        let most = MAX_LETTERS.max(now.chars().count());
        let text = text.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).take(most).collect::<String>();
        if now == text {
            return Ok(());
        }
        self.in_notes(i, typed, |a, tx, pre| {
            let now = whole(tx);
            let (old, new) = difference(&now, &text);
            let (from, until) = (position(tx, old.start), position(tx, old.end));
            let at = if from != until { text_edit::delete(a, tx, from, until, pre) } else { from };
            text_edit::write(a, tx, at, &text[new], &[], pre);
        })
    }
    /// Format of some letters of the notes, given by their bytes.
    pub fn format_notes(&mut self, i: usize, range: std::ops::Range<usize>, f: &TextFormat) -> R<()> {
        self.in_notes(i, false, |a, tx, pre| {
            let (from, until) = (position(tx, range.start), position(tx, range.end));
            text_edit::format_value(a, tx, from, until, f, pre)
        })
    }
    /// List or level of the paragraphs that some letters are in.
    pub fn format_note_lines(&mut self, i: usize, range: std::ops::Range<usize>, f: ParaFormat) -> R<()> {
        self.in_notes(i, false, |a, tx, pre| {
            let (from, until) = (position(tx, range.start).p, position(tx, range.end).p);
            let now: Vec<(usize, u8)> = tx.elems().filter(|e| e.is("p")).skip(from).take(until + 1 - from).map(|p| {
                let q = p.child("pPr");
                let list = if q.is_some_and(|q| q.child("buAutoNum").is_some()) { 2 } else { q.is_some_and(|q| q.child("buChar").is_some()) as u8 };
                (q.and_then(|q| q.attr("lvl")?.parse().ok()).unwrap_or(0), list)
            }).collect();
            text_edit::paragraphs_with(a, tx, from, until, f, &now, pre)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::{NoteList, NoteLook};

    #[test]
    fn format_survives_typing_saving_and_copies() {
        let mut e = Editor::blank();
        e.set_notes(0, "First point\nsecond\nthird").unwrap();
        e.format_notes(0, 0..5, &TextFormat::Bold(true)).unwrap();
        e.format_notes(0, 6..11, &TextFormat::Color(Some(0xC00000))).unwrap();
        e.format_note_lines(0, 12..20, ParaFormat::Bullet(2)).unwrap();
        // More text typed in the middle.
        e.set_notes(0, "First point\nsecond one\nthird").unwrap();
        let check = |n: Notes| {
            assert_eq!(n, "First point\nsecond one\nthird");
            assert_eq!(n.look_at(3), NoteLook { bold: true, ..Default::default() });
            assert_eq!(n.look_at(9), NoteLook { color: Some(0xC00000), ..Default::default() });
            assert_eq!(n.look_at(20), NoteLook::default());
            assert_eq!(n.marks(), ["", "1.", "2."]);
        };
        check(e.rich_notes(0));
        e.duplicate(0).unwrap();
        check(e.rich_notes(1));
        let b = e.bytes().unwrap();
        let mut g = Editor::new(b.clone()).unwrap();
        check(g.rich_notes(0));
        check(g.rich_notes(1));
        let mut q = Package::from_bytes(b).unwrap();
        let p = crate::read(&mut q, &mut Fonts::default(), &mut |_| {}).unwrap();
        check(p.notes[0].clone());
        // On top of what was in the file.
        g.format_note_lines(0, 12..13, ParaFormat::Bullet(1)).unwrap();
        g.format_note_lines(0, 12..13, ParaFormat::Level(1)).unwrap();
        let n = g.rich_notes(0);
        assert_eq!((&n.lines[1].list, n.lines[1].level), (&NoteList::Bullet('•'), 1));
        assert!(g.undo(false) && g.undo(false));
        check(g.rich_notes(0));
        g.set_notes(0, "").unwrap();
        assert_eq!(g.notes(0), "");
        g.set_notes(0, "again").unwrap();
        assert_eq!(Editor::new(g.bytes().unwrap()).unwrap().notes(0), "again");
    }
}
