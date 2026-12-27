//! Envelope as the first section of the document, and label sheets kept alike.
use super::*;
use crate::mailings::{Envelope, NEXT_LABEL};

fn exact_row(r: &Elem) -> Option<i64> {
    let h = r.child("trPr")?.child("trHeight")?;
    (h.attr("hRule").as_deref() == Some("exact")).then(|| h.attr("val")?.parse().ok())?
}
fn elems_at(e: &Elem, n: &str) -> Vec<usize> {
    e.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is(n))).map(|(i, _)| i).collect()
}
fn child(e: &Elem, i: usize) -> Option<&Elem> {
    match e.children.get(i) {
        Some(Child::E(x)) => Some(x),
        _ => None,
    }
}
fn cell_width(c: &Elem) -> Option<i64> {
    c.child("tcPr")?.child("tcW")?.attr("w")?.parse().ok()
}
fn has_field(e: &Elem, next: bool) -> bool {
    let mut any = false;
    e.walk(&mut |p| any = any || p.is("p") && xml_fields_of(p).iter().any(|f| *f == next));
    any
}
/// For each merge field of a paragraph, whether it is `NEXT`.
fn xml_fields_of(p: &Elem) -> Vec<bool> {
    crate::merge::xml_fields(p).into_iter().map(|c| c.field.next).collect()
}
/// Takes away the `NEXT` fields of the paragraphs of `e`.
fn without_next(e: &mut Elem) {
    if e.is("p") {
        for c in crate::merge::xml_fields(e).into_iter().filter(|c| c.field.next) {
            remove(e, c.first);
            c.rest.iter().for_each(|i| {
                remove(e, *i);
            });
        }
    }
    e.elems_mut().for_each(without_next);
}

impl Editor {
    /// Puts an envelope before the document, or in place of the one it had. The rest stays at page 1.
    /// One for the people of some data, in a document with nothing else, is the whole document:
    /// a blank page would go with each of them.
    pub fn insert_envelope(&mut self, sel: Selection, v: &Envelope) -> R<Selection> {
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let alone = v.to.contains('«') && Self::nothing_after(body, Self::envelope_in(body));
        let (t, p, whole) = if alone {
            let (t, s) = v.parts("")?;
            (t, crate::mailings::tail(""), Some(s))
        } else {
            let (t, p) = v.first_section()?;
            (t, p, None)
        };
        self.step(sel, false, |e| {
            let body = e.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
            let id = body.id;
            let old = if whole.is_some() { body.children.len() } else { Self::envelope_in(body) };
            // The document's own first section may be continuous: it starts on its own page now.
            let first = body.children.iter().enumerate().skip(old).find_map(|(i, h)| match h {
                Child::E(x) if x.is("sectPr") => Some((i, x.clone())),
                Child::E(x) if x.is("p") && x.child("pPr").is_some_and(|q| q.child("sectPr").is_some()) => Some((i, x.clone())),
                _ => None,
            });
            if let Some((i, mut x)) = first {
                let s = if x.is("sectPr") { Some(&mut x) } else { x.child_mut("pPr").and_then(|q| q.child_mut("sectPr")) };
                if s.is_some_and(|s| s.remove("type")) {
                    e.subst(id, i, 1, vec![Child::E(x)]);
                }
            }
            let (t, p) = (e.xml(&t), e.xml(&p));
            // The cursor, on the addressee.
            let mut to = 0;
            if let Some(r) = t.elems().filter(|x| x.is("tr")).nth(1) {
                r.walk(&mut |x| {
                    if to == 0 && x.is("p") {
                        to = x.id
                    }
                });
            }
            let mut new = vec![Child::E(t), Child::E(p)];
            if let Some(s) = &whole {
                new.push(Child::E(e.xml(s)));
            }
            e.subst(id, 0, old, new);
            let s = TextPos { p: to, i: 0 };
            Ok((s, s))
        })
    }
    /// How many elements at the start of the body are an envelope made here: 2 or none.
    fn envelope_in(body: &Elem) -> usize {
        let (Some(t), Some(p)) = (child(body, 0), child(body, 1)) else { return 0 };
        let rows: Vec<&Elem> = t.elems().filter(|x| x.is("tr")).collect();
        let zero = p.child("pPr").and_then(|q| q.child("sectPr")).and_then(|s| s.child("pgNumType")).and_then(|n| n.attr("start"));
        let table = t.is("tbl") && rows.len() == 2 && rows.iter().all(|r| exact_row(r).is_some() && r.elems().filter(|c| c.is("tc")).count() == 1);
        // One of its own document has nothing after it but its paper. A table like this one that somebody
        // made has not the paragraph of an envelope after it, one point high.
        let line = p.child("pPr").and_then(|q| q.child("spacing")).filter(|s| s.attr("lineRule").as_deref() == Some("exact")).and_then(|s| s.attr("line"));
        let own = || line == Some(crate::mailings::TAIL.to_string()) && p.text().is_empty() && body.children.len() == 3 && child(body, 2).is_some_and(|x| x.is("sectPr"));
        if table && p.is("p") && (zero.as_deref() == Some("0") || own()) { 2 } else { 0 }
    }
    /// After the first `from` there is at most an empty paragraph, and no headers.
    fn nothing_after(body: &Elem, from: usize) -> bool {
        let v: Vec<&Child> = body.children.iter().skip(from).collect();
        let last = |c: &Child| matches!(c, Child::E(x) if x.is("sectPr") && x.child("headerReference").is_none() && x.child("footerReference").is_none());
        let empty = |c: &Child| matches!(c, Child::E(x) if x.is("p") && x.elems().all(|h| h.is("pPr") && h.child("sectPr").is_none()));
        match v[..] {
            [s] => last(s),
            [p, s] => empty(p) && last(s),
            _ => false,
        }
    }
    /// Text of the addressee and the sender of the document's envelope.
    pub fn envelope(&self) -> Option<(String, String)> {
        if Self::envelope_in(self.tree.root.child("body")?) == 0 {
            return None;
        }
        let Block::Table(t) = self.doc.sections.first()?.blocks.first()? else { return None };
        let text = |i: usize| {
            let mut v = vec![];
            paragraphs(&t.rows.get(i).map(|r| r.cells.first().map(|c| c.blocks.clone()).unwrap_or_default()).unwrap_or_default(), &mut |p| v.push(p.text()));
            v.join("\n")
        };
        Some((text(1), text(0)))
    }

