//! What OpenDocument says and Word has no word for, carried through a DOCX as it was.
//!
//! The DOCX has the nearest thing that Word knows and, beside it, what the ODT said (`ro:odf`)
//! together with what is written in its place. On the way back it is put where it was, unless
//! what stands for it is no longer the same: then somebody changed it, and what they did holds.
use super::dom::{xml_escape, E};
use super::model::{length, Border, PropC, PropP};
use std::fmt::Write;
use std::sync::Arc;

/// An attribute, the group it is in (they are kept or left together) and, for those LibreOffice
/// writes everywhere, the value that says nothing.
pub type Row = (&'static str, u8, &'static str);

pub static LETTERS: &[Row] = &[
    ("style:text-line-through-style", 1, ""),
    ("style:text-line-through-type", 1, "single"),
    ("style:text-line-through-width", 1, "auto"),
    ("style:text-line-through-text", 1, ""),
    ("style:text-line-through-mode", 1, "continuous"),
    ("style:text-line-through-color", 1, "font-color"),
    ("fo:font-weight", 2, ""),
    ("style:font-weight-asian", 3, ""),
    ("fo:font-style", 4, ""),
    ("style:font-style-asian", 5, ""),
    ("style:text-underline-style", 6, ""),
    ("style:text-underline-type", 6, "single"),
    ("style:text-underline-width", 6, "auto"),
    ("style:text-underline-color", 6, "font-color"),
    ("style:text-underline-mode", 6, "continuous"),
    ("style:text-overline-style", 7, ""),
    ("style:text-overline-type", 7, "single"),
    ("style:text-overline-width", 7, "auto"),
    ("style:text-overline-color", 7, "font-color"),
    ("style:text-overline-mode", 7, "continuous"),
    ("fo:text-transform", 8, ""),
    ("fo:font-variant", 8, ""),
    ("style:text-position", 9, ""),
    ("fo:color", 10, ""),
    ("style:use-window-font-color", 10, "false"),
    ("loext:opacity", 10, "100%"),
    ("fo:background-color", 11, ""),
    ("loext:char-shading-value", 11, "0"),
    ("loext:border-top", 12, ""),
    ("loext:border-bottom", 12, ""),
    ("loext:border-left", 12, ""),
    ("loext:border-right", 12, ""),
    ("loext:border-line-width-top", 12, ""),
    ("loext:border-line-width-bottom", 12, ""),
    ("loext:border-line-width-left", 12, ""),
    ("loext:border-line-width-right", 12, ""),
    ("loext:padding-top", 12, "0cm"),
    ("loext:padding-bottom", 12, "0cm"),
    ("loext:padding-left", 12, "0cm"),
    ("loext:padding-right", 12, "0cm"),
    ("loext:shadow", 13, "none"),
    ("style:text-rotation-angle", 14, "0"),
    ("style:text-rotation-scale", 14, "line-height"),
    ("style:text-combine", 15, "none"),
    ("style:text-combine-start-char", 15, ""),
    ("style:text-combine-end-char", 15, ""),
    ("style:text-blinking", 16, "false"),
    ("style:text-emphasize", 17, ""),
    ("style:font-relief", 18, ""),
    ("fo:font-size", 19, ""),
    ("style:font-size-asian", 20, ""),
    ("fo:letter-spacing", 21, ""),
    ("style:rfc-language-tag", 22, ""),
    ("fo:language", 22, ""),
    ("fo:country", 22, ""),
    ("fo:script", 22, ""),
    ("style:language-asian", 23, ""),
    ("style:country-asian", 23, ""),
    ("fo:hyphenate", NO_BREAKS, ""),
    ("loext:font-variations", 25, "normal"),
    ("loext:font-optical-sizing", 26, ""),
];
/// `fo:hyphenate` of a piece of text. That of a paragraph is known (`PropP::hyphenate`).
pub const NO_BREAKS: u8 = 24;

