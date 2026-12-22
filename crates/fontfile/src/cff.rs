//! Compact Font Format (Adobe Technical Note 5176) with Type 2 charstrings (5177), as PDF
//! files embed it: bare, or as the `CFF ` table of an OpenType font.
use crate::names;
use crate::outline::{mul, Matrix, Outline, Pen};
use std::collections::HashMap;

/// Deepest nesting of subroutines (the format allows 10).
const MAX_CALLS: usize = 10;
/// Most values on the stack (48 by the format; some fonts go a little beyond).
const MAX_STACK: usize = 192;

/// An INDEX: where it is and how it counts.
#[derive(Clone, Copy, Debug, Default)]
struct Index {
    count: usize,
    size: usize,
    offsets: usize,
    data: usize,
    end: usize,
}

fn be(b: &[u8], at: usize, n: usize) -> Option<usize> {
    Some(b.get(at..at.checked_add(n)?)?.iter().fold(0usize, |a, x| a << 8 | *x as usize))
}

impl Index {
    fn read(b: &[u8], at: usize) -> Option<Index> {
        let count = be(b, at, 2)?;
        if count == 0 {
            return Some(Index { end: at + 2, ..Default::default() });
        }
        let size = be(b, at + 2, 1)?;
        if !(1..=4).contains(&size) {
            return None;
        }
        let offsets = at + 3;
        // Offsets count from the byte before the data.
        let data = offsets + (count + 1) * size - 1;
        let end = data.checked_add(be(b, offsets + count * size, size)?)?;
        (end <= b.len()).then_some(Index { count, size, offsets, data, end })
    }
    fn get<'a>(&self, b: &'a [u8], i: usize) -> Option<&'a [u8]> {
        if i >= self.count {
            return None;
        }
        let at = |k: usize| be(b, self.offsets + k * self.size, self.size);
        b.get(self.data.checked_add(at(i)?)?..self.data.checked_add(at(i + 1)?)?)
    }
}

/// Longest DICT read: entries of an INDEX may overlap, and each could be the whole file.
const MAX_DICT: usize = 4096;
/// Longest glyph name.
const MAX_NAME: usize = 127;

/// The operators of a DICT with their operands.
fn dict(b: &[u8]) -> HashMap<u16, Vec<f64>> {
    let b = &b[..b.len().min(MAX_DICT)];
    let mut o = HashMap::new();
    let mut v: Vec<f64> = vec![];
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        i += 1;
        let num = match c {
            0..=21 => {
                let mut k = c as u16;
                if c == 12 {
                    k = 0x0C00 | b.get(i).copied().unwrap_or(0) as u16;
                    i += 1;
                }
                o.insert(k, std::mem::take(&mut v));
                continue;
            }
            28 => {
                i += 2;
                be(b, i - 2, 2).map(|x| x as u16 as i16 as f64)
            }
            29 => {
                i += 4;
                be(b, i - 4, 4).map(|x| x as u32 as i32 as f64)
            }
            30 => {
                let mut s = String::new();
                'n: while let Some(&x) = b.get(i) {
                    i += 1;
                    for n in [x >> 4, x & 15] {
                        match n {
                            0..=9 => s.push((b'0' + n) as char),
                            10 => s.push('.'),
                            11 => s.push('E'),
                            12 => s.push_str("E-"),
                            14 => s.push('-'),
                            _ => break 'n,
                        }
                    }
                    if s.len() > 64 {
                        break;
                    }
                }
                Some(s.parse().unwrap_or(0.))
            }
            32..=246 => Some(c as f64 - 139.),
            247..=250 => {
                i += 1;
                be(b, i - 1, 1).map(|x| (c as f64 - 247.) * 256. + x as f64 + 108.)
            }
            251..=254 => {
                i += 1;
                be(b, i - 1, 1).map(|x| -(c as f64 - 251.) * 256. - x as f64 - 108.)
            }
            _ => None,
        };
        let Some(n) = num else { break };
        if v.len() < 64 {
            v.push(if n.is_finite() { n } else { 0. });
        }
    }
    o
}

/// Encoding, CharStrings, Private... of the top DICT.
const CHARSET: u16 = 15;
const ENCODING: u16 = 16;
const CHAR_STRINGS: u16 = 17;
const PRIVATE: u16 = 18;
const SUBRS: u16 = 19;
const FONT_MATRIX: u16 = 0x0C07;
const ROS: u16 = 0x0C1E;
const FD_ARRAY: u16 = 0x0C24;
const FD_SELECT: u16 = 0x0C25;

/// What the glyphs of one private dictionary share.
#[derive(Debug)]
struct Part {
    subrs: Index,
    m: Matrix,
}

