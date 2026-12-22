//! Pictures of the headers and footers of a sheet (`&G`): a VML drawing where the name of each
//! shape says which zone it is of.
use crate::xml::Node;
use crate::Package;
use std::collections::HashMap;
use std::sync::Arc;

/// Points a side can have.
pub const MAX_SIDE: f32 = 5_000.;

/// The name of a place: left, centre and right of the header (0 to 2) and of the footer (3 to 5),
/// and the same for even pages (from 6) and the first one (from 12). `LH`, `CFEVEN`, `RHFIRST`.
pub fn name(place: u8) -> String {
    let p = place as usize;
    format!("{}{}{}", ["L", "C", "R"][p % 3], ["H", "F"][p / 3 % 2], ["", "EVEN", "FIRST"][p / 6 % 3])
}
pub fn place_of(id: &str) -> Option<u8> {
    (0..18).find(|p| name(*p).eq_ignore_ascii_case(id.trim()))
}

/// A measure of a VML style, in points.
fn points(s: &str) -> Option<f32> {
    let s = s.trim();
    let cut = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let n: f32 = s[..cut].trim().parse().ok()?;
    let k = match &s[cut..] {
        "pt" => 1.,
        "in" => 72.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "pc" => 12.,
        "" | "px" => 0.75,
        _ => return None,
    };
    Some(n * k).filter(|v| *v > 0. && *v <= MAX_SIDE)
}

/// A place, the size in points and the picture itself.
pub type Found = (u8, (f32, f32), Arc<Vec<u8>>);
/// Bytes of all the pictures of the headers of a file.
const MAX_BYTES: usize = 256 << 20;

/// What has been read of the headers of a file, by part: a picture or a drawing that many sheets
/// name is read and kept once.
#[derive(Debug, Default)]
pub struct Known {
    drawings: HashMap<String, Vec<(u8, (f32, f32), String)>>,
    pictures: HashMap<String, Option<Arc<Vec<u8>>>>,
    bytes: usize,
}
impl Known {
    fn picture(&mut self, q: &mut Package, part: &str) -> Option<Arc<Vec<u8>>> {
        let k = crate::normal(part);
        if let Some(x) = self.pictures.get(&k) {
            return x.clone();
        }
        let b = if self.bytes < MAX_BYTES { q.part(part).ok() } else { None };
        let b = b.filter(|b| self.bytes + b.len() <= MAX_BYTES).map(Arc::new);
        self.bytes += b.as_ref().map_or(0, |b| b.len());
        self.pictures.insert(k, b.clone());
        b
    }
    /// The pictures of a drawing of headers, by place, each place once.
    pub fn read(&mut self, q: &mut Package, part: &str) -> Vec<Found> {
        let k = crate::normal(part);
        if !self.drawings.contains_key(&k) {
            let v = places(q, part);
            self.drawings.insert(k.clone(), v);
        }
        let list = self.drawings.get(&k).cloned().unwrap_or_default();
        list.into_iter().filter_map(|(p, size, target)| Some((p, size, self.picture(q, &target)?))).collect()
    }
}
/// The places of a drawing, with the size and the part of their pictures.
fn places(q: &mut Package, part: &str) -> Vec<(u8, (f32, f32), String)> {
    let Ok(n) = q.xml(part) else { return vec![] };
    let rels = q.relationships(part);
    let mut found: Vec<(u8, (f32, f32), String)> = vec![];
    n.walk(&mut |e: &Node| {
        let Some(p) = e.attr("id").filter(|_| e.is("shape")).and_then(place_of).filter(|p| found.iter().all(|x| x.0 != *p)) else { return };
        let side = |k: &str| e.attr("style")?.split(';').filter_map(|x| x.split_once(':')).find(|x| x.0.trim() == k).and_then(|x| points(x.1));
        let picture = e.child("imagedata").and_then(|i| i.attr("relid").or_else(|| i.rel("id"))).and_then(|i| rels.get(i)).filter(|r| !r.external);
        if let (Some(w), Some(h), Some(r)) = (side("width"), side("height"), picture) {
            found.push((p, (w, h), r.target.clone()));
        }
    });
    found.sort_by_key(|x| x.0);
    found
}

#[test]
fn names_and_measures() {
    assert_eq!([0, 4, 8, 17].map(name), ["LH", "CF", "RHEVEN", "RFFIRST"]);
    assert_eq!((place_of("cfeven"), place_of("LX")), (Some(10), None));
    assert!(points("12in") == Some(864.) && points("8").is_some_and(|v| v == 6.) && points("x").is_none() && points("é%").is_none());
}
