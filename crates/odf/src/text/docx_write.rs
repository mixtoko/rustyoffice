//! Neutral model to DOCX.
use super::dom::xml_escape;
use super::model::*;
use super::word_kept::{self, put_from};
use std::collections::HashMap;
use std::fmt::Write;

mod shapes;

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const T: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
/// Where Word starts to count what goes over what.
const BASE_DEPTH: u32 = 251_658_240;
const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NAMESPACES: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\" xmlns:wp14=\"http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing\" xmlns:ro=\"urn:rustyoffice:odf\" mc:Ignorable=\"w14 wp14 ro\"";

/// Known style names: ODF, Word identifier and Word name.
pub const KNOWN: &[(&str, &str, &str)] = &[
    ("Standard", "Normal", "Normal"),
    ("Heading", "Heading", "Heading"),
    ("Heading_20_1", "Heading1", "heading 1"),
    ("Heading_20_2", "Heading2", "heading 2"),
    ("Heading_20_3", "Heading3", "heading 3"),
    ("Heading_20_4", "Heading4", "heading 4"),
    ("Heading_20_5", "Heading5", "heading 5"),
    ("Heading_20_6", "Heading6", "heading 6"),
    ("Heading_20_7", "Heading7", "heading 7"),
    ("Heading_20_8", "Heading8", "heading 8"),
    ("Heading_20_9", "Heading9", "heading 9"),
    ("Title", "Title", "Title"),
    ("Subtitle", "Subtitle", "Subtitle"),
    ("Text_20_body", "BodyText", "Body Text"),
    ("Footnote", "FootnoteText", "footnote text"),
    ("Endnote", "EndnoteText", "endnote text"),
    ("Header", "Header", "header"),
    ("Footer", "Footer", "footer"),
    ("Caption", "Caption", "caption"),
    ("Quotations", "Quote", "Quote"),
    ("List_20_Paragraph", "ListParagraph", "List Paragraph"),
    ("Internet_20_link", "Hyperlink", "Hyperlink"),
    ("Footnote_20_Symbol", "FootnoteReference", "footnote reference"),
    ("Endnote_20_Symbol", "EndnoteReference", "endnote reference"),
    ("Contents_20_1", "TOC1", "toc 1"),
    ("Contents_20_2", "TOC2", "toc 2"),
    ("Contents_20_3", "TOC3", "toc 3"),
];

fn tw(v: f32) -> i64 {
    (v * 20.).round() as i64
}
fn emu(v: f32) -> i64 {
    (v * 12700.).round() as i64
}

/// The threads of the comments, whose type is not among the usual ones.
const EXTENDED: &str = "commentsExtended";

#[derive(Default)]
struct Rels {
    v: Vec<(String, String, String, bool)>,
    media: HashMap<usize, String>,
}
impl Rels {
    fn set(&mut self, kind: &str, target: &str, external: bool) -> String {
        let id = format!("rId{}", self.v.len() + 1);
        self.v.push((id.clone(), kind.into(), target.into(), external));
        id
    }
    fn xml(&self) -> String {
        let mut o = format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (id, t, d, ext) in &self.v {
            if t == EXTENDED {
                let _ = write!(o, "<Relationship Id=\"{id}\" Type=\"http://schemas.microsoft.com/office/2011/relationships/{t}\" Target=\"{d}\"/>");
                continue;
            }
            let base = if t.starts_with("http") { String::new() } else { format!("{R}/") };
            let _ = write!(o, "<Relationship Id=\"{id}\" Type=\"{base}{t}\" Target=\"{}\"{}/>", xml_escape(d), if *ext { " TargetMode=\"External\"" } else { "" });
        }
        o + "</Relationships>"
    }
}

/// Colour of the pages. In a DOCX all have the same.
fn page_color(d: &Doc) -> Option<&String> {
    d.sections.iter().find_map(|s| s.page.background.as_ref())
}

/// Where the text being written is: a DOCX for other programs has notes only in the text, and no
/// comments in its headers and notes.
#[derive(Clone, Copy, PartialEq)]
enum Inside {
    Text,
    Box,
    Apart,
}
struct DocxWriter<'a> {
    d: &'a Doc,
    inside: Inside,
    /// There are notes or comments where other programs do not have them: it is said in the settings,
    /// for whoever writes the DOCX to a file.
    anywhere: bool,
    /// The styles that give a list.
    in_lists: std::collections::HashSet<String>,
    ids: HashMap<String, String>,
    nums: String,
    others: bool,
    instances: HashMap<(usize, u32), u32>,
    /// The count of each of them, and the last one of each list.
    counts: HashMap<(usize, u32), [Option<u32>; 9]>,
    last_list: HashMap<usize, u32>,
    used: std::collections::HashSet<usize>,
    next_num: u32,
    notes: String,
    n_footnotes: u32,
    endnotes: String,
    n_endnotes: u32,
    docpr: u32,
    /// Those of the shapes that some line is glued to, by their number, and that of the drawing to come.
    glued_numbers: HashMap<u32, u32>,
    /// How much of the shapes is still read to find the outline that the text follows, in bytes.
    outlined: usize,
    own_number: Option<u32>,
    /// The areas of the picture that goes next in a drawing.
    map: Option<Box<ooxml::image_map::ImageMap>>,
    /// What the ODT said of it, and what a DOCX did.
    kept: String,
    framed: WordKept,
    marks: HashMap<String, u32>,
    next_bookmark: u32,
    change: Option<(usize, Mark)>,
    /// What closes the text with a phonetic guide that is being written.
    ruby: String,
    /// What goes before and after the result of the field that comes, when it has a guide over it.
    guided: Option<(String, String)>,
    /// The change that is all of it, which goes around it and not inside.
    ruby_change: Option<usize>,
    /// The tracked change of format of the text being written, and how many there have been.
    format: Option<(String, Option<String>)>,
    formats: u32,
    /// Letters of the notes of the changes written so far.
    said: std::cell::Cell<usize>,
    /// What goes at the start of the next paragraph (the mark of a note).
    prefix: Option<String>,
    /// If the paragraph being written has another one after it.
    followed: bool,
    /// The blocks that are written next are followed by a paragraph: those of an index.
    then: bool,
    /// The tracked change of its end.
    end: String,
    parts: Vec<(String, String, Rels)>,
    /// Written already, with the pages that each is for and its name.
    headers: Vec<(Vec<Block>, u8, String)>,
    even_pages: bool,
    /// Whether a section already written has headers, and footers: the ones after it would take them.
    had_header: [bool; 2],
    /// The same, one for the pages that have no other.
    had_usual: [bool; 2],
    /// Relationships of the footnotes and endnotes (their images and links).
    notes_rels: Rels,
    endnotes_rels: Rels,
    charts: Vec<Chart>,
    objects: Vec<crate::objects::Object>,
    /// The one of the next picture.
    object: Option<crate::objects::Object>,
    sections: super::named_sections::Controls,
    tabs: HashMap<String, std::rc::Rc<Vec<Tab>>>,
    by_id: HashMap<&'a str, &'a Style>,
}

