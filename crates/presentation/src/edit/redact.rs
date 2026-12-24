//! Putting, finding and removing redaction marks (`crate::redact`).
use super::*;
use crate::redact::{is_mark_name, COLOR, MARK};
use stroke::Xf;

/// Left, top, right and bottom, in points of the page.
type Area = [f32; 4];

fn named_mark(e: &Elem) -> bool {
    e.elems().find(|n| n.local().starts_with("nv")).and_then(|n| n.child("cNvPr")).and_then(|c| c.attr("name")).is_some_and(|n| is_mark_name(&n))
}
/// The marks among the shapes of `e`, in any group.
fn collect(e: &Elem, o: &mut Vec<u32>) {
    for f in e.elems() {
        if named_mark(f) {
            o.push(f.id);
        } else {
            collect(f, o);
        }
    }
}
fn remove(e: &mut Elem) {
    e.children.retain(|c| !matches!(c, Child::E(f) if named_mark(f)));
    e.elems_mut().for_each(remove);
}
/// The box on the page of a shape that may be turned.
fn extent(f: &ShapeView) -> Area {
    let [x, y, w, h] = f.bbox;
    let (sn, cs) = f.rotation.to_radians().sin_cos();
    let (w2, h2) = ((w * cs).abs() / 2. + (h * sn).abs() / 2., (w * sn).abs() / 2. + (h * cs).abs() / 2.);
    let (cx, cy) = (x + w / 2., y + h / 2.);
    [cx - w2, cy - h2, cx + w2, cy + h2]
}

impl Editor {
    fn mark_ids(&mut self, i: usize) -> R<Vec<u32>> {
        let mut o = vec![];
        collect(&self.xml(i)?.0.root, &mut o);
        Ok(o)
    }
    /// The pages with marks. Those of the masters come after the others, from `MASTER`.
    pub fn marked_pages(&mut self) -> R<Vec<usize>> {
        let all: Vec<usize> = (0..self.num()).chain((0..self.masters().len()).map(|k| MASTER + k)).collect();
        let mut o = vec![];
        for i in all {
            match self.mark_ids(i) {
                Ok(v) if v.is_empty() => {}
                Ok(_) => o.push(i),
                // The theme of the masters is not a page.
                Err(_) if i >= MASTER => {}
                Err(e) => return Err(e),
            }
        }
        Ok(o)
    }
    /// The areas marked on a page, also in groups and in hidden layers. An error if there is one
    /// whose place is not known.
    pub fn marks(&mut self, i: usize, f: &mut Fonts) -> R<Vec<Area>> {
        let ids = self.mark_ids(i)?;
        if ids.is_empty() {
            return Ok(vec![]);
        }
        self.synchronize();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.root.to_node();
        self.draw_size(i);
        let layers = std::mem::take(&mut self.reader.layers);
        let scope = std::mem::take(&mut self.reader.scope);
        self.reader.every = true;
        let (_, v, _) = self.reader.draw(&mut self.q, f, n, rels, number(i), true, None);
        self.reader.every = false;
        (self.reader.layers, self.reader.scope) = (layers, scope);
        let o: Vec<Area> = v.iter().filter(|s| ids.contains(&s.id)).map(extent).collect();
        if o.len() < ids.len() || o.iter().flatten().any(|v| !v.is_finite()) {
            return Err("hay una marca de censura cuyo sitio no se sabe".into());
        }
        Ok(o)
    }
    /// A page as it goes to a PDF, without its marks.
    pub fn unmarked(&mut self, i: usize, f: &mut Fonts) -> R<Page> {
        self.synchronize();
        self.reader.layers.no_marks = true;
        let p = match self.printed(i, false, f) {
            Some(p) => Ok(p),
            None => self.page(i, f),
        };
        self.reader.layers.no_marks = false;
        p
    }
    /// Puts marks on some pages, as one step to undo. `description` is what other programs say of them.
    /// Gives the shapes of the first of those pages.
    pub fn insert_marks(&mut self, v: &[(usize, Vec<Area>)], description: &str) -> R<Vec<u32>> {
        if v.iter().any(|(i, a)| *i >= MASTER || a.iter().flatten().any(|v| !v.is_finite() || v.abs() > 1e6)) {
            return Err("ahí no se puede marcar".into());
        }
        let description = ooxml::tree::escape(description);
        self.make(None, |e| {
            let mut first = None;
            for (i, areas) in v.iter().filter(|x| !x.1.is_empty()) {
                let x = e.touch(*i)?;
                let p = x.0.root.prefix().to_string();
                let a = prefix(&mut x.0.root, A, "a");
                let mut ids = vec![];
                for r in areas {
                    let n = next_cnv(&x.0.root);
                    let g = Xf { x: r[0], y: r[1], w: (r[2] - r[0]).max(1.), h: (r[3] - r[1]).max(1.), ..Default::default() };
                    let color = |alpha: &str| format!("<{a}:solidFill><{a}:srgbClr val=\"{COLOR}\">{alpha}</{a}:srgbClr></{a}:solidFill>");
                    let s = format!(
                        "<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{MARK} {n}\" descr=\"{description}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom>{}<{a}:ln w=\"12700\">{}</{a}:ln></{p}:spPr></{p}:sp>",
                        stroke::xfrm_txt(&a, g),
                        color(&format!("<{a}:alpha val=\"25000\"/>")),
                        color("")
                    );
                    let f = x.0.from_text(&s);
                    ids.push(f.id);
                    // On the page itself, not in the group that is open, and in no layer: a hidden one would hide it.
                    let t = tree_mut(&mut x.0.root).ok_or("diapositiva sin formas")?;
                    let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len());
                    t.children.insert(k, Child::E(f));
                }
                first.get_or_insert(ids);
            }
            Ok(first.unwrap_or_default())
        })
    }
    /// Takes every mark away, as one step to undo. Says how many there were.
    pub fn clear_marks(&mut self) -> R<usize> {
        let mut v = vec![];
        for i in self.marked_pages()? {
            v.push((i, self.mark_ids(i)?.len()));
        }
        if v.is_empty() {
            return Ok(0);
        }
        self.make(None, |e| {
            for (i, _) in &v {
                remove(&mut e.touch(*i)?.0.root);
            }
            Ok(())
        })?;
        Ok(v.iter().map(|x| x.1).sum())
    }
    /// Whether any of those shapes of a page is a mark, or has one inside.
    pub fn are_marks(&mut self, i: usize, ids: &[u32]) -> bool {
        let Ok(x) = self.xml(i) else { return false };
        let mut found = false;
        fn walk(e: &Elem, ids: &[u32], within: bool, found: &mut bool) {
            for f in e.elems() {
                let within = within || ids.contains(&f.id);
                *found |= within && named_mark(f);
                walk(f, ids, within, found);
            }
        }
        walk(&x.0.root, ids, false, &mut found);
        found
    }
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
