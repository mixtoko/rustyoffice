//! Black and white pictures of scanned documents: CCITT fax (groups 3 and 4) and JBIG2, to
//! rows of packed bits as PDF gives them (0 is black).
use ooxml::light_sort::LightSort;
use crate::file::File;
use crate::filters::Codec;
use crate::object::{Dict, Obj, Stream};
use hayro_ccitt::EncodingMode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::collections::HashMap;
use std::sync::Arc;

/// Pixels the JBIG2 decoder goes through between two checks, about.
const CHECK: usize = 1 << 16;
/// Times its own pixels a JBIG2 picture may work (its parts can be drawn over and over), and
/// checks any may have.
const MAX_TIMES: usize = 4;
const FREE_CHECKS: usize = 32;
/// Samples each pixel beyond its own counts as: they cost much more than plain ones.
const WEIGHT: usize = 8;
/// Memory for a JBIG2 page with its symbols.
const MAX_MEMORY: usize = 64 << 20;

/// Shared data of JBIG2 pictures, once inflated.
const MAX_GLOBALS: usize = 8 << 20;
/// Parts of a JBIG2 picture and other parts they name.
const MAX_SEGMENTS: usize = 1 << 14;
const MAX_NAMED: usize = 1 << 16;
/// Bytes of one table of codes and of all of them: each two bits may become a line of 16 bytes
/// and its place in a tree, which the decoder does not count as memory.
const MAX_TABLE: usize = 4 << 10;
const MAX_TABLES: usize = 32 << 10;
/// Symbols that go from dictionary to dictionary or to a region, again without being counted.
const MAX_SYMBOLS: u64 = 2 << 20;
/// Dictionaries that keep the state of the decoder for others.
const MAX_STATES: usize = 64;

/// What the segments of a JBIG2 picture ask for, looked at before decoding them.
#[derive(Default)]
struct Plan {
    segments: usize,
    named: usize,
    tables: usize,
    symbols: u64,
    states: usize,
    /// It has been cut short before anything that draws.
    lost: bool,
    /// Symbols each dictionary gives.
    gives: HashMap<u32, u64>,
}

/// A segment as the decoder will read it.
struct Segment<'b> {
    number: u32,
    kind: u8,
    /// The numbers of others, of `size` bytes each.
    names: &'b [u8],
    size: usize,
    data: &'b [u8],
}

fn number(x: &[u8]) -> u32 {
    x.iter().fold(0, |a, b| a << 8 | *b as u32)
}

impl<'b> Segment<'b> {
    /// The segment at `at`, which goes on to the next one. It has to be cut where the decoder
    /// cuts it: otherwise what is looked at is not what is decoded.
    fn read(b: &'b [u8], at: &mut usize) -> Option<Segment<'b>> {
        fn cut<'b>(b: &'b [u8], at: &mut usize, n: usize) -> Option<&'b [u8]> {
            let x = b.get(*at..at.checked_add(n)?)?;
            *at += n;
            Some(x)
        }
        let own = number(cut(b, at, 4)?);
        let flags = cut(b, at, 1)?[0];
        let first = cut(b, at, 1)?[0];
        let named = match first >> 5 {
            7 => {
                let n = ((first as u32 & 0x1F) << 24 | number(cut(b, at, 3)?)) as usize;
                cut(b, at, (n + 1).div_ceil(8))?;
                n
            }
            n => n as usize,
        };
        let size = if own <= 256 { 1 } else if own <= 65_536 { 2 } else { 4 };
        let names = cut(b, at, named.checked_mul(size)?)?;
        cut(b, at, if flags & 0x40 != 0 { 4 } else { 1 })?;
        let len = number(cut(b, at, 4)?);
        let data = if len == u32::MAX {
            // It ends where its data says: after two bytes that depend on how it is coded, and
            // that may also be among the places of the pixels around, which go before.
            let head = b.get(*at..)?;
            let coding = *head.get(17)?;
            let (end, places) = match (coding & 1 != 0, coding >> 1 & 3) {
                (true, _) => ([0, 0], 0),
                (_, 0) if coding & 0x10 != 0 => ([0xFF, 0xAC], 24),
                (_, 0) => ([0xFF, 0xAC], 8),
                _ => ([0xFF, 0xAC], 2),
            };
            let from = 18 + places;
            let k = head.get(from..)?.windows(2).position(|w| w == end)?;
            cut(b, at, from + k + 6)?
        } else {
            cut(b, at, len as usize)?
        };
        Some(Segment { number: own, kind: flags & 0x3F, names, size, data })
    }
}

