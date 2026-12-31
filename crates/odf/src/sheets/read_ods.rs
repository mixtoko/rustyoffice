//! ODS to XLSX.
//!
//! `content.xml` is read as a stream and each sheet is written directly as `sheetData`; only the small
//! parts (styles, settings, validations, comments) are read as a tree.
use ooxml::form_controls as fc;
use ooxml::light_sort::LightSort as _;
use super::excel_kept;
use crate::slides::{cell_fill, ppt_kept::Own};
use super::{cell, col_letters, color_hex, color_said, short, days, xml_escape, escaped, formulas, numbers, push_num, points};
use crate::{Converted, ConvResult};
use ooxml::xml::{unescape, unescape_into, local, Ev, Reader, Node};
use ooxml::Error;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::{Cursor, Read, Write};

mod cell_styles;
mod pivot_lines;
mod pivots;
mod repeats;

const MAX_COLS: u32 = 16_384;
pub(super) const MAX_ROWS: u32 = 1_048_576;
/// Cells written in the whole workbook: a small file cannot ask for a billion.
const MAX_CELLS: u64 = ooxml::MAX_CELLS;
/// Of them, those that only a repeated row asks for: eleven whole columns filled down to the end.
/// A few bytes ask for them, and with some more the sheet is too large for the engine to read it.
/// Fewer in debug builds and in the fuzzer, where a million cells take seconds.
pub(super) const MAX_REPEATED_CELLS: u64 = if cfg!(debug_assertions) { 1_500_000 } else { 12_000_000 };
/// Copies along its row that each cell of the file may ask for, on average, and those that do not
/// count: with whole rows of them a file of 4 kB took half a gigabyte, and what came out was
/// too large for the engine to read it.
const COPIES_PER_CELL: u64 = 1000;
const FREE_COPIES: u64 = 1_000_000;
/// Both begin alike, and are said when it is opened: what is not there cannot be saved over the file.
const TOO_WIDE: &str = "La hoja es demasiado grande y faltan celdas: para tenerlas todas, divídela en varios archivos con el programa que la hizo.";
const TOO_LONG: &str = "La hoja es demasiado grande y faltan filas: para tenerlas todas, divídela en varios archivos con el programa que la hizo.";
/// Whether a warning says that part of the cells is missing.
pub(super) fn is_short(w: &str) -> bool {
    [TOO_WIDE, TOO_LONG].contains(&w)
}
/// Empty formatted rows that are written one by one before we stop doing so.
const MAX_FORMATTED_ROWS: u64 = 200_000;
/// Text of the rows of a sheet, and of the texts of all, before the rest is left out.
const MAX_DATA: usize = 2 << 30;
const MAX_TEXTS: usize = 1 << 30;
/// How each row starts.
const ROW: &str = "<row r=\"";
const MAX_WARNINGS: usize = 40;
/// Pictures, charts and objects of a sheet, but for one more.
pub(super) const MAX_FLOATING: usize = 5_000;
/// `style:rotation-align="none"` in `alignment`.
const UPRIGHT: &str = " ro:upright=\"1\"";
/// Height of a row of LibreOffice, in points, where the file says nothing.
const DEFAULT_HEIGHT: f64 = 12.8;
const DEFAULT_WIDTH: f64 = 2.258 * 72. / 2.54;
/// Columns of a sheet of LibreOffice, up to 7.4.
const OLD_MAX_COLS: u32 = 1024;
/// That of a sheet of Excel, or of ours, saved as ODS.
const EXCEL_WIDTH: f64 = 48.;

/// FNV-1a: much faster than SipHash for short keys, and no risk here (it is only a cache).
#[derive(Default)]
struct Fnv(u64);
impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for x in b {
            h = (h ^ *x as u64).wrapping_mul(0x100_0000_01b3);
        }
        self.0 = h;
    }
}
type Map<V> = HashMap<String, V, BuildHasherDefault<Fnv>>;

fn corrupt(s: &str) -> Error {
    Error::Corrupt(s.into())
}

/// Stretches of columns with one format looked at for the empty cells of all the rows.
const MAX_STRETCHES: u32 = 20_000_000;
/// Links of a sheet.
const MAX_LINKS: u32 = 10_000;
pub fn convert(b: &[u8], to_read: bool) -> ConvResult {
    crate::allowance::whole_of(b, || convert_inside(b, to_read))
}
fn convert_inside(b: &[u8], to_read: bool) -> ConvResult {
    // The formulas that name tables only count if all those tables are there: otherwise other
    // programs would say that the file is broken.
    let mut x = read(b, true)?;
    if x.tables_named.iter().any(|n| !x.table_names.contains(n)) {
        x = read(b, false)?;
    }
    x.finalize(to_read)
}
/// How the parts that only this program reads are compressed.
pub(super) fn fast() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1))
}
/// Rows with fewer bytes than this are always compressed, and those with more do not fit in memory
/// as they are.
const LOOSE: std::ops::Range<usize> = 1 << 20..128 << 20;
/// Writes a text and frees it little by little: it may be half of the memory in use.
fn write_freeing(mut s: String, o: &mut impl Write) -> std::io::Result<()> {
    // A few pieces: where giving back the end of a text copies the rest, many would take long.
    let piece = (s.len() / 8).max(1 << 20);
    let mut pieces = vec![];
    while s.len() > piece {
        let mut k = s.len() - piece;
        while !s.is_char_boundary(k) {
            k -= 1;
        }
        pieces.push(s.split_off(k));
        s.shrink_to_fit();
    }
    pieces.push(s);
    while let Some(s) = pieces.pop() {
        o.write_all(s.as_bytes())?;
    }
    Ok(())
}
/// Empty rows repeated more than this are not written with the format of their columns.
pub(super) const MANY_ROWS: u32 = 4096;
/// Empty cells written with the format of their column, in a row and in all: beyond, the columns
/// keep it down to the last row.
const MAX_INHERITED: (u32, u64) = (1024, 500_000);
/// Written by this program, and whether it was up to 0.5.0, which did not say its version.
pub(super) fn is_own(meta: &[u8]) -> (bool, bool) {
    let k = b"<meta:generator>RustyOffice";
    let next = memchr::memmem::find(meta, k).and_then(|i| meta.get(i + k.len()));
    (matches!(next, Some(b'<' | b'/')), next == Some(&b'<'))
}
fn read(b: &[u8], structured: bool) -> Result<Ods, String> {
    let r = read_measured(b, structured);
    if !matches!(&r, Err(_) | Ok(Ods { cut: true, .. })) {
        return r;
    }
    // One that this program wrote wrong is read as it had to be.
    if let Some(mut x) = mended(b).and_then(|b| read_measured(&b, structured).ok()).filter(|x| !x.cut) {
        x.warning(super::MENDED);
        return Ok(x);
    }
    r.map(|mut x| {
        x.warning(super::CUT);
        x
    })
}
/// Versions 0.5.0 to 0.7.0 joined equal rows that each opened a group, and wrote that those groups
/// were rows: `<table:table-row table:number-rows-repeated="2"-group>`. With them opened again as
/// many times as it says, each before its row, nothing is missing. `None`: it is not that.
fn mended(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(b"PK") {
        return groups_again(b);
    }
    let mut q = ooxml::Package::from_bytes(b.to_vec()).ok()?;
    let x = groups_again(&q.part("content.xml").ok()?)?;
    q.set("content.xml", x);
    q.write().ok()
}
fn groups_again(b: &[u8]) -> Option<Vec<u8>> {
    const START: &[u8] = b"<table:table-row table:number-rows-repeated=\"";
    const END: &[u8] = b"</table:table-row>";
    // Those rows were nearly empty.
    const MOST_MORE: usize = 64 << 20;
    let find = memchr::memmem::Finder::new(START);
    let (mut o, mut done, mut at) = (vec![], 0, 0);
    while let Some(i) = find.find(&b[at..]) {
        let from = at + i;
        at = from + START.len();
        let digits = b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
        if !b[at + digits..].starts_with(b"\"-group") {
            continue;
        }
        // There are no more levels than that.
        let n: usize = std::str::from_utf8(&b[at..at + digits]).ok()?.parse().ok().filter(|n| (2..=7).contains(n))?;
        let rest = at + digits + 1;
        let end = rest + memchr::memmem::find(&b[rest..], END)? + END.len();
        o.extend_from_slice(&b[done..from]);
        if o.len() + n * (end - rest) > b.len() + MOST_MORE {
            return None;
        }
        for _ in 0..n {
            o.extend_from_slice(b"<table:table-row");
            o.extend_from_slice(&b[rest..end]);
        }
        (done, at) = (end, end);
    }
    if done == 0 {
        return None;
    }
    o.extend_from_slice(&b[done..]);
    Some(o)
}
fn read_measured(b: &[u8], structured: bool) -> Result<Ods, String> {
    match read_with(b, structured, None) {
        // A table whose columns have a format: before its rows it has to be known whether they
        // reach the last one. Few files need it, and nearly nothing of this one has been read yet.
        Err(e) if e == MEASURE => {
            let mut whole = vec![];
            if b.starts_with(b"PK") {
                let mut q = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
                q.with_rows("content.xml", |r| Ok(whole = super::reach::tables(r)?)).map_err(|e| e.to_string())?;
            } else {
                whole = super::reach::tables(b).map_err(|e| e.to_string())?;
            }
            read_with(b, structured, Some(whole))
        }
        r => r,
    }
}
/// What stops the reading until the tables have been measured.
const MEASURE: &str = "ods: measure the tables";
fn read_with(b: &[u8], structured: bool, whole: Option<Vec<bool>>) -> Result<Ods, String> {
    let mut x = Ods { structured, reach: whole, ..Default::default() };
    if b.starts_with(b"PK") {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
        if q.names().any(crate::macros::is_macro) {
            x.warning(crate::macros::NOTICE);
        }
        if q.exists("settings.xml") && q.with_part("settings.xml", |r| x.document(r, Part::Settings)).is_err() {
            x.warning("No se pudieron leer los ajustes de la vista.");
        }
        if q.exists("styles.xml") && q.with_part("styles.xml", |r| x.document(r, Part::Styles)).is_err() {
            x.warning("Los estilos estaban dañados: se usan los de por defecto.");
        }
        (x.own, x.escaped_already) = q.part("meta.xml").map_or((false, false), |b| is_own(&b));
        let r = q.with_rows("content.xml", |r| x.document(r, Part::Content));
        if x.measure {
            return Err(MEASURE.into());
        }
        r.map_err(|e| e.to_string())?;
        // Its formats go by name.
        if q.exists(super::changes::FILE) {
            if x.x.xfs.is_empty() {
                x.xf("Default");
            }
            x.own_changes = super::changes::own(&mut q, &mut |s| Some(x.xf(s)));
        }
        x.read_charts(Some(&mut q));
        x.properties = q.part("meta.xml").map(|b| crate::text::properties::Data::of_meta(&b)).unwrap_or_default();
        let layouts = [&x.common, &x.auto, &x.auto_styles].into_iter().flat_map(|m| m.iter()).filter(|k| k.0.starts_with("page-layout/"));
        let (logos, files) = super::logos::read(layouts, &mut q);
        x.logos = logos;
        x.read_images.extend(files);
        x.read_images_from(Some(&mut q));
    } else {
        let begin = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(0);
        if !b[begin..].starts_with(b"<") && !b.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return Err("No es una hoja de cálculo de OpenDocument.".into());
        }
        x.own = is_own(b).0;
        let r = x.document(b, Part::Flat);
        if x.measure {
            return Err(MEASURE.into());
        }
        r.map_err(|e| e.to_string())?;
        x.read_charts(None);
        x.read_images_from(None);
        x.properties = crate::text::properties::Data::of_flat(b);
    }
    if x.not_a_sheet {
        return Err("El archivo no es una hoja de cálculo.".into());
    }
    x.database_ranges();
    Ok(x)
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Settings,
    Styles,
    Content,
    /// FODS: everything in one file.
    Flat,
}

#[derive(Default, Clone)]
struct View {
    frozen: (u32, u32),
    /// Split window in pixels: height of the top panes and width of the left ones.
    division: (u32, u32),
    origin: (u32, u32),
    cursor: (u32, u32),
    zoom: Option<u32>,
    /// That of the view of pages, and where the panes after a split are.
    pages_zoom: Option<u32>,
    panes: (u32, u32),
    /// The pane in use is one of the top ones, and one of the left ones.
    first: (bool, bool),
    kind: super::print_options::View,
    gridlines: Option<bool>,
    zeros: Option<bool>,
    headers: Option<bool>,
    formulas: bool,
}

#[derive(Default)]
struct Ods {
    /// Who says the comments with answers.
    people: super::threads::People,
    /// The colours of the theme.
    theme: Option<[u32; 12]>,
    /// What the default style says.
    default_raw: Option<super::cell_kept::Raw>,
    own: bool,
    /// Whether the rows of each table reach the last one, when it had to be known.
    reach: Option<Vec<bool>>,
    /// It has to be known and is not.
    measure: bool,
    /// Tables read so far.
    tables: usize,
    /// Empty cells written because their column has a format.
    inherited: u64,
    /// How many of `MAX_STRETCHES` have been.
    stretches: u32,
    /// Our files up to 0.5.0 had the texts with the `_x000D_` of Excel as they came: they are left so.
    escaped_already: bool,
    /// Named styles (`office:styles`), by `family/name`.
    common: HashMap<String, Node>,
    /// Automatic styles of `content.xml`.
    auto: HashMap<String, Node>,
    /// Automatic styles of `styles.xml`: page layouts.
    auto_styles: HashMap<String, Node>,
    master_pages: HashMap<String, Node>,
    /// Data styles by name.
    data: HashMap<String, Node>,
    default: Option<Node>,
    /// The data of the document.
    properties: crate::text::properties::Data,
    /// Height that the file gives to the rows that say none, in points. LibreOffice never writes it
    /// and fits them to their letters; this program does, for the sheet to keep its measures.
    row_default: Option<f64>,
    /// What the shapes have when no style says it.
    shape_default: Option<Node>,
    /// The pictures that fill the shapes, by their number.
    fillings: Vec<Filling>,
    /// Where the links of the texts of the shapes lead, by their number.
    shape_links: HashMap<String, String>,
    fonts: HashMap<String, String>,
    views: HashMap<String, View>,
    active: Option<String>,
    gridlines: Option<bool>,
    zeros: Option<bool>,
    headers: Option<bool>,
    date1904: bool,
    /// Attributes of `calcPr`: computed by hand, and circular references.
    calculation: String,
    /// The tracked changes as others say them, and as this program does.
    changes: String,
    own_changes: Option<String>,
    /// Some array takes the cells it needs.
    dynamic: bool,
    validations: HashMap<String, Node>,
    bases: Vec<Node>,
    /// Whether the formulas that name tables are read as such; the tables they name and those there
    /// are, in lower case.
    structured: bool,
    tables_named: std::collections::HashSet<String>,
    table_names: std::collections::HashSet<String>,
    /// Pivot tables (`data-pilot-table`), translated when the sheets are complete.
    pivots: Vec<Node>,
    not_a_sheet: bool,
    /// Its XML ended before the file did.
    cut: bool,
    /// `workbookProtection`, when the structure is protected.
    structure: Option<String>,
    /// What only Excel says of the workbook, its styles of table and the two fonts of its theme.
    own_book: Own,
    own_tables: excel_kept::TableStyles,
    theme_fonts: [String; 2],
    read_only: bool,

    sheets: Vec<Sheet>,
    sheet_names: crate::names::Names,
    custom_views: super::custom_views::Kept,
    books: super::books::Books,
    logos: super::logos::Layouts,
    sst: Sst,
    x: XlsxStyles,
    xf_cache: Map<u32>,
    /// A cell style that has each format.
    xf_names: HashMap<u32, String>,
    /// Of what merged ranges cover: the format of the first cell and the own one.
    covered_cache: HashMap<(u32, u32), u32>,
    dxf_cache: HashMap<String, u32>,
    /// Format of the cell being read, and the letters of each part seen: style of the part and of its cell.
    cell_xf: u32,
    rpr_cache: HashMap<(String, u32), Option<String>>,
    /// (name, local sheet, Excel formula)
    /// The last: the rest of its attributes.
    names: Vec<(String, Option<usize>, String, String)>,
    cells: u64,
    /// Those made by repeating a row.
    repeated: u64,
    /// Cells with something that the file has, and copies along their rows.
    read: u64,
    copies: u64,
    /// A validation that Excel does not take (`long_validations`).
    only_ods: bool,
    formatted_rows: u64,
    warnings: Vec<String>,
    /// Package images that must be copied: path in the ODS → name in the XLSX.
    media: Vec<(String, String)>,
    /// Where each one is in `media`.
    media_places: HashMap<String, usize>,
    read_images: Vec<(String, Vec<u8>)>,
    signatures: ooxml::signature_line::Pictures<Arc<Vec<u8>>>,
    /// The part of each picture of those, by where it is.
    signature_parts: HashMap<*const Vec<u8>, String>,
    charts: Vec<Chart>,
    formulas: super::equations::Drawn,
    /// Height of a row of one line of the default style.
    row_height: f64,
    /// Common cell styles that become named styles.
    named: cell_styles::NamedStyles,
}

/// A chart of a sheet: where it is until its object is read, and then its DrawingML part.
enum Chart {
    /// Path of the object, and its picture.
    Pending(String, Option<String>),
    /// Inline, in a flat ODS.
    Inline(Node),
    /// Its part, and whether it is one of those of Office 2016.
    Done(String, Option<ooxml::chart::Modern>),
    /// Another frame shows the same object: its place.
    Same(usize),
    /// It was not a chart, but a document.
    Object(Box<super::objects::Inside>),
    /// It was a formula.
    Formula(Box<crate::slides::equations::Formula>),
    /// It could not be read: its picture, if there is one that can be shown.
    Image(String),
    Lost,
}

#[derive(Default)]
struct Sst {
    mapping: Map<u32>,
    xml: String,
    uses: u64,
    /// Whether some text has what only this program knows.
    ours: bool,
}
impl Sst {
    fn index(&mut self, key: &str, xml: impl FnOnce(&mut String)) -> u32 {
        self.uses += 1;
        if let Some(i) = self.mapping.get(key) {
            return *i;
        }
        let i = self.mapping.len() as u32;
        self.mapping.insert(key.to_string(), i);
        xml(&mut self.xml);
        i
    }
}

/// Parts of `styles.xml`, without duplicates.
struct XlsxStyles {
    fonts: Vec<String>,
    fills: Vec<String>,
    borders: Vec<String>,
    formats: Vec<(u32, String, Option<String>)>,
    /// The number of each one, by its code and what is kept of it.
    format_ids: HashMap<(String, Option<String>), u32>,
    xfs: Vec<String>,
    dxfs: Vec<String>,
    data_bars: usize,
    /// Twin rules of the data bars of the sheet being written.
    twins: String,
    idx: HashMap<String, u32>,
}
impl Default for XlsxStyles {
    fn default() -> Self {
        XlsxStyles {
            fonts: vec![],
            fills: vec!["<fill><patternFill patternType=\"none\"/></fill>".into(), "<fill><patternFill patternType=\"gray125\"/></fill>".into()],
            borders: vec!["<border><left/><right/><top/><bottom/><diagonal/></border>".into()],
            formats: vec![],
            format_ids: HashMap::new(),
            xfs: vec![],
            dxfs: vec![],
            data_bars: 0,
            twins: String::new(),
            idx: HashMap::new(),
        }
    }
}
impl XlsxStyles {
    /// Differential format of a filter by colour.
    fn filter_dxf(&mut self, color: Option<&str>) -> u32 {
        self.dxfs.push(match color {
            Some(c) => format!("<dxf><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{c}\"/><bgColor rgb=\"FF{c}\"/></patternFill></fill></dxf>"),
            None => "<dxf><fill><patternFill patternType=\"none\"/></fill></dxf>".into(),
        });
        self.dxfs.len() as u32 - 1
    }
    fn intern(&mut self, kind: u8, s: String) -> u32 {
        let k = format!("{}{s}", kind as char);
        if let Some(i) = self.idx.get(&k) {
            return *i;
        }
        let v = match kind {
            b'f' => &mut self.fonts,
            b'r' => &mut self.fills,
            b'b' => &mut self.borders,
            _ => &mut self.xfs,
        };
        // The default ones are already there, the first; the rest are in `idx`.
        if let Some(i) = v.iter().take(8).position(|x| *x == s) {
            self.idx.insert(k, i as u32);
            return i as u32;
        }
        v.push(s);
        let i = v.len() as u32 - 1;
        self.idx.insert(k, i);
        i
    }
    fn format(&mut self, c: &str) -> u32 {
        self.format_with(c, None)
    }
    /// Excel column width, in digits of the usual letter, for a width in points.
    fn excel_width(&self, pt: f64) -> f64 {
        let said = |k: &str| self.fonts.first()?.split(k).nth(1)?.split('"').next();
        let digit = ooxml::digits::digit(said("<name val=\"").unwrap_or(""), said("<sz val=\"").and_then(|s| s.parse().ok()).unwrap_or(10.));
        (pt * 96. / 72. / digit).clamp(0., MAX_WIDTH)
    }
    /// `kept` is what the code does not say (`numbers::whole`).
    fn format_with(&mut self, c: &str, kept: Option<String>) -> u32 {
        let next = 164 + self.formats.len() as u32;
        let id = *self.format_ids.entry((c.into(), kept)).or_insert_with_key(|k| {
            self.formats.push((next, k.0.clone(), k.1.clone()));
            next
        });
        id
    }
}

#[derive(Default)]
struct Col {
    begin: u32,
    end: u32,
    width: Option<f64>,
    /// The width is not by hand.
    fits: bool,
    hidden: bool,
    xf: u32,
    level: u32,
    folded: bool,
}

/// How a note looks: its text, if its letters are of several kinds, its colour and what goes in its VML.
struct NoteLook {
    letters: Option<String>,
    paint: Option<String>,
    said: String,
}
#[derive(Default)]
struct Sheet {
    name: String,
    hidden: bool,
    /// Not even in the list of hidden sheets.
    buried: bool,
    color: Option<String>,
    rtl: bool,
    master_page: Option<String>,
    /// Its page style is the one of the sheet before, or another.
    pages_go_on: bool,
    new_pages: bool,
    areas: Vec<String>,
    /// Without areas to print, it is not printed.
    unprinted: bool,
    protected: bool,
    /// The totals of the groups go above, or to the left.
    totals_before: (bool, bool),
    /// XLSX attributes for the password hashes, and `loext:table-protection`.
    keys: String,
    permissions: Option<Node>,
    cols: Vec<Col>,
    /// The outline of the rows and of the columns.
    outline: (super::outline::Reading, super::outline::Reading),
    /// The rows, without the copies of those that repeat.
    data: String,
    repeats: Vec<repeats::Repeat>,
    used: Option<(u32, u32)>,
    merged: Vec<(u32, u32, u32, u32)>,
    links: Vec<(u32, u32, (String, Option<String>))>,
    /// (row, column, author, text, visible, its box)
    comments: Vec<(u32, u32, String, String, bool, Option<super::notes::Rect>)>,
    note_looks: HashMap<(u32, u32), NoteLook>,
    /// When each note was written, which XLSX has nowhere for.
    note_dates: HashMap<(u32, u32), String>,
    /// What only Excel says of it: before the cells and after them.
    own: (Own, Own),
    /// The ones with answers of those, with the name of who wrote the note.
    threads: std::collections::BTreeMap<(u32, u32), (super::threads::Thread, String)>,
    sources: Vec<((u32, u32), super::sources::Source)>,
    validations: Vec<(String, Vec<(u32, u32, u32, u32)>)>,
    conditional: Option<Node>,
    floating: Vec<Floating>,
    /// How many went into groups: they count for the most there can be.
    grouped: usize,
    /// The controls of its forms, and those that have been seen over the cells.
    forms: super::controls::Forms,
    controls: Vec<(Floating, ooxml::form_controls::Control)>,
    /// The `extLst` with its sparklines and the conditions of its filter that Excel does not have.
    sparklines: String,
    multiple: super::data_tables::Found,
    /// This table is a scenario of the sheet before it.
    scenario: Option<super::scenarios::Scenario>,
    /// The scenarios of this sheet, already in XLSX.
    scenarios: String,
    header: (Option<(u32, u32)>, Option<(u32, u32)>),
    /// That of the rows after the last one, and whether it is fixed.
    default_height: Option<(f64, bool)>,
    /// The rows after the last one are hidden.
    default_hidden: bool,
    filter: Option<(u32, u32, u32, u32, String)>,
    /// Rows that a filter hides, in runs.
    filtered: Vec<(u32, u32)>,
    /// The list that they are of, if no filter that is kept says so.
    advanced: Option<(u32, u32, u32, u32)>,
    /// Named database ranges, which are Excel tables: their `table` part without its id.
    tables: Vec<String>,
    /// First row of each run of equal rows, its top and the height of each one (in points), to
    /// anchor what floats.
    heights: Vec<(u32, f64, f64)>,
    /// Rows and columns that start a page by hand (`fo:break-before="page"`).
    breaks: (Vec<u32>, Vec<u32>),
}

/// See `Floating::start`.
fn hidden_start(m: &Node) -> Option<(u32, u32, f64, f64)> {
    hidden_corner(m, "ro:start")
}
fn hidden_corner(m: &Node, k: &str) -> Option<(u32, u32, f64, f64)> {
    let mut v = m.attr(k)?.split(' ');
    let (f, c) = (v.next()?.parse().ok()?, v.next()?.parse().ok()?);
    let mut far = || v.next()?.parse::<f64>().ok().filter(|v| (0. ..10_000.).contains(v));
    Some((f, c, far()?, far()?)).filter(|_| f < MAX_ROWS && c < MAX_COLS)
}

/// LibreOffice writes it with the prefix of its own, and `draw:` is what others may say.
fn is_hidden(m: &Node) -> bool {
    m.attr("display").is_some_and(|d| matches!(d, "none" | "printer"))
}

