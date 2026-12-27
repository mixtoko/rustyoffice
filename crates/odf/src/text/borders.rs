//! The lines of Word that are neither one, two, points nor dashes: what ODF and RTF call each one.
use super::model::{pt, Border};
use std::fmt::Write;

/// Word's name, the nearest one that LibreOffice reads and RTF's.
pub const OTHERS: [(&str, &str, &str); 21] = [
    ("dashSmallGap", "fine-dashed", "\\brdrdashsm"),
    ("dotDash", "dash-dot", "\\brdrdashd"),
    ("dotDotDash", "dash-dot-dot", "\\brdrdashdd"),
    ("inset", "inset", "\\brdrinset"),
    ("outset", "outset", "\\brdroutset"),
    ("threeDEmboss", "ridge", "\\brdremboss"),
    ("threeDEngrave", "groove", "\\brdrengrave"),
    ("dashDotStroked", "dash-dot", "\\brdrdashdotstr"),
    ("wave", "solid", "\\brdrwavy"),
    ("doubleWave", "double", "\\brdrwavydb"),
    ("triple", "double", "\\brdrtriple"),
    ("thinThickSmallGap", "double", "\\brdrtnthsg"),
    ("thickThinSmallGap", "double", "\\brdrthtnsg"),
    ("thinThickThinSmallGap", "double", "\\brdrtnthtnsg"),
    ("thinThickMediumGap", "double", "\\brdrtnthmg"),
    ("thickThinMediumGap", "double", "\\brdrthtnmg"),
    ("thinThickThinMediumGap", "double", "\\brdrtnthtnmg"),
    ("thinThickLargeGap", "double", "\\brdrtnthlg"),
    ("thickThinLargeGap", "double", "\\brdrthtnlg"),
    ("thinThickThinLargeGap", "double", "\\brdrtnthtnlg"),
    ("thick", "solid", "\\brdrs"),
];
/// The first ones are the same in both.
const ALIKE: usize = 7;

fn row(word: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    OTHERS.iter().find(|r| r.0 == word)
}
pub fn from_word(v: &str) -> Option<&'static str> {
    row(v).map(|r| r.0)
}
/// From a word of ODF's.
pub fn from_odf(v: &str) -> Option<&'static str> {
    OTHERS[..ALIKE].iter().find(|r| r.1 == v).map(|r| r.0)
}
pub fn odf(word: &str) -> &'static str {
    row(word).map_or("solid", |r| r.1)
}
pub fn rtf(word: &str) -> &'static str {
    row(word).map_or("\\brdrs", |r| r.2)
}
/// A border of little drawings, which are only around a page.
pub fn is_art(v: &str) -> bool {
    row(v).is_none() && !matches!(v, "nil" | "none" | "single" | "double" | "dotted" | "dashed")
}
/// How wide each of its lines is and the room between them, from the inside, if there are two.
fn parts(word: &str, width: f32) -> Option<[f32; 3]> {
    let whole = 3. * ooxml::word_fields::compound_border(word, width)?;
    let (thin, gap) = match word {
        _ if !word.ends_with("Gap") || word.starts_with("thinThickThin") => return None,
        w if w.ends_with("SmallGap") => (0.75, 0.75),
        w if w.ends_with("MediumGap") => (width / 2., width / 2.),
        _ => (0.75, 1.5),
    };
    let thick = (whole - thin - gap).max(0.25);
    Some(if word.starts_with("thinThick") { [thin, gap, thick] } else { [thick, gap, thin] })
}
/// What goes beside a border of an ODT, if its line has no word there: its own and, if it is of two
/// lines, how wide each one is.
pub fn beside(b: &Border, side: &str, space: &str) -> String {
    let super::model::BorderStyle::Other(word) = b.style else { return String::new() };
    let mut o = String::new();
    if let Some([a, gap, c]) = parts(word, b.width) {
        let _ = write!(o, " {space}:border-line-width{side}=\"{} {} {}\"", pt(a), pt(gap), pt(c));
    }
    if from_odf(odf(word)) != Some(word) {
        let _ = write!(o, " ro:border{side}=\"{word} {}\"", (b.width * 8.).round());
    }
    o
}
/// The line that is said there, of the border that is written.
pub fn read(said: Option<&str>, b: &mut Border) {
    let Some((word, width)) = said.and_then(|s| s.split_once(' ')).and_then(|(w, n)| Some((from_word(w)?, n.parse::<f32>().ok()?))) else { return };
    if width.is_finite() {
        (b.style, b.width) = (super::model::BorderStyle::Other(word), (width / 8.).clamp(0.25, 12.));
    }
}
