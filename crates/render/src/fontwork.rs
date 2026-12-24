//! Fontwork (WordArt): text bent along the paths of an OOXML text warp preset.
//!
//! The 40 presets are those of ECMA-376 (`presetTextWarpDefinitions.xml`, in `text_warps.xml`
//! without spaces or namespaces), worked out with the same formula engine as custom geometry.
//! With one path (arches, circle) or three (button), each line of text sits on a path; with two,
//! four or six, the paths go in pairs, top and bottom, and each line is stretched between them.
use crate::geometry::{guides, paths, Point};
use crate::{Face, Fonts, Shape};
use ooxml::xml::Node;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};
use swash::scale::ScaleContext;
use swash::zeno::{Command as Pc, PathData};

/// Presets in the order the gallery and menus show them.
pub const PRESETS: [&str; 40] = [
    "textPlain", "textArchUp", "textArchDown", "textCircle", "textButton", "textArchUpPour", "textArchDownPour", "textCirclePour", "textButtonPour",
    "textWave1", "textWave2", "textDoubleWave1", "textWave4", "textInflate", "textDeflate", "textInflateBottom", "textDeflateBottom", "textInflateTop",
    "textDeflateTop", "textDeflateInflate", "textDeflateInflateDeflate", "textCurveUp", "textCurveDown", "textCanUp", "textCanDown", "textTriangle",
    "textTriangleInverted", "textChevron", "textChevronInverted", "textRingInside", "textRingOutside", "textStop", "textFadeRight", "textFadeLeft",
    "textFadeUp", "textFadeDown", "textSlantUp", "textSlantDown", "textCascadeUp", "textCascadeDown",
];
/// A style of the Fontwork gallery: how the text is bent and painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub preset: &'static str,
    /// Colour at the top and at the bottom of the letters (the same for a plain one).
    pub fill: (u32, u32),
    pub outline: Option<u32>,
    pub shadow: bool,
}
const fn style(preset: &'static str, fill: (u32, u32), outline: Option<u32>, shadow: bool) -> Style {
    Style { preset, fill, outline, shadow }
}
/// The gallery, after LibreOffice's: its bends with fills of the same kind.
pub const GALLERY: [Style; 20] = [
    style("textPlain", (0x3465A4, 0x3465A4), Some(0x1C3A5E), true),
    style("textArchUp", (0xFFD320, 0xFF8000), Some(0x7F4000), false),
    style("textArchDown", (0x579D1C, 0x579D1C), None, true),
    style("textCircle", (0xC9211E, 0xC9211E), None, false),
    style("textButton", (0x2A6099, 0x729FCF), Some(0x1C3A5E), false),
    style("textArchUpPour", (0x8D281E, 0xFF972F), Some(0x4D1400), false),
    style("textWave1", (0x729FCF, 0x1C3A5E), Some(0x000000), true),
    style("textWave2", (0x77BC65, 0x2A6E19), None, false),
    style("textDoubleWave1", (0xFFBF00, 0xFFBF00), Some(0x7F4000), false),
    style("textInflate", (0xB2B2B2, 0x333333), Some(0x000000), true),
    style("textDeflate", (0x5983B0, 0x5983B0), None, false),
    style("textCurveUp", (0xFF4000, 0xFFD320), None, true),
    style("textCanUp", (0x355269, 0x83CAFF), Some(0x0E2841), false),
    style("textTriangle", (0x7E0021, 0x7E0021), None, false),
    style("textChevron", (0x00A933, 0x00A933), Some(0x004000), true),
    style("textStop", (0x111111, 0x666666), None, true),
    style("textFadeRight", (0x9E1F63, 0xEE82EE), None, false),
    style("textSlantUp", (0x2A6099, 0x2A6099), Some(0xFFFFFF), true),
    style("textCascadeUp", (0xFF8000, 0xFF8000), Some(0x7F4000), false),
    style("textDeflateInflate", (0x000080, 0x5EB91E), None, false),
];

/// Most characters and lines of text bent, and points of a result.
pub const MAX_CHARS: usize = 2000;
pub const MAX_LINES: usize = 64;
const MAX_POINTS: usize = 400_000;
/// Results kept.
const MAX_CACHED: usize = 64;

fn definitions() -> Option<&'static Node> {
    static D: OnceLock<Option<Node>> = OnceLock::new();
    D.get_or_init(|| Node::read(&crate::fonts::inflate(include_bytes!(concat!(env!("OUT_DIR"), "/text_warps.xml.z")))).ok()).as_ref()
}
/// The definition of a preset; `None` for `textNoShape` and unknown names.
fn definition(name: &str) -> Option<&'static Node> {
    definitions()?.children.iter().find(|c| &*c.name == name)
}
/// Whether text with this warp is drawn bent.
pub fn is_warp(name: &str) -> bool {
    PRESETS.contains(&name)
}