/// A picture that fills a shape.
struct Filling {
    /// Its picture, in the XLSX.
    target: String,
    /// What its style says of it.
    said: Vec<(&'static str, String)>,
    area: crate::slides::model::Rect,
}
/// What a style may say of a picture that fills a shape.
const FILLING: [&str; 10] = ["fill-color", "opacity", "repeat", "fill-image-width", "fill-image-height", "fill-image-ref-point", "fill-image-ref-point-x", "fill-image-ref-point-y", "tile-repeat-offset", "flip"];
/// How the fill that takes one of those begins in a drawing, before its number.
const FILLED: &str = "<a:blipFill dpi=\"";
/// A picture or a chart over the cells.
struct Floating {
    /// Cell it is anchored to; its position is then relative to that cell, not to the sheet.
    cell: Option<(u32, u32)>,
    /// Position and size, in points.
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// The row and the column where it begins, and how far inside, if one of them is hidden.
    start: Option<(u32, u32, f64, f64)>,
    /// Cell where it ends, if it resizes with the cells, and the position inside it. Of something turned, only if
    /// nothing is seen of the cells under it.
    end: Option<(u32, u32, f64, f64)>,
    /// How much it is turned, in degrees, and whether the file said where it ends. A line that did
    /// has it too, with no turn.
    turn: Option<(f64, bool)>,
    /// A picture turned over, before turning it.
    flip: (bool, bool),
    name: String,
    description: String,
    hidden: bool,
    /// Of a picture: its brightness and colours, and its `fo:clip`.
    seen: ooxml::picture::Look,
    /// Its shadow and other effects, as the XLSX says them.
    effects: String,
    clip: Option<String>,
    content: Placed,
    /// What is on top of what.
    z: u32,
    /// What a connector needs to know of it.
    joint: Option<Box<super::connectors::Joint>>,
    /// Where it leads: how its relationship is called, and what is read over it.
    link: Option<Box<(String, String)>>,
}
enum Placed {
    /// Path in the XLSX.
    Image(String),
    /// Position in `Ods::charts`.
    Chart(usize),
    /// Its XML, with `{who}` where its name goes.
    Shape(String),
    /// One with equations.
    Equation(Box<super::equations::Both>),
    /// What it has, from the back to the front, each with its own place.
    Group(Vec<Floating>),
}

/// Points in the unit of the drawings of OOXML.
fn emu(v: f64) -> i64 {
    (v.clamp(-1e7, 1e7) * 12_700.).round() as i64
}
/// Attributes of a cell, with strings that are reused.
#[derive(Default)]
struct CellAttrs {
    style: String,
    kind: String,
    value: String,
    date: String,
    time: String,
    logical: String,
    string: Option<String>,
    formula: String,
    calc: String,
    validation: String,
    rep: u32,
    cspan: u32,
    rspan: u32,
    merged_cols: u32,
    merged_rows: u32,
    /// Marks of this program: a dynamic array, and a formula others do not understand.
    spill: bool,
    source: String,
    /// One that names tables, as Excel says it.
    structured: String,
}
impl CellAttrs {
    fn read(&mut self, l: &Reader) {
        self.style.clear();
        self.kind.clear();
        self.value.clear();
        self.date.clear();
        self.time.clear();
        self.logical.clear();
        self.source.clear();
        self.structured.clear();
        self.spill = false;
        self.string = None;
        self.formula.clear();
        self.calc.clear();
        self.validation.clear();
        (self.rep, self.cspan, self.rspan, self.merged_cols, self.merged_rows) = (1, 1, 1, 0, 0);
        let num = |v: &[u8]| std::str::from_utf8(v).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(1).max(1);
        for (k, v) in l.attributes() {
            match local(k) {
                b"style-name" => unescape_into(&mut self.style, v),
                b"value-type" if k.starts_with(b"office") => unescape_into(&mut self.kind, v),
                b"value-type" => unescape_into(&mut self.calc, v),
                b"value" => unescape_into(&mut self.value, v),
                b"date-value" => unescape_into(&mut self.date, v),
                b"time-value" => unescape_into(&mut self.time, v),
                b"boolean-value" => unescape_into(&mut self.logical, v),
                b"string-value" => self.string = Some(unescape(v).into_owned()),
                b"formula" => unescape_into(&mut self.formula, v),
                b"content-validation-name" => unescape_into(&mut self.validation, v),
                b"number-columns-repeated" => self.rep = num(v),
                b"number-columns-spanned" => self.cspan = num(v),
                b"number-rows-spanned" => self.rspan = num(v),
                b"number-matrix-columns-spanned" => self.merged_cols = num(v),
                b"number-matrix-rows-spanned" => self.merged_rows = num(v),
                b"spill" if k.starts_with(b"ro:") => self.spill = v == b"true",
                b"structured" if k.starts_with(b"ro:") => unescape_into(&mut self.structured, v),
                b"source" if k.starts_with(b"ro:") => unescape_into(&mut self.source, v),
                _ => {}
            }
        }
    }
}

/// What is inside a cell.
#[derive(Default)]
struct Content {
    text: String,
    paragraphs: u32,
    /// (start, end, text style)
    runs: Vec<(usize, usize, String)>,
    /// Where it goes and what it says under the pointer.
    link: Option<(String, Option<String>)>,
    comment: Option<Node>,
    source: Option<super::sources::Source>,
    frames: Vec<Node>,
}
impl Content {
    fn clear(&mut self) {
        self.text.clear();
        self.paragraphs = 0;
        self.runs.clear();
        self.link = None;
        self.comment = None;
        self.source = None;
        self.frames.clear();
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Kind {
    #[default]
    Blank,
    Num,
    Text,
    Str,
    Bool,
    Error,
}

/// A cell ready to be written.
#[derive(Default)]
struct CellX {
    col: u32,
    s: u32,
    kind: Kind,
    v: String,
    f: String,
    matrix: Option<(u32, u32)>,
    dynamic: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct RowFormat {
    height: Option<f64>,
    fixed: bool,
    hidden: bool,
    xf: Option<u32>,
    /// Of the outline: its level, and that the group before it is folded.
    level: u32,
    folded: bool,
}

/// State while a sheet is being read.
#[derive(Default)]
struct ReadState {
    row: u32,
    cells: Vec<CellX>,
    n: usize,
    /// Empty formatted cells waiting to know whether something comes after them.
    gaps: Vec<(u32, u32, u32)>,
    /// Those with the one of their column, whether they say so or not: it only tells something in a row that has another.
    bare: Vec<(u32, u32, u32)>,
    /// Merged ranges that reach the current row, with the style of their first cell.
    spans: Vec<((u32, u32, u32, u32), u32)>,
    /// Empty formatted rows waiting.
    pending_items: Vec<(u32, u32, RowFormat)>,
    /// Long blocks of them that were not written.
    dropped: Vec<RowFormat>,
    /// The empty rows that are seen and have no format: where they would go, the first and how many.
    plain: Vec<(usize, u32, u32)>,
    val: Validated,
    /// The format of the columns goes down to the last row: empty cells do not need it.
    whole: bool,
    /// The columns have a format, and it has been seen whether it reaches the last row.
    measured: bool,
    y: f64,
    attr: CellAttrs,
    content: Content,
}
impl ReadState {
    fn gap(&mut self, col: u32, n: u32, xf: u32) {
        match self.gaps.last_mut() {
            Some(g) if g.2 == xf && g.0 + g.1 == col => g.1 += n,
            _ => self.gaps.push((col, n, xf)),
        }
    }
}

pub(super) fn skip(l: &mut Reader) -> Result<(), Error> {
    let mut p = 1;
    while p > 0 {
        match l.next()? {
            Ev::Open => p += 1,
            Ev::Close => p -= 1,
            Ev::End => return Err(corrupt("XML incompleto")),
            Ev::Text => {}
        }
    }
    Ok(())
}

/// Like `Reader::node`, but each piece of text is a child called `#`, so its order relative to
/// the elements is not lost (`Hola <text:s/>mundo`).
fn mixed_node(l: &mut Reader) -> Result<Node, Error> {
    let mut count = 0usize;
    mixed_node_inner(l, &mut count, 0)
}
/// Empty element with the attributes of the one open in the reader (`Node` does not allow setting them by hand).
fn empty_node(l: &Reader) -> Result<Node, Error> {
    let mut x = Vec::with_capacity(64);
    x.push(b'<');
    x.extend_from_slice(l.name());
    for (k, v) in l.attributes() {
        x.push(b' ');
        x.extend_from_slice(k);
        x.extend_from_slice(b"=\"");
        for &b in v {
            if b == b'"' {
                x.extend_from_slice(b"&quot;");
            } else {
                x.push(b);
            }
        }
        x.push(b'"');
    }
    x.extend_from_slice(b"/>");
    Node::read(&x)
}
fn mixed_node_inner(l: &mut Reader, count: &mut usize, depth: usize) -> Result<Node, Error> {
    let mut n = empty_node(l)?;
    loop {
        match l.next()? {
            Ev::Open => {
                *count += 1;
                if *count > 200_000 || depth > 64 {
                    return Err(Error::Large);
                }
                n.children.push(mixed_node_inner(l, count, depth + 1)?);
            }
            Ev::Text => {
                let t = l.text();
                n.text.push_str(&t);
                let mut h = Node::default();
                h.name = "#".into();
                h.text = t.into_owned();
                n.children.push(h);
            }
            Ev::Close => return Ok(n),
            Ev::End => return Err(corrupt("XML incompleto")),
        }
    }
}

/// Text of a paragraph from a tree (`text:p`), with spaces, tabs and line breaks.
fn node_text(n: &Node, o: &mut String) {
    let mixed = n.children.iter().any(|h| h.is("#"));
    for h in &n.children {
        match &*h.name {
            "#" => o.push_str(&h.text),
            "s" => o.extend(std::iter::repeat_n(' ', h.num::<usize>("c").unwrap_or(1).min(1000))),
            "tab" => o.push('\t'),
            "line-break" => o.push('\n'),
            "annotation" | "note" => {}
            _ => node_text(h, o),
        }
    }
    // Normal tree: the node's own text goes together, without the exact order relative to the children.
    if !mixed && (n.children.is_empty() || !n.text.trim().is_empty() && !matches!(&*n.name, "s" | "tab")) {
        o.push_str(&n.text);
    }
}
fn paragraphs(n: &Node) -> String {
    let mut o = String::new();
    for (i, p) in n.children.iter().filter(|h| h.is("p") || h.is("h")).enumerate() {
        if i > 0 {
            o.push('\n');
        }
        node_text(p, &mut o);
    }
    o
}

/// Excel error code for the text of a LibreOffice error in several languages.
pub(super) fn error_code(t: &str) -> Option<&'static str> {
    let t: String = t.trim().chars().filter(|c| !matches!(c, '¡' | '¿')).collect::<String>().to_uppercase();
    Some(match t.as_str() {
        "#NULL!" | "#NULO!" | "#NUL!" => "#NULL!",
        "#DIV/0!" => "#DIV/0!",
        "#VALUE!" | "#VALOR!" | "#VALEUR!" | "#WERT!" | "#VALORE!" => "#VALUE!",
        "#REF!" | "#BEZUG!" | "#RIF!" => "#REF!",
        "#NAME?" | "#NOMBRE?" | "#NOM?" | "#NOME?" => "#NAME?",
        "#NUM!" | "#NOMBRE!" | "#ZAHL!" => "#NUM!",
        "#N/A" | "#N/D" | "#NV" => "#N/A",
        // LibreOffice has no name for these two: they are RustyCalc's.
        "#SPILL!" => "#SPILL!",
        "#CALC!" => "#CALC!",
        // LibreOffice's own errors, as it passes them to Excel.
        "ERR:502" | "ERR:503" => "#NUM!",
        _ if t.starts_with("ERR:") => "#N/A",
        _ => return None,
    })
}

/// Excel serial number of an ISO date (`2024-03-15` or `2024-03-15T10:30:00`).
pub(super) fn date_serial(s: &str, f1904: bool) -> Option<f64> {
    let s = s.trim();
    let (d, t) = s.split_once('T').unwrap_or((s, ""));
    let neg = d.starts_with('-');
    let d = d.trim_start_matches('-');
    let mut it = d.splitn(3, '-');
    // Far beyond what a spreadsheet dates (and what fits in the day arithmetic).
    let y: i64 = it.next()?.parse().ok().filter(|y: &i64| *y < 1_000_000)?;
    let m: u32 = it.next()?.parse().ok().filter(|m| (1..=12).contains(m))?;
    let dd: u32 = it.next()?.get(..2)?.parse().ok().filter(|d| (1..=31).contains(d))?;
    let y = if neg { -y } else { y };
    let base = if f1904 { days(1904, 1, 1) } else { days(1899, 12, 30) };
    let mut v = (days(y, m, dd) - base) as f64;
    if !t.is_empty() {
        let t = t.trim_end_matches('Z');
        let t = t.split(['+']).next().unwrap_or(t);
        let mut p = t.splitn(3, ':');
        let h: f64 = p.next()?.parse().ok()?;
        let mi: f64 = p.next().unwrap_or("0").parse().ok()?;
        let se: f64 = p.next().unwrap_or("0").parse().ok()?;
        v += (h * 3600. + mi * 60. + se) / 86400.;
    }
    Some(as_typed(v))
}
/// The number somebody typed, and not the nearest one that comes out of its seconds.
fn as_typed(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if (r - v).abs() < 1.5e-10 && v.fract() != 0. && (r * 1e6).round() / 1e6 == r { r } else { v }
}

/// ISO 8601 duration (`PT10H30M00S`, `-P1DT2H`) in days.
pub(super) fn time_serial(s: &str) -> Option<f64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let s = s.strip_prefix('P')?;
    let (mut v, mut n, mut time) = (0f64, String::new(), false);
    for c in s.chars() {
        match c {
            'T' => time = true,
            '0'..='9' | '.' | ',' => n.push(if c == ',' { '.' } else { c }),
            _ => {
                let x: f64 = n.parse().ok()?;
                n.clear();
                v += x * match (c, time) {
                    ('Y', false) => 365.,
                    ('M', false) => 30.,
                    ('W', _) => 7.,
                    ('D', _) => 1.,
                    ('H', true) => 1. / 24.,
                    ('M', true) => 1. / 1440.,
                    ('S', true) => 1. / 86400.,
                    _ => return None,
                };
            }
        }
    }
    v.is_finite().then(|| as_typed(if neg { -v } else { v }))
}

fn num_text(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

const KEYS: &[(&str, &[&str])] = &[
    (
        "table-cell-properties",
        &[
            "background-color", "border", "border-left", "border-right", "border-top", "border-bottom", "diagonal-tl-br", "diagonal-bl-tr",
            "wrap-option", "vertical-align", "rotation-angle", "rotation-align", "direction", "shrink-to-fit", "cell-protect", "text-align-source", "repeat-content", "vertical-justify", "ro:slanted", "ro:fill", "ro:quoted",
            "padding", "padding-left", "padding-right",
        ],
    ),
    ("paragraph-properties", &["text-align", "margin-left", "text-justify", "writing-mode", "ro:across", "ro:justify-last-line"]),
    (
        "text-properties",
        &["font-name", "font-family", "font-size", "font-weight", "font-style", "color", "text-underline-style", "text-underline-type", "ro:underline", "text-line-through-style", "text-position", "text-outline", "text-shadow", "ro:font", "ro:color"],
    ),
];

const LINKED: &str = "Los enlaces de hojas enteras con otro archivo y los enlaces DDE no se guardan: quedan sus últimos valores.";
const SUMS: &str = "La consolidación y los rangos de etiquetas no se guardan: quedan sus resultados.";

#[derive(Default, Debug)]
struct Props {
    p: HashMap<&'static str, String>,
    /// What Excel cannot say, as it is written.
    raw: super::cell_kept::Raw,
    data: Option<String>,
}
impl Props {
    /// With the borders of another, but the diagonals.
    fn borders_of(&mut self, mut o: Props) {
        let border = |k: &str| k.starts_with("border") || k == "ro:slanted";
        self.p.retain(|k, _| !border(k));
        o.p.retain(|k, _| border(k));
        self.p.extend(o.p);
        self.raw.borders_of(o.raw);
    }
    fn apply(&mut self, n: &Node) {
        for (e, ks) in KEYS {
            if let Some(x) = n.child(e) {
                // That of every side takes the place of those that were for one.
                if x.attr("padding").is_some() {
                    self.p.retain(|k, _| !k.starts_with("padding"));
                }
                // A letter by its name takes the place of the declared one that the parent had.
                if x.attr("font-family").is_some() && x.attr("font-name").is_none() {
                    self.p.remove("font-name");
                }
                for k in *ks {
                    if let Some(v) = x.attr(k) {
                        // A part of the size of the parent.
                        let part = v.strip_suffix('%').filter(|_| *k == "font-size").and_then(|v| v.trim().parse::<f64>().ok());
                        let v = match part {
                            Some(q) => format!("{}pt", short(self.get(k).and_then(points).unwrap_or(10.) * q / 100.)),
                            None => v.to_string(),
                        };
                        self.p.insert(k, v);
                    }
                }
                self.theme_of(x);
            }
        }
        self.raw.apply(n);
        if let Some(d) = n.attr("data-style-name") {
            self.data = Some(d.into());
        }
    }
    /// The colours that say beside them that they are of the theme.
    fn theme_of(&mut self, x: &Node) {
        let mut sides = [None; 4];
        for (what, m) in themes(x) {
            let k = match &*what {
                "char" => "color",
                "background" => "background-color",
                k => {
                    if let Some(i) = ["border-left", "border-right", "border-top", "border-bottom"].iter().position(|b| *b == k) {
                        sides[i] = Some(m);
                    }
                    k
                }
            };
            if let (Some(_), Some(v)) = (x.attr(k), self.p.get_mut(k)) {
                v.push_str(&format!("@{}", m >> 24));
            }
        }
        // The same all around.
        if let (Some(m), Some(v)) = (sides[0].filter(|_| x.attr("border").is_some() && sides.iter().all(|s| *s == sides[0])), self.p.get_mut("border")) {
            v.push_str(&format!("@{}", m >> 24));
        }
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.p.get(k).map(|s| s.as_str())
    }
}

/// `0.06pt solid #000000` to an Excel border style and colour.
/// The colours that some properties say to be of the theme: whose they are, and which.
fn themes(x: &Node) -> impl Iterator<Item = (String, u32)> + '_ {
    x.children.iter().filter(|c| c.name.ends_with("-complex-color")).filter_map(|c| {
        let changes = c.all_items("transformation").filter_map(|t| Some((t.attr("type")?, t.attr("value")?)));
        let name = format!("loext:{}", c.name);
        crate::theme_color::of(&name, &|k| c.attr(k.strip_prefix("loext:").unwrap_or(k)), changes).map(|(w, m)| (w.to_string(), m))
    })
}
fn border(s: &str) -> Option<(&'static str, Option<String>)> {
    let mut width = 0.75;
    let mut style = "solid";
    let mut color = None;
    for p in s.split_whitespace() {
        if let Some(c) = color_said(p) {
            color = Some(c);
        } else if let Some(w) = points(p) {
            width = w;
        } else {
            style = match p {
                "none" | "hidden" => return None,
                "dashed" | "dotted" | "double" | "solid" | "dash-dot" | "dash-dot-dot" | "fine-dashed" => p,
                // Those LibreOffice adds: two lines of several widths.
                "double-thin" => "double",
                p if p.starts_with("thinthick-") || p.starts_with("thickthin-") => "double",
                _ => style,
            };
        }
    }
    let thick = if width < 1.25 { 0 } else if width < 2.25 { 1 } else { 2 };
    let e = match (style, thick) {
        ("double", _) => "double",
        ("dotted", 0) => "dotted",
        ("dashed" | "fine-dashed", 0) => "dashed",
        ("dashed" | "fine-dashed" | "dotted", _) => "mediumDashed",
        ("dash-dot", 0) => "dashDot",
        ("dash-dot", _) => "mediumDashDot",
        ("dash-dot-dot", 0) => "dashDotDot",
        ("dash-dot-dot", _) => "mediumDashDotDot",
        // LibreOffice's finest line, 0.06pt, is its usual one; this is what is written for Excel's.
        ("solid", 0) if (0.2..0.3).contains(&width) => "hair",
        (_, 0) => "thin",
        (_, 1) => "medium",
        _ => "thick",
    };
    Some((e, color))
}

impl Ods {
    fn warning(&mut self, s: &str) {
        if self.warnings.len() < MAX_WARNINGS && !self.warnings.iter().any(|a| a == s) {
            self.warnings.push(s.into());
        }
    }

    fn document<R: Read>(&mut self, r: R, part: Part) -> Result<(), Error> {
        let mut l = Reader::new(r)?;
        loop {
            match l.next()? {
                Ev::Open => break,
                Ev::End => return Err(corrupt("XML vacío")),
                _ => {}
            }
        }
        loop {
            match l.next()? {
                Ev::Open => {
                    let n = l.name().to_vec();
                    match &n[..] {
                        b"font-face-decls" => {
                            let t = l.node()?;
                            for f in t.all_items("font-face") {
                                if let (Some(n), Some(family)) = (f.attr("name"), f.attr("font-family")) {
                                    self.fonts.insert(n.into(), family.trim_matches(['\'', '"']).into());
                                }
                            }
                        }
                        b"styles" => {
                            let t = l.node()?;
                            let theme = t.path(&["theme", "theme-colors"]).map(|c| crate::theme_color::colors(c.children.iter().filter_map(|x| Some((x.attr("name")?, x.attr("color")?)))));
                            self.theme = theme.or(self.theme);
                            self.index_styles(t, 0);
                        }
                        b"automatic-styles" => {
                            let t = l.node()?;
                            self.index_styles(t, if part == Part::Styles { 2 } else { 1 });
                        }
                        b"master-styles" => {
                            let t = mixed_node(&mut l)?;
                            for m in t.children {
                                if let Some(n) = m.attr("name").map(String::from) {
                                    self.master_pages.insert(n, m);
                                }
                            }
                        }
                        b"settings" => {
                            let t = l.node()?;
                            self.settings(&t);
                        }
                        b"body" if part != Part::Settings => self.body(&mut l)?,
                        _ => skip(&mut l)?,
                    }
                }
                Ev::Close | Ev::End => break,
                Ev::Text => {}
            }
        }
        // What is closed more times than it was opened ends too soon.
        if matches!(part, Part::Content | Part::Flat) {
            self.cut |= loop {
                match l.next() {
                    Ok(Ev::Text) => {}
                    Ok(Ev::Open) => break true,
                    Err(Error::Corrupt(e)) => break e == ooxml::xml::UNBALANCED,
                    _ => break false,
                }
            };
        }
        Ok(())
    }

    /// Stores the styles of an `office:styles` or `office:automatic-styles`. `place`: 0 common,
    /// 1 automatic styles of the content, 2 automatic styles of `styles.xml`.
    fn index_styles(&mut self, t: Node, place: u8) {
        for h in t.children {
            let name = h.attr("name").unwrap_or("").to_string();
            let n = &*h.name;
            if n.ends_with("-style") && n != "default-style" {
                // LibreOffice writes a format only once: `0.00`, which its headers have for the date, is
                // there and not in the content, that uses it.
                if place != 2 {
                    self.data.insert(name, h);
                } else {
                    self.data.entry(name).or_insert(h);
                }
                continue;
            }
            if n == "default-style" {
                if h.attr("family") == Some("table-cell") {
                    self.default = Some(h);
                } else if h.attr("family") == Some("graphic") {
                    self.shape_default = Some(h);
                } else if h.attr("family") == Some("table-row") {
                    self.row_default = h.child("table-row-properties").and_then(|p| p.attr("row-height")).and_then(points).filter(|a| *a > 0. && *a < 410.);
                }
                continue;
            }
            let family = if n == "page-layout" { "page-layout" } else { h.attr("family").unwrap_or("") };
            let k = format!("{family}/{name}");
            match place {
                0 => self.common.insert(k, h),
                1 => self.auto.insert(k, h),
                _ => self.auto_styles.insert(k, h),
            };
        }
    }

    fn style(&self, family: &str, n: &str) -> Option<&Node> {
        let k = format!("{family}/{n}");
        self.auto.get(&k).or_else(|| self.common.get(&k))
    }

    fn settings(&mut self, t: &Node) {
        self.custom_views = super::custom_views::Kept::read(t);
        let whole = t.all_items("config-item-set").find(|s| s.attr("name") == Some("ooo:configuration-settings"));
        let of_whole = |k: &str, v: &str| whole.and_then(|s| s.all_items("config-item").find(|i| i.attr("name") == Some(k))).is_some_and(|i| i.text.trim() == v);
        self.read_only = of_whole("LoadReadonly", "true");
        if of_whole("AutoCalculate", "false") {
            self.calculation.push_str(" calcMode=\"manual\"");
        }
        let Some(v) = t.all_items("config-item-set").find(|s| s.attr("name") == Some("ooo:view-settings")) else { return };
        let Some(view) = v.children.iter().find(|h| h.attr("name") == Some("Views")).and_then(|v| v.children.first()) else { return };
        let item = |n: &Node, k: &str| n.all_items("config-item").find(|i| i.attr("name") == Some(k)).map(|i| i.text.trim().to_string());
        self.active = item(view, "ActiveTable");
        self.gridlines = item(view, "ShowGrid").map(|s| s == "true");
        self.zeros = item(view, "ShowZeroValues").map(|s| s == "true");
        self.headers = item(view, "HasColumnRowHeaders").map(|s| s == "true");
        use super::print_options::View as K;
        let kind = if item(view, "ShowPageBreakPreview").is_some_and(|s| s == "true") { K::Breaks } else { K::Normal };
        let Some(tables) = view.children.iter().find(|h| h.attr("name") == Some("Tables")) else { return };
        for e in &tables.children {
            let Some(name) = e.attr("name") else { continue };
            let n = |k: &str| item(e, k).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0).clamp(0, MAX_ROWS as i64 - 1) as u32;
            let mut x = View { cursor: (n("CursorPositionY"), n("CursorPositionX").min(MAX_COLS - 1)), ..Default::default() };
            let (hm, vm) = (n("HorizontalSplitMode"), n("VerticalSplitMode"));
            let cols = if hm == 2 { n("HorizontalSplitPosition").min(1000) } else { 0 };
            let rows = if vm == 2 { n("VerticalSplitPosition").min(1000) } else { 0 };
            x.frozen = (rows, cols);
            // Mode 1 is a split window at a position in pixels.
            x.division = (if vm == 1 { n("VerticalSplitPosition").min(20_000) } else { 0 }, if hm == 1 { n("HorizontalSplitPosition").min(20_000) } else { 0 });
            let (left, right) = (n("PositionLeft"), n("PositionRight"));
            let (up, bottom) = (n("PositionTop"), n("PositionBottom"));
            x.origin = (if rows > 0 { bottom.max(rows) } else { up }, if cols > 0 { right.max(cols) } else { left }.min(MAX_COLS - 1));
            // 0 and 1 are the top panes; 0 and 2, the left ones. What is not split is at the bottom left.
            let active = n("ActiveSplitRange");
            x.first = (x.division.0 > 0 && active < 2, x.division.1 > 0 && active % 2 == 0);
            x.zoom = item(e, "ZoomValue").and_then(|s| s.parse().ok()).filter(|z| (10..=400).contains(z));
            x.pages_zoom = item(e, "PageViewZoomValue").and_then(|s| s.parse().ok()).filter(|z| (10..=400).contains(z));
            x.panes = (if x.division.0 > 0 { bottom } else { up }, if x.division.1 > 0 { right } else { left }.min(MAX_COLS - 1));
            x.kind = [K::Breaks, K::Pages].into_iter().find(|k| k.item().and_then(|k| item(e, k)).is_some_and(|s| s == "true")).unwrap_or(kind);
            x.formulas = item(e, "ShowFormulas").is_some_and(|s| s == "true");
            x.gridlines = item(e, "ShowGrid").map(|s| s == "true");
            x.zeros = item(e, "ShowZeroValues").map(|s| s == "true");
            x.headers = item(e, "HasColumnRowHeaders").map(|s| s == "true");
            self.views.insert(name.into(), x);
        }
    }

    fn body(&mut self, l: &mut Reader) -> Result<(), Error> {
        loop {
            match l.next()? {
                Ev::Open if l.name() == b"spreadsheet" => self.workbook(l)?,
                Ev::Open => {
                    // After a sheet, it is one that was closed too soon.
                    match self.sheets.is_empty() {
                        true => self.not_a_sheet = true,
                        false => self.cut = true,
                    }
                    skip(l)?;
                }
                Ev::Close => return Ok(()),
                Ev::End => return Err(corrupt("XML incompleto")),
                Ev::Text => {}
            }
        }
    }

    fn workbook(&mut self, l: &mut Reader) -> Result<(), Error> {
        if l.attr("table:structure-protected").as_deref() == Some("true") {
            let k = |n: &str| l.attr(n).map(|x| x.into_owned());
            let c = super::protection::xlsx_keys(&k, true);
            self.structure = Some(format!("<workbookProtection{c} lockStructure=\"1\"/>"));
        }
        self.own_book = l.attr("ro:excel").and_then(|s| excel_kept::read(&excel_kept::WORKBOOK, Some(&s)));
        if let Some(s) = l.attr("ro:table-styles") {
            self.own_tables = excel_kept::TableStyles::read(&s, &mut self.x.dxfs);
        }
        if let Some((a, b)) = l.attr("ro:theme-fonts").as_deref().and_then(|s| s.split_once(';')).filter(|f| !f.0.is_empty() && !f.1.is_empty() && f.0.len().max(f.1.len()) < 200) {
            self.theme_fonts = [a.into(), b.into()];
        }
        // Excel's style 0 is Calc's "Default".
        if self.x.xfs.is_empty() {
            self.xf("Default");
        }
        loop {
            match l.next()? {
                Ev::Open => match l.name() {
                    b"table" => self.table(l)?,
                    b"tracked-changes" => {
                        let x = super::changes::standard(l, &mut |f| super::changes::english(f, &mut |r| self.books.reference(r)))?;
                        if x.is_none() {
                            self.warning(super::changes::LOST);
                        }
                        self.changes = x.unwrap_or_default();
                    }
                    b"named-expressions" => {
                        let t = l.node()?;
                        self.names(&t, None);
                    }
                    b"persons" => {
                        let t = l.node()?;
                        self.people.read(&t);
                    }
                    b"database-ranges" => {
                        let t = l.node()?;
                        self.bases.extend(t.children);
                    }
                    b"consolidation" | b"label-ranges" => {
                        self.warning(SUMS);
                        skip(l)?
                    }
                    b"dde-links" => {
                        self.warning(LINKED);
                        skip(l)?
                    }
                    b"content-validations" => {
                        let t = l.node()?;
                        for v in t.children {
                            if let Some(n) = v.attr("name").map(String::from) {
                                self.validations.insert(n, v);
                            }
                        }
                    }
                    b"calculation-settings" => {
                        let t = l.node()?;
                        self.calculation.push_str(&super::page_kept::settings_xlsx(&t));
                        if let Some(d) = t.child("null-date").and_then(|n| n.attr("date-value")) {
                            self.date1904 = d.starts_with("1904");
                        }
                        if let Some(n) = t.child("iteration") {
                            if n.attr("status") == Some("enable") {
                                self.calculation.push_str(" iterate=\"1\"");
                            }
                            if let Some(k) = n.num::<u32>("steps").filter(|k| (1..=32_767).contains(k)) {
                                self.calculation.push_str(&format!(" iterateCount=\"{k}\""));
                            }
                            if let Some(d) = n.num::<f64>("maximum-difference").filter(|d| d.is_finite() && *d >= 0.) {
                                self.calculation.push_str(&format!(" iterateDelta=\"{d}\""));
                            }
                        }
                    }
                    b"data-pilot-tables" => {
                        let t = l.node()?;
                        self.pivots.extend(t.children);
                    }
                    _ => skip(l)?,
                },
                Ev::Close => return Ok(()),
                Ev::End => return Err(corrupt("XML incompleto")),
                Ev::Text => {}
            }
        }
    }

    // ---------- Styles ----------

    fn props(&self, name: &str, with_default: bool) -> Props {
        let mut string = vec![];
        let mut n = self.style("table-cell", name);
        while let Some(x) = n {
            if string.len() > 20 || !with_default && x.attr("name") == Some("Default") {
                break;
            }
            string.push(x);
            n = x.attr("parent-style-name").and_then(|p| self.style("table-cell", p));
        }
        let mut p = Props::default();
        if with_default {
            if let Some(d) = &self.default {
                p.apply(d);
                // LibreOffice does not wrap text because of what the default style says (it sets it when
                // importing from Excel and then does not apply it): we do the same.
                p.p.remove("wrap-option");
            }
        }
        for x in string.iter().rev() {
            p.apply(x);
        }
        p
    }

    fn font_xml(&self, p: &Props, dxf: bool) -> String {
        let mut o = String::from("<font>");
        if p.get("font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600)) {
            o.push_str("<b/>");
        } else if dxf && p.get("font-weight").is_some() {
            o.push_str("<b val=\"0\"/>");
        }
        if p.get("font-style").is_some_and(|s| s == "italic" || s == "oblique") {
            o.push_str("<i/>");
        } else if dxf && p.get("font-style").is_some() {
            o.push_str("<i val=\"0\"/>");
        }
        if p.get("text-line-through-style").is_some_and(|s| s != "none") {
            o.push_str("<strike/>");
        } else if dxf && p.get("text-line-through-style").is_some() {
            o.push_str("<strike val=\"0\"/>");
        }
        if p.get("text-outline") == Some("true") {
            o.push_str("<outline/>");
        }
        if p.get("text-shadow").is_some_and(|s| s != "none") {
            o.push_str("<shadow/>");
        }
        if p.get("text-underline-style").is_some_and(|s| s != "none") {
            o.push_str(match (p.get("text-underline-type") == Some("double"), p.get("ro:underline") == Some("accounting")) {
                (false, false) => "<u/>",
                (true, false) => "<u val=\"double\"/>",
                (false, true) => "<u val=\"singleAccounting\"/>",
                (true, true) => "<u val=\"doubleAccounting\"/>",
            });
        } else if dxf && p.get("text-underline-style").is_some() {
            o.push_str("<u val=\"none\"/>");
        }
        match p.get("text-position") {
            Some(t) if t.starts_with("super") || t.trim_start().starts_with(|c: char| c.is_ascii_digit()) && !t.starts_with('0') => {
                o.push_str("<vertAlign val=\"superscript\"/>")
            }
            Some(t) if t.starts_with("sub") || t.starts_with('-') => o.push_str("<vertAlign val=\"subscript\"/>"),
            _ => {}
        }
        if !dxf {
            let sz = p.get("font-size").and_then(points).filter(|s| *s > 0. && *s < 410.).unwrap_or(10.);
            o.push_str(&format!("<sz val=\"{}\"/>", short(sz)));
        }
        let honest = |s: &str| match crate::theme_color::parse(s) {
            Some(c) if crate::theme_color::honest(c, self.theme.as_ref()) != c => color_said(s.split('@').next().unwrap_or(s)),
            _ => color_said(s),
        };
        if let Some(c) = p.get("color").and_then(honest) {
            o.push_str(&format!("<color{c}/>"));
        }
        if !dxf {
            let name = p
                .get("font-name")
                .and_then(|n| self.fonts.get(n).cloned().or_else(|| Some(n.to_string())))
                .or_else(|| p.get("font-family").map(|f| f.trim_matches(['\'', '"']).to_string()))
                .unwrap_or_else(|| "Liberation Sans".into());
            o.push_str("<name val=\"");
            xml_escape(&mut o, &name);
            o.push_str("\"/>");
            if let Some(f) = p.get("ro:font") {
                o.push_str(&excel_kept::font_xlsx(f, &name, &self.theme_fonts));
            }
        }
        o.push_str("</font>");
        o
    }

    fn fill_xml(p: &Props, dxf: bool) -> Option<String> {
        if let Some(own) = p.get("ro:fill").and_then(excel_kept::painted) {
            return Some(own.to_string());
        }
        let c = p.get("background-color").and_then(color_said)?;
        Some(if dxf {
            format!("<fill><patternFill patternType=\"solid\"><bgColor{c}/></patternFill></fill>")
        } else {
            format!("<fill><patternFill patternType=\"solid\"><fgColor{c}/><bgColor indexed=\"64\"/></patternFill></fill>")
        })
    }

