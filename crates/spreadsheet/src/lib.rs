//! Compact model of an Excel workbook, read-only.
pub mod accessibility;
mod apart;
pub mod parse;
use ooxml::light_sort::LightSort as _;
pub use ooxml::key;
pub mod protection;
pub mod names;
pub mod pages;
pub mod header_footer;
pub mod logos;
pub mod controls;
mod carried_rules;
mod controls_edit;
mod diagram_edit;
mod controls_move;
mod embedded_edit;
pub mod signature_line;
pub mod catalog;
pub mod r1c1;
mod help;
pub mod wizard;
pub mod autoinput;
pub mod place;
pub mod split;
pub mod fill;
pub mod sort_options;
mod sheet_copy;
mod sheet_dots;
mod sheet_span;
pub mod shape_copy;
pub mod equations;
mod sheet_import;
mod sheet_shell;
pub mod sheet_extras;
pub mod conditional;
pub mod rules;
pub mod labels;
pub mod sparklines;
pub mod validation;
mod chart_caches;
pub mod chart_link;
mod chart_names;
mod followers;
mod linked_text;
mod chart_place;
pub use chart_place::ChartAt;
pub mod edit_chart;
pub mod chart_advice;
pub mod rich;
pub mod records;
pub mod calculation;
pub mod books;
pub mod brought;
pub mod brought_edit;
#[cfg(test)]
mod brought_tests;
#[cfg(test)]
mod modern_charts_tests;
#[cfg(test)]
mod grouped_charts_tests;
#[cfg(test)]
mod sheet_group_tests;
pub use rich::Run;
pub mod joints;
pub mod notes;
pub mod threads;
pub mod links;
pub mod paste;
pub mod tabs;
pub mod data;
pub mod csv;
pub mod outward;
mod csv_save;
pub mod csv_reading;
mod csv_values;
pub mod clip_table;
pub mod pivot;
pub mod outline;
mod auto_outline;
pub mod forecast_sheet;
pub mod subtotals;
pub mod merging;
pub mod goal;
mod painted;
mod pivot_edit;
mod pivot_kept;
mod pivot_details;
mod pivot_layout;
mod pivot_points;
mod pivot_styles;
mod places;
mod plain;
pub use pivot_edit::{PivotsAgain, Target};
mod in_place;
mod bulk;
mod later;
mod marks;
mod order_rows;
mod along;
#[cfg(test)]
mod sort_tests;
#[cfg(test)]
mod pasted_links_tests;
mod inherit;
mod insert_format;
pub mod input;
pub mod styles;
pub mod eval;
pub mod flash_fill;
mod formula_steps;
pub mod functions;
mod reader;
mod row;
mod shared;
use shared::Shared;
pub(crate) use row::Row;
pub mod arrays;
mod arrays_edit;
mod metadata;
pub mod changes;
pub mod objects;
pub mod objects_copy;
pub mod objects_group;
pub mod objects_listed;
pub mod objects_many;
pub mod recalc;
pub mod edit;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod any_edits_tests;
#[cfg(test)]
mod never_hangs_tests;
#[cfg(test)]
mod names_moved_tests;
#[cfg(test)]
mod moved_at_random_tests;
#[cfg(test)]
mod arrays_tests;
#[cfg(test)]
mod computed_tests;
#[cfg(test)]
mod locale_tests;
#[cfg(test)]
mod locale_more_tests;
mod stylize;
mod structure;
pub mod filter;
pub mod filter_dates;
pub mod filter_more;
pub mod standard_filter;
pub mod shape_text;
pub mod shape_write;
pub mod shape_words;
pub mod shapes;
pub mod sparklines_edit;
pub mod special;
pub mod watch;
mod tail;
pub mod data_table;
pub mod scenarios;
pub mod consolidate;
pub mod solver;
pub mod analysis;
pub mod autoformat;
pub mod table_styles;
pub mod tables;
mod tables_edit;
mod table_charts;
pub mod theme_edit;
mod tables_ods;
mod list_totals;
mod lists_grow;
mod tables_rows;
pub mod pivot_charts;
pub mod slicers;
mod slicers_edit;
mod own_styles;
pub mod pivot_look;
pub mod slicer_styles;
pub mod timelines;
pub use tables_edit::{first_totals, Settings as TableSettings};
pub use tables_ods::{for_ods, for_ods_and};
pub use slicers_edit::Of;
pub mod handy;
pub mod tidy;
pub mod quick;
pub mod trace;
pub mod views;
mod rest;
pub mod areas;
pub mod blank;
pub mod cameras;
pub mod cells;
pub mod census;
pub mod allowed_ranges;
mod text_numbers;
mod titles;
pub mod cell_pictures;
mod cell_pictures_put;
mod checkboxes;
pub mod chunks;
pub use stylize::{Restyle, BorderSide};
pub use stylize::cell_styles;
pub mod dump;
mod old_texts;

use styles::{HAlign, Styles};
use ooxml::format::{general, Formatted, Format};
use ooxml::chart::Chart;
use ooxml::theme::Color;
pub use ooxml::Error;
use std::sync::Arc;

pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 16_384;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Blank,
    Num,
    /// Index into the shared strings.
    SharedStr,
    /// Offset (40 bits) and length (24 bits) in `Sheet::texts`.
    Inline,
    Bool,
    Error,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub(crate) datum: u64,
    pub col: u16,
    pub style: u16,
    pub kind: Kind,
    pub formula: bool,
}

/// Range with both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub f0: u32,
    pub c0: u32,
    pub f1: u32,
    pub c1: u32,
}
impl Range {
    pub fn contains(&self, f: u32, c: u32) -> bool {
        f >= self.f0 && f <= self.f1 && c >= self.c0 && c <= self.c1
    }
    pub fn read(s: &str) -> Option<Range> {
        let s = s.rsplit('!').next()?;
        let (a, b) = s.split_once(':').unwrap_or((s, s));
        let (a, b) = (cell_ref(a)?, cell_ref(b)?);
        Some(Range { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) })
    }
    /// How many it has.
    pub fn cells(&self) -> u64 {
        (self.f1 - self.f0 + 1) as u64 * (self.c1 - self.c0 + 1) as u64
    }
    /// `B2:C5`, or `B2` if it is a single cell.
    pub fn a1(&self) -> String {
        let a = format!("{}{}", letters(self.c0), self.f0 + 1);
        if (self.f0, self.c0) == (self.f1, self.c1) { a } else { format!("{a}:{}{}", letters(self.c1), self.f1 + 1) }
    }
    pub fn is_single(&self) -> bool {
        (self.f0, self.c0) == (self.f1, self.c1)
    }
    pub fn single(f: u32, c: u32) -> Range {
        Range { f0: f, c0: c, f1: f, c1: c }
    }
    pub fn list(s: &str) -> Vec<Range> {
        s.split_whitespace().filter_map(Range::read).collect()
    }
}

/// `$B$3` gives (2, 1). Indexes from zero.
pub fn cell_ref(s: &str) -> Option<(u32, u32)> {
    cell_ref_of(s.as_bytes())
}
/// The same, as it comes in a file.
pub(crate) fn cell_ref_of(s: &[u8]) -> Option<(u32, u32)> {
    // As they are written in a file: up to three capital letters and seven figures, which fit in any case.
    let (mut n, mut c) = (0, 0);
    while let Some(b) = s.get(n).filter(|b| b.is_ascii_uppercase() && n < 3) {
        c = c * 26 + (b - b'A') as u32 + 1;
        n += 1;
    }
    if n > 0 && (n + 1..=n + 7).contains(&s.len()) {
        let (mut f, mut i) = (0, n);
        while let Some(x) = s.get(i).map(|b| b.wrapping_sub(b'0')).filter(|x| *x < 10) {
            f = f * 10 + x as u32;
            i += 1;
        }
        if i == s.len() {
            return (f > 0 && c <= MAX_COLS && f <= MAX_ROWS).then(|| (f - 1, c - 1));
        }
    }
    // Past this they are out of the sheet however they go on.
    const TOO_FAR: u64 = 1 << 40;
    let (mut c, mut f) = (0u64, 0u64);
    for b in s {
        match b {
            b'0'..=b'9' => f = (f * 10 + (b - b'0') as u64).min(TOO_FAR),
            b'A'..=b'Z' | b'a'..=b'z' if f == 0 => c = (c * 26 + ((b | 32) - b'a') as u64 + 1).min(TOO_FAR),
            b'$' => {}
            _ => return None,
        }
    }
    (c > 0 && f > 0 && c <= MAX_COLS as u64 && f <= MAX_ROWS as u64).then(|| (f as u32 - 1, c as u32 - 1))
}

