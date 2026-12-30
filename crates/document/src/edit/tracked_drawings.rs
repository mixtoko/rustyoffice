//! Pictures, shapes and text boxes that are deleted or taken elsewhere with the mouse, with the
//! changes tracked: what was there is struck out, as when it is deleted with the text around it.
use super::*;

impl Editor {
    /// Strikes out the drawing in its paragraph, or removes it if this author had just inserted it.
    /// Returns it, with the properties of its run, to put it elsewhere, and how many places the
    /// text after it has moved back. What is struck out is a copy: the one that goes on is the same.
    fn strike_drawing(&mut self, x: &mut Elem, f: &mut Vec<Font>, id: u32) -> R<(Elem, u32)> {
        const LOST: &str = "no se encuentra el objeto";
        let (at, _) = runs(f).find(|(_, y)| y.id == id && y.len == 1).ok_or(LOST)?;
        // In a run of its own.
        isolate(&mut self.tree, x, f, at);
        isolate(&mut self.tree, x, f, at + 1);
        let c = path(x, id).ok_or(LOST)?;
        let k = (1..c.len()).rev().find(|k| x.at_path(&c[..*k]).is_some_and(|r| r.is("r"))).ok_or(LOST)?;
        let run = x.at_path(&c[..k]).ok_or(LOST)?.clone();
        let mut goes_on = run.childless();
        goes_on.id = self.tree.new_id();
        if let Some(q) = run.child("rPr") {
            goes_on.children.push(Child::E(self.tree.copy(q)));
        }
        goes_on.children.push(Child::E(run.find(id).ok_or(LOST)?.clone()));
        let copy = self.tree.copy(&run);
        let new = copy.at_path(&c[k..]).ok_or(LOST)?.id;
        *x.at_path_mut(&c[..k]).ok_or(LOST)? = copy;
        f.iter_mut().filter(|y| y.id == id).for_each(|y| y.id = new);
        let removed = self.strike_at(x, f, at, at + 1);
        Ok((goes_on, removed))
    }
    /// It is struck out already: it neither goes again nor can be taken anywhere.
    pub fn drawing_is_struck(&self, p: u32, id: u32) -> bool {
        runs(&self.fonts(p)).any(|(_, y)| y.id == id && y.deleted)
    }
    /// All those of a paragraph.
    pub(super) fn struck_drawings(&self, p: u32) -> std::collections::HashSet<u32> {
        runs(&self.fonts(p)).filter(|x| x.1.deleted).map(|x| x.1.id).collect()
    }
    /// Out of its paragraph, to be in a group or out of it: struck out if the changes are tracked.
    pub(super) fn out_of_its_place(&mut self, p: u32, x: &mut Elem, id: u32) -> R<()> {
        if !self.doc.track_changes {
            return Self::take_drawing(x, id).map(drop).ok_or_else(|| "no se encuentra el objeto".into());
        }
        // There may be others of the same paragraph that went before.
        self.reread()?;
        if self.drawing_is_struck(p, id) {
            return Err("ese objeto está eliminado".into());
        }
        let mut f = self.fonts(p);
        self.strike_drawing(x, &mut f, id).map(drop)
    }
    pub(super) fn delete_drawing_tracked(&mut self, sel: Selection, id: u32, p: u32) -> R<Selection> {
        if self.drawing_is_struck(p, id) {
            return Ok(sel);
        }
        self.step(sel, false, |e| {
            let mut f = e.fonts(p);
            let (pp, i, mut x) = e.place(p)?;
            e.strike_drawing(&mut x, &mut f, id)?;
            e.set_paragraph(pp, i, x);
            e.near(sel.1, None)
        })
    }
    /// Takes it to another place of the text. `fit` changes it there.
    pub(super) fn move_drawing_tracked(&mut self, sel: Selection, id: u32, p: u32, to: TextPos, fit: impl FnOnce(&mut Editor, &mut Elem) -> R<()>) -> R<Selection> {
        if self.drawing_is_struck(p, id) {
            return Err("ese objeto está eliminado".into());
        }
        self.step(sel, false, |e| {
            let mut f = e.fonts(p);
            let was = runs(&f).find(|(_, y)| y.id == id).map(|y| y.0);
            let (pp, i, mut x) = e.place(p)?;
            let (mut run, removed) = e.strike_drawing(&mut x, &mut f, id)?;
            e.set_paragraph(pp, i, x);
            e.reread()?;
            let to = match was {
                Some(w) if to.p == p && to.i > w => TextPos { i: to.i - removed, ..to },
                _ => to,
            };
            let d = run.elems_mut().find(|x| x.id == id).ok_or("no se encuentra el objeto")?;
            e.change_drawing(d, fit)?;
            e.take_along(&mut run, p, to.p)?;
            let to = e.outside_deletion(to);
            let mut f = e.fonts(to.p);
            let (pp, i, mut x) = e.place(to.p)?;
            let at = e.put_new(&mut x, &mut f, to.i, vec![run]);
            e.set_paragraph(pp, i, x);
            let s = TextPos { p: to.p, i: at + 1 };
            Ok((s, s))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tracked_objects_tests::same;
    use super::super::tracked_wide_tests::{by, bytes_of, open, p, r, only_box, ME};
    use super::*;

    const BOX: &str = r#"<w:r><w:drawing><wp:KIND xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1800000" cy="900000"/><wp:wrapNone/><wp:docPr id="8" name="Box"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:spPr/><wps:txbx><w:txbxContent><w:p><w:r><w:t>inside</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:KIND></w:drawing></w:r>"#;
    fn drawing(e: &Editor) -> u32 {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| {
            if x.is("drawing") {
                v.push(x.id)
            }
        });
        v[0]
    }
    fn at(e: &Editor, p: usize, i: u32) -> TextPos {
        let v: Vec<u32> = e.tree.root.child("body").unwrap().elems().filter(|x| x.is("p")).map(|x| x.id).collect();
        TextPos { p: v[p], i }
    }
    /// It went without a trace, and rejecting all did not bring it back.
    #[test]
    fn a_drawing_deleted_or_taken_elsewhere() {
        let old = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"wps\">";
        for (kind, other) in [("inline", false), ("anchor", false), ("anchor", true)] {
            let mut b = BOX.replace("KIND", kind);
            if other {
                b = b.replace("<w:drawing>", &format!("{old}<w:drawing>")).replace("</w:drawing>", "</w:drawing></mc:Choice><mc:Fallback><w:t>?</w:t></mc:Fallback></mc:AlternateContent>");
            }
            let body = [p(&[r("one "), b, r("two")].concat()), p(&r("three"))].concat();
            same(&body, &|e| {
                let (s, id) = (at(e, 1, 0), drawing(e));
                e.delete_object((s, s), id).unwrap();
            });
            if kind == "inline" {
                for (k, i) in [(0, 2), (0, 7), (1, 0), (1, 3)] {
                    same(&body, &|e| {
                        let (s, id) = (at(e, 1, 0), drawing(e));
                        e.move_inline((s, s), id, at(e, k, i)).unwrap();
                        // It is the same one that can be chosen again.
                        assert!(e.object_info(id).is_some());
                    });
                }
            } else {
                same(&body, &|e| {
                    let (s, id) = (at(e, 1, 0), drawing(e));
                    e.move_object((s, s), id, 30., s.p, 5.).unwrap();
                    assert!(e.object_info(id).is_some());
                });
            }
        }
    }
    /// They stayed when what was around them went, and nobody said so.
    #[test]
    fn an_equation_deleted_or_changed() {
        const EQ: &str = r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>abc</m:t></m:r></m:oMath>"#;
        let alone = format!(r#"<m:oMathPara xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:oMathParaPr><m:jc m:val="left"/></m:oMathParaPr>{EQ}</m:oMathPara>"#);
        for (body, n) in [([p(&[r("one"), EQ.into(), r("two")].concat()), p(&r("three"))].concat(), 3), ([p(&r("one")), p(&alone), p(&r("three"))].concat(), 0)] {
            let k = usize::from(n == 0);
            same(&body, &|e| {
                e.delete((at(e, k, n), at(e, k, n + 1))).unwrap();
            });
            same(&body, &|e| {
                e.delete((at(e, 0, 1), at(e, k + 1, 1))).unwrap();
            });
            same(&body, &|e| {
                e.write((at(e, k, n), at(e, k, n + 1)), "new", &[]).unwrap();
            });
            for to in ["{a} over {b}", ""] {
                same(&body, &|e| {
                    let s = at(e, k, n);
                    let id = e.equation_at(s).unwrap().0;
                    e.change_equation((s, s), id, &equations::syntax::read(to)).unwrap();
                });
            }
        }
    }
    /// Its text was changed in its dialog, and what it said was lost.
    #[test]
    fn the_text_of_a_shape() {
        let body = p(&[r("one "), only_box(&(p(&r("ab")) + &p(&r("cd")))), r("two")].concat());
        for t in ["x", "ab\nx", "x\ny\nz", ""] {
            same(&body, &|e| {
                let (s, id) = (at(e, 0, 0), drawing(e));
                e.set_shape_text((s, s), id, t).unwrap();
                assert_eq!(e.shape_text(id).as_deref(), Some(t));
            });
        }
        let mut e = open(&bytes_of(&body));
        e.doc.track_changes = true;
        for t in ["x", "y\nz"] {
            let (s, id) = (at(&e, 0, 0), drawing(&e));
            e.set_shape_text((s, s), id, t).unwrap();
            assert_eq!(e.shape_text(id).as_deref(), Some(t));
        }
        assert_eq!(e.list_changes().len(), 4, "{:?}", e.list_changes());
    }
    /// Only what this author has just inserted is changed as it is: that of others is struck out.
    #[test]
    fn an_equation_somebody_else_inserted() {
        const X: &str = "<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>x</m:t></m:r></m:oMath>";
        for (who, mine) in [("Ana", 2), (ME, 1)] {
            let mut e = open(&bytes_of(&p(&(r("a") + &by("ins", who, X)))));
            e.doc.track_changes = true;
            let s = at(&e, 0, 1);
            let id = e.equation_at(s).unwrap().0;
            e.change_equation((s, s), id, &equations::syntax::read("y")).unwrap();
            let v = e.list_changes();
            assert_eq!(v.iter().filter(|c| c.author == ME).count(), mine, "{who} {v:?}");
        }
    }
    /// Each shape was lost on rejecting: the group was not there before, and they were in it.
    #[test]
    fn shapes_grouped_and_taken_apart() {
        let body = [p(&[r("one "), BOX.replace("KIND", "anchor"), r("two"), BOX.replace("KIND", "anchor").replace("id=\"8\"", "id=\"9\"")].concat()), p(&r("three"))].concat();
        let all = |e: &Editor| {
            let mut v = vec![];
            e.tree.root.walk(&mut |x| v.extend(x.is("drawing").then_some(x.id)));
            v
        };
        let group = |e: &mut Editor| {
            let v: Vec<_> = all(e).into_iter().map(|id| (id, [10., 10., 60., 60.])).collect();
            let s = at(e, 1, 0);
            e.group_objects((s, s), &v, s.p, 0.).unwrap().1
        };
        same(&body, &|e| {
            group(e);
        });
        same(&body, &|e| {
            let id = group(e);
            let s = at(e, 0, 1);
            e.ungroup_object((s, s), id, (10., 10.), s.p, 0.).unwrap();
        });
    }
    /// One just inserted goes and comes without leaving anything.
    #[test]
    fn a_drawing_just_inserted() {
        let bytes = super::super::tracked_wide_tests::bytes_of(&[p(&r("one two")), p(&r("three"))].concat());
        let mut e = open(&bytes);
        e.doc.track_changes = true;
        let was = e.bytes().unwrap();
        let s = at(&e, 0, 4);
        e.insert_image((s, s), b"\x89PNG\r\n\x1a\n".to_vec(), "png", 10, 10).unwrap();
        let id = drawing(&e);
        let to = at(&e, 1, 2);
        e.move_inline((to, to), id, to).unwrap();
        assert_eq!(e.list_changes().len(), 1);
        e.delete_object((to, to), id).unwrap();
        assert!(e.list_changes().is_empty());
        let text = |e: &Editor| e.ids.iter().map(|p| e.logical(*p)).collect::<Vec<_>>();
        assert_eq!(text(&e), text(&open(&was)));
    }
}
