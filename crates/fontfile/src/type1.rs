//! Type 1 fonts (Adobe Type 1 Font Format): the clear part for the encoding and the matrix, the
//! encrypted part for the charstrings. Nothing of the PostScript is run: the few entries that
//! matter are looked for by their names.
use crate::cff::scaled;
use crate::names;
use crate::outline::{Matrix, Outline, Pen};
use std::collections::HashMap;
use std::ops::Range;

const MAX_CALLS: usize = 10;
const MAX_STACK: usize = 64;
/// Most subroutines and most glyphs.
const MAX_ENTRIES: usize = 65_535;

#[derive(Debug)]
pub struct Type1 {
    /// The private part, decrypted.
    data: Vec<u8>,
    subrs: Vec<Range<usize>>,
    glyphs: Vec<(Vec<u8>, Range<usize>)>,
    names: HashMap<Vec<u8>, u16>,
    encoding: Vec<Option<Vec<u8>>>,
    m: Matrix,
    /// Random bytes before each charstring; `None`: they are not encrypted.
    skip: Option<usize>,
}

fn decrypt(b: impl Iterator<Item = u8>, mut r: u16) -> impl Iterator<Item = u8> {
    b.map(move |c| {
        let p = c ^ (r >> 8) as u8;
        r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
        p
    })
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}
fn white(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n' | 0 | 12)
}

/// The tokens of PostScript that matter here: words, names (with their `/`) and brackets.
struct Words<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Iterator for Words<'a> {
    type Item = &'a [u8];
    fn next(&mut self) -> Option<&'a [u8]> {
        let b = self.b;
        loop {
            while b.get(self.i).is_some_and(|c| white(*c)) {
                self.i += 1;
            }
            if b.get(self.i) != Some(&b'%') {
                break;
            }
            while b.get(self.i).is_some_and(|c| !matches!(c, b'\n' | b'\r')) {
                self.i += 1;
            }
        }
        let from = self.i;
        let c = *b.get(from)?;
        self.i += 1;
        if !matches!(c, b'[' | b']' | b'{' | b'}') {
            while b.get(self.i).is_some_and(|c| !white(*c) && !matches!(c, b'[' | b']' | b'{' | b'}' | b'/' | b'(')) {
                self.i += 1;
            }
        }
        Some(&b[from..self.i])
    }
}
fn number(w: &[u8]) -> Option<f64> {
    std::str::from_utf8(w).ok()?.parse::<f64>().ok().filter(|x| x.is_finite())
}
fn integer(w: Option<&[u8]>) -> Option<usize> {
    std::str::from_utf8(w?).ok()?.parse().ok()
}

/// The data without the segment headers of a PFB file.
fn segments(b: Vec<u8>) -> Vec<u8> {
    if b.first() != Some(&0x80) {
        return b;
    }
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while b.get(i) == Some(&0x80) && matches!(b.get(i + 1), Some(1 | 2)) {
        let Some(n) = b.get(i + 2..i + 6) else { break };
        let n = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
        let from = i + 6;
        let to = from.saturating_add(n).min(b.len());
        o.extend_from_slice(&b[from..to]);
        i = to;
    }
    o
}

impl Type1 {
    pub fn parse(data: Vec<u8>) -> Option<Type1> {
        let data = segments(data);
        let at = find(&data, b"eexec")? + 5;
        let clear = &data[..at];
        let mut i = at;
        while data.get(i).is_some_and(|c| white(*c)) && i < at + 8 {
            i += 1;
        }
        let secret = &data[i..];
        let hex = secret.len() >= 4 && secret[..4].iter().all(|c| c.is_ascii_hexdigit());
        let private: Vec<u8> = if hex {
            let digits: Vec<u8> = secret.iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
            decrypt(digits.chunks_exact(2).map(|p| p[0] << 4 | p[1]), 55665).skip(4).collect()
        } else {
            decrypt(secret.iter().copied(), 55665).skip(4).collect()
        };
        let (encoding, m) = header(clear);
        let mut f = Type1 { data: vec![], subrs: vec![], glyphs: vec![], names: HashMap::new(), encoding, m, skip: Some(4) };
        f.read_private(&private);
        if f.glyphs.is_empty() {
            return None;
        }
        for (g, (n, _)) in f.glyphs.iter().enumerate() {
            f.names.entry(n.clone()).or_insert(g as u16);
        }
        f.data = private;
        Some(f)
    }