pub fn letters(mut c: u32) -> String {
    let mut v = vec![];
    loop {
        v.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    v.reverse();
    String::from_utf8(v).unwrap_or_default()
}

/// Sizes of rows or columns: a default value and spans that differ. In pixels at 96 dpi.
#[derive(Clone, Debug)]
pub struct Axis {
    pub default: f64,
    /// (start, end excluded, size, start position)
    runs: Vec<(u32, u32, f32, f64)>,
}
/// Whether an axis of a chart leaves its format to its cells.
fn is_linked(a: &ooxml::chart::Axis) -> bool {
    a.linked || a.format.as_deref().is_none_or(|f| f == "General")
}

impl Axis {
    pub fn new(default: f64, mut t: Vec<(u32, u32, f32)>) -> Axis {
        t.light_sort_by_key(|x| x.0);
        let mut e = Axis { default, runs: Vec::with_capacity(t.len()) };
        for (a, b, s) in t {
            let a = a.max(e.runs.last().map_or(0, |x| x.1));
            if b <= a {
                continue;
            }
            if let Some(u) = e.runs.last_mut() {
                if u.1 == a && u.2 == s {
                    u.1 = b;
                    continue;
                }
            }
            let p = e.pos(a);
            e.runs.push((a, b, s, p));
        }
        e.runs.shrink_to_fit();
        e
    }
    /// Spans with their own size: start, end excluded and size.
    pub fn list(&self) -> impl Iterator<Item = (u32, u32, f32)> + '_ {
        self.runs.iter().map(|t| (t.0, t.1, t.2))
    }
    /// Changes the size from `a` to `b`, both included.
    pub fn set(&mut self, a: u32, b: u32, s: f32) {
        let mut v = vec![(a, b + 1, s)];
        for (x, y, t) in self.list() {
            v.push((x, y.min(a), t));
            v.push((x.max(b + 1), y, t));
        }
        v.retain(|t| t.0 < t.1);
        *self = Axis::new(self.default, v);
    }
    /// The size of its own that `i` has, if it has one.
    pub(crate) fn own(&self, i: u32) -> Option<f32> {
        let k = self.runs.partition_point(|t| t.0 <= i);
        k.checked_sub(1).map(|k| self.runs[k]).filter(|t| i < t.1).map(|t| t.2)
    }
    /// From `a` to `b`, both included, have the usual size again.
    pub(crate) fn clear(&mut self, a: u32, b: u32) {
        let v = self.list().flat_map(|(x, y, t)| [(x, y.min(a), t), (x.max(b + 1), y, t)]).filter(|t| t.0 < t.1).collect();
        *self = Axis::new(self.default, v);
    }
    /// A number that says whether its sizes are the same.
    pub fn stamp(&self) -> u64 {
        let one = |k: u64, x: u64| (k ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.runs.iter().fold(self.default.to_bits(), |k, t| one(one(k, (t.0 as u64) << 32 | t.1 as u64), t.2.to_bits() as u64))
    }
    pub fn pos(&self, i: u32) -> f64 {
        let k = self.runs.partition_point(|t| t.0 <= i);
        match k.checked_sub(1).map(|k| self.runs[k]) {
            None => i as f64 * self.default,
            Some((a, b, s, p)) if i <= b => p + (i - a) as f64 * s as f64,
            Some((a, b, s, p)) => p + (b - a) as f64 * s as f64 + (i - b) as f64 * self.default,
        }
    }
    pub fn size(&self, i: u32) -> f64 {
        let k = self.runs.partition_point(|t| t.0 <= i);
        match k.checked_sub(1).map(|k| self.runs[k]) {
            Some((_, b, s, _)) if i < b => s as f64,
            _ => self.default,
        }
    }
    /// Visible index that contains position `x`.
    pub fn index(&self, x: f64, max: u32) -> u32 {
        let (mut a, mut b) = (0, max);
        while a < b {
            let m = (a + b) / 2;
            if self.pos(m + 1) > x {
                b = m;
            } else {
                a = m + 1;
            }
        }
        a.min(max.saturating_sub(1))
    }
}

impl Sheet {
    /// Whether somebody gave its width to a column.
    pub fn holds_width(&self, c: u32) -> bool {
        self.held_widths.get(self.held_widths.partition_point(|x| x.1 < c)).is_some_and(|x| x.0 <= c)
    }
    /// From `a` to `b`, both included, the width is by hand, or no longer.
    pub(crate) fn hold_widths(&mut self, a: u32, b: u32, held: bool) {
        let mut v: Vec<(u32, u32)> = vec![];
        for (x, y) in std::mem::take(&mut self.held_widths) {
            if y < a || x > b {
                v.push((x, y));
                continue;
            }
            if x < a {
                v.push((x, a - 1));
            }
            if y > b {
                v.push((b + 1, y));
            }
        }
        if held {
            v.push((a, b));
        }
        v.light_sort();
        // Those side by side are one.
        for x in v {
            match self.held_widths.last_mut() {
                Some(u) if u.1 + 1 == x.0 => u.1 = x.1,
                _ => self.held_widths.push(x),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Formula {
    Own(Box<str>),
    Shared(u32),
}

#[derive(Clone, Debug)]
pub struct Link {
    pub range: Range,
    pub target: String,
    /// What is read with the pointer over it; empty if nothing was written for it.
    pub tip: String,
    /// The text that the file says it shows, which goes along with it when it is copied or moved.
    pub display: String,
}

#[derive(Clone, Debug)]
pub enum Content {
    Image(Picture),
    Chart(Arc<Chart>),
    Shape(Box<shapes::Shape>),
    /// Shapes and pictures of a group or of a SmartArt, each with its box as parts of the whole.
    Group(Arc<Group>),
    Slicer(Arc<slicers::Slicer>),
    Other(String),
}
/// Where a whole shape, picture or group leads, apart from the links of its text.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectLink {
    /// An address, or a place of the workbook as `#Sheet!A1`.
    pub target: Arc<str>,
    /// What is read with the pointer over it; empty if nothing was written for it.
    pub tip: String,
}
impl ObjectLink {
    /// That of `sp`, `cxnSp`, `pic` or `grpSp`, as the relationships of its drawing say. Those that run something
    /// have an action, and are not links.
    pub(crate) fn read(x: &ooxml::xml::Node, rels: &ooxml::Relationships) -> Option<Arc<ObjectLink>> {
        let h = x.children.iter().find(|c| c.name.starts_with("nv"))?.child("cNvPr")?.child("hlinkClick")?;
        if h.attr("action").is_some_and(|a| !a.trim().is_empty()) {
            return None;
        }
        let r = rels.get(h.rel("id")?).filter(|r| r.kind == "hyperlink" && (r.external || r.target.starts_with('#')))?;
        Some(Arc::new(ObjectLink { target: r.target.as_str().into(), tip: h.attr("tooltip").unwrap_or_default().chars().take(255).collect() }))
    }
}
impl Content {
    pub fn link(&self) -> Option<&Arc<ObjectLink>> {
        match self {
            Content::Shape(s) => s.link.as_ref(),
            Content::Image(p) => p.link.as_ref(),
            Content::Group(g) => g.link.as_ref(),
            _ => None,
        }
    }
}
/// What a group has, before turning all of it over and then around its centre.
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub members: Vec<([f32; 4], Content)>,
    pub flip: (bool, bool),
    /// In degrees, clockwise. A SmartArt has none: it cannot be turned.
    pub turn: Option<f32>,
    pub link: Option<Arc<ObjectLink>>,
}
impl std::ops::Deref for Group {
    type Target = Vec<([f32; 4], Content)>;
    fn deref(&self) -> &Self::Target {
        &self.members
    }
}
impl Group {
    /// Each one with its box, for a group in that one, and turned with it.
    pub fn placed(&self, [x, y, w, h]: [f32; 4]) -> impl Iterator<Item = ([f32; 4], std::borrow::Cow<'_, Content>)> {
        let how = (self.turn.unwrap_or(0.), self.flip);
        self.members.iter().map(move |(p, c)| {
            let b = [x + p[0] * w, y + p[1] * h, p[2] * w, p[3] * h];
            if how == (0., (false, false)) {
                return (b, std::borrow::Cow::Borrowed(c));
            }
            let stood = |own| ooxml::smartart::stood(b, own, [x, y, w, h], how);
            match c {
                Content::Shape(s) => {
                    let (b, rotation, flip) = stood((s.rotation, s.flip));
                    (b, std::borrow::Cow::Owned(Content::Shape(shapes::Shape { rotation, flip, ..shapes::Shape::clone(s) }.into())))
                }
                Content::Image(p) => {
                    let (b, turn, flip) = stood((p.turn, p.flip));
                    (b, std::borrow::Cow::Owned(Content::Image(Picture { turn, flip, ..p.clone() })))
                }
                c => (stood((0., (false, false))).0, std::borrow::Cow::Borrowed(c)),
            }
        })
    }
}
/// A picture: its bytes, and how it is shown.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub data: Arc<Vec<u8>>,
    /// Part hidden on the left, top, right and bottom.
    pub crop: [f32; 4],
    pub look: ooxml::picture::Look,
    /// For who cannot see it.
    pub description: String,
    /// Turned over, in its box, and then turned that many degrees about its centre, clockwise.
    pub flip: (bool, bool),
    pub turn: f32,
    pub link: Option<Arc<ObjectLink>>,
    /// The cells it shows, if it is a live picture of some.
    pub camera: Option<Arc<cameras::Camera>>,
    /// What is seen in its place, if it is outside of the book and nobody has read it.
    pub outside: Option<Arc<str>>,
    /// Its background and its border, as those of a rectangle, if it has any.
    pub frame: Option<Arc<shapes::Shape>>,
}
impl Picture {
    /// What is painted before it, and what is painted after.
    pub fn behind(&self) -> Option<shapes::Shape> {
        let s = self.frame.as_ref().filter(|s| s.fill.is_some())?;
        Some(shapes::Shape { border: None, ..self.stands(s) })
    }
    pub fn around(&self) -> Option<shapes::Shape> {
        let s = self.frame.as_ref().filter(|s| s.border.is_some())?;
        Some(shapes::Shape { fill: None, ..self.stands(s) })
    }
    fn stands(&self, s: &shapes::Shape) -> shapes::Shape {
        shapes::Shape { flip: self.flip, rotation: self.turn, ..s.clone() }
    }
    pub fn new(data: Arc<Vec<u8>>) -> Picture {
        Picture { data, ..Picture::default() }
    }
}
impl std::ops::Deref for Picture {
    type Target = Vec<u8>;
    fn deref(&self) -> &Vec<u8> {
        &self.data
    }
}
/// Position in cells plus offset in pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct Point {
    pub col: u32,
    pub dx: f64,
    pub row: u32,
    pub dy: f64,
}
#[derive(Clone, Copy, Debug)]
pub enum Anchor {
    /// Moves and changes its size with the cells.
    TwoCell(Point, Point),
    /// Moves with its cell and keeps its size.
    OneCell(Point, f64, f64),
    /// Stays there whatever the cells do: left, top, width and height in pixels.
    Absolute(f64, f64, f64, f64),
    /// Between two cells and turned so much that it lies on its side: the cells, as in the file, are those of
    /// the box with its width and its height exchanged, and it is that one that grows with them.
    OnSide(Point, Point),
    /// Lying on its side, it moves with the cell where that box begins, and keeps its size: that of before
    /// turning it.
    OneCellOnSide(Point, f64, f64),
}
#[derive(Clone, Debug)]
pub struct Object {
    pub anchor: Anchor,
    pub content: Content,
    /// Which child of the drawing it is.
    pub(crate) n: usize,
    /// A SmartArt: what is in it is not in the drawing.
    pub(crate) art: bool,
    /// It is neither seen nor printed, and stays in its place.
    pub hidden: bool,
}

/// An Excel table (ListObject): a range with a name, named columns and a style.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    pub id: u32,
    pub columns: Vec<String>,
    /// Id of each column in the file: it stays when others are inserted or removed.
    pub(crate) column_ids: Vec<u32>,
    /// What the totals row shows under each column, in the order of `columns`.
    pub totals_row: Vec<tables::Total>,
    /// Formula of each column that is computed for every row, if it is one.
    pub calculated: Vec<Option<String>>,
    pub range: Range,
    pub header: bool,
    pub totals: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
    pub first_column: bool,
    pub last_column: bool,
    /// Name of its style (`TableStyleMedium2`); none, plain.
    pub style: Option<String>,
    /// Its own autofilter: the buttons in its header and what they hide.
    pub filter: Option<filter::Filter>,
    /// Its part in the package.
    pub(crate) part: String,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableStyleIntensity {
    Light,
    Media,
    Dark,
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub name: String,
    pub hidden: bool,
    pub loaded: bool,
    pub(crate) rows: Shared<Vec<Row>>,
    pub(crate) cells: Shared<Vec<Cell>>,
    pub(crate) texts: Shared<String>,
    /// What is around its rows in the part it was read from, if they are many.
    pub(crate) shell: Option<Arc<later::Shell>>,
    /// Formulas that cannot be computed: they show their text.
    pub(crate) no_value: std::collections::BTreeSet<(u32, u32)>,
    /// Formulas that fill several cells at once.
    pub(crate) arrays: arrays::Arrays,
    /// Multiple operations.
    pub data_tables: Vec<data_table::DataTable>,
    pub scenarios: Vec<scenarios::Scenario>,
    pub(crate) formulas: Shared<Vec<(u32, u16, Formula)>>,
    pub(crate) bases: std::collections::HashMap<u32, (u32, u16, Box<str>)>,
    pub(crate) col_styles: Vec<(u32, u32, u16)>,
    /// Empty cells of the file without a style, where nothing else had one (the first `MAX_BARE`):
    /// they would hide the style given later to their column or their row.
    pub(crate) bare: Arc<Vec<(u32, u16)>>,
    pub height: Axis,
    /// Height of the rows of the file that do not say it, when those that are not in it are hidden.
    pub(crate) listed_height: Option<f32>,
    /// Rows the user gave a height to.
    pub(crate) fixed_heights: Vec<u32>,
    pub width: Axis,
    pub merged: Vec<Range>,
    /// Check boxes, buttons and lists over the cells.
    pub controls: Arc<Vec<controls::Control>>,
    pub conditional: Vec<conditional::CfRule>,
    pub validations: Vec<validation::Validation>,
    /// Sparklines, by cell.
    pub sparklines: Vec<sparklines::Sparkline>,
    pub links: Vec<Link>,
    /// Comments by cell, in order.
    pub comments: std::collections::BTreeMap<(u32, u32), String>,
    /// Those with answers; what they say is in `comments` too.
    pub threads: std::collections::BTreeMap<(u32, u32), Arc<threads::Thread>>,
    /// Notes that are always visible, not only on hover.
    pub visible_notes: std::collections::BTreeSet<(u32, u32)>,
    pub objects: Vec<Object>,
    /// Some live picture is written as Excel does: see `cameras`.
    pub(crate) old_cameras: bool,
    pub tables: Vec<Table>,
    /// Frozen rows and columns.
    pub frozen: (u32, u32),
    /// Split window: height of the top panes and width of the left ones, in sheet pixels.
    pub division: (f32, f32),
    pub panes: split::Panes,
    /// The first cell in view: that of the top left pane, if the window is split.
    pub origin: (u32, u32),
    /// The cell that was active when it was saved, if the file says it.
    pub cursor: Option<(u32, u32)>,
    pub gridlines: bool,
    /// The view shows the letters and numbers of columns and rows.
    pub headers: bool,
    /// The view shows the zeros.
    pub zeros: bool,
    /// Cells show their formulas instead of the results.
    pub show_formulas: bool,
    /// Column A on the right (`sheetView rightToLeft`).
    pub rtl: bool,
    pub zoom: f32,
    /// Seen by pages, as it is printed (`sheetView view="pageLayout"`).
    pub page_layout: bool,
    pub tab_color: Option<Color>,
    pub filter: Option<filter::Filter>,
    /// Height the hidden rows had.
    pub(crate) previous_heights: std::collections::BTreeMap<u32, f32>,
    /// The list, with its titles, whose rows an advanced filter hides.
    pub(crate) advanced: Option<Range>,
    /// Columns, both ends included, whose width was given by hand: the program does not change it.
    pub(crate) held_widths: Vec<(u32, u32)>,
    /// Width the hidden columns had.
    pub(crate) previous_widths: std::collections::BTreeMap<u32, f32>,
    /// Rows and columns with something to show.
    pub used: (u32, u32),
    pub protected: bool,
    /// What the protection still allows, and its password hashes.
    pub permissions: protection::Permissions,
    pub keys: key::Keys,
    /// Where the protection lets anyone write, without a password (`protectedRanges`).
    pub(crate) open_ranges: Vec<Range>,
    /// All of those ranges, also the ones that ask for a password.
    pub allowed_ranges: Arc<[allowed_ranges::Allowed]>,
    /// Where a number kept as a text is meant.
    pub(crate) meant_texts: Arc<[Range]>,
    /// Those the file keeps in the list of watched ones, as it was read.
    pub(crate) watches: Vec<(u32, u32)>,
    pub print: Print,
    /// It could not be read entirely: it cannot be edited.
    pub truncated: bool,
    /// Location of the pivot tables.
    pub(crate) pivots: Vec<Range>,
    /// Part of each pivot table, in the same order.
    pub(crate) pivot_parts: Vec<String>,
    /// What the lines of the compact ones are of.
    pub(crate) pivot_layouts: Vec<Arc<pivot_layout::Layout>>,
    /// How each pivot table is painted, in the same order; nothing if it has no built-in style.
    pub(crate) pivot_looks: Vec<Option<Arc<pivot_styles::PivotLook>>>,
    /// What the charts of each pivot table draw of it, in the same order.
    pub(crate) pivot_points: Vec<Option<Arc<pivot_points::Points>>>,
    /// Part, name and field buttons of each pivot table, for its charts.
    pub(crate) pivot_buttons: Vec<(String, String, Vec<String>)>,
    /// Grouped rows and columns.
    pub outline: outline::Outline,
    pub warnings: Vec<String>,
}

impl Default for Sheet {
    fn default() -> Self {
        Sheet {
            name: String::new(),
            hidden: false,
            loaded: false,
            rows: Default::default(),
            cells: Default::default(),
            texts: Default::default(),
            shell: None,
            no_value: Default::default(),
            arrays: Default::default(),
            data_tables: vec![],
            controls: Default::default(),
            scenarios: vec![],
            formulas: Default::default(),
            bases: Default::default(),
            col_styles: vec![],
            bare: Default::default(),
            height: Axis::new(20., vec![]),
            listed_height: None,
            fixed_heights: vec![],
            width: Axis::new(64., vec![]),
            merged: vec![],
            conditional: vec![],
            sparklines: vec![],
            validations: vec![],
            links: vec![],
            comments: Default::default(),
            threads: Default::default(),
            visible_notes: Default::default(),
            objects: vec![],
            old_cameras: false,
            tables: vec![],
            frozen: (0, 0),
            division: (0., 0.),
            panes: Default::default(),
            origin: (0, 0),
            cursor: None,
            gridlines: true,
            headers: true,
            zeros: true,
            show_formulas: false,
            rtl: false,
            zoom: 1.,
            page_layout: false,
            tab_color: None,
            filter: None,
            previous_heights: Default::default(),
            advanced: None,
            held_widths: vec![],
            previous_widths: Default::default(),
            used: (0, 0),
            protected: false,
            permissions: Default::default(),
            open_ranges: vec![],
            allowed_ranges: Default::default(),
            meant_texts: Default::default(),
            watches: vec![],
            keys: Default::default(),
            print: Print::default(),
            truncated: false,
            pivots: vec![],
            pivot_parts: vec![],
            pivot_layouts: vec![],
            pivot_looks: vec![],
            pivot_points: vec![],
            pivot_buttons: vec![],
            outline: Default::default(),
            warnings: vec![],
        }
    }
}

impl Sheet {
    /// Whether some formula of those cells shows itself, as it has no result. `steps` counts what it takes.
    pub(crate) fn lacks_result(&self, g: &Range, steps: &std::cell::Cell<u64>) -> bool {
        let mut from = (g.f0, g.c0);
        while let Some(&(f, c)) = self.no_value.range(from..).next().filter(|p| p.0 <= g.f1) {
            steps.set(steps.get() + 1);
            // The next one of the same rows: to the side there may be many.
            from = match c {
                _ if c < g.c0 => (f, g.c0),
                _ if c > g.c1 => (f + 1, g.c0),
                _ => return true,
            };
        }
        false
    }
    pub fn row(&self, f: u32) -> &[Cell] {
        self.row_index(f).map_or(&[], |i| self.row_range(i))
    }
    /// Where that row is kept. Nearly always there are no gaps above it and it is found at once.
    pub(crate) fn row_index(&self, f: u32) -> Option<usize> {
        let i = f.checked_sub(self.rows.first()?.num)? as usize;
        if self.rows.get(i).is_some_and(|x| x.num == f) {
            return Some(i);
        }
        // With gaps it can only be before.
        self.rows[..i.min(self.rows.len())].binary_search_by_key(&f, |x| x.num).ok()
    }
    pub fn cell(&self, f: u32, c: u32) -> Option<&Cell> {
        let v = self.row(f);
        if let Some(x) = v.first().and_then(|x| v.get(c.checked_sub(x.col as u32)? as usize)).filter(|x| x.col as u32 == c) {
            return Some(x);
        }
        v.binary_search_by_key(&c, |x| x.col as u32).ok().map(|i| &v[i])
    }
    /// All the cells inside the range, in order.
    pub fn in_range(&self, r: Range) -> impl Iterator<Item = (u32, &Cell)> {
        let a = self.rows.partition_point(|x| x.num < r.f0);
        let b = self.rows.partition_point(|x| x.num <= r.f1);
        (a..b).flat_map(move |i| {
            let v = self.row_range(i);
            let j = v.partition_point(|x| (x.col as u32) < r.c0);
            let k = v.partition_point(|x| x.col as u32 <= r.c1);
            v[j..k.max(j)].iter().map(move |c| (self.rows[i].num, c))
        })
    }
    /// The rows, in order, out of which a sheet shows nothing but backgrounds, in stretches with their
    /// first and last one; only by what belongs to the cells. `None` if its columns have borders.
    pub fn rows_that_show(&self, styles: &Styles) -> Option<Vec<(u32, u32)>> {
        let bare = |b: &styles::Border| [&b.left, &b.right, &b.up, &b.bottom, &b.diag].iter().all(|s| s.is_none());
        if !self.col_styles.iter().map(|e| e.2).chain([0]).all(|e| bare(styles.border(styles.style(e)))) {
            return None;
        }
        let framed = |c: &&conditional::CfRule| c.dxf.and_then(|i| styles.dxf.get(i)).is_some_and(|d| d.border.as_ref().is_some_and(|b| !bare(b)));
        let ranges = self.merged.iter().chain(self.tables.iter().map(|t| &t.range)).chain(self.conditional.iter().filter(framed).flat_map(|c| &c.ranges));
        let mut v: Vec<(u32, u32)> = ranges.map(|r| (r.f0, r.f1)).collect();
        // The filters of a pivot table are above it.
        v.extend(self.pivot_looks.iter().flatten().map(|p| (0, p.last_row())));
        v.extend(self.sparklines.iter().map(|s| (s.cell.0, s.cell.0)));
        for r in &self.rows {
            match v.last_mut() {
                Some(u) if u.1 + 1 == r.num => u.1 = r.num,
                _ => v.push((r.num, r.num)),
            }
        }
        Some(v)
    }
    /// Effective style, also for cells that do not exist.
    pub fn style(&self, f: u32, c: u32) -> u16 {
        if let Some(x) = self.cell(f, c) {
            return x.style;
        }
        self.style_without(f, c)
    }
    /// The one of its row, or of its column, for a cell that does not exist.
    pub(crate) fn style_without(&self, f: u32, c: u32) -> u16 {
        self.style_in(self.row_index(f).map(|i| &self.rows[i]), c)
    }
    pub(crate) fn style_in(&self, row: Option<&Row>, c: u32) -> u16 {
        row.and_then(Row::style).unwrap_or_else(|| self.col_style(c).map_or(0, |e| e.2))
    }
    /// The columns with a style of their own where `c` is: they are in order.
    pub(crate) fn col_style(&self, c: u32) -> Option<(u32, u32, u16)> {
        self.col_styles.get(self.col_styles.partition_point(|e| e.1 < c)).filter(|e| e.0 <= c).copied()
    }
    /// Original formula, in English and without the equals sign.
    pub fn formula(&self, f: u32, c: u32) -> Option<String> {
        let i = self.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1)).ok()?;
        match &self.formulas[i].2 {
            Formula::Own(t) => Some(t.to_string()),
            Formula::Shared(on) => {
                // Excel does not accept more than 8,192 characters: copying it to thousands of cells would run out of time.
                let (bf, bc, t) = self.bases.get(on).filter(|b| b.2.len() <= 4 * 8192)?;
                Some(functions::shift(t, f as i64 - *bf as i64, c as i64 - *bc as i64))
            }
        }
    }
    pub fn merged_at(&self, f: u32, c: u32) -> Option<Range> {
        self.merged.iter().find(|r| r.contains(f, c)).copied()
    }
    pub fn link(&self, f: u32, c: u32) -> Option<&str> {
        self.link_at(f, c).map(|e| e.target.as_str())
    }
    /// The link of a cell with all it has.
    pub fn link_at(&self, f: u32, c: u32) -> Option<&Link> {
        self.links.iter().find(|e| e.range.contains(f, c))
    }
    /// The bytes it takes, more or less.
    pub(crate) fn weight(&self) -> usize {
        self.cells.len() * std::mem::size_of::<Cell>() + self.rows.len() * std::mem::size_of::<Row>() + self.fixed_heights.len() * 4 + self.texts.len() + self.formulas.len() * 40
    }
    /// Those that `o` does not have too.
    pub(crate) fn weight_without(&self, o: &Sheet) -> usize {
        let shared = [
            (self.cells.is(&o.cells), self.cells.len() * std::mem::size_of::<Cell>()),
            (self.rows.is(&o.rows), self.rows.len() * std::mem::size_of::<Row>()),
            (self.texts.is(&o.texts), self.texts.len()),
            (self.formulas.is(&o.formulas), self.formulas.len() * 40),
        ];
        self.weight() - shared.iter().filter(|x| x.0).map(|x| x.1).sum::<usize>()
    }
    /// The bytes it may take in a file, at most.
    pub(crate) fn longest(&self) -> u64 {
        let formulas: usize = self.formulas.iter().map(|x| if let Formula::Own(t) = &x.2 { t.len() } else { 0 }).sum();
        256 * (self.num_cells() + self.rows.len()) as u64 + 6 * (self.texts.len() + formulas) as u64
    }
    /// Counting every row, also those that share their cells: it goes through the rows.
    pub fn num_cells(&self) -> usize {
        self.rows.iter().map(|r| r.len()).sum()
    }
}

