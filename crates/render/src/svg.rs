//! SVG pictures: shapes, gradients, simple text and the bitmaps inside them, as draw commands at
//! the size asked for, like the metafiles. RustyDraw also turns their shapes into its own (see
//! `odf::slides::svg_import`).
//!
//! The file is not to be trusted: there is no network and no other file, entities are not
//! expanded, and there are limits on elements, points and painted area. Patterns, masks and
//! filters are left out, and a clip path is the rectangle around it.
use crate::figure::GradientStop;
use crate::{Color, Command, Dash, Figure, Fonts, LineCap, LineJoin, Paint, Stroke};
use ooxml::xml::Node;
use std::collections::HashMap;
use std::sync::Arc;

/// Largest SVG read, in bytes.
const MAX_BYTES: usize = 20 << 20;
/// Most shapes taken from one file.
const MAX_SHAPES: usize = 5000;
/// Most points in all paths together.
const MAX_POINTS: usize = 500_000;
/// Most elements looked at, counting each `use`.
const MAX_ELEMENTS: usize = 200_000;
/// Times the whole picture may be painted over: more only wastes time.
const MAX_COVER: f64 = 300.;
/// Rules kept of the `style` elements.
const MAX_RULES: usize = 2000;

/// Affine transform `[a b c d e f]`: x' = a x + c y + e, y' = b x + d y + f.
type M = [f64; 6];
const ID: M = [1., 0., 0., 1., 0., 0.];
fn mul(m: &M, n: &M) -> M {
    [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]]
}
fn ap(m: &M, p: (f64, f64)) -> (f64, f64) {
    (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5])
}

/// A path segment, absolute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sec {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Solid(Color),
    /// A gradient of the file, by its index in `Drawing::gradients`, in the space of this matrix.
    Gradient(usize, M),
}
#[derive(Clone, Debug)]
pub struct Gradient {
    /// Centre and radius if it is radial; the two ends if it is linear.
    pub radial: bool,
    pub at: [f64; 4],
    /// Fractions of the box of the shape, not units of the drawing.
    pub boxed: bool,
    pub transform: M,
    pub stops: Vec<GradientStop>,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub fill: Option<Fill>,
    pub stroke: Option<Color>,
    pub width: f64,
    pub opacity: f64,
    pub fill_opacity: f64,
    pub stroke_opacity: f64,
    pub dashed: bool,
    pub cap: LineCap,
    pub join: LineJoin,
    /// The limit of the pointed ones.
    miter: f64,
    visible: bool,
    font: Font,
}
#[derive(Clone, Debug)]
struct Font {
    family: Arc<str>,
    size: f64,
    bold: bool,
    italic: bool,
    /// Where its position is: 0 at the start, 0.5 in the middle and 1 at the end.
    anchor: f32,
}
impl Default for Style {
    fn default() -> Style {
        let font = Font { family: "Liberation Sans".into(), size: 16., bold: false, italic: false, anchor: 0. };
        Style { fill: Some(Fill::Solid(0)), stroke: None, width: 1., opacity: 1., fill_opacity: 1., stroke_opacity: 1., dashed: false, cap: LineCap::Flat, join: LineJoin::miter(4.), miter: 4., visible: true, font }
    }
}
pub struct Shape {
    pub segs: Vec<Sec>,
    pub style: Style,
    /// Scale of the stroke width.
    pub k: f64,
}
pub enum Item {
    Shape(Shape),
    Text { text: String, m: M, style: Style },
    Image { data: Arc<Vec<u8>>, m: M, alpha: f32 },
    /// Left, top, right and bottom.
    Clip([f64; 4]),
    EndClip,
}
/// What there is in an SVG, in CSS pixels.
pub struct Drawing {
    pub items: Vec<Item>,
    pub gradients: Vec<Gradient>,
    /// Elements that are not understood.
    pub skipped: usize,
    /// Left, top, width and height of what the file shows, if it says it.
    pub view: Option<[f64; 4]>,
}
impl Drawing {
    pub fn shapes(&self) -> impl Iterator<Item = &Shape> {
        self.items.iter().filter_map(|i| if let Item::Shape(s) = i { Some(s) } else { None })
    }
}

pub use ooxml::parts::is_svg;

/// Reads an SVG file.
pub fn read(svg: &[u8]) -> Result<Drawing, String> {
    if svg.len() > MAX_BYTES {
        return Err("el SVG es demasiado grande".into());
    }
    let s = String::from_utf8_lossy(svg);
    // A plain DOCTYPE (Inkscape and Illustrator write one) is dropped; one with its own
    // entities is not read.
    let s = match s.find("<!DOCTYPE") {
        Some(i) => {
            let f = s[i..].find('>').ok_or("el SVG está dañado")? + i;
            if s[i..f].contains('[') {
                return Err("el SVG define entidades propias".into());
            }
            format!("{}{}", &s[..i], &s[f + 1..])
        }
        None => s.into_owned(),
    };
    let root = Node::read(s.as_bytes()).map_err(|e| e.to_string())?;
    if !root.is("svg") {
        return Err("no es un archivo SVG".into());
    }
    let mut r = Reader { d: Drawing { items: vec![], gradients: vec![], skipped: 0, view: None }, ids: HashMap::new(), rules: vec![], known: HashMap::new(), shapes: 0, points: 0, elements: 0 };
    root.walk(&mut |n| {
        if let Some(i) = n.attr("id") {
            r.ids.entry(i).or_insert(n);
        }
        if n.is("style") {
            rules(&n.text, &mut r.rules);
        }
    });
    // The root's size and viewBox: user units to CSS pixels.
    let vb = numbers(root.attr("viewBox").unwrap_or(""));
    let positive = |k: &str| root.attr(k).and_then(length).filter(|v| *v > 0.);
    let (w, h) = (positive("width"), positive("height"));
    let (base, view) = match vb[..] {
        [x, y, vw, vh] if vw > 0. && vh > 0. => {
            let (sx, sy) = (w.map_or(1., |w| w / vw), h.map_or(1., |h| h / vh));
            // `preserveAspectRatio` is taken as the default: uniform, centred.
            let k = if w.is_some() && h.is_some() { sx.min(sy) } else if w.is_some() { sx } else { sy };
            let (rw, rh) = (w.unwrap_or(vw * k), h.unwrap_or(vh * k));
            ([k, 0., 0., k, (rw - vw * k) / 2. - x * k, (rh - vh * k) / 2. - y * k], Some([0., 0., rw, rh]))
        }
        _ => (ID, w.zip(h).map(|(w, h)| [0., 0., w, h])),
    };
    r.d.view = view.filter(|v| v.iter().all(|x| x.is_finite()));
    r.element(&root, &base, &Style::default(), 0);
    Ok(r.d)
}