impl Plan {
    /// Whether some segments are within the limits, with those seen before.
    fn takes(&mut self, b: &[u8]) -> bool {
        let (mut v, mut at) = (vec![], 0);
        // Cut short, or nothing the decoder understands: it stops there too.
        while let Some(s) = (at < b.len()).then(|| Segment::read(b, &mut at)).flatten() {
            self.segments += 1;
            self.named += s.names.len() / s.size;
            if self.segments > MAX_SEGMENTS || self.named > MAX_NAMED {
                return false;
            }
            v.push(s);
        }
        // (After the last one there may be a few bytes that are nothing. No segment has less than 11.)
        self.lost = b.len() - at.min(b.len()) >= 11 && !v.iter().any(|s| matches!(s.kind, 1..=47));
        // They are decoded in the order of their numbers, not in that of the file.
        v.light_sort_by_key(|s| s.number);
        v.iter().all(|s| self.takes_segment(s))
    }

    fn takes_segment(&mut self, s: &Segment) -> bool {
        let given: u64 = s.names.chunks_exact(s.size).map(|n| self.gives.get(&number(n)).copied().unwrap_or(0)).sum();
        match s.kind {
            53 => {
                self.tables += s.data.len();
                if s.data.len() > MAX_TABLE || self.tables > MAX_TABLES {
                    return false;
                }
            }
            0 => {
                let kind = s.data.get(..2).map_or(0, number);
                // The places of the pixels around go before the counts.
                let mut skip = 2;
                if kind & 1 == 0 {
                    skip += if kind >> 10 & 3 == 0 { 8 } else { 2 };
                }
                if kind & 2 != 0 && kind >> 12 & 1 == 0 {
                    skip += 4;
                }
                let exported = s.data.get(skip..skip + 4).map_or(0, number) as u64;
                self.states += (kind & 0x200 != 0) as usize;
                self.symbols += given + exported;
                // The first of a number is the one found.
                self.gives.insert(s.number, exported.max(self.gives.get(&s.number).copied().unwrap_or(0)));
            }
            4 | 6 | 7 => self.symbols += given,
            _ => {}
        }
        self.symbols <= MAX_SYMBOLS && self.states <= MAX_STATES
    }
}

/// The page of a JBIG2 picture with only its regions coded as fax, and the rows and pixels they have. Their
/// decoder checks once in each row and not every so many pixels, so what they take is measured
/// apart. `None` without any, or if they go over `most` pixels.
fn as_fax(b: &[u8], most: u64) -> Option<(Vec<u8>, usize, u64)> {
    let (mut v, mut at, mut rows, mut pixels) = (vec![], 0, 0, 0u64);
    while at < b.len() {
        let from = at;
        let Some(s) = Segment::read(b, &mut at) else { break };
        match s.kind {
            38 | 39 if s.data.get(17).is_some_and(|x| x & 1 != 0) => {
                let (w, h) = (number(&s.data[..4]) as u64, number(&s.data[4..8]) as u64);
                // A row costs something however narrow.
                pixels = pixels.saturating_add((w + 64).saturating_mul(h));
                if pixels > most {
                    return None;
                }
                rows += h as usize + 1;
            }
            // Of the page, and what draws nothing.
            48..=51 | 62 => {}
            _ => continue,
        }
        v.extend(&b[from..at]);
    }
    (rows > 0).then_some((v, rows, pixels))
}

/// Whether it is still worth going on: somebody cancelled, or it has worked too much.
#[derive(Clone)]
struct Meter {
    cancel: Option<Arc<AtomicBool>>,
    checks: Arc<AtomicUsize>,
    most: usize,
}