    /// The labels of a label sheet, in order: places (row, cell) in the table that is all the
    /// document has. `None` if it is something else.
    fn label_cells(&self) -> Option<(&Elem, Vec<(usize, usize)>)> {
        let body = self.tree.root.child("body")?;
        let mut v = body.elems();
        let (t, p) = (v.next()?, v.next()?);
        if !t.is("tbl") || !p.is("p") || !p.text().is_empty() || v.any(|x| !x.is("sectPr")) || p.child("pPr").is_some_and(|q| q.child("sectPr").is_some()) {
            return None;
        }
        let rows = elems_at(t, "tr");
        let near = |a: i64, b: i64| (a - b).abs() <= 40;
        let (mut size, mut v) = (None, vec![]);
        for i in rows {
            let r = child(t, i)?;
            let h = exact_row(r)?;
            for c in elems_at(r, "tc") {
                let w = cell_width(child(r, c)?)?;
                let (w0, h0) = *size.get_or_insert((w, h));
                if near(w, w0) && near(h, h0) {
                    v.push((i, c));
                }
            }
        }
        (v.len() > 1).then_some((t, v))
    }
    /// The document is a sheet of labels: how many it has.
    pub fn label_count(&self) -> Option<usize> {
        self.label_cells().map(|v| v.1.len())
    }
    /// The first label has merge fields and no other does: they were never copied.
    pub fn labels_pending(&self) -> bool {
        let Some((t, v)) = self.label_cells() else { return false };
        let cell = |(r, c): &(usize, usize)| child(t, *r).and_then(|r| child(r, *c));
        v.first().and_then(cell).is_some_and(|c| has_field(c, false)) && !v[1..].iter().filter_map(cell).any(|c| has_field(c, false))
    }
    /// Copies the first label to the others. With merge fields, each one takes the next record.
    pub fn copy_first_label(&mut self, sel: Selection) -> R<Selection> {
        let (t, v) = self.label_cells().ok_or("el documento no es una hoja de etiquetas")?;
        let first = child(t, v[0].0).and_then(|r| child(r, v[0].1)).ok_or("el documento no es una hoja de etiquetas")?;
        let mut model = first.clone();
        model.children.retain(|h| matches!(h, Child::E(x) if !x.is("tcPr")));
        without_next(&mut model);
        let merges = has_field(&model, false);
        let start = {
            let mut p = 0;
            first.walk(&mut |x| {
                if p == 0 && x.is("p") {
                    p = x.id
                }
            });
            TextPos { p, i: 0 }
        };
        let mut rows: Vec<(usize, Elem)> = vec![];
        for (r, _) in &v[1..] {
            if rows.last().is_none_or(|x| x.0 != *r) {
                rows.push((*r, child(t, *r).cloned().ok_or("fila no válida")?));
            }
        }
        let table = t.id;
        self.step(sel, false, |e| {
            if merges {
                // With the letters of what follows it.
                let mut rpr = None;
                model.walk(&mut |x| {
                    if rpr.is_none() && x.is("r") {
                        rpr = Some(x.child("rPr").cloned())
                    }
                });
                let mut field = e.e("fldSimple", &[("instr", " NEXT ")]);
                let run = e.run(NEXT_LABEL, rpr.flatten().as_ref());
                field.children.push(Child::E(run));
                match model.children.iter_mut().find_map(|h| if let Child::E(x) = h { x.is("p").then_some(x) } else { None }) {
                    Some(p) => p.children.insert(after_ppr(p), Child::E(field)),
                    None => return Err("la primera etiqueta no tiene texto".into()),
                }
            }
            for (i, mut row) in rows {
                for (_, c) in v[1..].iter().filter(|x| x.0 == i) {
                    let copy = e.tree.copy(&model);
                    let Some(Child::E(cell)) = row.children.get_mut(*c) else { continue };
                    cell.children.retain(|h| matches!(h, Child::E(x) if x.is("tcPr")));
                    cell.children.extend(copy.children);
                }
                e.subst(table, i, 1, vec![Child::E(row)]);
            }
            Ok((start, start))
        })
    }
}
