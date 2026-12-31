//! ODT (and OTT, and the flat ODT `.fodt`) to the neutral model.
use ooxml::contour::Contour;
use ooxml::light_sort::LightSort as _;
use super::dom::{self, E, H};
use super::indents::{Indents, To};
use super::model::*;
use super::word_kept::{self, WordKept};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Gradients of a document that are looked at.
const MAX_SHADES: usize = 10_000;

mod page_fill;
mod shapes;
pub(super) use shapes::{each, remap};
use shapes::is_shape;

/// Repeated rows, columns and cells: a hostile file could ask for millions.
const MAX_REPEATED: usize = 1024;
/// Cells in the whole document.
const MAX_CELLS: usize = 400_000;

/// The names of the comments that say where they end.
fn ends<'a>(roots: impl Iterator<Item = &'a E>) -> HashSet<&'a str> {
    let mut v: Vec<&E> = roots.collect();
    let mut o = HashSet::new();
    while let Some(x) = v.pop() {
        if x.is("office:annotation-end") {
            o.extend(x.attr("office:name"));
        }
        v.extend(x.elems());
    }
    o
}

/// A heading that takes no number, even inside an item of a list. Only headings can say it: in a
/// paragraph LibreOffice does not look at it either.
fn is_list_header(e: &E) -> bool {
    e.is("text:h") && e.attr("text:is-list-header") == Some("true")
}

pub fn read(b: &[u8]) -> Result<Doc, String> {
    read_changed(b, &mut |_| {})
}
/// Reads a document after changing its content.
pub fn read_changed(b: &[u8], change: &mut dyn FnMut(&mut E)) -> Result<Doc, String> {
    let plain = {
        let begin = &b[..b.len().min(512)];
        let s = String::from_utf8_lossy(begin);
        s.trim_start_matches('\u{feff}').trim_start().starts_with('<')
    };
    if plain {
        let (root, cut) = dom::read_whole(b)?;
        if !root.n.ends_with(":document") && root.n != "office:document" {
            return Err("No es un documento de texto ODF.".into());
        }
        let mut l = Reader::new(&root, &root, &root, None);
        l.absolute_tabs = absolute_tabs(b);
        compatibility(&mut l.doc, b);
        l.page_zero = page_zero(&root);
        l.template = root.attr("office:mimetype").is_some_and(|m| m.ends_with("-template"));
        l.read_all(&root)?;
        // LibreOffice opens flat files over a new document of its own, which kerns its letters.
        l.doc.default_rp.kern.get_or_insert(true);
        if cut {
            l.doc.warn(crate::CUT);
        }
        l.controls.warnings(false).for_each(|w| l.doc.warn(w));
        l.settle_lines();
        return Ok(l.doc);
    }
    let mut q = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    // The package gives names in lower case.
    let macros = q.names().any(crate::macros::is_macro);
    let template = q.exists("mimetype") && q.part("mimetype").is_ok_and(|m| m.trim_ascii().ends_with(b"-template"));
    let part = |q: &mut ooxml::Package, n: &str| if q.exists(n) { q.part(n).ok() } else { None };
    let (bs, bm) = (part(&mut q, "styles.xml"), part(&mut q, "meta.xml"));
    // A template with only styles is a blank document. One whose text is damaged is not: it would be saved without it.
    let there = q.exists("content.xml");
    let blank = || if there { None } else { bs.is_some().then(|| b"<office:document-content><office:body><office:text/></office:body></office:document-content>".to_vec()) };
    let bc = match q.part("content.xml") {
        Err(e) if there => return Err(e.to_string()),
        r => r.ok().or_else(blank).ok_or("Al documento le falta su contenido (content.xml).")?,
    };
    // Styles are parsed together with the content: opening is what users notice most.
    let (content, styles, meta) = std::thread::scope(|h| {
        let other_ones = h.spawn(|| {
            let read = |b: Option<Vec<u8>>| b.and_then(|b| dom::read(&b).ok()).unwrap_or_default();
            (read(bs), read(bm))
        });
        let c = dom::read_whole(&bc);
        let (s, m) = other_ones.join().unwrap_or_default();
        (c, s, m)
    });
    let (mut content, cut) = content?;
    change(&mut content);
    let settings = if q.exists("settings.xml") { q.part("settings.xml").unwrap_or_default() } else { vec![] };
    let mut l = Reader::new(&content, &styles, &meta, Some(q));
    l.bytes = Some(b);
    l.absolute_tabs = absolute_tabs(&settings);
    compatibility(&mut l.doc, &settings);
    l.doc.word = word_kept::settings_from_odf(&|n| item(&settings, n));
    l.doc.separators = super::separators::Separators::from_odt(&|n| item(&settings, n));
    l.page_zero = page_zero(&content);
    l.template = template;
    match named_citations(&settings) {
        Some(Ok(s)) => l.doc.citation_style = s,
        Some(Err(f)) => l.doc.foreign_citations = Some(f),
        None => {}
    }
    l.doc.protection = super::protection::from_odt(&|n| item(&settings, n));
    l.read_all(&styles)?;
    if cut {
        l.doc.warn(crate::CUT);
    }
    left(&content, &mut l.doc);
    left(&styles, &mut l.doc);
    if macros {
        l.doc.warn(crate::macros::NOTICE);
    }
    l.controls.warnings(macros).for_each(|w| l.doc.warn(w));
    l.settle_lines();
    Ok(l.doc)
}

/// Says what `e` has that is not read.
fn left(e: &E, doc: &mut Doc) {
    if let Some(w) = crate::left_behind::in_text((&e.n, &|k| e.attr(k))) {
        doc.warn(w);
    }
    e.elems().for_each(|x| left(x, doc));
}

/// LibreOffice measures tabs from the indent unless the document says otherwise
/// (as Word and the ODT files written here do).
fn absolute_tabs(settings: &[u8]) -> bool {
    setting(settings, "TabsRelativeToIndent") == Some(false)
}

/// Our own item of the settings: name and style sheet of the style of the citations.
pub(super) const FOREIGN_CITATIONS: &str = "CitationStyleName";

/// A yes or no item of the settings.
fn setting(settings: &[u8], name: &str) -> Option<bool> {
    item(settings, name)?.trim().parse().ok()
}
/// An item of the settings, as it is written.
fn item(settings: &[u8], name: &str) -> Option<String> {
    let s = String::from_utf8_lossy(settings);
    let i = s.find(&format!("\"{name}\""))?;
    Some(s[i..].split('<').next()?.rsplit('>').next()?.to_string())
}
/// The style the citations were written with, if LibreOffice has nothing to say it: one of ours,
/// or the name and the style sheet of another one of Word.
fn named_citations(settings: &[u8]) -> Option<Result<ooxml::bibliography::Style, (String, String)>> {
    let x = item(settings, FOREIGN_CITATIONS)?;
    let x = ooxml::xml::Node::read(format!("<x>{x}</x>").as_bytes()).ok()?.text;
    let (name, sheet) = x.split_once('|').unwrap_or((&x, ""));
    let short = |s: &str| s.chars().take(200).collect::<String>();
    Some(match ooxml::bibliography::foreign_style(Some(&short(name)), Some(&short(sheet))) {
        Some(f) => Err(f),
        None => Ok(ooxml::bibliography::Style::read(&short(name))?),
    })
}

fn compatibility(d: &mut Doc, settings: &[u8]) {
    d.add_spacing = setting(settings, "AddParaTableSpacing").unwrap_or(true);
    d.no_shrink = setting(settings, "JustifyLinesWithShrinking") != Some(true);
    d.note_gap = Some(6.2);
    d.rules = super::model::RULES.iter().filter_map(|r| Some((r.0, setting(settings, r.0)?))).collect();
    // Of LibreOffice itself, before it had this one: how the rows of a grid grow depends on it.
    if !d.rules.is_empty() && d.rules.iter().all(|r| r.0 != "MsWordCompGridMetrics") {
        d.rules.push(("MsWordCompGridMetrics", !d.add_spacing));
    }
    if !d.rules.is_empty() && item(settings, super::model::NO_PRINTER).is_some_and(|v| v.trim() == "disabled") {
        d.rules.push((super::model::NO_PRINTER, false));
    }
    d.grid_in_tables = setting(settings, super::model::GRID_IN_TABLES).unwrap_or(true);
    d.no_expand_break = setting(settings, "DoNotJustifyLinesWithManualBreak").unwrap_or(false);
    // Not said: as in LibreOffice's own texts, unless it is one from Word.
    d.endnotes_apart = setting(settings, "ContinuousEndnotes").map_or(d.add_spacing, |c| !c);
}

#[derive(Clone, Default)]
struct Ctx {
    style: Option<String>,
    pc: PropC,
}

