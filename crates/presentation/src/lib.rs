//! PowerPoint presentations: each slide is drawn as a page.
pub(crate) use ooxml::{in_text_language, text_language};
mod along;
pub mod anim;
pub mod animation;
mod arrowheads;
pub mod animation_pane;
pub mod blend;
pub mod boolean;
pub mod curve;
pub mod designs;
pub mod edit;
mod embedded;
use ooxml::text_edit;
pub use ooxml::text_edit::Spacing;
mod hatch;
pub mod fontwork;
mod layers;
pub mod redact;
mod measure;
mod link;
mod zoom;
pub mod loose;
pub mod morph;
use ooxml::light_sort::LightSort as _;
pub use link::{ClickAction, JUMPS};
mod look;
pub use look::{sample, FillLook, Gradient, LineLook, Spread, Stops, MAX_STOPS};
mod dates;
mod effects;
pub mod equation;
mod shadow;
pub use shadow::{Look, Shadow, Shine};
pub use layers::LayerState;
pub mod template;
mod table;
mod text;
mod names;
mod notes;
mod notes_page;
pub use notes_page::{Edges, NotesPage};
pub use notes::{NoteLine, NoteList, NoteLook, Notes};
pub use names::TOKENS;
pub mod transition;

use render::figure::GradientStop;
use render::geometry::{self, GeomPath};
use render::tiles::{tiles, tiles_in_step};
use render::{Color, Figure, Fonts, Command, Dash, LineCap, LineJoin, Paint, Stroke};
use layout::{PageLink, Page, PageText};
use ooxml::theme::{mix, Theme};
use ooxml::xml::Node;
use ooxml::{Error, Package, Relationships};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use text::Inheritance;

const EMU: f32 = 12_700.;
const MAX_DEPTH: usize = 20;
/// Across all slides.
const MAX_SHAPES: usize = 200_000;
const MAX_CHARS: usize = 4_000_000;
const MAX_IMAGES: usize = 1 << 30;

pub struct Presentation {
    pub pages: Vec<Page>,
    /// Those that are not shown in the slideshow.
    pub hidden_items: Vec<bool>,
    /// Where each section begins, and its name.
    pub sections: Vec<(usize, String)>,
    /// The scale of a drawing.
    pub scale: ooxml::drawing_scale::Scale,
    /// The margins of its pages, in points: left, top, right and bottom.
    pub margins: [f32; 4],
    pub notes: Vec<Notes>,
    /// How the pages with notes are printed.
    pub notes_page: NotesPage,
    pub comments: Vec<Arc<Vec<edit::Comment>>>,
    pub warnings: Vec<String>,
    /// How each slide comes in during the slideshow.
    pub transitions: Vec<transition::Transition>,
    /// Milliseconds after which each one goes on by itself, if it does.
    pub advances: Vec<Option<u32>>,
    /// The slides with placeholders that nobody has filled: what they say, and what may be over them.
    pub unfilled: Vec<(usize, Vec<ShapeView>)>,
    /// The slides with video or sound, and theirs.
    pub clips: Vec<(usize, Vec<edit::MediaClip>)>,
    pub says: Says,
}
/// What the slides that were drawn say of the presentation, and is not in them: with another number of
/// slides, in another order or with another name they are no longer what they were.
#[derive(Clone, Copy, Debug, Default)]
pub struct Says {
    /// How many slides there are.
    pub total: bool,
    /// Which one each is.
    pub number: bool,
    /// The name of the file or its author.
    pub names: bool,
    /// What each one is called.
    pub title: bool,
}

/// Top-level shape of a slide, as it was drawn. Only when editing.
#[derive(Clone, Debug, Default)]
pub struct ShapeView {
    /// Element of the slide tree.
    pub id: u32,
    pub bbox: [f32; 4],
    pub rotation: f32,
    /// Its orders within the page.
    pub commands: (usize, usize),
    /// Placeholder type, if it is one.
    pub placeholder: Option<String>,
    /// Line or connector: grabbed by its ends.
    pub line: bool,
    pub group: bool,
    /// Flipped horizontally and vertically: for a line, which corner is its start.
    pub flip: (bool, bool),
    pub text: Option<TextView>,
    /// Sample text of an empty placeholder, which is not saved.
    pub track: Vec<Command>,
    /// A table's cells, each with its own text.
    pub cells: Vec<CellView>,
    /// Preset of an elbow or curved connector, whose path is not the straight line between its ends.
    pub connector_preset: Option<String>,
    /// Each paragraph of its text: (position in the text, its orders, its box), for showing the
    /// text paragraph by paragraph.
    pub paragraphs: Vec<(u32, (usize, usize), [f32; 4])>,
    /// Shadow, corners, transparency and crop.
    pub look: Look,
    /// Its own glue points, from 0 to 1 of its box without flips.
    pub glue: Vec<(f32, f32)>,
    /// What of it is protected.
    pub lock: edit::Lock,
    /// Its text is bent (fontwork): preset and adjust values.
    pub fontwork: Option<fontwork::Warp>,
    /// Its text is stretched to fill it, as LibreOffice does.
    pub stretched: bool,
    /// Its outline is a preset with adjust handles: preset and the values the file says.
    pub adjust: Option<Box<fontwork::Warp>>,
    /// How it says its length, if it is a dimension line.
    pub measure: Option<ooxml::drawing_scale::MeasureLook>,
    /// The group it is in, when the shapes of all of them were asked for.
    pub within: Option<u32>,
    /// A chart, a table or an object: all of its box is its own, whatever it draws.
    pub framed: bool,
}
impl ShapeView {
    /// How much its text is turned, about the centre of its box.
    pub fn text_rotation(&self) -> f32 {
        if self.text.as_ref().is_some_and(|t| t.upright) { 0. } else { self.rotation }
    }
}
/// Whether an object says that it keeps its proportions.
fn keeps_ratio(s: &Node) -> bool {
    s.children.first().is_some_and(|n| n.children.iter().flat_map(|c| &c.children).any(|l| is_true(l.attr("noChangeAspect"))))
}
/// A table cell as drawn, for writing in it.
#[derive(Clone, Debug, Default)]
pub struct CellView {
    pub row: usize,
    pub col: usize,
    /// How many it takes.
    pub rows: usize,
    pub cols: usize,
    pub bbox: [f32; 4],
    pub text: TextView,
    /// The colour it is filled with, if it is only one, also when it is that of the style.
    pub fill: Option<u32>,
}
/// Text of a shape: where each run ended up, for the cursor.
#[derive(Clone, Debug, Default)]
pub struct TextView {
    /// `txBody` of the tree, or zero if the shape has no text yet.
    pub body: u32,
    pub bbox: [f32; 4],
    pub checkpoints: Vec<Checkpoint>,
    pub paragraphs: Vec<ParaInfo>,
    pub frame: TextFrame,
    /// What the text takes with its margins, and the part of its size it is drawn at.
    pub height: f32,
    pub scale: f32,
    /// What its lines lose with that.
    pub reduction: f32,
    /// It stays level when its shape turns.
    pub upright: bool,
}
impl TextView {
    /// The box of its shape once it is as big as the text, if it is not already: as tall, or as wide if
    /// the text is turned. The side where the text begins stays.
    pub fn grown(&self, mut b: [f32; 4]) -> Option<[f32; 4]> {
        let (k, turned) = if matches!(self.frame.way, Way::Down | Way::Up) { (0, true) } else { (1, false) };
        // In shapes that are not a rectangle the text has only a part of them.
        let v = self.height + (b[k + 2] - self.bbox[k + 2]).max(0.);
        if (v - b[k + 2]).abs() < 0.5 {
            return None;
        }
        let from = [0., 0.5, 1.][self.frame.anchor as usize % 3];
        // Turned to the right, the first line is the one on the right.
        b[k] += (b[k + 2] - v) * if turned && self.frame.way == Way::Down { 1. - from } else { from };
        b[k + 2] = v;
        Some(b)
    }
    /// The line the cursor is seen in at a place of the text: where one ends and the next begins,
    /// that is the next.
    fn line_at(&self, para: usize, i: usize) -> Option<usize> {
        let all = || self.checkpoints.iter().filter(|h| h.para == para);
        all().find(|h| h.begin <= i && i < h.end).or_else(|| all().filter(|h| h.end <= i).max_by_key(|h| h.end)).map(|h| h.line)
    }
    /// From where to where the cursor goes in a line. If the text goes on in the next one, its end
    /// is before the space they part at: after it, the cursor would be in the next.
    pub fn line_ends(&self, para: usize, line: usize) -> Option<(usize, usize)> {
        let all = || self.checkpoints.iter().filter(|h| h.para == para);
        let begin = all().filter(|h| h.line == line).map(|h| h.begin).min()?;
        let last = all().filter(|h| h.line == line).max_by_key(|h| h.end)?;
        let goes_on = all().any(|h| h.line != line && h.begin == last.end && h.end > h.begin);
        let space = last.log.chars().next_back().filter(|c| goes_on && c.is_whitespace());
        Some((begin, last.end - space.map_or(0, char::len_utf8)))
    }
    /// The same of the line that has the cursor.
    pub fn line_around(&self, para: usize, i: usize) -> Option<(usize, usize)> {
        self.line_ends(para, self.line_at(para, i)?)
    }
}
/// Piece of a line with a single format.
#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub para: usize,
    /// Bytes of the paragraph's logical text.
    pub begin: usize,
    pub end: usize,
    pub line: usize,
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub size: f32,
    pub shape: Arc<render::Shape>,
    /// Logical text of `begin..end`, which may not be the drawn one (capitals).
    pub log: String,
    pub letter: GlyphInfo,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphInfo {
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Color,
    /// Per cent it is raised (superscript) or lowered (subscript).
    pub rise: i8,
    pub line: Option<document::Underline>,
    /// `None`, that of the text.
    pub line_color: Option<Color>,
    pub double_strike: bool,
    /// 0 as written, 1 capitals, 2 small capitals.
    pub caps: u8,
    /// Points added after each letter.
    pub spacing: f32,
    pub fill: Option<Color>,
    /// As `document::lang` counts them.
    pub lang: u16,
    /// Only their outline, and with a shadow.
    pub outline: bool,
    pub shadow: bool,
    /// The line over them.
    pub overline: ooxml::letter_fx::Overline,
    /// How much of what is behind is not seen through them, in per cent.
    pub opacity: u8,
}
/// How the text sits in its shape, with what it inherits already worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextFrame {
    /// Left, top, right and bottom, in points.
    pub insets: [f32; 4],
    pub fit: Fit,
    pub wrap: bool,
    /// 0 top, 1 middle, 2 bottom.
    pub anchor: u8,
    /// The text goes to the middle of the width as a block.
    pub centered: bool,
    pub way: Way,
    pub columns: u8,
    /// Between columns, in points.
    pub gap: f32,
}
/// Which way the text of a shape runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Level,
    /// Turned to the right.
    Down,
    /// Turned to the left.
    Up,
    /// The letters one under another.
    Stacked,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    None,
    /// Smaller letters when the text does not fit.
    Shrink,
    /// The shape is as tall as its text.
    Grow,
}
impl Default for TextFrame {
    fn default() -> Self {
        TextFrame { insets: [7.2, 3.6, 7.2, 3.6], fit: Fit::None, wrap: true, anchor: 0, centered: false, way: Way::Level, columns: 1, gap: 0. }
    }
}
#[derive(Clone, Debug)]
pub struct ParaInfo {
    /// 0 left, 1 centre, 2 right, 3 justified.
    pub align: u8,
    /// Right to left: `align` 0 is then the right.
    pub rtl: bool,
    pub level: usize,
    /// 0 no bullet, 1 bullet, 2 number.
    pub bullet: u8,
    pub letter: GlyphInfo,
    pub line: Spacing,
    pub before: Spacing,
    pub after: Spacing,
    /// Left margin and what the first line adds to it, in points.
    pub left: f32,
    pub indent: f32,
    /// The bullet's sign, or the kind of number (`arabicPeriod`…).
    pub sign: String,
    /// Number of the first one.
    pub start: u32,
    /// Colour of the bullet or number, if it is not that of the text, and its size beside the text.
    pub sign_color: Option<u32>,
    pub sign_size: f32,
    pub right: f32,
    /// In points, and 0 left, 1 centre, 2 right and 3 decimal.
    pub tabs: Vec<(f32, u8)>,
}
impl Checkpoint {
    /// Whether it is an equation, which is a single letter.
    pub fn is_equation(&self) -> bool {
        self.log.starts_with(ooxml::math_run::MARK)
    }
    /// What it says to who reads it.
    pub fn said(&self) -> &str {
        if self.is_equation() { &self.shape.text } else { &self.log }
    }
    /// Distance from the start of the run to a logical byte.
    pub fn x_of(&self, b: usize) -> f32 {
        if self.is_equation() {
            return if b > self.begin { self.shape.width * self.size } else { 0. };
        }
        let n = self.log.get(..b.saturating_sub(self.begin).min(self.log.len())).map_or(self.log.chars().count(), |s| s.chars().count());
        let d = self.shape.text.char_indices().nth(n).map_or(self.shape.text.len(), |c| c.0);
        self.shape.x_of(d) * self.size
    }
    /// Logical byte closest to a distance from the start.
    pub fn byte_at(&self, x: f32) -> usize {
        if self.is_equation() {
            return if x > self.shape.width * self.size / 2. { self.end } else { self.begin };
        }
        let d = self.shape.byte_at(x / self.size.max(0.01));
        let n = self.shape.text.get(..d).map_or(0, |s| s.chars().count());
        self.begin + self.log.char_indices().nth(n).map_or(self.log.len(), |c| c.0)
    }
}

/// Measurement in points.
pub(crate) fn emu(n: &Node, k: &str) -> f32 {
    n.num::<f32>(k).filter(|x| x.is_finite()).map_or(0., |x| (x / EMU).clamp(-1e5, 1e5))
}
pub(crate) fn is_true(s: Option<&str>) -> bool {
    matches!(s, Some("1" | "true"))
}

