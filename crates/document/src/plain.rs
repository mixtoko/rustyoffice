//! Plain text, Markdown and web pages as documents: read into a DOCX that the editor knows, and
//! written back with the encoding and line breaks they had.
//!
//! What a format says and a document has no place for (an image of a page, a formula, the front
//! matter) is kept as visible source text (`Kind::Raw`, `Run::raw`) and written back untouched.
use ooxml::light_sort::LightSort as _;
use crate::carried::{self, Lost, Piece};
use crate::export::escape;
use crate::{Align, Block, Document, Paragraph, RevisionKind, RunContent, UnionV};
use ooxml::Package;
use std::collections::BTreeMap;
use std::fmt::Write;

mod markdown;
mod web;
#[cfg(test)]
mod tests;

/// Largest file read, in bytes.
pub const MAX: usize = 64 << 20;
/// Deeper lists or quotes than this look like the last level.
const MAX_LEVEL: u8 = 8;
const MONO: &str = "Liberation Mono";
/// Colour of the source text kept as it is: with the font, how it is told when writing.
const RAW: u32 = 0x7A7A7B;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Text,
    Markdown,
    Html,
}
impl Format {
    pub fn from_extension(e: &str) -> Option<Format> {
        Some(match e.to_ascii_lowercase().as_str() {
            "txt" | "text" | "log" => Format::Text,
            "md" | "markdown" | "mkd" => Format::Markdown,
            "html" | "htm" | "xhtml" => Format::Html,
            _ => return None,
        })
    }
}

// ---------- Encoding ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8 { bom: bool },
    Utf16 { big: bool },
    Windows1252,
}
/// Windows-1252, positions 0x80 to 0x9F.
const W1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
    'ž', 'Ÿ',
];

/// Encoding by its mark, by being valid UTF-8 or, if nothing else, the one of old Windows files.
pub fn encoding(b: &[u8]) -> Encoding {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Encoding::Utf8 { bom: true };
    }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return Encoding::Utf16 { big: b[0] == 0xFE };
    }
    // UTF-16 without its mark: every other byte of Western text is zero.
    let head = &b[..b.len().min(1024) & !1];
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|x| **x == 0).count() * 10 >= head.len().max(2) / 2 * 7;
    let none = |odd: usize| !head.iter().skip(odd).step_by(2).any(|x| *x == 0);
    if b.len() % 2 == 0 && head.len() >= 4 {
        if zeros(1) && none(0) {
            return Encoding::Utf16 { big: false };
        }
        if zeros(0) && none(1) {
            return Encoding::Utf16 { big: true };
        }
    }
    if std::str::from_utf8(b).is_ok() { Encoding::Utf8 { bom: false } } else { Encoding::Windows1252 }
}
pub fn decode(b: &[u8]) -> String {
    match encoding(b) {
        Encoding::Utf8 { bom } => String::from_utf8_lossy(&b[if bom { 3 } else { 0 }..]).into_owned(),
        Encoding::Utf16 { big } => {
            let b = if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) { &b[2..] } else { b };
            let u = b.chunks_exact(2).map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) });
            char::decode_utf16(u).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
        }
        Encoding::Windows1252 => b.iter().map(|x| if (0x80..0xA0).contains(x) { W1252[*x as usize - 0x80] } else { *x as char }).collect(),
    }
}
/// `None` if the encoding does not have some character.
fn encode(s: &str, e: Encoding) -> Option<Vec<u8>> {
    Some(match e {
        Encoding::Utf8 { bom } => [if bom { &[0xEF, 0xBB, 0xBF][..] } else { &[] }, s.as_bytes()].concat(),
        Encoding::Utf16 { big } => {
            let two = |u: u16| if big { u.to_be_bytes() } else { u.to_le_bytes() };
            std::iter::once(0xFEFF).chain(s.encode_utf16()).flat_map(two).collect()
        }
        Encoding::Windows1252 => s
            .chars()
            .map(|c| match c as u32 {
                n @ (0..=0x7F | 0xA0..=0xFF) => Some(n as u8),
                _ => W1252.iter().position(|x| *x == c).map(|i| i as u8 + 0x80),
            })
            .collect::<Option<_>>()?,
    })
}
/// The line break it uses: that of its first line.
fn line_break(s: &str) -> &'static str {
    match s.find(['\n', '\r']) {
        Some(i) if s[i..].starts_with("\r\n") => "\r\n",
        Some(i) if s[i..].starts_with('\r') => "\r",
        _ => "\n",
    }
}

// ---------- The neutral model ----------

