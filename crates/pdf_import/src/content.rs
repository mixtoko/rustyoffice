//! Content streams (ISO 32000-2, 8 and 9): the operators played with a graphics state stack,
//! giving the text runs, paths and images of a page in page coordinates (points, y down).
use crate::clip::{self, Cut, Region};
use crate::color::{shading_color, Space};
use crate::embed::{Embed, Own, ANY, NONE};
use crate::file::File;
use crate::font::{Font, Glyph};
use crate::object::{Dict, Lexer, Obj, Stream, Tok};
use crate::shade::Shade;
use std::cell::RefCell;
use std::rc::Rc;

/// Most operators played on one page (forms included).
const MAX_OPS: usize = 5_000_000;
/// Deepest nesting of form XObjects.
const MAX_FORMS: usize = 12;
/// Deepest `q` stack.
const MAX_SAVES: usize = 256;
/// Most items on one page (the editor keeps 20,000 shapes of a slide; runs of text join into
/// fewer boxes).
pub const MAX_ITEMS: usize = 60_000;
/// Most bytes of text on one page.
const MAX_PAGE_TEXT: usize = 16 << 20;
/// Fonts kept for the whole document.
const MAX_FONTS: usize = 4096;

/// What a font read is kept by.
#[derive(Hash, PartialEq, Eq)]
pub enum FontKey {
    Object(u32),
    Direct(usize, Vec<u8>),
    None,
}

/// Work counted for each operator, besides the bytes of the content.
const OP_WORK: usize = 16;
/// Most segments in one path.
const MAX_SEGS: usize = 500_000;
/// Most times the cell of a pattern is drawn to fill something.
const MAX_TILES: f64 = 400.;
/// The same inside the cell of another one; deeper, it is a plain colour.
const MAX_INNER_TILES: f64 = 16.;
/// What a path may stick out of the box of the clip without being cut, in points.
const SLACK: f64 = 0.75;
/// Work counted for each cell of a pattern, besides what is drawn in it.
const TILE_WORK: usize = 512;
/// Most segments of paths on one page.
const MAX_PAGE_SEGS: usize = 2_000_000;
/// Most of them that are not in the file but come out of its clips, where one operator may give
/// thousands: on one page, and in all. Those of a clip painted through as it is count more on
/// their page: it is drawn each time.
const MAX_PAGE_MADE: usize = 240_000;
pub const MAX_MADE: usize = 600_000;
const SHARED_SEG: usize = 6;
/// Points of height of the sides of those that count as one more: drawing a path takes what its
/// sides cross, and those of a clip with many are short but in files made on purpose. The first
/// ones are free, for the clips that are a box.
const TALL_SEG: usize = 20;
const FREE_TALL: f64 = 3000.;
/// Things left out of a page for that from which no more are cut by a path.
const MAX_REFUSED: usize = 64;
/// Letters of Type 3 fonts drawn one by one as shapes, in the whole document.
const MAX_DRAWN: usize = 40_000;
const PLAIN: &str = "gradients become plain colours";
const CLIP: &str = "clipping is not exact";
/// The same of a pattern whose cell is not drawn: there may be anything in it.
pub const CELLS: &str = "patterns become plain colours";
/// Something that other programs may draw, and is not drawn here.
pub const LOST: &str = "part of the content is not drawn";
/// Whether something of what a page asks for is missing, and not only drawn in a simpler way.
pub fn loses(warning: &str) -> bool {
    !matches!(warning, PLAIN | CLIP | crate::annots::LINKS)
}

pub type M = [f64; 6];
pub const ID: M = [1., 0., 0., 1., 0., 0.];

/// `a` then `b`.
#[inline(always)]
pub fn mul(a: &M, b: &M) -> M {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]]
}
#[inline(always)]
pub fn apply(m: &M, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub rgb: u32,
    pub alpha: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f64,
    pub dash: Vec<f64>,
    pub cap: u8,
    pub join: u8,
}

#[derive(Debug)]
pub struct PathItem {
    /// Shared by all that is painted through the same clip.
    pub segs: Rc<Vec<Seg>>,
    pub fill: Option<Paint>,
    /// The gradient of the fill, with the transparency of `fill`.
    pub shade: Option<Rc<Shade>>,
    pub stroke: Option<Stroke>,
}

/// A cell repeated to fill something.
#[derive(Debug)]
struct Tile {
    data: Rc<Vec<u8>>,
    /// Its space to the page.
    m: M,
    bbox: [f64; 4],
    step: (f64, f64),
    resources: Option<Rc<Dict>>,
    /// For a cell without colours of its own.
    color: Option<u32>,
}

#[derive(Clone, Debug)]
enum Pattern {
    Shade(Rc<Shade>),
    Tile(Rc<Tile>),
}

#[derive(Debug, Clone)]
pub struct Run {
    /// Start of the baseline.
    pub x: f64,
    pub y: f64,
    /// Direction of the baseline, in radians clockwise from the x axis (y down).
    pub angle: f64,
    pub size: f64,
    /// Length of the advance.
    pub width: f64,
    pub text: String,
    pub font: Rc<Font>,
    pub paint: Paint,
    /// Length of the text up to its first space (the whole run if none).
    pub first_word: f64,
    /// The font made for the drawing with its letters (`embed::NONE`: an installed one).
    pub variant: u16,
    /// Its letters are also outlined, which makes them bold.
    pub strong: bool,
    /// The advances of its letters, and that of a space, at size 1.
    pub ems: f64,
    pub space: f64,
}

#[derive(Debug)]
pub struct ImageItem {
    /// The unit square to the page.
    pub m: M,
    pub stream: Rc<Stream>,
    /// Colour of a stencil mask.
    pub paint: Paint,
    /// Bounding box of the clip, if it cuts the image.
    pub clip: Option<[f64; 4]>,
    /// The path it shows through, if it is not a box; the picture is cut to `clip`.
    pub shape: Option<Rc<Vec<Seg>>>,
    /// Resources the image's colour space name may refer to.
    pub resources: Option<Rc<Dict>>,
}

#[derive(Debug)]
pub enum Item {
    Text(Run),
    Path(PathItem),
    Image(ImageItem),
    /// The text after it is not of the paragraphs before it.
    Break,
}

#[derive(Clone)]
struct State {
    ctm: M,
    fill_space: Rc<Space>,
    stroke_space: Rc<Space>,
    fill: Paint,
    stroke: Paint,
    width: f64,
    dash: Vec<f64>,
    cap: u8,
    join: u8,
    clip: Option<[f64; 4]>,
    /// What of the box shows, if not all.
    region: Option<Rc<Region>>,
    pattern: Option<Pattern>,
    font: Option<Rc<Font>>,
    own: Option<Rc<Own>>,
    size: f64,
    char_space: f64,
    word_space: f64,
    scale: f64,
    leading: f64,
    rise: f64,
    mode: i64,
}