/// Drawing that can still be moved or rotated.
#[derive(Default)]
pub(crate) struct Batch {
    pub cmds: Vec<Command>,
    pub texts: Vec<PageText>,
    pub links: Vec<PageLink>,
    /// Only when editing.
    pub checkpoints: Vec<Checkpoint>,
    pub pars: Vec<ParaInfo>,
    /// Paragraphs drawn: (position in their text, orders, box).
    pub para_marks: Vec<(u32, (usize, usize), [f32; 4])>,
}
/// The box of what is drawn as figures or pictures, with their lines.
fn figures_box(v: &[Command]) -> Option<[f32; 4]> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut add = |p: (f32, f32), t: f32| b = [b[0].min(p.0 - t), b[1].min(p.1 - t), b[2].max(p.0 + t), b[3].max(p.1 + t)];
    for c in v {
        match c {
            Command::Figure(f) => f.contours.iter().flat_map(|c| &c.0).for_each(|p| add(*p, f.stroke.map_or(0., |s| s.thickness / 2.))),
            Command::Image { x, y, w, h, .. } => [(*x, *y), (x + w, y + h)].into_iter().for_each(|p| add(p, 0.)),
            _ => {}
        }
    }
    (b[0] <= b[2]).then(|| [b[0], b[1], b[2] - b[0], b[3] - b[1]])
}
impl Batch {
    pub fn put(&mut self, mut o: Batch) {
        let base = self.cmds.len();
        self.para_marks.extend(o.para_marks.drain(..).map(|(k, r, b)| (k, (r.0 + base, r.1 + base), b)));
        self.cmds.append(&mut o.cmds);
        self.texts.append(&mut o.texts);
        self.links.append(&mut o.links);
        self.checkpoints.append(&mut o.checkpoints);
        self.pars.append(&mut o.pars);
    }
    /// Moves the pictures from `begin` on to the right, `k` for each unit below `middle`.
    fn lean(&mut self, begin: usize, k: f32, middle: f32) {
        for o in &mut self.cmds[begin..] {
            if let Command::Image { x, y, w, h, data, clip } = o {
                let contours = vec![(vec![(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)], true)];
                *o = Command::Figure(Box::new(Figure { contours, fill: Some(Paint::Image { data: data.clone(), clip: *clip, m: [*w, 0., 0., *h, *x, *y], alpha: 1., look: Default::default() }), stroke: None }));
            }
            if let Command::Figure(g) = o {
                g.transform(&|p| (p.0 + k * (p.1 - middle), p.1));
            }
        }
    }
    /// Its texts are drawn as the figures from `begin` on: each is somewhere in the box of them all.
    fn boxed(&mut self, begin: usize) {
        if let Some([x, y, w, h]) = figures_box(&self.cmds[begin..]) {
            for t in &mut self.texts {
                (t.x, t.y, t.w, t.h, t.turn) = (x, y, w, h, layout::DRAWN);
            }
        }
    }
    /// Rotates clockwise.
    pub fn rotate(&mut self, cx: f32, cy: f32, degrees: f32) {
        let (s, c) = degrees.to_radians().sin_cos();
        let f = move |p: (f32, f32)| {
            let (x, y) = (p.0 - cx, p.1 - cy);
            (cx + x * c - y * s, cy + x * s + y * c)
        };
        let bbox = |x: f32, y: f32, w: f32, h: f32| vec![(vec![f((x, y)), f((x + w, y)), f((x + w, y + h)), f((x, y + h))], true)];
        // A rotated crop does not exist: it is removed, unless it is still upright.
        let had = self.cmds.len();
        self.cmds.retain(|o| quarters(degrees) || !matches!(o, Command::Clip { .. } | Command::EndClip));
        // The paragraphs' orders moved: they can no longer be told apart.
        if self.cmds.len() != had {
            self.para_marks.clear();
        }
        for o in &mut self.cmds {
            match o {
                Command::Text { x, y, rotation, .. } => {
                    (*x, *y) = f((*x, *y));
                    *rotation = (*rotation - degrees).rem_euclid(360.);
                }
                Command::Line { x0, y0, x1, y1, .. } => {
                    (*x0, *y0) = f((*x0, *y0));
                    (*x1, *y1) = f((*x1, *y1));
                }
                Command::Polygon { points, .. } => points.iter_mut().for_each(|p| *p = f(*p)),
                Command::Figure(g) => g.transform(&f),
                Command::Rect { x, y, w, h, color } => *o = Command::Figure(Box::new(Figure { contours: bbox(*x, *y, *w, *h), fill: Some(Paint::Solid(*color, 1.)), stroke: None })),
                Command::Overlay { x, y, w, h, color, alpha } => *o = Command::Figure(Box::new(Figure { contours: bbox(*x, *y, *w, *h), fill: Some(Paint::Solid(*color, *alpha)), stroke: None })),
                Command::Image { x, y, w, h, data, clip } => {
                    let mut g = Figure { contours: vec![(vec![(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)], true)], fill: Some(Paint::Image { data: data.clone(), clip: *clip, m: [*w, 0., 0., *h, *x, *y], alpha: 1., look: Default::default() }), stroke: None };
                    g.transform(&f);
                    *o = Command::Figure(Box::new(g));
                }
                Command::Clip { x, y, w, h } => {
                    let (a, b) = (f((*x, *y)), f((*x + *w, *y + *h)));
                    (*x, *y, *w, *h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                }
                Command::EndClip | Command::ScreenOnly(_) => {}
            }
        }
        // The boxes stay as they are, turned over their own centre.
        for t in &mut self.texts {
            let p = f((t.x + t.w / 2., t.y + t.h / 2.));
            if t.turn == layout::DRAWN {
                (t.w, t.h) = ((t.w * c).abs() + (t.h * s).abs(), (t.w * s).abs() + (t.h * c).abs());
            } else {
                t.angle = layout::Angle::new(t.angle.degrees() + degrees);
            }
            (t.x, t.y) = (p.0 - t.w / 2., p.1 - t.h / 2.);
        }
        for e in &mut self.links {
            let p = f((e.bbox[0] + e.bbox[2] / 2., e.bbox[1] + e.bbox[3] / 2.));
            (e.bbox[0], e.bbox[1]) = (p.0 - e.bbox[2] / 2., p.1 - e.bbox[3] / 2.);
            e.turn = (e.turn + degrees).rem_euclid(360.);
        }
    }
}

/// Whether what is upright is still so after turning this much.
fn quarters(degrees: f32) -> bool {
    (degrees / 90. - (degrees / 90.).round()).abs() < 1e-4
}

/// Part read, with its relationships.
struct Part {
    node: Node,
    rels: Arc<Relationships>,
}
/// What was read that is useful for drawing again: masters, layouts, images and styles.
#[derive(Default)]
pub struct Cache {
    parts: HashMap<String, Option<Arc<Part>>>,
    images: HashMap<String, Option<Arc<Vec<u8>>>>,
    charts: Charts,
    default: Option<Node>,
    tables: Option<Arc<Node>>,
    /// The table styles that the file only names, once a table uses them.
    known: table::Known,
    own_fonts: embedded::Table,
    /// The glows and soft edges already made.
    effects: effects::Made,
    /// It comes from ODF, where lines are as tall as the font shown.
    font_lines: bool,
    /// Between two paragraphs there is the greatest of their spaces, and not both: it comes from ODF.
    greatest_gap: bool,
    says: Says,
}
/// Charts already read, by their part, with the colours of the theme they were read with.
type Charts = HashMap<String, ([Color; 12], Arc<ooxml::chart::Chart>)>;
const MAX_CHARTS: usize = 24;
/// Patterns of different colours made in each slide; the others are a plain colour.
const MAX_PATTERNS: usize = 200;
pub(crate) struct Engine<'a> {
    q: &'a mut Package,
    pub fonts: &'a mut Fonts,
    parts: HashMap<String, Option<Arc<Part>>>,
    images: HashMap<String, Option<Arc<Vec<u8>>>>,
    charts: Charts,
    known_charts: ooxml::chart::modern::Known,
    /// Patterns that can still be made into a picture.
    patterns: usize,
    remaining: usize,
    diagrams: ooxml::smartart::Budget,
    shapes: usize,
    pub letters: usize,
    /// Size of the last text drawn, against the one it asks for.
    pub text_scale: (f32, f32),
    /// Where the next text goes in its box, if LibreOffice says it.
    block: Option<text::Block>,
    /// Its lines are as tall as its letters say, whatever their font is: ODF has it for each shape.
    pub even_lines: bool,
    /// The text being set looks for the size at which it fits.
    pub finds_size: bool,
    pub font_lines: bool,
    greatest_gap: bool,
    warnings: BTreeSet<String>,
    default: Option<Node>,
    tables: Option<Arc<Node>>,
    known: table::Known,
    /// Slides there are.
    pub total: usize,
    pub says: Says,
    /// The slide being drawn, for the field with its title.
    slide: Option<Arc<Part>>,
    /// Records where each shape and each run of text ends up.
    pub edit: bool,
    /// When typing: only that shape of the slide.
    only: Option<u32>,
    /// Fontwork whose text is being edited: drawn flat.
    flat: Option<u32>,
    layers: LayerState,
    own_fonts: embedded::Table,
    /// Groups being edited from inside, the outer one first: the shapes recorded are the last one's.
    scope: Vec<u32>,
    /// Those of every group are recorded instead.
    every: bool,
    effects: effects::Made,
}
impl<'a> Engine<'a> {
    fn with_cache(q: &'a mut Package, fonts: &'a mut Fonts, c: &mut Cache, edit: bool) -> Engine<'a> {
        let (parts, images) = (std::mem::take(&mut c.parts), std::mem::take(&mut c.images));
        Engine { q, fonts, parts, images, charts: std::mem::take(&mut c.charts), known_charts: Default::default(), patterns: MAX_PATTERNS, remaining: MAX_IMAGES, diagrams: Default::default(), shapes: MAX_SHAPES, letters: MAX_CHARS, text_scale: (1., 0.), block: None, even_lines: false, finds_size: false, font_lines: c.font_lines, greatest_gap: c.greatest_gap, warnings: BTreeSet::new(), default: c.default.clone(), tables: c.tables.clone(), known: std::mem::take(&mut c.known), total: 0, says: Says::default(), slide: None, edit, only: None, flat: None, layers: LayerState::default(), own_fonts: std::mem::take(&mut c.own_fonts), scope: vec![], every: false, effects: std::mem::take(&mut c.effects).again() }
    }
    fn save(self, c: &mut Cache) -> BTreeSet<String> {
        (c.parts, c.images, c.charts, c.own_fonts, c.effects, c.known) = (self.parts, self.images, self.charts, self.own_fonts, self.effects, self.known);
        let (a, b) = (&mut c.says, self.says);
        *a = Says { total: a.total || b.total, number: a.number || b.number, names: a.names || b.names, title: a.title || b.title };
        self.warnings
    }
}
impl Engine<'_> {
    fn part(&mut self, n: &str, save: bool) -> Option<Arc<Part>> {
        if let Some(p) = self.parts.get(n) {
            return p.clone();
        }
        let p = self.q.xml(n).ok().map(|mut node| {
            let rels = self.q.relationships(n);
            if save {
                name_bullets(&mut node, &rels);
            }
            Arc::new(Part { node, rels: Arc::new(rels) })
        });
        if save {
            self.parts.insert(n.into(), p.clone());
        }
        p
    }
    fn of_kind(&mut self, p: &Part, kind: &str) -> Option<Arc<Part>> {
        let d = p.rels.values().find(|r| r.kind == kind && !r.external)?.target.clone();
        self.part(&d, true)
    }
    fn image(&mut self, rels: &Relationships, id: &str) -> Option<Arc<Vec<u8>>> {
        let r = rels.get(id)?;
        if r.external {
            if let Some(b) = self.q.linked(&r.target).filter(|b| render::canvas::is_supported_image(b)) {
                return Some(b);
            }
            self.warnings.insert(ooxml::outside::warning(&r.target).into());
            return None;
        }
        self.image_part(&r.target)
    }
    fn image_part(&mut self, target: &str) -> Option<Arc<Vec<u8>>> {
        if !self.images.contains_key(target) {
            let b = self.q.shared(target).ok().filter(|b| render::canvas::is_supported_image(b) && b.len() <= self.remaining);
            self.remaining -= b.as_ref().map_or(0, |b| b.len());
            if b.is_none() {
                let ext = target.rsplit('.').next().unwrap_or("").to_uppercase();
                self.warnings.insert(format!("imagen {ext} no compatible"));
            }
            self.images.insert(target.into(), b);
        }
        self.images[target].clone()
    }
}

/// Leaves in the picture bullets of a layout or a master the part of their picture: the slide
/// that inherits them has other relationships.
fn name_bullets(n: &mut Node, rels: &Relationships) {
    if n.is("buBlip") {
        n.text = n.child("blip").and_then(|b| b.rel("embed")).and_then(|i| rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone()).unwrap_or_default();
    } else {
        n.children.iter_mut().for_each(|h| name_bullets(h, rels));
    }
}

/// Slide being drawn.
pub(crate) struct Slide<'a, 'b> {
    pub m: &'a mut Engine<'b>,
    pub theme: Theme,
    styles: Option<Arc<Part>>,
    master: Option<Arc<Part>>,
    layout: Option<Arc<Part>>,
    pub rels: Arc<Relationships>,
    pub number: i64,
    /// Colour underneath, for translucent text.
    pub background: Color,
    /// Only when editing: shapes of the slide and what the last one drawn left recorded.
    pub shapes: Vec<ShapeView>,
    last: Option<(TextPos, Option<TextView>, Vec<Command>)>,
    look: Look,
    /// The fill of the group being drawn, for the shapes that take it (`a:grpFill`): it spans
    /// the whole box of the group.
    group_fill: Option<GroupFill>,
    /// What the background is painted with, for the shapes that are filled with it (`useBgFill`).
    page_fill: Option<Paint>,
    /// Cells of the last table drawn while editing.
    pub(crate) cells: Vec<CellView>,
}

struct GroupFill {
    node: Node,
    rels: Arc<Relationships>,
    bbox: [f32; 4],
}

/// Where a shape goes.
#[derive(Clone, Copy, Default)]
struct TextPos {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rotation: f32,
    fh: bool,
    fv: bool,
}
fn position(x: &Node) -> Option<TextPos> {
    let (o, e) = (x.child("off")?, x.child("ext")?);
    Some(TextPos {
        x: emu(o, "x"),
        y: emu(o, "y"),
        w: emu(e, "cx").max(0.),
        h: emu(e, "cy").max(0.),
        rotation: x.num::<f32>("rot").filter(|r| r.is_finite()).map_or(0., |r| (r / 60_000.) % 360.),
        fh: is_true(x.attr("flipH")),
        fv: is_true(x.attr("flipV")),
    })
}
/// Boxes thinner than this, in points, are lines: many PDFs draw the borders of their tables with them.
const THIN: f32 = 1.5;
/// A box of a single colour. A thin one is a line, which is seen at any zoom: as a box, less than a
/// pixel wide, it would be lost.
fn solid_box(g: &TextPos, color: Color) -> Command {
    let (x, y, w, h) = (g.x, g.y, g.w, g.h);
    let thin = w.min(h);
    if !(thin > 0. && thin < THIN && w.max(h) >= THIN) {
        return Command::Rect { x, y, w, h, color };
    }
    let (x0, y0, x1, y1) = if h < w { (x, y + h / 2., x + w, y + h / 2.) } else { (x + w / 2., y, x + w / 2., y + h) };
    Command::Line { x0, y0, x1, y1, thickness: thin, color, dash: Dash::Solid }
}
/// From the measurements inside a group to those of the page.
#[derive(Clone, Copy)]
struct Step {
    ox: f32,
    oy: f32,
    ex: f32,
    ey: f32,
    x: f32,
    y: f32,
    /// In a flipped group each shape is as if it were flipped itself, on the other side: what the left and the
    /// right of a shape add up to, and its top and its bottom.
    across: Option<f32>,
    down: Option<f32>,
}
impl Step {
    const IDENTITY: Step = Step { ox: 0., oy: 0., ex: 1., ey: 1., x: 0., y: 0., across: None, down: None };
    fn carries(&self, s: TextPos) -> TextPos {
        let mut g = TextPos { x: (s.x - self.ox) * self.ex + self.x, y: (s.y - self.oy) * self.ey + self.y, w: s.w * self.ex, h: s.h * self.ey, ..s };
        if let Some(c) = self.across {
            (g.x, g.fh, g.rotation) = (c - g.x - g.w, !g.fh, -g.rotation);
        }
        if let Some(c) = self.down {
            (g.y, g.fv, g.rotation) = (c - g.y - g.h, !g.fv, -g.rotation);
        }
        g
    }
}

fn placeholder(n: &Node) -> Option<(&str, Option<&str>)> {
    let p = n.children.iter().find(|h| h.name.starts_with("nv"))?.child("nvPr")?.child("ph")?;
    Some((p.attr("type").unwrap_or("obj"), p.attr("idx")))
}
fn family(t: &str) -> &str {
    match t {
        "ctrTitle" | "title" => "title",
        "dt" | "ftr" | "sldNum" | "hdr" => t,
        _ => "body",
    }
}
/// Shape a placeholder inherits from.
fn inherited<'n>(p: &'n Node, t: &str, idx: Option<&str>, master: bool) -> Option<&'n Node> {
    let tree = p.path(&["cSld", "spTree"])?;
    let v: Vec<_> = tree.children.iter().filter_map(|s| Some((s, placeholder(s)?))).collect();
    let by_idx = (!master).then(|| idx.and_then(|i| v.iter().find(|x| x.1 .1 == Some(i)))).flatten();
    by_idx.or_else(|| v.iter().find(|x| x.1 .0 == t)).or_else(|| v.iter().find(|x| family(x.1 .0) == family(t) && (master || family(t) != "body"))).map(|x| x.0)
}

/// The box a turned shape takes on the slide.
fn around(g: &TextPos) -> [f32; 4] {
    let (s, c) = g.rotation.to_radians().sin_cos();
    let (w, h) = ((g.w * c).abs() + (g.h * s).abs(), (g.w * s).abs() + (g.h * c).abs());
    [g.x + (g.w - w) / 2., g.y + (g.h - h) / 2., w, h]
}
/// Something painted as the slide is, for a shape that will be turned after being drawn.
fn unturned(p: Paint, g: &TextPos) -> Paint {
    if g.rotation == 0. || matches!(p, Paint::Solid(..)) {
        return p;
    }
    let (cx, cy, (s, c)) = (g.x + g.w / 2., g.y + g.h / 2., (-g.rotation).to_radians().sin_cos());
    let mut f = Figure { contours: vec![], fill: Some(p.clone()), stroke: None };
    f.transform(&|p| (cx + (p.0 - cx) * c - (p.1 - cy) * s, cy + (p.0 - cx) * s + (p.1 - cy) * c));
    f.fill.unwrap_or(p)
}

