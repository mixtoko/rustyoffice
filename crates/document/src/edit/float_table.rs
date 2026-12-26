//! Tables with a place of their own and the text round them (`w:tblpPr`): giving it, taking it away
//! and moving them to hang from another paragraph.
use super::table_tools::TBLPR_ORDER;
use super::*;
use crate::typography::TableFloat;
use crate::{Place, Table};

const GAPS: [&str; 4] = ["topFromText", "rightFromText", "bottomFromText", "leftFromText"];

/// The innermost table that has a paragraph, also in the text of a shape.
fn table_of(b: &[Block], p: u32) -> Option<&Table> {
    b.iter().find_map(|b| {
        let t = match b {
            Block::Table(t) => t,
            Block::Paragraph(q) => return q.chunks.iter().find_map(|r| if let RunContent::Object(o) = &r.content { table_of(o.drawing.text_of(p)?, p) } else { None }),
        };
        let mut here = false;
        paragraphs(std::slice::from_ref(b), &mut |q| here |= q.id == p);
        here.then(|| t.rows.iter().flat_map(|r| &r.cells).find_map(|c| table_of(&c.blocks, p)).unwrap_or(t))
    })
}
fn is_float(t: &Elem) -> bool {
    t.child("tblPr").is_some_and(|p| p.child("tblpPr").is_some())
}
fn twips(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}

impl Editor {
    /// Where the table of a paragraph goes, if the text goes round it.
    pub fn table_float(&self, p: u32) -> Option<TableFloat> {
        table_of(self.place_of_text(p)?.0, p)?.float.as_deref().copied()
    }
    /// Deletes what has been copied to take it to another place. A whole table goes with its cells,
    /// where deleting would only empty them.
    pub fn cut(&mut self, s: Selection) -> R<Selection> {
        let whole = !self.doc.track_changes && self.ranges_of(s).is_none() && self.cell_block(s.0.p, s.1.p).is_some();
        if whole && self.select_cells(s.1.p, TablePart::Table).is_ok_and(|t| self.normalized(t) == self.normalized(s)) {
            return self.remove_table(s.1);
        }
        self.delete_onwards(s)
    }
    /// The tables that a paragraph is in, the outermost first.
    pub fn tables_around(&self, p: u32) -> Vec<u32> {
        let Some(c) = self.path(p) else { return vec![] };
        let r = self.root(p);
        (0..c.len()).filter_map(|k| r.at_path(&c[..k])).filter(|x| x.is("tbl")).map(|x| x.id).collect()
    }
    /// Says in the properties of a table where it goes. What does not change keeps what the file says.
    pub(super) fn write_float(&mut self, pr: &mut Elem, was: Option<&TableFloat>, now: Option<&TableFloat>) {
        if was == now {
            return;
        }
        let Some(f) = now else {
            pr.remove("tblpPr");
            pr.remove("tblOverlap");
            return;
        };
        if pr.child("tblpPr").is_none() {
            let x = self.e("tblpPr", &[]);
            insert(pr, x, TBLPR_ORDER);
        }
        let Some(x) = pr.child_mut("tblpPr") else { return };
        let pre = x.prefix().to_string();
        let mut put = |n: &str, v: Option<String>| match v {
            Some(v) => x.set_attr(&format!("{pre}:{n}"), &v),
            None => x.remove_attr(n),
        };
        for (k, n) in GAPS.iter().enumerate() {
            if was.is_none_or(|w| w.distance[k] != f.distance[k]) {
                put(n, Some(twips(f.distance[k].clamp(0., 200.))).filter(|v| v != "0"));
            }
        }
        for (new, old, [anchor, spec, at], names) in [(f.h, was.map(|w| w.h), ["horzAnchor", "tblpXSpec", "tblpX"], ["left", "center", "right"]), (f.v, was.map(|w| w.v), ["vertAnchor", "tblpYSpec", "tblpY"], ["top", "center", "bottom"])] {
            if old == Some(new) {
                continue;
            }
            let rel = match new.0 {
                RelativeTo::Page => "page",
                RelativeTo::Margin => "margin",
                RelativeTo::Text => "text",
                // Tables do not have them.
                _ => "margin",
            };
            put(anchor, Some(rel.into()));
            match new.1 {
                // Down from the text there is nothing to be aligned in.
                Place::Aligned(k) if (anchor, new.0) != ("vertAnchor", RelativeTo::Text) => {
                    put(spec, Some(names[(k * 2.).round().clamp(0., 2.) as usize].into()));
                    put(at, None);
                }
                v => {
                    let v = if let Place::Offset(v) = v { v.clamp(-1584., 1584.) } else { 0. };
                    put(spec, None);
                    // For Word a place of 0 is one that is not said.
                    put(at, Some(twips(v)).map(|t| if t == "0" { "1".into() } else { t }));
                }
            }
        }
        if was.is_none_or(|w| w.overlap != f.overlap) {
            pr.remove("tblOverlap");
            if !f.overlap {
                let x = self.e("tblOverlap", &[("val", "never")]);
                insert(pr, x, TBLPR_ORDER);
            }
        }
    }
    /// In a document from before Word 2013 the place is that of the letters of the first cell and not
    /// of its edge: it is said again if the table has not been left where it was asked.
    pub(super) fn settle_float(&mut self, p: u32, want: &TableFloat) -> R<()> {
        self.reread()?;
        let (Some(got), Place::Offset(x)) = (self.table_float(p), want.h.1) else { return Ok(()) };
        let Place::Offset(now) = got.h.1 else { return Ok(()) };
        let off = x.clamp(-1584., 1584.) - now;
        if off.abs() < 0.1 {
            return Ok(());
        }
        let (parent, i, mut t) = self.table_at(p)?;
        if let Some(x) = t.child_mut("tblPr").and_then(|x| x.child_mut("tblpPr")) {
            let n = format!("{}:tblpX", x.prefix());
            let was = x.attr("tblpX").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
            x.set_attr(&n, &((was + off * 20.).round() as i64).to_string());
        }
        self.subst(parent, i, 1, vec![Child::E(t)]);
        Ok(())
    }
    /// The second half of a table with a place of its own would be over the first one.
    pub(super) fn not_over_others(&mut self, t: &mut Elem) {
        if is_float(t) {
            let x = self.e("tblOverlap", &[("val", "never")]);
            if let Some(pr) = t.child_mut("tblPr") {
                pr.remove("tblOverlap");
                insert(pr, x, TBLPR_ORDER);
            }
        }
    }
    /// Two tables of the text that are left together would be one: a paragraph goes between them.
    pub(super) fn keep_apart(&mut self, parent: u32, i: usize) {
        let root = self.root(parent);
        let Some(x) = root.find(parent) else { return };
        let flows = |k: usize| matches!(x.children.get(k), Some(Child::E(t)) if t.is("tbl") && !is_float(t));
        if i > 0 && flows(i - 1) && flows(i) {
            let p = self.e("p", &[]);
            self.subst(parent, i, 0, vec![Child::E(p)]);
        }
    }

