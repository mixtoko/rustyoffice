//! SVG import for RustyDraw: the shapes of an SVG file (paths, rectangles, circles, ellipses,
//! lines, polylines and polygons, in groups with transforms) become editable ODG paths with
//! their fill and stroke. The result is a one-page ODG that `to_pptx` reads like any other, so
//! the editor pastes its shapes. Text, gradients, patterns, CSS classes, `use`, clipping and
//! filters are left out (`skipped` counts them).
use super::dom::{self, El, Node};
use std::fmt::Write;
use std::io::Write as _;

/// Largest SVG read, in bytes.
const MAX_BYTES: usize = 20 << 20;
/// Most shapes taken from one file.
const MAX_SHAPES: usize = 5000;
/// Most points in all paths together.
const MAX_POINTS: usize = 500_000;
/// CSS pixels to centimetres.
const PX_CM: f64 = 2.54 / 96.;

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
pub(super) enum Sec {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    Z,
}

#[derive(Clone, Debug)]
struct Style {
    fill: Option<u32>,
    stroke: Option<u32>,
    width: f64,
    opacity: f64,
    fill_opacity: f64,
    stroke_opacity: f64,
    visible: bool,
}
impl Default for Style {
    fn default() -> Style {
        Style { fill: Some(0), stroke: None, width: 1., opacity: 1., fill_opacity: 1., stroke_opacity: 1., visible: true }
    }
}

/// What came out of an SVG.
pub struct Imported {
    /// A one-page ODG with the shapes, at their size.
    pub odg: Vec<u8>,
    pub shapes: usize,
    /// Elements left out (text, images, `use`...).
    pub skipped: usize,
    /// What the file shows, from the corner of its shapes, in CSS pixels (left, top, width and
    /// height), if it says it.
    pub view: Option<[f64; 4]>,
}

/// Reads an SVG file.
pub fn import(svg: &[u8]) -> Result<Imported, String> {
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
    let root = dom::read(s.as_bytes())?;
    if local(&root.n) != "svg" {
        return Err("no es un archivo SVG".into());
    }
    let mut r = Reader { shapes: vec![], skipped: 0, points: 0 };
    // The root's size and viewBox: user units to CSS pixels.
    let vb: Vec<f64> = root.attr("viewBox").unwrap_or("").split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse().ok()).collect();
    let (w, h) = (root.attr("width").and_then(length), root.attr("height").and_then(length));
    let base = match vb[..] {
        [x, y, vw, vh] if vw > 0. && vh > 0. => {
            let (sx, sy) = (w.map_or(1., |w| w / vw), h.map_or(1., |h| h / vh));
            // `preserveAspectRatio` is taken as the default: uniform, centred.
            let k = if w.is_some() && h.is_some() { sx.min(sy) } else if w.is_some() { sx } else { sy };
            [k, 0., 0., k, -x * k, -y * k]
        }
        _ => ID,
    };
    r.element(&root, &base, &Style::default(), 0);
    if r.shapes.is_empty() {
        return Err("el SVG no tiene formas que se puedan importar".into());
    }
    let n = r.shapes.len();
    let view = match (vb.get(2..4), w, h) {
        (Some(v), Some(w), Some(h)) if base != ID || v[0] > 0. && v[1] > 0. => Some([(v[0] * base[0] - w) / 2., (v[1] * base[0] - h) / 2., w, h]),
        (Some(v), ..) if v[0] > 0. && v[1] > 0. => Some([0., 0., v[0] * base[0], v[1] * base[0]]),
        (_, Some(w), Some(h)) => Some([0., 0., w, h]),
        _ => None,
    };
    let corner = corner(&r.shapes);
    let view = view.map(|v| [v[0] - corner.0, v[1] - corner.1, v[2], v[3]]);
    Ok(Imported { odg: odg(&r.shapes), shapes: n, skipped: r.skipped, view })
}