/// The corners of a box, that much further from its centre.
fn grown(mut v: Vec<(Vec<(f32, f32)>, bool)>, g: &TextPos, by: f32) -> Vec<(Vec<(f32, f32)>, bool)> {
    if by > 0. {
        let (x, y) = (g.x + g.w / 2., g.y + g.h / 2.);
        v.iter_mut().flat_map(|c| &mut c.0).for_each(|p| *p = (p.0 + by * (p.0 - x).signum(), p.1 + by * (p.1 - y).signum()));
    }
    v
}
/// The picture of a shape with the colours that only LibreOffice changes.
fn tinted(mut p: Option<Paint>, s: &Node) -> Option<Paint> {
    let Some(t) = layers::odf_ext(s).and_then(|o| o.attr("tint")) else { return p };
    let v: Vec<i32> = t.split(' ').take(4).filter_map(|v| v.parse().ok()).collect();
    if let (Some(Paint::Image { data, look, .. }), &[r, g, b, gamma]) = (&mut p, &v[..]) {
        if !render::metafile::is_metafile(data) {
            *look = look.toned([r, g, b].map(|v| v.clamp(-100, 100) as i8), gamma.clamp(1, 1000) as u16);
        }
    }
    p
}

impl Slide<'_, '_> {
    fn format(&self, list: &str, i: usize) -> Option<&Node> {
        self.styles.as_ref()?.node.find("fmtScheme")?.child(list)?.children.get(i)
    }
    /// Fill of an element that carries it inside. `None` if it says nothing; `Some(None)` if it has no fill.
    pub(crate) fn fill(&mut self, n: &Node, ph: Option<Color>, c: [f32; 4], rels: &Relationships) -> Option<Option<Paint>> {
        n.children.iter().find_map(|f| self.single_fill(f, ph, c, rels))
    }
    /// The background as it is seen through a shape: it neither turns nor is mirrored with it.
    fn page_paint(&self, g: &TextPos) -> Option<Paint> {
        Some(unturned(self.page_fill.clone().unwrap_or(Paint::Solid(self.background, 1.)), g))
    }
    fn single_fill(&mut self, f: &Node, ph: Option<Color>, [x, y, w, h]: [f32; 4], rels: &Relationships) -> Option<Option<Paint>> {
        Some(match &*f.name {
            "noFill" => None,
            "grpFill" => {
                let g = self.group_fill.take()?;
                let p = self.single_fill(&g.node, ph, g.bbox, &g.rels).flatten();
                self.group_fill = Some(g);
                p
            }
            "solidFill" => self.theme.color_alpha(f, ph).map(|(c, a)| Paint::Solid(c, a as f32)),
            "gradFill" => {
                let mut v: Vec<GradientStop> = f.child("gsLst").into_iter().flat_map(|l| l.all_items("gs")).take(100).filter_map(|g| {
                    let (c, a) = self.theme.color_alpha(g, ph)?;
                    Some((g.num::<f32>("pos").unwrap_or(0.).clamp(0., 100_000.) / 100_000., c, a as f32))
                }).collect();
                v.light_sort_by(|a, b| a.0.total_cmp(&b.0));
                if v.is_empty() {
                    return Some(None);
                }
                Some(if let Some(p) = f.child("path") {
                    let r = |k: &str| p.child("fillToRect").and_then(|r| r.num::<f32>(k)).unwrap_or(0.).clamp(0., 100_000.) / 100_000.;
                    let center = (x + w * (r("l") + 1. - r("r")) / 2., y + h * (r("t") + 1. - r("b")) / 2.);
                    // One that follows the outline of the shape goes by its box.
                    if matches!(p.attr("path"), Some("rect" | "shape")) {
                        let (l, t) = (r("l"), r("t"));
                        let focus = if p.child("fillToRect").is_some() { [l, t, (1. - r("r")).max(l), (1. - r("b")).max(t)] } else { [0.5; 4] };
                        return Some(Some(Paint::Rectangular { m: [w, 0., 0., h, x, y], focus, stops: v }));
                    }
                    let radio = (center.0 - x).max(x + w - center.0).hypot((center.1 - y).max(y + h - center.1));
                    Paint::Radial { center, radio: radio.max(1.), stops: v }
                } else {
                    let a = f.child("lin").and_then(|l| l.num::<f32>("ang")).unwrap_or(0.);
                    look::linear([x, y, w, h], a / 60_000., v)
                })
            }
            "blipFill" => {
                let b = f.child("blip")?;
                let data = ooxml::outside::named(b).and_then(|i| self.m.image(rels, i));
                // Without its PNG, or with one that cannot be shown, the SVG it was made from.
                let data = data.or_else(|| self.m.image(rels, ooxml::parts::svg_blip(b)?));
                let Some(mut data) = data else { return Some(None) };
                // Two tints or greys, widely used in theme backgrounds.
                let duotone = match b.child("duotone") {
                    Some(d) => {
                        let v: Vec<Color> = d.children.iter().filter_map(|c| {
                            let mut n = Node::default();
                            n.children.push(c.clone());
                            self.theme.color_alpha(&n, ph)
                        }).map(|c| c.0).collect();
                        (v.len() == 2).then(|| (v[0], v[1]))
                    }
                    None => None,
                };
                if let Some((c0, c1)) = duotone {
                    let k = format!("{:p} {c0:06x} {c1:06x}", Arc::as_ptr(&data));
                    let original = data.clone();
                    let r = self.m.images.entry(k).or_insert_with(|| render::canvas::recolor(&original, &std::array::from_fn(|i| mix(c0, c1, i as f64 / 255.))).map(Arc::new));
                    if let Some(n) = r {
                        data = n.clone();
                    }
                }
                // Its transparency is that of the whole fill, and it already has its two tones.
                let mut look = ooxml::picture::Look { alpha: 1., ..ooxml::picture::Look::of(b) };
                if matches!(look.tone, ooxml::picture::Tone::Two(..)) {
                    look.tone = Default::default();
                }
                let look = render::look::Filter::of(&data, &look);
                let r = |n: Option<&Node>, k: &str| n.and_then(|n| n.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.) / 100_000.;
                let s = f.child("srcRect");
                let mut rec = [r(s, "l"), r(s, "t"), r(s, "r"), r(s, "b")];
                // A negative crop leaves space around.
                let padding = rec.map(|v| (-v).clamp(0., 10.));
                rec = ooxml::picture::some_seen(rec.map(|v| v.clamp(0., 0.95)));
                let e = f.path(&["stretch", "fillRect"]);
                let d = [r(e, "l"), r(e, "t"), r(e, "r"), r(e, "b")].map(|v| v.clamp(-10., 0.95));
                let (x, y, w, h) = (x + w * d[0], y + h * d[1], w * (1. - d[0] - d[2]).max(0.01), h * (1. - d[1] - d[3]).max(0.01));
                let (tw, th) = (1. + padding[0] + padding[2], 1. + padding[1] + padding[3]);
                let m = [w / tw, 0., 0., h / th, x + w * padding[0] / tw, y + h * padding[1] / th];
                let alpha = b.child("alphaModFix").and_then(|a| a.num::<f32>("amt")).map_or(1., |a| (a / 100_000.).clamp(0., 1.));
                Some(Paint::Image { data, clip: rec, m, alpha, look })
            }
            // A hatch: its background here, its lines with the shape (`hatch::lines`).
            "pattFill" if f.attr("prst").is_some_and(hatch::is_hatch) => f.child("bgClr").and_then(|c| self.theme.color_alpha(c, ph)).filter(|c| c.1 > 0.).map(|(c, a)| Paint::Solid(c, a as f32)),
            "pattFill" => {
                let c = |k: &str| f.child(k).and_then(|c| self.theme.color_dml(c));
                let t = f.attr("prst").and_then(|p| p.strip_prefix("pct")).and_then(|p| p.parse::<f64>().ok()).map_or(0.35, |p| p / 100.);
                Some(Paint::Solid(mix(c("bgClr").unwrap_or(0xFFFFFF), c("fgClr").unwrap_or(0), t), 1.))
            }
            _ => return None,
        })
    }
    /// The copies that cover `area` of a picture to repeat, or of a pattern that is drawn as one.
    fn tiled(&mut self, layers: &[&Node], fill: Option<&Paint>, step: Option<render::tiles::Step>, area: [f32; 4]) -> Option<Paint> {
        if let Some(v) = fill.and_then(|f| tiles_in_step(layers.iter().find_map(|p| p.path(&["blipFill", "tile"]))?, f, area, step)) {
            return Some(v);
        }
        let f = layers.iter().find_map(|p| p.children.iter().find(|c| matches!(&*c.name, "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill"))).filter(|f| f.is("pattFill"))?;
        let of = |k: &str| f.child(k).and_then(|c| self.theme.color_dml(c));
        let (prst, front, behind) = (f.attr("prst")?, of("fgClr").unwrap_or(0), of("bgClr"));
        let left = &mut self.m.patterns;
        let made = self.m.images.entry(format!("{prst} {front:06x} {behind:?}")).or_insert_with(|| {
            *left = left.checked_sub(1)?;
            render::pattern::picture(prst, front, behind)
        }).clone()?;
        let fill = Paint::Image { data: made, clip: [0.; 4], m: [1., 0., 0., 1., 0., 0.], alpha: 1., look: Default::default() };
        tiles(&Node::read(render::pattern::TILE.as_bytes()).ok()?, &fill, area)
    }
    pub(crate) fn stroke(&self, layers: &[&Node], style: Option<(usize, Option<Color>)>) -> Option<Stroke> {
        let base = style.filter(|e| e.0 > 0).and_then(|(i, c)| Some((self.format("lnStyleLst", i - 1)?, c)));
        let paints = |n: &Node, ph| -> Option<Option<(Color, f64)>> {
            n.children.iter().find_map(|f| match &*f.name {
                "noFill" => Some(None),
                "solidFill" | "pattFill" => Some(self.theme.color_alpha(f, ph).or_else(|| self.theme.color_alpha(f.child("fgClr")?, ph))),
                "gradFill" => Some(f.path(&["gsLst", "gs"]).and_then(|g| self.theme.color_alpha(g, ph))),
                _ => None,
            })
        };
        let (color, alpha) = layers.iter().find_map(|n| paints(n, None)).or_else(|| base.and_then(|(n, c)| paints(n, c)))??;
        let all_items = || layers.iter().copied().chain(base.map(|b| b.0));
        let thickness = all_items().find_map(|n| n.attr("w").map(|_| emu(n, "w"))).map_or(0.75, |w| ooxml::shapes::seen_width(w, 0.1, 500.));
        let dash = all_items().find_map(|n| ooxml::dash::own(n).map(|(a, b)| Dash::Own(a, b)).or_else(|| ooxml::dash::of(n).map(Dash::preset))).unwrap_or(Dash::Solid);
        let cap = match all_items().find_map(|n| n.attr("cap")) {
            Some("rnd") => LineCap::Round,
            Some("sq") => LineCap::Square,
            _ => LineCap::Flat,
        };
        // Office and LibreOffice round them if nobody says.
        let join = all_items().find_map(LineJoin::read).unwrap_or(LineJoin::Round);
        Some(Stroke { thickness, color, alpha: alpha as f32, dash, cap, join })
    }

    fn tree(&mut self, n: &Node, rels: &Arc<Relationships>, step: Step, bookmarks: bool, depth: usize, o: &mut Batch) {
        if depth > MAX_DEPTH {
            self.m.warnings.insert("formas demasiado anidadas, no visibles".into());
            return;
        }
        // Whether these are the shapes being edited: the slide's, or those of the group entered.
        let level = self.m.scope.len();
        let own = bookmarks && if self.m.every { depth == 0 || n.is("grpSp") } else { depth == level && (level == 0 || self.m.scope[level - 1] == n.id) };
        let texts = (o.checkpoints.len(), o.pars.len());
        for s in &n.children {
            if self.m.shapes == 0 {
                self.m.warnings.insert("hay demasiadas formas: no se ven todas".into());
                return;
            }
            // What the master and the layout leave to be filled is not painted.
            if !bookmarks && placeholder(s).is_some() {
                continue;
            }
            if bookmarks && self.m.only.is_some_and(|i| if own { i != s.id } else { depth < level && self.m.scope[depth] != s.id }) {
                continue;
            }
            let hidden = self.m.layers.hides(s);
            let (shown, editable) = self.m.layers.of(s);
            if hidden || !shown {
                continue;
            }
            self.m.shapes -= 1;
            let points = self.m.edit && own && editable;
            let (o0, h0, p0, m0) = (o.cmds.len(), o.checkpoints.len(), o.pars.len(), o.para_marks.len());
            self.last = None;
            self.look = Look::default();
            self.cells.clear();
            self.one_shape(s, rels, step, bookmarks, depth, o);
            if points {
                self.record(s, step, o, (o0, h0, p0));
                if let Some(f) = self.shapes.last_mut().filter(|f| f.id == s.id) {
                    f.paragraphs = o.para_marks.get(m0..).map(|m| m.to_vec()).unwrap_or_default();
                    f.within = (depth > 0 && self.m.every).then_some(n.id);
                }
            } else if !self.m.edit {
                // The first one that says something, and those over it.
                if own && depth == 0 && (!self.shapes.is_empty() || self.last.as_ref().is_some_and(|l| !l.2.is_empty())) {
                    self.record(s, step, o, (o0, h0, p0));
                }
            } else if self.last.as_ref().is_some_and(|l| l.1.is_some()) {
                // Its group shows this text: without what the ones before it have.
                o.checkpoints.drain(texts.0.min(h0)..h0);
                o.pars.drain(texts.1.min(p0)..p0);
            }
            o.para_marks.truncate(m0);
        }
    }
    /// What is needed to select, move and type in a shape of the slide.
    fn record(&mut self, s: &Node, step: Step, o: &mut Batch, (o0, h0, p0): (usize, usize, usize)) {
        let (site_, mut text, track) = match self.last.take() {
            Some(u) => (Some(u.0), u.1, u.2),
            None => (None, None, vec![]),
        };
        let bbox = match &*s.name {
            "graphicFrame" => s.child("xfrm").and_then(position).map(|g| step.carries(g)),
            "grpSp" => s.path(&["grpSpPr", "xfrm"]).and_then(position).map(|g| step.carries(g)),
            // A frame or a group in it leaves nothing said of where it is: both have the same place.
            "AlternateContent" => s.children.iter().flat_map(|c| &c.children).find_map(|f| f.child("xfrm").or_else(|| f.path(&["grpSpPr", "xfrm"]))).and_then(position).map(|g| step.carries(g)).or(site_),
            _ => site_,
        };
        let Some(g) = bbox else { return };
        // It has the text twice, and only one of them is seen. Those of an equation do not come here:
        // they are taken out of their pair when the slide is read (`edit::equations`).
        if s.is("AlternateContent") {
            text = None;
        }
        let geo = s.path(&["spPr", "prstGeom"]).and_then(|g| g.attr("prst")).unwrap_or("");
        let line = s.is("cxnSp") || ooxml::shapes::is_line(geo);
        if let Some(t) = &mut text {
            t.checkpoints = o.checkpoints.drain(h0..).collect();
            t.paragraphs = o.pars.drain(p0..).collect();
        }
        o.checkpoints.truncate(h0);
        o.pars.truncate(p0);
        let cells = if s.is("graphicFrame") { std::mem::take(&mut self.cells) } else { vec![] };
        // A table is as tall as its rows, whatever its frame says.
        let h = cells.iter().map(|c| c.bbox[1] + c.bbox[3] - g.y).reduce(f32::max).unwrap_or(g.h);
        self.shapes.push(ShapeView { id: s.id, bbox: [g.x, g.y, g.w, h], rotation: g.rotation, commands: (o0, o.cmds.len()), placeholder: placeholder(s).map(|m| m.0.to_string()), line, group: s.is("grpSp"), flip: (g.fh, g.fv), text, track, cells, connector_preset: (geo.starts_with("bent") || geo.starts_with("curved")).then(|| geo.to_string()), paragraphs: vec![], look: if matches!(&*s.name, "grpSp" | "graphicFrame") { Look { keep_ratio: keeps_ratio(s), ..if s.is("grpSp") { Look::default() } else { self.look } } } else { self.look }, glue: layers::odf_ext(s).and_then(|e| e.attr("glue")).map_or(vec![], edit::glue_points), lock: edit::locks::of_node(s), fontwork: fontwork::of_shape(s), stretched: fontwork::is_stretched(s) || along::is_curved(s), adjust: edit::adjust::of_shape(s), measure: measure::of(s), within: None, framed: s.is("graphicFrame") });
    }
    fn one_shape(&mut self, s: &Node, rels: &Arc<Relationships>, step: Step, bookmarks: bool, depth: usize, o: &mut Batch) {
        {
            match &*s.name {
                "sp" | "cxnSp" | "pic" => self.shape(s, rels, step, o),
                "graphicFrame" => self.frame(s, rels, step, depth, o),
                "grpSp" => {
                    let Some(x) = s.path(&["grpSpPr", "xfrm"]) else {
                        self.tree(s, rels, step, bookmarks, depth + 1, o);
                        return;
                    };
                    let Some(g) = position(x).map(|g| step.carries(g)) else { return };
                    let para = |k: &str, a: &str, b: &str, d: (f32, f32)| x.child(k).map_or(d, |q| (emu(q, a), emu(q, b)));
                    let (ox, oy) = para("chOff", "x", "y", (0., 0.));
                    let (cw, ch) = para("chExt", "cx", "cy", (g.w, g.h));
                    let p = Step { ox, oy, ex: if cw > 0. { (g.w / cw).min(1e4) } else { 1. }, ey: if ch > 0. { (g.h / ch).min(1e4) } else { 1. }, x: g.x, y: g.y, across: g.fh.then_some(2. * g.x + g.w), down: g.fv.then_some(2. * g.y + g.h) };
                    // One that takes that of its own group leaves the outer one as it was.
                    let fill = s.child("grpSpPr").and_then(|p| p.children.iter().find(|c| matches!(&*c.name, "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill")));
                    let outer = fill.is_none_or(|f| !f.is("grpFill")).then(|| {
                        let own = fill.map(|f| GroupFill { node: f.clone(), rels: rels.clone(), bbox: [g.x, g.y, g.w, g.h] });
                        std::mem::replace(&mut self.group_fill, own)
                    });
                    let mut d = Batch::default();
                    let recorded = self.shapes.len();
                    self.tree(s, rels, p, bookmarks, depth + 1, &mut d);
                    if let Some(f) = outer {
                        self.group_fill = f;
                    }
                    if self.shapes.len() > recorded {
                        turn_recorded(&mut self.shapes[recorded..], g, &d.cmds);
                    }
                    if g.rotation != 0. {
                        d.rotate(g.x + g.w / 2., g.y + g.h / 2., g.rotation);
                    }
                    // Shapes recorded inside a group being edited: their orders go after these.
                    let base = o.cmds.len();
                    for f in self.shapes.iter_mut().skip(recorded) {
                        f.commands = (f.commands.0 + base, f.commands.1 + base);
                        f.paragraphs.iter_mut().for_each(|p| p.1 = (p.1 .0 + base, p.1 .1 + base));
                    }
                    o.put(d);
                }
                "AlternateContent" => {
                    let valid = |n: &&Node| !n.children.is_empty();
                    // In place of a chart of Office 2016 there is only a picture, or a text.
                    let m = &mut *self.m;
                    let mut modern = |c: &&Node| {
                        let g = c.child("graphicFrame").and_then(|f| f.path(&["graphic", "graphicData", "chart"]));
                        let r = g.and_then(|g| rels.get(g.rel("id")?)).filter(|r| !r.external);
                        r.is_some_and(|r| m.known_charts.shows(&r.target, || m.q.part(&r.target).ok()))
                    };
                    // One with an equation that can be read, and not its picture.
                    let known = |c: &&Node| modern(c) || c.attr("Requires") == Some("a14") && ooxml::math_run::inside_node(c);
                    let zoom = s.child("Choice").and_then(zoom::frame);
                    let links = o.links.len();
                    if let Some(c) = s.child("Choice").filter(known).or(s.child("Fallback").filter(valid)).or(s.child("Choice")) {
                        self.tree(c, rels, step, bookmarks, depth + 1, o);
                    }
                    let now = zoom.map(zoom::sections).unwrap_or_default();
                    if !now.is_empty() && o.links.len() - links == now.len() {
                        o.links[links..].iter_mut().zip(now).for_each(|(l, to)| l.target = to.into());
                    }
                    // The picture of another slide leads to it, also if only what is for PowerPoint says it.
                    if let Some(f) = zoom.filter(|_| o.links.len() == links) {
                        if let (Some(target), Some(g)) = (zoom::target(f), f.child("xfrm").and_then(position)) {
                            let g = step.carries(g);
                            o.links.push(PageLink { turn: 0., bbox: [g.x, g.y, g.w, g.h], target: target.into() });
                        }
                    }
                }
                "contentPart" => {
                    self.m.warnings.insert("trazos a mano, no visibles".into());
                }
                _ => {}
            }
        }
    }

