//! Neutral model to ODT.
use crate::theme_color::{as_elements, said};
use ooxml::light_sort::LightSort as _;
use super::docx_write::KNOWN;
use super::dom::xml_escape;
use super::indents::{Indents, To};
use super::model::*;
use super::word_kept;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;

const INDEX_LINK: &str = " text:style-name=\"Index_20_Link\" text:visited-style-name=\"Index_20_Link\"";

mod shapes;

/// The line between columns.
const SEPARATOR: &str = "<style:column-sep style:width=\"0.5pt\" style:color=\"#000000\" style:height=\"100%\"/>";
/// Around a number that Word writes between dashes.
pub(super) const DASHES: (&str, &str) = ("- ", " -");
const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const NAMESPACES: &str = "xmlns:script=\"urn:oasis:names:tc:opendocument:xmlns:script:1.0\" xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" xmlns:form=\"urn:oasis:names:tc:opendocument:xmlns:form:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:ooow=\"http://openoffice.org/2004/writer\" xmlns:drawooo=\"http://openoffice.org/2010/draw\" xmlns:ro=\"urn:rustyoffice:odf\" xmlns:field=\"urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0\" office:version=\"1.3\"";

fn change_info(author: &str, date: &str) -> String {
    let (date, note) = super::model::date_and_note(date);
    let note: String = note.lines().map(|l| format!("<text:p>{}</text:p>", xml_escape(l))).collect();
    let date = if date.is_empty() { "1970-01-01T00:00:00" } else { date };
    format!("<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date>{note}</office:change-info>", xml_escape(author), xml_escape(date))
}

/// Automatic styles without repeats: the same formatting gets the same name.
#[derive(Default)]
struct Pool {
    xml: String,
    keys: HashMap<String, String>,
    n: usize,
}
impl Pool {
    fn set(&mut self, family: &str, prefix: &str, parent: Option<&str>, rest: &str, body: &str) -> String {
        let key = format!("{family}|{parent:?}|{rest}|{body}");
        if let Some(n) = self.keys.get(&key) {
            return n.clone();
        }
        self.n += 1;
        let n = format!("{prefix}{}", self.n);
        let p = parent.map(|p| format!(" style:parent-style-name=\"{}\"", xml_escape(p))).unwrap_or_default();
        let mut body = as_elements(body.into());
        crate::allowance::style(&mut body);
        let _ = write!(self.xml, "<style:style style:name=\"{n}\" style:family=\"{family}\"{p}{rest}>{body}</style:style>");
        self.keys.insert(key, n.clone());
        n
    }
    /// One of data already written, but for its name.
    fn data_style(&mut self, tag: &str, rest: &str) -> String {
        let key = format!("{tag}|{rest}");
        if let Some(n) = self.keys.get(&key) {
            return n.clone();
        }
        self.n += 1;
        let n = format!("N{}", self.n);
        let _ = write!(self.xml, "<{tag} style:name=\"{n}\"{rest}");
        self.keys.insert(key, n.clone());
        n
    }
    /// The data style of one of Excel's codes.
    fn number(&mut self, code: &str) -> Option<String> {
        let key = format!("number|{code}");
        if let Some(n) = self.keys.get(&key) {
            return Some(n.clone());
        }
        let n = format!("N{}", self.n + 1);
        let xml = if code == super::user_fields::BOOLEAN { format!("<number:boolean-style style:name=\"{n}\"><number:boolean/></number:boolean-style>") } else { crate::sheets::numbers::style(&n, code)? };
        self.xml.push_str(&xml);
        self.n += 1;
        self.keys.insert(key, n.clone());
        Some(n)
    }
    /// The ODF date or time style of Word's picture (`MMMM d, yyyy`).
    fn data(&mut self, picture: &str, time: bool) -> String {
        let key = format!("data|{time}|{picture}");
        if let Some(n) = self.keys.get(&key) {
            return n.clone();
        }
        let mut body = String::new();
        let text = |b: &mut String, t: &str| {
            let _ = write!(b, "<number:text>{}</number:text>", xml_escape(t));
        };
        let c: Vec<char> = picture.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let mut j = i + 1;
            while j < c.len() && c[j] == c[i] {
                j += 1;
            }
            let (n, long) = (j - i, j - i >= 2);
            let style = if long { " number:style=\"long\"" } else { "" };
            match c[i] {
                'd' if n >= 3 => {
                    let _ = write!(body, "<number:day-of-week{}/>", if n >= 4 { " number:style=\"long\"" } else { "" });
                }
                'd' => { let _ = write!(body, "<number:day{style}/>"); }
                'M' if n >= 3 => {
                    let _ = write!(body, "<number:month number:textual=\"true\"{}/>", if n >= 4 { " number:style=\"long\"" } else { "" });
                }
                'M' => { let _ = write!(body, "<number:month{style}/>"); }
                'y' => {
                    let _ = write!(body, "<number:year{}/>", if n >= 3 { " number:style=\"long\"" } else { "" });
                }
                'H' | 'h' => { let _ = write!(body, "<number:hours{style}/>"); }
                'm' => { let _ = write!(body, "<number:minutes{style}/>"); }
                's' => { let _ = write!(body, "<number:seconds{style}/>"); }
                'A' | 'a' if c[i..].iter().take(5).collect::<String>().eq_ignore_ascii_case("am/pm") => {
                    body.push_str("<number:am-pm/>");
                    j = i + 5;
                }
                '\'' => {
                    let end = c[i + 1..].iter().position(|&x| x == '\'').map_or(c.len(), |k| i + 1 + k);
                    text(&mut body, &c[i + 1..end].iter().collect::<String>());
                    j = (end + 1).min(c.len());
                }
                _ => {
                    // Everything up to the next part of the date is one piece of text.
                    while j < c.len() && !"dMyHhmsAa'".contains(c[j]) {
                        j += 1;
                    }
                    text(&mut body, &c[i..j].iter().collect::<String>());
                }
            }
            i = j;
        }
        self.n += 1;
        let n = format!("N{}", self.n);
        let e = if time { "number:time-style" } else { "number:date-style" };
        let _ = write!(self.xml, "<{e} style:name=\"{n}\">{body}</{e}>");
        self.keys.insert(key, n.clone());
        n
    }
}

struct OdtWriter<'a> {
    d: &'a Doc,
    /// The styles that give a list, and the outline level of those that give one.
    in_lists: HashSet<String>,
    outlines: HashMap<String, u8>,
    /// What each paragraph style numbers, apart from the outline.
    style_lists: HashMap<String, ListRef>,
    /// How many cells it is in, one inside another.
    in_cell: usize,
    /// The text being written has a single column.
    one_column: bool,
    names: HashMap<String, String>,
    fonts: BTreeSet<String>,
    /// Sequences used (captions), declared at the start of the text.
    sequences: super::references::Declared,
    used_fields: super::user_fields::Used,
    autos_c: Pool,
    autos_s: Pool,
    in_styles: bool,
    lists: Vec<String>,
    outline: Option<usize>,
    inst_ids: HashMap<u32, String>,
    /// Those whose list is still to be written.
    named_lists: std::collections::HashSet<u32>,
    next_list: u32,
    n_footnotes: u32,
    n_endnotes: u32,
    /// How many of them have a mark of their own, which do not count.
    marked_notes: [u32; 2],
    changes: String,
    next_change: u32,
    media: HashMap<usize, String>,
    next_frame: u32,
    linked: Option<super::linked::Names>,
    /// Notes with cross-references to their number.
    pointed_notes: HashMap<String, bool>,
    /// MathML of each formula object, in order.
    formulas: Vec<Vec<u8>>,
    charts: Vec<(String, String)>,
    objects: crate::objects::Folders,
    /// The one of the next picture.
    object: Option<crate::objects::Object>,
    drawings: shapes::Drawings,
    /// The controls of its forms.
    forms: super::controls::Forms,
    /// Some shape has its text from the document: LibreOffice wants the style `Frame`.
    frame_style: bool,
    /// Some style has a gradient behind its paragraphs.
    shaded: bool,
    /// The styles by their kind and by their name as an ODT writes it.
    encoded: std::cell::OnceCell<HashMap<(String, String), String>>,
    /// Whether some style says how the last line of its paragraphs is.
    last_lines: std::cell::OnceCell<bool>,
    /// The variables of the text, and their type.
    variables: std::collections::BTreeMap<String, String>,
    /// The names of its tables.
    tables: std::collections::HashSet<String>,
    /// The same with `Graphics`, that of the pictures.
    picture_style: bool,
    next_table: u32,
    next_section: u32,
    section_names: HashSet<String>,
    /// The looks of the phonetic guides.
    ruby_styles: Vec<String>,
    /// Something is marked for the table of contents.
    marked: bool,
    section_counts: HashMap<String, u32>,
    /// Whether each of the sections open is hidden, and the page that waits for what can be seen.
    hidden: Vec<bool>,
    page_after: Option<(String, Option<u32>)>,
    /// Page that the next paragraph or table must start, and its first number.
    master_page: Option<(String, Option<u32>)>,
    /// Page or column break left at the end of a paragraph.
    brk: Option<Break>,
    master_pages: Vec<(Page, String)>,
    open_comments: HashMap<usize, String>,
    /// The styles of the numbers of the lists.
    label_styles: String,
    labels: u32,
    insertion: Option<u32>,
    /// Writing what was deleted with tracking.
    deleting: bool,
    /// The insertion of the end of a paragraph, which closes in the next one.
    end_inserted: Option<u32>,
    /// How the paragraph being written looks and its list, if it has breaks deleted.
    here: Option<Look>,
    /// If the paragraph being written has another one after it.
    followed: bool,
    /// Tables with text around them that wait for the paragraph they hang from.
    floating: String,
    /// What goes right inside the next paragraph, at its start and at its end.
    around: (String, String),
    /// The end of the change of format of the paragraph being written: before the first of the other
    /// changes in it, since LibreOffice loses those inside another one, and what was deleted is back.
    format_end: String,
    /// Width and height of the text area of the page whose headers are being written.
    area: (f32, f32),
    indents: Indents,
    /// The style of the paragraphs that name none.
    standard: Option<String>,
    /// Whether some number has a format of its own, by the mark of its paragraph.
    marks: bool,
    /// What the styles give the text, all together.
    said: HashMap<String, std::rc::Rc<PropC>>,
    by_id: HashMap<&'a str, &'a Style>,
    cites: super::references::Around,
}

/// How the styles of the numbers of the lists are called, which are not of the document.
pub const LABEL: &str = "Number_5f_label_5f_";

/// The rules by which LibreOffice lays the text out: those the document had or, if it is from
/// Word, Word's. All are
/// said: with only some, the others are taken as in its oldest files.
fn settings(d: &Doc, marks: bool) -> String {
    let own = [("TabsRelativeToIndent", false), ("AddParaTableSpacing", d.add_spacing), ("JustifyLinesWithShrinking", !d.no_shrink), ("DoNotJustifyLinesWithManualBreak", d.no_expand_break), (super::model::GRID_IN_TABLES, d.grid_in_tables)];
    let mut o = String::new();
    let mut put = |k: &str, v: bool| {
        let v = v && k != super::model::TO_THE_TEXT;
        let _ = write!(o, "<config:config-item config:name=\"{k}\" config:type=\"boolean\">{v}</config:config-item>");
    };
    own.into_iter().for_each(|(k, v)| put(k, v));
    if super::fonts::carried(&d.fonts) {
        put("EmbedFonts", true);
    }
    if !d.rules.is_empty() {
        d.rules.iter().filter(|r| r.0 != super::model::NO_PRINTER).for_each(|(k, v)| put(k, *v || marks && *k == super::marks::RULE));
        if marks && !d.rules.iter().any(|r| r.0 == super::marks::RULE) {
            put(super::marks::RULE, true);
        }
    } else {
        super::model::RULES.iter().for_each(|r| put(r.0, if r.0 == "ContinuousEndnotes" && d.endnotes_apart { false } else if d.add_spacing { r.2 || marks && r.0 == super::marks::RULE } else { r.1 }));
    }
    let printer = d.rules.contains(&(super::model::NO_PRINTER, false));
    let _ = write!(o, "<config:config-item config:name=\"{}\" config:type=\"string\">{}</config:config-item>", super::model::NO_PRINTER, if printer { "disabled" } else { "high-resolution" });
    o
}

