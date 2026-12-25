//! Mutators: plain bytes, XML text, ZIP packages (re-zipped with mutated parts), the records
//! of the legacy binaries, and compound files (see `cfb`).
use crate::rng::Rng;
use std::io::{Cursor, Read, Write};

/// Inputs never grow beyond this.
pub const MAX_INPUT: usize = 4 << 20;
/// Entries read from a ZIP to mutate it.
const MAX_ENTRIES: usize = 400;
const MAX_ENTRY: u64 = 8 << 20;

pub const INTERESTING_32: &[u32] = &[0, 1, 2, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFF, 0x1_0000, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFE, 0xFFFF_FFFF];

/// Extreme attribute values and numbers.
pub const EXTREMES: &[&str] = &[
    "-1",
    "0",
    "1",
    "-0",
    "4294967295",
    "4294967296",
    "2147483647",
    "-2147483648",
    "18446744073709551615",
    "99999999999999999999999",
    "-99999999999999999999999",
    "1e308",
    "-1e308",
    "1e-308",
    "1e309",
    "NaN",
    "nan",
    "inf",
    "-inf",
    "Infinity",
    "0.0000001",
    "65535",
    "32768",
    "-32769",
    "",
    " ",
    "%",
    "-",
    ".",
    "e",
    "1,5",
    "0x10",
    "&amp;",
    "&#0;",
    "&#xFFFF;",
    "\u{0}",
    "\u{FEFF}",
    "ñ€😀",
];

pub fn interesting(r: &mut Rng) -> u32 {
    *r.pick(INTERESTING_32)
}

/// One random change to raw bytes. `other` is another input to splice from.
pub fn bytes(r: &mut Rng, b: &mut Vec<u8>, other: &[u8]) {
    if b.is_empty() {
        b.push(r.next() as u8);
        return;
    }
    let n = b.len();
    match r.below(11) {
        0 => {
            let i = r.below(n);
            b[i] ^= 1 << r.below(8);
        }
        1 => {
            let i = r.below(n);
            b[i] = r.next() as u8;
        }
        2 => {
            let i = r.below(n);
            b[i] = *r.pick(&[0u8, 1, 0x7F, 0x80, 0xFF, b'<', b'>', b'"', b'&', b'/', b'-', b'9']);
        }
        3 | 4 => {
            // A little-endian integer at any offset.
            let v = interesting(r).wrapping_add(if r.one_in(3) { r.below(3) as u32 } else { 0 });
            let w = *r.pick(&[1usize, 2, 4, 8]);
            let i = r.below(n);
            let bytes = (v as u64 | if w == 8 && v >= 0x8000_0000 { 0xFFFF_FFFF_0000_0000 } else { 0 }).to_le_bytes();
            for k in 0..w {
                if let Some(x) = b.get_mut(i + k) {
                    *x = bytes[k];
                }
            }
        }
        5 => {
            let i = r.below(n + 1);
            let k = r.len(64);
            let ins: Vec<u8> = (0..k).map(|_| r.next() as u8).collect();
            insert(b, i, &ins);
        }
        6 => {
            let i = r.below(n);
            let k = r.len(n - i);
            b.drain(i..i + k);
        }
        7 => {
            // Repeat a block.
            let i = r.below(n);
            let k = r.len((n - i).min(4096));
            let block = b[i..i + k].to_vec();
            let at = r.below(b.len() + 1);
            for _ in 0..r.len(8).max(1) {
                insert(b, at, &block);
            }
        }
        8 if !other.is_empty() => {
            // Splice a piece of another input.
            let i = r.below(other.len());
            let k = r.len((other.len() - i).min(8192));
            let at = r.below(n + 1);
            if r.one_in(2) {
                let end = (at + k).min(n);
                b.splice(at..end, other[i..i + k].iter().copied());
            } else {
                insert(b, at, &other[i..i + k]);
            }
        }
        9 => {
            let i = r.below(n + 1);
            b.truncate(i);
        }
        _ => {
            // Swap two bytes.
            let (i, j) = (r.below(n), r.below(n));
            b.swap(i, j);
        }
    }
    b.truncate(MAX_INPUT);
}

fn insert(b: &mut Vec<u8>, at: usize, what: &[u8]) {
    if b.len() + what.len() > MAX_INPUT {
        return;
    }
    let at = at.min(b.len());
    b.splice(at..at, what.iter().copied());
}