#[derive(Clone, Debug, Default)]
pub struct SharedStrings {
    pub(crate) arena: String,
    pub(crate) end: Vec<u32>,
    pub(crate) rich_runs: std::collections::HashMap<u32, Vec<Run>>,
    /// How many are in the file; those after them were added here.
    pub(crate) file: u32,
}
impl SharedStrings {
    pub fn get(&self, i: usize) -> &str {
        let a = if i == 0 { 0 } else { *self.end.get(i - 1).unwrap_or(&0) as usize };
        self.end.get(i).and_then(|b| self.arena.get(a..*b as usize)).unwrap_or("")
    }
}

/// Defined name, for the whole workbook or for one sheet.
#[derive(Clone, Debug)]
pub struct Name {
    pub name: String,
    pub sheet: Option<usize>,
    pub formula: String,
}

/// How a sheet is laid out on paper. Measures in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Print {
    /// Width and height of the paper, already rotated.
    pub paper: (f32, f32),
    /// Left, right, top, bottom, header and footer.
    pub margin: [f32; 6],
    pub scale: f32,
    /// Pages wide and tall it has to fit in; zero is no limit.
    pub fit: Option<(u32, u32)>,
    pub gridlines: bool,
    /// The letters and numbers of columns and rows.
    pub headings: bool,
    /// Pages go to the right first, and then down.
    pub across: bool,
    /// The comments of the cells, in pages of their own after those of the sheet.
    pub comments: bool,
    /// Those that are always shown, beside their cells as on the screen.
    pub notes_in_place: bool,
    /// What is seen in the sheet and not on paper, in the order of [`pages::WITHOUT`].
    pub without: [bool; 4],
    pub centered: (bool, bool),
    /// Header and footer text, with Excel's codes.
    pub header: String,
    pub footer: String,
    /// They have their own size whatever the scale of the page.
    pub header_unscaled: bool,
    /// The ones of even pages and of the first page, if they have their own.
    pub even: Option<header_footer::Pair>,
    pub first: Option<header_footer::Pair>,
    /// The pictures of their zones.
    pub logos: std::sync::Arc<logos::Logos>,
    /// The number of its first page; without it, they go on from the sheet before.
    pub first_page: Option<u32>,
    /// Manual breaks: the row or column starts a page.
    pub breaks: (Vec<u32>, Vec<u32>),
}
impl Print {
    /// Text of the header or footer, whether it has a page number and whether it has anything else.
    pub fn area(&self, footer: bool) -> (String, bool, bool) {
        let (mut t, mut num, mut more) = (String::new(), false, false);
        let mut c = (if footer { &self.footer } else { &self.header }).chars().peekable();
        while let Some(x) = c.next() {
            if x != '&' {
                t.push(x);
                continue;
            }
            match c.next() {
                Some('&') => t.push('&'),
                Some('P') => num = true,
                Some('L' | 'C' | 'R') => t.push(' '),
                Some(d) => {
                    more = true;
                    if d == '"' {
                        c.by_ref().find(|x| *x == '"');
                    }
                    while d.is_ascii_digit() && c.next_if(char::is_ascii_digit).is_some() {}
                }
                None => {}
            }
        }
        (t.trim().to_string(), num, more)
    }
}
impl Default for Print {
    fn default() -> Self {
        Print { paper: ooxml::paper::usual_size(), margin: [50.4, 50.4, 54., 54., 21.6, 21.6], scale: 1., fit: None, gridlines: false, headings: false, across: false, comments: false, notes_in_place: false, without: [false; 4], centered: (false, false), header: String::new(), footer: String::new(), header_unscaled: false, even: None, first: None, logos: Default::default(), first_page: None, breaks: (vec![], vec![]) }
    }
}
impl Workbook {
    /// Areas that are printed and rows repeated on every page.
    pub fn print_area(&self, i: usize) -> (Vec<Range>, Option<(u32, u32)>) {
        let name = |n: &str| self.names.called(n).find(|x| x.sheet == Some(i)).map(|x| x.formula.as_str());
        let areas = name("_xlnm.Print_Area").map(|s| parts(s).filter_map(Range::read).collect()).unwrap_or_default();
        let rows = name("_xlnm.Print_Titles").and_then(|s| {
            parts(s).find_map(|p| {
                let (a, b) = p.rsplit('!').next()?.split_once(':')?;
                let f = |x: &str| x.replace('$', "").parse::<u32>().ok().filter(|x| *x > 0 && *x <= MAX_ROWS).map(|x| x - 1);
                Some((f(a)?, f(b)?)).filter(|x| x.0 <= x.1)
            })
        });
        (areas, rows)
    }
}
/// Splits by commas, except inside a quoted sheet name.
fn parts(s: &str) -> impl Iterator<Item = &str> {
    let mut inside = false;
    s.split(move |c| {
        inside ^= c == '\'';
        c == ',' && !inside
    })
}

