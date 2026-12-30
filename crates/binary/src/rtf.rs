//! Rich Text Format, read into DOCX in one pass: text in any code page, character and paragraph
//! formatting, styles, lists (new and old ones), tables (nested, merged cells), sections with
//! headers and footers, footnotes, comments, bookmarks, fields and links, equations, tracked
//! changes and PNG, JPEG and BMP pictures. The input is untrusted: groups do not recurse, and what grows is limited.
mod codepage;
mod math;
mod more;
mod output;
mod shape;

use crate::placed::Placed;
use crate::write::xml_escape;
use crate::{ConvResult, Converted};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::rc::Rc;

/// Groups open at once; deeper ones are read as if they did not open a new one.
const MAX_GROUPS: usize = 4096;
const MAX_CELLS: usize = 256;
const MAX_TABLES: usize = 16;
const MAX_WRITTEN: usize = 512 << 20;
const MAX_FONTS: usize = 8192;
const MAX_LISTS: usize = 4000;
const EMPTY_CELL: &str = "<w:p><w:pPr></w:pPr></w:p>";

/// Whether the bytes are an RTF document.
pub fn is_rtf(b: &[u8]) -> bool {
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
    let b = &b[b.iter().take(64).take_while(|c| c.is_ascii_whitespace()).count()..];
    b.starts_with(b"{\\rtf")
}

const BOLD: u16 = 1;
const ITALIC: u16 = 2;
const CAPS: u16 = 4;
const SMALL_CAPS: u16 = 8;
const STRIKE: u16 = 16;
const DOUBLE_STRIKE: u16 = 32;
const HIDDEN: u16 = 64;
const OUTLINE: u16 = 128;
const SHADOW: u16 = 256;
const NO_PROOF: u16 = 512;
const BOLD_COMPLEX: u16 = 1024;
const ITALIC_COMPLEX: u16 = 2048;
const RAISED: u16 = 4096;
const SUNKEN: u16 = 8192;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
struct Chars {
    /// Index in `fonts`.
    font: u16,
    /// Half points.
    size: u16,
    flags: u16,
    underline: u8,
    /// As `underline`; only LibreOffice has words for it.
    overline: u8,
    over_color: u16,
    /// Superscript 1, subscript 2.
    vertical: u8,
    color: u16,
    background: u16,
    spacing: i16,
    kern: u16,
    raised: i16,
    lang: u16,
    /// Inserted 1, deleted 2, both 3.
    change: u8,
    /// Who inserted it.
    author: u16,
    /// As Word packs it.
    date: u32,
    /// And who deleted it.
    author_deleted: u16,
    date_deleted: u32,
    /// Number of its character style.
    style: u16,
    /// Of the scripts written from right to left and of the Asian ones; 0, the same.
    font_complex: u16,
    size_complex: u16,
    font_asia: u16,
    lang_complex: u16,
    /// 0, that of the text.
    under_color: u16,
    /// Per cent; 0, as it is.
    scale: u16,
    /// Index in `output::EMPHASIS`.
    emphasis: u8,
    /// Index in `output::TURNS`.
    turn: u8,
    /// How much is seen through them, in per cent.
    faint: u8,
    border: Option<Border>,
}

const NOT_SAID: u8 = 10;
const KEEP_NEXT: u16 = 1;
const KEEP_LINES: u16 = 2;
const PAGE_BREAK: u16 = 4;
const WIDOWS: u16 = 8;
const CONTEXTUAL: u16 = 16;
const RTL: u16 = 32;
const NO_LINES: u16 = 64;
const NO_HYPHENS: u16 = 128;
/// `\nosnaplinegrid`.
const OFF_GRID: u16 = 256;
/// `\brdrsh`, which is of its whole box.
const BOX_SHADOW: u16 = 512;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Border {
    kind: &'static str,
    /// Twips.
    width: u16,
    space: u16,
    color: u16,
}
impl Default for Border {
    fn default() -> Self {
        Border { kind: "nil", width: 10, space: 0, color: 0 }
    }
}
#[derive(Clone, PartialEq, Debug)]
struct Tab {
    pos: i32,
    kind: &'static str,
    leader: &'static str,
}
#[derive(Clone, PartialEq, Debug)]
struct Para {
    style: i32,
    align: &'static str,
    left: i32,
    /// The left indent there was when the list was named.
    left_before_list: i32,
    right: i32,
    first: i32,
    before: i32,
    after: i32,
    line: i32,
    line_multiple: bool,
    flags: u16,
    /// 0 to 8; 9 is body text and `NOT_SAID` leaves the one of the style.
    outline: u8,
    background: u16,
    tabs: Vec<Tab>,
    /// Top, left, bottom, right.
    borders: [Option<Border>; 4],
    /// `\brdrbtw`.
    between: Option<Border>,
    /// `w:textAlignment`, if it is said.
    font_align: &'static str,
    in_table: bool,
    depth: u8,
    ls: i32,
    level: u8,
    /// `w:numId`, when it is a list item.
    num: usize,
    /// Drop cap: its lines, whether it goes in the text (1) or in the margin, and its distance.
    drop: (u8, u8, u16),
}
impl Default for Para {
    fn default() -> Self {
        Para {
            style: 0,
            align: "left",
            left: 0,
            left_before_list: 0,
            right: 0,
            first: 0,
            before: 0,
            after: 0,
            line: 0,
            line_multiple: false,
            flags: 0,
            outline: NOT_SAID,
            background: 0,
            tabs: vec![],
            borders: [None; 4],
            between: None,
            font_align: "",
            in_table: false,
            depth: 1,
            ls: 0,
            level: 0,
            num: 0,
            drop: (0, 0, 0),
        }
    }
}

#[derive(Clone, Debug)]
struct CellDef {
    right: i32,
    vertical_merge: u8,
    merged_left: bool,
    background: u16,
    borders: [Option<Border>; 4],
    vertical: &'static str,
    /// Its own margins, if it says them: top, left, bottom, right.
    pads: [Option<i32>; 4],
    turned: &'static str,
}
impl Default for CellDef {
    fn default() -> Self {
        CellDef { right: 0, vertical_merge: 0, merged_left: false, background: 0, borders: [None; 4], vertical: "top", pads: [None; 4], turned: "" }
    }
}
#[derive(Clone, Debug)]
struct RowDef {
    cells: Vec<CellDef>,
    left: i32,
    gap: i32,
    height: i32,
    header: bool,
    keep: bool,
    align: &'static str,
    /// Margin at the right of the cells, if it is not that of the left.
    right: Option<i32>,
    rtl: bool,
    /// Top, left, bottom, right, inside horizontal and vertical.
    borders: [Option<Border>; 6],
    placed: Placed,
}
impl Default for RowDef {
    fn default() -> Self {
        RowDef { cells: vec![], left: 0, gap: 0, height: 0, header: false, keep: false, align: "left", right: None, rtl: false, borders: [None; 6], placed: Placed::default() }
    }
}
struct RowDone {
    def: Rc<RowDef>,
    /// Its tracked change.
    mark: String,
    cells: Vec<String>,
}
impl RowDone {
    /// Definition of a cell; the ones without it follow an inch wide.
    fn cell(&self, k: usize) -> CellDef {
        match self.def.cells.get(k) {
            Some(c) => c.clone(),
            None => {
                let (n, x) = (self.def.cells.len(), self.def.cells.last().map_or(self.def.left, |c| c.right));
                CellDef { right: x.saturating_add(1440 * (k + 1 - n) as i32), ..CellDef::default() }
            }
        }
    }
    fn edges(&self, v: &mut std::collections::BTreeSet<i32>) {
        v.insert(self.def.left);
        v.extend((0..self.cells.len()).map(|k| self.cell(k).right));
    }
}
/// A table being read.
#[derive(Default)]
struct Level {
    rows: Vec<RowDone>,
    cells: Vec<String>,
    cell: String,
}

type Rels = Vec<(String, String, String)>;
#[derive(Clone, Copy, PartialEq, Debug)]
enum StoryKind {
    Body,
    /// Footnote or endnote.
    Note(bool),
    Area,
    TextBox,
    Comment,
}
/// A run of blocks: the body, a header, a note, a text box.
struct Story {
    kind: StoryKind,
    out: String,
    tables: Vec<Level>,
    /// Runs of the current paragraph.
    runs: String,
    /// Text not written yet, escaped, with its format.
    text: String,
    chars: Chars,
    started: bool,
    /// Where the properties of the last paragraph outside tables end.
    last_ppr: Option<usize>,
    /// Text boxes anchored in the current paragraph, that go after it.
    after: String,
    rels: Rels,
}
impl Story {
    fn new(kind: StoryKind) -> Story {
        Story { kind, out: String::new(), tables: vec![], runs: String::new(), text: String::new(), chars: Chars::default(), started: false, last_ppr: None, after: String::new(), rels: vec![] }
    }
}

struct Section {
    width: i32,
    height: i32,
    /// Top, right, bottom, left.
    margins: [i32; 4],
    header: i32,
    footer: i32,
    columns: i32,
    gap: i32,
    line: bool,
    start: &'static str,
    title: bool,
    landscape: bool,
    gutter: i32,
    /// The height of its grid, and whether lines follow it.
    grid: i32,
    on_grid: bool,
    first_page: Option<i32>,
    /// How its pages are numbered, if not with figures.
    format: &'static str,
    /// Width of each column and the gap after it, and the one being said.
    widths: Vec<(i32, i32)>,
    column: usize,
    lines: more::Lines,
    /// Top, left, bottom, right.
    borders: [Option<Border>; 4],
    /// They are measured from the edge of the paper and not from the text.
    from_page: bool,
    rtl: bool,
    /// Header (all, even, first) and footer.
    areas: [Option<String>; 6],
}
impl Default for Section {
    fn default() -> Self {
        Section { width: 12240, height: 15840, margins: [1440, 1800, 1440, 1800], header: 720, footer: 720, columns: 1, gap: 720, line: false, start: "nextPage", title: false, landscape: false, gutter: 0, grid: 0, on_grid: false, first_page: None, format: "", widths: vec![], column: 0, lines: Default::default(), borders: [None; 4], from_page: false, rtl: false, areas: Default::default() }
    }
}