fn numbers(v: &str) -> Vec<f64> {
    v.split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse().ok()).filter(|x: &f64| x.is_finite()).take(200_000).collect()
}

/// A length in CSS pixels; `%` and unknown units are not lengths.
fn length(v: &str) -> Option<f64> {
    let v = v.trim();
    let i = v.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(v.len());
    let x: f64 = v[..i].trim().parse().ok().filter(|x: &f64| x.is_finite())?;
    let k = match &v[i..] {
        "" | "px" => 1.,
        "pt" => 96. / 72.,
        "pc" => 16.,
        "mm" => 96. / 25.4,
        "cm" => 96. / 2.54,
        "in" => 96.,
        _ => return None,
    };
    Some(x * k)
}

fn color(v: &str) -> Option<Option<u32>> {
    let v = v.trim();
    if v == "none" || v == "transparent" {
        return Some(None);
    }
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            3 => Some(Some(((n >> 8) & 0xF) * 0x110000 + ((n >> 4) & 0xF) * 0x1100 + (n & 0xF) * 0x11)),
            6 => Some(Some(n)),
            // The last digits are the opacity, which is left out.
            4 => Some(Some(((n >> 12) & 0xF) * 0x110000 + ((n >> 8) & 0xF) * 0x1100 + ((n >> 4) & 0xF) * 0x11)),
            8 => Some(Some(n >> 8)),
            _ => None,
        };
    }
    if let Some(a) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")).and_then(|a| a.strip_suffix(')')) {
        let c: Vec<u32> = a.split(',').take(3).filter_map(|x| {
            let x = x.trim();
            let f: f64 = x.trim_end_matches('%').trim().parse().ok()?;
            Some(if x.ends_with('%') { (f * 2.55).round() } else { f }.clamp(0., 255.) as u32)
        }).collect();
        return (c.len() == 3).then(|| Some(c[0] << 16 | c[1] << 8 | c[2]));
    }
    const NAMED: [(&str, u32); 22] = [
        ("black", 0x000000), ("white", 0xFFFFFF), ("red", 0xFF0000), ("green", 0x008000), ("blue", 0x0000FF), ("yellow", 0xFFFF00), ("orange", 0xFFA500), ("purple", 0x800080), ("gray", 0x808080), ("grey", 0x808080), ("silver", 0xC0C0C0), ("navy", 0x000080), ("teal", 0x008080), ("maroon", 0x800000), ("olive", 0x808000), ("lime", 0x00FF00), ("aqua", 0x00FFFF), ("cyan", 0x00FFFF), ("fuchsia", 0xFF00FF), ("magenta", 0xFF00FF), ("brown", 0xA52A2A), ("pink", 0xFFC0CB),
    ];
    let l = v.to_ascii_lowercase();
    if l == "currentcolor" {
        return Some(Some(0));
    }
    NAMED.iter().find(|n| n.0 == l).map(|n| Some(n.1))
}

/// Selectors with a single class, tag or id, and what they set.
fn rules(css: &str, v: &mut Vec<(String, String)>) {
    let mut rest = css;
    while let Some((selector, r)) = rest.split_once('{') {
        let Some((body, r)) = r.split_once('}') else { return };
        rest = r;
        let selector = selector.rsplit("*/").next().unwrap_or(selector);
        for s in selector.split(',').map(str::trim) {
            let simple = s.trim_start_matches(['.', '#']);
            if v.len() < MAX_RULES && !simple.is_empty() && simple.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) {
                v.push((s.into(), body.into()));
            }
        }
    }
}

const PROPERTIES: [&str; 17] = [
    "fill", "stroke", "stroke-width", "stroke-dasharray", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "opacity", "fill-opacity", "stroke-opacity", "display", "visibility", "font-family", "font-size", "font-weight", "font-style", "text-anchor",
];

fn fraction(v: &str) -> Option<f64> {
    let v = v.trim();
    let x: f64 = v.trim_end_matches('%').trim().parse().ok().filter(|x: &f64| x.is_finite())?;
    Some(if v.ends_with('%') { x / 100. } else { x })
}
/// The id inside `url(#id)`.
fn reference(v: &str) -> Option<&str> {
    Some(v.trim().strip_prefix("url(")?.split(')').next()?.trim().trim_matches(['"', '\'']).trim_start_matches('#'))
}

