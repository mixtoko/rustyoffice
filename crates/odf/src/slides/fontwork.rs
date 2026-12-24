//! Fontwork in ODF (`draw:enhanced-geometry` with `draw:text-path="true"`) to the OOXML text warp
//! presets and back, with the names and adjust units LibreOffice uses between them.
use super::dom::{xml_escape, El};
use super::model::TextWarp;
use std::fmt::Write;

/// OOXML preset and ODF type, as LibreOffice pairs them.
pub const TYPES: [(&str, &str); 40] = [
    ("textPlain", "fontwork-plain-text"),
    ("textStop", "fontwork-stop"),
    ("textTriangle", "fontwork-triangle-up"),
    ("textTriangleInverted", "fontwork-triangle-down"),
    ("textChevron", "fontwork-chevron-up"),
    ("textChevronInverted", "fontwork-chevron-down"),
    ("textRingInside", "mso-spt142"),
    ("textRingOutside", "mso-spt143"),
    ("textArchUp", "fontwork-arch-up-curve"),
    ("textArchDown", "fontwork-arch-down-curve"),
    ("textCircle", "fontwork-circle-curve"),
    ("textButton", "fontwork-open-circle-curve"),
    ("textArchUpPour", "fontwork-arch-up-pour"),
    ("textArchDownPour", "fontwork-arch-down-pour"),
    ("textCirclePour", "fontwork-circle-pour"),
    ("textButtonPour", "fontwork-open-circle-pour"),
    ("textCurveUp", "fontwork-curve-up"),
    ("textCurveDown", "fontwork-curve-down"),
    ("textCanUp", "mso-spt174"),
    ("textCanDown", "mso-spt175"),
    ("textWave1", "fontwork-wave"),
    ("textWave2", "mso-spt157"),
    ("textDoubleWave1", "mso-spt158"),
    ("textWave4", "mso-spt159"),
    ("textInflate", "fontwork-inflate"),
    ("textDeflate", "mso-spt161"),
    ("textInflateBottom", "mso-spt162"),
    ("textDeflateBottom", "mso-spt163"),
    ("textInflateTop", "mso-spt164"),
    ("textDeflateTop", "mso-spt165"),
    ("textDeflateInflate", "mso-spt166"),
    ("textDeflateInflateDeflate", "mso-spt167"),
    ("textFadeRight", "fontwork-fade-right"),
    ("textFadeLeft", "fontwork-fade-left"),
    ("textFadeUp", "fontwork-fade-up"),
    ("textFadeDown", "fontwork-fade-down"),
    ("textSlantUp", "fontwork-slant-up"),
    ("textSlantDown", "fontwork-slant-down"),
    ("textCascadeUp", "fontwork-fade-up-and-right"),
    ("textCascadeDown", "fontwork-fade-up-and-left"),
];

/// How an adjust value is written in ODF: an angle in degrees, the waves' shift, the pour's
/// radius or a length of the 21600 box.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Angle,
    Shift,
    Radius,
    Box,
}
fn unit(preset: &str, name: &str) -> Unit {
    let polar = matches!(preset, "textArchUp" | "textArchDown" | "textCircle" | "textButton");
    let pour = matches!(preset, "textArchUpPour" | "textArchDownPour" | "textCirclePour" | "textButtonPour");
    let wave = matches!(preset, "textWave1" | "textWave2" | "textWave4" | "textDoubleWave1");
    match name {
        _ if polar => Unit::Angle,
        "adj1" if pour => Unit::Angle,
        "adj2" if pour => Unit::Radius,
        "adj2" if wave => Unit::Shift,
        _ => Unit::Box,
    }
}
fn to_odf(u: Unit, v: i64) -> f64 {
    let v = v as f64;
    match u {
        Unit::Angle => (v / 60_000.).rem_euclid(360.),
        Unit::Shift => (v + 50_000.) * 0.216,
        Unit::Radius => v * 0.108,
        Unit::Box => v * 0.216,
    }
}
fn from_odf(u: Unit, v: f64) -> i64 {
    let r = match u {
        Unit::Angle => v.rem_euclid(360.) * 60_000.,
        Unit::Shift => v / 0.216 - 50_000.,
        Unit::Radius => v / 0.108,
        Unit::Box => v / 0.216,
    };
    r.round().clamp(-1e9, 1e9) as i64
}

