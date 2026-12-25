//! Diagrams of `ooxml::diagram` on a slide: put, changed, and made from the list of a text box.
use super::*;
use ooxml::diagram::{in_order, paragraphs, read, Diagram, Item, Place};
use ooxml::theme::Theme;

impl Editor {
    /// The diagram a group was made as, with the texts it has now.
    pub fn diagram(&mut self, i: usize, id: u32) -> Option<Diagram> {
        let t = scoped(&self.xml(i).ok()?.0)?;
        read(t.elems().find(|e| e.id == id && e.is("grpSp"))?)
    }
    /// What a shape with text says, a line for each paragraph with its level.
    pub fn list_of(&mut self, i: usize, id: u32) -> Option<Vec<Item>> {
        let t = scoped(&self.xml(i).ok()?.0)?;
        let body = t.elems().find(|e| e.id == id && e.is("sp"))?.child("txBody")?;
        let mut texts = vec![];
        paragraphs(body, &mut texts);
        let level = |p: &Elem| p.child("pPr").and_then(|p| p.attr("lvl")).and_then(|v| v.parse().ok()).unwrap_or(0);
        let items = body.elems().filter(|e| e.is("p")).zip(texts).map(|(p, s)| Item { level: level(p), text: s.split_whitespace().collect::<Vec<_>>().join(" ") });
        Some(in_order(items.filter(|i| !i.text.is_empty()).collect())).filter(|v| !v.is_empty())
    }
    /// Puts a diagram in a box of slide `i`, in the place of the shape `old` if there is one. `with`: the colours
    /// themselves, instead of those of the theme of the slide. The letters are no larger than `most`. Returns it and the size of its letters.
    pub fn put_diagram(&mut self, i: usize, old: Option<u32>, d: &Diagram, c: [f32; 4], most: f32, f: &mut Fonts, with: Option<&Theme>) -> R<(u32, f32)> {
        d.check()?;
        if let Some(old) = old {
            self.free(i, &[old])?;
        }
        let own = if with.is_none() { Some(self.chart_theme(i, f)?) } else { None };
        let theme = with.or(own.as_ref()).ok_or("no se puede editar")?;
        let faces = [false, true].map(|bold| f.find(&theme.minor, bold, false));
        let drawn = d.lay_out((c[2], c[3]), most, &mut |s, bold| f.width(&faces[bold as usize], s));
        if drawn.letter() == 0. {
            return Err("los textos no caben en el diagrama".into());
        }
        let make = |p: &str, a: &str, n: u32| drawn.xml(Place::Slide { p, a }, (c[0], c[1]), n, &ooxml::numbered(d.kind.title(), n), theme, with.is_some()).0;
        let Some(old) = old else { return Ok((self.put(i, |p, a, _, n| make(p, a, n))?, drawn.letter())) };
        let id = self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            let pa = prefix(&mut x.0.root, A, "a");
            let n = next_cnv(&x.0.root);
            let mut new = x.0.from_text(&make(&pp, &pa, n));
            let id = new.id;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.id == old)).ok_or("esa forma ya no está")?;
            let mut removed = crate::animation::ids_of(t, &[old]);
            let Child::E(was) = &t.children[k] else { return Err("esa forma ya no está".into()) };
            if was.is("grpSp") {
                // The same one with other texts: its number, that the effects know it by, its name and its turn.
                keep(was, &mut new, "nvGrpSpPr", "cNvPr", &["id", "name", "title", "hidden"]);
                keep(was, &mut new, "grpSpPr", "xfrm", &["rot", "flipH", "flipV"]);
                if let Some(n) = stroke::cnv(was) {
                    removed.remove(&n.to_string());
                }
            }
            t.children[k] = Child::E(new);
            crate::animation::prune(&mut x.0.root, &removed);
            stroke::reconnect(&mut x.0);
            Ok(id)
        })?;
        Ok((id, drawn.letter()))
    }
}
fn keep(was: &Elem, new: &mut Elem, parent: &str, name: &str, attributes: &[&str]) {
    let Some(from) = was.child(parent).and_then(|p| p.child(name)) else { return };
    let Some(to) = new.child_mut(parent).and_then(|p| p.child_mut(name)) else { return };
    for a in attributes {
        if let Some(v) = from.attr(a) {
            to.set_attr(a, &v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::diagram::{from_lines, to_lines, Kind};

    const TEXTS: &str = "Plan\n    Think\nDo\nCheck\n    Look\n        Well";
    const BOX: [f32; 4] = [100., 80., 600., 320.];
    fn diagram(kind: Kind, s: &str) -> Diagram {
        Diagram { kind, items: from_lines(s) }
    }
    #[test]
    fn each_kind_goes_in_and_comes_back_from_the_file() {
        let mut f = Fonts::default();
        for kind in Kind::ALL {
            let mut e = Editor::blank();
            let before = e.current_version();
            let d = diagram(kind, TEXTS);
            let (id, letter) = e.put_diagram(0, None, &d, BOX, 28., &mut f, None).unwrap();
            assert!(letter >= 10., "{kind:?} {letter}");
            assert_eq!(e.diagram(0, id), Some(d.clone()));
            let b = e.bytes().unwrap();
            testdir::package::check("a diagram", &b);
            let mut r = Editor::new(b).unwrap();
            let v = r.draw(0, &mut f).unwrap().1;
            let s = v.last().unwrap();
            assert!(s.bbox.iter().zip(BOX).all(|(a, b)| (a - b).abs() < 0.1), "{:?}", s.bbox);
            assert_eq!(r.diagram(0, s.id), Some(d));
            let said = r.labels(0, s.id).unwrap();
            assert!(said[2].starts_with("Plan; Think; Do") && !said[0].is_empty(), "{said:?}");
            assert!(e.undo(false) && e.current_version() == before);
        }
    }
    #[test]
    fn the_lines_follow_the_shapes_they_are_glued_to() {
        let mut f = Fonts::default();
        let mut e = Editor::blank();
        let (id, _) = e.put_diagram(0, None, &diagram(Kind::Process, "One\nTwo\nThree"), BOX, 28., &mut f, None).unwrap();
        let ids = e.ungroup(0, id).unwrap();
        let v = e.draw(0, &mut f).unwrap().1;
        let at = |v: &[ShapeView], id: u32| v.iter().find(|s| s.id == id).unwrap().bbox;
        // The first one is what makes the group as large as its box.
        let (line, one) = (ids[1], ids[3]);
        assert!(e.joins(0, line).iter().all(Option::is_some));
        let (was, mut c) = (at(&v, line), at(&v, one));
        c[1] += 100.;
        e.set_boxes(0, &[(one, c)]).unwrap();
        let v = e.draw(0, &mut f).unwrap().1;
        assert!(at(&v, line)[3] > was[3] + 90., "{:?} {was:?}", at(&v, line));
    }
    #[test]
    fn a_list_becomes_a_diagram_in_its_place() {
        let mut f = Fonts::default();
        let mut e = Editor::blank();
        let text = e.insert_text_box(0, [50., 60., 300., 200.]).unwrap();
        let (zero, end) = (BodyPos::default(), BodyPos::default());
        let v = e.draw(0, &mut f).unwrap().1;
        let body = v.iter().find(|s| s.id == text).unwrap().text.as_ref().unwrap().body;
        let (body, _) = e.write(0, text, body, zero, end, "Boss\nOne\n\nTwo", &[]).unwrap();
        e.paragraphs(0, text, body, 1, 3, ParaFormat::Level(1), &[]).unwrap();
        let front = e.insert_shape(0, 0, [400., 60., 50., 50.]).unwrap();
        e.close_group();
        let list = e.list_of(0, text).unwrap();
        assert_eq!(to_lines(&list), "Boss\n    One\n    Two");
        assert_eq!(e.list_of(0, front), None);
        let steps = e.undo_steps();
        let d = Diagram { kind: Kind::Hierarchy, items: list };
        let (id, _) = e.put_diagram(0, Some(text), &d, [50., 60., 300., 200.], 28., &mut f, None).unwrap();
        let v = e.draw(0, &mut f).unwrap().1;
        let place = |id: u32| v.iter().position(|s| s.id == id);
        assert!(place(text).is_none() && place(id) < place(front));
        // The same one with other texts goes on having its name and its number.
        let before = e.labels(0, id).unwrap();
        let more = diagram(Kind::Cycle, "A\nB\nC\nD");
        let (other, _) = e.put_diagram(0, Some(id), &more, [50., 60., 300., 200.], 28., &mut f, None).unwrap();
        assert_eq!(e.diagram(0, other), Some(more));
        assert_eq!(e.labels(0, other).unwrap()[0], before[0]);
        testdir::package::check("a diagram changed", &e.bytes().unwrap());
        assert!(e.undo_steps() == steps + 2 && e.undo(false) && e.undo(false));
        assert!(e.list_of(0, text).is_some());
    }
    #[test]
    fn what_cannot_be() {
        let (mut f, mut e) = (Fonts::default(), Editor::blank());
        let steps = e.undo_steps();
        assert!(e.put_diagram(0, None, &diagram(Kind::List, ""), BOX, 28., &mut f, None).is_err());
        assert!(e.put_diagram(0, Some(9999), &diagram(Kind::List, "x"), BOX, 28., &mut f, None).is_err());
        assert_eq!(e.undo_steps(), steps);
    }
}