struct Font {
    name: String,
    page: Option<u16>,
}
struct Style {
    name: String,
    base: Option<i32>,
    para: Para,
    chars: Chars,
}
#[derive(Default)]
struct ListLevel {
    format: i32,
    start: i32,
    align: i32,
    follow: i32,
    /// `\levelnorestart` and `\levellegal`.
    goes_on: bool,
    legal: bool,
    text: String,
    left: i32,
    first: i32,
    font: Option<u16>,
    chars: Option<Chars>,
    tab: Option<i32>,
}
#[derive(Default)]
struct List {
    levels: Vec<ListLevel>,
}
struct Num {
    list: usize,
    starts: Vec<(usize, i32)>,
}
/// Old numbering (`\pn`), as WordPad writes it.
#[derive(Default)]
struct OldNumbering {
    level: ListLevel,
    before: String,
    after: String,
    ends: bool,
}

#[derive(Default)]
struct Picture {
    kind: &'static str,
    data: Vec<u8>,
    half: Option<u8>,
    width: i64,
    height: i64,
    goal: [i64; 2],
    scale: [i64; 2],
    /// Left, top, right, bottom.
    crop: [i64; 4],
    props: Vec<(String, String)>,
}

/// Where text goes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Dest {
    Text,
    Skip,
    Fonts,
    Colors,
    Styles,
    Lists,
    /// `\leveltext`.
    LevelText,
    Overrides,
    Authors,
    Picture,
    /// Properties of a picture (`\picprop`).
    PictureMore,
    Instruction,
    /// A short text, and what it is goes in what is open.
    Name,
    Info,
    Form,
    Math,
    /// A drawing.
    Shape,
    ShapeName,
    ShapeValue,
    Old,
    OldBefore,
    OldAfter,
}
/// What closes with a group.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Opened {
    #[default]
    Nothing,
    Field,
    Instruction,
    Picture,
    Note(bool),
    Area(u8),
    TextBox,
    Shape,
    Property,
    Style,
    ListLevel,
    LevelText,
    Override,
    Old,
    Name(more::Name),
    Comment,
    Background,
    Math(math::Math),
}
#[derive(Clone)]
struct State {
    dest: Dest,
    chars: Chars,
    para: Rc<Para>,
    /// Fallback characters after `\uN`.
    fallback: u8,
    nested_row: bool,
    opened: Opened,
    /// Font and size given since the last `\plain`.
    said: [bool; 2],
    /// The script the words of `\af` are about: the complex ones 1, the Asian ones 2.
    assoc: u8,
}
/// The border the next `\brdr…` words are about.
#[derive(Clone, Copy)]
enum Edge {
    None,
    Letters,
    Para(usize),
    Between,
    Box,
    Cell(usize),
    Row(usize),
    Page(usize),
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
    state: State,
    stack: Vec<State>,
    /// Groups past the limit.
    extra: usize,
    star: bool,
    /// Where text went before something written twice (`\upr`).
    before_upr: Dest,
    /// Written so far: a few bytes of input can make many of output.
    written: usize,
    skip: usize,
    high: Option<u16>,
    page: u16,
    fonts: Vec<Font>,
    font_ids: HashMap<i32, u16>,
    default_font: i32,
    plain: Chars,
    default_para: Para,
    colors: Vec<Option<u32>>,
    rgb: Option<u32>,
    styles: BTreeMap<i32, Style>,
    /// Style, author or list text being read.
    name: String,
    /// How the letters of the name are, if they are in a tracked change.
    name_changed: Option<Chars>,
    /// Number, the one it is based on and whether it is of paragraph (1), of character (2) or none.
    style: (i32, Option<i32>, u8),
    authors: Vec<String>,
    /// The tracked change of the end of paragraph that comes.
    end_mark: String,
    lists: Vec<List>,
    list_ids: HashMap<i32, usize>,
    nums: Vec<Num>,
    ls: HashMap<i32, usize>,
    level_chars: Vec<u32>,
    over: (i32, i32, Vec<(usize, i32)>),
    old: OldNumbering,
    stories: Vec<Story>,
    /// Open fields: the letters of their instruction, once their beginning was written.
    fields: Vec<Option<Chars>>,
    /// The places of those that are locked.
    locked_fields: Vec<usize>,
    instruction_chars: Chars,
    instruction: String,
    picture: Picture,
    /// Shapes being read: one, or a group and what it has inside.
    shapes: Vec<shape::Shp>,
    shape_count: usize,
    /// Lines and letters written for the words of the shapes, in the whole document.
    shape_words: (usize, usize),
    /// Name and value.
    property: (String, String),
    row: Rc<RowDef>,
    nested_row: Rc<RowDef>,
    cell: CellDef,
    nested_cell: CellDef,
    edge: Edge,
    tab: i32,
    next_tab: (&'static str, &'static str),
    document: Section,
    section: Section,
    facing: bool,
    /// `\htmautsp`: between two paragraphs the larger space counts, instead of both.
    html_spacing: bool,
    /// `\nolnhtadjtbl`: the grid of the page is not that of its tables.
    no_grid_in_tables: bool,
    /// Some section follows its grid.
    gridded: bool,
    /// The endnotes come right after the text: only what is written here says so.
    endnotes_follow: bool,
    /// Footnotes and endnotes, with their relationships.
    notes: [(String, Rels); 2],
    note_count: [usize; 2],
    areas: Vec<(String, String, Rels)>,
    media: Vec<(String, Vec<u8>)>,
    rpr: HashMap<(Chars, i32), Rc<str>>,
    extra_data: more::Extra,
    /// Number and date of the comment being read.
    comment: (Option<String>, Option<String>),
    equation: math::Equation,
    warnings: Vec<String>,
    /// What nobody misses on reading, but would if the file were written again.
    left_out: Vec<&'static str>,
}

/// What the document has that is lost if it is read and written again, besides what the writer says.
pub fn losses(b: &[u8]) -> Vec<String> {
    if !is_rtf(b) || b.len() > crate::MAX_FILE {
        return vec![];
    }
    let mut r = Reader::new(b);
    r.read();
    let left = std::mem::take(&mut r.left_out);
    left.into_iter().for_each(|x| r.warn(x));
    r.warnings
}

/// Translates an RTF document to DOCX.
pub fn to_docx(b: &[u8]) -> ConvResult {
    if !is_rtf(b) || b.len() > crate::MAX_FILE {
        return Err("no es un documento RTF".into());
    }
    let mut r = Reader::new(b);
    r.read();
    let warnings = std::mem::take(&mut r.warnings);
    Ok(Converted { bytes: r.package()?, warnings })
}

fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Reader<'a> {
        let plain = Chars { size: 24, ..Chars::default() };
        let mut v = Vec::with_capacity(64);
        v.push(Font { name: "Times New Roman".into(), page: None });
        Reader {
            b,
            i: 0,
            state: State { dest: Dest::Text, chars: plain, para: Rc::new(Para::default()), fallback: 1, nested_row: false, opened: Opened::Nothing, said: [false; 2], assoc: 0 },
            stack: vec![],
            extra: 0,
            star: false,
            before_upr: Dest::Text,
            written: 0,
            skip: 0,
            high: None,
            page: 1252,
            fonts: v,
            font_ids: HashMap::new(),
            default_font: 0,
            plain,
            default_para: Para::default(),
            colors: vec![],
            rgb: None,
            styles: BTreeMap::new(),
            name: String::new(),
            name_changed: None,
            style: (0, None, 1),
            authors: vec![],
            end_mark: String::new(),
            lists: vec![],
            list_ids: HashMap::new(),
            nums: vec![],
            ls: HashMap::new(),
            level_chars: vec![],
            over: (0, 0, vec![]),
            old: OldNumbering::default(),
            stories: vec![Story::new(StoryKind::Body)],
            fields: vec![],
            locked_fields: vec![],
            instruction_chars: Chars::default(),
            instruction: String::new(),
            picture: Picture::default(),
            shapes: vec![],
            shape_count: 0,
            shape_words: (0, 0),
            property: Default::default(),
            row: Rc::new(RowDef::default()),
            nested_row: Rc::new(RowDef::default()),
            cell: CellDef::default(),
            nested_cell: CellDef::default(),
            edge: Edge::None,
            tab: 720,
            next_tab: ("left", "none"),
            document: Section::default(),
            section: Section::default(),
            facing: false,
            html_spacing: false,
            no_grid_in_tables: false,
            gridded: false,
            endnotes_follow: false,
            notes: Default::default(),
            note_count: [0; 2],
            areas: vec![],
            media: vec![],
            rpr: HashMap::new(),
            extra_data: Default::default(),
            comment: Default::default(),
            equation: Default::default(),
            warnings: vec![],
            left_out: vec![],
        }
    }
    fn warn(&mut self, a: &str) {
        if !self.warnings.iter().any(|x| x == a) {
            self.warnings.push(a.into());
        }
    }
    fn story(&mut self) -> &mut Story {
        // The body is never closed.
        self.stories.last_mut().expect("the body")
    }

    fn read(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            match c {
                b'{' => {
                    self.i += 1;
                    self.skip = 0;
                    if self.stack.len() < MAX_GROUPS {
                        let s = State { opened: Opened::Nothing, ..self.state.clone() };
                        self.stack.push(std::mem::replace(&mut self.state, s));
                    } else {
                        self.extra += 1;
                    }
                }
                b'}' => {
                    self.i += 1;
                    self.skip = 0;
                    self.star = false;
                    if self.extra > 0 {
                        self.extra -= 1;
                    } else if !self.stack.is_empty() {
                        self.close();
                        if self.stack.is_empty() {
                            break;
                        }
                    }
                }
                b'\\' => self.control(),
                b'\r' | b'\n' | 0 => self.i += 1,
                _ => self.plain_text(),
            }
        }
        while !self.stack.is_empty() {
            self.close();
        }
        self.finish_story();
    }

    /// Text up to the next special character.
    fn plain_text(&mut self) {
        let from = self.i;
        let n = self.b[from..].iter().position(|c| matches!(c, b'\\' | b'{' | b'}' | b'\r' | b'\n' | 0)).unwrap_or(self.b.len() - from);
        let mut v = &self.b[from..from + n];
        self.i += n;
        let skipped = self.skip.min(v.len());
        self.skip -= skipped;
        v = &v[skipped..];
        match self.state.dest {
            Dest::Skip | Dest::Shape | Dest::Info | Dest::Form | Dest::Math | Dest::PictureMore => {}
            Dest::Picture => {
                let p = &mut self.picture;
                for c in v {
                    let Some(h) = hex(*c) else { continue };
                    match p.half.take() {
                        Some(a) => p.data.push(a << 4 | h),
                        None => p.half = Some(h),
                    }
                }
            }
            Dest::Text if v.is_ascii() && self.char_page() != codepage::SYMBOL => {
                self.start_text();
                let s = std::str::from_utf8(v).unwrap_or("");
                xml_escape(&mut self.story().text, s);
            }
            _ => {
                let page = self.char_page();
                if codepage::double(page) {
                    self.double_bytes(v);
                    return;
                }
                for c in v {
                    self.char(codepage::decode(page, *c));
                }
            }
        }
    }
    fn double_bytes(&mut self, v: &[u8]) {
        let mut k = 0;
        while k < v.len() {
            if v[k] < 0x80 {
                self.char(v[k] as char);
                k += 1;
            } else {
                self.warn("parte del texto usa una codificación asiática antigua que no se lee");
                self.char('\u{FFFD}');
                k += 2;
            }
        }
    }
    /// Code page of the text here.
    fn char_page(&self) -> u16 {
        if matches!(self.state.dest, Dest::Text | Dest::LevelText | Dest::OldBefore | Dest::OldAfter) {
            if let Some(p) = self.fonts.get(self.state.chars.font as usize).and_then(|f| f.page) {
                return p;
            }
        }
        self.page
    }

    /// One character, wherever text goes now.
    fn char(&mut self, c: char) {
        match self.state.dest {
            Dest::Text if (0xF020..0xF100).contains(&(c as u32)) && self.char_page() == codepage::SYMBOL => {
                let mut x = String::from("<w:sym w:font=\"");
                xml_escape(&mut x, &self.fonts[self.state.chars.font as usize].name);
                let _ = write!(x, "\" w:char=\"{:04X}\"/>", c as u32);
                self.element(&x);
            }
            Dest::Text => {
                self.start_text();
                let mut b = [0; 4];
                let s: &str = c.encode_utf8(&mut b);
                xml_escape(&mut self.story().text, s);
            }
            Dest::Instruction if self.instruction.len() < 4096 => {
                if self.instruction.is_empty() {
                    self.instruction_chars = self.state.chars;
                }
                self.instruction.push(c);
            }
            Dest::Name => self.name_char(c),
            Dest::ShapeName | Dest::ShapeValue => self.shape_char(self.state.dest == Dest::ShapeName, c),
            Dest::Fonts => {
                if c == ';' {
                    self.end_font();
                } else if self.name.len() < 256 {
                    self.name.push(c);
                }
            }
            Dest::Colors => {
                if c == ';' && self.colors.len() < 4096 {
                    let c = self.rgb.take();
                    self.colors.push(c);
                }
            }
            Dest::Styles if c != ';' && self.name.len() < 256 => self.name.push(c),
            Dest::Authors => {
                if c == ';' {
                    let n = std::mem::take(&mut self.name);
                    if self.authors.len() < 4096 {
                        self.authors.push(n);
                    }
                } else if self.name.len() < 256 {
                    self.name.push(c);
                }
            }
            Dest::LevelText if self.level_chars.len() < 256 => self.level_chars.push(c as u32),
            Dest::OldBefore if self.old.before.len() < 64 => self.old.before.push(c),
            Dest::OldAfter if self.old.after.len() < 64 => self.old.after.push(c),
            _ => {}
        }
    }
    fn end_font(&mut self) {
        let n = std::mem::take(&mut self.name);
        let i = self.state.chars.font as usize;
        if let Some(f) = self.fonts.get_mut(i).filter(|_| i > 0) {
            if f.name.is_empty() {
                f.name = n.trim().to_string();
            }
        }
    }

    /// Text comes: what was pending with another format is written.
    fn start_text(&mut self) {
        let c = self.state.chars;
        if self.story().chars != c || self.story().text.is_empty() {
            self.flush_text();
            let s = self.story();
            s.chars = c;
            s.started = true;
        }
    }
    /// Programs like LibreOffice do not repeat the font and the size of the style in the text, nor
    /// those of the style it is based on.
    fn unsaid_as_in(&mut self, style: Chars) {
        if !self.state.said[0] {
            self.state.chars.font = style.font;
        }
        if !self.state.said[1] {
            self.state.chars.size = style.size;
        }
    }
    fn run_rpr(&mut self, c: Chars) -> Rc<str> {
        let style = self.state.para.style;
        let key = (Chars { change: 0, author: 0, date: 0, author_deleted: 0, date_deleted: 0, ..c }, style);
        if let Some(x) = self.rpr.get(&key) {
            return x.clone();
        }
        let base = self.styles.get(&style).map_or(self.plain, |s| s.chars);
        let mut r = String::new();
        let base = match (c.style > 0).then(|| self.styled(&base, c.style)).flatten() {
            Some(b) => {
                let _ = write!(r, "<w:rStyle w:val=\"C{}\"/>", c.style);
                b
            }
            None => base,
        };
        r += &self.rpr(&key.0, &base, false);
        let r: Rc<str> = if r.is_empty() { "".into() } else { format!("<w:rPr>{r}</w:rPr>").into() };
        if self.rpr.len() > 20_000 {
            self.rpr.clear();
        }
        self.rpr.insert(key, r.clone());
        r
    }
    fn flush_text(&mut self) {
        if self.story().text.is_empty() {
            return;
        }
        let c = self.story().chars;
        let rpr = self.run_rpr(c);
        let t = std::mem::take(&mut self.story().text);
        let tag = if c.change & 2 != 0 { "delText" } else { "t" };
        self.push_run(c, |o| {
            let _ = write!(o, "<w:r>{rpr}<w:{tag} xml:space=\"preserve\">{t}</w:{tag}></w:r>");
        });
        // The buffer is used again.
        let s = self.story();
        s.text = t;
        s.text.clear();
    }
    /// What says that something was inserted and that it was deleted, each one empty if it was not.
    fn marks(&self, c: Chars, end: &str) -> [String; 2] {
        [("ins", 1, c.author, c.date), ("del", 2, c.author_deleted, c.date_deleted)].map(|(tag, bit, author, date)| {
            if c.change & bit == 0 {
                return String::new();
            }
            let mut o = format!("<w:{tag} w:id=\"{}\" w:author=\"", self.i);
            xml_escape(&mut o, self.authors.get(author as usize).map_or("?", |s| s.as_str()));
            o.push('"');
            if let Some(d) = (date != 0).then(|| more::date(date)).flatten() {
                let _ = write!(o, " w:date=\"{d}\"");
            }
            o + end + ">"
        })
    }
    /// Writes in the current paragraph, as a tracked change if it is one.
    fn push_run(&mut self, c: Chars, f: impl FnOnce(&mut String)) {
        let [inserted, deleted] = self.marks(c, "");
        let s = self.story();
        let before = s.runs.len();
        s.started = true;
        s.runs.push_str(&inserted);
        s.runs.push_str(&deleted);
        f(&mut s.runs);
        if !deleted.is_empty() {
            s.runs.push_str("</w:del>");
        }
        if !inserted.is_empty() {
            s.runs.push_str("</w:ins>");
        }
        let n = s.runs.len() - before;
        self.count(n);
    }
    fn count(&mut self, n: usize) {
        self.written += n;
        if self.written > MAX_WRITTEN && self.i < self.b.len() {
            self.warn("el documento es demasiado grande: solo se lee una parte");
            self.i = self.b.len();
        }
    }
    /// Something that is not text, in its own run.
    fn element(&mut self, x: &str) {
        if self.state.dest != Dest::Text {
            return;
        }
        self.flush_text();
        let c = self.state.chars;
        let rpr = self.run_rpr(c);
        let deleted = (c.change & 2 != 0 && x.starts_with("<w:instrText")).then(|| x.replace("w:instrText", "w:delInstrText"));
        let x = deleted.as_deref().unwrap_or(x);
        self.push_run(c, |o| {
            let _ = write!(o, "<w:r>{rpr}{x}</w:r>");
        });
    }
    /// What comes was inserted or deleted with the instruction of its field.
    fn as_changed(&mut self, c: Chars) {
        if self.state.chars.change == 0 {
            self.state.chars = Chars { change: c.change, author: c.author, date: c.date, author_deleted: c.author_deleted, date_deleted: c.date_deleted, ..self.state.chars };
        }
    }
    fn simple_field(&mut self, name: &str) {
        self.element("<w:fldChar w:fldCharType=\"begin\"/>");
        self.element(&format!("<w:instrText xml:space=\"preserve\"> {name} </w:instrText>"));
        self.element("<w:fldChar w:fldCharType=\"separate\"/>");
        self.element("<w:t>1</w:t>");
        self.element("<w:fldChar w:fldCharType=\"end\"/>");
    }

    /// Closes tables deeper than `n`.
    fn close_tables(&mut self, n: usize) {
        while self.story().tables.len() > n {
            let Some(mut t) = self.story().tables.pop() else { return };
            if !t.cell.is_empty() || !t.cells.is_empty() {
                // A row without its end.
                let def = if self.story().tables.is_empty() { self.row.clone() } else { self.nested_row.clone() };
                Self::end_cell(&mut t);
                let cells = std::mem::take(&mut t.cells);
                t.rows.push(RowDone { def, mark: String::new(), cells });
            }
            let mut o = String::new();
            self.table(&mut o, &t.rows);
            let s = self.story();
            match s.tables.last_mut() {
                Some(l) => l.cell.push_str(&o),
                None => {
                    // Two tables in a row would become one.
                    if s.out.ends_with("</w:tbl>") {
                        s.out.push_str("<w:p/>");
                    }
                    s.out.push_str(&o);
                    s.last_ppr = None;
                }
            }
        }
    }
    fn end_cell(t: &mut Level) {
        let c = std::mem::take(&mut t.cell);
        if t.cells.len() < MAX_CELLS {
            t.cells.push(c);
        } else if let Some(l) = t.cells.last_mut() {
            l.push_str(&c);
        }
    }

    /// Ends the current paragraph at a table depth (0 outside).
    fn end_paragraph(&mut self, depth: usize) {
        self.flush_text();
        let depth = depth.min(MAX_TABLES);
        self.close_tables(depth);
        let mut p = self.state.para.clone();
        let num = if p.ls > 0 { self.ls.get(&p.ls).copied().unwrap_or(0) } else { p.num };
        if num != p.num {
            Rc::make_mut(&mut p).num = num;
        }
        // LibreOffice writes the indent of the paragraph, names the list and writes again the sum
        // of both; reading it back, it leaves the one of the list.
        if p.left_before_list > 0 {
            let level = num.checked_sub(1).and_then(|n| self.nums.get(n)).and_then(|n| self.lists.get(n.list)).and_then(|l| l.levels.get(p.level as usize));
            if let Some(left) = level.map(|l| l.left).filter(|l| *l > 0 && p.left == p.left_before_list + l) {
                Rc::make_mut(&mut p).left = left;
            }
        }
        let mut x = String::with_capacity(self.story().runs.len() + 160);
        x.push_str("<w:p><w:pPr>");
        let style = self.styles.get(&p.style);
        if style.is_some() && p.style != 0 {
            let _ = write!(x, "<w:pStyle w:val=\"S{}\"/>", p.style);
        }
        let of_style = style.map_or(&self.default_para, |s| &s.para);
        if of_style.ls > 0 && p.num == 0 && self.ls.contains_key(&of_style.ls) {
            x.push_str("<w:numPr><w:numId w:val=\"0\"/></w:numPr>");
        }
        self.ppr(&mut x, &p, of_style);
        // The size of an empty line is the one of its mark.
        // And so does the number of a list: with the look the text has at its end.
        let mark = std::mem::take(&mut self.end_mark);
        if num > 0 || !self.story().started {
            // The colour that the level says already, in a group for the end alone, is there for LibreOffice:
            // the one of the end is that of the paragraph.
            let mut chars = self.state.chars;
            let level = num.checked_sub(1).and_then(|n| self.nums.get(n)).and_then(|n| self.lists.get(n.list)).and_then(|l| l.levels.get(p.level as usize));
            if let Some(outer) = self.stack.last().filter(|_| chars.color > 0 && level.and_then(|l| l.chars).is_some_and(|c| c.color == chars.color)) {
                chars.color = outer.chars.color;
            }
            let r = self.run_rpr(Chars { change: 0, vertical: 0, ..chars });
            match r.strip_prefix("<w:rPr>") {
                Some(r) if !mark.is_empty() => {
                    let _ = write!(x, "<w:rPr>{mark}{r}");
                }
                None if !mark.is_empty() => {
                    let _ = write!(x, "<w:rPr>{mark}</w:rPr>");
                }
                _ => x.push_str(&r),
            }
        } else if !mark.is_empty() {
            let _ = write!(x, "<w:rPr>{mark}</w:rPr>");
        }
        let ppr = x.len();
        self.count(ppr);
        x.push_str("</w:pPr>");
        let s = self.story();
        x.push_str(&s.runs);
        x.push_str("</w:p>");
        s.runs.clear();
        s.started = false;
        while s.tables.len() < depth {
            s.tables.push(Level::default());
        }
        let after = std::mem::take(&mut s.after);
        match s.tables.last_mut() {
            Some(l) => {
                l.cell.push_str(&x);
                l.cell.push_str(&after);
            }
            None => {
                s.last_ppr = Some(s.out.len() + ppr);
                s.out.push_str(&x);
                if !after.is_empty() {
                    s.out.push_str(&after);
                    s.last_ppr = None;
                }
            }
        }
    }
    fn depth(&self) -> usize {
        if self.state.para.in_table { self.state.para.depth.max(1) as usize } else { 0 }
    }
    /// `\cell` and `\nestcell`.
    fn cell_end(&mut self, depth: usize) {
        self.end_mark = self.marks(self.state.chars, "/").concat();
        self.end_paragraph(depth.max(1));
        if let Some(t) = self.story().tables.last_mut() {
            Self::end_cell(t);
        }
    }
    /// `\row` and `\nestrow`.
    fn row_end(&mut self, nested: bool) {
        self.flush_text();
        let depth = if nested { self.story().tables.len() } else { 1 };
        if nested && depth < 2 {
            return;
        }
        // Text between the last cell and the end of the row.
        if self.story().started {
            self.end_paragraph(depth.max(1));
        }
        self.close_tables(depth);
        let def = if nested { self.nested_row.clone() } else { self.row.clone() };
        let mark = self.marks(self.state.chars, "/");
        let mark = mark.concat();
        // What a row takes around its cells.
        self.count(300);
        if let Some(t) = self.story().tables.last_mut() {
            if !t.cell.is_empty() {
                Self::end_cell(t);
            }
            if !t.cells.is_empty() {
                let cells = std::mem::take(&mut t.cells);
                t.rows.push(RowDone { def, mark, cells });
            }
        }
    }

    fn finish_story(&mut self) {
        self.flush_text();
        if self.story().started || !self.story().after.is_empty() {
            let d = self.depth();
            self.end_paragraph(d);
        }
        self.close_tables(0);
        let s = self.story();
        if s.out.is_empty() || s.out.ends_with("</w:tbl>") {
            s.out.push_str("<w:p/>");
        }
    }
    /// The end of a section goes in its last paragraph.
    fn end_section(&mut self) {
        if self.stories.len() > 1 || self.state.dest != Dest::Text {
            return;
        }
        self.flush_text();
        if self.story().started {
            self.end_paragraph(0);
        }
        self.close_tables(0);
        let x = self.sect_pr(&self.section);
        let s = self.story();
        match s.last_ppr.take() {
            Some(p) => s.out.insert_str(p, &x),
            None => {
                let _ = write!(s.out, "<w:p><w:pPr>{x}</w:pPr></w:p>");
            }
        }
        // Headers and footers go on until others replace them, as in DOCX.
        self.section.areas = Default::default();
    }
    fn new_story(&mut self, kind: StoryKind, opened: Opened) {
        // Nothing opens inside a header but text boxes; notes have no notes.
        let ok = match kind {
            StoryKind::TextBox => self.stories.len() < 6,
            _ => self.stories.len() == 1,
        };
        if !ok {
            self.state.dest = Dest::Skip;
            return;
        }
        self.stories.push(Story::new(kind));
        self.state.dest = Dest::Text;
        self.state.opened = opened;
        self.state.para = Rc::new(self.default_para.clone());
        self.state.chars = self.plain;
        self.state.nested_row = false;
    }

    /// The end of a group.
    fn close(&mut self) {
        let Some(outer) = self.stack.pop() else { return };
        match self.state.opened {
            Opened::Nothing => {}
            Opened::Field => {
                let open = self.fields.pop();
                self.locked_fields.retain(|k| *k < self.fields.len());
                if let Some(Some(c)) = open {
                    self.as_changed(c);
                    self.element("<w:fldChar w:fldCharType=\"end\"/>");
                }
            }
            Opened::Instruction => {
                self.state.dest = Dest::Text;
                let i = std::mem::take(&mut self.instruction);
                let form = self.form_data();
                if let (Some(q), Some(None)) = (ooxml::ruby::Eq::read(&i), self.fields.last()) {
                    let c = self.instruction_chars;
                    self.as_changed(c);
                    let own = self.state.chars;
                    self.state.chars = Chars { change: own.change, ..c };
                    let rpr = self.run_rpr(self.state.chars);
                    let mut x = q.word(&rpr);
                    if c.change & 2 != 0 {
                        x = x.replace("w:t>", "w:delText>").replace("<w:t ", "<w:delText ");
                    }
                    self.element(&x);
                    self.state.chars = own;
                } else if let Some(f) = self.fields.last_mut().filter(|f| f.is_none() && !i.trim().is_empty()) {
                    *f = Some(self.instruction_chars);
                    let lock = if self.locked_fields.last() == Some(&(self.fields.len() - 1)) { " w:fldLock=\"1\"" } else { "" };
                    self.as_changed(self.instruction_chars);
                    let mut x = String::from("<w:instrText xml:space=\"preserve\">");
                    xml_escape(&mut x, &i);
                    x.push_str("</w:instrText>");
                    if form.is_empty() {
                        self.element(&format!("<w:fldChar w:fldCharType=\"begin\"{lock}/>"));
                    } else {
                        self.element(&format!("<w:fldChar w:fldCharType=\"begin\"{lock}>{form}</w:fldChar>"));
                    }
                    self.element(&x);
                    self.element("<w:fldChar w:fldCharType=\"separate\"/>");
                }
            }
            Opened::Name(k) => self.end_name(k),
            Opened::Math(m) => self.end_math(m),
            Opened::Background => self.extra_data.in_background = false,
            Opened::Comment => {
                self.finish_story();
                let Some(s) = self.stories.pop() else { return };
                self.state = outer;
                self.end_comment(s);
                return;
            }
            Opened::Picture => self.end_picture(matches!(outer.dest, Dest::Shape | Dest::ShapeValue)),
            Opened::Note(end) => {
                self.finish_story();
                let Some(s) = self.stories.pop() else { return };
                let k = end as usize;
                self.note_count[k] += 1;
                let tag = if end { "endnote" } else { "footnote" };
                let n = self.note_count[k];
                let (o, r) = &mut self.notes[k];
                let _ = write!(o, "<w:{tag} w:id=\"{n}\">{}</w:{tag}>", s.out);
                r.extend(s.rels);
                self.state = outer;
                let v = std::mem::replace(&mut self.state.chars.vertical, 1);
                self.element(&format!("<w:{tag}Reference w:id=\"{n}\"/>"));
                self.state.chars.vertical = v;
                return;
            }
            Opened::Area(k) => {
                self.finish_story();
                let Some(s) = self.stories.pop() else { return };
                if self.areas.len() < 3000 {
                    let n = self.areas.len() + 1;
                    let kind = if k < 3 { "header" } else { "footer" };
                    let (id, name) = (format!("area{n}"), format!("{kind}{n}.xml"));
                    self.stories[0].rels.push((id.clone(), kind.into(), name.clone()));
                    self.areas.push((name, s.out, s.rels));
                    // `\header` with facing pages is for all of them.
                    if k % 3 == 0 && self.section.areas[k as usize + 1].is_none() {
                        self.section.areas[k as usize + 1] = Some(id.clone());
                    }
                    self.section.areas[k as usize] = Some(id);
                }
            }
            Opened::TextBox => {
                self.finish_story();
                let Some(s) = self.stories.pop() else { return };
                self.story().rels.extend(s.rels);
                match self.shapes.last_mut() {
                    Some(b) => b.text.get_or_insert_default().push_str(&s.out),
                    None => self.story().after.push_str(&s.out),
                }
            }
            Opened::Shape => {
                self.state = outer;
                return self.end_shape();
            }
            Opened::Property if self.state.dest == Dest::PictureMore => {
                let (n, v) = std::mem::take(&mut self.property);
                if self.picture.props.len() < 64 {
                    self.picture.props.push((n.trim().to_string(), v));
                }
            }
            Opened::Property => self.end_property(),
            Opened::Style => {
                let name = std::mem::take(&mut self.name).trim().to_string();
                let (id, base, kind) = self.style;
                if kind == 2 && (1..=65_535).contains(&id) && !name.is_empty() && self.extra_data.char_styles.len() < 4000 {
                    let chars = Chars { change: 0, ..self.state.chars };
                    if chars != self.plain || name != "Default Paragraph Font" {
                        self.extra_data.char_styles.entry(id as u16).or_insert(Style { name: name.clone(), base: None, para: Para::default(), chars });
                    }
                }
                if kind == 1 && !self.styles.contains_key(&id) && self.styles.len() < 4000 {
                    let base = base.filter(|b| *b != id && self.styles.contains_key(b));
                    if let Some(c) = base.and_then(|b| self.styles.get(&b)).map(|s| s.chars) {
                        self.unsaid_as_in(c);
                    }
                    let mut para = (*self.state.para).clone();
                    // The headings of Word, whatever the language they were written in.
                    let heading = name.to_lowercase().strip_prefix("heading ").and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=9).contains(n));
                    if let Some(n) = heading.filter(|_| para.outline == NOT_SAID) {
                        para.outline = n - 1;
                    }
                    para.num = 0;
                    let name = if name.is_empty() { format!("Style {id}") } else { name };
                    self.styles.insert(id, Style { name, base, para, chars: Chars { change: 0, ..self.state.chars } });
                }
                self.style = (0, None, 1);
            }
            Opened::ListLevel => {
                let (p, font) = (self.state.para.clone(), self.state.chars.font);
                let chars = Chars { font: 0, change: 0, ..self.state.chars };
                let plain = Chars { font: 0, ..self.plain };
                if let Some(l) = self.lists.last_mut().and_then(|l| l.levels.last_mut()) {
                    (l.left, l.first) = (p.left, p.first);
                    l.font = (l.format == 23 && font != 0).then_some(font);
                    l.chars = (chars != plain).then_some(chars);
                    l.tab = p.tabs.first().map(|t| t.pos);
                }
            }
            Opened::LevelText => {
                let v = std::mem::take(&mut self.level_chars);
                let n = v.first().copied().unwrap_or(0) as usize;
                let mut t = String::new();
                for c in v.iter().skip(1).take(n) {
                    match c {
                        0..=8 => {
                            let _ = write!(t, "%{}", c + 1);
                        }
                        _ => t.extend(char::from_u32(*c)),
                    }
                }
                if let Some(l) = self.lists.last_mut().and_then(|l| l.levels.last_mut()) {
                    l.text = t;
                }
            }
            Opened::Override => {
                let (id, ls, starts) = std::mem::take(&mut self.over);
                if let Some(list) = self.list_ids.get(&id).copied().filter(|_| self.nums.len() < MAX_LISTS) {
                    self.nums.push(Num { list, starts });
                    self.ls.insert(ls, self.nums.len());
                }
            }
            Opened::Old => {
                let o = std::mem::take(&mut self.old);
                self.state = outer;
                let mut n = 0;
                if !o.ends && self.lists.len() < MAX_LISTS && self.nums.len() < MAX_LISTS {
                    let bullet = o.level.format == 23;
                    let text = if bullet { o.before } else { format!("{}%1{}", o.before, o.after) };
                    let font = o.level.font.filter(|_| bullet);
                    self.lists.push(List { levels: vec![ListLevel { text, font, left: 360, first: -360, ..o.level }] });
                    self.nums.push(Num { list: self.lists.len() - 1, starts: vec![] });
                    n = self.nums.len();
                }
                let p = Rc::make_mut(&mut self.state.para);
                (p.num, p.level) = (n, 0);
                return;
            }
        }
        let fonts = self.state.dest == Dest::Fonts && outer.dest != Dest::Fonts;
        self.state = outer;
        if fonts {
            self.end_fonts();
        }
    }

    /// `within`: it is of a shape, and not of the text.
    fn end_picture(&mut self, within: bool) {
        let mut p = std::mem::take(&mut self.picture);
        self.state.dest = Dest::Text;
        if p.data.starts_with(b"\x89PNG") {
            p.kind = "png";
        } else if p.data.starts_with(&[0xFF, 0xD8]) {
            p.kind = "jpeg";
        } else if p.kind == "bmp" && p.data.len() > 40 {
            p.data = crate::doc::image::bmp(&p.data);
        } else if matches!(p.kind, "emf" | "wmf") && p.data.len() > 40 {
            if p.data.get(40..44) == Some(b" EMF") {
                p.kind = "emf";
            } else {
                // Sizes of a WMF are in hundredths of a millimetre, not in pixels.
                (p.width, p.height) = (p.width.saturating_mul(144) / 3810, p.height.saturating_mul(144) / 3810);
            }
        } else {
            if !p.data.is_empty() {
                self.warn("las imágenes PICT no se ven");
            }
            return;
        }
        let side = |goal: i64, own: i64, scale: i64| {
            let t = if goal > 0 { goal } else { own.saturating_mul(15) };
            let t = if t > 0 { t.min(200_000) } else { 1440 };
            (t * scale.clamp(1, 10_000) / 100 * 635).clamp(9525, 31_680 * 635)
        };
        let (w, h) = (side(p.goal[0], p.width, p.scale[0]), side(p.goal[1], p.height, p.scale[1]));
        let n = self.media.len() + 1;
        let (id, name) = (format!("media{n}"), format!("image{n}.{}", p.kind));
        self.media.push((name.clone(), p.data));
        self.story().rels.push((id.clone(), "image".into(), format!("media/{name}")));
        if let Some(s) = self.shapes.last_mut().filter(|_| within) {
            s.picture = Some((id, name, w, h));
            return;
        }
        self.flush_text();
        let c = self.state.chars;
        // The goal is of the whole picture, and what is cut goes out of it.
        let mut cut = String::new();
        let (mut w, mut h) = (w, h);
        if p.crop.iter().any(|c| *c != 0) && p.goal[0] > 0 && p.goal[1] > 0 {
            let part = [0, 1, 2, 3].map(|k| (p.crop[k] as f64 / p.goal[k % 2] as f64).clamp(-1., 0.95));
            let left = [1. - part[0] - part[2], 1. - part[1] - part[3]];
            if left[0] > 0.01 && left[1] > 0.01 {
                (w, h) = ((w as f64 * left[0]) as i64, (h as f64 * left[1]) as i64);
                let v = part.map(|p| (p * 100_000.).round() as i64);
                cut = format!("<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v[0], v[1], v[2], v[3]);
            }
        }
        let said = |k: &str| p.props.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
        let number = |k: &str| said(k).and_then(|v| v.trim().parse::<i64>().ok());
        let light = crate::art::light(number("pictureContrast"), number("pictureBrightness"));
        let mut alt = String::new();
        xml_escape(&mut alt, said("wzDescription").unwrap_or("").trim_end_matches('\0'));
        self.push_run(c, |o| o.push_str(&output::drawing(n, &id, w, h, &alt, &light, &cut)));
    }

    /// A backslash: a symbol or a word.
    fn control(&mut self) {
        self.i += 1;
        let Some(&c) = self.b.get(self.i) else { return };
        if !c.is_ascii_alphabetic() {
            self.i += 1;
            if c == b'\'' {
                let v = self.b.get(self.i).copied().and_then(hex).zip(self.b.get(self.i + 1).copied().and_then(hex));
                let Some((a, b)) = v else { return };
                self.i += 2;
                if self.skip > 0 {
                    self.skip -= 1;
                    return;
                }
                self.byte(a << 4 | b);
                return;
            }
            if self.skip > 0 && c != b'*' {
                self.skip -= 1;
                return;
            }
            match c {
                b'*' => self.star = true,
                b'~' => self.char('\u{A0}'),
                b'_' => self.element("<w:noBreakHyphen/>"),
                b'-' => self.element("<w:softHyphen/>"),
                b'\r' | b'\n' => self.word("par", None),
                b'\t' => self.word("tab", None),
                b'\\' | b'{' | b'}' => self.char(c as char),
                _ => {}
            }
            return;
        }
        let from = self.i;
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let word = std::str::from_utf8(&self.b[from..self.i]).unwrap_or("");
        let negative = self.b.get(self.i) == Some(&b'-') && self.b.get(self.i + 1).is_some_and(u8::is_ascii_digit);
        self.i += negative as usize;
        let mut n: Option<i32> = None;
        while let Some(d) = self.b.get(self.i).filter(|c| c.is_ascii_digit()) {
            n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add((d - b'0') as i32));
            self.i += 1;
        }
        let n = n.map(|n| if negative { -n } else { n });
        if self.b.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
        if word == "bin" {
            let len = n.unwrap_or(0).max(0) as usize;
            let v = &self.b[self.i..self.i.saturating_add(len).min(self.b.len())];
            self.i += v.len();
            if self.state.dest == Dest::Picture {
                self.picture.data.extend_from_slice(v);
            }
            return;
        }
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.word(word, n);
    }
    fn byte(&mut self, b: u8) {
        match self.state.dest {
            Dest::Skip | Dest::Shape => return,
            // The length and the levels are numbers, not characters.
            Dest::LevelText if self.level_chars.is_empty() || b < 9 => {
                if self.level_chars.len() < 256 {
                    self.level_chars.push(b as u32);
                }
                return;
            }
            _ => {}
        }
        let page = self.char_page();
        if codepage::double(page) && b >= 0x80 {
            // Its second byte: another `\'hh`, or a character as it is.
            if self.b[self.i..].starts_with(b"\\'") {
                self.i = (self.i + 4).min(self.b.len());
            } else if self.b.get(self.i).is_some_and(|c| !matches!(c, b'\\' | b'{' | b'}')) {
                self.i += 1;
            }
            self.double_bytes(&[b, b]);
            return;
        }
        self.char(codepage::decode(page, b));
    }
    fn unicode(&mut self, n: i32) {
        self.skip = self.state.fallback as usize;
        let u = n as u16;
        let c = match (self.high.take(), u) {
            (_, 0xD800..=0xDBFF) => {
                self.high = Some(u);
                return;
            }
            (Some(h), 0xDC00..=0xDFFF) => char::from_u32(0x10000 + ((h as u32 - 0xD800) << 10) + (u as u32 - 0xDC00)),
            (_, u) => char::from_u32(u as u32),
        };
        self.char(c.unwrap_or('\u{FFFD}'));
    }

    fn para(&mut self) -> &mut Para {
        Rc::make_mut(&mut self.state.para)
    }
    fn para_flag(&mut self, k: u16, on: bool) {
        let p = self.para();
        p.flags = if on { p.flags | k } else { p.flags & !k };
    }
    fn char_flag(&mut self, k: u16, on: bool) {
        let f = &mut self.state.chars.flags;
        *f = if on { *f | k } else { *f & !k };
    }
    fn row_def(&mut self) -> &mut RowDef {
        Rc::make_mut(if self.state.nested_row { &mut self.nested_row } else { &mut self.row })
    }
    fn cell_def(&mut self) -> &mut CellDef {
        if self.state.nested_row { &mut self.nested_cell } else { &mut self.cell }
    }
    fn change_border(&mut self, f: impl Fn(&mut Border)) {
        let e = self.edge;
        let go = |b: &mut Option<Border>| f(b.get_or_insert_with(Border::default));
        match e {
            Edge::None => {}
            Edge::Letters => go(&mut self.state.chars.border),
            Edge::Para(k) => go(&mut self.para().borders[k]),
            Edge::Between => go(&mut self.para().between),
            Edge::Box => self.para().borders.iter_mut().for_each(go),
            Edge::Cell(k) => go(&mut self.cell_def().borders[k]),
            Edge::Row(k) => go(&mut self.row_def().borders[k]),
            Edge::Page(k) => go(&mut self.section.borders[k]),
        }
    }
    fn font_of(&mut self, id: i32) -> u16 {
        if let Some(f) = self.font_ids.get(&id) {
            return *f;
        }
        if self.state.dest == Dest::Fonts && self.fonts.len() < MAX_FONTS {
            self.fonts.push(Font { name: String::new(), page: None });
            let i = (self.fonts.len() - 1) as u16;
            self.font_ids.insert(id, i);
            return i;
        }
        0
    }

    /// Words that only make sense in one destination; `true` if it was one.
    fn word_in(&mut self, w: &str, n: Option<i32>, star: bool) -> bool {
        let v = n.unwrap_or(0);
        match self.state.dest {
            Dest::Fonts => match w {
                "f" => {
                    self.name.clear();
                    self.state.chars.font = self.font_of(v);
                }
                "fcharset" => {
                    let i = self.state.chars.font as usize;
                    if let Some(f) = self.fonts.get_mut(i).filter(|_| i > 0) {
                        f.page = codepage::of_charset(v);
                    }
                }
                _ => return false,
            },
            Dest::Colors => {
                let shift = match w {
                    "red" => 16,
                    "green" => 8,
                    "blue" => 0,
                    _ => return true,
                };
                let c = self.rgb.get_or_insert(0);
                *c = *c & !(0xFF << shift) | (v.clamp(0, 255) as u32) << shift;
            }
            Dest::Styles => {
                let other = matches!(w, "cs" | "ds" | "ts" | "tsrowd");
                if star && !other {
                    return false;
                }
                // The first word of each entry; the default style may not say its number.
                if self.state.opened == Opened::Nothing && w != "stylesheet" {
                    self.state.opened = Opened::Style;
                    self.state.said = [false; 2];
                    self.style = (0, None, 1);
                    self.name.clear();
                }
                match w {
                    "s" => self.style.0 = v,
                    "sbasedon" => self.style.1 = Some(v),
                    "snext" | "slink" => {}
                    "cs" => (self.style.0, self.style.2) = (v, 2),
                    _ if other => self.style.2 = 0,
                    _ => return false,
                }
            }
            Dest::Lists => {
                match w {
                    "list" if self.lists.len() < MAX_LISTS => self.lists.push(List::default()),
                    "listlevel" => {
                        if let Some(l) = self.lists.last_mut().filter(|l| l.levels.len() < 9) {
                            l.levels.push(ListLevel { start: 1, ..ListLevel::default() });
                            self.state.opened = Opened::ListLevel;
                            self.state.para = Rc::new(Para::default());
                            self.state.chars = Chars { font: 0, ..self.plain };
                        } else {
                            self.state.dest = Dest::Skip;
                        }
                    }
                    "leveltext" => {
                        self.state.dest = Dest::LevelText;
                        self.state.opened = Opened::LevelText;
                        self.level_chars.clear();
                    }
                    "levelnumbers" | "listname" | "liststylename" => self.state.dest = Dest::Skip,
                    "listid" => {
                        if !self.lists.is_empty() {
                            self.list_ids.entry(v).or_insert(self.lists.len() - 1);
                        }
                    }
                    "levelnfc" | "levelnfcn" | "levelstartat" | "leveljc" | "leveljcn" | "levelfollow" | "levelnorestart" | "levellegal" => {
                        if let Some(l) = self.lists.last_mut().and_then(|l| l.levels.last_mut()) {
                            match w {
                                "levelnfc" | "levelnfcn" => l.format = v,
                                "levelstartat" => l.start = v,
                                "levelfollow" => l.follow = v,
                                "levelnorestart" => l.goes_on = v != 0,
                                "levellegal" => l.legal = v != 0,
                                _ => l.align = v.max(0),
                            }
                        }
                    }
                    _ => return false,
                }
            }
            Dest::Overrides => match w {
                "listoverride" => {
                    self.over = Default::default();
                    self.state.opened = Opened::Override;
                }
                "listid" => self.over.0 = v,
                "ls" => self.over.1 = v,
                "levelstartat" => {
                    let k = self.over.2.len();
                    if k < 9 {
                        self.over.2.push((k, v.clamp(0, 32_767)));
                    }
                }
                _ => {}
            },
            Dest::Picture => {
                let long = v as i64;
                let p = &mut self.picture;
                match w {
                    "pngblip" => p.kind = "png",
                    "jpegblip" => p.kind = "jpeg",
                    "dibitmap" => p.kind = "bmp",
                    "emfblip" => p.kind = "emf",
                    "wmetafile" => p.kind = "wmf",
                    "picw" => p.width = long,
                    "pich" => p.height = long,
                    "picwgoal" => p.goal[0] = long,
                    "pichgoal" => p.goal[1] = long,
                    "picscalex" => p.scale[0] = long,
                    "picscaley" => p.scale[1] = long,
                    "piccropl" => p.crop[0] = long,
                    "piccropt" => p.crop[1] = long,
                    "piccropr" => p.crop[2] = long,
                    "piccropb" => p.crop[3] = long,
                    "picprop" => self.state.dest = Dest::PictureMore,
                    "blipuid" => self.state.dest = Dest::Skip,
                    _ => {}
                }
            }
            Dest::PictureMore => match w {
                "sp" if self.state.opened == Opened::Nothing => {
                    self.state.opened = Opened::Property;
                    self.property = Default::default();
                }
                "sn" => self.state.dest = Dest::ShapeName,
                "sv" => self.state.dest = Dest::ShapeValue,
                _ => {}
            },
            Dest::Info => return self.info_word(w, v),
            Dest::Form => return self.form_word(w, v),
            Dest::Math => return self.math_word(w, v),
            Dest::Name if matches!(self.state.opened, Opened::Math(math::Math::Run)) => return self.math_word(w, v),
            // An index entry says inside who inserted or deleted it.
            Dest::Name if matches!(w, "revised" | "revauth" | "revdttm" | "deleted" | "revauthdel" | "revdttmdel") => return false,
            Dest::Name => match w {
                "u" | "uc" | "tab" | "emdash" | "endash" | "bullet" | "lquote" | "rquote" | "ldblquote" | "rdblquote" => return false,
                _ => {}
            },
            Dest::Shape => self.shape_word(w, v),
            Dest::ShapeName | Dest::ShapeValue => match w {
                "pict" if self.state.opened == Opened::Nothing => self.start_picture(),
                "u" | "uc" => return false,
                _ => {}
            },
            Dest::Old | Dest::OldBefore | Dest::OldAfter => {
                let l = &mut self.old.level;
                match w {
                    "pntxtb" => self.state.dest = Dest::OldBefore,
                    "pntxta" => self.state.dest = Dest::OldAfter,
                    "pnlvlblt" => l.format = 23,
                    "pnlvlcont" => self.old.ends = true,
                    "pndec" => l.format = 0,
                    "pnucrm" => l.format = 1,
                    "pnlcrm" => l.format = 2,
                    "pnucltr" => l.format = 3,
                    "pnlcltr" => l.format = 4,
                    "pnstart" => l.start = v,
                    "pnf" => {
                        let f = self.font_of(v);
                        self.old.level.font = Some(f).filter(|f| *f != 0);
                        self.state.chars.font = f;
                    }
                    "u" | "uc" => return false,
                    _ => {}
                }
            }
            Dest::Skip => {
                // The Unicode version of something written twice.
                if w == "ud" {
                    self.state.dest = self.before_upr;
                } else if w == "upr" {
                    // Within what is not read, both.
                    self.before_upr = Dest::Skip;
                }
            }
            _ => return false,
        }
        true
    }
    fn start_picture(&mut self) {
        self.state.dest = Dest::Picture;
        self.state.opened = Opened::Picture;
        self.picture = Picture { scale: [100; 2], ..Picture::default() };
    }

    fn word(&mut self, w: &str, n: Option<i32>) {
        let star = std::mem::take(&mut self.star);
        if self.word_in(w, n, star) {
            return;
        }
        let v = n.unwrap_or(0);
        let on = v != 0 || n.is_none();
        let text = self.state.dest == Dest::Text;
        let short = |v: i32| v.clamp(-31_680, 31_680);
        if self.more_word(w, n) {
            return;
        }
        match w {
            // ---- Characters ----
            "u" => self.unicode(v),
            "uc" => self.state.fallback = v.clamp(0, 255) as u8,
            "b" => self.char_flag(BOLD, on),
            "i" => self.char_flag(ITALIC, on),
            "caps" => self.char_flag(CAPS, on),
            "scaps" => self.char_flag(SMALL_CAPS, on),
            "strike" => self.char_flag(STRIKE, on),
            "striked" => self.char_flag(DOUBLE_STRIKE, on),
            "v" => self.char_flag(HIDDEN, on),
            "f" => {
                self.state.chars.font = self.font_of(v);
                self.state.said[0] = true;
            }
            "fs" => {
                self.state.chars.size = v.clamp(2, 3276) as u16;
                self.state.said[1] = true;
            }
            "cf" => self.state.chars.color = v.clamp(0, 4095) as u16,
            "cb" | "chcbpat" | "highlight" => self.state.chars.background = v.clamp(0, 4095) as u16,
            "ulnone" => self.state.chars.underline = 0,
            "olnone" => self.state.chars.overline = 0,
            "olc" => self.state.chars.over_color = v.clamp(0, 4095) as u16,
            "ul" | "ulw" | "uldb" | "uld" | "ulth" | "uldash" | "uldashd" | "uldashdd" | "ulwave" | "ulthd" | "ulthdash" | "ulthdashd" | "ulthdashdd" | "ulhwave" | "ulldash" | "ululdbwave" | "ulthldash" => {
                const WORDS: [&str; 17] = ["ul", "ulw", "uldb", "uld", "ulth", "uldash", "uldashd", "uldashdd", "ulwave", "ulthd", "ulthdash", "ulthdashd", "ulthdashdd", "ulhwave", "ulldash", "ululdbwave", "ulthldash"];
                self.state.chars.underline = if on { WORDS.iter().position(|x| *x == w).map_or(1, |k| k as u8 + 1) } else { 0 };
            }
            "ol" | "olw" | "oldb" | "old" | "olth" | "oldash" | "oldashd" | "oldashdd" | "olwave" | "olthd" | "olthdash" | "olthdashd" | "olthdashdd" | "olhwave" | "olldash" | "ololdbwave" | "olthldash" => {
                const WORDS: [&str; 17] = ["ol", "olw", "oldb", "old", "olth", "oldash", "oldashd", "oldashdd", "olwave", "olthd", "olthdash", "olthdashd", "olthdashdd", "olhwave", "olldash", "ololdbwave", "olthldash"];
                self.state.chars.overline = if on { WORDS.iter().position(|x| *x == w).map_or(1, |k| k as u8 + 1) } else { 0 };
            }
            "super" => self.state.chars.vertical = on as u8,
            "sub" => self.state.chars.vertical = 2 * on as u8,
            "nosupersub" => self.state.chars.vertical = 0,
            "up" => self.state.chars.raised = n.unwrap_or(6).clamp(-3000, 3000) as i16,
            "dn" => self.state.chars.raised = -(n.unwrap_or(6).clamp(-3000, 3000) as i16),
            "kerning" => self.state.chars.kern = v.clamp(0, 3276) as u16,
            "expndtw" => self.state.chars.spacing = v.clamp(-31_680, 31_680) as i16,
            "lang" => self.state.chars.lang = v.clamp(0, 65_535) as u16,
            "revised" => self.state.chars.change = self.state.chars.change & 2 | on as u8,
            "deleted" => self.state.chars.change = self.state.chars.change & 1 | 2 * on as u8,
            "revauth" => self.state.chars.author = v.clamp(0, 65_535) as u16,
            "revauthdel" => self.state.chars.author_deleted = v.clamp(0, 65_535) as u16,
            "plain" => {
                self.state.chars = self.plain;
                self.state.said = [false; 2];
                self.state.assoc = 0;
            }
            // ---- Characters by name ----
            "tab" => match self.state.dest {
                Dest::Instruction | Dest::Name => self.char(' '),
                _ => self.element("<w:tab/>"),
            },
            "line" | "softline" => self.element("<w:br/>"),
            "page" => self.element("<w:br w:type=\"page\"/>"),
            "column" => self.element("<w:br w:type=\"column\"/>"),
            "emdash" => self.char('—'),
            "endash" => self.char('–'),
            "emspace" => self.char('\u{2003}'),
            "enspace" => self.char('\u{2002}'),
            "qmspace" => self.char('\u{2005}'),
            "bullet" => self.char('•'),
            "lquote" => self.char('‘'),
            "rquote" => self.char('’'),
            "ldblquote" => self.char('“'),
            "rdblquote" => self.char('”'),
            "zwj" => self.char('\u{200D}'),
            "zwnj" => self.char('\u{200C}'),
            "ltrmark" => self.char('\u{200E}'),
            "rtlmark" => self.char('\u{200F}'),
            "chpgn" => self.simple_field("PAGE"),
            "sectnum" => self.simple_field("SECTION"),
            "chdate" => self.simple_field("DATE"),
            "chtime" => self.simple_field("TIME"),
            "chftn" => match self.story().kind {
                StoryKind::Note(end) => {
                    let v = std::mem::replace(&mut self.state.chars.vertical, 1);
                    self.element(if end { "<w:endnoteRef/>" } else { "<w:footnoteRef/>" });
                    self.state.chars.vertical = v;
                }
                // The one in the text comes with its note.
                _ => {}
            },
            // ---- Paragraphs ----
            "par" if text => {
                let d = self.depth();
                self.end_mark = self.marks(self.state.chars, "/").concat();
                self.end_paragraph(d);
            }
            "pard" => {
                self.state.para = Rc::new(self.default_para.clone());
                self.next_tab = ("left", "none");
                self.edge = Edge::None;
            }
            "s" => {
                self.para().style = v;
                if let Some(c) = self.styles.get(&v).map(|s| s.chars) {
                    self.unsaid_as_in(c);
                }
            }
            "ql" => self.para().align = "left",
            "qr" => self.para().align = "right",
            "qc" => self.para().align = "center",
            "qj" => self.para().align = "both",
            "qt" => self.para().align = "thaiDistribute",
            "qd" => self.para().align = "distribute",
            "li" | "lin" => self.para().left = short(v),
            "ri" | "rin" => self.para().right = short(v),
            "fi" => self.para().first = short(v),
            "sb" => self.para().before = short(v),
            "sa" => self.para().after = short(v),
            "sl" => self.para().line = if v.abs() == 1000 && n == Some(1000) { 0 } else { short(v) },
            "slmult" => self.para().line_multiple = v == 1,
            "keep" => self.para_flag(KEEP_LINES, on),
            "keepn" => self.para_flag(KEEP_NEXT, on),
            "pagebb" => self.para_flag(PAGE_BREAK, on),
            "widctlpar" => self.para_flag(WIDOWS, on),
            "nowidctlpar" => self.para_flag(WIDOWS, false),
            "contextualspace" => self.para_flag(CONTEXTUAL, on),
            "outlinelevel" => self.para().outline = v.clamp(0, 9) as u8,
            "cbpat" => self.para().background = v.clamp(0, 4095) as u16,
            "intbl" => self.para().in_table = true,
            "itap" => {
                let p = self.para();
                p.depth = v.clamp(0, MAX_TABLES as i32) as u8;
                p.in_table = v > 0;
            }
            "ls" => {
                let p = self.para();
                (p.ls, p.left_before_list) = (v, p.left);
            }
            "ilvl" => self.para().level = v.clamp(0, 8) as u8,
            "tqc" => self.next_tab.0 = "center",
            "tqr" => self.next_tab.0 = "right",
            "tqdec" => self.next_tab.0 = "decimal",
            "tldot" => self.next_tab.1 = "dot",
            "tlmdot" => self.next_tab.1 = "middleDot",
            "tlhyph" => self.next_tab.1 = "hyphen",
            "tlul" | "tlth" => self.next_tab.1 = "underscore",
            "tx" | "tb" => {
                let (kind, leader) = std::mem::replace(&mut self.next_tab, ("left", "none"));
                let p = self.para();
                if p.tabs.len() < 64 {
                    p.tabs.push(Tab { pos: short(v), kind: if w == "tb" { "bar" } else { kind }, leader });
                }
            }
            // ---- Borders ----
            "brdrt" => self.edge = Edge::Para(0),
            "brdrl" => self.edge = Edge::Para(1),
            "brdrb" => self.edge = Edge::Para(2),
            "brdrr" => self.edge = Edge::Para(3),
            "box" => self.edge = Edge::Box,
            "clbrdrt" => self.edge = Edge::Cell(0),
            "clbrdrl" => self.edge = Edge::Cell(1),
            "clbrdrb" => self.edge = Edge::Cell(2),
            "clbrdrr" => self.edge = Edge::Cell(3),
            "trbrdrt" => self.edge = Edge::Row(0),
            "trbrdrl" => self.edge = Edge::Row(1),
            "trbrdrb" => self.edge = Edge::Row(2),
            "trbrdrr" => self.edge = Edge::Row(3),
            "trbrdrh" => self.edge = Edge::Row(4),
            "trbrdrv" => self.edge = Edge::Row(5),
            "chbrdr" => {
                self.edge = Edge::Letters;
                self.change_border(|_| {});
            }
            "brdrbtw" => self.edge = Edge::Between,
            // It is beside the kind of line, not instead of it.
            "brdrsh" => {
                if matches!(self.edge, Edge::Para(_) | Edge::Box) {
                    self.para_flag(BOX_SHADOW, on);
                }
                self.change_border(|b| b.kind = if b.kind == "nil" { "single" } else { b.kind });
            }
            "faauto" | "fafixed" => self.para().font_align = "auto",
            "fahang" => self.para().font_align = "top",
            "facenter" => self.para().font_align = "center",
            "faroman" => self.para().font_align = "baseline",
            "favar" => self.para().font_align = "bottom",
            "brdrbar" | "cldglu" | "cldgll" => self.edge = Edge::None,
            "brdrs" | "brdrth" | "brdrhair" | "brdrdb" | "brdrdot" | "brdrdash" | "brdrdashsm" | "brdrdashd" | "brdrdashdd" | "brdrtriple" | "brdrwavy" | "brdrwavydb" | "brdremboss" | "brdrengrave" | "brdroutset" | "brdrinset" | "brdrnone" | "brdrnil"
            | "brdrtnthsg" | "brdrthtnsg" | "brdrtnthtnsg" | "brdrtnthmg" | "brdrthtnmg" | "brdrtnthtnmg" | "brdrtnthlg" | "brdrthtnlg" | "brdrtnthtnlg" | "brdrdashdotstr" => {
                let kind = match w {
                    "brdrth" => "thick",
                    "brdrdb" => "double",
                    "brdrdot" => "dotted",
                    "brdrdash" => "dashed",
                    "brdrdashsm" => "dashSmallGap",
                    "brdrdashd" => "dotDash",
                    "brdrdashdd" => "dotDotDash",
                    "brdrtriple" => "triple",
                    "brdrwavy" => "wave",
                    "brdrwavydb" => "doubleWave",
                    "brdremboss" => "threeDEmboss",
                    "brdrengrave" => "threeDEngrave",
                    "brdroutset" => "outset",
                    "brdrinset" => "inset",
                    "brdrtnthsg" => "thinThickSmallGap",
                    "brdrthtnsg" => "thickThinSmallGap",
                    "brdrtnthtnsg" => "thinThickThinSmallGap",
                    "brdrtnthmg" => "thinThickMediumGap",
                    "brdrthtnmg" => "thickThinMediumGap",
                    "brdrtnthtnmg" => "thinThickThinMediumGap",
                    "brdrtnthlg" => "thinThickLargeGap",
                    "brdrthtnlg" => "thickThinLargeGap",
                    "brdrtnthtnlg" => "thinThickThinLargeGap",
                    "brdrdashdotstr" => "dashDotStroked",
                    "brdrnone" | "brdrnil" => "nil",
                    _ => "single",
                };
                self.change_border(|b| b.kind = kind);
            }
            "brdrw" => self.change_border(|b| b.width = v.clamp(0, 255) as u16),
            "brsp" => self.change_border(|b| b.space = v.clamp(0, 640) as u16),
            "brdrcf" => self.change_border(|b| b.color = v.clamp(0, 4095) as u16),
            // ---- Tables ----
            "trowd" => {
                *self.row_def() = RowDef::default();
                *self.cell_def() = CellDef::default();
                self.edge = Edge::None;
            }
            "cellx" => {
                let mut c = std::mem::take(self.cell_def());
                let r = self.row_def();
                // Edges never go back.
                c.right = short(v).max(r.cells.last().map_or(r.left, |l| l.right));
                if r.cells.len() < MAX_CELLS {
                    r.cells.push(c);
                }
                self.edge = Edge::None;
            }
            "trleft" => self.row_def().left = short(v),
            _ if w.starts_with('t') && self.row_def().placed.rtf(w, v, on) => {}
            "trgaph" => self.row_def().gap = short(v),
            // Cell margins said one by one win over half the gap between columns.
            "trpaddl" => self.row_def().gap = short(v),
            // Word writes the left one as the top one and the other way round, and all do the same.
            "clpadl" => self.cell_def().pads[0] = Some(short(v)),
            "clpadt" => self.cell_def().pads[1] = Some(short(v)),
            "clpadb" => self.cell_def().pads[2] = Some(short(v)),
            "clpadr" => self.cell_def().pads[3] = Some(short(v)),
            "cltxbtlr" => self.cell_def().turned = "btLr",
            "cltxtbrl" => self.cell_def().turned = "tbRl",
            "trrh" => self.row_def().height = short(v),
            "trhdr" => self.row_def().header = on,
            "trkeep" => self.row_def().keep = on,
            "trqc" => self.row_def().align = "center",
            "trqr" => self.row_def().align = "right",
            "clvmgf" => self.cell_def().vertical_merge = 1,
            "clvmrg" => self.cell_def().vertical_merge = 2,
            "clmrg" => self.cell_def().merged_left = true,
            "clvertalc" => self.cell_def().vertical = "center",
            "clvertalb" => self.cell_def().vertical = "bottom",
            "clcbpat" => self.cell_def().background = v.clamp(0, 4095) as u16,
            "cell" if text => self.cell_end(1),
            "row" if text => self.row_end(false),
            "nestcell" if text => {
                let d = self.depth().max(2);
                self.cell_end(d);
            }
            "nestrow" if text => self.row_end(true),
            "nesttableprops" => self.state.nested_row = true,
            // ---- Sections and pages ----
            "sect" => self.end_section(),
            "sectd" => {
                let d = &self.document;
                let areas = std::mem::take(&mut self.section.areas);
                self.section = Section { areas, width: d.width, height: d.height, margins: d.margins, header: d.header, footer: d.footer, landscape: d.landscape, gutter: d.gutter, title: false, ..Section::default() };
            }
            "paperw" | "paperh" | "margl" | "margr" | "margt" | "margb" | "landscape" | "headery" | "footery" | "pgwsxn" | "pghsxn" | "marglsxn" | "margrsxn" | "margtsxn" | "margbsxn" | "lndscpsxn" | "gutter" | "guttersxn" => {
                let whole = matches!(w, "paperw" | "paperh" | "margl" | "margr" | "margt" | "margb" | "landscape" | "gutter");
                for s in [Some(&mut self.section), whole.then_some(&mut self.document)].into_iter().flatten() {
                    match w {
                        "paperw" | "pgwsxn" => s.width = v,
                        "paperh" | "pghsxn" => s.height = v,
                        "margt" | "margtsxn" => s.margins[0] = v,
                        "margr" | "margrsxn" => s.margins[1] = v,
                        "margb" | "margbsxn" => s.margins[2] = v,
                        "margl" | "marglsxn" => s.margins[3] = v,
                        "headery" => s.header = v,
                        "footery" => s.footer = v,
                        "gutter" | "guttersxn" => s.gutter = v,
                        _ => s.landscape = true,
                    }
                }
            }
            "cols" => self.section.columns = v,
            "colsx" => self.section.gap = v,
            "linebetcol" => self.section.line = true,
            "sbknone" => self.section.start = "continuous",
            "sbkcol" => self.section.start = "nextColumn",
            "sbkpage" => self.section.start = "nextPage",
            "sbkeven" => self.section.start = "evenPage",
            "sbkodd" => self.section.start = "oddPage",
            "titlepg" => self.section.title = true,
            "pgnstarts" | "pgnrestart" => self.section.first_page = Some(if n.is_some() { v.clamp(0, 32_767) } else { self.section.first_page.unwrap_or(1) }),
            "facingp" => self.facing = true,
            "htmautsp" => self.html_spacing = true,
            "nolnhtadjtbl" => self.no_grid_in_tables = true,
            "header" | "headerr" => self.new_story(StoryKind::Area, Opened::Area(0)),
            "headerl" => self.new_story(StoryKind::Area, Opened::Area(1)),
            "headerf" => self.new_story(StoryKind::Area, Opened::Area(2)),
            "footer" | "footerr" => self.new_story(StoryKind::Area, Opened::Area(3)),
            "footerl" => self.new_story(StoryKind::Area, Opened::Area(4)),
            "footerf" => self.new_story(StoryKind::Area, Opened::Area(5)),
            "footnote" if text => self.new_story(StoryKind::Note(false), Opened::Note(false)),
            "ftnalt" => {
                if let (Some(s), Opened::Note(_)) = (self.stories.last_mut(), self.state.opened) {
                    s.kind = StoryKind::Note(true);
                    self.state.opened = Opened::Note(true);
                }
            }
            // ---- Fields, pictures and drawings ----
            "field" if text => {
                self.fields.push(None);
                self.state.opened = Opened::Field;
            }
            "fldlock" if self.state.opened == Opened::Field => {
                let at = self.fields.len().saturating_sub(1);
                if self.locked_fields.last() != Some(&at) {
                    self.locked_fields.push(at);
                }
            }
            "formfield" if self.state.dest == Dest::Instruction => self.state.dest = Dest::Form,
            "mmath" if text => self.start_math(),
            "fldinst" if text => {
                self.new_form();
                self.instruction.clear();
                self.state.dest = Dest::Instruction;
                self.state.opened = Opened::Instruction;
            }
            "fldrslt" => {
                // What a list shows is already in its data.
                if self.state.dest != Dest::Text || std::mem::take(&mut self.extra_data.chooses) {
                    self.state.dest = Dest::Skip;
                }
            }
            "pict" if text => self.start_picture(),
            "shppict" => {}
            "shp" | "shpgrp" if text => {
                // Those of a text box go as part of its text.
                if w == "shpgrp" && self.story().kind == StoryKind::TextBox {
                    self.leave_out(w, false);
                }
                self.open_shape(w == "shpgrp");
            }
            "shpinst" if text => self.state.dest = Dest::Shape,
            "pn" if text => {
                self.state.dest = Dest::Old;
                self.state.opened = Opened::Old;
                self.old = OldNumbering { level: ListLevel { start: 1, ..ListLevel::default() }, ..OldNumbering::default() };
            }
            // ---- Tables of the document ----
            "ansicpg" => self.page = v.clamp(0, 65_535) as u16,
            "mac" => self.page = 10_000,
            "pc" => self.page = 437,
            "pca" => self.page = 850,
            "deff" => self.default_font = v,
            "deflang" => self.plain.lang = v.clamp(0, 65_535) as u16,
            "deftab" => self.tab = v,
            "widowctrl" => self.default_para.flags |= WIDOWS,
            "fonttbl" => self.state.dest = Dest::Fonts,
            "colortbl" => self.state.dest = Dest::Colors,
            "stylesheet" => {
                self.state.dest = Dest::Styles;
                self.style = (0, None, 1);
            }
            "listtable" => self.state.dest = Dest::Lists,
            "listoverridetable" => self.state.dest = Dest::Overrides,
            "revtbl" => {
                self.state.dest = Dest::Authors;
                self.name.clear();
            }
            "object" => self.warn("los objetos incrustados se ven como imagen"),
            // ---- What is not for reading ----
            "filetbl" | "nonshppict" | "listtext" | "pntext" | "nonesttables" | "tc" | "tcn" | "rxe" | "txe" | "ftnsep" | "ftnsepc" | "ftncn" | "aftnsep" | "aftnsepc" | "aftncn" | "private" | "template" | "falt" | "panose" | "fname" | "fontemb" => self.state.dest = Dest::Skip,
            "rustyendnotes" => self.endnotes_follow = n == Some(0),
            "upr" => {
                self.before_upr = self.state.dest;
                self.state.dest = Dest::Skip;
            }
            _ if star => {
                self.leave_out(w, true);
                self.state.dest = Dest::Skip;
            }
            _ => self.leave_out(w, false),
        }
    }
    /// The default font, known once the font table is read.
    fn end_fonts(&mut self) {
        if let Some(f) = self.font_ids.get(&self.default_font).copied().filter(|f| *f != self.plain.font) {
            for s in self.stack.iter_mut().chain([&mut self.state]) {
                if s.chars.font == self.plain.font {
                    s.chars.font = f;
                }
            }
            self.plain.font = f;
        }
    }
}

#[cfg(test)]
#[path = "rtf_tests.rs"]
mod tests;