    fn border_xml(p: &Props) -> Option<String> {
        let all = p.get("border");
        let slanted = |k: &str| p.get("ro:slanted").is_some_and(|s| s.split(' ').any(|x| x == k));
        let slant = |k: &str, b: Option<(&'static str, Option<String>)>| b.map(|(e, c)| (if e == "mediumDashDot" && slanted(k) { "slantDashDot" } else { e }, c));
        let side = |k: &str| slant(k.trim_start_matches("border-"), p.get(k).or(all).and_then(border));
        let (l, r, t, b) = (side("border-left"), side("border-right"), side("border-top"), side("border-bottom"));
        let (d1, d2) = (slant("diagonal", p.get("diagonal-tl-br").and_then(border)), slant("diagonal", p.get("diagonal-bl-tr").and_then(border)));
        if [&l, &r, &t, &b, &d1, &d2].iter().all(|x| x.is_none()) {
            return None;
        }
        let mut o = String::from("<border");
        if d1.is_some() {
            o.push_str(" diagonalDown=\"1\"");
        }
        if d2.is_some() {
            o.push_str(" diagonalUp=\"1\"");
        }
        o.push('>');
        let d = d1.or(d2);
        for (n, x) in [("left", l), ("right", r), ("top", t), ("bottom", b), ("diagonal", d)] {
            match x {
                Some((e, c)) => {
                    o.push_str(&format!("<{n} style=\"{e}\">"));
                    o.push_str(&format!("<color{}/>", c.unwrap_or_else(|| " rgb=\"FF000000\"".into())));
                    o.push_str(&format!("</{n}>"));
                }
                None => o.push_str(&format!("<{n}/>")),
            }
        }
        o.push_str("</border>");
        Some(o)
    }

    fn alignment(p: &Props) -> String {
        let mut a = String::new();
        if p.get("text-align-source") != Some("value-type") {
            match p.get("text-align") {
                _ if p.get("repeat-content") == Some("true") => a.push_str(" horizontal=\"fill\""),
                Some("center") if p.get("ro:across") == Some("true") => a.push_str(" horizontal=\"centerContinuous\""),
                Some("center") => a.push_str(" horizontal=\"center\""),
                Some("end" | "right") => a.push_str(" horizontal=\"right\""),
                Some("start" | "left") if p.get("text-align-source") == Some("fix") => a.push_str(" horizontal=\"left\""),
                Some("justify") if p.get("text-justify") == Some("distribute") => a.push_str(" horizontal=\"distributed\""),
                Some("justify") => a.push_str(" horizontal=\"justify\""),
                _ => {}
            }
        }
        match p.get("vertical-align") {
            Some("top") => a.push_str(" vertical=\"top\""),
            Some("middle") => a.push_str(" vertical=\"center\""),
            Some("justify") if p.get("vertical-justify") == Some("distribute") => a.push_str(" vertical=\"distributed\""),
            Some("justify") => a.push_str(" vertical=\"justify\""),
            _ => {}
        }
        match p.get("writing-mode") {
            Some("lr-tb" | "lr") => a.push_str(" readingOrder=\"1\""),
            Some("rl-tb" | "rl") => a.push_str(" readingOrder=\"2\""),
            _ => {}
        }
        if p.get("ro:justify-last-line") == Some("true") {
            a.push_str(" justifyLastLine=\"1\"");
        }
        if p.get("wrap-option") == Some("wrap") {
            a.push_str(" wrapText=\"1\"");
        }
        if p.get("shrink-to-fit") == Some("true") {
            a.push_str(" shrinkToFit=\"1\"");
        }
        if p.get("direction") == Some("ttb") {
            a.push_str(" textRotation=\"255\"");
        } else if let Some(g) = p.get("rotation-angle").and_then(|g| g.trim_end_matches("deg").trim().parse::<f64>().ok()) {
            let g = g.rem_euclid(360.).round() as i32;
            let r = match g {
                0 => 0,
                1..=90 => g,
                270..=359 => 90 + (360 - g),
                91..=180 => 90,
                _ => 180,
            };
            if r != 0 {
                a.push_str(&format!(" textRotation=\"{r}\""));
                // Its borders stay upright, which Excel cannot say: there they lean with the text.
                if p.get("rotation-align") == Some("none") {
                    a.push_str(UPRIGHT);
                }
            }
        }
        // The space to the border of a side, where it is much more than that of every cell, is one too.
        let space = |side: &str| p.get(side).or(p.get("padding")).and_then(points).map(|m| m - 1.).filter(|m| *m >= 5.);
        let space = match () {
            _ if a.contains("horizontal=\"right\"") => space("padding-right"),
            _ if a.contains("horizontal=\"left\"") => space("padding-left"),
            _ => None,
        };
        if let Some(m) = p.get("margin-left").and_then(points).filter(|m| *m > 1.).or(space) {
            a.push_str(&format!(" indent=\"{}\"", ((m / 10.).round() as u32).clamp(1, 15)));
        }
        a
    }

    /// `cellXfs` index for an ODF cell style.
    fn xf(&mut self, name: &str) -> u32 {
        if let Some(i) = self.xf_cache.get(name) {
            return *i;
        }
        // The look of its table is given by the table.
        let plain = self.style("table-cell", name).and_then(|s| s.attr("ro:plain")).filter(|p| *p == "Default" || self.style("table-cell", p).is_some_and(|s| s.attr("ro:plain").is_none())).map(String::from);
        if let Some(p) = plain.filter(|_| !self.x.xfs.is_empty()) {
            let i = self.xf(&p);
            self.xf_cache.insert(name.into(), i);
            return i;
        }
        let p = self.props(name, true);
        if self.x.xfs.is_empty() {
            let size = p.get("font-size").and_then(points).filter(|s| *s > 0. && *s < 410.).unwrap_or(10.);
            // The lines of Calibri are somewhat lower.
            let calibri = p.get("font-name").or(p.get("font-family")).is_some_and(|n| ["Calibri", "Carlito"].contains(&n.trim_matches(['\'', '"'])));
            self.row_height = self.row_default.unwrap_or(size.max(1.) * if calibri { 1.2524 } else { 1.28 });
        }
        let i = self.xf_of(name, p);
        self.xf_cache.insert(name.to_string(), i);
        i
    }
    /// The one of a cell that a merged range covers: its own, with the border of the first one of the range.
    fn covered_xf(&mut self, first: u32, own: u32) -> u32 {
        if let Some(i) = self.covered_cache.get(&(first, own)) {
            return *i;
        }
        let name = |i: u32| self.xf_names.get(&i).cloned().unwrap_or_else(|| "Default".into());
        let (a, b) = (self.props(&name(first), true), name(own));
        let i = if Self::border_xml(&a).is_none() {
            own
        } else {
            let mut p = self.props(&b, true);
            p.borders_of(a);
            self.xf_of(&b, p)
        };
        self.covered_cache.insert((first, own), i);
        i
    }
    fn xf_of(&mut self, name: &str, p: Props) -> u32 {
        let style_id = self.style_id(name);
        let font = self.font_xml(&p, false);
        let border = Self::border_xml(&p);
        let inside_font = font.clone();
        let f = self.x.intern(b'f', font);
        let r = Self::fill_xml(&p, false).map_or(0, |s| self.x.intern(b'r', s));
        let b = border.clone().map_or(0, |s| self.x.intern(b'b', s));
        let code = p.data.as_deref().and_then(|d| numbers::code(d, &self.data));
        let kept = p.data.as_deref().and_then(|d| numbers::whole::kept(d, &self.data));
        let system = p.data.as_deref().and_then(|d| numbers::system_date(self.data.get(d)?));
        let nf = match (code, kept) {
            _ if system.is_some() => system.unwrap_or(0),
            (None, None) => 0,
            (c, k) => self.x.format_with(c.as_deref().unwrap_or("General"), k),
        };
        let al = Self::alignment(&p);
        let mut xf = format!("<xf numFmtId=\"{nf}\" fontId=\"{f}\" fillId=\"{r}\" borderId=\"{b}\" xfId=\"{style_id}\"");
        if nf > 0 {
            xf.push_str(" applyNumberFormat=\"1\"");
        }
        if f > 0 {
            xf.push_str(" applyFont=\"1\"");
        }
        if r > 0 {
            xf.push_str(" applyFill=\"1\"");
        }
        if b > 0 {
            xf.push_str(" applyBorder=\"1\"");
        }
        let protect = match p.get("cell-protect") {
            Some("none") => Some("<protection locked=\"0\"/>"),
            Some("hidden-and-protected" | "formula-hidden") => Some("<protection hidden=\"1\"/>"),
            Some(s) if s.contains("formula-hidden") && s.contains("protected") => Some("<protection hidden=\"1\"/>"),
            _ => None,
        };
        if p.get("ro:quoted") == Some("true") {
            xf.push_str(" quotePrefix=\"1\"");
        }
        if !al.is_empty() {
            xf.push_str(" applyAlignment=\"1\"");
        }
        if protect.is_some() {
            xf.push_str(" applyProtection=\"1\"");
        }
        let mut inside = if al.is_empty() { String::new() } else { format!("<alignment{al}/>") };
        inside.push_str(protect.unwrap_or(""));
        let seen = super::write_ods::looks_of(&inside_font, border.as_deref(), &inside);
        xf.push_str(&p.raw.xlsx(&seen, self.default_raw.as_ref()));
        if self.default_raw.is_none() {
            self.default_raw = Some(p.raw);
        }
        if inside.is_empty() {
            xf.push_str("/>");
        } else {
            xf.push_str(&format!(">{inside}</xf>"));
        }
        let i = self.x.intern(b'x', xf);
        self.xf_names.entry(i).or_insert_with(|| name.to_string());
        i
    }

    /// `dxfs` index (conditional formatting) for a named style.
    /// The style of a rule. LibreOffice names it as people see it: `Style_1` is `Style_5f_1`.
    fn dxf(&mut self, name: &str) -> u32 {
        if self.style("table-cell", name).is_none() {
            let seen = |x: &&Node| x.attr("family") == Some("table-cell") && x.attr("display-name") == Some(name);
            if let Some(n) = self.common.values().find(seen).and_then(|x| x.attr("name")).map(String::from) {
                return self.dxf(&n);
            }
        }
        if let Some(i) = self.dxf_cache.get(name) {
            return *i;
        }
        let p = self.props(name, false);
        let mut o = String::from("<dxf>");
        let f = self.font_xml(&p, true);
        if f != "<font></font>" {
            o.push_str(&f);
        }
        if let Some(c) = p.data.as_deref().and_then(|d| numbers::code(d, &self.data)) {
            let id = self.x.format(&c);
            o.push_str(&format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", escaped(&c)));
        }
        if let Some(r) = Self::fill_xml(&p, true) {
            o.push_str(&r);
        }
        if let Some(b) = Self::border_xml(&p) {
            o.push_str(&b);
        }
        o.push_str("</dxf>");
        self.x.dxfs.push(o);
        let i = self.x.dxfs.len() as u32 - 1;
        // LibreOffice calls its styles by their name. Those that only exist for a rule of Excel do not need it.
        let display = self.style("table-cell", name).filter(|_| name != "Default" && !name.starts_with(super::cell_kept::OF_RULES)).map(|s| s.attr("display-name").unwrap_or(name).to_string());
        if let (Some(d), Ok(x)) = (display, Node::read(self.x.dxfs[i as usize].as_bytes())) {
            self.x.dxfs[i as usize].replace_range(..4, &format!("<dxf ro:style=\"{} {}\"", super::cell_kept::stamp(&x), escaped(&d)));
        }
        self.dxf_cache.insert(name.into(), i);
        i
    }

    /// Font formatting of a text run (`text:span`) as `rPr`: what it does not say, it has from its cell.
    fn rpr(&mut self, style: &str) -> Option<String> {
        let key = (style.to_string(), self.cell_xf);
        if let Some(r) = self.rpr_cache.get(&key) {
            return r.clone();
        }
        let r = self.new_rpr(style);
        if self.rpr_cache.len() < 100_000 {
            self.rpr_cache.insert(key, r.clone());
        }
        r
    }
    fn new_rpr(&self, style: &str) -> Option<String> {
        let n = self.style("text", style)?;
        let mut own = Props::default();
        own.apply(n);
        if own.p.is_empty() && own.raw.is_empty() {
            return None;
        }
        let cell = self.xf_names.get(&self.cell_xf).map_or("Default", |x| x.as_str());
        let mut p = self.props(cell, true);
        if own.get("font-name").is_some() || own.get("font-family").is_some() {
            p.p.remove("font-name");
            p.p.remove("font-family");
        }
        let below = p.raw.clone();
        p.apply(n);
        let font = self.font_xml(&p, false);
        let kept = p.raw.letters(&super::write_ods::looks_of(&font, None, ""), &below);
        Some(font.replace("<font>", &format!("<font{kept}>")).replace("<font ", "<rPr ").replace("<font>", "<rPr>").replace("</font>", "</rPr>").replace("<name ", "<rFont "))
    }

    /// The runs of a note, if its letters are not the usual ones. They do not have anything of its cell.
    fn note_letters(&self, n: &Node) -> Option<String> {
        fn walk(n: &Node, style: Option<&str>, o: &mut Vec<(String, Option<String>)>) {
            for h in &n.children {
                if h.is("span") {
                    walk(h, h.attr("style-name").or(style), o);
                    continue;
                }
                let mut t = String::new();
                match &*h.name {
                    "#" => t.push_str(&h.text),
                    "s" => t.extend(std::iter::repeat_n(' ', h.num::<usize>("c").unwrap_or(1).min(1000))),
                    "tab" => t.push('\t'),
                    "line-break" => t.push('\n'),
                    "annotation" | "note" => {}
                    _ => walk(h, style, o),
                }
                if t.is_empty() {
                    continue;
                }
                match o.last_mut() {
                    Some(l) if l.1.as_deref() == style => l.0.push_str(&t),
                    _ => o.push((t, style.map(String::from))),
                }
            }
        }
        // LibreOffice says the letters that all of it has, or most of it, in the style of its paragraphs.
        let letters = |props: &mut Props, family: &str, name: &str| {
            if let Some(s) = self.style(family, name) {
                props.apply(&Node::from_parts(b"style", vec![], s.children.iter().filter(|c| c.is("text-properties")).cloned().collect(), String::new(), 0));
            }
        };
        let usual = self.font_xml(&Props::default(), false);
        let mut all: Vec<(String, Option<String>)> = vec![];
        let mut count = 0;
        for (i, p) in n.children.iter().filter(|h| h.is("p") || h.is("h")).enumerate() {
            let mut runs = vec![];
            if i > 0 {
                match all.last_mut() {
                    Some(l) => l.0.push('\n'),
                    None => all.push(("\n".into(), None)),
                }
            }
            walk(p, None, &mut runs);
            let whole: Vec<&str> = [n.attr("text-style-name"), p.attr("style-name")].into_iter().flatten().collect();
            count += runs.len();
            if count > 1000 {
                return None;
            }
            for (t, style) in runs {
                let mut look = Props::default();
                whole.iter().for_each(|s| letters(&mut look, "paragraph", s));
                let of_all = look.p.is_empty() || self.font_xml(&look, false) == usual;
                if let Some(s) = &style {
                    letters(&mut look, "text", s);
                }
                let look = (!look.p.is_empty() && !(of_all && style.is_none())).then(|| self.font_xml(&look, false).replace("<font>", "<rPr>").replace("</font>", "</rPr>").replace("<name ", "<rFont "));
                match all.last_mut() {
                    Some(l) if l.1 == look => l.0.push_str(&t),
                    _ => all.push((t, look)),
                }
            }
        }
        if all.iter().all(|r| r.1.is_none()) {
            return None;
        }
        Some(all.iter().map(|(t, look)| format!("<r>{}<t xml:space=\"preserve\">{}</t></r>", look.as_deref().unwrap_or_default(), escaped(&self.escape_x(t)))).collect())
    }

    // ---------- Sheets ----------

    fn table(&mut self, l: &mut Reader) -> Result<(), Error> {
        let table = self.tables;
        self.tables += 1;
        if let Some(n) = l.attr("table:name").filter(|n| super::books::Books::is_kept(n)).map(|n| n.into_owned()) {
            return self.books.keep(&n, l);
        }
        let mut h = Sheet { name: l.attr("table:name").map(|s| s.into_owned()).unwrap_or_default(), ..Default::default() };
        if h.name.is_empty() {
            h.name = format!("{}{}", ooxml::word("Hoja"), self.sheets.len() + 1);
        }
        // Excel does not allow more than 31 characters or some symbols.
        let clean: String = h.name.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
        if clean != h.name {
            self.warning("Algunos nombres de hoja se acortaron o perdieron signos que Excel no admite.");
            h.name = clean;
        }
        let base: String = h.name.chars().take(28).collect();
        h.name = self.sheet_names.free(h.name, |k| format!("{base}_{k}"));
        h.buried = l.attr_bool(b"ro:very-hidden") == Some(b"true");
        if let Some(s) = l.attr("ro:excel") {
            h.own = (excel_kept::read(&excel_kept::HEAD, Some(&s)), excel_kept::read(&excel_kept::TAIL, Some(&s)));
        }
        h.totals_before = (l.attr_bool(b"ro:totals-above") == Some(b"true"), l.attr_bool(b"ro:totals-left") == Some(b"true"));
        h.protected = l.attr("table:protected").as_deref() == Some("true");
        if h.protected {
            let k = |n: &str| l.attr(n).map(|x| x.into_owned());
            h.keys = super::protection::xlsx_keys(&k, false);
        }
        h.unprinted = l.attr_bool(b"table:print") == Some(b"false");
        if let Some(z) = l.attr("table:print-ranges") {
            h.areas = formulas::addresses(&z).into_iter().map(String::from).collect();
        }
        if let Some(e) = l.attr("table:style-name").map(|s| s.into_owned()) {
            if let Some(n) = self.style("table", &e) {
                h.master_page = n.attr("master-page-name").map(String::from);
                if let Some(p) = n.child("table-properties") {
                    h.hidden = p.attr("display") == Some("false");
                    h.color = p.attr("tab-color").and_then(color_hex);
                    h.rtl = p.attr("writing-mode") == Some("rl-tb");
                }
            }
        }
        let index = self.sheets.len();
        let mut st = ReadState { whole: true, ..Default::default() };
        h.data.reserve(1 << 12);
        // Open containers: loose column (c), row header (F) or column header (C), others (g).
        let mut stack: Vec<(u8, u32)> = vec![];
        loop {
            match l.next()? {
                Ev::Open => match l.name() {
                    b"table-column" => {
                        self.column(l, &mut h);
                        stack.push((b'c', 0));
                    }
                    b"table-row" => {
                        if !st.measured && !self.own && h.cols.iter().any(|c| c.xf != 0) {
                            let Some(v) = &self.reach else {
                                self.measure = true;
                                return Err(corrupt(MEASURE));
                            };
                            st.whole = v.get(table).copied().unwrap_or(false);
                            st.measured = true;
                        }
                        self.row(l, &mut h, &mut st)?
                    }
                    b"table-header-rows" => stack.push((b'F', st.row)),
                    b"table-header-columns" => stack.push((b'C', h.cols.last().map_or(0, |c| c.end))),
                    b"table-columns" | b"table-rows" => stack.push((b'g', 0)),
                    b"table-row-group" => {
                        h.outline.0.open(l.attr_bool(b"table:display") == Some(b"false"));
                        stack.push((b'r', 0));
                    }
                    b"table-column-group" => {
                        h.outline.1.open(l.attr_bool(b"table:display") == Some(b"false"));
                        stack.push((b'k', 0));
                    }
                    b"forms" => h.forms = super::controls::read(&l.node()?),
                    b"shapes" => {
                        let t = mixed_node(l)?;
                        for m in t.children.iter().filter(|m| !m.is("#")) {
                            self.frame(&mut h, m, None);
                        }
                    }
                    b"named-expressions" => {
                        let t = l.node()?;
                        self.names(&t, Some(index));
                    }
                    b"scenario" => {
                        h.scenario = Some(super::scenarios::Scenario::read(&|k| l.attr(k).map(|v| v.into_owned())));
                        skip(l)?;
                    }
                    b"sparkline-groups" => h.sparklines = super::sparklines::xlsx(&l.node()?),
                    b"conditional-formats" => h.conditional = Some(l.node()?),
                    b"table-source" => {
                        self.warning(LINKED);
                        skip(l)?
                    }
                    b"table-protection" => h.permissions = Some(l.node()?),
                    _ => skip(l)?,
                },
                Ev::Close => match stack.pop() {
                    None => break,
                    // A group that opens or closes among them splits the block.
                    Some((b'F', begin)) if st.row > begin => {
                        let first = h.header.0.filter(|a| a.1 + 1 == begin).map_or(begin, |a| a.0);
                        h.header.0 = Some((first, st.row - 1));
                    }
                    Some((b'C', begin)) => {
                        let end = h.cols.last().map_or(0, |c| c.end);
                        if end > begin {
                            let first = h.header.1.filter(|a| a.1 + 1 == begin).map_or(begin, |a| a.0);
                            h.header.1 = Some((first, end - 1));
                        }
                    }
                    Some((b'r', _)) => h.outline.0.close(),
                    Some((b'k', _)) => h.outline.1.close(),
                    _ => {}
                },
                Ev::End => return Err(corrupt("XML incompleto")),
                Ev::Text => {}
            }
        }
        // Those after the last one are as the sheet says, and not as that one.
        h.heights.push((st.row, st.y, h.default_height.map_or(self.row_height, |a| a.0)));
        if h.outline.0.folded && st.row < MAX_ROWS {
            st.pending_items.push((st.row, 1, RowFormat { folded: true, ..Default::default() }));
        }
        let end = h.cols.last().map_or(0, |c| c.end);
        if h.outline.1.folded && end < MAX_COLS {
            h.cols.push(Col { begin: end, end: end + 1, folded: true, ..Default::default() });
        }
        // LibreOffice says every column down to the last one: what the last ones have is the usual width of the
        // sheet, which for one of Excel depends on its letters, and nobody gave it to the others by hand.
        if let Some(usual) = h.cols.last().filter(|c| !self.own && (c.end == MAX_COLS || c.end == OLD_MAX_COLS)).and_then(|c| c.width) {
            h.cols.iter_mut().filter(|c| c.width.is_some_and(|w| (w - usual).abs() < 0.05)).for_each(|c| c.fits = true);
        }
        self.flush_pending(&mut h, &mut st, true);
        // Ours did not write the rows below until 0.5.0. Without rows there is nothing to give it to.
        if !st.whole || !st.measured && !self.own {
            h.cols.iter_mut().for_each(|c| c.xf = 0);
        }
        h.validations = std::mem::take(&mut st.val).by;
        if h.used.is_some_and(|u| u.0 >= MAX_ROWS - 1) {
            self.warning("Alguna hoja llega a la última fila.");
        }
        if let (Some(x), Some(before)) = (&h.scenario, self.sheets.last_mut()) {
            before.scenarios.push_str(&x.xlsx(&h.name));
            return Ok(());
        }
        if !std::mem::take(&mut h.multiple).finish(&mut h.data) {
            self.warning("Hay operaciones múltiples que no se pueden traducir: se queda su último valor.");
        }
        // Its pages are only numbered anew if it does not have the page style of the sheet before.
        if let Some(b) = self.sheets.last() {
            h.pages_go_on = b.master_page.as_deref().unwrap_or("Default") == h.master_page.as_deref().unwrap_or("Default");
            h.new_pages = !h.pages_go_on;
        }
        self.sheets.push(h);
        Ok(())
    }

    fn column(&mut self, l: &Reader, h: &mut Sheet) {
        let (mut style, mut rep, mut hidden, mut default) = (None, 1u32, false, None);
        for (k, v) in l.attributes() {
            match local(k) {
                b"style-name" => style = Some(unescape(v).into_owned()),
                b"number-columns-repeated" => rep = std::str::from_utf8(v).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(1u32).max(1),
                b"visibility" => hidden = v != b"visible",
                b"default-cell-style-name" => default = Some(unescape(v).into_owned()),
                _ => {}
            }
        }
        let begin = h.cols.last().map_or(0, |c| c.end);
        if begin >= MAX_COLS {
            return;
        }
        let end = begin.saturating_add(rep).min(MAX_COLS);
        let props = style.as_ref().and_then(|e| self.style("table-column", e)).and_then(|n| n.child("table-column-properties"));
        if props.is_some_and(|p| p.attr("break-before") == Some("page")) && h.breaks.1.len() < 2000 {
            h.breaks.1.extend((begin.max(1)..end).take(2000));
        }
        let width = props.and_then(|p| p.attr("column-width")).and_then(points);
        // Other programs say the usual width in every column. And this one did not say, up to 0.11.0, which were given by hand.
        let usual = |w: f64| [DEFAULT_WIDTH, EXCEL_WIDTH].iter().any(|d| (w - d).abs() < 0.5);
        let fits = match props.and_then(|p| p.attr("use-optimal-column-width")) {
            Some(v) if self.own || v == "true" => v == "true",
            _ => self.own || width.is_none_or(usual),
        };
        let xf = default.map_or(0, |d| self.xf(&d));
        let level = h.outline.1.level();
        let mut begin = begin;
        if std::mem::take(&mut h.outline.1.folded) {
            h.cols.push(Col { begin, end: begin + 1, width, fits, hidden, xf, level, folded: true });
            begin += 1;
        }
        if begin < end {
            h.cols.push(Col { begin, end, width, fits, hidden, xf, level, folded: false });
        }
    }

    fn column_xf(h: &Sheet, c: u32) -> u32 {
        let i = h.cols.partition_point(|x| x.end <= c);
        h.cols.get(i).filter(|x| x.begin <= c).map_or(0, |x| x.xf)
    }

    /// The same, and the first column after it that may have another.
    fn column_run(h: &Sheet, c: u32) -> (u32, u32) {
        let i = h.cols.partition_point(|x| x.end <= c);
        match h.cols.get(i) {
            Some(x) if x.begin <= c => (x.xf, x.end),
            Some(x) => (0, x.begin),
            None => (0, u32::MAX),
        }
    }

    fn row(&mut self, l: &mut Reader, h: &mut Sheet, st: &mut ReadState) -> Result<(), Error> {
        let links = h.links.len();
        let (mut style, mut rep, mut vis, mut default) = (None, 1u32, None, None);
        for (k, v) in l.attributes() {
            match local(k) {
                b"style-name" => style = Some(unescape(v).into_owned()),
                b"number-rows-repeated" => rep = std::str::from_utf8(v).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(1u32).max(1),
                b"visibility" => vis = Some(v.to_vec()),
                b"default-cell-style-name" => default = Some(unescape(v).into_owned()),
                _ => {}
            }
        }
        let mut fmt = RowFormat { level: h.outline.0.level(), folded: std::mem::take(&mut h.outline.0.folded), ..Default::default() };
        if let Some(p) = style.and_then(|e| self.style("table-row", &e)).and_then(|n| n.child("table-row-properties")) {
            fmt.height = p.attr("row-height").and_then(points).filter(|a| *a >= 0. && *a < 1600.);
            fmt.fixed = p.attr("use-optimal-row-height") == Some("false");
            if p.attr("break-before") == Some("page") && h.breaks.0.len() < 2000 {
                let rep = rep.min(MAX_ROWS.saturating_sub(st.row));
                h.breaks.0.extend((st.row.max(1)..st.row + rep).take(2000));
            }
        }
        let default_row_height = self.row_height;
        // One that fits its text and says some more, as Excel leaves them, will be fitted.
        let fitted = if self.row_default.is_some() { -0.05..0.05 } else { -0.6..1.3 };
        if !fmt.fixed && fmt.height.is_some_and(|a| fitted.contains(&(a - default_row_height))) {
            fmt.height = None;
        }
        if vis.as_deref().is_some_and(|v| v != b"visible") {
            fmt.hidden = true;
            if vis.as_deref() == Some(b"filter") {
                let h_full = h.filtered.len() >= 1 << 16;
                let end = st.row.saturating_add(rep).min(MAX_ROWS);
                match h.filtered.last_mut() {
                    Some(r) if r.1 == st.row || h_full => r.1 = end,
                    _ => h.filtered.push((st.row, end)),
                }
            }
        }
        // Below the last row there is nothing, whatever the column says: LibreOffice gives it the
        // format that most of its cells have. A long run of rows is a column with its own.
        let many = rep > MANY_ROWS || st.row.saturating_add(rep) >= MAX_ROWS;
        let row_xf = default.map(|d| self.xf(&d));
        fmt.xf = row_xf.filter(|x| *x != 0);
        st.n = 0;
        st.gaps.clear();
        st.bare.clear();
        st.spans.retain(|x| x.0.2 >= st.row);
        let mut col = 0u32;
        let mut max_col = 0u32;
        let mut inherited = 0u32;
        let mut row_validations: Vec<(String, u32, u32)> = vec![];
        loop {
            match l.next()? {
                Ev::Open => {
                    let covered = l.name() == b"covered-table-cell";
                    if !covered && l.name() != b"table-cell" {
                        skip(l)?;
                        continue;
                    }
                    st.attr.read(l);
                    st.content.clear();
                    self.content(l, &mut st.content)?;
                    // What a merged range covers may still say something: it is seen again when the
                    // range is split.
                    let hidden = covered && (!st.attr.formula.is_empty() || !st.attr.kind.is_empty() || !st.content.text.is_empty());
                    if hidden {
                        (st.attr.cspan, st.attr.rspan) = (1, 1);
                    }
                    let a = &st.attr;
                    let n = a.rep.min(MAX_COLS.saturating_sub(col));
                    if let Some(c) = st.content.comment.take().filter(|_| n > 0) {
                        let author = c.child("creator").map(|x| x.text.trim().to_string()).unwrap_or_default();
                        let visible = c.attr("display") == Some("true");
                        if let Some(t) = super::threads::of_odf(&c) {
                            h.threads.insert((st.row, col), (t, author.clone()));
                        }
                        let (paint, said) = super::notes::look_of_odf(&c, c.attr("style-name").and_then(|s| self.style("graphic", s)?.child("graphic-properties")));
                        let letters = if h.threads.contains_key(&(st.row, col)) { None } else { self.note_letters(&c) };
                        if paint.is_some() || !said.is_empty() || letters.is_some() {
                            h.note_looks.insert((st.row, col), NoteLook { letters, paint, said });
                        }
                        // That of one with answers is of its first one.
                        let date = ["date", "date-string"].iter().filter_map(|k| Some(c.child(k)?.text.trim())).find(|d| !d.is_empty() && d.len() <= 40);
                        if let Some(d) = date.filter(|_| !h.threads.contains_key(&(st.row, col))) {
                            h.note_dates.insert((st.row, col), d.into());
                        }
                        h.comments.push((st.row, col, author, paragraphs(&c), visible, super::notes::of_odf(&c).filter(|_| !h.rtl)));
                    }
                    if let Some(s) = st.content.source.take().filter(|_| n > 0) {
                        h.sources.push(((st.row, col), s));
                    }
                    if n == 0 || covered && !hidden {
                        if covered {
                            for m in std::mem::take(&mut st.content.frames) {
                                self.frame(h, &m, Some((st.row, col)));
                            }
                            // The border of a merged range is that of its first cell, all around.
                            let first = st.spans.iter().find(|x| st.row <= x.0.2 && (x.0.1..=x.0.3).contains(&col)).map(|x| x.1);
                            let own = if st.attr.style.is_empty() { None } else { Some(self.xf(&st.attr.style)) };
                            // What it takes from its column it says too, as the cells that are seen do.
                            let whole = many || st.whole;
                            if first.is_some() || own.is_some() || !whole {
                                // By runs of columns with the same format, not one by one.
                                let mut c = col;
                                while c < col + n {
                                    let (below, end) = row_xf.map_or_else(|| Self::column_run(h, c), |x| (x, u32::MAX));
                                    let end = end.min(col + n);
                                    let own = own.unwrap_or(below);
                                    let x = first.map_or(own, |f| self.covered_xf(f, own));
                                    if x != below {
                                        st.gap(c, end - c, x);
                                    } else if x != 0 && !whole {
                                        let k = (end - c).min(MAX_INHERITED.0.saturating_sub(inherited));
                                        if k > 0 && self.inherited + k as u64 <= MAX_INHERITED.1 {
                                            inherited += k;
                                            self.inherited += k as u64;
                                            st.gap(c, k, x);
                                        }
                                    }
                                    c = end;
                                }
                            }
                        }
                        let a = &st.attr;
                        // It may be of a range that goes beyond what is merged.
                        if n > 0 && !a.validation.is_empty() {
                            validated(&mut row_validations, &a.validation, col, n);
                        }
                        col = col.saturating_add(a.rep).min(MAX_COLS);
                        continue;
                    }
                    let row = st.row;
                    // Style: the cell's, otherwise the row's, otherwise the column's.
                    let own_xf = if !a.style.is_empty() {
                        Some(self.xf(&a.style))
                    } else {
                        row_xf
                    };
                    let mut cell = CellX::default();
                    if st.attr.formula.len() > 20 && h.multiple.take(&st.attr.formula, (row, col), &h.name) {
                        st.attr.formula.clear();
                    }
                    if !st.content.runs.is_empty() {
                        self.cell_xf = own_xf.unwrap_or_else(|| Self::column_xf(h, col));
                    }
                    let any = self.value(&st.attr, &st.content, &mut cell, row, col);
                    let a = &st.attr;
                    if a.cspan > 1 || a.rspan > 1 {
                        let f1 = row.saturating_add(a.rspan - 1).min(MAX_ROWS - 1);
                        let c1 = col.saturating_add(a.cspan - 1).min(MAX_COLS - 1);
                        h.merged.push((row, col, f1, c1));
                    }
                    if !a.validation.is_empty() {
                        validated(&mut row_validations, &a.validation, col, n);
                    }
                    if let Some(e) = st.content.link.take() {
                        // One of each cell, when they are several equal ones.
                        for j in 1..n.min(MAX_LINKS.saturating_sub(h.links.len() as u32)) {
                            h.links.push((row, col + j, e.clone()));
                        }
                        h.links.push((row, col, e));
                    }
                    for m in std::mem::take(&mut st.content.frames) {
                        self.frame(h, &m, Some((row, col)));
                    }
                    if let Some(x) = h.scenario.as_mut().filter(|_| any) {
                        let v = if cell.kind == Kind::Num { cell.v.as_str() } else { st.content.text.as_str() };
                        (0..n.min(1000)).for_each(|j| x.value(row, col + j, v));
                    }
                    let merged_at = a.cspan > 1 || a.rspan > 1;
                    // A validation is said by its range: a whole sheet of empty cells with one has no cells.
                    let highlighted = any || merged_at;
                    let mut xf = own_xf.unwrap_or_else(|| Self::column_xf(h, col));
                    if cell.kind == Kind::Num && !cell.f.is_empty() {
                        xf = self.inherited(xf, &st.content.text, &cell.v);
                    }
                    if merged_at && xf != 0 && a.rspan <= 1000 && a.cspan <= 256 && st.spans.len() < 1000 {
                        st.spans.push(((row, col, row.saturating_add(a.rspan - 1), col.saturating_add(a.cspan - 1)), xf));
                    }
                    if highlighted {
                        // The earlier empty formatted cells now have something after them: they are written.
                        for (c0, k, x) in std::mem::take(&mut st.gaps) {
                            for j in 0..k {
                                Self::set(st, CellX { col: c0 + j, s: x, ..Default::default() });
                            }
                        }
                        cell.s = xf;
                        self.read += 1;
                        let fit = 1 + (FREE_COPIES + COPIES_PER_CELL * self.read).min(MAX_REPEATED_CELLS).saturating_sub(self.copies);
                        if (n as u64) > fit {
                            self.warning(TOO_WIDE);
                        }
                        let n = n.min(fit as u32);
                        self.copies += n as u64 - 1;
                        // Without a style of its own, each has that of its column.
                        let of = |c: u32| if own_xf.is_none() && n > 1 && cell.f.is_empty() { Self::column_xf(h, c) } else { xf };
                        for j in 0..n - 1 {
                            let mut c = CellX { col: col + j, s: of(col + j), kind: cell.kind, matrix: cell.matrix, dynamic: cell.dynamic, ..Default::default() };
                            c.v.push_str(&cell.v);
                            c.f.push_str(&cell.f);
                            Self::set(st, c);
                        }
                        cell.col = col + n - 1;
                        cell.s = of(cell.col);
                        Self::set(st, cell);
                        max_col = col + n;
                    } else {
                        // By stretches of columns with the same format.
                        let end = col + n;
                        while col < end {
                            let (base, until) = Self::column_run(h, col);
                            self.stretches = self.stretches.saturating_add(1);
                            // From there on, all as the first one.
                            let until = if self.stretches < MAX_STRETCHES { until } else { end };
                            let k = until.min(end) - col;
                            let xf = own_xf.unwrap_or(base);
                            let mut said = k <= 1024;
                            if xf != base {
                                st.gap(col, k, xf);
                                said = false;
                            } else if xf != 0 && !many && !st.whole {
                                let k = k.min(MAX_INHERITED.0.saturating_sub(inherited));
                                if self.inherited + k as u64 > MAX_INHERITED.1 {
                                    st.whole = true;
                                } else if k > 0 {
                                    inherited += k;
                                    self.inherited += k as u64;
                                    st.gap(col, k, xf);
                                    said = false;
                                }
                            }
                            if said {
                                st.bare.push((col, k, xf));
                            }
                            col += k;
                        }
                        continue;
                    }
                    col += n;
                }
                Ev::Close => break,
                Ev::End => return Err(corrupt("XML incompleto")),
                Ev::Text => {}
            }
        }
        // Empty formatted cells at the end of the row: if they reach the end, they are the row's format.
        let gaps = std::mem::take(&mut st.gaps);
        let mut loose = 0;
        for (c0, k, x) in gaps {
            if c0 + k >= 1024 && k >= 256 {
                if fmt.xf.is_none() {
                    fmt.xf = Some(x);
                }
            } else if loose + k <= 1024 {
                loose += k;
                for j in 0..k {
                    Self::set(st, CellX { col: c0 + j, s: x, ..Default::default() });
                }
            } else {
                self.warning("Se omitió el formato de algunas celdas vacías.");
            }
        }
        if let Some(own) = fmt.xf.filter(|_| !st.bare.is_empty()) {
            for (c0, k, x) in std::mem::take(&mut st.bare) {
                if x == own {
                    continue;
                }
                for j in 0..k.min(1024 - loose) {
                    Self::set(st, CellX { col: c0 + j, s: x, ..Default::default() });
                }
                loose = (loose + k).min(1024);
            }
            let n = st.n;
            st.cells[..n].sort_by_key(|c| c.col);
        }
        let _ = max_col;
        let rep = rep.min(MAX_ROWS.saturating_sub(st.row));
        if rep == 0 {
            return Ok(());
        }
        for (n, c0, c1) in row_validations {
            st.val.add(n, (st.row, c0, st.row + rep - 1, c1));
        }
        let height = fmt.height.unwrap_or(default_row_height);
        if st.n == 0 {
            // Only the first one is next to the folded group.
            let first = fmt.folded as u32;
            if first > 0 {
                st.pending_items.push((st.row, 1, fmt));
            }
            let fmt = RowFormat { folded: false, ..fmt };
            if rep > first {
                st.pending_items.push((st.row + first, rep - first, fmt));
            }
        } else {
            self.flush_pending(h, st, false);
            // How many fit. The first one is not a repetition.
            let n = st.n as u64;
            let room = h.data.len() < MAX_DATA && self.sst.xml.len() < MAX_TEXTS;
            let left = (if room { MAX_CELLS.saturating_sub(self.cells) / n } else { 0 }).min(MAX_REPEATED_CELLS.saturating_sub(self.repeated) / n + 1).min(rep as u64) as u32;
            self.cells += n * left as u64;
            self.repeated += n * left.saturating_sub(1) as u64;
            if left < rep {
                self.warning(TOO_LONG);
            }
            // The links of a row that is several are in all of them.
            for k in links..h.links.len() {
                for j in 1..left.min(MAX_LINKS.saturating_sub(h.links.len() as u32)) {
                    let (f, c, e) = h.links[k].clone();
                    h.links.push((f + j, c, e));
                }
            }
            let after = RowFormat { folded: false, ..fmt };
            let tail = if left > repeats::MANY || left > 1 && st.n >= repeats::WIDE { Self::copy(h, st, after) } else { None };
            for k in 0..if tail.is_some() { 1 } else { left } {
                Self::write_row(h, st, st.row + k, if k == 0 { fmt } else { after });
            }
            if let Some(tail) = tail {
                h.repeats.push(repeats::Repeat { at: h.data.len(), first: st.row + 1, n: left - 1, tail });
                h.used = h.used.map(|u| (u.0.max(st.row + left - 1), u.1));
            }
        }
        let height = if fmt.hidden { 0. } else { height };
        h.heights.push((st.row, st.y, height));
        st.y += height * rep as f64;
        st.row += rep;
        Ok(())
    }

    fn set(st: &mut ReadState, c: CellX) {
        if st.n < st.cells.len() {
            st.cells[st.n] = c;
        } else {
            st.cells.push(c);
        }
        st.n += 1;
    }

    /// Writes the empty formatted rows that were left waiting. At the end of the sheet, a huge block
    /// is not written row by row: if it only carries a height, it becomes the default height.
    fn flush_pending(&mut self, h: &mut Sheet, st: &mut ReadState, end: bool) {
        let v = std::mem::take(&mut st.pending_items);
        let last = v.iter().rposition(|x| x.2 != RowFormat::default()).unwrap_or(0);
        for (i, (f, n, fmt)) in v.into_iter().enumerate() {
            // They are not written, unless it turns out that those that are not there are hidden.
            if fmt == RowFormat::default() {
                st.plain.push((h.data.len(), f, n));
                continue;
            }
            let huge = n as u64 > 4096 || self.formatted_rows + n as u64 > MAX_FORMATTED_ROWS;
            if huge {
                if end && i == last && !fmt.hidden && fmt.xf.is_none() {
                    h.default_height = fmt.height.map(|a| (a, fmt.fixed));
                    st.dropped.retain(|x| x.height != fmt.height || x.hidden || x.xf.is_some());
                } else if end && i == last && fmt.hidden && fmt.xf.is_none() && Self::say_plain(h, st, f) {
                    h.default_hidden = true;
                    st.dropped.retain(|x| !x.hidden);
                } else {
                    // What the default says is not lost: it is known at the end.
                    st.dropped.truncate(100);
                    st.dropped.push(fmt);
                }
                continue;
            }
            self.formatted_rows += n as u64;
            let saved_n = st.n;
            st.n = 0;
            for k in 0..n {
                Self::write_row(h, st, f + k, fmt);
            }
            st.n = saved_n;
        }
        for x in if end { std::mem::take(&mut st.dropped) } else { vec![] } {
            self.warning(if x.hidden { "No se conservan algunas filas ocultas vacías." } else { "Se omitió el formato de algunas filas vacías." });
        }
    }

    /// Writes the rows that are seen and say nothing, as those from `rest` on are hidden all at once.
    /// Whether it could: not if there are too many, or some after them.
    fn say_plain(h: &mut Sheet, st: &mut ReadState, rest: u32) -> bool {
        let many = st.plain.iter().map(|x| x.2 as u64).sum::<u64>() > MAX_FORMATTED_ROWS;
        if many || st.plain.iter().any(|x| x.1 > rest) || !st.plain.is_empty() && !h.multiple.is_empty() {
            return false;
        }
        let mut tail = String::new();
        Self::row_start(&mut tail, RowFormat::default());
        tail.push_str("/>");
        h.repeats.extend(st.plain.drain(..).map(|(at, first, n)| repeats::Repeat { at, first, n, tail: tail.clone() }));
        h.repeats.sort_by_key(|r| (r.at, r.first));
        true
    }

    /// What all the copies of a row say after its number, if they can say the same.
    fn copy(h: &Sheet, st: &ReadState, fmt: RowFormat) -> Option<String> {
        if !h.multiple.is_empty() {
            return None;
        }
        let mut o = String::new();
        Self::row_start(&mut o, fmt);
        o.push('>');
        let mut next = 0;
        for c in &st.cells[..st.n] {
            // An empty cell without a format says that it has none: not where the column has one.
            if c.matrix.is_some() || c.col - next > repeats::MAX_GAP || (next..c.col).any(|k| Self::column_xf(h, k) != 0) {
                return None;
            }
            (next..c.col).for_each(|_| o.push_str("<c/>"));
            next = c.col + 1;
            o.push_str("<c");
            Self::write_cell(&mut o, c, "");
        }
        o.push_str("</row>");
        Some(o)
    }

    /// From the quote after the number of the row to the end of its attributes.
    fn row_start(o: &mut String, fmt: RowFormat) {
        o.push('"');
        if let Some(x) = fmt.xf {
            o.push_str(" s=\"");
            push_num(o, x);
            o.push_str("\" customFormat=\"1\"");
        }
        if let Some(a) = fmt.height {
            o.push_str(" ht=\"");
            o.push_str(&short(a));
            o.push('"');
            if fmt.fixed {
                o.push_str(" customHeight=\"1\"");
            }
        }
        if fmt.hidden {
            o.push_str(" hidden=\"1\"");
        }
        super::outline::attributes(o, fmt.level, fmt.folded);
    }

    fn write_row(h: &mut Sheet, st: &ReadState, f: u32, fmt: RowFormat) {
        let o = &mut h.data;
        o.push_str(ROW);
        push_num(o, f + 1);
        Self::row_start(o, fmt);
        if st.n == 0 {
            o.push_str("/>");
            return;
        }
        o.push('>');
        for c in &st.cells[..st.n] {
            o.push_str("<c r=\"");
            cell(o, f, c.col);
            o.push('"');
            let mut range = String::new();
            if let Some((fs, cs)) = c.matrix {
                cell(&mut range, f, c.col);
                range.push(':');
                cell(&mut range, f.saturating_add(fs - 1).min(MAX_ROWS - 1), c.col.saturating_add(cs - 1).min(MAX_COLS - 1));
            }
            let Some(inside) = Self::write_cell(o, c, &range) else { continue };
            if !h.multiple.is_empty() {
                h.multiple.at((f, c.col), inside);
            }
            let u = h.used.get_or_insert((f, c.col));
            *u = (u.0.max(f), u.1.max(c.col));
        }
        o.push_str("</row>");
    }
    /// The rest of a cell after its reference: where what it has inside starts, if it has anything.
    /// `range` is that of its array.
    fn write_cell(o: &mut String, c: &CellX, range: &str) -> Option<usize> {
        if c.s != 0 {
            o.push_str(" s=\"");
            push_num(o, c.s);
            o.push('"');
        }
        match c.kind {
            Kind::Text => o.push_str(" t=\"s\""),
            Kind::Str => o.push_str(" t=\"str\""),
            Kind::Bool => o.push_str(" t=\"b\""),
            Kind::Error => o.push_str(" t=\"e\""),
            _ => {}
        }
        if c.dynamic {
            o.push_str(" cm=\"1\"");
        }
        if c.kind == Kind::Blank && c.f.is_empty() {
            o.push_str("/>");
            return None;
        }
        o.push('>');
        let inside = o.len();
        if !c.f.is_empty() {
            if range.is_empty() {
                o.push_str("<f>");
            } else {
                o.push_str("<f t=\"array\" ref=\"");
                o.push_str(range);
                o.push_str("\">");
            }
            xml_escape(o, &c.f);
            o.push_str("</f>");
        }
        if c.kind != Kind::Blank {
            o.push_str("<v>");
            if c.kind == Kind::Str {
                xml_escape(o, &c.v);
            } else {
                o.push_str(&c.v);
            }
            o.push_str("</v>");
        }
        o.push_str("</c>");
        Some(inside)
    }

    /// Walks what is inside a cell.
    fn content(&mut self, l: &mut Reader, c: &mut Content) -> Result<(), Error> {
        let mut depth = 1u32;
        // Open runs: (depth, start, style).
        let mut open: Vec<(u32, usize, String)> = vec![];
        loop {
            match l.next()? {
                Ev::Open => {
                    depth += 1;
                    match l.name() {
                        b"p" | b"h" => {
                            if c.paragraphs > 0 {
                                c.text.push('\n');
                            }
                            c.paragraphs += 1;
                        }
                        b"span" => {
                            if let Some(e) = l.attr("text:style-name") {
                                open.push((depth, c.text.len(), e.into_owned()));
                            }
                        }
                        b"s" => {
                            let n = l.attr_num::<usize>("text:c").unwrap_or(1).min(1000);
                            c.text.extend(std::iter::repeat_n(' ', n));
                        }
                        b"tab" => c.text.push('\t'),
                        b"line-break" => c.text.push('\n'),
                        // Right in the cell it is of a shape, and not of the text.
                        b"a" if depth == 2 => {
                            c.frames.push(mixed_node(l)?);
                            depth -= 1;
                        }
                        b"a" => c.link = l.attr("xlink:href").map(|s| (s.into_owned(), l.attr("office:title").map(|t| t.into_owned()))),
                        b"cell-range-source" => {
                            c.source = super::sources::Source::read(l);
                            if c.source.is_none() {
                                self.warning(super::sources::UNKNOWN);
                            }
                        }
                        b"annotation" => {
                            c.comment = Some(mixed_node(l)?);
                            depth -= 1;
                        }
                        b"frame" | b"control" => {
                            c.frames.push(l.node()?);
                            depth -= 1;
                        }
                        b"custom-shape" | b"rect" | b"line" | b"ellipse" | b"g" | b"connector" | b"path" | b"polygon" | b"polyline" | b"circle" | b"caption" | b"measure" => {
                            c.frames.push(mixed_node(l)?);
                            depth -= 1;
                        }
                        _ => {}
                    }
                }
                Ev::Text => {
                    if depth >= 2 && c.text.len() < 1 << 20 {
                        c.text.push_str(&l.text());
                    }
                }
                Ev::Close => {
                    if open.last().is_some_and(|a| a.0 == depth) {
                        let (_, begin, e) = open.pop().unwrap_or_default();
                        if c.text.len() > begin && c.runs.len() < 1000 {
                            c.runs.push((begin, c.text.len(), e));
                        }
                    }
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                Ev::End => return Err(corrupt("XML incompleto")),
            }
        }
    }

    /// Value of a cell into `cell`; returns whether it has anything (value or formula).
    fn value(&mut self, a: &CellAttrs, c: &Content, x: &mut CellX, row: u32, col: u32) -> bool {
        if !a.formula.is_empty() {
            let own = self.structured(&a.structured);
            let read = match own {
                Some(f) => Ok(f),
                None => formulas::to_excel_with(if a.source.is_empty() { &a.formula } else { &a.source }, &mut |r| self.books.reference(r)),
            };
            match read {
                Ok(f) => {
                    x.f = f;
                    if a.merged_cols > 0 || a.merged_rows > 0 {
                        x.matrix = Some((a.merged_rows.max(1), a.merged_cols.max(1)));
                        x.dynamic = a.spill;
                        self.dynamic |= a.spill;
                    }
                }
                Err(e) => self.warning(&format!("Hay fórmulas que no se pueden traducir ({e}): se queda su último valor.")),
            }
        }
        // One that ODF cannot say, if the cell still has what was written for others.
        if let Some(f) = a.source.strip_prefix("msoxl:=").filter(|f| a.formula.is_empty() && !f.trim().is_empty() && c.text.strip_prefix('=') == Some(*f)) {
            x.f = f.into();
            return true;
        }
        let formula = !x.f.is_empty();
        if a.calc == "error" {
            x.kind = Kind::Error;
            // The text comes in the language of whoever saved it; if the formula is the error itself, better.
            let f = x.f.trim();
            if formulas::is_other_error(f) {
                // It was not a formula: it could only be written so.
                x.v = std::mem::take(&mut x.f).trim().into();
                return true;
            }
            let told = c.text.trim();
            x.v = match error_code(f).or_else(|| error_code(told)) {
                Some(e) => e.into(),
                None if formulas::is_other_error(told) => told.into(),
                None => "#VALUE!".into(),
            };
            return true;
        }
        match a.kind.as_str() {
            "float" | "percentage" | "currency" => {
                if a.value.trim().parse::<f64>().is_ok_and(|v| v.is_finite()) {
                    x.kind = Kind::Num;
                    x.v.push_str(a.value.trim());
                }
            }
            "date" => {
                if let Some(v) = date_serial(&a.date, self.date1904) {
                    x.kind = Kind::Num;
                    x.v = num_text(v);
                }
            }
            "time" => {
                if let Some(v) = time_serial(&a.time) {
                    x.kind = Kind::Num;
                    x.v = num_text(v);
                }
            }
            "boolean" => {
                // LibreOffice writes so any number with that format.
                if let Some(v) = a.logical.parse::<f64>().ok().filter(|v| v.is_finite() && *v != 0. && *v != 1.) {
                    x.kind = Kind::Num;
                    x.v = num_text(v);
                } else {
                    x.kind = Kind::Bool;
                    x.v.push(if matches!(a.logical.as_str(), "true" | "1") { '1' } else { '0' });
                }
            }
            "string" | "" => {
                let t = a.string.as_deref().unwrap_or(&c.text);
                // Without a type or a text it was never computed: whoever wrote it leaves it to the reader.
                if formula && a.kind.is_empty() && t.is_empty() && a.string.is_none() {
                    return true;
                }
                if formula {
                    x.kind = Kind::Str;
                    x.v.push_str(&self.escape_x(t));
                } else if !t.is_empty() || a.kind == "string" && a.string.is_some() {
                    if a.kind.is_empty() && t.is_empty() {
                        return false;
                    }
                    x.kind = Kind::Text;
                    let i = self.string(t, if a.string.is_none() { &c.runs } else { &[] });
                    push_num(&mut x.v, i);
                }
            }
            _ => {}
        }
        let _ = (row, col);
        formula || x.kind != Kind::Blank || !c.text.is_empty()
    }

    /// A text for the XLSX, where what looks like an escape of Excel has to say that it is not.
    fn escape_x<'t>(&self, t: &'t str) -> std::borrow::Cow<'t, str> {
        if self.escaped_already { t.into() } else { ooxml::escape_x(t) }
    }
    fn string(&mut self, t: &str, runs: &[(usize, usize, String)]) -> u32 {
        let older = self.escaped_already;
        let escape_x = |t| if older { std::borrow::Cow::Borrowed(t) } else { ooxml::escape_x(t) };
        let styled_runs: Vec<(usize, usize, String)> = runs.iter().filter_map(|(a, b, e)| Some((*a, *b, self.rpr(e)?))).collect();
        if styled_runs.is_empty() {
            return self.sst.index(t, |o| {
                o.push_str("<si><t xml:space=\"preserve\">");
                xml_escape(o, &escape_x(t));
                o.push_str("</t></si>");
            });
        }
        let mut xml = String::from("<si>");
        let mut pos = 0;
        let run = |xml: &mut String, a: usize, b: usize, rpr: Option<&str>| {
            if let Some(s) = t.get(a..b).filter(|s| !s.is_empty()) {
                xml.push_str("<r>");
                xml.push_str(rpr.unwrap_or(""));
                xml.push_str("<t xml:space=\"preserve\">");
                xml_escape(xml, &escape_x(s));
                xml.push_str("</t></r>");
            }
        };
        for (a, b, r) in &styled_runs {
            if *a < pos {
                continue;
            }
            run(&mut xml, pos, *a, None);
            run(&mut xml, *a, *b, Some(r));
            pos = *b;
        }
        run(&mut xml, pos, t.len(), None);
        xml.push_str("</si>");
        self.sst.ours |= xml.contains(" ro:letters=");
        let key = format!("\0{xml}");
        self.sst.index(&key, |o| o.push_str(&xml))
    }

    /// Image or chart (`draw:frame`). `cell`: where it is anchored, if it sits in a cell.
    fn frame(&mut self, h: &mut Sheet, m: &Node, cell: Option<(u32, u32)>) {
        let from = h.floating.len();
        if m.is("a") {
            for x in m.children.iter().filter(|x| !x.is("#")).take(500) {
                self.frame(h, x, cell);
            }
            if let Some(to) = m.attr("href").filter(|_| h.floating.len() > from).and_then(super::shapes::link_from) {
                let id = super::shapes::link_id(&to);
                self.shape_links.insert(id.clone(), to);
                let tip: String = m.attr("title").unwrap_or("").chars().take(255).collect();
                // Of one inside of another, the nearest.
                h.floating[from..].iter_mut().filter(|f| f.link.is_none()).for_each(|f| f.link = Some(Box::new((id.clone(), tip.clone()))));
            }
            return;
        }
        if m.is("g") {
            for x in m.children.iter().filter(|x| !x.is("#")).take(500) {
                self.frame(h, x, cell);
            }
            if h.floating.len() > from {
                let v = h.floating.split_off(from);
                h.grouped += v.len();
                let ends = v.iter().map(|f| [f.x, f.y, f.x + f.w, f.y + f.h]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).unwrap_or_default();
                let pt = |k: &str| m.attr(k).and_then(points).unwrap_or(0.).max(0.);
                let end = m.attr("end-cell-address").filter(|_| cell.is_some()).and_then(|d| formulas::read_ref_odf(d).ok());
                let end = end.and_then(|r| Some((r.a.row?.0, r.a.col?.0, pt("end-x"), pt("end-y"))));
                let z = m.num("z-index").or(v.iter().map(|f| f.z).min()).unwrap_or(0);
                let name = m.attr("name").unwrap_or("").chars().take(250).collect();
                let text = |k: &str| m.child(k).map(|d| d.text.trim().to_string()).filter(|d| !d.is_empty());
                let description = text("desc").or(text("title")).unwrap_or_default().chars().take(4_000).collect();
                h.floating.push(Floating { cell, x: ends[0], y: ends[1], w: ends[2] - ends[0], h: ends[3] - ends[1], start: hidden_start(m), end, turn: None, name, description, seen: Default::default(), effects: String::new(), flip: Default::default(), clip: None, content: Placed::Group(v), z, joint: None, link: None, hidden: is_hidden(m) });
            }
            return;
        }
        if m.is("control") {
            return Self::control(h, m, cell);
        }
        let of_text = m.is("frame") && m.child("text-box").is_some();
        if !m.is("frame") || of_text {
            if !matches!(&*m.name, "annotation" | "title" | "desc" | "glue-point") {
                self.shape(h, m, cell);
            }
            return;
        }
        if h.floating.len() + h.grouped > MAX_FLOATING {
            self.warning("Hay demasiados objetos sobre las celdas: faltan algunos.");
            return;
        }
        let href = |k: &str| m.child(k).and_then(|i| i.attr("href")).map(|s| s.trim_start_matches("./").to_string());
        // A drawing of LibreOffice's own format comes with a copy that others can read.
        let own = |p: &str| p.to_ascii_lowercase().ends_with(".svm");
        let image = m.all_items("image").filter_map(|i| i.attr("href")).find(|p| !own(p)).map(|p| p.trim_start_matches("./").to_string());
        let picture = image.or_else(|| href("image"));
        if let Some(l) = m.child("signatureline") {
            if h.controls.len() < fc::MAX {
                // The picture LibreOffice gives it is an SVG, which Excel does not show there.
                let line = ooxml::signature_line::SignatureLine::from_odf(|k| l.attr(k).map(String::from));
                let c = fc::Control { kind: fc::Kind::Signature, picture: Some(self.signatures.of(&line, Arc::new)), signature: Some(Box::new(line)), ..Default::default() };
                h.controls.push((Self::place_of(m, cell), c));
            }
            return;
        }
        let content = if let Some(o) = m.child("object").or(m.child("object-ole")) {
            if self.charts.len() >= crate::chart::MAX_CHARTS {
                self.warning(crate::chart::TOO_MANY);
                return;
            }
            self.charts.push(match (o.child("document").or(o.child("math")), href(&o.name)) {
                (Some(d), _) => Chart::Inline(d.clone()),
                (None, Some(p)) => Chart::Pending(p, picture.filter(|p| !p.contains("://"))),
                // Written inside of the file itself.
                _ => return self.warning(crate::objects::UNSEEN),
            });
            Placed::Chart(self.charts.len() - 1)
        } else if let Some(path) = picture {
            Placed::Image(self.media_target(path))
        } else {
            if m.child("image").is_some_and(|i| i.attr("href").is_none()) {
                self.warning("Las imágenes incrustadas en un ODS plano no se ven.");
            }
            return;
        };
        let style = m.attr("style-name").filter(|_| matches!(content, Placed::Image(_)));
        let prop = |k: &str| {
            let mut n = self.style("graphic", style?);
            for _ in 0..20 {
                if let Some(v) = n?.child("graphic-properties").and_then(|e| e.attr(k.rsplit(':').next()?)) {
                    return Some(v);
                }
                n = n?.attr("parent-style-name").and_then(|p| self.style("graphic", p));
            }
            None
        };
        let (seen, clip) = (ooxml::picture::Look::from_odf(prop), prop("fo:clip").map(|c| c.chars().take(200).collect()));
        let pt = |k: &str| m.attr(k).and_then(points).unwrap_or(0.);
        let end = m.attr("end-cell-address").filter(|_| cell.is_some()).and_then(|d| formulas::read_ref_odf(d).ok());
        let end = end.and_then(|r| Some((r.a.row?.0, r.a.col?.0, pt("end-x").max(0.), pt("end-y").max(0.))));
        let text = |k: &str| m.child(k).map(|d| d.text.trim().to_string()).filter(|d| !d.is_empty());
        let picture = matches!(content, Placed::Image(_));
        let effects = if picture { super::effects::xlsx(m, &|k| prop(k).map(String::from), true) } else { String::new() };
        // A formula may be turned, and it is not known yet whether it is one.
        let turns = picture || matches!(content, Placed::Chart(_));
        let over = |k: &str| prop("style:mirror").is_some_and(|v| v.split_whitespace().any(|w| w == k));
        let size = (pt("width").max(0.), pt("height").max(0.));
        let (at, turn) = m.attr("transform").filter(|_| turns).map_or(((pt("x"), pt("y")), 0.), |t| super::shapes::turned(t, (pt("x"), pt("y")), size));
        h.floating.push(Floating {
            cell,
            x: at.0,
            y: at.1,
            w: size.0,
            h: size.1,
            start: hidden_start(m),
            // Turned, it is as big as it says, and not up to a cell.
            end: if turn == 0. { end } else { hidden_corner(m, "ro:end") },
            turn: (turn != 0.).then_some((turn, end.is_some())),
            flip: (picture && over("horizontal"), picture && over("vertical")),
            name: m.attr("name").unwrap_or("").chars().take(250).collect(),
            description: text("desc").or(text("title")).unwrap_or_default().chars().take(4_000).collect(),
            seen,
            effects,
            clip,
            content,
            z: m.num("z-index").unwrap_or(0),
            joint: super::connectors::read(m, None, None),
            link: None,
            hidden: is_hidden(m),
        });
    }
    /// A control of a form, where it is seen.
    fn control(h: &mut Sheet, m: &Node, cell: Option<(u32, u32)>) {
        let Some(c) = m.attr("control").and_then(|c| h.forms.remove(c)) else { return };
        h.controls.push((Self::place_of(m, cell), c));
    }
    fn place_of(m: &Node, cell: Option<(u32, u32)>) -> Floating {
        let pt = |k: &str| m.attr(k).and_then(points).unwrap_or(0.);
        let end = m.attr("end-cell-address").filter(|_| cell.is_some()).and_then(|d| formulas::read_ref_odf(d).ok());
        let end = end.and_then(|r| Some((r.a.row?.0, r.a.col?.0, pt("end-x").max(0.), pt("end-y").max(0.))));
        Floating { cell, x: pt("x"), y: pt("y"), w: pt("width").max(0.), h: pt("height").max(0.), start: hidden_start(m), end, turn: None, name: String::new(), description: String::new(), seen: Default::default(), effects: String::new(), flip: Default::default(), clip: None, content: Placed::Shape(String::new()), z: m.num("z-index").unwrap_or(0), joint: None, link: None, hidden: is_hidden(m) }
    }
    /// The controls with their corners, as the XLSX has them, and their size in points. Among them
    /// are the objects, which are said by their place in `Ods::charts`.
    #[allow(clippy::type_complexity)]
    fn placed_controls(h: &mut Sheet) -> Vec<(ooxml::form_controls::Control, (f64, f64), Option<usize>)> {
        let mut v = std::mem::take(&mut h.controls);
        let h = &*h;
        v.light_sort_by_key(|c| c.0.z);
        v.into_iter()
            .map(|(m, mut c)| {
                let (left, top) = m.cell.map_or((0., 0.), |(f, c)| (Self::column_x(h, c), Self::row_y(h, f)));
                let (x, y) = (left + m.x, top + m.y);
                let corner = |x: f64, y: f64| {
                    let ((c, dx), (f, dy)) = (Self::column_at(h, x), Self::row_at(h, y));
                    (f, c, dx, dy)
                };
                let from = Self::own_start(h, &m, (x, y)).unwrap_or_else(|| corner(x, y));
                let to = m.end.filter(|e| (e.0, e.1) >= (from.0, 0) && e.1 >= from.1).unwrap_or_else(|| corner(x + m.w, y + m.h));
                let px = |v: f64| (v / 0.75).round().clamp(0., 10_000.) as u32;
                c.anchor = [from.1, px(from.2), from.0, px(from.3), to.1, px(to.2), to.0, px(to.3)];
                (c, (m.w, m.h), if let Placed::Chart(i) = m.content { Some(i) } else { None })
            })
            .collect()
    }
    /// A shape or a text box.
    fn shape(&mut self, h: &mut Sheet, m: &Node, cell: Option<(u32, u32)>) {
        if h.floating.len() + h.grouped > 5000 {
            return;
        }
        // It is asked for each thing of each paragraph. No style has as many parts as this.
        const PARTS: usize = 64;
        if m.is("measure") {
            self.warning("Las líneas de cota de una hoja quedan como flechas sin su medida.");
        }
        let find = |family: &str, name: &str, element: &str, k: &str| {
            if family == "fill-image" {
                return self.common.get(&format!("/{name}")).filter(|n| n.is(family))?.attr("href").map(String::from);
            }
            if matches!(family, "gradient" | "opacity" | "hatch" | "stroke-dash") {
                let x = self.common.get(&format!("/{name}")).filter(|n| n.is(family))?;
                return if k.is_empty() { Some(crate::slides::cell_fill::written(x)) } else { x.attr(k).map(String::from) };
            }
            if family == "font" {
                return self.fonts.get(name).cloned();
            }
            if family == "list" {
                // `element` is the level. With no attribute, what kind it is.
                let level = self.data.get(name).filter(|n| n.is("list-style"))?.children.iter().take(PARTS).find(|l| l.attr("level") == Some(element))?;
                if k.is_empty() {
                    return Some(level.name.to_string());
                }
                let inside = |n: &Node| n.attr(k).map(String::from);
                return inside(level).or_else(|| level.children.iter().take(PARTS).find_map(|c| inside(c).or_else(|| c.children.iter().take(PARTS).find_map(inside))));
            }
            // The font goes by its name in one style and by its family in another: the nearest one says it.
            let said = |x: &Node| {
                let e = x.children.iter().take(PARTS).find(|e| e.is(element))?;
                let font = || e.attr("font-name").filter(|_| k == "font-family").map(|n| self.fonts.get(n).map_or(n, |f| f));
                e.attr(k).or_else(font).map(String::from)
            };
            let mut n = self.style(family, name);
            if element.is_empty() {
                return n?.attr("parent-style-name").filter(|p| self.common.contains_key(&format!("{family}/{p}"))).map(String::from);
            }
            for _ in 0..20 {
                let Some(x) = n else { break };
                if let Some(v) = said(x) {
                    return Some(v);
                }
                n = x.attr("parent-style-name").and_then(|p| self.style(family, p));
            }
            self.shape_default.as_ref().filter(|_| family == "graphic").and_then(said)
        };
        let Some(mut r) = super::shapes::xlsx(m, &find) else {
            return self.warning("Algún dibujo de LibreOffice no se ve.");
        };
        let filled = !m.is("line") && !m.is("connector") && !m.is("measure");
        let of_style = |k: &str| m.attr("style-name").and_then(|n| find("graphic", n, "graphic-properties", k));
        if filled && of_style("fill").as_deref() == Some("bitmap") {
            let href = of_style("fill-image-name").and_then(|n| find("fill-image", &n, "", "")).filter(|_| r.xml.contains(cell_fill::PICTURE));
            match href {
                Some(href) => {
                    let said = FILLING.iter().filter_map(|k| Some((*k, of_style(k).filter(|v| v.len() < 100)?))).collect();
                    let e = |v: f64| (v.clamp(-1e7, 1e7) * 12_700.).round() as i64;
                    let area = crate::slides::model::Rect { x: 0, y: 0, w: e(r.size.0), h: e(r.size.1), rot: r.turn, fh: false, fv: false };
                    let target = self.media_target(href.trim_start_matches("./").to_string());
                    r.xml = r.xml.replacen(cell_fill::PICTURE, &format!("{FILLED}{}\"/>", self.fillings.len()), 1);
                    self.fillings.push(Filling { target, said, area });
                }
                None => self.warning("La imagen que rellena una forma no se guarda: queda un color."),
            }
        }
        self.shape_links.extend(r.links.iter().cloned());
        let sized = m.attr("end-cell-address").is_some();
        // A turned shape or a line ends where its box says, not in the cell of the file.
        let end = m.attr("end-cell-address").filter(|_| cell.is_some() && m.attr("x").is_some() && m.attr("transform").is_none()).and_then(|d| formulas::read_ref_odf(d).ok());
        let pt = |k: &str| m.attr(k).and_then(points).unwrap_or(0.).max(0.);
        let end = end.and_then(|e| Some((e.a.row?.0, e.a.col?.0, pt("end-x"), pt("end-y"))));
        let end = end.or_else(|| hidden_corner(m, "ro:end").filter(|_| r.turn != 0.));
        let text = |k: &str| m.child(k).map(|d| d.text.trim().to_string()).filter(|d| !d.is_empty());
        h.floating.push(Floating {
            cell,
            x: r.at.0,
            y: r.at.1,
            w: r.size.0,
            h: r.size.1,
            start: hidden_start(m),
            end,
            turn: (r.turn != 0. || sized && (m.is("line") || m.is("connector") || m.is("measure"))).then_some((r.turn, sized)),
            name: m.attr("name").unwrap_or("").chars().take(250).collect(),
            description: text("desc").or(text("title")).unwrap_or_default().chars().take(4_000).collect(),
            seen: Default::default(),
            effects: String::new(),
            flip: Default::default(),
            clip: None,
            joint: super::connectors::read(m, Some(&r.xml), r.line),
            link: None,
            hidden: is_hidden(m),
            content: if r.maths.is_empty() { Placed::Shape(r.xml) } else { Placed::Equation(Box::new(super::equations::Both::of(r.xml, &r.maths))) },
            z: m.num("z-index").unwrap_or(0),
        });
    }
    /// The drawing with the pictures of its shapes, whose relationships go to `dr`.
    fn filled(&self, d: &str, dr: &mut String) -> String {
        let mut o = String::with_capacity(d.len());
        let mut parts = d.split(FILLED);
        o.push_str(parts.next().unwrap_or(""));
        let mut known: HashMap<&str, (String, Option<(i64, i64)>)> = HashMap::new();
        for p in parts {
            let (n, rest) = p.split_once("\"/>").unwrap_or((p, ""));
            if let Some(f) = n.parse::<usize>().ok().and_then(|n| self.fillings.get(n)) {
                let next = known.len() + 1;
                let prop = |k: &str| f.said.iter().find(|s| s.0 == k).map(|s| s.1.clone());
                let place = known.entry(&f.target).or_insert_with(|| {
                    let Some((_, b)) = self.read_images.iter().find(|i| i.0 == f.target) else { return Default::default() };
                    let rel = format!("rIdFill{next}");
                    dr.push_str(&format!("<Relationship Id=\"{rel}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{}\"/>", f.target.rsplit('/').next().unwrap_or("")));
                    (rel, super::natural_emu(b))
                });
                if place.0.is_empty() {
                    // It is not in the file.
                    o.push_str(&format!("<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>", prop("fill-color").as_deref().and_then(color_hex).unwrap_or_else(|| "729FCF".into())));
                } else {
                    o.push_str(&cell_fill::picture_from_odf(&prop, &f.area, &place.0, place.1));
                }
            }
            o.push_str(rest);
        }
        o
    }
    /// Notes a picture of the package to be copied; returns its path in the XLSX.
    /// The same one in several places is a single file.
    fn media_target(&mut self, path: String) -> String {
        if let Some(i) = self.media_places.get(&path) {
            return self.media[*i].1.clone();
        }
        self.media_places.insert(path.clone(), self.media.len());
        let ext: String = path.split(['?', '#']).next().unwrap_or("").rsplit(['.', '/']).next().unwrap_or("").to_ascii_lowercase();
        let ext = if path.contains('.') && (1..=4).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) { ext } else { "png".into() };
        let target = format!("xl/media/imagen{}.{ext}", self.media.len() + 1);
        self.media.push((path, target.clone()));
        target
    }

