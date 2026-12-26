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
    /// It may not be over another one.
    pub never_over: bool,
}
impl Float {
    /// `shift` is what the table goes further left before Word 2013, for the margin of its cells: what
    /// is written is newer.
    pub fn from_word(p: &E, shift: f32) -> Float {
        let mut f = Float { said: NAMES.map(|n| p.attr(&format!("w:{n}")).filter(|v| fits(v)).map(String::from)), never_over: false };
        let aligned = matches!(f.said[6].as_deref(), Some("left" | "inside" | "center" | "right" | "outside"));
        if shift != 0. && !aligned {
            let x = f.said[7].as_deref().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
            f.said[7] = Some(((x - shift * 20.).round() as i32).to_string()).filter(|v| fits(v));
        }
        f
    }
    pub fn word(&self) -> String {
        let mut o = String::from("<w:tblpPr");
        for (n, v) in NAMES.iter().zip(&self.said) {
            if let Some(v) = v {
                let _ = write!(o, " w:{n}=\"{}\"", xml_escape(v));
            }
        }
        o + if self.never_over { "/><w:tblOverlap w:val=\"never\"/>" } else { "/>" }
    }
    /// The attribute for the table, with its share of the text, which in a frame cannot be said.
    pub fn odf(&self, percent: Option<f32>) -> String {
        let mut v: Vec<String> = NAMES.iter().zip(&self.said).filter_map(|(n, v)| Some(format!("{n}:{}", v.as_ref()?))).collect();
        v.extend(percent.map(|p| format!("percent:{p}")));
        v.extend(self.never_over.then(|| "overlap:never".to_string()));
        format!(" ro:float=\"{}\"", xml_escape(&v.join(" ")))
    }
    pub fn from_odf(t: &str) -> Option<(Float, Option<f32>)> {
        let mut f = Float::default();
        let mut percent = None;
        for (n, v) in t.split(' ').take(20).filter_map(|x| x.split_once(':')) {
            if let Some(k) = NAMES.iter().position(|m| *m == n) {
                f.said[k] = Some(v.to_string()).filter(|v| fits(v));
            } else if n == "overlap" {
                f.never_over = v == "never";
            } else if n == "percent" {
                percent = v.parse::<f32>().ok().filter(|v| *v > 0. && *v <= 100.);
            }
        }
        Some((f, percent))
    }
    /// What says it in Word, if it can, of a frame with only a table.
    pub fn from_anchor(a: &Anchor) -> Option<Float> {
        if a.fitting != Wrap::Square {
            return None;
        }
        let across = match a.rel_h {
            RelH::Page => "page",
            RelH::Margin => "margin",
            RelH::Column => "text",
            RelH::Character => return None,
        };
        let down = match a.rel_v {
            RelV::Page => "page",
            RelV::Margin => "margin",
            RelV::Paragraph => "text",
            RelV::Line => return None,
        };
        let twips = |v: f32| Some(((v * 20.).round() as i32).to_string());
        let [top, bottom, left, right] = a.margin.map(|v| twips(v.max(0.)).filter(|v| v != "0"));
        let x = a.h_align.map(|h| match h {
            HAlign::Left => "left",
            HAlign::Center => "center",
            HAlign::Right => "right",
        });
        let y = a.v_align.filter(|_| down != "text").map(|v| match v {
            VAlign::Top => "top",
            VAlign::Center => "center",
            VAlign::Bottom => "bottom",
        });
        // Word takes a place of 0 for one that is not said.
        let at = |v: f32| twips(v).map(|v| if v == "0" { "1".into() } else { v });
        let said = [left, right, top, bottom, Some(down.into()), Some(across.into()), x.map(String::from), at(a.x).filter(|_| x.is_none()), y.map(String::from), at(a.y).filter(|_| y.is_none())];
        Some(Float { said, never_over: false })
    }
    /// The words of each row of an RTF, where the place is that of the letters of the first cell:
    /// `margin`, how far from the edge.
    pub fn rtf(&self, margin: f32) -> String {
        let mut o = String::new();
        let said = |k: usize| self.said[k].as_deref();
        for (k, w) in ["Left", "Right", "Top", "Bottom"].iter().enumerate() {
            if let Some(v) = said(k).and_then(|v| v.parse::<i32>().ok()) {
                let _ = write!(o, "\\tdfrmtxt{w}{v}");
            }
        }
        o.push_str(match said(4) {
            Some("text") => "\\tpvpara",
            Some("page") => "\\tpvpg",
            _ => "\\tpvmrg",
        });
        o.push_str(match said(5) {
            Some("margin") => "\\tphmrg",
            Some("page") => "\\tphpg",
            _ => "\\tphcol",
        });
        for (k, axis, sides) in [(6, 'x', &[("left", "l"), ("center", "c"), ("right", "r"), ("inside", "i"), ("outside", "o")][..]), (8, 'y', &[("top", "t"), ("center", "c"), ("bottom", "b"), ("inside", "in"), ("outside", "out"), ("inline", "il")])] {
            if let Some(s) = sides.iter().find(|s| Some(s.0) == said(k)) {
                let _ = write!(o, "\\tpos{axis}{}", s.1);
            } else {
                let v = said(k + 1).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).saturating_add(if axis == 'x' { (margin * 20.).round() as i32 } else { 0 });
                if v < 0 {
                    // For Word; some only read the other one.
                    let _ = write!(o, "\\tpos{axis}{v}\\tposneg{axis}{v}");
                } else {
                    let _ = write!(o, "\\tpos{axis}{v}");
                }
            }
        }
        if self.never_over {
            o.push_str("\\tabsnoovrlp1");
        }
        o
    }
    pub fn anchor(&self) -> Anchor {
        let said = |n: &str| NAMES.iter().position(|m| *m == n).and_then(|k| self.said[k].as_deref());
        let twips = |n: &str| said(n).and_then(|v| v.parse::<f32>().ok()).map_or(0., |v| (v / 20.).clamp(-5000., 5000.));
        Anchor {
            x: twips("tblpX"),
            y: twips("tblpY"),
            rel_h: match said("horzAnchor") {
                Some("page") => RelH::Page,
                Some("margin") => RelH::Margin,
                // The one Word does not say.
                _ => RelH::Column,
            },
            rel_v: match said("vertAnchor") {
                Some("text") => RelV::Paragraph,
                Some("page") => RelV::Page,
                _ => RelV::Margin,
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
            depth: None, contour: None,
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
/// The table of a frame that only holds one with text around it: ours, or one that LibreOffice cuts
/// at the end of a page. Others stay as text boxes, which are seen in their place.
pub fn inside(frame: &E) -> Option<&E> {
    let mut v = frame.child("draw:text-box")?.elems();
    let cut = frame.attr("loext:may-break-between-pages") == Some("true");
    v.next().filter(|t| t.is("table:table") && (cut || t.attr("ro:float").is_some()) && v.next().is_none())
}
