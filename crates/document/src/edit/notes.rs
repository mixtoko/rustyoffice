//! Footnotes and endnotes: inserted at the cursor and their text is edited in place.
use super::comments::put_at;
use super::*;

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
            let note = e.xml(&format!(
                "<w:{kind} w:id=\"{id}\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
                 <w:r><w:rPr><w:vertAlign w:val=\"superscript\"/><w:sz w:val=\"20\"/></w:rPr><w:{kind}Ref/></w:r>\
                 <w:r><w:rPr><w:sz w:val=\"20\"/></w:rPr><w:t xml:space=\"preserve\"> </w:t></w:r></w:p></w:{kind}>"
            ));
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