    fn shape(&mut self, s: &Node, rels: &Arc<Relationships>, step: Step, o: &mut Batch) {
        let ph = placeholder(s);
        let (layout, master) = (self.layout.clone(), self.master.clone());
        let h1 = ph.and_then(|(t, i)| inherited(&layout.as_ref()?.node, t, i, false));
        // The layout's type rules when looking in the master.
        let kind = ph.map(|(t, _)| if t == "obj" { h1.and_then(placeholder).map_or(t, |m| m.0) } else { t });
        let h2 = kind.and_then(|t| inherited(&master.as_ref()?.node, t, None, true));
        let layers: Vec<&Node> = [Some(s), h1, h2].into_iter().flatten().collect();
        let sp: Vec<&Node> = layers.iter().filter_map(|c| c.child("spPr")).collect();
        let Some(g) = sp.iter().find_map(|p| position(p.child("xfrm")?)) else { return };
        let g = step.carries(g);
        let bbox = [g.x, g.y, g.w, g.h];
        let g_size = (g.w, g.h);
        // Outline.
        let geo = sp.iter().find_map(|p| p.children.iter().find(|h| matches!(&*h.name, "prstGeom" | "custGeom")));
        let mut v: Vec<GeomPath> = match geo {
            Some(c) if c.is("custGeom") => geometry::custom(c, g.w, g.h),
            Some(p) => {
                let aj = |k: &str| adjust_value(p, k);
                let n = p.attr("prst").unwrap_or("rect");
                // What comes from ODF has the curves of LibreOffice, unless it draws them as PowerPoint does.
                let own = n.strip_prefix("curvedConnector").filter(|_| self.m.font_lines && layers::odf_ext(s).and_then(|o| o.attr("rounded")).is_none()).and_then(|k| {
                    let mut v = geometry::preset(&format!("bentConnector{k}"), &aj, g.w, g.h)?;
                    let c = &mut v.first_mut()?.contours.first_mut()?.0;
                    *c = geometry::rounded_corners(c)?;
                    Some(v)
                });
                own.or_else(|| geometry::preset(n, &aj, g.w, g.h)).unwrap_or_else(|| {
                    self.m.warnings.insert(format!("la forma {n} se ve como un rectángulo"));
                    geometry::preset("rect", &|_| None, g.w, g.h).unwrap_or_default()
                })
            }
            None => geometry::preset("rect", &|_| None, g.w, g.h).unwrap_or_default(),
        };
        for p in v.iter_mut().flat_map(|t| &mut t.contours).flat_map(|c| &mut c.0) {
            let (x, y) = (if g.fh { g.w - p.0 } else { p.0 }, if g.fv { g.h - p.1 } else { p.1 });
            *p = (x + g.x, y + g.y);
        }
        let style = |k: &str| s.path(&["style", k]).map(|r| (r.num::<usize>("idx").unwrap_or(0), r));
        // Fill: image, own, that of the page, inherited or from the style.
        let with_page = is_true(s.attr("useBgFill")) && s.child("blipFill").is_none() && !s.child("spPr").is_some_and(|p| p.children.iter().any(|f| f.name.ends_with("Fill")));
        let (mut still, mut in_group) = (false, false);
        let mut runs = None;
        let mut fill = match s.child("blipFill") {
            Some(b) => match self.single_fill(b, None, bbox, rels) {
                Some(None) => {
                    let mut d = vec![];
                    let outside = b.child("blip").and_then(ooxml::outside::named).and_then(|i| rels.get(i)).filter(|r| r.external).map(|r| ooxml::outside::label(&r.target));
                    render::stub(&mut d, self.m.fonts, g.x, g.y, g.w, g.h, outside.as_deref().unwrap_or(ooxml::word("Imagen no compatible")));
                    o.cmds.append(&mut d);
                    return;
                }
                r => tinted(r.flatten(), s),
            },
            None => {
                let mut r = None;
                // A gradient or a picture turns with its shape unless it says otherwise.
                let level = |n: &Node| matches!(&*n.name, "gradFill" | "blipFill") && n.attr("rotWithShape").is_some_and(|v| !is_true(Some(v)));
                let bbox_of = |n: Option<&Node>| if n.is_some_and(level) { around(&g) } else { bbox };
                for (i, p) in sp.iter().enumerate() {
                    let own = if i == 0 { rels.clone() } else if i == 1 && h1.is_some() { layout.as_ref().map_or(rels.clone(), |d| d.rels.clone()) } else { master.as_ref().map_or(rels.clone(), |d| d.rels.clone()) };
                    let way = p.children.iter().find(|n| n.name.ends_with("Fill"));
                    r = self.fill(p, None, bbox_of(way), &own);
                    if r.is_some() {
                        still = way.is_some_and(level);
                        in_group = way.is_some_and(|n| n.is("grpFill"));
                        runs = way.filter(|_| i == 0).and_then(|f| look::Runs::of(s, f));
                        break;
                    }
                }
                match (r, style("fillRef")) {
                    _ if with_page => self.page_paint(&g),
                    (Some(r), _) => r,
                    (None, Some((i, n))) if i > 0 => {
                        let c = self.theme.color_dml(n);
                        let f = self.format("fillStyleLst", i - 1).cloned();
                        still = f.as_ref().is_some_and(level);
                        f.and_then(|f| self.single_fill(&f, c, bbox_of(Some(&f)), rels)).flatten().or(c.map(|c| Paint::Solid(c, 1.)))
                    }
                    _ => None,
                }
            }
        };
        if let (Some(Paint::Rectangular { m, focus, stops }), Some(r)) = (&mut fill, &runs) {
            // It neither turns nor is mirrored with its shape.
            (*m, *focus) = r.over(around(&g), stops);
            still = true;
        }
        if let (Some(Paint::Radial { stops, .. }), Some(r)) = (&mut fill, &runs) {
            let m = r.oval(around(&g), stops);
            fill = Some(Paint::Oval { m, stops: std::mem::take(stops) });
            still = true;
        }
        let level_picture = still && matches!(fill, Some(Paint::Image { .. }));
        if let (Some(Paint::Image { m, .. }), true) = (&mut fill, (g.fh || g.fv) && !with_page && !level_picture) {
            if g.fh {
                (m[4], m[0]) = (2. * g.x + g.w - m[4], -m[0]);
            }
            if g.fv {
                (m[5], m[3]) = (2. * g.y + g.h - m[5], -m[3]);
            }
        }
        let lns: Vec<&Node> = sp.iter().filter_map(|p| p.child("ln")).collect();
        let mut stroke = self.stroke(&lns, style("lnRef").map(|(i, n)| (i, self.theme.color_dml(n))));
        let measured = stroke.zip(measure::of(s)).map(|(t, look)| {
            let ends = [(g.fh, g.fv), (!g.fh, !g.fv)].map(|(x, y)| (g.x + if x { g.w } else { 0. }, g.y + if y { g.h } else { 0. }));
            let (line, around) = measure::lay_out(ends[0], ends[1], g.rotation, t.thickness, t.color, self.m.layers.scale, &look, (measure::letters(s), measure::words(s)), self.m.fonts);
            if let Some(p) = v.first_mut() {
                (p.contours, p.curves) = (line, vec![]);
            }
            around
        });
        let curved = along::read(s, &v).filter(|_| self.m.flat != Some(s.id));
        let line = stroke;
        if curved.as_ref().is_some_and(|c| c.hides) {
            (fill, stroke) = (None, None);
        }
        let mut d = Batch::default();
        // Blurred, letters and shapes still show where they were when they are taken out of the page.
        let effects = if self.m.layers.no_marks { Default::default() } else { self.effects(&sp, s) };
        let shadow = self.shadow(&sp, s, g.rotation);
        if let Some(q) = shadow.filter(|_| fill.is_some() || stroke.is_some()) {
            // Through a picture with no background, the shadow is of what is seen of it.
            let seen = fill.as_ref().filter(|p| matches!(p, Paint::Image { .. }) && sp.first().and_then(|p| p.path(&["blipFill", "tile"])).is_none()).map(|p| if level_picture { unturned(p.clone(), &g) } else { p.clone() });
            if !seen.is_some_and(|p| q.of_picture(&v, &p, stroke, g.rotation, &mut self.m.effects, &mut d.cmds)) {
                // An open line has no inside, whatever colour its style gives it.
                q.draw(&v, fill.is_some() && v.iter().any(|t| t.fill), stroke, g.rotation, &mut self.m.effects, &mut d.cmds);
            }
            effects.soften(0, &mut self.m.effects, &mut d.cmds);
        }
        let body = d.cmds.len();
        let of_group = sp.first().and_then(|p| p.child("grpFill")).and(self.group_fill.as_ref()).map(|g| &g.node).filter(|n| n.is("pattFill"));
        let pattern = sp.first().and_then(|p| p.child("pattFill")).or(of_group).and_then(|f| hatch::of_pattern(f.attr("prst")?, self.theme.color_alpha(f.child("fgClr")?, None)?.0, s));
        if self.m.edit {
            let picture = s.child("blipFill").or_else(|| sp.first()?.child("blipFill"));
            self.look = Look {
                shadow,
                shine: shadow::Shine { glow: effects.glow, soft: effects.soft, mirror: effects.mirror.is_some() },
                corner: shadow::corner(geo, g.w, g.h).filter(|_| !s.is("cxnSp")),
                transparency: fill.as_ref().map(|f| 1. - match f {
                    Paint::Solid(_, a) | Paint::Image { alpha: a, .. } => *a,
                    Paint::Tiled(t) => t.alpha,
                    Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. } | Paint::Rectangular { stops, .. } => stops.first().map_or(1., |s| s.2),
                }),
                crop: picture.map(shadow::crop),
                line: look::line(stroke),
                fill: look::fill(fill.as_ref(), sp.first().copied(), pattern.as_ref(), |n| self.theme.color_dml(n)),
                keep_ratio: keeps_ratio(s),
            };
        }
        let gradient = matches!(fill, Some(Paint::Linear { .. } | Paint::Radial { .. } | Paint::Oval { .. } | Paint::Rectangular { .. }));
        if let Some(p) = fill.take_if(|_| gradient && !with_page && !in_group) {
            // It is mirrored with its shape, turned or not, unless LibreOffice made it.
            let mut f = Figure { contours: vec![], fill: Some(p), stroke: None };
            if runs.is_none() && (g.fh || g.fv) {
                f.transform(&|p| (if g.fh { 2. * g.x + g.w - p.0 } else { p.0 }, if g.fv { 2. * g.y + g.h - p.1 } else { p.1 }));
            }
            fill = f.fill.map(|p| if still { unturned(p, &g) } else { p });
        }
        let odf = layers::odf_ext(s);
        let out_of_step = odf.and_then(|e| hatch::step(e.attr("tile")?));
        let tiled = self.tiled(&sp, fill.as_ref(), out_of_step, if level_picture { around(&g) } else { [g.x, g.y, g.w, g.h] }).map(|p| if level_picture { unturned(p, &g) } else { p });
        if level_picture {
            fill = fill.map(|p| unturned(p, &g));
        }
        let tips = odf.and_then(|e| e.attr("tips"));
        // LibreOffice draws the line of a picture around it.
        let rim = stroke.filter(|_| s.is("pic") && odf.is_some_and(|o| o.attr("rim").is_some())).map_or(0., |t| t.thickness / 2.);
        // Over a pattern or a picture there are no shades to paint.
        let plain = tiled.is_none() && !matches!(fill, Some(Paint::Image { .. }));
        let stubs = odf.and_then(|_| arrowheads::stubs(s));
        for mut t in v.into_iter().filter(|t| plain || t.shade == 0. || t.line) {
            if let Some(b) = stubs {
                arrowheads::elbow(&mut t.contours, b);
            }
            let lines = pattern.as_ref().filter(|_| t.fill).map(|h| (h, t.contours.clone()));
            let straight = t.contours.len() == 1 && t.contours[0].0.len() == 4 && geo.is_none_or(|g| g.attr("prst") == Some("rect"));
            let re = if t.fill { fill.clone().map(|f| t.shaded(f)) } else { None };
            let tr = stroke.filter(|_| t.line);
            let re = match &tiled {
                Some(p) if t.fill && t.shade == 0. => Some(p.clone()),
                _ => re,
            };
            let mut outline = None;
            // The common case takes the fast path.
            match (re, straight) {
                (Some(Paint::Solid(c, a)), true) if a >= 1. && tr.is_none() => d.cmds.push(solid_box(&g, c)),
                (Some(Paint::Image { data, clip, m, alpha, look }), true) if alpha >= 1. && look.is_plain() && m == [g.w, 0., 0., g.h, g.x, g.y] => {
                    d.cmds.push(Command::Image { x: g.x, y: g.y, w: g.w, h: g.h, data, clip });
                    if tr.is_some() {
                        d.cmds.push(Command::Figure(Box::new(Figure { contours: grown(t.contours, &g, rim), fill: None, stroke: tr })));
                    }
                }
                (None, _) if tr.is_none() => {}
                (re, _) => {
                    if let Some(tr) = &tr {
                        arrowheads::draw(&lns, tips, &mut t.contours, tr, re.is_none(), &mut d.cmds);
                    }
                    // The outline goes over the lines of a hatch.
                    let over = tr.filter(|_| lines.is_some() || rim > 0.);
                    outline = over.map(|s| Command::Figure(Box::new(Figure { contours: grown(t.contours.clone(), &g, rim), fill: None, stroke: Some(s) })));
                    if over.is_none() || re.is_some() {
                        d.cmds.push(Command::Figure(Box::new(Figure { contours: t.contours, fill: re, stroke: tr.filter(|_| over.is_none()) })));
                    }
                }
            }
            if let Some((h, c)) = lines {
                hatch::lines_turned(&c, h, g.rotation, (g.x + g.w / 2., g.y + g.h / 2.), &mut d.cmds);
            }
            d.cmds.extend(outline);
        }
        if let Some(k) = odf.and_then(|e| e.attr("leans")).and_then(|k| k.parse::<f32>().ok()).filter(|k| k.abs() <= 20. && s.is("pic")) {
            d.lean(body, k, g.y + g.h / 2.);
        }
        d.cmds.extend(measured.into_iter().flatten());
        if effects != effects::Effects::default() && d.cmds.len() > body {
            effects.inner(body, &mut self.m.effects, &mut d.cmds);
            effects.soften(body, &mut self.m.effects, &mut d.cmds);
            effects::glow(&effects, body, &mut self.m.effects, &mut d);
        }
        if let Some(target) = s.children.first().and_then(|n| n.child("cNvPr")).and_then(|c| c.child("hlinkClick")).and_then(|h| link::target(h, rels)) {
            d.links.push(PageLink { turn: 0., bbox, target });
        }
        let real = s.child("txBody");
        let with_text = real.is_some_and(|t| t.all_items("p").any(|p| p.find("t").is_some_and(|t| !t.text.is_empty()) || p.child("fld").is_some() || p.children.iter().any(|r| ooxml::math_run::of_node(r).is_some())));
        // When editing, every shape accepts text even if it has none.
        let editable = self.m.edit && (s.is("sp") || s.is("cxnSp") && !measure::is_measure(s));
        let fake = (editable && real.is_none()).then(|| Node::read(b"<txBody><bodyPr anchor='ctr'/><p><pPr algn='ctr'/></p></txBody>").unwrap_or_default());
        // Only to be seen, an empty placeholder says what goes there, apart from the page.
        let asks = !self.m.edit && !with_text && real.is_some() && ph.as_ref().is_some_and(|p| sample_text_es(p.0).is_some());
        let kept = asks.then(|| (std::mem::take(&mut d), self.background));
        let mut recorded = None;
        let mut track = vec![];
        // Already, before its text, which stays level.
        let mut turned = false;
        if let Some(tx) = real.filter(|_| with_text || editable || asks).or(fake.as_ref()) {
            let mut lists: Vec<&Node> = layers.iter().filter_map(|c| c.path(&["txBody", "lstStyle"])).collect();
            let own = lists.len();
            let styles = master.as_ref().and_then(|p| p.node.child("txStyles"));
            let which = match kind.map(family) {
                Some("title") => "titleStyle",
                Some("body") => "bodyStyle",
                _ => "otherStyle",
            };
            let def = self.m.default.clone();
            if kind.is_some() {
                lists.extend(styles.and_then(|e| e.child(which)));
            }
            lists.extend(&def);
            if kind.is_none() {
                lists.extend(styles.and_then(|e| e.child(which)));
            }
            let mut bodies: Vec<&Node> = layers.iter().filter_map(|c| c.path(&["txBody", "bodyPr"])).collect();
            if real.is_none() {
                bodies.extend(tx.child("bodyPr"));
            }
            let color = style("fontRef").and_then(|(_, n)| self.theme.color_dml(n)).map(|c| (own, c));
            // Upside down, the letters are turned over; they are never seen in a mirror.
            let over = g.fv && s.child("txXfrm").is_none() && !geo.and_then(|g| g.attr("prst")).is_some_and(ooxml::shapes::is_line);
            let h = Inheritance { lists, bodies, color, bold: None, over };
            // In SmartArt the text brings its own box.
            let bbox = match s.child("txXfrm").and_then(position) {
                Some(t) => {
                    let t = step.carries(t);
                    [t.x, t.y, t.w, t.h]
                }
                None => match geo.filter(|g| g.is("custGeom")).and_then(|g| geometry::custom_text_area(g, g_size.0, g_size.1)) {
                    Some([l, t, r, b]) => [bbox[0] + l, bbox[1] + t, r - l, b - t],
                    None => text_box(geo, bbox),
                },
            };
            // Of a shape turned over, on its other side.
            let bbox = if s.child("txXfrm").is_some() {
                bbox
            } else {
                let [x, y, w, h] = bbox;
                [if g.fh { 2. * g.x + g.w - x - w } else { x }, if g.fv { 2. * g.y + g.h - y - h } else { y }, w, h]
            };
            if let Some(Paint::Solid(c, _)) = fill {
                self.background = c;
            }
            // The label of a connector is read level, whichever way it goes.
            let upright = !asks && g.rotation != 0. && (h.bodies.iter().find_map(|b| b.attr("upright")).is_some_and(|v| is_true(Some(v))) || geo.and_then(|g| g.attr("prst")).is_some_and(|p| p.contains("Connector") && ooxml::shapes::is_line(p)));
            let bbox = if upright {
                d.rotate(g.x + g.w / 2., g.y + g.h / 2., g.rotation);
                level_box(bbox, g)
            } else {
                bbox
            };
            turned = upright;
            let rotation = if upright { 0. } else { g.rotation };
            let before = std::mem::replace(&mut self.rels, rels.clone());
            let begin = d.cmds.len();
            let shape = self.m.flat != Some(s.id);
            let warp = fontwork::of_bodies(&h.bodies).filter(|_| shape);
            // Inside its margins, and not over the whole shape.
            let stretched = (warp.is_none() && shape && fontwork::is_stretched(s)).then(|| text::inside(&h.bodies, bbox));
            let (warp, area) = match stretched {
                _ if curved.is_some() => (Some(Default::default()), [g.x, g.y, g.w, g.h]),
                Some(area) => (Some((render::fontwork::STRETCH.to_string(), vec![])), area),
                None => (warp, [g.x, g.y, g.w, g.h]),
            };
            self.m.block = text::Block::of(s);
            self.m.even_lines = layers::odf_ext(s).is_some_and(|e| e.attr("even").is_some());
            let height = match &warp {
                Some(w) => {
                    // Its text is laid out flat as well, for the cursor, but not drawn.
                    let mut flat = Batch::default();
                    let height = self.text(tx, &h, bbox, &mut flat, true);
                    (d.checkpoints, d.pars) = (std::mem::take(&mut flat.checkpoints), std::mem::take(&mut flat.pars));
                    let own = shadow.filter(|_| fill.is_none() && stroke.is_none());
                    self.fontwork(tx, &h, w, area, own, curved.as_ref().map(|c| (c, line.filter(|_| c.outline))), layers::odf_ext(s).and_then(|e| e.attr("warped")).unwrap_or(""), &mut d);
                    if self.m.layers.no_marks {
                        d.boxed(begin);
                    }
                    height
                }
                None => self.text(tx, &h, bbox, &mut d, true),
            };
            // Without fill or line, the letters are what casts it.
            if let Some(q) = shadow.filter(|_| fill.is_none() && stroke.is_none()) {
                shadow::of_text(&q, begin, self.background, rotation, &mut d);
            }
            if fill.is_none() && stroke.is_none() && d.cmds.len() > begin {
                effects::Effects { bevel: None, ..effects }.inner(begin, &mut self.m.effects, &mut d.cmds);
                effects::glow(&effects, begin, &mut self.m.effects, &mut d);
            }
            // Blurred letters can be told: not in what is going to be redacted.
            if warp.is_none() && !self.m.layers.no_marks && d.cmds.len() > begin {
                effects::glow(&self.letters(tx), begin, &mut self.m.effects, &mut d);
            }
            if editable || asks {
                recorded = Some(TextView { body: real.map_or(0, |t| t.id), bbox, frame: text::frame(&h.bodies), height, scale: self.m.text_scale.0, reduction: self.m.text_scale.1, upright, ..Default::default() });
                if let (false, Some(t)) = (with_text, ph.map(|p| p.0).and_then(sample_text)) {
                    // The sample text, with the font that typed text would have.
                    let mut n = tx.clone();
                    n.children.retain(|h| h.is("p") || h.is("bodyPr") || h.is("lstStyle"));
                    if let Some(p) = n.children.iter_mut().find(|h| h.is("p")) {
                        let mut rpr = p.child("endParaRPr").cloned().unwrap_or_default();
                        rpr.name = "rPr".into();
                        p.children.retain(|h| h.is("pPr"));
                        let mut x = Node::default();
                        x.name = "t".into();
                        x.text = t.into();
                        let mut r = Node::default();
                        r.name = "r".into();
                        r.children = vec![rpr, x];
                        p.children.push(r);
                        let mut e = Batch::default();
                        let ed = std::mem::take(&mut self.m.edit);
                        self.text(&n, &h, bbox, &mut e, true);
                        self.m.edit = ed;
                        track = e.cmds;
                    }
                }
            }
            self.rels = before;
            self.m.even_lines = false;
        }
        if let Some(k) = kept {
            (d, self.background) = k;
        }
        if d.cmds.len() > body && !turned {
            effects.reflect(body, g.rotation, &mut self.m.effects, &mut d.cmds);
        }
        if g.rotation != 0. && !turned {
            d.rotate(g.x + g.w / 2., g.y + g.h / 2., g.rotation);
            let mut e = Batch { cmds: std::mem::take(&mut track), ..Default::default() };
            e.rotate(g.x + g.w / 2., g.y + g.h / 2., g.rotation);
            track = e.cmds;
        }
        // Over the link of the whole picture: the last one at a place counts.
        if let Some(m) = s.is("pic").then(|| s.child("nvPicPr")?.child("cNvPr")).flatten().and_then(ooxml::image_map::ImageMap::read) {
            d.links.extend(m.links(g.w, g.h, g.rotation, [g.fh, g.fv]).into_iter().rev().map(|([x, y, w, h], target)| PageLink { turn: 0., bbox: [g.x + x, g.y + y, w, h], target }));
        }
        if self.m.edit || asks || !self.shapes.is_empty() {
            self.last = Some((g, recorded, track));
        }
        o.put(d);
    }

    fn chart(&mut self, part: String) -> Option<Arc<ooxml::chart::Chart>> {
        if let Some((_, g)) = self.m.charts.get(&part).filter(|c| c.0 == self.theme.colors) {
            return Some(g.clone());
        }
        let p = self.m.q.chart(&part).ok()?;
        let mut g = ooxml::chart::read(&p, &self.theme);
        // On a slide, with no background stated, what is underneath shows.
        if p.child("spPr").is_none_or(|s| s.child("solidFill").is_none()) {
            g.area.fill = ooxml::chart::AxisLine::None;
        }
        g.font.color.get_or_insert(self.theme.colors[0]);
        if self.m.charts.len() >= MAX_CHARTS {
            self.m.charts.clear();
        }
        let g = Arc::new(g);
        self.m.charts.insert(part, (self.theme.colors, g.clone()));
        Some(g)
    }
    fn frame(&mut self, s: &Node, rels: &Arc<Relationships>, step: Step, depth: usize, o: &mut Batch) {
        let Some(g) = s.child("xfrm").and_then(position).map(|g| step.carries(g)) else { return };
        if g.rotation == 0. {
            self.upright(s, g, rels, step, depth, o);
            return;
        }
        // Those of a page that has been turned: drawn upright, and turned over the centre of what is seen.
        let mut d = Batch::default();
        let h = self.upright(s, g, rels, step, depth, &mut d).unwrap_or(g.h);
        d.rotate(g.x + g.w / 2., g.y + h / 2., g.rotation);
        o.put(d);
    }
    /// What is in a frame, without its turn. Of a table, how tall it is.
    fn upright(&mut self, s: &Node, g: TextPos, rels: &Arc<Relationships>, step: Step, depth: usize, o: &mut Batch) -> Option<f32> {
        let d = s.path(&["graphic", "graphicData"])?;
        if let Some(t) = d.child("tbl") {
            return Some(self.table(t, rels, [g.x, g.y, g.w, g.h], o));
        }
        let target = |n: &Node, k: &str| n.rel(k).and_then(|i| rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone());
        if let Some(gr) = d.child("chart").and_then(|c| target(c, "id")).and_then(|p| self.chart(p)) {
            self.m.warnings.extend(gr.warnings.iter().cloned());
            o.cmds.extend(render::charts::draw(&gr, g.x, g.y, g.w, g.h, self.m.fonts));
            return None;
        }
        // SmartArt: PowerPoint saves the finished drawing alongside.
        if let Some(r) = d.child("relIds") {
            let of = |i: &str| rels.get(i).filter(|r| !r.external).map(|r| r.target.clone());
            if let Some(a) = ooxml::smartart::read(r, &mut self.m.diagrams, &mut |p| self.m.q.part(p).ok(), &of, (g.w, g.h)) {
                let own = a.part.map_or(rels.clone(), |p| Arc::new(self.m.q.relationships(&p)));
                self.tree(&a.tree, &own, Step { x: g.x, y: g.y, ..Step::IDENTITY }, true, depth + 1, o);
                return None;
            }
        }
        // Embedded object: its image, where the object is. The place it says of its own may not be
        // that: it is not changed by every program that moves the object.
        if let Some(p) = d.find("pic") {
            let mut p = p.clone();
            let place = s.child("xfrm").cloned();
            if let (Some(x), Some(place)) = (p.children.iter_mut().find(|c| c.is("spPr")).and_then(|c| c.children.iter_mut().find(|c| c.is("xfrm"))), place) {
                x.children = place.children;
            }
            self.shape(&p, rels, step, o);
            return None;
        }
        if let Some(p) = zoom::picture(s) {
            self.shape(&p, rels, step, o);
            return None;
        }
        if d.find("oleObj").is_none() {
            self.m.warnings.insert("objeto incrustado, no visible".into());
        }
        render::stub(&mut o.cmds, self.m.fonts, g.x, g.y, g.w, g.h, ooxml::word("Objeto no compatible"));
        None
    }
}