/// Whether a note of the text goes at the end.
fn has_endnotes(d: &Doc) -> bool {
    let mut any = false;
    for s in &d.sections {
        super::references::each_paragraph(&s.blocks, &mut |p| any |= p.ins.iter().any(|x| matches!(x, Ins::Note { final_: true, .. })));
    }
    any
}
pub fn write(d: &Doc) -> Result<Vec<u8>, String> {
    let mut e = OdtWriter {
        d,
        in_lists: d.styles_in_lists(),
        outlines: d.outlines(),
        style_lists: HashMap::new(),
        names: HashMap::new(),
        fonts: BTreeSet::new(),
        sequences: Default::default(),
        used_fields: Default::default(),
        autos_c: Pool::default(),
        autos_s: Pool::default(),
        in_styles: false,
        lists: vec![],
        outline: None,
        inst_ids: HashMap::new(),
        named_lists: Default::default(),
        next_list: 1,
        n_footnotes: 0,
        n_endnotes: 0,
        marked_notes: [0; 2],
        changes: String::new(),
        next_change: 1,
        media: HashMap::new(),
        next_frame: 1,
        linked: None,
        pointed_notes: super::references::pointed_notes(d),
        formulas: vec![],
        charts: vec![],
        objects: Default::default(),
        object: None,
        drawings: Default::default(),
        forms: Default::default(),
        frame_style: false,
        shaded: d.styles.iter().any(|s| s.pp.gradient.is_some()),
        encoded: Default::default(),
        last_lines: Default::default(),
        variables: Default::default(),
        tables: Default::default(),
        picture_style: false,
        next_table: 1,
        next_section: 1,
        section_names: HashSet::new(),
        ruby_styles: vec![],
        marked: super::index_source::marked(&d.sections),
        section_counts: HashMap::new(),
        hidden: vec![],
        page_after: None,
        master_page: None,
        brk: None,
        in_cell: 0,
        one_column: false,
        master_pages: vec![],
        open_comments: HashMap::new(),
        label_styles: String::new(),
        labels: 0,
        insertion: None,
        deleting: false,
        end_inserted: None,
        here: None,
        followed: false,
        floating: String::new(),
        around: Default::default(),
        format_end: String::new(),
        area: (481.9, 728.5),
        indents: Indents::new(d, To::Odf),
        standard: None,
        marks: false,
        said: HashMap::new(),
        by_id: d.by_id(),
        cites: super::references::Around::of(d),
    };
    e.assign_names();
    e.standard = d.styles.iter().find(|s| e.name(&s.id) == "Standard").map(|s| s.id.clone());
    e.find_outline();
    e.find_style_lists();
    // Pages first: their headers use the automatic styles of styles.xml.
    let mut pages = String::new();
    let mut master_pages = String::new();
    // Columns of only a part of the page go in a section, and not in the page. With endnotes, all of
    // them do, as LibreOffice writes them: it closes when the notes come after a page in columns.
    let sections_only = !d.endnotes_apart && d.sections.iter().any(|s| s.page.columns > 1) && has_endnotes(d);
    // Those notes need something under the last columns, and these even: it closed or lost lines.
    let ends = sections_only && d.sections.last().is_some_and(|s| s.page.columns > 1);
    // Neither do those of a section that took whole pages: the layout of the page never had them.
    let of_section: Vec<bool> = d.sections.iter().map(|s| s.page.columns > 1 && s.page.layout.as_ref().is_some_and(|l| l.columns() != s.page.columns && l.holds(d, &s.page))).collect();
    let part_of_page = |i: usize| d.sections[i].page.columns > 1 && (sections_only || of_section[i] || d.sections[i].continuous || d.sections.get(i + 1).is_some_and(|n| n.continuous));
    // How far the columns of a page without them will be. One for all: it does not make pages of two kinds. The first block of a section says another.
    let mut to_come = d.sections.iter().filter(|s| s.page.columns <= 1).map(|s| s.page.column_gap);
    let to_come = to_come.next().filter(|g| to_come.all(|x| x == *g)).unwrap_or(Page::default().column_gap);
    let page_of = |i: usize| {
        let mut p = d.sections[i].page.clone();
        if part_of_page(i) {
            (p.columns, p.col_separator, p.col_widths) = (1, false, vec![]);
        }
        if p.columns <= 1 {
            p.column_gap = to_come;
        }
        if of_section[i] {
            super::page_layout::seen_now(d, &mut p);
        }
        p
    };
    // The page of each section. LibreOffice only sees a first page where the style changes: for two in
    // a row with a different one (each letter of a mail merge) there is a second style like the first.
    let mut names: Vec<String> = vec![];
    // The page style with the headers of those that go on in the same page with others.
    let mut heads: Vec<Option<String>> = vec![];
    let mut twin: HashMap<String, String> = HashMap::new();
    for i in 0..d.sections.len() {
        let p = page_of(i);
        let mut m = e.master_page_of(&p, &mut pages, &mut master_pages);
        let own_first = p.header.first_line.is_some() || p.footer.first_line.is_some();
        if i > 0 && !d.sections[i].continuous && own_first && p.side.is_none() && p.first.is_none() && names.last() == Some(&m) {
            m = match twin.get(&m) {
                Some(t) => t.clone(),
                None => {
                    let t = e.new_master_page(super::page_layout::key(d, &p), &p, None, &mut pages, &mut master_pages);
                    twin.insert(m, t.clone());
                    t
                }
            };
        }
        heads.push(d.heads_change(i).then(|| m.clone()));
        if i > 0 && d.sections[i].continuous {
            m = names.last().cloned().unwrap_or(m);
        }
        names.push(m);
    }
    let mut body = String::with_capacity(1 << 16);
    let mut open: Vec<ooxml::named_section::NamedSection> = vec![];
    for (i, s) in d.sections.iter().enumerate() {
        if i == 0 || !s.continuous {
            e.master_page = Some((names[i].clone(), s.page.page_num_start));
        }
        let columns = part_of_page(i);
        e.one_column = s.page.columns <= 1;
        // With columns it is a section of its own: a named one that crosses it is cut in two.
        let whole = super::named_sections::whole(&s.blocks).filter(|_| columns);
        let after = super::named_sections::left_open(&open, &s.blocks);
        let crossed = columns && whole.is_none() && after != open;
        let mut b = String::new();
        if crossed {
            open.iter().for_each(|_| e.close_section(&mut body));
            open.iter().for_each(|s| e.open_section(s, &mut b));
        }
        match whole {
            Some((s, inside)) => {
                e.hidden.push(s.hidden);
                e.blocks(inside, &mut b);
                e.hidden.pop();
            }
            None => {
                // A break at the end leaves an empty page: nothing comes that could carry it.
                let (alone, one_more) = d.breaks_at_end(i);
                let (others, alone) = s.blocks.split_at(s.blocks.len() - alone);
                e.blocks(others, &mut b);
                for x in alone {
                    let Block::P(p) = x else { continue };
                    e.brk = p.chunks().last().and_then(|c| c.2);
                    e.paragraph(&Paragraph { ins: vec![], ..p.clone() }, &mut b);
                }
                if let (true, Some(Block::P(p))) = (one_more, others.last()) {
                    e.paragraph(&Paragraph { style: p.style.clone(), pp: p.pp.clone(), ..Default::default() }, &mut b);
                }
            }
        }
        if crossed {
            after.iter().for_each(|_| e.close_section(&mut b));
        }
        open = after;
        // The title of an index was all that there was in it: the page is of what goes on.
        if s.blocks.is_empty() && d.sections.get(i + 1).is_some_and(|n| n.continuous) {
            body.push_str(&b);
            if heads[i + 1].is_none() {
                heads[i + 1] = heads[i].take();
            }
            continue;
        }
        if e.master_page.is_some() {
            // Empty section: a paragraph to carry the page.
            let mut p = String::new();
            e.paragraph(&Paragraph::default(), &mut p);
            b = p + &b;
        }
        // One that goes on in the same page and has no columns is nothing in ODF, but its first paragraph
        // does not join the borders nor the space of the one before.
        if i > 0 && s.continuous && !columns && !part_of_page(i - 1) {
            if let Some(k) = b.find([' ', '>', '/']).filter(|_| b.starts_with("<text:") || b.starts_with("<table:")) {
                b.insert_str(k, if d.sections[i - 1].line { " ro:section=\"continuous\" ro:line=\"true\"" } else { " ro:section=\"continuous\"" });
            }
        }
        // Of several with one column, each says how far others would be if that of all is another.
        let gap = (s.page.columns <= 1 && (s.page.column_gap - to_come).abs() > 0.05).then(|| format!(" ro:column-gap=\"{}\"", pt(s.page.column_gap)));
        let heads = heads[i].as_ref().map(|m| format!(" ro:heads=\"{}\"", xml_escape(m)));
        if gap.is_some() || heads.is_some() {
            let first = ["<text:p", "<text:h", "<table:table"].iter().filter_map(|t| b.match_indices(t).map(|m| m.0 + t.len()).find(|k| b[*k..].starts_with([' ', '>', '/']))).min();
            if let Some(k) = first {
                b.insert_str(k, &[gap, heads].into_iter().flatten().collect::<String>());
            }
        }
        if columns {
            // As in Word: only when something goes on below, on the same page.
            let balanced = d.sections.get(i + 1).map_or(ends, |n| n.continuous);
            // An index has columns of its own.
            let index = matches!(s.blocks[..], [Block::Index(_)]) && b.starts_with("<text:") && !b.starts_with("<text:p ");
            let mut name = match whole {
                _ if index => String::new(),
                Some((s, _)) => super::named_sections::odt_attributes(s, &mut e.section_names, &mut e.section_counts),
                None => {
                    let n = e.next_section;
                    e.next_section += 1;
                    format!(" text:name=\"{}{n}\"", super::named_sections::ONLY_COLUMNS)
                }
            };
            let (mut look, inside) = whole.map(|(s, _)| super::named_sections::odt_look(s, &mut name)).unwrap_or_default();
            if !look.contains(super::named_sections::UNBALANCED) {
                let _ = write!(look, " {}=\"{}\"", super::named_sections::UNBALANCED, !balanced);
            }
            let st = e.autos_c.set("section", "Sect", None, "", &format!("<style:section-properties{look}><style:columns fo:column-count=\"{}\"{}>{}{}</style:columns>{inside}</style:section-properties>", s.page.columns, column_gap(&s.page), if s.page.col_separator { SEPARATOR } else { "" }, super::typography::odt_columns_xml(&s.page)));
            if index {
                body.push_str(&b.replacen(" text:name=", &format!(" text:style-name=\"{st}\" text:name="), 1));
            } else {
                let _ = write!(body, "<text:section text:style-name=\"{st}\"{name}>{b}</text:section>");
            }
            if crossed {
                open.iter().for_each(|s| e.open_section(s, &mut body));
            }
        } else {
            body.push_str(&b);
        }
    }
    open.iter().for_each(|_| e.close_section(&mut body));
    let mut common_styles = e.common();
    if ends {
        let name = encode(super::named_sections::COLUMNS_END);
        let _ = write!(body, "<text:p text:style-name=\"{name}\"/>");
        let _ = write!(common_styles, "<style:style style:name=\"{name}\" style:display-name=\"{}\" style:family=\"paragraph\"><style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:line-height=\"100%\"/><style:text-properties fo:font-size=\"2pt\"/></style:style>", super::named_sections::COLUMNS_END);
    }
    if body.contains(INDEX_LINK) && !common_styles.contains("style:name=\"Index_20_Link\"") {
        common_styles.push_str("<style:style style:name=\"Index_20_Link\" style:display-name=\"Index Link\" style:family=\"text\"/>");
    }
    for (k, look) in e.ruby_styles.iter().enumerate() {
        let _ = write!(common_styles, "<style:style style:name=\"{}\" style:family=\"text\"{look}</style:style>", e.ruby_name(k));
    }
    common_styles.push_str(&e.cites.configuration(d));
    let changes = if e.changes.is_empty() && !d.recording { String::new() } else { format!("<text:tracked-changes{}>{}</text:tracked-changes>", if d.recording { "" } else { " text:track-changes=\"false\"" }, e.changes) };
    let changes = if e.sequences.is_empty() {
        changes
    } else {
        let d: String = e
            .sequences
            .iter()
            .map(|(n, chapter)| {
                let (level, sign) = chapter.map_or((0, String::new()), |(l, c)| (l, format!(" text:separation-character=\"{}\"", xml_escape(&c.to_string()))));
                format!("<text:sequence-decl text:display-outline-level=\"{level}\"{sign} text:name=\"{}\"/>", xml_escape(n))
            })
            .collect();
        format!("<text:sequence-decls>{d}</text:sequence-decls>{changes}")
    };
    let changes = changes + &e.used_fields.declarations(d);
    let variables: String = e.variables.iter().map(|(n, kind)| format!("<text:variable-decl office:value-type=\"{}\" text:name=\"{}\"/>", xml_escape(kind), xml_escape(n))).collect();
    let changes = if variables.is_empty() { changes } else { format!("<text:variable-decls>{variables}</text:variable-decls>{changes}") };
    let forms = std::mem::take(&mut e.forms).odf(&[&body, &changes]);
    let (mut font_lines, mut font_parts) = (String::new(), vec![]);
    let fonts = super::fonts::to_odt(&e.fonts, &d.fonts, Some((&mut font_lines, &mut font_parts)));
    let content = format!(
        "{X}<office:document-content {NAMESPACES}><office:font-face-decls>{fonts}</office:font-face-decls><office:automatic-styles>{}</office:automatic-styles><office:body><office:text>{forms}{changes}{body}</office:text></office:body></office:document-content>",
        e.autos_c.xml
    );
    // Each file is told once.
    let fonts = super::fonts::to_odt(&e.fonts, &d.fonts, None);
    let (common_styles, pages) = (as_elements(common_styles), as_elements(pages));
    let new_shapes = d.new_shapes.map(|n| n.default_style()).unwrap_or_default();
    let theme = d.theme.as_ref().map(crate::theme_color::theme).unwrap_or_default();
    let styles = format!(
        "{X}<office:document-styles {NAMESPACES}><office:font-face-decls>{fonts}</office:font-face-decls><office:styles>{common_styles}{new_shapes}{theme}</office:styles><office:automatic-styles>{pages}{}</office:automatic-styles><office:master-styles>{master_pages}</office:master-styles></office:document-styles>",
        e.autos_s.xml
    );
    let mut meta = format!("{X}<office:document-meta {NAMESPACES}><office:meta><meta:generator>RustyOffice</meta:generator>");
    meta.push_str(&super::properties::meta(d));
    meta.push_str("</office:meta></office:document-meta>");
    let protect = super::protection::to_odt(d);
    // LibreOffice passes over it; opened here again, the citations are still left as they are.
    use ooxml::bibliography::Style;
    let own = || (!matches!(d.citation_style, Style::Apa | Style::Ieee)).then(|| (d.citation_style.word().0.to_string(), d.citation_style.word().2.to_string()));
    let cited = d.foreign_citations.clone().or_else(own).filter(|_| !d.sources.is_empty()).map_or(String::new(), |f| {
        format!("<config:config-item config:name=\"{}\" config:type=\"string\">{}</config:config-item>", super::odt_read::FOREIGN_CITATIONS, xml_escape(&format!("{}|{}", f.0.replace('|', " "), f.1)))
    });
    let settings = format!(
        "{X}<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.3\"><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\">{}</config:config-item-set></office:settings></office:document-settings>",
        settings(d, e.marks) + &protect + &cited + &word_kept::settings_to_odf(&d.word) + &d.separators.odt()
    );
    let mut manifest = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>");
    let mut parts: Vec<(String, Vec<u8>)> = vec![("mimetype".into(), b"application/vnd.oasis.opendocument.text".to_vec())];
    for n in ["content.xml", "styles.xml", "meta.xml", "settings.xml"] {
        let _ = write!(manifest, "<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"text/xml\"/>");
    }
    let mut media: Vec<(&usize, &String)> = e.media.iter().collect();
    media.light_sort();
    for (i, path) in media {
        let kind = match path.rsplit_once('.').map(|x| x.1) {
            Some("jpeg" | "jpg") => "image/jpeg",
            Some("svg") => "image/svg+xml",
            Some("gif") => "image/gif",
            Some("bmp") => "image/bmp",
            Some("tiff" | "tif") => "image/tiff",
            Some("wmf") => "image/x-wmf",
            Some("emf") => "image/x-emf",
            Some("webp") => "image/webp",
            Some(crate::objects::METAFILE_EXT) => crate::objects::METAFILE_KIND,
            _ => "image/png",
        };
        let (picture, object) = ooxml::stand_in::split(&d.media[*i].1);
        if object.is_some() && picture == ooxml::stand_in::NO_PICTURE {
            continue;
        }
        let _ = write!(manifest, "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{kind}\"/>", xml_escape(path));
        parts.push((path.clone(), picture.to_vec()));
    }
    manifest += &font_lines;
    parts.extend(font_parts);
    super::formulas::parts(std::mem::take(&mut e.formulas), &mut manifest, &mut parts);
    for w in std::mem::take(&mut e.objects).into_all() {
        manifest.push_str(&w.manifest);
        parts.extend(w.parts);
    }
    super::charts::odt_parts(std::mem::take(&mut e.charts), &mut manifest, &mut parts);
    manifest.push_str("</manifest:manifest>");
    parts.push(("content.xml".into(), content.into_bytes()));
    parts.push(("styles.xml".into(), styles.into_bytes()));
    parts.push(("meta.xml".into(), meta.into_bytes()));
    parts.push(("settings.xml".into(), settings.into_bytes()));
    parts.push(("META-INF/manifest.xml".into(), manifest.into_bytes()));
    let b = super::zip(parts, true)?;
    #[cfg(test)]
    testdir::package::check("the text document", &b);
    Ok(b)
}

/// `Heading 1` → `Heading_20_1`.
fn encode(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || (c == '-' && !o.is_empty()) {
            o.push(c);
        } else {
            let _ = write!(o, "_{:x}_", c as u32);
        }
    }
    if o.is_empty() { ooxml::word("Estilo").into() } else { o }
}

/// The style that LibreOffice gives to the links of its indexes.
fn is_index_link(s: &Style) -> bool {
    s.kind == StyleKind::Character && s.name == "Index Link"
}

