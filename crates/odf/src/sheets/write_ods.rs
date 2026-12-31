//! XLSX to ODS.
//!
//! Each sheet is read as a stream; what comes after `sheetData` (merged cells, links, conditional
//! formatting, validations…) is read first as a small tree, because in ODF it goes inside the cells.
use crate::theme_color::{as_elements, said, without};
use ooxml::theme::picked::from_sml;
use ooxml::light_sort::LightSort as _;
use super::numbers::Class;
use super::excel_kept;
use super::{civil, col_letters, short, xml_escape, escaped, formulas, numbers, push_num};
use crate::{Converted, ConvResult};
use ooxml::format::Format;
use ooxml::theme::{tint, Color, Theme};
use ooxml::xml::{Ev, Reader, Node};
use ooxml::Package;
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Write};
use std::sync::Arc;

mod cell_styles;
pub(crate) use cell_styles::encode as style_id;
mod merged_edges;
mod pivots;

const MAX_COLS: u32 = 16_384;
const MAX_ROWS: u32 = 1_048_576;
const MAX_WARNINGS: usize = 40;
/// The text of a big sheet is read, and written, this much at a time.
const PIECE: usize = 1 << 20;
const MAX_AROUND: usize = 512 << 20;
/// Runs of the rich texts of a workbook.
const MAX_RUNS: usize = 8_000_000;
/// The shared texts, one after another, and where each one ends.
#[derive(Default)]
struct Texts {
    arena: String,
    end: Vec<usize>,
}
impl Texts {
    fn get(&self, i: usize) -> Option<&str> {
        let begin = i.checked_sub(1).map_or(Some(&0), |i| self.end.get(i))?;
        self.arena.get(*begin..*self.end.get(i)?)
    }
}
/// Bytes of the texts of a workbook.
const MAX_TEXTS: usize = 1 << 30;


const PALETTE: [Color; 64] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF,
    0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366,
    0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080,
    0x0000FF, 0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00,
    0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399, 0x333333,
];

/// The pictures of the objects of a book, each read once.
struct Previews(ooxml::shared_parts::SharedParts);
impl Default for Previews {
    fn default() -> Self {
        Previews(ooxml::shared_parts::SharedParts::new(1 << 30))
    }
}

pub fn convert(b: &[u8]) -> ConvResult {
    crate::allowance::whole(|| convert_inside(b))
}
fn convert_inside(b: &[u8]) -> ConvResult {
    let mut q = Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let mut x = Xlsx { chart_budget: crate::chart::Budget::of_office(), ..Default::default() };
    x.read(&mut q).map_err(|e| e.to_string())?;
    x.data = crate::text::properties::Data::of_package(&mut q);
    x.write()
}

#[derive(Default, Clone)]
struct Font {
    name: Option<String>,
    size: Option<f64>,
    bold: bool,
    italic: bool,
    underline: Option<&'static str>,
    strike: bool,
    color: Option<Color>,
    position: Option<&'static str>,
    outline: bool,
    shadow: bool,
    /// What only Excel says of its name (`excel_kept::font`).
    own: String,
}

/// What is needed from each `xf`.
#[derive(Default, Clone)]
struct Xf {
    format: u32,
    font: usize,
    fill: usize,
    border: usize,
    align: Option<Node>,
    protect: Option<Node>,
    /// Its named style (`xfId`).
    style: u32,
    /// The one its cells have without the look of their table (see `spreadsheet::for_ods`).
    plain: Option<usize>,
    /// What LibreOffice said and Excel does not.
    kept: super::cell_kept::Looks,
    /// Its cells are seen as a checkbox.
    checkbox: bool,
    /// What is typed in them is text.
    quoted: bool,
}

/// How a format of an XLSX with that font, border, alignment and protection is written in an ODS.
pub(super) fn looks_of(font: &str, border: Option<&str>, inside: &str) -> [String; 3] {
    let read = |s: &str| Node::read(s.as_bytes()).ok();
    let x = Xlsx::default();
    let more = read(&format!("<xf>{inside}</xf>")).unwrap_or_default();
    let (c, p) = x.cell_props(None, border.and_then(read).as_ref(), more.child("alignment"), more.child("protection"));
    [c, p, read(font).map(|f| Xlsx::text_props(&x.font(&f), None)).unwrap_or_default()].map(without)
}

/// How the page of a sheet is written, and its header and its footer if it has them (`page_kept`).
pub(super) fn page_looks(w: &Node, fit: bool) -> [String; 3] {
    let m = w.child("pageMargins");
    let inches = |k: &str, d: f64| m.and_then(|m| m.num::<f64>(k)).filter(|v| (0.0..10.).contains(v)).unwrap_or(d) * 72.;
    let (left, right, up, bottom, header, footer) = (inches("left", 0.7), inches("right", 0.7), inches("top", 0.75), inches("bottom", 0.75), inches("header", 0.3), inches("footer", 0.3));
    let texts = super::header_footer::Texts::read(w.child("headerFooter"));
    let p = w.child("pageSetup");
    let (an, al) = p.map_or_else(ooxml::paper::usual_size, |p| ooxml::paper::of_sheet(|k| p.attr(k)));
    let landscape = an > al;
    let (an, al) = (an as f64, al as f64);
    let mut props = format!(
        " fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\"",
        cm(an),
        cm(al),
        if landscape { "landscape" } else { "portrait" },
        // Without a header the margin goes to the sheet itself.
        cm(if texts.any(0) { header } else { up }),
        cm(if texts.any(1) { footer } else { bottom }),
        cm(left),
        cm(right)
    );
    if fit {
        let k = |s: &str| p.and_then(|p| p.num::<u32>(s)).unwrap_or(1);
        props.push_str(&format!(" style:scale-to-X=\"{}\" style:scale-to-Y=\"{}\"", k("fitToWidth"), k("fitToHeight")));
    } else if let Some(e) = p.and_then(|p| p.num::<u32>("scale")).filter(|e| *e != 100) {
        props.push_str(&format!(" style:scale-to=\"{}%\"", e.clamp(10, 400)));
    }
    if p.and_then(|p| p.attr("pageOrder")) == Some("overThenDown") {
        props.push_str(" style:print-page-order=\"ltr\"");
    }
    let po = w.child("printOptions");
    let si = |k: &str| po.and_then(|p| p.attr(k)).is_some_and(|x| x == "1" || x == "true");
    let without = p.and_then(|p| p.attr("ro:without")).unwrap_or("");
    let mut print: Vec<&str> = super::print_options::SEEN.iter().filter(|k| !without.split(' ').any(|x| x == k.1)).map(|k| k.0).collect();
    let (notes, more) = super::print_options::odf(p);
    if notes {
        print.insert(0, "annotations");
    }
    props.push_str(&more);
    if si("gridLines") {
        print.push("grid");
    }
    if si("headings") {
        print.push("headers");
    }
    props.push_str(&format!(" style:print=\"{}\"", print.join(" ")));
    match (si("horizontalCentered"), si("verticalCentered")) {
        (true, true) => props.push_str(" style:table-centering=\"both\""),
        (true, false) => props.push_str(" style:table-centering=\"horizontal\""),
        (false, true) => props.push_str(" style:table-centering=\"vertical\""),
        _ => {}
    }
    props.push_str(" style:writing-mode=\"lr-tb\"");
    // What is said of a header that is not there yet.
    for (k, (name, now, margin)) in [("header", header, up), ("footer", footer, bottom)].into_iter().enumerate() {
        if !texts.any(k) && (now - margin.min(super::header_footer::USUAL_EDGE)).abs() > 0.05 {
            props.push_str(&format!(" ro:{name}=\"{}\"", cm(now)));
        }
    }
    props.push_str(texts.different());
    // The height goes from the margin of the header to that of the sheet.
    let zone = |k: usize, height: f64| {
        if !texts.any(k) {
            // What LibreOffice gives to the one that is put there later, or it would take two centimeters at each side.
            return format!(" fo:min-height=\"0.75cm\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" {}=\"0.25cm\"", ["fo:margin-bottom", "fo:margin-top"][k]);
        }
        let height = height.max(0.);
        format!(" fo:min-height=\"{}\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" {}=\"{}\"", cm(height), ["fo:margin-bottom", "fo:margin-top"][k], cm((height * 0.25).min(18.)))
    };
    let (header, footer) = (zone(0, up - header), zone(1, bottom - footer));
    [props, header, footer]
}

/// The page style of some sheets.
struct PageStyle {
    /// What makes it another one.
    key: String,
    name: String,
    display: String,
    usage: Option<&'static str>,
    layout: String,
    master: String,
}

/// The sheets written: compressed as they are made, the text of a big one takes many times what it does.
struct Tables(ooxml::Packer);
impl Default for Tables {
    fn default() -> Self {
        Tables(ooxml::Packer::new(1))
    }
}
#[derive(Default)]
struct Xlsx {
    /// The looks of the default style and of the named ones.
    base_looks: Vec<[String; 3]>,
    with_general: bool,
    /// Attributes of `office:spreadsheet` when the structure is protected.
    structure: Option<String>,
    /// What only Excel says of the workbook, and its styles of table: as an attribute, and their names.
    own: crate::slides::ppt_kept::Own,
    own_styles: String,
    own_tables: Vec<String>,
    read_only: bool,
    /// Named cell styles.
    named: cell_styles::NamedStyles,
    theme: Theme,
    /// The workbook has one of its own.
    themed: bool,
    /// What the shapes drawn from now on look like.
    new_shapes: Option<crate::slides::NewShapes>,
    palette: Vec<Color>,
    f1904: bool,
    /// Computed by hand; and `table:iteration`, if it is not the usual one.
    manual: bool,
    iteration: String,
    /// Attributes of the settings of the calculation.
    settings: String,
    /// What is not seen in the view, as items of its settings.
    hides: String,
    formats: HashMap<u32, String>,
    /// The data styles of those that a code does not say.
    whole: HashMap<u32, String>,
    fonts: Vec<Font>,
    /// Pixels of a digit of the usual letter.
    digit: f64,
    fills: Vec<Option<Color>>,
    /// Those that are not of one colour, as an attribute.
    paints: Vec<Box<str>>,
    /// Looks of the texts of the headers and footers, each one a style.
    header_looks: super::header_footer::Looks,
    /// The data of the document.
    data: crate::text::properties::Data,
    borders: Vec<Node>,
    edges: merged_edges::Edges,
    xfs: Vec<Xf>,
    dxfs: Vec<Node>,
    /// Cell styles already written: `xf` index → whether it was used.
    used: Vec<bool>,
    /// Kind and format of each `xf`, computed when it is used.
    classes: Vec<Option<(Class, Option<Format>, String)>>,
    texts: Texts,
    /// See `Run::left`.
    copies: Option<u64>,
    /// Sheet being written, and the arrays of all of them if any is dynamic.
    current: String,
    /// Formulas that name tables, and how many columns of them may still be written.
    structured: super::tables_kept::Formulas,
    sources: super::sources::Out,
    changes: super::changes::Written,
    table_columns: u32,
    arrays: HashMap<String, super::arrays::Ranges>,
    /// How much of `MAX_LINKS` is taken.
    links_again: std::cell::Cell<usize>,
    /// Rich texts: index → runs (text, text style).
    rich_runs: HashMap<u32, Vec<(String, Option<String>)>>,
    text_styles: HashMap<String, String>,
    auto: String,
    col_styles: HashMap<String, String>,
    row_styles: HashMap<String, String>,
    /// Height and whether it is fixed, of each row style written.
    row_defs: HashMap<String, (Option<f64>, bool)>,
    /// The style of the notes of each height.
    note_styles: HashMap<String, String>,
    /// Height of the rows that say nothing, in points: that of the first sheet. It goes once, in the
    /// default style of the rows.
    row_default: Option<f64>,
    table_styles: HashMap<String, String>,
    written_data: HashMap<u32, String>,
    /// The page style of the sheet before, and what makes it so, without its first number.
    page_before: Option<(String, String)>,
    pages: Vec<PageStyle>,
    tables: Tables,
    /// Other workbooks that the formulas read.
    books: super::books::Targets,
    /// To give other names to the scenarios.
    table_names: crate::names::Names,
    validations: String,
    custom_views: super::custom_views::Written,
    nval: usize,
    names: String,
    bases: String,
    /// How much of `MAX_FILTERS` is taken.
    filters_taken: usize,
    /// The list that an advanced filter hides rows of, in each sheet.
    lists: HashMap<usize, String>,
    /// Pivot tables (`data-pilot-table`).
    pivots: String,
    views: String,
    /// The active sheet is seen with its page breaks.
    breaks: bool,
    active: String,
    sheets: Vec<String>,
    images: Vec<(String, Vec<u8>)>,
    /// Where each picture of the XLSX is in `images`: the same one many times is one file.
    written: HashMap<String, Option<usize>>,
    clearing: render::look::Clearing,
    /// Pictures on the sheets.
    placed: usize,
    /// Which SVG can be read.
    vectors: HashMap<String, bool>,
    /// The pictures of the headers, as they were and as they are written.
    logos: (ooxml::header_pictures::Known, super::logos::Copies),
    /// Chart objects: their folder and their `content.xml`.
    charts: Vec<(String, String, String)>,
    /// Documents inside of the sheets, and what is left to read of them.
    inside: crate::objects::Folders,
    formulas: super::equations::Objects,
    placed_objects: usize,
    /// The name of each picture already written, by what it has.
    known_pictures: HashMap<u128, String>,
    /// Who says the comments with answers, if there is any.
    persons: String,
    /// Those that are inside cells, by their `vm`.
    in_cells: ooxml::cell_pictures::Pictures,
    /// What tells apart those already looked at, by where they are in memory.
    looked_at: HashMap<(usize, usize), u128>,
    /// The pictures of the objects of all the sheets.
    previews: Previews,
    found: crate::objects::Objects,
    warnings: Vec<String>,
    used_dxfs: std::collections::BTreeSet<usize>,
    /// How many shapes have been written.
    shapes: usize,
    gradients: BTreeMap<String, String>,
    drawings: usize,
    /// Sheets with controls.
    controls: usize,
    diagrams: ooxml::smartart::Budget,
    chart_budget: crate::chart::Budget,
    /// The hidden names with the data of the charts, in small letters.
    chart_names: HashMap<String, String>,
}

fn color_of(n: &Node, theme: &Theme, palette: &[Color]) -> Option<Color> {
    let t = n.num::<f64>("tint").unwrap_or(0.);
    if let Some(h) = n.attr("rgb").and_then(ooxml::theme::hex) {
        return Some(tint(h, t));
    }
    if let Some(i) = n.num::<usize>("theme") {
        return theme.by_index(i, t).map(|c| c | from_sml(n).unwrap_or(0));
    }
    match n.num::<usize>("indexed") {
        Some(64) | None => None,
        Some(i) => palette.get(i).copied(),
    }
}

fn hex(c: Color) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}

/// Where something is that begins that far inside of a row or a column: as here and in Excel, no further than its end, that may have been
/// brought nearer since.
fn inside(far: f64, start: impl Fn(u32) -> f64, k: u32) -> f64 {
    if far > 0. { far.min((start(k + 1) - start(k)).max(0.)) } else { far }
}
/// Row, column, and how far inside of them.
type Corner = (u32, u32, f64, f64);
/// The cell of something that begins there, how far inside, and the attribute with its own cell if that
/// is hidden. LibreOffice places what is in a hidden cell as if all the rows before were seen, so it goes
/// at the end of the one before, as it writes it.
fn start_of(p: Corner, left: impl Fn(u32) -> f64, top: impl Fn(u32) -> f64) -> ((u32, u32), (f64, f64), String) {
    let seen = |k: u32, far: f64, start: &dyn Fn(u32) -> f64, most: u32| {
        let at = start(k);
        if start(k + 1) > at {
            return (k, far.min(start(k + 1) - at));
        }
        // The first one that is not before it, and with none before, the first that is seen.
        let first = |reached: &dyn Fn(u32) -> bool| {
            let (mut a, mut z) = (0, most);
            while a < z {
                let m = a + (z - a) / 2;
                if reached(m) { z = m } else { a = m + 1 }
            }
            a
        };
        match first(&|r| start(r) >= at) {
            // With none seen it stays in its own: in the last one, the rest would no longer be all alike.
            0 => (Some(first(&|r| start(r + 1) > at)).filter(|r| *r < most).unwrap_or(k), 0.),
            r => (r - 1, at - start(r - 1)),
        }
    };
    let (row, y) = seen(p.0, p.3, &top, MAX_ROWS);
    let (col, x) = seen(p.1, p.2, &left, MAX_COLS);
    let own = if (row, col) == (p.0, p.1) { String::new() } else { format!(" ro:start=\"{} {} {} {}\"", p.0, p.1, short(p.2), short(p.3)) };
    ((row, col), (x, y), own)
}
/// The cell where something over the cells begins, and the attributes that say its place.
fn over_cells(c: &ooxml::form_controls::Control, sheet: &str, z: usize, cols: &[(u32, u32, f64, bool, usize)], width: f64, heights: &RowHeights) -> ((u32, u32), String) {
    let corner = |k: usize| {
        let (col, row) = (c.anchor[k].min(MAX_COLS - 1), c.anchor[k + 2].min(MAX_ROWS - 1));
        (row, col, c.anchor[k + 1].min(10_000) as f64 * 0.75, c.anchor[k + 3].min(10_000) as f64 * 0.75)
    };
    let (a, e) = (corner(0), corner(4));
    let (left, top) = (|c: u32| column_left(cols, width, c), |f: u32| heights.top(f));
    let place = |p: Corner| (left(p.1) + inside(p.2, left, p.1), top(p.0) + inside(p.3, top, p.0));
    let (p, u) = (place(a), place(e));
    let (cell, (x, y), own) = start_of(a, left, top);
    let x = format!(
        " table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\" draw:z-index=\"{}\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\"{own}",
        escaped(&dir(sheet, e.0, e.1)), cm(e.2), cm(e.3), 10_000 + z, cm((u.0 - p.0).max(1.)), cm((u.1 - p.1).max(1.)), cm(x), cm(y)
    );
    (cell, x)
}
fn cm(pt: f64) -> String {
    format!("{}cm", short(pt / 72. * 2.54))
}

/// How much the links of cells of several lines take when each line has its own.
const MAX_LINKS: usize = 32 << 20;

/// Text of a cell as ODF paragraphs, with consecutive spaces and tabs. `link`: the attributes of its
/// link, and whether every line has it or only the first.
fn paragraphs(o: &mut String, t: &str, link: Option<(&str, bool)>) {
    for (i, line) in t.split('\n').enumerate() {
        let link = link.filter(|l| i == 0 || l.1).map(|l| l.0);
        o.push_str("<text:p>");
        if let Some(e) = link {
            o.push_str("<text:a");
            o.push_str(e);
            o.push_str(" xlink:type=\"simple\">");
        }
        odf_text(o, line.trim_end_matches('\r'));
        if link.is_some() {
            o.push_str("</text:a>");
        }
        o.push_str("</text:p>");
    }
}
/// Where a link leads, as OpenDocument says it: `#Sheet2!A1` is `#Sheet2.A1`.
pub(super) fn link_target(to: &str) -> String {
    match to.strip_prefix('#') {
        Some(l) => format!("#{}", formulas::address_to_odf(l).map(|x| x.trim_start_matches('$').replace(":.", ":")).unwrap_or_else(|| l.to_string())),
        None => to.to_string(),
    }
}
/// A shape inside of the link it has, if it leads somewhere. `who`: its `cNvPr`.
fn leading(who: Option<&Node>, rels: &ooxml::Relationships, xml: String) -> String {
    let link = who.and_then(|w| w.child("hlinkClick")).filter(|h| h.attr("action").is_none_or(|a| a.trim().is_empty()));
    let to = link.and_then(|h| Some((h, rels.get(h.rel("id")?)?))).filter(|h| h.1.kind == "hyperlink" && (h.1.external || h.1.target.starts_with('#')));
    let Some((h, to)) = to else { return xml };
    let tip = h.attr("tooltip").filter(|t| !t.is_empty()).map_or(String::new(), |t| format!(" office:title=\"{}\"", escaped(t)));
    format!("<draw:a xlink:type=\"simple\" xlink:href=\"{}\"{tip}>{xml}</draw:a>", escaped(&link_target(&to.target)))
}
pub(super) fn odf_text(o: &mut String, t: &str) {
    let mut spaces = 0;
    let mut prev_space = true;
    let flush = |o: &mut String, n: &mut usize| {
        if *n > 0 {
            if *n == 1 {
                o.push_str("<text:s/>");
            } else {
                o.push_str(&format!("<text:s text:c=\"{n}\"/>"));
            }
            *n = 0;
        }
    };
    for ch in t.chars() {
        match ch {
            ' ' if prev_space => spaces += 1,
            ' ' => {
                o.push(' ');
                prev_space = true;
            }
            '\t' => {
                flush(o, &mut spaces);
                o.push_str("<text:tab/>");
                prev_space = true;
            }
            _ => {
                flush(o, &mut spaces);
                let mut b = [0u8; 4];
                xml_escape(o, ch.encode_utf8(&mut b));
                prev_space = false;
            }
        }
    }
    flush(o, &mut spaces);
}

/// ODF sheet name quoted if needed, for addresses such as `Sheet.A1`.
pub(super) fn sheet_address(h: &str) -> String {
    if h.chars().all(|c| c.is_alphanumeric() || c == '_') && !h.starts_with(|c: char| c.is_ascii_digit()) {
        h.into()
    } else {
        format!("'{}'", h.replace('\'', "''"))
    }
}
fn dir(h: &str, f: u32, c: u32) -> String {
    format!("{}.{}{}", sheet_address(h), col_letters(c), f + 1)
}
fn range_address(h: &str, r: &(u32, u32, u32, u32)) -> String {
    let a = dir(h, r.0, r.1);
    if (r.0, r.1) == (r.2, r.3) {
        a
    } else {
        format!("{a}:{}", dir(h, r.2, r.3))
    }
}

pub(super) fn range(s: &str) -> Option<(u32, u32, u32, u32)> {
    let s = s.rsplit('!').next()?.replace('$', "");
    let (a, b) = s.split_once(':').unwrap_or((&s, &s));
    let p = |x: &str| -> Option<(u32, u32)> {
        let l = x.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
        let c = super::col_number(&x[..l]);
        let f = x[l..].parse::<u32>().ok().filter(|f| *f >= 1 && *f <= MAX_ROWS).map(|f| f - 1);
        match (c, f) {
            (Some(c), Some(f)) => Some((f, c)),
            (Some(c), None) if l == x.len() => Some((u32::MAX, c)),
            (None, Some(f)) if l == 0 => Some((f, u32::MAX)),
            _ => None,
        }
    };
    let (a, b) = (p(a)?, p(b)?);
    // Whole columns or rows.
    let f0 = if a.0 == u32::MAX { 0 } else { a.0 };
    let f1 = if b.0 == u32::MAX { MAX_ROWS - 1 } else { b.0 };
    let c0 = if a.1 == u32::MAX { 0 } else { a.1 };
    let c1 = if b.1 == u32::MAX { MAX_COLS - 1 } else { b.1 };
    Some((f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1)))
}

/// Column of an `A1` reference without building strings (it is the `r` attribute of each cell).
fn col_of_ref(b: &[u8]) -> Option<u32> {
    let mut c = 0u32;
    let mut n = 0;
    for &x in b {
        match x {
            b'A'..=b'Z' => c = c * 26 + (x - b'A' + 1) as u32,
            b'a'..=b'z' => c = c * 26 + (x - b'a' + 1) as u32,
            b'$' => continue,
            _ => break,
        }
        n += 1;
        if n > 3 {
            return None;
        }
    }
    (n > 0 && c <= MAX_COLS).then(|| c - 1)
}

/// Position of an `A1` reference (without `$`).
fn pos(s: &str) -> Option<(u32, u32)> {
    let r = range(s)?;
    Some((r.0, r.1))
}

/// Decorations of a sheet that in ODF go inside the cells.
#[derive(Default)]
struct Deco {
    merged: Vec<(u32, u32, u32, u32)>,
    /// (range, validation name)
    validations: Vec<((u32, u32, u32, u32), String)>,
    comments: BTreeMap<(u32, u32), (String, String)>,
    /// The parts of those with letters of several kinds.
    rich_comments: HashMap<(u32, u32), Vec<(String, Option<String>)>>,
    /// When those with answers were started.
    dates: HashMap<(u32, u32), String>,
    /// The same with each answer apart, as LibreOffice writes them.
    threads: HashMap<(u32, u32), String>,
    /// Those that are always seen.
    seen_comments: std::collections::HashSet<(u32, u32)>,
    /// The attributes with the box of each one that has a place of its own.
    comment_boxes: HashMap<(u32, u32), String>,
    /// Pictures and charts anchored to each cell, already in ODF.
    frames: BTreeMap<(u32, u32), String>,
    /// The attributes of each `text:a`.
    links: HashMap<(u32, u32), String>,
    titles: Option<(u32, u32)>,
    /// Rows and columns that start a page by hand.
    breaks: (std::collections::BTreeSet<u32>, std::collections::BTreeSet<u32>),
}

/// State while a sheet is being written.
struct WriteState<'a> {
    d: &'a Deco,
    /// Merged ranges and validations active in the current row (indices).
    comb: Vec<usize>,
    vals: Vec<usize>,
    next_merge: usize,
    next_validation: usize,
    merge_order: Vec<usize>,
    validation_order: Vec<usize>,
    /// Row style (custom format) for the gaps.
    row_style: Option<usize>,
    /// The array formulas so far: the first and last row and column of each.
    matrices: Vec<(u32, u32, u32, u32)>,
    /// Style of the rows without a height of their own, if the default style is not theirs.
    default_row: Option<String>,
    /// The rows that are not in the file are hidden.
    default_hidden: bool,
    titles_open: bool,
    /// The first and the last row of each filter that hides some.
    filters: Vec<(u32, u32)>,
    /// Columns with their own style: (start, end excluded).
    styled_cols: Vec<(u32, u32)>,
    groups: super::outline::Groups,
}