/// What a page says of some letters, besides their emphasis.
#[derive(Clone, Debug, Default, PartialEq)]
struct Letters {
    color: Option<u32>,
    /// Behind them.
    fill: Option<u32>,
    font: Option<String>,
    /// In points.
    size: Option<f32>,
    /// Not bold in a heading or in the header of a table, that are bold by themselves.
    light: bool,
    /// Only of what the rules of a page say.
    bold: bool,
    italic: bool,
}
impl Letters {
    /// What those that say nothing are seen with, once the page is open: as in `STYLES`.
    fn usual(kind: &Kind, quote: bool) -> Letters {
        let (color, size) = match kind {
            Kind::Heading(n) => ((*n > 4).then_some(QUIET), [18., 15., 13.].get(*n as usize - 1).copied().unwrap_or(11.)),
            _ => (quote.then_some(QUIET), 11.),
        };
        Letters { color, fill: None, font: Some("Calibri".into()), size: Some(size), ..Default::default() }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Run {
    /// `\n` is a line break inside the paragraph.
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    code: bool,
    /// Source text that is written back as it is.
    raw: bool,
    /// 1 superscript, -1 subscript.
    position: i8,
    link: Option<String>,
    ruby: Option<std::sync::Arc<crate::ruby::HtmlRuby>>,
    /// On reading, the picture it is, from 1; 0 is text.
    picture: usize,
    look: Letters,
}
impl Run {
    fn same_format(&self, o: &Run) -> bool {
        self.picture + o.picture == 0 && (self.bold, self.italic, self.underline, self.strike, self.code, self.raw, self.position) == (o.bold, o.italic, o.underline, o.strike, o.code, o.raw, o.position) && self.link == o.link && self.look == o.look && crate::ruby::HtmlRuby::same(&self.ruby, &o.ruby)
    }
}
/// Adds a run, joining it to the last one if they look the same.
fn push(v: &mut Vec<Run>, r: Run) {
    if r.text.is_empty() {
        return;
    }
    match v.last_mut() {
        Some(u) if u.same_format(&r) => u.text.push_str(&r.text),
        _ => v.push(r),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Kind {
    #[default]
    Normal,
    /// 1 to 6.
    Heading(u8),
    /// A line of a program, with its language.
    Code(String),
    /// A line of source kept as it is.
    Raw,
    /// With what its tag says of its look.
    Rule(String),
    /// The title of the table that goes after it or, with `true`, before it.
    Caption(bool),
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    /// Which list it belongs to.
    list: u32,
    ordered: bool,
    level: u8,
    number: u32,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Para {
    kind: Kind,
    /// Depth of the quotes around it.
    quote: u8,
    /// It goes on inside an item of a list of this depth (1 is the outermost); 0 is outside.
    inside: u8,
    item: Option<Item>,
    /// From where it begins, as in a document.
    align: Align,
    /// It goes from right to left.
    rtl: bool,
    /// The colour behind it.
    fill: Option<u32>,
    runs: Vec<Run>,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Cell {
    runs: Vec<Run>,
    header: bool,
    align: Align,
    rtl: bool,
    cols: usize,
    rows: usize,
    fill: Option<u32>,
}
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Para(Para),
    /// Rows of cells and the depth of the quotes around it.
    /// With its place, if the text goes round it.
    Table(Vec<Vec<Cell>>, u8, Option<crate::html::HtmlFloat>, Lines),
}
/// The lines of a table of a document.
#[derive(Clone, Debug, Default, PartialEq)]
struct Lines {
    drawn: bool,
    /// Its columns go from right to left.
    rtl: bool,
    /// They are not those that it was opened with.
    other: bool,
    /// What the page it came from said (`Told`).
    web: Option<std::sync::Arc<str>>,
}
/// What the tag of a table says of its lines, and what goes in it before its first row. It goes with the table, and
/// back to the page: another one that looks like it does not take it.
pub(crate) struct Told<'a> {
    /// It was opened with lines.
    pub drawn: bool,
    /// How many columns it had: with others, what is said of them goes with the wrong ones.
    columns: usize,
    /// The attributes, as they are written.
    lines: &'a str,
    head: &'a str,
}
impl Told<'_> {
    pub fn of(s: &str) -> Told<'_> {
        let (drawn, s) = s.strip_prefix('-').map_or((true, s), |s| (false, s));
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        let (columns, s) = s.split_at(digits);
        // There is none inside of an attribute that is written here.
        let (lines, head) = s.split_once('>').unwrap_or((s, ""));
        Told { drawn, columns: columns.parse().unwrap_or(0), lines, head }
    }
    fn write(&self) -> String {
        format!("{}{}{}>{}", if self.drawn { "" } else { "-" }, self.columns, self.lines, self.head)
    }
}

// ---------- To DOCX ----------

const STYLES: &str = concat!(
    r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="280" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="30"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="3"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="4"/></w:pPr><w:rPr><w:b/><w:color w:val="595959"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading6"><w:name w:val="heading 6"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="5"/></w:pPr><w:rPr><w:color w:val="595959"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="BFBFBF"/></w:pBdr></w:pPr><w:rPr><w:color w:val="595959"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="40"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="HorizontalRule"><w:name w:val="Horizontal Rule"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="A6A6A6"/></w:pBdr><w:spacing w:before="120" w:after="240"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="TableCaption"><w:name w:val="Table Caption"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:after="60"/><w:jc w:val="center"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="TableCaptionBelow"><w:name w:val="Table Caption Below"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:spacing w:before="60"/><w:jc w:val="center"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="SourceCode"><w:name w:val="Source Code"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="F2F2F2"/><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Liberation Mono" w:hAnsi="Liberation Mono" w:cs="Liberation Mono"/><w:noProof/><w:sz w:val="19"/></w:rPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="SourceMarkup"><w:name w:val="Source Markup"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Liberation Mono" w:hAnsi="Liberation Mono" w:cs="Liberation Mono"/><w:noProof/><w:color w:val="7A7A7B"/><w:sz w:val="18"/></w:rPr></w:style>"#,
    r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>"#,
);

/// Links that are kept as such: with no scheme (a place of the same site) or with a known one.
fn is_safe_link(l: &str) -> bool {
    if l.is_empty() || l.len() > 4000 || l.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return false;
    }
    // The name of another computer: opening it tells it who the user is.
    if l.len() > 1 && l.bytes().take(2).all(|b| matches!(b, b'/' | b'\\')) {
        return false;
    }
    match l.find([':', '/', '?', '#']) {
        Some(i) if l[i..].starts_with(':') => ["http", "https", "mailto", "ftp", "tel"].contains(&l[..i].to_ascii_lowercase().as_str()),
        _ => true,
    }
}

/// Text that XML can carry.
fn xml(o: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => o.push('\u{fffd}'),
            c => o.push(c),
        }
    }
}
/// The pieces of a run: text, tabs and line breaks.
fn run_content(o: &mut String, s: &str) {
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            o.push_str("<w:br/>");
        }
        for (j, t) in line.split('\t').enumerate() {
            if j > 0 {
                o.push_str("<w:tab/>");
            }
            if !t.is_empty() {
                o.push_str("<w:t xml:space=\"preserve\">");
                xml(o, t);
                o.push_str("</w:t>");
            }
        }
    }
}