pub static PARAGRAPH: &[Row] = &[
    (super::behind::ATTR, BEHIND, ""),
    ("fo:text-align", 1, ""),
    ("fo:text-align-last", 1, "start"),
    ("style:justify-single-word", 1, "false"),
    ("style:auto-text-indent", 2, "false"),
    ("fo:line-height", 3, ""),
    ("style:line-height-at-least", 3, ""),
    ("style:line-spacing", 3, ""),
    ("fo:widows", 4, ""),
    ("fo:orphans", 4, ""),
    ("style:vertical-align", 5, "auto"),
    ("text:line-number", 6, ""),
    ("style:register-true", 7, "false"),
    ("style:punctuation-wrap", 8, "hanging"),
    ("style:line-break", 9, "strict"),
    ("style:text-autospace", 10, "ideograph-alpha"),
    ("loext:word-spacing", 12, "100%"),
    ("loext:word-spacing-minimum", 12, "100%"),
    ("loext:word-spacing-maximum", 12, "100%"),
    ("loext:letter-spacing-minimum", 13, "0%"),
    ("loext:letter-spacing-maximum", 13, "0%"),
    ("loext:text-scale-minimum", 14, "100%"),
    ("loext:text-scale-maximum", 14, "100%"),
    ("loext:paragraph-composer", 15, "false"),
    ("style:shadow", 16, "none"),
    ("fo:border-top", BOX, ""),
    ("fo:border-bottom", BOX, ""),
    ("fo:border-left", BOX, ""),
    ("fo:border-right", BOX, ""),
    ("style:border-line-width-top", BOX, ""),
    ("style:border-line-width-bottom", BOX, ""),
    ("style:border-line-width-left", BOX, ""),
    ("style:border-line-width-right", BOX, ""),
    ("fo:padding-top", BOX, "0cm"),
    ("fo:padding-bottom", BOX, "0cm"),
    ("fo:padding-left", BOX, "0cm"),
    ("fo:padding-right", BOX, "0cm"),
    ("fo:hyphenation-ladder-count", LADDER, "no-limit"),
    ("loext:hyphenation-zone", LADDER, "no-limit"),
    ("fo:hyphenation-keep", 19, "auto"),
    ("loext:hyphenation-keep-type", 19, "column"),
    ("loext:hyphenation-keep-line", 19, "false"),
    // With what the padding of a side without a line adds to them, or in parts of those of the style.
    ("fo:margin-top", ABOVE, ""),
    ("fo:margin-bottom", BELOW, ""),
    ("fo:margin-left", 32, ""),
    ("fo:margin-right", 33, ""),
    ("fo:text-indent", 34, ""),
    ("style:join-border", 35, "true"),
];
pub const BOX: u8 = 17;
const ABOVE: u8 = 30;
const BELOW: u8 = 31;
/// The picture behind it.
pub const BEHIND: u8 = 40;
/// In the default style they are options of the whole document (`HyphenSettings`).
pub const LADDER: u8 = 18;

/// Of the hyphenation of a paragraph, that ODF has among its letters.
pub static BREAKS: &[Row] = &[
    ("fo:hyphenation-remain-char-count", 1, "2"),
    ("fo:hyphenation-push-char-count", 1, "2"),
    ("loext:hyphenation-word-char-count", 2, "5"),
    ("loext:hyphenation-zone", 3, "no-limit"),
    ("loext:hyphenation-zone-always", 3, ""),
    ("loext:hyphenation-zone-column", 3, ""),
    ("loext:hyphenation-zone-page", 3, ""),
    ("loext:hyphenation-zone-spread", 3, ""),
    ("loext:hyphenation-no-caps", 4, "false"),
    ("loext:hyphenation-no-last-word", 5, "false"),
    ("loext:hyphenation-compound-remain-char-count", 6, "2"),
    ("loext:hyphenation-compound-push-char-count", 6, "2"),
];

/// Of `style:drop-cap`.
pub static CAP: &[Row] = &[("style:length", 1, ""), ("style:style-name", 2, "")];

