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
pub use eot::{unwrap as from_eot, wrap as to_eot};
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

/// A font program of any of the kinds read.
#[derive(Debug)]
pub enum Program {
    TrueType(Box<TrueType>),
    /// With the tables around it, if it came in an OpenType file (its character map).
    Cff(Box<Cff>, Option<Box<truetype::Tables>>),
    Type1(Box<Type1>),
}

impl Program {
    pub fn parse(data: Vec<u8>) -> Option<Program> {
        if data.len() > MAX_FONT {
            return None;
        }
        match data.get(..4)? {
            [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf" => {
                let t = truetype::Tables::parse(data)?;
                match t.get(b"CFF ").map(|c| c.to_vec()) {
                    Some(c) => Some(Program::Cff(Box::new(Cff::parse(c)?), Some(Box::new(t)))),
                    None => Some(Program::TrueType(Box::new(TrueType::new(t)?))),
                }
            }
            [1, 0..=9, 2..=255, _] => Some(Program::Cff(Box::new(Cff::parse(data)?), None)),
            _ => Some(Program::Type1(Box::new(Type1::parse(data)?))),
        }
    }
    /// Units to the em of its outlines.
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

/// A font of a document written again with what is used of it here: outlines, characters,
/// advances and ligatures. `None` if it is of no use or `work` ran out.
pub fn rebuild(data: Vec<u8>, family: &str, bold: bool, italic: bool, work: &mut usize) -> Option<Vec<u8>> {
    let p = Program::parse(data)?;
    // A bare program does not say its characters.
    let t = match &p {
        Program::TrueType(f) => &f.t,
        Program::Cff(_, Some(t)) => t,
        _ => return None,
    };
    let mut f = NewFont { family: family.into(), bold, italic, units: p.units(), ..Default::default() };
    (f.ascent, f.descent, f.gap) = t.lines()?;
    let mut new: std::collections::HashMap<u16, Option<u16>> = Default::default();
    f.glyphs.push((p.outline(0, work).unwrap_or_default(), t.advance(0).unwrap_or(0.5)));
    let mut take = |g: u16, f: &mut NewFont| {
        *new.entry(g).or_insert_with(|| {
            let o = p.outline(g, work)?;
            f.glyphs.push((o, t.advance(g)?));
            u16::try_from(f.glyphs.len() - 1).ok()
        })
    };
    for (c, g) in t.chars() {
        if let Some(g) = take(g, &mut f) {
            f.chars.insert(c, g);
        }
    }
    for (v, g) in truetype::ligatures(t, MAX_LIGATURES) {
        let v: Option<Vec<u16>> = v.iter().map(|g| take(*g, &mut f)).collect();
        if let (Some(v), Some(g)) = (v, take(g, &mut f)) {
            f.ligatures.push((v, g));
        }
    }
    if f.chars.is_empty() {
        return None;
    }
    f.build()
}

#[cfg(test)]
mod tests;
