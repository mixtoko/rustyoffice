//! Editing of a document on top of its original XML: only what is touched changes.
use ooxml::light_sort::LightSort as _;
use crate::compare::resolve;
use crate::*;
use ooxml::tree::{insert, Tree, Elem, Child};
use ooxml::Package;
use std::collections::{HashMap, HashSet};
mod merge;
mod alt_chunks;
mod mailings;

mod changes;
mod contour;
pub use contour::Figured;
mod change_list;
mod letter_case;
pub use letter_case::LetterCase;
pub(crate) use guard::of_settings as protection_of;
mod brush;
mod usual;
mod lists;
pub use lists::{bullet_library, chapter_library, number_library, ListLevel, ListLevels, MarkLook};
pub use brush::Brush;
mod compare;
mod comments;
mod links;
mod references;
mod move_text;
mod sections;
mod section_moves;
mod diagram;
mod groups;
mod named_sections;
pub use sections::{ColumnLayout, NoteNumbering, MAX_SECTION_COLUMNS};
mod cell_numbers;
mod table_grid;
mod table_keys;
pub use table_grid::{CellLine, LineKind, Sides};
mod contents;
pub mod header_text;
pub use header_text::HeaderText;
mod citations;
pub use references::{RefKind, RefShow, RefTarget, Updated};
pub use contents::{Scope as TocScope, TocOptions};
pub use citations::{CITATION_STYLES, Citation, CitationStyle, Source};
mod formulas;
mod notes;
mod notes_convert;
mod notes_alone;
mod own_copies;
mod stories;
pub(crate) mod anchors;
mod letters;
mod paragraph;
mod clipboard;
mod excerpt;
pub use excerpt::Excerpt;
pub use changes::now;
pub use change_list::{ChangeKind, ChangeOf, ListedChange, MAX_LISTED};
mod outline;
mod doc_styles;
pub(crate) use doc_styles::{first_styles, shown_style};
mod ranges;
mod redact_marks;
pub use redact_marks::MAX_PLACES as MAX_REDACTIONS;
mod image_map;
mod import_styles;
pub use import_styles::{ForeignStyle, ForeignStyles};
mod doc_language;
mod objects;
mod relative;
pub mod embedded;
pub mod signature_line;
mod split_document;
pub use split_document::Chapters;
mod linked;
mod inside_shapes;
pub use inside_shapes::Writable;
mod join;
pub use linked::BoxLinks;
mod fontwork;
mod for_slides;
pub use for_slides::SlideShapes;
pub use fontwork::NewFontwork;
mod arts;
mod charts;
mod page_layout;
mod part_columns;
mod page_setup;
mod legends;
mod hidden_marks;
mod data_fields;
use hidden_marks::{drop_marks, Taken};
pub use legends::{sequence_name, CaptionLook};
pub use page_setup::{PageSetup, Watermark, NUMBER_FORMATS};
mod split_cell;
mod table_layout;
mod typography_edit;
mod ruby;
pub use ruby::{RubyPlace, RubySettings};
mod watermark_edit;
mod cover;
pub use cover::{CoverText, COVERS};
mod theme_edit;
pub use theme_edit::ColorsAndFonts;
mod alpha_index;
mod guard;
mod open_zones;
#[cfg(test)]
mod word_tests;
#[cfg(test)]
mod open_zones_tests;
#[cfg(test)]
mod from_word_tests;
#[cfg(test)]
mod guard_tests;
mod hyphen_options;
mod cell_formulas;
mod table_tools;
mod cell_text;
mod user_fields;
mod field_code;
mod screen;
pub use field_code::FieldCode;
mod frames;
mod float_table;
mod find_format;
mod find_lines;
pub use find_lines::tidy::Tidy;
mod cell_block;
mod tracked_blocks;
mod tracked_drawings;
mod tracked_tables;
mod table_changes;
mod whole_text;
#[cfg(test)]
mod tracked_tests;
#[cfg(test)]
mod tracked_wide_tests;
#[cfg(test)]
mod tracked_many_tests;
#[cfg(test)]
mod tracked_silent_tests;
#[cfg(test)]
mod tracked_chain_tests;
#[cfg(test)]
mod tracked_work_tests;
#[cfg(test)]
mod tracked_more_tests;
#[cfg(test)]
mod tracked_objects_tests;
#[cfg(test)]
mod letters_tests;
#[cfg(test)]
mod many_tests;
mod paragraph_tools;
pub use paragraph_tools::{SortBy, SORT_KEYS};
mod object_list;
mod object_tools;
mod keep_look;
#[cfg(test)]
mod keep_look_tests;
mod object_clip;
pub use object_clip::{Carried, Parts};
mod mend;
mod near;
mod pictures_kept;
mod many;
pub use mend::{damaged, DAMAGED};
pub use own_copies::for_word;
#[cfg(test)]
pub(crate) mod mend_tests;
pub use object_list::Listed;
pub use object_tools::Depth;
pub use cell_block::{CellBlock, TablePart};
pub mod forms;
pub use frames::FramePosition;
pub use cell_text::{CellText, MAX_CELL_MARGIN};
pub use user_fields::Named;
pub use table_tools::TableProps;
mod table_styles;
mod new_table;
pub use new_table::{NewLook, MAX_TABLE};
pub use table_styles::{LookInfo, LookKind, TableLook, LOOK_COLORS, LOOK_KINDS};
pub use alpha_index::{index_lines, parse_xe, IndexLine};
pub use typography_edit::{DropCapSettings, FieldKind};
pub use watermark_edit::PictureWatermark;
pub use outline::{Entry, EntryKind};
pub use doc_styles::{display_name, shown_names, StyleInfo, StyleName, StyleProps};
pub use objects::{Wrapper, NewGraphic, NewShape, ObjectInfo, ObjectPaint, ShapeKind};
pub use table_layout::{CellBorders, CellProps};
pub use links::{is_valid_target, bookmark_name, NewField};
pub use paragraph::ParaChange;

type R<T> = Result<T, String>;
fn err(e: Error) -> String {
    e.to_string()
}
pub(crate) const MAX_STEPS: usize = 500;
/// Bytes that what can be undone may take: replacing a word all over a long document, or deleting
/// it all, keeps a copy of it each time.
pub(crate) const MAX_WEIGHT: usize = 128 << 20;
/// Tables inside others that can be made here. The reader goes a little further.
const MAX_TABLES_INSIDE: usize = 20;

/// Position in a paragraph, in bytes of `Paragraph::logical`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct TextPos {
    pub p: u32,
    pub i: u32,
}
/// Anchor and cursor.
pub type Selection = (TextPos, TextPos);

#[derive(Clone, Debug, PartialEq)]
pub enum CharFormat {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Strike(bool),
    Size(f32),
    /// The next size or, with a negative one, the one before: each letter from its own.
    Grow(i32),
    Font(String),
    Color(Option<u32>),
    Background(Option<u32>),
    /// Kind of underline and its own colour, if it has one.
    UnderlineKind(Option<Underline>, Option<u32>),
    /// Kind of line above the letters and its own colour, if it has one.
    Overline(Option<(Underline, Option<u32>)>),
    DoubleStrike(bool),
    Caps(bool),
    SmallCaps(bool),
    Hidden(bool),
    /// Superscript (1), subscript (-1) or neither.
    Position(i8),
    /// Points above the baseline, with the same size.
    Raise(f32),
    /// Points added after each letter.
    Spacing(f32),
    /// Width of the letters in per cent.
    Stretch(u16),
    Outline(bool),
    Shadow(bool),
    /// Raised (1), sunken (-1) or neither.
    Relief(i8),
    /// Thickness and colour of the line around the letters; one with other things keeps them.
    Border(Option<Side>),
    /// The mark over or under each letter.
    Emphasis(crate::Emphasis),
    /// What the font is asked for in one of the groups of `ooxml::font_features`, as it writes it.
    Features(ooxml::font_features::Group, String),
    /// How little is seen through the letters, in per cent, and their colour if they have none of their own.
    Opacity(u8, Option<u32>),
    /// Degrees that the letters are turned, anticlockwise (0, 90 or 270), and whether they are fitted to the line.
    Turn(u16, bool),
    /// Language tag; empty, the one of the document; `zxx`, not checked.
    Language(String),
    Clear,
}
#[derive(Clone, Debug, PartialEq)]
pub enum ParaFormat {
    Align(Align),
    /// Key of `Editor::styles`.
    Style(String),
    /// Bulleted or numbered; without a value, none.
    List(Option<bool>),
    Level(i32),
    LineSpacing(f32),
    /// Everything in the paragraph dialog.
    Change(Box<ParaChange>),
}

/// Replacement of some children with others. Applying it gives the opposite one.
struct Subst {
    parent: u32,
    i: usize,
    n: usize,
    new_ones: Vec<Child>,
}
struct Step {
    id: u64,
    changes: Vec<Subst>,
    before: Selection,
    after: Selection,
    /// What is typed next is merged with this step.
    opened: bool,
    /// Letters erased one by one: they are undone apart from those typed before and after.
    erased: bool,
    /// Where it was looked for in what it replaced, before and after.
    within: Vec<find_format::Moved>,
    /// Bytes that `changes` takes.
    weight: usize,
    /// What nothing before it had touched.
    touched: Vec<u32>,
    /// It took away some words and a space beside them, that comes back if something is written there next.
    gap: Option<Box<move_text::Gap>>,
}
/// What is no longer as it was in the file.
#[derive(Default)]
struct Touched {
    ids: HashSet<u32>,
    /// Since the last step.
    fresh: Vec<u32>,
}
impl Touched {
    fn insert(&mut self, id: u32) {
        if self.ids.insert(id) {
            self.fresh.push(id);
        }
    }
    /// A box with something touched loses its copy for old programs, which would say something else.
    /// It has it again when all of that is undone. Says whether there was something to do.
    fn old_copies(&self, root: &mut Elem, kept: &mut HashMap<u32, Elem>) -> bool {
        let mut done = false;
        if self.ids.is_empty() && kept.is_empty() {
            return done;
        }
        root.walk_mut(&mut |x| {
            if !x.is("AlternateContent") {
                return;
            }
            let mut changed = false;
            x.walk(&mut |y| changed |= self.ids.contains(&y.id));
            let old = x.child("Fallback");
            if changed {
                if let Some(f) = old.cloned() {
                    x.remove("Fallback");
                    kept.insert(x.id, f);
                    done = true;
                }
            } else if old.is_none() {
                if let Some(f) = kept.remove(&x.id) {
                    x.children.push(Child::E(f));
                    done = true;
                }
            }
        });
        done
    }
}
fn weight(v: &[Subst]) -> usize {
    v.iter().flat_map(|s| &s.new_ones).map(Child::weight).sum()
}
/// Paragraphs copied with their format, and the part they come from: pictures and links are named
/// in its relationships. Last, whether what was copied stops inside its last paragraph: its format is
/// not what was copied then, and the text goes into the paragraph where it is pasted. And the page
/// sections that go whole in it.
#[derive(Clone, Debug)]
pub struct Clip(pub(crate) Vec<Elem>, pub(crate) String, pub(crate) bool, pub(crate) section_moves::Taken);
impl Clip {
    /// It stops inside its last paragraph.
    pub fn is_partial(&self) -> bool {
        self.2
    }
}

/// Another part edited together with the document: notes, comments, headers and footers.
/// Its elements carry identifiers from the same main tree, so they are not repeated.
pub(crate) struct Part {
    pub name: String,
    pub tree: Tree,
    /// Changed since it was written into the package.
    pub dirty: bool,
}

pub struct Editor {
    pub(crate) q: Package,
    pub(crate) part: String,
    pub(crate) tree: Tree,
    pub(crate) others: Vec<Part>,
    /// Group of each editable paragraph: movements do not cross from the body into a note.
    groups: HashMap<u32, u32>,
    /// Author of the tracked changes.
    pub author: String,
    /// The last paragraph written in, until its cell is left: see `cell_numbers`.
    typed_in: Option<u32>,
    /// Where a link that was chosen is being written over: what is typed there next is still in it.
    over_link: Option<(TextPos, bool)>,
    /// Find and replace options.
    pub search: Search,
    /// Replaces only where the text has this format.
    pub format: search::Format,
    /// Replaces only inside these stretches of each paragraph, which follow what changes in them.
    within: Option<find_format::Within>,
    /// How what is replaced ends up looking.
    pub new_format: search::Format,
    /// Next change or comment identifier; 0 if it has not been looked up yet.
    next_rev: u64,
    /// The first of the changes that are of the author, if it is not enough that they have the name: see `own_from_now`.
    own_from: u64,
    /// Something has been done that the tracked changes do not say, though they are on.
    pub unrecorded: bool,
    /// A control has just stopped taking its value from the data of the document. Whoever shows it takes it.
    pub unlinked: bool,
    /// There are styles that were not there: whoever has the list of them takes it.
    pub new_styles: bool,
    /// The step that gave a shape its first letters: the next ones go with them.
    first_words: u64,
    /// The last change did not need the whole document read again.
    #[cfg(test)]
    pub(crate) reread_alone: bool,
    /// Nor the rest of the table it is in.
    #[cfg(test)]
    pub(crate) cell_alone: bool,
    /// Prefix of the Word elements.
    pre: String,
    images: Images,
    /// Styles, lists, settings and theme as last read, with what the package had: they are looked
    /// at with every letter typed.
    apart: HashMap<String, (Option<std::sync::Arc<Vec<u8>>>, ooxml::xml::Node)>,
    pub doc: Document,
    /// Editable paragraphs, in order.
    ids: Vec<u32>,
    order: HashMap<u32, usize>,
    /// There are controls with their value in another part, or with placeholder text.
    linked: bool,
    /// The document is protected: only its form fields can be changed.
    forms_only: bool,
    /// What it is protected with, forms included.
    guard: Option<ooxml::protection::Protection>,
    /// What is being done is what the protection allows.
    let_through: bool,
    /// What may be changed of it, once it has been looked for, and the numbers of the zones while something is done.
    zones: Option<open_zones::Zones>,
    checking: Option<Arc<HashSet<String>>>,
    /// What an empty form field shows, in the language of the program.
    pub form_hint: String,
    /// The same in a list and in a date, where something is chosen.
    pub pick_hints: [String; 2],
    /// A field is being filled in.
    filling: bool,
    /// The change is to the sections themselves, not to what they hold.
    on_sections: bool,
    /// Whether what this step has deleted begins where a section does.
    section_went: Option<bool>,
    /// Why the change being made cannot be done.
    refused: Option<&'static str>,
    in_progress: Vec<Subst>,
    /// The file had notes or comments marked where they cannot be.
    moved_marks: bool,
    /// Some bookmark may have to go back to its name ([`Editor::names_back`]): the numbers of those
    /// of what had been moved before.
    names_moved: Option<HashSet<String>>,
    /// It put or took away some linked text box.
    links_touched: bool,
    /// A paragraph with a caption has come or gone in the step under way.
    captions_touched: bool,
    /// The file has a theme, or has been given one.
    with_theme: bool,
    done: Vec<Step>,
    /// Inside operations made of several steps, one inside another.
    gathering: usize,
    undone: Vec<Step>,
    next: u64,
    /// State the document is left in when everything is undone.
    base: u64,
    saved: u64,
    /// Whether the file says that changes are tracked: turning it on is something to save.
    tracking_saved: bool,
    touched: Touched,
    /// The copies for old programs that were taken out, by what they were in.
    old_copies: HashMap<u32, Elem>,
    /// Parts of the charts that were made or replaced.
    charts: Vec<String>,
    /// Those of the SmartArts that were changed, before and after.
    arts_made: Vec<String>,
    /// Those of the objects with a document inside: their contents and their pictures.
    embedded: Vec<String>,
    /// The relationships that what was last copied names.
    copied_ids: HashSet<String>,
    /// What changed since the last read.
    pending: Pending,
    /// The marks of notes there are in the document, once they have been needed.
    note_marks: Option<notes_alone::Marks>,
    /// What changed since the last time it was asked.
    change: Change,
    /// Several selections at once.
    ranges: ranges::Ranges,
    /// What was selected before the operation going on, and the first step it makes.
    came_from: Option<(Selection, u64)>,
    /// How the number of each page is written, for the indexes and references (`lend_page_labels`).
    page_labels: Vec<String>,
    /// How many pages each section has (`lend_section_pages`).
    section_pages: Vec<u32>,
    /// Where the last paragraph asked for was, that is nearly always the next one too.
    last: std::sync::Mutex<Place>,
    /// The last selection asked for, of which version, and with its tables: see [`Self::spread`].
    wide: std::sync::Mutex<Option<(u64, Selection, Selection)>>,
}
/// A paragraph: where it is in the tree of its part, and its section and block in the document.
#[derive(Default)]
struct Place {
    /// The part it is in; `None` if it is the document.
    part: Option<usize>,
    path: Vec<usize>,
    /// The section, and the way from its blocks: a block and, in a table, its row and its cell.
    block: (usize, Vec<usize>),
}
impl Place {
    /// What contains the last one does not take its place: the next one follows it, not that.
    fn keep(&mut self, path: &[usize]) {
        if !self.path.starts_with(path) {
            self.path = path.to_vec();
        }
    }
}
/// Paragraphs replaced (before and after) since the last read, if there are no other changes.
#[derive(Default)]
struct Pending {
    all: bool,
    /// Only the text or the state of some comment has changed.
    comments: bool,
    paragraphs: Vec<(Elem, Elem)>,
    /// A paragraph cut in two (Enter): before, and the two halves.
    split: Vec<(Elem, Elem, Elem)>,
    /// Two paragraphs joined in one (Backspace at the start): before, and the result.
    join: Vec<(Elem, Elem, Elem)>,
    /// Notes that were put in their part or taken from it: whether they are endnotes, and their number.
    notes: Vec<(bool, String)>,
}
/// Which part of the document has to be laid out again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Nothing,
    /// A single body paragraph, or text inside a single table of the body: section and block.
    Paragraph(usize, usize),
    /// The same with a paragraph more or less in that table, or in the text of a footnote.
    Block(usize, usize),
    /// A body paragraph (section and block) cut in two: it and the next block are new.
    Split(usize, usize),
    /// A body paragraph (section and block) and the next one became one, in the place of the first.
    Join(usize, usize),
    /// A paragraph of the body (section and block) with some note more or less: the numbers of those
    /// after it are others.
    Notes(usize, usize),
    /// The text of a note that goes after all the rest: the section and the block that refer to it,
    /// which one of all the blocks there it is ([`Document::place_at_the_end`]), and how many more
    /// there are now, just after it.
    End { at: (usize, usize), block: usize, more: isize },
    /// Only the comments, which do not move the text.
    Comments,
    /// The text of a header or a footer, and nothing of the rest.
    Story,
    All,
}
impl Change {
    /// The same for who only looks at the text of the body and at its notes, and not at the pages.
    pub fn in_text(self) -> Change {
        match self {
            Change::Notes(s, b) => Change::Paragraph(s, b),
            Change::End { at: (s, b), .. } => Change::Paragraph(s, b),
            c => c,
        }
    }
    /// This one after another that nobody has seen yet.
    fn after(self, before: Change) -> Change {
        match (before, self) {
            (Change::Nothing, c) => c,
            (a, c) if a == c => c,
            // Everything after it is laid out anyway.
            (Change::Paragraph(s, b), Change::Notes(x, y)) | (Change::Notes(x, y), Change::Paragraph(s, b)) if (s, b) == (x, y) => Change::Notes(s, b),
            _ => Change::All,
        }
    }
}
/// The cells a paragraph is in, the innermost first: its table, its first column and itself.
/// Each block is looked at once, however many tables are inside others.
fn cells_around<'a>(blocks: &'a [Block], p: u32, out: &mut Vec<(&'a Table, usize, &'a Cell)>) -> bool {
    blocks.iter().any(|b| match b {
        Block::Paragraph(q) => q.id == p,
        Block::Table(t) => t.rows.iter().any(|r| {
            let mut at = r.before;
            r.cells.iter().any(|c| {
                let from = at;
                at += c.columns;
                let has = cells_around(&c.blocks, p, out);
                if has {
                    out.push((t, from, c));
                }
                has
            })
        }),
    })
}
/// Width for the text of the table cell a paragraph is in, when the outermost table has `w`.
pub(crate) fn room_in_cell(blocks: &[Block], p: u32, w: f32) -> f32 {
    let mut cells = vec![];
    cells_around(blocks, p, &mut cells);
    cells.iter().rev().fold(w, |w, (t, from, c)| (t.column_widths(w).iter().skip(*from).take(c.columns).sum::<f32>() - c.margin[1] - c.margin[3]).max(4.))
}
/// The paragraphs of a table without drawings, nested tables included, in reading order.
fn cell_paragraphs(b: &mut Block, f: &mut dyn FnMut(&mut Paragraph)) {
    match b {
        Block::Paragraph(p) => f(p),
        Block::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).flat_map(|c| &mut c.blocks).for_each(|b| cell_paragraphs(b, f)),
    }
}
/// The children of a table or of a row: the one at `at` as `one` makes it, those of its kind only
/// with their properties, and the rest as they are. Also which one of its kind it is. Nothing if
/// some may be inside something else.
fn bare(e: &Elem, at: usize, [kind, properties]: [&str; 2], one: Elem) -> Option<(Elem, usize)> {
    let (mut r, mut n, mut k, mut one) = (e.childless(), 0, None, Some(one));
    for (i, x) in e.children.iter().enumerate() {
        let Child::E(x) = x else { continue };
        if matches!(x.local(), "sdt" | "ins" | "customXml") {
            return None;
        }
        r.children.push(Child::E(if i == at {
            k = Some(n);
            one.take()?
        } else if x.is(kind) {
            with_only(x, properties)
        } else {
            x.clone()
        }));
        n += x.is(kind) as usize;
    }
    Some((r, k?))
}
fn with_only(e: &Elem, child: &str) -> Elem {
    let mut r = e.childless();
    r.children.extend(e.child(child).map(|p| Child::E(p.clone())));
    r
}
/// A table with only some paragraphs in one of its cells, and which row and cell it is. How they
/// look depends on the table, on the place of the cell and on nothing else.
fn bare_table(t: &Elem, row: usize, cell: usize, inside: &[&Elem]) -> Option<(Elem, usize, usize)> {
    let r = t.at_path(&[row])?;
    let mut c = with_only(r.at_path(&[cell])?, "tcPr");
    c.children.extend(inside.iter().map(|e| Child::E((*e).clone())));
    let (r, k) = bare(r, cell, ["tc", "tcPr"], c)?;
    let (t, n) = bare(t, row, ["tr", "trPr"], r)?;
    Some((t, n, k))
}
/// The blocks a paragraph is one of, and which: those of a cell, if it is in a table.
fn holder(b: &[Block], p: u32) -> Option<(&[Block], usize)> {
    if let Some(k) = b.iter().position(|b| matches!(b, Block::Paragraph(q) if q.id == p)) {
        return Some((b, k));
    }
    b.iter().find_map(|b| match b {
        Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).find_map(|c| holder(&c.blocks, p)),
        _ => None,
    })
}
/// The same to change them: the cells it is in have another text.
fn holder_mut(b: &mut Vec<Block>, p: u32) -> Option<(&mut Vec<Block>, usize)> {
    match b.iter().position(|b| matches!(b, Block::Paragraph(q) if q.id == p)) {
        Some(k) => Some((b, k)),
        None => b.iter_mut().find_map(|b| in_cells(b, p)),
    }
}
fn in_cells(b: &mut Block, p: u32) -> Option<(&mut Vec<Block>, usize)> {
    match b {
        Block::Table(t) => t.rows.iter_mut().find_map(|r| {
            let (i, found) = r.cells.iter_mut().enumerate().find_map(|(i, c)| Some((i, holder_mut(&mut c.blocks, p)?)))?;
            if let Some(t) = r.texts.get_mut(i) {
                *t = TextStamp::default();
            }
            Some(found)
        }),
        _ => None,
    }
}
/// What depends on what comes earlier in the document, or affects what comes after.
fn depends(e: &Elem) -> bool {
    is_note(e) || depends_but_notes(e) || e.elems().any(depends)
}
/// Whether two blocks have the same paragraphs, with those of their boxes, but for some.
fn same_inside(a: &Block, b: &Block, but: &[u32]) -> bool {
    let ids = |b: &Block| {
        let mut v = vec![];
        paragraphs(std::slice::from_ref(b), &mut |p| if !but.contains(&p.id) { v.push(p.id) });
        v
    };
    ids(a) == ids(b)
}
fn is_note(e: &Elem) -> bool {
    matches!(e.local(), "footnoteReference" | "endnoteReference")
}
/// The same without the references to notes, which `Editor::read_alone` knows how to read.
fn depends_but_notes(e: &Elem) -> bool {
    // A merge field always shows the same.
    if e.is("fldSimple") && e.attr("instr").is_some_and(|i| crate::merge::parse_field(&i).is_some()) {
        return e.elems().any(depends_but_notes);
    }
    depends_by_itself(e) || e.elems().any(depends_but_notes)
}
fn depends_by_itself(e: &Elem) -> bool {
    matches!(
        e.local(),
        "fldChar" | "instrText" | "fldSimple" | "footnoteRef" | "endnoteRef" | "drawing" | "pict" | "object" | "sectPr" | "AlternateContent" | "sdt" | "oMath" | "oMathPara" | "commentRangeStart" | "commentRangeEnd"
    )
}
/// What a paragraph has besides text that others may depend on, in order.
#[derive(PartialEq)]
enum Mark<'a> {
    /// The element as it is, with all it holds.
    Whole(&'a Elem),
    /// Its name and attributes: the text it holds may change.
    Tag(&'a str, Vec<(&'a str, &'a str)>),
}
fn marks<'a>(e: &'a Elem, v: &mut Vec<Mark<'a>>) {
    for x in e.elems() {
        match x.local() {
            "commentRangeStart" | "commentRangeEnd" | "fldSimple" | "sdt" => v.push(Mark::Tag(x.local(), x.list())),
            "sdtPr" | "sectPr" | "footnoteRef" | "endnoteRef" => v.push(Mark::Whole(x)),
            _ if depends_by_itself(x) => {
                v.push(Mark::Whole(x));
                continue;
            }
            _ => {}
        }
        marks(x, v);
    }
}
/// Whether nothing opened in it stays open for what follows, or closes what was open before: the
/// fields and the ranges of the comments.
fn closed(e: &Elem) -> bool {
    closed_but(e, false)
}
/// The same, but for the comments with `spans`.
fn closed_but(e: &Elem, spans: bool) -> bool {
    let (mut good, mut fields, mut open) = (true, 0, vec![]);
    e.walk(&mut |x| match x.local() {
        "sectPr" | "footnoteRef" | "endnoteRef" => good = false,
        "fldChar" => match x.attr("fldCharType").as_deref() {
            Some("begin") => fields += 1,
            Some("end") => {
                fields -= 1;
                good &= fields >= 0;
            }
            _ => {}
        },
        "commentRangeStart" if !spans => open.push(x.attr("id")),
        "commentRangeEnd" if !spans => {
            let id = x.attr("id");
            let n = open.len();
            open.retain(|o| *o != id);
            good &= open.len() < n;
        }
        _ => {}
    });
    good && fields == 0 && open.is_empty()
}
/// Whether from one to the other only text changes, and nothing outside depends on it: comments,
/// fields and pictures are the same, and each one is whole in it.
fn only_text(old: &Elem, new: &Elem) -> bool {
    only_text_but(old, new, false)
}
fn only_text_but(old: &Elem, new: &Elem, spans: bool) -> bool {
    if !depends_but_notes(old) && !depends_but_notes(new) {
        return true;
    }
    let (mut a, mut b) = (vec![], vec![]);
    marks(old, &mut a);
    marks(new, &mut b);
    a == b && closed_but(old, spans) && closed_but(new, spans)
}
fn empty_node(name: &str) -> ooxml::xml::Node {
    ooxml::xml::Node::from_parts(name.as_bytes(), vec![], vec![], String::new(), 0)
}
/// Whether what some paragraphs have besides text is, in the same order, in the others that take
/// their place, and each thing is whole in one of them.
fn only_parted(old: &[&Elem], new: &[&Elem]) -> bool {
    let all = || old.iter().chain(new);
    if !all().any(|e| depends_but_notes(e)) {
        return true;
    }
    let mut linked = false;
    all().for_each(|e| e.walk(&mut |x| linked |= x.is("linkedTxbx") || x.is("txbx") && x.attr("id").is_some() || x.attr("style").is_some_and(|s| s.contains("mso-next-textbox"))));
    let (mut a, mut b) = (vec![], vec![]);
    old.iter().for_each(|e| marks(e, &mut a));
    new.iter().for_each(|e| marks(e, &mut b));
    !linked && a == b && all().all(|e| closed(e))
}
/// The paragraphs of a block, with those of its boxes.
fn ids_in(p: &Paragraph) -> Vec<u32> {
    let mut v = vec![p.id];
    p.chunks.iter().for_each(|c| if let RunContent::Object(o) = &c.content { o.drawing.paragraphs(&mut |q| if q.id != 0 { v.push(q.id) }) });
    v
}
/// The comments that some text of some paragraphs has.
fn commented_in(v: &[&Paragraph]) -> HashSet<String> {
    v.iter().flat_map(|p| commented(p)).map(String::from).collect()
}
/// The comments that some text of a paragraph has.
fn commented(p: &Paragraph) -> Vec<&str> {
    let mut v: Vec<&str> = p.chunks.iter().filter_map(|r| r.prop.comment.as_deref()).flat_map(|c| c.split(' ')).collect();
    v.light_sort();
    v.dedup();
    v
}
/// The notes that some blocks refer to, in order.
fn notes_of(b: &[Block]) -> Vec<usize> {
    let mut v = vec![];
    paragraphs(b, &mut |p| v.extend(p.chunks.iter().filter_map(|r| if let RunContent::Note(i) = r.content { Some(i) } else { None })));
    v
}

