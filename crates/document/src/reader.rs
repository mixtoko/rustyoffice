use crate::ruby::{Ruby, RubyAlign, LONGEST};
use crate::styles::{align, side, shadow, twips, Styles};
use crate::numbering::{number, symbol, symbol_of, Numbering};
use crate::*;
use ooxml::contour::Contour;
use ooxml::xml::Node;
use ooxml::{Package, Relationships};
use std::collections::{BTreeSet, HashMap};
use std::borrow::Cow;
use std::path::Path;

const EMU: f32 = 12700.;
/// Images already read, per part.
pub type Images = HashMap<String, Option<Arc<Vec<u8>>>>;
/// Parts already parsed, with the identifiers of their elements so they can be edited.
pub type Parts = HashMap<String, Node>;
/// What is read when it is not a whole document.
pub(crate) enum Among<'a> {
    None,
    /// Some paragraphs alone, with the comments that they are inside of, and which one of those of
    /// the document each of the ones they name is.
    Alone(Spans, ooxml::vml::Types, HashMap<String, usize>),
    /// A document inside of another one.
    Within(&'a mut Within),
}
pub(crate) struct Within {
    left: crate::alt_chunk::Left,
    notes: Vec<Note>,
    count: [i64; 2],
}
const MAX_NESTING: usize = 40;
/// What goes between what was and what is, when some paragraphs are read alone: the lists in the
/// shapes of the second count as those of the first, not after them.
pub(crate) const COUNT_AGAIN: &str = "countAgain";

#[derive(PartialEq)]
enum FieldKind {
    Page,
    Pages,
    /// Shown with its value of now (`fields`).
    Live,
    Other,
}
struct Field {
    instr: String,
    /// Its mark says that it does not change.
    locked: bool,
    /// Already past the separator: what follows is the result.
    result: bool,
    kind: FieldKind,
    link: Option<Arc<str>>,
    /// What a form checkbox or drop-down shows.
    control: Option<String>,
    /// Its element, if it is a form field.
    form: u32,
    /// The result saved in the file, for a live field.
    cache: String,
}

/// Style of a VML shape: `width:10pt;height:5pt`.
pub(crate) struct VmlStyle<'a>(HashMap<&'a str, &'a str>);
impl<'a> VmlStyle<'a> {
    pub(crate) fn from_node(n: &'a Node) -> Self {
        VmlStyle(n.attr("style").unwrap_or("").split(';').filter_map(|p| p.split_once(':')).map(|(a, b)| (a.trim(), b.trim())).collect())
    }
    fn has(&self, k: &str, v: &str) -> bool {
        self.0.get(k) == Some(&v)
    }
    /// Number and unit.
    fn parts(&self, k: &str) -> Option<(f32, &'a str)> {
        let v = self.0.get(k)?;
        let i = v.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(v.len());
        Some((v[..i].trim().parse().ok().filter(|x: &f32| x.is_finite())?, &v[i..]))
    }
    /// In points.
    pub(crate) fn length(&self, k: &str) -> Option<f32> {
        let (x, u) = self.parts(k)?;
        let k = match u {
            "in" => 72.,
            "cm" => 28.3465,
            "mm" => 2.83465,
            "px" => 0.75,
            _ => 1.,
        };
        Some((x * k).clamp(-4000., 4000.))
    }
}
/// One that is only the box is not looked at in each line.
fn followed(c: Option<Contour>) -> Option<Arc<Contour>> {
    c.filter(|c| !c.is_whole()).map(Arc::new)
}
/// Where a VML shape goes, if it is not in the line of the text.
fn vml_anchor(s: &Node, style: &VmlStyle) -> Option<Anchor> {
    // Lines say where they are by their ends.
    let own = ooxml::vml::own_box(s, false).map_or((0., 0.), |b| (b[0] as f32, b[1] as f32));
    style.has("position", "absolute").then(|| {
        let axis = |p: &str, rel: &str, d: &str, own: f32| {
            let r = RelativeTo::of_vml(style.0.get(rel).copied());
            let x = match style.0.get(p).copied() {
                Some("center") => Place::Aligned(0.5),
                Some("right" | "bottom") => Place::Aligned(1.),
                Some("left" | "top") => Place::Aligned(0.),
                _ => Place::Offset(style.length(d).unwrap_or(0.) + own),
            };
            (r, x)
        };
        Anchor {
            h: axis("mso-position-horizontal", "mso-position-horizontal-relative", "margin-left", own.0),
            v: axis("mso-position-vertical", "mso-position-vertical-relative", "margin-top", own.1),
            fitting: match s.child("wrap").and_then(|w| w.attr("type")) {
                Some("square" | "tight" | "through") => Wrap::Square,
                Some("topAndBottom") => Wrap::TopAndBottom,
                _ => Wrap::Nothing,
            },
            side: crate::wrap_side(s.child("wrap").and_then(|w| w.attr("side"))),
            behind: style.0.get("z-index").is_some_and(|z| z.starts_with('-')),
            depth: style.0.get("z-index").and_then(|z| z.trim().parse::<i32>().ok()).map_or(0, |z| z as u32 & 0x7FFF_FFFF),
            distance: [0., 9., 0., 9.],
            contour: s.child("wrap").and_then(|w| w.attr("type")).filter(|t| matches!(*t, "tight" | "through")).and_then(|t| followed(Contour::of_vml(s.attr("wrapcoords")?, t == "through"))),
        }
    })
}
fn vml_size(s: &Node, style: &VmlStyle) -> (f32, f32) {
    match ooxml::vml::own_box(s, false) {
        Some(b) => (b[2] as f32, b[3] as f32),
        None => (style.length("width").unwrap_or(0.).max(0.), style.length("height").unwrap_or(0.).max(0.)),
    }
}
/// Size, place and alternative text of an old drawing that is a single shape.
pub(crate) fn vml_place(s: &Node) -> (f32, f32, Option<Anchor>, String) {
    let style = VmlStyle::from_node(s);
    let (w, h) = vml_size(s, &style);
    (w, h, vml_anchor(s, &style), s.attr("alt").unwrap_or("").to_string())
}
fn is_vml_shape(x: &Node) -> bool {
    matches!(&*x.name, "shape" | "rect" | "roundrect" | "oval" | "line" | "polyline" | "curve" | "arc" | "image")
}
/// Pair of numbers `a,b`.
fn pair(n: &Node, k: &str) -> Option<(f32, f32)> {
    let (a, b) = n.attr(k)?.split_once(',')?;
    let f = |s: &str| s.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<f32>().ok().filter(|x| x.is_finite());
    Some((f(a)?, f(b)?))
}

struct DocReader<'a> {
    q: &'a mut Package,
    extra: &'a Parts,
    /// Tracked change containing what is being read.
    revision: Option<Arc<Revision>>,
    has_changes: bool,
    e: Styles,
    n: Numbering,
    rels: Relationships,
    /// Those of the pictures of its bullets.
    bullet_rels: Relationships,
    fields: Vec<Field>,
    notes: Vec<Note>,
    /// Note content by (endnote, id), and their relationships.
    origin: HashMap<(bool, String), Node>,
    notes_rels: [Relationships; 2],
    note_count: [i64; 2],
    notes_format: [String; 2],
    note_mark: Option<String>,
    /// Identifier of each comment and its position in the list.
    comments: HashMap<String, usize>,
    /// Those that span what is being read.
    open: Vec<String>,
    /// Those of them that have something inside.
    covering: std::collections::HashSet<String>,
    /// What each paragraph finds open, by its identifier. When one is read alone, it is given.
    spans: Spans,
    last_span: Option<Arc<Span>>,
    alone: bool,
    /// In a cell that another one covers.
    covered: bool,
    /// Those that end in the paragraph being read, and those of a point that wait for its text.
    closed: std::collections::HashSet<String>,
    waiting: Vec<String>,
    /// The phonetic guide over the text that is being read.
    ruby: Option<Arc<Ruby>>,
    guides: u32,
    images: Images,
    warnings: BTreeSet<String>,
    linked_boxes: bool,
    depth: usize,
    /// Degrees that the groups being read are turned.
    around: f32,
    diagrams: ooxml::smartart::Budget,
    known_charts: ooxml::chart::modern::Known,
    signatures: ooxml::signature_line::Pictures<Arc<Vec<u8>>>,
    vml_types: ooxml::vml::Types,
    /// Of the documents inside this one.
    left: crate::alt_chunk::Left,
    alt_chunks: bool,
    /// Those of the usual text, for the web pages inside of it.
    usual_styles: Option<Vec<Node>>,
    in_note: bool,
    /// Inside deleted text: only field boundaries count.
    deleted: bool,
    /// Of the paragraph being read.
    fonts: Vec<Font>,
    /// Content control being read, if it can be filled in.
    form: u32,
    /// Inside a placeholder that is not filled in.
    placeholder: bool,
    /// Inside something that nobody wrote: a hint, or what a field says.
    hint: bool,
    forms: bool,
    sections: Vec<SectionPart>,
    /// Sections of pages that end after so many blocks of the body, with their properties.
    section_ends: Vec<(usize, Node)>,
    /// Before Word 2013 the indent of a table is that of its text, not of its edge.
    indent_of_text: bool,
    /// `w:gutterAtTop`.
    gutter_top: bool,
}

/// The comments that begin before a paragraph and go on in it: all of them, and those that already
/// have some text. Also whether it is inside what a field says.
#[derive(Debug, Default, PartialEq)]
pub struct Span {
    open: Vec<String>,
    covering: std::collections::HashSet<String>,
    /// There are more than are kept: the paragraph is not read alone.
    pub(crate) many: bool,
    computed: bool,
}
impl Span {
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
}
pub type Spans = HashMap<u32, Arc<Span>>;
/// With more open at once than these, it is only known that there are many.
const MAX_OPEN: usize = 20;

fn emu(n: &Node, k: &str) -> f32 {
    n.num::<f32>(k).filter(|x| x.is_finite()).unwrap_or(0.) / EMU
}

fn compatible(b: &[u8]) -> bool {
    ooxml::stand_in::of(b).is_some() ||
        b.starts_with(b"\x89PNG")
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || b.starts_with(b"GIF8")
        || b.starts_with(b"BM")
        || b.starts_with(b"II*\0")
        || b.starts_with(b"MM\0*")
        || b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP")
        // Metafiles: EMF, WMF with and without a header, and compressed.
        || b.starts_with(&[1, 0, 0, 0]) && b.get(40..44) == Some(b" EMF")
        || b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A])
        || matches!(b, [1 | 2, 0, 9, 0, 0, 1 | 3, ..])
        || b.starts_with(&[0x1F, 0x8B, 8])
        || ooxml::parts::is_svg(b)
}

fn named_section(x: &Node) -> Option<NamedSection> {
    let p = x.child("sdtPr")?;
    let val = |k: &str| p.child(k).and_then(|x| x.attr("val"));
    NamedSection::read(val("tag"), val("alias"), val("lock"), |k| p.attr(k).map(String::from))
}
/// If a content control holds the text of a placeholder, still not filled in.
fn placeholder(x: &Node) -> bool {
    x.child("sdtPr").is_some_and(|p| p.child("showingPlcHdr").is_some() && p.child("tag").and_then(|t| t.attr("val")) == Some(ooxml::word_fields::PLACEHOLDER_TAG))
}
/// If a content control is one to fill in, and not a picture or a table of contents.
pub(crate) fn fillable(x: &Node) -> bool {
    x.is("sdt") && named_section(x).is_none() && x.child("sdtPr").is_none_or(|p| !p.children.iter().any(|h| matches!(&*h.name, "docPartObj" | "docPartList" | "picture" | "group" | "equation" | "citation" | "bibliography" | "repeatingSection" | "repeatingSectionItem")))
}

