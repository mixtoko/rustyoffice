//! Fixed guides of the page. ODF keeps them as a setting of the view (`SnapLinesDrawing`:
//! `V1000H2500`, in hundredths of a millimetre) and PowerPoint in an extension of
//! `p:presentation`, in eighths of a point.
use super::dom::El;
use super::model::{Emu, Guide};
use ooxml::drawing_scale::{Scale, Unit};
use ooxml::xml::Node;

const URI: &str = "{EFAFB233-063F-42B5-8137-9DF3F51BA10A}";
const NS: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
const MAX: usize = 100;

/// One colour of what helps to draw or to present, as PowerPoint says it: exact, or of the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Exact(u32),
    Theme(&'static str),
}
const OF_THEME: [&str; 16] = ["bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink", "dk1", "lt1", "dk2", "lt2"];
impl Ink {
    /// Of what has a colour inside.
    pub fn read(n: &Node) -> Option<Ink> {
        n.child("srgbClr").or(n.child("schemeClr"))?.attr("val").and_then(Ink::parse)
    }
    fn parse(s: &str) -> Option<Ink> {
        match OF_THEME.iter().find(|t| **t == s) {
            Some(t) => Some(Ink::Theme(t)),
            None => (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten().map(Ink::Exact),
        }
    }
    pub fn xml(self) -> String {
        match self {
            Ink::Exact(c) => format!("<a:srgbClr val=\"{c:06X}\"/>"),
            Ink::Theme(t) => format!("<a:schemeClr val=\"{t}\"/>"),
        }
    }
    fn word(self) -> String {
        match self {
            Ink::Exact(c) => format!("{c:06X}"),
            Ink::Theme(t) => t.into(),
        }
    }
    /// An attribute of an ODP.
    pub fn attr(self, name: &str) -> String {
        format!(" {name}=\"{}\"", self.word())
    }
    pub fn of_attr(s: Option<&str>) -> Option<Ink> {
        Ink::parse(s?)
    }
}
/// The colours of the guides, in their order, for an ODP.
pub fn colors_attr(v: &[Guide]) -> String {
    if v.iter().all(|g| g.color.is_none()) {
        return String::new();
    }
    let all: Vec<String> = v.iter().take(MAX).map(|g| g.color.map_or("-".into(), Ink::word)).collect();
    format!(" ro:guides=\"{}\"", all.join(" "))
}
/// Those, while there are as many guides as there were.
pub fn color(v: &mut [Guide], root: &El) {
    let Some(s) = root.child("office:body").and_then(|b| b.elems().find_map(|p| p.attr("ro:guides"))) else { return };
    if s.split(' ').take(MAX + 1).count() == v.len() {
        v.iter_mut().zip(s.split(' ')).for_each(|(g, s)| g.color = Ink::parse(s));
    }
}
/// An eighth of a point and a hundredth of a millimetre, in EMU.
const EIGHTH: f64 = 1587.5;
const HUNDREDTH: f64 = 360.;

/// `p:extLst` of `p:presentation` with the guides added to what it already has.
pub fn with_ext(ext: String, v: &[Guide]) -> String {
    if v.is_empty() {
        return ext;
    }
    let all: String = v
        .iter()
        .take(MAX)
        .enumerate()
        .map(|(k, g)| {
            let orient = if g.vertical { "" } else { " orient=\"horz\"" };
            let end = g.color.map_or("/>".into(), |c| format!("><p15:clr>{}</p15:clr></p15:guide>", c.xml()));
            format!("<p15:guide id=\"{}\"{orient} pos=\"{}\" userDrawn=\"1\"{end}", k + 1, (g.at as f64 / EIGHTH).round() as i64)
        })
        .collect();
    let own = format!("<p:ext uri=\"{URI}\"><p15:sldGuideLst xmlns:p15=\"{NS}\">{all}</p15:sldGuideLst></p:ext>");
    match ext.strip_suffix("</p:extLst>") {
        Some(e) => format!("{e}{own}</p:extLst>"),
        None => format!("<p:extLst>{own}</p:extLst>"),
    }
}
pub fn from_pptx(pres: &Node) -> Vec<Guide> {
    let Some(l) = pres.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(URI))).and_then(|e| e.child("sldGuideLst")) else { return vec![] };
    l.all_items("guide").take(MAX).filter_map(|g| Some(Guide { vertical: g.attr("orient") != Some("horz"), at: (g.num::<f64>("pos").filter(|v| v.is_finite())? * EIGHTH).clamp(-1e9, 1e9) as Emu, color: g.child("clr").and_then(Ink::read) })).collect()
}
/// `settings.xml`, if there is something to say.
pub fn settings(header: &str, v: &[Guide], scale: Scale, gaps_add_up: bool, tab: Option<Emu>) -> Option<String> {
    let scaled = scale.paper != scale.real;
    let measured = measure_unit(scale.unit).filter(|_| scale.unit != Unit::default());
    if v.is_empty() && !scaled && measured.is_none() && !gaps_add_up && tab.is_none() {
        return None;
    }
    let s: String = v.iter().take(MAX).map(|g| format!("{}{}", if g.vertical { 'V' } else { 'H' }, (g.at as f64 / HUNDREDTH).round() as i64)).collect();
    let view = if v.is_empty() { String::new() } else { format!("<config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item config:name=\"ViewId\" config:type=\"string\">view1</config:config-item><config:config-item config:name=\"SnapLinesDrawing\" config:type=\"string\">{s}</config:config-item><config:config-item config:name=\"SnapLineIsVisible\" config:type=\"boolean\">true</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set>") };
    let item = |name: &str, kind: &str, v: String| format!("<config:config-item config:name=\"{name}\" config:type=\"{kind}\">{v}</config:config-item>");
    let mut own = if scaled { item("ScaleNumerator", "int", scale.paper.to_string()) + &item("ScaleDenominator", "int", scale.real.to_string()) } else { String::new() };
    own += &measured.map_or(String::new(), |k| item("MeasureUnit", "short", k.to_string()));
    if gaps_add_up {
        own += &item("ParagraphSummation", "boolean", "true".into());
    }
    if let Some(t) = tab {
        own += &item("DefaultTabStop", "int", (t as f64 / HUNDREDTH).round().to_string());
    }
    let scale = if own.is_empty() { own } else { format!("<config:config-item-set config:name=\"ooo:configuration-settings\">{own}</config:config-item-set>") };
    Some(format!("{header}<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.3\"><office:settings>{view}{scale}</office:settings></office:document-settings>"))
}
/// From the settings of an ODF: those of its first view.
pub fn from_odf(root: &El) -> Vec<Guide> {
    setting(root, "SnapLinesDrawing").map_or(vec![], |s| parse(&s))
}
fn setting(root: &El, name: &str) -> Option<String> {
    fn find(e: &El, name: &str, depth: usize) -> Option<String> {
        if e.is("config:config-item") && e.attr("config:name") == Some(name) {
            return Some(e.text());
        }
        e.elems().filter(|_| depth < 12).find_map(|h| find(h, name, depth + 1))
    }
    root.child("office:settings").and_then(|s| find(s, name, 0))
}
/// The numbers LibreOffice gives to the units (`com.sun.star.util.MeasureUnit`).
const MEASURE_UNITS: [(Unit, u8); 6] = [(Unit::Mm, 2), (Unit::Cm, 3), (Unit::M, 10), (Unit::Km, 11), (Unit::Inch, 7), (Unit::Foot, 13)];
fn measure_unit(u: Unit) -> Option<u8> {
    MEASURE_UNITS.iter().find(|m| m.0 == u).map(|m| m.1)
}
/// The unit of a drawing whose dimension lines do not say one, from the settings of an ODF.
pub fn unit_of(root: &El) -> Option<Unit> {
    let k = setting(root, "MeasureUnit")?.trim().parse().ok()?;
    MEASURE_UNITS.iter().find(|m| m.1 == k).map(|m| m.0)
}
/// Whether the spaces of two paragraphs are added up, if the settings say so.
pub fn gaps_add_up(root: &El) -> Option<bool> {
    setting(root, "ParagraphSummation").map(|v| v.trim() == "true")
}
/// How far a tab goes when nothing says where it stops.
pub fn tab_of(root: &El) -> Option<Emu> {
    let n: Emu = setting(root, "DefaultTabStop")?.trim().parse().ok()?;
    n.checked_mul(HUNDREDTH as Emu).filter(|t| super::tabs::DISTANCES.contains(t))
}
/// The scale of the drawing, from the settings of an ODF.
pub fn scale_of(root: &El, unit: Unit) -> Option<Scale> {
    let n = |k: &str| setting(root, k)?.trim().parse().ok();
    Scale::new(n("ScaleNumerator")?, n("ScaleDenominator")?, unit)
}
fn parse(s: &str) -> Vec<Guide> {
    let mut v = vec![];
    let mut kind = ' ';
    let mut n = String::new();
    // A point (`P1,2`) is neither one nor the other: it is left out.
    for c in s.chars().take(10_000).chain(['.']) {
        if c.is_ascii_digit() || c == '-' || c == ',' {
            n.push(c);
            continue;
        }
        if let (true, Ok(at)) = (matches!(kind, 'V' | 'H') && v.len() < MAX, n.parse::<i32>()) {
            v.push(Guide { vertical: kind == 'V', at: (at as f64 * HUNDREDTH) as Emu, color: None });
        }
        n.clear();
        kind = c;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guides_of_both_formats() {
        let g = vec![Guide { vertical: true, at: 3_600_000, color: None }, Guide { vertical: false, at: 1_800_000, color: None }];
        let x = with_ext(String::new(), &g);
        let p = Node::read(format!("<p:presentation xmlns:p=\"p\">{}</p:presentation>", with_ext("<p:extLst><p:ext uri=\"a\"/></p:extLst>".into(), &g)).as_bytes()).unwrap();
        let near = |a: &[Guide], b: &[Guide]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.vertical == b.vertical && (a.at - b.at).abs() < 1000);
        assert!(x.starts_with("<p:extLst>") && near(&from_pptx(&p), &g), "{:?}", from_pptx(&p));
        let s = settings("", &g, Scale::default(), false, None).unwrap();
        assert!(s.contains(">V10000H5000<"));
        assert_eq!(from_odf(&super::super::dom::read(s.as_bytes()).unwrap()), g);
        // The unit of the dimension lines, for when there is none that says it.
        for unit in Unit::ALL.into_iter().filter(|u| *u != Unit::default()) {
            let s = settings("", &[], Scale { unit, ..Default::default() }, false, None).unwrap();
            assert_eq!(unit_of(&super::super::dom::read(s.as_bytes()).unwrap()), Some(unit));
        }
        assert!(settings("", &[], Scale::default(), false, None).is_none() && with_ext(String::new(), &[]).is_empty());
        assert_eq!(parse("P100,200V-50H7xH99999999999V"), [Guide { vertical: true, at: -18_000, color: None }, Guide { vertical: false, at: 2_520, color: None }]);
    }
}