/// The colour of the quotes and of the last headings.
const QUIET: u32 = 0x59_5959;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const WML: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// Looks of the lines across that go with them.
const MAX_RULES: usize = 500;
#[derive(Default)]
struct Docx {
    body: String,
    links: Vec<String>,
    /// Languages of the code, each with its style.
    languages: Vec<String>,
    /// What the tags of the lines across say of their look, each with its style.
    rules: Vec<String>,
    /// Lists seen: id → (ordered, first number) of each level.
    lists: BTreeMap<u32, [(bool, u32); 9]>,
    pictures: Vec<Picture>,
}
/// A picture that comes inside a page, with the points it takes.
struct Picture {
    data: Vec<u8>,
    kind: &'static str,
    alt: String,
    size: (f64, f64),
}
impl Docx {
    fn picture(&mut self, i: usize) {
        let Some(p) = self.pictures.get(i) else { return };
        let emu = |v: f64| (v * 12_700.).round().max(1.) as i64;
        let (w, h, n, alt) = (emu(p.size.0), emu(p.size.1), i + 1, escape(&p.alt));
        let _ = write!(self.body, "<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:docPr id=\"{n}\" name=\"Image {n}\" descr=\"{alt}\"/><a:graphic xmlns:a=\"{DML}/main\"><a:graphicData uri=\"{DML}/picture\"><pic:pic xmlns:pic=\"{DML}/picture\"><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Image {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdP{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>");
    }
    /// `usual` is what the text is seen with if nothing else is said.
    fn runs(&mut self, v: &[Run], bold: bool, usual: &Letters) {
        let mut last: Option<&crate::ruby::HtmlRuby> = None;
        let mut ends = "";
        for r in v {
            let over = crate::ruby::known(&r.ruby);
            let goes_on = matches!((last, over), (Some(a), Some(b)) if a.id == b.id);
            if !goes_on && last.is_some() {
                self.body.push_str(ends);
            }
            let link = r.link.as_ref().filter(|l| !r.raw && is_safe_link(l));
            if let Some(l) = link.filter(|_| !goes_on) {
                match l.strip_prefix('#') {
                    Some(a) => {
                        let _ = write!(self.body, "<w:hyperlink w:anchor=\"{}\">", escape(a));
                    }
                    None => {
                        let i = self.links.iter().rposition(|x| x == l).unwrap_or_else(|| {
                            self.links.push(l.clone());
                            self.links.len() - 1
                        });
                        let _ = write!(self.body, "<w:hyperlink r:id=\"rIdL{i}\">");
                    }
                }
            }
            if let Some(r) = over.filter(|_| !goes_on) {
                self.body.push_str("<w:r>");
                self.body.push_str(&r.word(usual.size.unwrap_or(11.)).0);
                // It goes in its link.
                ends = if link.is_some() { "</w:rubyBase></w:ruby></w:r></w:hyperlink>" } else { "</w:rubyBase></w:ruby></w:r>" };
            }
            last = over.map(|r| &**r);
            let o = &mut self.body;
            o.push_str("<w:r>");
            let mut p = String::new();
            if link.is_some() {
                p.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
            }
            if r.code || r.raw {
                let _ = write!(p, "<w:rFonts w:ascii=\"{MONO}\" w:hAnsi=\"{MONO}\" w:cs=\"{MONO}\"/>");
            } else if let Some(f) = r.look.font.as_deref().filter(|f| usual.font.as_deref() != Some(f)).map(escape) {
                let _ = write!(p, "<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:cs=\"{f}\"/>");
            }
            for (on, x) in [((r.bold || bold) && !r.look.light, "<w:b/>"), (r.look.light, "<w:b w:val=\"0\"/>"), (r.italic, "<w:i/>"), (r.strike, "<w:strike/>"), (r.code || r.raw, "<w:noProof/>")] {
                if on {
                    p.push_str(x);
                }
            }
            if r.raw {
                let _ = write!(p, "<w:color w:val=\"{RAW:06X}\"/>");
            } else if let Some(c) = r.look.color.filter(|c| *c != usual.color.unwrap_or(0)) {
                let _ = write!(p, "<w:color w:val=\"{c:06X}\"/>");
            }
            if let Some(s) = r.look.size.filter(|s| usual.size != Some(*s)) {
                let _ = write!(p, "<w:sz w:val=\"{}\"/>", (s * 2.).round() as i32);
            }
            if r.underline {
                p.push_str("<w:u w:val=\"single\"/>");
            }
            if let Some(c) = r.look.fill {
                let _ = write!(p, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c:06X}\"/>");
            }
            if r.position != 0 {
                let _ = write!(p, "<w:vertAlign w:val=\"{}\"/>", if r.position > 0 { "superscript" } else { "subscript" });
            }
            if !p.is_empty() {
                let _ = write!(o, "<w:rPr>{p}</w:rPr>");
            }
            if r.picture > 0 {
                self.picture(r.picture - 1);
            } else {
                run_content(o, &r.text);
            }
            let o = &mut self.body;
            o.push_str("</w:r>");
            if link.is_some() && over.is_none() {
                o.push_str("</w:hyperlink>");
            }
        }
        if last.is_some() {
            self.body.push_str(ends);
        }
    }
    fn para(&mut self, p: &Para) {
        let mut x = String::new();
        let style = match &p.kind {
            Kind::Heading(n) => format!("Heading{}", (*n).clamp(1, 6)),
            Kind::Code(l) if l.is_empty() => "SourceCode".into(),
            Kind::Code(l) => {
                if !self.languages.contains(l) {
                    self.languages.push(l.clone());
                }
                format!("SourceCode-{}", escape(l))
            }
            Kind::Raw => "SourceMarkup".into(),
            // A page with so many different ones is not of a person.
            Kind::Rule(l) if l.is_empty() || self.rules.len() >= MAX_RULES && !self.rules.contains(l) => "HorizontalRule".into(),
            Kind::Rule(l) => {
                if !self.rules.contains(l) {
                    self.rules.push(l.clone());
                }
                format!("HorizontalRule-{}", escape(l))
            }
            Kind::Caption(below) => if *below { "TableCaptionBelow" } else { "TableCaption" }.into(),
            Kind::Normal if p.item.is_some() || p.inside > 0 => "ListParagraph".into(),
            Kind::Normal if p.quote > 0 => "Quote".into(),
            Kind::Normal => String::new(),
        };
        if !style.is_empty() {
            let _ = write!(x, "<w:pStyle w:val=\"{style}\"/>");
        }
        if let Some(i) = p.item {
            let l = i.level.min(MAX_LEVEL);
            let e = self.lists.entry(i.list).or_insert([(false, 0); 9]);
            if e[l as usize].1 == 0 {
                e[l as usize] = (i.ordered, i.number.max(1));
            }
            let _ = write!(x, "<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{}\"/></w:numPr>", i.list);
        }
        if let Some(c) = p.fill {
            let _ = write!(x, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c:06X}\"/>");
        }
        if p.rtl {
            x.push_str("<w:bidi/>");
        }
        // The depth of quotes and lists is told by the indents, on the right and on the left.
        let (quote, inside) = (p.quote.min(MAX_LEVEL) as u32 * 360, p.inside.min(MAX_LEVEL + 1) as u32 * 720);
        if quote > 0 || inside > 0 {
            let left = if p.item.is_some() { String::new() } else { format!(" w:left=\"{}\"", inside.max(quote)) };
            let _ = write!(x, "<w:ind{left} w:right=\"{quote}\"/>");
        }
        // Those of a title are in the middle by their style.
        let title = matches!(p.kind, Kind::Caption(_));
        if let Some(a) = jc(p.align).or(title.then_some("left")).filter(|a| !title || *a != "center") {
            let _ = write!(x, "<w:jc w:val=\"{a}\"/>");
        }
        self.body.push_str("<w:p>");
        if !x.is_empty() {
            let _ = write!(self.body, "<w:pPr>{x}</w:pPr>");
        }
        self.runs(&p.runs, false, &Letters::usual(&p.kind, style == "Quote"));
        self.body.push_str("</w:p>");
    }
    fn table(&mut self, rows: &[Vec<Cell>], quote: u8, float: Option<crate::html::HtmlFloat>, rtl: bool, web: Option<&str>) {
        // Cells that go on from the row above: column → rows left and columns it takes.
        let mut open: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        // First, where each one starts, to know how many columns there are.
        let mut grid: Vec<Vec<(usize, Option<&Cell>, usize)>> = vec![];
        for r in rows {
            let mut line = vec![];
            let mut next: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
            let mut col = 0;
            let mut cells = r.iter();
            loop {
                if let Some((left, w)) = open.remove(&col) {
                    line.push((col, None, w));
                    if left > 1 {
                        next.insert(col, (left - 1, w));
                    }
                    col += w;
                    continue;
                }
                let Some(c) = cells.next() else {
                    // Those further to the right, past a gap.
                    match open.keys().next().copied().filter(|k| *k > col) {
                        Some(k) => {
                            line.push((col, Some(&EMPTY), k - col));
                            col = k;
                            continue;
                        }
                        None => break,
                    }
                };
                let until = open.keys().next().copied().filter(|k| *k > col).unwrap_or(usize::MAX);
                let w = c.cols.clamp(1, MAX_COLS).min(until - col);
                line.push((col, Some(c), w));
                if c.rows > 1 {
                    next.insert(col, (c.rows - 1, w));
                }
                col += w;
            }
            open = next;
            grid.push(line);
        }
        let total = grid.iter().filter_map(|l| l.last()).map(|c| c.0 + c.2).max().unwrap_or(0).max(1);
        let columns = total.min(MAX_COLS * 4);
        let mut width = 9000 / columns;
        let told = web.map_or(String::new(), |w| {
            let mut o = String::new();
            xml(&mut o, w);
            let o = o.replace('"', "&quot;").replace('\t', "&#9;").replace('\n', "&#10;").replace('\r', "&#13;");
            format!(" xmlns:ro=\"{}\" ro:html=\"{o}\"", ooxml::chart::ODF_URI)
        });
        let _ = write!(self.body, "<w:tbl><w:tblPr{told}>");
        let columns_way = if rtl { "<w:bidiVisual/>" } else { "" };
        if let Some(f) = float {
            let mut longest = vec![0; columns];
            for (k, c, _) in grid.iter().flatten().filter(|c| c.2 == 1) {
                if let (Some(l), Some(c)) = (longest.get_mut(*k), c) {
                    *l = c.runs.iter().map(|r| r.text.chars().take(100).count()).sum::<usize>().max(*l);
                }
            }
            width = ((f.wide(480., longest.into_iter()) * 20.) as usize / columns).max(1);
            let _ = write!(self.body, "{}{columns_way}<w:tblW w:w=\"{}\" w:type=\"dxa\"/>", f.place(), width * columns);
        } else {
            let _ = write!(self.body, "{columns_way}<w:tblW w:w=\"5000\" w:type=\"pct\"/>");
        }
        if web.is_none_or(|w| Told::of(w).drawn) {
            self.body.push_str("<w:tblBorders>");
            for s in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                let _ = write!(self.body, "<w:{s} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"A6A6A6\"/>");
            }
            self.body.push_str("</w:tblBorders>");
        }
        self.body.push_str("</w:tblPr><w:tblGrid>");
        for _ in 0..total {
            let _ = write!(self.body, "<w:gridCol w:w=\"{width}\"/>");
        }
        self.body.push_str("</w:tblGrid>");
        for line in grid {
            self.body.push_str("<w:tr>");
            if line.iter().any(|c| c.1.is_some_and(|c| c.header)) && line.iter().all(|c| c.1.is_none_or(|c| c.header)) {
                self.body.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            let end = line.last().map_or(0, |c| c.0 + c.2);
            for (_, c, w) in line.iter().copied().chain((end < total).then_some((end, Some(&EMPTY), total - end))) {
                let _ = write!(self.body, "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>", width * w);
                if w > 1 {
                    let _ = write!(self.body, "<w:gridSpan w:val=\"{w}\"/>");
                }
                match c {
                    None => self.body.push_str("<w:vMerge/>"),
                    Some(c) if c.rows > 1 => self.body.push_str("<w:vMerge w:val=\"restart\"/>"),
                    _ => {}
                }
                if let Some(c) = c.and_then(|c| c.fill) {
                    let _ = write!(self.body, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c:06X}\"/>");
                }
                self.body.push_str("</w:tcPr><w:p><w:pPr>");
                self.body.push_str(if c.is_some_and(|c| c.rtl) { "<w:bidi/>" } else { "" });
                self.body.push_str("<w:spacing w:after=\"0\"/>");
                if quote > 0 {
                    let _ = write!(self.body, "<w:ind w:right=\"{}\"/>", quote.min(MAX_LEVEL) as u32 * 360);
                }
                if let Some(a) = c.and_then(|c| jc(c.align)) {
                    let _ = write!(self.body, "<w:jc w:val=\"{a}\"/>");
                }
                self.body.push_str("</w:pPr>");
                if let Some(c) = c {
                    self.runs(&c.runs, c.header, &Letters::usual(&Kind::Normal, false));
                }
                self.body.push_str("</w:p></w:tc>");
            }
            self.body.push_str("</w:tr>");
        }
        self.body.push_str("</w:tbl>");
    }
}
const MAX_COLS: usize = 63;
static EMPTY: Cell = Cell { runs: vec![], header: false, align: Align::Left, rtl: false, cols: 1, rows: 1, fill: None };

