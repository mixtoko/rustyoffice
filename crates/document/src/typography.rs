//! Drop caps, hyphenation, line numbering and unequal columns as Word stores them.
use crate::styles::twips;
use crate::{Block, Document, Paragraph, Place, RelativeTo, Run, Wrap};
use ooxml::xml::Node;

/// A drop cap. As in Word, it is a paragraph of its own (a frame with `w:dropCap`) that holds
/// the big letters, and the paragraph after it flows around them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropCap {
    /// Lines of the next paragraph it spans (Word allows 1 to 10).
    pub lines: u8,
    /// Gap between the letter and the text, in points.
    pub distance: f32,
    /// In the margin, to the left of the text, instead of inside it.
    pub margin: bool,
}

/// `w:framePr` of a drop cap; any other frame is not one.
pub fn drop_cap(frame: &Node) -> Option<DropCap> {
    let margin = match frame.attr("dropCap") {
        Some("drop") => false,
        Some("margin") => true,
        _ => return None,
    };
    let lines = frame.num::<u8>("lines").unwrap_or(3).clamp(1, 10);
    let distance = twips(frame, "hSpace").unwrap_or(0.).clamp(0., 200.);
    Some(DropCap { lines, distance, margin })
}

/// The document with the letters of its drop caps back at the start of their paragraph, for the
/// formats that have no such thing: in DOCX they are a paragraph of their own.
pub(crate) fn without_drop_caps(d: &Document) -> Option<Document> {
    let is_cap = |b: &Block| matches!(b, Block::Paragraph(p) if p.prop.drop_cap.is_some());
    if !d.sections.iter().any(|s| s.blocks.iter().any(is_cap)) {
        return None;
    }
    let mut d = d.clone();
    for s in &mut d.sections {
        let mut cap: Option<Paragraph> = None;
        let mut v = Vec::with_capacity(s.blocks.len());
        for b in std::mem::take(&mut s.blocks) {
            match (cap.take(), b) {
                (last, Block::Paragraph(p)) if p.prop.drop_cap.is_some() => {
                    v.extend(last.map(Block::Paragraph));
                    cap = Some(p);
                }
                (Some(c), Block::Paragraph(mut p)) => {
                    let prop = p.chunks.first().map_or_else(|| p.end.clone(), |c| c.prop.clone());
                    p.chunks.splice(0..0, c.chunks.into_iter().map(|c| Run { prop: prop.clone(), ..c }));
                    v.push(Block::Paragraph(p));
                }
                (last, b) => {
                    v.extend(last.map(Block::Paragraph));
                    v.push(b);
                }
            }
        }
        v.extend(cap.map(Block::Paragraph));
        s.blocks = v;
    }
    Some(d)
}

