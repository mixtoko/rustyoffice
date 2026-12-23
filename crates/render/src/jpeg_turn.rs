//! Turns a JPEG photo without decoding it to pixels and compressing it again: the blocks of
//! coefficients are moved, mirrored and transposed, and only the entropy coding is redone. When
//! the side that ends up first is not a whole number of blocks (4000 × 3000 with halved colour),
//! the grid has to move; then the samples of each channel are cut in blocks again with the same
//! quantization, so that neither the quality nor the weight change noticeably.
//!
//! Only sequential JPEG in one scan (what cameras and phones write); for the rest, and for
//! anything odd or broken, `None`, and the caller goes through the pixels.
use ooxml::light_sort::LightSort;

/// Position in a block (row × 8 + column) of each coefficient, in the order of the file.
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
/// Fraction of a sample level kept between the two transforms.
const FINE: f32 = 8.;

type Block = [i16; 64];

/// How to turn: first the mirrors, as the picture is stored, then rows for columns.
#[derive(Clone, Copy)]
struct Turn {
    mirror_x: bool,
    mirror_y: bool,
    transpose: bool,
}
impl Turn {
    /// To leave upright a picture with this EXIF orientation.
    fn new(orientation: u8) -> Option<Turn> {
        let (mirror_x, mirror_y, transpose) = match orientation {
            2 => (true, false, false),
            3 => (true, true, false),
            4 => (false, true, false),
            5 => (false, false, true),
            6 => (false, true, true),
            7 => (true, true, true),
            8 => (true, false, true),
            _ => return None,
        };
        Some(Turn { mirror_x, mirror_y, transpose })
    }
}

struct Channel {
    id: u8,
    /// Blocks of it across and down in each unit of the scan.
    h: usize,
    v: usize,
    quant: usize,
    dc: usize,
    ac: usize,
    /// Blocks in a row, those that only fill the last unit included.
    across: usize,
    blocks: Vec<Block>,
}

/// Codes of a Huffman table, to read them.
struct Codes {
    /// Symbol and length for each start of `FAST` bits; length 0 if the code is longer.
    fast: Vec<(u8, u8)>,
    /// By length: one past the last code, and what to add to a code for its symbol.
    end: [i32; 17],
    shift: [i32; 17],
    symbols: Vec<u8>,
}
const FAST: u32 = 9;
impl Codes {
    fn new(counts: &[u8], symbols: &[u8]) -> Option<Codes> {
        let mut c = Codes { fast: vec![(0, 0); 1 << FAST], end: [0; 17], shift: [0; 17], symbols: symbols.to_vec() };
        let (mut code, mut k) = (0i32, 0usize);
        for len in 1..=16 {
            let n = counts[len - 1] as i32;
            c.shift[len] = k as i32 - code;
            for _ in 0..n {
                if len as u32 <= FAST {
                    let free = FAST - len as u32;
                    let at = (code as usize) << free;
                    c.fast.get_mut(at..at + (1 << free))?.fill((symbols[k], len as u8));
                }
                code += 1;
                k += 1;
            }
            if code > 1 << len {
                return None;
            }
            c.end[len] = code;
            code <<= 1;
        }
        Some(c)
    }
}

/// The compressed data, bit by bit.
struct Bits<'a> {
    b: &'a [u8],
    at: usize,
    hold: u64,
    n: u32,
    /// Zeros added after the end of the data, or before a marker.
    padding: u32,
}
impl Bits<'_> {
    #[inline]
    fn fill(&mut self) {
        while self.n <= 48 {
            let x = match (self.b.get(self.at), self.b.get(self.at + 1)) {
                (Some(0xFF), Some(0)) => {
                    self.at += 2;
                    0xFF
                }
                (Some(0xFF), _) | (None, _) => {
                    self.padding += 8;
                    0
                }
                (Some(x), _) => {
                    self.at += 1;
                    *x
                }
            };
            self.hold = self.hold << 8 | x as u64;
            self.n += 8;
        }
    }
    #[inline]
    fn peek(&self, k: u32) -> usize {
        (self.hold >> (self.n - k)) as usize & ((1 << k) - 1)
    }
    /// A symbol and the value of `size(symbol)` bits after it. At most 32 bits.
    #[inline]
    fn symbol(&mut self, c: &Codes) -> Option<u8> {
        self.fill();
        let (s, len) = c.fast[self.peek(FAST)];
        if len > 0 {
            self.n -= len as u32;
            return Some(s);
        }
        for len in FAST as usize + 1..=16 {
            let code = self.peek(len as u32) as i32;
            if code < c.end[len] {
                self.n -= len as u32;
                return c.symbols.get(usize::try_from(code + c.shift[len]).ok()?).copied();
            }
        }
        None
    }
    #[inline]
    fn value(&mut self, size: u32) -> i32 {
        if size == 0 {
            return 0;
        }
        let v = self.peek(size) as i32;
        self.n -= size;
        if v < 1 << (size - 1) {
            v - (1 << size) + 1
        } else {
            v
        }
    }
    /// Data that is not in the file has been used.
    fn over(&self) -> bool {
        self.n < self.padding
    }
    fn restart(&mut self) -> Option<()> {
        if self.b.get(self.at) != Some(&0xFF) || !matches!(self.b.get(self.at + 1), Some(0xD0..=0xD7)) {
            return None;
        }
        self.at += 2;
        (self.hold, self.n, self.padding) = (0, 0, 0);
        Some(())
    }
}