pub fn write(d: &Doc) -> Result<Vec<u8>, String> {
    write_for(d, false)
}
/// The same; `others` if it goes as it is to other programs.
pub fn write_for(d: &Doc, others: bool) -> Result<Vec<u8>, String> {
    let mut e = DocxWriter {
        d,
        others,
        inside: Inside::Text,
        anywhere: false,
        in_lists: d.styles_in_lists(),
        ids: HashMap::new(),
        nums: String::new(),
        instances: HashMap::new(),
        counts: HashMap::new(),
        last_list: HashMap::new(),
        used: Default::default(),
        next_num: 1,
        notes: String::new(),
        n_footnotes: 0,
        endnotes: String::new(),
        n_endnotes: 0,
        docpr: 1,
        glued_numbers: HashMap::new(),
        outlined: 20_000_000,
        own_number: None,
        map: None,
        kept: String::new(),
        framed: Default::default(),
        marks: HashMap::new(),
        next_bookmark: 1,
        change: None,
        ruby: String::new(),
        guided: None,
        ruby_change: None,
        format: None,
        formats: 0,
        said: Default::default(),
        prefix: None,
        followed: false,
        then: false,
        end: String::new(),
        parts: vec![],
        headers: vec![],
        had_header: [false; 2],
        had_usual: [false; 2],
        even_pages: d.sections.iter().any(|s| s.page.header.even_pages.is_some() || s.page.footer.even_pages.is_some()),
        notes_rels: Rels::default(),
        endnotes_rels: Rels::default(),
        charts: vec![],
        objects: vec![],
        object: None,
        sections: Default::default(),
        tabs: HashMap::new(),
        by_id: d.by_id(),
    };
    e.assign_ids();
    let styles = e.styles();
    let mut rels = Rels::default();
    for (n, _) in &d.behind {
        rels.set("image", &format!("media/{n}"), false);
    }
    let mut body = String::with_capacity(1 << 16);
    let n = d.sections.len();
    let mut open = vec![];
    for (i, s) in d.sections.iter().enumerate() {
        let sect = e.sect(s, i == 0, &mut rels);
        if i + 1 < n {
            // The section ends in its last paragraph; if it ends in a table or in an empty line, in an empty one.
            open = super::named_sections::left_open(&open, &s.blocks);
            match s.blocks.split_last() {
                // A named section cannot hold it.
                Some((Block::P(p), rest)) if open.is_empty() && !p.only_ends(rest.last()) && !s.line => {
                    e.then = true;
                    e.blocks(rest, &mut body, &mut rels);
                    e.paragraph(p, &mut body, &mut rels, Some(&sect));
                }
                _ => {
                    e.blocks(&s.blocks, &mut body, &mut rels);
                    e.sections.cut(&mut body);
                    // As low as it can be: a table may fill its page, as in an envelope.
                    let _ = write!(body, "<w:p ro:end=\"1\"><w:pPr><w:widowControl w:val=\"0\"/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/><w:ind w:left=\"0\" w:right=\"0\" w:firstLine=\"0\"/><w:rPr><w:sz w:val=\"2\"/></w:rPr>{sect}</w:pPr></w:p>");
                }
            }
        } else {
            e.blocks(&s.blocks, &mut body, &mut rels);
            while !e.sections.is_empty() {
                e.sections.close(&mut body);
            }
            if !super::named_sections::any_visible(d.sections.iter().flat_map(|s| &s.blocks)) {
                body.push_str("<w:p/>");
            }
            body.push_str(&sect);
        }
    }
    let document = format!("{X}<w:document {NAMESPACES}>{}<w:body>{body}</w:body></w:document>", page_color(d).map(|c| format!("<w:background w:color=\"{c}\"/>")).unwrap_or_default());
    let mut parts: Vec<(String, Vec<u8>)> = vec![];
    let mut kinds = String::new();
    let overlay = |p: &str, t: &str, kinds: &mut String| {
        let _ = write!(kinds, "<Override PartName=\"/word/{p}\" ContentType=\"{t}\"/>");
    };
    overlay("document.xml", &format!("{T}.document.main+xml"), &mut kinds);
    rels.set("styles", "styles.xml", false);
    parts.push(("word/styles.xml".into(), styles.into_bytes()));
    overlay("styles.xml", &format!("{T}.styles+xml"), &mut kinds);
    rels.set("settings", "settings.xml", false);
    parts.push(("word/settings.xml".into(), e.settings().into_bytes()));
    overlay("settings.xml", &format!("{T}.settings+xml"), &mut kinds);
    if let Some(m) = &d.merge_source {
        let mut r = Rels::default();
        r.set("mailMergeSource", &m.url, true);
        parts.push(("word/_rels/settings.xml.rels".into(), r.xml().into_bytes()));
    }
    if !e.nums.is_empty() || !d.lists.is_empty() {
        rels.set("numbering", "numbering.xml", false);
        let mut own = Rels::default();
        parts.push(("word/numbering.xml".into(), e.numbering(&mut own).into_bytes()));
        if !own.v.is_empty() {
            parts.push(("word/_rels/numbering.xml.rels".into(), own.xml().into_bytes()));
        }
        overlay("numbering.xml", &format!("{T}.numbering+xml"), &mut kinds);
    }
    let theme = d.theme.or_else(|| d.new_shapes.map(|_| ooxml::theme::Theme::default().colors));
    if let Some(c) = &theme {
        rels.set("theme", "theme/theme1.xml", false);
        overlay("theme/theme1.xml", "application/vnd.openxmlformats-officedocument.theme+xml", &mut kinds);
        let t = ooxml::theme::Theme::default();
        parts.push(("word/theme/theme1.xml".into(), crate::slides::NewShapes::in_theme(d.new_shapes, ooxml::theme::xml("Office", c, &t.major, &t.minor)).into_bytes()));
    }
    let fonts = super::fonts::to_docx(&d.fonts, NAMESPACES);
    if !fonts.is_empty() {
        rels.set("fontTable", "fontTable.xml", false);
        overlay("fontTable.xml", &format!("{T}.fontTable+xml"), &mut kinds);
        if super::fonts::carried(&d.fonts) {
            kinds.insert_str(0, "<Default Extension=\"odttf\" ContentType=\"application/vnd.openxmlformats-officedocument.obfuscatedFont\"/>");
        }
        parts.extend(fonts.into_iter().map(|(n, b)| (format!("word/{n}"), b)));
    }
    // The line above them is of the document, though it has no notes yet.
    if e.n_footnotes > 0 || d.separators.any(false) || d.note_line.is_some() {
        rels.set("footnotes", "footnotes.xml", false);
        let line = super::references::docx_separator(d);
        let x = format!("{X}<w:footnotes {NAMESPACES}>{}{}</w:footnotes>", d.separators.docx(false, &line, e.n_footnotes + 1), e.notes);
        parts.push(("word/footnotes.xml".into(), x.into_bytes()));
        if !e.notes_rels.v.is_empty() {
            parts.push(("word/_rels/footnotes.xml.rels".into(), e.notes_rels.xml().into_bytes()));
        }
        overlay("footnotes.xml", &format!("{T}.footnotes+xml"), &mut kinds);
    }
    if e.n_endnotes > 0 || d.separators.any(true) {
        rels.set("endnotes", "endnotes.xml", false);
        let x = format!("{X}<w:endnotes {NAMESPACES}>{}{}</w:endnotes>", d.separators.docx(true, "<w:p><w:r><w:separator/></w:r></w:p>", e.n_endnotes + 1), e.endnotes);
        parts.push(("word/endnotes.xml".into(), x.into_bytes()));
        if !e.endnotes_rels.v.is_empty() {
            parts.push(("word/_rels/endnotes.xml.rels".into(), e.endnotes_rels.xml().into_bytes()));
        }
        overlay("endnotes.xml", &format!("{T}.endnotes+xml"), &mut kinds);
    }
    if !d.comments.is_empty() {
        let mut c = format!("{X}<w:comments {NAMESPACES}>");
        let mut crels = Rels::default();
        let mut threads = String::new();
        let extended = d.comments.iter().any(|k| k.done || k.parent.is_some());
        for (i, k) in d.comments.iter().enumerate() {
            let _ = write!(c, "<w:comment w:id=\"{i}\" w:author=\"{}\" w:date=\"{}\" w:initials=\"{}\">", xml_escape(&k.author), xml_escape(&date(&k.date)), xml_escape(&k.initials));
            let mut b = String::new();
            e.blocks(&k.blocks, &mut b, &mut crels);
            if b.is_empty() {
                b.push_str("<w:p/>");
            }
            if extended {
                // A comment is known by its last paragraph.
                if !b.ends_with("</w:p>") && !b.ends_with("<w:p/>") {
                    b.push_str("<w:p/>");
                }
                let last = ["<w:p>", "<w:p/>", "<w:p "].iter().filter_map(|x| b.rfind(x)).max();
                if let Some(at) = last {
                    b.insert_str(at + 4, &format!(" w14:paraId=\"{:08X}\"", i + 1));
                    let parent = d.thread(i).map_or(String::new(), |p| format!(" w15:paraIdParent=\"{:08X}\"", p + 1));
                    let _ = write!(threads, "<w15:commentEx w15:paraId=\"{:08X}\"{parent} w15:done=\"{}\"/>", i + 1, k.done as u8);
                }
            }
            c.push_str(&b);
            c.push_str("</w:comment>");
        }
        c.push_str("</w:comments>");
        rels.set("comments", "comments.xml", false);
        parts.push(("word/comments.xml".into(), c.into_bytes()));
        if !crels.v.is_empty() {
            parts.push(("word/_rels/comments.xml.rels".into(), crels.xml().into_bytes()));
        }
        overlay("comments.xml", &format!("{T}.comments+xml"), &mut kinds);
        if extended {
            rels.set(EXTENDED, "commentsExtended.xml", false);
            let x = format!("{X}<w15:commentsEx xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\">{threads}</w15:commentsEx>");
            parts.push(("word/commentsExtended.xml".into(), x.into_bytes()));
            overlay("commentsExtended.xml", &format!("{T}.commentsExtended+xml"), &mut kinds);
        }
    }
    for (name, xml, r) in std::mem::take(&mut e.parts) {
        let kind = if name.starts_with("header") { "header" } else { "footer" };
        overlay(&name, &format!("{T}.{kind}+xml"), &mut kinds);
        if !r.v.is_empty() {
            parts.push((format!("word/_rels/{name}.rels"), r.xml().into_bytes()));
        }
        parts.push((format!("word/{name}"), xml.into_bytes()));
    }
    if !d.sources.is_empty() {
        use ooxml::bibliography as bib;
        rels.set("customXml", "../customXml/item1.xml", false);
        let mut r = Rels::default();
        r.set("customXmlProps", "itemProps1.xml", false);
        let sources = d.foreign_citations.as_ref().map_or_else(|| bib::sources_xml(&d.sources, d.citation_style), |f| bib::foreign_sources_xml(&d.sources, f));
        parts.push(("customXml/item1.xml".into(), sources.into_bytes()));
        parts.push(("customXml/itemProps1.xml".into(), bib::properties_xml().into_bytes()));
        parts.push(("customXml/_rels/item1.xml.rels".into(), r.xml().into_bytes()));
        let _ = write!(kinds, "<Override PartName=\"/customXml/itemProps1.xml\" ContentType=\"{}\"/>", bib::PROPERTIES_TYPE);
    }
    let books = super::charts::docx_parts(std::mem::take(&mut e.charts), &mut kinds, &mut parts);
    for (i, b) in std::mem::take(&mut e.objects).into_iter().enumerate() {
        let n = format!("word/embeddings/{}", b.part(i));
        let _ = write!(kinds, "<Override PartName=\"/{n}\" ContentType=\"{}\"/>", b.content_type());
        parts.push((n, b.data.to_vec()));
    }
    let mut exts = std::collections::BTreeSet::new();
    for (i, (n, b)) in d.media.iter().enumerate() {
        if e.used.contains(&i) {
            parts.push((format!("word/media/{n}"), b.clone()));
            exts.insert(n.rsplit_once('.').map_or("png", |x| x.1).to_ascii_lowercase());
        }
    }
    for (n, m) in &d.behind {
        if let Some((_, b)) = d.media.get(*m) {
            parts.push((format!("word/media/{n}"), b.clone()));
            exts.insert(n.rsplit_once('.').map_or("png", |x| x.1).to_ascii_lowercase());
        }
    }
    parts.push(("word/_rels/document.xml.rels".into(), rels.xml().into_bytes()));
    parts.push(("word/document.xml".into(), document.into_bytes()));
    parts.push(("docProps/core.xml".into(), super::properties::core(d).into_bytes()));
    let app = super::properties::app(d);
    if !app.is_empty() {
        use super::properties::{app_xml, APP, APP_TYPE};
        parts.push((APP.into(), app_xml(&app).into_bytes()));
        let _ = write!(kinds, "<Override PartName=\"/{APP}\" ContentType=\"{APP_TYPE}\"/>");
    }
    if !d.properties.is_empty() {
        use ooxml::custom;
        parts.push((custom::PART.into(), custom::to_xml(&d.properties).into_bytes()));
        let _ = write!(kinds, "<Override PartName=\"/{}\" ContentType=\"{}\"/>", custom::PART, custom::CONTENT_TYPE);
    }
    let mut ct = format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    if books {
        ct.push_str(crate::chart::BOOK_TYPE);
    }
    for x in exts {
        let m = match x.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "svg" => "image/svg+xml",
            "wmf" => "image/x-wmf",
            "emf" => "image/x-emf",
            "tif" | "tiff" => "image/tiff",
            o => {
                let _ = write!(ct, "<Default Extension=\"{o}\" ContentType=\"image/{o}\"/>");
                continue;
            }
        };
        let _ = write!(ct, "<Default Extension=\"{x}\" ContentType=\"{m}\"/>");
    }
    ct.push_str(&kinds);
    ct.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>");
    let mut own = if app.is_empty() { String::new() } else { format!("<Relationship Id=\"rId4\" Type=\"{}\" Target=\"{}\"/>", super::properties::APP_REL, super::properties::APP) };
    own += &if d.properties.is_empty() { String::new() } else { format!("<Relationship Id=\"rId3\" Type=\"{}\" Target=\"{}\"/>", ooxml::custom::REL, ooxml::custom::PART) };
    let root = format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>{own}</Relationships>");
    parts.insert(0, ("_rels/.rels".into(), root.into_bytes()));
    parts.insert(0, ("[Content_Types].xml".into(), ct.into_bytes()));
    super::zip(parts, false)
}

/// ODF date (`2024-01-02T03:04:05.123`) the way Word wants it.
fn date(f: &str) -> String {
    let f = super::model::date_and_note(f).0;
    let f = f.split('.').next().unwrap_or("");
    if f.len() >= 19 { format!("{}Z", &f[..19]) } else { f.to_string() }
}