#[derive(Clone, Debug, Default)]
pub struct Workbook {
    pub sheets: Vec<Arc<Sheet>>,
    pub names: Arc<names::Names>,
    pub active: usize,
    /// Where one is in each sheet, for saving it; empty if nobody is.
    pub places: Vec<place::Place>,
    pub texts: Arc<SharedStrings>,
    pub styles: Arc<Styles>,
    pub f1904: bool,
    /// It comes from a CSV: everything is text as it is.
    pub csv: bool,
    /// The structure is locked: no sheet can be added, removed, renamed, moved or hidden.
    pub structure: bool,
    pub workbook_keys: key::Keys,
    pub warnings: Vec<String>,
    pub calculation: calculation::Calculation,
    /// Other workbooks that the formulas read.
    pub books: Arc<books::Books>,
    /// Its columns are as wide on paper as on screen, as those of OpenDocument, which measures them. Excel
    /// counts them in digits, and a digit is not as wide for a printer.
    pub measured: bool,
    /// Changes that are waiting for somebody to accept them, if any.
    pub changes: Option<Arc<changes::Track>>,
    /// The pictures that are the content of cells.
    pub pictures: Arc<cell_pictures::Pictures>,
    pub(crate) misspelt: functions::Misspelt,
}

/// The warning of a workbook that an earlier version left with something that others do not read.
pub const DAMAGED: &str = "este archivo lo escribió una versión anterior y otros programas no lo abren: guárdalo para repararlo";

