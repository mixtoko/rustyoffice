//! SVG import for RustyDraw: the shapes of an SVG file (paths, rectangles, circles, ellipses,
//! lines, polylines and polygons, in groups with transforms) become editable ODG paths with
//! their fill and stroke, and its texts, text boxes. The result is a one-page ODG that `to_pptx` reads like any other, so
//! the editor pastes its shapes. The file is read by `render::svg`. Pictures are left out
//! (`skipped` counts them).
use render::figure::{color_at, GradientStop, Paint};
use render::svg::{fill_of, read, Drawing, Item, Line, Sec, Shape};
use render::{Fonts, LineCap, LineJoin};
use std::fmt::Write;
use std::io::Write as _;

/// CSS pixels to centimetres.
const PX_CM: f64 = 2.54 / 96.;

/// What came out of an SVG.
pub struct Imported {
    /// A one-page ODG with the shapes, at their size.
    pub odg: Vec<u8>,
    pub shapes: usize,
    /// Elements left out (images...).
    pub skipped: usize,
}

/// Reads an SVG file. What is larger than `most`, in CSS pixels, is shrunk to it, with its lines and its letters.
pub fn import(svg: &[u8], fonts: &mut Fonts, most: Option<(f64, f64)>) -> Result<Imported, String> {
    let d = read(svg)?;
    let mut parts = vec![];
    for i in &d.items {
        match i {
            Item::Shape(s) => parts.push(Part::Shape(s)),
            Item::Text { lines, m } => boxes(&d, lines, m, fonts, &mut parts),
            _ => {}
        }
    }
    if parts.is_empty() {
        return Err("el SVG no tiene formas que se puedan importar".into());
    }
    let others = d.items.iter().filter(|i| matches!(i, Item::Image { .. })).count();
    Ok(Imported { odg: odg(&d, &parts, most), shapes: parts.len(), skipped: d.skipped + others })
}

enum Part<'a> {
    Shape(&'a Shape),
    Text(TextBox),
}
/// A text with its corner, its size and its turn in radians, clockwise, in CSS pixels.
struct TextBox {
    corner: (f64, f64),
    size: (f64, f64),
    turn: f64,
    /// The height of its lines, if there are several.
    step: Option<f64>,
    align: &'static str,
    /// The stretches of each line, with the attributes of their look except the size, and it.
    lines: Vec<Vec<(String, String, f64)>>,
}
impl TextBox {
    fn corners(&self) -> [(f64, f64); 4] {
        let (s, c) = self.turn.sin_cos();
        [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(x, y)| (x * self.size.0, y * self.size.1)).map(|(x, y)| (self.corner.0 + x * c - y * s, self.corner.1 + x * s + y * c))
    }
}
/// The boxes of a text: one if its lines go one under another as those of a paragraph do.
fn boxes(d: &Drawing, lines: &[Line], m: &[f64; 6], fonts: &mut Fonts, out: &mut Vec<Part>) {
    let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
    let turn = m[1].atan2(m[0]);
    let mut from = 0;
    while from < lines.len() {
        let first = &lines[from];
        let largest = |l: &Line| l.runs.iter().map(|r| r.1.font.size).fold(0., f64::max);
        let step = lines.get(from + 1).map_or(0., |l| l.at.1 - first.at.1);
        let mut to = from + 1;
        while let Some(l) = lines.get(to) {
            let own = l.at.1 - lines[to - 1].at.1;
            let same = (l.at.0 - first.at.0).abs() < 0.05 * largest(first) && l.anchor == first.anchor && (own - step).abs() <= 0.02 * step;
            if !(same && step > 0.8 * largest(l) && step > 0.8 * largest(first) && step < 3. * largest(first)) {
                break;
            }
            to += 1;
        }
        let group = &lines[from..to];
        from = to;
        let (mut width, mut up, mut down) = (0f64, 0f64, 0f64);
        let mut written = vec![];
        for (n, l) in group.iter().enumerate() {
            let mut own = 0.;
            let mut runs = vec![];
            for (t, s) in &l.runs {
                let face = fonts.find(&s.font.family, s.font.bold, s.font.italic);
                own += fonts.shape_text(&face, t).width as f64 * s.font.size;
                if n == 0 {
                    up = up.max(face.ascent as f64 * s.font.size);
                }
                down = down.max(face.descent as f64 * s.font.size);
                let mut look = format!("fo:font-family=\"{}\"", ooxml::xml::escape(&s.font.family));
                let alpha = (s.opacity * if s.fill.is_some() { s.fill_opacity } else { s.stroke_opacity }).clamp(0., 1.);
                let color = d.letters_of(s);
                let _ = write!(look, " fo:color=\"#{:06x}\"", color.unwrap_or(0) & 0xFF_FFFF);
                let alpha = if color.is_none() { 0. } else { alpha };
                if alpha < 1. {
                    let _ = write!(look, " loext:opacity=\"{:.0}%\"", alpha * 100.);
                }
                for (on, a) in [(s.font.bold, " fo:font-weight=\"bold\""), (s.font.italic, " fo:font-style=\"italic\""), (s.font.underline, " style:text-underline-style=\"solid\""), (s.font.strike, " style:text-line-through-style=\"solid\"")] {
                    if on {
                        look.push_str(a);
                    }
                }
                runs.push((t.clone(), look, s.font.size * k));
            }
            width = width.max(own);
            written.push(runs);
        }
        let several = group.len() > 1;
        let up = if several { step - down } else { up };
        let height = if several { step * group.len() as f64 } else { up + down };
        // From its corner to where it is, in its own units.
        let (x, y) = (first.at.0 - first.anchor as f64 * width, first.at.1 - up);
        let corner = {
            let at = (m[0] * first.at.0 + m[2] * first.at.1 + m[4], m[1] * first.at.0 + m[3] * first.at.1 + m[5]);
            let (dx, dy) = ((x - first.at.0) * k, (y - first.at.1) * k);
            let (s, c) = turn.sin_cos();
            (at.0 + dx * c - dy * s, at.1 + dx * s + dy * c)
        };
        let b = TextBox { corner, size: (width * k, height * k), turn, step: several.then_some(step * k), align: ["start", "center", "end"][(first.anchor * 2.) as usize % 3], lines: written };
        if b.size.0 > 0. && b.size.1 > 0. && b.corners().iter().all(|p| p.0.abs() < FARTHEST && p.1.abs() < FARTHEST) {
            out.push(Part::Text(b));
        }
    }
}
/// Beyond this a text is not on any page.
const FARTHEST: f64 = 1e7;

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

