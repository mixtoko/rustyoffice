//! Neutral text document, between ODT and DOCX.
//!
//! Each format is read into this model and written from it: that way each format's rules live in
//! a single place and the round trip can be checked. Measurements in points; colours as `RRGGBB`.
//! Tab positions count from the page margin, as in Word.
use ooxml::light_sort::LightSort as _;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
pub use super::deletions::DeletedBreak;
pub use super::kept::Kept;
pub use super::typography::{DropCap, LineNumbering};
pub use super::word_kept::WordKept;

/// Language of a text that is not checked, in an ODT (`w:noProof` in a DOCX).
pub const NOT_CHECKED: &str = "zxx";
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sub {
    No,
    Simple,
    Double,
    Thick,
    Points,
    Dashed,
    Wave,
    Words,
    LongDash,
    DotDash,
    DotDotDash,
    DoubleWave,
    ThickPoints,
    ThickDashed,
    ThickLongDash,
    ThickDotDash,
    ThickDotDotDash,
    ThickWave,
}
/// Letters that stand out of the paper or go into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relief {
    No,
    Raised,
    Sunken,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vert {
    Normal,
    Super,
    Sub,
}

/// Character formatting. `None` means inherit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropC {
    pub font: Option<String>,
    pub font_east_asia: Option<String>,
    pub font_complex: Option<String>,
    /// What the font is asked for, as `ooxml::font_features`: with a `!` before it, and nothing else.
    pub features: Option<String>,
    /// How little is seen through them, in per cent.
    pub opacity: Option<u8>,
    /// Degrees they are turned, anticlockwise, and whether they are fitted to the line.
    pub turn: Option<(u16, bool)>,
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<Sub>,
    /// `RRGGBB` or `auto`, which is that of the text.
    pub underline_color: Option<String>,
    pub overline: Option<Sub>,
    pub overline_color: Option<String>,
    /// 0 no strikethrough, 1 single, 2 double.
    pub strike: Option<u8>,
    pub vertical: Option<Vert>,
    /// Points above the baseline, with the same size.
    pub raise: Option<f32>,
    /// `RRGGBB` or `auto`.
    pub color: Option<String>,
    /// What it is of the theme, if it is one of its colours (`ooxml::theme::picked`). Goes with `color`.
    pub color_theme: Option<u8>,
    /// Background colour of the text (highlight).
    pub highlight: Option<String>,
    pub small_caps: Option<bool>,
    pub caps: Option<bool>,
    pub hidden: Option<bool>,
    pub char_spacing: Option<f32>,
    pub kern: Option<bool>,
    /// Horizontal scale in %.
    pub scale: Option<u16>,
    /// `es-ES`.
    pub lang: Option<String>,
    pub shape_outline: Option<bool>,
    pub shadow: Option<bool>,
    pub relief: Option<Relief>,
    /// Marks over or under each letter, by Word's name.
    pub emphasis: Option<&'static str>,
    /// Around the text. `Some(None)` is none, on purpose.
    pub border: Option<Option<Border>>,
    /// Complex scripts (Arabic, Hebrew...): size, bold, italic and language of their own.
    pub size_complex: Option<f32>,
    pub bold_complex: Option<bool>,
    pub italic_complex: Option<bool>,
    pub lang_complex: Option<String>,
    /// What an ODT says and is not in the others.
    pub kept: Kept,
    /// The same of a DOCX.
    pub word: WordKept,
}
impl PropC {
    /// Overlays what `o` defines.
    pub fn over(&mut self, o: &PropC) {
        self.kept.over(super::kept::LETTERS, &o.kept, || super::odt_write::letter_attrs(o));
        if o.highlight.is_some() {
            self.word.without("w:shd");
        }
        self.word.over(&o.word);
        if self.features.is_some() || o.features.is_some() {
            super::letter_features::over(&mut self.features, o.font.is_some(), &o.features);
        }
        if o.color.is_some() {
            self.color_theme = o.color_theme;
        }
        macro_rules! m { ($($c:ident),*) => { $( if o.$c.is_some() { self.$c = o.$c.clone(); } )* } }
        m!(font, font_east_asia, font_complex, size, bold, italic, underline, underline_color, overline, overline_color, strike, vertical, raise, color, highlight, small_caps, caps, hidden, char_spacing, kern, scale, lang, shape_outline, shadow, size_complex, bold_complex, italic_complex, lang_complex, relief, emphasis, border, opacity, turn);
    }
    /// Takes from `o` what neither this nor any of `said` defines.
    pub fn under(&mut self, o: &PropC, said: &[&PropC]) {
        if self.color.is_none() && said.iter().all(|s| s.color.is_none()) {
            self.color_theme = o.color_theme;
        }
        macro_rules! m { ($($c:ident),*) => { $( if self.$c.is_none() && said.iter().all(|s| s.$c.is_none()) { self.$c = o.$c.clone(); } )* } }
        m!(font, font_east_asia, font_complex, features, size, bold, italic, underline, underline_color, overline, overline_color, strike, vertical, raise, color, highlight, small_caps, caps, hidden, char_spacing, kern, scale, lang, shape_outline, shadow, size_complex, bold_complex, italic_complex, lang_complex, relief, emphasis, border, opacity, turn);
    }
    pub fn empty(&self) -> bool {
        *self == PropC::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
    Just,
    /// The last line too.
    JustAll,
    /// The same as `Just`, as Word has it for Thai.
    JustThai,
    /// The last line in the centre.
    JustCenter,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineRule {
    /// Multiple of single line spacing.
    Prop(f32),
    Exact(f32),
    AtLeast(f32),
    /// Added to each line, in points, and the multiple of the line that stands for it in Word.
    Added(f32, f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabKind {
    Left,
    Center,
    Right,
    Decimal,
    /// Takes away the one its style has here, as Word says it.
    Clear,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub pos: f32,
    pub kind: TabKind,
    pub fill: Option<char>,
    /// What a decimal one lines up, if an ODT says it.
    pub sign: Option<char>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderStyle {
    Simple,
    Double,
    Points,
    Dashed,
    /// Another one of Word, by its name (`borders`).
    Other(&'static str),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    pub width: f32,
    pub style: BorderStyle,
    pub color: String,
    /// Spacing from the text.
    pub space: f32,
}
impl Border {
    /// What it takes: a double one is two lines and the space between them.
    pub fn whole(&self) -> f32 {
        match self.style {
            BorderStyle::Double => 3. * self.width,
            BorderStyle::Other(n) => ooxml::word_fields::compound_border(n, self.width).map_or(self.width, |w| 3. * w),
            _ => self.width,
        }
    }
}
/// Top, bottom, left, right. `Some(None)` is an explicit "no border".
pub type Borders = [Option<Option<Border>>; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropP {
    pub align: Option<Align>,
    pub left: Option<f32>,
    pub right: Option<f32>,
    /// First-line indent; negative is a hanging indent.
    pub first_line: Option<f32>,
    pub before: Option<f32>,
    pub after: Option<f32>,
    pub line_spacing: Option<LineRule>,
    pub tabs: Option<Vec<Tab>>,
    pub keep_next: Option<bool>,
    pub keep_lines: Option<bool>,
    pub widow_control: Option<bool>,
    /// No space between paragraphs of the same style.
    pub contextual: Option<bool>,
    pub page_break_before: Option<bool>,
    pub background: Option<String>,
    /// The gradient whose mean is `background`: they go together.
    pub gradient: Option<Arc<ooxml::shade::Gradient>>,
    pub borders: Option<Borders>,
    /// Between paragraphs with the same borders.
    pub between: Option<Option<Border>>,
    pub box_shadow: Option<bool>,
    /// Outline level, 1 to 9.
    /// From 1 on; zero takes away the one of the style it comes from, as the title of an index does.
    pub outline: Option<u8>,
    pub rtl: Option<bool>,
    pub drop_cap: Option<DropCap>,
    /// The frame of Word it is in, until they are joined.
    pub frame: Option<Box<super::frames::Frame>>,
    pub hyphenate: Option<bool>,
    pub line_numbers: Option<bool>,
    /// Whether its lines follow the grid of the page.
    pub grid: Option<bool>,
    /// Least, wanted and greatest space between the words of a justified line, in per cent; zero, not said.
    pub word_spaces: Option<[u16; 3]>,
    /// What an ODT says and is not in the others, and the same of its hyphenation and its drop cap.
    pub kept: Kept,
    pub breaks: Kept,
    pub cap: Kept,
    /// The same of a DOCX.
    pub word: WordKept,
}
impl PropP {
    /// Overlays what `o` defines.
    pub fn over(&mut self, o: &PropP) {
        self.kept.over(super::kept::PARAGRAPH, &o.kept, || super::odt_write::paragraph_attrs(o, None, true));
        self.breaks.over(super::kept::BREAKS, &o.breaks, String::new);
        if o.background.is_some() {
            self.word.without("w:shd");
        }
        if o.align.is_some() {
            self.word.without("w:jc");
        }
        self.word.over(&o.word);
        if o.drop_cap.is_some() {
            self.cap.clone_from(&o.cap);
        }
        if o.background.is_some() {
            self.gradient.clone_from(&o.gradient);
        }
        if let Some(v) = o.word_spaces {
            let mut now = self.word_spaces.unwrap_or_default();
            now.iter_mut().zip(v).filter(|x| x.1 > 0).for_each(|x| *x.0 = x.1);
            self.word_spaces = Some(now);
        }
        macro_rules! m { ($($c:ident),*) => { $( if o.$c.is_some() { self.$c = o.$c.clone(); } )* } }
        m!(align, left, right, first_line, before, after, line_spacing, tabs, keep_next, keep_lines, widow_control, contextual, grid, page_break_before, background, borders, between, box_shadow, outline, rtl, drop_cap, hyphenate, line_numbers);
    }
    /// Takes from `o` what neither this nor any of `said` defines.
    pub fn under(&mut self, o: &PropP, said: &[&PropP]) {
        if self.background.is_none() && said.iter().all(|s| s.background.is_none()) {
            self.gradient.clone_from(&o.gradient);
        }
        macro_rules! m { ($($c:ident),*) => { $( if self.$c.is_none() && said.iter().all(|s| s.$c.is_none()) { self.$c = o.$c.clone(); } )* } }
        m!(align, left, right, first_line, before, after, line_spacing, tabs, keep_next, keep_lines, widow_control, contextual, grid, page_break_before, background, borders, between, box_shadow, outline, rtl, drop_cap, hyphenate, line_numbers, word_spaces);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StyleKind {
    Paragraph,
    Character,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// Internal name in the source format (`Heading_20_1`, `Heading1`…).
    pub id: String,
    /// Name the user sees.
    pub name: String,
    pub kind: StyleKind,
    pub parent: Option<String>,
    pub next: Option<String>,
    pub pp: PropP,
    pub pc: PropC,
    /// List and level set by the style (numbered headings).
    pub list: Option<(usize, u8)>,
    /// The one of letters that goes with one of paragraphs, and the other way round.
    pub linked: Option<String>,
    pub word: WordKept,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NumFormat {
    Decimal,
    DecimalZero,
    LowerLetter,
    UpperLetter,
    RomanLower,
    RomanUpper,
    Bullet,
    Nothing,
    /// Any other of Word's, by its name.
    Other(&'static str),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Continue {
    Tab,
    Space,
    Nothing,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub format: NumFormat,
    /// As in Word: `%1.%2.`; for bullets, the character.
    pub text: String,
    pub start: u32,
    pub left: f32,
    /// Hanging indent (positive).
    pub indent: f32,
    pub tab: Option<f32>,
    pub continues: Continue,
    pub align: Align,
    pub pc: PropC,
    /// The one of its bullet, in `Doc::media`, and its size.
    pub picture: Option<(usize, (f32, f32))>,
    pub word: WordKept,
}
impl Default for Level {
    fn default() -> Level {
        Level { format: NumFormat::Decimal, text: "%1.".into(), start: 1, left: 36., indent: 18., tab: None, continues: Continue::Tab, align: Align::Left, pc: PropC::default(), picture: None, word: WordKept::default() }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// Name of the ODF list style, if it had one.
    pub name: Option<String>,
    pub levels: Vec<Level>,
}

/// The list of what says that it is in none, unlike its style (`numId` 0).
pub const NO_LIST: usize = usize::MAX;

#[derive(Clone, Debug, PartialEq)]
pub struct ListRef {
    pub list: usize,
    /// Numberings that continue the count share an instance.
    pub instance: u32,
    pub level: u8,
    /// Restarts the count here at this number.
    pub restart: Option<u32>,
    /// Paragraph inside the list but without a number (`list-header`).
    pub unnumbered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Break {
    Line,
    Page,
    Column,
}
/// What a cross-reference shows of its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefShow {
    Text,
    Page,
    Number,
    /// With the levels above.
    FullNumber,
    LastNumber,
    /// «Above» or «below».
    Direction,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Sequence {
    pub name: String,
    /// How its number is written, by Word's name.
    pub format: &'static str,
    /// It starts again at each heading of this level.
    pub restart: Option<u8>,
    pub step: Step,
}
/// What a sequence shows each time: the next number, that one, or the last one again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Next,
    To(u32),
    Same,
}
/// Word's switches for the number of a field, and their names in lists.
const NUMBER_SWITCHES: [(&str, &str); 5] = [("ARABIC", "decimal"), ("alphabetic", "lowerLetter"), ("ALPHABETIC", "upperLetter"), ("roman", "lowerRoman"), ("ROMAN", "upperRoman")];
impl Sequence {
    pub fn from_word(instr: &str) -> Option<Sequence> {
        let w = ooxml::word_fields::words(instr);
        let name = super::docx_read::sequence_name(w.get(1)?)?;
        let after = |k: &str| w.iter().position(|x| x == k).and_then(|i| w.get(i + 1));
        let is_upper = |s: &str| s.starts_with(char::is_uppercase);
        let format = w.windows(2).filter(|p| p[0] == "\\*").find_map(|p| NUMBER_SWITCHES.iter().skip(1).find(|f| f.0.eq_ignore_ascii_case(&p[1]) && is_upper(f.0) == is_upper(&p[1])));
        let step = match after("\\r").and_then(|n| n.parse().ok()) {
            Some(n) => Step::To(n),
            None if w.iter().any(|x| x == "\\c") => Step::Same,
            None => Step::Next,
        };
        Some(Sequence { name, format: format.map_or("decimal", |f| f.1), restart: after("\\s").and_then(|n| n.parse().ok()).filter(|n| (1..=9).contains(n)), step })
    }
    pub fn word(&self) -> String {
        let switch = NUMBER_SWITCHES.iter().find(|f| f.1 == self.format).map_or("ARABIC", |f| f.0);
        let step = match self.step {
            Step::Next => String::new(),
            Step::To(n) => format!(" \\r {n}"),
            Step::Same => " \\c".into(),
        };
        format!(" SEQ {} \\* {switch}{}{step} ", self.name, self.restart.map(|n| format!(" \\s {n}")).unwrap_or_default())
    }
    /// The `text:formula` of ODF.
    pub fn odf(&self) -> String {
        match self.step {
            Step::Next => format!("ooow:{}+1", self.name),
            Step::To(n) => format!("ooow:{n}"),
            Step::Same => format!("ooow:{}", self.name),
        }
    }
    pub fn step_of(formula: Option<&str>) -> Step {
        let f = formula.map_or("", |f| f.rsplit_once(':').map_or(f, |x| x.1)).trim();
        match f.parse() {
            Ok(n) => Step::To(n),
            Err(_) if !f.is_empty() && f.chars().all(|c| c.is_alphanumeric() || c == '_') => Step::Same,
            Err(_) => Step::Next,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Page,
    /// With a format of its own, by Word's name.
    PageAs(&'static str),
    Pages,
    PagesAs(&'static str),
    /// With Word's picture (`\@ "dd/MM/yyyy"`), if it has one.
    Date(Option<String>),
    Hour(Option<String>),
    Title,
    /// The heading of this level the page is in: `STYLEREF 1`, `text:chapter`.
    Chapter(u8),
    Subject,
    Author,
    File,
    Words,
    /// When the document was made (`CREATEDATE`) or, with `true`, saved (`SAVEDATE`).
    Made(bool, Option<String>),
    /// Another property of the document, by Word's name of the field (`properties`).
    Info(&'static str),
    /// A numbered sequence (captions): `SEQ name`, `text:sequence`.
    Sequence(Sequence),
    /// The number of the heading of this level: `STYLEREF 1 \s`. In ODF it goes in the
    /// `text:sequence` after it.
    ChapterNumber(u8),
    /// A cross-reference to a bookmark: `REF`, `PAGEREF`, `text:bookmark-ref`.
    Ref { target: String, show: RefShow },
    /// The number of the note inside a bookmark: `NOTEREF`, `text:note-ref`.
    NoteRef(String),
    /// `CITATION`, `text:bibliography-mark`.
    Citation(ooxml::bibliography::Citation),
    /// An alphabetical index entry: `XE "main:sub"`, `text:alphabetical-index-mark`. `strong`: its main place.
    /// `more`: what else Word says of it (`xe_more`).
    IndexEntry { levels: Vec<String>, strong: bool, more: String },
    /// An entry for the table of contents, or for the index with this name, that is not in the text:
    /// `TC "text" \l 1`, `text:toc-mark`, `text:user-index-mark`.
    TocEntry { text: String, level: u8, index: Option<String> },
    /// A mail merge field: `MERGEFIELD name`, `text:database-display`.
    Merge(String),
    /// The next record of the mail merge: `NEXT`, `text:database-next`.
    Next,
    /// A property the document makes up: `DOCPROPERTY`, `text:user-defined`. Like the next one, with
    /// the format its value is shown in, as Excel's code.
    Property(String, Option<String>),
    /// A user field: `DOCVARIABLE`, `text:user-field-get`.
    Variable(String, Option<String>),
    /// Text that depends on a condition: `IF`, `text:conditional-text`.
    If(Box<ooxml::condition::Condition>),
    /// One of OpenDocument that `IF` does not have, with its two texts.
    OdfCondition(Box<[String; 3]>),
    /// One of OpenDocument that has nothing like it in Word.
    Odf(Box<super::odf_fields::OdfField>),
    /// A table formula in Word's syntax, without `=` (`SUM(ABOVE) \# "0.00"`); in ODF it is
    /// the cell's `table:formula`.
    Formula(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RelH {
    Page,
    Margin,
    Column,
    Character,
    /// The room of the left margin and that of the right one.
    StartMargin,
    EndMargin,
    /// The left margin of the odd pages and the right one of the even ones, and the other way round.
    Inside,
    Outside,
}
impl RelH {
    pub fn word(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Margin => "margin",
            Self::Column => "column",
            Self::Character => "character",
            Self::StartMargin => "leftMargin",
            Self::EndMargin => "rightMargin",
            Self::Inside => "insideMargin",
            Self::Outside => "outsideMargin",
        }
    }
    pub fn vml(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Margin => "margin",
            Self::Column | Self::Character => "text",
            Self::StartMargin => "left-margin-area",
            Self::EndMargin => "right-margin-area",
            Self::Inside => "inner-margin-area",
            Self::Outside => "outer-margin-area",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RelV {
    Page,
    Margin,
    Paragraph,
    Line,
    TopMargin,
    BottomMargin,
}
impl RelV {
    pub fn word(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Margin => "margin",
            Self::Paragraph => "paragraph",
            Self::Line => "line",
            Self::TopMargin => "topMargin",
            Self::BottomMargin => "bottomMargin",
        }
    }
    pub fn vml(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Margin => "margin",
            Self::Paragraph | Self::Line => "text",
            Self::TopMargin => "top-margin-area",
            Self::BottomMargin => "bottom-margin-area",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VAlign {
    Top,
    Center,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrap {
    Square,
    TopAndBottom,
    Behind,
    InFront,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub x: f32,
    pub y: f32,
    pub rel_h: RelH,
    pub rel_v: RelV,
    pub h_align: Option<HAlign>,
    pub v_align: Option<VAlign>,
    pub fitting: Wrap,
    /// For `Square`: the side the text goes on.
    pub side: WrapSide,
    /// Spacing from the surrounding text: top, bottom, left, right.
    pub margin: [f32; 4],
    /// The higher, the closer: Word's `relativeHeight`, LibreOffice's `draw:z-index`.
    pub depth: Option<u32>,
    /// For `Square`: the text goes round this and not round the box. That of a whole box, for a shape
    /// or a picture that is not one, is still to be found.
    pub contour: Option<Arc<ooxml::contour::Contour>>,
}
impl Anchor {
    /// The same place from the edge of the paper, if it is in one of its margins, for the formats that
    /// do not have them: that of an odd page.
    pub(super) fn on_paper(mut self, p: &Page, (w, h): (f32, f32)) -> Anchor {
        let left = (0., p.margin[3] + p.gutter);
        let right = (p.width - p.margin[1], p.margin[1]);
        let across = match self.rel_h {
            RelH::StartMargin | RelH::Inside => Some(left),
            RelH::EndMargin | RelH::Outside => Some(right),
            _ => None,
        };
        if let Some((from, room)) = across {
            self.x = from
                + match self.h_align.take() {
                    None => self.x,
                    Some(HAlign::Left) => 0.,
                    Some(HAlign::Center) => (room - w) / 2.,
                    Some(HAlign::Right) => room - w,
                };
            self.rel_h = RelH::Page;
        }
        let down = match self.rel_v {
            RelV::TopMargin => Some((0., p.margin[0])),
            RelV::BottomMargin => Some((p.height - p.margin[2], p.margin[2])),
            _ => None,
        };
        if let Some((from, room)) = down {
            self.y = from
                + match self.v_align.take() {
                    None => self.y,
                    Some(VAlign::Top) => 0.,
                    Some(VAlign::Center) => (room - h) / 2.,
                    Some(VAlign::Bottom) => room - h,
                };
            self.rel_v = RelV::Page;
        }
        self
    }
}
/// Word's `wrapText`, LibreOffice's `style:wrap` `parallel`, `left`, `right` and `dynamic`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapSide {
    #[default]
    Both,
    Left,
    Right,
    Largest,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// Index into `Doc::media`.
    pub middle: usize,
    pub width: f32,
    pub height: f32,
    /// `None` sits inline with the text.
    pub anchor: Option<Anchor>,
    /// Empty if it has none.
    pub name: String,
    /// In a line of text, how far its bottom is over where the letters stand, in points.
    pub rise: f32,
    pub description: String,
    /// Washed out, as a picture watermark.
    pub washout: bool,
    pub look: ooxml::picture::Look,
    /// It is where someone has to sign.
    pub signature: Option<Box<ooxml::signature_line::SignatureLine>>,
    /// Its areas with a link.
    pub map: Option<Box<ooxml::image_map::ImageMap>>,
    pub kept: super::kept::FrameKept,
}
/// The name of a picture; that of a watermark says that it is one, and is not kept.
pub fn picture_name(n: &str) -> String {
    if n.starts_with("PowerPlusWaterMarkObject") { String::new() } else { n.chars().filter(|c| !c.is_control()).take(200).collect() }
}
/// A chart, already translated for the format it goes to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// The `c:chartSpace` part for Word, or the `content.xml` of the object for ODF.
    pub xml: String,
    /// The `styles.xml` of the object for ODF, if it has one.
    pub styles: String,
    /// Workbook with its data, which Word opens to edit them.
    pub book: Option<Vec<u8>>,
    /// What it is, if it is one of Office 2016.
    pub modern: Option<Box<crate::chart::ModernPart>>,
    /// The workbook outside the document that has its data.
    pub link: Option<String>,
    pub width: f32,
    pub height: f32,
    pub anchor: Option<Anchor>,
    pub description: String,
}
impl From<crate::slides::model::ChartPart> for Chart {
    fn from(c: crate::slides::model::ChartPart) -> Chart {
        Chart { xml: c.xml, styles: c.styles, book: c.book, modern: c.modern, link: c.link, ..Default::default() }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct TextBox {
    pub width: f32,
    pub height: f32,
    pub anchor: Option<Anchor>,
    /// In a line of text, how far its bottom is over where the letters stand, in points.
    pub rise: f32,
    pub background: Option<String>,
    /// A rectangle with its gradient, its picture or its hatch, if it is not just a colour.
    pub fill: Option<Box<crate::slides::model::Shape>>,
    pub border: Option<Border>,
    /// Between its edge and its text: top, right, bottom and left.
    pub padding: [f32; 4],
    pub blocks: Vec<Block>,
    /// Its height is only the least one.
    pub grows: bool,
    /// Its text goes on in another one, or comes from it.
    pub link: Option<BoxLink>,
    /// Empty if it has none.
    pub name: String,
    pub kept: super::kept::FrameKept,
}
/// The place of a text box in a chain of them. The first one has all the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoxLink {
    pub chain: u32,
    /// 0 is the first one.
    pub seq: u32,
}
/// A drawing shape or a group of them, as in a presentation. In `shape`, `id` numbers the shapes
/// that have text, which is in `texts` with the formatting of the document, and pictures point into
/// `Doc::media`. The position of the box only counts between the shapes of a group.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub shape: crate::slides::model::Shape,
    /// Those that a group has inside, by the number that its shape says.
    pub charts: Vec<Chart>,
    pub texts: Vec<(u32, Vec<Block>)>,
    pub anchor: Option<Anchor>,
    /// Room around it when it goes in the line: top, right, bottom and left, in points.
    pub room: [f32; 4],
    /// Only of a picture.
    pub kept: super::kept::FrameKept,
}
/// Text drawn as a shape (watermarks, WordArt): stretched to its box and turned.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub font: String,
    /// `RRGGBB`.
    pub color: String,
    /// 1 is opaque.
    pub opacity: f32,
    /// Degrees, anticlockwise.
    pub rotation: f32,
    pub width: f32,
    pub height: f32,
    pub anchor: Option<Anchor>,
    /// Made as the page watermark (Word's `PowerPlusWaterMarkObject`).
    pub watermark: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChangeKind {
    Insertion,
    Deleted,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum FormKind {
    #[default]
    Rich,
    Text,
    Check(bool),
    /// Text and value of each one. In the old ones, which is chosen: they have no content.
    List { items: Vec<(String, String)>, free: bool, chosen: Option<usize> },
    /// Word's date picture, language and date (`2026-12-21T00:00:00Z`).
    Date { format: String, lang: String, day: String },
    /// Another field of Word, or one that says more than ODF has, with its instruction.
    Field(String),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub name: String,
    pub tag: String,
    /// As in `w:lock`.
    pub lock: String,
    /// What it shows is the hint, not something filled in.
    pub hint: bool,
    pub kind: FormKind,
    /// A field from before the content controls (`FORMTEXT`…).
    pub old: bool,
    /// Of the old text ones: what it starts with and its most letters.
    pub first: String,
    pub max: Option<u32>,
    /// What it asks for (`number`, `date`…) and how it is written once filled in.
    pub format: [String; 2],
    pub help: String,
    /// What a DOCX says of it and is not in the others.
    pub word: WordKept,
}

/// Where a link goes, what is read when pointing at it and the window that it asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub to: String,
    pub tip: Option<String>,
    pub window: Option<String>,
}
impl Link {
    pub fn new(to: impl Into<String>, tip: Option<&str>, window: Option<&str>) -> Link {
        let own = |v: Option<&str>| v.filter(|v| !v.is_empty() && v.len() <= 2000).map(String::from);
        Link { to: to.into(), tip: own(tip), window: own(window) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ins {
    Text { t: String, style: Option<String>, pc: PropC },
    Tab { pc: PropC },
    /// With the letters it has, if they are known: a line without anything else is as tall as they are.
    Break(Break, Option<Box<(Option<String>, PropC)>>),
    Field { field: Field, text: String, pc: PropC },
    /// Target: address or `#bookmark`.
    LinkStart(Link),
    LinkEnd,
    /// A form field, whose content goes until `FormEnd`.
    FormStart(Box<Form>),
    FormEnd,
    /// The text that goes until `RubyEnd` has a phonetic guide: `ruby::under` makes them.
    RubyStart(Box<super::ruby::Ruby>),
    RubyEnd,
    BookmarkStart(String),
    BookmarkEnd(String),
    Note {
        final_: bool,
        body: Vec<Block>,
        pc: PropC,
        /// What is seen instead of its number: then it does not count.
        mark: Option<String>,
    },
    Image(Image),
    /// What an embedded object has inside; its picture comes next.
    Object(Box<crate::objects::Object>),
    Chart(Box<Chart>),
    TextBox(Box<TextBox>),
    Label(Box<Label>),
    Figure(Box<Figure>),
    /// Index into `Doc::comments`.
    CommentStart(usize),
    CommentEnd(usize),
    ChangeStart { id: usize, kind: ChangeKind, author: String, date: String, inserted: Option<Box<(String, String)>> },
    ChangeEnd(usize),
    /// A paragraph break deleted with tracking: ODF has as one paragraph those it was between.
    DeletedBreak(Box<DeletedBreak>),
    /// Text whose format has been changed with tracking, until `FormatEnd`. They do not nest.
    FormatStart(Box<FormatChange>),
    FormatEnd,
    /// An equation (MathML in ODF, OMML in Word).
    Formula(Box<equations::Equation>),
}

/// Longest note of a tracked change that is kept.
const NOTE: usize = 10_000;
/// The date of a tracked change with the note somebody wrote about it, which goes wherever the date
/// goes. No date nor XML has that sign.
pub fn date_with_note(date: &str, note: &str) -> String {
    if note.trim().is_empty() { date.into() } else { format!("{date}\u{1}{}", note.chars().take(NOTE).collect::<String>()) }
}
/// The two of them apart.
pub fn date_and_note(date: &str) -> (&str, &str) {
    date.split_once('\u{1}').unwrap_or((date, ""))
}

/// Who changed a format and what it was: the style of characters and what was set by hand. `None` if
/// the file does not say it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormatChange {
    pub author: String,
    pub date: String,
    pub before: Option<(Option<String>, PropC)>,
}
/// The same of a paragraph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphChange {
    pub author: String,
    pub date: String,
    pub style: Option<String>,
    pub pp: PropP,
    /// The list it was in.
    pub list: Option<ListRef>,
}

/// The style of a paragraph, what was set by hand and its list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub style: Option<String>,
    pub pp: PropP,
    pub list: Option<ListRef>,
}
/// Who inserted or deleted the end of a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: ChangeKind,
    pub author: String,
    pub date: String,
    /// Of something deleted, who had inserted it and when, if that was not accepted.
    pub inserted: Option<Box<(String, String)>>,
}
impl Mark {
    pub fn start(&self, id: usize) -> Ins {
        Ins::ChangeStart { id, kind: self.kind, author: self.author.clone(), date: self.date.clone(), inserted: self.inserted.clone() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    pub style: Option<String>,
    pub pp: PropP,
    /// Formatting of the end-of-paragraph mark.
    pub pc: PropC,
    pub list: Option<ListRef>,
    /// Where the number that its style gives is counted, if that is known: `list` is not said.
    pub counted: Option<ListRef>,
    pub ins: Vec<Ins>,
    pub before: Option<Box<ParagraphChange>>,
    /// Tracked change of its end.
    pub mark: Option<Box<Mark>>,
    /// It is only there for the break that begins the next one, in ODF, to leave a page.
    pub only_page: bool,
}
impl Paragraph {
    pub fn text(&self) -> String {
        let mut o = String::new();
        for i in &self.ins {
            match i {
                Ins::Text { t, .. } => o.push_str(t),
                Ins::Tab { .. } => o.push('\t'),
                Ins::Break(Break::Line, _) => o.push('\n'),
                _ => {}
            }
        }
        o
    }
}

impl Paragraph {
    /// Whether it would only be there to end a section of Word, after `before`: LibreOffice leaves it out, and it
    /// is not drawn. In ODT it is an empty line. After a page break it is what makes the empty page.
    pub fn only_ends(&self, before: Option<&Block>) -> bool {
        let p = &self.pp;
        let plain = p.borders.is_none() && p.frame.is_none() && p.page_break_before != Some(true) && self.list.is_none() && self.counted.is_none() && self.mark.is_none() && self.before.is_none();
        self.ins.is_empty() && plain && matches!(before, Some(Block::P(q)) if q.pp.frame.is_none() && !q.ins.iter().any(|i| matches!(i, Ins::Break(Break::Page | Break::Column, _))))
    }
    /// Marks that nobody sees, alone after the last page break, go before it: in ODF what comes after a break is
    /// another paragraph, and they would have a line in the next page.
    fn marks_before_break(&mut self) {
        let Some(k) = self.ins.iter().rposition(|i| matches!(i, Ins::Break(Break::Page, _))) else { return };
        let own = k > 0 && matches!((&self.ins[k - 1], self.ins.get(k + 1)), (Ins::ChangeStart { .. }, Some(Ins::ChangeEnd(_))));
        let (from, to) = (k - own as usize, k + 1 + own as usize);
        let after = &self.ins[to..];
        // What only begins there belongs to what follows.
        let only = after.iter().all(|i| matches!(i, Ins::BookmarkStart(_) | Ins::CommentStart(_) | Ins::BookmarkEnd(_) | Ins::CommentEnd(_) | Ins::LinkEnd | Ins::FormEnd | Ins::Field { field: Field::IndexEntry { .. } | Field::TocEntry { .. }, .. }));
        // There may be thousands of them.
        let alone = only && {
            let marks: HashSet<_> = after.iter().filter_map(|i| if let Ins::BookmarkEnd(n) = i { Some(n) } else { None }).collect();
            let comments: HashSet<_> = after.iter().filter_map(|i| if let Ins::CommentEnd(n) = i { Some(n) } else { None }).collect();
            after.iter().all(|i| match i {
                Ins::BookmarkStart(n) => marks.contains(n),
                Ins::CommentStart(n) => comments.contains(n),
                _ => true,
            })
        };
        if alone {
            self.ins[from..].rotate_left(to - from);
        }
    }
    /// The paragraph split at its page and column breaks, which in ODF go between paragraphs:
    /// break before, content and break after. Empty pieces are removed.
    pub fn chunks(&self) -> Vec<(Option<Break>, &[Ins], Option<Break>)> {
        let es = |i: &Ins| matches!(i, Ins::Break(Break::Page | Break::Column, _));
        if !self.ins.iter().any(es) {
            return vec![(None, &self.ins[..], None)];
        }
        let mut v: Vec<(Option<Break>, &[Ins], Option<Break>)> = vec![];
        let mut before = None;
        let mut begin = 0;
        for (k, i) in self.ins.iter().enumerate() {
            if let Ins::Break(s @ (Break::Page | Break::Column), _) = i {
                // The break is of the paragraph that comes: its change cannot be said.
                let own = k > begin && matches!((&self.ins[k - 1], self.ins.get(k + 1)), (Ins::ChangeStart { .. }, Some(Ins::ChangeEnd(_))));
                if k - own as usize > begin {
                    v.push((before.take(), &self.ins[begin..k - own as usize], None));
                } else if before.is_some() {
                    // Nothing between two of them: a page, or a column, of its own.
                    v.push((before.take(), &[], None));
                }
                before = Some(*s);
                begin = k + 1 + own as usize;
            }
        }
        if begin < self.ins.len() {
            v.push((before.take(), &self.ins[begin..], None));
        }
        if before == Some(Break::Column) {
            // The end of the paragraph goes with what comes after it: an empty line in the next column.
            v.push((before.take(), &[], None));
        }
        if let Some(s) = before {
            match v.last_mut() {
                Some(u) => u.2 = Some(s),
                None => v.push((None, &[], Some(s))),
            }
        }
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VMerge {
    No,
    Start,
    Continue,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CellVAlign {
    Top,
    Center,
    Bottom,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub span: u32,
    pub vmerge: VMerge,
    pub background: Option<String>,
    pub borders: Borders,
    /// Top, bottom, left, right.
    pub fill: Option<[f32; 4]>,
    pub valign: Option<CellVAlign>,
    /// Text turned a quarter, clockwise (1) or anticlockwise (-1).
    pub turn: i8,
    pub blocks: Vec<Block>,
    pub kept: Kept,
    pub value: Kept,
    pub word: WordKept,
}
impl Default for Cell {
    fn default() -> Cell {
        Cell { span: 1, vmerge: VMerge::No, background: None, borders: Default::default(), fill: None, valign: None, turn: 0, blocks: vec![], kept: Kept::default(), value: Kept::default(), word: WordKept::default() }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Height and whether it is exact (otherwise, minimum).
    pub height: Option<(f32, bool)>,
    pub header: bool,
    pub cant_split: bool,
    /// Inserted or deleted with tracking.
    pub mark: Option<Box<Mark>>,
    pub cells: Vec<Cell>,
    pub word: WordKept,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub width: Option<f32>,
    /// What it takes of the text, in percent, if it is said that way.
    pub percent: Option<f32>,
    /// For who cannot see it.
    pub title: String,
    pub description: String,
    pub align: Option<Align>,
    pub indent: Option<f32>,
    pub columns: Vec<f32>,
    pub rows: Vec<Row>,
    pub background: Option<String>,
    /// Room above and below, which Word's do not have.
    pub space: [f32; 2],
    /// Between its cells, which ODF's do not have.
    pub cell_spacing: Option<f32>,
    /// What is typed in its cells is taken for a number if it is one.
    pub numbers: bool,
    /// With text around it.
    pub float: Option<super::floating_tables::Float>,
    /// The first column on the right (`w:bidiVisual`, ODF `style:writing-mode="rl-tb"`).
    pub rtl: bool,
    pub kept: Kept,
    pub name: Kept,
    pub word: WordKept,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    P(Paragraph),
    T(Table),
    /// An index (Word's `INDEX`, `TOC` and `BIBLIOGRAPHY` fields) with its last result.
    Index(Index),
    /// A named section starts here…
    Open(Box<ooxml::named_section::NamedSection>),
    /// …and the last one open, with this name, ends here.
    Close(String),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum IndexKind {
    #[default]
    Alphabetical,
    /// Headings down to `levels` (0: none), these other styles with their level and what is marked for it.
    /// With what each entry is made of, and the bookmark it keeps to: that of a chapter if it begins with
    /// `toc_entry::CHAPTER`.
    Contents { levels: u8, links: bool, pages: bool, styles: Vec<(String, u8)>, marks: Option<ooxml::word_fields::TocMarks>, entries: ooxml::toc_entry::Entries, within: Option<String> },
    /// The captions of a sequence.
    Figures(String),
    Bibliography,
    /// One that a DOCX does not have, with its element (`index_source::OTHERS`).
    Other(&'static str),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    pub kind: IndexKind,
    pub title: Vec<Block>,
    /// Groups the entries under their initial letter.
    pub letters: bool,
    pub blocks: Vec<Block>,
    /// Its title is the paragraphs before its section, as many as these and with this text (`index_source::sum`):
    /// it goes over all of the columns of the index.
    pub before: Option<(usize, u64)>,
    /// What the ODT it comes from says of it.
    pub source: Option<std::sync::Arc<super::index_source::Source>>,
    /// It is not made again: its field is locked.
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeaderSet {
    pub normal: Option<Vec<Block>>,
    /// `Some` if the first page is different (even if it is empty).
    pub first_line: Option<Vec<Block>>,
    pub even_pages: Option<Vec<Block>>,
}
impl HeaderSet {
    /// Whether some page has one.
    pub fn shown(&self) -> bool {
        self.normal.is_some() || [&self.first_line, &self.even_pages].into_iter().flatten().any(|b| !b.is_empty())
    }
}
/// A page break that was at the end of a paragraph (`ro:ends`) is there and not in the next one, if that one still
/// has it: another program may have taken it away.
pub fn own_breaks(b: &mut [Block]) {
    let mut ended: Option<usize> = None;
    for k in 0..=b.len() {
        if matches!(b.get(k), Some(Block::Open(_) | Block::Close(_))) {
            continue;
        }
        let said = match b.get_mut(k) {
            Some(Block::P(p)) => Some(p),
            Some(Block::T(t)) => {
                t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| own_breaks(&mut c.blocks));
                match t.rows.first_mut().and_then(|r| r.cells.first_mut()).and_then(|c| c.blocks.first_mut()) {
                    Some(Block::P(p)) => Some(p),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(i) = ended.take() {
            match said.filter(|p| p.pp.page_break_before == Some(true)) {
                Some(p) => p.pp.page_break_before = None,
                None => {
                    if let Block::P(p) = &mut b[i] {
                        p.ins.pop();
                    }
                }
            }
        }
        // That of `fo:break-after` has no letters.
        ended = matches!(b.get(k), Some(Block::P(p)) if matches!(p.ins.last(), Some(Ins::Break(Break::Page, Some(_))))).then_some(k);
    }
}
/// The name of a page style, without what cannot be in one.
pub fn page_style_name(n: &str) -> Option<String> {
    let n: String = n.chars().filter(|c| !c.is_control()).take(200).collect();
    let n = n.trim();
    (!n.is_empty()).then(|| n.to_string())
}
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// Name of its style, as it is shown. Word has none: a DOCX made here says it in `ro:page`.
    pub style_name: Option<String>,
    pub width: f32,
    pub height: f32,
    pub horizontal: bool,
    /// Top, right, bottom, left; as in Word: up to the body text.
    pub margin: [f32; 4],
    /// Whether the text begins and ends at the top and the bottom one, however tall the header and the footer are.
    pub exact: [bool; 2],
    /// From the edge of the paper to the header and to the footer.
    pub header_dist: f32,
    pub footer_dist: f32,
    pub header: HeaderSet,
    pub footer: HeaderSet,
    pub page_num_start: Option<u32>,
    /// It starts in an odd page (`true`) or in an even one, leaving one empty if needed.
    pub side: Option<bool>,
    /// Room for the binding, besides the left margin.
    pub gutter: f32,
    pub columns: u32,
    pub column_gap: f32,
    /// A line between the columns.
    pub col_separator: bool,
    /// The height of its grid of lines (`w:docGrid`, `style:layout-grid-mode`); 0, without it.
    pub grid: f32,
    /// Its columns go from right to left (`w:bidi`, `style:writing-mode="rl-tb"`).
    pub rtl: bool,
    pub background: Option<String>,
    /// Page number format as Word names it (`lowerRoman`…); `None` is 1, 2, 3.
    pub page_num_format: Option<String>,
    /// Page borders, top, bottom, left, right; `space` is the gap to the text.
    pub borders: [Option<Border>; 4],
    /// Width of each column and the gap after it, when they differ.
    pub col_widths: Vec<(f32, f32)>,
    /// Its layout, as the ODT said it.
    pub layout: Option<std::sync::Arc<super::page_layout::Layout>>,
    /// Its first page was of another style: `layout` is that of the ones that follow.
    pub first: Option<std::sync::Arc<super::page_layout::First>>,
    /// What a DOCX says of it and is not in the others.
    pub word: WordKept,
}
/// How high a grid may be.
pub const GRID: std::ops::RangeInclusive<f32> = 1. ..=1584.;
impl Page {
    /// The width of the text, without its margins.
    pub fn text_width(&self) -> f32 {
        self.width - self.margin[1] - self.margin[3] - self.gutter
    }
    /// Its margins as Word writes them: the exact ones, below zero.
    pub fn word_margin(&self) -> [f32; 4] {
        let mut m = self.margin;
        for (k, exact) in [0, 2].into_iter().zip(self.exact) {
            m[k] = if exact { -m[k] } else { m[k] };
        }
        m
    }
    /// Its borders with their gap as Word counts it, and whether it is from the edge of the paper. ODF
    /// measures it from the text, as `offsetFrom="text"` does; but Word does not go beyond 31 points, and
    /// then it is said from the edge.
    pub fn word_borders(&self) -> (bool, [Option<Border>; 4]) {
        let m = self.margin;
        let far = self.borders.iter().flatten().any(|b| b.space > 31.);
        let one = |k: usize| {
            let b = self.borders[k].as_ref()?;
            // Around the header and the footer too, where there are.
            let margin = match k {
                0 if self.header.normal.is_some() => m[0].min(self.header_dist),
                1 if self.footer.normal.is_some() => m[2].min(self.footer_dist),
                _ => m[[0, 2, 3, 1][k]],
            };
            Some(Border { space: if far { margin - b.space - b.whole() } else { b.space }, ..b.clone() })
        };
        (far, [0, 1, 2, 3].map(one))
    }
}
impl Default for Page {
    fn default() -> Page {
        // A4 with LibreOffice's margins.
        Page {
            style_name: None,
            width: 595.3,
            height: 841.9,
            horizontal: false,
            margin: [56.7; 4],
            exact: [false; 2],
            header_dist: 35.4,
            footer_dist: 35.4,
            header: Default::default(),
            footer: Default::default(),
            page_num_start: None,
            side: None,
            gutter: 0.,
            columns: 1,
            column_gap: 36.,
            col_separator: false,
            grid: 0.,
            rtl: false,
            background: None,
            page_num_format: None,
            borders: Default::default(),
            col_widths: vec![],
            layout: None,
            first: None,
            word: WordKept::default(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub page: Page,
    /// Continues on the same page as the previous one (only the columns change).
    pub continuous: bool,
    pub blocks: Vec<Block>,
    /// Its last paragraph, empty after a floating table, is a line that is seen: another one ends the section in Word.
    pub line: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub author: String,
    pub initials: String,
    pub date: String,
    pub blocks: Vec<Block>,
    /// The comment it answers, and whether it is resolved.
    pub parent: Option<usize>,
    pub done: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    /// The names of the bookmarks, and whether ODF has them as a mark of the references. Word has one kind.
    pub reference_marks: std::collections::HashMap<String, bool>,
    pub styles: Vec<Style>,
    pub default_pp: PropP,
    pub default_rp: PropC,
    pub lists: Vec<List>,
    pub sections: Vec<Section>,
    /// The colours of the theme, in the order of `ooxml::theme::COLOR_NAMES`.
    pub theme: Option<[u32; 12]>,
    /// What the shapes drawn from now on look like.
    pub new_shapes: Option<crate::slides::NewShapes>,
    pub comments: Vec<Comment>,
    /// Name (with extension) and contents.
    pub media: Vec<(String, Vec<u8>)>,
    /// Those behind paragraphs, tables and cells (`behind`): what they are called there, and their index in `media`.
    pub behind: Vec<(String, usize)>,
    pub title: Option<String>,
    pub author: Option<String>,
    /// The other properties, by their name in `docProps/core.xml` (`properties`).
    pub core: Vec<(&'static str, String)>,
    /// The margins of the even pages are those of the odd ones in a mirror.
    pub mirrored: bool,
    /// What some line is glued to.
    pub glued: super::joints::Glued,
    /// Changes are being recorded.
    pub recording: bool,
    pub default_tab: Option<f32>,
    pub warnings: Vec<String>,
    /// What it says of its fonts, and those it carries.
    pub fonts: Vec<super::fonts::Font>,
    /// The space after a paragraph and the one before the next add up, instead of the larger one.
    pub add_spacing: bool,
    /// Justified lines that end in a line break are not stretched.
    pub no_expand_break: bool,
    /// The lines of the tables follow the grid of the page too.
    pub grid_in_tables: bool,
    /// The endnotes start a page of their own (LibreOffice's `ContinuousEndnotes` off).
    pub endnotes_apart: bool,
    /// Room for the line above the footnotes, with its spaces.
    pub note_gap: Option<f32>,
    /// That line, when it is not the usual one of the format.
    pub note_line: Option<NoteLine>,
    /// What Word has there that is not a line.
    pub separators: super::separators::Separators,
    /// The spaces of a justified line are never made narrower to fit one more word.
    pub no_shrink: bool,
    /// Those of `RULES` that an ODT says, with their value.
    pub rules: Vec<(&'static str, bool)>,
    pub hyphenation: bool,
    /// Every depth of a floating object, in order: an ODT says which goes before, not how much.
    pub depths: std::collections::BTreeSet<u32>,
    pub line_numbering: Option<LineNumbering>,
    pub hyphen: HyphenSettings,
    pub merge_source: Option<MergeSource>,
    /// The database registered in LibreOffice that its fields come from, when they do not say the
    /// file: its name, the table and the kind of table.
    pub merge_database: Option<[String; 3]>,
    /// The user fields, and the properties the document makes up.
    pub variables: Vec<ooxml::custom::Variable>,
    pub properties: Vec<ooxml::custom::Property>,
    /// What may be done to it, and its password.
    pub protection: Option<ooxml::protection::Protection>,
    /// Of the footnotes and of the endnotes.
    pub note_numbers: [NoteNumbers; 2],
    /// Bibliographic sources, and whether they are cited by number.
    pub sources: Vec<ooxml::bibliography::Source>,
    pub citation_style: ooxml::bibliography::Style,
    /// Name and style sheet of a style of Word that is not written here.
    pub foreign_citations: Option<(String, String)>,
    /// What the settings of a DOCX say and is not in the others.
    pub word: WordKept,
}
impl Doc {
    /// Notes what a bookmark is. If two share their name, both are bookmarks.
    pub fn mark_kind(&mut self, name: &str, reference: bool) {
        self.reference_marks.entry(name.to_string()).and_modify(|r| *r &= reference).or_insert(reference);
    }
    pub fn is_reference_mark(&self, name: &str) -> bool {
        self.reference_marks.get(name) == Some(&true)
    }
    pub fn mark_tag(&self, name: &str) -> &'static str {
        if self.is_reference_mark(name) { "reference-mark" } else { "bookmark" }
    }
}
/// Data file of the mail merge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeSource {
    pub url: String,
    /// Sheet of a workbook; empty in a text file.
    pub sheet: String,
}
/// Hyphenation options of the whole document.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HyphenSettings {
    /// Hyphenation zone in points; `None` is the format's default (Word's quarter inch, ODF's 0).
    pub zone: Option<f32>,
    /// Most lines in a row ending with a hyphen; 0 is no limit.
    pub limit: u8,
    pub no_caps: bool,
}
impl Doc {
    /// The comment that starts the thread of the number `k`, if it is an answer: Word has only
    /// one level of them.
    pub fn thread(&self, k: usize) -> Option<usize> {
        let up = |i: usize| self.comments.get(i)?.parent.filter(|p| *p < self.comments.len());
        let mut top = up(k)?;
        for _ in 0..1000 {
            match up(top) {
                Some(p) => top = p,
                None => return (top != k).then_some(top),
            }
        }
        None
    }
    pub fn deleted_breaks(&self) -> usize {
        self.sections.iter().map(|s| deleted_breaks(&s.blocks)).sum()
    }
    /// What ODF does not have, made with what it has.
    pub fn fit_odf(&mut self) {
        // The formula is of a cell: anywhere else, it is a field that ODF does not have.
        let mut settle = |p: &mut Paragraph| {
            for i in (0..p.ins.len()).rev() {
                if let Ins::Field { field: Field::Formula(f), .. } = &p.ins[i] {
                    let instr = format!("={f}");
                    super::forms::as_other(&mut p.ins, i, instr);
                }
            }
        };
        fn alone(c: &Cell) -> bool {
            let seen = |i: &&Ins| !matches!(i, Ins::BookmarkStart(_) | Ins::BookmarkEnd(_) | Ins::FormatStart(_) | Ins::FormatEnd) && !matches!(i, Ins::Text { t, .. } if t.is_empty());
            matches!(&c.blocks[..], [Block::P(p)] if p.ins.iter().filter(seen).count() == 1)
        }
        let all = |b: &mut [Block], settle: &mut dyn FnMut(&mut Paragraph)| {
            each_block(b, true, &mut |b, free| match b {
                Block::P(p) if free => settle(p),
                Block::T(t) => {
                    // Every row takes the whole grid: the room that a row leaves is an empty cell.
                    let wide = |r: &Row| r.cells.iter().map(|c| c.span.max(1)).sum::<u32>();
                    let n = t.rows.iter().map(wide).max().unwrap_or(0).max(t.columns.len() as u32);
                    for r in &mut t.rows {
                        let left = n - wide(r);
                        if left > 0 {
                            r.cells.push(Cell { span: left, blocks: vec![Block::P(Paragraph::default())], ..Default::default() });
                        }
                    }
                    // Nor has it all the formulas of Word.
                    let rows = t.rows.len();
                    for (i, r) in t.rows.iter_mut().enumerate() {
                        let mut col = 0;
                        for c in &mut r.cells {
                            for b in &mut c.blocks {
                                let Block::P(p) = b else { continue };
                                for k in (0..p.ins.len()).rev() {
                                    if let Ins::Field { field: Field::Formula(f), .. } = &p.ins[k] {
                                        if ooxml::word_fields::word_to_lo(f, i, col, rows, n as usize).and_then(|f| ooxml::word_fields::lo_to_word(&f)).is_none() {
                                            let instr = format!("={f}");
                                            super::forms::as_other(&mut p.ins, k, instr);
                                        }
                                    }
                                }
                            }
                            col += c.span.max(1) as usize;
                        }
                    }
                }
                _ => {}
            }, &alone);
        };
        // A reference to a note that is not there has nothing to point at.
        let notes = super::references::pointed_notes(self);
        let mut stray = false;
        // The number of a chapter is only in the caption it goes with.
        let mut declared = Default::default();
        for s in &mut self.sections {
            let stories = [&mut s.page.header, &mut s.page.footer].into_iter().flat_map(|h| [&mut h.normal, &mut h.first_line, &mut h.even_pages]).flatten();
            for b in std::iter::once(&mut s.blocks).chain(stories) {
                each_block(b, true, &mut |b, _| {
                    if let Block::P(p) = b {
                        super::references::settle_chapters(&mut p.ins, &mut declared);
                        for i in &mut p.ins {
                            if let Ins::Field { field: Field::NoteRef(n), text, pc } = i {
                                if !notes.contains_key(n) {
                                    *i = Ins::Text { t: std::mem::take(text), style: None, pc: pc.clone() };
                                    stray = true;
                                }
                            }
                        }
                    }
                }, &alone);
            }
        }
        for s in &mut self.sections {
            all(&mut s.blocks, &mut settle);
            for h in [&mut s.page.header, &mut s.page.footer] {
                for b in [&mut h.normal, &mut h.first_line, &mut h.even_pages].into_iter().flatten() {
                    all(b, &mut settle);
                }
            }
        }
        use ooxml::protection::Allows;
        match self.protection.as_ref().map(|p| (p.allows, p.has_password())) {
            Some((Allows::Comments | Allows::Tracked, _)) => self.warn("En ODT el documento no queda protegido: con otros programas cualquiera puede cambiarlo."),
            Some((_, true)) => self.warn("En ODT la protección del documento va sin su contraseña: con otros programas cualquiera puede quitarla."),
            _ => {}
        }
        if stray {
            self.warn("Las referencias a notas que no existen se guardan en ODT como texto.");
        }
    }
    /// The letters of each text and paragraph mark, after the styles they have: of the paragraph and of the text.
    pub fn each_letters(&mut self, f: &mut dyn FnMut(Option<&str>, Option<&str>, &mut PropC)) {
        for s in &mut self.sections {
            let stories = [&mut s.page.header, &mut s.page.footer].into_iter().flat_map(|h| [&mut h.normal, &mut h.first_line, &mut h.even_pages]).flatten();
            for b in std::iter::once(&mut s.blocks).chain(stories) {
                each_block(b, true, &mut |b, _| {
                    let Block::P(p) = b else { return };
                    let of = p.style.as_deref();
                    f(of, None, &mut p.pc);
                    for i in &mut p.ins {
                        match i {
                            Ins::Text { style, pc, .. } => f(of, style.as_deref(), pc),
                            Ins::Tab { pc } | Ins::Field { pc, .. } | Ins::Note { pc, .. } => f(of, None, pc),
                            Ins::RubyStart(r) => f(of, r.style.as_deref(), &mut r.pc),
                            _ => {}
                        }
                    }
                }, &|_| false);
            }
        }
    }
    pub fn warn(&mut self, s: &str) {
        if !self.warnings.iter().any(|a| a == s) {
            self.warnings.push(s.to_string());
        }
    }
    /// The styles that give a list, their own or that of an ancestor. All at once: looking for each
    /// one among thousands, for each paragraph, would take minutes.
    pub fn styles_in_lists(&self) -> HashSet<String> {
        if self.styles.iter().all(|s| s.list.is_none_or(|l| l.0 == NO_LIST)) {
            return HashSet::new();
        }
        let by_id = self.by_id();
        let gives = |s: &&&Style| {
            let mut at = Some(**s);
            for _ in 0..40 {
                match at {
                    Some(x) if x.list.is_none() => at = x.parent.as_deref().and_then(|p| by_id.get(p)).copied(),
                    _ => break,
                }
            }
            at.and_then(|x| x.list).is_some_and(|l| l.0 != NO_LIST)
        };
        by_id.values().filter(gives).map(|s| s.id.clone()).collect()
    }
    pub fn style(&self, id: &str) -> Option<&Style> {
        self.styles.iter().find(|e| e.id == id)
    }
    /// The same for who asks many times.
    pub(super) fn by_id(&self) -> HashMap<&str, &Style> {
        self.styles.iter().rev().map(|s| (s.id.as_str(), s)).collect()
    }
    /// The outline level that each style gives, its own or that of an ancestor.
    pub fn outlines(&self) -> HashMap<String, u8> {
        if self.styles.iter().all(|s| s.pp.outline.is_none()) {
            return HashMap::new();
        }
        let by_id = self.by_id();
        let level = |s: &Style| {
            let mut at = Some(s);
            for _ in 0..=32 {
                match at {
                    Some(x) if x.pp.outline.is_none() => at = x.parent.as_deref().and_then(|p| by_id.get(p)).copied(),
                    _ => break,
                }
            }
            at?.pp.outline
        };
        by_id.values().filter_map(|s| Some((s.id.clone(), level(s).filter(|n| *n > 0)?))).collect()
    }
    /// The paragraphs as ODF can have their page breaks, that it only has between two of them.
    pub fn breaks_for_odf(&mut self) {
        // What says that it goes on in the same page, with another paper, begins the next one.
        for i in 1..self.sections.len() {
            let [a, b] = [i - 1, i].map(|k| &self.sections[k].page);
            let same = (a.width - b.width).abs() < 0.5 && (a.height - b.height).abs() < 0.5;
            self.sections[i].continuous &= same;
        }
        // In the pages that come next. A different first page only counts there if it is of this section.
        let seen = |c: &HeaderSet, was: &HeaderSet| c.normal != was.normal || c.even_pages != was.even_pages || c.first_line.is_some() && c.first_line != was.normal;
        let mut pages = (1..self.sections.len()).filter(|i| self.heads_change(*i)).map(|i| [i - 1, i].map(|k| &self.sections[k].page));
        if pages.any(|[was, p]| seen(&p.header, &was.header) || seen(&p.footer, &was.footer)) {
            self.warn(super::unsaid::OTHER_HEADS);
        }
        let mut ended = false;
        for (i, s) in self.sections.iter_mut().enumerate() {
            let mut starts = i == 0 || !s.continuous;
            let old = std::mem::take(&mut s.blocks);
            s.blocks.reserve(old.len());
            for mut b in old {
                if let Block::P(p) = &mut b {
                    p.marks_before_break();
                    let v = p.chunks();
                    // One that begins with a break where a page does: that page, or its first column, is left empty.
                    let blank = v[0].0.is_some() && (starts || ended || p.pp.page_break_before == Some(true));
                    ended = v.last().is_some_and(|c| c.2.is_some());
                    if blank {
                        let mut first = Paragraph { ins: vec![], before: None, mark: None, only_page: true, ..p.clone() };
                        // The number, if it has one, is of what is written.
                        if first.list.take().is_some() || first.counted.take().is_some() {
                            first.list = Some(ListRef { list: NO_LIST, instance: 0, level: 0, restart: None, unnumbered: true });
                        }
                        p.pp.page_break_before = None;
                        s.blocks.push(Block::P(first));
                    }
                }
                starts &= matches!(b, Block::Open(_) | Block::Close(_));
                if matches!(b, Block::T(_) | Block::Index(_)) {
                    ended = false;
                }
                s.blocks.push(b);
            }
        }
    }
    /// Whether section `i` goes on in the page of the one before, with other headers or footers. ODF only
    /// changes them with the page.
    pub fn heads_change(&self, i: usize) -> bool {
        let Some([a, s]) = i.checked_sub(1).and_then(|k| self.sections.get(k..=i)) else { return false };
        s.continuous && (s.page.header != a.page.header || s.page.footer != a.page.footer)
    }
    /// Text of all the body paragraphs, to check conversions.
    pub fn texts(&self) -> Vec<String> {
        let mut v = vec![];
        for (i, s) in self.sections.iter().enumerate() {
            texts(&s.blocks, &mut v);
            if self.breaks_at_end(i).1 {
                v.push(String::new());
            }
        }
        v
    }
    /// When section `i` ends in page breaks, and another page or nothing follows: in ODT each needs a
    /// paragraph after it. How many of the last ones are only a break, and take it before them; and whether
    /// one more paragraph is needed.
    pub fn breaks_at_end(&self, i: usize) -> (usize, bool) {
        /// Whether it ends in a break, and whether that is all that it has.
        fn ends(b: &Block) -> (bool, bool) {
            let Block::P(p) = b else { return (false, false) };
            let v = p.chunks();
            let ends = v.last().is_some_and(|c| c.2.is_some());
            (ends, ends && v.len() == 1 && v[0].0.is_none() && v[0].1.is_empty() && p.list.is_none())
        }
        let b = &self.sections[i].blocks;
        if self.sections.get(i + 1).is_some_and(|n| n.continuous) || super::named_sections::whole(b).is_some() {
            return (0, false);
        }
        let alone = b.iter().rev().take_while(|b| ends(b).1).count();
        match b[..b.len() - alone].last() {
            Some(x) if ends(x).0 => (0, true),
            None if alone > 0 => (0, true),
            _ => (alone, false),
        }
    }
    /// How many shapes the body has, and the text of all of them, to check conversions.
    pub fn shapes(&self) -> (usize, Vec<String>) {
        fn count(s: &crate::slides::model::Shape) -> usize {
            match &s.kind {
                crate::slides::model::Kind::Group(v) => v.iter().map(count).sum(),
                _ => 1,
            }
        }
        fn walk(b: &[Block], n: &mut usize, v: &mut Vec<String>) {
            for x in b {
                match x {
                    Block::P(p) => {
                        for i in &p.ins {
                            if let Ins::Figure(f) = i {
                                *n += count(&f.shape);
                                for (_, b) in &f.texts {
                                    texts(b, v);
                                    walk(b, n, v);
                                }
                            }
                        }
                    }
                    Block::T(t) => t.rows.iter().flat_map(|f| &f.cells).for_each(|c| walk(&c.blocks, n, v)),
                    Block::Index(x) => walk(&x.blocks, n, v),
                    Block::Open(_) | Block::Close(_) => {}
                }
            }
        }
        let (mut n, mut v) = (0, vec![]);
        self.sections.iter().for_each(|s| walk(&s.blocks, &mut n, &mut v));
        v.retain(|t| !t.is_empty());
        v.light_sort();
        (n, v)
    }
}
/// The paragraph breaks marked as deleted.
fn deleted_breaks(b: &[Block]) -> usize {
    let deleted = |p: &Paragraph| p.mark.as_ref().is_some_and(|m| m.kind == ChangeKind::Deleted);
    b.iter()
        .enumerate()
        .map(|(k, x)| match x {
            Block::P(p) => {
                let inside = p.ins.iter().map(|i| match i {
                    Ins::DeletedBreak(b) => !b.bare as usize + deleted_breaks(&b.between),
                    Ins::Note { body, .. } => deleted_breaks(body),
                    Ins::TextBox(b) => deleted_breaks(&b.blocks),
                    _ => 0,
                });
                inside.sum::<usize>() + (deleted(p) && matches!(b.get(k + 1), Some(Block::P(_)))) as usize
            }
            Block::T(t) => t.rows.iter().flat_map(|r| &r.cells).map(|c| deleted_breaks(&c.blocks)).sum(),
            Block::Index(x) => deleted_breaks(&x.blocks),
            Block::Open(_) | Block::Close(_) => 0,
        })
        .sum()
}
/// Every block, also those inside others. `free` is false for what is `alone` in its cell.
pub(super) fn each_block(b: &mut [Block], free: bool, f: &mut dyn FnMut(&mut Block, bool), alone: &dyn Fn(&Cell) -> bool) {
    for x in b {
        f(x, free);
        match x {
            Block::T(t) => {
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    let free = !alone(c);
                    each_block(&mut c.blocks, free, f, alone);
                }
            }
            Block::Index(x) => each_block(&mut x.blocks, true, f, alone),
            Block::P(p) => {
                for i in &mut p.ins {
                    match i {
                        Ins::Note { body, .. } => each_block(body, true, f, alone),
                        Ins::TextBox(b) => each_block(&mut b.blocks, true, f, alone),
                        Ins::Figure(b) => b.texts.iter_mut().for_each(|t| each_block(&mut t.1, true, f, alone)),
                        _ => {}
                    }
                }
            }
            Block::Open(_) | Block::Close(_) => {}
        }
    }
}
fn texts(b: &[Block], v: &mut Vec<String>) {
    for x in b {
        match x {
            Block::P(p) if p.only_page && p.ins.is_empty() => {}
            Block::P(p) => {
                for (_, ins, _) in p.chunks() {
                    // Those with a deleted break between them are several, joined or not.
                    let p = Paragraph { ins: ins.to_vec(), ..Default::default() };
                    match p.at_deleted_breaks() {
                        Some(ps) => texts(&ps, v),
                        None => v.push(p.text()),
                    }
                }
            }
            // The contents of a cell merged with the one above are not visible.
            Block::T(t) => t.rows.iter().flat_map(|f| &f.cells).filter(|c| c.vmerge != VMerge::Continue).for_each(|c| texts(&c.blocks, v)),
            Block::Index(x) => {
                texts(&x.title, v);
                texts(&x.blocks, v);
            }
            Block::Open(_) | Block::Close(_) => {}
        }
    }
}

/// ODF length (`2.5cm`, `12pt`, `0.5in`…) in points.
pub fn length(s: &str) -> Option<f32> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let v: f32 = s[..i].trim().parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    let k = match &s[i..] {
        "pt" | "" => 1.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "in" | "inch" => 72.,
        "pc" => 12.,
        "px" => 0.75,
        "twip" => 0.05,
        _ => return None,
    };
    Some((v * k).clamp(-1e6, 1e6))
}
/// Points written for ODF.
pub fn pt(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}pt", if s == "-0" { "0" } else { s })
}

/// By it LibreOffice measures the indents of a paragraph with borders to its text, as Word, and not to
/// the border, as ODF does and we write them.
pub const TO_THE_TEXT: &str = "InvertBorderSpacing";
/// Without it LibreOffice measures the letters for its printer, and the lines end elsewhere. It writes it
/// in all of its texts, and only one that asks for the printer says `disabled`: a rule that is false.
pub const NO_PRINTER: &str = "PrinterIndependentLayout";
/// Whether the grid of the page is that of its tables too (`Doc::grid_in_tables`).
pub const GRID_IN_TABLES: &str = "AdjustTableLineHeightsToGridHeight";
/// Settings of an ODT that change how it is laid out, with what LibreOffice gives them in a text
/// from Word and in one of its own.
#[rustfmt::skip]
pub const RULES: [(&str, bool, bool); 48] = [
    ("PropLineSpacingShrinksFirstLine", true, true),
    ("AddParaSpacingToTableCells", true, true),
    ("AddParaLineSpacingToTableCells", true, true),
    ("AddParaTableSpacingAtStart", true, true),
    ("AddExternalLeading", true, true),
    ("AlignTabStopPosition", true, true),
    ("CollapseEmptyCellPara", true, true),
    ("MathBaselineAlignment", true, true),
    ("ContinuousEndnotes", true, false),
    ("NoGapAfterNoteNumber", true, false),
    ("TableRowKeep", true, false),
    ("TabAtLeftIndentForParagraphsInList", true, false),
    ("HeaderSpacingBelowLastPara", true, false),
    ("MinRowHeightInclBorder", true, false),
    ("InvertBorderSpacing", true, false),
    ("TabOverSpacing", true, false),
    ("TreatSingleColumnBreakAsPageBreak", true, false),
    ("IgnoreTabsAndBlanksForLineCalculation", true, false),
    ("MsWordCompTrailingBlanks", true, false),
    ("MsWordCompGridMetrics", true, false),
    ("SurroundTextWrapSmall", true, false),
    ("UnbreakableNumberings", true, false),
    ("ApplyParagraphMarkFormatToNumbering", true, false),
    ("ApplyParagraphMarkFormatToEmptyLineAtEndOfParagraph", true, false),
    ("ClippedPictures", true, false),
    ("NoNumberingShowFollowBy", true, false),
    ("BackgroundParaOverDrawings", true, false),
    ("NoClippingWithWrapPolygon", true, false),
    ("FrameAutowidthWithMorePara", true, false),
    ("DisableOffPagePositioning", true, false),
    ("ConsiderTextWrapOnObjPos", true, false),
    ("AddVerticalFrameOffsets", true, false),
    ("EmptyDbFieldHidesPara", true, false),
    ("DoNotMirrorRtlDrawObjs", true, false),
    ("FootnoteInColumnToPageEnd", true, true),
    ("AutoFirstLineIndentDisregardLineSpace", true, true),
    ("TabOverflow", true, true),
    ("TabOverMargin", false, false),
    ("AddFrameOffsets", false, false),
    ("UseFormerLineSpacing", false, false),
    ("UseFormerObjectPositioning", false, false),
    ("UseFormerTextWrapping", false, false),
    ("IgnoreFirstLineIndentInNumbering", false, false),
    ("OutlineLevelYieldsNumbering", false, false),
    ("UseOldNumbering", false, false),
    ("DoNotCaptureDrawObjsOnPage", false, false),
    ("SmallCapsPercentage66", false, false),
    ("DoNotResetParaAttrsForNumFont", false, false),
];
/// The line above the footnotes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteLine {
    /// How long, from 0 to 1 of the width of the text.
    pub width: f32,
    /// In points; with zero there is no line.
    pub thickness: f32,
    pub color: u32,
    /// At the left (-1), in the middle or at the right (1).
    pub side: i8,
}
impl NoteLine {
    /// The thickest one, as a border of Word.
    pub const THICKEST: f32 = 12.;
    pub const NONE: NoteLine = NoteLine { width: 0.25, thickness: 0., color: 0, side: -1 };
    /// With what is left at each side, in points, of a text that wide.
    pub fn between(left: f32, right: f32, text: f32, thickness: f32, color: u32) -> NoteLine {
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
/// How notes are numbered: the Word name of the format and the first number.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteNumbers {
    pub format: String,
    pub start: u32,
    pub restart: NoteRestart,
    /// Only the footnotes have a choice.
    pub place: NotePlace,
    /// The signs before and after the number, at the start of the note.
    pub signs: [String; 2],
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteRestart {
    #[default]
    Never,
    /// Each section in Word, each chapter in ODF.
    Section,
    Page,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotePlace {
    #[default]
    Foot,
    Beneath,
    End,
}
impl NoteNumbers {
    pub fn usual() -> [NoteNumbers; 2] {
        ["decimal", "lowerRoman"].map(|f| NoteNumbers { format: f.into(), ..Default::default() })
    }
}
/// Until the document says how: an empty format.
impl Default for NoteNumbers {
    fn default() -> NoteNumbers {
        NoteNumbers { format: String::new(), start: 1, restart: NoteRestart::Never, place: NotePlace::Foot, signs: Default::default() }
    }
}