impl<'a> Reader<'a> {
    /// Every property set on an element, the strongest last.
    fn declared(&self, e: &'a Node, mut set: impl FnMut(&str, &str)) {
        for k in PROPERTIES {
            if let Some(v) = e.attr(k) {
                set(k, v);
            }
        }
        let mut list = |d: &str| {
            for (k, v) in d.split(';').filter_map(|d| d.split_once(':')) {
                set(k.trim(), v.trim().trim_end_matches("!important").trim());
            }
        };
        if !self.rules.is_empty() {
            let id = e.attr("id");
            let classes: Vec<&str> = e.attr("class").unwrap_or("").split_whitespace().take(20).collect();
            for strength in 0..3 {
                for (s, body) in &self.rules {
                    let on = match strength {
                        0 => **s == *e.name,
                        1 => s.strip_prefix('.').is_some_and(|c| classes.contains(&c)),
                        _ => s.strip_prefix('#').is_some_and(|c| Some(c) == id),
                    };
                    if on {
                        list(body);
                    }
                }
            }
        }
        list(e.attr("style").unwrap_or(""));
    }
    /// The style of an element: inherited, then its own. Opacity multiplies.
    fn style_of(&mut self, e: &'a Node, parent: &Style, m: &M) -> Style {
        let mut s = parent.clone();
        let mut own = 1.;
        let mut fills = None;
        let mut strokes = None;
        self.declared(e, |k, v| {
            let num = |v: &str| fraction(v).map_or(1., |x| x.clamp(0., 1.));
            match k {
                "fill" => fills = Some(v.to_string()),
                "stroke" => strokes = Some(v.to_string()),
                "stroke-linecap" => {
                    s.cap = match v.trim() {
                        "round" => LineCap::Round,
                        "square" => LineCap::Square,
                        _ => LineCap::Flat,
                    }
                }
                "stroke-linejoin" => {
                    s.join = match v.trim() {
                        "round" => LineJoin::Round,
                        "bevel" => LineJoin::Bevel,
                        _ => LineJoin::miter(s.miter),
                    }
                }
                "stroke-miterlimit" => {
                    if let Some(v) = v.trim().parse::<f64>().ok().filter(|v| *v >= 1.) {
                        s.miter = v;
                        if let LineJoin::Miter(_) = s.join {
                            s.join = LineJoin::miter(v);
                        }
                    }
                }
                "stroke-width" => {
                    if let Some(w) = length(v) {
                        s.width = w.max(0.);
                    }
                }
                "stroke-dasharray" => s.dashed = numbers(v).iter().any(|x| *x > 0.),
                "opacity" => own = num(v),
                "fill-opacity" => s.fill_opacity = num(v),
                "stroke-opacity" => s.stroke_opacity = num(v),
                "display" if v.trim() == "none" => s.visible = false,
                "visibility" => s.visible = v.trim() != "hidden",
                "font-family" => {
                    let n = v.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']);
                    s.font.family = match n {
                        "" | "sans-serif" => "Liberation Sans",
                        "serif" => "Liberation Serif",
                        "monospace" => "Liberation Mono",
                        n => n,
                    }
                    .into();
                }
                "font-size" => {
                    if let Some(w) = length(v) {
                        s.font.size = w.clamp(0., 10_000.);
                    }
                }
                "font-weight" => s.font.bold = matches!(v.trim(), "bold" | "bolder" | "600" | "700" | "800" | "900"),
                "font-style" => s.font.italic = matches!(v.trim(), "italic" | "oblique"),
                "text-anchor" => s.font.anchor = match v.trim() { "middle" => 0.5, "end" => 1., _ => 0. },
                _ => {}
            }
        });
        s.opacity *= own;
        if let Some(v) = strokes {
            // A stroke has one colour: that of its gradient, on average.
            let id = reference(&v);
            if let Some(k) = id.and_then(|i| self.gradient(i)) {
                let (c, a) = mean(&self.d.gradients[k]);
                s.stroke = Some(c);
                s.stroke_opacity *= a as f64;
            } else {
                let v = if id.is_some() { v.split_once(')').map(|x| x.1).filter(|r| !r.trim().is_empty()).unwrap_or("gray") } else { &v };
                if let Some(c) = color(v) {
                    s.stroke = c;
                }
            }
        }
        match fills {
            Some(v) => match reference(&v) {
                Some(i) => {
                    let other = || v.split_once(')').map(|x| x.1.trim()).filter(|r| !r.is_empty()).and_then(color).unwrap_or(Some(0x808080)).map(Fill::Solid);
                    s.fill = self.gradient(i).map(|k| Fill::Gradient(k, *m)).or_else(other);
                }
                None => {
                    if let Some(c) = color(&v) {
                        s.fill = c.map(Fill::Solid);
                    }
                }
            },
            // The units of an inherited gradient are those of the shape that uses it.
            None => {
                if let Some(Fill::Gradient(_, n)) = &mut s.fill {
                    *n = *m;
                }
            }
        }
        s
    }
    /// A gradient by its id, with what it takes from the ones it points to.
    fn gradient(&mut self, id: &str) -> Option<usize> {
        if let Some(k) = self.known.get(id) {
            return *k;
        }
        let first = *self.ids.get(id)?;
        let mut chain = vec![first];
        while let Some(n) = chain.last().and_then(|n| n.attr("href")).and_then(|h| self.ids.get(h.trim().trim_start_matches('#'))) {
            if chain.len() >= 8 {
                break;
            }
            chain.push(n);
        }
        let k = if first.is("linearGradient") || first.is("radialGradient") {
            let radial = first.is("radialGradient");
            let of = |k: &str| chain.iter().find_map(|n| n.attr(k));
            let at = |k: &str, d: f64| of(k).and_then(|v| if v.trim().ends_with('%') { fraction(v) } else { length(v) }).unwrap_or(d);
            let mut stops: Vec<GradientStop> = vec![];
            if let Some(n) = chain.iter().find(|n| n.child("stop").is_some()) {
                for s in n.all_items("stop").take(100) {
                    let (mut c, mut a) = (0, 1.);
                    let mut set = |k: &str, v: &str| match k {
                        "stop-color" => c = color(v).flatten().unwrap_or(c),
                        "stop-opacity" => a = fraction(v).map_or(1., |x| x.clamp(0., 1.)),
                        _ => {}
                    };
                    for k in ["stop-color", "stop-opacity"] {
                        if let Some(v) = s.attr(k) {
                            set(k, v);
                        }
                    }
                    self.declared(s, set);
                    let o = s.attr("offset").and_then(fraction).unwrap_or(0.).clamp(0., 1.) as f32;
                    stops.push((o.max(stops.last().map_or(0., |s| s.0)), c, a as f32));
                }
            }
            (!stops.is_empty()).then(|| {
                let at = if radial { [at("cx", 0.5), at("cy", 0.5), at("r", 0.5), 0.] } else { [at("x1", 0.), at("y1", 0.), at("x2", 1.), at("y2", 0.)] };
                self.d.gradients.push(Gradient { radial, at, boxed: of("gradientUnits") != Some("userSpaceOnUse"), transform: of("gradientTransform").map_or(ID, transform), stops });
                self.d.gradients.len() - 1
            })
        } else {
            None
        };
        self.known.insert(id.into(), k);
        k
    }
}

fn transform(v: &str) -> M {
    let mut m = ID;
    let mut r = v;
    while let Some(i) = r.find('(') {
        let name = r[..i].trim().trim_start_matches(',').trim();
        let Some(f) = r[i..].find(')') else { break };
        let a: Vec<f64> = r[i + 1..i + f].split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse().ok()).filter(|x: &f64| x.is_finite()).collect();
        let t = match (name, &a[..]) {
            ("matrix", [a, b, c, d, e, f]) => [*a, *b, *c, *d, *e, *f],
            ("translate", [x]) => [1., 0., 0., 1., *x, 0.],
            ("translate", [x, y]) => [1., 0., 0., 1., *x, *y],
            ("scale", [k]) => [*k, 0., 0., *k, 0., 0.],
            ("scale", [x, y]) => [*x, 0., 0., *y, 0., 0.],
            ("rotate", [g, rest @ ..]) => {
                let (s, c) = g.to_radians().sin_cos();
                let r = [c, s, -s, c, 0., 0.];
                match rest {
                    [cx, cy] => mul(&mul(&[1., 0., 0., 1., *cx, *cy], &r), &[1., 0., 0., 1., -cx, -cy]),
                    _ => r,
                }
            }
            ("skewX", [g]) => [1., 0., g.to_radians().tan(), 1., 0., 0.],
            ("skewY", [g]) => [1., g.to_radians().tan(), 0., 1., 0., 0.],
            _ => ID,
        };
        m = mul(&m, &t);
        r = &r[i + f + 1..];
    }
    m
}

struct Reader<'a> {
    d: Drawing,
    ids: HashMap<&'a str, &'a Node>,
    rules: Vec<(String, String)>,
    /// Gradients already read, by id.
    known: HashMap<String, Option<usize>>,
    shapes: usize,
    points: usize,
    elements: usize,
}

