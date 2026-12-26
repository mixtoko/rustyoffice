//! What a shape is painted with when it is drawn: the style `standard` in ODF, and `spDef` in the theme of a PPTX.
//! LibreOffice gives it to the next one drawn: with nothing in it, that one is not seen.
use super::dom::El;
use super::model::*;
use super::read_odp::{color, length};
use super::write_odp::{cm, hex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewShapes {
    pub fill: Option<u32>,
    /// Colour and width.
    pub line: Option<(u32, Emu)>,
}
/// Those of LibreOffice.
const USUAL: NewShapes = NewShapes { fill: Some(0x729FCF), line: Some((0x3465A4, 0)) };
/// Wider lines are not for all the shapes.
const WIDEST: Emu = 1_000_000;
/// What a style leaves out, in the same order as `parts`.
const PARTS: [&str; 2] = [" draw:fill=", " draw:stroke="];

impl NewShapes {
    /// `None` if they would not be seen, as in what was saved here before.
    pub fn from_odf(standard: &El) -> Option<Self> {
        let p = standard.child("style:graphic-properties");
        let a = |k: &str| p.and_then(|p| p.attr(k));
        let fill = (a("draw:fill") != Some("none")).then(|| a("draw:fill-color").and_then(color).unwrap_or(0x729FCF));
        let line = (a("draw:stroke") != Some("none")).then(|| (a("svg:stroke-color").and_then(color).unwrap_or(0x3465A4), a("svg:stroke-width").and_then(length).unwrap_or(0).clamp(0, WIDEST)));
        Self { fill, line }.seen()
    }
    /// From the fill and the line of `spDef`.
    pub fn from_pptx(fill: Option<Fill>, line: Option<Line>) -> Option<Self> {
        let fill = match fill {
            Some(Fill::Solid(c)) => Some(c.rgb),
            Some(Fill::Nothing) => None,
            _ => return None,
        };
        Self { fill, line: line.and_then(|l| Some((l.color?.rgb, l.width.clamp(0, WIDEST)))) }.seen()
    }
    fn seen(self) -> Option<Self> {
        (self.fill.is_some() || self.line.is_some()).then_some(self)
    }
    pub fn to_pptx(self) -> String {
        let paint = |c: u32| format!("<a:solidFill>{}</a:solidFill>", ooxml::theme::picked::dml("a:", c, ""));
        let none = || "<a:noFill/>".to_string();
        let (width, line) = self.line.map_or((0, none()), |(c, w)| (w, paint(c)));
        format!("<a:objectDefaults><a:spDef><a:spPr>{}<a:ln w=\"{width}\">{line}</a:ln></a:spPr><a:bodyPr/><a:lstStyle/></a:spDef></a:objectDefaults>", self.fill.map_or_else(none, paint))
    }
}
/// The attributes of `standard`.
pub fn to_odf(n: Option<NewShapes>) -> String {
    let n = n.unwrap_or(USUAL);
    let fill = n.fill.map_or(" draw:fill=\"none\"".into(), |c| format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c)));
    let line = n.line.map_or(" draw:stroke=\"none\"".into(), |(c, w)| format!(" draw:stroke=\"solid\" svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"", hex(c), cm(w)));
    line + &fill
}
/// A style that has `standard` behind says all it does not take from there.
pub fn complete(mut body: String) -> String {
    const PROPERTIES: &str = "<style:graphic-properties";
    let Some(start) = body.starts_with(" style:parent-style-name=\"standard\"").then(|| body.find('>')).flatten().map(|k| k + 1) else { return body };
    if !body[start..].starts_with(PROPERTIES) {
        body.insert_str(start, "<style:graphic-properties/>");
    }
    let at = start + PROPERTIES.len();
    let said = &body[at..at + body[at..].find('>').unwrap_or(0)];
    let [fill, stroke] = PARTS.map(|k| said.contains(k));
    let thin = stroke && !said.contains(" draw:stroke=\"none\"") && !said.contains(" svg:stroke-width=");
    let more = [(fill, " draw:fill=\"none\""), (stroke, " draw:stroke=\"none\""), (!thin, " svg:stroke-width=\"0cm\"")];
    more.iter().filter(|m| !m.0).for_each(|m| body.insert_str(at, m.1));
    body
}