struct Reader<'a> {
    /// The `draw:stroke-dash` by name, once a picture asks for one.
    dashes: std::cell::OnceCell<HashMap<&'a str, &'a E>>,
    /// Some line is glued to a shape.
    joined: bool,
    /// The boxes whose text goes on in others, once there is a box.
    chains: Option<super::linked::Chains>,
    styles: &'a E,
    /// Old fields still open, and whether each one is of a form.
    open_marks: Vec<bool>,
    absolute_tabs: bool,
    indents: Option<Indents>,
    /// The styles that give a list.
    in_lists: HashSet<String>,
    /// `style:page-number="0"` is page 0: before ODF 1.3 it meant that there was no number.
    page_zero: bool,
    /// A template opens as a new document: LibreOffice gives its fixed dates and times the
    /// current ones.
    template: bool,
    doc: Doc,
    q: Option<ooxml::Package>,
    /// The package, as the reader of shapes wants it; `None` in a flat ODT.
    bytes: Option<&'a [u8]>,
    shapes: Option<shapes::Shapes<'a>>,
    content: &'a E,
    meta: &'a E,
    fonts: HashMap<String, String>,
    common: HashMap<(&'a str, &'a str), &'a E>,
    /// Automatic styles of content.xml and of styles.xml (headers and footers).
    autos_c: HashMap<(&'a str, &'a str), &'a E>,
    autos_s: HashMap<(&'a str, &'a str), &'a E>,
    in_styles: bool,
    /// Of the values that are usually not worth keeping, the ones that say something here.
    telling: Vec<&'static str>,
    /// What each format of letters says and Word cannot, by its element.
    kept: std::cell::RefCell<HashMap<usize, Kept>>,
    /// What only Word says in each properties element.
    words: std::cell::RefCell<HashMap<usize, WordKept>>,
    /// The layouts already copied, by their element.
    layouts: HashMap<usize, Option<std::sync::Arc<super::page_layout::Layout>>>,
    default_style_el: Option<&'a E>,
    master_pages: Vec<&'a E>,
    lists: HashMap<(bool, String), usize>,
    outline: Option<usize>,
    /// Numbering instance by list `xml:id`, and the last one of each list style.
    list_ids: HashMap<String, u32>,
    last: HashMap<usize, u32>,
    next_inst: u32,
    media: HashMap<String, usize>,
    /// The controls of its forms.
    controls: super::controls::Found,
    /// What is kept of the pictures behind (`behind`), by the properties that have them.
    behind: HashMap<*const E, String>,
    /// Pixels that may still be looked at to find the outline of pictures that do not bring theirs.
    outlined: u64,
    /// Pictures that stand for an object: the one they were, if any, and what they are of.
    stand_ins: HashMap<ooxml::stand_in::Key, usize>,
    signatures: ooxml::signature_line::Pictures<usize>,
    /// Those with a picture of their own that says nothing here, by the picture and what they are
    /// of, and what may still be taken by the same picture for others.
    metafiles: HashMap<(usize, u128), usize>,
    copies: usize,
    charts: crate::chart::Budget,
    objects: crate::objects::Objects,
    /// What the frame just read has inside, besides its picture.
    object: Option<crate::objects::Object>,
    comments: HashMap<String, usize>,
    /// The names of the comments that say where they end, and the ones of the comments answered.
    ended: Option<HashSet<&'a str>>,
    answered: Vec<(usize, &'a str)>,
    comment_names: HashMap<&'a str, usize>,
    changes: HashMap<String, &'a E>,
    /// The tracked change of format that is open, and that of the paragraph being read.
    formatted: Option<(String, Box<FormatChange>)>,
    before: Option<(Box<ParagraphChange>, Option<Option<ListRef>>)>,
    /// Tables with text around them found in the paragraph being read.
    floating: Vec<Table>,
    /// The columns of the last section with them are filled one by one.
    one_by_one: bool,
    next_change: usize,
    /// Frames anchored to the page, waiting for a paragraph.
    loose: Vec<Ins>,
    sections: Vec<Section>,
    page: Page,
    /// The columns of the section of the text being read, and how many they are.
    columns: Option<(&'a E, u32)>,
    size_cache: HashMap<String, f32>,
    /// To measure the frames that are as wide as their text, if there are any.
    measures: Option<Box<render::Fonts>>,
    cells: usize,
    /// Tables inside cells: their widths in percent are not of the page.
    in_cell: usize,
    /// Where to look for list and page styles: automatic and common ones of styles.xml.
    roots_s: Vec<&'a E>,
    /// The gradients of the document, once some paragraph asks for one.
    shades: std::cell::OnceCell<HashMap<&'a str, Arc<ooxml::shade::Gradient>>>,
    auto_c: Option<&'a E>,
    /// Open insertions: the file's identifier and our own.
    open: Vec<(String, usize)>,
    /// The style and the list of the paragraph being read.
    here: Option<(Option<&'a str>, Option<ListRef>)>,
    /// How many times each deletion has been read.
    times: HashMap<&'a str, u32>,
    /// How many deletions with tables or lists the one being read is in.
    deep: u8,
    /// Open index marks that span text: identifier, where the text starts and the keys.
    index_marks: Vec<(&'a E, Place, Option<String>, Option<String>)>,
    /// The same for the other indexes.
    toc_marks: Vec<(&'a E, Place)>,
    /// Data styles already read, as Excel's codes. Headers have their own under the same names.
    codes: HashMap<(bool, String), Option<String>>,
    pointed: super::references::Pointed,
    /// The database and the table of the merge fields, once looked for.
    source: Option<Option<String>>,
}

fn family_and_name(e: &E) -> Option<(&str, &str)> {
    // Date and time styles have no family: they go under their own.
    let family = if e.n.starts_with("number:") && e.n.ends_with("-style") { Some("data") } else { e.attr("style:family") };
    Some((family?, e.attr("style:name")?))
}

/// Word's date picture of an ODF date or time style: `December 22, 2026` is `MMMM d, yyyy`.
fn date_picture(e: &E) -> Option<String> {
    let mut o = String::new();
    for x in e.elems() {
        let long = x.attr("number:style") == Some("long");
        match x.n.as_str() {
            "number:day" => o.push_str(if long { "dd" } else { "d" }),
            "number:month" if x.attr("number:textual") == Some("true") => o.push_str(if long { "MMMM" } else { "MMM" }),
            "number:month" => o.push_str(if long { "MM" } else { "M" }),
            "number:year" => o.push_str(if long { "yyyy" } else { "yy" }),
            "number:day-of-week" => o.push_str(if long { "dddd" } else { "ddd" }),
            "number:hours" if e.children("number:am-pm").next().is_some() => o.push_str(if long { "hh" } else { "h" }),
            "number:hours" => o.push_str(if long { "HH" } else { "H" }),
            "number:minutes" => o.push_str(if long { "mm" } else { "m" }),
            "number:seconds" => o.push_str(if long { "ss" } else { "s" }),
            "number:am-pm" => o.push_str("AM/PM"),
            "number:text" => {
                // Empty between two parts, LibreOffice shows them apart.
                let t = Some(x.text()).filter(|t| !t.is_empty()).unwrap_or_else(|| " ".into());
                // Letters would be read as parts of the date.
                if t.chars().any(|c| c.is_alphabetic() || c == '\'') {
                    o.push('\'');
                    o.push_str(&t.replace('\'', ""));
                    o.push('\'');
                } else {
                    o.push_str(&t);
                }
            }
            _ => {}
        }
        if o.len() > 200 {
            return None;
        }
    }
    (!o.is_empty()).then_some(o)
}

fn right_to_left(x: &E) -> bool {
    x.attr("style:writing-mode").is_some_and(|w| w.starts_with("rl"))
}

/// The attributes of a frame, and its title and description as two more.
fn said_of(f: &E) -> E {
    let mut own = E { a: f.a.clone(), ..Default::default() };
    for k in ["svg:title", "svg:desc"] {
        own.a.extend(f.child(k).map(|d| (k.to_string(), d.text())));
    }
    own
}

impl<'a> Reader<'a> {
    fn new(content: &'a E, styles: &'a E, meta: &'a E, q: Option<ooxml::Package>) -> Reader<'a> {
        let mut l = Reader {
            outlined: 100_000_000,
            controls: Default::default(),
            chains: None,
            styles,
            absolute_tabs: false,
            indents: None,
            in_lists: HashSet::new(),
            page_zero: false,
            template: false,
            open_marks: vec![],
            doc: Doc::default(),
            q,
            bytes: None,
            shapes: None,
            joined: false,
            dashes: Default::default(),
            content,
            meta,
            fonts: HashMap::new(),
            common: HashMap::new(),
            autos_c: HashMap::new(),
            autos_s: HashMap::new(),
            in_styles: false,
            telling: vec![],
            kept: Default::default(),
            words: Default::default(),
            layouts: Default::default(),
            default_style_el: None,
            master_pages: vec![],
            lists: HashMap::new(),
            outline: None,
            list_ids: HashMap::new(),
            last: HashMap::new(),
            next_inst: 1,
            media: HashMap::new(),
            behind: HashMap::new(),
            stand_ins: HashMap::new(),
            signatures: Default::default(),
            metafiles: HashMap::new(),
            copies: crate::objects::MAX_COPIES,
            charts: Default::default(),
            objects: Default::default(),
            object: None,
            comments: HashMap::new(),
            ended: None,
            answered: vec![],
            comment_names: HashMap::new(),
            changes: HashMap::new(),
            formatted: None,
            before: None,
            floating: vec![],
            one_by_one: false,
            next_change: 1,
            loose: vec![],
            sections: vec![],
            page: Page::default(),
            columns: None,
            size_cache: HashMap::new(),
            measures: None,
            cells: 0,
            in_cell: 0,
            shades: Default::default(),
            roots_s: [styles.child("office:automatic-styles"), styles.child("office:styles")].into_iter().flatten().collect(),
            auto_c: content.child("office:automatic-styles"),
            open: vec![],
            here: None,
            times: HashMap::new(),
            deep: 0,
            index_marks: vec![],
            toc_marks: vec![],
            codes: HashMap::new(),
            pointed: super::references::Pointed::read(content),
            source: None,
        };
        for root in [styles, content] {
            if let Some(f) = root.child("office:font-face-decls") {
                for x in f.children("style:font-face") {
                    if let (Some(n), Some(family)) = (x.attr("style:name"), x.attr("svg:font-family")) {
                        l.fonts.insert(n.to_string(), family.trim_matches(['\'', '"']).to_string());
                    }
                }
            }
        }
        let (fonts, told) = super::fonts::from_odt([styles, content].into_iter(), l.q.as_mut());
        l.doc.fonts = fonts;
        told.iter().for_each(|s| l.doc.warn(s));
        // In the flat ODT everything is under the same root: the automatic styles apply everywhere.
        let plain = std::ptr::eq(content, styles);
        if styles.child("office:styles").and_then(|s| s.child("text:bibliography-configuration")).and_then(|x| x.attr("text:numbered-entries")) == Some("true") {
            l.doc.citation_style = ooxml::bibliography::Style::Ieee;
        }
        if let Some(s) = styles.child("office:styles") {
            l.doc.theme = s.path(&["loext:theme", "loext:theme-colors"]).map(|c| crate::theme_color::colors(c.elems().filter_map(|x| Some((x.attr("loext:name")?, x.attr("loext:color")?)))));
            let shapes = s.elems().find(|x| x.n == "style:default-style" && x.attr("style:family") == Some("graphic")).and_then(|x| x.child("style:graphic-properties"));
            l.doc.new_shapes = shapes.and_then(|p| {
                let of = |w: &str| p.elems().filter_map(|x| crate::theme_color::of(&x.n, &|k| x.attr(k), x.elems().filter_map(|t| Some((t.attr("loext:type")?, t.attr("loext:value")?))))).find(|m| m.0 == w).map(|m| m.1);
                crate::slides::NewShapes::from_default(&|k| p.attr(&format!("{}:{k}", if k.starts_with("stroke-") { "svg" } else { "draw" })), &of)
            });
            for x in s.elems() {
                match x.n.as_str() {
                    "style:style" => {
                        if let Some(k) = family_and_name(x) {
                            l.common.insert(k, x);
                        }
                    }
                    n if n.starts_with("number:") => {
                        if let Some(k) = family_and_name(x) {
                            l.common.insert(k, x);
                        }
                    }
                    "style:default-style" if x.attr("style:family") == Some("paragraph") => l.default_style_el = Some(x),
                    _ => {}
                }
            }
        }
        if let Some(s) = styles.child("office:automatic-styles") {
            for x in s.elems() {
                if let Some(k) = family_and_name(x) {
                    l.autos_s.insert(k, x);
                }
            }
        }
        if let Some(s) = content.child("office:automatic-styles") {
            for x in s.elems() {
                if let Some(k) = family_and_name(x) {
                    l.autos_c.insert(k, x);
                }
            }
        }
        if plain {
            l.autos_s = l.autos_c.clone();
        }
        let tables = [super::kept::LETTERS, super::kept::PARAGRAPH, super::kept::BREAKS];
        for root in [styles.child("office:styles"), styles.child("office:automatic-styles"), content.child("office:automatic-styles")].into_iter().flatten() {
            for p in root.elems().filter(|e| matches!(e.attr("style:family"), Some("paragraph" | "text"))).flat_map(E::elems) {
                super::kept::telling(&tables, &mut l.telling, p);
            }
        }
        if let Some(m) = styles.child("office:master-styles") {
            l.master_pages = m.children("style:master-page").collect();
        }
        l
    }

    fn read_all(&mut self, styles: &'a E) -> Result<(), String> {
        let body = self.content.path(&["office:body", "office:text"]).ok_or("No es un documento de texto ODF.")?;
        if let Some(t) = body.child("text:tracked-changes") {
            self.doc.recording = t.attr("text:track-changes") != Some("false");
            for r in t.children("text:changed-region") {
                if let Some(id) = r.attr("text:id").or_else(|| r.attr("xml:id")) {
                    self.changes.insert(id.to_string(), r);
                }
            }
        }
        self.controls = super::controls::Found::read(body.child("office:forms"));
        self.pictures_behind(styles);
        self.read_styles(styles);
        let meta = self.meta.child("office:meta").unwrap_or(self.meta);
        super::properties::read_meta(self.content, meta, &mut self.doc);
        // Starting page: the one of the first paragraph, the standard one or the first there is.
        let first_line = self.master_pages.iter().find(|m| m.attr("style:name") == Some("Standard")).or(self.master_pages.first()).and_then(|m| m.attr("style:name")).unwrap_or("Standard").to_string();
        self.doc.mirrored = self.master_page(&first_line).and_then(|m| self.usage(m)) == Some("mirrored");
        self.page = self.page_of(&first_line);
        self.sections.push(Section { page: self.page.clone(), continuous: false, blocks: vec![], line: false });
        for c in body.elems() {
            self.in_body(c);
        }
        if !self.loose.is_empty() {
            let ins = std::mem::take(&mut self.loose);
            self.set(vec![Block::P(Paragraph { ins, ..Default::default() })]);
        }
        for (i, n) in std::mem::take(&mut self.answered) {
            self.doc.comments[i].parent = self.comment_names.get(n).copied().filter(|p| *p != i);
        }
        // What is written under the last columns for LibreOffice is not of the text.
        if let Some(k) = self.doc.styles.iter().position(|s| s.name == super::named_sections::COLUMNS_END) {
            let id = Some(self.doc.styles[k].id.clone());
            let ours = |b: &Block| matches!(b, Block::P(p) if p.style == id);
            let last = self.sections.last().is_some_and(|s| s.continuous && matches!(&s.blocks[..], [Block::P(p)] if p.style == id && p.ins.is_empty()));
            if last && self.sections.len() > 1 {
                self.sections.pop();
            }
            if !self.sections.iter().flat_map(|s| &s.blocks).any(ours) {
                self.doc.styles.remove(k);
            }
        }
        // Word only makes the columns even if another section goes on after them.
        if self.one_by_one && self.sections.len() > 1 && self.sections.last().is_some_and(|s| s.continuous && s.blocks.is_empty()) {
            self.sections.pop();
        }
        self.doc.sections = std::mem::take(&mut self.sections);
        self.doc.sections.iter_mut().for_each(|s| super::model::own_breaks(&mut s.blocks));
        super::index_source::unmarked(&mut self.doc.sections);
        super::index_source::chapters(&mut self.doc);
        super::typography::settle_hyphenation(&mut self.doc);
        if !super::named_sections::any_visible(self.doc.sections.iter().flat_map(|s| &s.blocks)) {
            self.doc.sections.last_mut().unwrap().blocks.push(Block::P(Paragraph::default()));
        }
        Ok(())
    }

    // ---------- Styles ----------

    fn auto(&self, family: &str, n: &str) -> Option<&'a E> {
        let m = if self.in_styles { &self.autos_s } else { &self.autos_c };
        m.get(&(family, n)).copied()
    }
    fn style_el(&self, family: &str, n: &str) -> Option<&'a E> {
        // LibreOffice writes a format only once: that of a date which is also in a header is there,
        // and not in the content.
        let shared = || (family == "data").then(|| self.autos_s.get(&(family, n)).copied()).flatten();
        self.auto(family, n).or_else(|| self.common.get(&(family, n)).copied()).or_else(shared)
    }

    /// The format a data style says, as Excel's code.
    fn number_code(&mut self, n: &str) -> Option<String> {
        let k = (self.in_styles, n.to_string());
        if let Some(c) = self.codes.get(&k) {
            return c.clone();
        }
        let c = self.style_el("data", n).and_then(|e| super::user_fields::number_code(e, &|n| self.style_el("data", n)));
        self.codes.insert(k, c.clone());
        c
    }
    fn read_styles(&mut self, styles: &'a E) {
        if let Some(d) = self.default_style_el {
            if let Some(t) = d.child("style:text-properties") {
                self.doc.default_rp = self.rp_of(t, 12.);
                self.doc.default_rp.color.take_if(|c| c == "auto");
                self.doc.default_rp.kept.without(super::kept::NO_BREAKS);
            }
            if let Some(p) = d.child("style:paragraph-properties") {
                self.doc.default_pp = self.para_props_of(p, None, self.doc.default_rp.size, None);
                self.doc.default_pp.kept.without(super::kept::LADDER);
                self.doc.default_pp.breaks = self.breaks_of(d);
                self.doc.default_tab = p.attr("style:tab-stop-distance").and_then(length);
            }
        }
        // Word does not leave loose lines unless told to, and ODF does. Ours always say it since 0.5.1:
        // one that does not is older, and was made without loose lines.
        let meta = self.meta.child("office:meta").unwrap_or(self.meta);
        let ours = meta.child("meta:generator").is_some_and(|g| g.text().trim().starts_with("RustyOffice"));
        self.doc.default_pp.widow_control.get_or_insert(ours);
        // Without a direction of its own, a paragraph has that of the page.
        let page = self.master_page("Standard").or(self.master_pages.first().copied()).and_then(|m| m.attr("style:page-layout-name")).and_then(|l| self.layout(l));
        if self.doc.default_pp.rtl.is_none() && page.and_then(|l| l.child("style:page-layout-properties")).is_some_and(right_to_left) {
            self.doc.default_pp.rtl = Some(true);
        }
        if let Some(d) = self.default_style_el {
            self.doc.hyphenation = super::typography::odt_hyphenate(d.child("style:text-properties")) == Some(true);
            self.doc.hyphen = super::typography::odt_hyphen_settings(d.child("style:paragraph-properties"), d.child("style:text-properties"));
        }
        if let Some(s) = styles.child("office:styles") {
            self.doc.line_numbering = super::typography::odt_line_numbering(s);
            super::references::odt_note_numbers(s, &mut self.doc);
        }
        if let Some(o) = styles.path(&["office:styles", "text:outline-style"]) {
            let l = self.list_of(o);
            if l.levels.iter().any(|n| n.format != NumFormat::Nothing) {
                self.doc.lists.push(l);
                self.outline = Some(self.doc.lists.len() - 1);
            }
        }
        let mut v: Vec<&'a E> = self.common.values().copied().collect();
        v.light_sort_by_key(|e| e.attr("style:name").unwrap_or(""));
        for e in v {
            let kind = match e.attr("style:family") {
                Some("paragraph") => StyleKind::Paragraph,
                Some("text") => StyleKind::Character,
                _ => continue,
            };
            let id = e.attr("style:name").unwrap_or("").to_string();
            if id.starts_with(super::odt_write::LABEL) || id == super::references::HIDDEN {
                continue;
            }
            let size = self.size_of_run(&id, 0);
            let base = e.attr("style:parent-style-name").map_or(self.doc.default_rp.size.unwrap_or(12.), |p| self.size_of_run(p, 0));
            let mut pc = e.child("style:text-properties").map(|t| self.rp_of(t, base)).unwrap_or_default();
            if pc.size.is_some() {
                pc.size = Some(size);
            }
            let mut pp = e.child("style:paragraph-properties").map(|p| self.para_props_of(p, e.attr("style:parent-style-name"), Some(size), self.shade_of(e))).unwrap_or_default();
            pp.hyphenate = super::typography::odt_hyphenate(e.child("style:text-properties"));
            pp.breaks = self.breaks_of(e);
            if kind == StyleKind::Paragraph {
                pc.kept.without(super::kept::NO_BREAKS);
            }
            let level = e.attr("style:default-outline-level").and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=10).contains(n));
            if let Some(n) = level {
                pp.outline = Some(n.min(9));
            } else if e.attr("style:default-outline-level") == Some("") {
                pp.outline = Some(0);
            }
            let list = match (e.attr("style:list-style-name").filter(|s| !s.is_empty()), level, self.outline) {
                (Some(l), _, _) => {
                    let own = e.attr("style:list-level").and_then(|n| n.parse::<u8>().ok()).or(level);
                    self.list_idx(l).map(|i| (i, own.unwrap_or(1).clamp(1, 9) - 1))
                }
                (None, Some(n), Some(o)) => Some((o, n.min(9) - 1)),
                // Without the list of its parent, if that one has any.
                _ if e.attr("style:list-style-name") == Some("") => Some((NO_LIST, 0)),
                _ => None,
            };
            let name = e.attr("style:display-name").map(String::from).unwrap_or_else(|| decode(&id));
            self.doc.styles.push(Style {
                id,
                name,
                kind,
                parent: e.attr("style:parent-style-name").map(String::from),
                next: e.attr("style:next-style-name").map(String::from),
                pp,
                pc,
                list,
                linked: e.attr("loext:linked-style-name").map(String::from),
                word: word_kept::style_from_odf(e),
            });
        }
        self.in_lists = self.doc.styles_in_lists();
        for s in self.doc.styles.iter_mut().filter(|s| s.list.is_some_and(|l| l.0 == NO_LIST)) {
            if !s.parent.as_ref().is_some_and(|p| self.in_lists.contains(p)) {
                s.list = None;
            }
        }
        // Ours said it by mistake up to 0.9, with the indents to the border.
        let to_the_text = !ours && self.doc.rules.contains(&(super::model::TO_THE_TEXT, true));
        let indents = Indents::new(&self.doc, if to_the_text { To::Same } else { To::Word });
        let mut styles: Vec<PropP> = self.doc.styles.iter().map(|s| indents.style(&self.doc, s)).collect();
        let mut base = self.doc.default_pp.clone();
        indents.base(&self.doc, &mut base);
        self.doc.default_pp = base;
        for (s, mut p) in self.doc.styles.iter_mut().zip(styles.drain(..)) {
            if s.kind == StyleKind::Paragraph {
                if !self.absolute_tabs {
                    move_tabs(&mut p, indents.left_pad(&s.id));
                }
                s.pp = p;
            }
        }
        self.indents = Some(indents);
    }

    /// Effective font size of a common style (for percentages).
    fn size_of_run(&mut self, n: &str, depth: usize) -> f32 {
        if let Some(t) = self.size_cache.get(n) {
            return *t;
        }
        let def = self.doc.default_rp.size.unwrap_or(12.);
        let Some(e) = self.common.get(&("paragraph", n)).or_else(|| self.common.get(&("text", n))).copied() else { return def };
        let base = match e.attr("style:parent-style-name") {
            Some(p) if depth < 32 => self.size_of_run(p, depth + 1),
            _ => def,
        };
        let t = e.child("style:text-properties").and_then(|t| t.attr("fo:font-size")).and_then(|s| size(s, base)).unwrap_or(base);
        self.size_cache.insert(n.to_string(), t);
        t
    }
    /// How wide some paragraphs are if none of their lines is broken, up to the text of a usual page.
    fn width_of_text(&mut self, blocks: &[Block]) -> f32 {
        const MOST: f32 = 450.;
        let mut fonts = self.measures.take().unwrap_or_default();
        let mut most = 0f32;
        for b in blocks {
            let Block::P(p) = b else {
                most = MOST;
                break;
            };
            let (size, usual) = (p.style.as_deref().map(|n| self.size_of_run(n, 0)), self.doc.default_rp.clone());
            let mut line = p.pp.left.unwrap_or(0.) + p.pp.first_line.unwrap_or(0.).max(0.);
            for i in &p.ins {
                match i {
                    Ins::Text { t, pc, .. } | Ins::Field { text: t, pc, .. } => {
                        let of = |k: fn(&PropC) -> Option<bool>| k(pc).or(k(&p.pc)).or(k(&usual)).unwrap_or(false);
                        let name = pc.font.as_deref().or(p.pc.font.as_deref()).or(usual.font.as_deref()).unwrap_or("Liberation Serif");
                        let face = fonts.find(name, of(|c| c.bold), of(|c| c.italic));
                        // More letters than those do not fit in a line anyway.
                        let end = t.char_indices().nth(2000).map_or(t.len(), |c| c.0);
                        line += fonts.width(&face, &t[..end]) * pc.size.or(p.pc.size).or(size).or(usual.size).unwrap_or(12.);
                    }
                    Ins::Tab { .. } => line += 36.,
                    Ins::Break(..) => {
                        most = most.max(line);
                        line = 0.;
                    }
                    Ins::Image(i) => line += i.width,
                    Ins::TextBox(b) => line += b.width,
                    _ => {}
                }
                if line >= MOST {
                    break;
                }
            }
            most = most.max(line);
        }
        self.measures = Some(fonts);
        // A little more, for what is lost in rounding.
        (most + 0.5).min(MOST)
    }
    /// Effective left indent of a common style (tabs count from it).
    fn left_of(&self, n: Option<&str>) -> f32 {
        self.inherited_margin(n, "fo:margin-left").unwrap_or(0.)
    }

    fn font(&self, n: &str) -> String {
        self.fonts.get(n).cloned().unwrap_or_else(|| n.to_string())
    }

    /// How the words of a style break, besides whether they do.
    fn breaks_of(&self, style: &E) -> Kept {
        style.child("style:text-properties").map(|t| Kept::new(super::kept::BREAKS, t, &self.telling, String::new)).unwrap_or_default()
    }
    /// What only Word says in those properties, read once.
    fn word_of(&self, x: &E, read: fn(&E) -> WordKept) -> WordKept {
        if x.attr("ro:word").is_none() {
            return read(x);
        }
        self.words.borrow_mut().entry(x as *const E as usize).or_insert_with(|| read(x)).clone()
    }
    fn rp_of(&self, t: &E, base: f32) -> PropC {
        let mut c = PropC::default();
        let a = |k: &str| t.attr(k);
        c.font = a("style:font-name").map(|f| self.font(f)).or_else(|| a("fo:font-family").map(|f| f.trim_matches(['\'', '"']).to_string()));
        c.font_east_asia = a("style:font-name-asian").map(|f| self.font(f));
        c.font_complex = a("style:font-name-complex").map(|f| self.font(f));
        super::letter_features::from_name(&mut c);
        super::letter_features::from_odf(t, &self.telling, &mut c);
        c.size = a("fo:font-size").and_then(|s| size(s, base));
        c.bold = a("fo:font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
        c.italic = a("fo:font-style").map(|s| s == "italic" || s == "oblique");
        c.underline = super::looks::odf_line(t, "underline");
        c.overline = super::looks::odf_line(t, "overline");
        super::looks::from_odf(t, &mut c);
        if let Some(u) = a("style:text-underline-color").filter(|_| c.underline.is_some_and(|u| u != Sub::No)) {
            c.underline_color = hex(u);
        }
        if let Some(u) = a("style:text-overline-color").filter(|_| c.overline.is_some_and(|u| u != Sub::No)) {
            c.overline_color = hex(u);
        }
        if let Some(s) = a("style:text-line-through-style") {
            c.strike = Some(if s == "none" { 0 } else if a("style:text-line-through-type") == Some("double") { 2 } else { 1 });
        }
        if let Some(p) = a("style:text-position") {
            let mut v = p.split_whitespace();
            let (v, scale) = (v.next().unwrap_or("0"), v.next().and_then(|s| s.trim_end_matches('%').parse::<f32>().ok()).unwrap_or(100.));
            // With its own size it is only higher or lower.
            let raised = v.trim_end_matches('%').parse::<f32>().ok().filter(|x| *x != 0. && x.is_finite() && scale >= 95.);
            let level = v.trim_end_matches('%').parse::<f32>() == Ok(0.);
            c.raise = raised.map(|x| x.clamp(-100., 100.) / 100. * c.size.unwrap_or(base)).or(level.then_some(0.));
            c.vertical = Some(match v {
                "super" => Vert::Super,
                "sub" => Vert::Sub,
                _ if raised.is_some() => Vert::Normal,
                v => match v.trim_end_matches('%').parse::<f32>() {
                    Ok(x) if x > 0. => Vert::Super,
                    Ok(x) if x < 0. => Vert::Sub,
                    _ => Vert::Normal,
                },
            });
        }
        if a("style:use-window-font-color") == Some("true") {
            c.color = Some("auto".into());
        } else {
            c.color = a("fo:color").and_then(hex);
            // One of the theme says so beside it.
            if let Some(x) = t.child("loext:char-complex-color").filter(|_| c.color.is_some()) {
                c.color_theme = crate::theme_color::of(&x.n, &|k| x.attr(k), x.elems().filter_map(|t| Some((t.attr("loext:type")?, t.attr("loext:value")?)))).map(|(_, m)| (m >> 24) as u8);
                let seen = c.color.as_deref().and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok());
                c.color_theme = c.color_theme.filter(|k| seen.is_none_or(|v| crate::theme_color::honest((*k as u32) << 24 | v, self.doc.theme.as_ref()) >> 24 != 0));
            }
        }
        c.highlight = a("fo:background-color").and_then(hex);
        if a("fo:background-color") == Some("transparent") {
            c.highlight = Some("transparent".into());
        }
        c.small_caps = a("fo:font-variant").map(|v| v == "small-caps");
        c.caps = a("fo:text-transform").map(|v| v == "uppercase").or((c.small_caps == Some(true)).then_some(false));
        c.hidden = a("text:display").map(|v| v == "none");
        c.kern = a("style:letter-kerning").map(|v| v == "true");
        c.char_spacing = a("fo:letter-spacing").and_then(|s| if s == "normal" { Some(0.) } else { length(s) });
        c.scale = a("style:text-scale").and_then(|s| s.trim_end_matches('%').parse::<f32>().ok()).filter(|v| *v > 0.).map(|v| (v.round() as u16).clamp(1, 600));
        if a("fo:language") == Some(NOT_CHECKED) {
            c.lang = Some(NOT_CHECKED.into());
        }
        if let Some(l) = a("fo:language").filter(|l| *l != NOT_CHECKED && *l != "none") {
            c.lang = Some(crate::slides::language::whole_tag(l, a("fo:script"), a("fo:country"), a("style:rfc-language-tag")));
        }
        c.shape_outline = a("style:text-outline").map(|v| v == "true");
        c.shadow = a("fo:text-shadow").map(|v| v != "none");
        c.size_complex = a("style:font-size-complex").and_then(|s| size(s, base));
        c.bold_complex = a("style:font-weight-complex").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
        c.italic_complex = a("style:font-style-complex").map(|s| s == "italic" || s == "oblique");
        if let Some(l) = a("style:language-complex").filter(|l| *l != "zxx" && *l != "none") {
            c.lang_complex = Some(match a("style:country-complex").filter(|p| *p != "none") {
                Some(p) => format!("{l}-{p}"),
                None => l.to_string(),
            });
        }
        c.word = self.word_of(t, word_kept::letters_from_odf);
        c.kept = self.kept.borrow_mut().entry(t as *const E as usize).or_insert_with(|| Kept::from_attrs(super::kept::LETTERS, super::looks::of_letters(t).into_iter(), &self.telling, || super::odt_write::letter_attrs(&super::kept::word_letters(&c)))).clone();
        c
    }

    /// The first of a style and its ancestors for which `f` has something.
    fn inherited<T>(&self, parent: Option<&str>, f: impl Fn(&E) -> Option<T>) -> Option<T> {
        let mut at = parent.and_then(|n| self.style_el("paragraph", n));
        for _ in 0..40 {
            let Some(e) = at else { break };
            if let Some(v) = e.child("style:paragraph-properties").and_then(&f) {
                return Some(v);
            }
            at = e.attr("style:parent-style-name").and_then(|n| self.style_el("paragraph", n));
        }
        self.default_style_el.and_then(|d| d.child("style:paragraph-properties")).and_then(f)
    }
    /// The gradient behind the paragraphs of a style, which LibreOffice has beside their other properties.
    fn shade_of(&self, style: &E) -> Option<Arc<ooxml::shade::Gradient>> {
        let p = style.child("loext:graphic-properties").filter(|p| p.attr("draw:fill") == Some("gradient"))?;
        let all = self.shades.get_or_init(|| {
            let each = self.roots_s.iter().flat_map(|r| r.elems()).filter(|e| e.is("draw:gradient"));
            each.take(MAX_SHADES).filter_map(|e| Some((e.attr("draw:name")?, Arc::new(crate::slides::read_odp::in_text::shade(&shapes::copy(e))?)))).collect()
        });
        all.get(p.attr("draw:fill-gradient-name")?).cloned()
    }
    /// The one of the nearest style that says what is behind its paragraphs.
    fn inherited_shade(&self, parent: Option<&str>) -> Option<Arc<ooxml::shade::Gradient>> {
        let mut at = parent.and_then(|n| self.style_el("paragraph", n));
        for _ in 0..40 {
            let e = at?;
            let says = e.child("loext:graphic-properties").is_some_and(|p| p.attr("draw:fill").is_some()) || e.child("style:paragraph-properties").is_some_and(|p| p.attr("fo:background-color").is_some());
            if says {
                return self.shade_of(e);
            }
            at = e.attr("style:parent-style-name").and_then(|n| self.style_el("paragraph", n));
        }
        None
    }
    /// Borders, and the padding of a background without them, wherever each one is said.
    fn paragraph_borders(&self, p: &E, parent: Option<&str>, r: &mut PropP) {
        self.own_borders(p, parent, r);
        r.box_shadow = p.attr("style:shadow").map(|s| s != "none");
        r.between = match (p.attr("ro:border-between"), p.attr("style:join-border")) {
            (Some(b), _) => border(b).map(|b| Some(Border { space: p.attr("ro:padding-between").and_then(length).unwrap_or(0.).clamp(0., 31.), ..b })),
            // Each paragraph has its own box: one line of theirs in Word.
            (None, Some("false")) => r.borders.as_ref().and_then(|b| b[1].clone().flatten().or(b[0].clone().flatten())).map(Some),
            (None, Some(_)) => Some(None),
            _ => None,
        };
    }
    fn own_borders(&self, p: &E, parent: Option<&str>, r: &mut PropP) {
        use super::typography::{odt_padding, unseen};
        let says = |p: &E| ["fo:border", "fo:padding"].iter().any(|k| ["", "-left", "-right", "-top", "-bottom"].iter().any(|s| p.attr(&format!("{k}{s}")).is_some()));
        let is_unseen = |b: &Borders, color: &str| b.iter().flatten().flatten().any(|b| unseen(b, Some(color)));
        if says(p) {
            let color = r.background.clone().or_else(|| self.inherited(parent, |e| e.attr("fo:background-color").map(hex)).flatten());
            let color = color.filter(|c| c != "transparent");
            r.borders = odt_padding(p, color.as_deref(), borders_of(p));
            if let (Some(b), Some(c)) = (&r.borders, color) {
                if is_unseen(b, &c) {
                    if r.background.is_none() {
                        r.gradient = self.inherited_shade(parent);
                    }
                    r.background = Some(c);
                }
            }
        } else if let Some(c) = &r.background {
            // The border that is not seen changes with the background, or goes with it.
            if c == "transparent" {
                let color = self.inherited(parent, |e| e.attr("fo:background-color").map(hex)).flatten();
                let below = color.as_deref().and_then(|c| self.inherited(parent, |e| says(e).then(|| odt_padding(e, Some(c), borders_of(e)))).flatten().filter(|b| is_unseen(b, c)).map(|b| (b, c)));
                r.borders = below.map(|(b, c)| b.map(|b| b.flatten().filter(|b| unseen(b, Some(c))).map(|_| None)));
                return;
            }
            r.borders = self.inherited(parent, |e| says(e).then(|| odt_padding(e, Some(c), borders_of(e)))).flatten().filter(|b| is_unseen(b, c));
        }
    }

    /// A paragraph with a border on some side has its padding on all of them. Word only has it with
    /// its line, so above and below it goes to the space of the paragraph.
    fn bare_padding(&self, p: &E, parent: Option<&str>, r: &mut PropP) {
        let of = |ks: [&str; 2]| ks.iter().find_map(|k| p.attr(k)).map(String::from).or_else(|| self.inherited(parent, |e| ks.iter().find_map(|k| e.attr(k)).map(String::from)));
        let sides = ["top", "bottom", "left", "right"];
        let is_said = |k: &str| p.attr(k).is_some();
        if !["fo:border", "fo:padding", "fo:margin", "fo:margin-top", "fo:margin-bottom"].iter().any(|k| is_said(k)) && !sides.iter().any(|s| is_said(&format!("fo:border-{s}")) || is_said(&format!("fo:padding-{s}"))) {
            return;
        }
        let lines = sides.map(|s| of([&format!("fo:border-{s}"), "fo:border"]).is_some_and(|b| border(&b).is_some()));
        if !lines.contains(&true) {
            return;
        }
        for (i, k) in ["fo:margin-top", "fo:margin-bottom"].iter().enumerate().filter(|(i, _)| !lines[*i]) {
            let gap = of([&format!("fo:padding-{}", sides[i]), "fo:padding"]).and_then(|v| length(&v)).unwrap_or(0.).clamp(0., 200.);
            if gap > 0. {
                let own = self.margin(p, k, parent).or_else(|| self.inherited_margin(parent, k)).unwrap_or(0.);
                *(if i == 0 { &mut r.before } else { &mut r.after }) = Some(own + gap);
            }
        }
    }

    /// `parent` is the style it inherits from; its indent moves the tabs to the page margin.
    fn para_props_of(&self, p: &E, parent: Option<&str>, letters: Option<f32>, shade: Option<Arc<ooxml::shade::Gradient>>) -> PropP {
        let a = |k: &str| p.attr(k);
        let mut r = PropP::default();
        r.align = a("fo:text-align").map(|v| match v {
            "center" => Align::Center,
            "end" | "right" => Align::Right,
            "justify" => match a("fo:text-align-last") {
                Some("justify") => Align::JustAll,
                Some("center") => Align::JustCenter,
                _ => Align::Just,
            },
            _ => Align::Left,
        });
        r.left = self.margin(p, "fo:margin-left", parent);
        r.right = self.margin(p, "fo:margin-right", parent);
        r.background = shade.as_ref().map(|g| format!("{:06X}", g.mean())).or_else(|| a("fo:background-color").and_then(|c| hex(c).or((c == "transparent").then(|| c.into()))));
        r.gradient = shade;
        self.paragraph_borders(p, parent, &mut r);
        r.first_line = self.margin(p, "fo:text-indent", parent);
        r.before = self.margin(p, "fo:margin-top", parent);
        r.after = self.margin(p, "fo:margin-bottom", parent);
        let alone = [r.before, r.after];
        self.bare_padding(p, parent, &mut r);
        r.line_spacing = if let Some(l) = a("fo:line-height").filter(|l| *l != "normal") {
            if let Some(p) = l.strip_suffix('%') {
                p.trim().parse::<f32>().ok().map(|v| LineRule::Prop(v / 100.))
            } else {
                length(l).map(LineRule::Exact)
            }
        } else if a("fo:line-height") == Some("normal") {
            Some(LineRule::Prop(1.))
        } else if let Some(m) = a("style:line-height-at-least").and_then(length) {
            Some(LineRule::AtLeast(m))
        } else {
            // There is nothing here that adds to each line: as much of the letters of the style as it comes to.
            let tall = ooxml::odf_lines::tall(letters.filter(|v| *v > 0.).unwrap_or(12.), None);
            a("style:line-spacing").and_then(length).map(|e| LineRule::Added(e.clamp(0., 1500.), 1. + (e / tall).clamp(0., 12.)))
        };
        if let Some(t) = p.child("style:tab-stops") {
            let base = if self.absolute_tabs { 0. } else { r.left.unwrap_or_else(|| self.left_of(parent)) };
            r.tabs = Some(
                t.children("style:tab-stop")
                    .filter_map(|x| {
                        let pos = x.attr("style:position").and_then(length)? + base;
                        let kind = match x.attr("style:type") {
                            Some("center") => TabKind::Center,
                            Some("right") => TabKind::Right,
                            Some("char") => TabKind::Decimal,
                            _ => TabKind::Left,
                        };
                        let fill = x.attr("style:leader-text").and_then(|s| s.chars().next()).filter(|c| *c != ' ').or(match x.attr("style:leader-style") {
                            Some("dotted") => Some('.'),
                            Some("solid") => Some('_'),
                            Some("dash") => Some('-'),
                            _ => None,
                        });
                        Some(Tab { pos, kind, fill, sign: x.attr("style:char").and_then(|c| c.chars().next()).filter(|c| *c != ',') })
                    })
                    .take(64)
                    .collect(),
            );
        }
        r.keep_next = a("fo:keep-with-next").map(|v| v == "always");
        r.keep_lines = a("fo:keep-together").map(|v| v == "always");
        r.widow_control = a("fo:widows").or(a("fo:orphans")).map(|v| v != "0");
        r.contextual = a("style:contextual-spacing").map(|v| v == "true");
        let share = |k: &str| a(k).and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|v| *v >= 0.).map_or(0, |v| v.round().clamp(1., 1000.) as u16);
        let justified = matches!(r.align, Some(Align::Just | Align::JustThai | Align::JustAll | Align::JustCenter));
        // What is written of a justified paragraph whose spaces may shrink says nothing of its own.
        r.word_spaces = Some(["loext:word-spacing-minimum", "loext:word-spacing", "loext:word-spacing-maximum"].map(share)).filter(|v| *v != [0; 3] && !(justified && !self.doc.no_shrink && *v == [75, 0, 133]));
        r.grid = a("style:snap-to-layout-grid").map(|v| v == "true");
        r.page_break_before = a("fo:break-before").map(|v| v == "page");
        // Said next to a column break, LibreOffice takes neither from a DOCX.
        if a("fo:break-before") == Some("column") && self.inherited(parent, |e| e.attr("fo:break-before").map(|v| v == "page")) != Some(true) {
            r.page_break_before = None;
        }
        r.rtl = a("style:writing-mode").filter(|w| *w != "page").map(|w| w.starts_with("rl"));
        // These two are sides of the page; the others, the beginning and the end of the line.
        if let (Some("left" | "right"), Some(al @ (Align::Left | Align::Right))) = (a("fo:text-align"), r.align) {
            if r.rtl.or_else(|| self.inherited(parent, |e| e.attr("style:writing-mode").filter(|w| *w != "page").map(|w| w.starts_with("rl")))) == Some(true) {
                r.align = Some(if al == Align::Left { Align::Right } else { Align::Left });
            }
        }
        super::typography::odt_paragraph(p, &mut r);
        r.word = self.word_of(p, word_kept::paragraph_from_odf);
        let mut said = self.with_behind(p);
        // Those of its style, with what its padding adds, are now its own.
        for (k, alone, now) in [("fo:margin-top", alone[0], r.before), ("fo:margin-bottom", alone[1], r.after)] {
            if alone.is_none() && now.is_some() {
                said.a.push((k.to_string(), pt(self.inherited_margin(parent, k).unwrap_or(0.))));
            }
        }
        r.kept = Kept::new(super::kept::PARAGRAPH, &said, &self.telling, || super::odt_write::paragraph_attrs(&super::kept::word_paragraph(&r), None, self.doc.no_shrink));
        r
    }
    /// A margin or the indent of a paragraph or a style. In parts of a hundred, it is of that of its style.
    fn margin(&self, p: &E, k: &str, parent: Option<&str>) -> Option<f32> {
        let v = p.attr(k).or(p.attr("fo:margin").filter(|_| k.starts_with("fo:margin")))?;
        match v.trim().strip_suffix('%') {
            Some(part) => {
                let part = part.trim().parse::<f32>().ok().filter(|v| v.is_finite())?;
                Some((self.inherited_margin(parent, k)? * part / 100.).clamp(-1e4, 1e4))
            }
            None => length(v),
        }
    }
    /// That of a style, with those it is based on.
    fn inherited_margin(&self, style: Option<&str>, k: &str) -> Option<f32> {
        let mut at = style.and_then(|n| self.style_el("paragraph", n));
        let mut share = 1.;
        let mut say = |e: &E| -> Option<f32> {
            let p = e.child("style:paragraph-properties")?;
            let v = p.attr(k).or(p.attr("fo:margin").filter(|_| k.starts_with("fo:margin")))?;
            match v.trim().strip_suffix('%') {
                Some(part) => {
                    share *= part.trim().parse::<f32>().ok().filter(|v| v.is_finite())? / 100.;
                    None
                }
                None => length(v).map(|v| (v * share).clamp(-1e4, 1e4)),
            }
        };
        for _ in 0..40 {
            let Some(e) = at else { break };
            if let Some(v) = say(e) {
                return Some(v);
            }
            at = e.attr("style:parent-style-name").and_then(|n| self.style_el("paragraph", n));
        }
        self.default_style_el.and_then(say)
    }

    // ---------- Lists ----------

    fn list_idx(&mut self, name: &str) -> Option<usize> {
        // List styles have no family: they are looked up by name, automatic ones first.
        let query = |r: &'a E| r.children("text:list-style").find(|x| x.attr("style:name") == Some(name));
        let own = if self.in_styles { None } else { self.auto_c.and_then(query) };
        let key = (own.is_some(), name.to_string());
        if let Some(i) = self.lists.get(&key) {
            return Some(*i);
        }
        let e = own.or_else(|| self.roots_s.iter().find_map(|r| query(r)))?;
        let mut l = self.list_of(e);
        l.name = Some(name.to_string());
        self.doc.lists.push(l);
        let i = self.doc.lists.len() - 1;
        self.lists.insert(key, i);
        Some(i)
    }

    fn list_of(&mut self, e: &E) -> List {
        let mut levels: Vec<Level> = (0..10).map(|i| Level { text: format!("%{}.", i + 1), left: 36. * (i + 1) as f32, ..Default::default() }).collect();
        for x in e.elems() {
            let Some(n) = x.attr("text:level").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=10).contains(n)) else { continue };
            let mut v = Level { word: WordKept::from_odf(&word_kept::LEVEL, x), ..Default::default() };
            match x.n.as_str() {
                "text:list-level-style-number" | "text:outline-level-style" => {
                    let fmt = x.attr("style:num-format").unwrap_or("");
                    v.format = NumFormat::from_word(super::looks::word_number(fmt));
                    let show = x.attr("text:display-levels").and_then(|d| d.parse::<usize>().ok()).unwrap_or(1).clamp(1, n);
                    let numbers: Vec<String> = (n + 1 - show..=n).map(|k| format!("%{k}")).collect();
                    v.text = if v.format == NumFormat::Nothing {
                        format!("{}{}", x.attr("style:num-prefix").unwrap_or(""), x.attr("style:num-suffix").unwrap_or(""))
                    } else {
                        format!("{}{}{}", x.attr("style:num-prefix").unwrap_or(""), numbers.join("."), x.attr("style:num-suffix").unwrap_or(""))
                    };
                    let dashed = v.word.get("w:numFmt", "w:val") == Some("numberInDash");
                    let ends = x.attr("style:num-prefix").zip(x.attr("style:num-suffix")).and_then(|(a, b)| a.strip_suffix(super::odt_write::DASHES.0).zip(b.strip_prefix(super::odt_write::DASHES.1)));
                    if let Some((pre, suf)) = ends.filter(|_| dashed) {
                        (v.format, v.text) = (NumFormat::Other("numberInDash"), format!("{pre}{}{suf}", numbers.join(".")));
                    }
                    // What goes between the numbers, if it is not a point.
                    if let Some(t) = x.attr("loext:num-list-format").filter(|t| t.contains('%') && v.format != NumFormat::Nothing).and_then(|t| super::looks::level_text(t, n)) {
                        v.text = t;
                    }
                    v.start = x.attr("text:start-value").and_then(|s| s.parse().ok()).unwrap_or(1);
                }
                "text:list-level-style-bullet" => {
                    v.format = NumFormat::Bullet;
                    v.text = x.attr("text:bullet-char").filter(|c| !c.is_empty()).unwrap_or("•").chars().take(1).collect();
                }
                "text:list-level-style-image" => {
                    v.format = NumFormat::Bullet;
                    v.text = "•".into();
                    let size = x.child("style:list-level-properties").and_then(|p| p.attr("fo:width").and_then(length).zip(p.attr("fo:height").and_then(length)));
                    let size = size.filter(|(w, h)| *w >= 1. && *h >= 1.).map_or((9., 9.), |(w, h)| (w.min(200.), h.min(200.)));
                    v.picture = self.middle(x).map(|m| (m, size));
                }
                _ => continue,
            }
            // The style of the number, and what the level itself says.
            let named = x.attr("text:style-name").and_then(|n| self.style_el("text", n)).and_then(|s| s.child("style:text-properties"));
            if let Some(t) = x.child("style:text-properties").or(named) {
                v.pc = self.rp_of(t, 12.);
            }
            if let Some(p) = x.child("style:list-level-properties") {
                if let Some(la) = p.child("style:list-level-label-alignment") {
                    v.left = la.attr("fo:margin-left").and_then(length).unwrap_or(0.);
                    v.indent = -la.attr("fo:text-indent").and_then(length).unwrap_or(0.);
                    v.tab = la.attr("text:list-tab-stop-position").and_then(length);
                    v.continues = match la.attr("text:label-followed-by") {
                        Some("space") => Continue::Space,
                        Some("nothing") => Continue::Nothing,
                        _ => Continue::Tab,
                    };
                } else {
                    let before = p.attr("text:space-before").and_then(length).unwrap_or(0.);
                    let width = p.attr("text:min-label-width").and_then(length).unwrap_or(0.);
                    v.left = before + width;
                    v.indent = width;
                }
                v.align = match p.attr("fo:text-align") {
                    Some("center") => Align::Center,
                    Some("end" | "right") => Align::Right,
                    _ => Align::Left,
                };
            }
            levels[n - 1] = v;
        }
        List { name: e.attr("style:name").map(String::from), levels }
    }

    // ---------- Pages ----------

    fn master_page(&self, n: &str) -> Option<&'a E> {
        self.master_pages.iter().copied().find(|m| m.attr("style:name") == Some(n))
    }
    fn usage(&self, m: &E) -> Option<&'a str> {
        self.layout(m.attr("style:page-layout-name")?)?.attr("style:page-usage")
    }
    fn page_of(&mut self, n: &str) -> Page {
        let mut p = Page::default();
        let Some(m) = self.master_page(n).or(self.master_pages.first().copied()) else { return p };
        // Only of the odd pages, or of the even ones, and then the same for all of them: it is
        // how a section that starts in one of them is said.
        if let (Some(side @ ("right" | "left")), Some(next)) = (self.usage(m), m.attr("style:next-style-name").filter(|s| Some(*s) != m.attr("style:name")).and_then(|s| self.master_page(s))) {
            let inside = |m: &E| m.elems().map(|x| (x.n.clone(), x.text())).collect::<Vec<_>>();
            if !matches!(self.usage(next), Some("right" | "left")) && inside(m) == inside(next) {
                let mut p = self.page_of(next.attr("style:name").unwrap_or(""));
                p.side = Some(side == "right");
                return p;
            }
        }
        // "First page" that leads to another one: in Word, a different first page.
        let next = m.attr("style:next-style-name").filter(|s| Some(*s) != m.attr("style:name")).and_then(|s| self.master_page(s));
        // Those that follow give the name: they are most of the pages.
        p.style_name = style_name(next.unwrap_or(m));
        let pl = m.attr("style:page-layout-name").and_then(|l| self.layout(l));
        let props = pl.and_then(|l| l.child("style:page-layout-properties"));
        let mut mg = [56.7f32; 4];
        if let Some(x) = props {
            p.width = x.attr("fo:page-width").and_then(length).unwrap_or(p.width);
            p.height = x.attr("fo:page-height").and_then(length).unwrap_or(p.height);
            p.horizontal = x.attr("style:print-orientation") == Some("landscape");
            for (i, k) in ["fo:margin-top", "fo:margin-right", "fo:margin-bottom", "fo:margin-left"].iter().enumerate() {
                mg[i] = x.attr(k).or(x.attr("fo:margin")).and_then(length).unwrap_or(mg[i]).max(0.);
            }
            p.gutter = x.attr("loext:margin-gutter").and_then(length).unwrap_or(0.).clamp(0., mg[3]);
            mg[3] -= p.gutter;
            p.rtl = right_to_left(x);
            if matches!(x.attr("style:layout-grid-mode"), Some("line" | "both")) {
                let v = |k: &str| x.attr(k).and_then(length).unwrap_or(0.);
                p.grid = Some(v("style:layout-grid-base-height") + v("style:layout-grid-ruby-height")).filter(|v| GRID.contains(v)).unwrap_or(0.);
            }
            if let Some(v) = x.attr("ro:column-gap").and_then(length).filter(|v| (0. ..1584.).contains(v)) {
                p.column_gap = v;
            }
            if let Some(c) = x.child("style:columns") {
                p.columns = c.attr("fo:column-count").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 16);
                p.column_gap = c.attr("fo:column-gap").and_then(length).unwrap_or(p.column_gap);
                p.col_widths = super::typography::odt_columns(c, p.width - mg[1] - mg[3] - p.gutter);
                if !p.col_widths.is_empty() {
                    p.columns = p.col_widths.len() as u32;
                }
                p.col_separator = has_separator(c);
            }
            p.page_num_format = x.attr("style:num-format").map(super::looks::word_number).filter(|f| !matches!(*f, "decimal" | "none")).map(String::from);
            // Border and padding are inside the margin: Word counts them in it.
            if let Some(b) = borders_of(x) {
                for (k, i) in [(0, 0), (1, 2), (2, 3), (3, 1)] {
                    let side = ["top", "bottom", "left", "right"][k];
                    // The gap it has, where it had to come closer to the text, or is out of the paper.
                    let gap = x.attr(&format!("ro:gap-{side}")).and_then(length).filter(|g| (0. ..=1584.).contains(g));
                    if let Some(Some(l)) = &b[k] {
                        mg[i] += l.space + l.whole();
                        p.borders[k] = Some(Border { space: gap.unwrap_or(l.space), ..l.clone() });
                    } else if let Some(l) = x.attr(&format!("ro:outside-{side}")).and_then(border) {
                        p.borders[k] = Some(Border { space: gap.unwrap_or(0.), ..l });
                    }
                }
            }
            p.word = word_kept::page_from_odf(x);
            let mut exact = x.attr("ro:exact").unwrap_or("").split(' ').map(|e| e == "1");
            p.exact = [0; 2].map(|_| exact.next().unwrap_or(false));
            p.background = x.attr("fo:background-color").and_then(hex);
            if let Some(s) = x.child("style:footnote-sep") {
                let v = |k: &str| s.attr(k).and_then(length).unwrap_or(0.);
                self.doc.note_line = super::references::odt_note_line(s);
                // As in Word, a paragraph: LibreOffice makes room for it.
                let least = if self.doc.rules.iter().any(|r| r.0 == "ContinuousEndnotes" && r.1) { 13.4 } else { 0. };
                self.doc.note_gap = Some((v("style:distance-before-sep") + v("style:width") + v("style:distance-after-sep")).clamp(least, 200.));
            }
            p.page_num_start = None;
        }
        let area = |l: Option<&E>, k: &str| -> (f32, f32) {
            let h = l.and_then(|l| l.child(k)).and_then(|h| h.child("style:header-footer-properties"));
            let height = h.and_then(|h| h.attr("fo:min-height").or(h.attr("svg:height"))).and_then(length).unwrap_or(0.);
            let sep = h.and_then(|h| h.attr(if k == "style:header-style" { "fo:margin-bottom" } else { "fo:margin-top" })).and_then(length).unwrap_or(0.);
            let dynamic = h.and_then(|h| h.attr("style:dynamic-spacing")) == Some("true");
            (height, if dynamic { 0. } else { sep })
        };
        p.margin = mg;
        self.in_styles = true;
        // Frames of the page waiting for the first paragraph of the text are not of the header.
        let waiting = std::mem::take(&mut self.loose);
        let visible = |e: &&E| e.attr("style:display") != Some("false");
        let header = m.child("style:header").filter(visible);
        let footer = m.child("style:footer").filter(visible);
        let blocks = |l: &mut Self, e: Option<&'a E>| e.map(|e| l.blocks(e));
        let (cn, cp) = (blocks(self, header), blocks(self, m.child("style:header-left").filter(visible)));
        let first_page_header = blocks(self, m.child("style:header-first").or(m.child("loext:header-first")).filter(visible));
        let (pn, pp) = (blocks(self, footer), blocks(self, m.child("style:footer-left").filter(visible)));
        let ppri = blocks(self, m.child("style:footer-first").or(m.child("loext:footer-first")).filter(visible));
        p.header = HeaderSet { normal: cn.clone(), even_pages: cp, first_line: first_page_header };
        p.footer = HeaderSet { normal: pn.clone(), even_pages: pp, first_line: ppri };
        if let Some(s) = next {
            let v = |e: &&E| e.attr("style:display") != Some("false");
            let (sc, sp) = (blocks(self, s.child("style:header").filter(v)), blocks(self, s.child("style:footer").filter(v)));
            p.header = HeaderSet { first_line: Some(cn.unwrap_or_default()), normal: sc, even_pages: blocks(self, s.child("style:header-left").filter(v)) };
            p.footer = HeaderSet { first_line: Some(pn.unwrap_or_default()), normal: sp, even_pages: blocks(self, s.child("style:footer-left").filter(v)) };
        }
        self.in_styles = false;
        self.loose = waiting;
        // The minimum height already counts the gap to the text; a dynamic gap is given up to the header.
        // In ODF the header is inside the margin and pushes the text; in Word it sits in the margin.
        let width = p.width - mg[1] - mg[3] - p.gutter;
        let tall = |l: &Self, b: &Option<Vec<Block>>| b.as_ref().filter(|b| !b.is_empty()).map(|b| super::header_height::of(&l.doc, b, width));
        // From the edge of the paper to the header or footer and to the text, and how tall it is.
        let ends = |l: &Self, pl: Option<&E>, own: f32, kind: &str, h: &Option<Vec<Block>>, even: &Option<Vec<Block>>| -> (f32, f32, Option<f32>) {
            let Some(t) = tall(l, h) else { return (own, own, None) };
            let (height, sep) = area(pl, kind);
            // With no gap to keep, one that grows pushes the text by itself: its margin stays as it was.
            let grown = if sep == 0. && next.is_none() { 0. } else { t.max(tall(l, even).unwrap_or(0.)) + sep };
            (own, own + height.max(grown), Some(t))
        };
        let next_layout = next.and_then(|s| s.attr("style:page-layout-name")).and_then(|l| self.layout(l));
        let next_margin = |k: &str, i: usize| {
            let x = next_layout.and_then(|l| l.child("style:page-layout-properties"));
            let own = x.and_then(|x| x.attr(k).or(x.attr("fo:margin"))).and_then(length);
            let line = x.and_then(borders_of).and_then(|b| b[i / 2].clone().flatten()).map_or(0., |l| l.space + l.whole());
            own.map_or(mg[i], |m| m.max(0.) + line)
        };
        let empty = |b: &Option<Vec<Block>>| b.iter().flatten().all(|b| matches!(b, Block::P(p) if p.ins.is_empty()));
        // Of the header and the footer of this page and of the next one, from where to where they go.
        let mut bands = [[None; 2]; 2];
        let mut same = true;
        let mut padded = 0;
        for (i, kind, k) in [(0, "style:header-style", "fo:margin-top"), (2, "style:footer-style", "fo:margin-bottom")] {
            let band = |e: (f32, f32, Option<f32>), pl: Option<&E>| e.2.map(|_| (e.0, e.1 - area(pl, kind).1));
            let set = if i == 0 { &p.header } else { &p.footer };
            let mut even_gap = 0.;
            let (dist, margin, pads) = if next.is_some() {
                let first = ends(self, pl, mg[i], kind, &set.first_line, &None);
                let rest = ends(self, next_layout, next_margin(k, i), kind, &set.normal, &set.even_pages);
                // Word has one margin and one distance for both: the ones with less get them, and the
                // header of the other one, which pushes the text, is made as tall as it takes.
                let margin = first.1.min(rest.1);
                let dist = [first, rest].iter().map(|e| if e.2.is_some() { e.0 } else { (e.0 / 2.).min(35.4) }).fold(f32::MAX, f32::min);
                let pad = |e: (f32, f32, Option<f32>)| {
                    let Some(t) = e.2 else { return [0.; 2] };
                    [e.0 - dist, if e.1 - margin > 4. { (e.1 - e.0 - t).max(0.) } else { 0. }]
                };
                bands[i / 2] = [band(first, pl), band(rest, next_layout)];
                (dist, margin, [pad(first), pad(rest)])
            } else {
                let mut e = ends(self, pl, mg[i], kind, if set.normal.is_some() { &set.normal } else { &set.first_line }, &None);
                // Nor does the line of one that is not there take any room.
                if (if i == 0 { header } else { footer }).is_some_and(|e| e.attr("ro:none") == Some("true")) && empty(&set.normal) {
                    e.1 = mg[i] + area(pl, kind).0;
                }
                // That of the even pages, if it is taller, only pushes the text of its pages: it takes the gap with it.
                if let Some(t) = tall(self, &set.even_pages).filter(|_| set.normal.is_some()) {
                    even_gap = if e.0 + t > e.1 - area(pl, kind).1 { area(pl, kind).1 } else { 0. };
                }
                bands[i / 2][0] = band(e, pl);
                (e.0, e.1, [[0.; 2]; 2])
            };
            same &= even_gap <= 1.;
            let set = if i == 0 { &mut p.header } else { &mut p.footer };
            for (k, (b, [outer, inner])) in [(&mut set.first_line, pads[0]), (&mut set.normal, pads[1]), (&mut set.even_pages, [0., even_gap])].into_iter().enumerate() {
                for (h, at_start) in [(outer, i == 0), (inner, i == 2)] {
                    if h > 1. {
                        if k < 2 {
                            padded |= super::page_layout::pad(i == 2, k == 0, at_start);
                        }
                        let pp = PropP { line_spacing: Some(LineRule::Exact(h.min(1500.))), before: Some(0.), after: Some(0.), ..Default::default() };
                        let b = b.get_or_insert_default();
                        b.insert(if at_start { 0 } else { b.len() }, Block::P(Paragraph { pp, ..Default::default() }));
                    }
                }
            }
            let any = set.normal.is_some() || set.first_line.as_ref().is_some_and(|b| !b.is_empty());
            p.margin[i] = margin;
            let own = || props.and_then(|q| q.attr(if i == 0 { "ro:header" } else { "ro:footer" })).and_then(length).filter(|v| (0. ..1584.).contains(v));
            *(if i == 0 { &mut p.header_dist } else { &mut p.footer_dist }) = if any { dist } else { own().unwrap_or(super::odt_write::usual_edge(mg[i])) };
            let said = if i == 0 { header } else { footer };
            if next.is_none() && said.is_some_and(|e| e.attr("ro:none") == Some("true")) && empty(&set.normal) {
                set.normal = None;
            }
        }
        if m.attr("ro:even") == Some("true") {
            for c in [&mut p.header, &mut p.footer] {
                c.even_pages.get_or_insert_default();
            }
        }
        if let (Some(_), Some(a), Some(b), true) = (next, pl, next_layout, same) {
            if let Some((f, l)) = super::page_layout::First::read(style_name(m), a, b, padded) {
                (p.first, p.layout) = (Some(std::sync::Arc::new(f)), Some(l));
            }
        }
        // The layout of the ODT has no word for an exact margin.
        p.layout = p.layout.filter(|_| p.exact == [false; 2]).or_else(|| pl.filter(|_| same && next.is_none() && p.exact == [false; 2]).and_then(|l| self.layouts.entry(l as *const E as usize).or_insert_with(|| super::page_layout::Layout::read(l)).clone()));
        self.page_fills(&mut p, [(Some(m), pl), (next, next_layout)], bands);
        p
    }
    fn layout(&self, n: &str) -> Option<&'a E> {
        self.roots_s.iter().flat_map(|r| r.elems()).find(|x| x.is("style:page-layout") && x.attr("style:name") == Some(n))
    }

    // ---------- Body ----------

    fn set(&mut self, b: Vec<Block>) {
        self.sections.last_mut().unwrap().blocks.extend(b);
    }
    /// A section starts: with another page, or with other columns on the same page.
    fn cut(&mut self, page: Page, continuous: bool) {
        let only = self.sections.len() == 1;
        let s = self.sections.last_mut().unwrap();
        // The named sections that have just started do so in the new one.
        let k = s.blocks.iter().rposition(|b| !matches!(b, Block::Open(_))).map_or(0, |k| k + 1);
        let open = s.blocks.split_off(k);
        // Nobody sees the page of what is hidden at the start.
        if only && !continuous && !super::named_sections::any_visible(&s.blocks) {
            s.page = page;
            s.blocks.extend(open);
            return;
        }
        self.new_section(page, continuous);
        self.set(open);
    }
    fn new_section(&mut self, page: Page, continuous: bool) {
        let s = self.sections.last_mut().unwrap();
        if s.blocks.is_empty() {
            let c = s.continuous;
            *s = Section { page, continuous: continuous && c, blocks: vec![], line: false };
            return;
        }
        self.sections.push(Section { page, continuous, blocks: vec![], line: false });
    }

    fn starts_page(&self, c: &E) -> bool {
        c.attr("text:style-name").and_then(|s| self.auto("paragraph", s)).and_then(|e| e.attr("style:master-page-name")).is_some_and(|m| !m.is_empty())
    }
    /// The page a paragraph or table starts, if its style has one.
    fn new_page(&mut self, c: &'a E) {
        let family = if c.n == "table:table" { "table" } else { "paragraph" };
        let est = c.attr(if family == "table" { "table:style-name" } else { "text:style-name" }).and_then(|s| self.auto(family, s));
        if let Some(m) = est.and_then(|e| e.attr("style:master-page-name")).filter(|m| !m.is_empty()) {
            let mut p = self.page_of(m);
            let props = est.and_then(|e| e.child(if family == "table" { "style:table-properties" } else { "style:paragraph-properties" }));
            p.page_num_start = props.and_then(|x| x.attr("style:page-number")).and_then(|n| n.parse().ok()).filter(|n| *n > 0 || self.page_zero);
            self.page = p.clone();
            let p = self.in_columns(p);
            self.cut(p, false);
        }
        self.own_gap(c);
    }
    /// The first block of a section says how far its columns would be, if it is not as in the others, and
    /// which headers it has if it goes on in the page of another one.
    fn own_gap(&mut self, c: &E) {
        // Only there: each one that says its headers has them read again.
        if self.sections.last().is_some_and(|s| s.blocks.iter().any(|b| !matches!(b, Block::Open(_)))) {
            return;
        }
        if let Some(n) = c.attr("ro:heads").filter(|n| self.master_page(n).is_some()) {
            let p = self.page_of(n);
            for x in [Some(&mut self.page), self.sections.last_mut().filter(|s| s.continuous).map(|s| &mut s.page)].into_iter().flatten() {
                (x.header, x.footer) = (p.header.clone(), p.footer.clone());
            }
        }
        if let Some(v) = c.attr("ro:column-gap").and_then(length).filter(|v| (0. ..1584.).contains(v)) {
            if let Some(s) = self.sections.last_mut().filter(|s| s.page.columns <= 1) {
                s.page.column_gap = v;
            }
        }
    }
    /// A page with the columns of the section of the text that is being read.
    fn in_columns(&self, mut p: Page) -> Page {
        if let Some((x, n)) = self.columns {
            p.columns = n;
            p.col_widths = super::typography::odt_columns(x, p.text_width());
            p.column_gap = x.attr("fo:column-gap").and_then(length).unwrap_or(p.column_gap);
            p.col_separator = has_separator(x);
        }
        p
    }
    /// The columns begin or end, on the same page.
    fn cut_columns(&mut self) {
        let mut p = self.in_columns(self.page.clone());
        (p.page_num_start, p.side) = (None, None);
        self.cut(p, true);
    }

    fn in_body(&mut self, c: &'a E) {
        if c.attr("ro:section") == Some("continuous") {
            if let Some(s) = self.sections.last_mut().filter(|_| c.attr("ro:line") == Some("true")) {
                s.line = true;
            }
            self.cut_columns();
        }
        match c.n.as_str() {
            "text:p" | "text:h" | "table:table" => {
                self.new_page(c);
                let mut b = self.block(c);
                let v = &mut self.sections.last_mut().unwrap().blocks;
                // The one before it was only there for its break to leave a page.
                if let (Some(Block::P(was)), Some(Block::P(p))) = (v.last(), b.first_mut()) {
                    let column = matches!(p.ins.first(), Some(Ins::Break(Break::Column, _)));
                    if was.only_page && was.ins.is_empty() && (column || p.pp.page_break_before == Some(true)) {
                        p.pp.page_break_before = was.pp.page_break_before;
                        if !column {
                            p.ins.insert(0, Ins::Break(Break::Page, None));
                        }
                        v.pop();
                    }
                }
                put_after(v, c, b);
            }
            "text:section" => {
                let (props, cols) = self.section_columns(c);
                let outside = self.columns;
                if cols.is_some() {
                    self.columns = cols;
                    self.cut_columns();
                }
                let named = super::named_sections::from_odt(c, props, &mut self.doc);
                let name = named.as_ref().map(|s| s.name.clone());
                self.set(named.into_iter().map(|s| Block::Open(Box::new(s))).collect());
                for x in c.elems() {
                    self.in_body(x);
                }
                // The frames that are left go in it.
                if !self.loose.is_empty() && name.is_some() {
                    let ins = std::mem::take(&mut self.loose);
                    self.set(vec![Block::P(Paragraph { ins, ..Default::default() })]);
                }
                self.set(name.into_iter().map(Block::Close).collect());
                if cols.is_some() {
                    self.one_by_one = props.is_some_and(|p| p.attr("text:dont-balance-text-columns") == Some("true"));
                    self.columns = outside;
                    self.cut_columns();
                }
            }
            "text:list" => {
                let mut v = vec![];
                self.list(c, 0, None, None, true, &mut v);
                self.set(v);
            }
            _ if super::references::odf_index(c).is_some() => {
                // Its first paragraph may be in its title, and in a list.
                let mut first = c.child("text:index-body").and_then(|b| b.elems().next());
                while let Some(x) = first.filter(|x| ["text:index-title", "text:list", "text:list-item", "text:list-header"].iter().any(|n| x.is(n))) {
                    first = x.elems().next();
                }
                if let Some(p) = first {
                    self.new_page(p);
                }
                let (props, cols) = self.section_columns(c);
                let outside = self.columns;
                self.columns = cols.or(outside);
                let mut b = self.block(c);
                if cols.is_some() {
                    if let [Block::Index(x)] = &mut b[..] {
                        self.set(super::index_source::take_title(x));
                    }
                    self.cut_columns();
                }
                self.set(b);
                if cols.is_some() {
                    self.one_by_one = props.is_some_and(|p| p.attr("text:dont-balance-text-columns") == Some("true"));
                    self.columns = outside;
                    self.cut_columns();
                }
            }
            "text:table-of-content" | "text:illustration-index" | "text:table-index" | "text:object-index" | "text:user-index" | "text:bibliography" => {
                self.doc.warn("Los índices se ven como texto: no se actualizan.");
                if let Some(b) = c.child("text:index-body") {
                    for x in b.elems() {
                        if x.is("text:index-title") {
                            x.elems().for_each(|y| self.in_body(y));
                        } else {
                            self.in_body(x);
                        }
                    }
                }
            }
            "text:index-title" => c.elems().for_each(|y| self.in_body(y)),
            "draw:frame" | "draw:control" | "draw:a" => {
                let mut v = vec![];
                self.element(c, &Ctx::default(), &mut v, &mut true);
                self.loose.extend(v);
                let t = std::mem::take(&mut self.floating);
                self.set(t.into_iter().map(Block::T).collect());
            }
            _ => {
                let b = self.block(c);
                self.set(b);
            }
        }
    }

    /// Contents of a container (cell, note, header, box).
    fn blocks(&mut self, e: &'a E) -> Vec<Block> {
        let mut v = vec![];
        for c in e.elems() {
            let b = self.block(c);
            put_after(&mut v, c, b);
        }
        if !self.loose.is_empty() {
            // A frame at the end of a container needs a paragraph. That of a header has nowhere else to go.
            if self.in_styles && !matches!(v.last(), Some(Block::P(_))) {
                v.push(Block::P(Paragraph::default()));
            }
            if let Some(Block::P(p)) = v.last_mut() {
                p.ins.append(&mut self.loose);
            }
        }
        v
    }

    fn block(&mut self, c: &'a E) -> Vec<Block> {
        match c.n.as_str() {
            "text:p" | "text:h" => self.with_tables(c, None),
            "text:list" => {
                let mut v = vec![];
                self.list(c, 0, None, None, false, &mut v);
                v
            }
            "text:numbered-paragraph" => {
                let mut v = vec![];
                let l = c.attr("text:style-name").and_then(|s| self.list_idx(s));
                let level = c.attr("text:level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 10) - 1;
                for x in c.elems().filter(|x| x.is("text:p") || x.is("text:h")) {
                    let en = l.map(|list| ListRef { list, instance: self.instance(list, false), level, restart: None, unnumbered: is_list_header(x) });
                    v.extend(self.with_tables(x, en));
                }
                v
            }
            "table:table" => vec![Block::T(self.table(c))],
            "text:section" => {
                let (props, cols) = self.section_columns(c);
                if cols.is_some() {
                    self.doc.warn("Una sección con columnas se queda en una sola columna.");
                }
                let named = super::named_sections::from_odt(c, props, &mut self.doc);
                let name = named.as_ref().map(|s| s.name.clone());
                let inside = self.blocks(c);
                named.map(|s| Block::Open(Box::new(s))).into_iter().chain(inside).chain(name.map(Block::Close)).collect()
            }
            "text:index-body" | "text:index-title" => self.blocks(c),
            _ if super::references::odf_index(c).is_some() => {
                let mut x = super::references::odf_index(c).unwrap_or_default();
                for y in c.child("text:index-body").into_iter().flat_map(|b| b.elems()) {
                    if y.is("text:index-title") {
                        x.title.extend(self.blocks(y));
                    } else {
                        x.blocks.extend(self.block(y));
                    }
                }
                x.source = super::index_source::Source::read(c, &x);
                x.locked = c.attr("ro:locked") == Some("true");
                if matches!(x.kind, IndexKind::Other(_)) {
                    self.doc.warn("Los índices se ven como texto: no se actualizan.");
                }
                if let Some(m) = super::deletions::of_index(&x) {
                    for b in x.title.iter_mut().chain(&mut x.blocks) {
                        if let Block::P(p) = b {
                            p.mark.get_or_insert_with(|| Box::new(m.clone()));
                        }
                    }
                }
                vec![Block::Index(x)]
            }
            "text:table-of-content" | "text:illustration-index" | "text:table-index" | "text:object-index" | "text:user-index" | "text:bibliography" => {
                self.doc.warn("Los índices se ven como texto: no se actualizan.");
                c.child("text:index-body").map(|b| self.blocks(b)).unwrap_or_default()
            }
            "draw:frame" | "draw:a" => {
                let mut v = vec![];
                let outside = std::mem::take(&mut self.floating);
                self.element(c, &Ctx::default(), &mut v, &mut true);
                self.loose.extend(v);
                std::mem::replace(&mut self.floating, outside).into_iter().map(Block::T).collect()
            }
            "draw:custom-shape" if is_watermark(c) => {
                let r = self.label(c);
                self.loose.push(Ins::Label(Box::new(r)));
                vec![]
            }
            n if is_shape(n) => {
                let f = self.figure(c);
                self.loose.extend(f);
                vec![]
            }
            _ => vec![],
        }
    }

    /// The properties of a section, and its columns if there are several.
    fn section_columns(&self, c: &'a E) -> (Option<&'a E>, Option<(&'a E, u32)>) {
        let props = c
            .attr("text:style-name")
            .and_then(|s| self.auto("section", s).or_else(|| self.common.get(&("section", s)).copied()))
            .and_then(|s| s.child("style:section-properties"));
        let cols = props
            .and_then(|s| s.child("style:columns"))
            .map(|x| (x, x.attr("fo:column-count").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).clamp(1, 16)))
            .filter(|c| c.1 > 1);
        (props, cols)
    }

    fn instance(&mut self, list: usize, continue_list: bool) -> u32 {
        if continue_list {
            if let Some(i) = self.last.get(&list) {
                return *i;
            }
        }
        let i = self.next_inst;
        self.next_inst += 1;
        self.last.insert(list, i);
        i
    }

    /// `flow`: it goes in the body, where an item can start another page. What was before it is set.
    fn list(&mut self, e: &'a E, level: u8, style: Option<String>, inst: Option<(usize, u32)>, flow: bool, v: &mut Vec<Block>) {
        let name = e.attr("text:style-name").map(String::from).or(style);
        let idx = match name.as_deref().and_then(|n| self.list_idx(n)) {
            Some(i) => i,
            None => {
                // List without a style: plain bullets.
                if let Some(i) = self.lists.get(&(false, String::new())) {
                    *i
                } else {
                    let levels = (0..10).map(|i| Level { format: NumFormat::Bullet, text: "•".into(), left: 18. * (i + 1) as f32, indent: 18., ..Default::default() }).collect();
                    self.doc.lists.push(List { name: None, levels });
                    let i = self.doc.lists.len() - 1;
                    self.lists.insert((false, String::new()), i);
                    i
                }
            }
        };
        let inst = match inst.filter(|x| x.0 == idx) {
            Some((_, i)) => i,
            None => {
                let named = |a: &str| e.attr(a).and_then(|id| self.list_ids.get(id));
                let i = if let Some(i) = named("text:continue-list").or_else(|| named("xml:id")) {
                    let i = *i;
                    self.last.insert(idx, i);
                    i
                } else {
                    let continue_list = e.attr("text:continue-numbering") == Some("true");
                    self.instance(idx, continue_list)
                };
                if let Some(id) = e.attr("xml:id") {
                    self.list_ids.insert(id.to_string(), i);
                }
                i
            }
        };
        for it in e.elems() {
            let header = it.is("text:list-header");
            if !header && !it.is("text:list-item") {
                continue;
            }
            let mut start = it.attr("text:start-value").and_then(|s| s.parse::<u32>().ok());
            let mut first = true;
            for x in it.elems() {
                match x.n.as_str() {
                    "text:p" | "text:h" => {
                        let en = ListRef { list: idx, instance: inst, level: level.min(9), restart: start.take(), unnumbered: header || !first || is_list_header(x) };
                        first = false;
                        if flow && self.starts_page(x) {
                            let before = std::mem::take(v);
                            self.set(before);
                            self.new_page(x);
                        } else if flow && v.is_empty() {
                            self.own_gap(x);
                        }
                        let b = self.with_tables(x, Some(en));
                        put_after(v, x, b);
                    }
                    "text:list" => {
                        first = false;
                        self.list(x, level.saturating_add(1), name.clone(), Some((idx, inst)), flow, v)
                    }
                    _ => v.extend(self.block(x)),
                }
            }
        }
    }

    /// Common style, paragraph and character formatting set by style `n` of a paragraph.
    fn para_style(&mut self, n: Option<&str>) -> (Option<String>, PropP, PropC, Option<&'a E>) {
        let Some(n) = n else {
            let e = self.common.contains_key(&("paragraph", "Standard")).then(|| "Standard".to_string());
            return (e, PropP::default(), PropC::default(), None);
        };
        if let Some(a) = self.auto("paragraph", n) {
            let parent = a.attr("style:parent-style-name").map(String::from);
            let size = parent.as_deref().map_or(self.doc.default_rp.size.unwrap_or(12.), |p| self.size_of_run(p, 0));
            let letters = a.child("style:text-properties").and_then(|t| t.attr("fo:font-size")).and_then(|s| self::size(s, size)).unwrap_or(size);
            let mut pp = a.child("style:paragraph-properties").map(|p| self.para_props_of(p, parent.as_deref(), Some(letters), self.shade_of(a))).unwrap_or_default();
            pp.hyphenate = super::typography::odt_hyphenate(a.child("style:text-properties"));
            pp.breaks = self.breaks_of(a);
            let mut pc = a.child("style:text-properties").map(|t| self.rp_of(t, size)).unwrap_or_default();
            pc.kept.without(super::kept::NO_BREAKS);
            return (parent, pp, pc, Some(a));
        }
        (Some(n.to_string()), PropP::default(), PropC::default(), None)
    }

    /// A paragraph after the tables with text around them that hang from it.
    fn with_tables(&mut self, e: &'a E, list: Option<ListRef>) -> Vec<Block> {
        let outside = std::mem::take(&mut self.floating);
        let p = self.paragraph(e, list);
        let mut v: Vec<Block> = std::mem::replace(&mut self.floating, outside).into_iter().map(Block::T).collect();
        v.push(Block::P(p));
        v
    }
    /// The tracked change of format of region `d`, which started at `id`.
    fn format_change(&mut self, id: &str, d: &'a E, ctx: &Ctx, o: &mut Vec<Ins>) {
        let (author, date) = who(d);
        if let Some(n) = d.attr("ro:paragraph-style") {
            let (style, pp, _, _) = self.para_style(Some(n));
            // Without anything said of a list, it was in the one where it is.
            let list = d.attr("ro:list").map(|id| {
                let list = self.list_idx(d.attr("ro:list-style").filter(|_| !id.is_empty())?)?;
                let instance = match self.list_ids.get(id) {
                    Some(i) => *i,
                    None => {
                        let i = self.instance(list, false);
                        self.list_ids.insert(id.to_string(), i);
                        i
                    }
                };
                let level = d.attr("ro:list-level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 10) - 1;
                Some(ListRef { list, instance, level, restart: None, unnumbered: false })
            });
            self.before = Some((Box::new(ParagraphChange { author, date, style, pp, list: None }), list));
            return;
        }
        // One inside another cannot be told apart in Word.
        if self.formatted.is_some() {
            return;
        }
        // LibreOffice only leaves out the style of the letters that had no format of their own.
        let before = match d.attr("loext:style-name") {
            Some(n) => Some(self.ctx_span(ctx, Some(n))).map(|c| (c.style, c.pc)),
            None => Some((None, self.para_style(self.here.as_ref().and_then(|h| h.0)).2)),
        };
        let f = Box::new(FormatChange { author, date, before });
        o.push(Ins::FormatStart(f.clone()));
        self.formatted = Some((id.to_string(), f));
    }

    fn paragraph(&mut self, e: &'a E, list: Option<ListRef>) -> Paragraph {
        let (style, mut pp, pc, auto) = self.para_style(e.attr("text:style-name"));
        let mut list = list;
        // A paragraph with its own list style and no `text:list` around it is numbered too.
        if list.is_none() {
            if let Some(l) = auto.and_then(|a| a.attr("style:list-style-name")).filter(|s| !s.is_empty()) {
                if let Some(i) = self.list_idx(l) {
                    list = Some(ListRef { list: i, instance: self.instance(i, true), level: 0, restart: None, unnumbered: false });
                }
            }
        }
        // Without the list of its style: said with an empty name, or in a heading.
        let off = auto.and_then(|a| a.attr("style:list-style-name")).is_some_and(str::is_empty) || is_list_header(e);
        if list.is_none() && off && style.as_ref().is_some_and(|s| self.in_lists.contains(s)) {
            list = Some(ListRef { list: NO_LIST, instance: 0, level: 0, restart: None, unnumbered: true });
        }
        self.settle(e, style.as_deref(), &mut pp, list.as_ref());
        let ctx = Ctx { style: None, pc: pc.clone() };
        let mut ins = std::mem::take(&mut self.loose);
        let mut spacing = true;
        let was = self.before.take();
        // A change may go over several paragraphs.
        if let Some((id, f)) = &mut self.formatted {
            if self.changes.get(id.as_str()).and_then(|r| r.child("text:format-change")).is_some_and(|d| d.attr("loext:style-name").is_none()) {
                f.before = Some((None, ctx.pc.clone()));
            }
            ins.push(Ins::FormatStart(f.clone()));
        }
        let around = self.here.replace((e.attr("text:style-name"), list.clone()));
        let open: Vec<(usize, Mark)> = self.insertion().zip(self.open.last()).map(|(m, o)| (o.1, *m)).into_iter().collect();
        self.inline(e, &ctx, &mut ins, &mut spacing);
        ins = super::changes::flat(ins, &open);
        super::changes::free_floating(&mut ins, !open.is_empty());
        self.here = around;
        ins.extend(self.formatted.as_ref().map(|_| Ins::FormatEnd));
        let mut before = std::mem::replace(&mut self.before, was).map(|(mut b, was)| {
            b.list = was.unwrap_or_else(|| list.clone().map(|l| ListRef { restart: None, ..l }));
            b
        });
        if let (Some(b), Some(i)) = (&mut before, &self.indents) {
            let pad = i.paragraph(&self.doc, &mut b.pp, b.style.as_deref(), b.list.as_ref());
            if !self.absolute_tabs {
                move_tabs(&mut b.pp, pad);
            }
        }
        // There, a break of column does nothing.
        let one_column = !self.in_styles && self.in_cell == 0 && self.sections.last().is_none_or(|s| s.page.columns <= 1);
        if let Some(s) = auto.and_then(|a| a.child("style:paragraph-properties")).and_then(|p| p.attr("fo:break-after")) {
            match s {
                "page" => ins.push(Ins::Break(Break::Page, None)),
                "column" if !one_column => ins.push(Ins::Break(Break::Column, None)),
                _ => {}
            }
        }
        if e.attr("ro:ends") == Some("page") && !self.in_styles && !matches!(ins.last(), Some(Ins::Break(Break::Page, _))) {
            ins.push(Ins::Break(Break::Page, Some(Box::new((None, pc.clone())))));
        }
        // At the end of a cell nothing after it says the break.
        if e.attr("ro:ends") == Some("cell") && self.in_cell > 0 {
            ins.push(Ins::Break(Break::Page, None));
        }
        if e.attr("ro:starts") == Some("page") && self.in_cell > 0 {
            ins.insert(0, Ins::Break(Break::Page, Some(Box::new((None, pc.clone())))));
        }
        if auto.and_then(|a| a.child("style:paragraph-properties")).and_then(|p| p.attr("fo:break-before")) == Some("column") && !one_column
            || e.attr("ro:starts") == Some("column") && !self.in_styles && self.in_cell == 0 && pp.page_break_before.take_if(|b| *b).is_some()
        {
            ins.insert(0, Ins::Break(Break::Column, Some(Box::new((None, pc.clone())))));
        }
        self.pointed.caption_marks(&mut ins);
        // The number of a list looks as the text, if a single span covers it all, and as the mark.
        let mut pc = pc;
        let numbered = match &list {
            Some(l) => l.list != NO_LIST && !l.unnumbered,
            None => style.as_ref().is_some_and(|s| self.in_lists.contains(s)),
        };
        if numbered {
            let marked = e.attr("loext:marker-style-name").filter(|_| self.doc.rules.iter().any(|r| r.0 == super::marks::RULE && r.1));
            for n in [only_span(e), marked].into_iter().flatten() {
                if let Some(t) = self.auto("text", n).and_then(|s| s.child("style:text-properties")) {
                    let base = pc.size.or(self.doc.default_rp.size).unwrap_or(12.);
                    pc.over(&super::marks::of_number(&self.rp_of(t, base)));
                }
            }
        }
        // An insertion that goes on in the next paragraph has also this end.
        let mark = self.insertion();
        let mut p = Paragraph { style, pp, pc, list, counted: None, ins, before, mark, only_page: e.attr("ro:only-page") == Some("true") };
        super::typography::odt_word_letters(&mut p);
        p
    }

    /// The insertion that is open, if there is one.
    fn insertion(&self) -> Option<Box<Mark>> {
        let (author, date) = who(self.changes.get(&self.open.last()?.0)?.child("text:insertion")?);
        Some(Box::new(Mark { kind: ChangeKind::Insertion, author, date, inserted: None }))
    }

    /// The level and the indents of a paragraph.
    fn settle(&self, e: &E, style: Option<&str>, pp: &mut PropP, list: Option<&ListRef>) {
        if e.is("text:h") {
            let n = e.attr("text:outline-level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 9);
            let from_style = style.and_then(|s| self.doc.style(s)).and_then(|s| s.pp.outline);
            if from_style != Some(n) {
                pp.outline = Some(n);
            }
        } else if e.is("text:p") && style.and_then(|s| self.doc.style(s)).is_some_and(|s| s.pp.outline.is_some_and(|n| n > 0)) {
            // Only a heading has the level of its style.
            pp.outline = Some(0);
        }
        if let Some(i) = &self.indents {
            let pad = i.paragraph(&self.doc, pp, style, list);
            if !self.absolute_tabs {
                move_tabs(pp, pad);
            }
        }
    }
    /// A field that Word does not have.
    fn odf_field(&mut self, x: &'a E, ctx: &Ctx, o: &mut Vec<Ins>) -> bool {
        use super::odf_fields::{OdfField, FORMAT, PICTURE};
        let Some((mut f, text)) = OdfField::read(x) else { return false };
        if let Some(n) = x.attr("style:data-style-name") {
            let dated = matches!(f.element, "text:date" | "text:time" | "text:print-date" | "text:print-time");
            if dated {
                f.attrs.extend(self.style_el("data", n).and_then(date_picture).map(|p| (PICTURE, p)));
            } else {
                f.attrs.extend(self.number_code(n).map(|c| (FORMAT, c)));
            }
        }
        o.push(Ins::Field { field: Field::Odf(Box::new(f)), text, pc: ctx.pc.clone() });
        true
    }
    /// How a paragraph of a deletion was, if it was not as the one it is in now.
    fn look_of(&mut self, e: &'a E) -> Option<Look> {
        let (name, list) = self.here.clone()?;
        let n = e.attr("text:style-name").filter(|n| Some(*n) != name)?;
        let (style, mut pp, ..) = self.para_style(Some(n));
        self.settle(e, style.as_deref(), &mut pp, list.as_ref());
        Some(Look { style, pp, list })
    }

    /// A deletion that goes over lists, tables or sections.
    fn deleted_blocks(&mut self, d: &'a E, end: &Mark, o: &mut Vec<Ins>) {
        let here = self.here.as_ref().and_then(|h| h.1.clone());
        let (last, formatted) = (self.last.clone(), self.formatted.take());
        let mut blocks = self.blocks(d);
        self.formatted = formatted;
        // The numbers go on from those of the text around it.
        let goes_on = |l: &mut ListRef| match &here {
            Some(h) if h.list == l.list => l.instance = h.instance,
            _ => l.instance = last.get(&l.list).copied().unwrap_or(l.instance),
        };
        let (mut started, mut between, mut was) = (false, vec![], None);
        for b in &mut blocks {
            if let Block::P(p) = b {
                p.list.iter_mut().for_each(goes_on);
            }
        }
        self.last = last;
        for b in blocks {
            let Block::P(p) = b else {
                between.push(b);
                continue;
            };
            if started || !between.is_empty() {
                super::deletions::strike(&mut between, end, &mut self.next_change);
                let next = Some(Look::of(&p));
                o.push(Ins::DeletedBreak(Box::new(DeletedBreak { mark: end.clone(), next, was: was.take(), between: std::mem::take(&mut between), bare: !started })));
            } else {
                was = Some(Look::of(&p));
            }
            started = true;
            o.extend(p.ins);
        }
        if !between.is_empty() {
            super::deletions::strike(&mut between, end, &mut self.next_change);
            o.push(Ins::DeletedBreak(Box::new(DeletedBreak { mark: end.clone(), next: None, was, between, bare: !started })));
        }
    }

    fn inline(&mut self, e: &'a E, ctx: &Ctx, o: &mut Vec<Ins>, spacing: &mut bool) {
        for h in &e.h {
            match h {
                H::T(t) => {
                    let mut s = String::with_capacity(t.len());
                    for c in t.chars() {
                        if matches!(c, ' ' | '\t' | '\n' | '\r') {
                            if !*spacing {
                                s.push(' ');
                                *spacing = true;
                            }
                        } else {
                            s.push(c);
                            *spacing = false;
                        }
                    }
                    text(o, s, ctx);
                }
                H::E(x) => {
                    let n = o.len();
                    self.element(x, ctx, o, spacing);
                    // The space after a field is one more, whatever there was before it.
                    if o.len() > n && matches!(o.last(), Some(Ins::Field { .. })) {
                        *spacing = false;
                    }
                }
            }
        }
    }

    fn element(&mut self, x: &'a E, ctx: &Ctx, o: &mut Vec<Ins>, spacing: &mut bool) {
        match x.n.as_str() {
            "text:span" => {
                let c = self.ctx_span(ctx, x.attr("text:style-name"));
                self.inline(x, &c, o, spacing);
            }
            "text:s" => {
                let n = x.attr("text:c").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                text(o, " ".repeat(n), ctx);
                *spacing = false;
            }
            "text:tab" => {
                let mut pc = ctx.pc.clone();
                if let Some(w) = x.attr("ro:word") {
                    pc.word.add(&word_kept::LETTERS, w);
                }
                o.push(Ins::Tab { pc });
                *spacing = false;
            }
            "text:line-break" => {
                let mut pc = ctx.pc.clone();
                if let Some(c) = x.attr("loext:clear").filter(|c| matches!(*c, "all" | "left" | "right")) {
                    pc.word.add(&word_kept::LETTERS, &format!("<{} w:clear=\"{c}\"/>", word_kept::CLEARED));
                }
                o.push(Ins::Break(Break::Line, Some(Box::new((ctx.style.clone(), pc)))));
                *spacing = false;
            }
            "text:soft-page-break" | "office:binary-data" | "text:bookmark-ref-start" => {}
            "text:a" => {
                let mut c = ctx.clone();
                if c.style.is_none() {
                    c.style = x.attr("text:style-name").filter(|s| self.common.contains_key(&("text", *s))).map(String::from);
                }
                o.push(Ins::LinkStart(link_of(x)));
                self.inline(x, &c, o, spacing);
                o.push(Ins::LinkEnd);
            }
            "loext:content-control" => match super::forms::from_control(x) {
                Some(f) => {
                    o.push(Ins::FormStart(Box::new(f)));
                    self.inline(x, ctx, o, spacing);
                    o.push(Ins::FormEnd);
                }
                None => self.inline(x, ctx, o, spacing),
            },
            "text:placeholder" if x.attr("text:placeholder-type").is_none_or(|t| t == "text") => {
                o.push(Ins::FormStart(Box::new(super::forms::placeholder(x))));
                text(o, x.text(), ctx);
                o.push(Ins::FormEnd);
                *spacing = false;
            }
            "field:fieldmark" => {
                if let Some(f) = super::forms::from_mark(x) {
                    o.extend([Ins::FormStart(Box::new(f)), Ins::FormEnd]);
                    *spacing = false;
                }
            }
            "field:fieldmark-start" => {
                let f = super::forms::from_mark(x);
                self.open_marks.push(f.is_some());
                o.extend(f.map(|f| Ins::FormStart(Box::new(f))));
                *spacing = false;
            }
            "field:fieldmark-end" => {
                if self.open_marks.pop() == Some(true) {
                    o.push(Ins::FormEnd);
                }
                *spacing = false;
            }
            "text:bookmark" | "text:reference-mark" => {
                let n = x.attr("text:name").unwrap_or("").to_string();
                self.doc.mark_kind(&n, x.n == "text:reference-mark");
                o.push(Ins::BookmarkStart(n.clone()));
                o.push(Ins::BookmarkEnd(n));
            }
            "text:bookmark-start" | "text:reference-mark-start" => {
                let n = x.attr("text:name").unwrap_or("").to_string();
                self.doc.mark_kind(&n, x.n == "text:reference-mark-start");
                o.push(Ins::BookmarkStart(n));
            }
            "text:bookmark-end" | "text:reference-mark-end" => o.push(Ins::BookmarkEnd(x.attr("text:name").unwrap_or("").to_string())),
            "text:note" => {
                let final_ = x.attr("text:note-class") == Some("endnote");
                let body = x.child("text:note-body").map(|b| self.blocks(b)).unwrap_or_default();
                let bookmark = self.pointed.note_mark(x);
                let mark = x.child("text:note-citation").and_then(|c| c.attr("text:label")).filter(|l| !l.is_empty()).map(Into::into);
                o.extend(bookmark.clone().map(Ins::BookmarkStart));
                o.push(Ins::Note { final_, body, pc: ctx.pc.clone(), mark });
                o.extend(bookmark.map(Ins::BookmarkEnd));
                *spacing = false;
            }
            "draw:frame" | "draw:control" => {
                let table = super::floating_tables::inside(x).map(|t| (t, self.float_of(x, t)));
                if let Some((t, float)) = table.filter(|t| t.0.attr("ro:float").is_some() || t.1.is_some()) {
                    let outside = std::mem::take(&mut self.loose);
                    let mut t = self.table(t);
                    t.float = t.float.or(float);
                    self.loose = outside;
                    self.floating.push(t);
                } else if let Some(mut i) = self.frame(x) {
                    match &mut i {
                        Ins::Image(Image { anchor: None, rise, height, .. }) => *rise = self.rise_of(x, *height, &ctx.pc),
                        Ins::TextBox(b) if b.anchor.is_none() => b.rise = self.rise_of(x, b.height, &ctx.pc),
                        _ => {}
                    }
                    self.keep_frame(x, &mut i);
                    o.extend(self.object.take().map(|b| Ins::Object(Box::new(b))));
                    o.push(i);
                }
            }
            "draw:a" => {
                let to = Some(link_of(x)).filter(|l| !l.to.is_empty());
                let linked = to.is_some();
                o.extend(to.map(Ins::LinkStart));
                for y in x.elems() {
                    self.element(y, ctx, o, spacing);
                }
                o.extend(linked.then_some(Ins::LinkEnd));
            }
            "draw:custom-shape" if is_watermark(x) => o.push(Ins::Label(Box::new(self.label(x)))),
            n if is_shape(n) => {
                let f = self.figure(x);
                o.extend(f);
            }
            "office:annotation" => {
                let author = x.child("dc:creator").map(|t| t.text()).unwrap_or_default();
                let date = x.child("dc:date").map(|t| t.text()).unwrap_or_default();
                let initials = x.child("meta:creator-initials").or(x.child("loext:sender-initials")).map(|t| t.text()).unwrap_or_default();
                let mut b = vec![];
                for y in x.elems().filter(|y| y.is("text:p") || y.is("text:list") || y.is("text:h")) {
                    b.extend(self.block(y));
                }
                self.doc.comments.push(Comment { author, initials, date, blocks: b, parent: None, done: x.attr("loext:resolved") == Some("true") });
                let i = self.doc.comments.len() - 1;
                o.push(Ins::CommentStart(i));
                if let Some(p) = x.attr("loext:parent-name") {
                    self.answered.push((i, p));
                }
                if let Some(n) = x.attr("office:name") {
                    self.comment_names.entry(n).or_insert(i);
                }
                // LibreOffice names also the ones that are at a point and never end.
                let roots = std::iter::once(self.content).chain(self.master_pages.iter().copied());
                match x.attr("office:name").filter(|n| self.ended.get_or_insert_with(|| ends(roots)).contains(n)) {
                    Some(n) => {
                        self.comments.insert(n.to_string(), i);
                    }
                    None => o.push(Ins::CommentEnd(i)),
                }
            }
            "office:annotation-end" => {
                if let Some(i) = x.attr("office:name").and_then(|n| self.comments.remove(n)) {
                    o.push(Ins::CommentEnd(i));
                }
            }
            "text:change-start" | "text:change" => {
                let Some(r) = x.attr("text:change-id").and_then(|i| self.changes.get(i).copied()) else { return };
                if let Some(d) = r.child("text:format-change") {
                    if x.is("text:change-start") {
                        self.format_change(x.attr("text:change-id").unwrap_or(""), d, ctx, o);
                    }
                    return;
                }
                // LibreOffice puts both in what was inserted and deleted later.
                let (kind, d) = if let Some(d) = r.child("text:deletion") {
                    (ChangeKind::Deleted, d)
                } else if let Some(d) = r.child("text:insertion") {
                    (ChangeKind::Insertion, d)
                } else {
                    return;
                };
                let (author, date) = who(d);
                let id = self.next_change;
                self.next_change += 1;
                if x.is("text:change") {
                    if kind != ChangeKind::Deleted {
                        return;
                    }
                    // Each one is in one place, or in the header of a few pages: a small file
                    // could ask for a long text many times.
                    let times = self.times.entry(x.attr("text:change-id").unwrap_or("")).or_default();
                    *times += 1;
                    if *times > 16 {
                        return;
                    }
                    let was = r.child("text:insertion").map(who).or_else(|| self.insertion().map(|m| (m.author, m.date)));
                    let end = Mark { kind, author, date, inserted: was.map(Box::new) };
                    o.push(end.start(id));
                    if d.elems().all(|p| p.is("text:p") || p.is("text:h") || p.is("office:change-info")) {
                        let mut first = true;
                        // How the first one was is of no use if its text goes on from another.
                        let mut was = None;
                        let alone = !super::deletions::stays(o) && !o.iter().any(|i| matches!(i, Ins::DeletedBreak(_)));
                        for p in d.elems().filter(|p| !p.is("office:change-info")) {
                            if !first {
                                let next = self.look_of(p);
                                o.push(Ins::DeletedBreak(Box::new(DeletedBreak { mark: end.clone(), next, was: was.take(), between: vec![], bare: false })));
                            } else if alone {
                                was = self.look_of(p);
                            }
                            first = false;
                            let mut e2 = true;
                            self.inline(p, ctx, o, &mut e2);
                        }
                    } else if self.deep < 8 {
                        self.deep += 1;
                        self.deleted_blocks(d, &end, o);
                        self.deep -= 1;
                    } else {
                        self.doc.warn(super::UNREAD);
                    }
                    o.push(Ins::ChangeEnd(id));
                } else if kind == ChangeKind::Insertion && self.open.len() < 256 {
                    self.open.push((x.attr("text:change-id").unwrap_or("").to_string(), id));
                    o.push(Ins::ChangeStart { id, kind, author, date, inserted: None });
                }
            }
            "text:change-end" => {
                let k = x.attr("text:change-id").unwrap_or("");
                if let Some(p) = self.open.iter().position(|a| a.0 == k) {
                    let (_, id) = self.open.remove(p);
                    o.push(Ins::ChangeEnd(id));
                } else if self.formatted.as_ref().is_some_and(|f| f.0 == k) {
                    self.formatted = None;
                    o.push(Ins::FormatEnd);
                }
            }
            // One that is a field of Word when it shows something else.
            _ if !(self.template && matches!(x.n.as_str(), "text:date" | "text:time") && x.attr("text:date-adjust").or(x.attr("text:time-adjust")).is_none()) && self.odf_field(x, ctx, o) => {}
            "text:page-number" => field(o, x.attr("style:num-format").filter(|f| !f.is_empty()).map_or(Field::Page, |f| Field::PageAs(super::looks::word_number(f))), x, ctx),
            "text:page-count" => field(o, x.attr("style:num-format").filter(|f| !matches!(*f, "" | "1")).map_or(Field::Pages, |f| Field::PagesAs(super::looks::word_number(f))), x, ctx),
            "text:date" | "text:time" => {
                let picture = x.attr("style:data-style-name").and_then(|n| self.style_el("data", n)).and_then(date_picture);
                field(o, if x.is("text:date") { Field::Date(picture) } else { Field::Hour(picture) }, x, ctx)
            }
            "text:creation-date" | "text:modification-date" | "text:creation-time" | "text:modification-time" => {
                let picture = x.attr("style:data-style-name").and_then(|n| self.style_el("data", n)).and_then(date_picture).or_else(|| x.n.ends_with("time").then(|| "HH:mm:ss".into()));
                field(o, Field::Made(x.n.starts_with("text:modification"), picture), x, ctx)
            }
            n if super::properties::odf_field(n).is_some() => field(o, Field::Info(super::properties::odf_field(n).unwrap_or("COMMENTS")), x, ctx),
            // As the ones that are kept (`odf_fields`): without the details of its user LibreOffice
            // shows nothing.
            n if n.starts_with("text:sender-") && x.attr("text:fixed") != Some("true") => {}
            "text:chapter" if x.attr("text:display") == Some("name") => {
                let level = x.attr("text:outline-level").and_then(|n| n.parse().ok()).filter(|n| (1..=9).contains(n)).unwrap_or(1);
                field(o, Field::Chapter(level), x, ctx)
            }
            "text:title" => field(o, Field::Title, x, ctx),
            "text:subject" => field(o, Field::Subject, x, ctx),
            "text:initial-creator" | "text:author-name" => field(o, Field::Author, x, ctx),
            "text:file-name" => field(o, Field::File, x, ctx),
            "text:word-count" => field(o, Field::Words, x, ctx),
            "text:database-display" => match x.attr("text:column-name").filter(|n| !n.is_empty()) {
                Some(n) => {
                    let n = n.to_string();
                    if let (None, Some(u)) = (&self.doc.merge_source, x.child("form:connection-resource").and_then(|c| c.attr("xlink:href"))) {
                        let csv = [".csv", ".tsv", ".txt"].iter().any(|e| u.to_ascii_lowercase().ends_with(e));
                        let sheet = if csv { "" } else { x.attr("text:table-name").unwrap_or("") };
                        self.doc.merge_source = Some(MergeSource { url: u.to_string(), sheet: sheet.to_string() });
                    }
                    if self.doc.merge_database.is_none() {
                        let get = |k: &str| x.attr(k).unwrap_or_default().to_string();
                        self.doc.merge_database = Some([get("text:database-name"), get("text:table-name"), x.attr("text:table-type").unwrap_or("table").to_string()]).filter(|b| !b[0].is_empty());
                    }
                    // Its value, if it has one. The name is shown as in Word, and not as LibreOffice does (<Name>).
                    let text = Some(x.text()).filter(|t| !t.trim().is_empty() && *t != format!("<{n}>")).unwrap_or_else(|| format!("«{n}»"));
                    o.push(Ins::Field { field: Field::Merge(n), text, pc: ctx.pc.clone() });
                }
                None => self.inline(x, ctx, o, spacing),
            },
            "text:database-next" => o.push(Ins::Field { field: Field::Next, text: "«NEXT»".into(), pc: ctx.pc.clone() }),
            "text:sequence" => match x.attr("text:name").and_then(super::docx_read::sequence_name) {
                Some(n) => {
                    o.extend(self.pointed.sequence_mark(x));
                    let format = x.attr("style:num-format").filter(|f| !f.is_empty()).map_or("decimal", super::looks::word_number);
                    let text = x.text();
                    let chapter = self.pointed.chapter_of(&n).and_then(|(l, c)| Some((l, c, text.rsplit_once(c)?)));
                    let pc = || ctx.pc.clone();
                    if let Some((level, c, (above, _))) = chapter {
                        o.push(Ins::Field { field: Field::ChapterNumber(level), text: above.into(), pc: pc() });
                        o.push(Ins::Text { t: c.to_string().into(), style: None, pc: pc() });
                    }
                    let own = chapter.map_or(text.as_str(), |c| c.2 .1).to_string();
                    o.push(Ins::Field { field: Field::Sequence(Sequence { name: n, format, restart: chapter.map(|c| c.0), step: Sequence::step_of(x.attr("text:formula")) }), text: own, pc: pc() });
                }
                None => self.inline(x, ctx, o, spacing),
            },
            "text:bookmark-ref" | "text:reference-ref" | "text:note-ref" | "text:sequence-ref" => match super::references::odf_field(x) {
                Some(f) => field(o, f, x, ctx),
                None => self.inline(x, ctx, o, spacing),
            },
            "text:bibliography-mark" => {
                let t = x.text();
                match super::references::odf_citation(x, &mut self.doc) {
                    None => self.inline(x, ctx, o, spacing),
                    // A mark without text goes with the one before it.
                    Some(c) => match o.last_mut() {
                        Some(Ins::Field { field: Field::Citation(b), .. }) if t.is_empty() => b.items.extend(c.items),
                        _ => o.push(Ins::Field { field: Field::Citation(c), text: t, pc: ctx.pc.clone() }),
                    },
                }
            }
            "text:user-field-get" | "text:user-field-input" | "text:user-defined" | "text:conditional-text" => {
                let table = if x.is("text:conditional-text") { self.source_table() } else { None };
                match super::user_fields::odf_field(x, &self.doc, table.as_deref()) {
                    Some(mut f) => {
                        if let (Field::Property(_, c) | Field::Variable(_, c), Some(n)) = (&mut f, x.attr("style:data-style-name")) {
                            *c = self.number_code(n);
                        }
                        super::user_fields::first_shown(&mut self.doc, &f, &x.text());
                        field(o, f, x, ctx)
                    }
                    None => self.inline(x, ctx, o, spacing),
                }
            }
            "text:ruby" => {
                if let Some(b) = x.child("text:ruby-base") {
                    let mut v = vec![];
                    self.inline(b, ctx, &mut v, spacing);
                    let look = x.attr("text:style-name").and_then(|n| self.style_el("ruby", n)).and_then(|s| s.child("style:ruby-properties"));
                    if look.and_then(|l| l.attr("style:ruby-position")) == Some("below") {
                        self.doc.warn("Las guías fonéticas que van debajo del texto se ponen encima.");
                    }
                    let align = super::ruby::RubyAlign::from_odf(look.and_then(|l| l.attr("style:ruby-align")));
                    let mut over = vec![];
                    if let Some(t) = x.child("text:ruby-text") {
                        // Its size is not that of the text.
                        let mut c = ctx.clone();
                        c.pc.size = None;
                        let c = self.ctx_span(&c, t.attr("text:style-name"));
                        self.inline(t, &c, &mut over, &mut false);
                    }
                    o.extend(super::ruby::under(super::ruby::guide(&over, None, align), v));
                }
            }
            "text:alphabetical-index-mark" => {
                if let Some(f) = index_entry(x.attr("text:key1"), x.attr("text:key2"), x.attr("text:string-value").unwrap_or(""), x) {
                    o.push(Ins::Field { field: f, text: String::new(), pc: ctx.pc.clone() });
                }
            }
            "text:alphabetical-index-mark-start" if self.index_marks.len() < 100 => {
                let key = |k: &str| x.attr(k).map(String::from);
                self.index_marks.push((x, place(o), key("text:key1"), key("text:key2")));
            }
            "text:alphabetical-index-mark-end" => {
                let id = x.attr("text:id").unwrap_or("");
                if let Some(k) = self.index_marks.iter().rposition(|m| m.0.attr("text:id").unwrap_or("") == id) {
                    let (start, from, k1, k2) = self.index_marks.remove(k);
                    // Text joins the run before it, so the mark keeps how much text there was.
                    let t = text_since(o, from);
                    if let Some(f) = index_entry(k1.as_deref(), k2.as_deref(), &t, start) {
                        o.push(Ins::Field { field: f, text: String::new(), pc: ctx.pc.clone() });
                    }
                }
            }
            "text:hidden-text" | "text:hidden-paragraph" => {}
            "text:toc-mark" | "text:user-index-mark" => o.extend(toc_entry(x, x.attr("text:string-value").unwrap_or("")).map(|field| Ins::Field { field, text: String::new(), pc: ctx.pc.clone() })),
            "text:toc-mark-start" | "text:user-index-mark-start" if self.toc_marks.len() < 100 => self.toc_marks.push((x, place(o))),
            "text:toc-mark-end" | "text:user-index-mark-end" => {
                let is = |m: &(&E, Place)| m.0.n.strip_suffix("-start") == x.n.strip_suffix("-end") && m.0.attr("text:id") == x.attr("text:id");
                if let Some(k) = self.toc_marks.iter().rposition(is) {
                    let (start, from) = self.toc_marks.remove(k);
                    let t = text_since(o, from);
                    o.extend(toc_entry(start, &t).map(|field| Ins::Field { field, text: String::new(), pc: ctx.pc.clone() }));
                }
            }
            "draw:object" | "draw:object-ole" => {}
            "text:sequence-decls" | "text:variable-decls" | "text:user-field-decls" | "office:forms" | "text:tracked-changes" => {}
            _ => self.inline(x, ctx, o, spacing),
        }
    }

    /// How the names of the columns of the data start in the conditions: `Datos.Hoja1`.
    fn source_table(&mut self) -> Option<String> {
        if self.source.is_none() {
            let x = self.content.find("text:database-display");
            self.source = Some(x.and_then(|x| Some(format!("{}.{}", x.attr("text:database-name")?, x.attr("text:table-name")?))));
        }
        self.source.clone().flatten()
    }
    fn ctx_span(&mut self, ctx: &Ctx, n: Option<&str>) -> Ctx {
        let mut c = ctx.clone();
        let Some(n) = n else { return c };
        if let Some(a) = self.auto("text", n) {
            if let Some(p) = a.attr("style:parent-style-name") {
                c.style = Some(p.to_string());
            }
            let base = c.pc.size.unwrap_or(self.doc.default_rp.size.unwrap_or(12.));
            if let Some(t) = a.child("style:text-properties") {
                let p = self.rp_of(t, base);
                c.pc.over(&p);
            }
        } else if self.common.contains_key(&("text", n)) {
            c.style = Some(n.to_string());
        }
        c
    }

    // ---------- Frames ----------

    /// What the styles of a frame say, those known.
    fn frame_says(&self, f: &'a E) -> E {
        let mut all = E::default();
        for s in self.graphic(f) {
            for (n, v) in s.child("style:graphic-properties").iter().flat_map(|p| &p.a).filter(|(n, _)| super::kept::knows(super::kept::GRAPHIC, n)) {
                if !all.a.iter().any(|a| a.0 == *n) {
                    all.a.push((n.clone(), v.clone()));
                }
            }
        }
        let columns = f.child("draw:text-box").and_then(|_| self.graphic(f).iter().find_map(|s| s.child("style:graphic-properties")?.child("style:columns")));
        all.a.extend(columns.and_then(super::kept::columns_told).map(|c| (super::kept::COLUMNS.to_string(), c)));
        all
    }
    /// What `f` says and a DOCX does not, that is `i` for the rest.
    fn keep_frame(&self, f: &'a E, i: &mut Ins) {
        use super::kept::{FrameKept, FRAME, GRAPHIC};
        use super::odt_write::{box_look, figure_look, image_look, placed};
        let (look, anchor, rise, (width, height), description) = match i {
            Ins::Image(m) if m.signature.is_none() => (image_look(m), &m.anchor, m.rise, (m.width, m.height), m.description.clone()),
            Ins::TextBox(b) => (box_look(b), &b.anchor, b.rise, (b.width, b.height), String::new()),
            Ins::Figure(g) => {
                let Some(look) = figure_look(g, &self.doc.media) else { return };
                (look, &g.anchor, 0., g.size(), g.shape.description.clone().unwrap_or_default())
            }
            _ => return,
        };
        let mut all = self.frame_says(f);
        // The other fills are apart: only their colour is known.
        if all.attr("draw:fill").is_some_and(|f| !matches!(f, "solid" | "none")) {
            all.a.retain(|a| !matches!(a.0.as_str(), "draw:fill" | "draw:fill-color" | "draw:opacity" | "fo:background-color"));
        } else if f.child("draw:text-box").is_some() && all.attr("draw:fill") != Some("solid") && all.attr("fo:background-color").is_none_or(|c| c == "transparent") {
            // What is behind a text that is drawn, and not a frame, is seen through it; not through a
            // frame, unless it says so.
            if !self.graphic(f).iter().any(|s| s.attr("style:name").is_some_and(|n| self.common.contains_key(&("graphic", n)))) {
                all.a.retain(|a| a.0 != "style:background-transparency");
                all.a.push(("style:background-transparency".into(), "100%".into()));
            } else if all.attr("style:background-transparency").is_none() {
                all.a.push(("style:background-transparency".into(), "0%".into()));
            }
        }
        let own = said_of(f);
        let (_, attrs) = placed(anchor.as_ref(), rise, height);
        let mut seen = format!("{attrs} svg:width=\"{}\" svg:height=\"{}\"", pt(width), pt(height));
        if !description.is_empty() {
            seen.push_str(&format!(" svg:desc=\"{}\"", super::dom::xml_escape(&description)));
        }
        let mut frame = Kept::of(FRAME, &own, &seen);
        if f.child("draw:text-box").is_some_and(|t| t.attr("fo:min-height").is_some()) && own.attr("style:rel-width").is_none() {
            frame.without(1);
        }
        let word = word_kept::frame_from_odf(&own, &all);
        let mut look = Kept::of(GRAPHIC, &all, &look);
        for n in [("allowOverlap", 12), ("decorative", 13)].iter().filter(|n| word.get(word_kept::FRAMED, n.0).is_some()) {
            look.without(n.1);
        }
        let control = if let Ins::Image(m) = i { m.kept.control.take() } else { None };
        if control.is_some() {
            // The line and the colour are of the control, and go with it.
            look.without(super::kept::LINE);
            look.without(super::kept::PAPER);
        }
        let kept = FrameKept { look, frame, word, control };
        match i {
            Ins::Image(m) => m.kept = kept,
            Ins::TextBox(b) => b.kept = kept,
            Ins::Figure(g) => g.kept = kept,
            _ => {}
        }
    }
    /// The place of a table that says nothing of it, from that of its frame. One with a border or a
    /// background is a box with a table.
    fn float_of(&self, f: &'a E, t: &E) -> Option<super::floating_tables::Float> {
        let bare = |k: &str| matches!(self.graphic(f).iter().find_map(|s| s.child("style:graphic-properties")?.attr(k)), None | Some("none" | "transparent" | "0cm" | "0pt" | "0in"));
        if t.attr("ro:float").is_some() || !["fo:border", "fo:background-color", "fo:padding"].iter().all(|k| bare(k)) {
            return None;
        }
        let size = ["svg:width", "svg:height"].map(|k| f.attr(k).and_then(length).unwrap_or(0.));
        let size = (size[0], size[1]);
        let never_over = self.graphic(f).iter().find_map(|s| s.child("style:graphic-properties")?.attr("loext:allow-overlap")) == Some("false");
        let mut r = super::floating_tables::Float::from_anchor(&self.anchor_of(f)?.on_paper(&self.page, size))?;
        r.never_over = never_over;
        Some(r)
    }
    fn anchor_of(&self, f: &'a E) -> Option<Anchor> {
        let anchor_type = f.attr("text:anchor-type").unwrap_or("paragraph");
        // The style only says what is different from its parent (`Graphics`, `OLE`…).
        let mut chain = vec![];
        let mut g = f.attr("draw:style-name").and_then(|s| self.style_el("graphic", s));
        while let Some(s) = g.filter(|_| chain.len() < 10) {
            chain.extend(s.child("style:graphic-properties"));
            g = s.attr("style:parent-style-name").and_then(|p| self.common.get(&("graphic", p)).copied()).filter(|p| !std::ptr::eq(*p, s));
        }
        let ga = |k: &str| chain.iter().find_map(|p| p.attr(k));
        if anchor_type == "as-char" {
            return None;
        }
        {
            let page = anchor_type == "page";
            let turns = matches!(ga("style:horizontal-pos"), Some("inside" | "outside" | "from-inside"));
            let rel_h = match ga("style:horizontal-rel") {
                Some("page") => RelH::Page,
                Some("page-start-margin") if turns => RelH::Inside,
                Some("page-end-margin") if turns => RelH::Outside,
                Some("page-start-margin") => RelH::StartMargin,
                Some("page-end-margin") => RelH::EndMargin,
                Some("page-content") => RelH::Margin,
                Some("char") => RelH::Character,
                // For LibreOffice the "paragraph" of a frame of the page is the page.
                Some("paragraph" | "paragraph-content") if page => RelH::Page,
                Some(_) => RelH::Column,
                None if page => RelH::Page,
                None => RelH::Column,
            };
            let rel_v = match chain.iter().find_map(|p| p.attr("style:vertical-rel").or(p.attr("loext:vertical-rel"))) {
                Some("page") => RelV::Page,
                Some("page-content") => RelV::Margin,
                Some("page-content-top") => RelV::TopMargin,
                Some("page-content-bottom") => RelV::BottomMargin,
                Some("line" | "char" | "baseline" | "text") => RelV::Line,
                Some(_) => RelV::Paragraph,
                None if page => RelV::Page,
                None => RelV::Paragraph,
            };
            let h_align = match ga("style:horizontal-pos") {
                Some("left" | "inside") => Some(HAlign::Left),
                Some("center") => Some(HAlign::Center),
                Some("right" | "outside") => Some(HAlign::Right),
                _ => None,
            };
            let v_align = match ga("style:vertical-pos") {
                Some("top") => Some(VAlign::Top),
                Some("middle") => Some(VAlign::Center),
                Some("bottom" | "below") => Some(VAlign::Bottom),
                _ => None,
            };
            let fitting = match ga("style:wrap") {
                Some("run-through") if ga("style:run-through") == Some("background") => Wrap::Behind,
                Some("run-through") => Wrap::InFront,
                Some("none") | None => Wrap::TopAndBottom,
                Some(_) => Wrap::Square,
            };
            let side = match ga("style:wrap") {
                Some("left") => WrapSide::Left,
                Some("right") => WrapSide::Right,
                Some("dynamic" | "biggest") => WrapSide::Largest,
                _ => WrapSide::Both,
            };
            let contour = (fitting == Wrap::Square && ga("style:wrap-contour") == Some("true")).then(|| {
                let through = ga("style:wrap-contour-mode") == Some("full");
                let own = f.child("draw:contour-polygon").and_then(|c| Contour::of_odf(c.attr("svg:viewBox")?, c.attr("draw:points")?, through, c.attr("draw:recreate-on-edit") == Some("false")));
                Arc::new(own.unwrap_or(Contour { through, ..Contour::whole() }))
            });
            let margin = ["fo:margin-top", "fo:margin-bottom", "fo:margin-left", "fo:margin-right"].map(|k| ga(k).or(ga("fo:margin")).and_then(length).unwrap_or(0.).max(0.));
            let x = f.attr("svg:x").and_then(length).unwrap_or(0.);
            Some(Anchor { x, y: f.attr("svg:y").and_then(length).unwrap_or(0.), rel_h, rel_v, h_align, v_align, fitting, side, margin, depth: f.attr("draw:z-index").and_then(|v| v.parse().ok()), contour })
        }
    }

    /// Fontwork text (LibreOffice's watermark).
    fn label(&self, f: &'a E) -> Label {
        let g = f.attr("draw:style-name").and_then(|s| self.style_el("graphic", s));
        let gp = g.and_then(|g| g.child("style:graphic-properties"));
        let ga = |k: &str| gp.and_then(|p| p.attr(k));
        let text: String = f.children("text:p").map(|p| p.text()).collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(500).collect();
        // The font: in the text style of the shape or of its paragraph.
        let font = [f.attr("draw:text-style-name"), f.child("text:p").and_then(|p| p.attr("text:style-name"))]
            .into_iter()
            .flatten()
            .filter_map(|n| self.style_el("paragraph", n))
            .filter_map(|e| e.child("style:text-properties"))
            .find_map(|t| t.attr("style:font-name").map(|n| self.font(n)).or(t.attr("fo:font-family").map(|f| f.trim_matches(['\'', '"']).to_string())))
            .unwrap_or_else(|| "Liberation Sans".into());
        let color = ga("draw:fill-color").and_then(hex).unwrap_or_else(|| "C0C0C0".into());
        let opacity = ga("draw:opacity").and_then(|o| o.trim_end_matches('%').parse::<f32>().ok()).filter(|o| o.is_finite()).map_or(1., |o| (o / 100.).clamp(0., 1.));
        let width = f.attr("svg:width").and_then(length).unwrap_or(200.).clamp(1., 5000.);
        let height = f.attr("svg:height").and_then(length).unwrap_or(50.).clamp(1., 5000.);
        let mut anchor = self.anchor_of(f);
        let mut rotation = 0.;
        if let Some(t) = f.attr("draw:transform") {
            let num = |k: &str| t.split(k).nth(1).and_then(|r| r.trim_start().strip_prefix('(')).and_then(|r| r.split(')').next());
            let rad = num("rotate").and_then(|r| r.trim().parse::<f32>().ok()).filter(|r| r.is_finite()).unwrap_or(0.);
            rotation = rad.to_degrees();
            if rotation > 180. {
                rotation -= 360.;
            }
            // Without alignment the place is in the translation, of the turned box.
            if let (Some(a), Some(tr)) = (anchor.as_mut(), num("translate")) {
                let v: Vec<f32> = tr.split_whitespace().filter_map(length).collect();
                if let [tx, ty] = v[..] {
                    let (sn, cs) = rad.sin_cos();
                    let (cx, cy) = (width / 2., height / 2.);
                    a.x = tx - cx + (cx * cs + cy * sn);
                    a.y = ty - cy + (-cx * sn + cy * cs);
                }
            }
        }
        let watermark = f.attr("draw:name").is_some_and(|n| n.starts_with("PowerPlusWaterMarkObject"));
        Label { text, font, color, opacity, rotation, width, height, anchor, watermark }
    }

    /// The padding of a frame at a side, which its style may take from another one.
    fn padding_of(&self, style: Option<&'a E>, side: &str) -> f32 {
        let mut at = style;
        for _ in 0..32 {
            let Some(e) = at else { break };
            let p = e.child("style:graphic-properties");
            if let Some(v) = p.and_then(|p| p.attr(&format!("fo:padding-{side}")).or(p.attr("fo:padding"))).and_then(length) {
                return v.clamp(0., 1000.);
            }
            at = e.attr("style:parent-style-name").and_then(|n| self.style_el("graphic", n));
        }
        0.
    }

    /// How far over the line of the letters is the bottom of a frame that is one more of them.
    fn rise_of(&self, f: &'a E, height: f32, pc: &PropC) -> f32 {
        let chain = self.graphic(f);
        let ga = |k: &str| chain.iter().find_map(|s| s.child("style:graphic-properties")?.attr(k));
        // How far the letters go up and down, more or less. What is as tall as the line is as tall as them.
        let size = pc.size.unwrap_or(12.);
        let (up, down) = if ga("style:vertical-rel").is_none_or(|r| r == "baseline") { (0., 0.) } else { (0.9 * size, 0.21 * size) };
        let rise = match ga("style:vertical-pos") {
            Some("from-top") => match f.attr("svg:y").and_then(length) {
                Some(y) => up - y - height,
                None => 0.,
            },
            Some("top") if up > 0. => up - height,
            Some("middle") => (up - down - height) / 2.,
            Some("bottom") if up > 0. => -down,
            Some("bottom" | "below") => -height,
            _ => 0.,
        };
        // Less than this is the rounding of the file.
        if rise.abs() < 0.3 { 0. } else { rise.clamp(-1600., 1600.) }
    }
    /// A control of a form, as its picture.
    pub(super) fn control(&mut self, f: &'a E) -> Option<Ins> {
        if !self.controls.has(f.attr("draw:control")) {
            return None;
        }
        let graphic = self.graphic(f);
        let mut text = vec![];
        let mut next = f.attr("draw:text-style-name").and_then(|n| self.style_el("paragraph", n));
        while let Some(s) = next.filter(|_| text.len() < 12) {
            text.push(s);
            next = s.attr("style:parent-style-name").and_then(|p| self.common.get(&("paragraph", p)).copied());
        }
        let data = graphic.iter().find_map(|s| s.attr("style:data-style-name")).and_then(|n| self.style_el("data", n));
        let look = super::controls::Look::new(&graphic, &text, data, |n| self.font(n));
        let [width, height] = [("svg:width", 72.), ("svg:height", 36.)].map(|(k, usual)| f.attr(k).and_then(length).unwrap_or(usual).clamp(1., 5000.));
        let (control, picture) = self.controls.at(f.attr("draw:control"), &look, (width, height))?;
        let mut anchor = self.anchor_of(f);
        if let Some(a) = anchor.as_mut().filter(|_| graphic.iter().all(|s| s.child("style:graphic-properties").is_none_or(|p| p.attr("style:wrap").is_none()))) {
            a.fitting = Wrap::Square;
        }
        let description = f.child("svg:desc").or(f.child("svg:title")).map(|d| d.text()).unwrap_or_default();
        // Many look the same.
        let middle = match self.media.get(std::str::from_utf8(&picture).unwrap_or_default()) {
            Some(i) => *i,
            None => {
                let i = self.add_media(picture.clone(), Some("control.svg"));
                self.media.extend(String::from_utf8(picture).ok().map(|p| (p, i)));
                i
            }
        };
        let kept = super::kept::FrameKept { control: Some(control), ..Default::default() };
        Some(Ins::Image(Image { middle, width, height, anchor, rise: 0., name: super::model::picture_name(f.attr("draw:name").unwrap_or("")), description, washout: false, look: Default::default(), signature: None, map: None, kept }))
    }
    fn frame(&mut self, f: &'a E) -> Option<Ins> {
        if f.is("draw:control") {
            return self.control(f);
        }
        let g = f.attr("draw:style-name").and_then(|s| self.style_el("graphic", s));
        let gp = g.and_then(|g| g.child("style:graphic-properties"));
        let ga = |k: &str| gp.and_then(|p| p.attr(k));
        let tb = f.child("draw:text-box");
        let width = f.attr("svg:width").or(f.attr("fo:min-width")).or(tb.and_then(|t| t.attr("fo:min-width"))).and_then(length).unwrap_or(72.).clamp(1., 5000.);
        let height = f.attr("svg:height").or(f.attr("fo:min-height")).or(tb.and_then(|t| t.attr("fo:min-height"))).and_then(length).unwrap_or(36.).clamp(1., 5000.);
        let anchor = self.anchor_of(f);
        let description = f.child("svg:desc").or(f.child("svg:title")).map(|d| d.text()).unwrap_or_default();
        if let Some(t) = tb {
            let roots = [self.content, self.styles];
            let link = self.chains.get_or_insert_with(|| super::linked::Chains::read(&roots)).of(f.attr("draw:name"));
            let en = self.in_styles;
            // Frames waiting for a paragraph of the text do not go inside this one.
            let outside = std::mem::take(&mut self.loose);
            let blocks = self.blocks(t);
            self.loose = outside;
            self.in_styles = en;
            // What the frame does not say is in the style of LibreOffice for all of them, which has a border.
            let chain = self.graphic(f);
            let ga = |k: &str| chain.iter().find_map(|s| s.child("style:graphic-properties")?.attr(k));
            // A text that is drawn has the fill and the line of a shape, with the colours of all of them.
            let every = || self.styles.child("office:styles")?.children("style:default-style").find(|d| d.attr("style:family") == Some("graphic"))?.child("style:graphic-properties");
            let look = |k: &str| ga(k).or_else(|| every()?.attr(k));
            let background = ga("fo:background-color").and_then(hex).or_else(|| if ga("draw:fill") == Some("solid") { look("draw:fill-color").and_then(hex) } else { None });
            let line = ga("draw:stroke").filter(|s| matches!(*s, "solid" | "dash")).map(|s| {
                let width = look("svg:stroke-width").and_then(length).unwrap_or(0.).max(0.5);
                format!("{width}pt {} {}", if s == "dash" { "dashed" } else { "solid" }, look("svg:stroke-color").unwrap_or("#000000"))
            });
            // Of one that is not the same at every side, that of the first with something: the others are kept.
            let sides = chain.iter().filter_map(|s| s.child("style:graphic-properties")).find_map(|p| {
                let mut v = ["fo:border", "fo:border-top", "fo:border-left", "fo:border-bottom", "fo:border-right"].iter().filter_map(|k| p.attr(k));
                let first = v.next()?;
                Some(std::iter::once(first).chain(v).find(|b| *b != "none").unwrap_or(first))
            });
            let border = sides.or(line.as_deref()).and_then(border);
            let padding = ["top", "right", "bottom", "left"].map(|side| self.padding_of(g, side));
            // One without a width is as wide as its text, up to that of the page.
            let own_width = ["svg:width", "fo:min-width", "style:rel-width"].iter().any(|k| f.attr(k).is_some());
            let width = if own_width || t.attr("fo:min-width").is_none() { width } else { width.max(self.width_of_text(&blocks) + padding[1] + padding[3]) };
            let name = if link.is_some() { String::new() } else { super::model::picture_name(f.attr("draw:name").unwrap_or("")) };
            let fill = if self.has_rich_fill(f) { self.shape_of(f).filter(|s| s.fill.is_some()).map(Box::new) } else { None };
            let background = background.filter(|_| fill.is_none());
            let b = TextBox { width, height, anchor, rise: 0., background, fill, border, padding, blocks, grows: t.attr("fo:min-height").is_some(), link, name, kept: Default::default() };
            return Some(Ins::TextBox(Box::new(b)));
        }
        let object = f.child("draw:object").or_else(|| f.child("draw:object-ole"));
        let href = object.and_then(|o| o.attr("xlink:href"));
        // Each is read once: a file has a limit of what can be read of it, and the pictures count too.
        let document = match (href, self.q.as_mut()) {
            (Some(h), Some(q)) => self.objects.is_document(h, &mut |p| q.part(p).ok()),
            _ => false,
        };
        if !document {
            if let Some(i) = super::formulas::from_frame(f, self.q.as_mut()) {
                return Some(i);
            }
            if let Some(c) = super::charts::from_frame(f, self.q.as_mut(), &mut self.charts) {
                return Some(c.placed(width, height, anchor, description));
            }
            if self.charts.missed() {
                self.doc.warn(crate::chart::TOO_MANY);
            }
        }
        // Among several versions of the image, the one we know how to paint.
        let imgs: Vec<&E> = f.children("draw:image").collect();
        let path = |i: &&E| i.attr("xlink:href").unwrap_or("").trim_start_matches("./").to_string();
        let svg = imgs.iter().find(|i| path(i).to_ascii_lowercase().ends_with(".svg"));
        let svg = svg.filter(|i| imgs.len() == 1 || self.q.as_mut().and_then(|q| q.part(&path(i)).ok()).is_some_and(|b| render::svg::readable(&b)));
        // If none of them is in the document, the first one is the picture.
        let outside = imgs.len() > 1 && self.q.as_mut().is_some_and(|q| !imgs.iter().any(|i| i.child("office:binary-data").is_some() || q.exists(&path(i))));
        let img = svg.or(imgs.iter().find(|i| outside || !is_svg(&path(i)))).or(imgs.first()).copied();
        self.object = None;
        if let (Some(h), Some(q)) = (href, self.q.as_mut()) {
            self.object = self.objects.at(h, &mut |p| q.part(p).ok());
        }
        if object.is_some() && self.object.is_none() {
            crate::outside::object(href);
            super::charts::warn(&mut self.doc, img.is_some());
        }
        let middle = img.and_then(|i| self.middle(i));
        if let Some(l) = f.child("loext:signatureline").filter(|_| self.object.is_none()) {
            return self.signature_line(f, l, middle, (width, height), anchor, description);
        }
        let middle = match (self.object.as_ref().map(|o| o.key((width, height))), middle) {
            (Some(k), Some(m)) if ooxml::stand_in::is(&self.doc.media[m].1) => self.metafile_of(m, k),
            (Some(k), None) => self.stand_in(k),
            (_, m) => m?,
        };
        let (map, lost) = crate::image_map::of_text(f, self.doc.media.get(middle).and_then(|m| crate::sheets::natural(&m.1)));
        if lost {
            self.doc.warn(ooxml::image_map::LOST);
        }
        let washout = ga("draw:color-mode") == Some("watermark");
        let look = if washout { Default::default() } else { ooxml::picture::Look::from_odf(ga) };
        // Turned, flipped or with a line around, it is more than a picture.
        let turned = f.attr("draw:transform").and_then(|t| turn_of(t, width, height));
        let flipped = ["horizontal", "vertical"].map(|k| !washout && ga("style:mirror").is_some_and(|v| v.split(' ').any(|v| v == k)));
        use crate::slides::model::DashStyle;
        let of_border = |b: Border| {
            let dash = match b.style {
                BorderStyle::Points => DashStyle::Point,
                BorderStyle::Dashed => DashStyle::Dash,
                BorderStyle::Other("dotDash") => DashStyle::DashDot,
                BorderStyle::Other("dashSmallGap") => DashStyle::Dash,
                _ => DashStyle::Solid,
            };
            (b.whole(), b.color, dash, 1.)
        };
        let drawn = ga("fo:border").and_then(border).map(of_border).or_else(|| {
            let color = ga("svg:stroke-color").and_then(hex)?;
            let width = ga("svg:stroke-width").and_then(length).unwrap_or(0.75).clamp(0., 100.);
            let dash = match ga("draw:stroke")? {
                "solid" => DashStyle::Solid,
                "dash" => {
                    let d = ga("draw:stroke-dash").and_then(|n| self.dash_named(n));
                    d.map_or(DashStyle::Dash, |d| crate::slides::read_odp::dash_of(&|k| d.attr(k), (width as f64 * 12_700.) as i64))
                }
                _ => return None,
            };
            let alpha = ga("svg:stroke-opacity").and_then(|v| v.strip_suffix('%').map_or_else(|| v.parse::<f32>().ok(), |p| p.parse::<f32>().ok().map(|p| p / 100.)));
            Some((width, color, dash, alpha.filter(|a| a.is_finite()).unwrap_or(1.).clamp(0., 1.)))
        });
        let mut anchor = anchor;
        // That of a drawing says its place in the turn; a picture of a text turns where it is.
        let moved = turned.filter(|_| !f.attr("draw:transform").is_some_and(|t| t.trim_start().starts_with("translate")));
        if let (Some(a), Some((_, x, y))) = (&mut anchor, moved) {
            (a.x, a.y) = (x, y);
        }
        let natural = |m: &(String, Vec<u8>)| crate::slides::dimensions(&m.1).map(|(w, h, x, y)| (w as f64 / x * 72., h as f64 / y * 72.));
        let clip = ga("fo:clip").filter(|_| !washout).and_then(|c| clip_of(c, self.doc.media.get(middle).and_then(natural)?));
        // That of the file is of the whole picture; if it has none, it goes round what is seen of it.
        if let Some(c) = anchor.as_mut().and_then(|a| a.contour.as_mut()) {
            let clip = clip.map_or([0.; 4], |c| c.map(|v| v as f32));
            let found = if f.child("draw:contour-polygon").is_some() {
                c.cropped(clip)
            } else {
                let left = &mut self.outlined;
                self.doc.media.get(middle).and_then(|m| {
                    let (w, h) = render::image_read::dimensions(&m.1)?;
                    *left = left.checked_sub((w as u64 * h as u64).max(10_000))?;
                    Contour::new(render::silhouette::of_picture(&m.1, clip)?, c.through, false)
                })
            };
            if let Some(found) = found {
                *c = Arc::new(found);
            }
        }
        if clip.is_some() || !washout && (turned.is_some() || flipped != [false; 2] || drawn.is_some()) {
            use crate::slides::model::{Color, Kind, Line, Rect, Shape};
            let clip = clip.unwrap_or_default();
            let emu = |v: f32| (v as f64 * 12_700.) as i64;
            let bbox = Rect { w: emu(width), h: emu(height), rot: turned.map_or(0., |t| t.0), fh: flipped[0], fv: flipped[1], ..Default::default() };
            let line = drawn.and_then(|(w, c, dash, alpha)| Some(Line { color: Some(Color { rgb: u32::from_str_radix(&c, 16).ok()?, alpha, auto: false }), width: emu(w), dash, ..Default::default() }));
            let seen = crate::slides::look::Look { seen: look, ..Default::default() };
            let shape = Shape { name: super::model::picture_name(f.attr("draw:name").unwrap_or("")), bbox, line, look: seen, map, description: Some(description).filter(|d| !d.is_empty()), ..Shape::fresh(Kind::Image { middle, clip }) };
            return Some(Ins::Figure(Box::new(Figure { shape, charts: vec![], texts: vec![], anchor, room: [0.; 4], kept: Default::default() })));
        }
        let name = if washout { String::new() } else { super::model::picture_name(f.attr("draw:name").unwrap_or("")) };
        let im = Image { middle, width, height, anchor, rise: 0., name, description, washout, look, signature: None, map, kept: Default::default() };
        Some(Ins::Image(im))
    }

    fn dash_named(&self, n: &str) -> Option<&'a E> {
        let all = || self.styles.child("office:styles").into_iter().flat_map(|s| s.children("draw:stroke-dash")).filter_map(|d| Some((d.attr("draw:name")?, d))).collect();
        self.dashes.get_or_init(all).get(n).copied()
    }

    /// A line to sign on. The picture LibreOffice gives it is an SVG, which Word does not show
    /// there: it gets the one that Word would make.
    fn signature_line(&mut self, f: &E, l: &E, middle: Option<usize>, (width, height): (f32, f32), anchor: Option<Anchor>, description: String) -> Option<Ins> {
        let line = ooxml::signature_line::SignatureLine::from_odf(|k| l.attr(&format!("loext:{k}")).map(String::from));
        let middle = match middle.filter(|m| !is_svg(&self.doc.media[*m].0)) {
            Some(m) => m,
            None => {
                let mut made = std::mem::take(&mut self.signatures);
                let m = made.of(&line, |b| self.add_media(b, Some("signature.emf")));
                self.signatures = made;
                m
            }
        };
        let name = super::model::picture_name(f.attr("draw:name").unwrap_or(""));
        Some(Ins::Image(Image { middle, width, height, anchor, rise: 0., name, description, washout: false, look: Default::default(), signature: Some(Box::new(line)), map: None, kept: Default::default() }))
    }
    /// A picture to be painted from an object that has none.
    fn stand_in(&mut self, k: ooxml::stand_in::Key) -> usize {
        if let Some(i) = self.stand_ins.get(&k) {
            return *i;
        }
        let i = self.add_media(ooxml::stand_in::marked(ooxml::stand_in::NO_PICTURE, &k), None);
        self.stand_ins.insert(k, i);
        i
    }
    /// The same from one whose picture says nothing here. That picture stretches to the size of
    /// each frame, and so does what is painted: it is there once.
    fn metafile_of(&mut self, m: usize, k: ooxml::stand_in::Key) -> usize {
        if let Some(i) = self.metafiles.get(&(m, k.content)) {
            return *i;
        }
        let (b, of) = ooxml::stand_in::split(&self.doc.media[m].1);
        let i = if of.is_none() {
            self.doc.media[m].1.extend(ooxml::stand_in::mark(&k));
            m
        } else if b.len() <= self.copies {
            self.copies -= b.len();
            let b = ooxml::stand_in::marked(b, &k);
            self.add_media(b, None)
        } else {
            // It is still there, for the first one.
            return self.stand_in(k);
        };
        self.metafiles.insert((m, k.content), i);
        i
    }

    fn middle(&mut self, img: &E) -> Option<usize> {
        if let Some(b) = img.child("office:binary-data") {
            let data = base64(&b.text())?;
            return Some(self.add_media(data, None));
        }
        let href = img.attr("xlink:href")?.trim_start_matches("./");
        if let Some(i) = self.media.get(href) {
            return Some(*i);
        }
        let inside = !(href.contains("://") || href.starts_with('/') || href.starts_with(".."));
        let i = match self.q.as_mut().filter(|_| inside).and_then(|q| q.part(href).ok()) {
            Some(data) => self.add_media(data, Some(href)),
            // That of an object is painted from what it is of.
            None if self.object.is_some() => return None,
            None => match crate::outside::of_odf(href) {
                Some(s) => self.add_media(s.1, None),
                None => {
                    self.doc.warn(ooxml::outside::UNSEEN);
                    return None;
                }
            },
        };
        self.media.insert(href.to_string(), i);
        Some(i)
    }
    /// Those of the styles, that have to be known before they are read.
    fn pictures_behind(&mut self, styles: &'a E) {
        // Many styles may have the same one.
        let mut names: HashMap<usize, Option<String>> = HashMap::new();
        for s in [self.content, styles].iter().flat_map(|r| r.elems()).filter(|e| e.is("office:styles") || e.is("office:automatic-styles")).flat_map(|e| e.elems()).filter(|s| has_picture_behind(s)) {
            // One that is not in the file is not here to be kept.
            let inside = |h: &str| self.q.as_ref().is_some_and(|q| q.exists(h.trim_start_matches("./")));
            let here = super::behind::of(s).filter(|(_, i)| i.child("office:binary-data").is_some() || i.attr("xlink:href").is_some_and(inside));
            let kept = here.and_then(|(p, i)| {
                let m = self.middle(i)?;
                let name = names.entry(m).or_insert_with(|| super::behind::name(&mut self.doc, m));
                Some((p, super::behind::keep(name.as_ref()?, p, i)))
            });
            match kept {
                Some((p, k)) => {
                    self.behind.insert(p, k);
                    self.doc.warn(UNSEEN_BACKGROUNDS);
                }
                None => self.doc.warn(BACKGROUNDS),
            }
        }
    }
    /// The attributes of some properties, with the picture behind among them.
    fn with_behind(&self, p: &E) -> E {
        let mut a = p.a.clone();
        a.retain(|x| x.0 != super::behind::ATTR);
        if let Some(k) = self.behind.get(&(p as *const E)) {
            a.push((super::behind::ATTR.to_string(), k.clone()));
        }
        E { a, ..Default::default() }
    }
    fn add_media(&mut self, data: Vec<u8>, path: Option<&str>) -> usize {
        let ext = extension(&data).or(crate::objects::is_metafile(&data).then_some(crate::objects::METAFILE_EXT)).map(String::from).or_else(|| path.and_then(|r| r.rsplit_once('.')).map(|x| x.1.to_ascii_lowercase())).unwrap_or_else(|| "png".into());
        let n = self.doc.media.len() + 1;
        self.doc.media.push((format!("imagen{n}.{ext}"), data));
        n - 1
    }

    // ---------- Tables ----------

    fn table(&mut self, t: &'a E) -> Table {
        let mut r = Table::default();
        let text = |k: &str| t.child(k).map(|x| x.text().chars().take(4000).collect()).unwrap_or_default();
        (r.title, r.description) = (text("table:title"), text("table:desc"));
        let ts = t.attr("table:style-name").and_then(|s| self.style_el("table", s)).and_then(|s| s.child("style:table-properties"));
        if let Some(p) = ts {
            r.width = p.attr("style:width").and_then(length);
            r.percent = p.attr("style:rel-width").and_then(|w| w.strip_suffix('%')).and_then(|w| w.trim().parse::<f32>().ok()).filter(|w| *w > 0. && *w <= 100.);
            r.align = match p.attr("table:align") {
                Some("center") => Some(Align::Center),
                Some("right") => Some(Align::Right),
                Some("left") => Some(Align::Left),
                _ => None,
            };
            r.indent = p.attr("fo:margin-left").and_then(length).filter(|m| *m != 0.);
            r.background = p.attr("fo:background-color").and_then(hex);
            r.space = ["fo:margin-top", "fo:margin-bottom"].map(|k| p.attr(k).or(p.attr("fo:margin")).and_then(length).unwrap_or(0.).clamp(0., 1000.));
            r.numbers = p.attr("ro:numbers") == Some("true");
            r.cell_spacing = p.attr("ro:cell-spacing").and_then(length).filter(|v| *v > 0. && *v <= 1000.);
            r.rtl = p.attr("style:writing-mode").is_some_and(|w| w.starts_with("rl"));
            r.word = WordKept::from_odf(&word_kept::TABLE, p);
        }
        r.name = Kept::of(super::kept::TABLE_NAME, t, "");
        if let Some((f, percent)) = t.attr("ro:float").and_then(super::floating_tables::Float::from_odf) {
            (r.float, r.percent) = (Some(f), percent);
        }
        let break_before = ts.and_then(|p| p.attr("fo:break-before")) == Some("page");
        let mut cols: Vec<(Option<f32>, Option<f32>)> = vec![];
        let mut rows: Vec<(&'a E, bool)> = vec![];
        self.collect(t, &mut cols, &mut rows, false);
        // A width in percent leaves the columns with only their share of it.
        let share = ts.and_then(|p| p.attr("style:rel-width")).and_then(|w| w.trim_end_matches('%').parse::<f32>().ok()).filter(|w| *w > 0. && *w <= 100.).unwrap_or(100.);
        let percent = ts.is_some_and(|p| p.attr("style:rel-width").is_some_and(|w| w.ends_with('%')));
        // The share of the text goes before a width that says something else, as when the page of a
        // template has changed.
        // So does a table from margin to margin, with the shares of its columns.
        let margins = ts.is_some_and(|p| p.attr("table:align") == Some("margins"));
        if (percent || margins) && r.width.is_some() && self.in_cell == 0 && !self.in_styles && self.page.columns <= 1 {
            // LibreOffice leaves out of it what it has at each side.
            let side = |k: &str| ts.and_then(|p| p.attr(k).or(p.attr("fo:margin"))).and_then(length).filter(|_| margins).unwrap_or(0.);
            let wide = (self.page.text_width() - side("fo:margin-left") - side("fo:margin-right")) * share / 100.;
            let told: f32 = cols.iter().filter_map(|c| c.0).sum();
            if wide > 0. && told > 0. {
                r.width = Some(wide);
                cols.iter_mut().for_each(|c| c.0 = c.0.map(|w| w * wide / told));
            }
        }
        let total = r.width.unwrap_or((self.page.text_width()) * share / 100.);
        let rel_sum: f32 = cols.iter().filter_map(|c| c.1).sum();
        r.columns = cols
            .iter()
            .map(|(a, rel)| match (a, rel) {
                (Some(a), _) => *a,
                (None, Some(x)) if rel_sum > 0. && total > 0. => total * x / rel_sum,
                _ => 0.,
            })
            .collect();
        let mut pending: Vec<(u32, u32)> = vec![];
        // Only the rows that the file does not write one by one: those are as many as it has.
        let mut repeated = 0;
        for (f, header) in rows {
            let rep = f.attr("table:number-rows-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_REPEATED);
            for k in 0..rep {
                repeated += usize::from(k > 0);
                if repeated > MAX_REPEATED * 8 || self.cells > MAX_CELLS {
                    self.doc.warn("Una tabla tiene demasiadas filas: se ha cortado.");
                    break;
                }
                let row = self.row(f, header, &mut pending);
                r.rows.push(row);
            }
        }
        // No column widths: the width (or the page's) is shared out.
        let n = r.rows.iter().map(|f| f.cells.iter().map(|c| c.span as usize).sum::<usize>()).max().unwrap_or(0).max(r.columns.len());
        if r.columns.len() < n {
            r.columns.resize(n, 0.);
        }
        if r.columns.iter().any(|c| *c <= 0.) {
            let useful = self.page.text_width();
            let given: f32 = r.columns.iter().filter(|c| **c > 0.).sum();
            let missing = r.columns.iter().filter(|c| **c <= 0.).count() as f32;
            let rest = (r.width.unwrap_or(useful) - given).max(missing * 20.) / missing.max(1.);
            r.columns.iter_mut().filter(|c| **c <= 0.).for_each(|c| *c = rest);
        }
        if let Some(p) = ts {
            let mut all = self.with_behind(p);
            // LibreOffice says it only in the default style.
            if p.attr("table:border-model").is_none() {
                let default = self.styles.child("office:styles").and_then(|s| s.children("style:default-style").find(|d| d.attr("style:family") == Some("table")));
                let model = default.and_then(|d| d.child("style:table-properties")).and_then(|p| p.attr("table:border-model"));
                all.a.push(("table:border-model".to_string(), model.unwrap_or("separating").to_string()));
            }
            r.kept = Kept::of(super::kept::TABLE, &all, &super::odt_write::table_attrs(&r));
        }
        // Word has them in the paragraphs of each row.
        let said = |k: &str, v: &str| ts.and_then(|p| p.attr(k)) == Some(v);
        let (whole, next) = (said("style:may-break-between-rows", "false"), said("fo:keep-with-next", "always"));
        if whole || next {
            let n = r.rows.len();
            for (_, f) in r.rows.iter_mut().enumerate().filter(|(i, _)| if i + 1 == n { next } else { whole }) {
                for b in f.cells.iter_mut().filter_map(|c| c.blocks.first_mut()) {
                    if let Block::P(p) = b {
                        p.pp.keep_next = Some(true);
                    }
                }
            }
        }
        // Word has no break before a table: it goes in the first paragraph of the table.
        if break_before {
            if let Some(Block::P(p)) = r.rows.first_mut().and_then(|f| f.cells.first_mut()).and_then(|c| c.blocks.first_mut()) {
                p.pp.page_break_before = Some(true);
            }
        }
        r
    }
    fn collect(&self, t: &'a E, cols: &mut Vec<(Option<f32>, Option<f32>)>, rows: &mut Vec<(&'a E, bool)>, header: bool) {
        for x in t.elems() {
            match x.n.as_str() {
                "table:table-column" => {
                    let n = x.attr("table:number-columns-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_REPEATED);
                    let p = x.attr("table:style-name").and_then(|s| self.style_el("table-column", s)).and_then(|s| s.child("style:table-column-properties"));
                    let a = p.and_then(|p| p.attr("style:column-width")).and_then(length);
                    let rel = p.and_then(|p| p.attr("style:rel-column-width")).and_then(|r| r.trim_end_matches('*').parse::<f32>().ok());
                    for _ in 0..n.min(MAX_REPEATED.saturating_sub(cols.len())) {
                        cols.push((a, rel));
                    }
                }
                "table:table-columns" | "table:table-header-columns" | "table:table-column-group" => self.collect(x, cols, rows, header),
                "table:table-row" => rows.push((x, header)),
                "table:table-header-rows" => self.collect(x, cols, rows, true),
                "table:table-rows" | "table:table-row-group" => self.collect(x, cols, rows, header),
                _ => {}
            }
        }
    }
    fn row(&mut self, f: &'a E, header: bool, pending: &mut Vec<(u32, u32)>) -> Row {
        let mut row = Row { header, mark: self.insertion(), ..Default::default() };
        if let Some(p) = f.attr("table:style-name").and_then(|s| self.style_el("table-row", s)).and_then(|s| s.child("style:table-row-properties")) {
            row.height = p.attr("style:row-height").and_then(length).map(|a| (a, true)).or_else(|| p.attr("style:min-row-height").and_then(length).map(|a| (a, false)));
            row.cant_split = p.attr("fo:keep-together") == Some("always");
            row.word = WordKept::from_odf(&word_kept::ROW, p);
        }
        if matches!(f.attr("table:visibility"), Some("collapse" | "filter")) {
            row.word.add(&word_kept::ROW, "<w:hidden/>");
        }
        let mut col = 0usize;
        let mut skip = 0u32;
        for c in f.elems() {
            let covered = c.is("table:covered-table-cell");
            if !covered && !c.is("table:table-cell") {
                continue;
            }
            let rep = c.attr("table:number-columns-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_REPEATED);
            for _ in 0..rep {
                if col >= MAX_REPEATED || self.cells > MAX_CELLS {
                    break;
                }
                self.cells += 1;
                if pending.len() <= col {
                    pending.resize(col + 1, (0, 0));
                }
                if covered {
                    if skip > 0 {
                        skip -= 1;
                    } else if pending[col].0 > 0 {
                        let span = pending[col].1.max(1);
                        pending[col].0 -= 1;
                        row.cells.push(Cell { span, vmerge: VMerge::Continue, ..self.cell_format(None) });
                        skip = span - 1;
                    }
                    col += 1;
                    continue;
                }
                let cs = c.attr("table:number-columns-spanned").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).clamp(1, 64);
                let rs = c.attr("table:number-rows-spanned").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).clamp(1, 10_000);
                let mut cell = self.cell_format(c.attr("table:style-name"));
                if c.attr("table:protected") == Some("true") {
                    let locked = E { a: vec![("table:protected".into(), "true".into())], ..Default::default() };
                    cell.kept.over(super::kept::CELL, &Kept::of(super::kept::CELL, &locked, ""), String::new);
                }
                cell.span = cs;
                if rs > 1 {
                    cell.vmerge = VMerge::Start;
                    pending[col] = (rs - 1, cs);
                }
                self.in_cell += 1;
                cell.blocks = self.blocks(c);
                self.in_cell -= 1;
                if cell.blocks.is_empty() {
                    cell.blocks.push(Block::P(Paragraph::default()));
                }
                // A cell formula becomes Word's formula field, with the text as its result.
                let formula = c.attr("table:formula").and_then(ooxml::word_fields::lo_to_word);
                let unknown = formula.is_none() && c.attr("table:formula").is_some();
                if let Some(mut f) = formula {
                    let format = c.attr("table:style-name").and_then(|s| self.style_el("table-cell", s)).and_then(|s| s.attr("style:data-style-name"));
                    if let Some(code) = format.and_then(|n| self.number_code(n)).filter(|c| c != "General" && c != super::user_fields::BOOLEAN) {
                        f.push_str(&format!(" \\# \"{}\"", code.replace('"', "'")));
                    }
                    if let Some(Block::P(p)) = cell.blocks.first_mut() {
                        let pc = p.ins.iter().find_map(|i| if let Ins::Text { pc, .. } = i { Some(pc.clone()) } else { None }).unwrap_or_default();
                        let text = p.text();
                        p.ins.retain(|i| !matches!(i, Ins::Text { .. } | Ins::Tab { .. } | Ins::Break(..)));
                        p.ins.insert(0, Ins::Field { field: Field::Formula(f), text, pc });
                    }
                }
                // One that Word cannot say stays while what it gave does.
                if unknown || c.attr("table:formula").is_none() && c.attr("office:value-type").is_some_and(|t| t != "string") {
                    let mut e = E { a: c.a.clone(), ..Default::default() };
                    let style = c.attr("table:style-name").and_then(|s| self.style_el("table-cell", s)).and_then(|s| s.attr("style:data-style-name"));
                    e.a.extend(style.and_then(|n| self.number_code(n)).map(|f| ("ro:format".to_string(), f)));
                    cell.value = Kept::of(super::kept::VALUE, &e, &super::odt_write::cell_text(&cell));
                }
                row.cells.push(cell);
                skip = cs - 1;
                col += 1;
            }
        }
        let whole = f.attr("table:style-name").and_then(|s| self.style_el("table-row", s)).and_then(|s| s.child("style:table-row-properties"));
        if row.mark.is_none() && whole.is_some_and(|p| p.attr("loext:text-changes-only") == Some("false")) {
            row.mark = super::deletions::of_row(&row);
            super::changes::untold(&mut row);
        }
        // The color of the row is seen through the cells without one.
        if let Some(color) = whole.and_then(|p| p.attr("fo:background-color")).and_then(hex) {
            row.cells.iter_mut().filter(|c| c.background.is_none()).for_each(|c| c.background = Some(color.clone()));
        }
        // Merged cells that continue downwards copy the formatting of the top one when written.
        row
    }
    fn cell_format(&self, n: Option<&str>) -> Cell {
        let mut c = Cell::default();
        let Some(p) = n.and_then(|s| self.style_el("table-cell", s)).and_then(|s| s.child("style:table-cell-properties")) else { return c };
        c.word = word_kept::cell_from_odf(p);
        c.background = p.attr("fo:background-color").and_then(hex);
        c.borders = borders_of(p).unwrap_or_default();
        let r = |k: &str| p.attr(k).or(p.attr("fo:padding")).and_then(length);
        if p.attr("fo:padding").is_some() || p.attr("fo:padding-top").is_some() || p.attr("fo:padding-left").is_some() {
            c.fill = Some([r("fo:padding-top").unwrap_or(0.), r("fo:padding-bottom").unwrap_or(0.), r("fo:padding-left").unwrap_or(0.), r("fo:padding-right").unwrap_or(0.)]);
        }
        c.turn = match p.attr("loext:writing-mode").or(p.attr("style:writing-mode")) {
            Some("bt-lr") => -1,
            Some("tb-rl" | "tb-lr" | "tb" | "tb-rl90") => 1,
            _ => 0,
        };
        c.valign = match p.attr("style:vertical-align") {
            Some("middle") => Some(CellVAlign::Center),
            Some("bottom") => Some(CellVAlign::Bottom),
            Some("top") => Some(CellVAlign::Top),
            _ => None,
        };
        let mut back = Cell { borders: c.borders.clone(), fill: c.fill, turn: c.turn, ..Default::default() };
        back.borders.iter_mut().flatten().flatten().for_each(super::kept::word_border);
        c.kept = Kept::of(super::kept::CELL, &self.with_behind(p), &super::odt_write::cell_look(&back));
        c
    }
}

/// `draw:transform` of a box: degrees clockwise and where its corner would be without turning.
fn turn_of(t: &str, width: f32, height: f32) -> Option<(f64, f32, f32)> {
    let num = |k: &str| t.split(k).nth(1).and_then(|r| r.trim_start().strip_prefix('(')).and_then(|r| r.split(')').next());
    let rad = num("rotate")?.trim().parse::<f32>().ok().filter(|r| r.is_finite() && r.abs() > 1e-4)?;
    let v: Vec<f32> = num("translate").unwrap_or("").split_whitespace().take(2).filter_map(length).collect();
    let (tx, ty) = if let [x, y] = v[..] { (x, y) } else { (0., 0.) };
    let (sn, cs) = rad.sin_cos();
    let (cx, cy) = (width / 2., height / 2.);
    Some(((-(rad as f64)).to_degrees().rem_euclid(360.), tx - cx + (cx * cs + cy * sn), ty - cy + (-cx * sn + cy * cs)))
}
/// Author and date of a tracked change, with its note.
fn who(d: &E) -> (String, String) {
    let info = d.child("office:change-info");
    let note: Vec<String> = info.map(|i| i.children("text:p").map(|p| p.text()).collect()).unwrap_or_default();
    let datum = |k: &str| info.and_then(|i| i.child(k)).map(|t| t.text()).unwrap_or_default();
    (datum("dc:creator"), super::model::date_with_note(&datum("dc:date"), &note.join("\n")))
}
/// The style of the span that covers a whole paragraph, if there is one.
fn only_span(p: &E) -> Option<&str> {
    let mut found = None;
    for h in &p.h {
        match h {
            H::T(t) if t.trim().is_empty() && !t.contains('\u{a0}') => {
                if found.is_some() && t.contains(' ') {
                    return None;
                }
            }
            H::T(_) => return None,
            H::E(x) if x.is("text:span") && found.is_none() => found = Some(x.attr("text:style-name")?),
            H::E(x) if x.n.starts_with("text:change") => {}
            H::E(x) if x.n.starts_with("text:bookmark") && !x.n.contains("ref") || x.is("text:soft-page-break") => {}
            H::E(_) => return None,
        }
    }
    found
}
fn text(o: &mut Vec<Ins>, s: String, ctx: &Ctx) {
    if s.is_empty() {
        return;
    }
    if let Some(Ins::Text { t, style, pc }) = o.last_mut() {
        if *style == ctx.style && *pc == ctx.pc {
            t.push_str(&s);
            return;
        }
    }
    o.push(Ins::Text { t: s, style: ctx.style.clone(), pc: ctx.pc.clone() });
}
/// The text of some pieces, to cut the one that a range index mark spans.
/// Where a paragraph goes by now: a piece, and how much of its text there is.
type Place = (usize, usize);
fn place(o: &[Ins]) -> Place {
    match o.last() {
        Some(Ins::Text { t, .. }) => (o.len() - 1, t.len()),
        _ => (o.len(), 0),
    }
}
/// The text there is after a place.
fn text_since(o: &[Ins], (piece, from): Place) -> String {
    let each = o.iter().enumerate().skip(piece).filter_map(|(k, i)| if let Ins::Text { t, .. } = i { t.as_str().get(if k == piece { from } else { 0 }..) } else { None });
    each.collect()
}
fn page_zero(root: &E) -> bool {
    root.attr("office:version").and_then(|v| v.parse::<f32>().ok()).is_some_and(|v| v >= 1.3)
}
fn toc_entry(mark: &E, text: &str) -> Option<Field> {
    let text = ooxml::word_fields::clean(text);
    let level = mark.attr("text:outline-level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 9);
    let index = mark.n.starts_with("text:user").then(|| Some(ooxml::word_fields::clean(mark.attr("text:index-name").unwrap_or(""))).filter(|n| !n.is_empty()).unwrap_or_else(|| "User-Defined".into()));
    (!text.is_empty()).then_some(Field::TocEntry { text, level, index })
}
/// An index entry from ODF's keys: `key1` is the main entry, `key2` and the text go below it.
fn index_entry(key1: Option<&str>, key2: Option<&str>, value: &str, mark: &E) -> Option<Field> {
    let levels: Vec<String> = [key1, key2.filter(|_| key1.is_some_and(|k| !k.trim().is_empty())), Some(value)].into_iter().flatten().map(ooxml::word_fields::clean).filter(|l| !l.is_empty()).collect();
    (!levels.is_empty()).then_some(Field::IndexEntry { levels, strong: mark.attr("text:main-entry") == Some("true"), more: mark.attr("ro:entry").map(|m| ooxml::word_fields::xe_more(&format!("XE \"\" {m}"))).unwrap_or_default() })
}

fn field(o: &mut Vec<Ins>, c: Field, x: &E, ctx: &Ctx) {
    o.push(Ins::Field { field: c, text: x.text(), pc: ctx.pc.clone() });
}

/// `Heading_20_1` → `Heading 1`.
fn style_name(m: &E) -> Option<String> {
    let id = m.attr("style:name")?;
    super::model::page_style_name(&m.attr("style:display-name").map_or_else(|| decode(id), String::from))
}
pub fn decode(s: &str) -> String {
    let mut o = String::new();
    let mut r = s;
    while let Some(i) = r.find('_') {
        o.push_str(&r[..i]);
        let rest = &r[i + 1..];
        match rest.find('_').and_then(|f| u32::from_str_radix(&rest[..f], 16).ok().and_then(char::from_u32).map(|c| (f, c))) {
            Some((f, c)) if f <= 6 => {
                o.push(c);
                r = &rest[f + 1..];
            }
            _ => {
                o.push('_');
                r = rest;
            }
        }
    }
    o.push_str(r);
    o
}

fn size(s: &str, base: f32) -> Option<f32> {
    if let Some(p) = s.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|v| base * v / 100.).filter(|v| *v > 0. && *v < 2000.);
    }
    length(s).filter(|v| *v > 0. && *v < 2000.)
}

pub fn hex(s: &str) -> Option<String> {
    let h = s.trim().strip_prefix('#')?;
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

/// `0.06pt solid #000000`.
/// Adds the blocks of an element. What is after a break in the middle of a paragraph is still the same one.
fn put_after(v: &mut Vec<Block>, e: &E, mut b: Vec<Block>) {
    if e.attr("ro:goes-on") == Some("true") {
        if let (Some(Block::P(p)), Some(Block::P(next))) = (v.last_mut(), b.first_mut()) {
            let breaks = matches!(next.ins.first(), Some(Ins::Break(Break::Page | Break::Column, _)));
            // With nothing in it, the break it has is the one at its end.
            let page = next.pp.page_break_before == Some(true);
            if p.mark.is_none() && next.before.is_none() && (breaks || page) {
                if page {
                    // Two in a row at its start: the first one was also in it.
                    if p.ins.is_empty() && !p.only_page && p.pp.page_break_before.take_if(|b| *b).is_some() {
                        p.ins.push(Ins::Break(Break::Page, None));
                    }
                    p.ins.push(Ins::Break(Break::Page, None));
                }
                p.ins.append(&mut next.ins);
                p.mark = next.mark.take();
                b.remove(0);
            }
        }
    }
    v.append(&mut b);
}
pub fn border(s: &str) -> Option<Border> {
    if s.trim() == "none" || s.trim().is_empty() {
        return None;
    }
    let mut b = Border { width: 0.5, style: BorderStyle::Simple, color: "000000".into(), space: 0. };
    for p in s.split_whitespace() {
        if let Some(c) = hex(p) {
            b.color = c;
        } else if let Some(m) = length(p) {
            b.width = m;
        } else {
            match p {
                "thin" => b.width = 0.5,
                "medium" => b.width = 1.5,
                "thick" => b.width = 3.,
                "double" | "double-thin" => b.style = BorderStyle::Double,
                "dotted" => b.style = BorderStyle::Points,
                "dashed" => b.style = BorderStyle::Dashed,
                "none" | "hidden" => return None,
                p => b.style = super::borders::from_odf(p).map_or(b.style, BorderStyle::Other),
            }
        }
    }
    // Here, the width of the two lines and the gap; in Word, that of each of them.
    if b.style == BorderStyle::Double {
        b.width /= 3.;
    }
    Some(b)
}
/// Tabs count from the text, which is inside the border.
fn move_tabs(p: &mut PropP, by: f32) {
    p.tabs.iter_mut().flatten().for_each(|t| t.pos += by);
}
fn borders_of(p: &E) -> Option<Borders> {
    let all = p.attr("fo:border");
    let mut r: Borders = Default::default();
    let mut any_found = false;
    for (i, k) in ["fo:border-top", "fo:border-bottom", "fo:border-left", "fo:border-right"].iter().enumerate() {
        if let Some(v) = p.attr(k).or(all) {
            any_found = true;
            let mut b = border(v);
            let pad = ["fo:padding-top", "fo:padding-bottom", "fo:padding-left", "fo:padding-right"][i];
            if let Some(b) = &mut b {
                super::borders::read(p.attr(&k.replacen("fo:", "ro:", 1)), b);
                b.space = p.attr(pad).or(p.attr("fo:padding")).and_then(length).unwrap_or(0.);
            }
            r[i] = Some(b);
        }
    }
    any_found.then_some(r)
}

fn is_svg(h: &str) -> bool {
    h.to_ascii_lowercase().ends_with(".svg") || h.to_ascii_lowercase().ends_with(".svm")
}
/// Extension from the first bytes.
pub fn extension(b: &[u8]) -> Option<&'static str> {
    Some(if b.starts_with(b"\x89PNG") {
        "png"
    } else if b.starts_with(&[0xFF, 0xD8]) {
        "jpeg"
    } else if b.starts_with(b"GIF8") {
        "gif"
    } else if b.starts_with(b"BM") {
        "bmp"
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        "tiff"
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        "webp"
    } else if b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
        "wmf"
    } else if b.get(40..44) == Some(b" EMF") {
        "emf"
    } else {
        let s = String::from_utf8_lossy(&b[..b.len().min(256)]);
        if s.contains("<svg") || s.trim_start().starts_with("<?xml") {
            "svg"
        } else {
            return None;
        }
    })
}