/// Size of a value in bits, as the format counts it.
#[inline]
fn size_of(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

struct Photo {
    w: usize,
    h: usize,
    /// Kind of frame: baseline or extended.
    frame: u8,
    quant: [Option<[u16; 64]>; 4],
    channels: Vec<Channel>,
    /// Segments to keep: density, colour profile, colour transform.
    kept: Vec<u8>,
}

/// Units of the scan across and down.
fn units(w: usize, h: usize, c: &[Channel]) -> (usize, usize) {
    let (hm, vm) = most(c);
    (w.div_ceil(8 * hm), h.div_ceil(8 * vm))
}
fn most(c: &[Channel]) -> (usize, usize) {
    (c.iter().map(|c| c.h).max().unwrap_or(1), c.iter().map(|c| c.v).max().unwrap_or(1))
}

fn read(b: &[u8]) -> Option<Photo> {
    let mut p = Photo { w: 0, h: 0, frame: 0, quant: [None; 4], channels: vec![], kept: vec![] };
    let mut codes: [Option<Codes>; 8] = Default::default();
    let mut interval = 0;
    let mut i = 2;
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    loop {
        if *b.get(i)? != 0xFF {
            return None;
        }
        let m = *b.get(i + 1)?;
        if m == 0xFF {
            i += 1;
            continue;
        }
        let n = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        let s = b.get(i + 4..(i + 2).checked_add(n)?)?;
        let whole = &b[i..i + 2 + n];
        i += 2 + n;
        match m {
            0xDB => {
                let mut s = s;
                while let Some((k, r)) = s.split_first() {
                    let (wide, id) = (k >> 4, (k & 15) as usize);
                    let len = if wide == 0 { 64 } else { 128 };
                    let d = r.get(..len)?;
                    let mut t = [0; 64];
                    for (j, z) in ZIGZAG.iter().enumerate() {
                        t[*z as usize] = if wide == 0 { d[j] as u16 } else { u16::from_be_bytes([d[2 * j], d[2 * j + 1]]) };
                    }
                    if t.contains(&0) {
                        return None;
                    }
                    *p.quant.get_mut(id)? = Some(t);
                    s = &r[len..];
                }
            }
            0xC4 => {
                let mut s = s;
                while let Some((k, r)) = s.split_first() {
                    let counts = r.get(..16)?;
                    let n: usize = counts.iter().map(|c| *c as usize).sum();
                    let v = r.get(16..16 + n).filter(|v| v.len() <= 256)?;
                    let (class, id) = ((k >> 4) as usize, (k & 15) as usize);
                    if class > 1 || id > 3 {
                        return None;
                    }
                    codes[class * 4 + id] = Some(Codes::new(counts, v)?);
                    s = &r[16 + n..];
                }
            }
            0xC0 | 0xC1 => {
                let n = *s.get(5)? as usize;
                if !p.channels.is_empty() || s[0] != 8 || !matches!(n, 1 | 3 | 4) || s.len() != 6 + 3 * n {
                    return None;
                }
                p.frame = m;
                p.h = u16::from_be_bytes([s[1], s[2]]) as usize;
                p.w = u16::from_be_bytes([s[3], s[4]]) as usize;
                if p.w == 0 || p.h == 0 || (p.w * p.h) as u64 > crate::canvas::MAX_PIXELS {
                    return None;
                }
                for c in s[6..].chunks_exact(3) {
                    let (h, v) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&h) || !(1..=4).contains(&v) || c[2] > 3 {
                        return None;
                    }
                    // A channel on its own goes block by block, whatever its factors say.
                    let (h, v) = if n == 1 { (1, 1) } else { (h, v) };
                    p.channels.push(Channel { id: c[0], h, v, quant: c[2] as usize, dc: 0, ac: 0, across: 0, blocks: vec![] });
                }
                if n > 1 && p.channels.iter().map(|c| c.h * c.v).sum::<usize>() > 10 {
                    return None;
                }
            }
            0xDD => interval = u16::from_be_bytes([*s.first()?, *s.get(1)?]) as usize,
            0xE0 | 0xEE => p.kept.extend_from_slice(whole),
            0xE2 if s.starts_with(b"ICC_PROFILE\0") => p.kept.extend_from_slice(whole),
            // Exif, comments and the like: they talk about the picture as it was.
            0xE1..=0xEF | 0xFE => {}
            0xDA => {
                let n = p.channels.len();
                if n == 0 || s.len() != 4 + 2 * n || s[0] as usize != n || s[1 + 2 * n..] != [0, 63, 0] {
                    return None;
                }
                for (c, t) in p.channels.iter_mut().zip(s[1..].chunks_exact(2)) {
                    if c.id != t[0] || t[1] >> 4 > 3 || t[1] & 15 > 3 || p.quant[c.quant].is_none() {
                        return None;
                    }
                    (c.dc, c.ac) = ((t[1] >> 4) as usize, 4 + (t[1] & 15) as usize);
                    if codes[c.dc].is_none() || codes[c.ac].is_none() {
                        return None;
                    }
                }
                break;
            }
            // Progressive, arithmetic, lossless…
            _ => return None,
        }
    }
    let (uw, uh) = units(p.w, p.h, &p.channels);
    // Each block takes two codes, so at least two bits: a small file cannot ask for much memory.
    let blocks: usize = p.channels.iter().map(|c| uw * uh * c.h * c.v).sum();
    if blocks > (b.len() - i) * 4 {
        return None;
    }
    for c in &mut p.channels {
        c.across = uw * c.h;
        c.blocks = vec![[0; 64]; uw * uh * c.h * c.v];
    }
    let mut r = Bits { b, at: i, hold: 0, n: 0, padding: 0 };
    let mut before = [0i32; 4];
    for u in 0..uw * uh {
        if interval > 0 && u > 0 && u % interval == 0 {
            r.restart()?;
            before = [0; 4];
        }
        for (c, before) in p.channels.iter_mut().zip(&mut before) {
            let (dc, ac) = (codes[c.dc].as_ref()?, codes[c.ac].as_ref()?);
            for k in 0..c.h * c.v {
                let at = (u / uw * c.v + k / c.h) * c.across + u % uw * c.h + k % c.h;
                let o = &mut c.blocks[at];
                let size = r.symbol(dc)? as u32;
                if size > 11 {
                    return None;
                }
                *before += r.value(size);
                o[0] = i16::try_from(*before).ok()?;
                let mut j = 1;
                while j < 64 {
                    let s = r.symbol(ac)?;
                    let (run, size) = ((s >> 4) as usize, (s & 15) as u32);
                    if size == 0 {
                        if run != 15 {
                            break;
                        }
                        j += 16;
                        continue;
                    }
                    if size > 10 {
                        return None;
                    }
                    j += run;
                    o[*ZIGZAG.get(j)? as usize] = r.value(size) as i16;
                    j += 1;
                }
            }
        }
        if r.over() {
            return None;
        }
    }
    Some(p)
}

