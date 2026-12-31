//! DOCX to the neutral model.
use ooxml::contour::Contour;
use ooxml::light_sort::LightSort as _;
use super::dom::{self, E, H};
use super::marks::add_tabs;
use super::model::*;
use super::odt_read::extension;
use super::word_kept;
use ooxml::{Package, Relationships};
use std::collections::HashMap;
use std::sync::Arc;

mod shapes;
mod vml;
mod table_styles;

fn tw(s: &str) -> Option<f32> {
    ooxml::lengths::points(s, 20.).map(|v| v.clamp(-1e5, 1e5))
}
/// Of the size of letters, in half points.
fn half(s: &str) -> Option<f32> {
    ooxml::lengths::points(s, 2.)
}
fn emu(s: &str) -> Option<f32> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v / 12700.).clamp(-1e5, 1e5) as f32)
}
fn active(e: &E) -> bool {
    !matches!(e.attr("w:val"), Some("0" | "false" | "off" | "none"))
}
fn val<'a>(e: &'a E, n: &str) -> Option<&'a str> {
    e.child(n).and_then(|x| x.attr("w:val"))
}

struct OpenField {
    /// If its mark says that it does not change.
    locked: Option<String>,
    instr: String,
    result: bool,
    from: usize,
    kind: Option<Field>,
    link: bool,
    form: Option<super::model::Form>,
    /// All that it says, if ODF does not have part of it.
    more: Option<super::model::Form>,
}

struct L<'b, 'p> {
    /// Marks between two paragraphs, which go at the start of the next one.
    loose: Vec<Ins>,
    bullets: HashMap<String, (usize, (f32, f32))>,
    /// The whole file, for the reader of shapes.
    bytes: &'b [u8],
    shapes: Option<crate::slides::read_pptx::in_text::Shapes<'b>>,
    doc: Doc,
    q: Package,
    rels: Relationships,
    table_styles: HashMap<String, table_styles::TableStyle>,
    default_table: Option<String>,
    /// What each style says, for the text of the tables with one.
    said: HashMap<String, std::rc::Rc<(PropP, PropC)>>,
    /// Before Word 2013 the indent of a table is that of its text, not of its edge.
    indent_of_text: bool,
    /// The last tracked change of format, while text may go on with it.
    last_format: Option<FormatChange>,
    tables: usize,
    abstract_nums: HashMap<String, usize>,
    /// numId → list, changed start values and whether it has its own numbering.
    nums: HashMap<String, (usize, Vec<(u8, u32)>)>,
    /// The count that each list follows now, and the numberings that have opened theirs.
    last_inst: HashMap<usize, u32>,
    begun: std::collections::HashSet<String>,
    /// The levels of each numbering that have already been there, and its count.
    started: std::collections::HashSet<(String, u8)>,
    counts: HashMap<u32, [Option<u32>; 9]>,
    /// The numbering (`w:numId`) and the level that each paragraph style gives, its own or inherited.
    style_nums: HashMap<String, (String, u8)>,
    next_inst: u32,
    notes: HashMap<String, E>,
    endnotes: HashMap<String, E>,
    /// The one of the footnotes, until the width of the text is known.
    separator: Option<E>,
    notes_rels: Relationships,
    endnote_rels: Relationships,
    comments: HashMap<String, usize>,
    open_comments: std::collections::HashSet<String>,
    /// What it will go without.
    unsaid: super::unsaid::Unsaid,
    /// How each section numbers its lines, and whether it begins again in it.
    line_numbers: Vec<Option<(super::typography::LineNumbering, bool)>>,
    marks: HashMap<String, String>,
    media: HashMap<String, usize>,
    clearing: render::look::Clearing,
    charts: crate::chart::Budget,
    known_charts: ooxml::chart::modern::Known,
    objects: crate::objects::Objects,
    signatures: ooxml::signature_line::Pictures<usize>,
    vml_types: ooxml::vml::Types,
    diagrams: ooxml::smartart::Budget,
    /// Where the theme is, and its colours, read with the first chart.
    theme_path: Option<String>,
    /// The number of each drawing shape, by the one it has in the file, and how many there are.
    numbers: HashMap<u32, u32>,
    numbered: u32,
    /// That of the file of the next one.
    number: Option<u32>,
    /// Some line is glued to something.
    joined: bool,
    theme: Option<ooxml::theme::Theme>,
    theme_fonts: (Option<String>, Option<String>),
    fields: Vec<OpenField>,
    next_change: usize,
    headers: HashMap<String, Vec<Block>>,
    default_style: Option<String>,
    /// All the tab stops of each style.
    tabs: HashMap<String, Vec<Tab>>,
    /// The outline level that each style of paragraph gives, by its name and by its identifier.
    chapters: HashMap<String, Option<u8>>,
    text_width: f32,
    even_pages: bool,
    gutter_top: bool,
    /// The link of the text being read.
    in_link: Option<Link>,
    /// The alphabetical index being read: whether it has letter headings, and its blocks.
    index: Option<Index>,
    /// An index closed in the paragraph being read.
    closed_index: Option<Index>,
    /// For the formats without charts: they come as pictures.
    paint: Option<super::PaintChart<'p>>,
}

/// The page of a DOCX that does not say its margins: an inch, as Word and the editor give it.
fn word_page() -> Page {
    Page { margin: [72.; 4], header_dist: 36., footer_dist: 36., ..Page::default() }
}

pub fn read(b: &[u8]) -> Result<Doc, String> {
    read_painting(b, None)
}
pub fn read_painting(b: &[u8], paint: Option<super::PaintChart>) -> Result<Doc, String> {
    let mut q = Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let part = q.primary().map_err(|e| e.to_string())?;
    let root = dom::read(&q.part(&part).map_err(|e| e.to_string())?)?;
    let body = root.child("w:body").filter(|_| root.n == "w:document").ok_or("No es un documento de Word.")?;
    let rels = q.relationships(&part);
    let mut l = L {
        bytes: b,
        shapes: None,
        doc: Doc::default(),
        q,
        rels,
        table_styles: HashMap::new(),
        default_table: None,
        said: HashMap::new(),
        indent_of_text: true,
        last_format: None,
        tables: 0,
        bullets: HashMap::new(),
        abstract_nums: HashMap::new(),
        nums: HashMap::new(),
        last_inst: HashMap::new(),
        begun: Default::default(),
        started: Default::default(),
        counts: Default::default(),
        style_nums: Default::default(),
        next_inst: 1,
        notes: HashMap::new(),
        endnotes: HashMap::new(),
        separator: None,
        notes_rels: Default::default(),
        endnote_rels: Default::default(),
        comments: HashMap::new(),
        open_comments: Default::default(),
        line_numbers: vec![],
        unsaid: Default::default(),
        marks: HashMap::new(),
        media: HashMap::new(),
        clearing: Default::default(),
        charts: crate::chart::Budget::of_office(),
        known_charts: Default::default(),
        objects: Default::default(),
        signatures: Default::default(),
        vml_types: Default::default(),
        diagrams: Default::default(),
        theme_path: None,
        numbers: HashMap::new(),
        numbered: 0,
        number: None,
        joined: false,
        theme: None,
        theme_fonts: (None, None),
        fields: vec![],
        loose: vec![],
        next_change: 1,
        headers: HashMap::new(),
        default_style: None,
        tabs: HashMap::new(),
        chapters: HashMap::new(),
        text_width: 451.,
        even_pages: false,
        gutter_top: false,
        in_link: None,
        index: None,
        closed_index: None,
        paint,
    };
    l.prepare();
    l.unsaid.look(body);
    if let Some(s) = body.child("w:sectPr") {
        let p = l.basic_page(s);
        l.text_width = p.text_width().max(72.);
    }
    l.doc.note_line = l.separator.take().and_then(|s| super::references::docx_note_line(&s, l.text_width));
    // Of the first section that says something of its notes: elsewhere they are of the document.
    let notes = |s: &&E| s.child("w:footnotePr").or(s.child("w:endnotePr")).is_some();
    if let Some(s) = body.elems().filter_map(|c| if c.is("w:sectPr") { Some(c) } else { c.path(&["w:pPr", "w:sectPr"]) }).find(notes) {
        super::references::docx_note_numbers(s, &mut l.doc);
    }
    for (k, v) in [&mut l.notes, &mut l.endnotes].into_iter().enumerate() {
        l.doc.note_numbers[k].signs = super::references::docx_note_signs(v.values_mut());
    }
    let behind = l.rels.values().filter(|r| !r.external).filter_map(|r| Some((r.target.clone(), super::behind::is(&r.target)?.to_string())));
    for (part, name) in behind.take(super::behind::MOST).collect::<Vec<_>>() {
        if let Some(m) = l.medium_at(part) {
            l.doc.behind.push((name, m));
        }
    }
    let mut blocks = vec![];
    let mut headers: [Option<String>; 6] = Default::default();
    for c in body.elems() {
        l.in_body(c, &mut blocks, &mut headers);
    }
    blocks.extend(l.index.take().map(Block::Index));
    l.no_more(&mut blocks);
    let end = body.child("w:sectPr");
    let nothing = end.is_none() && blocks.is_empty() && !l.doc.sections.is_empty();
    let s = l.section(end, std::mem::take(&mut blocks), &mut headers);
    // The last paragraph may end a section with nothing after it: there is not one more.
    if !nothing {
        l.doc.sections.push(s);
    }
    super::typography::one_numbering(&mut l.doc, &l.line_numbers);
    let color = root.child("w:background").and_then(|b| b.attr("w:color")).filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    super::index_source::titles_back(&mut l.doc.sections);
    super::references::warn_uncited(&mut l.doc);
    super::index_source::warn_within(&mut l.doc);
    for s in &mut l.doc.sections {
        let own = s.page.background.take();
        s.page.background = color.map(|c| c.to_ascii_uppercase());
        // That of its own, while that of all is the one it had.
        if let Some((own, _)) = own.as_deref().and_then(|o| o.split_once(' ')).filter(|(_, all)| Some(*all) == s.page.background.as_deref()) {
            s.page.background = super::odt_read::hex(&format!("#{own}"));
        }
        super::typography::join_drop_caps(&mut s.blocks, &l.doc.styles, &l.doc.default_rp);
        let width = s.page.text_width().max(72.);
        let zones = [&mut s.page.header, &mut s.page.footer].into_iter().flat_map(|z| [z.normal.as_mut(), z.first_line.as_mut(), z.even_pages.as_mut()]).flatten();
        for v in std::iter::once(&mut s.blocks).chain(zones) {
            super::frames::join(v, &l.doc.styles, l.doc.default_rp.size.unwrap_or(10.), width);
        }
    }
    l.unsaid.say(&mut l.doc);
    if l.joined {
        let numbers = std::mem::take(&mut l.numbers);
        super::joints::settle(&mut l.doc, true, &|i| if i & shapes::RAW == 0 { Some(i) } else { numbers.get(&(i & !shapes::RAW)).copied() });
    }
    Ok(l.doc)
}

/// The end of a link, which is not there if it has nothing inside.
fn end_link(o: &mut Vec<Ins>) {
    if matches!(o.last(), Some(Ins::LinkStart(_))) {
        o.pop();
    } else {
        o.push(Ins::LinkEnd);
    }
}

impl L<'_, '_> {
    fn xml(&mut self, n: &str) -> Option<E> {
        let b = self.q.part(n).ok()?;
        dom::read(&b).ok()
    }
    fn of_kind(&self, t: &str) -> Option<String> {
        self.rels.values().find(|r| r.kind == t && !r.external).map(|r| r.target.clone())
    }

    /// Answers and resolved comments, which Word keeps in a part of their own.
    fn threads(&mut self, comments: &E) {
        let Some(ext) = self.of_kind("commentsExtended").and_then(|p| self.xml(&p)) else { return };
        let of: HashMap<&str, usize> = comments
            .children("w:comment")
            .filter_map(|c| Some((c.children("w:p").last()?.attr("w14:paraId")?, *self.comments.get(c.attr("w:id")?)?)))
            .collect();
        for x in ext.children("w15:commentEx") {
            let Some(&i) = x.attr("w15:paraId").and_then(|p| of.get(p)) else { continue };
            self.doc.comments[i].done = matches!(x.attr("w15:done"), Some("1" | "true"));
            self.doc.comments[i].parent = x.attr("w15:paraIdParent").and_then(|p| of.get(p)).copied().filter(|p| *p != i);
        }
    }

    fn merge_source(&mut self, s: &E) {
        let Some(m) = s.child("w:mailMerge") else { return };
        let Some(part) = self.of_kind("settings") else { return };
        let Some(id) = m.child("w:dataSource").and_then(|d| d.attr("r:id")) else { return };
        let Some(r) = self.q.relationships(&part).remove(id) else { return };
        // SELECT * FROM `Sheet1$`
        let sheet = val(m, "w:query").and_then(|q| q.split('`').nth(1)).map(|h| h.trim_end_matches('$').to_string()).unwrap_or_default();
        self.doc.merge_source = Some(MergeSource { url: r.target, sheet });
    }
    fn prepare(&mut self) {
        if let Some(t) = self.q.font_table(&self.rels) {
            let (fonts, told) = super::fonts::from_docx(&t);
            self.doc.fonts = fonts;
            told.iter().for_each(|s| self.doc.warn(s));
        }
        self.theme_path = self.of_kind("theme");
        if let Some(t) = self.theme_path.clone().and_then(|p| self.xml(&p)) {
            if let Some(n) = super::formulas::node(&t) {
                self.doc.theme = Some(ooxml::theme::Theme::read(&n).colors);
                self.doc.new_shapes = crate::slides::NewShapes::from_theme(&n);
            }
            let f = |k: &str| t.find(k).and_then(|x| x.child("a:latin")).and_then(|x| x.attr("typeface")).map(String::from);
            self.theme_fonts = (f("a:majorFont"), f("a:minorFont"));
        }
        // Without settings, as our new documents, it is the mode of the Word before 2013.
        (self.indent_of_text, self.doc.no_shrink) = (true, true);
        // Said or not, half an inch; LibreOffice takes an ODT that does not say it for 2 cm.
        self.doc.default_tab = Some(36.);
        if let Some(s) = self.of_kind("settings").and_then(|p| self.xml(&p)) {
            self.doc.word = WordKept::from_word(&word_kept::SETTINGS, &s);
            self.even_pages = s.child("w:evenAndOddHeaders").is_some_and(active);
            self.doc.mirrored = s.child("w:mirrorMargins").is_some_and(active);
            self.gutter_top = s.child("w:gutterAtTop").is_some_and(active);
            self.doc.recording = s.child("w:trackRevisions").is_some_and(active);
            self.doc.default_tab = val(&s, "w:defaultTabStop").and_then(tw).or(self.doc.default_tab);
            super::typography::docx_settings(&s, &mut self.doc);
            let compat = |k: &str| s.child("w:compat").and_then(|c| c.child(k)).is_some_and(active);
            self.doc.add_spacing = compat("w:doNotUseHTMLParagraphAutoSpacing");
            self.doc.no_expand_break = compat("w:doNotExpandShiftReturn");
            self.doc.grid_in_tables = compat("w:adjustLineHeightInTable");
            let setting = |k: &str| s.child("w:compat")?.children("w:compatSetting").find(|x| x.attr("w:name") == Some(k))?.attr("w:val")?.parse::<i32>().ok();
            self.indent_of_text = setting("compatibilityMode").is_none_or(|m| m < 15);
            // Our own files said it so before.
            self.doc.grid_in_tables |= setting(super::model::GRID_IN_TABLES) == Some(1);
            self.doc.no_shrink = setting("compatibilityMode").is_none_or(|m| m < 15) || setting("shrinkJustifiedSpaces") == Some(0);
            self.doc.rules = super::model::RULES.iter().map(|r| r.0).chain([super::model::NO_PRINTER]).filter_map(|k| Some((k, setting(k)? != 0))).collect();
            self.doc.endnotes_apart = setting("endnotesApart") == Some(1);
            super::references::docx_note_numbers(&s, &mut self.doc);
            self.merge_source(&s);
            self.doc.merge_database = s.attr("ro:database").map(|b| [b.to_string(), s.attr("ro:table").unwrap_or_default().to_string(), s.attr("ro:table-type").unwrap_or("table").to_string()]);
            if s.child("w:docVars").is_some() {
                self.doc.variables = self.of_kind("settings").and_then(|p| self.q.xml(&p).ok()).map(|n| ooxml::custom::variables(&n)).unwrap_or_default();
            }
            self.doc.protection = s.child("w:documentProtection").and_then(|p| ooxml::protection::Protection::read(&|k| p.attr(&format!("w:{k}"))));
        }
        let mut custom: Vec<String> = self.rels.values().filter(|r| r.kind == "customXml" && !r.external).map(|r| r.target.clone()).collect();
        custom.light_sort();
        let mut found = false;
        for p in custom.iter().take(200) {
            let x = self.q.xml(p).ok();
            if x.as_ref().is_none_or(|x| !x.is("Sources") && ooxml::custom::has_data(x)) {
                self.doc.warn("Los datos XML propios del documento (customXml) no se guardan en ODT.");
            }
            if let Some(x) = x.filter(|x| x.is("Sources") && !found) {
                found = true;
                self.doc.sources = ooxml::bibliography::read(&x);
                self.doc.citation_style = ooxml::bibliography::Style::of(x.attr("StyleName"), x.attr("SelectedStyle")).unwrap_or_default();
                self.doc.foreign_citations = ooxml::bibliography::foreign_style(x.attr("StyleName"), x.attr("SelectedStyle"));
            }
        }
        if let Some(n) = self.of_kind("numbering").and_then(|p| self.xml(&p)) {
            self.unsaid.numbering(&n);
            let own = self.of_kind("numbering").map(|p| self.q.relationships(&p)).unwrap_or_default();
            let document = std::mem::replace(&mut self.rels, own);
            self.picture_bullets(&n);
            self.rels = document;
            self.numbering(&n);
        }
        if let Some(s) = self.of_kind("styles").and_then(|p| self.xml(&p)) {
            self.unsaid.styles(&s);
            self.styles(&s);
        }
        self.settle_styles();
        if let Some(x) = self.of_kind("footnotes").and_then(|p| self.xml(&p)) {
            let separator = x.children("w:footnote").find(|n| n.attr("w:type") == Some("separator"));
            self.separator = separator.cloned();
            let s = separator.and_then(|n| n.path(&["w:p", "w:pPr", "w:spacing"]));
            self.doc.note_gap = s.filter(|s| s.attr("w:lineRule") == Some("exact")).and_then(|s| s.attr("w:line")).and_then(tw);
        }
        for (t, endnotes) in [("footnotes", false), ("endnotes", true)] {
            let Some(p) = self.of_kind(t) else { continue };
            let r = self.q.relationships(&p);
            let Some(x) = self.xml(&p) else { continue };
            super::separators::from_docx(&x, endnotes, &mut self.doc);
            let mut m = HashMap::new();
            for n in x.h.into_iter().filter_map(|h| if let H::E(e) = h { Some(e) } else { None }) {
                if n.attr("w:type").is_some_and(|t| t != "normal") {
                    continue;
                }
                if let Some(id) = n.attr("w:id") {
                    self.unsaid.look(&n);
                    m.insert(id.to_string(), n);
                }
            }
            if endnotes {
                (self.endnotes, self.endnote_rels) = (m, r);
            } else {
                (self.notes, self.notes_rels) = (m, r);
            }
        }
        if let Some(p) = self.of_kind("comments") {
            let r = self.q.relationships(&p);
            if let Some(x) = self.xml(&p) {
                let saved_ones = std::mem::replace(&mut self.rels, r);
                for c in x.children("w:comment") {
                    let k = Comment {
                        author: c.attr("w:author").unwrap_or("").into(),
                        initials: c.attr("w:initials").unwrap_or("").into(),
                        date: c.attr("w:date").unwrap_or("").trim_end_matches('Z').into(),
                        ..Default::default()
                    };
                    self.doc.comments.push(k);
                    let i = self.doc.comments.len() - 1;
                    let b = self.blocks(c);
                    self.doc.comments[i].blocks = b;
                    self.comments.insert(c.attr("w:id").unwrap_or("").to_string(), i);
                }
                self.rels = saved_ones;
                self.threads(&x);
                if let Some(x) = self.of_kind("commentsExtensible").and_then(|p| self.xml(&p)) {
                    self.unsaid.reactions(&x);
                }
            }
        }
        if self.of_kind("glossaryDocument").and_then(|p| self.xml(&p)).is_some_and(|g| super::unsaid::building_blocks(&g)) {
            self.doc.warn("Los bloques de texto guardados con el documento (Autotexto y elementos rápidos) no se guardan en ODT.");
        }
        self.doc.properties = ooxml::custom::read(&mut self.q);
        let core = self.q.relationships("").values().find(|r| r.kind == "core-properties").map(|r| r.target.clone());
        if let Some(c) = core.and_then(|p| self.xml(&p)) {
            super::properties::read_core(&c, &mut self.doc);
        }
        let app = self.q.relationships("").values().find(|r| r.kind == "extended-properties").map(|r| r.target.clone());
        if let Some(c) = app.and_then(|p| self.xml(&p)) {
            super::properties::read_app(&c, &mut self.doc);
        }
    }

