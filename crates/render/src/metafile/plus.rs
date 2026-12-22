//! The EMF+ records (GDI+), which go inside comments of an EMF.
use super::bitmap::{self, Bitmap};
use super::play::{apply, corners, then, Brush, Contour, Dc, Font, Matrix, Pen, Player, IDENTITY, P};
use super::{f32_, from, i16_, i32_, u16_, u32_};
use crate::Dash;
use std::collections::HashMap;
use std::sync::Arc;

/// Bytes of an object that comes in several records.
const MAX_OBJECT: usize = 64 << 20;
/// Depth of a region made of others.
const MAX_DEPTH: usize = 32;

#[derive(Clone)]
enum Object {
    Brush(Brush),
    Pen(Pen),
    Path(Vec<Contour>),
    /// Rectangle around it, or everything.
    Region(Option<[f64; 4]>),
    /// Image file, and its size in pixels if it is known.
    Image(Arc<Vec<u8>>, Option<P>),
    /// Font, its size and whether that is measured on the page, whatever the page unit.
    Font(Font, f64, bool),
    /// Horizontal and vertical alignment.
    Format(u32, u32),
}

pub struct Plus {
    /// These records are the ones that draw, not the others of the same file.
    pub active: bool,
    /// All that can be told from the records is understood.
    known: bool,
    /// The next records that are not EMF+ do draw.
    pub gdi: bool,
    dc: Dc,
    /// Unit and scale of the page.
    unit: f64,
    dpi: f64,
    saved: HashMap<u32, (Dc, f64)>,
    objects: HashMap<u8, Object>,
    /// Object that is coming in pieces: number, kind and data.
    pending: Option<(u8, u8, Vec<u8>)>,
}

