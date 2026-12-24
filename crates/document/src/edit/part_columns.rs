//! Columns only for what is selected: the text before and after stays as it was, in sections of its
//! own that go on in the same page, as Word and LibreOffice do. Without a selection, the whole section.
use super::page_setup::SECTPR_ORDER;
use super::sections::goes_on;
use super::*;

const IN_TABLE: &str = "las columnas no van dentro de una tabla: selecciona también texto de fuera";
const IN_NAMED: &str = "la selección coge solo una parte de una sección con nombre: selecciónala entera";

/// The definition of the section that ends in this element of the body.
fn definition(x: &Elem) -> Option<&Elem> {
    if x.is("sectPr") { Some(x) } else { x.child("pPr")?.child("sectPr") }
}
/// What takes room in the page, and not a bookmark or the like between the paragraphs.
fn is_block(x: &Elem) -> bool {
    matches!(x.local(), "p" | "tbl" | "sdt" | "customXml" | "altChunk")
}
/// An empty paragraph that is only there to end a section.
fn only_ends(x: &Elem) -> bool {
    x.is("p") && definition(x).is_some() && x.elems().all(|y| y.is("pPr"))
}
fn has_columns(s: &Elem, cols: &Elem) -> bool {
    let shape = |c: &Elem| {
        let val = |k: &str, usual: &str| c.attr(k).unwrap_or_else(|| usual.into());
        let on = |k: &str, usual: bool| c.attr(k).map_or(usual, |v| matches!(&*v, "1" | "true" | "on"));
        let each: Vec<_> = if on("equalWidth", true) { vec![] } else { c.elems().map(|x| (x.attr("w"), x.attr("space"))).collect() };
        (val("num", "1"), if val("num", "1") == "1" { String::new() } else { val("space", "720") }, on("sep", false), each)
    };
    s.child("cols").map_or_else(|| cols.attr("num").is_none_or(|n| n == "1"), |c| shape(c) == shape(cols))
}