/// Rows written with the same text, one after another: they are left as one that repeats.
#[derive(Default)]
struct Run {
    /// Where the text of the first one is, how long it is and how many there are.
    begin: usize,
    len: usize,
    n: u32,
    /// Before this row nothing over the cells changes, so equal cells give equal text.
    quiet: u32,
    /// Columns that the row has something in, and how many more cells the copies of all the runs may add: whoever
    /// reads it, this program included, takes so many.
    wide: u64,
    left: u64,
    /// Hidden, own height or not, height and style.
    attrs: (bool, bool, Option<f64>, Option<usize>),
}
impl Run {
    const START: &'static str = "<table:table-row";
    /// The same start, and of something else.
    const GROUP: &'static str = "<table:table-row-group";
    /// Takes the row just written from `begin` on. True if it was equal to the ones before it.
    fn add(&mut self, t: &mut String, begin: usize) -> bool {
        // What has one place, or refers to one, is not repeated.
        let alone = ["table:formula=", "-spanned=", "<office:annotation", "<draw:", "cell-range-source ", "table-header-rows>"];
        let (old, new) = t.split_at(begin);
        if self.n > 0 && self.wide <= self.left && self.begin + self.len == begin && old[self.begin..] == *new && new.starts_with(Self::START) && !new.starts_with(Self::GROUP) && !alone.iter().any(|x| new.contains(x)) {
            t.truncate(begin);
            self.left -= self.wide;
            self.n += 1;
            return true;
        }
        let len = new.len();
        self.end(t);
        // Ending the other run may have moved this row.
        (self.begin, self.len, self.n) = (t.len() - len, len, 1);
        false
    }
    fn end(&mut self, t: &mut String) {
        if self.n > 1 {
            t.insert_str(self.begin + Self::START.len(), &format!(" table:number-rows-repeated=\"{}\"", self.n));
        }
        self.n = 0;
    }
}

/// A cell read from Excel's XML.
#[derive(Default)]
struct C {
    col: u32,
    s: usize,
    /// Type: `s` shared, `i` inline, `r` text result, `b`, `e`, `d` or `n` number.
    t: u8,
    v: String,
    f: Option<String>,
    matrix: Option<(u32, u32)>,
    /// An array that takes the cells it needs.
    dynamic: bool,
    rich: Option<Node>,
    /// It is a picture, which goes in its frame.
    picture: bool,
}

impl Xlsx {
    /// Whether a link also goes in that many lines more. With megabytes of links, only in the first.
    fn links_fit(&self, link: &str, lines: usize) -> bool {
        let all = self.links_again.get().saturating_add(link.len().saturating_mul(lines));
        let fit = all <= MAX_LINKS;
        if fit {
            self.links_again.set(all);
        }
        fit
    }
    fn warning(&mut self, s: &str) {
        if self.warnings.len() < MAX_WARNINGS && !self.warnings.iter().any(|a| a == s) {
            self.warnings.push(s.into());
        }
    }

    /// A database range, and whether its filter is whole.
    fn add_base(&mut self, f: impl FnOnce(&Self, &mut usize) -> (String, bool)) {
        let mut left = MAX_FILTERS - self.filters_taken;
        let (o, whole) = f(self, &mut left);
        self.filters_taken = MAX_FILTERS - left;
        self.bases.push_str(&o);
        if !whole {
            self.warning(super::TOO_MANY_CONDITIONS);
        }
    }
    fn color(&self, n: &Node) -> Option<Color> {
        color_of(n, &self.theme, &self.palette)
    }

    fn read(&mut self, q: &mut Package) -> Result<(), ooxml::Error> {
        let part = q.primary()?;
        let w = q.xml(&part)?;
        if !w.is("workbook") {
            return Err(ooxml::Error::Corrupt("no es un libro de Excel".into()));
        }
        let rels = q.relationships(&part);
        self.theme = q.theme(&rels);
        let theme = rels.values().find(|r| r.kind == "theme" && !r.external).map(|r| r.target.clone());
        self.themed = theme.is_some();
        self.new_shapes = theme.and_then(|t| crate::slides::NewShapes::from_theme(&q.xml(&t).ok()?));
        self.palette = PALETTE.to_vec();
        self.f1904 = w.child("workbookPr").is_some_and(|p| matches!(p.attr("date1904"), Some("1" | "true")));
        self.settings = super::page_kept::settings_odf(w.child("calcPr"));
        if let Some(c) = w.child("calcPr") {
            self.manual = c.attr("calcMode") == Some("manual");
            let on = matches!(c.attr("iterate"), Some("1" | "true"));
            let count = c.num::<u32>("iterateCount").unwrap_or(100).clamp(1, 32_767);
            let delta = c.num::<f64>("iterateDelta").filter(|d| d.is_finite() && *d >= 0.).unwrap_or(0.001);
            if (on, count, delta) != (false, 100, 0.001) {
                self.iteration = format!("<table:iteration table:status=\"{}\" table:steps=\"{count}\" table:maximum-difference=\"{delta}\"/>", if on { "enable" } else { "disable" });
            }
        }
        self.own = excel_kept::of(&excel_kept::WORKBOOK, &w);
        self.read_only = w.child("fileSharing").is_some_and(|f| matches!(f.attr("readOnlyRecommended"), Some("1" | "true")));
        if let Some(p) = w.child("workbookProtection").filter(|p| matches!(p.attr("lockStructure"), Some("1" | "true"))) {
            let (k, lost) = super::protection::odf_keys(p, true);
            if lost {
                self.warning("La contraseña con la que Excel protege la estructura del libro solo la pide RustyOffice: en otros programas sigue protegida, pero se puede desproteger sin ella.");
            }
            self.structure = Some(format!(" table:structure-protected=\"true\"{k}"));
        }
        if let Some(r) = rels.values().find(|r| r.kind == "styles") {
            if let Ok(n) = q.xml(&r.target) {
                self.styles(&n);
            }
        }
        if self.xfs.is_empty() {
            self.xfs.push(Xf::default());
        }
        if self.fonts.is_empty() {
            self.digit = 7.;
            self.fonts.push(Font { name: Some("Calibri".into()), size: Some(11.), ..Default::default() });
        }
        self.used = vec![false; self.xfs.len()];
        self.classes = vec![None; self.xfs.len()];
        self.find_edges();
        if let Some(r) = rels.values().find(|r| r.kind == "sharedStrings") {
            let d = r.target.clone();
            q.with_rows(&d, |r| self.shared_strings(r))?;
        }
        if let Some(m) = rels.values().find(|r| r.kind == "sheetMetadata" && !r.external).map(|r| r.target.clone()) {
            self.in_cells = ooxml::cell_pictures::read(q, &rels, &m, &mut ooxml::shared_parts::SharedParts::new(256 << 20));
            // What cannot go in an ODS is still an error.
            for p in &mut self.in_cells {
                p.take_if(|p| super::objects::extension(&p.data).is_none());
            }
        }
        let sheets: Vec<(String, u8, Option<String>)> = w
            .child("sheets")
            .iter()
            .flat_map(|s| s.all_items("sheet"))
            .map(|s| (s.attr("name").unwrap_or("Hoja").to_string(), s.attr("state").map_or(0, |e| match e { "visible" => 0, "veryHidden" => 2, _ => 1 }), s.rel("id").and_then(|i| rels.get(i)).map(|r| r.target.clone())))
            .collect();
        if sheets.is_empty() {
            return Err(ooxml::Error::Corrupt("el libro no tiene hojas".into()));
        }
        self.sheets = sheets.iter().map(|h| h.0.clone()).collect();
        let active = w.path(&["bookViews", "workbookView"]).and_then(|v| v.num::<usize>("activeTab")).unwrap_or(0);
        self.active = self.sheets.get(active).cloned().unwrap_or_else(|| self.sheets[0].clone());
        self.books = super::books::Targets::read(q, &w, &rels);
        self.structured = super::tables_kept::Formulas::read(q);
        self.sources = super::sources::Out::read(q, &w, &rels, &sheets.iter().map(|s| s.2.clone()).collect::<Vec<_>>());
        if self.sources.lost {
            self.warning("Los datos traídos de otros archivos se guardan en ODS sin decir de dónde vienen: no se podrán actualizar.");
        }
        if q.names().any(|n| n.starts_with("xl/namedsheetviews/") || n == "xl/xmlmaps.xml") {
            self.warning("Las vistas de hoja de cada persona y los mapas XML de Excel no se guardan en ODS.");
        }
        if ooxml::custom::has_data_parts(q, &rels) || q.names().any(|n| n.to_ascii_lowercase().starts_with("xl/customproperty")) {
            self.warning("Los datos XML propios del libro (customXml) y los que los complementos ponen en sus hojas no se guardan en ODS.");
        }
        self.changes = super::changes::Written::read(q);
        self.custom_views.workbook(&w);
        self.table_columns = super::tables_kept::MAX_COLUMNS;
        // Names: print ranges and print titles per sheet, the rest to `named-expressions`.
        // An XLS says two ranges between parentheses.
        let plain = |f: &str| f.strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(f).to_string();
        let mut areas: HashMap<usize, String> = HashMap::new();
        let mut titles: HashMap<usize, String> = HashMap::new();
        let mut locals: HashMap<usize, String> = HashMap::new();
        // Each slicer and timeline has a name that only Excel wants.
        let slicers = w.child("extLst").is_some_and(|x| x.find("slicerCaches").or(x.find("timelineCacheRefs")).is_some());
        for d in w.child("definedNames").iter().flat_map(|d| d.all_items("definedName")) {
            let (Some(n), f) = (d.attr("name"), d.text.trim()) else { continue };
            let local = d.num::<usize>("localSheetId").filter(|i| *i < self.sheets.len());
            match n {
                "_xlnm.Print_Area" => {
                    if let Some(i) = local {
                        areas.insert(i, plain(f));
                    }
                    continue;
                }
                "_xlnm.Print_Titles" => {
                    if let Some(i) = local {
                        titles.insert(i, plain(f));
                    }
                    continue;
                }
                "_xlnm._FilterDatabase" => {
                    if let Some(i) = local {
                        self.lists.insert(i, plain(f));
                    }
                    continue;
                }
                _ if slicers && f == "#N/A" => continue,
                _ if super::custom_views::is_own_name(n) => {
                    if let Some(i) = local {
                        self.custom_views.name(i, n, f);
                    }
                    continue;
                }
                // The charts say it themselves here.
                _ if ooxml::chart::modern::is_own_name(n) => {
                    self.chart_names.insert(n.to_lowercase(), f.trim_start_matches('=').to_string());
                    continue;
                }
                _ if n.starts_with("_xlnm.") || n.starts_with("_xlfn.") => continue,
                _ => {}
            }
            if let Some(kept) = d.plain_attr("ro:database") {
                let seen = !matches!(d.attr("hidden"), Some("1" | "true"));
                let base = formulas::sheet_and_range(f).and_then(|(h, r)| super::tables_kept::plain_range_back(kept, seen.then_some(n), &range_address(&h, &r), r.3 - r.1 + 1));
                self.bases.push_str(&base.unwrap_or_default());
                continue;
            }
            let base = format!("${}.$A$1", sheet_address(&self.sheets[local.unwrap_or(0)]));
            let hidden = matches!(d.attr("hidden"), Some("1" | "true"));
            let mut more = d.attr("comment").map(|c| format!(" ro:comment=\"{}\"", escaped(c))).unwrap_or_default();
            if hidden {
                more.push_str(" ro:hidden=\"true\"");
            }
            more.push_str(&self.structured.name(n, local));
            more.push_str(&excel_kept::attr(&excel_kept::of(&excel_kept::NAME, d)));
            // LibreOffice only knows it of ranges.
            let uses = super::read_ods::usable(d.plain_attr("ro:usable").unwrap_or(""));
            let usable = match (hidden, uses.is_empty()) {
                (true, _) => " table:range-usable-as=\"hidden\"".to_string(),
                (_, false) => format!(" table:range-usable-as=\"{uses}\""),
                _ => String::new(),
            };
            let x = match formulas::address_to_odf(f) {
                Some(r) => format!("<table:named-range table:name=\"{}\" table:base-cell-address=\"{}\" table:cell-range-address=\"{}\"{usable}{more}/>", escaped(n), escaped(&base), escaped(&r)),
                None => match formulas::to_odf_with(f, 0, 0, &|r| self.books.reference(r)) {
                    Ok(e) => format!("<table:named-expression table:name=\"{}\" table:base-cell-address=\"{}\" table:expression=\"{}\"{more}/>", escaped(n), escaped(&base), escaped(&e)),
                    Err(_) => {
                        self.warning("Algún nombre definido no se pudo traducir.");
                        continue;
                    }
                },
            };
            match local {
                Some(i) => locals.entry(i).or_default().push_str(&x),
                None => self.names.push_str(&x),
            }
        }
        if q.names().any(|n| n.eq_ignore_ascii_case("xl/metadata.xml")) {
            for (name, _, path) in &sheets {
                if let Some(p) = path {
                    self.arrays.insert(name.to_lowercase(), q.with_rows(p, |r| super::arrays::ranges(r))?);
                }
            }
        }
        let rels_dir = |p: &str| p.rsplit_once('/').map_or(String::new(), |x| x.0.to_string());
        self.table_names = crate::names::Names::new(sheets.iter().map(|s| &s.0));
        let mut repeats = ooxml::Repeats::default();
        for (i, (name, hidden, path)) in sheets.iter().enumerate() {
            let Some(path) = path else {
                self.warning("Las hojas de gráfico y de macros no se guardan en ODS.");
                continue;
            };
            let _ = rels_dir;
            if repeats.too_many(path) {
                return Err(ooxml::Error::Large);
            }
            self.current = name.clone();
            self.structured.sheet(name);
            let rels_h = q.relationships(path);
            self.sheet(q, i, name, *hidden, path, &rels_h, areas.get(&i), titles.get(&i), locals.get(&i).map(|s| s.as_str()).unwrap_or(""))?;
        }
        Ok(())
    }

    fn styles(&mut self, n: &Node) {
        if let Some(c) = n.path(&["colors", "indexedColors"]) {
            let v: Vec<Color> = c.all_items("rgbColor").filter_map(|x| x.attr("rgb").and_then(ooxml::theme::hex)).collect();
            if !v.is_empty() {
                self.palette = v;
            }
        }
        for f in n.child("numFmts").iter().flat_map(|x| x.all_items("numFmt")) {
            if let (Some(i), Some(c)) = (f.num::<u32>("numFmtId"), f.attr("formatCode")) {
                self.formats.insert(i, c.to_string());
                if let Some(k) = f.plain_attr("ro:odf") {
                    self.whole.insert(i, k.to_string());
                }
            }
        }
        self.digit = ooxml::digits::of_styles(n);
        for f in n.child("fonts").iter().flat_map(|x| x.all_items("font")) {
            self.fonts.push(self.font(f));
        }
        for f in n.child("fills").iter().flat_map(|x| x.all_items("fill")) {
            let c = f.child("patternFill").and_then(|p| {
                let kind = p.attr("patternType").unwrap_or("none");
                if kind == "none" {
                    return None;
                }
                if let Some(k) = coverage(kind) {
                    let c = |k: &str, d: Color| p.child(k).and_then(|c| self.color(c)).unwrap_or(d);
                    return Some(mixed(c("fgColor", 0), c("bgColor", 0xFFFFFF), k));
                }
                p.child("fgColor").and_then(|c| self.color(c)).or_else(|| p.child("bgColor").and_then(|c| self.color(c)))
            });
            // Halfway between the first two colours, as it is taken everywhere else.
            let c = c.or_else(|| {
                let mut v = f.child("gradientFill")?.all_items("stop").filter_map(|s| self.color(s.child("color")?));
                let a = v.next()?;
                Some(v.next().map_or(a, |b| mixed(a, b, 0.5)))
            });
            self.fills.push(c);
            self.paints.push(Some(f).filter(|f| !is_plain(f)).and_then(|f| excel_kept::paint(f, &|c| self.color(c))).unwrap_or_default().into());
        }
        for b in n.child("borders").iter().flat_map(|x| x.all_items("border")) {
            self.borders.push(b.clone());
        }
        for x in n.child("cellXfs").iter().flat_map(|x| x.all_items("xf")) {
            self.xfs.push(Xf {
                format: x.num("numFmtId").unwrap_or(0),
                font: x.num("fontId").unwrap_or(0),
                fill: x.num("fillId").unwrap_or(0),
                border: x.num("borderId").unwrap_or(0),
                align: x.child("alignment").cloned(),
                protect: x.child("protection").cloned(),
                style: x.num("xfId").unwrap_or(0),
                plain: x.num("roBase"),
                quoted: matches!(x.attr("quotePrefix"), Some("1" | "true")),
                kept: super::cell_kept::Looks::from_xlsx(x),
                checkbox: x.child("extLst").is_some_and(|e| e.find("xfComplement").is_some()),
            });
        }
        for i in 0..self.xfs.len() {
            let k = self.xfs[i].plain;
            self.xfs[i].plain = k.filter(|k| self.xfs.get(*k).is_some_and(|x| *k != i && x.plain.is_none()));
        }
        // The first two are always there: none and one of dots.
        let used: std::collections::HashSet<usize> = self.xfs.iter().map(|x| x.fill).collect();
        if n.child("fills").iter().flat_map(|x| x.all_items("fill")).enumerate().any(|(i, f)| i > 1 && used.contains(&i) && !is_plain(f)) {
            self.warning("Las tramas y los degradados de las celdas se guardan, pero otros programas los enseñan como un color liso.");
        }
        self.read_cell_styles(n);
        self.dxfs = n.child("dxfs").iter().flat_map(|x| x.all_items("dxf")).cloned().collect();
        (self.own_styles, self.own_tables) = excel_kept::table_styles(n);
    }

    fn font(&self, f: &Node) -> Font {
        let on = |k: &str| f.child(k).is_some_and(|x| x.active());
        Font {
            name: f.child("name").or(f.child("rFont")).and_then(|x| x.attr("val")).map(String::from),
            size: f.child("sz").and_then(|x| x.num("val")),
            bold: on("b"),
            italic: on("i"),
            underline: f.child("u").filter(|u| u.attr("val") != Some("none")).map(|u| UNDERLINES.into_iter().find(|v| u.attr("val") == Some(v)).unwrap_or("single")),
            strike: on("strike"),
            color: f.child("color").and_then(|c| self.color(c)),
            position: f.child("vertAlign").and_then(|v| v.attr("val")).and_then(|v| match v {
                "superscript" => Some("super 58%"),
                "subscript" => Some("sub 58%"),
                _ => None,
            }),
            outline: on("outline"),
            shadow: on("shadow"),
            own: excel_kept::font(f, &self.theme),
        }
    }

    fn text_props(f: &Font, base: Option<&Font>) -> String {
        let mut o = String::new();
        let distinct = |a: bool, b: Option<bool>| b != Some(a);
        if let Some(n) = &f.name {
            if base.and_then(|b| b.name.as_ref()) != Some(n) {
                o.push_str(&format!(" style:font-name=\"{}\" fo:font-family=\"{}\"", escaped(n), escaped(&format!("'{n}'"))));
            }
        }
        if let Some(t) = f.size {
            if base.and_then(|b| b.size) != Some(t) {
                o.push_str(&format!(" fo:font-size=\"{}pt\"", short(t)));
            }
        }
        if distinct(f.bold, base.map(|b| b.bold)) {
            let v = if f.bold { "bold" } else { "normal" };
            o.push_str(&format!(" fo:font-weight=\"{v}\" style:font-weight-asian=\"{v}\" style:font-weight-complex=\"{v}\""));
        }
        if distinct(f.italic, base.map(|b| b.italic)) {
            let v = if f.italic { "italic" } else { "normal" };
            o.push_str(&format!(" fo:font-style=\"{v}\" style:font-style-asian=\"{v}\" style:font-style-complex=\"{v}\""));
        }
        if f.underline != base.and_then(|b| b.underline) || base.is_none() && f.underline.is_some() {
            match f.underline {
                Some(t) => o.push_str(&underline(t)),
                None => o.push_str(" style:text-underline-style=\"none\""),
            }
        }
        if distinct(f.strike, base.map(|b| b.strike)) {
            o.push_str(if f.strike { " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"" } else { " style:text-line-through-style=\"none\"" });
        }
        if let Some(c) = f.color {
            if base.and_then(|b| b.color) != Some(c) {
                o.push_str(&format!(" fo:color=\"{}\"{}", hex(c), said("char", c)));
            }
        }
        if let Some(p) = f.position {
            o.push_str(&format!(" style:text-position=\"{p}\""));
        } else if base.is_some_and(|b| b.position.is_some()) {
            o.push_str(" style:text-position=\"0% 100%\"");
        }
        if distinct(f.outline, base.map(|b| b.outline)) && (f.outline || base.is_some()) {
            o.push_str(&format!(" style:text-outline=\"{}\"", f.outline));
        }
        if distinct(f.shadow, base.map(|b| b.shadow)) && (f.shadow || base.is_some()) {
            o.push_str(if f.shadow { " fo:text-shadow=\"1pt 1pt\"" } else { " fo:text-shadow=\"none\"" });
        }
        if !f.own.is_empty() {
            o.push_str(&format!(" ro:font=\"{}\"", f.own));
        }
        o
    }

    fn shared_strings(&mut self, r: &mut dyn std::io::Read) -> Result<(), ooxml::Error> {
        let mut l = Reader::new(r)?;
        let mut runs = 0;
        loop {
            match l.next()? {
                Ev::Open if l.name() == b"si" => {
                    let n = l.passing_node()?;
                    let i = self.texts.end.len() as u32;
                    let (t, rich) = self.si(&n);
                    self.texts.arena.push_str(&t);
                    self.texts.end.push(self.texts.arena.len());
                    if let Some(r) = rich {
                        runs += r.len();
                        self.rich_runs.insert(i, r);
                    }
                    if self.texts.end.len() > ooxml::MAX_CELLS as usize || self.texts.arena.len() > MAX_TEXTS || runs > MAX_RUNS {
                        return Err(ooxml::Error::Large);
                    }
                }
                Ev::End => return Ok(()),
                _ => {}
            }
        }
    }

    /// Text of an `si` or `is`, and its formatted runs if it has any.
    fn si(&mut self, n: &Node) -> (String, Option<Vec<(String, Option<String>)>>) {
        let mut t = String::new();
        let mut runs = vec![];
        let mut format = false;
        for h in &n.children {
            match &*h.name {
                "rPh" => self.warning("Las guías fonéticas de las celdas no se guardan en ODS."),
                "t" => {
                    let mut x = h.text.clone();
                    ooxml::unescape(&mut x);
                    t.push_str(&x);
                    runs.push((x, None));
                }
                "r" => {
                    let mut x = h.child("t").map(|x| x.text.clone()).unwrap_or_default();
                    ooxml::unescape(&mut x);
                    t.push_str(&x);
                    let style = h.child("rPr").map(|p| {
                        format = true;
                        let f = self.font(p);
                        self.text_style(&f, &super::cell_kept::Looks::from_xlsx(p))
                    });
                    runs.push((x, style.flatten()));
                }
                _ => {}
            }
        }
        (t, format.then_some(runs))
    }

    fn text_style(&mut self, f: &Font, kept: &super::cell_kept::Looks) -> Option<String> {
        let mut o = [String::new(), String::new(), Self::text_props(f, None)];
        kept.put(&mut o);
        let [.., p] = o;
        if p.is_empty() {
            return None;
        }
        let n = self.text_styles.len() + 1;
        let name = self.text_styles.entry(p.clone()).or_insert_with(|| format!("T{n}")).clone();
        if self.text_styles.len() == n {
            self.auto.push_str(&format!("<style:style style:name=\"{name}\" style:family=\"text\"><style:text-properties{p}/></style:style>"));
        }
        Some(name)
    }

    /// Format code of an `xf`.
    fn code(&self, id: u32) -> Option<String> {
        // The currency and the dates of the country, as they are seen here.
        let built_in = || ooxml::regional::local_builtin(id, ooxml::regional::selected()).filter(|_| ooxml::regional::depends(id)).or_else(|| ooxml::format::builtin(id));
        self.formats.get(&id).cloned().or_else(|| built_in().map(String::from)).filter(|c| !c.eq_ignore_ascii_case("general"))
    }

    /// Its data style with that name, as the ODS it comes from had it if that is known.
    fn data_xml(&self, name: &str, id: u32) -> Option<String> {
        self.whole.get(&id).and_then(|k| numbers::whole::back(name, k)).or_else(|| {
            let x = numbers::style(name, &self.code(id)?)?;
            Some(if self.formats.contains_key(&id) { x } else { numbers::of_system(id, x) })
        })
    }

    fn class(&mut self, s: usize) -> (Class, bool) {
        let s = s.min(self.xfs.len() - 1);
        if self.classes[s].is_none() {
            let code = self.code(self.xfs[s].format);
            let c = code.as_deref().map_or(Class::Number, numbers::class);
            let f = code.as_deref().map(Format::parse);
            self.classes[s] = Some((c, f, code.unwrap_or_default()));
        }
        let x = self.classes[s].as_ref().map(|x| (x.0, x.1.is_some())).unwrap_or((Class::Number, false));
        x
    }

    fn show(&self, s: usize, v: f64) -> String {
        match self.classes.get(s).and_then(|x| x.as_ref()).and_then(|x| x.1.as_ref()) {
            Some(f) => f.number(v, self.f1904).text,
            None => ooxml::format::general(v, 11),
        }
    }

    /// Automatic style of a cell (`ce{s}`); `None` for style 0, which is the "Default".
    fn cell_style(&mut self, s: usize) -> Option<usize> {
        if s == 0 || s >= self.xfs.len() {
            return None;
        }
        self.used[s] = true;
        Some(s)
    }

