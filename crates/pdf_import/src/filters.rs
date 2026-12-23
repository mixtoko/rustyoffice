//! Stream filters (ISO 32000-2, 7.4): Flate, LZW, ASCII85, ASCIIHex and RunLength, with the PNG
//! and TIFF predictors. Image codecs (DCT, JPX, JBIG2, CCITT) are not decoded: `decode` stops
//! before them and says which one is left. Output is bounded in size and in ratio to the input.
use crate::object::{Dict, Obj};

/// Largest decoded stream.
pub const MAX_OUTPUT: usize = 256 << 20;

/// What is left after the decodable filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    None,
    Dct,
    Jpx,
    Jbig2,
    Ccitt,
}

#[derive(Debug, PartialEq)]
pub enum Error {
    Unsupported(String),
    TooLarge,
}

/// Bytes a stream of `input` bytes may decode to: generous for real files, small for bombs.
fn limit(input: usize, max: usize) -> usize {
    input.saturating_mul(2000).max(4 << 20).min(max)
}

/// The same for contents, fonts and tables, all the filters together: a page of real ones is
/// never packed to a two-hundredth, and a small file does not grow to hundreds of megabytes.
pub fn plain_limit(input: usize) -> usize {
    input.saturating_mul(200).clamp(24 << 20, MAX_OUTPUT)
}

/// The filters and their parameters, as arrays of the same length.
fn chain(d: &Dict) -> Vec<(Vec<u8>, Option<&Dict>)> {
    let names: Vec<&Obj> = match d.get(b"Filter").or(d.get(b"F")) {
        Some(Obj::Array(a)) => a.iter().collect(),
        Some(o @ Obj::Name(_)) => vec![o],
        _ => vec![],
    };
    let parms: Vec<Option<&Dict>> = match d.get(b"DecodeParms").or(d.get(b"DP")) {
        Some(Obj::Array(a)) => a.iter().map(|o| o.as_dict()).collect(),
        Some(Obj::Dict(p)) => vec![Some(p)],
        _ => vec![],
    };
    names.iter().take(8).enumerate().filter_map(|(i, n)| Some((n.as_name()?.to_vec(), parms.get(i).copied().flatten()))).collect()
}

/// Decodes `raw` with the filters of `d` up to an image codec, which is returned undecoded.
#[cfg(test)]
pub fn decode(raw: &[u8], d: &Dict, max: usize) -> Result<(Vec<u8>, Codec), Error> {
    decode_counting(raw, d, max, &mut 0)
}

/// [`decode`], adding to `produced` the bytes each filter put out, also when one fails (a
/// stream too large has put out as much as it was allowed).
pub fn decode_counting(raw: &[u8], d: &Dict, max: usize, produced: &mut usize) -> Result<(Vec<u8>, Codec), Error> {
    let mut v: Option<Vec<u8>> = None;
    for (name, p) in chain(d) {
        let input = v.as_deref().unwrap_or(raw);
        let cap = limit(input.len(), max);
        let codec = match &name[..] {
            b"DCTDecode" | b"DCT" => Codec::Dct,
            b"JPXDecode" => Codec::Jpx,
            b"JBIG2Decode" => Codec::Jbig2,
            b"CCITTFaxDecode" | b"CCF" => Codec::Ccitt,
            _ => Codec::None,
        };
        if codec != Codec::None {
            return Ok((v.unwrap_or_else(|| raw.to_vec()), codec));
        }
        let out = (|| {
            Ok(match &name[..] {
                b"FlateDecode" | b"Fl" => predict(flate(input, cap)?, p, cap)?,
                b"LZWDecode" | b"LZW" => {
                    let early = p.and_then(|p| p.get(b"EarlyChange")).and_then(|o| o.as_i64()).unwrap_or(1) != 0;
                    predict(lzw(input, early, cap)?, p, cap)?
                }
                b"ASCII85Decode" | b"A85" => ascii85(input),
                b"ASCIIHexDecode" | b"AHx" => ascii_hex(input),
                b"RunLengthDecode" | b"RL" => run_length(input, cap)?,
                b"Crypt" => input.to_vec(),
                n => return Err(Error::Unsupported(String::from_utf8_lossy(n).into())),
            })
        })();
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                if e == Error::TooLarge {
                    *produced = produced.saturating_add(cap);
                }
                return Err(e);
            }
        };
        *produced = produced.saturating_add(out.len());
        v = Some(out);
    }
    Ok((v.unwrap_or_else(|| raw.to_vec()), Codec::None))
}

