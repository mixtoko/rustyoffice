//! A paragraph with some note more or less, without reading the rest of the document again: only
//! that paragraph and the notes that come are read, and those after them get their new numbers.
use super::*;

#[cfg(test)]
thread_local! {
    /// Notes whose number was written again, for the tests.
    pub(super) static RENUMBERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The marks of notes in the text of the document.
#[derive(Default)]
pub(super) struct Marks {
    /// How many times each note is referred to: whether it is an endnote, and its number.
    times: HashMap<(bool, String), usize>,
    /// Some is struck out: it shows the number that it would have. Or it is in a text box, where the
    /// notes are not counted as in the text.
    odd: bool,
}
fn key(e: &Elem) -> (bool, String) {
    (e.is("endnoteReference"), e.attr("id").unwrap_or_default())
}
impl Marks {
    fn of(root: &Elem) -> Marks {
        fn go(e: &Elem, m: &mut Marks, odd: bool) {
            for x in e.elems() {
                if is_note(x) {
                    *m.times.entry(key(x)).or_default() += 1;
                    m.odd |= odd;
                } else {
                    go(x, m, odd || x.is("txbxContent") || crate::compare::resolve::deletes(x));
                }
            }
        }
        let mut m = Marks::default();
        go(root, &mut m, false);
        m
    }
}
fn of_paragraph(e: &Elem) -> Vec<(bool, String)> {
    let mut v = vec![];
    e.walk(&mut |x| if is_note(x) { v.push(key(x)) });
    v
}
/// Where a note writes its own number: which run, from which byte of it, and which piece of the text.
fn own_numbers(p: &Paragraph, mark: &str) -> Vec<(usize, usize, usize)> {
    let mut v = vec![];
    let mut starts = p.chunks.iter().scan(0, |at, c| {
        let a = *at;
        *at += c.content.len();
        Some((a, c))
    }).enumerate().peekable();
    for (k, (at, f)) in runs(&p.fonts).enumerate().map(|(k, (a, f))| (k, (a as usize, f))) {
        if f.id != 0 || f.text || f.deleted || f.len as usize != mark.len() {
            continue;
        }
        while starts.peek().is_some_and(|(_, (a, c))| a + c.content.len() <= at) {
            starts.next();
        }
        let Some((i, (a, c))) = starts.peek() else { break };
        if let RunContent::Text(t) = &c.content {
            if t.get(at - a..).is_some_and(|t| t.starts_with(mark)) {
                v.push((*i, at - a, k));
            }
        }
    }
    v
}
fn each_paragraph(blocks: &mut [Block], f: &mut dyn FnMut(&mut Paragraph)) {
    blocks.iter_mut().for_each(|b| cell_paragraphs(b, f));
}
fn write_number(n: &mut Note, mark: &str) {
    #[cfg(test)]
    RENUMBERED.set(RENUMBERED.get() + 1);
    each_paragraph(&mut n.blocks, &mut |p| {
        // From the last one, so that the places of the others do not move.
        for (i, at, k) in own_numbers(p, &n.mark).into_iter().rev() {
            if let RunContent::Text(t) = &mut p.chunks[i].content {
                t.replace_range(at..at + n.mark.len(), mark);
                p.fonts[k].len = mark.len() as u32;
            }
        }
    });
    n.mark = mark.to_string();
}
fn ids_of(n: &Note, v: &mut Vec<u32>) {
    paragraphs(&n.blocks, &mut |p| if p.id != 0 { v.push(p.id) });
}
fn listed(b: &[Block]) -> bool {
    let mut listed = false;
    paragraphs(b, &mut |p| listed |= p.mark.is_some() || p.prop.num.is_some());
    listed
}

impl Editor {
    /// The first paragraph of the note of the same kind that goes before or after the one of a paragraph.
    pub fn note_beside(&self, p: u32) -> Option<u32> {
        let i = (*self.groups.get(&p)? as usize).checked_sub(1)?;
        let kind = self.doc.notes.get(i)?.final_;
        let near = self.doc.notes[..i].iter().rev().find(|n| n.final_ == kind).or_else(|| self.doc.notes[i + 1..].iter().find(|n| n.final_ == kind))?;
        let mut v = vec![];
        ids_of(near, &mut v);
        v.first().copied()
    }
    /// Reads again a paragraph of the body that has not the notes it had. `parts`: the ones that came
    /// to their part or left it. Returns its section and block.
    pub(super) fn reread_marks(&mut self, old: &Elem, new: &Elem, parts: &[(bool, String)]) -> Option<(usize, usize)> {
        let (had, has) = (of_paragraph(old), of_paragraph(new));
        if had == has || self.groups.get(&new.id) != Some(&0) {
            return None;
        }
        let own = |e: &Elem| {
            let mut e = e.clone();
            e.child_mut("pPr").map(|q| q.remove("sectPr"));
            e
        };
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        if pp(old) != pp(new) || [old, new].iter().any(|e| Marks::of(e).odd) {
            return None;
        }
        let (old, new) = (&own(old), &own(new));
        if !only_text_but(old, new, true) {
            return None;
        }
        // The first note with a number is the one that has it, and it is not known which others may
        // be waiting for that.
        let rules = &self.doc.note_rules;
        if rules.iter().any(|r| r.restart == crate::NoteRestart::Section) && self.doc.sections.len() > 1 {
            return None;
        }
        let gone: Vec<_> = had.iter().filter(|x| !has.contains(x)).collect();
        let come: Vec<_> = has.iter().filter(|x| !had.contains(x)).collect();
        // With the first one come the line above them and how they look.
        if come.iter().any(|x| self.doc.notes.iter().all(|n| n.final_ != x.0)) {
            return None;
        }
        if self.note_marks.is_none() {
            self.note_marks = Some(Marks::of(self.tree.root.child("body")?));
        } else if let Some(m) = &mut self.note_marks {
            for x in &had {
                m.times.entry(x.clone()).and_modify(|n| *n = n.saturating_sub(1));
            }
            for x in &has {
                *m.times.entry(x.clone()).or_default() += 1;
            }
        }
        let marks = self.note_marks.as_ref()?;
        let times = |x: &(bool, String)| marks.times.get(x).copied().unwrap_or(0);
        if marks.odd || gone.iter().any(|x| times(x) != 0) || has.iter().any(|x| times(x) != 1) || parts.iter().any(|x| times(x) != 0 && !come.contains(&x)) {
            return None;
        }
        // Its place, and that of its notes among the others.
        let (s, b) = self.doc.sections.iter().enumerate().find_map(|(i, s)| Some((i, s.blocks.iter().position(|b| matches!(b, Block::Paragraph(p) if p.id == new.id))?)))?;
        let current = notes_of(&self.doc.sections[s].blocks[b..=b]);
        let first = current.first().copied().unwrap_or_else(|| {
            let before = self.doc.sections[..s].iter().flat_map(|s| &s.blocks).chain(&self.doc.sections[s].blocks[..b]);
            before.rev().find_map(|b| notes_of(std::slice::from_ref(b)).last().copied()).map_or(0, |i| i + 1)
        });
        let known = |i: usize, x: &(bool, String)| self.doc.notes.get(first + i).is_some_and(|n| (n.final_, &n.id) == (x.0, &x.1));
        if current.len() != had.len() || !current.iter().enumerate().all(|(i, k)| *k == first + i) || !had.iter().enumerate().all(|(i, x)| known(i, x)) {
            return None;
        }
        let mut given = HashMap::new();
        for x in &come {
            let kind = if x.0 { "endnote" } else { "footnote" };
            let mut found = self.others.iter().filter(|p| p.tree.root.local().strip_suffix('s') == Some(kind)).flat_map(|p| p.tree.root.elems());
            let e = found.rfind(|e| e.is(kind) && e.attr("id").as_ref() == Some(&x.1) && e.attr("type").is_none_or(|t| t == "normal"))?;
            given.insert((*x).clone(), e.to_node());
        }
        let open = self.doc.spans.get(&new.id).cloned().unwrap_or_default();
        if open.many {
            return None;
        }
        let (blocks, refs, mut d) = self.read_pieces(&[old], &[new], [(new.id, open)].into_iter().collect(), &given)?;
        if refs.iter().ne(had.iter().chain(&has)) {
            return None;
        }
        let mut blocks = blocks.into_iter();
        let (Some(Block::Paragraph(mut a)), Some(Block::Paragraph(mut n)), None) = (blocks.next(), blocks.next(), blocks.next()) else { return None };
        let renumber = |p: &mut Paragraph, from: usize| p.chunks.iter_mut().for_each(|c| if let RunContent::Note(i) = &mut c.content { *i = *i + first - from });
        renumber(&mut a, 0);
        renumber(&mut n, had.len());
        // As in `reread_paragraph`: only if alone it is as in its place.
        if !same_inside(&Block::Paragraph(a.clone()), &Block::Paragraph(n.clone()), &[]) {
            return None;
        }
        let Block::Paragraph(p) = &self.doc.sections[s].blocks[b] else { return None };
        a.mark = p.mark.clone();
        n.mark = p.mark.clone();
        let loose = |p: &Paragraph| p.fonts.iter().any(|f| f.form == 0);
        if (p.fonts.is_empty() || loose(&n) && !loose(p)) && self.tree.root.child("body").is_none_or(|b| !b.elems().any(|x| x.id == new.id)) {
            return None;
        }
        if format!("{a:?}") != format!("{p:?}") || commented(&a) != commented(&n) {
            return None;
        }
        // The notes of now, with the text of those there were.
        let end = first + had.len();
        let mut now = vec![];
        for (x, read) in has.iter().zip(d.notes.drain(had.len()..)) {
            now.push(match had.iter().position(|y| y == x) {
                Some(i) => self.doc.notes[first + i].clone(),
                None => Note { id: x.1.clone(), ..read },
            });
        }
        let lists = |v: &[Note]| v.iter().any(|n| listed(&n.blocks));
        let mut came = vec![];
        now.iter().for_each(|n| ids_of(n, &mut came));
        let mut left = vec![];
        self.doc.notes[first..end].iter().for_each(|n| ids_of(n, &mut left));
        if lists(&now) || lists(&self.doc.notes[first..end]) || came.iter().any(|p| self.groups.contains_key(p) && !left.contains(p)) {
            return None;
        }
        let from = self.ids.partition_point(|p| self.groups.get(p).is_some_and(|g| *g as usize <= first));
        if self.ids.get(from..from + left.len()) != Some(&left[..]) {
            return None;
        }
        // From here on nothing can go wrong.
        let by = has.len() as isize - had.len() as isize;
        if by != 0 {
            let (this, rest) = self.doc.sections[s..].split_first_mut()?;
            for x in this.blocks[b + 1..].iter_mut().chain(rest.iter_mut().flat_map(|s| &mut s.blocks)) {
                cell_paragraphs(x, &mut |p| for c in &mut p.chunks {
                    if let RunContent::Note(i) = &mut c.content {
                        *i = i.saturating_add_signed(by);
                    }
                });
            }
        }
        self.doc.sections[s].blocks[b] = Block::Paragraph(n);
        self.doc.notes.splice(first..end, now);
        self.doc.has_changes |= d.has_changes;
        let mut count = [0i64; 2];
        for (i, n) in self.doc.notes.iter_mut().enumerate().filter(|(_, n)| !n.mark.is_empty()) {
            let rules = &self.doc.note_rules[n.final_ as usize];
            let mark = (i >= first).then(|| number(rules.start + count[n.final_ as usize], &rules.format));
            count[n.final_ as usize] += 1;
            if let Some(mark) = mark.filter(|m| *m != n.mark) {
                write_number(n, &mark);
            }
        }
        for p in &left {
            self.order.remove(p);
            self.groups.remove(p);
        }
        let (n, m) = (came.len(), from + came.len());
        self.ids.splice(from..from + left.len(), came);
        if by != 0 || n != left.len() {
            for (j, p) in self.ids.iter().enumerate().skip(m) {
                self.order.insert(*p, j);
                if let Some(g) = self.groups.get_mut(p) {
                    *g = g.saturating_add_signed(by as i32);
                }
            }
        }
        for (k, n) in self.doc.notes[first..first + has.len()].iter().enumerate() {
            paragraphs(&n.blocks, &mut |p| if p.id != 0 { self.groups.insert(p.id, (1 + first + k) as u32); });
        }
        for (j, p) in self.ids.iter().enumerate().take(m).skip(from) {
            self.order.insert(*p, j);
        }
        Some((s, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_id(b: &Block) -> u32 {
        if let Block::Paragraph(p) = b { p.id } else { 0 }
    }
    fn at(e: &Editor, b: usize, i: u32) -> Selection {
        let c = TextPos { p: block_id(&e.doc.sections[0].blocks[b]), i };
        (c, c)
    }
    /// `n` paragraphs, each with its footnote and its endnote.
    fn noted(n: usize) -> Editor {
        let mut e = Editor::blank();
        let mut s = (e.start(), e.start());
        for i in 0..n {
            s = e.write(s, "text of the body", &[]).unwrap();
            for end in [false, true] {
                let c = s.1;
                e.insert_note((c, c), end).unwrap();
                let c = TextPos { i: c.i + 1, ..c };
                s = (c, c);
            }
            if i + 1 < n {
                s = e.split(s).unwrap();
            }
        }
        e.take_change();
        e
    }
    /// What `f` changes is read alone (the debug build compares it with reading everything), and how
    /// many notes get another number, with those that come.
    #[track_caller]
    fn alone(e: &mut Editor, f: impl FnOnce(&mut Editor)) -> (Change, usize) {
        RENUMBERED.set(0);
        f(e);
        assert!(e.reread_alone, "{:?}", e.change);
        (e.take_change(), RENUMBERED.get())
    }
    #[test]
    fn a_note_in_the_middle_reads_only_itself() {
        let mut e = noted(20);
        let marks = |e: &Editor| e.doc.notes.iter().filter(|n| !n.final_).map(|n| n.mark.clone()).collect::<Vec<_>>();
        let s = at(&e, 10, 4);
        assert_eq!(alone(&mut e, |e| _ = e.insert_note(s, false).unwrap()), (Change::Notes(0, 10), 11));
        assert_eq!(marks(&e), (1..22).map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(alone(&mut e, |e| _ = e.undo(false)), (Change::Notes(0, 10), 10));
        assert_eq!(alone(&mut e, |e| _ = e.undo(true)), (Change::Notes(0, 10), 11));
        // Another before it, and both deleted with the letters that they are in.
        let s = at(&e, 10, 2);
        assert_eq!(alone(&mut e, |e| _ = e.insert_note(s, true).unwrap()), (Change::Notes(0, 10), 11));
        let (a, b) = (at(&e, 10, 1).0, at(&e, 10, 8).0);
        assert_eq!(alone(&mut e, |e| _ = e.delete((a, b)).unwrap()), (Change::Notes(0, 10), 20));
        assert_eq!(e.doc.notes.len(), 40);
        assert_eq!(alone(&mut e, |e| _ = e.undo(false)), (Change::Notes(0, 10), 22));
        // The letters after it do not touch them.
        let s = at(&e, 10, 0);
        assert_eq!(alone(&mut e, |e| _ = e.write(s, "x", &[]).unwrap()), (Change::Paragraph(0, 10), 0));
        let f = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(marks(&f), marks(&e));
    }
    #[test]
    fn the_text_of_a_note_at_the_end_is_read_alone() {
        let mut e = noted(12);
        let k = e.doc.notes.iter().enumerate().filter(|n| n.1.final_).nth(6).unwrap().0;
        let id = block_id(&e.doc.notes[k].blocks[0]);
        let c = TextPos { p: id, i: e.len(id) };
        assert_eq!(alone(&mut e, |e| _ = e.write((c, c), "word", &[]).unwrap()).0, Change::End { at: (0, 6), block: 6, more: 0 });
        let c = TextPos { p: id, i: e.len(id) - 1 };
        assert_eq!(alone(&mut e, |e| _ = e.split((c, c)).unwrap()).0, Change::End { at: (0, 6), block: 6, more: 1 });
        e.undo(false);
        assert!(e.reread_alone);
        // The footnotes too, once they go there.
        e.take_change();
        e.doc.note_place = crate::NotePlace::End;
        assert_eq!(e.doc.place_at_the_end(k, 0), Some(12 + 6));
    }
    #[test]
    fn enter_keeps_what_the_paragraph_has() {
        let mut e = noted(8);
        let s = at(&e, 3, 2);
        e.set_comment((s.0, TextPos { i: 6, ..s.0 }), "said").unwrap();
        let s = at(&e, 3, 9);
        e.insert_field(s, NewField::Page, 0, 1).unwrap();
        for i in [0, 1, 7, 12, 17] {
            let s = at(&e, 3, i);
            e.take_change();
            assert_eq!(alone(&mut e, |e| _ = e.split(s).unwrap()).0, Change::Split(0, 3), "{i}");
            assert_eq!(alone(&mut e, |e| _ = e.undo(false)).0, Change::Join(0, 3), "{i}");
        }
    }
}