#[derive(Clone, Debug)]
pub struct CellText {
    pub formatted: Formatted,
    pub align: HAlign,
    pub number: Option<f64>,
}

const ERRORS: [(&str, &str); 9] = [
    ("#NULL!", "#¡NULO!"),
    ("#DIV/0!", "#¡DIV/0!"),
    ("#VALUE!", "#¡VALOR!"),
    ("#REF!", "#¡REF!"),
    ("#NAME?", "#¿NOMBRE?"),
    ("#NUM!", "#¡NUM!"),
    ("#N/A", "#N/D"),
    ("#SPILL!", "#¡DESBORDAMIENTO!"),
    ("#CALC!", "#¡CALC!"),
];

/// Those that nobody computes here (`#BUSY!`, `#PYTHON!`…) are what their file says, and are written back so.
/// Their numbers begin at `OTHER_ERRORS`; the usual ones are always there, whatever else a file brings.
static OTHERS: std::sync::RwLock<Vec<&'static str>> = std::sync::RwLock::new(Vec::new());
const KNOWN_ERRORS: [&str; 9] = ["#GETTING_DATA", "#BUSY!", "#CONNECT!", "#BLOCKED!", "#UNKNOWN!", "#FIELD!", "#EXTERNAL!", "#PYTHON!", "#TIMEOUT!"];
const OTHER_ERRORS: usize = 100;
const MAX_OTHER_ERRORS: usize = 100;
/// The number of an error of a file. With too many different ones, or without the looks of one, it is `#VALUE!`,
/// as it would be written.
pub(crate) fn error_code(name: &str) -> u8 {
    if let Some(i) = ERRORS.iter().position(|x| x.0 == name) {
        return i as u8;
    }
    if let Some(i) = KNOWN_ERRORS.iter().position(|x| *x == name) {
        return (OTHER_ERRORS + i) as u8;
    }
    let first = OTHER_ERRORS + KNOWN_ERRORS.len();
    let place = |v: &[&str]| v.iter().position(|x| *x == name).map(|i| (first + i) as u8);
    if let Some(i) = place(&OTHERS.read().unwrap_or_else(|e| e.into_inner())) {
        return i;
    }
    if !name.starts_with('#') || name.len() > 40 || !name.bytes().all(|b| b.is_ascii_graphic()) {
        return 2;
    }
    let mut v = OTHERS.write().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = place(&v) {
        return i;
    }
    if v.len() >= MAX_OTHER_ERRORS {
        return 2;
    }
    v.push(Box::leak(name.into()));
    (first + v.len() - 1) as u8
}
/// How a file says it.
pub(crate) fn error_name(code: usize) -> Option<&'static str> {
    if let Some(e) = ERRORS.get(code) {
        return Some(e.0);
    }
    let k = code.checked_sub(OTHER_ERRORS)?;
    KNOWN_ERRORS.get(k).copied().or_else(|| OTHERS.read().unwrap_or_else(|e| e.into_inner()).get(k - KNOWN_ERRORS.len()).copied())
}

