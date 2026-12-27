//! The objects of a page as a list: what each one is, hiding them and what they are called.
use super::object_tools::depth_of;
use super::objects::{figure, frame, frame_mut};
use super::*;
use ooxml::listed::{self, Object, ObjectKind};

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub what: Object,
    /// Only what floats can be hidden, and goes over others.
    pub floats: bool,
    /// Behind the text.
    pub behind: bool,
}

impl Editor {
    /// What these objects are, the one in front first: those over the text, those in it as they are
    /// read, and those behind it. `ids` comes as they are drawn.
    pub fn objects_listed(&self, ids: &[u32]) -> Vec<Listed> {
        let mut v: Vec<((u8, u32), Listed)> = vec![];
        for (at, id) in ids.iter().enumerate().rev() {
            let Some(d) = self.drawing(*id) else { continue };
            let Some(m) = frame(&d) else { continue };
            let (floats, behind) = (m.is("anchor") && self.root(*id).find(*id).is_some_and(|x| x.is("drawing")), listed::is_on(m.attr("behindDoc")));
            let (names, f) = (m.child("docPr"), figure(m));
            let what = Object {
                id: *id,
                name: names.and_then(|n| n.attr("name")).unwrap_or_default(),
                text: f.map(listed::start_of_text).unwrap_or_default(),
                kind: f.map_or(ObjectKind::Other, listed::kind_of),
                hidden: floats && listed::is_hidden(names),
            };
            let place = match (floats, behind) {
                (true, false) => (0, u32::MAX - depth_of(m)),
                (false, _) => (1, at as u32),
                (true, true) => (2, u32::MAX - depth_of(m)),
            };
            v.push((place, Listed { what, floats, behind: floats && behind }));
        }
        v.light_sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    }
    /// The objects that hang from a paragraph and are hidden: they are on no page.
    pub fn hidden_in(&self, p: u32) -> Vec<u32> {
        let Some(q) = self.paragraph(p) else { return vec![] };
        let (mut v, mut i) = (vec![], 0);
        for t in &q.chunks {
            if matches!(&t.content, RunContent::Object(o) if matches!(o.drawing, Drawing::Hidden)) {
                v.extend(self.object_at(TextPos { p, i }));
            }
            i += t.content.len() as u32;
        }
        v
    }
    /// Hides objects that float, or shows them again, in one step. They stay where they were.
    pub fn hide_objects(&mut self, sel: Selection, ids: &[u32], on: bool) -> R<Selection> {
        let which: Vec<u32> = self.objects_listed(ids).into_iter().filter(|x| x.floats && x.what.hidden != on).map(|x| x.what.id).collect();
        if which.is_empty() {
            return Ok(sel);
        }
        self.as_one(|e| {
            for id in which {
                e.with_drawing(sel, id, |_, d| {
                    listed::hide(frame_mut(d).and_then(|m| m.child_mut("docPr")).ok_or("dibujo no válido")?, on);
                    Ok(())
                })?;
            }
            Ok(sel)
        })
    }
    pub fn rename_object(&mut self, sel: Selection, id: u32, name: &str) -> R<Selection> {
        let text = self.alt_text(id).unwrap_or_default();
        self.describe_object(sel, id, Some(name), &text)
    }
}

#[cfg(test)]
#[path = "object_list_tests.rs"]
mod tests;