fn color(v: u32) -> (u32, f32) {
    (v & 0xFF_FFFF, (v >> 24) as f32 / 255.)
}
fn rect(d: &[u8], i: usize, short: bool) -> [f64; 4] {
    let v: [f64; 4] = if short { std::array::from_fn(|k| i16_(d, i + 2 * k)) } else { std::array::from_fn(|k| f32_(d, i + 4 * k)) };
    [v[0], v[1], v[0] + v[2], v[1] + v[3]]
}
/// Points: 16-bit integers, differences from the previous one, or floats. Also the bytes read.
fn points(d: &[u8], n: usize, short: bool, relative: bool) -> (Vec<P>, usize) {
    if relative {
        let (mut v, mut i, mut at) = (vec![], 0, (0., 0.));
        let next = |i: &mut usize| -> Option<f64> {
            let a = *d.get(*i)? as i32;
            *i += 1;
            if a & 0x80 == 0 {
                return Some(((a << 25) >> 25) as f64);
            }
            let b = *d.get(*i)? as i32;
            *i += 1;
            Some((((a & 0x7F) << 8 | b) << 17 >> 17) as f64)
        };
        while v.len() < n {
            let (Some(x), Some(y)) = (next(&mut i), next(&mut i)) else { break };
            at = (at.0 + x, at.1 + y);
            v.push(at);
        }
        return (v, i);
    }
    let size = if short { 4 } else { 8 };
    let v: Vec<P> = d.chunks_exact(size).take(n).map(|c| if short { (i16_(c, 0), i16_(c, 2)) } else { (f32_(c, 0), f32_(c, 4)) }).collect();
    let len = v.len() * size;
    (v, len)
}
fn wide(d: &[u8], n: usize) -> String {
    char::decode_utf16(d.chunks_exact(2).take(n).map(|c| u16::from_le_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('\u{FFFD}')).collect()
}
fn matrix(d: &[u8], i: usize) -> Matrix {
    std::array::from_fn(|k| f32_(d, i + 4 * k))
}

/// Kind, flags and data of the records of a comment.
fn records(mut d: &[u8]) -> impl Iterator<Item = (u16, u16, &[u8])> {
    std::iter::from_fn(move || {
        if d.len() < 12 {
            return None;
        }
        let (kind, flags, size, len) = (u16_(d, 0), u16_(d, 2), u32_(d, 4) as usize, u32_(d, 8) as usize);
        let data = from(d, 12);
        d = if size < 12 { &[] } else { from(d, size) };
        Some((kind, flags, &data[..len.min(data.len())]))
    })
}

impl Plus {
    /// `all`: the records of each comment of the file.
    pub fn new<'a>(all: impl Iterator<Item = &'a [u8]>) -> Plus {
        // Text as glyph numbers of a font that may not be the same one here.
        let known = !all.flat_map(records).any(|(kind, _, d)| kind == 0x4036 && u32_(d, 4) & 1 == 0);
        Plus { active: false, known, gdi: false, dc: super::emf::plus_dc(), unit: 1., dpi: 96., saved: HashMap::new(), objects: HashMap::new(), pending: None }
    }

    /// Pixels per unit of GDI+.
    fn unit(&self, u: u32) -> f64 {
        match u {
            3 => self.dpi / 72.,
            4 => self.dpi,
            5 => self.dpi / 300.,
            6 => self.dpi / 25.4,
            _ => 1.,
        }
    }

    /// The records of a comment.
    pub fn comment(&mut self, p: &mut Player, d: &[u8]) {
        self.gdi = false;
        let muted = std::mem::replace(&mut p.mute, false);
        std::mem::swap(&mut p.dc, &mut self.dc);
        // A path of the other records may be half recorded.
        let recording = std::mem::replace(&mut p.recording, false);
        for (kind, flags, data) in records(d) {
            if p.full {
                break;
            }
            if kind == 0x4001 {
                self.active = flags & 1 == 0 || self.known;
                let dpi = u32_(data, 8) as f64;
                if (10. ..=10_000.).contains(&dpi) {
                    self.dpi = dpi;
                }
            } else if self.active {
                self.record(p, kind, flags, data);
            }
        }
        p.recording = recording;
        std::mem::swap(&mut p.dc, &mut self.dc);
        p.mute = muted;
    }

    fn object(&mut self, id: u8, kind: u8, d: &[u8]) {
        let o = match kind {
            1 => read_brush(d).map(Object::Brush),
            2 => self.read_pen(d).map(Object::Pen),
            3 => read_path(d).map(|x| Object::Path(x.0)),
            4 => Some(Object::Region(read_region(d))),
            5 => read_image(d).map(|(b, s)| Object::Image(Arc::new(b), s)),
            6 => {
                let style = u32_(d, 12);
                let n = (u32_(d, 20) as usize).min(256);
                let k = self.unit(u32_(d, 8));
                let flag = |b: u32| style & b != 0;
                let size = f32_(d, 4) * k;
                Some(Object::Font(Font { name: wide(from(d, 24), n), bold: flag(1), italic: flag(2), underline: flag(4), strike: flag(8), ..Font::default() }, size, u32_(d, 8) != 0))
            }
            7 => Some(Object::Format(u32_(d, 12), u32_(d, 16))),
            _ => None,
        };
        match o {
            Some(o) => {
                self.objects.insert(id, o);
            }
            None => {
                self.objects.remove(&id);
            }
        }
    }
    fn read_pen(&self, d: &[u8]) -> Option<Pen> {
        let (flags, unit, width) = (u32_(d, 8), u32_(d, 12), f32_(d, 16).abs());
        let mut i = 20usize;
        let mut dash = Dash::Solid;
        for bit in 0..13 {
            if flags & 1 << bit == 0 {
                continue;
            }
            let n = u32_(d, i) as usize;
            i = i.checked_add(match bit {
                0 => 24,
                5 => {
                    dash = match n {
                        0 => Dash::Solid,
                        2 => Dash::Points,
                        _ => Dash::Dashed,
                    };
                    4
                }
                8 | 10 => {
                    if bit == 8 {
                        dash = Dash::Dashed;
                    }
                    n.checked_mul(4)?.checked_add(4)?
                }
                11 | 12 => n.checked_add(4)?,
                _ => 4,
            })?;
        }
        let (color, alpha) = match read_brush(from(d, i))? {
            Brush::Solid(c, a) => (c, a),
            Brush::Hatch(c) => (c, 1.),
            Brush::Linear(_, _, s) | Brush::Radial(_, _, s) => s.first().map(|s| (s.1, s.2))?,
        };
        let fixed = unit == 2;
        Some(Pen { width: if fixed || unit == 0 { width } else { width * self.unit(unit) }, color, alpha, dash, fixed })
    }
    /// The brush of a record: a colour, or the number of an object.
    fn brush(&self, flags: u16, v: u32) -> Option<Brush> {
        if flags & 0x8000 != 0 {
            let (c, a) = color(v);
            return Some(Brush::Solid(c, a));
        }
        match self.objects.get(&(v as u8)) {
            Some(Object::Brush(b)) => Some(b.clone()),
            _ => None,
        }
    }
    fn pen(&self, id: u8) -> Option<Pen> {
        match self.objects.get(&id) {
            Some(Object::Pen(p)) => Some(p.clone()),
            _ => None,
        }
    }

    fn font(&self, id: u8) -> Option<(Font, f64)> {
        match self.objects.get(&id) {
            Some(Object::Font(f, size, page)) => Some((f.clone(), if *page && self.unit != 0. { size / self.unit } else { *size })),
            _ => None,
        }
    }

    fn page(&self, p: &mut Player) {
        p.dc.window = [0., 0., 1., 1.];
        p.dc.viewport = [0., 0., self.unit, self.unit];
    }

    fn record(&mut self, p: &mut Player, kind: u16, flags: u16, d: &[u8]) {
        let (id, short, relative) = (flags as u8, flags & 0x4000 != 0, flags & 0x800 != 0);
        if kind == 0x4008 {
            let k = (flags >> 8 & 0x7F) as u8;
            let more = flags & 0x8000 != 0;
            let d = if more { from(d, 4) } else { d };
            match &mut self.pending {
                Some((i, t, v)) if (*i, *t) == (id, k) => {
                    if v.len() + d.len() <= MAX_OBJECT {
                        v.extend_from_slice(d);
                    }
                }
                x if more => *x = Some((id, k, d.to_vec())),
                x => {
                    *x = None;
                    self.object(id, k, d);
                }
            }
            if !more {
                if let Some((i, k, v)) = self.pending.take() {
                    self.object(i, k, &v);
                }
            }
            return;
        }
        // The last piece says it is the last one only by what comes next.
        if let Some((i, k, v)) = self.pending.take() {
            self.object(i, k, &v);
        }
        let g = |i: usize| f32_(d, i);
        let size = if short { 8 } else { 16 };
        let each = |at: usize| -> Vec<[f64; 4]> { from(d, at).chunks_exact(size).take(u32_(d, at - 4) as usize).map(|c| rect(c, 0, short)).collect() };
        let list = |at: usize| points(from(d, at), u32_(d, at - 4) as usize, short, relative).0;
        match kind {
            0x4004 => self.gdi = true,
            0x4009 => {
                let (c, a) = color(u32_(d, 0));
                let (w, h) = p.size;
                p.paint(vec![(corners([0., 0., w, h]).to_vec(), true)], Some(&Brush::Solid(c, a)), None);
            }
            0x400A => {
                let b = self.brush(flags, u32_(d, 0));
                for r in each(8) {
                    p.fill_rect(r, b.clone());
                }
            }
            0x400B => {
                let x = self.pen(id);
                for r in each(4) {
                    let v = vec![(p.map_all(&corners(r)), true)];
                    p.paint(v, None, x.as_ref());
                }
            }
            0x400C => {
                let v = vec![(p.map_all(&list(8)), true)];
                p.paint(v, self.brush(flags, u32_(d, 0)).as_ref(), None);
            }
            0x400D => {
                let v = vec![(p.map_all(&list(4)), flags & 0x2000 != 0)];
                p.paint(v, None, self.pen(id).as_ref());
            }
            0x400E | 0x400F => {
                let fill = kind == 0x400E;
                let v = Player::arc_points(rect(d, if fill { 4 } else { 0 }, short), 0., std::f64::consts::TAU);
                let v = vec![(p.map_all(&v), true)];
                if fill {
                    p.paint(v, self.brush(flags, u32_(d, 0)).as_ref(), None);
                } else {
                    p.paint(v, None, self.pen(id).as_ref());
                }
            }
            0x4010..=0x4012 => {
                let at = if kind == 0x4010 { 4 } else { 0 };
                let r = rect(d, at + 8, short);
                let mut v = arc(r, g(at), g(at + 4));
                if kind != 0x4012 {
                    v.push(((r[0] + r[2]) / 2., (r[1] + r[3]) / 2.));
                }
                let v = vec![(p.map_all(&v), kind != 0x4012)];
                if kind == 0x4010 {
                    p.paint(v, self.brush(flags, u32_(d, 0)).as_ref(), None);
                } else {
                    p.paint(v, None, self.pen(id).as_ref());
                }
            }
            0x4013 => {
                if let Some(Object::Region(r)) = self.objects.get(&id) {
                    let b = self.brush(flags, u32_(d, 0));
                    match r {
                        Some(r) => p.fill_rect(*r, b),
                        None => {
                            let (w, h) = p.size;
                            p.paint(vec![(corners([0., 0., w, h]).to_vec(), true)], b.as_ref(), None);
                        }
                    }
                }
            }
            0x4014 | 0x4015 => {
                if let Some(Object::Path(v)) = self.objects.get(&id) {
                    let v = flatten(p, v);
                    if kind == 0x4014 {
                        p.paint(v, self.brush(flags, u32_(d, 0)).as_ref(), None);
                    } else {
                        p.paint(v, None, self.pen(u32_(d, 0) as u8).as_ref());
                    }
                }
            }
            0x4016..=0x4018 => {
                // Cardinal splines through their points.
                let (tension, at) = match kind {
                    0x4016 => (g(4), 12),
                    0x4017 => (g(0), 8),
                    _ => (g(0), 16),
                };
                let closed = kind != 0x4018;
                let c = spline(&p.map_all(&list(at)), tension, closed);
                let v = vec![(p.curve(&c), closed)];
                if kind == 0x4016 {
                    p.paint(v, self.brush(flags, u32_(d, 0)).as_ref(), None);
                } else {
                    p.paint(v, None, self.pen(id).as_ref());
                }
            }
            0x4019 => {
                let c = p.map_all(&list(4));
                let v = vec![(p.curve(&c), false)];
                p.paint(v, None, self.pen(id).as_ref());
            }
            0x401A | 0x401B => {
                let Some(Object::Image(b, whole)) = self.objects.get(&id) else { return };
                let s = rect(d, 8, false);
                let v = if kind == 0x401A {
                    let r = rect(d, 24, short);
                    vec![(r[0], r[1]), (r[2], r[1]), (r[0], r[3])]
                } else {
                    list(28)
                };
                let v = p.map_all(&v);
                if v.len() < 3 {
                    return;
                }
                // The part of the image that is used, as fractions taken off each side.
                let clip = whole.filter(|w| w.0 > 0. && w.1 > 0.).map_or([0.; 4], |w| [s[0] / w.0, s[1] / w.1, 1. - s[2] / w.0, 1. - s[3] / w.1]).map(|v| if v > 0.001 && v < 1. { v as f32 } else { 0. });
                p.picture(b.to_vec(), v[0], v[1], v[2], 1., clip);
            }
            0x401C => self.string(p, flags, d),
            0x4036 => self.driver_string(p, flags, d),
            0x4025 | 0x4027 | 0x4028 => {
                let index = u32_(d, if kind == 0x4027 { 32 } else { 0 });
                if self.saved.len() < 1000 {
                    self.saved.insert(index, (p.dc.clone(), self.unit));
                }
                if kind == 0x4027 {
                    let (t, s) = (rect(d, 0, false), rect(d, 16, false));
                    let k = self.unit(flags as u32 & 0xFF);
                    let (w, h) = (s[2] - s[0], s[3] - s[1]);
                    if w != 0. && h != 0. {
                        let (x, y) = ((t[2] - t[0]) / w, (t[3] - t[1]) / h);
                        p.dc.world = then(&[x * k, 0., 0., y * k, t[0] - s[0] * x * k, t[1] - s[1] * y * k], &p.dc.world);
                    }
                }
            }
            0x4026 | 0x4029 => {
                if let Some((dc, unit)) = self.saved.remove(&u32_(d, 0)) {
                    (p.dc, self.unit) = (dc, unit);
                }
            }
            0x402A => p.dc.world = matrix(d, 0),
            0x402B => p.dc.world = IDENTITY,
            0x402C..=0x402F => {
                let m = match kind {
                    0x402C => matrix(d, 0),
                    0x402D => [1., 0., 0., 1., g(0), g(4)],
                    0x402E => [g(0), 0., 0., g(4), 0., 0.],
                    _ => {
                        let (s, c) = g(0).to_radians().sin_cos();
                        [c, s, -s, c, 0., 0.]
                    }
                };
                p.dc.world = if flags & 0x2000 != 0 { then(&p.dc.world, &m) } else { then(&m, &p.dc.world) };
            }
            0x4030 => {
                self.unit = self.unit(flags as u32 & 0xFF) * g(0);
                self.page(p);
            }
            0x4031 => p.dc.clip = None,
            0x4032..=0x4034 => {
                let r = match (kind, self.objects.get(&id)) {
                    (0x4032, _) => p.map_all(&corners(rect(d, 0, false))),
                    (0x4033, Some(Object::Path(v))) => flatten(p, v).into_iter().flat_map(|c| c.0).collect(),
                    (0x4034, Some(Object::Region(Some(r)))) => p.map_all(&corners(*r)),
                    (0x4034, Some(Object::Region(None))) => {
                        if flags >> 8 & 0xF == 0 {
                            p.dc.clip = None;
                        }
                        return;
                    }
                    _ => return,
                };
                match flags >> 8 & 0xF {
                    0 => p.clip_to(&r, true),
                    1 => p.clip_to(&r, false),
                    _ => {}
                }
            }
            0x4035 => {
                let m = p.matrix();
                if let Some(c) = &mut p.dc.clip {
                    let (x, y) = (g(0) * m[0] + g(4) * m[2], g(0) * m[1] + g(4) * m[3]);
                    *c = [c[0] + x, c[1] + y, c[2] + x, c[3] + y];
                }
            }
            _ => {}
        }
    }

    fn string(&mut self, p: &mut Player, flags: u16, d: &[u8]) {
        let Some((font, size)) = self.font(flags as u8) else { return };
        let Some(Brush::Solid(c, a)) = self.brush(flags, u32_(d, 0)) else { return };
        let (h, v) = match self.objects.get(&(u32_(d, 4) as u8)) {
            Some(Object::Format(h, v)) => (*h, *v),
            _ => (0, 0),
        };
        let r = rect(d, 12, false);
        let t = wide(from(d, 28), u32_(d, 8) as usize);
        let m = p.matrix();
        let em = size * m[2].hypot(m[3]);
        let angle = -m[1].atan2(m[0]).to_degrees();
        let face = p.face(&font);
        let line = face.height() as f64 * size;
        let width = r[2] - r[0];
        // GDI+ leaves a sixth of the size at the sides.
        let inside = (width - size / 3.) * m[0].hypot(m[1]);
        let mut lines: Vec<String> = vec![];
        for paragraph in t.split(['\n']).take(1000) {
            let mut l = String::new();
            for word in paragraph.trim_end_matches('\r').split_inclusive(' ').take(5000) {
                if width > 0. && !l.is_empty() && p.fonts.width(&face, &format!("{l}{}", word.trim_end())) as f64 * em > inside {
                    lines.push(std::mem::take(&mut l));
                }
                l.push_str(word);
            }
            lines.push(l);
        }
        let total = line * lines.len() as f64;
        let space = r[3] - r[1];
        let mut y = r[1] + match v {
            1 if space > 0. => (space - total) / 2.,
            2 if space > 0. => space - total,
            1 => -total / 2.,
            2 => -total,
            _ => 0.,
        };
        let (x, align) = match h {
            1 => ((r[0] + r[2]) / 2., 6),
            2 => (r[2] - if width > 0. { size / 6. } else { 0. }, 2),
            _ => (r[0] + size / 6., 0),
        };
        for l in lines {
            let at = apply(&m, (x, y));
            p.letters(l.trim_end(), &font, &face, em, at, angle, None, align, (c, a), None);
            y += line;
        }
    }

    fn driver_string(&mut self, p: &mut Player, flags: u16, d: &[u8]) {
        let Some((font, size)) = self.font(flags as u8) else { return };
        let Some(Brush::Solid(c, a)) = self.brush(flags, u32_(d, 0)) else { return };
        // Without this mark they are glyph numbers (see `new`).
        let (options, n) = (u32_(d, 4), (u32_(d, 12) as usize).min(d.len()));
        if options & 1 == 0 {
            return;
        }
        let t = wide(from(d, 16), n);
        let (v, _) = points(from(d, 16 + 2 * n), n, false, false);
        let m = p.matrix();
        let em = size * m[2].hypot(m[3]);
        let angle = -m[1].atan2(m[0]).to_degrees();
        let face = p.face(&font);
        let step = options & 4 != 0;
        if step {
            if let Some(q) = v.first() {
                p.letters(&t, &font, &face, em, apply(&m, *q), angle, None, 24, (c, a), None);
            }
            return;
        }
        for (l, q) in t.chars().zip(v) {
            p.letters(l.encode_utf8(&mut [0; 4]), &font, &face, em, apply(&m, q), angle, None, 24, (c, a), None);
        }
    }
}

