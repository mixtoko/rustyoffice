//! Accessibility check of a document of any kind. The program goes through what it has, in reading
//! order, and hands it over as [`Item`]s; the problems come back with the place each item carried,
//! whatever that is for the program: a position of a text, a shape of a slide.

/// More problems than this are not listed.
pub const MAX_ISSUES: usize = 2000;
const MAX_TEXT: usize = 120;

/// A thing of the document. `P` is where it is.
#[derive(Clone, Copy, Debug)]
pub enum Item<'a, P> {
    /// A heading, the main ones with level 1.
    Heading { place: P, level: u8, text: &'a str },
    /// A picture, chart or drawing that is not a mere decoration.
    Object { place: P, alt: &'a str },
    Table { place: P, rows: usize, header: bool, merged: bool, text: &'a str },
    /// Text of a single look, on a background of one colour.
    Text { place: P, text: &'a str, color: u32, background: u32, size: f32, bold: bool },
    /// A link that leaves the document.
    Link { place: P, text: &'a str, target: &'a str },
    /// A slide, with its title.
    Slide { place: P, title: &'a str },
    /// Something that is read after what it should come before.
    Unordered { place: P, text: &'a str, before: &'a str },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    NoAltText,
    NoHeaderRow,
    MergedCells,
    /// From the level of the heading before (0 if it is the first) to this one.
    HeadingJump { before: u8, level: u8 },
    /// `better` is the closest colour that is read well there.
    LowContrast { color: u32, background: u32, ratio: f32, better: u32 },
    /// The text of the link is its address.
    BareLink,
    NoLanguage,
    NoTitle,
    NoSlideTitle,
    /// It is not read in the order in which it is seen.
    ReadingOrder,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Issue<P> {
    pub problem: Problem,
    /// None if it is of the whole document.
    pub place: Option<P>,
    /// Some words to recognise it by.
    pub text: String,
}

fn luminance(c: u32) -> f32 {
    let k = |s: u32| {
        let v = (c >> s & 255) as f32 / 255.;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * k(16) + 0.7152 * k(8) + 0.0722 * k(0)
}
/// Contrast between two colours, from 1 to 21 (WCAG 2).
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// The least contrast that text of that size needs (WCAG 2, level AA).
pub fn needed_contrast(size: f32, bold: bool) -> f32 {
    if size >= 18. || bold && size >= 14. { 3. } else { 4.5 }
}
/// The same colour, darker or lighter until it is read well on that background.
pub fn readable(color: u32, background: u32, needed: f32) -> u32 {
    let end = if contrast(0, background) >= contrast(0xFFFFFF, background) { 0 } else { 255 };
    for step in 0..=32u32 {
        let mix = |s: u32| ((color >> s & 255) * (32 - step) + end * step) / 32 << s;
        let c = mix(16) | mix(8) | mix(0);
        if contrast(c, background) >= needed {
            return c;
        }
    }
    end * 0x010101
}
/// The text of a link says nothing but its address.
pub fn is_bare_link(text: &str, target: &str) -> bool {
    let clean = |s: &str| {
        let s = s.trim().to_lowercase();
        let s = s.strip_prefix("mailto:").unwrap_or(&s);
        let s = s.strip_prefix("https://").or(s.strip_prefix("http://")).unwrap_or(s);
        s.strip_prefix("www.").unwrap_or(s).trim_end_matches('/').to_string()
    };
    let t = text.trim();
    // A mail address is what one would say.
    if t.is_empty() || !t.contains('/') && t.contains('@') {
        return false;
    }
    let l = t.to_lowercase();
    clean(t) == clean(target) || !t.contains(char::is_whitespace) && (l.starts_with("http://") || l.starts_with("https://") || l.starts_with("www."))
}
fn short(s: &str) -> String {
    let mut o = String::new();
    for w in s.split_whitespace() {
        if !o.is_empty() {
            o.push(' ');
        }
        o.extend(w.chars().take(MAX_TEXT));
        if o.len() >= MAX_TEXT {
            break;
        }
    }
    o.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect()
}

/// Gets the things of the document one by one and keeps what is wrong.
pub struct Checker<P> {
    issues: Vec<Issue<P>>,
    level: u8,
}
impl<P> Default for Checker<P> {
    fn default() -> Self {
        Checker { issues: vec![], level: 0 }
    }
}
impl<P> Checker<P> {
    fn put(&mut self, problem: Problem, place: Option<P>, text: &str) {
        if self.issues.len() < MAX_ISSUES {
            self.issues.push(Issue { problem, place, text: short(text) });
        }
    }
    /// What the whole document says of itself.
    pub fn document(&mut self, title: &str, language: Option<&str>) {
        if title.trim().is_empty() {
            self.put(Problem::NoTitle, None, "");
        }
        if language.is_none_or(|l| l.trim().is_empty()) {
            self.put(Problem::NoLanguage, None, "");
        }
    }
    pub fn add(&mut self, i: Item<P>) {
        match i {
            Item::Heading { place, level, text } => {
                let before = std::mem::replace(&mut self.level, level);
                if level > before + 1 {
                    self.put(Problem::HeadingJump { before, level }, Some(place), text);
                }
            }
            Item::Object { place, alt } => {
                if alt.trim().is_empty() {
                    self.put(Problem::NoAltText, Some(place), "");
                }
            }
            Item::Table { place, rows, header, merged, text } => {
                // Both may be wrong, but it is one table: first what can be put right.
                if !header && rows > 1 {
                    self.put(Problem::NoHeaderRow, Some(place), text);
                } else if merged {
                    self.put(Problem::MergedCells, Some(place), text);
                }
            }
            Item::Text { place, text, color, background, size, bold } => {
                if text.trim().is_empty() {
                    return;
                }
                let (ratio, needed) = (contrast(color, background), needed_contrast(size, bold));
                if ratio < needed {
                    self.put(Problem::LowContrast { color, background, ratio, better: readable(color, background, needed) }, Some(place), text);
                }
            }
            Item::Link { place, text, target } => {
                if is_bare_link(text, target) {
                    self.put(Problem::BareLink, Some(place), text);
                }
            }
            Item::Slide { place, title } => {
                if title.trim().is_empty() {
                    self.put(Problem::NoSlideTitle, Some(place), "");
                }
            }
            Item::Unordered { place, text, before } => self.put(Problem::ReadingOrder, Some(place), &[short(before), short(text)].join(" → ")),
        }
    }
    /// Nothing more will be listed.
    pub fn is_full(&self) -> bool {
        self.issues.len() >= MAX_ISSUES
    }
    pub fn finish(self) -> Vec<Issue<P>> {
        self.issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_like_wcag() {
        assert!((contrast(0, 0xFFFFFF) - 21.).abs() < 0.01);
        assert!((contrast(0x777777, 0xFFFFFF) - 4.48).abs() < 0.01);
        assert_eq!(contrast(0x123456, 0x123456), 1.);
        for (c, f) in [(0xBBBBBB, 0xFFFFFF), (0xFFFF00, 0xFFFFFF), (0x303030, 0), (0x808080, 0x808080), (0x7F7F7F, 0x777777)] {
            assert!(contrast(readable(c, f, 4.5), f) >= 4.5, "{c:X} {f:X}");
        }
        // What is fine stays as it is.
        assert_eq!(readable(0x112233, 0xFFFFFF, 4.5), 0x112233);
    }

    #[test]
    fn bare_links() {
        for (t, d, bare) in [
            ("https://a.es/x", "https://a.es/x", true),
            ("a.es", "https://www.a.es/", true),
            ("www.otra.es", "https://a.es", true),
            ("La página de A", "https://a.es", false),
            ("ana@a.es", "mailto:ana@a.es", false),
            ("", "https://a.es", false),
        ] {
            assert_eq!(is_bare_link(t, d), bare, "{t}");
        }
    }

    #[test]
    fn everything_in_order() {
        let mut c = Checker::default();
        c.document(" ", None);
        c.add(Item::Heading { place: 1, level: 1, text: "Uno" });
        c.add(Item::Heading { place: 2, level: 3, text: "Tres\t y  más" });
        c.add(Item::Heading { place: 3, level: 3, text: "Otro" });
        c.add(Item::Heading { place: 4, level: 1, text: "Dos" });
        c.add(Item::Object { place: 5, alt: "" });
        c.add(Item::Object { place: 6, alt: "Un gato" });
        c.add(Item::Table { place: 7, rows: 3, header: false, merged: true, text: "" });
        c.add(Item::Table { place: 8, rows: 3, header: true, merged: true, text: "" });
        c.add(Item::Table { place: 9, rows: 1, header: false, merged: false, text: "" });
        c.add(Item::Text { place: 10, text: "claro", color: 0xCCCCCC, background: 0xFFFFFF, size: 11., bold: false });
        c.add(Item::Text { place: 11, text: " ", color: 0xFFFFFF, background: 0xFFFFFF, size: 11., bold: false });
        // Large text needs less.
        c.add(Item::Text { place: 12, text: "grande", color: 0x8A8A8A, background: 0xFFFFFF, size: 20., bold: false });
        c.add(Item::Slide { place: 13, title: " " });
        c.add(Item::Slide { place: 14, title: "Con título" });
        c.add(Item::Unordered { place: 15, text: "arriba", before: "abajo" });
        assert!(!c.is_full());
        let v = c.finish();
        assert_eq!((v[7].problem, v[8].text.as_str()), (Problem::NoSlideTitle, "abajo → arriba"));
        let seen: Vec<_> = v.iter().map(|i| i.place).collect();
        assert_eq!(seen, [None, None, Some(2), Some(5), Some(7), Some(8), Some(10), Some(13), Some(15)]);
        assert_eq!((v[2].problem, v[2].text.as_str()), (Problem::HeadingJump { before: 1, level: 3 }, "Tres y más"));
        assert_eq!((v[4].problem, v[5].problem), (Problem::NoHeaderRow, Problem::MergedCells));
    }
}
