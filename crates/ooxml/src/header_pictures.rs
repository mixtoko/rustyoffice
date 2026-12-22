//! Pictures of the headers and footers of a sheet (`&G`): a VML drawing where the name of each
//! shape says which zone it is of.
use crate::xml::Node;
use crate::Package;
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
/// The pictures of a drawing of headers, by place, each place once.
pub fn read(q: &mut Package, part: &str) -> Vec<Found> {
    let mut v: Vec<Found> = vec![];
    if let Ok(n) = q.xml(part) {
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
        // The same one in several places is read once.
        let mut known: Vec<(String, Arc<Vec<u8>>)> = vec![];
        for (p, size, target) in found {
            let data = match known.iter().find(|k| k.0 == target) {
                Some(k) => k.1.clone(),
                None => {
                    let Ok(b) = q.part(&target) else { continue };
                    let b = Arc::new(b);
                    known.push((target, b.clone()));
                    b
                }
            };
            v.push((p, size, data));
        }
        v.sort_by_key(|x| x.0);
    }
    v
}

#[test]
fn names_and_measures() {
    assert_eq!([0, 4, 8, 17].map(name), ["LH", "CF", "RHEVEN", "RFFIRST"]);
    assert_eq!((place_of("cfeven"), place_of("LX")), (Some(10), None));
    assert!(points("12in") == Some(864.) && points("8").is_some_and(|v| v == 6.) && points("x").is_none() && points("é%").is_none());
}