/// Points of an arc given by real angles, in degrees and clockwise.
fn arc(r: [f64; 4], start: f64, sweep: f64) -> Vec<P> {
    let (rx, ry) = ((r[2] - r[0]).abs(), (r[3] - r[1]).abs());
    let own = |a: f64| {
        let turns = (a / 360.).floor();
        let t = (a - turns * 360.).to_radians();
        (rx * t.sin()).atan2(ry * t.cos()).rem_euclid(std::f64::consts::TAU) + turns * std::f64::consts::TAU
    };
    let sweep = sweep.clamp(-360., 360.);
    let a = own(start);
    let b = if sweep.abs() >= 360. { a + sweep.to_radians() } else { own(start + sweep) };
    Player::arc_points(r, a, b - a)
}

/// Control points of the curve that goes through `v`.
fn spline(v: &[P], tension: f64, closed: bool) -> Vec<P> {
    let n = v.len();
    if n < 2 {
        return v.to_vec();
    }
    let k = tension / 3.;
    let at = |i: isize| if closed { v[i.rem_euclid(n as isize) as usize] } else { v[i.clamp(0, n as isize - 1) as usize] };
    let mut o = vec![v[0]];
    for i in 0..if closed { n } else { n - 1 } as isize {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        o.push((b.0 + (c.0 - a.0) * k, b.1 + (c.1 - a.1) * k));
        o.push((c.0 - (d.0 - b.0) * k, c.1 - (d.1 - b.1) * k));
        o.push(c);
    }
    o
}