/// Index of an error name as the locale writes it, or in English, or in Spanish.
pub(crate) fn error_index(s: &str) -> Option<usize> {
    let cv = ooxml::regional::current();
    ERRORS.iter().enumerate().position(|(i, e)| cv.errors[i].eq_ignore_ascii_case(s) || e.0.eq_ignore_ascii_case(s) || e.1.eq_ignore_ascii_case(s))
}

/// `VERDADERO` or `TRUE`, as the locale writes it.
pub(crate) fn logical(b: bool) -> &'static str {
    let c = ooxml::regional::current();
    if b { c.true_word } else { c.fake }
}

pub mod chart_visible;

/// Categories in several columns (or rows, if the values go along one) are levels: the nearest to
/// the axis is the last one. In that order.
fn levels((h, r): (usize, Range), (_, values): (usize, Range)) -> Option<Vec<(usize, Range)>> {
    let down = values.c0 == values.c1 && values.f1 > values.f0;
    if r.c0 == r.c1 || r.f0 == r.f1 {
        return None;
    }
    Some(if down { (r.c0..=r.c1).rev().take(6).map(|c| (h, Range { c0: c, c1: c, ..r })).collect() } else { (r.f0..=r.f1).rev().take(6).map(|f| (h, Range { f0: f, f1: f, ..r })).collect() })
}

