//! Word 97-2003 (.doc) to DOCX.
//!
//! The text comes from the piece table (CLX); the properties, from the character and paragraph
//! FKP pages, the stylesheet and the lists. Everything is read once and a minimal DOCX that
//! `document` and `layout` understand is written.
pub(crate) mod image;
pub(crate) mod drawing;
mod prop;
mod output;

use ooxml::light_sort::LightSort as _;
use crate::cfb::Cfb;
use crate::reading::{u16_, u32_, utf16};
use crate::ConvResult;
use prop::{CharProps, ParaProps, Sec};

/// Maximum characters in the whole document (about 300 MB of UTF-16 text).
const MAX_TEXT: usize = 150 << 20;

/// Translates a .doc into DOCX in memory.
pub fn to_docx(b: &[u8]) -> ConvResult {
    if b.len() > crate::MAX_FILE {
        return Err("El archivo es demasiado grande para abrirlo con seguridad.".into());
    }
    let c = Cfb::open(b)?;
    let w = c.stream("WordDocument").ok_or("No es un documento de Word: le falta el texto.")?;
    if encrypted(&w) {
        return Err(crate::ENCRYPTED_MSG.into());
    }
    let fib = Fib::read(&w)?;
    let t = c
        .stream(if fib.table1 { "1Table" } else { "0Table" })
        .ok_or("El documento de Word está dañado: le falta la tabla.")?;
    let data = c.stream("Data");
    let d = Doc::read(&w, &t, data.as_deref().unwrap_or(&[]), fib)?;
    output::docx(&d)
}

/// Is it encrypted? `fEncrypted` bit of the FIB header (Word 95 and earlier are not read at all).
pub fn encrypted(w: &[u8]) -> bool {
    !(1..0x00C1).contains(&u16_(w, 2)) && w.get(0x0B).is_some_and(|b| b & 1 != 0)
}

pub(crate) struct Fib {
    pub table1: bool,
    /// Characters of the main text, footnotes, headers, comments, endnotes and
    /// text boxes (in the body and in the headers).
    pub ccp: [u32; 7],
    fclcb: Vec<(u32, u32)>,
    /// `nFib`: 0xC1 is Word 97, and 0x112 Word 2007 and later.
    pub version: u16,
}

