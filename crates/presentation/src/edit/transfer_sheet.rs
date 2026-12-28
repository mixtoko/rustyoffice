//! Shapes that go from a spreadsheet to the clipboard and back: the same bytes as those of the
//! slides, so that a slide or a text takes them as shapes, with a mark to know them by in a sheet.
use super::transfer::{chart_record, find, read_chart, record, records, rename_prefixes, MAGIC, MAX_TOTAL};
use super::*;
use ooxml::tree::Tree;

const SLIDE: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// A shape of a sheet. Its XML has the prefixes `xdr`, `a` and `r`, and does not declare them.
pub struct SheetShape {
    pub xml: String,
    /// Identifiers with the pictures they are of (extension and bytes) and with the links, which are also
    /// the addresses of the pictures that are outside.
    pub pictures: Vec<(String, String, Vec<u8>)>,
    pub links: Vec<(String, String)>,
    /// Identifiers with the charts they are of (their part and their workbook).
    pub charts: Vec<(String, Vec<u8>, Vec<u8>)>,
    /// In points.
    pub size: (f32, f32),
}
/// The properties that a shape has in a slide and not in a sheet.
fn with_slide_properties(e: &mut Elem, new: &mut dyn FnMut() -> Elem) {
    e.walk_mut(&mut |e| {
        if ["nvSpPr", "nvCxnSpPr", "nvGrpSpPr", "nvPicPr", "nvGraphicFramePr"].iter().any(|n| e.is(n)) && e.child("nvPr").is_none() {
            e.children.push(Child::E(new()));
        }
    });
}
/// Copied shapes with what they name.
fn packed(xml: &str, pictures: &[(String, String, Vec<u8>)], links: &[(String, String)], charts: &[(String, Vec<u8>, Vec<u8>)], theme: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut o = MAGIC.to_vec();
    record(&mut o, 1, xml.as_bytes());
    let mut relationship = |id: &str, kind: &str, target: &str, external: bool, b: &[u8]| {
        let mut r = format!("{id}\0{kind}\0{target}\0{}\0\0", external as u8).into_bytes();
        r.extend_from_slice(b);
        record(&mut o, 3, &r);
    };
    for (id, ext, b) in pictures {
        relationship(id, "image", &format!("image.{ext}"), false, b);
    }
    for (id, to) in links {
        // That of a picture that is outside is named so by its `a:blip`.
        let kind = if xml.contains(&format!(" r:link=\"{id}\"")) { "image" } else { "hyperlink" };
        relationship(id, kind, to, true, &[]);
    }
    for (id, xml, book) in charts {
        chart_record(&mut o, id, xml, book);
    }
    if let Some(t) = theme {
        record(&mut o, 4, t);
    }
    Some(o).filter(|o| o.len() <= MAX_TOTAL)
}
/// Shapes of a text document as copied shapes, which in a slide go to the middle all together. Their
/// XML has the prefixes `p`, `a` and `r`, and does not declare them. For the rest, as [`SheetShape`].
pub fn shapes_of_a_text(xml: &str, pictures: &[(String, String, Vec<u8>)], links: &[(String, String)], charts: &[(String, Vec<u8>, Vec<u8>)], theme: Option<&[u8]>) -> Option<Vec<u8>> {
    packed(&format!("<clip xmlns:p=\"{SLIDE}\" xmlns:a=\"{A}\" xmlns:r=\"{RNS}\" prefixes=\"p a r\" centred=\"together\">{xml}</clip>"), pictures, links, charts, theme)
}
impl SheetShape {
    /// As copied shapes. In a slide it goes to the middle. `theme` is the part with its colours.
    pub fn bytes(&self, theme: Option<&[u8]>) -> Option<Vec<u8>> {
        // Written as the slides have it: only the prefix and those properties change.
        let map = [("xdr".to_string(), "p".to_string())];
        let xml = format!("<clip xmlns:p=\"{SLIDE}\" xmlns:a=\"{A}\" xmlns:r=\"{RNS}\" prefixes=\"p a r\" centred=\"1\" sheet=\"1\" width=\"{}\" height=\"{}\">{}</clip>", self.size.0, self.size.1, rename_prefixes(&self.xml, &map));
        let mut t = Tree::read(xml.as_bytes()).ok()?;
        let mut root = std::mem::replace(&mut t.root, Elem::new(0, "x"));
        with_slide_properties(&mut root, &mut || t.new("p:nvPr"));
        let mut xml = String::new();
        root.write(&mut xml);
        packed(&xml, &self.pictures, &self.links, &self.charts, theme)
    }
    /// If that is what some copied shapes are.
    pub fn read(b: &[u8]) -> Option<SheetShape> {
        if b.len() > MAX_TOTAL {
            return None;
        }
        let mut t = Tree::read(find(b, 1)?).ok()?;
        if t.root.attr("sheet").as_deref() != Some("1") || t.root.attr("prefixes").as_deref() != Some("p a r") || t.root.namespace(SLIDE).as_deref() != Some("p") {
            return None;
        }
        let side = |k: &str| t.root.attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(1., 15_000.));
        let size = (side("width")?, side("height")?);
        t.root.walk_mut(&mut |e| e.children.retain(|c| !matches!(c, Child::E(e) if &*e.name == "p:nvPr")));
        let mut xml = String::new();
        t.root.elems().for_each(|e| e.write(&mut xml));
        let (mut pictures, mut links) = (vec![], vec![]);
        for r in records(b, 3) {
            let mut f = r.splitn(6, |c| *c == 0);
            let mut s = || f.next().map(|x| String::from_utf8_lossy(x).into_owned());
            let (id, kind, target, external, _) = (s()?, s()?, s()?, s()?, s()?);
            let data = f.next().unwrap_or_default();
            match (kind.as_str(), external == "1") {
                ("image", false) => pictures.push((id, target.rsplit_once('.')?.1.to_ascii_lowercase(), data.to_vec())),
                ("hyperlink" | "image", true) => links.push((id, target)),
                _ => return None,
            }
        }
        let charts = records(b, 6).filter_map(read_chart).map(|(id, xml, book)| (String::from_utf8_lossy(id).into_owned(), xml.to_vec(), book.to_vec())).collect();
        Some(SheetShape { xml: rename_prefixes(&xml, &[("p".into(), "xdr".into())]), pictures, links, charts, size })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::tree::escape;