/// Cells of one reference of a chart that are read. One with more stays as it was.
fn most_cells(g: &Chart) -> u64 {
    if g.modern.is_some() { chart_caches::MOST_MODERN } else { 20_000 }
}
/// Where the sheets that some references name are; nothing for those that are not there.
pub(crate) type SheetsSeen = std::collections::HashMap<String, Option<usize>>;
impl Workbook {
    /// The chart with the values its cells have now.
    /// Some programs save charts without a copy of their data, and others an old one.
    pub fn refreshed_chart(&self, g: &Chart, sheet: usize) -> Chart {
        self.refreshed_within(g, sheet, &chart_link::Room::endless())
    }
    /// The same while there is room for what is read. Without it the chart is only half done.
    pub(crate) fn refreshed_within(&self, g: &Chart, sheet: usize, room: &chart_link::Room) -> Chart {
        let most = most_cells(g);
        let place = |r: &Option<String>| {
            let r = r.as_deref()?;
            let h = self.sheet_of(r, sheet).ok()?;
            let r = Range::read(r)?;
            (r.cells() <= most).then_some((h, r))
        };
        let cells = |(h, r): (usize, Range)| (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (h, f, c))).collect::<Vec<_>>();
        let read = |r: &Option<String>| place(r).filter(|p| room.take(p.1.cells())).map(cells);
        let num = |v: Vec<(usize, u32, u32)>| v.into_iter().map(|(h, f, c)| self.sheets[h].cell(f, c).and_then(|x| self.number(x)));
        let txt = |v: Vec<(usize, u32, u32)>| v.into_iter().map_while(|(h, f, c)| Some(self.visible(&self.sheets[h], f, c)).filter(|t| room.take(t.len() as u64 / chart_link::LETTERS))).collect::<Vec<_>>();
        let mut g = g.clone();
        let how = g.x.time.how;
        let by_date = g.modern.is_none() && how != ooxml::chart::How::Texts;
        if let Some(v) = read(&g.title_ref) {
            g.title = Some(txt(v).join(" "));
        }
        for (points, s) in g.groups.iter_mut().flat_map(|g| {
            let points = g.kind.is_xy();
            g.series.iter_mut().map(move |s| (points, s))
        }) {
            if let Some(v) = read(&s.refs[0]) {
                s.name = txt(v).join(" ");
            }
            if let Some(v) = place(&s.refs[1]).and_then(|c| levels(c, place(&s.refs[2])?)) {
                s.dates.clear();
                let mut v = v.into_iter().map(|c| if room.take(c.1.cells()) { txt(cells(c)) } else { vec![] });
                s.categories = v.next().unwrap_or_default();
                s.levels = v.collect();
            } else if let Some(v) = read(&s.refs[1]) {
                s.levels.clear();
                if (points || !s.xs.is_empty()) && room.take(v.len() as u64) {
                    s.xs = num(v.clone()).enumerate().map(|(i, x)| x.unwrap_or(i as f64 + 1.)).collect();
                }
                (s.dates, s.date_format) = if by_date && !points && room.take(v.len() as u64) { self.dates(&v, how, &s.dates) } else { Default::default() };
                s.categories = txt(v);
            }
            if let Some(v) = read(&s.refs[2]) {
                s.values = num(v).collect();
            }
            if let Some(v) = read(&s.size_ref) {
                s.sizes = num(v).map(|x| x.unwrap_or(0.)).collect();
            }
            if let Some(v) = read(&s.label_ref) {
                s.label_cells = txt(v);
            }
        }
        if g.pivot.is_some() {
            room.take(self.name_pivot_points(&mut g, sheet, false));
        }
        g
    }
    /// The dates of some cells that are categories, and how they are written, if all are dates and the
    /// axis does not say another thing. `was` are those that the chart had.
    pub(crate) fn dates(&self, v: &[(usize, u32, u32)], how: ooxml::chart::How, was: &[Option<f64>]) -> (Vec<Option<f64>>, String) {
        let cell = |x: &(usize, u32, u32)| self.sheets[x.0].cell(x.1, x.2).filter(|c| c.kind != Kind::Blank);
        let Some(first) = v.iter().find_map(cell) else { return Default::default() };
        let code = self.styles.format(first.style).code().to_string();
        // Of numbers without the looks of dates it is only known if the file, or somebody, said so.
        if how != ooxml::chart::How::Dates && was.is_empty() && !ooxml::chart::dates::of_days(&code) {
            return Default::default();
        }
        let mut days = Vec::with_capacity(v.len());
        for x in v {
            let c = cell(x);
            let d = c.and_then(|c| self.number(c)).filter(|d| (0. ..=2_958_465.).contains(d));
            if c.is_some() && d.is_none() {
                return Default::default();
            }
            days.push(d);
        }
        (days, code)
    }
    /// The chart as it is drawn: the axes that say nothing write their numbers as their cells do.
    pub fn drawn_chart(&self, g: &Chart, sheet: usize) -> Chart {
        let mut g = self.refreshed_chart(g, sheet);
        self.axes_as_cells(&mut g, sheet);
        let gone = self.hidden_points(&g, sheet);
        chart_visible::without(&mut g, &gone);
        g
    }
    /// The axes without a format of their own take that of their cells.
    pub fn axes_as_cells(&self, g: &mut Chart, sheet: usize) {
        let codes = self.axis_formats(g, sheet);
        for (axis, code) in [&mut g.x, &mut g.y, &mut g.y2].into_iter().zip(codes) {
            if let Some((_, code)) = code.filter(|x| x.1 != axis.format.as_deref().unwrap_or("General")) {
                (axis.format, axis.linked) = (Some(code), true);
            }
        }
    }
    /// The format that the X, Y and second Y axes take from their cells, and the cell it is of:
    /// only for those that leave it to them.
    pub(crate) fn axis_formats(&self, g: &Chart, sheet: usize) -> [Option<((usize, u32, u32), String)>; 3] {
        self.axis_formats_seen(g, sheet, &mut SheetsSeen::new(), &|_, _, _| false)
    }
    /// The same for many charts, that look for each sheet once. A cell that is no longer there and that
    /// `restyled` knows is the one said, with the format of the next one.
    pub(crate) fn axis_formats_seen(&self, g: &Chart, sheet: usize, seen: &mut SheetsSeen, restyled: &dyn Fn(usize, u32, u32) -> bool) -> [Option<((usize, u32, u32), String)>; 3] {
        let mut of = |axis: &ooxml::chart::Axis, groups: &dyn Fn(&ooxml::chart::Group) -> bool, k: usize| {
            let refs = g.groups.iter().filter(|q| groups(q)).flat_map(|q| &q.series).filter_map(|s| s.refs[k].as_deref());
            is_linked(axis).then(|| self.source_format(refs, sheet, seen, restyled)).flatten()
        };
        let y = |second: bool| move |q: &ooxml::chart::Group| q.secondary == second && q.grouping != ooxml::chart::Grouping::Pct;
        // That of the dates goes with them.
        [of(&g.x, &|_| g.groups.iter().any(|q| q.kind.is_xy()), 1), of(&g.y, &y(false), 2), of(&g.y2, &y(true), 2)]
    }
    /// The first cell there is that begins one of those references, and its format.
    fn source_format<'a>(&self, mut refs: impl Iterator<Item = &'a str>, sheet: usize, seen: &mut SheetsSeen, restyled: &dyn Fn(usize, u32, u32) -> bool) -> Option<((usize, u32, u32), String)> {
        let mut gone = None;
        let there = refs.find_map(|r| {
            let h = match r.rsplit_once('!') {
                None => sheet,
                Some((n, _)) => match seen.get(n) {
                    Some(h) => (*h)?,
                    None => {
                        let h = self.sheet_index(&parse::sheet_name(&format!("{n}!")));
                        seen.insert(n.to_string(), h);
                        h?
                    }
                },
            };
            let r = Range::read(r)?;
            let Some(c) = self.sheets[h].cell(r.f0, r.c0) else {
                gone = gone.or(Some((h, r.f0, r.c0)).filter(|_| restyled(h, r.f0, r.c0)));
                return None;
            };
            let code = self.styles.format(c.style).code().to_string();
            Some(((h, r.f0, r.c0), if code == "@" { "General".into() } else { code }))
        });
        match (gone, there) {
            (Some(at), there) => Some((at, there.map_or("General".into(), |t| t.1))),
            (None, there) => there,
        }
    }
    /// The sheet of a reference of a chart: `sheet` if it names none, and its name if it is not there.
    fn sheet_of(&self, r: &str, sheet: usize) -> Result<usize, String> {
        let Some((n, _)) = r.rsplit_once('!') else { return Ok(sheet) };
        let n = parse::sheet_name(&format!("{n}!"));
        self.sheet_index(&n).ok_or(n)
    }
    pub fn sheet_index(&self, n: &str) -> Option<usize> {
        self.sheets.iter().position(|h| h.name == n).or_else(|| {
            let n = n.to_lowercase();
            // Nearly all are ASCII, and there may be hundreds of them for each reference of a chart.
            self.sheets.iter().position(|h| if h.name.is_ascii() { h.name.eq_ignore_ascii_case(&n) } else { h.name.to_lowercase() == n })
        })
    }
    /// The function that the formula of a cell calls and that does not exist.
    pub fn unknown_function(&self, i: usize, f: u32, c: u32) -> Option<String> {
        functions::unknown_function(&self.sheets.get(i)?.formula(f, c)?, &|n| self.defined(n))
    }
    /// Whether some sheet has that name defined.
    pub(crate) fn defined(&self, n: &str) -> bool {
        self.names.called(n).next().is_some()
    }
    /// Defined name as seen from a sheet: its own ones hide the workbook ones.
    pub fn name(&self, n: &str, sheet: usize) -> Option<&Name> {
        let v = || self.names.called(n);
        v().find(|x| x.sheet == Some(sheet)).or_else(|| v().find(|x| x.sheet.is_none()))
    }
    /// `Table1[Column]`, `Table1[[#This Row],[Column]]` and similar.
    pub(crate) fn table_ref(&self, t: &str, sheet: usize, cell: (u32, u32)) -> Option<(usize, Range)> {
        let (n, body) = tables::split_ref(t).unwrap_or((t, ""));
        if n.is_empty() && body.is_empty() || self.sheets.iter().all(|h| h.tables.is_empty()) {
            return None;
        }
        let inside = |h: usize, x: &Table| if n.is_empty() { h == sheet && x.range.contains(cell.0, cell.1) } else { x.name.eq_ignore_ascii_case(n) };
        let (h, x) = self.sheets.iter().enumerate().find_map(|(i, h)| h.tables.iter().find(|x| inside(i, x)).map(|x| (i, x)))?;
        let parts = tables::parse_body(body, ooxml::regional::Language::En)?;
        tables::resolve(x, &parts, cell).map(|r| (h, r))
    }
    /// Error of a reference to part of a table that is not there, like the header of one without
    /// it. `None` if it names no table.
    pub(crate) fn table_ref_error(&self, t: &str) -> Option<u8> {
        let (n, body) = tables::split_ref(t)?;
        self.table_named(n)?;
        let parts = tables::parse_body(body, ooxml::regional::Language::En)?;
        Some(if parts.contains(&tables::Part::Special(tables::THIS_ROW)) { eval::VALUE } else { eval::REF })
    }
    /// What is written in its cells, or in the first ones if they are very many.
    pub fn written(&self) -> impl Iterator<Item = &str> {
        let text = |c: &&Cell| matches!(c.kind, Kind::SharedStr | Kind::Inline);
        self.sheets.iter().flat_map(move |h| h.cells.iter().take(1_000_000).filter(text).map(|c| self.raw(h, c))).take(20_000)
    }
    pub fn raw<'a>(&'a self, h: &'a Sheet, c: &Cell) -> &'a str {
        match c.kind {
            Kind::SharedStr => self.texts.get(c.datum as usize),
            Kind::Inline => {
                h.own_text(c.datum)
            }
            Kind::Error => functions::error_local(c.fault()),
            _ => "",
        }
    }
    pub fn rich_runs(&self, c: &Cell) -> Option<&[Run]> {
        (c.kind == Kind::SharedStr)
            .then(|| self.texts.rich_runs.get(&(c.datum as u32)))
            .flatten()
            .map(|v| v.as_slice())
    }
    pub fn number(&self, c: &Cell) -> Option<f64> {
        (c.kind == Kind::Num).then(|| f64::from_bits(c.datum))
    }
    pub fn text(&self, h: &Sheet, c: &Cell) -> CellText {
        let fmt = self.styles.format(c.style);
        let (formatted, align, number) = match c.kind {
            Kind::Blank => (Formatted::default(), HAlign::Left, None),
            Kind::Num => {
                let v = f64::from_bits(c.datum);
                (fmt.number(v, self.f1904), HAlign::Right, Some(v))
            }
            Kind::Bool => {
                let t = logical(c.datum != 0);
                (Formatted { text: t.into(), ..Default::default() }, HAlign::Center, None)
            }
            Kind::Error => {
                (Formatted { text: self.raw(h, c).into(), ..Default::default() }, HAlign::Center, None)
            }
            _ => (fmt.text(self.raw(h, c)), HAlign::Left, None),
        };
        CellText { formatted, align, number }
    }
    /// Content for the formula bar.
    pub fn editable(&self, h: &Sheet, f: u32, c: u32) -> String {
        if let Some(x) = h.formula(f, c) {
            return if x.len() > 4 * 8192 { "=…".into() } else { self.shown_formula(h, f, c, x) };
        }
        match h.cell(f, c) {
            // The whole value, whatever its format leaves out: «vie 1» is a day of some year.
            Some(x) if x.kind == Kind::Num => self.edit_text(h, f, c),
            Some(x) => self.text(h, x).formatted.text,
            None => String::new(),
        }
    }
    /// A formula as it is typed: with `@` where one that is not an array takes a single value.
    fn shown_formula(&self, h: &Sheet, f: u32, c: u32, x: String) -> String {
        let i = self.sheets.iter().position(|s| std::ptr::eq(&**s, h)).unwrap_or(0);
        let x = if h.arrays.at(f, c).is_none() { arrays::mark_single(self, i, (f, c), &x).unwrap_or(x) } else { x };
        format!("={}", self.books.local(&x))
    }
    /// Like `editable`, but writing it as it is into the cell leaves it the same.
    pub fn edit_text(&self, h: &Sheet, f: u32, c: u32) -> String {
        if let Some(x) = h.formula(f, c) {
            return self.shown_formula(h, f, c, x);
        }
        let Some(x) = h.cell(f, c) else { return String::new() };
        let fm = self.styles.format(x.style);
        match x.kind {
            Kind::Num => {
                let v = f64::from_bits(x.datum);
                if fm.is_date() && v >= 0. {
                    let time = v.fract() != 0.;
                    let secs = (v * 86400.).round() as i64 % 60 != 0;
                    let date = ooxml::regional::current().short_date;
                    let k = match (v >= 1., time, secs) {
                        (true, false, _) => date.to_string(),
                        (true, true, false) => format!("{date} h:mm"),
                        (true, true, true) => format!("{date} h:mm:ss"),
                        (false, _, false) => "h:mm".into(),
                        (false, _, true) => "h:mm:ss".into(),
                    };
                    // Where its format has them, the parts of a second too.
                    let parts = time && fm.code().contains("ss.0") && (v * 86_400_000.).round() as i64 % 1000 != 0;
                    let k = if parts { format!("{}:ss.000", k.trim_end_matches(":ss")) } else { k };
                    Format::parse(&k).number(v, self.f1904).text
                } else if fm.is_percent() {
                    format!("{}%", general(v * 100., 15))
                } else {
                    general(v, 15)
                }
            }
            Kind::SharedStr | Kind::Inline => {
                let t = self.raw(h, x);
                let s = t.trim();
                let cv = ooxml::regional::current();
                let looks_like = t.starts_with(['=', '\''])
                    || s.eq_ignore_ascii_case(cv.true_word)
                    || s.eq_ignore_ascii_case(cv.fake)
                    || error_index(s).is_some()
                    || input::typed(s, 45_000., self.f1904).is_some();
                if looks_like && !fm.is_text() && !self.csv { format!("'{t}") } else { t.to_string() }
            }
            _ => self.text(h, x).formatted.text,
        }
    }
    /// Visible text with the alignment gaps turned into normal spaces.
    pub fn visible(&self, h: &Sheet, f: u32, c: u32) -> String {
        h.cell(f, c)
            .map(|x| self.text(h, x).formatted.text.replace('\u{2007}', " "))
            .unwrap_or_default()
    }
    pub fn find(&self, h: &Sheet, needle: &str) -> Vec<(u32, u32)> {
        self.find_with(h, needle, &Default::default())
    }
    /// It stops as soon as `stop` is true.
    pub fn find_with(&self, h: &Sheet, needle: &str, stop: &std::sync::atomic::AtomicBool) -> Vec<(u32, u32)> {
        match search::Pattern::new(needle, Default::default()) {
            Ok(p) => self.find_pattern(h, &p, stop),
            Err(_) => vec![],
        }
    }
    /// Cells whose text as shown matches; stops as soon as `stop` is true.
    pub fn find_pattern(&self, h: &Sheet, p: &search::Pattern, stop: &std::sync::atomic::AtomicBool) -> Vec<(u32, u32)> {
        self.find_within(h, p, None, false, stop)
    }
    /// The same, only in some ranges and looking at what the formulas say instead of their results.
    pub fn find_within(&self, h: &Sheet, p: &search::Pattern, only: Option<&[Range]>, formulas: bool, stop: &std::sync::atomic::AtomicBool) -> Vec<(u32, u32)> {
        if p.empty() {
            return vec![];
        }
        let mut all = Range { f0: 0, c0: 0, f1: MAX_ROWS, c1: MAX_COLS };
        if let Some(v) = only {
            let Some(r) = v.iter().copied().reduce(|a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) }) else { return vec![] };
            all = r;
        }
        let inside = |f: u32, c: u32| only.is_none_or(|v| v.iter().any(|r| (r.f0..=r.f1).contains(&f) && (r.c0..=r.c1).contains(&c)));
        // Cells share a few styles: each one is looked at once.
        let mut looks = std::collections::HashMap::new();
        h.in_range(all)
            .take_while(|_| !stop.load(std::sync::atomic::Ordering::Relaxed))
            .filter(|(f, c)| c.kind != Kind::Blank && inside(*f, c.col as u32))
            .filter(|(_, c)| p.format().empty() || *looks.entry(c.style).or_insert_with(|| self.styles.has_format(c.style, p.format())))
            .filter(|(f, c)| p.no_text() || if formulas && c.formula { p.any(&self.edit_text(h, *f, c.col as u32)) } else { p.any(&self.text(h, c).formatted.text) })
            .map(|(f, c)| (f, c.col as u32))
            .take(search::MAX_MATCHES)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn references() {
        assert_eq!(cell_ref("$B$3"), Some((2, 1)));
        assert_eq!(cell_ref("XFD1048576"), Some((1_048_575, 16_383)));
        assert_eq!((cell_ref("XFE1"), cell_ref("A0"), cell_ref("3B")), (None, None, None));
        assert_eq!((letters(0), letters(25), letters(26), letters(16383)), ("A".into(), "Z".into(), "AA".into(), "XFD".into()));
        assert_eq!(std::mem::size_of::<Cell>(), 16);
    }
    #[test]
    fn axes() {
        let e = Axis::new(10., vec![(2, 4, 20.), (6, 7, 0.)]);
        assert_eq!([0, 2, 3, 4, 6, 7, 8].map(|i| e.pos(i)), [0., 20., 40., 60., 80., 80., 90.]);
        assert_eq!((e.size(1), e.size(3), e.size(6)), (10., 20., 0.));
        let mut p = e.clone();
        p.set(3, 6, 5.);
        assert_eq!(p.list().collect::<Vec<_>>(), [(2, 3, 20.), (3, 7, 5.)]);
        p.set(5, 5, 1.);
        assert_eq!(p.list().collect::<Vec<_>>(), [(2, 3, 20.), (3, 5, 5.), (5, 6, 1.), (6, 7, 5.)]);
        assert_eq!((e.index(0., 100), e.index(45., 100), e.index(80., 100)), (0, 3, 7));
    }
}