    // ---------- Styles ----------

    fn styles(&mut self, s: &E) {
        if let Some(d) = s.child("w:docDefaults") {
            if let Some(r) = d.path(&["w:rPrDefault", "w:rPr"]) {
                self.doc.default_rp = self.rp_of(r).1;
            }
            if let Some(p) = d.path(&["w:pPrDefault", "w:pPr"]) {
                self.doc.default_pp = para_props_of(p);
            }
        }
        if self.doc.default_rp.size.is_none() {
            self.doc.default_rp.size = Some(10.);
        }
        for e in s.children("w:style") {
            let Some(id) = e.attr("w:styleId") else { continue };
            let kind = match e.attr("w:type") {
                Some("paragraph") => StyleKind::Paragraph,
                Some("character") => StyleKind::Character,
                Some("table") => {
                    self.table_style(id, e);
                    continue;
                }
                _ => continue,
            };
            if kind == StyleKind::Paragraph && e.attr("w:default").is_some_and(|d| d == "1" || d == "true") {
                self.default_style = Some(id.to_string());
            }
            let pp = e.child("w:pPr").map(para_props_of).unwrap_or_default();
            let list = e.path(&["w:pPr", "w:numPr"]).and_then(|n| {
                let num = val(n, "w:numId")?;
                if num == "0" {
                    return Some((NO_LIST, 0));
                }
                let (l, _) = self.nums.get(num)?;
                let level = val(n, "w:ilvl").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(8);
                self.style_nums.entry(id.to_string()).or_insert((num.to_string(), level));
                Some((*l, level))
            });
            let pc = e.child("w:rPr").map(|r| self.rp_of(r).1).unwrap_or_default();
            self.doc.styles.push(Style {
                id: id.to_string(),
                name: val(e, "w:name").unwrap_or(id).to_string(),
                kind,
                parent: val(e, "w:basedOn").map(String::from),
                next: val(e, "w:next").map(String::from),
                pp,
                pc,
                list,
                linked: val(e, "w:link").map(String::from),
                word: WordKept::from_word(&word_kept::STYLE, e),
            });
        }
    }

    /// The styles say all their tab stops, those they inherit included, and who gives a level is noted.
    fn settle_styles(&mut self) {
        add_tabs(&mut self.doc.default_pp.tabs, &[]);
        let base = self.doc.default_pp.tabs.clone().unwrap_or_default();
        let at: HashMap<String, usize> = self.doc.styles.iter().enumerate().rev().map(|(i, s)| (s.id.clone(), i)).collect();
        for i in 0..self.doc.styles.len() {
            // From the first of its ancestors that is not done yet.
            let mut chain = vec![i];
            while let Some(p) = self.doc.styles[chain[chain.len() - 1]].parent.as_ref().and_then(|p| at.get(p)).filter(|p| chain.len() < 40 && !chain.contains(p) && !self.tabs.contains_key(&self.doc.styles[**p].id)) {
                chain.push(*p);
            }
            for k in chain.into_iter().rev() {
                let s = &mut self.doc.styles[k];
                if self.tabs.contains_key(&s.id) {
                    continue;
                }
                let above = s.parent.as_ref().and_then(|p| self.tabs.get(p)).unwrap_or(&base);
                add_tabs(&mut s.pp.tabs, above);
                let all = s.pp.tabs.as_ref().unwrap_or(above).clone();
                self.tabs.insert(s.id.clone(), all);
            }
        }
        // Those that take their number from another style.
        let mut inherited = vec![];
        for s in self.doc.styles.iter().filter(|s| s.kind == StyleKind::Paragraph) {
            let (mut x, mut depth) = (s, 0);
            while let Some(p) = x.parent.as_ref().and_then(|p| at.get(p)).filter(|_| x.list.is_none() && depth < 40) {
                (x, depth) = (&self.doc.styles[*p], depth + 1);
            }
            if let Some(n) = self.style_nums.get(&x.id).filter(|_| depth > 0 && x.list.is_some_and(|l| l.0 != NO_LIST)) {
                inherited.push((s.id.clone(), n.clone()));
            }
        }
        self.style_nums.extend(inherited);
        let levels = self.doc.outlines();
        for s in self.doc.styles.iter().rev().filter(|s| s.kind == StyleKind::Paragraph) {
            for k in [&s.id, &s.name] {
                self.chapters.insert(k.to_ascii_lowercase(), levels.get(&s.id).copied());
            }
        }
    }
    /// The kind of a field, also of those that name a style of the document.
    fn kind(&self, instr: &str) -> Option<Field> {
        let found = field_kind(instr);
        if found.is_some() || !instr.trim_start().get(..8).is_some_and(|k| k.eq_ignore_ascii_case("STYLEREF")) {
            return found;
        }
        let w = ooxml::word_fields::words(instr);
        if w.iter().skip(2).any(|x| x.starts_with('\\') && x != "\\*") {
            return None;
        }
        let name = w.get(1)?;
        let named = |n: &str| self.chapters.get(&n.to_ascii_lowercase()).copied();
        // Word writes the names in the language of its menus.
        named(name).or_else(|| named(&format!("heading {}", name.rsplit(' ').next()?.parse::<u8>().ok()?)))?.map(Field::Chapter)
    }

