//! Changes in what a SmartArt says. Its texts are twice in the file: in its data, which is what Office
//! edits, and in the finished drawing, which is what everybody shows. Both change together, or neither.
use super::{arranged, laid, only_shapes, Budget};
use crate::text_edit::{pre, replace_found, said, BodyPos, TextFormat};
use crate::parts::rels_path;
use crate::tree::{Elem, Tree};
use crate::xml::Node;
use crate::{Package, Relationships};
use std::collections::HashMap;

/// From where to where in the text of one of its shapes, counted as [`super::shapes`] gives them, and
/// what goes there.
pub type Found<'a> = (usize, BodyPos, BodyPos, &'a str);

/// A text of the data: the element that has it, by its identifier, and what its paragraphs say.
struct Words {
    of: u32,
    said: Vec<String>,
}
impl Words {
    /// The place in it of one of the text of a drawing where all of it is a single paragraph.
    fn place(&self, mut i: usize) -> BodyPos {
        for (p, t) in self.said.iter().enumerate() {
            if i <= t.len() {
                return BodyPos { p, i };
            }
            i -= t.len() + 1;
        }
        BodyPos { p: self.said.len().saturating_sub(1), i: self.said.last().map_or(0, |t| t.len()) }
    }
}

/// Where in the data is a paragraph of the drawing: which text, and which of its paragraphs, or `None`
/// when all of the text is that paragraph.
type Source = (usize, Option<usize>);
/// A shape with text: which one it is, its element, and what each paragraph says and where that comes from.
struct Shown {
    member: usize,
    of: u32,
    said: Vec<String>,
    from: Vec<Option<Source>>,
}
impl Shown {
    fn agrees(&self) -> bool {
        self.said.iter().zip(&self.from).all(|(t, f)| t.trim().is_empty() || f.is_some())
    }
}
/// The parts of a SmartArt, open to be changed.
struct Open {
    data: (String, Tree),
    drawing: Option<(String, Tree)>,
    shapes: Vec<Shown>,
    words: Vec<Words>,
}
fn paragraphs(tx: &Node) -> Vec<String> {
    said(tx).map(|s| s.text).collect()
}

fn open(q: &mut Package, ids: &Node, rels: &Relationships, size: (f32, f32)) -> Option<Open> {
    let mut left = Budget::default();
    let target = |i: &str| rels.get(i).filter(|r| !r.external).map(|r| r.target.clone());
    let mut read = |part: &str| {
        let b = q.part(part).ok()?;
        left.spend(b.len()).then(|| Tree::read(&b).ok())?
    };
    let part = target(ids.rel("dm")?)?;
    let data = read(&part)?;
    let node = data.root.to_node();
    // As in `super::read`: a drawing without shapes is as if it was not there.
    let saved = node.find("dataModelExt").and_then(|e| e.attr("relId")).and_then(target);
    let drawing = saved.and_then(|p| read(&p).map(|t| (p, t))).filter(|d| d.1.root.child("spTree").is_some_and(|t| t.child("sp").is_some()));
    let mut tree = match &drawing {
        Some((_, t)) => t.root.child("spTree")?.to_node(),
        None => arranged(&node, size)?,
    };
    only_shapes(&mut tree);
    let (mut words, mut by_id) = (vec![], HashMap::new());
    for p in node.find("ptLst")?.all_items("pt") {
        let Some(t) = p.child("t") else { continue };
        if let Some(id) = p.attr("modelId") {
            by_id.insert(id, words.len());
        }
        words.push(Words { of: t.id, said: paragraphs(t) });
    }
    // The texts of each point that is drawn, in order.
    let mut links: Vec<(&str, u32, usize)> = node.find("cxnLst").into_iter().flat_map(|l| l.all_items("cxn")).filter(|c| c.attr("type") == Some("presOf")).filter_map(|c| Some((c.attr("destId")?, c.num("destOrd").unwrap_or(0), *by_id.get(c.attr("srcId")?)?))).collect();
    links.sort_unstable();
    let mut points: HashMap<&str, Vec<usize>> = HashMap::new();
    for (to, _, k) in links {
        points.entry(to).or_default().push(k);
    }
    // Where each thing is said, and how many times it has been drawn.
    let (mut one, mut whole): (HashMap<&str, Vec<Source>>, HashMap<String, Vec<Source>>) = Default::default();
    for (k, w) in words.iter().enumerate() {
        w.said.iter().enumerate().for_each(|(j, t)| one.entry(t).or_default().push((k, Some(j))));
        if w.said.len() > 1 {
            whole.entry(w.said.join("\n").trim().to_string()).or_default().push((k, None));
        }
    }
    let mut times: HashMap<String, usize> = HashMap::new();
    let mut shapes = vec![];
    for (member, (_, s)) in laid(&mut tree, size).into_iter().enumerate() {
        let Some(tx) = s.child("txBody") else { continue };
        let said = paragraphs(tx);
        let mut from: Vec<Option<Source>> = said.iter().map(|t| {
            // There may be several that say the same: they go in the same order.
            let nth = times.entry(t.clone()).or_default();
            *nth += 1;
            let v = one.get(&**t).or_else(|| whole.get(t.trim()))?;
            v.get(*nth - 1).or(v.last()).copied()
        }).collect();
        // What is linked to it, if that is all it says.
        if let Some(v) = s.attr("modelId").and_then(|m| points.get(m)) {
            let linked: Vec<(usize, usize)> = v.iter().flat_map(|w| (0..words[*w].said.len()).map(move |j| (*w, j))).take(said.len() + 1).collect();
            if linked.iter().map(|(w, j)| &words[*w].said[*j]).eq(&said) {
                from = linked.into_iter().map(|(w, j)| Some((w, Some(j)))).collect();
            }
        }
        shapes.push(Shown { member, of: s.id, said, from });
    }
    drop((one, points, by_id));
    Some(Open { data: (part, data), drawing, shapes, words })
}

