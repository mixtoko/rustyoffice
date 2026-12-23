//! Tables with text around them. Word says the place in the table (`w:tblpPr`); ODF, as LibreOffice
//! does it, in a frame that holds only the table. What Word said goes with it, in `ro:float`.
use super::dom::E;
use super::model::*;
use super::dom::xml_escape;
use std::fmt::Write;

pub const IN_PLACE: &str = "Las tablas con texto alrededor se guardan en su sitio del texto, sin él alrededor.";
const NAMES: [&str; 10] = ["leftFromText", "rightFromText", "topFromText", "bottomFromText", "vertAnchor", "horzAnchor", "tblpXSpec", "tblpX", "tblpYSpec", "tblpY"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Float {
    said: [Option<String>; 10],
    /// What the table goes further left, for the margin of its cells.
    shift: f32,
}
impl Float {
    pub fn from_word(p: &E, shift: f32) -> Float {
        Float { said: NAMES.map(|n| p.attr(&format!("w:{n}")).filter(|v| fits(v)).map(String::from)), shift }
    }
    pub fn word(&self) -> String {
        let mut o = String::from("<w:tblpPr");
        for (n, v) in NAMES.iter().zip(&self.said) {
            if let Some(v) = v {
                let _ = write!(o, " w:{n}=\"{}\"", xml_escape(v));
            }
        }
        o + "/>"
    }
    /// The attribute for the table, with its share of the text, which in a frame cannot be said.
    pub fn odf(&self, percent: Option<f32>) -> String {
        let mut v: Vec<String> = NAMES.iter().zip(&self.said).filter_map(|(n, v)| Some(format!("{n}:{}", v.as_ref()?))).collect();
        v.extend(percent.map(|p| format!("percent:{p}")));
        format!(" ro:float=\"{}\"", xml_escape(&v.join(" ")))
    }
    pub fn from_odf(t: &str) -> Option<(Float, Option<f32>)> {
        let mut f = Float::default();
        let mut percent = None;
        for (n, v) in t.split(' ').take(20).filter_map(|x| x.split_once(':')) {
            if let Some(k) = NAMES.iter().position(|m| *m == n) {
                f.said[k] = Some(v.to_string()).filter(|v| fits(v));
            } else if n == "percent" {
                percent = v.parse::<f32>().ok().filter(|v| *v > 0. && *v <= 100.);
            }
        }
        Some((f, percent))
    }
    pub fn anchor(&self) -> Anchor {
        let said = |n: &str| NAMES.iter().position(|m| *m == n).and_then(|k| self.said[k].as_deref());
        let twips = |n: &str| said(n).and_then(|v| v.parse::<f32>().ok()).map_or(0., |v| (v / 20.).clamp(-5000., 5000.));
        Anchor {
            x: twips("tblpX") - self.shift,
            y: twips("tblpY"),
            rel_h: match said("horzAnchor") {
                Some("text") => RelH::Column,
                Some("margin") => RelH::Margin,
                _ => RelH::Page,
            },
            rel_v: match said("vertAnchor") {
                Some("text") => RelV::Paragraph,
                Some("margin") => RelV::Margin,
                _ => RelV::Page,
            },
            h_align: match said("tblpXSpec") {
                Some("left" | "inside") => Some(HAlign::Left),
                Some("center") => Some(HAlign::Center),
                Some("right" | "outside") => Some(HAlign::Right),
                _ => None,
            },
            v_align: match said("tblpYSpec") {
                Some("top" | "inside") => Some(VAlign::Top),
                Some("center") => Some(VAlign::Center),
                Some("bottom" | "outside") => Some(VAlign::Bottom),
                _ => None,
            },
            fitting: Wrap::Square,
            side: WrapSide::Both,
            margin: ["topFromText", "bottomFromText", "leftFromText", "rightFromText"].map(|n| twips(n).max(0.)),
            depth: None,
        }
    }
}
fn fits(v: &str) -> bool {
    v.len() <= 12 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Whether the table at `k` has a paragraph after it to hang from.
pub fn hangs(v: &[Block], k: usize) -> bool {
    let floats = |b: &Block| matches!(b, Block::T(t) if t.float.is_some());
    floats(&v[k]) && matches!(v[k + 1..].iter().take(100).find(|b| !floats(b)), Some(Block::P(_)))
}
/// Whether some table stays in its place of the text because it has nothing to hang from.
pub fn stranded(v: &[Block]) -> bool {
    v.iter().enumerate().any(|(k, b)| match b {
        Block::T(t) => t.float.is_some() && !hangs(v, k) || t.rows.iter().flat_map(|r| &r.cells).any(|c| stranded(&c.blocks)),
        _ => false,
    })
}
/// The table of a frame that only holds one with text around it. Others stay as text boxes, which
/// are seen in their place.
pub fn inside(frame: &E) -> Option<&E> {
    let mut v = frame.child("draw:text-box")?.elems();
    v.next().filter(|t| t.is("table:table") && t.attr("ro:float").is_some() && v.next().is_none())
}