/// The border and the background, among what `GRAPHIC` keeps.
pub const LINE: u8 = 4;
pub const PAPER: u8 = 5;
/// How a picture is flipped, among what `GRAPHIC` keeps.
pub const MIRROR: u8 = 20;
/// Of a frame or a picture, with what it takes from its styles.
pub static GRAPHIC: &[Row] = &[
    ("style:horizontal-pos", 1, ""),
    ("style:horizontal-rel", 1, ""),
    ("style:vertical-pos", 2, ""),
    ("style:vertical-rel", 2, ""),
    ("style:wrap", 3, ""),
    ("style:number-wrapped-paragraphs", 3, "no-limit"),
    ("style:wrap-contour", 3, "false"),
    ("style:wrap-contour-mode", 3, ""),
    ("style:run-through", 3, "foreground"),
    ("fo:border-top", 4, ""),
    ("fo:border-bottom", 4, ""),
    ("fo:border-left", 4, ""),
    ("fo:border-right", 4, ""),
    ("style:border-line-width-top", 4, ""),
    ("style:border-line-width-bottom", 4, ""),
    ("style:border-line-width-left", 4, ""),
    ("style:border-line-width-right", 4, ""),
    ("fo:background-color", 5, "transparent"),
    ("style:background-transparency", 5, ""),
    ("draw:fill", 5, "none"),
    ("draw:fill-color", 5, ""),
    ("draw:opacity", 5, "100%"),
    ("style:shadow", 6, "none"),
    ("draw:shadow-opacity", 6, "100%"),
    ("style:protect", 7, "none"),
    ("style:print-content", 8, "true"),
    ("style:editable", 9, "false"),
    ("style:flow-with-text", 10, ""),
    ("draw:wrap-influence-on-position", 11, "once-concurrent"),
    ("loext:allow-overlap", 12, "true"),
    ("loext:decorative", 13, "false"),
    ("style:writing-mode", 14, ""),
    ("draw:textarea-vertical-align", 15, "top"),
    ("loext:rel-width-rel", 16, "paragraph"),
    ("loext:rel-height-rel", 17, "paragraph"),
    ("draw:color-mode", 18, "standard"),
    ("draw:luminance", 18, "0%"),
    ("draw:contrast", 18, "0%"),
    ("draw:gamma", 18, "100%"),
    ("draw:red", 18, "0%"),
    ("draw:green", 18, "0%"),
    ("draw:blue", 18, "0%"),
    ("draw:color-inversion", 18, "false"),
    ("draw:image-opacity", 18, "100%"),
    ("fo:margin-top", 19, "0cm"),
    ("fo:margin-bottom", 19, "0cm"),
    ("fo:margin-left", 19, "0cm"),
    ("fo:margin-right", 19, "0cm"),
    ("style:mirror", MIRROR, "none"),
    (COLUMNS, 21, ""),
];
/// The columns of a frame, which ODF has in an element: see `columns_told`.
pub const COLUMNS: &str = "ro:columns";
/// Of the columns: how many and what is between them, the line if there is one, and each of them if
/// they are not all the same.
const COLUMN_PARTS: [&[&str]; 3] = [&["fo:column-count", "fo:column-gap"], &["style:width", "style:color", "style:height", "style:vertical-align", "style:style"], &["style:rel-width", "fo:start-indent", "fo:end-indent"]];
/// `style:columns` in one line, or nothing if there is only one or it says something strange.
pub fn columns_told(e: &E) -> Option<String> {
    let n: usize = e.attr("fo:column-count")?.parse().ok().filter(|n| (2..=20).contains(n))?;
    let good = |v: &str| v.len() < 24 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"#.*%-".contains(&b));
    let part = |e: &E, k: usize| COLUMN_PARTS[k].iter().map(|a| e.attr(a).filter(|v| good(v)).unwrap_or("")).collect::<Vec<_>>().join(",");
    let each: Vec<String> = e.children("style:column").take(n).map(|c| part(c, 2)).collect();
    let line = e.child("style:column-sep").map_or(String::new(), |s| part(s, 1));
    Some([vec![part(e, 0), line], each].concat().join(";"))
}
/// The element that says what `columns_told` told.
pub fn columns_back(told: &str) -> String {
    let good = |v: &str| v.bytes().all(|b| b.is_ascii_alphanumeric() || b"#.*%-".contains(&b));
    let part = |v: &str, k: usize| v.split(',').zip(COLUMN_PARTS[k]).filter(|(v, _)| !v.is_empty() && good(v)).map(|(v, a)| format!(" {a}=\"{v}\"")).collect::<String>();
    let mut v = told.split(';');
    let all = part(v.next().unwrap_or(""), 0);
    let line = v.next().filter(|l| !l.is_empty()).map_or(String::new(), |l| format!("<style:column-sep{}/>", part(l, 1)));
    let each: String = v.take(20).map(|c| format!("<style:column{}/>", part(c, 2))).collect();
    format!("<style:columns{all}>{line}{each}</style:columns>")
}
/// Of `draw:frame`, and what is said of it with words.
pub static FRAME: &[Row] = &[
    ("svg:width", 1, ""),
    ("svg:height", 1, ""),
    ("style:rel-width", 1, ""),
    ("style:rel-height", 1, ""),
    ("text:anchor-type", 2, ""),
    ("text:anchor-page-number", 2, ""),
    ("svg:y", 2, ""),
    ("svg:title", 3, ""),
    ("svg:desc", 3, ""),
];
/// Of `style:table-properties`.
pub static TABLE: &[Row] = &[
    (super::behind::ATTR, BEHIND, ""),
    ("table:align", 1, ""),
    ("style:width", 1, ""),
    ("style:rel-width", 1, ""),
    ("fo:margin-left", 1, "0cm"),
    ("fo:margin-right", 1, "0cm"),
    ("table:border-model", 2, ""),
    ("style:shadow", 3, "none"),
    ("style:writing-mode", 4, ""),
];
/// Of `table:table`.
pub static TABLE_NAME: &[Row] = &[("table:name", 1, ""), ("table:template-name", 2, ""), ("table:protected", 3, "false")];
/// Of `style:table-cell-properties`.
pub static CELL: &[Row] = &[
    (super::behind::ATTR, BEHIND, ""),
    ("fo:border-top", 1, ""),
    ("fo:border-bottom", 1, ""),
    ("fo:border-left", 1, ""),
    ("fo:border-right", 1, ""),
    ("style:border-line-width-top", 1, ""),
    ("style:border-line-width-bottom", 1, ""),
    ("style:border-line-width-left", 1, ""),
    ("style:border-line-width-right", 1, ""),
    ("style:cell-protect", 2, "none"),
    ("style:shadow", 3, "none"),
    ("style:writing-mode", 4, "page"),
    // Of the cell, and not of its style.
    ("table:protected", 5, "false"),
];
/// The value of a cell of a table and its format, while its text is the one it had.
pub static VALUE: &[Row] = &[
    ("office:value-type", 1, "string"),
    ("office:value", 1, ""),
    ("office:date-value", 1, ""),
    ("office:time-value", 1, ""),
    ("office:boolean-value", 1, ""),
    ("table:formula", 1, ""),
    ("ro:format", 1, ""),
    ("ro:text", 1, ""),
];