impl OdtWriter<'_> {
    fn assign_names(&mut self) {
        let mut used = std::collections::HashSet::new();
        let known = |s: &Style| KNOWN.iter().find(|c| c.1 == s.id || c.0 == s.id);
        let by_id: std::collections::BTreeSet<&str> = self.d.styles.iter().filter_map(|s| Some(known(s)?.0)).collect();
        for s in &self.d.styles {
            // The links of the indexes are written with this one: it is the same style, not one more.
            if is_index_link(s) {
                self.names.insert(s.id.clone(), "Index_20_Link".into());
                continue;
            }
            // Word gives the styles it comes with an identifier in its own language (`Ttulo1`): the name says which one it is.
            let by_name = || KNOWN.iter().find(|c| c.2.eq_ignore_ascii_case(&s.name) && !by_id.contains(&c.0));
            let n = match known(s).or_else(by_name) {
                Some(c) => c.0.to_string(),
                None if s.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && !s.id.is_empty() => s.id.clone(),
                None => encode(&s.name),
            };
            let mut n2 = n.clone();
            let mut k = 2;
            while !used.insert(n2.clone()) {
                n2 = format!("{n}{k}");
                k += 1;
            }
            self.names.insert(s.id.clone(), n2);
        }
        let mut taken = HashSet::new();
        for (i, l) in self.d.lists.iter().enumerate() {
            let n = l.name.clone().filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or_else(|| format!("Lista{}", i + 1));
            // Another one may have it already: two with the same name would be a single list.
            let mut own = n;
            let mut k = i + 1;
            while !taken.insert(own.clone()) {
                own = format!("Lista{k}");
                k += 1;
            }
            self.lists.push(own);
        }
    }
    fn name(&self, id: &str) -> String {
        self.names.get(id).cloned().unwrap_or_else(|| KNOWN.iter().find(|c| c.1 == id).map_or_else(|| encode(id), |c| c.0.to_string()))
    }
    /// If the headings share a list by levels, that is the outline numbering.
    fn find_outline(&mut self) {
        let mut candidates = None;
        for s in &self.d.styles {
            if let (Some(n), Some((l, k))) = (s.pp.outline.filter(|n| *n > 0), s.list.filter(|l| l.0 != NO_LIST)) {
                if k + 1 == n && candidates.is_none_or(|c| c == l) {
                    candidates = Some(l);
                } else {
                    return;
                }
            }
        }
        // Not if other paragraphs are in it, or it is named in the text: the numbering of the
        // outline is only of the headings, and it goes on apart from the one of a list.
        let apart = |l: usize| {
            let mut used = self.d.styles.iter().any(|s| s.pp.outline.is_none_or(|n| n == 0) && s.list.is_some_and(|x| x.0 == l));
            for s in &self.d.sections {
                super::references::each_paragraph(&s.blocks, &mut |p| used |= p.list.as_ref().is_some_and(|x| x.list == l));
            }
            !used
        };
        self.outline = candidates.filter(|l| apart(*l));
    }
    /// The lists that the paragraph styles give, their own or that of an ancestor, except the outline.
    /// ODF wants those paragraphs inside a list too: without it LibreOffice does not number them.
    fn find_style_lists(&mut self) {
        let by_id: HashMap<&str, &Style> = self.d.styles.iter().rev().filter(|s| s.kind == StyleKind::Paragraph).map(|s| (s.id.as_str(), s)).collect();
        for s in by_id.values() {
            let (mut at, mut depth) = (Some(*s), 0);
            while let Some(x) = at.filter(|x| x.list.is_none() && depth < 40) {
                at = x.parent.as_deref().and_then(|p| by_id.get(p)).copied();
                depth += 1;
            }
            if let Some((list, level)) = at.and_then(|x| x.list).filter(|l| l.0 < self.d.lists.len() && Some(l.0) != self.outline) {
                self.style_lists.insert(s.id.clone(), ListRef { list, instance: u32::MAX - list as u32, level, restart: None, unnumbered: false });
            }
        }
        if self.style_lists.is_empty() {
            return;
        }
        // They go on with the count of the paragraphs that are in the list by themselves.
        let mut own: HashMap<usize, u32> = HashMap::new();
        for s in &self.d.sections {
            super::references::each_paragraph(&s.blocks, &mut |p| {
                if let Some(l) = &p.list {
                    own.entry(l.list).or_insert(l.instance);
                }
            });
        }
        for l in self.style_lists.values_mut() {
            l.instance = own.get(&l.list).copied().unwrap_or(l.instance);
        }
    }
    fn pool(&mut self) -> &mut Pool {
        if self.in_styles { &mut self.autos_s } else { &mut self.autos_c }
    }

    // ---------- Properties ----------

    fn text_props(&mut self, c: &PropC) -> String {
        self.fonts.extend([&c.font, &c.font_east_asia, &c.font_complex].into_iter().flatten().cloned());
        let mut o = letter_attrs(c);
        c.kept.put(super::kept::LETTERS, &mut o);
        if let Some(k) = c.color_theme.filter(|_| c.color.is_some()) {
            o.push_str(&said("char", (k as u32) << 24));
        }
        o.push_str(&c.word.attr());
        o
    }
    /// `x` with the style that comes after `mark` called as it is here: it has the name of the ODT.
    fn with_names(&self, mut x: String, mark: &str, kind: StyleKind) -> String {
        if let Some((from, to)) = x.find(mark).map(|i| i + mark.len()).and_then(|i| Some((i, i + x[i..].find('"')?))) {
            if let Some(n) = self.named_now(&x[from..to], kind) {
                x.replace_range(from..to, &xml_escape(n));
            }
        }
        x
    }
    /// How the style that an ODT called `name` is called here.
    fn named_now(&self, name: &str, kind: StyleKind) -> Option<&String> {
        let ids = self.encoded.get_or_init(|| {
            let mut m = HashMap::new();
            for s in &self.d.styles {
                m.entry((format!("{:?}", s.kind), s.name.clone())).or_insert_with(|| s.id.clone());
            }
            m
        });
        ids.get(&(format!("{kind:?}"), super::odt_read::decode(name))).and_then(|id| self.names.get(id))
    }
    fn para_props(&mut self, p: &PropP, page_num: Option<u32>) -> (String, String) {
        let mut a = paragraph_attrs(p, page_num, self.d.no_shrink);
        // The style under it may say something else of its last line.
        if matches!(p.align, Some(Align::Just | Align::JustThai)) && *self.last_lines.get_or_init(|| self.d.styles.iter().any(|s| matches!(s.pp.align, Some(Align::JustAll | Align::JustCenter)))) {
            a.push_str(" fo:text-align-last=\"start\"");
        }
        p.kept.put(super::kept::PARAGRAPH, &mut a);
        a.push_str(&p.word.attr());
        let c = paragraph_children(p);
        let c = self.with_names(c, CAP_STYLE, StyleKind::Character) + &self.behind(&mut a, Some(p.background.as_deref().filter(|c| *c != "transparent")));
        (a, c)
    }

    /// The element of the picture behind something, that is among its attributes.
    fn behind(&mut self, attrs: &mut String, color: Option<Option<&str>>) -> String {
        let Some((m, look)) = super::behind::take(self.d, attrs, color) else { return String::new() };
        self.media_path(m).map(|p| format!("<style:background-image xlink:href=\"{}\"{look}/>", xml_escape(&p))).unwrap_or_default()
    }
    /// The gradient behind a paragraph, which LibreOffice has beside its other properties.
    fn shade(&mut self, p: &PropP) -> String {
        match (&p.gradient, &p.background) {
            (Some(g), Some(_)) => format!("<loext:graphic-properties{}/>", crate::slides::write_odp::in_text::shade(g, &mut self.drawings.definitions)),
            // That of its style is no longer seen.
            (None, Some(f)) if self.shaded && f == "transparent" => "<loext:graphic-properties draw:fill=\"none\"/>".into(),
            (None, Some(f)) if self.shaded => format!("<loext:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#{f}\"/>"),
            _ => String::new(),
        }
    }

    fn common(&mut self) -> String {
        let d = self.d;
        let mut o = String::new();
        let mut dp = d.default_pp.clone();
        // Without saying it, Word leaves no loose lines and ODF does.
        dp.widow_control.get_or_insert(true);
        // A paragraph that says nothing follows its page in ODF, and never in Word.
        if dp.rtl.is_none() && d.sections.iter().any(|s| s.page.rtl) {
            dp.rtl = Some(false);
        }
        self.indents.base(d, &mut dp);
        let (pa, ph) = self.para_props(&dp, None);
        let tab = d.default_tab.map(|t| format!(" style:tab-stop-distance=\"{}\"", pt(t))).unwrap_or_default();
        let (hp, ht) = super::typography::odt_hyphen_attrs(d);
        // Without saying it LibreOffice has it black, even over what is dark.
        let mut letters = d.default_rp.clone();
        letters.color.get_or_insert_with(|| "auto".into());
        let mut tp = self.text_props(&letters) + super::typography::odt_default_hyphens(d) + &ht;
        d.default_pp.breaks.put(super::kept::BREAKS, &mut tp);
        let _ = write!(o, "<style:default-style style:family=\"paragraph\"><style:paragraph-properties{pa}{tab}{hp}>{ph}</style:paragraph-properties><style:text-properties{tp}/></style:default-style>");
        if !d.styles.iter().any(|s| self.name(&s.id) == "Standard") {
            o.push_str("<style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>");
        }
        // A damaged file may have one twice: the first is the one that is used.
        let mut seen = std::collections::HashSet::new();
        let mut links = 0;
        for s in d.styles.iter().filter(|s| seen.insert(&s.id)) {
            links += is_index_link(s) as u32;
            if is_index_link(s) && links > 1 {
                continue;
            }
            let n = self.name(&s.id);
            // Known names are shown as in LibreOffice.
            let visible = KNOWN.iter().find(|c| c.0 == n).map(|c| super::odt_read::decode(c.0));
            let visible = visible.unwrap_or_else(|| s.name.clone());
            let family = if s.kind == StyleKind::Paragraph { "paragraph" } else { "text" };
            // LibreOffice takes a "Standard" shown with any other name for one more style.
            let label = if visible == n { String::new() } else { format!(" style:display-name=\"{}\"", xml_escape(&visible)) };
            let _ = write!(o, "<style:style style:name=\"{}\"{label} style:family=\"{family}\"", xml_escape(&n));
            if let Some(p) = s.parent.as_deref().filter(|p| self.by_id.get(p).is_some_and(|x| x.kind == s.kind)) {
                let _ = write!(o, " style:parent-style-name=\"{}\"", xml_escape(&self.name(p)));
            }
            if let Some(p) = s.linked.as_deref().filter(|p| self.by_id.contains_key(p)) {
                let _ = write!(o, " loext:linked-style-name=\"{}\"", xml_escape(&self.name(p)));
            }
            for (_, k) in word_kept::STYLE_MARKS.iter().filter(|m| s.word.on(m.0)) {
                let _ = write!(o, " {k}=\"true\"");
            }
            o.push_str(&s.word.attr());
            // Only a paragraph has another one after it.
            let next = s.next.as_deref().filter(|_| s.kind == StyleKind::Paragraph);
            if let Some(p) = next.filter(|p| self.by_id.get(p).is_some_and(|x| x.kind == StyleKind::Paragraph)) {
                let _ = write!(o, " style:next-style-name=\"{}\"", xml_escape(&self.name(p)));
            }
            if s.pp.outline == Some(0) {
                o.push_str(" style:default-outline-level=\"\"");
            } else if let Some(n) = s.pp.outline.filter(|n| (1..=10).contains(n)) {
                let _ = write!(o, " style:default-outline-level=\"{n}\"");
            }
            if s.list.is_some_and(|l| l.0 == NO_LIST) {
                o.push_str(" style:list-style-name=\"\"");
            }
            if let Some((l, k)) = s.list.filter(|(l, _)| Some(*l) != self.outline && *l < self.lists.len()) {
                let _ = write!(o, " style:list-style-name=\"{}\"", xml_escape(&self.lists[l]));
                if k > 0 {
                    let _ = write!(o, " style:list-level=\"{}\"", k + 1);
                }
            }
            o.push('>');
            if s.kind == StyleKind::Paragraph {
                let pp = self.indents.style(d, s);
                let (a, h) = self.para_props(&pp, None);
                o.push_str(&self.shade(&pp));
                if !a.is_empty() || !h.is_empty() {
                    let _ = write!(o, "<style:paragraph-properties{a}>{h}</style:paragraph-properties>");
                }
            }
            let mut t = self.text_props(&s.pc);
            if s.kind == StyleKind::Paragraph {
                t.push_str(&super::typography::odt_hyphens(&s.pp));
            }
            if !t.is_empty() {
                let _ = write!(o, "<style:text-properties{t}/>");
            }
            o.push_str("</style:style>");
        }
        for (i, l) in d.lists.iter().enumerate() {
            if Some(i) == self.outline {
                let levels = self.levels(l, true);
                let _ = write!(o, "<text:outline-style style:name=\"Outline\">{levels}</text:outline-style>");
            } else {
                let levels = self.levels(l, false);
                let (n, shown) = (&self.lists[i], super::odt_read::decode(&self.lists[i]));
                let label = if shown == *n { String::new() } else { format!(" style:display-name=\"{}\"", xml_escape(&shown)) };
                let _ = write!(o, "<text:list-style style:name=\"{}\"{label}>{levels}</text:list-style>", xml_escape(n));
            }
        }
        o.push_str(&std::mem::take(&mut self.label_styles));
        o.push_str(&self.drawings.definitions.xml());
        if self.frame_style {
            o.push_str("<style:style style:name=\"Frame\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"/></style:style>");
        }
        if self.picture_style {
            o.push_str("<style:style style:name=\"Graphics\" style:family=\"graphic\"><style:graphic-properties fo:margin=\"0pt\" fo:border=\"none\" fo:padding=\"0pt\"/></style:style>");
        }
        o.push_str(&super::typography::odt_line_numbering_xml(d));
        let usual = NoteNumbers::usual();
        for (k, (n, class)) in d.note_numbers.iter().zip(["footnote", "endnote"]).enumerate() {
            let more = super::references::odt_note_rules(n, k == 1);
            // The space after the number of a note is part of its text in DOCX, not here.
            let [a, b] = n.signs.each_ref().map(|s| xml_escape(s));
            let signs = format!("{}style:num-suffix=\"{b} \"", if a.is_empty() { String::new() } else { format!("style:num-prefix=\"{a}\" ") });
            let _ = write!(o, "<text:notes-configuration text:note-class=\"{class}\" {signs} {} text:start-value=\"{}\"{more}/>", super::looks::odf_number_attr(if n.format.is_empty() { &usual[k].format } else { &n.format }), n.start.max(1) - 1);
        }
        o
    }

    fn levels(&mut self, l: &List, outline: bool) -> String {
        let mut o = String::new();
        for (k, n) in l.levels.iter().take(10).enumerate() {
            let level = k + 1;
            let word = n.word.attr();
            let props = {
                let continues = match n.continues {
                    Continue::Tab => "listtab",
                    Continue::Space => "space",
                    Continue::Nothing => "nothing",
                };
                let tab = n.tab.map(|t| format!(" text:list-tab-stop-position=\"{}\"", pt(t))).unwrap_or_default();
                let align = match n.align {
                    Align::Center => " fo:text-align=\"center\"",
                    Align::Right => " fo:text-align=\"end\"",
                    _ => "",
                };
                format!("<style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"{align}><style:list-level-label-alignment text:label-followed-by=\"{continues}\"{tab} fo:text-indent=\"{}\" fo:margin-left=\"{}\"/></style:list-level-properties>", pt(-n.indent), pt(n.left))
            };
            let tp = self.text_props(&n.pc);
            let tp = if tp.is_empty() { String::new() } else { format!("<style:text-properties{tp}/>") };
            // LibreOffice only heeds the format of a number, or the colour and size of a bullet, through a style.
            let mut style = String::new();
            if !tp.is_empty() && n.picture.is_none() {
                self.labels += 1;
                style = format!(" text:style-name=\"{LABEL}{}\"", self.labels);
                let _ = write!(self.label_styles, "<style:style style:name=\"{LABEL}{}\" style:family=\"text\">{tp}</style:style>", self.labels);
            }
            if let Some((path, (w, h))) = n.picture.filter(|_| !outline).and_then(|p| Some((self.media_path(p.0)?, p.1))) {
                let props = props.replacen("<style:list-level-properties", &format!("<style:list-level-properties fo:width=\"{}\" fo:height=\"{}\" style:vertical-pos=\"middle\" style:vertical-rel=\"line\"", pt(w), pt(h)), 1);
                let _ = write!(o, "<text:list-level-style-image text:level=\"{level}\"{word} xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\">{props}</text:list-level-style-image>", xml_escape(&path));
                continue;
            }
            if n.format == NumFormat::Bullet && !outline {
                let c: String = n.text.chars().next().map_or("•".into(), |c| c.to_string());
                let _ = write!(o, "<text:list-level-style-bullet text:level=\"{level}\"{style} text:bullet-char=\"{}\"{word}>{props}{tp}</text:list-level-style-bullet>", xml_escape(&c));
                continue;
            }
            // `%1.%2.` → prefix, displayed levels and suffix.
            let t = &n.text;
            // Any other `%`, or a digit after that of the level, is text.
            let levels: Vec<usize> = t.match_indices('%').map(|x| x.0).filter(|i| matches!(t.as_bytes().get(i + 1), Some(b'1'..=b'9'))).collect();
            let (pre, suf, show) = match levels[..] {
                [a, ..] => (&t[..a], &t[levels[levels.len() - 1] + 2..], levels.len()),
                _ => (t.as_str(), "", 1),
            };
            let dashed = n.format == NumFormat::Other("numberInDash");
            let (pre, suf) = if dashed { (format!("{pre}{}", DASHES.0), format!("{}{suf}", DASHES.1)) } else { (pre.to_string(), suf.to_string()) };
            let tag = if outline { "text:outline-level-style" } else { "text:list-level-style-number" };
            let _ = write!(o, "<{tag} text:level=\"{level}\"{style}{word} style:num-prefix=\"{}\" style:num-suffix=\"{}\"{}", xml_escape(&pre), xml_escape(&suf), super::looks::odf_number_attr(if !levels.is_empty() { n.format.word() } else { "none" }));
            // ODF only knows points between the numbers.
            if show > 1 {
                let _ = write!(o, " loext:num-list-format=\"{}\"", xml_escape(&super::looks::list_format(t)));
            }
            if show > 1 {
                let _ = write!(o, " text:display-levels=\"{}\"", show.min(level));
            }
            if n.start != 1 {
                let _ = write!(o, " text:start-value=\"{}\"", n.start);
            }
            let _ = write!(o, ">{props}{tp}</{tag}>");
        }
        o
    }

    // ---------- Pages ----------

    fn page_layout(&self, p: &Page, i: usize, usage: &str, (header, footer): (bool, bool), pages: &mut String) {
        let m = p.margin;
        let top = if header { p.header_dist.min(m[0]) } else { m[0] };
        let bottom = if footer { p.footer_dist.min(m[2]) } else { m[2] };
        // A border sits between the margin and the text: ODF's margin ends where it starts.
        // One that would be out of the paper, which in Word takes no room from the text, comes closer to
        // the text, or is only noted if it does not fit at all.
        let room = [top, bottom, m[3] + p.gutter, m[1]];
        let gap = |k: usize| p.borders[k].as_ref().map(|b| (room[k].max(0.) - b.whole()).min(b.space)).filter(|g| *g >= 0.);
        let mg = [0, 1, 2, 3].map(|k| (room[k] - gap(k).zip(p.borders[k].as_ref()).map_or(0., |(g, b)| g + b.whole())).max(0.));
        let _ = write!(pages, "<style:page-layout style:name=\"pm{i}\"{usage}><style:page-layout-properties fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\"", pt(p.width), pt(p.height), if p.horizontal { "landscape" } else { "portrait" }, pt(mg[0]), pt(mg[1]), pt(mg[2]), pt(mg[3]));
        if let Some(f) = &p.background {
            let _ = write!(pages, " fo:background-color=\"#{f}\"");
        }
        if p.gutter > 0. {
            let _ = write!(pages, " loext:margin-gutter=\"{}\"", pt(p.gutter));
        }
        // Where a header or a footer that is not there yet will be, if it is not the usual place.
        for (on, name, dist, margin) in [(header, "header", p.header_dist, top), (footer, "footer", p.footer_dist, bottom)] {
            if !on && (dist - usual_edge(margin)).abs() > 0.05 {
                let _ = write!(pages, " ro:{name}=\"{}\"", pt(dist));
            }
        }
        if p.exact != [false; 2] {
            let _ = write!(pages, " ro:exact=\"{}\"", p.exact.map(|e| if e { "1" } else { "0" }).join(" "));
        }
        if p.columns <= 1 && (p.column_gap - Page::default().column_gap).abs() > 0.05 {
            let _ = write!(pages, " ro:column-gap=\"{}\"", pt(p.column_gap));
        }
        pages.push_str(if p.rtl { " style:writing-mode=\"rl-tb\"" } else { word_kept::page_to_odf(&p.word) });
        if p.grid > 0. {
            let rows = ((p.height - m[0] - m[2]) / p.grid).floor().max(1.);
            let _ = write!(pages, " style:layout-grid-mode=\"line\" style:layout-grid-standard-mode=\"true\" style:layout-grid-base-height=\"{}\" style:layout-grid-ruby-height=\"0pt\" style:layout-grid-lines=\"{rows}\" style:layout-grid-snap-to=\"true\" style:layout-grid-print=\"false\" style:layout-grid-display=\"false\"", pt(p.grid));
        }
        if let Some(f) = p.page_num_format.as_deref() {
            pages.push_str(&super::looks::odf_number_attr(f));
        }
        for (k, side) in ["top", "bottom", "left", "right"].iter().enumerate() {
            if let Some(b) = &p.borders[k] {
                let _ = match gap(k) {
                    Some(g) => write!(pages, " fo:border-{side}=\"{}\" fo:padding-{side}=\"{}\"{}", border(b), pt(g), super::borders::beside(b, &format!("-{side}"), "style")),
                    None => write!(pages, " fo:border-{side}=\"none\" ro:outside-{side}=\"{}\"", border(b)),
                };
                if gap(k) != Some(b.space) {
                    let _ = write!(pages, " ro:gap-{side}=\"{}\"", pt(b.space));
                }
            }
        }
        pages.push('>');
        if p.columns > 1 {
            let _ = write!(pages, "<style:columns fo:column-count=\"{}\"{}>", p.columns, column_gap(p));
            if p.col_separator {
                pages.push_str(SEPARATOR);
            }
            pages.push_str(&super::typography::odt_columns_xml(p));
            pages.push_str("</style:columns>");
        }
        // LibreOffice splits it before and after the line; Word's is a paragraph.
        let gap = self.d.note_gap.unwrap_or(13.4);
        let after = (gap / 2.).min(2.85);
        let (thick, look) = super::references::odt_note_line_attrs(self.d.note_line);
        let _ = write!(pages, "<style:footnote-sep style:width=\"{}\" style:distance-before-sep=\"{}\" style:distance-after-sep=\"{}\" {look}/>", pt(thick), pt((gap - after - thick).max(0.)), pt(after));
        pages.push_str("</style:page-layout-properties>");
        if header {
            let _ = write!(pages, "<style:header-style><style:header-footer-properties fo:min-height=\"{}\" fo:margin-bottom=\"0pt\" style:dynamic-spacing=\"true\"/></style:header-style>", pt((m[0] - top).max(0.)));
        }
        if footer {
            // It stands on its distance to the edge and grows into the gap, as LibreOffice writes them:
            // without a gap its text goes up to the top.
            let height = (m[2] - bottom).max(0.);
            let _ = write!(pages, "<style:footer-style><style:header-footer-properties fo:min-height=\"{}\" fo:margin-top=\"{}\" style:dynamic-spacing=\"true\"/></style:footer-style>", pt(height), pt((height - 2.85).max(0.)));
        }
    }
    fn master_page_of(&mut self, p: &Page, pages: &mut String, master_pages: &mut String) -> String {
        let key = super::page_layout::key(self.d, p);
        if let Some((_, n)) = self.master_pages.iter().find(|(x, _)| *x == key) {
            return n.clone();
        }
        // The page that starts in an odd or an even one, and the one that goes on after it.
        let follows = p.side.map(|_| self.master_page_of(&Page { side: None, ..p.clone() }, pages, master_pages));
        // Those that were a style for the first page and another for the others.
        if let Some((a, b)) = p.first.as_ref().and_then(|f| f.split(self.d, p)) {
            let next = self.master_page_of(&b, pages, master_pages);
            return self.new_master_page(key, &a, Some(next), pages, master_pages);
        }
        self.new_master_page(key, p, follows, pages, master_pages)
    }
    fn new_master_page(&mut self, key: Page, p: &Page, follows: Option<String>, pages: &mut String, master_pages: &mut String) -> String {
        let i = self.master_pages.len() + 1;
        // The name it had. Two that are no longer alike cannot share it.
        let wanted = p.style_name.clone().unwrap_or_else(|| if i == 1 { "Standard".into() } else { format!("Pagina{i}") });
        let free = |n: &str| {
            let n = encode(n);
            !self.master_pages.iter().any(|(_, x)| *x == n)
        };
        let shown = if free(&wanted) { wanted } else { (i.max(2)..).map(|k| format!("{wanted} {k}")).find(|n| free(n)).unwrap_or_default() };
        let name = encode(&shown);
        let label = if shown == name { String::new() } else { format!(" style:display-name=\"{}\"", xml_escape(&shown)) };
        let kept = p.layout.as_ref().filter(|l| p.first.is_none() && l.holds(self.d, p));
        let mut own = p.clone();
        let fill = super::header_back::take_page_fill(&mut own);
        let (header, footer) = (own.header.shown(), own.footer.shown());
        // Other headers for the even pages, when there are none at all: only this program can say it.
        let sets = || self.d.sections.iter().flat_map(|s| [&s.page.header, &s.page.footer]).filter(|c| c.even_pages.is_some());
        let even = if sets().next().is_some() && !sets().any(HeaderSet::shown) { " ro:even=\"true\"" } else { "" };
        let m = p.margin;
        let usage = match p.side {
            Some(true) => " style:page-usage=\"right\"",
            Some(false) => " style:page-usage=\"left\"",
            None if self.d.mirrored => " style:page-usage=\"mirrored\"",
            None => "",
        };
        if let Some(l) = kept {
            let xml = super::header_back::give_back(l.written(p.background.as_deref()), l.backs, &mut own);
            let usage = l.usage.map_or(usage.to_string(), |u| format!(" style:page-usage=\"{u}\""));
            let _ = write!(pages, "<style:page-layout style:name=\"pm{i}\"{usage}>{}", self.with_names(xml, " style:register-truth-ref-style-name=\"", StyleKind::Paragraph));
        } else {
            self.page_layout(&own, i, usage, (header, footer), pages);
        }
        // With its own layout too: that is only what an ODT said.
        if let Some(i) = pages.rfind("<style:page-layout-properties").filter(|_| !own.word.is_empty()) {
            pages.insert_str(i + "<style:page-layout-properties".len(), &own.word.attr());
        }
        let p = &own;
        pages.push_str("</style:page-layout>");
        let mut filled = String::new();
        if let Some((s, whole)) = fill {
            let look = self.fill_of(&s, p.width, p.height);
            let _ = write!(pages, "<style:style style:name=\"dp{i}\" style:family=\"drawing-page\"><style:drawing-page-properties draw:background-size=\"{}\"{look}/></style:style>", if whole { "full" } else { "border" });
            filled = format!(" draw:style-name=\"dp{i}\"");
        }
        let _ = write!(master_pages, "<style:master-page style:name=\"{}\"{label} style:page-layout-name=\"pm{i}\"{filled}{even}{}>", xml_escape(&name), follows.map(|f| format!(" style:next-style-name=\"{}\"", xml_escape(&f))).unwrap_or_default());
        let before = self.in_styles;
        self.in_styles = true;
        self.area = (p.text_width().max(1.), (p.height - m[0] - m[2]).max(1.));
        for (c, base, visible) in [(&p.header, "header", header), (&p.footer, "footer", footer)] {
            if !visible {
                continue;
            }
            let empty = vec![Block::P(Paragraph::default())];
            let normal = c.normal.as_ref().unwrap_or(&empty);
            // One that is only there because the others need it.
            let none = if c.normal.is_none() && [&c.even_pages, &c.first_line].into_iter().flatten().any(|b| !b.is_empty()) { " ro:none=\"true\"" } else { "" };
            let _ = write!(master_pages, "<style:{base}{none}>");
            self.blocks(normal, master_pages);
            let _ = write!(master_pages, "</style:{base}>");
            if let Some(b) = &c.even_pages {
                let _ = write!(master_pages, "<style:{base}-left>");
                self.blocks(if b.is_empty() { &empty } else { b }, master_pages);
                let _ = write!(master_pages, "</style:{base}-left>");
            }
            if let Some(b) = &c.first_line {
                let _ = write!(master_pages, "<style:{base}-first>");
                self.blocks(if b.is_empty() { &empty } else { b }, master_pages);
                let _ = write!(master_pages, "</style:{base}-first>");
            }
        }
        self.in_styles = before;
        master_pages.push_str("</style:master-page>");
        self.master_pages.push((key, name.clone()));
        name
    }

    // ---------- Blocks ----------

    /// The page a hidden section would start is left for what comes after: nobody would see it.
    fn open_section(&mut self, s: &ooxml::named_section::NamedSection, o: &mut String) {
        if s.hidden && !self.hidden.contains(&true) {
            self.page_after = self.master_page.take();
        }
        self.hidden.push(s.hidden);
        let mut a = super::named_sections::odt_attributes(s, &mut self.section_names, &mut self.section_counts);
        let (look, inside) = super::named_sections::odt_look(s, &mut a);
        if !look.is_empty() || !inside.is_empty() {
            let st = self.autos_c.set("section", "Sect", None, "", &format!("<style:section-properties{look}><style:columns fo:column-count=\"1\" fo:column-gap=\"0cm\"/>{inside}</style:section-properties>"));
            a = format!(" text:style-name=\"{st}\"{a}");
        }
        let _ = write!(o, "<text:section{a}>{}", super::named_sections::source(s));
    }
    fn close_section(&mut self, o: &mut String) {
        o.push_str("</text:section>");
        if self.hidden.pop() == Some(true) && !self.hidden.contains(&true) {
            self.master_page = self.page_after.take();
        }
    }

    fn blocks(&mut self, bs: &[Block], o: &mut String) {
        let joined = super::deletions::at_deleted_ends(bs);
        let bs = joined.as_deref().unwrap_or(bs);
        // Open lists: (list, instance) and how many levels; and what is open at each one: an item, a header or nothing.
        let mut open_call: Option<(usize, u32)> = None;
        let mut items: Vec<Option<&str>> = vec![];
        let close = |o: &mut String, items: &mut Vec<Option<&str>>, until: usize| {
            while items.len() > until {
                // The outer level keeps its item open.
                if let Some(Some(x)) = items.pop() {
                    let _ = write!(o, "</{x}>");
                }
                o.push_str("</text:list>");
            }
        };
        for (k, b) in bs.iter().enumerate() {
            let followed = super::deletions::insertion_goes_on(bs, k);
            let of_style = match b {
                Block::P(p) if p.list.is_none() => p.style.as_deref().or(self.standard.as_deref()).and_then(|s| self.style_lists.get(s)).map(|l| p.counted.as_ref().filter(|c| c.list == l.list).unwrap_or(l).clone()),
                _ => None,
            };
            let en = match b {
                Block::P(p) => p.list.as_ref().or(of_style.as_ref()).filter(|l| l.list < self.d.lists.len()),
                _ => None,
            };
            let Some(l) = en else {
                close(o, &mut items, 0);
                open_call = None;
                match b {
                    Block::P(p) => {
                        self.followed = followed;
                        self.paragraph(p, o)
                    }
                    Block::T(t) if super::floating_tables::hangs(bs, k) => self.floating_table(t),
                    // It goes in the insertion that starts in the paragraph before it.
                    Block::T(t) if self.end_inserted.is_some() => {
                        let open = self.end_inserted.take();
                        self.table(&super::deletions::not_inserted(t), o);
                        self.end_inserted = open;
                    }
                    Block::T(t) => self.table(t, o),
                    Block::Index(x) => self.index(x, o),
                    Block::Open(s) => self.open_section(s, o),
                    Block::Close(_) => self.close_section(o),
                }
                continue;
            };
            let Block::P(p) = b else { continue };
            if open_call != Some((l.list, l.instance)) {
                close(o, &mut items, 0);
                open_call = Some((l.list, l.instance));
            }
            let level = l.level as usize;
            if items.len() > level + 1 {
                close(o, &mut items, level + 1);
            }
            while items.len() < level + 1 {
                if items.is_empty() {
                    let id = if self.named_lists.remove(&l.instance) {
                        self.inst_ids.remove(&l.instance).unwrap_or_default()
                    } else {
                        self.next_list += 1;
                        format!("lista{}", self.next_list - 1)
                    };
                    let continues = self.inst_ids.get(&l.instance).map(|x| format!(" text:continue-list=\"{x}\"")).unwrap_or_default();
                    self.inst_ids.entry(l.instance).or_insert(id.clone());
                    let _ = write!(o, "<text:list xml:id=\"{id}\" text:style-name=\"{}\"{continues}>", xml_escape(&self.lists[l.list]));
                } else {
                    // A deeper level goes inside the open item of the outer level. Without one, in
                    // a header: an empty item would take a number.
                    if let Some(x @ None) = items.last_mut() {
                        o.push_str("<text:list-header>");
                        *x = Some("text:list-header");
                    }
                    o.push_str("<text:list>");
                }
                items.push(None);
            }
            if let Some(Some(x)) = items.last() {
                let _ = write!(o, "</{x}>");
            }
            if l.unnumbered {
                o.push_str("<text:list-header>");
                self.followed = followed;
                self.paragraph(p, o);
                o.push_str("</text:list-header>");
                *items.last_mut().unwrap() = None;
                continue;
            }
            match l.restart {
                Some(v) => {
                    let _ = write!(o, "<text:list-item text:start-value=\"{v}\">");
                }
                None => o.push_str("<text:list-item>"),
            }
            *items.last_mut().unwrap() = Some("text:list-item");
            self.followed = followed;
            self.paragraph(p, o);
        }
        close(o, &mut items, 0);
    }

    fn paragraph(&mut self, p: &Paragraph, o: &mut String) {
        // Not in what hangs from it.
        let one_column = std::mem::take(&mut self.one_column);
        self.pieces(p, one_column && self.in_cell == 0, o);
        self.one_column = one_column;
    }
    fn pieces(&mut self, p: &Paragraph, one_column: bool, o: &mut String) {
        let followed = std::mem::take(&mut self.followed);
        let chunks = p.chunks();
        let n = chunks.len();
        self.around = (std::mem::take(&mut self.floating), String::new());
        if let Some(b) = &p.before {
            let name = self.look_name(&b.style, &b.pp, b.list.as_ref(), true);
            let mut was = format!(" ro:paragraph-style=\"{}\"", xml_escape(&name));
            let same = |a: &ListRef, b: &ListRef| (a.list, a.instance, a.level, a.unnumbered) == (b.list, b.instance, b.level, b.unnumbered);
            match (&b.list, &p.list) {
                (Some(a), Some(b)) if same(a, b) => {}
                (None, None) => {}
                (Some(l), _) if !l.unnumbered && l.list < self.lists.len() => {
                    // The list may begin after it: it will have this name then.
                    let id = self.inst_ids.entry(l.instance).or_insert_with(|| {
                        self.next_list += 1;
                        self.named_lists.insert(l.instance);
                        format!("lista{}", self.next_list - 1)
                    });
                    let _ = write!(was, " ro:list-style=\"{}\" ro:list=\"{id}\" ro:list-level=\"{}\"", xml_escape(&self.lists[l.list]), l.level + 1);
                }
                _ => was.push_str(" ro:list=\"\""),
            }
            let n = self.format_change(&was, &b.author, &b.date);
            let _ = write!(self.around.0, "<text:change-start text:change-id=\"ct{n}\"/>");
            self.around.1 = format!("<text:change-end text:change-id=\"ct{n}\"/>");
        }
        // What comes after a page break is still the same paragraph, with one number.
        let rest = (n > 1 && p.list.is_none() && p.style.as_ref().is_some_and(|s| self.in_lists.contains(s)))
            .then(|| Paragraph { list: Some(ListRef { list: NO_LIST, instance: 0, level: 0, restart: None, unnumbered: true }), ..p.clone() });
        for (k, (before, ins, after)) in chunks.into_iter().enumerate() {
            let p = rest.as_ref().filter(|_| k > 0).unwrap_or(p);
            let mut pp = p.pp.clone();
            // Before the first paragraph of a cell it would be of the table, and there it does nothing.
            let starts = self.in_cell > 0 && k == 0 && before == Some(Break::Page);
            let mut before = before.filter(|_| !starts).or(self.brk.take());
            // In Word the next column of a text with only one is the next page, and in ODF it would be nothing.
            let next_column = one_column && before == Some(Break::Column);
            if next_column {
                before = Some(Break::Page);
            }
            if before == Some(Break::Page) {
                pp.page_break_before = Some(true);
            }
            let last = k + 1 == n;
            self.followed = last && followed;
            let from = o.len();
            self.single_para(p, &pp, ins, o, before == Some(Break::Column));
            // The break that the next one will say was at the end of this one: there it takes less room
            // than an empty line.
            let tag = |o: &str| o[from..].find(" text:style-name=").filter(|_| o[from..].starts_with("<text:p ") || o[from..].starts_with("<text:h "));
            if let Some(k) = tag(o).filter(|_| starts || next_column) {
                o.insert_str(from + k, if starts { " ro:starts=\"page\"" } else { " ro:starts=\"column\"" });
            }
            if let Some(k) = tag(o).filter(|_| p.only_page) {
                o.insert_str(from + k, " ro:only-page=\"true\"");
            }
            // For others it is a paragraph more; here it is put together again.
            if let Some(k) = tag(o).filter(|_| k > 0) {
                o.insert_str(from + k, " ro:goes-on=\"true\"");
            }
            if last && after == Some(Break::Page) && p.mark.is_none() && !p.ins.iter().any(|i| matches!(i, Ins::ChangeStart { .. })) {
                if let Some(k) = tag(o) {
                    o.insert_str(from + k, " ro:ends=\"page\"");
                }
            }
            if last {
                self.brk = after;
            }
        }
    }

    /// The name of the style of a paragraph that looks so: `own`, always an automatic one.
    /// The name of a style, if there is one like that for paragraphs, or for letters. Letters with the
    /// style of a paragraph have none in Word, and here it would be one that is not there.
    fn name_of(&self, id: &str, paragraph: bool) -> Option<String> {
        let other = self.by_id.get(id).is_some_and(|s| (s.kind == StyleKind::Paragraph) != paragraph);
        (!other && self.names.contains_key(id)).then(|| self.name(id))
    }
    fn look_name(&mut self, style: &Option<String>, pp: &PropP, list: Option<&ListRef>, own: bool) -> String {
        let mut pp = pp.clone();
        self.indents.paragraph(self.d, &mut pp, style.as_deref().or(self.standard.as_deref()), list);
        let style = style.as_deref().and_then(|s| self.name_of(s, true)).unwrap_or_else(|| "Standard".into());
        let ((a, h), tp) = (self.para_props(&pp, None), super::typography::odt_hyphens(&pp));
        if !own && a.is_empty() && h.is_empty() && tp.is_empty() {
            return style;
        }
        let tp = if tp.is_empty() { String::new() } else { format!("<style:text-properties{tp}/>") };
        let fill = self.shade(&pp);
        self.pool().set("paragraph", "P", Some(&style), "", &format!("{fill}<style:paragraph-properties{a}>{h}</style:paragraph-properties>{tp}"))
    }
    fn single_para(&mut self, p: &Paragraph, pp: &PropP, ins: &[Ins], o: &mut String, column: bool) {
        let ends_followed = std::mem::take(&mut self.followed);
        // A style that is not there (that of our comments, in a document without one) is the normal one, as in Word.
        let style = p.style.as_deref().and_then(|s| self.name_of(s, true)).unwrap_or_else(|| "Standard".into());
        let master_page = self.master_page.take();
        let empty = !ins.iter().any(|i| matches!(i, Ins::Text { .. } | Ins::Tab { .. } | Ins::Field { .. } | Ins::Note { .. }));
        // A column break takes the place of the page break: the attribute can only appear once.
        let mut pp = pp.clone();
        if column {
            pp.page_break_before = None;
        }
        self.placed_tabs(ins, &mut pp, p.style.as_deref());
        self.indents.paragraph(self.d, &mut pp, p.style.as_deref().or(self.standard.as_deref()), p.list.as_ref());
        let pp = &pp;
        let (mut a, h) = self.para_props(pp, master_page.as_ref().and_then(|m| m.1));
        if column {
            a.push_str(" fo:break-before=\"column\"");
        }
        let tp = if empty { self.text_props(&p.pc) } else { String::new() } + &super::typography::odt_hyphens(pp);
        let off = p.list.as_ref().is_some_and(|l| l.list == NO_LIST) && p.style.as_ref().is_some_and(|s| self.in_lists.contains(s));
        let outline = pp.outline.or_else(|| p.style.as_ref().and_then(|s| self.outlines.get(s)).copied()).filter(|n| (1..=10).contains(n));
        // LibreOffice does not number a heading in a list if its format does not say which list it is.
        let own = p.list.as_ref().filter(|l| outline.is_some() && !l.unnumbered && l.list != NO_LIST && Some(l.list) != self.outline).and_then(|l| self.lists.get(l.list));
        let name = if a.is_empty() && h.is_empty() && tp.is_empty() && master_page.is_none() && !off && own.is_none() {
            style.clone()
        } else {
            let mut mp = master_page.as_ref().map(|m| format!(" style:master-page-name=\"{}\"", xml_escape(&m.0))).unwrap_or_default();
            if off {
                mp.push_str(" style:list-style-name=\"\"");
            } else if let Some(l) = own {
                let _ = write!(mp, " style:list-style-name=\"{}\"", xml_escape(l));
            }
            let mut c = self.shade(pp);
            if !a.is_empty() || !h.is_empty() {
                let _ = write!(c, "<style:paragraph-properties{a}>{h}</style:paragraph-properties>");
            }
            if !tp.is_empty() {
                let _ = write!(c, "<style:text-properties{tp}/>");
            }
            self.pool().set("paragraph", "P", Some(&style), &mp, &c)
        };
        let marker = self.marker(p, ins).map(|m| format!(" loext:marker-style-name=\"{m}\"")).unwrap_or_default();
        match outline {
            Some(n) => {
                // With chapters numbered, LibreOffice numbers every heading, also a paragraph that only
                // has a level. In the headings themselves the list is that of their style.
                let bare = p.list.as_ref().is_some_and(|l| l.list == NO_LIST) || p.list.is_none() && self.outline.is_some() && p.style.as_ref().is_none_or(|s| !self.in_lists.contains(s));
                let _ = write!(o, "<text:h text:style-name=\"{}\" text:outline-level=\"{n}\"{}{marker}>", xml_escape(&name), if bare { " text:is-list-header=\"true\"" } else { "" });
            }
            None => {
                let _ = write!(o, "<text:p text:style-name=\"{}\"{marker}>", xml_escape(&name));
            }
        }
        let (start, end) = std::mem::take(&mut self.around);
        if let Some(n) = self.end_inserted.take() {
            let _ = write!(o, "<text:change-end text:change-id=\"ct{n}\"/>");
        }
        o.push_str(&start);
        if ins.iter().any(|i| matches!(i, Ins::ChangeStart { kind: ChangeKind::Deleted, .. })) {
            let mut l = Look::of(p);
            (l.pp.page_break_before, l.pp.drop_cap) = (None, None);
            self.here = Some(l);
        }
        let outer = std::mem::replace(&mut self.format_end, end);
        self.inline(ins, o);
        o.push_str(&std::mem::replace(&mut self.format_end, outer));
        if let Some(m) = &p.mark.as_ref().filter(|m| m.kind == ChangeKind::Insertion && ends_followed) {
            let n = self.next_change;
            self.next_change += 1;
            let _ = write!(self.changes, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:insertion>{}</text:insertion></text:changed-region>", change_info(&m.author, &m.date));
            let _ = write!(o, "<text:change-start text:change-id=\"ct{n}\"/>");
            self.end_inserted = Some(n);
        }
        o.push_str(if outline.is_some() { "</text:h>" } else { "</text:p>" });
    }

    /// The style of the number of a paragraph, if it is not the one LibreOffice would give it.
    fn marker(&mut self, p: &Paragraph, ins: &[Ins]) -> Option<String> {
        let style = p.style.clone().or(self.standard.clone());
        let numbered = match &p.list {
            Some(l) => l.list != NO_LIST && !l.unnumbered,
            None => style.as_ref().is_some_and(|s| self.in_lists.contains(s)),
        };
        if !numbered || ins.is_empty() {
            return None;
        }
        let said = self.said(style.as_deref().unwrap_or(""));
        let m = super::marks::told(p, ins, &said)?;
        self.marks = true;
        self.text_style_name(None, &m)
    }
    fn said(&mut self, id: &str) -> std::rc::Rc<PropC> {
        if let Some(c) = self.said.get(id) {
            return c.clone();
        }
        let mut chain = vec![];
        let mut at = self.by_id.get(id);
        while let Some(s) = at.filter(|_| chain.len() < 40) {
            chain.push(&s.pc);
            at = s.parent.as_deref().and_then(|p| self.by_id.get(p));
        }
        let mut c = self.d.default_rp.clone();
        chain.into_iter().rev().for_each(|s| c.over(s));
        let c = std::rc::Rc::new(c);
        self.said.insert(id.to_string(), c.clone());
        c
    }

    /// A mail merge field. LibreOffice needs a database and a table, even if made up.
    fn merge_field(&self, f: &Field, shown: &str, o: &mut String) {
        let m = self.d.merge_source.clone().unwrap_or_default();
        let (base, table) = super::user_fields::source_names(self.d);
        let kind = self.d.merge_database.as_ref().filter(|_| self.d.merge_source.is_none()).map_or("table", |b| &b[2]);
        let at = format!("text:database-name=\"{}\" text:table-name=\"{}\" text:table-type=\"{}\"", xml_escape(&base), xml_escape(&table), xml_escape(kind));
        match f {
            Field::Merge(n) => {
                let source = if m.url.is_empty() { String::new() } else { format!("<form:connection-resource xlink:href=\"{}\"/>", xml_escape(&m.url)) };
                let _ = write!(o, "<text:database-display {at} text:column-name=\"{}\">{source}{}</text:database-display>", xml_escape(n), xml_escape(shown));
            }
            _ => {
                let _ = write!(o, "<text:database-next {at} text:condition=\"ooow:TRUE\"/>");
            }
        }
    }
    /// The region of a tracked change of format, with its number.
    fn format_change(&mut self, before: &str, author: &str, date: &str) -> u32 {
        let n = self.next_change;
        self.next_change += 1;
        let _ = write!(self.changes, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:format-change{before}>{}</text:format-change></text:changed-region>", change_info(author, date));
        n
    }
    /// A table with text around it goes in a frame, as LibreOffice does it.
    fn floating_table(&mut self, t: &Table) {
        let Some(f) = &t.float else { return };
        let (mut props, attrs) = placement(Some(&f.anchor()));
        if f.never_over {
            props.push_str(" loext:allow-overlap=\"false\"");
        }
        self.frame_style = true;
        let st = self.pool().set("graphic", "fr", Some("Frame"), "", &format!("<style:graphic-properties {props} fo:padding=\"0pt\" fo:border=\"none\" fo:background-color=\"transparent\" draw:fill=\"none\"/>"));
        let n = self.next_frame;
        self.next_frame += 1;
        let width = t.width.unwrap_or(t.columns.iter().sum()).max(1.);
        let saved = (self.master_page.take(), self.brk.take());
        let mut b = String::new();
        self.table(t, &mut b);
        (self.master_page, self.brk) = saved;
        let called = ooxml::word("Tabla");
        let _ = write!(self.floating, "<draw:frame draw:style-name=\"{st}\" draw:name=\"{called}{n}\"{attrs} svg:width=\"{}\" draw:z-index=\"{n}\" loext:may-break-between-pages=\"true\"><draw:text-box fo:min-height=\"0pt\">{b}</draw:text-box></draw:frame>", pt(width));
    }
    /// LibreOffice only takes for a phonetic guide the styles with a name.
    fn ruby_style(&mut self, r: &super::ruby::Ruby) -> String {
        let parent = r.style.as_deref().and_then(|s| self.name_of(s, false));
        let name = if r.pc.empty() {
            parent
        } else {
            let mut look = parent.map(|p| format!(" style:parent-style-name=\"{}\"", xml_escape(&p))).unwrap_or_default();
            let _ = write!(look, "><style:text-properties{}/>", self.text_props(&r.pc));
            let known = self.ruby_styles.iter().position(|x| *x == look).unwrap_or_else(|| {
                self.ruby_styles.push(look);
                self.ruby_styles.len() - 1
            });
            Some(self.ruby_name(known))
        };
        name.map(|n| format!(" text:style-name=\"{}\"", xml_escape(&n))).unwrap_or_default()
    }
    fn ruby_name(&self, k: usize) -> String {
        // The first ones may be in the document.
        let taken = self.names.values().filter_map(|n| n.strip_prefix("Ruby")?.parse::<usize>().ok()).filter(|n| *n < 1_000_000).max().unwrap_or(0);
        format!("Ruby{}", taken + k + 1)
    }
    fn text_style_name(&mut self, style: Option<&str>, pc: &PropC) -> Option<String> {
        let parent = style.and_then(|s| self.name_of(s, false));
        if pc.empty() {
            return parent;
        }
        let t = self.text_props(pc);
        Some(self.pool().set("text", "T", parent.as_deref(), "", &format!("<style:text-properties{t}/>")))
    }

    /// What a deletion had, as it was. `now` is how its first paragraph was, and the last one after.
    fn region(&mut self, ins: &[Ins], now: &mut Option<Look>) -> String {
        let saved = (self.master_page.take(), self.brk.take(), self.end_inserted.take(), self.object.take());
        let (format, around, floating) = (std::mem::take(&mut self.format_end), std::mem::take(&mut self.around), std::mem::take(&mut self.floating));
        let followed = std::mem::take(&mut self.followed);
        let deleting = std::mem::replace(&mut self.deleting, true);
        let mut b = String::new();
        if ins.iter().any(|i| matches!(i, Ins::DeletedBreak(_))) {
            let of = |l: &Option<Look>| l.clone().unwrap_or_default().paragraph(vec![]);
            let mut v = vec![];
            let mut p = of(now);
            for i in ins {
                let Ins::DeletedBreak(x) = i else {
                    p.ins.push(i.clone());
                    continue;
                };
                if let Some(l) = &x.was {
                    p = Paragraph { ins: p.ins, ..l.clone().paragraph(vec![]) };
                }
                if x.next.is_some() {
                    now.clone_from(&x.next);
                }
                let one = std::mem::replace(&mut p, of(now));
                if !x.bare {
                    v.push(Block::P(one));
                }
                v.extend(x.between.iter().cloned());
            }
            v.push(Block::P(p));
            self.blocks(&v, &mut b);
        } else {
            // LibreOffice gives its style to the paragraph, if nothing else is left of it.
            let l = Look { list: None, ..now.clone().unwrap_or_default() };
            self.paragraph(&l.paragraph(ins.to_vec()), &mut b);
        }
        (self.master_page, self.brk, self.end_inserted, self.object) = saved;
        (self.format_end, self.around, self.floating, self.followed) = (format, around, floating, followed);
        self.deleting = deleting;
        b
    }

    fn inline(&mut self, ins: &[Ins], o: &mut String) {
        // One that is open around a note does not end in it.
        let around = self.insertion.take();
        let mut spacing = true;
        let mut open = super::forms::Open::default();
        let mut ruby = String::new();
        // How the deleted text was: its breaks change it.
        let mut now = self.here.take();
        let mut formatted = None;
        let mut i = 0;
        let joined = super::references::join_chapters(ins, &mut self.sequences);
        let ins = joined.as_deref().unwrap_or(ins);
        let apart = super::deletions::told_apart(ins);
        let ins = apart.as_deref().unwrap_or(ins);
        while i < ins.len() {
            let x = &ins[i];
            i += 1;
            let from = o.len();
            match x {
                Ins::Text { t, style, pc } => {
                    match self.text_style_name(style.as_deref(), pc) {
                        Some(n) => {
                            let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(&n));
                            text(o, t, &mut spacing);
                            o.push_str("</text:span>");
                        }
                        None => text(o, t, &mut spacing),
                    }
                }
                Ins::Tab { pc } => {
                    // Its letters are seen too: the lines to fill in of a form are underlined tabs.
                    let mut look = pc.clone();
                    look.word.without(word_kept::PLACED_TAB);
                    let span = self.text_style_name(None, &look);
                    if let Some(n) = &span {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(n));
                    }
                    let _ = write!(o, "<text:tab{}/>", pc.word.attr_of(word_kept::PLACED_TAB));
                    if span.is_some() {
                        o.push_str("</text:span>");
                    }
                    spacing = false;
                }
                Ins::Break(Break::Line, letters) => {
                    // After what it has beside it.
                    let clear = letters.as_ref().and_then(|l| l.1.word.get(word_kept::CLEARED, "w:clear")).map(|c| format!(" loext:clear=\"{c}\"")).unwrap_or_default();
                    match letters.as_ref().and_then(|l| self.text_style_name(l.0.as_deref(), &l.1)) {
                        Some(n) => {
                            let _ = write!(o, "<text:span text:style-name=\"{}\"><text:line-break{clear}/></text:span>", xml_escape(&n));
                        }
                        None => {
                            let _ = write!(o, "<text:line-break{clear}/>");
                        }
                    }
                    spacing = false;
                }
                Ins::Break(..) => {}
                Ins::Field { field: Field::IndexEntry { levels, strong, more }, .. } => {
                    let strong = if *strong { " text:main-entry=\"true\"" } else { "" };
                    let more = if more.is_empty() { String::new() } else { format!(" ro:entry=\"{}\"", xml_escape(more.trim_start())) };
                    // The last one is the entry, and there are only two above it.
                    let (above, entry) = levels.split_at(levels.len().min(3) - 1);
                    let _ = write!(o, "<text:alphabetical-index-mark text:string-value=\"{}\"", xml_escape(&entry.join(", ")));
                    for (k, l) in above.iter().enumerate() {
                        let _ = write!(o, " text:key{}=\"{}\"", k + 1, xml_escape(l));
                    }
                    let _ = write!(o, "{strong}{more}/>");
                }
                Ins::Field { field: Field::TocEntry { text: t, level, index }, .. } => {
                    let (kind, name) = index.as_ref().map_or(("toc", String::new()), |n| ("user-index", format!(" text:index-name=\"{}\"", xml_escape(n))));
                    let _ = write!(o, "<text:{kind}-mark text:string-value=\"{}\"{name} text:outline-level=\"{level}\"/>", xml_escape(t));
                }
                // The formula goes on the cell (`table:formula`); here, its result.
                Ins::Field { field: Field::Formula(_), text: t, pc } => match self.text_style_name(None, pc) {
                    Some(n) => {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(&n));
                        text(o, t, &mut spacing);
                        o.push_str("</text:span>");
                    }
                    None => text(o, t, &mut spacing),
                },
                Ins::Field { field: field @ (Field::Merge(_) | Field::Next), text, pc } => {
                    let s = self.text_style_name(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(s));
                    }
                    self.merge_field(field, text, o);
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                }
                Ins::Field { field: field @ (Field::Ref { .. } | Field::NoteRef(_) | Field::Citation(_)), text: t, pc } => {
                    let s = self.text_style_name(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(s));
                    }
                    o.push_str(&super::references::odf_xml(field, t, self.d, &self.pointed_notes, &self.cites).unwrap_or_default());
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                    spacing = false;
                }
                Ins::Field { field: Field::Odf(f), text: t, pc } => {
                    let s = self.text_style_name(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(s));
                    }
                    use super::odf_fields::{FORMAT, PICTURE};
                    let time = f.element.ends_with("time");
                    let style = f.told(PICTURE).map(|p| self.pool().data(p, time)).or_else(|| self.pool().number(f.told(FORMAT)?));
                    if let Some((n, kind)) = f.declares() {
                        self.variables.entry(n.to_string()).or_insert_with(|| kind.to_string());
                    }
                    let mut x = f.odf(t, style.as_deref());
                    if f.element == "text:bookmark-ref" && f.told("text:ref-name").is_some_and(|n| self.d.is_reference_mark(n)) {
                        x = x.replacen("<text:bookmark-ref ", "<text:reference-ref ", 1).replace("</text:bookmark-ref>", "</text:reference-ref>");
                    }
                    o.push_str(&x);
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                }
                Ins::Field { field: field @ (Field::Property(..) | Field::Variable(..) | Field::If(_) | Field::OdfCondition(_)), text: t, pc } => {
                    let s = self.text_style_name(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(s));
                    }
                    let style = match field {
                        Field::Property(_, Some(c)) | Field::Variable(_, Some(c)) => self.pool().number(c),
                        _ => None,
                    };
                    o.push_str(&self.used_fields.odf(field, t, style.as_deref(), self.d).unwrap_or_else(|| xml_escape(t)));
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                }
                Ins::Field { field, text: t, pc } => {
                    let seq;
                    let (e, extra) = match field {
                        Field::Sequence(s) => {
                            self.sequences.entry(s.name.clone()).or_default();
                            seq = format!(" text:name=\"{0}\" text:formula=\"{1}\"{2}", xml_escape(&s.name), xml_escape(&s.odf()), super::looks::odf_number_attr(s.format));
                            ("text:sequence", seq.as_str())
                        }
                        // Those of a caption are in its sequence, and `settle_chapters` leaves no other.
                        Field::ChapterNumber(_) => {
                            o.push_str(&xml_escape(t));
                            continue;
                        }
                        Field::Page => ("text:page-number", " text:select-page=\"current\""),
                        Field::PageAs(f) => {
                            seq = format!(" text:select-page=\"current\"{}", super::looks::odf_number_attr(f));
                            ("text:page-number", seq.as_str())
                        }
                        Field::Made(saved, p) => {
                            let time = p.as_ref().is_some_and(|p| !p.contains(['d', 'M', 'y']));
                            let style = p.as_ref().map(|p| format!(" style:data-style-name=\"{}\"", self.pool().data(p, time))).unwrap_or_default();
                            // LibreOffice shows nothing for a date the document does not say.
                            seq = format!("{}{style}", if super::properties::has_date(self.d, *saved) { "" } else { " text:fixed=\"true\"" });
                            let name = match (saved, time) {
                                (false, false) => "text:creation-date",
                                (false, true) => "text:creation-time",
                                (true, false) => "text:modification-date",
                                (true, true) => "text:modification-time",
                            };
                            (name, seq.as_str())
                        }
                        Field::Info(n) => (super::properties::odf_element(n), ""),
                        Field::Pages => ("text:page-count", ""),
                        Field::PagesAs(f) => {
                            seq = super::looks::odf_number_attr(f);
                            ("text:page-count", seq.as_str())
                        }
                        Field::Date(Some(p)) | Field::Hour(Some(p)) => {
                            let time = matches!(field, Field::Hour(_));
                            seq = format!(" style:data-style-name=\"{}\"", self.pool().data(p, time));
                            (if time { "text:time" } else { "text:date" }, seq.as_str())
                        }
                        Field::Date(None) => ("text:date", ""),
                        Field::Hour(None) => ("text:time", ""),
                        Field::Title => ("text:title", ""),
                        Field::Chapter(n) => {
                            seq = format!(" text:display=\"name\" text:outline-level=\"{n}\"");
                            ("text:chapter", seq.as_str())
                        }
                        Field::Subject => ("text:subject", ""),
                        Field::Author => ("text:initial-creator", ""),
                        Field::File if with_path(&ins[..i]) => ("text:file-name", " text:display=\"full\""),
                        Field::File => ("text:file-name", " text:display=\"name-and-extension\""),
                        Field::Words => ("text:word-count", ""),
                        Field::IndexEntry { .. } | Field::TocEntry { .. } | Field::Formula(_) | Field::Merge(_) | Field::Next | Field::Ref { .. } | Field::NoteRef(_) | Field::Citation(_) | Field::Property(..) | Field::Variable(..) | Field::If(_) | Field::OdfCondition(_) | Field::Odf(_) => unreachable!(),
                    };
                    let s = self.text_style_name(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(s));
                    }
                    let _ = write!(o, "<{e}{extra}>{}</{e}>", xml_escape(t));
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                }
                // One of a whole picture or shape.
                Ins::LinkStart(d) if matches!(ins.get(i..i + 2), Some([Ins::Image(_) | Ins::Figure(_) | Ins::TextBox(_), Ins::LinkEnd])) => {
                    open.close(o, "</text:a>");
                    open.add("</draw:a>");
                    let _ = write!(o, "<draw:a xlink:type=\"simple\" {}>", link_attrs(d));
                }
                Ins::LinkEnd if i >= 3 && matches!(ins[i - 2], Ins::Image(_) | Ins::Figure(_) | Ins::TextBox(_)) && matches!(ins[i - 3], Ins::LinkStart(_)) => open.close(o, "</draw:a>"),
                Ins::LinkStart(d) => {
                    open.close(o, "</text:a>");
                    open.add("</text:a>");
                    // The entries of an index, which LibreOffice would paint blue.
                    let entry = if d.to.starts_with("#_Toc") || d.to.starts_with("#__RefHeading") { INDEX_LINK } else { "" };
                    let _ = write!(o, "<text:a xlink:type=\"simple\" {}{entry}>", link_attrs(d));
                }
                Ins::LinkEnd => {
                    open.close(o, "</text:a>");
                }
                // Once filled in it is plain text, as in LibreOffice.
                Ins::FormStart(f) if f.tag == ooxml::word_fields::PLACEHOLDER_TAG && !f.hint => open.add(""),
                // Its text cannot have spans inside: the format goes around.
                Ins::FormStart(f) if super::forms::is_placeholder(f) => {
                    let n = ins[i..].iter().position(|x| matches!(x, Ins::FormEnd)).unwrap_or(ins.len() - i);
                    let (mut t, mut st) = (String::new(), None);
                    for x in &ins[i..i + n] {
                        if let Ins::Text { t: piece, style, pc, .. } = x {
                            st = st.or_else(|| self.text_style_name(style.as_deref(), pc));
                            t.push_str(piece);
                        }
                    }
                    i += n + 1;
                    let (a, b) = super::forms::odt(f);
                    match st {
                        Some(s) => {
                            let _ = write!(o, "<text:span text:style-name=\"{}\">{a}{}{b}</text:span>", xml_escape(&s), xml_escape(&t));
                        }
                        None => o.extend([a.as_str(), &xml_escape(&t), b]),
                    }
                    spacing = false;
                }
                Ins::FormStart(f) => {
                    let (a, b) = super::forms::odt(f);
                    // Not all of them count as something before a space.
                    o.push_str(&a);
                    open.add(b);
                }
                Ins::FormEnd => open.close_form(o, "</text:a>"),
                Ins::RubyStart(r) => {
                    let st = self.pool().set("ruby", "Ru", None, "", &format!("<style:ruby-properties style:ruby-align=\"{}\" style:ruby-position=\"above\"/>", r.align.odf()));
                    let t = self.ruby_style(r);
                    let _ = write!(o, "<text:ruby text:style-name=\"{st}\"><text:ruby-base>");
                    ruby = format!("</text:ruby-base><text:ruby-text{t}>{}</text:ruby-text></text:ruby>", xml_escape(&r.text));
                    open.add(ruby.clone());
                }
                Ins::RubyEnd => open.close(o, &std::mem::take(&mut ruby)),
                // That of a chapter with a table of contents of its own, which says so.
                Ins::BookmarkStart(n) | Ins::BookmarkEnd(n) if n.starts_with(ooxml::toc_entry::CHAPTER) => {}
                Ins::BookmarkStart(n) => {
                    let kind = self.d.mark_tag(n);
                    if matches!(ins.get(i), Some(Ins::BookmarkEnd(m)) if m == n) {
                        i += 1;
                        let _ = write!(o, "<text:{kind} text:name=\"{}\"/>", xml_escape(n));
                    } else {
                        let _ = write!(o, "<text:{kind}-start text:name=\"{}\"/>", xml_escape(n));
                    }
                }
                Ins::BookmarkEnd(n) => {
                    let _ = write!(o, "<text:{}-end text:name=\"{}\"/>", self.d.mark_tag(n), xml_escape(n));
                }
                Ins::Note { final_, body, pc, mark } => {
                    let marked = &mut self.marked_notes[usize::from(*final_)];
                    *marked += u32::from(mark.is_some());
                    let (n, class, quoted) = if *final_ {
                        self.n_endnotes += 1;
                        (self.n_endnotes, "endnote", roman(self.n_endnotes - *marked))
                    } else {
                        self.n_footnotes += 1;
                        (self.n_footnotes, "footnote", (self.n_footnotes - *marked).to_string())
                    };
                    let (label, quoted) = mark.as_deref().map(xml_escape).map_or((String::new(), quoted), |m| (format!(" text:label=\"{m}\""), m.to_string()));
                    let s = self.text_style_name(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", xml_escape(s));
                    }
                    let id = if *final_ { format!("edn{n}") } else { format!("ftn{n}") };
                    let id = super::references::note_id(&ins[..i.saturating_sub(1)], &self.pointed_notes).unwrap_or(id);
                    let _ = write!(o, "<text:note text:id=\"{id}\" text:note-class=\"{class}\"><text:note-citation{label}>{quoted}</text:note-citation><text:note-body>");
                    let saved = (self.master_page.take(), self.brk.take());
                    let mut b = String::new();
                    self.blocks(body, &mut b);
                    if b.is_empty() {
                        b.push_str("<text:p/>");
                    }
                    (self.master_page, self.brk) = saved;
                    o.push_str(&b);
                    o.push_str("</text:note-body></text:note>");
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                    spacing = false;
                }
                Ins::Object(b) => self.object = Some((**b).clone()),
                x if self.object.is_some() && super::objects::picture(x).is_some() => {
                    let Some(b) = self.object.take() else { continue };
                    let from = o.len();
                    let middle = match x {
                        Ins::Figure(f) => {
                            self.figure(f, o);
                            super::objects::picture(x).map(|i| i.middle)
                        }
                        Ins::Image(im) => {
                            self.image(im, o);
                            Some(im.middle)
                        }
                        _ => None,
                    };
                    if let Some(k) = o[from..].find("<draw:image").map(|k| from + k) {
                        // Without one of its own, that place is for the program that opens it.
                        let none = middle.and_then(|m| self.d.media.get(m)).is_some_and(|m| ooxml::stand_in::split(&m.1).0 == ooxml::stand_in::NO_PICTURE);
                        let end = o[k..].find("/>").filter(|_| none).map_or(k, |e| k + e + 2);
                        o.replace_range(k..end, &self.objects.set(&b));
                    }
                }
                Ins::Image(im) => self.image(im, o),
                Ins::Chart(c) => {
                    self.charts.push((c.xml.clone(), c.styles.clone()));
                    let k = self.charts.len();
                    let (st, attrs) = self.frame(c.anchor.as_ref(), " draw:ole-draw-aspect=\"1\"");
                    let n = self.next_frame;
                    self.next_frame += 1;
                    let z = self.z_index(c.anchor.as_ref(), n);
                    let called = ooxml::word("Gráfico");
                    let _ = write!(o, "<draw:frame draw:style-name=\"{st}\" draw:name=\"{called}{n}\"{attrs} svg:width=\"{}\" svg:height=\"{}\" draw:z-index=\"{z}\">{}</draw:frame>", pt(c.width), pt(c.height), super::charts::object(k, &c.description));
                }
                Ins::Formula(f) => {
                    let st = self.autos_c.set("graphic", "fr", None, "", super::formulas::STYLE);
                    let (m, x) = super::formulas::to_odf(f, self.formulas.len() + 1, &st);
                    self.formulas.push(x);
                    o.push_str(&m);
                }
                Ins::TextBox(c) => self.text_box(c, o),
                Ins::Label(r) => self.label(r, o),
                Ins::Figure(f) => self.figure(f, o),
                Ins::CommentStart(k) => {
                    let Some(c) = self.d.comments.get(*k) else { continue };
                    let point = matches!(ins.get(i), Some(Ins::CommentEnd(m)) if m == k);
                    let name = format!("__Annotation__{}", k + 1);
                    let _ = write!(o, "<office:annotation office:name=\"{name}\"");
                    if let Some(p) = self.d.thread(*k) {
                        let _ = write!(o, " loext:parent-name=\"__Annotation__{}\"", p + 1);
                    }
                    o.push_str(if c.done { " loext:resolved=\"true\">" } else { ">" });
                    if point {
                        i += 1;
                    } else {
                        self.open_comments.insert(*k, name);
                    }
                    let _ = write!(o, "<dc:creator>{}</dc:creator>", xml_escape(&c.author));
                    if !c.date.is_empty() {
                        let _ = write!(o, "<dc:date>{}</dc:date>", xml_escape(&c.date));
                    }
                    if !c.initials.is_empty() {
                        let _ = write!(o, "<meta:creator-initials>{}</meta:creator-initials>", xml_escape(&c.initials));
                    }
                    let saved = (self.master_page.take(), self.brk.take());
                    let mut b = String::new();
                    let mut flat = vec![];
                    flatten(&c.blocks, &mut flat);
                    self.blocks(&flat, &mut b);
                    (self.master_page, self.brk) = saved;
                    if b.is_empty() {
                        b.push_str("<text:p/>");
                    }
                    o.push_str(&b);
                    o.push_str("</office:annotation>");
                }
                Ins::CommentEnd(k) => {
                    if let Some(n) = self.open_comments.remove(k) {
                        let _ = write!(o, "<office:annotation-end office:name=\"{n}\"/>");
                    }
                }
                Ins::ChangeStart { id: _, kind, author, date, inserted } => {
                    o.push_str(&std::mem::take(&mut self.format_end));
                    let n = self.next_change;
                    self.next_change += 1;
                    let info = change_info(author, date);
                    match kind {
                        ChangeKind::Insertion => {
                            let _ = write!(self.changes, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:insertion>{info}</text:insertion></text:changed-region>");
                            let _ = write!(o, "<text:change-start text:change-id=\"ct{n}\"/>");
                            self.insertion = Some(n);
                        }
                        ChangeKind::Deleted => {
                            let _ = write!(o, "<text:change text:change-id=\"ct{n}\"/>");
                            let end = ins[i..].iter().position(|x| matches!(x, Ins::ChangeEnd(_))).map_or(ins.len(), |k| i + k);
                            // The deleted text stays in the change region.
                            let b = self.region(&ins[i..end], &mut now);
                            // As LibreOffice says that it had been inserted.
                            let was = inserted.as_ref().map(|x| format!("<text:insertion>{}</text:insertion>", change_info(&x.0, &x.1))).unwrap_or_default();
                            i = (end + 1).min(ins.len());
                            let _ = write!(self.changes, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:deletion>{info}{b}</text:deletion>{was}</text:changed-region>");
                        }
                    }
                }
                // It is always inside a deletion.
                Ins::DeletedBreak(_) => {}
                Ins::FormatStart(f) => {
                    o.push_str(&std::mem::take(&mut self.format_end));
                    let before = match &f.before {
                        Some((s, pc)) => {
                            let name = self.text_style_name(s.as_deref(), pc).unwrap_or_else(|| self.pool().set("text", "T", None, "", "<style:text-properties/>"));
                            format!(" loext:style-name=\"{}\"", xml_escape(&name))
                        }
                        None => String::new(),
                    };
                    let n = self.format_change(&before, &f.author, &f.date);
                    let _ = write!(o, "<text:change-start text:change-id=\"ct{n}\"/>");
                    formatted = Some(n);
                }
                Ins::FormatEnd => {
                    if let Some(n) = formatted.take() {
                        let _ = write!(o, "<text:change-end text:change-id=\"ct{n}\"/>");
                    }
                }
                Ins::ChangeEnd(_) => {
                    if let Some(n) = self.insertion.take() {
                        let _ = write!(o, "<text:change-end text:change-id=\"ct{n}\"/>");
                    }
                }
            }
            if (self.deleting || self.insertion.is_some()) && matches!(x, Ins::Image(_) | Ins::Object(_) | Ins::Chart(_) | Ins::TextBox(_) | Ins::Label(_) | Ins::Figure(_)) {
                super::changes::hold_floating(o, from);
            }
        }
        open.close_all(o);
        if let Some(n) = std::mem::replace(&mut self.insertion, around) {
            let _ = write!(o, "<text:change-end text:change-id=\"ct{n}\"/>");
        }
    }
}