/// The blocks in their new places, with `across` of them in a row. The mirrored sides are whole blocks.
fn moved(c: &Channel, t: Turn, across: usize, down: usize) -> Vec<Block> {
    // From where each coefficient comes, and its sign: mirroring changes that of the odd waves.
    let from: [(u8, i16); 64] = std::array::from_fn(|k| {
        let (row, col) = if t.transpose { (k % 8, k / 8) } else { (k / 8, k % 8) };
        let odd = (t.mirror_x && col % 2 == 1) != (t.mirror_y && row % 2 == 1);
        ((row * 8 + col) as u8, if odd { -1 } else { 1 })
    });
    let (iw, ih) = (c.across, c.blocks.len() / c.across);
    let mut o = Vec::with_capacity(across * down);
    for y in 0..down {
        for x in 0..across {
            let (x, y) = if t.transpose { (y, x) } else { (x, y) };
            let (x, y) = (if t.mirror_x { iw - 1 - x } else { x }, if t.mirror_y { ih - 1 - y } else { y });
            let b = &c.blocks[y * iw + x];
            o.push(from.map(|(k, s)| b[k as usize & 63] * s));
        }
    }
    o
}

/// Rows of the cosine transform: `[wave][sample]`.
fn waves() -> [[f32; 8]; 8] {
    std::array::from_fn(|u| std::array::from_fn(|x| ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.).cos() * if u == 0 { 0.125f32.sqrt() } else { 0.5 }))
}
/// `m · b · mᵀ`.
#[inline]
fn both_ways(m: &[[f32; 8]; 8], b: &[[f32; 8]; 8]) -> [[f32; 8]; 8] {
    let mut half = [[0f32; 8]; 8];
    for (h, m) in half.iter_mut().zip(m) {
        for (k, r) in m.iter().zip(b) {
            for (h, r) in h.iter_mut().zip(r) {
                *h += k * r;
            }
        }
    }
    let mut o = [[0f32; 8]; 8];
    for (o, h) in o.iter_mut().zip(&half) {
        for x in 0..8 {
            o[x] = (0..8).map(|k| h[k] * m[x][k]).sum();
        }
    }
    o
}