/// Contours of a path in the output. The curves come marked: see `read_path`.
fn flatten(p: &Player, v: &[Contour]) -> Vec<Contour> {
    v.iter().map(|(c, closed)| (p.curve(&p.map_all(c)), *closed)).collect()
}

fn read_brush(d: &[u8]) -> Option<Brush> {
    let g = |i: usize| f32_(d, i);
    match u32_(d, 4) {
        0 if d.len() >= 12 => {
            let (c, a) = color(u32_(d, 8));
            Some(Brush::Solid(c, a))
        }
        1 => {
            // Lines of one colour over another: the mix.
            let (a, b) = (color(u32_(d, 12)), color(u32_(d, 16)));
            Some(Brush::Solid(ooxml::theme::mix(b.0, a.0, if b.1 == 0. { 1. } else { 0.35 }), if b.1 == 0. { a.1 * 0.35 } else { b.1 }))
        }
        2 => {
            let i = if u32_(d, 8) & 2 != 0 { 40 } else { 16 };
            let (b, _) = read_image(from(d, i))?;
            let c = image::load_from_memory(&b).ok()?.thumbnail(1, 1).into_rgb8();
            let q = c.pixels().next()?;
            Some(Brush::Solid(u32::from_be_bytes([0, q[0], q[1], q[2]]), 1.))
        }
        3 => {
            let flags = u32_(d, 8);
            let (c, a) = color(u32_(d, 16));
            let center = (g(20), g(24));
            let n = (u32_(d, 28) as usize).min(d.len() / 4);
            let (e, b) = color(u32_(d, 32));
            let i = 32 + 4 * n;
            let v = if flags & 1 != 0 { read_path(from(d, i + 4))?.0.into_iter().flat_map(|c| c.0).collect() } else { points(from(d, i + 4), u32_(d, i) as usize, false, false).0 };
            let r = v.iter().map(|q| (q.0 - center.0).hypot(q.1 - center.1)).fold(0., f64::max);
            Some(Brush::Radial(center, r, vec![(0., c, a), (1., e, b)]))
        }
        4 => {
            let flags = u32_(d, 8);
            let r = rect(d, 16, false);
            let (c0, c1) = (color(u32_(d, 32)), color(u32_(d, 36)));
            let mut i = 48;
            let m = if flags & 2 != 0 {
                i += 24;
                matrix(d, 48)
            } else {
                IDENTITY
            };
            let n = (u32_(d, i) as usize).min(256);
            let stops = if flags & 4 != 0 && n > 1 {
                (0..n).map(|k| { let (c, a) = color(u32_(d, i + 4 + 4 * (n + k))); (g(i + 4 + 4 * k) as f32, c, a) }).collect()
            } else if flags & 8 != 0 && n > 1 {
                (0..n)
                    .map(|k| {
                        let f = g(i + 4 + 4 * (n + k)).clamp(0., 1.);
                        (g(i + 4 + 4 * k) as f32, ooxml::theme::mix(c0.0, c1.0, f), c0.1 + (c1.1 - c0.1) * f as f32)
                    })
                    .collect()
            } else {
                vec![(0., c0.0, c0.1), (1., c1.0, c1.1)]
            };
            Some(Brush::Linear(apply(&m, (r[0], r[1])), apply(&m, (r[2], r[1])), stops))
        }
        _ => None,
    }
}