    /// Cell properties of an `xf` (or of a `dxf`), as ODF XML.
    fn cell_props(&self, fill: Option<Color>, border: Option<&Node>, align: Option<&Node>, protect: Option<&Node>) -> (String, String) {
        let mut c = String::new();
        if let Some(col) = fill {
            c.push_str(&format!(" fo:background-color=\"{}\"{}", hex(col), said("background", col)));
        }
        if let Some(b) = border {
            let side = |k: &str| -> Option<String> {
                let x = b.child(k)?;
                let e = x.attr("style")?;
                let color = x.child("color").and_then(|c| self.color(c)).unwrap_or(0);
                let (w, style) = match e {
                    "hair" => ("0.26pt", "solid"),
                    "thin" => ("0.74pt", "solid"),
                    "medium" => ("1.75pt", "solid"),
                    "thick" => ("2.5pt", "solid"),
                    "double" => ("1.76pt", "double"),
                    "dotted" => ("0.74pt", "dotted"),
                    "dashed" => ("0.74pt", "dashed"),
                    "dashDot" => ("0.74pt", "dash-dot"),
                    "dashDotDot" => ("0.74pt", "dash-dot-dot"),
                    "mediumDashed" => ("1.75pt", "dashed"),
                    "mediumDashDot" | "slantDashDot" => ("1.75pt", "dash-dot"),
                    "mediumDashDotDot" => ("1.75pt", "dash-dot-dot"),
                    _ => return None,
                };
                Some(format!("{w} {style} {}", hex(color)))
            };
            for k in ["left", "right", "top", "bottom"] {
                if let Some(color) = b.child(k).filter(|x| x.attr("style").is_some()).and_then(|x| self.color(x.child("color")?)) {
                    c.push_str(&said(&format!("border-{k}"), color));
                }
            }
            let slanted: Vec<&str> = ["left", "right", "top", "bottom", "diagonal"].into_iter().filter(|k| b.child(k).and_then(|x| x.attr("style")) == Some("slantDashDot")).collect();
            if !slanted.is_empty() {
                c.push_str(&format!(" ro:slanted=\"{}\"", slanted.join(" ")));
            }
            // Without the width of its two lines, LibreOffice saves it in an XLSX as a thin one.
            const DOUBLE: &str = "0.018cm 0.026cm 0.018cm";
            let double = |v: &str| v.contains(" double ");
            let (l, r, t, bb) = (side("left"), side("right"), side("top"), side("bottom"));
            if l.is_some() && l == r && l == t && l == bb {
                let l = l.unwrap_or_default();
                c.push_str(&format!(" fo:border=\"{l}\""));
                if double(&l) {
                    c.push_str(&format!(" style:border-line-width=\"{DOUBLE}\""));
                }
            } else {
                for (k, v) in [("left", l), ("right", r), ("top", t), ("bottom", bb)] {
                    if let Some(v) = v {
                        c.push_str(&format!(" fo:border-{k}=\"{v}\""));
                        if double(&v) {
                            c.push_str(&format!(" style:border-line-width-{k}=\"{DOUBLE}\""));
                        }
                    }
                }
            }
            if let Some(d) = side("diagonal") {
                if b.attr("diagonalDown").is_some_and(|v| v == "1" || v == "true") {
                    c.push_str(&format!(" style:diagonal-tl-br=\"{d}\""));
                    if double(&d) {
                        c.push_str(&format!(" style:diagonal-tl-br-widths=\"{DOUBLE}\""));
                    }
                }
                if b.attr("diagonalUp").is_some_and(|v| v == "1" || v == "true") {
                    c.push_str(&format!(" style:diagonal-bl-tr=\"{d}\""));
                    if double(&d) {
                        c.push_str(&format!(" style:diagonal-bl-tr-widths=\"{DOUBLE}\""));
                    }
                }
            }
        }
        let mut p = String::new();
        if let Some(a) = align {
            let h = a.attr("horizontal").unwrap_or("general");
            let al = match h {
                "left" => Some("start"),
                "center" | "centerContinuous" => Some("center"),
                "right" => Some("end"),
                "justify" | "distributed" => Some("justify"),
                "fill" => Some("start"),
                _ => None,
            };
            if let Some(x) = al {
                c.push_str(" style:text-align-source=\"fix\" style:repeat-content=\"");
                c.push_str(if h == "fill" { "true\"" } else { "false\"" });
                p.push_str(&format!(" fo:text-align=\"{x}\""));
            }
            match h {
                "distributed" => p.push_str(" css3t:text-justify=\"distribute\""),
                // Centred over the empty cells after it.
                "centerContinuous" => p.push_str(" ro:across=\"true\""),
                _ => {}
            }
            if matches!(a.attr("justifyLastLine"), Some("1" | "true")) {
                p.push_str(" ro:justify-last-line=\"true\"");
            }
            match a.attr("readingOrder") {
                Some("1") => p.push_str(" style:writing-mode=\"lr-tb\""),
                Some("2") => p.push_str(" style:writing-mode=\"rl-tb\""),
                _ => {}
            }
            if let Some(i) = a.num::<f64>("indent").filter(|i| *i > 0.) {
                p.push_str(&format!(" fo:margin-left=\"{}pt\"", short(i * 10.)));
            }
            match a.attr("vertical") {
                Some("top") => c.push_str(" style:vertical-align=\"top\""),
                Some("center") => c.push_str(" style:vertical-align=\"middle\""),
                Some("bottom") => c.push_str(" style:vertical-align=\"bottom\""),
                Some("justify") => c.push_str(" style:vertical-align=\"justify\""),
                Some("distributed") => c.push_str(" style:vertical-align=\"justify\" loext:vertical-justify=\"distribute\""),
                _ => {}
            }
            if a.attr("wrapText").is_some_and(|v| v == "1" || v == "true") {
                c.push_str(" fo:wrap-option=\"wrap\"");
            }
            if a.attr("shrinkToFit").is_some_and(|v| v == "1" || v == "true") {
                c.push_str(" style:shrink-to-fit=\"true\"");
            }
            match a.num::<u32>("textRotation") {
                Some(255) => c.push_str(" style:direction=\"ttb\""),
                Some(r @ 1..=90) => c.push_str(&format!(" style:rotation-angle=\"{r}\"")),
                Some(r @ 91..=180) => c.push_str(&format!(" style:rotation-angle=\"{}\"", 360 - (r - 90))),
                _ => {}
            }
            if a.attr("upright").or(a.attr("ro:upright")).is_some() {
                c.push_str(" style:rotation-align=\"none\"");
            }
        }
        if let Some(x) = protect {
            let locked = !matches!(x.attr("locked"), Some("0" | "false"));
            let hidden = matches!(x.attr("hidden"), Some("1" | "true"));
            match (locked, hidden) {
                (false, false) => c.push_str(" style:cell-protect=\"none\""),
                (true, true) => c.push_str(" style:cell-protect=\"protected formula-hidden\""),
                (false, true) => c.push_str(" style:cell-protect=\"formula-hidden\""),
                _ => {}
            }
        }
        (c, p)
    }

    /// The three groups of properties of a cell format (`cell_kept::PARTS`), all of them said.
    fn looks(&self, x: &Xf) -> [String; 3] {
        let fill = self.fills.get(x.fill).copied().flatten();
        let (mut c, p) = self.cell_props(fill, self.borders.get(x.border), x.align.as_ref(), x.protect.as_ref());
        c.push_str(self.paints.get(x.fill).map_or("", |p| p));
        crate::allowance::style(&mut c);
        if x.quoted {
            c.push_str(" ro:quoted=\"true\"");
        }
        let mut o = [c, p, Self::text_props(self.fonts.get(x.font).unwrap_or(&Font::default()), None)];
        x.kept.put(&mut o);
        o
    }
    /// The same, as it is written for a format based on the named style in that place, or on the default one.
    fn looks_on(&self, x: &Xf, parent: Option<usize>) -> [String; 3] {
        let mut o = self.looks(x);
        super::cell_kept::on(&self.base_looks[parent.map_or(0, |k| k + 1)], &mut o);
        o
    }
    fn gather_looks(&mut self) {
        let base = self.looks(&self.xfs.first().cloned().unwrap_or_default());
        let named = self.named.formats().map(|x| self.looks(x));
        self.base_looks = std::iter::once(base).chain(named).collect();
    }

    /// Data style for an Excel code; returns its name.
    fn data_style(&mut self, id: u32) -> Option<String> {
        if let Some(n) = self.written_data.get(&id) {
            return Some(n.clone());
        }
        let n = format!("N{id}");
        let x = self.data_xml(&n, id)?;
        self.auto.push_str(&x);
        self.written_data.insert(id, n.clone());
        Some(n)
    }

    /// The style of numbers without a format.
    fn general(&mut self) -> String {
        if !std::mem::replace(&mut self.with_general, true) {
            self.auto.push_str("<number:number-style style:name=\"N0\"><number:number number:min-integer-digits=\"1\"/></number:number-style>");
        }
        "N0".into()
    }

    fn cell_styles_xml(&mut self) -> String {
        let mut o = String::new();
        self.gather_looks();
        for i in 1..self.xfs.len() {
            if let Some(k) = self.xfs[i].plain.filter(|_| self.used[i]) {
                self.used[k] = true;
            }
        }
        for i in 1..self.xfs.len() {
            if !self.used[i] {
                continue;
            }
            let x = self.xfs[i].clone();
            let on = self.named.at(&x);
            // It undoes the one of its named style.
            let data = self.data_style(x.format).or_else(|| on.is_some_and(|k| self.data_xml("N", self.named.format(k)).is_some()).then(|| self.general()));
            o.push_str(&format!("<style:style style:name=\"ce{i}\" style:family=\"table-cell\" style:parent-style-name=\"{}\"", self.parent_style(&x)));
            if let Some(d) = data {
                o.push_str(&format!(" style:data-style-name=\"{d}\""));
            }
            match x.plain {
                Some(0) => o.push_str(" ro:plain=\"Default\""),
                Some(k) => o.push_str(&format!(" ro:plain=\"ce{k}\"")),
                None => {}
            }
            o.push('>');
            o.push_str(&super::cell_kept::xml(&self.looks_on(&x, on)));
            o.push_str("</style:style>");
        }
        o
    }

    /// `held`: the width was given by hand.
    fn col_style(&mut self, width_pt: f64, brk: bool, held: bool) -> String {
        let k = cm(width_pt);
        let n = self.col_styles.len() + 1;
        let e = self.col_styles.entry(format!("{k}{brk}{held}")).or_insert_with(|| format!("co{n}")).clone();
        if self.col_styles.len() == n {
            let b = if brk { "page" } else { "auto" };
            let fits = format!(" style:use-optimal-column-width=\"{}\"", !held);
            self.auto.push_str(&format!("<style:style style:name=\"{e}\" style:family=\"table-column\"><style:table-column-properties fo:break-before=\"{b}\" style:column-width=\"{k}\"{fits}/></style:style>"));
        }
        e
    }