/// How many letters of each kind there are.
#[derive(Clone, Copy, Default)]
pub struct Letters {
    pub all: usize,
    pub unknown: usize,
    pub lost: usize,
    pub replaced: usize,
}

pub struct Interp<'a> {
    f: &'a File,
    embed: &'a RefCell<Embed>,
    st: State,
    stack: Vec<State>,
    path: Vec<Seg>,
    start: (f64, f64),
    pending_clip: bool,
    tm: M,
    tlm: M,
    pub items: Vec<Item>,
    ops: usize,
    /// Segments of the items, and what `MAX_PAGE_MADE` counts.
    segs: usize,
    made: usize,
    refused: usize,
    text: usize,
    glyphs: Vec<Glyph>,
    pub warnings: Vec<&'static str>,
    /// Bounding box of the page, to drop what is entirely outside.
    page: [f64; 4],
    /// The space patterns are in: that of the page, or of the form.
    base: M,
    /// Patterns being drawn, one inside another.
    tiles: usize,
    /// A letter of a Type 3 font is being drawn, and it takes the colour of the text.
    drawing: bool,
    uncoloured: bool,
    /// Letters nobody says which they are, letters that are not in the file, letters of Type 3
    /// fonts seen with an installed one, and all of them.
    pub letters: Letters,
    /// Something asked to be multiplied with what is below it (a marker pen).
    pub multiplied: bool,
}

/// How much the sides of a path go up and down.
fn height(segs: &[Seg]) -> f64 {
    let (mut at, mut start, mut sum) = (0f64, 0f64, 0f64);
    for s in segs {
        let y = match *s {
            Seg::M(_, y) => {
                (at, start) = (y, y);
                y
            }
            Seg::L(_, y) | Seg::C(.., y) => y,
            Seg::Z => start,
        };
        sum += (y - at).abs();
        at = y;
    }
    sum
}

/// What that counts as segments (`TALL_SEG`), but for what there was before.
fn tall(segs: &[Seg], before: f64) -> usize {
    ((height(segs) - before - FREE_TALL).max(0.) as usize / TALL_SEG).min(MAX_PAGE_MADE + 1)
}

pub fn bbox_of(segs: &[Seg]) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in segs {
        match *s {
            Seg::M(x, y) | Seg::L(x, y) => add(x, y),
            Seg::C(a, bb, c, d, x, y) => {
                add(a, bb);
                add(c, d);
                add(x, y);
            }
            Seg::Z => {}
        }
    }
    (b[0] <= b[2]).then_some(b)
}
pub fn intersect(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}
fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Every part of the path ended with a line to its start.
fn close_all(segs: &mut Vec<Seg>) {
    if segs.iter().filter(|s| matches!(s, Seg::M(..))).count() > 1 {
        let old = std::mem::take(segs);
        for s in old {
            if matches!(s, Seg::M(..)) && !matches!(segs.last(), None | Some(Seg::Z)) {
                segs.push(Seg::Z);
            }
            segs.push(s);
        }
    }
    if !matches!(segs.last(), None | Some(Seg::Z)) {
        segs.push(Seg::Z);
    }
}

fn num(o: &Obj) -> f64 {
    o.as_f64().unwrap_or(0.)
}

impl State {
    /// How a page or an appearance starts.
    fn new(ctm: M, page: [f64; 4]) -> State {
        let black = Paint { rgb: 0, alpha: 1. };
        State {
            ctm,
            fill_space: Rc::new(Space::Gray),
            stroke_space: Rc::new(Space::Gray),
            fill: black,
            stroke: black,
            width: 1.,
            dash: vec![],
            cap: 0,
            join: 0,
            clip: Some(page),
            region: None,
            pattern: None,
            font: None,
            own: None,
            size: 0.,
            char_space: 0.,
            word_space: 0.,
            scale: 1.,
            leading: 0.,
            rise: 0.,
            mode: 0,
        }
    }
}

