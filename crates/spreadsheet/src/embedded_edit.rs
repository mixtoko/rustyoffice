//! Documents inside of a sheet: new ones, another content for one, and taking them away. They
//! are one kind of what is over the cells ([`Kind::Object`]), and they move, are chosen and are
//! copied as the controls are. As Excel writes them: a line in the `oleObjects` of the sheet,
//! which has its place and its picture, and a shape in the VML drawing for the older ones.
use crate::controls::{corners, spot, Control, Kind};
use crate::controls_edit::{drop_inside, holds, prefix, CANNOT};
use crate::controls_move::shape_id;
use crate::dump::{insert, ORDER};
use crate::edit::{err, Editor, R};
use crate::Workbook;
use ooxml::embedded::{self, MAX_BYTES, MAX_OBJECTS};
use ooxml::form_controls::well_formed;
use ooxml::parts::{add_part, add_relationship, edit, rels_path};
use ooxml::sheet_objects as so;
use ooxml::tree::{Child, Elem, Tree};
use ooxml::Package;
use std::collections::HashSet;
use std::sync::Arc;

const GONE: &str = "el objeto ya no está en el documento";

fn free(q: &Package, name: &str, ext: &str) -> String {
    (1..).map(|n| format!("xl/{name}{n}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default()
}
/// Extension and type of what an object has inside.
fn data_type(b: &[u8]) -> (&'static str, &'static str) {
    embedded::format(b).map_or(("bin", "application/vnd.openxmlformats-officedocument.oleObject"), |f| (f.ext, f.content))
}
/// The name an element gives to its relationship: `r:id`, with the prefix of the file.
fn set_rel(e: &mut Elem, id: &str) {
    let key = e.list().into_iter().map(|x| x.0).find(|k| k.ends_with(":id")).map(String::from);
    if key.is_none() {
        e.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
    }
    e.set_attr(key.as_deref().unwrap_or("r:id"), id);
}
/// Whether that element is the line of the object with that shape.
fn is_line(e: &Elem, id: &str) -> bool {
    e.is("oleObject") && e.attr("shapeId").is_some_and(|s| shape_id(&s) == id)
}

impl Editor {
    /// What an object has inside.
    pub fn embedded_data(&mut self, l: &Workbook, i: usize, k: usize) -> Option<Vec<u8>> {
        let part = l.sheets.get(i)?.controls.get(k).filter(|c| c.kind == Kind::Object)?.part.clone()?;
        self.package.refresh();
        self.package.part(&part).ok().filter(|b| b.len() <= MAX_BYTES)
    }
    /// What tells an object apart while the workbook is open, whatever changes around it.
    pub fn embedded_mark(&self, l: &Workbook, i: usize, k: usize) -> Option<String> {
        let c = l.sheets.get(i)?.controls.get(k).filter(|c| c.kind == Kind::Object)?;
        Some(format!("{} {}", self.parts.get(i)?, c.id))
    }
    /// Puts an object over the cells, in that box in pixels of the sheet. `prog` is the program it
    /// is of. Returns its place in the list.
    pub fn insert_embedded(&mut self, l: &mut Workbook, i: usize, at: [f64; 4], b: Vec<u8>, prog: &str, picture: Vec<u8>) -> R<usize> {
        self.takes_controls(l, i)?;
        if b.len() > MAX_BYTES {
            return Err("el objeto es demasiado grande".into());
        }
        if l.sheets[i].controls.iter().filter(|c| c.kind == Kind::Object).count() >= MAX_OBJECTS {
            return Err("No caben más objetos".into());
        }
        let mut c = Control { kind: Kind::Object, anchor: corners(&l.sheets[i], at), text: prog.chars().take(200).collect(), ..Default::default() };
        self.whole(l, (i, spot(&c)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let sheet = s.parts[i].clone();
            let drawing = match s.control_drawing(l, i) {
                Some(d) => d,
                None => s.new_control_drawing(i)?,
            };
            let (part, data) = s.object_part(&sheet, b)?;
            let (image, own) = s.object_picture(&sheet, picture.clone())?;
            let shown = add_relationship(&mut s.package, &drawing, &image, "image").map_err(err)?;
            let number = s.new_shape(i, &drawing, ("_x0000_t75", so::SHAPE_TYPE), |id, z| so::shape(&c, id, &shown, (at[2] * 0.75, at[3] * 0.75), z))?;
            (c.id, c.part, c.picture) = (shape_id(&number.to_string()), Some(part), Some(Arc::new(picture)));
            s.with_listed(i, |a| {
                let pre = prefix(&a.root);
                let mut line = Some(Child::E(a.from_text(&so::listed(&c, &pre, number, &data, &own))));
                a.root.walk_mut(&mut |e| {
                    if e.is("oleObjects") {
                        e.children.extend(line.take());
                    }
                });
                if line.is_some() {
                    let mut e = a.new(&format!("{pre}oleObjects"));
                    e.children.extend(line);
                    insert(&mut a.root, e, ORDER);
                }
                Ok(())
            })?;
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            v.push(c);
            Ok(v.len() - 1)
        })
    }
    /// Another content for an object, with its picture; its box too, if it changes.
    #[allow(clippy::too_many_arguments)]
    pub fn set_embedded(&mut self, l: &mut Workbook, i: usize, k: usize, b: Vec<u8>, prog: &str, picture: Vec<u8>, to: Option<[f64; 4]>) -> R<()> {
        self.takes_controls(l, i)?;
        if b.len() > MAX_BYTES {
            return Err("el objeto es demasiado grande".into());
        }
        let old = l.sheets[i].controls.get(k).filter(|c| c.kind == Kind::Object).ok_or(GONE)?.clone();
        self.whole(l, (i, spot(&old)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let sheet = s.parts[i].clone();
            let (part, data) = s.object_part(&sheet, b)?;
            let (image, own) = s.object_picture(&sheet, picture.clone())?;
            let mut before: Vec<String> = old.part.iter().cloned().collect();
            let mut any = false;
            let rels = s.package.relationships(&sheet);
            s.with_listed(i, |a| {
                a.root.walk_mut(&mut |e| {
                    if !is_line(e, &old.id) {
                        return;
                    }
                    any = true;
                    e.set_attr("progId", prog);
                    set_rel(e, &data);
                    // It said it was a link, or shown as an icon.
                    ["link", "oleUpdate", "dvAspect"].iter().for_each(|k| e.remove_attr(k));
                    if let Some(p) = e.child_mut("objectPr") {
                        let id = p.list().into_iter().find(|x| x.0.ends_with(":id")).map(|x| x.1.to_string());
                        before.extend(id.and_then(|i| rels.get(&i)).filter(|r| !r.external && r.kind == "image").map(|r| r.target.clone()));
                        set_rel(p, &own);
                    }
                });
                Ok(())
            })?;
            if !any {
                return Err(GONE.into());
            }
            let drawing = s.control_drawing(l, i);
            if let Some(d) = &drawing {
                let rels = s.package.relationships(d);
                let shown = add_relationship(&mut s.package, d, &image, "image").map_err(err)?;
                let mut a = Tree::read(&well_formed(s.package.part(d).map_err(err)?)).map_err(|_| CANNOT)?;
                let mut new = Some(a.from_text(&format!("<v:imagedata xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" o:relid=\"{shown}\"/>")));
                if let Some(e) = a.root.elems_mut().find(|e| e.is("shape") && e.attr("id").as_deref() == Some(&old.id)) {
                    if let Some(at) = e.children.iter().position(|h| matches!(h, Child::E(x) if x.is("imagedata"))) {
                        if let Child::E(x) = &e.children[at] {
                            before.extend(x.attr("relid").and_then(|i| rels.get(&i)).filter(|r| !r.external && r.kind == "image").map(|r| r.target.clone()));
                        }
                        e.children.remove(at);
                    }
                    e.children.splice(0..0, new.take().map(Child::E));
                    // It said so of a link.
                    if let Some(d) = e.child_mut("ClientData") {
                        d.remove("DDE");
                    }
                }
                s.package.set(d, a.write());
            }
            s.let_go(&[Some(sheet), drawing], &before)?;
            let anchor = to.map_or(old.anchor, |b| corners(&l.sheets[i], b));
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            v[k] = Control { text: prog.chars().take(200).collect(), link: String::new(), part: Some(part), picture: Some(Arc::new(picture)), anchor, ..old.clone() };
            if anchor != old.anchor {
                let v = l.sheets[i].controls.clone();
                s.write_controls(l, i, &v, &[k])?;
            }
            Ok(())
        })
    }
    /// The part of a content, with its relationship from the sheet.
    fn object_part(&mut self, sheet: &str, b: Vec<u8>) -> R<(String, String)> {
        let (ext, content) = data_type(&b);
        let (q, kind) = (&mut self.package, embedded::relationship(&b));
        let part = free(q, "embeddings/oleObject", ext);
        let id = add_part(q, sheet, &part, b, kind, content).map_err(err)?;
        Ok((part, id))
    }
    pub(crate) fn object_picture(&mut self, sheet: &str, b: Vec<u8>) -> R<(String, String)> {
        let (ext, content) = crate::logos::kind_of(&b).unwrap_or(("emf", "image/x-emf"));
        let q = &mut self.package;
        let part = free(q, "media/object", ext);
        let id = add_part(q, sheet, &part, b, "image", content).map_err(err)?;
        Ok((part, id))
    }
    /// The lines of an object already without its shape, and its parts.
    pub(crate) fn unlist_object(&mut self, i: usize, c: &Control, drawing: &str, mut old: Vec<String>) -> R<()> {
        let sheet = self.parts[i].clone();
        let rels = self.package.relationships(&sheet);
        old.extend(c.part.clone());
        self.with_listed(i, |a| {
            a.root.walk(&mut |e| {
                if is_line(e, &c.id) {
                    let id = e.child("objectPr").and_then(|p| p.list().into_iter().find(|x| x.0.ends_with(":id")).map(|x| x.1.to_string()));
                    old.extend(id.and_then(|i| rels.get(&i)).filter(|r| !r.external && r.kind == "image").map(|r| r.target.clone()));
                }
            });
            drop_inside(&mut a.root, "oleObjects", &|e| holds(e, &|e| is_line(e, &c.id)));
            // A list with nothing is not valid.
            drop_inside(&mut a.root, "", &|e| holds(e, &|x| x.is("oleObjects")) && !holds(e, &|x| x.is("oleObject")));
            Ok(())
        })?;
        self.let_go(&[Some(sheet), Some(drawing.into())], &old)
    }
    /// Takes away the relationships of `from` to those parts that nothing in them uses, and the
    /// parts that nothing else is related to.
    pub(crate) fn let_go(&mut self, from: &[Option<String>], parts: &[String]) -> R<()> {
        let q = &mut self.package;
        for f in from.iter().flatten() {
            let text = q.part(f).map_err(err)?;
            let text = String::from_utf8_lossy(&text);
            let ids: Vec<String> = q.relationships(f).iter().filter(|(id, r)| !r.external && parts.contains(&r.target) && !text.contains(&format!("\"{id}\"")) && !text.contains(&format!("'{id}'"))).map(|x| x.0.clone()).collect();
            if !ids.is_empty() {
                edit(q, &rels_path(f), |a| {
                    a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| ids.contains(&i))));
                    Ok(())
                })
                .map_err(err)?;
            }
        }
        // Those that have relationships, by the names of their lists.
        let lists: Vec<String> = q.names().filter_map(|n| Some(n.strip_suffix(".rels")?.replacen("_rels/", "", 1))).collect();
        let used: HashSet<String> = lists.iter().flat_map(|n| q.relationships(n).into_values()).filter(|r| !r.external).map(|r| r.target.to_ascii_lowercase()).collect();
        let gone: HashSet<String> = parts.iter().filter(|p| p.starts_with("xl/") && q.exists(p) && !used.contains(&p.to_ascii_lowercase())).map(|p| p.to_ascii_lowercase()).collect();
        if gone.is_empty() {
            return Ok(());
        }
        parts.iter().filter(|p| gone.contains(&p.to_ascii_lowercase())).for_each(|p| q.delete(p));
        edit(q, "[Content_Types].xml", |a| {
            a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("PartName").is_some_and(|t| gone.contains(&t.trim_start_matches('/').to_ascii_lowercase()))));
            Ok(())
        })
        .map_err(err)
    }
}

#[cfg(test)]
#[path = "embedded_edit_tests.rs"]
mod tests;