    fn font(&self, r: &E, k: &str, theme: &str) -> Option<String> {
        if let Some(t) = r.attr(theme) {
            let known = if t.starts_with("major") { &self.theme_fonts.0 } else { &self.theme_fonts.1 };
            // A document without a theme: the name written beside it.
            if known.is_some() {
                return known.clone();
            }
        }
        r.attr(k).filter(|f| !f.is_empty()).map(String::from)
    }
    fn rp_of(&self, r: &E) -> (Option<String>, PropC) {
        let mut c = PropC::default();
        let mut style = None;
        for x in r.elems() {
            match x.n.as_str() {
                "w:rStyle" => style = x.attr("w:val").map(String::from),
                "ro:odf" => c.kept = x.attr("l").map(|v| Kept::from_word(super::kept::LETTERS, v)).unwrap_or_default(),
                "w:rFonts" => {
                    c.font = self.font(x, "w:ascii", "w:asciiTheme").or_else(|| self.font(x, "w:hAnsi", "w:hAnsiTheme"));
                    c.font_east_asia = self.font(x, "w:eastAsia", "w:eastAsiaTheme");
                    c.font_complex = self.font(x, "w:cs", "w:cstheme");
                    super::letter_features::from_name(&mut c);
                }
                "w:b" => c.bold = Some(active(x)),
                "w:i" => c.italic = Some(active(x)),
                "w:bCs" => c.bold_complex = Some(active(x)),
                "w:iCs" => c.italic_complex = Some(active(x)),
                "w:szCs" => c.size_complex = x.attr("w:val").and_then(half).map(|v| v.clamp(1., 1638.)),
                "w:caps" => c.caps = Some(active(x)),
                "w:smallCaps" => c.small_caps = Some(active(x)),
                "w:strike" => c.strike = Some(active(x) as u8),
                "w:dstrike" if active(x) => c.strike = Some(2),
                "w:vanish" => c.hidden = Some(active(x)),
                "w:outline" => c.shape_outline = Some(active(x)),
                "w:shadow" => c.shadow = Some(active(x)),
                "w:emboss" | "w:imprint" => {
                    let kind = if x.is("w:emboss") { Relief::Raised } else { Relief::Sunken };
                    if active(x) {
                        c.relief = Some(kind);
                    } else {
                        c.relief.get_or_insert(Relief::No);
                    }
                }
                "w:em" => c.emphasis = x.attr("w:val").and_then(super::looks::word_emphasis),
                "w:bdr" => c.border = Some(border_of(x)),
                "w:color" => {
                    c.color = x.attr("w:val").map(|v| if v == "auto" { "auto".into() } else { v.to_ascii_uppercase() }).filter(|v| v == "auto" || v.len() == 6);
                    c.color_theme = c.color.as_ref().filter(|v| *v != "auto").and_then(|_| ooxml::theme::picked::from_wml(x.attr("w:themeColor")?, x.attr("w:themeTint"), x.attr("w:themeShade"))).map(|m| (m >> 24) as u8);
                }
                "w:sz" => c.size = x.attr("w:val").and_then(half).map(|v| v.clamp(1., 1638.)),
                "w:highlight" => {
                    c.highlight = match x.attr("w:val") {
                        Some("none") => Some("transparent".into()),
                        Some(n) => super::docx_write::highlight_by_name(n).map(String::from),
                        None => None,
                    }
                }
                // Without colour, that of its style is not seen either.
                "w:shd" if c.highlight.as_deref().is_none_or(|h| h == "transparent") => c.highlight = Some(table_styles::shade(x).unwrap_or_else(|| "transparent".into())),
                "w:position" => c.raise = x.attr("w:val").and_then(half),
                "w:u" => {
                    c.underline_color = x.attr("w:color").filter(|f| f.len() == 6 || *f == "auto").map(|f| if f == "auto" { f.to_string() } else { f.to_ascii_uppercase() });
                    c.underline = Some(super::looks::word_underline(x.attr("w:val").unwrap_or("single")))
                }
                "ro:overline" => {
                    c.overline = Some(super::looks::word_underline(x.attr("w:val").unwrap_or("single")));
                    c.overline_color = x.attr("w:color").filter(|f| f.len() == 6).map(|f| f.to_ascii_uppercase());
                }
                "w:vertAlign" => {
                    c.vertical = Some(match x.attr("w:val") {
                        Some("superscript") => Vert::Super,
                        Some("subscript") => Vert::Sub,
                        _ => Vert::Normal,
                    })
                }
                "w:spacing" => c.char_spacing = x.attr("w:val").and_then(tw),
                "w:kern" => c.kern = x.attr("w:val").and_then(half).map(|v| v > 0.),
                "w:w" => c.scale = x.attr("w:val").and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).filter(|v| *v > 0.).map(|v| (v.round() as u16).clamp(1, 600)),
                "w:noProof" if !matches!(x.attr("w:val"), Some("0" | "false" | "off")) => c.lang = Some(NOT_CHECKED.into()),
                "w:lang" => {
                    if c.lang.as_deref() != Some(NOT_CHECKED) {
                        c.lang = x.attr("w:val").map(String::from);
                    }
                    c.lang_complex = x.attr("w:bidi").map(String::from);
                }
                "w14:textFill" => {
                    let (v, color) = super::letter_features::fill(x);
                    c.opacity = Some(v);
                    if color.is_some() {
                        (c.color, c.color_theme) = (color, None);
                    }
                }
                "w:eastAsianLayout" => c.turn = Some(super::letter_features::turned(x)),
                _ if super::letter_features::read(x, &mut c.features) => {}
                _ => {}
            }
        }
        c.word = WordKept::from_word(&word_kept::LETTERS, r);
        (style, c)
    }

    // ---------- Numbering ----------

    fn level(&self, lv: Option<&E>, k: u8) -> Level {
        let mut v = Level { text: format!("%{}.", k + 1), left: 36. * (k + 1) as f32, ..Default::default() };
        if let Some(lv) = lv {
            v.start = val(lv, "w:start").and_then(|s| s.parse().ok()).unwrap_or(1);
            let zeros = lv.path(&["mc:AlternateContent", "mc:Choice", "w:numFmt"]).or(lv.child("w:numFmt")).and_then(|f| f.attr("w:format")).filter(|f| ooxml::word_fields::zeros(f).is_some());
            v.format = NumFormat::from_word(zeros.or_else(|| lv.child("w:numFmt").or_else(|| lv.path(&["mc:AlternateContent", "mc:Fallback", "w:numFmt"])).and_then(|f| f.attr("w:val"))).unwrap_or("decimal"));
            v.text = val(lv, "w:lvlText").unwrap_or("").to_string();
            if v.format == NumFormat::Bullet {
                // The circle of Word is an o of Courier New: RTF keeps it as it is.
                if self.paint.is_none() || v.text != "o" {
                    let font = lv.path(&["w:rPr", "w:rFonts"]).and_then(|f| f.attr("w:ascii").or(f.attr("w:hAnsi")));
                    v.text = bullet(&v.text, font.unwrap_or(""));
                }
            }
            v.continues = match val(lv, "w:suff") {
                Some("space") => Continue::Space,
                Some("nothing") => Continue::Nothing,
                _ => Continue::Tab,
            };
            v.word = WordKept::from_word(&word_kept::LEVEL, lv);
            v.picture = val(lv, "w:lvlPicBulletId").and_then(|i| self.bullets.get(i)).copied();
            v.align = match val(lv, "w:lvlJc") {
                Some("center") => Align::Center,
                Some("right" | "end") => Align::Right,
                _ => Align::Left,
            };
            if let Some(p) = lv.child("w:pPr") {
                let pp = para_props_of(p);
                v.left = pp.left.unwrap_or(0.);
                v.indent = -pp.first_line.unwrap_or(0.);
                v.tab = p.path(&["w:tabs"]).and_then(|t| t.children("w:tab").find(|x| x.attr("w:val") == Some("num"))).and_then(|t| t.attr("w:pos")).and_then(tw);
            }
            if let Some(r) = lv.child("w:rPr") {
                v.pc = self.rp_of(r).1;
                if v.format == NumFormat::Bullet && v.text != "o" {
                    v.pc.font = None;
                }
            }
        }
        v
    }
    /// The pictures that the bullets of the lists may be.
    fn picture_bullets(&mut self, n: &E) {
        for b in n.children("w:numPicBullet").take(1000) {
            let Some(id) = b.attr("w:numPicBulletId") else { continue };
            let shape = b.find("v:imagedata").and_then(|i| i.attr("r:id")).or_else(|| b.find("a:blip").and_then(|b| b.attr("r:embed").or(b.attr("r:link"))));
            let Some(m) = shape.and_then(|r| self.middle(r)) else { continue };
            let of = |s: &str, k: &str| s.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).and_then(|x| super::model::length(x.1.trim()));
            let size = b.find("v:shape").and_then(|s| s.attr("style")).and_then(|s| of(s, "width").zip(of(s, "height")));
            let size = size.or_else(|| b.find("wp:extent").and_then(|e| e.attr("cx").and_then(emu).zip(e.attr("cy").and_then(emu))));
            let size = size.filter(|(w, h)| (1.0..=500.).contains(w) && (1.0..=500.).contains(h)).unwrap_or((9., 9.));
            self.bullets.insert(id.to_string(), (m, size));
        }
    }
    fn numbering(&mut self, n: &E) {
        for a in n.children("w:abstractNum") {
            let Some(id) = a.attr("w:abstractNumId") else { continue };
            let mut levels = vec![];
            for k in 0..9u8 {
                let lv = a.children("w:lvl").find(|x| x.attr("w:ilvl").and_then(|v| v.parse::<u8>().ok()) == Some(k));
                levels.push(self.level(lv, k));
            }
            self.doc.lists.push(List { name: val(a, "w:name").filter(|n| n.len() <= 200).map(String::from), levels });
            self.abstract_nums.insert(id.to_string(), self.doc.lists.len() - 1);
        }
        let mut copies = 0;
        for x in n.children("w:num") {
            let (Some(id), Some(a)) = (x.attr("w:numId"), val(x, "w:abstractNumId")) else { continue };
            let Some(mut l) = self.abstract_nums.get(a).copied() else { continue };
            // One that changes some level is another list, up to a number of them: each is a copy.
            let own: Vec<(u8, Level)> = x.children("w:lvlOverride").filter_map(|o| Some((o.attr("w:ilvl")?.parse().ok().filter(|k| *k < 9)?, o.child("w:lvl")?))).map(|(k, lv)| (k, self.level(Some(lv), k))).collect();
            let changed = own.iter().any(|(k, v)| self.doc.lists[l].levels.get(*k as usize) != Some(v));
            if changed && copies < MAX_OWN_LISTS {
                copies += 1;
                let mut levels = self.doc.lists[l].levels.clone();
                own.into_iter().for_each(|(k, v)| levels[k as usize] = v);
                self.doc.lists.push(List { name: None, levels });
                l = self.doc.lists.len() - 1;
            }
            let changes = x
                .children("w:lvlOverride")
                .filter_map(|o| Some((o.attr("w:ilvl")?.parse::<u8>().ok()?, val(o, "w:startOverride")?.parse::<u32>().ok()?)))
                .collect();
            self.nums.insert(id.to_string(), (l, changes));
        }
    }

    fn in_list(&mut self, num: &str, level: u8) -> Option<ListRef> {
        let (list, changes) = self.nums.get(num)?.clone();
        let level = level.min(8);
        // Numbers with the same abstract format are one count, that all go on with. One that starts
        // over opens another, and those that come next follow that one.
        // While there is nothing of its first level, the deeper ones that were being counted go on.
        let goes_on = !changes.iter().any(|c| c.0 == level) && self.last_inst.get(&list).and_then(|i| self.counts.get(i)).is_some_and(|c| c[..=level as usize].iter().skip(1).any(|n| n.is_some()));
        let fresh = !goes_on && changes.iter().any(|c| c.0 == 0) && self.begun.insert(num.to_string());
        let inst = match self.last_inst.get(&list) {
            Some(i) if !fresh => *i,
            _ => {
                self.next_inst += 1;
                self.last_inst.insert(list, self.next_inst);
                self.next_inst
            }
        };
        // Each level begins at its number the first time that it is there. It is only said where ODF
        // would count another: one before, deeper, takes also the first number of those it skips.
        let l = level as usize;
        let start = |k: usize| self.doc.lists[list].levels.get(k).map_or(1, |n| n.start);
        let c = self.counts.entry(inst).or_default();
        let next = c[l].map_or(start(l), |n: u32| n.saturating_add(1));
        let own = changes.iter().find(|c| c.0 == level).map(|c| c.1).filter(|_| self.started.insert((num.to_string(), level)));
        let restart = own.filter(|v| *v != next);
        c[l] = Some(restart.unwrap_or(next));
        c[l + 1..].fill(None);
        for (k, x) in c[..l].iter_mut().enumerate() {
            *x = x.or(Some(start(k)));
        }
        Some(ListRef { list, instance: inst, level, restart, unnumbered: false })
    }

    // ---------- Sections ----------

    fn basic_page(&mut self, s: &E) -> Page {
        let mut p = word_page();
        if let Some(g) = s.child("w:pgSz") {
            p.width = g.attr("w:w").and_then(tw).unwrap_or(612.).clamp(36., 5000.);
            p.height = g.attr("w:h").and_then(tw).unwrap_or(792.).clamp(36., 5000.);
            p.horizontal = g.attr("w:orient") == Some("landscape");
        }
        if let Some(m) = s.child("w:pgMar") {
            let v = |k: &str, d: f32| m.attr(k).and_then(tw).map(f32::abs).unwrap_or(d);
            p.margin = [v("w:top", 72.), v("w:right", 72.), v("w:bottom", 72.), v("w:left", 72.)];
            p.exact = ["w:top", "w:bottom"].map(|k| m.attr(k).and_then(tw).is_some_and(|v| v < 0.));
            p.header_dist = v("w:header", 36.);
            p.footer_dist = v("w:footer", 36.);
            p.gutter = v("w:gutter", 0.).min(p.width / 2.);
            // ODF has it only on the side.
            if self.gutter_top {
                p.margin[0] += std::mem::take(&mut p.gutter);
            }
        }
        if let Some(c) = s.child("w:cols") {
            p.columns = c.attr("w:num").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 16);
            p.column_gap = c.attr("w:space").and_then(tw).unwrap_or(36.);
            p.col_separator = matches!(c.attr("w:sep"), Some("1" | "true" | "on"));
        }
        p.rtl = s.child("w:bidi").is_some_and(active);
        if let Some(g) = s.child("w:docGrid").filter(|g| matches!(g.attr("w:type"), Some("lines" | "linesAndChars" | "snapToChars"))) {
            p.grid = g.attr("w:linePitch").and_then(tw).filter(|v| GRID.contains(v)).unwrap_or(0.);
        }
        p.layout = super::page_layout::Layout::from_word(s);
        if s.attr("ro:first").is_some() {
            p.first = super::page_layout::First::from_word(s).map(std::sync::Arc::new);
            p.layout = p.layout.filter(|_| p.first.is_some());
        }
        p.word = WordKept::from_word(&word_kept::SECTION, s);
        // Until the one of the document is known.
        p.background = s.attr("ro:fill").filter(|f| f.len() < 20).map(String::from);
        p.style_name = s.attr("ro:page").and_then(super::model::page_style_name);
        p.page_num_start = s.child("w:pgNumType").and_then(|n| n.attr("w:start")).and_then(|v| v.parse().ok());
        p.page_num_format = s.child("w:pgNumType").and_then(|n| n.attr("w:fmt")).filter(|f| super::looks::odf_number(f).is_some_and(|x| x != "1" && !x.is_empty())).map(String::from);
        if let Some(b) = s.child("w:pgBorders") {
            let v = table_borders(b);
            if matches!(b.attr("w:display"), Some("firstPage" | "notFirstPage")) && v.iter().flatten().flatten().next().is_some() {
                self.doc.warn(super::unsaid::SOME_PAGES);
            }
            let from_page = b.attr("w:offsetFrom") == Some("page");
            // Top, bottom, left, right, and the margin on that side.
            for (k, m) in [(0, p.margin[0]), (1, p.margin[2]), (2, p.margin[3]), (3, p.margin[1])] {
                if let Some(Some(mut l)) = v[k].clone() {
                    if from_page {
                        l.space = (m - l.space - l.whole()).max(0.);
                    }
                    p.borders[k] = Some(l);
                }
            }
        }
        p
    }

    fn header(&mut self, rid: &Option<String>) -> Option<Vec<Block>> {
        let r = self.rels.get(rid.as_deref()?)?.target.clone();
        if let Some(b) = self.headers.get(&r) {
            return Some(b.clone());
        }
        let x = self.xml(&r)?;
        self.unsaid.look(&x);
        let new_items = self.q.relationships(&r);
        let saved_ones = std::mem::replace(&mut self.rels, new_items);
        // Its lists count by themselves, and those of the text go on as if they were not there.
        let count = (std::mem::take(&mut self.last_inst), std::mem::take(&mut self.begun), std::mem::take(&mut self.started), std::mem::take(&mut self.counts));
        let b = self.blocks(&x);
        (self.last_inst, self.begun, self.started, self.counts) = count;
        self.rels = saved_ones;
        self.headers.insert(r, b.clone());
        Some(b)
    }

    fn section(&mut self, s: Option<&E>, blocks: Vec<Block>, headers: &mut [Option<String>; 6]) -> Section {
        let Some(s) = s else {
            self.line_numbers.push(None);
            return Section { page: word_page(), continuous: false, blocks, line: false };
        };
        let mut p = self.basic_page(s);
        super::typography::docx_section(s, &mut p, &mut self.doc);
        self.line_numbers.push(super::typography::docx_numbering(s));
        if val(s, "w:vAlign").is_some_and(|v| v != "top") {
            self.doc.warn(super::unsaid::UPRIGHT);
        }
        // Whatever is not specified is inherited from the previous section.
        for x in s.elems() {
            let footer = x.is("w:footerReference");
            if !footer && !x.is("w:headerReference") {
                continue;
            }
            let k = match x.attr("w:type") {
                Some("first") => 1,
                Some("even") => 2,
                _ => 0,
            } + if footer { 3 } else { 0 };
            headers[k] = x.attr("r:id").map(String::from);
        }
        let first_line = s.child("w:titlePg").is_some_and(active);
        let even_pages = self.even_pages;
        for footer in [false, true] {
            let o = if footer { 3 } else { 0 };
            let normal = self.header(&headers[o].clone());
            let c = HeaderSet {
                first_line: if first_line { Some(self.header(&headers[o + 1].clone()).unwrap_or_default()) } else { None },
                even_pages: if even_pages { Some(self.header(&headers[o + 2].clone()).unwrap_or_default()) } else { None },
                normal,
            };
            let mut c = c;
            if let Some(b) = s.attr("ro:borrowed") {
                super::page_layout::give_back(b, if footer { "f" } else { "h" }, &mut c);
            }
            if footer {
                p.footer = c;
            } else {
                p.header = c;
            }
        }
        // Only if it is seen: with one that fits in its margin all is the same.
        let over = |k: usize, c: &HeaderSet, room: f32| p.exact[k] && [&c.normal, &c.first_line, &c.even_pages].into_iter().flatten().any(|b| super::header_height::of(&self.doc, b, p.text_width()) > room + 1.);
        if over(0, &p.header, p.margin[0] - p.header_dist) || over(1, &p.footer, p.margin[2] - p.footer_dist) {
            self.doc.warn(super::unsaid::OVER);
        }
        let continuous = val(s, "w:type") == Some("continuous");
        if s.child("w:sectPrChange").is_some() {
            self.doc.warn(FORMAT_CHANGES);
        }
        p.side = match val(s, "w:type") {
            Some("oddPage") => Some(true),
            Some("evenPage") => Some(false),
            _ => None,
        };
        Section { page: p, continuous, blocks, line: false }
    }

    // ---------- Body ----------

    fn in_body(&mut self, c: &E, blocks: &mut Vec<Block>, headers: &mut [Option<String>; 6]) {
        match c.n.as_str() {
            "w:p" if super::table_gaps::take(c, blocks) => {}
            "w:p" => {
                let was = self.index.is_some();
                self.closed_index = None;
                let p = self.paragraph(c);
                let closed = self.closed_index.take();
                let s = c.path(&["w:pPr", "w:sectPr"]);
                // The paragraphs of an index field, from the one that opens it to the one that closes it.
                let open = self.fields.iter().find_map(|f| Some(Index { locked: is_locked(f.locked.as_deref()), ..super::references::word_index(&f.instr)? }));
                if was || open.is_some() || closed.is_some() {
                    let closes = open.is_none() || s.is_some();
                    self.index.get_or_insert(open.or(closed).unwrap_or_default()).blocks.push(Block::P(p));
                    if closes {
                        blocks.extend(self.index.take().map(Block::Index));
                    }
                    if let Some(s) = s {
                        let s = self.section(Some(s), std::mem::take(blocks), headers);
                        self.doc.sections.push(s);
                    }
                    return;
                }
                // Word needs a paragraph to close the section after a table or a named section; that one is not visible.
                let only_closer = s.is_some() && p.ins.is_empty() && match blocks.last() {
                    // One with text around it hangs from the next paragraph.
                    Some(Block::T(t)) => t.float.is_none(),
                    Some(Block::Close(_)) => super::named_sections::any_visible(&*blocks),
                    // Word leaves an empty line after an index: only that written here is not one.
                    Some(Block::Index(_)) => c.attr("ro:end").is_some(),
                    b => p.only_ends(b),
                };
                let line = only_closer && matches!(&blocks[..], [.., Block::T(t), Block::P(q)] if t.float.is_some() && q.ins.is_empty());
                if !only_closer {
                    blocks.push(Block::P(p));
                }
                if let Some(s) = s {
                    let mut s = self.section(Some(s), std::mem::take(blocks), headers);
                    s.line = line;
                    self.doc.sections.push(s);
                }
            }
            "w:sdt" if self.index.is_none() && super::named_sections::from_sdt(c).is_some() => {
                let s = super::named_sections::from_sdt(c).unwrap_or_default();
                let Some(x) = c.child("w:sdtContent") else { return };
                let (name, hidden) = (s.name.clone(), s.hidden);
                if !super::named_sections::goes_on(self.doc.sections.last_mut(), blocks, &s) {
                    blocks.push(Block::Open(Box::new(s)));
                }
                let before;
                let x = if hidden {
                    before = super::named_sections::shown(x);
                    &before
                } else {
                    x
                };
                for y in x.elems() {
                    self.in_body(y, blocks, headers);
                }
                blocks.extend(self.index.take().map(Block::Index));
                blocks.push(Block::Close(name));
            }
            "w:sdt" if self.index.is_none() && super::index_source::other(c).is_some() => {
                let Some((mut i, titles)) = super::index_source::other(c) else { return };
                let (from, sections) = (blocks.len(), self.doc.sections.len());
                for y in c.child("w:sdtContent").into_iter().flat_map(|x| x.elems()) {
                    self.in_body(y, blocks, headers);
                }
                // With a section or another index in it, it is what it shows.
                if self.doc.sections.len() == sections && self.index.is_none() && blocks[from..].iter().all(|b| matches!(b, Block::P(_) | Block::T(_))) {
                    i.title = blocks.drain(from..).collect();
                    i.blocks = i.title.split_off(titles.min(i.title.len()));
                    blocks.push(Block::Index(i));
                }
            }
            "w:sdt" | "w:customXml" => {
                let gallery = c.child("w:sdtPr").and_then(|p| p.child("w:docPartObj")).and_then(|p| val(p, "w:docPartGallery"));
                if let (Some(x), true) = (c.child("w:sdtContent"), gallery.is_some_and(|g| super::references::GALLERIES.contains(&g))) {
                    // What goes before the index, in its control, is its title.
                    // LibreOffice puts several of them in the same control.
                    let mut from = blocks.len();
                    let mut sections = self.doc.sections.len();
                    let part = c.child("w:sdtPr").and_then(|p| p.child("w:docPartObj"));
                    let mut source = part.and_then(super::index_source::Source::from_word);
                    for y in x.elems() {
                        self.in_body(y, blocks, headers);
                        if self.doc.sections.len() != sections {
                            sections = self.doc.sections.len();
                            from = blocks.len();
                        } else if let (true, Some(Block::Index(_))) = (blocks.len() > from, blocks.last()) {
                            let title: Vec<Block> = blocks.drain(from..blocks.len() - 1).collect();
                            if let Some(Block::Index(i)) = blocks.last_mut() {
                                i.title = title;
                                if let Some(c) = part {
                                    super::index_source::read_entry(c, i);
                                }
                                if let Some(s) = source.take() {
                                    i.source = Some(s);
                                    i.before = part.and_then(super::index_source::before);
                                }
                            }
                            from = blocks.len();
                        }
                    }
                } else if let Some(x) = c.child("w:sdtContent").or(if c.is("w:customXml") { Some(c) } else { None }) {
                    let (from, sections) = (blocks.len(), self.doc.sections.len());
                    for y in x.elems() {
                        self.in_body(y, blocks, headers);
                    }
                    if c.is("w:sdt") && sections == self.doc.sections.len() && self.index.is_none() {
                        self.controlled(c, blocks.get_mut(from..).unwrap_or_default());
                    }
                }
            }
            _ => {
                let b = self.block(c);
                match &mut self.index {
                    Some(x) => x.blocks.extend(b),
                    None => blocks.extend(b),
                }
            }
        }
    }

    /// A part that may be changed while the rest is protected: there is no such thing in ODT.
    fn open_zone(&mut self) {
        if self.doc.protection.is_some() {
            self.doc.warn("Las zonas que se pueden cambiar de un documento protegido no se guardan en ODT: queda protegido entero.");
        }
    }
    /// A mark that is not in any paragraph.
    fn between(&mut self, c: &E) {
        let mut v = vec![];
        self.inline(&E { h: vec![H::E(c.clone())], ..Default::default() }, &mut v);
        self.loose.append(&mut v);
    }
    /// The marks that wait and have no next paragraph go in the last one.
    fn no_more(&mut self, v: &mut [Block]) {
        if let Some(Block::P(p)) = v.last_mut().filter(|_| !self.loose.is_empty()) {
            p.ins.append(&mut self.loose);
        }
    }
    /// The control `c` around some blocks: around the text of the only one, if it is a paragraph.
    fn controlled(&mut self, c: &E, v: &mut [Block]) {
        let Some(f) = super::forms::from_sdt(c) else {
            if c.child("w:sdtPr").is_some_and(|p| p.child("w15:repeatingSection").is_some()) {
                self.doc.warn(CONTROLS);
            }
            return;
        };
        match v {
            [Block::P(p)] => {
                p.ins.insert(0, Ins::FormStart(Box::new(f)));
                p.ins.push(Ins::FormEnd);
            }
            _ => self.doc.warn(CONTROLS),
        }
    }
    fn blocks(&mut self, e: &E) -> Vec<Block> {
        let mut v = vec![];
        for c in e.elems() {
            if !super::table_gaps::take(c, &mut v) {
                v.extend(self.block(c));
            }
        }
        self.no_more(&mut v);
        v
    }
    fn block(&mut self, c: &E) -> Vec<Block> {
        match c.n.as_str() {
            "w:p" => vec![Block::P(self.paragraph(c))],
            "w:tbl" => {
                self.tables += 1;
                let t = self.table(c);
                self.tables -= 1;
                vec![Block::T(t)]
            }
            "w:sdt" => {
                let Some(x) = c.child("w:sdtContent") else { return vec![] };
                let Some(s) = super::named_sections::from_sdt(c) else {
                    let mut v = self.blocks(x);
                    self.controlled(c, &mut v);
                    return v;
                };
                let name = s.name.clone();
                let inside = if s.hidden { self.blocks(&super::named_sections::shown(x)) } else { self.blocks(x) };
                std::iter::once(Block::Open(Box::new(s))).chain(inside).chain([Block::Close(name)]).collect()
            }
            "w:customXml" => self.blocks(c),
            "w:bookmarkStart" | "w:bookmarkEnd" | "w:commentRangeStart" | "w:commentRangeEnd" => {
                self.between(c);
                vec![]
            }
            "w:permStart" => {
                self.open_zone();
                vec![]
            }
            "w:altChunk" => {
                self.doc.warn("Hay contenido incrustado de otro formato que no se ve.");
                vec![]
            }
            _ => vec![],
        }
    }

    fn paragraph(&mut self, p: &E) -> Paragraph {
        let mut r = Paragraph::default();
        if let Some(pr) = p.child("w:pPr") {
            r.style = val(pr, "w:pStyle").map(String::from);
            r.pp = para_props_of(pr);
            if let Some(n) = pr.child("w:numPr") {
                let level = val(n, "w:ilvl").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(8);
                r.list = match val(n, "w:numId") {
                    Some("0") => Some(ListRef { list: NO_LIST, instance: 0, level: 0, restart: None, unnumbered: true }),
                    Some(num) => self.in_list(num, level),
                    // The numbering set by the style is left in the style.
                    None => None,
                };
            }
            if let Some(m) = pr.child("w:rPr") {
                r.pc = self.rp_of(m).1;
                r.mark = mark_in(m, ["w:del", "w:moveFrom"], ["w:ins", "w:moveTo"]);
                if m.child("w:rPrChange").is_some() {
                    self.doc.warn(FORMAT_CHANGES);
                }
            }
            if let Some(x) = pr.child("w:pPrChange") {
                r.before = Some(self.paragraph_change(x));
            }
        }
        self.last_format = None;
        if r.style.is_none() {
            r.style = self.default_style.clone();
        }
        if r.list.is_none() {
            if let Some((num, level)) = r.style.as_ref().and_then(|s| self.style_nums.get(s)).cloned() {
                r.counted = self.in_list(&num, level);
            }
        }
        if r.pp.tabs.is_some() {
            let of_style = r.style.as_ref().and_then(|s| self.tabs.get(s)).or(self.doc.default_pp.tabs.as_ref());
            add_tabs(&mut r.pp.tabs, of_style.map_or(&[], |t| t));
        }
        let mut ins = std::mem::take(&mut self.loose);
        self.inline(p, &mut ins);
        r.ins = super::changes::flat(ins, &[]);
        super::formulas::align(p, &mut r);
        // A field that goes on in the next paragraph stays as its text.
        let mut cut = false;
        for f in self.fields.iter_mut() {
            f.kind = None;
            f.more = None;
            if matches!(&f.form, Some(Form { kind: FormKind::Field(_), .. })) {
                (f.form, cut) = (None, true);
            }
        }
        if cut {
            self.doc.warn(FIELDS);
            let mut ends = 0usize;
            let mut k = r.ins.len();
            while k > 0 {
                k -= 1;
                match &r.ins[k] {
                    Ins::FormEnd => ends += 1,
                    Ins::FormStart(_) if ends > 0 => ends -= 1,
                    Ins::FormStart(f) if matches!(f.kind, FormKind::Field(_)) => {
                        r.ins.remove(k);
                    }
                    _ => {}
                }
            }
        }
        r
    }

    /// The page numbers in an index are part of its text.
    fn in_index(&self, k: &Field) -> bool {
        matches!(k, Field::Ref { .. }) && self.fields.iter().any(|f| super::references::word_index(&f.instr).is_some())
    }
    fn inline(&mut self, e: &E, o: &mut Vec<Ins>) {
        for x in e.elems() {
            match x.n.as_str() {
                "w:permStart" => self.open_zone(),
                "w:pPr" | "w:proofErr" | "w:permEnd" | "w:rPr" => {}
                "w:r" => self.run(x, o),
                "w:hyperlink" => {
                    let mut d = x.attr("r:id").and_then(|id| self.rels.get(id)).map(|r| r.target.clone()).unwrap_or_default();
                    if let Some(a) = x.attr("w:anchor").filter(|a| !a.is_empty() && !d.contains('#')) {
                        d = format!("{d}#{a}");
                    }
                    let d = Link::new(d, x.attr("w:tooltip"), x.attr("w:tgtFrame"));
                    o.push(Ins::LinkStart(d.clone()));
                    let outside = self.in_link.replace(d);
                    self.inline(x, o);
                    self.in_link = outside;
                    end_link(o);
                }
                "w:fldSimple" => {
                    let instr = &*as_locked(x.attr("w:instr").unwrap_or(""), x.attr("w:fldLock"));
                    let mut v = vec![];
                    self.inline(x, &mut v);
                    v = super::changes::flat(v, &[]);
                    if self.in_instr() {
                        self.nested(instr, &v);
                        continue;
                    }
                    if let Some(to) = field_link(instr) {
                        o.push(Ins::LinkStart(to));
                        o.append(&mut v);
                        end_link(o);
                        continue;
                    }
                    let known = self.kind(instr).is_some();
                    let other = if known && !says_more(instr) && !is_locked(x.attr("w:fldLock")) { None } else { self.around(x.attr("w:instr").unwrap_or(""), x.attr("w:fldLock")) };
                    self.warn_field(instr, known || other.is_some());
                    let other = other.map(|f| super::forms::locked(f, x.attr("w:fldLock")));
                    let is = other.is_some();
                    let field = self.kind(instr).filter(|k| !self.in_index(k) && !(is && stays(k, x.attr("w:fldLock"))));
                    let guide = if field.is_some() { self.guide_of(&mut v) } else { None };
                    let guided = guide.is_some();
                    o.extend(guide.map(|r| Ins::RubyStart(Box::new(r))));
                    o.extend(other.map(|f| Ins::FormStart(Box::new(f))));
                    match field {
                        Some(mut c) => {
                            if let Field::Property(_, f) | Field::Variable(_, f) = &mut c {
                                *f = x.attr("ro:format").filter(|f| f.len() <= 1000).map(String::from);
                            }
                            let pc = v.iter().find_map(|i| if let Ins::Text { pc, .. } = i { Some(pc.clone()) } else { None }).unwrap_or_default();
                            // Its change goes around it: inside there is only its last result.
                            let change = v.iter().position(|i| matches!(i, Ins::ChangeStart { .. })).filter(|_| matches!(v.last(), Some(Ins::ChangeEnd(_))) && v.iter().filter(|i| matches!(i, Ins::ChangeStart { .. })).count() == 1);
                            let text = if change.is_some() { texts(&v) } else { self.result(&v, None) };
                            let end = v.pop().filter(|_| change.is_some());
                            o.extend(change.map(|k| v.swap_remove(k)));
                            o.push(Ins::Field { field: c, text, pc });
                            o.extend(end);
                        }
                        None => o.extend(v),
                    }
                    o.extend(is.then_some(Ins::FormEnd));
                    o.extend(guided.then_some(Ins::RubyEnd));
                }
                "w:bookmarkStart" => {
                    let n = x.attr("w:name").unwrap_or("");
                    if n != "_GoBack" && !n.is_empty() {
                        self.marks.insert(x.attr("w:id").unwrap_or("").to_string(), n.to_string());
                        self.doc.mark_kind(n, x.attr("ro:mark").is_some());
                        o.push(Ins::BookmarkStart(n.to_string()));
                    }
                }
                "w:bookmarkEnd" => {
                    if let Some(n) = x.attr("w:id").and_then(|i| self.marks.remove(i)) {
                        o.push(Ins::BookmarkEnd(n));
                    }
                }
                "w:commentRangeStart" => {
                    if let Some(i) = x.attr("w:id").and_then(|i| self.comments.get(i)) {
                        o.push(Ins::CommentStart(*i));
                        self.open_comments.insert(x.attr("w:id").unwrap_or("").to_string());
                    }
                }
                "w:commentRangeEnd" => {
                    let id = x.attr("w:id").unwrap_or("");
                    if self.open_comments.remove(id) {
                        if let Some(i) = self.comments.get(id) {
                            o.push(Ins::CommentEnd(*i));
                        }
                    }
                }
                "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom" => {
                    let kind = if x.is("w:ins") || x.is("w:moveTo") { ChangeKind::Insertion } else { ChangeKind::Deleted };
                    let id = self.next_change;
                    self.next_change += 1;
                    let (author, date) = who(x);
                    o.push(Ins::ChangeStart { id, kind, author, date, inserted: None });
                    self.inline(x, o);
                    o.push(Ins::ChangeEnd(id));
                }
                "w:smartTag" | "w:customXml" => self.inline(x, o),
                // As the characters that say it.
                "w:dir" | "w:bdo" => {
                    let c = match (x.n.as_str(), x.attr("w:val")) {
                        ("w:dir", Some("rtl")) => '\u{202B}',
                        ("w:dir", _) => '\u{202A}',
                        (_, Some("rtl")) => '\u{202E}',
                        _ => '\u{202D}',
                    };
                    set_text(o, c.into(), None, PropC::default());
                    self.inline(x, o);
                    set_text(o, "\u{202C}".into(), None, PropC::default());
                }
                "w:sdt" => {
                    if let Some(c) = x.child("w:sdtContent") {
                        let form = super::forms::from_sdt(x);
                        let is = form.is_some();
                        o.extend(form.map(|f| Ins::FormStart(Box::new(f))));
                        self.inline(c, o);
                        o.extend(is.then_some(Ins::FormEnd));
                    }
                }
                "mc:AlternateContent" => {
                    if let Some(c) = self.choose(x) {
                        self.inline(c, o);
                    }
                }
                "m:oMath" | "m:oMathPara" if super::formulas::from_omml(x, o) => {}
                "m:oMath" | "m:oMathPara" => {
                    self.doc.warn("Las ecuaciones se convierten en texto sencillo.");
                    let mut t = String::new();
                    x.elems().for_each(|y| math_text(y, &mut t));
                    if !t.is_empty() {
                        set_text(o, t, None, PropC::default());
                    }
                }
                _ => {}
            }
        }
    }

    /// What a paragraph was like before a tracked change, if it is only its format.
    fn paragraph_change(&mut self, x: &E) -> Box<ParagraphChange> {
        let was = x.child("w:pPr");
        let list = was.and_then(|p| p.child("w:numPr")).and_then(|n| {
            let level = val(n, "w:ilvl").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(8);
            match val(n, "w:numId")? {
                "0" => Some(ListRef { list: NO_LIST, instance: 0, level: 0, restart: None, unnumbered: true }),
                // It does not count: it goes in the numbering that there is, or in the one that will come.
                num => {
                    let list = self.nums.get(num)?.0;
                    let instance = *self.last_inst.entry(list).or_insert_with(|| {
                        self.next_inst += 1;
                        self.next_inst
                    });
                    Some(ListRef { list, instance, level, restart: None, unnumbered: false })
                }
            }
        });
        let style = was.and_then(|p| val(p, "w:pStyle")).map(String::from).or_else(|| self.default_style.clone());
        let mut pp = was.map(para_props_of).unwrap_or_default();
        if pp.tabs.is_some() {
            let of_style = style.as_ref().and_then(|s| self.tabs.get(s)).or(self.doc.default_pp.tabs.as_ref());
            add_tabs(&mut pp.tabs, of_style.map_or(&[], |t| t));
        }
        let (author, date) = who(x);
        Box::new(ParagraphChange { author, date, style, pp, list })
    }
    fn run(&mut self, r: &E, o: &mut Vec<Ins>) {
        let Some(x) = r.child("w:rPr").and_then(|x| x.child("w:rPrChange")) else { return self.run_inside(r, o) };
        let simple = |x: &E| match x.n.as_str() {
            "w:br" => matches!(x.attr("w:type"), None | Some("textWrapping")),
            n => matches!(n, "w:rPr" | "w:t" | "w:delText" | "w:tab" | "w:ptab" | "w:cr" | "w:noBreakHyphen" | "w:softHyphen" | "w:sym" | "w:lastRenderedPageBreak"),
        };
        if !self.fields.is_empty() || !r.elems().all(simple) {
            self.doc.warn(FORMAT_CHANGES);
            return self.run_inside(r, o);
        }
        let (author, date) = who(x);
        let f = FormatChange { author, date, before: Some(x.child("w:rPr").map(|x| self.rp_of(x)).unwrap_or_default()) };
        // Word cuts the text in many pieces: those that go on with the same change are only one.
        let goes_on = matches!(o.last(), Some(Ins::FormatEnd)) && self.last_format.as_ref() == Some(&f);
        if goes_on {
            o.pop();
        } else {
            o.push(Ins::FormatStart(Box::new(f.clone())));
        }
        let n = o.len();
        self.run_inside(r, o);
        if o.len() == n && !goes_on {
            o.pop();
            return;
        }
        o.push(Ins::FormatEnd);
        self.last_format = Some(f);
    }
    /// The guide over the whole result of a field, taken from it. ODF has none inside of one.
    fn guide_of(&mut self, v: &mut Vec<Ins>) -> Option<super::ruby::Ruby> {
        super::ruby::of_result(v).unwrap_or_else(|()| {
            self.doc.warn(super::ruby::PART_OF_FIELD);
            None
        })
    }
    /// The text of a field that begins in the change `open`. What was deleted in it is not its
    /// result, unless all of it was.
    fn result(&mut self, v: &[Ins], mut open: Option<ChangeKind>) -> String {
        let (mut kinds, mut o) = (vec![], String::new());
        for i in v {
            match i {
                Ins::ChangeStart { kind, .. } => open = Some(*kind),
                Ins::ChangeEnd(_) => open = None,
                Ins::Text { t, .. } if t.is_empty() => {}
                Ins::Text { .. } | Ins::Tab { .. } => {
                    if !kinds.contains(&open) {
                        kinds.push(open);
                    }
                    if open != Some(ChangeKind::Deleted) {
                        o += &texts(std::slice::from_ref(i));
                    }
                }
                _ => {}
            }
        }
        if kinds.len() < 2 {
            return texts(v);
        }
        self.doc.warn("Los cambios registrados dentro de un campo se guardan ya aceptados.");
        o
    }
    fn run_inside(&mut self, r: &E, o: &mut Vec<Ins>) {
        let from = o.len();
        self.run_pieces(r, o);
        // The mark of a note without a number is the text that follows it, and starts the note.
        let mut taken = false;
        for k in from..o.len() {
            if !matches!(&o[k], Ins::Note { mark: Some(m), .. } if m.is_empty()) {
                continue;
            }
            let own = match o.get_mut(k + 1) {
                Some(Ins::Text { t, .. }) if !t.is_empty() => Some(std::mem::take(t)),
                _ => None,
            };
            taken |= own.is_some();
            let Ins::Note { mark, body, .. } = &mut o[k] else { continue };
            if let (Some(m), Some(Block::P(p))) = (&own, body.first_mut()) {
                if let Some(Ins::Text { t, .. }) = p.ins.first_mut().filter(|i| matches!(i, Ins::Text { t, .. } if t.starts_with(m.as_str()))) {
                    t.drain(..m.len());
                    if t.is_empty() {
                        p.ins.remove(0);
                    }
                    after_mark(body);
                }
            }
            *mark = own;
        }
        if taken {
            let rest = o.split_off(from);
            o.extend(rest.into_iter().filter(|i| !matches!(i, Ins::Text { t, .. } if t.is_empty())));
        }
    }
    fn run_pieces(&mut self, r: &E, o: &mut Vec<Ins>) {
        let (style, pc) = r.child("w:rPr").map(|x| self.rp_of(x)).unwrap_or_default();
        for x in r.elems() {
            match x.n.as_str() {
                "w:t" | "w:delText" => {
                    if self.fields.last().is_some_and(|c| !c.result) {
                        continue;
                    }
                    let t: String = x.text().chars().filter(|c| *c != '\r').collect();
                    // The result of a field starts separately: if it were glued to the text
                    // before it, that text would also be kept when the field is closed.
                    if self.fields.last().is_some_and(|c| c.result && c.from == o.len()) && !t.is_empty() {
                        o.push(Ins::Text { t: String::new(), style: style.clone(), pc: pc.clone() });
                    }
                    for (i, chunk) in t.split('\t').enumerate() {
                        if i > 0 {
                            o.push(Ins::Tab { pc: pc.clone() });
                        }
                        set_text(o, chunk.to_string(), style.clone(), pc.clone());
                    }
                }
                "w:tab" if !self.in_instr() => o.push(Ins::Tab { pc: pc.clone() }),
                "w:ptab" if !self.in_instr() => {
                    let mut pc = pc.clone();
                    pc.word.add_like(&word_kept::LETTERS, word_kept::PLACED_TAB, x);
                    o.push(Ins::Tab { pc });
                }
                "w:br" | "w:cr" if !self.in_instr() => {
                    let b = match x.attr("w:type") {
                        Some("page") => Break::Page,
                        Some("column") => Break::Column,
                        _ => Break::Line,
                    };
                    let mut pc = pc.clone();
                    if b == Break::Line && x.attr("w:clear").is_some_and(|c| matches!(c, "all" | "left" | "right")) {
                        pc.word.add_like(&word_kept::LETTERS, word_kept::CLEARED, x);
                    }
                    o.push(Ins::Break(b, Some(Box::new((style.clone(), pc)))));
                }
                "w:noBreakHyphen" => set_text(o, "\u{2011}".into(), style.clone(), pc.clone()),
                "w:softHyphen" => set_text(o, "\u{AD}".into(), style.clone(), pc.clone()),
                "w:sym" => {
                    if let Some(c) = x.attr("w:char").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
                        // The signs of these fonts are known by their place in them.
                        match x.attr("w:font").filter(|f| !f.is_empty() && f.len() <= 100) {
                            Some(f) => {
                                let c = if (0x20..0x100).contains(&(c as u32)) { char::from_u32(0xF000 + c as u32).unwrap_or(c) } else { c };
                                set_text(o, c.to_string(), style.clone(), PropC { font: Some(f.into()), ..pc.clone() });
                            }
                            None => set_text(o, bullet(&c.to_string(), ""), style.clone(), pc.clone()),
                        }
                    }
                }
                "w:fldChar" => match x.attr("w:fldCharType") {
                    Some("begin") => self.fields.push(OpenField { instr: String::new(), locked: x.attr("w:fldLock").map(String::from), result: false, from: o.len(), kind: None, link: false, more: None, form: x.child("w:ffData").and_then(super::forms::from_ffdata) }),
                    Some("separate") => {
                        if let Some(c) = self.fields.last_mut() {
                            c.result = true;
                            c.from = o.len();
                            let (said, lock) = (c.instr.clone(), c.locked.clone());
                            c.instr = as_locked(&c.instr, c.locked.as_deref()).into_owned();
                            let instr = c.instr.clone();
                            let kind = self.kind(&instr).filter(|k| !self.in_index(k));
                            let Some(c) = self.fields.last_mut() else { continue };
                            let known = kind.is_some() || c.form.is_some();
                            c.kind = kind;
                            let link = if known { None } else { field_link(&instr) };
                            let other = if known && !says_more(&instr) && !is_locked(lock.as_deref()) || link.is_some() { None } else { self.around(&said, lock.as_deref()) };
                            self.warn_field(&instr, known || other.is_some());
                            let Some(c) = self.fields.last_mut() else { continue };
                            let other = other.map(|f| super::forms::locked(f, c.locked.as_deref()));
                            if other.is_some() && c.kind.as_ref().is_some_and(|k| stays(k, lock.as_deref())) {
                                c.kind = None;
                            }
                            if c.kind.is_some() {
                                c.more = other;
                            } else if c.form.is_none() {
                                c.form = other;
                            }
                            if let Some(f) = &c.form {
                                o.push(Ins::FormStart(Box::new(f.clone())));
                            } else if let Some(u) = link {
                                c.link = true;
                                o.push(Ins::LinkStart(u));
                            }
                        }
                    }
                    Some("end") => {
                        if let Some(c) = self.fields.pop() {
                            self.closed_index = super::references::word_index(&c.instr).map(|x| Index { locked: is_locked(c.locked.as_deref()), ..x }).or(self.closed_index.take());
                            if self.in_instr() {
                                // Part of the instruction of another: nothing of it is seen.
                                let from = if c.result { c.from.min(o.len()) } else { o.len() };
                                let v: Vec<Ins> = o.drain(from..).collect();
                                self.nested(&c.instr, &v);
                            } else if let Some(f) = c.form {
                                if !c.result {
                                    o.push(Ins::FormStart(Box::new(f)));
                                }
                                o.push(Ins::FormEnd);
                            } else if c.link {
                                o.push(Ins::LinkEnd);
                            } else if let Some(t) = c.kind.clone().or_else(|| if c.result { None } else { self.kind(&c.instr) }) {
                                let from = if c.result { c.from.min(o.len()) } else { o.len() };
                                let mut v: Vec<Ins> = o.drain(from..).collect();
                                let guide = self.guide_of(&mut v);
                                let pc = v.iter().find_map(|i| if let Ins::Text { pc, .. } = i { Some(pc.clone()) } else { None }).unwrap_or(pc.clone());
                                // Whatever is not result text stays.
                                let whole = matches!(t, Field::If(_));
                                let rest: Vec<Ins> = v.iter().filter(|i| !matches!(i, Ins::Text { .. } | Ins::Tab { .. }) && !(whole && matches!(i, Ins::Field { .. }))).cloned().collect();
                                let text = if whole { super::user_fields::shown(&v) } else {
                                    let open = o.iter().rev().find_map(|i| match i {
                                        Ins::ChangeStart { kind, .. } => Some(Some(*kind)),
                                        Ins::ChangeEnd(_) => Some(None),
                                        _ => None,
                                    });
                                    self.result(&v, open.flatten())
                                };
                                // What it says that ODF does not have goes around it.
                                let more = if c.result { c.more } else { self.other_field(&c.instr).filter(|_| says_more(&c.instr)) };
                                let is = more.is_some();
                                let guided = guide.is_some();
                                o.extend(guide.map(|r| Ins::RubyStart(Box::new(r))));
                                o.extend(more.map(|f| Ins::FormStart(Box::new(f))));
                                o.push(Ins::Field { field: t, text, pc });
                                o.extend(is.then_some(Ins::FormEnd));
                                o.extend(guided.then_some(Ins::RubyEnd));
                                o.extend(rest);
                            } else if !c.result {
                                let shown = ooxml::word_fields::button_text(&c.instr);
                                let other = if field_link(&c.instr).is_some() { None } else { self.other_field(&c.instr) };
                                let is = other.is_some();
                                if shown.is_none() {
                                    self.warn_field(&c.instr, is);
                                }
                                o.extend(other.map(|f| Ins::FormStart(Box::new(f))));
                                if let Some(t) = shown {
                                    set_text(o, t, style.clone(), pc.clone());
                                }
                                o.extend(is.then_some(Ins::FormEnd));
                            }
                        }
                    }
                    _ => {}
                },
                "w:instrText" | "w:delInstrText" => {
                    if let Some(c) = self.fields.last_mut().filter(|c| !c.result) {
                        if c.instr.len() < ooxml::condition::MAX_INSTRUCTION {
                            c.instr.push_str(&ooxml::condition::unmarked(&x.text()));
                        }
                    }
                }
                "w:footnoteReference" | "w:endnoteReference" => {
                    let final_ = x.is("w:endnoteReference");
                    let id = x.attr("w:id").unwrap_or("");
                    let n = if final_ { self.endnotes.remove(id) } else { self.notes.remove(id) };
                    let Some(mut n) = n else { continue };
                    super::references::take_note_signs(&mut n, &self.doc.note_numbers[usize::from(final_)].signs);
                    let new_items = if final_ { self.endnote_rels.clone() } else { self.notes_rels.clone() };
                    let saved_ones = std::mem::replace(&mut self.rels, new_items);
                    let fields = std::mem::take(&mut self.fields);
                    let mut body = self.blocks(&n);
                    self.fields = fields;
                    self.rels = saved_ones;
                    let own = matches!(x.attr("w:customMarkFollows"), Some("1" | "true" | "on"));
                    if !own {
                        after_mark(&mut body);
                    }
                    let mut pn = pc.clone();
                    pn.vertical = None;
                    o.push(Ins::Note { final_, body, pc: pn, mark: own.then(String::new) });
                }
                "w:commentReference" => {
                    // Comment without a range: it goes at this point.
                    let id = x.attr("w:id").unwrap_or("");
                    if let Some(i) = self.comments.get(id).copied() {
                        if !o.iter().any(|y| matches!(y, Ins::CommentEnd(k) if *k == i)) && !self.open_comments.contains(id) {
                            let already = o.iter().any(|y| matches!(y, Ins::CommentStart(k) if *k == i));
                            if !already {
                                o.push(Ins::CommentStart(i));
                            }
                            o.push(Ins::CommentEnd(i));
                        }
                    }
                }
                "w:drawing" => {
                    if let Some(mut i) = self.drawing(x) {
                        match (&mut i, pc.raise) {
                            (Ins::Image(m), Some(v)) if m.anchor.is_none() => m.rise = v,
                            (Ins::TextBox(b), Some(v)) if b.anchor.is_none() => b.rise = v,
                            _ => {}
                        }
                        // Its own link, instead of that of the text around it.
                        let own = x.elems().find_map(|f| f.path(&["wp:docPr", "a:hlinkClick"])).and_then(|h| Some((h, h.attr("r:id").and_then(|r| self.rels.get(r))?))).filter(|(_, r)| !r.target.is_empty()).map(|(h, r)| Link::new(r.target.clone(), h.attr("tooltip"), h.attr("tgtFrame")));
                        let around = own.as_ref().and(self.in_link.clone());
                        if around.is_some() {
                            end_link(o);
                        }
                        let linked = own.is_some();
                        o.extend(own.map(Ins::LinkStart));
                        o.push(i);
                        o.extend(linked.then_some(Ins::LinkEnd));
                        o.extend(around.map(Ins::LinkStart));
                    }
                }
                "w:pict" | "w:object" => {
                    if let Some(mut i) = self.vml(x) {
                        let object = if x.n == "w:object" && super::objects::picture(&i).is_some() { self.object(x) } else { None };
                        if object.is_some() {
                            if let (Some(s), Some(im)) = (x.elems().find(|x| x.n.starts_with("v:") && x.n != "v:shapetype"), super::objects::picture(&i)) {
                                i = super::objects::dressed(s, s.attr("style").unwrap_or(""), im);
                            }
                        }
                        o.extend(object.map(|b| Ins::Object(Box::new(b))));
                        o.push(i);
                    }
                }
                "w:ruby" if !self.in_instr() => {
                    let inner = |s: &mut Self, n: &str| {
                        let mut v = vec![];
                        if let Some(e) = x.child(n) {
                            s.inline(e, &mut v);
                        }
                        super::changes::flat(v, &[])
                    };
                    let pr = x.child("w:rubyPr");
                    let half = |n: &str| pr.and_then(|p| val(p, n)?.parse::<f32>().ok()).map(|v| v / 2.).filter(|v| (0.5..=400.).contains(v));
                    // Fields that go on from one to the other would take both.
                    let fields = std::mem::take(&mut self.fields);
                    let over = inner(self, "w:rt");
                    self.fields.clear();
                    let mut r = super::ruby::guide(&over, half("w:hpsRaise"), pr.and_then(|p| val(p, "w:rubyAlign")).map(super::ruby::RubyAlign::from_word).unwrap_or_default());
                    if let Some(r) = r.as_mut().filter(|r| r.style.is_none() && r.pc.size.is_none()) {
                        r.pc.size = half("w:hps");
                    }
                    let base = inner(self, "w:rubyBase");
                    self.fields = fields;
                    // In the result of a field that is one here too, `guide_of` puts it over all of it.
                    o.extend(super::ruby::under(r, base));
                }
                "mc:AlternateContent" => {
                    if let Some(c) = self.choose(x) {
                        let r2 = E { n: "w:r".into(), a: vec![], h: r.h.iter().filter(|h| matches!(h, H::E(e) if e.n == "w:rPr")).cloned().chain(c.h.iter().cloned()).collect() };
                        self.run(&r2, o);
                    }
                }
                _ => {}
            }
        }
    }
    /// ODF has no switches for merge fields (text before and after, capitals).
    /// A field inside the instruction of another, which takes it as a part.
    fn nested(&mut self, instr: &str, v: &[Ins]) {
        if let Some(c) = self.fields.last_mut() {
            let t = ooxml::condition::nested(instr, &super::user_fields::shown(v));
            if c.instr.len() + t.len() < ooxml::condition::MAX_INSTRUCTION {
                c.instr.push_str(&t);
            } else {
                // Without a part it would say another thing: none of it is read.
                c.instr = "?".repeat(ooxml::condition::MAX_INSTRUCTION + 1);
            }
        }
    }
    /// `known`: the field stays as one, or as a link.
    fn warn_field(&mut self, instr: &str, known: bool) {
        if !known && !self.in_instr() && !apart(instr) && field_link(instr).is_none() {
            self.doc.warn(FIELDS);
        }
    }
    /// What goes around a field that says more, or a reference that is locked: ODF has it, but not that.
    fn around(&self, instr: &str, lock: Option<&str>) -> Option<Form> {
        let name = instr.split_whitespace().next().unwrap_or("");
        let refers = is_locked(lock) && ["REF", "PAGEREF"].iter().any(|n| n.eq_ignore_ascii_case(name)) && !self.in_instr_above() && !self.fields.iter().any(|f| super::references::word_index(&f.instr).is_some());
        if refers { super::forms::other(instr) } else { self.other_field(instr) }
    }
    /// A field that is not one here, or that says more, with all its instruction.
    fn other_field(&self, instr: &str) -> Option<Form> {
        if self.in_instr_above() || apart(instr) || self.fields.iter().any(|f| super::references::word_index(&f.instr).is_some()) {
            return None;
        }
        super::forms::other(instr)
    }
    /// If what is open is part of the instruction of another field.
    fn in_instr_above(&self) -> bool {
        self.fields.iter().any(|c| !c.result)
    }
    fn in_instr(&self) -> bool {
        self.fields.last().is_some_and(|c| !c.result)
    }

    fn middle(&mut self, rid: &str) -> Option<usize> {
        let r = self.rels.get(rid)?;
        if r.external {
            let k = format!("\0outside {}", r.target);
            if let Some(i) = self.media.get(&k) {
                return Some(*i);
            }
            return match crate::outside::of_ooxml(&r.target) {
                Some(s) => Some(self.add_medium(k, s.1)),
                None => {
                    self.doc.warn(ooxml::outside::UNSEEN);
                    None
                }
            };
        }
        let d = r.target.clone();
        self.medium_at(d)
    }
    /// The picture of an `a:blip`, without its transparent colour, which ODT does not know of.
    fn blip(&mut self, b: &E, clear: Option<[u8; 3]>) -> Option<usize> {
        crate::outside::both(b.attr("r:embed"), b.attr("r:link"));
        let id = b.attr("r:embed").filter(|i| !i.is_empty()).or(b.attr("r:link"))?;
        let part = self.rels.get(id).filter(|r| !r.external).map(|r| r.target.clone());
        let (Some(c), Some(part)) = (clear, part) else { return self.middle(id) };
        let k = format!("\0{c:02x?} {part}");
        if let Some(i) = self.media.get(&k) {
            return Some(*i);
        }
        let Some(p) = self.q.part(&part).ok().and_then(|b| self.clearing.of(&b, c)) else { return self.medium_at(part) };
        self.doc.media.push((format!("imagen{}.png", self.doc.media.len() + 1), p));
        self.media.insert(k, self.doc.media.len() - 1);
        Some(self.doc.media.len() - 1)
    }
    /// Index of the picture in that part.
    fn medium_at(&mut self, d: String) -> Option<usize> {
        if let Some(i) = self.media.get(&d) {
            return Some(*i);
        }
        let b = self.q.part(&d).ok()?;
        Some(self.add_medium(d, b))
    }
    fn add_medium(&mut self, d: String, b: Vec<u8>) -> usize {
        let ext = extension(&b).map(String::from).or_else(|| d.rsplit_once('.').map(|x| x.1.to_ascii_lowercase())).unwrap_or_else(|| "png".into());
        let n = self.doc.media.len() + 1;
        self.doc.media.push((format!("imagen{n}.{ext}"), b));
        self.media.insert(d, n - 1);
        n - 1
    }

    fn drawing(&mut self, d: &E) -> Option<Ins> {
        let mut i = self.drawn(d)?;
        if let (Ins::Figure(f), Some(e)) = (&mut i, d.child("wp:inline").and_then(|l| l.child("wp:effectExtent"))) {
            // LibreOffice looks at that of a picture only if it has an effect.
            let counts = f.shape.bbox.rot == 0. && d.find("pic:pic").filter(|_| d.find("wpg:wgp").is_none()).is_none_or(|p| p.path(&["pic:spPr", "a:effectLst"]).is_some_and(|e| e.elems().next().is_some()));
            if counts {
                for (v, k) in f.room.iter_mut().zip(["t", "r", "b", "l"]) {
                    *v += e.attr(k).and_then(emu).unwrap_or(0.).clamp(0., 500.);
                }
            }
        }
        Some(i)
    }
    fn drawn(&mut self, d: &E) -> Option<Ins> {
        let frame = d.elems().find(|x| x.is("wp:inline") || x.is("wp:anchor"))?;
        let ext = frame.child("wp:extent");
        let width = ext.and_then(|e| e.attr("cx")).and_then(emu).unwrap_or(72.).clamp(1., 5000.);
        let height = ext.and_then(|e| e.attr("cy")).and_then(emu).unwrap_or(72.).clamp(1., 5000.);
        let description = frame.child("wp:docPr").and_then(|p| p.attr("descr").filter(|d| !d.is_empty()).or(p.attr("title").filter(|_| self.paint.is_some()))).unwrap_or("").to_string();
        let name = frame.child("wp:docPr").and_then(|p| p.attr("name")).unwrap_or("");
        let anchor = if frame.is("wp:anchor") {
            // One in parts of the page is beside another for those that do not know them.
            let beside = |k: &str| frame.children("mc:AlternateContent").find_map(|a| a.child("mc:Fallback")?.child(k));
            let pos = |k: &str| frame.child(k).filter(|p| p.child("wp:posOffset").or(p.child("wp:align")).is_some()).or_else(|| beside(k)).or(frame.child(k));
            let (ph, pv) = (pos("wp:positionH"), pos("wp:positionV"));
            let rel_h = match ph.and_then(|p| p.attr("relativeFrom")) {
                Some("page") => RelH::Page,
                Some("leftMargin") => RelH::StartMargin,
                Some("rightMargin") => RelH::EndMargin,
                Some("insideMargin") => RelH::Inside,
                Some("outsideMargin") => RelH::Outside,
                Some("margin") => RelH::Margin,
                Some("character") => RelH::Character,
                _ => RelH::Column,
            };
            let rel_v = match pv.and_then(|p| p.attr("relativeFrom")) {
                Some("page") => RelV::Page,
                Some("topMargin" | "insideMargin") => RelV::TopMargin,
                Some("bottomMargin" | "outsideMargin") => RelV::BottomMargin,
                Some("margin") => RelV::Margin,
                Some("line") => RelV::Line,
                _ => RelV::Paragraph,
            };
            let h_align = ph.and_then(|p| p.child("wp:align")).map(|a| match a.text().trim() {
                "center" => HAlign::Center,
                "right" | "outside" => HAlign::Right,
                _ => HAlign::Left,
            });
            let v_align = pv.and_then(|p| p.child("wp:align")).map(|a| match a.text().trim() {
                "center" => VAlign::Center,
                "bottom" | "outside" => VAlign::Bottom,
                _ => VAlign::Top,
            });
            let x = ph.and_then(|p| p.child("wp:posOffset")).and_then(|o| emu(&o.text())).unwrap_or(0.);
            let y = pv.and_then(|p| p.child("wp:posOffset")).and_then(|o| emu(&o.text())).unwrap_or(0.);
            let behind = frame.attr("behindDoc").is_some_and(|v| v == "1" || v == "true");
            let fitting = if frame.child("wp:wrapTopAndBottom").is_some() {
                Wrap::TopAndBottom
            } else if frame.child("wp:wrapSquare").is_some() || frame.child("wp:wrapTight").is_some() || frame.child("wp:wrapThrough").is_some() {
                Wrap::Square
            } else if behind {
                Wrap::Behind
            } else {
                Wrap::InFront
            };
            let margin = ["distT", "distB", "distL", "distR"].map(|k| frame.attr(k).and_then(emu).unwrap_or(0.).max(0.));
            let depth = frame.attr("relativeHeight").and_then(|v| v.parse().ok());
            self.doc.depths.extend(depth);
            let side = ["wp:wrapSquare", "wp:wrapTight", "wp:wrapThrough"].iter().find_map(|k| frame.child(k)).and_then(|w| w.attr("wrapText")).map_or(WrapSide::Both, |v| match v {
                "left" => WrapSide::Left,
                "right" => WrapSide::Right,
                "largest" => WrapSide::Largest,
                _ => WrapSide::Both,
            });
            let followed = [("wp:wrapTight", false), ("wp:wrapThrough", true)].iter().find_map(|(k, through)| {
                let p = frame.child(k)?.child("wp:wrapPolygon");
                let points = p.iter().flat_map(|p| p.elems()).filter(|c| c.is("wp:start") || c.is("wp:lineTo")).map(|c| (c.attr("x"), c.attr("y")));
                Contour::of_word(points, *through, p.is_some_and(|p| matches!(p.attr("edited"), Some("1" | "true")))).or(Some(Contour { through: *through, ..Contour::whole() }))
            });
            Some(Anchor { x, y, rel_h, rel_v, h_align, v_align, fitting, side, margin, depth, contour: followed.map(Arc::new) })
        } else {
            None
        };
        let gd = frame.path(&["a:graphic", "a:graphicData"])?;
        let mut kept = super::kept::FrameKept::from_word(frame.child("wp:docPr"));
        kept.word = word_kept::frame_from_word(frame, gd);
        if let Some(b) = gd.find("a:blip").filter(|_| gd.child("pic:pic").is_some()) {
            let svg = b.elems().find_map(|x| x.find("asvg:svgBlip")).and_then(|x| x.attr("r:embed")).and_then(|r| self.rels.get(r)).filter(|r| !r.external).map(|r| r.target.clone());
            let mut look = super::typography::dml_look(b);
            let mut middle = match svg.filter(|d| self.q.part(d).is_ok_and(|b| render::svg::readable(&b))) {
                Some(d) => self.medium_at(d)?,
                None => self.blip(b, look.clear)?,
            };
            // Another picture in its place is only that.
            if !self.doc.media.get(middle).is_some_and(|m| super::controls::is_picture(&m.1)) {
                kept.control = None;
            }
            let washout = look.washed();
            let map = crate::image_map::of_word(frame.child("wp:docPr"));
            // Cropped, turned or with a border, it is more than a picture.
            let pic = gd.child("pic:pic")?;
            let cut = pic.path(&["pic:blipFill", "a:srcRect"]).is_some_and(|r| r.a.iter().any(|a| a.1.trim_end_matches('%').parse::<f64>().is_ok_and(|v| v != 0.)));
            let props = pic.child("pic:spPr");
            let turned = props.and_then(|p| p.child("a:xfrm")).is_some_and(|x| ["rot", "flipH", "flipV"].iter().any(|k| x.attr(k).is_some_and(|v| !matches!(v, "0" | "false"))));
            let bordered = props.and_then(|p| p.child("a:ln")).is_some_and(|l| l.child("a:solidFill").or(l.child("a:gradFill")).is_some());
            // Cut to a shape, with a shadow or in two tones: a shape filled with what is seen of it.
            let dressed = b.child("a:duotone").is_some()
                || props.is_some_and(|p| {
                    p.child("a:custGeom").is_some() || p.child("a:prstGeom").and_then(|g| g.attr("prst")).is_some_and(|g| g != "rect") || p.child("a:effectLst").is_some_and(|l| l.elems().next().is_some())
                });
            if (cut || turned || bordered || dressed) && !washout {
                let name = frame.child("wp:docPr").and_then(|d| d.attr("name")).unwrap_or("").to_string();
                if let Some(mut f) = self.figure(pic, (width, height), anchor.clone(), &name, description.clone()) {
                    if let Ins::Figure(f) = &mut f {
                        f.shape.map = map.clone();
                        if dressed {
                            self.cut_to_shape(&mut f.shape, props);
                        }
                        f.kept = kept.clone();
                    }
                    // Nothing more than a picture, that may have its two tones in it now.
                    let plain = match &f {
                        Ins::Figure(f) if !(cut || turned || bordered) => if let crate::slides::model::Kind::Image { middle, .. } = f.shape.kind { Some((middle, f.shape.look.seen)) } else { None },
                        _ => None,
                    };
                    match plain {
                        Some(p) => (middle, look) = p,
                        None => return Some(f),
                    }
                }
            }
            let name = if washout { String::new() } else { super::model::picture_name(&name) };
            return Some(Ins::Image(Image { middle, width, height, anchor, rise: 0., name, description, washout, look, signature: None, map, kept }));
        }
        if let Some(w) = gd.child("wps:wsp") {
            let text = w.path(&["wps:txbx", "w:txbxContent"]);
            let link = super::linked::of_word(w);
            if (text.is_some() || link.is_some_and(|l| l.seq > 0)) && shapes::is_text_box(w) {
                let fields = std::mem::take(&mut self.fields);
                let mut blocks = text.map(|t| self.blocks(t)).unwrap_or_default();
                self.letters_of(w, &mut blocks);
                self.fields = fields;
                let sp = w.child("wps:spPr");
                let fill = sp.and_then(|s| s.child("a:solidFill"));
                let background = fill.and_then(|f| f.child("a:srgbClr")).and_then(|c| c.attr("val")).map(|v| v.to_ascii_uppercase()).or_else(|| self.theme_color(fill?));
                let border = sp.and_then(|s| s.child("a:ln")).filter(|l| l.child("a:noFill").is_none() && l.child("a:solidFill").is_some()).map(|l| Border {
                    width: l.attr("w").and_then(emu).unwrap_or(0.75),
                    style: BorderStyle::Simple,
                    color: l.find("a:srgbClr").and_then(|c| c.attr("val")).map(|c| c.to_ascii_uppercase()).or_else(|| self.theme_color(l.child("a:solidFill")?)).unwrap_or_else(|| "000000".into()),
                    space: 0.,
                });
                let inset = |k: &str, d: f32| w.child("wps:bodyPr").and_then(|b| b.attr(k)).and_then(emu).unwrap_or(d).clamp(0., 1000.);
                let padding = [inset("tIns", 3.6), inset("rIns", 7.2), inset("bIns", 3.6), inset("lIns", 7.2)];
                let fill = if shapes::has_rich_fill(w) { self.fill_of(w, (width, height)) } else { None };
                return Some(Ins::TextBox(Box::new(TextBox { width, height, anchor, rise: 0., background, fill, border, padding, blocks, grows: w.path(&["wps:bodyPr", "a:spAutoFit"]).is_some() || w.path(&["wps:bodyPr", "a:extLst"]).is_some_and(|l| l.elems().any(|e| e.attr("uri") == Some(ooxml::GROWS))), link, name: super::model::picture_name(name), kept })));
            }
            if w.child("wps:linkedTxbx").is_some() {
                self.doc.warn("Los enlaces entre formas que no son cuadros de texto no se guardan en ODT.");
            }
            self.number = frame.child("wp:docPr").and_then(|d| d.attr("id")?.parse().ok());
            return framed(self.figure(w, (width, height), anchor, name, description), kept);
        }
        if let Some(g) = gd.child("wpg:wgp") {
            self.number = frame.child("wp:docPr").and_then(|d| d.attr("id")?.parse().ok());
            return framed(self.figure(g, (width, height), anchor, name, description), kept);
        }
        if let Some(c) = gd.child("wpc:wpc") {
            self.number = frame.child("wp:docPr").and_then(|d| d.attr("id")?.parse().ok());
            return framed(self.figure(&shapes::canvas(c, (width, height)), (width, height), anchor, name, description), kept);
        }
        if gd.find("c:chart").is_some() || gd.attr("uri").is_some_and(|u| u.contains("chart")) {
            if self.paint.is_some() {
                let middle = self.painted_chart(gd, (width, height));
                self.doc.warn(if middle.is_some() { "Los gráficos se guardan en RTF como imagen." } else { "Algún gráfico no se pudo guardar en RTF." });
                return Some(Ins::Image(Image { middle: middle?, width, height, anchor, rise: 0., name: super::model::picture_name(name), description, washout: false, look: Default::default(), signature: None, map: None, kept: Default::default() }));
            }
            if let Some(c) = self.chart(gd, (width, height)) {
                return Some(c.placed(width, height, anchor, description));
            }
            self.doc.warn("Algún gráfico no se pudo guardar en ODT.");
        } else if gd.attr("uri").is_some_and(|u| u.contains("diagram")) {
            if let Some(f) = self.smartart(gd, (width, height), anchor, name, description) {
                self.doc.warn("Los diagramas SmartArt se guardan como grupos de formas.");
                return Some(f);
            }
            self.doc.warn("Algún diagrama SmartArt no se pudo guardar.");
        } else {
            self.doc.warn("Las formas de dibujo no se guardan en ODT.");
        }
        None
    }

    fn smartart(&mut self, gd: &E, size: (f32, f32), anchor: Option<Anchor>, name: &str, description: String) -> Option<Ins> {
        let ids = super::formulas::node(gd)?;
        let (rels, q) = (&self.rels, &mut self.q);
        let a = ooxml::smartart::read(ids.find("relIds")?, &mut self.diagrams, &mut |p| q.part(p).ok(), &|i| rels.get(i).filter(|r| !r.external).map(|r| r.target.clone()), size)?;
        self.read_theme();
        let group = dom::read(ooxml::smartart::to_word(&a.tree, self.theme.as_ref()?, size).as_bytes()).ok()?;
        // Its pictures are those of its own part.
        let own = a.part.map(|p| self.q.relationships(&p));
        let before = own.map(|r| std::mem::replace(&mut self.rels, r));
        let f = self.figure(&group, size, anchor, name, description);
        if let Some(r) = before {
            self.rels = r;
        }
        f
    }
    fn choose<'x>(&mut self, x: &'x E) -> Option<&'x E> {
        choose(x, |c| {
            let Some(r) = c.attr("r:id").and_then(|i| self.rels.get(i)).filter(|r| !r.external) else { return false };
            self.known_charts.shows(&r.target, || self.q.part(&r.target).ok())
        })
    }
    fn painted_chart(&mut self, gd: &E, size: (f32, f32)) -> Option<usize> {
        let path = self.rels.get(gd.find("c:chart").or_else(|| gd.find("cx:chart"))?.attr("r:id")?).filter(|r| !r.external)?.target.clone();
        self.read_theme();
        let c = ooxml::chart::parts::chart_of(&mut self.q, &path, self.theme.as_ref()?)?;
        let png = self.paint.as_mut()?(&c, size)?;
        self.doc.media.push((format!("imagen{}.png", self.doc.media.len() + 1), png));
        Some(self.doc.media.len() - 1)
    }
    fn chart(&mut self, gd: &E, size: (f32, f32)) -> Option<Chart> {
        let r = self.rels.get(gd.find("c:chart").or_else(|| gd.find("cx:chart"))?.attr("r:id")?).filter(|r| !r.external)?;
        let path = r.target.clone();
        self.read_theme();
        let mut linked = false;
        let c = super::charts::from_part(&mut self.q, &path, self.theme.as_ref()?, &mut self.charts, size, &mut linked);
        if linked {
            self.doc.warn(crate::chart::link::UNSEEN);
        }
        c
    }
    /// A colour of the theme (`a:solidFill`), as it is seen.
    fn theme_color(&mut self, fill: &E) -> Option<String> {
        fill.child("a:schemeClr")?;
        self.read_theme();
        self.theme.as_ref()?.color_dml(&super::formulas::node(fill)?).map(|c| format!("{c:06X}"))
    }
    fn read_theme(&mut self) {
        if self.theme.is_none() {
            let t = self.theme_path.clone().and_then(|p| self.q.xml(&p).ok());
            self.theme = Some(t.map(|t| ooxml::theme::Theme::read(&t)).unwrap_or_default());
        }
    }

    /// What an object of OLE has inside.
    fn object(&mut self, x: &E) -> Option<crate::objects::Object> {
        let o = x.find("o:OLEObject").or_else(|| x.find("w:objectEmbed"))?;
        let r = self.rels.get(o.attr("r:id")?)?;
        crate::outside::object_link(r.external);
        let r = Some(r).filter(|r| !r.external)?;
        let q = &mut self.q;
        self.objects.part(&r.target, || q.part(&r.target).ok(), o.attr("ProgID").or(o.attr("w:progId")).unwrap_or(""))
    }
    fn vml(&mut self, p: &E) -> Option<Ins> {
        // The shape, not the type it is made from (`v:shapetype` goes before it).
        let shape = p.elems().find(|x| x.n.starts_with("v:") && x.n != "v:shapetype")?;
        let rule = shape.attr("o:hr").is_some_and(|v| matches!(v, "t" | "true")).then(|| vml::rule(shape, self.text_width));
        let shape = rule.as_ref().unwrap_or(shape);
        let style = shape.attr("style").unwrap_or("");
        let datum = |k: &str| style.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).and_then(|x| length(x.1.trim()));
        self.learn_vml(p);
        let own = vml::own_box(shape);
        let width = own.map(|b| b[2] as f32).or(datum("width")).unwrap_or(72.).clamp(1., 5000.);
        let height = own.map(|b| b[3] as f32).or(datum("height")).unwrap_or(72.).clamp(1., 5000.);
        let anchor = vml_anchor(shape, style).map(|a| {
            // Lines say where they are by their ends.
            let (x, y) = own.map_or((0., 0.), |b| (b[0] as f32, b[1] as f32));
            Anchor { x: a.x + x, y: a.y + y, ..a }
        });
        if shape.is("v:group") {
            return self.vml_drawing(shape, (width, height), anchor);
        }
        if let Some(t) = shape.child("v:textpath").filter(|t| t.attr("string").is_some()) {
            return Some(Ins::Label(Box::new(vml_label(shape, t, style, width, height))));
        }
        let text = shape.find("w:txbxContent");
        let object = p.n == "w:object";
        if !object && shape.child("v:imagedata").is_none() && shape.child("o:signatureline").is_none() {
            let e = self.vml_shape(shape, (0., 0.), (width as f64, height as f64))?;
            if text.is_none() || !shapes::is_text_box(&e) {
                return self.figure(&e, (width, height), anchor, "", shape.attr("alt").unwrap_or("").into());
            }
        }
        if let Some(t) = text {
            let fields = std::mem::take(&mut self.fields);
            let blocks = self.blocks(t);
            self.fields = fields;
            let on = |k: &str| !matches!(shape.attr(k), Some("f" | "false"));
            let background = on("filled").then(|| shape.attr("fillcolor").map_or("FFFFFF".into(), |c| vml_color(c).unwrap_or_else(|| "FFFFFF".into())));
            let fits = shape.find("v:textbox").and_then(|b| b.attr("style")).is_some_and(|b| ooxml::vml::styled_text(b, "mso-fit-shape-to-text") == Some("t"));
            let border = on("stroked").then(|| Border { width: shape.attr("strokeweight").and_then(length).unwrap_or(0.75).clamp(0., 100.), style: BorderStyle::Simple, color: shape.attr("strokecolor").and_then(vml_color).unwrap_or_else(|| "000000".into()), space: 0. });
            let [left, top, right, bottom] = vml::padding(shape);
            let padding = [top, right, bottom, left];
            return Some(Ins::TextBox(Box::new(TextBox { width, height, anchor, rise: 0., background, fill: None, border, padding, blocks, grows: fits, link: None, name: String::new(), kept: Default::default() })));
        }
        let signature = shape.child("o:signatureline").and_then(|e| ooxml::signature_line::SignatureLine::from_vml(|k| e.attr(k).or_else(|| e.attr(&format!("o:{k}"))).map(String::from))).map(Box::new);
        let rid = shape.find("v:imagedata").and_then(|i| i.attr("r:id")).unwrap_or_default();
        let middle = match (self.middle(rid), &signature) {
            (Some(m), _) => m,
            // LibreOffice may leave it without its picture.
            (None, Some(l)) => {
                let media = &mut self.doc.media;
                self.signatures.of(l, |b| {
                    media.push((format!("imagen{}.emf", media.len() + 1), b));
                    media.len() - 1
                })
            }
            _ => return None,
        };
        Some(Ins::Image(super::typography::vml_picture(shape, style, Image { middle, width, height, anchor: if object || signature.is_some() { anchor } else { None }, rise: 0., name: String::new(), description: shape.attr("alt").unwrap_or("").into(), washout: false, look: Default::default(), signature, map: None, kept: Default::default() })))
    }

    // ---------- Tables ----------

    fn table(&mut self, t: &E) -> Table {
        let mut r = Table::default();
        let pr = t.child("w:tblPr");
        if let Some(p) = pr {
            let of = |t, n| p.attr(n).map(|v| Kept::from_word(t, v)).unwrap_or_default();
            (r.kept, r.name) = (of(super::kept::TABLE, "ro:table"), of(super::kept::TABLE_NAME, "ro:name"));
            r.numbers = p.attr("ro:numbers") == Some("1");
            r.word = WordKept::from_word(&word_kept::TABLE, p);
        }
        let mut bt: [Option<Option<Border>>; 6] = Default::default();
        let chain = self.table_chain(pr.and_then(|p| val(p, "w:tblStyle")));
        let changed = |x: &E, k: &str| x.child(&format!("w:{k}Pr")).is_some_and(|p| p.child(&format!("w:{k}PrChange")).is_some());
        if changed(t, "tbl") || t.children("w:tr").any(|r| changed(r, "tr") || r.children("w:tc").any(|c| changed(c, "tc"))) {
            self.doc.warn(FORMAT_CHANGES);
        }
        if t.children("w:tr").flat_map(|r| r.children("w:tc")).filter_map(|c| c.child("w:tcPr")).any(|p| ["w:cellIns", "w:cellDel", "w:cellMerge"].iter().any(|n| p.child(n).is_some())) {
            self.doc.warn("Las columnas insertadas o eliminadas con el control de cambios se guardan en ODT sin marcar.");
        }
        let look = table_styles::Look::read(pr.and_then(|p| p.child("w:tblLook")));
        let mut margins = [None; 4];
        for s in &chain {
            for (a, b) in bt.iter_mut().zip(&s.borders) {
                if b.is_some() {
                    *a = b.clone();
                }
            }
            for (a, b) in margins.iter_mut().zip(s.margins) {
                *a = b.or(*a);
            }
        }
        if let Some(m) = pr.and_then(|p| p.child("w:tblCellMar")).map(table_styles::margins) {
            for (a, b) in margins.iter_mut().zip(m) {
                *a = b.or(*a);
            }
        }
        let usual = [0., 0., 5.4, 5.4];
        // Said also when the file does not: elsewhere the usual is no margin.
        let fill = Some([0, 1, 2, 3].map(|k| margins[k].unwrap_or(usual[k])));
        if let Some(pr) = pr {
            if let Some(p) = pr.child("w:tblpPr") {
                // The place is that of the letters of the first cell, before Word 2013.
                r.float = Some(super::floating_tables::Float::from_word(p, if self.indent_of_text { fill.map_or(5.4, |m| m[2]) } else { 0. }));
                if let Some(f) = &mut r.float {
                    f.never_over = val(pr, "w:tblOverlap") == Some("never");
                }
            }
            let text = |k: &str| val(pr, k).unwrap_or("").chars().take(4000).collect();
            (r.title, r.description) = (text("w:tblCaption"), text("w:tblDescription"));
            r.cell_spacing = pr.child("w:tblCellSpacing").filter(|s| s.attr("w:type") != Some("pct")).and_then(|s| s.attr("w:w")).and_then(tw).filter(|v| *v > 0.).map(|v| v.min(1000.));
            if let Some(b) = pr.child("w:tblBorders") {
                for (i, x) in table_borders(b).into_iter().enumerate() {
                    if x.is_some() {
                        bt[i] = x;
                    }
                }
            }
            if let Some(w) = pr.child("w:tblW") {
                r.percent = w.attr("w:w").filter(|_| w.attr("w:type") == Some("pct")).and_then(|v| match v.strip_suffix('%') {
                    Some(v) => v.trim().parse::<f32>().ok(),
                    None => v.trim().parse::<f32>().ok().map(|v| v / 50.),
                });
                r.percent = r.percent.filter(|v| *v > 0. && *v <= 100.);
                r.width = match w.attr("w:type") {
                    Some("pct") => w.attr("w:w").and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).map(|v| if w.attr("w:w").is_some_and(|s| s.ends_with('%')) { v / 100. } else { v / 5000. } * self.text_width),
                    Some("dxa") | None => w.attr("w:w").and_then(tw).filter(|v| *v > 0.),
                    _ => None,
                };
            }
            r.align = val(pr, "w:jc").map(|j| match j {
                "center" => Align::Center,
                "right" | "end" => Align::Right,
                _ => Align::Left,
            });
            r.space = ["ro:above", "ro:below"].map(|k| pr.attr(k).and_then(tw).unwrap_or(0.).clamp(0., 1000.));
            r.indent = pr.child("w:tblInd").and_then(|i| i.attr("w:w")).and_then(tw).filter(|v| *v != 0.);
            r.background = pr.child("w:shd").and_then(table_styles::shade);
            r.rtl = pr.child("w:bidiVisual").is_some_and(active);
            let styled = pr.child("w:tblStyle").is_some() && chain.iter().any(|s| s.indented);
            if self.indent_of_text && self.tables == 1 && (pr.child("w:tblInd").is_some() || styled) {
                r.indent = Some(r.indent.unwrap_or(0.) - fill.map_or(5.4, |m| m[2])).filter(|v| v.abs() > 0.05);
            }
        }
        if let Some(g) = t.child("w:tblGrid") {
            r.columns = g.children("w:gridCol").take(1000).map(|c| c.attr("w:w").and_then(tw).unwrap_or(0.).max(0.)).collect();
        }
        for c in t.elems().filter(|c| c.n.starts_with("w:bookmark") || c.n.starts_with("w:commentRange")) {
            self.between(c);
        }
        let mut rows: Vec<&E> = vec![];
        collect_rows(t, &mut rows);
        let n = rows.len();
        for (i, f) in rows.into_iter().enumerate() {
            let mut row = Row::default();
            let mut before = 0;
            if let Some(p) = f.child("w:trPr") {
                if let Some(h) = p.child("w:trHeight") {
                    row.height = h.attr("w:val").and_then(tw).filter(|v| *v > 0.).map(|v| (v, h.attr("w:hRule") == Some("exact")));
                }
                row.word = WordKept::from_word(&word_kept::ROW, p);
                row.header = p.child("w:tblHeader").is_some_and(active);
                row.cant_split = p.child("w:cantSplit").is_some_and(active);
                row.mark = mark_in(p, ["w:del"; 2], ["w:ins"; 2]);
                before = val(p, "w:gridBefore").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).min(63);
            }
            if before > 0 {
                row.cells.push(Cell { span: before, blocks: vec![Block::P(Paragraph::default())], ..Default::default() });
            }
            let mut cells: Vec<&E> = vec![];
            collect_cells(f, &mut cells);
            let m = cells.len();
            let mut col = before as usize;
            for (j, c) in cells.into_iter().enumerate() {
                let mut cell = Cell { fill, ..Default::default() };
                let at = table_styles::Place { row: i, rows: n, cell: j, cells: m, column: col };
                let pr = c.child("w:tcPr");
                if let Some(pr) = pr {
                    cell.span = val(pr, "w:gridSpan").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 63);
                    if let Some(v) = pr.child("w:vMerge") {
                        cell.vmerge = if v.attr("w:val") == Some("restart") { VMerge::Start } else { VMerge::Continue };
                    }
                    cell.background = pr.child("w:shd").and_then(table_styles::shade);
                    cell.word = WordKept::from_word(&word_kept::CELL, pr);
                    let of = |t, n| pr.attr(n).map(|v| Kept::from_word(t, v)).unwrap_or_default();
                    (cell.kept, cell.value) = (of(super::kept::CELL, "ro:cell"), of(super::kept::VALUE, "ro:value"));
                    cell.turn = match val(pr, "w:textDirection") {
                        Some("btLr" | "lr") => -1,
                        Some("tbRl" | "tbRlV" | "rl" | "rlV" | "tbLrV" | "lrV") => 1,
                        _ => 0,
                    };
                    cell.valign = val(pr, "w:vAlign").map(table_styles::vertical);
                    if let Some(m) = pr.child("w:tcMar") {
                        let b = fill.unwrap_or([0., 0., 5.4, 5.4]);
                        let v = |k: &str, k2: &str, d: f32| m.child(k).or(m.child(k2)).and_then(|x| x.attr("w:w")).and_then(tw).unwrap_or(d);
                        cell.fill = Some([v("w:top", "w:top", b[0]), v("w:bottom", "w:bottom", b[1]), v("w:left", "w:start", b[2]), v("w:right", "w:end", b[3])]);
                    }
                }
                // The table borders are distributed over the cells, as ODF wants them.
                let end = col + cell.span as usize >= r.columns.len().max(1) || j + 1 == m;
                let mut b: Borders = [
                    if i == 0 { bt[0].clone() } else { bt[4].clone() },
                    if i + 1 == n { bt[1].clone() } else { bt[4].clone() },
                    if col == 0 { bt[2].clone() } else { bt[5].clone() },
                    if end { bt[3].clone() } else { bt[5].clone() },
                ];
                let layer = self.cell_layer(&chain, look, at);
                let own = pr.and_then(|p| p.child("w:tcBorders")).map(table_borders).unwrap_or_default();
                for x in [&layer.borders, &own] {
                    for k in 0..4 {
                        if x[k].is_some() {
                            b[k] = x[k].clone();
                        }
                    }
                }
                cell.borders = b;
                cell.blocks = self.blocks(c);
                self.dress(layer, &mut cell, pr.is_some_and(|p| p.child("w:shd").is_some()));
                if cell.background == r.background {
                    // It is seen through it.
                    cell.background = None;
                }
                if cell.blocks.is_empty() {
                    cell.blocks.push(Block::P(Paragraph::default()));
                }
                col += cell.span as usize;
                row.cells.push(cell);
            }
            r.rows.push(row);
        }
        let n = r.rows.iter().map(|f| f.cells.iter().map(|c| c.span as usize).sum::<usize>()).max().unwrap_or(0);
        if r.columns.len() < n {
            let is_missing = (r.width.unwrap_or(self.text_width) - r.columns.iter().sum::<f32>()).max(20. * (n - r.columns.len()) as f32) / (n - r.columns.len()) as f32;
            r.columns.resize(n, is_missing);
        }
        r
    }
}

