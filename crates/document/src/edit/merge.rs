//! Mail merge on the document being edited.
use super::*;
use crate::merge::{xml_fields, instruction, label, FieldView, Origin, Template};

/// Where each run and each simple field of a paragraph starts in its text.
fn starts(p: &Elem, f: &[Font]) -> HashMap<u32, u32> {
    let ends: HashMap<u32, u32> = runs(f).filter(|(_, x)| x.id != 0).map(|(a, x)| (x.id, a + x.len)).collect();
    let (mut at, mut m) = (0, HashMap::new());
    p.walk(&mut |x| {
        if let Some(e) = ends.get(&x.id) {
            at = *e;
        } else if matches!(x.local(), "r" | "fldSimple") {
            m.insert(x.id, at);
        }
    });
    m
}

impl Editor {
    /// Inserts a merge field at the cursor. It shows as «Nombre» until it is merged.
    pub fn insert_merge_field(&mut self, sel: Selection, name: &str) -> R<Selection> {
        let name: String = name.chars().filter(|c| !c.is_control()).take(100).collect();
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("el campo no tiene nombre".into());
        }
        let (text, instr) = (label(&name), instruction(&name));
        let sel = self.out_of_cap(sel);
        self.step(sel, false, |e| {
            let a = e.delete_before(sel)?;
            e.reread()?;
            let f = e.fonts(a.p);
            let (pp, i, mut x) = e.place(a.p)?;
            // A tab is typed in a run of its own, with the format of the place, and replaced with the field.
            let at = e.insert_mark(&mut x, &f, a.i);
            let old: HashSet<u32> = f.iter().map(|y| y.id).collect();
            let mut tab = None;
            x.walk(&mut |y| {
                if y.is("tab") && !old.contains(&y.id) && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let c = tab.and_then(|t| x.path(t)).filter(|c| c.len() >= 2).ok_or("no se puede poner un campo aquí")?;
            let (inside, k) = (&c[..c.len() - 2], c[c.len() - 2]);
            let mut r = match x.at_path(&c[..c.len() - 1]) {
                Some(r) if r.is("r") => r.clone(),
                _ => return Err("no se puede poner un campo aquí".into()),
            };
            let mut t = e.e("t", &[]);
            set_t(&mut t, &text);
            for h in r.children.iter_mut() {
                if matches!(h, Child::E(y) if y.is("tab")) {
                    *h = Child::E(t.clone());
                }
            }
            let mut field = e.e("fldSimple", &[("instr", &instr)]);
            field.children.push(Child::E(r));
            let parent = x.at_path_mut(inside).ok_or("no se puede poner un campo aquí")?;
            parent.children[k] = Child::E(field);
            e.set_paragraph(pp, i, x);
            let s = TextPos { p: a.p, i: at + text.len() as u32 };
            Ok((s, s))
        })
    }
    /// Merge fields of the document, in order; those of the notes, the headers and the footers after them.
    pub fn merge_fields(&self) -> Vec<FieldView> {
        let mut by: HashMap<u32, &Paragraph> = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| {
            if p.id != 0 {
                by.insert(p.id, p);
            }
        });
        let mut v = vec![];
        let mut ahead = 0;
        let mut look = |e: &Elem, body: bool| {
            let Some(p) = by.get(&e.id).filter(|_| e.is("p")) else { return };
            let v_of = xml_fields(e);
            let empty = v_of.iter().any(|c| c.field.condition.is_some() && c.texts.is_empty());
            let starts = if empty { starts(e, &p.fonts) } else { HashMap::new() };
            for c in v_of {
                let mut r: Option<(u32, u32)> = None;
                for (a, f) in runs(&p.fonts).filter(|x| x.1.len > 0 && c.texts.contains(&x.1.id)) {
                    let b = a + f.len;
                    r = Some(r.map_or((a, b), |r| (r.0.min(a), r.1.max(b))));
                }
                if c.field.condition.is_some() {
                    r = r.or_else(|| starts.get(&c.first).map(|a| (*a, *a)));
                }
                let next = c.field.next;
                if let Some((a, b)) = r {
                    v.push(FieldView { p: p.id, a, b, field: c.field, ahead: if body { ahead } else { 0 } });
                }
                ahead += (next && body) as u32;
            }
        };
        self.tree.root.walk(&mut |e| look(e, true));
        for x in self.others.iter().filter(|x| matches!(x.tree.root.local(), "hdr" | "ftr" | "footnotes" | "endnotes")) {
            x.tree.root.walk(&mut |e| look(e, false));
        }
        v
    }
    /// The same, with the conditions looking at what the document keeps now.
    pub fn merge_fields_now(&mut self) -> Vec<FieldView> {
        let mut v = self.merge_fields();
        if v.iter().any(|f| f.field.condition.is_some()) {
            let own = self.custom_data();
            crate::merge::refresh_conditions(v.iter_mut().map(|f| &mut f.field), own);
        }
        v
    }
    /// The document as it is, prepared to generate one copy per record.
    pub fn merge_template(&mut self) -> R<Template> {
        self.mend();
        self.q.refresh();
        say_ours(&mut self.tree.root);
        self.q.set(&self.part, self.tree.write());
        self.parsed_parts();
        let b = self.written()?;
        Template::fresh(b, &self.part, &self.tree)
    }
    /// Data file the document has saved.
    pub fn merge_source(&mut self) -> Option<Origin> {
        self.q.refresh();
        let part = self.part.clone();
        crate::merge::read_source(&mut self.q, &part)
    }
    /// The same as it is written, for checking where it leads.
    pub fn merge_target(&mut self) -> Option<(String, Option<String>)> {
        self.q.refresh();
        let part = self.part.clone();
        crate::merge::read_target(&mut self.q, &part)
    }
    /// Saves the data file in the document, or removes it. It is left unsaved, but it is not undoable.
    pub fn set_merge_source(&mut self, o: Option<&Origin>) -> R<()> {
        if self.merge_source().as_ref() == o {
            return Ok(());
        }
        let part = self.part.clone();
        crate::merge::set_source(&mut self.q, &part, o).map_err(err)?;
        self.mark_never_saved();
        Ok(())
    }
    /// What there is has not been saved anywhere, like a generated document.
    pub fn mark_never_saved(&mut self) {
        self.saved = u64::MAX;
    }
}
