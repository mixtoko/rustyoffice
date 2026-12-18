//! Hatch fills: ODF `draw:hatch` (lines at any angle and distance, single, crossed or triple)
//! and OOXML `pattFill` (fixed presets). The nearest preset goes into the PPTX and the exact
//! hatch travels with the shape (`extras`, key `hatch`), so ODG to ODG loses nothing.
use super::dom::El;
use super::model::{Color, Emu, Hatch};

/// Usual distance between lines: 4 pixels at 96 dpi (LibreOffice's are about 0.1 cm).
pub const DISTANCE: Emu = 38_100;

/// Exact hatch in an `extras` value: angle in degrees, distance in EMU and number of lines.
pub fn spec(h: &Hatch) -> String {
    format!("{} {} {}", h.angle, h.distance, h.lines)
}
fn parse_spec(s: &str) -> Option<(f32, Emu, u8)> {
    let mut v = s.split_whitespace();
    let a: f32 = v.next()?.parse().ok().filter(|a: &f32| a.is_finite())?;
    let d: Emu = v.next()?.parse().ok()?;
    let l: u8 = v.next()?.parse().ok()?;
    Some((a.rem_euclid(360.), d.clamp(1_000, 3_600_000), l.clamp(1, 3)))
}

/// Nearest OOXML preset: angle to the nearest 45 degrees, crossed for two or three lines.
pub fn preset(h: &Hatch) -> &'static str {
    let a = ((h.angle.rem_euclid(180.) / 45.).round() as i32) % 4;
    match (h.lines > 1, a) {
        (false, 0) => "horz",
        (false, 1) => "upDiag",
        (false, 2) => "vert",
        (false, _) => "dnDiag",
        (true, 0 | 2) => "cross",
        (true, _) => "diagCross",
    }
}

/// Angle, distance and lines of a hatch preset (`None` for dotted and other patterns).
pub fn of_preset(prst: &str) -> Option<(f32, Emu, u8)> {
    let base = ["lt", "dk", "nar", "wd", "dash", "sm", "lg"].iter().find_map(|p| prst.strip_prefix(p).filter(|r| r.starts_with(|c: char| c.is_ascii_uppercase()))).map(|r| {
        let mut c = r.chars();
        c.next().map(|f| f.to_ascii_lowercase().to_string() + c.as_str()).unwrap_or_default()
    });
    let base = base.as_deref().unwrap_or(prst);
    let (angle, lines) = match base {
        "horz" => (0., 1),
        "vert" => (90., 1),
        "upDiag" => (45., 1),
        "dnDiag" => (135., 1),
        "cross" | "grid" => (0., 2),
        "diagCross" => (45., 2),
        _ => return None,
    };
    let d = if prst.starts_with("nar") || prst.starts_with("sm") { DISTANCE / 2 } else if prst.starts_with("lg") || prst.starts_with("wd") { DISTANCE * 2 } else { DISTANCE };
    Some((angle, d, lines))
}

/// A `pattFill` read from PPTX as a hatch, exact if the shape carries it and it still matches.
pub fn from_pattern(prst: &str, color: Color, background: Option<Color>, exact: Option<&str>) -> Option<Hatch> {
    let (angle, distance, lines) = of_preset(prst)?;
    let h = Hatch { color, background, angle, distance, lines };
    Some(match exact.and_then(parse_spec) {
        Some((angle, distance, lines)) if preset(&Hatch { angle, distance, lines, ..h }) == preset(&h) => Hatch { angle, distance, lines, ..h },
        _ => h,
    })
}

/// A `draw:hatch` with the fill colour under it if the style says so.
pub fn from_odf(h: &El, background: Option<Color>) -> Hatch {
    let color = h.attr("draw:color").and_then(super::read_odp::color).unwrap_or(0);
    let angle = h.attr("draw:rotation").and_then(angle_odf).unwrap_or(0.);
    let distance = h.attr("draw:distance").and_then(super::read_odp::length).unwrap_or(DISTANCE).clamp(1_000, 3_600_000);
    let lines = match h.attr("draw:style") {
        Some("double") => 2,
        Some("triple") => 3,
        _ => 1,
    };
    Hatch { color: Color::from_rgb(color), background, angle, distance, lines }
}
/// ODF angle: tenths of a degree without a unit, or with `deg`, `rad` or `grad`.
fn angle_odf(s: &str) -> Option<f32> {
    let s = s.trim();
    let (v, k) = if let Some(v) = s.strip_suffix("deg") {
        (v, 1.)
    } else if let Some(v) = s.strip_suffix("grad") {
        (v, 0.9)
    } else if let Some(v) = s.strip_suffix("rad") {
        (v, 180. / std::f32::consts::PI)
    } else {
        (s, 0.1)
    };
    v.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v * k).rem_euclid(360.))
}

/// Attributes of a `draw:hatch` named `name`.
pub fn odf_def(name: &str, h: &Hatch) -> String {
    let style = match h.lines {
        2 => "double",
        3 => "triple",
        _ => "single",
    };
    format!("<draw:hatch draw:name=\"{name}\" draw:style=\"{style}\" draw:color=\"#{:06x}\" draw:distance=\"{:.3}cm\" draw:rotation=\"{}\"/>", h.color.rgb & 0xFFFFFF, h.distance as f64 / 360_000., (h.angle * 10.).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_exact_hatches() {
        let h = |angle, lines| Hatch { color: Color::from_rgb(0), background: None, angle, distance: DISTANCE, lines };
        assert_eq!(preset(&h(0., 1)), "horz");
        assert_eq!(preset(&h(44., 1)), "upDiag");
        assert_eq!(preset(&h(315., 1)), "dnDiag");
        assert_eq!(preset(&h(90., 3)), "cross");
        assert_eq!(preset(&h(135., 2)), "diagCross");
        assert_eq!(of_preset("dkUpDiag"), Some((45., DISTANCE, 1)));
        assert_eq!(of_preset("smGrid"), Some((0., DISTANCE / 2, 2)));
        assert_eq!(of_preset("pct50"), None);
        let exact = Hatch { angle: 30., distance: 50_000, lines: 3, ..h(0., 1) };
        let back = from_pattern(preset(&exact), exact.color, None, Some(&spec(&exact))).unwrap();
        assert_eq!(back, exact);
        // A preset changed by hand drops the exact values.
        assert_eq!(from_pattern("vert", exact.color, None, Some(&spec(&exact))).unwrap().angle, 90.);
        assert_eq!(angle_odf("450"), Some(45.));
        assert_eq!(angle_odf("-45deg"), Some(315.));
        assert!(odf_def("T", &exact).contains("draw:style=\"triple\" draw:color=\"#000000\" draw:distance=\"0.139cm\" draw:rotation=\"300\""));
    }
}