impl<'a> Interp<'a> {
    pub fn new(f: &'a File, embed: &'a RefCell<Embed>, ctm: M, page: [f64; 4]) -> Interp<'a> {
        Interp {
            f,
            embed,
            st: State::new(ctm, page),
            stack: vec![],
            path: vec![],
            start: (0., 0.),
            pending_clip: false,
            tm: ID,
            tlm: ID,
            items: vec![],
            ops: 0,
            segs: 0,
            made: 0,
            refused: 0,
            text: 0,
            glyphs: vec![],
            warnings: vec![],
            page,
            base: ctm,
            tiles: 0,
            drawing: false,
            uncoloured: false,
            letters: Default::default(),
            multiplied: false,
        }
    }

    fn push(&mut self, i: Item) {
        let segs = match &i {
            Item::Path(p) => Some(&p.segs),
            Item::Image(i) => i.shape.as_ref(),
            Item::Text(_) | Item::Break => None,
        };
        let n = segs.map_or(0, |s| s.len());
        if let Some(s) = segs.filter(|s| Rc::strong_count(s) > 1) {
            if !self.make(n, (n * SHARED_SEG).saturating_add(tall(s, 0.))) {
                return;
            }
        }
        if self.items.len() < MAX_ITEMS && self.segs + n <= MAX_PAGE_SEGS {
            self.segs += n;
            self.items.push(i);
        } else if !self.warnings.contains(&"too many objects") {
            self.warnings.push("too many objects");
        }
    }

    /// Counts segments that come out of a clip, as `page` in this one; `false` if they are too many.
    fn make(&mut self, n: usize, page: usize) -> bool {
        let mut e = self.embed.borrow_mut();
        let ok = self.made + page <= MAX_PAGE_MADE && e.clipped + n <= MAX_MADE;
        if ok {
            self.made += page;
            e.clipped += n;
        }
        drop(e);
        if !ok {
            self.refused += 1;
            self.warn("too many objects");
        }
        ok
    }

    /// Nothing else is painted through a path in this page.
    fn over(&self) -> bool {
        self.refused >= MAX_REFUSED && self.st.region.is_some()
    }

    fn warn(&mut self, w: &'static str) {
        if !self.warnings.contains(&w) {
            self.warnings.push(w);
        }
    }

    /// Plays a content stream with its resources.
    pub fn run(&mut self, content: &[u8], res: Option<&Rc<Dict>>, depth: usize) {
        if !self.f.spend(content.len()) {
            self.warn("too much work");
            return;
        }
        let mut l = Lexer::new(content, 0);
        let mut ops: Vec<Obj> = Vec::with_capacity(8);
        while let Some(t) = l.token() {
            match t {
                Tok::Keyword(k) => {
                    self.ops += 1;
                    if self.ops > MAX_OPS {
                        self.warn("too many operators");
                        return;
                    }
                    if !self.f.spend(OP_WORK) {
                        self.warn("too much work");
                        return;
                    }
                    if k == b"BI" {
                        self.inline_image(&mut l, res);
                    } else {
                        self.op(k, &ops, res, depth);
                    }
                    ops.clear();
                }
                // Here there are no references (`N G R`) to look for after a number.
                Tok::Obj(o) => {
                    if ops.len() < 64 {
                        ops.push(o);
                    } else {
                        self.warn(LOST);
                    }
                }
                t => {
                    if let Some(o) = l.object_from(t, 1) {
                        if ops.len() < 64 {
                            ops.push(o);
                        } else {
                            self.warn(LOST);
                        }
                    }
                }
            }
        }
    }

    /// `f` of the resource `name` of `kind`, read in place: a dictionary written in the
    /// resources may be large, and it is used again and again.
    fn res_with<T>(&self, res: Option<&Rc<Dict>>, kind: &[u8], name: &[u8], f: impl FnOnce(&Obj) -> T) -> Option<T> {
        let r = res?;
        let cat = self.f.resolve(r.get(kind)?);
        Some(f(cat.as_dict()?.get(name)?))
    }

    fn color(&self, space: &Space, ops: &[Obj]) -> u32 {
        let c: Vec<f64> = ops.iter().filter_map(|o| o.as_f64()).collect();
        space.rgb(&c)
    }

    /// A pattern by its name, and the colour for what cannot have it.
    fn pattern(&mut self, ops: &[Obj], res: Option<&Rc<Dict>>) -> (u32, Option<Pattern>) {
        const GREY: u32 = 0xC0C0C0;
        let Some(name) = ops.last().and_then(|o| o.as_name()) else { return (GREY, None) };
        let (f, base) = (self.f, self.base);
        // The colours given with it are for a cell without its own.
        let given: Vec<f64> = ops.iter().filter_map(|o| o.as_f64()).collect();
        let r = self.res_with(res, b"Pattern", name, |o| {
            let p = f.resolve(o);
            let d = p.as_dict()?;
            let m = crate::color::nums(d.get(b"Matrix"), f);
            let m = if m.len() == 6 && m.iter().all(|v| v.is_finite()) { mul(&[m[0], m[1], m[2], m[3], m[4], m[5]], &base) } else { base };
            if d.get(b"PatternType").and_then(|x| x.as_i64()) == Some(2) {
                let sh = d.get(b"Shading")?;
                let own = res.map(|r| &**r);
                return Some(match Shade::load(f, sh, own, &m) {
                    Some(s) => (s.middle(), Some(Pattern::Shade(Rc::new(s)))),
                    None => (shading_color(f, sh, own), None),
                });
            }
            let s = p.as_stream()?;
            let bb = crate::color::nums(d.get(b"BBox"), f);
            let [x0, y0, x1, y1] = bb[..] else { return None };
            let bbox = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
            let step = |k: &[u8], size: f64| d.get(k).and_then(|x| f.resolve(x).as_f64()).map(f64::abs).filter(|v| *v > 1e-6 && v.is_finite()).unwrap_or(size.max(1e-6));
            let color = (d.get(b"PaintType").and_then(|x| x.as_i64()) == Some(2)).then(|| match given.len() {
                1 => Space::Gray.rgb(&given),
                4 => Space::Cmyk.rgb(&given),
                3 => Space::Rgb.rgb(&given),
                _ => 0,
            });
            let t = Tile { data: f.decode_shared(o)?, m, bbox, step: (step(b"XStep", bbox[2] - bbox[0]), step(b"YStep", bbox[3] - bbox[1])), resources: d.get(b"Resources").and_then(|r| f.resources_of(s, r)).or(res.cloned()), color };
            Some((color.unwrap_or(GREY), Some(Pattern::Tile(Rc::new(t)))))
        });
        if matches!(r, Some(None)) {
            self.warn(LOST);
        }
        let r = r.flatten().unwrap_or((GREY, None));
        if r.1.is_none() {
            self.warn(PLAIN);
        }
        r
    }

    fn add_point(&mut self, s: Seg) {
        if self.path.len() < MAX_SEGS {
            self.path.push(s);
        } else {
            self.warn("too many objects");
        }
    }
    fn t(&self, x: f64, y: f64) -> (f64, f64) {
        apply(&self.st.ctm, x, y)
    }
    fn scale(&self) -> f64 {
        let m = &self.st.ctm;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }

    /// Adds a clipping path to the one there is.
    fn add_clip(&mut self, segs: &[Seg], b: [f64; 4]) {
        let clip = self.st.clip.map_or(b, |c| intersect(c, b));
        self.st.clip = Some(clip);
        if clip[0] >= clip[2] || clip[1] >= clip[3] {
            self.st.region = None;
            return;
        }
        let old = self.st.region.take();
        let new = if clip::as_box(segs).is_some() {
            match old {
                Some(r) if r.bbox[0] < clip[0] - 0.01 || r.bbox[1] < clip[1] - 0.01 || r.bbox[2] > clip[2] + 0.01 || r.bbox[3] > clip[3] + 0.01 => r.within(self.f, clip).map(Rc::new),
                Some(r) => Ok(r),
                None => return,
            }
        } else {
            Region::of(self.f, segs, clip, old.as_deref()).map(Rc::new)
        };
        match new {
            Ok(r) => {
                if r.rough {
                    self.warn(CLIP);
                }
                self.st.clip = Some(intersect(clip, r.bbox));
                self.st.region = Some(r);
            }
            // Nothing shows: a box of no size.
            Err(why) => {
                if !matches!(why, Cut::Nothing) {
                    self.warn(CLIP);
                    self.warn(LOST);
                }
                self.st.clip = Some([f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
            }
        }
    }

    fn paint(&mut self, fill: bool, stroke: bool, close: bool, depth: usize) {
        let (fill, stroke) = if self.over() { (false, false) } else { (fill, stroke) };
        if close {
            self.add_point(Seg::Z);
        }
        let mut segs = std::mem::take(&mut self.path);
        let bb = bbox_of(&segs);
        let clip = std::mem::take(&mut self.pending_clip).then_some(bb).flatten();
        // The new clip is for what comes after.
        if let (false, Some(b)) = (fill || stroke, clip) {
            self.add_clip(&segs, b);
            return;
        }
        if !(fill || stroke) || segs.is_empty() {
            return;
        }
        let Some(b) = bb else { return };
        let old = clip.map(|_| segs.clone());
        // Entirely outside the clip, or the page: never visible.
        if self.st.clip.is_none_or(|c| overlaps(b, c)) && overlaps(b, self.page) {
            let s = self.scale();
            let stroke = stroke.then(|| Stroke {
                paint: self.st.stroke,
                width: (self.st.width * s).max(0.1),
                dash: self.st.dash.iter().map(|d| d * s).collect(),
                cap: self.st.cap,
                join: self.st.join,
            });
            // Fills are always closed; the line around them, only if the path is.
            let open = fill && !matches!(segs.last(), Some(Seg::Z)) || fill && segs.windows(2).any(|w| matches!(w[1], Seg::M(..)) && !matches!(w[0], Seg::Z));
            let cut = self.st.region.is_some() || self.st.clip.is_some_and(|c| b[0] < c[0] - SLACK || b[1] < c[1] - SLACK || b[2] > c[2] + SLACK || b[3] > c[3] + SLACK);
            if !cut && self.st.pattern.is_none() && !(open && stroke.is_some()) {
                if open {
                    close_all(&mut segs);
                }
                self.push(Item::Path(PathItem { segs: Rc::new(segs), fill: fill.then_some(self.st.fill), shade: None, stroke }));
            } else {
                let area = self.st.clip.map_or(self.page, |c| intersect(c, self.page));
                let region = self.st.region.clone().filter(|_| cut);
                let line = stroke.map(|s| (s, if cut { clip::stroke(self.f, &segs, area, region.as_deref()) } else { Cut::Whole }, segs.clone()));
                if fill {
                    let c = if cut { clip::fill(self.f, &segs, area, region.as_deref()) } else { Cut::Whole };
                    if let Cut::Whole = c {
                        close_all(&mut segs);
                    }
                    if let Some(p) = self.shown(c, &segs) {
                        self.fill(p, depth);
                    }
                }
                if let Some((s, c, whole)) = line {
                    if let Some(segs) = self.shown(c, &whole) {
                        self.push(Item::Path(PathItem { segs, fill: None, shade: None, stroke: Some(s) }));
                    }
                }
            }
        }
        if let (Some(b), Some(segs)) = (clip, old) {
            self.add_clip(&segs, b);
        }
    }

    /// What is left of a path once cut.
    fn shown(&mut self, c: Cut, whole: &[Seg]) -> Option<Rc<Vec<Seg>>> {
        let p = match c {
            Cut::Whole => return Some(Rc::new(whole.to_vec())),
            Cut::Part(p) => p,
            Cut::Rough(p) => {
                self.warn(CLIP);
                if p.is_empty() {
                    self.warn(LOST);
                }
                p
            }
            Cut::Nothing => return None,
        };
        // More than there was: the clip itself, if it is, is counted when it is painted.
        if Rc::strong_count(&p) > 1 {
            return Some(p);
        }
        let more = p.len().saturating_sub(whole.len() + 16);
        (!p.is_empty() && self.make(more, more.saturating_add(tall(&p, height(whole))))).then_some(p)
    }

    /// Fills a path already cut, with the colour or the pattern there is.
    fn fill(&mut self, segs: Rc<Vec<Seg>>, depth: usize) {
        let paint = self.st.fill;
        match self.st.pattern.clone() {
            None => self.push(Item::Path(PathItem { segs, fill: Some(paint), shade: None, stroke: None })),
            Some(Pattern::Shade(s)) => self.shaded(segs, s, paint.alpha),
            Some(Pattern::Tile(t)) => {
                if !self.tiled(&segs, &t, depth) {
                    self.warn(CELLS);
                    self.push(Item::Path(PathItem { segs, fill: Some(paint), shade: None, stroke: None }));
                }
            }
        }
    }

    fn shaded(&mut self, segs: Rc<Vec<Seg>>, s: Rc<Shade>, alpha: f32) {
        if !self.f.spend(segs.len()) {
            return;
        }
        let Some(b) = bbox_of(&segs) else { return };
        let segs = match s.limits(b) {
            None => segs,
            Some(l) => {
                let r = Region::of(self.f, &l, [b[0] - 1., b[1] - 1., b[2] + 1., b[3] + 1.], None);
                let c = r.map_or_else(|c| c, |r| clip::fill(self.f, &segs, b, Some(&r)));
                match self.shown(c, &[]) {
                    Some(p) => p,
                    None => return,
                }
            }
        };
        self.push(Item::Path(PathItem { segs, fill: Some(Paint { rgb: s.middle(), alpha }), shade: Some(s), stroke: None }));
    }

    /// Repeats a cell over a path. `false` if it would be too many times.
    fn tiled(&mut self, segs: &[Seg], t: &Rc<Tile>, depth: usize) -> bool {
        let Some(b) = bbox_of(segs) else { return true };
        let b = intersect(b, self.page);
        let Some(i) = crate::shade::inverse(&t.m) else { return true };
        if depth >= MAX_FORMS || b[0] >= b[2] || b[1] >= b[3] {
            return depth < MAX_FORMS;
        }
        let p = [apply(&i, b[0], b[1]), apply(&i, b[2], b[1]), apply(&i, b[2], b[3]), apply(&i, b[0], b[3])];
        let range = |v: [f64; 4], lo: f64, hi: f64, step: f64| {
            let (a, z) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
            // Without the cells that would only touch the border.
            (((a - hi) / step + 0.001).floor() + 1., ((z - lo) / step - 0.001).ceil() - 1.)
        };
        let (x0, x1) = range(p.map(|p| p.0), t.bbox[0], t.bbox[2], t.step.0);
        let (y0, y1) = range(p.map(|p| p.1), t.bbox[1], t.bbox[3], t.step.1);
        let count = (x1 - x0 + 1.).max(0.) * (y1 - y0 + 1.).max(0.);
        let most = match self.tiles {
            0 => MAX_TILES,
            1 => MAX_INNER_TILES,
            _ => return false,
        };
        if !(count <= most && x0.abs().max(x1.abs()).max(y0.abs()).max(y1.abs()) < 1e9) {
            return false;
        }
        if count == 0. || t.data.is_empty() {
            return true;
        }
        let saved = (self.st.clone(), std::mem::take(&mut self.stack), self.tm, self.tlm, self.base, std::mem::take(&mut self.path));
        self.st.pattern = None;
        self.st.region = None;
        self.add_clip(segs, b);
        let paint = Paint { rgb: t.color.unwrap_or(0), alpha: self.st.fill.alpha };
        (self.st.fill, self.st.stroke) = (paint, paint);
        (self.st.width, self.st.dash) = (1., vec![]);
        (self.st.fill_space, self.st.stroke_space) = (Rc::new(Space::Gray), Rc::new(Space::Gray));
        let clean = self.st.clone();
        self.tiles += 1;
        for y in y0 as i64..=y1 as i64 {
            for x in x0 as i64..=x1 as i64 {
                if !self.f.spend(TILE_WORK) {
                    break;
                }
                self.st = clean.clone();
                self.st.ctm = mul(&[1., 0., 0., 1., x as f64 * t.step.0, y as f64 * t.step.1], &t.m);
                self.base = self.st.ctm;
                let q = [self.t(t.bbox[0], t.bbox[1]), self.t(t.bbox[2], t.bbox[1]), self.t(t.bbox[2], t.bbox[3]), self.t(t.bbox[0], t.bbox[3])];
                let cell = [Seg::M(q[0].0, q[0].1), Seg::L(q[1].0, q[1].1), Seg::L(q[2].0, q[2].1), Seg::L(q[3].0, q[3].1), Seg::Z];
                if let Some(b) = bbox_of(&cell) {
                    self.add_clip(&cell, b);
                }
                if self.st.clip.is_some_and(|c| c[0] < c[2] && c[1] < c[3]) {
                    self.run(&t.data, t.resources.as_ref(), depth + 1);
                }
                self.stack.clear();
            }
        }
        self.tiles -= 1;
        (self.st, self.stack, self.tm, self.tlm, self.base, self.path) = saved;
        true
    }

    fn op(&mut self, k: &[u8], o: &[Obj], res: Option<&Rc<Dict>>, depth: usize) {
        let n = |i: usize| o.get(i).map(num).unwrap_or(0.);
        match k {
            b"d1" => self.uncoloured = self.drawing,
            b"CS" | b"cs" | b"SC" | b"SCN" | b"sc" | b"scn" | b"G" | b"g" | b"RG" | b"rg" | b"K" | b"k" | b"sh" if self.uncoloured => {}
            b"q" => {
                if self.stack.len() < MAX_SAVES {
                    self.stack.push(self.st.clone());
                } else {
                    self.warn("too many operators");
                }
            }
            b"Q" => {
                if let Some(s) = self.stack.pop() {
                    self.st = s;
                }
            }
            b"cm" if o.len() >= 6 => {
                let m = [n(0), n(1), n(2), n(3), n(4), n(5)];
                if m.iter().all(|x| x.is_finite()) {
                    self.st.ctm = mul(&m, &self.st.ctm);
                }
            }
            b"w" => self.st.width = n(0).abs(),
            b"J" => self.st.cap = n(0).clamp(0., 2.) as u8,
            b"j" => self.st.join = n(0).clamp(0., 2.) as u8,
            b"d" => {
                let a: Vec<f64> = o.first().and_then(|x| x.as_array()).map(|a| a.iter().take(16).map(num).map(f64::abs).collect()).unwrap_or_default();
                self.st.dash = if a.iter().all(|x| *x == 0.) { vec![] } else { a };
            }
            b"gs" => {
                let read = o.first().and_then(|x| x.as_name()).and_then(|nm| {
                    self.res_with(res, b"ExtGState", nm, |g| {
                        let g = self.f.resolve(g);
                        let d = g.as_dict()?;
                        let get = |k: &[u8]| d.get(k).and_then(|x| self.f.resolve(x).as_f64());
                        let blend = d.get(b"BM").map(|x| self.f.resolve(x));
                        let blend = blend.as_deref().and_then(|x| x.as_name().or_else(|| x.as_array()?.first()?.as_name()));
                        Some(([get(b"ca"), get(b"CA"), get(b"LW")], matches!(blend, Some(b"Multiply" | b"Darken"))))
                    })
                });
                if let Some(([fill, stroke, width], multiplied)) = read.flatten() {
                    self.multiplied |= multiplied;
                    if let Some(a) = fill {
                        self.st.fill.alpha = a.clamp(0., 1.) as f32;
                    }
                    if let Some(a) = stroke {
                        self.st.stroke.alpha = a.clamp(0., 1.) as f32;
                    }
                    if let Some(w) = width {
                        self.st.width = w.abs();
                    }
                }
            }
            // Paths.
            b"m" => {
                let p = self.t(n(0), n(1));
                self.start = p;
                self.add_point(Seg::M(p.0, p.1));
            }
            b"l" => {
                let p = self.t(n(0), n(1));
                if self.path.is_empty() {
                    self.add_point(Seg::M(p.0, p.1));
                } else {
                    self.add_point(Seg::L(p.0, p.1));
                }
            }
            b"c" | b"v" | b"y" => {
                let last = self.path.iter().rev().find_map(|s| match *s {
                    Seg::M(x, y) | Seg::L(x, y) => Some((x, y)),
                    Seg::C(.., x, y) => Some((x, y)),
                    Seg::Z => Some(self.start),
                });
                let Some(cur) = last else { return };
                let (a, b, c) = match k {
                    b"c" => (self.t(n(0), n(1)), self.t(n(2), n(3)), self.t(n(4), n(5))),
                    b"v" => (cur, self.t(n(0), n(1)), self.t(n(2), n(3))),
                    _ => {
                        let e = self.t(n(2), n(3));
                        (self.t(n(0), n(1)), e, e)
                    }
                };
                self.add_point(Seg::C(a.0, a.1, b.0, b.1, c.0, c.1));
            }
            b"h" => self.add_point(Seg::Z),
            b"re" => {
                let (x, y, w, h) = (n(0), n(1), n(2), n(3));
                let p = [self.t(x, y), self.t(x + w, y), self.t(x + w, y + h), self.t(x, y + h)];
                self.add_point(Seg::M(p[0].0, p[0].1));
                for q in &p[1..] {
                    self.add_point(Seg::L(q.0, q.1));
                }
                self.add_point(Seg::Z);
                self.start = p[0];
            }
            b"S" => self.paint(false, true, false, depth),
            b"s" => self.paint(false, true, true, depth),
            b"f" | b"F" | b"f*" => self.paint(true, false, false, depth),
            b"B" | b"B*" => self.paint(true, true, false, depth),
            b"b" | b"b*" => self.paint(true, true, true, depth),
            b"n" => self.paint(false, false, false, depth),
            b"W" | b"W*" => self.pending_clip = true,
            // Colour.
            b"CS" | b"cs" => {
                let s = o.first().map(|x| Space::load(self.f, x, res.map(|r| &**r), 0)).unwrap_or(Space::Gray);
                let rgb = s.rgb(&s.initial());
                let s = Rc::new(s);
                if k == b"CS" {
                    self.st.stroke_space = s;
                    self.st.stroke.rgb = rgb;
                } else {
                    self.st.fill_space = s;
                    self.st.fill.rgb = rgb;
                    self.st.pattern = None;
                }
            }
            b"SC" | b"SCN" => {
                self.st.stroke.rgb = match *self.st.stroke_space {
                    Space::Pattern => self.pattern(o, res).0,
                    ref s => self.color(s, o),
                }
            }
            b"sc" | b"scn" => {
                (self.st.fill.rgb, self.st.pattern) = match *self.st.fill_space {
                    Space::Pattern => self.pattern(o, res),
                    ref s => (self.color(s, o), None),
                }
            }
            b"G" | b"g" | b"RG" | b"rg" | b"K" | b"k" => {
                let s = match k {
                    b"G" | b"g" => Space::Gray,
                    b"RG" | b"rg" => Space::Rgb,
                    _ => Space::Cmyk,
                };
                let rgb = self.color(&s, o);
                if k[0].is_ascii_uppercase() {
                    self.st.stroke_space = Rc::new(s);
                    self.st.stroke.rgb = rgb;
                } else {
                    self.st.fill_space = Rc::new(s);
                    self.st.fill.rgb = rgb;
                    self.st.pattern = None;
                }
            }
            b"sh" => {
                let Some(name) = o.first().and_then(|x| x.as_name()).filter(|_| !self.over()) else { return };
                let (f, m) = (self.f, self.st.ctm);
                let own = res.map(|r| &**r);
                let Some(sh) = self.res_with(res, b"Shading", name, |s| Shade::load(f, s, own, &m).ok_or_else(|| shading_color(f, s, own))) else { return };
                let Some(c) = self.st.clip else { return };
                let c = intersect(c, self.page);
                if c[0] >= c[2] || c[1] >= c[3] {
                    return;
                }
                // What shows, filled with it.
                let segs = self.st.region.as_ref().map_or_else(|| Rc::new(clip::box_segs(c)), |r| r.segs());
                let alpha = self.st.fill.alpha;
                match sh {
                    Ok(s) => self.shaded(segs, Rc::new(s), alpha),
                    Err(rgb) => {
                        self.push(Item::Path(PathItem { segs, fill: Some(Paint { rgb, alpha }), shade: None, stroke: None }));
                        self.warn(PLAIN);
                    }
                }
            }
            // Text.
            b"BT" => {
                self.tm = ID;
                self.tlm = ID;
            }
            b"ET" => {}
            b"Tc" => self.st.char_space = n(0),
            b"Tw" => self.st.word_space = n(0),
            b"Tz" => self.st.scale = n(0) / 100.,
            b"TL" => self.st.leading = n(0),
            b"Ts" => self.st.rise = n(0),
            b"Tr" => self.st.mode = n(0) as i64,
            b"Tf" => {
                self.st.size = n(1);
                self.st.font = o.first().and_then(|x| x.as_name()).map(|nm| self.font(res, nm));
                self.st.own = self.st.font.as_ref().and_then(|x| self.embed.borrow_mut().own(self.f, x));
            }
            b"Td" => self.next_line(n(0), n(1)),
            b"TD" => {
                self.st.leading = -n(1);
                self.next_line(n(0), n(1));
            }
            b"Tm" if o.len() >= 6 => {
                self.tm = [n(0), n(1), n(2), n(3), n(4), n(5)];
                self.tlm = self.tm;
            }
            b"T*" => self.next_line(0., -self.st.leading),
            b"Tj" => {
                if let Some(s) = o.first().and_then(|x| x.as_str()) {
                    self.show(s, res, depth);
                }
            }
            b"'" => {
                self.next_line(0., -self.st.leading);
                if let Some(s) = o.first().and_then(|x| x.as_str()) {
                    self.show(s, res, depth);
                }
            }
            b"\"" => {
                self.st.word_space = n(0);
                self.st.char_space = n(1);
                self.next_line(0., -self.st.leading);
                if let Some(s) = o.get(2).and_then(|x| x.as_str()) {
                    self.show(s, res, depth);
                }
            }
            b"TJ" => {
                for x in o.first().and_then(|x| x.as_array()).unwrap_or(&[]) {
                    match x {
                        Obj::Str(s) => self.show(s, res, depth),
                        x => {
                            let adj = -num(x) / 1000. * self.st.size * self.st.scale;
                            self.tm = mul(&[1., 0., 0., 1., adj, 0.], &self.tm);
                        }
                    }
                }
            }
            b"Do" => {
                if let Some(nm) = o.first().and_then(|x| x.as_name()) {
                    self.xobject(res, nm, depth);
                }
            }
            _ => {}
        }
    }

    fn next_line(&mut self, x: f64, y: f64) {
        self.tlm = mul(&[1., 0., 0., 1., x, y], &self.tlm);
        self.tm = self.tlm;
    }

    fn font(&mut self, res: Option<&Rc<Dict>>, name: &[u8]) -> Rc<Font> {
        let file = self.f;
        let found = self.res_with(res, b"Font", name, |o| {
            // By object number; a font written directly in the resources, by those resources
            // (kept alive with it, so that their address stays theirs) and its name.
            let key = match (o, res) {
                (Obj::Ref(n, _), _) => FontKey::Object(*n),
                (_, Some(r)) => FontKey::Direct(Rc::as_ptr(r) as usize, name.to_vec()),
                _ => FontKey::None,
            };
            if let Some(f) = file.fonts.borrow().get(&key) {
                return f.1.clone();
            }
            let d = file.resolve(o);
            let font = Rc::new(match d.as_dict() {
                Some(d) => Font::load(file, d),
                None => Font::fallback(),
            });
            // Those that do not fit are read again each time, counted as work (`Font::load`).
            let mut fonts = file.fonts.borrow_mut();
            if key != FontKey::None && fonts.len() < MAX_FONTS {
                fonts.insert(key, (res.cloned(), font.clone()));
            }
            font
        });
        found.unwrap_or_else(|| Rc::new(Font::fallback()))
    }

    fn show(&mut self, s: &[u8], res: Option<&Rc<Dict>>, depth: usize) {
        let Some(font) = self.st.font.clone() else { return };
        let mut glyphs = std::mem::take(&mut self.glyphs);
        let own = self.st.own.clone();
        font.glyphs(s, own.as_deref().map(|o| (o, self.f, self.embed)), &mut glyphs);
        let space = own.as_ref().map_or(0.25, |o| o.space as f64);
        let (fs, th) = (self.st.size, self.st.scale);
        let visible = !matches!(self.st.mode, 3 | 7);
        let paint = if matches!(self.st.mode, 1 | 5) { self.st.stroke } else { self.st.fill };
        let fm = font.matrix;
        let em = font.em;
        let strong = matches!(self.st.mode, 2 | 6) && self.st.width * self.scale() > 0.01 * fs.abs() * self.scale() && self.st.stroke.rgb == self.st.fill.rgb;
        let mut run: Option<Run> = None;
        // Drawn once the text is there: which, and where.
        let mut shapes: Vec<(Obj, M)> = vec![];
        for (k, g) in glyphs.iter().enumerate() {
            let trm = mul(&[fs * th, 0., 0., fs, 0., self.st.rise], &mul(&self.tm, &self.st.ctm));
            let (x, y) = (trm[4], trm[5]);
            let tx = (g.width * fs + self.st.char_space + if g.space { self.st.word_space } else { 0. }) * th;
            let next = mul(&[1., 0., 0., 1., tx, 0.], &self.tm);
            self.tm = next;
            if !visible || !x.is_finite() || !y.is_finite() {
                continue;
            }
            let size = (trm[2].hypot(trm[3]) * em).abs();
            let end = apply(&mul(&self.tm, &self.st.ctm), 0., 0.);
            let step = (end.0 - x).hypot(end.1 - y);
            let angle = trm[1].atan2(trm[0]);
            if !(0.1..=5000.).contains(&size) || !angle.is_finite() || !step.is_finite() {
                continue;
            }
            let known = !g.text.chars().any(|c| matches!(c, '\u{e000}'..='\u{f8ff}'));
            self.letters.all += 1;
            self.letters.unknown += usize::from(!known);
            self.letters.replaced += usize::from(font.type3 && !g.text.trim().is_empty());
            if g.text.is_empty() && font.source.is_none() && g.width != 0. {
                match font.drawings.as_ref().zip(s.get(k)).map(|(d, c)| d.letters.get(c)) {
                    // A name without a drawing is a space.
                    Some(None) => {}
                    Some(Some(o)) if shapes.len() < MAX_ITEMS => {
                        self.letters.unknown += 1;
                        shapes.push((o.clone(), mul(&fm, &trm)));
                        // The text goes on after it.
                        if let Some(r) = run.take() {
                            self.push_run(r);
                        }
                        continue;
                    }
                    _ => self.letters.lost += usize::from(!g.space),
                }
            }
            if self.text + g.text.len() > MAX_PAGE_TEXT {
                self.warn("too many objects");
                break;
            }
            self.text += g.text.len();
            let fits = run.as_ref().is_some_and(|r| {
                let (ex, ey) = (r.x + r.width * r.angle.cos(), r.y + r.width * r.angle.sin());
                (ex - x).hypot(ey - y) < 0.1 * size && (r.size - size).abs() < 0.01 * size && (r.angle - angle).abs() < 0.01 && (r.variant == g.variant || g.variant == ANY || r.variant == ANY)
            });
            if !fits {
                if let Some(r) = run.take() {
                    self.push_run(r);
                }
                run = Some(Run { x, y, angle, size, width: 0., text: String::new(), font: font.clone(), paint, first_word: f64::NAN, variant: g.variant, strong, ems: 0., space });
            }
            let r = run.as_mut().expect("just made");
            if r.variant == ANY {
                r.variant = g.variant;
            }
            if &*g.text == " " && r.first_word.is_nan() && !r.text.trim().is_empty() {
                r.first_word = r.width;
            }
            r.text.push_str(&g.text);
            r.width += step;
            r.ems += g.width;
        }
        if let Some(r) = run {
            self.push_run(r);
        }
        self.glyphs = glyphs;
        if !shapes.is_empty() {
            self.draw_letters(&font, shapes, paint, res, depth);
        }
    }

    /// Letters of a Type 3 font that nobody says which they are: they are seen, as shapes.
    fn draw_letters(&mut self, font: &Font, shapes: Vec<(Obj, M)>, paint: Paint, res: Option<&Rc<Dict>>, depth: usize) {
        if self.drawing || depth >= MAX_FORMS {
            self.letters.lost += shapes.len();
            return;
        }
        let res = font.drawings.as_ref().and_then(|d| d.resources.as_ref()).or(res);
        let saved = (self.st.clone(), std::mem::take(&mut self.stack), self.tm, self.tlm, self.base, std::mem::take(&mut self.path), self.start, std::mem::take(&mut self.pending_clip));
        (self.st.stroke, self.st.width, self.st.dash) = (paint, 1., vec![]);
        self.st.fill = paint;
        let clean = self.st.clone();
        self.drawing = true;
        for (o, m) in shapes {
            let drawn = self.embed.borrow().drawn;
            if drawn >= MAX_DRAWN || !self.f.spend(TILE_WORK) {
                self.warn("too many objects");
                break;
            }
            self.embed.borrow_mut().drawn += 1;
            let Some(data) = self.f.decode_shared(&o) else {
                self.warn(LOST);
                continue;
            };
            self.st = clean.clone();
            self.st.ctm = m;
            self.base = m;
            self.uncoloured = false;
            self.run(&data, res, depth + 1);
            self.stack.clear();
            self.path.clear();
            self.pending_clip = false;
        }
        (self.drawing, self.uncoloured) = (false, false);
        (self.st, self.stack, self.tm, self.tlm, self.base, self.path, self.start, self.pending_clip) = saved;
    }

    fn push_run(&mut self, mut r: Run) {
        if r.text.trim().is_empty() {
            return;
        }
        if r.first_word.is_nan() {
            r.first_word = r.width;
        }
        if r.variant == ANY {
            r.variant = NONE;
        }
        let inside = self.st.clip.map_or(true, |c| overlaps([r.x - 1., r.y - r.size, r.x + r.width.abs() + 1., r.y + 1.], c));
        if inside && overlaps([r.x - r.width.abs(), r.y - r.width.abs() - r.size, r.x + r.width.abs(), r.y + r.width.abs() + r.size], self.page) {
            self.push(Item::Text(r));
        }
    }

    fn xobject(&mut self, res: Option<&Rc<Dict>>, name: &[u8], depth: usize) {
        // A stream is shared, a reference small: nothing else is an XObject.
        let Some(Some(xr)) = self.res_with(res, b"XObject", name, |o| matches!(o, Obj::Ref(..) | Obj::Stream(_)).then(|| o.clone())) else { return };
        let x = self.f.resolve(&xr);
        let Some(s) = x.as_stream() else { return };
        match s.dict.get(b"Subtype").and_then(|t| t.as_name()) {
            Some(b"Image") => self.image(s.clone(), res),
            Some(b"Form") => {
                if depth >= MAX_FORMS {
                    self.warn("forms nested too deep");
                    return;
                }
                self.form(&xr, s, res, depth);
            }
            _ => {}
        }
    }

    /// Something drawn over the page with a state of its own: content, or a form (`Err`), with
    /// its space to the page and its transparency.
    pub fn over_page(&mut self, what: Result<&[u8], &Obj>, m: &M, alpha: f32) {
        self.st = State::new(*m, self.page);
        (self.st.fill.alpha, self.st.stroke.alpha) = (alpha, alpha);
        self.stack.clear();
        self.path.clear();
        self.pending_clip = false;
        (self.tm, self.tlm, self.base) = (ID, ID, *m);
        match what {
            Ok(content) => self.run(content, None, 0),
            Err(form) => {
                let x = self.f.resolve(form);
                if let Some(s) = x.as_stream() {
                    self.form(form, s, None, 0);
                }
            }
        }
    }

    fn form(&mut self, xr: &Obj, s: &Rc<Stream>, res: Option<&Rc<Dict>>, depth: usize) {
        let Some(data) = self.f.decode_shared(xr) else {
            self.warn(LOST);
            return;
        };
        let saved = (self.st.clone(), self.stack.len(), self.tm, self.tlm, self.base);
        let m: Vec<f64> = s.dict.get(b"Matrix").and_then(|a| a.as_array()).map(|a| a.iter().map(num).collect()).unwrap_or_default();
        if m.len() == 6 && m.iter().all(|v| v.is_finite()) {
            self.st.ctm = mul(&[m[0], m[1], m[2], m[3], m[4], m[5]], &self.st.ctm);
        }
        self.base = self.st.ctm;
        let bb: Vec<f64> = s.dict.get(b"BBox").map(|x| self.f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().map(num).collect())).unwrap_or_default();
        if bb.len() == 4 {
            let p = [self.t(bb[0], bb[1]), self.t(bb[2], bb[1]), self.t(bb[2], bb[3]), self.t(bb[0], bb[3])];
            let edge = [Seg::M(p[0].0, p[0].1), Seg::L(p[1].0, p[1].1), Seg::L(p[2].0, p[2].1), Seg::L(p[3].0, p[3].1), Seg::Z];
            if let Some(b) = bbox_of(&edge).filter(|b| b.iter().all(|v| v.is_finite())) {
                self.add_clip(&edge, b);
            }
        }
        let own = s.dict.get(b"Resources").and_then(|r| self.f.resources_of(s, r));
        let r = own.as_ref().or(res).cloned();
        self.run(&data, r.as_ref(), depth + 1);
        self.st = saved.0;
        self.stack.truncate(saved.1);
        self.tm = saved.2;
        self.tlm = saved.3;
        self.base = saved.4;
    }

    fn image(&mut self, s: Rc<Stream>, res: Option<&Rc<Dict>>) {
        let m = self.st.ctm;
        let corners = [apply(&m, 0., 0.), apply(&m, 1., 0.), apply(&m, 0., 1.), apply(&m, 1., 1.)];
        let b = [corners.iter().map(|q| q.0).fold(f64::MAX, f64::min), corners.iter().map(|q| q.1).fold(f64::MAX, f64::min), corners.iter().map(|q| q.0).fold(f64::MIN, f64::max), corners.iter().map(|q| q.1).fold(f64::MIN, f64::max)];
        if self.over() || !b.iter().all(|v| v.is_finite()) || !overlaps(b, self.page) || self.st.clip.is_some_and(|c| !overlaps(b, c)) {
            return;
        }
        let mut clip = self.st.clip.map(|c| intersect(c, b));
        // Through a path: only pictures that are upright, which is nearly all.
        let upright = m[1].abs() < 0.001 * m[0].abs() && m[2].abs() < 0.001 * m[3].abs();
        let mut shape = None;
        if let (Some(r), true) = (&self.st.region, upright) {
            match clip::fill(self.f, &clip::box_segs(b), clip.unwrap_or(b), Some(r)) {
                Cut::Nothing => return,
                c => match self.shown(c, &[]) {
                    None => return,
                    Some(p) if clip::as_box(&p).is_none() => {
                        clip = bbox_of(&p);
                        shape = Some(p);
                    }
                    _ => {}
                },
            }
        } else if self.st.region.is_some() {
            self.warn(CLIP);
        }
        // The clip only counts when it cuts the picture.
        let clip = clip.filter(|c| c[0] > b[0] + 0.5 || c[1] > b[1] + 0.5 || c[2] < b[2] - 0.5 || c[3] < b[3] - 0.5);
        self.push(Item::Image(ImageItem { m, stream: s, paint: self.st.fill, clip, shape, resources: res.cloned() }));
    }

    fn inline_image(&mut self, l: &mut Lexer, res: Option<&Rc<Dict>>) {
        let mut d = Dict::default();
        loop {
            match l.token() {
                Some(Tok::Keyword(k)) if k == b"ID" => break,
                Some(Tok::Obj(Obj::Name(k))) => {
                    let Some(v) = l.object(1) else { return };
                    let full: &[u8] = match &k[..] {
                        b"W" => b"Width",
                        b"H" => b"Height",
                        b"BPC" => b"BitsPerComponent",
                        b"CS" => b"ColorSpace",
                        b"F" => b"Filter",
                        b"DP" => b"DecodeParms",
                        b"IM" => b"ImageMask",
                        b"D" => b"Decode",
                        b"I" => b"Interpolate",
                        k => k,
                    };
                    d.insert(full, v);
                }
                None => return,
                _ => {}
            }
        }
        // One white-space byte after `ID`, then the data up to `EI`.
        let b = l.b;
        let start = (l.pos + 1).min(b.len());
        let g = |k: &[u8]| d.get(k).and_then(|x| x.as_i64()).unwrap_or(0).max(0) as usize;
        let unfiltered = d.get(b"Filter").is_none();
        let comps = match d.get(b"ColorSpace").and_then(|x| x.as_name()) {
            Some(b"RGB" | b"DeviceRGB") => 3,
            Some(b"CMYK" | b"DeviceCMYK") => 4,
            _ => 1,
        };
        let bpc = if d.get(b"ImageMask") == Some(&Obj::Bool(true)) { 1 } else { g(b"BitsPerComponent").max(1) };
        let len = (g(b"Width").saturating_mul(comps).saturating_mul(bpc).div_ceil(8)).saturating_mul(g(b"Height"));
        let end = if unfiltered && start.saturating_add(len) <= b.len() {
            start + len
        } else {
            let mut i = start;
            loop {
                match b[i.min(b.len())..].windows(2).position(|w| w == b"EI") {
                    Some(k) => {
                        let at = i + k;
                        let before = at == 0 || crate::object::is_white(b[at - 1]);
                        let after = b.get(at + 2).is_none_or(|c| crate::object::is_white(*c) || crate::object::is_delim(*c));
                        if before && after {
                            break at;
                        }
                        i = at + 2;
                    }
                    None => break b.len(),
                }
            }
        };
        let raw = b[start.min(end)..end].to_vec();
        // Past `EI`.
        let rest = b[end..].windows(2).position(|w| w == b"EI").map_or(b.len(), |k| end + k + 2);
        l.pos = rest;
        if d.get(b"Width").is_some() {
            self.image(Rc::new(Stream { dict: d, raw }), res);
        }
    }
}