impl DocxWriter<'_> {
    fn assign_ids(&mut self) {
        let mut used = std::collections::HashSet::new();
        for s in &self.d.styles {
            let id = match KNOWN.iter().find(|c| c.0 == s.id || c.1 == s.id) {
                Some(c) => c.1.to_string(),
                None => {
                    let b: String = s.id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                    if b.is_empty() { ooxml::word("Estilo").into() } else { b }
                }
            };
            let mut id2 = id.clone();
            let mut k = 2;
            while !used.insert(id2.clone()) {
                id2 = format!("{id}{k}");
                k += 1;
            }
            self.ids.insert(s.id.clone(), id2);
        }
    }
    fn id(&self, s: &str) -> String {
        self.ids.get(s).cloned().unwrap_or_else(|| KNOWN.iter().find(|c| c.0 == s).map_or_else(|| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect(), |c| c.1.to_string()))
    }

    fn styles(&mut self) -> String {
        let d = self.d;
        let mut o = format!("{X}<w:styles {NAMESPACES}><w:docDefaults><w:rPrDefault><w:rPr>{}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{}</w:pPr></w:pPrDefault></w:docDefaults>", rpr(&d.default_rp, None), self.ppr_simple(&d.default_pp));
        let has_normal = d.styles.iter().any(|s| self.id(&s.id) == "Normal");
        if !has_normal {
            o.push_str("<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>");
        }
        for s in &d.styles {
            let id = self.id(&s.id);
            let name = KNOWN.iter().find(|c| c.1 == id).map_or(s.name.as_str(), |c| c.2);
            let kind = if s.kind == StyleKind::Paragraph { "paragraph" } else { "character" };
            let def = if id == "Normal" { " w:default=\"1\"" } else { "" };
            let _ = write!(o, "<w:style w:type=\"{kind}\"{def} w:styleId=\"{}\">", xml_escape(&id));
            let start = o.len();
            let _ = write!(o, "<w:name w:val=\"{}\"/>", xml_escape(name));
            if let Some(p) = s.parent.as_deref().filter(|p| self.by_id.get(p).is_some_and(|x| x.kind == s.kind)) {
                let _ = write!(o, "<w:basedOn w:val=\"{}\"/>", xml_escape(&self.id(p)));
            }
            if let Some(p) = s.next.as_deref().filter(|p| self.by_id.contains_key(p)) {
                let _ = write!(o, "<w:next w:val=\"{}\"/>", xml_escape(&self.id(p)));
            }
            if let Some(p) = s.linked.as_deref().filter(|p| self.by_id.contains_key(p)) {
                let _ = write!(o, "<w:link w:val=\"{}\"/>", xml_escape(&self.id(p)));
            }
            o.push_str("<w:qFormat/>");
            if s.kind == StyleKind::Paragraph {
                let num = s.list.map(|(l, n)| if l == NO_LIST { (0, 0) } else { (self.style_num(l), n) });
                let mut pp = s.pp.clone();
                super::marks::clear_tabs(&mut pp.tabs, &self.tabs_of(s.parent.as_deref()));
                let p = self.ppr(&pp, None, num, None, None, None);
                if !p.is_empty() {
                    let _ = write!(o, "<w:pPr>{p}</w:pPr>");
                }
            }
            let r = rpr(&s.pc, None);
            if !r.is_empty() {
                let _ = write!(o, "<w:rPr>{r}</w:rPr>");
            }
            put_from(&s.word, &word_kept::STYLE, start, &mut o);
            o.push_str("</w:style>");
        }
        o + "</w:styles>"
    }

    fn settings(&self) -> String {
        let database = match (&self.d.merge_database, &self.d.merge_source) {
            (Some([base, table, kind]), None) => format!(" ro:database=\"{}\" ro:table=\"{}\" ro:table-type=\"{}\"", xml_escape(base), xml_escape(table), xml_escape(kind)),
            _ => String::new(),
        };
        let mut o = format!("{X}<w:settings {NAMESPACES}{database}>");
        let start = o.len();
        if page_color(self.d).is_some() {
            o.push_str("<w:displayBackgroundShape/>");
        }
        if super::fonts::carried(&self.d.fonts) {
            o.push_str("<w:embedTrueTypeFonts/>");
        }
        if self.d.mirrored {
            o.push_str("<w:mirrorMargins/>");
        }
        if self.d.recording {
            o.push_str("<w:trackRevisions/>");
        }
        if let Some(m) = &self.d.merge_source {
            let (kind, query) = if m.sheet.is_empty() { ("textFile", format!("SELECT * FROM {}", m.url)) } else { ("native", format!("SELECT * FROM `{}$`", m.sheet)) };
            let _ = write!(o, "<w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/><w:linkToQuery/><w:dataType w:val=\"{kind}\"/><w:query w:val=\"{}\"/><w:dataSource r:id=\"rId1\"/></w:mailMerge>", xml_escape(&query));
        }
        if let Some(p) = &self.d.protection {
            o.push_str("<w:documentProtection");
            for (k, v) in p.attributes() {
                let _ = write!(o, " w:{k}=\"{}\"", xml_escape(&v));
            }
            o.push_str("/>");
        }
        let _ = write!(o, "<w:defaultTabStop w:val=\"{}\"/>", tw(self.d.default_tab.unwrap_or(35.45)));
        if self.d.hyphenation {
            o.push_str("<w:autoHyphenation/>");
        }
        o.push_str(&super::typography::docx_hyphen_settings(self.d));
        if self.even_pages {
            o.push_str("<w:evenAndOddHeaders/>");
        }
        let numbers = |k: usize| super::references::note_numbers_xml(self.d, k);
        if self.n_footnotes > 0 || self.d.separators.any(false) {
            let _ = write!(o, "<w:footnotePr>{}{}</w:footnotePr>", numbers(0), self.d.separators.docx_settings(false, self.n_footnotes + 1));
        }
        if self.n_endnotes > 0 || self.d.separators.any(true) {
            let _ = write!(o, "<w:endnotePr>{}{}</w:endnotePr>", numbers(1), self.d.separators.docx_settings(true, self.n_endnotes + 1));
        }
        o.push_str("<w:compat>");
        if self.d.no_expand_break {
            o.push_str("<w:doNotExpandShiftReturn/>");
        }
        if self.d.grid_in_tables {
            o.push_str("<w:adjustLineHeightInTable/>");
        }
        if self.d.add_spacing {
            o.push_str("<w:doNotUseHTMLParagraphAutoSpacing/>");
        }
        // Word has no such option (it depends on the mode, and an old one limits other things).
        if self.d.no_shrink {
            o.push_str("<w:compatSetting w:name=\"shrinkJustifiedSpaces\" w:uri=\"urn:rustyoffice\" w:val=\"0\"/>");
        }
        if self.d.endnotes_apart {
            o.push_str("<w:compatSetting w:name=\"endnotesApart\" w:uri=\"urn:rustyoffice\" w:val=\"1\"/>");
        }
        if self.anywhere || self.said.get() > 0 {
            let _ = write!(o, "<w:compatSetting w:name=\"{}\" w:uri=\"urn:rustyoffice\" w:val=\"1\"/>", ooxml::NOTES_ANYWHERE);
        }
        // To be there if it is saved as an ODT again.
        for (k, v) in &self.d.rules {
            let _ = write!(o, "<w:compatSetting w:name=\"{k}\" w:uri=\"urn:rustyoffice\" w:val=\"{}\"/>", *v as u8);
        }
        o.push_str("<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat>");
        o.push_str(&super::user_fields::doc_vars(self.d));
        put_from(&self.d.word, &word_kept::SETTINGS, start, &mut o);
        o + "</w:settings>"
    }

    fn numbering(&mut self, rels: &mut Rels) -> String {
        let mut o = format!("{X}<w:numbering {NAMESPACES}>");
        // Each picture of a bullet, once.
        let mut pictures: Vec<(usize, (f32, f32))> = vec![];
        let d = self.d;
        for p in d.lists.iter().flat_map(|l| l.levels.iter().take(9)).filter_map(|n| n.picture) {
            if pictures.contains(&p) {
                continue;
            }
            let Some(id) = self.middle(p.0, rels) else { continue };
            let _ = write!(o, "<w:numPicBullet w:numPicBulletId=\"{0}\"><w:pict><v:shape id=\"bullet{0}\" style=\"width:{1:.1}pt;height:{2:.1}pt\" o:bullet=\"t\"><v:imagedata r:id=\"{id}\" o:title=\"\"/></v:shape></w:pict></w:numPicBullet>", pictures.len(), p.1 .0, p.1 .1);
            pictures.push(p);
        }
        for (i, l) in self.d.lists.iter().enumerate() {
            let _ = write!(o, "<w:abstractNum w:abstractNumId=\"{i}\"><w:multiLevelType w:val=\"{}\"/>", if l.levels.len() > 1 { "multilevel" } else { "singleLevel" });
            if let Some(n) = l.name.as_deref().filter(|n| !n.is_empty()) {
                let _ = write!(o, "<w:name w:val=\"{}\"/>", xml_escape(n));
            }
            for (k, n) in l.levels.iter().take(9).enumerate() {
                let fmt = n.format.word();
                let fmt = match ooxml::word_fields::zeros(fmt) {
                    Some(_) => format!("<mc:AlternateContent><mc:Choice Requires=\"w14\"><w:numFmt w:val=\"custom\" w:format=\"{fmt}\"/></mc:Choice><mc:Fallback><w:numFmt w:val=\"decimal\"/></mc:Fallback></mc:AlternateContent>"),
                    None => format!("<w:numFmt w:val=\"{fmt}\"/>"),
                };
                let _ = write!(o, "<w:lvl w:ilvl=\"{k}\">");
                let start = o.len();
                let _ = write!(o, "<w:start w:val=\"{}\"/>{fmt}", n.start);
                match n.continues {
                    Continue::Tab => {}
                    Continue::Space => o.push_str("<w:suff w:val=\"space\"/>"),
                    Continue::Nothing => o.push_str("<w:suff w:val=\"nothing\"/>"),
                }
                let jc = match n.align {
                    Align::Center => "center",
                    Align::Right => "right",
                    _ => "left",
                };
                let picture = n.picture.and_then(|p| pictures.iter().position(|x| *x == p)).map(|k| format!("<w:lvlPicBulletId w:val=\"{k}\"/>")).unwrap_or_default();
                let _ = write!(o, "<w:lvlText w:val=\"{}\"/>{picture}<w:lvlJc w:val=\"{jc}\"/><w:pPr>", xml_escape(&n.text));
                if let Some(t) = n.tab.filter(|_| n.continues == Continue::Tab) {
                    let _ = write!(o, "<w:tabs><w:tab w:val=\"num\" w:pos=\"{}\"/></w:tabs>", tw(t));
                }
                let _ = write!(o, "<w:ind w:left=\"{}\" w:{}=\"{}\"/></w:pPr>", tw(n.left), if n.indent < 0. { "firstLine" } else { "hanging" }, tw(n.indent.abs()));
                let mut pc = n.pc.clone();
                if pc.font.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("OpenSymbol")) {
                    pc.font = None;
                }
                let r = rpr(&pc, None);
                if !r.is_empty() {
                    let _ = write!(o, "<w:rPr>{r}</w:rPr>");
                }
                put_from(&n.word, &word_kept::LEVEL, start, &mut o);
                o.push_str("</w:lvl>");
            }
            o.push_str("</w:abstractNum>");
        }
        o.push_str(&self.nums);
        o + "</w:numbering>"
    }

    fn new_num(&mut self, list: usize, restart: Option<(u8, u32)>, all_items: bool) -> u32 {
        let id = self.next_num;
        self.next_num += 1;
        let _ = write!(self.nums, "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{list}\"/>");
        if all_items || restart.is_some() {
            let levels = self.d.lists.get(list).map_or(0, |l| l.levels.len().min(9));
            for k in 0..levels {
                let v = match restart {
                    Some((n, v)) if n as usize == k => v,
                    Some((n, _)) if (k as u8) < n => continue,
                    _ => self.d.lists[list].levels[k].start,
                };
                let _ = write!(self.nums, "<w:lvlOverride w:ilvl=\"{k}\"><w:startOverride w:val=\"{v}\"/></w:lvlOverride>");
            }
        }
        self.nums.push_str("</w:num>");
        id
    }
    fn style_num(&mut self, list: usize) -> u32 {
        if let Some(n) = self.instances.get(&(list, u32::MAX)) {
            return *n;
        }
        let n = self.new_num(list, None, false);
        self.instances.insert((list, u32::MAX), n);
        self.mark_list_used(list);
        n
    }
    fn mark_list_used(&mut self, _l: usize) {}
    fn num(&mut self, en: &ListRef) -> u32 {
        let k = (en.list, en.instance);
        // Word counts all those of a style as one: a list that goes on after another has to say its number.
        let l = (en.level as usize).min(8);
        let levels = &self.d.lists[en.list].levels;
        let start = |k: usize| levels.get(k).map_or(1, |n| n.start);
        let c = self.counts.entry(k).or_default();
        let next = c[l].map_or(start(l), |n| n.saturating_add(1));
        let last = self.last_list.insert(en.list, en.instance);
        let back = last.is_some_and(|i| i != en.instance) && self.instances.contains_key(&k);
        let counted = levels.get(l).is_some_and(|n| !matches!(n.format, NumFormat::Bullet | NumFormat::Nothing));
        let restart = en.restart.or((back && counted).then_some(next));
        c[l] = Some(restart.unwrap_or(next));
        c[l + 1..].fill(None);
        c[..l].iter_mut().enumerate().for_each(|(k, x)| *x = x.or(Some(start(k))));
        if let (Some(n), None) = (self.instances.get(&k), restart) {
            return *n;
        }
        // Another numbering of the same style starts over; the first one does not need to.
        let used = last.is_some() || self.instances.contains_key(&(en.list, u32::MAX));
        let n = self.new_num(en.list, restart.map(|r| (en.level, r)), used && restart.is_none());
        self.instances.insert(k, n);
        n
    }

    /// That of a paragraph that was there, and now is not counted.
    fn num_uncounted(&mut self, en: &ListRef) -> u32 {
        let k = (en.list, en.instance);
        if let Some(n) = self.instances.get(&k) {
            return *n;
        }
        let used = self.last_list.contains_key(&en.list) || self.instances.contains_key(&(en.list, u32::MAX));
        let n = self.new_num(en.list, None, used);
        self.instances.insert(k, n);
        n
    }

    /// The tab stops a style gives, its own or those of an ancestor.
    fn tabs_of(&mut self, style: Option<&str>) -> std::rc::Rc<Vec<Tab>> {
        let d = self.d;
        let key = style.unwrap_or("").to_string();
        if let Some(t) = self.tabs.get(&key) {
            return t.clone();
        }
        let mut at = style.and_then(|s| self.by_id.get(s));
        let mut found = None;
        for _ in 0..40 {
            let Some(s) = at else { break };
            found = s.pp.tabs.as_ref();
            if found.is_some() {
                break;
            }
            at = s.parent.as_deref().and_then(|p| self.by_id.get(p));
        }
        let t = std::rc::Rc::new(found.or(d.default_pp.tabs.as_ref()).cloned().unwrap_or_default());
        self.tabs.insert(key, t.clone());
        t
    }
    fn ppr_simple(&mut self, p: &PropP) -> String {
        self.ppr(p, None, None, None, None, None)
    }
    fn ppr(&mut self, p: &PropP, style: Option<&str>, num: Option<(u32, u8)>, list_ind: Option<f32>, mark: Option<&PropC>, sect: Option<&str>) -> String {
        let mut o = String::new();
        if let Some(s) = style {
            let _ = write!(o, "<w:pStyle w:val=\"{}\"/>", xml_escape(&self.id(s)));
        }
        let b = |o: &mut String, n: &str, v: Option<bool>| {
            if let Some(v) = v {
                let _ = write!(o, "<w:{n}{}/>", if v { "" } else { " w:val=\"0\"" });
            }
        };
        b(&mut o, "keepNext", p.keep_next);
        b(&mut o, "keepLines", p.keep_lines);
        b(&mut o, "pageBreakBefore", p.page_break_before);
        o.push_str(&super::typography::docx_frame(p));
        b(&mut o, "widowControl", p.widow_control);
        if let Some((n, l)) = num {
            let _ = write!(o, "<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr>");
        }
        o.push_str(super::typography::docx_line_numbers(p));
        if p.borders.is_some() || p.between.is_some() {
            let bs = p.borders.clone().unwrap_or_default();
            o.push_str("<w:pBdr>");
            for (i, n) in [(0, "top"), (2, "left"), (1, "bottom"), (3, "right")] {
                if let Some(x) = &bs[i] {
                    let x = border(n, x.as_ref());
                    o.push_str(&p.box_shadow.map_or(x.clone(), |v| x.replace("/>", if v { " w:shadow=\"1\"/>" } else { " w:shadow=\"0\"/>" })));
                }
            }
            if let Some(x) = &p.between {
                o.push_str(&border("between", x.as_ref()));
            }
            o.push_str("</w:pBdr>");
        }
        if let Some(f) = &p.background {
            let f = if f == "transparent" { "auto" } else { f };
            let more = p.gradient.as_ref().map(|g| format!(" xmlns:ro=\"{}\" ro:gradient=\"{}\"", ooxml::chart::ODF_URI, g.word())).unwrap_or_default();
            let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"{more}/>");
        }
        if let Some(t) = &p.tabs {
            if !t.is_empty() {
                o.push_str("<w:tabs>");
                for x in t {
                    let v = match x.kind {
                        TabKind::Left => "left",
                        TabKind::Center => "center",
                        TabKind::Right => "right",
                        TabKind::Decimal => "decimal",
                        TabKind::Clear => "clear",
                    };
                    let rel = match x.fill {
                        Some('.') => " w:leader=\"dot\"",
                        Some('-') => " w:leader=\"hyphen\"",
                        Some('_') => " w:leader=\"underscore\"",
                        Some('·') => " w:leader=\"middleDot\"",
                        _ => "",
                    };
                    let own = x.fill.filter(|_| rel.is_empty());
                    let own = [("char", x.sign.filter(|_| x.kind == TabKind::Decimal)), ("leader", own)].iter().filter_map(|(n, c)| Some(format!(" ro:{n}=\"{}\"", xml_escape(c.as_ref()?.encode_utf8(&mut [0; 4]))))).collect::<String>();
                    let _ = write!(o, "<w:tab w:val=\"{v}\"{rel} w:pos=\"{}\"{own}/>", tw(x.pos));
                }
                o.push_str("</w:tabs>");
            }
        }
        o.push_str(super::typography::docx_hyphens(p));
        b(&mut o, "bidi", p.rtl);
        b(&mut o, "snapToGrid", p.grid);
        if p.before.is_some() || p.after.is_some() || p.line_spacing.is_some() {
            o.push_str("<w:spacing");
            if let Some(v) = p.before {
                let _ = write!(o, " w:before=\"{}\"", tw(v).max(0));
            }
            if let Some(v) = p.after {
                let _ = write!(o, " w:after=\"{}\"", tw(v).max(0));
            }
            match p.line_spacing {
                Some(LineRule::Prop(f)) => {
                    let _ = write!(o, " w:line=\"{}\" w:lineRule=\"auto\"", (f * 240.).round() as i64);
                }
                Some(LineRule::Added(v, m)) => {
                    let line = (m * 240.).round() as i64;
                    let _ = write!(o, " w:line=\"{line}\" w:lineRule=\"auto\" ro:added=\"{}/{line}\"", tw(v));
                }
                Some(LineRule::Exact(v)) => {
                    // For Word, 0 is not to say it.
                    let _ = write!(o, " w:line=\"{}\" w:lineRule=\"exact\"", tw(v.max(0.05)));
                }
                Some(LineRule::AtLeast(v)) => {
                    let _ = write!(o, " w:line=\"{}\" w:lineRule=\"atLeast\"", tw(v));
                }
                None => {}
            }
            o.push_str("/>");
        }
        let left = p.left.or(list_ind);
        if left.is_some() || p.right.is_some() || p.first_line.is_some() {
            o.push_str("<w:ind");
            if let Some(v) = left {
                let _ = write!(o, " w:left=\"{}\"", tw(v));
            }
            if let Some(v) = p.right {
                let _ = write!(o, " w:right=\"{}\"", tw(v));
            }
            match p.first_line {
                Some(v) if v < 0. => {
                    let _ = write!(o, " w:hanging=\"{}\"", tw(-v));
                }
                Some(v) => {
                    let _ = write!(o, " w:firstLine=\"{}\"", tw(v));
                }
                None => {}
            }
            o.push_str("/>");
        }
        b(&mut o, "contextualSpacing", p.contextual);
        if let Some(a) = p.align {
            let v = match a {
                Align::Left => "left",
                Align::Center => "center",
                Align::Right => "right",
                Align::Just => "both",
                Align::JustAll => "distribute",
                Align::JustThai => "thaiDistribute",
                Align::JustCenter => "both\" ro:last=\"center",
            };
            let _ = write!(o, "<w:jc w:val=\"{v}\"/>");
        }
        if let Some(n) = p.outline.map(|n| if n == 0 { 10 } else { n }).filter(|n| *n <= 10) {
            let _ = write!(o, "<w:outlineLvl w:val=\"{}\"/>", n - 1);
        }
        if let Some([min, wanted, max]) = p.word_spaces {
            let _ = write!(o, "<ro:spaces xmlns:ro=\"{}\" min=\"{min}\" wanted=\"{wanted}\" max=\"{max}\"/>", ooxml::chart::ODF_URI);
        }
        let mut kept = String::new();
        for (n, k) in [("p", &p.kept), ("h", &p.breaks), ("c", &p.cap)] {
            if let Some(k) = k.word() {
                let _ = write!(kept, " {n}=\"{k}\"");
            }
        }
        if !kept.is_empty() {
            let _ = write!(o, "<ro:odf xmlns:ro=\"{}\"{kept}/>", ooxml::chart::ODF_URI);
        }
        p.word.put(&word_kept::PARAGRAPH, &mut o);
        if let Some(m) = mark {
            let r = std::mem::take(&mut self.end) + &rpr(m, None);
            if !r.is_empty() {
                let _ = write!(o, "<w:rPr>{r}</w:rPr>");
            }
        }
        if let Some(s) = sect {
            o.push_str(s);
        }
        o
    }

    // ---------- Body ----------

    fn blocks(&mut self, bs: &[Block], o: &mut String, rels: &mut Rels) {
        let then = std::mem::take(&mut self.then);
        for (k, b) in bs.iter().enumerate() {
            if let Some(gap) = super::table_gaps::before(bs, k) {
                o.push_str(&super::table_gaps::word(gap));
            }
            match b {
                Block::Open(s) => {
                    self.sections.open(s);
                    continue;
                }
                Block::Close(_) => {
                    self.sections.close(o);
                    continue;
                }
                _ => self.sections.start(o),
            }
            match b {
                Block::P(p) => {
                    self.followed = super::deletions::goes_on(bs, k + 1) || super::deletions::insertion_goes_on(bs, k) || then && k + 1 == bs.len();
                    self.paragraph(p, o, rels, None)
                }
                Block::T(t) => self.table(t, super::table_gaps::spaces(bs, k), o, rels),
                Block::Index(x) => self.index(x, super::deletions::goes_on(bs, k + 1), o, rels),
                Block::Open(_) | Block::Close(_) => {}
            }
        }
    }

    /// The field of an index around its last result: it starts in the first paragraph and ends in
    /// the last one.
    fn index(&mut self, x: &Index, followed: bool, o: &mut String, rels: &mut Rels) {
        if let (IndexKind::Other(_), Some(s)) = (&x.kind, &x.source) {
            let _ = write!(o, "<w:sdt><w:sdtPr><w:docPartObj{} ro:titles=\"{}\"/></w:sdtPr><w:sdtContent>", s.word(x), x.title.len());
            self.then = true;
            self.blocks(&x.title, o, rels);
            self.then = followed;
            self.blocks(&x.blocks, o, rels);
            if x.title.is_empty() && x.blocks.is_empty() {
                o.push_str("<w:p/>");
            }
            o.push_str("</w:sdtContent></w:sdt>");
            return;
        }
        let (instr, gallery) = super::references::index_instruction(x);
        let gallery = gallery.or(x.source.as_ref().map(|_| "Index"));
        if let Some(g) = gallery {
            let source = x.source.as_ref().map_or(String::new(), |s| s.word(x)) + &super::index_source::entry(x);
            let _ = write!(o, "<w:sdt><w:sdtPr><w:docPartObj{source}><w:docPartGallery w:val=\"{g}\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>");
        }
        self.then = true;
        self.blocks(&x.title, o, rels);
        // Its field is of who inserted all that it shows.
        let (open, close) = match super::deletions::of_index(x) {
            Some(m) => (format!("<w:ins {}>", self.who(&m.author, &m.date)), "</w:ins>"),
            None => (String::new(), ""),
        };
        self.prefix = Some(format!("{open}<w:r><w:fldChar w:fldCharType=\"begin\"{}/></w:r><w:r><w:instrText xml:space=\"preserve\">{}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>{close}", if x.locked { " w:fldLock=\"1\"" } else { "" }, xml_escape(&instr)));
        let mut b = String::new();
        self.then = followed;
        self.blocks(&x.blocks, &mut b, rels);
        let end = &format!("{open}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>{close}");
        match self.prefix.take() {
            // With nothing inside, the whole field goes in one paragraph.
            Some(p) => {
                let _ = write!(b, "<w:p>{p}{end}</w:p>");
            }
            None => match b.rfind("</w:p>") {
                Some(k) => b.insert_str(k, end),
                None => {
                    let _ = write!(b, "<w:p>{end}</w:p>");
                }
            },
        }
        o.push_str(&b);
        if gallery.is_some() {
            o.push_str("</w:sdtContent></w:sdt>");
        }
    }

    fn paragraph(&mut self, p: &Paragraph, o: &mut String, rels: &mut Rels, sect: Option<&str>) {
        let followed = std::mem::take(&mut self.followed);
        if let Some(v) = p.at_deleted_breaks() {
            for (k, x) in v.iter().enumerate() {
                let last = k + 1 == v.len();
                match x {
                    Block::P(x) => {
                        self.sections.start(o);
                        self.followed = !last || followed;
                        self.paragraph(x, o, rels, sect.filter(|_| last));
                    }
                    _ => {
                        // The change that is open goes on after it, where each piece has its own.
                        let change = self.change.take();
                        self.blocks(&v[k..=k], o, rels);
                        self.change = change;
                    }
                }
            }
            return;
        }
        if let Some((frame, rest)) = super::typography::split_drop_cap(p) {
            // The field of an index begins in the text, not in its letter.
            let prefix = self.prefix.take();
            self.paragraph(&frame, o, rels, None);
            self.prefix = prefix;
            self.followed = followed;
            return self.paragraph(&rest, o, rels, sect);
        }
        let (num, ind) = match &p.list {
            // Number zero takes off the list that the style gives.
            Some(l) if l.unnumbered => (p.style.as_ref().filter(|s| self.in_lists.contains(*s)).map(|_| (0, 0)), self.d.lists.get(l.list).and_then(|x| x.levels.get(l.level as usize)).map(|n| n.left)),
            Some(l) if (l.level as usize) < 9 && l.list < self.d.lists.len() => (Some((self.num(l), l.level)), None),
            _ => (None, None),
        };
        let mut pp = p.pp.clone();
        if pp.tabs.is_some() {
            super::marks::clear_tabs(&mut pp.tabs, &self.tabs_of(p.style.as_deref()));
        }
        // The end that is before a table or closes a cell cannot go.
        self.end = p.mark.as_ref().filter(|_| followed).map_or_else(String::new, |m| {
            self.mark(m)
        });
        let mut ppr = self.ppr(&pp, p.style.as_deref(), num, ind, Some(&p.pc), sect);
        if let Some(b) = &p.before {
            let mut pp = b.pp.clone();
            if pp.tabs.is_some() {
                super::marks::clear_tabs(&mut pp.tabs, &self.tabs_of(b.style.as_deref()));
            }
            // The indents of a list are those of its level.
            let (num, ind) = match &b.list {
                l if *l == p.list => (num, ind),
                Some(l) if l.unnumbered => (b.style.as_ref().filter(|s| self.in_lists.contains(*s)).map(|_| (0, 0)), None),
                Some(l) if (l.level as usize) < 9 && l.list < self.d.lists.len() => (Some((self.num_uncounted(l), l.level)), None),
                _ => (None, None),
            };
            let was = self.ppr(&pp, b.style.as_deref(), num, ind, None, None);
            let who = self.who(&b.author, &b.date);
            let _ = write!(ppr, "<w:pPrChange {who}><w:pPr>{was}</w:pPr></w:pPrChange>");
        }
        o.push_str("<w:p>");
        if !ppr.is_empty() {
            let _ = write!(o, "<w:pPr>{ppr}</w:pPr>");
        }
        if let Some(x) = self.prefix.take() {
            o.push_str(&x);
        }
        let mut open = super::forms::Open::default();
        for (n, i) in p.ins.iter().enumerate() {
            match i {
                Ins::Text { t, style, pc } => {
                    let r = rpr(pc, style.as_deref().map(|s| self.id(s)).as_deref());
                    let tag = if matches!(&self.change, Some((_, m)) if m.kind == ChangeKind::Deleted) { "w:delText" } else { "w:t" };
                    self.run(o, &r, &format!("<{tag} xml:space=\"preserve\">{}</{tag}>", xml_escape(t)));
                }
                Ins::Tab { pc } => {
                    let r = rpr(pc, None);
                    let x = pc.word.one(word_kept::PLACED_TAB).map_or("<w:tab/>".into(), |x| x.replacen(word_kept::PLACED_TAB, "w:ptab", 1));
                    self.run(o, &r, &x);
                }
                Ins::Break(s, letters) => {
                    let x = match s {
                        Break::Line => match letters.as_ref().and_then(|l| l.1.word.get(word_kept::CLEARED, "w:clear")) {
                            Some("left") => "<w:br w:type=\"textWrapping\" w:clear=\"left\"/>",
                            Some("right") => "<w:br w:type=\"textWrapping\" w:clear=\"right\"/>",
                            Some(_) => "<w:br w:type=\"textWrapping\" w:clear=\"all\"/>",
                            None => "<w:br/>",
                        },
                        Break::Page => "<w:br w:type=\"page\"/>",
                        Break::Column => "<w:br w:type=\"column\"/>",
                    };
                    let r = letters.as_ref().map_or_else(String::new, |l| rpr(&l.1, l.0.as_deref().map(|s| self.id(s)).as_deref()));
                    self.run(o, &r, x);
                }
                Ins::Field { field: f @ (Field::IndexEntry { .. } | Field::TocEntry { .. }), pc, .. } => {
                    let r = rpr(pc, None);
                    let instr = match f {
                        Field::IndexEntry { levels, strong, more } => ooxml::word_fields::xe_of(&levels.iter().map(String::as_str).collect::<Vec<_>>()) + if *strong { " \\b" } else { "" } + more,
                        Field::TocEntry { text, level, index } => ooxml::word_fields::tc_instruction(text, *level, index.as_deref()),
                        _ => String::new(),
                    };
                    let instr = xml_escape(&instr);
                    self.run(o, &r, "<w:fldChar w:fldCharType=\"begin\"/>");
                    self.run(o, &r, &format!("<w:instrText xml:space=\"preserve\"> {instr} </w:instrText>"));
                    self.run(o, &r, "<w:fldChar w:fldCharType=\"end\"/>");
                }
                // Inside one that says all of it.
                Ins::Field { text, pc, .. } if super::forms::whole_field(&p.ins, n) => self.shown_of_field(o, &rpr(pc, None), &format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(text))),
                Ins::Field { field: Field::Formula(f), text, pc } => {
                    let r = rpr(pc, None);
                    let _ = write!(o, "<w:fldSimple w:instr=\" ={} \">", xml_escape(f));
                    self.shown_of_field(o, &r, &format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(text)));
                    o.push_str("</w:fldSimple>");
                }
                Ins::Field { field: Field::If(c), text, pc } => {
                    let r = rpr(pc, None);
                    for x in super::user_fields::condition_runs(c, text) {
                        self.run(o, &r, &x);
                    }
                }
                Ins::Field { field, text, pc } => {
                    let seq;
                    let instr = match field {
                        Field::Ref { .. } | Field::NoteRef(_) | Field::Citation(_) => {
                            seq = xml_escape(&super::references::word_instruction(field).unwrap_or_default());
                            seq.as_str()
                        }
                        Field::Sequence(s) => {
                            seq = s.word();
                            seq.as_str()
                        }
                        Field::ChapterNumber(n) => {
                            seq = format!(" STYLEREF {n} \\s ");
                            seq.as_str()
                        }
                        Field::Merge(n) => {
                            seq = xml_escape(&ooxml::word_fields::merge_instruction(n));
                            seq.as_str()
                        }
                        Field::Next => " NEXT ",
                        Field::Page => " PAGE ",
                        Field::PageAs(f) | Field::PagesAs(f) => {
                            seq = super::properties::page_instruction(if matches!(field, Field::PageAs(_)) { "PAGE" } else { "NUMPAGES" }, f);
                            seq.as_str()
                        }
                        Field::Made(saved, p) => {
                            seq = xml_escape(&super::properties::made_instruction(*saved, p.as_deref())).into();
                            seq.as_str()
                        }
                        Field::Info(n) => n,
                        Field::Pages => " NUMPAGES ",
                        Field::Date(None) => " DATE ",
                        Field::Hour(None) => " TIME ",
                        Field::Date(Some(p)) | Field::Hour(Some(p)) => {
                            let name = if matches!(field, Field::Date(_)) { "DATE" } else { "TIME" };
                            seq = xml_escape(&format!(" {name} \\@ \"{}\" ", p.replace('"', "")));
                            seq.as_str()
                        }
                        Field::Title => " TITLE ",
                        Field::Chapter(n) => {
                            seq = format!(" STYLEREF {n} \\* MERGEFORMAT ");
                            seq.as_str()
                        }
                        Field::Subject => " SUBJECT ",
                        Field::Author => " AUTHOR ",
                        Field::File => " FILENAME ",
                        Field::Words => " NUMWORDS ",
                        Field::Property(..) | Field::Variable(..) | Field::OdfCondition(_) | Field::Odf(_) => {
                            let mut i = super::user_fields::instruction(field).unwrap_or_default();
                            if let Some(x) = ooxml::word_fields::without_unseen(&i) {
                                if self.others {
                                    i = x;
                                } else {
                                    self.anywhere = true;
                                }
                            }
                            seq = xml_escape(&i);
                            seq.as_str()
                        }
                        Field::IndexEntry { .. } | Field::TocEntry { .. } | Field::Formula(_) | Field::If(_) => unreachable!(),
                    };
                    let r = rpr(pc, None);
                    let format = match field {
                        Field::Property(_, Some(f)) | Field::Variable(_, Some(f)) => format!(" ro:format=\"{}\"", xml_escape(f)),
                        _ => String::new(),
                    };
                    let text = format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(text));
                    // A simple one would stay when what is in it goes.
                    if self.change.is_some() && format.is_empty() {
                        let mark = |k: &str| format!("<w:fldChar w:fldCharType=\"{k}\"/>");
                        for x in [mark("begin"), format!("<w:instrText xml:space=\"preserve\">{instr}</w:instrText>"), mark("separate")] {
                            self.run(o, &r, &x);
                        }
                        self.shown_of_field(o, &r, &text);
                        self.run(o, &r, &mark("end"));
                    } else {
                        let _ = write!(o, "<w:fldSimple w:instr=\"{instr}\"{format}>");
                        self.shown_of_field(o, &r, &text);
                        o.push_str("</w:fldSimple>");
                    }
                }
                Ins::LinkStart(d) => {
                    open.close(o, "</w:hyperlink>");
                    open.add("</w:hyperlink>");
                    let mut more = String::new();
                    for (k, v) in [("w:tgtFrame", &d.window), ("w:tooltip", &d.tip)] {
                        more.extend(v.iter().map(|v| format!(" {k}=\"{}\"", xml_escape(v))));
                    }
                    if let Some(m) = d.to.strip_prefix('#') {
                        let _ = write!(o, "<w:hyperlink w:anchor=\"{}\"{more}>", xml_escape(m));
                    } else if d.to.is_empty() {
                        let _ = write!(o, "<w:hyperlink{more}>");
                    } else {
                        let id = rels.set("hyperlink", &d.to, true);
                        let _ = write!(o, "<w:hyperlink r:id=\"{id}\" w:history=\"1\"{more}>");
                    }
                }
                Ins::LinkEnd => {
                    open.close(o, "</w:hyperlink>");
                }
                Ins::FormStart(f) => {
                    let (a, b) = super::forms::docx(f);
                    o.push_str(&a);
                    open.add(b);
                }
                Ins::FormEnd => open.close_form(o, "</w:hyperlink>"),
                Ins::RubyStart(r) => {
                    let (base, size) = super::ruby::sizes(r, &p.ins[n + 1..], &self.by_id, p.style.as_deref(), self.d.default_rp.size.unwrap_or(12.));
                    let mut pc = r.pc.clone();
                    if super::ruby::size_of(&self.by_id, r.style.as_deref()).is_none() {
                        pc.size = Some(size);
                    }
                    let half = |v: f32| (v * 2.).round();
                    let (begin, end) = self.around();
                    let mut start = format!(
                        "{begin}<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{}\"/><w:hps w:val=\"{}\"/><w:hpsRaise w:val=\"{}\"/><w:hpsBaseText w:val=\"{}\"/><w:lid w:val=\"{}\"/></w:rubyPr><w:rt>",
                        r.align.word(), half(size), half(r.raise.unwrap_or(base)), half(base), xml_escape(pc.lang.as_deref().unwrap_or("ja-JP"))
                    );
                    let end = format!("</w:rubyBase></w:ruby></w:r>{end}");
                    // It goes around the change, and has none inside.
                    let ruby_change = self.change.as_ref().map(|c| c.0);
                    let before = (std::mem::replace(&mut self.ruby, end.clone()), std::mem::replace(&mut self.ruby_change, ruby_change));
                    let text = format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(&r.text));
                    let look = rpr(&pc, r.style.as_deref().map(|s| self.id(s)).as_deref());
                    self.run(&mut start, &look, &text);
                    start.push_str("</w:rt><w:rubyBase>");
                    if super::ruby::over_field(&p.ins, n) {
                        (self.ruby, self.ruby_change) = before;
                        self.guided = Some((start, end));
                        continue;
                    }
                    o.push_str(&start);
                    open.add(end);
                }
                Ins::RubyEnd if self.ruby.is_empty() => self.guided = None,
                Ins::RubyEnd => {
                    let end = std::mem::take(&mut self.ruby);
                    open.close(o, &end);
                }
                Ins::BookmarkStart(n) => {
                    let id = self.next_bookmark;
                    self.next_bookmark += 1;
                    self.marks.insert(n.clone(), id);
                    let _ = write!(o, "<w:bookmarkStart w:id=\"{id}\" w:name=\"{}\"{}/>", xml_escape(n), if self.d.is_reference_mark(n) { " ro:mark=\"1\"" } else { "" });
                }
                Ins::BookmarkEnd(n) => {
                    if let Some(id) = self.marks.remove(n) {
                        let _ = write!(o, "<w:bookmarkEnd w:id=\"{id}\"/>");
                    }
                }
                Ins::Note { final_, body, pc, mark } => {
                    self.anywhere |= self.inside != Inside::Text;
                    let (n, tag) = if *final_ {
                        self.n_endnotes += 1;
                        (self.n_endnotes, "endnote")
                    } else {
                        self.n_footnotes += 1;
                        (self.n_footnotes, "footnote")
                    };
                    let mut r = pc.clone();
                    r.vertical = Some(Vert::Super);
                    let rr = rpr(&r, None);
                    let ref_ = if *final_ { "endnoteReference" } else { "footnoteReference" };
                    let (follows, own) = mark.as_ref().map(|m| (" w:customMarkFollows=\"1\"", format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(m)))).unwrap_or_default();
                    self.run(o, &rr, &format!("<w:{ref_}{follows} w:id=\"{n}\"/>{own}"));
                    let saved = self.change.take();
                    self.prefix = Some(super::references::docx_note_mark(self.d, *final_, mark.as_deref()));
                    let mut b = String::new();
                    let mut nrels = std::mem::take(if *final_ { &mut self.endnotes_rels } else { &mut self.notes_rels });
                    let was = std::mem::replace(&mut self.inside, Inside::Apart);
                    self.blocks(body, &mut b, &mut nrels);
                    self.inside = was;
                    *(if *final_ { &mut self.endnotes_rels } else { &mut self.notes_rels }) = nrels;
                    if let Some(x) = self.prefix.take() {
                        let _ = write!(b, "<w:p>{x}</w:p>");
                    }
                    self.change = saved;
                    let target = if *final_ { &mut self.endnotes } else { &mut self.notes };
                    let _ = write!(target, "<w:{tag} w:id=\"{n}\">{b}</w:{tag}>");
                }
                Ins::Object(b) => self.object = Some((**b).clone()),
                x if self.object.is_some() && super::objects::picture(x).is_some() => {
                    let (Some(b), Some(im)) = (self.object.take(), super::objects::picture(x)) else { continue };
                    let Some(picture) = self.middle(im.middle, rels) else { continue };
                    let k = self.objects.iter().position(|x| std::sync::Arc::ptr_eq(&x.data, &b.data)).unwrap_or(self.objects.len());
                    let data = rels.set(b.relationship(), &format!("embeddings/{}", b.part(k)), false);
                    let n = self.docpr;
                    self.docpr += 1;
                    let x = super::objects::word(&b, n, &im, x, &picture, &data);
                    if k == self.objects.len() {
                        self.objects.push(b);
                    }
                    self.run(o, "", &x);
                }
                Ins::Image(im) => {
                    let x = self.image(im, rels);
                    self.run(o, &position(im.anchor.is_none(), im.rise), &x);
                }
                Ins::Chart(c) => {
                    self.charts.push(Chart { xml: c.xml.clone(), book: c.book.clone(), modern: c.modern.clone(), link: c.link.clone(), ..Default::default() });
                    let n = self.docpr;
                    let x = crate::chart::drawn(self.charts.len(), c.modern.as_deref(), |k, t| rels.set(k, &t, false), |g| self.drawing(emu(c.width), emu(c.height), c.anchor.as_ref(), &ooxml::numbered("Gráfico", n), &c.description, g));
                    self.run(o, "", &x);
                }
                Ins::TextBox(c) => {
                    let x = self.frame(c, rels);
                    self.run(o, &position(c.anchor.is_none(), c.rise), &x);
                }
                Ins::Figure(f) => {
                    let x = self.figure(f, rels);
                    self.run(o, "", &x);
                }
                Ins::Label(r) => {
                    let x = self.label(r);
                    self.run(o, "", &x);
                }
                Ins::Formula(e) => {
                    let (begin, end) = self.around();
                    o.extend([begin, super::formulas::aligned(super::formulas::to_omml(e, &p.ins), &p.pp), end]);
                }
                Ins::CommentStart(i) => {
                    self.anywhere |= self.inside == Inside::Apart;
                    let _ = write!(o, "<w:commentRangeStart w:id=\"{i}\"/>");
                }
                Ins::CommentEnd(i) => {
                    let _ = write!(o, "<w:commentRangeEnd w:id=\"{i}\"/><w:r><w:commentReference w:id=\"{i}\"/></w:r>");
                }
                Ins::ChangeStart { id, .. } => self.change = super::deletions::change(i).map(|m| (*id, m)),
                Ins::FormatStart(f) => {
                    let who = self.who(&f.author, &f.date);
                    let was = f.before.as_ref().map(|(s, pc)| rpr(pc, s.as_deref().map(|s| self.id(s)).as_deref()));
                    self.format = Some((who, was));
                }
                Ins::FormatEnd => self.format = None,
                // The paragraph has been cut at them.
                Ins::DeletedBreak(_) => {}
                Ins::ChangeEnd(id) => {
                    if self.change.as_ref().is_some_and(|c| c.0 == *id) {
                        self.change = None;
                    }
                }
            }
        }
        open.close_all(o);
        self.format = None;
        o.push_str("</w:p>");
    }

    /// The attributes of a tracked change of format.
    fn who(&mut self, author: &str, f: &str) -> String {
        self.formats += 1;
        format!("w:id=\"{}\" w:author=\"{}\" w:date=\"{}\"{}", 5_000_000 + self.formats, xml_escape(author), xml_escape(&date(f)), self.note(f))
    }
    /// The note of a tracked change, for ODF: Word has none, and nobody would see it there, so the settings say
    /// that it has to go before it gets to others (`document::edit::for_word`). Each run says it again, so there is a limit for all.
    fn note(&self, f: &str) -> String {
        let note = super::model::date_and_note(f).1;
        let spent = self.said.get() + note.len();
        if self.others || note.is_empty() || spent > 8 << 20 {
            return String::new();
        }
        self.said.set(spent);
        format!(" ro:note=\"{}\"", xml_escape(note).replace('\n', "&#10;"))
    }
    /// The mark of an end of paragraph or of a row.
    fn mark(&mut self, m: &Mark) -> String {
        let inserted = if m.kind == ChangeKind::Insertion { Some((&m.author, &m.date)) } else { m.inserted.as_deref().map(|x| (&x.0, &x.1)) };
        let mut o = inserted.map(|(a, d)| format!("<w:ins {}/>", self.who(a, d))).unwrap_or_default();
        if m.kind == ChangeKind::Deleted {
            let _ = write!(o, "<w:del {}/>", self.who(&m.author, &m.date));
        }
        o
    }
    /// What opens and closes the tracked change there is, if there is one.
    fn around(&self) -> (String, String) {
        match self.change.as_ref().filter(|c| self.ruby.is_empty() || self.ruby_change != Some(c.0)) {
            Some((id, m)) => {
                let e = if m.kind == ChangeKind::Insertion { "w:ins" } else { "w:del" };
                let open = |e: &str, id: usize, author: &str, f: &str| format!("<{e} w:id=\"{id}\" w:author=\"{}\" w:date=\"{}\"{}>", xml_escape(author), xml_escape(&date(f)), self.note(f));
                let (mut a, mut z) = (open(e, 9000 + id, &m.author, &m.date), format!("</{e}>"));
                if let Some(x) = &m.inserted {
                    a.insert_str(0, &open("w:ins", 3_000_000 + id, &x.0, &x.1));
                    z += "</w:ins>";
                }
                (a, z)
            }
            None => (String::new(), String::new()),
        }
    }
    /// The result of a field, with its guide if it has one.
    fn shown_of_field(&mut self, o: &mut String, rpr: &str, x: &str) {
        let Some((start, end)) = self.guided.take() else { return self.run(o, rpr, x) };
        o.push_str(&start);
        let was = std::mem::replace(&mut self.ruby_change, self.change.as_ref().map(|c| c.0));
        self.ruby = end;
        self.run(o, rpr, x);
        o.push_str(&std::mem::take(&mut self.ruby));
        self.ruby_change = was;
    }
    /// A run of text, inside its tracked change if there is one.
    fn run(&self, o: &mut String, rpr: &str, x: &str) {
        let (begin, end) = self.around();
        o.push_str(&begin);
        o.push_str("<w:r>");
        if let Some((who, was)) = &self.format {
            // What nobody says how it was, was as it is.
            let _ = write!(o, "<w:rPr>{rpr}<w:rPrChange {who}><w:rPr>{}</w:rPr></w:rPrChange></w:rPr>", was.as_deref().unwrap_or(rpr));
        } else if !rpr.is_empty() {
            let _ = write!(o, "<w:rPr>{rpr}</w:rPr>");
        }
        // Of a field, whose words are others when it is deleted.
        let gone = matches!(&self.change, Some((_, m)) if m.kind == ChangeKind::Deleted);
        match ["instrText", "t"].into_iter().zip(["delInstrText", "delText"]).filter(|_| gone).find_map(|(a, b)| Some((x.strip_prefix("<w:")?.strip_prefix(a).filter(|x| x.starts_with([' ', '>']))?.strip_suffix(">")?.strip_suffix(a)?, b))) {
            Some((x, tag)) => {
                let _ = write!(o, "<w:{tag}{x}{tag}>");
            }
            None => o.push_str(x),
        }
        o.push_str("</w:r>");
        o.push_str(&end);
    }

    fn middle(&mut self, m: usize, rels: &mut Rels) -> Option<String> {
        let (n, _) = self.d.media.get(m)?;
        self.used.insert(m);
        if let Some(id) = rels.media.get(&m) {
            return Some(id.clone());
        }
        let id = rels.set("image", &format!("media/{n}"), false);
        rels.media.insert(m, id.clone());
        Some(id)
    }

    fn image(&mut self, im: &Image, rels: &mut Rels) -> String {
        let Some(rid) = self.middle(im.middle, rels) else { return String::new() };
        if let Some(l) = &im.signature {
            let n = self.docpr;
            self.docpr += 1;
            let mut x = l.word(n, &rid, (im.width, im.height));
            if !im.description.is_empty() {
                x = x.replacen(" style=\"", &format!(" alt=\"{}\" style=\"", xml_escape(&im.description)), 1);
            }
            return super::objects::arranged(x, im);
        }
        let (cx, cy) = (emu(im.width), emu(im.height));
        let n = self.docpr;
        let called = if im.name.is_empty() { ooxml::numbered("Imagen", n) } else { im.name.clone() };
        let g = format!("<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"{}\" descr=\"{}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\">{}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>", xml_escape(&called), xml_escape(&im.description), if im.washout { super::typography::DML_WASHOUT.into() } else { im.look.xml() });
        self.map = im.map.clone();
        self.kept = im.kept.word();
        self.framed = im.kept.word.clone();
        self.drawing(cx, cy, im.anchor.as_ref(), &called, &im.description, &g)
    }

    fn frame(&mut self, c: &TextBox, rels: &mut Rels) -> String {
        let (cx, cy) = (emu(c.width), emu(c.height));
        let mut b = String::new();
        let saved = self.change.take();
        let was = self.inside;
        if was == Inside::Text {
            self.inside = Inside::Box;
        }
        self.blocks(&c.blocks, &mut b, rels);
        self.inside = was;
        self.change = saved;
        if !b.ends_with("</w:p>") {
            b.push_str("<w:p/>");
        }
        let fill = c.background.as_ref().map_or("<a:noFill/>".to_string(), |f| format!("<a:solidFill><a:srgbClr val=\"{f}\"/></a:solidFill>"));
        let fill = match &c.fill {
            Some(s) => Some(self.fill_of(s, rels)).filter(|x| !x.is_empty()).unwrap_or(fill),
            None => fill,
        };
        let line = c.border.as_ref().map_or("<a:ln><a:noFill/></a:ln>".to_string(), |x| format!("<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:ln>", emu(x.width), x.color));
        let link = c.link.filter(|l| l.chain <= 65_535 && l.seq <= 65_535);
        let text = match link {
            Some(l) if l.seq > 0 => format!("<wps:linkedTxbx id=\"{}\" seq=\"{}\"/>", l.chain, l.seq),
            _ => format!("<wps:txbx{}><w:txbxContent>{b}</w:txbxContent></wps:txbx>", link.map_or(String::new(), |l| format!(" id=\"{}\"", l.chain))),
        };
        let fit = if c.grows && link.is_none() { format!("<a:spAutoFit/>{}", ooxml::grows_mark()) } else { "<a:noAutofit/>".into() };
        let [top, right, bottom, left] = c.padding.map(emu);
        let g = format!("<a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill}{line}</wps:spPr>{text}<wps:bodyPr lIns=\"{left}\" tIns=\"{top}\" rIns=\"{right}\" bIns=\"{bottom}\">{fit}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic>");
        let n = self.docpr;
        self.kept = c.kept.word();
        self.framed = c.kept.word.clone();
        let called = if c.name.is_empty() { ooxml::numbered("Cuadro", n) } else { c.name.clone() };
        let d = self.drawing(cx, cy, c.anchor.as_ref(), &called, "", &g);
        format!("<mc:AlternateContent><mc:Choice Requires=\"wps\">{d}</mc:Choice></mc:AlternateContent>")
    }

    /// Text as a shape, in VML as Word writes its watermarks.
    fn label(&mut self, r: &Label) -> String {
        let n = self.docpr;
        self.docpr += 1;
        let name = if r.watermark { format!("PowerPlusWaterMarkObject{n}") } else { format!("Rotulo{n}") };
        let mut style = format!("position:absolute;margin-left:0;margin-top:0;width:{:.1}pt;height:{:.1}pt;", r.width, r.height);
        if r.rotation.abs() > 0.01 {
            let _ = write!(style, "rotation:{};", ((-r.rotation).rem_euclid(360.) * 100.).round() / 100.);
        }
        match &r.anchor {
            Some(a) => {
                let pos = |al: Option<&str>, rel: &str, axis: &str, d: f32| match al {
                    Some(v) => format!("mso-position-{axis}:{v};mso-position-{axis}-relative:{rel};"),
                    None => format!("margin-{}:{:.1}pt;mso-position-{axis}-relative:{rel};", if axis == "horizontal" { "left" } else { "top" }, d),
                };
                let ah = a.h_align.map(|x| match x {
                    HAlign::Left => "left",
                    HAlign::Center => "center",
                    HAlign::Right => "right",
                });
                let av = a.v_align.map(|x| match x {
                    VAlign::Top => "top",
                    VAlign::Center => "center",
                    VAlign::Bottom => "bottom",
                });
                let rh = a.rel_h.vml();
                let rv = a.rel_v.vml();
                style = style.replace("margin-left:0;margin-top:0;", "");
                style.push_str(&pos(ah, rh, "horizontal", a.x));
                style.push_str(&pos(av, rv, "vertical", a.y));
                if a.fitting == Wrap::Behind {
                    style.push_str("z-index:-251657216;");
                }
            }
            None => style = style.replace("position:absolute;margin-left:0;margin-top:0;", ""),
        }
        format!(
            "<w:pict><v:shapetype id=\"_x0000_t136\" coordsize=\"21600,21600\" o:spt=\"136\" adj=\"10800\" path=\"m@7,l@8,m@5,21600l@6,21600e\"><v:path textpathok=\"t\" o:connecttype=\"custom\"/><v:textpath on=\"t\" fitshape=\"t\"/><o:lock v:ext=\"edit\" text=\"t\" shapetype=\"t\"/></v:shapetype><v:shape id=\"{name}\" type=\"#_x0000_t136\" style=\"{}\" o:allowincell=\"f\" fillcolor=\"#{}\" stroked=\"f\"><v:fill opacity=\"{:.2}\"/><v:textpath on=\"t\" style=\"font-family:&quot;{}&quot;;font-size:1pt\" string=\"{}\"/></v:shape></w:pict>",
            xml_escape(style.trim_end_matches(';')),
            r.color,
            r.opacity.clamp(0., 1.),
            xml_escape(&r.font),
            xml_escape(&r.text)
        )
    }

    fn drawing(&mut self, cx: i64, cy: i64, anchor: Option<&Anchor>, name: &str, description: &str, g: &str) -> String {
        let n = self.own_number.take().unwrap_or_else(|| {
            self.docpr += 1;
            self.docpr - 1
        });
        let framed = std::mem::take(&mut self.framed);
        let g = word_kept::box_to_word(&framed, g.to_string());
        let say = |k: &str| framed.get(word_kept::FRAMED, k);
        let flag = |k: &str, usual: u8| if say(k).is_some_and(|v| matches!(v, "0" | "1")) { 1 - usual } else { usual };
        let mut inside = self.map.take().map(|m| m.ext_list()).unwrap_or_default();
        if say("decorative").is_some() {
            const DECORATIVE: &str = "<a:ext uri=\"{C183D7F6-B498-43B3-948B-1728B52AA6E4}\"><adec:decorative xmlns:adec=\"http://schemas.microsoft.com/office/drawing/2017/decorative\" val=\"1\"/></a:ext></a:extLst>";
            inside = match inside.strip_suffix("</a:extLst>") {
                Some(x) => format!("{x}{DECORATIVE}"),
                None => format!("{inside}<a:extLst>{DECORATIVE}"),
            };
        }
        let more: String = ["title", "hidden"].iter().filter_map(|k| Some(format!(" {k}=\"{}\"", say(k)?))).collect();
        let inside = if inside.is_empty() { "/>".to_string() } else { format!(">{inside}</wp:docPr>") };
        let pr = format!("<wp:docPr id=\"{n}\" name=\"{}\" descr=\"{}\"{more}{}{inside}", xml_escape(name), xml_escape(description), std::mem::take(&mut self.kept));
        let locks: String = say("locks").map(|v| v.split(' ').filter(|l| word_kept::LOCKS.contains(l)).map(|l| format!(" {l}=\"1\"")).collect()).unwrap_or_default();
        let locks = if locks.is_empty() { "<wp:cNvGraphicFramePr/>".to_string() } else { format!("<wp:cNvGraphicFramePr><a:graphicFrameLocks{locks}/></wp:cNvGraphicFramePr>") };
        let Some(a) = anchor else {
            return format!("<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{pr}{locks}{g}</wp:inline></w:drawing>");
        };
        let [above, below, left, right] = a.margin.map(emu);
        let behind = a.fitting == Wrap::Behind;
        let rh = a.rel_h.word();
        let rv = a.rel_v.word();
        let ph = match a.h_align {
            Some(_) if say("halign").is_some_and(|v| matches!(v, "inside" | "outside")) => format!("<wp:align>{}</wp:align>", say("halign").unwrap_or("inside")),
            Some(HAlign::Left) => "<wp:align>left</wp:align>".to_string(),
            Some(HAlign::Center) => "<wp:align>center</wp:align>".to_string(),
            Some(HAlign::Right) => "<wp:align>right</wp:align>".to_string(),
            None => format!("<wp:posOffset>{}</wp:posOffset>", emu(a.x)),
        };
        let pv = match a.v_align {
            Some(_) if say("valign").is_some_and(|v| matches!(v, "inside" | "outside")) => format!("<wp:align>{}</wp:align>", say("valign").unwrap_or("inside")),
            Some(VAlign::Top) => "<wp:align>top</wp:align>".to_string(),
            Some(VAlign::Center) => "<wp:align>center</wp:align>".to_string(),
            Some(VAlign::Bottom) => "<wp:align>bottom</wp:align>".to_string(),
            None => format!("<wp:posOffset>{}</wp:posOffset>", emu(a.y)),
        };
        let fitting = match a.fitting {
            Wrap::Behind | Wrap::InFront => "<wp:wrapNone/>",
            Wrap::Square if a.contour.is_some() => {
                let side = match a.side {
                    WrapSide::Both => "bothSides",
                    WrapSide::Left => "left",
                    WrapSide::Right => "right",
                    WrapSide::Largest => "largest",
                };
                &a.contour.as_ref().map(|c| c.word("wp", side)).unwrap_or_default()
            }
            Wrap::Square => match a.side {
                WrapSide::Both => "<wp:wrapSquare wrapText=\"bothSides\"/>",
                WrapSide::Left => "<wp:wrapSquare wrapText=\"left\"/>",
                WrapSide::Right => "<wp:wrapSquare wrapText=\"right\"/>",
                WrapSide::Largest => "<wp:wrapSquare wrapText=\"largest\"/>",
            },
            Wrap::TopAndBottom => "<wp:wrapTopAndBottom/>",
        };
        // Where and how big in parts of something: those that do not know it have it beside.
        let part = |k: &str| {
            let (of, n) = say(k)?.split_once(' ')?;
            Some((of.chars().all(|c| c.is_ascii_alphabetic()).then_some(of)?.to_string(), n.parse::<i32>().ok()?))
        };
        let place = |axis: char, plain: String| match part(if axis == 'H' { "posh" } else { "posv" }) {
            Some((of, n)) => format!("<mc:AlternateContent><mc:Choice Requires=\"wp14\"><wp:position{axis} relativeFrom=\"{of}\"><wp14:pctPos{axis}Offset>{n}</wp14:pctPos{axis}Offset></wp:position{axis}></mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>"),
            None => plain,
        };
        let across = place('H', format!("<wp:positionH relativeFrom=\"{rh}\">{ph}</wp:positionH>"));
        let down = place('V', format!("<wp:positionV relativeFrom=\"{rv}\">{pv}</wp:positionV>"));
        let size: String = [("relw", 'H', "Width"), ("relh", 'V', "Height")].iter().filter_map(|(k, axis, side)| Some((part(k)?, axis, side))).map(|((of, n), axis, side)| format!("<wp14:sizeRel{axis} relativeFrom=\"{of}\"><wp14:pct{side}>{n}</wp14:pct{side}></wp14:sizeRel{axis}>")).collect();
        let (locked, in_cell, over) = (flag("locked", 0), flag("layoutInCell", 1), flag("allowOverlap", 1));
        format!("<w:drawing><wp:anchor distT=\"{above}\" distB=\"{below}\" distL=\"{left}\" distR=\"{right}\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"{}\" locked=\"{locked}\" layoutInCell=\"{in_cell}\" allowOverlap=\"{over}\"><wp:simplePos x=\"0\" y=\"0\"/>{across}{down}<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{fitting}{pr}{locks}{g}{size}</wp:anchor></w:drawing>", BASE_DEPTH + a.depth.filter(|z| *z < BASE_DEPTH).unwrap_or(n), behind as u8)
    }

    fn table(&mut self, t: &Table, space: [f32; 2], o: &mut String, rels: &mut Rels) {
        o.push_str("<w:tbl><w:tblPr");
        o.push_str(&t.kept.attr("table"));
        o.push_str(&t.name.attr("name"));
        if t.numbers {
            o.push_str(" ro:numbers=\"1\"");
        }
        for (k, v) in ["above", "below"].iter().zip(space) {
            if v > 0. {
                let _ = write!(o, " ro:{k}=\"{}\"", tw(v));
            }
        }
        o.push('>');
        let start = o.len();
        if let Some(f) = &t.float {
            o.push_str(&f.word());
        }
        if t.rtl {
            o.push_str("<w:bidiVisual/>");
        }
        let total: f32 = t.columns.iter().sum();
        match t.width {
            _ if t.percent.is_some() => {
                let _ = write!(o, "<w:tblW w:w=\"{}\" w:type=\"pct\"/>", (t.percent.unwrap_or(100.) * 50.).round());
            }
            Some(a) => {
                let _ = write!(o, "<w:tblW w:w=\"{}\" w:type=\"dxa\"/>", tw(a));
            }
            None => {
                let _ = write!(o, "<w:tblW w:w=\"{}\" w:type=\"dxa\"/>", tw(total));
            }
        }
        if let Some(a) = t.align {
            let v = match a {
                Align::Center => "center",
                Align::Right => "right",
                _ => "left",
            };
            let _ = write!(o, "<w:jc w:val=\"{v}\"/>");
        }
        if let Some(s) = t.cell_spacing {
            let _ = write!(o, "<w:tblCellSpacing w:w=\"{}\" w:type=\"dxa\"/>", tw(s));
        }
        if let Some(s) = t.indent {
            let _ = write!(o, "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", tw(s));
        }
        if let Some(f) = &t.background {
            let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/>");
        }
        o.push_str("<w:tblLayout w:type=\"fixed\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/>");
        for (k, v) in [("Caption", &t.title), ("Description", &t.description)] {
            if !v.is_empty() {
                let _ = write!(o, "<w:tbl{k} w:val=\"{}\"/>", xml_escape(v));
            }
        }
        put_from(&t.word, &word_kept::TABLE, start, o);
        o.push_str("</w:tblPr><w:tblGrid>");
        for c in &t.columns {
            let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", tw(*c));
        }
        o.push_str("</w:tblGrid>");
        // Formatting of the cell that starts each vertical merge, per column.
        let mut top: HashMap<usize, &Cell> = HashMap::new();
        for f in &t.rows {
            o.push_str("<w:tr>");
            // The room that a row leaves at its start is a cell with nothing in it.
            let mut word = f.word.clone();
            let room = word.get("w:gridBefore", "w:val").and_then(|v| v.parse::<u32>().ok());
            let room = room.filter(|n| matches!(f.cells.first(), Some(c) if c.span == *n && c.vmerge == VMerge::No && f.cells.len() > 1 && matches!(&c.blocks[..], [Block::P(p)] if p.ins.is_empty())));
            if room.is_none() {
                word.without("w:gridBefore");
                word.without("w:wBefore");
            }
            if f.cant_split || f.height.is_some() || f.header || f.mark.is_some() || !word.is_empty() {
                o.push_str("<w:trPr>");
                let start = o.len();
                if f.cant_split {
                    o.push_str("<w:cantSplit/>");
                }
                if let Some((a, exact)) = f.height {
                    let _ = write!(o, "<w:trHeight w:val=\"{}\" w:hRule=\"{}\"/>", tw(a), if exact { "exact" } else { "atLeast" });
                }
                if f.header {
                    o.push_str("<w:tblHeader/>");
                }
                if let Some(m) = &f.mark {
                    let m = self.mark(m);
                    o.push_str(&m);
                }
                put_from(&word, &word_kept::ROW, start, o);
                o.push_str("</w:trPr>");
            }
            let mut col = room.unwrap_or(0) as usize;
            for c in f.cells.iter().skip(usize::from(room.is_some())) {
                let span = c.span.max(1) as usize;
                let width: f32 = t.columns.iter().skip(col).take(span).sum();
                let base = match c.vmerge {
                    VMerge::Continue => top.get(&col).copied().unwrap_or(c),
                    VMerge::Start => {
                        top.insert(col, c);
                        c
                    }
                    VMerge::No => c,
                };
                let _ = write!(o, "<w:tc><w:tcPr{}{}>", base.kept.attr("cell"), c.value.attr("value"));
                let start = o.len();
                let _ = write!(o, "<w:tcW w:w=\"{}\" w:type=\"dxa\"/>", tw(width));
                if span > 1 {
                    let _ = write!(o, "<w:gridSpan w:val=\"{span}\"/>");
                }
                match c.vmerge {
                    VMerge::Start => o.push_str("<w:vMerge w:val=\"restart\"/>"),
                    VMerge::Continue => o.push_str("<w:vMerge/>"),
                    VMerge::No => {}
                }
                if base.borders.iter().any(|b| b.is_some()) {
                    o.push_str("<w:tcBorders>");
                    for (i, n) in [(0, "top"), (2, "left"), (1, "bottom"), (3, "right")] {
                        if let Some(x) = &base.borders[i] {
                            o.push_str(&border(n, x.as_ref()));
                        }
                    }
                    o.push_str("</w:tcBorders>");
                }
                // Word does not paint the one of the whole table.
                if let Some(f) = base.background.as_ref().or(t.background.as_ref()) {
                    let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/>");
                }
                if let Some(r) = base.fill {
                    let _ = write!(o, "<w:tcMar><w:top w:w=\"{}\" w:type=\"dxa\"/><w:left w:w=\"{}\" w:type=\"dxa\"/><w:bottom w:w=\"{}\" w:type=\"dxa\"/><w:right w:w=\"{}\" w:type=\"dxa\"/></w:tcMar>", tw(r[0]), tw(r[2]), tw(r[1]), tw(r[3]));
                }
                if base.turn != 0 {
                    let _ = write!(o, "<w:textDirection w:val=\"{}\"/>", if base.turn < 0 { "btLr" } else { "tbRl" });
                }
                if let Some(v) = base.valign {
                    let v = match v {
                        CellVAlign::Top => "top",
                        CellVAlign::Center => "center",
                        CellVAlign::Bottom => "bottom",
                    };
                    let _ = write!(o, "<w:vAlign w:val=\"{v}\"/>");
                }
                put_from(&base.word, &word_kept::CELL, start, o);
                o.push_str("</w:tcPr>");
                let mut b = String::new();
                if c.vmerge != VMerge::Continue {
                    self.blocks(&c.blocks, &mut b, rels);
                }
                if !b.ends_with("</w:p>") {
                    b.push_str("<w:p/>");
                }
                o.push_str(&b);
                o.push_str("</w:tc>");
                col += span;
            }
            if f.cells.is_empty() {
                o.push_str("<w:tc><w:p/></w:tc>");
            }
            o.push_str("</w:tr>");
        }
        o.push_str("</w:tbl>");
    }

    // ---------- Sections ----------

    /// `pages`: those of the first page or the even ones with something of their own are not a file with the others,
    /// though they say the same: what is written in one would be seen in both.
    fn header(&mut self, b: &[Block], footer: bool, pages: u8) -> String {
        if let Some((.., n)) = self.headers.iter().find(|(x, k, n)| x == b && *k == pages && n.starts_with(if footer { "footer" } else { "header" })) {
            return n.clone();
        }
        let n = format!("{}{}.xml", if footer { "footer" } else { "header" }, self.parts.len() + 1);
        let mut r = Rels::default();
        let mut x = String::new();
        let saved = self.change.take();
        let was = std::mem::replace(&mut self.inside, Inside::Apart);
        // It is not in the named sections of the text it is written among.
        let around = self.sections.apart();
        self.blocks(b, &mut x, &mut r);
        self.sections.back(around);
        self.inside = was;
        self.change = saved;
        if !x.ends_with("</w:p>") {
            x.push_str("<w:p/>");
        }
        let e = if footer { "ftr" } else { "hdr" };
        let xml = format!("{X}<w:{e} {NAMESPACES}>{x}</w:{e}>");
        self.parts.push((n.clone(), xml, r));
        self.headers.push((b.to_vec(), pages, n.clone()));
        n
    }

    fn sect(&mut self, s: &Section, first_line: bool, rels: &mut Rels) -> String {
        let p = &s.page;
        let mut o = String::from("<w:sectPr");
        if let Some(n) = &p.style_name {
            let _ = write!(o, " ro:page=\"{}\"", xml_escape(n));
        }
        if let Some(l) = &p.layout {
            o.push_str(&l.word(self.d, p));
            o.push_str(&super::page_layout::borrowed(p, self.even_pages));
            if let Some(f) = &p.first {
                o.push_str(&f.word());
            }
        }
        // Word has one colour for all the pages.
        if let Some(all) = page_color(self.d).filter(|c| p.background.as_ref() != Some(c)) {
            let _ = write!(o, " ro:fill=\"{} {all}\"", p.background.as_deref().unwrap_or("none"));
        }
        o.push('>');
        let start = o.len();
        let has_header = self.d.sections.iter().any(|s| s.page.header.shown() || s.page.header.first_line.is_some());
        let has_footer = self.d.sections.iter().any(|s| s.page.footer.shown() || s.page.footer.first_line.is_some());
        for (footer, c, any) in [(false, &p.header, has_header), (true, &p.footer, has_footer)] {
            // The first ones without any say nothing: an empty one would take its place in the page.
            let none = !c.shown() && c.first_line.is_none();
            if !any || none && !self.had_header[footer as usize] {
                continue;
            }
            let had = std::mem::replace(&mut self.had_header[footer as usize], true);
            let tag = if footer { "footerReference" } else { "headerReference" };
            let empty: Vec<Block> = vec![];
            let normal = c.normal.as_deref().unwrap_or(&empty);
            let mut refs = vec![];
            // Where there was none before, not saying it is enough: an empty one would push the text.
            let only_some = [&c.even_pages, &c.first_line].into_iter().flatten().any(|b| !b.is_empty());
            let usual = c.normal.is_some() || !only_some || self.had_usual[footer as usize];
            if usual {
                refs.push(("default", normal, 0));
                self.had_usual[footer as usize] = true;
            }
            if self.even_pages && (usual || had || c.even_pages.is_some()) {
                refs.push(("even", c.even_pages.as_deref().unwrap_or(normal), c.even_pages.is_some() as u8));
            }
            if let Some(x) = &c.first_line {
                refs.push(("first", x, 2));
            } else if p.header.first_line.is_some() || p.footer.first_line.is_some() {
                refs.push(("first", normal, 0));
            }
            for (kind, b, pages) in refs {
                let part = self.header(b, footer, pages);
                let id = rels.set(if footer { "footer" } else { "header" }, &part, false);
                let _ = write!(o, "<w:{tag} w:type=\"{kind}\" r:id=\"{id}\"/>");
            }
        }
        // Here too: some programs only look for them in the sections.
        for (k, n) in ["footnotePr", "endnotePr"].iter().enumerate() {
            let x = super::references::note_numbers_xml(self.d, k);
            if !x.is_empty() {
                let _ = write!(o, "<w:{n}>{x}</w:{n}>");
            }
        }
        if s.continuous && !first_line {
            o.push_str("<w:type w:val=\"continuous\"/>");
        } else if let Some(odd) = p.side {
            let _ = write!(o, "<w:type w:val=\"{}Page\"/>", if odd { "odd" } else { "even" });
        }
        let _ = write!(o, "<w:pgSz w:w=\"{}\" w:h=\"{}\"{}/>", tw(p.width), tw(p.height), if p.horizontal { " w:orient=\"landscape\"" } else { "" });
        let m = p.word_margin();
        let _ = write!(o, "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"{}\"/>", tw(m[0]), tw(m[1]), tw(m[2]), tw(m[3]), tw(p.header_dist), tw(p.footer_dist), tw(p.gutter));
        if p.borders.iter().any(Option::is_some) {
            let (far, all) = p.word_borders();
            let _ = write!(o, "<w:pgBorders w:offsetFrom=\"{}\">", if far { "page" } else { "text" });
            for (k, n) in [(0, "top"), (2, "left"), (1, "bottom"), (3, "right")] {
                if let Some(b) = &all[k] {
                    o.push_str(&border(n, Some(b)));
                }
            }
            o.push_str("</w:pgBorders>");
        }
        o.push_str(&super::typography::docx_ln_num_type(self.d));
        if p.page_num_start.is_some() || p.page_num_format.is_some() {
            o.push_str("<w:pgNumType");
            if let Some(f) = &p.page_num_format {
                let _ = write!(o, " w:fmt=\"{}\"", xml_escape(f));
            }
            if let Some(n) = p.page_num_start {
                let _ = write!(o, " w:start=\"{n}\"");
            }
            o.push_str("/>");
        }
        if let Some(c) = super::typography::docx_cols(p) {
            o.push_str(&c);
        } else if p.columns > 1 {
            let _ = write!(o, "<w:cols w:num=\"{}\" w:space=\"{}\"{}/>", p.columns, tw(p.column_gap), if p.col_separator { " w:sep=\"1\"" } else { "" });
        } else if (p.column_gap - Page::default().column_gap).abs() > 0.05 {
            let _ = write!(o, "<w:cols w:space=\"{}\"/>", tw(p.column_gap));
        }
        if p.header.first_line.is_some() || p.footer.first_line.is_some() {
            o.push_str("<w:titlePg/>");
        }
        if p.rtl {
            o.push_str("<w:bidi/>");
        }
        if p.grid > 0. {
            let _ = write!(o, "<w:docGrid w:type=\"lines\" w:linePitch=\"{}\"/>", tw(p.grid));
        }
        put_from(&p.word, &word_kept::SECTION, start, &mut o);
        o + "</w:sectPr>"
    }
}