/// Adjust values by name (`adj`, `adj1`, `adj2`), in the preset's own units.
pub type Adjusts = [(String, f64)];
fn lookup(a: &Adjusts) -> impl Fn(&str) -> Option<f64> + '_ {
    move |n: &str| a.iter().find(|x| x.0 == n).map(|x| x.1)
}

/// The adjust values a preset starts with.
pub fn defaults(name: &str) -> Vec<(String, f64)> {
    let Some(d) = definition(name) else { return vec![] };
    let v = guides(d, 100., 100., &|_| None);
    d.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).filter_map(|g| g.attr("name")).map(|n| (n.to_string(), v.get(n).copied().unwrap_or(0.))).collect()
}

/// The guide paths of a preset in a box of `w` by `h`, flattened.
pub fn guide_paths(name: &str, adj: &Adjusts, w: f32, h: f32) -> Option<Vec<Vec<Point>>> {
    let d = definition(name)?;
    let v = guides(d, w, h, &lookup(adj));
    Some(paths(d, &v, w, h, false).into_iter().map(|p| p.contours.into_iter().flat_map(|c| c.0).collect()).collect())
}

/// An adjust handle: where it is drawn and which values it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Handle {
    pub pos: Point,
    /// Guides it moves: (name, minimum, maximum). Polar handles move an angle and maybe a radius.
    pub x: Option<(String, f64, f64)>,
    pub y: Option<(String, f64, f64)>,
    pub angle: Option<(String, f64, f64)>,
    pub radius: Option<(String, f64, f64)>,
}

fn handle_list(name: &str, adj: &Adjusts, w: f32, h: f32) -> Vec<Handle> {
    let Some(d) = definition(name) else { return vec![] };
    let v = guides(d, w, h, &lookup(adj));
    let g = |t: Option<&str>| t.map_or(0., |t| crate::geometry::guide_value(&v, t));
    let mut o = vec![];
    for a in d.child("ahLst").into_iter().flat_map(|l| l.children.iter()) {
        let Some(p) = a.child("pos") else { continue };
        let pos = (g(p.attr("x")) as f32, g(p.attr("y")) as f32);
        let r = |k: &str, lo: &str, hi: &str| a.attr(k).map(|n| (n.to_string(), g(a.attr(lo)), g(a.attr(hi))));
        o.push(Handle {
            pos,
            x: r("gdRefX", "minX", "maxX"),
            y: r("gdRefY", "minY", "maxY"),
            angle: r("gdRefAng", "minAng", "maxAng"),
            radius: r("gdRefR", "minR", "maxR"),
        });
    }
    o
}
/// The handles of a preset.
pub fn handles(name: &str, adj: &Adjusts, w: f32, h: f32) -> Vec<Handle> {
    handle_list(name, adj, w, h)
}

/// The adjust values after dragging handle `i` to `to`: those that change, by name.
pub fn drag(name: &str, adj: &Adjusts, w: f32, h: f32, i: usize, to: Point) -> Vec<(String, f64)> {
    let Some(hd) = handle_list(name, adj, w, h).into_iter().nth(i) else { return vec![] };
    let mut now: Vec<(String, f64)> = adj.to_vec();
    let set = |now: &mut Vec<(String, f64)>, k: &str, x: f64| match now.iter_mut().find(|a| a.0 == k) {
        Some(a) => a.1 = x,
        None => now.push((k.to_string(), x)),
    };
    // Each guide in turn: the value whose handle lands closest, by sampling and then narrowing.
    let best = |now: &mut Vec<(String, f64)>, (k, lo, hi): &(String, f64, f64), dist: &dyn Fn(Point) -> f32| {
        let (lo, hi) = if lo <= hi { (*lo, *hi) } else { (*hi, *lo) };
        let at = |now: &Vec<(String, f64)>, x: f64| -> f32 {
            let mut t = now.clone();
            set(&mut t, k, x);
            handle_list(name, &t, w, h).get(i).map_or(f32::MAX, |p| dist(p.pos))
        };
        let n = 96;
        let mut x = lo;
        let mut e = f32::MAX;
        for j in 0..=n {
            let c = lo + (hi - lo) * j as f64 / n as f64;
            let d = at(now, c);
            if d < e {
                (x, e) = (c, d);
            }
        }
        let mut step = (hi - lo) / n as f64;
        for _ in 0..24 {
            for c in [x - step, x + step] {
                let c = c.clamp(lo, hi);
                let d = at(now, c);
                if d < e {
                    (x, e) = (c, d);
                }
            }
            step /= 2.;
        }
        set(now, k, x.round());
    };
    if let Some(r) = &hd.x {
        best(&mut now, r, &|p| (p.0 - to.0).abs());
    }
    if let Some(r) = &hd.y {
        best(&mut now, r, &|p| (p.1 - to.1).abs());
    }
    if let Some(r) = &hd.angle {
        best(&mut now, r, &|p| (p.0 - to.0).hypot(p.1 - to.1));
    }
    if let Some(r) = &hd.radius {
        best(&mut now, r, &|p| (p.0 - to.0).hypot(p.1 - to.1));
    }
    let names: Vec<&String> = [&hd.x, &hd.y, &hd.angle, &hd.radius].into_iter().flatten().map(|r| &r.0).collect();
    now.into_iter().filter(|a| names.contains(&&a.0)).collect()
}