    fn row_style(&mut self, height_pt: f64, fixed: bool) -> String {
        self.row_style_with(Some(height_pt), fixed, false)
    }
    /// Without a height, the row keeps the default one: only the page break is said.
    fn row_style_with(&mut self, height_pt: Option<f64>, fixed: bool, brk: bool) -> String {
        let k = format!("{}{}{}", height_pt.map(cm).unwrap_or_default(), fixed, brk);
        let n = self.row_styles.len() + 1;
        let e = self.row_styles.entry(k).or_insert_with(|| format!("ro{n}")).clone();
        if self.row_styles.len() == n {
            let height = height_pt.map(|a| format!(" style:row-height=\"{}\"", cm(a))).unwrap_or_default();
            self.auto.push_str(&format!(
                "<style:style style:name=\"{e}\" style:family=\"table-row\"><style:table-row-properties{height} fo:break-before=\"{}\" style:use-optimal-row-height=\"{}\"/></style:style>",
                if brk { "page" } else { "auto" },
                !fixed
            ));
            self.row_defs.insert(e.clone(), (height_pt, fixed));
        }
        e
    }
    /// The same row style, starting a page.
    fn break_style(&mut self, base: Option<&str>) -> String {
        let (height, fixed) = base.and_then(|b| self.row_defs.get(b).copied()).unwrap_or((None, false));
        self.row_style_with(height, fixed, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn sheet(&mut self, q: &mut Package, index: usize, name: &str, hidden: u8, path: &str, rels: &ooxml::Relationships, area: Option<&String>, titles: Option<&String>, locals: &str) -> Result<(), ooxml::Error> {
        // Not even in the list of hidden sheets.
        let (hidden, buried) = (hidden > 0, hidden == 2);
        // `sheetData` separately; the rest, as a tree.
        q.rows_again();
        let (rest, data) = q.with_rows(path, |r| Around::read(r, PIECE))?;
        let data = &data;
        let w = Node::read(&rest)?;
        drop(rest);
        let mut d = Deco::default();
        for m in w.child("mergeCells").iter().flat_map(|m| m.all_items("mergeCell")).take(100_000) {
            if let Some(r) = m.attr("ref").and_then(range) {
                if (r.0, r.1) != (r.2, r.3) {
                    d.merged.push(r);
                }
            }
        }
        for h in w.child("hyperlinks").iter().flat_map(|m| m.all_items("hyperlink")).take(10_000) {
            let Some(p) = h.attr("ref").and_then(pos) else { continue };
            let outside = h.rel("id").and_then(|i| rels.get(i)).map(|r| r.target.clone());
            let target = match (outside, h.attr("location")) {
                (Some(u), Some(l)) => crate::slides::links::file_to_odf(&u).unwrap_or(u) + "#" + &l,
                (Some(u), None) => crate::slides::links::file_to_odf(&u).unwrap_or(u),
                (None, Some(l)) => link_target(&format!("#{l}")),
                _ => continue,
            };
            let mut link = format!(" xlink:href=\"{}\"", escaped(&target));
            if let Some(t) = h.attr("tooltip") {
                let mut t = t.to_string();
                ooxml::unescape(&mut t);
                link.push_str(&format!(" office:title=\"{}\"", escaped(&t)));
            }
            d.links.insert(p, link);
        }
        // Comments.
        for r in rels.values().filter(|r| r.kind == "comments") {
            // As many as a tree has room for.
            let Ok(n) = q.xml(&r.target) else {
                self.warning("Algunas notas no se han podido leer: no están en el ODS.");
                continue;
            };
            let authors: Vec<String> = n.child("authors").iter().flat_map(|a| a.all_items("author")).map(|a| a.text.clone()).collect();
            for c in n.child("commentList").iter().flat_map(|l| l.all_items("comment")) {
                let Some(p) = c.attr("ref").and_then(pos) else { continue };
                let (t, rich) = c.child("text").map(|x| self.si(x)).unwrap_or_default();
                if let Some(r) = rich {
                    d.rich_comments.insert(p, r);
                }
                let author = c.num::<usize>("authorId").and_then(|i| authors.get(i)).cloned().unwrap_or_default();
                d.comments.insert(p, (author, t));
                if let Some(w) = c.attr("date").filter(|w| w.len() <= 40) {
                    let mut w = w.to_string();
                    ooxml::unescape(&mut w);
                    d.dates.insert(p, w);
                }
            }
        }
        // Those with answers: all that was said, in one note.
        let mut parts: Vec<&str> = rels.values().filter(|r| r.kind == "threadedComment" && !r.external).map(|r| r.target.as_str()).collect();
        if !parts.is_empty() {
            parts.light_sort();
            parts.dedup();
            let people = ooxml::remarks::people(q);
            if self.persons.is_empty() {
                self.persons = super::threads::persons(q);
            }
            let mut threads = BTreeMap::new();
            for p in parts {
                match q.xml(p) {
                    Ok(n) => {
                        super::threads::to_odf(&n, pos, &mut d.threads);
                        ooxml::remarks::read(&n, &people, pos, &mut threads);
                    }
                    Err(_) => self.warning("Algunas notas no se han podido leer: no están en el ODS."),
                }
            }
            for (p, t) in threads {
                let Some(r) = t.said.first() else { continue };
                d.dates.insert(p, ooxml::when::to_local(&r.date));
                d.rich_comments.remove(&p);
                d.comments.insert(p, (r.author.clone(), t.as_note()));
            }
        }
        let (mut boxes, mut note_looks) = (vec![], BTreeMap::new());
        if !d.comments.is_empty() {
            for r in rels.values().filter(|r| r.kind == "vmlDrawing" && !r.external) {
                let Some(b) = q.part(&r.target).ok().filter(|b| memchr::memmem::find(b, b"Note").is_some()) else { continue };
                let Ok(n) = Node::read(&b) else { continue };
                // From right to left, LibreOffice measures from the other side.
                if !w.path(&["sheetViews", "sheetView"]).is_some_and(|v| matches!(v.attr("rightToLeft"), Some("1" | "true"))) {
                    super::notes::of_vml(&n, &mut boxes);
                }
                super::notes::looks_of_vml(&n, &mut note_looks);
                n.walk(&mut |x| {
                    if x.is("ClientData") && x.attr("ObjectType") == Some("Note") && x.child("Visible").is_some_and(|v| !v.text.trim().eq_ignore_ascii_case("false")) {
                        let of = |k: &str| x.child(k).and_then(|n| n.text.trim().parse::<u32>().ok());
                        d.seen_comments.extend(of("Row").zip(of("Column")));
                    }
                });
            }
        }
        self.pivots(q, name, rels);
        // Validations (including those in `extLst`, which Excel uses for lists from another sheet).
        let mut vals: Vec<(Node, String, Option<String>, Option<String>)> = vec![];
        for v in w.child("dataValidations").iter().flat_map(|x| x.all_items("dataValidation")) {
            let f1 = v.child("formula1").map(|f| f.text.clone());
            let f2 = v.child("formula2").map(|f| f.text.clone());
            vals.push((v.clone(), v.attr("sqref").unwrap_or("").to_string(), f1, f2));
        }
        if let Some(e) = w.child("extLst") {
            e.walk(&mut |x| {
                if x.is("dataValidation") {
                    let f = |k: &str| x.child(k).and_then(|f| f.child("f")).map(|f| f.text.clone());
                    let sq = x.child("sqref").map(|s| s.text.clone()).unwrap_or_default();
                    vals.push((x.clone(), sq, f("formula1"), f("formula2")));
                }
            });
        }
        for (v, sq, f1, f2) in vals {
            let ranges: Vec<_> = sq.split_whitespace().filter_map(range).collect();
            if ranges.is_empty() {
                continue;
            }
            match self.validation(&v, name, ranges[0], f1.as_deref(), f2.as_deref()) {
                Some(n) => {
                    for r in ranges {
                        d.validations.push((r, n.clone()));
                    }
                }
                None => self.warning("Alguna validación de datos no se pudo traducir."),
            }
        }
        if let Some(t) = titles {
            for p in t.split(',') {
                if let Some(r) = range(p) {
                    if r.1 == 0 && r.3 == MAX_COLS - 1 {
                        d.titles = Some((r.0, r.2));
                    }
                }
            }
        }
        for (n, v) in [("rowBreaks", &mut d.breaks.0), ("colBreaks", &mut d.breaks.1)] {
            let cap = if n == "rowBreaks" { MAX_ROWS } else { MAX_COLS };
            v.extend(w.child(n).iter().flat_map(|b| b.all_items("brk")).filter(|b| matches!(b.attr("man"), Some("1" | "true"))).filter_map(|b| b.num::<u32>("id")).filter(|i| *i > 0 && *i < cap).take(2000));
        }
        let filter = w.child("autoFilter").and_then(|a| Some((a, a.attr("ref").and_then(range)?)));
        // The rows that a filter hides. With its buttons only, they are hidden by hand.
        let conditions = |a: &Node, x: Option<&Node>| a.child("filterColumn").is_some() || x.is_some_and(|x| x.all_items("ext").any(|x| x.attr("uri") == Some(ooxml::FILTER_ANY)));
        let mut filters: Vec<(u32, u32)> = match &filter {
            Some((a, r)) => conditions(a, w.child("extLst")).then_some((r.0, r.2)).into_iter().collect(),
            None if w.child("sheetPr").is_some_and(|p| matches!(p.attr("filterMode"), Some("1" | "true"))) => self.lists.get(&index).and_then(|r| range(r)).map(|r| (r.0, r.2)).into_iter().collect(),
            None => vec![],
        };
        if let Some((a, r)) = &filter {
            let base = format!("__Anonymous_Sheet_DB__{index}");
            let own = excel_kept::of_filter(a, None);
            if let Some(w) = super::date_filter::warning(a, own.is_some()) {
                self.warning(w);
            }
            self.add_base(|x, left| database(&base, &excel_kept::attr(&own), "", name, *r, (a, w.child("extLst")), &|i| super::color_filter::color(&x.dxfs, i, &|n| x.color(n)), x.f1904, left));
        }
        // Excel tables: named database ranges, as LibreOffice writes them.
        for t in w.child("tableParts").iter().flat_map(|p| p.all_items("tablePart")).take(1000) {
            let Some(p) = t.rel("id").and_then(|i| rels.get(i)).filter(|r| r.kind == "table").map(|r| r.target.clone()) else { continue };
            let Ok(b) = q.part(&p) else { continue };
            if b.len() > 1 << 20 {
                continue;
            }
            let Ok(t) = Node::read(&b) else { continue };
            let (Some(n), Some(r)) = (t.attr("displayName").or(t.attr("name")), t.attr("ref").and_then(range)) else { continue };
            let mut extra = String::new();
            if t.attr("headerRowCount") == Some("0") {
                extra.push_str(" table:contains-header=\"false\"");
            }
            if t.num::<u32>("totalsRowCount").is_some_and(|k| k > 0) {
                extra.push_str(" calcext:contains-footer=\"true\"");
            }
            let width = r.3 - r.1 + 1;
            let mut inside = String::new();
            if width <= self.table_columns && super::tables::well_written(n) {
                self.table_columns -= width;
                let (a, x) = super::tables_kept::odf(&t, &self.own_tables);
                extra.push_str(&a);
                inside = x;
            }
            if let Some(s) = t.child("tableStyleInfo").and_then(|i| i.attr("name")).filter(|s| !super::tables_kept::built_in(s)) {
                self.warning(match self.own_tables.iter().any(|n| n == s) {
                    true => "Los estilos de tabla propios del libro se guardan, pero otros programas enseñan la tabla sin estilo.",
                    false => "Los estilos de tabla propios del libro no se guardan en ODS: la tabla vuelve sin estilo.",
                });
            }
            let none = Node::default();
            let (a, buttons) = match t.child("autoFilter") {
                Some(a) => (a, true),
                None => (&none, false),
            };
            if conditions(a, t.child("extLst")) {
                let r = a.attr("ref").and_then(range).unwrap_or(r);
                filters.push((r.0, r.2));
            }
            let own = excel_kept::of_filter(a, t.child("sortState"));
            extra.push_str(&excel_kept::attr(&own));
            if let Some(w) = super::date_filter::warning(a, own.as_ref().is_some_and(|s| s.contains("<autoFilter"))) {
                self.warning(w);
            }
            if !buttons {
                extra.push_str(" table:display-filter-buttons=\"false\"");
            }
            self.add_base(|x, left| database(n, &extra, &inside, name, r, (a, t.child("extLst")), &|i| super::color_filter::color(&x.dxfs, i, &|n| x.color(n)), x.f1904, left));
        }

        // Table header: style, print range, columns.
        let pr = w.child("sheetPr");
        let color = pr.and_then(|p| p.child("tabColor")).and_then(|c| self.color(c));
        let view = w.path(&["sheetViews", "sheetView"]);
        let rtl = view.is_some_and(|v| v.attr("rightToLeft").is_some_and(|x| x == "1" || x == "true"));
        if w.child("picture").is_some() {
            self.warning("La imagen de fondo de una hoja no se guarda en ODS.");
        }
        let found = w.child("legacyDrawingHF").and_then(|e| e.rel("id")).and_then(|i| rels.get(i)).filter(|r| !r.external).map(|r| self.logos.0.read(q, &r.target)).unwrap_or_default();
        let master_page = self.page(&w, &found, !d.seen_comments.is_empty());
        let kt = format!("{hidden}{color:?}{rtl}{master_page}");
        let n = self.table_styles.len() + 1;
        let ta = self.table_styles.entry(kt).or_insert_with(|| format!("ta{n}")).clone();
        if self.table_styles.len() == n {
            self.auto.push_str(&format!(
                "<style:style style:name=\"{ta}\" style:family=\"table\" style:master-page-name=\"{master_page}\"><style:table-properties table:display=\"{}\" style:writing-mode=\"{}\"{}/></style:style>",
                !hidden,
                if rtl { "rl-tb" } else { "lr-tb" },
                color.map(|c| format!(" tableooo:tab-color=\"{}\"", hex(c))).unwrap_or_default()
            ));
        }
        self.view(name, view);
        let mut t = String::with_capacity((data.end - data.begin).min(2 * PIECE as u64) as usize);
        t.push_str(&format!("<table:table table:name=\"{}\" table:style-name=\"{ta}\"", escaped(name)));
        if buried {
            t.push_str(" ro:very-hidden=\"true\"");
        }
        // The totals of the groups above or to the left, which ODF does not say.
        let before = |k: &str| pr.and_then(|p| p.child("outlinePr")).is_some_and(|o| matches!(o.attr(k), Some("0" | "false")));
        if before("summaryBelow") {
            t.push_str(" ro:totals-above=\"true\"");
        }
        if before("summaryRight") {
            t.push_str(" ro:totals-left=\"true\"");
        }
        let protection = w.child("sheetProtection").filter(|p| matches!(p.attr("sheet"), Some("1" | "true")));
        if let Some(p) = protection {
            t.push_str(" table:protected=\"true\"");
            let (k, lost) = super::protection::odf_keys(p, false);
            t.push_str(&k);
            if lost {
                self.warning("La contraseña de una hoja protegida en Excel solo la pide RustyOffice: en otros programas la hoja sigue protegida, pero se puede desproteger sin ella.");
            }
        }
        if let Some(z) = area {
            let v: Vec<String> = z.split(',').filter_map(range).map(|r| range_address(name, &r)).collect();
            if !v.is_empty() {
                t.push_str(&format!(" table:print-ranges=\"{}\"", escaped(&v.join(" "))));
            }
        }
        if area.is_none() && w.child("pageSetup").is_some_and(|p| p.plain_attr("ro:unprinted") == Some("true")) {
            t.push_str(" table:print=\"false\"");
        }
        let own = excel_kept::of_sheet(&w);
        t.push_str(&excel_kept::attr(&own));
        t.push('>');
        if let Some(p) = protection {
            t.push_str(&super::protection::odf_permissions(p));
        }
        if w.child("protectedRanges").is_some() {
            self.warning(match own.is_some_and(|s| s.contains("<protectedRange ")) {
                true => "Los rangos con permiso de una hoja protegida se guardan, pero otros programas no los enseñan.",
                false => "Los rangos con permiso de una hoja protegida no se guardan en ODS.",
            });
        }
        // Images.
        let format = w.child("sheetFormatPr");
        let default_fixed = format.is_some_and(|f| matches!(f.attr("customHeight"), Some("1" | "true")));
        let default_height = format.and_then(|f| f.num::<f64>("defaultRowHeight")).filter(|h| *h > 0. && *h < 410.).unwrap_or(15.);
        // Rows that are not in the file are hidden.
        let default_hidden = format.is_some_and(|f| matches!(f.attr("zeroHeight"), Some("1" | "true")));
        if self.row_default.is_none() && !default_fixed {
            self.row_default = Some(default_height);
        }
        let default_row = if default_fixed || self.row_default.is_none_or(|h| (h - default_height).abs() > SAME_HEIGHT) { Some(self.row_style(default_height, default_fixed)) } else { None };
        let default_width_pt = format
            .and_then(|f| f.num::<f64>("defaultColWidth"))
            .map(|w| w * self.digit)
            .or_else(|| format.and_then(|f| f.num::<f64>("baseColWidth")).map(|b| ooxml::digits::usual(b, self.digit)))
            .unwrap_or(ooxml::digits::usual(8., self.digit))
            * 0.75;
        let mut cols: Vec<(u32, u32, f64, bool, usize)> = vec![];
        // Those with a width given by hand.
        let mut held: Vec<(u32, u32)> = vec![];
        for c in w.child("cols").iter().flat_map(|c| c.all_items("col")) {
            let (Some(a), Some(z)) = (c.num::<u32>("min"), c.num::<u32>("max")) else { continue };
            if a == 0 || z < a || a > MAX_COLS {
                continue;
            }
            let width = c.num::<f64>("width").filter(|w| w.is_finite() && *w >= 0.).map_or(default_width_pt, |w| w * self.digit * 0.75);
            let says = |k| c.attr(k).is_some_and(|x| x == "1" || x == "true");
            if says("customWidth") && !says("bestFit") {
                held.push((a - 1, z));
            }
            cols.push((a - 1, z.min(MAX_COLS), width, c.attr("hidden").is_some_and(|h| h == "1" || h == "true"), c.num("style").unwrap_or(0)));
        }
        cols.light_sort_by_key(|c| c.0);
        held.light_sort();
        if !boxes.is_empty() {
            let columns = super::notes::Columns::new(cols.iter().map(|c| (c.0, c.1, if c.3 { 0. } else { c.2 })), default_width_pt);
            let heights = row_heights(q, path, data, default_height, default_hidden);
            // By their place, so that the styles come out always in the same order.
            boxes.light_sort_by_key(|x| x.0);
            for (p, a) in &boxes {
                let Some(r) = a.rect(|c| columns.left(c), |f| heights.top(f)) else { continue };
                let n = self.note_styles.len() + 1;
                let look = note_looks.remove(p).unwrap_or_default();
                let style = self.note_styles.entry(short(r[3]) + &look.paint).or_insert_with(|| {
                    let name = format!("note{n}");
                    self.auto.push_str(&super::notes::style(&name, Some(r[3]), &look.paint));
                    name
                });
                d.comment_boxes.insert(*p, format!(" draw:style-name=\"{style}\"{}{}", look.said, super::notes::to_odf(&r)));
            }
        }
        for (p, look) in note_looks {
            let n = self.note_styles.len() + 1;
            let mut style = String::new();
            if !look.paint.is_empty() {
                style = self.note_styles.entry(look.paint.clone()).or_insert_with(|| {
                    let name = format!("note{n}");
                    self.auto.push_str(&super::notes::style(&name, None, &look.paint));
                    name
                }).clone();
                style = format!(" draw:style-name=\"{style}\"");
            }
            d.comment_boxes.insert(p, style + &look.said);
        }
        let mut shapes = String::new();
        if let Some(drawing) = w.child("drawing").and_then(|x| x.rel("id")).and_then(|i| rels.get(i)) {
            let drawing = drawing.target.clone();
            let heights = row_heights(q, path, data, default_height, default_hidden);
            shapes = self.drawing(q, &drawing, name, &mut d.frames, &cols, default_width_pt, &heights);
        }
        if let Some(r) = w.child("legacyDrawing").and_then(|x| x.rel("id")).and_then(|i| rels.get(i)).filter(|r| !r.external) {
            let mut v = ooxml::form_controls::read(q, &r.target, &rels, w.child("controls").or_else(|| w.all_items("AlternateContent").find(|a| a.find("controls").is_some()))).unwrap_or_default();
            let lines: Vec<_> = v.extract_if(.., |c| c.signature.is_some()).collect();
            if !lines.is_empty() {
                let heights = row_heights(q, path, data, default_height, default_hidden);
                for (i, c) in lines.iter().enumerate() {
                    let (cell, place) = over_cells(c, name, 30_000 + i, &cols, default_width_pt, &heights);
                    let x = self.signature_line(c);
                    d.frames.entry(cell).or_default().push_str(&format!("<draw:frame{place} draw:style-name=\"grFrame\" draw:name=\"{}\">{x}</draw:frame>", escaped(&format!("{} {}", ooxml::word("Imagen"), i + 1))));
                }
            }
            if !v.is_empty() {
                self.controls += 1;
                let id = format!("control{}", self.controls);
                t.push_str(&super::controls::forms(&mut v, name, &id));
                let heights = row_heights(q, path, data, default_height, default_hidden);
                for (i, c) in v.iter().enumerate() {
                    let (cell, place) = over_cells(c, name, i, &cols, default_width_pt, &heights);
                    let n = i + 1;
                    d.frames.entry(cell).or_default().push_str(&format!("<draw:control{place} draw:name=\"{id}_{n}\" draw:control=\"{id}_{n}\"/>"));
                }
            }
        }
        if let Some(list) = w.child("oleObjects").or_else(|| w.all_items("AlternateContent").find(|a| a.find("oleObjects").is_some())) {
            let old = w.child("legacyDrawing").and_then(|x| x.rel("id")).and_then(|i| rels.get(i)).filter(|r| !r.external);
            let ooxml::sheet_objects::Found { objects: v, missed, unseen } = ooxml::sheet_objects::read(q, old.map(|r| &*r.target), &rels, list, &mut self.previews.0);
            if missed || unseen {
                self.warning(crate::objects::UNSEEN);
            }
            let heights = row_heights(q, path, data, default_height, default_hidden);
            for (i, c) in v.iter().enumerate() {
                let (cell, place) = over_cells(c, name, 20_000 + i, &cols, default_width_pt, &heights);
                if let Some(x) = self.object(q, c) {
                    d.frames.entry(cell).or_default().push_str(&format!("<draw:frame{place} draw:style-name=\"grFrame\" draw:name=\"{}\">{x}</draw:frame>", escaped(&format!("{} {}", ooxml::word("Objeto"), self.placed_objects))));
                }
            }
            // Those that are left out when it is opened again.
            let frames = |x: &str| x.matches("<draw:frame").count();
            if !v.is_empty() && (frames(&shapes) + d.frames.values().map(|x| frames(x)).sum::<usize>() > super::read_ods::MAX_FLOATING || self.charts.len() + self.placed_objects > crate::chart::MAX_CHARTS) {
                self.warning("Hay demasiados objetos sobre las celdas: al volver a abrir el ODS faltarán algunos.");
            }
        }
        if !self.in_cells.is_empty() {
            self.cell_pictures(q, path, data, name, &mut d, &cols, default_width_pt, &|q| row_heights(q, path, data, default_height, default_hidden));
        }
        // Before anything else of the cell.
        for (p, x) in self.sources.of(index) {
            d.frames.entry(p).or_default().insert_str(0, &x);
        }
        if !shapes.is_empty() {
            t.push_str(&format!("<table:shapes>{shapes}</table:shapes>"));
        }
        let mut outline: Vec<super::outline::Stretch> = w
            .child("cols")
            .iter()
            .flat_map(|c| c.all_items("col"))
            .filter_map(|c| Some((c.num::<u32>("min")?.checked_sub(1)?, c.num::<u32>("max")?.min(MAX_COLS), c.num::<u32>("outlineLevel").filter(|n| *n > 0)?, matches!(c.attr("hidden"), Some("1" | "true")))))
            .collect();
        outline.light_sort_by_key(|c| c.0);
        let mut marks: Vec<u32> = w.child("cols").iter().flat_map(|c| c.all_items("col")).filter(|c| matches!(c.attr("collapsed"), Some("1" | "true"))).filter_map(|c| c.num::<u32>("min")?.checked_sub(1)).collect();
        marks.light_sort();
        let mut groups = super::outline::Groups::new(&outline, &marks);
        // Columns, with the column header if it is a print-titles range.
        let mut col = 0;
        let def = default_width_pt;
        let title_cols = titles.and_then(|t| t.split(',').filter_map(range).find(|r| r.0 == 0 && r.2 == MAX_ROWS - 1).map(|r| (r.1, r.3)));
        let mut pieces: Vec<(u32, u32, f64, bool, usize)> = vec![];
        for (a, z, w, o, s) in cols {
            if a < col {
                continue;
            }
            if a > col {
                pieces.push((col, a, def, false, 0));
            }
            pieces.push((a, z, w, o, s));
            col = z;
        }
        if col < MAX_COLS {
            pieces.push((col, MAX_COLS, def, false, 0));
        }
        // Split at the print-titles range and at the page breaks.
        let mut points: Vec<u32> = title_cols.map(|(a, z)| vec![a, z + 1]).unwrap_or_default();
        points.extend(groups.edges());
        points.extend(d.breaks.1.iter().flat_map(|k| [*k, k + 1]));
        if !points.is_empty() {
            let mut v = vec![];
            for p in pieces {
                let mut cuts = vec![p.0, p.1];
                cuts.extend(points.iter().copied().filter(|k| *k > p.0 && *k < p.1));
                cuts.light_sort();
                cuts.dedup();
                for w in cuts.windows(2) {
                    v.push((w[0], w[1], p.2, p.3, p.4));
                }
            }
            pieces = v;
        }
        for (a, z, w, o, s) in pieces {
            let e = self.col_style(w, d.breaks.1.contains(&a), held.get(held.partition_point(|x| x.1 <= a)).is_some_and(|x| x.0 <= a));
            let titles = title_cols.is_some_and(|tc| tc.0 < a && a <= tc.1);
            if groups.changes(a) {
                // The header goes inside the groups.
                if titles {
                    t.push_str("</table:table-header-columns>");
                }
                groups.reach(a, "column", &mut t);
                if titles {
                    t.push_str("<table:table-header-columns>");
                }
            }
            if title_cols.is_some_and(|tc| tc.0 == a) {
                t.push_str("<table:table-header-columns>");
            }
            t.push_str(&format!("<table:table-column table:style-name=\"{e}\""));
            if z - a > 1 {
                t.push_str(&format!(" table:number-columns-repeated=\"{}\"", z - a));
            }
            if o {
                t.push_str(" table:visibility=\"collapse\"");
            }
            let st = self.cell_style(s).map_or_else(|| "Default".into(), |i| format!("ce{i}"));
            t.push_str(&format!(" table:default-cell-style-name=\"{st}\"/>"));
            if title_cols.is_some_and(|tc| tc.1 + 1 == z) {
                t.push_str("</table:table-header-columns>");
            }
        }
        groups.reach(u32::MAX, "column", &mut t);
        // Rows.
        let mut merge_order: Vec<usize> = (0..d.merged.len()).collect();
        merge_order.light_sort_by_key(|i| d.merged[*i].0);
        let mut validation_order: Vec<usize> = (0..d.validations.len()).collect();
        validation_order.light_sort_by_key(|i| d.validations[*i].0 .0);
        let mut e = WriteState {
            d: &d,
            comb: vec![],
            vals: vec![],
            next_merge: 0,
            next_validation: 0,
            merge_order,
            validation_order,
            row_style: None,
            matrices: vec![],
            default_row,
            default_hidden,
            titles_open: false,
            filters,
            styled_cols: vec![],
            groups: if data.outlined {
                q.rows_again();
                q.with_rows(path, |r| Ok(super::outline::Groups::of_rows(&mut data.of(r)?)))?
            } else {
                Default::default()
            },
        };
        let styled_cols: Vec<(u32, u32, usize)> =
            w.child("cols").iter().flat_map(|c| c.all_items("col")).filter_map(|c| Some((c.num::<u32>("min")?.checked_sub(1)?, c.num::<u32>("max")?, c.num::<usize>("style").filter(|s| *s > 0)?))).collect();
        e.styled_cols = styled_cols.iter().map(|c| (c.0, c.1)).collect();
        let mut next = 0u32;
        if data.begin < data.end {
            q.rows_again();
            q.with_rows(path, |r| self.rows(&mut data.of(r)?, &mut t, &mut e, &mut next, default_height, &styled_cols))?;
        }
        // What is left of merged ranges, validations and comments after the last row.
        let close_deco = d
            .merged
            .iter()
            .map(|r| r.2 + 1)
            .chain(d.validations.iter().map(|v| v.0 .2 + 1))
            .chain(d.comments.keys().map(|k| k.0 + 1))
            .chain(d.frames.keys().map(|k| k.0 + 1))
            .chain(d.titles.map(|t| t.1 + 1))
            .chain(d.breaks.0.iter().next_back().map(|k| k + 1))
            .max()
            .unwrap_or(0)
            .min(MAX_ROWS);
        // The rest of the rows, when they are not as those of other sheets.
        let close_deco = if e.default_row.is_some() || e.default_hidden || !e.styled_cols.is_empty() { MAX_ROWS } else { close_deco };
        if close_deco > next {
            self.gaps(&mut t, &mut e, next, close_deco, &styled_cols);
        }
        self.close_edges();
        if e.titles_open {
            t.push_str("</table:table-header-rows>");
        }
        e.groups.reach(u32::MAX, "row", &mut t);
        if !locals.is_empty() {
            t.push_str(&format!("<table:named-expressions>{locals}</table:named-expressions>"));
        }
        let cf = self.conditional(&w, name);
        if !cf.is_empty() {
            t.push_str(&format!("<calcext:conditional-formats>{cf}</calcext:conditional-formats>"));
        }
        if let Some(e) = w.child("extLst") {
            t.push_str(&super::sparklines::odf(e, name, &|c| self.color(c)));
        }
        t.push_str("</table:table>");
        if self.custom_views.sheet(index, name, &w) {
            self.warning("En las vistas personalizadas, los filtros por color no se guardan en ODS.");
        }
        if let Some(e) = w.child("scenarios") {
            let tables = super::scenarios::odf(e, name, &mut self.table_names);
            if !tables.is_empty() && !self.auto.contains("\"ta_scenario\"") {
                self.auto.push_str("<style:style style:name=\"ta_scenario\" style:family=\"table\"><style:table-properties table:display=\"false\"/></style:style>");
            }
            t.push_str(&tables);
        }
        self.tables.0.push(t.as_bytes())
    }

    fn view(&mut self, name: &str, v: Option<&Node>) {
        let mut o = format!("<config:config-item-map-entry config:name=\"{}\">", escaped(name));
        let item = |o: &mut String, k: &str, t: &str, v: &str| o.push_str(&format!("<config:config-item config:name=\"{k}\" config:type=\"{t}\">{v}</config:config-item>"));
        let mut cursor = (0, 0);
        let (mut frozen, mut origin) = ((0u32, 0u32), (0u32, 0u32));
        let mut zoom = 100;
        let (mut grid, mut formulas) = (true, false);
        // Split window, in pixels (the pane keeps twips).
        let mut division = (0u32, 0u32);
        let mut panes = (0u32, 0u32);
        let mut active = "topLeft";
        let kind = super::print_options::View::of(v);
        let mut pages_zoom = 60;
        if let Some(v) = v {
            // That of the pane in use.
            let pane = v.child("pane").map(|p| p.attr("activePane").unwrap_or("topLeft"));
            active = pane.unwrap_or(active);
            let own = v.all_items("selection").find(|s| pane.is_none_or(|p| s.attr("pane").unwrap_or("topLeft") == p));
            if let Some(c) = own.or_else(|| v.child("selection")).and_then(|s| s.attr("activeCell")).and_then(pos) {
                cursor = c;
            }
            let scale = |k: &str| v.num::<u32>(k).filter(|z| (10..=400).contains(z));
            zoom = scale("zoomScale").unwrap_or(100);
            // Each view has its own, and the one in use says that of the window.
            if kind == super::print_options::View::Normal {
                pages_zoom = scale("zoomScaleSheetLayoutView").unwrap_or(pages_zoom);
            } else {
                pages_zoom = std::mem::replace(&mut zoom, scale("zoomScaleNormal").unwrap_or(100));
            }
            formulas = matches!(v.attr("showFormulas"), Some("1" | "true"));
            grid = v.attr("showGridLines") != Some("0") && v.attr("showGridLines") != Some("false");
            if let Some(o) = v.attr("topLeftCell").and_then(pos) {
                origin = o;
            }
            if let Some(p) = v.child("pane").filter(|p| p.attr("state").is_some_and(|s| s.starts_with("frozen"))) {
                let k = |a: &str| p.num::<f64>(a).unwrap_or(0.).clamp(0., 1000.) as u32;
                frozen = (k("ySplit"), k("xSplit"));
                if let Some(o) = p.attr("topLeftCell").and_then(pos) {
                    origin = o;
                }
            }
            if let Some(p) = v.child("pane").filter(|p| p.attr("state").is_none_or(|s| s == "split")) {
                let k = |a: &str| (p.num::<f64>(a).unwrap_or(0.) / 15.).clamp(0., 20_000.).round() as u32;
                division = (k("ySplit"), k("xSplit"));
                // Where the panes after the split are.
                if let Some(o) = p.attr("topLeftCell").and_then(pos) {
                    panes = o;
                }
            }
        }
        item(&mut o, "CursorPositionX", "int", &cursor.1.to_string());
        item(&mut o, "CursorPositionY", "int", &cursor.0.to_string());
        let (hm, vm) = (if frozen.1 > 0 { 2 } else if division.1 > 0 { 1 } else { 0 }, if frozen.0 > 0 { 2 } else if division.0 > 0 { 1 } else { 0 });
        item(&mut o, "HorizontalSplitMode", "short", &hm.to_string());
        item(&mut o, "VerticalSplitMode", "short", &vm.to_string());
        item(&mut o, "HorizontalSplitPosition", "int", &if hm == 1 { division.1 } else { frozen.1 }.to_string());
        item(&mut o, "VerticalSplitPosition", "int", &if vm == 1 { division.0 } else { frozen.0 }.to_string());
        // The sides that are not split are the bottom and the left ones.
        let active = match (frozen.0 > 0, frozen.1 > 0) {
            (true, true) => 3,
            (true, false) => 2,
            (false, true) => 1,
            _ => (division.1 > 0 && active.ends_with("Right")) as u8 + if division.0 > 0 && active.starts_with("top") { 0 } else { 2 },
        };
        item(&mut o, "ActiveSplitRange", "short", &active.to_string());
        item(&mut o, "PositionLeft", "int", if frozen.1 > 0 { "0".into() } else { origin.1.to_string() }.as_str());
        item(&mut o, "PositionRight", "int", &if frozen.1 > 0 { origin.1.max(frozen.1) } else if division.1 > 0 { panes.1 } else { origin.1 }.to_string());
        item(&mut o, "PositionTop", "int", if frozen.0 > 0 { "0".into() } else { origin.0.to_string() }.as_str());
        item(&mut o, "PositionBottom", "int", &if frozen.0 > 0 { origin.0.max(frozen.0) } else if division.0 > 0 { panes.0 } else { origin.0 }.to_string());
        item(&mut o, "ZoomType", "short", "0");
        item(&mut o, "ZoomValue", "int", &zoom.to_string());
        item(&mut o, "PageViewZoomValue", "int", &pages_zoom.to_string());
        item(&mut o, "ShowGrid", "boolean", if grid { "true" } else { "false" });
        let shown = |k: &str| if v.is_some_and(|v| matches!(v.attr(k), Some("0" | "false"))) { "false" } else { "true" };
        item(&mut o, "ShowZeroValues", "boolean", shown("showZeros"));
        item(&mut o, "HasColumnRowHeaders", "boolean", shown("showRowColHeaders"));
        // Of our own: the format has no word for it, and others skip it.
        if let Some(k) = kind.item() {
            item(&mut o, k, "boolean", "true");
        }
        if name == self.active {
            self.breaks = kind == super::print_options::View::Breaks;
            // LibreOffice has these for the whole workbook.
            for (k, x) in [("ShowZeroValues", "showZeros"), ("HasColumnRowHeaders", "showRowColHeaders")] {
                if shown(x) == "false" {
                    self.hides.push_str(&format!("<config:config-item config:name=\"{k}\" config:type=\"boolean\">false</config:config-item>"));
                }
            }
        }
        if formulas {
            item(&mut o, "ShowFormulas", "boolean", "true");
        }
        o.push_str("</config:config-item-map-entry>");
        self.views.push_str(&o);
    }

    fn rows(&mut self, data: &mut dyn std::io::Read, t: &mut String, e: &mut WriteState, next: &mut u32, default_height: f64, styled_cols: &[(u32, u32, usize)]) -> Result<(), ooxml::Error> {
        let mut l = Reader::new(data)?;
        // Shared formulas: index → (row, column, text).
        let mut shared: HashMap<u32, (u32, u32, String)> = HashMap::new();
        let mut multiple: Vec<super::data_tables::Table> = vec![];
        let mut cells: Vec<C> = vec![];
        let mut auto_row = 0u32;
        let mut run = Run { left: self.copies.unwrap_or(super::read_ods::MAX_REPEATED_CELLS), ..Default::default() };
        // The XML inside the last row, if the next one may say the same: only without references.
        let (mut same, mut look) = (vec![], true);
        loop {
            match l.next()? {
                Ev::Open if l.name() == b"row" => {
                    let f = l.attr_num::<u32>("r").filter(|r| *r >= 1 && *r <= MAX_ROWS).map_or(auto_row, |r| r - 1);
                    if f < *next {
                        // Unordered or repeated rows: skipped.
                        skip_ooxml(&mut l)?;
                        continue;
                    }
                    auto_row = f + 1;
                    let si = |b: Option<&[u8]>| matches!(b, Some(b"1" | b"true"));
                    let hidden = si(l.attr_bool(b"hidden"));
                    let fixed = si(l.attr_bool(b"customHeight"));
                    let height = l.attr_num::<f64>("ht").filter(|h| *h >= 0. && *h < 410.);
                    let style = if si(l.attr_bool(b"customFormat")) { l.attr_num::<usize>("s") } else { None };
                    let attrs = (hidden, fixed, height, style);
                    if f == *next && f < run.quiet && attrs == run.attrs && !same.is_empty() && run.wide <= run.left && l.skip_if(&same)? {
                        run.left -= run.wide;
                        run.n += 1;
                        *next = f + 1;
                        continue;
                    }
                    run.attrs = attrs;
                    same.clear();
                    if look && l.is_next(b"<c")? && !l.is_next(b"<c r=")? {
                        match l.until(b"</row>", 1 << 16)? {
                            Some(x) => same.extend_from_slice(x),
                            None => look = false,
                        }
                    }
                    cells.clear();
                    let mut col_auto = 0u32;
                    let mut depth = 1;
                    while depth > 0 {
                        let plain = if depth == 1 { l.plain_cell() } else { None };
                        match if plain.is_some() { Ev::Open } else { l.next()? } {
                            Ev::Open if plain.is_some() || l.name() == b"c" && depth == 1 => {
                                let mut c = C { col: col_auto, ..Default::default() };
                                let [place, style, kind, cm] = match &plain {
                                    Some(x) => [Some(l.at(&x.place)), Some(l.at(&x.style)), Some(l.at(&x.kind)), None],
                                    None => l.attrs([b"r", b"s", b"t", b"cm"]),
                                };
                                let place = place.and_then(col_of_ref);
                                if let Some(k) = place {
                                    c.col = k;
                                }
                                col_auto = c.col + 1;
                                c.s = style.and_then(ooxml::xml::number).unwrap_or(0);
                                c.dynamic = !self.arrays.is_empty() && cm.is_some();
                                c.t = match kind {
                                    Some(b"s") => b's',
                                    Some(b"inlineStr") => b'i',
                                    Some(b"str") => b'r',
                                    Some(b"b") => b'b',
                                    Some(b"e") => b'e',
                                    Some(b"d") => b'd',
                                    _ => b'n',
                                };
                                c.picture = plain.is_none() && c.t == b'e' && !self.in_cells.is_empty() && picture_of(&self.in_cells, &l).is_some();
                                if let Some(x) = &plain {
                                    c.f = x.formula.as_ref().map(|r| ooxml::xml::unescape(l.at(r)).into_owned());
                                    x.value.iter().for_each(|r| ooxml::xml::unescape_into(&mut c.v, l.at(r)));
                                    if c.t == b'r' {
                                        ooxml::unescape(&mut c.v);
                                    }
                                }
                                let mut p2 = i32::from(plain.is_none());
                                while p2 > 0 {
                                    match l.next()? {
                                        Ev::Open => match l.name() {
                                            b"v" => {
                                                c.v = l.text_until_end()?;
                                                if c.t == b'r' {
                                                    ooxml::unescape(&mut c.v);
                                                }
                                            }
                                            b"f" => {
                                                let kind = l.attr_bool(b"t").map(|t| t.to_vec());
                                                let si = l.attr_num::<u32>("si");
                                                let r = l.attr("ref").and_then(|r| range(&r));
                                                if kind.as_deref() == Some(b"dataTable") && multiple.len() < 1000 {
                                                    multiple.extend(r.and_then(|r| super::data_tables::Table::read(r, &|k| l.attr(k).map(|v| v.into_owned()))));
                                                }
                                                let text = l.text_until_end()?;
                                                match kind.as_deref() {
                                                    Some(b"shared") => {
                                                        let Some(si) = si else { continue };
                                                        if !text.trim().is_empty() {
                                                            shared.insert(si, (f, c.col, text.clone()));
                                                            c.f = Some(text);
                                                        } else if let Some((bf, bc, tx)) = shared.get(&si) {
                                                            c.f = Some(format!("\u{0}{}\u{0}{}\u{0}{tx}", f as i64 - *bf as i64, c.col as i64 - *bc as i64));
                                                        }
                                                    }
                                                    Some(b"array") => {
                                                        if let Some(r) = r {
                                                            c.matrix = Some((r.2 - r.0 + 1, r.3 - r.1 + 1));
                                                        }
                                                        c.f = Some(text);
                                                    }
                                                    Some(b"dataTable") => {}
                                                    _ => c.f = Some(text),
                                                }
                                            }
                                            b"is" => {
                                                let n = l.passing_node()?;
                                                c.rich = Some(n);
                                            }
                                            _ => {
                                                skip_ooxml(&mut l)?;
                                            }
                                        },
                                        Ev::Close => p2 -= 1,
                                        Ev::End => return Err(ooxml::Error::Corrupt("XML incompleto".into())),
                                        Ev::Text => {}
                                    }
                                }
                                if c.picture {
                                    (c.t, c.f) = (b'n', None);
                                    c.v.clear();
                                }
                                if let Some(x) = multiple.iter().find_map(|t| t.formula(f, c.col)) {
                                    c.f = Some(x);
                                }
                                // It only fills a gap.
                                if place.is_none() && c.s == 0 && c.v.is_empty() && c.f.is_none() && c.rich.is_none() {
                                    continue;
                                }
                                if c.col < MAX_COLS && cells.last().is_none_or(|u: &C| u.col < c.col) {
                                    cells.push(c);
                                }
                            }
                            Ev::Open => {
                                skip_ooxml(&mut l)?;
                            }
                            Ev::Close => depth -= 1,
                            Ev::End => return Err(ooxml::Error::Corrupt("XML incompleto".into())),
                            Ev::Text => {}
                        }
                    }
                    if f > *next {
                        run.end(t);
                        self.gaps(t, e, *next, f, styled_cols);
                    }
                    let height_style = match (height, fixed) {
                        (Some(a), true) => Some(self.row_style(a, true)),
                        (Some(a), false) if (a - default_height).abs() > SAME_HEIGHT => Some(self.row_style(a, false)),
                        _ => e.default_row.clone(),
                    };
                    // Without format, that is not the one of its columns.
                    e.row_style = style.and_then(|s| self.cell_style(s).or((s == 0 && !e.styled_cols.is_empty()).then_some(0)));
                    let begin = t.len();
                    let wide = cells.last().map_or(0, |c| c.col as u64 + 1);
                    self.row(t, e, f, 1, height_style.as_deref(), hidden, &mut cells);
                    run.wide = wide;
                    let quiet = run.add(t, begin) && !hidden && multiple.is_empty() && e.d.links.is_empty();
                    run.quiet = if quiet { Self::same_until(e, f, MAX_ROWS) } else { 0 };
                    e.row_style = None;
                    *next = f + 1;
                    // Nobody looks at what is before the last row.
                    if t.len() >= PIECE {
                        self.tables.0.push(&t.as_bytes()[..run.begin])?;
                        t.drain(..run.begin);
                        run.begin = 0;
                    }
                }
                Ev::End => break,
                _ => {}
            }
        }
        run.end(t);
        self.copies = Some(run.left);
        Ok(())
    }

    /// Advances the active merged ranges and validations up to row `f`.
    fn activate_ranges(e: &mut WriteState, f: u32) {
        let d = e.d;
        while e.next_merge < e.merge_order.len() && d.merged[e.merge_order[e.next_merge]].0 <= f {
            e.comb.push(e.merge_order[e.next_merge]);
            e.next_merge += 1;
        }
        e.comb.retain(|i| d.merged[*i].2 >= f);
        while e.next_validation < e.validation_order.len() && d.validations[e.validation_order[e.next_validation]].0 .0 <= f {
            e.vals.push(e.validation_order[e.next_validation]);
            e.next_validation += 1;
        }
        e.vals.retain(|i| d.validations[*i].0 .2 >= f);
    }

    /// How far everything over the cells stays as it is in row `f`, up to `until`.
    fn same_until(e: &WriteState, f: u32, until: u32) -> u32 {
        let d = e.d;
        let mut end = until.min(e.groups.next_edge(f));
        if let Some(i) = e.merge_order.get(e.next_merge) {
            end = end.min(d.merged[*i].0);
        }
        if let Some(i) = e.validation_order.get(e.next_validation) {
            end = end.min(d.validations[*i].0 .0);
        }
        for i in &e.vals {
            end = end.min(d.validations[*i].0 .2 + 1);
        }
        if let Some(((cf, _), _)) = d.comments.range((f, 0)..).next() {
            end = end.min(*cf);
        }
        if let Some(((cf, _), _)) = d.frames.range((f, 0)..).next() {
            end = end.min(*cf);
        }
        if let Some((a, b)) = d.titles {
            for k in [a, b + 1] {
                if k > f {
                    end = end.min(k);
                }
            }
        }
        if let Some(k) = d.breaks.0.range(f + 1..).next() {
            end = end.min(*k);
        }
        // Inside merged ranges the rows are alike (covered cells) until one of them ends; the
        // row where one starts has its spanning cell.
        for i in &e.comb {
            end = end.min(d.merged[*i].2.saturating_add(1));
        }
        end
    }

    /// Rows without cells from `from` to `until` (excluded), in repeated blocks when possible.
    fn gaps(&mut self, t: &mut String, e: &mut WriteState, from: u32, until: u32, styled_cols: &[(u32, u32, usize)]) {
        let _ = styled_cols;
        let mut f = from;
        while f < until {
            Self::activate_ranges(e, f);
            let d = e.d;
            let end = Self::same_until(e, f, until);
            let end = end.max(f + 1);
            let starts = e.comb.iter().any(|i| d.merged[*i].0 == f);
            let single = starts || d.comments.range((f, 0)..(f + 1, 0)).next().is_some() || d.frames.range((f, 0)..(f + 1, 0)).next().is_some() || d.breaks.0.contains(&f);
            let n = if single { 1 } else { end - f };
            let mut empty = vec![];
            let style = e.default_row.clone();
            self.row(t, e, f, n, style.as_deref(), e.default_hidden, &mut empty);
            f += n;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, t: &mut String, e: &mut WriteState, f: u32, rep: u32, style: Option<&str>, hidden: bool, cells: &mut [C]) {
        Self::activate_ranges(e, f);
        self.merged_edges(e, f, cells);
        let d = e.d;
        if e.groups.changes(f) {
            // The header goes inside the groups.
            if e.titles_open {
                t.push_str("</table:table-header-rows>");
            }
            e.groups.reach(f, "row", t);
            if e.titles_open {
                t.push_str("<table:table-header-rows>");
            }
        }
        if let Some((a, _)) = d.titles {
            if a == f && !e.titles_open {
                t.push_str("<table:table-header-rows>");
                e.titles_open = true;
            }
        }
        t.push_str("<table:table-row");
        let brk = d.breaks.0.contains(&f).then(|| self.break_style(style));
        if let Some(s) = brk.as_deref().or(style) {
            t.push_str(&format!(" table:style-name=\"{s}\""));
        }
        if rep > 1 {
            t.push_str(" table:number-rows-repeated=\"");
            push_num(t, rep);
            t.push('"');
        }
        if hidden {
            let filtered = e.filters.iter().any(|(a, b)| f > *a && f <= *b);
            t.push_str(if filtered { " table:visibility=\"filter\"" } else { " table:visibility=\"collapse\"" });
        }
        t.push('>');
        let mut col = 0u32;
        let mut k = 0;
        let mut written = false;
        loop {
            let next_cell = cells.get(k).map_or(u32::MAX, |c| c.col);
            if col == next_cell {
                let c = std::mem::take(&mut cells[k]);
                self.cell(t, e, f, &c);
                written = true;
                col += 1;
                k += 1;
                continue;
            }
            // Gap up to the next cell or the next change of decoration.
            let mut end = next_cell;
            let mut cut = |a: u32, b: u32| {
                if a > col {
                    end = end.min(a);
                } else if b + 1 > col {
                    end = end.min(b + 1);
                }
            };
            for i in &e.comb {
                let r = d.merged[*i];
                cut(r.1, r.1);
                cut(r.1, r.3);
            }
            for i in &e.vals {
                let r = d.validations[*i].0;
                cut(r.1, r.3);
            }
            for ((_, cc), _) in d.comments.range((f, col)..(f + 1, 0)) {
                cut(*cc, *cc);
            }
            for ((_, cc), _) in d.frames.range((f, col)..(f + 1, 0)) {
                cut(*cc, *cc);
            }
            if e.row_style.is_some() {
                end = end.min(MAX_COLS);
            }
            if end == u32::MAX {
                // An empty cell takes the format of its column only if it is there.
                end = e.styled_cols.iter().map(|x| x.1.min(MAX_COLS)).max().filter(|x| *x > col).unwrap_or(end);
            }
            if end == u32::MAX || col >= MAX_COLS {
                break;
            }
            let n = end.min(MAX_COLS) - col;
            if n == 0 {
                break;
            }
            let is_blank = C { col, ..Default::default() };
            self.repeated_cell(t, e, f, &is_blank, n, false);
            written = true;
            col += n;
        }
        if !written {
            t.push_str("<table:table-cell/>");
        }
        t.push_str("</table:table-row>");
        if let Some((_, b)) = d.titles {
            if b < f + rep && e.titles_open {
                t.push_str("</table:table-header-rows>");
                e.titles_open = false;
            }
        }
    }

    fn cell(&mut self, t: &mut String, e: &mut WriteState, f: u32, c: &C) {
        self.repeated_cell(t, e, f, c, 1, true);
    }

    /// Writes a cell (or `n` identical empty ones) with whatever applies: merge, validation, comment.
    /// `there`, the workbook has it and not only its place.
    fn repeated_cell(&mut self, t: &mut String, e: &mut WriteState, f: u32, c: &C, n: u32, there: bool) {
        let d = e.d;
        let col = c.col;
        let comb = e.comb.iter().map(|i| d.merged[*i]).find(|r| col >= r.1 && col <= r.3);
        let covered = comb.is_some_and(|r| (r.0, r.1) != (f, col));
        t.push_str(if covered { "<table:covered-table-cell" } else { "<table:table-cell" });
        let is_blank = c.v.is_empty() && c.f.is_none() && c.rich.is_none();
        let style = if !there { e.row_style } else { self.cell_style(c.s) };
        // An Excel cell with style 0 does not inherit its row's nor its column's style, as it would in ODF.
        let style = style.or_else(|| (there && (e.row_style.is_some() || e.styled_cols.iter().any(|x| col >= x.0 && col < x.1))).then_some(0));
        match style {
            Some(0) => t.push_str(" table:style-name=\"Default\""),
            Some(s) => {
                t.push_str(" table:style-name=\"ce");
                push_num(t, s as u32);
                t.push('"');
            }
            None => {}
        }
        if n > 1 {
            t.push_str(" table:number-columns-repeated=\"");
            push_num(t, n);
            t.push('"');
        }
        if let Some(r) = comb.filter(|r| (r.0, r.1) == (f, col)) {
            t.push_str(&format!(" table:number-columns-spanned=\"{}\" table:number-rows-spanned=\"{}\"", r.3 - r.1 + 1, r.2 - r.0 + 1));
        }
        if let Some(v) = e.vals.iter().map(|i| &d.validations[*i]).find(|v| col >= v.0 .1 && col <= v.0 .3) {
            t.push_str(&format!(" table:content-validation-name=\"{}\"", v.1));
        }
        let comment = d.comments.get(&(f, col));
        let frames = d.frames.get(&(f, col));
        if is_blank && comment.is_none() && frames.is_none() {
            t.push_str("/>");
            return;
        }
        // Formula. One that cannot be written.
        let mut lost = None;
        if let Some(fx) = &c.f {
            let r = if let Some(rest) = fx.strip_prefix('\u{0}') {
                let mut p = rest.splitn(3, '\u{0}');
                let df: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let dc: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                formulas::to_odf_with(p.next().unwrap_or(""), df, dc, &|r| self.books.reference(r))
            } else {
                // Another program does not know what `A1#` is.
                let plain = if self.arrays.is_empty() { None } else { super::arrays::resolved(fx, &self.current, &self.arrays) };
                if let (Some(_), Ok(x)) = (&plain, formulas::to_odf_with(fx, 0, 0, &|r| self.books.reference(r))) {
                    t.push_str(" ro:source=\"");
                    xml_escape(t, &x);
                    t.push('"');
                }
                formulas::to_odf_with(plain.as_ref().unwrap_or(fx), 0, 0, &|r| self.books.reference(r))
            };
            match r {
                Ok(x) => {
                    if c.dynamic && c.matrix.is_some() {
                        t.push_str(" ro:spill=\"true\"");
                    }
                    self.structured.cell((f, col), t);
                    t.push_str(" table:formula=\"");
                    xml_escape(t, &x);
                    t.push('"');
                    if let Some((fs, cs)) = c.matrix {
                        if fs > 1 || cs > 1 {
                            e.matrices.retain(|m| m.2 >= f);
                            if e.matrices.len() < 1000 {
                                e.matrices.push((f, col, f.saturating_add(fs - 1), col.saturating_add(cs - 1)));
                            }
                        }
                        t.push_str(&format!(" table:number-matrix-columns-spanned=\"{cs}\" table:number-matrix-rows-spanned=\"{fs}\""));
                    }
                }
                Err(m) => {
                    self.warning(&format!("Hay fórmulas que no se pueden guardar en ODS ({m}): se guarda su valor."));
                    lost = Some(fx.rsplit('\u{0}').next().unwrap_or(fx));
                }
            }
        }
        // Value. Numbers go without `text:p`: it is optional and LibreOffice formats it again.
        let link = d.links.get(&(f, col)).map(|s| s.as_str());
        let mut text: Option<std::borrow::Cow<str>> = None;
        let mut rich: Option<Vec<(String, Option<String>)>> = None;
        let mut number = None;
        match c.t {
            b's' => {
                if let Ok(i) = c.v.trim().parse::<u32>() {
                    rich = self.rich_runs.get(&i).cloned();
                    text = self.texts.get(i as usize).map(|s| s.into());
                }
                t.push_str(" office:value-type=\"string\"");
            }
            b'i' => {
                if let Some(n) = &c.rich {
                    let (x, r) = self.si(n);
                    text = Some(x.into());
                    rich = r;
                }
                t.push_str(" office:value-type=\"string\"");
            }
            b'r' => {
                text = Some(c.v.as_str().into());
                t.push_str(" office:value-type=\"string\"");
            }
            b'b' => {
                let v = matches!(c.v.trim(), "1" | "true" | "TRUE");
                if self.xfs.get(c.s).is_some_and(|x| x.checkbox) {
                    self.warning("Las casillas de las celdas se guardan en ODS como VERDADERO o FALSO.");
                }
                t.push_str(if v { " office:value-type=\"boolean\" office:boolean-value=\"true\"" } else { " office:value-type=\"boolean\" office:boolean-value=\"false\"" });
                if link.is_some() {
                    text = Some(if v { "VERDADERO" } else { "FALSO" }.into());
                }
            }
            b'e' => {
                // What is no error would be a formula of any kind.
                let v = Some(c.v.trim()).filter(|v| v.starts_with('#')).unwrap_or("#VALUE!").to_string();
                // What an array leaves is not a formula of its own.
                if c.f.is_none() && !e.matrices.iter().any(|m| (m.0..=m.2).contains(&f) && (m.1..=m.3).contains(&col)) {
                    // An error typed by hand: in ODF it can only be a formula.
                    t.push_str(" table:formula=\"");
                    xml_escape(t, &format!("of:={}", if v == "#N/A" { "NA()".into() } else { v.clone() }));
                    t.push('"');
                }
                t.push_str(" office:value-type=\"float\" office:value=\"0\" calcext:value-type=\"error\"");
                text = Some(v.into());
            }
            b'd' => {
                t.push_str(" office:value-type=\"date\" office:date-value=\"");
                xml_escape(t, c.v.trim());
                t.push('"');
                if link.is_some() {
                    text = Some(c.v.trim().into());
                }
            }
            _ => {
                if let Ok(v) = c.v.trim().parse::<f64>() {
                    let (class, _) = self.class(c.s);
                    match class {
                        // Beyond 9999-12-31 Excel has no date: the number is kept.
                        Class::Date if (0. ..MAX_DATE).contains(&v) => {
                            t.push_str(" office:value-type=\"date\" office:date-value=\"");
                            t.push_str(&iso_date(v, self.f1904));
                        }
                        Class::Hour => {
                            t.push_str(" office:value-type=\"time\" office:time-value=\"");
                            t.push_str(&duration(v));
                        }
                        Class::Percent => {
                            t.push_str(" office:value-type=\"percentage\" office:value=\"");
                            t.push_str(c.v.trim());
                        }
                        Class::Currency => {
                            t.push_str(" office:value-type=\"currency\" office:value=\"");
                            t.push_str(c.v.trim());
                        }
                        _ => {
                            t.push_str(" office:value-type=\"float\" office:value=\"");
                            t.push_str(c.v.trim());
                        }
                    }
                    t.push('"');
                    number = Some(v);
                } else if let Some(fx) = lost.filter(|_| c.v.trim().is_empty()) {
                    // It has no value either: what it says, as text. Here it opens as it was.
                    if !c.f.as_ref().is_some_and(|f| f.starts_with('\u{0}')) && !fx.contains('[') {
                        t.push_str(" ro:source=\"msoxl:=");
                        xml_escape(t, fx);
                        t.push('"');
                    }
                    t.push_str(" office:value-type=\"string\"");
                    text = Some(format!("={fx}").into());
                }
            }
        }
        if let (None, Some(v), Some(_)) = (&text, number, link) {
            text = Some(self.show(c.s, v).into());
        }
        if text.is_none() && rich.is_none() && comment.is_none() && frames.is_none() {
            t.push_str("/>");
            return;
        }
        t.push('>');
        let (source, frames) = frames.map_or(("", ""), |x| super::sources::split(x));
        t.push_str(source);
        if let Some((author, x)) = comment {
            t.push_str(if d.seen_comments.contains(&(f, col)) { "<office:annotation office:display=\"true\"" } else { "<office:annotation" });
            t.push_str(d.comment_boxes.get(&(f, col)).map_or("", String::as_str));
            t.push('>');
            if !author.is_empty() {
                t.push_str("<dc:creator>");
                xml_escape(t, author);
                t.push_str("</dc:creator>");
            }
            if let Some(w) = d.dates.get(&(f, col)) {
                // The day as somebody typed it is not a date for the others.
                let of = if ooxml::when::is_date(w) { "dc:date" } else { "meta:date-string" };
                t.push_str(&format!("<{of}>"));
                xml_escape(t, w);
                t.push_str(&format!("</{of}>"));
            }
            t.push_str(d.threads.get(&(f, col)).map_or("", String::as_str));
            match d.rich_comments.get(&(f, col)) {
                Some(r) => {
                    t.push_str("<text:p>");
                    spans(t, r, &mut |t| t.push_str("</text:p><text:p>"));
                    t.push_str("</text:p>");
                }
                None => paragraphs(t, x, None),
            }
            t.push_str("</office:annotation>");
        }
        t.push_str(frames);
        match (rich, text) {
            (Some(r), _) => {
                // Rich text runs: one paragraph per line.
                let of = |l: Option<&str>| match l {
                    Some(l) => (format!("<text:p><text:a{l} xlink:type=\"simple\">"), "</text:a></text:p>"),
                    None => ("<text:p>".into(), "</text:p>"),
                };
                let every = link.is_some_and(|l| self.links_fit(l, r.iter().map(|x| x.0.matches('\n').count()).sum()));
                let (open, mut close) = of(link);
                let next = of(link.filter(|_| every));
                t.push_str(&open);
                spans(t, &r, &mut |t| {
                    t.push_str(close);
                    t.push_str(&next.0);
                    close = next.1;
                });
                t.push_str(close);
            }
            (None, Some(x)) => paragraphs(t, &x, link.map(|l| (l, self.links_fit(l, x.matches('\n').count())))),
            _ => {}
        }
        t.push_str(if covered { "</table:covered-table-cell>" } else { "</table:table-cell>" });
    }

    fn validation(&mut self, v: &Node, sheet: &str, r: (u32, u32, u32, u32), f1: Option<&str>, f2: Option<&str>) -> Option<String> {
        let odf = |f: &str| formulas::to_odf(f, 0, 0).ok().map(|x| x.trim_start_matches("of:=").to_string());
        let kind = v.attr("type").unwrap_or("none");
        let op = v.attr("operator").unwrap_or("between");
        let compare = |base: &str, f1: Option<&str>, f2: Option<&str>| -> Option<String> {
            let a = odf(f1?)?;
            Some(match op {
                "between" => format!("{base}-is-between({a},{})", odf(f2?)?),
                "notBetween" => format!("{base}-is-not-between({a},{})", odf(f2?)?),
                "equal" => format!("{base}()={a}"),
                "notEqual" => format!("{base}()!={a}"),
                "lessThan" => format!("{base}()<{a}"),
                "lessThanOrEqual" => format!("{base}()<={a}"),
                "greaterThan" => format!("{base}()>{a}"),
                "greaterThanOrEqual" => format!("{base}()>={a}"),
                _ => return None,
            })
        };
        let cond = match kind {
            "list" => {
                let f = f1?.trim();
                if let Some(l) = super::long_validations::values(f) {
                    let v: Vec<String> = l.iter().map(|x| format!("\"{}\"", x.replace('"', "\"\""))).collect();
                    format!("cell-content-is-in-list({})", v.join(";"))
                } else {
                    format!("cell-content-is-in-list({})", odf(f)?)
                }
            }
            "whole" | "decimal" | "date" | "time" => {
                let t = match kind {
                    "whole" => "cell-content-is-whole-number()",
                    "decimal" => "cell-content-is-decimal-number()",
                    "date" => "cell-content-is-date()",
                    _ => "cell-content-is-time()",
                };
                format!("{t} and {}", compare("cell-content", f1, f2)?)
            }
            "textLength" => compare("cell-content-text-length", f1, f2)?,
            "custom" => format!("is-true-formula({})", odf(f1?)?),
            // Only a message, and anything can be typed.
            _ => String::new(),
        };
        self.nval += 1;
        let n = format!("val{}", self.nval);
        let si = |k: &str| v.attr(k).is_some_and(|x| x == "1" || x == "true");
        let mut o = format!(
            "<table:content-validation table:name=\"{n}\"{} table:allow-empty-cell=\"{}\"",
            if cond.is_empty() { String::new() } else { format!(" table:condition=\"{}\"", escaped(&format!("of:{cond}"))) },
            si("allowBlank")
        );
        if kind == "list" {
            o.push_str(if si("showDropDown") { " table:display-list=\"no\"" } else { " table:display-list=\"unsorted\"" });
        }
        if let Some(m) = v.attr("imeMode").filter(|m| super::read_ods::IME.contains(m)) {
            o.push_str(&format!(" ro:ime=\"{m}\""));
        }
        o.push_str(&format!(" table:base-cell-address=\"{}\">", escaped(&dir(sheet, r.0, r.1))));
        // The line breaks come as `_x000a_`.
        let said = |k: &str| {
            let mut t = v.attr(k).unwrap_or("").to_string();
            ooxml::unescape(&mut t);
            t
        };
        if v.attr("prompt").is_some() || v.attr("promptTitle").is_some() {
            o.push_str(&format!("<table:help-message table:title=\"{}\" table:display=\"{}\">", escaped(&said("promptTitle")), si("showInputMessage")));
            paragraphs(&mut o, &said("prompt"), None);
            o.push_str("</table:help-message>");
        }
        let error_style = match v.attr("errorStyle") {
            Some("warning") => "warning",
            Some("information") => "information",
            _ => "stop",
        };
        o.push_str(&format!("<table:error-message table:message-type=\"{error_style}\" table:title=\"{}\" table:display=\"{}\">", escaped(&said("errorTitle")), si("showErrorMessage")));
        if v.attr("error").is_some() {
            paragraphs(&mut o, &said("error"), None);
        }
        o.push_str("</table:error-message></table:content-validation>");
        self.validations.push_str(&o);
        Some(n)
    }

    fn conditional(&mut self, w: &Node, sheet: &str) -> String {
        let mut o = String::new();
        let odf = |f: &str| formulas::to_odf(f, 0, 0).ok().map(|x| x.trim_start_matches("of:=").to_string());
        // Those that Excel 2007 did not have, as the ones that look at another sheet, go in the extension.
        let more = w.child("extLst").into_iter().flat_map(|e| e.all_items("ext")).filter_map(|e| e.child("conditionalFormattings")).flat_map(|x| x.all_items("conditionalFormatting"));
        let mut all: Vec<(&Node, bool)> = w.all_items("conditionalFormatting").map(|x| (x, false)).chain(more.map(|x| (x, true))).collect();
        // Those that go first are written first: ODF has no numbers for them.
        all.light_sort_by_key(|x| x.0.all_items("cfRule").filter_map(|r| r.num::<i64>("priority")).min().unwrap_or(0));
        for (cf, new) in all {
            let sqref = if new { cf.child("sqref").map(|x| &*x.text) } else { cf.attr("sqref") };
            let ranges: Vec<_> = sqref.unwrap_or("").split_whitespace().filter_map(range).collect();
            if ranges.is_empty() {
                continue;
            }
            let base = dir(sheet, ranges[0].0, ranges[0].1);
            let target: Vec<String> = ranges.iter().map(|r| range_address(sheet, r)).collect();
            // The bars there are the twins of others.
            let mut rules: Vec<&Node> = cf.all_items("cfRule").filter(|r| !new || r.attr("type") != Some("dataBar")).collect();
            rules.light_sort_by_key(|r| r.num::<i64>("priority").unwrap_or(0));
            let mut inside = String::new();
            let several = rules.len() > 1;
            for r in rules {
                // In ODF the first one that is met is always the last one that counts.
                let stop = matches!(r.attr("stopIfTrue"), Some("1" | "true"));
                let stop = if several || stop { format!(" ro:stop=\"{stop}\"") } else { String::new() };
                let fs: Vec<String> = r.all_items(if new { "f" } else { "formula" }).map(|f| f.text.clone()).collect();
                let own = r.child("dxf").filter(|_| new).map(|d| {
                    self.dxfs.push(d.clone());
                    self.dxfs.len() - 1
                });
                let style = own.or_else(|| r.num::<usize>("dxfId")).filter(|i| *i < self.dxfs.len()).map(|i| {
                    self.used_dxfs.insert(i);
                    self.named_of_dxf(i).map_or_else(|| format!("Excel_Condicional_{i}"), String::from)
                });
                let style = style.unwrap_or_else(|| "Default".into());
                let cond = |v: String| format!("<calcext:condition calcext:apply-style-name=\"{style}\" calcext:value=\"{}\" calcext:base-cell-address=\"{}\"{stop}/>", escaped(&v), escaped(&base));
                let first = format!("{}{}", col_letters(ranges[0].1), ranges[0].0 + 1);
                let year = fs.first().filter(|f| f.contains("YEAR(TODAY())")).and_then(|f| (0..3).find(|k| super::read_ods::year_rule(&first, *k) == **f)).map(|k| super::read_ods::YEARS[k].0);
                let x = 'rule: { match r.attr("type").unwrap_or("") {
                    "cellIs" => {
                        let a = fs.first().and_then(|f| odf(f));
                        let b = fs.get(1).and_then(|f| odf(f));
                        let v = match (r.attr("operator").unwrap_or(""), a, b) {
                            ("between", Some(a), Some(b)) => Some(format!("between({a},{b})")),
                            ("notBetween", Some(a), Some(b)) => Some(format!("not-between({a},{b})")),
                            ("equal", Some(a), _) => Some(format!("={a}")),
                            ("notEqual", Some(a), _) => Some(format!("!={a}")),
                            ("lessThan", Some(a), _) => Some(format!("<{a}")),
                            ("lessThanOrEqual", Some(a), _) => Some(format!("<={a}")),
                            ("greaterThan", Some(a), _) => Some(format!(">{a}")),
                            ("greaterThanOrEqual", Some(a), _) => Some(format!(">={a}")),
                            _ => None,
                        };
                        v.map(cond)
                    }
                    // That of a year, as this program writes it (`read_ods::year_rule`).
                    "expression" if year.is_some() => year.map(|y| format!("<calcext:date-is calcext:style=\"{style}\" calcext:date=\"{y}\"{stop}/>")),
                    "expression" => fs.first().and_then(|f| odf(f)).map(|f| cond(format!("formula-is({f})"))),
                    t @ ("containsText" | "notContainsText" | "beginsWith" | "endsWith") => r.attr("text").map(|x| {
                        let n = match t {
                            "containsText" => "contains-text",
                            "notContainsText" => "not-contains-text",
                            "beginsWith" => "begins-with",
                            _ => "ends-with",
                        };
                        cond(format!("{n}(\"{}\")", x.replace('"', "\"\"")))
                    }),
                    "duplicateValues" => Some(cond("duplicate".into())),
                    "uniqueValues" => Some(cond("unique".into())),
                    "containsErrors" => Some(cond("is-error".into())),
                    "notContainsErrors" => Some(cond("is-no-error".into())),
                    "containsBlanks" => Some(cond(format!("formula-is(LEN(TRIM([.{}{}]))=0)", col_letters(ranges[0].1), ranges[0].0 + 1))),
                    "notContainsBlanks" => Some(cond(format!("formula-is(LEN(TRIM([.{}{}]))>0)", col_letters(ranges[0].1), ranges[0].0 + 1))),
                    "top10" => {
                        let k = r.num::<u32>("rank").unwrap_or(10);
                        let bottom = r.attr("bottom").is_some_and(|x| x == "1" || x == "true");
                        let pct = r.attr("percent").is_some_and(|x| x == "1" || x == "true");
                        let n = match (bottom, pct) {
                            (false, false) => "top-elements",
                            (true, false) => "bottom-elements",
                            (false, true) => "top-percent",
                            (true, true) => "bottom-percent",
                        };
                        Some(cond(format!("{n}({k})")))
                    }
                    "aboveAverage" => {
                        let top = !r.attr("aboveAverage").is_some_and(|x| x == "0" || x == "false");
                        // So many deviations from the average is a formula for ODF.
                        if let Some(n) = r.num::<u32>("stdDev").filter(|n| *n > 0) {
                            // Each rule says all the ranges.
                            if ranges.len() > 50 {
                                break 'rule None;
                            }
                            let c = format!("[.{}{}]", col_letters(ranges[0].1), ranges[0].0 + 1);
                            let all: Vec<String> = ranges.iter().map(|r| format!("[.${}${}:.${}${}]", col_letters(r.1), r.0 + 1, col_letters(r.3), r.2 + 1)).collect();
                            let all = all.join("~");
                            break 'rule Some(cond(super::read_ods::away_from_average(&c, &all, top, n)));
                        }
                        let same = r.attr("equalAverage").is_some_and(|x| x == "1" || x == "true");
                        Some(cond(match (top, same) {
                            (true, false) => "above-average",
                            (false, false) => "below-average",
                            (true, true) => "above-equal-average",
                            (false, true) => "below-equal-average",
                        }
                        .into()))
                    }
                    "timePeriod" => {
                        let p = match r.attr("timePeriod").unwrap_or("") {
                            "today" => "today",
                            "yesterday" => "yesterday",
                            "tomorrow" => "tomorrow",
                            "last7Days" => "last-7-days",
                            "thisWeek" => "this-week",
                            "lastWeek" => "last-week",
                            "nextWeek" => "next-week",
                            "thisMonth" => "this-month",
                            "lastMonth" => "last-month",
                            "nextMonth" => "next-month",
                            _ => "",
                        };
                        (!p.is_empty()).then(|| format!("<calcext:date-is calcext:style=\"{style}\" calcext:date=\"{p}\"{stop}/>"))
                    }
                    "colorScale" => r.child("colorScale").map(|s| {
                        let mut x = String::from("<calcext:color-scale>");
                        let colors: Vec<(Color, String)> = s.all_items("color").filter_map(|c| Some((self.color(c)?, excel_kept::theme_color(c).map(|t| format!(" ro:color=\"{t}\"")).unwrap_or_default()))).collect();
                        for (i, v) in s.all_items("cfvo").enumerate() {
                            let (val, kind) = threshold(v);
                            x.push_str(&format!("<calcext:color-scale-entry calcext:value=\"{}\" calcext:type=\"{kind}\" calcext:color=\"{}\"{}/>", escaped(&val), hex(colors.get(i).map_or(0, |c| c.0)), colors.get(i).map_or("", |c| &c.1)));
                        }
                        x.push_str("</calcext:color-scale>");
                        x
                    }),
                    "dataBar" => r.child("dataBar").map(|b| super::data_bars::odf(r, b, w.child("extLst"), &|c| self.color(c), &threshold)),
                    "iconSet" => r.child("iconSet").map(|b| {
                        let mut x = format!("<calcext:icon-set calcext:icon-set-type=\"{}\"", escaped(match (b.attr("iconSet").unwrap_or("3TrafficLights1"), b.attr("ro:set")) {
                            ("3Symbols", Some(s @ ("3Smilies" | "3ColorSmilies"))) => s,
                            (s, _) => s,
                        }));
                        let is = |k: &str, v: [&str; 2]| b.attr(k).is_some_and(|x| v.contains(&x));
                        if is("showValue", ["0", "false"]) {
                            x.push_str(" calcext:show-value=\"false\"");
                        }
                        // ODF has no place for these two.
                        if is("reverse", ["1", "true"]) {
                            x.push_str(" ro:reverse=\"true\"");
                        }
                        x.push('>');
                        if is("custom", ["1", "true"]) {
                            self.warning("Los iconos elegidos uno a uno en un formato condicional se guardan, pero otros programas enseñan los de su juego.");
                        }
                        let mut icons = b.all_items("cfIcon").filter(|_| is("custom", ["1", "true"]));
                        for v in b.all_items("cfvo") {
                            let (val, kind) = threshold(v);
                            let mut over = if v.attr("gte").is_some_and(|x| x == "0" || x == "false") { " ro:gte=\"false\"" } else { "" }.to_string();
                            if let Some(i) = icons.next() {
                                over += &format!(" ro:icon=\"{} {}\"", escaped(i.attr("iconSet").unwrap_or("NoIcons")), i.num::<u8>("iconId").unwrap_or(0));
                            }
                            x.push_str(&format!("<calcext:formatting-entry calcext:value=\"{}\" calcext:type=\"{kind}\"{over}/>", escaped(&val)));
                        }
                        x.push_str("</calcext:icon-set>");
                        x
                    }),
                    _ => None,
                } };
                match x {
                    Some(x) => inside.push_str(&x),
                    None => self.warning("Algún formato condicional no se pudo guardar en ODS."),
                }
            }
            if !inside.is_empty() {
                o.push_str(&format!("<calcext:conditional-format calcext:target-range-address=\"{}\">{inside}</calcext:conditional-format>", escaped(&target.join(" "))));
            }
        }
        o
    }

    /// What goes in the frame of a line to sign on.
    /// The pictures that are the content of a cell: each one over its cell, of the size it has inside.
    #[allow(clippy::too_many_arguments)]
    fn cell_pictures(&mut self, q: &mut Package, path: &str, data: &Around, sheet: &str, d: &mut Deco, cols: &[(u32, u32, f64, bool, usize)], width: f64, heights: &dyn Fn(&mut Package) -> RowHeights) {
        let mut found = vec![];
        q.rows_again();
        let _ = q.with_rows(path, |r| {
            pictures_in(&mut data.of(r)?, &self.in_cells, &mut found);
            Ok(())
        });
        if found.is_empty() {
            return;
        }
        self.warning("Las imágenes que son el contenido de una celda se guardan en ODS encima de ella.");
        if found.len() >= super::read_ods::MAX_FLOATING {
            self.warning("Hay demasiados objetos sobre las celdas: al volver a abrir el ODS faltarán algunos.");
        }
        let heights = heights(q);
        let merged: HashMap<(u32, u32), (u32, u32)> = d.merged.iter().map(|r| ((r.0, r.1), (r.2, r.3))).collect();
        for (i, (at, vm)) in found.into_iter().enumerate() {
            let Some(p) = self.in_cells.get(vm).cloned().flatten() else { continue };
            let Some(ext) = super::objects::extension(&p.data) else { continue };
            let end = merged.get(&at).copied().unwrap_or(at);
            let (left, top) = (column_left(cols, width, at.1), heights.top(at.0));
            let (w, h) = (column_left(cols, width, end.1 + 1) - left, heights.top(end.0 + 1) - top);
            // In a hidden row it is still there.
            let (w, h) = (w.max(1.), h.max(1.));
            let (pw, ph) = ooxml::cell_pictures::pixels(&p.data).map_or((w, h), |p| (p.0 as f64, p.1 as f64));
            let k = (w / pw).min(h / ph);
            let size = (pw * k, ph * k);
            let inside = ((w - size.0) / 2., (h - size.1) / 2.);
            // `in_cells` keeps them: each one stays where it is.
            let place = (Arc::as_ptr(&p.data) as usize, p.data.len());
            let key = *self.looked_at.entry(place).or_insert_with(|| ooxml::stand_in::content(&p.data));
            let images = &mut self.images;
            let name = self.known_pictures.entry(key).or_insert_with(|| {
                let name = format!("Pictures/cell{}.{ext}", images.len() + 1);
                images.push((name.clone(), p.data.to_vec()));
                name
            });
            let last = if end == at { inside.0 + size.0 } else { w - inside.0 - (column_left(cols, width, end.1) - left) };
            let low = if end == at { inside.1 + size.1 } else { h - inside.1 - (heights.top(end.0) - top) };
            let description = if p.description.is_empty() { String::new() } else { format!("<svg:desc>{}</svg:desc>", escaped(&p.description)) };
            d.frames.entry(at).or_default().push_str(&format!(
                "<draw:frame table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\" draw:z-index=\"{}\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\" draw:style-name=\"grFrame\" draw:name=\"{}\"><draw:image xlink:href=\"{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{description}</draw:frame>",
                escaped(&dir(sheet, end.0, end.1)), cm(last.max(0.)), cm(low.max(0.)), 40_000 + i, cm(size.0), cm(size.1), cm(inside.0), cm(inside.1), escaped(&format!("{} {}", ooxml::word("Imagen"), i + 1))
            ));
        }
    }
    fn signature_line(&mut self, c: &ooxml::form_controls::Control) -> String {
        let Some(l) = &c.signature else { return String::new() };
        let (b, ext) = match c.picture.as_ref().and_then(|p| Some((p.to_vec(), super::objects::extension(p)?))) {
            Some(x) => x,
            None => (l.picture(), "emf"),
        };
        let k = ooxml::stand_in::content(&b);
        let name = match self.known_pictures.get(&k) {
            Some(n) => n.clone(),
            None => {
                let name = format!("Pictures/object{}.{ext}", self.images.len() + 1);
                self.known_pictures.insert(k, name.clone());
                self.images.push((name.clone(), b));
                name
            }
        };
        format!("<draw:image xlink:href=\"{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{}", l.odf())
    }
    /// Which of the pictures of the ODS that one is, the same one if it already was. `clear`: its transparent colour.
    fn image_at(&mut self, q: &mut Package, img: &ooxml::Relationship, clear: Option<[u8; 3]>) -> Option<usize> {
        let (images, known_pictures, clearing) = (&mut self.images, &mut self.known_pictures, &mut self.clearing);
        let key = if img.external { format!("\0outside {}", img.target) } else { img.target.to_ascii_lowercase() } + &clear.map_or(String::new(), |c| format!("\0{c:02x?}"));
        *self.written.entry(key).or_insert_with(|| {
            let (mut b, mut ext) = if img.external {
                (crate::outside::of_ooxml(&img.target)?.1, "png".into())
            } else {
                (q.part(&img.target).ok()?, img.target.rsplit('.').next().unwrap_or("png").to_ascii_lowercase())
            };
            // There the transparent colour of a picture can only be gone already.
            if let Some(p) = clear.and_then(|c| clearing.of(&b, c)) {
                (b, ext) = (p, "png".into());
            }
            // A sheet that was copied brings another part with the same picture.
            let name = known_pictures.entry(ooxml::stand_in::content(&b)).or_insert_with(|| format!("Pictures/imagen{}.{ext}", images.len() + 1));
            if let Some(i) = images.iter().position(|x| x.0 == *name) {
                return Some(i);
            }
            images.push((name.clone(), b));
            Some(images.len() - 1)
        })
    }
    /// The picture that fills a shape, and its size.
    fn filling(&mut self, q: &mut Package, shape: &Node, rels: &ooxml::Relationships) -> Option<(String, Option<(i64, i64)>)> {
        let blip = shape.path(&["spPr", "blipFill", "blip"])?;
        let svg = ooxml::parts::svg_blip(blip).and_then(|i| rels.get(i)).filter(|r| !r.external && *self.vectors.entry(r.target.to_ascii_lowercase()).or_insert_with(|| q.part(&r.target).is_ok_and(|b| render::svg::readable(&b))));
        crate::outside::both(blip.rel("embed"), blip.rel("link"));
        let at = svg.or(ooxml::outside::named(blip).and_then(|i| rels.get(i))).and_then(|img| self.image_at(q, img, ooxml::picture::Look::of(blip).clear));
        let Some((name, bytes)) = at.and_then(|i| self.images.get(i)) else {
            self.warning("Falta alguna imagen dentro del archivo.");
            return None;
        };
        Some((name.clone(), super::natural_emu(bytes)))
    }

    /// What goes in the frame of an object: what it has inside, and its picture.
    fn object(&mut self, q: &mut Package, c: &ooxml::form_controls::Control) -> Option<String> {
        let mut x = String::new();
        self.placed_objects += 1;
        if let Some(o) = c.part.as_ref().and_then(|p| self.found.part(p, || q.part(p).ok(), &c.text)) {
            x.push_str(&self.inside.set(&o));
        } else {
            self.warning("Algunos objetos incrustados se guardan solo con su imagen.");
        }
        // As it came, and none if there was none.
        let seen = c.picture.as_ref().map(|p| ooxml::stand_in::split(p).0);
        if let (Some(whole), Some(p)) = (&c.picture, seen.filter(|p| *p != ooxml::stand_in::NO_PICTURE)) {
            // Those that are the same one are in the same place, and stay there: `previews` has them.
            let at = (Arc::as_ptr(whole) as usize, p.len());
            let k = *self.looked_at.entry(at).or_insert_with(|| ooxml::stand_in::content(p));
            let known = self.known_pictures.get(&k).cloned();
            let new = known.is_none();
            let name = known.unwrap_or_else(|| format!("Pictures/object{}.{}", self.images.len() + 1, super::objects::extension(p).unwrap_or("png")));
            x.push_str(&format!("<draw:image xlink:href=\"{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>"));
            if new {
                self.known_pictures.insert(k, name.clone());
                self.images.push((name, p.to_vec()));
            }
        }
        (!x.is_empty()).then_some(x)
    }
    /// Pictures and charts of an Excel drawing as ODF frames: those that follow a cell go to
    /// `frames`, and the ones fixed on the sheet are returned.
    #[allow(clippy::too_many_arguments)]
    fn drawing(&mut self, q: &mut Package, path: &str, sheet: &str, frames: &mut BTreeMap<(u32, u32), String>, cols: &[(u32, u32, f64, bool, usize)], default_width_pt: f64, heights: &RowHeights) -> String {
        let Ok(mut n) = q.xml(path) else { return String::new() };
        super::equations::bare(&mut n);
        let rels = q.relationships(path);
        self.drawings += 1;
        let glued = super::connectors::Glued::read(&n, &self.theme, self.drawings);
        let x_col = |c: u32| column_left(cols, default_width_pt, c);
        let mut o = String::new();
        for a in &n.children {
            let emu = |n: Option<&Node>, k: &str| n.and_then(|n| n.child(k)).and_then(|x| x.text.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.) / 12700.;
            // Row, column, and position inside them.
            let point = |p: Option<&Node>| {
                let k = |s: &str| p.and_then(|p| p.child(s)).and_then(|x| x.text.trim().parse::<u32>().ok()).unwrap_or(0);
                let (row, col) = (k("row").min(MAX_ROWS - 1), k("col").min(MAX_COLS - 1));
                (row, col, emu(p, "colOff").max(0.), emu(p, "rowOff").max(0.))
            };
            let top = |f: u32| heights.top(f);
            let place = |p: Corner| (x_col(p.1) + inside(p.2, x_col, p.1), top(p.0) + inside(p.3, top, p.0));
            let mut own_place = String::new();
            let mut begin = |p: Corner| {
                let (cell, at, own) = start_of(p, x_col, top);
                own_place = own;
                (Some(cell), at)
            };
            let k = |n: Option<&Node>, s: &str| n.and_then(|e| e.num::<f64>(s)).filter(|v| v.is_finite()).unwrap_or(0.) / 12700.;
            // (cell and position inside it, or in the sheet; size; cell where it ends)
            let ((cell, (x, y)), (w, h), end) = match &*a.name {
                "twoCellAnchor" => {
                    let (from, to) = (point(a.child("from")), point(a.child("to")));
                    let ((x0, y0), (x1, y1)) = (place(from), place(to));
                    // A line that goes straight across or down has to go on being straight.
                    let least = if a.child("cxnSp").is_some() || a.child("sp").is_some_and(super::shapes::is_line) { 0. } else { 1. };
                    let size = ((x1 - x0).max(least), (y1 - y0).max(least));
                    match a.attr("editAs") {
                        Some("absolute") => ((None, (x0, y0)), size, None),
                        Some("oneCell") => (begin(from), size, None),
                        _ => (begin(from), size, Some(to)),
                    }
                }
                "oneCellAnchor" => {
                    let from = point(a.child("from"));
                    let e = a.child("ext");
                    (begin(from), (k(e, "cx"), k(e, "cy")), None)
                }
                "absoluteAnchor" => {
                    let (p, e) = (a.child("pos"), a.child("ext"));
                    ((None, (k(p, "x"), k(p, "y"))), (k(e, "cx"), k(e, "cy")), None)
                }
                _ => continue,
            };
            let turned = turn_of(a);
            let own = turned.and_then(|t| Some((t, own_box(a)?)));
            let ((x, y), (w, h)) = match own.filter(|_| &*a.name == "twoCellAnchor") {
                // One that goes over the edge of the sheet has only the cells of what is inside.
                Some((turn, own)) => {
                    let (left, top) = cell.map_or((0., 0.), |c| place((c.0, c.1, 0., 0.)));
                    let [x, y, mut w, mut h] = ooxml::past_the_edge([left + x, top + y, w, h], own, turn);
                    // Over hidden columns or rows it takes nothing, and where it ends is not said below: its size
                    // would be lost.
                    if (w <= 1. || h <= 1.) && a.attr("editAs").is_none_or(|e| e == "twoCell") {
                        let said = |k: &str, p: Corner| format!(" ro:{k}=\"{} {} {} {}\"", p.0, p.1, short(p.2), short(p.3));
                        own_place = said("start", point(a.child("from"))) + &said("end", point(a.child("to")));
                    }
                    let (wide, high) = if ooxml::on_its_side(turn) { (own[3], own[2]) } else { (own[2], own[3]) };
                    if w <= 1. {
                        w = wide.max(w);
                    }
                    if h <= 1. {
                        h = high.max(h);
                    }
                    ((x - left, y - top), (w, h))
                }
                None => ((x, y), (w, h)),
            };
            let ((x, y), (w, h), end) = match turned {
                // Excel says the cells of what lies on its side as if it had been turned a quarter. And
                // where it ends is not said: LibreOffice fits the rows again, and would deform it.
                Some(turn) if ooxml::on_its_side(turn) && !own.is_some_and(|(_, b)| ooxml::as_not_turned((w, h), (b[2], b[3]))) => ((x + (w - h) / 2., y + (h - w) / 2.), (h, w), None),
                Some(_) => ((x, y), (w, h), None),
                None => ((x, y), (w, h), end),
            };
            let own_place = own_place;
            let put = |frames: &mut BTreeMap<(u32, u32), String>, c: (u32, u32), xml: &str| {
                // Of the shape, that may be inside of a link.
                let inside = if xml.starts_with("<draw:a ") { xml.find('>').map_or(0, |i| i + 1) } else { 0 };
                let name = xml[inside..].find(' ').filter(|_| !own_place.is_empty()).map_or(0, |i| inside + i);
                let (tag, rest) = xml.split_at(name);
                let to = frames.entry(c).or_default();
                [tag, if name > 0 { &own_place } else { "" }, rest].iter().for_each(|x| to.push_str(x));
            };
            // What a group or a SmartArt has, one by one.
            let anchored = |n: Node| {
                let mut a = Node::default();
                a.children.push(n);
                a
            };
            let mut own = None;
            let several = if let Some(g) = a.child("grpSp") {
                Some(ooxml::smartart::members(g, (w as f32, h as f32), true))
            } else if let Some(r) = a.child("graphicFrame").and_then(|g| g.find("relIds")) {
                let Some((v, part)) = ooxml::smartart::shapes(r, &mut self.diagrams, q, &rels, (w as f32, h as f32)) else {
                    self.warning("Algún diagrama SmartArt no se pudo guardar.");
                    continue;
                };
                own = part.map(|p| q.relationships(&p));
                Some(v)
            } else {
                None
            };
            let rels = own.as_ref().unwrap_or(&rels);
            if several.is_some() && a.child("grpSp").is_none() {
                self.warning("Los diagramas SmartArt se guardan en ODS como grupos de formas.");
            }
            // The shapes of a SmartArt have numbers of their own.
            let none = Default::default();
            let glued = if several.is_some() && a.child("grpSp").is_none() { &none } else { &glued };
            let mut together = several.is_some().then(String::new);
            let pieces: Vec<(Option<[f32; 4]>, Node)> = match several {
                Some(v) => v.into_iter().map(|(p, n)| (Some(p), anchored(n))).collect(),
                None => vec![(None, a.clone())],
            };
            for (part, a) in &pieces {
                let ((mut x, mut y), (mut w, mut h), mut end) = match part {
                    Some(p) => {
                        let p = p.map(|v| v as f64);
                        ((x + p[0] * w, y + p[1] * h), (p[2] * w, p[3] * h), None)
                    }
                    None => ((x, y), (w, h), end),
                };
                let mut style = "grFrame".to_string();
                let mut turn = 0.;
                let mut own = String::new();
                let (content, kind) = if let Some(g) = a.find("graphicFrame") {
                    // The buttons of a slicer: whoever saves says that they are lost.
                    if g.find("slicer").or_else(|| g.find("timeslicer")).is_some() {
                        continue;
                    }
                    let chart = g.find("chart").and_then(|c| c.rel("id")).and_then(|i| rels.get(i)).filter(|r| !r.external);
                    let object = chart.and_then(|r| {
                        let (theme, names) = (&self.theme, &self.chart_names);
                        self.chart_budget.drawn(&format!("{}\n{sheet}", r.target), (w, h), |budget| {
                            let b = q.part(&r.target).ok()?;
                            let plain = ooxml::chart::modern::without_names(&b, &|n| names.get(&n.to_lowercase()).cloned());
                            let p = budget.read(plain.as_ref().map_or(&b, |p| &p.0))?;
                            let data = crate::chart::Data::Sheets(sheet);
                            Some(crate::chart::give_back(&p, data, crate::chart::from_ooxml(&p, theme, data, (w, h))?))
                        })
                    });
                    let Some(c) = object else {
                        self.warning("Algún gráfico no se pudo guardar en ODS.");
                        continue;
                    };
                    if chart.is_some_and(|r| q.relationships(&r.target).values().any(|r| r.kind == "chartUserShapes")) {
                        self.warning("Lo que hay dibujado encima de un gráfico no se guarda en ODS.");
                    }
                    if c.lessened {
                        self.warning("Algún gráfico es demasiado grande para ODS y se guarda como uno de los tipos corrientes.");
                    }
                    let name = format!("Chart {}", self.charts.len() + 1);
                    let ranges = if c.ranges.is_empty() { String::new() } else { format!(" draw:notify-on-update-of-ranges=\"{}\"", escaped(&c.ranges.join(" "))) };
                    let x = format!("<draw:object{ranges} xlink:href=\"./{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>");
                    self.charts.push((name, c.xml, c.styles));
                    (x, ooxml::word("Gráfico"))
                } else if let Some(pic) = a.find("pic") {
                    let blip = pic.find("blip");
                    let svg = blip.and_then(ooxml::parts::svg_blip).and_then(|i| rels.get(i)).filter(|r| !r.external && *self.vectors.entry(r.target.to_ascii_lowercase()).or_insert_with(|| q.part(&r.target).is_ok_and(|b| render::svg::readable(&b))));
                    crate::outside::both(blip.and_then(|b| b.rel("embed")), blip.and_then(|b| b.rel("link")));
                    let Some(img) = svg.or(blip.and_then(ooxml::outside::named).and_then(|i| rels.get(i))) else { continue };
                    if crate::slides::look::loses(pic) {
                        self.warning(super::effects::SAID);
                    }
                    let look = blip.map(ooxml::picture::Look::of).unwrap_or_default();
                    let at = self.image_at(q, img, look.clear);
                    let Some((name, bytes)) = at.and_then(|i| self.images.get(i)) else {
                        self.warning("Falta alguna imagen dentro del archivo.");
                        continue;
                    };
                    self.placed += 1;
                    let effects = super::effects::odf(pic, &self.theme);
                    let mut seen = look.odf() + &effects.0;
                    own = effects.1;
                    let crop = pic.child("blipFill").map(ooxml::picture::crop_of).unwrap_or_default();
                    if let Some((w, h)) = Some(crop).filter(|c| *c != [0.; 4]).and_then(|_| super::natural(bytes)) {
                        let v = |i: usize, all: f64| cm(crop[i] as f64 * all);
                        seen.push_str(&format!(" fo:clip=\"rect({}, {}, {}, {})\"", v(1, h), v(2, w), v(3, h), v(0, w)));
                    }
                    let frame = pic.path(&["spPr", "xfrm"]);
                    let over = |k: &str| frame.is_some_and(|f| matches!(f.attr(k), Some("1" | "true")));
                    let mut mirrored = over("flipH");
                    turn = frame.and_then(|f| f.num::<f64>("rot")).filter(|r| r.is_finite()).map_or(0., |r| (r / 60_000.).rem_euclid(360.));
                    // LibreOffice does not see "vertical": upside down is half a turn more, and the
                    // other side.
                    if over("flipV") {
                        (mirrored, turn) = (!mirrored, (turn + 180.).rem_euclid(360.));
                    }
                    if mirrored {
                        seen.push_str(" style:mirror=\"horizontal\"");
                    }
                    if !seen.is_empty() {
                        style = format!("grPicture{}", self.placed);
                        self.auto.push_str(&format!("<style:style style:name=\"{style}\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"{seen}/></style:style>"));
                    }
                    (format!("<draw:image xlink:href=\"{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"><text:p/></draw:image>"), ooxml::word("Imagen"))
                } else if let Some(e) = a.child("sp").and_then(|s| super::equations::alone(s, &self.theme)) {
                    self.shapes += 1;
                    turn = e.turn;
                    let (object, own) = self.formulas.add(&e, [&mut x, &mut y, &mut w, &mut h]);
                    end = end.filter(|_| own);
                    (object, ooxml::word("Forma"))
                } else if let Some(shape) = a.child("sp").or(a.child("cxnSp")) {
                    self.shapes += 1;
                    let end = end.map(|(f, c, x, y)| format!(" table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\"", escaped(&dir(sheet, f, c)), cm(x), cm(y))).unwrap_or_default();
                    let name = shape.find("cNvPr").and_then(|w| w.attr("name")).unwrap_or("");
                    let filling = self.filling(q, shape, rels);
                    let (xml, styles) = super::shapes::odf(shape, &self.theme, name, &super::shapes::Spot { at: (x, y), size: (w, h), end, index: self.placed + self.charts.len() + self.shapes, glued, rels, filling }, &mut self.gradients);
                    self.auto.push_str(&styles);
                    if crate::slides::look::loses(shape) {
                        self.warning(super::effects::SAID);
                    }
                    let xml = leading(shape.find("cNvPr"), rels, xml);
                    match (&mut together, cell) {
                        (Some(g), _) => g.push_str(&xml),
                        (None, Some(c)) => put(frames, c, &xml),
                        _ => o.push_str(&xml),
                    }
                    continue;
                } else {
                    continue;
                };
                let count = self.placed + self.charts.len() + self.shapes;
                let who = a.find("cNvPr");
                let named = glued.named(a.child("pic").or(a.child("sp")).or(a.find("graphicFrame"))).0;
                let name = who.and_then(|w| w.attr("name")).filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| format!("{kind} {count}"));
                let description = who.and_then(|w| w.attr("descr")).filter(|d| !d.is_empty()).map(|d| format!("<svg:desc>{}</svg:desc>", escaped(d))).unwrap_or_default();
                let end = end.filter(|_| turn == 0.).map(|(f, c, x, y)| format!(" table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\"", escaped(&dir(sheet, f, c)), cm(x), cm(y))).unwrap_or_default();
                let frame = format!(
                    "<draw:frame draw:z-index=\"{count}\" draw:style-name=\"{style}\" draw:name=\"{}\"{named}{own}{end}{} svg:width=\"{}\" svg:height=\"{}\" {}>{content}{description}</draw:frame>",
                    escaped(&name),
                    super::shapes::veiled(who),
                    cm(w),
                    cm(h),
                    super::shapes::spot((x, y), (w, h), turn)
                );
                let frame = leading(who, rels, frame);
                match (&mut together, cell) {
                    (Some(g), _) => g.push_str(&frame),
                    (None, Some(c)) => put(frames, c, &frame),
                    _ => o.push_str(&frame),
                }
            }
            if let Some(inside) = together.filter(|g| !g.is_empty()) {
                let names = a.child("grpSp").and_then(|g| g.child("nvGrpSpPr")?.child("cNvPr"));
                let who = |k: &str| names.and_then(|n| n.attr(k)).filter(|v| !v.is_empty());
                let name = who("name").unwrap_or("");
                let description = who("descr").map(|d| format!("<svg:desc>{}</svg:desc>", escaped(d))).unwrap_or_default();
                let end = end.map(|(f, c, x, y)| format!(" table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\"", escaped(&dir(sheet, f, c)), cm(x), cm(y))).unwrap_or_default();
                let g = format!("<draw:g draw:z-index=\"{}\" draw:name=\"{}\"{end}{}>{description}{inside}</draw:g>", self.placed + self.charts.len() + self.shapes, escaped(name), super::shapes::veiled(names));
                let g = leading(names, rels, g);
                match cell {
                    Some(c) => put(frames, c, &g),
                    None => o.push_str(&g),
                }
            }
        }
        o
    }

    /// Page setup of a sheet: creates (or reuses) its master page and returns its name.
    fn page(&mut self, w: &Node, found: &[ooxml::header_pictures::Found], notes_shown: bool) -> String {
        let fit = w.path(&["sheetPr", "pageSetUpPr"]).and_then(|x| x.attr("fitToPage")).is_some_and(|f| f == "1" || f == "true");
        let mut looks = page_looks(w, fit);
        super::page_kept::put(w.child("pageSetup"), &mut looks);
        looks[0].push_str(super::print_options::notes(w.child("pageSetup"), notes_shown));
        let [props, header, footer] = looks;
        let hf = super::header_footer::Texts::read(w.child("headerFooter"));
        let logos = [false, true].map(|footer| {
            let (one, lost) = super::logos::chosen(found, &hf, footer);
            if lost {
                self.warning("Un ODS solo guarda una imagen en cada encabezado o pie de página.");
            }
            let name = one.and_then(|x| self.logos.1.name(x, &mut self.images));
            if self.logos.1.full {
                self.warning("Alguna imagen de los encabezados no se ha guardado: entre todas ocupan demasiado.");
            }
            one.zip(name).map_or_else(String::new, |(x, name)| super::logos::style(&name, x.0 as usize % 3, footer))
        });
        let zone = |props: &str, k: usize| format!("<style:header-footer-properties{props}>{}</style:header-footer-properties>", logos[k]);
        let first = w.child("pageSetup").filter(|p| p.attr("useFirstPageNumber").is_some_and(|x| x == "1" || x == "true")).and_then(|p| p.num::<u32>("firstPageNumber"));
        let layout = format!(
            "/><style:header-style>{}</style:header-style><style:footer-style>{}</style:footer-style>",
            zone(&header, 0),
            zone(&footer, 1)
        );
        let master_page = hf.odf(&mut |t| super::header_footer::regions(t, &self.theme, &mut self.header_looks));
        let (own, usage) = super::page_kept::name(w.child("pageSetup"));
        let bare = format!("{props}{layout}{master_page}\u{0}{}\u{0}{}", own.unwrap_or(""), usage.unwrap_or(""));
        // LibreOffice goes on counting while the page style is the same, and begins again with another:
        // at 1, if it does not say otherwise.
        let before = self.page_before.take();
        let same = before.as_ref().is_some_and(|b| b.1 == bare);
        if let (Some(b), true, None) = (&before, same, first) {
            let name = b.0.clone();
            self.page_before = before;
            return name;
        }
        let number = match first {
            Some(1) => String::new(),
            Some(n) => format!(" style:first-page-number=\"{n}\""),
            None if before.is_none() => String::new(),
            None => " style:first-page-number=\"continue\"".into(),
        };
        let layout = format!("<style:page-layout-properties{props}{number}{layout}");
        let key = format!("{number}{bare}");
        // One that begins again right after another needs its own.
        if let Some(p) = self.pages.iter().find(|p| p.key == key && before.as_ref().is_none_or(|b| b.0 != p.name)) {
            self.page_before = Some((p.name.clone(), bare));
            return p.name.clone();
        }
        // Two sheets may have now other margins with the same name.
        let n = self.pages.len() + 1;
        let free = |x: &String| !self.pages.iter().any(|p| p.name.eq_ignore_ascii_case(x));
        let named = own.map(|o| (cell_styles::encode(o), o.to_string())).filter(|x| free(&x.0));
        let (name, display) = named.unwrap_or_else(|| (["Default".into(), format!("Pagina{n}")].into_iter().find(free).unwrap_or_else(|| format!("Pagina_{n}_")), String::new()));
        self.page_before = Some((name.clone(), bare));
        self.pages.push(PageStyle { key, name: name.clone(), display, usage, layout, master: master_page });
        name
    }

    /// The formats and the formulas of the tracked changes, as the file has them.
    fn write_changes(&mut self) {
        if !self.changes.are_some() {
            return;
        }
        let mut c = std::mem::take(&mut self.changes);
        c.name_formats(&mut |s| self.cell_style(s).map_or_else(|| "Default".into(), |i| format!("ce{i}")));
        if c.standard.is_empty() {
            self.warning(super::changes::TOO_MANY);
        }
        c.translate(&|i, f, c| Some(dir(self.sheets.get(i)?, f, c)), &|f| formulas::to_odf_with(f, 0, 0, &|r| self.books.reference(r)).ok());
        self.changes = c;
    }
    fn write(mut self) -> ConvResult {
        const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\" xmlns:tableooo=\"http://openoffice.org/2009/table\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" xmlns:css3t=\"http://www.w3.org/TR/css3-text/\" xmlns:ro=\"urn:rustyoffice:odf\" xmlns:form=\"urn:oasis:names:tc:opendocument:xmlns:form:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:drawooo=\"http://openoffice.org/2010/draw\"";
        const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
        self.write_changes();
        let cells = self.cell_styles_xml();
        let mut fonts: Vec<String> = self.fonts.iter().filter_map(|f| f.name.clone()).collect();
        fonts.light_sort();
        fonts.dedup();
        let decl: String = fonts.iter().map(|f| format!("<style:font-face style:name=\"{0}\" svg:font-family=\"{1}\"/>", escaped(f), escaped(&format!("'{f}'")))).collect();
        let mut content = String::with_capacity(self.auto.len() + 4096);
        content.push_str(X);
        content.push_str(&format!("<office:document-content {NS} office:version=\"1.3\"><office:scripts/><office:font-face-decls>{decl}</office:font-face-decls><office:automatic-styles>"));
        content.push_str(&as_elements(std::mem::take(&mut self.auto)));
        content.push_str(&as_elements(cells));
        if !self.images.is_empty() || !self.charts.is_empty() || self.placed_objects > 0 || !self.formulas.parts.is_empty() {
            // Without a style of its own a frame gets the outline of a drawing.
            content.push_str("<style:style style:name=\"grFrame\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"/></style:style>");
        }
        if !self.books.tables.is_empty() {
            content.push_str("<style:style style:name=\"ta_extref\" style:family=\"table\"><style:table-properties table:display=\"false\"/></style:style>");
        }
        content.push_str("</office:automatic-styles><office:body><office:spreadsheet");
        content.push_str(self.structure.as_deref().unwrap_or(""));
        content.push_str(&excel_kept::attr(&self.own));
        content.push_str(&self.own_styles);
        if self.themed && [&self.theme.major, &self.theme.minor].iter().all(|f| f.len() < 200) {
            content.push_str(&format!(" ro:theme-fonts=\"{};{}\"", escaped(&self.theme.major.replace(';', "")), escaped(&self.theme.minor.replace(';', ""))));
        }
        content.push('>');
        content.push_str(&self.changes.standard);
        // Criteria and searches as in Excel: `*` and `?`, without minding the case.
        content.push_str("<table:calculation-settings");
        content.push_str(&self.settings);
        content.push('>');
        if self.f1904 {
            content.push_str("<table:null-date table:date-value=\"1904-01-01\"/>");
        }
        content.push_str(&self.iteration);
        content.push_str("</table:calculation-settings>");
        if !self.validations.is_empty() {
            content.push_str(&format!("<table:content-validations>{}</table:content-validations>", self.validations));
        }
        let tables = std::mem::take(&mut self.tables).0;
        let end = format!(
            "{}{}{}{}{}</office:spreadsheet></office:body></office:document-content>",
            self.books.tables,
            self.persons,
            if self.names.is_empty() { String::new() } else { format!("<table:named-expressions>{}</table:named-expressions>", self.names) },
            if self.bases.is_empty() { String::new() } else { format!("<table:database-ranges>{}</table:database-ranges>", self.bases) },
            if self.pivots.is_empty() { String::new() } else { format!("<table:data-pilot-tables>{}</table:data-pilot-tables>", self.pivots) }
        );
        // Styles: the "Default" one carries the font of Excel's style 0.
        let x0 = self.xfs.first().cloned().unwrap_or_default();
        let [c0, p0, letters0] = self.looks(&x0);
        let mut common = String::new();
        let data0 = self.data_xml("N0Defecto", x0.format).map(|x| {
            common.push_str(&x);
            "N0Defecto".to_string()
        });
        let mut auto_est = String::new();
        let mut master_pages = String::new();
        for (i, p) in self.pages.iter().enumerate() {
            let usage = p.usage.map(|u| format!(" style:page-usage=\"{u}\"")).unwrap_or_default();
            auto_est.push_str(&format!("<style:page-layout style:name=\"Mpm{}\"{usage}>{}</style:page-layout>", i + 1, p.layout));
            let display = if p.display.is_empty() { String::new() } else { format!(" style:display-name=\"{}\"", escaped(&p.display)) };
            master_pages.push_str(&format!("<style:master-page style:name=\"{}\"{display} style:page-layout-name=\"Mpm{}\">{}</style:master-page>", p.name, i + 1, p.master));
        }
        if self.pages.is_empty() {
            auto_est.push_str("<style:page-layout style:name=\"Mpm1\"/>");
            master_pages.push_str("<style:master-page style:name=\"Default\" style:page-layout-name=\"Mpm1\"><style:header style:display=\"false\"/><style:footer style:display=\"false\"/></style:master-page>");
        }
        auto_est.push_str(&super::header_footer::styles(&self.header_looks));
        // Conditional formatting styles.
        for i in std::mem::take(&mut self.used_dxfs) {
            if self.named_of_dxf(i).is_some() {
                continue;
            }
            let d = self.dxfs[i].clone();
            let f = d.child("font").map(|f| self.font(f));
            let fill = d.child("fill").and_then(|f| f.child("patternFill")).and_then(|p| p.child("bgColor").and_then(|c| self.color(c)).or_else(|| p.child("fgColor").and_then(|c| self.color(c))));
            let (mut c, _) = self.cell_props(fill, d.child("border"), None, None);
            if let Some(p) = d.child("fill").filter(|f| !is_plain(f)).and_then(|f| excel_kept::paint(f, &|c| self.color(c))) {
                c.push_str(&p);
            }
            let data = d.child("numFmt").and_then(|n| {
                let id = n.num::<u32>("numFmtId")?;
                if let Some(c) = n.attr("formatCode") {
                    self.formats.entry(id).or_insert_with(|| c.to_string());
                }
                let name = format!("N{id}");
                let x = numbers::style(&name, &self.code(id)?)?;
                common.push_str(&x);
                Some(name)
            });
            common.push_str(&format!("<style:style style:name=\"Excel_Condicional_{i}\" style:family=\"table-cell\" style:parent-style-name=\"Default\""));
            if let Some(dn) = data {
                common.push_str(&format!(" style:data-style-name=\"{dn}\""));
            }
            common.push('>');
            if !c.is_empty() {
                common.push_str(&format!("<style:table-cell-properties{c}/>"));
            }
            if let Some(f) = f {
                let mut t = String::new();
                // In a conditional format only what changes counts, and also what it takes away.
                let off = |k: &str| d.child("font").and_then(|x| x.child(k)).is_some_and(|x| !x.active());
                if f.bold || off("b") {
                    t.push_str(if f.bold { " fo:font-weight=\"bold\"" } else { " fo:font-weight=\"normal\"" });
                }
                if f.italic || off("i") {
                    t.push_str(if f.italic { " fo:font-style=\"italic\"" } else { " fo:font-style=\"normal\"" });
                }
                if let Some(u) = f.underline {
                    t.push_str(&underline(u));
                } else if d.child("font").is_some_and(|x| x.child("u").is_some()) {
                    t.push_str(" style:text-underline-style=\"none\"");
                }
                if f.strike || off("strike") {
                    t.push_str(if f.strike { " style:text-line-through-style=\"solid\"" } else { " style:text-line-through-style=\"none\"" });
                }
                if let Some(c) = f.color {
                    t.push_str(&format!(" fo:color=\"{}\"{}", hex(c), said("char", c)));
                }
                if !t.is_empty() {
                    common.push_str(&format!("<style:text-properties{t}/>"));
                }
            }
            common.push_str("</style:style>");
        }
        common.push_str(&self.named_styles_xml());
        let common = self.new_shapes.map(|n| n.default_style()).unwrap_or_default() + &as_elements(common) + &if self.themed { crate::theme_color::theme(&self.theme.colors) } else { String::new() };
        let markers: String = if self.shapes > 0 { std::iter::once(super::shapes::MARKER).chain(self.gradients.values().map(String::as_str)).collect() } else { String::new() };
        let rows = self.row_default.map(|h| format!("<style:default-style style:family=\"table-row\"><style:table-row-properties style:row-height=\"{h}pt\" style:use-optimal-row-height=\"true\"/></style:default-style>")).unwrap_or_default();
        // Only there: LibreOffice gives what "Default" says to the cells where a conditional format is
        // in force, over the letter that they have.
        let text0 = as_elements(format!("<style:text-properties{letters0}/>"));
        let styles = format!(
            "{X}<office:document-styles {NS} office:version=\"1.3\"><office:font-face-decls>{decl}</office:font-face-decls><office:styles>{markers}{rows}<style:default-style style:family=\"table-cell\"><style:paragraph-properties style:tab-stop-distance=\"1.25cm\"/>{text0}</style:default-style><style:style style:name=\"Default\" style:family=\"table-cell\"{}>{}{}</style:style>{common}</office:styles><office:automatic-styles>{auto_est}</office:automatic-styles><office:master-styles>{master_pages}</office:master-styles></office:document-styles>",
            data0.as_ref().map(|d| format!(" style:data-style-name=\"{d}\"")).unwrap_or_default(),
            if c0.is_empty() { String::new() } else { as_elements(format!("<style:table-cell-properties{c0}/>")) },
            if p0.is_empty() { String::new() } else { format!("<style:paragraph-properties{p0}/>") },
        );
        let settings = format!(
            "{X}<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.3\"><office:settings><config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item config:name=\"ViewId\" config:type=\"string\">view1</config:config-item><config:config-item-map-named config:name=\"Tables\">{}</config:config-item-map-named><config:config-item config:name=\"ActiveTable\" config:type=\"string\">{}</config:config-item><config:config-item config:name=\"ShowGrid\" config:type=\"boolean\">true</config:config-item>{}</config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set>{}</office:settings></office:document-settings>",
            self.views,
            escaped(&self.active),
            if self.breaks { "<config:config-item config:name=\"ShowPageBreakPreview\" config:type=\"boolean\">true</config:config-item>" } else { "" }.to_string() + &self.hides,
            if self.manual || self.read_only {
                let item = |on: bool, k: &str, v: &str| if on { format!("<config:config-item config:name=\"{k}\" config:type=\"boolean\">{v}</config:config-item>") } else { String::new() };
                format!("<config:config-item-set config:name=\"ooo:configuration-settings\">{}{}</config:config-item-set>", item(self.manual, "AutoCalculate", "false"), item(self.read_only, "LoadReadonly", "true"))
            } else {
                String::new()
            } + &self.custom_views.settings()
        );
        let mut manifest = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>");
        for (n, _) in &self.images {
            let kind = match n.rsplit('.').next().unwrap_or("") {
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "svg" => "image/svg+xml",
                "bmp" => "image/bmp",
                "emf" => "image/x-emf",
                "wmf" => "image/x-wmf",
                crate::objects::METAFILE_EXT => crate::objects::METAFILE_KIND,
                _ => "image/png",
            };
            manifest.push_str(&format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{kind}\"/>", escaped(n)));
        }
        for (n, _, styles) in &self.charts {
            manifest.push_str(&crate::chart::manifest(n, !styles.is_empty()));
        }
        self.inside.all().for_each(|o| manifest.push_str(&o.manifest));
        (0..self.formulas.parts.len()).for_each(|i| manifest.push_str(&crate::slides::equations::manifest(i)));
        if self.changes.are_some() {
            manifest.push_str(&format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"text/xml\"/>", super::changes::FILE));
        }
        manifest.push_str("</manifest:manifest>");
        let meta = format!("{X}<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.3\"><office:meta><meta:generator>RustyOffice/{}</meta:generator>{}</office:meta></office:document-meta>", env!("CARGO_PKG_VERSION"), self.data.odf());

        let mut whole = ooxml::Packer::new(1);
        let packed = whole.push(content.as_bytes()).and_then(|()| whole.append(tables)).and_then(|()| whole.push(end.as_bytes()));
        packed.map_err(|e| e.to_string())?;
        let sum = whole.fingerprint();
        let packed = whole.finish("content.xml").map_err(|e| e.to_string())?;
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(1 << 16)));
        let bad = |e: &dyn std::fmt::Display| format!("No se pudo crear el ODS: {e}");
        let saved = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let compressed = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1));
        // `mimetype` first and uncompressed, as the standard requires.
        z.start_file("mimetype", saved).map_err(|e| bad(&e))?;
        z.write_all(b"application/vnd.oasis.opendocument.spreadsheet").map_err(|e| bad(&e))?;
        match packed {
            ooxml::Packed::Text(b) => {
                z.start_file("content.xml", compressed).map_err(|e| bad(&e))?;
                z.write_all(&b).map_err(|e| bad(&e))?;
            }
            ooxml::Packed::Zip(a) => {
                let mut a = ooxml::archive(&a).map_err(|e| bad(&e))?;
                z.raw_copy_file(a.by_index_raw(0).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
            }
        }
        for (n, b) in [("styles.xml", styles.as_bytes()), ("settings.xml", settings.as_bytes()), ("meta.xml", meta.as_bytes()), ("META-INF/manifest.xml", manifest.as_bytes())] {
            z.start_file(n, compressed).map_err(|e| bad(&e))?;
            z.write_all(b).map_err(|e| bad(&e))?;
        }
        if self.changes.are_some() {
            if let Some(x) = self.changes.file(sum) {
                z.start_file(super::changes::FILE, compressed).map_err(|e| bad(&e))?;
                z.write_all(x.as_bytes()).map_err(|e| bad(&e))?;
            }
        }
        for (n, x, styles) in &self.charts {
            z.start_file(format!("{n}/content.xml"), compressed).map_err(|e| bad(&e))?;
            z.write_all(x.as_bytes()).map_err(|e| bad(&e))?;
            if !styles.is_empty() {
                z.start_file(format!("{n}/styles.xml"), compressed).map_err(|e| bad(&e))?;
                z.write_all(styles.as_bytes()).map_err(|e| bad(&e))?;
            }
        }
        for (i, p) in self.formulas.parts.iter().enumerate() {
            for (n, x) in [("content.xml", &p.content), ("settings.xml", &p.settings)] {
                z.start_file(format!("{}/{n}", crate::slides::equations::folder(i)), compressed).map_err(|e| bad(&e))?;
                z.write_all(x.as_bytes()).map_err(|e| bad(&e))?;
            }
        }
        for (n, b) in self.inside.all().flat_map(|o| &o.parts) {
            z.start_file(n.as_str(), compressed).map_err(|e| bad(&e))?;
            z.write_all(b).map_err(|e| bad(&e))?;
        }
        for (n, b) in &self.images {
            z.start_file(n.as_str(), saved).map_err(|e| bad(&e))?;
            z.write_all(b).map_err(|e| bad(&e))?;
        }
        let bytes = z.finish().map_err(|e| bad(&e))?.into_inner();
        #[cfg(test)]
        testdir::package::check("the workbook", &bytes);
        Ok(Converted { bytes, warnings: self.warnings })
    }
}

