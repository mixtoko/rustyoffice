//! Drawings copied as they are (size, place, wrapping, name, link, turn, effects…), one or several,
//! and whatever has been copied as a small document of its own, for another document to take in.
use super::groups::namespaces;
use super::mend::{relationships_in, KNOWN};
use super::objects::{emu, frame_mut, ANCHOR_ORDER};
use super::*;
use crate::compare::{self, rels_of, Task};

const MAX_PARTS: usize = 2000;
/// What is kept for the other documents of this window.
const MAX_HERE: usize = 1 << 30;
const NOT_FOUND: &str = "no se encuentra el objeto";
/// What Word does not let be inside a text box.
fn is_box(d: &Elem) -> bool {
    let mut any = false;
    d.walk(&mut |x| any |= matches!(x.local(), "wsp" | "wgp" | "wpc" | "anchor"));
    any
}

/// The parts of something copied. Those that are as they were in the file of the document, such as
/// its pictures, are not read until they are asked for.
pub struct Parts {
    q: Package,
    from: Option<Package>,
    later: Vec<String>,
    /// The text, that is not written until then either.
    text: Option<Text>,
}
/// What was copied, and what goes around it in its document: the root, the body and the page.
struct Text {
    clip: Arc<Clip>,
    part: String,
    root: Elem,
    body: Elem,
    page: Option<Elem>,
}
impl Text {
    fn write(self) -> R<Vec<u8>> {
        let Text { clip, mut root, mut body, page, .. } = self;
        let mut t = Tree::read(b"<?xml version=\"1.0\"?><x></x>").map_err(err)?;
        body.children.extend(clip.0.iter().cloned().chain(page).map(Child::E));
        root.children.push(Child::E(body));
        t.root = root;
        t.mend(KNOWN);
        Ok(t.write())
    }
}
impl Parts {
    /// All of them.
    pub fn whole(&mut self) -> R<Package> {
        if let Some(t) = self.text.take() {
            let part = t.part.clone();
            self.q.set(&part, t.write()?);
        }
        if let Some(mut f) = self.from.take() {
            f.refresh();
            for n in &self.later {
                match f.shared(n) {
                    Ok(b) => self.q.set_shared(n, b),
                    Err(e) => {
                        self.from = Some(f);
                        return Err(err(e));
                    }
                }
            }
        }
        self.q.fork().ok_or_else(|| "lo copiado no se puede leer".into())
    }
}

/// Something copied, as a document that has only that.
pub struct Carried {
    /// `None` if it takes too much: it can only be pasted where it was copied.
    pub parts: Option<Parts>,
    /// What they take, without the text.
    pub size: usize,
    /// The drawings, each in its place of the page: how they look together.
    pub shown: Option<Document>,
}

/// How far a drawing is from the paragraph it hangs from, or from its column.
fn offset(m: &Elem, axis: &str) -> Option<f32> {
    let p = m.child(axis).filter(|p| p.attr("relativeFrom").is_some_and(|r| matches!(r.as_str(), "paragraph" | "line" | "column" | "character")))?;
    p.child("posOffset").and_then(|o| o.text().trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v / 12_700.)
}
fn put_offset(tree: &mut Tree, m: &mut Elem, axis: &str, from: Option<&str>, v: f32) {
    let pre = m.prefix().to_string();
    let Some(mut p) = m.child(axis).cloned() else { return };
    if let Some(r) = from {
        p.set_attr("relativeFrom", r);
    }
    p.children = vec![Child::E(tree.from_text(&format!("<{pre}:posOffset>{}</{pre}:posOffset>", emu(v))))];
    m.remove(axis);
    insert(m, p, ANCHOR_ORDER);
}
fn drawings_mut<'a>(e: &'a mut Elem, v: &mut Vec<&'a mut Elem>) {
    for x in e.elems_mut() {
        if x.is("drawing") {
            v.push(x);
        } else if !matches!(x.local(), "Fallback" | "txbxContent") {
            drawings_mut(x, v);
        }
    }
}

