//! Looking for text by how it looks: only what is asked for counts.

/// The format asked for. `None`, any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub font: Option<String>,
    /// In points.
    pub size: Option<f32>,
    pub color: Option<u32>,
    /// Paragraph style in a text document (its id) and cell style in a sheet (its name).
    pub style: Option<String>,
}
/// How some letters look.
#[derive(Clone, Copy, Debug)]
pub struct Letters<'a> {
    pub font: &'a str,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// `None`, automatic: the black one.
    pub color: Option<u32>,
}
impl Format {
    pub fn empty(&self) -> bool {
        *self == Format::default()
    }
    /// Whether letters like these are of the format, the style aside.
    pub fn fits(&self, l: &Letters) -> bool {
        let is = |a: Option<bool>, b: bool| a.is_none_or(|a| a == b);
        is(self.bold, l.bold)
            && is(self.italic, l.italic)
            && is(self.underline, l.underline)
            && is(self.strike, l.strike)
            && self.font.as_ref().is_none_or(|f| f.trim().to_lowercase() == l.font.to_lowercase())
            && self.size.is_none_or(|s| (s - l.size).abs() < 0.05)
            && self.color.is_none_or(|c| c == l.color.unwrap_or(0))
    }
}
/// Adds a stretch, joined to the last one if it goes on from it.
pub fn join(v: &mut Vec<(u32, u32)>, a: u32, b: u32) {
    match v.last_mut().filter(|x| x.1 == a) {
        Some(x) => x.1 = b,
        None if a < b => v.push((a, b)),
        None => {}
    }
}
/// Whether a stretch is whole inside one of these.
pub fn covers(v: &[(u32, u32)], a: u32, b: u32) -> bool {
    v.iter().any(|x| x.0 <= a && b <= x.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_asked_for() {
        let l = Letters { font: "Carlito", size: 11., bold: true, italic: false, underline: false, strike: false, color: None };
        assert!(Format::default().empty() && Format::default().fits(&l));
        assert!(Format { bold: Some(true), font: Some("carlito ".into()), size: Some(11.), color: Some(0), ..Default::default() }.fits(&l));
        assert!(!Format { bold: Some(false), ..Default::default() }.fits(&l));
        assert!(!Format { bold: Some(true), size: Some(12.), ..Default::default() }.fits(&l));
        let mut v = vec![];
        join(&mut v, 0, 3);
        join(&mut v, 3, 5);
        join(&mut v, 7, 7);
        join(&mut v, 8, 9);
        assert_eq!(v, [(0, 5), (8, 9)]);
        assert!(covers(&v, 1, 5) && !covers(&v, 4, 8));
    }
}
