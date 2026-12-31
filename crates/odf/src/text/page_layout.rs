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
    /// How tall what was drawn behind its header and its footer was (`header_back`).
    pub backs: [Option<f32>; 2],
}

/// The style of the first page, where another follows it. For Word both are one, with a header for its first page.
#[derive(Clone, Debug, PartialEq)]
pub struct First {
    pub name: Option<String>,
    pub layout: Layout,
    /// Where a paragraph makes room that only one of the two needs: a bit for each `PADS`.
    pub pads: u8,
}
/// In the footer, of the first page, at the beginning.
const PADS: [(bool, bool, bool); 8] = [(false, true, true), (false, true, false), (false, false, true), (false, false, false), (true, true, true), (true, true, false), (true, false, true), (true, false, false)];
pub fn pad(footer: bool, first: bool, at_start: bool) -> u8 {
    PADS.iter().position(|p| *p == (footer, first, at_start)).map_or(0, |i| 1 << i)
}
fn color(l: &E) -> Option<String> {
    l.child("style:page-layout-properties").and_then(|p| p.attr("fo:background-color")).and_then(super::odt_read::hex)
}
impl First {
    /// Only if they have the same colour: a page has just one here.
    pub fn read(name: Option<String>, l: &E, next: &E, pads: u8) -> Option<(First, Arc<Layout>)> {
        (color(l) == color(next)).then_some(())?;
        Some((First { name, layout: Layout::clone(&*Layout::read(l)?), pads }, Layout::read(next)?))
    }
    pub fn word(&self) -> String {
        let name = self.name.as_ref().map(|n| format!(" ro:first-page=\"{}\"", xml_escape(n))).unwrap_or_default();
        format!("{name} ro:first=\"{} {} {}\"", self.pads, self.layout.usage.unwrap_or("all"), xml_escape(&self.layout.xml))
    }
    pub fn from_word(s: &E) -> Option<First> {
        let (pads, l) = s.attr("ro:first")?.split_once(' ')?;
        Some(First { name: s.attr("ro:first-page").and_then(page_style_name), layout: Layout::clone(&*Layout::parse(l)?), pads: pads.parse().ok()? })
    }
    /// The two pages that `p` was, if it is still as it was made of them.
    pub fn split(&self, d: &Doc, p: &Page) -> Option<(Page, Page)> {
        let l = p.layout.as_ref().filter(|l| p.side.is_none() && l.holds(d, p))?;
        let one = |c: &HeaderSet| c.first_line.is_some() || c.normal.is_none();
        if !one(&p.header) || !one(&p.footer) || p.header.first_line.is_none() && p.footer.first_line.is_none() {
            return None;
        }
        let (mut a, mut b) = (Page { first: None, ..p.clone() }, Page { first: None, ..p.clone() });
        for footer in [false, true] {
            let (a, b) = if footer { (&mut a.footer, &mut b.footer) } else { (&mut a.header, &mut b.header) };
            *a = HeaderSet { normal: a.first_line.take().filter(|b| !b.is_empty()), ..Default::default() };
            b.first_line = None;
            for (first, set) in [(true, a), (false, b)] {
                for at_start in [true, false] {
                    if self.pads & pad(footer, first, at_start) == 0 {
                        continue;
                    }
                    let v = set.normal.as_mut()?;
                    let i = if at_start { 0 } else { v.len().checked_sub(1)? };
                    if !matches!(v.get(i)?, Block::P(p) if p.ins.is_empty() && matches!(p.pp.line_spacing, Some(LineRule::Exact(_)))) {
                        return None;
                    }
                    v.remove(i);
                }
            }
        }
        a.style_name = self.name.clone();
        a.layout = Some(Arc::new(self.layout.clone()));
        b.layout = Some(l.clone());
        for p in [&mut a, &mut b] {
            seen_now(d, p);
        }
        Some((a, b))
    }
}

/// Its layout goes back with the page as it is now.
pub fn seen_now(d: &Doc, p: &mut Page) {
    let seen = stamp(d, p);
    if let Some(l) = &mut p.layout {
        Arc::make_mut(l).seen = seen;
    }
}