/// Byte ranges of attribute values (`="…"` or `='…'`), at most `max`.
fn attr_values(b: &[u8], max: usize) -> Vec<(usize, usize)> {
    let mut o = vec![];
    let mut i = 0;
    while i + 1 < b.len() && o.len() < max {
        if b[i] == b'=' && (b[i + 1] == b'"' || b[i + 1] == b'\'') {
            let q = b[i + 1];
            let s = i + 2;
            let Some(e) = b[s.min(b.len())..].iter().position(|&c| c == q) else { break };
            o.push((s, s + e));
            i = s + e + 1;
        } else {
            i += 1;
        }
    }
    o
}

/// Start positions of start tags (`<name`, not `</`, `<?` or `<!`), at most `max`.
fn start_tags(b: &[u8], max: usize) -> Vec<usize> {
    let mut o = vec![];
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == b'<' && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'_') {
            o.push(i);
            if o.len() >= max {
                break;
            }
        }
    }
    o
}

/// End of the tag that starts at `i` (one past its `>`).
fn tag_end(b: &[u8], i: usize) -> Option<usize> {
    let mut q = 0u8;
    for (k, &c) in b[i..].iter().enumerate() {
        match c {
            b'"' | b'\'' if q == 0 => q = c,
            c if c == q => q = 0,
            b'>' if q == 0 => return Some(i + k + 1),
            _ => {}
        }
    }
    None
}

/// The whole element that starts at `i`, with its name: `(start, end of start tag, end)`.
fn element(b: &[u8], i: usize) -> Option<(usize, usize, usize, Vec<u8>)> {
    let te = tag_end(b, i)?;
    let name: Vec<u8> = b[i + 1..te].iter().copied().take_while(|c| !c.is_ascii_whitespace() && *c != b'/' && *c != b'>').collect();
    if b[te - 2] == b'/' {
        return Some((i, te, te, name));
    }
    let mut depth = 1usize;
    let mut k = te;
    let mut steps = 0;
    while k < b.len() && steps < 200_000 {
        steps += 1;
        let Some(p) = b[k..].iter().position(|&c| c == b'<') else { return None };
        let s = k + p;
        let e = tag_end(b, s)?;
        let inner = &b[s + 1..e - 1];
        if inner.first() == Some(&b'/') {
            depth -= 1;
            if depth == 0 {
                return Some((i, te, e, name));
            }
        } else if inner.first().is_some_and(|c| *c != b'?' && *c != b'!') && inner.last() != Some(&b'/') {
            depth += 1;
        }
        k = e;
    }
    None
}

fn extreme_value(r: &mut Rng, old: &[u8], dict: &[&str]) -> Vec<u8> {
    match r.below(8) {
        0 | 1 | 2 => r.pick(EXTREMES).as_bytes().to_vec(),
        3 if !dict.is_empty() => r.pick(dict).as_bytes().to_vec(),
        4 => {
            // A huge value: long strings, long numbers, long lists.
            let unit: &[u8] = r.pick(&[b"A".as_slice(), b"9", b"1 ", b"M0 0L1 1", b"x,", b"&amp;", b"\xC3\xB1", b"1e9 "]);
            let n = *r.pick(&[1000usize, 10_000, 100_000, 1_000_000]) / unit.len();
            unit.repeat(n)
        }
        5 => {
            // The old value, numbers in it scaled or negated.
            let s = String::from_utf8_lossy(old);
            let f = *r.pick(&["-", "1000000", "99999", "0.", "-0.000"]);
            let mut o = String::new();
            let mut prev_digit = false;
            for c in s.chars() {
                if c.is_ascii_digit() && !prev_digit {
                    o.push_str(f);
                }
                prev_digit = c.is_ascii_digit();
                o.push(c);
            }
            o.into_bytes()
        }
        6 => {
            let mut v = old.to_vec();
            bytes(r, &mut v, &[]);
            v
        }
        _ => old.repeat(r.len(16).max(2)),
    }
}