/// Whether what its shapes say is in its data, and so it can be changed. For each shape, counted as
/// [`super::shapes`] gives them, those that can.
pub fn agree(q: &mut Package, ids: &Node, rels: &Relationships, size: (f32, f32)) -> Vec<usize> {
    let Some(o) = open(q, ids, rels, size) else { return vec![] };
    o.shapes.iter().filter(|s| s.agrees()).map(|s| s.member).collect()
}

/// What a shape says, to look for something in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Which one it is, counted as [`super::shapes`] gives them.
    pub member: usize,
    pub said: Vec<String>,
    /// It is in the data too, and so it can be changed.
    pub changes: bool,
}
pub fn texts(q: &mut Package, ids: &Node, rels: &Relationships, size: (f32, f32)) -> Vec<Text> {
    let Some(o) = open(q, ids, rels, size) else { return vec![] };
    o.shapes.into_iter().map(|s| Text { member: s.member, changes: s.agrees(), said: s.said }).collect()
}

/// The pictures and the links of a part, also for another one beside it that says the same.
fn same_links(q: &mut Package, old: &str, new: &str) {
    if let Ok(b) = q.part(&rels_path(old)) {
        q.set(&rels_path(new), b);
    }
}

/// Its parts with something else written in them, still not in the file.
pub struct Changed {
    data: Tree,
    /// Those it had.
    pub data_part: String,
    pub drawing: Option<(String, Vec<u8>)>,
}
impl Changed {
    /// Its data, with the relationship that its drawing has now.
    fn data(&mut self, drawing: Option<&str>) -> Vec<u8> {
        if let Some(id) = drawing {
            self.data.root.walk_mut(&mut |e| if e.is("dataModelExt") { e.set_attr("relId", id) });
        }
        self.data.write()
    }
    /// Puts it in the file in parts of its own, so that undoing finds the ones before. `add` gets each part, the last piece of
    /// the type of its relationship (or all of it) and its content type, and gives its relationship; `free` tells the names
    /// that can be used. Returns the relationship of the data and the two parts.
    pub fn apart<E>(mut self, q: &mut Package, free: &mut dyn FnMut(&Package, &str) -> bool, add: &mut dyn FnMut(&mut Package, &str, Vec<u8>, &str, &str) -> Result<String, E>) -> Result<(String, Vec<String>), E> {
        let mut named = |q: &Package, like: &str| {
            let base = like.strip_suffix(".xml").unwrap_or(like).trim_end_matches(|c: char| c.is_ascii_digit());
            (1..).map(|n| format!("{base}{n}.xml")).find(|p| free(q, p)).unwrap_or_default()
        };
        let mut parts = vec![];
        let mut id = None;
        if let Some((old, b)) = self.drawing.take() {
            let part = named(q, &old);
            id = Some(add(q, &part, b, "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", "application/vnd.ms-office.drawingml.diagramDrawing+xml")?);
            same_links(q, &old, &part);
            parts.push(part);
        }
        let part = named(q, &self.data_part);
        let b = self.data(id.as_deref());
        let id = add(q, &part, b, "diagramData", "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml")?;
        same_links(q, &self.data_part, &part);
        parts.push(part);
        Ok((id, parts))
    }
}

