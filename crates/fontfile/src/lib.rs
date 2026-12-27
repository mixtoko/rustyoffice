//! Fonts found inside files (PDF, ODF, PPTX): TrueType, CFF and Type 1 programs read to plain
//! outlines, and written again as a TrueType font of simple glyphs.
//!
//! The files are untrusted. Every reader here is bounded: sizes, nesting, points, and a count of
//! work the caller gives and gets back spent. The font engine only ever opens what [`NewFont`]
//! writes, never the bytes of a file.
mod cff;
mod eot;
mod names;
mod outline;
#[doc(hidden)]
pub mod samples;
mod truetype;
mod type1;
mod write;

pub use cff::Cff;
pub use eot::{compressed as is_compressed_eot, unwrap as from_eot, wrap as to_eot};
pub use outline::{Matrix, Outline, Pen, Point, MAX_POINTS};
pub use truetype::TrueType;
pub use type1::Type1;
pub use write::{NewFont, MAX_LIGATURES};

/// Largest font file read.
pub const MAX_FONT: usize = 16 << 20;
/// Units to the em of the outlines of CFF and Type 1 fonts.
pub const UNITS: u16 = cff::UNITS as u16;
/// Work to give for the fonts of a document (see [`rebuild`]): several of the largest real ones.
pub const MAX_WORK: usize = 40_000_000;

/// Times its own size a font may take once written again (its curves may come in fewer bytes,
/// its composite glyphs are written whole), and what any may.
const GROWTH: usize = 8;
const MIN_ROOM: usize = 256 << 10;

/// A font program of any of the kinds read.
#[derive(Debug)]
pub enum Program {
    TrueType(Box<TrueType>),
    /// With the tables around it, if it came in an OpenType file (its character map).
    Cff(Box<Cff>, Option<Box<truetype::Tables>>),
    Type1(Box<Type1>),
}

impl Program {
    /// `work` pays for its character maps.
    pub fn parse(data: Vec<u8>, work: &mut usize) -> Option<Program> {
        if data.len() > MAX_FONT {
            return None;
        }
        match data.get(..4)? {
            [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf" => {
                let t = truetype::Tables::parse(data)?;
                match t.get(b"CFF ").map(|c| c.to_vec()) {
                    Some(c) => Some(Program::Cff(Box::new(Cff::parse(c)?), Some(Box::new(t)))),
                    None => Some(Program::TrueType(Box::new(TrueType::new(t, work)?))),
                }
            }
            [1, 0..=9, 2..=255, _] => Some(Program::Cff(Box::new(Cff::parse(data)?), None)),
            _ => Some(Program::Type1(Box::new(Type1::parse(data)?))),
        }
    }
    /// Units to the em of its outlines.
    /// Whether the font itself says it is bold, and italic.
    pub fn style(&self) -> (bool, bool) {
        match self {
            Program::TrueType(t) => t.t.style(),
            Program::Cff(_, Some(t)) => t.style(),
            _ => (false, false),
        }
    }
    pub fn units(&self) -> u16 {
        match self {
            Program::TrueType(t) => t.units,
            _ => UNITS,
        }
    }
    pub fn count(&self) -> usize {
        match self {
            Program::TrueType(t) => t.count(),
            Program::Cff(c, _) => c.count(),
            Program::Type1(t) => t.count(),
        }
    }
    /// The outline of a glyph; `None` if it is damaged, is not there, or `work` ran out.
    pub fn outline(&self, g: u16, work: &mut usize) -> Option<Outline> {
        match self {
            Program::TrueType(t) => t.outline(g, work),
            Program::Cff(c, _) => c.outline(g, work),
            Program::Type1(t) => t.outline(g, work),
        }
    }
    pub fn by_name(&self, n: &[u8]) -> Option<u16> {
        match self {
            Program::TrueType(_) => None,
            Program::Cff(c, _) => c.by_name(n),
            Program::Type1(t) => t.by_name(n),
        }
    }
    pub fn name(&self, g: u16) -> Option<&[u8]> {
        match self {
            Program::TrueType(_) => None,
            Program::Cff(c, _) => c.name(g),
            Program::Type1(t) => t.name(g),
        }
    }
    /// By the encoding of the font itself.
    pub fn by_code(&self, c: u8) -> Option<u16> {
        match self {
            Program::TrueType(t) => t.by_symbol(c).or_else(|| t.by_mac(c)),
            Program::Cff(f, _) => f.by_code(c),
            Program::Type1(t) => t.by_code(c),
        }
    }
}