/// zlib (or raw deflate when the header is broken), keeping what came out before an error:
/// many files have a truncated or damaged end.
fn flate(b: &[u8], cap: usize) -> Result<Vec<u8>, Error> {
    let zlib = b.len() >= 2 && (b[0] & 0x0F) == 8 && (u16::from(b[0]) << 8 | u16::from(b[1])) % 31 == 0;
    let mut d = flate2::Decompress::new(zlib);
    let mut out = Vec::with_capacity((b.len() * 4).min(cap).min(64 << 20));
    let mut inp = b;
    loop {
        if out.len() == out.capacity() {
            if out.len() >= cap {
                return Err(Error::TooLarge);
            }
            // Doubling, but never past the cap (`reserve` alone may go beyond it).
            out.reserve_exact((out.len().max(4096)).min(cap - out.len()));
        }
        let (i0, o0) = (d.total_in(), d.total_out());
        let r = d.decompress_vec(inp, &mut out, flate2::FlushDecompress::None);
        let used = (d.total_in() - i0) as usize;
        inp = &inp[used.min(inp.len())..];
        match r {
            Ok(flate2::Status::StreamEnd) => break,
            Ok(_) if used == 0 && d.total_out() == o0 && out.len() < out.capacity() => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(out)
}

fn lzw(b: &[u8], early: bool, cap: usize) -> Result<Vec<u8>, Error> {
    let mut out = vec![];
    let mut table: Vec<(u16, u8, u16)> = Vec::with_capacity(4096); // (prefix, last byte, length)
    let reset = |t: &mut Vec<(u16, u8, u16)>| {
        t.clear();
        for i in 0..256u16 {
            t.push((u16::MAX, i as u8, 1));
        }
        t.push((0, 0, 0));
        t.push((0, 0, 0));
    };
    reset(&mut table);
    let (mut bits, mut acc, mut nacc) = (9u32, 0u32, 0u32);
    let mut prev: Option<u16> = None;
    let mut buf = vec![];
    let emit = |t: &[(u16, u8, u16)], mut c: u16, buf: &mut Vec<u8>| {
        buf.clear();
        let mut n = 0;
        while c != u16::MAX && n < 4097 {
            let e = t[c as usize];
            buf.push(e.1);
            c = e.0;
            n += 1;
        }
        buf.reverse();
    };
    for &byte in b {
        acc = acc << 8 | byte as u32;
        nacc += 8;
        while nacc >= bits {
            let code = ((acc >> (nacc - bits)) & ((1 << bits) - 1)) as u16;
            nacc -= bits;
            match code {
                256 => {
                    reset(&mut table);
                    bits = 9;
                    prev = None;
                    continue;
                }
                257 => return Ok(out),
                _ => {}
            }
            let Some(p) = prev else {
                if (code as usize) < table.len() && code < 256 {
                    out.push(code as u8);
                    prev = Some(code);
                }
                continue;
            };
            if (code as usize) < table.len() {
                emit(&table, code, &mut buf);
                if table.len() < 4096 {
                    let l = table[p as usize].2.saturating_add(1);
                    table.push((p, buf[0], l));
                }
            } else if code as usize == table.len() {
                emit(&table, p, &mut buf);
                let first = buf[0];
                buf.push(first);
                if table.len() < 4096 {
                    let l = table[p as usize].2.saturating_add(1);
                    table.push((p, first, l));
                }
            } else {
                return Ok(out);
            }
            out.extend_from_slice(&buf);
            if out.len() > cap {
                return Err(Error::TooLarge);
            }
            prev = Some(code);
            let n = table.len() + early as usize;
            bits = if n >= 2048 { 12 } else if n >= 1024 { 11 } else if n >= 512 { 10 } else { 9 };
        }
    }
    Ok(out)
}

fn ascii85(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len() * 4 / 5);
    let (mut group, mut n) = (0u64, 0);
    let mut i = 0;
    if b.starts_with(b"<~") {
        i = 2;
    }
    while i < b.len() {
        let c = b[i];
        i += 1;
        match c {
            b'~' => break,
            b'z' if n == 0 => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                group = group * 85 + (c - b'!') as u64;
                n += 1;
                if n == 5 {
                    out.extend_from_slice(&(group as u32).to_be_bytes());
                    group = 0;
                    n = 0;
                }
            }
            _ => {}
        }
    }
    if n > 1 {
        for _ in n..5 {
            group = group * 85 + 84;
        }
        out.extend_from_slice(&(group as u32).to_be_bytes()[..n - 1]);
    }
    out
}

fn ascii_hex(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len() / 2);
    let mut half: Option<u32> = None;
    for &c in b {
        if c == b'>' {
            break;
        }
        if let Some(d) = (c as char).to_digit(16) {
            match half.take() {
                Some(h) => out.push((h * 16 + d) as u8),
                None => half = Some(d),
            }
        }
    }
    if let Some(h) = half {
        out.push((h * 16) as u8);
    }
    out
}

fn run_length(b: &[u8], cap: usize) -> Result<Vec<u8>, Error> {
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let n = b[i] as usize;
        i += 1;
        match n {
            128 => break,
            0..=127 => {
                let e = (i + n + 1).min(b.len());
                out.extend_from_slice(&b[i..e]);
                i = e;
            }
            _ => {
                if let Some(&c) = b.get(i) {
                    out.resize(out.len() + 257 - n, c);
                }
                i += 1;
            }
        }
        if out.len() > cap {
            return Err(Error::TooLarge);
        }
    }
    Ok(out)
}