    /// The kind of a chart, if it is one of those of Office 2016.
    fn modern_at(&self, m: &Floating) -> Option<&ooxml::chart::Modern> {
        if let Placed::Chart(i) = m.content { self.modern_of(i) } else { None }
    }
    fn modern_of(&self, i: usize) -> Option<&ooxml::chart::Modern> {
        match self.charts.get(i)? {
            Chart::Done(_, k) => k.as_ref(),
            Chart::Same(k) => match self.charts.get(*k)? {
                Chart::Done(_, k) => k.as_ref(),
                _ => None,
            },
            _ => None,
        }
    }
    /// The frames whose object was a formula are shapes with an equation.
    fn with_equations(&mut self, v: &mut [Floating]) {
        for m in v {
            let i = match &mut m.content {
                Placed::Chart(i) => *i,
                Placed::Group(inside) => {
                    self.with_equations(inside);
                    continue;
                }
                _ => continue,
            };
            let i = if let Some(Chart::Same(k)) = self.charts.get(i) { *k } else { i };
            if let Some(Chart::Formula(f)) = self.charts.get(i) {
                // One that was never laid out says no size.
                if m.w < 3. || m.h < 3. {
                    let (w, h) = f.natural;
                    (m.w, m.h) = (w as f64 / crate::slides::equations::POINT, h as f64 / crate::slides::equations::POINT);
                }
                match self.formulas.shape(f, [m.x, m.y, m.w, m.h], m.turn.map_or(0., |t| t.0), &mut self.read_images) {
                    Some(x) => m.content = Placed::Equation(Box::new(x)),
                    None => m.content = Placed::Chart(usize::MAX),
                }
            } else {
                m.turn = None;
            }
        }
    }
    /// The objects with what came of their charts: the ones that could not be read go, and the
    /// embedded objects are apart, also those of a group, because Excel has them outside.
    fn settled(&self, v: Vec<Floating>, controls: &mut Vec<(Floating, fc::Control)>) -> Vec<Floating> {
        let mut out = Vec::with_capacity(v.len());
        for mut m in v {
            match &mut m.content {
                Placed::Chart(i) => match self.charts.get(*i).unwrap_or(&Chart::Lost) {
                    Chart::Done(..) | Chart::Same(_) => {}
                    Chart::Image(p) => m.content = Placed::Image(p.clone()),
                    Chart::Object(o) => {
                        let c = o.control();
                        controls.push((m, c));
                        continue;
                    }
                    _ => continue,
                },
                Placed::Group(inside) => {
                    *inside = self.settled(std::mem::take(inside), controls);
                    if inside.is_empty() {
                        continue;
                    }
                }
                _ => {}
            }
            out.push(m);
        }
        out
    }
    /// Gives the connectors their way, and what they are glued to its number, which is the one that `inside` gives.
    fn connect(h: &Sheet, v: &mut [Floating]) {
        fn walk<'a>(h: &Sheet, v: &'a [Floating], next: &mut u32, out: &mut Vec<super::connectors::Placed<'a>>) {
            for m in v {
                *next += 1;
                let (left, top) = m.cell.map_or((0., 0.), |(f, c)| (Ods::column_x(h, c), Ods::row_y(h, f)));
                let line = m.joint.as_ref().is_some_and(|j| j.is_connector());
                let at = if line { [left, top, 0., 0.] } else { [left + m.x, top + m.y, m.w, m.h] };
                out.push(super::connectors::Placed { at, turn: m.turn.map_or(0., |t| t.0), flip: m.flip, joint: m.joint.as_deref(), number: *next + 1 });
                if let Placed::Group(v) = &m.content {
                    walk(h, v, next, out);
                }
            }
        }
        fn put(h: &Sheet, v: &mut [Floating], ways: &mut impl Iterator<Item = Option<super::connectors::Way>>) {
            for m in v {
                let way = ways.next().flatten();
                if let (Some(w), Placed::Shape(x)) = (way, &mut m.content) {
                    let (left, top) = m.cell.map_or((0., 0.), |(f, c)| (Ods::column_x(h, c), Ods::row_y(h, f)));
                    [m.x, m.y, m.w, m.h] = [w.at[0] - left, w.at[1] - top, w.at[2], w.at[3]];
                    *x = w.put(x, (m.x, m.y));
                    m.turn = Some((w.turn, m.turn.is_some_and(|t| t.1)));
                    m.end = None;
                }
                if let Placed::Group(v) = &mut m.content {
                    put(h, v, ways);
                }
            }
        }
        let mut all = vec![];
        walk(h, v, &mut 0, &mut all);
        let ways = super::connectors::settle(&all);
        if !ways.is_empty() {
            put(h, v, &mut ways.into_iter());
        }
    }
    /// What an anchor has inside: a picture, a chart, a shape or a group. `rel` is how its part is
    /// called in the drawing; the pictures and the charts are noted with theirs. `next`: the numbers given.
    /// In a group, a chart says where it is; on its own, its anchor does.
    fn inside(&self, m: &Floating, rel: &str, next: &mut usize, pictures: &mut Vec<(String, String)>, charts: &mut Vec<(String, usize)>, grouped: bool) -> String {
        *next += 1;
        let (id, e) = (*next, emu);
        let chart = matches!(m.content, Placed::Chart(_));
        if let Placed::Chart(i) = m.content {
            charts.push((rel.to_string(), i));
        }
        let name = if m.name.is_empty() { format!("{} {id}", match m.content { Placed::Chart(_) => ooxml::word("Gráfico"), Placed::Image(_) => ooxml::word("Imagen"), Placed::Shape(_) | Placed::Equation(_) => ooxml::word("Forma"), Placed::Group(_) => ooxml::word("Grupo") }) } else { m.name.clone() };
        let description = if m.description.is_empty() { String::new() } else { format!(" descr=\"{}\"", escaped(&m.description)) };
        let hidden = if m.hidden { " hidden=\"1\"" } else { "" };
        let who = format!("<xdr:cNvPr id=\"{}\" name=\"{}\"{description}{hidden}", id + 1, escaped(&name));
        let who = match m.link.as_deref() {
            Some((to, tip)) => {
                let tip = if tip.is_empty() { String::new() } else { format!(" tooltip=\"{}\"", escaped(tip)) };
                who + &format!("><a:hlinkClick r:id=\"{to}\"{tip}/></xdr:cNvPr>")
            }
            None => who + "/>",
        };
        if let Placed::Group(v) = &m.content {
            let inside: String = v.iter().enumerate().map(|(k, x)| self.inside(x, &format!("{rel}g{k}"), next, pictures, charts, true)).collect();
            let [x, y, w, h] = [m.x, m.y, m.w, m.h].map(e);
            return format!("<xdr:grpSp><xdr:nvGrpSpPr>{who}<xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"{x}\" y=\"{y}\"/><a:chExt cx=\"{w}\" cy=\"{h}\"/></a:xfrm></xdr:grpSpPr>{inside}</xdr:grpSp>");
        }
        let [x, y, w, t] = if grouped { [m.x, m.y, m.w, m.h].map(e) } else { [0; 4] };
        let place = format!("<a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{t}\"/>");
        if let Placed::Equation(x) = &m.content {
            pictures.extend(x.seen.clone().map(|p| (rel.to_string(), p)));
            x.xml(&who, rel)
        } else if let Placed::Shape(x) = &m.content {
            x.replacen("{who}", &who, 1)
        } else if let Some(k) = self.modern_at(m) {
            let space = ooxml::chart::modern::NAMESPACE;
            let f = format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr>{who}<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm>{place}</xdr:xfrm><a:graphic><a:graphicData uri=\"{space}\"><cx:chart xmlns:cx=\"{space}\" r:id=\"{rel}\"/></a:graphicData></a:graphic></xdr:graphicFrame>");
            let both = ooxml::chart::modern::alternate(k, "xdr", &f, (e(m.w), e(m.h)));
            if grouped { both.replacen("<a:off x=\"0\" y=\"0\"/>", &format!("<a:off x=\"{x}\" y=\"{y}\"/>"), 1) } else { both }
        } else if chart {
            format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr>{who}<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm>{place}</xdr:xfrm><a:graphic><a:graphicData uri=\"{0}\"><c:chart xmlns:c=\"{0}\" r:id=\"{rel}\"/></a:graphicData></a:graphic></xdr:graphicFrame>", crate::chart::NAMESPACE)
        } else {
            if let Placed::Image(p) = &m.content {
                pictures.push((rel.to_string(), p.clone()));
            }
            let natural = m.clip.as_ref().and_then(|c| Some((c, pictures.last()?.1.as_str()))).and_then(|(c, p)| Some((c, super::natural(&self.read_images.iter().find(|i| i.0 == p)?.1)?)));
            let crop = natural.and_then(|(c, n)| crate::text::clip_of(c, n)).unwrap_or_default();
            let v = crop.map(|v| (v * 100_000.).round() as i64);
            let mut turn = m.turn.map_or(String::new(), |t| format!(" rot=\"{}\"", (t.0 * 60_000.).round() as i64));
            for (k, on) in [("flipH", m.flip.0), ("flipV", m.flip.1)] {
                turn += &if on { format!(" {k}=\"1\"") } else { String::new() };
            }
            let cut = if v == [0; 4] { String::new() } else { format!("<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v[0], v[1], v[2], v[3]) };
            format!("<xdr:pic><xdr:nvPicPr>{who}<xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{rel}\">{}</a:blip>{cut}<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm{turn}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{}</xdr:spPr></xdr:pic>", m.seen.xml(), e(m.x), e(m.y), e(m.w), e(m.h), m.effects)
        }
    }

    /// Anchor of a picture or a chart, with its content in between.
    fn anchor(h: &Sheet, m: &Floating, body: &str) -> String {
        // From a point relative to a cell to the cell it falls in.
        let from = m.cell.map(|(f, c)| {
            let (left, top) = (Self::column_x(h, c), Self::row_y(h, f));
            if let Some(own) = Self::own_start(h, m, (left + m.x, top + m.y)) {
                return own;
            }
            let (c, x) = if m.x >= 0. && m.x <= Self::column_x(h, c + 1) - left { (c, m.x) } else { Self::column_at(h, left + m.x) };
            let (f, y) = if m.y >= 0. && m.y <= Self::row_y(h, f + 1) - top { (f, m.y) } else { Self::row_at(h, top + m.y) };
            (f, c, x, y)
        });
        let e = emu;
        let point = |tag: &str, (f, c, x, y): (u32, u32, f64, f64)| {
            format!("<xdr:{tag}><xdr:col>{c}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{f}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:{tag}>", e(x), e(y))
        };
        if let Some((turn, sized)) = m.turn {
            // One that is in the sheet and not in a cell may begin out of it, when it stands up.
            let (f, c) = m.cell.unwrap_or((0, 0));
            // As Excel says it: on its side, the box is that of the shape turned a quarter.
            let (mut x, mut y, mut w, mut t) = (Self::column_x(h, c) + m.x, Self::row_y(h, f) + m.y, m.w, m.h);
            if ooxml::on_its_side(turn) {
                (x, y, w, t) = (x + (w - t) / 2., y + (t - w) / 2., t, w);
            }
            let at = |x: f64, y: f64| {
                let ((c, x), (f, y)) = (Self::column_at(h, x), Self::row_at(h, y));
                (f, c, x, y)
            };
            let hold = if m.cell.is_none() { " editAs=\"absolute\"" } else if sized { "" } else { " editAs=\"oneCell\"" };
            // Its own box, that of before turning it, from the corner of the sheet and not of the cell.
            let (left, top) = (Self::column_x(h, c) + m.x, Self::row_y(h, f) + m.y);
            let place = |body: &str| {
                let off = body.find("<a:off ").and_then(|k| Some((k, k + body[k..].find("/>")? + 2)));
                off.map_or(body.into(), |(a, b)| format!("{}<a:off x=\"{}\" y=\"{}\"/>{}", &body[..a], e(left), e(top), &body[b..]))
            };
            // One with equations is there twice.
            let body = match body.split_once("<mc:Fallback>").filter(|_| matches!(m.content, Placed::Equation(_))) {
                Some((a, b)) => place(a) + "<mc:Fallback>" + &place(b),
                None => place(body),
            };
            // Over hidden cells it goes on being there, with nothing to see, until they are shown.
            if let (Some(a), Some(b), true) = (m.start, m.end, turn != 0.) {
                let far = |p: (u32, u32, f64, f64)| (Self::column_x(h, p.1) + p.2.min(Self::column_x(h, p.1 + 1) - Self::column_x(h, p.1)), Self::row_y(h, p.0) + p.3.min(Self::row_y(h, p.0 + 1) - Self::row_y(h, p.0)));
                let (p, q) = (far(a), far(b));
                if b.0 >= a.0 && b.1 >= a.1 && (q.0 - p.0 <= 1. || q.1 - p.1 <= 1.) {
                    return format!("<xdr:twoCellAnchor>{}{}{body}<xdr:clientData/></xdr:twoCellAnchor>", point("from", a), point("to", b));
                }
            }
            return format!("<xdr:twoCellAnchor{hold}>{}{}{body}<xdr:clientData/></xdr:twoCellAnchor>", point("from", at(x, y)), point("to", at(x + w, y + t)));
        }
        // Over hidden rows or columns it would begin after where it ends: it is left where it says.
        let from = match (from, m.end, m.cell) {
            (Some(a), Some(b), Some((f, c))) if (b.0 < a.0 || b.1 < a.1) && b.0 >= f && b.1 >= c => Some((f, c, m.x.max(0.), m.y.max(0.))),
            _ => from,
        };
        let (open, close) = match (from, m.end.filter(|e| from.is_some_and(|f| (e.0, e.1) >= (f.0, 0) && e.1 >= f.1))) {
            (Some(a), Some(b)) => (format!("<xdr:twoCellAnchor>{}{}", point("from", a), point("to", b)), "</xdr:twoCellAnchor>"),
            (Some(a), None) => (format!("<xdr:oneCellAnchor>{}<xdr:ext cx=\"{}\" cy=\"{}\"/>", point("from", a), e(m.w), e(m.h)), "</xdr:oneCellAnchor>"),
            _ => (format!("<xdr:absoluteAnchor><xdr:pos x=\"{}\" y=\"{}\"/><xdr:ext cx=\"{}\" cy=\"{}\"/>", e(m.x.max(0.)), e(m.y.max(0.)), e(m.w), e(m.h)), "</xdr:absoluteAnchor>"),
        };
        format!("{open}{body}<xdr:clientData/>{close}")
    }

    /// The hidden cell where something says that it begins, if that is where it is.
    fn own_start(h: &Sheet, m: &Floating, at: (f64, f64)) -> Option<(u32, u32, f64, f64)> {
        let (f, c, x, y) = m.start?;
        let (left, top) = (Self::column_x(h, c), Self::row_y(h, f));
        let place = (left + x.min(Self::column_x(h, c + 1) - left), top + y.min(Self::row_y(h, f + 1) - top));
        ((place.0 - at.0).abs() < 0.2 && (place.1 - at.1).abs() < 0.2).then_some((f, c, x, y))
    }

    fn column_x(h: &Sheet, c: u32) -> f64 {
        let def = DEFAULT_WIDTH;
        let mut x = 0.;
        let mut done = 0;
        for col in &h.cols {
            if col.begin >= c {
                break;
            }
            let end = col.end.min(c);
            let w = if col.hidden { 0. } else { col.width.unwrap_or(def) };
            x += (end - col.begin) as f64 * w;
            done = end;
        }
        x + (c - done.min(c)) as f64 * def
    }
    /// Column at that distance from the left, and the rest.
    fn column_at(h: &Sheet, x: f64) -> (u32, f64) {
        let default = DEFAULT_WIDTH;
        let (mut left, mut c) = (0., 0u32);
        let x = x.clamp(0., 1e9);
        for col in &h.cols {
            let w = if col.hidden { 0. } else { col.width.unwrap_or(default) };
            let n = (col.end - col.begin) as f64;
            if x < left + w * n {
                let k = ((x - left) / w).floor();
                return (col.begin + k as u32, x - left - k * w);
            }
            left += w * n;
            c = col.end;
        }
        let k = ((x - left) / default).floor().clamp(0., MAX_COLS.saturating_sub(c + 1) as f64);
        (c + k as u32, (x - left - k * default).max(0.))
    }
    /// Row at that distance from the top, and the rest.
    fn row_at(h: &Sheet, y: f64) -> (u32, f64) {
        let y = y.clamp(0., 1e9);
        let i = h.heights.partition_point(|a| a.1 <= y);
        let (f, top, height) = h.heights.get(i.wrapping_sub(1)).copied().unwrap_or((0, 0., DEFAULT_HEIGHT));
        let k = if height > 0. { ((y - top) / height).floor().clamp(0., MAX_ROWS.saturating_sub(f + 1) as f64) } else { 0. };
        (f + k as u32, y - top - k * height)
    }

    /// Top of a row, in points. `heights` has where each run of equal rows starts.
    fn row_y(h: &Sheet, f: u32) -> f64 {
        let i = h.heights.partition_point(|a| a.0 <= f);
        h.heights.get(i.wrapping_sub(1)).map_or(f as f64 * DEFAULT_HEIGHT, |a| a.1 + (f - a.0) as f64 * a.2)
    }

    fn names(&mut self, t: &Node, sheet: Option<usize>) {
        for n in &t.children {
            let Some(name) = n.attr("name") else { continue };
            if name.starts_with("Excel_BuiltIn_") || name.starts_with("__Anonymous") {
                continue;
            }
            let own = n.attr("ro:structured").and_then(|f| self.structured(f));
            let f = match &*n.name {
                _ if own.is_some() => own.map(Ok),
                "named-range" => n.attr("cell-range-address").map(|d| {
                    let v: Result<Vec<String>, String> = formulas::addresses(d).into_iter().map(formulas::address_to_excel).collect();
                    v.map(|v| v.join(","))
                }),
                "named-expression" => n.attr("expression").map(|e| {
                    let e = if e.contains(":=") || e.starts_with('=') { e.to_string() } else { format!("of:={e}") };
                    formulas::to_excel_with(&e, &mut |r| self.books.reference(r))
                }),
                _ => None,
            };
            match f {
                Some(Ok(f)) => {
                    let mut more = n.attr("comment").map(|c| format!(" comment=\"{}\"", escaped(c))).unwrap_or_default();
                    if n.attr("hidden") == Some("true") || n.attr("range-usable-as") == Some("hidden") {
                        more.push_str(" hidden=\"1\"");
                    }
                    let uses = usable(n.attr("range-usable-as").unwrap_or(""));
                    if !uses.is_empty() {
                        more.push_str(&format!(" ro:usable=\"{uses}\""));
                    }
                    more.push_str(&excel_kept::of_name(n));
                    self.names.push((name.into(), sheet, f, more))
                }
                _ => self.warning("Algún rango con nombre no se pudo traducir."),
            }
        }
    }

    /// Translates the chart objects. The rest of the package is already read.
    fn read_charts(&mut self, mut q: Option<&mut ooxml::Package>) {
        let mut budget = crate::chart::Budget::default();
        let mut objects = crate::objects::Objects::default();
        let mut seen: HashMap<String, Option<(usize, Arc<Vec<u8>>)>> = HashMap::new();
        // A small file may show one big chart in hundreds of frames: it is there once.
        let mut done: HashMap<String, usize> = HashMap::new();
        for i in 0..self.charts.len() {
            if let Chart::Pending(p, _) = &self.charts[i] {
                if let Some(k) = done.get(p) {
                    self.charts[i] = Chart::Same(*k);
                    continue;
                }
            }
            let (mut path, mut was) = (None, None);
            let (node, picture) = match std::mem::replace(&mut self.charts[i], Chart::Lost) {
                Chart::Inline(n) => (Some(n), None),
                Chart::Pending(p, picture) => {
                    let (n, how) = q.as_mut().and_then(|q| budget.object(q, &p)).unzip();
                    was = how.flatten();
                    path = Some(p);
                    (n, picture)
                }
                other => {
                    self.charts[i] = other;
                    continue;
                }
            };
            if let Some(m) = node.as_ref().filter(|n| n.is("math")) {
                let own = path.as_ref().and_then(|p| q.as_mut()?.part(&format!("{}/settings.xml", p.trim_end_matches('/'))).ok());
                if let Some(f) = self.formulas.read(m, own) {
                    self.charts[i] = Chart::Formula(Box::new(f));
                    done.extend(path.map(|p| (p, i)));
                    continue;
                }
            }
            if let Some(mut part) = node.as_ref().and_then(|n| budget.to_ooxml(n, crate::chart::Data::Sheets(""))) {
                // The part is read again: the two of a big one do not have to be in memory.
                drop(node);
                if let Some(w) = was {
                    crate::chart::keep(&mut part.xml, &w, crate::chart::Data::Sheets(""));
                }
                let kind = crate::chart::modern(&part.xml);
                self.charts[i] = Chart::Done(part.xml, kind);
                done.extend(path.map(|p| (p, i)));
                continue;
            }
            // One that is not read, also a chart, goes as it is: saving does not lose it.
            let chart = node.as_ref().is_some_and(crate::chart::is_chart);
            drop(node);
            if let (Some(p), Some(q)) = (&path, q.as_mut()) {
                if let Some(object) = objects.at(p, &mut |n| q.part(n).ok()) {
                    let seen = picture.and_then(|p| {
                        let n = seen.len();
                        let read = || q.part(&p).ok().filter(|b| super::objects::extension(b).is_some()).map(|b| (n, Arc::new(b)));
                        seen.entry(p.clone()).or_insert_with(read).clone()
                    });
                    self.charts[i] = Chart::Object(Box::new(super::objects::Inside { object, seen, picture: String::new() }));
                    if budget.missed() {
                        self.warning(crate::chart::TOO_MANY);
                    } else if chart {
                        self.warning("Algún gráfico es de un tipo que no se puede mostrar.");
                    }
                    continue;
                }
            }
            crate::outside::object(path.as_deref());
            // LibreOffice's own metafiles cannot be shown.
            let shown = picture.filter(|p| q.as_mut().is_some_and(|q| q.part(p).is_ok_and(|b| crate::text::extension(&b).is_some())));
            if let Some(p) = shown {
                self.charts[i] = Chart::Image(self.media_target(p));
            }
            self.warning(if budget.missed() { crate::chart::TOO_MANY } else if chart { "Algún gráfico es de un tipo que no se puede mostrar." } else { "Algunos objetos incrustados no se ven." });
        }
    }

    fn read_images_from(&mut self, mut q: Option<&mut ooxml::Package>) {
        let media = std::mem::take(&mut self.media);
        for (from, a) in &media {
            match q.as_mut().and_then(|q| q.part(from).ok()) {
                Some(b) => self.read_images.push((a.clone(), b)),
                None => match crate::outside::of_odf(from) {
                    Some(s) => self.read_images.push((a.clone(), s.1)),
                    None => self.warning("Falta alguna imagen dentro del archivo."),
                },
            }
        }
        self.media = media;
    }
}