/// `#rrggbb`, `#rgb` or one of the usual names, as `RRGGBB`.
pub(super) fn vml_color(c: &str) -> Option<String> {
    ooxml::vml::color(c).map(|c| format!("{c:06X}"))
}
/// Where a floating VML shape is; `None` if it goes in the line.
fn vml_anchor(shape: &E, style: &str) -> Option<Anchor> {
    let datum = |k: &str| style.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).map(|x| x.1.trim());
    (datum("position") == Some("absolute")).then(|| {
        let rel = |k: &str| datum(k).unwrap_or("text");
        let al = |k: &str| match datum(k) {
            Some("center") => Some(1),
            Some("left" | "top") => Some(0),
            Some("right" | "bottom") => Some(2),
            _ => None,
        };
        Anchor {
            x: datum("margin-left").and_then(length).unwrap_or(0.),
            y: datum("margin-top").and_then(length).unwrap_or(0.),
            rel_h: match rel("mso-position-horizontal-relative") {
                "page" => RelH::Page,
                "margin" => RelH::Margin,
                "left-margin-area" => RelH::StartMargin,
                "right-margin-area" => RelH::EndMargin,
                "inner-margin-area" => RelH::Inside,
                "outer-margin-area" => RelH::Outside,
                _ => RelH::Column,
            },
            rel_v: match rel("mso-position-vertical-relative") {
                "page" => RelV::Page,
                "margin" => RelV::Margin,
                "top-margin-area" => RelV::TopMargin,
                "bottom-margin-area" => RelV::BottomMargin,
                _ => RelV::Paragraph,
            },
            h_align: al("mso-position-horizontal").map(|k| [HAlign::Left, HAlign::Center, HAlign::Right][k]),
            v_align: al("mso-position-vertical").map(|k| [VAlign::Top, VAlign::Center, VAlign::Bottom][k]),
            fitting: match shape.child("w10:wrap").and_then(|w| w.attr("type")) {
                Some("square" | "tight" | "through") => Wrap::Square,
                Some("topAndBottom") => Wrap::TopAndBottom,
                _ if datum("z-index").is_some_and(|z| z.starts_with('-')) => Wrap::Behind,
                _ => Wrap::InFront,
            },
            side: WrapSide::Both,
            margin: [0.; 4],
            depth: None,
            contour: shape.child("w10:wrap").and_then(|w| w.attr("type")).filter(|t| matches!(*t, "tight" | "through")).map(|t| {
                let through = t == "through";
                Arc::new(shape.attr("wrapcoords").and_then(|c| Contour::of_vml(c, through)).unwrap_or(Contour { through, ..Contour::whole() }))
            }),
        }
    })
}
/// A VML text path (watermark or old WordArt), with its place on the page.
fn vml_label(shape: &E, t: &E, style: &str, width: f32, height: f32) -> Label {
    let datum = |k: &str| style.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).map(|x| x.1.trim());
    let text: String = t.attr("string").unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect();
    let font = t.attr("style").unwrap_or("").split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == "font-family")).map(|x| x.1.trim().trim_matches(['"', '\'']).to_string()).filter(|f| !f.is_empty()).unwrap_or_else(|| "Calibri".into());
    let color = shape.attr("fillcolor").and_then(vml_color).unwrap_or_else(|| "C0C0C0".into());
    let opacity = shape.child("v:fill").and_then(|f| f.attr("opacity")).and_then(|o| {
        let o = o.trim();
        let x = if let Some(f) = o.strip_suffix('f') { f.parse::<f32>().ok()? / 65536. } else if let Some(p) = o.strip_suffix('%') { p.parse::<f32>().ok()? / 100. } else { o.parse::<f32>().ok()? };
        x.is_finite().then_some(x.clamp(0., 1.))
    });
    let rotation = datum("rotation").and_then(|r| r.trim_end_matches("fd").parse::<f32>().ok()).filter(|g| g.is_finite()).map_or(0., |g| {
        let g = (-g).rem_euclid(360.);
        if g > 180. { g - 360. } else { g }
    });
    let anchor = vml_anchor(shape, style);
    let watermark = shape.attr("id").is_some_and(|i| i.starts_with("PowerPlusWaterMarkObject"));
    Label { text, font, color, opacity: opacity.unwrap_or(1.), rotation, width, height, anchor, watermark }
}