impl Editor {
    /// The run of a drawing with nothing else in it, and the link it is in, if any.
    fn run_with(&self, id: u32) -> R<Elem> {
        let root = self.root(id);
        let c = root.path(id).ok_or(NOT_FOUND)?;
        let at = |k: usize| root.at_path(&c[..k]);
        let p = (0..c.len()).rev().find(|k| at(*k).is_some_and(|x| x.is("p"))).ok_or(NOT_FOUND)?;
        let r = (p + 1..c.len()).rev().find(|k| at(*k).is_some_and(|x| x.is("r"))).ok_or(NOT_FOUND)?;
        let (run, whole) = (at(r).ok_or(NOT_FOUND)?, at(r + 1).ok_or(NOT_FOUND)?);
        let mut o = run.childless();
        o.children.extend(run.child("rPr").cloned().map(Child::E));
        o.children.push(Child::E(whole.clone()));
        if let Some(l) = (p + 1..r).rev().find_map(|k| at(k).filter(|x| x.is("hyperlink"))) {
            let mut l = l.childless();
            l.children.push(Child::E(o));
            o = l;
        }
        // What was declared nearer than the root goes with it.
        let missing: Vec<String> = o.undeclared().into_iter().map(|p| format!("xmlns:{p}")).collect();
        for (k, uri) in namespaces(root, run.id).into_iter().filter(|n| missing.contains(&n.0)) {
            o.set_attr(&k, &uri);
        }
        Ok(o)
    }
    /// The drawings with these identifiers, each with its box on the page, as they are. Those that
    /// hang from different paragraphs, which will be one, keep the place they have among them.
    pub fn copy_objects(&mut self, v: &[(u32, [f32; 4])]) -> R<Clip> {
        let (first, _) = v.first().ok_or(NOT_FOUND)?;
        let part = self.part_at(*first);
        let holder = self.root(*first).path(*first).and_then(|_| self.paragraph_of(*first)).ok_or(NOT_FOUND)?;
        let mut p = self.root(holder).find(holder).ok_or(NOT_FOUND)?.childless();
        let mut seen: Vec<Elem> = vec![];
        // The first one that hangs from its paragraph: the others are put from it.
        let mut from: [Option<(f32, f32)>; 2] = [None; 2];
        for (id, bbox) in v {
            if self.drawing(*id).is_none() {
                return Err(NOT_FOUND.into());
            }
            let at = self.paragraph_of(*id).ok_or(NOT_FOUND)?;
            let mut run = self.run_with(*id)?;
            // With another one in the same place of the text, it came with it.
            if seen.iter().any(|s| s.find(*id).is_some()) {
                continue;
            }
            if let Some(m) = run.find_mut(*id).and_then(frame_mut).filter(|m| m.is("anchor")) {
                for (k, axis) in ["positionH", "positionV"].into_iter().enumerate() {
                    let Some(o) = offset(m, axis) else { continue };
                    match from[k] {
                        None => from[k] = Some((o, bbox[k])),
                        Some((o, b)) if at != holder => put_offset(&mut self.tree, m, axis, None, o + bbox[k] - b),
                        _ => {}
                    }
                }
            }
            let of = self.part_at(*id);
            if of != part {
                run = self.carried(&Clip(vec![run], of, true, vec![]), &part)?.0.pop().ok_or(NOT_FOUND)?;
            }
            seen.push(run);
        }
        p.children = seen.into_iter().map(Child::E).collect();
        p.remove_attr("paraId");
        p.remove_attr("textId");
        clear_changes(&mut p);
        Ok(Clip(vec![p], part, true, vec![]))
    }
    /// A copy of each of these drawings, over it and hanging from the same place, and which are new.
    pub fn duplicate_objects(&mut self, sel: Selection, ids: &[u32]) -> R<(Selection, Vec<u32>)> {
        let mut new = vec![];
        self.as_one(|e| {
            let mut s = sel;
            for id in ids {
                let c = e.copy_objects(&[(*id, [0.; 4])])?;
                let p = e.paragraph_of(*id).ok_or(NOT_FOUND)?;
                let i = super::runs(&e.fonts(p)).find(|(_, f)| f.id == *id).ok_or(NOT_FOUND)?.0;
                let at = TextPos { p, i: i + 1 };
                let (after, v) = e.paste_objects((at, at), &c)?;
                s = after;
                new.extend(v);
            }
            Ok((s, new))
        })
    }
    /// Moves floating drawings by that much, in points. Each hangs from where it did. One that is
    /// aligned with something stops being so: its box on the page, or in its cell from the paragraph,
    /// says where it was.
    pub fn nudge_objects(&mut self, sel: Selection, v: &[(u32, [f32; 4])], by: [f32; 2]) -> R<Selection> {
        self.as_one(|e| {
            let mut sel = sel;
            for (id, bbox) in v {
                let cell = e.paragraph_of(*id).is_some_and(|p| e.in_cell(p));
                sel = e.with_drawing(sel, *id, |e, d| {
                    let m = frame_mut(d).filter(|m| m.is("anchor")).ok_or("los objetos en línea se mueven con el texto")?;
                    for (k, axis) in ["positionH", "positionV"].into_iter().enumerate().filter(|a| by[a.0] != 0.) {
                        let p = m.child(axis).ok_or("dibujo no válido")?;
                        let now = p.child("posOffset").and_then(|o| o.text().trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v / 12_700.);
                        let from = if cell { ["column", "paragraph"][k] } else { "page" };
                        let (from, at) = now.map_or((Some(from), bbox[k]), |v| (None, v));
                        put_offset(&mut e.tree, m, axis, from, (at + by[k]).clamp(-4000., 4000.));
                    }
                    Ok(())
                })?;
            }
            Ok(sel)
        })
    }
    /// Where a drawing is in the text, if that is the same text (or header, or note) as `with`.
    pub fn anchor_of(&self, id: u32, with: TextPos) -> Option<TextPos> {
        let p = self.paragraph_of(id).filter(|p| self.part_at(*p) == self.part_at(with.p))?;
        let i = super::runs(&self.fonts(p)).find(|(_, f)| f.id == id)?.0;
        Some(TextPos { p, i })
    }
    /// Whether there is something in what was copied that goes to other documents only as [`Carried`]:
    /// a drawing, or a table with the text round it.
    pub fn only_whole(c: &Clip) -> bool {
        let mut any = false;
        c.0.iter().for_each(|e| e.walk(&mut |x| any |= matches!(x.local(), "drawing" | "pict" | "object" | "tblpPr")));
        any
    }
    /// The drawings of what was copied, if it has no equations: those would be left out.
    pub fn only_drawings(c: &Clip) -> Vec<u32> {
        fn find(e: &Elem, v: &mut Vec<u32>, maths: &mut bool) {
            match e.local() {
                "drawing" | "pict" | "object" => v.push(e.id),
                "oMath" => *maths = true,
                _ => e.children.iter().for_each(|h| if let Child::E(x) = h { find(x, v, maths) }),
            }
        }
        let (mut v, mut maths) = (vec![], false);
        c.0.iter().for_each(|e| find(e, &mut v, &mut maths));
        if maths { vec![] } else { v }
    }
    /// What was copied, as a document with what it uses. With the boxes of some drawings, also how
    /// they look.
    pub fn carry(&mut self, c: &Arc<Clip>, boxes: &[(u32, [f32; 4])]) -> R<Carried> {
        // What has been edited is written where it is read.
        self.q.refresh();
        let styles = self.snapshot_names();
        let used = c.0.iter().flat_map(relationships_in).collect::<HashSet<_>>();
        let mut rels: Vec<(String, compare::Rel)> = rels_of(&mut self.q, &c.1).into_iter().filter(|r| used.contains(&r.0)).collect();
        rels.light_sort_by(|a, b| a.0.cmp(&b.0));
        let own = rels_of(&mut self.q, &self.part);
        for (n, r) in own.into_values().filter(|r| !r.external && styles.contains(&r.target)).enumerate() {
            let mut id = format!("rIdOwn{n}");
            while used.contains(&id) {
                id.push('x');
            }
            rels.push((id, r));
        }
        // The picture of an object that only this program sees goes as anybody sees it.
        let mut seen: HashMap<String, Vec<u8>> = HashMap::new();
        for (_, r) in rels.iter_mut().filter(|r| !r.1.external) {
            if !self.q.head(&r.target, 256).is_ok_and(|b| ooxml::stand_in::is(&b)) {
                continue;
            }
            let Ok(b) = self.q.part(&r.target) else { continue };
            if ooxml::stand_in::of(&b).is_some() {
                r.target += ".png";
                seen.insert(r.target.clone(), ooxml::stand_in::now(&b).map_or(ooxml::stand_in::NO_PICTURE.to_vec(), |b| b.to_vec()));
            }
        }
        let mut q = Package::new(&[]);
        let list = |v: &[(String, compare::Rel)]| -> R<Vec<u8>> {
            let mut t = Tree::read(b"<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>").map_err(err)?;
            for (id, r) in v {
                let mut x = t.new("Relationship");
                x.set_attr("Id", id);
                x.set_attr("Type", &r.kind);
                x.set_attr("Target", &if r.external { r.target.clone() } else { format!("/{}", r.target) });
                if r.external {
                    x.set_attr("TargetMode", "External");
                }
                t.root.children.push(Child::E(x));
            }
            Ok(t.write())
        };
        // The parts that are named, and those that they name.
        let mut names: HashSet<String> = HashSet::from([self.part.to_lowercase()]);
        let mut left: Vec<String> = rels.iter().filter(|r| !r.1.external).map(|r| r.1.target.clone()).collect();
        let (mut size, mut later) = (0, vec![]);
        let from = self.q.fork();
        while let Some(n) = left.pop() {
            if !names.insert(n.to_lowercase()) {
                continue;
            }
            if let Some(b) = seen.remove(&n) {
                size += b.len();
                q.set(&n, b);
            } else if from.is_some() && self.q.changed(&n).is_none() {
                // Its size is said without reading it.
                size += (self.q.fingerprint(&n).ok_or("falta una parte del documento")? & 0xFFFF_FFFF) as usize;
                later.push(n.clone());
            } else {
                match self.q.shared(&n) {
                    // It is there, and serves for this same document.
                    Err(ooxml::Error::Large) => size = usize::MAX,
                    b => {
                        let b = b.map_err(err)?;
                        size += b.len();
                        q.set_shared(&n, b);
                    }
                }
            }
            if size > MAX_HERE || names.len() > MAX_PARTS {
                return Ok(Carried { parts: None, size: usize::MAX, shown: None });
            }
            let path = ooxml::parts::rels_path(&n);
            if self.q.exists(&path) {
                q.set(&path, self.q.part(&path).map_err(err)?);
                left.extend(rels_of(&mut self.q, &n).into_values().filter(|r| !r.external).map(|r| r.target));
            }
        }
        q.set(&ooxml::parts::rels_path(&self.part), list(&rels)?);
        let main = rels_of(&mut self.q, "").into_values().find(|r| r.kind.ends_with("/officeDocument")).ok_or("falta el documento principal")?;
        q.set("_rels/.rels", list(&[("rId1".into(), compare::Rel { target: self.part.clone(), ..main })])?);
        let mut types = Tree::read(&self.q.part("[Content_Types].xml").map_err(err)?).map_err(err)?;
        types.root.children.retain(|h| matches!(h, Child::E(x) if !x.is("Override") || x.attr("PartName").is_some_and(|n| names.contains(&n.trim_start_matches('/').to_lowercase()))));
        if !types.root.elems().any(|x| x.is("Default") && x.attr("Extension").is_some_and(|e| e.eq_ignore_ascii_case("png"))) {
            let mut x = types.new("Default");
            x.set_attr("Extension", "png");
            x.set_attr("ContentType", "image/png");
            types.root.children.insert(0, Child::E(x));
        }
        q.set("[Content_Types].xml", types.write());
        // The text, with the declarations of the part it comes from.
        let source = c.0.first().map(|_| self.others.iter().find(|p| p.name == c.1).map_or(&self.tree.root, |p| &p.tree.root)).ok_or("no hay nada que copiar")?;
        let mut root = Elem::new(0, &self.name("document"));
        source.attributes().iter().for_each(|(k, v)| root.set_attr(k, v));
        let page = self.tree.root.child("body").and_then(|b| b.child("sectPr")).map(|s| {
            let mut n = s.childless();
            n.children.extend(s.elems().filter(|x| x.is("pgSz") || x.is("pgMar")).cloned().map(Child::E));
            n
        });
        let part = self.part.clone();
        let text = Text { clip: c.clone(), part: part.clone(), root, body: Elem::new(0, &self.name("body")), page };
        let mut parts = Parts { q, from, later, text: Some(text) };
        let mut shown = None;
        if !boxes.is_empty() {
            let mut q = parts.whole()?;
            // Read again: what is changed here has nothing to do with the document.
            let mut t = Tree::read(&q.part(&part).map_err(err)?).map_err(err)?;
            let mut root = std::mem::replace(&mut t.root, Elem::new(0, "x"));
            let mut v = vec![];
            drawings_mut(&mut root, &mut v);
            let mut before = vec![];
            c.0.iter().for_each(|e| ids_of_drawings(e, &mut before));
            before.retain(|id| c.0.iter().find_map(|e| e.find(*id)).is_some_and(|x| x.is("drawing")));
            for (d, id) in v.into_iter().zip(before) {
                let (Some(m), Some(b)) = (frame_mut(d), boxes.iter().find(|b| b.0 == id)) else { continue };
                put_offset(&mut t, m, "positionH", Some("page"), b.1[0]);
                put_offset(&mut t, m, "positionV", Some("page"), b.1[1]);
            }
            t.root = root;
            q.set(&part, t.write());
            shown = Document::from_package(&mut q).ok();
        }
        Ok(Carried { parts: Some(parts), size, shown })
    }
    /// `name` with the prefix of the elements of Word.
    fn name(&self, name: &str) -> String {
        if self.pre.is_empty() { name.into() } else { format!("{}:{name}", self.pre) }
    }
    /// The parts that say how the text looks, written as they are now.
    fn snapshot_names(&mut self) -> Vec<String> {
        self.parsed_parts();
        ["styles", "numbering", "theme", "fontTable"].iter().filter_map(|k| self.part_of(k)).collect()
    }
    /// Whether what a copy names is still here with the same names: the document may have been read again.
    pub fn still_has(&mut self, c: &Clip, was: &[(String, u64)]) -> bool {
        self.q.refresh();
        let now = self.named_in(c);
        now == was
    }
    /// The relationships that a copy uses, and what identifies each.
    pub fn named_in(&mut self, c: &Clip) -> Vec<(String, u64)> {
        let used = c.0.iter().chain(c.3.iter().map(|s| &s.1)).flat_map(relationships_in).collect::<HashSet<_>>();
        if used.is_empty() {
            return vec![];
        }
        let mut v: Vec<(String, u64)> = rels_of(&mut self.q, &c.1).into_iter().filter(|r| used.contains(&r.0)).map(|r| (r.0, r.1.print)).collect();
        v.light_sort();
        v
    }
    /// Pastes what was copied from this document, and says which drawings are new.
    pub fn paste_objects(&mut self, sel: Selection, c: &Clip) -> R<(Selection, Vec<u32>)> {
        let first = self.tree.next_id();
        let mut at = sel;
        if c.0.iter().any(is_box) {
            // Out of the box, next to it.
            while let Some(p) = self.holder_of_box(at.1.p) {
                let s = TextPos { p, i: self.len(p) };
                at = (s, s);
            }
        }
        let s = self.paste(at, c)?;
        let mut v = vec![];
        if let Some(p) = self.root(s.1.p).find(s.1.p) {
            ids_of_drawings(p, &mut v);
        }
        v.retain(|id| *id >= first);
        Ok((s, v))
    }
    /// The paragraph of the drawing whose text a paragraph is in, if it is in one.
    pub(super) fn holder_of_box(&self, p: u32) -> Option<u32> {
        let root = self.root(p);
        let c = root.path(p)?;
        let k = (0..c.len()).rev().find(|k| root.at_path(&c[..*k]).is_some_and(|x| x.is("txbxContent")))?;
        (0..k).rev().find_map(|k| root.at_path(&c[..k]).filter(|x| x.is("p"))).map(|x| x.id).filter(|p| self.exists(TextPos { p: *p, i: 0 }))
    }
    /// Pastes what another document, or another window, gave as the parts of [`Carried`]. `partial`: what was
    /// copied stops inside its last paragraph. `keep`: it looks as it did there, and not with the theme and the
    /// styles of here. Also says whether something could not come.
    pub fn paste_carried(&mut self, sel: Selection, mut q: Package, partial: bool, keep: bool) -> R<(Selection, Vec<u32>, bool)> {
        let main = q.primary().map_err(err)?;
        // It comes from outside, and is going to be written.
        if !Tree::read(&q.part(&main).map_err(err)?).map_err(err)?.can_go_inside() {
            return Err("lo copiado no se puede leer".into());
        }
        if keep {
            let (here, target) = self.looks_here(sel.0.p);
            super::keep_look::keep(&mut q, &here, &target)?;
        }
        let p = compare::run(self.snapshot(), q, Task::Insert)?;
        let lost = p.report.lost > 0;
        self.as_one(|e| {
            let mut new = vec![];
            e.step(sel, false, |e| {
                new = e.put_pieces(p)?;
                e.pending.all = true;
                Ok(sel)
            })?;
            let v: Vec<Elem> = new.into_iter().filter_map(|h| if let Child::E(x) = h { Some(x) } else { None }).collect();
            if v.is_empty() {
                return Err("no hay nada que pegar".into());
            }
            let (s, ids) = e.paste_objects(sel, &Clip(v, e.part.clone(), partial, vec![]))?;
            Ok((s, ids, lost))
        })
    }
    /// For the tests: a document whose pictures are not in its file.
    #[doc(hidden)]
    pub fn lose_pictures(&mut self) {
        let v: Vec<String> = self.q.names().filter(|n| n.contains("media/")).map(String::from).collect();
        v.iter().for_each(|n| self.q.delete(n));
    }
}
/// Those in the text itself, in order.
fn ids_of_drawings(e: &Elem, v: &mut Vec<u32>) {
    for x in e.elems() {
        if x.is("drawing") || embedded::is_framed(x) {
            v.push(x.id);
        } else if !matches!(x.local(), "Fallback" | "txbxContent") {
            ids_of_drawings(x, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tracked_wide_tests::{open, p, r};
    use super::*;

    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;
    fn anchored(n: u32, y: i64, uri: &str, inside: &str) -> String {
        format!(r#"<w:drawing><wp:anchor distT="11" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{n}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>127000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="1270000" cy="635000"/><wp:wrapSquare wrapText="left"/><wp:docPr id="{n}" name="Name {n}" descr="About {n}"><a:hlinkClick r:id="rIdL"/></wp:docPr><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{inside}</a:graphicData></a:graphic></wp:anchor></w:drawing>"#)
    }
    fn picture(n: u32) -> String {
        format!(r#"<w:r>{}</w:r>"#, anchored(n, 0, "http://schemas.openxmlformats.org/drawingml/2006/picture", r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="x"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdP"/><a:srcRect l="10000"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm rot="600000"><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:effectLst><a:outerShdw blurRad="9"/></a:effectLst></pic:spPr></pic:pic>"#))
    }
    const SHAPE: &str = r#"<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>inside</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#;
    fn shape(n: u32) -> String {
        let d = anchored(n, 63_500, "http://schemas.microsoft.com/office/word/2010/wordprocessingShape", SHAPE);
        format!(r#"<w:r><w:rPr><w:noProof/></w:rPr><mc:AlternateContent><mc:Choice Requires="wps">{d}</mc:Choice><mc:Fallback><w:t>old</w:t></mc:Fallback></mc:AlternateContent></w:r>"#)
    }
    fn group(n: u32) -> String {
        format!("<w:r>{}</w:r>", anchored(n, 0, "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup", &format!(r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="635000"/></a:xfrm></wpg:grpSpPr>{SHAPE}{SHAPE}</wpg:wgp>"#)))
    }
    fn doc(body: &str, media: &[u8]) -> Vec<u8> {
        let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let part = q.primary().unwrap();
        q.set(&part, format!("<w:document {NS}><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1000\" w:right=\"1000\" w:bottom=\"1000\" w:left=\"1000\"/></w:sectPr></w:body></w:document>").into_bytes());
        let id = ooxml::parts::add_part(&mut q, &part, "word/media/one.png", media.to_vec(), "image", "image/png").unwrap();
        ooxml::parts::edit(&mut q, &ooxml::parts::rels_path(&part), |t| {
            t.root.elems_mut().filter(|x| x.attr("Id").as_deref() == Some(&id)).for_each(|x| x.set_attr("Id", "rIdP"));
            let mut l = t.new("Relationship");
            for (k, v) in [("Id", "rIdL"), ("Type", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink"), ("Target", "https://example.com/"), ("TargetMode", "External")] {
                l.set_attr(k, v);
            }
            t.root.children.push(Child::E(l));
            Ok(())
        })
        .unwrap();
        q.write().unwrap()
    }
    fn all(e: &Editor) -> Vec<u32> {
        let mut v = vec![];
        ids_of_drawings(&e.tree.root, &mut v);
        // In the order of the text.
        v
    }
    fn chosen(e: &Editor) -> Vec<(u32, [f32; 4])> {
        all(e).into_iter().map(|id| (id, [0.; 4])).collect()
    }
    /// A drawing as it is written, but for its numbers and what its relationships are called.
    fn said(e: &mut Editor, id: u32) -> String {
        let part = e.part_at(id);
        let rels = rels_of(&mut e.q, &part);
        let mut d = e.root(id).find(id).unwrap().clone();
        d.walk_mut(&mut |x| {
            for (k, v) in x.attributes() {
                if k.starts_with("r:") {
                    x.set_attr(&k, &rels[&v].print.to_string());
                } else if k.starts_with("xmlns") {
                    x.remove_attr(&k);
                }
            }
            if x.is("docPr") {
                x.remove_attr("id");
            }
        });
        let mut o = String::new();
        d.write(&mut o);
        o
    }
    fn end(e: &Editor) -> Selection {
        let s = e.final_();
        (s, s)
    }
    fn numbers(e: &Editor) -> usize {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if x.is("docPr") { v.extend(x.attr("id")) });
        v.iter().collect::<HashSet<_>>().len()
    }
    const PNG: &[u8] = b"\x89PNG not really";

    #[test]
    fn come_back_as_they_were_here_and_in_another_document() {
        let body = [p(&[r("one "), picture(5), shape(6), r("two")].concat()), p(&group(7)), p(&r("three"))].concat();
        for tracked in [false, true] {
            let mut e = open(&doc(&body, PNG));
            e.doc.track_changes = tracked;
            let v = chosen(&e);
            assert_eq!(v.len(), 3);
            let was: Vec<String> = v.iter().map(|x| said(&mut e, x.0)).collect();
            assert!(was[0].contains("srcRect") && was[1].contains("inside"));
            let c = Arc::new(e.copy_objects(&v).unwrap());
            let w = e.carry(&c, &v).unwrap();
            assert_eq!(w.shown.unwrap().sections[0].blocks.len(), 1);
            let mut parts = w.parts.unwrap().whole().unwrap();
            let named = e.named_in(&c);
            // Cut and put at the end.
            let s = end(&e);
            e.as_one(|e| v.iter().try_fold(s, |s, x| e.delete_object(s, x.0))).unwrap();
            assert_eq!(all(&e).len(), if tracked { 3 } else { 0 });
            assert!(e.still_has(&c, &named));
            let (_, ids) = e.paste_objects(end(&e), &c).unwrap();
            let now: Vec<String> = ids.iter().map(|x| said(&mut e, *x)).collect();
            assert_eq!(now, was);
            assert_eq!(numbers(&e), all(&e).len());
            e.undo(false);
            e.undo(false);
            assert_eq!(all(&e).len(), 3);
            // In another one, that has other pictures and says nothing of shapes.
            let mut o = open(&doc(&[p(&r("other")), p(&picture(5))].concat(), b"\x89PNG another"));
            o.doc.track_changes = tracked;
            let (_, ids, lost) = o.paste_carried(end(&o), parts.fork().unwrap(), true, false).unwrap();
            assert!(!lost);
            let now: Vec<String> = ids.iter().map(|x| said(&mut o, *x)).collect();
            assert_eq!(now, was);
            let mut o = open(&o.bytes().unwrap());
            assert_eq!((all(&o).len(), numbers(&o)), (4, 4));
            assert!(o.image_data(all(&o)[1]).unwrap().0 == PNG);
            let s = end(&o);
            o.paste_carried(s, Package::from_bytes(parts.write().unwrap()).unwrap(), true, false).unwrap();
            // The picture is not kept twice.
            assert_eq!(o.q.names().filter(|n| n.contains("media/")).count(), 2);
            assert_eq!(numbers(&o), 7);
            o.undo(false);
            assert_eq!(all(&o).len(), 4);
        }
    }
    #[test]
    fn a_gradient_is_put_and_taken_away() {
        use ooxml::shade::Gradient;
        const G: &str = "linear 90 0:FF0000 1:0000FF";
        let e = &mut open(&doc(&[p(&r("one")), p(&r("two")), p(&r("three"))].concat(), PNG));
        let own = e.bytes().unwrap();
        let line = |e: &Editor, i: usize| {
            let Block::Paragraph(p) = &e.doc.sections[0].blocks[i] else { panic!() };
            (TextPos { p: p.id, i: 0 }, TextPos { p: p.id, i: 3 })
        };
        let put = |g: Option<&str>| paragraph::ParaChange { gradient: Some(g.and_then(Gradient::from_word).map(Arc::new)), ..Default::default() };
        let g = Some(G.to_string());
        e.paragraph_format(line(e, 0), &put(Some(G)), None).unwrap();
        assert_eq!(gradients(e), [g.clone(), None, None]);
        assert_eq!(e.paragraph(e.start().p).unwrap().prop.background, Some(0x800080), "what Word sees");
        // The brush takes it to another paragraph, whole or in part.
        let b = e.pick_format(line(e, 0)).unwrap();
        let whole = (line(e, 2).0, TextPos { i: 5, ..line(e, 2).0 });
        e.brush(whole, &b).unwrap();
        assert_eq!(gradients(e), [g.clone(), None, g.clone()]);
        testdir::package::check("gradients", &e.bytes().unwrap());
        assert_eq!(gradients(&open(&e.bytes().unwrap())), [g.clone(), None, g.clone()]);
        // Outside.
        let page = crate::export::html(&e.doc, "x");
        assert_eq!(page.matches("background-color:#800080;background-image:linear-gradient(180deg, #FF0000 0%, #0000FF 100%)").count(), 2, "{page}");
        assert!(crate::rtf::rtf(&e.doc).contains("\\red128\\green0\\blue128"));
        // Without it, the colour that was below stays.
        e.paragraph_format(line(e, 0), &put(None), None).unwrap();
        assert_eq!((gradients(e), e.paragraph(e.start().p).unwrap().prop.background), (vec![None, None, g], Some(0x800080)));
        for _ in 0..3 {
            e.undo(false).unwrap();
        }
        // Once saved with it, the document goes on saying that others may skip what is ours.
        let said = [&format!(" xmlns:ro=\"{}\"", ooxml::chart::ODF_URI), " mc:Ignorable=\"ro\"", " xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\""];
        let parts = |b: &[u8]| testdir::package::parts(b).unwrap().into_iter().map(|(n, b)| (n, said.iter().fold(String::from_utf8_lossy(&b).into_owned(), |t, s| t.replace(s, "")))).collect::<Vec<_>>();
        for (a, b) in parts(&e.bytes().unwrap()).into_iter().zip(parts(&own)) {
            assert_eq!(a, b);
        }
    }
    /// The gradient behind each paragraph, as it is written.
    fn gradients(e: &Editor) -> Vec<Option<String>> {
        e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.prop.gradient.as_ref().map(|g| g.word())) } else { None }).collect()
    }
    #[test]
    fn a_gradient_goes_with_its_paragraph() {
        const G: &str = "linear 90 0:FF0000 1:0000FF";
        let shaded = |t: &str| p(t).replacen("<w:p>", &format!("<w:p><w:pPr><w:shd xmlns:ro=\"{}\" w:val=\"clear\" w:color=\"auto\" w:fill=\"800080\" ro:gradient=\"{G}\"/></w:pPr>", ooxml::chart::ODF_URI), 1);
        let (g, no) = (Some(G.to_string()), None);
        let e = &mut open(&doc(&[shaded(&[r("abcd"), shape(1)].concat()), p(&r("plain"))].concat(), PNG));
        assert_eq!(gradients(e), [g.clone(), no.clone()]);
        let start = e.start();
        // In two, and one again.
        let at = TextPos { p: start.p, i: 2 };
        let s = e.split((at, at)).unwrap();
        assert_eq!(gradients(e), [g.clone(), g.clone(), no.clone()]);
        e.delete_forward(s.1, -1, false).unwrap();
        assert_eq!(gradients(e), [g.clone(), no.clone()]);
        // The next one takes the look of the one it joins.
        let last = e.final_().p;
        e.delete_forward(TextPos { p: last, i: 0 }, -1, false).unwrap();
        assert_eq!(gradients(e), [g.clone()]);
        for n in [2, 3, 2] {
            e.undo(false).unwrap();
            assert_eq!(gradients(e).len(), n);
            assert!(gradients(e).iter().take(n - 1).all(|x| *x == g) && gradients(e)[n - 1] == no);
        }
        for n in [3, 2, 1] {
            e.undo(true).unwrap();
            assert_eq!(gradients(e).iter().filter(|x| **x == g).count(), [0, 1, 1, 2][n]);
        }
        e.undo(false).unwrap();
        // Another colour is instead of it, until it is undone.
        let s = (e.start(), e.start());
        let plain = ParaFormat::Change(Box::new(paragraph::ParaChange { background: Some(Some(0x00FF00)), ..Default::default() }));
        e.paragraphs_with(s, &plain).unwrap();
        assert_eq!(gradients(e), [no.clone(), no.clone()]);
        e.undo(false).unwrap();
        assert_eq!(gradients(e), [g.clone(), no.clone()]);
        // Copied here and to another document, and there undone and done again.
        let c = Arc::new(e.copy((e.start(), e.final_())).unwrap());
        // In an empty line: in one with text, the text that comes is of that one.
        let s = e.split(end(e)).unwrap();
        e.paste(s, &c).unwrap();
        assert_eq!(gradients(e).iter().filter(|x| **x == g).count(), 2);
        let mut parts = e.carry(&c, &[]).unwrap().parts.unwrap().whole().unwrap();
        let mut o = open(&doc(&[p(&r("other")), p("")].concat(), b"\x89PNG another"));
        let q = Package::from_bytes(parts.write().unwrap()).unwrap();
        o.paste_carried(end(&o), q, false, false).unwrap();
        assert!(gradients(&o).contains(&g));
        let there = gradients(&o);
        o.undo(false).unwrap();
        assert!(!gradients(&o).contains(&g));
        o.undo(true).unwrap();
        assert_eq!(gradients(&o), there);
        let b = o.bytes().unwrap();
        testdir::package::check("a gradient from another document", &b);
        assert_eq!(gradients(&open(&b)), there);
    }
    #[test]
    fn keep_the_place_among_them() {
        let e = &mut open(&doc(&[p(&shape(1)), p(&shape(2)), p(&r("x"))].concat(), PNG));
        let v = all(e);
        // The second one is seen 100 points below, and 20 to the right.
        let c = e.copy_objects(&[(v[0], [80., 100., 100., 50.]), (v[1], [100., 200., 100., 50.])]).unwrap();
        let (_, ids) = e.paste_objects(end(e), &c).unwrap();
        let at = |e: &Editor, id: u32| ["positionH", "positionV"].map(|k| offset(super::super::objects::frame(e.root(id).find(id).unwrap()).unwrap(), k).unwrap());
        assert_eq!([at(e, ids[0]), at(e, ids[1])], [[10., 5.], [30., 105.]]);
        // Those that stay are where they were.
        assert_eq!(at(e, v[1]), [10., 5.]);
    }
    #[test]
    fn moved_a_little() {
        let e = &mut open(&doc(&[p(&shape(1)), p(&shape(2).replace("<wp:posOffset>127000</wp:posOffset>", "<wp:align>right</wp:align>"))].concat(), PNG));
        let v: Vec<_> = all(e).into_iter().map(|id| (id, [300., 90., 100., 50.])).collect();
        let was = e.bytes().unwrap();
        e.nudge_objects(end(e), &v, [2., 0.]).unwrap();
        let at = |e: &Editor, k: usize, axis: &str| {
            let p = super::super::objects::frame(e.root(v[k].0).find(v[k].0).unwrap()).unwrap().child(axis).unwrap().clone();
            (p.attr("relativeFrom").unwrap(), p.child("posOffset").unwrap().text())
        };
        assert_eq!(at(e, 0, "positionH"), ("column".into(), "152400".into()));
        // The one at the right is where it was seen.
        assert_eq!(at(e, 1, "positionH"), ("page".into(), "3835400".into()));
        assert_eq!(at(e, 1, "positionV"), ("paragraph".into(), "63500".into()));
        // One step.
        e.undo(false);
        assert!(e.bytes().unwrap() == was);
    }
    #[test]
    fn a_box_does_not_go_into_another() {
        let e = &mut open(&doc(&p(&[shape(1), r("x")].concat()), PNG));
        let v = chosen(e);
        let c = e.copy_objects(&v).unwrap();
        let mut inside = 0;
        e.tree.root.walk(&mut |x| if x.is("txbxContent") { inside = x.child("p").unwrap().id });
        let s = TextPos { p: inside, i: 2 };
        assert!(e.exists(s));
        let (_, ids) = e.paste_objects((s, s), &c).unwrap();
        assert_eq!((ids.len(), all(e).len()), (1, 2));
    }
    #[test]
    fn what_comes_from_outside() {
        let e = &mut open(&doc(&p(&picture(1)), PNG));
        let v = chosen(e);
        let c = Arc::new(e.copy_objects(&v).unwrap());
        let b = e.carry(&c, &[]).unwrap().parts.unwrap().whole().unwrap().write().unwrap();
        let before = e.bytes().unwrap();
        for n in (0..b.len()).step_by(97) {
            if let Ok(q) = Package::from_bytes(b[..n].to_vec()) {
                let _ = e.paste_carried(end(e), q, true, false);
            }
        }
        assert!(e.bytes().unwrap() == before);
        assert!(e.copy_objects(&[(9_999_999, [0.; 4])]).is_err() && e.copy_objects(&[]).is_err());
        // The names of its parts are others after it is read again.
        let named = e.named_in(&c);
        let mut o = open(&doc(&p(&picture(1)), b"\x89PNG another"));
        assert!(e.still_has(&c, &named) && !o.still_has(&c, &named));
    }
}