/// A path, with straight lines written as curves too: the first point and then three for each
/// stretch. Also the bytes it takes.
fn read_path(d: &[u8]) -> Option<(Vec<Contour>, usize)> {
    let (n, flags) = (u32_(d, 4) as usize, u32_(d, 8));
    if n > d.len() * 64 {
        return None;
    }
    let (v, used) = points(from(d, 12), n, flags & 0x4000 != 0, flags & 0x800 != 0);
    let t = from(d, 12 + used);
    let mut types = Vec::with_capacity(v.len());
    if flags & 0x1000 != 0 {
        for c in t.chunks_exact(2) {
            for _ in 0..(c[0] & 0x3F).max(1) {
                types.push(c[1]);
            }
            if types.len() >= v.len() {
                break;
            }
        }
    } else {
        types.extend(t.iter().take(v.len()));
    }
    let mut o: Vec<Contour> = vec![];
    let mut k = 0;
    while k < v.len().min(types.len()) {
        let mut last = k;
        match (types[k] & 7, o.last_mut()) {
            (3, Some((c, _))) if k + 2 < v.len() => {
                c.extend_from_slice(&v[k..k + 3]);
                last = k + 2;
            }
            (0, _) | (_, None) => o.push((vec![v[k]], false)),
            (_, Some((c, _))) => {
                let a = c[c.len() - 1];
                c.extend([a, v[k], v[k]]);
            }
        }
        if types.get(last).is_some_and(|t| t & 0x80 != 0) {
            if let Some(c) = o.last_mut() {
                c.1 = true;
            }
        }
        k = last + 1;
    }
    Some((o, 12 + used + n))
}