fn collect_rows<'a>(t: &'a E, v: &mut Vec<&'a E>) {
    for x in t.elems() {
        match x.n.as_str() {
            "w:tr" => v.push(x),
            "w:sdt" => {
                if let Some(c) = x.child("w:sdtContent") {
                    collect_rows(c, v)
                }
            }
            "w:customXml" => collect_rows(x, v),
            _ => {}
        }
    }
}
fn collect_cells<'a>(t: &'a E, v: &mut Vec<&'a E>) {
    for x in t.elems() {
        match x.n.as_str() {
            "w:tc" => v.push(x),
            "w:sdt" => {
                if let Some(c) = x.child("w:sdtContent") {
                    collect_cells(c, v)
                }
            }
            "w:customXml" => collect_cells(x, v),
            _ => {}
        }
    }
}

/// Lists that change some level of their definition, each read as one more.
const MAX_OWN_LISTS: usize = 1000;
/// The mark of a note goes separately in ODF: drops the space that follows it.
fn after_mark(body: &mut [Block]) {
    let Some(Block::P(p)) = body.first_mut() else { return };
    if matches!(p.ins.first(), Some(Ins::Tab { .. })) {
        p.ins.remove(0);
    }
    if let Some(Ins::Text { t, .. }) = p.ins.first_mut() {
        if t.starts_with(' ') {
            t.remove(0);
        }
    }
    if matches!(p.ins.first(), Some(Ins::Text { t, .. }) if t.is_empty()) {
        p.ins.remove(0);
    }
}
/// The branch of `mc:AlternateContent` that we understand; `chart` says if a chart of Office 2016 can be drawn.
fn choose(x: &E, chart: impl FnOnce(&E) -> bool) -> Option<&E> {
    let choice = x.children("mc:Choice").find(|c| c.attr("Requires").is_some_and(|r| r.split_whitespace().all(|p| matches!(p, "wps" | "wpg" | "wpc" | "w14" | "w15" | "wp14" | "a14" | "cx1" | "cx2" | "cx3" | "cx4" | "cx5" | "cx6" | "cx7" | "cx8"))));
    let choice = choice.filter(|c| c.find("cx:chart").is_none_or(chart) || x.child("mc:Fallback").is_none());
    choice.or(x.child("mc:Fallback"))
}

