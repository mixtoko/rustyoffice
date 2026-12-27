//! Shapes of a slide or a drawing for a text document, as `w:drawing` has them inside.
use super::language::Lang;
use super::model::*;
use super::write_pptx::{image_kind, in_text};
use super::{read_pptx, Zip};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Shapes ready to go in the line of a text document.
pub struct ForWriter {
    /// `a:graphic`, whose pictures and charts, each on its own count, are called `NAME` and their number.
    pub graphic: String,
    pub name: String,
    pub description: Option<String>,
    /// In EMU.
    pub width: Emu,
    pub height: Emu,
    pub pictures: Vec<Picture>,
    /// The part and the workbook of each, as they were.
    pub charts: Vec<(Vec<u8>, Vec<u8>)>,
}
pub struct Picture {
    pub data: Vec<u8>,
    pub ext: String,
    pub kind: &'static str,
}
/// Each one is put in the document by itself, which has to be read and written for it.
const MOST_CHARTS: usize = 200;
/// Name of the relationships of the pictures and the charts, until they have their own.
pub const NAME: &str = "rustyPicture";

/// The numbers of the shapes without text begin here.
const NO_TEXT: u32 = 1 << 24;

/// What there is on the first page of a PPTX, as shapes no wider than `width` and no taller than
/// `height`. An error when something in it would be lost (a table, a chart that
/// Word does not take in a group, a video).
pub fn for_writer(ooxml: &[u8], width: Emu, height: Emu) -> Result<ForWriter, String> {
    let lost = || "las formas copiadas usan algo que no se puede pegar aquí".to_string();
    let mut z = Zip::from_bytes(ooxml)?;
    let mut p = read_pptx::read(&mut z)?;
    let mut v = std::mem::take(&mut p.slides.first_mut().ok_or_else(lost)?.shapes);
    if !p.warnings.is_empty() || v.is_empty() || !v.iter().all(fits) || matches!(&v[..], [Shape { kind: Kind::Chart(_), .. }]) {
        return Err(lost());
    }
    let charts = charts(ooxml, &p).ok_or_else(lost)?;
    let modern = |b: &[u8]| ooxml::xml::Node::read(b).map_or(true, |n| ooxml::chart::modern::is_modern(&n));
    if charts.len() > MOST_CHARTS || charts.iter().any(|c| modern(&c.0)) {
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
    let k = [(width, shape.bbox.w), (height, shape.bbox.h)].iter().filter(|x| x.0 > 0 && x.1 > x.0).map(|x| x.0 as f64 / x.1 as f64).fold(1., f64::min);
    let origin = (shape.bbox.x, shape.bbox.y);
    let mut h = Host { texts: vec![], lang: p.lang, pictures: vec![], next: 1 };
    let mut numbers = HashMap::new();
    prepare(&mut shape, k, origin, &mut h, &mut numbers);
    glue(&mut shape, &numbers);
    let graphic = in_text::graphic(&shape, &mut h);
    let mut pictures = vec![];
    for m in &h.pictures {
        let m = p.media.get(*m).ok_or_else(lost)?;
        pictures.push(Picture { data: z.read(&m.origin).ok_or_else(lost)?, ext: m.ext.clone(), kind: image_kind(&m.ext) });
    }
    Ok(ForWriter { graphic, name: shape.name, description: shape.description, width: shape.bbox.w.max(0), height: shape.bbox.h.max(0), pictures, charts })
}
/// The parts and the workbooks of the charts of a PPTX, as they are in it. `None` if some is not whole.
pub(super) fn charts(ooxml: &[u8], p: &Pres) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    if p.charts.is_empty() {
        return Some(vec![]);
    }
    let mut q = ooxml::Package::from_bytes(ooxml.to_vec()).ok()?;
    p.charts.iter().map(|c| {
        let part = c.from.as_ref()?;
        Some((q.part(part).ok()?, ooxml::chart::parts::book_of(&mut q, part).unwrap_or_default()))
    }).collect()
}

pub(super) fn fits(s: &Shape) -> bool {
    let bullets = |b: &Body| b.paragraphs.iter().any(|p| matches!(p.bullet, Some(Bullet::Image { .. })));
    s.placeholder.is_none() && s.clip.is_none() && !s.text.as_deref().is_some_and(bullets) && match &s.kind {
        Kind::Table(_) => false,
        Kind::Group(v) => v.iter().all(fits),
        _ => true,
    }
}