impl OdtWriter<'_> {
    /// Where Word puts what goes after a tab to a side of the text, which ODF does with one of its own.
    fn placed_tabs(&self, ins: &[Ins], pp: &mut PropP, style: Option<&str>) {
        for i in ins {
            let Ins::Tab { pc } = i else { continue };
            let say = |k: &str| pc.word.get(word_kept::PLACED_TAB, k);
            let (at, kind) = match say("w:alignment") {
                Some("right") => (self.area.0, TabKind::Right),
                Some("center") => (self.area.0 / 2., TabKind::Center),
                _ => continue,
            };
            let fill = match say("w:leader") {
                Some("dot") => Some('.'),
                Some("middleDot") => Some('·'),
                Some("hyphen") => Some('-'),
                Some("underscore") => Some('_'),
                _ => None,
            };
            let of_style = || style.and_then(|s| self.by_id.get(s)).and_then(|s| s.pp.tabs.clone()).unwrap_or_default();
            let tabs = pp.tabs.get_or_insert_with(of_style);
            if !tabs.iter().any(|t| (t.pos - at).abs() < 1.) {
                tabs.push(Tab { pos: at, kind, fill, sign: None });
                tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
            }
        }
    }
    fn media_path(&mut self, m: usize) -> Option<String> {
        let (n, _) = self.d.media.get(m)?;
        Some(self.media.entry(m).or_insert_with(|| format!("Pictures/{n}")).clone())
    }
    /// Style of a frame and its anchor and position attributes.
    fn frame(&mut self, anchor: Option<&Anchor>, extra: &str) -> (String, String) {
        let (props, attrs) = placement(anchor);
        let st = self.pool().set("graphic", "fr", None, "", &format!("<style:graphic-properties {props}{extra}/>"));
        (st, attrs)
    }
    /// Place of a floating object among those that overlap it; `n` if nothing says it.
    fn z_index(&self, a: Option<&Anchor>, n: u32) -> u32 {
        a.and_then(|a| a.depth).map_or(n, |z| self.d.depths.range(..z).count() as u32)
    }
    fn image(&mut self, im: &Image, o: &mut String) {
        self.picture(im, "", 0., o);
    }
    /// The attributes that tie a drawing to a new control, with its styles; `look` is what more they have.
    fn tied(&mut self, kept: &str, mut look: String) -> Option<String> {
        let (id, own) = self.forms.set(kept)?;
        super::kept::take(&mut look, "draw:textarea-vertical-align");
        let data = own.data.map(|(tag, rest)| self.pool().data_style(&tag, &rest)).map_or(String::new(), |n| format!(" style:data-style-name=\"{n}\""));
        let st = self.pool().set("graphic", "gr", None, &data, &format!("<style:graphic-properties {look}{}/>", own.graphic));
        let text = own.text.map(|t| self.pool().set("paragraph", "P", None, "", &t)).map_or(String::new(), |n| format!(" draw:text-style-name=\"{n}\""));
        Some(format!(" draw:style-name=\"{st}\"{text} draw:control=\"{id}\""))
    }
    /// The control of a form that a picture is of. False if what is kept of it is not understood.
    fn control(&mut self, im: &Image, kept: &str, o: &mut String) -> bool {
        let (mut look, mut attrs) = placed(im.anchor.as_ref(), im.rise, im.height);
        im.kept.look.put(super::kept::GRAPHIC, &mut look);
        word_kept::frame_look_to_odf(&im.kept.word, &mut look);
        let Some(tied) = self.tied(kept, look) else { return false };
        let n = self.next_frame;
        self.next_frame += 1;
        let z = self.z_index(im.anchor.as_ref(), n);
        let _ = write!(attrs, " svg:width=\"{}\" svg:height=\"{}\"", pt(im.width), pt(im.height));
        if !im.description.is_empty() {
            let _ = write!(attrs, " svg:desc=\"{}\"", xml_escape(&im.description));
        }
        im.kept.frame.put(super::kept::FRAME, &mut attrs);
        word_kept::frame_to_odf(&im.kept.word, &mut attrs);
        let said: String = ["title", "desc"].iter().filter_map(|k| super::kept::take(&mut attrs, &format!("svg:{k}")).map(|v| format!("<svg:{k}>{v}</svg:{k}>"))).collect();
        let _ = write!(o, "<draw:control{}{attrs} draw:z-index=\"{z}\"{tied}>{said}</draw:control>", if im.name.is_empty() { String::new() } else { format!(" draw:name=\"{}\"", xml_escape(&im.name)) });
        true
    }
    /// `more` is what else its style has, and `turn` the degrees it is turned, clockwise.
    pub(super) fn picture(&mut self, im: &Image, more: &str, turn: f64, o: &mut String) {
        // LibreOffice does not see those of a header, that go as a picture.
        if im.kept.control.as_deref().is_some_and(|c| !self.in_styles && self.control(im, c, o)) {
            return;
        }
        let Some(path) = self.media_path(im.middle) else { return };
        let (props, attrs) = placed(im.anchor.as_ref(), im.rise, im.height);
        let mut look = props + &picture_look(im) + more;
        im.kept.look.put(super::kept::GRAPHIC, &mut look);
        word_kept::frame_look_to_odf(&im.kept.word, &mut look);
        // Without `Graphics` behind it LibreOffice takes it for a drawing: it has no caption, no crop
        // and no text around it as a picture has.
        // A line to sign on has to be one, or it is only a picture there.
        // One turned in a line would be cut there by the box it had before turning: LibreOffice writes
        // it as a drawing.
        let drawing = turn != 0. && im.anchor.is_none();
        let parent = (im.signature.is_none() && !drawing).then_some("Graphics");
        self.picture_style |= parent.is_some();
        let st = self.pool().set("graphic", "fr", parent, "", &format!("<style:graphic-properties {look}/>"));
        let n = self.next_frame;
        self.next_frame += 1;
        let z = self.z_index(im.anchor.as_ref(), n);
        let called = if im.name.is_empty() { format!("{}{n}", ooxml::word("Imagen")) } else { xml_escape(&im.name).to_string() };
        let mut attrs = format!("{attrs} svg:width=\"{}\" svg:height=\"{}\"", pt(im.width), pt(im.height));
        if !im.description.is_empty() {
            let _ = write!(attrs, " svg:desc=\"{}\"", xml_escape(&im.description));
        }
        im.kept.frame.put(super::kept::FRAME, &mut attrs);
        word_kept::frame_to_odf(&im.kept.word, &mut attrs);
        if turn != 0. {
            let (x, y) = (im.width / 2., im.height / 2.);
            if drawing {
                // Where the corner goes, with the turned box on the line.
                let (sn, cs) = (turn as f32).to_radians().sin_cos();
                let (wide, tall) = (x * cs.abs() + y * sn.abs(), x * sn.abs() + y * cs.abs());
                let _ = write!(attrs, " draw:transform=\"rotate ({}) translate ({} {})\"", -turn.to_radians(), pt(wide - x * cs + y * sn), pt(-tall - x * sn - y * cs));
            } else {
                let _ = write!(attrs, " draw:transform=\"translate ({} {}) rotate ({}) translate ({} {})\"", pt(-x), pt(-y), (360. - turn).to_radians(), pt(x), pt(y));
            }
        }
        let said = ["title", "desc"].map(|k| (k, super::kept::take(&mut attrs, &format!("svg:{k}"))));
        let _ = write!(o, "<draw:frame draw:style-name=\"{st}\" draw:name=\"{called}\"{attrs} draw:z-index=\"{z}\"><draw:image xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>", xml_escape(&path));
        if let Some(m) = &im.map {
            let natural = self.d.media.get(im.middle).and_then(|m| crate::sheets::natural(&m.1));
            o.push_str(&m.odf(natural.unwrap_or((im.width as f64, im.height as f64))));
        }
        for (k, v) in &said {
            if let Some(v) = v {
                let _ = write!(o, "<svg:{k}>{v}</svg:{k}>");
            }
        }
        if let Some(c) = im.anchor.as_ref().and_then(|a| a.contour.as_ref()) {
            o.push_str(&c.odf(im.width, im.height));
        }
        if let Some(l) = &im.signature {
            o.push_str(&l.odf());
        }
        o.push_str("</draw:frame>");
    }
    fn text_box(&mut self, c: &TextBox, o: &mut String) {
        // Without `Frame` behind it LibreOffice takes the box for a drawing, which cannot have
        // sections: it does not open the document.
        let (props, attrs) = placed(c.anchor.as_ref(), c.rise, c.height);
        let mut look = props + &frame_look(c, c.border.as_ref());
        c.kept.look.put(super::kept::GRAPHIC, &mut look);
        word_kept::frame_look_to_odf(&c.kept.word, &mut look);
        if let Some(s) = &c.fill {
            let fill = self.fill_of(s, c.width, c.height);
            look = look.replacen(CLEAR, &fill, 1);
        }
        let columns = super::kept::take(&mut look, super::kept::COLUMNS).map(|c| super::kept::columns_back(&c)).unwrap_or_default();
        self.frame_style = true;
        let st = self.pool().set("graphic", "fr", Some("Frame"), "", &format!("<style:graphic-properties {look}>{columns}</style:graphic-properties>"));
        let n = self.next_frame;
        self.next_frame += 1;
        let z = self.z_index(c.anchor.as_ref(), n);
        let d = self.d;
        let link = c.link.and_then(|l| self.linked.get_or_insert_with(|| super::linked::Names::of(d)).next(l));
        let grows = c.grows && link.is_none();
        let (name, next) = link.unwrap_or_else(|| (if c.name.is_empty() { format!("Cuadro{n}") } else { xml_escape(&c.name).to_string() }, None));
        let next = next.map_or(String::new(), |n| format!(" draw:chain-next-name=\"{n}\""));
        let mut attrs = format!("{attrs} svg:width=\"{}\" svg:height=\"{}\"", pt(c.width), pt(c.height));
        c.kept.frame.put(super::kept::FRAME, &mut attrs);
        word_kept::frame_to_odf(&c.kept.word, &mut attrs);
        if grows {
            super::kept::take(&mut attrs, "svg:height");
        }
        let said: String = ["title", "desc"].iter().filter_map(|k| Some(format!("<svg:{k}>{}</svg:{k}>", super::kept::take(&mut attrs, &format!("svg:{k}"))?))).collect();
        let _ = write!(o, "<draw:frame draw:style-name=\"{st}\" draw:name=\"{name}\"{attrs} draw:z-index=\"{z}\"><draw:text-box{next}{}>", if grows { format!(" fo:min-height=\"{}\"", pt(c.height)) } else { String::new() });
        let saved = (self.master_page.take(), self.brk.take());
        let mut b = String::new();
        self.blocks(&c.blocks, &mut b);
        (self.master_page, self.brk) = saved;
        if b.is_empty() {
            b.push_str("<text:p/>");
        }
        o.push_str(&b);
        let _ = write!(o, "</draw:text-box>{said}</draw:frame>");
    }

    /// Text as a fontwork shape, the way LibreOffice writes its watermarks.
    fn label(&mut self, r: &Label, o: &mut String) {
        let a = r.opacity.clamp(0., 1.);
        // Without the fixed size LibreOffice shrinks the shape to the text.
        let extra = format!(
            " draw:stroke=\"none\" draw:fill=\"solid\" draw:fill-color=\"#{}\" draw:opacity=\"{}%\" draw:auto-grow-height=\"false\" draw:auto-grow-width=\"false\" fo:min-width=\"{}\" fo:min-height=\"{}\"",
            r.color.to_lowercase(),
            (a * 100.).round(),
            pt(r.width),
            pt(r.height)
        );
        let (st, mut attrs) = self.frame(r.anchor.as_ref(), &extra);
        let pc = PropC { font: Some(r.font.clone()), ..Default::default() };
        let t = self.text_props(&pc);
        let ps = self.pool().set("paragraph", "P", None, "", &format!("<style:text-properties{t} fo:font-size=\"1pt\"/>"));
        let n = self.next_frame;
        self.next_frame += 1;
        let z = self.z_index(r.anchor.as_ref(), n);
        let name = if r.watermark { format!("PowerPlusWaterMarkObject{n}") } else { format!("Rotulo{n}") };
        if r.rotation.abs() > 0.01 {
            // Turned about its centre: the position goes in the transformation, from the text area.
            if let Some(k) = attrs.find(" svg:x=") {
                attrs.truncate(k);
            }
            let x0 = match r.anchor.as_ref().and_then(|a| a.h_align) {
                Some(HAlign::Left) => 0.,
                Some(HAlign::Center) => (self.area.0 - r.width) / 2.,
                Some(HAlign::Right) => self.area.0 - r.width,
                None => r.anchor.as_ref().map_or(0., |a| a.x),
            };
            let y0 = match r.anchor.as_ref().and_then(|a| a.v_align) {
                Some(VAlign::Top) => 0.,
                Some(VAlign::Center) => (self.area.1 - r.height) / 2.,
                Some(VAlign::Bottom) => self.area.1 - r.height,
                None => r.anchor.as_ref().map_or(0., |a| a.y),
            };
            let g = r.rotation.to_radians();
            let (sn, cs) = g.sin_cos();
            let (cx, cy) = (r.width / 2., r.height / 2.);
            let (tx, ty) = (x0 + cx - (cx * cs + cy * sn), y0 + cy - (-cx * sn + cy * cs));
            let _ = write!(attrs, " draw:transform=\"rotate ({g}) translate ({} {})\"", pt(tx), pt(ty));
        }
        let _ = write!(
            o,
            "<draw:custom-shape draw:style-name=\"{st}\" draw:name=\"{name}\" draw:text-style-name=\"{ps}\"{attrs} svg:width=\"{}\" svg:height=\"{}\" draw:z-index=\"{z}\"><text:p text:style-name=\"{ps}\">{}</text:p>",
            pt(r.width),
            pt(r.height),
            xml_escape(&r.text)
        );
        o.push_str("<draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:text-areas=\"0 0 21600 21600\" draw:text-path=\"true\" draw:text-path-mode=\"shape\" draw:text-path-scale=\"path\" draw:text-path-same-letter-heights=\"false\" draw:type=\"fontwork-plain-text\" draw:modifiers=\"10800\" draw:enhanced-path=\"M ?f3 0 L ?f5 0 N M ?f6 21600 L ?f7 21600 N\">");
        for (k, f) in ["$0 -10800", "?f0 *2", "abs(?f1 )", "if(?f1 ,0,?f2 )", "21600-?f2 ", "if(?f1 ,?f4 ,21600)", "if(?f1 ,?f2 ,0)", "if(?f1 ,21600,?f4 )"].iter().enumerate() {
            let _ = write!(o, "<draw:equation draw:name=\"f{k}\" draw:formula=\"{f}\"/>");
        }
        o.push_str("</draw:enhanced-geometry></draw:custom-shape>");
    }

    /// An index with its last result; LibreOffice rebuilds it from the source.
    fn index(&mut self, x: &Index, o: &mut String) {
        // Without its source there is nothing to make it again with.
        if matches!(x.kind, IndexKind::Other(_)) && x.source.is_none() {
            self.blocks(&x.title, o);
            return self.blocks(&x.blocks, o);
        }
        self.next_section += 1;
        let own = x.source.as_ref().map(|s| s.name()).filter(|n| !n.is_empty());
        let base = own.map_or_else(|| format!("{}{}", super::references::index_name(&x.kind), self.next_section), String::from);
        let mut name = base.clone();
        while !self.section_names.insert(name.clone()) {
            let n = self.section_counts.entry(base.clone()).or_insert(1);
            *n += 1;
            name = format!("{base} ({n})");
        }
        let renamed = |n: &str, letters: bool| self.named_now(n, if letters { StyleKind::Character } else { StyleKind::Paragraph }).cloned();
        let style = |name: &str| self.d.styles.iter().find(|s| s.name.eq_ignore_ascii_case(name)).and_then(|s| self.names.get(&s.id)).cloned();
        let (before, after) = super::references::odf_index_around(x, &name, self.marked, &style, &renamed);
        o.push_str(&before);
        let mut t = String::new();
        self.blocks(&x.title, &mut t);
        o.push_str(&super::references::index_title(&name, &t));
        self.blocks(&x.blocks, o);
        o.push_str(&after);
    }

    fn table(&mut self, t: &Table, o: &mut String) {
        let n = self.next_table;
        self.next_table += 1;
        let mut props = table_attrs(t);
        t.kept.put(super::kept::TABLE, &mut props);
        let behind = self.behind(&mut props, None);
        props.push_str(&t.word.attr());
        if let Some((last, others)) = t.rows.split_last() {
            let stays = |f: &Row| !f.cells.is_empty() && f.cells.iter().all(|c| matches!(c.blocks.first(), Some(Block::P(p)) if p.pp.keep_next == Some(true)));
            if !others.is_empty() && others.iter().all(stays) {
                props.push_str(" style:may-break-between-rows=\"false\"");
            }
            if stays(last) {
                props.push_str(" fo:keep-with-next=\"always\"");
            }
        }
        // A break in the first paragraph of the table (as Word has it) is the table's.
        let first = t.rows.first().and_then(|f| f.cells.first()).and_then(|c| c.blocks.first());
        let inside = matches!(first, Some(Block::P(p)) if p.pp.page_break_before == Some(true));
        if self.brk.take() == Some(Break::Page) || inside {
            props.push_str(" fo:break-before=\"page\"");
        }
        let master_page = self.master_page.take();
        if let Some(Some(num)) = master_page.as_ref().map(|m| m.1) {
            let _ = write!(props, " style:page-number=\"{num}\"");
        }
        let mp = master_page.map(|m| format!(" style:master-page-name=\"{}\"", xml_escape(&m.0))).unwrap_or_default();
        let st = self.pool().set("table", "Tabla", None, &mp, &format!("<style:table-properties{props}>{behind}</style:table-properties>"));
        let mut called = String::new();
        t.name.put(super::kept::TABLE_NAME, &mut called);
        let own = super::kept::take(&mut called, "table:name").filter(|x| self.tables.insert(x.clone()));
        let own = own.unwrap_or_else(|| (n..).map(|n| format!("{}{n}", ooxml::word("Tabla"))).find(|x| self.tables.insert(x.clone())).unwrap_or_default());
        let _ = write!(o, "<table:table table:name=\"{own}\"{called} table:style-name=\"{st}\"{}>", t.float.as_ref().map(|f| f.odf(t.percent)).unwrap_or_default());
        for (k, v) in [("title", &t.title), ("desc", &t.description)] {
            if !v.is_empty() {
                let _ = write!(o, "<table:{k}>{}</table:{k}>", xml_escape(v));
            }
        }
        let ncols = t.columns.len().max(t.rows.iter().map(|f| f.cells.iter().map(|c| c.span.max(1) as usize).sum::<usize>()).max().unwrap_or(1)).max(1);
        for k in 0..ncols {
            let w = t.columns.get(k).copied().unwrap_or(36.).max(1.);
            let c = self.pool().set("table-column", "TC", None, "", &format!("<style:table-column-properties style:column-width=\"{}\"/>", pt(w)));
            let _ = write!(o, "<table:table-column table:style-name=\"{c}\"/>");
        }
        // Position of each cell in the grid, for cells merged downwards.
        let pos: Vec<Vec<usize>> = t.rows.iter().map(|f| f.cells.iter().scan(0usize, |c, x| { let p = *c; *c += x.span.max(1) as usize; Some(p) }).collect()).collect();
        let header = t.rows.iter().take_while(|f| f.header).count();
        let t_rows = t.rows.len();
        if header > 0 && header < t.rows.len() {
            o.push_str("<table:table-header-rows>");
        }
        for (i, f) in t.rows.iter().enumerate() {
            let told = super::changes::told(f);
            let f = told.as_ref().unwrap_or(f);
            let mut rp = String::new();
            if let Some((a, exact)) = f.height {
                let _ = write!(rp, " {}=\"{}\"", if exact { "style:row-height" } else { "style:min-row-height" }, pt(a));
            }
            if f.cant_split {
                rp.push_str(" fo:keep-together=\"always\"");
            }
            if f.mark.as_ref().is_some_and(|m| super::deletions::of_row(f).is_some_and(|x| x.kind == m.kind)) {
                rp.push_str(" loext:text-changes-only=\"false\"");
            }
            rp.push_str(&f.word.attr());
            let hidden = if f.word.on("w:hidden") { " table:visibility=\"collapse\"" } else { "" };
            if rp.is_empty() {
                let _ = write!(o, "<table:table-row{hidden}>");
            } else {
                let r = self.pool().set("table-row", "TF", None, "", &format!("<style:table-row-properties{rp}/>"));
                let _ = write!(o, "<table:table-row table:style-name=\"{r}\"{hidden}>");
            }
            let mut used = 0usize;
            for (j, c) in f.cells.iter().enumerate() {
                let span = (c.span.max(1) as usize).min(ncols.saturating_sub(used).max(1));
                used += span;
                if c.vmerge == VMerge::Continue {
                    empty_cells("covered-table-cell", span, o);
                    continue;
                }
                let mut a = String::new();
                if span > 1 {
                    let _ = write!(a, " table:number-columns-spanned=\"{span}\"");
                }
                if c.vmerge == VMerge::Start {
                    let col = pos[i][j];
                    let mut rows = 1;
                    while let Some(next) = t.rows.get(i + rows) {
                        let continues = pos[i + rows].iter().position(|p| *p == col).is_some_and(|k| next.cells[k].vmerge == VMerge::Continue);
                        if !continues {
                            break;
                        }
                        rows += 1;
                    }
                    if rows > 1 {
                        let _ = write!(a, " table:number-rows-spanned=\"{rows}\"");
                    }
                }
                let mut cp = String::new();
                if let Some(f) = &c.background {
                    let _ = write!(cp, " fo:background-color=\"#{f}\"");
                }
                cp.push_str(&cell_look(c));
                if !c.borders.iter().any(|b| matches!(b, Some(Some(_)))) {
                    if !c.borders.iter().any(|b| b.is_some()) {
                        cp.push_str(" fo:border=\"none\"");
                    }
                }
                if let Some(r) = c.fill {
                    let _ = write!(cp, " fo:padding-top=\"{}\" fo:padding-bottom=\"{}\" fo:padding-left=\"{}\" fo:padding-right=\"{}\"", pt(r[0]), pt(r[1]), pt(r[2]), pt(r[3]));
                }
                if let Some(v) = c.valign {
                    let v = match v {
                        CellVAlign::Top => "top",
                        CellVAlign::Center => "middle",
                        CellVAlign::Bottom => "bottom",
                    };
                    let _ = write!(cp, " style:vertical-align=\"{v}\"");
                }
                c.kept.put(super::kept::CELL, &mut cp);
                let locked = super::kept::take(&mut cp, "table:protected").map_or("", |_| " table:protected=\"true\"");
                let behind = self.behind(&mut cp, None);
                cp.push_str(&c.word.attr());
                let mut own = cell_text(c);
                c.value.put(super::kept::VALUE, &mut own);
                super::kept::take(&mut own, "ro:text");
                let own_format = super::kept::take(&mut own, "ro:format").and_then(|f| self.pool().number(&ooxml::xml::unescape(f.as_bytes())));
                let format = cell_formula(&c.blocks).and_then(|(f, ..)| number_picture(&f)).and_then(|code| self.pool().number(&code)).or(own_format).map(|n| format!(" style:data-style-name=\"{n}\"")).unwrap_or_default();
                let st = self.pool().set("table-cell", "TCel", None, &format, &format!("<style:table-cell-properties{cp}>{behind}</style:table-cell-properties>"));
                let value = match cell_formula(&c.blocks).and_then(|(f, t, l)| Some((ooxml::word_fields::word_to_lo(&f, i, pos[i][j], t_rows, ncols)?, t, l))) {
                    Some((f, t, language)) => {
                        // `1.650` is a thousand and more in Spanish.
                        let decimal = ooxml::word_fields::decimal_of(language.or(self.d.default_rp.lang.as_deref()).unwrap_or_default());
                        let n = ooxml::word_fields::parse_number_in(&t, decimal).unwrap_or(0.);
                        format!(" office:value-type=\"float\" office:value=\"{n}\" table:formula=\"ooow:{}\"", xml_escape(&f))
                    }
                    None if !own.is_empty() => own,
                    None => " office:value-type=\"string\"".into(),
                };
                let _ = write!(o, "<table:table-cell table:style-name=\"{st}\"{value}{locked}{a}>");
                let mut b = String::new();
                self.in_cell += 1;
                self.blocks(&c.blocks, &mut b);
                self.in_cell -= 1;
                // The next cell does not begin with the break that ends this one, which stays here.
                if self.brk.take() == Some(Break::Page) {
                    // If it is of the last paragraph: the others are said by the one after them.
                    let last = |k: &usize| !b[*k..].contains("<text:p") && !b[*k..].contains("<text:h ");
                    if let Some(k) = b.rfind(" ro:ends=\"page\"").filter(last) {
                        b.replace_range(k..k + 15, " ro:ends=\"cell\"");
                    }
                }
                if b.is_empty() {
                    b.push_str("<text:p/>");
                }
                o.push_str(&b);
                o.push_str("</table:table-cell>");
                empty_cells("covered-table-cell", span - 1, o);
            }
            empty_cells("table-cell", ncols.saturating_sub(used), o);
            o.push_str("</table:table-row>");
            if i + 1 == header && header < t.rows.len() {
                o.push_str("</table:table-header-rows>");
            }
        }
        o.push_str("</table:table>");
    }
}