/// A frame of Word (`w:framePr`): where it goes, against what, and how big it is, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub h: (RelativeTo, Place),
    pub v: (RelativeTo, Place),
    /// None is as wide as its text.
    pub width: Option<f32>,
    /// At least, or exactly.
    pub height: f32,
    pub exact: bool,
    /// At its sides, and above and below.
    pub distance: [f32; 2],
    pub fitting: Wrap,
}
impl Frame {
    /// Its height on the page is that of the text it is in.
    pub fn with_text(&self) -> bool {
        self.v.0 == RelativeTo::Text
    }
}
/// The place of a table with text around it (`w:tblpPr`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableFloat {
    pub h: (RelativeTo, Place),
    pub v: (RelativeTo, Place),
    /// Top, right, bottom, left.
    pub distance: [f32; 4],
    /// It may be over another one.
    pub overlap: bool,
}
impl TableFloat {
    /// How a web page has it, which only knows of two sides: not in the middle. `wide`: the table.
    pub(crate) fn side(&self, wide: f32) -> Option<crate::html::HtmlFloat> {
        // The middle of the paper or of its text, in what most of them measure.
        let middle = if self.h.0 == RelativeTo::Page { 297. } else { 225. };
        let right = match self.h.1 {
            Place::Aligned(k) if k == 0.5 => return None,
            Place::Aligned(k) => k > 0.5,
            Place::Offset(x) => x + wide / 2. > middle,
        };
        Some(crate::html::HtmlFloat { right, distance: self.distance, width: (wide > 0.).then_some((wide, false)) })
    }
    pub(crate) fn css(&self, wide: f32) -> String {
        self.side(wide).map_or("margin-left:auto;margin-right:auto".into(), |f| f.css())
    }
}
/// What a `w:tblPr` says of it. `shift`: what the table goes further left, for the margin of its cells.
pub fn table_float(p: &Node, shift: f32) -> Option<TableFloat> {
    let x = p.child("tblpPr")?;
    let size = |k: &str| twips(x, k).filter(|v| v.is_finite()).map_or(0., |v| v.clamp(-4000., 4000.));
    let (h, v) = place(x, ["horzAnchor", "vertAnchor", "tblpXSpec", "tblpYSpec"], (size("tblpX") - shift, size("tblpY")));
    Some(TableFloat {
        h,
        v,
        distance: ["topFromText", "rightFromText", "bottomFromText", "leftFromText"].map(|k| size(k).clamp(0., 200.)),
        overlap: p.child("tblOverlap").and_then(|o| o.attr("val")) != Some("never"),
    })
}
/// Where a frame or a table goes: the names of what it is against and of what it is aligned with,
/// across and down, and the distances if it is not aligned.
#[allow(clippy::type_complexity)]
fn place(x: &Node, [across, down, left, top]: [&str; 4], (dx, dy): (f32, f32)) -> ((RelativeTo, Place), (RelativeTo, Place)) {
    // Without saying it, the column and the margin.
    let against = |k: &str, or: RelativeTo| match x.attr(k) {
        Some("page") => RelativeTo::Page,
        Some("margin") => RelativeTo::Margin,
        Some("text") => RelativeTo::Text,
        _ => or,
    };
    let aligned = |k: &str| match x.attr(k)? {
        "left" | "inside" | "top" => Some(Place::Aligned(0.)),
        "center" => Some(Place::Aligned(0.5)),
        "right" | "outside" | "bottom" => Some(Place::Aligned(1.)),
        _ => None,
    };
    let inline = x.attr(top) == Some("inline");
    let h = (against(across, RelativeTo::Text), aligned(left).unwrap_or(Place::Offset(dx)));
    let v = (if inline { RelativeTo::Text } else { against(down, RelativeTo::Margin) }, aligned(top).unwrap_or(Place::Offset(if inline { 0. } else { dy })));
    // A paragraph has no height to be aligned in.
    (h, if v.0 == RelativeTo::Text && matches!(v.1, Place::Aligned(_)) { (v.0, Place::Offset(0.)) } else { v })
}
/// A `w:framePr` that is not a drop cap.
pub fn frame(x: &Node) -> Option<Frame> {
    if !matches!(x.attr("dropCap"), None | Some("none")) {
        return None;
    }
    let size = |k: &str| twips(x, k).filter(|v| v.is_finite()).map(|v| v.clamp(-4000., 4000.));
    let (h, v) = place(x, ["hAnchor", "vAnchor", "xAlign", "yAlign"], (size("x").unwrap_or(0.), size("y").unwrap_or(0.)));
    Some(Frame {
        h,
        v,
        width: size("w").filter(|w| *w > 0.),
        height: size("h").unwrap_or(0.).max(0.),
        exact: x.attr("hRule") == Some("exact") && size("h").is_some_and(|h| h > 0.),
        distance: [size("hSpace").unwrap_or(0.).clamp(0., 200.), size("vSpace").unwrap_or(0.).clamp(0., 200.)],
        fitting: if matches!(x.attr("wrap"), Some("none" | "notBeside")) { Wrap::TopAndBottom } else { Wrap::Square },
    })
}

/// How words are hyphenated (`w:settings`, ODF paragraph and text properties).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HyphenOptions {
    /// Room left at the end of a line below which a word is not split (`w:hyphenationZone`),
    /// in points.
    pub zone: f32,
    /// Most lines in a row that end with a hyphen; 0 is no limit (`w:consecutiveHyphenLimit`).
    pub limit: u8,
    /// Words in capitals are not split (`w:doNotHyphenateCaps`).
    pub no_caps: bool,
}
impl Default for HyphenOptions {
    fn default() -> HyphenOptions {
        // Word's defaults: a quarter of an inch.
        HyphenOptions { zone: 18., limit: 0, no_caps: false }
    }
}
/// The hyphenation options of `w:settings`.
pub fn hyphen_options(settings: &Node) -> HyphenOptions {
    let d = HyphenOptions::default();
    HyphenOptions {
        zone: settings.child("hyphenationZone").and_then(|z| twips(z, "val")).map_or(d.zone, |z| z.clamp(0., 200.)),
        limit: settings.child("consecutiveHyphenLimit").and_then(|z| z.num::<u32>("val")).map_or(0, |n| n.min(99) as u8),
        no_caps: settings.child("doNotHyphenateCaps").is_some_and(|x| x.active()),
    }
}

/// When the count of line numbers starts again.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum LineRestart {
    #[default]
    Page,
    Section,
    Continuous,
}

/// Line numbers in the margin of a section (`w:lnNumType`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineNumbers {
    /// Only every this many lines show their number.
    pub count_by: u32,
    pub start: u32,
    /// From the text to the right edge of the number, in points; 0 is automatic.
    pub distance: f32,
    pub restart: LineRestart,
}
impl Default for LineNumbers {
    fn default() -> LineNumbers {
        LineNumbers { count_by: 1, start: 1, distance: 0., restart: LineRestart::Page }
    }
}

