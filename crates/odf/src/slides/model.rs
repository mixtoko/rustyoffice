//! What ODP and PPTX have in common: each format is read into this and written from this.
//!
//! Measurements in EMU (360000 per centimetre), angles in degrees clockwise and colours
//! already resolved (no themes). `None` means "inherited" from its master or style.

use super::ppt_kept::Own;
use super::language::Lang;

pub type Emu = i64;
pub const CM: f64 = 360_000.;
pub const PT: f64 = 12_700.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: u32,
    /// From 0 (transparent) to 1.
    pub alpha: f32,
    /// That of the text of ODF that says none, and depends on what is behind it: black or white.
    pub auto: bool,
}
impl Color {
    pub fn automatic(white: bool) -> Color {
        Color { rgb: if white { 0xFFFFFF } else { 0 }, alpha: 1., auto: true }
    }
    pub fn from_rgb(rgb: u32) -> Color {
        Color { rgb, alpha: 1., auto: false }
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
    /// Every other one is turned over, from side to side and from top to bottom.
    pub flip: [bool; 2],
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
    /// A radial one that spreads as a rectangle instead of as a circle.
    pub square: bool,
    /// Centre of a radial one, in fractions of the shape.
    pub center: (f32, f32),
    /// It does not turn with its shape: it goes by the box that the turned shape takes.
    pub stays: bool,
}

impl Gradient {
    /// The circles of ODF have half the diagonal of the box as radius wherever their centre is;
    /// those of OOXML get to the farthest corner. This goes from one to the other.
    pub fn circle_from_odf(&mut self, w: Emu, h: Emu) {
        let k = self.reach(w, h);
        if k > 1.001 {
            self.stops.iter_mut().for_each(|s| s.0 /= k);
        }
    }
    pub fn circle_to_odf(&self, w: Emu, h: Emu) -> Gradient {
        let k = self.reach(w, h);
        let mut g = self.clone();
        if k > 1.001 {
            g.stops.iter_mut().for_each(|s| s.0 *= k);
            // What is out of the circle has the colour of its edge.
            if g.stops.last().is_some_and(|s| s.0 > 1.) {
                let edge = g.at(1.);
                g.stops.retain(|s| s.0 < 1.);
                g.stops.push((1., edge));
            }
        }
        g
    }
    /// How many times longer the radius of a circle is in OOXML than in ODF.
    fn reach(&self, w: Emu, h: Emu) -> f32 {
        let (w, h) = (w as f64, h as f64);
        if !self.radial || self.square || w < 1. || h < 1. {
            return 1.;
        }
        let far = |c: f32, n: f64| n * (c.clamp(0., 1.) as f64).max(1. - c.clamp(0., 1.) as f64);
        (far(self.center.0, w).hypot(far(self.center.1, h)) / (w.hypot(h) / 2.)) as f32
    }
    /// One that turns and is mirrored with its shape, as it is seen on the page: as ODF says it.
    pub fn on_page(&self, b: &Rect) -> Gradient {
        if self.stays {
            return Gradient { stays: false, ..self.in_mirror(b) };
        }
        let (mut g, (w, h), (wide, high), (s, c)) = (self.clone(), (b.w as f32, b.h as f32), b.around(), (b.rot as f32).to_radians().sin_cos());
        g.angle = (mirrored(self.angle, b) + b.rot as f32).rem_euclid(360.);
        if self.radial && (b.rot != 0. || b.fh || b.fv) && wide > 0. && high > 0. {
            let side = |away: bool| if away { -1. } else { 1. };
            let (x, y) = ((self.center.0 - 0.5) * w * side(b.fh), (self.center.1 - 0.5) * h * side(b.fv));
            g.center = (0.5 + (x * c - y * s) / wide, 0.5 + (x * s + y * c) / high);
        }
        // A straight one goes from side to side of the box that the turned shape takes, which is longer.
        if !self.radial && b.rot != 0. {
            let long = |a: f32, w: f32, h: f32| (w * a.to_radians().cos()).abs() + (h * a.to_radians().sin()).abs();
            let k = long(self.angle, w, h) / long(g.angle, wide, high).max(1.);
            if k > 0. && k < 0.999 {
                g.stops.iter_mut().for_each(|s| s.0 = 0.5 + (s.0 - 0.5) * k);
                if let (Some(a), Some(z)) = (g.stops.first().copied(), g.stops.last().copied()) {
                    g.stops.insert(0, (0., a.1));
                    g.stops.push((1., z.1));
                }
            }
        }
        g
    }
    /// The other way round: what a shape has to have for this to be seen on the page.
    pub fn in_shape(&self, b: &Rect) -> Gradient {
        Gradient { stays: b.rot != 0., ..self.in_mirror(b) }
    }
    fn in_mirror(&self, b: &Rect) -> Gradient {
        let at = |v: f32, away: bool| if away { 1. - v } else { v };
        Gradient { angle: mirrored(self.angle, b).rem_euclid(360.), center: (at(self.center.0, b.fh), at(self.center.1, b.fv)), ..self.clone() }
    }
    /// How it runs, as OOXML says it: `rect` or `circle` and its centre.
    pub fn runs(&self) -> String {
        let at = |v: f32| (v.clamp(0., 1.) * 100_000.).round() as i64;
        format!("{} {} {}", if self.square { "rect" } else { "circle" }, at(self.center.0), at(self.center.1))
    }
    /// The colour at `t` of the way.
    fn at(&self, t: f32) -> Color {
        let Some(last) = self.stops.len().checked_sub(1) else { return Color::from_rgb(0) };
        let k = self.stops.iter().position(|p| p.0 >= t).unwrap_or(last);
        let (p, q) = (self.stops[k.saturating_sub(1)], self.stops[k]);
        let f = if q.0 > p.0 { ((t - p.0) / (q.0 - p.0)).clamp(0., 1.) } else { 1. };
        let mix = |n: u32| {
            let (x, y) = ((p.1.rgb >> n & 0xFF) as f32, (q.1.rgb >> n & 0xFF) as f32);
            ((x + (y - x) * f).round() as u32) << n
        };
        Color { rgb: mix(16) | mix(8) | mix(0), alpha: p.1.alpha + (q.1.alpha - p.1.alpha) * f, auto: false }
    }
    /// The part that falls on `part` of a straight one that goes across all of `all`.
    pub fn section(&self, all: &Rect, part: &Rect) -> Gradient {
        if self.radial || self.stops.len() < 2 {
            return self.clone();
        }
        let (s, c) = (self.angle as f64).to_radians().sin_cos();
        let length = |r: &Rect| (r.w as f64 * c).abs() + (r.h as f64 * s).abs();
        let (long, own) = (length(all), length(part));
        if long < 1. || own < 1. {
            return self.clone();
        }
        let middle = |r: &Rect| (r.x as f64 + r.w as f64 / 2., r.y as f64 + r.h as f64 / 2.);
        let (a, b) = (middle(all), middle(part));
        let from = (0.5 + ((b.0 - a.0) * c + (b.1 - a.1) * s) / long - own / long / 2.) as f32;
        let width = (own / long) as f32;
        let at = |t: f32| self.at(t);
        let mut stops = vec![(0., at(from))];
        stops.extend(self.stops.iter().map(|p| ((p.0 - from) / width, p.1)).filter(|p| p.0 > 0.001 && p.0 < 0.999));
        stops.push((1., at(from + width)));
        Gradient { stops, ..self.clone() }
    }
}

/// The direction of a gradient in a shape that is mirrored.
fn mirrored(angle: f32, b: &Rect) -> f32 {
    let a = if b.fh { 180. - angle } else { angle };
    if b.fv { -a } else { a }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DashStyle {
    #[default]
    Solid,
    Point,
    Dash,
    DashDot,
    LongDash,
    /// Dots three widths apart; those of `Point` are one apart.
    Dot,
    LongDashDot,
    LongDashDotDot,
    ShortDash,
    ShortDashDot,
    ShortDashDotDot,
    /// A dash and a gap of its own, in hundredths of the width of the line.
    Own(u16, u16),
}
/// Each kind of dash: its name in PPTX, how many dots go after the dash, and how long the dash and
/// the gaps are, in widths of the line.
pub const DASHES: [(DashStyle, &str, u32, f64, f64); 10] = [
    (DashStyle::Point, "sysDot", 0, 1., 1.),
    (DashStyle::Dot, "dot", 0, 1., 3.),
    (DashStyle::Dash, "dash", 0, 4., 3.),
    (DashStyle::DashDot, "dashDot", 1, 4., 3.),
    (DashStyle::LongDash, "lgDash", 0, 8., 3.),
    (DashStyle::LongDashDot, "lgDashDot", 1, 8., 3.),
    (DashStyle::LongDashDotDot, "lgDashDotDot", 2, 8., 3.),
    (DashStyle::ShortDash, "sysDash", 0, 3., 1.),
    (DashStyle::ShortDashDot, "sysDashDot", 1, 3., 1.),
    (DashStyle::ShortDashDotDot, "sysDashDotDot", 2, 3., 1.),
];

/// The nearest kind to a dash `long` widths of the line, `dots` dots after it and gaps of `gap`.
pub fn nearest_dash(dots: u32, long: f64, gap: f64) -> DashStyle {
    dash_called(ooxml::dash::nearest(dots, long, gap))
}
/// That of an `a:prstDash`.
pub fn dash_called(name: &str) -> DashStyle {
    DASHES.iter().find(|d| d.1 == name).map_or(DashStyle::Solid, |d| d.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArrowHead {
    Triangle,
    Arrow,
    Stealth,
    Oval,
    Diamond,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// `None`: no line.
    pub color: Option<Color>,
    pub width: Emu,
    pub dash: DashStyle,
    pub begin: Option<ArrowHead>,
    pub end: Option<ArrowHead>,
    /// How wide and how long each arrowhead is: -1 small, 0 medium, 1 large.
    pub heads: [[i8; 2]; 2],
    /// The ends of the line and the way its corners go, if said (`CAPS`, `JOINS`).
    pub cap: Option<u8>,
    pub join: Option<u8>,
    /// Two lines with a gap between them, all three as wide. In ODF, only around a cell.
    pub double: bool,
}
/// LibreOffice counts a thinner line as this one to size its arrowheads.
pub const MIN_HEADED: Emu = 25_200;
/// How many times as wide as the line each size of arrowhead is.
pub const TIMES: [Emu; 3] = [2, 3, 5];
/// Ends of a line, in PPTX and in ODF.
pub const CAPS: [(&str, &str); 3] = [("flat", "butt"), ("rnd", "round"), ("sq", "square")];
/// Corners of a line, with the same name in both.
pub const JOINS: [&str; 3] = ["round", "bevel", "miter"];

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
    /// What it takes on the page once turned.
    pub fn around(&self) -> (f32, f32) {
        let ((s, c), w, h) = ((self.rot as f32).to_radians().sin_cos(), self.w as f32, self.h as f32);
        ((w * c).abs() + (h * s).abs(), (w * s).abs() + (h * c).abs())
    }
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
    /// The part of its width and of its height where a point of its edge or of its inside is, before being turned.
    pub fn part_of(&self, p: (f64, f64)) -> Option<(f64, f64)> {
        let (cx, cy) = self.point(0.5, 0.5);
        let (s, co) = self.rot.to_radians().sin_cos();
        let (x, y) = ((p.0 - cx) * co + (p.1 - cy) * s, (p.1 - cy) * co - (p.0 - cx) * s);
        let part = |v: f64, l: Emu| Some(if l > 0 { v / l as f64 } else { 0. } + 0.5).filter(|v| (-0.02..=1.02).contains(v)).map(|v| v.clamp(0., 1.));
        Some((part(x, self.w)?, part(y, self.h)?))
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
    /// An equation on its own, for ODF: index into `Pres::formulas`.
    Formula(usize),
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
    /// Apart, as `area`: most of the shapes of a large drawing have none.
    pub text: Option<Box<Body>>,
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
    pub clip: Option<Box<super::media::Clip>>,
    /// A picture that is that of an embedded object: index into `Pres::objects`, and it.
    pub object: Option<(usize, std::sync::Arc<crate::objects::Object>)>,
    pub look: super::look::Look,
    /// What a click on it does in the show (`links`).
    pub click: Option<String>,
    /// Not shown, nor printed.
    pub hidden: bool,
    /// Where the text goes in an outline of its own: what is left on each side, from 0 to 1.
    pub area: Option<Box<[f64; 4]>>,
    /// Areas of a picture with a link.
    pub map: Option<Box<ooxml::image_map::ImageMap>>,
}
impl Shape {
    pub fn fresh(kind: Kind) -> Shape {
        Shape { name: String::new(), bbox: Rect::default(), kind, fill: None, line: None, text: None, placeholder: None, empty: false, description: None, id: None, link: None, extras: vec![], glue: vec![], clip: None, object: None, look: Default::default(), click: None, hidden: false, area: None, map: None }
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
    Shrink(f32, f32),
    /// The shape grows with the text.
    Shape,
}

/// The ways of writing down of `a:bodyPr` that say more than to turn the text.
pub const VERTICAL: [&str; 4] = ["eaVert", "wordArtVert", "wordArtVertRtl", "mongolianVert"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub paragraphs: Vec<Paragraph>,
    /// How what is typed later in a shape without words will be: a paragraph with nothing in it.
    pub waiting: Option<Box<Paragraph>>,
    pub anchor: Option<TextAnchor>,
    /// The text as a block goes in the middle, from side to side.
    pub centered: bool,
    /// The text stays level when its shape turns.
    pub upright: bool,
    /// Turned inside its shape, in degrees clockwise.
    pub turn: f64,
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
    /// Another way of being vertical, by its name in PPTX (`VERTICAL`): for ODF it is just that.
    pub way: Option<&'static str>,
    /// How many columns it is in, and the gap between them.
    pub columns: Option<(u32, Emu)>,
    /// The text is bent (fontwork, WordArt); then the shape's fill and line are the letters'.
    pub warp: Option<TextWarp>,
}

impl Body {
    /// Whether its lines are columns of upright letters, from right to left.
    pub fn in_columns(&self) -> bool {
        self.vertical && matches!(self.way, Some("eaVert" | "mongolianVert"))
    }
    /// Whether it says how to place what is typed later in a shape without text, and not only what
    /// every new shape does: in the middle, with the margins of PowerPoint or those of LibreOffice.
    pub fn places(&self) -> bool {
        let near = |m: [Emu; 4], usual: [Emu; 4]| m.iter().zip(usual).all(|(a, b)| (a - b).abs() < 2_000);
        matches!(self.anchor, Some(TextAnchor::Top | TextAnchor::Bottom))
            || self.margins.is_some_and(|m| !near(m, [91_440, 45_720, 91_440, 45_720]) && !near(m, [90_000, 45_000, 90_000, 45_000]))
            || self.columns.is_some_and(|c| c.0 > 1)
            || self.vertical
            || self.wrap == Some(false)
            || matches!(self.fitting, Some(Wrap::Shape | Wrap::Shrink(..)))
    }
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
    /// Only between lines, and only in ODF: the least height of each one, and what is added to its own.
    Least(f32),
    Added(f32),
}
impl Space {
    /// What it comes to for those that do not have the last two, which depend on the letters.
    pub fn plain(self, p: &Paragraph) -> Space {
        use ooxml::odf_lines::{tall, OdfLines};
        let tall = |c: &Char| tall(c.size.unwrap_or(18.), c.font.as_deref());
        let line = || p.runs.iter().filter_map(|r| if let Run::Text(_, c) | Run::Field(_, _, c) = r { Some(tall(c)) } else { None }).reduce(f32::max).unwrap_or_else(|| tall(&p.end));
        let own = match self {
            Space::Least(v) => OdfLines::Least(v),
            Space::Added(v) => OdfLines::Added(v),
            s => return s,
        };
        match own.closest(line()) {
            ("spcPts", v) => Space::Pt(v as f32 / 100.),
            (_, v) => Space::Pct(v as f32 / 100_000.),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bullet {
    Nothing,
    CharProps { c: String, font: Option<String>, color: Option<Color>, size: Option<BulletSize> },
    /// A picture, `height` tall or `size` times its usual size next to the letters.
    Image { middle: usize, height: Option<Emu>, size: Option<BulletSize> },
    /// OOXML `buAutoNum` type (`arabicPeriod`, `alphaLcParenR`...).
    Num { kind: String, start: u32, color: Option<Color>, size: Option<BulletSize> },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BulletSize {
    /// Of the letters it goes with.
    Part(f32),
    Points(f32),
}

/// Underline, with the name PPTX gives it (`UNDERLINES`), and its colour if it is not that of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Under {
    pub kind: Option<&'static str>,
    pub color: Option<u32>,
}
/// Kinds of underline: PPTX, and style, type and width in ODF.
pub const UNDERLINES: [(&str, &str, &str, &str); 17] = [
    ("sng", "solid", "single", "auto"),
    ("dbl", "solid", "double", "auto"),
    ("heavy", "solid", "single", "bold"),
    ("dotted", "dotted", "single", "auto"),
    ("dash", "dash", "single", "auto"),
    ("wavy", "wave", "single", "auto"),
    ("dottedHeavy", "dotted", "single", "bold"),
    ("dashHeavy", "dash", "single", "bold"),
    ("dashLong", "long-dash", "single", "auto"),
    ("dashLongHeavy", "long-dash", "single", "bold"),
    ("dotDash", "dot-dash", "single", "auto"),
    ("dotDashHeavy", "dot-dash", "single", "bold"),
    ("dotDotDash", "dot-dot-dash", "single", "auto"),
    ("dotDotDashHeavy", "dot-dot-dash", "single", "bold"),
    ("wavyHeavy", "wave", "single", "bold"),
    ("wavyDbl", "wave", "double", "auto"),
    // Also `skip-white-space`.
    ("words", "solid", "single", "auto"),
];
impl Under {
    pub const SIMPLE: Under = Under { kind: Some("sng"), color: None };
    /// Any other name is a simple one.
    pub fn named(s: &str) -> Option<&'static str> {
        (s != "none").then(|| UNDERLINES.iter().find(|u| u.0 == s).map_or("sng", |u| u.0))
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
    /// Only the outline of the letters is drawn, in their colour.
    pub outline: Option<bool>,
    pub shadow: Option<bool>,
    /// The fonts of Asian and of complex scripts, if they are not the main one.
    pub asian: Option<String>,
    pub complex: Option<String>,
    /// What only ODF says of them (`letters::from_odf`).
    pub more: Option<Box<str>>,
    /// And what only PowerPoint does.
    pub own: Own,
}
impl Char {
    /// Fills in what is missing from `o`.
    pub fn overlay(&mut self, o: &Char) {
        macro_rules! c {
            ($($k:ident),*) => {$( if self.$k.is_none() { self.$k = o.$k.clone(); } )*};
        }
        c!(font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, link, lang, outline, shadow, asian, complex, more, own);
    }
    /// Only what each of these letters says too: the others would inherit the rest.
    pub fn shared(mut self, runs: &[Run]) -> Char {
        for r in runs {
            let (Run::Text(_, c) | Run::Field(_, _, c) | Run::Break(c) | Run::Equation(_, c)) = r;
            macro_rules! c {
                ($($k:ident),*) => {$( if c.$k.is_none() { self.$k = None; } )*};
            }
            c!(font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, link, lang, outline, shadow, asian, complex, more, own);
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Number,
    /// How many slides there are.
    Count,
    /// Its format (`dates`).
    Date(u8),
    Hour(u8),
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
    Equation(Box<equations::Equation>, Char),
}
impl Run {
    pub fn letter(&self) -> &Char {
        let (Run::Text(_, c) | Run::Break(c) | Run::Field(_, _, c) | Run::Equation(_, c)) = self;
        c
    }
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
    pub margin_right: Option<Emu>,
    pub line_spacing: Option<Space>,
    pub before: Option<Space>,
    pub after: Option<Space>,
    /// Right to left (`rtl="1"`, ODF `style:writing-mode="rl-tb"`).
    pub rtl: Option<bool>,
    /// Where its tabs stop, from the edge of the text.
    pub tabs: Option<Vec<(Emu, TabKind)>>,
    /// How far the next one is, after those: if it is not as in the whole presentation.
    pub tab: Option<Emu>,
    /// Two letters for each one, or spaces: what fills it, and what a decimal one is aligned at. Only ODF has them.
    pub fills: Option<Box<str>>,
    pub runs: Vec<Run>,
    /// Font at the end of the paragraph (gives empty paragraphs their height).
    pub end: Char,
    /// What only PowerPoint says of it.
    pub own: Own,
}
impl Paragraph {
    pub fn text(&self) -> String {
        self.runs
            .iter()
            .map(|t| match t {
                Run::Text(s, _) | Run::Field(_, s, _) => std::borrow::Cow::Borrowed(s.as_str()),
                Run::Break(_) => "\n".into(),
                Run::Equation(e, _) => super::equations::said(e).into(),
            })
            .collect()
    }
    /// Fills in what is missing from `o` (without text).
    pub fn overlay(&mut self, o: &Paragraph) {
        macro_rules! c {
            ($($k:ident),*) => {$( if self.$k.is_none() { self.$k = o.$k.clone(); } )*};
        }
        c!(align, bullet, margin_left, indent, margin_right, line_spacing, before, after, rtl, tab, own);
        if self.tabs.is_none() {
            (self.tabs, self.fills) = (o.tabs.clone(), o.fills.clone());
        }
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
    /// What only PowerPoint says of it.
    pub own: Own,
}
impl Cell {
    /// Its hatch as it is, if it has one (`hatch::spec`).
    pub fn hatch(&self) -> Option<String> {
        if let Some(Fill::Trama(h)) = &self.fill { Some(super::hatch::spec(h)) } else { None }
    }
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
    /// How its theme calls its colours and its letters, and the fonts it gives to the headings and to the text.
    pub theme: Option<[String; 4]>,
    /// What only PowerPoint says of it.
    pub own: Own,
}
/// Longest name of a theme that is taken from a file.
pub const MAX_THEME_NAME: usize = 200;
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
    /// What it is in ODF (type, subtype, `reverse` and colour) when `name` is only the nearest one.
    pub smil: Option<[String; 4]>,
    pub dur_ms: Option<u32>,
    pub auto_ms: Option<u32>,
    /// A click does not go on to the next slide.
    pub no_click: bool,
    /// When each click came while the slide was recorded, in milliseconds.
    pub clicks: Vec<u32>,
    /// The sound the slide comes in with, among the media, and its name.
    pub sound: Option<(usize, String)>,
    /// It starts again until another one comes. ODF has no way to say it: a mark of ours.
    pub sound_loops: bool,
    /// The sound that there was stops. ODF does not say it either.
    pub sound_ends: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slide {
    pub master: usize,
    /// Its own size, when it is not that of the document (the pages of a drawing).
    pub size: Option<(Emu, Emu)>,
    pub name: Option<String>,
    /// The name is that of its title, for the fields that show it (`fields::name_by_title`).
    pub titled: bool,
    /// The name of the section that starts here.
    pub section: Option<String>,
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
    /// What only PowerPoint says of it.
    pub own: Own,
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

impl Medium {
    /// The pattern that a picture made here is of (`Zip::pattern`), with its colours, from its name.
    pub fn pattern(origin: &str) -> Option<(&'static str, u32, Option<u32>)> {
        let mut v = origin.strip_prefix('\0')?.strip_suffix(".png")?.split(' ');
        let prst = render::pattern::known(v.next()?)?;
        let rgb = |s: &str| u32::from_str_radix(s, 16).ok();
        let front = rgb(v.next()?)?;
        let behind = v.next()?;
        Some((prst, front, behind.strip_prefix("Some(").and_then(|s| s.strip_suffix(')')).and_then(rgb)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Pres {
    pub width: Emu,
    pub height: Emu,
    pub masters: Vec<Master>,
    pub slides: Vec<Slide>,
    pub media: Vec<Medium>,
    pub charts: Vec<ChartPart>,
    /// What the embedded objects have inside.
    pub objects: Vec<std::sync::Arc<crate::objects::Object>>,
    /// Title, author and the rest of what the document says of itself.
    pub about: crate::text::properties::Data,
    pub warnings: std::collections::BTreeSet<String>,
    /// Layers of a drawing that are not the standard ones with their usual settings.
    pub layers: Vec<Layer>,
    /// Margins of the pages, that only programs which print them look at: left, top, right and bottom.
    pub margins: [Emu; 4],
    pub guides: Vec<Guide>,
    /// How far a tab goes when nothing says where it stops.
    pub tab: Option<Emu>,
    /// The sections without slides, each one with the slide that it goes before.
    pub empty_sections: Vec<(usize, String)>,
    /// Scale of a drawing and unit of its dimension lines.
    pub scale: ooxml::drawing_scale::Scale,
    /// Number of the first slide, when it is not 1.
    pub first: Option<i64>,
    /// Slide show settings and custom shows.
    pub show: super::show::Show,
    /// Fonts the file carries.
    pub fonts: Vec<super::embedded::Font>,
    /// What there is to tell of the others it had. Apart from `warnings`: shapes that go to a text
    /// or a sheet leave the fonts behind.
    pub fonts_told: std::collections::BTreeSet<&'static str>,
    pub notes_master: Option<super::notes_master::NotesMaster>,
    /// Lines are as tall as the font shown, as in ODF, and not as PowerPoint makes those of a font that
    /// is not installed.
    pub font_lines: bool,
    /// Between two paragraphs there is the greatest of what one asks for below and the other above, and not
    /// both: so is ODF, unless its settings say otherwise.
    pub greatest_gap: bool,
    /// The objects of the equations that are on their own, for ODF.
    pub formulas: Vec<super::equations::Part>,
    /// The pictures of those equations, for PPTX.
    pub equations: super::equations::Pictures,
    /// It was an ODP or an ODG: its master pages are the ones it had.
    pub from_odf: bool,
    /// That of nearly all the text.
    pub lang: Option<Lang>,
    /// With what the next shape is painted.
    pub new_shapes: Option<super::new_shapes::NewShapes>,
    /// The styles of shapes that have a name.
    pub object_styles: Vec<super::object_styles::ObjectStyle>,
    /// What only PowerPoint says of it: in the document, in the settings of its show and in those of its window.
    pub own: [Own; 3],
}

/// A chart, already translated for the format it goes to.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartPart {
    /// The `c:chartSpace` part for PowerPoint, or the `content.xml` of the object for ODF.
    pub xml: String,
    /// The `styles.xml` of the object for ODF, if it has one.
    pub styles: String,
    /// Workbook with its data, which PowerPoint opens to edit them.
    pub book: Option<Vec<u8>>,
    /// What it is, if it is one of Office 2016.
    pub modern: Option<Box<crate::chart::ModernPart>>,
    /// The workbook outside the presentation that has its data; for ODF it is in the object, and this says that there is one.
    pub link: Option<String>,
    /// The part it was in a PPTX.
    pub from: Option<String>,
}

/// A fixed guide of the pages, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guide {
    pub vertical: bool,
    pub at: Emu,
    /// Only PowerPoint has it.
    pub color: Option<super::guides::Ink>,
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
    /// Its title and its description, which only LibreOffice Draw shows.
    pub says: [String; 2],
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
    /// Marks the shape, a picture, as that of an object.
    pub fn set_object(&mut self, f: &mut Shape, o: crate::objects::Object) {
        let same = self.objects.iter().position(|x| std::sync::Arc::ptr_eq(&x.data, &o.data));
        let k = same.unwrap_or_else(|| {
            self.objects.push(std::sync::Arc::new(o));
            self.objects.len() - 1
        });
        f.object = Some((k, self.objects[k].clone()));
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
        q!(p, n, align, bullet, margin_left, indent, margin_right, line_spacing, before, after);
        q!(p.end, n.end, font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, outline, shadow, asian, complex);
        for tr in &mut p.runs {
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l) | Run::Equation(_, l)) = tr;
            q!(l, n.end, font, size, bold, italic, underline, strike, caps, spacing, fill, color, base, outline, shadow, asian, complex);
        }
    }
}

/// What a shape says of its text to come, from its paragraph without words. A shape without text puts it in
/// the middle by itself: here the side is always said.
pub fn to_come(p: &Paragraph) -> Box<Paragraph> {
    Box::new(Paragraph { end: Char { lang: None, link: None, ..p.end.clone() }, align: p.align.or(Some(Align::Left)), ..p.clone() })
}

/// How a placeholder without text says that what is written in it will be: as a paragraph without words.
pub fn waiting_letters(f: &Shape) -> Option<Paragraph> {
    let t = f.text.as_ref().filter(|_| f.empty && f.placeholder.is_some())?;
    let [p] = t.paragraphs.as_slice() else { return None };
    let p = Paragraph { end: Char { lang: None, link: None, ..p.end.clone() }, ..p.clone() };
    (p.runs.is_empty() && p != Paragraph::default()).then_some(p)
}

/// In ODF a link looks as the text around it, and in PPTX as the theme says: it has to say how it is.
pub fn links_as_text(f: &mut Shape, master_def: &Master) {
    let class = f.placeholder.map(|m| m.class);
    for p in f.text.iter_mut().flat_map(|t| &mut t.paragraphs) {
        let n = match class {
            Some(Class::Title | Class::CenteredTitle) => &master_def.title,
            Some(Class::Subtitle) => &master_def.subtitle,
            Some(Class::Body | Class::Object) => master_def.body.get(p.level as usize).unwrap_or(&master_def.other),
            _ => &master_def.other,
        };
        for r in &mut p.runs {
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l) | Run::Equation(_, l)) = r;
            if l.link.is_some() {
                l.color = l.color.or(n.end.color);
                l.underline = l.underline.or(n.end.underline).or(Some(Under::default()));
            }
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
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l) | Run::Equation(_, l)) = tr;
            l.overlay(&n.end);
        }
    }
}
/// A PDF can have hundreds of thousands of shapes: what few of them use goes apart.
#[test]
#[cfg(target_pointer_width = "64")]
fn a_shape_takes_little() {
    assert!(size_of::<Shape>() <= 640, "{}", size_of::<Shape>());
}