/// Whether the owner of a font lets it go inside documents (`fsType` of its `OS/2` table): not if it
/// is restricted, nor if only its bitmaps may. One that says nothing may, and a collection if all
/// of its own may.
pub fn may_be_carried(b: &[u8]) -> bool {
    let short = |i: usize| Some(u16::from_be_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?));
    let long = |i: usize| Some((short(i)? as usize) << 16 | short(i.checked_add(2)?)? as usize);
    // The font that starts there.
    let may = |from: usize| {
        let kind = || {
            let first = from.checked_add(12)?;
            let e = (0..short(from.checked_add(4)?)? as usize).map(|i| first.saturating_add(16 * i)).take_while(|i| *i < b.len()).find(|i| b[*i..].starts_with(b"OS/2"))?;
            short(long(e.checked_add(8)?)?.checked_add(8)?)
        };
        // The least restrictive of those it says counts.
        kind().is_none_or(|k| k & 0xE != 2 && k & 0x200 == 0)
    };
    /// Those of a collection that are looked at: one with more is not carried.
    const MOST: usize = 64;
    if !b.starts_with(b"ttcf") {
        return may(0);
    }
    let n = long(8).unwrap_or(0);
    n <= MOST && (0..n).filter_map(|i| long(12 + 4 * i)).all(may)
}

/// The font whose directory of tables is at `at` of a file, as a file of its own: those of a
/// collection share theirs. `None` if it is broken.
pub fn alone(b: &[u8], at: usize) -> Option<Vec<u8>> {
    if at == 0 && !b.starts_with(b"ttcf") {
        return Some(b.to_vec());
    }
    const MOST: usize = 64;
    let long = |i: usize| Some(u32::from_be_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?) as usize);
    let n = long(at.checked_add(2)?)? & 0xFFFF;
    let first = at.checked_add(12)?;
    let mut o = b.get(at..first.checked_add(16 * n)?).filter(|_| n <= MOST)?.to_vec();
    for i in 0..n {
        let e = first + 16 * i;
        let from = long(e + 8)?;
        let table = b.get(from..from.checked_add(long(e + 12)?)?)?;
        // Tables that share their bytes would make a file that is larger than the collection.
        if o.len() + table.len() > b.len() {
            return None;
        }
        let place = o.len() as u32;
        o[12 + 16 * i + 8..][..4].copy_from_slice(&place.to_be_bytes());
        o.extend_from_slice(table);
        o.resize(o.len().next_multiple_of(4), 0);
    }
    Some(o)
}

/// A font of a document written again with what is used of it here: outlines, characters,
/// advances and ligatures. `None` if it is of no use or `work` ran out.
pub fn rebuild(data: Vec<u8>, family: &str, bold: bool, italic: bool, work: &mut usize) -> Option<Vec<u8>> {
    let size = data.len();
    // What it is parsed for: a file of nothing but size is work too.
    *work = work.checked_sub(size / 16)?;
    let p = Program::parse(data, work)?;
    // A bare program does not say its characters.
    let t = match &p {
        Program::TrueType(f) => &f.t,
        Program::Cff(_, Some(t)) => t,
        _ => return None,
    };
    let mut f = NewFont { family: family.into(), bold, italic, units: p.units(), ..Default::default() };
    (f.ascent, f.descent, f.gap) = t.lines()?;
    // Many glyphs may be the same few bytes: what is written goes with the size of the file.
    let mut glyphs = write::Glyphs::new(f.units, size.saturating_mul(GROWTH).saturating_add(MIN_ROOM));
    let mut new: std::collections::HashMap<u16, Option<u16>> = Default::default();
    glyphs.add(&p.outline(0, work).unwrap_or_default(), t.advance(0).unwrap_or(0.5))?;
    let mut take = |g: u16, work: &mut usize| *new.entry(g).or_insert_with(|| glyphs.add(&p.outline(g, work)?, t.advance(g)?));
    // Those of a TrueType file are read with it.
    let own;
    let chars = match &p {
        Program::TrueType(f) => f.chars(),
        _ => {
            own = t.chars(work);
            &own
        }
    };
    for (c, g) in chars {
        if let Some(g) = take(*g, work) {
            f.chars.insert(*c, g);
        }
    }
    for (v, g) in truetype::ligatures(t, MAX_LIGATURES, work) {
        let v: Option<Vec<u16>> = v.iter().map(|g| take(*g, work)).collect();
        if let (Some(v), Some(g)) = (v, take(g, work)) {
            f.ligatures.push((v, g));
        }
    }
    if f.chars.is_empty() {
        return None;
    }
    f.with(glyphs)
}

#[cfg(test)]
mod tests;