#[derive(Debug)]
pub struct Cff {
    data: Vec<u8>,
    glyphs: Index,
    global: Index,
    parts: Vec<Part>,
    /// Which part each glyph uses (empty: the first).
    select: Vec<u8>,
    /// The string (or the CID) of each glyph.
    charset: Vec<u16>,
    /// The glyphs in the order of their CIDs, if they are not already.
    by_cid: Vec<u16>,
    strings: Index,
    pub cid: bool,
    /// Glyph of each code in the encoding of the font.
    encoding: Vec<u16>,
    names: HashMap<Vec<u8>, u16>,
}

pub(crate) const UNITS: f64 = 2000.;

fn matrix(v: Option<&Vec<f64>>) -> Option<Matrix> {
    let v = v?;
    (v.len() == 6 && v[0].abs() > 1e-7 && v[3].abs() > 1e-7).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]])
}
/// A font matrix with the units of the font written; the usual one if it makes no sense.
pub(crate) fn scaled(m: Matrix) -> Matrix {
    let ok = (1e-5..1.).contains(&m[0].abs()) && (1e-5..1.).contains(&m[3].abs());
    let m = if ok { m } else { [0.001, 0., 0., 0.001, 0., 0.] };
    m.map(|x| x * UNITS)
}

impl Cff {
    pub fn parse(data: Vec<u8>) -> Option<Cff> {
        let b = &data[..];
        let head = be(b, 2, 1)?;
        let name = Index::read(b, head)?;
        let tops = Index::read(b, name.end)?;
        let strings = Index::read(b, tops.end)?;
        let global = Index::read(b, strings.end)?;
        let top = dict(tops.get(b, 0)?);
        let offset = |d: &HashMap<u16, Vec<f64>>, k: u16| d.get(&k).and_then(|v| v.first()).filter(|v| **v >= 0.).map(|v| *v as usize);
        let glyphs = Index::read(b, offset(&top, CHAR_STRINGS)?)?;
        if glyphs.count == 0 {
            return None;
        }
        let cid = top.contains_key(&ROS);
        let own = matrix(top.get(&FONT_MATRIX));
        let part = |d: &HashMap<u16, Vec<f64>>, m: Option<Matrix>| {
            let private = d.get(&PRIVATE).filter(|v| v.len() == 2 && v[0] >= 0. && v[1] >= 0.).map(|v| (v[0] as usize, v[1] as usize));
            let subrs = private.and_then(|(n, at)| {
                let p = dict(b.get(at..at.checked_add(n)?)?);
                Index::read(b, at.checked_add(offset(&p, SUBRS).filter(|o| *o > 0)?)?)
            });
            Part { subrs: subrs.unwrap_or_default(), m: scaled(m.unwrap_or([0.001, 0., 0., 0.001, 0., 0.])) }
        };
        let mut parts = vec![];
        let mut select = vec![];
        if cid {
            let fonts = Index::read(b, offset(&top, FD_ARRAY)?)?;
            for i in 0..fonts.count.min(256) {
                let d = dict(fonts.get(b, i)?);
                let m = match (matrix(d.get(&FONT_MATRIX)), own) {
                    (Some(a), Some(o)) => {
                        let both = mul(&a, &o);
                        Some(if both[0].abs() < 1e-5 { o } else { both })
                    }
                    (a, o) => a.or(o),
                };
                parts.push(part(&d, m));
            }
            select = fd_select(b, offset(&top, FD_SELECT)?, glyphs.count)?;
        } else {
            parts.push(part(&top, own));
        }
        let charset = charset(b, offset(&top, CHARSET).unwrap_or(0), glyphs.count, cid);
        let mut f = Cff { glyphs, global, parts, select, charset, by_cid: vec![], strings, cid, encoding: vec![], names: HashMap::new(), data };
        if cid && !f.charset.is_sorted() {
            f.by_cid = (0..=u16::MAX).take(f.charset.len()).collect();
            f.by_cid.sort_by_key(|g| f.charset[*g as usize]);
        }
        if !cid {
            for g in 0..f.glyphs.count as u16 {
                if let Some(n) = f.name(g).map(|n| n.to_vec()) {
                    f.names.entry(n).or_insert(g);
                }
            }
            f.encoding = f.read_encoding(offset(&top, ENCODING).unwrap_or(0));
        }
        Some(f)
    }

