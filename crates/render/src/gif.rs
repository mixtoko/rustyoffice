//! Writes animated GIF files, a frame at a time and without keeping any but the last one. Each
//! frame has only the box that changed, with its own palette, and what stays the same inside it is
//! transparent, so that a slide that waits costs nothing and one that moves, what moves.
use std::io::{self, Write};

/// The colour that is not drawn.
const CLEAR: u8 = 0;
const COLOURS: usize = 255;
/// Plain areas keep their colour as it is: how many colours at most, and from how many pixels.
const PLAIN: usize = 128;
const MIN_PLAIN: u32 = 64;
/// The shortest run of pixels that is part of a plain area.
const RUN: u32 = 8;
/// A pixel that did not change is drawn again if what is seen of it is further than this.
const FAR: i32 = 12;
/// A single frame waits no longer than this, in hundredths of a second.
const MAX_WAIT: u64 = 60_000;

/// A GIF being written.
pub struct Gif<W: Write> {
    out: W,
    w: usize,
    h: usize,
    /// The frame before, as it was given.
    last: Vec<u32>,
    /// What is seen of it, with the colours it was given.
    shown: Vec<u32>,
    first: bool,
    /// The box and the pixels of a frame, not written until it is known how long it lasts.
    waiting: Option<Ready>,
    /// Milliseconds since the beginning, and hundredths already said: rounding does not add up.
    time: u64,
    said: u64,
    written: u64,
    lzw: Lzw,
    colours: Colours,
}
struct Ready {
    at: [usize; 4],
    palette: Vec<u32>,
    data: Vec<u8>,
}