/// Writes over pieces of its texts and gives them a look; with `keep`, only the look. `None`, and
/// nothing changes, if some of them is not in its data.
pub fn replace(q: &mut Package, ids: &Node, rels: &Relationships, size: (f32, f32), found: &[Found<'_>], keep: bool, look: &[TextFormat]) -> Option<()> {
    let c = changed(q, ids, rels, size, found, keep, look)?;
    q.set(&c.data_part, c.data.write());
    if let Some((part, b)) = c.drawing {
        q.set(&part, b);
    }
    Some(())
}
/// The same without putting it in the file.
pub fn changed(q: &mut Package, ids: &Node, rels: &Relationships, size: (f32, f32), found: &[Found<'_>], keep: bool, look: &[TextFormat]) -> Option<Changed> {
    let mut o = open(q, ids, rels, size)?;
    // For each element, what changes in it.
    type Places<'a> = HashMap<u32, Vec<(BodyPos, BodyPos, &'a str)>>;
    let (mut in_data, mut in_drawing): (Places, Places) = Default::default();
    for (member, a, b, by) in found {
        let shape = o.shapes.iter().find(|s| s.member == *member)?;
        if a.p != b.p {
            return None;
        }
        let (w, one) = (*shape.from.get(a.p)?)?;
        let (words, from) = (&o.words[w], &shape.said[a.p]);
        let at = |x: &BodyPos| match one {
            Some(p) => BodyPos { p, i: x.i },
            None => {
                let whole = words.said.join("\n");
                let lead = |t: &str| t.len() - t.trim_start().len();
                words.place((x.i + lead(&whole)).saturating_sub(lead(from)))
            }
        };
        in_data.entry(words.of).or_default().push((at(a), at(b), by));
        in_drawing.entry(shape.of).or_default().push((*a, *b, by));
    }
    let change = |t: &mut Tree, places: Places, inside: Option<&str>| -> Option<()> {
        for (id, mut v) in places {
            // The same text may be drawn twice.
            v.sort_unstable_by_key(|x| std::cmp::Reverse((x.0, x.1)));
            v.dedup_by_key(|x| (x.0, x.1));
            let held = |t: &mut Tree, x: Elem| {
                let e = t.root.find_mut(id)?;
                Some(std::mem::replace(match inside { Some(k) => e.child_mut(k)?, None => e }, x))
            };
            // Out of the tree while it is changed, which needs the tree for what is new. It keeps its number.
            let empty = Elem::new(id, inside.unwrap_or("t"));
            let mut tx = held(t, empty)?;
            let prefix = pre(&tx);
            replace_found(t, &mut tx, v, keep, look, &prefix);
            held(t, tx)?;
        }
        Some(())
    };
    change(&mut o.data.1, in_data, None)?;
    if let Some((_, t)) = &mut o.drawing {
        change(t, in_drawing, Some("txBody"))?;
    }
    let (data_part, data) = o.data;
    Some(Changed { data, data_part, drawing: o.drawing.map(|(p, t)| (p, t.write())) })
}