    fn read_private(&mut self, b: &[u8]) {
        let mut w = Words { b, i: 0 };
        // `n RD ` and then n bytes, from where the word after the number ends.
        let binary = |w: &mut Words, n: usize| -> Option<Range<usize>> {
            w.next()?;
            let from = w.i + 1;
            let to = from.checked_add(n).filter(|e| *e <= b.len())?;
            w.i = to;
            Some(from..to)
        };
        let mut in_glyphs = false;
        while let Some(x) = w.next() {
            if in_glyphs {
                if x == b"end" {
                    break;
                }
                if let Some(n) = x.strip_prefix(b"/") {
                    let at = w.i;
                    match integer(w.next()).and_then(|k| binary(&mut w, k)) {
                        Some(r) if self.glyphs.len() < MAX_ENTRIES => self.glyphs.push((n[..n.len().min(127)].to_vec(), r)),
                        Some(_) => break,
                        None => w.i = at,
                    }
                }
                continue;
            }
            match x {
                b"/lenIV" => {
                    let n = w.next().and_then(number).unwrap_or(4.);
                    self.skip = (n >= 0.).then_some(n as usize);
                }
                b"/CharStrings" => in_glyphs = true,
                // `dup 5 23 RD ...`, among the subroutines only.
                b"dup" if self.glyphs.is_empty() => {
                    let at = w.i;
                    let (k, n) = (integer(w.next()), integer(w.next()));
                    match (k, n) {
                        (Some(k), Some(n)) if k < MAX_ENTRIES => match binary(&mut w, n) {
                            Some(r) => {
                                if self.subrs.len() <= k {
                                    self.subrs.resize(k + 1, 0..0);
                                }
                                self.subrs[k] = r;
                            }
                            None => w.i = at,
                        },
                        _ => w.i = at,
                    }
                }
                _ => {}
            }
        }
    }

    pub fn count(&self) -> usize {
        self.glyphs.len()
    }
    pub fn name(&self, g: u16) -> Option<&[u8]> {
        self.glyphs.get(g as usize).map(|x| &x.0[..])
    }
    pub fn by_name(&self, n: &[u8]) -> Option<u16> {
        self.names.get(n).copied()
    }
    pub fn by_code(&self, c: u8) -> Option<u16> {
        self.by_name(self.encoding.get(c as usize)?.as_deref()?)
    }
    /// The bytes of a charstring, decrypted.
    fn code(&self, r: &Range<usize>) -> Vec<u8> {
        let b = self.data.get(r.clone()).unwrap_or(&[]);
        match self.skip {
            Some(n) => decrypt(b.iter().copied(), 4330).skip(n).collect(),
            None => b.to_vec(),
        }
    }
    pub fn outline(&self, g: u16, work: &mut usize) -> Option<Outline> {
        let mut r = Run { f: self, pen: Pen::new(self.m), stack: Vec::with_capacity(24), post: vec![], flex: None, flex_from: (0., 0.), work, side: (0., 0.), accent: false };
        r.play(&self.glyphs.get(g as usize)?.1, 0)?;
        r.pen.finish()
    }
}

