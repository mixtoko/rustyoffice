//! The layout of a page as the ODT had it, carried through a DOCX beside what Word has for it.
//!
//! It goes back whole while the page is as the DOCX left it. See `kept`, that does the same with
//! letters and paragraphs one attribute at a time.
use super::dom::{xml_escape, E};
use super::kept::{same, word_border};
use super::model::*;
use std::fmt::Write;
use std::sync::Arc;

/// The longest one that is kept.
const MAX: usize = 8 << 10;
const ELEMENTS: [&str; 8] = ["style:page-layout-properties", "style:columns", "style:column", "style:column-sep", "style:footnote-sep", "style:header-style", "style:footer-style", "style:header-footer-properties"];

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// `style:page-usage`.
    pub usage: Option<&'static str>,
    /// What is in its `style:page-layout`.
    pub xml: String,
    /// How the page was in the DOCX (`stamp`).
    pub seen: String,
}

fn usage(u: Option<&str>) -> Option<&'static str> {
    ["left", "right", "mirrored"].into_iter().find(|k| Some(*k) == u)
}
/// What is behind the page is not kept here: it is a colour or a drawing of its own, and its
/// pictures and gradients are apart.
/// Whether it fits: it stops as soon as it does not.
fn copy(e: &E, deep: u8, o: &mut String) -> bool {
    for x in e.elems().filter(|x| deep < 4 && ELEMENTS.contains(&x.n.as_str())) {
        let _ = write!(o, "<{}", x.n);
        for (n, v) in crate::sound::attributes(x.a.iter().map(|(n, v)| (n.as_str(), v.as_str())).filter(|(n, _)| ["fo:", "style:", "loext:", "svg:"].iter().any(|p| n.starts_with(p)))) {
            if o.len() + n.len() + v.len() > MAX {
                return false;
            }
            // That of a header goes back if it is still there (`header_back`).
            if n != "fo:background-color" || x.is("style:header-footer-properties") && super::odt_read::hex(v).is_some() {
                let _ = write!(o, " {n}=\"{}\"", xml_escape(v));
            }
        }
        o.push('>');
        if !copy(x, deep + 1, o) {
            return false;
        }
        let _ = write!(o, "</{}>", x.n);
        if o.len() > MAX {
            return false;
        }
    }
    true
}

impl Layout {
    pub fn read(l: &E) -> Option<Arc<Layout>> {
        let mut xml = String::new();
        (copy(l, 0, &mut xml) && !xml.is_empty()).then(|| Arc::new(Layout { usage: usage(l.attr("style:page-usage")), xml, seen: String::new() }))
    }
    /// The attributes of `w:sectPr`.
    pub fn word(&self, d: &Doc, p: &Page) -> String {
        format!(" ro:layout=\"{} {}\" ro:seen=\"{}\"", self.usage.unwrap_or("all"), xml_escape(&self.xml), xml_escape(&stamp(d, p)))
    }
    pub fn from_word(s: &E) -> Option<Arc<Layout>> {
        let (u, xml) = s.attr("ro:layout").filter(|l| l.len() <= MAX + 10)?.split_once(' ')?;
        let whole = format!("<style:page-layout xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" style:page-usage=\"{}\">{xml}</style:page-layout>", usage(Some(u)).unwrap_or("all"));
        let l = Layout::read(&super::dom::read(whole.as_bytes()).ok()?)?;
        Some(Arc::new(Layout { seen: s.attr("ro:seen")?.to_string(), ..Layout::clone(&l) }))
    }
    /// Whether the page is still as it was.
    pub fn holds(&self, d: &Doc, p: &Page) -> bool {
        // Without notes, a DOCX does not say how their line is.
        let plain = d.note_gap.is_none() && d.note_line.is_none();
        let (seen, now) = (self.seen.split_once(';').unwrap_or_default(), stamp(d, p));
        let now = now.split_once(';').unwrap_or_default();
        same(seen.0, now.0) && (plain || same(seen.1, now.1))
    }
    /// With the colour the page has now.
    pub fn written(&self, color: Option<&str>) -> String {
        match color {
            Some(c) => self.xml.replacen("<style:page-layout-properties", &format!("<style:page-layout-properties fo:background-color=\"#{}\" draw:fill=\"solid\" draw:fill-color=\"#{0}\"", xml_escape(c)), 1),
            None => self.xml.clone(),
        }
    }
}

/// All that a DOCX says of the page and an ODT has in its layout, but for its colour.
fn stamp(d: &Doc, p: &Page) -> String {
    let mut o = format!("{:.2}pt {:.2}pt {} {} {}", p.width, p.height, p.horizontal, p.columns, d.mirrored);
    let any = |c: &HeaderSet| c.normal.is_some() || c.first_line.as_ref().is_some_and(|b| !b.is_empty());
    for (k, on) in [(p.header_dist, any(&p.header)), (p.footer_dist, any(&p.footer))] {
        let _ = if on { write!(o, " {k:.2}pt") } else { write!(o, " -") };
    }
    for v in p.margin.iter().chain([&p.gutter]).chain(p.col_widths.iter().flat_map(|(a, b)| [a, b])) {
        let _ = write!(o, " {v:.2}pt");
    }
    if p.columns > 1 {
        let _ = write!(o, " {:.2}pt {}", p.column_gap, p.col_separator);
    }
    let _ = write!(o, " {} {} {}", p.rtl, p.side.map_or('-', |s| if s { 'r' } else { 'l' }), p.page_num_format.as_deref().unwrap_or("-"));
    for b in &p.borders {
        match b.clone() {
            Some(mut b) => {
                word_border(&mut b);
                let _ = write!(o, " {:.2}pt {:.2}pt {} {:?}", b.width, b.space, b.color, b.style);
            }
            None => o.push_str(" -"),
        }
    }
    let _ = write!(o, "; {:.2}pt", d.note_gap.unwrap_or(13.4));
    if let Some(l) = d.note_line {
        let _ = write!(o, " {:.1}% {:.2}pt {:x} {}", l.width * 100., l.thickness, l.color, l.side);
    }
    o
}

/// Which headers a section has only because Word needs them: none in the ODT, or the same as in the
/// other pages.
pub fn borrowed(p: &Page, even: bool) -> String {
    let mut o = vec![];
    let first = p.header.first_line.is_some() || p.footer.first_line.is_some();
    for (k, c) in [("h", &p.header), ("f", &p.footer)] {
        if c.normal.is_none() && c.even_pages.is_none() && c.first_line.is_none() {
            o.push(k.to_string());
        } else if c.normal.is_some() {
            if even && c.even_pages.is_none() {
                o.push(format!("{k}e"));
            }
            if first && c.first_line.is_none() {
                o.push(format!("{k}1"));
            }
        }
    }
    if o.is_empty() { String::new() } else { format!(" ro:borrowed=\"{}\"", o.join(" ")) }
}
/// Takes them out, if nobody has written in them.
pub fn give_back(said: &str, k: &str, c: &mut HeaderSet) {
    let empty = |b: &Option<Vec<Block>>| b.iter().flatten().all(|b| matches!(b, Block::P(p) if p.ins.is_empty()));
    for w in said.split(' ').filter_map(|w| w.strip_prefix(k)) {
        match w {
            "" if empty(&c.normal) && empty(&c.even_pages) && empty(&c.first_line) => *c = HeaderSet::default(),
            "e" if c.even_pages == c.normal => c.even_pages = None,
            "1" if c.first_line == c.normal => c.first_line = None,
            _ => {}
        }
    }
}