/// What tells a page from the others: with its layout as it was, the layout says all of its measures.
pub fn key(d: &Doc, p: &Page) -> Page {
    if let Some(l) = p.layout.as_ref().filter(|l| p.first.is_none() && l.holds(d, p)) {
        let layout = Some(Arc::new(Layout { seen: String::new(), backs: [None; 2], ..Layout::clone(l) }));
        return Page { style_name: p.style_name.clone(), header: p.header.clone(), footer: p.footer.clone(), side: p.side, background: p.background.clone(), layout, word: p.word.clone(), ..Default::default() };
    }
    Page { page_num_start: None, ..p.clone() }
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
        (copy(l, 0, &mut xml) && !xml.is_empty()).then(|| Arc::new(Layout { usage: usage(l.attr("style:page-usage")), xml, seen: String::new(), backs: [None; 2] }))
    }
    /// The attributes of `w:sectPr`.
    pub fn word(&self, d: &Doc, p: &Page) -> String {
        let backs = super::header_back::heights(&self.xml, p);
        let backs = if backs == [None; 2] { String::new() } else { format!(" ro:backs=\"{}\"", backs.map(|h| h.map_or("-".into(), |h| format!("{h:.2}"))).join(" ")) };
        format!(" ro:layout=\"{} {}\" ro:seen=\"{}\"{backs}", self.usage.unwrap_or("all"), xml_escape(&self.xml), xml_escape(&stamp(d, p)))
    }
    pub fn from_word(s: &E) -> Option<Arc<Layout>> {
        let mut backs = s.attr("ro:backs").unwrap_or("").split(' ').map(|h| h.parse().ok());
        let backs = [backs.next().flatten(), backs.next().flatten()];
        Some(Arc::new(Layout { seen: s.attr("ro:seen")?.to_string(), backs, ..Layout::clone(&*Layout::parse(s.attr("ro:layout")?)?) }))
    }
    fn parse(l: &str) -> Option<Arc<Layout>> {
        let (u, xml) = Some(l).filter(|l| l.len() <= MAX + 10)?.split_once(' ')?;
        let whole = format!("<style:page-layout xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" style:page-usage=\"{}\">{xml}</style:page-layout>", usage(Some(u)).unwrap_or("all"));
        Layout::read(&super::dom::read(whole.as_bytes()).ok()?)
    }
    /// The columns it says. Those of a section of the text are not here.
    pub fn columns(&self) -> u32 {
        let n = self.xml.split_once(" fo:column-count=\"").and_then(|(_, x)| x.split('"').next()?.parse().ok());
        n.unwrap_or(1).clamp(1, 16)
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
    if p.exact != [false; 2] {
        let _ = write!(o, " x {} {}", p.exact[0], p.exact[1]);
    }
    if p.grid > 0. {
        let _ = write!(o, " g {:.2}pt", p.grid);
    }
    if !p.word.is_empty() {
        let _ = write!(o, " w {}", p.word.xml().replace(' ', ","));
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
        if !c.shown() && c.first_line.is_none() {
            o.push(k.to_string());
        } else if c.normal.is_some() {
            if even && c.even_pages.is_none() {
                o.push(format!("{k}e"));
            }
            if first && c.first_line.is_none() {
                o.push(format!("{k}1"));
            }
        } else {
            // Only in some pages: the others, or the first one, have none.
            if even && c.even_pages.is_none() {
                o.push(format!("{k}e"));
            }
            o.push(format!("{k}n"));
        }
        if c.first_line.as_ref().is_some_and(Vec::is_empty) {
            o.push(format!("{k}0"));
        }
    }
    if o.is_empty() { String::new() } else { format!(" ro:borrowed=\"{}\"", o.join(" ")) }
}
/// Takes them out, if nobody has written in them.
pub fn give_back(said: &str, k: &str, c: &mut HeaderSet) {
    let empty = |b: &Option<Vec<Block>>| b.iter().flatten().all(|b| matches!(b, Block::P(p) if p.ins.is_empty()));
    let asked = ["h", "f"].iter().all(|k| said.split(' ').any(|w| w == *k));
    for w in said.split(' ').filter_map(|w| w.strip_prefix(k)) {
        match w {
            "" if empty(&c.normal) && empty(&c.even_pages) && empty(&c.first_line) => {
                // Without one nor the other there was no first page apart: if there is, somebody asked for it.
                let first_line = c.first_line.take().filter(|_| asked);
                *c = HeaderSet { even_pages: c.even_pages.is_some().then(Vec::new), first_line, ..Default::default() };
            }
            "e" if c.even_pages == c.normal => c.even_pages = None,
            "1" if c.first_line == c.normal => c.first_line = None,
            "n" if empty(&c.normal) => c.normal = None,
            // Without a first page of its own there is none to leave empty.
            "0" if c.first_line.is_some() && empty(&c.first_line) => c.first_line = Some(vec![]),
            _ => {}
        }
    }
}
