//! SVG import for RustyDraw: the shapes of an SVG file (paths, rectangles, circles, ellipses,
//! lines, polylines and polygons, in groups with transforms) become editable ODG paths with
//! their fill and stroke. The result is a one-page ODG that `to_pptx` reads like any other, so
//! the editor pastes its shapes. The file is read by `render::svg`. Text and
//! pictures are left out (`skipped` counts them) and a gradient is its middle colour.
use render::svg::{points, read, Fill, Item, Sec, Shape};
use std::fmt::Write;
use std::io::Write as _;

/// CSS pixels to centimetres.
const PX_CM: f64 = 2.54 / 96.;

/// What came out of an SVG.
pub struct Imported {
    /// A one-page ODG with the shapes, at their size.
    pub odg: Vec<u8>,
    pub shapes: usize,
    /// Elements left out (text, images...).
    pub skipped: usize,
}

/// Reads an SVG file.
pub fn import(svg: &[u8]) -> Result<Imported, String> {
    let d = read(svg)?;
    let shapes: Vec<&Shape> = d.shapes().collect();
    if shapes.is_empty() {
        return Err("el SVG no tiene formas que se puedan importar".into());
    }
    let others = d.items.iter().filter(|i| matches!(i, Item::Text { .. } | Item::Image { .. })).count();
    let color = |f: &Fill| match f {
        Fill::Solid(c) => *c,
        Fill::Gradient(k, _) => render::svg::middle(&d.gradients[*k]),
    };
    Ok(Imported { odg: odg(&shapes, &color), shapes: shapes.len(), skipped: d.skipped + others })
}

/// The ODG with each shape as a `draw:path`, on a page as large as the drawing.
fn odg(shapes: &[&Shape], color: &dyn Fn(&Fill) -> u32) -> Vec<u8> {
    let pts = |s: &Shape| -> Vec<(f64, f64)> { points(&s.segs).collect() };
    let bbox = |v: &[(f64, f64)]| v.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let all = bbox(&shapes.iter().flat_map(|s| pts(s)).collect::<Vec<_>>());
    let (ox, oy) = (all[0], all[1]);
    let cm = |px: f64| format!("{:.4}cm", px * PX_CM);
    let hex = |c: u32| format!("#{:06x}", c & 0xFF_FFFF);
    let (mut auto, mut page) = (String::new(), String::new());
    for (k, s) in shapes.iter().enumerate() {
        let b = bbox(&pts(s));
        let (w, h) = ((b[2] - b[0]).max(0.01), (b[3] - b[1]).max(0.01));
        let st = &s.style;
        let mut g = String::new();
        match st.fill.as_ref().map(color) {
            Some(c) => {
                let _ = write!(g, " draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c));
                let a = st.opacity * st.fill_opacity;
                if a < 1. {
                    let _ = write!(g, " draw:opacity=\"{:.0}%\"", a * 100.);
                }
            }
            None => g.push_str(" draw:fill=\"none\""),
        }
        match st.stroke {
            Some(c) => {
                let _ = write!(g, " draw:stroke=\"solid\" svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"", hex(c), cm(st.width * s.k));
                let a = st.opacity * st.stroke_opacity;
                if a < 1. {
                    let _ = write!(g, " svg:stroke-opacity=\"{:.0}%\"", a * 100.);
                }
            }
            None => g.push_str(" draw:stroke=\"none\""),
        }
        let _ = write!(auto, "<style:style style:name=\"s{k}\" style:family=\"graphic\"><style:graphic-properties{g}/></style:style>");
        // The path in hundredths of a pixel, from the shape's own corner.
        let u = |x: f64, o: f64| ((x - o) * 100.).round() as i64;
        let mut d = String::new();
        for secs in &s.segs {
            let _ = match *secs {
                Sec::M(x, y) => write!(d, "M{} {}", u(x, b[0]), u(y, b[1])),
                Sec::L(x, y) => write!(d, "L{} {}", u(x, b[0]), u(y, b[1])),
                Sec::C(a, bb, c, dd, x, y) => write!(d, "C{} {} {} {} {} {}", u(a, b[0]), u(bb, b[1]), u(c, b[0]), u(dd, b[1]), u(x, b[0]), u(y, b[1])),
                Sec::Z => write!(d, "Z"),
            };
        }
        let _ = write!(page, "<draw:path draw:style-name=\"s{k}\" svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\" svg:viewBox=\"0 0 {} {}\" svg:d=\"{}\"/>", cm(b[0] - ox), cm(b[1] - oy), cm(w), cm(h), (w * 100.).round().max(1.), (h * 100.).round().max(1.), d);
    }
    let (pw, ph) = ((all[2] - all[0]).max(1.), (all[3] - all[1]).max(1.));
    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
    let styles = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="{}" fo:page-height="{}"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#, cm(pw), cm(ph));
    let content = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:drawing><draw:page draw:name="SVG" draw:master-page-name="M">{page}</draw:page></office:drawing></office:body></office:document-content>"#);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes())] {
        let o = if n == "mimetype" { o.compression_method(zip::CompressionMethod::Stored) } else { o };
        // Writing to memory does not fail.
        let _ = z.start_file(n, o).and_then(|_| z.write_all(b).map_err(Into::into));
    }
    z.finish().map(|c| c.into_inner()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_styles_and_transforms() {
        let svg = br##"<?xml version="1.0"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 400 200">
  <title>x</title><defs><linearGradient id="g"/></defs>
  <rect x="0" y="0" width="100" height="50" fill="#f00" stroke="blue" stroke-width="4"/>
  <g transform="translate(200,0)" style="fill:none;stroke:#00ff00">
    <circle cx="50" cy="50" r="40"/>
    <path d="M0 100 a50 50 0 0 1 100 0 Q150 150 200 100 T300 100 s10 10 20 0 z" fill-opacity=".5" fill="rgb(0,0,255)"/>
  </g>
  <polygon points="0,200 50,150 100,200" opacity="0.5"/>
  <text x="0" y="0">ignored</text>
</svg>"##;
        let r = import(svg).unwrap();
        assert_eq!((r.shapes, r.skipped), (4, 1));
        let c = super::super::draw_tests::part(&r.odg, "content.xml");
        assert_eq!(c.matches("<draw:path ").count(), 4);
        // Half size (400 user units in 200 pixels); stroke 4 units = 2 pixels.
        assert!(c.contains("svg:stroke-color=\"#0000ff\" svg:stroke-width=\"0.0529cm\""), "{c}");
        assert!(c.contains("draw:fill-color=\"#ff0000\"") && c.contains("draw:opacity=\"50%\""), "{c}");
        assert!(c.contains("svg:stroke-color=\"#00ff00\""));
        // It reads as a drawing, without warnings.
        let p = super::super::to_pptx(&r.odg).unwrap();
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    }

    #[test]
    fn hostile_or_empty_files() {
        assert!(import(b"<html/>").is_err());
        assert!(import(b"<svg xmlns='http://www.w3.org/2000/svg'><text>a</text></svg>").is_err());
        assert!(import(br#"<!DOCTYPE svg [<!ENTITY a "aaaa">]><svg/>"#).is_err());
        assert!(import(b"<svg><path d='M0 0 L 1e400 5 a 1 1 0 0 0'/></svg>").is_err());
    }
}
