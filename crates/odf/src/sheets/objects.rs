//! Documents inside of a sheet. In an ODS they are frames like those of the charts, and in an
//! XLSX they are in the `oleObjects` of the sheet and in its VML drawing, with the controls.
use crate::objects::Object;
use ooxml::form_controls::{Control, Kind};
use ooxml::sheet_objects as so;

/// An object of an ODS on its way to an XLSX.
pub struct Inside {
    pub object: Object,
    /// Its picture as it comes.
    pub seen: Vec<u8>,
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
/// `first`, the relationships of the sheet, from `rel`, and the parts, from `part`.
pub fn said(v: &[(Control, (f64, f64), Inside)], first: usize, rel: usize, part: usize) -> Said {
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
        let same = v[..k].iter().position(|x| std::sync::Arc::ptr_eq(&x.2.object.data, &o.object.data));
        let name = o.object.part(part + same.unwrap_or(k));
        let _ = write!(s.rels, "<Relationship Id=\"rId{data}\" Type=\"{R}/{}\" Target=\"../embeddings/{name}\"/><Relationship Id=\"rId{picture}\" Type=\"{R}/image\" Target=\"../media/{image}\"/>", o.object.relationship());
        if same.is_none() {
            s.parts.push((format!("xl/embeddings/{name}"), o.object.data.to_vec(), o.object.content_type()));
        }
    }
    s.list.push_str("</oleObjects>");
    s
}
/// A picture for one that has none.
pub fn none() -> Vec<u8> {
    ooxml::stand_in::NO_PICTURE.to_vec()
}
/// Extension of a picture of an object, by what it is.
pub fn extension(b: &[u8]) -> Option<&'static str> {
    crate::objects::is_metafile(b).then_some(crate::objects::METAFILE_EXT).or(crate::text::extension(b))
}
