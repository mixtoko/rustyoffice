//! What LibreOffice says of a cell and Excel does not (its thin and thick lines, its shadow, its turned
//! texts…), carried in the XLSX as it was, next to what stands for it there (`text::kept`).
use crate::text::kept::{Kept, Row, LETTERS};
use ooxml::xml::Node;
use std::fmt::Write as _;

/// How the styles that an ODS has for the formats of the rules of Excel begin.
pub(super) const OF_RULES: &str = "Excel_Condicional_";

pub(super) static CELL: &[Row] = &[
    ("fo:border-top", 1, ""),
    ("fo:border-bottom", 1, ""),
    ("fo:border-left", 1, ""),
    ("fo:border-right", 1, ""),
    ("style:border-line-width-top", 1, ""),
    ("style:border-line-width-bottom", 1, ""),
    ("style:border-line-width-left", 1, ""),
    ("style:border-line-width-right", 1, ""),
    ("style:diagonal-tl-br", 2, "none"),
    ("style:diagonal-tl-br-widths", 2, ""),
    ("style:diagonal-bl-tr", 2, "none"),
    ("style:diagonal-bl-tr-widths", 2, ""),
    ("style:shadow", 3, "none"),
    ("style:rotation-angle", 4, "0"),
    ("style:rotation-align", 4, ""),
    ("style:direction", 4, "ltr"),
    ("style:glyph-orientation-vertical", 5, "auto"),
    ("style:vertical-align", 6, "automatic"),
    ("loext:vertical-justify", 6, "auto"),
    ("fo:padding-top", 7, "0.035cm"),
    ("fo:padding-bottom", 7, "0.035cm"),
    ("fo:padding-left", 7, "0.035cm"),
    ("fo:padding-right", 7, "0.035cm"),
    ("style:cell-protect", 8, "protected"),
    ("style:print-content", 9, "true"),
];
pub(super) static PARAGRAPH: &[Row] = &[("fo:margin-left", 1, "0cm")];

/// The three groups of properties of a style: their element, where they go in the XLSX and what is known.
pub(super) const PARTS: [(&str, &str, &[Row]); 3] = [("table-cell-properties", "cell", CELL), ("paragraph-properties", "paragraph", PARAGRAPH), ("text-properties", "letters", LETTERS)];

/// What an XLSX keeps of a style, in the order of `PARTS`.
#[derive(Clone, Debug, Default)]
pub(super) struct Looks([Kept; 3]);
impl Looks {
    pub fn from_xlsx(x: &Node) -> Looks {
        let of = |k: usize| x.plain_attr(["ro:cell", "ro:paragraph", "ro:letters"][k]).map(|v| Kept::from_word(PARTS[k].2, v)).unwrap_or_default();
        Looks([of(0), of(1), of(2)])
    }
    pub fn put(&self, o: &mut [String; 3]) {
        for (k, x) in o.iter_mut().enumerate() {
            self.0[k].put(PARTS[k].2, x);
        }
    }
}

/// The attributes that are read of a style and of those it is based on, by the parts of `PARTS`.
#[derive(Clone, Debug, Default)]
pub(super) struct Raw([Vec<(String, String)>; 3]);
impl Raw {
    pub fn apply(&mut self, n: &Node) {
        for (k, (e, _, table)) in PARTS.iter().enumerate() {
            let Some(x) = n.child(e) else { continue };
            for (a, v) in x.attributes().filter(|a| crate::text::kept::knows(table, a.0)) {
                // That of every side takes the place of those that were for one.
                let sides = matches!(a, "fo:border" | "fo:padding");
                self.0[k].retain(|(b, _)| b != a && !(sides && b.strip_prefix(a).is_some_and(|b| b.starts_with('-')) || a == "fo:border" && b.starts_with("style:border-line-width")));
                self.0[k].push((a.into(), v.into()));
            }
        }
    }
    /// With the borders of another.
    pub fn borders_of(&mut self, o: Raw) {
        let border = |k: &str| k.starts_with("fo:border") || k.starts_with("style:border-line-width");
        for (a, mut b) in self.0.iter_mut().zip(o.0) {
            a.retain(|x| !border(&x.0));
            b.retain(|x| border(&x.0));
            a.append(&mut b);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Vec::is_empty)
    }
    /// As attributes of the XLSX, for a format that would come back as `seen`. What the default style
    /// has too and nobody says there is not repeated.
    pub fn xlsx(&self, seen: &[String; 3], default: Option<&Raw>) -> String {
        let mut o = String::new();
        for (k, (_, name, table)) in PARTS.iter().enumerate() {
            let own = self.0[k].iter().filter(|a| !default.is_some_and(|d| d.0[k].contains(a) && !seen[k].contains(&format!(" {}=", a.0))));
            o += &Kept::from_attrs(table, own.map(|(n, x)| (n.as_str(), x.as_str())), &[], || seen[k].clone()).attr(name);
        }
        o
    }
}