/// The encoding and the matrix, from the clear part.
fn header(b: &[u8]) -> (Vec<Option<Vec<u8>>>, Matrix) {
    let mut e: Vec<Option<Vec<u8>>> = vec![None; 256];
    if let Some(at) = find(b, b"/Encoding") {
        let mut w = Words { b, i: at + 9 };
        let first = w.next();
        if first == Some(b"StandardEncoding") {
            for (c, s) in names::STANDARD.iter().enumerate().filter(|x| *x.1 != 0) {
                e[c] = Some(names::STRINGS[*s as usize].as_bytes().to_vec());
            }
        } else {
            while let Some(x) = w.next() {
                match x {
                    b"dup" => {
                        let c = w.next().and_then(|c| match c.strip_prefix(b"8#") {
                            Some(o) => usize::from_str_radix(std::str::from_utf8(o).ok()?, 8).ok(),
                            None => integer(Some(c)),
                        });
                        let n = w.next().and_then(|n| n.strip_prefix(b"/"));
                        if let (Some(c), Some(n)) = (c.filter(|c| *c < 256), n) {
                            e[c] = Some(n[..n.len().min(127)].to_vec());
                        }
                    }
                    b"def" | b"readonly" => break,
                    _ => {}
                }
            }
        }
    }
    let mut m = [0.001, 0., 0., 0.001, 0., 0.];
    if let Some(at) = find(b, b"/FontMatrix") {
        let v: Vec<f64> = Words { b, i: at + 11 }.skip(1).take(6).map_while(number).collect();
        if let [a, b, c, d, e, f] = v[..] {
            m = [a, b, c, d, e, f];
        }
    }
    (e, scaled(m))
}

struct Run<'a, 'w> {
    f: &'a Type1,
    pen: Pen,
    stack: Vec<f64>,
    /// The PostScript stack `callothersubr` leaves its values on.
    post: Vec<f64>,
    /// Points of a flex being gathered, and where it began.
    flex: Option<Vec<(f64, f64)>>,
    flex_from: (f64, f64),
    work: &'w mut usize,
    side: (f64, f64),
    accent: bool,
}

impl Run<'_, '_> {
    fn arg(&self, i: usize) -> Option<f64> {
        self.stack.get(i).copied()
    }
    fn go(&mut self, dx: f64, dy: f64) {
        if self.flex.is_some() {
            self.pen.x += dx;
            self.pen.y += dy;
        } else {
            self.pen.move_by(dx, dy);
        }
    }
    /// `Some(true)` once the glyph has ended.
    fn play(&mut self, code: &Range<usize>, depth: usize) -> Option<bool> {
        if depth > MAX_CALLS {
            return None;
        }
        *self.work = self.work.checked_sub(code.len())?;
        let b = self.f.code(code);
        let mut i = 0;
        while let Some(&c) = b.get(i) {
            i += 1;
            *self.work = self.work.checked_sub(1)?;
            if self.pen.full {
                return None;
            }
            if c >= 32 {
                let v = match c {
                    32..=246 => c as f64 - 139.,
                    247..=250 => {
                        i += 1;
                        (c as f64 - 247.) * 256. + *b.get(i - 1)? as f64 + 108.
                    }
                    251..=254 => {
                        i += 1;
                        -(c as f64 - 251.) * 256. - *b.get(i - 1)? as f64 - 108.
                    }
                    _ => {
                        i += 4;
                        let n = b.get(i - 4..i)?;
                        i32::from_be_bytes([n[0], n[1], n[2], n[3]]) as f64
                    }
                };
                if self.stack.len() >= MAX_STACK {
                    return None;
                }
                self.stack.push(v);
                continue;
            }
            match c {
                4 => self.go(0., self.arg(0)?),
                5 => self.pen.line_by(self.arg(0)?, self.arg(1)?),
                6 => self.pen.line_by(self.arg(0)?, 0.),
                7 => self.pen.line_by(0., self.arg(0)?),
                8 => self.pen.curve_by([self.arg(0)?, self.arg(1)?, self.arg(2)?, self.arg(3)?, self.arg(4)?, self.arg(5)?]),
                9 => self.pen.close(),
                10 => {
                    let n = self.stack.pop()?;
                    if n < 0. {
                        return None;
                    }
                    let r = self.f.subrs.get(n as usize)?.clone();
                    if self.play(&r, depth + 1)? {
                        return Some(true);
                    }
                    continue;
                }
                11 => return Some(false),
                13 => {
                    self.side.0 += self.arg(0)?;
                    (self.pen.x, self.pen.y) = self.side;
                }
                14 => {
                    self.pen.close();
                    return Some(true);
                }
                21 => self.go(self.arg(0)?, self.arg(1)?),
                22 => self.go(self.arg(0)?, 0.),
                30 => self.pen.curve_by([0., self.arg(0)?, self.arg(1)?, self.arg(2)?, self.arg(3)?, 0.]),
                31 => self.pen.curve_by([self.arg(0)?, 0., self.arg(1)?, self.arg(2)?, 0., self.arg(3)?]),
                12 => {
                    i += 1;
                    match *b.get(i - 1)? {
                        6 => {
                            let v = [self.arg(0)?, self.arg(1)?, self.arg(2)?, self.arg(3)?, self.arg(4)?];
                            self.accented(v, depth)?;
                            return Some(true);
                        }
                        7 => {
                            self.side = (self.side.0 + self.arg(0)?, self.side.1 + self.arg(1)?);
                            (self.pen.x, self.pen.y) = self.side;
                        }
                        12 => {
                            let (d, n) = (self.stack.pop()?, self.stack.pop()?);
                            let v = n / d;
                            self.stack.push(if v.is_finite() { v } else { 0. });
                            continue;
                        }
                        16 => {
                            self.other()?;
                            continue;
                        }
                        17 => {
                            let v = self.post.pop().unwrap_or(0.);
                            self.stack.push(v);
                            continue;
                        }
                        // Hints, and the current point after a flex (already there).
                        _ => {}
                    }
                }
                _ => {}
            }
            self.stack.clear();
        }
        Some(false)
    }