/// A run of text already shaped, at its size in points; `style` says how its letters are painted.
#[derive(Clone, Debug)]
pub struct Run {
    pub shape: Arc<Shape>,
    pub size: f32,
    pub style: u16,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Where a line shorter than its path goes: 0 start, 0.5 centre, 1 end.
    pub align: f32,
    /// Every letter as tall as the line (LibreOffice's "same letter heights").
    pub same_heights: bool,
    /// As LibreOffice does: all the lines of the same scale, and over a single path each letter turned whole and half over it.
    /// With `true`, as long as the path; with `false`, only made smaller to fit.
    pub whole: Option<bool>,
}
impl Default for Options {
    fn default() -> Self {
        Options { align: 0.5, same_heights: false, whole: None }
    }
}
pub type Contours = Vec<(Vec<Point>, bool)>;
/// Bent text: the outline of each letter with its style, in the box's coordinates.
#[derive(Debug, Default)]
pub struct Warped {
    pub letters: Vec<(u16, Contours)>,
}

/// Outlines of glyphs and finished results.
#[derive(Default)]
pub(crate) struct Cache {
    scaler: ScaleContext,
    /// Per face and glyph, at a size of 1 with y upwards.
    glyphs: HashMap<(u64, u16), Arc<Contours>>,
    results: HashMap<u64, Arc<Warped>>,
}
const MAX_GLYPHS: usize = 4096;

pub(crate) fn outline(c: &mut Cache, face: &Face, id: u16) -> Arc<Contours> {
    if let Some(o) = c.glyphs.get(&(face.key, id)) {
        return o.clone();
    }
    // Scaled to 1000 for precision, then brought down to 1.
    const EM: f32 = 1000.;
    let mut s = c.scaler.builder(face.font()).size(EM).hint(false).variations(face.variations()).build();
    let mut v: Contours = vec![];
    if let Some(mut o) = s.scale_outline(id) {
        if face.fake_bold {
            o.embolden(EM / 40., EM / 40.);
        }
        let skew = if face.fake_italic { 0.21 } else { 0. };
        let p = |q: swash::zeno::Vector| ((q.x + q.y * skew) / EM, q.y / EM);
        let mut last = (0., 0.);
        for cmd in o.path().commands() {
            match cmd {
                Pc::MoveTo(a) => {
                    last = p(a);
                    v.push((vec![last], true));
                }
                Pc::LineTo(a) => {
                    last = p(a);
                    if let Some(c) = v.last_mut() {
                        c.0.push(last);
                    }
                }
                Pc::QuadTo(a, b) => {
                    let (a, b) = (p(a), p(b));
                    if let Some(c) = v.last_mut() {
                        for i in 1..=6 {
                            let t = i as f32 / 6.;
                            let u = 1. - t;
                            c.0.push((u * u * last.0 + 2. * u * t * a.0 + t * t * b.0, u * u * last.1 + 2. * u * t * a.1 + t * t * b.1));
                        }
                    }
                    last = b;
                }
                Pc::CurveTo(a, b, e) => {
                    let (a, b, e) = (p(a), p(b), p(e));
                    if let Some(c) = v.last_mut() {
                        for i in 1..=8 {
                            let t = i as f32 / 8.;
                            let u = 1. - t;
                            let k = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
                            c.0.push((k[0] * last.0 + k[1] * a.0 + k[2] * b.0 + k[3] * e.0, k[0] * last.1 + k[1] * a.1 + k[2] * b.1 + k[3] * e.1));
                        }
                    }
                    last = e;
                }
                Pc::Close => {}
            }
        }
    }
    v.retain(|c| c.0.len() > 2);
    if c.glyphs.len() >= MAX_GLYPHS {
        c.glyphs.clear();
    }
    let v = Arc::new(v);
    c.glyphs.insert((face.key, id), v.clone());
    v
}

/// A line of text as closed paths, at a size of 1 with y upwards and the baseline at 0, and its
/// width. `None` if some of its characters are in no font.
pub fn text_outline(f: &mut Fonts, family: &str, bold: bool, italic: bool, text: &str) -> Option<(f32, Contours)> {
    let face = f.find(family, bold, italic);
    let shape = f.shape_line(&face, text, None);
    let mut v = vec![];
    for g in &shape.glyphs {
        if g.id == 0 {
            return None;
        }
        let glyph = outline(&mut f.fontwork, shape.faces.get(g.face as usize)?, g.id);
        v.extend(glyph.iter().map(|(p, closed)| (p.iter().map(|(x, y)| (x + g.x, y + g.y)).collect(), *closed)));
    }
    Some((shape.width, v))
}