fn jc(a: Align) -> Option<&'static str> {
    match a {
        Align::Left => None,
        Align::Center => Some("center"),
        Align::Right => Some("right"),
        a => Some(a.word()),
    }
}

/// `body` in a package with the styles of the module.
fn package(d: Docx, defaults: &str) -> Result<Vec<u8>, String> {
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const T: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    const P: &str = "http://schemas.openxmlformats.org/package/2006";
    let mut styles = format!("{X}<w:styles xmlns:w=\"{WML}\"><w:docDefaults>{defaults}</w:docDefaults>{STYLES}");
    for l in &d.languages {
        let l = escape(l);
        let _ = write!(styles, "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"SourceCode-{l}\"><w:name w:val=\"Source Code {l}\"/><w:basedOn w:val=\"SourceCode\"/></w:style>");
    }
    for (i, l) in d.rules.iter().enumerate() {
        let _ = write!(styles, "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"HorizontalRule-{}\"><w:name w:val=\"Horizontal Rule {}\"/><w:basedOn w:val=\"HorizontalRule\"/></w:style>", escape(l), i + 1);
    }
    styles.push_str("</w:styles>");
    let mut rels = format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/numbering\" Target=\"numbering.xml\"/><Relationship Id=\"rId3\" Type=\"{REL}/settings\" Target=\"settings.xml\"/>");
    for (i, l) in d.links.iter().enumerate() {
        let _ = write!(rels, "<Relationship Id=\"rIdL{i}\" Type=\"{REL}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", escape(l));
    }
    for (i, p) in d.pictures.iter().enumerate() {
        let _ = write!(rels, "<Relationship Id=\"rIdP{0}\" Type=\"{REL}/image\" Target=\"media/image{0}.{1}\"/>", i + 1, p.kind);
    }
    rels.push_str("</Relationships>");
    let mut num = format!("{X}<w:numbering xmlns:w=\"{WML}\">");
    for (id, levels) in &d.lists {
        let _ = write!(num, "<w:abstractNum w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
        for (l, (ordered, first)) in levels.iter().enumerate() {
            let (kind, text) = if *ordered { ("decimal", format!("%{}.", l + 1)) } else { ("bullet", ["•", "◦", "▪"][l % 3].to_string()) };
            let _ = write!(num, "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{kind}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", (*first).max(1), (l + 1) * 720);
        }
        num.push_str("</w:abstractNum>");
    }
    for id in d.lists.keys() {
        let _ = write!(num, "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{id}\"/></w:num>");
    }
    num.push_str("</w:numbering>");
    let body = if d.body.is_empty() || d.body.ends_with("</w:tbl>") { "<w:p/>" } else { "" };
    let paper = ooxml::paper::usual_twips();
    let document = format!(
        "{X}<w:document xmlns:w=\"{WML}\" xmlns:r=\"{REL}\" xmlns:wp=\"{DML}/wordprocessingDrawing\"><w:body>{}{body}<w:sectPr><w:pgSz w:w=\"{}\" w:h=\"{}\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
        d.body,
        paper.0,
        paper.1,
    );
    let mut q = Package::new(&[]);
    let mut kinds: Vec<&str> = d.pictures.iter().map(|p| p.kind).collect();
    kinds.light_sort();
    kinds.dedup();
    let kinds: String = kinds.iter().map(|k| format!("<Default Extension=\"{k}\" ContentType=\"image/{k}\"/>")).collect();
    let types = format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{kinds}<Override PartName=\"/word/document.xml\" ContentType=\"{T}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{T}.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"{T}.settings+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"{T}.numbering+xml\"/></Types>");
    let root = format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/></Relationships>");
    for (n, x) in [("[Content_Types].xml", types), ("_rels/.rels", root), ("word/_rels/document.xml.rels", rels), ("word/document.xml", document), ("word/styles.xml", styles), ("word/numbering.xml", num), ("word/settings.xml", crate::blank::settings())] {
        if !is_readable(x.as_bytes()) {
            return Err(TOO_LARGE.into());
        }
        q.set(n, x.into_bytes());
    }
    for (i, p) in d.pictures.into_iter().enumerate() {
        q.set(&format!("word/media/image{}.{}", i + 1, p.kind), p.data);
    }
    q.write().map_err(|e| e.to_string())
}
const TOO_LARGE: &str = "El archivo de texto es demasiado grande para abrirlo aquí.";
/// Whether the part has no more elements and attributes than are read: a table of a few letters
/// has more than a hundred.
fn is_readable(x: &[u8]) -> bool {
    use ooxml::xml::MAX_NODES;
    // None takes less than four letters.
    x.len() / 4 < MAX_NODES || x.windows(2).filter(|w| w[0] == b'<' && w[1] != b'/' || w == b"=\"").count() < MAX_NODES
}

