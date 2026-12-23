//! TrueType and OpenType files: the table directory, glyph outlines (`glyf`), character maps
//! and advances. Instructions are never read.
use crate::outline::{Outline, Point, MAX_POINTS};
use std::ops::Range;

/// Deepest nesting of composite glyphs, and most pieces of one.
const MAX_DEPTH: usize = 6;
const MAX_PIECES: usize = 256;
/// Most characters looked at in all the character maps of a font, and the work each is.
const MAX_CHARS: usize = 1 << 18;
const CHAR_WORK: usize = 8;
/// Entries looked at in the ligatures of a font.
const MAX_LOOKS: usize = 65_536;
/// The tables read. The others are not even listed.
const TABLES: [&[u8; 4]; 9] = [b"head", b"hhea", b"hmtx", b"maxp", b"loca", b"glyf", b"cmap", b"GSUB", b"CFF "];

pub(crate) fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    b.get(i..i.checked_add(2)?).map(|x| u16::from_be_bytes([x[0], x[1]]))
}
pub(crate) fn i16_at(b: &[u8], i: usize) -> Option<i16> {
    u16_at(b, i).map(|x| x as i16)
}
pub(crate) fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i.checked_add(4)?).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}

/// The tables of an sfnt file.
#[derive(Debug)]
pub struct Tables {
    pub data: Vec<u8>,
    list: Vec<([u8; 4], Range<usize>)>,
}
impl Tables {
    pub fn parse(data: Vec<u8>) -> Option<Tables> {
        let mut at = 0;
        if data.starts_with(b"ttcf") {
            at = u32_at(&data, 12)? as usize;
        }
        let kind = data.get(at..at.checked_add(4)?)?;
        if !matches!(kind, [0, 1, 0, 0] | b"true" | b"OTTO" | b"typ1") {
            return None;
        }
        let n = u16_at(&data, at + 4)?.min(128) as usize;
        let mut list = vec![];
        for k in 0..n {
            let e = at + 12 + 16 * k;
            let (Some(tag), Some(from), Some(len)) = (data.get(e..e + 4), u32_at(&data, e + 8), u32_at(&data, e + 12)) else { break };
            let from = from as usize;
            // A table cut short is read as far as it goes.
            let to = from.saturating_add(len as usize).min(data.len());
            if from < to && TABLES.iter().any(|t| *t == tag) && !list.iter().any(|t: &([u8; 4], _)| t.0 == *tag) {
                list.push(([tag[0], tag[1], tag[2], tag[3]], from..to));
            }
        }
        Some(Tables { data, list })
    }
    pub fn get(&self, tag: &[u8; 4]) -> Option<&[u8]> {
        self.list.iter().find(|t| t.0 == *tag).map(|t| &self.data[t.1.clone()])
    }
    pub fn units(&self) -> Option<u16> {
        u16_at(self.get(b"head")?, 18).filter(|u| (16..=16384).contains(u))
    }
    /// Advance of a glyph, in ems.
    pub fn advance(&self, g: u16) -> Option<f32> {
        let n = u16_at(self.get(b"hhea")?, 34)?.max(1);
        Some(u16_at(self.get(b"hmtx")?, 4 * g.min(n - 1) as usize)? as f32 / self.units()? as f32)
    }
    /// Ascent, descent and gap between lines, in ems.
    pub fn lines(&self) -> Option<(f32, f32, f32)> {
        let (h, em) = (self.get(b"hhea")?, self.units()? as f32);
        let v = |i: usize| i16_at(h, i).map(|x| x as f32 / em);
        Some((v(4)?.clamp(0.1, 4.), (-v(6)?).clamp(0., 4.), v(8)?.clamp(0., 2.)))
    }
    /// Whether the font says it is bold, and italic.
    pub fn style(&self) -> (bool, bool) {
        let s = self.get(b"head").and_then(|h| u16_at(h, 44)).unwrap_or(0);
        (s & 1 != 0, s & 2 != 0)
    }
    /// The character maps.
    fn maps(&self, work: &mut usize) -> Maps {
        self.get(b"cmap").and_then(|b| maps(b, work)).unwrap_or_default()
    }
    /// The characters of the font, sorted, for a file read only for its tables.
    pub fn chars(&self, work: &mut usize) -> Vec<(u32, u16)> {
        self.maps(work).unicode
    }
}

/// Character (or code) and glyph, sorted.
type Map = Vec<(u32, u16)>;

#[derive(Debug, Default)]
struct Maps {
    unicode: Map,
    symbol: Map,
    mac: Map,
}