/// Scales a shape and gives it a number, by which its text will be asked for.
fn prepare(s: &mut Shape, k: f64, origin: (Emu, Emu), h: &mut Host, numbers: &mut HashMap<u32, u32>) {
    let old = s.id;
    let by = |v: Emu| (v as f64 * k).round() as Emu;
    let b = &mut s.bbox;
    (b.x, b.y, b.w, b.h) = (by(b.x - origin.0), by(b.y - origin.1), by(b.w), by(b.h));
    if let Some(l) = &mut s.line {
        l.width = by(l.width);
    }
    if let Some(t) = &mut s.text {
        if let Some(m) = &mut t.margins {
            *m = m.map(by);
        }
        let lang = h.lang;
        h.texts.push(if t.paragraphs.iter().any(|p| !p.runs.is_empty()) { paragraphs(&t.paragraphs, k, lang) } else { String::new() });
        s.id = Some(h.texts.len() as u32 - 1);
    } else {
        s.id = Some(NO_TEXT + numbers.len() as u32);
    }
    // Of a number that is twice, the first one.
    if let Some((old, new)) = old.zip(s.id) {
        numbers.entry(old).or_insert(new);
    }
    if let Kind::Group(v) = &mut s.kind {
        v.iter_mut().for_each(|x| prepare(x, k, origin, h, numbers));
    }
}
/// The lines go on being glued to what comes with them.
fn glue(s: &mut Shape, numbers: &HashMap<u32, u32>) {
    if let Some(l) = &mut s.link {
        for e in [&mut l.begin, &mut l.end] {
            *e = e.and_then(|e| Some((*numbers.get(&e.0)?, e.1)));
        }
    }
    if let Kind::Group(v) = &mut s.kind {
        v.iter_mut().for_each(|x| glue(x, numbers));
    }
}