    /// `callothersubr`: flexes; what the others would do (hints) leaves nothing drawn.
    fn other(&mut self) -> Option<()> {
        let (which, n) = (self.stack.pop()?, self.stack.pop()?);
        if !(0. ..=MAX_STACK as f64).contains(&n) {
            return None;
        }
        let from = self.stack.len().checked_sub(n as usize)?;
        self.post.clear();
        self.post.extend(self.stack.drain(from..).rev());
        match which as i64 {
            1 => {
                self.flex = Some(vec![]);
                self.flex_from = (self.pen.x, self.pen.y);
            }
            2 => {
                let p = (self.pen.x, self.pen.y);
                if let Some(v) = self.flex.as_mut().filter(|v| v.len() < 7) {
                    v.push(p);
                }
            }
            0 => {
                let v = self.flex.take()?;
                // The first point is only a reference for the others.
                if let [_, a, b, c, d, e, f] = v[..] {
                    (self.pen.x, self.pen.y) = self.flex_from;
                    for [p, q, r] in [[a, b, c], [d, e, f]] {
                        let o = (self.pen.x, self.pen.y);
                        self.pen.curve_by([p.0 - o.0, p.1 - o.1, q.0 - p.0, q.1 - p.1, r.0 - q.0, r.1 - q.1]);
                    }
                }
            }
            _ => {}
        }
        Some(())
    }

    fn accented(&mut self, [asb, dx, dy, base, accent]: [f64; 5], depth: usize) -> Option<()> {
        if self.accent {
            return None;
        }
        self.accent = true;
        let side = self.side;
        for (c, at) in [(base, (0., 0.)), (accent, (side.0 - asb + dx, dy))] {
            if !(0. ..256.).contains(&c) {
                return None;
            }
            let g = self.f.by_name(names::STRINGS[names::STANDARD[c as usize] as usize].as_bytes())?;
            self.stack.clear();
            self.pen.close();
            self.side = at;
            self.play(&self.f.glyphs[g as usize].1.clone(), depth + 1)?;
        }
        Some(())
    }
}