impl<'a> Reader<'a> {
    fn element(&mut self, e: &'a Node, m: &M, parent: &Style, depth: usize) {
        self.elements += 1;
        if depth > 64 || self.shapes >= MAX_SHAPES || self.elements > MAX_ELEMENTS {
            return;
        }
        let m = match e.attr("transform") {
            Some(t) => mul(m, &transform(t)),
            None => *m,
        };
        let st = self.style_of(e, parent, &m);
        if !st.visible && !matches!(&*e.name, "svg" | "g" | "a" | "switch") || e.attr("display") == Some("none") {
            return;
        }
        let clip = e.attr("clip-path").and_then(reference).and_then(|i| self.ids.get(i).copied()).and_then(|c| self.clip(c, &m));
        if let Some(c) = clip {
            self.d.items.push(Item::Clip(c));
        }
        self.content(e, &m, st, depth);
        if clip.is_some() {
            self.d.items.push(Item::EndClip);
        }
    }
    /// The rectangle around the shapes of a clip path.
    fn clip(&mut self, e: &'a Node, m: &M) -> Option<[f64; 4]> {
        if !e.is("clipPath") || e.attr("clipPathUnits") == Some("objectBoundingBox") {
            return None;
        }
        let m = e.attr("transform").map_or(*m, |t| mul(m, &transform(t)));
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for c in e.children.iter().take(100) {
            let m = c.attr("transform").map_or(m, |t| mul(&m, &transform(t)));
            for p in points(&geometry(c)?) {
                let p = ap(&m, p);
                b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)];
            }
        }
        (b[2] > b[0] && b[3] > b[1] && b.iter().all(|x| x.is_finite())).then_some(b)
    }
    fn content(&mut self, e: &'a Node, m: &M, st: Style, depth: usize) {
        let n = |k: &str| e.attr(k).and_then(length).unwrap_or(0.);
        match &*e.name {
            "svg" | "g" | "a" | "switch" | "symbol" => {
                if e.is("symbol") && depth == 0 {
                    return;
                }
                for c in &e.children {
                    // A symbol is only seen where it is used.
                    if !c.is("symbol") {
                        self.element(c, m, &st, depth + 1);
                    }
                }
            }
            "use" => {
                let Some(t) = e.attr("href").and_then(|h| self.ids.get(h.trim().trim_start_matches('#')).copied()) else { return };
                self.element(t, &mul(m, &[1., 0., 0., 1., n("x"), n("y")]), &st, depth + 1);
            }
            "text" => {
                let mut text = String::new();
                let mut at = (n("x"), n("y"));
                e.walk(&mut |t| {
                    if text.is_empty() && t.is("tspan") {
                        let n = |k: &str| t.attr(k).and_then(|v| length(v.split([' ', ',']).next()?));
                        at = (n("x").unwrap_or(at.0), n("y").unwrap_or(at.1));
                    }
                    if text.len() < 2000 && matches!(&*t.name, "text" | "tspan" | "a") {
                        text.push_str(&t.text);
                    }
                });
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    self.shapes += 1;
                    self.d.items.push(Item::Text { text, m: mul(m, &[1., 0., 0., 1., at.0, at.1]), style: st });
                }
            }
            "image" => {
                // Only the ones inside the file, and never another vector picture.
                let data = e.attr("href").and_then(|h| h.trim().strip_prefix("data:image/")?.split_once(";base64,")).and_then(|x| base64(x.1));
                let (w, h) = (n("width"), n("height"));
                match data.filter(|d| w > 0. && h > 0. && crate::canvas::image_dims(d).is_some()) {
                    Some(d) => {
                        self.shapes += 1;
                        self.d.items.push(Item::Image { data: Arc::new(d), m: mul(m, &[w, 0., 0., h, n("x"), n("y")]), alpha: st.opacity as f32 });
                    }
                    None => self.d.skipped += 1,
                }
            }
            "defs" | "title" | "desc" | "metadata" | "style" | "clipPath" | "mask" | "linearGradient" | "radialGradient" | "pattern" | "filter" | "marker" | "namedview" | "foreignObject" | "script" => {}
            _ => match geometry(e) {
                Some(segs) => self.shape(segs, m, st),
                None => self.d.skipped += 1,
            },
        }
    }
    fn shape(&mut self, segs: Vec<Sec>, m: &M, st: Style) {
        if segs.len() < 2 || st.fill.is_none() && st.stroke.is_none() {
            return;
        }
        self.points += segs.len();
        self.shapes += 1;
        if self.points > MAX_POINTS {
            return;
        }
        let segs = segs
            .into_iter()
            .map(|s| match s {
                Sec::M(x, y) => {
                    let p = ap(m, (x, y));
                    Sec::M(p.0, p.1)
                }
                Sec::L(x, y) => {
                    let p = ap(m, (x, y));
                    Sec::L(p.0, p.1)
                }
                Sec::C(a, b, c, d, x, y) => {
                    let (p, q, r) = (ap(m, (a, b)), ap(m, (c, d)), ap(m, (x, y)));
                    Sec::C(p.0, p.1, q.0, q.1, r.0, r.1)
                }
                Sec::Z => Sec::Z,
            })
            .collect();
        let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        self.d.items.push(Item::Shape(Shape { segs, style: st, k }));
    }
}