impl Meter {
    fn stop(&self) -> bool {
        self.checks.fetch_add(1, Ordering::Relaxed) >= self.most || self.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
    }
}

/// The parameters of the last filter of a stream.
fn parms(f: &File, s: &Stream) -> Option<Dict> {
    let p = f.resolve(s.dict.get(b"DecodeParms").or(s.dict.get(b"DP"))?);
    match &*p {
        Obj::Array(a) => f.resolve(a.last()?).as_dict().cloned(),
        p => p.as_dict().cloned(),
    }
}

/// A JBIG2 page and its shared data, to `h` rows of `w` bits.
fn jbig2_page(data: &[u8], shared: Option<&[u8]>, set: &hayro_jbig2::DecodeSettings, w: usize, h: usize) -> Option<Vec<u8>> {
    let globals = match shared {
        Some(g) => Some(hayro_jbig2::Globals::new(g, set).ok()?),
        None => None,
    };
    let page = hayro_jbig2::Page::new_embedded(data, globals.as_ref(), set).ok()?;
    let (pw, ph) = (page.width() as usize, page.height() as usize);
    if pw.saturating_mul(ph) > w.saturating_mul(h).saturating_mul(2).max(8 << 20) {
        return None;
    }
    let b = page.decode().ok()?;
    let row = w.div_ceil(8);
    let mut v = vec![0xFF; row * h];
    for (out, line) in v.chunks_exact_mut(row).zip(b.rows()) {
        for (o, x) in out.iter_mut().zip(line.iter().flat_map(|x| x.to_be_bytes())) {
            *o = !x;
        }
        // Past its width there may be anything.
        for x in pw..(pw.div_ceil(32) * 32).min(w) {
            out[x / 8] |= 0x80 >> (x % 8);
        }
    }
    Some(v)
}

/// Decodes `data` to `h` rows of `w` bits. The caller has counted the pixels.
pub fn decode(f: &File, s: &Stream, data: &[u8], codec: Codec, w: usize, h: usize) -> Option<Vec<u8>> {
    let p = parms(f, s);
    let get = |k: &[u8]| p.as_ref().and_then(|d| d.get(k)).map(|x| f.resolve(x));
    let meter = |most| Meter { cancel: f.cancel.borrow().clone(), checks: Arc::default(), most };
    match codec {
        Codec::Ccitt => {
            let num = |k: &[u8], d: i64| get(k).and_then(|x| x.as_i64()).unwrap_or(d);
            let flag = |k: &[u8], d: bool| get(k).map_or(d, |x| *x == Obj::Bool(true));
            let columns = num(b"Columns", 1728).clamp(1, 1 << 16) as usize;
            // Rows wider than the picture are work it was not counted for.
            if columns.saturating_mul(h) > w.saturating_mul(h).saturating_mul(2).max(8 << 20) {
                return None;
            }
            let m = meter(usize::MAX);
            let set = hayro_ccitt::DecodeSettings {
                columns: columns as u32,
                rows: h as u32,
                end_of_block: flag(b"EndOfBlock", true),
                end_of_line: flag(b"EndOfLine", false),
                rows_are_byte_aligned: flag(b"EncodedByteAlign", false),
                encoding: match num(b"K", 0) {
                    k if k < 0 => EncodingMode::Group4,
                    0 => EncodingMode::Group3_1D,
                    _ => EncodingMode::Group3_2D,
                },
                strict: false,
                cancel: Some(hayro_ccitt::CancelHandle::new(move || m.stop())),
            };
            let mut o = Rows { row: w.div_ceil(8), w, h, v: vec![] };
            // What came out before an error is worth showing.
            let _ = hayro_ccitt::decode(data, &mut o, &set);
            if o.v.is_empty() || f.cancelled() {
                return None;
            }
            // The rest of a cut one is white.
            o.v.resize(o.row * h, 0xFF);
            if flag(b"BlackIs1", false) {
                o.v.iter_mut().for_each(|b| *b = !*b);
            }
            Some(o.v)
        }
        Codec::Jbig2 => {
            let most = (w * h / CHECK).saturating_mul(MAX_TIMES) + FREE_CHECKS;
            let shared = match get(b"JBIG2Globals") {
                Some(g) => Some(f.decode_image(g.as_stream()?, MAX_GLOBALS)?.0),
                None => None,
            };
            let mut plan = Plan::default();
            if !shared.iter().all(|g| plan.takes(g)) || !plan.takes(data) || plan.lost {
                return None;
            }
            let run = |data: &[u8], shared: Option<&[u8]>, most: usize| {
                let m = meter(most);
                let used = m.checks.clone();
                let set = hayro_jbig2::DecodeSettings { strict: false, memory_limit: Some(MAX_MEMORY), cancel: Some(hayro_jbig2::CancelHandle::new(move || m.stop())) };
                let r = jbig2_page(data, shared, &set, w, h);
                (r, used.load(Ordering::Relaxed).min(most))
            };
            let mut rows = 0;
            if let Some((fax, n, pixels)) = as_fax(data, (w * h).saturating_mul(MAX_TIMES).max(8 << 20) as u64) {
                if !f.spend_samples((pixels as usize).saturating_sub(w * h)) {
                    return None;
                }
                let r = run(&fax, None, most + n);
                // Most often there is nothing else.
                if fax.len() == data.len() && shared.is_none() {
                    return r.0;
                }
                rows = r.1;
            }
            let (r, used) = run(data, shared.as_deref(), most + rows);
            // What it worked beyond its pixels, already counted, goes against the document.
            let more = used.saturating_sub(rows).saturating_mul(CHECK).saturating_sub(w * h);
            f.spend_samples(more.saturating_mul(WEIGHT)).then_some(r).flatten()
        }
        _ => None,
    }
}

