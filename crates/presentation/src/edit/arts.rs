//! What the SmartArts of a slide say: found and written over in their data and in their drawing.
use super::*;
use super::more::Match;
use ooxml::smartart::{self, Found};
use ooxml::xml::Node;

/// A SmartArt of a slide: its frame, what names its parts and its size in points.
type Art = (u32, Node, (f32, f32));

fn arts_of(e: &Elem, v: &mut Vec<Art>) {
    for f in e.elems() {
        match f.local() {
            "graphicFrame" => {
                let ids = f.child("graphic").and_then(|g| g.child("graphicData")).and_then(|d| d.child("relIds"));
                let size = f.child("xfrm").and_then(|x| x.child("ext"));
                v.extend(ids.map(|r| (f.id, r.to_node(), (more::num(size, "cx"), more::num(size, "cy")))));
            }
            "grpSp" => arts_of(f, v),
            _ => {}
        }
    }
}

impl Editor {
    fn arts(&mut self, i: usize) -> Vec<Art> {
        let mut v = vec![];
        if let Some(t) = self.xml(i).ok().and_then(|x| tree_of(&x.0.root)) {
            arts_of(t, &mut v);
        }
        v
    }
    /// What each of them says, by its frame. Kept: looking for something asks for all of them at every letter, and one that
    /// changes gets parts with another name.
    pub(crate) fn art_texts(&mut self, i: usize) -> Vec<(u32, Arc<Vec<smartart::Text>>)> {
        let arts = self.arts(i);
        if arts.is_empty() {
            return vec![];
        }
        let Ok(rels) = self.rels(i) else { return vec![] };
        let mut v = vec![];
        for (id, ids, size) in arts {
            let Some(part) = ids.rel("dm").and_then(|r| rels.get(r)).filter(|r| !r.external).map(|r| r.target.clone()) else { continue };
            let said = match self.art_said.get(&part) {
                Some(t) => t.clone(),
                None => {
                    self.q.refresh();
                    let t = Arc::new(smartart::texts(&mut self.q, &ids, &rels, size));
                    self.art_said.insert(part, t.clone());
                    t
                }
            };
            v.push((id, said));
        }
        v
    }
    /// Another text (unless `keep`), another look or both for what was found in one of them.
    pub(crate) fn replace_in_art(&mut self, v: &[(&Match, String)], keep: bool, format: &[TextFormat]) -> R<()> {
        const GONE: &str = "el texto ya no está";
        let Some((i, shape)) = v.first().map(|x| (x.0.slide, x.0.shape)) else { return Ok(()) };
        let (_, ids, size) = self.arts(i).into_iter().find(|a| a.0 == shape).ok_or(GONE)?;
        let rels = self.rels(i)?;
        let found: Vec<Found> = v.iter().map(|(x, by)| (x.body as usize, x.from, x.until, by.as_str())).collect();
        self.q.refresh();
        let new = smartart::changed(&mut self.q, &ids, &rels, size, &found, keep, format).ok_or("no se puede editar")?;
        let old: Vec<String> = std::iter::once(&new.data_part).chain(new.drawing.as_ref().map(|d| &d.0)).cloned().collect();
        let dir = dir_of(&self.d(i).ok_or("no existe esa diapositiva")?.part).to_string();
        self.make(None, |e| {
            let mut tree = e.touch(i)?.1.clone();
            let (used, added) = (&mut e.used, &mut e.added);
            let (id, parts) = new.apart(&mut e.q, &mut |q, p| !q.exists(p) && used.insert(key(p)), &mut |q, part, b, kind, content| {
                q.set(part, b);
                added.push((part.to_string(), content.to_string()));
                Ok::<_, String>(add_rel(&mut tree, &dir, kind, part, false))
            })?;
            e.charts.extend(parts);
            e.charts.extend(old.iter().cloned());
            let x = e.touch(i)?;
            x.1 = tree;
            let f = x.0.root.find_mut(shape).and_then(|f| f.child_mut("graphic")).and_then(|g| g.child_mut("graphicData")).and_then(|d| d.child_mut("relIds")).ok_or(GONE)?;
            f.set_attr("r:dm", &id);
            // A copy may still show the ones before.
            let mut still = HashSet::new();
            x.0.root.walk(&mut |e| still.extend(e.attr("dm").filter(|_| e.is("relIds"))));
            let all = list_rels(&x.1, &dir);
            if !all.iter().any(|(id, r)| still.contains(id) && r.target == old[0]) {
                x.1.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").and_then(|i| all.get(&i)).is_some_and(|r| !r.external && old.contains(&r.target))));
            }
            Ok(())
        })
    }
}