/// The height of the grid of `w:docGrid`, if lines follow it: Word writes its height always.
pub fn grid(n: &Node) -> f32 {
    let on = matches!(n.attr("type"), Some("lines" | "linesAndChars" | "snapToChars"));
    let v = n.num::<f32>("linePitch").unwrap_or(0.) / 20.;
    if on && (1. ..=1584.).contains(&v) { v } else { 0. }
}

/// `w:lnNumType`. Without `countBy`, Word shows no numbers.
pub fn line_numbers(n: &Node) -> Option<LineNumbers> {
    let count_by = n.num::<u32>("countBy").filter(|c| *c > 0)?.min(100);
    let start = n.num::<u32>("start").unwrap_or(0).saturating_add(1).min(100_000);
    let distance = twips(n, "distance").unwrap_or(0.).clamp(0., 200.);
    let restart = match n.attr("restart") {
        Some("continuous") => LineRestart::Continuous,
        Some("newSection") => LineRestart::Section,
        _ => LineRestart::Page,
    };
    Some(LineNumbers { count_by, start, distance, restart })
}

/// Widths of unequal columns (`w:col` children of `w:cols` with `equalWidth="0"`): width and
/// space after each one, in points.
pub fn column_widths(cols: &Node) -> Vec<(f32, f32)> {
    if !matches!(cols.attr("equalWidth"), Some("0" | "false" | "off")) {
        return vec![];
    }
    let v: Vec<(f32, f32)> = cols.all_items("col").take(12).map(|c| (twips(c, "w").unwrap_or(0.).clamp(0., 3000.), twips(c, "space").unwrap_or(0.).clamp(0., 3000.))).collect();
    if v.len() < 2 || v.iter().any(|c| c.0 < 1.) {
        return vec![];
    }
    v
}

/// Left edge and width of column `i` of `n`, from the left margin, for a text width `w`.
/// Unequal widths are scaled if they do not add up to the page.
pub fn column_box(widths: &[(f32, f32)], n: usize, gap: f32, w: f32, i: usize) -> (f32, f32) {
    if widths.len() == n && n > 1 {
        let total: f32 = widths.iter().enumerate().map(|(k, c)| c.0 + if k + 1 < n { c.1 } else { 0. }).sum();
        let k = if total > 0. { w / total } else { 1. };
        let x: f32 = widths[..i.min(n)].iter().map(|c| c.0 + c.1).sum();
        return (x * k, (widths[i.min(n - 1)].0 * k).max(10.));
    }
    let cw = ((w - gap * (n.max(1) - 1) as f32) / n.max(1) as f32).max(10.);
    (i as f32 * (cw + gap), cw)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(x: &str) -> Node {
        Node::read(format!("<w:x xmlns:w=\"w\">{x}</w:x>").as_bytes()).unwrap().children.remove(0)
    }
    #[test]
    fn reads_word_attributes() {
        let d = drop_cap(&node(r#"<w:framePr w:dropCap="drop" w:lines="2" w:hSpace="144" w:wrap="around"/>"#)).unwrap();
        assert_eq!(d, DropCap { lines: 2, distance: 7.2, margin: false });
        assert!(drop_cap(&node(r#"<w:framePr w:w="2000" w:wrap="around"/>"#)).is_none());
        assert!(frame(&node(r#"<w:framePr w:dropCap="drop" w:lines="2"/>"#)).is_none());
        let f = frame(&node(r#"<w:framePr w:w="7920" w:h="1980" w:hRule="exact" w:hSpace="180" w:wrap="auto" w:hAnchor="page" w:xAlign="center" w:yAlign="bottom"/>"#)).unwrap();
        assert_eq!((f.h, f.v, f.width, f.exact), ((RelativeTo::Page, Place::Aligned(0.5)), (RelativeTo::Margin, Place::Aligned(1.)), Some(396.), true));
        let f = frame(&node(r#"<w:framePr w:w="-5" w:h="NaN" w:hRule="exact" w:x="99999999999" w:y="inf" w:vAnchor="text" w:hSpace="-9"/>"#)).unwrap();
        assert_eq!((f.h.1, f.v.1, f.width, f.height, f.exact, f.distance[0]), (Place::Offset(3000.), Place::Offset(0.), None, 0., false, 0.));
        let l = line_numbers(&node(r#"<w:lnNumType w:countBy="5" w:restart="continuous" w:distance="360"/>"#)).unwrap();
        assert_eq!(l, LineNumbers { count_by: 5, start: 1, distance: 18., restart: LineRestart::Continuous });
        assert!(line_numbers(&node(r#"<w:lnNumType w:restart="continuous"/>"#)).is_none());
        let c = column_widths(&node(r#"<w:cols w:num="2" w:equalWidth="0"><w:col w:w="2000" w:space="400"/><w:col w:w="6000"/></w:cols>"#));
        assert_eq!(c, [(100., 20.), (300., 0.)]);
        assert_eq!(column_box(&c, 2, 36., 420., 1), (120., 300.));
        assert_eq!(column_box(&[], 2, 20., 420., 1), (220., 200.));
    }
}
