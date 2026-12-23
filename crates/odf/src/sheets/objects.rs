//! Documents inside of a sheet. In an ODS they are frames like those of the charts, and in an
//! XLSX they are in the `oleObjects` of the sheet and in its VML drawing, with the controls.
use crate::objects::Object;
use ooxml::form_controls::{Control, Kind};
use ooxml::{sheet_objects as so, stand_in};
use std::collections::HashMap;
use std::sync::Arc;

/// An object of an ODS on its way to an XLSX.
pub struct Inside {
    pub object: Object,
    /// Its picture as it comes, with a number that is its own.
    pub seen: Option<(usize, Arc<Vec<u8>>)>,
    /// How the picture is called in the XLSX, once the size it is shown at is known.
    pub picture: String,
}
impl Inside {
    /// What goes over the cells, before knowing where.
    pub fn control(&self) -> Control {
        Control { kind: Kind::Object, text: self.object.prog.clone(), ..Default::default() }
    }
}
/// The parts of a package where the objects of a sheet are said.
#[derive(Default)]
pub struct Said {
    /// For the VML drawing, and its relationships.
    pub shapes: String,
    pub shape_rels: String,
    /// The `oleObjects` of the sheet, and its relationships.
    pub list: String,
    pub rels: String,
    /// Name, content and type.
    pub parts: Vec<(String, Vec<u8>, &'static str)>,
}
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// `v` are the objects with their corners and their size in points. The shapes have numbers from
/// `first`, and the relationships of the sheet, from `rel`. `made` has the parts of all the sheets
/// of the book by their content, as the copies of a sheet have the same.
pub fn said(v: &[(Control, (f64, f64), Inside)], first: usize, rel: usize, made: &mut HashMap<u128, String>) -> Said {
    use std::fmt::Write;
    let mut s = Said::default();
    if v.is_empty() {
        return s;
    }
    s.shapes.push_str(so::SHAPE_TYPE);
    s.list.push_str("<oleObjects>");
    for (k, (c, size, o)) in v.iter().enumerate() {
        let number = first + k;
        let (data, picture, own) = (rel + 2 * k, rel + 2 * k + 1, k + 1);
        let image = o.picture.rsplit('/').next().unwrap_or("");
        s.shapes += &so::shape(c, &format!("_x0000_s{number}"), &format!("rId{own}"), *size, number);
        let _ = write!(s.shape_rels, "<Relationship Id=\"rId{own}\" Type=\"{R}/image\" Target=\"../media/{image}\"/>");
        s.list += &so::listed(c, "", number as u32, &format!("rId{data}"), &format!("rId{picture}"));
        let (count, content) = (made.len(), o.object.content());
        let new = !made.contains_key(&content);
        let name = made.entry(content).or_insert_with(|| o.object.part(count)).clone();
        let _ = write!(s.rels, "<Relationship Id=\"rId{data}\" Type=\"{R}/{}\" Target=\"../embeddings/{name}\"/><Relationship Id=\"rId{picture}\" Type=\"{R}/image\" Target=\"../media/{image}\"/>", o.object.relationship());
        if new {
            s.parts.push((format!("xl/embeddings/{name}"), o.object.data.to_vec(), o.object.content_type()));
        }
    }
    s.list.push_str("</oleObjects>");
    s
}
/// The pictures of the objects of an XLSX that is being written.
pub struct Pictures {
    /// By the number of the one that comes, and what is behind it.
    names: HashMap<(Option<usize>, Option<stand_in::Key>), String>,
    /// What may still be taken by the same one for several objects.
    copies: usize,
    used: std::collections::HashSet<usize>,
}
impl Default for Pictures {
    fn default() -> Self {
        Pictures { names: HashMap::new(), copies: crate::objects::MAX_COPIES, used: Default::default() }
    }
}
impl Pictures {
    /// How the one of an object seen at that size in points is called, and its content if it is new.
    pub fn of(&mut self, o: &Inside, (w, h): (f64, f64)) -> (String, Option<Vec<u8>>) {
        let k = o.object.key((w as f32, h as f32));
        let mut from = o.seen.as_ref();
        // One that says nothing stretches to the size of each frame: it is there once.
        let nothing = from.is_none_or(|s| stand_in::is(&s.1));
        let k = nothing.then(|| if from.is_some() { stand_in::Key::new(k.content, (1., 1.)) } else { k });
        if let Some(n) = self.names.get(&(from.map(|s| s.0), k)) {
            return (n.clone(), None);
        }
        let real = o.object.key((w as f32, h as f32));
        if let Some((n, b)) = from.filter(|_| nothing) {
            if !self.used.insert(*n) {
                match self.copies.checked_sub(b.len()) {
                    Some(left) => self.copies = left,
                    None => from = None,
                }
            }
        }
        let k = if from.is_none() { Some(real) } else { k };
        if let Some(n) = self.names.get(&(from.map(|s| s.0), k)) {
            return (n.clone(), None);
        }
        let b = match (from, nothing) {
            (Some((_, b)), false) => b.to_vec(),
            (Some((_, b)), true) => stand_in::marked(b, &real),
            (None, _) => stand_in::marked(stand_in::NO_PICTURE, &real),
        };
        let name = format!("xl/media/object{}.{}", self.names.len() + 1, extension(&b).unwrap_or("png"));
        self.names.insert((from.map(|s| s.0), k), name.clone());
        (name, Some(b))
    }
}
/// Extension of a picture of an object, by what it is.
pub fn extension(b: &[u8]) -> Option<&'static str> {
    crate::objects::is_metafile(b).then_some(crate::objects::METAFILE_EXT).or(crate::text::extension(b))
}