/// A path measured along its length.
struct Track {
    p: Vec<Point>,
    /// Length up to each point.
    at: Vec<f32>,
}
impl Track {
    fn new(p: Vec<Point>) -> Track {
        let mut at = Vec::with_capacity(p.len());
        let mut s = 0.;
        for (i, q) in p.iter().enumerate() {
            if i > 0 {
                s += (q.0 - p[i - 1].0).hypot(q.1 - p[i - 1].1);
            }
            at.push(s);
        }
        Track { p, at }
    }
    fn len(&self) -> f32 {
        self.at.last().copied().unwrap_or(0.)
    }
    /// The point at length `s`, beyond the ends along their direction.
    fn point(&self, s: f32) -> Point {
        let n = self.p.len();
        if n == 0 {
            return (0., 0.);
        }
        if n == 1 || self.len() <= 0. {
            return self.p[0];
        }
        let i = self.at.partition_point(|a| *a < s).clamp(1, n - 1);
        let (a, b) = (self.p[i - 1], self.p[i]);
        let d = self.at[i] - self.at[i - 1];
        let t = if d > 0. { (s - self.at[i - 1]) / d } else { 0. };
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }
    /// Point and unit direction at length `s`, the direction smoothed over `w`.
    fn frame(&self, s: f32, w: f32) -> (Point, Point) {
        let (a, b) = (self.point(s - w), self.point(s + w));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        (self.point(s), if l > 0. { (dx / l, dy / l) } else { (1., 0.) })
    }
}

/// A line of text laid out flat: letters with their outline, x and baseline, in points.
struct Flat {
    letters: Vec<(u16, Arc<Contours>, f32, f32, (f32, f32))>,
    width: f32,
    ascent: f32,
    descent: f32,
    /// Top and bottom of the letters themselves (ascent and descent if there are none).
    ink: (f32, f32),
}

fn lay_out(c: &mut Cache, line: &[Run]) -> Flat {
    let (mut x, mut ascent, mut descent) = (0f32, 0f32, 0f32);
    let mut letters = vec![];
    for r in line {
        let size = r.size.clamp(0.1, 4000.);
        let x0 = x;
        for g in &r.shape.glyphs {
            x = x0 + (g.x + g.advance) * size;
            let Some(face) = r.shape.faces.get(g.face as usize) else { continue };
            ascent = ascent.max(face.ascent * size);
            descent = descent.max(face.descent * size);
            let o = outline(c, face, g.id);
            let (lo, hi) = o.iter().flat_map(|c| &c.0).fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q.1), a.1.max(q.1)));
            if !o.is_empty() {
                letters.push((r.style, o, x0 + g.x * size, size, (lo * size, hi * size)));
            }
        }
    }
    let ink = letters.iter().fold((f32::MIN, f32::MAX), |a, l| (a.0.max(l.4 .1), a.1.min(l.4 .0)));
    let ink = if ink.0 > ink.1 { ink } else { (ascent, -descent) };
    Flat { letters, width: x.max(0.), ascent, descent, ink }
}