#[derive(Debug)]
pub struct TrueType {
    pub t: Tables,
    pub units: u16,
    count: usize,
    long: bool,
    maps: Maps,
}

impl TrueType {
    pub fn new(t: Tables, work: &mut usize) -> Option<TrueType> {
        let head = t.get(b"head")?;
        let long = u16_at(head, 50)? != 0;
        let units = t.units()?;
        let size = if long { 4 } else { 2 };
        let count = (t.get(b"loca")?.len() / size).checked_sub(1)?.min(u16_at(t.get(b"maxp")?, 4)? as usize);
        t.get(b"glyf")?;
        if count == 0 {
            return None;
        }
        let maps = t.maps(work);
        Some(TrueType { t, units, count, long, maps })
    }
    pub fn count(&self) -> usize {
        self.count
    }

    fn glyph(&self, g: usize) -> Option<&[u8]> {
        if g >= self.count {
            return None;
        }
        let loca = self.t.get(b"loca")?;
        let at = |k: usize| if self.long { u32_at(loca, 4 * k).map(|x| x as usize) } else { u16_at(loca, 2 * k).map(|x| x as usize * 2) };
        let (a, b) = (at(g)?, at(g + 1)?);
        let glyf = self.t.get(b"glyf")?;
        if a >= b {
            return Some(&[]);
        }
        glyf.get(a..b.min(glyf.len()))
    }

    pub fn outline(&self, g: u16, work: &mut usize) -> Option<Outline> {
        let mut o = Outline::default();
        let mut pieces = 0;
        self.add(g as usize, [1., 0., 0., 1., 0., 0.], 0, &mut pieces, &mut o, work)?;
        Some(o)
    }

    fn add(&self, g: usize, m: [f32; 6], depth: usize, pieces: &mut usize, o: &mut Outline, work: &mut usize) -> Option<()> {
        let b = self.glyph(g)?;
        *pieces += 1;
        *work = work.checked_sub(8)?;
        if depth > MAX_DEPTH || *pieces > MAX_PIECES {
            return None;
        }
        if b.is_empty() {
            return Some(());
        }
        let n = i16_at(b, 0)?;
        if n >= 0 {
            return simple(b, n as usize, m, o, work);
        }
        let mut i = 10;
        loop {
            let (flags, part) = (u16_at(b, i)?, u16_at(b, i + 2)? as usize);
            i += 4;
            let (dx, dy) = if flags & 1 != 0 {
                i += 4;
                (i16_at(b, i - 4)? as f32, i16_at(b, i - 2)? as f32)
            } else {
                i += 2;
                let p = b.get(i - 2..i)?;
                (p[0] as i8 as f32, p[1] as i8 as f32)
            };
            // Without "arguments are offsets" they match points: placed where it is.
            let (dx, dy) = if flags & 2 != 0 { (dx, dy) } else { (0., 0.) };
            let mut f = || {
                i += 2;
                i16_at(b, i - 2).map(|v| v as f32 / 16384.)
            };
            let s = if flags & 8 != 0 {
                let k = f()?;
                [k, 0., 0., k]
            } else if flags & 0x40 != 0 {
                [f()?, 0., 0., f()?]
            } else if flags & 0x80 != 0 {
                [f()?, f()?, f()?, f()?]
            } else {
                [1., 0., 0., 1.]
            };
            // The piece's own map, then the one of the glyph it is in.
            let q = [
                s[0] * m[0] + s[1] * m[2],
                s[0] * m[1] + s[1] * m[3],
                s[2] * m[0] + s[3] * m[2],
                s[2] * m[1] + s[3] * m[3],
                dx * m[0] + dy * m[2] + m[4],
                dx * m[1] + dy * m[3] + m[5],
            ];
            self.add(part, q, depth + 1, pieces, o, work)?;
            if flags & 0x20 == 0 {
                return Some(());
            }
        }
    }

    pub fn by_char(&self, c: u32) -> Option<u16> {
        look(&self.maps.unicode, c)
    }
    /// By the map of symbol fonts, whose codes are often at U+F000.
    pub fn by_symbol(&self, c: u8) -> Option<u16> {
        let m = &self.maps.symbol;
        [0xF000, 0, 0xF100, 0xF200].iter().find_map(|k| look(m, k + c as u32))
    }
    /// By the Macintosh map, by code.
    pub fn by_mac(&self, c: u8) -> Option<u16> {
        look(&self.maps.mac, c as u32)
    }
    pub fn chars(&self) -> &[(u32, u16)] {
        &self.maps.unicode
    }
}