    fn shape() -> SheetShape {
        let xml = format!("<xdr:sp xmlns:z=\"urn:z\"><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"{}\"><a:hlinkClick r:id=\"rId2\"/></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:embed=\"rId1\"/><a:stretch/></a:blipFill></xdr:spPr><xdr:txBody><a:bodyPr/><a:p><a:r><a:rPr sz=\"1100\"/><a:t>xdr:hola</a:t></a:r></a:p></xdr:txBody></xdr:sp>", escape("a xdr:b > p:c"));
        SheetShape { xml, pictures: vec![("rId1".into(), "png".into(), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec())], links: vec![("rId2".into(), "https://example.org/".into())], charts: vec![("rId3".into(), b"<c/>".to_vec(), vec![1])], size: (100., 50.) }
    }
    #[test]
    fn there_and_back() {
        let s = shape();
        let r = SheetShape::read(&s.bytes(None).unwrap()).unwrap();
        assert_eq!((r.xml, r.pictures, r.links, r.charts, r.size), (s.xml, s.pictures, s.links, s.charts, s.size));
    }
    #[test]
    fn on_a_slide_it_is_a_shape_in_the_middle() {
        let mut e = Editor::blank();
        let ids = e.paste_bytes(0, &shape().bytes(None).unwrap()).unwrap();
        let (w, h) = e.size_of(0);
        let f = e.draw(0, &mut render::Fonts::default()).unwrap().1.into_iter().find(|f| f.id == ids[0]).unwrap();
        assert!((f.bbox[2] - 100.).abs() < 0.1 && (f.bbox[0] + 50. - w / 2.).abs() < 0.1 && (f.bbox[1] + 25. - h / 2.).abs() < 0.1, "{:?}", f.bbox);
        testdir::package::check("a shape of a sheet", &e.bytes().unwrap());
        assert!(Editor::clip_as_drawing(&shape().bytes(None).unwrap()).is_ok());
    }
    #[test]
    fn what_comes_broken() {
        let b = shape().bytes(None).unwrap();
        for n in 0..b.len() {
            let _ = SheetShape::read(&b[..n]);
            let mut c = b.clone();
            c[n] ^= 0x15;
            let _ = SheetShape::read(&c);
        }
        // Those of a slide are not of a sheet.
        let mut e = Editor::blank();
        let r = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let c = e.copy(0, &[(r, [100., 100., 200., 100.])]).unwrap();
        assert!(SheetShape::read(&e.clip_bytes(0, &c).unwrap()).is_none());
    }
}