/// The outline of a basic shape, in its own units; `None` if it is something else.
fn geometry(e: &Node) -> Option<Vec<Sec>> {
    let n = |k: &str| e.attr(k).and_then(length).unwrap_or(0.);
    Some(match &*e.name {
        "path" => path(e.attr("d").unwrap_or("")),
        "rect" => {
            let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
            if w <= 0. || h <= 0. {
                return Some(vec![]);
            }
            let (rx, ry) = (e.attr("rx").and_then(length), e.attr("ry").and_then(length));
            let (rx, ry) = (rx.or(ry).unwrap_or(0.).min(w / 2.), ry.or(rx).unwrap_or(0.).min(h / 2.));
            if rx > 0. && ry > 0. {
                rounded(x, y, w, h, rx, ry)
            } else {
                vec![Sec::M(x, y), Sec::L(x + w, y), Sec::L(x + w, y + h), Sec::L(x, y + h), Sec::Z]
            }
        }
        "circle" => ellipse(n("cx"), n("cy"), n("r"), n("r")),
        "ellipse" => ellipse(n("cx"), n("cy"), n("rx"), n("ry")),
        "line" => vec![Sec::M(n("x1"), n("y1")), Sec::L(n("x2"), n("y2"))],
        "polyline" | "polygon" => {
            let v = numbers(e.attr("points").unwrap_or(""));
            let mut s: Vec<Sec> = v.chunks_exact(2).enumerate().map(|(i, p)| if i == 0 { Sec::M(p[0], p[1]) } else { Sec::L(p[0], p[1]) }).collect();
            if e.is("polygon") && !s.is_empty() {
                s.push(Sec::Z);
            }
            s
        }
        _ => return None,
})
}
fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<Sec> {
    if rx <= 0. || ry <= 0. {
        return vec![];
    }
    // Four cubic quarters.
    let k = 0.552_284_75;
    let (ox, oy) = (rx * k, ry * k);
    vec![
        Sec::M(cx + rx, cy),
        Sec::C(cx + rx, cy + oy, cx + ox, cy + ry, cx, cy + ry),
        Sec::C(cx - ox, cy + ry, cx - rx, cy + oy, cx - rx, cy),
        Sec::C(cx - rx, cy - oy, cx - ox, cy - ry, cx, cy - ry),
        Sec::C(cx + ox, cy - ry, cx + rx, cy - oy, cx + rx, cy),
        Sec::Z,
    ]
}
fn rounded(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Vec<Sec> {
    let k = 0.552_284_75;
    let (ox, oy) = (rx * (1. - k), ry * (1. - k));
    vec![
        Sec::M(x + rx, y),
        Sec::L(x + w - rx, y),
        Sec::C(x + w - ox, y, x + w, y + oy, x + w, y + ry),
        Sec::L(x + w, y + h - ry),
        Sec::C(x + w, y + h - oy, x + w - ox, y + h, x + w - rx, y + h),
        Sec::L(x + rx, y + h),
        Sec::C(x + ox, y + h, x, y + h - oy, x, y + h - ry),
        Sec::L(x, y + ry),
        Sec::C(x, y + oy, x + ox, y, x + rx, y),
        Sec::Z,
    ]
}

/// SVG path data, every command made absolute; quadratic curves and arcs become cubic ones.
pub fn path(d: &str) -> Vec<Sec> {
    let b = d.as_bytes();
    let mut i = 0;
    let num = |i: &mut usize| -> Option<f64> {
        while b.get(*i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            *i += 1;
        }
        let s = *i;
        if b.get(*i).is_some_and(|c| *c == b'-' || *c == b'+') {
            *i += 1;
        }
        let mut point = false;
        while let Some(c) = b.get(*i) {
            if c.is_ascii_digit() {
                *i += 1;
            } else if *c == b'.' && !point {
                point = true;
                *i += 1;
            } else if (*c == b'e' || *c == b'E') && *i > s {
                *i += 1;
                if b.get(*i).is_some_and(|c| *c == b'-' || *c == b'+') {
                    *i += 1;
                }
            } else {
                break;
            }
        }
        std::str::from_utf8(&b[s..*i]).ok()?.parse().ok().filter(|x: &f64| x.is_finite())
    };
    // An arc flag can be written without a separator ("a1 1 0 011 1").
    let flag = |i: &mut usize| -> Option<bool> {
        while b.get(*i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            *i += 1;
        }
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    };
    let mut v = vec![];
    let (mut pos, mut begin) = ((0., 0.), (0., 0.));
    // Last control point, for S and T.
    let mut ctl: Option<(u8, (f64, f64))> = None;
    let mut order = b'M';
    let mut turns = 0;
    while i < b.len() && turns < 2_000_000 {
        turns += 1;
        while b.get(i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            i += 1;
        }
        let Some(&c) = b.get(i) else { break };
        if c.is_ascii_alphabetic() {
            order = c;
            i += 1;
            if c.eq_ignore_ascii_case(&b'Z') {
                v.push(Sec::Z);
                pos = begin;
                ctl = None;
                continue;
            }
        }
        let rel = order.is_ascii_lowercase();
        let o = if rel { pos } else { (0., 0.) };
        let before = i;
        let up = order.to_ascii_uppercase();
        let reflejo = |kind: u8| match ctl {
            Some((k, p)) if k == kind => (2. * pos.0 - p.0, 2. * pos.1 - p.1),
            _ => pos,
        };
        match up {
            b'M' | b'L' | b'T' => {
                let (Some(x), Some(y)) = (num(&mut i), num(&mut i)) else { break };
                let p = (o.0 + x, o.1 + y);
                match up {
                    b'M' => {
                        v.push(Sec::M(p.0, p.1));
                        begin = p;
                        order = if rel { b'l' } else { b'L' };
                        ctl = None;
                    }
                    b'L' => {
                        v.push(Sec::L(p.0, p.1));
                        ctl = None;
                    }
                    _ => {
                        let q = reflejo(b'Q');
                        v.push(quad(pos, q, p));
                        ctl = Some((b'Q', q));
                    }
                }
                pos = p;
            }
            b'H' => {
                let Some(x) = num(&mut i) else { break };
                pos = (o.0 + x, pos.1);
                v.push(Sec::L(pos.0, pos.1));
                ctl = None;
            }
            b'V' => {
                let Some(y) = num(&mut i) else { break };
                pos = (pos.0, o.1 + y);
                v.push(Sec::L(pos.0, pos.1));
                ctl = None;
            }
            b'C' | b'S' => {
                let n = if up == b'C' { 6 } else { 4 };
                let a: Vec<f64> = (0..n).map_while(|_| num(&mut i)).collect();
                if a.len() < n {
                    break;
                }
                let (c1, c2, p) = if up == b'C' { ((o.0 + a[0], o.1 + a[1]), (o.0 + a[2], o.1 + a[3]), (o.0 + a[4], o.1 + a[5])) } else { (reflejo(b'C'), (o.0 + a[0], o.1 + a[1]), (o.0 + a[2], o.1 + a[3])) };
                v.push(Sec::C(c1.0, c1.1, c2.0, c2.1, p.0, p.1));
                ctl = Some((b'C', c2));
                pos = p;
            }
            b'Q' => {
                let a: Vec<f64> = (0..4).map_while(|_| num(&mut i)).collect();
                if a.len() < 4 {
                    break;
                }
                let (q, p) = ((o.0 + a[0], o.1 + a[1]), (o.0 + a[2], o.1 + a[3]));
                v.push(quad(pos, q, p));
                ctl = Some((b'Q', q));
                pos = p;
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (num(&mut i), num(&mut i), num(&mut i), flag(&mut i), flag(&mut i), num(&mut i), num(&mut i)) else { break };
                let p = (o.0 + x, o.1 + y);
                arc(&mut v, pos, p, rx.abs(), ry.abs(), rot, large, sweep);
                pos = p;
                ctl = None;
            }
            _ => i += 1,
        }
        if i == before {
            i += 1;
        }
    }
    v
}
fn quad(p0: (f64, f64), q: (f64, f64), p: (f64, f64)) -> Sec {
    let c1 = (p0.0 + 2. / 3. * (q.0 - p0.0), p0.1 + 2. / 3. * (q.1 - p0.1));
    let c2 = (p.0 + 2. / 3. * (q.0 - p.0), p.1 + 2. / 3. * (q.1 - p.1));
    Sec::C(c1.0, c1.1, c2.0, c2.1, p.0, p.1)
}
/// An elliptical arc as cubic curves (SVG implementation notes, F.6).
#[allow(clippy::too_many_arguments)]
fn arc(v: &mut Vec<Sec>, p0: (f64, f64), p1: (f64, f64), mut rx: f64, mut ry: f64, rot: f64, large: bool, sweep: bool) {
    if rx == 0. || ry == 0. || p0 == p1 {
        v.push(Sec::L(p1.0, p1.1));
        return;
    }
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((p0.0 - p1.0) / 2., (p0.1 - p1.1) / 2.);
    let (x1, y1) = (c * dx + s * dy, -s * dx + c * dy);
    let l = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if l > 1. {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = if den > 0. { (num / den).sqrt() } else { 0. };
    if large == sweep {
        k = -k;
    }
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let (cx, cy) = (c * cx1 - s * cy1 + (p0.0 + p1.0) / 2., s * cx1 + c * cy1 + (p0.1 + p1.1) / 2.);
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vx + uy * vy) / ((ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt());
        let a = a.clamp(-1., 1.).acos();
        if ux * vy - uy * vx < 0. { -a } else { a }
    };
    let t1 = angle(1., 0., (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    if !sweep && dt > 0. {
        dt -= std::f64::consts::TAU;
    } else if sweep && dt < 0. {
        dt += std::f64::consts::TAU;
    }
    let n = (dt.abs() / std::f64::consts::FRAC_PI_2).ceil().clamp(1., 8.) as usize;
    let d = dt / n as f64;
    let e = 4. / 3. * (d / 4.).tan();
    let pt = |t: f64| {
        let (st, ct) = t.sin_cos();
        (cx + rx * ct * c - ry * st * s, cy + rx * ct * s + ry * st * c)
    };
    let dp = |t: f64| {
        let (st, ct) = t.sin_cos();
        (-rx * st * c - ry * ct * s, -rx * st * s + ry * ct * c)
    };
    let mut t = t1;
    for _ in 0..n {
        let (a, b) = (pt(t), pt(t + d));
        let (da, db) = (dp(t), dp(t + d));
        v.push(Sec::C(a.0 + e * da.0, a.1 + e * da.1, b.0 - e * db.0, b.1 - e * db.1, b.0, b.1));
        t += d;
    }
}

/// End and control points.
pub fn points(segs: &[Sec]) -> impl Iterator<Item = (f64, f64)> + '_ {
    segs.iter().flat_map(|s| match *s {
        Sec::M(x, y) | Sec::L(x, y) => [Some((x, y)), None, None],
        Sec::C(a, b, c, d, x, y) => [Some((a, b)), Some((c, d)), Some((x, y))],
        Sec::Z => [None; 3],
    }).flatten()
}
fn bbox(p: impl Iterator<Item = (f64, f64)>) -> Option<[f64; 4]> {
    let b = p.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    (b[2] >= b[0] && b.iter().all(|x| x.is_finite())).then_some(b)
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut n) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        n += 1;
        if n == 4 {
            o.extend_from_slice(&acc.to_be_bytes()[1..]);
            (acc, n) = (0, 0);
        }
    }
    match n {
        2 => o.push((acc >> 4) as u8),
        3 => o.extend_from_slice(&((acc >> 2) as u16).to_be_bytes()),
        _ => {}
    }
    Some(o)
}