type Attrs = Vec<(&'static str, String)>;
#[derive(Clone, Debug, PartialEq)]
struct Group {
    n: u8,
    was: Attrs,
    seen: Attrs,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept(Option<Arc<Vec<Group>>>);

/// Longest value that is kept, and how many attributes.
const MAX_VALUE: usize = 1000;
/// What is known of a longer one. Its group is not kept: no change in it could be seen.
const TOO_LONG: &str = "\u{1}";
const MAX_ATTRS: usize = 200;

const SHORT: [&str; 6] = ["fo:margin", "fo:border", "fo:padding", "style:border-line-width", "loext:border", "loext:padding"];
const SIDES: [&str; 4] = ["-top", "-bottom", "-left", "-right"];

fn row(table: &'static [Row], n: &str) -> Option<&'static Row> {
    table.iter().find(|r| r.0 == n)
}
/// Whether the table has it, or some of its sides.
pub fn knows(table: &'static [Row], n: &str) -> bool {
    row(table, n).is_some() || SHORT.contains(&n)
}
/// The attributes the table knows, with the four sides of the short names.
fn known<'a>(table: &'static [Row], attrs: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<(&'static Row, String)> {
    let mut v: Vec<(&'static Row, String)> = vec![];
    let mut add = |n: &str, x: &str, own: bool| {
        let Some(r) = row(table, n) else { return };
        match v.iter_mut().find(|k| k.0 .0 == r.0) {
            Some(k) if own => k.1 = x.into(),
            Some(_) => {}
            None => v.push((r, x.into())),
        }
    };
    for (n, x) in attrs {
        let x = if x.len() > MAX_VALUE { TOO_LONG } else { x };
        let short = SHORT.contains(&n) || n == "loext:border-line-width";
        if !short {
            add(n, x, true);
        } else {
            SIDES.iter().for_each(|s| add(&format!("{n}{s}"), x, false));
        }
    }
    v
}
/// The attributes of ` a="1" b="2"`, as this program writes them.
pub(super) fn written(s: &str) -> impl Iterator<Item = (&str, String)> {
    s.split("\" ").filter_map(|x| {
        let (n, v) = x.trim().split_once("=\"")?;
        Some((n, ooxml::xml::unescape(v.trim_end_matches('"').as_bytes()).into_owned()))
    })
}
/// The same but for the rounding of Word, or for how it is said.
pub fn same(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let one = |a: &str, b: &str| {
        if a.eq_ignore_ascii_case(b) {
            return true;
        }
        match (length(a), length(b)) {
            (Some(x), Some(y)) => (x - y).abs() < 0.06,
            _ => match (a.strip_suffix('%').map(str::parse::<f32>), b.strip_suffix('%').map(str::parse::<f32>)) {
                (Some(Ok(x)), Some(Ok(y))) => (x - y).abs() < 0.6,
                _ => false,
            },
        }
    };
    a.split_whitespace().count() == b.split_whitespace().count() && a.split_whitespace().zip(b.split_whitespace()).all(|(x, y)| one(x, y))
}
fn all_same(a: &Attrs, b: &Attrs) -> bool {
    a.len() == b.len() && a.iter().all(|(n, x)| b.iter().any(|(m, y)| n == m && same(x, y)))
}

/// The attributes that some style of the document has with a value that says something.
pub fn telling(tables: &[&'static [Row]], v: &mut Vec<&'static str>, e: &E) {
    for (n, x) in &e.a {
        if n == "loext:opacity" && super::letter_features::automatic(e) {
            continue;
        }
        for t in tables {
            if let Some(r) = row(t, n).filter(|r| !r.2.is_empty() && !same(r.2, x) && !v.contains(&r.0)) {
                v.push(r.0);
            }
        }
    }
}

/// The letters as they come back from a DOCX: it counts in half points.
pub fn word_letters(c: &PropC) -> PropC {
    let half = |v: f32| (v * 2.).round() / 2.;
    let mut c = PropC { kept: Kept(None), ..c.clone() };
    c.size = c.size.map(half);
    c.raise = c.raise.map(half);
    c.border.iter_mut().flatten().for_each(word_border);
    c
}
pub fn word_paragraph(p: &PropP) -> PropP {
    let mut p = PropP { kept: Kept(None), ..p.clone() };
    p.borders.iter_mut().flatten().flatten().flatten().for_each(word_border);
    // Its shadow is said in its borders.
    p.box_shadow = p.box_shadow.filter(|_| p.borders.iter().flatten().flatten().any(Option::is_some));
    p
}
pub fn word_border(b: &mut Border) {
    b.width = ((b.width * 8.).round() / 8.).clamp(0.25, 12.);
    b.space = b.space.round().clamp(0., 31.);
}

/// Takes an attribute out of ` a="1" b="2"`, with its value as it is written.
pub fn take(o: &mut String, n: &str) -> Option<String> {
    let mark = format!(" {n}=\"");
    let i = o.find(&mark)?;
    let from = i + mark.len();
    let to = from + o[from..].find('"')?;
    let v = o[from..to].to_string();
    o.replace_range(i..=to, "");
    Some(v)
}
/// What a frame or a picture has in an ODT: its look, and how it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameKept {
    pub look: Kept,
    pub frame: Kept,
    /// What a DOCX says of it and is not in the others.
    pub word: super::word_kept::WordKept,
    /// If it is the picture of a control of a form, what that is: see `controls`.
    pub control: Option<Arc<str>>,
}
impl FrameKept {
    pub fn word(&self) -> String {
        self.look.attr("look") + &self.frame.attr("frame") + &super::controls::attr(&self.control)
    }
    pub fn from_word(pr: Option<&E>) -> FrameKept {
        let of = |t, n| pr.and_then(|p| p.attr(n)).map(|v| Kept::from_word(t, v)).unwrap_or_default();
        FrameKept { look: of(GRAPHIC, "ro:look"), frame: of(FRAME, "ro:frame"), word: Default::default(), control: pr.and_then(|p| p.attr("ro:control")).map(Into::into) }
    }
}

impl Kept {
    /// What `e` says and is not in what would be `written` for it. `told` is of `telling`.
    pub fn new(table: &'static [Row], e: &E, told: &[&'static str], written_now: impl FnOnce() -> String) -> Kept {
        Kept::from_attrs(table, e.a.iter().map(|(n, x)| (n.as_str(), x.as_str())), told, written_now)
    }
    /// The same, of some attributes.
    pub fn from_attrs<'a>(table: &'static [Row], attrs: impl Iterator<Item = (&'a str, &'a str)>, told: &[&'static str], written_now: impl FnOnce() -> String) -> Kept {
        let all = known(table, attrs);
        let was: Vec<_> = all.iter().filter(|(r, x)| r.2.is_empty() || told.contains(&r.0) || !same(r.2, x)).collect();
        if was.is_empty() {
            return Kept(None);
        }
        let now = written_now();
        let now: Vec<(&str, String)> = written(&now).collect();
        let now = known(table, now.iter().map(|(n, x)| (*n, x.as_str())));
        let mut groups: Vec<Group> = vec![];
        for (r, x) in &was {
            let said = now.iter().find(|(m, _)| m.0 == r.0);
            if groups.iter().any(|g| g.n == r.1) || said.is_some_and(|(_, y)| same(x, y)) {
                continue;
            }
            let of = |v: &[(&'static Row, String)]| v.iter().filter(|(m, _)| m.1 == r.1).map(|(m, x)| (m.0, x.clone())).collect();
            let g = Group { n: r.1, was: of(&all), seen: of(&now) };
            if !g.was.iter().chain(&g.seen).any(|a| a.1 == TOO_LONG) {
                groups.push(g);
            }
        }
        Kept((!groups.is_empty()).then(|| Arc::new(groups)))
    }
    /// Those of an element, where the DOCX says `seen`.
    pub fn of(table: &'static [Row], e: &E, seen: &str) -> Kept {
        Kept::new(table, e, &[], || seen.to_string())
    }
    /// As an attribute of the DOCX.
    pub fn attr(&self, name: &str) -> String {
        self.word().map(|w| format!(" ro:{name}=\"{w}\"")).unwrap_or_default()
    }
    /// What border and padding took at that side (`-left`), if it is still the border `b`: what comes back
    /// from Word is rounded, and what is written is this.
    pub fn taken(&self, side: &str, b: &super::model::Border) -> Option<f32> {
        let g = self.0.as_ref()?.iter().find(|g| g.n == BOX)?;
        let of = |a: &Attrs, k: &str| a.iter().find(|x| x.0.strip_prefix(k) == Some(side)).map(|x| x.1.clone());
        let pad = |a: &Attrs| of(a, "fo:padding").and_then(|v| length(&v));
        let line = |a: &Attrs| of(a, "fo:border").and_then(|v| super::odt_read::border(&v));
        if (pad(&g.seen).unwrap_or(0.) - b.space).abs() > 0.06 {
            return None;
        }
        // The one of the ODT, while the one of the DOCX is what stands for it.
        let whole = match (line(&g.was), line(&g.seen)) {
            (Some(was), Some(seen)) if (seen.whole() - b.whole()).abs() < 0.06 => was.whole(),
            _ => b.whole(),
        };
        Some(pad(&g.was).unwrap_or(0.) + whole)
    }
    /// What that attribute was.
    pub fn was(&self, n: &str) -> Option<&str> {
        self.0.iter().flat_map(|g| g.iter()).flat_map(|g| &g.was).find(|x| x.0 == n).map(|x| x.1.as_str())
    }
    /// Without that group.
    pub fn without(&mut self, n: u8) {
        if let Some(g) = self.0.as_ref().filter(|g| g.iter().any(|g| g.n == n)) {
            let left: Vec<Group> = g.iter().filter(|g| g.n != n).cloned().collect();
            self.0 = (!left.is_empty()).then(|| Arc::new(left));
        }
    }
    /// Overlays what `o` keeps. `said` are the attributes the one above says, that hide those from below.
    pub fn over(&mut self, table: &'static [Row], o: &Kept, said: impl FnOnce() -> String) {
        let Some(below) = self.0.take() else {
            self.0.clone_from(&o.0);
            return;
        };
        let said = said();
        let mut hidden: Vec<u8> = written(&said).filter_map(|(n, _)| row(table, n).or_else(|| row(table, &format!("{n}-top")))).map(|r| r.1).collect();
        hidden.extend(o.0.iter().flat_map(|g| g.iter().map(|g| g.n)));
        if o.0.is_none() && !below.iter().any(|g| hidden.contains(&g.n)) {
            self.0 = Some(below);
            return;
        }
        let v: Vec<Group> = below.iter().filter(|g| !hidden.contains(&g.n)).chain(o.0.iter().flat_map(|g| g.iter())).cloned().collect();
        self.0 = (!v.is_empty()).then(|| Arc::new(v));
    }
    /// What is written in the place of `n` is now `v`.
    pub fn now(&mut self, n: &str, v: &str) {
        for x in self.0.iter_mut().flat_map(Arc::make_mut).flat_map(|g| &mut g.seen).filter(|x| x.0 == n) {
            x.1 = v.to_string();
        }
    }
    /// Puts it in what is written, where nothing has changed.
    pub fn put(&self, table: &'static [Row], o: &mut String) {
        let Some(groups) = &self.0 else { return };
        let now: Vec<(String, String)> = written(o).map(|(n, x)| (n.to_string(), x)).collect();
        let all = known(table, now.iter().map(|(n, x)| (n.as_str(), x.as_str())));
        let good: Vec<&Group> = groups
            .iter()
            .filter(|g| {
                let here: Attrs = all.iter().filter(|(r, _)| r.1 == g.n).map(|(r, x)| (r.0, x.clone())).collect();
                all_same(&here, &g.seen)
            })
            .collect();
        // The space of a paragraph that has changed is still what is seen: without what its padding adds.
        let padding_stays = !groups.iter().any(|g| g.n == BOX && !good.iter().any(|x| x.n == BOX));
        let mut now = now;
        for g in groups.iter().filter(|g| std::ptr::eq(table, PARAGRAPH) && matches!(g.n, ABOVE | BELOW) && !good.iter().any(|x| x.n == g.n)) {
            let one = |v: &Attrs| v.first().and_then(|x| length(&x.1));
            if let (true, Some(was), Some(seen)) = (padding_stays, one(&g.was), one(&g.seen)) {
                for (_, x) in now.iter_mut().filter(|(n, _)| g.was.first().is_some_and(|w| w.0 == n)) {
                    *x = length(x).map_or(std::mem::take(x), |v| super::model::pt((v - (seen - was).max(0.)).max(0.)));
                }
            }
        }
        let good: Vec<&Group> = good.into_iter().filter(|g| padding_stays || !matches!(g.n, ABOVE | BELOW)).collect();
        let of = |n: &str| row(table, n).or_else(|| row(table, &format!("{n}-top"))).map(|r| r.1);
        let mut v = String::new();
        for (n, x) in now.iter().filter(|(n, _)| !of(n).is_some_and(|k| good.iter().any(|g| g.n == k))) {
            let _ = write!(v, " {n}=\"{}\"", xml_escape(x));
        }
        for (n, x) in good.iter().flat_map(|g| &g.was) {
            let _ = write!(v, " {n}=\"{}\"", xml_escape(x));
        }
        *o = v;
    }
    /// As it goes in the DOCX: `name=value`, one after another, and what stands for it after a bar.
    pub fn word(&self) -> Option<String> {
        let groups = self.0.as_ref()?;
        let mut o = String::new();
        for g in groups.iter() {
            for (k, (mark, v)) in [("", &g.was), ("|", &g.seen)].into_iter().enumerate() {
                o.push_str(mark);
                for (i, (n, x)) in v.iter().enumerate() {
                    let _ = write!(o, "{}{n}={}", if i > 0 { ";" } else { "" }, x.replace('%', "%25").replace(';', "%3B").replace('|', "%7C").replace('&', "%26"));
                }
                if k == 1 {
                    o.push('&');
                }
            }
        }
        Some(xml_escape(&o))
    }
    pub fn from_word(table: &'static [Row], s: &str) -> Kept {
        let mut left = MAX_ATTRS;
        let mut attrs = |s: &str| -> Attrs {
            let v: Attrs = s
                .split(';')
                .filter_map(|x| x.split_once('='))
                .filter(|(_, x)| x.len() <= 3 * MAX_VALUE)
                .filter_map(|(n, x)| Some((row(table, n)?.0, x.replace("%26", "&").replace("%7C", "|").replace("%3B", ";").replace("%25", "%"))))
                .take(left)
                .collect();
            left -= v.len();
            v
        };
        let mut groups: Vec<Group> = vec![];
        for g in s.split('&') {
            let (was, seen) = g.split_once('|').unwrap_or((g, ""));
            let (was, seen) = (attrs(was), attrs(seen));
            let Some(n) = was.first().and_then(|w| row(table, w.0)).map(|r| r.1) else { continue };
            let one = |v: &Attrs| v.iter().all(|(m, _)| row(table, m).is_some_and(|r| r.1 == n)) && (1..v.len()).all(|i| !v[..i].iter().any(|x| x.0 == v[i].0));
            if one(&was) && one(&seen) && !groups.iter().any(|g| g.n == n) {
                groups.push(Group { n, was, seen });
            }
        }
        Kept((!groups.is_empty()).then(|| Arc::new(groups)))
    }
}