/// The same through the samples of the channel, `w` by `h` of them before turning, cut in blocks again.
fn cut_again(c: &Channel, t: Turn, q: &[u16; 64], (w, h): (usize, usize), across: usize, down: usize) -> Vec<Block> {
    let m = waves();
    let back: [[f32; 8]; 8] = std::array::from_fn(|a| std::array::from_fn(|b| m[b][a]));
    let row = c.across * 8;
    let mut px = vec![0i16; c.blocks.len() * 64];
    for (k, b) in c.blocks.iter().enumerate() {
        let (x, y) = (k % c.across * 8, k / c.across * 8);
        let f: [[f32; 8]; 8] = std::array::from_fn(|r| std::array::from_fn(|c| b[r * 8 + c] as f32 * q[r * 8 + c] as f32 * FINE));
        for (j, r) in both_ways(&back, &f).iter().enumerate() {
            for (d, v) in px[(y + j) * row + x..][..8].iter_mut().zip(r) {
                *d = v.round() as i16;
            }
        }
    }
    let inverse: [f32; 64] = std::array::from_fn(|k| {
        let k = if t.transpose { k % 8 * 8 + k / 8 } else { k };
        1. / (q[k] as f32 * FINE)
    });
    let mut o = Vec::with_capacity(across * down);
    for by in 0..down {
        for bx in 0..across {
            let s: [[f32; 8]; 8] = std::array::from_fn(|r| {
                std::array::from_fn(|c| {
                    let (x, y) = (bx * 8 + c, by * 8 + r);
                    let (x, y) = if t.transpose { (y, x) } else { (x, y) };
                    // Past the edge, the last sample.
                    let (x, y) = (x.min(w - 1), y.min(h - 1));
                    let (x, y) = (if t.mirror_x { w - 1 - x } else { x }, if t.mirror_y { h - 1 - y } else { y });
                    px[y * row + x] as f32
                })
            });
            let f = both_ways(&m, &s);
            // The mean of a black block goes one further than the rest may.
            o.push(std::array::from_fn(|k| (f[k / 8][k % 8] * inverse[k]).round().clamp(if k == 0 { -1024. } else { -1023. }, 1023.) as i16));
        }
    }
    o
}

