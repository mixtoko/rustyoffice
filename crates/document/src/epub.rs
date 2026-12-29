//! EPUB 3: reflowable XHTML split at the main headings (or page breaks), a navigation
//! document with the headings, a style sheet made from the paragraph styles, the images with
//! their alternative text, the equations in MathML and the notes at the end of each chapter, with a link back.
use crate::carried::Piece;
use crate::export::escape;
use crate::*;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

/// No more chapters than this: the rest goes on in the last one.
const MAX_CHAPTERS: usize = 2000;
/// Tables and boxes inside one another.
const MAX_DEPTH: usize = 12;
/// Navigation entries.
const MAX_NAV: usize = 20_000;

#[derive(Clone, Debug, Default)]
pub struct EpubOptions {
    /// When empty, the document's own, or else the file name.
    pub title: String,
    pub author: String,
    /// It does not say who wrote it, whatever the document says.
    pub nobody: bool,
    /// Language tag when the text does not say one, such as `es-ES`.
    pub lang: String,
    /// The first image is the cover, if the document starts with it.
    pub cover: bool,
    /// Seconds since 1970 (UTC), for the date and the modification time.
    pub modified: u64,
}

/// A font for the letters of a name, to go in the book.
pub struct BookFont {
    pub data: Vec<u8>,
    /// What the letters of the file are: a font with no bold of its own is told as it is, and the
    /// reader makes it thicker.
    pub bold: bool,
    pub italic: bool,
    /// It has all the weights.
    pub weights: bool,
}
/// A name of a font, and whether it is wanted in bold and italic.
type Wanted = (String, bool, bool);

struct Chapter {
    body: String,
    /// Notes referred to in it, in order.
    notes: Vec<usize>,
    /// First heading, for the navigation when there is none of level 1 to 3.
    title: String,
}
struct Image {
    name: String,
    media: &'static str,
    data: Arc<Vec<u8>>,
}
struct Writer<'a> {
    d: &'a Document,
    chapters: Vec<Chapter>,
    images: Vec<Image>,
    by_data: HashMap<usize, usize>,
    /// Class of each paragraph style and its rules.
    classes: BTreeMap<String, String>,
    by_style: HashMap<String, String>,
    /// Level (0 is the top), text, chapter and anchor.
    toc: Vec<(u8, String, usize, String)>,
    /// A page break was found: the next block starts a chapter.
    break_pending: bool,
    /// Width of the text of the first section, to give images a relative size.
    text_width: f32,
    depth: usize,
    /// Notes already written, so that a note that refers to itself stops.
    in_note: bool,
    /// The fonts something is written with.
    fonts: std::collections::BTreeSet<Wanted>,
}

/// Image format by its first bytes.
fn media_type(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(("image/png", "png"))
    } else if b.starts_with(&[0xFF, 0xD8]) {
        Some(("image/jpeg", "jpg"))
    } else if b.starts_with(b"GIF8") {
        Some(("image/gif", "gif"))
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        let head = std::str::from_utf8(&b[..b.len().min(512)]).unwrap_or("");
        (head.contains("<svg") && !head.contains("<script")).then_some(("image/svg+xml", "svg"))
    }
}

fn css_color(c: Color) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}
fn pt(x: f32) -> String {
    let v = (x * 10.).round() / 10.;
    if v == 0. { "0".into() } else { format!("{v}pt") }
}
/// A class name from a style name: letters and digits only.
fn class_name(style: &str) -> String {
    let s: String = style.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if s.is_empty() { "Normal".into() } else { s }
}
/// The name of a font, without what has a meaning in a style sheet.
fn bare(f: &str) -> String {
    f.replace(|c: char| matches!(c, '"' | '\'' | '&' | '\\' | ';' | '{' | '}' | '<' | '>') || c.is_control(), "")
}
/// Font family list, with a generic fallback.
fn family(f: &str) -> String {
    let f = bare(f);
    let generic = if ["Times", "Georgia", "Cambria", "Serif", "Garamond", "Book"].iter().any(|k| f.contains(k)) { "serif" } else if f.contains("Mono") || f.contains("Courier") { "monospace" } else { "sans-serif" };
    // Single quotes: it also goes in a `style` attribute.
    format!("'{f}', {generic}")
}