/// Translates the interface strings this crate draws (the prompts below); the app sets it.
pub static TRANSLATE: std::sync::OnceLock<fn(&'static str) -> &'static str> = std::sync::OnceLock::new();

/// What is shown in an empty placeholder while editing.
fn sample_text(kind: &str) -> Option<&'static str> {
    let s = sample_text_es(kind)?;
    Some(TRANSLATE.get().map_or(s, |t| t(s)))
}
fn sample_text_es(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "title" | "ctrTitle" => "Haz clic para añadir un título",
        "subTitle" => "Haz clic para añadir un subtítulo",
        "body" | "obj" => "Haz clic para añadir texto",
        "pic" | "clipArt" => "Haz clic para añadir una imagen",
        "chart" => "Haz clic para añadir un gráfico",
        "tbl" => "Haz clic para añadir una tabla",
        "media" => "Haz clic para añadir audio o vídeo",
        _ => return None,
    })
}

/// Where the text fits in shapes that are not a rectangle.
/// Where the box of a text that does not turn with its shape ends up: closer to a quarter turn
/// than to none, lying the other way.
fn level_box([x, y, w, h]: [f32; 4], g: TextPos) -> [f32; 4] {
    let (sin, cos) = g.rotation.to_radians().sin_cos();
    let (cx, cy) = (g.x + g.w / 2., g.y + g.h / 2.);
    let (dx, dy) = (x + w / 2. - cx, y + h / 2. - cy);
    let (px, py) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
    let (w, h) = if sin.abs() > cos.abs() { (h, w) } else { (w, h) };
    [px - w / 2., py - h / 2., w, h]
}
fn adjust_value(geo: &Node, k: &str) -> Option<f32> {
    geo.child("avLst")?.all_items("gd").find(|d| d.attr("name") == Some(k))?.attr("fmla")?.strip_prefix("val ")?.trim().parse().ok().filter(|x: &f32| x.is_finite())
}
/// The box where the text of a shape goes.
fn text_box(geo: Option<&Node>, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let Some(g) = geo else { return [x, y, w, h] };
    let [l, t, r, b] = render::presets::text_box(g.attr("prst").unwrap_or("rect"), &|k| adjust_value(g, k), w, h);
    [x + l, y + t, r - l, b - t]
}

