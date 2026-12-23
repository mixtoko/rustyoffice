//! `draw:image-map` of the frames of a text or a drawing, and `ro:map` of a picture of a DOCX: both to
//! and from [`ooxml::image_map`]. ODF says the areas in the size the picture has by itself.
use ooxml::image_map::ImageMap;
use crate::slides::dom::El;
use crate::text::dom::E;

macro_rules! read {
    ($name:ident, $t:ty) => {
        /// The map of a frame, and whether some area is lost: there are too many, one has too many corners or cannot be understood.
        pub(crate) fn $name(frame: &$t, natural: Option<(f64, f64)>) -> (Option<Box<ImageMap>>, bool) {
            let Some(map) = frame.child("draw:image-map") else { return (None, false) };
            // Without knowing the size of the picture, an area says nothing.
            let Some(natural) = natural.filter(|n| n.0 > 0. && n.1 > 0.) else { return (None, true) };
            let text = |a: &$t, k: &str| a.child(k).map(|t| t.text()).unwrap_or_default();
            let all = map.elems().filter(|a| a.n.starts_with("draw:area-")).count();
            let (m, _) = ImageMap::tidy(map.elems().filter_map(|a| ImageMap::odf_area(&a.n, |k| a.attr(k), text(a, "svg:title"), text(a, "svg:desc"), natural)));
            let lost = m.0.len() < all;
            ((!m.0.is_empty()).then(|| Box::new(m)), lost)
        }
    };
}
read!(of_text, E);
read!(of_slide, El);

/// The one in the `wp:docPr` of a DOCX.
pub(crate) fn of_word(props: Option<&E>) -> Option<Box<ImageMap>> {
    let map = props?.child("a:extLst")?.elems().filter(|e| e.attr("uri") == Some(ooxml::chart::ODF_URI)).find_map(|e| e.elems().find(|m| m.n.ends_with(":map")))?;
    ImageMap::of(map.elems().map(|a| move |k: &str| a.attr(k).map(String::from))).map(Box::new)
}

#[cfg(test)]
mod tests {
    const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"400\" height=\"200\"><rect width=\"400\" height=\"200\"/></svg>";
    /// As LibreOffice writes it: in a picture of 10.58 by 5.29 cm.
    const MAP: &str = "<draw:image-map><draw:area-rectangle xlink:href=\"https://a.es/?x=1&amp;y\" xlink:type=\"simple\" office:name=\"one\" svg:x=\"1cm\" svg:y=\"0.5cm\" svg:width=\"3cm\" svg:height=\"2cm\"><svg:title>T</svg:title><svg:desc>A &amp; B</svg:desc></draw:area-rectangle><draw:area-circle xlink:href=\"#there\" xlink:type=\"simple\" svg:cx=\"8cm\" svg:cy=\"2cm\" svg:r=\"1cm\"></draw:area-circle><draw:area-polygon xlink:href=\"https://b.es\" xlink:type=\"simple\" draw:nohref=\"nohref\" svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"6cm\" svg:height=\"5cm\" svg:viewBox=\"0 0 6000 5000\" draw:points=\"2000,3000 6000,5000 1000,4500\"></draw:area-polygon></draw:image-map>";

    fn part(b: &[u8], n: &str) -> String {
        String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
    }
    fn with_picture(b: Vec<u8>, frame: &str) -> Vec<u8> {
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let ns = "xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
        let frame = format!("<draw:frame {ns} {frame} draw:name=\"Pic\" svg:width=\"8cm\" svg:height=\"4cm\"><draw:image xlink:href=\"Pictures/a.svg\"/>{MAP}<svg:desc>Here</svg:desc></draw:frame>");
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        assert!(x.contains("END"));
        q.set("content.xml", x.replacen("END", &frame, 1).into_bytes());
        q.set("Pictures/a.svg", SVG.into());
        q.write().unwrap()
    }
    #[test]
    fn of_a_text() {
        let style = "<style:style style:name=\"cut\" style:family=\"graphic\"><style:graphic-properties fo:clip=\"rect(0cm, 1cm, 0cm, 0cm)\"/></style:style>";
        for place in ["text:anchor-type=\"as-char\"", "text:anchor-type=\"paragraph\" svg:x=\"2cm\" svg:y=\"1cm\"", "text:anchor-type=\"as-char\" draw:style-name=\"cut\""] {
            let b = with_picture(crate::text::tests::odt("", style, "<text:p>Pic: END</text:p>", ""), place);
            let x = crate::text::to_docx(&b).unwrap();
            assert!(x.warnings.is_empty() && testdir::package::problems(&x.bytes).is_empty(), "{:?} {:?}", x.warnings, testdir::package::problems(&x.bytes));
            let e = document::edit::Editor::new(x.bytes.clone()).unwrap();
            let maps: Vec<_> = (1..3_000).filter_map(|id| e.image_map(id)).collect();
            assert_eq!(maps.iter().map(|m| m.0.len()).collect::<Vec<_>>(), [3], "{place}");
            let o = part(&crate::text::from_docx(&x.bytes).unwrap().bytes, "content.xml");
            assert!(o.contains(MAP) && o.contains("</draw:image-map><svg:desc>Here"), "{place} {o}");
        }
    }
    #[test]
    fn of_a_slide_and_a_drawing() {
        for drawing in [false, true] {
            let kind = if drawing { "drawing" } else { "presentation" };
            let content = format!("<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"><office:body><office:{kind}><draw:page xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" draw:name=\"p\">END</draw:page></office:{kind}></office:body></office:document-content>");
            let mime = if drawing { "application/vnd.oasis.opendocument.graphics" } else { "application/vnd.oasis.opendocument.presentation" };
            let b = ooxml::Package::new(&[("mimetype", mime), ("content.xml", &content), ("styles.xml", "<office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"/>")]).write().unwrap();
            let b = with_picture(b, "svg:x=\"1cm\" svg:y=\"1cm\"");
            let x = crate::slides::to_pptx(&b).unwrap();
            assert!(testdir::package::problems(&x.bytes).is_empty(), "{:?}", testdir::package::problems(&x.bytes));
            let s = part(&x.bytes, "ppt/slides/slide1.xml");
            assert!(s.contains("<ro:area kind=\"rect\"") && s.contains("href=\"#there\""), "{s}");
            let back = if drawing { crate::slides::from_pptx_drawing(&x.bytes) } else { crate::slides::from_pptx(&x.bytes) }.unwrap();
            let o = part(&back.bytes, "content.xml");
            assert!(o.contains(MAP), "{o}");
        }
    }
    #[test]
    fn what_is_lost_is_said() {
        let points = |n: usize| (0..n).map(|i| format!("{},{}", i % 90, i % 70)).collect::<Vec<_>>().join(" ");
        for (n, lost) in [(1_000, false), (1_001, true)] {
            let area = format!("<draw:area-polygon xlink:href=\"#a\" svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"1cm\" svg:height=\"1cm\" svg:viewBox=\"0 0 100 100\" draw:points=\"{}\"/>", points(n));
            let b = with_picture(crate::text::tests::odt("", "", "<text:p>Pic: END</text:p>", ""), "text:anchor-type=\"as-char\"");
            let mut q = ooxml::Package::from_bytes(b).unwrap();
            let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap().replacen("</draw:image-map>", &format!("{area}</draw:image-map>"), 1);
            q.set("content.xml", x.into_bytes());
            let w = crate::text::to_docx(&q.write().unwrap()).unwrap().warnings;
            assert_eq!(w.iter().any(|w| w == ooxml::image_map::LOST), lost, "{n}: {w:?}");
        }
    }
}