    /// Leaves the table of a paragraph at a place of its own, with the text round it: in the page of
    /// `to`, a paragraph of the same text that it hangs from from now on, or where it hangs already.
    pub fn move_table(&mut self, sel: Selection, p: u32, to: Option<u32>, f: &TableFloat) -> R<Selection> {
        let (parent, i, mut t) = self.table_at(p)?;
        let was = self.table_float(p);
        let next = self.root(parent).find(parent).and_then(|x| x.children[i + 1..].iter().filter_map(|h| if let Child::E(x) = h { Some(x) } else { None }).find(|x| !(x.is("tbl") && is_float(x))).map(|x| x.id));
        let to = to.filter(|q| Some(*q) != next);
        if let Some(q) = to {
            if t.find(q).is_some() || !self.same_text(p, q) || self.box_of(p) != self.box_of(q) {
                return Err("la tabla no puede ir ahí".into());
            }
        }
        if to.is_none() && was == Some(*f) {
            return Ok(sel);
        }
        let f = *f;
        self.step(sel, false, |e| {
            let before = t.clone();
            if t.child("tblPr").is_none() {
                let x = e.e("tblPr", &[]);
                t.children.insert(0, Child::E(x));
            }
            e.write_float(t.child_mut("tblPr").ok_or("no se encuentra la tabla")?, was.as_ref(), Some(&f));
            e.note_table(&before, &mut t);
            match to {
                None => e.subst(parent, i, 1, vec![Child::E(t)]),
                Some(q) => {
                    // Where it was and where it is now is not said among the changes.
                    e.unrecorded |= e.doc.track_changes;
                    e.subst(parent, i, 1, vec![]);
                    e.keep_apart(parent, i);
                    let (b, k, _) = e.place(q)?;
                    e.subst(b, k, 0, vec![Child::E(t)]);
                }
            }
            e.settle_float(p, &f)?;
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::table_tools::TableProps;
    use super::super::TablePart;
    use super::*;
    use crate::tests_typography::{part, with};

    /// Without saying which Word it is of.
    fn old(body: &str) -> Editor {
        let mut q = Package::from_bytes(with(body).bytes().unwrap()).unwrap();
        q.set("word/settings.xml", b"<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"/>".to_vec());
        Editor::new(q.write().unwrap()).unwrap()
    }
    fn cell(t: &str) -> String {
        format!("<w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>")
    }
    fn table(pr: &str, name: &str) -> String {
        format!("<w:tbl><w:tblPr>{pr}</w:tblPr><w:tblGrid><w:gridCol w:w=\"1500\"/><w:gridCol w:w=\"1500\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell(&format!("{name}1")), cell(&format!("{name}2")))
    }
    fn p(t: &str) -> String {
        format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>")
    }
    fn id(e: &Editor, t: &str) -> u32 {
        e.ids.iter().copied().find(|p| e.logical(*p) == t).unwrap_or_else(|| panic!("no {t}"))
    }
    fn at(p: u32) -> Selection {
        let s = TextPos { p, i: 0 };
        (s, s)
    }
    /// What there is in the body, in order.
    fn order(e: &Editor) -> Vec<String> {
        let first = |t: &Table| {
            let mut s = String::new();
            paragraphs(&t.rows[0].cells[0].blocks, &mut |p| s += &p.logical());
            if t.float.is_some() { format!("({s})") } else { format!("[{s}]") }
        };
        e.doc.sections.iter().flat_map(|s| &s.blocks).map(|b| match b {
            Block::Paragraph(p) => p.logical(),
            Block::Table(t) => first(t),
        }).collect()
    }
    const NEAR: TableFloat = TableFloat { h: (RelativeTo::Margin, Place::Offset(100.)), v: (RelativeTo::Text, Place::Offset(20.)), distance: [0., 7., 0., 7.], overlap: true };

    #[test]
    fn a_place_is_given_changed_and_taken_away() {
        let mut e = old(&format!("{}{}{}", p("a"), table("<w:jc w:val=\"center\"/><w:tblInd w:w=\"300\" w:type=\"dxa\"/>", "t"), p("b")));
        let t = id(&e, "t1");
        let first = part(&mut e, "word/document.xml");
        let was = e.table_props(t).unwrap();
        assert_eq!(was.float, None);
        // Before Word 2013 the place that is written has the margin of the cell on top.
        e.set_table_props(at(t), &TableProps { float: Some(NEAR), ..was.clone() }).unwrap();
        let d = part(&mut e, "word/document.xml");
        assert!(d.contains("<w:tblpPr w:rightFromText=\"140\" w:leftFromText=\"140\" w:horzAnchor=\"margin\" w:tblpX=\"2108\" w:vertAnchor=\"text\" w:tblpY=\"400\"/><w:jc w:val=\"center\"/><w:tblInd"), "{d}");
        assert_eq!(e.table_props(t).unwrap().float, Some(NEAR));
        // Only what changes is written.
        let far = TableFloat { v: (RelativeTo::Page, Place::Aligned(1.)), overlap: false, ..NEAR };
        e.set_table_props(at(t), &TableProps { float: Some(far), ..was.clone() }).unwrap();
        let d = part(&mut e, "word/document.xml");
        assert!(d.contains("w:tblpX=\"2108\" w:vertAnchor=\"page\" w:tblpYSpec=\"bottom\"/><w:tblOverlap w:val=\"never\"/>"), "{d}");
        assert_eq!(e.table_float(t), Some(far));
        // Back in the text, all it had is there.
        e.set_table_props(at(t), &was).unwrap();
        assert_eq!(part(&mut e, "word/document.xml"), first);
        for _ in 0..3 {
            e.undo(false).unwrap();
        }
        assert_eq!(part(&mut e, "word/document.xml"), first);
        assert!(e.undo(false).is_none());
    }

    #[test]
    fn it_hangs_from_another_paragraph() {
        let mut e = with(&format!("{}{}{}{}{}{}", p("a"), table("", "s"), table("", "t"), table("", "u"), p("b"), p("c")));
        let t = id(&e, "t2");
        // Out of the text between two others, which do not become one.
        e.move_table(at(t), t, Some(id(&e, "c")), &NEAR).unwrap();
        assert_eq!(order(&e), ["a", "[s1]", "", "[u1]", "b", "(t1)", "c"]);
        // Already there, only its place changes.
        e.move_table(at(t), t, Some(id(&e, "c")), &TableFloat { overlap: false, ..NEAR }).unwrap();
        assert_eq!(order(&e)[5..], ["(t1)", "c"]);
        e.move_table(at(t), t, Some(id(&e, "a")), &NEAR).unwrap();
        assert_eq!(order(&e), ["(t1)", "a", "[s1]", "", "[u1]", "b", "c"]);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert_eq!(order(&e), ["a", "[s1]", "[t1]", "[u1]", "b", "c"]);
        // Not inside itself.
        assert!(e.move_table(at(t), t, Some(id(&e, "t1")), &NEAR).is_err());
        // A place taken away next to another table.
        let mut e = with(&format!("{}{}{}", table("", "s"), table("<w:tblpPr w:tblpX=\"400\"/>", "t"), p("b")));
        let t = id(&e, "t1");
        let was = e.table_props(t).unwrap();
        e.set_table_props(at(t), &TableProps { float: None, ..was }).unwrap();
        assert_eq!(order(&e), ["[s1]", "", "[t1]", "b"]);
    }

    #[test]
    fn with_the_changes_tracked() {
        let mut e = with(&format!("{}{}{}{}", p("a"), table("", "t"), p("b"), p("c")));
        e.doc.track_changes = true;
        let t = id(&e, "t1");
        e.move_table(at(t), t, Some(id(&e, "c")), &NEAR).unwrap();
        assert!(e.unrecorded);
        assert_eq!(order(&e), ["a", "b", "(t1)", "c"]);
        let d = part(&mut e, "word/document.xml");
        assert_eq!(d.matches("<w:tblPrChange").count(), 1);
        // It can still be written in, undone and opened again.
        let s = e.write(at(t), "x", &[]).unwrap();
        assert_eq!(e.logical(s.0.p), "xt1");
        let again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(order(&again).len(), 4);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert_eq!(order(&e), ["a", "[t1]", "b", "c"]);
    }

    #[test]
    fn copied_cut_and_pasted() {
        let float = "<w:tblpPr w:leftFromText=\"141\" w:horzAnchor=\"margin\" w:tblpX=\"2000\" w:tblpY=\"400\"/><w:tblOverlap w:val=\"never\"/>";
        let mut e = with(&format!("{}{}{}{}", p("a"), table(float, "t"), p("b"), p("c")));
        let t = id(&e, "t1");
        let place = e.table_float(t).unwrap();
        let whole = e.select_cells(t, TablePart::Table).unwrap();
        let clip = std::sync::Arc::new(e.copy(whole).unwrap());
        assert!(Editor::only_whole(&clip));
        let c = id(&e, "c");
        e.paste(at(c), &clip).unwrap();
        assert_eq!(order(&e), ["a", "(t1)", "b", "(t1)", "c"]);
        e.undo(false).unwrap();
        // With what goes before and after it.
        let all = e.copy((at(id(&e, "a")).0, TextPos { p: c, i: 1 })).unwrap();
        e.paste(at(c), &all).unwrap();
        assert_eq!(order(&e).iter().filter(|x| *x == "(t1)").count(), 2, "{:?}", order(&e));
        e.undo(false).unwrap();
        // In another document.
        let parts = e.carry(&clip, &[]).unwrap().parts.unwrap().whole().unwrap();
        let mut o = with(&format!("{}{}", p("x"), p("y")));
        let y = id(&o, "y");
        o.paste_carried(at(y), parts, false, false).unwrap();
        assert_eq!(order(&o), ["x", "(t1)", "y"]);
        assert_eq!(o.table_float(id(&o, "t1")), Some(place));
        o.undo(false).unwrap();
        assert_eq!(order(&o), ["x", "y"]);
    }

    #[test]
    fn written_in_like_any_other() {
        let mut e = with(&format!("{}{}{}", p("a"), table("<w:tblpPr w:horzAnchor=\"margin\" w:tblpX=\"2000\" w:tblpY=\"400\"/>", "t"), p("b")));
        let t = id(&e, "t1");
        let place = e.table_float(t);
        let rows = |e: &Editor| e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.rows.iter().map(|r| r.cells.len()).collect::<Vec<_>>()) } else { None }).unwrap();
        // Tab in the last cell, another row; two cells into one, and a row less.
        let last = id(&e, "t2");
        e.table(TextPos { p: last, i: 0 }, false, false).unwrap();
        assert_eq!(rows(&e), [2, 2]);
        let row = e.select_cells(t, TablePart::Row).unwrap();
        e.merge_cells(row).unwrap();
        assert_eq!(rows(&e), [1, 2]);
        assert_eq!(e.table_float(t), place);
        e.table(TextPos { p: t, i: 0 }, false, true).unwrap();
        assert_eq!(rows(&e), [2]);
        assert_eq!(order(&e).len(), 3);
        for _ in 0..3 {
            e.undo(false).unwrap();
        }
        assert_eq!(rows(&e), [2]);
        assert_eq!(e.logical(t), "t1");
        // In two, one is not over the other.
        for tracked in [false, true] {
            e.table(TextPos { p: last, i: 0 }, false, false).unwrap();
            e.doc.track_changes = tracked;
            let below = e.neighbor(last, 1).unwrap();
            e.split_table(at(below)).unwrap();
            let v: Vec<bool> = e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Table(t) = b { t.float.as_ref() } else { None }).map(|f| f.overlap).collect();
            assert_eq!(v, [true, false]);
            e.undo(false).unwrap();
            e.doc.track_changes = false;
            e.undo(false).unwrap();
        }
    }

    #[test]
    fn cut_and_pasted_elsewhere() {
        let float = "<w:tblpPr w:leftFromText=\"141\" w:horzAnchor=\"margin\" w:tblpX=\"2000\" w:tblpY=\"400\"/><w:tblOverlap w:val=\"never\"/>";
        let mut e = with(&format!("{}{}{}{}", p("a"), table(float, "t"), p("b"), p("c")));
        let t = id(&e, "t1");
        let place = e.table_float(t);
        let whole = e.select_cells(t, TablePart::Table).unwrap();
        let clip = e.copy(whole).unwrap();
        // Deleting only empties it.
        e.delete_onwards(whole).unwrap();
        assert_eq!(order(&e), ["a", "()", "b", "c"]);
        e.undo(false).unwrap();
        e.cut(whole).unwrap();
        assert_eq!(order(&e), ["a", "b", "c"]);
        e.paste(at(id(&e, "c")), &clip).unwrap();
        assert_eq!(order(&e), ["a", "b", "(t1)", "c"]);
        assert_eq!(e.table_float(id(&e, "t1")), place);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert_eq!(order(&e), ["a", "(t1)", "b", "c"]);
    }

    #[test]
    fn as_a_page_says_it() {
        let mut e = with(&p("a"));
        let a = id(&e, "a");
        e.paste_html(at(a), "<table align=right hspace=8 width=200><tr><td>t</td><td>u</td></tr></table><p>round it</p>").unwrap();
        let f = e.table_float(id(&e, "t")).unwrap();
        assert_eq!((f.h, f.v.0, f.distance), ((RelativeTo::Text, Place::Aligned(1.)), RelativeTo::Text, [0., 6., 0., 6.]));
        assert_eq!(e.table_props(id(&e, "t")).unwrap().width, Some(150.));
        let h = crate::export::html(&e.doc, "x");
        assert!(h.contains("border-collapse:collapse;float:right;margin:0pt 6pt 0pt 6pt;width:150pt\""), "{h}");
        // An RTF says it in each row.
        let end = e.ids.iter().copied().find(|p| e.logical(*p).contains("round")).unwrap();
        let r = e.excerpt((e.start(), at(end).1)).rtf();
        assert!(r.contains("\\tphcol\\tposxr\\tpvpara\\tposy"), "{r}");
    }

    /// In a header and in a text box it has the same properties, and it hangs from what is there.
    #[test]
    fn in_a_header_and_in_a_box() {
        let mut e = with(&format!("{}{}", p("a"), p("b")));
        let a = at(id(&e, "a"));
        e.set_header_text(a, false, &header_text::HeaderText { zones: ["head".into(), String::new(), String::new()], more: false }).unwrap();
        e.insert_shape(at(id(&e, "b")), &NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text: "box".into(), width: 200., height: 100., x: None, y: 0. }).unwrap();
        for name in ["head", "box"] {
            let p = e.ids.iter().copied().find(|p| e.logical(*p).trim() == name).unwrap_or_else(|| panic!("no {name}"));
            let s = e.insert_table(at(p), 1, 2).unwrap();
            let s = e.write(s, "cell", &[]).unwrap();
            let t = s.1.p;
            let was = e.table_props(t).unwrap();
            e.set_table_props(s, &TableProps { width: Some(80.), share: None, float: Some(NEAR), ..was }).unwrap();
            assert_eq!(e.table_float(t), Some(NEAR), "{name}");
            // Never out of there.
            assert!(e.move_table(s, t, Some(a.0.p), &NEAR).is_err());
            e.move_table(s, t, None, &TableFloat { overlap: false, ..NEAR }).unwrap();
            assert!(!e.table_float(t).unwrap().overlap);
            let again = Editor::new(e.bytes().unwrap()).unwrap();
            let q = again.ids.iter().copied().find(|p| again.logical(*p) == "cell").unwrap();
            assert_eq!(again.table_float(q).map(|f| f.h), Some(NEAR.h), "{name}");
            for _ in 0..4 {
                e.undo(false).unwrap();
            }
        }
    }
}