impl<W: Write> Gif<W> {
    /// `again`: when it ends, it starts again, for ever.
    pub fn new(mut out: W, w: usize, h: usize, again: bool) -> io::Result<Gif<W>> {
        if !(1..=65_535).contains(&w) || !(1..=65_535).contains(&h) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut head = b"GIF89a".to_vec();
        head.extend((w as u16).to_le_bytes());
        head.extend((h as u16).to_le_bytes());
        head.extend([0, 0, 0]);
        if again {
            head.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\0\0\0");
        }
        out.write_all(&head)?;
        Ok(Gif { out, w, h, last: vec![0; w * h], shown: vec![0; w * h], first: true, waiting: None, time: 0, said: 0, written: head.len() as u64, lzw: Lzw::default(), colours: Colours::default() })
    }
    /// Bytes written so far.
    pub fn written(&self) -> u64 {
        self.written
    }
    /// A frame (`0xRRGGBB`, row by row) that is seen for `ms` milliseconds. One like the one before
    /// only makes that one last longer.
    pub fn frame(&mut self, px: &[u32], ms: u32) -> io::Result<()> {
        if px.len() != self.w * self.h {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let at = if self.first { Some([0, 0, self.w, self.h]) } else { changed(&self.last, px, self.w) };
        if let Some(at) = at {
            self.flush()?;
            self.waiting = Some(self.pack(px, at));
            self.last.copy_from_slice(px);
            self.first = false;
        }
        self.time += ms as u64;
        Ok(())
    }
    /// The palette and the numbers of the pixels in a box.
    fn pack(&mut self, px: &[u32], [x, y, w, h]: [usize; 4]) -> Ready {
        let rows = || (y..y + h).map(|r| r * self.w + x..r * self.w + x + w);
        let near = |a: u32, b: u32| channels(a).iter().zip(channels(b)).all(|(a, b)| (a - b).abs() <= FAR);
        let same = |i: usize| !self.first && (self.last[i] ^ px[i]) & 0xFF_FFFF == 0 && near(self.shown[i], px[i]);
        self.colours.learn(rows().flatten().filter(|i| !same(*i)).map(|i| px[i]));
        let mut data = Vec::with_capacity(w * h);
        for i in rows().flatten() {
            data.push(if same(i) { CLEAR } else { self.colours.number(px[i], i % self.w, i / self.w) });
        }
        for (i, k) in rows().flatten().zip(&data).filter(|(_, k)| **k != CLEAR) {
            self.shown[i] = self.colours.palette[*k as usize];
        }
        Ready { at: [x, y, w, h], palette: self.colours.palette.clone(), data }
    }
    /// Writes the frame that waits, now that it is known until when it is seen.
    fn flush(&mut self) -> io::Result<()> {
        let Some(r) = self.waiting.take() else { return Ok(()) };
        // Most programs take less than two hundredths for ten.
        let mut left = (self.time / 10).saturating_sub(self.said).max(2);
        self.said += left;
        let mut b = vec![];
        image(&mut b, left.min(MAX_WAIT), &r, &mut self.lzw);
        left -= left.min(MAX_WAIT);
        while left > 0 {
            // More than a frame can wait: others with nothing in them.
            let nothing = Ready { at: [0, 0, 1, 1], palette: vec![0], data: vec![CLEAR] };
            image(&mut b, left.min(MAX_WAIT), &nothing, &mut self.lzw);
            left -= left.min(MAX_WAIT);
        }
        self.written += b.len() as u64;
        self.out.write_all(&b)
    }
    pub fn finish(mut self) -> io::Result<W> {
        self.flush()?;
        self.out.write_all(b";")?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// The box where two images are different.
fn changed(a: &[u32], b: &[u32], w: usize) -> Option<[usize; 4]> {
    let differ = |a: &u32, b: &u32| (a ^ b) & 0xFF_FFFF != 0;
    let (mut x0, mut x1, mut y0, mut y1) = (w, 0, usize::MAX, 0);
    for (y, (a, b)) in a.chunks_exact(w).zip(b.chunks_exact(w)).enumerate() {
        if a == b {
            continue;
        }
        let Some(first) = a.iter().zip(b).position(|(a, b)| differ(a, b)) else { continue };
        let last = a.iter().zip(b).rposition(|(a, b)| differ(a, b)).unwrap_or(first);
        (x0, x1) = (x0.min(first), x1.max(last + 1));
        (y0, y1) = (y0.min(y), y + 1);
    }
    (x1 > 0).then(|| [x0, y0, x1 - x0, y1 - y0])
}

/// The blocks of an image: how long it lasts, where it is, its palette and its pixels.
fn image(b: &mut Vec<u8>, wait: u64, r: &Ready, lzw: &mut Lzw) {
    b.extend([0x21, 0xF9, 4, 0b101]);
    b.extend((wait as u16).to_le_bytes());
    b.extend([CLEAR, 0, 0x2C]);
    r.at.iter().for_each(|v| b.extend((*v as u16).to_le_bytes()));
    // The palette has a power of two of colours.
    let bits = (r.palette.len().max(2) - 1).ilog2() as u8 + 1;
    b.push(0x80 | (bits - 1));
    let all = r.palette.iter().copied().chain(std::iter::repeat(0)).take(1 << bits);
    all.for_each(|c| b.extend([(c >> 16) as u8, (c >> 8) as u8, c as u8]));
    lzw.pack(&r.data, bits.max(2), b);
}

/// The palette of a frame.
struct Colours {
    /// Its first one is what is not drawn.
    palette: Vec<u32>,
    /// The colours that are in the palette as they are: all, if there are few.
    exact: std::collections::HashMap<u32, u8>,
    /// Pixels of each colour with five bits a channel, and their sums.
    seen: Vec<[u32; 4]>,
    /// The nearest one of the palette to each of those, plus one; 0 if it is not known yet.
    near: Vec<u16>,
}
impl Default for Colours {
    fn default() -> Colours {
        Colours { palette: vec![], exact: Default::default(), seen: vec![[0; 4]; 1 << 15], near: vec![0; 1 << 15] }
    }
}
fn channels(c: u32) -> [i32; 3] {
    [(c >> 16 & 255) as i32, (c >> 8 & 255) as i32, (c & 255) as i32]
}
fn cell([r, g, b]: [i32; 3]) -> usize {
    ((r >> 3) << 10 | (g >> 3) << 5 | b >> 3) as usize
}
/// The threshold of each pixel of an 8 by 8 square, from -32 to 31. It depends on the place alone, so
/// that a colour that stays does not flicker.
fn threshold(x: usize, y: usize) -> i32 {
    let (x, y) = (x & 7, y & 7);
    let v = (0..3).fold(0, |v, k| v << 2 | ((x ^ y) >> k & 1) << 1 | y >> k & 1);
    v as i32 - 32
}
impl Colours {
    /// The best palette for these pixels.
    fn learn(&mut self, pixels: impl Iterator<Item = u32> + Clone) {
        self.exact.clear();
        self.palette.clear();
        self.palette.push(0);
        // A slide has few colours: then, exactly those.
        let mut before = None;
        let few = pixels.clone().map(|c| c & 0xFF_FFFF).all(|c| {
            if before.replace(c) != Some(c) && !self.exact.contains_key(&c) {
                if self.palette.len() > COLOURS {
                    return false;
                }
                self.exact.insert(c, self.palette.len() as u8);
                self.palette.push(c);
            }
            true
        });
        if few {
            return;
        }
        self.exact.clear();
        self.palette.truncate(1);
        self.near.fill(0);
        self.seen.fill([0; 4]);
        // The colours of the plain areas, as they are: another one beside them would be seen.
        let mut plain: std::collections::HashMap<u32, u32> = Default::default();
        let mut run = (0, 0);
        for c in pixels.clone().map(|c| c & 0xFF_FFFF).chain(Some(u32::MAX)) {
            if c == run.0 {
                run.1 += 1;
                continue;
            }
            if run.1 >= RUN {
                *plain.entry(run.0).or_default() += run.1;
            }
            run = (c, 1);
        }
        let mut plain: Vec<(u32, u32)> = plain.into_iter().filter(|p| p.1 >= MIN_PLAIN).map(|(c, n)| (n, c)).collect();
        plain.sort_unstable_by(|a, b| b.cmp(a));
        for (_, c) in plain.into_iter().take(PLAIN) {
            self.exact.insert(c, self.palette.len() as u8);
            self.palette.push(c);
        }
        for c in pixels.filter(|c| !self.exact.contains_key(&(c & 0xFF_FFFF))) {
            let v = channels(c);
            let s = &mut self.seen[cell(v)];
            s[0] += 1;
            (0..3).for_each(|k| s[k + 1] += v[k] as u32);
        }
        // Boxes of colours, cut in two where it is worth most until there are enough.
        let used: Vec<([i32; 3], u32)> = self.seen.iter().filter(|s| s[0] > 0).map(|s| ([1, 2, 3].map(|k| (s[k] / s[0]) as i32), s[0])).collect();
        let mut boxes = vec![Group::of(used)];
        while boxes.len() + self.palette.len() <= COLOURS {
            let Some((k, _)) = boxes.iter().enumerate().filter(|(_, g)| g.worth > 0.).max_by(|a, b| a.1.worth.total_cmp(&b.1.worth)) else { break };
            let (a, b) = boxes.swap_remove(k).cut();
            boxes.extend([a, b]);
        }
        self.palette.extend(boxes.iter().map(Group::middle));
    }
    /// The number of a colour at a place, mixed with its neighbours if it is not there.
    fn number(&mut self, c: u32, x: usize, y: usize) -> u8 {
        if let Some(k) = self.exact.get(&(c & 0xFF_FFFF)) {
            return *k;
        }
        let t = threshold(x, y) / 5;
        let v = channels(c).map(|v| (v + t).clamp(0, 255));
        let near = &mut self.near[cell(v)];
        if *near == 0 {
            let far = |p: &u32| channels(*p).iter().zip(v).map(|(a, b)| (a - b) * (a - b)).sum::<i32>();
            *near = self.palette.iter().enumerate().skip(1).min_by_key(|(_, p)| far(p)).map_or(1, |(k, _)| k as u16);
        }
        *near as u8
    }
}
/// Colours that will be one of the palette, with how many pixels have each.
struct Group {
    all: Vec<([i32; 3], u32)>,
    /// The channel that varies most, and what is gained by cutting there.
    channel: usize,
    worth: f64,
}
impl Group {
    fn of(all: Vec<([i32; 3], u32)>) -> Group {
        let n = all.iter().map(|c| c.1 as f64).sum::<f64>().max(1.);
        let spread = [0, 1, 2].map(|k| {
            let mean = all.iter().map(|c| c.0[k] as f64 * c.1 as f64).sum::<f64>() / n;
            all.iter().map(|c| (c.0[k] as f64 - mean).powi(2) * c.1 as f64).sum::<f64>()
        });
        let channel = (0..3).max_by(|a, b| spread[*a].total_cmp(&spread[*b])).unwrap_or(0);
        // A big plain area is not worth all the palette.
        Group { worth: if all.len() < 2 { 0. } else { spread[channel] / n.sqrt() }, all, channel }
    }
    fn cut(self) -> (Group, Group) {
        let k = self.channel;
        let mut v = self.all;
        v.sort_unstable();
        v.sort_by_key(|c| c.0[k]);
        let n: f64 = v.iter().map(|c| c.1 as f64).sum();
        let mean = v.iter().map(|c| c.0[k] as f64 * c.1 as f64).sum::<f64>() / n.max(1.);
        let at = v.partition_point(|c| c.0[k] as f64 <= mean).clamp(1, v.len() - 1);
        let b = v.split_off(at);
        (Group::of(v), Group::of(b))
    }
    fn middle(&self) -> u32 {
        let n = self.all.iter().map(|c| c.1 as u64).sum::<u64>().max(1);
        let m = [0, 1, 2].map(|k| ((self.all.iter().map(|c| c.0[k] as u64 * c.1 as u64).sum::<u64>() + n / 2) / n) as u32);
        m[0] << 16 | m[1] << 8 | m[2]
    }
}

/// The compression of GIF: strings of pixels by their number, of 3 to 12 bits.
struct Lzw {
    /// The number of each string known plus one more pixel: `(string << 8 | pixel, number)`.
    known: Vec<(u32, u16)>,
}
const SLOTS: usize = 1 << 13;
const EMPTY: u32 = u32::MAX;
impl Default for Lzw {
    fn default() -> Lzw {
        Lzw { known: vec![(EMPTY, 0); SLOTS] }
    }
}
impl Lzw {
    /// Where a string is, or where it would go.
    fn slot(&self, key: u32) -> usize {
        let mut i = (key.wrapping_mul(0x9E37_79B1) >> 19) as usize;
        while self.known[i].0 != EMPTY && self.known[i].0 != key {
            i = (i + 1) % SLOTS;
        }
        i
    }
    fn pack(&mut self, data: &[u8], bits: u8, out: &mut Vec<u8>) {
        let clear = 1u16 << bits;
        let mut o = Bits { out, start: 0, held: 0, n: 0 };
        o.out.push(bits);
        o.begin();
        let (mut size, mut next) = (bits as u32 + 1, clear + 2);
        self.known.fill((EMPTY, 0));
        o.put(clear, size);
        let Some((first, rest)) = data.split_first() else {
            o.put(clear + 1, size);
            return o.end();
        };
        let mut now = *first as u16;
        for p in rest {
            let key = (now as u32) << 8 | *p as u32;
            let i = self.slot(key);
            if self.known[i].0 == key {
                now = self.known[i].1;
                continue;
            }
            o.put(now, size);
            now = *p as u16;
            if next == 4096 {
                // No more numbers: it begins again.
                o.put(clear, size);
                self.known.fill((EMPTY, 0));
                (size, next) = (bits as u32 + 1, clear + 2);
                continue;
            }
            self.known[i] = (key, next);
            if next == 1 << size {
                size += 1;
            }
            next += 1;
        }
        o.put(now, size);
        // Whoever reads has one more string after this one, that may need another bit.
        if next == 1 << size && size < 12 {
            size += 1;
        }
        o.put(clear + 1, size);
        o.end();
    }
}
/// Numbers of some bits in blocks of up to 255 bytes, each after its length.
struct Bits<'a> {
    out: &'a mut Vec<u8>,
    start: usize,
    held: u32,
    n: u32,
}
impl Bits<'_> {
    fn begin(&mut self) {
        self.start = self.out.len();
        self.out.push(0);
    }
    fn byte(&mut self) {
        self.out.push(self.held as u8);
        self.held >>= 8;
        self.n = self.n.saturating_sub(8);
        let long = self.out.len() - self.start - 1;
        self.out[self.start] = long as u8;
        if long == 255 {
            self.begin();
        }
    }
    fn put(&mut self, v: u16, size: u32) {
        self.held |= (v as u32) << self.n;
        self.n += size;
        while self.n >= 8 {
            self.byte();
        }
    }
    fn end(mut self) {
        if self.n > 0 {
            self.byte();
        }
        // An empty block is the end.
        if self.out.len() - self.start > 1 {
            self.out.push(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::AnimationDecoder;

    /// The frames of a GIF as another program sees them, and how long each one lasts.
    fn read(b: &[u8]) -> Vec<(Vec<u32>, u32)> {
        let d = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(b)).unwrap();
        d.into_frames()
            .map(|f| {
                let f = f.unwrap();
                let (n, d) = f.delay().numer_denom_ms();
                (f.buffer().pixels().map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]])).collect(), n / d)
            })
            .collect()
    }
    /// Pixels that repeat nothing, always the same ones.
    fn noise(n: usize, mut s: u32) -> Vec<u32> {
        (0..n).map(|_| { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); s >> 8 }).collect()
    }

    #[test]
    fn few_colours_come_back_exactly() {
        let (w, h) = (61, 37);
        let few = noise(200, 7);
        for colours in [1, 2, 3, 4, 5, 16, 17, 200] {
            let a: Vec<u32> = noise(w * h, 3).iter().map(|v| few[*v as usize % colours]).collect();
            let mut b = a.clone();
            (10..20).for_each(|x| b[5 * w + x] = 0x010203);
            let mut g = Gif::new(vec![], w, h, true).unwrap();
            g.frame(&a, 100).unwrap();
            g.frame(&a, 50).unwrap();
            g.frame(&b, 40).unwrap();
            let r = read(&g.finish().unwrap());
            assert_eq!(r.iter().map(|f| f.1).collect::<Vec<_>>(), [150, 40]);
            assert!(r[0].0 == a && r[1].0 == b, "{colours}");
        }
    }
    /// The numbers go through every size and begin again, whatever the length.
    #[test]
    fn long_strings_and_no_strings() {
        for (w, h) in [(1, 1), (2, 1), (3, 1), (7, 1), (255, 3), (300, 300)] {
            for bits in [0u32, 1, 3, 7, 0x7F] {
                let a: Vec<u32> = noise(w * h, 9).iter().map(|v| (v & bits) * 0x010101).collect();
                let mut g = Gif::new(vec![], w, h, false).unwrap();
                g.frame(&a, 100).unwrap();
                assert!(read(&g.finish().unwrap())[0].0 == a, "{w}x{h} {bits}");
            }
        }
        // Every length up to where the size of the numbers changes twice.
        for w in 1..1200 {
            let a: Vec<u32> = noise(w, 5).iter().map(|v| (v & 3) * 0x111111).collect();
            let mut g = Gif::new(vec![], w, 1, false).unwrap();
            g.frame(&a, 100).unwrap();
            assert!(read(&g.finish().unwrap())[0].0 == a, "{w}");
        }
    }
    #[test]
    fn a_photo_looks_the_same() {
        let (w, h) = (160, 120);
        let a: Vec<u32> = (0..w * h).map(|i| ((i % w * 255 / w) << 16 | (i / w * 255 / h) << 8 | (i % w + i / w) * 255 / (w + h)) as u32).collect();
        let mut g = Gif::new(vec![], w, h, false).unwrap();
        g.frame(&a, 100).unwrap();
        let r = &read(&g.finish().unwrap())[0].0;
        // By areas of 8 by 8, which is what is seen.
        for y in (0..h).step_by(8) {
            for x in (0..w).step_by(8) {
                let mean = |v: &[u32], k: usize| (0..64).map(|i| channels(v[(y + i / 8) * w + x + i % 8])[k]).sum::<i32>() / 64;
                for k in 0..3 {
                    assert!((mean(&a, k) - mean(r, k)).abs() < 14, "{x},{y}: {} {}", mean(&a, k), mean(r, k));
                }
            }
        }
    }
    /// A plain background beside a photo is exactly that colour, in every frame: nothing is left of what was over it.
    #[test]
    fn plain_areas_keep_their_colour() {
        let (w, h) = (160, 90);
        let photo = |x: usize, y: usize| ((x * 3 % 256) << 16 | (y * 5 % 256) << 8 | (x * y) % 256) as u32;
        let frame = |left: usize| -> Vec<u32> { (0..w * h).map(|i| if (left..left + 60).contains(&(i % w)) { photo(i % w - left, i / w) } else if i / w < 45 { 0xFFFFFF } else { 0xF4F6FA }).collect() };
        let frames = [frame(0), frame(50), frame(100)];
        let mut g = Gif::new(vec![], w, h, false).unwrap();
        frames.iter().for_each(|f| g.frame(f, 100).unwrap());
        for (r, f) in read(&g.finish().unwrap()).iter().zip(&frames) {
            for i in 0..w * h {
                if matches!(f[i], 0xFFFFFF | 0xF4F6FA) {
                    assert_eq!(r.0[i], f[i], "{},{}", i % w, i / w);
                }
            }
        }
    }
    #[test]
    fn times_do_not_drift_and_long_ones_are_split() {
        let mut g = Gif::new(vec![], 4, 4, false).unwrap();
        // Thirty frames a second are not a whole number of hundredths.
        for k in 0..30 {
            g.frame(&[k * 5; 16], if k % 3 == 2 { 34 } else { 33 }).unwrap();
        }
        let r = read(&g.finish().unwrap());
        assert_eq!((r.len(), r.iter().map(|f| f.1).sum::<u32>()), (30, 1000));
        let mut g = Gif::new(vec![], 4, 4, false).unwrap();
        g.frame(&[1; 16], 1_500_000).unwrap();
        let r = read(&g.finish().unwrap());
        assert!(r.iter().map(|f| f.1).eq([600_000, 600_000, 300_000]) && r.iter().all(|f| f.0 == [1; 16]));
        assert!(Gif::new(vec![], 70_000, 4, false).is_err() && Gif::new(vec![], 0, 4, false).is_err());
    }
}