// Images already read go separately so the earlier fields are not touched.
impl Ods {
    /// The Excel tables and the filters of the sheets, from the database ranges.
    /// A range that is not a table nor has filter buttons goes as a name, that the formulas may use.
    fn plain_range(&mut self, names: &mut crate::names::Names, kept: &str, name: Option<&str>, h: usize, (f0, c0, f1, c1): (u32, u32, u32, u32)) {
        // One without a name, or with that of something else, is not seen.
        let own = name.filter(|n| super::tables::valid_name(n)).unwrap_or("_ro.database");
        let free = names.free(own.into(), |k| format!("_ro.database.{k}"));
        let hidden = if free == own && name == Some(own) { "" } else { " hidden=\"1\"" };
        let sheet = self.sheets[h].name.replace('\'', "''");
        let at = |f, c| {
            let mut k = String::new();
            cell(&mut k, f, c);
            let letters = k.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            format!("${}${}", &k[..letters], &k[letters..])
        };
        self.names.push((free, None, format!("'{sheet}'!{}:{}", at(f0, c0), at(f1, c1)), format!("{hidden} ro:database=\"{}\"", escaped(kept))));
    }

    fn database_ranges(&mut self) {
        if self.bases.iter().any(|b| b.attr("display-filter-buttons") == Some("true") && b.child("subtotal-rules").is_some()) {
            self.warning("Los subtotales automáticos de un rango con botones de filtro no se guardan: quedan sus resultados.");
        }
        let outside = |b: &&Node| b.attr("display-filter-buttons") == Some("true") && b.children.iter().any(|x| x.name.starts_with("database-source") || x.attr("condition-source").is_some_and(|v| v == "cell-range"));
        if self.bases.iter().any(|b| outside(&b)) {
            self.warning("Un rango con botones de filtro que venía de una base de datos o tomaba sus condiciones de otras celdas se queda solo con sus datos.");
        }
        let mut columns_left = super::tables_kept::MAX_COLUMNS;
        // What the conditions that Excel does not have may take in the book.
        let (mut filters_left, mut cut) = (16 << 20, false);
        let shared = super::tables::by_number(&self.sst.mapping);
        let mut starts = std::collections::HashMap::new();
        let mut on: Vec<(usize, u32, u32)> = vec![];
        let bases = std::mem::take(&mut self.bases);
        let (mut plain, mut plain_left) = (vec![], 1 << 20);
        for b in &bases {
            let Some(r) = b.attr("target-range-address").and_then(|d| formulas::read_ref_odf(d).ok()) else { continue };
            let buttons = b.attr("display-filter-buttons") == Some("true");
            let footer = b.attr("contains-footer") == Some("true");
            let kept = super::tables_kept::Kept::read(b, &self.own_tables.names);
            let name = b.attr("name").filter(|n| super::tables::well_written(n) && !n.starts_with("__Anonymous") && !n.starts_with("Excel_BuiltIn"));
            let only_a_name = !buttons && !(name.is_some() && (footer || kept.look.is_some()));
            let Some(h) = r.sheet.as_ref().and_then(|n| self.sheets.iter().position(|h| &h.name == n)) else { continue };
            let (Some((c0, _)), Some((f0, _))) = (r.a.col, r.a.row) else { continue };
            let p = r.b.unwrap_or(r.a);
            let (Some((c1, _)), Some((f1, _))) = (p.col, p.row) else { continue };
            let (f0, f1, c0, c1) = (f0.min(f1), f0.max(f1), c0.min(c1), c0.max(c1));
            if only_a_name {
                if name.is_none() && b.children.is_empty() {
                    continue;
                }
                match super::tables_kept::plain_range(b, c1 - c0 + 1).filter(|k| k.len() <= plain_left) {
                    Some(k) => {
                        plain_left -= k.len();
                        plain.push((k, name, h, (f0, c0, f1, c1)));
                    }
                    None => cut = true,
                }
                continue;
            }
            if b.child("filter").is_some() && on.len() < 1000 {
                on.push((h, f0, f1));
            }
            let fits = (c1 - c0) < columns_left;
            if let Some(name) = name.filter(|_| fits && self.sheets[h].tables.len() < 1000) {
                // A table made as one goes on as it came. A range called as a cell takes the name Excel gives those.
                let mut name = name.to_string();
                if kept.look.is_none() && !super::tables::valid_name(&name) {
                    name.insert(0, '_');
                    while bases.iter().any(|b| b.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(&name))) {
                        name.insert(0, '_');
                    }
                }
                columns_left -= c1 - c0 + 1;
                let end = if footer && f1 > f0 { f1 - 1 } else { f1 };
                let (criteria, any) = b.child("filter").map(|f| filter_xml(f, (f0, c0, end, c1), &mut |c| self.x.filter_dxf(c), &mut filters_left)).unwrap_or_else(|| Some(Default::default())).unwrap_or_else(|| { cut = true; Default::default() });
                let criteria = own_filter(&kept.filter, (f0, c0, end, c1)).unwrap_or(criteria);
                let header = b.attr("contains-header") != Some("false");
                let names = if header {
                    let d = &self.sheets[h].data;
                    // A few tables look for their row; many, in a list made once.
                    let at = if self.sheets[h].tables.len() < 8 { super::tables::row_start(d, f0) } else { starts.entry(h).or_insert_with(|| super::tables::row_starts(d)).get(&f0).copied() };
                    match self.sheets[h].copy_of_row(f0) {
                        Some(row) => super::tables::row_texts(&row, Some(0), c0, c1, &shared),
                        None => super::tables::row_texts(d, at, c0, c1, &shared),
                    }
                } else {
                    vec![]
                };
                let t = super::tables::part(&name, (f0, c0, f1, c1), header, footer, buttons.then_some((criteria.as_str(), any.as_str())), &names, &kept, self.structured);
                if self.structured {
                    self.tables_named.extend(kept.formulas().filter_map(super::tables_kept::named).flatten().map(str::to_lowercase));
                }
                self.table_names.insert(name.to_lowercase());
                self.sheets[h].tables.push(t);
                continue;
            }
            if self.sheets[h].filter.is_some() {
                continue;
            }
            let (criteria, any) = b.child("filter").map(|f| filter_xml(f, (f0, c0, f1, c1), &mut |c| self.x.filter_dxf(c), &mut filters_left)).unwrap_or_else(|| Some(Default::default())).unwrap_or_else(|| { cut = true; Default::default() });
            if !any.is_empty() {
                let list = &mut self.sheets[h].sparklines;
                let inside = list.strip_suffix("</extLst>").unwrap_or("<extLst>");
                *list = format!("{inside}{any}</extLst>");
            }
            let criteria = own_filter(&kept.filter, (f0, c0, f1, c1)).unwrap_or(criteria);
            self.sheets[h].filter = Some((f0, c0, f1, c1, criteria));
        }
        drop(shared);
        let mut names = crate::names::Names::new(self.names.iter().map(|n| &n.0).chain(&self.table_names));
        for (kept, name, h, r) in plain {
            self.plain_range(&mut names, &kept, name, h, r);
        }
        // Hidden by a filter without buttons, as the advanced one.
        for (i, h) in self.sheets.iter_mut().enumerate().filter(|(_, h)| h.filter.is_none()) {
            let mut rows = h.filtered.iter().filter(|r| !on.iter().any(|x| x.0 == i && r.0 > x.1 && r.1 <= x.2 + 1));
            if let Some(first) = rows.next().filter(|r| r.0 > 0) {
                let last = rows.last().unwrap_or(first).1 - 1;
                h.advanced = Some((first.0 - 1, 0, last, h.used.map_or(0, |u| u.1)));
            }
        }
        if cut {
            self.warning(super::TOO_MANY_CONDITIONS);
        }
    }
    /// A formula that names tables, if it can be one.
    fn structured(&mut self, f: &str) -> Option<String> {
        if f.is_empty() || !self.structured {
            return None;
        }
        self.tables_named.extend(super::tables_kept::named(f)?.into_iter().map(str::to_lowercase));
        Some(f.to_string())
    }

    #[allow(clippy::too_many_lines)]
    /// `to_read`: big sheets are not compressed.
    fn finalize(mut self, to_read: bool) -> ConvResult {
        if self.sheets.is_empty() {
            return Err("La hoja de cálculo no tiene ninguna hoja.".into());
        }
        if self.x.xfs.is_empty() {
            self.xf("Default");
        }
        let active = self.active.as_ref().and_then(|a| self.sheets.iter().position(|h| &h.name == a)).unwrap_or(0);
        let active = if self.sheets[active].hidden { self.sheets.iter().position(|h| !h.hidden).unwrap_or(0) } else { active };
        if self.sheets.iter().all(|h| h.hidden) {
            self.sheets[0].hidden = false;
        }
        // The copies of a row take nothing once compressed.
        let to_read = to_read && LOOSE.end > self.sheets.iter().map(|h| h.data.len()).sum();
        let loose = |h: &Sheet| to_read && h.repeats.is_empty() && h.data.len() >= LOOSE.start;
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(self.sheets.iter().map(|h| if loose(h) { h.data.len() } else { h.data.len() / 4 }).sum::<usize>() + (1 << 16))));
        let fast = fast();
        let saved = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let bad = |e: &dyn std::fmt::Display| format!("No se pudo crear el libro: {e}");
        let set = |z: &mut zip::ZipWriter<Cursor<Vec<u8>>>, n: &str, b: &[u8], compress: bool| -> Result<(), String> {
            z.start_file(n, if compress { fast } else { saved }).map_err(|e| bad(&e))?;
            z.write_all(b).map_err(|e| bad(&e))
        };
        const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
        const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        const P: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
        const T: &str = "application/vnd.openxmlformats-officedocument";

        let mut kinds = format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"vml\" ContentType=\"{T}.vmlDrawing\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"svg\" ContentType=\"image/svg+xml\"/><Default Extension=\"bmp\" ContentType=\"image/bmp\"/><Default Extension=\"wmf\" ContentType=\"image/x-wmf\"/><Default Extension=\"emf\" ContentType=\"image/x-emf\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{T}.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{T}.spreadsheetml.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"{T}.spreadsheetml.sharedStrings+xml\"/>");
        let mut workbook_rels = format!("{X}<Relationships xmlns=\"{P}\">");
        let mut sheets_xml = String::new();
        let mut names_xml = String::new();
        let pivots = self.pivot_parts();
        let mut drawings = 0;
        let mut tables = 0;
        let mut notes = 0;
        // The part of each chart, by its place in `self.charts`.
        let (mut charts, mut chart_parts) = (0usize, HashMap::<usize, usize>::new());
        let mut embedded = HashMap::new();
        let mut object_pictures = super::objects::Pictures::default();
        let sheets = std::mem::take(&mut self.sheets);
        let sheet_names: Vec<String> = sheets.iter().map(|h| h.name.clone()).collect();
        let mut sources = super::sources::In::default();
        if sheets.iter().any(|h| !h.sources.is_empty()) {
            self.names.iter().for_each(|n| sources.name(&n.0, n.1, &n.2));
        }
        for (i, mut h) in sheets.into_iter().enumerate() {
            let k = i + 1;
            kinds.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"{T}.spreadsheetml.worksheet+xml\"/>"));
            workbook_rels.push_str(&format!("<Relationship Id=\"rId{k}\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>"));
            sheets_xml.push_str(&format!("<sheet name=\"{}\" sheetId=\"{k}\"{} r:id=\"rId{k}\"/>", escaped(&h.name), match (h.hidden, h.buried) { (false, _) => "", (_, false) => " state=\"hidden\"", _ => " state=\"veryHidden\"" }));
            let sheet_ref = |r: &str| format!("{}!{r}", formulas::Ref { sheet: Some(h.name.clone()), sheet2: None, a: formulas::Point { col: None, row: None }, b: None }.excel().trim_end_matches('!'));
            let of_sheet = sheet_ref("");
            // Print range and print titles.
            let areas: Vec<String> = h
                .areas
                .iter()
                .filter_map(|z| formulas::read_ref_odf(z).ok())
                .map(|mut r| {
                    r.sheet = Some(h.name.clone());
                    r.sheet2 = None;
                    let fixed_layout = |p: &mut formulas::Point| {
                        p.col = p.col.map(|c| (c.0, true));
                        p.row = p.row.map(|f| (f.0, true));
                    };
                    fixed_layout(&mut r.a);
                    if let Some(b) = &mut r.b {
                        fixed_layout(b);
                    }
                    r.excel()
                })
                .collect();
            if !areas.is_empty() {
                names_xml.push_str(&format!("<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{i}\">{}</definedName>", escaped(&areas.join(","))));
            }
            let mut titles = vec![];
            if let Some((a, b)) = h.header.0 {
                titles.push(sheet_ref(&format!("${}:${}", a + 1, b + 1)));
            }
            if let Some((a, b)) = h.header.1 {
                titles.push(sheet_ref(&format!("${}:${}", col_letters(a), col_letters(b))));
            }
            if !titles.is_empty() {
                names_xml.push_str(&format!("<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">{}</definedName>", escaped(&titles.join(","))));
            }
            if let Some((f0, c0, f1, c1)) = h.filter.as_ref().map(|r| (r.0, r.1, r.2, r.3)).or(h.advanced) {
                let mut r = String::new();
                cell(&mut r, f0, c0);
                r.push(':');
                cell(&mut r, f1, c1);
                let abs = r.split(':').map(|x| {
                    let l = x.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
                    format!("${}${}", &x[..l], &x[l..])
                });
                let abs: Vec<String> = abs.collect();
                names_xml.push_str(&format!("<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{i}\" hidden=\"1\">{}</definedName>", escaped(&sheet_ref(&abs.join(":")))));
            }
            let mut rels = String::new();
            let mut nrel = 0;
            let mut xml = self.sheet_head(&h, i == active);
            let (views, own) = self.custom_views.sheet(i, &h.name);
            names_xml.push_str(&own);
            let queue = self.sheet_tail(&h, &views, &mut rels, &mut nrel);
            let mut extra = String::new();
            self.with_equations(&mut h.floating);
            let mut floating = self.settled(std::mem::take(&mut h.floating), &mut h.controls);
            floating.light_sort_by_key(|m| m.z);
            Self::connect(&h, &mut floating);
            if !floating.is_empty() {
                drawings += 1;
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/drawing\" Target=\"../drawings/drawing{drawings}.xml\"/>"));
                extra.push_str(&format!("<drawing r:id=\"rId{nrel}\"/>"));
                kinds.push_str(&format!("<Override PartName=\"/xl/drawings/drawing{drawings}.xml\" ContentType=\"{T}.drawing+xml\"/>"));
                let mut d = format!("{X}<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{R}\">");
                let mut dr = format!("{X}<Relationships xmlns=\"{P}\">");
                let (mut next, mut pictures, mut inner) = (0, vec![], vec![]);
                for (j, m) in floating.iter().enumerate() {
                    let rel = format!("rId{}", j + 1);
                    let body = self.inside(m, &rel, &mut next, &mut pictures, &mut inner, false);
                    d.push_str(&Self::anchor(&h, m, &body));
                    for (rel, i) in inner.drain(..) {
                        let modern = self.modern_of(i).is_some();
                        let i = if let Chart::Same(k) = &self.charts[i] { *k } else { i };
                        let new = !chart_parts.contains_key(&i);
                        charts += new as usize;
                        let number = *chart_parts.entry(i).or_insert(charts);
                        let (part, content, kind) = match modern {
                            true => (format!("chartEx{number}"), ooxml::chart::modern::CONTENT_TYPE, ooxml::chart::modern::RELATIONSHIP.to_string()),
                            false => (format!("chart{number}"), crate::chart::CONTENT_TYPE, format!("{R}/chart")),
                        };
                        if let (true, Chart::Done(x, _)) = (new, &mut self.charts[i]) {
                            // It is there only once: without it there is room for the next ones.
                            set(&mut z, &format!("xl/charts/{part}.xml"), std::mem::take(x).as_bytes(), true)?;
                            kinds.push_str(&format!("<Override PartName=\"/xl/charts/{part}.xml\" ContentType=\"{content}\"/>"));
                        }
                        dr.push_str(&format!("<Relationship Id=\"{rel}\" Type=\"{kind}\" Target=\"../charts/{part}.xml\"/>"));
                    }
                }
                for (rel, p) in pictures {
                    dr.push_str(&format!("<Relationship Id=\"{rel}\" Type=\"{R}/image\" Target=\"../media/{}\"/>", p.rsplit('/').next().unwrap_or("")));
                }
                let mut d = self.filled(&d, &mut dr);
                // Each link of the texts, once.
                let mut linked = HashSet::new();
                for id in d.split("<a:hlinkClick r:id=\"").skip(1).filter_map(|s| s.split('"').next()) {
                    if let Some(to) = self.shape_links.get(id).filter(|_| linked.insert(id)) {
                        dr.push_str(&format!("<Relationship Id=\"{id}\" Type=\"{R}/hyperlink\" Target=\"{}\"{}/>", escaped(to), if to.starts_with('#') { "" } else { " TargetMode=\"External\"" }));
                    }
                }
                d.push_str("</xdr:wsDr>");
                dr.push_str("</Relationships>");
                set(&mut z, &format!("xl/drawings/drawing{drawings}.xml"), d.as_bytes(), true)?;
                set(&mut z, &format!("xl/drawings/_rels/drawing{drawings}.xml.rels"), dr.as_bytes(), true)?;
            }
            let (mut controls, mut objects, mut lines) = (vec![], vec![], vec![]);
            for (c, size, i) in Self::placed_controls(&mut h) {
                match i.map(|i| std::mem::replace(&mut self.charts[i], Chart::Lost)) {
                    None if c.signature.is_some() => lines.push((c, size)),
                    None => controls.push(c),
                    Some(Chart::Object(mut o)) => {
                        let (name, new) = object_pictures.of(&o, size);
                        self.read_images.extend(new.map(|b| (name.clone(), b)));
                        o.picture = name;
                        objects.push((c, size, *o));
                    }
                    Some(_) => {}
                }
            }
            let mut said = Default::default();
            if !h.comments.is_empty() || !controls.is_empty() || !objects.is_empty() || !lines.is_empty() {
                notes += 1;
                if !h.threads.is_empty() {
                    let mut people = std::mem::take(&mut self.people);
                    let (x, mut authors) = people.part(&h.threads, |t| self.escape_x(t));
                    self.people = people;
                    for c in &mut h.comments {
                        c.2 = authors.remove(&(c.0, c.1)).unwrap_or(std::mem::take(&mut c.2));
                    }
                    nrel += 1;
                    rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"http://schemas.microsoft.com/office/2017/10/relationships/threadedComment\" Target=\"../threadedComments/threadedComment{notes}.xml\"/>"));
                    kinds.push_str(&format!("<Override PartName=\"/xl/threadedComments/threadedComment{notes}.xml\" ContentType=\"application/vnd.ms-excel.threadedcomments+xml\"/>"));
                    set(&mut z, &format!("xl/threadedComments/threadedComment{notes}.xml"), x.as_bytes(), true)?;
                }
                let (c, mut v) = comments_xml(&h, |t| self.escape_x(t));
                if !controls.is_empty() || !objects.is_empty() || !lines.is_empty() {
                    v.truncate(v.len() - "</xml>".len());
                    v.push_str(&super::controls::vml(&controls, 1025 + h.comments.len()));
                    // Its relationships go after the three there may be before.
                    said = super::objects::said(&objects, 1025 + h.comments.len() + controls.len(), nrel + 4, &mut embedded);
                    nrel += 3 + 2 * objects.len();
                    v.push_str(&said.shapes);
                    if !lines.is_empty() && objects.is_empty() {
                        v.push_str(ooxml::sheet_objects::SHAPE_TYPE);
                    }
                    for (n, (c, size)) in lines.iter().enumerate() {
                        let (number, rel) = (1025 + h.comments.len() + controls.len() + objects.len() + n, objects.len() + n + 1);
                        let Some(p) = &c.picture else { continue };
                        let name = self.signature_parts.entry(Arc::as_ptr(p)).or_insert_with(|| {
                            let name = format!("xl/media/signature{}.emf", self.read_images.len() + 1);
                            self.read_images.push((name.clone(), p.to_vec()));
                            name
                        });
                        said.shape_rels.push_str(&format!("<Relationship Id=\"rId{rel}\" Type=\"{R}/image\" Target=\"../{}\"/>", &name[3..]));
                        v.push_str(&ooxml::sheet_objects::signature_shape(c, &format!("_x0000_s{number}"), &format!("rId{rel}"), *size, number));
                    }
                    v.push_str("</xml>");
                }
                if !h.comments.is_empty() {
                    nrel += 1;
                    rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/comments\" Target=\"../comments{notes}.xml\"/>"));
                    kinds.push_str(&format!("<Override PartName=\"/xl/comments{notes}.xml\" ContentType=\"{T}.spreadsheetml.comments+xml\"/>"));
                    set(&mut z, &format!("xl/comments{notes}.xml"), c.as_bytes(), true)?;
                }
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/vmlDrawing\" Target=\"../drawings/vmlDrawing{notes}.vml\"/>"));
                extra.push_str(&format!("<legacyDrawing r:id=\"rId{nrel}\"/>"));
                set(&mut z, &format!("xl/drawings/vmlDrawing{notes}.vml"), v.as_bytes(), true)?;
                if !said.shape_rels.is_empty() {
                    rels.push_str(&said.rels);
                    set(&mut z, &format!("xl/drawings/_rels/vmlDrawing{notes}.vml.rels"), format!("{X}<Relationships xmlns=\"{P}\">{}</Relationships>", said.shape_rels).as_bytes(), true)?;
                    for (name, b, kind) in std::mem::take(&mut said.parts) {
                        kinds.push_str(&format!("<Override PartName=\"/{name}\" ContentType=\"{kind}\"/>"));
                        // The documents are compressed already.
                        set(&mut z, &name, &b, !b.starts_with(b"PK"))?;
                    }
                }
            }
            if let Some(p) = self.page(&h).filter(|p| p.logos.iter().any(Option::is_some) && p.header_footer.contains("&amp;G")) {
                nrel += 1;
                let (v, r) = super::logos::vml(&p.logos, &p.header_footer);
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/vmlDrawing\" Target=\"../drawings/vmlDrawingHF{k}.vml\"/>"));
                extra.push_str(&format!("<legacyDrawingHF r:id=\"rId{nrel}\"/>"));
                set(&mut z, &format!("xl/drawings/vmlDrawingHF{k}.vml"), v.as_bytes(), true)?;
                set(&mut z, &format!("xl/drawings/_rels/vmlDrawingHF{k}.vml.rels"), r.as_bytes(), true)?;
            }
            extra.push_str(&said.list);
            for (n, (_, table, cache)) in pivots.tables.iter().enumerate().filter(|(_, t)| t.0 == i) {
                let n = n + 1;
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/pivotTable\" Target=\"../pivotTables/pivotTable{n}.xml\"/>"));
                kinds.push_str(&format!("<Override PartName=\"/xl/pivotTables/pivotTable{n}.xml\" ContentType=\"{T}.spreadsheetml.pivotTable+xml\"/>"));
                set(&mut z, &format!("xl/pivotTables/pivotTable{n}.xml"), table.as_bytes(), true)?;
                set(&mut z, &format!("xl/pivotTables/_rels/pivotTable{n}.xml.rels"), format!("{X}<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/pivotCacheDefinition\" Target=\"../pivotCache/pivotCacheDefinition{}.xml\"/></Relationships>", cache + 1).as_bytes(), true)?;
            }
            if !h.tables.is_empty() {
                extra.push_str(&format!("<tableParts count=\"{}\">", h.tables.len()));
                for t in std::mem::take(&mut h.tables) {
                    tables += 1;
                    nrel += 1;
                    rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/table\" Target=\"../tables/table{tables}.xml\"/>"));
                    kinds.push_str(&format!("<Override PartName=\"/xl/tables/table{tables}.xml\" ContentType=\"{T}.spreadsheetml.table+xml\"/>"));
                    set(&mut z, &format!("xl/tables/table{tables}.xml"), format!("{X}<table xmlns=\"{M}\" id=\"{tables}\"{t}").as_bytes(), true)?;
                    extra.push_str(&format!("<tablePart xmlns:r=\"{R}\" r:id=\"rId{nrel}\"/>"));
                }
                extra.push_str("</tableParts>");
            }
            for (at, s) in std::mem::take(&mut h.sources) {
                let Some(x) = sources.add(i, at, &s) else {
                    self.warning(super::sources::UNKNOWN);
                    continue;
                };
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/queryTable\" Target=\"../queryTables/{}\"/>", x.part));
                kinds.push_str(&format!("<Override PartName=\"/xl/queryTables/{}\" ContentType=\"{T}.spreadsheetml.queryTable+xml\"/>", x.part));
                set(&mut z, &format!("xl/queryTables/{}", x.part), x.xml.as_bytes(), true)?;
                if let Some((name, cells)) = x.name {
                    names_xml.push_str(&format!("<definedName name=\"{name}\" localSheetId=\"{i}\" hidden=\"1\">{}</definedName>", escaped(&format!("{of_sheet}{cells}"))));
                }
            }
            // `sheetData` in the middle, without copying it.
            xml.push_str("<sheetData>");
            let loose = loose(&h);
            z.start_file(format!("xl/worksheets/sheet{k}.xml"), if loose { saved } else { fast }).map_err(|e| bad(&e))?;
            z.write_all(xml.as_bytes()).map_err(|e| bad(&e))?;
            if loose {
                write_freeing(std::mem::take(&mut h.data), &mut z).map_err(|e| bad(&e))?;
            } else {
                std::io::copy(&mut h.rows(), &mut z).map_err(|e| bad(&e))?;
            }
            z.write_all(format!("</sheetData>{queue}{extra}{}</worksheet>", super::data_bars::ext_list(&std::mem::take(&mut self.x.twins), &h.sparklines)).as_bytes()).map_err(|e| bad(&e))?;
            if !rels.is_empty() {
                set(&mut z, &format!("xl/worksheets/_rels/sheet{k}.xml.rels"), format!("{X}<Relationships xmlns=\"{P}\">{rels}</Relationships>").as_bytes(), true)?;
            }
        }
        for (n, sheet, f, more) in std::mem::take(&mut self.names) {
            let local = sheet.map(|h| format!(" localSheetId=\"{h}\"")).unwrap_or_default();
            names_xml.push_str(&format!("<definedName name=\"{}\"{local}{more}>{}</definedName>", escaped(&n), escaped(&f)));
        }
        let _ = sheet_names;
        let n = self.x.xfs.len();
        if self.dynamic {
            workbook_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{R}/sheetMetadata\" Target=\"metadata.xml\"/>", 100_000 + 3));
            kinds.push_str(&format!("<Override PartName=\"/xl/metadata.xml\" ContentType=\"{T}.spreadsheetml.sheetMetadata+xml\"/>"));
            set(&mut z, "xl/metadata.xml", super::arrays::METADATA.as_bytes(), true)?;
        }
        let mut caches_xml = String::new();
        for (i, c) in pivots.caches.iter().enumerate() {
            let n = i + 1;
            let id = 200_000 + n;
            caches_xml.push_str(&format!("<pivotCache cacheId=\"{n}\" r:id=\"rId{id}\"/>"));
            workbook_rels.push_str(&format!("<Relationship Id=\"rId{id}\" Type=\"{R}/pivotCacheDefinition\" Target=\"pivotCache/pivotCacheDefinition{n}.xml\"/>"));
            kinds.push_str(&format!("<Override PartName=\"/xl/pivotCache/pivotCacheDefinition{n}.xml\" ContentType=\"{T}.spreadsheetml.pivotCacheDefinition+xml\"/><Override PartName=\"/xl/pivotCache/pivotCacheRecords{n}.xml\" ContentType=\"{T}.spreadsheetml.pivotCacheRecords+xml\"/>"));
            set(&mut z, &format!("xl/pivotCache/pivotCacheDefinition{n}.xml"), c.as_bytes(), true)?;
            set(&mut z, &format!("xl/pivotCache/_rels/pivotCacheDefinition{n}.xml.rels"), format!("{X}<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/pivotCacheRecords\" Target=\"pivotCacheRecords{n}.xml\"/></Relationships>").as_bytes(), true)?;
            set(&mut z, &format!("xl/pivotCache/pivotCacheRecords{n}.xml"), format!("{X}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{R}\" count=\"0\"/>").as_bytes(), true)?;
        }
        workbook_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{}\" Type=\"{R}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>", 100_000 + 1, 100_000 + 2));
        let _ = n;
        let (files, k, r, books_xml) = self.books.parts();
        kinds.push_str(&k);
        workbook_rels = workbook_rels.replace("</Relationships>", &format!("{r}</Relationships>"));
        for (name, x) in files {
            set(&mut z, &name, x.as_bytes(), true)?;
        }
        if let Some(x) = self.people.list() {
            kinds.push_str("<Override PartName=\"/xl/persons/person.xml\" ContentType=\"application/vnd.ms-excel.person+xml\"/>");
            let r = format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.microsoft.com/office/2017/10/relationships/person\" Target=\"persons/person.xml\"/>", 100_000 + 5);
            workbook_rels = workbook_rels.replace("</Relationships>", &format!("{r}</Relationships>"));
            set(&mut z, "xl/persons/person.xml", x.as_bytes(), true)?;
        }
        if let Some((x, k, r)) = sources.part() {
            kinds.push_str(&k);
            workbook_rels = workbook_rels.replace("</Relationships>", &format!("{r}</Relationships>"));
            set(&mut z, "xl/connections.xml", x.as_bytes(), true)?;
        }
        let mut root = String::new();
        let app = self.properties.app();
        let app = (!app.is_empty()).then(|| {
            use crate::text::properties::{app_xml, APP, APP_REL, APP_TYPE};
            (APP, APP_TYPE, APP_REL, app_xml(&app))
        });
        for (path, kind, rel, x) in self.properties.parts().into_iter().chain(app) {
            kinds.push_str(&format!("<Override PartName=\"/{path}\" ContentType=\"{kind}\"/>"));
            root.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{rel}\" Target=\"{path}\"/>", root.matches('/').count() + 2));
            set(&mut z, path, x.as_bytes(), true)?;
        }
        // Each part needs a type, or Excel calls the workbook damaged.
        let others: std::collections::BTreeSet<&str> = self.read_images.iter().filter_map(|i| Some(i.0.rsplit_once('.')?.1)).collect();
        for e in others {
            if !kinds.contains(&format!("Extension=\"{e}\"")) {
                kinds.push_str(&format!("<Default Extension=\"{e}\" ContentType=\"image/{e}\"/>"));
            }
        }
        kinds.push_str("</Types>");
        let mut workbook = format!(
            "{X}<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"{}{}><workbookPr{}/>{}<bookViews><workbookView xWindow=\"0\" yWindow=\"0\" windowWidth=\"24000\" windowHeight=\"12000\" activeTab=\"{active}\"/></bookViews><sheets>{sheets_xml}</sheets>{books_xml}{}<calcPr calcId=\"191029\"{}/>{}{}</workbook>",
            super::protection::NS_XLSX,
            if self.only_ods { super::long_validations::MARK } else { "" },
            if self.date1904 { " date1904=\"1\"" } else { "" },
            self.structure.as_deref().unwrap_or(""),
            if names_xml.is_empty() { String::new() } else { format!("<definedNames>{names_xml}</definedNames>") },
            self.calculation,
            self.custom_views.workbook(),
            if caches_xml.is_empty() { String::new() } else { format!("<pivotCaches>{caches_xml}</pivotCaches>") }
        );
        let start = workbook.find("<workbookPr").unwrap_or(0);
        if self.read_only && self.own_book.as_ref().is_none_or(|s| !s.contains("<fileSharing")) {
            workbook.insert_str(start, "<fileSharing readOnlyRecommended=\"1\"/>");
        }
        workbook.truncate(workbook.len() - "</workbook>".len());
        excel_kept::over(&excel_kept::WORKBOOK, &self.own_book, start, &mut workbook);
        workbook.push_str("</workbook>");
        self.import_named_styles();
        let styles = self.styles_xml();
        // Without one of its own, that of LibreOffice, which is the usual one.
        let shapes = self.shape_default.as_ref().and_then(|h| h.child("graphic-properties")).and_then(|p| crate::slides::NewShapes::from_default(&|k| p.attr(k), &|w| themes(p).find(|m| m.0 == w).map(|m| m.1)));
        if let Some(c) = self.theme.or_else(|| (shapes.is_some() || styles.contains(" theme=\"")).then(|| ooxml::theme::Theme::default().colors)) {
            let t = ooxml::theme::Theme::default();
            let [major, minor] = &self.theme_fonts;
            set(&mut z, "xl/theme/theme1.xml", crate::slides::NewShapes::in_theme(shapes, ooxml::theme::xml("Office", &c, if major.is_empty() { &t.major } else { major }, if minor.is_empty() { &t.minor } else { minor })).as_bytes(), true)?;
            kinds = kinds.replacen("<Override ", &format!("<Override PartName=\"/xl/theme/theme1.xml\" ContentType=\"{T}.theme+xml\"/><Override "), 1);
            workbook_rels = workbook_rels.replacen("<Relationship ", &format!("<Relationship Id=\"rIdTheme\" Type=\"{R}/theme\" Target=\"theme/theme1.xml\"/><Relationship "), 1);
        }
        set(&mut z, "[Content_Types].xml", kinds.as_bytes(), true)?;
        set(&mut z, "_rels/.rels", format!("{X}<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/>{root}</Relationships>").as_bytes(), true)?;
        set(&mut z, "xl/workbook.xml", workbook.as_bytes(), true)?;
        set(&mut z, "xl/_rels/workbook.xml.rels", workbook_rels.as_bytes(), true)?;
        set(&mut z, "xl/styles.xml", styles.as_bytes(), true)?;
        let ours = if self.sst.ours { super::protection::NS_XLSX } else { "" };
        let sst = format!("{X}<sst xmlns=\"{M}\"{ours} count=\"{}\" uniqueCount=\"{}\">", self.sst.uses, self.sst.mapping.len());
        z.start_file("xl/sharedStrings.xml", fast).map_err(|e| bad(&e))?;
        z.write_all(sst.as_bytes()).map_err(|e| bad(&e))?;
        z.write_all(self.sst.xml.as_bytes()).map_err(|e| bad(&e))?;
        z.write_all(b"</sst>").map_err(|e| bad(&e))?;
        for (n, x) in [(super::changes::OWN, self.own_changes.take().unwrap_or_default()), (super::changes::STANDARD, std::mem::take(&mut self.changes))] {
            if !x.is_empty() {
                set(&mut z, n, x.as_bytes(), true)?;
            }
        }
        for (n, b) in std::mem::take(&mut self.read_images) {
            // Images are already compressed.
            set(&mut z, &n, &b, false)?;
        }
        let _ = notes;
        let bytes = z.finish().map_err(|e| bad(&e))?.into_inner();
        Ok(Converted { bytes, warnings: self.warnings })
    }

    fn sheet_head(&self, h: &Sheet, active: bool) -> String {
        let mut o = self.usual_head(h, active);
        // After the declaration and the tag of the sheet.
        let start = o.find("<worksheet").and_then(|i| Some(i + o[i..].find('>')? + 1)).unwrap_or(o.len());
        excel_kept::over(&excel_kept::HEAD, &h.own.0, start, &mut o);
        o
    }
    fn usual_head(&self, h: &Sheet, active: bool) -> String {
        let mut o = String::with_capacity(1024);
        o.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"");
        o.push_str(super::protection::NS_XLSX);
        o.push('>');
        let page = self.page(h);
        let fit = page.as_ref().is_some_and(|p| p.fit.is_some());
        let filtered = h.advanced.is_some() || !h.filtered.is_empty() && h.filter.as_ref().is_some_and(|f| !f.4.is_empty() || h.sparklines.contains(ooxml::FILTER_ANY));
        if h.color.is_some() || fit || filtered || h.totals_before != (false, false) {
            o.push_str("<sheetPr");
            if filtered {
                o.push_str(" filterMode=\"1\"");
            }
            o.push('>');
            if let Some(c) = &h.color {
                o.push_str(&format!("<tabColor rgb=\"FF{c}\"/>"));
            }
            if h.totals_before != (false, false) {
                o.push_str("<outlinePr");
                if h.totals_before.0 {
                    o.push_str(" summaryBelow=\"0\"");
                }
                if h.totals_before.1 {
                    o.push_str(" summaryRight=\"0\"");
                }
                o.push_str("/>");
            }
            if fit {
                o.push_str("<pageSetUpPr fitToPage=\"1\"/>");
            }
            o.push_str("</sheetPr>");
        }
        let (f1, c1) = h.used.unwrap_or((0, 0));
        o.push_str("<dimension ref=\"A1");
        if (f1, c1) != (0, 0) {
            o.push(':');
            cell(&mut o, f1, c1);
        }
        o.push_str("\"/>");
        let v = self.views.get(&h.name).cloned().unwrap_or_default();
        o.push_str("<sheetViews><sheetView");
        if active {
            o.push_str(" tabSelected=\"1\"");
        }
        // LibreOffice shows it where both say so.
        if v.gridlines == Some(false) || self.gridlines == Some(false) {
            o.push_str(" showGridLines=\"0\"");
        }
        if v.headers.or(self.headers) == Some(false) {
            o.push_str(" showRowColHeaders=\"0\"");
        }
        if v.zeros.or(self.zeros) == Some(false) {
            o.push_str(" showZeros=\"0\"");
        }
        if v.formulas {
            o.push_str(" showFormulas=\"1\"");
        }
        if h.rtl {
            o.push_str(" rightToLeft=\"1\"");
        }
        o.push_str(v.kind.xlsx());
        if v.kind == super::print_options::View::Normal {
            if let Some(z) = v.zoom.filter(|z| *z != 100) {
                o.push_str(&format!(" zoomScale=\"{z}\" zoomScaleNormal=\"{z}\""));
            }
            // What LibreOffice has for all of them.
            if let Some(z) = v.pages_zoom.filter(|z| *z != 60) {
                o.push_str(&format!(" zoomScaleSheetLayoutView=\"{z}\""));
            }
        } else {
            o.push_str(&format!(" zoomScale=\"{}\" zoomScaleNormal=\"{}\"", v.pages_zoom.unwrap_or(60), v.zoom.unwrap_or(100)));
        }
        if v.frozen == (0, 0) && v.origin != (0, 0) {
            o.push_str(" topLeftCell=\"");
            cell(&mut o, v.origin.0, v.origin.1);
            o.push('"');
        }
        o.push_str(" workbookViewId=\"0\">");
        let mut panel = "";
        if v.frozen != (0, 0) {
            let (f, c) = v.frozen;
            panel = match (f > 0, c > 0) {
                (true, true) => "bottomRight",
                (true, false) => "bottomLeft",
                _ => "topRight",
            };
            o.push_str("<pane");
            if c > 0 {
                o.push_str(&format!(" xSplit=\"{c}\""));
            }
            if f > 0 {
                o.push_str(&format!(" ySplit=\"{f}\""));
            }
            o.push_str(" topLeftCell=\"");
            cell(&mut o, v.origin.0.max(f), v.origin.1.max(c));
            o.push_str(&format!("\" activePane=\"{panel}\" state=\"frozen\"/>"));
        }
        if v.frozen == (0, 0) && v.division != (0, 0) {
            let (f, c) = v.division;
            panel = match (f > 0 && !v.first.0, c > 0 && !v.first.1) {
                (true, true) => "bottomRight",
                (true, false) => "bottomLeft",
                (false, true) => "topRight",
                (false, false) => "topLeft",
            };
            o.push_str("<pane");
            if c > 0 {
                o.push_str(&format!(" xSplit=\"{}\"", c * 15));
            }
            if f > 0 {
                o.push_str(&format!(" ySplit=\"{}\"", f * 15));
            }
            if v.panes != (0, 0) {
                o.push_str(" topLeftCell=\"");
                cell(&mut o, v.panes.0, v.panes.1);
                o.push('"');
            }
            o.push_str(&format!(" activePane=\"{panel}\" state=\"split\"/>"));
        }
        let mut cur = String::new();
        cell(&mut cur, v.cursor.0, v.cursor.1);
        if panel.is_empty() {
            o.push_str(&format!("<selection activeCell=\"{cur}\" sqref=\"{cur}\"/>"));
        } else {
            o.push_str(&format!("<selection pane=\"{panel}\" activeCell=\"{cur}\" sqref=\"{cur}\"/>"));
        }
        o.push_str("</sheetView></sheetViews>");
        let (height, fixed) = h.default_height.unwrap_or((self.row_height, false));
        o.push_str(&format!("<sheetFormatPr defaultRowHeight=\"{}\"", short(height)));
        if fixed {
            o.push_str(" customHeight=\"1\"");
        }
        if h.default_hidden {
            o.push_str(" zeroHeight=\"1\"");
        }
        for (n, m) in [("outlineLevelRow", h.outline.0.max), ("outlineLevelCol", h.outline.1.max)] {
            if m > 0 {
                o.push_str(&format!(" {n}=\"{m}\""));
            }
        }
        // The one that the last columns have, if they are said: the others without their own have it too.
        let usual = h.cols.last().filter(|c| c.fits && !c.hidden && c.end == MAX_COLS).and_then(|c| c.width).filter(|w| *w > 0.).unwrap_or(DEFAULT_WIDTH);
        o.push_str(&format!(" defaultColWidth=\"{}\"/>", short(self.x.excel_width(usual))));
        // Columns: consecutive runs with the same width, style and visibility are merged.
        let mut cols = String::new();
        let mut i = 0;
        while i < h.cols.len() {
            let a = &h.cols[i];
            let mut j = i;
            while j + 1 < h.cols.len() && h.cols[j + 1].width == a.width && h.cols[j + 1].fits == a.fits && h.cols[j + 1].hidden == a.hidden && h.cols[j + 1].xf == a.xf && h.cols[j + 1].level == a.level && !a.folded && !h.cols[j + 1].folded {
                j += 1;
            }
            let end = h.cols[j].end;
            if a.width.is_some() || a.hidden || a.xf != 0 || a.level > 0 || a.folded {
                cols.push_str(&format!("<col min=\"{}\" max=\"{}\"", a.begin + 1, end));
                let w = a.width.unwrap_or(DEFAULT_WIDTH);
                cols.push_str(&format!(" width=\"{}\" customWidth=\"1\"", short(self.x.excel_width(w))));
                if a.fits {
                    cols.push_str(" bestFit=\"1\"");
                }
                if a.xf != 0 {
                    cols.push_str(&format!(" style=\"{}\"", a.xf));
                }
                if a.hidden {
                    cols.push_str(" hidden=\"1\"");
                }
                super::outline::attributes(&mut cols, a.level, a.folded);
                cols.push_str("/>");
            }
            i = j + 1;
        }
        if !cols.is_empty() {
            o.push_str("<cols>");
            o.push_str(&cols);
            o.push_str("</cols>");
        }
        o
    }

    fn sheet_tail(&mut self, h: &Sheet, views: &str, rels: &mut String, nrel: &mut usize) -> String {
        let mut o = String::new();
        if h.protected {
            o.push_str(&super::protection::sheet_xlsx(&h.keys, h.permissions.as_ref()));
        }
        if !h.scenarios.is_empty() {
            o.push_str(&format!("<scenarios>{}</scenarios>", h.scenarios));
        }
        if let Some((f0, c0, f1, c1, criteria)) = &h.filter {
            o.push_str("<autoFilter ref=\"");
            cell(&mut o, *f0, *c0);
            o.push(':');
            cell(&mut o, *f1, *c1);
            o.push('"');
            if criteria.is_empty() {
                o.push_str("/>");
            } else {
                o.push('>');
                o.push_str(criteria);
                o.push_str("</autoFilter>");
            }
        }
        o.push_str(views);
        if !h.merged.is_empty() {
            o.push_str(&format!("<mergeCells count=\"{}\">", h.merged.len()));
            for (f0, c0, f1, c1) in &h.merged {
                o.push_str("<mergeCell ref=\"");
                cell(&mut o, *f0, *c0);
                o.push(':');
                cell(&mut o, *f1, *c1);
                o.push_str("\"/>");
            }
            o.push_str("</mergeCells>");
        }
        if let Some(c) = &h.conditional {
            o.push_str(&self.conditional(c));
        }
        if !h.validations.is_empty() {
            let mut v = String::new();
            let mut n = 0;
            for (name, ranges) in &h.validations {
                let Some(x) = self.validations.get(name) else { continue };
                let mut lost = false;
                for ranges in ranges.chunks(5000) {
                    let mut sqref = String::new();
                    for (f0, c0, f1, c1) in ranges {
                        if !sqref.is_empty() {
                            sqref.push(' ');
                        }
                        cell(&mut sqref, *f0, *c0);
                        if (f0, c0) != (f1, c1) {
                            sqref.push(':');
                            cell(&mut sqref, *f1, *c1);
                        }
                    }
                    match validation_xml(x, &sqref) {
                        Some(s) => {
                            self.only_ods |= super::long_validations::is_one(&s);
                            v.push_str(&s);
                            n += 1;
                        }
                        None => lost = true,
                    }
                }
                if lost {
                    self.warning("Alguna validación de datos no se pudo traducir.");
                }
            }
            if n > 0 {
                o.push_str(&format!("<dataValidations count=\"{n}\">{v}</dataValidations>"));
            }
        }
        if !h.links.is_empty() {
            o.push_str("<hyperlinks>");
            for (f, c, (e, tip)) in h.links.iter().take(MAX_LINKS as usize) {
                o.push_str("<hyperlink ref=\"");
                cell(&mut o, *f, *c);
                o.push('"');
                if let Some(t) = tip.as_ref().filter(|t| !t.is_empty()) {
                    o.push_str(&format!(" tooltip=\"{}\"", escaped(&in_attribute(t))));
                }
                if let Some(d) = e.strip_prefix('#') {
                    // `#Sheet2.A1` or `#Sheet2!A1`.
                    let loc = formulas::address_to_excel(d).unwrap_or_else(|_| d.to_string());
                    o.push_str(&format!(" location=\"{}\"/>", escaped(&loc)));
                } else {
                    *nrel += 1;
                    rels.push_str(&format!(
                        "<Relationship Id=\"rId{nrel}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                        escaped(crate::slides::links::file_from_odf(e))
                    ));
                    o.push_str(&format!(" r:id=\"rId{nrel}\"/>"));
                }
            }
            o.push_str("</hyperlinks>");
        }
        let p = self.page(h).unwrap_or_default();
        let from = o.len();
        if p.gridlines || p.headers || p.center.0 || p.center.1 {
            o.push_str("<printOptions");
            for (on, k) in [(p.center.0, "horizontalCentered"), (p.center.1, "verticalCentered"), (p.headers, "headings"), (p.gridlines, "gridLines")] {
                if on {
                    o.push_str(&format!(" {k}=\"1\""));
                }
            }
            o.push_str("/>");
        }
        let m = p.margins;
        o.push_str(&format!(
            "<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"{}\" footer=\"{}\"/>",
            short(m[0] / 72.),
            short(m[1] / 72.),
            short(m[2] / 72.),
            short(m[3] / 72.),
            short(m[4] / 72.),
            short(m[5] / 72.)
        ));
        o.push_str("<pageSetup");
        // Without a size, the paper of the country is what is shown here; but a sheet of Office that says none is on letter paper.
        let paper = p.paper.unwrap_or_else(ooxml::paper::usual_size);
        for (k, v) in ooxml::paper::for_sheet(paper.0, paper.1) {
            if let Some(v) = v {
                o.push_str(&format!(" {k}=\"{v}\""));
            }
        }
        if let Some(e) = p.scale {
            o.push_str(&format!(" scale=\"{e}\""));
        }
        if let Some((a, b)) = p.fit {
            o.push_str(&format!(" fitToWidth=\"{a}\" fitToHeight=\"{b}\""));
        }
        if p.rows_first {
            o.push_str(" pageOrder=\"overThenDown\"");
        }
        o.push_str(&p.options);
        o.push_str(if p.landscape { " orientation=\"landscape\"" } else { " orientation=\"portrait\"" });
        if let Some(n) = p.first_line {
            o.push_str(&format!(" firstPageNumber=\"{n}\" useFirstPageNumber=\"1\""));
        }
        let at = o.len();
        o.push_str("/>");
        o.push_str(&p.header_footer);
        if let (Some(master), Ok(x)) = (self.master_page(h), Node::read(format!("<worksheet>{}</worksheet>", &o[from..]).as_bytes())) {
            let kept = super::page_kept::xlsx(self.page_layout(master), master, &super::write_ods::page_looks(&x, p.fit.is_some()));
            o.insert_str(at, &kept);
        }
        if h.unprinted && h.areas.is_empty() {
            o.insert_str(at, " ro:unprinted=\"true\"");
        }
        for (n, v, max) in [("rowBreaks", &h.breaks.0, MAX_COLS - 1), ("colBreaks", &h.breaks.1, MAX_ROWS - 1)] {
            if !v.is_empty() {
                let v = &v[..v.len().min(1026)];
                o.push_str(&format!("<{n} count=\"{0}\" manualBreakCount=\"{0}\">", v.len()));
                for i in v {
                    o.push_str(&format!("<brk id=\"{i}\" max=\"{max}\" man=\"1\"/>"));
                }
                o.push_str(&format!("</{n}>"));
            }
        }
        excel_kept::over(&excel_kept::TAIL, &h.own.1, 0, &mut o);
        o
    }

    /// How a text style of a header looks.
    fn header_look(&self, name: &str) -> Option<super::header_footer::Look> {
        let k = format!("text/{name}");
        let n = self.auto_styles.get(&k).or_else(|| self.auto.get(&k)).or_else(|| self.common.get(&k))?;
        let mut p = Props::default();
        p.apply(n);
        let font = p.get("font-family").map(|f| f.trim_matches(['\'', '"']).to_string()).or_else(|| p.get("font-name").map(|n| self.fonts.get(n).cloned().unwrap_or_else(|| n.to_string())));
        Some(super::header_footer::Look::read(&|k| p.get(k), font))
    }
    fn master_page(&self, h: &Sheet) -> Option<&Node> {
        self.master_pages.get(h.master_page.as_deref().unwrap_or("Default"))
    }
    fn page_layout(&self, master: &Node) -> Option<&Node> {
        let k = format!("page-layout/{}", master.attr("page-layout-name")?);
        self.auto_styles.get(&k).or_else(|| self.common.get(&k)).or_else(|| self.auto.get(&k))
    }
    fn page(&self, h: &Sheet) -> Option<Page> {
        let master_page = self.master_page(h)?;
        let mut p = Page::default();
        let page_setup = self.page_layout(master_page);
        let mut header_height = (0., 0.);
        if let Some(d) = page_setup {
            if let Some(x) = d.child("page-layout-properties") {
                let pt = |k: &str| x.attr(k).and_then(points);
                for (i, k) in ["margin-left", "margin-right", "margin-top", "margin-bottom"].iter().enumerate() {
                    if let Some(v) = pt(k).or(pt("margin")).filter(|v| *v >= 0. && *v < 720.) {
                        p.margins[i] = v;
                    }
                }
                if let (Some(w), Some(a)) = (pt("page-width"), pt("page-height")) {
                    p.paper = Some((w as f32, a as f32)).filter(|p| [p.0, p.1].iter().all(|v| (10. ..20_000.).contains(v)));
                }
                // The sizes are those of the page as it is held.
                p.landscape = p.paper.map_or(x.attr("print-orientation") == Some("landscape"), |p| p.0 > p.1);
                if let Some(e) = x.attr("scale-to").and_then(|s| s.trim_end_matches('%').parse::<f64>().ok()) {
                    p.scale = Some((e.round() as u32).clamp(10, 400));
                }
                let n = |k: &str| x.num::<u32>(k);
                if n("scale-to-X").is_some() || n("scale-to-Y").is_some() {
                    p.fit = Some((n("scale-to-X").unwrap_or(0), n("scale-to-Y").unwrap_or(0)));
                } else if let Some(k) = n("scale-to-pages") {
                    p.fit = Some((k, k));
                }
                let print = x.attr("print").unwrap_or("");
                p.gridlines = print.split_whitespace().any(|s| s == "grid");
                p.headers = print.split_whitespace().any(|s| s == "headers");
                p.center = match x.attr("table-centering") {
                    Some("horizontal") => (true, false),
                    Some("vertical") => (false, true),
                    Some("both") => (true, true),
                    _ => (false, false),
                };
                p.options = super::print_options::xlsx(x, h.comments.iter().any(|c| c.4));
                p.rows_first = x.attr("print-page-order") == Some("ltr");
                p.first_line = match x.attr("first-page-number") {
                    _ if h.pages_go_on => None,
                    None => h.new_pages.then_some(1),
                    Some(n) => n.parse().ok(),
                };
            }
            let header_height_of = |k: &str| {
                d.child(k).and_then(|s| s.child("header-footer-properties")).map(|x| {
                    // LibreOffice counts the space up to the body in it. At least a line of text.
                    let space = x.attr("margin-bottom").or(x.attr("margin-top")).and_then(points).unwrap_or(0.);
                    x.attr("min-height").and_then(points).unwrap_or(0.).max(11.5 + space)
                })
            };
            header_height = (header_height_of("header-style").unwrap_or(0.), header_height_of("footer-style").unwrap_or(0.));
        }
        p.logos = master_page.attr("page-layout-name").and_then(|n| self.logos.get(&format!("page-layout/{n}"))).cloned().unwrap_or_default();
        p.header_footer = super::header_footer::xlsx(master_page, &|c| super::header_footer::text(c, &|n| self.header_look(n)), &p.logos);
        // In Excel the top margin reaches the body; in ODF, the header.
        p.margins[4] = p.margins[2];
        p.margins[5] = p.margins[3];
        let has = |k: &str| ["odd", "even", "first"].iter().any(|w| p.header_footer.contains(&format!("<{w}{k}>")));
        let (has_header, has_footer) = (has("Header"), has("Footer"));
        let said = page_setup.and_then(|d| d.child("page-layout-properties"));
        let edge = |k: &str| said.and_then(|x| x.attr(k)).and_then(points).filter(|v| (0. ..720.).contains(v));
        if has_header {
            p.margins[2] += header_height.0;
        } else {
            p.margins[4] = edge("header").unwrap_or(p.margins[4].min(super::header_footer::USUAL_EDGE));
        }
        if has_footer {
            p.margins[3] += header_height.1;
        } else {
            p.margins[5] = edge("footer").unwrap_or(p.margins[5].min(super::header_footer::USUAL_EDGE));
        }
        if p.header_footer.is_empty() {
            p.header_footer = said.map(super::header_footer::only_different).unwrap_or_default();
        }
        Some(p)
    }

    fn conditional(&mut self, n: &Node) -> String {
        let mut o = String::new();
        let mut priority = 1;
        for f in n.all_items("conditional-format") {
            let Some(ranges) = f.attr("target-range-address") else { continue };
            let sqref: Vec<String> = formulas::addresses(ranges)
                .into_iter()
                .filter_map(|r| formulas::read_ref_odf(r).ok())
                .map(|mut r| {
                    r.sheet = None;
                    r.sheet2 = None;
                    r.excel().replace('$', "")
                })
                .collect();
            if sqref.is_empty() {
                continue;
            }
            let first_line = sqref[0].split(':').next().unwrap_or("A1").to_string();
            let mut rules = String::new();
            let hidden = |n: &Node| n.attr("show-value") == Some("false");
            let conditions = |n: &Node| matches!(&*n.name, "condition" | "date-is");
            // From there on there are only conditions.
            let only = f.children.iter().rposition(|n| !conditions(n)).unwrap_or(0);
            for (k, c) in f.children.iter().enumerate() {
                let mut r = String::new();
                // Of the conditions of a format only the first that is met counts; its scales, bars
                // and icons are drawn all the same.
                let stop = if c.attr("ro:stop").map_or(k >= only && k + 1 < f.children.len(), |s| s == "true") { " stopIfTrue=\"1\"" } else { "" };
                match &*c.name {
                    "condition" => {
                        let Some(v) = c.attr("value") else { continue };
                        let dxf = c.attr("apply-style-name").map(|s| self.dxf(s));
                        let dxf = dxf.map(|d| format!(" dxfId=\"{d}\"")).unwrap_or_default();
                        match deviations(v, &sqref).or_else(|| condition_xml(v, &first_line)) {
                            Some((attr, inside)) => r = format!("<cfRule{attr}{stop}{dxf} priority=\"{priority}\">{inside}</cfRule>"),
                            None => self.warning("Algún formato condicional no se pudo traducir."),
                        }
                    }
                    "date-is" => {
                        let dxf = c.attr("style").map(|s| self.dxf(s)).map(|d| format!(" dxfId=\"{d}\"")).unwrap_or_default();
                        if let Some(k) = YEARS.iter().position(|y| Some(y.0) == c.attr("date")) {
                            rules.push_str(&format!("<cfRule type=\"expression\"{stop}{dxf} priority=\"{priority}\"><formula>{}</formula></cfRule>", escaped(&year_rule(&first_line, k))));
                            priority += 1;
                            continue;
                        }
                        let p = match c.attr("date") {
                            Some("today") => "today",
                            Some("yesterday") => "yesterday",
                            Some("tomorrow") => "tomorrow",
                            Some("last-7-days") => "last7Days",
                            Some("this-week") => "thisWeek",
                            Some("last-week") => "lastWeek",
                            Some("next-week") => "nextWeek",
                            Some("this-month") => "thisMonth",
                            Some("last-month") => "lastMonth",
                            Some("next-month") => "nextMonth",
                            _ => {
                                self.warning("Algún formato condicional por fechas no se pudo traducir.");
                                continue;
                            }
                        };
                        r = format!("<cfRule type=\"timePeriod\"{stop}{dxf} priority=\"{priority}\" timePeriod=\"{p}\">{}</cfRule>", ooxml::periods::formula(p, &first_line).map(|f| format!("<formula>{}</formula>", escaped(&f))).unwrap_or_default());
                    }
                    "color-scale" => {
                        let (mut cfvo, mut colors) = (String::new(), String::new());
                        for e in c.all_items("color-scale-entry") {
                            cfvo.push_str(&threshold(e));
                            colors.push_str(&format!("<color{}/>", excel_kept::theme(e.attr("ro:color")).unwrap_or_else(|| format!(" rgb=\"FF{}\"", e.attr("color").and_then(color_hex).unwrap_or_else(|| "000000".into())))));
                        }
                        r = format!("<cfRule type=\"colorScale\" priority=\"{priority}\"><colorScale>{cfvo}{colors}</colorScale></cfRule>");
                    }
                    "data-bar" => {
                        let cfvo: String = c.all_items("formatting-entry").map(threshold).collect();
                        let col = excel_kept::theme(c.attr("ro:color")).unwrap_or_else(|| format!(" rgb=\"FF{}\"", c.attr("positive-color").and_then(color_hex).unwrap_or_else(|| "638EC6".into())));
                        // The rest goes in the extension of the sheet, with the same identifier.
                        self.x.data_bars += 1;
                        let id = format!("{{00000000-0000-4000-8000-{:012X}}}", self.x.data_bars);
                        r = format!("<cfRule type=\"dataBar\" priority=\"{priority}\"><dataBar{}>{cfvo}<color{col}/></dataBar><extLst><ext uri=\"{{B025F937-C7B1-47D3-B67F-A62EFF666E3E}}\" xmlns:x14=\"{}\"><x14:id>{id}</x14:id></ext></extLst></cfRule>", if hidden(c) { " showValue=\"0\"" } else { "" }, super::data_bars::X14);
                        self.x.twins.push_str(&super::data_bars::x14(c, &id, &sqref.join(" ")));
                    }
                    "icon-set" => {
                        let kind = c.attr("icon-set-type").unwrap_or("3Arrows");
                        let cfvo: String = c.all_items("formatting-entry").map(threshold).collect();
                        // Excel has no faces: they are seen as signs, and are still faces when saved.
                        let (kind, faces) = match kind {
                            "3Smilies" => ("3Symbols", " ro:set=\"3Smilies\""),
                            "3ColorSmilies" => ("3Symbols", " ro:set=\"3ColorSmilies\""),
                            _ => (kind, ""),
                        };
                        let chosen = c.all_items("formatting-entry").any(|e| super::data_bars::icon(e).is_some());
                        let more = format!("{faces}{}{}{}", if chosen { " custom=\"1\"" } else { "" }, if hidden(c) { " showValue=\"0\"" } else { "" }, if c.attr("reverse") == Some("true") { " reverse=\"1\"" } else { "" });
                        if chosen || matches!(kind, "3Stars" | "3Triangles" | "5Boxes") {
                            // Excel only takes these in the extension of the sheet.
                            self.x.data_bars += 1;
                            self.x.twins.push_str(&super::data_bars::x14_icons(c, &escaped(kind), &more, (self.x.data_bars, priority), &sqref.join(" ")));
                            priority += 1;
                            continue;
                        }
                        r = format!("<cfRule type=\"iconSet\" priority=\"{priority}\"><iconSet iconSet=\"{}\"{more}>{cfvo}</iconSet></cfRule>", escaped(kind));
                    }
                    _ => {}
                }
                if !r.is_empty() {
                    rules.push_str(&r);
                    priority += 1;
                }
            }
            if !rules.is_empty() {
                o.push_str(&format!("<conditionalFormatting sqref=\"{}\">{rules}</conditionalFormatting>", sqref.join(" ")));
            }
        }
        o
    }

    fn styles_xml(&self) -> String {
        let x = &self.x;
        let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
        if !x.formats.is_empty() {
            o.push_str(&format!("<numFmts count=\"{}\">", x.formats.len()));
            for (id, c, kept) in &x.formats {
                let kept = kept.as_deref().map(|k| format!(" ro:odf=\"{}\"", escaped(k))).unwrap_or_default();
                o.push_str(&format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"{kept}/>", escaped(c)));
            }
            o.push_str("</numFmts>");
        }
        let list = |o: &mut String, n: &str, v: &[String]| {
            o.push_str(&format!("<{n} count=\"{}\">", v.len()));
            v.iter().for_each(|s| o.push_str(s));
            o.push_str(&format!("</{n}>"));
        };
        list(&mut o, "fonts", &x.fonts);
        list(&mut o, "fills", &x.fills);
        list(&mut o, "borders", &x.borders);
        o.push_str(&self.cell_style_xfs_xml());
        list(&mut o, "cellXfs", &x.xfs);
        o.push_str(&self.cell_styles_xml());
        list(&mut o, "dxfs", &x.dxfs);
        o.push_str(&self.own_tables.xlsx());
        o.push_str("</styleSheet>");
        if o.contains(" ro:") {
            o = o.replacen("/main\">", &format!("/main\"{}>", super::protection::NS_XLSX), 1);
        }
        o
    }
}