/// PNG (10 and up) and TIFF (2) predictors.
fn predict(v: Vec<u8>, p: Option<&Dict>, cap: usize) -> Result<Vec<u8>, Error> {
    let Some(p) = p else { return Ok(v) };
    let num = |k: &[u8], d: i64| p.get(k).and_then(|o| o.as_i64()).unwrap_or(d);
    let pred = num(b"Predictor", 1);
    if pred < 2 {
        return Ok(v);
    }
    let colors = num(b"Colors", 1).clamp(1, 32) as usize;
    let bpc = num(b"BitsPerComponent", 8).clamp(1, 16) as usize;
    let columns = num(b"Columns", 1).clamp(1, 1 << 24) as usize;
    let bpp = (colors * bpc).div_ceil(8).max(1);
    let row = (colors * bpc * columns).div_ceil(8);
    if row == 0 || row > cap {
        return Err(Error::TooLarge);
    }
    if pred == 2 {
        let mut v = v;
        if bpc == 8 {
            for r in v.chunks_mut(row) {
                for i in bpp..r.len() {
                    r[i] = r[i].wrapping_add(r[i - bpp]);
                }
            }
        }
        return Ok(v);
    }
    let mut out = Vec::with_capacity(v.len());
    let mut prev = vec![0u8; row];
    for chunk in v.chunks(row + 1) {
        let (&t, data) = match chunk.split_first() {
            Some(x) => x,
            None => break,
        };
        let mut cur = data.to_vec();
        cur.resize(row, 0);
        for i in 0..row {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            cur[i] = cur[i].wrapping_add(match t {
                1 => a,
                2 => b,
                3 => ((a as u16 + b as u16) / 2) as u8,
                4 => {
                    let pa = (b as i16 - c as i16).abs();
                    let pb = (a as i16 - c as i16).abs();
                    let pc = (a as i16 + b as i16 - 2 * c as i16).abs();
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => 0,
            });
        }
        out.extend_from_slice(&cur);
        prev = cur;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::parse;
    use std::io::Write;

    fn dict(s: &str) -> Dict {
        parse(s.as_bytes()).unwrap().as_dict().unwrap().clone()
    }
    fn zlib(b: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        e.write_all(b).unwrap();
        e.finish().unwrap()
    }

    #[test]
    fn each_filter() {
        let d = |s| decode(s, &dict("<</Filter/ASCIIHexDecode>>"), MAX_OUTPUT).unwrap().0;
        assert_eq!(d(b"48 65 6C6c 6f7>"), b"Hellop");
        let a = decode(b"<~87cURD]i,\"Ebo80~>", &dict("<</Filter/A85>>"), MAX_OUTPUT).unwrap().0;
        assert_eq!(a, b"Hello World!");
        let r = decode(&[2, b'a', b'b', b'c', 254, b'x', 128], &dict("<</Filter/RunLengthDecode>>"), MAX_OUTPUT).unwrap().0;
        assert_eq!(r, b"abcxxx");
        // LZW example of the specification.
        let l = decode(&[0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01], &dict("<</Filter/LZWDecode>>"), MAX_OUTPUT).unwrap().0;
        assert_eq!(l, [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
        // Two filters, Flate with the PNG Up predictor.
        let rows = [2u8, 1, 2, 3, 2, 1, 1, 1];
        let hex: String = zlib(&rows).iter().map(|b| format!("{b:02x}")).collect();
        let f = decode(hex.as_bytes(), &dict("<</Filter[/AHx/FlateDecode]/DecodeParms[null<</Predictor 12/Columns 3>>]>>"), MAX_OUTPUT).unwrap().0;
        assert_eq!(f, [1, 2, 3, 2, 3, 4]);
        // An image codec stops the chain.
        let (j, c) = decode(b"\xff\xd8", &dict("<</Filter/DCTDecode>>"), MAX_OUTPUT).unwrap();
        assert_eq!((&j[..], c), (&b"\xff\xd8"[..], Codec::Dct));
        assert!(decode(b"", &dict("<</Filter/Nope>>"), MAX_OUTPUT).is_err());
    }

    #[test]
    fn bombs_and_damage() {
        let big = zlib(&vec![0u8; 50 << 20]);
        assert_eq!(decode(&big, &dict("<</Filter/FlateDecode>>"), 8 << 20), Err(Error::TooLarge));
        // Truncated: what came out is kept.
        let z = zlib(&b"0123456789".repeat(100));
        let t = decode(&z[..z.len() / 2], &dict("<</Filter/FlateDecode>>"), MAX_OUTPUT).unwrap().0;
        assert!(!t.is_empty() && b"0123456789".repeat(100).starts_with(&t));
        for b in [&b""[..], b"\x00", b"\xff\xff\xff\xff", b"x\x9c\xff"] {
            for f in ["Fl", "LZW", "A85", "AHx", "RL"] {
                let _ = decode(b, &dict(&format!("<</Filter/{f}/DecodeParms<</Predictor 15/Columns 100000000/Colors 32/BitsPerComponent 16>>>>")), MAX_OUTPUT);
            }
        }
        let rl = [129u8, 1].repeat(100_000);
        assert_eq!(decode(&rl, &dict("<</Filter/RL>>"), 1 << 20).map(|x| x.0.len()), Err(Error::TooLarge));
    }
}