fn math_text(e: &E, o: &mut String) {
    if e.is("m:t") {
        o.push_str(&e.text());
    }
    e.elems().for_each(|x| math_text(x, o));
}

fn set_text(o: &mut Vec<Ins>, s: String, style: Option<String>, pc: PropC) {
    if s.is_empty() {
        return;
    }
    if let Some(Ins::Text { t, style: e, pc: p }) = o.last_mut() {
        if *e == style && *p == pc {
            t.push_str(&s);
            return;
        }
    }
    o.push(Ins::Text { t: s, style, pc });
}
fn texts(v: &[Ins]) -> String {
    v.iter()
        .filter_map(|i| match i {
            Ins::Text { t, .. } => Some(t.as_str()),
            Ins::Tab { .. } => Some("\t"),
            _ => None,
        })
        .collect()
}

/// Author and date of a tracked change, with its note.
fn who(x: &E) -> (String, String) {
    let date = x.attr("w:date").unwrap_or("").trim_end_matches('Z');
    (x.attr("w:author").unwrap_or("").into(), super::model::date_with_note(date, x.attr("ro:note").unwrap_or("")))
}
/// The mark of an end of paragraph or of a row, which may have been inserted and deleted.
fn mark_in(x: &E, deleted: [&str; 2], inserted: [&str; 2]) -> Option<Box<Mark>> {
    let of = |names: [&str; 2]| names.iter().find_map(|n| x.child(n)).map(who);
    let ins = of(inserted);
    Some(Box::new(match of(deleted) {
        Some((author, date)) => Mark { kind: ChangeKind::Deleted, author, date, inserted: ins.map(Box::new) },
        None => {
            let (author, date) = ins?;
            Mark { kind: ChangeKind::Insertion, author, date, inserted: None }
        }
    }))
}
/// Said once, however many there are.
pub(super) const FORMAT_CHANGES: &str = "Los cambios de formato registrados se guardan ya aceptados.";
const FIELDS: &str = "Los campos que el formato no tiene se guardan como el texto que enseñan.";
/// An index, or one that is only around an object or a reference in the text of an index.
fn apart(instr: &str) -> bool {
    let name = instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
    name.is_empty() || super::references::word_index(instr).is_some() || matches!(name.as_str(), "PAGEREF" | "REF" | "TOC" | "EMBED" | "SHAPE")
}
/// A `FILENAME` with all the path.
pub(super) fn with_path(field: &str) -> bool {
    let mut w = field.split_whitespace();
    w.next().is_some_and(|n| n.eq_ignore_ascii_case("FILENAME")) && w.any(|x| x.eq_ignore_ascii_case("\\p"))
}
use super::forms::is_locked;
/// If it goes as the text that it shows, inside what says which one it is: LibreOffice would count it
/// again. The numbers of the captions are still counted, for those that come next and the indexes.
fn stays(f: &Field, lock: Option<&str>) -> bool {
    is_locked(lock) && !matches!(f, Field::Sequence(_))
}
/// The instruction of a field; that of a date that is locked, as the fixed one that OpenDocument has.
fn as_locked<'a>(instr: &'a str, lock: Option<&str>) -> std::borrow::Cow<'a, str> {
    let name = instr.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
    let element = match name.as_str() {
        "DATE" => "text:date",
        "TIME" => "text:time",
        _ => return instr.into(),
    };
    if !is_locked(lock) {
        return instr.into();
    }
    ooxml::word_fields::odf_field(element, std::iter::once(("text:fixed".into(), "true".into()))).into()
}
/// If a field that ODF has says something else that it has not: how its letters are, for example.
fn says_more(instr: &str) -> bool {
    let w = ooxml::word_fields::words(instr);
    let is = |x: &str, v: &[&str]| v.iter().any(|v| x.eq_ignore_ascii_case(v));
    let letters = w.windows(2).any(|p| p[0] == "\\*" && is(&p[1], &["upper", "lower", "firstcap", "caps", "charformat", "cardtext", "ordtext", "dollartext", "ordinal", "hex"]));
    let name = w.first().map_or("", |n| n.as_str());
    let own: &[&str] = match () {
        _ if is(name, &["MERGEFIELD"]) => &["\\b", "\\f", "\\v", "\\#", "\\@"],
        _ if is(name, &["NUMPAGES", "NUMWORDS"]) => &["\\#"],
        _ if is(name, &["DATE", "TIME", "CREATEDATE", "SAVEDATE"]) => &["\\h", "\\s"],
        _ if is(name, &["FILENAME"]) => &["\\p"],
        _ => &[],
    };
    letters || w.iter().skip(1).any(|x| is(x, own))
}
/// The format of a date.
fn picture(instr: &str) -> Option<String> {
    let w = ooxml::word_fields::words(instr);
    w.iter().position(|x| x == "\\@").and_then(|i| w.get(i + 1)).filter(|p| !p.is_empty()).map(|p| ooxml::word_fields::date_picture(p))
}
fn field_kind(instr: &str) -> Option<Field> {
    if let Some(f) = instr.trim_start().strip_prefix('=') {
        return Some(Field::Formula(f.trim().chars().take(500).collect()));
    }
    let p = instr.split_whitespace().next()?.to_ascii_uppercase();
    Some(match p.as_str() {
        "PAGE" => super::properties::number_switch(instr).map_or(Field::Page, Field::PageAs),
        "CREATEDATE" | "SAVEDATE" => Field::Made(p == "SAVEDATE", picture(instr)),
        "NUMPAGES" => super::properties::number_switch(instr).filter(|f| *f != "decimal").map_or(Field::Pages, Field::PagesAs),
        "DATE" | "TIME" => {
            let picture = picture(instr);
            if p == "DATE" { Field::Date(picture) } else { Field::Hour(picture) }
        }
        "TITLE" => Field::Title,
        // Only the ones ODF has: the text of a heading, named by its level.
        "STYLEREF" => {
            let w = ooxml::word_fields::words(instr);
            let level = w.get(1)?.parse().ok().filter(|n| (1..=9).contains(n))?;
            let switches: Vec<&str> = w.iter().skip(2).filter(|x| x.starts_with('\\') && *x != "\\*").map(|x| x.as_str()).collect();
            match switches[..] {
                [] => Field::Chapter(level),
                ["\\s"] => Field::ChapterNumber(level),
                _ => return None,
            }
        }
        "INFO" => return instr.trim_start().get(4..).map(str::trim_start).filter(|r| !r.get(..4).is_some_and(|n| n.eq_ignore_ascii_case("INFO"))).and_then(field_kind),
        "SUBJECT" => Field::Subject,
        "AUTHOR" => Field::Author,
        k if super::properties::word_field(k).is_some() => Field::Info(super::properties::word_field(k)?),
        "FILENAME" => Field::File,
        "NUMWORDS" => Field::Words,
        "MERGEFIELD" => Field::Merge(ooxml::word_fields::words(instr).into_iter().nth(1).filter(|n| !n.starts_with('\\') && !n.is_empty())?),
        "NEXT" => Field::Next,
        "SEQ" if ooxml::word_fields::words(instr).iter().any(|x| x == "\\h") => return None,
        "SEQ" => Field::Sequence(Sequence::from_word(instr)?),
        "REF" | "PAGEREF" | "NOTEREF" | "CITATION" => super::references::word_field(instr)?,
        "XE" => {
            Field::IndexEntry { levels: ooxml::word_fields::xe_levels(instr)?, strong: ooxml::word_fields::xe_is_main(instr), more: ooxml::word_fields::xe_more(instr) }
        }
        "TC" => {
            let (text, level, index) = ooxml::word_fields::parse_tc(instr)?;
            Field::TocEntry { text, level, index }
        }
        // One that ODF cannot say is what it shows, with the fields that has.
        _ => return super::user_fields::word_field(instr).filter(|f| !matches!(f, Field::If(c) if !super::user_fields::fits_odf(c))),
    })
}
/// The name of a sequence, as a safe identifier for both formats.
pub(super) fn sequence_name(s: &str) -> Option<String> {
    let n: String = s.trim_matches('"').chars().filter(|c| c.is_alphanumeric() || *c == '_').take(40).collect();
    (!n.is_empty()).then_some(n)
}
fn field_link(instr: &str) -> Option<Link> {
    let w = ooxml::word_fields::words(instr);
    let mut w = w.iter();
    if !w.next()?.eq_ignore_ascii_case("HYPERLINK") {
        return None;
    }
    let (mut to, mut inside) = (String::new(), None);
    let (mut tip, mut window) = (None, None);
    while let Some(x) = w.next() {
        match x.to_ascii_lowercase().as_str() {
            "\\n" => window = Some("_blank"),
            "\\l" => inside = w.next().filter(|a| !a.is_empty()),
            "\\o" => tip = w.next().map(|t| t.trim_matches('"')),
            "\\t" => window = w.next().map(|t| t.trim_matches('"')),
            s if s.starts_with('\\') && s.len() == 2 => {}
            _ if to.is_empty() => to = x.trim_matches('"').to_string(),
            _ => {}
        }
    }
    if let Some(a) = inside.filter(|_| !to.contains('#')) {
        to = format!("{to}#{a}");
    }
    (!to.is_empty()).then(|| Link::new(to, tip, window))
}