impl Fib {
    /// Place in the table stream of the structure `i` of `FibRgFcLcb`: position and size.
    pub fn table(&self, i: usize) -> (usize, usize) {
        self.fclcb.get(i).map_or((0, 0), |x| (x.0 as usize, x.1 as usize))
    }
    pub fn read(w: &[u8]) -> Result<Fib, String> {
        if u16_(w, 0) != 0xA5EC {
            return Err("No es un documento de Word válido.".into());
        }
        let nfib = u16_(w, 2);
        if nfib < 0x00C1 && nfib != 0 {
            return Err("Es un documento de Word 95 o anterior: solo se abren los de Word 97 en adelante.".into());
        }
        let flags = u16_(w, 0x0A);
        // FibRgLw97: after csw (2), fibRgW (28) and cslw (2).
        let lw = 0x22 + 2 * u16_(w, 0x20) as usize + 2;
        let l = |i: usize| u32_(w, lw + 4 * i);
        let ccp = [l(3), l(4), l(5), l(7), l(8), l(9), l(10)];
        let pos = lw + 4 * u16_(w, lw - 2) as usize;
        let n = u16_(w, pos) as usize;
        let fclcb = (0..n).map(|k| (u32_(w, pos + 2 + 8 * k), u32_(w, pos + 6 + 8 * k))).collect();
        // FibRgCswNew: the version that wrote it, if it is after Word 97.
        let new = pos + 2 + 8 * n;
        let version = if u16_(w, new) > 0 { u16_(w, new + 2) } else { nfib };
        Ok(Fib { table1: flags & 0x0200 != 0, ccp, fclcb, version })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Piece {
    pub cp: u32,
    pub end: u32,
    /// Byte position of the first character inside WordDocument.
    pub fc: u32,
    pub width: u32,
    pub prm: u16,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Style {
    pub name: String,
    pub sti: u16,
    /// 1 paragraph, 2 character, 3 table, 4 list.
    pub kind: u8,
    pub base: Option<u16>,
    pub next: Option<u16>,
    pub papx: Vec<u8>,
    pub chpx: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Level {
    pub start: i32,
    pub format: u8,
    pub alignment: u8,
    pub text: String,
    pub continues: u8,
    pub papx: Vec<u8>,
    pub chpx: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct List {
    pub id: i32,
    pub levels: Vec<Level>,
}

pub(crate) struct Doc<'a> {
    pub w: &'a [u8],
    pub data: &'a [u8],
    pub fib: Fib,
    pub text: Vec<u16>,
    pub pieces: Vec<Piece>,
    prc: Vec<&'a [u8]>,
    /// Character and paragraph spans by position (FC) in WordDocument, sorted.
    chpx: Vec<(u32, u32, &'a [u8])>,
    papx: Vec<(u32, u32, u16, &'a [u8])>,
    pub styles: Vec<Option<Style>>,
    pub default_font: u16,
    pub fonts: Vec<String>,
    pub lists: Vec<List>,
    /// Lists in use (LFO): identifier of their list.
    pub lfo: Vec<i32>,
    /// Sections: first character, last one and properties.
    pub sections: Vec<(u32, u32, Sec)>,
    pub stories: Vec<(u32, u32)>,
    /// Notes: position of the reference in the text and its text, footnotes and endnotes.
    pub notes: [Vec<(u32, (u32, u32))>; 2],
    /// Comments and floating shapes.
    pub around: drawing::Around<'a>,
    pub even_pages: bool,
    /// The spaces between two paragraphs add up instead of the larger one counting.
    pub add_spacing: bool,
    /// The grid of the page is that of its tables too.
    pub grid_in_tables: bool,
    pub tab: u16,
    pub warnings: Vec<String>,
}

fn chunk(t: &[u8], (fc, lcb): (u32, u32)) -> &[u8] {
    let i = fc as usize;
    t.get(i..i.saturating_add(lcb as usize).min(t.len())).unwrap_or(&[])
}

/// List of 4-byte positions (PLC with no data).
fn positions(b: &[u8]) -> Vec<u32> {
    (0..b.len() / 4).map(|k| u32_(b, 4 * k)).collect()
}

/// PLC: `n+1` 4-byte positions and `n` data items of `size` bytes.
fn plc(b: &[u8], size: usize) -> (Vec<u32>, Vec<&[u8]>) {
    if b.len() < 4 {
        return (vec![], vec![]);
    }
    let n = (b.len() - 4) / (4 + size);
    let cps = (0..=n).map(|k| u32_(b, 4 * k)).collect();
    let d = (0..n).map(|k| &b[4 * (n + 1) + size * k..4 * (n + 1) + size * (k + 1)]).collect();
    (cps, d)
}

impl<'a> Doc<'a> {
    pub(crate) fn fc(&self, i: usize) -> (u32, u32) {
        self.fib.fclcb.get(i).copied().unwrap_or((0, 0))
    }

    fn read(w: &'a [u8], t: &'a [u8], data: &'a [u8], fib: Fib) -> Result<Doc<'a>, String> {
        let mut d = Doc {
            w,
            data,
            fib,
            text: vec![],
            pieces: vec![],
            prc: vec![],
            chpx: vec![],
            papx: vec![],
            styles: vec![],
            default_font: 0,
            fonts: vec![],
            lists: vec![],
            lfo: vec![],
            sections: vec![],
            stories: vec![],
            notes: [vec![], vec![]],
            around: Default::default(),
            even_pages: false,
            add_spacing: false,
            grid_in_tables: false,
            tab: 720,
            warnings: vec![],
        };
        d.pieces(chunk(t, d.fc(33)))?;
        d.fkp(chunk(t, d.fc(12)), false);
        d.fkp(chunk(t, d.fc(13)), true);
        d.styles(chunk(t, d.fc(1)));
        d.fonts(chunk(t, d.fc(15)));
        d.lists(t);
        // Sections.
        let (cps, seds) = plc(chunk(t, d.fc(6)), 12);
        for (k, s) in seds.iter().enumerate() {
            let mut sec = Sec::default();
            let fc = u32_(s, 2) as usize;
            if fc != 0xFFFF_FFFF {
                let n = u16_(w, fc) as usize;
                sec.apply(w.get(fc + 2..fc + 2 + n).unwrap_or(&[]));
            }
            d.sections.push((cps[k], cps[k + 1], sec));
        }
        let text = d.fib.ccp[0];
        if d.sections.is_empty() {
            d.sections.push((0, text, Sec::default()));
        }
        // Headers and footers: stories one after another following the text and the footnotes.
        // File positions: added without overflowing (a broken file can contain anything).
        let base = text.saturating_add(d.fib.ccp[1]);
        d.stories = positions(chunk(t, d.fc(11)))
            .windows(2).map(|v| (base.saturating_add(v[0]), base.saturating_add(v[1]))).collect();
        // Footnotes and endnotes.
        for (k, (r, x, base)) in [(2, 3, text), (46, 47, d.fib.ccp[..4].iter().fold(0u32, |a, b| a.saturating_add(*b)))].into_iter().enumerate() {
            let (refs, _) = plc(chunk(t, d.fc(r)), 2);
            let txt = positions(chunk(t, d.fc(x)));
            for (i, &cp) in refs.iter().take(refs.len().saturating_sub(1)).enumerate() {
                if let (Some(&a), Some(&b)) = (txt.get(i), txt.get(i + 1)) {
                    d.notes[k].push((cp, (base.saturating_add(a), base.saturating_add(b))));
                }
            }
        }
        let dop = chunk(t, d.fc(31));
        d.even_pages = dop.first().is_some_and(|b| b & 1 != 0);
        // Word 97 did not have the option: its spaces always add up.
        d.add_spacing = dop.get(512).is_none_or(|b| b & 4 != 0);
        d.grid_in_tables = dop.get(512).is_none_or(|b| b & 8 == 0) && d.sections.iter().any(|s| s.2.on_grid);
        d.tab = Some(u16_(dop, 10)).filter(|t| (36..=4320).contains(t)).unwrap_or(720);
        d.around = drawing::Around::read(t, &d.fib);
        Ok(d)
    }

    fn pieces(&mut self, clx: &'a [u8]) -> Result<(), String> {
        let bad = || "El documento de Word está dañado: no se encuentra su texto.".to_string();
        let mut i = 0;
        let pcd = loop {
            match clx.get(i) {
                Some(1) => {
                    let n = u16_(clx, i + 1) as usize;
                    self.prc.push(clx.get(i + 3..i + 3 + n).unwrap_or(&[]));
                    i += 3 + n;
                }
                Some(2) => {
                    let n = u32_(clx, i + 1) as usize;
                    break clx.get(i + 5..(i + 5).saturating_add(n).min(clx.len())).ok_or_else(bad)?;
                }
                _ => return Err(bad()),
            }
        };
        let (cps, ds) = plc(pcd, 8);
        let mut total = 0usize;
        for (k, x) in ds.iter().enumerate() {
            let (cp, end) = (cps[k], cps[k + 1]);
            if end <= cp {
                continue;
            }
            let raw = u32_(x, 2);
            let compressed = raw & 0x4000_0000 != 0;
            let fc = if compressed { (raw & 0x3FFF_FFFF) / 2 } else { raw & 0x3FFF_FFFF };
            let width = if compressed { 1 } else { 2 };
            total += (end - cp) as usize;
            if total > MAX_TEXT {
                return Err("El documento de Word es demasiado grande para abrirlo con seguridad.".into());
            }
            // Every character takes at least a byte of WordDocument (pieces may share a few).
            if total > self.w.len().saturating_mul(2).saturating_add(1 << 16) {
                return Err(bad());
            }
            self.pieces.push(Piece { cp, end, fc, width, prm: u16_(x, 6) });
        }
        self.pieces.light_sort_by_key(|p| p.cp);
        let end = self.pieces.last().map_or(0, |p| p.end) as usize;
        // The pieces cover the text from the start; gaps (only in damaged files) cannot make it
        // much longer than the pieces themselves.
        if end > total.saturating_mul(2).saturating_add(1 << 16) {
            return Err(bad());
        }
        self.text = vec![0; end];
        for p in &self.pieces {
            let n = (p.end - p.cp) as usize;
            let begin = p.fc as usize;
            let dst = &mut self.text[p.cp as usize..p.end as usize];
            if p.width == 1 {
                let b = self.w.get(begin..begin + n).unwrap_or(&[]);
                for (d, &c) in dst.iter_mut().zip(b) {
                    *d = compressed(c);
                }
            } else {
                let b = self.w.get(begin..begin + 2 * n).unwrap_or(&[]);
                for (d, c) in dst.iter_mut().zip(b.chunks_exact(2)) {
                    *d = u16::from_le_bytes([c[0], c[1]]);
                }
            }
        }
        Ok(())
    }

    /// FKP pages (512 bytes) for characters (`para` false) or paragraphs.
    fn fkp(&mut self, plcf: &[u8], para: bool) {
        let (_, pns) = plc(plcf, 4);
        let w = self.w;
        for pn in pns {
            let pn = (u32_(pn, 0) & 0x3F_FFFF) as usize;
            let Some(p) = w.get(pn * 512..pn * 512 + 512) else { continue };
            let n = p[511] as usize;
            let fcs: Vec<u32> = (0..=n).map(|k| u32_(p, 4 * k)).collect();
            for k in 0..n {
                let (a, b) = (fcs[k], fcs.get(k + 1).copied().unwrap_or(fcs[k]));
                if para {
                    let off = p.get(4 * (n + 1) + 13 * k).copied().unwrap_or(0) as usize * 2;
                    let (istd, g) = if off == 0 || off >= 511 {
                        (0, &[][..])
                    } else {
                        let cb = p[off] as usize;
                        let (begin, len) = if cb == 0 { (off + 2, 2 * p.get(off + 1).copied().unwrap_or(0) as usize) } else { (off + 1, 2 * cb - 1) };
                        let x = p.get(begin..(begin + len).min(511)).unwrap_or(&[]);
                        (u16_(x, 0), x.get(2..).unwrap_or(&[]))
                    };
                    self.papx.push((a, b, istd, g));
                } else {
                    let off = p.get(4 * (n + 1) + k).copied().unwrap_or(0) as usize * 2;
                    let g = if off == 0 || off >= 511 {
                        &[][..]
                    } else {
                        let cb = p[off] as usize;
                        p.get(off + 1..(off + 1 + cb).min(511)).unwrap_or(&[])
                    };
                    self.chpx.push((a, b, g));
                }
            }
        }
        self.chpx.light_sort_by_key(|x| x.0);
        self.papx.light_sort_by_key(|x| x.0);
    }

    fn styles(&mut self, s: &[u8]) {
        let cb = u16_(s, 0) as usize;
        let shi = s.get(2..2 + cb).unwrap_or(&[]);
        let n = u16_(shi, 0) as usize;
        let base = u16_(shi, 2) as usize;
        self.default_font = u16_(shi, 12);
        let mut p = 2 + cb;
        for _ in 0..n.min(4096) {
            let len = u16_(s, p) as usize;
            let st = s.get(p + 2..p + 2 + len).unwrap_or(&[]);
            p += 2 + len;
            if st.len() < 10 {
                self.styles.push(None);
                continue;
            }
            // The first one is Normal, of paragraph, whatever a damaged file says: all the text goes with it.
            let kind = if self.styles.is_empty() { 1 } else { (u16_(st, 2) & 0xF) as u8 };
            let b = u16_(st, 2) >> 4;
            let cupx = (u16_(st, 4) & 0xF) as usize;
            let next = u16_(st, 4) >> 4;
            let mut i = base;
            let cch = u16_(st, i) as usize;
            let name = utf16(st.get(i + 2..i + 2 + 2 * cch).unwrap_or(&[]));
            i += 2 + 2 * cch + 2;
            let mut upx = vec![];
            for _ in 0..cupx {
                let n = u16_(st, i) as usize;
                upx.push(st.get(i + 2..i + 2 + n).unwrap_or(&[]));
                i += 2 + n + (n & 1);
            }
            let u = |k: usize| upx.get(k).copied().unwrap_or(&[]);
            let (papx, chpx) = match kind {
                1 => (u(0).get(2..).unwrap_or(&[]), u(1)),
                2 => (&[][..], u(0)),
                3 => (u(1).get(2..).unwrap_or(&[]), u(2)),
                _ => (u(0).get(2..).unwrap_or(&[]), &[][..]),
            };
            self.styles.push(Some(Style {
                name,
                sti: u16_(st, 0) & 0xFFF,
                kind,
                base: (b != 0xFFF).then_some(b),
                next: (next != 0xFFF).then_some(next),
                papx: papx.to_vec(),
                chpx: chpx.to_vec(),
            }));
        }
    }

    fn fonts(&mut self, s: &[u8]) {
        let n = u16_(s, 0) as usize;
        let mut p = 4;
        for _ in 0..n {
            let Some(&cb) = s.get(p) else { break };
            let f = s.get(p + 1..p + 1 + cb as usize).unwrap_or(&[]);
            let name = utf16(f.get(39..).unwrap_or(&[]));
            self.fonts.push(name.split('\0').next().unwrap_or("").to_string());
            p += 1 + cb as usize;
        }
    }

    fn lists(&mut self, t: &[u8]) {
        let (fc, lcb) = self.fc(73);
        let s = chunk(t, (fc, lcb));
        let n = u16_(s, 0) as usize;
        let mut ls: Vec<(i32, bool)> = vec![];
        for k in 0..n {
            let Some(x) = s.get(2 + 28 * k..30 + 28 * k) else { break };
            ls.push((u32_(x, 0) as i32, x[26] & 1 != 0));
        }
        // The levels come right after the list table, outside its size.
        let mut p = fc as usize + 2 + 28 * ls.len();
        for (id, simple) in ls {
            let mut l = List { id, levels: vec![] };
            for _ in 0..if simple { 1 } else { 9 } {
                let Some(v) = t.get(p..p + 28) else { break };
                let (cc, cp) = (v[24] as usize, v[25] as usize);
                p += 28;
                let papx = t.get(p..p + cp).unwrap_or(&[]).to_vec();
                p += cp;
                let chpx = t.get(p..p + cc).unwrap_or(&[]).to_vec();
                p += cc;
                let n = u16_(t, p) as usize;
                let text = utf16(t.get(p + 2..p + 2 + 2 * n).unwrap_or(&[]));
                p += 2 + 2 * n;
                l.levels.push(Level { start: u32_(v, 0) as i32, format: v[4], alignment: v[5] & 3, text, continues: v[15], papx, chpx });
            }
            self.lists.push(l);
        }
        let s = chunk(t, self.fc(74));
        let n = u32_(s, 0) as usize;
        for k in 0..n.min(s.len() / 16) {
            self.lfo.push(u32_(s, 4 + 16 * k) as i32);
        }
    }

    /// Position in WordDocument of character `cp`.
    pub fn fc_of(&self, cp: u32) -> Option<(u32, &Piece)> {
        let i = self.pieces.partition_point(|p| p.end <= cp);
        let p = self.pieces.get(i).filter(|p| p.cp <= cp)?;
        Some((p.fc.saturating_add((cp - p.cp).saturating_mul(p.width)), p))
    }

    /// Spans with the same character formatting in `[a, b)`: start, end and grpprl (and the piece's one).
    pub fn runs(&self, a: u32, b: u32) -> Vec<(u32, u32, &'a [u8], &'a [u8])> {
        let mut o = vec![];
        let mut cp = a;
        while cp < b {
            let Some((fc, p)) = self.fc_of(cp) else { break };
            let prm = self.prm(p.prm);
            let i = self.chpx.partition_point(|x| x.1 <= fc);
            let (g, until) = match self.chpx.get(i).filter(|x| x.0 <= fc) {
                Some(x) => (x.2, x.1),
                None => (&[][..], self.chpx.get(i).map_or(u32::MAX, |x| x.0)),
            };
            // End of the span: whichever ends first, the piece or the property.
            let rest = (until.saturating_sub(fc)).div_ceil(p.width);
            let end = b.min(p.end).min(cp.saturating_add(rest.max(1)));
            o.push((cp, end, g, prm));
            cp = end;
        }
        o
    }

    /// grpprl of a piece (Prm1): index into the RgPrc list.
    fn prm(&self, prm: u16) -> &'a [u8] {
        if prm & 1 == 1 {
            self.prc.get((prm >> 1) as usize).copied().unwrap_or(&[])
        } else {
            &[]
        }
    }

    /// Properties of the paragraph that ends at `cp` (its mark).
    pub fn paragraph(&self, cp: u32) -> ParaProps {
        let mut p = ParaProps::default();
        if let Some((fc, pz)) = self.fc_of(cp) {
            let i = self.papx.partition_point(|x| x.1 <= fc);
            if let Some(x) = self.papx.get(i).filter(|x| x.0 <= fc) {
                p.style = x.2;
                p.apply(x.3);
                if let Some(at) = p.elsewhere.map(|a| a as usize) {
                    let n = u16_(self.data, at) as usize;
                    p.apply(at.checked_add(2).and_then(|a| self.data.get(a..a + n)).unwrap_or(&[]));
                }
            }
            p.apply(self.prm(pz.prm));
        }
        p
    }

    /// Character properties of a style, including those of its ancestors.
    pub fn char_style(&self, i: u16) -> CharProps {
        let mut string = vec![];
        let mut k = Some(i);
        while let Some(x) = k {
            if string.len() > 16 || string.contains(&x) {
                break;
            }
            let Some(Some(e)) = self.styles.get(x as usize) else { break };
            string.push(x);
            k = e.base;
        }
        let mut c = CharProps::default();
        for x in string.iter().rev() {
            if let Some(Some(e)) = self.styles.get(*x as usize) {
                let before = c.toggles;
                c.apply(&e.chpx);
                for (k, v) in c.toggles.iter_mut().enumerate() {
                    *v = match *v {
                        prop::Toggle::Invert => {
                            if before[k].overlay(false) {
                                prop::Toggle::No
                            } else {
                                prop::Toggle::Yes
                            }
                        }
                        prop::Toggle::Nothing => before[k],
                        v => v,
                    };
                }
            }
        }
        c
    }
}

/// Word's "compressed" text: one byte per character, in Windows-1252.
fn compressed(c: u8) -> u16 {
    match c {
        0x80..=0x9F => crate::reading::cp1252(&[c]).chars().next().map_or(c as u16, |c| c as u16),
        c => c as u16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_other_files() {
        assert!(to_docx(b"nada").is_err());
        let f = crate::cfb::tests::create(&[("WordDocument", &[0u8; 600])]);
        assert!(to_docx(&f).is_err());
        let mut w = vec![0u8; 600];
        w[0] = 0xEC;
        w[1] = 0xA5;
        w[2] = 0x65;
        let f = crate::cfb::tests::create(&[("WordDocument", &w)]);
        assert!(to_docx(&f).unwrap_err().contains("Word 95"));
    }

    /// Found by the fuzzer: the text was allocated up to the last piece's end, which a damaged
    /// piece table puts anywhere (256 MB for a 36 KB file); and the pieces may claim far more
    /// characters than WordDocument holds.
    #[test]
    fn piece_table_cannot_ask_for_memory() {
        let read = |pieces: &[(u32, u32)]| {
            // Clx: one Pcdt (2, size, PlcPcd) with the CPs and 8-byte Pcds (compressed text at 0).
            let mut plc = vec![];
            for (cp, _) in pieces {
                plc.extend_from_slice(&cp.to_le_bytes());
            }
            plc.extend_from_slice(&pieces.last().unwrap().1.to_le_bytes());
            for _ in pieces {
                plc.extend_from_slice(&[0, 0, 0, 0, 0, 0x40, 0, 0]);
            }
            let mut t = vec![2];
            t.extend_from_slice(&(plc.len() as u32).to_le_bytes());
            t.extend_from_slice(&plc);
            let mut fclcb = vec![(0, 0); 34];
            fclcb[33] = (0, t.len() as u32);
            let fib = Fib { table1: true, ccp: [0; 7], fclcb, version: 0xC1 };
            let w = vec![b'a'; 4096];
            Doc::read(&w, &t, &[], fib).map(|d| d.text.len())
        };
        assert_eq!(read(&[(0, 100)]), Ok(100));
        // A piece far away from the others.
        assert!(read(&[(0, 100), (100_000_000, 100_000_100)]).is_err());
        // Pieces that claim more characters than WordDocument has.
        assert!(read(&[(0, 100_000_000)]).is_err());
    }
}
