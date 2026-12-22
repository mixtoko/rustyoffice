//! Black and white pictures of scanned documents: CCITT fax (groups 3 and 4) and JBIG2, to
//! rows of packed bits as PDF gives them (0 is black).
use crate::file::File;
use crate::filters::Codec;
use crate::object::{Dict, Obj, Stream};
use hayro_ccitt::EncodingMode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
            let m = meter(most);
            let used = m.checks.clone();
            let set = hayro_jbig2::DecodeSettings { strict: false, memory_limit: Some(MAX_MEMORY), cancel: Some(hayro_jbig2::CancelHandle::new(move || m.stop())) };
            let shared = get(b"JBIG2Globals").and_then(|g| f.decode(g.as_stream()?)).map(|g| g.0);
            let r = (|| {
                let globals = match &shared {
                    Some(g) => Some(hayro_jbig2::Globals::new(g, &set).ok()?),
                    None => None,
                };
                let page = hayro_jbig2::Page::new_embedded(data, globals.as_ref(), &set).ok()?;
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
            })();
            // What it worked beyond its pixels, already counted, goes against the document.
            let more = used.load(Ordering::Relaxed).min(most).saturating_mul(CHECK).saturating_sub(w * h);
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
}
