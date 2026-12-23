//! Footnotes and endnotes: inserted at the cursor and their text is edited in place.
use super::comments::put_at;
use super::*;

/// The most letters of the signs around the number of a note.
const MAX_SIGNS: usize = 10;

fn clean_signs(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(MAX_SIGNS).collect()
}
fn is_mark(x: &Elem) -> bool {
    x.is("footnoteRef") || x.is("endnoteRef")
}
fn is_normal(x: &Elem, kind: &str) -> bool {
    x.is(kind) && x.attr("type").is_none_or(|t| t == "normal")
}
/// The run with the number of a note.
fn run_of_mark(note: &Elem) -> Option<&Elem> {
    note.elems().filter(|x| x.is("p")).flat_map(|p| p.elems()).find(|r| r.is("r") && r.elems().any(is_mark))
}
/// What is written in the same run as the number, before it and after it.
fn signs_of(note: &Elem) -> Option<[String; 2]> {
    let mut v = [String::new(), String::new()];
    let mut k = 0;
    for x in run_of_mark(note)?.elems() {
        if is_mark(x) {
            k = 1;
        } else if x.is("t") {
            v[k] += &x.text();
        }
    }
    Some(v.map(|s| clean_signs(&s)))
}

impl Editor {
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
        self.others[k].tree.root.elems().filter(|x| is_normal(x, kind)).find_map(signs_of)
    }
    pub fn set_note_signs(&mut self, sel: Selection, final_: bool, signs: &[String; 2]) -> R<Selection> {
        let kind = if final_ { "endnote" } else { "footnote" };
        if self.note_signs(final_).is_none() {
            return Err("todavía no hay notas a las que poner esos signos".into());
        }
        let k = self.notes_part(final_)?;
        let signs = signs.each_ref().map(|s| clean_signs(s));
        self.step(sel, false, |e| {
            let root = &e.others[k].tree.root;
            let (id, notes): (u32, Vec<(usize, Elem)>) = (root.id, root.children.iter().enumerate().filter_map(|(i, c)| if let Child::E(x) = c { is_normal(x, kind).then(|| (i, x.clone())) } else { None }).collect());
            for (i, mut x) in notes {
                if e.put_signs(&mut x, &signs) {
                    e.subst(id, i, 1, vec![Child::E(x)]);
                }
            }
            e.pending.all = true;
            e.reread()?;
            Ok(sel)
        })
    }
    /// Puts them in place of those the note had.
    fn put_signs(&mut self, note: &mut Elem, signs: &[String; 2]) -> bool {
        let made = signs.each_ref().map(|s| {
            (!s.is_empty()).then(|| {
                let mut t = self.e("t", &[]);
                set_t(&mut t, s);
                Child::E(t)
            })
        });
        let Some(id) = run_of_mark(note).map(|r| r.id) else { return false };
        let Some(r) = note.find_mut(id) else { return false };
        r.children.retain(|c| !matches!(c, Child::E(x) if x.is("t")));
        let Some(i) = r.children.iter().position(|c| matches!(c, Child::E(x) if is_mark(x))) else { return false };
        let [before, after] = made;
        r.children.splice(i + 1..i + 1, after);
        r.children.splice(i..i, before);
        true
    }
    /// The line above the footnotes: none is the usual one of Word. Another one is a border of the
    /// paragraph it is in, as Word itself makes them.
    pub fn set_note_line(&mut self, sel: Selection, line: Option<NoteLine>) -> R<Selection> {
        let k = self.notes_part(false)?;
        let settings = self.setup_settings_part()?;
        let text = self.doc.sections.first().map_or(451., |s| s.width - s.margin[1] - s.margin[3]).max(1.);
        self.step(sel, false, |e| {
            let root = &e.others[k].tree.root;
            let at = root.children.iter().position(|c| matches!(c, Child::E(x) if x.attr("type").as_deref() == Some("separator")));
            let old = at.and_then(|i| if let Child::E(x) = &root.children[i] { Some(x.clone()) } else { None });
            let root = root.id;
            let ids = ["-1", "0"];
            let id = old.as_ref().and_then(|x| x.attr("id")).map_or(ids[0].into(), |x| x.to_string());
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
            if x.child("footnote").is_none() {
                for id in [&*id, ids[1]] {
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
        self.others[k].tree.root.walk(&mut |x| {
            if x.is(kind) {
                max = max.max(x.attr("id").and_then(|v| v.parse().ok()).unwrap_or(0));
            }
        });
        let id = (max + 1).to_string();
        let like = self.look_of_notes(k, kind);
        let signs = self.note_signs(final_);
        let mut inside = 0;
        let r = self.step(sel, false, |e| {
            let a = e.delete_sel(sel)?;
            e.reread()?;
            let a = e.outside_deletion(a);
            let ref_after = e.xml(&format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:{kind}Reference w:id=\"{id}\"/></w:r>"));
            let (pp, i, mut x) = e.place(a.p)?;
            let mut f = e.fonts(a.p);
            put_at(&mut e.tree, &mut x, &mut f, a.i, vec![ref_after]);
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
                e.put_signs(&mut note, s);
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
        let gap = runs.next().and_then(|r| r.elems().find(|x| !x.is("rPr"))).filter(|x| x.is("tab")).map(|x| self.tree.copy(x));
        for (i, r) in p.children.iter_mut().filter_map(|c| if let Child::E(x) = c { Some(x) } else { None }).filter(|x| x.is("r")).enumerate() {
            match i {
                0 => if let (Some(x), Some(m)) = (r.child_mut("rPr"), &mark) { *x = m.clone() },
                _ => {
                    // The size comes from the style.
                    r.remove("rPr");
                    if let (Some(x), Some(g)) = (r.child_mut("t"), &gap) {
                        *x = g.clone();
                    }
                }
            }
        }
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
