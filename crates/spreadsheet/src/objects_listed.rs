//! The objects over the cells as a list: which ones there are, what they are called, and hiding them.
use crate::edit::{Editor, R};
use crate::objects::anchor;
use crate::Workbook;
use ooxml::listed::{self, Object, ObjectKind};
use ooxml::tree::{Elem, Tree};

/// Characters of a name, as in Excel's own box.
const MAX_NAME: usize = 250;

/// The ways an object is written in: only one, or the one of now and the one of before.
fn ways(a: &Elem) -> impl Iterator<Item = &Elem> {
    let both = a.elems().filter(|e| e.is("AlternateContent")).flat_map(|e| e.elems()).flat_map(|w| w.elems());
    a.elems().chain(both).filter(|e| names(e).is_some())
}
fn names(e: &Elem) -> Option<&Elem> {
    e.elems().find(|n| n.local().starts_with("nv"))?.child("cNvPr")
}
/// What names an object, in every way it is written in.
fn each_name(a: &mut Elem, change: &mut dyn FnMut(&mut Elem)) {
    for e in a.elems_mut() {
        if e.is("AlternateContent") {
            e.elems_mut().for_each(|w| each_name(w, change));
        } else if let Some(c) = e.elems_mut().find(|n| n.local().starts_with("nv")).and_then(|n| n.child_mut("cNvPr")) {
            change(c);
        }
    }
}

impl Editor {
    /// The objects of a sheet, the one in front first. The number of each is its place in `Sheet::objects`.
    pub fn listed(&mut self, l: &Workbook, i: usize) -> Vec<Object> {
        let Some(h) = l.sheets.get(i).filter(|h| !h.objects.is_empty()).cloned() else { return vec![] };
        self.package.refresh();
        let tree = self.drawing(i).and_then(|d| Tree::read(&self.package.part(&d).ok()?).ok());
        let anchors: Vec<&Elem> = tree.iter().flat_map(|t| t.root.elems()).collect();
        let one = |(k, o): (usize, &crate::Object)| {
            let x = anchors.get(o.n).and_then(|a| ways(a).next());
            Object {
                id: k as u32,
                name: x.and_then(names).and_then(|c| c.attr("name")).unwrap_or_default(),
                text: x.map(listed::start_of_text).unwrap_or_default(),
                kind: match &o.content {
                    crate::Content::Chart(_) => ObjectKind::Chart,
                    _ => x.map_or(ObjectKind::Other, listed::kind_of),
                },
                hidden: o.hidden,
            }
        };
        h.objects.iter().enumerate().rev().map(one).collect()
    }
    /// Hides objects, or shows them again, in one step. What is hidden stays where it was.
    pub fn hide_items(&mut self, l: &mut Workbook, i: usize, items: &[usize], on: bool) -> R<()> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let which: Vec<usize> = items.iter().copied().filter(|k| h.objects.get(*k).is_some_and(|o| o.hidden != on)).collect();
        if which.is_empty() {
            return Ok(());
        }
        self.touch_drawing(l, i, |t, h| {
            for k in which {
                each_name(anchor(t, h.objects[k].n).ok_or("este objeto no se puede cambiar")?, &mut |c| listed::hide(c, on));
                h.objects[k].hidden = on;
            }
            Ok(())
        })
    }
    pub fn rename_item(&mut self, l: &mut Workbook, i: usize, k: usize, name: &str) -> R<()> {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
        self.touch_object(l, i, k, |t, n, _| {
            let mut some = false;
            each_name(anchor(t, n)?, &mut |c| {
                c.set_attr("name", &name);
                some = true;
            });
            some.then_some(())
        })
    }
}

#[cfg(test)]
#[path = "objects_listed_tests.rs"]
mod tests;
