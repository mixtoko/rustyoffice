//! What the SmartArts of a document say: written over in their data and in their drawing.
use super::*;
use ooxml::smartart::{self, Found};
use ooxml::text_edit::{BodyPos, TextFormat};
use ooxml::xml::Node;

fn ids_of(d: &Elem) -> Option<&Elem> {
    d.elems().next()?.child("graphic")?.child("graphicData")?.child("relIds")
}
fn ids_mut(d: &mut Elem) -> Option<&mut Elem> {
    d.elems_mut().next()?.child_mut("graphic")?.child_mut("graphicData")?.child_mut("relIds")
}

impl Editor {
    /// The drawings that are a SmartArt, in order: those of the text, and then those of the other parts.
    fn arts(&self) -> Vec<u32> {
        let mut v = vec![];
        for t in std::iter::once(&self.tree).chain(self.others.iter().map(|p| &p.tree)) {
            t.root.walk(&mut |e| {
                if e.is("drawing") && ids_of(e).is_some() {
                    v.push(e.id);
                }
            });
        }
        v
    }
    pub fn is_art(&self, id: u32) -> bool {
        self.root(id).find(id).filter(|e| e.is("drawing")).and_then(ids_of).is_some()
    }
    /// What names the parts of one, those it names, and its size in points.
    fn art_parts(&mut self, id: u32) -> Option<(Node, ooxml::Relationships, (f32, f32))> {
        let d = self.root(id).find(id)?;
        let size = d.elems().next()?.child("extent");
        let long = |k: &str| size.and_then(|x| x.attr(k)?.parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(0., |v| (v / 12_700.).clamp(0., 4000.));
        let (ids, size) = (ids_of(d)?.to_node(), (long("cx"), long("cy")));
        self.q.refresh();
        let from = self.part_at(id);
        Some((ids, self.q.relationships(&from), size))
    }
    /// Writes over what is found in a SmartArt, and gives it the new look. With `only`, the one with that number out of
    /// `only.1`, which is how many are seen. Returns how many.
    pub(super) fn replace_in_art(&mut self, id: u32, pattern: &search::Pattern, by: &str, only: Option<(usize, usize)>) -> R<usize> {
        const CANNOT: &str = "no se puede editar";
        let look = self.look_in_drawings();
        let keep = by.is_empty() && !look.is_empty();
        let Some((ids, rels, size)) = self.art_parts(id) else { return Ok(0) };
        let mut places = vec![];
        for t in smartart::texts(&mut self.q, &ids, &rels, size) {
            for (p, line) in t.said.iter().enumerate() {
                places.extend(pattern.replacements(line, by).into_iter().map(|(a, b, s)| (t.changes, t.member, BodyPos { p, i: a }, BodyPos { p, i: b }, s)));
            }
        }
        if let Some((k, n)) = only {
            // What is seen would not be what it says.
            if places.len() != n || k >= n || !places[k].0 {
                return Err(CANNOT.into());
            }
            places = vec![places.swap_remove(k)];
        }
        places.retain(|x| x.0);
        let locked = self.paragraph_of(id).is_none_or(|p| self.drawing_is_struck(p, id));
        if places.is_empty() || locked {
            return if only.is_some() { Err(CANNOT.into()) } else { Ok(0) };
        }
        let found: Vec<Found> = places.iter().map(|x| (x.1, x.2, x.3, x.4.as_str())).collect();
        let Some(new) = smartart::changed(&mut self.q, &ids, &rels, size, &found, keep, &look) else { return if only.is_some() { Err(CANNOT.into()) } else { Ok(0) } };
        let old: Vec<String> = std::iter::once(&new.data_part).chain(new.drawing.as_ref().map(|d| &d.0)).cloned().collect();
        let from = self.part_at(id);
        let (rel, parts) = new.apart(&mut self.q, &mut |q, p| !q.exists(p), &mut |q, part, b, kind, content| ooxml::parts::add_part(q, &from, part, b, kind, content)).map_err(err)?;
        self.arts_made.extend(parts.into_iter().chain(old));
        let p = self.paragraph_of(id).ok_or("no se encuentra el párrafo del objeto")?;
        let (pp, i, mut x) = self.place(p)?;
        let d = x.find_mut(id).and_then(ids_mut).ok_or("no se encuentra el objeto")?;
        d.set_attr("r:dm", &rel);
        self.unrecorded |= self.doc.track_changes;
        self.set_paragraph(pp, i, x);
        Ok(places.len())
    }
    /// The same in all of them, as a part of another step.
    pub(super) fn replace_in_arts(&mut self, pattern: &search::Pattern, by: &str, locked: &HashSet<u32>) -> R<usize> {
        let mut n = 0;
        for id in self.arts() {
            if self.paragraph_of(id).is_some_and(|p| !locked.contains(&p)) {
                n += self.replace_in_art(id, pattern, by, None)?;
            }
        }
        Ok(n)
    }
    /// Writes over one of the pieces found in a SmartArt: the number `k` of the `n` that are seen in it.
    pub fn replace_one_in_art(&mut self, sel: Selection, id: u32, de: &str, by: &str, (k, n): (usize, usize)) -> R<Selection> {
        let pattern = search::Pattern::new(de, self.search).map_err(|_| "la expresión regular no es válida")?;
        if self.paragraph_of(id).is_some_and(|p| self.protected_paragraphs().contains(&p)) {
            return Err("no se puede editar".into());
        }
        self.step(sel, false, |e| e.replace_in_art(id, &pattern, by, Some((k, n))).map(|_| sel))
    }
    /// Takes out of the package, to write it, the parts of those that say something else now. Returns which.
    pub(super) fn take_arts_out(&mut self) -> R<Vec<String>> {
        if self.arts_made.is_empty() {
            return Ok(vec![]);
        }
        let ours: HashSet<String> = self.arts_made.iter().map(|p| p.to_lowercase()).collect();
        let mut live = HashSet::new();
        let trees: Vec<(String, HashSet<String>)> = std::iter::once((&self.part, &self.tree)).chain(self.others.iter().map(|p| (&p.name, &p.tree))).map(|(name, t)| {
            let mut used = HashSet::new();
            t.root.walk(&mut |e| used.extend(e.attr("dm").filter(|_| e.is("relIds"))));
            (name.clone(), used)
        }).collect();
        for (name, mut used) in trees {
            let rels = self.q.relationships(&name);
            let is_ours = |r: &ooxml::Relationship| !r.external && ours.contains(&r.target.to_lowercase());
            if !rels.values().any(is_ours) {
                continue;
            }
            // The drawing of each is said by its data.
            let data: Vec<&String> = used.iter().filter_map(|i| rels.get(i)).filter(|r| !r.external).map(|r| &r.target).collect();
            let drawings: Vec<String> = data.into_iter().filter_map(|p| self.q.xml(p).ok()?.find("dataModelExt")?.attr("relId").map(String::from)).collect();
            used.extend(drawings);
            live.extend(rels.iter().filter(|(i, r)| is_ours(r) && used.contains(*i)).map(|r| r.1.target.to_lowercase()));
            ooxml::parts::edit(&mut self.q, &ooxml::parts::rels_path(&name), |a| {
                a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| !used.contains(&i) && rels.get(&i).is_some_and(is_ours))));
                Ok(())
            })
            .map_err(err)?;
        }
        let mut gone = vec![];
        for p in self.arts_made.iter().filter(|p| !live.contains(&p.to_lowercase())) {
            if self.q.exists(p) {
                self.q.delete(&ooxml::parts::rels_path(p));
                self.q.delete(p);
                gone.push(p.clone());
            }
        }
        Ok(gone)
    }
    fn look_in_drawings(&self) -> Vec<TextFormat> {
        let (f, mut v) = (&self.new_format, vec![]);
        v.extend(f.font.clone().map(TextFormat::Font));
        v.extend(f.size.map(TextFormat::Size));
        v.extend(f.bold.map(TextFormat::Bold));
        v.extend(f.italic.map(TextFormat::Italic));
        v.extend(f.underline.map(TextFormat::Underline));
        v.extend(f.strike.map(TextFormat::Strike));
        v.extend(f.color.map(|c| TextFormat::Color(Some(c))));
        v
    }
}