pub(super) fn border(n: &str, b: Option<&Border>) -> String {
    match b {
        None => format!("<w:{n} w:val=\"nil\"/>"),
        Some(b) => {
            let v = match b.style {
                BorderStyle::Simple => "single",
                BorderStyle::Double => "double",
                BorderStyle::Points => "dotted",
                BorderStyle::Dashed => "dashed",
                BorderStyle::Other(n) => n,
            };
            format!("<w:{n} w:val=\"{v}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"{}\"/>", ((b.width * 8.).round() as i64).clamp(2, 96), b.space.round().clamp(0., 31.) as i64, b.color)
        }
    }
}

const HIGHLIGHTS: &[(&str, &str)] = &[
    ("FFFF00", "yellow"),
    ("00FF00", "green"),
    ("00FFFF", "cyan"),
    ("FF00FF", "magenta"),
    ("0000FF", "blue"),
    ("FF0000", "red"),
    ("000080", "darkBlue"),
    ("008080", "darkCyan"),
    ("008000", "darkGreen"),
    ("800080", "darkMagenta"),
    ("800000", "darkRed"),
    ("808000", "darkYellow"),
    ("808080", "darkGray"),
    ("C0C0C0", "lightGray"),
    ("000000", "black"),
    ("FFFFFF", "white"),
];
pub fn highlight_by_name(n: &str) -> Option<&'static str> {
    HIGHLIGHTS.iter().find(|x| x.1 == n).map(|x| x.0)
}