fn local(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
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
    if v.starts_with("url(") {
        // A gradient or pattern: its fallback colour if there is one.
        return v.split_once(')').map(|x| x.1.trim()).filter(|r| !r.is_empty()).and_then(color).or(Some(Some(0x808080)));
    }
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            3 => Some(Some(((n >> 8) & 0xF) * 0x110000 + ((n >> 4) & 0xF) * 0x1100 + (n & 0xF) * 0x11)),
            6 => Some(Some(n)),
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

/// The style of an element: inherited, then its attributes, then its `style`.
fn style_of(e: &El, parent: &Style) -> Style {
    let mut s = Style { opacity: 1., ..parent.clone() };
    let mut set = |k: &str, v: &str| {
        let num = |v: &str| v.trim().trim_end_matches('%').parse::<f64>().ok().filter(|x| x.is_finite()).map(|x| if v.trim().ends_with('%') { x / 100. } else { x }.clamp(0., 1.));
        match k.trim() {
            "fill" => {
                if let Some(c) = color(v) {
                    s.fill = c;
                }
            }
            "stroke" => {
                if let Some(c) = color(v) {
                    s.stroke = c;
                }
            }
            "stroke-width" => {
                if let Some(w) = length(v) {
                    s.width = w.max(0.);
                }
            }
            "opacity" => s.opacity = num(v).unwrap_or(1.),
            "fill-opacity" => s.fill_opacity = num(v).unwrap_or(1.),
            "stroke-opacity" => s.stroke_opacity = num(v).unwrap_or(1.),
            "display" if v.trim() == "none" => s.visible = false,
            "visibility" if v.trim() == "hidden" => s.visible = false,
            _ => {}
        }
    };
    for (k, v) in &e.a {
        set(k, v);
    }
    for d in e.attr("style").unwrap_or("").split(';') {
        if let Some((k, v)) = d.split_once(':') {
            set(k, v);
        }
    }
    s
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

struct Shape {
    segs: Vec<Sec>,
    style: Style,
    /// Scale of the stroke width.
    k: f64,
}

struct Reader {
    shapes: Vec<Shape>,
    skipped: usize,
    points: usize,
}

impl Reader {
    fn element(&mut self, e: &El, m: &M, parent: &Style, depth: usize) {
        if depth > 64 || self.shapes.len() >= MAX_SHAPES {
            return;
        }
        let st = style_of(e, parent);
        if !st.visible {
            return;
        }
        let m = match e.attr("transform") {
            Some(t) => mul(m, &transform(t)),
            None => *m,
        };
        let n = |k: &str| e.attr(k).and_then(length).unwrap_or(0.);
        let segs = match local(&e.n) {
            "svg" | "g" | "a" | "switch" => {
                for h in &e.h {
                    if let Node::E(c) = h {
                        self.element(c, &m, &st, depth + 1);
                    }
                }
                return;
            }
            "defs" | "title" | "desc" | "metadata" | "style" | "symbol" | "clipPath" | "mask" | "linearGradient" | "radialGradient" | "pattern" | "filter" | "marker" => return,
            "path" => path(e.attr("d").unwrap_or("")),
            "rect" => {
                let (x, y, w, h) = (n("x"), n("y"), n("width"), n("height"));
                if w <= 0. || h <= 0. {
                    return;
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
                let v: Vec<f64> = e.attr("points").unwrap_or("").split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse().ok()).filter(|x: &f64| x.is_finite()).take(200_000).collect();
                let mut s: Vec<Sec> = v.chunks_exact(2).enumerate().map(|(i, p)| if i == 0 { Sec::M(p[0], p[1]) } else { Sec::L(p[0], p[1]) }).collect();
                if local(&e.n) == "polygon" && !s.is_empty() {
                    s.push(Sec::Z);
                }
                s
            }
            _ => {
                self.skipped += 1;
                return;
            }
        };
        if segs.len() < 2 || st.fill.is_none() && st.stroke.is_none() {
            return;
        }
        self.points += segs.len();
        if self.points > MAX_POINTS {
            return;
        }
        let segs = segs
            .into_iter()
            .map(|s| match s {
                Sec::M(x, y) => {
                    let p = ap(&m, (x, y));
                    Sec::M(p.0, p.1)
                }
                Sec::L(x, y) => {
                    let p = ap(&m, (x, y));
                    Sec::L(p.0, p.1)
                }
                Sec::C(a, b, c, d, x, y) => {
                    let (p, q, r) = (ap(&m, (a, b)), ap(&m, (c, d)), ap(&m, (x, y)));
                    Sec::C(p.0, p.1, q.0, q.1, r.0, r.1)
                }
                Sec::Z => Sec::Z,
            })
            .collect();
        let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        self.shapes.push(Shape { segs, style: st, k });
    }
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
pub(super) fn path(d: &str) -> Vec<Sec> {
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

/// The ODG with each shape as a `draw:path`, on a page as large as the drawing.
/// Left and top end of the points of all the shapes.
fn corner(shapes: &[Shape]) -> (f64, f64) {
    let mut c = (f64::MAX, f64::MAX);
    let mut see = |x: f64, y: f64| c = (c.0.min(x), c.1.min(y));
    for g in shapes.iter().flat_map(|s| &s.segs) {
        match *g {
            Sec::M(x, y) | Sec::L(x, y) => see(x, y),
            Sec::C(a, b, c, d, x, y) => {
                see(a, b);
                see(c, d);
                see(x, y);
            }
            Sec::Z => {}
        }
    }
    c
}
fn odg(shapes: &[Shape]) -> Vec<u8> {
    let pts = |s: &Shape| -> Vec<(f64, f64)> {
        s.segs.iter().flat_map(|g| match *g {
            Sec::M(x, y) | Sec::L(x, y) => vec![(x, y)],
            Sec::C(a, b, c, d, x, y) => vec![(a, b), (c, d), (x, y)],
            Sec::Z => vec![],
        }).collect()
    };
    let bbox = |v: &[(f64, f64)]| v.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let all = bbox(&shapes.iter().flat_map(pts).collect::<Vec<_>>());
    let (ox, oy) = (all[0], all[1]);
    let cm = |px: f64| format!("{:.4}cm", px * PX_CM);
    let hex = |c: u32| format!("#{:06x}", c & 0xFF_FFFF);
    let (mut auto, mut page) = (String::new(), String::new());
    for (k, s) in shapes.iter().enumerate() {
        let b = bbox(&pts(s));
        let (w, h) = ((b[2] - b[0]).max(0.01), (b[3] - b[1]).max(0.01));
        let st = &s.style;
        let mut g = String::new();
        match st.fill {
            Some(c) => {
                let _ = write!(g, " draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c));
                let a = st.opacity * st.fill_opacity;
                if a < 1. {
                    let _ = write!(g, " draw:opacity=\"{:.0}%\"", a * 100.);
                }
            }
            None => g.push_str(" draw:fill=\"none\""),
        }
        match st.stroke {
            Some(c) => {
                let _ = write!(g, " draw:stroke=\"solid\" svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"", hex(c), cm(st.width * s.k));
                let a = st.opacity * st.stroke_opacity;
                if a < 1. {
                    let _ = write!(g, " svg:stroke-opacity=\"{:.0}%\"", a * 100.);
                }
            }
            None => g.push_str(" draw:stroke=\"none\""),
        }
        let _ = write!(auto, "<style:style style:name=\"s{k}\" style:family=\"graphic\"><style:graphic-properties{g}/></style:style>");
        // The path in hundredths of a pixel, from the shape's own corner.
        let u = |x: f64, o: f64| ((x - o) * 100.).round() as i64;
        let mut d = String::new();
        for secs in &s.segs {
            let _ = match *secs {
                Sec::M(x, y) => write!(d, "M{} {}", u(x, b[0]), u(y, b[1])),
                Sec::L(x, y) => write!(d, "L{} {}", u(x, b[0]), u(y, b[1])),
                Sec::C(a, bb, c, dd, x, y) => write!(d, "C{} {} {} {} {} {}", u(a, b[0]), u(bb, b[1]), u(c, b[0]), u(dd, b[1]), u(x, b[0]), u(y, b[1])),
                Sec::Z => write!(d, "Z"),
            };
        }
        let _ = write!(page, "<draw:path draw:style-name=\"s{k}\" svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\" svg:viewBox=\"0 0 {} {}\" svg:d=\"{}\"/>", cm(b[0] - ox), cm(b[1] - oy), cm(w), cm(h), (w * 100.).round().max(1.), (h * 100.).round().max(1.), d);
    }
    let (pw, ph) = ((all[2] - all[0]).max(1.), (all[3] - all[1]).max(1.));
    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
    let styles = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="{}" fo:page-height="{}"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#, cm(pw), cm(ph));
    let content = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:drawing><draw:page draw:name="SVG" draw:master-page-name="M">{page}</draw:page></office:drawing></office:body></office:document-content>"#);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes())] {
        let o = if n == "mimetype" { o.compression_method(zip::CompressionMethod::Stored) } else { o };
        // Writing to memory does not fail.
        let _ = z.start_file(n, o).and_then(|_| z.write_all(b).map_err(Into::into));
    }
    z.finish().map(|c| c.into_inner()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_styles_and_transforms() {
        let svg = br##"<?xml version="1.0"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 400 200">
  <title>x</title><defs><linearGradient id="g"/></defs>
  <rect x="0" y="0" width="100" height="50" fill="#f00" stroke="blue" stroke-width="4"/>
  <g transform="translate(200,0)" style="fill:none;stroke:#00ff00">
    <circle cx="50" cy="50" r="40"/>
    <path d="M0 100 a50 50 0 0 1 100 0 Q150 150 200 100 T300 100 s10 10 20 0 z" fill-opacity=".5" fill="rgb(0,0,255)"/>
  </g>
  <polygon points="0,200 50,150 100,200" opacity="0.5"/>
  <text x="0" y="0">ignored</text>
</svg>"##;
        let r = import(svg).unwrap();
        assert_eq!((r.shapes, r.skipped), (4, 1));
        let c = super::super::draw_tests::part(&r.odg, "content.xml");
        assert_eq!(c.matches("<draw:path ").count(), 4);
        // Half size (400 user units in 200 pixels); stroke 4 units = 2 pixels.
        assert!(c.contains("svg:stroke-color=\"#0000ff\" svg:stroke-width=\"0.0529cm\""), "{c}");
        assert!(c.contains("draw:fill-color=\"#ff0000\"") && c.contains("draw:opacity=\"50%\""), "{c}");
        assert!(c.contains("svg:stroke-color=\"#00ff00\""));
        // It reads as a drawing, without warnings.
        let p = super::super::to_pptx(&r.odg).unwrap();
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    }

    #[test]
    fn hostile_or_empty_files() {
        assert!(import(b"<html/>").is_err());
        assert!(import(b"<svg xmlns='http://www.w3.org/2000/svg'><text>a</text></svg>").is_err());
        assert!(import(br#"<!DOCTYPE svg [<!ENTITY a "aaaa">]><svg/>"#).is_err());
        assert!(import(b"<svg><path d='M0 0 L 1e400 5 a 1 1 0 0 0'/></svg>").is_err());
        // An arc that is a full half circle ends where it says.
        let v = path("M0 0 A10 10 0 0 1 20 0");
        assert!(matches!(v.last(), Some(Sec::C(.., x, y)) if (x - 20.).abs() < 1e-6 && y.abs() < 1e-6), "{v:?}");
    }
}