/// Whether everything in an SVG file can be shown, so its PNG is not needed.
pub fn readable(b: &[u8]) -> bool {
    read(b).is_ok_and(|d| d.skipped == 0 && !d.items.is_empty() && d.area().is_some())
}

impl Drawing {
    /// What is shown: what the file says, or what its shapes take.
    fn area(&self) -> Option<[f64; 4]> {
        self.view.or_else(|| {
            let b = bbox(self.shapes().flat_map(|s| points(&s.segs)))?;
            Some([b[0], b[1], (b[2] - b[0]).max(1.), (b[3] - b[1]).max(1.)])
        })
    }
}

/// Size it asks for, in pixels at 96 per inch.
pub(crate) fn size(b: &[u8]) -> Option<(f64, f64)> {
    let a = read(b).ok()?.area()?;
    Some((a[2], a[3]))
}

/// Draw commands that fill the rectangle from (0, 0) to (`w`, `h`).
pub(crate) fn play(b: &[u8], f: &mut Fonts, w: f64, h: f64) -> Option<Vec<Command>> {
    let d = read(b).ok()?;
    let a = d.area()?;
    let (sx, sy) = (w / a[2], h / a[3]);
    let base: M = [sx, 0., 0., sy, -a[0] * sx, -a[1] * sy];
    let scale = (sx * sy).sqrt();
    let mut o = vec![];
    let mut cover = 0.;
    let part = |a: f64, b: f64, size: f64| (b.clamp(0., size) - a.clamp(0., size)).max(0.) / size;
    for i in &d.items {
        match i {
            Item::Clip(c) => {
                let (p, q) = (ap(&base, (c[0], c[1])), ap(&base, (c[2], c[3])));
                o.push(Command::Clip { x: p.0 as f32, y: p.1 as f32, w: (q.0 - p.0) as f32, h: (q.1 - p.1) as f32 });
            }
            Item::EndClip => o.push(Command::EndClip),
            Item::Image { data, m, alpha } => {
                let m = mul(&base, m);
                let c = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|p| ap(&m, p)).map(|p| (p.0 as f32, p.1 as f32));
                cover += 1.;
                if c.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
                    o.push(Command::Figure(Box::new(Figure { contours: vec![(c.to_vec(), true)], fill: Some(Paint::Image { data: data.clone(), clip: [0.; 4], m: m.map(|x| x as f32), alpha: *alpha, look: Default::default() }), stroke: None })));
                }
            }
            Item::Text { text, m, style } => {
                let m = mul(&base, m);
                let color = match &style.fill {
                    Some(Fill::Solid(c)) => *c,
                    Some(Fill::Gradient(k, _)) => middle(&d.gradients[*k]),
                    None => continue,
                };
                let size = (style.font.size * (m[0] * m[3] - m[1] * m[2]).abs().sqrt()) as f32;
                if !(size.is_finite() && size > 0.) || style.opacity * style.fill_opacity < 0.1 {
                    continue;
                }
                let face = f.find(&style.font.family, style.font.bold, style.font.italic);
                let shape = f.shape_text(&face, text);
                let back = shape.width * size * style.font.anchor;
                let turn = m[1].atan2(m[0]) as f32;
                o.push(Command::Text { x: m[4] as f32 - back * turn.cos(), y: m[5] as f32 - back * turn.sin(), size, color, shape, rotation: -turn.to_degrees() });
            }
            Item::Shape(s) => {
                let Some(b) = bbox(points(&s.segs).map(|p| ap(&base, p))) else { continue };
                cover += part(b[0], b[2], w) * part(b[1], b[3], h) * if s.style.stroke.is_some() { 2. } else { 1. };
                if cover > MAX_COVER {
                    break;
                }
                let contours = contours(&s.segs, &base);
                let a = s.style.opacity * s.style.fill_opacity;
                let fill = s.style.fill.as_ref().and_then(|x| match x {
                    Fill::Solid(c) => Some(Paint::Solid(*c, a as f32)),
                    Fill::Gradient(k, m) => paint(&d.gradients[*k], &mul(&base, m), &s.segs, m, a),
                });
                let stroke = s.style.stroke.filter(|_| s.style.width > 0.).map(|color| Stroke {
                    thickness: (s.style.width * s.k * scale).min(1e5) as f32,
                    color,
                    alpha: (s.style.opacity * s.style.stroke_opacity) as f32,
                    dash: if s.style.dashed { Dash::Dashed } else { Dash::Solid },
                    cap: s.style.cap,
                    join: s.style.join,
                });
                if fill.is_some() || stroke.is_some() {
                    o.push(Command::Figure(Box::new(Figure { contours, fill, stroke })));
                }
            }
        }
    }
    let open = o.iter().filter(|c| matches!(c, Command::Clip { .. })).count() - o.iter().filter(|c| matches!(c, Command::EndClip)).count();
    o.extend((0..open).map(|_| Command::EndClip));
    Some(o)
}