/// One structure-aware change to XML text: attribute values, elements dropped, duplicated,
/// nested deeply or moved, tokens inserted, the text cut. Works on bytes: broken encodings are
/// fine. `dict` adds values that the format knows.
pub fn xml(r: &mut Rng, b: &mut Vec<u8>, dict: &[&str]) {
    match r.below(10) {
        0..=3 => {
            let v = attr_values(b, 50_000);
            if v.is_empty() {
                return bytes(r, b, &[]);
            }
            let (s, e) = *r.pick(&v);
            let new = extreme_value(r, &b[s..e], dict);
            if b.len() - (e - s) + new.len() <= MAX_INPUT {
                b.splice(s..e, new);
            }
        }
        4..=7 => {
            let tags = start_tags(b, 50_000);
            if tags.is_empty() {
                return bytes(r, b, &[]);
            }
            let i = *r.pick(&tags);
            let Some((s, te, e, name)) = element(b, i) else {
                b.truncate(i + r.below(b.len() - i + 1));
                return;
            };
            match r.below(5) {
                0 => {
                    b.drain(s..e);
                }
                1 => {
                    let el = b[s..e].to_vec();
                    let n = *r.pick(&[1usize, 2, 10, 100, 1000]);
                    for _ in 0..n {
                        insert(b, e, &el);
                    }
                }
                2 => {
                    // The element inside itself, many times: deep nesting.
                    let depth = *r.pick(&[2usize, 50, 255, 257, 1000, 5000, 50_000]);
                    let open = b[s..te].to_vec();
                    let open = if open.ends_with(b"/>") { [&open[..open.len() - 2], b">"].concat() } else { open };
                    let close = [b"</".as_slice(), &name, b">"].concat();
                    if b.len() + depth * (open.len() + close.len()) <= MAX_INPUT {
                        let inner = b[s..e].to_vec();
                        let mut w = open.repeat(depth);
                        w.extend_from_slice(&inner);
                        w.extend_from_slice(&close.repeat(depth));
                        b.splice(s..e, w);
                    }
                }
                3 => {
                    // Copied somewhere else (another parent, before the root...).
                    let el = b[s..e].to_vec();
                    let at = *r.pick(&tags);
                    insert(b, at, &el);
                }
                _ => {
                    // Only the start tag, the end tag lost.
                    if te < e {
                        let close_len = name.len() + 3;
                        b.drain(e.saturating_sub(close_len).max(te)..e);
                    }
                }
            }
        }
        8 => {
            // A token where a tag starts.
            let tags = start_tags(b, 50_000);
            let at = if tags.is_empty() { r.below(b.len() + 1) } else { *r.pick(&tags) };
            let tok: &str = if !dict.is_empty() && r.one_in(2) {
                r.pick(dict)
            } else {
                r.pick(&["<!DOCTYPE x [<!ENTITY a \"aaaa\">]>", "<![CDATA[", "]]>", "&lt;", "&unknown;", "<?xml version=\"1.0\"?>", "</", "<a:", "xmlns=\"\"", "\u{FFFF}", "<x/>"])
            };
            insert(b, at, tok.as_bytes());
        }
        _ => {
            let i = r.below(b.len() + 1);
            b.truncate(i);
        }
    }
}

/// Whether a ZIP entry holds XML text.
fn is_xml(name: &str, b: &[u8]) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels") || name.ends_with(".svg") || b.trim_ascii_start().starts_with(b"<")
}

/// The entries of a ZIP, in order, or `None` if it does not read.
pub fn unzip(b: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).ok()?;
    let mut o = vec![];
    for i in 0..z.len().min(MAX_ENTRIES) {
        let Ok(f) = z.by_index(i) else { continue };
        if f.is_dir() {
            continue;
        }
        let name = f.name().unwrap_or_default().to_string();
        let mut v = vec![];
        if f.take(MAX_ENTRY).read_to_end(&mut v).is_err() {
            continue;
        }
        o.push((name, v));
    }
    Some(o)
}

/// A ZIP with those entries; `mimetype` stored, like ODF wants, when it comes first.
pub fn rezip(entries: &[(String, Vec<u8>)], deflate: bool) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1));
    for (n, b) in entries {
        let o = if n == "mimetype" || !deflate { stored } else { deflated };
        if w.start_file(n.as_str(), o).is_err() || w.write_all(b).is_err() {
            continue;
        }
    }
    w.finish().map(|c| c.into_inner()).unwrap_or_default()
}

