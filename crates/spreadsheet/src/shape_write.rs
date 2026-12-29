//! Writing in the text of a shape of a sheet. It is taken out of the drawing, changed there as many
//! times as there are keys, and put back at once when it is left.
use crate::edit::{err, Editor, R};
use crate::equations::{held, held_mut};
use crate::objects::anchor;
use crate::shapes::Shape;
use crate::Workbook;
use ooxml::text_edit as text;
use ooxml::theme::Theme;
use ooxml::tree::{insert, Child, Elem, Tree};
use std::collections::HashMap;
use std::sync::Arc;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const ORDER: &[&str] = &["nvSpPr", "spPr", "style", "txBody", "extLst"];
pub(crate) const BAD: &str = "este objeto no se puede cambiar";

pub(crate) fn is_drawn(e: &Elem) -> bool {
    e.is("sp") || e.is("grpSp")
}
/// The shape itself or, in a group, all that it has, with nothing for what is not a shape. They are the
/// same that were read: those of a group of that size.
pub(crate) fn places(x: &Elem, size: (f32, f32)) -> Vec<Option<u32>> {
    if x.is("grpSp") {
        // One that is there in two ways would say two things.
        let mut twice = std::collections::HashSet::new();
        x.walk(&mut |e| {
            if e.is("AlternateContent") && ooxml::math_run::in_pair(e).is_none() {
                e.walk(&mut |y| if y.is("sp") { twice.extend([y.id]) });
            }
        });
        return ooxml::smartart::members(&x.to_node(), size, false).iter().map(|m| (m.1.is("sp") && !twice.contains(&m.1.id)).then_some(m.1.id)).collect();
    }
    vec![x.is("sp").then_some(x.id)]
}
fn shape(x: &Elem, member: usize, size: (f32, f32)) -> Option<u32> {
    places(x, size).get(member).copied().flatten()
}
pub(crate) fn size_of(h: &crate::Sheet, o: &crate::Object) -> (f32, f32) {
    let [_, _, w, t] = crate::objects::bbox(h, &o.anchor);
    (w as f32, t as f32)
}
/// What a shape without text has for it: at least a paragraph.
fn body_of(t: &mut Tree, sp: &Elem, theme: &Theme) -> Option<Elem> {
    let mut tx = match sp.child("txBody") {
        Some(b) => b.clone(),
        None => {
            let s = Shape::read(&sp.to_node(), theme);
            if s.line {
                return None;
            }
            t.from_text(&s.body())
        }
    };
    if text::para_count(&tx) == 0 {
        let pre = text::pre(&tx);
        let p = t.new(&if pre.is_empty() { "p".to_string() } else { format!("{pre}:p") });
        tx.children.push(Child::E(p));
    }
    Some(tx)
}

/// What says where the links of a text lead.
fn each_link(x: &mut Elem, f: &mut dyn FnMut(&mut Elem)) {
    x.walk_mut(&mut |e| {
        if e.is("rPr") || e.is("endParaRPr") {
            e.elems_mut().filter(|h| h.is("hlinkClick")).for_each(&mut *f);
        }
    });
}
/// Gives other numbers to the links of a text; those without one are taken away.
pub fn renumber_links(x: &mut Elem, new: &mut dyn FnMut(&str) -> Option<String>) {
    x.walk_mut(&mut |e| {
        if e.is("rPr") || e.is("endParaRPr") {
            e.remove("hlinkMouseOver");
            e.children.retain_mut(|c| match c {
                Child::E(h) if h.is("hlinkClick") => match h.attr("id").and_then(|id| new(&id)) {
                    Some(id) => {
                        set_number(h, &id);
                        true
                    }
                    None => false,
                },
                _ => true,
            });
        }
    });
}
fn set_number(h: &mut Elem, id: &str) {
    let old: Vec<String> = h.list().into_iter().map(|a| a.0.to_string()).filter(|k| k.ends_with(":id") || k == "id").collect();
    old.iter().for_each(|k| h.remove_attr(k));
    // Not all the drawings declare it.
    h.set_attr("xmlns:r", REL);
    h.set_attr("r:id", id);
}