const R_ORDER: &[&str] = &[
    "rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline", "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish",
    "webHidden", "color", "spacing", "w", "kern", "position", "sz", "szCs", "highlight", "u", "effect", "bdr", "shd", "fitText", "vertAlign", "rtl", "cs", "em", "lang",
    "eastAsianLayout", "specVanish", "oMath", "overline", "textFill", "ligatures", "numForm", "numSpacing", "stylisticSets", "cntxtAlts", "features", "rPrChange",
];
/// Word's name of a kind of line.
fn line_name(k: Underline) -> &'static str {
    match k {
        Underline::Simple => "single",
        Underline::Double => "double",
        Underline::Points => "dotted",
        Underline::Dashed => "dash",
        Underline::Thick => "thick",
        Underline::Wave => "wave",
        Underline::Words => "words",
    }
}
/// Whether an element, or something it says, is only of this program.
fn is_ours(x: &Elem) -> bool {
    x.prefix() == "ro" || x.has_attrs_of("ro")
}
/// If there is something only of this program in a part, the part says that others can go past it.
fn say_ours(root: &mut Elem) {
    let (mut ours, mut newer) = (false, false);
    root.walk(&mut |x| {
        ours = ours || is_ours(x);
        newer = newer || x.prefix() == "w14";
    });
    if newer {
        ignorable(root, "w14", letters::W14);
    }
    if ours {
        ignorable(root, "ro", ooxml::chart::ODF_URI);
    }
}
/// Other programs can go without what is of a namespace, if it is there.
fn ignorable(root: &mut Elem, prefix: &str, uri: &str) {
    if root.attr(&format!("xmlns:{prefix}")).is_none() {
        root.set_attr(&format!("xmlns:{prefix}"), uri);
    }
    if root.attr("xmlns:mc").is_none() {
        root.set_attr("xmlns:mc", "http://schemas.openxmlformats.org/markup-compatibility/2006");
    }
    let v = root.attr("Ignorable").unwrap_or_default();
    if !v.split_whitespace().any(|x| x == prefix) {
        root.set_attr("mc:Ignorable", format!("{v} {prefix}").trim());
    }
}
pub(crate) const PPR_ORDER: &[&str] = &[
    "pStyle", "keepNext", "keepLines", "pageBreakBefore", "framePr", "widowControl", "numPr", "suppressLineNumbers", "pBdr", "shd", "tabs", "suppressAutoHyphens", "kinsoku",
    "wordWrap", "overflowPunct", "topLinePunct", "autoSpaceDE", "autoSpaceDN", "bidi", "adjustRightInd", "snapToGrid", "spacing", "ind", "contextualSpacing", "mirrorIndents",
    "suppressOverlap", "jc", "textDirection", "textAlignment", "textboxTightWrap", "outlineLvl", "divId", "cnfStyle", "spaces", "rPr", "sectPr", "pPrChange",
];
/// Internal name, display name, and properties if it has to be created.
const STYLES: [(&str, &str, &str, &str); 11] = [
    ("normal", "Normal", "", ""),
    ("heading 1", "Título 1", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"360\" w:after=\"80\"/><w:outlineLvl w:val=\"0\"/>", "<w:color w:val=\"1F4E79\"/><w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/>"),
    ("heading 2", "Título 2", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"1\"/>", "<w:color w:val=\"1F4E79\"/><w:sz w:val=\"30\"/><w:szCs w:val=\"30\"/>"),
    ("heading 3", "Título 3", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"2\"/>", "<w:b/><w:bCs/><w:color w:val=\"1F4E79\"/><w:sz w:val=\"25\"/><w:szCs w:val=\"25\"/>"),
    ("heading 4", "Título 4", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"160\" w:after=\"40\"/><w:outlineLvl w:val=\"3\"/>", "<w:b/><w:bCs/><w:i/><w:iCs/><w:color w:val=\"1F4E79\"/><w:sz w:val=\"23\"/><w:szCs w:val=\"23\"/>"),
    ("heading 5", "Título 5", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"140\" w:after=\"40\"/><w:outlineLvl w:val=\"4\"/>", "<w:color w:val=\"1F4E79\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>"),
    ("heading 6", "Título 6", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"140\" w:after=\"40\"/><w:outlineLvl w:val=\"5\"/>", "<w:i/><w:iCs/><w:color w:val=\"1F4E79\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>"),
    ("title", "Título", "<w:spacing w:after=\"120\"/><w:contextualSpacing/>", "<w:sz w:val=\"56\"/><w:szCs w:val=\"56\"/>"),
    ("subtitle", "Subtítulo", "<w:spacing w:after=\"160\"/>", "<w:color w:val=\"595959\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/>"),
    ("caption", "Leyenda", "<w:spacing w:before=\"60\" w:after=\"200\"/>", "<w:i/><w:iCs/><w:color w:val=\"44546A\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/>"),
    ("quote", "Cita", "<w:spacing w:before=\"160\" w:after=\"160\"/><w:ind w:left=\"567\" w:right=\"567\"/>", "<w:i/><w:iCs/><w:color w:val=\"404040\"/>"),
];
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// Whether a style identifier is the one given to the built-in style of this key of `Editor::styles`.
pub fn made_from(key: &str, id: &str) -> bool {
    key.strip_prefix('+').is_some_and(|n| own_id(n) == id)
}
fn own_id(name: &str) -> String {
    format!("Of{}", name.replace(' ', ""))
}

// ---------- On a single paragraph ----------

/// Segments with their start.
fn runs(f: &[Font]) -> impl Iterator<Item = (u32, Font)> + '_ {
    f.iter().scan(0, |p, x| {
        let a = *p;
        *p += x.len;
        Some((a, *x))
    })
}
fn len(f: &[Font]) -> u32 {
    f.iter().map(|x| x.len).sum()
}
fn set_t(e: &mut Elem, s: &str) {
    e.set_text(s);
    if s.starts_with(' ') || s.ends_with(' ') || s.contains("  ") {
        e.set_attr("xml:space", "preserve");
    }
}
/// With nothing inside but its properties.
fn stub(e: &Elem) -> bool {
    if e.is("sdt") {
        return e.child("sdtContent").is_some_and(|c| c.elems().next().is_none());
    }
    if e.is("oMathPara") {
        return e.elems().all(|h| h.is("oMathParaPr"));
    }
    if e.is("ruby") {
        return e.child("rubyBase").is_none_or(|b| b.elems().next().is_none());
    }
    matches!(e.local(), "r" | "hyperlink" | "smartTag" | "ins" | "moveTo" | "del" | "moveFrom" | "Choice" | "AlternateContent" | "fldSimple")
        && e.elems().all(|h| matches!(h.local(), "rPr" | "smartTagPr" | "Fallback" | "bookmarkStart" | "bookmarkEnd" | "proofErr"))
        && e.elems().all(|h| !h.local().starts_with("bookmark"))
}
/// Removes an element and whatever is left empty around it.
fn remove(e: &mut Elem, id: u32) -> bool {
    #[cfg(test)]
    many::WALKS.set(many::WALKS.get() + e.children.len());
    let Some(i) = e.children.iter().position(|h| matches!(h, Child::E(x) if x.find(id).is_some())) else { return false };
    let Child::E(x) = &mut e.children[i] else { return false };
    if x.id == id || remove(x, id) && stub(x) {
        e.children.remove(i);
    }
    true
}
// A field (date, reference, table of contents…) keeps its last result, which is lost when it is updated.
// What is typed at its edges goes outside.
#[derive(Default)]
struct Field {
    /// Begin and end marks, if they are in the paragraph.
    begin: Option<u32>,
    end: Option<u32>,
    simple: bool,
    inside: HashSet<u32>,
    /// Marks and instructions.
    marks: Vec<u32>,
}
/// Fields of a paragraph, not counting those inside others.
fn fields(p: &Elem) -> Vec<Field> {
    #[cfg(test)]
    many::WALKS.set(many::WALKS.get() + p.children.len());
    struct Est {
        v: Vec<Field>,
        depth: u32,
        /// In the result of the outer one, and not in its instruction.
        result: bool,
        seen: HashSet<u32>,
    }
    fn inspect(e: &Elem, z: &mut Est) {
        for x in e.elems().filter(|x| !matches!(x.local(), "txbxContent" | "pPr" | "rPr")) {
            match x.local() {
                "fldSimple" if z.depth == 0 => {
                    let mut c = Field { begin: Some(x.id), end: Some(x.id), simple: true, ..Default::default() };
                    x.walk(&mut |y| {
                        c.inside.insert(y.id);
                    });
                    z.v.push(c);
                    continue;
                }
                "fldChar" => match x.attr("fldCharType").as_deref() {
                    Some("begin") => {
                        if z.depth == 0 {
                            z.v.push(Field { begin: Some(x.id), ..Default::default() });
                            z.result = false;
                        }
                        z.depth += 1;
                    }
                    Some("separate") if z.depth == 1 => z.result = true,
                    Some("end") => {
                        if z.depth == 0 {
                            // It started in another paragraph.
                            z.v.push(Field { inside: z.seen.clone(), ..Default::default() });
                        }
                        z.depth = z.depth.saturating_sub(1);
                        if let Some(c) = z.v.last_mut().filter(|_| z.depth == 0) {
                            c.end = Some(x.id);
                            c.inside.insert(x.id);
                            c.marks.push(x.id);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
            z.seen.insert(x.id);
            if z.depth > 0 {
                if let Some(c) = z.v.last_mut() {
                    c.inside.insert(x.id);
                    // What a field shows inside the instruction of another is not seen: part of it.
                    if matches!(x.local(), "fldChar" | "instrText" | "delInstrText") || !z.result && matches!(x.local(), "t" | "tab" | "br" | "fldSimple") {
                        c.marks.push(x.id);
                    }
                }
            }
            inspect(x, z);
        }
    }
    let mut z = Est { v: vec![], depth: 0, result: false, seen: HashSet::new() };
    inspect(p, &mut z);
    z.v
}
/// If the position is right at the edge of a field, where to cut to stay outside it.
fn border(p: &Elem, f: &[Font], i: u32) -> Option<(Vec<usize>, Cut)> {
    let left = runs(f).find(|(a, x)| i > *a && i <= a + x.len);
    if left.is_some_and(|(a, x)| i < a + x.len) {
        return None;
    }
    let right = runs(f).find(|(a, x)| *a == i && x.len > 0);
    let v = fields(p);
    if v.is_empty() {
        return ruby::edge(p, left.map(|x| x.1.id), right.map(|x| x.1.id));
    }
    let en = |x: Option<(u32, Font)>| x.and_then(|x| v.iter().position(|c| c.inside.contains(&x.1.id)));
    let (ci, cd) = (en(left), en(right));
    if ci == cd {
        return ruby::edge(p, left.map(|x| x.1.id), right.map(|x| x.1.id));
    }
    if let Some(c) = ci.map(|c| &v[c]).filter(|c| c.end.is_some()) {
        return Some((p.path(c.end?)?, Cut::After));
    }
    let c = cd.map(|c| &v[c])?;
    Some((p.path(c.begin?)?, Cut::Before))
}
/// Opens a gap at a point, splitting the run if needed. Returns the parent and the place.
fn split_apart(a: &mut Tree, p: &mut Elem, c: &[usize], m: Cut) -> Option<(Vec<usize>, usize)> {
    let r = c.len() - 1;
    if !p.at_path(&c[..r])?.is("r") {
        return Some((c[..r].to_vec(), c[r] + matches!(m, Cut::After) as usize));
    }
    let parent = c[..r - 1].to_vec();
    let e = p.at_path_mut(&c[..r])?;
    let n = cut(a, e, &c[r..], m);
    let excess = stub(e);
    let x = p.at_path_mut(&parent)?;
    let mut k = c[r - 1];
    if excess {
        x.children.remove(k);
    } else {
        k += 1;
    }
    if !stub(&n) {
        x.children.insert(k, Child::E(n));
    }
    Some((parent, k))
}
/// Path to the alternative (`AlternateContent`) an element is in.
fn alternate(p: &Elem, id: u32) -> Option<(Vec<usize>, usize)> {
    #[cfg(test)]
    many::WALKS.set(many::WALKS.get() + p.children.len());
    let c = p.path(id)?;
    let n = (0..c.len()).find(|n| p.at_path(&c[..*n]).is_some_and(|e| e.is("AlternateContent")))?;
    Some((c[..n].to_vec(), c[n]))
}
/// Keeps only the version that is shown: changing one and not the other would show different things in each program.
fn open_alternate(p: &mut Elem, id: u32) {
    let Some((c, branch)) = alternate(p, id) else { return };
    let Some((k, parent)) = c.split_last() else { return };
    let Some(x) = p.at_path_mut(parent) else { return };
    let Some(Child::E(e)) = x.children.get_mut(*k) else { return };
    let Some(Child::E(r)) = e.children.get_mut(branch) else { return };
    let v = std::mem::take(&mut r.children);
    x.children.splice(*k..*k + 1, v);
}
/// The same, if the position falls in the middle of a text with alternatives.
fn open_at(p: &mut Elem, f: &[Font], i: u32) {
    if let Some((_, x)) = runs(f).find(|(a, x)| x.id != 0 && x.text && i > *a && i < a + x.len) {
        open_alternate(p, x.id);
    }
}
/// What a page number, a date and the like are made of, for the element that stands for them in the
/// text: the end of the field, or what is inside a simple one. Nothing for any other element.
fn shown_field(p: &Elem, id: u32) -> Vec<u32> {
    #[cfg(test)]
    many::WALKS.set(many::WALKS.get() + p.children.len());
    fn inspect(e: &Elem, id: u32, v: &mut Vec<u32>, begins: &mut Vec<usize>) -> bool {
        for x in e.elems().filter(|x| !matches!(x.local(), "txbxContent" | "pPr" | "rPr")) {
            if x.is("r") {
                for y in x.elems().filter(|y| !y.is("rPr")) {
                    let kind = if y.is("fldChar") { y.attr("fldCharType") } else { None };
                    if kind.as_deref() == Some("begin") {
                        begins.push(v.len());
                    }
                    v.push(y.id);
                    if kind.as_deref() == Some("end") {
                        let begin = begins.pop();
                        if y.id == id {
                            // It may have begun in another paragraph.
                            v.drain(..begin.unwrap_or(v.len() - 1));
                            return true;
                        }
                    }
                }
            } else if x.is("fldSimple") && x.find(id).is_some() {
                *v = vec![x.id];
                return true;
            } else if inspect(x, id, v, begins) {
                return true;
            }
        }
        false
    }
    let mut v = vec![];
    if inspect(p, id, &mut v, &mut vec![]) { v } else { vec![] }
}
/// The runs of a piece of the text: one, but all of its own for a field.
fn runs_of(p: &Elem, x: &Font) -> Vec<u32> {
    let run = |id: u32| {
        let c = path(p, id)?;
        Some(p.at_path(&c[..c.len() - 1]).filter(|r| r.is("r"))?.id)
    };
    let field = if x.text { vec![] } else { shown_field(p, x.id) };
    match field[..] {
        [] => run(x.id).into_iter().collect(),
        [simple] if simple != x.id => {
            let mut v = vec![];
            p.find(simple).into_iter().for_each(|e| e.walk(&mut |r| v.extend(r.is("r").then_some(r.id))));
            v
        }
        _ => {
            let mut v: Vec<u32> = field.iter().filter_map(|id| run(*id)).collect();
            v.dedup();
            v
        }
    }
}
fn delete_in(p: &mut Elem, f: &[Font], a: u32, b: u32) {
    let rpr = format_at(p, f, a + 1);
    // With no result, the whole field goes.
    let mut marks = vec![];
    let all = fields(p);
    let homes = many::Homes::of(p);
    if !all.is_empty() {
        let all: Vec<Field> = all.into_iter().filter(|c| !c.simple && c.begin.is_some() && c.end.is_some()).collect();
        // Of each one, whether it shows something and whether some of it stays.
        let mut seen = vec![(false, false); all.len()];
        let owner: HashMap<u32, usize> = all.iter().enumerate().flat_map(|(k, c)| c.inside.iter().map(move |i| (*i, k))).collect();
        for (i, x) in runs(f).filter(|(_, x)| x.len > 0) {
            if let Some(k) = owner.get(&x.id) {
                seen[*k].0 = true;
                seen[*k].1 |= i < a || i + x.len > b;
            }
        }
        marks.extend(all.into_iter().zip(seen).filter(|(_, s)| s.0 && !s.1).flat_map(|(c, _)| c.marks));
        marks.extend(hidden_marks::found(p, f, (a, b), Taken::Between, true).into_iter().flat_map(|x| x.1));
        marks.extend(runs(f).filter(|(i, x)| x.id != 0 && !x.text && x.len > 0 && *i >= a && i + x.len <= b).flat_map(|(_, x)| homes.shown_field(x.id).to_vec()));
    }
    for (_, x) in runs(f).filter(|(i, x)| homes.alternates && x.id != 0 && a.max(*i) < b.min(i + x.len)) {
        // Drawings are removed with both versions; a text, or what comes from the fallback, is opened.
        if x.text || alternate(p, x.id).is_some_and(|(c, k)| p.at_path(&c).and_then(|e| e.children.get(k)).is_some_and(|h| matches!(h, Child::E(e) if e.is("Fallback")))) {
            open_alternate(p, x.id);
        }
    }
    for (begin, x) in runs(f) {
        let end = begin + x.len;
        let (d, h) = (a.max(begin), b.min(end));
        if x.id == 0 || d >= h {
            continue;
        }
        if d == begin && h == end {
            marks.push(x.id);
        } else if x.text {
            if let Some(t) = p.find_mut(x.id) {
                let mut s = t.text();
                s.replace_range((d - begin) as usize..(h - begin) as usize, "");
                set_t(t, &s);
            }
        }
    }
    many::remove_all(p, &marks.into_iter().collect());
    if a == 0 && b >= len(f) {
        set_mark(p, rpr);
    }
}
/// Keeps only the text that is shown when the changes are accepted.
fn clear_changes(e: &mut Elem) {
    let mut i = 0;
    while i < e.children.len() {
        match &mut e.children[i] {
            Child::E(x) if matches!(x.local(), "del" | "moveFrom") => {
                e.children.remove(i);
            }
            Child::E(x) if changes::is_rev(x) => {
                let v = std::mem::take(&mut x.children);
                e.children.splice(i..i + 1, v);
            }
            Child::E(x) => {
                if x.local().ends_with("Pr") {
                    x.children.retain(|h| !matches!(h, Child::E(y) if matches!(y.local(), "ins" | "del" | "cellIns" | "cellDel") || y.local().ends_with("PrChange")));
                }
                clear_changes(x);
                i += 1;
            }
            _ => i += 1,
        }
    }
}
/// Format that will be used to type in the empty paragraph.
fn set_mark(p: &mut Elem, rpr: Option<Elem>) {
    let (Some(mut r), Some(pp)) = (rpr, p.child_mut("pPr")) else { return };
    // That it was inserted or deleted is not format.
    let changed = changes::marks_of(Some(pp));
    r.children.retain(|h| !matches!(h, Child::E(m) if changes::is_rev(m)));
    r.children.splice(0..0, changed);
    pp.remove("rPr");
    insert(pp, r, PPR_ORDER);
}
/// Path to an element, without going deeper than the children of its run.
fn path(p: &Elem, id: u32) -> Option<Vec<usize>> {
    #[cfg(test)]
    many::WALKS.set(many::WALKS.get() + p.children.len());
    let mut c = p.path(id)?;
    let short = (0..c.len()).rev().find(|n| p.at_path(&c[..*n]).is_some_and(|e| e.is("r")))?;
    c.truncate(short + 1);
    Some(c)
}
/// An equation, which is in no run, or the paragraph of equations it is in.
fn equation_path(p: &Elem, id: u32) -> Option<Vec<usize>> {
    let mut c = p.path(id)?;
    let n = (1..=c.len()).find(|n| p.at_path(&c[..*n]).is_some_and(|e| matches!(e.local(), "oMath" | "oMathPara")))?;
    c.truncate(n);
    Some(c)
}
/// The run an element is in, or the equation it is.
fn unit(p: &Elem, id: u32) -> Option<Vec<usize>> {
    path(p, id).map(|mut c| {
        c.pop();
        c
    }).or_else(|| equation_path(p, id))
}
fn in_link(p: &Elem, id: u32) -> bool {
    p.path(id).is_some_and(|c| (0..c.len()).any(|n| p.at_path(&c[..n]).is_some_and(|e| e.is("hyperlink"))))
}
/// If a comment ends right after a run, the last of its marks: what is typed next goes after it. The
/// marks may be out of the change or the link that the run ends.
fn after_comment(p: &Elem, run: &[usize]) -> Option<Vec<usize>> {
    let reference = |e: &Elem| e.is("r") && e.child("commentReference").is_some();
    let mut last = None;
    let mut c = run.to_vec();
    if !p.at_path(&c)?.is("r") {
        return None;
    }
    while let Some((from, parent)) = c.split_last() {
        let holder = p.at_path(parent)?;
        for (k, x) in holder.children.iter().enumerate().skip(from + 1) {
            let Child::E(e) = x else { continue };
            let inserted = |e: &Elem| e.is("ins") && e.elems().next().is_some() && e.elems().all(reference);
            match e.local() {
                "commentRangeEnd" => last = Some([parent, &[k]].concat()),
                _ if last.is_some() && (reference(e) || inserted(e)) => last = Some([parent, &[k]].concat()),
                "bookmarkEnd" | "proofErr" => {}
                _ => return last,
            }
        }
        if !matches!(holder.local(), "ins" | "hyperlink") {
            break;
        }
        c.pop();
    }
    last
}
/// The same for a piece of the text, or for the end of a field.
fn comment_after(p: &Elem, id: u32) -> Option<Vec<usize>> {
    after_comment(p, &unit(p, id)?)
}
/// What is typed at a position goes after the link that ends there.
fn leaves_link(p: &Elem, f: &[Font], i: u32) -> bool {
    let linked = |x: Option<(u32, Font)>| x.is_some_and(|(_, x)| x.id != 0 && in_link(p, x.id));
    // What is struck out after it is as if it were not there.
    linked(runs(f).find(|(a, x)| i > *a && i == a + x.len)) && !linked(runs(f).find(|(a, x)| *a >= i && x.len > 0 && !x.deleted))
}
/// The links, the controls and the fields a piece of the text is in, from the outside in.
fn holders(p: &Elem, fields: &[Field], id: u32) -> Vec<u32> {
    let c = p.path(id).unwrap_or_default();
    let mut v: Vec<u32> = (1..c.len()).filter_map(|k| p.at_path(&c[..k])).filter(|e| matches!(e.local(), "hyperlink" | "sdt" | "fldSimple" | "ruby")).map(|e| e.id).collect();
    v.extend(fields.iter().filter(|c| !c.simple && c.inside.contains(&id)).filter_map(|c| c.end.or(c.begin)));
    v
}
/// How far a stretch goes on inside what holds a piece of its text.
fn same_holder(p: &Elem, f: &[Font], id: u32, a: u32, b: u32) -> u32 {
    let v = fields(p);
    let own = holders(p, &v, id);
    let end = runs(f).filter(|(i, x)| x.len > 0 && i + x.len > a && *i < b).find(|(_, x)| holders(p, &v, x.id) != own);
    end.map_or(b, |x| x.0.clamp(a, b))
}
/// A stretch that has been replaced: where its new text begins, from its start, how much of it is gone
/// and how long the new one is.
struct Done {
    from: u32,
    to: u32,
    at: u32,
    gone: u32,
    len: u32,
}
/// Where a place is after replacing some stretches, in order.
fn carried_along(v: &[Done], i: u32) -> u32 {
    let mut moved = 0;
    for x in v {
        if i < x.to {
            let i = if i <= x.from { i } else { x.from + x.at + (i - x.from).min(x.len) };
            return (i64::from(i) + moved).max(0) as u32;
        }
        moved += i64::from(x.len) - i64::from(x.gone);
    }
    (i64::from(i) + moved).max(0) as u32
}
/// Format for what is written, if it is not that of its place.
type Look = Option<Option<Elem>>;
fn clean_rpr(e: &Elem) -> Elem {
    let mut e = e.clone();
    for n in ["ins", "del", "moveFrom", "moveTo", "rPrChange"] {
        e.remove(n);
    }
    e
}
/// Format of what is typed at that position.
fn format_at(p: &Elem, f: &[Font], mut i: u32) -> Option<Elem> {
    // Past the boxes and note marks before it, but not past thousands of them.
    for _ in 0..50 {
        let near = runs(f).filter(|(_, x)| x.id != 0).min_by_key(|(a, x)| {
            // Preferably the one on the left.
            if i > *a && i <= a + x.len { 0 } else if i <= *a { (a - i) * 2 + 1 } else { (i - a - x.len) * 2 }
        });
        let Some((a, x)) = near else { break };
        let c = path(p, x.id)?;
        let run = &c[..c.len() - 1];
        // The box of a form has a letter of its own, which is not for its label.
        let boxed = x.form != 0 && (0..c.len()).any(|n| p.at_path(&c[..n]).is_some_and(|e| e.is("sdt") && e.child("sdtPr").is_some_and(|q| q.child("checkbox").is_some())));
        // What goes after a note mark looks like the text before it, not like the mark.
        let mark = i > a && p.at_path(&c).is_some_and(|e| matches!(e.local(), "footnoteReference" | "endnoteReference"));
        if (boxed || mark) && i > a && a > 0 {
            i = a;
            continue;
        }
        let mut r = p.at_path(run)?.child("rPr").map(clean_rpr)?;
        if boxed {
            r.remove("rFonts");
        }
        if mark {
            r.remove("vertAlign");
            r.remove("rStyle");
        }
        // How low a picture hangs is not for the letters beside it, nor for those that take its place.
        if p.at_path(&c).is_some_and(|e| matches!(e.local(), "drawing" | "pict" | "object" | "AlternateContent")) {
            r.remove("position");
        }
        return Some(r);
    }
    p.child("pPr")?.child("rPr").map(clean_rpr)
}
#[derive(Clone, Copy)]
enum Cut {
    Before,
    After,
    Inside(usize),
}
/// Splits an element in two at a point. Returns the second half.
fn cut(a: &mut Tree, e: &mut Elem, c: &[usize], m: Cut) -> Elem {
    let i = c[0];
    let mut right: Vec<Child>;
    if c.len() == 1 {
        let k = match m {
            Cut::Before => i,
            _ => i + 1,
        };
        right = e.children.split_off(k.min(e.children.len()));
        if let (Cut::Inside(b), Some(Child::E(t))) = (m, e.children.get_mut(i)) {
            let s = t.text();
            let mut n = a.copy(t);
            set_t(t, &s[..b]);
            set_t(&mut n, &s[b..]);
            right.insert(0, Child::E(n));
        }
    } else {
        right = e.children.split_off(i + 1);
        if let Some(Child::E(x)) = e.children.get_mut(i) {
            let d = cut(a, x, &c[1..], m);
            let empty = stub(x);
            if !stub(&d) {
                right.insert(0, Child::E(d));
            }
            if empty {
                e.children.remove(i);
            }
        }
    }
    let mut n = e.clone();
    n.children.clear();
    n.id = a.new_id();
    for h in e.elems().filter(|h| matches!(h.local(), "rPr" | "smartTagPr" | "pPr" | "sdtPr" | "rubyPr" | "rt")) {
        let mut h = a.copy(h);
        if h.is("sdtPr") {
            h.remove("id");
        }
        n.children.push(Child::E(h));
    }
    // The properties are already there: they are not repeated if the split left them on the right.
    right.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "rPr" | "pPr" | "sdtPr") && n.child(x.local()).is_some()));
    n.children.append(&mut right);
    n
}
/// Where to cut to separate what comes before and after a position.
fn point(p: &Elem, f: &[Font], i: u32) -> Option<(Vec<usize>, Cut)> {
    for (a, x) in runs(f).filter(|x| x.1.id != 0) {
        if i > a && i < a + x.len && x.text {
            return Some((path(p, x.id)?, Cut::Inside((i - a) as usize)));
        }
    }
    let left = runs(f).filter(|(a, x)| x.id != 0 && a + x.len == i).last();
    if let Some((_, x)) = left {
        return Some((path(p, x.id).or_else(|| equation_path(p, x.id))?, Cut::After));
    }
    let right = runs(f).find(|(a, x)| x.id != 0 && *a >= i);
    // What stands for a field in the text is its end: before it is before where it begins.
    right.and_then(|(_, x)| {
        let first = shown_field(p, x.id).first().copied().filter(|_| !x.text).unwrap_or(x.id);
        Some((path(p, first).or_else(|| equation_path(p, first))?, Cut::Before))
    })
}
/// Separates the runs so that a position falls exactly between two.
fn isolate(a: &mut Tree, p: &mut Elem, f: &mut Vec<Font>, i: u32) {
    open_at(p, f, i);
    let Some((c, m)) = point(p, f, i) else { return };
    // An equation is in no run: it begins and ends by itself.
    if p.at_path(&c).is_some_and(|e| matches!(e.local(), "oMath" | "oMathPara")) {
        return;
    }
    if let Cut::Inside(b) = m {
        let k = runs(f).position(|(x, y)| i > x && i < x + y.len).unwrap_or(0);
        let t = f[k];
        let r = c.len() - 1;
        let Some(e) = p.at_path_mut(&c[..r]) else { return };
        let n = cut(a, e, &c[r..], m);
        // What is struck out has its own name.
        let new = n.elems().find(|e| e.is("t") || e.is("delText")).map_or(0, |e| e.id);
        f[k].len = b as u32;
        f.insert(k + 1, Font { id: new, len: t.len - b as u32, text: true, form: t.form, deleted: t.deleted });
        insert_after(p, &c[..r], n);
    } else {
        let r = c.len() - 1;
        let Some(e) = p.at_path_mut(&c[..r]) else { return };
        let n = cut(a, e, &c[r..], m);
        let excess = stub(e);
        if !stub(&n) {
            insert_after(p, &c[..r], n);
        }
        if excess {
            if let Some(x) = p.at_path_mut(&c[..r - 1]) {
                x.children.remove(c[r - 1]);
            }
        }
    }
}
fn insert_after(p: &mut Elem, c: &[usize], n: Elem) {
    if let Some(x) = p.at_path_mut(&c[..c.len() - 1]) {
        x.children.insert(c[c.len() - 1] + 1, Child::E(n));
    }
}
fn after_ppr(p: &Elem) -> usize {
    p.children.iter().position(|h| matches!(h, Child::E(e) if e.is("pPr"))).map_or(0, |i| i + 1)
}

fn length(t: &Elem, k: &str) -> f64 {
    t.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.)
}
fn landscape(t: &Elem) -> bool {
    length(t, "w") > length(t, "h")
}
/// Sets the paper to portrait or landscape.
fn rotate(t: &mut Elem, sideways: bool) {
    let p = t.prefix().to_string();
    if landscape(t) != sideways {
        let (w, h) = (t.attr("w").unwrap_or_default(), t.attr("h").unwrap_or_default());
        t.set_attr(&format!("{p}:w"), &h);
        t.set_attr(&format!("{p}:h"), &w);
    }
    t.remove_attr("orient");
    if sideways {
        t.set_attr(&format!("{p}:orient"), "landscape");
    }
}