/// The kinds of underline of Excel besides the simple one. ODF does not have those of accounting,
/// which go lower and, under a number, take the whole cell.
const UNDERLINES: [&str; 3] = ["double", "singleAccounting", "doubleAccounting"];
fn underline(kind: &str) -> String {
    format!(
        " style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"{}{}",
        if kind.starts_with("double") { " style:text-underline-type=\"double\"" } else { "" },
        if kind.ends_with("Accounting") { " ro:underline=\"accounting\"" } else { "" }
    )
}

/// Two heights closer than this, in points, are the same.
const SAME_HEIGHT: f64 = 0.05;
/// Where a column begins, in points. `cols`: first, last (from 1), width, hidden and style.
fn column_left(cols: &[(u32, u32, f64, bool, usize)], default: f64, c: u32) -> f64 {
    let (mut x, mut done) = (0., 0);
    for (a, z, w, o, _) in cols {
        if *a >= c {
            break;
        }
        x += a.saturating_sub(done) as f64 * default;
        let end = (*z).min(c);
        x += end.saturating_sub(*a) as f64 * if *o { 0. } else { *w };
        done = end;
    }
    x + (c.saturating_sub(done)) as f64 * default
}
/// The box, in points, that a shape or a picture keeps from before turning it.
fn own_box(a: &Node) -> Option<[f64; 4]> {
    let f = frame_in(a)?;
    let v = |e: &Node, k: &str| e.num::<f64>(k).filter(|v| v.is_finite()).unwrap_or(0.) / 12700.;
    let (off, ext) = f.child("off").zip(f.child("ext"))?;
    Some([v(off, "x"), v(off, "y"), v(ext, "cx"), v(ext, "cy")])
}
/// The box of its own that has what there is in an anchor.
fn frame_in(a: &Node) -> Option<&Node> {
    a.child("grpSp").and_then(|g| g.child("grpSpPr")).or_else(|| a.child("sp").or(a.child("cxnSp")).or(a.child("pic"))?.child("spPr"))?.child("xfrm")
}
/// How much a shape, a picture or a group of a drawing is turned, in degrees, if it is.
fn turn_of(a: &Node) -> Option<f64> {
    Some(frame_in(a)?.num::<f64>("rot")? / 60_000.).filter(|r| r.is_finite() && *r != 0.)
}
/// Rows with a height of their own, to know where what floats falls.
struct RowHeights {
    /// (row, its top, its height), sorted.
    rows: Vec<(u32, f64, f64)>,
    default: f64,
}
impl RowHeights {
    fn top(&self, f: u32) -> f64 {
        let i = self.rows.partition_point(|r| r.0 < f);
        match self.rows.get(i.wrapping_sub(1)) {
            Some((k, top, height)) => top + height + (f - k - 1) as f64 * self.default,
            None => f as f64 * self.default,
        }
    }
}
/// Only for sheets with drawings: it goes through the rows once more.
fn row_heights(q: &mut Package, path: &str, data: &Around, default: f64, hidden: bool) -> RowHeights {
    let mut h = RowHeights { rows: vec![], default: if hidden { 0. } else { default } };
    q.rows_again();
    // What could be read of them.
    let _ = q.with_rows(path, |r| {
        heights_of(&mut data.of(r)?, &mut h, default, hidden);
        Ok(())
    });
    h
}
/// Which picture of a cell the one just opened is.
fn picture_of(v: &ooxml::cell_pictures::Pictures, l: &Reader) -> Option<usize> {
    let vm = (l.attr_num::<u32>("vm")? as usize).checked_sub(1)?;
    v.get(vm)?.is_some().then_some(vm)
}
/// The cells of a sheet that are a picture, up to those that fit in one.
fn pictures_in(data: &mut dyn std::io::Read, v: &ooxml::cell_pictures::Pictures, o: &mut Vec<((u32, u32), usize)>) {
    let Ok(mut l) = Reader::new(data) else { return };
    let (mut row, mut next) = (0, 0);
    while o.len() < super::read_ods::MAX_FLOATING {
        match l.next() {
            Ok(Ev::Open) if l.name() == b"row" => {
                row = l.attr_num::<u32>("r").filter(|r| (1..=MAX_ROWS).contains(r)).map_or(next, |r| r - 1);
                next = row + 1;
            }
            Ok(Ev::Open) if l.name() == b"c" && l.attr_bool(b"t") == Some(b"e") => {
                if let (Some(vm), Some(c)) = (picture_of(v, &l), l.attr_bool(b"r").and_then(col_of_ref)) {
                    o.push(((row, c), vm));
                }
            }
            Ok(Ev::End) | Err(_) => return,
            _ => {}
        }
    }
}
fn heights_of(data: &mut dyn std::io::Read, h: &mut RowHeights, default: f64, hidden: bool) {
    let Ok(mut l) = Reader::new(data) else { return };
    let mut auto = 0;
    loop {
        match l.next() {
            Ok(Ev::Open) if l.name() == b"row" => {
                let f = l.attr_num::<u32>("r").filter(|r| *r >= 1 && *r <= MAX_ROWS).map_or(auto, |r| r - 1);
                auto = f + 1;
                let zero = hidden;
                let hidden = matches!(l.attr_bool(b"hidden"), Some(b"1" | b"true"));
                let own = l.attr_num::<f64>("ht").filter(|x| (0. ..410.).contains(x));
                let own = if hidden { Some(0.) } else { own.filter(|x| (x - default).abs() > 0.01).or(zero.then_some(default)) };
                if let Some(x) = own.filter(|_| h.rows.last().is_none_or(|r| r.0 < f)) {
                    let top = h.top(f);
                    h.rows.push((f, top, x));
                }
            }
            Ok(Ev::End) | Err(_) => return,
            _ => {}
        }
    }
}
pub(super) fn skip_ooxml(l: &mut Reader) -> Result<(), ooxml::Error> {
    let mut p = 1;
    while p > 0 {
        match l.next()? {
            Ev::Open => p += 1,
            Ev::Close => p -= 1,
            Ev::End => return Err(ooxml::Error::Corrupt("XML incompleto".into())),
            Ev::Text => {}
        }
    }
    Ok(())
}

