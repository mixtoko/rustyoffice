//! Writing in the text of a shape of a sheet. It is taken out of the drawing, changed there as many
//! times as there are keys, and put back at once when it is left.
use crate::edit::{err, Editor, R};
use crate::objects::anchor;
use crate::shapes::Shape;
use crate::Workbook;
use ooxml::text_edit as text;
use ooxml::theme::Theme;
use ooxml::tree::{insert, Child, Elem, Tree};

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
            if e.is("AlternateContent") {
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

impl Editor {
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
        let x = anchor(&mut t, o.n).and_then(|e| e.elems().find(|e| is_drawn(e))).ok_or(BAD)?;
        let sp = shape(x, member, size_of(h, o)).and_then(|id| x.find(id)).ok_or(BAD)?.clone();
        t.root = body_of(&mut t, &sp, &l.styles.theme).ok_or(BAD)?;
        Ok(t)
    }
    /// Puts back what `take_text` gave, as one step.
    pub fn put_text(&mut self, l: &mut Workbook, i: usize, k: usize, member: usize, body: &Elem) -> R<()> {
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                s.touch_drawing(l, i, |t, h| {
                    let o = h.objects.get(k).filter(|o| !o.art).ok_or(BAD)?;
                    let size = size_of(h, o);
                    let x = anchor(t, o.n).and_then(|e| e.elems_mut().find(|e| is_drawn(e))).ok_or(BAD)?;
                    let sp = shape(x, member, size).and_then(|id| x.find_mut(id)).ok_or(BAD)?;
                    match sp.child_mut("txBody") {
                        Some(b) => *b = body.clone(),
                        None => insert(sp, body.clone(), ORDER),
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
        e.put_text(l, 0, k, member, &b).unwrap();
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
}
