//! WordArt (Fontwork) of the shapes of a sheet: how the text is bent and how its letters are painted.
use crate::theme::{Color, Theme};
use crate::tree::escape;
use crate::xml::Node;
use std::fmt::Write;

const EMU: f64 = 9525.;

/// Text bent along a path, with the paint of its letters.
#[derive(Clone, Debug, PartialEq)]
pub struct Warp {
    /// `textArchUp`, `textWave1`…, and its adjust values.
    pub preset: String,
    pub adjust: Vec<(String, f64)>,
    /// Colour at the top and at the bottom of the letters.
    pub fill: Option<(Color, Color)>,
    /// Colour of the outline and its width, in pixels.
    pub outline: Option<(Color, f32)>,
    pub shadow: Option<Shadow>,
    /// The font, if it is not the one of the theme.
    pub font: Option<String>,
}
/// Colour, opacity and how far it falls, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Color,
    pub alpha: f32,
    pub offset: (f32, f32),
}
impl Warp {
    pub fn new(preset: &str) -> Warp {
        Warp { preset: preset.into(), adjust: vec![], fill: Some((0, 0)), outline: None, shadow: None, font: None }
    }
    /// Of a `bodyPr` and the `rPr` of its first letters. `color`: the one of the text without a fill.
    pub fn read(body: &Node, run: Option<&Node>, color: Color, theme: &Theme) -> Option<Warp> {
        let w = body.child("prstTxWarp")?;
        let preset = w.attr("prst").filter(|p| *p != "textNoShape")?;
        let adjust = w.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).take(8);
        let ln = run.and_then(|r| r.child("ln")).filter(|l| l.child("noFill").is_none());
        let num = |n: &Node, k: &str| n.num::<f64>(k).filter(|v| v.is_finite());
        let shadow = run.and_then(|r| r.path(&["effectLst", "outerShdw"])).and_then(|s| {
            let (far, way) = (num(s, "dist").unwrap_or(0.) / EMU, (num(s, "dir").unwrap_or(0.) / 60_000.).to_radians());
            let alpha = s.children.iter().find_map(|c| c.child("alpha")).and_then(|a| num(a, "val")).map_or(1., |a| (a / 100_000.).clamp(0., 1.) as f32);
            let far = far.clamp(0., 200.);
            // The colour as it is, without the white that would be seen through it.
            let mut solid = s.clone();
            solid.children.iter_mut().for_each(|c| c.children.retain(|x| !x.is("alpha")));
            Some(Shadow { color: theme.color_dml(&solid)?, alpha, offset: ((far * way.cos()) as f32, (far * way.sin()) as f32) })
        });
        Some(Warp {
            preset: preset.into(),
            adjust: adjust.filter_map(|d| Some((d.attr("name")?.to_string(), d.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?))).collect(),
            fill: if run.is_some_and(|r| r.child("noFill").is_some()) { None } else { Some(run.and_then(|r| gradient(r, theme)).unwrap_or((color, color))) },
            outline: ln.and_then(|l| Some((theme.color_dml(l.child("solidFill")?)?, (num(l, "w").unwrap_or(9525.) / EMU).clamp(0.25, 100.) as f32))),
            shadow,
            font: run.and_then(|r| r.child("latin")).and_then(|l| l.attr("typeface")).filter(|t| !t.starts_with('+') && !t.is_empty()).map(|t| t.chars().take(100).collect()),
        })
    }
    /// The paint, in the order of a `rPr`.
    pub fn paint(&self) -> String {
        let rgb = |c: Color| format!("<a:srgbClr val=\"{:06X}\"/>", c & 0xFFFFFF);
        let mut o = String::new();
        if let Some((c, w)) = self.outline {
            let _ = write!(o, "<a:ln w=\"{}\"><a:solidFill>{}</a:solidFill></a:ln>", (w as f64 * EMU) as i64, rgb(c));
        }
        let _ = match self.fill {
            None => write!(o, "<a:noFill/>"),
            Some((a, b)) if a == b => write!(o, "<a:solidFill>{}</a:solidFill>", rgb(a)),
            Some((a, b)) => write!(o, "<a:gradFill rotWithShape=\"1\"><a:gsLst><a:gs pos=\"0\">{}</a:gs><a:gs pos=\"100000\">{}</a:gs></a:gsLst><a:lin ang=\"5400000\" scaled=\"0\"/></a:gradFill>", rgb(a), rgb(b)),
        };
        if let Some(s) = self.shadow {
            let (x, y) = (s.offset.0 as f64, s.offset.1 as f64);
            let way = (y.atan2(x).to_degrees().rem_euclid(360.) * 60_000.).round() as i64;
            let _ = write!(o, "<a:effectLst><a:outerShdw dist=\"{}\" dir=\"{way}\" algn=\"tl\" rotWithShape=\"0\"><a:srgbClr val=\"{:06X}\"><a:alpha val=\"{}\"/></a:srgbClr></a:outerShdw></a:effectLst>", (x.hypot(y) * EMU).round() as i64, s.color & 0xFFFFFF, (s.alpha * 100_000.).round() as i64);
        }
        o
    }
    pub fn xml(&self) -> String {
        let v: String = self.adjust.iter().map(|(n, x)| format!("<a:gd name=\"{}\" fmla=\"val {}\"/>", escape(n), x.round() as i64)).collect();
        format!("<a:prstTxWarp prst=\"{}\"><a:avLst>{v}</a:avLst></a:prstTxWarp>", escape(&self.preset))
    }
}
/// The colours of a gradient at its top and at its bottom.
fn gradient(run: &Node, theme: &Theme) -> Option<(Color, Color)> {
    let g = run.child("gradFill")?;
    let stops: Vec<Color> = g.child("gsLst")?.all_items("gs").take(100).filter_map(|s| theme.color_dml(s)).collect();
    let (a, b) = (*stops.first()?, *stops.last()?);
    let up = g.child("lin").and_then(|l| l.num::<i64>("ang")).is_some_and(|x| x.rem_euclid(21_600_000) > 10_800_000);
    Some(if up { (b, a) } else { (a, b) })
}
