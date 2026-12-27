//! Where a drawing is and how big, in parts of the page. Word says the place twice: as a part, for
//! itself, and as a distance, for others; and the size only once more, beside the one in figures.
//! Here all is moved and measured in points: what is changed is said only that way, and the rest stays.
use super::objects::{frame, frame_mut};
use super::*;

const PLACES: [&str; 2] = ["positionH", "positionV"];
const SIZES: [(&str, &str); 2] = [("sizeRelH", "cx"), ("sizeRelV", "cy")];

/// How the places were said, and the size there was.
pub(super) struct Said {
    places: Vec<(&'static str, Elem, String)>,
    size: [Option<String>; 2],
}
fn as_distance(x: &Elem, k: &str) -> Option<Elem> {
    x.child("Fallback")?.child(k).cloned()
}
/// What a place says, whatever its prefixes.
fn place(m: &Elem, k: &str) -> Option<String> {
    let p = m.child(k)?;
    Some(format!("{:?} {:?}", p.attr("relativeFrom"), p.elems().map(|x| (x.local().to_string(), x.text())).collect::<Vec<_>>()))
}
fn size(m: &Elem) -> [Option<String>; 2] {
    SIZES.map(|(_, k)| m.child("extent")?.attr(k).map(|v| v.to_string()))
}
/// The places as distances only.
pub(super) fn plain(d: &mut Elem) -> Option<Said> {
    let m = frame_mut(d)?;
    let mut places = vec![];
    for k in PLACES.into_iter().filter(|k| m.child(k).is_none()).collect::<Vec<_>>() {
        for h in &mut m.children {
            let Child::E(x) = h else { continue };
            if let Some(p) = Some(&*x).filter(|x| x.is("AlternateContent")).and_then(|x| as_distance(x, k)) {
                places.push((k, std::mem::replace(x, p)));
                break;
            }
        }
    }
    let places = places.into_iter().filter_map(|(k, x)| Some((k, x, place(m, k)?))).collect();
    Some(Said { places, size: size(m) })
}
/// Puts back how what has not changed was said, and takes away the parts of what has.
pub(super) fn back(d: &mut Elem, said: Option<Said>) {
    let (Some(m), Some(said)) = (frame_mut(d), said) else { return };
    for (k, x, was) in said.places {
        if place(m, k).is_some_and(|now| now == was) {
            if let Some(p) = m.child_mut(k) {
                *p = x;
            }
        }
    }
    let now = size(m);
    for (i, (k, _)) in SIZES.iter().enumerate() {
        if now[i] != said.size[i] {
            m.remove(k);
        }
    }
}
/// A copy to look at, with its places as distances, if they are not.
pub(super) fn seen(d: &Elem) -> Option<Elem> {
    frame(d)?.child("AlternateContent")?;
    let mut d = d.clone();
    plain(&mut d);
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::super::tracked_wide_tests::{bytes_of, open};
    use super::*;

    const RELATIVE: &str = r#"<w:p><w:r><w:drawing><wp:anchor xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" simplePos="0" relativeHeight="2"><wp:simplePos x="0" y="0"/><mc:AlternateContent><mc:Choice Requires="wp14"><wp:positionH relativeFrom="page"><wp14:pctPosHOffset>20000</wp14:pctPosHOffset></wp:positionH></mc:Choice><mc:Fallback><wp:positionH relativeFrom="page"><wp:posOffset>1270000</wp:posOffset></wp:positionH></mc:Fallback></mc:AlternateContent><wp:positionV relativeFrom="paragraph"><wp:posOffset>127000</wp:posOffset></wp:positionV><wp:extent cx="1270000" cy="635000"/><wp:wrapNone/><wp:docPr id="8" name="S"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:spPr><a:prstGeom prst="rect"/></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic><wp14:sizeRelH relativeFrom="page"><wp14:pctWidth>20000</wp14:pctWidth></wp14:sizeRelH><wp14:sizeRelV relativeFrom="page"><wp14:pctHeight>8000</wp14:pctHeight></wp14:sizeRelV></wp:anchor></w:drawing></w:r></w:p><w:p/>"#;

    /// It was at the left edge, and could not be moved.
    #[test]
    fn a_drawing_in_a_part_of_the_page() {
        let xml = |e: &mut Editor| String::from_utf8(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
        let start = || {
            let e = open(&bytes_of(RELATIVE));
            let mut id = 0;
            e.tree.root.walk(&mut |x| if x.is("drawing") { id = x.id });
            (e, id)
        };
        let (e, id) = start();
        assert_eq!(e.frame_position(id).unwrap().h, (RelativeTo::of_word("page"), crate::Place::Offset(100.)));
        let mut anchors = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| anchors.extend(p.chunks.iter().filter_map(|r| if let RunContent::Object(o) = &r.content { o.anchor.as_ref().map(|a| a.h.1) } else { None })));
        assert_eq!(anchors, [crate::Place::Offset(100.)]);
        // Taller: only its height stops being a part.
        let (mut e, id) = start();
        e.object_size((e.start(), e.start()), id, 100., 80.).unwrap();
        let x = xml(&mut e);
        assert!(x.contains("pctPosHOffset") && x.contains("sizeRelH") && !x.contains("sizeRelV"), "{x}");
        let (mut e, id) = start();
        let to = e.start().p;
        e.move_object((e.start(), e.start()), id, 30., to, 10.).unwrap();
        let x = xml(&mut e);
        assert!(!x.contains("pctPosHOffset") && x.contains("<wp:posOffset>381000</wp:posOffset>") && x.contains("sizeRelH") && x.contains("sizeRelV"), "{x}");
        e.undo(false);
        assert!(xml(&mut e).contains("pctPosHOffset"));
    }
}