/// Where the `sheetData` of a part is. What is around it is read as a tree; the rows, as they come.
struct Around {
    begin: u64,
    end: u64,
    /// Some row says its level.
    outlined: bool,
}
impl Around {
    /// What is not the rows, and where they are. The part is read by pieces of `size`.
    fn read(r: &mut dyn std::io::Read, size: usize) -> Result<(Vec<u8>, Around), ooxml::Error> {
        use std::io::Read;
        let mut more = |b: &mut Vec<u8>| {
            // What goes in a tree is not the rows: it has the limit of any other part.
            if b.len() > MAX_AROUND {
                return Err(ooxml::Error::Large);
            }
            // Twice as much each time: what is there is looked at again.
            (&mut *r).take(size.max(b.len()) as u64).read_to_end(b).map_err(ooxml::Error::from_io)
        };
        let mut b = vec![];
        while more(&mut b)? > 0 && find_sheet_data(&b).0 == b.len() {}
        let level = memchr::memmem::Finder::new(b"outlineLevel");
        let (begin, _) = find_sheet_data(&b);
        let mut after = b.split_off(begin);
        let Some(tag) = memchr::memchr(b'>', &after).filter(|k| after[k - 1] != b'/') else {
            let end = find_sheet_data(&after).1;
            let rest = after.split_off(end);
            b.extend_from_slice(&rest);
            while more(&mut b)? > 0 {}
            return Ok((b, Around { begin: begin as u64, end: (begin + end) as u64, outlined: false }));
        };
        let name = after[1..tag].split(|c| c.is_ascii_whitespace()).next().unwrap_or_default();
        let closing = [b"</", name].concat();
        // What there is after the last closing one, if any has been seen, and how much there was before `after`.
        let (mut at, mut end, mut outlined) = (begin as u64, None, false);
        let mut seen = 0;
        loop {
            // Whole, with its `>`: the last ones are looked at again with what comes. There may be thousands,
            // as in a comment, and what is before them is taken out once.
            let mut cut = 0;
            while let Some(k) = memchr::memmem::find(&after[seen..], &closing).map(|k| k + seen) {
                let Some(z) = memchr::memchr(b'>', &after[k..]) else { break };
                cut = k + z + 1;
                seen = cut;
            }
            if cut > 0 {
                outlined = outlined || level.find(&after[..cut]).is_some();
                at += cut as u64;
                end = Some(at);
                after.drain(..cut);
            }
            if end.is_none() {
                outlined = outlined || level.find(&after).is_some();
                let keep = after.len().min(closing.len() + 16);
                at += (after.len() - keep) as u64;
                after.drain(..after.len() - keep);
            } else {
                seen = after.len().saturating_sub(closing.len() + 16);
            }
            if more(&mut after)? == 0 {
                break;
            }
        }
        let end = match end {
            Some(end) => {
                b.append(&mut after);
                end
            }
            None => at + after.len() as u64,
        };
        Ok((b, Around { begin: begin as u64, end, outlined }))
    }
    /// The rows, from the whole part.
    fn of<'a>(&self, r: &'a mut dyn std::io::Read) -> Result<impl std::io::Read + 'a, ooxml::Error> {
        use std::io::Read;
        std::io::copy(&mut (&mut *r).take(self.begin), &mut std::io::sink()).map_err(ooxml::Error::from_io)?;
        Ok(r.take(self.end - self.begin))
    }
}

