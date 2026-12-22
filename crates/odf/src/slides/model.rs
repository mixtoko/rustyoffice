//! What ODP and PPTX have in common: each format is read into this and written from this.
//!
//! Measurements in EMU (360000 per centimetre), angles in degrees clockwise and colours
//! already resolved (no themes). `None` means "inherited" from its master or style.

use super::language::Lang;

pub type Emu = i64;
pub const CM: f64 = 360_000.;
pub const PT: f64 = 12_700.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: u32,
    /// From 0 (transparent) to 1.
    pub alpha: f32,
}
impl Color {
    pub fn from_rgb(rgb: u32) -> Color {
        Color { rgb, alpha: 1. }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Nothing,
    Solid(Color),
    Gradient(Gradient),
    /// Stretched, or as `tile` says; `alpha` is how much of it is seen.
    Image { middle: usize, tile: Option<Tile>, alpha: f32 },
    Trama(Hatch),
}

/// How a picture is repeated inside a shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    /// Of each one, if it is known.
    pub size: Option<[Emu; 2]>,
    /// That of the picture itself.
    pub own: Option<[Emu; 2]>,
    /// The place it starts from, by rows: 0 top left, 4 the centre, 8 bottom right.
    pub corner: u8,
    pub offset: [Emu; 2],
    /// Only one, without repeating it.
    pub once: bool,
}

