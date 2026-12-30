//! Footnotes and endnotes: inserted at the cursor and their text is edited in place.
use super::*;

fn is_mark(x: &Elem) -> bool {
    x.is("footnoteRef") || x.is("endnoteRef")
}
fn is_normal(x: &Elem, kind: &str) -> bool {
    x.is(kind) && x.attr("type").is_none_or(|t| t == "normal")
}
/// Whether they are endnotes, and their numbers, if all of these are notes.
pub(super) fn numbers(v: &[Child]) -> Option<Vec<(bool, String)>> {
    let one = |c: &Child| match c {
        Child::E(x) if is_normal(x, "footnote") || is_normal(x, "endnote") => Some((x.is("endnote"), x.attr("id")?)),
        _ => None,
    };
    v.iter().map(one).collect()
}
/// The run with the number of a note.
fn run_of_mark(note: &Elem) -> Option<&Elem> {
    note.elems().filter(|x| x.is("p")).flat_map(|p| p.elems()).find(|r| r.is("r") && r.elems().any(is_mark))
}
fn texts(h: &[Child]) -> Vec<String> {
    h.iter().filter_map(|c| if let Child::E(x) = c { x.is("t").then(|| x.text()) } else { None }).collect()
}
/// What is written in the same run as the number, before it and after it: signs, or text of the note.
fn beside_mark(note: &Elem) -> Option<[String; 2]> {
    let r = run_of_mark(note)?;
    let at = r.children.iter().position(|c| matches!(c, Child::E(x) if is_mark(x)))?;
    Some([texts(&r.children[..at]).concat(), texts(&r.children[at..]).concat()])
}