/// Writes another size (packed or not) or checksum in one entry of the central directory: what a
/// file declares about its parts is not what they hold.
pub fn zip_sizes(r: &mut Rng, b: &mut [u8]) {
    let entries: Vec<usize> = b.windows(4).enumerate().filter(|x| x.1 == b"PK\x01\x02" && x.0 + 46 <= b.len()).map(|x| x.0).collect();
    if entries.is_empty() {
        return;
    }
    let at = *r.pick(&entries) + *r.pick(&[24usize, 24, 24, 20, 16]);
    if r.one_in(2) {
        // Only its highest byte: up to 4 GB.
        b[at + 3] = r.next() as u8;
    } else {
        let v = *r.pick(&[0u32, 1, 0xFFFF, 0x3F_FFFF, 0x0FFF_FFFF, 0x1FFF_FFFF, 0x2000_0000, 0x7FFF_FFFF, 0xFFFF_FFFE, 0xFFFF_FFFF]);
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// One change to a ZIP package: a part mutated (as XML when it is), dropped, swapped,
/// truncated or renamed, and the whole re-zipped. Falls back to bytes if it does not unzip.
pub fn zip_package(r: &mut Rng, b: &mut Vec<u8>, other: &[u8], dict: &[&str]) {
    let Some(mut e) = unzip(b).filter(|e| !e.is_empty()) else {
        return bytes(r, b, other);
    };
    match r.below(12) {
        0..=7 => {
            // Mostly the parts with content, not the mimetype or content types.
            let xmls: Vec<usize> = (0..e.len()).filter(|&i| is_xml(&e[i].0, &e[i].1) || e[i].0.ends_with(".bin")).collect();
            let i = if !xmls.is_empty() && !r.one_in(5) { *r.pick(&xmls) } else { r.below(e.len()) };
            for _ in 0..r.len(4).max(1) {
                if is_xml(&e[i].0, &e[i].1) && !r.one_in(6) {
                    xml(r, &mut e[i].1, dict);
                } else {
                    bytes(r, &mut e[i].1, other);
                }
            }
        }
        8 => {
            let i = r.below(e.len());
            e.remove(i);
        }
        9 => {
            let (i, j) = (r.below(e.len()), r.below(e.len()));
            let t = e[i].1.clone();
            e[i].1 = e[j].1.clone();
            e[j].1 = t;
        }
        10 => {
            let i = r.below(e.len());
            let n = r.below(e[i].1.len() + 1);
            e[i].1.truncate(n);
        }
        _ => {
            // An entry under another name, or a path that tries to leave the package.
            let i = r.below(e.len());
            let name = r.pick(&["../../x.xml", "/abs.xml", "a//b.xml", "word/../word/document.xml", "x\\y.xml", "ñ.xml", ""]).to_string();
            let v = e[i].1.clone();
            e.push((name, v));
        }
    }
    let out = rezip(&e, !r.one_in(4));
    *b = out;
    if r.one_in(12) {
        zip_sizes(r, b);
    }
    if r.one_in(20) {
        bytes(r, b, other);
    }
    b.truncate(MAX_INPUT);
}

/// What copied shapes start with (`presentation::edit::transfer`).
pub const CLIPPED: &[u8] = b"RUSTYOFFICE-SHAPES\x01";

/// One change inside a record of copied shapes (`kind u8, size u32, body`), with its sizes put
/// right: the shapes, the XML of a chart, its workbook or the picture they carry.
pub fn clipped(r: &mut Rng, b: &mut Vec<u8>, other: &[u8], dict: &[&str]) {
    let mut v: Vec<(u8, Vec<u8>)> = vec![];
    let mut rest = b.strip_prefix(CLIPPED).unwrap_or_default();
    while let Some(n) = rest.get(1..5).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize) {
        let Some(body) = rest.get(5..5usize.saturating_add(n)) else { break };
        v.push((rest[0], body.to_vec()));
        rest = &rest[5 + n..];
    }
    if v.is_empty() || v.len() > MAX_ENTRIES {
        return bytes(r, b, other);
    }
    let i = r.below(v.len());
    let (kind, body) = &mut v[i];
    // A chart: the id of its relationship ended in 0, the size of its XML, the XML and the workbook.
    let at = body.iter().position(|c| *c == 0).unwrap_or(body.len());
    let size = body.get(at + 1..at + 5).map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize);
    match size.and_then(|n| Some((at + 5, (at + 5).checked_add(n).filter(|e| *e <= body.len())?))) {
        Some((s, e)) if *kind == 6 => {
            let (mut x, mut book) = (body[s..e].to_vec(), body[e..].to_vec());
            if r.below(3) > 0 {
                (0..r.len(4).max(1)).for_each(|_| xml(r, &mut x, dict));
            } else {
                zip_package(r, &mut book, other, dict);
            }
            body.truncate(at + 1);
            body.extend((x.len() as u32).to_le_bytes());
            body.extend(x);
            body.extend(book);
        }
        _ if is_xml("", body) => xml(r, body, dict),
        _ => bytes(r, body, other),
    }
    if r.one_in(12) {
        // One less, twice, or in another order.
        let j = r.below(v.len());
        let x = v.remove(i);
        match r.below(3) {
            0 => {}
            1 => v.extend([x.clone(), x]),
            _ => v.insert(j, x),
        }
    }
    let mut o = CLIPPED.to_vec();
    for (k, body) in v {
        o.push(k);
        o.extend((body.len() as u32).to_le_bytes());
        o.extend(body);
    }
    *b = o;
    b.truncate(MAX_INPUT);
}