/// Lines of `color` over `background` (none: see-through), `angle` degrees counterclockwise from
/// horizontal, `distance` apart; `lines` 1 single, 2 crossed, 3 crossed with a diagonal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hatch {
    pub color: Color,
    pub background: Option<Color>,
    pub angle: f32,
    pub distance: Emu,
    pub lines: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// Position from 0 to 1 and colour.
    pub stops: Vec<(f32, Color)>,
    /// Direction it advances, as in OOXML: 0 from left to right, 90 from top to bottom.
    pub angle: f32,
    pub radial: bool,
    /// Centre of a radial one, in fractions of the shape.
    pub center: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DashStyle {
    Solid,
    Point,
    Dash,
    DashDot,
    LongDash,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArrowHead {
    Triangle,
    Arrow,
    Stealth,
    Oval,
    Diamond,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// `None`: no line.
    pub color: Option<Color>,
    pub width: Emu,
    pub dash: DashStyle,
    pub begin: Option<ArrowHead>,
    pub end: Option<ArrowHead>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: Emu,
    pub y: Emu,
    pub w: Emu,
    pub h: Emu,
    pub rot: f64,
    pub fh: bool,
    pub fv: bool,
}
impl Rect {
    /// Point of the unrotated box, in fractions of its width and height.
    fn point(&self, fx: f64, fy: f64) -> (f64, f64) {
        (self.x as f64 + self.w as f64 * fx, self.y as f64 + self.h as f64 * fy)
    }
    /// Start and end of a line or connector: opposite corners according to the flips, already rotated.
    pub fn ends(&self) -> ((f64, f64), (f64, f64)) {
        let (mut a, mut b) = (self.point(0., 0.), self.point(1., 1.));
        if self.fh {
            std::mem::swap(&mut a.0, &mut b.0);
        }
        if self.fv {
            std::mem::swap(&mut a.1, &mut b.1);
        }
        if self.rot.abs() > 0.01 {
            let (cx, cy) = self.point(0.5, 0.5);
            let (s, co) = self.rot.to_radians().sin_cos();
            let g = |p: (f64, f64)| (cx + (p.0 - cx) * co - (p.1 - cy) * s, cy + (p.0 - cx) * s + (p.1 - cy) * co);
            (a, b) = (g(a), g(b));
        }
        (a, b)
    }
    /// Connection point `idx` with the OOXML convention for a rectangle: 0 top, 1 left,
    /// 2 bottom, 3 right (middle of the side). With rotation, the point rotates with the shape.
    pub fn connection(&self, idx: u32) -> Option<(f64, f64)> {
        let (fx, fy) = match idx {
            0 => (0.5, 0.),
            1 => (0., 0.5),
            2 => (0.5, 1.),
            3 => (1., 0.5),
            _ => return None,
        };
        let p = self.point(fx, fy);
        if self.rot.abs() <= 0.01 {
            return Some(p);
        }
        let (cx, cy) = self.point(0.5, 0.5);
        let (s, co) = self.rot.to_radians().sin_cos();
        Some((cx + (p.0 - cx) * co - (p.1 - cy) * s, cy + (p.0 - cx) * s + (p.1 - cy) * co))
    }
}

/// Which shapes each end of a connector is glued to: shape id and connection point (OOXML
/// convention, see `Rect::connection`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Link {
    pub begin: Option<(u32, u32)>,
    pub end: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    M(f64, f64),
    L(f64, f64),
    C([f64; 6]),
    Q([f64; 4]),
    Z,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub w: f64,
    pub h: f64,
    pub cmds: Vec<Cmd>,
    pub fill: bool,
    pub line: bool,
    /// Lighter (above 0) or darker (below) than the fill of the shape.
    pub shade: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// OOXML preset shape (`rect`, `ellipse`, `star5`...) with its adjust values.
    Geom { prst: String, aj: Vec<(String, i64)> },
    Custom(Vec<Path>),
    /// Crop as fractions of each side: left, top, right, bottom.
    Image { middle: usize, clip: [f64; 4] },
    Table(Table),
    /// Index into `Pres::charts`.
    Chart(usize),
    Group(Vec<Shape>),
    /// `line`, `straightConnector1`, `bentConnector3`, `curvedConnector3`.
    Connector(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Title,
    CenteredTitle,
    Subtitle,
    Body,
    Object,
    Notes,
    Date,
    Footer,
    Number,
    Header,
    SlideImage,
    Image,
    Chart,
    Table,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bookmark {
    pub class: Class,
    pub idx: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub name: String,
    pub bbox: Rect,
    pub kind: Kind,
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub text: Option<Body>,
    pub placeholder: Option<Bookmark>,
    /// Placeholder without content of its own: shows the master's prompt text.
    pub empty: bool,
    pub description: Option<String>,
    /// Identifier of the shape on its slide, only if something can name it (a connector).
    pub id: Option<u32>,
    /// Shapes a connector is glued to.
    pub link: Option<Link>,
    /// ODF-only attributes carried through PPTX (`extras::KEYS`).
    pub extras: Vec<(String, String)>,
    /// Own glue points: identifier and place, from 0 to 1 of the box as it is seen.
    pub glue: Vec<(u32, f64, f64)>,
    /// A picture that is the poster frame of a video or sound.
    pub clip: Option<super::media::Clip>,
    pub look: super::look::Look,
    /// What a click on it does in the show (`links`).
    pub click: Option<String>,
}
impl Shape {
    pub fn fresh(kind: Kind) -> Shape {
        Shape { name: String::new(), bbox: Rect::default(), kind, fill: None, line: None, text: None, placeholder: None, empty: false, description: None, id: None, link: None, extras: vec![], glue: vec![], clip: None, look: Default::default(), click: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextAnchor {
    Top,
    Medium,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrap {
    Nothing,
    /// Font shrunk to fit (scale from 0 to 1, or 1 if unknown).
    Shrink(f32),
    /// The shape grows with the text.
    Shape,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub paragraphs: Vec<Paragraph>,
    pub anchor: Option<TextAnchor>,
    /// Left, top, right, bottom.
    pub margins: Option<[Emu; 4]>,
    pub fitting: Option<Wrap>,
    /// It says itself that the text is not made smaller to fit, whatever its master does.
    pub never_shrinks: bool,
    pub wrap: Option<bool>,
    /// Text rotated 90 degrees.
    pub vertical: bool,
    /// Vertical and read upwards (`vert270`).
    pub upwards: bool,
    /// How many columns it is in, and the gap between them.
    pub columns: Option<(u32, Emu)>,
    /// The text is bent (fontwork, WordArt); then the shape's fill and line are the letters'.
    pub warp: Option<TextWarp>,
}

/// Text bent along an OOXML text warp preset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextWarp {
    /// `textArchUp`, `textWave1`...
    pub preset: String,
    /// Adjust values in OOXML units, by name.
    pub adj: Vec<(String, i64)>,
    /// The ODF type, when it has no preset of its own (LibreOffice's arch left), kept as it was.
    pub odf_type: Option<String>,
    /// ODF `draw:text-path-mode` and `draw:text-path-scale`, as they were.
    pub mode: Option<String>,
    pub scale: Option<String>,
    pub same_heights: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
    Just,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Space {
    /// 1 = single.
    Pct(f32),
    Pt(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bullet {
    Nothing,
    CharProps { c: String, font: Option<String>, color: Option<Color>, size: Option<f32> },
    /// A picture, `height` tall or `size` times its usual size next to the letters.
    Image { middle: usize, height: Option<Emu>, size: Option<f32> },
    /// OOXML `buAutoNum` type (`arabicPeriod`, `alphaLcParenR`...).
    Num { kind: String, start: u32 },
}

/// Underline, with the name PPTX gives it (`UNDERLINES`), and its colour if it is not that of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Under {
    pub kind: Option<&'static str>,
    pub color: Option<u32>,
}
/// Kinds of underline: PPTX, and style, type and width in ODF.
pub const UNDERLINES: [(&str, &str, &str, &str); 6] = [
    ("sng", "solid", "single", "auto"),
    ("dbl", "solid", "double", "auto"),
    ("heavy", "solid", "single", "bold"),
    ("dotted", "dotted", "single", "auto"),
    ("dash", "dash", "single", "auto"),
    ("wavy", "wave", "single", "auto"),
];
impl Under {
    pub const SIMPLE: Under = Under { kind: Some("sng"), color: None };
    /// The closest of the kinds there are.
    pub fn named(s: &str) -> Option<&'static str> {
        Some(match s {
            "none" => return None,
            "dbl" | "wavyDbl" => "dbl",
            "heavy" => "heavy",
            "dotted" | "dottedHeavy" => "dotted",
            s if s.starts_with("dash") || s.starts_with("dot") => "dash",
            s if s.starts_with("wavy") => "wavy",
            _ => "sng",
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Char {
    pub font: Option<String>,
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<Under>,
    /// 0 none, 1 single, 2 double.
    pub strike: Option<u8>,
    /// 0 as written, 1 capitals, 2 small capitals.
    pub caps: Option<u8>,
    /// Points after each letter.
    pub spacing: Option<f32>,
    /// Colour behind the letters.
    pub fill: Option<u32>,
    pub color: Option<Color>,
    /// Vertical offset in percent (positive, superscript).
    pub base: Option<i32>,
    pub link: Option<String>,
    /// Only when it is not that of the presentation, once read.
    pub lang: Option<Lang>,
}
impl Char {
    /// Fills in what is missing from `o`.
    pub fn overlay(&mut self, o: &Char) {
        macro_rules! c {
            ($($k:ident),*) => {$( if self.$k.is_none() { self.$k = o.$k.clone(); } )*};
        }
        c!(font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, link, lang);
    }
    /// Only what each of these letters says too: the others would inherit the rest.
    pub fn shared(mut self, runs: &[Run]) -> Char {
        for r in runs {
            let (Run::Text(_, c) | Run::Field(_, _, c) | Run::Break(c)) = r;
            macro_rules! c {
                ($($k:ident),*) => {$( if c.$k.is_none() { self.$k = None; } )*};
            }
            c!(font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, link, lang);
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Number,
    /// How many slides there are.
    Count,
    Date,
    Hour,
    /// The name of the slide.
    PageName,
    /// The name of the file: which part of it, in `FILE_PARTS`.
    File(usize),
    Author,
}
/// Kinds of file name: the type of the field in PPTX (LibreOffice's) and `text:display` in ODF.
pub const FILE_PARTS: [(&str, &str); 4] = [("file", "full"), ("file1", "path"), ("file2", "name"), ("file3", "name-and-extension")];

#[derive(Clone, Debug, PartialEq)]
pub enum Run {
    Text(String, Char),
    Break(Char),
    Field(Field, String, Char),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paragraph {
    /// From 0 to 8.
    pub level: u8,
    pub align: Option<Align>,
    pub bullet: Option<Bullet>,
    pub margin_left: Option<Emu>,
    /// First-line indent (negative to hang the bullet).
    pub indent: Option<Emu>,
    pub line_spacing: Option<Space>,
    pub before: Option<Space>,
    pub after: Option<Space>,
    /// Right to left (`rtl="1"`, ODF `style:writing-mode="rl-tb"`).
    pub rtl: Option<bool>,
    /// Where its tabs stop, from the edge of the text.
    pub tabs: Option<Vec<(Emu, TabKind)>>,
    pub runs: Vec<Run>,
    /// Font at the end of the paragraph (gives empty paragraphs their height).
    pub end: Char,
}
impl Paragraph {
    pub fn text(&self) -> String {
        self.runs
            .iter()
            .map(|t| match t {
                Run::Text(s, _) | Run::Field(_, s, _) => s.as_str(),
                Run::Break(_) => "\n",
            })
            .collect()
    }
    /// Fills in what is missing from `o` (without text).
    pub fn overlay(&mut self, o: &Paragraph) {
        macro_rules! c {
            ($($k:ident),*) => {$( if self.$k.is_none() { self.$k = o.$k.clone(); } )*};
        }
        c!(align, bullet, margin_left, indent, line_spacing, before, after, rtl, tabs);
        self.end.overlay(&o.end);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub body: Body,
    pub fill: Option<Fill>,
    /// Left, right, top, bottom.
    pub borders: [Option<Line>; 4],
    pub cols: u32,
    pub rows: u32,
    /// Covered by another merged cell.
    pub covered: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub cols: Vec<Emu>,
    pub rows: Vec<(Emu, Vec<Cell>)>,
    /// Id of its PowerPoint style, and which of its parts are used (`table_style::FLAGS`).
    pub style: Option<String>,
    pub parts: [bool; 6],
}

/// Format of one text level of a master: paragraph without text and its font in `end`.
pub type Level = Paragraph;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Master {
    pub name: String,
    pub background: Option<Fill>,
    /// Includes the placeholders (title, body, footer...) with their positions.
    pub shapes: Vec<Shape>,
    pub title: Level,
    pub subtitle: Level,
    /// Nine levels.
    pub body: Vec<Level>,
    pub other: Level,
    /// Colours of its theme, in the order of the files (`THEME`).
    pub colors: Option<[u32; 12]>,
}
/// Names of the colours of a theme in PPTX and in ODF, and what they are if nobody says.
pub const THEME: [(&str, &str, u32); 12] = [
    ("dk1", "dark1", 0x000000),
    ("lt1", "light1", 0xFFFFFF),
    ("dk2", "dark2", 0x44546A),
    ("lt2", "light2", 0xE7E6E6),
    ("accent1", "accent1", 0x4472C4),
    ("accent2", "accent2", 0xED7D31),
    ("accent3", "accent3", 0xA5A5A5),
    ("accent4", "accent4", 0xFFC000),
    ("accent5", "accent5", 0x5B9BD5),
    ("accent6", "accent6", 0x70AD47),
    ("hlink", "hyperlink", 0x0563C1),
    ("folHlink", "followed-hyperlink", 0x954F72),
];

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Transition {
    /// Name of the OOXML element: `fade`, `push`, `wipe`, `cover`...
    pub name: String,
    /// Attributes of that element (`dir`, `orient`...).
    pub attrs: Vec<(String, String)>,
    pub dur_ms: Option<u32>,
    pub auto_ms: Option<u32>,
    /// The sound the slide comes in with, among the media, and its name.
    pub sound: Option<(usize, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slide {
    pub master: usize,
    /// Its own size, when it is not that of the document (the pages of a drawing).
    pub size: Option<(Emu, Emu)>,
    pub name: Option<String>,
    pub background: Option<Fill>,
    pub shapes: Vec<Shape>,
    pub notes: Vec<Paragraph>,
    pub hidden: bool,
    /// Whether the master's shapes are shown.
    pub show_master_shapes: bool,
    pub transition: Option<Transition>,
    /// Object animations: the main sequence and then the ones of the triggers.
    pub animations: Vec<super::animations::Anim>,
    pub comments: Vec<super::comments::Comment>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Medium {
    /// Path inside the source file.
    pub origin: String,
    /// Lower-case extension (`png`, `jpeg`...).
    pub ext: String,
    /// The name of a sound, which is seen when it is chosen.
    pub name: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Pres {
    pub width: Emu,
    pub height: Emu,
    pub masters: Vec<Master>,
    pub slides: Vec<Slide>,
    pub media: Vec<Medium>,
    pub charts: Vec<ChartPart>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub warnings: std::collections::BTreeSet<String>,
    /// Layers of a drawing that are not the standard ones with their usual settings.
    pub layers: Vec<Layer>,
    pub guides: Vec<Guide>,
    /// Scale of a drawing and unit of its dimension lines.
    pub scale: ooxml::drawing_scale::Scale,
    /// Number of the first slide, when it is not 1.
    pub first: Option<i64>,
    /// Slide show settings and custom shows.
    pub show: super::show::Show,
    /// Fonts the file carries.
    pub fonts: Vec<super::embedded::Font>,
    pub notes_master: Option<super::notes_master::NotesMaster>,
    /// That of nearly all the text.
    pub lang: Option<Lang>,
}

/// A chart, already translated for the format it goes to.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartPart {
    /// The `c:chartSpace` part for PowerPoint, or the `content.xml` of the object for ODF.
    pub xml: String,
    /// Workbook with its data, which PowerPoint opens to edit them.
    pub book: Option<Vec<u8>>,
}

/// A fixed guide of the pages, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guide {
    pub vertical: bool,
    pub at: Emu,
}

/// How the text goes at a tab stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Left,
    Center,
    Right,
    Decimal,
}
/// Most tab stops of a paragraph.
pub const MAX_TABS: usize = 64;

/// A drawing layer: whether its shapes are shown, printed and can be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub printable: bool,
    pub locked: bool,
}
impl Pres {
    /// Index of the media item, without repeating it.
    pub fn middle(&mut self, origin: &str) -> usize {
        if let Some(i) = self.media.iter().position(|m| m.origin == origin) {
            return i;
        }
        let ext = origin.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).filter(|e| e.len() <= 5 && !e.contains('/')).unwrap_or_else(|| "png".into());
        let ext = if ext == "jpg" { "jpeg".into() } else { ext };
        self.media.push(Medium { origin: origin.into(), ext, name: None });
        self.media.len() - 1
    }
    /// A sound of an effect or a transition.
    pub fn sound(&mut self, origin: &str, name: &str) -> usize {
        let k = self.middle(origin);
        self.media[k].name.get_or_insert_with(|| name.to_string());
        k
    }
}

/// Removes from a placeholder what its master already says.
pub fn shrink(f: &mut Shape, master_def: &Master) {
    let Some(m) = f.placeholder else { return };
    let Some(t) = &mut f.text else { return };
    for p in &mut t.paragraphs {
        let n = match m.class {
            Class::Title | Class::CenteredTitle => &master_def.title,
            Class::Subtitle => &master_def.subtitle,
            Class::Body | Class::Object => master_def.body.get(p.level as usize).unwrap_or(&master_def.other),
            _ => continue,
        };
        macro_rules! q {
            ($o:expr, $b:expr, $($k:ident),*) => {$( if $o.$k.is_some() && $o.$k == $b.$k { $o.$k = None; } )*};
        }
        q!(p, n, align, bullet, margin_left, indent, line_spacing, before, after);
        q!(p.end, n.end, font, size, bold, italic, underline, strike, caps, spacing, fill, color, base);
        for tr in &mut p.runs {
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l)) = tr;
            q!(l, n.end, font, size, bold, italic, underline, strike, caps, spacing, fill, color, base);
        }
    }
}

/// The opposite of `shrink`: puts into a placeholder what it inherited from its master, to write it
/// as an ordinary shape (a drawing has no placeholders).
pub fn expand(f: &mut Shape, master_def: &Master) {
    let Some(m) = f.placeholder else { return };
    let Some(t) = &mut f.text else { return };
    for p in &mut t.paragraphs {
        let n = match m.class {
            Class::Title | Class::CenteredTitle => &master_def.title,
            Class::Subtitle => &master_def.subtitle,
            Class::Body | Class::Object => master_def.body.get(p.level as usize).unwrap_or(&master_def.other),
            _ => &master_def.other,
        };
        p.overlay(n);
        for tr in &mut p.runs {
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l)) = tr;
            l.overlay(&n.end);
        }
    }
}