/// Properties and attributes that say where something goes.
pub(super) fn placement(anchor: Option<&Anchor>) -> (String, String) {
    match anchor {
        None => ("style:vertical-pos=\"top\" style:vertical-rel=\"baseline\"".to_string(), " text:anchor-type=\"as-char\"".to_string()),
        Some(a) => {
            let wrap = match a.fitting {
                Wrap::Square => match a.side {
                    WrapSide::Both => "style:wrap=\"parallel\" style:number-wrapped-paragraphs=\"no-limit\"",
                    WrapSide::Left => "style:wrap=\"left\" style:number-wrapped-paragraphs=\"no-limit\"",
                    WrapSide::Right => "style:wrap=\"right\" style:number-wrapped-paragraphs=\"no-limit\"",
                    WrapSide::Largest => "style:wrap=\"dynamic\" style:number-wrapped-paragraphs=\"no-limit\"",
                },
                Wrap::TopAndBottom => "style:wrap=\"none\"",
                Wrap::Behind => "style:wrap=\"run-through\" style:run-through=\"background\"",
                Wrap::InFront => "style:wrap=\"run-through\" style:run-through=\"foreground\"",
            };
            let followed = match a.contour.as_ref().filter(|_| a.fitting == Wrap::Square) {
                Some(c) if c.through => " style:wrap-contour=\"true\" style:wrap-contour-mode=\"full\"",
                Some(_) => " style:wrap-contour=\"true\" style:wrap-contour-mode=\"outside\"",
                None => "",
            };
            // What is inside goes to the other side in the even pages.
            let turns = matches!(a.rel_h, RelH::Inside | RelH::Outside);
            let hpos = match a.h_align {
                Some(HAlign::Left) if turns => "inside",
                Some(HAlign::Left) => "left",
                Some(HAlign::Center) => "center",
                Some(HAlign::Right) if turns => "outside",
                Some(HAlign::Right) => "right",
                None if turns => "from-inside",
                None => "from-left",
            };
            let hrel = match a.rel_h {
                RelH::Page => "page",
                RelH::Margin => "page-content",
                RelH::Column => "paragraph",
                RelH::Character => "char",
                RelH::StartMargin | RelH::Inside => "page-start-margin",
                RelH::EndMargin | RelH::Outside => "page-end-margin",
            };
            let vpos = match a.v_align {
                Some(VAlign::Top) => "top",
                Some(VAlign::Center) => "middle",
                Some(VAlign::Bottom) => "bottom",
                None => "from-top",
            };
            let vrel = match a.rel_v {
                RelV::Page => "page",
                RelV::Margin => "page-content",
                RelV::Paragraph => "paragraph",
                RelV::Line => "line",
                RelV::TopMargin => "page-content-top",
                RelV::BottomMargin => "page-content-bottom",
            };
            // As LibreOffice says those that OpenDocument does not have.
            let own = if matches!(a.rel_v, RelV::TopMargin | RelV::BottomMargin) { "loext" } else { "style" };
            let m = a.margin.map(pt);
            let m = format!(" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\"", m[0], m[1], m[2], m[3]);
            let anchor_type = if a.rel_h == RelH::Character || a.rel_v == RelV::Line { "char" } else { "paragraph" };
            (
                format!("{wrap}{followed} style:vertical-pos=\"{vpos}\" {own}:vertical-rel=\"{vrel}\" style:horizontal-pos=\"{hpos}\" style:horizontal-rel=\"{hrel}\"{m}"),
                format!(" text:anchor-type=\"{anchor_type}\" svg:x=\"{}\" svg:y=\"{}\"", pt(a.x), pt(a.y)),
            )
        }
    }
}
/// Those of `placement`, for something that may be higher or lower in its line. As in a DOCX, that
/// is in half points.
pub(super) fn placed(anchor: Option<&Anchor>, rise: f32, height: f32) -> (String, String) {
    let (mut props, mut attrs) = placement(anchor);
    let rise = (rise * 2.).round() / 2.;
    if anchor.is_none() && rise != 0. {
        props = props.replace("\"top\"", "\"from-top\"");
        let _ = write!(attrs, " svg:y=\"{}\"", pt(-rise - height));
    }
    (props, attrs)
}
/// The style of a picture that is cropped, turned, flipped or with a line, as LibreOffice has it in
/// a text; nothing if it is more than that.
pub(super) fn figure_look(f: &Figure, media: &[(String, Vec<u8>)]) -> Option<String> {
    let (im, more, _) = shapes::plain_picture(f, media)?;
    Some(placement(im.anchor.as_ref()).0 + &picture_look(&im) + &more)
}
/// A frame without fill. Unless it is said to be transparent, LibreOffice paints it as the page and
/// it covers what is behind.
pub(super) const CLEAR: &str = " fo:background-color=\"transparent\" style:background-transparency=\"100%\" draw:fill=\"none\"";
/// How a text box is, besides where.
fn frame_look(c: &TextBox, line: Option<&Border>) -> String {
    let [top, right, bottom, left] = c.padding.map(pt);
    let mut extra = if [&right, &bottom, &left].iter().all(|v| **v == top) { format!(" fo:padding=\"{top}\"") } else { format!(" fo:padding-top=\"{top}\" fo:padding-right=\"{right}\" fo:padding-bottom=\"{bottom}\" fo:padding-left=\"{left}\"") };
    match &c.background {
        Some(f) => {
            let _ = write!(extra, " fo:background-color=\"#{f}\" draw:fill=\"solid\" draw:fill-color=\"#{f}\"");
        }
        None => extra.push_str(CLEAR),
    }
    match line {
        Some(b) => {
            let _ = write!(extra, " fo:border=\"{}\"", border(b));
        }
        None => extra.push_str(" fo:border=\"none\""),
    }
    extra
}
fn picture_look(im: &Image) -> String {
    if im.washout { " draw:color-mode=\"watermark\"".to_string() } else { im.look.odf() }
}
/// The attributes of its style, for one that comes back from a DOCX.
pub(super) fn box_look(c: &TextBox) -> String {
    let border = c.border.clone().map(|b| Border { style: BorderStyle::Simple, ..b });
    placed(c.anchor.as_ref(), c.rise, c.height).0 + &frame_look(c, border.as_ref())
}
pub(super) fn image_look(im: &Image) -> String {
    placed(im.anchor.as_ref(), im.rise, im.height).0 + &picture_look(im)
}
/// The borders of a cell and where its text goes.
pub(super) fn cell_look(c: &Cell) -> String {
    let mut o = borders(&c.borders, c.fill.is_none());
    o.push_str(match c.turn {
        0 => "",
        1 => " style:writing-mode=\"tb-rl\"",
        // Not in ODF 1.3: LibreOffice reads the second one.
        _ => " loext:writing-mode=\"bt-lr\"",
    });
    word_kept::cell_to_odf(&c.word, &mut o);
    o
}
/// The text of a cell, as an attribute.
pub(super) fn cell_text(c: &Cell) -> String {
    let t: Vec<String> = c.blocks.iter().map(|b| if let Block::P(p) = b { p.text() } else { "-".into() }).collect();
    format!(" ro:text=\"{}\"", xml_escape(&t.join(" ")))
}
/// The attributes of `style:table-properties` that do not depend on its rows.
pub(super) fn table_attrs(t: &Table) -> String {
    let total: f32 = t.columns.iter().sum();
    let width = t.width.unwrap_or(total).max(1.);
    let align = match t.align {
        Some(Align::Center) => "center",
        Some(Align::Right) => "right",
        _ => "left",
    };
    // In its frame, the share of the text would be that of the frame.
    let percent = t.percent.filter(|_| t.float.is_none());
    let mut props = format!("{} style:width=\"{}\" table:align=\"{align}\"", percent.map(|p| format!(" style:rel-width=\"{}%\"", p.round().max(1.))).unwrap_or_default(), pt(width));
    for (k, v) in ["top", "bottom"].iter().zip(t.space) {
        if v > 0. {
            let _ = write!(props, " fo:margin-{k}=\"{}\"", pt(v));
        }
    }
    if let Some(s) = t.indent {
        let _ = write!(props, " fo:margin-left=\"{}\"", pt(s));
    }
    if let Some(f) = &t.background {
        let _ = write!(props, " fo:background-color=\"#{f}\"");
    }
    if t.numbers {
        props.push_str(" ro:numbers=\"true\"");
    }
    if let Some(s) = t.cell_spacing {
        let _ = write!(props, " ro:cell-spacing=\"{}\"", pt(s));
    }
    if t.rtl {
        props.push_str(" style:writing-mode=\"rl-tb\"");
    }
    // As in Word, two cells share the line between them; without saying it each one has its own, and
    // the rows are that much higher.
    props.push_str(if t.cell_spacing.is_some_and(|s| s > 0.) { " table:border-model=\"separating\"" } else { " table:border-model=\"collapsing\"" });
    props
}