/// Character properties in the order Word requires.
fn rpr(c: &PropC, style: Option<&str>) -> String {
    let mut o = String::new();
    if let Some(s) = style {
        let _ = write!(o, "<w:rStyle w:val=\"{}\"/>", xml_escape(s));
    }
    if let Some(k) = c.kept.word() {
        let _ = write!(o, "<ro:odf xmlns:ro=\"{}\" l=\"{k}\"/>", ooxml::chart::ODF_URI);
    }
    if c.font.is_some() || c.font_east_asia.is_some() || c.font_complex.is_some() {
        o.push_str("<w:rFonts");
        if let Some(f) = &c.font {
            let _ = write!(o, " w:ascii=\"{0}\" w:hAnsi=\"{0}\"", xml_escape(f));
        }
        if let Some(f) = &c.font_east_asia {
            let _ = write!(o, " w:eastAsia=\"{}\"", xml_escape(f));
        }
        if let Some(f) = &c.font_complex {
            let _ = write!(o, " w:cs=\"{}\"", xml_escape(f));
        }
        o.push_str("/>");
    }
    let b = |o: &mut String, n: &str, v: Option<bool>| {
        if let Some(v) = v {
            let _ = write!(o, "<w:{n}{}/>", if v { "" } else { " w:val=\"0\"" });
        }
    };
    b(&mut o, "b", c.bold);
    b(&mut o, "bCs", c.bold_complex.or(c.bold));
    b(&mut o, "i", c.italic);
    b(&mut o, "iCs", c.italic_complex.or(c.italic));
    b(&mut o, "caps", c.caps);
    b(&mut o, "smallCaps", c.small_caps);
    match c.strike {
        Some(0) => o.push_str("<w:strike w:val=\"0\"/>"),
        Some(2) => o.push_str("<w:dstrike/>"),
        Some(_) => o.push_str("<w:strike/>"),
        None => {}
    }
    b(&mut o, "outline", c.shape_outline);
    b(&mut o, "shadow", c.shadow);
    match c.relief {
        Some(Relief::Raised) => o.push_str("<w:emboss/>"),
        Some(Relief::Sunken) => o.push_str("<w:imprint/>"),
        Some(Relief::No) => o.push_str("<w:emboss w:val=\"0\"/><w:imprint w:val=\"0\"/>"),
        None => {}
    }
    if c.lang.as_deref() == Some(NOT_CHECKED) {
        o.push_str("<w:noProof/>");
    }
    b(&mut o, "vanish", c.hidden);
    match c.color.as_deref() {
        // As Word does: LibreOffice does not draw faded letters whose colour is automatic.
        None | Some("auto") if c.opacity.is_some() => o.push_str("<w:color w:val=\"000000\" w:themeColor=\"text1\"/>"),
        Some(x) => {
            o.push_str("<w:color w:val=\"");
            o.push_str(x);
            if let Some((n, lighter, darker)) = c.color_theme.and_then(|k| ooxml::theme::picked::wml((k as u32) << 24)) {
                let _ = write!(o, "\" w:themeColor=\"{n}");
                for (k, v) in [("Tint", lighter), ("Shade", darker)] {
                    if let Some(v) = v {
                        let _ = write!(o, "\" w:theme{k}=\"{v}");
                    }
                }
            }
            o.push_str("\"/>");
        }
        None => {}
    }
    if let Some(x) = c.char_spacing {
        let _ = write!(o, "<w:spacing w:val=\"{}\"/>", tw(x));
    }
    if let Some(x) = c.scale {
        let _ = write!(o, "<w:w w:val=\"{x}\"/>");
    }
    if let Some(x) = c.kern {
        let _ = write!(o, "<w:kern w:val=\"{}\"/>", 2 * x as u8);
    }
    if let Some(x) = c.raise {
        let _ = write!(o, "<w:position w:val=\"{}\"/>", (x * 2.).round().clamp(-3276., 3276.));
    }
    let half = |t: f32| ((t * 2.).round() as i64).clamp(2, 3276);
    if let Some(t) = c.size {
        let _ = write!(o, "<w:sz w:val=\"{}\"/>", half(t));
    }
    if let Some(t) = c.size_complex.or(c.size) {
        let _ = write!(o, "<w:szCs w:val=\"{}\"/>", half(t));
    }
    if let Some(r) = c.highlight.as_deref() {
        match HIGHLIGHTS.iter().find(|x| x.0 == r) {
            Some((_, n)) => {
                let _ = write!(o, "<w:highlight w:val=\"{n}\"/>");
            }
            None if r == "transparent" => o.push_str("<w:highlight w:val=\"none\"/>"),
            None => {}
        }
    }
    if let Some(u) = c.underline {
        let v = super::looks::underline_word(u);
        let _ = match &c.underline_color {
            Some(k) => write!(o, "<w:u w:val=\"{v}\" w:color=\"{}\"/>", xml_escape(k)),
            None => write!(o, "<w:u w:val=\"{v}\"/>"),
        };
    }
    if let Some(u) = c.overline {
        let color = c.overline_color.as_deref().filter(|k| *k != "auto").map(|k| format!(" w:color=\"{}\"", xml_escape(k))).unwrap_or_default();
        let _ = write!(o, "<ro:overline xmlns:ro=\"{}\" w:val=\"{}\"{color}/>", ooxml::chart::ODF_URI, super::looks::underline_word(u));
    }
    if let Some(b) = &c.border {
        o.push_str(&border("bdr", b.as_ref()));
    }
    if let Some(r) = c.highlight.as_deref().filter(|r| !HIGHLIGHTS.iter().any(|x| x.0 == *r)).map(|r| if r == "transparent" { "auto" } else { r }) {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{r}\"/>");
    }
    if let Some(v) = c.vertical {
        let v = match v {
            Vert::Super => "superscript",
            Vert::Sub => "subscript",
            Vert::Normal => "baseline",
        };
        let _ = write!(o, "<w:vertAlign w:val=\"{v}\"/>");
    }
    if let Some(e) = c.emphasis {
        let _ = write!(o, "<w:em w:val=\"{e}\"/>");
    }
    let lang = c.lang.as_ref().filter(|l| *l != NOT_CHECKED);
    if lang.is_some() || c.lang_complex.is_some() {
        o.push_str("<w:lang");
        if let Some(l) = lang {
            let _ = write!(o, " w:val=\"{}\"", xml_escape(l));
        }
        if let Some(l) = &c.lang_complex {
            let _ = write!(o, " w:bidi=\"{}\"", xml_escape(l));
        }
        o.push_str("/>");
    }
    if let Some((d, fit)) = c.turn {
        let word = if d == 0 { "0" } else { "1" };
        let _ = write!(o, "<w:eastAsianLayout w:vert=\"{word}\"{}{}/>", if d > 0 && !fit { " w:vertCompress=\"1\"" } else { "" }, if d == 270 { " ro:turn=\"270\"" } else { "" });
    }
    super::letter_features::write(&mut o, c);
    c.word.put(&word_kept::LETTERS, &mut o);
    o
}

/// How high something is in its line, for its run.
fn position(in_line: bool, rise: f32) -> String {
    let v = (rise * 2.).round();
    if in_line && v != 0. { format!("<w:position w:val=\"{v}\"/>") } else { String::new() }
}