struct Page {
    /// left, right, top, bottom, header, footer; in points.
    margins: [f64; 6],
    /// Width and height in points.
    paper: Option<(f32, f32)>,
    landscape: bool,
    scale: Option<u32>,
    fit: Option<(u32, u32)>,
    gridlines: bool,
    headers: bool,
    center: (bool, bool),
    rows_first: bool,
    first_line: Option<u32>,
    /// Attributes of `pageSetup` that ODF does not have.
    options: String,
    /// `headerFooter`, already as Excel writes it.
    header_footer: String,
    logos: [Option<super::logos::Logo>; 2],
}
impl Default for Page {
    /// LibreOffice's margins when the document has no page layout.
    fn default() -> Self {
        Page {
            margins: [56.7, 56.7, 56.7, 56.7, 21.3, 21.3],
            paper: None,
            landscape: false,
            scale: None,
            fit: None,
            gridlines: false,
            headers: false,
            center: (false, false),
            rows_first: false,
            first_line: None,
            options: String::new(),
            header_footer: String::new(),
            logos: Default::default(),
        }
    }
}

/// The widest column there is: 255 characters and the margins, as Excel writes it.
const MAX_WIDTH: f64 = 1790. / 7.;

fn threshold(e: &Node) -> String {
    let v = e.attr("value").unwrap_or("0");
    let t = match e.attr("type") {
        Some("minimum" | "auto-minimum") => return "<cfvo type=\"min\"/>".into(),
        Some("maximum" | "auto-maximum") => return "<cfvo type=\"max\"/>".into(),
        Some("percentile") => "percentile",
        Some("percent") => "percent",
        Some("formula") => "formula",
        _ => "num",
    };
    let v = if t == "formula" { formulas::to_excel(&format!("of:={}", v.trim().trim_start_matches('='))).unwrap_or_else(|_| "0".into()) } else { v.to_string() };
    format!("<cfvo type=\"{t}\" val=\"{}\"{}/>", escaped(&v), if e.attr("gte") == Some("false") { " gte=\"0\"" } else { "" })
}