/// What fills a shape, in the units of its path and with the opacity it says.
pub fn fill_of(d: &Drawing, s: &Shape) -> Option<Paint> {
    let a = s.style.opacity * s.style.fill_opacity;
    match s.style.fill.as_ref()? {
        Fill::Solid(c) => Some(Paint::Solid(*c, a as f32)),
        Fill::Gradient(k, m) => paint(d.gradients.get(*k)?, m, &s.segs, m, a),
    }
}

/// The colour of a gradient where only one can be shown.
pub fn middle(g: &Gradient) -> Color {
    crate::figure::color_at(&g.stops, 0.5).0
}

/// The colour and the opacity of a gradient, on average.
fn mean(g: &Gradient) -> (Color, f32) {
    const N: usize = 16;
    let (mut c, mut all) = ([0f32; 3], 0.);
    for i in 0..N {
        let (q, a) = crate::figure::color_at(&g.stops, (i as f32 + 0.5) / N as f32);
        for (c, by) in c.iter_mut().zip([16, 8, 0]) {
            *c += (q >> by & 255) as f32 * a;
        }
        all += a;
    }
    if all <= 0. {
        return (0, 0.);
    }
    (c.iter().fold(0, |o, c| o << 8 | (c / all).round() as Color), all / N as f32)
}

/// A gradient on a shape. `m` takes its units to the picture; `own`, to those of `segs`.
fn paint(g: &Gradient, m: &M, segs: &[Sec], own: &M, alpha: f64) -> Option<Paint> {
    let mut m = *m;
    if g.boxed {
        let back = inverse(own)?;
        let b = bbox(points(segs).map(|p| ap(&back, p)))?;
        m = mul(&m, &[b[2] - b[0], 0., 0., b[3] - b[1], b[0], b[1]]);
    }
    let m = mul(&m, &g.transform);
    let stops: Vec<GradientStop> = g.stops.iter().map(|s| (s.0, s.1, s.2 * alpha as f32)).collect();
    let last = stops.last().map(|s| Paint::Solid(s.1, s.2));
    let [a, b, c, d] = g.at;
    let pt = |p: (f64, f64)| (p.0 as f32, p.1 as f32);
    let ok = |v: &[f64]| v.iter().all(|x| x.is_finite() && x.abs() < 1e7);
    if g.radial {
        let (o, r) = (ap(&m, (a, b)), c * (m[0] * m[3] - m[1] * m[2]).abs().sqrt());
        return if ok(&[o.0, o.1, r]) && r > 0. { Some(Paint::Radial { center: pt(o), radio: r as f32, stops }) } else { last };
    }
    // Lines of the same colour stay straight, but no longer square to the axis: the axis that is
    // painted is the one square to them.
    let (dx, dy) = (c - a, d - b);
    let l = dx * dx + dy * dy;
    let Some(i) = inverse(&m).filter(|_| l > 0.) else { return last };
    let (gx, gy) = ((i[0] * dx + i[1] * dy) / l, (i[2] * dx + i[3] * dy) / l);
    let n = gx * gx + gy * gy;
    let p = ap(&m, (a, b));
    let q = (p.0 + gx / n, p.1 + gy / n);
    if ok(&[p.0, p.1, q.0, q.1]) { Some(Paint::Linear { a: pt(p), b: pt(q), stops }) } else { last }
}
fn inverse(m: &M) -> Option<M> {
    let d = m[0] * m[3] - m[1] * m[2];
    if !(d.is_finite() && d != 0.) {
        return None;
    }
    let r = [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d];
    Some([r[0], r[1], r[2], r[3], -(r[0] * m[4] + r[2] * m[5]), -(r[1] * m[4] + r[3] * m[5])])
}