fn look(m: &Map, c: u32) -> Option<u16> {
    m.binary_search_by_key(&c, |x| x.0).ok().map(|i| m[i].1)
}

fn simple(b: &[u8], n: usize, m: [f32; 6], o: &mut Outline, work: &mut usize) -> Option<()> {
    if n == 0 {
        return Some(());
    }
    *work = work.checked_sub(n)?;
    let ends: Vec<usize> = (0..n).map(|k| u16_at(b, 10 + 2 * k).map(|x| x as usize)).collect::<Option<_>>()?;
    let points = ends[n - 1] + 1;
    if ends.windows(2).any(|w| w[0] >= w[1]) || o.points() + points > MAX_POINTS {
        return None;
    }
    *work = work.checked_sub(points)?;
    let mut i = 10 + 2 * n;
    i += 2 + u16_at(b, i)? as usize;
    let mut flags = Vec::with_capacity(points);
    while flags.len() < points {
        let f = *b.get(i)?;
        i += 1;
        flags.push(f);
        if f & 8 != 0 {
            let r = *b.get(i)?;
            i += 1;
            for _ in 0..r {
                if flags.len() < points {
                    flags.push(f);
                }
            }
        }
    }
    let mut axis = |short: u8, same: u8| -> Option<Vec<i32>> {
        let mut v = Vec::with_capacity(points);
        let mut at = 0i32;
        for f in &flags {
            if f & short != 0 {
                let d = *b.get(i)? as i32;
                i += 1;
                at += if f & same != 0 { d } else { -d };
            } else if f & same == 0 {
                at += i16_at(b, i)? as i32;
                i += 2;
            }
            v.push(at);
        }
        Some(v)
    };
    let (xs, ys) = (axis(2, 16)?, axis(4, 32)?);
    let mut from = 0;
    for e in ends {
        let c: Vec<Point> = (from..=e)
            .map(|k| {
                let (x, y) = (xs[k] as f32, ys[k] as f32);
                Point { x: m[0] * x + m[2] * y + m[4], y: m[1] * x + m[3] * y + m[5], on: flags[k] & 1 != 0 }
            })
            .collect();
        from = e + 1;
        if c.len() > 1 {
            o.contours.push(c);
        }
    }
    Some(())
}

fn maps(b: &[u8], work: &mut usize) -> Option<Maps> {
    let n = u16_at(b, 2)?.min(64) as usize;
    // What the font may look at, among all of its maps.
    let most = MAX_CHARS.min(*work / CHAR_WORK);
    let mut left = most;
    let mut m = Maps::default();
    let mut best = 0;
    for k in 0..n {
        let e = 4 + 8 * k;
        let (Some(p), Some(q), Some(at)) = (u16_at(b, e), u16_at(b, e + 2), u32_at(b, e + 4)) else { break };
        let Some(sub) = b.get(at as usize..) else { continue };
        match (p, q) {
            // The one with characters beyond the first 65,536 goes first.
            (3, 10) | (0, 4 | 6) if best < 2 => {
                m.unicode = subtable(sub, &mut left);
                best = 2 * !m.unicode.is_empty() as u8;
            }
            (3, 1) | (0, 0..=3) if best < 1 => {
                m.unicode = subtable(sub, &mut left);
                best = !m.unicode.is_empty() as u8;
            }
            (3, 0) if m.symbol.is_empty() => m.symbol = subtable(sub, &mut left),
            (1, 0) if m.mac.is_empty() => m.mac = subtable(sub, &mut left),
            _ => {}
        }
    }
    *work -= (most - left) * CHAR_WORK;
    Some(m)
}

