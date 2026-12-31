//! Model of a Word document with all properties already resolved. Measurements in points.
pub mod accessibility;
pub mod alt_chunk;
pub mod aloud;
pub mod redact;
pub mod art;
mod styles;
mod formulas;
mod carried;
pub mod merge;
pub mod mailings;
pub mod lang;
mod letters;
mod reader;
pub mod edit;
pub mod compare;
mod number_words;
mod numbering;
pub mod blank;
pub mod eml;
pub mod export;
pub mod epub;
pub mod plain;
pub mod rtf;
pub mod html;
pub mod fields;
pub mod watermark;
pub mod ruby;
pub mod typography;
pub mod table_formula;
#[cfg(test)]
mod vml_tests;
#[cfg(test)]
mod alt_chunk_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod rtl_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod page_setup_tests;
#[cfg(test)]
mod index_tests;
#[cfg(test)]
mod references_tests;
#[cfg(test)]
mod table_grid_tests;
#[cfg(test)]
mod part_columns_tests;
#[cfg(test)]
mod letter_fx_tests;
#[cfg(test)]
mod ruby_tests;
#[cfg(test)]
mod overline_tests;
#[cfg(test)]
mod sections_tests;
#[cfg(test)]
mod section_moves_tests;
#[cfg(test)]
mod named_sections_tests;
#[cfg(test)]
mod inside_shapes_tests;
#[cfg(test)]
mod groups_tests;
#[cfg(test)]
mod carried_tests;
mod unsaid;
#[cfg(test)]
mod mailings_tests;

pub use equations;
pub use ooxml::chart::Chart;
pub use ooxml::text_edit::Underline;
pub use ooxml::theme::Color;
pub use ooxml::Error;
use std::sync::Arc;

