//! Pictures that are the content of a cell of an XLSX («Place in Cell» of Excel). The cell is a `#VALUE!` with a
//! `vm`, which leads through `xl/metadata.xml` and `xl/richData` to the picture.
use crate::shared_parts::SharedParts;
use crate::xml::Node;
use crate::{Package, Relationships};
use std::sync::Arc;

/// More than these are not looked at.
const MOST: usize = 100_000;

/// A picture, or `None` if that `vm` is of something else.
pub type Pictures = Vec<Option<Arc<CellPicture>>>;
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct CellPicture {
    pub data: Arc<Vec<u8>>,
    /// For who cannot see it.
    pub description: String,
}

fn number(n: Option<&str>) -> Option<usize> {
    n?.trim().parse().ok()
}
/// For each value of `vm`, from 1, the rich value it leads to.
fn rich_values(n: &Node) -> Vec<Option<usize>> {
    const NAME: &str = "XLRICHVALUE";
    let place = n.child("metadataTypes").and_then(|t| t.all_items("metadataType").position(|t| t.attr("name") == Some(NAME)));
    let (Some(place), Some(values)) = (place, n.child("valueMetadata")) else { return vec![] };
    let future: Vec<Option<usize>> = n
        .children
        .iter()
        .find(|f| f.is("futureMetadata") && f.attr("name") == Some(NAME))
        .map(|f| f.all_items("bk").take(MOST).map(|b| number(b.find("rvb")?.attr("i"))).collect())
        .unwrap_or_default();
    let one = |b: &Node| b.all_items("rc").find(|r| number(r.attr("t")) == Some(place + 1)).and_then(|r| *future.get(number(r.attr("v"))?)?);
    values.all_items("bk").take(MOST).map(one).collect()
}
/// The pictures of the cells of a workbook, by their `vm`. The bytes of each one are read once.
pub fn read(q: &mut Package, rels: &Relationships, metadata: &str, files: &mut SharedParts) -> Pictures {
    let part = |k: &str| rels.values().find(|r| r.kind == k && !r.external).map(|r| r.target.clone());
    let (Some(values), Some(shapes), Some(links)) = (part("rdRichValue"), part("rdRichValueStructure"), part("richValueRel")) else { return vec![] };
    let (Ok(meta), Ok(values), Ok(shapes), Ok(list)) = (q.xml(metadata), q.xml(&values), q.xml(&shapes), q.xml(&links)) else { return vec![] };
    let links = q.relationships(&links);
    // Of each structure, where the picture and its description are.
    let shapes: Vec<Option<(usize, Option<usize>)>> = shapes
        .all_items("s")
        .take(MOST)
        .map(|s| {
            let at = |k: &str| s.all_items("k").position(|x| x.attr("n") == Some(k));
            (s.attr("t") == Some("_localImage")).then(|| Some((at("_rvRel:LocalImageIdentifier")?, at("Text")))).flatten()
        })
        .collect();
    let list: Vec<Option<&str>> = list.all_items("rel").take(MOST).map(|r| r.rel("id")).collect();
    let values: Vec<&Node> = values.all_items("rv").take(MOST).collect();
    let mut known: std::collections::HashMap<usize, Option<Arc<CellPicture>>> = Default::default();
    let mut one = |i: usize| {
        let v = values.get(i)?;
        let (picture, text) = (*shapes.get(number(v.attr("s"))?)?)?;
        let field = |k: usize| v.all_items("v").nth(k).map(|x| x.text.as_str());
        let link = links.get((*list.get(number(field(picture))?)?)?).filter(|r| r.kind == "image" && !r.external)?;
        let description = text.and_then(field).unwrap_or_default().chars().take(4_000).collect();
        Some(Arc::new(CellPicture { data: files.get(q, &link.target)?, description }))
    };
    let mut v: Pictures = rich_values(&meta).into_iter().map(|i| i.and_then(|i| known.entry(i).or_insert_with(|| one(i)).clone())).collect();
    v.truncate(v.iter().rposition(Option::is_some).map_or(0, |i| i + 1));
    v
}

/// What the bytes of a picture are: how its file ends and its content type.
pub fn kind(b: &[u8]) -> Option<(&'static str, &'static str)> {
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => ("png", "image/png"),
        [0xFF, 0xD8, 0xFF, ..] => ("jpeg", "image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => ("gif", "image/gif"),
        [b'B', b'M', ..] => ("bmp", "image/bmp"),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => ("tiff", "image/tiff"),
        b if b.get(40..44) == Some(b" EMF") => ("emf", "image/x-emf"),
        _ => return None,
    })
}
/// How wide and high a PNG, GIF, BMP or JPEG says it is.
pub fn pixels(b: &[u8]) -> Option<(u32, u32)> {
    let big = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let small = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let size = match b {
        [0x89, b'P', b'N', b'G', ..] => (big(16)?, big(20)?),
        [b'G', b'I', b'F', ..] => (small(6)?, small(8)?),
        [b'B', b'M', ..] => (small(18)? | small(20)? << 16, (small(22)? | small(24)? << 16).cast_signed().unsigned_abs()),
        [0xFF, 0xD8, ..] => {
            let mut i = 2;
            // The parts before the picture: each one says how long it is.
            loop {
                let [0xFF, kind, a, z, ..] = *b.get(i..)? else { return None };
                if matches!(kind, 0xC0..=0xCF) && !matches!(kind, 0xC4 | 0xC8 | 0xCC) {
                    break (u16::from_be_bytes([*b.get(i + 7)?, *b.get(i + 8)?]) as u32, u16::from_be_bytes([*b.get(i + 5)?, *b.get(i + 6)?]) as u32);
                }
                i += 2 + u16::from_be_bytes([a, z]).max(2) as usize;
            }
        }
        _ => return None,
    };
    (size.0 > 0 && size.1 > 0).then_some(size)
}

#[cfg(test)]
mod tests {
    use super::pixels;
    #[test]
    fn sizes() {
        let png = [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &[0, 0, 1, 0, 0, 0, 0, 9]].concat();
        assert_eq!(pixels(&png), Some((256, 9)));
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 1, 0xFF, 0xC2, 0, 17, 8, 0, 5, 1, 2];
        assert_eq!(pixels(&jpeg), Some((258, 5)));
        assert_eq!(pixels(b"GIF89a\x03\0\x04\0"), Some((3, 4)));
        // Cut, without parts, or that says nothing.
        for k in 0..jpeg.len() {
            assert_eq!(pixels(&jpeg[..k]), None);
        }
        assert_eq!([pixels(&png[..20]), pixels(&[0xFF, 0xD8].repeat(9)), pixels(&[0xFF, 0xD8, 0xFF, 0, 0, 0].repeat(9)), pixels(b"GIF89a\0\0\x04\0")], [None; 4]);
    }
}