/// Year, month, day, hour, minute and second of a time in seconds since 1970.
fn civil(t: u64) -> [u64; 6] {
    let z = t / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    [yoe + era * 400 + (m <= 2) as u64, m, doy - (153 * mp + 2) / 5 + 1, t % 86_400 / 3600, t % 3600 / 60, t % 60]
}
/// A version 4 UUID made from the time and the content, without a random source.
fn uuid(d: &Document, op: &EpubOptions) -> String {
    let mut h = [0xcbf2_9ce4_8422_2325u64, 0x6c62_272e_07bb_0142u64];
    let mut add = |b: &[u8]| {
        for (k, s) in h.iter_mut().enumerate() {
            for x in b {
                *s = (*s ^ *x as u64 ^ k as u64).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    };
    add(&op.modified.to_le_bytes());
    add(op.title.as_bytes());
    add(&std::process::id().to_le_bytes());
    let mut n = 0usize;
    for s in &d.sections {
        paragraphs(&s.blocks, &mut |p| {
            if n < 200 {
                add(p.text().as_bytes());
                n += 1;
            }
        });
    }
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&h[0].to_le_bytes());
    b[8..].copy_from_slice(&h[1].to_le_bytes());
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    let x: String = b.iter().map(|v| format!("{v:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &x[..8], &x[8..12], &x[12..16], &x[16..20], &x[20..])
}

fn deleted(t: &Run) -> bool {
    t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}

impl Writer<'_> {
    fn chapter(&mut self) -> &mut Chapter {
        if self.chapters.is_empty() {
            self.chapters.push(Chapter { body: String::new(), notes: vec![], title: String::new() });
        }
        let n = self.chapters.len() - 1;
        &mut self.chapters[n]
    }
    /// Starts a chapter if the current one already has something.
    fn new_chapter(&mut self) {
        if self.chapters.last().is_some_and(|c| !c.body.is_empty()) && self.chapters.len() < MAX_CHAPTERS {
            self.chapters.push(Chapter { body: String::new(), notes: vec![], title: String::new() });
        }
    }
    fn class_of(&mut self, p: &Paragraph) -> String {
        let style = if p.prop.style.is_empty() { "Normal" } else { p.prop.style.as_str() };
        if let Some(c) = self.by_style.get(style) {
            return c.clone();
        }
        let mut name = class_name(style);
        while self.classes.contains_key(&name) {
            name.push('x');
        }
        // The rules of the style are those of its first paragraph: the mark and its first text.
        let c = p.chunks.iter().find(|t| matches!(t.content, RunContent::Text(_))).map_or(&p.end, |t| &t.prop);
        let mut r = format!("font-family: {}; font-size: {};", family(&c.font), pt(c.size));
        if c.bold {
            r += " font-weight: bold;";
        } else if p.prop.outline.is_some() {
            // Those of a book are bold if nobody says so.
            r += " font-weight: normal;";
        }
        if c.italic {
            r += " font-style: italic;";
        }
        if let Some(k) = c.color.filter(|k| *k != 0) {
            let _ = write!(r, " color: {};", css_color(k));
        }
        if c.caps {
            r += " text-transform: uppercase;";
        }
        if c.small_caps {
            r += " font-variant: small-caps;";
        }
        // Its sides are those where the text begins and ends.
        let rtl = p.prop.rtl;
        if rtl {
            r += " direction: rtl;";
        }
        let align = match p.prop.align {
            Align::Center => "center",
            Align::Left if rtl => "right",
            Align::Right if rtl => "left",
            Align::Right => "right",
            Align::Justified | Align::JustifiedAll | Align::JustifiedCenter => "justify",
            Align::Left => "left",
        };
        let _ = write!(r, " text-align: {align}; margin: {} {} {} {};", pt(p.prop.before), pt(if rtl { p.prop.left } else { p.prop.right }), pt(p.prop.after), pt(if rtl { p.prop.right } else { p.prop.left }));
        if p.prop.first_line != 0. && p.prop.num.is_none() {
            let _ = write!(r, " text-indent: {};", pt(p.prop.first_line));
        }
        if let LineRule::Multiple(m) = p.prop.line_spacing.as_multiple() {
            if m > 0. && (m - 1.).abs() > 0.01 {
                let _ = write!(r, " line-height: {:.2};", m * 1.15);
            }
        }
        self.classes.insert(name.clone(), r);
        self.by_style.insert(style.to_string(), name.clone());
        name
    }
    fn image(&mut self, data: &Arc<Vec<u8>>) -> Option<usize> {
        let k = Arc::as_ptr(data) as usize;
        if let Some(i) = self.by_data.get(&k) {
            return Some(*i);
        }
        let seen = ooxml::stand_in::of(data).and_then(|_| ooxml::stand_in::now(data));
        let data = seen.as_ref().unwrap_or(data);
        let (media, ext) = media_type(data)?;
        let i = self.images.len();
        self.images.push(Image { name: format!("images/image{}.{ext}", i + 1), media, data: data.clone() });
        self.by_data.insert(k, i);
        Some(i)
    }
    /// An image or a box of text in the line.
    fn object(&mut self, o: &Object, out: &mut String) {
        fn picture(d: &Drawing) -> Option<&Arc<Vec<u8>>> {
            match d {
                Drawing::Image { data, .. } => Some(data),
                Drawing::Washout(d) | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => picture(d),
                Drawing::Figure { inside: Some(d), .. } => picture(d),
                Drawing::Art(a) => a.inside.as_deref().and_then(picture),
                _ => None,
            }
        }
        if let Some(i) = picture(&o.drawing).and_then(|d| self.image(d)) {
            let w = if self.text_width > 0. { (o.width / self.text_width * 100.).clamp(5., 100.) } else { 100. };
            let _ = write!(out, "<img src=\"{}\" alt=\"{}\" style=\"width: {:.0}%\"/>", self.images[i].name, escape(&o.alt), w);
            return;
        }
        let c = crate::carried::of(o);
        // A box inside a paragraph: its paragraphs become lines.
        let mut lines = 0;
        for x in &c.pieces {
            let mut line = |out: &mut String| {
                out.push_str(if lines == 0 { "<span class=\"frame\">" } else { "<br/>" });
                lines += 1;
            };
            match x {
                Piece::Text(b) if self.depth < MAX_DEPTH => {
                    self.depth += 1;
                    let mut v = vec![];
                    paragraphs(b, &mut |p| v.push(p));
                    for p in v {
                        line(out);
                        self.runs(p, out);
                    }
                    self.depth -= 1;
                }
                Piece::Words(w) => w.lines().for_each(|l| {
                    line(out);
                    out.push_str(&escape(l));
                }),
                _ => {}
            }
        }
        if lines > 0 {
            out.push_str("</span>");
        } else if !o.alt.trim().is_empty() {
            let _ = write!(out, "<span class=\"alt\">{}</span>", escape(o.alt.trim()));
        }
    }
    /// The content of a paragraph: runs with what they differ from the paragraph in.
    fn runs(&mut self, p: &Paragraph, out: &mut String) {
        let base = p.chunks.iter().find(|t| matches!(t.content, RunContent::Text(_))).map_or(p.end.clone(), |t| t.prop.clone());
        let mut link: Option<&str> = None;
        let (mut ruby, mut ends) = (None, String::new());
        for t in &p.chunks {
            if deleted(t) || t.prop.hidden {
                continue;
            }
            let x = match &t.content {
                RunContent::Text(x) => escape(x),
                RunContent::Tab => " ".into(),
                RunContent::LineBreak => "<br/>".into(),
                RunContent::PageBreak => {
                    self.break_pending = true;
                    continue;
                }
                RunContent::Note(i) if !self.in_note && *i < self.d.notes.len() => {
                    let n = &self.d.notes[*i];
                    let mark = if n.mark.trim().is_empty() { (i + 1).to_string() } else { escape(n.mark.trim()) };
                    self.chapter().notes.push(*i);
                    format!("<a epub:type=\"noteref\" role=\"doc-noteref\" href=\"#note-{i}\" id=\"ref-{i}\"><sup>{mark}</sup></a>")
                }
                RunContent::Field(f) => escape(&f.cached),
                RunContent::Equation(e) => equations::mathml::write_in_book(e),
                RunContent::Object(o) => {
                    let mut s = String::new();
                    self.object(o, &mut s);
                    s
                }
                _ => continue,
            };
            if !x.trim().is_empty() && !matches!(t.content, RunContent::Equation(_) | RunContent::LineBreak) {
                self.fonts.insert((t.prop.font.to_string(), t.prop.bold, t.prop.italic));
            }
            let mut e = t.prop.link.as_deref().filter(|d| {
                let l = d.trim().to_ascii_lowercase();
                l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:")
            });
            let goes_on = crate::ruby::Ruby::same(ruby, t.prop.ruby.as_ref());
            if !goes_on {
                out.push_str(&std::mem::take(&mut ends));
            } else if ruby.is_some() {
                e = link;
            }
            if e != link {
                if link.is_some() {
                    out.push_str("</a>");
                }
                if let Some(d) = e {
                    let _ = write!(out, "<a href=\"{}\">", escape(d.trim()));
                }
                link = e;
            }
            if let Some(r) = t.prop.ruby.as_ref().filter(|_| !goes_on) {
                let (begin, end) = r.html(t.prop.size);
                out.push_str(&begin);
                ends = end;
            }
            ruby = t.prop.ruby.as_ref();
            let c = &t.prop;
            let mut open = String::new();
            let mut close = String::new();
            let mut style = String::new();
            if c.font != base.font {
                let _ = write!(style, "font-family: {};", family(&c.font));
            }
            if (c.size - base.size).abs() > 0.1 && c.position == 0 {
                let _ = write!(style, "font-size: {};", pt(c.size));
            }
            if c.color != base.color {
                if let Some(k) = c.color {
                    let _ = write!(style, "color: {};", css_color(k));
                }
            }
            if let Some(b) = c.background {
                let _ = write!(style, "background-color: {};", css_color(b));
            }
            if let Some(l) = c.fx.border {
                let kind = match l.style {
                    BorderStyle::Simple => "solid",
                    BorderStyle::Double => "double",
                    BorderStyle::Points => "dotted",
                    BorderStyle::Dashed => "dashed",
                };
                let _ = write!(style, "border: {}pt {kind} {};", l.thickness, css_color(l.color));
            }
            if let Some((k, color)) = c.overline {
                style.push_str("text-decoration: overline;");
                let kind = match k {
                    Underline::Simple | Underline::Thick | Underline::Words => "",
                    Underline::Double => "double",
                    Underline::Points => "dotted",
                    Underline::Dashed => "dashed",
                    Underline::Wave => "wavy",
                };
                if !kind.is_empty() {
                    let _ = write!(style, "text-decoration-style: {kind};");
                }
                if let Some(k) = color {
                    let _ = write!(style, "text-decoration-color: {};", css_color(k));
                }
            }
            style.push_str(c.fx.emphasis.css());
            if !style.is_empty() {
                let _ = write!(open, "<span style=\"{style}\">");
                close.insert_str(0, "</span>");
            }
            for (on, tag) in [(c.bold && !base.bold, "b"), (c.italic && !base.italic, "i"), (c.underline.is_some() && e.is_none(), "u"), (c.strike || c.double_strike, "s"), (c.position > 0, "sup"), (c.position < 0, "sub")] {
                if on {
                    let _ = write!(open, "<{tag}>");
                    close.insert_str(0, &format!("</{tag}>"));
                }
            }
            // Text that is not bold in a bold style.
            if !c.bold && base.bold || !c.italic && base.italic {
                let mut s = String::new();
                if !c.bold && base.bold {
                    s += "font-weight: normal;";
                }
                if !c.italic && base.italic {
                    s += "font-style: normal;";
                }
                let _ = write!(open, "<span style=\"{s}\">");
                close.insert_str(0, "</span>");
            }
            out.push_str(&open);
            out.push_str(&x);
            out.push_str(&close);
        }
        out.push_str(&ends);
        if link.is_some() {
            out.push_str("</a>");
        }
    }
    fn paragraph(&mut self, p: &Paragraph, out: &mut String, tag: &str) {
        let class = self.class_of(p);
        let mut inner = String::new();
        self.runs(p, &mut inner);
        let mut text = p.text();
        if let Some(m) = p.list_mark().filter(|_| p.prop.outline.is_some()) {
            let m = m.text.trim();
            text = format!("{m} {text}");
            inner = format!("{} {inner}", crate::export::escape(m));
        }
        let level = p.prop.outline.filter(|n| *n < 6 && tag != "li");
        let tag = level.map_or(tag.to_string(), |n| format!("h{}", n + 1));
        let mut id = String::new();
        if let Some(n) = level {
            let title: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !title.is_empty() {
                let k = self.toc.len();
                if n < 3 && k < MAX_NAV {
                    self.toc.push((n, title.clone(), self.chapters.len().max(1) - 1, format!("h{k}")));
                    id = format!(" id=\"h{k}\"");
                }
                let c = self.chapter();
                if c.title.is_empty() {
                    c.title = title;
                }
            }
        }
        if inner.trim().is_empty() {
            inner = "<br/>".into();
        }
        // Not of its style: one paragraph may have it and the next one not.
        let behind = p.prop.background.map_or(String::new(), |b| {
            let over = p.prop.gradient.as_ref().map_or(String::new(), |g| format!("; background-image: {}", g.css()));
            format!(" style=\"background-color: {}{over}\"", css_color(b))
        });
        let _ = writeln!(out, "<{tag}{id} class=\"{class}\"{behind}>{inner}</{tag}>");
    }
    fn blocks(&mut self, v: &[Block], out: &mut String, top: bool) {
        // Open lists: numbered or not, by level.
        let mut lists: Vec<(bool, usize)> = vec![];
        let close_to = |lists: &mut Vec<(bool, usize)>, level: Option<usize>, out: &mut String| {
            while let Some(&(n, l)) = lists.last() {
                if level.is_some_and(|x| x >= l) {
                    break;
                }
                out.push_str(if n { "</li></ol>\n" } else { "</li></ul>\n" });
                lists.pop();
            }
        };
        for b in v.iter().filter(|b| !b.is_deleted()) {
            if top {
                let starts = match b {
                    Block::Paragraph(p) => p.prop.outline == Some(0) || p.prop.page_break_before,
                    Block::Table(_) => false,
                };
                if starts || self.break_pending {
                    close_to(&mut lists, None, out);
                    self.flush(out);
                    self.new_chapter();
                    self.break_pending = false;
                }
            }
            match b {
                Block::Paragraph(p) => {
                    // A numbered heading has its number in it: each chapter would start again at 1.
                    let numbered = p.prop.num.filter(|_| p.prop.outline.is_none()).and_then(|(_, l)| p.list_mark().map(|m| (m.text.chars().any(char::is_alphanumeric), l.min(8))));
                    match numbered {
                        Some((n, l)) => {
                            close_to(&mut lists, Some(l), out);
                            match lists.last() {
                                Some(&(_, k)) if k == l => out.push_str("</li>\n"),
                                _ => {}
                            }
                            if lists.last().is_none_or(|&(_, k)| k < l) {
                                out.push_str(if n { "<ol>\n" } else { "<ul>\n" });
                                lists.push((n, l));
                            }
                            out.push_str("<li>");
                            let mut s = String::new();
                            self.paragraph(p, &mut s, "span");
                            out.push_str(s.trim_end());
                        }
                        None => {
                            close_to(&mut lists, None, out);
                            self.paragraph(p, out, "p");
                        }
                    }
                }
                Block::Table(t) => {
                    close_to(&mut lists, None, out);
                    if self.depth < MAX_DEPTH {
                        self.depth += 1;
                        self.table(t, out);
                        self.depth -= 1;
                    }
                }
            }
            if top && self.break_pending {
                close_to(&mut lists, None, out);
            }
        }
        close_to(&mut lists, None, out);
    }
    /// Moves what was written for the current chapter into it.
    fn flush(&mut self, out: &mut String) {
        if !out.is_empty() {
            let s = std::mem::take(out);
            self.chapter().body.push_str(&s);
        }
    }
    fn table(&mut self, t: &Table, out: &mut String) {
        let rows: Vec<&Row> = t.rows.iter().filter(|f| !f.deleted).collect();
        let starts: Vec<Vec<usize>> = rows
            .iter()
            .map(|f| {
                f.cells
                    .iter()
                    .scan(f.before, |k, c| {
                        let s = *k;
                        *k += c.columns.max(1);
                        Some(s)
                    })
                    .collect()
            })
            .collect();
        let continues = |r: usize, col: usize| rows.get(r).and_then(|f| starts[r].iter().position(|s| *s == col).map(|i| f.cells[i].union == UnionV::Continue)).unwrap_or(false);
        let header = rows.iter().take_while(|f| f.header).count();
        let header = if header < rows.len() { header } else { 0 };
        // Its columns; the text of each cell says its own way.
        let rtl = rows.iter().any(|r| r.rtl);
        let way = if rtl { " dir=\"rtl\"" } else { "" };
        match &t.float {
            Some(f) => out.push_str(&format!("<table{way} style=\"{}\">\n", f.css(t.grid.iter().sum()))),
            None => out.push_str(&format!("<table{way}>\n")),
        }
        for (r, f) in rows.iter().enumerate() {
            if r == 0 && header > 0 {
                out.push_str("<thead>\n");
            }
            if r == header {
                out.push_str("<tbody>\n");
            }
            out.push_str("<tr>");
            let cell = if r < header { "th" } else { "td" };
            for (i, c) in f.cells.iter().enumerate() {
                if c.union == UnionV::Continue {
                    continue;
                }
                let mut a = String::new();
                if c.union == UnionV::Start {
                    let n = 1 + (r + 1..rows.len()).take_while(|k| continues(*k, starts[r][i])).count();
                    if n > 1 {
                        let _ = write!(a, " rowspan=\"{n}\"");
                    }
                }
                if c.columns > 1 {
                    let _ = write!(a, " colspan=\"{}\"", c.columns);
                }
                if let Some(b) = c.background {
                    let _ = write!(a, " style=\"background-color: {}\"", css_color(b));
                }
                let mut s = String::new();
                self.blocks(&c.blocks, &mut s, false);
                let _ = write!(out, "<{cell}{}{a}>{}</{cell}>", if rtl { " dir=\"ltr\"" } else { "" }, s.trim_end());
            }
            out.push_str("</tr>\n");
            if r + 1 == header {
                out.push_str("</thead>\n");
            }
        }
        out.push_str("</tbody>\n</table>\n");
    }
    /// The notes of a chapter, at its end.
    fn notes(&mut self, k: usize) -> String {
        let list = std::mem::take(&mut self.chapters[k].notes);
        if list.is_empty() {
            return String::new();
        }
        let mut o = String::from("<section epub:type=\"endnotes\" role=\"doc-endnotes\">\n<hr/>\n");
        self.in_note = true;
        for i in list {
            let n = &self.d.notes[i];
            let mark = if n.mark.trim().is_empty() { (i + 1).to_string() } else { escape(n.mark.trim()) };
            let mut s = String::new();
            self.blocks(&n.blocks, &mut s, false);
            let _ = writeln!(o, "<aside epub:type=\"endnote\" role=\"doc-endnote\" id=\"note-{i}\"><p class=\"note-mark\"><a href=\"#ref-{i}\" role=\"doc-backlink\">{mark}</a></p>\n{}</aside>", s.trim_end());
        }
        self.in_note = false;
        o + "</section>\n"
    }
}

fn page(title: &str, lang: &str, body: &str, kind: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body{kind}>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

/// What the document has and a book does not.
pub fn losses(d: &Document) -> Vec<String> {
    let heads = d.sections.iter().any(|s| s.headers.iter().chain(&s.footers).flatten().any(|b| b.iter().any(crate::carried::has_content)));
    [
        (heads, "los encabezados y los pies de página no van en un libro electrónico"),
        (!d.comments.is_empty(), "los comentarios no van en un libro electrónico"),
        (d.has_hidden_sections(), "lo que hay en las secciones ocultas no se guarda"),
    ]
    .into_iter()
    .filter(|x| x.0)
    .map(|x| x.1.to_string())
    .collect()
}
/// The document as an EPUB 3 book, without fonts.
pub fn write(d: &Document, op: &EpubOptions) -> Result<Vec<u8>, String> {
    write_with(d, op, &mut |_, _, _| None)
}
/// The document as an EPUB 3 book. `font` gives those that go in it, by their name and whether
/// they are wanted in bold and italic.
pub fn write_with(d: &Document, op: &EpubOptions, font: &mut dyn FnMut(&str, bool, bool) -> Option<BookFont>) -> Result<Vec<u8>, String> {
    let joined = crate::typography::without_drop_caps(d);
    let d = joined.as_ref().unwrap_or(d);
    let title = [op.title.trim(), d.field_data.title.trim()].into_iter().find(|t| !t.is_empty()).unwrap_or("Documento").to_string();
    let author = [op.author.trim(), d.field_data.author.trim()].into_iter().find(|t| !t.is_empty() && !op.nobody).unwrap_or("").to_string();
    let lang = lang::main_language(d).unwrap_or_else(|| if op.lang.trim().is_empty() { "es-ES".into() } else { op.lang.trim().to_string() });
    let text_width = d.sections.first().map_or(0., |s| s.width - s.margin[1] - s.margin[3]);
    let mut w = Writer { d, chapters: vec![], images: vec![], by_data: HashMap::new(), classes: BTreeMap::new(), by_style: HashMap::new(), toc: vec![], break_pending: false, text_width, depth: 0, in_note: false, fonts: Default::default() };
    // The cover: an image at the very start.
    let mut cover = None;
    if op.cover {
        let first = d.sections.first().and_then(|s| s.blocks.iter().find(|b| !matches!(b, Block::Paragraph(p) if p.text().trim().is_empty() && !p.chunks.iter().any(|t| matches!(t.content, RunContent::Object(_))))));
        if let Some(Block::Paragraph(p)) = first {
            let o = p.chunks.iter().find_map(|t| if let RunContent::Object(o) = &t.content { Some(o.clone()) } else { None });
            if let Some(o) = o.filter(|_| p.text().trim().is_empty()) {
                if let Drawing::Image { data, .. } = &o.drawing {
                    cover = w.image(data).map(|i| (i, o.alt.clone()));
                }
            }
        }
    }
    let mut out = String::new();
    for s in &d.sections {
        w.blocks(&s.blocks, &mut out, true);
    }
    w.flush(&mut out);
    if w.chapters.is_empty() {
        w.chapter().body.push_str("<p><br/></p>\n");
    }
    // The files.
    let mut files: Vec<(String, Vec<u8>, bool)> = vec![];
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav_items = String::new();
    if let Some((i, alt)) = &cover {
        let im = &w.images[*i];
        let alt = if alt.trim().is_empty() { title.clone() } else { alt.clone() };
        let body = format!("<section epub:type=\"cover\" class=\"cover\"><img src=\"{}\" alt=\"{}\"/></section>\n", im.name, escape(&alt));
        files.push(("EPUB/cover.xhtml".into(), page(&title, &lang, &body, "").into_bytes(), true));
        manifest += "<item id=\"cover\" href=\"cover.xhtml\" media-type=\"application/xhtml+xml\"/>\n";
        spine += "<itemref idref=\"cover\" linear=\"yes\"/>\n";
    }
    let names: Vec<String> = (0..w.chapters.len()).map(|k| format!("chapter{:04}.xhtml", k + 1)).collect();
    for k in 0..w.chapters.len() {
        let notes = w.notes(k);
        let c = &w.chapters[k];
        let t = if c.title.is_empty() { title.clone() } else { c.title.clone() };
        let body = format!("{}{notes}", c.body);
        files.push((format!("EPUB/{}", names[k]), page(&t, &lang, &body, "").into_bytes(), true));
        // What is written has no other `<`.
        let math = if body.contains("<math ") { " properties=\"mathml\"" } else { "" };
        let _ = writeln!(manifest, "<item id=\"c{}\" href=\"{}\" media-type=\"application/xhtml+xml\"{math}/>", k + 1, names[k]);
        let _ = writeln!(spine, "<itemref idref=\"c{}\"/>", k + 1);
    }
    // Navigation: the headings of levels 1 to 3, nested; without them, the chapters.
    let mut toc = w.toc.clone();
    if toc.is_empty() {
        toc = w.chapters.iter().enumerate().map(|(k, c)| (0, if c.title.is_empty() { if w.chapters.len() == 1 { title.clone() } else { format!("{} {}", title, k + 1) } } else { c.title.clone() }, k, String::new())).collect();
    }
    let top = toc.iter().map(|t| t.0).min().unwrap_or(0);
    let mut open: Vec<u8> = vec![];
    for (level, text, k, anchor) in &toc {
        let level = level.saturating_sub(top).min(open.len() as u8 + if open.is_empty() { 0 } else { 1 });
        match open.last().copied() {
            None => {
                nav_items.push_str("<ol>\n");
                open.push(level);
            }
            Some(l) if level > l => {
                nav_items.push_str("\n<ol>\n");
                open.push(level);
            }
            Some(_) => {
                while open.len() > 1 && open.last().is_some_and(|l| *l > level) {
                    nav_items.push_str("</li>\n</ol>\n");
                    open.pop();
                }
                nav_items.push_str("</li>\n");
            }
        }
        let href = if anchor.is_empty() { names[*k].clone() } else { format!("{}#{anchor}", names[*k]) };
        let _ = write!(nav_items, "<li><a href=\"{href}\">{}</a>", escape(text));
    }
    for _ in &open {
        nav_items.push_str("</li>\n</ol>\n");
    }
    let mut landmarks = format!("<li><a epub:type=\"bodymatter\" href=\"{}\">{}</a></li>\n", names[0], escape(&title));
    if cover.is_some() {
        landmarks.insert_str(0, &format!("<li><a epub:type=\"cover\" href=\"cover.xhtml\">{}</a></li>\n", escape(&title)));
    }
    let nav = format!("<nav epub:type=\"toc\" id=\"toc\" role=\"doc-toc\">\n<h1>{}</h1>\n{nav_items}</nav>\n<nav epub:type=\"landmarks\" hidden=\"hidden\">\n<ol>\n{landmarks}</ol>\n</nav>\n", escape(&title));
    files.push(("EPUB/nav.xhtml".into(), page(&title, &lang, &nav, "").into_bytes(), true));
    manifest += "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n<item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n";
    let mut css = String::new();
    // Each file once, though it goes by several names, and each kind of a name once.
    let mut fonts: Vec<(String, Vec<u8>)> = vec![];
    let mut told = std::collections::BTreeSet::new();
    for (name, bold, italic) in &w.fonts {
        let Some(f) = font(name, *bold, *italic) else { continue };
        let family = bare(name);
        if family.trim().is_empty() || !told.insert((family.clone(), f.weights || f.bold, f.italic)) {
            continue;
        }
        let i = fonts.iter().position(|x| x.1 == f.data).unwrap_or_else(|| {
            let (media, ext) = if f.data.starts_with(b"OTTO") { ("font/otf", "otf") } else { ("font/ttf", "ttf") };
            let n = fonts.len() + 1;
            let _ = writeln!(manifest, "<item id=\"font{n}\" href=\"fonts/font{n}.{ext}\" media-type=\"{media}\"/>");
            fonts.push((format!("fonts/font{n}.{ext}"), f.data));
            n - 1
        });
        let weight = if f.weights { "100 900" } else if f.bold { "bold" } else { "normal" };
        let _ = writeln!(css, "@font-face {{ font-family: '{family}'; font-weight: {weight}; font-style: {}; src: url({}); }}", if f.italic { "italic" } else { "normal" }, fonts[i].0);
    }
    files.extend(fonts.into_iter().map(|(n, b)| (format!("EPUB/{n}"), b, true)));
    css.push_str("body { margin: 0 5%; }\nimg { max-width: 100%; height: auto; }\ntable { border-collapse: collapse; margin: 0.5em 0; }\ntd, th { border: 1px solid #999; padding: 0.2em 0.4em; vertical-align: top; }\nth { font-weight: bold; }\n.cover { text-align: center; }\n.cover img { max-height: 95vh; }\n.frame { display: block; }\n.note-mark { margin: 0; font-size: smaller; }\naside { font-size: smaller; margin: 0.5em 0; }\nh1, h2, h3, h4, h5, h6 { page-break-after: avoid; }\n");
    for (k, r) in &w.classes {
        let _ = writeln!(css, ".{k} {{ {r} }}");
    }
    files.push(("EPUB/style.css".into(), css.into_bytes(), true));
    for (i, im) in w.images.iter().enumerate() {
        let prop = if cover.as_ref().is_some_and(|c| c.0 == i) { " properties=\"cover-image\"" } else { "" };
        let _ = writeln!(manifest, "<item id=\"img{}\" href=\"{}\" media-type=\"{}\"{prop}/>", i + 1, im.name, im.media);
    }
    let [y, m, dd, h, mi, s] = civil(op.modified);
    let when = format!("{y:04}-{m:02}-{dd:02}T{h:02}:{mi:02}:{s:02}Z");
    let creator = if author.is_empty() { String::new() } else { format!("<dc:creator>{}</dc:creator>\n", escape(&author)) };
    let subject = if d.field_data.subject.trim().is_empty() { String::new() } else { format!("<dc:subject>{}</dc:subject>\n", escape(d.field_data.subject.trim())) };
    let cover_meta = cover.as_ref().map_or(String::new(), |c| format!("<meta name=\"cover\" content=\"img{}\"/>\n", c.0 + 1));
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\" xml:lang=\"{lang}\">\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n<dc:identifier id=\"uid\">urn:uuid:{}</dc:identifier>\n<dc:title>{}</dc:title>\n<dc:language>{lang}</dc:language>\n{creator}{subject}<dc:date>{y:04}-{m:02}-{dd:02}</dc:date>\n<meta property=\"dcterms:modified\">{when}</meta>\n<dc:publisher>RustyOffice</dc:publisher>\n{cover_meta}</metadata>\n<manifest>\n{manifest}</manifest>\n<spine>\n{spine}</spine>\n</package>\n",
        uuid(d, op),
        escape(&title)
    );
    files.push(("EPUB/package.opf".into(), opf.into_bytes(), true));
    let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n<rootfiles>\n<rootfile full-path=\"EPUB/package.opf\" media-type=\"application/oebps-package+xml\"/>\n</rootfiles>\n</container>\n";
    pack(container, files, &w.images)
}

fn pack(container: &str, files: Vec<(String, Vec<u8>, bool)>, images: &[Image]) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    let bad = |e: &dyn std::fmt::Display| format!("No se pudo empaquetar: {e}");
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("mimetype", stored).map_err(|e| bad(&e))?;
    z.write_all(b"application/epub+zip").map_err(|e| bad(&e))?;
    z.start_file("META-INF/container.xml", deflated).map_err(|e| bad(&e))?;
    z.write_all(container.as_bytes()).map_err(|e| bad(&e))?;
    for (n, b, compress) in files {
        z.start_file(n, if compress { deflated } else { stored }).map_err(|e| bad(&e))?;
        z.write_all(&b).map_err(|e| bad(&e))?;
    }
    for im in images {
        // Already compressed, except SVG.
        z.start_file(format!("EPUB/{}", im.name), if im.media == "image/svg+xml" { deflated } else { stored }).map_err(|e| bad(&e))?;
        z.write_all(&im.data).map_err(|e| bad(&e))?;
    }
    Ok(z.finish().map_err(|e| bad(&e))?.into_inner())
}

#[cfg(test)]
#[path = "epub_tests.rs"]
mod tests;