/// A mark over or under each letter (`w:em`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Emphasis {
    #[default]
    None,
    Dot,
    Comma,
    Circle,
    /// A dot, under the letters.
    Under,
}
impl Emphasis {
    /// With the name Word gives them.
    pub const ALL: [(&'static str, Emphasis); 5] = [("none", Emphasis::None), ("dot", Emphasis::Dot), ("comma", Emphasis::Comma), ("circle", Emphasis::Circle), ("underDot", Emphasis::Under)];
    pub fn name(self) -> &'static str {
        Emphasis::ALL.iter().find(|x| x.1 == self).map_or("none", |x| x.0)
    }
    /// The nearest thing in CSS.
    pub(crate) fn css(self) -> &'static str {
        match self {
            Emphasis::None => "",
            Emphasis::Dot => "text-emphasis:filled dot;text-emphasis-position:over right;",
            Emphasis::Comma => "text-emphasis:filled sesame;text-emphasis-position:over right;",
            Emphasis::Circle => "text-emphasis:open circle;text-emphasis-position:over right;",
            Emphasis::Under => "text-emphasis:filled dot;text-emphasis-position:under right;",
        }
    }
}
/// What the letters have that their font does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterFx {
    /// Width of the letters in per cent, as `w:w`.
    pub stretch: u16,
    pub outline: bool,
    pub shadow: bool,
    /// 1 raised (`w:emboss`), -1 sunken (`w:imprint`).
    pub relief: i8,
    /// How little is seen through them, in per cent: 100, nothing.
    pub opacity: u8,
    /// Degrees they are turned, anticlockwise: 0, 90 or 270.
    pub turn: u16,
    /// Those turned are fitted to the height of the line, as other programs may do.
    pub fit: bool,
    pub emphasis: Emphasis,
    /// Around the letters: next to others with the same one, it goes around them all.
    pub border: Option<Side>,
}
impl Default for LetterFx {
    fn default() -> Self {
        LetterFx { stretch: 100, outline: false, shadow: false, relief: 0, opacity: 100, turn: 0, fit: false, emphasis: Emphasis::None, border: None }
    }
}
/// Widths of letters Word takes, in per cent.
pub const STRETCHES: std::ops::RangeInclusive<u16> = 1..=600;
/// Character properties.
#[derive(Clone, Debug, PartialEq)]
pub struct PropC {
    pub fx: LetterFx,
    pub font: Arc<str>,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<Underline>,
    /// Without one, that of the text.
    pub underline_color: Option<Color>,
    /// Line above the letters and its own colour. Word has none: here it is an element of our own.
    pub overline: Option<(Underline, Option<Color>)>,
    pub strike: bool,
    pub double_strike: bool,
    pub color: Option<Color>,
    pub background: Option<Color>,
    /// Its background is a `w:highlight`, over what a `w:shd` puts behind it.
    pub marked: bool,
    pub behind: Option<Color>,
    /// 1 superscript, -1 subscript.
    pub position: i8,
    pub raise: f32,
    pub caps: bool,
    pub small_caps: bool,
    pub hidden: bool,
    pub char_spacing: f32,
    /// Font size from which pairs of letters are brought closer (`w:kern`); 0, never.
    pub kern: f32,
    pub link: Option<Arc<str>>,
    /// Comments that span this text: their positions in `Document::comments`, separated by spaces.
    pub comment: Option<Arc<str>>,
    /// Tracked change it is part of.
    pub change: Option<Arc<Revision>>,
    /// Language for spell checking: see `lang`.
    pub lang: u16,
    /// Seen on screen and not on paper, where it leaves its gap: the text of a placeholder.
    pub screen_only: bool,
    /// What a field says, or a hint: nobody wrote it here, and it is not spell checked.
    pub computed: bool,
    /// `w:rtl`: the run is right to left, and it takes the complex-script formatting.
    pub rtl: bool,
    /// Formatting of complex scripts (Arabic, Hebrew...): `w:rFonts w:cs`, `w:szCs`, `w:bCs`
    /// and `w:iCs`. Without one, the ordinary one.
    pub cs_font: Option<Arc<str>>,
    pub cs_size: Option<f32>,
    pub cs_bold: Option<bool>,
    pub cs_italic: Option<bool>,
    /// What the font is asked for (old-style figures, its own small capitals...), as
    /// `ooxml::font_features` has it. None if it is nothing.
    pub features: Option<Arc<str>>,
    /// The phonetic guide it is under: the runs with the same one go together.
    pub ruby: Option<Arc<ruby::Ruby>>,
}
impl PropC {
    /// The properties of complex-script text: those of this run with its `cs` font, size,
    /// bold and italic, if it has any that differ.
    pub fn complex(&self) -> Option<PropC> {
        let font = self.cs_font.clone().filter(|f| !f.is_empty() && **f != *self.font);
        let size = self.cs_size.filter(|t| *t != self.size);
        let bold = self.cs_bold.filter(|b| *b != self.bold);
        let italic = self.cs_italic.filter(|b| *b != self.italic);
        if font.is_none() && size.is_none() && bold.is_none() && italic.is_none() {
            return None;
        }
        let mut c = self.clone();
        if let Some(f) = font {
            c.font = f;
        }
        c.size = size.unwrap_or(c.size);
        c.bold = bold.unwrap_or(c.bold);
        c.italic = italic.unwrap_or(c.italic);
        Some(c)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevisionKind {
    Inserted,
    Deleted,
    Format,
}
/// Tracked change: who and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Revision {
    pub kind: RevisionKind,
    pub author: Arc<str>,
    pub date: Arc<str>,
}
/// Comment with its text already read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub initials: String,
    pub date: String,
    pub text: String,
    /// Position of the comment it replies to.
    pub parent: Option<usize>,
    pub resolved: bool,
}
impl Default for PropC {
    fn default() -> Self {
        PropC {
            font: "Times New Roman".into(),
            size: 10.,
            bold: false,
            italic: false,
            underline: None,
            underline_color: None,
            overline: None,
            strike: false,
            double_strike: false,
            color: None,
            background: None,
            position: 0,
            raise: 0.,
            caps: false,
            small_caps: false,
            fx: LetterFx::default(),
            marked: false,
            behind: None,
            hidden: false,
            char_spacing: 0.,
            kern: 0.,
            link: None,
            comment: None,
            change: None,
            lang: lang::UNSPECIFIED,
            screen_only: false,
            computed: false,
            rtl: false,
            cs_font: None,
            cs_size: None,
            cs_bold: None,
            cs_italic: None,
            features: None,
            ruby: None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justified,
    /// Justified, the last line too.
    JustifiedAll,
    /// Justified, with the last line in the centre.
    JustifiedCenter,
}
impl Align {
    /// Whether its lines reach both sides, whatever the last one does.
    pub fn is_justified(self) -> bool {
        matches!(self, Align::Justified | Align::JustifiedAll | Align::JustifiedCenter)
    }
    /// The `w:jc` of Word that comes nearest.
    pub fn word(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justified | Align::JustifiedCenter => "both",
            Align::JustifiedAll => "distribute",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineRule {
    /// Multiple of the natural height.
    Multiple(f32),
    AtLeast(f32),
    Exact(f32),
    /// Added to the natural height of each line, as OpenDocument does.
    Added(f32),
}
impl LineRule {
    /// The multiple that comes nearest, with ordinary letters, for what knows nothing that adds.
    pub fn as_multiple(self) -> LineRule {
        match self {
            LineRule::Added(v) => LineRule::Multiple((1. + v / 13.8).clamp(0.5, 13.)),
            r => r,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub thickness: f32,
    pub color: Color,
    pub style: BorderStyle,
    pub space: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderStyle {
    Simple,
    Double,
    Points,
    Dashed,
}
/// Top, right, bottom, left.
pub type Borders = [Option<Side>; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStop {
    pub pos: f32,
    pub kind: Align,
    pub decimal: bool,
    pub leader: Option<char>,
}
/// The space between the words of a justified line, in per cent of that of the font; zero, not said.
/// Word has none of it. The greatest does nothing alone, as in LibreOffice: it is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WordSpaces {
    pub min: u16,
    pub wanted: u16,
    pub max: u16,
}
/// Paragraph properties.
#[derive(Clone, Debug, PartialEq)]
pub struct PropP {
    pub style: String,
    pub align: Align,
    pub left: f32,
    pub right: f32,
    /// First line indent; negative if it is hanging.
    pub first_line: f32,
    pub before: f32,
    pub after: f32,
    pub contextual: bool,
    pub line_spacing: LineRule,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub page_break_before: bool,
    pub widow_control: bool,
    pub tabs: Vec<TabStop>,
    pub borders: Borders,
    /// Between paragraphs with the same borders, that share a box.
    pub border_between: Option<Side>,
    pub border_shadow: bool,
    /// With a gradient, the mean of its colours.
    pub background: Option<Color>,
    pub gradient: Option<Arc<ooxml::shade::Gradient>>,
    pub num: Option<(i64, usize)>,
    /// Outline level (0 is that of the main headings), for the table of contents.
    pub outline: Option<u8>,
    /// This paragraph is the frame of a drop cap for the next one.
    pub drop_cap: Option<typography::DropCap>,
    /// It goes in a box of its own, with those next to it that have the same one.
    pub frame: Option<Arc<typography::Frame>>,
    /// `w:suppressAutoHyphens`: never hyphenated.
    pub no_hyphenation: bool,
    /// `w:suppressLineNumbers`: its lines are not numbered.
    pub no_line_numbers: bool,
    /// Its lines do not follow the grid of the page (`w:snapToGrid`).
    pub no_grid: bool,
    /// The space between the words of its justified lines, if it says something of its own.
    pub word_spaces: Option<WordSpaces>,
    /// `w:bidi`: a right-to-left paragraph. Its indents and alignment stay logical: `left` is
    /// the start (the right side) and `Align::Left` aligns to the start.
    pub rtl: bool,
}
impl Default for PropP {
    fn default() -> Self {
        PropP {
            style: String::new(),
            align: Align::Left,
            left: 0.,
            right: 0.,
            first_line: 0.,
            before: 0.,
            after: 0.,
            contextual: false,
            line_spacing: LineRule::Multiple(1.),
            keep_next: false,
            keep_lines: false,
            page_break_before: false,
            widow_control: true,
            tabs: vec![],
            borders: [None; 4],
            border_between: None,
            border_shadow: false,
            background: None,
            gradient: None,
            num: None,
            outline: None,
            drop_cap: None,
            frame: None,
            no_hyphenation: false,
            no_line_numbers: false,
            no_grid: false,
            word_spaces: None,
            rtl: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum RunContent {
    Text(String),
    Tab,
    LineBreak,
    PageBreak,
    ColumnBreak,
    PageNum,
    PageCount,
    /// Note reference: index in `Document::notes`.
    Note(usize),
    Object(Arc<Object>),
    Equation(Arc<equations::Equation>),
    /// Date, time, author, title… worked out when it is laid out.
    Field(Arc<fields::Field>),
    /// Something deleted with tracking that is no text: a page number, a date, the mark of a note, a
    /// break. It is only drawn, struck out: it takes no place in `Paragraph::logical`.
    Gone(Box<RunContent>),
}
#[derive(Clone, Debug)]
pub struct Run {
    pub prop: Arc<PropC>,
    pub content: RunContent,
}
#[derive(Clone, Debug)]
pub struct Mark {
    pub text: String,
    /// The picture that is seen instead of the text.
    pub picture: Option<Arc<Object>>,
    /// Where the number itself is in it, in bytes: «1» in «Chapter 1.». Empty for a bullet.
    pub number: (u16, u16),
    pub prop: Arc<PropC>,
    pub align: Align,
    /// After the marker: tab, or space, or nothing.
    pub tab: bool,
    pub space: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Paragraph {
    pub prop: PropP,
    pub chunks: Vec<Run>,
    /// Properties of the paragraph mark: they give the height if it is empty.
    pub end: Arc<PropC>,
    pub mark: Option<Mark>,
    /// Element it comes from, or zero if it cannot be edited.
    pub id: u32,
    /// Where each part of `logical()` comes from, in order and without gaps.
    pub fonts: Vec<Font>,
    /// The paragraph mark is a tracked change.
    pub mark_revision: Option<Arc<Revision>>,
}
/// Piece of the text of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    /// Element it comes from, or zero if it cannot be changed.
    pub id: u32,
    pub len: u32,
    /// It is literal text, and not an element that counts as one character.
    pub text: bool,
    /// Form field it is in (a content control, or the start of an old field), or zero.
    pub form: u32,
    /// Text deleted with track changes: it is shown, but it is not typed into.
    pub deleted: bool,
}
impl RunContent {
    /// What it takes in `Paragraph::logical`.
    pub fn len(&self) -> usize {
        match self {
            RunContent::Text(s) => s.len(),
            RunContent::Gone(_) => 0,
            _ => 1,
        }
    }
}
impl Paragraph {
    /// The marker of a list item. One that shows nothing is not of a list: LibreOffice gives all its
    /// headings a numbering without numbers.
    pub fn list_mark(&self) -> Option<&Mark> {
        self.mark.as_ref().filter(|m| self.prop.num.is_some() && !m.text.trim().is_empty())
    }
    /// The place itself in `logical`, or the nearest one before it that is not inside a letter nor
    /// past the end.
    pub fn whole_letters(&self, i: usize) -> usize {
        let mut begin = 0;
        for t in &self.chunks {
            if t.content.len() == 0 {
                continue;
            }
            let RunContent::Text(s) = &t.content else {
                if i <= begin {
                    return i;
                }
                begin += 1;
                continue;
            };
            if i < begin + s.len() {
                let mut k = i - begin;
                while !s.is_char_boundary(k) {
                    k -= 1;
                }
                return begin + k;
            }
            begin += s.len();
        }
        i.min(begin)
    }
    /// All the content: what is not text takes one control character.
    pub fn logical(&self) -> String {
        self.chunks
            .iter()
            .map(|t| match &t.content {
                RunContent::Text(s) => s.as_str(),
                RunContent::Tab => "\t",
                RunContent::LineBreak => "\n",
                RunContent::PageBreak => "\u{c}",
                RunContent::ColumnBreak => "\u{b}",
                RunContent::Gone(_) => "",
                _ => "\u{1}",
            })
            .collect()
    }
    pub fn text(&self) -> String {
        self.chunks
            .iter()
            .map(|t| match &t.content {
                RunContent::Text(s) => s.as_str(),
                RunContent::Tab => "\t",
                RunContent::LineBreak => "\n",
                _ => "",
            })
            .collect()
    }
}
#[derive(Clone, Debug)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Vertical {
    #[default]
    Top,
    Center,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnionV {
    No,
    Start,
    Continue,
}
#[derive(Clone, Debug)]
pub struct Cell {
    pub columns: usize,
    pub union: UnionV,
    pub blocks: Vec<Block>,
    pub background: Option<Color>,
    pub borders: Borders,
    /// Top, right, bottom, left.
    pub margin: [f32; 4],
    pub vertical: Vertical,
    pub width: Option<f32>,
    /// Text turned a quarter, clockwise (1) or anticlockwise (-1).
    pub turn: i8,
}
/// A number for the text of a cell, another one each time that it is read. What does not change
/// keeps it, so that it is not laid out again.
#[derive(Clone)]
pub struct TextStamp(u64);
impl TextStamp {
    pub fn number(&self) -> u64 {
        self.0
    }
}
impl Default for TextStamp {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        TextStamp(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}
/// The same text read twice is shown as the same.
impl std::fmt::Debug for TextStamp {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("_")
    }
}
#[derive(Clone, Debug, Default)]
pub struct Row {
    /// Grid columns skipped at the start.
    pub before: usize,
    pub cells: Vec<Cell>,
    /// Which text each cell has, if it is known.
    pub texts: Vec<TextStamp>,
    pub height: f32,
    pub exact: bool,
    pub header: bool,
    pub cant_split: bool,
    /// Tracked change: it goes away when it is accepted.
    pub deleted: bool,
    /// `w:bidiVisual` of its table: the first column is on the right.
    pub rtl: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableWidth {
    Auto,
    Points(f32),
    Fraction(f32),
}
#[derive(Clone, Debug)]
pub struct Table {
    pub grid: Vec<f32>,
    pub rows: Vec<Row>,
    pub align: Align,
    pub indent: f32,
    pub width: TableWidth,
    pub fixed_layout: bool,
    /// Room above and below, which only the tables of ODF have.
    pub space: [f32; 2],
    /// It has its own place, and the text goes round it.
    pub float: Option<Box<typography::TableFloat>>,
    /// What the page it was opened from says of its lines and of its columns: see `plain::Told`.
    pub web: Option<std::sync::Arc<str>>,
}
impl Table {
    /// Width of each column of the grid where there is `disp` for the text.
    pub fn column_widths(&self, disp: f32) -> Vec<f32> {
        let n = self
            .rows
            .iter()
            .map(|f| f.before + f.cells.iter().map(|c| c.columns).sum::<usize>())
            .max()
            .unwrap_or(1)
            .clamp(1, 1000);
        let mut v = self.grid.clone();
        v.resize(n.max(v.len()), 0.);
        v.truncate(n);
        if v.iter().any(|w| *w < 1.) {
            // No usable grid: the cell widths are used.
            let mut p = vec![0f32; n];
            for f in &self.rows {
                let mut c = f.before;
                for k in &f.cells {
                    // Columns beyond the 1000 laid out have no width of their own.
                    if let (1, Some(w), Some(x)) = (k.columns, k.width, p.get_mut(c)) {
                        *x = x.max(w);
                    }
                    c += k.columns;
                }
            }
            for (a, b) in v.iter_mut().zip(p) {
                if *a < 1. {
                    *a = b;
                }
            }
            let in_use: f32 = v.iter().sum();
            let missing = v.iter().filter(|w| **w < 1.).count();
            if missing > 0 {
                let w = ((disp - in_use) / missing as f32).max(20.);
                v.iter_mut().filter(|w| **w < 1.).for_each(|x| *x = w);
            }
        }
        let sum: f32 = v.iter().sum();
        let wants = match self.width {
            TableWidth::Auto => sum,
            TableWidth::Points(p) if self.fixed_layout || (p - sum).abs() > sum * 0.02 => p,
            TableWidth::Points(_) => sum,
            TableWidth::Fraction(k) => disp * k,
        };
        // A table that goes far off the page is shrunk so it can be read whole.
        let wants = if wants > disp * 1.35 { disp } else { wants };
        let k = if sum > 0. { wants / sum } else { 1. };
        v.iter_mut().for_each(|w| *w *= k);
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RelativeTo {
    Page,
    Margin,
    /// Column horizontally, paragraph vertically.
    Text,
    /// The room of the left margin, or that of the top one.
    StartMargin,
    /// The room of the right margin, or that of the bottom one.
    EndMargin,
    /// The left margin of the odd pages and the right one of the even ones. Up and down, the top one.
    Inside,
    /// The right margin of the odd pages and the left one of the even ones. Up and down, the bottom one.
    Outside,
}
impl RelativeTo {
    /// What a drawing of Word says it is measured from.
    pub(crate) fn of_word(v: &str) -> Self {
        match v {
            "page" => Self::Page,
            "margin" => Self::Margin,
            "leftMargin" | "topMargin" => Self::StartMargin,
            "rightMargin" | "bottomMargin" => Self::EndMargin,
            "insideMargin" => Self::Inside,
            "outsideMargin" => Self::Outside,
            _ => Self::Text,
        }
    }
    /// The same, to write it.
    pub(crate) fn word(self, vertical: bool) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Margin => "margin",
            Self::Text if vertical => "paragraph",
            Self::Text => "column",
            Self::StartMargin if vertical => "topMargin",
            Self::StartMargin => "leftMargin",
            Self::EndMargin if vertical => "bottomMargin",
            Self::EndMargin => "rightMargin",
            Self::Inside => "insideMargin",
            Self::Outside => "outsideMargin",
        }
    }
    /// In the old drawings.
    pub(crate) fn of_vml(v: Option<&str>) -> Self {
        match v {
            Some("page") => Self::Page,
            Some("margin") => Self::Margin,
            Some("left-margin-area" | "top-margin-area") => Self::StartMargin,
            Some("right-margin-area" | "bottom-margin-area") => Self::EndMargin,
            Some("inner-margin-area") => Self::Inside,
            Some("outer-margin-area") => Self::Outside,
            _ => Self::Text,
        }
    }
    pub(crate) fn vml(self, vertical: bool) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Margin => "margin",
            Self::Text => "text",
            Self::StartMargin if vertical => "top-margin-area",
            Self::StartMargin => "left-margin-area",
            Self::EndMargin if vertical => "bottom-margin-area",
            Self::EndMargin => "right-margin-area",
            Self::Inside => "inner-margin-area",
            Self::Outside => "outer-margin-area",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Offset(f32),
    /// 0 start, 0.5 centre, 1 end.
    Aligned(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrap {
    /// The text is not pushed aside.
    Nothing,
    Square,
    TopAndBottom,
}
/// Which side of a wrapped object the text goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapSide {
    /// Both sides; a line takes the wider one if the other has no room.
    #[default]
    Both,
    /// Only before the object (on its left).
    Left,
    /// Only after the object (on its right).
    Right,
    /// The wider side.
    Largest,
}
#[derive(Clone, Debug)]
pub struct Anchor {
    pub h: (RelativeTo, Place),
    pub v: (RelativeTo, Place),
    pub fitting: Wrap,
    /// For `Square`: where the text goes.
    pub side: WrapSide,
    pub behind: bool,
    /// The higher, the closer: it is drawn over those with less.
    pub depth: u32,
    /// Top, right, bottom, left.
    pub distance: [f32; 4],
    /// For `Square`: what the text goes round, if it is not the box.
    pub contour: Option<Arc<ooxml::contour::Contour>>,
}
#[derive(Clone, Debug)]
pub struct Object {
    pub width: f32,
    pub height: f32,
    /// `None` if it goes in the line of text.
    pub anchor: Option<Anchor>,
    pub drawing: Drawing,
    /// Alternative text, for readers that cannot see it.
    pub alt: String,
    /// What it asks for around its box if it goes in the line, as for a shadow: top, right, bottom
    /// and left.
    pub around: [f32; 4],
    /// Areas of a picture with a link.
    pub map: Option<Box<ooxml::image_map::ImageMap>>,
}
impl Object {
    /// Where those areas are in its box, in the order to look, and where they lead.
    pub fn areas(&self) -> Vec<([f32; 4], Arc<str>)> {
        let flip = if let Drawing::Placed(_, _, f) = &self.drawing { [f.0, f.1] } else { [false; 2] };
        self.map.as_ref().map_or(vec![], |m| m.links(self.width, self.height, self.drawing.turn(), flip))
    }
    /// The room it takes in the line beyond its box: top, right, bottom and left.
    pub fn room(&self) -> [f32; 4] {
        let (x, y) = self.overhang();
        let mut v = [y, x, y, x];
        // What says so of one that is turned counts from its box as well.
        for (v, a) in v.iter_mut().zip(self.around) {
            *v = if a > 0. { v.max(a) } else { *v };
        }
        v
    }
    /// How much more than its own box it takes on each side, to the left and right and above and
    /// below, if it is turned. It may be less than nothing: one lying down that stands up.
    pub fn overhang(&self) -> (f32, f32) {
        let (w, h) = art::turned_size(self.drawing.turn(), self.width, self.height);
        ((w - self.width) / 2., (h - self.height) / 2.)
    }
}
impl Drawing {
    /// The degrees it is turned over its centre, clockwise.
    pub fn turn(&self) -> f32 {
        match self {
            Drawing::Placed(_, turn, _) => *turn,
            Drawing::Art(a) => a.rotation,
            Drawing::Grows(d) | Drawing::Washout(d) => d.turn(),
            _ => 0.,
        }
    }
    /// Walks the paragraphs written in it.
    pub fn paragraphs<'a>(&'a self, f: &mut dyn FnMut(&'a Paragraph)) {
        match self {
            Drawing::Rect { blocks, .. } => paragraphs(blocks, f),
            Drawing::Group(v) => v.iter().for_each(|x| x.1.paragraphs(f)),
            Drawing::Figure { inside: Some(d), .. } => d.paragraphs(f),
            Drawing::Art(a) => a.inside.iter().for_each(|d| d.paragraphs(f)),
            Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => d.paragraphs(f),
            _ => {}
        }
    }
    /// Whether a paragraph is written in it.
    pub fn holds(&self, p: u32) -> bool {
        let mut has = false;
        self.paragraphs(&mut |q| has |= q.id == p);
        has
    }
    /// The text it carries that has a paragraph.
    pub(crate) fn text_of(&self, p: u32) -> Option<&[Block]> {
        match self {
            Drawing::Rect { blocks, .. } => self.holds(p).then_some(blocks),
            Drawing::Group(v) => v.iter().find_map(|x| x.1.text_of(p)),
            Drawing::Figure { inside: Some(d), .. } | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => d.text_of(p),
            Drawing::Art(a) => a.inside.as_ref()?.text_of(p),
            _ => None,
        }
    }
    /// Whether that paragraph, written in it, is seen turned.
    fn turns(&self, p: u32) -> bool {
        match self {
            Drawing::Rect { blocks, .. } => turned_text(blocks, p),
            Drawing::Group(v) => v.iter().any(|x| x.1.turns(p)),
            Drawing::Figure { inside: Some(d), .. } | Drawing::Turned(d, _) | Drawing::Grows(d) => d.turns(p),
            Drawing::Placed(d, turn, _) => if *turn != 0. { d.holds(p) } else { d.turns(p) },
            Drawing::Art(a) => a.inside.as_ref().is_some_and(|d| if a.letters.turn != 0. { d.holds(p) } else { d.turns(p) }),
            _ => false,
        }
    }
}
/// Whether a paragraph of some blocks is in a shape that turns it.
pub(crate) fn turned_text(b: &[Block], p: u32) -> bool {
    b.iter().any(|x| match x {
        Block::Paragraph(q) => q.chunks.iter().any(|t| matches!(&t.content, RunContent::Object(o) if o.drawing.turns(p))),
        Block::Table(t) => t.rows.iter().flat_map(|f| &f.cells).any(|c| turned_text(&c.blocks, p)),
    })
}
/// The place of a text box among those whose text goes on from one to the next. The first one has
/// all the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxLink {
    pub id: u32,
    /// 0 is the first one.
    pub seq: u32,
}
#[derive(Clone)]
pub enum Drawing {
    /// Its bytes, the part hidden on each side, and its brightness and colours.
    Image { data: Arc<Vec<u8>>, clip: [f32; 4], look: ooxml::picture::Look },
    Chart(Box<Chart>),
    Rect { blocks: Vec<Block>, background: Option<Color>, border: Option<(f32, Color)>, margin: [f32; 4], vertical: Vertical, ellipse: bool, linked: Option<BoxLink> },
    Line { thickness: f32, color: Color, rise: bool },
    /// Pieces with their position (x, y, width, height) inside the group.
    Group(Vec<([f32; 4], Drawing)>),
    /// Shape with everything DrawingML can say.
    Art(Box<art::Art>),
    /// Shape with its outline (the DrawingML `prst`) and, on top, what it carries: text or image.
    /// `dash` is that of its border, by its DrawingML name, if it is not a whole line.
    Figure { geometry: Arc<str>, background: Option<Color>, border: Option<(f32, Color)>, dash: Option<Arc<str>>, inside: Option<Box<Drawing>> },
    /// Text stretched to the box and turned `rotation` degrees anticlockwise: watermarks and WordArt.
    Label(Arc<Label>),
    Stub(String),
    /// Washed out, as Word's picture watermark (VML `gain`, DrawingML `a:lum`).
    Washout(Box<Drawing>),
    /// Text of a shape turned a quarter, clockwise (1) or anticlockwise (-1), with the box it is in.
    Turned(Box<Drawing>, i8),
    /// A box that is made taller if its text does not fit.
    Grows(Box<Drawing>),
    /// A picture turned these degrees, clockwise, and mirrored from side to side or upside down; or a
    /// group, only turned.
    Placed(Box<Drawing>, f32, (bool, bool)),
    /// One that floats and is hidden: it is neither seen nor printed, and the text does not go round it.
    Hidden,
}
/// The bytes of a picture, told from others without writing them all: what is read is compared at
/// each key as it is shown here.
pub(crate) struct Bytes<'a>(pub &'a [u8]);
impl std::fmt::Debug for Bytes<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (parts, rest) = self.0.as_chunks::<8>();
        let mix = |h: u64, v: u64| (h.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
        let h = parts.iter().fold(0, |h, p| mix(h, u64::from_le_bytes(*p)));
        write!(f, "{} bytes {:x}", self.0.len(), rest.iter().fold(h, |h, b| mix(h, *b as u64)))
    }
}
impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Drawing::Image { data, clip, look } => write!(f, "Image({:?}, {clip:?}, {look:?})", Bytes(data)),
            Drawing::Chart(c) => write!(f, "Chart({c:?})"),
            Drawing::Rect { blocks, background, border, margin, vertical, ellipse, linked } => write!(f, "Rect({blocks:?}, {background:?}, {border:?}, {margin:?}, {vertical:?}, {ellipse}, {linked:?})"),
            Drawing::Line { thickness, color, rise } => write!(f, "Line({thickness:?}, {color:?}, {rise})"),
            Drawing::Group(v) => write!(f, "Group({v:?})"),
            Drawing::Art(a) => write!(f, "Art({a:?})"),
            Drawing::Figure { geometry, background, border, dash, inside } => write!(f, "Figure({geometry:?}, {background:?}, {border:?}, {dash:?}, {inside:?})"),
            Drawing::Hidden => write!(f, "Hidden"),
            Drawing::Label(l) => write!(f, "Label({l:?})"),
            Drawing::Stub(t) => write!(f, "Stub({t:?})"),
            Drawing::Washout(d) => write!(f, "Washout({d:?})"),
            Drawing::Turned(d, n) => write!(f, "Turned({d:?}, {n})"),
            Drawing::Grows(d) => write!(f, "Grows({d:?})"),
            Drawing::Placed(d, turn, flip) => write!(f, "Placed({d:?}, {turn:?}, {flip:?})"),
        }
    }
}

/// Text drawn as a shape: a watermark or WordArt.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub font: Arc<str>,
    pub color: Color,
    /// 1 is opaque.
    pub opacity: f32,
    /// Degrees, anticlockwise.
    pub rotation: f32,
    /// Made by Word or LibreOffice as the page watermark.
    pub watermark: bool,
}
#[derive(Clone, Debug)]
pub struct Note {
    pub mark: String,
    pub blocks: Vec<Block>,
    /// Goes at the end of the document and not at the foot of the page.
    pub final_: bool,
    /// Identifier in its part.
    pub id: String,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    Continuous,
    Page,
    EvenPage,
    OddPage,
}
pub type Story = Option<Arc<Vec<Block>>>;
#[derive(Clone, Debug)]
pub struct Section {
    pub start: Start,
    pub width: f32,
    pub height: f32,
    /// Top, right, bottom, left, with the gutter. With `Document::mirrored`, right and left are the
    /// outer and the inner one.
    pub margin: [f32; 4],
    /// Whether the top and the bottom margins are what they say, however tall the header and the footer are: Word
    /// writes them below zero, and then these go over the text.
    pub exact: [bool; 2],
    /// Room for the binding, already in its margin: the left one, or the top one.
    pub gutter: f32,
    pub gutter_top: bool,
    pub header_dist: f32,
    pub footer_dist: f32,
    pub columns: usize,
    pub column_gap: f32,
    /// Default, first page, even pages.
    pub headers: [Story; 3],
    pub footers: [Story; 3],
    pub title_page: bool,
    pub page_num_start: Option<i64>,
    pub page_num_format: String,
    pub vertical: Vertical,
    /// Page borders: top, right, bottom, left.
    pub borders: Borders,
    /// The borders' distance (`Side::space`) counts from the text and not from the edge.
    pub text_borders: bool,
    /// Only its first page has them (`Some(true)`), or all but that one.
    pub borders_on_first: Option<bool>,
    /// A line between the columns.
    pub column_line: bool,
    /// Its columns go from right to left (`w:bidi`).
    pub rtl: bool,
    /// Widths and gaps of unequal columns; empty if they are equal.
    pub column_widths: Vec<(f32, f32)>,
    pub line_numbers: Option<typography::LineNumbers>,
    /// Lines are as high as a whole number of these points (`w:docGrid`); 0, as their letters ask.
    pub grid: f32,
    pub blocks: Vec<Block>,
}
impl Section {
    /// The margins of a page of the section.
    pub fn margins(&self, mirrored: bool, page: i64) -> [f32; 4] {
        let [top, right, bottom, left] = self.margin;
        if mirrored && page % 2 == 0 { [top, left, bottom, right] } else { self.margin }
    }
    /// Place and width of a column inside the margins, wherever the section starts from.
    pub fn column(&self, i: usize) -> (f32, f32) {
        let room = self.width - self.margin[1] - self.margin[3];
        let (x, w) = typography::column_box(&self.column_widths, self.columns, self.column_gap, room, i);
        (if self.rtl { room - x - w } else { x }, w)
    }
}
impl Default for Section {
    fn default() -> Self {
        Section {
            start: Start::Page,
            width: 595.3,
            height: 841.9,
            margin: [72.; 4],
            gutter: 0.,
            gutter_top: false,
            exact: [false; 2],
            header_dist: 36.,
            footer_dist: 36.,
            columns: 1,
            column_gap: 36.,
            headers: [None, None, None],
            footers: [None, None, None],
            title_page: false,
            page_num_start: None,
            page_num_format: "decimal".into(),
            vertical: Vertical::Top,
            borders: [None; 4],
            text_borders: false,
            borders_on_first: None,
            column_line: false,
            rtl: false,
            column_widths: vec![],
            line_numbers: None,
            grid: 0.,
            blocks: vec![],
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub sections: Vec<Section>,
    pub notes: Vec<Note>,
    pub even_and_odd_headers: bool,
    /// Left and right margins change places on even pages (`w:mirrorMargins`).
    pub mirrored: bool,
    pub default_tab: f32,
    pub warnings: Vec<String>,
    pub comments: Vec<Comment>,
    /// What each paragraph has open of those that span several.
    #[doc(hidden)]
    pub spans: reader::Spans,
    /// What the old drawings are made from, for when a paragraph is read alone.
    pub vml_types: ooxml::vml::Types,
    /// There are documents inside its text (`w:altChunk`).
    pub alt_chunks: bool,
    /// There are tracked changes.
    pub has_changes: bool,
    /// There are form fields to fill in.
    pub forms: bool,
    /// Changes are shown (inserted underlined, deleted struck through); otherwise, as accepted.
    pub show_changes: bool,
    /// What is typed is recorded as a change.
    pub track_changes: bool,
    /// Colour of the pages (`w:background`).
    pub background: Option<Color>,
    /// The spaces after a paragraph and before the next one add up (`w:doNotUseHTMLParagraphAutoSpacing`);
    /// otherwise the larger one counts.
    pub add_spacing: bool,
    /// Justified lines that end in a line break are not stretched (`w:doNotExpandShiftReturn`).
    pub no_expand_break: bool,
    /// The lines of the tables follow the grid of the page too (`w:adjustLineHeightInTable`).
    pub grid_in_tables: bool,
    /// On that grid, a multiple line spacing adds a part of the height of the letters, as LibreOffice
    /// does in its own texts (`MsWordCompGridMetrics` off); in Word it multiplies the rows.
    pub grid_plus_text: bool,
    /// The spaces of a justified line may be shrunk so that one more word fits (Word 2013 and later).
    pub shrink_spaces: bool,
    /// Height of the line that separates the footnotes, if the document gives it an exact one.
    pub note_gap: Option<f32>,
    /// That line, when it is not the usual one.
    pub note_line: Option<NoteLine>,
    /// The endnotes start a page of their own, as LibreOffice lays out its own texts (and RTF);
    /// Word puts them right after the text.
    pub endnotes_apart: bool,
    /// Named sections, in the order they open. Those of a header are also here.
    pub named_sections: Vec<SectionPart>,
    /// Of the footnotes and of the endnotes.
    pub note_rules: [NoteRules; 2],
    pub note_place: NotePlace,
    /// Automatic hyphenation (`w:autoHyphenation`).
    pub hyphenation: bool,
    pub hyphen_options: typography::HyphenOptions,
    /// The language that the text that says none seems to be in, once it has been needed.
    pub supposed: std::sync::OnceLock<Option<Arc<str>>>,
    /// Title, author… and file name, for the fields that show them.
    pub field_data: fields::FieldData,
    /// Some field shows a heading of its page.
    pub shows_headings: bool,
    /// Definitions of the lists, to write them as such in other formats.
    pub lists: Arc<Numbering>,
    /// How the letters are where nobody gave them a look.
    pub usual: Arc<UsualLetters>,
    /// The text of some box goes on in another one.
    pub linked_boxes: bool,
    /// Where the cursor is when the document is opened.
    pub opening: Opening,
    /// It was opened from a page, a Markdown or a text: it has the styles that `plain` gives them.
    pub of_page: bool,
    /// While it is edited, the paragraph with the cursor in a turned shape, which is then seen
    /// straight; 0, none.
    pub straight: u32,
    /// How it is seen when it is not as on paper; `None`, as it is printed.
    pub screen: Option<Arc<Screen>>,
    /// The fonts it carries, and what to use for those that are missing.
    pub fonts: Option<Arc<ooxml::font_table::FontTable>>,
}
/// What is seen of a document on the screen in another way than on paper.
#[derive(Clone, Debug, Default)]
pub struct Screen {
    /// The codes of its fields, if they are seen.
    pub codes: Option<Codes>,
    /// The width of the text without pages, in points.
    pub width: Option<f32>,
    /// The look of each section with that width, without its text.
    pub(crate) sections: Vec<Section>,
}
/// The code of a field, seen in place of this part of `Paragraph::logical`.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub from: u32,
    pub until: u32,
    pub text: Arc<str>,
}
#[derive(Clone, Debug, Default)]
pub struct Codes {
    /// By their paragraph, in order.
    pub(crate) of: std::collections::HashMap<u32, Vec<Code>>,
    /// Paragraphs that are all inside what a field shows.
    pub(crate) hidden: std::collections::HashSet<u32>,
    /// Those with some part of a field that goes on in others.
    pub(crate) spanning: std::collections::HashSet<u32>,
}
impl Document {
    /// The page of a section, as it is seen now.
    pub fn shape(&self, section: usize) -> &Section {
        self.screen.as_ref().and_then(|s| s.sections.get(section)).unwrap_or(&self.sections[section])
    }
    pub fn is_web(&self) -> bool {
        self.screen.as_ref().is_some_and(|s| s.width.is_some())
    }
    /// The codes seen in a paragraph.
    pub fn codes(&self, p: u32) -> &[Code] {
        self.screen.as_ref().and_then(|s| s.codes.as_ref()?.of.get(&p)).map_or(&[], |v| v)
    }
    /// A place in a paragraph, or the edge of the code that is seen over it: its end going on.
    pub fn past_code(&self, p: u32, i: u32, on: bool) -> u32 {
        self.codes(p).iter().find(|c| c.from < i && i < c.until).map_or(i, |c| if on { c.until } else { c.from })
    }
    /// A paragraph that is all inside what a field shows, when its code is seen instead.
    pub fn is_hidden(&self, p: u32) -> bool {
        self.screen.as_ref().and_then(|s| s.codes.as_ref()).is_some_and(|c| c.hidden.contains(&p))
    }
    /// It is not shown at all: it is deleted and changes are not seen, or it is part of what a field
    /// shows and codes are.
    pub fn is_unseen(&self, b: &Block) -> bool {
        !self.show_changes && b.is_deleted() || matches!(b, Block::Paragraph(p) if self.is_hidden(p.id))
    }
}
/// The letters of the text of a document, and those of its headings by their style. What is copied says only
/// what is not as these.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsualLetters {
    pub text: PropC,
    pub headings: std::collections::HashMap<String, PropC>,
}
impl UsualLetters {
    pub fn of(&self, p: &PropP) -> &PropC {
        self.headings.get(&p.style).filter(|_| p.outline.is_some()).unwrap_or(&self.text)
    }
}
/// What is known of the start of a document without an editor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    /// The document does not say that it cannot be changed, or it is a form to fill in.
    pub editable: bool,
    /// Name of the style of the first paragraph, as `edit::StyleName` has it, and whether it is the document's own.
    pub style: (String, bool),
    /// The first styles that `edit::Editor::style_names` lists, with their letters.
    pub styles: Vec<(&'static str, PropC)>,
}
/// The first paragraph of the text, also if it is in a table.
pub fn first_paragraph(b: &mut [Block]) -> Option<&mut Paragraph> {
    match b.first_mut()? {
        Block::Paragraph(p) => Some(p),
        Block::Table(t) => first_paragraph(&mut t.rows.first_mut()?.cells.first_mut()?.blocks),
    }
}
impl Document {
    /// Text of some comments to show it on hover.
    pub fn comments_text(&self, ids: &str) -> String {
        let v: Vec<String> = ids
            .split(' ')
            .filter_map(|i| self.comments.get(i.parse::<usize>().ok()?))
            .map(|c| if c.author.is_empty() { c.text.clone() } else { format!("{}: {}", c.author, c.text) })
            .collect();
        v.join("\n\n")
    }
}

impl Block {
    /// Nothing of it remains once the changes are accepted.
    pub fn is_deleted(&self) -> bool {
        let deleted = |c: &Option<Arc<Revision>>| c.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted);
        match self {
            Block::Paragraph(p) => deleted(&p.mark_revision) && p.chunks.iter().all(|t| deleted(&t.prop.change)),
            Block::Table(t) => !t.rows.is_empty() && t.rows.iter().all(|r| r.deleted),
        }
    }
}

pub use ooxml::named_section::{condition as section_condition, NamedSection, SectionKey, SectionLink};
/// A named section, or a part of one that a page section cuts.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionPart {
    /// Its element.
    pub id: u32,
    pub section: NamedSection,
    /// Its first paragraph that can be edited; zero if none is seen.
    pub first: u32,
}
/// The line above the footnotes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteLine {
    /// How long, from 0 to 1 of the width of the text.
    pub width: f32,
    /// In points; with zero there is no line.
    pub thickness: f32,
    pub color: Color,
    /// At the left (-1), in the middle or at the right (1).
    pub side: i8,
}
impl NoteLine {
    /// The thickest one, as a border of Word.
    pub const THICKEST: f32 = 12.;
    pub const NONE: NoteLine = NoteLine { width: 0.25, thickness: 0., color: 0, side: -1 };
    /// With what is left at each side, in points, of a text that wide.
    pub fn between(left: f32, right: f32, text: f32, thickness: f32, color: Color) -> NoteLine {
        let share = |v: f32| if v.is_finite() { (v / text.max(1.)).clamp(0., 1.) } else { 0. };
        let (a, b) = (share(left), share(right));
        let thickness = if thickness.is_finite() { thickness } else { 0.5 };
        let side = if a < 0.005 { -1 } else if b < 0.005 { 1 } else { 0 };
        NoteLine { width: (1. - a - b).clamp(0., 1.), thickness: thickness.clamp(0., NoteLine::THICKEST), color, side }
    }
    /// What is left at each side, from 0 to 1.
    pub fn sides(&self) -> (f32, f32) {
        let free = 1. - self.width.clamp(0., 1.);
        match self.side {
            0 => (free / 2., free / 2.),
            s if s > 0 => (free, 0.),
            _ => (0., free),
        }
    }
}
/// Where the count of the notes starts again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteRestart {
    #[default]
    Never,
    Section,
    /// Only the footnotes: which ones share a page is known when they are laid out.
    Page,
}
/// Where the footnotes go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotePlace {
    /// At the foot of the page.
    #[default]
    Foot,
    /// Right after the text of the page.
    Beneath,
    /// Together, at the end of the document.
    End,
}
/// How a kind of notes is numbered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteRules {
    /// Word name of the format; empty is `decimal`.
    pub format: String,
    pub start: i64,
    pub restart: NoteRestart,
}
impl Document {
    /// There is text that is not shown, nor written to the formats that have nothing like it.
    pub fn has_hidden_sections(&self) -> bool {
        self.named_sections.iter().any(|s| s.section.hidden)
    }
    /// The footnotes are numbered page by page: `Note::mark` is only a first guess.
    pub fn notes_by_page(&self) -> bool {
        self.note_rules[0].restart == NoteRestart::Page && self.note_place != NotePlace::End
    }
    /// Whether a note goes after all the text, and not at the foot of its page.
    pub fn goes_at_the_end(&self, n: &Note) -> bool {
        n.final_ || self.note_place == NotePlace::End || self.is_web()
    }
    /// Those notes, in the order they are written there: the footnotes first.
    pub fn notes_at_the_end(&self) -> impl Iterator<Item = &Note> {
        [false, true].into_iter().flat_map(move |end| self.notes.iter().filter(move |n| n.final_ == end && self.goes_at_the_end(n)))
    }
    /// Which one of all the blocks of those notes is one of a note, if it goes there.
    pub fn place_at_the_end(&self, note: usize, block: usize) -> Option<usize> {
        let n = self.notes.get(note).filter(|n| self.goes_at_the_end(n))?;
        Some(self.notes_at_the_end().take_while(|x| !std::ptr::eq(*x, n)).map(|x| x.blocks.len()).sum::<usize>() + block)
    }
    /// The marks of the footnotes that restart on each page, given the notes of each one.
    pub fn marks_by_page<'a>(&self, pages: impl Iterator<Item = &'a [usize]>) -> Vec<String> {
        let mut v: Vec<String> = self.notes.iter().map(|n| n.mark.clone()).collect();
        for p in pages {
            let mut n = self.note_rules[0].start;
            for i in p {
                // One with a mark of its own is not counted.
                if self.notes.get(*i).is_some_and(|x| !x.final_ && !x.mark.is_empty()) {
                    v[*i] = number(n, &self.note_rules[0].format);
                    n += 1;
                }
            }
        }
        v
    }
}