fn defaults(font: &str, size: u32, paragraph: &str) -> String {
    format!("<w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:eastAsia=\"{font}\" w:cs=\"{font}\"/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{paragraph}</w:pPr></w:pPrDefault>")
}

/// The text of a web page.
pub(crate) fn web_text(b: &[u8]) -> String {
    web::decode(b)
}

/// The file as a DOCX, and what will be lost if it is saved in its own format.
pub fn to_docx(b: &[u8], f: Format) -> Result<(Vec<u8>, Vec<String>), String> {
    if b.len() > MAX {
        return Err(TOO_LARGE.into());
    }
    let s = if f == Format::Html { web::decode(b) } else { decode(b) };
    let mut d = Docx::default();
    let mut warnings = vec![];
    let format = match f {
        Format::Text => {
            // Each line is a paragraph; the last break only ends the last line.
            let s = s.strip_suffix('\n').map_or(s.as_str(), |s| s.strip_suffix('\r').unwrap_or(s));
            d.body.reserve(s.len() + s.len() / 2);
            for l in lines(s) {
                d.body.push_str("<w:p>");
                if !l.is_empty() {
                    d.body.push_str("<w:r>");
                    for (i, page) in l.split('\u{c}').enumerate() {
                        if i > 0 {
                            d.body.push_str("<w:br w:type=\"page\"/>");
                        }
                        run_content(&mut d.body, page);
                    }
                    d.body.push_str("</w:r>");
                }
                d.body.push_str("</w:p>");
            }
            defaults(MONO, 20, "<w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>")
        }
        _ => {
            let nodes = if f == Format::Markdown { markdown::read(&s) } else { web::read(&s, &mut warnings, &mut d.pictures) };
            for n in &nodes {
                match n {
                    Node::Para(p) => d.para(p),
                    Node::Table(t, quote, float, lines) => d.table(t, *quote, *float, lines.rtl, lines.web.as_deref()),
                }
            }
            defaults("Calibri", 22, "<w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/>")
        }
    };
    Ok((package(d, &format)?, warnings))
}
/// Lines with any of the three line breaks.
fn lines(s: &str) -> impl Iterator<Item = &str> {
    s.split('\n').flat_map(|l| l.strip_suffix('\r').unwrap_or(l).split('\r'))
}