    pub fn count(&self) -> usize {
        self.glyphs.count
    }
    /// The name of a glyph (not of CID fonts).
    pub fn name(&self, g: u16) -> Option<&[u8]> {
        if self.cid {
            return None;
        }
        let s = *self.charset.get(g as usize)? as usize;
        match names::STRINGS.get(s) {
            Some(n) => Some(n.as_bytes()),
            None => self.strings.get(&self.data, s - names::STRINGS.len()).filter(|n| n.len() <= MAX_NAME),
        }
    }
    pub fn by_name(&self, n: &[u8]) -> Option<u16> {
        self.names.get(n).copied()
    }
    pub fn by_code(&self, c: u8) -> Option<u16> {
        self.encoding.get(c as usize).copied().filter(|g| *g != 0)
    }
    /// The glyph of a CID (fonts that are not CID-keyed count glyphs).
    pub fn by_cid(&self, cid: u32) -> Option<u16> {
        if !self.cid {
            return u16::try_from(cid).ok().filter(|g| (*g as usize) < self.glyphs.count);
        }
        // Subsets have their CIDs in order.
        let c = u16::try_from(cid).ok()?;
        if self.by_cid.is_empty() {
            return self.charset.binary_search(&c).ok().map(|g| g as u16);
        }
        self.by_cid.binary_search_by_key(&c, |g| self.charset[*g as usize]).ok().map(|i| self.by_cid[i])
    }

    fn read_encoding(&self, at: usize) -> Vec<u16> {
        let b = &self.data[..];
        let mut e = vec![0u16; 256];
        if at < 2 {
            // Standard (Expert has no letters of its own to tell).
            for (c, s) in names::STANDARD.iter().enumerate() {
                if *s != 0 && at == 0 {
                    e[c] = self.by_name(names::STRINGS[*s as usize].as_bytes()).unwrap_or(0);
                }
            }
            return e;
        }
        let Some(format) = be(b, at, 1) else { return e };
        let n = be(b, at + 1, 1).unwrap_or(0);
        let mut i = at + 2;
        let mut g = 1u16;
        for _ in 0..n {
            if format & 0x7F == 0 {
                let Some(c) = be(b, i, 1) else { return e };
                e[c] = g;
                g += 1;
                i += 1;
            } else {
                let (Some(c), Some(left)) = (be(b, i, 1), be(b, i + 1, 1)) else { return e };
                for k in 0..=left {
                    if c + k < 256 {
                        e[c + k] = g;
                    }
                    g = g.saturating_add(1);
                }
                i += 2;
            }
        }
        if format & 0x80 != 0 {
            // Codes and the strings that name their glyphs: looked for all at once.
            let more: Vec<(usize, usize)> = (0..be(b, i, 1).unwrap_or(0)).map_while(|k| Some((be(b, i + 1 + 3 * k, 1)?, be(b, i + 2 + 3 * k, 2)?))).collect();
            let mut found: HashMap<usize, u16> = more.iter().map(|m| (m.1, 0)).collect();
            for (g, s) in self.charset.iter().enumerate().skip(1).take_while(|_| !more.is_empty()) {
                if let Some(x) = found.get_mut(&(*s as usize)).filter(|x| **x == 0) {
                    *x = g as u16;
                }
            }
            for (c, s) in more {
                if let Some(g) = found.get(&s).filter(|g| **g != 0) {
                    e[c] = *g;
                }
            }
        }
        e.iter_mut().filter(|g| **g as usize >= self.glyphs.count).for_each(|g| *g = 0);
        e
    }

    pub fn outline(&self, g: u16, work: &mut usize) -> Option<Outline> {
        let k = self.select.get(g as usize).copied().unwrap_or(0) as usize;
        let part = self.parts.get(k)?;
        let mut r = Run { f: self, part, pen: Pen::new(part.m), stack: Vec::with_capacity(48), hints: 0, work, accent: false };
        let code = self.glyphs.get(&self.data, g as usize)?;
        r.play(code, 0)?;
        r.pen.finish()
    }
}

fn fd_select(b: &[u8], at: usize, n: usize) -> Option<Vec<u8>> {
    match be(b, at, 1)? {
        0 => Some(b.get(at + 1..at + 1 + n)?.to_vec()),
        3 => {
            let mut v = vec![0u8; n];
            let ranges = be(b, at + 1, 2)?;
            let mut from = 0;
            for k in 0..ranges {
                let i = at + 3 + 3 * k;
                let (first, fd, next) = (be(b, i, 2)?, be(b, i + 2, 1)?, be(b, i + 3, 2)?);
                // In order, so that no glyph is written twice.
                if first < from {
                    return None;
                }
                if first < next {
                    from = next;
                    v.get_mut(first..next.min(n)).into_iter().flatten().for_each(|x| *x = fd as u8);
                }
            }
            Some(v)
        }
        _ => None,
    }
}