/// The characters of one map (formats 0, 4, 6 and 12), sorted, each one once.
fn subtable(b: &[u8], left: &mut usize) -> Map {
    let mut o: Map = vec![];
    let mut read = |o: &mut Map| -> Option<()> {
        // Each character looked at counts, whether it has a glyph or not.
        let mut push = |c: u32, g: u16| -> Option<()> {
            *left = left.checked_sub(1)?;
            if g != 0 {
                o.push((c, g));
            }
            Some(())
        };
        match u16_at(b, 0)? {
            0 => {
                for (c, g) in b.get(6..262)?.iter().enumerate() {
                    push(c as u32, *g as u16)?;
                }
            }
            4 => {
                let n = u16_at(b, 6)? as usize / 2;
                let mut from = 0u32;
                for k in 0..n {
                    let (end, start) = (u16_at(b, 14 + 2 * k)? as u32, u16_at(b, 16 + 2 * n + 2 * k)? as u32);
                    let (delta, off) = (u16_at(b, 16 + 4 * n + 2 * k)?, u16_at(b, 16 + 6 * n + 2 * k)? as usize);
                    // Segments go in order: none is read twice.
                    let start = start.max(from);
                    if start > end {
                        push(0, 0)?;
                        continue;
                    }
                    from = end + 1;
                    for c in start..=end.min(0xFFFE) {
                        let g = if off == 0 {
                            (c as u16).wrapping_add(delta)
                        } else {
                            let first = u16_at(b, 16 + 2 * n + 2 * k)? as usize;
                            match u16_at(b, 16 + 6 * n + 2 * k + off + 2 * (c as usize - first)) {
                                Some(0) | None => 0,
                                Some(g) => g.wrapping_add(delta),
                            }
                        };
                        push(c, g)?;
                    }
                }
            }
            6 => {
                let (first, n) = (u16_at(b, 6)? as u32, u16_at(b, 8)? as usize);
                for k in 0..n {
                    push(first + k as u32, u16_at(b, 10 + 2 * k)?)?;
                }
            }
            12 => {
                let n = u32_at(b, 12)? as usize;
                for k in 0..n {
                    let e = 16 + 12 * k;
                    let (a, z, g) = (u32_at(b, e)?, u32_at(b, e + 4)?, u32_at(b, e + 8)?);
                    if a > z || z > 0x10_FFFF {
                        push(0, 0)?;
                        continue;
                    }
                    for c in a..=z {
                        let g = g.saturating_add(c - a);
                        push(c, u16::try_from(g).unwrap_or(0))?;
                    }
                }
            }
            _ => {}
        }
        Some(())
    };
    // What could be read before the end of a damaged map is kept.
    let _ = read(&mut o);
    o.sort_by_key(|x| x.0);
    o.dedup_by_key(|x| x.0);
    o
}

/// Ligatures (`liga`): the glyphs that make each one, and its glyph.
pub fn ligatures(t: &Tables, most: usize, work: &mut usize) -> Vec<(Vec<u16>, u16)> {
    let mut o = vec![];
    let from = (*work).min(MAX_LOOKS);
    let mut left = from;
    let _ = t.get(b"GSUB").and_then(|b| read_ligatures(b, most, &mut left, &mut o));
    *work -= from - left;
    o
}
fn read_ligatures(b: &[u8], most: usize, left: &mut usize, o: &mut Vec<(Vec<u16>, u16)>) -> Option<()> {
    let (features, lookups) = (b.get(u16_at(b, 6)? as usize..)?, b.get(u16_at(b, 8)? as usize..)?);
    let mut seen = std::collections::BTreeSet::new();
    for k in 0..u16_at(features, 0)?.min(512) as usize {
        if features.get(2 + 6 * k..6 + 6 * k)? != b"liga" {
            continue;
        }
        let f = features.get(u16_at(features, 6 + 6 * k)? as usize..)?;
        for j in 0..u16_at(f, 2)?.min(64) as usize {
            seen.insert(u16_at(f, 4 + 2 * j)? as usize);
        }
    }
    for l in seen {
        *left = left.checked_sub(1)?;
        let Some(l) = u16_at(lookups, 2 + 2 * l).and_then(|at| lookups.get(at as usize..)) else { continue };
        if u16_at(l, 0)? != 4 {
            continue;
        }
        for s in 0..u16_at(l, 4)?.min(64) as usize {
            let s = l.get(u16_at(l, 6 + 2 * s)? as usize..)?;
            let cover = s.get(u16_at(s, 2)? as usize..)?;
            // Only plain lists of glyphs.
            if u16_at(s, 0)? != 1 || u16_at(cover, 0)? != 1 {
                continue;
            }
            for i in 0..u16_at(s, 4)?.min(u16_at(cover, 2)?) as usize {
                *left = left.checked_sub(1)?;
                let (first, set) = (u16_at(cover, 4 + 2 * i)?, s.get(u16_at(s, 6 + 2 * i)? as usize..)?);
                for r in 0..u16_at(set, 0)? as usize {
                    *left = left.checked_sub(1)?;
                    let r = set.get(u16_at(set, 2 + 2 * r)? as usize..)?;
                    let n = u16_at(r, 2)? as usize;
                    if !(2..=8).contains(&n) || o.len() >= most {
                        continue;
                    }
                    let mut v = vec![first];
                    for c in 0..n - 1 {
                        v.push(u16_at(r, 4 + 2 * c)?);
                    }
                    o.push((v, u16_at(r, 0)?));
                }
            }
        }
    }
    Some(())
}