const CAP_STYLE: &str = " style:style-name=\"";
/// The attributes of `style:text-properties` for these letters.
pub(super) fn letter_attrs(c: &PropC) -> String {
    let mut o = String::new();
    if let Some(f) = &c.font {
        let _ = write!(o, " style:font-name=\"{}\"", xml_escape(f));
    }
    if let Some(f) = &c.font_east_asia {
        let _ = write!(o, " style:font-name-asian=\"{}\"", xml_escape(f));
    }
    if let Some(f) = &c.font_complex {
        let _ = write!(o, " style:font-name-complex=\"{}\"", xml_escape(f));
    }
    if let Some(t) = c.size {
        let t = pt(t);
        let _ = write!(o, " fo:font-size=\"{t}\" style:font-size-asian=\"{t}\"");
    }
    if let Some(t) = c.size_complex.or(c.size) {
        let _ = write!(o, " style:font-size-complex=\"{}\"", pt(t));
    }
    let weight = |b: bool| if b { "bold" } else { "normal" };
    if let Some(b) = c.bold {
        let v = weight(b);
        let _ = write!(o, " fo:font-weight=\"{v}\" style:font-weight-asian=\"{v}\"");
    }
    if let Some(b) = c.bold_complex.or(c.bold) {
        let _ = write!(o, " style:font-weight-complex=\"{}\"", weight(b));
    }
    let slant = |b: bool| if b { "italic" } else { "normal" };
    if let Some(b) = c.italic {
        let v = slant(b);
        let _ = write!(o, " fo:font-style=\"{v}\" style:font-style-asian=\"{v}\"");
    }
    if let Some(b) = c.italic_complex.or(c.italic) {
        let _ = write!(o, " style:font-style-complex=\"{}\"", slant(b));
    }
    if let Some(l) = &c.lang_complex {
        let (a, b) = l.split_once('-').unwrap_or((l, ""));
        let _ = write!(o, " style:language-complex=\"{}\"", xml_escape(a));
        if !b.is_empty() {
            let _ = write!(o, " style:country-complex=\"{}\"", xml_escape(b));
        }
    }
    super::looks::underline_odf(c, &mut o);
    super::looks::to_odf(c, &mut o);
    match c.strike {
        Some(0) => o.push_str(" style:text-line-through-style=\"none\""),
        Some(2) => o.push_str(" style:text-line-through-style=\"solid\" style:text-line-through-type=\"double\""),
        Some(_) => o.push_str(" style:text-line-through-style=\"solid\""),
        None => {}
    }
    let raise = c.raise.filter(|r| *r != 0. && !matches!(c.vertical, Some(Vert::Super | Vert::Sub)));
    match c.vertical {
        _ if raise.is_some() => {
            let p = raise.unwrap_or(0.) / c.size.unwrap_or(11.).max(1.) * 100.;
            let _ = write!(o, " style:text-position=\"{}% 100%\"", p.round().clamp(-100., 100.));
        }
        Some(Vert::Super) => o.push_str(" style:text-position=\"super 58%\""),
        Some(Vert::Sub) => o.push_str(" style:text-position=\"sub 58%\""),
        Some(Vert::Normal) => o.push_str(" style:text-position=\"0% 100%\""),
        None if c.raise.is_some() => o.push_str(" style:text-position=\"0% 100%\""),
        None => {}
    }
    match c.color.as_deref() {
        Some("auto") => o.push_str(" style:use-window-font-color=\"true\""),
        Some(x) => {
            let _ = write!(o, " fo:color=\"#{x}\"");
        }
        None => {}
    }
    match c.highlight.as_deref() {
        Some("transparent") => o.push_str(" fo:background-color=\"transparent\""),
        Some(x) => {
            let _ = write!(o, " fo:background-color=\"#{x}\"");
        }
        None => {}
    }
    if let Some(v) = c.small_caps {
        let _ = write!(o, " fo:font-variant=\"{}\"", if v { "small-caps" } else { "normal" });
    }
    // LibreOffice keeps both in one property and the last one wins: no capitals would undo the small ones.
    if let Some(v) = c.caps.filter(|v| *v || c.small_caps != Some(true)) {
        let _ = write!(o, " fo:text-transform=\"{}\"", if v { "uppercase" } else { "none" });
    }
    if c.hidden == Some(true) {
        o.push_str(" text:display=\"none\"");
    }
    if let Some(v) = c.char_spacing {
        let _ = write!(o, " fo:letter-spacing=\"{}\"", if v == 0. { "normal".into() } else { pt(v) });
    }
    if let Some(v) = c.kern {
        let _ = write!(o, " style:letter-kerning=\"{v}\"");
    }
    if let Some(v) = c.scale {
        let _ = write!(o, " style:text-scale=\"{v}%\"");
    }
    if let Some(l) = &c.lang {
        let l = if l == "x-none" { NOT_CHECKED } else { l };
        let (a, b) = l.split_once('-').unwrap_or((l, if l == NOT_CHECKED { "none" } else { "" }));
        if let Some(l) = crate::slides::language::Lang::new(l).filter(|_| b.contains('-')) {
            o.push_str(&l.odf());
        } else {
            let _ = write!(o, " fo:language=\"{}\"", xml_escape(a));
        }
        if !b.is_empty() && !b.contains('-') {
            let _ = write!(o, " fo:country=\"{}\"", xml_escape(b));
        }
    }
    if let Some(v) = c.shape_outline {
        let _ = write!(o, " style:text-outline=\"{v}\"");
    }
    if let Some(v) = c.shadow {
        let _ = write!(o, " fo:text-shadow=\"{}\"", if v { "1pt 1pt" } else { "none" });
    }
    super::letter_features::to_odf(&mut o, c);
    word_kept::letters_to_odf(&c.word, &mut o);
    o
}
/// From the edge of the paper to a header or a footer, where nothing says it: half the margin, or that of Word.
pub(super) fn usual_edge(margin: f32) -> f32 {
    (margin / 2.).min(35.4)
}
/// Those of `style:paragraph-properties`.
pub(super) fn paragraph_attrs(p: &PropP, page_num: Option<u32>, no_shrink: bool) -> String {
    let mut o = String::new();
    if let Some(a) = p.align {
        let v = match a {
            Align::Left => "start",
            Align::Center => "center",
            Align::Right => "end",
            Align::Just | Align::JustThai => "justify",
            Align::JustAll => "justify\" fo:text-align-last=\"justify",
            Align::JustCenter => "justify\" fo:text-align-last=\"center",
        };
        let _ = write!(o, " fo:text-align=\"{v}\"");
        // LibreOffice looks at the paragraph for how much the spaces may shrink.
        if matches!(a, Align::Just | Align::JustThai | Align::JustAll | Align::JustCenter) && !no_shrink && p.word_spaces.is_none() {
            o.push_str(" loext:word-spacing-minimum=\"75%\" loext:word-spacing-maximum=\"133%\"");
        }
    }
    for (k, v) in ["-minimum", "", "-maximum"].iter().zip(p.word_spaces.unwrap_or_default()).filter(|x| x.1 > 0) {
        let _ = write!(o, " loext:word-spacing{k}=\"{v}%\"");
    }
    for (v, k) in [(p.left, "fo:margin-left"), (p.right, "fo:margin-right"), (p.first_line, "fo:text-indent"), (p.before, "fo:margin-top"), (p.after, "fo:margin-bottom")] {
        if let Some(v) = v {
            let _ = write!(o, " {k}=\"{}\"", pt(v));
        }
    }
    match p.line_spacing {
        Some(LineRule::Prop(f)) => {
            let _ = write!(o, " fo:line-height=\"{}%\"", (f * 100.).round() as i64);
        }
        Some(LineRule::Exact(v)) => {
            let _ = write!(o, " fo:line-height=\"{}\"", pt(v));
        }
        Some(LineRule::Added(v, _)) => {
            let _ = write!(o, " style:line-spacing=\"{}\"", pt(v));
        }
        Some(LineRule::AtLeast(v)) => {
            let _ = write!(o, " style:line-height-at-least=\"{}\"", pt(v));
        }
        None => {}
    }
    if let Some(v) = p.keep_next {
        let _ = write!(o, " fo:keep-with-next=\"{}\"", if v { "always" } else { "auto" });
    }
    if let Some(v) = p.keep_lines {
        let _ = write!(o, " fo:keep-together=\"{}\"", if v { "always" } else { "auto" });
    }
    if let Some(v) = p.widow_control {
        let n = if v { 2 } else { 0 };
        let _ = write!(o, " fo:widows=\"{n}\" fo:orphans=\"{n}\"");
    }
    if let Some(v) = p.grid {
        let _ = write!(o, " style:snap-to-layout-grid=\"{v}\"");
    }
    if let Some(v) = p.contextual {
        let _ = write!(o, " style:contextual-spacing=\"{v}\"");
    }
    if let Some(v) = p.page_break_before {
        let _ = write!(o, " fo:break-before=\"{}\"", if v { "page" } else { "auto" });
    }
    if let Some(f) = &p.background {
        let _ = write!(o, " fo:background-color=\"{}{f}\"", if f == "transparent" { "" } else { "#" });
    }
    if let Some(v) = p.box_shadow {
        o.push_str(if v { " style:shadow=\"#808080 3pt 3pt\"" } else { " style:shadow=\"none\"" });
    }
    // LibreOffice only knows how to give each paragraph a box of its own.
    match &p.between {
        Some(Some(b)) => {
            let _ = write!(o, " style:join-border=\"false\" ro:border-between=\"{}\" ro:padding-between=\"{}\"", border(b), pt(b.space));
        }
        Some(None) => o.push_str(" style:join-border=\"true\""),
        None => {}
    }
    if let Some(b) = &p.borders {
        let seen = b.clone().map(|b| b.map(|b| b.filter(|b| !super::typography::unseen(b, p.background.as_deref()))));
        o.push_str(&borders(&seen, true));
        for (b, k) in b.iter().zip(["top", "bottom", "left", "right"]) {
            if let Some(Some(b)) = b.as_ref().map(|b| b.as_ref().filter(|b| super::typography::unseen(b, p.background.as_deref()))) {
                let _ = write!(o, " fo:padding-{k}=\"{}\"", pt(b.space));
            }
        }
    }
    if let Some(v) = p.rtl {
        let _ = write!(o, " style:writing-mode=\"{}\"", if v { "rl-tb" } else { "lr-tb" });
    }
    if let Some(n) = page_num {
        let _ = write!(o, " style:page-number=\"{n}\"");
    }
    o.push_str(&super::typography::odt_paragraph_props(p).0);
    word_kept::paragraph_to_odf(&p.word, &mut o);
    o
}
/// Its tab stops and its drop cap.
fn paragraph_children(p: &PropP) -> String {
    let mut children = String::new();
    if let Some(t) = &p.tabs {
        children.push_str("<style:tab-stops>");
        for x in t {
            let kind = match x.kind {
                TabKind::Left => "left",
                TabKind::Center => "center",
                TabKind::Right => "right",
                TabKind::Decimal => "char",
                TabKind::Clear => continue,
            };
            let _ = write!(children, "<style:tab-stop style:position=\"{}\" style:type=\"{kind}\"", pt(x.pos));
            if x.kind == TabKind::Decimal {
                let _ = write!(children, " style:char=\"{}\"", xml_escape(x.sign.unwrap_or(',').encode_utf8(&mut [0; 4])));
            }
            if let Some(r) = x.fill {
                let style = match r {
                    '.' | '·' => "dotted",
                    '-' => "dash",
                    _ => "solid",
                };
                let _ = write!(children, " style:leader-style=\"{style}\" style:leader-text=\"{}\"", xml_escape(&r.to_string()));
            }
            children.push_str("/>");
        }
        children.push_str("</style:tab-stops>");
    }
    children.push_str(&super::typography::odt_paragraph_props(p).1);
    children
}