/// The warp of a `draw:enhanced-geometry`, if it is fontwork.
pub(crate) fn read(g: &El) -> Option<TextWarp> {
    let mut w = read_from(&|k| g.attr(&format!("draw:{k}")))?;
    if g.attr("ro:own") == Some("true") {
        (w.mode, w.scale) = (None, None);
    }
    Some(w)
}
/// The same from the attributes `draw:…`, by the rest of their name.
pub(crate) fn read_from<'a>(attr: &dyn Fn(&str) -> Option<&'a str>) -> Option<TextWarp> {
    let kind = attr("type").unwrap_or("");
    if attr("text-path") != Some("true") && !kind.starts_with("fontwork") {
        return None;
    }
    let found = TYPES.iter().find(|t| t.1 == kind).map(|t| t.0);
    let preset = found.unwrap_or("textPlain");
    let names: Vec<String> = render::fontwork::defaults(preset).into_iter().map(|a| a.0).collect();
    let mods: Vec<f64> = attr("modifiers").unwrap_or("").split_whitespace().filter_map(|x| x.parse::<f64>().ok()).filter(|x| x.is_finite()).collect();
    let whole = |m: f64| if preset == "textCircle" && (m + 179.).abs() < 1e-6 { 180. } else { m };
    let adj = if found.is_some() { names.iter().zip(&mods).map(|(n, m)| (n.clone(), from_odf(unit(preset, n), whole(*m)))).collect() } else { vec![] };
    let keep = |k: &str| attr(k).map(String::from);
    Some(TextWarp {
        preset: preset.into(),
        adj,
        odf_type: if found.is_none() && !kind.is_empty() { Some(kind.into()) } else { None },
        mode: keep("text-path-mode"),
        scale: keep("text-path-scale"),
        same_heights: attr("text-path-same-letter-heights") == Some("true"),
    })
}

/// `draw:enhanced-geometry` of a fontwork shape. LibreOffice draws the paths of its own type.
pub(crate) fn write(w: &TextWarp, mirror: &str) -> String {
    let kind = w.odf_type.clone().or_else(|| TYPES.iter().find(|t| t.0 == w.preset).map(|t| t.1.to_string())).unwrap_or_else(|| "fontwork-plain-text".into());
    let mut o = String::from("<draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:text-areas=\"0 0 21600 21600\" draw:text-path=\"true\"");
    // Along a single path, LibreOffice keeps the size of the letters only with the scale of the shape.
    let follows = matches!(w.preset.as_str(), "textArchUp" | "textArchDown" | "textCircle" | "textButton");
    let scale = w.scale.as_deref().unwrap_or(if follows { "shape" } else { "path" });
    let _ = write!(o, " draw:text-path-mode=\"{}\" draw:text-path-scale=\"{}\"", xml_escape(w.mode.as_deref().unwrap_or("path")), xml_escape(scale));
    let _ = write!(o, " draw:text-path-same-letter-heights=\"{}\" draw:type=\"{}\"", w.same_heights, xml_escape(&kind));
    if w.odf_type.is_none() {
        let defaults = render::fontwork::defaults(&w.preset);
        let mods: Vec<String> = defaults
            .iter()
            .map(|(n, d)| {
                let v = w.adj.iter().find(|a| &a.0 == n).map_or(d.round() as i64, |a| a.1);
                let mut m = to_odf(unit(&w.preset, n), v);
                // A whole circle, which LibreOffice writes as it would not be drawn otherwise.
                if w.preset == "textCircle" && (m - 180.).abs() < 1e-6 {
                    m = -179.;
                }
                if (m - m.round()).abs() < 1e-6 { format!("{}", m.round() as i64) } else { format!("{m:.3}") }
            })
            .collect();
        if !mods.is_empty() {
            let _ = write!(o, " draw:modifiers=\"{}\"", mods.join(" "));
        }
    }
    let _ = write!(o, "{mirror}/>");
    o
}