/// What the elements of this part are.
fn kind_of(root: &Elem) -> Option<&'static str> {
    Some(match root.local() {
        "footnotes" => "footnote",
        "endnotes" => "endnote",
        "comments" => "comment",
        _ => return None,
    })
}
/// The paragraphs of a part, by the identifier Word gives them, and the authors it names.
fn said(root: &Elem, paragraphs: &mut HashSet<String>, authors: &mut HashSet<String>) {
    root.walk(&mut |x| {
        paragraphs.extend(x.attr("paraId").filter(|_| x.is("p")));
        authors.extend(x.attr("author"));
    });
}
/// The marks of notes and comments there are in a part.
fn marks(root: &Elem, marked: &mut HashSet<(&'static str, String)>) {
    root.walk(&mut |x| {
        let what = match x.local() {
            "footnoteReference" => "footnote",
            "endnoteReference" => "endnote",
            "commentReference" | "commentRangeStart" | "commentRangeEnd" => "comment",
            _ => return,
        };
        marked.extend(x.attr("id").map(|i| (what, i)));
    });
}
/// Whether a note has something out of the run of its number.
fn has_more(note: &Elem) -> bool {
    fn any(e: &Elem) -> bool {
        ["drawing", "pict", "object", "oMath", "tbl"].iter().any(|n| e.is(n)) || e.is("t") && !e.text().trim().is_empty() || !(e.is("r") && e.elems().any(is_mark)) && e.elems().any(any)
    }
    any(note)
}

impl Editor {
    /// The notes and the comments that are marked in some text: what they are, and their number.
    pub(super) fn marked(&self) -> HashSet<(&'static str, String)> {
        let mut marked = HashSet::new();
        for root in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)) {
            marks(root, &mut marked);
        }
        // An answer goes with what it answers to.
        let comments = &self.doc.comments;
        for c in comments {
            if c.parent.and_then(|p| comments.get(p)).is_some_and(|p| marked.contains(&("comment", p.id.clone()))) {
                marked.insert(("comment", c.id.clone()));
            }
        }
        marked
    }
    /// Those that are in the file that was opened without a mark. `None` if it cannot be told.
    fn unmarked_before(&mut self) -> Option<HashSet<(&'static str, String)>> {
        let now = std::mem::take(&mut self.q.changes);
        let mut names: Vec<String> = self.q.relationships(&self.part).into_values().filter(|r| !r.external && matches!(r.kind.as_str(), "footnotes" | "endnotes" | "comments" | "header" | "footer")).map(|r| r.target).collect();
        names.push(self.part.clone());
        let trees: Option<Vec<Tree>> = names.iter().filter(|n| self.q.exists(n)).cloned().collect::<Vec<_>>().iter().map(|n| Tree::read(&self.q.part(n).ok()?).ok()).collect();
        self.q.changes = now;
        let trees = trees?;
        let mut marked = HashSet::new();
        let mut there = HashSet::new();
        for t in &trees {
            marks(&t.root, &mut marked);
            if let Some(kind) = kind_of(&t.root) {
                there.extend(t.root.elems().filter_map(|x| x.attr("id")).map(|i| (kind, i)));
            }
        }
        there.retain(|x| !marked.contains(x));
        Some(there)
    }
    /// Takes out of the package, to write it, the notes and the comments whose mark has been deleted
    /// with the text it was in. Here they stay: undoing brings the mark back. Those that already came
    /// without a mark are not of the ones deleted, and are written.
    fn left_out(&mut self) -> HashSet<(&'static str, String)> {
        let marked = self.marked();
        let gone = |kind: &'static str, x: &Elem| is_normal(x, kind) && x.attr("id").is_some_and(|i| !marked.contains(&(kind, i)));
        if !self.others.iter().any(|p| kind_of(&p.tree.root).is_some_and(|k| p.tree.root.elems().any(|x| gone(k, x)))) {
            return HashSet::new();
        }
        let Some(mut stay) = self.unmarked_before() else { return HashSet::new() };
        // An answer may have no mark of its own: it goes with what it answers to.
        let comments = &self.doc.comments;
        for c in comments {
            if c.parent.and_then(|p| comments.get(p)).is_some_and(|p| !stay.contains(&("comment", p.id.clone()))) {
                stay.remove(&("comment", c.id.clone()));
            }
        }
        let kinds = self.others.iter().filter_map(|p| Some((kind_of(&p.tree.root)?, &p.tree.root)));
        kinds.flat_map(|(k, r)| r.elems().filter(|x| gone(k, x)).filter_map(|x| x.attr("id")).map(|i| (k, i)).collect::<Vec<_>>()).filter(|k| !stay.contains(k)).collect()
    }
    /// The parts with the notes and the comments, as they are written: without those, and the notes
    /// in the order of the text.
    pub(super) fn write_notes(&mut self) {
        let out = self.left_out();
        let order = self.order_of_notes();
        // LibreOffice takes them by their numbers, wherever they are written.
        let numbers: HashMap<(bool, String), String> = self.others.iter().filter_map(|p| anchors::in_sequence(&p.tree.root, &order)).flatten().collect();
        if !numbers.is_empty() {
            let back = numbers.iter().map(|((end, old), new)| ((*end, new.clone()), old.clone())).collect();
            // Only as it is written: what can be undone goes on with those it had.
            anchors::renumber(&mut self.tree.root, &numbers);
            self.q.set(&self.part, self.tree.write());
            anchors::renumber(&mut self.tree.root, &back);
        }
        for p in &self.others {
            let Some(kind) = kind_of(&p.tree.root) else { continue };
            let mut t = std::borrow::Cow::Borrowed(&p.tree);
            let gone = |x: &Elem| is_normal(x, kind) && x.attr("id").is_some_and(|i| out.contains(&(kind, i)));
            if t.root.elems().any(gone) {
                t.to_mut().root.children.retain(|c| !matches!(c, Child::E(x) if gone(x)));
            }
            anchors::put_in_order(&mut t, &order);
            if !numbers.is_empty() && kind != "comment" {
                anchors::renumber(&mut t.to_mut().root, &numbers);
            }
            if let std::borrow::Cow::Owned(t) = t {
                self.q.set(&p.name, t.write());
            }
        }
    }
    /// Word says more of each comment in other parts: whether it is resolved, when it was made, and who
    /// its author is, with the address of the account. That of the comments that are not written is
    /// left out too. If something cannot be read, it stays.
    pub(super) fn leave_out_said_of_comments(&mut self) {
        let mut parts: HashMap<String, String> = self.q.relationships(&self.part).into_values().filter(|r| !r.external).map(|r| (r.kind, r.target)).collect();
        let Some(name) = parts.remove("comments") else { return };
        if !["commentsExtended", "commentsIds", "commentsExtensible", "people"].iter().any(|k| parts.contains_key(*k)) {
            return;
        }
        // Those that were in the file and those of now, against those that are written.
        let now = std::mem::take(&mut self.q.changes);
        let before = self.q.part(&name).ok().and_then(|b| Tree::read(&b).ok());
        self.q.changes = now;
        let Some(left) = self.q.part(&name).ok().and_then(|b| Tree::read(&b).ok()) else { return };
        let (mut gone, mut authors) = (HashSet::new(), HashSet::new());
        for t in before.iter().chain(self.others.iter().filter(|p| p.name == name).map(|p| &p.tree)) {
            said(&t.root, &mut gone, &mut authors);
        }
        let (mut stay, mut still) = (HashSet::new(), HashSet::new());
        said(&left.root, &mut stay, &mut still);
        gone.retain(|p| !stay.contains(p));
        // Whoever has changed the text is still named there.
        for root in std::iter::once(&self.tree.root).chain(self.others.iter().filter(|p| p.name != name).map(|p| &p.tree.root)) {
            said(root, &mut HashSet::new(), &mut still);
        }
        authors.retain(|a| !still.contains(a));
        let mut out = |kind: &str, attr: &str, of: &HashSet<String>| {
            let mut dates = HashSet::new();
            let Some(part) = parts.get(kind).filter(|_| !of.is_empty()) else { return dates };
            let Some(mut t) = self.q.part(part).ok().and_then(|b| Tree::read(&b).ok()) else { return dates };
            let had = t.root.children.len();
            t.root.children.retain(|c| {
                let Child::E(x) = c else { return true };
                let goes = x.attr(attr).is_some_and(|i| of.contains(&i));
                dates.extend(x.attr("durableId").filter(|_| goes));
                !goes
            });
            if t.root.children.len() < had {
                self.q.set(part, t.write());
            }
            dates
        };
        out("commentsExtended", "paraId", &gone);
        let dates = out("commentsIds", "paraId", &gone);
        out("commentsExtensible", "durableId", &dates);
        out("people", "author", &authors);
    }
    /// Position of the part with the footnotes or the endnotes, creating it if there is none.
    pub(super) fn notes_part(&mut self, final_: bool) -> R<usize> {
        let (kind, plural) = if final_ { ("endnote", "endnotes") } else { ("footnote", "footnotes") };
        let is_blank = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{plural} xmlns:w=\"{W}\">\
             <w:{kind} w:type=\"separator\" w:id=\"-1\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:separator/></w:r></w:p></w:{kind}>\
             <w:{kind} w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:continuationSeparator/></w:r></w:p></w:{kind}></w:{plural}>"
        );
        let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{plural}+xml");
        self.editable_part(plural, plural, &mime, &is_blank, None)
    }
    /// The signs before and after the number of the notes, at the foot or at the end: they are
    /// written in each note, next to its number. None if there are no notes.
    pub fn note_signs(&mut self, final_: bool) -> Option<[String; 2]> {
        let (kind, plural) = if final_ { ("endnote", "endnotes") } else { ("footnote", "footnotes") };
        let p = self.part_of(plural)?;
        let k = self.load_part(&p)?;
        let mut v = self.others[k].tree.root.elems().filter(|x| is_normal(x, kind)).filter_map(|n| Some((beside_mark(n)?, has_more(n)))).peekable();
        v.peek()?;
        Some(ooxml::note_signs::common(v))
    }
    pub fn set_note_signs(&mut self, sel: Selection, final_: bool, signs: &[String; 2]) -> R<Selection> {
        let kind = if final_ { "endnote" } else { "footnote" };
        let Some(old) = self.note_signs(final_) else {
            return Err("todavía no hay notas a las que poner esos signos".into());
        };
        let signs = signs.each_ref().map(|s| s.chars().filter(|c| !c.is_control()).collect::<String>());
        if signs.iter().enumerate().any(|(i, s)| !ooxml::note_signs::can_be(s, i == 1)) {
            return Err("lo que rodea el número de las notas es de hasta treinta letras, sin cifras junto a él".into());
        }
        let k = self.notes_part(final_)?;
        let signs = signs.map(|s| if s.trim().is_empty() { String::new() } else { s });
        self.step(sel, false, |e| {
            let root = &e.others[k].tree.root;
            let (id, notes): (u32, Vec<(usize, Elem)>) = (root.id, root.children.iter().enumerate().filter_map(|(i, c)| if let Child::E(x) = c { is_normal(x, kind).then(|| (i, x.clone())) } else { None }).collect());
            for (i, mut x) in notes {
                if e.put_signs(&mut x, &old, &signs) {
                    e.subst(id, i, 1, vec![Child::E(x)]);
                }
            }
            e.pending.all = true;
            e.reread()?;
            Ok(sel)
        })
    }
    /// Puts the signs in place of the old ones. Anything else that is next to the number is text of
    /// the note, and goes to a run of its own.
    fn put_signs(&mut self, note: &mut Elem, old: &[String; 2], signs: &[String; 2]) -> bool {
        let Some(id) = run_of_mark(note).map(|r| r.id) else { return false };
        let Some(p) = note.elems_mut().find(|p| p.is("p") && p.elems().any(|r| r.id == id)) else { return false };
        let Some(i) = p.children.iter().position(|c| matches!(c, Child::E(r) if r.id == id)) else { return false };
        let Child::E(r) = &mut p.children[i] else { return false };
        let Some(at) = r.children.iter().position(|c| matches!(c, Child::E(x) if is_mark(x))) else { return false };
        let mut after = r.children.split_off(at + 1);
        let Some(mark) = r.children.pop() else { return false };
        let mut before = std::mem::take(&mut r.children);
        let pr = before.iter().position(|c| matches!(c, Child::E(x) if x.is("rPr"))).map(|k| before.remove(k));
        r.children.extend(pr.clone());
        let mut extra = [None, None];
        for (k, h) in [&mut before, &mut after].into_iter().enumerate() {
            let mut new = ooxml::note_signs::without(&texts(h), &old[k], k == 1).into_iter();
            h.retain_mut(|c| match c {
                Child::E(x) if x.is("t") => {
                    let t = new.next().unwrap_or_default();
                    if t != x.text() {
                        set_t(x, &t);
                    }
                    !t.is_empty()
                }
                _ => true,
            });
            if !texts(h).is_empty() {
                let mut x = self.e("r", &[]);
                if let Some(Child::E(q)) = &pr {
                    x.children.push(Child::E(self.tree.copy(q)));
                }
                x.children.append(h);
                extra[k] = Some(Child::E(x));
            }
        }
        let made = signs.each_ref().map(|s| {
            (!s.is_empty()).then(|| {
                let mut t = self.e("t", &[]);
                set_t(&mut t, s);
                Child::E(t)
            })
        });
        let [first, last] = made;
        r.children.extend(before.into_iter().chain(first).chain([mark]).chain(last).chain(after));
        let [first, last] = extra;
        p.children.splice(i + 1..i + 1, last);
        p.children.splice(i..i, first);
        true
    }
    /// The line above the footnotes: none is the usual one of Word. Another one is a border of the
    /// paragraph it is in, as Word itself makes them.
    pub fn set_note_line(&mut self, sel: Selection, line: Option<NoteLine>) -> R<Selection> {
        let k = self.notes_part(false)?;
        let settings = self.setup_settings_part()?;
        let text = self.doc.sections.first().map_or(451., |s| s.width - s.margin[1] - s.margin[3]).max(1.);
        self.step(sel, false, |e| {
            e.not_recorded();
            let root = &e.others[k].tree.root;
            let at = root.children.iter().position(|c| matches!(c, Child::E(x) if x.attr("type").as_deref() == Some("separator")));
            let old = at.and_then(|i| if let Child::E(x) = &root.children[i] { Some(x.clone()) } else { None });
            // The one of the pages where a note goes on, if there is one.
            let next = root.elems().find(|x| x.attr("type").as_deref() == Some("continuationSeparator")).and_then(|x| x.attr("id"));
            let least = root.elems().filter_map(|x| x.attr("id")?.parse::<i64>().ok()).min().unwrap_or(0).min(0);
            let id = old.as_ref().and_then(|x| x.attr("id")).unwrap_or_else(|| least.saturating_sub(1).to_string());
            let root = root.id;
            // The room it takes stays as it was.
            let spacing = old.as_ref().and_then(|x| x.child("p")?.child("pPr")?.child("spacing").cloned());
            let mut pp = e.e("pPr", &[]);
            let mut run = None;
            match line {
                None => run = Some(e.xml("<w:r><w:separator/></w:r>")),
                Some(l) if l.thickness > 0. => {
                    let mut b = e.e("pBdr", &[]);
                    let sz = ((l.thickness.min(NoteLine::THICKEST) * 8.).round() as u32).max(2).to_string();
                    let top = e.e("top", &[("val", "single"), ("sz", &sz), ("space", "1"), ("color", &format!("{:06X}", l.color & 0xFFFFFF))]);
                    b.children.push(Child::E(top));
                    pp.children.push(Child::E(b));
                }
                _ => {}
            }
            let spacing = spacing.unwrap_or_else(|| e.e("spacing", &[("after", "0"), ("line", "240"), ("lineRule", "auto")]));
            pp.children.push(Child::E(spacing));
            if let Some(l) = line.filter(|l| l.thickness > 0.) {
                let (a, b) = l.sides();
                let tw = |v: f32| ((v * text * 20.).round() as i64).to_string();
                let ind = e.e("ind", &[("left", &tw(a)), ("right", &tw(b))]);
                pp.children.push(Child::E(ind));
            }
            let mut p = e.e("p", &[]);
            p.children.push(Child::E(pp));
            p.children.extend(run.map(Child::E));
            let mut x = e.e("footnote", &[("type", "separator"), ("id", &id)]);
            x.children.push(Child::E(p));
            e.subst(root, at.unwrap_or(0), usize::from(at.is_some()), vec![Child::E(x)]);
            // Word only takes it for the separator if the settings say so.
            let r = &e.others[settings].tree.root;
            let sid = r.id;
            let pr = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is("footnotePr")));
            let mut x = pr.and_then(|i| if let Child::E(x) = &r.children[i] { Some(x.clone()) } else { None }).unwrap_or_else(|| e.e("footnotePr", &[]));
            let mut missing: Vec<String> = [Some(id), next].into_iter().flatten().collect();
            missing.dedup();
            missing.retain(|id| !x.elems().any(|y| y.is("footnote") && y.attr("id").as_ref() == Some(id)));
            if !missing.is_empty() {
                for id in &missing {
                    let y = e.e("footnote", &[("id", id)]);
                    x.children.push(Child::E(y));
                }
                match pr {
                    Some(i) => e.subst(sid, i, 1, vec![Child::E(x)]),
                    None => {
                        let i = e.after_even_and_odd(settings, "footnotePr");
                        e.subst(sid, i, 0, vec![Child::E(x)]);
                    }
                }
            }
            e.pending.all = true;
            e.reread()?;
            Ok(sel)
        })
    }
    /// Inserts a note at the cursor and leaves the cursor in its text.
    pub fn insert_note(&mut self, sel: Selection, final_: bool) -> R<Selection> {
        let kind = if final_ { "endnote" } else { "footnote" };
        if !self.in_body(sel.1.p) {
            return Err("las notas solo se ponen en el texto del documento".into());
        }
        let k = self.notes_part(final_)?;
        let mut max = 0i64;
        for x in self.others[k].tree.root.elems().filter(|x| x.is(kind)) {
            max = max.max(x.attr("id").and_then(|v| v.parse().ok()).unwrap_or(0));
        }
        let id = (max + 1).to_string();
        let like = self.look_of_notes(k, kind);
        let signs = self.note_signs(final_);
        let mut inside = 0;
        let r = self.step(sel, false, |e| {
            let a = e.delete_before(sel)?;
            e.reread()?;
            let a = e.outside_deletion(a);
            let ref_after = e.xml(&format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:{kind}Reference w:id=\"{id}\"/></w:r>"));
            let (pp, i, mut x) = e.place(a.p)?;
            let mut f = e.fonts(a.p);
            let mut a = a;
            let after = super::citations::after_citation(&x, &f, a.i);
            a.i = after.as_ref().map_or(a.i, |c| c.2);
            match after.or_else(|| super::forms::beside_value(&x, &f, a.i)).and_then(|(c, k, _)| Some((x.at_path_mut(&c)?, k))) {
                Some((c, k)) => {
                    let ref_after = if e.doc.track_changes { e.as_inserted(vec![ref_after]) } else { ref_after };
                    c.children.insert(k, Child::E(ref_after));
                }
                None => drop(e.put_new(&mut x, &mut f, a.i, vec![ref_after])),
            }
            e.set_paragraph(pp, i, x);
            let mut note = e.xml(&format!(
                "<w:{kind} w:id=\"{id}\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
                 <w:r><w:rPr><w:vertAlign w:val=\"superscript\"/><w:sz w:val=\"20\"/></w:rPr><w:{kind}Ref/></w:r>\
                 <w:r><w:rPr><w:sz w:val=\"20\"/></w:rPr><w:t xml:space=\"preserve\"> </w:t></w:r></w:p></w:{kind}>"
            ));
            if let Some(p) = like.as_ref().and_then(|_| note.child_mut("p")) {
                e.dress_note(p, like.as_ref().unwrap());
            }
            if let Some(s) = &signs {
                e.put_signs(&mut note, &Default::default(), s);
            }
            inside = note.elems().find(|p| p.is("p")).map_or(0, |p| p.id);
            let root = &e.others[k].tree.root;
            let (rid, n) = (root.id, root.children.len());
            e.subst(rid, n, 0, vec![Child::E(note)]);
            let s = TextPos { p: a.p, i: a.i + 1 };
            Ok((s, s))
        })?;
        // The cursor ends up in the text of the note, after the space.
        let s = TextPos { p: inside, i: self.len(inside) };
        Ok(if self.exists(s) { (s, s) } else { r })
    }
    /// The paragraph of another note of the document, if it has a style: the new ones are made like it.
    fn look_of_notes(&self, k: usize, kind: &str) -> Option<Elem> {
        let all = &self.others[k].tree.root;
        let p = all.elems().rfind(|x| x.is(kind) && x.attr("type").is_none())?.elems().find(|x| x.is("p"))?;
        p.child("pPr")?.child("pStyle")?;
        Some(p.clone())
    }
    /// Gives the paragraph of a new note the style, the mark and the gap of another one.
    fn dress_note(&mut self, p: &mut Elem, like: &Elem) {
        let Some(mut pp) = like.child("pPr").map(|x| self.tree.copy(x)) else { return };
        for n in ["rPr", "pPrChange", "sectPr"] {
            pp.remove(n);
        }
        if let Some(x) = p.child_mut("pPr") {
            *x = pp;
        }
        let mut runs = like.elems().filter(|x| x.is("r")).skip_while(|x| !x.elems().any(|y| y.is("footnoteRef") || y.is("endnoteRef")));
        let mut mark = runs.next().and_then(|r| r.child("rPr")).map(|x| self.tree.copy(x));
        if let Some(m) = &mut mark {
            m.remove("rPrChange");
        }
        let gap = runs.next();
        // The size comes from the style, or from the text of the other one if it has its own.
        let mut size = runs.next().or(gap).and_then(|r| r.child("rPr")).map(|x| self.tree.copy(x));
        if let Some(z) = &mut size {
            z.children.retain(|c| matches!(c, Child::E(x) if matches!(x.local(), "sz" | "szCs")));
        }
        let size = size.filter(|z| !z.children.is_empty());
        let gap = gap.and_then(|r| r.elems().find(|x| !x.is("rPr"))).filter(|x| x.is("tab")).map(|x| self.tree.copy(x));
        for (i, r) in p.children.iter_mut().filter_map(|c| if let Child::E(x) = c { Some(x) } else { None }).filter(|x| x.is("r")).enumerate() {
            match i {
                0 => if let (Some(x), Some(m)) = (r.child_mut("rPr"), &mark) { *x = m.clone() },
                _ => {
                    r.remove("rPr");
                    if let Some(z) = &size {
                        r.children.insert(0, Child::E(self.tree.copy(z)));
                    }
                    if let (Some(x), Some(g)) = (r.child_mut("t"), &gap) {
                        *x = g.clone();
                    }
                }
            }
        }
    }
    /// Where the text of a note starts, if its mark is at a place of the document: right there, or
    /// with `near`, on either side.
    pub fn note_text(&self, at: TextPos, near: bool) -> Option<TextPos> {
        let mut begin = 0;
        let k = self.paragraph(at.p)?.chunks.iter().find_map(|c| {
            let n = c.content.len() as u32;
            let here = if near { begin <= at.i && at.i <= begin + n } else { begin == at.i };
            begin += n;
            match c.content {
                RunContent::Note(k) if here => Some(k),
                _ => None,
            }
        })?;
        let mut p = 0;
        paragraphs(&self.doc.notes.get(k)?.blocks, &mut |x| if p == 0 { p = x.id });
        if p == 0 {
            return None;
        }
        // After its number and the space.
        let mark: u32 = self.fonts(p).iter().take_while(|f| !f.text).map(|f| f.len).sum();
        let t = self.logical(p);
        let rest = t.get(mark as usize..).unwrap_or("");
        Some(TextPos { p, i: mark + (rest.len() - rest.trim_start_matches([' ', '\t']).len()) as u32 })
    }
    /// Whether a place is the number that a note starts with, which is not its text.
    pub fn own_mark(&self, at: TextPos) -> bool {
        at.i == 0 && !self.in_body(at.p) && self.fonts(at.p).first().is_some_and(|f| !f.text)
    }
    /// Text paragraph a note leads to: that of its reference, to come back from the note.
    pub fn note_reference(&self, p: u32) -> Option<TextPos> {
        let k = self.groups.get(&p)?.checked_sub(1)? as usize;
        let n = self.doc.notes.get(k)?;
        let kind = if n.final_ { "endnoteReference" } else { "footnoteReference" };
        let mut para = None;
        for s in &self.doc.sections {
            paragraphs(&s.blocks, &mut |x| if para.is_none() && x.id != 0 && x.chunks.iter().any(|c| matches!(c.content, RunContent::Note(i) if i == k)) { para = Some(x.id) });
            if para.is_some() {
                break;
            }
        }
        let para = para?;
        let whole = self.tree.root.at_path(&self.path(para)?).filter(|e| e.id == para)?;
        let mut r = None;
        whole.walk(&mut |x| {
            if r.is_none() && x.is(kind) && x.attr("id").as_deref() == Some(n.id.as_str()) {
                r = Some(x.id);
            }
        });
        let r = r?;
        let f = self.fonts(para);
        let i = runs(&f).find(|(_, x)| whole.find(r).is_some_and(|y| y.find(x.id).is_some() || x.id == r)).map(|(a, x)| a + x.len);
        Some(TextPos { p: para, i: i.unwrap_or(0) })
    }
}
