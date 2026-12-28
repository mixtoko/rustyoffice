//! What is drawn by hand, kept as freehand lines that can be changed as any shape.
use std::fmt::Write;

const EMU: f32 = 12_700.;
const MAX_POINTS: usize = 20_000;

/// A line of the pen, in points. The highlighter is see-through.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub points: Vec<(f32, f32)>,
    pub color: u32,
    pub width: f32,
    /// From 0 to 1.
    pub opacity: f32,
}
fn emu(v: f32) -> i64 {
    (v * EMU).round() as i64
}
impl Stroke {
    /// The same without what could not be written; `None` if nothing is left. A dot is a very short line: with round ends it is
    /// seen as one.
    pub fn sound(&self) -> Option<Stroke> {
        let mut points: Vec<(f32, f32)> = self.points.iter().copied().filter(|p| p.0.is_finite() && p.1.is_finite() && p.0.abs().max(p.1.abs()) < 1e6).take(MAX_POINTS).collect();
        let first = *points.first()?;
        if points.len() == 1 {
            points.push((first.0 + 0.1, first.1));
        }
        Some(Stroke { points, ..*self })
    }
    /// The box of its points. It is never flat: some programs do not draw what is.
    pub fn bbox(&self) -> [f32; 4] {
        let (x0, y0, x1, y1) = self.points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.0), m.3.max(p.1)));
        if self.points.is_empty() { [0.; 4] } else { [x0, y0, (x1 - x0).max(0.5), (y1 - y0).max(0.5)] }
    }
    /// Its `a:custGeom`, for a shape as big as its box.
    pub fn geometry(&self) -> String {
        let [x, y, w, h] = self.bbox();
        let mut o = format!("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{}\" h=\"{}\" fill=\"none\">", emu(w), emu(h));
        for (i, p) in self.points.iter().enumerate() {
            let tag = if i == 0 { "moveTo" } else { "lnTo" };
            let _ = write!(o, "<a:{tag}><a:pt x=\"{}\" y=\"{}\"/></a:{tag}>", emu(p.0 - x), emu(p.1 - y));
        }
        o + "</a:path></a:pathLst></a:custGeom>"
    }
    /// Its `a:ln`, with that prefix.
    pub fn line(&self, a: &str) -> String {
        let alpha = if self.opacity < 1. { format!("<{a}:alpha val=\"{}\"/>", (self.opacity.clamp(0., 1.) * 100_000.).round() as i64) } else { String::new() };
        format!("<{a}:ln w=\"{}\" cap=\"rnd\"><{a}:solidFill><{a}:srgbClr val=\"{:06X}\">{alpha}</{a}:srgbClr></{a}:solidFill><{a}:round/></{a}:ln>", emu(self.width.clamp(0.1, 200.)), self.color & 0xFFFFFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_and_nonsense() {
        let s = |points: Vec<(f32, f32)>| Stroke { points, color: 0x11FF0000, width: 2., opacity: 0.4 };
        assert_eq!((s(vec![]).sound(), s(vec![(f32::NAN, 1.)]).sound()), (None, None));
        let dot = s(vec![(5., 5.), (f32::INFINITY, 0.)]).sound().unwrap();
        assert_eq!((dot.points.len(), dot.bbox()), (2, [5., 5., 0.5, 0.5]));
        assert!(dot.geometry().contains("<a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo><a:lnTo>"));
        assert!(dot.line("b").contains("val=\"FF0000\"><b:alpha val=\"40000\"/>"));
    }
}