/// What the warp of OOXML does not say, `key=value;…`: `presentation::fontwork` looks at `scale`, `same` and `side`,
/// where the shape puts its text. LibreOffice does not look at its paragraphs.
pub(crate) fn told(w: &TextWarp, side: Option<&str>) -> Option<String> {
    let v = [("mode", w.mode.as_deref()), ("scale", w.scale.as_deref()), ("same", w.same_heights.then_some("true")), ("type", w.odf_type.as_deref()), ("side", side.filter(|_| w.scale.is_some()))];
    let v: Vec<String> = v.into_iter().filter_map(|(k, v)| Some(format!("{k}={}", v.filter(|v| is_word(v))?))).collect();
    (!v.is_empty()).then(|| v.join(";"))
}
fn is_word(v: &str) -> bool {
    !v.is_empty() && v.len() <= 60 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
/// Takes it back. The type is that of a warp without a preset only while it has none.
pub(crate) fn tell(w: &mut TextWarp, v: &str) {
    for (k, v) in v.split(';').filter_map(|p| p.split_once('=')).filter(|p| is_word(p.1)) {
        match k {
            "mode" => w.mode = Some(v.into()),
            "scale" => w.scale = Some(v.into()),
            "same" => w.same_heights = v == "true",
            "type" if w.preset == "textPlain" => w.odf_type = Some(v.into()),
            _ => {}
        }
    }
}

/// The `a:prstTxWarp` of a warp.
pub(crate) fn pptx(w: &TextWarp) -> String {
    let mut o = format!("<a:prstTxWarp prst=\"{}\"><a:avLst>", xml_escape(&w.preset));
    for (n, v) in &w.adj {
        let _ = write!(o, "<a:gd name=\"{}\" fmla=\"val {v}\"/>", xml_escape(n));
    }
    o += "</a:avLst></a:prstTxWarp>";
    o
}

/// Gives the letters of a PPTX text body the paint `paint` (outline, fill and effects, in that
/// order), instead of their own colour.
pub(crate) fn paint_runs(body: &str, paint: &str) -> String {
    let mut o = String::with_capacity(body.len() + paint.len() * 4);
    let mut rest = body;
    loop {
        let next = ["<a:rPr", "<a:endParaRPr"].iter().filter_map(|t| rest.find(t).map(|i| (i, *t))).min_by_key(|x| x.0);
        let Some((i, tag)) = next else { break };
        let Some(end) = rest[i..].find('>').map(|e| i + e) else { break };
        o.push_str(&rest[..i]);
        let head = &rest[i..end];
        rest = &rest[end + 1..];
        if let Some(h) = head.strip_suffix('/') {
            let _ = write!(o, "{h}>{paint}</{}>", &tag[1..]);
        } else {
            let _ = write!(o, "{head}>{paint}");
            // Its own colour goes: the fontwork's paint is the one that counts.
            if rest.starts_with("<a:solidFill>") {
                if let Some(e) = rest.find("</a:solidFill>") {
                    rest = &rest[e + "</a:solidFill>".len()..];
                }
            }
        }
    }
    o.push_str(rest);
    o
}

/// The paint of a run of PPTX (`a:ln`, a fill and `a:effectLst`) as Word writes it for the
/// letters of WordArt: `w14:shadow`, `w14:textOutline` and `w14:textFill`, in that order.
pub(crate) fn word_paint(dml: &str) -> String {
    let w14 = |x: &str| -> String {
        let mut o = String::with_capacity(x.len() * 2);
        let mut rest = x;
        while let Some(i) = rest.find('<') {
            o.push_str(&rest[..i]);
            let end = rest[i..].find('>').map_or(rest.len(), |e| i + e + 1);
            let tag = &rest[i..end];
            let tag = tag.replacen("<a:", "<w14:", 1).replacen("</a:", "</w14:", 1);
            // Attributes go with the prefix too.
            let mut t = String::new();
            let mut quoted = false;
            let mut prev = ' ';
            for c in tag.chars() {
                if c == '"' {
                    quoted = !quoted;
                }
                if !quoted && prev == ' ' && c.is_ascii_alphabetic() {
                    t.push_str("w14:");
                }
                t.push(c);
                prev = c;
            }
            o.push_str(&t);
            rest = &rest[end..];
        }
        o.push_str(rest);
        o
    };
    let part = |open: &str, close: &str| -> Option<&str> {
        let i = dml.find(open)?;
        let e = dml[i..].find(close)? + i + close.len();
        Some(&dml[i..e])
    };
    let mut o = String::new();
    if let Some(e) = part("<a:outerShdw", "</a:outerShdw>") {
        o += &w14(e).replacen("<w14:outerShdw", "<w14:shadow", 1).replacen("</w14:outerShdw>", "</w14:shadow>", 1).replace(" w14:rotWithShape=\"0\"", "");
    }
    if let Some(e) = part("<a:ln", "</a:ln>") {
        o += &w14(e).replacen("<w14:ln", "<w14:textOutline", 1).replacen("</w14:ln>", "</w14:textOutline>", 1);
    }
    // The fill is the first one outside the line.
    let outside = match (dml.find("<a:ln"), dml.find("</a:ln>")) {
        (Some(a), Some(b)) => format!("{}{}", &dml[..a], &dml[b + 7..]),
        _ => dml.to_string(),
    };
    for (open, close) in [("<a:solidFill>", "</a:solidFill>"), ("<a:gradFill", "</a:gradFill>"), ("<a:noFill/>", "")] {
        if let Some(i) = outside.find(open) {
            let e = if close.is_empty() { i + open.len() } else { outside[i..].find(close).map_or(i, |e| e + i + close.len()) };
            if outside.find("<a:effectLst").is_none_or(|k| k > i) {
                o += &format!("<w14:textFill>{}</w14:textFill>", w14(&outside[i..e]));
                break;
            }
        }
    }
    o
}

/// Gives the letters of the paragraphs of a text box of Word the paint `paint` (in `w14`).
pub(crate) fn paint_word_runs(text: &str, paint: &str) -> String {
    let mut o = String::with_capacity(text.len() + paint.len() * 4);
    let mut rest = text;
    while let Some(i) = rest.find("<w:r>").or_else(|| rest.find("<w:r ")) {
        let Some(e) = rest[i..].find('>').map(|e| i + e + 1) else { break };
        o.push_str(&rest[..e]);
        rest = &rest[e..];
        if rest.starts_with("<w:rPr>") {
            let Some(end) = rest.find("</w:rPr>") else { break };
            o.push_str(&rest[..end]);
            o.push_str(paint);
            rest = &rest[end..];
        } else {
            o.push_str("<w:rPr>");
            o.push_str(paint);
            o.push_str("</w:rPr>");
        }
    }
    o.push_str(rest);
    o
}

/// The paint of the letters of a WordArt (the `w:rPr` of a run of Word), as the children of an
/// `a:rPr`: outline, fill and shadow.
pub(crate) fn dml_of_word(rpr: &crate::text::dom::E) -> Vec<crate::text::dom::H> {
    use crate::text::dom::{E, H};
    fn plain(e: &E, depth: usize) -> E {
        let n = e.n.strip_prefix("w14:").map_or_else(|| e.n.clone(), |n| format!("a:{n}"));
        let a = e.a.iter().map(|(k, v)| (k.strip_prefix("w14:").unwrap_or(k).to_string(), v.clone())).collect();
        let h = if depth > 16 { vec![] } else { e.h.iter().filter_map(|c| if let H::E(c) = c { Some(H::E(plain(c, depth + 1))) } else { None }).collect() };
        E { n, a, h }
    }
    let mut o = vec![];
    if let Some(l) = rpr.child("w14:textOutline") {
        let mut l = plain(l, 0);
        l.n = "a:ln".into();
        o.push(H::E(l));
    }
    match rpr.child("w14:textFill").and_then(|f| f.elems().next()) {
        Some(f) => o.push(H::E(plain(f, 0))),
        None => {
            if let Some(c) = rpr.child("w:color").and_then(|c| c.attr("w:val")).filter(|v| v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())) {
                let clr = E { n: "a:srgbClr".into(), a: vec![("val".into(), c.to_string())], h: vec![] };
                o.push(H::E(E { n: "a:solidFill".into(), a: vec![], h: vec![H::E(clr)] }));
            }
        }
    }
    if let Some(d) = rpr.child("w14:shadow") {
        let mut d = plain(d, 0);
        d.n = "a:outerShdw".into();
        o.push(H::E(E { n: "a:effectLst".into(), a: vec![], h: vec![H::E(d)] }));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::dom::read as parse;

    fn geometry(x: &str) -> El {
        parse(x.as_bytes()).unwrap()
    }
    #[test]
    fn libreoffice_types_and_units() {
        let w = read(&geometry("<draw:enhanced-geometry xmlns:draw='urn:oasis:names:tc:opendocument:xmlns:drawing:1.0' draw:text-path='true' draw:type='fontwork-wave' draw:modifiers='2700 21600' draw:text-path-mode='shape' draw:text-path-scale='shape' draw:text-path-same-letter-heights='true'/>")).unwrap();
        assert_eq!(w.preset, "textWave1");
        assert_eq!(w.adj, [("adj1".to_string(), 12500), ("adj2".to_string(), 50000)]);
        assert_eq!((w.mode.as_deref(), w.scale.as_deref(), w.same_heights), (Some("shape"), Some("shape"), true));
        let x = write(&w, "");
        assert!(x.contains("draw:type=\"fontwork-wave\"") && x.contains("draw:modifiers=\"2700 21600\"") && x.contains("draw:text-path-mode=\"shape\""), "{x}");
        // Angles in degrees, and the radius of the pours in half units.
        let w = read(&geometry("<draw:enhanced-geometry xmlns:draw='urn:oasis:names:tc:opendocument:xmlns:drawing:1.0' draw:text-path='true' draw:type='fontwork-arch-up-pour' draw:modifiers='180 5400'/>")).unwrap();
        assert_eq!(w.adj, [("adj1".to_string(), 10_800_000), ("adj2".to_string(), 50000)]);
        // A type with no preset of its own is kept, drawn plain.
        let w = read(&geometry("<draw:enhanced-geometry xmlns:draw='urn:oasis:names:tc:opendocument:xmlns:drawing:1.0' draw:text-path='true' draw:type='fontwork-arch-left-curve' draw:modifiers='90'/>")).unwrap();
        assert_eq!((w.preset.as_str(), w.odf_type.as_deref()), ("textPlain", Some("fontwork-arch-left-curve")));
        assert!(write(&w, "").contains("fontwork-arch-left-curve"));
        // Not fontwork.
        assert!(read(&geometry("<draw:enhanced-geometry xmlns:draw='urn:oasis:names:tc:opendocument:xmlns:drawing:1.0' draw:type='ellipse'/>")).is_none());
        // Every preset has a type, and every type is a preset.
        for (p, _) in TYPES {
            assert!(render::fontwork::is_warp(p), "{p}");
        }
        assert_eq!(TYPES.len(), render::fontwork::PRESETS.len());
    }
    #[test]
    fn word_paint_both_ways() {
        let dml = "<a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"002060\"/></a:solidFill></a:ln><a:gradFill rotWithShape=\"1\"><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs></a:gsLst><a:lin ang=\"5400000\" scaled=\"0\"/></a:gradFill><a:effectLst><a:outerShdw blurRad=\"0\" dist=\"38100\" dir=\"2700000\" algn=\"ctr\" rotWithShape=\"0\"><a:srgbClr val=\"000000\"/></a:outerShdw></a:effectLst>";
        let w = word_paint(dml);
        assert_eq!(
            w,
            "<w14:shadow w14:blurRad=\"0\" w14:dist=\"38100\" w14:dir=\"2700000\" w14:algn=\"ctr\"><w14:srgbClr w14:val=\"000000\"/></w14:shadow><w14:textOutline w14:w=\"9525\"><w14:solidFill><w14:srgbClr w14:val=\"002060\"/></w14:solidFill></w14:textOutline><w14:textFill><w14:gradFill w14:rotWithShape=\"1\"><w14:gsLst><w14:gs w14:pos=\"0\"><w14:srgbClr w14:val=\"FF0000\"/></w14:gs></w14:gsLst><w14:lin w14:ang=\"5400000\" w14:scaled=\"0\"/></w14:gradFill></w14:textFill>"
        );
        let runs = paint_word_runs("<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>a</w:t></w:r><w:r><w:t>b</w:t></w:r></w:p>", "<P/>");
        assert_eq!(runs, "<w:p><w:r><w:rPr><w:b/><P/></w:rPr><w:t>a</w:t></w:r><w:r><w:rPr><P/></w:rPr><w:t>b</w:t></w:r></w:p>");
        // And back, read as the paint of a run of a slide.
        let x = format!("<w:rPr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w:color w:val=\"123456\"/>{w}</w:rPr>");
        let e = crate::text::dom::read(x.as_bytes()).unwrap();
        let v = dml_of_word(&e);
        let names: Vec<&str> = v.iter().filter_map(|h| if let crate::text::dom::H::E(e) = h { Some(e.n.as_str()) } else { None }).collect();
        assert_eq!(names, ["a:ln", "a:gradFill", "a:effectLst"]);
    }
    #[test]
    fn letters_take_the_paint() {
        let b = "<a:p><a:r><a:rPr lang=\"es\" sz=\"3600\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill><a:latin typeface=\"X\"/></a:rPr><a:t>a</a:t></a:r><a:endParaRPr lang=\"es\"/></a:p>";
        let p = "<a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>";
        let o = paint_runs(b, p);
        assert_eq!(o, format!("<a:p><a:r><a:rPr lang=\"es\" sz=\"3600\">{p}<a:latin typeface=\"X\"/></a:rPr><a:t>a</a:t></a:r><a:endParaRPr lang=\"es\">{p}</a:endParaRPr></a:p>"));
    }
}