impl DocReader<'_> {
    fn enter_form(&mut self, x: &Node) {
        if fillable(x) {
            self.form = x.id;
        }
    }
    fn warn(&mut self, s: &str) {
        if self.warnings.len() < 100 {
            self.warnings.insert(s.into());
        }
    }

    fn blocks(&mut self, n: &Node, est: &[&Node]) -> Vec<Block> {
        let mut v = vec![];
        self.depth += 1;
        if self.depth > MAX_NESTING {
            self.warn("contenido demasiado anidado, no visible");
        } else {
            self.blocks_in(n, est, &mut v);
        }
        self.depth -= 1;
        v
    }
    fn blocks_in(&mut self, n: &Node, est: &[&Node], v: &mut Vec<Block>) {
        for x in &n.children {
            self.block(x, est, v);
        }
    }
    fn block(&mut self, x: &Node, est: &[&Node], v: &mut Vec<Block>) {
        match &*x.name {
            "p" => {
                let p = self.paragraph(x, est);
                v.push(Block::Paragraph(p));
                if let Some(s) = x.path(&["pPr", "sectPr"]).filter(|_| self.depth == 0) {
                    self.section_ends.push((v.len(), s.clone()));
                }
            }
            "tbl" => {
                if let Some(t) = self.table(x) {
                    v.push(Block::Table(t));
                }
            }
            "sdt" => {
                let named = named_section(x).map(|section| {
                    self.sections.push(SectionPart { id: x.id, section, first: 0 });
                    self.sections.len() - 1
                });
                if named.is_some_and(|k| self.sections[k].section.hidden) {
                    return;
                }
                if let (Some(k), Some(c)) = (named, x.child("sdtContent")) {
                    let from = v.len();
                    self.blocks_in(c, est, v);
                    let first = &mut self.sections[k].first;
                    paragraphs(&v[from..], &mut |p| {
                        if *first == 0 {
                            *first = p.id;
                        }
                    });
                } else if let Some(c) = x.child("sdtContent") {
                    let outer = self.form;
                    self.enter_form(x);
                    self.blocks_in(c, est, v);
                    self.form = outer;
                }
            }
            "ins" | "moveTo" | "customXml" | "smartTag" => self.blocks_in(x, est, v),
            "altChunk" => self.alt_chunk(x, v),
            COUNT_AGAIN if self.alone => drop(self.n.own_count()),
            "oMathPara" => {
                let mut p = Paragraph::default();
                let prop = Arc::new(self.e.paragraph(None, est).1);
                p.end = prop.clone();
                p.prop.align = Align::Center;
                self.equation(x, &prop, &mut p.chunks);
                v.push(Block::Paragraph(p));
            }
            _ => {}
        }
    }

    /// The text of another document, which is not written in.
    fn alt_chunk(&mut self, x: &Node, v: &mut Vec<Block>) {
        self.alt_chunks = true;
        let part = x.rel("id").and_then(|i| self.rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone());
        match part.and_then(|p| self.chunk_blocks(&p)) {
            Some(b) => v.extend(b),
            None => self.warn("contenido incrustado no visible"),
        }
    }
    fn chunk_blocks(&mut self, part: &str) -> Option<Vec<Block>> {
        // Turned into a DOCX only once, while the document is open.
        let key = |plain: bool| format!("\0alt{plain} {part}");
        let known = [true, false].into_iter().find_map(|plain| Some((self.images.get(&key(plain))?.clone()?, plain)));
        let (bytes, plain, left) = match known {
            Some((b, plain)) => (b.clone(), plain, self.left.one_more(b.len())?),
            None => {
                let (r, left) = crate::alt_chunk::read(self.q, part, &self.left)?;
                self.images.insert(key(r.plain), Some(r.bytes.clone()));
                (r.bytes, r.plain, left)
            }
        };
        let mut q = left.package(bytes).ok()?;
        let of = q.primary().ok()?;
        // Read from the package, its elements have no number: there is nothing to change by them.
        let n = q.xml(&of).ok()?;
        let mut extra = Parts::new();
        if plain {
            let named = |r: &ooxml::Relationships| r.values().find(|r| r.kind == "styles").map(|r| r.target.clone());
            if let (Some(own), Some(host)) = (named(&q.relationships(&of)), named(&self.rels)) {
                if self.usual_styles.is_none() {
                    let of = |x: &Node| crate::alt_chunk::usual_styles(x);
                    self.usual_styles = Some(self.extra.get(&host).map(of).or_else(|| self.q.xml(&host).ok().map(|x| of(&x))).unwrap_or_default());
                }
                let host = self.usual_styles.as_ref()?;
                // Each one has its own.
                if !left.take(host) {
                    return None;
                }
                if let Ok(x) = q.xml(&own) {
                    extra.insert(own, crate::alt_chunk::styles_with(x, host));
                }
            }
        }
        // Its notes go on after those that there are.
        let before = (self.notes.len(), self.note_count);
        let mut within = Within { left: left.clone(), notes: std::mem::take(&mut self.notes), count: self.note_count };
        let d = Document::read_inside(&mut q, &of, &n, &mut HashMap::new(), &extra, Among::Within(&mut within));
        (self.notes, self.note_count) = (within.notes, within.count);
        // Without all of it, it is not known what is missing.
        let Some(d) = d.ok().filter(|_| !left.is_spent()) else {
            self.notes.truncate(before.0);
            self.note_count = before.1;
            return None;
        };
        d.warnings.iter().for_each(|w| self.warn(w));
        self.has_changes |= d.has_changes;
        Some(crate::alt_chunk::blocks(d))
    }

    fn equation(&mut self, n: &Node, prop: &Arc<PropC>, v: &mut Vec<Run>) {
        for (i, (e, id)) in crate::formulas::read(n).into_iter().enumerate() {
            if i > 0 {
                self.put(v, prop, RunContent::LineBreak, 0, false);
            }
            self.put(v, prop, RunContent::Equation(Arc::new(e)), id, false);
        }
    }

    /// Adds content and records which element it comes from.
    fn put(&mut self, v: &mut Vec<Run>, p: &Arc<PropC>, c: RunContent, id: u32, text: bool) {
        let len = c.len() as u32;
        if len > 0 {
            let form = self.fields.iter().rev().map(|k| k.form).find(|f| *f != 0).unwrap_or(self.form);
            self.forms |= form != 0;
            self.fonts.push(Font { id, len, text, form, deleted: self.deleted });
        }
        set(v, p, c);
    }
    fn paragraph(&mut self, n: &Node, est: &[&Node]) -> Paragraph {
        let before = std::mem::take(&mut self.fonts);
        if self.alone {
            if let Some(s) = self.spans.get(&n.id) {
                (self.open, self.covering, self.hint) = (s.open.clone(), s.covering.clone(), s.computed);
            }
        } else if n.id != 0 && (!self.open.is_empty() || self.in_result()) {
            let computed = self.in_result();
            // Many in a row are inside the same ones.
            let many = self.open.len() > MAX_OPEN;
            let s = if many { Span { many, computed, ..Default::default() } } else { Span { open: self.open.clone(), covering: self.covering.clone(), many, computed } };
            let s = self.last_span.take().filter(|x| **x == s).unwrap_or_else(|| Arc::new(s));
            self.last_span = Some(s.clone());
            self.spans.insert(n.id, s);
        }
        let points = (std::mem::take(&mut self.closed), std::mem::take(&mut self.waiting));
        let empty = Node::default();
        let pp = n.child("pPr").unwrap_or(&empty);
        self.has_changes |= pp.child("pPrChange").is_some();
        let id = pp.child("pStyle").and_then(|s| s.attr("val"));
        let (mut p, base) = self.e.paragraph(id, est);
        let style_num = p.num;
        // The numbering one first, which yields to the paragraph's own indent.
        let mut direct = p.clone();
        self.e.apply_para(&mut direct, pp);
        p.num = direct.num;
        if let Some((id, l)) = p.num {
            let l = if p.num == style_num && pp.child("numPr").is_none() {
                self.n.level_for_style(id, &p.style).unwrap_or(l)
            } else {
                l
            };
            p.num = Some((id, l));
            if let Some(x) = self.n.level(id, l).and_then(|n| n.ppr.clone()) {
                let fixed = p.num;
                self.e.apply_para(&mut p, &x);
                p.num = fixed;
            }
        }
        let num = p.num;
        self.e.apply_para(&mut p, pp);
        p.num = num;
        let mut end = base.clone();
        let mark_revision = pp.child("rPr").and_then(|r| r.child("del").or(r.child("ins"))).map(|x| {
            self.has_changes = true;
            Arc::new(revision(x, if x.is("ins") { RevisionKind::Inserted } else { RevisionKind::Deleted }))
        });
        if let Some(r) = pp.child("rPr") {
            if let Some(s) = r.child("rStyle").and_then(|s| s.attr("val")) {
                self.e.character(&mut end, s);
            }
            self.e.apply_char(&mut end, r);
        }
        let mark = p.num.filter(|_| !self.covered).and_then(|(id, l)| {
            let (text, number) = self.n.next_mark(id, l, crate::lang::name(end.lang).as_deref().unwrap_or_default())?;
            let nv = self.n.level(id, l)?.clone();
            let mut c = end.clone();
            c.underline = None;
            if let Some(r) = &nv.rpr {
                self.e.apply_char(&mut c, r);
            }
            c.hidden = false;
            if ooxml::symbol_fonts::is(&c.font) {
                c.font = base.font.clone();
            }
            let picture = nv.picture.and_then(|i| self.bullet(i, c.size));
            Some(Mark { text, picture, number, prop: c.into(), align: nv.align, tab: nv.tab, space: nv.space })
        });
        let mut chunks = vec![];
        self.content(n, &base, None, &mut chunks);
        crate::formulas::fit(n, &mut p, &chunks);
        // A field that is never closed would hide the rest of the document.
        if let Some(i) = self.fields.iter().position(|k| !k.result || k.kind != FieldKind::Other) {
            let k = self.fields.drain(i..).next();
            self.warn("campo sin cerrar: puede faltar o sobrar texto");
            let c = Arc::new(base.clone());
            match k.as_ref().map_or(FieldKind::Other, |k| field_kind(&k.instr)) {
                FieldKind::Page => self.put(&mut chunks, &c, RunContent::PageNum, 0, false),
                FieldKind::Pages => self.put(&mut chunks, &c, RunContent::PageCount, 0, false),
                FieldKind::Live => {
                    if let Some(k) = k {
                        self.put(&mut chunks, &c, live_field(&k.instr, k.locked, k.cache), 0, false)
                    }
                }
                FieldKind::Other => {}
            }
        }
        let waiting = std::mem::replace(&mut self.waiting, points.1);
        if !waiting.is_empty() {
            match chunks.iter().position(|t| matches!(&t.content, RunContent::Text(s) if !s.trim().is_empty())) {
                Some(k) => comment_word(&mut chunks, k, false, &waiting),
                None => waiting.iter().for_each(|i| add_comment(&mut end, i)),
            }
        }
        self.closed = points.0;
        let fonts = std::mem::replace(&mut self.fonts, before);
        // Only needed for editing.
        let fonts = if n.id == 0 { vec![] } else { fonts };
        Paragraph { prop: p, chunks, end: end.into(), mark, id: n.id, fonts, mark_revision }
    }

    fn content(&mut self, n: &Node, base: &PropC, link: Option<&Arc<str>>, v: &mut Vec<Run>) {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            self.warn("contenido demasiado anidado, no visible");
            self.depth -= 1;
            return;
        }
        for x in &n.children {
            match &*x.name {
                "r" => self.run(x, base, link, v),
                "commentRangeStart" => {
                    if let Some(i) = x.attr("id").and_then(|i| self.comments.get(i)).filter(|i| !self.open.contains(&i.to_string())) {
                        self.open.push(i.to_string());
                    }
                }
                "commentRangeEnd" => {
                    let k = x.attr("id").and_then(|i| self.comments.get(i)).map(|i| i.to_string());
                    self.open.retain(|i| Some(i) != k.as_ref());
                    // One that ends where it begins is on no text: LibreOffice writes them so in ODT.
                    self.closed.extend(k.filter(|k| self.covering.remove(k)));
                }
                "hyperlink" => {
                    let d: Option<Arc<str>> = x
                        .rel("id")
                        .and_then(|i| self.rels.get(i))
                        .map(|r| r.target.clone())
                        .or_else(|| x.attr("anchor").map(|a| format!("#{a}")))
                        .map(Into::into);
                    self.content(x, base, d.as_ref().or(link), v);
                }
                "ins" | "moveTo" | "del" | "moveFrom" => {
                    self.has_changes = true;
                    let deletes = x.is("del") || x.is("moveFrom");
                    let r = Arc::new(revision(x, if deletes { RevisionKind::Deleted } else { RevisionKind::Inserted }));
                    // What is deleted inside something inserted is still deleted.
                    let before = (self.revision.clone(), self.deleted);
                    if deletes || !self.deleted {
                        self.revision = Some(r);
                    }
                    self.deleted |= deletes;
                    self.content(x, base, link, v);
                    (self.revision, self.deleted) = before;
                }
                "sdt" => {
                    if let Some(c) = x.child("sdtContent") {
                        let outer = (self.form, self.placeholder, self.hint);
                        self.enter_form(x);
                        self.placeholder |= placeholder(x);
                        self.hint |= x.child("sdtPr").is_some_and(|p| p.child("showingPlcHdr").is_some());
                        self.content(c, base, link, v);
                        (self.form, self.placeholder, self.hint) = outer;
                    }
                }
                "smartTag" | "customXml" | "dir" | "bdo" => self.content(x, base, link, v),
                "fldSimple" => {
                    let i = x.attr("instr").unwrap_or("").to_string();
                    match field_kind(&i) {
                        FieldKind::Other => {
                            let outer = self.hint;
                            self.hint |= !written(&i);
                            self.content(x, base, field_link(&i).as_ref().or(link), v);
                            self.hint = outer;
                        }
                        // Struck out whole, as the ones with marks.
                        t if x.child("del").is_some() && x.all_items("r").next().is_none() => {
                            self.has_changes = true;
                            let mut c = base.clone();
                            if let Some(r) = x.find("rPr") {
                                self.e.apply_char(&mut c, r);
                            }
                            c.change = x.child("del").map(|m| Arc::new(revision(m, RevisionKind::Deleted)));
                            let what = match t {
                                FieldKind::Page => RunContent::PageNum,
                                FieldKind::Live => live_field(&i, crate::fields::locked(x.attr("fldLock")), x.children.iter().flat_map(|m| m.all_items("r")).flat_map(|r| r.all_items("delText")).map(|t| t.text.as_str()).collect()),
                                _ => RunContent::PageCount,
                            };
                            self.put(v, &c.into(), RunContent::Gone(what.into()), 0, false);
                        }
                        t => {
                            let mut c = base.clone();
                            if let Some(r) = x.find("rPr") {
                                self.e.apply_char(&mut c, r);
                            }
                            // What is inserted may also be only its result.
                            let new = x.children.iter().find(|m| matches!(&*m.name, "ins" | "moveTo"));
                            c.change = self.revision.clone().or_else(|| new.map(|m| Arc::new(revision(m, RevisionKind::Inserted))));
                            self.has_changes |= new.is_some();
                            let said = new.filter(|_| x.all_items("r").next().is_none()).unwrap_or(x);
                            let k = match t {
                                FieldKind::Page => RunContent::PageNum,
                                FieldKind::Live => live_field(&i, crate::fields::locked(x.attr("fldLock")), said.all_items("r").flat_map(|r| r.all_items("t")).map(|t| t.text.as_str()).collect()),
                                _ => RunContent::PageCount,
                            };
                            let id = said.all_items("r").flat_map(|r| &r.children).find(|t| t.is("t")).map_or(0, |t| t.id);
                            self.put(v, &c.into(), k, id, false);
                        }
                    }
                }
                "oMath" | "oMathPara" => self.equation(x, &Arc::new(base.clone()), v),
                _ => {}
            }
        }
        self.depth -= 1;
    }

    /// In what a field that somebody did not write says.
    fn in_result(&self) -> bool {
        self.fields.iter().any(|k| k.result && !written(&k.instr))
    }
    fn run(&mut self, n: &Node, base: &PropC, link: Option<&Arc<str>>, v: &mut Vec<Run>) {
        let mut c = base.clone();
        c.screen_only = self.placeholder;
        c.computed = self.hint || self.in_result();
        if let Some(r) = n.child("rPr") {
            if let Some(s) = r.child("rStyle").and_then(|s| s.attr("val")) {
                self.e.character(&mut c, s);
            }
            self.e.apply_char(&mut c, r);
        }
        if !self.open.is_empty() {
            c.comment = Some(self.open.join(" ").into());
        }
        c.change = self.revision.clone().or_else(|| {
            let x = n.child("rPr")?.child("rPrChange")?;
            self.has_changes = true;
            Some(Arc::new(revision(x, RevisionKind::Format)))
        });
        c.ruby = self.ruby.clone();
        c.link = link.cloned().or_else(|| self.fields.iter().rev().find_map(|k| k.link.clone()));
        let c = Arc::new(c);
        self.pieces(n, &c, v);
        if !self.open.is_empty() && v.last().is_some_and(|t| t.prop.comment == c.comment) {
            for i in &self.open {
                if !self.covering.contains(i) {
                    self.covering.insert(i.clone());
                }
            }
        }
    }

    fn pieces(&mut self, n: &Node, c: &Arc<PropC>, v: &mut Vec<Run>) {
        for x in &n.children {
            match &*x.name {
                "commentReference" => {
                    // On no text, as LibreOffice makes them if nothing is selected: it is shown on the word
                    // before it or, if there is none, on the first one of the paragraph.
                    let Some(i) = x.attr("id").and_then(|i| self.comments.get(i)).map(|i| i.to_string()) else { continue };
                    if self.open.contains(&i) || self.closed.contains(&i) {
                        continue;
                    }
                    let seen = |t: &Run| matches!(&t.content, RunContent::Text(s) if !s.trim().is_empty()) && t.prop.change.as_ref().is_none_or(|c| c.kind != RevisionKind::Deleted);
                    match v.iter().rev().take(LOOK_BACK).position(seen) {
                        Some(k) => comment_word(v, v.len() - 1 - k, true, &[i]),
                        None if self.waiting.len() < MAX_AT_POINT && !self.waiting.contains(&i) => self.waiting.push(i),
                        None => {}
                    }
                }
                "fldChar" => match x.attr("fldCharType") {
                    Some("begin") if self.fields.len() < 100 => {
                        self.fields.push(Field { instr: String::new(), locked: crate::fields::locked(x.attr("fldLock")), result: false, kind: FieldKind::Other, link: None, control: x.child("ffData").and_then(control), form: if x.child("ffData").is_some() { x.id } else { 0 }, cache: String::new() })
                    }
                    Some("separate") => {
                        if let Some(k) = self.fields.last_mut() {
                            k.result = true;
                            k.kind = field_kind(&k.instr);
                            k.link = field_link(&k.instr);
                        }
                    }
                    Some("end") => {
                        if let Some(k) = self.fields.pop() {
                            let inside = self.fields.iter().all(|k| k.result && k.kind == FieldKind::Other);
                            match field_kind(&k.instr) {
                                _ if c.hidden => {}
                                k_of if self.deleted => {
                                    let what = match k_of {
                                        FieldKind::Page => RunContent::PageNum,
                                        FieldKind::Pages => RunContent::PageCount,
                                        FieldKind::Live => live_field(&k.instr, k.locked, k.cache),
                                        FieldKind::Other => continue,
                                    };
                                    if inside {
                                        self.put(v, c, RunContent::Gone(what.into()), 0, false);
                                    }
                                }
                                // Its end stands for all of it (`shown_field`).
                                FieldKind::Page if inside => self.put(v, c, RunContent::PageNum, x.id, false),
                                FieldKind::Pages if inside => self.put(v, c, RunContent::PageCount, x.id, false),
                                FieldKind::Live if inside => self.put(v, c, live_field(&k.instr, k.locked, k.cache), x.id, false),
                                FieldKind::Other if inside => {
                                    if let Some(t) = k.control {
                                        let outer = std::mem::replace(&mut self.form, k.form);
                                        self.put(v, c, RunContent::Text(t), 0, false);
                                        self.form = outer;
                                    } else if let Some(t) = ooxml::word_fields::button_text(&k.instr).filter(|_| !k.result) {
                                        self.put(v, c, RunContent::Text(t), 0, false);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                },
                "instrText" | "delInstrText" => {
                    if let Some(k) = self.fields.last_mut().filter(|k| !k.result && k.instr.len() < 10_000) {
                        k.instr.push_str(&x.text);
                    }
                }
                "t" | "delText" if matches!(self.fields.last(), Some(k) if k.result && k.kind == FieldKind::Live) => {
                    if let Some(k) = self.fields.last_mut().filter(|k| k.cache.len() < 2000) {
                        k.cache.push_str(&x.text);
                    }
                }
                // Inside the instructions of a field, or the result of one that is recalculated.
                _ if self.fields.iter().any(|k| !k.result || k.kind != FieldKind::Other) => {}
                // That of a text moved away is as any other.
                "delText" | "t" if self.deleted && !c.hidden => self.put(v, c, RunContent::Text(x.text.clone()), x.id, true),
                "tab" if self.deleted && !c.hidden => self.put(v, c, RunContent::Tab, x.id, false),
                "drawing" | "pict" | "object" if self.deleted && !c.hidden => {
                    // It is seen until the change is accepted, and so is the text it holds.
                    self.deleted = false;
                    let o: Vec<Object> = if x.is("drawing") { x.children.iter().filter_map(|a| self.drawing(a)).collect() } else { self.vml(x).into_iter().collect() };
                    self.deleted = true;
                    for o in o {
                        self.put(v, c, RunContent::Object(o.into()), x.id, false);
                    }
                }
                "br" | "cr" if self.deleted && !c.hidden => self.put(v, c, RunContent::Gone(RunContent::Text("\u{21b5}".into()).into()), 0, false),
                "footnoteReference" | "endnoteReference" if self.deleted && !c.hidden && !self.in_note => {
                    // The number it would have.
                    let k = x.is("endnoteReference") as usize;
                    if !matches!(x.attr("customMarkFollows"), Some("1" | "true" | "on")) {
                        let mark = number(self.note_count[k] + 1, &self.notes_format[k]);
                        let raised = Arc::new(PropC { position: 1, ..(**c).clone() });
                        self.put(v, &raised, RunContent::Gone(RunContent::Text(mark).into()), 0, false);
                    }
                }
                "ruby" if !c.hidden => {
                    let Some(b) = x.child("rubyBase") else { continue };
                    let outer = self.ruby.clone();
                    if outer.is_none() {
                        self.ruby = self.guide(x, c);
                    }
                    self.content(b, c, c.link.as_ref(), v);
                    self.ruby = outer;
                }
                "AlternateContent" if !c.hidden => {
                    let o = x.child("Choice").filter(|o| o.find("drawing").is_some() && self.shows_charts(o)).or(x.child("Fallback")).or(x.child("Choice"));
                    if let Some(o) = o {
                        self.pieces(o, c, v);
                    }
                }
                _ if c.hidden || self.deleted => {}
                "t" => self.put(v, c, RunContent::Text(x.text.clone()), x.id, true),
                "tab" | "ptab" => self.put(v, c, RunContent::Tab, x.id, false),
                "br" => {
                    let k = match x.attr("type") {
                        Some("page") => RunContent::PageBreak,
                        Some("column") => RunContent::ColumnBreak,
                        _ => RunContent::LineBreak,
                    };
                    self.put(v, c, k, x.id, false)
                }
                "cr" => self.put(v, c, RunContent::LineBreak, x.id, false),
                "noBreakHyphen" => self.put(v, c, RunContent::Text("\u{2011}".into()), x.id, false),
                "softHyphen" => self.put(v, c, RunContent::Text("\u{AD}".into()), x.id, false),
                "sym" => {
                    let k = x.attr("char").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
                    if let Some(k) = k {
                        let k = if (k as u32) < 0x100 { char::from_u32(0xF000 + k as u32).unwrap_or(k) } else { k };
                        self.put(v, c, RunContent::Text(x.attr("font").map_or_else(|| symbol(k), |f| symbol_of(f, k)).into()), x.id, false);
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    if let Some(i) = x.attr("id") {
                        self.note(x.is("endnoteReference"), i.to_string(), c, v, matches!(x.attr("customMarkFollows"), Some("1" | "true" | "on")), x.id);
                    }
                }
                "footnoteRef" | "endnoteRef" => {
                    if let Some(m) = self.note_mark.clone() {
                        self.put(v, c, RunContent::Text(m), 0, false);
                    }
                }
                "drawing" => {
                    for a in &x.children {
                        if let Some(o) = self.drawing(a) {
                            let own = self.link_of_drawing(a).map(|l| Arc::new(PropC { link: Some(l), ..PropC::clone(c) }));
                            self.put(v, own.as_ref().unwrap_or(c), RunContent::Object(o.into()), x.id, false);
                        }
                    }
                }
                "pict" | "object" => {
                    if let Some(o) = self.vml(x) {
                        self.put(v, c, RunContent::Object(o.into()), x.id, false);
                    }
                }
                _ => {}
            }
        }
    }

    /// The guide of a `w:ruby`, if it says something.
    fn guide(&mut self, x: &Node, base: &PropC) -> Option<Arc<Ruby>> {
        let rt = x.child("rt")?;
        let text: String = rt.children.iter().flat_map(|r| if r.is("r") { std::slice::from_ref(r) } else { &r.children[..] }).filter(|r| r.is("r")).flat_map(|r| &r.children).filter(|t| t.is("t") || t.is("delText")).flat_map(|t| t.text.chars()).take(LONGEST).collect();
        if text.trim().is_empty() {
            return None;
        }
        let pr = x.child("rubyPr");
        let half = |n: &str| pr?.child(n)?.attr("val")?.parse::<f32>().ok().map(|v| v / 2.).filter(|v| (0.5..=400.).contains(v));
        // What is over the text is not underlined nor struck out with it.
        let mut c = PropC { underline: None, overline: None, strike: false, double_strike: false, background: None, position: 0, raise: 0., comment: None, link: None, size: base.size / 2., ..base.clone() };
        c.size = half("hps").unwrap_or(c.size);
        if let Some(r) = rt.find("rPr") {
            if let Some(s) = r.child("rStyle").and_then(|s| s.attr("val")) {
                self.e.character(&mut c, s);
            }
            self.e.apply_char(&mut c, r);
        }
        let align = pr.and_then(|p| p.child("rubyAlign")?.attr("val")).map(RubyAlign::from_word).unwrap_or_default();
        // The elements of what is not being edited have no numbers.
        self.guides += 1;
        let id = if x.id == 0 { self.guides | 1 << 31 } else { x.id };
        Some(Arc::new(Ruby { id, text, prop: Arc::new(c), raise: half("hpsRaise"), align }))
    }
    /// A section has ended: the notes that are counted in each one start again.
    fn restart_notes(&mut self, rules: &[NoteRules; 2]) {
        for (n, r) in self.note_count.iter_mut().zip(rules) {
            if r.restart == NoteRestart::Section {
                *n = r.start - 1;
            }
        }
    }
    fn note(&mut self, end: bool, id: String, c: &Arc<PropC>, v: &mut Vec<Run>, own_marker: bool, node: u32) {
        if self.in_note {
            return;
        }
        let Some(n) = self.origin.remove(&(end, id)) else { return };
        let k = end as usize;
        let mark = if own_marker {
            String::new()
        } else {
            self.note_count[k] += 1;
            number(self.note_count[k], &self.notes_format[k])
        };
        let rels = std::mem::replace(&mut self.rels, self.notes_rels[k].clone());
        let fields = std::mem::take(&mut self.fields);
        self.note_mark = Some(mark.clone());
        self.in_note = true;
        // The note is another text: it is not inside the comments or changes of its reference.
        let open = std::mem::take(&mut self.open);
        let revision = self.revision.take();
        let blocks = self.blocks(&n, &[]);
        (self.open, self.revision) = (open, revision);
        self.in_note = false;
        self.note_mark = None;
        self.fields = fields;
        self.rels = rels;
        self.notes.push(Note { mark, blocks, final_: end, id: n.attr("id").unwrap_or("").to_string() });
        self.put(v, c, RunContent::Note(self.notes.len() - 1), node, false);
    }

    /// The picture of a bullet, as tall as the letters: like in Word, what counts of its size is its shape.
    fn bullet(&mut self, i: i64, height: f32) -> Option<Arc<Object>> {
        let (id, shape) = self.n.pictures.get(&i)?.clone();
        let rels = std::mem::take(&mut self.bullet_rels);
        let rels = std::mem::replace(&mut self.rels, rels);
        let drawing = self.image(&id);
        self.bullet_rels = std::mem::replace(&mut self.rels, rels);
        matches!(drawing, Drawing::Image { .. }).then(|| Arc::new(Object { width: height * shape, height, anchor: None, drawing, alt: String::new(), around: [0.; 4], map: None }))
    }
    fn image(&mut self, id: &str) -> Drawing {
        let Some(r) = self.rels.get(id).cloned() else { return Drawing::Stub(ooxml::word("Imagen no encontrada").into()) };
        if r.external {
            if let Some(data) = self.q.linked(&r.target).filter(|b| compatible(b)) {
                return Drawing::Image { data, clip: [0.; 4], look: Default::default() };
            }
            self.warn(ooxml::outside::warning(&r.target));
            return Drawing::Stub(ooxml::outside::label(&r.target).into());
        }
        if !self.images.contains_key(&r.target) {
            let b = self.q.shared(&r.target).ok().filter(|b| compatible(b));
            self.images.insert(r.target.clone(), b);
        }
        match &self.images[&r.target] {
            Some(d) => Drawing::Image { data: d.clone(), clip: [0.; 4], look: Default::default() },
            None => {
                // A target without a short extension names no format (and may be long).
                let ext = r.target.rsplit_once('.').map(|x| x.1).filter(|e| e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("").to_uppercase();
                self.warn(&format!("imagen {ext} no compatible"));
                Drawing::Stub(ooxml::word("Imagen {} no compatible").replace("{}", &ext))
            }
        }
    }

    /// A picture as its box says: turned or mirrored.
    fn pic(&mut self, n: &Node) -> Drawing {
        let d = self.upright_pic(n);
        let (turn, flip) = crate::art::placed(n.child("spPr"));
        if turn == 0. && flip == (false, false) || matches!(d, Drawing::Stub(_) | Drawing::Art(_)) { d } else { Drawing::Placed(Box::new(d), turn, flip) }
    }
    fn upright_pic(&mut self, n: &Node) -> Drawing {
        let f = n.child("blipFill");
        let blip = f.and_then(|f| f.child("blip"));
        let svg = blip.and_then(ooxml::parts::svg_blip);
        let Some(id) = blip.and_then(ooxml::outside::named).or(svg) else {
            return Drawing::Stub(ooxml::word("Imagen").into());
        };
        let mut d = self.image(id);
        // Without its PNG, or with one that cannot be shown, the SVG it was made from.
        if let (Drawing::Stub(_), Some(s)) = (&d, svg) {
            d = self.image(s);
        }
        let washout = f.and_then(|f| f.child("blip")).is_some_and(crate::watermark::washed_dml);
        if let (Drawing::Image { clip, .. }, Some(s)) = (&mut d, f.and_then(|f| f.child("srcRect"))) {
            for (i, k) in ["l", "t", "r", "b"].iter().enumerate() {
                clip[i] = (s.num::<f32>(k).filter(|x| x.is_finite()).unwrap_or(0.) / 100_000.).clamp(0., 0.95);
            }
            *clip = ooxml::picture::some_seen(*clip);
        }
        if let (Drawing::Image { look, .. }, Some(b), false) = (&mut d, blip, washout) {
            *look = ooxml::picture::Look::themed(b, &self.e.theme);
        }
        // Cut to a shape, or with a shadow and the like: it is what fills that shape.
        if let (Some(sp), Drawing::Image { .. }, false) = (n.child("spPr").filter(|s| crate::art::dressed(s)), &d, washout) {
            let ln = sp.child("ln");
            let thickness = ln.and_then(|l| l.num::<f32>("w")).filter(|w| w.is_finite()).map_or(0.75, |w| ooxml::shapes::seen_width(w / EMU, 0.25, 50.));
            let line = crate::art::line(ln, &self.e.theme, thickness, None, false);
            return Drawing::Art(Box::new(crate::art::art(sp, &self.e.theme, None, line, Some(Box::new(d)), Default::default())));
        }
        // With a border, it goes inside a frame.
        let ln = n.path(&["spPr", "ln"]);
        // One with a gradient is seen in its first colour, as in LibreOffice.
        let fill = ln.and_then(|l| l.child("solidFill").or_else(|| l.path(&["gradFill", "gsLst", "gs"])));
        let color = fill.and_then(|f| self.e.theme.color_dml(f));
        if let (Some(c), false) = (color, matches!(d, Drawing::Stub(_))) {
            let g = ln.and_then(|l| l.num::<f32>("w")).filter(|w| w.is_finite()).map_or(0.75, |w| ooxml::shapes::seen_width(w / EMU, 0.25, 50.));
            let dash = ln.and_then(ooxml::dash::of).filter(|d| *d != "solid").map(|d| d.chars().take(20).collect::<String>().into());
            return Drawing::Figure { geometry: "rect".into(), dash, background: None, border: Some((g, c)), inside: Some(Box::new(d)) };
        }
        if washout {
            return Drawing::Washout(Box::new(d));
        }
        d
    }

    /// Whether the text of a box goes on in another (`wps:txbx id`) or comes from one (`wps:linkedTxbx`).
    fn box_link(&mut self, n: &Node) -> Option<BoxLink> {
        if let Some(l) = n.child("linkedTxbx") {
            let l = BoxLink { id: l.num("id")?, seq: l.num::<u32>("seq").filter(|s| *s > 0)? };
            self.linked_boxes = true;
            return Some(l);
        }
        Some(BoxLink { id: n.child("txbx")?.num("id")?, seq: 0 })
    }
    fn shape(&mut self, n: &Node) -> Drawing {
        let sp = n.child("spPr");
        let t = self.e.theme.clone();
        let sin = |p: Option<&Node>| p.is_some_and(|s| s.child("noFill").is_some());
        let style = |k: &str| n.path(&["style", k]).filter(|x| x.attr("idx") != Some("0")).and_then(|f| t.color_dml(f));
        let ln = sp.and_then(|s| s.child("ln"));
        let background = sp
            .and_then(|s| s.child("solidFill"))
            .and_then(|f| t.color_dml(f))
            .or_else(|| sp.and_then(|s| s.path(&["gradFill", "gsLst", "gs"])).and_then(|f| t.color_dml(f)))
            .or_else(|| if sin(sp) { None } else { style("fillRef") });
        let color = ln.and_then(|l| l.child("solidFill")).and_then(|f| t.color_dml(f)).or_else(|| if sin(ln) { None } else { style("lnRef") });
        let own = ln.and_then(|l| l.num::<f32>("w")).filter(|w| w.is_finite()).map(|w| w / EMU);
        let thickness = own.or_else(|| t.line_width(n.path(&["style", "lnRef"]))).map_or(0.75, |w| ooxml::shapes::seen_width(w, 0.25, 50.));
        let geo = sp.and_then(|s| s.child("prstGeom")).and_then(|g| g.attr("prst")).unwrap_or("rect");
        let body = n.child("bodyPr");
        let (rotation, flip) = crate::art::placed(sp);
        let letters = crate::art::Letters::of(body, rotation, flip, self.around);
        let art = sp.filter(|s| letters.turn != 0. || crate::art::needed(s, &t, style("lnRef").is_some()));
        let is_line = ooxml::shapes::is_line(geo);
        if is_line && art.is_none() {
            let rise = sp.and_then(|s| s.child("xfrm")).is_some_and(|x| {
                let on = |k: &str| matches!(x.attr(k), Some("1" | "true"));
                on("flipV") != on("flipH")
            });
            return Drawing::Line { thickness, color: color.unwrap_or(0), rise };
        }
        let m = |k: &str, d: f32| body.filter(|c| c.attr(k).is_some()).map_or(d, |c| emu(c, k)).clamp(0., 200.);
        let margin = [m("tIns", 3.6), m("rIns", 7.2), m("bIns", 3.6), m("lIns", 7.2)];
        let margin = sp.map_or(margin, |s| crate::art::text_margin(geo, margin, s, letters));
        // The margins are those of the shape: here, of the text already turned.
        let [mt, mr, mb, ml] = margin;
        let (turn, margin) = match body.and_then(|b| b.attr("vert")) {
            Some("vert" | "eaVert" | "wordArtVert" | "wordArtVertRtl" | "mongolianVert") => (1, [mr, mb, ml, mt]),
            Some("vert270") => (-1, [ml, mt, mr, mb]),
            _ => (0, margin),
        };
        let turned = |d: Drawing| if turn == 0 { d } else { Drawing::Turned(Box::new(d), turn) };
        let linked = self.box_link(n);
        let blocks = match n.path(&["txbx", "txbxContent"]) {
            Some(x) => {
                let fields = std::mem::take(&mut self.fields);
                let color = n.path(&["style", "fontRef"]).and_then(|f| t.color_dml(f));
                let mut b = self.blocks(x, &[]);
                self.fields = fields;
                if let Some(c) = color {
                    colorize(&mut b, c);
                }
                b
            }
            None => vec![],
        };
        let margin = if linked.is_none() && body.and_then(|b| b.attr("wrap")) == Some("none") { unwrapped(margin, &blocks) } else { margin };
        // WordArt: the letters, bent, are the drawing.
        if let (Some(sp), false) = (sp, is_line) {
            if let Some((w, fill, line)) = crate::art::warp(body, &blocks, n.path(&["txbx", "txbxContent"]), &t) {
                let bbox = Drawing::Rect { blocks, background: None, border: None, margin, vertical: box_vertical(body), ellipse: false, linked };
                let mut a = crate::art::art(sp, &t, fill, line, Some(Box::new(bbox)), letters);
                a.warp = Some(Arc::new(w));
                return Drawing::Art(Box::new(a));
            }
        }
        if let Some(sp) = art {
            let fill = if is_line { None } else {
                crate::art::fill(sp, &t, background, |id| match self.image(id) {
                    Drawing::Image { data, .. } => Some(data),
                    _ => None,
                })
            };
            let line = crate::art::line(ln, &t, thickness, color.or(is_line.then_some(0)).filter(|_| !sin(ln)), style("lnRef").is_some());
            let bbox = Drawing::Rect { blocks, background: None, border: None, margin, vertical: box_vertical(body), ellipse: false, linked };
            let inside = matches!(&bbox, Drawing::Rect { blocks, .. } if !blocks.is_empty() || linked.is_some()).then(|| Box::new(turned(bbox)));
            let level = rotation == 0. && flip == (false, false) && letters.turn == 0. && !letters.across;
            let grows = level && turn == 0 && geo == "rect" && inside.is_some() && fits_text(body);
            let art = Drawing::Art(Box::new(crate::art::art(sp, &t, fill, line, inside, letters)));
            return if grows { Drawing::Grows(Box::new(art)) } else { art };
        }
        // Shapes that are neither a rectangle nor an ellipse carry their outline separately.
        if !matches!(geo, "rect" | "ellipse" | "") {
            let bbox = Drawing::Rect { blocks, background: None, border: None, margin, vertical: box_vertical(body), ellipse: false, linked };
            return Drawing::Figure { geometry: geo.into(), dash: None, background, border: color.map(|c| (thickness, c)), inside: Some(Box::new(turned(bbox))) };
        }
        let grows = turn == 0 && geo != "ellipse" && !blocks.is_empty() && fits_text(body);
        let bbox = turned(Drawing::Rect {
            blocks,
            background,
            border: color.map(|c| (thickness, c)),
            margin,
            vertical: box_vertical(body),
            ellipse: geo == "ellipse",
            linked,
        });
        if grows { Drawing::Grows(Box::new(bbox)) } else { bbox }
    }

    /// Whether what is there can be drawn: of a chart that is not known, and of ink, there is a picture.
    fn shows_charts(&mut self, o: &Node) -> bool {
        // Ink comes with a picture of it.
        if o.child("contentPart").is_some() || o.find("graphicData").is_some_and(|g| g.child("contentPart").is_some()) {
            return false;
        }
        let Some(c) = o.find("graphicData").and_then(|g| g.child("chart")) else { return true };
        let r = c.rel("id").and_then(|i| self.rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone());
        r.is_some_and(|r| self.known_charts.shows(&r, || self.q.part(&r).ok()))
    }
    /// What a group has, with what is seen of each thing that is there in several ways.
    fn members<'n>(&mut self, n: &'n Node) -> Vec<&'n Node> {
        let mut v = vec![];
        for s in &n.children {
            if s.is("AlternateContent") {
                let o = s.child("Choice").filter(|o| !o.children.is_empty() && self.shows_charts(o)).or(s.child("Fallback")).or(s.child("Choice"));
                v.extend(o.iter().flat_map(|o| &o.children));
            } else {
                v.push(s);
            }
        }
        v
    }
    fn group(&mut self, n: &Node, w: f32, h: f32) -> Drawing {
        self.depth += 1;
        let mut v = vec![];
        let x = n.child("grpSpPr").and_then(|g| g.child("xfrm"));
        let (turn, flip) = crate::art::placed(n.child("grpSpPr"));
        let around = self.around;
        self.around += turn;
        let para = |x: Option<&Node>, k: &str, a: &str, b: &str| {
            x.and_then(|x| x.child(k)).map_or((0., 0.), |q| (emu(q, a), emu(q, b)))
        };
        let (ox, oy) = para(x, "chOff", "x", "y");
        let (cw, ch) = para(x, "chExt", "cx", "cy");
        let (ex, ey) = (if cw > 0. { w / cw } else { 1. }, if ch > 0. { h / ch } else { 1. });
        if self.depth > MAX_NESTING {
            self.warn("contenido demasiado anidado, no visible");
        } else {
            for s in self.members(n) {
                let xf = match &*s.name {
                    "wsp" | "pic" | "sp" => s.path(&["spPr", "xfrm"]),
                    "grpSp" | "wgp" => s.path(&["grpSpPr", "xfrm"]),
                    "graphicFrame" => s.child("xfrm"),
                    _ => continue,
                };
                let (a, b) = para(xf, "off", "x", "y");
                let (pw, ph) = para(xf, "ext", "cx", "cy");
                let mut bbox = [(a - ox) * ex, (b - oy) * ey, pw * ex, ph * ey];
                let other;
                let s = if flip == (false, false) {
                    s
                } else {
                    if flip.0 {
                        bbox[0] = w - bbox[0] - bbox[2];
                    }
                    if flip.1 {
                        bbox[1] = h - bbox[1] - bbox[3];
                    }
                    other = crate::art::mirrored(s, flip);
                    &other
                };
                let d = match &*s.name {
                    "wsp" | "sp" => self.shape(s),
                    "pic" => self.pic(s),
                    "graphicFrame" => self.chart(s, (bbox[2], bbox[3])),
                    _ => self.group(s, bbox[2], bbox[3]),
                };
                v.push((bbox, d));
            }
        }
        self.depth -= 1;
        self.around = around;
        let d = Drawing::Group(v);
        if turn == 0. { d } else { Drawing::Placed(Box::new(d), turn, (false, false)) }
    }

    fn smartart(&mut self, ids: &Node, (w, h): (f32, f32)) -> Option<Drawing> {
        let rels = &self.rels;
        let q = &mut self.q;
        let a = ooxml::smartart::read(ids, &mut self.diagrams, &mut |p| q.part(p).ok(), &|i| rels.get(i).filter(|r| !r.external).map(|r| r.target.clone()), (w, h))?;
        let group = Node::read(ooxml::smartart::to_word(&a.tree, &self.e.theme, (w, h)).as_bytes()).ok()?;
        // Its pictures are those of its own part.
        let own = a.part.map(|p| self.q.relationships(&p));
        let before = own.map(|r| std::mem::replace(&mut self.rels, r));
        let d = self.group(&group, w, h);
        if let Some(r) = before {
            self.rels = r;
        }
        Some(d)
    }
    fn chart(&mut self, n: &Node, size: (f32, f32)) -> Drawing {
        if let Some(d) = n.find("relIds").and_then(|r| self.smartart(r, size)) {
            return d;
        }
        let r = n.find("chart").and_then(|c| c.rel("id")).and_then(|i| self.rels.get(i)).map(|r| r.target.clone());
        match r.and_then(|r| self.q.chart(&r).ok()) {
            Some(x) => {
                let g = ooxml::chart::read(&x, &self.e.theme);
                g.warnings.iter().for_each(|a| self.warn(a));
                Drawing::Chart(g.into())
            }
            None => {
                let s = if n.find("relIds").is_some() { "SmartArt" } else { ooxml::word("Objeto no compatible") };
                self.warn(&format!("{s}: no visible"));
                Drawing::Stub(s.into())
            }
        }
    }

    /// The link of a whole picture or shape, which is not that of its run.
    fn link_of_drawing(&self, a: &Node) -> Option<Arc<str>> {
        let to = &self.rels.get(a.path(&["docPr", "hlinkClick"])?.rel("id")?)?.target;
        (!to.is_empty()).then(|| to.as_str().into())
    }
    fn drawing(&mut self, a: &Node) -> Option<Object> {
        let anchored = match &*a.name {
            "inline" => false,
            "anchor" => true,
            _ => return None,
        };
        let ext = a.child("extent")?;
        let (w, h) = (emu(ext, "cx").clamp(0., 4000.), emu(ext, "cy").clamp(0., 4000.));
        let g = a.path(&["graphic", "graphicData"])?;
        // As LibreOffice does: one in the line of text is seen all the same.
        let hidden = anchored && matches!(a.child("docPr").and_then(|p| p.attr("hidden")), Some("1" | "true" | "on"));
        let drawing = if hidden {
            Drawing::Hidden
        } else if let Some(p) = g.child("pic") {
            self.pic(p)
        } else if let Some(s) = g.child("wsp") {
            self.shape(s)
        } else if let Some(s) = g.child("wgp").or(g.child("wpc")) {
            self.group(s, w, h)
        } else {
            self.chart(g, (w, h))
        };
        let anchor = anchored.then(|| {
            let pos = |k: &str, d: RelativeTo| {
                // One in parts of the page has beside it the distance.
                let beside = || a.children.iter().filter(|c| c.is("AlternateContent")).find_map(|c| c.child("Fallback")?.child(k));
                let Some(p) = a.child(k).filter(|p| !p.children.is_empty()).or_else(beside) else { return (d, Place::Offset(0.)) };
                let r = RelativeTo::of_word(p.attr("relativeFrom").unwrap_or(""));
                let x = if let Some(al) = p.child("align") {
                    Place::Aligned(match al.text.trim() {
                        "center" => 0.5,
                        "right" | "bottom" | "outside" => 1.,
                        _ => 0.,
                    })
                } else {
                    let v = p.child("posOffset").and_then(|o| o.text.trim().parse::<f32>().ok()).filter(|x| x.is_finite());
                    Place::Offset((v.unwrap_or(0.) / EMU).clamp(-4000., 4000.))
                };
                (r, x)
            };
            let aj = if hidden {
                Wrap::Nothing
            } else if a.child("wrapTopAndBottom").is_some() {
                Wrap::TopAndBottom
            } else if ["wrapSquare", "wrapTight", "wrapThrough"].iter().any(|k| a.child(k).is_some()) {
                Wrap::Square
            } else {
                Wrap::Nothing
            };
            let d = |k: &str| emu(a, k).clamp(0., 500.);
            Anchor {
                h: pos("positionH", RelativeTo::Text),
                v: pos("positionV", RelativeTo::Text),
                fitting: aj,
                side: ["wrapSquare", "wrapTight", "wrapThrough"].iter().find_map(|k| a.child(k)).map_or(WrapSide::Both, |w| crate::wrap_side(w.attr("wrapText"))),
                behind: matches!(a.attr("behindDoc"), Some("1" | "true")),
                depth: a.num("relativeHeight").unwrap_or(0),
                distance: [d("distT"), d("distR"), d("distB"), d("distL")],
                contour: followed(Contour::of_anchor(a)),
            }
        });
        // For a picture it only counts with an effect, as LibreOffice does; and between 45 and 135
        // degrees each program measures it in its own way.
        let counts = anchor.is_none() && !(45. ..135.).contains(&(drawing.turn() % 180.)) && g.child("pic").is_none_or(|p| p.path(&["spPr", "effectLst"]).is_some_and(|e| !e.children.is_empty()));
        let around = a.child("effectExtent").filter(|_| counts).map_or([0.; 4], |e| ["t", "r", "b", "l"].map(|k| emu(e, k).clamp(0., 500.)));
        // Nobody is told of what is hidden.
        let pr = a.child("docPr").filter(|_| !hidden);
        let alt = pr.and_then(|p| p.attr("descr").filter(|s| !s.trim().is_empty()).or_else(|| p.attr("title"))).map(alt_text).unwrap_or_default();
        let map = pr.and_then(ooxml::image_map::ImageMap::read).map(Box::new);
        Some(Object { width: w, height: h, anchor, drawing, alt, around, map })
    }

    /// Old drawings (VML).
    fn vml(&mut self, n: &Node) -> Option<Object> {
        let es = |x: &Node| x.is("group") || is_vml_shape(x);
        self.vml_types.learn(n);
        let s = n.children.iter().find(|x| es(x)).or_else(|| {
            let mut r = None;
            n.walk(&mut |x| {
                if r.is_none() && es(x) {
                    r = Some(x);
                }
            });
            r
        })?;
        let style = VmlStyle::from_node(s);
        if style.has("visibility", "hidden") {
            return None;
        }
        if s.attr("hr").is_some() {
            return Some(Object { width: 450., height: 2., anchor: None, drawing: Drawing::Line { thickness: 1., color: 0xA0A0A0, rise: false }, alt: String::new(), around: [0.; 4], map: None });
        }
        let (w, h) = vml_size(s, &style);
        // A line may be flat.
        let flat = ooxml::vml::is_open(s, &self.vml_types) || s.is("polyline");
        if if flat { w.max(h) <= 0. } else { w <= 0. || h <= 0. } {
            return None;
        }
        let drawing = if s.is("group") { self.vml_group(s, w, h) } else { self.vml_shape(s, n.is("object"), (w, h))? };
        let anchor = vml_anchor(s, &style);
        let alt = s.attr("alt").map(alt_text).unwrap_or_default();
        Some(Object { width: w, height: h, anchor, drawing, alt, around: [0.; 4], map: None })
    }

    /// Content of a VML shape, without its size.
    fn vml_shape(&mut self, s: &Node, embedded: bool, size: (f32, f32)) -> Option<Drawing> {
        let col = |k: &str, d| s.attr(k).and_then(|c| ooxml::theme::hex(c.split(' ').next()?)).unwrap_or(d);
        let line = s.child("signatureline").and_then(|l| ooxml::signature_line::SignatureLine::from_vml(|k| l.attr(k).map(String::from)));
        if let Some(i) = s.child("imagedata").filter(|i| line.is_none() || i.rel("id").and_then(|i| self.rels.get(i)).is_some()) {
            if let Some(id) = i.rel("id") {
                let mut d = self.image(id);
                if let Drawing::Image { clip, .. } = &mut d {
                    for (c, k) in clip.iter_mut().zip(["cropleft", "croptop", "cropright", "cropbottom"]) {
                        let v = i.attr(k).and_then(|v| v.strip_suffix('f').map_or_else(|| v.parse().ok(), |v| v.parse::<f32>().ok().map(|v| v / 65_536.)));
                        *c = v.filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 0.95);
                    }
                    // Around those of the objects, a line.
                    if embedded && matches!(s.attr("stroked"), Some("t" | "true")) {
                        let g = VmlStyle(HashMap::from([("w", s.attr("strokeweight").unwrap_or("0.75pt"))])).length("w").unwrap_or(0.75).clamp(0.25, 50.);
                        return Some(Drawing::Figure { geometry: "rect".into(), dash: None, background: None, border: Some((g, col("strokecolor", 0))), inside: Some(Box::new(d)) });
                    }
                }
                return Some(crate::watermark::washed_vml(s, i, d));
            }
        }
        // LibreOffice may leave it without its picture.
        if let Some(l) = line {
            return Some(Drawing::Image { data: self.signatures.of(&l, Arc::new), clip: [0.; 4], look: Default::default() });
        }
        if let Some(t) = s.child("textpath").filter(|t| t.attr("string").is_some()) {
            return Some(Drawing::Label(Arc::new(vml_label(s, t))));
        }
        if embedded && s.find("txbxContent").is_none() {
            return Some(Drawing::Stub(ooxml::word("Objeto incrustado").into()));
        }
        Some(self.vml_figure(s, size))
    }
    /// A VML shape as the DrawingML one that stands for it, with its text.
    fn vml_figure(&mut self, s: &Node, (w, h): (f32, f32)) -> Drawing {
        let properties = ooxml::vml::properties(s, &mut self.vml_types, (w as f64, h as f64));
        let Ok(shape) = Node::read(format!("<wsp><spPr>{properties}</spPr></wsp>").as_bytes()) else { return Drawing::Group(vec![]) };
        let mut d = self.shape(&shape);
        let Some(t) = s.find("txbxContent") else { return d };
        let fields = std::mem::take(&mut self.fields);
        let text = self.blocks(t, &[]);
        self.fields = fields;
        let empty = Node::default();
        let place = s.find("textbox").unwrap_or(&empty);
        let how = VmlStyle::from_node(place);
        // Left, top, right and bottom; those that are not said, as always.
        let mut inset = place.attr("inset").unwrap_or("").split(',').map(|v| VmlStyle(HashMap::from([("i", v.trim())])).length("i").map(|v| v.clamp(0., 1000.)));
        let mut side = |d: f32| inset.next().flatten().unwrap_or(d);
        let [l, t, r, b] = [7.2, 3.6, 7.2, 3.6].map(&mut side);
        let geometry = shape.path(&["spPr", "prstGeom"]).and_then(|g| g.attr("prst")).unwrap_or("rect");
        // An ellipse, as it is kept here, already leaves its sides out.
        let level = shape.child("spPr").filter(|_| !matches!(d, Drawing::Rect { .. }));
        let own = level.map_or([t, r, b, l], |p| crate::art::text_margin(geometry, [t, r, b, l], p, crate::art::Letters::default()));
        let at = match VmlStyle::from_node(s).0.get("v-text-anchor").copied() {
            Some(a) if a.starts_with("middle") => Vertical::Center,
            Some(a) if a.starts_with("bottom") => Vertical::Bottom,
            _ => Vertical::Top,
        };
        let turn = match (how.has("layout-flow", "vertical") || how.has("layout-flow", "vertical-ideographic"), how.has("mso-layout-flow-alt", "bottom-to-top")) {
            (true, true) => -1,
            (true, false) => 1,
            _ => 0,
        };
        let [mt, mr, mb, ml] = own;
        let own = match turn {
            1 => [mr, mb, ml, mt],
            -1 => [ml, mt, mr, mb],
            _ => own,
        };
        let grows = turn == 0 && geometry == "rect" && !text.is_empty() && how.has("mso-fit-shape-to-text", "t");
        let written = |background, border, ellipse| {
            let text = Drawing::Rect { blocks: text, background, border, margin: own, vertical: at, ellipse, linked: None };
            if turn == 0 { text } else { Drawing::Turned(Box::new(text), turn) }
        };
        d = match d {
            Drawing::Rect { background, border, ellipse, .. } => written(background, border, ellipse),
            Drawing::Art(mut a) => {
                a.inside = Some(Box::new(written(None, None, false)));
                Drawing::Art(a)
            }
            Drawing::Figure { geometry, background, border, dash, .. } => Drawing::Figure { geometry, background, border, dash, inside: Some(Box::new(written(None, None, false))) },
            d => d,
        };
        if grows { Drawing::Grows(Box::new(d)) } else { d }
    }

    /// The shapes of a group are in `coordsize` units, not in points.
    fn vml_group(&mut self, g: &Node, w: f32, h: f32) -> Drawing {
        let mut v = vec![];
        self.vml_types.learn(g);
        self.depth += 1;
        if self.depth > MAX_NESTING {
            self.warn("contenido demasiado anidado, no visible");
        } else {
            let (cw, ch) = pair(g, "coordsize").filter(|c| c.0 > 0. && c.1 > 0.).unwrap_or((1000., 1000.));
            let (ox, oy) = pair(g, "coordorigin").unwrap_or((0., 0.));
            let (ex, ey) = (w / cw, h / ch);
            for s in &g.children {
                let e = VmlStyle::from_node(s);
                let m = |k: &str| e.parts(k).map_or(0., |p| p.0);
                let l = |x: f32| if x.is_finite() { x.clamp(-4000., 4000.) } else { 0. };
                let own = ooxml::vml::own_box(s, true).map(|b| b.map(|v| v as f32)).unwrap_or_else(|| [m("left"), m("top"), m("width"), m("height")]);
                let c = [l((own[0] - ox) * ex), l((own[1] - oy) * ey), l(own[2] * ex), l(own[3] * ey)];
                let flat = ooxml::vml::is_open(s, &self.vml_types) || s.is("polyline");
                let seen = if flat { c[2] >= 0. && c[3] >= 0. && c[2].max(c[3]) > 0. } else { c[2] > 0. && c[3] > 0. };
                let d = match &*s.name {
                    _ if !seen || e.has("visibility", "hidden") => None,
                    "group" => Some(self.vml_group(s, c[2], c[3])),
                    _ if is_vml_shape(s) => self.vml_shape(s, false, (c[2], c[3])),
                    _ => None,
                };
                if let Some(d) = d {
                    v.push((c, d));
                }
            }
        }
        self.depth -= 1;
        Drawing::Group(v)
    }

    fn table(&mut self, n: &Node) -> Option<Table> {
        self.depth += 1;
        let t = if self.depth > MAX_NESTING { None } else { self.table_at(n) };
        self.depth -= 1;
        t
    }

    fn table_at(&mut self, n: &Node) -> Option<Table> {
        let empty = Node::default();
        let tp = n.child("tblPr").unwrap_or(&empty);
        self.has_changes |= tp.child("tblPrChange").is_some() || n.child("tblGrid").is_some_and(|g| g.child("tblGridChange").is_some());
        let id = tp.child("tblStyle").and_then(|s| s.attr("val")).map(String::from).or(self.e.default_table.clone());
        let string: Vec<Node> = id.map(|i| self.e.string(&i).into_iter().cloned().collect()).unwrap_or_default();
        let theme = self.e.theme.clone();
        // Borders: top, right, bottom, left, inside horizontal, inside vertical.
        const SIDES: [&str; 6] = ["top", "right", "bottom", "left", "insideH", "insideV"];
        let read_borders = |b: Option<&Node>, d: &mut [Option<Side>; 6]| {
            let Some(b) = b else { return };
            for (i, k) in SIDES.iter().enumerate() {
                let alt = match i {
                    1 => "end",
                    3 => "start",
                    _ => k,
                };
                if let Some(l) = side(b.child(k).or(b.child(alt)), &theme) {
                    d[i] = l;
                }
            }
        };
        let read_margin = |m: Option<&Node>, d: &mut [f32; 4]| {
            let Some(m) = m else { return };
            for (i, (k, alt)) in [("top", "top"), ("right", "end"), ("bottom", "bottom"), ("left", "start")].iter().enumerate() {
                if let Some(w) = m.child(k).or(m.child(alt)).and_then(|x| twips(x, "w")) {
                    d[i] = w.clamp(0., 200.);
                }
            }
        };
        let mut bt = [None; 6];
        let mut margin = [0., 5.4, 0., 5.4];
        let (mut row_bands, mut col_bands) = (1usize, 1usize);
        for s in &string {
            if let Some(p) = s.child("tblPr") {
                read_borders(p.child("tblBorders"), &mut bt);
                read_margin(p.child("tblCellMar"), &mut margin);
                let b = |k: &str| p.child(k).and_then(|x| x.num::<usize>("val"));
                row_bands = b("tblStyleRowBandSize").unwrap_or(row_bands);
                col_bands = b("tblStyleColBandSize").unwrap_or(col_bands);
            }
        }
        read_borders(tp.child("tblBorders"), &mut bt);
        read_margin(tp.child("tblCellMar"), &mut margin);
        let look = tp.child("tblLook");
        let bits = look.and_then(|l| l.attr("val")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(0x04A0);
        let scan = |k: &str, bit: u32| look.and_then(|l| l.attr(k)).map_or(bits & bit != 0, |v| v == "1" || v == "true");
        let (pf, uf, pc, uc) = (scan("firstRow", 0x20), scan("lastRow", 0x40), scan("firstColumn", 0x80), scan("lastColumn", 0x100));
        let (bh, bv) = (!scan("noHBand", 0x200), !scan("noVBand", 0x400));
        let grid: Vec<f32> = n
            .child("tblGrid")
            .map(|g| g.all_items("gridCol").take(500).map(|c| twips(c, "w").unwrap_or(0.).max(0.)).collect())
            .unwrap_or_default();
        let mut trs: Vec<(&Node, u32)> = vec![];
        fn join<'a>(n: &'a Node, k: &str, form: u32, v: &mut Vec<(&'a Node, u32)>) {
            for x in &n.children {
                if x.is(k) {
                    v.push((x, form));
                } else if matches!(&*x.name, "sdt" | "sdtContent" | "ins" | "customXml") {
                    join(x, k, if fillable(x) { x.id } else { form }, v);
                }
            }
        }
        join(n, "tr", self.form, &mut trs);
        let mut rows: Vec<Row> = vec![];
        let nf = trs.len();
        for (fi, (tr, row_form)) in trs.into_iter().enumerate() {
            let trp = tr.child("trPr").unwrap_or(&empty);
            let v = |k: &str| trp.child(k).and_then(|x| x.num::<usize>("val")).unwrap_or(0).min(500);
            // Its text says so too, in case it is not marked on its own.
            self.has_changes |= trp.child("trPrChange").is_some();
            let row_revision = trp.child("del").or(trp.child("ins")).map(|x| {
                self.has_changes = true;
                Arc::new(revision(x, if x.is("ins") { RevisionKind::Inserted } else { RevisionKind::Deleted }))
            });
            let outer_revision = self.revision.clone();
            if row_revision.is_some() {
                self.revision = row_revision;
            }
            let mut f = Row {
                before: v("gridBefore"),
                height: trp.child("trHeight").and_then(|h| twips(h, "val")).unwrap_or(0.).max(0.),
                exact: trp.child("trHeight").and_then(|h| h.attr("hRule")) == Some("exact"),
                header: trp.child("tblHeader").is_some_and(|x| x.active()),
                cant_split: trp.child("cantSplit").is_some_and(|x| x.active()),
                deleted: trp.child("del").is_some(),
                cells: vec![],
                texts: vec![],
                rtl: tp.child("bidiVisual").is_some_and(|b| b.active()),
            };
            let mut tcs = vec![];
            join(tr, "tc", row_form, &mut tcs);
            let nc = tcs.len();
            let mut col = f.before;
            for (ci, (tc, form)) in tcs.into_iter().enumerate() {
                let tcp = tc.child("tcPr").unwrap_or(&empty);
                self.has_changes |= ["cellIns", "cellDel", "tcPrChange"].iter().any(|k| tcp.child(k).is_some());
                let columns = tcp.child("gridSpan").and_then(|x| x.num::<usize>("val")).unwrap_or(1).clamp(1, 500);
                let mut cond: Vec<&str> = vec!["wholeTable"];
                let fb = fi.saturating_sub(pf as usize) / row_bands.max(1);
                let cb = col.saturating_sub(pc as usize) / col_bands.max(1);
                if bv {
                    cond.push(if cb % 2 == 0 { "band1Vert" } else { "band2Vert" });
                }
                if bh {
                    cond.push(if fb % 2 == 0 { "band1Horz" } else { "band2Horz" });
                }
                if pc && ci == 0 {
                    cond.push("firstCol");
                }
                if uc && ci + 1 == nc {
                    cond.push("lastCol");
                }
                if pf && fi == 0 {
                    cond.truncate(1);
                    cond.push("firstRow");
                }
                if uf && fi + 1 == nf {
                    cond.push("lastRow");
                }
                let mut layers: Vec<&Node> = string.iter().collect();
                for k in &cond {
                    for s in &string {
                        layers.extend(s.all_items("tblStylePr").filter(|x| x.attr("type") == Some(k)));
                    }
                }
                let (top, bottom, left_edge, right) = (fi == 0, fi + 1 == nf, ci == 0, ci + 1 == nc);
                let mut b: Borders = [
                    if top { bt[0] } else { bt[4] },
                    if right { bt[1] } else { bt[5] },
                    if bottom { bt[2] } else { bt[4] },
                    if left_edge { bt[3] } else { bt[5] },
                ];
                let mut background = None;
                let mut mc = margin;
                let mut vertical = Vertical::Top;
                let mut apply = |p: &Node| {
                    if let Some(x) = p.child("tcBorders") {
                        for (i, (k, alt)) in [("top", "top"), ("right", "end"), ("bottom", "bottom"), ("left", "start")].iter().enumerate() {
                            if let Some(l) = side(x.child(k).or(x.child(alt)), &theme) {
                                b[i] = l;
                            }
                        }
                    }
                    if let Some(s) = p.child("shd") {
                        background = shadow(s, &theme);
                    }
                    read_margin(p.child("tcMar"), &mut mc);
                    match p.child("vAlign").and_then(|v| v.attr("val")) {
                        Some("center") => vertical = Vertical::Center,
                        Some("bottom") => vertical = Vertical::Bottom,
                        Some("top") => vertical = Vertical::Top,
                        _ => {}
                    }
                };
                layers.iter().filter_map(|c| c.child("tcPr")).for_each(&mut apply);
                apply(tcp);
                let union = match tcp.child("vMerge") {
                    None => UnionV::No,
                    Some(m) if m.attr("val") == Some("restart") => UnionV::Start,
                    Some(_) => UnionV::Continue,
                };
                let outer = std::mem::replace(&mut self.form, form);
                // What another cell covers is not seen: its paragraphs do not take a number either.
                let hidden = self.covered;
                self.covered |= union == UnionV::Continue;
                let blocks = self.blocks(tc, &layers);
                self.covered = hidden;
                self.form = outer;
                let turn = match tcp.child("textDirection").and_then(|t| t.attr("val")) {
                    Some("btLr" | "lr") => -1,
                    Some("tbRl" | "tbRlV" | "rl" | "rlV" | "tbLrV" | "lrV") => 1,
                    _ => 0,
                };
                f.texts.push(Default::default());
                f.cells.push(Cell {
                    columns,
                    union,
                    blocks,
                    background,
                    borders: b,
                    margin: mc,
                    vertical,
                    turn,
                    width: tcp.child("tcW").filter(|w| w.attr("type") == Some("dxa")).and_then(|w| twips(w, "w")).filter(|w| *w > 0.),
                });
                col += columns;
            }
            self.revision = outer_revision;
            rows.push(f);
        }
        if rows.iter().all(|f| f.cells.is_empty()) {
            return None;
        }
        let w = tp.child("tblW");
        let width = match w.and_then(|w| w.attr("type")) {
            Some("dxa") => w.and_then(|w| twips(w, "w")).filter(|w| *w > 0.).map_or(TableWidth::Auto, TableWidth::Points),
            Some("pct") => {
                let v = w.and_then(|w| w.attr("w")).unwrap_or("");
                let k = match v.strip_suffix('%') {
                    Some(p) => p.parse::<f32>().map(|p| p / 100.),
                    None => v.parse::<f32>().map(|p| p / 5000.),
                };
                k.ok().filter(|k| *k > 0. && k.is_finite()).map_or(TableWidth::Auto, |k| TableWidth::Fraction(k.min(3.)))
            }
            _ => TableWidth::Auto,
        };
        let own = tp.child("tblInd");
        let mut indent = own.and_then(|i| twips(i, "w")).unwrap_or(0.);
        let styled = tp.child("tblStyle").is_some() && string.iter().any(|s| s.child("tblPr").and_then(|p| p.child("tblInd")).is_some());
        if self.indent_of_text && self.depth == 1 && (own.is_some() || styled) {
            indent -= margin[3];
        }
        Some(Table {
            grid,
            rows,
            align: tp.child("jc").and_then(|j| j.attr("val")).map(align).unwrap_or_default(),
            indent,
            width,
            fixed_layout: tp.child("tblLayout").and_then(|l| l.attr("type")) == Some("fixed"),
            space: ["above", "below"].map(|k| twips(tp, k).unwrap_or(0.).clamp(0., 1000.)),
            // Before Word 2013 the place is that of the letters of the first cell.
            float: crate::typography::table_float(tp, if self.indent_of_text { margin[3] } else { 0. }).map(Box::new),
            web: tp.attr("html").map(Into::into),
        })
    }

    fn section(&mut self, n: &Node, ant: Option<&Section>, areas: &mut HashMap<String, Arc<Vec<Block>>>) -> Section {
        let mut s = Section::default();
        if let Some(a) = ant {
            s.headers = a.headers.clone();
            s.footers = a.footers.clone();
        }
        s.start = match n.child("type").and_then(|t| t.attr("val")) {
            Some("continuous") => Start::Continuous,
            Some("evenPage") => Start::EvenPage,
            Some("oddPage") => Start::OddPage,
            _ => Start::Page,
        };
        if let Some(p) = n.child("pgSz") {
            s.width = twips(p, "w").unwrap_or(s.width).clamp(36., 3000.);
            s.height = twips(p, "h").unwrap_or(s.height).clamp(36., 3000.);
        }
        if let Some(m) = n.child("pgMar") {
            let g = twips(m, "gutter").unwrap_or(0.).max(0.);
            for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                s.margin[i] = twips(m, k).unwrap_or(72.).abs();
            }
            s.exact = ["top", "bottom"].map(|k| twips(m, k).is_some_and(|v| v < 0.));
            (s.gutter, s.gutter_top) = (g, self.gutter_top);
            s.margin[if g > 0. && self.gutter_top { 0 } else { 3 }] += g;
            s.header_dist = twips(m, "header").unwrap_or(36.).max(0.);
            s.footer_dist = twips(m, "footer").unwrap_or(36.).max(0.);
        }
        // Impossible margins: there is always room left for the text.
        if s.margin[1] + s.margin[3] > s.width - 20. {
            s.margin[1] = 10f32.min(s.width / 10.);
            s.margin[3] = s.margin[1];
            s.gutter = if s.gutter_top { s.gutter } else { 0. };
        }
        if s.margin[0] + s.margin[2] > s.height - 20. {
            s.margin[0] = 10f32.min(s.height / 10.);
            s.margin[2] = s.margin[0];
            s.gutter = if s.gutter_top { 0. } else { s.gutter };
        }
        s.rtl = n.child("bidi").is_some_and(|b| b.active());
        if let Some(c) = n.child("cols") {
            s.columns = c.num::<usize>("num").unwrap_or(1).clamp(1, 12);
            s.column_gap = twips(c, "space").unwrap_or(36.).clamp(0., 200.);
            s.column_line = matches!(c.attr("sep"), Some("1" | "true" | "on"));
            s.column_widths = crate::typography::column_widths(c);
        }
        if let Some(b) = n.child("pgBorders") {
            for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                s.borders[i] = crate::styles::side(b.child(k), &self.e.theme).flatten();
            }
            s.text_borders = b.attr("offsetFrom") != Some("page");
            s.borders_on_first = match b.attr("display") {
                Some("firstPage") => Some(true),
                Some("notFirstPage") => Some(false),
                _ => None,
            };
        }
        s.title_page = n.child("titlePg").is_some_and(|t| t.active());
        s.line_numbers = n.child("lnNumType").and_then(crate::typography::line_numbers);
        s.grid = n.child("docGrid").map_or(0., crate::typography::grid);
        if let Some(p) = n.child("pgNumType") {
            s.page_num_start = p.num("start");
            if let Some(f) = p.attr("fmt") {
                s.page_num_format = f.into();
            }
        }
        s.vertical = match n.child("vAlign").and_then(|v| v.attr("val")) {
            Some("center") => Vertical::Center,
            Some("bottom") => Vertical::Bottom,
            _ => Vertical::Top,
        };
        for x in &n.children {
            let footer = match &*x.name {
                "headerReference" => false,
                "footerReference" => true,
                _ => continue,
            };
            let i = match x.attr("type") {
                Some("first") => 1,
                Some("even") => 2,
                _ => 0,
            };
            let Some(r) = x.rel("id").and_then(|i| self.rels.get(i)).map(|r| r.target.clone()) else { continue };
            let z = match areas.get(&r) {
                Some(z) => z.clone(),
                None => {
                    let b = match self.extra.get(&r).cloned().map(Ok).unwrap_or_else(|| self.q.xml(&r)) {
                        Ok(h) => {
                            let new_items = self.q.relationships(&r);
                            let ant = std::mem::replace(&mut self.rels, new_items);
                            let fields = std::mem::take(&mut self.fields);
                            // Its lists are its own: the text goes on counting as if they were not there.
                            let count = self.n.own_count();
                            let b = self.blocks(&h, &[]);
                            self.n.count_on(count);
                            self.fields = fields;
                            self.rels = ant;
                            b
                        }
                        Err(_) => {
                            self.warn("no se pudo leer una cabecera o un pie");
                            vec![]
                        }
                    };
                    let z = Arc::new(b);
                    areas.insert(r, z.clone());
                    z
                }
            };
            let list = if footer { &mut s.footers } else { &mut s.headers };
            list[i] = Some(z);
        }
        s
    }
}

/// A VML text path (`v:textpath`): Word's watermarks and old WordArt.
fn vml_label(s: &Node, t: &Node) -> Label {
    let style = VmlStyle::from_node(s);
    let text: String = t.attr("string").unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect();
    let font = VmlStyle::from_node(t).0.get("font-family").map(|f| f.trim_matches(['"', '\'', ' '])).filter(|f| !f.is_empty()).unwrap_or("Calibri").to_string();
    let color = s.attr("fillcolor").and_then(ooxml::vml::color).unwrap_or(0xC0C0C0);
    let opacity = s.child("fill").and_then(|f| f.attr("opacity")).and_then(ooxml::vml::fraction).map_or(1., |v| v.clamp(0., 1.) as f32);
    let rotation = style.0.get("rotation").and_then(|r| r.trim_end_matches("fd").parse::<f32>().ok()).filter(|g| g.is_finite()).unwrap_or(0.);
    let watermark = s.attr("id").is_some_and(|i| i.starts_with("PowerPlusWaterMarkObject")) || style.has("mso-position-horizontal", "center") && style.has("mso-position-vertical", "center");
    Label { text, font: font.into(), color, opacity, rotation: { let g = (-rotation).rem_euclid(360.); if g > 180. { g - 360. } else { g } }, watermark }
}
fn colorize(b: &mut [Block], c: Color) {
    for x in b {
        if let Block::Paragraph(p) = x {
            for t in &mut p.chunks {
                if t.prop.color.is_none() {
                    Arc::make_mut(&mut t.prop).color = Some(c);
                }
            }
        }
    }
}

/// Value of a checkbox or a drop-down; text fields already bring their own.
fn control(f: &Node) -> Option<String> {
    let num = |n: &Node, k: &str| n.child(k).and_then(|x| x.num::<usize>("val"));
    if let Some(k) = f.child("checkBox") {
        let on = k.child("checked").or(k.child("default")).is_some_and(|x| x.active());
        return Some(if on { "☒" } else { "☐" }.into());
    }
    let d = f.child("ddList")?;
    let i = num(d, "result").or(num(d, "default")).unwrap_or(0);
    let t = d.all_items("listEntry").nth(i)?.attr("val")?.to_string();
    Some(t)
}

fn set(v: &mut Vec<Run>, p: &Arc<PropC>, c: RunContent) {
    if let RunContent::Text(s) = &c {
        if s.is_empty() {
            return;
        }
        // Word splits the text into identical runs: they are joined.
        if let Some(Run { prop, content: RunContent::Text(u) }) = v.last_mut() {
            if Arc::ptr_eq(prop, p) || prop == p {
                u.push_str(s);
                return;
            }
        }
    }
    v.push(Run { prop: p.clone(), content: c });
}

/// The line of a separator of notes that is not the usual one: a border, or nothing at all.
fn line_of_notes(separator: &Node, body: &Node) -> Option<NoteLine> {
    let p = separator.child("p")?;
    if p.find("separator").is_some() || p.find("t").is_some() || p.find("drawing").is_some() {
        return None;
    }
    let pp = p.child("pPr");
    let top = pp.and_then(|x| x.path(&["pBdr", "top"])).filter(|b| !matches!(b.attr("val"), None | Some("nil" | "none")));
    let Some(top) = top else { return Some(NoteLine::NONE) };
    let sect = body.children.iter().find_map(|x| if x.is("sectPr") { Some(x) } else { x.path(&["pPr", "sectPr"]) });
    let of = |k: &str, a: &str| sect.and_then(|s| twips(s.child(k)?, a));
    let text = of("pgSz", "w").unwrap_or(595.3) - of("pgMar", "left").unwrap_or(72.) - of("pgMar", "right").unwrap_or(72.);
    let ind = |a: &str, b: &str| pp.and_then(|x| x.child("ind")).and_then(|i| twips(i, a).or(twips(i, b))).unwrap_or(0.);
    let thickness = top.num::<f32>("sz").map_or(0.5, |v| v / 8.);
    let color = top.attr("color").and_then(ooxml::theme::hex).unwrap_or(0);
    Some(NoteLine::between(ind("left", "start"), ind("right", "end"), text, thickness, color))
}

/// More comments than these on the same word are not shown: they stay in the file.
const MAX_AT_POINT: usize = 200;
/// How many pieces back the word of a comment is looked for.
const LOOK_BACK: usize = 64;

/// Whether a comment is still to be shown there, and there is room for it.
fn takes_comment(p: &PropC, i: &str) -> bool {
    p.comment.as_ref().is_none_or(|c| c.split(' ').take(MAX_AT_POINT).all(|x| x != i) && c.split(' ').nth(MAX_AT_POINT - 1).is_none())
}
fn add_comment(p: &mut PropC, i: &str) {
    if takes_comment(p, i) {
        p.comment = Some(p.comment.as_ref().map_or_else(|| i.to_string(), |c| format!("{c} {i}")).into());
    }
}
/// Puts comments on the last or the first word of a run of text, which is split for it.
fn comment_word(v: &mut Vec<Run>, k: usize, last: bool, ids: &[String]) {
    if !ids.iter().any(|i| takes_comment(&v[k].prop, i)) {
        return;
    }
    let RunContent::Text(s) = &v[k].content else { return };
    let (a, b) = if last {
        let end = s.trim_end().len();
        (s[..end].rfind(char::is_whitespace).map_or(0, |a| a + s[a..].chars().next().map_or(1, char::len_utf8)), end)
    } else {
        let a = s.len() - s.trim_start().len();
        (a, s[a..].find(char::is_whitespace).map_or(s.len(), |b| a + b))
    };
    let mut prop = (*v[k].prop).clone();
    ids.iter().for_each(|i| add_comment(&mut prop, i));
    let (plain, commented) = (v[k].prop.clone(), Arc::new(prop));
    let parts = [(&plain, &s[..a]), (&commented, &s[a..b]), (&plain, &s[b..])];
    let parts: Vec<Run> = parts.into_iter().filter(|t| !t.1.is_empty()).map(|(p, t)| Run { prop: p.clone(), content: RunContent::Text(t.into()) }).collect();
    v.splice(k..=k, parts);
}

fn revision(x: &Node, kind: RevisionKind) -> Revision {
    let t = |k: &str| -> Arc<str> { x.attr(k).unwrap_or("").chars().take(200).collect::<String>().into() };
    Revision { kind, author: t("author"), date: t("date") }
}

/// Comments by identifier, and their list with replies and whether they are resolved.
fn read_comments(c: Option<Node>, ext: Option<Node>) -> (HashMap<String, usize>, Vec<Comment>) {
    let (mut ids, mut v, mut per_paragraph) = (HashMap::new(), vec![], HashMap::new());
    for c in c.iter().flat_map(|c| c.all_items("comment")) {
        let Some(id) = c.attr("id").filter(|i| v.len() < 20_000 && !ids.contains_key(*i)) else { continue };
        let mut t = String::new();
        c.walk(&mut |n| match &*n.name {
            "p" => t.push('\n'),
            "t" => t.push_str(&n.text),
            "tab" | "br" => t.push(' '),
            _ => {}
        });
        let x = |k: &str| c.attr(k).unwrap_or("").trim().chars().take(200).collect::<String>();
        if let Some(p) = c.all_items("p").last().and_then(|p| p.attr("w14:paraId").or(p.attr("paraId"))) {
            per_paragraph.insert(p.to_string(), v.len());
        }
        ids.insert(id.to_string(), v.len());
        v.push(Comment { id: id.into(), author: x("author"), initials: x("initials"), date: Some(x("date")).filter(|d| !d.starts_with("0000")).unwrap_or_default(), text: t.trim().chars().take(4000).collect(), parent: None, resolved: false });
    }
    for e in ext.iter().flat_map(|e| e.all_items("commentEx")) {
        let Some(&i) = e.attr("paraId").and_then(|p| per_paragraph.get(p)) else { continue };
        v[i].resolved = matches!(e.attr("done"), Some("1" | "true"));
        v[i].parent = e.attr("paraIdParent").and_then(|p| per_paragraph.get(p)).copied().filter(|p| *p != i);
    }
    (ids, v)
}

fn field_kind(i: &str) -> FieldKind {
    match i.split_whitespace().next().unwrap_or("").to_ascii_uppercase().as_str() {
        "PAGE" | "NUMPAGES" if crate::fields::parse(i).is_some() => FieldKind::Live,
        "PAGE" => FieldKind::Page,
        "NUMPAGES" => FieldKind::Pages,
        _ if crate::fields::parse(i).is_some() => FieldKind::Live,
        _ => FieldKind::Other,
    }
}
/// A field that shows its value of now, with the result the file had.
fn live_field(instr: &str, locked: bool, cache: String) -> RunContent {
    match crate::fields::parse(instr) {
        Some(_) if locked && !cache.trim().is_empty() => RunContent::Field(Arc::new(crate::fields::Field { kind: crate::fields::LiveField::Locked, cached: cache, case: None })),
        Some(kind) => RunContent::Field(Arc::new(crate::fields::Field { kind, cached: cache, case: crate::fields::case_of(instr) })),
        None => RunContent::Text(cache),
    }
}
/// Whether what a field shows was written by somebody in it, and not worked out from something else.
fn written(i: &str) -> bool {
    let k = i.split_whitespace().next().unwrap_or("");
    ["HYPERLINK", "FORMTEXT", "FORMDROPDOWN", "FORMCHECKBOX", "INCLUDETEXT", "QUOTE", "FILLIN", "ASK"].iter().any(|x| k.eq_ignore_ascii_case(x))
}
fn field_link(i: &str) -> Option<Arc<str>> {
    let r = i.trim().strip_prefix("HYPERLINK")?.trim();
    let local = r.starts_with("\\l");
    let d = r.split('"').nth(1)?;
    Some(if local { format!("#{d}") } else { d.to_string() }.into())
}

impl Document {
    pub fn open(p: &Path) -> Result<Document, Error> {
        Self::from_package(&mut Package::open(p)?)
    }
    /// Reads the document from an already opened package (for example, one translated in memory).
    pub fn from_package(q: &mut Package) -> Result<Document, Error> {
        let part = q.primary()?;
        let n = q.xml(&part)?;
        Self::read(q, &part, &n, &mut HashMap::new())
    }
    /// Reads the document from its already parsed content. Images are reused.
    pub fn read(q: &mut Package, part: &str, n: &Node, images: &mut Images) -> Result<Document, Error> {
        Self::read_with(q, part, n, images, &HashMap::new())
    }
    /// Only the comments, for when they change without touching the text.
    pub fn comments_with(q: &mut Package, part: &str, extra: &Parts) -> Vec<Comment> {
        let rels = q.relationships(part);
        let de = |t: &str| rels.values().find(|r| r.kind == t).map(|r| r.target.clone());
        let xml_of = |q: &mut Package, t: &str| de(t).and_then(|p| extra.get(&p).cloned().or_else(|| q.xml(&p).ok()));
        read_comments(xml_of(q, "comments"), xml_of(q, "commentsExtended")).1
    }
    /// Like `read`, with other already parsed parts (notes, comments, headers) that take precedence over those of the package.
    pub fn read_with(q: &mut Package, part: &str, n: &Node, images: &mut Images, extra: &Parts) -> Result<Document, Error> {
        Self::read_inside(q, part, n, images, extra, Among::None)
    }
    pub(crate) fn read_inside(q: &mut Package, part: &str, n: &Node, images: &mut Images, extra: &Parts, among: Among) -> Result<Document, Error> {
        let (mut spans, mut vml_types, mut named, mut within) = (None, Default::default(), None, None);
        let outer = matches!(among, Among::None);
        match among {
            Among::None => {}
            Among::Alone(s, t, c) => (spans, vml_types, named) = (Some(s), t, Some(c)),
            Among::Within(w) => within = Some(w),
        }
        let body = n.child("body").filter(|_| n.is("document")).ok_or_else(|| Error::Corrupt("no es un documento de Word".into()))?;
        let rels = q.relationships(part);
        let de = |t: &str| rels.values().find(|r| r.kind == t).map(|r| r.target.clone());
        let mut warnings = BTreeSet::new();
        let mut read = |q: &mut Package, t: &str, what: &str| {
            let p = de(t)?;
            let x = extra.get(&p).map(|x| Ok(Cow::Borrowed(x))).unwrap_or_else(|| q.xml(&p).map(Cow::Owned));
            if x.is_err() {
                warnings.insert(format!("no se pudieron leer {what}"));
            }
            x.ok()
        };
        // Without a part of styles, those that come without a name.
        let est = read(q, "styles", "los estilos").or_else(|| extra.get("").map(Cow::Borrowed));
        let theme = match de("theme").and_then(|p| extra.get(&p)) {
            Some(x) => ooxml::theme::Theme::read(x),
            None => q.theme(&rels),
        };
        let num = read(q, "numbering", "las listas");
        let aj = read(q, "settings", "los ajustes");
        let mut origin = HashMap::new();
        let (mut note_gap, mut note_line) = (None, None);
        let mut notes_rels = [Default::default(), Default::default()];
        for (i, t) in ["footnotes", "endnotes"].iter().enumerate() {
            let Some(x) = read(q, t, "las notas") else { continue };
            notes_rels[i] = de(t).map(|p| q.relationships(&p)).unwrap_or_default();
            if i == 0 {
                let separator = x.children.iter().find(|k| k.attr("type") == Some("separator"));
                let spacing = separator.and_then(|k| k.path(&["p", "pPr", "spacing"])).filter(|s| s.attr("lineRule") == Some("exact"));
                note_line = separator.and_then(|k| line_of_notes(k, &body));
                note_gap = spacing.and_then(|s| twips(s, "line")).filter(|g| (0.0..=200.).contains(g));
            }
            for k in x.into_owned().children {
                if let Some(id) = k.attr("id").filter(|_| k.attr("type").is_none_or(|t| t == "normal")) {
                    origin.insert((i == 1, id.to_string()), k);
                }
            }
        }
        let xml_of = |q: &mut Package, t: &str| de(t).and_then(|p| extra.get(&p).cloned().or_else(|| q.xml(&p).ok()));
        let (comments, list) = if let Some(c) = named { (c, vec![]) } else if within.is_some() { Default::default() } else { read_comments(xml_of(q, "comments"), xml_of(q, "commentsExtended")) };
        if q.names().any(|n| n.ends_with("vbaproject.bin")) {
            warnings.insert("las macros no se ejecutan; se conservan al guardar en este formato".into());
        }
        let of_page = est.as_ref().is_some_and(|x| x.children.iter().any(|s| s.attr("styleId") == Some("SourceMarkup")));
        let e = Styles::read(est.as_deref(), theme);
        let mut num = num.map(|n| Numbering::read(&n)).unwrap_or_default();
        num.link(&|s| e.num_of(s));
        let bullet_rels = de("numbering").filter(|_| !num.pictures.is_empty()).map(|p| q.relationships(&p)).unwrap_or_default();
        // Some programs say it in every section instead of in the settings.
        let of_section = body.children.iter().find_map(|x| if x.is("sectPr") { Some(x) } else { x.path(&["pPr", "sectPr"]) });
        let numbering = |k: &str, what: &str| [of_section, aj.as_deref()].into_iter().flatten().find_map(|a| a.path(&[k, what])?.attr("val"));
        let fmt = |k: &str, d: &str| numbering(k, "numFmt").unwrap_or(d).to_string();
        // The first number, less one: it is added before each note.
        let start = |k: &str| numbering(k, "numStart").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).clamp(1, 32767) - 1;
        let restart = |k: &str| match numbering(k, "numRestart") {
            Some("eachPage") if k == "footnotePr" => NoteRestart::Page,
            Some("eachSect") => NoteRestart::Section,
            _ => NoteRestart::Never,
        };
        let note_rules = [("footnotePr", "decimal"), ("endnotePr", "lowerRoman")].map(|(k, f)| NoteRules { format: fmt(k, f), start: start(k) + 1, restart: restart(k) });
        let note_place = match numbering("footnotePr", "pos") {
            Some("beneathText") => NotePlace::Beneath,
            Some("sectEnd" | "docEnd") => NotePlace::End,
            _ => NotePlace::Foot,
        };
        let left = within.as_ref().map_or_else(|| crate::alt_chunk::Left::of(q), |w| w.left.clone());
        let mut l = DocReader {
            q,
            e,
            n: num,
            rels,
            bullet_rels,
            fields: vec![],
            notes: vec![],
            origin,
            notes_rels,
            note_count: [start("footnotePr"), start("endnotePr")],
            notes_format: [fmt("footnotePr", "decimal"), fmt("endnotePr", "lowerRoman")],
            note_mark: None,
            comments,
            extra,
            revision: None,
            has_changes: false,
            open: vec![],
            alone: spans.is_some(),
            covered: false,
            spans: spans.unwrap_or_default(),
            last_span: None,
            closed: Default::default(),
            waiting: vec![],
            ruby: None,
            guides: 0,
            covering: Default::default(),
            images: std::mem::take(images),
            warnings,
            linked_boxes: false,
            depth: 0,
            around: 0.,
            diagrams: Default::default(),
            known_charts: Default::default(),
            signatures: Default::default(),
            vml_types,
            in_note: false,
            deleted: false,
            fonts: vec![],
            form: 0,
            placeholder: false,
            hint: false,
            forms: false,
            sections: vec![],
            section_ends: vec![],
            indent_of_text: false,
            alt_chunks: false,
            usual_styles: None,
            left,
            gutter_top: aj.as_deref().and_then(|a| a.child("gutterAtTop")).is_some_and(|x| x.active()),
        };
        if let Some(w) = &mut within {
            l.notes = std::mem::take(&mut w.notes);
            l.note_count = w.count;
        }
        let compat = |k: &str| aj.as_deref().and_then(|a| a.child("compat")).and_then(|c| c.child(k)).is_some_and(|x| x.active());
        // The mode of Word 2013 on, unless a document that came from ODF says otherwise.
        let setting = |k: &str| {
            let c = aj.as_deref()?.child("compat")?;
            c.children.iter().filter(|x| x.is("compatSetting")).find(|x| x.attr("name") == Some(k))?.attr("val")?.parse::<i32>().ok()
        };
        l.indent_of_text = setting("compatibilityMode").is_none_or(|m| m < 15);
        let shrink_spaces = setting("compatibilityMode").is_some_and(|m| m >= 15) && setting("shrinkJustifiedSpaces") != Some(0);
        let mut d = Document {
            shrink_spaces,
            endnotes_apart: setting("endnotesApart") == Some(1),
            note_gap,
            note_line,
            note_rules,
            note_place,
            background: n.child("background").and_then(|b| b.attr("color")).filter(|c| c.len() == 6).and_then(|c| u32::from_str_radix(c, 16).ok()),
            comments: list,
            show_changes: true,
            track_changes: aj.as_deref().and_then(|a| a.child("trackRevisions")).is_some_and(|x| x.active()),
            even_and_odd_headers: aj.as_deref().and_then(|a| a.child("evenAndOddHeaders")).is_some_and(|x| x.active()),
            mirrored: aj.as_deref().and_then(|a| a.child("mirrorMargins")).is_some_and(|x| x.active()),
            add_spacing: compat("doNotUseHTMLParagraphAutoSpacing"),
            no_expand_break: compat("doNotExpandShiftReturn"),
            grid_in_tables: compat("adjustLineHeightInTable") || setting("AdjustTableLineHeightsToGridHeight") == Some(1),
            grid_plus_text: setting("MsWordCompGridMetrics") == Some(0),
            hyphenation: aj.as_deref().and_then(|a| a.child("autoHyphenation")).is_some_and(|x| x.active()),
            hyphen_options: aj.as_deref().map(crate::typography::hyphen_options).unwrap_or_default(),
            default_tab: aj
                .as_ref()
                .and_then(|a| a.child("defaultTabStop"))
                .and_then(|t| twips(t, "val"))
                .filter(|t| *t >= 1.)
                .unwrap_or(36.),
            ..Default::default()
        };
        let mut areas = HashMap::new();
        let mut blocks: Vec<Block> = vec![];
        // Sections end at the paragraph that carries their properties.
        let mut before = None;
        for x in &body.children {
            // Whether what goes just before is a hidden section.
            let previous = before.replace(x.is("sdt") && named_section(x).is_some_and(|s| s.hidden));
            if x.is("sectPr") {
                let mut s = l.section(x, d.sections.last(), &mut areas);
                s.blocks = std::mem::take(&mut blocks);
                d.sections.push(s);
                l.restart_notes(&d.note_rules);
                continue;
            }
            l.block(x, &[], &mut blocks);
            // Also inside a control: LibreOffice leaves them at the end of the one of an index.
            let mut done = 0;
            for (end, sp) in std::mem::take(&mut l.section_ends) {
                let rest = blocks.split_off(end - done);
                done = end;
                let mut s = l.section(&sp, d.sections.last(), &mut areas);
                // All of it is hidden: the empty paragraph that ends it is not seen either.
                if s.start == Start::Continuous && matches!(&blocks[..], [Block::Paragraph(p)] if p.chunks.is_empty()) && previous == Some(true) {
                    blocks.clear();
                }
                s.blocks = std::mem::replace(&mut blocks, rest);
                d.sections.push(s);
                l.restart_notes(&d.note_rules);
            }
        }
        if !blocks.is_empty() || d.sections.is_empty() {
            let mut s = d.sections.last().cloned().unwrap_or_default();
            s.blocks = blocks;
            d.sections.push(s);
        }
        *images = l.images;
        match within {
            Some(w) => (w.notes, w.count) = (l.notes, l.note_count),
            None => d.notes = l.notes,
        }
        d.has_changes = l.has_changes;
        d.alt_chunks = l.alt_chunks;
        d.spans = std::mem::take(&mut l.spans);
        d.vml_types = std::mem::take(&mut l.vml_types);
        d.forms = l.forms;
        d.named_sections = std::mem::take(&mut l.sections);
        // Title, subject and author only matter to the fields that show them.
        let (mut alive, mut of_headings, mut own) = (false, false, false);
        all_paragraphs(&d, &mut |p| p.chunks.iter().for_each(|t| {
            if let RunContent::Field(f) = &t.content {
                alive = true;
                of_headings |= matches!(f.kind, crate::fields::LiveField::StyleRef(_));
                own |= matches!(f.kind, crate::fields::LiveField::Property(_) | crate::fields::LiveField::Variable { .. });
            }
        }));
        d.shows_headings = of_headings;
        d.of_page = of_page;
        if alive {
            let p = ooxml::properties::read(l.q);
            let custom = if own { crate::fields::Custom::read(l.q, part) } else { Default::default() };
            d.field_data = crate::fields::FieldData { title: p.title, subject: p.subject, author: p.author, path: None, custom: custom.into() };
        }
        d.linked_boxes = l.linked_boxes;
        d.fonts = l.q.font_table(&l.rels);
        d.opening = crate::Opening {
            editable: aj.as_deref().and_then(crate::edit::protection_of).is_none_or(|p| matches!(p.allows, ooxml::protection::Allows::Tracked | ooxml::protection::Allows::Forms)),
            style: d.sections.iter_mut().find(|s| !s.blocks.is_empty()).and_then(|s| crate::first_paragraph(&mut s.blocks)).map(|p| crate::edit::shown_style(est.as_deref(), &p.prop.style)).unwrap_or_default(),
            // Not again for what is read inside of an open document.
            styles: if outer && !l.q.unseen { crate::edit::first_styles(est.as_deref(), &mut l.e, 8) } else { vec![] },
        };
        d.warnings = l.warnings.into_iter().collect();
        if l.q.cut {
            d.warnings.insert(0, ooxml::CUT.into());
        }
        d.lists = l.n.into();
        d.usual = Arc::new(l.e.usual());
        Ok(d)
    }
}


/// Whether a box is as high as its text asks for.
fn fits_text(body: Option<&Node>) -> bool {
    body.is_some_and(|b| b.child("spAutoFit").is_some() || b.child("extLst").is_some_and(|l| l.all_items("ext").any(|e| e.attr("uri") == Some(ooxml::GROWS))))
}
/// The margins of a text that does not wrap: it has all the room it wants past the side it does not
/// start from, or past both if it is centred. With paragraphs at several sides, or with something that is
/// measured from its beginning, the shape is what they have in common.
fn unwrapped([t, r, b, l]: [f32; 4], blocks: &[Block]) -> [f32; 4] {
    const ROOM: f32 = 3000.;
    // Past its right, and past its left.
    let past = |b: &Block| match b {
        Block::Paragraph(p) => match (p.prop.align, p.prop.rtl) {
            (Align::Center, _) => Some((true, true)),
            (Align::Right, false) | (Align::Left | Align::Justified, true) => Some((false, true)),
            (Align::Left | Align::Justified, false) | (Align::Right, true) => Some((true, false)),
            _ => None,
        },
        _ => None,
    };
    let Some(at) = blocks.first().and_then(past).filter(|v| blocks.iter().all(|b| past(b) == Some(*v))) else { return [t, r, b, l] };
    if at.1 && blocks.iter().any(|b| matches!(b, Block::Paragraph(p) if p.chunks.iter().any(|c| matches!(c.content, RunContent::Tab)))) {
        return [t, r, b, l];
    }
    [t, if at.0 { r - ROOM } else { r }, b, if at.1 { l - ROOM } else { l }]
}
/// Vertical alignment of the text inside a shape.
fn box_vertical(body: Option<&Node>) -> Vertical {
    match body.and_then(|c| c.attr("anchor")) {
        Some("ctr") => Vertical::Center,
        Some("b") => Vertical::Bottom,
        _ => Vertical::Top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_text_that_does_not_wrap_has_room_past_its_side() {
        let p = |align: Align, tab: bool| Block::Paragraph(Paragraph { prop: PropP { align, ..Default::default() }, chunks: if tab { vec![Run { prop: Default::default(), content: RunContent::Tab }] } else { vec![] }, ..Default::default() });
        let room = |v: &[Block]| { let m = unwrapped([1.; 4], v); (m[1] < 0., m[3] < 0.) };
        assert_eq!(room(&[p(Align::Left, true)]), (true, false));
        assert_eq!(room(&[p(Align::Right, false)]), (false, true));
        assert_eq!(room(&[p(Align::Center, false), p(Align::Center, false)]), (true, true));
        // The second one would begin far out of the shape, and the tab stops would go with it.
        assert_eq!(room(&[p(Align::Center, false), p(Align::Left, false)]), (false, false));
        assert_eq!((room(&[p(Align::Center, true)]), room(&[])), ((false, false), (false, false)));
    }
    use std::io::Write;

    fn doc(body: &str, parts: &[(&str, &str, &str)]) -> Document {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let tmp = testdir::TempDir::new("docx-reader");
        let p = tmp.join(format!("{}.docx", N.fetch_add(1, Ordering::Relaxed)));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        let mut put = |n: &str, s: &str| {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        };
        put("_rels/.rels", "<R><Relationship Id='a' Type='x/officeDocument' Target='word/document.xml'/></R>");
        put("word/document.xml", &format!("<w:document><w:body>{body}</w:body></w:document>"));
        let mut r = String::new();
        for (t, n, s) in parts {
            put(&format!("word/{n}"), s);
            r += &format!("<Relationship Id='{t}' Type='x/{t}' Target='{n}'/>");
        }
        put("word/_rels/document.xml.rels", &format!("<R>{r}</R>"));
        z.finish().unwrap();
        let d = Document::open(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        d
    }
    fn para(d: &Document, i: usize) -> &Paragraph {
        match &d.sections[0].blocks[i] {
            Block::Paragraph(p) => p,
            _ => panic!(),
        }
    }
    const STYLES: &str = "<s><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val='24'/></w:rPr></w:rPrDefault></w:docDefaults>\
      <w:style w:type='paragraph' w:default='1' w:styleId='N'><w:rPr><w:rFonts w:ascii='Arial'/></w:rPr></w:style>\
      <w:style w:type='paragraph' w:styleId='T'><w:basedOn w:val='N'/><w:pPr><w:jc w:val='center'/></w:pPr><w:rPr><w:b/><w:sz w:val='40'/></w:rPr></w:style>\
      <w:style w:type='paragraph' w:styleId='U'><w:basedOn w:val='T'/><w:rPr><w:b w:val='0'/></w:rPr></w:style>\
      <w:style w:type='paragraph' w:styleId='C1'><w:basedOn w:val='C2'/></w:style><w:style w:type='paragraph' w:styleId='C2'><w:basedOn w:val='C1'/><w:rPr><w:i/></w:rPr></w:style></s>";

    /// Found by the fuzzer: the "format" named on the placeholder of an image that cannot be
    /// shown was all of its target when the target had no dot; a thousand such images with a
    /// long target took gigabytes to draw.
    #[test]
    fn placeholder_of_an_image_names_a_short_format() {
        let name = "M0 0L1 1".repeat(5000);
        let pic = "<w:p><w:r><w:drawing><wp:inline><wp:extent cx='952500' cy='476250'/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed='image'/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
        for (target, want) in [(&name[..], "Imagen  no compatible"), ("a.b/x", "Imagen  no compatible"), ("x.tiff", "Imagen TIFF no compatible")] {
            let d = doc(pic, &[("image", target, "no image")]);
            let s = para(&d, 0).chunks.iter().find_map(|c| match &c.content {
                RunContent::Object(o) => match &o.drawing {
                    Drawing::Stub(s) => Some(s.clone()),
                    _ => None,
                },
                _ => None,
            });
            assert_eq!(s.as_deref(), Some(want));
        }
    }
    #[test]
    fn svg_of_a_picture_without_its_png() {
        let pic = |blip: &str| format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx='952500' cy='476250'/><a:graphic><a:graphicData><pic:pic><pic:blipFill>{blip}</pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>");
        let ext = "<a:extLst><a:ext><asvg:svgBlip r:embed='image'/></a:ext></a:extLst>";
        for blip in [format!("<a:blip>{ext}</a:blip>"), format!("<a:blip r:embed='lost'>{ext}</a:blip>"), "<a:blip r:embed='image'/>".into()] {
            let d = doc(&pic(&blip), &[("image", "a.svg", "<svg><rect width='9' height='9'/></svg>")]);
            assert!(para(&d, 0).chunks.iter().any(|c| matches!(&c.content, RunContent::Object(o) if matches!(o.drawing, Drawing::Image { .. }))), "{blip}");
        }
    }
    /// A comment on no text is shown on the word before it, on the first one or on the empty paragraph.
    #[test]
    fn comments_on_no_text() {
        // Word writes only the reference; LibreOffice, in ODT, a range with nothing inside.
        for range in [false, true] {
            let r = |i: u32| {
                let range = if range { format!("<w:commentRangeStart w:id='{i}'/><w:commentRangeEnd w:id='{i}'/>") } else { String::new() };
                format!("{range}<w:r><w:commentReference w:id='{i}'/></w:r>")
            };
            let c = format!("<w:p><w:r><w:t>uno dos </w:t></w:r><w:ins w:id='9' w:author='Ana'>{}</w:ins>{}<w:r><w:t>tres</w:t></w:r></w:p><w:p>{}<w:r><w:t>cuatro cinco</w:t></w:r></w:p><w:p>{}</w:p>", r(1), r(2), r(3), r(4));
            let list: String = (1..=4).map(|i| format!("<w:comment w:id='{i}' w:author='Ana'><w:p><w:r><w:t>Ojo</w:t></w:r></w:p></w:comment>")).collect();
            let d = doc(&c, &[("comments", "c.xml", &format!("<w:comments>{list}</w:comments>"))]);
            let v = |i: usize| para(&d, i).chunks.iter().map(|t| (if let RunContent::Text(s) = &t.content { s.as_str() } else { "" }, t.prop.comment.as_deref())).collect::<Vec<_>>();
            assert_eq!(v(0), [("uno ", None), ("dos", Some("0 1")), (" tres", None)]);
            assert_eq!(v(1), [("cuatro", Some("2")), (" cinco", None)]);
            assert_eq!((v(2), para(&d, 2).end.comment.as_deref()), (vec![], Some("3")));
        }
    }
    /// And so it is in a cell, in a footnote and in a header.
    #[test]
    fn comments_on_no_text_away_from_the_body() {
        let p = |i: u32, t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r><w:r><w:commentReference w:id='{i}'/></w:r></w:p>");
        let body = format!("<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl><w:p><w:r><w:footnoteReference w:id='5'/></w:r></w:p><w:sectPr><w:headerReference w:type='default' r:id='header'/></w:sectPr>", p(1, "la celda"));
        let list: String = (1..=3).map(|i| format!("<w:comment w:id='{i}' w:author='Ana'><w:p><w:r><w:t>Ojo</w:t></w:r></w:p></w:comment>")).collect();
        let parts = [("comments", "c.xml", format!("<w:comments>{list}</w:comments>")), ("footnotes", "f.xml", format!("<w:footnotes><w:footnote w:id='5'>{}</w:footnote></w:footnotes>", p(2, "la nota"))), ("header", "h.xml", format!("<w:hdr>{}</w:hdr>", p(3, "el encabezado")))];
        let d = doc(&body, &parts.each_ref().map(|x| (x.0, x.1, x.2.as_str())));
        let mut v = vec![];
        crate::all_paragraphs(&d, &mut |p| v.extend(p.chunks.iter().filter_map(|t| match &t.content { RunContent::Text(s) => Some((s.clone(), t.prop.comment.as_ref()?.to_string())), _ => None })));
        v.sort_by(|a, b| a.1.cmp(&b.1));
        assert_eq!(v, [("celda", "0"), ("nota", "1"), ("encabezado", "2")].map(|x| (x.0.to_string(), x.1.to_string())));
    }
    /// The numbers of a header are not of the text, that goes on with its own in the next section.
    #[test]
    fn lists_of_a_header_count_apart() {
        let item = |n: u32| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val='0'/><w:numId w:val='{n}'/></w:numPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>");
        let section = "<w:sectPr><w:headerReference w:type='default' r:id='header'/></w:sectPr>";
        let body = format!("{}<w:p><w:pPr>{section}</w:pPr></w:p>{}{}{section}", item(1).repeat(2), item(1), item(2).repeat(2));
        let numbers = "<w:numbering><w:abstractNum w:abstractNumId='0'><w:lvl w:ilvl='0'><w:start w:val='1'/><w:numFmt w:val='decimal'/><w:lvlText w:val='%1.'/></w:lvl></w:abstractNum><w:num w:numId='1'><w:abstractNumId w:val='0'/></w:num><w:num w:numId='2'><w:abstractNumId w:val='0'/><w:lvlOverride w:ilvl='0'><w:startOverride w:val='1'/></w:lvlOverride></w:num></w:numbering>";
        let d = doc(&body, &[("header", "h.xml", &format!("<w:hdr>{}{}</w:hdr>", item(1).repeat(3), item(2))), ("numbering", "n.xml", numbers)]);
        let marks = |b: &[Block]| {
            let mut v = vec![];
            crate::paragraphs(b, &mut |p| v.extend(p.mark.as_ref().map(|m| m.text.to_string())));
            v.join(" ")
        };
        assert_eq!(d.sections.iter().map(|s| marks(&s.blocks)).collect::<Vec<_>>(), ["1. 2.", "3. 1. 2."]);
        assert_eq!(marks(d.sections[1].headers[0].as_ref().unwrap()), "1. 2. 3. 1.");
    }
    /// Made on purpose to take long: the time grows with the file, not with its square.
    #[test]
    fn many_comments_on_no_text() {
        const N: usize = 100_000;
        let one = |i: usize| format!("<w:r><w:commentReference w:id='{i}'/></w:r>");
        let same = format!("<w:p><w:r><w:t>uno</w:t></w:r>{}</w:p>", one(1).repeat(N));
        let tabs = format!("<w:p><w:r><w:t>uno</w:t></w:r>{}</w:p>", format!("<w:r><w:tab/></w:r>{}", one(1)).repeat(N));
        let long = format!("<w:p><w:r><w:t>{}</w:t></w:r>{}</w:p>", "a".repeat(1 << 20), (0..N).map(one).collect::<String>());
        let before = format!("<w:p>{}</w:p>", format!("<w:r><w:tab/></w:r>{}", one(1)).repeat(N));
        let ranges = format!("<w:p><w:r><w:t>uno</w:t></w:r>{}{}</w:p>", (0..N).map(|i| format!("<w:commentRangeStart w:id='{i}'/><w:r><w:t>a</w:t></w:r><w:commentRangeEnd w:id='{i}'/>")).collect::<String>(), (0..N).rev().map(one).collect::<String>());
        let all: String = (0..N).map(|i| format!("<w:comment w:id='{i}'/>")).collect();
        for (n, c) in [("same", same), ("tabs", tabs), ("long", long), ("before", before), ("ranges", ranges)] {
            let t = testdir::CpuTimer::start();
            doc(&c, &[("comments", "c.xml", &format!("<w:comments>{all}</w:comments>"))]);
            assert!(t.elapsed().as_secs_f64() < 3., "{n}: {:?}", t.elapsed());
        }
    }
    #[test]
    fn comments_with_author() {
        let c = "<w:p><w:r><w:t>a</w:t></w:r><w:commentRangeStart w:id='3'/><w:r><w:t>b</w:t></w:r></w:p><w:p><w:r><w:t>c</w:t></w:r><w:commentRangeEnd w:id='3'/><w:r><w:t>d</w:t></w:r></w:p>";
        let d = doc(c, &[("comments", "c.xml", "<w:comments><w:comment w:id='3' w:author='Ana'><w:p><w:r><w:t>Ojo</w:t></w:r></w:p></w:comment></w:comments>")]);
        let v: Vec<Option<&str>> = (0..2).flat_map(|i| &para(&d, i).chunks).map(|t| t.prop.comment.as_deref()).collect();
        assert_eq!(v, [None, Some("0"), Some("0"), None]);
        assert_eq!(d.comments_text("0"), "Ana: Ojo");
        // LibreOffice writes zeros if there is no date.
        let d = doc(c, &[("comments", "c.xml", "<w:comments><w:comment w:id='3' w:author='Ana' w:date='0000-00-00T00:00:00'><w:p/></w:comment></w:comments>")]);
        assert_eq!(d.comments[0].date, "");
    }
    #[test]
    fn inheritance_and_cycles() {
        let d = doc(
            "<w:p><w:pPr><w:pStyle w:val='U'/></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>a</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val='C1'/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>",
            &[("styles", "styles.xml", STYLES)],
        );
        let p = para(&d, 0);
        let c = &p.chunks[0].prop;
        assert_eq!((&*c.font, c.size, c.bold, c.italic, p.prop.align), ("Arial", 20., false, true, Align::Center));
        assert!(para(&d, 1).chunks[0].prop.italic);
    }
    #[test]
    fn changes_and_fields() {
        let d = doc(
            "<w:p><w:r><w:t>a</w:t></w:r><w:ins><w:r><w:t>b</w:t></w:r></w:ins><w:del><w:r><w:delText>x</w:delText></w:r></w:del>\
             <w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText> SAVEDATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r><w:r><w:t>hoy</w:t></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>\
             <w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r></w:p>",
            &[],
        );
        let p = para(&d, 0);
        // Deleted text is read, marked, to show it struck through.
        assert_eq!(p.text(), "abxhoy");
        let t: Vec<_> = p.chunks.iter().take(3).map(|t| t.prop.change.as_ref().map(|c| c.kind)).collect();
        assert_eq!(t, [None, Some(RevisionKind::Inserted), Some(RevisionKind::Deleted)]);
        assert!(d.has_changes);
        assert!(matches!(p.chunks.last().unwrap().content, RunContent::PageNum));
        assert!(d.warnings.is_empty());
    }
    /// What nobody wrote is not spell checked: the results of the fields and the hints.
    #[test]
    fn what_nobody_wrote() {
        let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType='{t}'/></w:r>");
        let r = |t: &str| format!("<w:r><w:t>{t}</w:t></w:r>");
        let field = |i: &str, t: &str| format!("{}<w:r><w:instrText> {i} </w:instrText></w:r>{}{}{}", fc("begin"), fc("separate"), r(t), fc("end"));
        let hint = |p: &str, t: &str| format!("<w:sdt><w:sdtPr>{p}</w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>", r(t));
        let d = doc(
            &format!(
                "<w:p>{}{}{}{}<w:fldSimple w:instr=' MERGEFIELD Direccion '>{}</w:fldSimple>{}{}{}{}</w:p><w:p>{}<w:r><w:instrText>TOC</w:instrText></w:r>{}{}</w:p><w:p>{}{}{}</w:p>",
                r("a"), field("MERGEFIELD Direccion", "B"), field("SEQ Figura", "C"), field("HYPERLINK \"https://x.org\"", "d"), r("E"), field("FORMTEXT", "f"), hint("<w:showingPlcHdr/>", "G"), hint("", "h"), r("i"),
                fc("begin"), fc("separate"), r("J"), r("K"), fc("end"), r("l")
            ),
            &[],
        );
        let v: Vec<_> = (0..3).flat_map(|i| para(&d, i).chunks.iter().map(|c| (c.prop.computed, format!("{:?}", c.content))).collect::<Vec<_>>()).collect();
        assert_eq!(v.len(), 10, "{v:?}");
        // In capitals here, what nobody wrote.
        assert!(v.iter().all(|(c, t)| *c == t.trim_start_matches("Text(\"").starts_with(char::is_uppercase)), "{v:?}");
    }
    #[test]
    fn unclosed_field_does_not_hide() {
        let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType='{t}'/></w:r>");
        let page_idx = format!("{}<w:r><w:instrText>PAGE</w:instrText></w:r>{}<w:r><w:t>7</w:t></w:r>", fc("begin"), fc("separate"));
        let d = doc(&format!("<w:p>{page_idx}<w:del>{}</w:del></w:p><w:p><w:r><w:t>sigue</w:t></w:r></w:p>", fc("end")), &[]);
        assert_eq!(para(&d, 1).text(), "sigue");
        let d = doc(&format!("<w:p>{page_idx}</w:p><w:p><w:r><w:t>sigue</w:t></w:r></w:p>"), &[]);
        assert!(matches!(para(&d, 0).chunks[0].content, RunContent::PageNum));
        assert_eq!((para(&d, 1).text(), d.warnings.len()), ("sigue".into(), 1));
        // A normal field can span several paragraphs, like a table of contents.
        let d = doc(&format!("<w:p>{}<w:r><w:instrText>TOC</w:instrText></w:r>{}<w:r><w:t>uno</w:t></w:r></w:p><w:p><w:r><w:t>dos</w:t></w:r>{}</w:p>", fc("begin"), fc("separate"), fc("end")), &[]);
        assert_eq!((para(&d, 0).text(), para(&d, 1).text(), d.warnings.len()), ("uno".into(), "dos".into(), 0));
    }
    #[test]
    fn forms() {
        let field = |ff: &str, i: &str| format!("<w:r><w:fldChar w:fldCharType='begin'><w:ffData>{ff}</w:ffData></w:fldChar></w:r><w:r><w:instrText>{i}</w:instrText></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>");
        let d = doc(
            &format!(
                "<w:p>{}{}{}</w:p>",
                field("<w:checkBox><w:default w:val='0'/><w:checked/></w:checkBox>", "FORMCHECKBOX"),
                field("<w:checkBox><w:default w:val='0'/></w:checkBox>", "FORMCHECKBOX"),
                field("<w:ddList><w:result w:val='1'/><w:listEntry w:val='A'/><w:listEntry w:val='B'/></w:ddList>", "FORMDROPDOWN")
            ),
            &[],
        );
        assert_eq!(para(&d, 0).text(), "☒☐B");
    }
    #[test]
    fn legacy_group() {
        let bbox = |l: u32, t: &str| format!("<v:shape style='position:absolute;left:{l};top:0;width:2880;height:720'><v:textbox><w:txbxContent><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape>");
        let d = doc(&format!("<w:p><w:r><w:pict><v:group style='width:288pt;height:36pt' coordsize='5760,720'>{}{}</v:group></w:pict></w:r></w:p>", bbox(0, "uno"), bbox(2880, "dos")), &[]);
        let RunContent::Object(o) = &para(&d, 0).chunks[0].content else { panic!() };
        let Drawing::Group(v) = &o.drawing else { panic!() };
        assert_eq!((o.width, o.height, v[0].0, v[1].0), (288., 36., [0., 0., 144., 36.], [144., 0., 144., 36.]));
    }
    #[test]
    fn alternate_not_duplicated() {
        let bbox = "<w:txbxContent><w:p><w:r><w:t>caja</w:t></w:r></w:p></w:txbxContent>";
        let d = doc(
            &format!("<w:p><w:r><mc:AlternateContent><mc:Choice><w:drawing><wp:anchor><wp:extent cx='1270000' cy='635000'/><a:graphic><a:graphicData><wps:wsp><wps:txbx>{bbox}</wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape style='width:100pt;height:50pt'><v:textbox>{bbox}</v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>"),
            &[],
        );
        let mut t = vec![];
        paragraphs(&d.sections[0].blocks, &mut |p| t.push(p.text()));
        assert_eq!(t, ["", "caja"]);
        let RunContent::Object(o) = &para(&d, 0).chunks[0].content else { panic!() };
        assert_eq!((o.width, o.height, o.anchor.is_some()), (100., 50., true));
    }
    /// Word writes its shapes as an alternative: a deleted one was not seen, as those of a plain drawing are.
    #[test]
    fn a_deleted_alternate_is_seen() {
        let drawing = "<w:drawing><wp:inline><wp:extent cx='1270000' cy='635000'/><a:graphic><a:graphicData><wps:wsp><wps:txbx><w:txbxContent><w:p><w:r><w:t>caja</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing>";
        let alternate = format!("<mc:AlternateContent><mc:Choice>{drawing}</mc:Choice><mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent>");
        for inside in [drawing, &alternate] {
            let d = doc(&format!("<w:p><w:del w:id='1' w:author='a'><w:r>{inside}</w:r></w:del></w:p>"), &[]);
            let mut t = vec![];
            paragraphs(&d.sections[0].blocks, &mut |p| t.push(p.text()));
            assert_eq!((t.len(), para(&d, 0).chunks.len()), (2, 1), "{inside}");
        }
    }
    /// A line that does not say its width has that of the theme, by the style of its shape.
    #[test]
    fn lines_of_the_width_of_the_theme() {
        let theme = |v: &str| format!("<a:theme><a:themeElements><a:clrScheme><a:accent1><a:srgbClr val='112233'/></a:accent1></a:clrScheme><a:fmtScheme><a:lnStyleLst>{v}</a:lnStyleLst></a:fmtScheme></a:themeElements></a:theme>");
        let widths = "<a:ln w='9525'/><a:ln w='25400'/><a:ln w='38100'/>";
        let of = |geometry: &str, ln: &str, idx: u8, lines: &str| {
            let sp = format!("<wps:spPr><a:prstGeom prst='{geometry}'/>{ln}</wps:spPr><wps:style><a:lnRef idx='{idx}'><a:schemeClr val='accent1'/></a:lnRef></wps:style>");
            let d = doc(&format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx='1270000' cy='635000'/><a:graphic><a:graphicData><wps:wsp>{sp}</wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"), &[("theme", "theme/theme1.xml", &theme(lines))]);
            let RunContent::Object(o) = &para(&d, 0).chunks[0].content else { panic!() };
            match &o.drawing {
                Drawing::Rect { border, .. } | Drawing::Figure { border, .. } => *border,
                Drawing::Line { thickness, color, .. } => Some((*thickness, *color)),
                Drawing::Art(a) => a.line.as_ref().map(|l| (l.thickness, l.color)),
                x => panic!("{x:?}"),
            }
        };
        for g in ["rect", "ellipse", "star5", "line"] {
            assert_eq!(of(g, "", 2, widths), Some((2., 0x112233)), "{g}");
            assert_eq!(of(g, "<a:ln><a:prstDash val='dash'/></a:ln>", 3, widths), Some((3., 0x112233)), "{g}");
            // Its own goes first, and a theme that says nothing changes nothing.
            assert_eq!(of(g, "<a:ln w='12700'/>", 2, widths), Some((1., 0x112233)), "{g}");
            // One with no width, as LibreOffice writes them, is seen.
            assert_eq!(of(g, "<a:ln w='0'/>", 2, widths), Some((0.5, 0x112233)), "{g}");
            assert_eq!(of(g, "", 2, ""), Some((0.75, 0x112233)), "{g}");
        }
        assert_eq!(of("rect", "", 0, widths), None);
    }
    /// LibreOffice ends the section of the preliminaries inside the control of the index.
    #[test]
    fn a_section_can_end_inside_a_control() {
        let end = "<w:p><w:pPr><w:sectPr><w:pgSz w:w='10000' w:h='8000'/></w:sectPr></w:pPr></w:p>";
        let d = doc(&format!("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:sdt><w:sdtContent><w:p><w:r><w:t>b</w:t></w:r></w:p>{end}<w:p><w:r><w:t>c</w:t></w:r></w:p>{end}<w:p/></w:sdtContent></w:sdt><w:p><w:r><w:t>d</w:t></w:r></w:p><w:sectPr/>"), &[]);
        let n: Vec<_> = d.sections.iter().map(|s| (s.blocks.len(), s.width)).collect();
        assert_eq!(n[..2], [(3, 500.), (2, 500.)]);
        assert_eq!((n.len(), n[2].0), (3, 2));
    }

    #[test]
    fn notes_sections_tables() {
        let d = doc(
            "<w:p><w:pPr><w:sectPr><w:pgSz w:w='10000' w:h='8000'/></w:sectPr></w:pPr><w:r><w:t>a</w:t></w:r><w:r><w:footnoteReference w:customMarkFollows='0' w:id='3'/></w:r></w:p>\
             <w:tbl><w:tblPr><w:tblBorders><w:top w:val='single' w:sz='8'/><w:insideV w:val='single'/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w='1000'/><w:gridCol w:w='2000'/></w:tblGrid>\
             <w:tr><w:tc><w:tcPr><w:vMerge w:val='restart'/><w:shd w:val='clear' w:fill='FF0000'/></w:tcPr><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl><w:sectPr/>",
            &[("footnotes", "f.xml", "<f><w:footnote w:id='-1' w:type='separator'/><w:footnote w:id='3'><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t> nota</w:t></w:r></w:p></w:footnote></f>")],
        );
        assert_eq!((d.sections.len(), d.sections[0].width, d.notes.len()), (2, 500., 1));
        let Block::Paragraph(n) = &d.notes[0].blocks[0] else { panic!() };
        assert_eq!(n.text(), "1 nota");
        let Block::Table(t) = &d.sections[1].blocks[0] else { panic!() };
        assert_eq!(t.grid, [50., 100.]);
        let c = &t.rows[0].cells;
        assert_eq!((c[0].union, c[0].background, c[0].borders[0].unwrap().thickness), (UnionV::Start, Some(0xFF0000), 1.));
        assert!(c[0].borders[1].is_some() && c[1].borders[1].is_none());
    }
}

/// Alternative text of an object, on one line and of a reasonable length.
fn alt_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(2000).collect()
}