/// Offsets of BIFF records (`type u16, size u16`) in a workbook stream.
fn biff_records(b: &[u8]) -> Vec<usize> {
    let mut o = vec![];
    let mut i = 0;
    while i + 4 <= b.len() && o.len() < 200_000 {
        o.push(i);
        i += 4 + u16::from_le_bytes([b[i + 2], b[i + 3]]) as usize;
    }
    o
}

/// Offsets of PowerPoint records (`verInst u16, type u16, size u32`), containers walked into.
fn ppt_records(b: &[u8]) -> Vec<usize> {
    let mut o = vec![];
    let mut i = 0;
    while i + 8 <= b.len() && o.len() < 200_000 {
        o.push(i);
        let container = b[i] & 0x0F == 0x0F;
        let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        i += 8 + if container { 0 } else { len };
    }
    o
}

/// One change to a stream made of records: a size, a type or the data of one record, or a
/// record dropped or repeated.
fn records(r: &mut Rng, b: &mut Vec<u8>, ppt: bool) {
    let recs = if ppt { ppt_records(b) } else { biff_records(b) };
    if recs.is_empty() {
        return bytes(r, b, &[]);
    }
    let i = *r.pick(&recs);
    let (hdr, len) = if ppt { (8, u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize) } else { (4, u16::from_le_bytes([b[i + 2], b[i + 3]]) as usize) };
    let end = (i + hdr + len).min(b.len());
    match r.below(6) {
        0 => {
            if ppt {
                let v = interesting(r);
                b[i + 4..i + 8].copy_from_slice(&v.to_le_bytes());
            } else {
                let v = interesting(r) as u16;
                b[i + 2..i + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        1 => {
            // Another record's type (and instance, for PowerPoint).
            let j = *r.pick(&recs);
            let (a, z) = if ppt { (0, 4) } else { (0, 2) };
            let t = b[j + a..j + z].to_vec();
            b[i + a..i + z].copy_from_slice(&t);
        }
        2 | 3 => {
            // Data: an integer at an aligned offset, where the fields are.
            if end > i + hdr {
                let k = i + hdr + 2 * r.below((end - i - hdr).div_ceil(2));
                let v = interesting(r);
                let w = *r.pick(&[1usize, 2, 4]);
                for (n, x) in v.to_le_bytes().iter().take(w).enumerate() {
                    if let Some(c) = b.get_mut(k + n) {
                        *c = *x;
                    }
                }
            }
        }
        4 => {
            b.drain(i..end);
        }
        _ => {
            let rec = b[i..end].to_vec();
            for _ in 0..*r.pick(&[1usize, 2, 50]) {
                insert(b, end, &rec);
            }
        }
    }
}

/// Word: the FIB is a table of offsets and sizes into the table stream; the piece table and
/// the property tables are found through it.
fn word(r: &mut Rng, b: &mut [u8]) {
    if b.len() < 4 {
        return;
    }
    let lim = b.len().min(0x600);
    let i = 4 * r.below(lim / 4);
    let v = match r.below(4) {
        0 => interesting(r),
        1 => (b.len() as u32).wrapping_add(r.below(9) as u32).wrapping_sub(4),
        _ => u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]).wrapping_add(*r.pick(&[1u32, 2, 4, 0xFFFF_FFFF, 0xFFFF_FFFC, 0x100, 0x1000])),
    };
    b[i..i + 4].copy_from_slice(&v.to_le_bytes());
}

/// One change to a compound file: one of its root streams mutated by kind and the file
/// written again, or the container itself broken.
pub fn compound(r: &mut Rng, b: &mut Vec<u8>, other: &[u8], dict: &[&str]) {
    if r.one_in(4) {
        return crate::cfb::mutate_raw(r, b);
    }
    let Some(mut s) = crate::cfb::streams(b).filter(|s| !s.is_empty()) else {
        return bytes(r, b, other);
    };
    match r.below(10) {
        0 => {
            let i = r.below(s.len());
            s.remove(i);
        }
        _ => {
            let i = r.below(s.len());
            let (name, v) = &mut s[i];
            for _ in 0..r.len(4).max(1) {
                match name.as_str() {
                    "Workbook" | "Book" if !r.one_in(5) => records(r, v, false),
                    "PowerPoint Document" | "Current User" if !r.one_in(5) => records(r, v, true),
                    "WordDocument" | "1Table" | "0Table" if r.one_in(2) => word(r, v),
                    "EncryptionInfo" if v.len() > 8 && !r.one_in(4) => {
                        // Agile: version, flags, then an XML descriptor.
                        let mut x = v[8..].to_vec();
                        if x.trim_ascii_start().starts_with(b"<") {
                            xml(r, &mut x, dict);
                        } else {
                            bytes(r, &mut x, &[]);
                        }
                        v.truncate(8);
                        v.extend_from_slice(&x);
                    }
                    _ => bytes(r, v, other),
                }
            }
        }
    }
    *b = crate::cfb::write(&s);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xml_mutations_stay_bounded() {
        let mut r = Rng::new(3);
        let base = br#"<?xml version="1.0"?><a x="1" y='2'><b z="3"/><c>t<d/></c></a>"#.to_vec();
        for _ in 0..2000 {
            let mut b = base.clone();
            for _ in 0..4 {
                xml(&mut r, &mut b, &["q"]);
            }
            assert!(b.len() <= MAX_INPUT);
        }
        assert_eq!(element(&base, 21).map(|e| (e.0, e.2)), Some((21, base.len())));
    }
    #[test]
    fn a_group_with_a_chart_is_among_the_seeds() {
        let v = crate::seeds::clipboard();
        let v = &v[v.len() - 2..];
        assert!(presentation::edit::SheetShape::read(&v[0]).is_some_and(|s| s.charts.len() == 1));
        for b in v {
            let q = presentation::edit::Editor::clip_as_drawing(b).unwrap();
            assert_eq!(odf::slides::to_writer::for_writer(&q, 5_000_000, 5_000_000).unwrap().charts.len(), 1);
            assert!(crate::targets::Runner::default().run(crate::targets::Target::Clipboard, b));
        }
    }
    #[test]
    fn copied_charts_stay_readable() {
        let seed = crate::seeds::clipboard().swap_remove(0);
        let mut r = Rng::new(7);
        let (mut read, mut changed) = (0, 0);
        for _ in 0..200 {
            let mut b = seed.clone();
            clipped(&mut r, &mut b, &[], &["c:pt"]);
            changed += (b != seed) as usize;
            read += presentation::edit::ClippedChart::read(&b).is_some() as usize;
        }
        assert!(changed > 150 && read > 100, "{changed} changed, {read} read");
    }
    #[test]
    fn zip_round_trip() {
        let e = vec![("mimetype".to_string(), b"x".to_vec()), ("a.xml".into(), b"<a b=\"1\"/>".to_vec())];
        let z = rezip(&e, true);
        assert_eq!(unzip(&z).unwrap(), e);
        let mut r = Rng::new(5);
        for _ in 0..200 {
            let mut b = z.clone();
            zip_package(&mut r, &mut b, &[], &[]);
        }
    }
}