/// The path as polylines.
fn contours(segs: &[Sec], m: &M) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut o: Vec<(Vec<(f32, f32)>, bool)> = vec![];
    let to = |x: f64, y: f64| {
        let p = ap(m, (x, y));
        (p.0.clamp(-1e6, 1e6) as f32, p.1.clamp(-1e6, 1e6) as f32)
    };
    for s in segs {
        // After closing it, a path goes on from where it began.
        if !matches!(s, Sec::M(..) | Sec::Z) && o.last().is_none_or(|c| c.1) {
            let p = o.last().and_then(|c| c.0.first().copied()).unwrap_or_default();
            o.push((vec![p], false));
        }
        match *s {
            Sec::M(x, y) => o.push((vec![to(x, y)], false)),
            Sec::L(x, y) => o.last_mut().into_iter().for_each(|c| c.0.push(to(x, y))),
            Sec::C(a, b, c, d, x, y) => {
                let Some(v) = o.last_mut().map(|c| &mut c.0) else { continue };
                let (p, q, r, t) = (v.last().copied().unwrap_or_default(), to(a, b), to(c, d), to(x, y));
                let long = [p, q, r, t].windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum::<f32>();
                let n = (long.sqrt() * 0.9).ceil().clamp(2., 40.) as usize;
                for i in 1..=n {
                    let k = i as f32 / n as f32;
                    let j = 1. - k;
                    let e = [j * j * j, 3. * j * j * k, 3. * j * k * k, k * k * k];
                    v.push((e[0] * p.0 + e[1] * q.0 + e[2] * r.0 + e[3] * t.0, e[0] * p.1 + e[1] * q.1 + e[2] * r.1 + e[3] * t.1));
                }
            }
            Sec::Z => o.last_mut().into_iter().for_each(|c| c.1 = true),
        }
    }
    o.retain(|c| c.0.len() > 1);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(s: &str) -> Vec<Command> {
        play(s.as_bytes(), &mut Fonts::default(), 100., 100.).unwrap()
    }
    fn pixels(s: &str) -> Vec<u32> {
        crate::metafile::pixels(s.as_bytes(), &mut Fonts::default(), 100, 100, [0.; 4], 0).unwrap()
    }

    #[test]
    fn arcs_end_where_they_say() {
        let v = path("M0 0 A10 10 0 0 1 20 0");
        assert!(matches!(v.last(), Some(Sec::C(.., x, y)) if (x - 20.).abs() < 1e-6 && y.abs() < 1e-6), "{v:?}");
    }
    #[test]
    fn known_by_its_beginning() {
        assert!(is_svg(b"\xEF\xBB\xBF<?xml version='1.0'?><!-- x --><svg>"));
        assert!(is_svg(b"<s:svg xmlns:s='x'/>"));
        assert!(!is_svg(b"<html/>") && !is_svg(b"\x89PNG<svg") && !is_svg(b""));
        assert_eq!(crate::metafile::size(b"<svg width='1in' viewBox='0 0 2 1'/>"), Some((96., 48.)));
    }
    #[test]
    fn colours_classes_and_use() {
        let p = pixels("<svg viewBox='0 0 10 10'><style>.a{fill:#f00} #b{fill:#00f}</style><defs><rect id='r' width='5' height='5'/></defs><rect class='a' width='5' height='5'/><rect id='b' class='a' x='5' width='5' height='5'/><use href='#r' y='5' fill='lime'/></svg>");
        assert_eq!([p[2020], p[2070], p[7020], p[7070]], [0xFFFF0000, 0xFF0000FF, 0xFF00FF00, 0]);
    }
    #[test]
    fn gradients() {
        // Across the box, with what it takes from another one.
        let p = pixels("<svg viewBox='0 0 10 10'><linearGradient id='s'><stop offset='0' stop-color='#000'/><stop offset='100%' style='stop-color:#fff'/></linearGradient><linearGradient id='g' xmlns:xlink='x' xlink:href='#s' y2='1' x2='0'/><rect width='10' height='10' fill='url(#g)'/></svg>");
        let v = |y: usize| p[y * 100 + 50] & 0xFF;
        assert!(v(5) < 25 && (110..145).contains(&v(50)) && v(95) > 230, "{} {} {}", v(5), v(50), v(95));
        // Turned units: the lines of the same colour are square to the axis of the picture.
        let c = commands("<svg viewBox='0 0 20 10'><linearGradient id='g' gradientUnits='userSpaceOnUse' x1='0' x2='20'><stop stop-color='red'/><stop offset='1' stop-color='blue'/></linearGradient><rect width='20' height='10' fill='url(#g)'/></svg>");
        let [Command::Figure(g)] = &c[..] else { panic!("{c:?}") };
        assert!(matches!(&g.fill, Some(Paint::Linear { a, b, .. }) if a.0.abs() < 0.01 && (b.0 - 100.).abs() < 0.01 && (a.1 - b.1).abs() < 0.01), "{g:?}");
        assert_eq!(pixels("<svg viewBox='0 0 9 9'><radialGradient id='g'><stop stop-color='red'/></radialGradient><rect width='9' height='9' fill='url(#g)'/></svg>")[5050], 0xFFFF0000);
    }
    #[test]
    fn strokes_with_a_gradient_and_round_corners() {
        let c = commands("<svg viewBox='0 0 10 10'><linearGradient id='g'><stop stop-color='#fff'/><stop offset='1' stop-color='#fff' stop-opacity='.4'/></linearGradient><path d='M1 1H9V9Z' fill='none' stroke='url(#g)' stroke-opacity='.5'/></svg>");
        let [Command::Figure(g)] = &c[..] else { panic!("{c:?}") };
        let s = g.stroke.unwrap();
        assert!(s.color == 0xFFFFFF && (s.alpha - 0.35).abs() < 0.01 && s.dash == Dash::Solid, "{s:?}");
        // A corner ends in a point, if it is not too long; and the round end of an open line goes past it.
        let of = |a: &str| pixels(&format!("<svg viewBox='0 0 10 10'><path d='M1 3H5L1 7Z' fill='none' stroke='red' {a}/><path d='M1 9H5' stroke='red' {a}/></svg>"));
        let (sharp, round) = (of(""), of("style='stroke-linejoin:round;stroke-linecap:round'"));
        assert_eq!([sharp[27 * 100 + 58], round[27 * 100 + 58], sharp[90 * 100 + 53], round[90 * 100 + 53]], [0xFFFF0000, 0, 0, 0xFFFF0000]);
        // That one is 2.6 times as long as the line is wide.
        for (limit, point) in [("2.5", 0), ("2.7", 0xFFFF0000), ("-1", 0xFFFF0000), ("1e99", 0xFFFF0000)] {
            assert_eq!(of(&format!("stroke-miterlimit='{limit}'"))[27 * 100 + 58], point, "{limit}");
        }
    }
    #[test]
    fn clips_text_and_pictures() {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let c = commands(&format!("<svg viewBox='0 0 100 100'><clipPath id='c'><rect width='50' height='50'/></clipPath><g clip-path='url(#c)'><image width='9' height='9' href='data:image/png;base64,{png}'/></g><text x='50' y='50' text-anchor='middle' font-size='10'>a <tspan>b</tspan></text><image width='9' height='9' href='http://x/a.png'/></svg>"));
        assert!(matches!(&c[..], [Command::Clip { w: 50., .. }, Command::Figure(_), Command::EndClip, Command::Text { x, size: 10., .. }] if *x < 50.), "{c:?}");
    }
    #[test]
    fn hostile_files_end() {
        // Each `use` doubles the one before it.
        let mut s = String::from("<svg viewBox='0 0 9 9'><rect id='a0' width='9' height='9'/>");
        for i in 1..60 {
            s += &format!("<g id='a{i}'><use href='#a{0}'/><use href='#a{0}'/></g>", i - 1);
        }
        assert!(commands(&(s + "</svg>")).len() <= MAX_COVER as usize + 1);
        assert!(commands("<svg viewBox='0 0 9 9'><g id='a'><use href='#a'/></g></svg>").is_empty());
        assert!(commands("<svg viewBox='0 0 9 9'><linearGradient id='g' href='#g'/><rect fill='url(#g)' width='9' height='9'/></svg>").len() == 1);
        assert!(read(br#"<!DOCTYPE svg [<!ENTITY a "aaaa">]><svg/>"#).is_err());
        assert!(play(b"<svg><path d='M0 0 L 1e400 5 a 1 1 0 0 0'/></svg>", &mut Fonts::default(), 9., 9.).is_none());
    }
}