/// Points along a closed contour, no farther apart than `step`.
fn dense(c: &[Point], k: f32, step: f32, o: &mut Vec<Point>, budget: &mut usize) {
    for (i, a) in c.iter().enumerate() {
        let b = c[(i + 1) % c.len()];
        let n = (((b.0 - a.0).hypot(b.1 - a.1) * k / step).ceil() as usize).clamp(1, 64);
        if *budget < n {
            return;
        }
        *budget -= n;
        for j in 0..n {
            let t = j as f32 / n as f32;
            o.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }
}

/// Drops the points of a closed outline that stray less than `tol` from the line through
/// their neighbours (Douglas-Peucker): bending needs dense outlines, painting does not.
fn simplify(v: Vec<Point>, tol: f32) -> Vec<Point> {
    let n = v.len();
    if n < 8 {
        return v;
    }
    let mut keep = vec![false; n + 1];
    keep[0] = true;
    keep[n] = true;
    let at = |i: usize| v[i % n];
    let mut stack = vec![(0, n)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (p, q) = (at(a), at(b));
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let len = dx.hypot(dy);
        let (mut far, mut k) = (0f32, 0);
        for i in a + 1..b {
            let r = at(i);
            let d = if len > 1e-6 { ((r.0 - p.0) * dy - (r.1 - p.1) * dx).abs() / len } else { (r.0 - p.0).hypot(r.1 - p.1) };
            if d > far {
                far = d;
                k = i;
            }
        }
        if far > tol {
            keep[k] = true;
            stack.push((a, k));
            stack.push((k, b));
        }
    }
    (0..n).filter(|i| keep[*i]).map(|i| v[i]).collect()
}

/// Text bent along a preset in a box of `w` by `h`. `None` if the preset is not one.
pub fn warp(f: &mut Fonts, name: &str, adj: &Adjusts, w: f32, h: f32, lines: &[Vec<Run>], op: Options) -> Option<Arc<Warped>> {
    if name != STRETCH {
        definition(name)?;
    }
    if !(w.is_finite() && h.is_finite()) {
        return None;
    }
    let mut hs = DefaultHasher::new();
    (name, w.to_bits(), h.to_bits(), op.align.to_bits(), op.same_heights, op.whole).hash(&mut hs);
    adj.iter().for_each(|a| (&a.0, a.1.to_bits()).hash(&mut hs));
    for l in lines.iter().take(MAX_LINES) {
        l.len().hash(&mut hs);
        for r in l {
            (&*r.shape.text, r.size.to_bits(), r.style).hash(&mut hs);
            r.shape.faces.iter().for_each(|c| c.key.hash(&mut hs));
        }
    }
    let key = hs.finish();
    let c = &mut f.fontwork;
    if let Some(r) = c.results.get(&key) {
        return Some(r.clone());
    }
    let r = Arc::new(bend(c, name, adj, w, h, lines, op));
    if c.results.len() >= MAX_CACHED {
        c.results.clear();
    }
    c.results.insert(key, r.clone());
    Some(r)
}

/// Not bent, only made as wide and as high as the box, all its lines together: what LibreOffice calls
/// "Fit to frame". It is no preset of OOXML.
pub const STRETCH: &str = "stretch";

fn stretched(flats: &[Flat], w: f32, h: f32, align: f32) -> Warped {
    let width = flats.iter().map(|l| l.width).fold(1e-3, f32::max);
    let (kx, ky) = (w / width, h / flats.iter().map(|l| l.ascent + l.descent).sum::<f32>().max(1e-3));
    let mut o = Warped::default();
    let mut budget = MAX_POINTS;
    let mut base = 0.;
    for l in flats {
        base += l.ascent;
        let left = (width - l.width) * align.clamp(0., 1.);
        for (style, outline, x, size, _) in &l.letters {
            let points = outline.iter().map(|c| c.0.len()).sum::<usize>();
            if points > budget {
                return o;
            }
            budget -= points;
            o.letters.push((*style, outline.iter().map(|(v, closed)| (v.iter().map(|p| ((left + x + p.0 * size) * kx, (base - p.1 * size) * ky)).collect(), *closed)).collect()));
        }
        base += l.descent;
    }
    o
}
type Letter = (u16, Arc<Contours>, f32, f32, (f32, f32));
/// The lines of a text as LibreOffice takes them, one below the other and all of the same scale: see `Options::whole`.
struct Block<'a> {
    /// With how far down it is.
    lines: Vec<(&'a Flat, f32)>,
    longest: f32,
    /// From the first letter to the last one.
    ends: (f32, f32),
    /// The top and the bottom of all of them, and those of the first one.
    ink: (f32, f32),
    first: (f32, f32),
}
impl<'a> Block<'a> {
    fn new(lines: &[&'a Flat]) -> Option<Self> {
        let mut o = Block { lines: vec![], longest: 0., ends: (f32::MAX, f32::MIN), ink: (f32::MIN, f32::MAX), first: (0., 0.) };
        let (mut y, mut size) = (0f32, 0f32);
        for (i, l) in lines.iter().enumerate() {
            // An empty one is as high as the one before.
            size = if l.letters.is_empty() { size } else { l.letters.iter().map(|l| l.3).fold(0f32, f32::max) };
            y -= if i > 0 { size } else { 0. };
            o.lines.push((l, y));
            o.longest = o.longest.max(l.width);
            if l.letters.is_empty() {
                continue;
            }
            if o.ink.0 < o.ink.1 {
                o.first = (l.ink.0 + y, l.ink.1 + y);
            }
            o.ink = (o.ink.0.max(l.ink.0 + y), o.ink.1.min(l.ink.1 + y));
            o.ends = l.letters.iter().map(sides).fold(o.ends, |a, b| (a.0.min(b.0), a.1.max(b.1)));
        }
        (o.longest > 0. && o.ink.0 > o.ink.1 && o.ends.1 > o.ends.0).then_some(o)
    }
    /// What goes on the middle of the path: that of them all if they are made to fit, and that of the first one if not.
    fn middle(&self, fits: bool) -> f32 {
        let (top, bottom) = if fits { self.ink } else { self.first };
        (top + bottom) / 2.
    }
    /// The scale on a path of this length, and where a point of a line goes on it.
    fn scale(&self, len: f32, fits: bool) -> f32 {
        let k = len / self.longest;
        if fits { k } else { k.min(1.) }
    }
    fn at(&self, l: &Flat, x: f32, len: f32, k: f32, align: f32) -> f32 {
        // What is drawn takes the place of the longest one, with the space around its letters.
        (len - l.width * k) * align + (x - self.ends.0) * self.longest / (self.ends.1 - self.ends.0) * k
    }
}
fn sides(g: &Letter) -> (f32, f32) {
    let (a, b) = g.1.iter().flat_map(|c| &c.0).fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p.0), b.1.max(p.0)));
    (g.2 + a * g.3, g.2 + b * g.3)
}
/// Its letters turned whole, on a path.
fn ride(t: &Track, b: &Block, fits: bool, align: f32, budget: &mut usize, o: &mut Warped) {
    let k = b.scale(t.len(), fits);
    let middle = b.middle(fits);
    for (l, y) in &b.lines {
        for g in &l.letters {
            let points = g.1.iter().map(|c| c.0.len()).sum::<usize>();
            if points > *budget {
                return;
            }
            *budget -= points;
            let (from, to) = sides(g);
            let at = |x: f32| t.point(b.at(l, x, t.len(), k, align));
            let (a, c) = (at(from), at(to));
            let long = (c.0 - a.0).hypot(c.1 - a.1);
            let (cos, sin) = if long > 1e-6 { ((c.0 - a.0) / long, (c.1 - a.1) / long) } else { (1., 0.) };
            let place = |p: &Point| {
                let (u, v) = ((g.2 + p.0 * g.3 - (from + to) / 2.) * k, (p.1 * g.3 + y - middle) * k);
                ((a.0 + c.0) / 2. + u * cos + v * sin, (a.1 + c.1) / 2. + u * sin - v * cos)
            };
            o.letters.push((g.0, g.1.iter().map(|(v, closed)| (v.iter().map(place).collect(), *closed)).collect()));
        }
    }
}
/// Bent between two paths, as high as they are apart, in a box of width `len`.
fn spread((top, bottom): (&Track, &Track), len: f32, b: &Block, fits: bool, op: Options, budget: &mut usize, o: &mut Warped) {
    let high = b.ink.0 - b.ink.1;
    let over = b.middle(fits) + high / 2.;
    if len <= 0. {
        return;
    }
    let k = b.scale(len, fits);
    for (l, y) in &b.lines {
        let lh = l.ink.0 - l.ink.1;
        for g in &l.letters {
            let (lo, hi) = g.4;
            let letter = g.1.iter().map(|(q, _)| {
                let mut d = vec![];
                dense(q, g.3, (b.longest.max(high) / 250.).max(0.2), &mut d, budget);
                let place = |(u, v): Point| {
                    let v = v * g.3;
                    let v = if op.same_heights && hi > lo { l.ink.0 - (hi - v) / (hi - lo) * lh } else { v };
                    let (a, down) = (b.at(l, g.2 + u * g.3, len, k, op.align.clamp(0., 1.)) / len, (over - v - y) / high);
                    let (p, q) = (top.point(a * top.len()), bottom.point(a * bottom.len()));
                    (p.0 + (q.0 - p.0) * down, p.1 + (q.1 - p.1) * down)
                };
                (simplify(d.into_iter().map(place).collect(), (g.3 * 0.003).clamp(0.04, 0.2)), true)
            });
            let letter = letter.collect();
            o.letters.push((g.0, letter));
        }
    }
}
fn bend(c: &mut Cache, name: &str, adj: &Adjusts, w: f32, h: f32, lines: &[Vec<Run>], op: Options) -> Warped {
    let tracks: Vec<Track> = guide_paths(name, adj, w, h).unwrap_or_default().into_iter().map(Track::new).collect();
    let mut chars = 0;
    let mut flats: Vec<Flat> = vec![];
    for l in lines.iter().take(MAX_LINES) {
        let mut mine = vec![];
        for r in l {
            if chars >= MAX_CHARS {
                break;
            }
            let k = r.shape.glyphs.len().min(MAX_CHARS - chars);
            chars += k;
            mine.push(if k < r.shape.glyphs.len() { Run { shape: Arc::new(Shape { text: r.shape.text.clone(), faces: r.shape.faces.clone(), glyphs: r.shape.glyphs[..k].to_vec(), width: r.shape.width, rtl: r.shape.rtl, look: r.shape.look }), ..r.clone() } } else { r.clone() });
        }
        flats.push(lay_out(c, &mine));
    }
    if name == STRETCH {
        return stretched(&flats, w, h, op.align);
    }
    let mut o = Warped::default();
    if tracks.is_empty() || flats.is_empty() {
        return o;
    }
    let mut budget = MAX_POINTS;
    // Lines shared out among the paths (one by one) or the pairs.
    let follow = tracks.len() % 2 == 1;
    let groups = if follow { tracks.len() } else { tracks.len() / 2 };
    let n = flats.len();
    for g in 0..groups {
        let mine: Vec<&Flat> = (0..n).filter(|i| i * groups / n == g).map(|i| &flats[i]).collect();
        if mine.is_empty() {
            continue;
        }
        if let Some(fits) = op.whole {
            let Some(b) = Block::new(&mine) else { continue };
            if follow {
                ride(&tracks[g], &b, fits, op.align.clamp(0., 1.), &mut budget, &mut o);
            } else {
                spread((&tracks[2 * g], &tracks[2 * g + 1]), w, &b, fits, op, &mut budget, &mut o);
            }
        } else if follow {
            let t = &tracks[g];
            let len = t.len();
            let mut drop = 0.;
            for fl in mine {
                let k = if fl.width > len && fl.width > 0. { len / fl.width } else { 1. };
                let s0 = (len - fl.width * k) * op.align.clamp(0., 1.);
                let smooth = (fl.ascent + fl.descent).max(1.) * 0.25;
                for (style, outline, x, size, _) in &fl.letters {
                    let mut letter: Contours = vec![];
                    for (q, _) in outline.iter() {
                        let mut d = vec![];
                        dense(q, *size, (size * 0.04).max(0.2), &mut d, &mut budget);
                        let v = d
                            .into_iter()
                            .map(|(u, y)| {
                                let (p, (tx, ty)) = t.frame(s0 + (x + u * size) * k, smooth);
                                let up = y * size - drop;
                                (p.0 + ty * up, p.1 - tx * up)
                            })
                            .collect();
                        letter.push((simplify(v, (size * 0.003).clamp(0.04, 0.2)), true));
                    }
                    o.letters.push((*style, letter));
                }
                drop += fl.ascent + fl.descent;
            }
        } else {
            let (top, bottom) = (&tracks[2 * g], &tracks[2 * g + 1]);
            let total: f32 = mine.iter().map(|l| l.ink.0 - l.ink.1).sum::<f32>().max(1e-3);
            let mut y0 = 0.;
            for fl in mine {
                let lh = fl.ink.0 - fl.ink.1;
                let width = fl.width.max(1e-3);
                for (style, outline, x, size, (lo, hi)) in &fl.letters {
                    let mut letter: Contours = vec![];
                    for (q, _) in outline.iter() {
                        let mut d = vec![];
                        dense(q, *size, (width.max(total) / 250.).max(0.2), &mut d, &mut budget);
                        let v = d
                            .into_iter()
                            .map(|(u, y)| {
                                let y = y * size;
                                let down = if op.same_heights && hi > lo { (hi - y) / (hi - lo) * lh } else { fl.ink.0 - y };
                                let (a, b) = (((x + u * size) / width).clamp(-0.5, 1.5), ((y0 + down) / total).clamp(-0.5, 1.5));
                                let (p, q) = (top.point(a * top.len()), bottom.point(a * bottom.len()));
                                (p.0 + (q.0 - p.0) * b, p.1 + (q.1 - p.1) * b)
                            })
                            .collect();
                        letter.push((simplify(v, (size * 0.003).clamp(0.04, 0.2)), true));
                    }
                    o.letters.push((*style, letter));
                }
                y0 += lh;
            }
        }
    }
    o
}