/// The semicolons that separate arguments as commas; those inside a text stay.
fn commas(s: &str) -> String {
    let mut inside = false;
    s.chars()
        .map(|c| {
            inside ^= c == '"';
            if c == ';' && !inside { ',' } else { c }
        })
        .collect()
}

/// Splits on top-level commas (outside parentheses, quotes and brackets).
fn arguments(s: &str) -> Vec<String> {
    let mut v = vec![];
    let (mut p, mut q, mut c, mut a) = (0i32, false, false, String::new());
    for ch in s.chars() {
        match ch {
            '"' => q = !q,
            '[' if !q => c = true,
            ']' if !q => c = false,
            '(' if !q && !c => p += 1,
            ')' if !q && !c => p -= 1,
            ',' if !q && !c && p == 0 => {
                v.push(std::mem::take(&mut a));
                continue;
            }
            _ => {}
        }
        a.push(ch);
    }
    v.push(a);
    v
}

/// The ranges of each validation, in rectangles.
#[derive(Default)]
struct Validated {
    by: Vec<(String, Vec<(u32, u32, u32, u32)>)>,
    names: HashMap<String, usize>,
    /// The last rectangle of each one with the same columns.
    last: HashMap<(usize, u32, u32), usize>,
}
impl Validated {
    /// Some rows below those of before.
    fn add(&mut self, name: String, r: (u32, u32, u32, u32)) {
        let k = *self.names.entry(name).or_insert_with_key(|n| {
            self.by.push((n.clone(), vec![]));
            self.by.len() - 1
        });
        let v = &mut self.by[k].1;
        let last = self.last.entry((k, r.1, r.3)).or_insert(usize::MAX);
        match v.get_mut(*last) {
            Some(x) if x.2 + 1 == r.0 => x.2 = r.2,
            _ => {
                *last = v.len();
                v.push(r);
            }
        }
    }
}
/// Some cells of a row are of a validation: they go on from those before if they can.
fn validated(v: &mut Vec<(String, u32, u32)>, name: &str, col: u32, n: u32) {
    match v.last_mut() {
        Some(v) if v.0 == name && v.2 + 1 == col => v.2 = col + n - 1,
        _ => v.push((name.to_string(), col, col + n - 1)),
    }
}
fn fx(s: &str) -> Option<String> {
    formulas::to_excel(&format!("of:={}", s.trim())).ok()
}

