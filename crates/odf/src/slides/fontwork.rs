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
    let kind = g.attr("draw:type").unwrap_or("");
    if g.attr("draw:text-path") != Some("true") && !kind.starts_with("fontwork") {
        return None;
    }
    let found = TYPES.iter().find(|t| t.1 == kind).map(|t| t.0);
    let preset = found.unwrap_or("textPlain");
    let names: Vec<String> = render::fontwork::defaults(preset).into_iter().map(|a| a.0).collect();
    let mods: Vec<f64> = g.attr("draw:modifiers").unwrap_or("").split_whitespace().filter_map(|x| x.parse::<f64>().ok()).filter(|x| x.is_finite()).collect();
    let adj = if found.is_some() { names.iter().zip(&mods).map(|(n, m)| (n.clone(), from_odf(unit(preset, n), *m))).collect() } else { vec![] };
    let keep = |k: &str| g.attr(k).map(String::from);
    Some(TextWarp {
        preset: preset.into(),
        adj,
        odf_type: if found.is_none() && !kind.is_empty() { Some(kind.into()) } else { None },
        mode: keep("draw:text-path-mode"),
        scale: keep("draw:text-path-scale"),
        same_heights: g.attr("draw:text-path-same-letter-heights") == Some("true"),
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
                let m = to_odf(unit(&w.preset, n), v);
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
    fn letters_take_the_paint() {
        let b = "<a:p><a:r><a:rPr lang=\"es\" sz=\"3600\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill><a:latin typeface=\"X\"/></a:rPr><a:t>a</a:t></a:r><a:endParaRPr lang=\"es\"/></a:p>";
        let p = "<a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>";
        let o = paint_runs(b, p);
        assert_eq!(o, format!("<a:p><a:r><a:rPr lang=\"es\" sz=\"3600\">{p}<a:latin typeface=\"X\"/></a:rPr><a:t>a</a:t></a:r><a:endParaRPr lang=\"es\">{p}</a:endParaRPr></a:p>"));
    }
}