impl Editor {
    /// Puts in the drawing of a sheet the new links of a text.
    fn link_text(&mut self, i: usize, body: &mut Elem, links: &[(String, Arc<str>)]) -> R<()> {
        let mut used = vec![];
        each_link(body, &mut |h| used.extend(h.attr("id").filter(|id| links.iter().any(|l| l.0 == *id) && !used.contains(id))));
        if used.is_empty() {
            return Ok(());
        }
        let drawing = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.package.refresh();
        let had = self.package.relationships(&drawing);
        let mut new = HashMap::new();
        for (id, to) in links.iter().filter(|l| used.contains(&l.0)) {
            // One that the file already has stays, whatever it is; only another one has to be of those that can be put.
            let same = |r: &ooxml::Relationship| r.kind == "hyperlink" && r.target == **to && r.external != to.starts_with('#');
            let there = had.get(id).filter(|r| same(r)).map(|_| id.clone()).or_else(|| had.iter().find(|r| same(r.1)).map(|r| r.0.to_string()));
            let there = match there {
                Some(id) => id,
                None => self.link_of_drawing(&drawing, &ooxml::link::kept_target(to).ok_or("ese enlace no se puede poner")?)?,
            };
            new.insert(id.clone(), there);
        }
        each_link(body, &mut |h| {
            if let Some(id) = h.attr("id").and_then(|id| new.get(&id)) {
                set_number(h, id);
            }
        });
        Ok(())
    }
    /// The text of a shape, to be written in: a tree that begins at its `txBody`. In a group, that of
    /// `member`, by its place in `Content::Group`.
    pub fn take_text(&mut self, l: &Workbook, i: usize, k: usize, member: usize) -> R<Tree> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let o = h.objects.get(k).filter(|o| !o.art).ok_or(BAD)?;
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.package.refresh();
        let mut t = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let x = anchor(&mut t, o.n).and_then(|e| held(e, is_drawn)).ok_or(BAD)?;
        let mut sp = shape(x, member, size_of(h, o)).and_then(|id| x.find(id)).ok_or(BAD)?.clone();
        if let Some(s) = sp.attr("textlink").and_then(|c| l.said_by(i, &c)) {
            crate::linked_text::put(&mut sp, &s);
        }
        t.root = body_of(&mut t, &sp, &l.styles.theme).ok_or(BAD)?;
        Ok(t)
    }
    /// Puts back what `take_text` gave, as one step. `links`: where those that are new in it lead, by the
    /// number they have there.
    pub fn put_text(&mut self, l: &mut Workbook, i: usize, k: usize, member: usize, body: &Elem, links: &[(String, Arc<str>)]) -> R<()> {
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            let mut body = body.clone();
            s.link_text(i, &mut body, links)?;
            let was = s.take_text(l, i, k, member).ok().map(|t| crate::linked_text::text(&t.root));
            s.unrecorded(|s| {
                s.touch_drawing(l, i, |t, h| {
                    let o = h.objects.get(k).filter(|o| !o.art).ok_or(BAD)?;
                    let size = size_of(h, o);
                    let x = anchor(t, o.n).and_then(|e| held_mut(e, is_drawn)).ok_or(BAD)?;
                    let sp = shape(x, member, size).and_then(|id| x.find_mut(id)).ok_or(BAD)?;
                    let same = was.is_some_and(|w| w == crate::linked_text::text(&body));
                    match sp.child_mut("txBody") {
                        Some(b) => *b = body,
                        None => insert(sp, body, ORDER),
                    }
                    // What is written by hand would go as soon as another program looks at its cell.
                    if !same {
                        crate::linked_text::unlink(sp);
                    }
                    Ok(())
                })?;
                s.read_those_again(l, i, &[k])
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;
    use crate::Content;
    use text::BodyPos;

    fn type_in(e: &mut Editor, l: &mut Workbook, k: usize, member: usize, s: &str) {
        let mut t = e.take_text(l, 0, k, member).unwrap();
        let mut b = t.root.clone();
        let pre = text::pre(&b);
        text::write(&mut t, &mut b, BodyPos::default(), s, &[], &pre);
        e.put_text(l, 0, k, member, &b, &[]).unwrap();
    }
    fn drawing(e: &mut Editor, l: &Workbook) -> String {
        let b = e.bytes(l).unwrap();
        testdir::package::check("writing in shapes", &b);
        String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap()
    }

    #[test]
    fn one_step_and_only_that_text() {
        let (mut l, mut e) = workbook(&["1"]);
        for x in [0., 200.] {
            e.insert_shape(&mut l, 0, [x, 10., 150., 80.], &Shape { text: "Text".into(), ..Shape::new("rect") }).unwrap();
        }
        let before = drawing(&mut e, &l);
        // Taking it is not a change.
        let v = e.version();
        e.take_text(&l, 0, 1, 0).unwrap();
        assert_eq!((e.version(), drawing(&mut e, &l) == before), (v, true));
        type_in(&mut e, &mut l, 1, 0, "New ");
        let text = |l: &Workbook, k: usize| l.sheets[0].objects[k].content.with_text().unwrap().text.clone();
        assert_eq!((text(&l, 0).as_str(), text(&l, 1).as_str()), ("Text", "New Text"));
        assert_eq!(drawing(&mut e, &l), before.chars().rev().collect::<String>().replacen(&"Text".chars().rev().collect::<String>(), &"New Text".chars().rev().collect::<String>(), 1).chars().rev().collect::<String>());
        e.undo(&mut l, false);
        assert_eq!((text(&l, 1).as_str(), drawing(&mut e, &l) == before), ("Text", true));
    }
    #[test]
    fn inside_a_group_and_without_text() {
        let (mut l, mut e) = workbook(&["1"]);
        for x in [0., 200., 400.] {
            e.insert_shape(&mut l, 0, [x, 10., 150., 80.], &Shape::new("rect")).unwrap();
        }
        // One without any place for it.
        e.touch_object(&mut l, 0, 1, |t, n, _| anchor(t, n)?.elems_mut().find(|x| x.is("sp"))?.remove("txBody").then_some(())).unwrap();
        e.read_again(&mut l, 0, 1, 1).unwrap();
        let g = e.group_items(&mut l, 0, &[0, 1]).unwrap();
        type_in(&mut e, &mut l, g, 1, "Inside");
        let Content::Group(v) = &l.sheets[0].objects[g].content else { panic!() };
        let said: Vec<_> = v.iter().map(|m| m.1.with_text().unwrap().text.clone()).collect();
        assert_eq!(said, ["", "Inside"]);
        assert!(e.take_text(&l, 0, g, 2).is_err() && e.take_text(&l, 0, 9, 0).is_err());
        drawing(&mut e, &l);
    }
    /// A link that the file brought, of any kind, does not stop its text from being changed; a new one of that kind is not put.
    #[test]
    fn a_link_that_was_there_stays() {
        for to in ["tel:+34600000000", "ftp://example.org/a", "onenote:https://example.org", "https://example.org/a"] {
            let (mut l, mut e) = workbook(&["1"]);
            e.insert_shape(&mut l, 0, [0., 10., 150., 80.], &Shape { text: "Call".into(), ..Shape::new("rect") }).unwrap();
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let part = "xl/drawings/drawing1.xml";
            let x = String::from_utf8(q.part(part).unwrap()).unwrap();
            let a = x.find("<a:latin").unwrap();
            let end = a + x[a..].find("/>").unwrap() + 2;
            q.set(part, format!("{}<a:hlinkClick xmlns:r=\"{REL}\" r:id=\"rId7\"/>{}", &x[..end], &x[end..]).into_bytes());
            q.set("xl/drawings/_rels/drawing1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId7\" Type=\"{REL}/hyperlink\" Target=\"{to}\" TargetMode=\"External\"/></Relationships>").into_bytes());
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            let links = |l: &Workbook| l.sheets[0].objects[0].content.with_text().unwrap().written.as_ref().unwrap().links.clone();
            let was = links(&l);
            assert_eq!(&*was[0].1, to);
            let mut t = e.take_text(&l, 0, 0, 0).unwrap();
            let mut b = t.root.clone();
            let pre = text::pre(&b);
            text::write(&mut t, &mut b, BodyPos::default(), "New ", &[], &pre);
            e.put_text(&mut l, 0, 0, 0, &b, &was).unwrap();
            assert_eq!((links(&l), l.sheets[0].objects[0].content.with_text().unwrap().text.as_str()), (was.clone(), "New Call"));
            // Its fill is changed in the dialog, and its links go on leading there.
            let s = l.sheets[0].objects[0].content.with_text().unwrap().clone();
            e.change_shape(&mut l, 0, 0, &Shape { fill: Some(0x112233), ..s }).unwrap();
            assert_eq!(links(&l), was, "{to}");
            drawing(&mut e, &l);
            // Another one, that was not in the file.
            let mut b = e.take_text(&l, 0, 0, 0).unwrap().root;
            renumber_links(&mut b, &mut |_| Some("new0".into()));
            assert!(e.put_text(&mut l, 0, 0, 0, &b, &[("new0".into(), "tel:+34611111111".into())]).is_err());
            // With the number of one that is there, but leading somewhere else.
            let b = e.take_text(&l, 0, 0, 0).unwrap().root;
            assert!(e.put_text(&mut l, 0, 0, 0, &b, &[("rId7".into(), "tel:+34611111111".into())]).is_err());
        }
    }
}