/// The ODG with each shape as a `draw:path` and each text in its box, on a page as large as the drawing.
fn odg(drawing: &Drawing, parts: &[Part], most: Option<(f64, f64)>) -> Vec<u8> {
    let pts = |s: &Shape| edges(&s.segs);
    let bbox = |v: &[(f64, f64)]| v.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let all = bbox(&parts.iter().flat_map(|p| match p {
        Part::Shape(s) => pts(s),
        Part::Text(t) => t.corners().to_vec(),
    }).collect::<Vec<_>>());
    let (ox, oy) = (all[0], all[1]);
    let scale = most.map_or(1., |(w, h)| (w / (all[2] - all[0]).max(1.)).min(h / (all[3] - all[1]).max(1.))).min(1.);
    let scale = if scale > 0. { scale } else { 1. };
    let cm = |px: f64| format!("{:.4}cm", px * scale * PX_CM);
    let hex = |c: u32| format!("#{:06x}", c & 0xFF_FFFF);
    let (mut auto, mut page, mut named) = (String::new(), String::new(), String::new());
    for (k, s) in parts.iter().enumerate() {
        let s = match s {
            Part::Shape(s) => s,
            Part::Text(t) => {
                let grows = if t.step.is_none() { " fo:wrap-option=\"no-wrap\"" } else { "" };
                let line = t.step.map_or(String::new(), |h| format!(" fo:line-height=\"{}\"", cm(h)));
                let _ = write!(auto, "<style:style style:name=\"s{k}\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\" fo:padding=\"0cm\" draw:auto-grow-height=\"true\" draw:auto-grow-width=\"true\"{grows} draw:textarea-vertical-align=\"top\" fo:min-height=\"0cm\"/></style:style><style:style style:name=\"p{k}\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"{}\"{line} fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\"/></style:style>", t.align);
                let (x, y) = (t.corner.0 - ox, t.corner.1 - oy);
                let place = if t.turn.abs() < 1e-3 { format!("svg:x=\"{}\" svg:y=\"{}\"", cm(x), cm(y)) } else { format!("draw:transform=\"rotate({:.6}) translate({} {})\"", -t.turn, cm(x), cm(y)) };
                let _ = write!(page, "<draw:frame draw:style-name=\"s{k}\" {place} svg:width=\"{}\" svg:height=\"{}\"><draw:text-box>", cm(t.size.0), cm(t.size.1));
                for (n, l) in t.lines.iter().enumerate() {
                    let _ = write!(page, "<text:p text:style-name=\"p{k}\">");
                    for (j, (text, look, size)) in l.iter().enumerate() {
                        let _ = write!(auto, "<style:style style:name=\"t{k}-{n}-{j}\" style:family=\"text\"><style:text-properties {look} fo:font-size=\"{:.2}pt\"/></style:style>", (size * scale * 0.75).clamp(0.5, 4000.));
                        // Several spaces are one in ODF.
                        let _ = write!(page, "<text:span text:style-name=\"t{k}-{n}-{j}\">{}</text:span>", ooxml::xml::escape(text).replace("  ", " <text:s/>").replacen(' ', "<text:s/>", text.starts_with(' ') as usize));
                    }
                    page.push_str("</text:p>");
                }
                page.push_str("</draw:text-box></draw:frame>");
                continue;
            }
        };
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

    fn of(svg: &[u8]) -> Result<Imported, String> {
        import(svg, &mut Fonts::default(), None)
    }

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
  <image width="9" height="9"/>
</svg>"##;
        let r = of(svg).unwrap();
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
        let i = of(b"<svg xmlns='http://www.w3.org/2000/svg'><path d='M0 0L50 50L90 0' fill='none' stroke='red' stroke-width='9' stroke-linecap='round' stroke-linejoin='bevel'/><path d='M0 60L50 90L90 60' fill='none' stroke='red'/></svg>").unwrap();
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
        let r = of(svg).unwrap();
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
    fn texts_are_text_boxes() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="400"><rect width="800" height="400" fill="#eee"/>
<text x="400" y="100" text-anchor="middle" font-family="Liberation Serif" font-size="40" fill="#336699" font-weight="bold">Solar &amp; <tspan font-style="italic" fill="red">wind</tspan></text>
<text x="50" y="200" font-size="20">One<tspan x="50" dy="1.5em">two</tspan><tspan x="50" dy="1.5em">three</tspan></text>
<text transform="translate(600 300) rotate(-90)" font-size="16" fill-opacity=".5">Up</text></svg>"##;
        let r = of(svg).unwrap();
        assert_eq!((r.shapes, r.skipped), (4, 0));
        let p = super::super::to_pptx(&r.odg).unwrap();
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        let x = super::super::draw_tests::part(&p.bytes, "ppt/slides/slide1.xml");
        assert!(x.contains(">Solar &amp; </a:t>") && x.contains("sz=\"3000\"") && x.contains("i=\"1\"") && x.contains("algn=\"ctr\"") && x.contains("336699") && x.contains("Liberation Serif"), "{x}");
        // Drawn where the file says, each line.
        let mut f = Fonts::default();
        let mut e = presentation::edit::Editor::new(p.bytes).unwrap();
        let pages = e.draw(0, &mut f).unwrap().0;
        let mut at = vec![];
        for c in &pages.commands {
            if let render::Command::Text { x, y, shape, rotation, .. } = c {
                at.push((shape.text.trim().to_string(), x / 0.75, y / 0.75, *rotation));
            }
        }
        let want = render::metafile::read(svg, &mut f, 800., 400.).unwrap();
        let mut n = 0;
        for c in &want {
            if let render::Command::Text { x, y, shape, rotation, .. } = c {
                n += 1;
                let t = shape.text.trim();
                assert!(at.iter().any(|a| a.0 == t && (a.1 - x).abs() < 0.3 && (a.2 - y).abs() < 0.3 && (a.3 - rotation).abs() < 0.1), "{t} {x} {y} {rotation}: {at:?}");
            }
        }
        assert_eq!(n, 6);
        // Half as large, with its letters.
        let r = import(svg, &mut f, Some((400., 400.))).unwrap();
        assert!(super::super::draw_tests::part(&r.odg, "content.xml").contains("fo:font-size=\"15.00pt\""));
    }
    #[test]
    fn hostile_or_empty_files() {
        assert!(of(b"<html/>").is_err());
        assert!(of(b"<svg xmlns='http://www.w3.org/2000/svg'><text> </text></svg>").is_err());
        assert!(of(br#"<!DOCTYPE svg [<!ENTITY a "aaaa">]><svg/>"#).is_err());
        assert!(of(b"<svg><path d='M0 0 L 1e400 5 a 1 1 0 0 0'/></svg>").is_err());
    }
}