pub use reader::{Images, Parts};
pub use numbering::{number, symbol, symbol_of, Numbering};

/// Walks all the paragraphs of the document: body, notes, headers and footers.
pub fn all_paragraphs<'a>(d: &'a Document, f: &mut dyn FnMut(&'a Paragraph)) {
    for s in &d.sections {
        paragraphs(&s.blocks, f);
    }
    for n in &d.notes {
        paragraphs(&n.blocks, f);
    }
    let mut views = std::collections::HashSet::new();
    for s in &d.sections {
        for z in s.headers.iter().chain(&s.footers).flatten() {
            if views.insert(Arc::as_ptr(z)) {
                paragraphs(z, f);
            }
        }
    }
}

/// Walks all the paragraphs of some blocks, also inside tables and boxes.
pub fn paragraphs<'a>(b: &'a [Block], f: &mut dyn FnMut(&'a Paragraph)) {
    for x in b {
        match x {
            Block::Paragraph(p) => {
                f(p);
                for t in &p.chunks {
                    if let RunContent::Object(o) = &t.content {
                        o.drawing.paragraphs(f);
                    }
                }
            }
            Block::Table(t) => t.rows.iter().flat_map(|f| &f.cells).for_each(|c| paragraphs(&c.blocks, f)),
        }
    }
}
#[cfg(test)]
mod tests_typography;

/// Word's `wrapText` (and VML's `side`) as a side.
pub(crate) fn wrap_side(v: Option<&str>) -> WrapSide {
    match v {
        Some("left") => WrapSide::Left,
        Some("right") => WrapSide::Right,
        Some("largest") => WrapSide::Largest,
        _ => WrapSide::Both,
    }
}
