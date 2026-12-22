//! Content streams (ISO 32000-2, 8 and 9): the operators played with a graphics state stack,
//! giving the text runs, paths and images of a page in page coordinates (points, y down).
use crate::color::{shading_color, Space};
use crate::embed::{Embed, Own, ANY, NONE};
use crate::file::File;
use crate::font::{Font, Glyph};
use crate::object::{Dict, Lexer, Obj, Stream, Tok};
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

pub type M = [f64; 6];
pub const ID: M = [1., 0., 0., 1., 0., 0.];

/// `a` then `b`.
pub fn mul(a: &M, b: &M) -> M {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]]
}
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
    pub segs: Vec<Seg>,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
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
    /// Resources the image's colour space name may refer to.
    pub resources: Option<Rc<Dict>>,
}

#[derive(Debug)]
pub enum Item {
    Text(Run),
    Path(PathItem),
    Image(ImageItem),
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
    text: usize,
    glyphs: Vec<Glyph>,
    pub warnings: Vec<&'static str>,
    /// Bounding box of the page, to drop what is entirely outside.
    page: [f64; 4],
}

fn bbox_of(segs: &[Seg]) -> Option<[f64; 4]> {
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

fn num(o: &Obj) -> f64 {
    o.as_f64().unwrap_or(0.)
}

impl<'a> Interp<'a> {
    pub fn new(f: &'a File, embed: &'a RefCell<Embed>, ctm: M, page: [f64; 4]) -> Interp<'a> {
        let black = Paint { rgb: 0, alpha: 1. };
        Interp {
            f,
            embed,
            st: State {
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
                font: None,
                own: None,
                size: 0.,
                char_space: 0.,
                word_space: 0.,
                scale: 1.,
                leading: 0.,
                rise: 0.,
                mode: 0,
            },
            stack: vec![],
            path: vec![],
            start: (0., 0.),
            pending_clip: false,
            tm: ID,
            tlm: ID,
            items: vec![],
            ops: 0,
            text: 0,
            glyphs: vec![],
            warnings: vec![],
            page,
        }
    }

    fn push(&mut self, i: Item) {
        if self.items.len() < MAX_ITEMS {
            self.items.push(i);
        } else if !self.warnings.contains(&"too many objects") {
            self.warnings.push("too many objects");
        }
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
                        self.op(&k, &ops, res, depth);
                    }
                    ops.clear();
                }
                t => {
                    if let Some(o) = l.object_from(t, 1) {
                        if ops.len() < 64 {
                            ops.push(o);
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

    fn color(&self, space: &Space, ops: &[Obj], res: Option<&Rc<Dict>>) -> u32 {
        if let Space::Pattern = space {
            // A pattern by name: the middle colour of a shading, grey for a tiling.
            let name = ops.last().and_then(|o| o.as_name());
            let p = name.and_then(|n| {
                self.res_with(res, b"Pattern", n, |p| {
                    let p = self.f.resolve(p);
                    let p = p.as_dict()?;
                    // A shading has its colour; a tiling, none.
                    Some(match p.get(b"PatternType").and_then(|x| x.as_i64()) {
                        Some(2) => Some(p.get(b"Shading").map_or(0x808080, |s| shading_color(self.f, s, res.map(|r| &**r)))),
                        _ => None,
                    })
                })
            });
            return match p.flatten() {
                Some(Some(c)) => c,
                Some(None) if ops.len() > 1 => Space::Gray.rgb(&[0.5]),
                _ => 0xC0C0C0,
            };
        }
        let c: Vec<f64> = ops.iter().filter_map(|o| o.as_f64()).collect();
        space.rgb(&c)
    }

    fn add_point(&mut self, s: Seg) {
        if self.path.len() < MAX_SEGS {
            self.path.push(s);
        }
    }
    fn t(&self, x: f64, y: f64) -> (f64, f64) {
        apply(&self.st.ctm, x, y)
    }
    fn scale(&self) -> f64 {
        let m = &self.st.ctm;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }

    fn paint(&mut self, fill: bool, stroke: bool, close: bool) {
        if close {
            self.add_point(Seg::Z);
        }
        let segs = std::mem::take(&mut self.path);
        let bb = bbox_of(&segs);
        if self.pending_clip {
            self.pending_clip = false;
            if let Some(b) = bb {
                self.st.clip = Some(self.st.clip.map_or(b, |c| intersect(c, b)));
            }
        }
        if !(fill || stroke) || segs.is_empty() {
            return;
        }
        let Some(b) = bb else { return };
        // Entirely outside the clip, or the page: never visible.
        if self.st.clip.is_some_and(|c| !overlaps(b, c)) || !overlaps(b, self.page) {
            return;
        }
        let s = self.scale();
        let stroke = stroke.then(|| Stroke {
            paint: self.st.stroke,
            width: (self.st.width * s).max(0.1),
            dash: self.st.dash.iter().map(|d| d * s).collect(),
            cap: self.st.cap,
            join: self.st.join,
        });
        let it = PathItem { segs, fill: fill.then_some(self.st.fill), stroke };
        self.push(Item::Path(it));
    }

    fn op(&mut self, k: &[u8], o: &[Obj], res: Option<&Rc<Dict>>, depth: usize) {
        let n = |i: usize| o.get(i).map(num).unwrap_or(0.);
        match k {
            b"q" => {
                if self.stack.len() < MAX_SAVES {
                    self.stack.push(self.st.clone());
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
                        Some([get(b"ca"), get(b"CA"), get(b"LW")])
                    })
                });
                if let Some([fill, stroke, width]) = read.flatten() {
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
            b"S" => self.paint(false, true, false),
            b"s" => self.paint(false, true, true),
            b"f" | b"F" | b"f*" => self.paint(true, false, false),
            b"B" | b"B*" => self.paint(true, true, false),
            b"b" | b"b*" => self.paint(true, true, true),
            b"n" => self.paint(false, false, false),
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
                }
            }
            b"SC" | b"SCN" => self.st.stroke.rgb = self.color(&self.st.stroke_space.clone(), o, res),
            b"sc" | b"scn" => self.st.fill.rgb = self.color(&self.st.fill_space.clone(), o, res),
            b"G" | b"g" | b"RG" | b"rg" | b"K" | b"k" => {
                let s = match k {
                    b"G" | b"g" => Space::Gray,
                    b"RG" | b"rg" => Space::Rgb,
                    _ => Space::Cmyk,
                };
                let rgb = self.color(&s, o, res);
                if k[0].is_ascii_uppercase() {
                    self.st.stroke_space = Rc::new(s);
                    self.st.stroke.rgb = rgb;
                } else {
                    self.st.fill_space = Rc::new(s);
                    self.st.fill.rgb = rgb;
                }
            }
            b"sh" => {
                let Some(rgb) = o.first().and_then(|x| x.as_name()).and_then(|nm| self.res_with(res, b"Shading", nm, |sh| shading_color(self.f, sh, res.map(|r| &**r)))) else { return };
                // The clip, filled with the middle colour.
                let Some(c) = self.st.clip else { return };
                let c = intersect(c, self.page);
                if c[0] >= c[2] || c[1] >= c[3] {
                    return;
                }
                let segs = vec![Seg::M(c[0], c[1]), Seg::L(c[2], c[1]), Seg::L(c[2], c[3]), Seg::L(c[0], c[3]), Seg::Z];
                self.push(Item::Path(PathItem { segs, fill: Some(Paint { rgb, alpha: self.st.fill.alpha }), stroke: None }));
                self.warn("gradients become plain colours");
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
                    self.show(s);
                }
            }
            b"'" => {
                self.next_line(0., -self.st.leading);
                if let Some(s) = o.first().and_then(|x| x.as_str()) {
                    self.show(s);
                }
            }
            b"\"" => {
                self.st.word_space = n(0);
                self.st.char_space = n(1);
                self.next_line(0., -self.st.leading);
                if let Some(s) = o.get(2).and_then(|x| x.as_str()) {
                    self.show(s);
                }
            }
            b"TJ" => {
                for x in o.first().and_then(|x| x.as_array()).unwrap_or(&[]) {
                    match x {
                        Obj::Str(s) => self.show(s),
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

    fn show(&mut self, s: &[u8]) {
        let Some(font) = self.st.font.clone() else { return };
        let mut glyphs = std::mem::take(&mut self.glyphs);
        let own = self.st.own.clone();
        font.glyphs(s, own.as_deref().map(|o| (o, self.f, self.embed)), &mut glyphs);
        let space = own.as_ref().map_or(0.25, |o| o.space as f64);
        let (fs, th) = (self.st.size, self.st.scale);
        let visible = !matches!(self.st.mode, 3 | 7);
        let paint = if matches!(self.st.mode, 1 | 5) { self.st.stroke } else { self.st.fill };
        let fm = font.matrix;
        let em = if font.type3 { (fm[3].abs() * 1000.).clamp(0.01, 100.) } else { 1. };
        let mut run: Option<Run> = None;
        for g in &glyphs {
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
                run = Some(Run { x, y, angle, size, width: 0., text: String::new(), font: font.clone(), paint, first_word: f64::NAN, variant: g.variant, ems: 0., space });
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
                let Some(data) = self.f.decode_shared(&xr) else { return };
                let saved = (self.st.clone(), self.stack.len(), self.tm, self.tlm);
                let m: Vec<f64> = s.dict.get(b"Matrix").and_then(|a| a.as_array()).map(|a| a.iter().map(num).collect()).unwrap_or_default();
                if m.len() == 6 && m.iter().all(|v| v.is_finite()) {
                    self.st.ctm = mul(&[m[0], m[1], m[2], m[3], m[4], m[5]], &self.st.ctm);
                }
                let bb: Vec<f64> = s.dict.get(b"BBox").map(|x| self.f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().map(num).collect())).unwrap_or_default();
                if bb.len() == 4 {
                    let p = [self.t(bb[0], bb[1]), self.t(bb[2], bb[1]), self.t(bb[2], bb[3]), self.t(bb[0], bb[3])];
                    let b = [p.iter().map(|q| q.0).fold(f64::MAX, f64::min), p.iter().map(|q| q.1).fold(f64::MAX, f64::min), p.iter().map(|q| q.0).fold(f64::MIN, f64::max), p.iter().map(|q| q.1).fold(f64::MIN, f64::max)];
                    self.st.clip = Some(self.st.clip.map_or(b, |c| intersect(c, b)));
                }
                let own = s.dict.get(b"Resources").and_then(|r| self.f.resources_of(s, r));
                let r = own.as_ref().or(res).cloned();
                self.run(&data, r.as_ref(), depth + 1);
                self.st = saved.0;
                self.stack.truncate(saved.1);
                self.tm = saved.2;
                self.tlm = saved.3;
            }
            _ => {}
        }
    }

    fn image(&mut self, s: Rc<Stream>, res: Option<&Rc<Dict>>) {
        let m = self.st.ctm;
        let corners = [apply(&m, 0., 0.), apply(&m, 1., 0.), apply(&m, 0., 1.), apply(&m, 1., 1.)];
        let b = [corners.iter().map(|q| q.0).fold(f64::MAX, f64::min), corners.iter().map(|q| q.1).fold(f64::MAX, f64::min), corners.iter().map(|q| q.0).fold(f64::MIN, f64::max), corners.iter().map(|q| q.1).fold(f64::MIN, f64::max)];
        if !b.iter().all(|v| v.is_finite()) || !overlaps(b, self.page) || self.st.clip.is_some_and(|c| !overlaps(b, c)) {
            return;
        }
        // The clip only counts when it cuts the picture.
        let clip = self.st.clip.map(|c| intersect(c, b)).filter(|c| c[0] > b[0] + 0.5 || c[1] > b[1] + 0.5 || c[2] < b[2] - 0.5 || c[3] < b[3] - 0.5);
        self.push(Item::Image(ImageItem { m, stream: s, paint: self.st.fill, clip, resources: res.cloned() }));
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