/// How letters stand on the line they go along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    Turned,
    Upright,
    SlantX,
    SlantY,
}
/// A shadow moved to the right and up, or as tall as `scale` and leaning by the sine `lean`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cast {
    Moved(f32, f32),
    Slanted { lean: f32, scale: f32 },
}
/// The style of the letters of the shadow.
pub const CAST: u16 = u16::MAX;
/// How text goes along the outline of a shape in LibreOffice, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Along {
    pub stand: Stand,
    /// Where a line shorter than its path goes: 0 start, 0.5 centre, 1 end; `None` to make it as long.
    pub align: Option<f32>,
    /// How far from its end it is.
    pub start: f32,
    /// How far from the path, outwards.
    pub distance: f32,
    /// The shadow of each letter, where the letter is before it is turned.
    pub shadow: Option<Cast>,
}
/// Text along paths, one line in each: what does not fit in its path is not seen, nor are the lines without one.
pub fn along(f: &mut Fonts, paths: &[(Vec<Point>, bool)], lines: &[Vec<Run>], how: Along) -> Warped {
    let c = &mut f.fontwork;
    let mut o = Warped::default();
    let (mut budget, mut chars) = (MAX_POINTS, MAX_CHARS);
    'lines: for ((path, closed), line) in paths.iter().zip(lines.iter().take(MAX_LINES)) {
        let t = Track::new(path.iter().chain(path.first().filter(|_| *closed)).copied().collect());
        let width: f32 = line.iter().map(|r| r.shape.width * r.size).sum();
        if !(t.len() > 0. && width > 0. && width.is_finite() && t.len().is_finite()) {
            continue;
        }
        let k = if how.align.is_none() { t.len() / width } else { 1. };
        let spare = t.len() - width * k;
        let mut at = match how.align {
            None => 0.,
            Some(a) if a <= 0. => how.start,
            // Too long, it begins where the path does.
            Some(a) if a >= 1. => (spare - how.start).max(0.),
            Some(a) => (spare * a).max(0.),
        };
        for r in line {
            let size = r.size.clamp(0.1, 4000.) * k;
            // Each letter is as wide as it is alone, though the whole line is measured with its kerning.
            let mut apart = 0.;
            for g in &r.shape.glyphs {
                let advance = r.shape.faces.get(g.face as usize).filter(|f| f.variations().next().is_none()).map(|f| f.font().glyph_metrics(&[]).scale(1.).advance_width(g.id)).filter(|w| g.advance > 0. && (w - g.advance).abs() < 0.25).unwrap_or(g.advance);
                let from = at + (g.x + apart) * size;
                let to = (from + advance * size).min(t.len());
                apart += advance - g.advance;
                if chars == 0 || from >= t.len() {
                    continue 'lines;
                }
                chars -= 1;
                let Some(face) = r.shape.faces.get(g.face as usize).filter(|_| from >= 0.) else { continue };
                let outline = outline(c, face, g.id);
                let points = outline.iter().map(|c| c.0.len()).sum::<usize>();
                if points == 0 {
                    continue;
                }
                if points > budget {
                    return o;
                }
                budget -= points;
                let (a, b) = (t.point(from), t.point(to));
                let l = (b.0 - a.0).hypot(b.1 - a.1);
                // Upwards, as the letters are.
                let (cos, sin) = if l > 1e-6 { ((b.0 - a.0) / l, (a.1 - b.1) / l) } else { (1., 0.) };
                let half = advance * size / 2.;
                let place = |(x, y): Point, cast: Option<Cast>| {
                    let (x, y) = (x * size, (y + g.y) * size);
                    let (x, y) = match cast {
                        None => (x, y),
                        Some(Cast::Moved(dx, dy)) => (x + dx, y + dy),
                        Some(Cast::Slanted { lean, scale }) => (x + y * scale * lean, y * scale * (1. - lean * lean).max(0.).sqrt()),
                    };
                    let (x, y) = match how.stand {
                        Stand::Turned => (x * cos - y * sin, x * sin + y * cos),
                        Stand::Upright => (x - half, y),
                        Stand::SlantX => (x - half - y * sin, y * cos),
                        Stand::SlantY => ((x - half) * cos, y + (x - half) * sin),
                    };
                    (a.0 + x - how.distance * sin, a.1 - y - how.distance * cos)
                };
                let mut add = |style, cast| o.letters.push((style, outline.iter().map(|(v, closed)| (v.iter().map(|p| place(*p, cast)).collect(), *closed)).collect()));
                if how.shadow.is_some() {
                    add(CAST, how.shadow);
                }
                add(r.style, None);
            }
            at += (r.shape.width + apart) * size;
        }
    }
    o
}