/// Rows of bits, white being 1.
struct Rows {
    row: usize,
    w: usize,
    h: usize,
    v: Vec<u8>,
}

impl hayro_ccitt::Decoder for Rows {
    fn push_row(&mut self, changes: &[u32]) {
        let from = self.v.len();
        if from >= self.row * self.h {
            return;
        }
        self.v.resize(from + self.row, 0xFF);
        let out = &mut self.v[from..];
        // From white: each pair is where black starts and ends.
        for c in changes.chunks(2) {
            let a = (c[0] as usize).min(self.w);
            let b = c.get(1).map_or(self.w, |b| (*b as usize).min(self.w));
            if a >= b {
                continue;
            }
            let (first, last) = (a / 8, (b - 1) / 8);
            let (l, r) = (0xFFu8 >> (a % 8), 0xFFu8 << (7 - (b - 1) % 8));
            if first == last {
                out[first] &= !(l & r);
            } else {
                out[first] &= !l;
                out[first + 1..last].fill(0);
                out[last] &= !r;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{assemble, sample_objects, stream};

    /// The first row of the picture `Im2` of a file with this filter.
    fn read(dict: &str, data: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
        let mut o = sample_objects();
        o[8] = stream(dict, data);
        let d = crate::Document::open(assemble(&o, "/Root 1 0 R"), None).ok()?;
        let s = d.file.resolve(&Obj::Ref(9, 0));
        let s = s.as_stream()?;
        let (data, codec) = d.file.decode_image(s, 1 << 20)?;
        decode(&d.file, s, &data, codec, w, h)
    }

    #[test]
    fn fax() {
        // Group 4: a white row (V0), one with 4 black from 2 (horizontal: white 2, black 4,
        // then V0), and the same again (V0, V0, V0).
        // 1 | 001 0111 011 1 | 1 1 1 | end of block
        let bits = "1001011101111110000000000010000000000010000";
        let bytes: Vec<u8> = bits.as_bytes().chunks(8).map(|c| c.iter().enumerate().fold(0, |a, (i, b)| a | (b - b'0') << (7 - i))).collect();
        let d = "/Subtype/Image/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns 16/Rows 3>>";
        assert_eq!(read(d, &bytes, 16, 3), Some(vec![0xFF, 0xFF, 0xC3, 0xFF, 0xC3, 0xFF]));
        let d = "/Subtype/Image/Filter[/CCITTFaxDecode]/DecodeParms[<</K -1/Columns 16/BlackIs1 true>>]";
        // A picture taller than what there is: the rest is white.
        assert_eq!(read(d, &bytes, 16, 4), Some(vec![0, 0, 0x3C, 0, 0x3C, 0, 0, 0]));
        // Rows out of proportion, and nothing at all.
        assert_eq!(read("/Filter/CCF/DecodeParms<</K -1/Columns 65535>>", &bytes, 1, 1 << 20), None);
        assert_eq!(read("/Filter/CCF", b"", 16, 3), None);
    }

    #[test]
    fn jbig2() {
        // Page information (8 by 2, white) and a generic region in MMR: a white row and one
        // with the first two pixels black.
        let mut b = vec![0, 0, 0, 0, 48, 0, 1, 0, 0, 0, 19];
        b.extend([0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        // V0 | horizontal, white 0 (00110101), black 2 (11), V0
        let mmr = [0b1001_0011, 0b0101_1110];
        b.extend([0, 0, 0, 1, 38, 0, 1, 0, 0, 0, 18 + mmr.len() as u8]);
        b.extend([0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        b.extend(mmr);
        assert_eq!(read("/Filter/JBIG2Decode", &b, 8, 2), Some(vec![0xFF, 0x3F]));
        // A page of another size than the picture says.
        assert_eq!(read("/Filter/JBIG2Decode", &b, 16, 3), Some(vec![0xFF, 0xFF, 0x3F, 0xFF, 0xFF, 0xFF]));
        // Huge pages and cut data.
        let mut huge = b.clone();
        huge[11..19].fill(0x7F);
        assert_eq!(read("/Filter/JBIG2Decode", &huge, 8, 2), None);
        for n in 0..b.len() {
            let _ = read("/Filter/JBIG2Decode", &b[..n], 8, 2);
        }
    }

    /// A page of `h` rows with a region in fax, all white but for one black pixel in each row.
    fn scan(w: u32, h: u32) -> Vec<u8> {
        let be = |v: u32| v.to_be_bytes();
        let size = [be(w), be(h), be(0), be(0)].concat();
        // The first row: horizontal, white 0 (00110101), black 1 (010), V0. The others, V0 three times.
        let mut bits: Vec<bool> = "001001101010101".chars().map(|c| c == '1').collect();
        bits.extend(vec![true; 3 * (h as usize - 1)]);
        let fax: Vec<u8> = bits.chunks(8).map(|c| c.iter().enumerate().fold(0, |a, (i, b)| a | (*b as u8) << (7 - i))).collect();
        [segment(0, 48, &[], &[&size[..], &[0; 3]].concat()), segment(1, 38, &[], &[&size[..], &[0, 1], &fax].concat())].concat()
    }

    /// The decoder of fax checks in each row, which is not the work of so many pixels.
    #[test]
    fn a_whole_page_in_fax() {
        let (w, h) = (2480, 3508);
        let row = [&[0x7F][..], &[0xFF; 309]].concat();
        let b = scan(w, h);
        assert!(read("/Filter/JBIG2Decode", &b, w as usize, h as usize).unwrap() == row.repeat(h as usize));
        // With a region of another kind on its corner, which goes the other way.
        let other = [&64u32.to_be_bytes()[..], &64u32.to_be_bytes(), &[0; 8], &[0, 0, 3, 255, 253, 255, 2, 254, 254, 254, 0x55, 0xAA, 0xFF, 0xAC]].concat();
        let v = read("/Filter/JBIG2Decode", &[b.clone(), segment(2, 38, &[], &other)].concat(), w as usize, h as usize).unwrap();
        // Cut before the region it is not a white page.
        assert_eq!(read("/Filter/JBIG2Decode", &b[..60], w as usize, h as usize), None);
        assert!(read("/Filter/JBIG2Decode", &[&b[..30], b"\r\n"].concat(), w as usize, h as usize).is_some());
        assert!(v[..310 * 64] != row.repeat(64) && v[310 * 64..] == row.repeat(h as usize - 64));
        // The same region over and over is too much, and so are rows without end.
        let fax = |k: usize| as_fax(&[&b[..], &b[30..].repeat(k)].concat(), 4 * w as u64 * h as u64).is_some();
        assert!(fax(2) && !fax(4));
        assert!(as_fax(&scan(1, 1 << 20), 8 << 20).is_none());
        // Nor one with the largest sizes that can be written, whose product is over 64 bits.
        let mut huge = b.clone();
        let at = b.len() - (3508 * 3usize + 12).div_ceil(8) - 18;
        huge[at..at + 8].fill(0xFF);
        assert!(as_fax(&huge, 8 << 20).is_none());
    }

    /// A segment with its number, kind and data, naming others.
    fn segment(n: u32, kind: u8, names: &[u8], data: &[u8]) -> Vec<u8> {
        [&n.to_be_bytes()[..], &[kind, (names.len() as u8) << 5], names, &[1], &(data.len() as u32).to_be_bytes(), data].concat()
    }

    #[test]
    fn what_segments_ask_for() {
        let takes = |v: &[Vec<u8>]| Plan::default().takes(&v.concat());
        // Tables: one too large, and many.
        assert!(takes(&[segment(1, 53, &[], &[0; 4096])]));
        assert!(!takes(&[segment(1, 53, &[], &[0; 4097])]));
        assert!(!takes(&(0..9).map(|k| segment(k, 53, &[], &[0; 4000])).collect::<Vec<_>>()));
        // Symbols handed on again and again: Huffman, so that the counts are right after.
        let dict = |n: u32, names: &[u8], out: u32| segment(n, 0, names, &[&[0, 1][..], &out.to_be_bytes(), &[0; 4]].concat());
        let chain = |k: u32| (1..k).fold(vec![dict(0, &[], 1 << 18)], |mut v, n| { v.push(dict(n, &[n as u8 - 1], 1 << 18)); v });
        assert!(takes(&chain(4)));
        assert!(!takes(&chain(5)));
        // With arithmetic coding the places of the pixels come before.
        assert!(!takes(&[segment(1, 0, &[], &[&[0, 0][..], &[0; 8], &(3u32 << 20).to_be_bytes(), &[0; 4]].concat())]));
        let text = |n: usize| [vec![dict(0, &[], 1 << 18)], (0..n).map(|k| segment(k as u32 + 1, 6, &[0], &[])).collect()].concat();
        assert!(takes(&text(7)) && !takes(&text(8)));
        assert!(!takes(&(0..65).map(|k| segment(k, 0, &[], &[2, 1, 0, 0, 0, 0, 0, 0, 0, 0])).collect::<Vec<_>>()));
        // A length that is not said: what goes after is seen too.
        let mut open = segment(1, 38, &[], &[]);
        let k = open.len() - 4;
        open[k..].fill(0xFF);
        open.extend([0; 17]);
        open.extend([1, 9, 9, 0, 0, 0, 0, 0, 1]);
        assert!(!takes(&[open, segment(2, 53, &[], &[0; 5000])]));
        assert!(!takes(&vec![segment(1, 62, &[], &[]); MAX_SEGMENTS + 1]));
        // The decoder looks for that end after the places of the pixels around: one among them
        // does not hide what follows inside a segment that would be let through.
        for (coding, places) in [(0u8, 8), (0x10, 24), (2, 2)] {
            let mut open = segment(1, 38, &[], &[]);
            let k = open.len() - 4;
            open[k..].fill(0xFF);
            open.extend([0; 17]);
            open.push(coding);
            let mut around = vec![0xFF, 0xAC, 0, 0, 0, 0];
            around.resize(places.max(6), 0);
            open.extend(around);
            open.extend([0xFF, 0xAC, 0, 0, 0, 1]);
            assert!(!takes(&[open, segment(2, 53, &[], &[0; 5000])]), "{coding}");
        }
        // It decodes them by their numbers, wherever they are in the file.
        let mut back = chain(5);
        back.reverse();
        assert!(!takes(&back));
        let mut back = vec![dict(0, &[], 1 << 18)];
        back.splice(0..0, (0..8).map(|k| segment(k + 1, 6, &[0], &[])));
        assert!(!takes(&back));
    }
}
