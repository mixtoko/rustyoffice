//! What goes over what among the floating objects, turning shapes over, and another picture in
//! the place of one. Also the style taken from how the text looks.
use super::doc_styles::{interior_w, STYLE_ORDER};
use super::objects::{emu, figure, figure_mut, frame, frame_mut, sppr_mut};
use super::*;

/// Where an object goes among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Front,
    Forward,
    Backward,
    Back,
    /// Over that one if it was under it, and under it if it was over.
    Past(u32),
}

pub(super) fn depth_of(m: &Elem) -> u32 {
    m.attr("relativeHeight").and_then(|v| v.parse().ok()).unwrap_or(0)
}

impl Editor {
    /// Floating objects of the part an object is in, from the furthest to the closest. Those
    /// behind the text are apart.
    fn stack(&self, id: u32) -> R<Vec<(u32, u32)>> {
        let behind = |m: &Elem| matches!(m.attr("behindDoc").as_deref(), Some("1" | "true"));
        let root = self.root(id);
        let mine = root.find(id).and_then(frame).filter(|m| m.is("anchor")).ok_or("un objeto en la línea del texto no tapa a otros: cambia antes su ajuste")?;
        let mine = behind(mine);
        let mut v = vec![];
        root.walk(&mut |x| {
            if x.is("drawing") {
                if let Some(m) = frame(x).filter(|m| m.is("anchor") && behind(m) == mine) {
                    v.push((x.id, depth_of(m)));
                }
            }
        });
        v.light_sort_by_key(|x| x.1);
        Ok(v)
    }
    /// Moves an object in front of the others or behind them.
    pub fn object_depth(&mut self, sel: Selection, id: u32, to: Depth) -> R<Selection> {
        let mut v = self.stack(id)?;
        let i = v.iter().position(|x| x.0 == id).ok_or("no se encuentra el objeto")?;
        let j = match to {
            Depth::Front => v.len() - 1,
            Depth::Forward => (i + 1).min(v.len() - 1),
            Depth::Backward => i.saturating_sub(1),
            Depth::Back => 0,
            Depth::Past(other) => v.iter().position(|x| x.0 == other).ok_or("no se encuentra el objeto")?,
        };
        if i == j {
            return Ok(sel);
        }
        let old: HashMap<u32, u32> = v.iter().copied().collect();
        let me = v.remove(i);
        v.insert(j, me);
        // It takes the room there is next to its new neighbours; the rest only move if there is none.
        v[j].1 = match j.checked_sub(1).map(|k| v[k].1) {
            Some(below) => below.saturating_add(1),
            None => v[1].1.saturating_sub(1),
        };
        for k in 1..v.len() {
            v[k].1 = v[k].1.max(v[k - 1].1.saturating_add(1));
        }
        self.step(sel, false, |e| {
            for (d, depth) in v.into_iter().filter(|x| old.get(&x.0) != Some(&x.1)) {
                let root = e.root(d);
                let c = root.path(d).ok_or("no se encuentra el objeto")?;
                let p = (0..c.len()).rev().filter_map(|k| root.at_path(&c[..k])).find(|x| x.is("p")).ok_or("no se encuentra el párrafo del objeto")?.id;
                let (pp, i, mut x) = e.place(p)?;
                open_alternate(&mut x, d);
                x.find_mut(d).and_then(frame_mut).ok_or("dibujo no válido")?.set_attr("relativeHeight", &depth.to_string());
                e.set_paragraph(pp, i, x);
            }
            // A single drawing read alone would not see the others.
            e.pending.all = true;
            Ok(sel)
        })
    }
    /// Turns a shape over, from left to right or upside down.
    pub fn flip_object(&mut self, sel: Selection, id: u32, upside_down: bool) -> R<Selection> {
        self.with_drawing(sel, id, |_, d| {
            let x = frame_mut(d).and_then(figure_mut).and_then(sppr_mut).and_then(|s| s.child_mut("xfrm")).ok_or("ese objeto no se puede cambiar aquí")?;
            let k = if upside_down { "flipV" } else { "flipH" };
            if matches!(x.attr(k).as_deref(), Some("1" | "true")) {
                x.remove_attr(k);
            } else {
                x.set_attr(k, "1");
            }
            Ok(())
        })
    }
    /// Whether an object can be turned to any angle: pictures and shapes, not lines nor groups.
    pub fn can_turn(&self, id: u32) -> bool {
        let f = self.root(id).find(id).filter(|d| d.is("drawing")).and_then(frame).and_then(figure);
        f.filter(|f| f.is("pic") || f.is("wsp")).and_then(|f| f.child("spPr")).is_some_and(|s| s.child("xfrm").is_some() && !s.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(|p| ooxml::shapes::is_line(p.as_ref())))
    }
    /// Turns an object over its centre to these degrees, clockwise.
    pub fn turn_object(&mut self, sel: Selection, id: u32, degrees: f32) -> R<Selection> {
        if !self.can_turn(id) || !degrees.is_finite() {
            return Err("ese objeto no se puede cambiar aquí".into());
        }
        let turn = (degrees.rem_euclid(360.) * 60_000.).round() as u32 % 21_600_000;
        self.with_drawing(sel, id, |_, d| {
            let x = frame_mut(d).and_then(figure_mut).and_then(sppr_mut).and_then(|s| s.child_mut("xfrm")).ok_or("ese objeto no se puede cambiar aquí")?;
            if turn == 0 {
                x.remove_attr("rot");
            } else {
                x.set_attr("rot", &turn.to_string());
            }
            Ok(())
        })
    }
    /// Another picture in the place of one: as wide as it was, with its own proportion.
    pub fn replace_picture(&mut self, sel: Selection, id: u32, data: Vec<u8>, ext: &str, (w, h): (u32, u32)) -> R<Selection> {
        let before = self.object_info(id).ok_or("ese objeto no se puede cambiar aquí")?;
        self.as_one(|e| {
            e.change_image(sel, id, data, ext, false)?;
            e.with_drawing(sel, id, |_, d| {
                let m = frame_mut(d).ok_or("dibujo no válido")?;
                let height = (before.width * h.max(1) as f32 / w.max(1) as f32).clamp(2., 4000.);
                if let Some(x) = m.child_mut("extent") {
                    x.set_attr("cy", &emu(height));
                }
                let f = figure_mut(m).ok_or("dibujo no válido")?;
                if let Some(x) = sppr_mut(f).and_then(|s| s.child_mut("xfrm")).and_then(|x| x.child_mut("ext")) {
                    x.set_attr("cy", &emu(height));
                }
                if let Some(b) = f.child_mut("blipFill") {
                    // The crop was that of the old one.
                    b.remove("srcRect");
                }
                Ok(())
            })
        })
    }
    /// The style takes the look of the selection: what was changed by hand goes into it.
    pub fn update_style(&mut self, sel: Selection, id: &str) -> R<Selection> {
        let id = if id.starts_with('+') { self.style_id(id)? } else { id.to_string() };
        let (a, b) = self.reach(sel);
        let (_, _, para) = self.place(a.p)?;
        let f = self.fonts(a.p);
        let i = if a == b { a.i.max(1) } else { a.i + 1 };
        let mut rpr = format_at(&para, &f, i);
        if let Some(r) = &mut rpr {
            for k in ["rStyle", "lang", "noProof", "rPrChange", "ins", "del", "moveFrom", "moveTo", "webHidden", "vanish", "specVanish", "rtl", "cs"] {
                r.remove(k);
            }
        }
        let ppr = para.child("pPr").cloned().map(|mut q| {
            for k in ["pStyle", "numPr", "sectPr", "rPr", "pPrChange", "framePr", "cnfStyle", "divId", "pageBreakBefore"] {
                q.remove(k);
            }
            q
        });
        self.step(sel, false, |e| {
            let (part, root, k, mut s) = e.style_elem(&id)?;
            let character = s.attr("type").as_deref() == Some("character");
            let default = matches!(s.attr("default").as_deref(), Some("1" | "true"));
            let parts = [("rPr", rpr, R_ORDER), ("pPr", ppr.filter(|_| !character), PPR_ORDER)];
            let mut taken: Vec<String> = vec![];
            for (n, new, order) in parts {
                let Some(new) = new else { continue };
                let new = e.styles_xml(part, &format!("<w:{n}>{}</w:{n}>", interior_w(&new)));
                let mut x = s.child(n).cloned().unwrap_or_else(|| e.styles_xml(part, &format!("<w:{n}/>")));
                for y in new.elems() {
                    // Attributes that are not said here (a space after, one side of the indent) stay.
                    let mut y = e.tree.copy(y);
                    if matches!(y.local(), "spacing" | "ind" | "rFonts") {
                        if let Some(old) = x.child(y.local()) {
                            let mut both = old.clone();
                            y.attributes().iter().for_each(|(k, v)| both.set_attr(k, v));
                            y = both;
                        }
                    }
                    taken.push(y.local().to_string());
                    let name = y.local().to_string();
                    x.remove(&name);
                    insert(&mut x, y, order);
                }
                s.remove(n);
                insert(&mut s, x, STYLE_ORDER);
            }
            if taken.is_empty() {
                return Ok(sel);
            }
            e.subst(root, k, 1, vec![Child::E(s)]);
            // What the style already says is no longer said by hand.
            for p in e.spans((a, b)) {
                let (pp, i, mut x) = e.place(p)?;
                let own = x.child("pPr").and_then(|q| q.child("pStyle")).and_then(|v| v.attr("val"));
                let own = !character && own.map_or(default, |v| v == id);
                if own {
                    if let Some(q) = x.child_mut("pPr") {
                        q.children.retain(|h| !matches!(h, Child::E(y) if taken.iter().any(|t| t == y.local())));
                    }
                }
                x.walk_mut(&mut |r| {
                    if let Some(k) = r.child_mut("rPr").filter(|_| character || own) {
                        if character && k.child("rStyle").and_then(|v| v.attr("val")).as_deref() != Some(id.as_str()) {
                            return;
                        }
                        k.children.retain(|h| !matches!(h, Child::E(y) if taken.iter().any(|t| t == y.local())));
                    }
                });
                e.set_paragraph(pp, i, x);
            }
            e.pending.all = true;
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::objects::{from_emu, ANCHOR_ORDER};
    use super::*;

    fn shapes(n: usize) -> (Editor, Vec<u32>) {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "texto", &[]).unwrap();
        for i in 0..n {
            let s = (e.start(), e.start());
            e.insert_shape(s, &NewShape { kind: ShapeKind::Rectangle, fill: Some(i as u32 + 1), shape_outline: None, text: String::new(), width: 50., height: 50., x: Some(100.), y: 0. }).unwrap();
        }
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
        v.sort_by_key(|d| e.object_info(*d).unwrap().fill);
        (e, v)
    }
    fn order(e: &Editor, id: u32) -> Vec<u32> {
        e.stack(id).unwrap().iter().map(|x| e.object_info(x.0).unwrap().fill.unwrap()).collect()
    }
    /// What `wp:effectExtent` says, in points and rounded, after making the shape 200 × 50.
    fn effect_after(turn: &str, effect: &str) -> Option<[i32; 4]> {
        let (mut e, v) = shapes(1);
        let s = (e.start(), e.start());
        e.object_size(s, v[0], 100., 50.).unwrap();
        let read = |e: &Editor| {
            let x = frame(e.tree.root.find(v[0]).unwrap()).unwrap().child("effectExtent").cloned()?;
            Some(["l", "t", "r", "b"].map(|k| from_emu(&x, k).round() as i32))
        };
        let effect = (!effect.is_empty()).then(|| e.tree.from_text(effect));
        let m = frame_mut(e.tree.root.find_mut(v[0]).unwrap()).unwrap();
        m.remove("effectExtent");
        if let Some(x) = effect {
            insert(m, x, ANCHOR_ORDER);
        }
        figure_mut(m).and_then(sppr_mut).unwrap().child_mut("xfrm").unwrap().set_attr("rot", turn);
        // What does not change its box does not touch it.
        let had = read(&e);
        e.object_fill(s, v[0], Some(7)).unwrap();
        e.flip_object(s, v[0], false).unwrap();
        assert_eq!(read(&e), had);
        e.object_size(s, v[0], 200., 50.).unwrap();
        let now = read(&e);
        e.undo(false).unwrap();
        assert_eq!(read(&e), had);
        now
    }
    #[test]
    fn what_sticks_out_of_a_turned_object_follows_its_size() {
        let of = |v: [f32; 4]| format!("<wp:effectExtent l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", emu(v[0]), emu(v[1]), emu(v[2]), emu(v[3]));
        // Standing: nothing sticks out of the box on its side; measured from the other, half of what is left.
        assert_eq!(effect_after("5400000", ""), Some([0; 4]));
        assert_eq!(effect_after("5400000", &of([0., 25., 0., 25.])), Some([0, 75, 0, 75]));
        // Half a quarter: 177 across and down.
        assert_eq!(effect_after("2700000", &of([28., 3., 28., 3.])), Some([63, 0, 63, 0]));
        assert_eq!(effect_after("2700000", &of([3., 28., 3., 28.])), Some([0, 63, 0, 63]));
        // The shadow it had stays.
        assert_eq!(effect_after("1800000", &of([5.8, 21.7, 15.8, 31.7])), Some([0, 47, 10, 57]));
        // One that is not turned is left as it is.
        assert_eq!(effect_after("0", &of([1., 2., 3., 4.])), Some([1, 2, 3, 4]));
        assert_eq!(effect_after("0", ""), None);
        // Nonsense does not grow.
        let v = effect_after("2700000", "<wp:effectExtent l=\"-99999999999\" t=\"1e30\" r=\"x\" b=\"NaN\"/>").unwrap();
        assert!(v.iter().all(|x| (0..=600).contains(x)), "{v:?}");
    }
    #[test]
    fn one_over_another() {
        let (mut e, v) = shapes(4);
        let s = (e.start(), e.start());
        assert_eq!(order(&e, v[0]), [1, 2, 3, 4]);
        for (id, to, now) in [(v[0], Depth::Front, [2, 3, 4, 1]), (v[3], Depth::Back, [4, 2, 3, 1]), (v[2], Depth::Backward, [4, 3, 2, 1]), (v[3], Depth::Forward, [3, 4, 2, 1])] {
            e.object_depth(s, id, to).unwrap();
            assert_eq!(order(&e, v[0]), now, "{to:?}");
        }
        // The model says the same, and the file too.
        let again = Editor::new(e.bytes().unwrap()).unwrap();
        let mut depths = vec![];
        crate::paragraphs(&again.doc.sections[0].blocks, &mut |p| {
            for c in &p.chunks {
                if let RunContent::Object(o) = &c.content {
                    depths.push(o.anchor.as_ref().unwrap().depth);
                }
            }
        });
        depths.sort();
        depths.dedup();
        assert_eq!(depths.len(), 4);
        for _ in 0..4 {
            e.undo(false).unwrap();
        }
        assert_eq!(order(&e, v[0]), [1, 2, 3, 4]);
        // LibreOffice starts at 0: there is no room under it and the others go up.
        for (i, d) in v.iter().enumerate() {
            frame_mut(e.tree.root.find_mut(*d).unwrap()).unwrap().set_attr("relativeHeight", &i.to_string());
        }
        e.object_depth(s, v[3], Depth::Back).unwrap();
        assert_eq!(order(&e, v[0]), [4, 1, 2, 3]);
        e.wrap(s, v[1], Wrapper::Inline).unwrap();
        assert!(e.object_depth(s, v[1], Depth::Back).is_err());
    }
    #[test]
    fn turned_over_and_replaced() {
        let (mut e, v) = shapes(1);
        let s = (e.start(), e.start());
        let flip = |e: &Editor| {
            let mut f = None;
            crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| {
                p.chunks.iter().for_each(|c| if let RunContent::Object(o) = &c.content { if let Drawing::Art(a) = &o.drawing { f = Some(a.flip) } })
            });
            f
        };
        assert_eq!(flip(&e), None);
        e.flip_object(s, v[0], false).unwrap();
        assert_eq!(flip(&e), Some((true, false)));
        e.flip_object(s, v[0], false).unwrap();
        assert_eq!(flip(&e), None);
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        e.insert_image(s, vec![1, 2, 3], "png", 200, 100).unwrap();
        let id = e.object_at(e.start()).unwrap();
        e.crop_object(s, id, [0.1, 0., 0.1, 0.]).unwrap();
        let w = e.object_info(id).unwrap().width;
        e.replace_picture(s, id, vec![9; 5], "jpeg", (50, 100)).unwrap();
        let i = e.object_info(id).unwrap();
        assert_eq!((i.width, i.height, i.clip), (w, w * 2., [0.; 4]));
        assert_eq!(e.image_data(id).unwrap(), (vec![9; 5], "jpeg".to_string()));
        e.undo(false).unwrap();
        assert!(e.object_info(id).unwrap().clip[0] > 0.09);
    }
    #[test]
    fn style_from_the_text() {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "uno", &[]).unwrap();
        let end = e.final_();
        let s = e.split((end, end)).unwrap();
        e.write(s, "dos", &[]).unwrap();
        let all = (e.start(), e.final_());
        e.paragraphs_with(all, &ParaFormat::Style("+heading 1".into())).unwrap();
        let id = e.paragraph(all.0.p).unwrap().prop.style.clone();
        let one = (all.0, TextPos { i: 3, ..all.0 });
        e.format_value(one, &[CharFormat::Size(33.), CharFormat::Italic(true)]).unwrap();
        e.paragraphs_with(one, &ParaFormat::Align(Align::Center)).unwrap();
        e.update_style(one, &id).unwrap();
        // The other one follows, and nothing is left by hand.
        let p = e.paragraph(all.1.p).unwrap();
        assert_eq!((p.chunks[0].prop.size, p.chunks[0].prop.italic, p.prop.align), (33., true, Align::Center));
        let x = e.root(one.0.p).find(one.0.p).unwrap();
        assert!(x.child("pPr").unwrap().child("jc").is_none());
        assert_eq!(x.child("r").and_then(|r| r.child("rPr")).map_or(0, |k| k.elems().count()), 0);
        e.undo(false).unwrap();
        assert_ne!(e.paragraph(all.1.p).unwrap().chunks[0].prop.size, 33.);
    }
    #[test]
    fn language_and_comments() {
        let mut e = Editor::blank();
        let s = e.start();
        let (_, s) = e.write((s, s), "good morning", &[]).unwrap();
        let word = (e.start(), TextPos { i: 4, ..s });
        let lang = |e: &Editor| e.paragraph(s.p).unwrap().chunks[0].prop.lang;
        e.format_value(word, &[CharFormat::Language("en-GB".into())]).unwrap();
        assert_eq!(crate::lang::name(lang(&e)).as_deref(), Some("en-GB"));
        e.format_value(word, &[CharFormat::Language("zxx".into())]).unwrap();
        assert_eq!(lang(&e), crate::lang::NO_PROOFING);
        e.format_value(word, &[CharFormat::Language(String::new())]).unwrap();
        assert_ne!(lang(&e), crate::lang::NO_PROOFING);
        e.set_comment(word, "a").unwrap();
        e.reply(word, 0, "b").unwrap();
        e.set_comment((s, s), "c").unwrap();
        assert_eq!(e.doc.comments.len(), 3);
        e.delete_all_comments(word).unwrap();
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!((e.doc.comments.len(), again.doc.comments.len(), again.logical(again.start().p).as_str()), (0, 0, "good morning"));
        assert!(again.delete_all_comments((again.start(), again.start())).is_err());
        e.undo(false).unwrap();
        assert_eq!(e.doc.comments.len(), 3);
    }
}