pub fn base64(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut n = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((acc >> n) as u8);
        }
    }
    Some(o)
}

/// A custom shape that is fontwork text drawn flat across the page: the watermarks of Word and
/// LibreOffice. Other fontwork is a shape with its text bent.
pub(super) fn is_watermark(e: &E) -> bool {
    let fontwork = e.child("draw:enhanced-geometry").is_some_and(|g| g.attr("draw:type").is_some_and(|t| t.starts_with("fontwork")) || g.attr("draw:text-path") == Some("true"));
    fontwork && e.attr("draw:name").is_some_and(|n| n.starts_with("PowerPlusWaterMarkObject"))
}

/// `fo:clip` as parts of the picture, which measures that much in points: left, top, right, bottom.
pub(crate) fn clip_of(c: &str, (w, h): (f64, f64)) -> Option<[f64; 4]> {
    let v: Vec<f64> = c.trim().strip_prefix("rect(")?.strip_suffix(')')?.split([',', ' ']).filter(|x| !x.trim().is_empty()).map(|x| length(x.trim()).unwrap_or(0.) as f64).collect();
    let [t, r, b, l] = v[..] else { return None };
    let part = |v: f64, all: f64| if all > 0. { (v / all).clamp(-1., 1.) } else { 0. };
    let v = [part(l, w), part(t, h), part(r, w), part(b, h)];
    // What only comes of rounding is not a crop; of a large picture, less is one.
    let least = if w.min(h) > 2000. { 1e-4 } else { 1e-3 };
    v.iter().any(|x| x.abs() > least).then_some(v)
}