/// Longest prefix of a namespace that is looked for.
const MAX_PREFIX: usize = 100;
/// Position of the `sheetData` element in a sheet's XML: (start of its tag, end of its closing tag).
fn find_sheet_data(b: &[u8]) -> (usize, usize) {
    let mut from = 0;
    while let Some(i) = memchr::memmem::find(&b[from..], b"sheetData").map(|i| i + from) {
        // Backwards up to the `<` (with an optional namespace prefix).
        let mut a = i;
        while a > 0 && i - a < MAX_PREFIX && (b[a - 1].is_ascii_alphanumeric() || b[a - 1] == b':' || b[a - 1] == b'_') {
            a -= 1;
        }
        let next = b.get(i + 9).copied();
        if a > 0 && b[a - 1] == b'<' && matches!(next, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')) {
            let begin = a - 1;
            let name = &b[a..i + 9];
            let tag_close = match memchr::memchr(b'>', &b[i..]) {
                Some(k) => i + k,
                None => return (b.len(), b.len()),
            };
            if b[tag_close - 1] == b'/' {
                return (begin, tag_close + 1);
            }
            let mut closing = Vec::with_capacity(name.len() + 3);
            closing.extend_from_slice(b"</");
            closing.extend_from_slice(name);
            let end = memchr::memmem::rfind(&b[tag_close..], &closing).map(|k| tag_close + k);
            return match end.and_then(|f| memchr::memchr(b'>', &b[f..]).map(|k| f + k + 1)) {
                Some(f) => (begin, f),
                None => (begin, b.len()),
            };
        }
        from = i + 9;
    }
    (b.len(), b.len())
}