/// The shapes recorded inside a group that is turned, where they end up. `cmds` are its
/// orders before turning, which leaves out the crops.
fn turn_recorded(v: &mut [ShapeView], g: TextPos, cmds: &[Command]) {
    if g.rotation == 0. {
        return;
    }
    let (sin, cos) = g.rotation.to_radians().sin_cos();
    let (cx, cy) = (g.x + g.w / 2., g.y + g.h / 2.);
    let place = |b: &mut [f32; 4]| {
        let (x, y) = (b[0] + b[2] / 2. - cx, b[1] + b[3] / 2. - cy);
        (b[0], b[1]) = (cx + x * cos - y * sin - b[2] / 2., cy + x * sin + y * cos - b[3] / 2.);
    };
    let is_crop = |c: &Command| matches!(c, Command::Clip { .. } | Command::EndClip);
    // How many crops there are before each order.
    let mut gone = vec![];
    if !quarters(g.rotation) && cmds.iter().any(is_crop) {
        gone.push(0);
        gone.extend(cmds.iter().scan(0, |n, c| {
            *n += is_crop(c) as usize;
            Some(*n)
        }));
    }
    let shift = |r: &mut (usize, usize)| {
        let less = |i: usize| i - gone.get(i).or(gone.last()).copied().unwrap_or(0);
        *r = (less(r.0), less(r.1));
    };
    for f in v {
        place(&mut f.bbox);
        f.rotation += g.rotation;
        shift(&mut f.commands);
        for p in &mut f.paragraphs {
            place(&mut p.2);
            shift(&mut p.1);
        }
    }
}

/// Theme with the colours in the order the master's map says.
fn with_map(t: &Theme, m: Option<&Node>) -> Theme {
    let mut r = t.clone();
    if let Some(m) = m {
        for (i, k) in ["tx1", "bg1", "tx2", "bg2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"].iter().enumerate() {
            if let Some(c) = m.attr(k).and_then(|n| t.by_name(n)) {
                r.colors[i] = c;
            }
        }
        r.unmapped = t.colors.first_chunk().copied();
    }
    r
}

/// What is read once to be able to draw single slides.
#[derive(Default)]
pub struct Reader {
    pub cache: Cache,
    pub width: f32,
    pub height: f32,
    /// Size of the next slide drawn, if it is another one.
    pub(crate) page: Option<(f32, f32)>,
    pub first: i64,
    /// Hidden and locked layers of a drawing.
    pub layers: LayerState,
    /// A fontwork shape whose text is being edited, drawn flat.
    pub flat: Option<u32>,
    /// Groups being edited from inside, for the next drawing.
    pub(crate) scope: Vec<u32>,
    /// The next slide drawn records also the shapes inside groups.
    pub(crate) every: bool,
    /// How many slides there are.
    pub total: usize,
}
impl Reader {
    pub(crate) fn says(&self) -> Says {
        self.cache.says
    }
    /// Forgets a master, layout or theme read before, because it was edited.
    pub(crate) fn forget(&mut self, part: &str) {
        let k = part.trim_start_matches('/').to_ascii_lowercase();
        self.cache.parts.retain(|n, _| n.trim_start_matches('/').to_ascii_lowercase() != k);
        self.cache.charts.remove(part);
    }
    /// Pictures that are no longer in the package. Those made from others are known by where they were.
    pub(crate) fn forget_pictures(&mut self, gone: &std::collections::HashSet<String>) {
        self.cache.images.retain(|n, _| !gone.contains(&n.trim_start_matches('/').to_ascii_lowercase()) && !n.starts_with("0x"));
    }
    pub fn new(q: &mut Package, x: &Node, rels: &Relationships) -> Reader {
        let mid = |k: &str, d: f32| x.child("sldSz").map(|s| emu(s, k)).filter(|v| *v > 1.).unwrap_or(d).min(5000.);
        let tables = rels.values().find(|r| r.kind == "tableStyles").and_then(|r| q.xml(&r.target).ok()).map(Arc::new);
        let marked = |uri: &str| x.child("extLst").is_some_and(|l| l.all_items("ext").any(|e| e.attr("uri") == Some(uri)));
        let (font_lines, greatest_gap) = (marked("urn:rustyoffice:lines"), marked("urn:rustyoffice:gaps"));
        let cache = Cache { font_lines, greatest_gap, default: x.child("defaultTextStyle").cloned(), tables, own_fonts: embedded::Table::new(x, rels), ..Default::default() };
        Reader { cache, width: mid("cx", 960.), height: mid("cy", 540.), page: None, first: x.num::<i64>("firstSlideNum").unwrap_or(1), layers: LayerState::of_presentation(x), flat: None, scope: vec![], every: false, total: 0 }
    }
    /// The colours of a slide, as it names them.
    pub(crate) fn theme(&mut self, q: &mut Package, f: &mut Fonts, x: &Node, rels: Relationships) -> Theme {
        let mut m = Engine::with_cache(q, f, &mut self.cache, false);
        let p = Arc::new(Part { node: x.clone(), rels: Arc::new(rels) });
        let t = surroundings(&mut m, &p).4;
        m.save(&mut self.cache);
        t
    }
    /// Draws a slide from its tree. When editing, records its shapes.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, q: &mut Package, f: &mut Fonts, x: Node, rels: Relationships, i: usize, edit: bool, only: Option<u32>) -> (Page, Vec<ShapeView>, Vec<String>) {
        q.refresh();
        let mut m = Engine::with_cache(q, f, &mut self.cache, edit);
        m.only = only;
        m.flat = self.flat;
        m.total = self.total;
        m.layers = self.layers.clone();
        if edit {
            m.scope = std::mem::take(&mut self.scope);
            m.every = std::mem::take(&mut self.every);
        }
        let (width, height) = self.page.take().unwrap_or((self.width, self.height));
        let mut page_idx = Page { width, height, ..Default::default() };
        page_idx.commands.push(Command::Rect { x: 0., y: 0., w: width, h: height, color: 0xFFFFFF });
        let p = Arc::new(Part { node: x, rels: Arc::new(rels) });
        let shapes = single(&mut m, &p, self.first + i as i64, &mut page_idx);
        let warnings = m.save(&mut self.cache).into_iter().collect();
        (page_idx, shapes, warnings)
    }
    /// Whether the layout or the master of a slide with those relationships has shapes that are only for the
    /// printer or only for the screen.
    pub(crate) fn behind_says_where(&mut self, q: &mut Package, f: &mut Fonts, rels: Relationships) -> bool {
        let mut m = Engine::with_cache(q, f, &mut self.cache, false);
        let slide = Part { node: Node::default(), rels: Arc::new(rels) };
        let layout = m.of_kind(&slide, "slideLayout");
        let master = layout.as_ref().and_then(|d| m.of_kind(d, "slideMaster"));
        let any = [layout, master].iter().flatten().any(|p| layers::says_where(&p.node));
        m.save(&mut self.cache);
        any
    }
}

pub fn open(p: &Path, fonts: &mut Fonts, advance: &mut dyn FnMut(Vec<Page>)) -> Result<Presentation, Error> {
    read(&mut Package::open(p)?, fonts, advance)
}
pub fn read(q: &mut Package, fonts: &mut Fonts, advance: &mut dyn FnMut(Vec<Page>)) -> Result<Presentation, Error> {
    let primary = q.primary()?;
    let x = q.xml(&primary)?;
    if !x.is("presentation") {
        return Err(Error::Corrupt("no es una presentación".into()));
    }
    let rels = q.relationships(&primary);
    let macros = q.names().any(|n| n.ends_with("vbaproject.bin"));
    let mut l = Reader::new(q, &x, &rels);
    let document = (l.width, l.height);
    let mut m = Engine::with_cache(q, fonts, &mut l.cache, false);
    m.layers = l.layers.clone();
    m.total = x.child("sldIdLst").map_or(0, |l| l.all_items("sldId").count());
    if macros {
        m.warnings.insert("las macros no se ejecutan; se conservan al guardar en este formato".into());
    }
    let mut r = Presentation { scale: l.layers.scale, margins: l.layers.margins, pages: vec![], hidden_items: vec![], sections: vec![], notes: vec![], notes_page: Default::default(), comments: vec![], warnings: vec![], transitions: vec![], advances: vec![], unfilled: vec![], clips: vec![], says: Says::default() };
    let ids: Vec<(String, (f32, f32))> = x.child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).filter_map(|s| Some((rels.get(s.rel("id")?)?.target.clone(), edit::page_size::of_sld_id(s).unwrap_or(document)))).take(5000).collect();
    let sids: Vec<Option<&str>> = x.child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).filter(|s| s.rel("id").is_some_and(|i| rels.contains_key(i))).take(5000).map(|s| s.attr("id")).collect();
    r.sections = edit::sections::starts(&x, &sids);
    let mut repeats = ooxml::Repeats::default();
    let mut damaged = false;
    for (i, (d, (width, height))) in ids.iter().enumerate() {
        let (width, height) = (*width, *height);
        let mut page_idx = Page { width, height, ..Default::default() };
        page_idx.commands.push(Command::Rect { x: 0., y: 0., w: width, h: height, color: 0xFFFFFF });
        let part = if repeats.too_many(d) { None } else { m.part(d, false) };
        let Some(p) = part else {
            m.warnings.insert(format!("la diapositiva {} está dañada", i + 1));
            r.pages.push(page_idx);
            r.hidden_items.push(false);
            r.notes.push(Notes::from(""));
            r.comments.push(Default::default());
            r.transitions.push(Default::default());
            r.advances.push(None);
            continue;
        };
        r.hidden_items.push(matches!(p.node.attr("show"), Some("0" | "false")));
        r.notes.push(notes(&mut m, &p));
        r.comments.push(if p.rels.values().any(|r| r.kind == "comments") { Arc::new(edit::comments::read(m.q, &p.rels, &rels)) } else { Default::default() });
        r.transitions.push(transition::read(&p.node));
        damaged |= edit::mend::out_of_order(&p.node);
        r.advances.push(transition::advance(&p.node));
        let mut asking = single(&mut m, &p, l.first + i as i64, &mut page_idx);
        let picture = |f: &ShapeView| page_idx.commands.get(f.commands.0..f.commands.1).is_some_and(|c| c.iter().any(|c| matches!(c, Command::Image { .. })));
        asking.retain(|f| !f.track.is_empty() || f.framed || picture(f));
        if !asking.is_empty() {
            asking.iter_mut().enumerate().for_each(|(k, f)| f.id = k as u32);
            r.unfilled.push((i, asking));
        }
        let clips = edit::media::read_clips(m.q, d, &p.rels);
        if !clips.is_empty() {
            r.clips.push((i, clips));
        }
        r.pages.push(page_idx);
        // Something to see as soon as possible.
        if i == 0 && ids.len() > 1 {
            advance(r.pages.clone());
        }
    }
    r.warnings = m.save(&mut l.cache).into_iter().collect();
    r.says = l.says();
    if damaged {
        r.warnings.insert(0, edit::mend::DAMAGED.into());
    }
    if q.cut {
        r.warnings.insert(0, ooxml::CUT.into());
    }
    if r.notes.iter().any(|n| !n.text.is_empty()) {
        r.notes_page = notes_page::of_package(q);
    }
    Ok(r)
}

fn notes(m: &mut Engine, p: &Part) -> Notes {
    let Some(d) = p.rels.values().find(|r| r.kind == "notesSlide").map(|r| r.target.clone()) else { return Notes::from("") };
    let Ok(n) = m.q.xml(&d) else { return Notes::from("") };
    notes::read(&n, &mut || notes::theme_of(m.q, &d))
}

/// Whether it is a master, its layout, its master, its theme, and the colours it is drawn with.
#[allow(clippy::type_complexity)]
fn surroundings(m: &mut Engine, p: &Arc<Part>) -> (bool, Option<Arc<Part>>, Option<Arc<Part>>, Option<Arc<Part>>, Theme) {
    // A layout or a master is drawn as a slide of its own, to edit it: its placeholders are shapes.
    let (is_layout, is_master) = (p.node.is("sldLayout"), p.node.is("sldMaster"));
    let layout = if is_layout || is_master { None } else { m.of_kind(p, "slideLayout") };
    let master = if is_master {
        Some(p.clone())
    } else if is_layout {
        m.of_kind(p, "slideMaster")
    } else {
        layout.as_ref().and_then(|d| m.of_kind(d, "slideMaster"))
    };
    let theme = master.as_ref().and_then(|t| m.of_kind(t, "theme"));
    let base = theme.as_ref().map(|t| Theme::read(&t.node)).unwrap_or_default();
    let own = |n: Option<&Node>| n.and_then(|n| n.path(&["clrMapOvr", "overrideClrMapping"])).cloned();
    let mapping = own(Some(&p.node)).or_else(|| own(layout.as_ref().map(|d| &d.node))).or_else(|| master.as_ref().and_then(|p| p.node.child("clrMap")).cloned());
    let theme_color = with_map(&base, mapping.as_ref());
    (is_master, layout, master, theme, theme_color)
}
fn single(m: &mut Engine, p: &Arc<Part>, number: i64, page_idx: &mut Page) -> Vec<ShapeView> {
    let (is_master, layout, master, theme, theme_color) = surroundings(m, p);
    let blank = theme_color.colors[1];
    m.slide = Some(p.clone());
    let mut l = Slide { m, theme: theme_color, styles: theme, master: master.clone(), layout: layout.clone(), rels: p.rels.clone(), number, background: blank, shapes: vec![], last: None, look: Look::default(), group_fill: None, page_fill: None, cells: vec![] };
    let mut o = Batch::default();
    let bbox = [0., 0., page_idx.width, page_idx.height];
    // Background: that of the slide, the layout or the master.
    let layers: Vec<&Arc<Part>> = [Some(p), layout.as_ref(), master.as_ref().filter(|_| !is_master)].into_iter().flatten().collect();
    let background = layers.iter().find_map(|c| Some((c.node.path(&["cSld", "bg"])?, c.rels.clone())));
    if let Some((b, rels)) = background {
        let f = if let Some(b) = b.child("bgPr") {
            l.fill(b, None, bbox, &rels).flatten()
        } else if let Some(r) = b.child("bgRef") {
            let c = l.theme.color_dml(r);
            let i = r.num::<usize>("idx").unwrap_or(0);
            let n = if i > 1000 { l.format("bgFillStyleLst", i - 1001) } else if i > 0 { l.format("fillStyleLst", i - 1) } else { None }.cloned();
            let from_theme = l.styles.as_ref().map_or(rels, |t| t.rels.clone());
            n.and_then(|n| l.single_fill(&n, c, bbox, &from_theme)).flatten().or(c.map(|c| Paint::Solid(c, 1.)))
        } else {
            None
        };
        // The page is paper: what is seen through its colour is white.
        let f = match f {
            Some(Paint::Solid(c, alpha)) => Some(Paint::Solid(ooxml::theme::mix(0xFFFFFF, c, alpha as f64), 1.)),
            f => f,
        };
        let painted = f.clone();
        l.page_fill.clone_from(&f);
        match f {
            Some(Paint::Solid(c, _)) => {
                l.background = c;
                page_idx.commands[0] = Command::Rect { x: 0., y: 0., w: page_idx.width, h: page_idx.height, color: c };
            }
            Some(Paint::Image { data, clip, m, alpha, look }) if alpha >= 1. && look.is_plain() && m[0] > 0. && m[3] > 0. => o.cmds.push(Command::Image { x: m[4], y: m[5], w: m[0], h: m[3], data, clip }),
            Some(f) => {
                if let Some(stops) = f.stops() {
                    l.background = render::figure::color_at(stops, 0.5).0;
                }
                o.cmds.push(Command::Figure(Box::new(Figure { contours: vec![(vec![(0., 0.), (page_idx.width, 0.), (page_idx.width, page_idx.height), (0., page_idx.height)], true)], fill: Some(f), stroke: None })));
            }
            None => {}
        }
        // Repeated over the page, or with the lines of a hatch, as in a shape.
        let page = vec![(vec![(0., 0.), (page_idx.width, 0.), (page_idx.width, page_idx.height), (0., page_idx.height)], true)];
        let hatch = b.child("bgPr").and_then(|b| {
            let f = b.child("pattFill")?;
            hatch::exactly(f.attr("prst")?, l.theme.color_alpha(f.child("fgClr")?, None)?.0, layers::own_ext(b))
        });
        if let Some(h) = hatch {
            hatch::lines(&page, &h, &mut o.cmds);
        } else if let Some(v) = b.child("bgPr").and_then(|b| l.tiled(&[b], painted.as_ref(), None, bbox)) {
            o.cmds.clear();
            l.page_fill = Some(v.clone());
            o.cmds.push(Command::Figure(Box::new(Figure { contours: page, fill: Some(v), stroke: None })));
        }
    }
    let background = l.background;
    let ve = |n: &Node| !matches!(n.attr("showMasterSp"), Some("0" | "false"));
    let from_master = ve(&p.node) && layout.as_ref().is_none_or(|d| ve(&d.node));
    for (c, allowed, marc) in [(master.as_ref().filter(|_| !is_master), from_master, false), (layout.as_ref(), ve(&p.node), false), (Some(p), true, true)] {
        let Some(c) = c.filter(|_| allowed && (marc || l.m.only.is_none())) else { continue };
        l.background = background;
        if let Some(a) = c.node.path(&["cSld", "spTree"]) {
            l.tree(a, &c.rels, Step::IDENTITY, marc, 0, &mut o);
        }
    }
    page_idx.commands.push(Command::Clip { x: 0., y: 0., w: page_idx.width, h: page_idx.height });
    let base = page_idx.commands.len();
    page_idx.commands.append(&mut o.cmds);
    page_idx.commands.push(Command::EndClip);
    (page_idx.texts, page_idx.links) = (o.texts, o.links);
    let mut shapes = std::mem::take(&mut l.shapes);
    for f in &mut shapes {
        f.commands = (f.commands.0 + base, f.commands.1 + base);
        for m in &mut f.paragraphs {
            m.1 = (m.1 .0 + base, m.1 .1 + base);
        }
    }
    shapes
}

