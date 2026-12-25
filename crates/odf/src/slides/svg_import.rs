//! SVG import for RustyDraw: the shapes of an SVG file (paths, rectangles, circles, ellipses,
//! lines, polylines and polygons, in groups with transforms) become editable ODG paths with
//! their fill and stroke. The result is a one-page ODG that `to_pptx` reads like any other, so
//! the editor pastes its shapes. The file is read by `render::svg`. Text and
//! pictures are left out (`skipped` counts them).
use render::figure::{color_at, GradientStop, Paint};
use render::svg::{fill_of, read, Drawing, Item, Sec, Shape};
use render::{LineCap, LineJoin};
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
    Ok(Imported { odg: odg(&d, &shapes), shapes: shapes.len(), skipped: d.skipped + others })
}

/// Points of a path that its box has to hold: where it bends the most, not what pulls at it.
fn edges(segs: &[Sec]) -> Vec<(f64, f64)> {
    let (mut v, mut now, mut first) = (vec![], (0., 0.), (0., 0.));
    for s in segs {
        match *s {
            Sec::M(x, y) => (now, first) = ((x, y), (x, y)),
            Sec::L(x, y) => now = (x, y),
            Sec::Z => now = first,
            Sec::C(a, b, c, d, x, y) => {
                let (p, q, r, t) = (now, (a, b), (c, d), (x, y));
                let at = |k: f64, f: fn((f64, f64)) -> f64| {
                    let j = 1. - k;
                    j * j * j * f(p) + 3. * j * j * k * f(q) + 3. * j * k * k * f(r) + k * k * k * f(t)
                };
                for f in [|p: (f64, f64)| p.0, |p: (f64, f64)| p.1] {
                    // Where it stops growing or shrinking.
                    let (i, j, k) = (f(q) - f(p), f(r) - f(q), f(t) - f(r));
                    let (a, b) = (i - 2. * j + k, j - i);
                    let root = (b * b - a * i).max(0.).sqrt();
                    let roots = if a.abs() > 1e-9 { [(-b + root) / a, (-b - root) / a] } else { [-i / (2. * b), f64::NAN] };
                    v.extend(roots.into_iter().filter(|k| *k > 0. && *k < 1.).map(|k| (at(k, |p| p.0), at(k, |p| p.1))));
                }
                now = t;
            }
        }
        v.push(now);
    }
    v
}
/// A gradient as ODF says it: from side to side of the box of its shape or, in a circle, from
/// half its diagonal to the centre.
struct Way {
    /// Attributes of its style and its direction.
    how: String,
    stops: Vec<GradientStop>,
}
/// One of an SVG, which has its own ends or radius, for the box that the shape takes.
fn gradient(p: &Paint, [x0, y0, x1, y1]: [f64; 4]) -> Option<Way> {
    let (w, h) = ((x1 - x0).max(0.01), (y1 - y0).max(0.01));
    let (stops, from, to, how) = match p {
        Paint::Linear { a, b, stops } => {
            let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
            let long = dx.hypot(dy);
            if long <= 0. {
                return None;
            }
            let (ux, uy) = (dx / long, dy / long);
            let side = (w * ux.abs() + h * uy.abs()).max(1e-6);
            let start = (a.0 as f64 - (x0 + x1) / 2.) * ux + (a.1 as f64 - (y0 + y1) / 2.) * uy;
            let angle = (90. - dy.atan2(dx).to_degrees()).rem_euclid(360.);
            (stops, start / side + 0.5, (start + long) / side + 0.5, format!("draw:style=\"linear\" draw:angle=\"{angle:.1}deg\""))
        }
        Paint::Radial { center, radio, stops } => {
            let at = |v: f32, o: f64, l: f64| ((v as f64 - o) / l * 100.).clamp(0., 100.);
            (stops, 0., *radio as f64 / (w.hypot(h) / 2.), format!("draw:style=\"radial\" draw:cx=\"{:.1}%\" draw:cy=\"{:.1}%\" draw:angle=\"0deg\"", at(center.0, x0, w), at(center.1, y0, h)))
        }
        _ => return None,
    };
    if !(from.is_finite() && to.is_finite()) || to - from <= 0. {
        return None;
    }
    let there = |t: f64| ((t - from) / (to - from)).clamp(0., 1.) as f32;
    let seen = |t: f64| {
        let (c, a) = color_at(stops, there(t));
        (t as f32, c, a)
    };
    let mut v = vec![seen(0.)];
    v.extend(stops.iter().take(40).map(|s| ((from + s.0 as f64 * (to - from)) as f32, s.1, s.2)).filter(|s| s.0 > 0. && s.0 < 1.));
    v.push(seen(1.));
    // Those of a circle begin outside.
    if matches!(p, Paint::Radial { .. }) {
        v = v.iter().rev().map(|s| (1. - s.0, s.1, s.2)).collect();
    }
    Some(Way { how, stops: v })
}
impl Way {
    /// What the style of shape `k` says of it; its definitions go to `named`.
    fn written(&self, k: usize, named: &mut String) -> String {
        let hex = |c: u32| format!("#{:06x}", c & 0xFF_FFFF);
        let (first, last) = (self.stops[0], self.stops[self.stops.len() - 1]);
        let _ = write!(named, "<draw:gradient draw:name=\"g{k}\" {} draw:border=\"0%\" draw:start-color=\"{}\" draw:end-color=\"{}\" draw:start-intensity=\"100%\" draw:end-intensity=\"100%\">", self.how, hex(first.1), hex(last.1));
        for (at, c, _) in &self.stops {
            let _ = write!(named, "<loext:gradient-stop svg:offset=\"{at}\" loext:color-type=\"rgb\" loext:color-value=\"{}\"/>", hex(*c));
        }
        named.push_str("</draw:gradient>");
        let mut o = format!(" draw:fill=\"gradient\" draw:fill-gradient-name=\"g{k}\"");
        if self.stops.iter().any(|s| (s.2 - first.2).abs() > 0.004) {
            let _ = write!(named, "<draw:opacity draw:name=\"o{k}\" {} draw:border=\"0%\" draw:start=\"{:.0}%\" draw:end=\"{:.0}%\">", self.how, first.2 * 100., last.2 * 100.);
            for (at, _, a) in &self.stops {
                let _ = write!(named, "<loext:opacity-stop svg:offset=\"{at}\" svg:stop-opacity=\"{a}\"/>");
            }
            named.push_str("</draw:opacity>");
            let _ = write!(o, " draw:opacity=\"100%\" draw:opacity-name=\"o{k}\"");
        } else if first.2 < 1. {
            let _ = write!(o, " draw:opacity=\"{:.0}%\"", first.2 * 100.);
        }
        o
    }
}