/// Walks the scan giving each code: table (DC, AC and, from 4, those of colour), symbol, value and its bits.
fn walk(p: &Photo, mut put: impl FnMut(usize, u8, i32, u32)) -> Option<()> {
    let (uw, uh) = units(p.w, p.h, &p.channels);
    let mut before = [0i32; 4];
    for u in 0..uw * uh {
        for (n, (c, before)) in p.channels.iter().zip(&mut before).enumerate() {
            let table = if n == 0 { 0 } else { 2 };
            for k in 0..c.h * c.v {
                let b = &c.blocks[(u / uw * c.v + k / c.h) * c.across + u % uw * c.h + k % c.h];
                let d = b[0] as i32 - *before;
                *before = b[0] as i32;
                let size = size_of(d);
                if size > 11 {
                    return None;
                }
                put(table, size as u8, d, size);
                let mut run = 0;
                for z in &ZIGZAG[1..] {
                    let v = b[*z as usize & 63] as i32;
                    if v == 0 {
                        run += 1;
                        continue;
                    }
                    while run > 15 {
                        put(table + 1, 0xF0, 0, 0);
                        run -= 16;
                    }
                    let size = size_of(v);
                    put(table + 1, run << 4 | size as u8, v, size);
                    run = 0;
                }
                if run > 0 {
                    put(table + 1, 0, 0, 0);
                }
            }
        }
    }
    Some(())
}

/// The best table for how often each symbol comes (annex K.2): how many codes of each length, and the symbols.
fn best_codes(often: &[u32; 256]) -> ([u8; 16], Vec<u8>) {
    // One more, so that no code is all ones.
    let mut freq: Vec<u64> = often.iter().map(|f| *f as u64).chain([1]).collect();
    let mut len = [0usize; 257];
    let mut next = [usize::MAX; 257];
    loop {
        let least = |freq: &[u64], but: usize| (0..257).filter(|k| freq[*k] > 0 && *k != but).min_by_key(|k| (freq[*k], usize::MAX - k));
        let Some(a) = least(&freq, usize::MAX) else { break };
        let Some(b) = least(&freq, a) else { break };
        freq[a] += freq[b];
        freq[b] = 0;
        let mut k = a;
        loop {
            len[k] += 1;
            if next[k] == usize::MAX {
                break;
            }
            k = next[k];
        }
        next[k] = b;
        k = b;
        loop {
            len[k] += 1;
            if next[k] == usize::MAX {
                break;
            }
            k = next[k];
        }
    }
    let mut count = [0i32; 258];
    len.iter().filter(|l| **l > 0).for_each(|l| count[*l] += 1);
    // None longer than 16 bits.
    for i in (17..258).rev() {
        while count[i] > 0 {
            let mut j = i - 2;
            while count[j] == 0 {
                j -= 1;
            }
            count[i] -= 2;
            count[i - 1] += 1;
            count[j + 1] += 2;
            count[j] -= 1;
        }
    }
    if let Some(l) = (1..17).rev().find(|l| count[*l] > 0) {
        count[l] -= 1;
    }
    let mut symbols: Vec<u8> = (0..256).filter(|k| len[*k] > 0).map(|k| k as u8).collect();
    symbols.light_sort_by_key(|k| len[*k as usize]);
    (std::array::from_fn(|k| count[k + 1] as u8), symbols)
}

