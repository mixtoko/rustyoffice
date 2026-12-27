//! Shapes of a slide or a drawing for a workbook, over its cells.
use super::model::*;
use super::to_writer::{charts, fits, seen};
use super::write_pptx::in_sheet::{self, Target};
use super::{read_pptx, Zip};

pub enum Reference {
    /// Its extension and its bytes.
    Picture(String, Vec<u8>),
    Link(String),
    /// Its part and its workbook, as they were.
    Chart(Vec<u8>, Vec<u8>),
}
/// Shapes ready to go over the cells: one, or a group with all of them.
pub struct ForSheet {
    /// With the prefixes `xdr`, `a` and `r`, that nothing in it declares.
    pub xml: String,
    pub references: Vec<(String, Reference)>,
    /// In EMU.
    pub size: (Emu, Emu),
}

/// What there is on the first page of a PPTX. An error when something in it would be lost (a
/// table, a video), or when it is only a picture.
pub fn for_sheet(ooxml: &[u8]) -> Result<ForSheet, String> {
    let lost = || "las formas copiadas usan algo que no se puede pegar aquí".to_string();
    let mut z = Zip::from_bytes(ooxml)?;
    let mut p = read_pptx::read(&mut z)?;
    // A picture cut to an outline is pasted as it is seen, and not whole.
    if super::write_odp::every(&p).any(|f| f.look.outline.is_some()) {
        return Err(lost());
    }
    let mut v = std::mem::take(&mut p.slides.first_mut().ok_or_else(lost)?.shapes);
    if !p.warnings.is_empty() || v.is_empty() || !v.iter().all(fits) || matches!(&v[..], [Shape { kind: Kind::Image { .. }, .. }]) {
        return Err(lost());
    }
    let mut shape = if v.len() == 1 {
        v.remove(0)
    } else {
        let b = seen(&v);
        let mut g = Shape::fresh(Kind::Group(v));
        g.bbox = b;
        g
    };
    let origin = (shape.bbox.x, shape.bbox.y);
    prepare(&mut shape, origin);
    let (xml, targets) = in_sheet::shape(&shape, p.media.len()).ok_or_else(lost)?;
    let charts = charts(ooxml, &p).ok_or_else(lost)?;
    let mut references = vec![];
    for (id, t) in targets {
        references.push((id, match t {
            Target::Link(to) => Reference::Link(to),
            Target::Chart(i) => charts.get(i).cloned().map(|(xml, book)| Reference::Chart(xml, book)).ok_or_else(lost)?,
            Target::Picture(m) => {
                let m = p.media.get(m).ok_or_else(lost)?;
                Reference::Picture(m.ext.to_ascii_lowercase(), z.read(&m.origin).ok_or_else(lost)?)
            }
        }));
    }
    Ok(ForSheet { xml, references, size: (shape.bbox.w.max(0), shape.bbox.h.max(0)) })
}

/// To the corner, and with the text that its fields had.
fn prepare(s: &mut Shape, origin: (Emu, Emu)) {
    (s.bbox.x, s.bbox.y) = (s.bbox.x.saturating_sub(origin.0), s.bbox.y.saturating_sub(origin.1));
    for r in s.text.iter_mut().flat_map(|t| &mut t.paragraphs).flat_map(|p| &mut p.runs) {
        if let Run::Field(_, text, look) = r {
            *r = Run::Text(std::mem::take(text), look.clone());
        }
    }
    s.text.iter_mut().for_each(|t| super::equations::plain(&mut t.paragraphs));
    if let Kind::Group(v) = &mut s.kind {
        v.iter_mut().for_each(|x| prepare(x, origin));
    }
}

#[cfg(test)]
mod tests {
    use super::super::to_writer::tests::{page, sp, TEXT};
    use super::*;

    const AT: &str = "><a:off x=\"500000\" y=\"600000\"/><a:ext cx=\"8000000\" cy=\"2000000\"/>";

    #[test]
    fn one_shape_and_several() {
        let one = sp(2, "", AT, TEXT);
        let r = for_sheet(&page(&one)).unwrap();
        assert_eq!((r.size, r.references.len()), ((8_000_000, 2_000_000), 0));
        assert!(r.xml.starts_with("<xdr:sp>") && !r.xml.contains("p:nvPr") && r.xml.contains("<a:off x=\"0\" y=\"0\"/>") && r.xml.contains("FF0000"), "{}", r.xml);
        assert!(r.xml.contains("a &lt; b") && r.xml.contains("arabicPeriod") && r.xml.contains("sz=\"2000\""), "{}", r.xml);
        let two = sp(3, "", "><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1000000\" cy=\"1000000\"/>", "<a:p/>");
        let r = for_sheet(&page(&(one + &two))).unwrap();
        assert_eq!(r.size, (8_500_000, 2_600_000));
        assert!(r.xml.starts_with("<xdr:grpSp>") && r.xml.matches("<xdr:sp>").count() == 2, "{}", r.xml);
    }
    #[test]
    fn a_connector_ends_in_what_goes_with_it() {
        let boxes = sp(7, "", AT, TEXT) + &sp(9, "", "><a:off x=\"500000\" y=\"4600000\"/><a:ext cx=\"8000000\" cy=\"1000000\"/>", "<a:p/>");
        let line = |to: u32| format!("<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"12\" name=\"c\"/><p:cNvCxnSpPr><a:stCxn id=\"7\" idx=\"2\"/><a:endCxn id=\"{to}\" idx=\"0\"/></p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm><a:off x=\"4500000\" y=\"2600000\"/><a:ext cx=\"0\" cy=\"2000000\"/></a:xfrm><a:prstGeom prst=\"straightConnector1\"><a:avLst/></a:prstGeom><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln></p:spPr></p:cxnSp>");
        let x = for_sheet(&page(&(line(9) + &boxes))).unwrap().xml;
        let of = |k: &str| x.split(k).nth(1).unwrap().split('"').next().unwrap().to_string();
        for id in [of("stCxn id=\""), of("endCxn id=\"")] {
            assert_eq!(x.matches(&format!("cNvPr id=\"{id}\"")).count(), 1, "{x}");
        }
        let x = for_sheet(&page(&(line(40) + &boxes))).unwrap().xml;
        assert!(x.contains("stCxn") && !x.contains("endCxn"), "{x}");
    }
    #[test]
    fn what_would_be_lost_is_refused() {
        assert!(for_sheet(&page(&sp(2, "<p:ph type=\"title\"/>", AT, "<a:p/>"))).is_err());
        assert!(for_sheet(&page("")).is_err() && for_sheet(b"PK nothing").is_err());
        let b = page(&sp(2, "", AT, TEXT));
        for n in (0..b.len()).step_by(7) {
            let mut c = b.clone();
            c[n] ^= 0x15;
            let _ = (for_sheet(&c), for_sheet(&b[..n]));
        }
    }
}
