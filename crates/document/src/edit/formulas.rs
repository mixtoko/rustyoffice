//! Inserting and changing equations (OMML) with undo, keeping what was not touched.
use super::*;
use equations::omml::{preserve, write_row, pieces, SPACE_M};
use equations::{Equation, Row};

impl Editor {
    /// The equation at a position of a paragraph, with the id of its `m:oMath`.
    pub fn equation_at(&self, s: TextPos) -> Option<(u32, Arc<Equation>)> {
        let p = self.paragraph(s.p)?;
        let mut pos = 0u32;
        for t in &p.chunks {
            if pos == s.i {
                if let RunContent::Equation(e) = &t.content {
                    let id = runs(&p.fonts).find(|(a, f)| *a == s.i && f.len == 1)?.1.id;
                    return (id != 0).then(|| (id, e.clone()));
                }
            }
            pos += t.content.len() as u32;
        }
        None
    }
    /// A new `m:oMath` with `f` as content. From `old`, the pieces that say the same are kept.
    pub(super) fn omath(&mut self, old: Option<&Elem>, f: &Row, half_points: Option<u16>) -> Elem {
        let pre = old.map_or("m", |v| v.prefix()).to_string();
        let mut root = match old {
            Some(v) => v.childless(),
            None => self.tree.from_text(&format!("<m:oMath xmlns:m=\"{SPACE_M}\"/>")),
        };
        let legacy: Vec<&Elem> = old.map(|v| v.elems().collect()).unwrap_or_default();
        let plan = match old {
            Some(v) => preserve(&pieces(&v.to_node()), f),
            None => vec![None; f.len()],
        };
        for (e, k) in f.iter().zip(plan) {
            if let Some(a) = k.and_then(|k| legacy.get(k)) {
                root.children.push(Child::E((*a).clone()));
                continue;
            }
            let mut s = format!("<m:oMath xmlns:m=\"{SPACE_M}\">{}</m:oMath>", write_row(&vec![e.clone()], half_points));
            if pre != "m" {
                s = s.replace("<m:", &format!("<{pre}:")).replace("</m:", &format!("</{pre}:")).replace(" m:", &format!(" {pre}:"));
            }
            let x = self.xml(&s);
            root.children.extend(x.children);
        }
        root
    }
    /// Puts an equation where the selection is. In an empty paragraph it becomes a display equation.
    pub fn insert_equation(&mut self, sel: Selection, f: &Row) -> R<Selection> {
        if f.is_empty() {
            return Ok(sel);
        }
        let sel = self.out_of_cap(sel);
        self.step(sel, false, |e| {
            let a = e.delete_before(sel)?;
            e.reread()?;
            let fu = e.fonts(a.p);
            let empty = len(&fu) == 0;
            let (pp, i, mut x) = e.place(a.p)?;
            // A mark is written and its run is swapped for the equation.
            let at = e.insert_mark(&mut x, &fu, a.i);
            let old: HashSet<u32> = fu.iter().map(|y| y.id).collect();
            let mut tab = None;
            x.walk(&mut |y| {
                if y.is("tab") && !old.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let c = tab.and_then(|t| x.path(t)).filter(|c| c.len() >= 2).ok_or("no se puede poner la ecuación aquí")?;
            let mut m = e.omath(None, f, None);
            if empty {
                let mut p = e.tree.from_text(&format!("<m:oMathPara xmlns:m=\"{SPACE_M}\"/>"));
                m.remove_attr("xmlns:m");
                p.children.push(Child::E(m));
                m = p;
            }
            let (parent, k) = (&c[..c.len() - 2], c[c.len() - 2]);
            let h = x.at_path_mut(parent).and_then(|p| p.children.get_mut(k)).ok_or("no se puede poner la ecuación aquí")?;
            *h = Child::E(m);
            e.set_paragraph(pp, i, x);
            let s = TextPos { p: a.p, i: at + 1 };
            Ok((s, s))
        })
    }
    /// Changes the equation `id` of the paragraph at `sel` for `f`.
    pub fn change_equation(&mut self, sel: Selection, id: u32, f: &Row) -> R<Selection> {
        let p = sel.0.p;
        let size = self.equation_at(TextPos { p, i: self.normalized(sel).0.i }).filter(|x| x.0 == id).and_then(|x| x.1.half_points);
        if self.doc.track_changes && !self.root(p).find(p).and_then(|x| super::changes::rev_of(x, id)).is_some_and(|r| r.is("ins") && self.is_own(r)) {
            return self.change_equation_tracked(sel, id, f, size);
        }
        self.step(sel, false, |e| {
            let (pp, i, mut x) = e.place(p)?;
            let old = x.find(id).filter(|v| v.local() == "oMath").cloned().ok_or("no se encuentra la ecuación")?;
            if f.is_empty() {
                remove(&mut x, id);
            } else {
                let n = e.omath(Some(&old), f, size);
                if let Some(v) = x.find_mut(id) {
                    *v = n;
                }
            }
            e.set_paragraph(pp, i, x);
            Ok(sel)
        })
    }
    /// The one before is struck out, and the new one goes after it.
    fn change_equation_tracked(&mut self, sel: Selection, id: u32, f: &Row, size: Option<u16>) -> R<Selection> {
        let p = sel.0.p;
        self.step(sel, false, |e| {
            let mut fu = e.fonts(p);
            let (at, there) = runs(&fu).find(|(_, y)| y.id == id && y.len == 1).ok_or("no se encuentra la ecuación")?;
            if there.deleted {
                return Err("esa ecuación está eliminada".into());
            }
            let (pp, i, mut x) = e.place(p)?;
            let old = x.find(id).cloned().ok_or("no se encuentra la ecuación")?;
            // In a paragraph of equations the new one is in another like it.
            let around = x.path(id).and_then(|c| x.at_path(&c[..c.len() - 1])).filter(|m| m.is("oMathPara")).map(|m| {
                let mut n = m.childless();
                n.children.extend(m.child("oMathParaPr").cloned().map(Child::E));
                n
            });
            let gone = e.strike_at(&mut x, &mut fu, at, at + 1);
            if !f.is_empty() {
                let mut n = e.omath(Some(&old), f, size);
                if let Some(mut m) = around {
                    m.children.push(Child::E(n));
                    n = m;
                }
                let n = e.tree.copy(&n);
                e.put_new(&mut x, &mut fu, at + 1 - gone, vec![n]);
            }
            e.set_paragraph(pp, i, x);
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::*;
    use crate::RunContent;

    fn equations(e: &Editor) -> Vec<String> {
        let mut v = vec![];
        for s in &e.doc.sections {
            crate::paragraphs(&s.blocks, &mut |p| {
                for t in &p.chunks {
                    if let RunContent::Equation(x) = &t.content {
                        v.push(equations::syntax::write(&x.root));
                    }
                }
            });
        }
        v
    }

    #[test]
    fn insert_change_undo_and_save() {
        let mut e = Editor::blank();
        let s = e.start();
        let s = e.write((s, s), "Sea ", &[]).unwrap();
        let f = equations::syntax::read("{a} over {b} + sqrt{x}");
        let s = e.insert_equation(s, &f).unwrap();
        assert_eq!(equations(&e), vec!["a over b + sqrt{x}"]);
        assert_eq!(e.logical(s.0.p), "Sea \u{1}");
        let s = e.write(s, " fin", &[]).unwrap();
        // The equation is found where it is, and changed in place.
        let a = crate::edit::TextPos { p: s.0.p, i: 4 };
        let (id, _) = e.equation_at(a).unwrap();
        let g = equations::syntax::read("{a} over {b} - x^2");
        e.change_equation((a, crate::edit::TextPos { i: 5, ..a }), id, &g).unwrap();
        assert_eq!(equations(&e), vec!["a over b - x^2"]);
        let b = e.bytes().unwrap();
        let x = String::from_utf8_lossy(&ooxml::Package::from_bytes(b.clone()).unwrap().part("word/document.xml").unwrap()).to_string();
        assert!(x.contains("<m:oMath") && x.contains("<m:f>"), "{x}");
        e.undo(false).unwrap();
        assert_eq!(equations(&e), vec!["a over b + sqrt{x}"]);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert!(equations(&e).is_empty());
        // Saved and read again, the equation is still there.
        let mut e2 = Editor::new(b).unwrap();
        assert_eq!(equations(&e2), vec!["a over b - x^2"]);
        // In an empty paragraph it is a display equation.
        let s = e2.final_();
        let s = e2.split((s, s)).unwrap();
        e2.insert_equation(s, &equations::syntax::read("x = 1")).unwrap();
        let b = e2.bytes().unwrap();
        let x = String::from_utf8_lossy(&ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap()).to_string();
        assert!(x.contains("<m:oMathPara"), "{x}");
    }
}