fn write(p: &Photo) -> Option<Vec<u8>> {
    let mut often = [[0u32; 256]; 4];
    walk(p, |t, s, _, _| often[t][s as usize] += 1)?;
    let mut o = vec![0xFF, 0xD8];
    o.extend_from_slice(&p.kept);
    let segment = |o: &mut Vec<u8>, m: u8, d: &[u8]| {
        o.extend_from_slice(&[0xFF, m]);
        o.extend_from_slice(&(d.len() as u16 + 2).to_be_bytes());
        o.extend_from_slice(d);
    };
    for (id, q) in p.quant.iter().enumerate() {
        let Some(q) = q.filter(|_| p.channels.iter().any(|c| c.quant == id)) else { continue };
        let wide = q.iter().any(|v| *v > 255);
        let mut d = vec![(wide as u8) << 4 | id as u8];
        for z in ZIGZAG {
            let v = q[z as usize].to_be_bytes();
            d.extend_from_slice(if wide { &v } else { &v[1..] });
        }
        segment(&mut o, 0xDB, &d);
    }
    let (w, h) = ((p.w as u16).to_be_bytes(), (p.h as u16).to_be_bytes());
    let mut d = vec![8, h[0], h[1], w[0], w[1], p.channels.len() as u8];
    p.channels.iter().for_each(|c| d.extend_from_slice(&[c.id, (c.h << 4 | c.v) as u8, c.quant as u8]));
    segment(&mut o, p.frame, &d);
    let mut codes = [[(0u16, 0u8); 256]; 4];
    for (t, codes) in codes.iter_mut().enumerate() {
        if often[t].iter().all(|f| *f == 0) {
            continue;
        }
        let (counts, symbols) = best_codes(&often[t]);
        let mut d = vec![(t as u8 & 1) << 4 | t as u8 >> 1];
        d.extend_from_slice(&counts);
        d.extend_from_slice(&symbols);
        segment(&mut o, 0xC4, &d);
        let (mut code, mut k) = (0u16, 0);
        for (l, n) in counts.iter().enumerate() {
            for _ in 0..*n {
                codes[symbols[k] as usize] = (code, l as u8 + 1);
                code = code.wrapping_add(1);
                k += 1;
            }
            code <<= 1;
        }
    }
    let mut d = vec![p.channels.len() as u8];
    p.channels.iter().enumerate().for_each(|(n, c)| d.extend_from_slice(&[c.id, if n == 0 { 0 } else { 0x11 }]));
    d.extend_from_slice(&[0, 63, 0]);
    segment(&mut o, 0xDA, &d);
    let (mut hold, mut n) = (0u64, 0u32);
    walk(p, |t, s, v, size| {
        let (code, len) = codes[t][s as usize];
        let low = (if v < 0 { v - 1 } else { v }) as u64 & ((1 << size) - 1);
        hold = (hold << len | code as u64) << size | low;
        n += len as u32 + size;
        while n >= 8 {
            n -= 8;
            let x = (hold >> n) as u8;
            o.push(x);
            if x == 0xFF {
                o.push(0);
            }
        }
    })?;
    if n > 0 {
        let x = ((hold << (8 - n)) as u8) | ((1u16 << (8 - n)) - 1) as u8;
        o.push(x);
        if x == 0xFF {
            o.push(0);
        }
    }
    o.extend_from_slice(&[0xFF, 0xD9]);
    Some(o)
}

/// The photo upright, from its EXIF orientation (2 to 8), without its EXIF data.
pub(crate) fn upright(b: &[u8], orientation: u8) -> Option<Vec<u8>> {
    let t = Turn::new(orientation)?;
    let mut p = read(b)?;
    let (hm, vm) = most(&p.channels);
    let (w, h) = (p.w, p.h);
    // With an odd side, mirroring would move the halved colour half a sample from the rest.
    if t.mirror_x && w % hm != 0 || t.mirror_y && h % vm != 0 {
        return None;
    }
    let whole = (!t.mirror_x || w % (8 * hm) == 0) && (!t.mirror_y || h % (8 * vm) == 0);
    if t.transpose {
        (p.w, p.h) = (h, w);
        p.channels.iter_mut().for_each(|c| (c.h, c.v) = (c.v, c.h));
    }
    let (uw, uh) = units(p.w, p.h, &p.channels);
    for c in &mut p.channels {
        let (across, down) = (uw * c.h, uh * c.v);
        c.blocks = if whole {
            moved(c, t, across, down)
        } else {
            // Its factors are already those of the turned picture.
            let (ch, cv) = if t.transpose { (c.v, c.h) } else { (c.h, c.v) };
            cut_again(c, t, p.quant[c.quant].as_ref()?, ((w * ch).div_ceil(hm), (h * cv).div_ceil(vm)), across, down)
        };
        c.across = across;
    }
    if t.transpose {
        for q in p.quant.iter_mut().flatten() {
            *q = std::array::from_fn(|k| q[k % 8 * 8 + k / 8]);
        }
        turn_density(&mut p.kept);
    }
    // One that was odd to begin with could be read before and not now.
    write(&p).filter(|b| crate::image_read::dimensions(b) == Some((p.w as u32, p.h as u32)))
}