const CONTROLS: &str = "Los controles de contenido que abarcan varios párrafos o se repiten se guardan en ODT como lo que tienen dentro.";
/// A shape with what is said of where it is.
fn framed(i: Option<Ins>, kept: super::kept::FrameKept) -> Option<Ins> {
    i.map(|mut i| {
        if let Ins::Figure(f) = &mut i {
            f.kept = kept;
        }
        i
    })
}

/// Bullets from symbol fonts (Unicode private use area) to normal characters.
fn bullet(s: &str, font: &str) -> String {
    let c = s.chars().next().unwrap_or('•');
    if let Some(c) = ooxml::symbol_fonts::known(font, c) {
        return c.to_string();
    }
    let r = match c as u32 {
        0xF0B7 | 0xF0A8 | 0xF09F => '•',
        0xF0A7 | 0xF06E => '▪',
        0xF0D8 | 0xF0E8 => '➢',
        0xF076 => '❖',
        0xF0FC => '✓',
        0xF0A1 => '○',
        0xF02D => '–',
        0xE000..=0xF8FF => '•',
        _ if s == "o" => '◦',
        _ => return s.to_string(),
    };
    r.to_string()
}

pub fn para_props_of(p: &E) -> PropP {
    let mut r = PropP::default();
    for x in p.elems() {
        match x.n.as_str() {
            "w:jc" => {
                r.align = x.attr("w:val").map(|v| match v {
                    "center" => Align::Center,
                    "right" | "end" => Align::Right,
                    "both" if x.attr("ro:last") == Some("center") => Align::JustCenter,
                    "both" | "lowKashida" | "mediumKashida" | "highKashida" => Align::Just,
                    "distribute" => Align::JustAll,
                    "thaiDistribute" => Align::JustThai,
                    _ => Align::Left,
                })
            }
            "w:ind" => {
                r.left = x.attr("w:left").or(x.attr("w:start")).and_then(tw);
                r.right = x.attr("w:right").or(x.attr("w:end")).and_then(tw);
                r.first_line = x.attr("w:hanging").and_then(tw).map(|v| -v).or_else(|| x.attr("w:firstLine").and_then(tw));
            }
            "w:spacing" => {
                r.before = x.attr("w:before").and_then(tw);
                r.after = x.attr("w:after").and_then(tw);
                if x.attr("w:beforeAutospacing").is_some_and(|v| v == "1" || v == "true") {
                    r.before = Some(14.);
                }
                if x.attr("w:afterAutospacing").is_some_and(|v| v == "1" || v == "true") {
                    r.after = Some(14.);
                }
                if let Some(l) = x.attr("w:line").and_then(tw).map(|v| v * 20.) {
                    r.line_spacing = Some(match x.attr("w:lineRule") {
                        Some("exact") => LineRule::Exact(l / 20.),
                        Some("atLeast") => LineRule::AtLeast(l / 20.),
                        _ => LineRule::Prop((l / 240.).clamp(0.1, 10.)),
                    });
                    // As in `document`: only while what stands for it is the same.
                    let added = x.attr("ro:added").and_then(|a| a.split_once('/')).filter(|a| a.1.parse() == Ok(l)).and_then(|a| tw(a.0));
                    if let (Some(v), Some(LineRule::Prop(_))) = (added.filter(|v| *v >= 0.), r.line_spacing) {
                        r.line_spacing = Some(LineRule::Added(v.min(1500.), l / 240.));
                    }
                }
            }
            "w:tabs" => {
                r.tabs = Some(
                    x.children("w:tab")
                        .filter_map(|t| {
                            let kind = match t.attr("w:val")? {
                                "center" => TabKind::Center,
                                "right" | "end" => TabKind::Right,
                                "decimal" => TabKind::Decimal,
                                "left" | "start" | "num" => TabKind::Left,
                                "clear" => TabKind::Clear,
                                _ => return None,
                            };
                            let fill = match t.attr("w:leader") {
                                Some("dot") => Some('.'),
                                Some("hyphen") => Some('-'),
                                Some("underscore" | "heavy") => Some('_'),
                                Some("middleDot") => Some('·'),
                                _ => t.attr("ro:leader").and_then(|c| c.chars().next()),
                            };
                            Some(Tab { pos: t.attr("w:pos").and_then(tw)?, kind, fill, sign: t.attr("ro:char").and_then(|c| c.chars().next()) })
                        })
                        .take(64)
                        .collect(),
                )
            }
            "w:keepNext" => r.keep_next = Some(active(x)),
            "w:keepLines" => r.keep_lines = Some(active(x)),
            "w:widowControl" => r.widow_control = Some(active(x)),
            "w:contextualSpacing" => r.contextual = Some(active(x)),
            "w:snapToGrid" => r.grid = Some(active(x)),
            "ro:spaces" => r.word_spaces = Some(["min", "wanted", "max"].map(|k| x.attr(k).and_then(|v| v.parse::<u16>().ok()).unwrap_or(0).min(1000))).filter(|v| *v != [0; 3]),
            "w:pageBreakBefore" => r.page_break_before = Some(active(x)),
            "w:bidi" => r.rtl = Some(active(x)),
            "w:shd" => {
                let color = table_styles::shade(x);
                r.gradient = x.attr("ro:gradient").filter(|_| color.is_some()).and_then(ooxml::shade::Gradient::from_word).map(Arc::new);
                r.background = Some(color.unwrap_or_else(|| "transparent".into()));
            }
            "w:pBdr" => {
                let b = table_borders(x);
                r.borders = Some([b[0].clone(), b[1].clone(), b[2].clone(), b[3].clone()]);
                r.between = x.child("w:between").map(border_of);
                r.box_shadow = x.elems().filter(|k| !k.is("w:between")).filter_map(|k| k.attr("w:shadow")).map(|v| matches!(v, "1" | "true" | "on")).reduce(|a, b| a || b);
            }
            "ro:odf" => {
                let of = |n: &str, t| x.attr(n).map(|v| Kept::from_word(t, v)).unwrap_or_default();
                (r.kept, r.breaks, r.cap) = (of("p", super::kept::PARAGRAPH), of("h", super::kept::BREAKS), of("c", super::kept::CAP));
            }
            "w:outlineLvl" => r.outline = x.attr("w:val").and_then(|v| v.parse::<u8>().ok()).map(|v| if v < 9 { v + 1 } else { 0 }),
            _ => super::typography::docx_paragraph(x, &mut r),
        }
    }
    r.word = WordKept::from_word(&word_kept::PARAGRAPH, p);
    r
}