/// Rectangle around a region; `None` is everything.
fn read_region(d: &[u8]) -> Option<[f64; 4]> {
    fn node(d: &[u8], i: &mut usize, depth: usize) -> Option<[f64; 4]> {
        const EMPTY: Option<[f64; 4]> = Some([0.; 4]);
        let kind = u32_(d, *i);
        *i = i.saturating_add(4);
        if depth > MAX_DEPTH || *i > d.len() {
            return EMPTY;
        }
        match kind {
            1..=5 => {
                let a = node(d, i, depth + 1);
                let b = node(d, i, depth + 1);
                match (kind, a, b) {
                    (1, Some(a), Some(b)) => {
                        let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
                        if r[0] < r[2] && r[1] < r[3] { Some(r) } else { EMPTY }
                    }
                    (1, a, b) => a.or(b),
                    (4, a, _) => a,
                    (5, _, b) => b,
                    (_, Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
                    _ => None,
                }
            }
            0x1000_0000 => {
                let r = rect(d, *i, false);
                *i += 16;
                Some(r)
            }
            0x1000_0001 => {
                let n = u32_(d, *i) as usize;
                let v = read_path(from(d, *i + 4)).map(|x| x.0).unwrap_or_default();
                *i = i.saturating_add(4).saturating_add(n);
                let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for q in v.iter().flat_map(|c| &c.0) {
                    r = [r[0].min(q.0), r[1].min(q.1), r[2].max(q.0), r[3].max(q.1)];
                }
                if r[0] <= r[2] { Some(r) } else { EMPTY }
            }
            0x1000_0003 => None,
            _ => EMPTY,
        }
    }
    node(d, &mut 8, 0)
}

/// Image as a file, and its size in pixels.
fn read_image(d: &[u8]) -> Option<(Vec<u8>, Option<P>)> {
    if u32_(d, 4) == 2 {
        // A metafile inside this one.
        let b = from(d, 16);
        let b = &b[..(u32_(d, 12) as usize).min(b.len())];
        return super::is_metafile(b).then(|| (b.to_vec(), None));
    }
    if u32_(d, 4) != 1 {
        return None;
    }
    let (w, h, stride, format) = (u32_(d, 8) as usize, u32_(d, 12) as usize, i32_(d, 16).abs() as usize, u32_(d, 20));
    let b = from(d, 28);
    if u32_(d, 24) == 1 {
        let s = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()?;
        return Some((b.to_vec(), Some((s.0 as f64, s.1 as f64))));
    }
    let each = (format >> 8 & 0xFF) as usize / 8;
    if !matches!(each, 3 | 4) || w == 0 || h == 0 || w.checked_mul(h)? > bitmap::MAX_PIXELS || stride < w * each || b.len() < stride * (h - 1) + w * each {
        return None;
    }
    // 0x40000: it has opacity. 0x80000: the colours are already multiplied by it.
    let (alpha, ready) = (format & 0x4_0000 != 0, format & 0x8_0000 != 0);
    let mut px = Vec::with_capacity(w * h * 4);
    for r in b.chunks(stride).take(h) {
        for c in r.chunks_exact(each).take(w) {
            let a = if alpha && each == 4 { c[3] } else { 255 };
            let k = |v: u8| if ready && a > 0 { (v as u32 * 255 / a as u32).min(255) as u8 } else { v };
            px.extend_from_slice(&[k(c[2]), k(c[1]), k(c[0]), a]);
        }
    }
    let s = (w as f64, h as f64);
    Some((Bitmap { w, h, px, alpha, upwards: false }.png()?, Some(s)))
}