impl Raw {
    /// Those of a piece of text, that has the rest from its cell.
    pub fn letters(&self, seen: &[String; 3], cell: &Raw) -> String {
        let own = Raw([vec![], vec![], self.0[2].clone()]);
        own.xlsx(seen, Some(cell))
    }
}

/// What a style has to say when the one it is based on says something it does not.
const PLAIN: &[(&str, &str)] = &[
    ("fo:background-color", "transparent"),
    ("fo:border-top", "none"),
    ("fo:border-bottom", "none"),
    ("fo:border-left", "none"),
    ("fo:border-right", "none"),
    ("style:diagonal-tl-br", "none"),
    ("style:diagonal-bl-tr", "none"),
    ("style:shadow", "none"),
    ("style:text-align-source", "value-type"),
    ("style:repeat-content", "false"),
    ("style:vertical-align", "automatic"),
    ("loext:vertical-justify", "auto"),
    ("fo:wrap-option", "no-wrap"),
    ("style:shrink-to-fit", "false"),
    ("style:direction", "ltr"),
    ("style:rotation-angle", "0"),
    ("style:cell-protect", "protected"),
    ("style:print-content", "true"),
    ("ro:fill", ""),
    ("ro:quoted", "false"),
    ("ro:font", ""),
    ("fo:padding", "0.035cm"),
    ("fo:text-align", "start"),
    ("css3t:text-justify", "auto"),
    ("ro:across", "false"),
    ("ro:justify-last-line", "false"),
    ("style:writing-mode", "page"),
    ("fo:margin-left", "0cm"),
    ("fo:color", "#000000"),
    ("style:text-underline-style", "none"),
    ("style:text-overline-style", "none"),
    ("style:text-line-through-style", "none"),
    ("style:text-position", "0% 100%"),
    ("style:text-outline", "false"),
    ("fo:text-shadow", "none"),
    ("style:font-relief", "none"),
    ("style:text-emphasize", "none"),
    ("fo:letter-spacing", "normal"),
    ("fo:hyphenate", "false"),
];
/// Leaves in `o` only what it does not have from `parent`, with what undoes the rest of it.
pub(super) fn on(parent: &[String; 3], o: &mut [String; 3]) {
    for (p, x) in parent.iter().zip(o) {
        let mut own = String::new();
        for a in x.split_inclusive('"').collect::<Vec<_>>().chunks(2).map(|c| c.concat()) {
            if !p.contains(&a) {
                own.push_str(&a);
            }
        }
        for (n, v) in PLAIN {
            let says = |s: &str| {
                let all = n.strip_prefix("fo:border-").map(|_| "fo:border");
                s.contains(&format!(" {n}=")) || all.is_some_and(|a| s.contains(&format!(" {a}="))) || *n == "fo:padding" && s.contains(" fo:padding-")
            };
            if says(p) && !says(x) {
                let _ = write!(own, " {n}=\"{v}\"");
            }
        }
        *x = own;
    }
}

/// The elements of a style with those properties.
pub(super) fn xml(looks: &[String; 3]) -> String {
    let mut o = String::new();
    for ((e, ..), x) in PARTS.iter().zip(looks).filter(|p| !p.1.is_empty()) {
        let _ = write!(o, "<style:{e}{x}/>");
    }
    o
}

/// A number that is another one if something in `n` changes, but for what its own element says.
pub(super) fn stamp(n: &Node) -> String {
    fn add(h: &mut u64, s: &str) {
        for b in s.bytes().chain([0]) {
            *h = (*h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    fn walk(n: &Node, h: &mut u64) {
        for c in &n.children {
            add(h, &c.name);
            c.attributes().for_each(|(k, v)| {
                add(h, k);
                add(h, v);
            });
            add(h, &c.text);
            walk(c, h);
            add(h, "/");
        }
    }
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    walk(n, &mut h);
    format!("{h:016x}")
}