/// The ODG with each shape as a `draw:path`, on a page as large as the drawing.
fn odg(drawing: &Drawing, shapes: &[&Shape]) -> Vec<u8> {
    let pts = |s: &Shape| edges(&s.segs);
    let bbox = |v: &[(f64, f64)]| v.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let all = bbox(&shapes.iter().flat_map(|s| pts(s)).collect::<Vec<_>>());
    let (ox, oy) = (all[0], all[1]);
    let cm = |px: f64| format!("{:.4}cm", px * PX_CM);
    let hex = |c: u32| format!("#{:06x}", c & 0xFF_FFFF);
    let (mut auto, mut page, mut named) = (String::new(), String::new(), String::new());
    for (k, s) in shapes.iter().enumerate() {
        let b = bbox(&pts(s));
        let (w, h) = ((b[2] - b[0]).max(0.01), (b[3] - b[1]).max(0.01));
        let st = &s.style;
        let mut g = String::new();
        match fill_of(drawing, s) {
            Some(Paint::Solid(c, a)) => {
                let _ = write!(g, " draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c));
                if a < 1. {
                    let _ = write!(g, " draw:opacity=\"{:.0}%\"", a * 100.);
                }
            }
            Some(p) => match gradient(&p, b) {
                Some(way) => g.push_str(&way.written(k, &mut named)),
                None => g.push_str(" draw:fill=\"none\""),
            },
            None => g.push_str(" draw:fill=\"none\""),
        }
        match st.stroke {
            Some(c) => {
                let _ = write!(g, " draw:stroke=\"solid\" svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"", hex(c), cm(st.width * s.k));
                let a = st.opacity * st.stroke_opacity;
                g.push_str(match st.cap {
                    LineCap::Flat => "",
                    LineCap::Round => " svg:stroke-linecap=\"round\"",
                    LineCap::Square => " svg:stroke-linecap=\"square\"",
                });
                g.push_str(match st.join {
                    LineJoin::Miter(_) => " draw:stroke-linejoin=\"miter\"",
                    LineJoin::Round => " draw:stroke-linejoin=\"round\"",
                    LineJoin::Bevel => " draw:stroke-linejoin=\"bevel\"",
                });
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
    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" office:version="1.3""#;
    let styles = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:styles>{named}</office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="{}" fo:page-height="{}"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#, cm(pw), cm(ph));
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
    fn ends_and_corners_of_the_lines() {
        let i = import(b"<svg xmlns='http://www.w3.org/2000/svg'><path d='M0 0L50 50L90 0' fill='none' stroke='red' stroke-width='9' stroke-linecap='round' stroke-linejoin='bevel'/><path d='M0 60L50 90L90 60' fill='none' stroke='red'/></svg>").unwrap();
        let x = super::super::draw_tests::part(&super::super::to_pptx(&i.odg).unwrap().bytes, "ppt/slides/slide1.xml");
        assert!(x.contains("cap=\"rnd\"") && x.contains("<a:bevel/>") && x.contains("<a:miter"), "{x}");
    }
    #[test]
    fn a_circle_has_the_box_of_a_circle() {
        let k = 55.228;
        let circle = |(x, y): (f64, f64)| vec![Sec::M(x + 100., y), Sec::C(x + 100., y + k, x + k, y + 100., x, y + 100.), Sec::C(x - k, y + 100., x - 100., y + k, x - 100., y)];
        let v = edges(&circle((0., 0.)));
        assert!(v.iter().all(|p| p.0.abs() < 100.01 && p.1 > -0.01 && p.1 < 100.01), "{v:?}");
        // One that bends beyond its ends.
        let v = edges(&[Sec::M(0., 0.), Sec::C(0., 40., 100., 40., 100., 0.)]);
        assert!(v.iter().any(|p| (p.1 - 30.).abs() < 1e-6) && v.iter().all(|p| p.1 <= 30.0001), "{v:?}");
    }
    #[test]
    fn gradients_go_from_where_they_say() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><defs>
<linearGradient id="a"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient>
<linearGradient id="b" gradientUnits="userSpaceOnUse" x1="0" y1="25" x2="0" y2="75"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff" stop-opacity="0"/></linearGradient>
<radialGradient id="c"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#000000"/></radialGradient></defs>
<rect width="100" height="100" fill="url(#a)"/><rect width="100" height="100" fill="url(#b)"/><rect width="100" height="100" fill="url(#c)"/></svg>"##;
        let r = import(svg).unwrap();
        let s = super::super::draw_tests::part(&r.odg, "styles.xml");
        let of = |n: &str| s.split(&format!("draw:name=\"{n}\"")).nth(1).unwrap().split("</draw:").next().unwrap().to_string();
        assert!(of("g0").contains("draw:angle=\"90.0deg\"") && of("g0").contains("draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\""), "{s}");
        // Half of the box: its first colour until a quarter of it, and from three quarters the last one.
        assert!(of("g1").contains("draw:angle=\"0.0deg\"") && of("g1").contains("svg:offset=\"0.25\"") && of("g1").contains("svg:offset=\"0.75\""), "{s}");
        assert!(of("o1").contains("draw:start=\"100%\" draw:end=\"0%\""), "{s}");
        // Black from half of the side, which is less than half the diagonal, to the corners.
        assert!(of("g2").contains("draw:start-color=\"#000000\" draw:end-color=\"#ffffff\"") && of("g2").contains("svg:offset=\"0.29"), "{s}");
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