struct Host {
    texts: Vec<String>,
    /// That of the text that says none.
    lang: Option<Lang>,
    /// Which of the media each picture is.
    pictures: Vec<usize>,
    next: u32,
}
impl in_text::Host for Host {
    fn text(&mut self, id: u32) -> Option<String> {
        self.texts.get(id as usize).filter(|t| !t.is_empty()).cloned()
    }
    fn image(&mut self, m: usize) -> Option<String> {
        let i = self.pictures.iter().position(|x| *x == m).unwrap_or_else(|| {
            self.pictures.push(m);
            self.pictures.len() - 1
        });
        Some(format!("{NAME}{i}"))
    }
    fn keeps_glue(&self) -> bool {
        true
    }
    fn chart(&mut self, i: usize) -> Option<String> {
        Some(format!("{NAME}{i}"))
    }
    fn next(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
}

/// A number of a list, as PowerPoint writes it.
fn number(kind: &str, n: u32) -> String {
    let (f, before, after) = super::write_odp::numbering(kind);
    let n = match f {
        "a" | "A" => {
            let c = (b'a' + ((n - 1) % 26) as u8) as char;
            c.to_string().repeat(((n - 1) / 26 + 1).min(20) as usize)
        }
        "i" | "I" => crate::text::odt_write::roman(n.min(3999)).to_lowercase(),
        _ => n.to_string(),
    };
    format!("{before}{}{after}", if matches!(f, "A" | "I") { n.to_uppercase() } else { n })
}

/// Box of what is seen of some shapes, which may be turned.
pub(super) fn seen(v: &[Shape]) -> Rect {
    let mut turned = v.to_vec();
    for s in &mut turned {
        let (sin, cos) = s.bbox.rot.to_radians().sin_cos();
        let (w, h) = (s.bbox.w as f64, s.bbox.h as f64);
        let (x, y) = (s.bbox.x as f64 + w / 2., s.bbox.y as f64 + h / 2.);
        let (w, h) = ((w * cos).abs() + (h * sin).abs(), (w * sin).abs() + (h * cos).abs());
        s.bbox = Rect { x: (x - w / 2.).round() as Emu, y: (y - h / 2.).round() as Emu, w: w.round() as Emu, h: h.round() as Emu, ..Default::default() };
    }
    super::read_odp::box_of(&turned)
}

fn twips(v: f64) -> i64 {
    v.clamp(-31_680., 31_680.).round() as i64
}

/// Paragraphs of a shape as those of a text document. The marks of the lists are written.
fn paragraphs(v: &[Paragraph], k: f64, lang: Option<Lang>) -> String {
    let mut o = String::new();
    let mut counts = [0u32; 9];
    for p in v {
        let level = p.level.min(8) as usize;
        counts[level + 1..].fill(0);
        let mark = match p.bullet.as_ref().filter(|_| !p.runs.is_empty()) {
            Some(Bullet::CharProps { c, .. }) => Some(c.clone()),
            Some(Bullet::Num { kind, start, .. }) => {
                counts[level] = if counts[level] == 0 { (*start).max(1) } else { counts[level].saturating_add(1) };
                Some(number(kind, counts[level]))
            }
            _ => None,
        };
        if !matches!(p.bullet, Some(Bullet::Num { .. })) {
            counts[level] = 0;
        }
        o += "<w:p><w:pPr>";
        if p.rtl == Some(true) {
            o += "<w:bidi/>";
        }
        let side = |s: Option<Space>| twips(match s {
            Some(Space::Pt(v) | Space::Least(v) | Space::Added(v)) => v as f64 * 20. * k,
            // A part of the line.
            Some(Space::Pct(v)) => v as f64 * p.runs.iter().find_map(|r| if let Run::Text(_, c) = r { c.size } else { None }).unwrap_or(18.) as f64 * 24. * k,
            None => 0.,
        }).max(0);
        let line = match p.line_spacing.map(|s| if let Space::Added(_) = s { s.plain(p) } else { s }) {
            Some(Space::Least(v)) => format!("w:line=\"{}\" w:lineRule=\"atLeast\"", twips(v as f64 * 20. * k).max(20)),
            Some(Space::Pct(v)) => format!("w:line=\"{}\" w:lineRule=\"auto\"", twips(v as f64 * 240.).max(20)),
            Some(Space::Pt(v)) => format!("w:line=\"{}\" w:lineRule=\"exact\"", twips(v as f64 * 20. * k).max(20)),
            Some(Space::Added(_)) | None => "w:line=\"240\" w:lineRule=\"auto\"".into(),
        };
        let _ = write!(o, "<w:spacing w:before=\"{}\" w:after=\"{}\" {line}/>", side(p.before), side(p.after));
        let emu = |v: Option<Emu>| twips(v.unwrap_or(0) as f64 / 635. * k);
        let (left, first) = (emu(p.margin_left), emu(p.indent));
        if left != 0 || first != 0 {
            let _ = write!(o, "<w:ind w:left=\"{}\" {}=\"{}\"/>", left.max(0), if first < 0 { "w:hanging" } else { "w:firstLine" }, first.abs());
        }
        let _ = write!(o, "<w:jc w:val=\"{}\"/></w:pPr>", match p.align {
            Some(Align::Center) => "center",
            Some(Align::Right) => "right",
            Some(Align::Just) => "both",
            _ => "left",
        });
        if let Some(m) = mark {
            let first = p.runs.iter().map(|(Run::Text(_, c) | Run::Break(c) | Run::Field(_, _, c) | Run::Equation(_, c))| c).next().unwrap_or(&p.end);
            let look = Char { underline: None, strike: None, base: None, fill: None, ..first.clone() };
            let _ = write!(o, "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t><w:tab/></w:r>", rpr(&look, k, lang), super::dom::xml_escape(&m));
        }
        for r in &p.runs {
            match r {
                Run::Break(c) => {
                    let _ = write!(o, "<w:r>{}<w:br/></w:r>", rpr(c, k, lang));
                }
                Run::Equation(e, _) => o += &equations::omml::write(e),
                Run::Text(s, c) | Run::Field(_, s, c) => {
                    let _ = write!(o, "<w:r>{}", rpr(c, k, lang));
                    for (i, line) in s.split(['\n', '\u{b}']).enumerate() {
                        if i > 0 {
                            o += "<w:br/>";
                        }
                        for (i, s) in line.split('\t').enumerate() {
                            if i > 0 {
                                o += "<w:tab/>";
                            }
                            if !s.is_empty() {
                                let _ = write!(o, "<w:t xml:space=\"preserve\">{}</w:t>", super::dom::xml_escape(s));
                            }
                        }
                    }
                    o += "</w:r>";
                }
            }
        }
        o += "</w:p>";
    }
    o
}

fn rpr(c: &Char, k: f64, lang: Option<Lang>) -> String {
    let mut o = String::from("<w:rPr>");
    if let Some(f) = &c.font {
        let f = super::dom::xml_escape(f);
        let _ = write!(o, "<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:cs=\"{f}\"/>");
    }
    let on = |v: bool| if v { "" } else { " w:val=\"0\"" };
    if let Some(b) = c.bold {
        let _ = write!(o, "<w:b{0}/><w:bCs{0}/>", on(b));
    }
    if let Some(b) = c.italic {
        let _ = write!(o, "<w:i{0}/><w:iCs{0}/>", on(b));
    }
    o += ["", "<w:caps/>", "<w:smallCaps/>"][c.caps.unwrap_or(0) as usize % 3];
    o += ["", "<w:strike/>", "<w:dstrike/>"][c.strike.unwrap_or(0) as usize % 3];
    let checked = c.lang != Some(super::language::Lang::NONE);
    if !checked {
        o += "<w:noProof/>";
    }
    let _ = write!(o, "<w:color w:val=\"{:06X}\"/>", c.color.as_ref().map_or(0, |c| c.rgb & 0xFF_FFFF));
    if let Some(s) = c.spacing.filter(|s| *s != 0.) {
        let _ = write!(o, "<w:spacing w:val=\"{}\"/>", twips(s as f64 * 20. * k));
    }
    // In half points.
    let _ = write!(o, "<w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", (c.size.unwrap_or(18.) as f64 * 2. * k).round().clamp(2., 3276.) as i64);
    if let Some(u) = c.underline {
        let kind = match u.kind {
            None => "none",
            Some("dbl") => "double",
            Some("heavy") => "thick",
            Some("dotted") => "dotted",
            Some("dash") => "dash",
            Some("wavy") => "wave",
            Some(_) => "single",
        };
        let _ = write!(o, "<w:u w:val=\"{kind}\"{}/>", u.color.map_or(String::new(), |c| format!(" w:color=\"{:06X}\"", c & 0xFF_FFFF)));
    }
    if let Some(f) = c.fill {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{:06X}\"/>", f & 0xFF_FFFF);
    }
    match c.base.unwrap_or(0) {
        0 => {}
        b => o += if b > 0 { "<w:vertAlign w:val=\"superscript\"/>" } else { "<w:vertAlign w:val=\"subscript\"/>" },
    }
    if let Some(l) = c.lang.or(lang).filter(|_| checked) {
        let _ = write!(o, "<w:lang w:val=\"{}\"/>", l.as_str());
    }
    o + "</w:rPr>"
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn sp(id: u32, more: &str, xfrm: &str, text: &str) -> String {
        format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"S{id}\"/><p:cNvSpPr/><p:nvPr>{more}</p:nvPr></p:nvSpPr><p:spPr><a:xfrm {xfrm}</a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{text}</p:txBody></p:sp>")
    }
    pub fn page(shapes: &str) -> Vec<u8> {
        let x = format!("<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld></p:sld>");
        let rels = |r: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{r}</Relationships>");
        let rel = |kind: &str, to: &str| format!("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{to}\"/>");
        let main = "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>";
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, x) in [("_rels/.rels", rels(&rel("officeDocument", "ppt/presentation.xml"))), ("ppt/presentation.xml", main.into()), ("ppt/_rels/presentation.xml.rels", rels(&rel("slide", "slides/slide1.xml"))), ("ppt/slides/slide1.xml", x)] {
            w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut w, x.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
    pub const TEXT: &str = "<a:p><a:pPr marL=\"342900\" indent=\"-342900\"><a:buFont typeface=\"+mj-lt\"/><a:buAutoNum type=\"arabicPeriod\" startAt=\"3\"/></a:pPr><a:r><a:rPr lang=\"fr-FR\" sz=\"2000\" b=\"1\"/><a:t>a &lt; b</a:t></a:r></a:p><a:p><a:pPr marL=\"342900\" indent=\"-342900\"><a:buAutoNum type=\"arabicPeriod\" startAt=\"3\"/></a:pPr><a:r><a:rPr sz=\"2000\"/><a:t>c</a:t></a:r></a:p>";

    #[test]
    fn one_shape_scaled_with_its_list() {
        let r = for_writer(&page(&sp(2, "", "><a:off x=\"500000\" y=\"500000\"/><a:ext cx=\"8000000\" cy=\"2000000\"/>", TEXT)), 4_000_000, 9_000_000).unwrap();
        assert_eq!((r.width, r.height, r.pictures.len()), (4_000_000, 1_000_000, 0));
        assert!(r.graphic.contains("wps:wsp") && !r.graphic.contains("wpg:wgp"), "{}", r.graphic);
        // Half the letters, the marks written and going on.
        assert!(r.graphic.contains("<w:sz w:val=\"20\"/>") && r.graphic.contains(">3.</w:t><w:tab/>") && r.graphic.contains(">4.</w:t>"), "{}", r.graphic);
        assert!(r.graphic.contains("a &lt; b") && r.graphic.contains("<w:lang w:val=\"fr-FR\"/>") && r.graphic.contains("w:hanging=\"270\""), "{}", r.graphic);
        ooxml::xml::Node::read(format!("<x xmlns:w=\"w\" xmlns:a=\"a\" xmlns:wps=\"s\" xmlns:wpg=\"g\" xmlns:pic=\"p\" xmlns:r=\"r\">{}</x>", r.graphic).as_bytes()).unwrap();
    }
    #[test]
    fn several_shapes_go_in_a_group_as_big_as_what_is_seen() {
        let a = sp(2, "", "><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1000000\" cy=\"1000000\"/>", "<a:p/>");
        // On its side: it takes 1 by 3.
        let b = sp(3, "", "rot=\"5400000\"><a:off x=\"2000000\" y=\"2000000\"/><a:ext cx=\"3000000\" cy=\"1000000\"/>", "<a:p/>");
        let r = for_writer(&page(&(a + &b)), 9_000_000, 9_000_000).unwrap();
        assert!((r.width - 4_000_000).abs() < 9 && (r.height - 4_000_000).abs() < 9, "{} {}", r.width, r.height);
        assert!(r.graphic.contains("wpg:wgp") && r.graphic.contains("rot=\"5400000\""));
    }
    /// A line goes on ending in the shapes that come with it, with text or without it, and not in others.
    #[test]
    fn the_lines_go_on_glued() {
        let a = sp(7, "", "><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1000000\" cy=\"1000000\"/>", TEXT);
        let b = sp(9, "", "><a:off x=\"3000000\" y=\"0\"/><a:ext cx=\"1000000\" cy=\"1000000\"/>", "<a:p/>");
        let line = |to: u32| format!("<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"12\" name=\"c\"/><p:cNvCxnSpPr><a:stCxn id=\"7\" idx=\"3\"/><a:endCxn id=\"{to}\" idx=\"1\"/></p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm><a:off x=\"1000000\" y=\"500000\"/><a:ext cx=\"2000000\" cy=\"0\"/></a:xfrm><a:prstGeom prst=\"straightConnector1\"><a:avLst/></a:prstGeom></p:spPr></p:cxnSp>");
        let x = for_writer(&page(&(line(9) + &a + &b)), 9_000_000, 9_000_000).unwrap().graphic;
        let of = |k: &str| x.split(k).nth(1).unwrap().split('"').next().unwrap().to_string();
        for (k, name, site) in [("a:stCxn id=\"", "S7", 3), ("a:endCxn id=\"", "S9", 1)] {
            let id = of(k);
            assert!(x.contains(&format!("<wps:cNvPr id=\"{id}\" name=\"{name}\"")) && x.contains(&format!("{k}{id}\" idx=\"{site}\"")), "{x}");
        }
        assert_eq!(x.matches("<wps:cNvPr id=").count(), 3);
        let x = for_writer(&page(&(line(40) + &a)), 9_000_000, 9_000_000).unwrap().graphic;
        assert!(x.contains("a:stCxn") && !x.contains("a:endCxn"), "{x}");
    }
    #[test]
    fn what_would_be_lost_is_refused() {
        let x = "><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1000000\" cy=\"1000000\"/>";
        assert!(for_writer(&page(&sp(2, "<p:ph type=\"title\"/>", x, "<a:p/>")), 9, 9).is_err());
        assert!(for_writer(&page(""), 9, 9).is_err());
        assert!(for_writer(b"PK nothing", 9, 9).is_err());
        // Room for nothing is not a crash.
        for_writer(&page(&sp(2, "", x, TEXT)), 0, -5).unwrap();
        for_writer(&page(&sp(2, "", x, TEXT)), 1, 1).unwrap();
    }
    #[test]
    fn numbers_of_a_list() {
        let n: Vec<String> = [("alphaLcParenR", 28), ("romanUcPeriod", 4), ("arabicParenBoth", 7), ("romanLcPeriod", u32::MAX), ("alphaUcPeriod", u32::MAX), ("unknown", 2)].iter().map(|x| number(x.0, x.1)).collect();
        assert_eq!((n[0].as_str(), n[1].as_str(), n[2].as_str()), ("bb)", "IV.", "(7)"));
    }
}