fn charset(b: &[u8], at: usize, n: usize, cid: bool) -> Vec<u16> {
    // ISOAdobe (and the expert sets, whose names are not looked for), or none in a CID font.
    if at < 3 {
        return (0..n).map(|g| if cid || (at == 0 && g < 229) || g == 0 { g as u16 } else { u16::MAX }).collect();
    }
    let mut v = Vec::with_capacity(n);
    v.push(0);
    let format = be(b, at, 1).unwrap_or(9);
    let mut i = at + 1;
    while v.len() < n {
        let Some(first) = be(b, i, 2) else { break };
        i += 2;
        let left = match format {
            0 => 0,
            1 | 2 => {
                let Some(x) = be(b, i, format) else { break };
                i += format;
                x
            }
            _ => break,
        };
        for k in 0..=left {
            if v.len() < n {
                v.push((first + k).min(u16::MAX as usize) as u16);
            }
        }
    }
    v.resize(n, u16::MAX);
    v
}

/// One charstring being played.
struct Run<'a, 'w> {
    f: &'a Cff,
    part: &'a Part,
    pen: Pen,
    stack: Vec<f64>,
    hints: usize,
    work: &'w mut usize,
    accent: bool,
}

impl<'a> Run<'a, '_> {
    /// `Some(true)` once the glyph has ended.
    fn play(&mut self, code: &'a [u8], depth: usize) -> Option<bool> {
        if depth > MAX_CALLS {
            return None;
        }
        let b = code;
        let mut i = 0;
        while let Some(&c) = b.get(i) {
            i += 1;
            *self.work = self.work.checked_sub(1)?;
            if self.pen.full {
                return None;
            }
            let num = match c {
                28 => {
                    i += 2;
                    Some(be(b, i - 2, 2)? as u16 as i16 as f64)
                }
                32..=246 => Some(c as f64 - 139.),
                247..=250 => {
                    i += 1;
                    Some((c as f64 - 247.) * 256. + be(b, i - 1, 1)? as f64 + 108.)
                }
                251..=254 => {
                    i += 1;
                    Some(-(c as f64 - 251.) * 256. - be(b, i - 1, 1)? as f64 - 108.)
                }
                255 => {
                    i += 4;
                    Some(be(b, i - 4, 4)? as u32 as i32 as f64 / 65536.)
                }
                _ => None,
            };
            if let Some(n) = num {
                if self.stack.len() >= MAX_STACK {
                    return None;
                }
                self.stack.push(n);
                continue;
            }
            match c {
                1 | 3 | 18 | 23 => {
                    self.hints += self.stack.len() / 2;
                    self.clear();
                }
                19 | 20 => {
                    self.hints += self.stack.len() / 2;
                    self.clear();
                    i += self.hints.div_ceil(8);
                }
                21 => {
                    let n = self.stack.len().checked_sub(2)?;
                    let (x, y) = (self.stack[n], self.stack[n + 1]);
                    self.clear();
                    self.pen.move_by(x, y);
                }
                22 | 4 => {
                    let d = *self.stack.last()?;
                    self.clear();
                    if c == 22 { self.pen.move_by(d, 0.) } else { self.pen.move_by(0., d) }
                }
                10 | 29 => {
                    let subrs = if c == 10 { self.part.subrs } else { self.f.global };
                    let bias = if subrs.count < 1240 { 107. } else if subrs.count < 33900 { 1131. } else { 32768. };
                    let n = self.stack.pop()? + bias;
                    if n < 0. {
                        return None;
                    }
                    let f = self.f;
                    if self.play(subrs.get(&f.data, n as usize)?, depth + 1)? {
                        return Some(true);
                    }
                }
                11 => return Some(false),
                14 => {
                    // With four values, an accented letter made of two others.
                    let n = self.stack.len();
                    if n >= 4 && !self.accent {
                        let v = [self.stack[n - 4], self.stack[n - 3], self.stack[n - 2], self.stack[n - 1]];
                        self.accented(v, depth)?;
                    }
                    self.pen.close();
                    return Some(true);
                }
                12 => {
                    let c = *b.get(i)?;
                    i += 1;
                    self.escape(c)?;
                }
                _ => {
                    self.draw(c)?;
                    self.stack.clear();
                }
            }
        }
        Some(false)
    }

    fn clear(&mut self) {
        self.stack.clear();
    }

    fn accented(&mut self, [dx, dy, base, accent]: [f64; 4], depth: usize) -> Option<()> {
        self.accent = true;
        let f = self.f;
        for (c, x, y) in [(base, 0., 0.), (accent, dx, dy)] {
            if !(0. ..256.).contains(&c) {
                return None;
            }
            let g = f.by_name(names::STRINGS[names::STANDARD[c as usize] as usize].as_bytes())?;
            self.stack.clear();
            self.hints = 0;
            self.pen.close();
            (self.pen.x, self.pen.y) = (x, y);
            self.play(f.glyphs.get(&f.data, g as usize)?, depth + 1)?;
        }
        Some(())
    }

    /// Lines and curves, whose operands come in groups.
    fn draw(&mut self, c: u8) -> Option<()> {
        let s = &self.stack[..];
        let p = &mut self.pen;
        *self.work = self.work.checked_sub(s.len())?;
        match c {
            5 => s.chunks_exact(2).for_each(|d| p.line_by(d[0], d[1])),
            6 | 7 => {
                let mut across = c == 6;
                for d in s {
                    if across { p.line_by(*d, 0.) } else { p.line_by(0., *d) }
                    across = !across;
                }
            }
            8 => curves(p, s),
            24 => {
                let n = s.len().checked_sub(2)?;
                curves(p, &s[..n]);
                p.line_by(s[n], s[n + 1]);
            }
            25 => {
                let n = s.len().checked_sub(6)?;
                s[..n].chunks_exact(2).for_each(|d| p.line_by(d[0], d[1]));
                curves(p, &s[n..]);
            }
            26 | 27 => {
                let odd = s.len() % 4 == 1;
                let mut extra = if odd { s[0] } else { 0. };
                for d in s[odd as usize..].chunks_exact(4) {
                    if c == 26 {
                        p.curve_by([extra, d[0], d[1], d[2], 0., d[3]]);
                    } else {
                        p.curve_by([d[0], extra, d[1], d[2], d[3], 0.]);
                    }
                    extra = 0.;
                }
            }
            30 | 31 => {
                let mut across = c == 31;
                let n = s.len() / 4;
                let last = if s.len() % 4 == 1 { s[s.len() - 1] } else { 0. };
                for (k, d) in s.chunks_exact(4).enumerate() {
                    let e = if k + 1 == n { last } else { 0. };
                    p.curve_by(if across { [d[0], 0., d[1], d[2], e, d[3]] } else { [0., d[0], d[1], d[2], d[3], e] });
                    across = !across;
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn escape(&mut self, c: u8) -> Option<()> {
        let s = &mut self.stack;
        let mut two = |f: fn(f64, f64) -> f64| {
            let (b, a) = (s.pop()?, s.pop()?);
            let v = f(a, b);
            s.push(if v.is_finite() { v } else { 0. });
            Some(())
        };
        match c {
            10 => two(|a, b| a + b),
            11 => two(|a, b| a - b),
            12 => two(|a, b| a / b),
            24 => two(|a, b| a * b),
            14 => {
                let v = s.pop()?;
                s.push(-v);
                Some(())
            }
            9 => {
                let v = s.pop()?;
                s.push(v.abs());
                Some(())
            }
            18 => s.pop().map(|_| ()),
            27 => {
                let v = *s.last()?;
                s.push(v);
                Some(())
            }
            28 => {
                let n = s.len().checked_sub(2)?;
                s.swap(n, n + 1);
                Some(())
            }
            34..=37 => {
                let v = std::mem::take(s);
                let p = &mut self.pen;
                let need = [7, 12, 9, 11][c as usize - 34];
                if v.len() < need {
                    return None;
                }
                match c {
                    34 => {
                        p.curve_by([v[0], 0., v[1], v[2], v[3], 0.]);
                        p.curve_by([v[4], 0., v[5], -v[2], v[6], 0.]);
                    }
                    35 => curves(p, &v[..12]),
                    36 => {
                        p.curve_by([v[0], v[1], v[2], v[3], v[4], 0.]);
                        p.curve_by([v[5], 0., v[6], v[7], v[8], -(v[1] + v[3] + v[7])]);
                    }
                    _ => {
                        let (dx, dy) = (v[0] + v[2] + v[4] + v[6] + v[8], v[1] + v[3] + v[5] + v[7] + v[9]);
                        p.curve_by([v[0], v[1], v[2], v[3], v[4], v[5]]);
                        let (ex, ey) = if dx.abs() > dy.abs() { (v[10], -dy) } else { (-dx, v[10]) };
                        p.curve_by([v[6], v[7], v[8], v[9], ex, ey]);
                    }
                }
                Some(())
            }
            _ => None,
        }
    }
}

fn curves(p: &mut Pen, s: &[f64]) {
    for d in s.chunks_exact(6) {
        p.curve_by([d[0], d[1], d[2], d[3], d[4], d[5]]);
    }
}