/// A gallery style drawn with `text` in the box `[x, y, w, h]`, for the gallery itself.
pub fn sample(f: &mut Fonts, s: &Style, text: &str, [x, y, w, h]: [f32; 4]) -> Vec<crate::Command> {
    use crate::{Command, Figure, Paint, Stroke};
    let face = f.find("Liberation Sans", true, false);
    let shape = f.shape_text(&face, text);
    let size = h * 0.3;
    let Some(r) = warp(f, s.preset, &[], w, h, &[vec![Run { shape, size, style: 0 }]], Options::default()) else { return vec![] };
    let fill = if s.fill.0 == s.fill.1 { Paint::Solid(s.fill.0, 1.) } else { Paint::Linear { a: (x, y), b: (x, y + h), stops: vec![(0., s.fill.0, 1.), (1., s.fill.1, 1.)] } };
    let stroke = s.outline.map(|color| Stroke { thickness: (h / 120.).max(0.5), color, alpha: 1., dash: crate::Dash::Solid, cap: Default::default(), join: Default::default() });
    let at = |c: &Contours, d: f32| c.iter().map(|(p, closed)| (p.iter().map(|q| (x + q.0 + d, y + q.1 + d)).collect(), *closed)).collect();
    let mut o = vec![];
    if s.shadow {
        let d = (h / 40.).max(1.);
        o.extend(r.letters.iter().map(|l| Command::Figure(Box::new(Figure { contours: at(&l.1, d), fill: Some(Paint::Solid(0x000000, 0.35)), stroke: None }))));
    }
    o.extend(r.letters.iter().map(|l| Command::Figure(Box::new(Figure { contours: at(&l.1, 0.), fill: Some(fill.clone()), stroke }))));
    o
}

#[cfg(test)]
mod tests;