/// Said of the pictures behind what is not a page: Word has none.
const BACKGROUNDS: &str = "Las imágenes de fondo de párrafos, tablas y cuadros no se ven, y se pierden al guardar.";
/// Of those that go back to an ODT.
const UNSEEN_BACKGROUNDS: &str = "Las imágenes de fondo de párrafos y tablas no se ven, pero se conservan al guardar en ODT.";
/// Whether a style has one.
fn has_picture_behind(s: &E) -> bool {
    let named = |i: &E| i.attr("xlink:href").is_some_and(|h| !h.is_empty()) || i.child("office:binary-data").is_some();
    s.is("style:style") && s.elems().any(|p| (!p.is("style:graphic-properties") || p.attr("draw:fill").is_none()) && p.child("style:background-image").is_some_and(named))
}

/// Whether some columns have a line between them.
/// The line between columns. LibreOffice draws it also when its style is `none` if it has a
/// width, as it writes for the documents of Word.
fn has_separator(c: &E) -> bool {
    c.child("style:column-sep").is_some_and(|l| l.attr("style:width").and_then(length).map_or(l.attr("style:style") != Some("none"), |w| w > 0.))
}

fn link_of(x: &E) -> Link {
    Link::new(crate::slides::links::file_from_odf(x.attr("xlink:href").unwrap_or("")), x.attr("office:title"), x.attr("office:target-frame-name"))
}