// ---------- From the document ----------

fn deleted(t: &crate::Run) -> bool {
    t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}

struct Reader<'a> {
    f: Format,
    lost: Lost,
    d: &'a Document,
    room: carried::Room,
    /// Image maps so far: each has a name.
    maps: usize,
    /// The text of the boxes and shapes of the paragraph, that goes after it.
    after: Vec<Node>,
    depth: usize,
    /// Tables around what is being read.
    cells: usize,
}
impl Reader<'_> {
    /// What some letters have that is not what they are usually seen with.
    fn letters(&self, c: &crate::PropC, kind: &Kind, usual: &Letters) -> Letters {
        if self.f != Format::Html {
            return Letters::default();
        }
        let code = c.font.contains("Mono") || c.font.starts_with("Courier") || c.font.starts_with("Consolas");
        Letters {
            // The black that is said where it is already so says nothing.
            color: c.color.filter(|x| *x != 0).or(usual.color.is_some().then_some(0)).filter(|x| Some(*x) != usual.color && c.link.is_none()),
            fill: c.background,
            font: (usual.font.as_deref() != Some(&*c.font) && !code).then(|| c.font.to_string()),
            size: usual.size.is_none_or(|s| (c.size - s).abs() > 0.05).then_some(c.size),
            light: !c.bold && matches!(kind, Kind::Heading(_)),
            ..Default::default()
        }
    }
    fn runs(&mut self, p: &Paragraph, kind: &Kind, quote: bool) -> Vec<Run> {
        let mut v = vec![];
        let usual = Letters::usual(kind, quote);
        let whole = matches!(kind, Kind::Code(_) | Kind::Raw);
        // The colour of the paragraph (that of its style) is not a format of its own.
        let own = p.end.color;
        for t in p.chunks.iter().filter(|t| !deleted(t)) {
            let c = &t.prop;
            let mono = c.font.contains("Mono") || c.font.starts_with("Courier") || c.font.starts_with("Consolas");
            let raw = !whole && mono && c.color == Some(RAW);
            let text = match &t.content {
                RunContent::Text(x) => x.clone(),
                RunContent::Tab => "\t".into(),
                RunContent::LineBreak => "\n".into(),
                RunContent::PageBreak | RunContent::ColumnBreak => {
                    if self.f == Format::Text && matches!(t.content, RunContent::PageBreak) {
                        "\u{c}".into()
                    } else {
                        self.lost.layout = true;
                        continue;
                    }
                }
                RunContent::Note(i) => {
                    self.lost.notes = true;
                    self.d.notes.get(*i).map(|n| format!("[{}]", n.mark)).unwrap_or_default()
                }
                RunContent::Equation(e) => {
                    self.lost.equations = true;
                    e.text()
                }
                RunContent::Object(o) => {
                    let link = c.link.as_ref().map(|l| l.to_string());
                    for r in self.object(o) {
                        push(&mut v, Run { link: link.clone(), ..r });
                    }
                    continue;
                }
                RunContent::Gone(_) => continue,
                RunContent::Field(x) => crate::export::field(x, t, &self.d.field_data),
                RunContent::PageNum | RunContent::PageCount => {
                    self.lost.layout = true;
                    continue;
                }
            };
            let heading = matches!(kind, Kind::Heading(_));
            self.lost.format |= self.f != Format::Html && (c.ruby.is_some() && self.f == Format::Markdown || c.overline.is_some() || c.caps || c.small_caps || c.fx != Default::default() || c.hidden || c.background.is_some() || c.color != own && c.link.is_none() && !raw);
            push(
                &mut v,
                Run {
                    text,
                    bold: c.bold && !heading && !whole,
                    italic: c.italic && !whole,
                    underline: c.underline.is_some() && c.link.is_none() && !whole,
                    strike: (c.strike || c.double_strike) && !whole,
                    code: mono && !raw && !whole,
                    raw,
                    position: c.position,
                    link: c.link.as_ref().map(|l| l.to_string()),
                    // Its size is said when it is not half of the text.
                    ruby: c.ruby.as_ref().map(|r| crate::ruby::HtmlRuby { size: Some(r.prop.size).filter(|s| (s - c.size / 2.).abs() > 0.3), ..(&**r).into() }.into()),
                    picture: 0,
                    look: if raw || whole { Letters::default() } else { self.letters(c, kind, &usual) },
                },
            );
        }
        v
    }
    /// What an object leaves in the line; the text it has inside goes after the paragraph.
    fn object(&mut self, o: &crate::Object) -> Vec<Run> {
        let mut v = vec![];
        let c = carried::of(o);
        self.lost.shapes |= c.drawn;
        let mut alt = (!o.alt.trim().is_empty()).then_some(o.alt.as_str());
        for p in &c.pieces {
            match p {
                Piece::Picture(p) => {
                    match (self.f == Format::Html).then(|| self.room.tag(p, alt.unwrap_or(""))).flatten() {
                        Some(tag) => {
                            self.lost.touched |= c.touched;
                            let tag = carried::mapped(tag, o, &c, &mut self.maps);
                            v.push(Run { text: tag, raw: true, ..Default::default() });
                            alt = None;
                        }
                        None => self.lost.images = true,
                    }
                }
                Piece::Words(s) => self.after.extend(s.lines().map(|l| Node::Para(Para { runs: vec![Run { text: l.into(), ..Default::default() }], ..Default::default() }))),
                Piece::Text(b) if self.depth < carried::MAX_DEPTH => {
                    let mut before = std::mem::take(&mut self.after);
                    self.depth += 1;
                    self.blocks(b, &mut before);
                    self.depth -= 1;
                    self.after = before;
                }
                Piece::Text(_) => self.lost.shapes = true,
            }
        }
        if let Some(a) = alt {
            v.push(Run { text: carried::described(a), ..Default::default() });
        }
        v
    }
    fn para(&mut self, p: &Paragraph) -> Para {
        // The style is told by its look: a renamed or copied one is as good.
        let mono = |c: &crate::PropC| c.font.contains("Mono") || c.font.starts_with("Courier") || c.font.starts_with("Consolas");
        let lang = p.prop.style.strip_prefix("SourceCode");
        let kind = match p.prop.outline {
            _ if lang.is_some() && mono(&p.end) => Kind::Code(lang.and_then(|l| l.strip_prefix('-')).unwrap_or("").into()),
            _ if p.prop.style == "SourceMarkup" => Kind::Raw,
            _ if p.prop.style.starts_with("HorizontalRule") && p.chunks.is_empty() || crate::unsaid::is_rule(p) => Kind::Rule(p.prop.style.strip_prefix("HorizontalRule-").unwrap_or("").into()),
            None if p.prop.style.starts_with("TableCaption") && self.f == Format::Html => Kind::Caption(p.prop.style == "TableCaptionBelow"),
            Some(n) if n < 6 => Kind::Heading(n + 1),
            _ => Kind::Normal,
        };
        let steps = |v: f32, step: f32| (v / step).round().clamp(0., 9.) as u8;
        let item = p.prop.num.zip(p.list_mark()).map(|((list, level), m)| {
            let mark = m.text.trim();
            let digits: String = mark.trim_end_matches(['.', ')']).rsplit(['.', '(']).next().unwrap_or("").to_string();
            let ordered = mark.chars().any(char::is_alphanumeric) && mark != "o";
            self.lost.lists |= ordered && digits.parse::<u32>().is_err();
            Item { list: list.unsigned_abs() as u32, ordered, level: level.min(8) as u8, number: digits.parse().unwrap_or(1) }
        });
        let inside = if item.is_some() || p.prop.right > 0. && p.prop.left <= p.prop.right { 0 } else { steps(p.prop.left, 36.) };
        self.lost.format |= self.f != Format::Html && p.prop.background.is_some() && !matches!(kind, Kind::Code(_));
        let quote = steps(p.prop.right, 18.);
        // What a quote is seen with is that of its style, that lists, headings and cells do not have.
        let runs = self.runs(p, &kind, quote > 0 && inside == 0 && item.is_none() && self.cells == 0);
        let fill = p.prop.background.map(|c| c & 0xFF_FFFF).filter(|_| self.f == Format::Html && !matches!(kind, Kind::Code(_) | Kind::Raw | Kind::Rule(_)));
        Para { kind, quote, inside, item, align: p.prop.align, rtl: p.prop.rtl && self.f == Format::Html, fill, runs }
    }
    fn blocks(&mut self, b: &[Block], o: &mut Vec<Node>) {
        for b in b.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => {
                    let p = self.para(p);
                    let after = std::mem::take(&mut self.after);
                    let (quote, inside) = (p.quote, p.item.map_or(p.inside, |i| i.level + 1));
                    // One that only holds the shape leaves no empty line.
                    if after.is_empty() || !p.runs.is_empty() || p.item.is_some() {
                        o.push(Node::Para(p));
                    }
                    o.extend(after.into_iter().map(|n| match n {
                        Node::Para(x) if x.item.is_none() => Node::Para(Para { quote: x.quote.max(quote), inside: x.inside.max(inside), ..x }),
                        n => n,
                    }));
                }
                Block::Table(t) => {
                    let n = self.table(t);
                    o.push(n);
                }
            }
        }
    }
    fn table(&mut self, t: &crate::Table) -> Node {
        let rows: Vec<&crate::Row> = t.rows.iter().filter(|r| !r.deleted).collect();
        let starts: Vec<Vec<usize>> = rows
            .iter()
            .map(|r| {
                r.cells
                    .iter()
                    .scan(r.before, |k, c| {
                        let s = *k;
                        *k += c.columns.max(1);
                        Some(s)
                    })
                    .collect()
            })
            .collect();
        let goes_on = |r: usize, col: usize| rows.get(r).and_then(|x| starts[r].binary_search(&col).ok().map(|i| x.cells[i].union == UnionV::Continue)).unwrap_or(false);
        let mut quote = 0;
        let mut out = vec![];
        for (r, row) in rows.iter().enumerate() {
            let mut line: Vec<Cell> = vec![];
            if row.before > 0 {
                line.push(Cell { cols: row.before, rows: 1, ..Default::default() });
            }
            for (i, c) in row.cells.iter().enumerate() {
                let covered = c.union == UnionV::Continue && r > 0;
                let span = if c.union == UnionV::Start { 1 + (r + 1..rows.len()).take_while(|k| goes_on(*k, starts[r][i])).count() } else { 1 };
                let mut x = Cell { cols: c.columns.max(1), rows: if covered { 0 } else { span }, ..Default::default() };
                let mut inner = vec![];
                self.cells += 1;
                self.blocks(&c.blocks, &mut inner);
                self.cells -= 1;
                self.lost.format |= c.background.is_some() && self.f != Format::Html;
                x.fill = c.background;
                for (k, n) in inner.into_iter().enumerate() {
                    if k > 0 {
                        push(&mut x.runs, Run { text: "\n".into(), ..Default::default() });
                    }
                    match n {
                        Node::Para(p) => {
                            if k == 0 {
                                (x.align, x.rtl, quote) = (p.align, p.rtl, p.quote);
                                // There are no paragraphs in a cell of a page: it is behind all of it.
                                x.fill = x.fill.or(p.fill);
                            }
                            p.runs.into_iter().for_each(|r| push(&mut x.runs, r));
                        }
                        // A table inside a cell: its text.
                        Node::Table(t, ..) => {
                            self.lost.merged = true;
                            for r in t.iter().flatten().flat_map(|c| c.runs.iter().cloned().chain([Run { text: " ".into(), ..Default::default() }])) {
                                push(&mut x.runs, r);
                            }
                        }
                    }
                }
                x.header = row.header;
                if row.header {
                    x.runs.iter_mut().for_each(|r| {
                        r.look.light = !std::mem::take(&mut r.bold) && self.f == Format::Html && !r.raw;
                    });
                }
                line.push(x);
            }
            out.push(line);
        }
        self.lost.format |= t.float.is_some() && self.f != Format::Html;
        Node::Table(out, quote, t.float.as_ref().and_then(|f| f.side(t.grid.iter().sum())), Lines { drawn: crate::unsaid::has_lines(t), rtl: t.rows.iter().any(|r| r.rtl) && self.f == Format::Html, other: self.d.of_page && crate::unsaid::has_other_lines(t), web: t.web.clone().filter(|_| self.f == Format::Html) })
    }
}