/// If the field that comes next has the path of the file.
fn with_path(before: &[Ins]) -> bool {
    matches!(before.last(), Some(Ins::FormStart(f)) if matches!(&f.kind, FormKind::Field(i) if super::docx_read::with_path(i)))
}

/// The formula of a cell, the text of its result and its language, if the cell is one.
fn cell_formula(b: &[Block]) -> Option<(String, String, Option<&str>)> {
    let Some(Block::P(p)) = b.first() else { return None };
    p.ins.iter().find_map(|i| match i {
        Ins::Field { field: Field::Formula(f), text, pc } => Some((f.clone(), text.clone(), pc.lang.as_deref())),
        _ => None,
    })
}

/// Cells with nothing, or covered by others. More than Word has in a table go together: a row with
/// thousands would have them written in all the others.
fn empty_cells(tag: &str, n: usize, o: &mut String) {
    let (times, more) = if n > 64 { (1, format!(" table:number-columns-repeated=\"{n}\"")) } else { (n, String::new()) };
    for _ in 0..times {
        let _ = write!(o, "<table:{tag}{more}");
        o.push_str(if tag == "table-cell" { " office:value-type=\"string\"><text:p/></table:table-cell>" } else { "/>" });
    }
}
/// The code in the `\\#` switch of a formula.
fn number_picture(f: &str) -> Option<String> {
    let w = ooxml::word_fields::words(f);
    let code = w.iter().position(|x| x == "\\#").and_then(|i| w.get(i + 1))?;
    (!code.is_empty() && code.len() <= 200).then(|| ooxml::word_fields::us_picture(&code.replace('\'', "\"")))
}