impl Editor {
    pub(super) fn plain_columns(&mut self, sel: Selection, n: u8) -> R<Selection> {
        let cols = self.e("cols", &[("num", &n.to_string()), ("space", "708")]);
        self.put_columns(sel, cols)
    }
    /// Gives these columns to the selection, or to the section of the cursor if there is none.
    pub(super) fn put_columns(&mut self, sel: Selection, cols: Elem) -> R<Selection> {
        if sel.0 == sel.1 {
            return self.section_with(sel, cols);
        }
        let (mut a, mut b) = self.normalized(sel);
        if !self.in_body(a.p) || !self.in_body(b.p) {
            return Err("esto va en el texto del documento".into());
        }
        // The spaces that are left at its ends are no paragraph of their own.
        if self.only_spaces(a.p, 0, a.i) {
            a.i = 0;
        }
        if b != a && self.only_spaces(b.p, b.i, self.len(b.p)) {
            b.i = self.len(b.p);
        }
        // A paragraph of which only its end or its beginning is touched is not part of it.
        if a.p != b.p && a.i > 0 && a.i >= self.len(a.p) {
            a = TextPos { p: self.neighbor(a.p, 1).unwrap_or(a.p), i: 0 };
        }
        if a.p != b.p && b.i == 0 {
            let p = self.neighbor(b.p, -1).unwrap_or(b.p);
            b = TextPos { p, i: self.len(p) };
        }
        // Nothing but the end of a paragraph.
        if (self.order.get(&b.p), b.i) <= (self.order.get(&a.p), a.i) {
            return self.section_with(sel, cols);
        }
        self.check_ends(a, b)?;
        if self.have_columns(a.p, b.p, &cols) {
            return Ok(sel);
        }
        self.as_one(|e| {
            // Of a paragraph, only the part selected. The end first: the place of the beginning stays.
            if e.is_direct(b.p) && b.i < e.len(b.p) {
                e.split((b, b))?;
            }
            if e.is_direct(a.p) && a.i > 0 {
                let s = e.split((a, a))?.1;
                if a.p == b.p {
                    b = TextPos { p: s.p, i: b.i - a.i };
                }
                a = s;
            }
            e.columns_between(a, b, &cols)
        })
    }
    /// Whether some of a paragraph, with letters in the rest, is nothing but spaces.
    fn only_spaces(&self, p: u32, from: u32, to: u32) -> bool {
        let Some(q) = self.paragraph(p).filter(|_| from < to && to - from < self.len(p)) else { return false };
        let mut begin = 0;
        q.chunks.iter().all(|t| {
            let (x, end) = (begin, begin + t.content.len());
            begin = end;
            let (f, l) = ((from as usize).max(x), (to as usize).min(end));
            f >= l || matches!(&t.content, RunContent::Text(s) if s.get(f - x..l - x).is_some_and(|s| s.trim().is_empty()))
        })
    }
    fn section_with(&mut self, sel: Selection, cols: Elem) -> R<Selection> {
        self.in_section(sel, |_, s| {
            s.remove("cols");
            insert(s, cols, SECTPR_ORDER);
            Ok(())
        })
    }
    /// Where a paragraph is: which child of the body, and whether it is it or is inside.
    fn body_child(&self, p: u32) -> R<(usize, bool)> {
        let c = self.tree.root.path(p).ok_or("no se encuentra el párrafo")?;
        Ok((*c.get(1).ok_or("no se encuentra el párrafo")?, c.len() == 2))
    }
    fn is_direct(&self, p: u32) -> bool {
        self.body_child(p).is_ok_and(|x| x.1)
    }
    /// Whether all the sections from one paragraph to another are already like that.
    fn have_columns(&self, a: u32, b: u32, cols: &Elem) -> bool {
        let (i, j) = (self.section_of(a), self.section_of(b));
        let mut defs = self.tree.root.child("body").into_iter().flat_map(|b| b.elems()).filter_map(definition).skip(i).take(j - i + 1).peekable();
        defs.peek().is_some() && defs.all(|s| has_columns(s, cols))
    }
    fn check_ends(&self, a: TextPos, b: TextPos) -> R<()> {
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let ((i, _), (j, _)) = (self.body_child(a.p)?, self.body_child(b.p)?);
        for (k, p, start) in [(i, a, true), (j, b, false)] {
            let Some(Child::E(x)) = body.children.get(k) else { continue };
            if x.is("tbl") && i == j {
                return Err(IN_TABLE.into());
            }
            if ooxml::named_section::NamedSection::of(x).is_some() {
                let beyond = self.neighbor(p.p, if start { -1 } else { 1 });
                let whole = if start { p.i == 0 } else { p.i >= self.len(p.p) };
                if !whole || beyond.is_some_and(|q| x.find(q).is_some()) {
                    return Err(IN_NAMED.into());
                }
            }
        }
        Ok(())
    }
    /// The whole elements of the body from one paragraph to another, in every section they touch.
    fn columns_between(&mut self, a: TextPos, b: TextPos, cols: &Elem) -> R<Selection> {
        let ((i, _), (j, _)) = (self.body_child(a.p)?, self.body_child(b.p)?);
        self.step((a, b), false, |e| {
            e.not_recorded();
            let blank = e.e("sectPr", &[]);
            let continuous = e.e("type", &[("val", "continuous")]);
            let many = cols.attr("num").is_some_and(|n| n != "1");
            let body = e.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
            let (id, count) = (body.id, body.children.len());
            let elem = |k: usize| if let Some(Child::E(x)) = body.children.get(k) { Some(x) } else { None };
            // A section may also end inside a control, as LibreOffice leaves those of an index.
            let ends_inside = |x: &Elem| {
                let mut found = false;
                if x.is("sdt") {
                    x.walk(&mut |y| found |= y.is("sectPr"));
                }
                found
            };
            if (i..=j).filter_map(elem).any(ends_inside) {
                return Err("la selección pasa de una sección a otra".into());
            }
            // Which element closes each section from now on, and with what.
            let mut closings: Vec<(usize, Elem)> = vec![];
            let mut at_the_end = false;
            let mut from = (0..i).rev().find(|k| elem(*k).is_some_and(|x| definition(x).is_some() || ends_inside(x))).map_or(0, |k| k + 1);
            while from <= j {
                let end = (from.max(i)..count).find(|k| elem(*k).is_some_and(|x| definition(x).is_some())).unwrap_or(count);
                let def = elem(end).and_then(definition).unwrap_or(&blank);
                let (x, y) = (from.max(i), j.min(end));
                let before = (from..x).rev().find(|k| elem(*k).is_some_and(is_block));
                let after = (y + 1..=end).any(|k| elem(k).is_some_and(|x| is_block(x) && !only_ends(x)));
                from = end + 1;
                if has_columns(def, cols) {
                    continue;
                }
                // At the end of the document: the columns are as long as one another only when
                // something comes after them, and there has to be somewhere to go on writing.
                let more = !after && before.is_some() && many && elem(end).is_none_or(|x| x.is("sectPr"));
                at_the_end |= more;
                let mut middle = def.clone();
                middle.remove("cols");
                insert(&mut middle, cols.clone(), SECTPR_ORDER);
                let mut parts: Vec<(usize, Elem)> = before.map(|k| (k, def.clone())).into_iter().collect();
                if after || more {
                    parts.extend([(y, middle), (end, def.clone())]);
                } else {
                    parts.push((end, middle));
                }
                // All but the first go on in the page of the one before.
                for (_, s) in parts.iter_mut().skip(1) {
                    goes_on(s);
                    s.remove("type");
                    insert(s, continuous.clone(), SECTPR_ORDER);
                }
                closings.append(&mut parts);
            }
            // From the end, so that the places before stay valid.
            for (k, s) in closings.into_iter().rev() {
                let s = e.tree.copy(&s);
                let old = e.tree.root.child("body").and_then(|b| b.children.get(k)).cloned();
                match old {
                    Some(Child::E(x)) if !x.is("sectPr") => {
                        let mut x = x;
                        if let Some(q) = x.child_mut("pPr") {
                            q.remove("sectPr");
                        }
                        e.close_section(id, k, x, s);
                    }
                    old => {
                        let mut new = vec![Child::E(s)];
                        if std::mem::take(&mut at_the_end) {
                            new.insert(0, Child::E(e.e("p", &[])));
                        }
                        e.subst(id, k, usize::from(old.is_some()), new);
                    }
                }
            }
            e.pending.all = true;
            Ok((a, b))
        })
    }
}