/// The document in the format of the file it came from (`before`), with its encoding and line
/// breaks, and what is lost.
pub fn from_document(d: &Document, f: Format, before: Option<&[u8]>, title: &str) -> (Vec<u8>, Vec<String>) {
    let joined = crate::typography::without_drop_caps(d);
    let d = joined.as_ref().unwrap_or(d);
    let mut r = Reader { f, lost: Lost::default(), d, room: Default::default(), maps: 0, after: vec![], depth: 0, cells: 0 };
    let before = before.filter(|b| b.len() <= MAX);
    let (enc, old) = match before {
        // A page in an old encoding goes to UTF-8, and its head says so.
        Some(b) if f == Format::Html => (if encoding(b) == Encoding::Windows1252 { Encoding::Utf8 { bom: false } } else { encoding(b) }, web::decode(b)),
        Some(b) => (encoding(b), decode(b)),
        None => (Encoding::Utf8 { bom: false }, String::new()),
    };
    if f == Format::Html && before.is_some() {
        r.room = carried::Room::of_page(&old);
    }
    let mut nodes = vec![];
    for s in &d.sections {
        r.blocks(&s.blocks, &mut nodes);
        r.lost.layout |= s.columns > 1 || s.headers.iter().chain(&s.footers).flatten().any(|b| !b.is_empty());
    }
    r.lost.notes |= !d.comments.is_empty();
    if !d.notes.is_empty() {
        nodes.push(Node::Para(Para { kind: if f == Format::Text { Kind::Normal } else { Kind::Rule(String::new()) }, ..Default::default() }));
        for n in &d.notes {
            let at = nodes.len();
            r.blocks(&n.blocks, &mut nodes);
            if let Some(Node::Para(p)) = nodes.get_mut(at) {
                p.runs.insert(0, Run { text: format!("[{}] ", n.mark), ..Default::default() });
            }
        }
    }
    let mut lost = r.lost;
    lost.looks = f == Format::Html && crate::unsaid::by_a_page(d, before.is_some());
    let s = match f {
        Format::Text => text(&nodes, &mut lost),
        Format::Markdown => markdown::write(&nodes, &mut lost),
        Format::Html => {
            let (s, lines) = web::write(&nodes, &old, title, crate::unsaid::grid(d));
            lost.looks |= lines;
            s
        }
    };
    let mut warnings = lost.warnings(f == Format::Text, d.has_hidden_sections());
    // The last line ends as it did.
    let mut s = s;
    let ends = before.is_none() || old.ends_with(['\n', '\r']);
    while s.ends_with('\n') && (f != Format::Text || !ends) {
        s.pop();
        if f == Format::Text {
            break;
        }
    }
    if ends && f != Format::Text && !s.is_empty() {
        s.push('\n');
    }
    let br = line_break(&old);
    let s = if br == "\n" { s } else { s.replace('\n', br) };
    let b = encode(&s, enc).unwrap_or_else(|| {
        warnings.push("tiene caracteres que no existen en la codificación que tenía: se guarda en UTF-8".into());
        s.into_bytes()
    });
    (b, warnings)
}

/// One paragraph per line; what is not text goes in `lost`.
fn text(v: &[Node], lost: &mut Lost) -> String {
    let mut o = String::new();
    let plain = |r: &[Run], lost: &mut Lost| -> String {
        lost.format |= r.iter().any(|r| r.bold || r.italic || r.underline || r.strike || r.position != 0 || r.link.is_some() || r.ruby.is_some());
        r.iter().map(|r| r.text.as_str()).collect()
    };
    for n in v {
        match n {
            Node::Para(p) => {
                lost.format |= p.align != Align::Left || matches!(p.kind, Kind::Heading(_));
                if let Some(i) = p.item {
                    lost.format = true;
                    let _ = write!(o, "{}{} ", "  ".repeat(i.level as usize), if i.ordered { format!("{}.", i.number) } else { "-".into() });
                }
                o.push_str(&plain(&p.runs, lost));
                o.push('\n');
            }
            Node::Table(t, ..) => {
                lost.format = true;
                for r in t {
                    let cells: Vec<String> = r.iter().map(|c| plain(&c.runs, lost).replace('\n', " ")).collect();
                    o.push_str(&cells.join("\t"));
                    o.push('\n');
                }
            }
        }
    }
    o
}
