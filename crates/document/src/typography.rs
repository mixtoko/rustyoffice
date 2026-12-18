//! Drop caps, hyphenation, line numbering and unequal columns as Word stores them.
use crate::styles::twips;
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
        let l = line_numbers(&node(r#"<w:lnNumType w:countBy="5" w:restart="continuous" w:distance="360"/>"#)).unwrap();
        assert_eq!(l, LineNumbers { count_by: 5, start: 1, distance: 18., restart: LineRestart::Continuous });
        assert!(line_numbers(&node(r#"<w:lnNumType w:restart="continuous"/>"#)).is_none());
        let c = column_widths(&node(r#"<w:cols w:num="2" w:equalWidth="0"><w:col w:w="2000" w:space="400"/><w:col w:w="6000"/></w:cols>"#));
        assert_eq!(c, [(100., 20.), (300., 0.)]);
        assert_eq!(column_box(&c, 2, 36., 420., 1), (120., 300.));
        assert_eq!(column_box(&[], 2, 20., 420., 1), (220., 200.));
    }
}