/// The formula of the cells so many deviations away from the average, for each cell and all of
/// them: ODF has no other way to say it.
pub(super) fn away_from_average(cell: &str, all: &str, above: bool, n: u32) -> String {
    let (than, sign) = if above { ('>', '+') } else { ('<', '-') };
    format!("formula-is(AND(ISNUMBER({cell});{cell}{than}AVERAGE({all}){sign}{n}*STDEVP({all})))")
}
/// The rule of such a formula, if it is of the cells in `sqref`: as a rule, the average is worked out once.
fn deviations(v: &str, sqref: &[String]) -> Option<(String, String)> {
    let (_, n) = v.rsplit_once("*STDEVP(")?.0.rsplit_once(['+', '-'])?;
    let n: u32 = n.parse().ok().filter(|n| *n > 0)?;
    let fixed = |c: &str| c.find(|c: char| c.is_ascii_digit()).map(|k| format!(".${}${}", &c[..k], &c[k..]));
    let all: Vec<String> = sqref.iter().map(|r| r.split_once(':').unwrap_or((r, r))).map(|(a, b)| Some(format!("[{}:{}]", fixed(a)?, fixed(b)?))).collect::<Option<_>>()?;
    let first = format!("[.{}]", sqref.first()?.split(':').next()?);
    let above = v.contains('>');
    (v == away_from_average(&first, &all.join("~"), above, n)).then(|| (format!(" type=\"aboveAverage\"{} stdDev=\"{n}\"", if above { "" } else { " aboveAverage=\"0\"" }), String::new()))
}

/// What LibreOffice offers a name for.
pub(super) fn usable(v: &str) -> String {
    ["print-range", "filter", "repeat-row", "repeat-column"].into_iter().filter(|k| v.split_whitespace().any(|x| x == *k)).collect::<Vec<_>>().join(" ")
}

/// The rules of a year, which Excel does not have: they go as formulas, with how many years from now.
pub(super) const YEARS: [(&str, &str); 3] = [("last-year", "-1"), ("this-year", ""), ("next-year", "+1")];
/// The formula for one of them in the cell `c`.
pub(super) fn year_rule(c: &str, k: usize) -> String {
    format!("AND(ISNUMBER({c}),YEAR({c})=YEAR(TODAY()){})", YEARS[k].1)
}

/// `calcext:condition` condition to `cfRule` attributes and content.
fn condition_xml(v: &str, first_line: &str) -> Option<(String, String)> {
    let v = v.trim();
    let f = |x: &str| fx(x).map(|f| format!("<formula>{}</formula>", escaped(&f)));
    let inside = |n: &str| v.strip_prefix(n).and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')'));
    for (op, name) in [("<=", "lessThanOrEqual"), (">=", "greaterThanOrEqual"), ("!=", "notEqual"), ("<", "lessThan"), (">", "greaterThan"), ("=", "equal")] {
        if let Some(r) = v.strip_prefix(op) {
            return Some((format!(" type=\"cellIs\" operator=\"{name}\""), f(r)?));
        }
    }
    for (n, op) in [("between", "between"), ("not-between", "notBetween")] {
        if let Some(r) = inside(n) {
            let a = arguments(r);
            if a.len() == 2 {
                return Some((format!(" type=\"cellIs\" operator=\"{op}\""), format!("{}{}", f(&a[0])?, f(&a[1])?)));
            }
        }
    }
    if let Some(r) = inside("formula-is") {
        return Some((" type=\"expression\"".into(), f(r)?));
    }
    let text = |n: &str, kind: &str, op: &str, template: &str| -> Option<(String, String)> {
        let r = inside(n)?;
        let t = r.trim().trim_matches('"').replace("\"\"", "\"");
        let lit = format!("\"{}\"", t.replace('"', "\"\""));
        let formula = template.replace("{t}", &lit).replace("{c}", first_line).replace("{n}", &t.chars().count().to_string());
        Some((format!(" type=\"{kind}\" operator=\"{op}\" text=\"{}\"", escaped(&t)), format!("<formula>{}</formula>", escaped(&formula))))
    };
    if let Some(x) = text("contains-text", "containsText", "containsText", "NOT(ISERROR(SEARCH({t},{c})))")
        .or_else(|| text("not-contains-text", "notContainsText", "notContains", "ISERROR(SEARCH({t},{c}))"))
        .or_else(|| text("begins-with", "beginsWith", "beginsWith", "LEFT({c},{n})={t}"))
        .or_else(|| text("ends-with", "endsWith", "endsWith", "RIGHT({c},{n})={t}"))
    {
        return Some(x);
    }
    let simple = |t: &str, extra: &str| Some((format!(" type=\"{t}\"{extra}"), String::new()));
    match v {
        "duplicate" => return simple("duplicateValues", ""),
        "unique" => return simple("uniqueValues", ""),
        "above-average" => return simple("aboveAverage", ""),
        "below-average" => return simple("aboveAverage", " aboveAverage=\"0\""),
        "above-equal-average" => return simple("aboveAverage", " equalAverage=\"1\""),
        "below-equal-average" => return simple("aboveAverage", " aboveAverage=\"0\" equalAverage=\"1\""),
        "error" | "is-error" => return Some((" type=\"containsErrors\"".into(), format!("<formula>ISERROR({first_line})</formula>"))),
        "no-error" | "is-no-error" => return Some((" type=\"notContainsErrors\"".into(), format!("<formula>NOT(ISERROR({first_line}))</formula>"))),
        _ => {}
    }
    for (n, extra) in [("top-elements", ""), ("bottom-elements", " bottom=\"1\""), ("top-percent", " percent=\"1\""), ("bottom-percent", " bottom=\"1\" percent=\"1\"")] {
        if let Some(r) = inside(n) {
            let k: u32 = r.trim().parse().ok()?;
            return simple("top10", &format!("{extra} rank=\"{k}\""));
        }
    }
    None
}

/// `table:filter` of a database range to `autoFilter` columns.
///
/// The filter is a tree of `filter-and` and `filter-or`; Excel has AND across columns and, in
/// one column, a list of values, two conditions joined by AND or OR, or the top N. The tree
/// is flattened to OR of ANDs: what every branch has is ANDed, and if the branches differ by
/// one condition each on the same column, that column is an OR. Any other one goes, branch by
/// branch, to the extension that keeps them for the range `r` (the second text).
/// `None`: there are too many.
fn filter_xml(f: &Node, r: (u32, u32, u32, u32), dxf: &mut dyn FnMut(Option<&str>) -> u32, left: &mut usize) -> Option<(String, String)> {
    let branches = asked(&branches(f, 0)?);
    // What each branch has of each column, and the different ones per column.
    let mut cols: Vec<u32> = branches.iter().flatten().map(|c| c.col).collect();
    cols.light_sort();
    cols.dedup();
    let by_column: Vec<Vec<Asked>> = branches
        .iter()
        .map(|b| {
            let mut b = b.clone();
            b.light_sort_by_key(|c| c.col);
            b
        })
        .collect();
    let parts: Vec<Vec<(Vec<u32>, Vec<&Node>)>> = cols
        .iter()
        .map(|k| {
            let mut v: Vec<(Vec<u32>, Vec<&Node>)> = vec![];
            for b in &by_column {
                let cs = &b[b.partition_point(|c| c.col < *k)..b.partition_point(|c| c.col <= *k)];
                let mut ks: Vec<u32> = cs.iter().map(|c| c.what).collect();
                ks.light_sort();
                if !v.iter().any(|x| x.0 == ks) {
                    v.push((ks, cs.iter().map(|c| c.node).collect()));
                }
            }
            v
        })
        .collect();
    // The tree is AND across columns when the branches are every combination of them.
    let product = parts.iter().try_fold(1usize, |n, p| n.checked_mul(p.len()));
    let mut by_col: Vec<(u32, bool, Vec<&Node>)> = vec![];
    for (k, p) in cols.iter().zip(&parts) {
        match p.as_slice() {
            [single] => by_col.push((*k, true, single.1.clone())),
            v if product == Some(branches.len()) && v.iter().all(|x| x.1.len() == 1) => by_col.push((*k, false, v.iter().map(|x| x.1[0]).collect())),
            // Not something Excel can say.
            _ => return split_xml(branches, r, dxf, left),
        }
    }
    // Nor more than two conditions on a column, but for a list of values.
    if by_col.iter().any(|(_, y, cs)| cs.len() > 2 && (*y || !is_list(cs))) {
        return split_xml(branches, r, dxf, left);
    }
    Some((columns_xml(by_col, dxf), String::new()))
}
/// A condition of a branch: its column, and a number that is the same for those that ask the same.
#[derive(Clone, Copy)]
struct Asked<'a> {
    col: u32,
    what: u32,
    node: &'a Node,
}
fn asked<'a>(branches: &[Vec<&'a Node>]) -> Vec<Vec<Asked<'a>>> {
    let key = |c: &Node| ["operator", "value", "data-type"].iter().map(|k| c.attr(k).unwrap_or("")).chain(c.all_items("filter-set-item").filter_map(|i| i.attr("value"))).collect::<Vec<_>>().join("\u{1}");
    // The same node may be in many branches.
    let mut texts: HashMap<String, u32> = HashMap::new();
    let mut nodes: HashMap<*const Node, Option<(u32, u32)>> = HashMap::new();
    let mut of = |c: &'a Node| {
        let (col, what) = (*nodes.entry(c as *const Node).or_insert_with(|| {
            let n = texts.len() as u32;
            Some((c.num::<u32>("field-number")?, *texts.entry(key(c)).or_insert(n)))
        }))?;
        Some(Asked { col, what, node: c })
    };
    branches.iter().map(|b| b.iter().filter_map(|c| of(c)).collect()).collect()
}
/// Values of a column joined by OR.
fn is_list(cs: &[&Node]) -> bool {
    cs.iter().all(|c| matches!(c.attr("operator").unwrap_or("="), "=" | "empty") && !c.attr("value").unwrap_or("").contains(['*', '?']))
}
/// What all the branches ask of a column, as its filter, and the rest branch by branch.
fn split_xml(mut branches: Vec<Vec<Asked>>, r: (u32, u32, u32, u32), dxf: &mut dyn FnMut(Option<&str>) -> u32, left: &mut usize) -> Option<(String, String)> {
    let mut common: Vec<(u32, bool, Vec<&Node>)> = vec![];
    if branches.len() > 1 {
        let others: Vec<HashSet<(u32, u32)>> = branches[1..].iter().map(|b| b.iter().map(|c| (c.col, c.what)).collect()).collect();
        let mut taken: HashMap<u32, u32> = HashMap::new();
        for c in &branches[0] {
            if !taken.contains_key(&c.col) && others.iter().all(|b| b.contains(&(c.col, c.what))) {
                taken.insert(c.col, c.what);
                common.push((c.col, true, vec![c.node]));
            }
        }
        branches.iter_mut().for_each(|b| b.retain(|c| taken.get(&c.col) != Some(&c.what)));
    }
    // A branch that asks for nothing else lets the rest go.
    let any = if branches.iter().any(Vec::is_empty) { String::new() } else { any_xml(&branches, r, dxf, *left)? };
    *left -= any.len();
    common.light_sort_by_key(|x| x.0);
    Some((columns_xml(common, dxf), any))
}
/// Each branch as the filter it would be alone. `None`: they take more than what is `left`.
fn any_xml(branches: &[Vec<Asked>], (f0, c0, f1, c1): (u32, u32, u32, u32), dxf: &mut dyn FnMut(Option<&str>) -> u32, left: usize) -> Option<String> {
    let mut area = String::new();
    cell(&mut area, f0, c0);
    area.push(':');
    cell(&mut area, f1, c1);
    let mut o = format!("<ext uri=\"{0}\"><ro:any xmlns:ro=\"{0}\">", ooxml::FILTER_ANY);
    for b in branches {
        o.push_str(&format!("<autoFilter ref=\"{area}\">"));
        for c in b {
            o.push_str(&columns_xml(vec![(c.col, true, vec![c.node])], dxf));
            if o.len() > left {
                return None;
            }
        }
        o.push_str("</autoFilter>");
    }
    o.push_str("</ro:any></ext>");
    Some(o).filter(|o| o.len() <= left)
}
fn columns_xml(by_col: Vec<(u32, bool, Vec<&Node>)>, dxf: &mut dyn FnMut(Option<&str>) -> u32) -> String {
    let mut o = String::new();
    for (k, y, cs) in by_col {
        let op = cs[0].attr("operator").unwrap_or("=");
        let icon_set: Vec<&str> = cs[0].all_items("filter-set-item").filter_map(|i| i.attr("value")).collect();
        let empty = |c: &&Node| c.attr("operator") == Some("empty");
        // A list of values: a set, or equal conditions joined by OR.
        let list = !icon_set.is_empty() || (cs.len() > 1 && !y && is_list(&cs));
        if op == "=" && list || (cs.len() > 1 && !y && cs.iter().any(empty) && list) {
            let mut vals: Vec<&str> = icon_set;
            if vals.is_empty() {
                vals = cs.iter().filter(|c| !empty(c)).filter_map(|c| c.attr("value")).collect();
            }
            let blank = if cs.iter().any(empty) || vals.contains(&"") { " blank=\"1\"" } else { "" };
            o.push_str(&format!("<filterColumn colId=\"{k}\"><filters{blank}>"));
            for v in vals {
                if v.is_empty() {
                    continue;
                }
                o.push_str(&format!("<filter val=\"{}\"/>", escaped(v)));
            }
            o.push_str("</filters></filterColumn>");
            continue;
        }
        if let Some(x) = super::color_filter::xlsx(k, cs[0], dxf) {
            o.push_str(&x);
            continue;
        }
        if cs.len() == 1 {
            let n = cs[0].attr("value").and_then(|v| v.trim().parse::<f64>().ok()).filter(|n| *n > 0.);
            let top = match op.to_ascii_lowercase().as_str() {
                "top values" => Some(""),
                "bottom values" => Some(" top=\"0\""),
                "top percent" => Some(" percent=\"1\""),
                "bottom percent" => Some(" top=\"0\" percent=\"1\""),
                _ => None,
            };
            if let (Some(t), Some(n)) = (top, n) {
                o.push_str(&format!("<filterColumn colId=\"{k}\"><top10{t} val=\"{n}\"/></filterColumn>"));
                continue;
            }
        }
        let mut cf = String::new();
        for c in cs.iter().take(2) {
            let v = c.attr("value").unwrap_or("");
            let (op, val) = match c.attr("operator").unwrap_or("=") {
                "=" => ("equal", v.to_string()),
                "!=" => ("notEqual", v.to_string()),
                "<" => ("lessThan", v.to_string()),
                ">" => ("greaterThan", v.to_string()),
                "<=" => ("lessThanOrEqual", v.to_string()),
                ">=" => ("greaterThanOrEqual", v.to_string()),
                // ODF's names, and the short ones older versions of this program wrote.
                "contains" => ("equal", format!("*{v}*")),
                "does-not-contain" | "!contains" => ("notEqual", format!("*{v}*")),
                "begins-with" | "begins" => ("equal", format!("{v}*")),
                "does-not-begin-with" | "!begins" => ("notEqual", format!("{v}*")),
                "ends-with" | "ends" => ("equal", format!("*{v}")),
                "does-not-end-with" | "!ends" => ("notEqual", format!("*{v}")),
                "empty" => ("equal", String::new()),
                "!empty" => ("notEqual", String::new()),
                _ => continue,
            };
            cf.push_str(&format!("<customFilter operator=\"{op}\" val=\"{}\"/>", escaped(&val)));
        }
        if !cf.is_empty() {
            let y = if cs.len() > 1 && y { " and=\"1\"" } else { "" };
            o.push_str(&format!("<filterColumn colId=\"{k}\"><customFilters{y}>{cf}</customFilters></filterColumn>"));
        }
    }
    o
}

/// A filter tree as OR of ANDs of conditions. `None`: more branches, or conditions in them all, than
/// anyone writes.
fn branches(n: &Node, depth: u32) -> Option<Vec<Vec<&Node>>> {
    const MAX: usize = 64;
    const MAX_CONDITIONS: usize = 1 << 16;
    if n.is("filter-condition") {
        return Some(vec![vec![n]]);
    }
    if depth > 16 {
        return None;
    }
    let children = n.children.iter().filter(|h| h.is("filter-condition") || h.is("filter-and") || h.is("filter-or"));
    if n.is("filter-or") {
        let mut v: Vec<Vec<&Node>> = vec![];
        let mut conditions = 0;
        for h in children {
            let r = branches(h, depth + 1)?;
            conditions += r.iter().map(Vec::len).sum::<usize>();
            v.extend(r);
            if v.len() > MAX || conditions > MAX_CONDITIONS {
                return None;
            }
        }
        return Some(v);
    }
    // `filter` and `filter-and`.
    let mut v: Vec<Vec<&Node>> = vec![vec![]];
    let mut conditions = 0;
    for h in children {
        let mut r = branches(h, depth + 1)?;
        if r.is_empty() {
            continue;
        }
        conditions = conditions * r.len() + v.len() * r.iter().map(Vec::len).sum::<usize>();
        if v.len() * r.len() > MAX || conditions > MAX_CONDITIONS {
            return None;
        }
        match &mut r[..] {
            [one] => v.iter_mut().for_each(|a| a.extend_from_slice(one)),
            _ => v = v.iter().flat_map(|a| r.iter().map(move |b| a.iter().chain(b).copied().collect())).collect(),
        }
    }
    Some(v)
}

/// ODF validation to `dataValidation`.
/// How the keyboard of Chinese, Japanese or Korean starts in a cell.
pub(super) const IME: [&str; 10] = ["off", "on", "disabled", "hiragana", "fullKatakana", "halfKatakana", "fullAlpha", "halfAlpha", "fullHangul", "halfHangul"];

/// The kept conditions of a filter, if it is still over that range.
fn own_filter(own: &Own, r: (u32, u32, u32, u32)) -> Option<String> {
    let mut at = String::new();
    cell(&mut at, r.0, r.1);
    if (r.0, r.1) != (r.2, r.3) {
        at.push(':');
        cell(&mut at, r.2, r.3);
    }
    excel_kept::filter_of(own, &at)
}

fn validation_xml(v: &Node, sqref: &str) -> Option<String> {
    // With no condition it only has a message.
    let cond = v.attr("condition").or_else(|| v.child("help-message").map(|_| ""))?;
    let cond = cond.split_once(':').filter(|(p, _)| !p.contains('(')).map_or(cond, |x| x.1);
    let only_message = cond.trim().is_empty();
    // The kind goes before the comparison; the texts of a list may have an "and" too.
    let parts: Vec<&str> = match cond.split_once("() and ") {
        Some((k, c)) if !k.contains('(') => vec![k.trim(), c.trim()],
        _ => vec![cond.trim()],
    };
    let (mut kind, mut op, mut f1, mut f2) = ("", "", None, None);
    let inside = |s: &str, n: &str| s.strip_prefix(n).and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')')).map(String::from);
    for p in &parts {
        if let Some(l) = inside(p, "cell-content-is-in-list") {
            kind = "list";
            let args = arguments(&commas(&l));
            let all_strings = args.iter().all(|a| a.trim().starts_with('"') && a.trim().ends_with('"'));
            if all_strings {
                let v: Vec<String> = args.iter().map(|a| a.trim()).map(|a| a.strip_prefix('"').and_then(|a| a.strip_suffix('"')).unwrap_or(a).replace("\"\"", "\"")).collect();
                f1 = Some(super::long_validations::list(&v));
            } else {
                f1 = Some(fx(&l)?);
            }
        } else if p.starts_with("cell-content-is-whole-number") {
            kind = "whole";
        } else if p.starts_with("cell-content-is-decimal-number") {
            kind = "decimal";
        } else if p.starts_with("cell-content-is-date") {
            kind = "date";
        } else if p.starts_with("cell-content-is-time") {
            kind = "time";
        } else if let Some(r) = inside(p, "is-true-formula") {
            kind = "custom";
            f1 = Some(fx(&r)?);
        } else {
            let (base, len) = match p.strip_prefix("cell-content-text-length") {
                Some(r) => (r, true),
                None => (p.strip_prefix("cell-content").unwrap_or(p), false),
            };
            if len {
                kind = "textLength";
            }
            let base = base.trim_start_matches("()");
            if let Some(r) = inside(base, "-is-between").or_else(|| inside(base, "-is-not-between")) {
                op = if base.starts_with("-is-not") { "notBetween" } else { "between" };
                let a = arguments(&commas(&r));
                f1 = Some(fx(a.first()?)?);
                f2 = Some(fx(a.get(1)?)?);
            } else {
                for (s, n) in [("<=", "lessThanOrEqual"), (">=", "greaterThanOrEqual"), ("!=", "notEqual"), ("<", "lessThan"), (">", "greaterThan"), ("=", "equal")] {
                    if let Some(r) = base.strip_prefix(s) {
                        op = n;
                        f1 = Some(fx(r)?);
                        break;
                    }
                }
            }
        }
    }
    if only_message {
        kind = "none";
    }
    if kind.is_empty() {
        return None;
    }
    let mut o = format!("<dataValidation type=\"{kind}\"");
    if !op.is_empty() && kind != "list" && kind != "custom" {
        o.push_str(&format!(" operator=\"{op}\""));
    }
    if let Some(m) = v.attr("ro:ime").filter(|m| IME.contains(m)) {
        o.push_str(&format!(" imeMode=\"{m}\""));
    }
    if v.attr("allow-empty-cell") != Some("false") {
        o.push_str(" allowBlank=\"1\"");
    }
    // LibreOffice writes «no».
    if matches!(v.attr("display-list"), Some("none" | "no")) {
        o.push_str(" showDropDown=\"1\"");
    }
    if let Some(a) = v.child("help-message") {
        if a.attr("display") == Some("true") {
            o.push_str(" showInputMessage=\"1\"");
        }
        if let Some(t) = a.attr("title") {
            o.push_str(&format!(" promptTitle=\"{}\"", escaped(&in_attribute(t))));
        }
        let t = paragraphs(a);
        if !t.is_empty() {
            o.push_str(&format!(" prompt=\"{}\"", escaped(&in_attribute(&t))));
        }
    }
    if let Some(e) = v.child("error-message") {
        if e.attr("display") == Some("true") {
            o.push_str(" showErrorMessage=\"1\"");
        }
        match e.attr("message-type") {
            Some("warning") => o.push_str(" errorStyle=\"warning\""),
            Some("information") => o.push_str(" errorStyle=\"information\""),
            _ => {}
        }
        if let Some(t) = e.attr("title") {
            o.push_str(&format!(" errorTitle=\"{}\"", escaped(&in_attribute(t))));
        }
        let t = paragraphs(e);
        if !t.is_empty() {
            o.push_str(&format!(" error=\"{}\"", escaped(&in_attribute(&t))));
        }
    }
    o.push_str(&format!(" sqref=\"{sqref}\">"));
    if let Some(f) = f1 {
        o.push_str(&format!("<formula1>{}</formula1>", escaped(&f)));
    }
    if let Some(f) = f2 {
        o.push_str(&format!("<formula2>{}</formula2>", escaped(&f)));
    }
    o.push_str("</dataValidation>");
    Some(o)
}

/// Comments and their VML drawing (Excel does not show comments without it).
fn comments_xml(h: &Sheet, escape_x: impl Fn(&str) -> std::borrow::Cow<'_, str>) -> (String, String) {
    let v = &h.comments;
    let columns = v.iter().any(|x| x.5.is_some()).then(|| super::notes::Columns::new(h.cols.iter().map(|c| (c.begin, c.end, if c.hidden { 0. } else { c.width.unwrap_or(DEFAULT_WIDTH) })), DEFAULT_WIDTH));
    let mut authors: Vec<&str> = vec![];
    let mut list = String::new();
    let mut vml = String::from("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>");
    for (i, (f, c, author, text, visible, place)) in v.iter().enumerate() {
        let (place, anchor) = super::notes::to_vml(place.as_ref(), |x, y| (columns.as_ref().map_or((0, 0.), |c| c.at(x)), Ods::row_at(h, y)));
        let a = match authors.iter().position(|x| x == author) {
            Some(a) => a,
            None => {
                authors.push(author);
                authors.len() - 1
            }
        };
        let mut r = String::new();
        cell(&mut r, *f, *c);
        let look = h.note_looks.get(&(*f, *c));
        let date = h.note_dates.get(&(*f, *c)).map(|d| format!(" ro:date=\"{}\"", escaped(d))).unwrap_or_default();
        list.push_str(&match look.and_then(|l| l.letters.as_ref()) {
            Some(x) => format!("<comment ref=\"{r}\" authorId=\"{a}\"{date}><text>{x}</text></comment>"),
            None => format!("<comment ref=\"{r}\" authorId=\"{a}\"{date}><text><t xml:space=\"preserve\">{}</t></text></comment>", escaped(&escape_x(text))),
        });
        let paint = look.and_then(|l| l.paint.as_deref()).unwrap_or("ffffe1");
        let said = look.map_or("", |l| &l.said);
        vml.push_str(&format!(
            "<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t202\" style=\"position:absolute;{place};z-index:{};visibility:{}\" fillcolor=\"#{paint}\" o:insetmode=\"auto\"><v:fill color2=\"#{paint}\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/>{anchor}{said}<x:AutoFill>False</x:AutoFill><x:Row>{f}</x:Row><x:Column>{c}</x:Column>{}</x:ClientData></v:shape>",
            1025 + i,
            i + 1,
            if *visible { "visible" } else { "hidden" },
            if *visible { "<x:Visible/>" } else { "" }
        ));
    }
    vml.push_str("</xml>");
    let ours = if h.note_dates.is_empty() { "" } else { super::protection::NS_XLSX };
    let mut o = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"{ours}><authors>");
    for a in authors {
        o.push_str(&format!("<author>{}</author>", escaped(a)));
    }
    o.push_str(&format!("</authors><commentList>{list}</commentList></comments>"));
    (o, vml)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_and_times() {
        assert_eq!(date_serial("2024-03-15", false), Some(45366.));
        assert_eq!(date_serial("1899-12-30T12:00:00", false), Some(0.5));
        assert_eq!(date_serial("1904-01-02", true), Some(1.));
        // Years that overflowed the day arithmetic.
        for d in ["9223372036854775807-01-01", "-9223372036854775807-12-31", "1000000-01-01"] {
            assert_eq!(date_serial(d, false), None, "{d}");
        }
        for d in ["999999-12-31", "-999999-01-01"] {
            assert!(date_serial(d, false).is_some_and(f64::is_finite), "{d}");
        }
        assert_eq!(date_serial("2023-12-23T18:08:47.04", false), Some(45283.7561));
        // As LibreOffice writes it.
        assert_eq!(time_serial("PT241874H18M40.320000000S"), Some(10078.0963));
        assert_eq!(time_serial("PT12H00M00S"), Some(0.5));
        assert_eq!(time_serial("PT36H"), Some(1.5));
        assert_eq!(time_serial("-PT6H"), Some(-0.25));
        assert!(time_serial("12:00").is_none());
    }
    #[test]
    fn borders() {
        assert_eq!(border("0.06pt solid #000000"), Some(("thin", Some(" rgb=\"FF000000\"".into()))));
        assert_eq!(border("2.5pt dashed #ff0000").map(|b| b.0), Some("mediumDashed"));
        assert_eq!(border("none"), None);
    }
}
/// A text in an attribute, with its line breaks as Excel writes them: plain ones are read as spaces.
pub(super) fn in_attribute(t: &str) -> String {
    ooxml::escape_x(t).replace('\n', "_x000a_")
}