/// Comments: paragraphs only.
fn flatten(b: &[Block], o: &mut Vec<Block>) {
    for x in b {
        match x {
            Block::P(p) => {
                let mut p = p.clone();
                p.list = None;
                p.ins.retain(|i| matches!(i, Ins::Text { .. } | Ins::Tab { .. } | Ins::Break(Break::Line, _) | Ins::LinkStart(_) | Ins::LinkEnd));
                o.push(Block::P(p));
            }
            Block::T(t) => t.rows.iter().flat_map(|f| &f.cells).for_each(|c| flatten(&c.blocks, o)),
            Block::Index(x) => {
                flatten(&x.title, o);
                flatten(&x.blocks, o);
            }
            Block::Open(_) | Block::Close(_) => {}
        }
    }
}

/// With a gap for all of them the columns are alike: those that are not say theirs one by one.
fn column_gap(p: &Page) -> String {
    if p.col_widths.len() > 1 {
        return String::new();
    }
    format!(" fo:column-gap=\"{}\"", pt(p.column_gap))
}
pub(crate) fn roman(mut n: u32) -> String {
    let mut o = String::new();
    for (v, s) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v {
            o.push_str(s);
            n -= v;
        }
    }
    o
}

/// Text with spaces as ODF reads them: repeated and leading ones go in `text:s`.
fn text(o: &mut String, t: &str, spacing: &mut bool) {
    let mut spaces = 0usize;
    let release = |o: &mut String, n: &mut usize, spacing: &mut bool| {
        if *n == 0 {
            return;
        }
        let mut k = *n;
        if !*spacing {
            o.push(' ');
            k -= 1;
        }
        if k > 0 {
            if k == 1 {
                o.push_str("<text:s/>");
            } else {
                let _ = write!(o, "<text:s text:c=\"{k}\"/>");
            }
            *spacing = false;
        } else {
            *spacing = true;
        }
        *n = 0;
    };
    for c in t.chars() {
        match c {
            ' ' => spaces += 1,
            '\t' => {
                release(o, &mut spaces, spacing);
                o.push_str("<text:tab/>");
                *spacing = false;
            }
            '\n' => {
                release(o, &mut spaces, spacing);
                o.push_str("<text:line-break/>");
                *spacing = false;
            }
            '\r' => {}
            c => {
                release(o, &mut spaces, spacing);
                match c {
                    '&' => o.push_str("&amp;"),
                    '<' => o.push_str("&lt;"),
                    '>' => o.push_str("&gt;"),
                    c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
                    c => o.push(c),
                }
                *spacing = false;
            }
        }
    }
    release(o, &mut spaces, spacing);
}

/// With `fill`, the spacing of each border goes as padding on that side.
fn borders(b: &Borders, fill: bool) -> String {
    let mut o = String::new();
    for (i, (k, pad)) in [("fo:border-top", "fo:padding-top"), ("fo:border-bottom", "fo:padding-bottom"), ("fo:border-left", "fo:padding-left"), ("fo:border-right", "fo:padding-right")].iter().enumerate() {
        match &b[i] {
            Some(Some(x)) => {
                let _ = write!(o, " {k}=\"{}\"{}", border(x), super::borders::beside(x, &k[9..], "style"));
                if fill && x.space > 0. {
                    let _ = write!(o, " {pad}=\"{}\"", pt(x.space));
                }
            }
            Some(None) => {
                let _ = write!(o, " {k}=\"none\"");
            }
            None => {}
        }
    }
    o
}
pub(super) fn border(x: &Border) -> String {
    let e = match x.style {
        BorderStyle::Simple => "solid",
        BorderStyle::Double => "double",
        BorderStyle::Points => "dotted",
        BorderStyle::Dashed => "dashed",
        BorderStyle::Other(n) => super::borders::odf(n),
    };
    format!("{} {e} #{}", pt(x.whole()), x.color)
}

fn link_attrs(l: &Link) -> String {
    let mut o = format!("xlink:href=\"{}\"", xml_escape(&crate::slides::links::text_href(&l.to)));
    if let Some(w) = &l.window {
        let _ = write!(o, " office:target-frame-name=\"{}\" xlink:show=\"{}\"", xml_escape(w), if w == "_blank" { "new" } else { "replace" });
    }
    if let Some(t) = &l.tip {
        let _ = write!(o, " office:title=\"{}\"", xml_escape(t));
    }
    o
}