/// The dots per inch across are now those down.
fn turn_density(kept: &mut [u8]) {
    let mut i = 0;
    while let Some(n) = kept.get(i + 2..i + 4).map(|n| u16::from_be_bytes([n[0], n[1]]) as usize) {
        if kept[i + 1] == 0xE0 && n >= 16 && kept.get(i + 4..i + 9) == Some(b"JFIF\0") {
            kept[i + 12..i + 16].rotate_left(2);
        }
        i += 2 + n;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use image::{DynamicImage, RgbImage};

    /// A picture in which every turn shows, smooth enough to compress well.
    pub fn sample(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 200 / w) as u8 + 20, (y * 200 / h) as u8 + 20, if x < w / 3 && y < h / 3 { 230 } else { 40 }]))
    }
    /// JPEG of it with the colour channels halved across and down, as phones write them, or whole.
    pub fn photo(im: &RgbImage, halved: bool) -> Vec<u8> {
        let (w, h) = (im.width() as usize, im.height() as usize);
        let k = if halved { 2 } else { 1 };
        let quant = |base: u16| std::array::from_fn(|i| base + (i / 8) as u16 + 2 * (i % 8) as u16);
        let mut p = Photo { w, h, frame: 0xC0, quant: [Some(quant(2)), Some(quant(3)), None, None], channels: vec![], kept: vec![0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0, 72, 0, 144, 0, 0] };
        for n in 0..3u8 {
            let f = if n == 0 { k } else { 1 };
            p.channels.push(Channel { id: n + 1, h: f, v: f, quant: (n > 0) as usize, dc: 0, ac: 0, across: 0, blocks: vec![] });
        }
        let (uw, uh) = units(w, h, &p.channels);
        let m = waves();
        for (n, c) in p.channels.iter_mut().enumerate() {
            let step = if n == 0 { 1 } else { k };
            c.across = uw * c.h;
            let q = p.quant[c.quant].unwrap();
            for by in 0..uh * c.v {
                for bx in 0..c.across {
                    let s: [[f32; 8]; 8] = std::array::from_fn(|r| {
                        std::array::from_fn(|c| {
                            let mut sum = 0.;
                            for d in 0..step * step {
                                let (x, y) = (((bx * 8 + c) * step + d % step).min(w - 1), ((by * 8 + r) * step + d / step).min(h - 1));
                                let [r, g, b] = im.get_pixel(x as u32, y as u32).0.map(|v| v as f32);
                                sum += match n {
                                    0 => 0.299 * r + 0.587 * g + 0.114 * b - 128.,
                                    1 => -0.1687 * r - 0.3313 * g + 0.5 * b,
                                    _ => 0.5 * r - 0.4187 * g - 0.0813 * b,
                                };
                            }
                            sum / (step * step) as f32
                        })
                    });
                    let f = both_ways(&m, &s);
                    c.blocks.push(std::array::from_fn(|k| (f[k / 8][k % 8] / q[k] as f32).round() as i16));
                }
            }
        }
        write(&p).unwrap()
    }
    /// What a decoder and an upright turn of the pixels give.
    fn turned(im: DynamicImage, o: u8) -> RgbImage {
        let mut im = im;
        im.apply_orientation(image::metadata::Orientation::from_exif(o).unwrap());
        im.into_rgb8()
    }
    fn most_different(a: &RgbImage, b: &RgbImage) -> (i32, f64) {
        assert_eq!(a.dimensions(), b.dimensions());
        let d = a.as_raw().iter().zip(b.as_raw()).map(|(a, b)| (*a as i32 - *b as i32).abs());
        (d.clone().max().unwrap(), d.map(|v| v as f64).sum::<f64>() / a.as_raw().len() as f64)
    }

    #[test]
    fn every_turn_is_that_of_the_pixels() {
        for halved in [false, true] {
            // Whole blocks, half a unit left, and any size.
            for (w, h) in [(64, 48), (64, 40), (72, 48), (61, 43), (1, 1), (17, 3)] {
                let j = photo(&sample(w, h), halved);
                let im = crate::image_read::decode(&j).unwrap();
                assert_eq!((im.width(), im.height()), (w, h));
                for o in 2..=8 {
                    let odd = halved && (w % 2 == 1 && matches!(o, 2 | 3 | 7 | 8) || h % 2 == 1 && matches!(o, 3 | 4 | 6 | 7));
                    let t = upright(&j, o);
                    assert_eq!(t.is_none(), odd, "{w}×{h} {o}");
                    let Some(t) = t else { continue };
                    let got = crate::image_read::decode(&t).unwrap().into_rgb8();
                    let (most, mean) = most_different(&got, &turned(im.clone(), o));
                    // Moving the grid rounds again, and enlarging the colour is not symmetrical in the decoder.
                    let (limit, on_average) = match (halved, w % 8 + h % 8) {
                        // In a few pixels that is all there is.
                        (true, _) if w < 40 => (255, 255.),
                        (true, _) => (60, 4.),
                        (false, 0) => (4, 0.5),
                        _ => (30, 3.),
                    };
                    assert!(most <= limit && mean < on_average, "{w}×{h} {halved} {o}: {most} {mean}");
                    assert!(t.len() < j.len() * 6 / 5 + 40, "{} {}", t.len(), j.len());
                }
            }
        }
    }

    #[test]
    fn whole_blocks_lose_nothing() {
        let j = photo(&sample(64, 48), true);
        let coefficients = |b: &[u8]| read(b).unwrap().channels.into_iter().map(|c| c.blocks).collect::<Vec<_>>();
        for (there, back) in [(2, 2), (3, 3), (4, 4), (5, 5), (6, 8), (7, 7), (8, 6)] {
            let t = upright(&upright(&j, there).unwrap(), back).unwrap();
            assert_eq!(coefficients(&t), coefficients(&j), "{there}");
            assert_eq!(t, j, "{there}");
        }
        // The dots per inch turn too.
        let t = upright(&j, 6).unwrap();
        assert_eq!((&j[14..18], &t[14..18]), (&[0, 72, 0, 144][..], &[0, 144, 0, 72][..]));
    }

    #[test]
    fn those_of_another_encoder() {
        let im = DynamicImage::ImageRgb8(sample(50, 34));
        for im in [im.clone(), im.to_luma8().into()] {
            let j = crate::image_write::jpeg_of(im, 90).unwrap();
            let t = upright(&j, 6).unwrap();
            let (most, mean) = most_different(&crate::image_read::decode(&t).unwrap().into_rgb8(), &turned(crate::image_read::decode(&j).unwrap(), 6));
            assert!(most <= 12 && mean < 1., "{most} {mean}");
        }
    }

    /// Halved colour, restart marks and tables of another program.
    #[test]
    fn a_photo_of_libjpeg() {
        let j = include_bytes!("../tests/photo_on_its_side.jpg");
        assert_eq!(crate::orientation::of(j), 6);
        let im = crate::image_read::decode(j).unwrap();
        assert_eq!((im.width(), im.height()), (72, 40));
        for o in 2..=8 {
            let t = crate::image_read::decode(&upright(j, o).unwrap()).unwrap().into_rgb8();
            let (most, mean) = most_different(&t, &turned(im.clone(), o));
            assert!(most < 60 && mean < 3., "{o}: {most} {mean}");
        }
        // With a mark missing it is broken.
        let at = j.windows(2).position(|m| m == [0xFF, 0xD1]).unwrap();
        let mut b = j.to_vec();
        b.drain(at..at + 2);
        assert!(upright(&b, 6).is_none());
    }

    #[test]
    fn codes_never_longer_than_sixteen_bits() {
        // Fibonacci numbers ask for the longest codes.
        let mut often = [0u32; 256];
        let (mut a, mut b) = (1u32, 1u32);
        for f in often.iter_mut().take(40) {
            *f = a;
            (a, b) = (b, a + b);
        }
        let (counts, symbols) = best_codes(&often);
        assert_eq!((symbols.len(), counts.iter().map(|c| *c as usize).sum::<usize>()), (40, 40));
        assert!(Codes::new(&counts, &symbols).is_some());
        // Only one symbol.
        let mut one = [0; 256];
        one[7] = 100;
        assert_eq!(best_codes(&one).1, [7]);
    }

    #[test]
    fn broken_photos_are_left_alone() {
        let j = photo(&sample(64, 40), true);
        for n in 0..j.len() - 2 {
            assert!(upright(&j[..n], 6).is_none(), "{n}");
        }
        // It says it is huge and brings nothing: no memory is asked for.
        let at = j.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap() + 5;
        let mut huge = j.clone();
        huge[at..at + 4].copy_from_slice(&[0x1F, 0x40, 0x1F, 0x40]);
        assert!(upright(&huge, 6).is_none());
        for k in 0..j.len() {
            for v in [0, 1, 0x7F, 0xFF, j[k] ^ 0x10] {
                let mut b = j.clone();
                b[k] = v;
                if let Some(t) = upright(&b, 6) {
                    let _ = crate::image_read::decode(&t);
                }
            }
        }
        assert!(upright(&j, 1).is_none() && upright(&j, 9).is_none());
    }
}