/// Top, bottom, left, right, between rows and between columns.
fn table_borders(b: &E) -> [Option<Option<Border>>; 6] {
    let mut r: [Option<Option<Border>>; 6] = Default::default();
    for (i, ks) in [["w:top", "w:top"], ["w:bottom", "w:bottom"], ["w:left", "w:start"], ["w:right", "w:end"], ["w:insideH", "w:insideH"], ["w:insideV", "w:insideV"]].iter().enumerate() {
        if let Some(x) = b.child(ks[0]).or(b.child(ks[1])) {
            r[i] = Some(border_of(x));
        }
    }
    r
}
pub(super) fn border_of(x: &E) -> Option<Border> {
    let v = x.attr("w:val").unwrap_or("single");
    if matches!(v, "nil" | "none") {
        return None;
    }
    Some(Border {
        width: x.attr("w:sz").and_then(|s| s.parse::<f32>().ok()).map_or(0.5, |s| (s / 8.).max(0.25)),
        style: match v {
            "double" => BorderStyle::Double,
            "dotted" => BorderStyle::Points,
            "dashed" => BorderStyle::Dashed,
            v => super::borders::from_word(v).map_or(BorderStyle::Simple, BorderStyle::Other),
        },
        color: x.attr("w:color").filter(|c| c.len() == 6).unwrap_or("000000").to_ascii_uppercase(),
        space: x.attr("w:space").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.),
    })
}