#[cfg(test)]
mod tile_tests {
    use super::*;

    #[test]
    fn a_pattern_covers_the_background_too() {
        let with = |prst: &str, more: &str| {
            let mut q = template::fresh();
            let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
            let bg = format!("<p:cSld><p:bg><p:bgPr><a:pattFill prst=\"{prst}\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr><a:bgClr><a:srgbClr val=\"FFFFFF\"/></a:bgClr></a:pattFill><a:effectLst/>{more}</p:bgPr></p:bg>");
            assert!(x.contains("<p:cSld>"), "{x}");
            q.set("ppt/slides/slide1.xml", x.replacen("<p:cSld>", &bg, 1).into_bytes());
            let mut e = edit::Editor::from_package(q).unwrap();
            e.draw(0, &mut Fonts::default()).unwrap().0.commands
        };
        let commands = |prst: &str| with(prst, "");
        let tiles: Vec<usize> = commands("lgCheck").iter().filter_map(|c| if let Command::Figure(f) = c { if let Some(Paint::Tiled(t)) = &f.fill { Some(t.places().count()) } else { None } } else { None }).collect();
        assert!(tiles.len() == 1 && tiles[0] > 100, "{tiles:?}");
        assert!(commands("ltUpDiag").len() > commands("solid").len());
        // With the lines of ODF as far apart as they say, which are fewer.
        let (usual, exact) = (commands("ltUpDiag").len(), with("ltUpDiag", "<p:extLst><p:ext uri=\"urn:rustyoffice:odf\"><ro:odf xmlns:ro=\"urn:rustyoffice:odf\" hatch=\"30 360000 1\"/></p:ext></p:extLst>").len());
        assert!(exact * 3 < usual && exact > commands("solid").len(), "{exact} {usual}");
    }
    /// The page is paper: through its colour what is seen is white, and so is a shape filled with it.
    #[test]
    fn a_background_seen_through_is_over_white() {
        let mut q = template::fresh();
        let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        let bg = "<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"3366CC\"><a:alpha val=\"30000\"/></a:srgbClr></a:solidFill><a:effectLst/></p:bgPr></p:bg>";
        let shape = figure(9, 100, "<a:prstGeom prst=\"rect\"/>", "<a:p/>").replacen("<p:sp>", "<p:sp useBgFill=\"1\">", 1);
        q.set("ppt/slides/slide1.xml", x.replacen("<p:cSld>", bg, 1).replacen("</p:spTree>", &format!("{shape}</p:spTree>"), 1).into_bytes());
        let v = edit::Editor::from_package(q).unwrap().draw(0, &mut Fonts::default()).unwrap().0.commands.clone();
        assert!(matches!(v[0], Command::Rect { color: 0xC2D1F0, .. }), "{:?}", v[0]);
        assert!(v.iter().any(|c| matches!(c, Command::Rect { x: 100., color: 0xC2D1F0, .. })), "{v:?}");
    }
    fn drawn(shapes: &str) -> (Vec<Command>, Vec<ShapeView>) {
        let (p, v) = with(shapes).draw(0, &mut Fonts::default()).unwrap();
        (p.commands.clone(), v.clone())
    }
    fn with(shapes: &str) -> edit::Editor {
        let mut q = template::fresh();
        let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        q.set("ppt/slides/slide1.xml", x.replacen("</p:spTree>", &format!("{shapes}</p:spTree>"), 1).into_bytes());
        edit::Editor::from_package(q).unwrap()
    }
    /// A shape of 200 x 100 points at `x`.
    fn figure(id: u32, x: u32, pr: &str, text: &str) -> String {
        format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"F{id}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm>{pr}</p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{text}</p:txBody></p:sp>", x * 12_700)
    }

    /// As PowerPoint's Designer writes them: over the whole slide, with a colour in their style that is not seen.
    #[test]
    fn a_shape_filled_with_the_background() {
        let style = "<p:style><a:lnRef idx=\"0\"><a:srgbClr val=\"00FF00\"/></a:lnRef><a:fillRef idx=\"1\"><a:srgbClr val=\"00FF00\"/></a:fillRef><a:effectRef idx=\"0\"><a:srgbClr val=\"00FF00\"/></a:effectRef><a:fontRef idx=\"minor\"><a:srgbClr val=\"00FF00\"/></a:fontRef></p:style>";
        let shape = |attr: &str, xfrm: &str, own: &str| figure(9, 100, &format!("<a:prstGeom prst=\"rect\"/>{own}"), "<a:p/>").replacen("<p:sp>", &format!("<p:sp{attr}>"), 1).replacen("<a:xfrm>", &format!("<a:xfrm{xfrm}>"), 1).replacen("</p:spPr>", &format!("</p:spPr>{style}"), 1);
        let fill = |bg: &str, shape: &str| {
            let mut q = template::fresh();
            let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
            let bg = if bg.is_empty() { "<p:cSld>".into() } else { format!("<p:cSld><p:bg><p:bgPr>{bg}<a:effectLst/></p:bgPr></p:bg>") };
            q.set("ppt/slides/slide1.xml", x.replacen("<p:cSld>", &bg, 1).replacen("</p:spTree>", &format!("{shape}</p:spTree>"), 1).into_bytes());
            let mut e = edit::Editor::from_package(q).unwrap();
            let (p, v) = e.draw(0, &mut Fonts::default()).unwrap();
            let s = v.last().unwrap();
            p.commands[s.commands.0..s.commands.1].iter().find_map(|c| match c {
                Command::Figure(f) => f.fill.clone(),
                Command::Rect { color, .. } => Some(Paint::Solid(*color, 1.)),
                _ => None,
            })
        };
        let red = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";
        let solid = |p: Option<Paint>| if let Some(Paint::Solid(c, _)) = p { c & 0xFF_FFFF } else { panic!("{p:?}") };
        let with = " useBgFill=\"1\"";
        assert_eq!([solid(fill(red, &shape(with, "", ""))), solid(fill("", &shape(with, "", ""))), solid(fill(red, &shape("", "", "")))], [0xFF0000, 0xFFFFFF, 0x00FF00]);
        // What the shape says of itself goes first.
        assert_eq!(solid(fill(red, &shape(with, "", "<a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill>"))), 0x0000FF);
        // A gradient goes on from the slide to the shape, whichever way the shape is turned.
        let grad = "<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst><a:lin ang=\"0\" scaled=\"0\"/></a:gradFill>";
        for turn in ["", " rot=\"5400000\"", " rot=\"2700000\" flipH=\"1\""] {
            let Some(Paint::Linear { a, b, .. }) = fill(grad, &shape(with, turn, "")) else { panic!("{turn}") };
            assert!(a.0.abs() < 0.5 && (b.0 - 960.).abs() < 0.5 && (a.1 - b.1).abs() < 0.5, "{turn}: {a:?} {b:?}");
        }
    }

    #[test]
    fn a_group_gradient_spans_the_group() {
        let half = |id, x| figure(id, x, "<a:prstGeom prst=\"rect\"/><a:grpFill/>", "<a:p/>");
        let group = |fill: &str| format!("<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"90\" name=\"G\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"5080000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"5080000\" cy=\"1270000\"/></a:xfrm>{fill}</p:grpSpPr>{}{}</p:grpSp>", half(91, 0), half(92, 200));
        let paints = |x: &str| drawn(x).0.into_iter().filter_map(|c| if let Command::Figure(f) = c { f.fill } else { None }).collect::<Vec<_>>();
        let v = paints(&group("<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst><a:lin ang=\"0\" scaled=\"0\"/></a:gradFill>"));
        let ends: Vec<(f32, f32)> = v.iter().filter_map(|p| if let Paint::Linear { a, b, .. } = p { Some((a.0, b.0)) } else { None }).collect();
        assert!(ends.len() == 2 && ends.iter().all(|e| e.0.abs() < 0.1 && (e.1 - 400.).abs() < 0.1), "{ends:?}");
        // Without a fill in the group, they have none.
        assert!(!paints(&group("")).iter().any(|p| matches!(p, Paint::Linear { .. })));
    }

    #[test]
    fn formulas_text_area_and_right_margin() {
        let geometry = "<a:custGeom><a:avLst/><a:gdLst><a:gd name=\"m\" fmla=\"*/ w 1 2\"/></a:gdLst><a:ahLst/><a:cxnLst/><a:rect l=\"m\" t=\"t\" r=\"r\" b=\"vc\"/><a:pathLst><a:path><a:moveTo><a:pt x=\"m\" y=\"t\"/></a:moveTo><a:lnTo><a:pt x=\"r\" y=\"b\"/></a:lnTo><a:lnTo><a:pt x=\"l\" y=\"b\"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill>";
        let (c, v) = drawn(&figure(91, 0, geometry, "<a:p><a:r><a:t>a</a:t></a:r></a:p>"));
        let top = c.iter().find_map(|c| if let Command::Figure(f) = c { f.contours.first().map(|c| c.0[0]) } else { None }).unwrap();
        assert!((top.0 - 100.).abs() < 0.1 && top.1.abs() < 0.1, "{top:?}");
        let area = v.last().unwrap().text.as_ref().unwrap().bbox;
        assert!(area[0] >= 100. && area[2] <= 100. && area[3] <= 50., "{area:?}");
        // The margin makes the lines shorter: more of them.
        let height = |m: u32| drawn(&figure(91, 0, "<a:prstGeom prst=\"rect\"/>", &format!("<a:p><a:pPr marR=\"{m}\"/><a:r><a:t>some words that fit in two lines or so</a:t></a:r></a:p>"))).1.last().unwrap().text.as_ref().unwrap().height;
        assert!(height(1_270_000) > height(0) * 1.4);
    }
    #[test]
    fn text_goes_where_each_shape_has_it() {
        let area = |geo: &str| drawn(&figure(91, 0, geo, "<a:p><a:r><a:t>a</a:t></a:r></a:p>")).1.last().unwrap().text.as_ref().unwrap().bbox;
        let whole = area("<a:prstGeom prst=\"rect\"/>");
        // The one of a pentagon goes down to its base, and starts under its point.
        let a = area("<a:prstGeom prst=\"pentagon\"/>");
        assert!(a[1] > whole[1] + 20. && (a[1] + a[3] - whole[1] - whole[3]).abs() < 0.1 && a[2] < whole[2] - 60., "{a:?} {whole:?}");
        // And the one of rounded corners goes with them.
        let r = |v: u32| area(&format!("<a:prstGeom prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val {v}\"/></a:avLst></a:prstGeom>"));
        assert!(r(50_000)[0] > r(10_000)[0] + 8., "{:?} {:?}", r(50_000), r(10_000));
    }
    #[test]
    fn centred_text_that_does_not_wrap_goes_out_by_both_sides() {
        let body = |wrap: &str| figure(91, 0, "<a:prstGeom prst=\"rect\"/>", "<a:p><a:r><a:t>many words that are far longer than their own shape is</a:t></a:r></a:p>").replace("<a:bodyPr", &format!("<a:bodyPr wrap=\"{wrap}\" anchorCtr=\"1\""));
        let left = |x: &str| drawn(x).0.iter().filter_map(|c| if let Command::Text { x, .. } = c { Some(*x) } else { None }).fold(f32::MAX, f32::min);
        assert!(left(&body("none")) < -10., "{}", left(&body("none")));
        assert!(left(&body("square")) >= 0.);
    }
    /// Where LibreOffice puts a text that does not wrap (`odf::slides::frame`): measured there.
    #[test]
    fn a_text_that_does_not_wrap_begins_where_libreoffice_says() {
        let left = |frame: &str, align: &str, centred: u8, text: &str| {
            let x = figure(91, 0, "<a:prstGeom prst=\"rect\"/>", &format!("<a:p><a:pPr algn=\"{align}\"/><a:r><a:t>{text}</a:t></a:r></a:p>")).replace("<a:bodyPr", &format!("<a:bodyPr wrap=\"none\" lIns=\"0\" rIns=\"0\" anchorCtr=\"{centred}\""));
            let x = if frame.is_empty() { x } else { x.replacen("<p:nvPr/>", &format!("<p:nvPr><p:extLst><p:ext uri=\"urn:rustyoffice:odf\"><o:odf xmlns:o=\"urn:rustyoffice:odf\" frame=\"{frame}\"/></p:ext></p:extLst></p:nvPr>"), 1) };
            assert!(frame.is_empty() || x.contains(frame), "{x}");
            let (c, s) = drawn(&x);
            let (a, b) = c.iter().filter_map(|c| if let Command::Text { x, size, shape, .. } = c { Some((*x, *x + shape.width * size)) } else { None }).fold((f32::MAX, f32::MIN), |t, v| (t.0.min(v.0), t.1.max(v.1)));
            let [x, _, w, _] = s.last().unwrap().bbox;
            (a - x, x + w - b)
        };
        let (long, near) = ("many words that are far longer than their own shape is", |a: f32, b: f32| (a - b).abs() < 1.5);
        for (state, align, centred) in [("r0", "r", 0), ("c1", "ctr", 1), ("c0", "ctr", 0)] {
            let at = |k: &str, text: &str| left(&format!("mn{state}10;1 1;{k}"), align, centred, text);
            for text in [long, "No"] {
                assert!(near(at("draw:textarea-horizontal-align=left", text).0, 0.), "{align} {text}");
                assert!(near(at("draw:textarea-horizontal-align=right", text).1, 0.), "{align} {text}");
            }
            assert!(near(at("fo:text-align=start", long).0, 0.) && near(at("fo:text-align=right", long).1, 0.), "{align}");
            let (a, b) = at("fo:text-align=center", long);
            assert!(a < -10. && near(a, b), "{align}: {a} {b}");
            // One that fits is where its paragraphs say.
            assert_eq!(at("fo:text-align=start", "No"), left("", align, centred, "No"));
            // And so is one with another alignment since then.
            assert_eq!(left("mnl010;1 1;fo:text-align=start", align, centred, long), left("", align, centred, long));
        }
    }
    #[test]
    fn text_in_a_box_narrower_than_its_margins_keeps_them() {
        let place = |align: &str, centred: u8| {
            let x = figure(91, 0, "<a:prstGeom prst=\"rect\"/>", &format!("<a:p><a:pPr algn=\"{align}\"/><a:r><a:t>No</a:t></a:r></a:p>")).replace("<a:bodyPr", &format!("<a:bodyPr wrap=\"none\" lIns=\"3810000\" rIns=\"3810000\" anchorCtr=\"{centred}\""));
            let (c, s) = drawn(&x);
            let at = c.iter().filter_map(|c| if let Command::Text { x, .. } = c { Some(*x) } else { None }).fold(f32::MAX, f32::min);
            (at - s.last().unwrap().bbox[0], s.last().unwrap().bbox[2])
        };
        // Three hundred points from its side; centred, in the middle of the box.
        assert!((place("l", 0).0 - 300.).abs() < 1., "{:?}", place("l", 0));
        let (right, w) = place("r", 0);
        assert!((w - 340. ..w - 300.).contains(&right), "{right} {w}");
        for (align, centred) in [("l", 1), ("ctr", 0), ("ctr", 1)] {
            let (at, w) = place(align, centred);
            assert!((w / 2. - 40. ..w / 2.).contains(&at), "{align} {centred}: {at} {w}");
        }
    }
    #[test]
    fn text_in_a_box_lower_than_its_margins_is_as_in_libreoffice() {
        let place = |anchor: &str, inset: u32| {
            let x = figure(91, 0, "<a:prstGeom prst=\"rect\"/>", "<a:p><a:r><a:t>No</a:t></a:r></a:p>").replace("<a:bodyPr", &format!("<a:bodyPr wrap=\"none\" tIns=\"{inset}\" bIns=\"{inset}\" anchor=\"{anchor}\""));
            let (c, s) = drawn(&x);
            (c.iter().find_map(|c| if let Command::Text { y, .. } = c { Some(*y) } else { None }).unwrap(), s.last().unwrap().bbox[3])
        };
        // The box between the two margins is turned over: above it starts where the one below ends.
        for (anchor, side) in [("t", 1.), ("ctr", 0.), ("b", -1.)] {
            let ((plain, h), (y, _)) = (place(anchor, 0), place(anchor, 3_810_000));
            assert!(h < 300. && (y - plain - side * (h - 300.)).abs() < 0.1, "{anchor}: {plain} {y} {h}");
        }
    }
    /// How far to the right a margin and an indent (hundredths of a millimetre) move the first line of a
    /// centred block, measured in LibreOffice 26.8.
    #[test]
    fn a_centred_block_with_indents_falls_where_in_libreoffice() {
        let left = |m: f64, i: f64| {
            let x = figure(91, 0, "<a:prstGeom prst=\"rect\"/>", &format!("<a:p><a:pPr marL=\"{}\" indent=\"{}\"/><a:r><a:t>Uno</a:t></a:r></a:p>", m * 360., i * 360.)).replace("<a:bodyPr", "<a:bodyPr wrap=\"none\" anchorCtr=\"1\"");
            drawn(&x).0.iter().find_map(|c| if let Command::Text { x, .. } = c { Some(*x as f64 * 2540. / 72.) } else { None }).unwrap()
        };
        for (m, i, wanted) in [(1000., 0., 500.), (1000., -1000., -1000.), (1500., -500., 0.), (3000., -2000., -1500.), (0., 1000., 1000.), (1000., 1000., 2000.), (500., 2500., 2750.)] {
            let moved = left(m, i) - left(0., 0.);
            assert!((moved - wanted).abs() < 30., "{m} {i}: {moved}, {wanted}");
        }
    }
    const GRADIENT: &str = "<a:prstGeom prst=\"rect\"/><a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst><a:path path=\"rect\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path></a:gradFill>";

    #[test]
    fn a_rectangular_gradient_goes_out_to_the_four_sides() {
        let (c, _) = drawn(&figure(91, 0, GRADIENT, ""));
        let mut px = vec![0xFFFFFFu32; 200 * 100];
        render::Painter::default().paint(&mut render::Canvas::new(&mut px, 200, 100), &c, 1., 0., 0.);
        let blue = |x: usize, y: usize| (px[y * 200 + x] & 255) as i32;
        // All of a side has the last colour, and half of the way out, half of it, along both axes.
        for p in [(1, 50), (198, 50), (100, 1), (100, 98), (1, 1), (198, 98)] {
            assert!(blue(p.0, p.1) > 245, "{p:?}: {}", blue(p.0, p.1));
        }
        for p in [(50, 50), (150, 50), (100, 25), (100, 75), (50, 30), (150, 70)] {
            assert!((blue(p.0, p.1) - 128).abs() < 6, "{p:?}: {}", blue(p.0, p.1));
        }
        assert!(blue(100, 50) < 6);
    }
    /// A glow is a blurred picture of the letters where they were: a page to be redacted has none.
    #[test]
    fn a_page_to_be_redacted_has_no_effects() {
        let mut f = Fonts::default();
        let text = "<a:p><a:r><a:t>El contrato de Ana</a:t></a:r></a:p>";
        let filled = "<a:prstGeom prst=\"ellipse\"/><a:solidFill><a:srgbClr val=\"00AA00\"/></a:solidFill>";
        for (geo, effect) in [("<a:prstGeom prst=\"rect\"/>", "<a:glow rad=\"127000\"><a:srgbClr val=\"FF0000\"/></a:glow>"), (filled, "<a:glow rad=\"127000\"><a:srgbClr val=\"FF0000\"/></a:glow>"), (filled, "<a:softEdge rad=\"63500\"/>"), (filled, "<a:innerShdw blurRad=\"63500\" dist=\"50800\" dir=\"2700000\"><a:srgbClr val=\"000000\"/></a:innerShdw>"), (filled, "<a:reflection stA=\"50000\" endPos=\"50000\" dist=\"12700\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\" rotWithShape=\"0\"/>"), ("<a:prstGeom prst=\"rect\"/>", "<a:reflection stA=\"50000\" endPos=\"50000\" dist=\"12700\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\" rotWithShape=\"0\"/>")] {
            let mut e = with(&figure(91, 0, &format!("{geo}<a:effectLst>{effect}</a:effectLst>"), text));
            let pictures = |p: &Page| p.commands.iter().filter(|c| matches!(c, Command::Figure(g) if matches!(g.fill, Some(Paint::Image { .. })))).count();
            assert_eq!(pictures(&e.page(0, &mut f).unwrap()), 1, "{effect}");
            let p = e.unmarked(0, &mut f).unwrap();
            assert_eq!(pictures(&p), 0, "{effect}");
            assert!(p.commands.iter().any(|c| matches!(c, Command::Text { .. })));
            assert_eq!(pictures(&e.page(0, &mut f).unwrap()), 1, "only that once");
        }
    }
    /// Its width, its height and its pixels, drawn over black and over white as the screen does.
    fn pixels_of(d: &Arc<Vec<u8>>) -> (usize, usize, Vec<u32>) {
        let (w, h, _) = render::canvas::image_size(d).unwrap();
        let c = [Command::Image { x: 0., y: 0., w: w as f32, h: h as f32, data: d.clone(), clip: [0.; 4] }];
        let s = render::sprite::sprite(&mut Default::default(), &c, 1., 0., 0., [0, 0, w as i32, h as i32]).unwrap();
        (s.w, s.h, s.px)
    }
    /// The edge of a bevel is lighter on the side of the light and darker on the other, also when the shape turns.
    #[test]
    fn a_bevel_has_a_light_side_and_a_dark_one() {
        let sides = |more: &str, solid: &str| {
            let geo = format!("<a:prstGeom prst=\"rect\"/><a:solidFill><a:srgbClr val=\"808080\"/></a:solidFill>{more}<a:sp3d>{solid}</a:sp3d>");
            let c = drawn(&figure(91, 0, &geo, "<a:p/>")).0;
            c.iter().filter_map(|c| match c {
                Command::Figure(f) => match &f.fill {
                    Some(Paint::Image { data, .. }) => Some(pixels_of(data)),
                    _ => None,
                },
                _ => None,
            }).map(|(w, h, px)| {
                // How light it is, and how dark.
                let at = |x: usize, y: usize| (px[y * w + x] >> 24) as i32 * if px[y * w + x] & 255 > 127 { 1 } else { -1 };
                [at(w / 2, 4), at(w - 5, h / 2), at(w / 2, h - 5), at(4, h / 2), at(w / 2, h / 2)]
            }).collect::<Vec<_>>()
        };
        let v = sides("", "<a:bevelT/>");
        // The light comes from above.
        assert!(v.len() == 1 && v[0][0] > 50 && v[0][2] < -50 && v[0][4] == 0, "{v:?}");
        let v = sides("<a:scene3d><a:camera prst=\"orthographicFront\"/><a:lightRig rig=\"threePt\" dir=\"r\"/></a:scene3d>", "<a:bevelT w=\"76200\"/>");
        assert!(v[0][1] > 50 && v[0][3] < -50, "{v:?}");
        for none in ["", "<a:bevelT w=\"0\" h=\"0\"/>", "<a:bevelT w=\"-5\"/>", "<a:bevelB/>"] {
            assert!(sides("", none).is_empty(), "{none}");
        }
        assert_eq!(sides("", "<a:bevelT w=\"99999999999999\" h=\"NaN\"/>").len(), 1);
    }
    #[test]
    fn effects_go_under_and_in_the_place_of_the_shape() {
        let effects = |e: &str| drawn(&figure(91, 0, &format!("<a:prstGeom prst=\"ellipse\"/><a:solidFill><a:srgbClr val=\"00AA00\"/></a:solidFill><a:effectLst>{e}</a:effectLst>"), "<a:p><a:r><a:t>a</a:t></a:r></a:p>")).0;
        let kinds = |c: &[Command]| c.iter().filter_map(|c| match c {
            Command::Figure(f) => Some(matches!(f.fill, Some(Paint::Image { .. }))),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(kinds(&effects("")), [false]);
        assert_eq!(kinds(&effects("<a:glow rad=\"127000\"><a:srgbClr val=\"FF0000\"/></a:glow>")), [true, false]);
        assert_eq!(kinds(&effects("<a:softEdge rad=\"63500\"/>")), [true]);
        // Over the shape, and under its letters; a reflection is of both, whatever its attributes.
        let inner = "<a:innerShdw blurRad=\"63500\" dist=\"50800\" dir=\"2700000\"><a:srgbClr val=\"000000\"/></a:innerShdw>";
        assert_eq!(kinds(&effects(inner)), [false, true]);
        let c = effects(inner);
        let picture = |c: &[Command]| c.iter().position(|c| matches!(c, Command::Figure(f) if matches!(f.fill, Some(Paint::Image { .. }))));
        let letters = |c: &[Command]| c.iter().position(|c| matches!(c, Command::Text { .. }));
        assert!(letters(&c) > picture(&c));
        let mirror = "<a:reflection stA=\"50000\" endPos=\"50000\" dist=\"12700\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\" rotWithShape=\"0\"/>";
        let c = effects(mirror);
        assert!(kinds(&c) == [false, true] && letters(&c) < picture(&c));
        for (a, b) in [("-100000", "NaN"), ("-100000", "100000"), ("-100000", "0"), ("50000", "-9999999999999999")] {
            assert_eq!(kinds(&effects(&mirror.replace(a, b))), [false], "{b}");
        }
        assert_eq!(kinds(&effects(&mirror.replace("-100000", "-99999999999999"))).len(), 2);
        // Of the letters, if there is nothing else.
        let c = drawn(&figure(91, 0, "<a:prstGeom prst=\"rect\"/><a:noFill/><a:effectLst><a:glow rad=\"63500\"><a:srgbClr val=\"FF0000\"/></a:glow></a:effectLst>", "<a:p><a:r><a:t>a</a:t></a:r></a:p>")).0;
        assert_eq!(kinds(&c), [true]);
        assert!(c.iter().position(|c| matches!(c, Command::Text { .. })) > c.iter().position(|c| matches!(c, Command::Figure(_))));
    }
    #[test]
    fn stacked_letters_go_down_and_columns_across() {
        let read = |way: &str, text: &str| {
            let s = figure(91, 0, "<a:prstGeom prst=\"rect\"/>", text).replace("<a:bodyPr/>", &format!("<a:bodyPr vert=\"{way}\"/>"));
            let (c, v) = drawn(&s);
            let letters: Vec<(String, f32, f32)> = c.iter().filter_map(|c| if let Command::Text { x, y, shape, rotation, .. } = c { assert_eq!(*rotation, 0.); Some((shape.text.to_string(), *x, *y)) } else { None }).collect();
            (letters, v.last().unwrap().text.clone().unwrap().checkpoints)
        };
        let two = "<a:p><a:r><a:t>ab</a:t></a:r></a:p><a:p><a:r><a:t>c</a:t></a:r></a:p>";
        let (l, points) = read("wordArtVert", two);
        let names: Vec<&str> = l.iter().map(|l| &*l.0).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert!((l[0].1 - l[1].1).abs() < 3. && l[1].2 > l[0].2 + 15. && l[2].1 > l[0].1 + 15. && l[2].2 == l[0].2, "{l:?}");
        // The cursor has a place at each one.
        assert_eq!(points.iter().map(|p| (p.para, p.begin, p.end)).collect::<Vec<_>>(), [(0, 0, 1), (0, 1, 2), (1, 0, 1)]);
        let (r, _) = read("wordArtVertRtl", two);
        assert!(r[2].1 < r[0].1 - 15., "{r:?}");
        // A word that does not fit under another one starts a column; one too long is cut.
        let (l, _) = read("wordArtVert", "<a:p><a:r><a:t>abc de\u{301}f</a:t></a:r></a:p>");
        assert_eq!(l.len(), 6);
        assert!(l[3].2 == l[0].2 && l[3].1 > l[0].1 && l[4].0 == "e\u{301}", "{l:?}");
        let (l, _) = read("wordArtVert", "<a:p><a:r><a:t>abcdefghi</a:t></a:r></a:p>");
        assert!(l.iter().all(|l| l.2 < 100.) && l[8].1 > l[0].1);
        assert_eq!(read("wordArtVert", "<a:p/>").1.len(), 1);
    }
    #[test]
    fn a_tiled_picture_covers_the_shape() {
        // A BMP of 40 x 20.
        let mut b = b"BM".to_vec();
        for n in [54u32 + 2400, 0, 54, 40, 40, 20, 1 | 24 << 16, 0, 2400, 0, 0, 0, 0] {
            b.extend(n.to_le_bytes());
        }
        b.resize(54 + 2400, 0);
        let fill = Paint::Image { data: Arc::new(b), clip: [0.; 4], m: [1., 0., 0., 1., 0., 0.], alpha: 1., look: Default::default() };
        let read = |x: &str| Node::read(x.as_bytes()).unwrap();
        let places = |x: &str, area: [f32; 4]| tiles(&read(x), &fill, area).map(|p| if let Paint::Tiled(t) = p { t.places().map(|m| [m[4], m[5], m[0], m[3]]).collect::<Vec<_>>() } else { panic!() });
        let v = places("<tile sx='100000' sy='100000' algn='tl'/>", [10., 10., 60., 20.]).unwrap();
        assert_eq!(v, [[10., 10., 30., 15.], [40., 10., 30., 15.], [10., 25., 30., 15.], [40., 25., 30., 15.]]);
        // From the other corner, the ones cut are on the left.
        let v = places("<tile sx='100000' sy='100000' algn='br'/>", [0., 0., 40., 15.]).unwrap();
        assert_eq!(v, [[-20., 0., 30., 15.], [10., 0., 30., 15.]]);
        // From the centre, half of what is left at each side.
        let v = places("<tile sx='100000' sy='100000' algn='ctr'/>", [0., 0., 40., 15.]).unwrap();
        assert_eq!(v, [[-25., 0., 30., 15.], [5., 0., 30., 15.], [35., 0., 30., 15.]]);
        // Every other one turned over, from the first one on.
        let v = places("<tile sx='100000' sy='100000' algn='ctr' flip='x'/>", [0., 0., 40., 15.]).unwrap();
        assert_eq!(v, [[5., 0., -30., 15.], [5., 0., 30., 15.], [65., 0., -30., 15.]]);
        let v = places("<tile sx='100000' sy='100000' algn='tl' flip='xy'/>", [10., 10., 60., 20.]).unwrap();
        assert_eq!(v, [[10., 10., 30., 15.], [70., 10., -30., 15.], [10., 40., 30., -15.], [70., 40., -30., -15.]]);
        // Too many.
        assert!(places("<tile sx='1000' sy='1000'/>", [0., 0., 500., 500.]).is_none());
    }
}

#[cfg(test)]
mod tests;
