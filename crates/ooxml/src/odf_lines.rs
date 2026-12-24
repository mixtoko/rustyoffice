//! What ODF says of the lines of a paragraph and DrawingML cannot: their least height, or what is added
//! to theirs. It goes in an extension of the paragraph next to the closest `a:lnSpc`, whose value it also
//! has: another program may change that and keep what it does not know, and then it is no longer so.
use crate::xml::Node;

/// In points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OdfLines {
    Least(f32),
    Added(f32),
}
/// How tall the line of some letters is, more or less.
pub fn tall(size: f32, font: Option<&str>) -> f32 {
    size * if matches!(font, Some("Carlito" | "Calibri")) { 1.22 } else { 1.15 }
}
/// The value of an `a:lnSpc`, as it goes in the extension.
pub fn stamp(kind: &str, val: &str) -> String {
    format!("{kind} {val}")
}
impl OdfLines {
    /// The closest thing to it, for a line as tall as `line`: the element and its value.
    pub fn closest(self, line: f32) -> (&'static str, i64) {
        match self {
            OdfLines::Least(v) if v > line => ("spcPts", (v * 100.).round().clamp(0., 158_400.) as i64),
            OdfLines::Least(_) => ("spcPct", 100_000),
            OdfLines::Added(v) => ("spcPct", ((1. + (v / line.max(0.1)).clamp(0., 12.)) * 100_000.).round() as i64),
        }
    }
    /// From the attributes of the extension, if the spacing is still the one it was written with.
    pub fn of(attr: impl Fn(&str) -> Option<String>, now: Option<&str>) -> Option<OdfLines> {
        now.filter(|n| attr("with").as_deref() == Some(*n))?;
        let points = |k: &str| attr(k)?.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v / 100.).clamp(0., 1584.));
        points("least").map(OdfLines::Least).or_else(|| points("added").map(OdfLines::Added))
    }
    /// From an `a:pPr` or the properties of a level.
    pub fn read(ppr: &Node) -> Option<OdfLines> {
        let o = ppr.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some("urn:rustyoffice:odf"))?.child("odf")?;
        let l = ppr.child("lnSpc")?;
        let now = ["spcPct", "spcPts"].iter().find_map(|k| Some(stamp(k, l.child(k)?.attr("val")?)));
        OdfLines::of(|k| o.attr(k).map(String::from), now.as_deref())
    }
}