/// How much of a cell the lines or dots of a pattern cover. `None` for those without a pattern.
fn coverage(pattern: &str) -> Option<f64> {
    Some(match pattern {
        "darkGray" | "darkTrellis" => 0.75,
        "mediumGray" | "darkHorizontal" | "darkVertical" | "darkDown" | "darkUp" | "darkGrid" => 0.5,
        "lightGrid" | "lightTrellis" => 0.4,
        "lightGray" | "lightHorizontal" | "lightVertical" | "lightDown" | "lightUp" => 0.25,
        "gray125" => 0.125,
        "gray0625" => 0.0625,
        _ => return None,
    })
}
/// The colour that `k` of one over another looks like from afar.
fn mixed(over: Color, under: Color, k: f64) -> Color {
    let one = |s: u32| ((over >> s & 255) as f64 * k + (under >> s & 255) as f64 * (1. - k)).round() as Color;
    one(16) << 16 | one(8) << 8 | one(0)
}

fn threshold(v: &Node) -> (String, &'static str) {
    let val = v.attr("val").or(v.child("f").map(|f| f.text.trim())).unwrap_or("0").to_string();
    let t = match v.attr("type").unwrap_or("num") {
        "min" => "minimum",
        "max" => "maximum",
        "percentile" => "percentile",
        "percent" => "percent",
        "formula" => "formula",
        _ => "number",
    };
    let val = if t == "formula" { formulas::to_odf(&val, 0, 0).map(|f| f.trim_start_matches("of:=").to_string()).unwrap_or(val) } else { val };
    (val, t)
}

/// The parts of a text with letters of several kinds. `line`: goes to the next one.
fn spans(t: &mut String, r: &[(String, Option<String>)], line: &mut dyn FnMut(&mut String)) {
    for (x, s) in r {
        for (i, p) in x.split('\n').enumerate() {
            if i > 0 {
                line(t);
            }
            let p = p.trim_end_matches('\r');
            match s {
                _ if p.is_empty() => {}
                Some(s) => {
                    t.push_str(&format!("<text:span text:style-name=\"{s}\">"));
                    odf_text(t, p);
                    t.push_str("</text:span>");
                }
                None => odf_text(t, p),
            }
        }
    }
}
/// Whether a fill is of one colour.
fn is_plain(f: &Node) -> bool {
    f.child("patternFill").and_then(|p| p.attr("patternType")).is_none_or(|k| coverage(k).is_none()) && f.child("gradientFill").is_none()
}
#[allow(clippy::too_many_arguments)]
fn database(base: &str, extra: &str, inside: &str, sheet: &str, r: (u32, u32, u32, u32), (a, extensions): (&Node, Option<&Node>), dxf: &dyn Fn(usize) -> Option<Color>, f1904: bool, left: &mut usize) -> (String, bool) {
    let buttons = if extra.contains("display-filter-buttons") { "" } else { " table:display-filter-buttons=\"true\"" };
    let mut o = format!("<table:database-range table:name=\"{}\" table:target-range-address=\"{}\"{buttons}{extra}", escaped(base), escaped(&range_address(sheet, &r)));
    let filter = filter_tree(a, extensions, dxf, f1904, left);
    let inside = filter.as_deref().unwrap_or_default().to_string() + inside;
    if inside.is_empty() { o.push_str("/>") } else { o.push_str(&format!(">{inside}</table:database-range>")) }
    (o, filter.is_some())
}
/// Branches of a filter, and what all those of a book may take when their conditions are repeated in them.
const MAX_BRANCHES: usize = 64;
const MAX_FILTERS: usize = 16 << 20;
/// The conditions of an `autoFilter`, empty without any. `None`: they do not fit.
fn filter_tree(a: &Node, extensions: Option<&Node>, dxf: &dyn Fn(usize) -> Option<Color>, f1904: bool, left: &mut usize) -> Option<String> {
    let columns = filter_columns(a, dxf, f1904);
    let mut branches = product(&columns, left)?;
    // The conditions joined by OR, each branch as a filter.
    let any = extensions.and_then(|x| x.all_items("ext").find(|x| x.attr("uri") == Some(ooxml::FILTER_ANY))).and_then(|x| x.child("any"));
    let any: Vec<_> = any.iter().flat_map(|x| x.all_items("autoFilter")).filter(|x| x.attr("ref") == a.attr("ref")).take(MAX_BRANCHES).map(|x| filter_columns(x, dxf, f1904)).collect();
    let mut all = vec![];
    for x in &any {
        all.extend(product(x, left)?);
    }
    // One that asks for nothing lets everything through.
    let both = [branches, all];
    branches = if both[1].is_empty() || both[1].iter().any(Vec::is_empty) { product(&both[..1], left)? } else { product(&both, left)? };
    if branches.iter().all(Vec::is_empty) {
        return Some(String::new());
    }
    // LibreOffice takes a condition that is alone after an AND as one more of it.
    let and = branches.iter().any(|r| r.len() > 1);
    let mut o = String::from("<table:filter>");
    let or = branches.len() > 1;
    o.push_str(if or { "<table:filter-or>" } else { "" });
    for r in &branches {
        o.push_str(if and { "<table:filter-and>" } else { "" });
        r.iter().for_each(|c| o.push_str(c));
        o.push_str(if and { "</table:filter-and>" } else { "" });
    }
    o.push_str(if or { "</table:filter-or></table:filter>" } else { "</table:filter>" });
    Some(o)
}
/// AND of ORs of ANDs, as OR of ANDs: ODF has no other way to put an OR inside. `None`: there are too
/// many, or they take more than what is `left`.
fn product<'a, S: AsRef<str>>(columns: &'a [Vec<Vec<S>>], left: &mut usize) -> Option<Vec<Vec<&'a str>>> {
    let n = columns.iter().try_fold(1usize, |n, c| Some(n * c.len()).filter(|n| (1..=MAX_BRANCHES).contains(n)))?;
    if n > 1 {
        let size: usize = columns.iter().map(|c| n / c.len() * c.iter().flatten().map(|x| x.as_ref().len()).sum::<usize>()).sum();
        *left = left.checked_sub(size)?;
    }
    let branch = |b: usize| {
        let mut stride = n;
        let mut o = vec![];
        for c in columns {
            stride /= c.len();
            o.extend(c[b / stride % c.len()].iter().map(|x| x.as_ref()));
        }
        o
    };
    Some((0..n).map(branch).collect())
}
/// The columns of an `autoFilter`: each one is a list of alternatives (OR), each a list of conditions (AND).
fn filter_columns(a: &Node, dxf: &dyn Fn(usize) -> Option<Color>, f1904: bool) -> Vec<Vec<Vec<String>>> {
    let mut columns: Vec<Vec<Vec<String>>> = vec![];
    let cond = |k: u32, op: &str, v: &str, extra: &str| {
        let number = v.parse::<f64>().is_ok();
        format!(
            "<table:filter-condition table:field-number=\"{k}\" table:value=\"{}\" table:operator=\"{}\"{}{extra}",
            escaped(v),
            escaped(op),
            if number { " table:data-type=\"number\"" } else { "" }
        )
    };
    for c in a.all_items("filterColumn") {
        let Some(k) = c.num::<u32>("colId") else { continue };
        if let Some(f) = c.child("filters") {
            let vals: Vec<&str> = f.all_items("filter").filter_map(|x| x.attr("val")).collect();
            let blank = matches!(f.attr("blank"), Some("1" | "true"));
            // Blank cells go in the set as an empty value, as LibreOffice does.
            let mut either: Vec<Vec<String>> = super::date_filter::stretches(f, f1904).iter().map(|(a, b)| vec![cond(k, ">=", &a.to_string(), "/>"), cond(k, "<", &b.to_string(), "/>")]).collect();
            if vals.is_empty() && blank {
                either.push(vec![cond(k, "empty", "", "/>")]);
            } else if !vals.is_empty() {
                let mut x = cond(k, "=", vals[0], ">");
                for v in vals.iter().chain(blank.then_some(&"")) {
                    x.push_str(&format!("<table:filter-set-item table:value=\"{}\"/>", escaped(v)));
                }
                x.push_str("</table:filter-condition>");
                either.push(vec![x]);
            }
            if !either.is_empty() {
                columns.push(either);
            }
        } else if let Some(v) = c.child("dynamicFilter").and_then(super::date_filter::quick) {
            columns.push(vec![v.into_iter().map(|(op, v)| cond(k, op, &v.to_string(), "/>")).collect()]);
        } else if let Some(cf) = c.child("customFilters") {
            let mut v = vec![];
            for x in cf.all_items("customFilter") {
                // Excel writes "is not blank" as different from a space.
                let t = x.attr("val").filter(|v| !v.trim().is_empty()).unwrap_or("");
                let (op, val) = match x.attr("operator").unwrap_or("equal") {
                    "notEqual" if t.is_empty() => ("!empty", String::new()),
                    "equal" if t.is_empty() => ("empty", String::new()),
                    "notEqual" if t.starts_with('*') && t.ends_with('*') && t.len() > 1 => ("does-not-contain", t.trim_matches('*').to_string()),
                    "equal" if t.starts_with('*') && t.ends_with('*') && t.len() > 1 => ("contains", t.trim_matches('*').to_string()),
                    "notEqual" if t.ends_with('*') && !t[..t.len() - 1].contains(['*', '?']) => ("does-not-begin-with", t.trim_end_matches('*').to_string()),
                    "notEqual" if t.starts_with('*') && !t[1..].contains(['*', '?']) => ("does-not-end-with", t.trim_start_matches('*').to_string()),
                    "equal" if t.ends_with('*') => ("begins-with", t.trim_end_matches('*').to_string()),
                    "equal" if t.starts_with('*') => ("ends-with", t.trim_start_matches('*').to_string()),
                    "equal" => ("=", t.to_string()),
                    "notEqual" => ("!=", t.to_string()),
                    "lessThan" => ("<", t.to_string()),
                    "lessThanOrEqual" => ("<=", t.to_string()),
                    "greaterThan" => (">", t.to_string()),
                    "greaterThanOrEqual" => (">=", t.to_string()),
                    _ => continue,
                };
                v.push(cond(k, op, &val, "/>"));
            }
            match (v.len(), matches!(cf.attr("and"), Some("1" | "true"))) {
                (0, _) => {}
                (_, true) | (1, _) => columns.push(vec![v]),
                _ => columns.push(v.into_iter().map(|x| vec![x]).collect()),
            }
        } else if let Some(t) = c.child("colorFilter") {
            columns.push(vec![vec![super::color_filter::odf(k, t, dxf)]]);
        } else if let Some(t) = c.child("top10") {
            let op = match (matches!(t.attr("top"), Some("0" | "false")), matches!(t.attr("percent"), Some("1" | "true"))) {
                (false, false) => "top values",
                (true, false) => "bottom values",
                (false, true) => "top percent",
                (true, true) => "bottom percent",
            };
            if let Some(n) = t.attr("val") {
                columns.push(vec![vec![cond(k, op, n, "/>")]]);
            }
        }
    }
    columns
}

/// Excel serial number of the day after 9999-12-31, its last date.
const MAX_DATE: f64 = 2_958_466.;

/// Excel serial number to ODF ISO date.
fn iso_date(v: f64, f1904: bool) -> String {
    let v = v.clamp(0., MAX_DATE);
    // A sum of days that falls short by the last bits is seen as the whole one.
    let v = if (v - v.round()).abs() < 1e-9 { v.round() } else { v };
    let base = if f1904 { super::days(1904, 1, 1) } else { super::days(1899, 12, 30) };
    let d = v.floor();
    let (y, m, dd) = civil(base + d as i64);
    let (s, part) = seconds(v - d, v);
    if s == 0 && part.is_empty() {
        format!("{y:04}-{m:02}-{dd:02}")
    } else {
        // What is so near the next day that it is that day would need another date.
        let (s, part) = if s >= 86400 { (86399, String::new()) } else { (s, part) };
        format!("{y:04}-{m:02}-{dd:02}T{:02}:{:02}:{:02}{part}", s / 3600, s / 60 % 60, s % 60)
    }
}
/// The whole seconds of some days and, as text, the part of a second: as far as a number of the
/// size of `of` can say it.
fn seconds(days: f64, of: f64) -> (i64, String) {
    let decimals = if of.abs() < 1e5 { 5 } else { 3 };
    let unit = 10i64.pow(decimals as u32);
    let s = days * 86400.;
    // Beyond this there is no part of a second in the number.
    if s.abs() > 1e12 {
        return (s.round() as i64, String::new());
    }
    let n = (s * unit as f64).round() as i64;
    let part = format!(".{:0decimals$}", n % unit);
    (n / unit, part.trim_end_matches('0').trim_end_matches('.').to_string())
}

/// Days to an ISO 8601 duration (`PT36H00M00S`).
fn duration(v: f64) -> String {
    let neg = v < 0.;
    let (s, part) = seconds(v.abs(), v);
    format!("{}PT{:02}H{:02}M{:02}{part}S", if neg { "-" } else { "" }, s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The rows of a part are found the same whole and by pieces, wherever these are cut.
    #[test]
    fn where_the_rows_are() {
        let rows = "<row r=\"1\" outlineLevel=\"1\"><c><v>1</v></c></row><row/>";
        for (name, x) in [
            ("usual", format!("<worksheet><cols/><sheetData>{rows}</sheetData><mergeCells/></worksheet>")),
            ("prefix", format!("<x:worksheet><x:sheetData a='b'>{rows}</x:sheetData ><x:a/></x:worksheet>")),
            ("twice", format!("<a><sheetData>{rows}</sheetData><b/><sheetData>{rows}</sheetData><c/></a>")),
            ("in a comment", format!("<a><sheetData>{rows}</sheetData><!-- </sheetData></sheetData> --></a>")),
            ("empty", "<a><sheetData/><c/></a>".into()),
            ("nothing in it", "<a><sheetData></sheetData><c/></a>".into()),
            ("never closed", format!("<a><sheetData>{rows}")),
            ("another name", "<a><sheetDataX/><xsheetData>".into()),
            ("cut", "<a><sheetData".into()),
            ("", String::new()),
        ] {
            let b = x.as_bytes();
            let (begin, end) = find_sheet_data(b);
            for size in 1..x.len() + 2 {
                let (rest, at) = Around::read(&mut &*b, size).unwrap();
                assert_eq!((at.begin as usize, at.end as usize), (begin, end), "{name} {size}");
                assert_eq!(String::from_utf8(rest).unwrap(), format!("{}{}", &x[..begin], &x[end..]), "{name} {size}");
                assert_eq!(at.outlined, x[begin..end].contains("outlineLevel"), "{name} {size}");
            }
        }
        // What would take minutes if each one looked at the rest again.
        let clock = testdir::CpuTimer::start();
        for x in [format!("<a><sheetData></sheetData><!--{}--></a>", "</sheetData>".repeat(1_000_000)), format!("<a>{}</a>", "sheetData".repeat(1_000_000)), format!("<a><sheetData>{}", "</sheetData ".repeat(1_000_000))] {
            Around::read(&mut x.as_bytes(), PIECE).unwrap();
        }
        assert!(clock.elapsed().as_secs() < 3, "{:?}", clock.elapsed());
    }
    #[test]
    fn dates() {
        assert_eq!(iso_date(45366., false), "2024-03-15");
        assert_eq!(iso_date(45366.5, false), "2024-03-15T12:00:00");
        // Found by the fuzzer: a huge number in a date cell overflowed.
        assert_eq!(iso_date(2_958_465., false), "9999-12-31");
        for v in [1e308, f64::INFINITY, f64::NAN, -1e308] {
            iso_date(v, true);
        }
        assert_eq!(duration(1.5), "PT36H00M00S");
        assert_eq!(duration(-0.25), "-PT06H00M00S");
        // A lap of 1:23.45, and what is not seen of a moment.
        assert_eq!(duration(83.45 / 86400.), "PT00H01M23.45S");
        assert_eq!(iso_date(45283.7561, false), "2023-12-23T18:08:47.04");
        for v in [0.1, 45283.7561, 45283.99999, 1234.5678, 45283. + 1. / 3., 0.000001] {
            let back = super::super::read_ods::date_serial(&iso_date(v, false), false).unwrap();
            assert!((back - v).abs() < 2e-10, "{v} {back}");
            let back = super::super::read_ods::time_serial(&duration(v)).unwrap();
            assert!((back - v).abs() < 2e-10, "{v} {back}");
        }
        // What somebody typed is the same number again.
        for i in 0..2000 {
            let v = (452_830_000 + i * 37) as f64 / 10_000.;
            assert_eq!(super::super::read_ods::date_serial(&iso_date(v, false), false), Some(v));
            assert_eq!(super::super::read_ods::time_serial(&duration(v)), Some(v));
        }
        // All the seconds of a day are whole.
        for s in (0..86400).step_by(7) {
            assert!(!iso_date(45283. + s as f64 / 86400., false).contains('.') && !duration(s as f64 / 86400.).contains('.'), "{s}");
        }
        duration(1e300);
    }
    #[test]
    fn headers() {
        assert_eq!(super::super::header_footer::regions("&CPágina &P", &Default::default(), &mut Default::default()), "<style:region-center><text:p>Página <text:page-number>1</text:page-number></text:p></style:region-center>");
        assert!(super::super::header_footer::regions("&L&A&R&D", &Default::default(), &mut Default::default()).contains("<style:region-left><text:p><text:sheet-name>"));
    }
    #[test]
    fn finds_sheetdata() {
        let b = b"<worksheet><cols/><sheetData><row/></sheetData><mergeCells/></worksheet>";
        let (a, f) = find_sheet_data(b);
        assert_eq!(&b[a..f], b"<sheetData><row/></sheetData>");
        let b = b"<x:worksheet><x:sheetData/><x:pageMargins/></x:worksheet>";
        let (a, f) = find_sheet_data(b);
        assert_eq!(&b[a..f], b"<x:sheetData/>");
    }
    #[test]
    fn ranges() {
        assert_eq!(range("A1:B3"), Some((0, 0, 2, 1)));
        assert_eq!(range("$C:$C"), Some((0, 2, MAX_ROWS - 1, 2)));
        assert_eq!(range("Hoja!$2:$3"), Some((1, 0, 2, MAX_COLS - 1)));
    }
}