/// Control whose content would go back to its previous value when opened.
fn loose(pr: &Elem) -> bool {
    pr.elems().any(|x| matches!(x.local(), "dataBinding" | "showingPlcHdr"))
}
fn release(pr: &mut Elem) {
    pr.children.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "dataBinding" | "showingPlcHdr")));
}
fn texts(e: &Elem, o: &mut String) {
    if matches!(e.local(), "t" | "tab" | "br" | "drawing" | "p") {
        o.push_str(e.local());
        o.push_str(&if e.is("t") { e.text() } else { String::new() });
    }
    e.elems().for_each(|x| texts(x, o));
}

impl Editor {
    pub fn new(b: Vec<u8>) -> R<Editor> {
        Self::from_package(Package::from_bytes(b).map_err(err)?)
    }
    pub fn blank() -> Editor {
        Self::from_package(crate::blank::template()).expect("plantilla propia")
    }
    pub fn from_package(q: Package) -> R<Editor> {
        let mut e = Self::unread(q)?;
        e.tree.root.walk(&mut |x| e.linked |= x.is("sdtPr") && loose(x));
        e.room_after_chunks();
        e.load_parts();
        e.marks_to_their_place();
        e.reread()?;
        e.doc.track_changes |= e.tracking_is_fixed();
        e.tracking_saved = e.doc.track_changes;
        if e.ids.is_empty() {
            return Err("no hay texto que editar".into());
        }
        Ok(e)
    }
    /// With its trees, and nothing read from them.
    fn unread(mut q: Package) -> R<Editor> {
        let part = q.primary().map_err(err)?;
        let tree = Tree::read(&q.part(&part).map_err(err)?).map_err(err)?;
        let pre = tree.root.prefix().to_string();
        if pre.is_empty() || !tree.root.is("document") {
            return Err("este documento usa una variante de formato que aquí solo se puede ver".into());
        }
        let rels = q.relationships(&part);
        let mut guard = None;
        if let Some(r) = rels.values().find(|r| r.kind == "settings") {
            let aj = q.xml(&r.target).unwrap_or_default();
            guard = guard::of_settings(&aj);
        }
        q.watch_media();
        let mut e = Editor {
            q,
            part,
            tree,
            others: vec![],
            groups: HashMap::new(),
            author: system_author(),
            search: Search::default(),
            format: Default::default(),
            new_format: Default::default(),
            within: None,
            next_rev: 0,
            own_from: 0,
            unrecorded: false,
            unlinked: false,
            new_styles: false,
            typed_in: None,
            over_link: None,
            first_words: 0,
            pre,
            images: Default::default(),
            apart: Default::default(),
            doc: Document::default(),
            ids: vec![],
            order: HashMap::new(),
            linked: false,
            forms_only: false,
            guard: None,
            let_through: false,
            zones: None,
            checking: None,
            form_hint: "Escribe aquí".into(),
            pick_hints: ["Elige una opción".into(), "Elige una fecha".into()],
            filling: false,
            on_sections: false,
            section_went: None,
            refused: None,
            in_progress: vec![],
            links_touched: false,
            captions_touched: false,
            with_theme: false,
            moved_marks: false,
            names_moved: None,
            done: vec![],
            gathering: 0,
            undone: vec![],
            next: 1,
            base: 0,
            saved: 0,
            tracking_saved: false,
            touched: Touched::default(),
            old_copies: HashMap::new(),
            charts: vec![],
            arts_made: vec![],
            embedded: vec![],
            copied_ids: Default::default(),
            pending: Pending { all: true, ..Default::default() },
            note_marks: None,
            change: Change::All,
            #[cfg(test)]
            reread_alone: false,
            #[cfg(test)]
            cell_alone: false,
            ranges: Default::default(),
            came_from: None,
            page_labels: vec![],
            section_pages: vec![],
            last: Default::default(),
            wide: Default::default(),
        };
        e.set_guard(guard);
        Ok(e)
    }
    /// What has changed since the last call.
    /// Next time everything has to be laid out: how it is shown has changed.
    pub fn force_full(&mut self) {
        self.change = Change::All;
    }
    /// The pictures outside of the document that it names.
    pub fn linked_names(&mut self) -> Vec<String> {
        self.q.linked_names()
    }
    /// Shows those that have been read. The document is the same as it was.
    pub fn show_linked(&mut self, l: ooxml::outside::Linked) -> R<()> {
        self.q.set_linked(l);
        self.pending.all = true;
        self.reread()?;
        self.force_full();
        Ok(())
    }
    pub fn take_change(&mut self) -> Change {
        std::mem::replace(&mut self.change, Change::Nothing)
    }
    /// Reads some blocks of the body without the rest of the document: first the `before` ones, as
    /// they were, and then the `after` ones, as they are now. Both have to refer to the same notes,
    /// that the document has as the numbers in `notes`; their text is not read. It also says
    /// whether there are changes in them.
    fn read_alone(&mut self, before: &[&Elem], after: &[&Elem], notes: &[usize]) -> Option<(std::vec::IntoIter<Block>, bool)> {
        // Nor may the paragraphs of a table be inside a comment that begins before.
        let mut inside = false;
        if !self.doc.spans.is_empty() {
            before.iter().chain(after).for_each(|x| x.walk(&mut |e| inside |= self.doc.spans.contains_key(&e.id)));
        }
        if inside {
            return None;
        }
        self.read_alone_inside(before, after, notes, Default::default())
    }
    /// The same, inside the comments that begin before.
    fn read_alone_inside(&mut self, before: &[&Elem], after: &[&Elem], notes: &[usize], spans: crate::reader::Spans) -> Option<(std::vec::IntoIter<Block>, bool)> {
        let (mut v, refs, d) = self.read_pieces(before, after, spans, &HashMap::new())?;
        let n = notes.len();
        if refs.len() != 2 * n || refs[..n] != refs[n..] {
            return None;
        }
        if n > 0 {
            v.iter_mut().for_each(|b| cell_paragraphs(b, &mut |p| {
                for r in &mut p.chunks {
                    if let RunContent::Note(i) = &mut r.content {
                        *i = notes[*i % n];
                    }
                }
            }));
        }
        Some((v.into_iter(), d.has_changes))
    }
    /// Some blocks of the body as if there were nothing else, with the notes they refer to: all of
    /// them, first those of `before`. Only those in `given` have their text.
    #[allow(clippy::type_complexity)]
    fn read_pieces(&mut self, before: &[&Elem], after: &[&Elem], spans: crate::reader::Spans, given: &HashMap<(bool, String), ooxml::xml::Node>) -> Option<(Vec<Block>, Vec<(bool, String)>, Document)> {
        // The notes of a text box are not counted, as in what comes from an ODT.
        if before.iter().chain(after).any(|x| own_copies::notes_in_text(x).1) {
            return None;
        }
        let mut refs = vec![];
        let mut body = self.tree.root.child("body")?.childless();
        for (i, x) in before.iter().chain(after).enumerate() {
            if i == before.len() {
                let again = self.e(crate::reader::COUNT_AGAIN, &[]);
                body.children.push(Child::E(again));
            }
            let mut x = (*x).clone();
            x.walk_mut(&mut |e| {
                if is_note(e) {
                    refs.push((e.is("endnoteReference"), e.attr("id").unwrap_or_default()));
                    // Each note is read only once: those of `after` are others.
                    e.set_attr("w:id", &refs.len().to_string());
                }
            });
            body.children.push(Child::E(x));
        }
        let mut root = self.tree.root.childless();
        root.children.push(Child::E(body));
        let comments = self.comments_named(&root, given);
        let mut notes = [false, true].map(|_| empty_node("v"));
        for (i, x) in refs.iter().enumerate() {
            let mut n = given.get(x).cloned().unwrap_or(empty_node("n"));
            n.set_attr("id", &(i + 1).to_string());
            notes[x.0 as usize].children.push(n);
        }
        let mut d = self.read_apart(&root.to_node(), notes, spans, comments)?;
        if d.notes.len() != refs.len() {
            return None;
        }
        Some((std::mem::take(&mut d.sections.first_mut()?.blocks), refs, d))
    }
    /// Which comments of the document are named in what is read alone.
    fn comments_named(&self, root: &Elem, given: &HashMap<(bool, String), ooxml::xml::Node>) -> HashMap<String, usize> {
        let mut named = HashSet::new();
        root.walk(&mut |x| if x.local().starts_with("comment") { named.extend(x.attr("id")) });
        given.values().for_each(|n| n.walk(&mut |x| if x.name.starts_with("comment") { named.extend(x.attr("id").map(String::from)) }));
        let mut v = HashMap::new();
        if !named.is_empty() {
            for (i, c) in self.doc.comments.iter().enumerate().filter(|(_, c)| named.contains(&c.id)) {
                v.entry(c.id.clone()).or_insert(i);
            }
        }
        v
    }
    /// Reads a piece of the document without the rest: `notes`, the footnotes and the endnotes it has.
    fn read_apart(&mut self, root: &ooxml::xml::Node, notes: [ooxml::xml::Node; 2], spans: crate::reader::Spans, comments: HashMap<String, usize>) -> Option<Document> {
        let mut parts = self.parts_apart()?;
        for r in self.q.relationships(&self.part).into_values() {
            match r.kind.as_str() {
                "footnotes" => drop(parts.insert(r.target, notes[0].clone())),
                "endnotes" => drop(parts.insert(r.target, notes[1].clone())),
                _ => {}
            }
        }
        let d = Document::read_inside(&mut self.q, &self.part, root, &mut self.images, &parts, crate::reader::Among::Alone(spans, self.doc.vml_types.clone(), comments));
        for (k, x) in &mut self.apart {
            x.1 = parts.remove(k).unwrap_or_default();
        }
        d.ok()
    }
    /// The parts that say how paragraphs look, read only when they are others: `read_apart` puts
    /// them back in `apart`.
    fn parts_apart(&mut self) -> Option<crate::reader::Parts> {
        let mut old = std::mem::take(&mut self.apart);
        let mut parts = crate::reader::Parts::new();
        for r in self.q.relationships(&self.part).into_values() {
            if r.external || !matches!(r.kind.as_str(), "styles" | "numbering" | "settings" | "theme") {
                continue;
            }
            let now = self.q.changed(&r.target);
            let x = match old.remove(&r.target) {
                Some((b, x)) if b.as_ref().map(std::sync::Arc::as_ptr) == now.as_ref().map(std::sync::Arc::as_ptr) && !x.name.is_empty() => x,
                _ => match self.q.xml(&r.target) {
                    Ok(x) => x,
                    Err(_) => continue,
                },
            };
            self.apart.insert(r.target.clone(), (now, Default::default()));
            parts.insert(r.target, x);
        }
        Some(parts)
    }
    /// Reads a single paragraph again if it does not affect the rest. The normal case when typing.
    fn reread_paragraph(&mut self, old: &Elem, new: &Elem) -> Option<(usize, usize)> {
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        if pp(old) != pp(new) {
            return None;
        }
        // The section that ends in the paragraph is the same: without it, it is like any other.
        let own = |e: &Elem| {
            let mut e = e.clone();
            e.child_mut("pPr").map(|q| q.remove("sectPr"));
            e
        };
        let (old, new) = (&own(old), &own(new));
        // A comment may begin before the paragraph or end after it.
        if !only_text_but(old, new, true) {
            return None;
        }
        self.reread_whole(old, new, &[])
    }
    /// The same, knowing already that it does not affect the rest. `inside`: the paragraphs of a box of
    /// its own that are the ones changed.
    fn reread_whole(&mut self, old: &Elem, new: &Elem, inside: &[u32]) -> Option<(usize, usize)> {
        let open = self.doc.spans.get(&new.id).cloned().unwrap_or_default();
        if open.many {
            return None;
        }
        let spans = [(new.id, open)].into_iter().collect();
        let (s, b) = self.doc.sections.iter().enumerate().find_map(|(i, s)| Some((i, s.blocks.iter().position(|b| matches!(b, Block::Paragraph(p) if p.id == new.id))?)))?;
        let notes = notes_of(&self.doc.sections[s].blocks[b..=b]);
        let (mut v, changes) = self.read_alone_inside(&[old], &[new], &notes, spans)?;
        let (a, n) = (v.next()?, v.next()?);
        // A box that is struck out or hidden, or comes back, brings paragraphs or takes them away.
        if !same_inside(&a, &n, inside) {
            return None;
        }
        let (Block::Paragraph(mut a), Block::Paragraph(mut n), None) = (a, n, v.next()) else { return None };
        let Block::Paragraph(current) = &mut self.doc.sections[s].blocks[b] else { return None };
        // Only valid if reading it alone gives the same as reading it in place.
        a.mark = current.mark.clone();
        // Without text, or with all of it in fields of its own, it does not say that it is inside a form
        // field: alone it would be forgotten.
        let loose = |p: &Paragraph| p.fonts.iter().any(|f| f.form == 0);
        if (current.fonts.is_empty() || loose(&n) && !loose(current)) && self.tree.root.child("body").is_none_or(|b| !b.elems().any(|x| x.id == new.id)) {
            return None;
        }
        if format!("{a:?}") != format!("{current:?}") {
            return None;
        }
        // What follows is shown in another way if a comment had no text and now it has, or not any more.
        if commented(&a) != commented(&n) {
            return None;
        }
        n.mark = current.mark.take();
        *current = n;
        self.doc.has_changes |= changes;
        Some((s, b))
    }
    /// Like `reread_paragraph` for what is typed in a text box of the body: only the paragraph the
    /// box is in is read. Returns its section and block.
    fn reread_box(&mut self, old: &[&Elem], new: &[&Elem]) -> Option<(usize, usize)> {
        let first = new.first()?.id;
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        if self.groups.get(&first) != Some(&0) || pp(old.first()?) != pp(new[0]) || old.iter().chain(new).any(|e| depends(e)) {
            return None;
        }
        // In a list, one more or one less changes the numbers of the rest.
        if (old.len(), new.len()) != (1, 1) && self.paragraph(first).is_none_or(|p| p.prop.num.is_some() || p.mark.is_some()) {
            return None;
        }
        let body = self.tree.root.child("body")?;
        let mut path = body.path(first)?;
        let after = body.at_path(&path[..1])?;
        if path.len() < 2 || !after.is("p") || after.child("pPr").is_some_and(|p| p.child("sectPr").is_some()) || !closed_but(after, true) {
            return None;
        }
        // The text of a box may go on in another one, of any paragraph.
        let mut linked = false;
        after.walk(&mut |x| linked |= x.is("linkedTxbx") || x.is("txbx") && x.attr("id").is_some() || x.attr("style").is_some_and(|s| s.contains("mso-next-textbox")));
        if linked {
            return None;
        }
        path.remove(0);
        let at = path.pop()?;
        let after = after.clone();
        let mut before = after.clone();
        let list = before.at_path_mut(&path)?;
        if !list.children.get(at..at + new.len())?.iter().zip(new).all(|(x, n)| matches!(x, Child::E(e) if e.id == n.id)) {
            return None;
        }
        list.children.splice(at..at + new.len(), old.iter().map(|e| Child::E((*e).clone())));
        let inside: Vec<u32> = old.iter().chain(new).map(|e| e.id).collect();
        let r = self.reread_whole(&before, &after, &inside)?;
        self.renew_ids(old, new);
        Some(r)
    }
    /// Like `reread_paragraph` for a paragraph in a cell of the body, or in a header or a footer:
    /// only it is read, in a table with nothing else. With tables inside others, reading all that is
    /// in the one of the body took far longer. Returns the section and block of the body.
    fn reread_cell(&mut self, old: &[&Elem], new: &[&Elem]) -> Option<Option<(usize, usize)>> {
        let first = new.first()?.id;
        let g = *self.groups.get(&first)? as usize;
        // Around the fields of a header, such as the number of the page, only text may change.
        let fields = |e: &Elem| {
            let mut plain = true;
            e.walk(&mut |x| plain &= !(is_note(x) || depends_by_itself(x)) || matches!(x.local(), "fldChar" | "instrText" | "fldSimple"));
            plain
        };
        let same = match (old, new) {
            ([old], [new]) if g > 0 => fields(old) && fields(new) && only_text(old, new),
            _ => false,
        };
        if !same && old.iter().chain(new).any(|e| depends(e)) || g > 0 && g <= self.doc.notes.len() {
            return None;
        }
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        if pp(old.first()?) != pp(new[0]) {
            return None;
        }
        // The reader does not go on for ever into tables inside others: alone, it would.
        let path = self.path(first).filter(|p| p.len() < 36)?;
        let root = self.root(first);
        // Those it is in: only tables, and no rows of a tracked change.
        let mut cell = root;
        for (d, i) in path[..path.len().checked_sub(1)?].iter().enumerate() {
            cell = cell.at_path(&[*i])?;
            match cell.local() {
                "body" if d == 0 => {}
                "tbl" | "tc" => {}
                "tr" if cell.child("trPr").is_none_or(|p| p.child("ins").is_none() && p.child("del").is_none()) => {}
                _ => return None,
            }
        }
        // The links of a header are of its part.
        if g > 0 {
            let mut linked = false;
            old.iter().chain(new).for_each(|e| e.walk(&mut |x| linked |= x.is("hyperlink")));
            if linked {
                return None;
            }
        }
        let at = *path.last()?;
        if !cell.children.get(at..at + new.len())?.iter().zip(new).all(|(x, n)| matches!(x, Child::E(e) if e.id == n.id)) {
            return None;
        }
        let place = if cell.is("tc") {
            let n = path.len().checked_sub(3)?;
            let table = root.at_path(&path[..n])?;
            Some((bare_table(table, path[n], path[n + 1], old)?, bare_table(table, path[n], path[n + 1], new)?))
        } else if g > 0 {
            None
        } else {
            return None;
        };
        let (v, changes) = match &place {
            Some((a, b)) => self.read_alone(&[&a.0], &[&b.0], &[])?,
            None => self.read_alone(old, new, &[])?,
        };
        let mut a: Vec<Block> = v.collect();
        let mut n = a.split_off(if place.is_some() { 1 } else { old.len() }.min(a.len()));
        if let Some(((_, row, cell), _)) = &place {
            for v in [&mut a, &mut n] {
                let Some(Block::Table(t)) = v.first_mut() else { return None };
                *v = std::mem::take(&mut t.rows.get_mut(*row)?.cells.get_mut(*cell)?.blocks);
            }
        }
        if (a.len(), n.len()) != (old.len(), new.len()) {
            return None;
        }
        let has = |b: &[Block]| {
            let mut here = false;
            paragraphs(b, &mut |p| here |= p.id == first);
            here
        };
        let (mut story, mut found) = (None, None);
        if g == 0 {
            found = Some(self.doc.sections.iter().enumerate().find_map(|(i, s)| Some((i, s.blocks.iter().position(|b| matches!(b, Block::Table(_)) && has(std::slice::from_ref(b)))?)))?);
        } else {
            story = Some(self.doc.sections.iter().flat_map(|s| s.headers.iter().chain(&s.footers)).flatten().find(|z| has(z))?.clone());
        }
        let blocks = match (&story, found) {
            (Some(z), _) => &z[..],
            (_, Some((s, b))) => std::slice::from_ref(&self.doc.sections[s].blocks[b]),
            _ => return None,
        };
        let (list, k) = holder(blocks, first)?;
        let current = list.get(k..k + old.len())?;
        // Lists count from what comes before: typing does not change that.
        let listed = |b: &[Block]| b.iter().any(|b| !matches!(b, Block::Paragraph(p) if p.mark.is_none() && p.prop.num.is_none()));
        match (&mut a[..], &mut n[..], current) {
            ([Block::Paragraph(a)], [Block::Paragraph(n)], [Block::Paragraph(c)]) if a.prop.num == n.prop.num => (a.mark, n.mark) = (c.mark.clone(), c.mark.clone()),
            (_, n, c) if listed(n) || listed(c) => return None,
            _ => {}
        }
        // Without text, it does not say that it is inside a field that begins before.
        let silent = current.iter().any(|b| matches!(b, Block::Paragraph(p) if p.fonts.is_empty()));
        let open = |e: &Elem| depends_but_notes(e) && !closed(e);
        if silent && self.root(first).at_path(&path[..1 + (g == 0) as usize]).is_none_or(open) {
            return None;
        }
        // Only valid if reading it alone gives the same as reading it in place.
        if format!("{a:?}") != format!("{current:?}") {
            return None;
        }
        if let Some((s, b)) = found {
            let (list, k) = in_cells(self.doc.sections[s].blocks.get_mut(b)?, first)?;
            list.splice(k..k + old.len(), n);
        } else if let Some(mut z) = story {
            // The one that several sections share goes on being one.
            let mut places = vec![];
            for x in self.doc.sections.iter_mut().flat_map(|s| s.headers.iter_mut().chain(&mut s.footers)) {
                if x.as_ref().is_some_and(|x| std::sync::Arc::ptr_eq(x, &z)) {
                    *x = None;
                    places.push(x);
                }
            }
            if let Some((list, k)) = holder_mut(std::sync::Arc::make_mut(&mut z), first) {
                list.splice(k..k + old.len(), n);
            }
            places.into_iter().for_each(|x| *x = Some(z.clone()));
        }
        self.doc.has_changes |= changes;
        self.renew_ids(old, new);
        Some(found)
    }
    /// Like `reread_paragraph` for a paragraph inside a table of the body: only that table is read
    /// again. Returns the section and block of the table.
    fn reread_table(&mut self, old: &[&Elem], new: &[&Elem]) -> Option<(usize, usize)> {
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        let first = new.first()?.id;
        if self.groups.get(&first) != Some(&0) || pp(old.first()?) != pp(new[0]) {
            return None;
        }
        let body = self.tree.root.child("body")?;
        let mut path = body.path(first)?;
        let top = body.at_path(&path[..1])?;
        if path.len() < 2 || !top.is("tbl") {
            return None;
        }
        let same = match (old, new) {
            ([old], [new]) => only_text(old, new) && (!depends_but_notes(top) || closed(top)),
            _ => !depends_but_notes(top) && !old.iter().any(|e| depends_but_notes(e)),
        };
        if !same {
            return None;
        }
        path.remove(0);
        let after = top.clone();
        let mut before = after.clone();
        let at = path.pop()?;
        let cell = before.at_path_mut(&path)?;
        let now = cell.children.get(at..at + new.len())?;
        if !now.iter().zip(new).all(|(x, n)| matches!(x, Child::E(e) if e.id == n.id)) {
            return None;
        }
        cell.children.splice(at..at + new.len(), old.iter().map(|e| Child::E((*e).clone())));
        let (s, b) = self.doc.sections.iter().enumerate().find_map(|(i, s)| {
            Some((i, s.blocks.iter().position(|b| {
                let mut here = false;
                if let Block::Table(_) = b {
                    paragraphs(std::slice::from_ref(b), &mut |p| here |= p.id == first);
                }
                here
            })?))
        })?;
        let notes = notes_of(&self.doc.sections[s].blocks[b..=b]);
        let (mut v, changes) = self.read_alone(&[&before], &[&after], &notes)?;
        let (Some(mut a), Some(mut n), None) = (v.next(), v.next(), v.next()) else { return None };
        let current = self.doc.sections.get_mut(s)?.blocks.get_mut(b)?;
        // List marks count from what comes before the table; typing does not change them.
        let mut marks = vec![];
        paragraphs(std::slice::from_ref(current), &mut |p| marks.push(p.mark.clone()));
        if old.len() == new.len() {
            for t in [&mut a, &mut n] {
                let mut m = marks.iter();
                cell_paragraphs(t, &mut |p| p.mark = m.next().cloned().flatten());
                if m.next().is_some() {
                    return None;
                }
            }
        } else {
            let mut listed = marks.iter().any(Option::is_some);
            paragraphs(std::slice::from_ref(&n), &mut |p| listed |= p.mark.is_some());
            if listed {
                return None;
            }
        }
        // Only valid if reading it alone gives the same as reading it in place.
        if format!("{a:?}") != format!("{current:?}") {
            return None;
        }
        *current = n;
        self.doc.has_changes |= changes;
        self.renew_ids(old, new);
        Some((s, b))
    }
    /// The paragraphs of a cell or of a note that were some and now are others.
    fn renew_ids(&mut self, old: &[&Elem], new: &[&Elem]) {
        if old.len() == new.len() {
            return;
        }
        let ids = |v: &[&Elem]| v.iter().map(|e| e.id).collect::<Vec<_>>();
        self.swap_ids(&ids(old), ids(new));
    }
    /// These paragraphs are one after another.
    fn in_a_row(&self, v: &[u32]) -> bool {
        v.first().and_then(|p| self.order.get(p)).is_some_and(|i| self.ids.get(*i..i + v.len()) == Some(v))
    }
    /// Some paragraphs one after another are now these others.
    fn swap_ids(&mut self, old: &[u32], new: Vec<u32>) {
        let Some(&i) = old.first().and_then(|p| self.order.get(p)) else { return };
        let g = old.first().and_then(|p| self.groups.get(p)).copied().unwrap_or(0);
        for p in old {
            self.order.remove(p);
            self.groups.remove(p);
        }
        self.groups.extend(new.iter().map(|p| (*p, g)));
        self.ids.splice(i..i + old.len(), new);
        for (j, p) in self.ids.iter().enumerate().skip(i) {
            self.order.insert(*p, j);
        }
    }
    /// Like `reread_paragraph` for a paragraph of a note: only that one is read again.
    fn reread_note(&mut self, old: &[&Elem], new: &[&Elem]) -> Option<Change> {
        // Its number, which its text may show, does not change.
        let inside = |e: &Elem| {
            let mut e = e.clone();
            e.walk_mut(&mut |x| while x.remove("footnoteRef") || x.remove("endnoteRef") {});
            depends(&e)
        };
        if old.iter().chain(new).any(|e| inside(e)) {
            return None;
        }
        let first = new.first()?.id;
        let i = (*self.groups.get(&first)? as usize).checked_sub(1)?;
        let note = self.doc.notes.get(i).filter(|n| !n.mark.is_empty())?;
        let end = note.final_;
        let k = note.blocks.iter().position(|b| matches!(b, Block::Paragraph(p) if p.id == first))?;
        let rules = &self.doc.note_rules[end as usize];
        let earlier = self.doc.notes[..i].iter().filter(|n| n.final_ == end && !n.mark.is_empty()).count();
        let (n, format) = (rules.start + earlier as i64, rules.format.clone());
        if number(n, &format) != note.mark {
            return None;
        }
        let single = (old.len(), new.len()) == (1, 1);
        let at = match (old, new) {
            ([old], [new]) => self.only_block(old, new, false)?,
            _ => self.block_of_note(i)?,
        };
        // A body that only refers to it, and a note with the paragraph as it was and as it is.
        let w = |x: &str| format!("<w>{x}</w>");
        let kind = if end { "endnote" } else { "footnote" };
        let body = format!("<p><r><{kind}Reference id=\"1\"/></r></p><sectPr><{kind}Pr><numFmt val=\"{}\"/><numStart val=\"{n}\"/></{kind}Pr></sectPr>", ooxml::tree::escape(&format));
        let mut root = self.tree.root.childless().to_node();
        root.children = vec![ooxml::xml::Node::read(w(&format!("<body>{body}</body>")).as_bytes()).ok()?.children.into_iter().next()?];
        let mut notes = ooxml::xml::Node::read(w("<note id=\"1\"/>").as_bytes()).ok()?;
        notes.children.first_mut()?.children = old.iter().chain(new).map(|e| e.to_node()).collect();
        let none = empty_node("v");
        let notes = if end { [none, notes] } else { [notes, none] };
        let d = self.read_apart(&root, notes, Default::default(), HashMap::new())?;
        let mut a = d.notes.into_iter().next()?.blocks;
        if a.len() != old.len() + new.len() {
            return None;
        }
        let mut n = a.split_off(old.len());
        let current = self.doc.notes[i].blocks.get_mut(k..k + old.len())?;
        let listed = |b: &[Block]| b.iter().any(|b| !matches!(b, Block::Paragraph(p) if p.mark.is_none() && p.prop.num.is_none()));
        match (&mut a[..], &mut n[..], &*current) {
            ([Block::Paragraph(a)], [Block::Paragraph(n)], [Block::Paragraph(c)]) if a.prop.num == n.prop.num => (a.mark, n.mark) = (c.mark.clone(), c.mark.clone()),
            (_, n, c) if listed(n) || listed(c) => return None,
            _ => {}
        }
        // Only valid if reading it alone gives the same as reading it in place.
        if format!("{a:?}") != format!("{current:?}") {
            return None;
        }
        self.doc.notes[i].blocks.splice(k..k + old.len(), n);
        self.doc.has_changes |= d.has_changes;
        self.renew_ids(old, new);
        Some(match self.doc.place_at_the_end(i, k) {
            Some(block) => Change::End { at, block, more: new.len() as isize - old.len() as isize },
            None if single => Change::Paragraph(at.0, at.1),
            None => Change::Block(at.0, at.1),
        })
    }
    /// Reads only the two halves of a paragraph cut by Enter, if nothing else depends on them.
    /// Reading the whole document again took most of the time of an Enter in a long one.
    fn reread_split(&mut self, old: &Elem, a: &Elem, b: &Elem) -> Option<(usize, usize)> {
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        if !only_parted(&[old], &[a, b]) || pp(old) != pp(a) || self.groups.get(&old.id) != Some(&0) {
            return None;
        }
        let (s, k) = self.doc.sections.iter().enumerate().find_map(|(i, s)| Some((i, s.blocks.iter().position(|b| matches!(b, Block::Paragraph(p) if p.id == old.id))?)))?;
        let notes = notes_of(&self.doc.sections[s].blocks[k..=k]);
        let (mut v, changes) = self.read_alone(&[old], &[a, b], &notes)?;
        let (Some(Block::Paragraph(mut v0)), Some(Block::Paragraph(pa)), Some(Block::Paragraph(pb)), None) = (v.next(), v.next(), v.next(), v.next()) else { return None };
        let Block::Paragraph(current) = &self.doc.sections[s].blocks[k] else { return None };
        // As in `reread_paragraph`: empty, it does not say that it is inside a form field.
        let loose = |p: &Paragraph| p.fonts.iter().any(|f| f.form == 0);
        if (current.fonts.is_empty() || (loose(&pa) || loose(&pb)) && !loose(current)) && self.tree.root.child("body").is_none_or(|b| !b.elems().any(|x| x.id == old.id)) {
            return None;
        }
        // Lists count from what comes before: their marks need the whole document.
        if current.mark.is_some() || pa.mark.is_some() || pb.mark.is_some() || current.prop.num.is_some() || pb.prop.num.is_some() {
            return None;
        }
        // Only valid if read alone it comes out as read in its place.
        v0.mark = None;
        let (were, are) = (ids_in(&v0), [ids_in(&pa), ids_in(&pb)].concat());
        if format!("{v0:?}") != format!("{current:?}") || self.groups.contains_key(&pb.id) || commented_in(&[&v0]) != commented_in(&[&pa, &pb]) || !self.in_a_row(&were) {
            return None;
        }
        let bl = &mut self.doc.sections[s].blocks;
        bl[k] = Block::Paragraph(pa);
        bl.insert(k + 1, Block::Paragraph(pb));
        self.doc.has_changes |= changes;
        self.swap_ids(&were, are);
        Some((s, k))
    }
    /// Reads only the paragraph made of two that were together, if nothing else depends on them.
    fn reread_join(&mut self, a: &Elem, b: &Elem, new: &Elem) -> Option<(usize, usize)> {
        if !only_parted(&[a, b], &[new]) || self.groups.get(&a.id) != Some(&0) || self.groups.get(&b.id) != Some(&0) {
            return None;
        }
        let (s, k) = self.doc.sections.iter().enumerate().find_map(|(i, s)| Some((i, s.blocks.iter().position(|x| matches!(x, Block::Paragraph(p) if p.id == a.id))?)))?;
        let notes = notes_of(self.doc.sections[s].blocks.get(k..k + 2)?);
        let (mut v, changes) = self.read_alone(&[a, b], &[new], &notes)?;
        let (Some(Block::Paragraph(va)), Some(Block::Paragraph(vb)), Some(Block::Paragraph(n)), None) = (v.next(), v.next(), v.next(), v.next()) else { return None };
        let (Block::Paragraph(ca), Block::Paragraph(cb)) = (&self.doc.sections[s].blocks[k], self.doc.sections[s].blocks.get(k + 1)?) else { return None };
        // Lists count from what comes before, and those after would count one less.
        if [ca, cb, &n].iter().any(|p| p.mark.is_some() || p.prop.num.is_some()) {
            return None;
        }
        // Only valid if read alone they come out as read in their place.
        let (were, are) = ([ids_in(&va), ids_in(&vb)].concat(), ids_in(&n));
        if format!("{va:?}{vb:?}") != format!("{ca:?}{cb:?}") || commented_in(&[&va, &vb]) != commented_in(&[&n]) || !self.in_a_row(&were) {
            return None;
        }
        let bl = &mut self.doc.sections[s].blocks;
        bl[k] = Block::Paragraph(n);
        bl.remove(k + 1);
        self.doc.has_changes |= changes;
        self.swap_ids(&were, are);
        Some((s, k))
    }
    /// The block that shows a paragraph of the body or of a footnote, if after changing only that
    /// paragraph the others are the same: no numbers after it move.
    fn only_block(&self, old: &Elem, new: &Elem, had_number: bool) -> Option<(usize, usize)> {
        let g = *self.groups.get(&new.id)? as usize;
        let pp = |e: &Elem| e.child("pPr").map(|p| format!("{:?}", p.to_node()));
        if (had_number || self.paragraph(new.id)?.prop.num.is_some()) && pp(old) != pp(new) {
            return None;
        }
        let linked = |e: &Elem| {
            let mut v = vec![];
            e.walk(&mut |x| {
                // A note that is struck out has no number any more.
                if crate::compare::resolve::deletes(x) && x.elems().any(depends) {
                    v.push("del".into());
                }
                if x.id != e.id && depends(x) && !x.elems().any(depends) {
                    v.push(format!("{:?}", x.to_node()));
                }
            });
            v
        };
        if linked(old) != linked(new) || new.child("pPr").is_some_and(|q| q.elems().any(|x| !x.is("sectPr") && depends(x))) || pp(old) != pp(new) && new.child("pPr").is_some_and(|q| q.child("sectPr").is_some()) {
            return None;
        }
        if let Some(i) = g.checked_sub(1) {
            return self.block_of_note(i).filter(|_| i < self.doc.notes.len());
        }
        self.doc.sections.iter().enumerate().find_map(|(i, s)| {
            let k = s.blocks.iter().position(|b| {
                let mut here = false;
                paragraphs(std::slice::from_ref(b), &mut |p| here |= p.id == new.id);
                here
            })?;
            Some((i, k))
        })
    }
    /// What has to be laid out after a change of one paragraph, that `at` shows.
    fn change_shown(&self, at: (usize, usize), p: u32) -> Change {
        let note = self.groups.get(&p).and_then(|g| (*g as usize).checked_sub(1)).filter(|i| *i < self.doc.notes.len());
        let end = note.and_then(|i| {
            let k = self.doc.notes[i].blocks.iter().position(|b| {
                let mut here = false;
                paragraphs(std::slice::from_ref(b), &mut |q| here |= q.id == p);
                here
            })?;
            self.doc.place_at_the_end(i, k)
        });
        end.map_or(Change::Paragraph(at.0, at.1), |block| Change::End { at, block, more: 0 })
    }
    /// Section and block of the body that refer to a note.
    fn block_of_note(&self, i: usize) -> Option<(usize, usize)> {
        self.doc.sections.iter().enumerate().find_map(|(s, x)| Some((s, x.blocks.iter().position(|b| notes_of(std::slice::from_ref(b)).contains(&i))?)))
    }
    /// Notes, comments, headers and footers, to edit them with the document.
    fn load_parts(&mut self) {
        let rels = self.q.relationships(&self.part);
        let mut v: Vec<String> = rels
            .values()
            .filter(|r| !r.external && matches!(r.kind.as_str(), "footnotes" | "endnotes" | "comments" | "commentsExtended" | "header" | "footer"))
            .map(|r| r.target.clone())
            .collect();
        v.light_sort();
        v.dedup();
        for n in v {
            self.load_part(&n);
        }
    }
    pub(crate) fn load_part(&mut self, n: &str) -> Option<usize> {
        if let Some(i) = self.others.iter().position(|p| p.name == n) {
            return Some(i);
        }
        let mut a = Tree::read(&self.q.part(n).ok()?).ok()?;
        a.root = self.tree.copy(&a.root);
        self.others.push(Part { name: n.to_string(), tree: a, dirty: false });
        Some(self.others.len() - 1)
    }
    /// Name of the part an element is in, the one whose relationships it uses.
    pub(crate) fn part_at(&self, id: u32) -> String {
        self.part_of_id(id).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone())
    }
    /// Finds an element without going over the whole document, if it is where the last one was or
    /// near it: what is done to many paragraphs goes from each one to the next.
    fn nearby(&self, last: &Place, id: u32) -> Option<Vec<usize>> {
        const AROUND: usize = 60;
        if id == 0 {
            return None;
        }
        let root = match last.part {
            Some(i) => &self.others.get(i)?.tree.root,
            None => &self.tree.root,
        };
        let path = &last.path;
        if root.at_path(path).is_some_and(|e| e.id == id) {
            return Some(path.clone());
        }
        if let Some(path) = root.halves(id) {
            return Some(path);
        }
        // From the inside out. The body itself is not gone over, only its children.
        for n in (0..path.len()).rev() {
            let Some(up) = root.at_path(&path[..n]) else { continue };
            if up.id == id {
                return Some(path[..n].to_vec());
            }
            if n == 0 && last.part.is_none() {
                break;
            }
            // After it and before it (undoing goes backwards), the nearest first.
            for i in (0..=AROUND).flat_map(|d| [Some(path[n] + d), path[n].checked_sub(d + 1)]).flatten() {
                let Some(Child::E(e)) = up.children.get(i) else { continue };
                if let Some(more) = e.path(id) {
                    let mut c = path[..n].to_vec();
                    c.push(i);
                    c.extend(more);
                    return Some(c);
                }
            }
        }
        None
    }
    /// The part an element is in and its place there, which is kept for the next time.
    fn locate(&self, last: &mut Place, id: u32) -> Option<(Option<usize>, Vec<usize>)> {
        let path = match self.nearby(last, id) {
            Some(path) => path,
            None => {
                last.part = self.search_part(id);
                last.path.clear();
                self.part_root(last.part).path(id)?
            }
        };
        last.keep(&path);
        Some((last.part, path))
    }
    fn part_root(&self, part: Option<usize>) -> &Elem {
        part.map_or(&self.tree.root, |i| &self.others[i].tree.root)
    }
    /// Part an element is in; `None` if it is the document.
    pub(crate) fn part_of_id(&self, id: u32) -> Option<usize> {
        if let Ok(mut last) = self.last.lock() {
            if let Some(path) = self.nearby(&last, id) {
                last.keep(&path);
                return last.part;
            }
        }
        self.search_part(id)
    }
    fn search_part(&self, id: u32) -> Option<usize> {
        // The body itself, the usual container, without searching the other parts.
        if self.tree.root.elems().any(|x| x.id == id) || self.tree.root.halves(id).is_some() {
            return None;
        }
        self.others.iter().position(|p| p.tree.root.find(id).is_some())
    }
    /// Root of the tree an element is in.
    pub(crate) fn root(&self, id: u32) -> &Elem {
        match self.part_of_id(id) {
            Some(i) => &self.others[i].tree.root,
            None => &self.tree.root,
        }
    }
    /// Child positions from the root of its part down to an element.
    pub(crate) fn path(&self, id: u32) -> Option<Vec<usize>> {
        let mut last = self.last.lock().ok()?;
        self.locate(&mut last, id).map(|x| x.1)
    }
    fn elem_mut(&mut self, id: u32) -> Option<&mut Elem> {
        let mut last = std::mem::take(self.last.get_mut().ok()?);
        let found = self.locate(&mut last, id);
        if let Ok(x) = self.last.get_mut() {
            *x = last;
        }
        let (part, path) = found?;
        match part {
            Some(i) => {
                self.others[i].dirty = true;
                self.others[i].tree.root.at_path_mut(&path)
            }
            None => self.tree.root.at_path_mut(&path),
        }
    }
    /// The other parts, with their identifiers, to read them.
    fn parsed_parts(&mut self) -> crate::reader::Parts {
        self.write_parts();
        self.others.iter().map(|p| (p.name.clone(), p.tree.root.to_node())).collect()
    }
    fn write_parts(&mut self) {
        for p in self.others.iter_mut().filter(|p| p.dirty) {
            p.dirty = false;
            say_ours(&mut p.tree.root);
            self.q.set(&p.name, p.tree.write());
        }
    }
    /// In the tests, the shortcuts must give the same as reading everything.
    #[cfg(debug_assertions)]
    fn check_reading(&mut self) -> R<()> {
        let x = self.parsed_parts();
        let d = Document::read_with(&mut self.q, &self.part, &self.tree.root.to_node(), &mut self.images, &x).map_err(err)?;
        assert!(format!("{:?}", d.sections) == format!("{:?}", self.doc.sections), "lectura rápida distinta");
        assert!(format!("{:?}", d.notes) == format!("{:?}", self.doc.notes), "nota distinta");
        let (mut ids, mut groups) = (vec![], 0);
        for (g, b) in d.sections.iter().map(|s| (0, &s.blocks)).chain(d.notes.iter().zip(1..).map(|(n, g)| (g, &n.blocks))) {
            paragraphs(b, &mut |p| if p.id != 0 && !ids.contains(&p.id) {
                ids.push(p.id);
                groups += (self.groups.get(&p.id) != Some(&g)) as usize;
            });
        }
        assert!(self.ids.starts_with(&ids) && groups == 0, "other paragraphs");
        assert!(self.order.len() == self.ids.len() && self.ids.iter().enumerate().all(|(i, p)| self.order.get(p) == Some(&i)), "another order");
        Ok(())
    }
    fn reread(&mut self) -> R<()> {
        if self.doc.screen.is_none() {
            return self.read_changed();
        }
        let p = &self.pending;
        let only = match (p.all, &p.paragraphs[..], p.split.is_empty() && p.join.is_empty()) {
            (false, [(_, n)], true) => Some(n.id),
            _ => None,
        };
        let screen = self.doc.screen.clone();
        self.read_changed()?;
        self.doc.screen = screen;
        self.refresh_screen(only);
        Ok(())
    }
    fn read_changed(&mut self) -> R<()> {
        self.q.refresh();
        let mut p = std::mem::take(&mut self.pending);
        if !p.notes.is_empty() || matches!((p.all, p.comments, &p.paragraphs[..], &p.split[..], &p.join[..]), (false, false, [_], [], [])) {
            let at = match (p.all, p.comments, &p.paragraphs[..], &p.split[..], &p.join[..]) {
                (false, false, [(a, n)], [], []) => self.reread_marks(a, n, &p.notes),
                _ => None,
            };
            if let Some((s, b)) = at {
                #[cfg(debug_assertions)]
                self.check_reading()?;
                #[cfg(test)]
                (self.reread_alone = true);
                self.change = Change::Notes(s, b).after(self.change);
                return Ok(());
            }
            p.all |= !p.notes.is_empty();
        }
        if !p.all && p.paragraphs.is_empty() && p.split.is_empty() && p.join.is_empty() {
            if p.comments {
                // The text does not move: reading the comments again is enough.
                let x = self.parsed_parts();
                self.doc.comments = Document::comments_with(&mut self.q, &self.part, &x);
                #[cfg(debug_assertions)]
                {
                    let d = Document::read_with(&mut self.q, &self.part, &self.tree.root.to_node(), &mut self.images, &x).map_err(err)?;
                    assert!(d.comments == self.doc.comments, "comentarios distintos");
                }
                self.change = if matches!(self.change, Change::Nothing | Change::Comments) { Change::Comments } else { Change::All };
            }
            return Ok(());
        }
        if let (false, false, [], [(v, a, b)], []) = (p.all, p.comments, &p.paragraphs[..], &p.split[..], &p.join[..]) {
            if let Some((s, k)) = self.reread_split(v, a, b) {
                #[cfg(debug_assertions)]
                self.check_reading()?;
                #[cfg(test)]
                (self.reread_alone = true);
                self.change = Change::Split(s, k).after(if self.change == Change::Split(s, k) { Change::All } else { self.change });
                return Ok(());
            }
        }
        if let (false, false, [], [], [(a, b, n)]) = (p.all, p.comments, &p.paragraphs[..], &p.split[..], &p.join[..]) {
            if let Some((s, k)) = self.reread_join(a, b, n) {
                #[cfg(debug_assertions)]
                self.check_reading()?;
                #[cfg(test)]
                (self.reread_alone = true);
                self.change = Change::Join(s, k).after(if self.change == Change::Join(s, k) { Change::All } else { self.change });
                return Ok(());
            }
        }
        #[cfg(test)]
        (self.reread_alone = true);
        let single = matches!((p.all, p.comments, &p.paragraphs[..], &p.split[..], &p.join[..]), (false, false, [_], [], []));
        if let (true, [(a, n)]) = (single, &p.paragraphs[..]) {
            if let Some((s, b)) = self.reread_paragraph(a, n) {
                #[cfg(debug_assertions)]
                self.check_reading()?;
                self.change = Change::Paragraph(s, b).after(self.change);
                return Ok(());
            }
        }
        let (old, new) = match (p.all, p.comments, &p.paragraphs[..], &p.split[..], &p.join[..]) {
            (false, false, [(a, n)], [], []) => (vec![a], vec![n]),
            (false, false, [], [(v, a, b)], []) => (vec![v], vec![a, b]),
            (false, false, [], [], [(a, b, n)]) => (vec![a, b], vec![n]),
            _ => (vec![], vec![]),
        };
        let of = |(s, b)| if single { Change::Paragraph(s, b) } else { Change::Block(s, b) };
        let mut change = self.reread_cell(&old, &new).map(|at| at.map_or(Change::Story, of));
        #[cfg(test)]
        (self.cell_alone = change.is_some());
        if change.is_none() {
            change = self.reread_table(&old, &new).map(of).or_else(|| self.reread_note(&old, &new)).or_else(|| self.reread_box(&old, &new).map(of));
        }
        if let Some(c) = change {
            #[cfg(debug_assertions)]
            self.check_reading()?;
            // One more paragraph twice is two.
            let again = matches!(c, Change::End { more, .. } if more != 0) && self.change != Change::Nothing;
            self.change = if again { Change::All } else { c.after(self.change) };
            return Ok(());
        }
        #[cfg(test)]
        (self.reread_alone = false);
        self.note_marks = None;
        let had_number = p.paragraphs.first().and_then(|(_, n)| self.paragraph(n.id)).is_some_and(|p| p.prop.num.is_some());
        // A comment of several paragraphs that is left without text is shown in another of them.
        let with = |e: &Editor| p.paragraphs.first().filter(|x| !closed(&x.1) || e.doc.spans.contains_key(&x.1.id)).and_then(|x| Some(commented(e.paragraph(x.1.id)?).join(" ")));
        let comments = with(self);
        let before = std::mem::replace(&mut self.change, Change::All);
        let n = self.tree.root.to_node();
        let x = self.parsed_parts();
        let (show, track_changes, straight) = (self.doc.show_changes, self.doc.track_changes, self.doc.straight);
        let first_line = self.doc.sections.is_empty();
        #[cfg(debug_assertions)]
        let sections = std::mem::take(&mut self.doc.sections);
        // What the fields show is told from outside, and may not be in the package yet.
        let told = std::mem::take(&mut self.doc.field_data);
        self.doc = Document::read_with(&mut self.q, &self.part, &n, &mut self.images, &x).map_err(err)?;
        self.doc.field_data = crate::fields::FieldData { custom: self.doc.field_data.custom.clone(), ..told };
        self.doc.straight = straight;
        if !first_line {
            (self.doc.show_changes, self.doc.track_changes) = (show, track_changes);
        }
        self.ids.clear();
        self.groups.clear();
        let (ids, groups) = (&mut self.ids, &mut self.groups);
        let mut set = |g: u32, b: &[Block]| {
            paragraphs(b, &mut |p| {
                if p.id != 0 && groups.insert(p.id, g).is_none() {
                    ids.push(p.id)
                }
            })
        };
        for s in &self.doc.sections {
            set(0, &s.blocks);
        }
        for (i, n) in self.doc.notes.iter().enumerate() {
            set(1 + i as u32, &n.blocks);
        }
        let mut g = 1 + self.doc.notes.len() as u32;
        for s in &self.doc.sections {
            for z in s.headers.iter().chain(&s.footers).flatten() {
                set(g, z);
                g += 1;
            }
        }
        self.order = self.ids.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        // Everything was read again, but only one block may need laying out.
        if let (true, [(old, new)]) = (single && comments == with(self), &p.paragraphs[..]) {
            if let Some((s, b)) = self.only_block(old, new, had_number) {
                #[cfg(debug_assertions)]
                assert!(
                    sections.len() == self.doc.sections.len() && sections.iter().zip(&self.doc.sections).enumerate().all(|(i, (x, y))| x.blocks.len() == y.blocks.len() && (0..x.blocks.len()).all(|k| (i, k) == (s, b) || format!("{:?}", x.blocks[k]) == format!("{:?}", y.blocks[k]))),
                    "el cambio de un párrafo cambia otros"
                );
                self.change = self.change_shown((s, b), new.id).after(before);
            }
        }
        Ok(())
    }
    pub fn paragraph<'a>(&'a self, id: u32) -> Option<&'a Paragraph> {
        let of = |b: &'a [Block]| {
            let mut r = None;
            paragraphs(b, &mut |p| if p.id == id && r.is_none() { r = Some(p) });
            r
        };
        match self.groups.get(&id).map(|g| *g as usize) {
            _ if id == 0 => {}
            // In the text: where the last one was or after it, and if not wherever it is.
            Some(0) | None => {
                if let Ok(mut last) = self.last.lock() {
                    let (s, at) = &mut last.block;
                    let near = self.doc.sections.get(*s).and_then(|x| near::follow(&x.blocks, at, 0, id));
                    // The first of the next section.
                    let near = near.or_else(|| {
                        at.clear();
                        let p = near::follow(&self.doc.sections.get(*s + 1)?.blocks, at, 0, id)?;
                        *s += 1;
                        Some(p)
                    });
                    let found = near.or_else(|| {
                        self.doc.sections.iter().enumerate().find_map(|(i, x)| {
                            let p = near::search(&x.blocks, at, 0, id)?;
                            *s = i;
                            Some(p)
                        })
                    });
                    if found.is_some() {
                        return found;
                    }
                }
            }
            Some(g) => {
                if let Some(p) = self.doc.notes.get(g - 1).and_then(|n| of(&n.blocks)) {
                    return Some(p);
                }
            }
        }
        let mut r = None;
        all_paragraphs(&self.doc, &mut |p| {
            if p.id == id && r.is_none() {
                r = Some(p)
            }
        });
        r
    }
    /// Whether the paragraph is in the body of the document, and not in a note, a header or a footer.
    pub fn in_body(&self, p: u32) -> bool {
        self.groups.get(&p) == Some(&0)
    }
    /// Whether the paragraph is in a note that goes at the foot of its page.
    pub fn at_the_foot(&self, p: u32) -> bool {
        let n = self.groups.get(&p).and_then(|g| self.doc.notes.get((*g as usize).checked_sub(1)?));
        n.is_some_and(|n| !n.final_) && self.doc.note_place != crate::NotePlace::End
    }
    /// Whether the paragraph is in a header or a footer.
    pub fn in_story(&self, p: u32) -> bool {
        self.groups.get(&p).is_some_and(|g| *g > self.doc.notes.len() as u32)
    }
    /// Whether two paragraphs are of the same text: the body, or one note, header or footer.
    pub fn same_text(&self, a: u32, b: u32) -> bool {
        self.groups.get(&a) == self.groups.get(&b)
    }
    pub fn logical(&self, id: u32) -> String {
        self.paragraph(id).map(Paragraph::logical).unwrap_or_default()
    }
    fn fonts(&self, id: u32) -> Vec<Font> {
        self.paragraph(id).map(|p| p.fonts.clone()).unwrap_or_default()
    }
    pub fn len(&self, id: u32) -> u32 {
        len(&self.fonts(id))
    }
    pub fn start(&self) -> TextPos {
        TextPos { p: self.ids[0], i: 0 }
    }
    pub fn final_(&self) -> TextPos {
        let p = self.ids[self.ids.len() - 1];
        TextPos { p, i: self.len(p) }
    }
    /// The place itself, or the nearest one before it that is not inside a letter nor past the
    /// end: what was kept from before a change may be either.
    pub fn whole_letters(&self, s: TextPos) -> TextPos {
        TextPos { i: self.paragraph(s.p).map_or(0, |p| p.whole_letters(s.i as usize)) as u32, ..s }
    }
    /// End of the text `p` is in: the body, or that note, header or footer.
    pub fn end_of(&self, p: u32) -> TextPos {
        let g = self.groups.get(&p);
        let Some(p) = self.ids.iter().rev().find(|x| self.groups.get(x) == g).copied() else { return self.final_() };
        TextPos { p, i: self.len(p) }
    }
    /// Previous or next paragraph.
    pub fn neighbor(&self, p: u32, d: i32) -> Option<u32> {
        let i = *self.order.get(&p)? as i64 + d as i64;
        self.ids.get(usize::try_from(i).ok()?).copied().filter(|q| self.groups.get(q) == self.groups.get(&p))
    }
    pub fn exists(&self, s: TextPos) -> bool {
        self.order.contains_key(&s.p) && s.i <= self.len(s.p)
    }
    /// The selection in document order, never inside a letter.
    pub fn normalized(&self, s: Selection) -> Selection {
        let s = (self.whole_letters(s.0), self.whole_letters(s.1));
        let k = |x: TextPos| (self.order.get(&x.p).copied().unwrap_or(0), x.i);
        if k(s.0) <= k(s.1) { s } else { (s.1, s.0) }
    }
    pub fn is_modified(&self) -> bool {
        self.done.last().map_or(self.base, |p| p.id) != self.saved || self.doc.track_changes != self.tracking_saved && !self.forms_only
    }
    /// What is in the file is that version, and something may have changed since.
    pub fn mark_saved_at(&mut self, version: u64) {
        (self.saved, self.tracking_saved) = (version, self.doc.track_changes);
    }
    pub fn mark_saved(&mut self) {
        self.close_group();
        self.mark_saved_at(self.version());
    }
    /// Number of the current state: changes with each edit, also when typing continuously.
    pub fn version(&self) -> u64 {
        self.done.last().map_or(self.base, |p| p.id)
    }
    /// Left with unsaved changes even if it has not been edited (a recovered document).
    pub fn unsaved(&mut self) {
        self.saved = u64::MAX;
    }
    pub fn close_group(&mut self) {
        self.over_link = None;
        if let Some(p) = self.done.last_mut() {
            p.opened = false;
        }
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }

    // ---------- Undoable changes ----------

    fn apply(&mut self, s: Subst) -> Option<Subst> {
        let comment = self.part_of_id(s.parent).is_some_and(|i| self.others[i].name.contains("comments"));
        let p = self.elem_mut(s.parent)?;
        // An element «inside itself» is a change of its attributes.
        if let [Child::E(e)] = &s.new_ones[..] {
            if e.id == s.parent {
                let mut e = e.clone();
                e.children = std::mem::take(&mut p.children);
                let mut old = std::mem::replace(p, e);
                old.children.clear();
                self.pending.all = true;
                return Some(Subst { parent: s.parent, i: 0, n: 0, new_ones: vec![Child::E(old)] });
            }
        }
        let n = s.new_ones.len();
        let new = match &s.new_ones[..] {
            [Child::E(e)] if e.is("p") => Some(e.clone()),
            _ => None,
        };
        let halves = match &s.new_ones[..] {
            [Child::E(a), Child::E(b)] if a.is("p") && b.is("p") => Some((a.clone(), b.clone())),
            _ => None,
        };
        let notes = notes::numbers(&s.new_ones).filter(|_| notes::numbers(p.children.get(s.i..s.i + s.n).unwrap_or_default()).is_some());
        let old: Vec<Child> = p.children.splice(s.i..s.i + s.n, s.new_ones).collect();
        match (&old[..], new, halves) {
            _ if comment => self.pending.comments = true,
            ([Child::E(v)], Some(n), _) if v.id == n.id => self.pending.paragraphs.push((v.clone(), n)),
            ([Child::E(v)], _, Some((a, b))) if v.id == a.id => self.pending.split.push((v.clone(), a, b)),
            ([Child::E(a), Child::E(b)], Some(n), _) if a.id == n.id && b.is("p") => self.pending.join.push((a.clone(), b.clone(), n)),
            _ if notes.is_some() => self.pending.notes.extend(notes.into_iter().flatten().chain(notes::numbers(&old).into_iter().flatten())),
            _ => self.pending.all = true,
        }
        Some(Subst { parent: s.parent, i: s.i, n, new_ones: old })
    }
    fn subst(&mut self, parent: u32, i: usize, n: usize, new_ones: Vec<Child>) {
        self.guard_sections(parent, i, n, &new_ones);
        self.links_touched |= self.doc.linked_boxes && linked::any(&new_ones);
        // Also a paragraph in the place of itself: its caption may have been deleted.
        let news = (!self.captions_touched).then(|| legends::captions_in(&new_ones));
        let Some(c) = self.apply(Subst { parent, i, n, new_ones }) else { return };
        self.links_touched |= self.doc.linked_boxes && linked::any(&c.new_ones);
        self.captions_touched |= news.is_some_and(|v| v != legends::captions_in(&c.new_ones));
        let more = if self.linked { self.unlink_controls(&c) } else { vec![] };
        self.in_progress.push(c);
        for (sdt, k, pr) in more {
            let x = self.apply(Subst { parent: sdt, i: k, n: 1, new_ones: vec![Child::E(pr)] });
            self.in_progress.extend(x);
        }
    }
    /// A control with a different text stops being linked to its value saved elsewhere.
    fn unlink_controls(&mut self, c: &Subst) -> Vec<(u32, usize, Elem)> {
        let together = |v: &[Child]| {
            let mut o = String::new();
            v.iter().for_each(|h| if let Child::E(e) = h { texts(e, &mut o) });
            o
        };
        // How each control was.
        let mut old: HashMap<u32, &Elem> = HashMap::new();
        for h in &c.new_ones {
            if let Child::E(e) = h {
                e.walk(&mut |x| if x.is("sdt") { old.insert(x.id, x); });
            }
        }
        let Some(p) = self.elem_mut(c.parent) else { return vec![] };
        let now = &mut p.children[c.i..c.i + c.n];
        if together(&c.new_ones) == together(now) {
            return vec![];
        }
        let said = |x: &Elem| {
            let mut o = String::new();
            texts(x, &mut o);
            o
        };
        // The hint of a control, and not an answer, is what it says until it is filled in.
        let hint = |x: &Elem| x.child("sdtPr").is_some_and(|q| q.child("showingPlcHdr").is_some());
        // One that comes whole, pasted, goes on showing it; not the piece of one that has been cut in two.
        let mut in_two = false;
        for h in &*now {
            let Child::E(e) = h else { continue };
            e.walk(&mut |x| in_two |= x.is("sdt") && hint(x) && old.get(&x.id).is_some_and(|v| hint(v) && said(v) != said(x)));
        }
        let (mut released, mut unlinked) = (vec![], false);
        for h in now {
            let Child::E(e) = h else { continue };
            let mut any = false;
            e.walk_mut(&mut |x| {
                if x.is("sdt") && x.child("sdtPr").is_some_and(loose) {
                    let was = old.get(&x.id).copied();
                    // Its hint has just been put back.
                    if was.is_some_and(|v| !hint(v)) && hint(x) {
                        return;
                    }
                    let pasted = was.is_none() && !in_two && hint(x);
                    if was.is_none_or(|v| said(v) != said(x)) {
                        if let Some(pr) = x.child_mut("sdtPr") {
                            unlinked |= was.is_some() && pr.child("dataBinding").is_some();
                            if pasted {
                                any |= pr.remove("dataBinding");
                            } else {
                                release(pr);
                                any = true;
                            }
                        }
                    }
                }
            });
            if any {
                released.push(e.clone());
            }
        }
        self.unlinked |= unlinked;
        // What is going to be read is how they are now.
        for e in released {
            match self.pending.paragraphs.last_mut().filter(|x| x.1.id == e.id) {
                Some(x) => x.1 = e,
                None => self.pending.all = true,
            }
        }
        let root = self.root(c.parent);
        let Some(path) = root.path(c.parent) else { return vec![] };
        let mut bound = false;
        let around = (0..=path.len())
            .filter_map(|n| root.at_path(&path[..n]).filter(|x| x.is("sdt")))
            .filter_map(|x| {
                let k = x.children.iter().position(|h| matches!(h, Child::E(p) if p.is("sdtPr") && loose(p)))?;
                let Child::E(pr) = &x.children[k] else { return None };
                let mut pr = pr.clone();
                bound |= pr.child("dataBinding").is_some();
                release(&mut pr);
                Some((x.id, k, pr))
            })
            .collect();
        self.unlinked |= bound;
        around
    }
    fn undo_in_progress(&mut self) {
        while let Some(s) = self.in_progress.pop() {
            self.apply(s);
        }
    }
    /// Runs a whole operation: if it fails, nothing is left half done.
    fn step(&mut self, sel: Selection, typed: bool, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        if !self.exists(sel.0) || !self.exists(sel.1) {
            return Err("el cursor no está en un texto que se pueda editar".into());
        }
        let mut zones = self.shut().and_then(|_| self.take_zones());
        if let Some(why) = self.shut().filter(|_| zones.is_none()) {
            return Err(why.into());
        }
        self.checking = zones.as_ref().map(Self::zone_numbers);
        // Where a word was: it goes on being so if only the look of the paragraph changes.
        let gap = self.last_gap(sel).map(|g| (g, self.logical(sel.0.p)));
        let told = std::mem::take(&mut self.unrecorded);
        let sections = self.doc.sections.len();
        self.refused = None;
        self.section_went = None;
        self.links_touched = !self.doc.linked_boxes;
        self.captions_touched = false;
        let revived = self.struck_rows_at(sel);
        let r = f(self);
        let r = if revived.is_empty() { r } else { r.and_then(|d| self.revive_rows(revived).map(|_| d)) };
        if let Some(were) = self.names_moved.take().filter(|_| r.is_ok()) {
            self.names_back(were);
        }
        let r = self.refused.take().map_or(r, |e| Err(e.into())).and_then(|d| self.all_recorded().map(|_| d)).and_then(|d| self.reread().map(|_| d));
        self.unrecorded |= told;
        let r = r.and_then(|d| {
            if self.doc.sections.len() < sections && self.keep_joined_section() {
                self.reread()?;
            }
            if self.links_touched && self.doc.linked_boxes && self.mend_links()? {
                self.reread()?;
            }
            if std::mem::take(&mut self.captions_touched) && self.checking.is_none() && self.shut().is_none() {
                self.follow_captions()?;
                self.reread()?;
            }
            Ok(d)
        });
        self.checking = None;
        let r = r.and_then(|d| zones.as_mut().map_or(Ok(()), |z| self.within_zones(z)).map(|_| d));
        // What could not be is undone, and they are where they were; those that another step inside of it read may be half done.
        self.zones = zones.or(self.zones.take().filter(|_| r.is_ok()));
        match r {
            Ok(d) => {
                if self.in_progress.is_empty() {
                    return Ok(d);
                }
                // Something was put in the place of the same thing: there is nothing to undo.
                if !typed && !self.unrecorded && self.nothing_changed() {
                    self.leave_undone()?;
                    return Ok(if self.exists(d.0) && self.exists(d.1) { d } else { sel });
                }
                let within = self.follow_within(vec![]);
                let changes = std::mem::take(&mut self.in_progress);
                let touched = std::mem::take(&mut self.touched.fresh);
                self.undone.clear();
                // Consecutive letters are undone together.
                if let Some(u) = self.done.last_mut().filter(|u| typed && u.opened && u.after == sel && (u.changes.len() == 1 || u.id == self.first_words)) {
                    let last = &u.changes[u.changes.len() - 1];
                    // A letter and the space beside it are two changes of the same paragraph.
                    if changes.iter().all(|c| (last.parent, last.i, last.n) == (c.parent, c.i, c.n)) {
                        if self.first_words == u.id {
                            self.first_words = self.next;
                        }
                        u.after = d;
                        u.touched.extend(touched);
                        u.id = self.next;
                        self.next += 1;
                        return Ok(d);
                    }
                }
                let gap = gap.filter(|(_, t)| d == sel && self.exists(d.0) && *t == self.logical(d.0.p)).map(|g| g.0);
                // Undoing it brings back what was selected, though the operation is about something else.
                let sel = self.came_from.filter(|c| self.steps_since(c.1) == 0).map_or(sel, |c| c.0);
                self.done.push(Step { id: self.next, weight: weight(&changes), changes, before: sel, after: d, opened: typed, erased: false, within, touched, gap });
                self.next += 1;
                self.forget_old_steps(MAX_WEIGHT);
                Ok(d)
            }
            Err(e) => self.leave_undone().and(Err(e)),
        }
    }
    /// Leaves everything as it was before the operation in progress.
    fn leave_undone(&mut self) -> R<()> {
        self.undo_in_progress();
        for id in std::mem::take(&mut self.touched.fresh) {
            self.touched.ids.remove(&id);
        }
        self.forget_moved();
        self.reread().map(drop)
    }
    /// What the operation in progress took away is what there is now, in each of its places.
    fn nothing_changed(&self) -> bool {
        self.in_progress.iter().all(|s| {
            let Some(p) = self.path(s.parent).and_then(|v| self.root(s.parent).at_path(&v)) else { return false };
            match &s.new_ones[..] {
                [Child::E(e)] if e.id == s.parent => p.same_head(e),
                v => p.children.get(s.i..s.i + s.n).is_some_and(|now| now.len() == v.len() && now.iter().zip(v).all(|(a, b)| a.is_like(b))),
            }
        })
    }
    /// Only so many steps can be undone, and so many bytes of them. In the middle of an operation
    /// all are kept: it may have to be undone.
    pub(crate) fn forget_old_steps(&mut self, most: usize) {
        if self.gathering > 0 {
            return;
        }
        let mut total: usize = self.done.iter().map(|p| p.weight).sum();
        let old = self.done.iter().enumerate().take_while(|(i, p)| {
            let more = self.done.len() - i > MAX_STEPS || total > most && i + 1 < self.done.len();
            total -= p.weight;
            more
        });
        let n = old.count();
        if let Some(p) = self.done.drain(..n).last() {
            self.base = p.id;
        }
        self.forget_old_pictures(most);
    }
    pub fn undo(&mut self, redo: bool) -> Option<Selection> {
        let p = if redo { self.undone.pop() } else { self.done.pop() }?;
        self.typed_in = None;
        self.zones = None;
        let mut other_ones = vec![];
        for s in p.changes.into_iter().rev() {
            other_ones.extend(self.apply(s));
        }
        let sel = if redo { p.after } else { p.before };
        // Back to where it was, or to where it was left.
        let moved = if redo { p.within.clone() } else { p.within.iter().rev().map(|(p, a, b)| (*p, b.clone(), a.clone())).collect() };
        for id in &p.touched {
            if redo {
                self.touched.ids.insert(*id);
            } else {
                self.touched.ids.remove(id);
            }
        }
        let q = Step { weight: weight(&other_ones), changes: other_ones, opened: false, ..p };
        if redo { self.done.push(q) } else { self.undone.push(q) }
        self.reread().ok()?;
        self.follow_within(moved);
        (self.exists(sel.0) && self.exists(sel.1)).then_some(sel).or_else(|| Some((self.start(), self.start())))
    }
    /// Container of a paragraph, its position in it and a copy.
    fn place(&self, p: u32) -> R<(u32, usize, Elem)> {
        let r = || -> Option<_> {
            let r = self.root(p);
            let c = self.path(p)?;
            let (i, rest) = c.split_last()?;
            Some((r.at_path(rest)?.id, *i, r.at_path(&c)?.clone()))
        };
        r().ok_or_else(|| "no se encuentra el párrafo".into())
    }
    fn set_paragraph(&mut self, parent: u32, i: usize, mut e: Elem) {
        if ruby::has(&e) {
            ruby::tidy(&mut self.tree, &mut e);
        }
        self.touched.insert(e.id);
        self.subst(parent, i, 1, vec![Child::E(e)]);
    }

    // ---------- Building ----------

    fn e(&mut self, n: &str, a: &[(&str, &str)]) -> Elem {
        let mut e = self.tree.new(&format!("{}:{n}", self.pre));
        for (k, v) in a {
            e.set_attr(&format!("{}:{k}", self.pre), v);
        }
        e
    }
    /// XML written with the `w` prefix.
    fn xml(&mut self, s: &str) -> Elem {
        let s = if self.pre == "w" { s.to_string() } else { s.replace("<w:", &format!("<{}:", self.pre)).replace("</w:", &format!("</{}:", self.pre)).replace(" w:", &format!(" {}:", self.pre)) };
        self.tree.from_text(&s)
    }
    /// Text, tabs and breaks as children of a run.
    fn content(&mut self, s: &str) -> Vec<Child> {
        let mut v = vec![];
        for t in s.split_inclusive(['\t', '\n', '\u{b}', '\u{c}']) {
            let x = t.trim_end_matches(['\t', '\n', '\u{b}', '\u{c}']);
            if !x.is_empty() {
                let mut e = self.e("t", &[]);
                set_t(&mut e, x);
                v.push(Child::E(e));
            }
            match t.chars().last() {
                Some('\t') => v.push(Child::E(self.e("tab", &[]))),
                Some('\n') => v.push(Child::E(self.e("br", &[]))),
                Some('\u{c}') => v.push(Child::E(self.e("br", &[("type", "page")]))),
                Some('\u{b}') => v.push(Child::E(self.e("br", &[("type", "column")]))),
                _ => {}
            }
        }
        v
    }
    fn run(&mut self, s: &str, rpr: Option<&Elem>) -> Elem {
        let mut r = self.e("r", &[]);
        if let Some(x) = rpr {
            r.children.push(Child::E(self.tree.copy(x)));
        }
        r.children.extend(self.content(s));
        r
    }
    /// Types at a position of a single paragraph.
    fn insert_at(&mut self, p: &mut Elem, f: &[Font], i: u32, s: &str) -> u32 {
        self.insert_as(p, f, i, s, None)
    }
    /// With `how`, always in a separate run with that format.
    fn insert_as(&mut self, p: &mut Elem, f: &[Font], i: u32, s: &str, how: Look) -> u32 {
        if s.is_empty() {
            return i;
        }
        if let Some(i) = self.insert_in_zone(p, f, i, s, &how) {
            return i;
        }
        // With track changes, or next to deleted text, typing goes outside the changes.
        if self.doc.track_changes || runs(f).any(|(a, x)| x.deleted && i >= a && i <= a + x.len) {
            return self.insert_tracked(p, f, i, s, self.doc.track_changes, how, false);
        }
        open_at(p, f, i);
        let border = border(p, f, i);
        let text = |x: &Font| x.text && x.id != 0 && alternate(p, x.id).is_none();
        let left = runs(f).find(|(a, x)| i > *a && i <= a + x.len);
        let right = runs(f).find(|(a, x)| *a == i && x.len > 0);
        let at_edge = left.is_some_and(|(a, x)| i == a + x.len);
        // At the end of what has a comment, typing goes after it, and not in the comment.
        if let Some(c) = left.filter(|_| at_edge && border.is_none()).and_then(|(_, x)| comment_after(p, x.id)) {
            let rpr = how.unwrap_or_else(|| links::format_typed(p, f, i));
            let fresh = self.run(s, rpr.as_ref());
            insert_after(p, &c, fresh);
            return i;
        }
        // At the end of a link, typing goes outside it.
        let leaves_link = at_edge && leaves_link(p, f, i);
        let special = how.is_some() || s.contains(['\t', '\n', '\u{b}', '\u{c}']);
        let target = left.filter(|(_, x)| text(x) && !leaves_link).or(right.filter(|(_, x)| text(x) && (leaves_link || left.is_none_or(|y| y.1.id == 0)) && !(i == 0 && in_link(p, x.id))));
        // After a field, always outside; before it, in the previous text if there is any.
        let following = border.as_ref().is_some_and(|b| matches!(b.1, Cut::After));
        let target = if following || border.is_some() && target.is_some_and(|d| left.is_none_or(|y| y.1.id != d.1.id)) { None } else { target };
        if let Some((a, x)) = target.filter(|_| !special) {
            if let Some(t) = p.find_mut(x.id) {
                let mut v = t.text();
                v.insert_str((i - a) as usize, s);
                set_t(t, &v);
            }
            return i;
        }
        let rpr = how.unwrap_or_else(|| links::format_typed(p, f, i));
        let fresh = self.run(s, rpr.as_ref());
        if let Some((c, m)) = border {
            if let Some((d, k)) = split_apart(&mut self.tree, p, &c, m) {
                if let Some(x) = p.at_path_mut(&d) {
                    x.children.insert(k, Child::E(fresh));
                }
            }
            return i;
        }
        if leaves_link {
            // Right after the link, which hangs from the paragraph.
            let k = left.and_then(|(_, x)| p.path(x.id)).map_or(p.children.len(), |c| c[0] + 1);
            p.children.insert(k, Child::E(fresh));
            return i;
        }
        let mut f = f.to_vec();
        isolate(&mut self.tree, p, &mut f, i);
        // After the run on the left, or before the one on the right.
        let left = runs(&f).filter(|(a, x)| x.id != 0 && a + x.len == i).last().and_then(|(_, x)| unit(p, x.id));
        let right = runs(&f).find(|(a, x)| x.id != 0 && *a == i).and_then(|(_, x)| unit(p, x.id));
        match (left, right) {
            (Some(c), _) => insert_after(p, &c, fresh),
            (_, Some(c)) => {
                let k = if i == 0 { c[0] } else { c[c.len() - 1] };
                let d = if i == 0 { &c[..0] } else { &c[..c.len() - 1] };
                if let Some(x) = p.at_path_mut(d) {
                    x.children.insert(k, Child::E(fresh));
                }
            }
            _ => {
                let k = if i == 0 && !f.is_empty() { after_ppr(p) } else { p.children.len() };
                p.children.insert(k, Child::E(fresh));
            }
        }
        i
    }
    /// Replaces a stretch with another text, with the format of its start. Returns how much of it is
    /// gone, as with the changes tracked what is struck out is still there, and where the text is.
    fn replace_in(&mut self, p: &mut Elem, f: &[Font], a: u32, b: u32, s: &str) -> (u32, u32) {
        // The number of a note stays.
        let a = runs(f).find(|(i, x)| x.id == 0 && a >= *i && a < i + x.len).map_or(a, |(i, x)| (i + x.len).min(b));
        if a == b {
            return (0, self.insert_at(p, f, a, s));
        }
        let x = runs(f).find(|(i, x)| a >= *i && a < i + x.len && x.text && x.id != 0);
        // Changing a whole field, or stepping out of it, is written separately. And what somebody
        // deleted is not written in, or it would be deleted too.
        let separate = x.is_none_or(|(_, x)| {
            x.deleted
                || alternate(p, x.id).is_some()
                || fields(p).iter().find(|c| c.inside.contains(&x.id)).is_some_and(|c| {
                    let v = || runs(f).filter(|(_, y)| y.len > 0 && c.inside.contains(&y.id));
                    let (d, h) = (v().map(|y| y.0).min().unwrap_or(0), v().map(|y| y.0 + y.1.len).max().unwrap_or(0));
                    b > h || a == d && b == h
                })
        }) || s.contains(['\t', '\n', '\u{b}', '\u{c}']);
        if self.doc.track_changes {
            let rpr = format_at(p, f, a + 1);
            let mut f = f.to_vec();
            // Over what the author had just written, in its own place: once that is gone, what is before
            // it could be a field, and what is written in its result is lost when it is worked out again.
            let own = x.filter(|(_, x)| !separate && !s.is_empty() && changes::rev_of(p, x.id).is_some_and(|r| r.is("ins") && self.is_own(r)));
            if let Some((i, x)) = own {
                let end = (i + x.len).min(b);
                let gone = self.strike_at(p, &mut f, end, b);
                if let Some(t) = p.find_mut(x.id) {
                    let mut v = t.text();
                    v.replace_range((a - i) as usize..(end - i) as usize, s);
                    set_t(t, &v);
                }
                return (gone + end - a, a);
            }
            // Where its first letter is: in the same link, control or field.
            let until = match x.filter(|_| !separate) {
                Some((_, x)) => same_holder(p, &f, x.id, a, b),
                None => b,
            };
            let mut gone = self.strike_at(p, &mut f, until, b);
            let before = self.strike_at(p, &mut f, a, until);
            gone += before;
            let at = until - before;
            return (gone, self.insert_tracked(p, &f, at, s, true, Some(rpr), !separate));
        }
        match x.filter(|_| !separate && !s.is_empty()) {
            Some((i, x)) => {
                let end = i + x.len;
                delete_in(p, f, end.max(a), b.max(end));
                if let Some(t) = p.find_mut(x.id) {
                    let mut v = t.text();
                    v.replace_range((a - i) as usize..(b.min(end) - i) as usize, s);
                    set_t(t, &v);
                }
            }
            None => {
                // First it is written after and separately: what is deleted does not move.
                let rpr = format_at(p, f, a + 1);
                self.insert_as(p, f, b, s, Some(rpr));
                delete_in(p, f, a, b);
            }
        }
        (b - a, a)
    }
    /// Splits a single paragraph in two.
    fn split_at_pos(&mut self, p: &mut Elem, f: &[Font], i: u32) -> Elem {
        let was = self.checking.as_ref().map(|_| p.child("pPr").cloned());
        open_at(p, f, i);
        let rpr = links::format_typed(p, f, i);
        let end = i >= len(f);
        let mut d = match border(p, f, i).or_else(|| point(p, f, i)).filter(|_| i > 0 && !end) {
            Some((c, m)) => cut(&mut self.tree, p, &c, m),
            None => {
                let k = if i == 0 { after_ppr(p) } else { p.children.len() };
                let right = p.children.split_off(k);
                let mut n = p.clone();
                n.id = self.tree.new_id();
                n.children = p.child("pPr").map(|x| Child::E(self.tree.copy(x))).into_iter().collect();
                n.children.extend(right);
                n
            }
        };
        // The section ends in the second one, and so does the mark that was there, if somebody inserted
        // or deleted it; identifiers are not repeated.
        if let Some(pp) = p.child_mut("pPr") {
            pp.remove("sectPr");
            changes::drop_marks(pp);
        }
        d.remove_attr("paraId");
        d.remove_attr("textId");
        if let Some(pp) = d.child_mut("pPr") {
            pp.remove("pageBreakBefore");
        }
        if end || i == 0 {
            let e = if end { &mut d } else { &mut *p };
            if rpr.is_some() && e.child("pPr").is_none() {
                let pp = self.e("pPr", &[]);
                e.children.insert(0, Child::E(pp));
            }
            set_mark(e, rpr);
        }
        // The mark of the second is the one there was, that may be out of what can be changed.
        if let Some(was) = was {
            d.remove("pPr");
            if let Some(pr) = was {
                d.children.insert(0, Child::E(self.tree.copy(&pr)));
            }
            self.cut_in_zone(p, &mut d);
        }
        d
    }
    /// What has just been cut before the cursor is as what follows, when all there is between is struck
    /// out: without tracking there would be nothing else.
    fn as_what_follows(&mut self, x: &mut Elem) {
        if !self.doc.has_changes || !resolve::emptied(x, true) {
            return;
        }
        let line = self.line_of(x.id);
        let Some((z, _)) = line.split_last().filter(|(_, v)| !v.is_empty() && v[1..].iter().all(|p| self.struck(*p, 0))) else { return };
        let Some(z) = self.place(*z).ok().map(|z| z.2).filter(|z| !resolve::emptied(z, true)) else { return };
        let mut q = z.child("pPr").map(|q| self.tree.copy(q)).unwrap_or_else(|| self.e("pPr", &[]));
        for n in ["sectPr", "rPr", "pPrChange"] {
            q.remove(n);
        }
        self.new_format(x, Some(q));
    }
    /// Another format for a paragraph that is being made, keeping its mark. If rejecting what is new
    /// leaves something in it, that it was another is told.
    pub(super) fn new_format(&mut self, x: &mut Elem, q: Option<Elem>) {
        let old = x.child("pPr").cloned();
        let mark = old.as_ref().and_then(|q| q.child("rPr")).cloned();
        // Who inserted or deleted it still did.
        let marks = changes::marks_of(old.as_ref());
        let told = self.doc.track_changes && !resolve::emptied(x, false);
        x.remove("pPr");
        if q.is_none() && mark.is_none() && !told {
            return;
        }
        let mut q = q.unwrap_or_else(|| self.e("pPr", &[]));
        if told {
            let old = old.unwrap_or_else(|| self.e("pPr", &[]));
            self.note_format(&mut q, old);
        }
        x.children.insert(0, Child::E(q));
        set_mark(x, mark);
        if let Some(r) = x.child_mut("pPr").and_then(|q| q.child_mut("rPr")).filter(|r| !r.elems().any(changes::is_rev)) {
            r.children.splice(0..0, marks);
        }
    }
    /// What follows a paragraph that has just been cut, after what is struck out, is as the part
    /// before: without tracking they would have been one, `line`, and then two of that format. Only if
    /// it is `sel` that has made them one.
    fn line_as(&mut self, sel: Selection, line: &[u32], x: Option<Elem>) -> R<()> {
        let end = self.normalized(sel).1.p;
        let Some((z, before)) = line.split_last().filter(|(z, v)| **z == end && self.doc.track_changes && !v.is_empty() && !self.struck(**z, 0)) else { return Ok(()) };
        if before[1..].iter().any(|p| !self.struck(*p, 0)) {
            return Ok(());
        }
        let q = x.unwrap_or_else(|| self.e("pPr", &[]));
        self.format_as(*z, q)
    }
    /// Joins the second paragraph to the first one.
    fn join_at(&mut self, a: &mut Elem, b: &mut Elem, a_empty: bool, b_empty: bool) {
        let pa = a.child("pPr").cloned();
        let pb = b.child("pPr").cloned();
        let section = pb.as_ref().and_then(|p| p.child("sectPr")).cloned();
        // The mark that stays is that of the second one, though the format may be of the first.
        let marks = changes::marks_of(pb.as_ref());
        let mut pp = if a_empty && !b_empty { pb } else { pa };
        if let Some(p) = &mut pp {
            changes::drop_marks(p);
        }
        if !marks.is_empty() {
            let mut p = pp.take().unwrap_or_else(|| self.e("pPr", &[]));
            self.rpr(&mut p, PPR_ORDER);
            if let Some(r) = p.child_mut("rPr") {
                r.children.splice(0..0, marks);
            }
            pp = Some(p);
        }
        if let Some(p) = &mut pp {
            p.remove("sectPr");
        }
        if let Some(s) = section {
            let p = pp.get_or_insert_with(|| self.e("pPr", &[]));
            insert(p, s, PPR_ORDER);
        }
        a.remove("pPr");
        if let Some(p) = pp {
            a.children.insert(0, Child::E(p));
        }
        b.remove("pPr");
        a.children.append(&mut b.children);
    }

    // ---------- Typing and deleting ----------

    /// Paragraphs the selection spans, in order.
    fn spans(&self, s: Selection) -> Vec<u32> {
        if let Some(k) = self.cell_block(s.0.p, s.1.p) {
            return k.paragraphs().collect();
        }
        let (Some(a), Some(b)) = (self.order.get(&s.0.p), self.order.get(&s.1.p)) else { return vec![] };
        self.ids[*a..=*b].to_vec()
    }
    fn delete_sel(&mut self, s: Selection) -> R<TextPos> {
        if self.doc.track_changes {
            return self.delete_tracked(s).map(|s| s.0);
        }
        let (a, b) = self.but_floats(self.reach(s));
        if a == b {
            return Ok(a);
        }
        if a.p != b.p {
            self.section_went = self.section_went.is_none_or(|w| w).then(|| self.begins_section(a)).or(Some(false));
        }
        let (fa, fb) = (self.fonts(a.p), self.fonts(b.p));
        let (pa, ia, mut ea) = self.place(a.p)?;
        let mut empty = anchors::empty_anchors(&ea);
        if a.p == b.p {
            drop_marks(&mut ea, &fa, (a.i, b.i), Taken::Only, true);
            delete_in(&mut ea, &fa, a.i, b.i);
            anchors::drop_emptied(&mut ea, &empty);
            self.set_paragraph(pa, ia, ea);
            return Ok(a);
        }
        let (pb, ib, mut eb) = self.place(b.p)?;
        if pa == pb {
            drop_marks(&mut ea, &fa, (a.i, len(&fa)), Taken::First, true);
            delete_in(&mut ea, &fa, a.i, len(&fa));
            // Those of the last paragraph too, as they were before its text goes.
            empty.extend(anchors::empty_anchors(&eb));
            drop_marks(&mut eb, &fb, (0, b.i), Taken::Last, true);
            delete_in(&mut eb, &fb, 0, b.i);
            let (allowed, vb) = (a.i == 0, b.i >= len(&fb));
            ea.children.extend(self.root(pa).find(pa).map(|x| anchors::half_anchors(&x.children[ia + 1..ib])).unwrap_or_default());
            self.join_at(&mut ea, &mut eb, allowed, vb);
            anchors::drop_emptied(&mut ea, &empty);
            self.touched.insert(ea.id);
            self.subst(pa, ia, ib - ia + 1, vec![Child::E(ea)]);
            return Ok(a);
        }
        if let Some(a) = self.delete_across(a, b)? {
            return Ok(a);
        }
        // Between different cells or boxes only the text is emptied. That of a box in the middle goes
        // with its box, or stays with it.
        for p in self.not_boxed(self.spans((a, b))) {
            let f = self.fonts(p);
            let (d, h) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { len(&f) });
            if d < h {
                let (pp, i, mut e) = self.place(p)?;
                let empty = anchors::empty_anchors(&e);
                drop_marks(&mut e, &f, (d, h), Taken::of(p, (a, b)), true);
                delete_in(&mut e, &f, d, h);
                anchors::drop_emptied(&mut e, &empty);
                self.set_paragraph(pp, i, e);
            }
        }
        Ok(a)
    }
    /// Deletes what something else is going to replace. What stays struck out is before it.
    fn delete_before(&mut self, s: Selection) -> R<TextPos> {
        if !self.doc.track_changes {
            return self.delete_sel(s);
        }
        let after = self.new_goes_after(s);
        let r = self.delete_tracked(s)?;
        if after || r.0 == r.1 {
            return Ok(r.1);
        }
        self.reread()?;
        Ok(self.past_struck(r.0))
    }
    /// Past what is struck out of the link, control or field that a place is in, if nothing else of
    /// it follows: without it, the place would be at its end.
    fn past_struck(&self, s: TextPos) -> TextPos {
        let Ok((_, _, p)) = self.place(s.p) else { return s };
        let (f, v) = (self.fonts(s.p), fields(&p));
        let Some((_, left)) = runs(&f).find(|(a, x)| x.id != 0 && s.i > *a && s.i <= a + x.len) else { return s };
        for h in holders(&p, &v, left.id) {
            let of = |x: &Font| x.id != 0 && holders(&p, &v, x.id).contains(&h);
            let after = || runs(&f).filter(|(a, x)| a + x.len > s.i && of(x));
            if after().all(|x| x.1.deleted) {
                return TextPos { i: after().map(|(a, x)| a + x.len).fold(s.i, u32::max), ..s };
            }
        }
        s
    }
    /// With the changes tracked, what replaces a selection goes after what is struck out, as in the
    /// other programs. But not if it would be in another link, control or field than without tracking
    /// them, or in a paragraph with another format: then, before it.
    fn new_goes_after(&self, s: Selection) -> bool {
        let (a, b) = self.but_floats(self.reach(s));
        if a.p != b.p {
            // Alike, it is as good whichever of them gives its format to the one they are left in.
            let (Ok((pa, ia, p)), Ok((pb, ib, q))) = (self.place(a.p), self.place(b.p)) else { return false };
            let look = |x: &Elem| {
                let mut o = String::new();
                x.child("pPr").into_iter().flat_map(|q| q.elems()).filter(|y| !y.is("rPr")).for_each(|y| y.write(&mut o));
                o
            };
            let own = look(&p);
            let between = self.root(pa).find(pa).and_then(|x| x.children.get(ia..=ib)).unwrap_or_default();
            if pa != pb || a.i >= self.len(a.p) || own.contains("sectPr") || !between.iter().all(|h| matches!(h, Child::E(x) if x.is("p") && look(x) == own)) {
                return false;
            }
            let free = |p: &Elem, i: u32| {
                let (f, v) = (self.fonts(p.id), fields(p));
                let mut beside = runs(&f).filter(|(k, x)| x.id != 0 && *k <= i && i <= k + x.len);
                beside.all(|x| holders(p, &v, x.1.id).is_empty())
            };
            return free(&p, a.i) && free(&q, b.i);
        }
        let Ok((_, _, p)) = self.place(a.p) else { return true };
        let f = self.fonts(a.p);
        // The number of a note cannot be struck out.
        if runs(&f).any(|(i, x)| x.id == 0 && i < b.i && i + x.len > a.i) {
            return false;
        }
        let v = fields(&p);
        let of = |x: Option<(u32, Font)>| x.map(|x| holders(&p, &v, x.1.id)).unwrap_or_default();
        let own = of(runs(&f).find(|(i, x)| a.i > *i && a.i <= i + x.len));
        let next = runs(&f).find(|(i, x)| *i >= b.i && x.len > 0);
        let same = runs(&f).filter(|(i, x)| x.len > 0 && i + x.len > a.i && *i < b.i).all(|x| of(Some(x)) == own);
        same && of(next) == own
    }
    /// The same for a table, or for several paragraphs with their own format: from the start of a
    /// paragraph, it goes before it.
    fn delete_for_blocks(&mut self, s: Selection) -> R<TextPos> {
        if self.doc.track_changes && self.but_floats(self.reach(s)).0.i == 0 { self.delete_tracked(s).map(|s| s.0) } else { self.delete_before(s) }
    }
    /// The format of what replaces a selection: that of its first letter.
    fn look_of(&self, s: Selection) -> Look {
        let (a, b) = self.but_floats(self.reach(s));
        if a == b || a.p == b.p && a.i >= b.i {
            return None;
        }
        let f = self.fonts(a.p);
        // Beginning at the end of a paragraph, there is no letter of it.
        (a.i < len(&f)).then(|| self.root(a.p).find(a.p).and_then(|p| format_at(p, &f, a.i + 1)))
    }
    /// Deletes forwards: as [`Self::delete`], but the cursor passes what stays struck out.
    pub fn delete_onwards(&mut self, s: Selection) -> R<Selection> {
        if !self.doc.track_changes || self.ranges_of(s).is_some() || self.typing_form(s.1, true).is_some() {
            return self.delete(s);
        }
        self.step(s, false, |e| e.strike_words(s).map(|x| (x.1, x.1)))
    }
    /// One of several of a paragraph, from the last one to the first.
    fn delete_piece(&mut self, r: Selection) -> R<TextPos> {
        let at = self.delete_sel(r)?;
        self.reread()?;
        Ok(at)
    }
    pub fn delete(&mut self, s: Selection) -> R<Selection> {
        if let Some(r) = self.type_in_form(s, "") {
            return r;
        }
        if let Some(s) = self.emptied(s)? {
            return Ok(s);
        }
        if let Some(v) = self.around_floats(s) {
            return self.step(s, false, |e| v.iter().rev().try_fold(s.0, |_, r| e.delete_piece(*r)).map(|x| (x, x)));
        }
        self.step(s, false, |e| e.delete_sel(s).map(|x| (x, x)))
    }
    /// Deletes a character or a word backwards (-1) or forwards (1).
    pub fn delete_forward(&mut self, s: TextPos, d: i32, word: bool) -> R<Selection> {
        let s = self.past_floats(s, d);
        let t = self.logical(s.p);
        let i = s.i as usize;
        if d < 0 && i == 0 || d > 0 && i >= t.len() {
            // Only what is seen is the start of a line: joined to the one before by its struck out mark, it goes on.
            let starts = d < 0 && !self.seen_before(s.p);
            let shown = self.shown_as(s.p);
            if starts && self.paragraph(shown).is_some_and(|p| p.prop.num.is_some()) {
                return self.leave_list(s);
            }
            if let Some(d) = self.indent_to_lose(shown).filter(|_| starts) {
                return self.paragraphs_with((s, s), &ParaFormat::Change(Box::new(d)));
            }
            // Going back from the top of a page or a column removes the break first.
            let before = self.story_neighbor(s.p, -1).filter(|_| d < 0 && self.in_body(s.p));
            if let Some(q) = before.filter(|q| self.logical(*q).ends_with(['\u{b}', '\u{c}'])) {
                let n = self.len(q);
                return self.step((s, s), false, |e| e.delete_sel((TextPos { p: q, i: n - 1 }, TextPos { p: q, i: n })).map(|_| (s, s)));
            }
            if d < 0 && self.place(s.p)?.2.child("pPr").and_then(|q| q.child("pageBreakBefore")).is_some_and(|x| !matches!(x.attr("val").as_deref(), Some("0" | "false" | "off"))) {
                return self.step((s, s), false, |e| {
                    let (pp, i, mut x) = e.place(s.p)?;
                    if let Some(q) = x.child_mut("pPr") {
                        q.remove("pageBreakBefore");
                    }
                    e.set_paragraph(pp, i, x);
                    Ok((s, s))
                });
            }
            let Some(other) = self.story_neighbor(s.p, d) else { return Ok((s, s)) };
            let (a, b) = if d < 0 { (other, s.p) } else { (s.p, other) };
            let ((pa, ia, _), (pb, ib, _)) = (self.place(a)?, self.place(b)?);
            // Only if they are next to each other: a table in between separates them.
            let together = pa == pb && self.root(pa).find(pa).is_some_and(|x| x.children[ia + 1..ib].iter().all(|h| !matches!(h, Child::E(e) if matches!(e.local(), "tbl" | "sdt" | "p"))));
            if !together {
                return Ok((s, s));
            }
            let r = (TextPos { p: a, i: self.len(a) }, TextPos { p: b, i: 0 });
            // Forwards, the cursor passes the mark that stays there struck out.
            return self.step((s, s), false, |e| if d > 0 && e.doc.track_changes { e.delete_tracked(r).map(|x| (x.1, x.1)) } else { e.delete_sel(r).map(|x| (x, x)) });
        }
        let mut n = skip(&t, i, d, word) as u32;
        // Going back over some spaces, a note or a drawing before them is not a word that goes with them.
        if word && d < 0 && t[n as usize..i].strip_prefix('\u{1}').is_some_and(|r| !r.is_empty()) {
            n += 1;
        }
        let other = TextPos { p: s.p, i: n };
        let back = if d < 0 { self.gap_going_back(s, other) } else { None };
        let (a, b) = match &back {
            Some((x, _)) => *x,
            None if d < 0 => (other, s),
            None => (s, other),
        };
        if runs(&self.fonts(s.p)).any(|(x, f)| f.id == 0 && x < b.i && x + f.len > a.i) {
            return Err("ese campo no se puede borrar aquí".into());
        }
        // When tracking, the deleted text stays and the cursor skips it forwards.
        if let Some(r) = self.type_in_form((a, b), "") {
            return r;
        }
        let before = t.len() as u32;
        // A word, or what was being typed: undoing it brings back only that.
        if word || !self.erasing() {
            self.close_step();
        }
        let mark = self.step_mark();
        let over_link = d < 0 && !word && self.is_over_link(s);
        // The typed space takes the place of the one that comes back: it is still something to undo.
        let same = back.as_ref().filter(|_| a == b).map(|x| x.1.clone());
        let r = self.step((s, s), !word, |e| match &same {
            // In a link that goes on after it, it stays in it.
            Some(_) if !over_link && e.in_link_at(other) => {
                let f = e.fonts(s.p);
                let (pp, i, mut x) = e.place(s.p)?;
                e.replace_in(&mut x, &f, other.i, s.i, " ");
                e.set_paragraph(pp, i, x);
                Ok((other, other))
            }
            Some(g) => {
                e.delete_sel((other, s))?;
                e.reread()?;
                e.put_gap(other, g)?;
                Ok((other, other))
            }
            None => e.delete_sel((a, b)).map(|x| (x, x)),
        })?;
        if over_link {
            self.goes_on_over_link(other);
        }
        if let Some(u) = self.done.last_mut().filter(|u| u.id >= mark) {
            u.erased = !word;
        }
        if let Some((_, g)) = back {
            return Ok(self.gap_left(g));
        }
        if self.doc.track_changes && d > 0 && self.len(s.p) == before {
            return Ok((b, b));
        }
        Ok(r)
    }
    fn erasing(&self) -> bool {
        self.done.last().is_some_and(|u| u.erased)
    }
    /// Types text in place of the selection. `\n` is a line break inside the paragraph.
    pub fn write(&mut self, sel: Selection, s: &str, format: &[CharFormat]) -> R<Selection> {
        self.write_upto(sel, s, format, false)
    }
    /// The same in place of as many letters as are typed, if nothing is selected. It stops at the end
    /// of the paragraph and at what is not text.
    pub fn write_over(&mut self, sel: Selection, s: &str, format: &[CharFormat]) -> R<Selection> {
        self.write_upto(sel, s, format, sel.0 == sel.1)
    }
    /// What typing so many letters over goes over. What is struck out is already gone: the next letter
    /// that is not is the one that is typed over.
    fn covered(&self, a: TextPos, s: &str) -> (u32, u32) {
        let (t, f) = (self.logical(a.p), self.fonts(a.p));
        let live = |i: usize| -> Option<usize> {
            let i = runs(&f).filter(|(_, x)| !x.deleted).map(|(d, x)| (d as usize, (d + x.len) as usize)).find(|r| i < r.1).map(|r| i.max(r.0))?;
            t.get(i..)?.chars().next().filter(|c| !c.is_control()).map(|_| i)
        };
        let Some(from) = live(a.i as usize) else { return (a.i, a.i) };
        let mut i = from;
        let mut k = 0;
        while let Some(j) = live(i).filter(|j| k < s.len() && (*j == i || self.doc.track_changes)) {
            k = skip(s, k, 1, false);
            i = skip(&t, j, 1, false);
        }
        (from as u32, i as u32)
    }
    fn write_upto(&mut self, sel: Selection, s: &str, format: &[CharFormat], over: bool) -> R<Selection> {
        if s.contains(['\u{c}', '\u{b}']) && !self.in_body(sel.1.p) {
            return Err("los saltos de página y de columna van en el texto del documento".into());
        }
        if let Some(r) = self.type_in_form(sel, s) {
            return r;
        }
        if self.ranges_of(sel).is_some() {
            return self.as_one(|e| e.emptied(sel)?.map_or(Ok(sel), |d| e.write(d, s, format)));
        }
        let gap = self.gap_at(sel).filter(|_| !s.is_empty());
        // The space that has come back after what is being written: a typed one takes its place.
        let back = self.gap_back(sel).filter(|_| !s.is_empty());
        let space = back.as_ref().and_then(|g| self.space_over(g, s));
        // The one of a link: what is typed instead is in it, and so is what comes next.
        let linked = space.is_some_and(|x| self.in_link_at(x.0));
        let over = over && gap.is_none() && back.is_none();
        if let Some((first, rest)) = self.around_floats(sel).as_deref().and_then(<[Selection]>::split_first) {
            return self.as_one(|e| {
                for r in rest.iter().rev() {
                    e.delete(*r)?;
                }
                e.write(*first, s, format)
            });
        }
        // A break is an order of the menus: undoing it does not take what was typed before.
        let typed = sel.0 == sel.1 && format.is_empty() && !s.contains(['\u{c}', '\u{b}']);
        if self.erasing() {
            self.close_step();
        }
        // A link that was chosen and is being written over goes on being it.
        let last = Some(sel.0).filter(|at| typed && !over && gap.as_ref().is_none_or(|g| g.goes_on()) && !s.contains(['\n', '\t']) && self.over_link.is_some_and(|(p, fixed)| p == *at && self.done.last().is_some_and(|u| (u.opened || fixed) && u.after == sel)));
        let last = last.and_then(|at| self.logical(at.p).get(..at.i as usize)?.chars().next_back());
        let mark = self.step_mark();
        let r = self.step(sel, typed, |e| {
            let (mut a, mut b) = e.reach(sel);
            // With the format it had, that is that of what is written after it.
            if let Some(g) = gap.as_ref().filter(|g| g.returns_before(s)) {
                a.i = e.put_gap(a, g)? + 1;
                b = a;
            }
            if over {
                (a.i, b.i) = e.covered(a, s);
            }
            if a.p == b.p {
                let f = e.fonts(a.p);
                let (pp, i, mut x) = e.place(a.p)?;
                // With the changes tracked only what the author had just written is really gone.
                let tracks = e.doc.track_changes;
                let before = if tracks { anchors::empty_anchors(&x) } else { anchors::emptied_by(&x, &f, a.i, b.i) };
                let at = match (gap.as_ref().and_then(|g| g.look_at(a.i)), last) {
                    (Some(look), None) => e.insert_as(&mut x, &f, a.i, s, Some(look)),
                    // With its last letter, that is in it.
                    (_, Some(c)) => e.replace_in(&mut x, &f, a.i - c.len_utf8() as u32, a.i, &format!("{c}{s}")).1 + c.len_utf8() as u32,
                    _ => e.replace_in(&mut x, &f, a.i, b.i, s).1,
                };
                if tracks { anchors::drop_emptied(&mut x, &before) } else { anchors::drop_anchors(&mut x, &before) }
                e.set_paragraph(pp, i, x);
                a.i = at;
            } else {
                let look = e.look_of(sel);
                a = e.delete_before(sel)?;
                e.reread()?;
                let f = e.fonts(a.p);
                let (pp, i, mut x) = e.place(a.p)?;
                a.i = e.insert_as(&mut x, &f, a.i, s, look);
                e.set_paragraph(pp, i, x);
            }
            let d = TextPos { p: a.p, i: a.i + s.len() as u32 };
            if !format.is_empty() {
                e.reread()?;
                e.apply_format((a, d), format)?;
            }
            if let Some(g) = gap.as_ref().filter(|g| g.returns_after(s)) {
                e.reread()?;
                e.put_gap(d, g)?;
            }
            if space.is_some() {
                e.reread()?;
                let from = e.past_gone(d);
                e.delete_sel((from, TextPos { i: from.i + 1, ..from }))?;
            }
            Ok((d, d))
        })?;
        self.typed_in = Some(r.1.p);
        if let Some(g) = gap {
            self.gap_filled(*g, s, mark, r.1, typed);
        } else if let Some(g) = back {
            if r.1.p == sel.1.p {
                self.gap_goes_on(*g, r.1, space.is_none());
            }
            if let Some(u) = self.done.last_mut().filter(|u| space.is_some() && u.id >= mark) {
                // The next letters are undone with it.
                self.first_words = u.id;
            }
        }
        // The letter that takes the place of what was selected is undone with those after it.
        if sel.0 != sel.1 && format.is_empty() && s.chars().count() <= 2 && !s.contains(['\n', '\u{c}', '\u{b}']) {
            if let Some(u) = self.done.last_mut().filter(|u| u.id >= mark) {
                u.opened = true;
                self.first_words = u.id;
            }
        }
        let goes_on = last.is_some() || linked || sel.0 != sel.1 && format.is_empty() && s.chars().count() <= 2;
        let ends = goes_on && self.place(r.1.p).is_ok_and(|(_, _, p)| leaves_link(&p, &self.fonts(r.1.p), r.1.i));
        self.over_link = ends.then_some((r.1, false));
        Ok(r)
    }
    /// Pastes text: each line is a paragraph.
    pub fn paste_text(&mut self, sel: Selection, s: &str) -> R<Selection> {
        let s: String = s.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        if !s.contains('\n') {
            return self.write(sel, &s, &[]);
        }
        if self.ranges_of(sel).is_some() {
            return self.as_one(|e| e.emptied(sel)?.map_or(Ok(sel), |d| e.paste_text(d, &s)));
        }
        self.step(sel, false, |e| {
            let look = e.look_of(sel);
            let a = e.delete_before(sel)?;
            e.reread()?;
            let f = e.fonts(a.p);
            let (pp, i, mut x) = e.place(a.p)?;
            let rpr = look.unwrap_or_else(|| format_at(&x, &f, a.i));
            let v: Vec<&str> = s.split('\n').collect();
            let (line, start) = (e.line_of(a.p), e.all_struck_before(&f, a.i));
            let mut end = e.split_at_pos(&mut x, &f, a.i);
            e.as_what_follows(&mut x);
            let format = x.child("pPr").cloned();
            let mut new_ones = vec![];
            if !v[0].is_empty() {
                let t = e.pasted_run(v[0], rpr.as_ref());
                x.children.push(Child::E(t));
            }
            for l in &v[1..v.len() - 1] {
                let mut n = e.e("p", &[]);
                if let Some(q) = x.child("pPr") {
                    let q = e.tree.copy(q);
                    n.children.push(Child::E(q));
                }
                if !l.is_empty() {
                    let t = e.pasted_run(l, rpr.as_ref());
                    n.children.push(Child::E(t));
                }
                if e.doc.track_changes {
                    e.mark_paragraph(&mut n, "ins");
                }
                new_ones.push(Child::E(n));
            }
            let u = v[v.len() - 1];
            if !u.is_empty() {
                let t = e.pasted_run(u, rpr.as_ref());
                end.children.insert(after_ppr(&end), Child::E(t));
            }
            let d = TextPos { p: end.id, i: u.len() as u32 };
            if e.doc.track_changes {
                e.mark_paragraph(&mut x, "ins");
            }
            e.touched.insert(x.id);
            new_ones.insert(0, Child::E(x));
            new_ones.push(Child::E(end));
            e.subst(pp, i, 1, new_ones);
            if !start {
                e.line_as(sel, &line, format)?;
            }
            Ok((d, d))
        })
    }
    /// Enter: splits the paragraph, or leaves the list if it is empty.
    pub fn split(&mut self, sel: Selection) -> R<Selection> {
        // At the start of the text, what floats beside it goes on with it.
        let start = self.past_floats(sel.0, -1);
        let sel = if sel.0 == sel.1 && start.i == 0 && sel.0.i < self.len(sel.0.p) { (start, start) } else { sel };
        if sel.0 == sel.1 && self.paragraph(sel.0.p).is_some_and(|p| p.prop.num.is_some()) {
            // Empty, or with nothing in it that is not struck out.
            let line = self.line_of(self.line_start(sel.0.p));
            if line.iter().all(|p| self.struck(*p, 0)) {
                // From the inside of a list it goes out one level at a time, as in Word and LibreOffice.
                let inside = self.paragraph(sel.0.p).and_then(|p| p.prop.num).is_some_and(|n| n.1 > 0);
                let f = if inside && self.has_own_list(sel.0.p) { ParaFormat::Level(-1) } else { ParaFormat::List(None) };
                return self.paragraphs_with(self.whole_line(&line), &f).map(|_| sel);
            }
        }
        self.split_into(sel, false)
    }
    /// Its list is its own, not that of its style, so its level can be changed.
    fn has_own_list(&self, p: u32) -> bool {
        self.root(p).find(p).and_then(|x| x.child("pPr")?.child("numPr")).is_some_and(|n| n.child("ilvl").is_some())
    }
    fn all_struck_before(&self, f: &[Font], i: u32) -> bool {
        runs(f).all(|(a, x)| x.deleted || x.len == 0 || a >= i)
    }
    /// The start of the paragraph, if all there is between it and a place is struck out.
    fn at_the_start(&self, s: TextPos) -> TextPos {
        if self.doc.track_changes && s.i > 0 && self.all_struck_before(&self.fonts(s.p), s.i) { TextPos { i: 0, ..s } } else { s }
    }
    /// Nothing in it from a place on that is not struck out.
    fn struck(&self, p: u32, from: u32) -> bool {
        runs(&self.fonts(p)).all(|(a, x)| x.deleted || a + x.len <= from.max(a))
    }
    /// A paragraph and those it will be one with when the marks that are deleted go.
    fn line_of(&self, p: u32) -> Vec<u32> {
        let mut v = vec![p];
        while let Some(next) = v.last().filter(|p| self.doc.has_changes && self.mark_is_deleted(**p)).and_then(|p| self.story_neighbor(*p, 1)) {
            v.push(next);
        }
        v
    }
    /// The first of the paragraphs that one goes on from, as the marks between them are deleted.
    fn line_start(&self, mut p: u32) -> u32 {
        while let Some(q) = self.story_neighbor(p, -1).filter(|q| self.doc.has_changes && self.mark_is_deleted(*q)) {
            p = q;
        }
        p
    }
    /// Something that is not struck out is before a paragraph, in its line.
    fn seen_before(&self, mut p: u32) -> bool {
        while let Some(q) = self.story_neighbor(p, -1).filter(|q| self.doc.has_changes && self.mark_is_deleted(*q)) {
            if !self.struck(q, 0) {
                return true;
            }
            p = q;
        }
        false
    }
    /// The one that gives its format to the line of a paragraph: that which has something not struck
    /// out.
    fn shown_as(&self, p: u32) -> u32 {
        if self.doc.has_changes { self.line_of(p).into_iter().find(|p| !self.struck(*p, 0)).unwrap_or(p) } else { p }
    }
    fn whole_line(&self, v: &[u32]) -> Selection {
        let (a, b) = (v[0], v[v.len() - 1]);
        (TextPos { p: a, i: 0 }, TextPos { p: b, i: self.len(b) })
    }
    /// Page break: it ends its paragraph, and what follows the cursor is another at the top of the next page, so that
    /// its style and format do not reach what stays before. Inside a table, a break in the text.
    pub fn page_break(&mut self, sel: Selection) -> R<Selection> {
        if !self.in_body(sel.1.p) || self.in_table(sel.0.p) || self.in_table(sel.1.p) || self.typing_form(sel.1, true).is_some() {
            return self.write(sel, "\u{c}", &[]);
        }
        self.split_into(sel, true)
    }
    fn split_into(&mut self, sel: Selection, page: bool) -> R<Selection> {
        self.step(sel, false, |e| {
            let look = e.look_of(sel);
            let a = e.delete_before(sel)?;
            e.reread()?;
            let mut at = a.i;
            if page {
                let f = e.fonts(a.p);
                let (pp, i, mut x) = e.place(a.p)?;
                at = e.insert_as(&mut x, &f, a.i, "\u{c}", look) + 1;
                e.set_paragraph(pp, i, x);
                e.reread()?;
            }
            let f = e.fonts(a.p);
            let style = e.paragraph(a.p).map(|p| p.prop.style.clone()).unwrap_or_default();
            let (pp, i, mut x) = e.place(a.p)?;
            let mut d = e.split_at_pos(&mut x, &f, at);
            let line = e.line_of(a.p);
            let more = !e.struck(a.p, at) || line[1..].iter().any(|p| !e.struck(*p, 0));
            let start = e.all_struck_before(&f, a.i);
            e.as_what_follows(&mut x);
            let format = x.child("pPr").cloned();
            // The break alone before a heading or a list is neither.
            if page && start {
                e.new_format(&mut x, None);
            }
            // After a heading, normal text follows.
            if !start && !more {
                if let Some(next) = e.next_style(&style) {
                    let sect_pr = d.child("pPr").and_then(|p| p.child("sectPr")).cloned();
                    let marks = changes::marks_of(d.child("pPr"));
                    let old = d.child("pPr").cloned();
                    d.remove("pPr");
                    let mut q = e.e("pPr", &[]);
                    let s = e.e("pStyle", &[("val", &next)]);
                    q.children.push(Child::E(s));
                    if !marks.is_empty() {
                        let mut r = e.e("rPr", &[]);
                        r.children = marks;
                        q.children.push(Child::E(r));
                    }
                    q.children.extend(sect_pr.map(Child::E));
                    if e.doc.track_changes && resolve::emptied(&x, false) {
                        // Without what is new it is all there is.
                        let old = old.unwrap_or_else(|| e.e("pPr", &[]));
                        e.note_format(&mut q, old);
                    }
                    d.children.insert(0, Child::E(q));
                }
            }
            let s = TextPos { p: d.id, i: 0 };
            if e.doc.track_changes {
                e.mark_paragraph(&mut x, "ins");
            }
            e.touched.insert(x.id);
            e.subst(pp, i, 1, vec![Child::E(x), Child::E(d)]);
            if !start {
                e.line_as(sel, &line, format)?;
            }
            Ok((s, s))
        })
    }
    /// Copies the selection with its format, if it is all in one place.
    pub fn copy(&self, sel: Selection) -> Option<Clip> {
        let mut r = self.copy_verbatim(sel)?;
        r.3 = self.sections_taken(sel, &r);
        r.0 = tracked_blocks::joined(r.0);
        for p in [sel.0.p, sel.1.p] {
            if let (Some(e), Ok((_, _, was))) = (r.0.iter_mut().find(|e| e.id == p), self.place(p)) {
                comments::whole_comments(&was, e);
            }
        }
        // Deleted text is not copied, and inserted text becomes normal text.
        for e in &mut r.0 {
            tracked_blocks::join_cells(e);
            clear_changes(e);
            // The number of the note it was in is of that note.
            e.walk_mut(&mut |x| if x.is("r") {
                x.children.retain(|h| !matches!(h, Child::E(y) if matches!(y.local(), "footnoteRef" | "endnoteRef")));
            });
        }
        whole_text::whole_fields(&mut r.0);
        Some(r)
    }
    fn copy_verbatim(&self, sel: Selection) -> Option<Clip> {
        let (a, b) = self.normalized(sel);
        let ((pa, ia, mut ea), (pb, ib, mut eb)) = (self.place(a.p).ok()?, self.place(b.p).ok()?);
        let (fa, fb) = (self.fonts(a.p), self.fonts(b.p));
        if a.p == b.p {
            drop_marks(&mut ea, &fa, (a.i, b.i), Taken::Only, false);
            delete_in(&mut ea, &fa, b.i, len(&fa));
            delete_in(&mut ea, &fa, 0, a.i);
            return Some(Clip(vec![ea], self.part_at(a.p), a.i > 0 || b.i < len(&fa), vec![]));
        }
        if pa != pb {
            return self.copy_cells(sel).or_else(|| self.copy_across(a, b));
        }
        drop_marks(&mut ea, &fa, (a.i, len(&fa)), Taken::First, false);
        delete_in(&mut ea, &fa, 0, a.i);
        drop_marks(&mut eb, &fb, (0, b.i), Taken::Last, false);
        delete_in(&mut eb, &fb, b.i, len(&fb));
        let middle = self.root(pa).find(pa)?.children[ia + 1..ib].iter().filter_map(|h| if let Child::E(e) = h { Some(e.clone()) } else { None });
        let mut v = vec![ea];
        v.extend(middle);
        v.push(eb);
        Some(Clip(v, self.part_at(a.p), true, vec![]))
    }
    pub fn paste(&mut self, sel: Selection, r: &Clip) -> R<Selection> {
        if self.ranges_of(sel).is_some() {
            return self.as_one(|e| e.emptied(sel)?.map_or(Ok(sel), |d| e.paste(d, r)));
        }
        let to = self.part_at(sel.1.p);
        let carried;
        let r = if to == r.1 {
            r
        } else {
            carried = self.carried(r, &to)?;
            &carried
        };
        if let [t] = &r.0[..] {
            if t.is("tbl") {
                return self.paste_cells(sel, t);
            }
        }
        let sections = self.takes_sections(sel, r);
        if sections && sel.0.p != sel.1.p {
            // Those that are replaced go first, as when they are deleted.
            return self.as_one(|e| e.delete(sel).and_then(|s| e.paste(s, r)));
        }
        self.step(sel, false, |e| {
            let a = if sel.0.p != sel.1.p && r.0.len() > 1 || r.0.iter().take(2).any(|x| x.is("tbl")) { e.delete_for_blocks(sel)? } else { e.delete_before(sel)? };
            e.reread()?;
            let a = if r.0.len() > 1 && r.0.iter().take(2).find(|x| !resolve::is_empty(x)).is_some_and(|x| x.is("tbl")) { e.at_the_start(a) } else { a };
            let f = e.fonts(a.p);
            let (pp, i, mut x) = e.place(a.p)?;
            let v: Vec<Elem> = r.0.iter().map(|y| e.tree.copy(y)).collect();
            let taken: section_moves::Taken = if sections { r.3.iter().filter_map(|(id, s)| Some((v[r.0.iter().position(|y| y.id == *id)?].id, s.clone()))).collect() } else { vec![] };
            let mut v: Vec<Elem> = v.into_iter().flat_map(named_sections::without_sections).collect();
            e.names_to_move(&mut v, true);
            e.make_own(&mut v, a.p)?;
            if !taken.is_empty() {
                return e.paste_with_sections(a, v, taken, r.0[0].id == 0);
            }
            if e.doc.track_changes {
                let open = v.len() == 1 || v.last().is_some_and(|x| x.is("p"));
                e.mark_pasted(&mut v, open);
            }
            let line = e.line_of(a.p);
            // If there is something in it, and after the cursor.
            let rest = !e.struck(a.p, a.i) || line[1..].iter().any(|p| !e.struck(*p, 0));
            let bare_line = !rest && e.struck(a.p, 0);
            let mut end = e.split_at_pos(&mut x, &f, a.i);
            e.touched.insert(x.id);
            let n = v.len();
            let mut last = v.pop().ok_or("no hay nada que pegar")?;
            if n == 1 {
                // Within the same paragraph.
                let format = last.child("pPr").cloned().filter(|_| !r.2 && bare_line);
                last.remove("pPr");
                x.children.append(&mut last.children);
                if let Some(mut q) = format {
                    // A whole paragraph on an empty line is still a heading, or of its list.
                    q.remove("sectPr");
                    let old = x.child("pPr").cloned();
                    x.remove("pPr");
                    x.children.insert(0, Child::E(q));
                    e.same_mark(&mut x, old);
                }
                let mark = x.id;
                let empty = a.i >= len(&f);
                let mut one = x;
                e.join_at(&mut one, &mut end, false, empty);
                e.subst(pp, i, 1, vec![Child::E(one)]);
                e.reread()?;
                let t = e.len(mark) - (len(&f) - a.i);
                return Ok((TextPos { p: mark, i: t }, TextPos { p: mark, i: t }));
            }
            e.as_what_follows(&mut x);
            let mut first = v.remove(0);
            // All there is before is struck out: the format is that of the pasted one, and that it was
            // another is told.
            let empty = e.all_struck_before(&f, a.i);
            let was = x.child("pPr").cloned();
            e.join_at(&mut x, &mut first, empty, false);
            if e.doc.track_changes && empty && !resolve::emptied(&x, false) {
                let was = was.unwrap_or_else(|| e.e("pPr", &[]));
                if let Some(q) = x.child_mut("pPr") {
                    e.note_format(q, was);
                }
            }
            if e.doc.track_changes {
                e.mark_paragraph(&mut x, "ins");
            }
            let mark = last.id;
            let remaining = len(&f) - a.i;
            // Without its mark, the last one joins the one it falls in, unless there was nothing there.
            let joins = r.2 && !bare_line;
            let old = end.child("pPr").cloned();
            e.join_at(&mut last, &mut end, joins, !joins && !rest);
            e.same_mark(&mut last, old);
            // It would have been that of all that follows.
            let format = last.child("pPr").cloned();
            let given = !joins || !empty;
            // A table goes where the empty line was, and not after it.
            // But two tables with nothing between them would be one.
            let below_table = i > 0 && matches!(e.root(pp).find(pp).and_then(|q| q.children.get(i - 1)), Some(Child::E(t)) if t.is("tbl"));
            let below_deleted = e.doc.track_changes && i > 0 && matches!(e.root(pp).find(pp).and_then(|q| q.children.get(i - 1)), Some(Child::E(t)) if whole_text::struck_table(t));
            if below_deleted && a.i == 0 && v.first().is_some_and(|t| t.is("tbl")) && !x.elems().any(|e| !e.is("pPr")) {
                // Only until that table goes, or this one.
                e.mark_paragraph(&mut x, "del");
            }
            let bare = a.i == 0 && !below_table && v.first().is_some_and(|t| t.is("tbl")) && !x.elems().any(|e| !e.is("pPr"));
            let mut new_ones = if bare { vec![] } else { vec![Child::E(x)] };
            new_ones.extend(v.into_iter().map(Child::E));
            new_ones.push(Child::E(last));
            e.subst(pp, i, 1, new_ones);
            if given {
                e.line_as(sel, &line, format)?;
            }
            e.reread()?;
            let s = TextPos { p: mark, i: e.len(mark) - remaining };
            Ok((s, s))
        })
    }
    /// Replaces each occurrence of a text. With `only`, the one that starts there.
    pub fn replace(&mut self, de: &str, a: &str, only: Option<TextPos>, sel: Selection) -> R<(usize, Selection)> {
        let pattern = search::Pattern::lines(de, self.search).map_err(|_| "la expresión regular no es válida")?;
        let a = &*search::replacement(a, self.search.regex);
        if pattern.across() || pattern.blank() || a.contains(search::PARAGRAPH) {
            return self.replace_across(&pattern, a, only, sel);
        }
        let (mut n, pattern) = (0, &pattern);
        let look = self.new_look()?;
        let s = self.step(sel, false, |e| {
            let mut end = sel;
            let locked = if only.is_none() { e.protected_paragraphs() } else { HashSet::new() };
            let mut places: Vec<(u32, Vec<(usize, usize, String)>)> = vec![];
            for p in only.map_or_else(|| e.ids.clone(), |s| vec![s.p]) {
                if places.last().is_some_and(|x| x.0 == p) {
                    continue;
                }
                places.clear();
                let mut again = 0;
                if locked.contains(&p) {
                    continue;
                }
                let cap = if pattern.no_text() { None } else { e.cap_and_rest(p, only.is_some()).filter(|(c, r)| !locked.contains(c) && !locked.contains(r)) };
                if let Some(parts) = cap {
                    (places, again) = e.replacements_past_cap(parts, pattern, a, only, a.is_empty() && !look.is_empty());
                    for (p, v) in &mut places {
                        again += e.add_split(*p, &e.logical(*p), pattern, a, only, v);
                    }
                } else {
                    let t = e.logical(p);
                    // Each place with its own replacement: `$1` and `&` differ from one to the next.
                    let mut v = if pattern.no_text() { e.whole_stretches(p, &t, a) } else { pattern.replacements(&t, a) };
                    e.keep_within(p, &t, &mut v, pattern.no_text());
                    if let Some(s) = only {
                        v.retain(|x| x.0 == s.i as usize);
                    }
                    // What somebody deleted would be there again.
                    if e.doc.has_changes {
                        let f = e.fonts(p);
                        let gone: Vec<_> = runs(&f).filter(|(_, x)| x.deleted && x.len > 0).map(|(a, x)| (a as usize, (a + x.len) as usize)).collect();
                        v.retain(|x| !gone.iter().any(|g| x.0 < g.1 && g.0 < x.1));
                    }
                    e.keep_format(p, &mut v);
                    again += e.add_split(p, &t, pattern, a, only, &mut v);
                    places.push((p, v));
                }
                for (p, v) in &places {
                    let (p, v) = (*p, v);
                    if v.is_empty() {
                        continue;
                    }
                    let mut f = e.fonts(p);
                    let (pp, i, mut x) = e.place(p)?;
                    let only_look = a.is_empty() && !look.is_empty();
                    e.put_look(&mut x, &mut f, v, &look);
                    if only_look {
                        n += v.len();
                        if only.is_some() {
                            let q = TextPos { p, i: v[0].1 as u32 };
                            end = (q, q);
                        }
                        e.set_paragraph(pp, i, x);
                        continue;
                    }
                    // Back to front: the earlier positions remain valid. Those that only change some text go
                    // together, after the others.
                    let (inside, others) = if e.doc.track_changes { (vec![], (0..v.len()).collect()) } else { many::sort_out(&x, &f, &v) };
                    let mut grown: Vec<(u32, i64)> = inside.iter().flat_map(|y| &y.changes).map(|y| (v[y.2].1 as u32, v[y.2].2.len() as i64 - (y.1 - y.0) as i64)).collect();
                    n += grown.len();
                    // Of each one, how much is gone and where the new text is.
                    let mut done: Vec<Done> = v.iter().map(|x| Done { from: x.0 as u32, to: x.1 as u32, at: 0, gone: (x.1 - x.0) as u32, len: x.2.len() as u32 }).collect();
                    let spots: Vec<(u32, u32)> = others.iter().map(|k| (v[*k].0 as u32, v[*k].1 as u32)).collect();
                    e.by_windows(&mut x, &mut f.clone(), &spots, true, &mut |e, x, f, at, which| {
                        for k in which.rev().map(|k| others[k]) {
                            let (d, h, a) = &v[k];
                            let (d, h) = (*d as u32 - at, *h as u32 - at);
                            let (removed, to) = if a.is_empty() && e.doc.track_changes {
                                (e.strike_at(x, &mut f.clone(), d, h), d)
                            } else if a.is_empty() {
                                // An emptied part is not an emptied paragraph: its mark stays.
                                let mark = x.child("pPr").filter(|_| spots.len() > 1).cloned();
                                delete_in(x, f, d, h);
                                if let (Some(m), Some(q)) = (mark, x.child_mut("pPr")) {
                                    *q = m;
                                }
                                (h - d, d)
                            } else {
                                e.replace_in(x, f, d, h, a)
                            };
                            (done[k].gone, done[k].at) = (removed, to.saturating_sub(d));
                            // What is struck out is still there.
                            grown.push((h + at, a.len() as i64 - removed as i64));
                            n += 1;
                        }
                    });
                    if !inside.is_empty() {
                        many::replace_inside(&mut x, inside, &v);
                    }
                    e.move_within(p, &grown);
                    if only.is_some() {
                        let q = TextPos { p, i: done.first().map_or(0, |x| x.from + x.at + x.len) };
                        end = (q, q);
                    } else if end.1.p == p {
                        end.1.i = carried_along(&done, end.1.i);
                    }
                    // Nothing left of a drop cap: it is not there, instead of being an empty line.
                    if places.len() == 2 && p == places[0].0 && !e.doc.track_changes && crate::compare::resolve::is_empty(&x) {
                        e.subst(pp, i, 1, vec![]);
                        end = (TextPos { p: places[1].0, i: 0 }, TextPos { p: places[1].0, i: 0 });
                        continue;
                    }
                    e.set_paragraph(pp, i, x);
                }
                n -= again;
            }
            // Where the look or the place of what is found matters, only the text is looked at.
            if only.is_none() && !pattern.no_text() && e.format.empty() && e.within.is_none() {
                n += e.replace_in_arts(pattern, a, &locked)?;
            }
            if only.is_none() {
                // The cursor stays in the text where it was.
                e.reread()?;
                let (q, t) = (end.1, e.logical(end.1.p));
                let i = (0..=(q.i as usize).min(t.len())).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0);
                end = (TextPos { i: i as u32, ..q }, TextPos { i: i as u32, ..q });
            }
            Ok(end)
        })?;
        Ok((n, s))
    }

    // ---------- Format ----------

    fn rpr(&mut self, r: &mut Elem, order: &[&str]) {
        if r.child("rPr").is_none() {
            let e = self.e("rPr", &[]);
            if order.is_empty() { r.children.insert(0, Child::E(e)) } else { insert(r, e, order) }
        }
    }
    fn character(&mut self, r: &mut Elem, v: &[CharFormat]) {
        let on = |b: bool| if b { "1" } else { "0" };
        for x in v {
            let mut set = |names: &[&str], a: &[(&str, &str)]| {
                for n in names {
                    r.remove(n);
                    let e = self.e(n, a);
                    insert(r, e, R_ORDER);
                }
            };
            match x {
                CharFormat::Bold(b) => set(&["b", "bCs"], &[("val", on(*b))]),
                CharFormat::Italic(b) => set(&["i", "iCs"], &[("val", on(*b))]),
                CharFormat::Underline(b) => set(&["u"], &[("val", if *b { "single" } else { "none" })]),
                CharFormat::Strike(b) => {
                    set(&["strike"], &[("val", on(*b))]);
                    set(&["dstrike"], &[("val", "0")]);
                }
                CharFormat::DoubleStrike(b) => {
                    set(&["dstrike"], &[("val", on(*b))]);
                    set(&["strike"], &[("val", "0")]);
                }
                CharFormat::UnderlineKind(None, _) => set(&["u"], &[("val", "none")]),
                CharFormat::UnderlineKind(Some(k), c) => {
                    set(&["u"], &[("val", line_name(*k))]);
                    if let Some(e) = r.child_mut("u") {
                        self.paint(e, "color", *c);
                    }
                }
                CharFormat::Overline(l) => {
                    r.remove("overline");
                    let (k, c) = l.map_or(("none", None), |l| (line_name(l.0), l.1));
                    let mut e = self.tree.new("ro:overline");
                    // Declared here, so that it can go to any other document.
                    e.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                    e.set_attr(&format!("{}:val", self.pre), k);
                    if let Some(c) = c {
                        e.set_attr(&format!("{}:color", self.pre), &format!("{:06X}", c & 0xFF_FFFF));
                    }
                    insert(r, e, R_ORDER);
                }
                // One rules out the other.
                CharFormat::Caps(b) => {
                    set(&["caps"], &[("val", on(*b))]);
                    set(&["smallCaps"], &[("val", "0")]);
                }
                CharFormat::SmallCaps(b) => {
                    set(&["smallCaps"], &[("val", on(*b))]);
                    set(&["caps"], &[("val", "0")]);
                }
                CharFormat::Hidden(b) => set(&["vanish"], &[("val", on(*b))]),
                CharFormat::Position(n) => set(&["vertAlign"], &[("val", ["subscript", "baseline", "superscript"][(n.signum() + 1) as usize])]),
                CharFormat::Raise(p) => set(&["position"], &[("val", &((p * 2.).round().clamp(-3276., 3276.) as i32).to_string())]),
                CharFormat::Spacing(p) => set(&["spacing"], &[("val", &((p * 20.).round().clamp(-31680., 31680.) as i32).to_string())]),
                CharFormat::Stretch(p) => set(&["w"], &[("val", &(*p).clamp(*STRETCHES.start(), *STRETCHES.end()).to_string())]),
                CharFormat::Outline(b) => set(&["outline"], &[("val", on(*b))]),
                CharFormat::Shadow(b) => set(&["shadow"], &[("val", on(*b))]),
                CharFormat::Relief(n) => {
                    set(&["emboss"], &[("val", on(*n > 0))]);
                    set(&["imprint"], &[("val", on(*n < 0))]);
                }
                CharFormat::Border(None) => set(&["bdr"], &[("val", "none")]),
                CharFormat::Border(Some(l)) => {
                    let (kind, thickness) = match l.style {
                        BorderStyle::Simple => ("single", l.thickness),
                        // Word says how thick each of its lines is.
                        BorderStyle::Double => ("double", l.thickness),
                        BorderStyle::Points => ("dotted", l.thickness),
                        BorderStyle::Dashed => ("dashed", l.thickness),
                    };
                    let (thickness, space) = (((thickness * 8.).round().clamp(2., 96.) as u32).to_string(), (l.space.round().clamp(0., 31.) as u32).to_string());
                    set(&["bdr"], &[("val", kind), ("sz", &thickness), ("space", &space), ("color", &format!("{:06X}", l.color))]);
                }
                CharFormat::Emphasis(k) => set(&["em"], &[("val", k.name())]),
                // `apply_format` has already said which size it is.
                CharFormat::Grow(_) => {}
                CharFormat::Size(t) => set(&["sz", "szCs"], &[("val", &((t * 2.).round().clamp(2., 3276.) as i32).to_string())]),
                CharFormat::Font(f) => {
                    let f = self.font_with_features(r, ooxml::typeface(f));
                    let e = self.e("rFonts", &[("ascii", f), ("hAnsi", f), ("eastAsia", f), ("cs", f)]);
                    r.remove("rFonts");
                    insert(r, e, R_ORDER);
                }
                CharFormat::Color(c) => {
                    r.remove("color");
                    let mut e = self.e("color", &[]);
                    self.paint(&mut e, "val", *c);
                    insert(r, e, R_ORDER);
                    self.recolored(r, *c);
                }
                CharFormat::Features(g, f) => self.ask_font(r, *g, f),
                CharFormat::Opacity(v, c) => self.fade(r, *v, *c),
                CharFormat::Turn(d, fit) => self.turn_letters(r, *d, *fit),
                CharFormat::Background(c) => {
                    r.remove("highlight");
                    r.remove("shd");
                    if c.is_some() {
                        let e = self.shaded(*c);
                        insert(r, e, R_ORDER);
                    }
                }
                CharFormat::Language(l) => {
                    r.remove("noProof");
                    if l == "zxx" {
                        let e = self.e("noProof", &[]);
                        insert(r, e, R_ORDER);
                    } else if !l.is_empty() {
                        // Those of Asian and right-to-left letters stay.
                        let pre = self.pre.clone();
                        match r.child_mut("lang") {
                            Some(e) => e.set_attr(&format!("{pre}:val"), l),
                            None => {
                                let e = self.e("lang", &[("val", l)]);
                                insert(r, e, R_ORDER);
                            }
                        }
                    } else if let Some(e) = r.child_mut("lang") {
                        e.remove_attr("val");
                        if e.attributes().is_empty() {
                            r.remove("lang");
                        }
                    }
                }
                CharFormat::Clear => r.children.retain(|h| matches!(h, Child::E(e) if matches!(e.local(), "lang" | "rtl" | "cs" | "rPrChange" | "ins" | "del" | "moveFrom" | "moveTo"))),
            }
        }
    }
    fn apply_format(&mut self, s: Selection, v: &[CharFormat]) -> R<()> {
        // Letters that do not say their colour are faded in the one they are seen in, not in that of the first ones.
        let faded = |f: &CharFormat| matches!(f, CharFormat::Opacity(..)) && !v.iter().any(|f| matches!(f, CharFormat::Color(_)));
        if !v.iter().any(|f| matches!(f, CharFormat::Grow(_)) || faded(f)) {
            return self.each_format(s, &mut |e, k, _| e.character(k, v));
        }
        // How far each size of the paragraph goes, and that of its mark.
        type Look = (f32, Option<u32>);
        let mut sizes: (u32, Vec<(u32, Look)>, Look) = (0, vec![], (11., None));
        self.each_format(s, &mut |e, k, (p, at)| {
            if sizes.0 != p {
                let Some(x) = e.paragraph(p) else { return };
                let ends = x.chunks.iter().scan(0, |end, c| {
                    *end += c.content.len() as u32;
                    Some((*end, (c.prop.size, c.prop.color)))
                });
                sizes = (p, ends.collect(), (x.end.size, x.end.color));
            }
            let now = at.and_then(|at| sizes.1.get(sizes.1.partition_point(|c| c.0 <= at))).map_or(sizes.2, |c| c.1);
            let own: Vec<CharFormat> = v.iter().map(|f| match f {
                CharFormat::Grow(d) => CharFormat::Size(ooxml::letter_sizes::step(now.0, *d)),
                CharFormat::Opacity(o, _) if faded(f) => CharFormat::Opacity(*o, now.1),
                _ => f.clone(),
            }).collect();
            e.character(k, &own);
        })
    }
    /// Goes over the character properties (`rPr`) of a selection, creating those missing. `change` is told
    /// the paragraph and the place in it, or none for its mark.
    fn each_format(&mut self, s: Selection, change: &mut dyn FnMut(&mut Self, &mut Elem, (u32, Option<u32>))) -> R<()> {
        for (p, parts) in self.pieces(s) {
            let mut f = self.fonts(p);
            let (pp, i, mut e) = self.place(p)?;
            let n = len(&f);
            let stretches: Vec<(u32, u32)> = parts.iter().map(|x| (x.0, n.min(x.1))).collect();
            self.by_windows(&mut e, &mut f, &stretches, false, &mut |s, e, f, at, which| {
                let stretches = &stretches[which];
                for (d, h) in stretches {
                    isolate(&mut s.tree, e, f, d - at);
                    isolate(&mut s.tree, e, f, h - at);
                }
                let mut finished = HashSet::new();
                let homes = many::Homes::of(e);
                let records = if s.doc.track_changes { s.not_own(e) } else { HashSet::new() };
                for (begin, x) in runs(f) {
                    // They go in order.
                    let k = stretches.partition_point(|q| q.1 - at < begin + x.len);
                    // What is struck out keeps the format it had.
                    if x.id == 0 || x.deleted && s.doc.track_changes || !stretches[k..].iter().take_while(|q| q.0 - at <= begin).any(|(_, h)| begin + x.len <= *h - at) {
                        continue;
                    }
                    for r in homes.runs_of(&x) {
                        let Some(r) = homes.find_mut(e, r).filter(|r| finished.insert(r.id)) else { continue };
                        s.rpr(r, &[]);
                        let old = r.child("rPr").filter(|_| records.contains(&r.id)).cloned();
                        if let Some(k) = r.child_mut("rPr") {
                            change(s, k, (p, Some(begin + at)));
                            if let Some(old) = old {
                                s.note_format(k, old);
                            }
                        }
                    }
                }
            });
            // The paragraph mark, if the whole paragraph is selected.
            if parts.iter().any(|x| x.2) {
                if e.child("pPr").is_none() {
                    let q = self.e("pPr", &[]);
                    e.children.insert(0, Child::E(q));
                }
                if let Some(q) = e.child_mut("pPr") {
                    self.rpr(q, PPR_ORDER);
                    if let Some(k) = q.child_mut("rPr") {
                        change(self, k, (p, None));
                    }
                }
            }
            self.set_paragraph(pp, i, e);
        }
        Ok(())
    }
    /// Section a paragraph is in.
    /// Body paragraph that decides another one's section: itself, the reference of its note
    /// or the first one of the section of its header or footer.
    pub(crate) fn of_body(&self, p: u32) -> u32 {
        if self.in_body(p) {
            return p;
        }
        if let Some(s) = self.note_reference(p) {
            return s.p;
        }
        for s in &self.doc.sections {
            let mut present = false;
            for z in s.headers.iter().chain(&s.footers).flatten() {
                paragraphs(z, &mut |x| present |= x.id == p);
            }
            if present {
                let mut id = None;
                paragraphs(&s.blocks, &mut |x| {
                    if id.is_none() && x.id != 0 && self.in_body(x.id) {
                        id = Some(x.id)
                    }
                });
                if let Some(i) = id {
                    return i;
                }
            }
        }
        p
    }
    pub fn section_of(&self, p: u32) -> usize {
        let p = self.of_body(p);
        let Some(k) = self.tree.root.path(p).and_then(|c| Some((*c.first()?, *c.get(1)?))) else { return 0 };
        let Some(Child::E(b)) = self.tree.root.children.get(k.0) else { return 0 };
        b.children[..k.1.min(b.children.len())].iter().filter(|h| matches!(h, Child::E(e) if e.child("pPr").is_some_and(|q| q.child("sectPr").is_some()))).count()
    }
    /// Changes the paper or the margins of the section at the cursor.
    pub fn page(&mut self, sel: Selection, what: ooxml::paper::Page) -> R<Selection> {
        use ooxml::paper::{Page, PAPERS};
        self.in_section(sel, |e, s| {
            let (size, mar) = (e.e("pgSz", &[("w", "11906"), ("h", "16838")]), e.e("pgMar", &[("top", "1440"), ("right", "1440"), ("bottom", "1440"), ("left", "1440"), ("header", "720"), ("footer", "720"), ("gutter", "0")]));
            for (k, following) in [(size, &["headerReference", "footerReference", "footnotePr", "endnotePr", "type"][..]), (mar, &["pgSz"])] {
                if s.child(k.local()).is_none() {
                    let i = s.children.iter().rposition(|h| matches!(h, Child::E(y) if following.contains(&y.local()))).map_or(0, |i| i + 1);
                    s.children.insert(i, Child::E(k));
                }
            }
            match what {
                Page::Rotated(g) => {
                    let t = s.child_mut("pgSz").ok_or("sección no válida")?;
                    rotate(t, g);
                }
                Page::Paper(n) => {
                    let t = s.child_mut("pgSz").ok_or("sección no válida")?;
                    let g = landscape(t);
                    let p = PAPERS[n as usize % PAPERS.len()];
                    t.remove_attr("code");
                    t.set_attr(&format!("{}:w", t.prefix()), &p.1.to_string());
                    t.set_attr(&format!("{}:h", t.prefix()), &p.2.to_string());
                    rotate(t, g);
                }
                Page::Margins(n) => {
                    let t = s.child_mut("pgMar").ok_or("sección no válida")?;
                    let p = ooxml::paper::margin_presets(false)[n as usize % 4];
                    for (k, v) in [("top", p.1), ("bottom", p.1), ("left", p.2), ("right", p.2)] {
                        t.set_attr(&format!("{}:{k}", t.prefix()), &v.to_string());
                    }
                }
                _ => return Err("eso es solo para hojas de cálculo".into()),
            }
            Ok(())
        })
    }
    /// Puts a new header or footer, with these paragraphs, in the section at the cursor, for a kind of page.
    pub(super) fn put_header(&mut self, sel: Selection, footer: bool, pages: header_text::Pages, paragraphs: &str) -> R<Selection> {
        let (root, name, kind) = if footer { ("ftr", "pie", "footer") } else { ("hdr", "encabezado", "header") };
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| !self.q.exists(&format!("{dir}/{name}{n}.xml"))).unwrap_or(1);
        let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{root} xmlns:w=\"{W}\">{paragraphs}</w:{root}>");
        self.q.refresh();
        let part = self.part.clone();
        let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml");
        let rel = ooxml::parts::add_part(&mut self.q, &part, &format!("{dir}/{name}{n}.xml"), x.into_bytes(), kind, &mime).map_err(err)?;
        self.load_part(&format!("{dir}/{name}{n}.xml"));
        let first = self.doc.sections.get(self.section_of(sel.1.p)).is_some_and(|s| (if footer { &s.footers } else { &s.headers }).iter().all(Option::is_none));
        self.in_section(sel, |e, s| {
            if first {
                e.off_the_edge(s, footer);
            }
            let which = format!("{kind}Reference");
            s.children.retain(|h| !matches!(h, Child::E(x) if x.is(&which) && pages.are(x.attr("type").as_deref())));
            let x = e.xml(&format!("<w:{which} xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"{}\" r:id=\"{rel}\"/>", pages.name()));
            s.children.insert(0, Child::E(x));
            Ok(())
        })
    }
    /// LibreOffice writes a distance of zero if there is no header or footer: a new one would be at the very
    /// edge of the paper, where printers do not reach.
    fn off_the_edge(&self, s: &mut Elem, footer: bool) {
        let kind = if footer { "footer" } else { "header" };
        if let Some(m) = s.child_mut("pgMar").filter(|m| m.attr(kind).as_deref() == Some("0")) {
            let margin = m.attr(if footer { "bottom" } else { "top" }).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0).abs();
            m.set_attr(&format!("{}:{kind}", self.pre), &(margin / 2).min(708).to_string());
        }
    }
    /// The section at the cursor takes its header or footer for a kind of page from the one before.
    pub(super) fn inherit_header(&mut self, sel: Selection, footer: bool, pages: header_text::Pages) -> R<Selection> {
        let which = if footer { "footerReference" } else { "headerReference" };
        self.in_section(sel, |_, s| {
            s.children.retain(|h| !matches!(h, Child::E(x) if x.is(which) && pages.are(x.attr("type").as_deref())));
            Ok(())
        })
    }
    /// Changes the properties of the section at the cursor.
    fn in_section(&mut self, sel: Selection, f: impl FnOnce(&mut Self, &mut Elem) -> R<()>) -> R<Selection> {
        self.step(sel, false, |e| {
            e.not_recorded();
            let c = e.tree.root.path(e.of_body(sel.1.p)).ok_or("no se encuentra el párrafo")?;
            let body = e.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
            let (id, from) = (body.id, c.get(1).copied().unwrap_or(0));
            // The first definition from there on wins; the last one is the document's.
            let end = |h: &Child| matches!(h, Child::E(x) if x.is("sectPr") || x.is("p") && x.child("pPr").is_some_and(|q| q.child("sectPr").is_some()));
            let (i, n, mut x) = match body.children.iter().enumerate().skip(from).find(|h| end(h.1)) {
                Some((i, Child::E(x))) => (i, 1, x.clone()),
                _ => (body.children.len(), 0, e.e("sectPr", &[])),
            };
            let s = if x.is("sectPr") { Some(&mut x) } else { x.child_mut("pPr").and_then(|q| q.child_mut("sectPr")) }.ok_or("sección no válida")?;
            f(e, s)?;
            e.subst(id, i, n, vec![Child::E(x)]);
            Ok(sel)
        })
    }
    pub fn format_value(&mut self, sel: Selection, v: &[CharFormat]) -> R<Selection> {
        // What is hidden is no longer in the text: the selection would be of what comes after it.
        let after = if v.iter().any(|f| matches!(f, CharFormat::Hidden(true))) && sel.0 != sel.1 {
            let all = self.ranges_of(sel).unwrap_or_default().into_iter().chain([sel]).map(|s| self.normalized(s).0);
            let first = all.min_by_key(|s| (self.order.get(&s.p).copied(), s.i)).unwrap_or(sel.0);
            (first, first)
        } else {
            sel
        };
        self.step(sel, false, |e| e.apply_format(sel, v).map(|_| after))
    }
    pub fn paragraphs_with(&mut self, sel: Selection, f: &ParaFormat) -> R<Selection> {
        let style = if let ParaFormat::Style(k) = f { Some(self.style_id(k)?) } else { None };
        let mut v = self.selected_paragraphs(sel);
        let caps = if let ParaFormat::List(Some(_)) = f { self.drop_covered(&mut v) } else { vec![] };
        let several = v.len() > 1;
        let num = match f {
            ParaFormat::List(Some(n)) => Some(self.list(*n, v.first().copied())?),
            _ => None,
        };
        let of_lists = if let ParaFormat::List(n) = f { self.list_style(v.first().copied(), n.is_some())? } else { None };
        self.step(sel, false, |e| {
            if num.is_some() {
                e.dress_caps(caps, &of_lists)?;
            }
            for p in v {
                let level = e.paragraph(p).and_then(|x| x.prop.num).map(|n| n.1 as i32);
                let from_style = e.paragraph(p).is_some_and(|x| x.prop.num.is_some());
                let now = if matches!(f, ParaFormat::Change(_)) { e.paragraph(p).map(|x| x.prop.clone()).unwrap_or_default() } else { PropP::default() };
                let (pp, i, mut x) = e.place(p)?;
                if x.child("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.children.insert(0, Child::E(q));
                }
                let old = x.child("pPr").filter(|_| e.doc.track_changes && !e.is_new(&x)).cloned();
                // With the rest of its paragraph, a drop cap goes on being as tall as its lines.
                let cap = several && lists::is_drop_cap(&x);
                let Some(q) = x.child_mut("pPr") else { continue };
                let room = q.child("spacing").filter(|_| cap).cloned();
                match f {
                    ParaFormat::Align(a) => {
                        q.remove("jc");
                        let k = e.aligned(*a);
                        insert(q, k, PPR_ORDER);
                    }
                    ParaFormat::Style(_) => {
                        e.put_style(&mut x, style.as_deref().unwrap_or(""));
                    }
                    ParaFormat::List(_) => {
                        let had = q.remove("numPr");
                        q.remove("ind");
                        if let Some(s) = &of_lists {
                            s.put(e, q, num.is_some());
                        }
                        // Zero cancels the list the style sets.
                        if let Some(n) = num.or((!had && from_style).then_some(0)) {
                            let mut k = e.e("numPr", &[]);
                            let l = e.e("ilvl", &[("val", &level.unwrap_or(0).to_string())]);
                            let m = e.e("numId", &[("val", &n.to_string())]);
                            k.children = vec![Child::E(l), Child::E(m)];
                            insert(q, k, PPR_ORDER);
                        }
                    }
                    ParaFormat::Level(d) => {
                        if let Some(n) = level {
                            let t = (n + d).clamp(0, 8).to_string();
                            if let Some(k) = q.child_mut("numPr") {
                                k.remove("ilvl");
                                let l = e.e("ilvl", &[("val", &t)]);
                                k.children.insert(0, Child::E(l));
                            }
                            q.remove("ind");
                        } else {
                            let s = e.doc_indent(p) + *d as f32 * 35.4;
                            let mut k = q.child("ind").cloned().unwrap_or_else(|| e.e("ind", &[]));
                            q.remove("ind");
                            k.remove_attr("start");
                            k.set_attr(&format!("{}:left", e.pre), &((s.max(0.) * 20.).round() as i32).to_string());
                            insert(q, k, PPR_ORDER);
                        }
                    }
                    ParaFormat::Change(d) => e.change_ppr(q, d, &now),
                    ParaFormat::LineSpacing(m) => {
                        let mut k = q.child("spacing").cloned().unwrap_or_else(|| e.e("spacing", &[]));
                        q.remove("spacing");
                        k.set_attr(&format!("{}:line", e.pre), &((m * 240.).round() as i32).to_string());
                        k.set_attr(&format!("{}:lineRule", e.pre), "auto");
                        insert(q, k, PPR_ORDER);
                    }
                }
                if let Some((q, room)) = x.child_mut("pPr").zip(room) {
                    q.remove("spacing");
                    insert(q, room, PPR_ORDER);
                }
                if let Some((q, old)) = x.child_mut("pPr").zip(old) {
                    e.note_format(q, old);
                }
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }
    fn doc_indent(&self, p: u32) -> f32 {
        self.paragraph(p).map_or(0., |x| x.prop.left)
    }

    // ---------- Styles and lists ----------

    fn part_of(&mut self, kind: &str) -> Option<String> {
        self.q.relationships(&self.part).into_values().find(|r| r.kind == kind).map(|r| r.target)
    }
    fn read_part(&mut self, kind: &str, fresh: &str, is_blank: &str) -> R<(String, Tree)> {
        self.q.refresh();
        let part = match self.part_of(kind) {
            Some(p) => p,
            None => {
                let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
                let p = format!("{dir}/{fresh}.xml");
                let t = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{fresh}+xml");
                ooxml::parts::add_part(&mut self.q, &self.part.clone(), &p, is_blank.as_bytes().to_vec(), kind, &t).map_err(err)?;
                p
            }
        };
        let a = Tree::read(&self.q.part(&part).map_err(err)?).map_err(err)?;
        if a.root.prefix().is_empty() {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok((part, a))
    }
    /// Paragraph styles offered: key and name.
    pub fn styles(&mut self) -> Vec<(String, String)> {
        self.style_names().into_iter().filter(|s| s.listed).map(|s| (s.id, s.name)).collect()
    }
    /// Every paragraph style: first those to choose, which are the usual ones, those of the
    /// document that it uses and those of the user; then the rest.
    pub fn style_names(&mut self) -> Vec<StyleName> {
        let n = self.part_of("styles").and_then(|p| self.q.xml(&p).ok()).unwrap_or_default();
        self.q.refresh();
        let mut used: HashSet<&str> = HashSet::new();
        all_paragraphs(&self.doc, &mut |p| {
            used.insert(&p.prop.style);
        });
        let mut any: Vec<_> = n
            .all_items("style")
            .filter(|s| s.attr("type") == Some("paragraph"))
            .filter_map(|s| Some((s.attr("styleId")?.to_string(), s.child("name")?.attr("val")?.to_string(), doc_styles::is_own(s), s.child("semiHidden").is_none())))
            .collect();
        let mut v: Vec<StyleName> = vec![];
        for (key, name, properties, _) in STYLES {
            let id = match any.iter().position(|h| h.1.eq_ignore_ascii_case(key)) {
                Some(i) => any.remove(i).0,
                None if properties.is_empty() => continue,
                None => format!("+{key}"),
            };
            v.push(StyleName { id, name: name.to_string(), own: false, listed: true });
        }
        let mut room = 25;
        let mut rest: Vec<StyleName> = any
            .into_iter()
            .map(|(id, name, own, visible)| {
                let listed = used.contains(&*id) || own && visible && room > 0;
                room -= (own && listed && room > 0) as usize;
                StyleName { name: display_name(&name, own), id, own, listed }
            })
            .collect();
        rest.light_sort_by_key(|s| (!s.listed, s.own));
        v.extend(rest);
        v
    }
    /// Style identifier, creating it if the document does not have it.
    fn style_id(&mut self, k: &str) -> R<String> {
        let Some(n) = k.strip_prefix('+') else { return Ok(k.to_string()) };
        let e = STYLES.iter().find(|e| e.0 == n).ok_or("no existe ese estilo")?;
        // In the styles tree, so it is undone with the rest.
        let i = self.styles_part()?;
        let a = &self.others[i].tree;
        let base = a.root.elems().find(|s| s.is("style") && s.attr("type").as_deref() == Some("paragraph") && s.attr("default").is_some_and(|d| d == "1" || d == "true")).and_then(|s| s.attr("styleId"));
        let base = base.map_or(String::new(), |b| format!("<w:basedOn w:val=\"{0}\"/><w:next w:val=\"{0}\"/>", ooxml::tree::escape(&b)));
        let in_use = |a: &Tree, id: &str| a.root.elems().any(|s| s.attr("styleId").is_some_and(|x| x.eq_ignore_ascii_case(id)));
        let mut id = own_id(n);
        // Given already, to someone who still asks for it by its first key.
        let named = |s: &Elem| s.child("name").and_then(|x| x.attr("val")).is_some_and(|x| x.eq_ignore_ascii_case(n));
        if a.root.elems().any(|s| s.attr("styleId").is_some_and(|x| x == id) && named(s)) {
            return Ok(id);
        }
        while in_use(a, &id) {
            id.push('x');
        }
        let letters = theme_edit::of_the_theme(e.2, e.3, &self.theme());
        let name = if n.starts_with("heading") { n.to_string() } else { format!("{}{}", n[..1].to_uppercase(), &n[1..]) };
        let s = format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/>{base}<w:qFormat/><w:pPr>{}</w:pPr><w:rPr>{letters}</w:rPr></w:style>", e.2);
        self.insert_style(&s)?;
        self.number_new_heading(n, &id)?;
        Ok(id)
    }
    fn next_style(&mut self, id: &str) -> Option<String> {
        let p = self.part_of("styles")?;
        let n = self.q.xml(&p).ok()?;
        let s = n.all_items("style").find(|s| s.attr("styleId") == Some(id))?;
        s.child("next")?.attr("val").filter(|x| *x != id).map(String::from)
    }
    /// List number for some paragraphs: continues the one above or starts one.
    fn list(&mut self, numbered: bool, p: Option<u32>) -> R<i64> {
        self.list_from(numbered, p, 1)
    }
    /// The same; a new one begins at `start`.
    fn list_from(&mut self, numbered: bool, p: Option<u32>, start: u16) -> R<i64> {
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
        let (part, mut a) = self.read_part("numbering", "numbering", &is_blank)?;
        let val = |e: &Elem, n: &str| e.child(n).and_then(|x| x.attr("val"));
        let valid = |x: &Elem| {
            x.is("abstractNum")
                && x.child("numStyleLink").is_none()
                && x.elems().find(|l| l.is("lvl") && l.attr("ilvl").as_deref() == Some("0")).is_some_and(|l| {
                    let f = val(l, "numFmt");
                    l.child("pStyle").is_none() && if numbered { f.as_deref() == Some("decimal") && val(l, "lvlText").as_deref() == Some("%1.") } else { f.as_deref() == Some("bullet") }
                })
        };
        let abs: HashSet<String> = a.root.elems().filter(|x| valid(x)).filter_map(|x| x.attr("abstractNumId")).collect();
        let nums: HashMap<String, String> = a.root.elems().filter(|x| x.is("num")).filter_map(|x| Some((x.attr("numId")?, val(x, "abstractNumId")?))).collect();
        // The one of the paragraph above, if it is of the same kind.
        let over = p.and_then(|p| self.neighbor(p, -1)).and_then(|p| self.paragraph(p)).and_then(|p| p.prop.num).map(|n| n.0.to_string());
        if let Some(n) = over.filter(|n| nums.get(n).is_some_and(|x| abs.contains(x))) {
            return n.parse().map_err(|_| "lista no válida".into());
        }
        if !numbered {
            if let Some((n, _)) = nums.iter().filter(|(_, x)| abs.contains(*x)).min() {
                return n.parse().map_err(|_| "lista no válida".into());
            }
        }
        let selected = match abs.iter().min() {
            Some(x) => x.clone(),
            None => {
                let id = ooxml::parts::free_number(a.root.elems().filter_map(|x| x.attr("abstractNumId")?.parse().ok()), 0, i32::MAX as i64);
                let mut s = format!("<w:abstractNum xmlns:w=\"{W}\" w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
                for l in 0..9 {
                    let (f, t) = match (numbered, l % 3) {
                        (true, 0) => ("decimal", format!("%{}.", l + 1)),
                        (true, 1) => ("lowerLetter", format!("%{}.", l + 1)),
                        (true, _) => ("lowerRoman", format!("%{}.", l + 1)),
                        (false, 0) => ("bullet", "•".into()),
                        (false, 1) => ("bullet", "◦".into()),
                        (false, _) => ("bullet", "▪".into()),
                    };
                    s += &format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{f}\"/><w:lvlText w:val=\"{t}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", 720 * (l + 1));
                }
                let x = a.from_text(&(s + "</w:abstractNum>"));
                insert(&mut a.root, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
                id.to_string()
            }
        };
        let n = ooxml::parts::free_number(nums.keys().filter_map(|x| x.parse().ok()), 1, i32::MAX as i64);
        let starts = if numbered { format!("<w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride>") } else { String::new() };
        let x = a.from_text(&format!("<w:num xmlns:w=\"{W}\" w:numId=\"{n}\"><w:abstractNumId w:val=\"{selected}\"/>{starts}</w:num>"));
        insert(&mut a.root, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
        self.pending.all = true;
        self.q.set(&part, a.write());
        Ok(n)
    }

    // ---------- Tables and images ----------

    /// The width of the text where a paragraph is: that of the column (the narrowest) if its
    /// section has several.
    pub(super) fn text_width(&self, p: u32) -> f32 {
        let Some(s) = self.doc.sections.get(self.section_of(p)) else { return 451. };
        let (w, n) = (s.width - s.margin[1] - s.margin[3], s.columns.max(1) as f32);
        let w = if n <= 1. { w } else { s.column_widths.iter().map(|c| c.0).reduce(f32::min).unwrap_or((w - s.column_gap * (n - 1.)) / n).min(w) };
        if self.in_table(p) { room_in_cell(&s.blocks, p, w) } else { w }
    }
    pub fn insert_table(&mut self, sel: Selection, rows: usize, cols: usize) -> R<Selection> {
        self.insert_grid(sel, rows, cols, false, true)
    }
    /// The same, with its first row repeated on every page if it is a `header`, and without `lines`
    /// if it is only to put things side by side.
    fn insert_grid(&mut self, sel: Selection, rows: usize, cols: usize, header: bool, lines: bool) -> R<Selection> {
        let mut cur = self.at_the_start(sel.1);
        let mut empty = self.len(cur.p) == 0;
        // At the start of a paragraph it goes before it, as in Word and LibreOffice.
        let mut before = cur.i == 0 && !empty;
        // Paragraphs joined by their struck out marks are one: it does not go in the middle.
        let line = self.line_of(self.line_start(cur.p));
        if let (Some(first), Some(last)) = (line.first(), line.last().filter(|_| line.len() > 1)) {
            empty = false;
            before = line.iter().all(|p| self.struck(*p, 0)) || cur.i == 0 && !self.seen_before(cur.p);
            cur.p = if before { *first } else { *last };
        }
        // Nor between a drop cap and the rest of its paragraph.
        if let Some((cap, rest)) = self.cap_and_rest(cur.p, true) {
            empty = false;
            before &= cur.p == cap;
            cur.p = if before { cap } else { rest };
        }
        self.step(sel, false, |e| {
            let width = e.text_width(cur.p).max(72.);
            let w = (width * 20. / cols as f32) as i32;
            let (pp, i, now) = e.place(cur.p)?;
            // Deeper than what is read there would be no cell where the cursor could be.
            let root = e.root(pp);
            let path = root.path(pp).unwrap_or_default();
            if (0..=path.len()).filter(|n| root.at_path(&path[..*n]).is_some_and(|x| x.is("tbl"))).count() >= MAX_TABLES_INSIDE {
                return Err("contenido demasiado anidado, no visible".into());
            }
            // In a right-to-left paragraph the first column is on the right, and its cells are written that way.
            let rtl = now.child("pPr").is_some_and(|p| table_tools::is_on(p, "bidi"));
            let (visual, bidi) = if rtl { ("<w:bidiVisual/>", "<w:bidi/>") } else { ("", "") };
            let cell = format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p><w:pPr>{bidi}<w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr></w:p></w:tc>");
            let sides: String = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|l| format!("<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>")).collect();
            let sides = if lines { format!("<w:tblBorders>{sides}</w:tblBorders>") } else { String::new() };
            let t = format!(
                "<w:tbl><w:tblPr>{visual}<w:tblW w:w=\"5000\" w:type=\"pct\"/>{sides}<w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>{}</w:tbl>",
                format!("<w:gridCol w:w=\"{w}\"/>").repeat(cols),
                (0..rows).map(|r| format!("<w:tr>{}{}</w:tr>", if header && r == 0 { "<w:trPr><w:tblHeader/></w:trPr>" } else { "" }, cell.repeat(cols))).collect::<String>()
            );
            let t = e.xml(&t);
            let mut first = 0;
            t.walk(&mut |x| {
                if first == 0 && x.is("p") {
                    first = x.id
                }
            });
            let continues = e.root(pp).find(pp).is_some_and(|x| x.children[i + 1..].iter().find_map(|h| if let Child::E(y) = h { Some(y.is("p")) } else { None }).unwrap_or(false));
            let mut v = vec![t];
            if !empty && !before && !continues {
                v.push(e.e("p", &[]));
            }
            if e.doc.track_changes {
                e.mark_pasted(&mut v, false);
            }
            let v = v.into_iter().map(Child::E).collect();
            e.subst(pp, if empty || before { i } else { i + 1 }, 0, v);
            let s = TextPos { p: first, i: 0 };
            Ok((s, s))
        })
    }
    /// Row or column of the table the cursor is in: insert after or remove.
    pub fn table(&mut self, cur: TextPos, column: bool, removes: bool) -> R<Selection> {
        if column {
            return if removes { self.remove_column(cur) } else { self.insert_column(cur, true) };
        }
        self.step((cur, cur), false, |e| {
            let outside = "el cursor no está en una tabla";
            let r = e.root(cur.p);
            let c = r.path(cur.p).ok_or(outside)?;
            let rise = |n: &str, c: &[usize]| (0..c.len()).rev().find(|k| r.at_path(&c[..*k]).is_some_and(|x| x.is(n)));
            let kf = rise("tr", &c).ok_or(outside)?;
            let kt = rise("tbl", &c[..kf]).ok_or(outside)?;
            let (parent, it) = (r.at_path(&c[..kt - 1]).ok_or(outside)?.id, c[kt - 1]);
            let mut t = r.at_path(&c[..kt]).ok_or(outside)?.clone();
            let row = r.at_path(&c[..kf]).ok_or(outside)?.id;
            let is_blank = |e: &mut Editor, tc: &Elem| {
                let mut n = e.tree.copy(tc);
                let pp = n.child("p").and_then(|p| p.child("pPr")).cloned();
                n.children.retain(|h| matches!(h, Child::E(x) if x.is("tcPr")));
                let mut p = e.e("p", &[]);
                p.children.extend(pp.map(Child::E));
                n.children.push(Child::E(p));
                clear_changes(&mut n);
                n
            };
            // Rows may be inside a content control: only the direct ones are touched.
            let i = t.children.iter().position(|h| matches!(h, Child::E(x) if x.id == row)).ok_or("esta tabla tiene una estructura que no se puede cambiar aquí")?;
            let mut target = None;
            let mut delete = false;
            if removes {
                if t.elems().filter(|x| x.is("tr")).count() == 1 {
                    delete = true;
                } else if let Some(Child::E(former)) = t.children.get(i).cloned() {
                    target = Some(e.past(&former, cur.p)?);
                    if !e.strike_row(&mut t, i) {
                        // Merges that started here now start in the next one.
                        resolve::hand_over(&former, t.children[i..].iter_mut());
                    }
                }
            } else if let Child::E(f) = t.children[i].clone() {
                let mut n = e.tree.copy(&f);
                n.remove_attr("paraId");
                n.remove_attr("textId");
                let v: Vec<Elem> = n.elems().filter(|x| x.is("tc")).cloned().collect();
                n.children.retain(|h| matches!(h, Child::E(x) if x.is("trPr") || x.is("tblPrEx")));
                if let Some(p) = n.child_mut("trPr") {
                    p.remove("tblHeader");
                }
                for c in &v {
                    let mut c = is_blank(e, c);
                    if let Some(m) = c.child_mut("tcPr").and_then(|p| p.child_mut("vMerge")) {
                        m.remove_attr("val");
                    }
                    target = target.or(c.child("p").map(|p| p.id));
                    n.children.push(Child::E(c));
                }
                clear_changes(&mut n);
                if e.doc.track_changes {
                    e.mark_row(&mut n);
                }
                t.children.insert(i + 1, Child::E(n));
            }
            if delete {
                target = e.first_in(&t).map(|p| e.past(&t, p)).transpose()?;
                e.replace_blocks(parent, it, 1, vec![], cur.p)?;
            } else {
                table_styles::forget_places(&mut t);
                e.subst(parent, it, 1, vec![Child::E(t)]);
            }
            e.near(cur, target)
        })
    }
    /// Goes to the next or the previous cell. After the last one a row is added.
    pub fn adjacent_cell(&mut self, cur: TextPos, d: i32) -> R<Selection> {
        let cell = |p: u32| {
            let r = self.root(p);
            let c = r.path(p)?;
            let k = (0..c.len()).rev().find(|k| r.at_path(&c[..*k]).is_some_and(|x| x.is("tc")))?;
            Some(c[..k].to_vec())
        };
        let mine = cell(cur.p).ok_or("el cursor no está en una tabla")?;
        let table = &mine[..mine.len() - 2];
        let mut p = cur.p;
        while let Some(q) = self.neighbor(p, d) {
            p = q;
            match cell(p) {
                Some(c) if c == mine => {}
                // Inner tables are not counted.
                Some(c) if c.starts_with(&mine) => {}
                Some(c) if c.starts_with(table) => {
                    let end = TextPos { p, i: self.len(p) };
                    return Ok((TextPos { p, i: 0 }, end));
                }
                _ => break,
            }
        }
        if d > 0 { self.table(cur, false, false) } else { Ok((cur, cur)) }
    }
    pub fn remove_table(&mut self, cur: TextPos) -> R<Selection> {
        self.step((cur, cur), false, |e| {
            let outside = "el cursor no está en una tabla";
            let r = e.root(cur.p);
            let c = r.path(cur.p).ok_or(outside)?;
            let k = (1..c.len()).rev().find(|k| r.at_path(&c[..*k]).is_some_and(|x| x.is("tbl"))).ok_or(outside)?;
            let parent = r.at_path(&c[..k - 1]).ok_or(outside)?.id;
            let t = r.at_path(&c[..k]).ok_or(outside)?;
            let target = e.first_in(t).map(|p| e.past(t, p)).transpose()?;
            e.replace_blocks(parent, c[k - 1], 1, vec![], cur.p)?;
            e.near(cur, target)
        })
    }
    /// Place for the cursor when its own may have disappeared.
    fn near(&mut self, cur: TextPos, best: Option<u32>) -> R<Selection> {
        let before = self.order.get(&cur.p).copied().unwrap_or(0);
        self.reread()?;
        if self.ids.is_empty() {
            return Err("el documento se quedaría sin texto".into());
        }
        let s = match best {
            Some(p) => TextPos { p, i: 0 },
            None if self.exists(cur) => cur,
            None => TextPos { p: self.ids[before.min(self.ids.len() - 1)], i: 0 },
        };
        Ok((s, s))
    }
    pub fn in_table(&self, p: u32) -> bool {
        let r = self.root(p);
        self.path(p).is_some_and(|c| (0..c.len()).any(|k| r.at_path(&c[..k]).is_some_and(|x| x.is("tbl"))))
    }
    /// Inserts an image in the line. Size in pixels.
    pub fn insert_image(&mut self, sel: Selection, b: Vec<u8>, ext: &str, w: u32, h: u32) -> R<Selection> {
        self.insert_picture(sel, b, None, ext, w, h)
    }
    /// The same, with the SVG it was made from.
    pub fn insert_picture(&mut self, sel: Selection, b: Vec<u8>, svg: Option<Vec<u8>>, ext: &str, w: u32, h: u32) -> R<Selection> {
        let sel = self.out_of_cap(sel);
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| ["png", "jpg", "jpeg", "gif", "bmp", "svg"].iter().all(|e| !self.q.exists(&format!("{dir}/media/imagen{n}.{e}")))).unwrap_or(1);
        let kind = if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") };
        self.q.refresh();
        let part = self.part_at(sel.1.p);
        let rel = ooxml::parts::add_part(&mut self.q, &part, &format!("{dir}/media/imagen{n}.{ext}"), b, "image", &kind).map_err(err)?;
        let svg = svg.map(|s| ooxml::parts::add_svg(&mut self.q, &part, &format!("{dir}/media/imagen{n}.svg"), s)).transpose().map_err(err)?.unwrap_or_default();
        // Never wider than the text, nor taller than the page.
        let max = self.text_width(sel.1.p).max(36.);
        let tall = self.doc.sections.get(self.section_of(sel.1.p)).map_or(600., |s| (s.height - s.margin[0] - s.margin[2] - 30.).clamp(36., 600.));
        let (aw, ah) = (w.max(1) as f32 * 0.75, h.max(1) as f32 * 0.75);
        let k = (max / aw).min(1.).min(tall / ah);
        let (cx, cy) = ((aw * k * 12700.) as i64, (ah * k * 12700.) as i64);
        const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
        self.step(sel, false, |e| {
            let a = e.delete_before(sel)?;
            e.reread()?;
            let f = e.fonts(a.p);
            let (pp, i, mut x) = e.place(a.p)?;
            // A marker is written and replaced with the image.
            let at = e.insert_mark(&mut x, &f, a.i);
            let mut tab = None;
            let old: HashSet<u32> = f.iter().map(|y| y.id).collect();
            x.walk(&mut |y| {
                if y.is("tab") && !old.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let called = ooxml::word("Imagen");
            let d = e.xml(&format!(
                "<w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{}\" name=\"{called} {n}\"/><a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"{D}/picture\"><pic:pic xmlns:pic=\"{D}/picture\"><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"{called} {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"{rel}\">{svg}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>",
                e.max_docpr() + 1
            ));
            let t = tab.and_then(|t| x.find_mut(t)).ok_or("no se puede poner la imagen aquí")?;
            *t = d;
            e.set_paragraph(pp, i, x);
            let s = TextPos { p: a.p, i: at + 1 };
            Ok((s, s))
        })
    }

    // ---------- Save ----------

    /// The file with the parts as they are now, without what has been deleted, which stays here.
    fn written(&mut self) -> R<Vec<u8>> {
        // If the list cannot be put right, the file is as good as it was.
        let _ = ooxml::untyped::say_types(&mut self.q);
        let had = self.q.changes.clone();
        self.write_notes();
        self.leave_out_said_of_comments();
        self.without_old_charts();
        self.without_old_objects();
        let b = self.q.write_linked().map_err(err);
        self.q.changes = had;
        b
    }

    /// What there is to save, for doing it in another thread while this one goes on changing. The
    /// text goes already written: writing it takes much less than a copy of its tree. `None` if it
    /// has to be done here.
    pub fn held(&mut self) -> Option<Held> {
        self.q.fork()?;
        self.put_parts();
        let texts = self.said(&self.doc);
        // Every field is here: of a new one it has to be decided whether what is saved needs it.
        let Editor {
            q,
            part,
            charts,
            arts_made,
            embedded,
            doc,
            // Already in the package.
            tree: _,
            others: _,
            touched: _,
            old_copies: _,
            pre: _,
            forms_only: _,
            guard: _,
            let_through: _,
            zones: _,
            checking: _,
            // What the file has says it again.
            linked: _,
            images: _,
            apart: _,
            // Only for changing it, looking in it and showing it.
            note_marks: _,
            groups: _,
            copied_ids: _,
            author: _,
            search: _,
            format: _,
            new_format: _,
            within: _,
            next_rev: _,
            own_from: _,
            unrecorded: _,
            unlinked: _,
            new_styles: _,
            first_words: _,
            #[cfg(test)]
                reread_alone: _,
            #[cfg(test)]
                cell_alone: _,
            ids: _,
            order: _,
            form_hint: _,
            pick_hints: _,
            filling: _,
            on_sections: _,
            section_went: _,
            refused: _,
            in_progress: _,
            moved_marks: _,
            names_moved: _,
            links_touched: _,
            captions_touched: _,
            with_theme: _,
            done: _,
            gathering: _,
            undone: _,
            next: _,
            base: _,
            saved: _,
            tracking_saved: _,
            pending: _,
            change: _,
            ranges: _,
            came_from: _,
            page_labels: _,
            // Said already in the text.
            section_pages: _,
            last: _,
            wide: _,
            typed_in: _,
            over_link: _,
        } = self;
        Some(Held { q: q.fork()?, part: part.clone(), charts: charts.clone(), arts_made: arts_made.clone(), embedded: embedded.clone(), comments: doc.comments.clone(), texts })
    }
    /// The whole document, for this program and for what turns it into other formats: its notes and
    /// comments can be where a DOCX does not have them. Every other program needs [`Editor::bytes`].
    /// It is read again to check that it says the same.
    pub fn held_bytes(&mut self) -> R<Vec<u8>> {
        self.put_parts();
        // In the tests, whatever is saved has to be the same from another thread.
        #[cfg(test)]
        let other = self.held().map(Held::held_bytes);
        let b = self.written()?;
        let b = checked(b, &self.said(&self.doc), &self.marked());
        #[cfg(test)]
        assert!(other.is_none_or(|o| o == b), "another file from what is held");
        b
    }
    /// The same for a copy to be recovered, or of what cannot be saved: it is better than none though it does not
    /// say the same as the document, if it can be opened. For `others`, as [`Editor::bytes`].
    pub fn copy_bytes(&mut self, others: bool) -> R<Vec<u8>> {
        self.put_parts();
        let b = openable(self.written()?)?;
        if others { self.for_others(b) } else { Ok(b) }
    }
    /// Changes a paragraph without anything else knowing, for the tests of whoever saves: there should be no other
    /// way to have a file that does not say the same as the document.
    #[doc(hidden)]
    pub fn spoil(&mut self, t: &str) {
        fn first(b: &mut [Block], t: &str) -> bool {
            b.iter_mut().any(|x| match x {
                Block::Paragraph(p) => p.chunks.iter_mut().any(|c| {
                    let is = matches!(&c.content, RunContent::Text(s) if !s.is_empty());
                    if is {
                        c.content = RunContent::Text(t.into());
                    }
                    is
                }),
                _ => false,
            })
        }
        self.doc.sections.iter_mut().any(|s| first(&mut s.blocks, t));
    }
    /// Moves what has changed into the package.
    fn put_parts(&mut self) {
        self.mend();
        self.touched.old_copies(&mut self.tree.root, &mut self.old_copies);
        for p in &mut self.others {
            p.dirty |= self.touched.old_copies(&mut p.tree.root, &mut self.old_copies);
        }
        say_ours(&mut self.tree.root);
        // In a document that is not only for this program, whatever is pasted from one that is.
        if !self.is_held() {
            own_copies::leave_out_unseen(&mut self.tree.root);
            self.others.iter_mut().for_each(|p| p.dirty |= own_copies::leave_out_unseen(&mut p.tree.root));
        }
        self.dress_modern_charts();
        self.q.refresh();
        self.q.set(&self.part, self.tree.write());
        self.parsed_parts();
        for (name, t) in self.with_data_fields() {
            self.q.set(&name, t.write());
        }
        self.save_tracking();
    }
    /// The texts and the comments of a document, of those that are marked in this one.
    fn said(&self, d: &Document) -> Vec<String> {
        said(d, &self.marked())
    }
}
fn said(d: &Document, marked: &HashSet<(&'static str, String)>) -> Vec<String> {
    let mut v = vec![];
    all_paragraphs(d, &mut |p| v.push(p.logical()));
    let parent = |c: &crate::Comment| c.parent.and_then(|p| d.comments.get(p)).map(|p| p.id.clone());
    v.extend(d.comments.iter().filter(|c| marked.contains(&("comment", c.id.clone()))).map(|c| format!("{} ({}) {:?} {}", c.text, c.author, parent(c), c.resolved)));
    v
}
/// The file, if it can be opened.
fn openable(b: Vec<u8>) -> R<Vec<u8>> {
    let b = std::sync::Arc::new(b);
    let mut q = Package::from_shared(b.clone()).map_err(err)?;
    let part = q.primary().map_err(err)?;
    let root = Tree::read(&q.part(&part).map_err(err)?).map_err(err)?.root.to_node();
    Document::read(&mut q, &part, &root, &mut Default::default()).map_err(err)?;
    drop(q);
    Ok(std::sync::Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}
/// The file, once read again to see that it says that. Each form of the text goes away as soon as
/// the next one is there.
fn checked(b: Vec<u8>, wanted: &[String], marked: &HashSet<(&'static str, String)>) -> R<Vec<u8>> {
    let b = std::sync::Arc::new(b);
    let read = (|| {
        let mut q = Package::from_shared(b.clone())?;
        let part = q.primary()?;
        let xml = q.part(&part)?;
        let a = Tree::read(&xml)?;
        drop(xml);
        let root = a.root.to_node();
        drop(a);
        Document::read(&mut q, &part, &root, &mut Default::default())
    })()
    .map_err(err)?;
    let read = said(&read, marked);
    if read != wanted {
        return Err(match ooxml::first_difference(wanted, &read) {
            Some(t) => format!("al comprobar el archivo no salía lo mismo en «{t}»; no se ha guardado nada"),
            None => "al comprobar el archivo no salía lo mismo; no se ha tocado el original".into(),
        });
    }
    drop(read);
    Ok(std::sync::Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}

/// What a document has to save, apart from the editor: see [`Editor::held`].
pub struct Held {
    q: Package,
    part: String,
    charts: Vec<String>,
    arts_made: Vec<String>,
    embedded: Vec<String>,
    comments: Vec<crate::Comment>,
    texts: Vec<String>,
}
impl Held {
    fn editor(self) -> R<(Editor, Vec<String>)> {
        let mut e = Editor::unread(self.q)?;
        if e.part != self.part {
            return Err("el documento está dañado".into());
        }
        e.load_parts();
        (e.charts, e.arts_made, e.embedded, e.doc.comments) = (self.charts, self.arts_made, self.embedded, self.comments);
        Ok((e, self.texts))
    }
    /// What [`Editor::held_bytes`] would have given.
    pub fn held_bytes(self) -> R<Vec<u8>> {
        let (mut e, said) = self.editor()?;
        let (b, marked) = (e.written()?, e.marked());
        // Only the file is needed to check it.
        drop(e);
        checked(b, &said, &marked)
    }
    /// What [`Editor::copy_bytes`] would have given, for this program.
    pub fn copy_bytes(self) -> R<Vec<u8>> {
        openable(self.editor()?.0.written()?)
    }
    /// What [`Editor::bytes`] would have given.
    pub fn bytes(self) -> R<Vec<u8>> {
        let (mut e, said) = self.editor()?;
        let b = e.written()?;
        let b = checked(b, &said, &e.marked())?;
        e.for_others(b)
    }
}

/// Real name of the system user, to sign changes and comments.
pub fn system_author() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
    let real = std::fs::read_to_string("/etc/passwd").ok().and_then(|t| {
        let l = t.lines().find(|l| !user.is_empty() && l.split(':').next() == Some(user.as_str()))?;
        let g = l.split(':').nth(4)?.split(',').next()?.trim().to_string();
        (!g.is_empty()).then_some(g)
    });
    real.unwrap_or_else(|| ooxml::word("Usuario").into()).chars().filter(|c| !c.is_control()).take(80).collect()
}

/// Position after moving forwards or backwards one character or one word.
pub fn skip(t: &str, i: usize, d: i32, word: bool) -> usize {
    if word {
        return ooxml::word_ends::next_word(t, i, d);
    }
    // A place that is remembered may be in the middle of a letter written since then.
    let i = ooxml::text_edit::whole(t, i);
    // Stray accents and joiners go with their letter.
    let is_joiner = |c: char| matches!(c as u32, 0x300..=0x36F | 0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0x20D0..=0x20FF);
    if d < 0 {
        let mut end = i;
        for (k, c) in t[..i].char_indices().rev() {
            end = k;
            let joins = t[..k].ends_with('\u{200d}');
            if !is_joiner(c) && !joins {
                break;
            }
        }
        return end;
    }
    let mut v = t[i..].char_indices();
    let mut joins = false;
    if v.next().is_none() {
        return t.len();
    }
    for (k, c) in v {
        if !is_joiner(c) && !joins {
            return i + k;
        }
        joins = c == '\u{200d}';
    }
    t.len()
}
/// Occurrences of a text, case-insensitive and not overlapping.
pub fn find_in(t: &str, what: &str) -> Vec<(usize, usize)> {
    find_with(t, what, Search::default())
}
/// How to search: case-sensitive, whole words only or with regular expressions.
pub use search::Options as Search;
/// Letter or digit: what joins a word.
pub use search::is_word_char;
/// Byte ranges of `what` in `t`. A regular expression that is not valid finds nothing.
pub fn find_with(t: &str, what: &str, o: Search) -> Vec<(usize, usize)> {
    search::Pattern::new(what, o).map(|p| p.find_matches(t)).unwrap_or_default()
}
