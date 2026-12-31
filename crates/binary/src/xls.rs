//! Excel 97-2003 (.xls, BIFF8) and Excel 95 (BIFF5) to XLSX.
//!
//! The `Workbook` stream is walked only once per substream: first the globals (fonts,
//! formats, XFs, shared strings, names) and then each sheet from its position.
mod chart;
pub(crate) mod formula;
pub(crate) mod functions;
mod objects;
pub(crate) mod output;
mod rules;
#[cfg(test)]
mod tests_objects;

use ooxml::light_sort::LightSort as _;
use crate::cfb::Cfb;
use crate::reading::{cp1252, u16_, u32_, L};
use crate::ConvResult;
use std::collections::HashMap;

/// Maximum number of sheets: more means a broken or malicious file.
const MAX_SHEETS: usize = 4096;

/// Translates a .xls into XLSX in memory.
pub fn to_xlsx(b: &[u8]) -> ConvResult {
    if b.len() > crate::MAX_FILE {
        return Err("El archivo es demasiado grande para abrirlo con seguridad.".into());
    }
    let c = Cfb::open(b)?;
    let w = c
        .stream("Workbook")
        .or_else(|| c.stream("Book"))
        .ok_or("No es una hoja de Excel: le falta el libro.")?;
    if encrypted(&w) {
        return Err(crate::ENCRYPTED_MSG.into());
    }
    let l = read(&w)?;
    output::xlsx(&l)
}

/// Does the workbook have a FILEPASS record (password to open) before the globals end?
pub fn encrypted(w: &[u8]) -> bool {
    Records::new(w).take(10_000).take_while(|r| r.0 != 0x000A).any(|r| r.0 == 0x002F)
}

/// BIFF records: type and data.
#[derive(Clone, Copy)]
pub(crate) struct Records<'a> {
    b: &'a [u8],
    pub p: usize,
}
impl<'a> Records<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Records { b, p: 0 }
    }
    fn at(b: &'a [u8], p: usize) -> Self {
        Records { b, p }
    }
    /// The CONTINUE records that follow the current record.
    fn continuations(&mut self) -> Vec<&'a [u8]> {
        let mut o = vec![];
        while let Some((0x003C, d)) = self.clone().next() {
            o.push(d);
            self.next();
        }
        o
    }
}
impl<'a> Iterator for Records<'a> {
    type Item = (u16, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let t = u16_(self.b, self.p);
        let n = u16_(self.b, self.p + 2) as usize;
        let d = self.b.get(self.p + 4..self.p + 4 + n)?;
        self.p += 4 + n;
        Some((t, d))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Font {
    /// In twentieths of a point.
    pub height: u16,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: u8,
    /// 1 superscript, 2 subscript.
    pub position: u16,
    pub color: u16,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Borders {
    /// Left, right, top, bottom and diagonal: style and colour.
    pub sides: [(u8, u16); 5],
    /// 1 down, 2 up, 3 both.
    pub diagonal: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Xf {
    pub font: u16,
    pub format: u16,
    pub locked: bool,
    pub hidden: bool,
    pub h: u8,
    pub v: u8,
    pub fitting: bool,
    pub rotation: u8,
    pub indent: u8,
    pub shrink: bool,
    pub borders: Borders,
    pub pattern: u8,
    pub in_front: u16,
    pub behind: u16,
}

/// String with formatting runs: (UTF-16 character where it starts, font).
#[derive(Debug, Clone, Default)]
pub(crate) struct Str {
    pub text: String,
    pub runs: Vec<(u16, u16)>,
}

#[derive(Debug, Clone)]
pub(crate) enum Value {
    Empty,
    Num(f64),
    Sst(u32),
    Text(String),
    Bool(bool),
    Error(u8),
    Formula(Box<Formula>),
}

#[derive(Debug, Clone)]
pub(crate) struct Formula {
    pub text: Option<String>,
    pub result: Value,
    /// Base cell of a shared or array formula (PtgExp) not resolved yet.
    pub exp: Option<(u16, u16)>,
    /// Range of an array formula, in its top-left cell.
    pub matrix: Option<[u16; 4]>,
}

#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub f: u16,
    pub c: u16,
    pub xf: u16,
    pub v: Value,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Row {
    pub height: f64,
    /// Height set by hand (otherwise Excel fits it to the content).
    pub own: bool,
    pub hidden: bool,
    pub xf: Option<u16>,
    pub level: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Column {
    pub de: u16,
    pub a: u16,
    pub width: f64,
    pub xf: u16,
    pub hidden: bool,
    pub fitted: bool,
    pub level: u8,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Link {
    /// First row, last, first column, last.
    pub range: [u16; 4],
    pub url: Option<String>,
    pub location: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Page {
    pub margins: [Option<f64>; 4],
    pub paper: Option<u16>,
    pub scale: Option<u16>,
    pub horizontal: bool,
    /// The number of the first page, if it is not to follow.
    pub first_number: Option<u16>,
    pub over_then_down: bool,
    /// The comments: where they are shown, or after the sheet.
    pub notes: Option<&'static str>,
    pub fit: bool,
    pub fitting: (u16, u16),
    pub header: String,
    pub footer: String,
    /// Header and footer of the even pages and of the first one, if they have their own.
    pub even: Option<(String, String)>,
    pub first: Option<(String, String)>,
    /// From the edge of the paper to the header and to the footer, in inches.
    pub area_margins: Option<(f64, f64)>,
    pub gridlines: bool,
    /// The letters of the columns and the numbers of the rows.
    pub headings: bool,
    pub centered: (bool, bool),
    /// Rows and columns that start a page.
    pub breaks: [Vec<u16>; 2],
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Sheet {
    pub name: String,
    /// 0 visible, 1 hidden, 2 very hidden.
    pub state: u8,
    pub kind: u8,
    pub pos: u32,
    pub cells: Vec<Cell>,
    pub rows: HashMap<u16, Row>,
    pub columns: Vec<Column>,
    pub merged: Vec<[u16; 4]>,
    pub links: Vec<Link>,
    /// Cell, author and text.
    pub notes: Vec<(u16, u16, String, Str)>,
    /// The cells whose note is always shown.
    pub shown_notes: std::collections::HashSet<(u16, u16)>,
    /// Frozen rows and columns.
    pub panel: Option<(u16, u16)>,
    pub no_gridlines: bool,
    pub right_to_left: bool,
    pub selected: bool,
    pub zoom: Option<u16>,
    pub default_width: Option<f64>,
    pub base_width: Option<u16>,
    pub default_height: Option<f64>,
    pub page: Page,
    pub filter: Option<[u16; 4]>,
    /// What it lets through, already as XLSX.
    pub criteria: String,
    pub tab: Option<u32>,
    pub drawing: objects::Drawing,
    /// Conditional formats and validations, already as XLSX.
    pub conditional: Vec<String>,
    pub validations: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Name {
    pub name: String,
    /// Sheet (0-based) if it is local.
    pub sheet: Option<u16>,
    pub hidden: bool,
    pub function: bool,
    pub formula: Option<String>,
    rgce: Vec<u8>,
    extra: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Workbook {
    pub biff8: bool,
    pub f1904: bool,
    pub fonts: Vec<Font>,
    pub formats: Vec<(u16, String)>,
    pub xfs: Vec<Xf>,
    pub palette: Vec<u32>,
    pub sst: Vec<Str>,
    pub sheets: Vec<Sheet>,
    pub names: Vec<Name>,
    /// External references (XTI): workbook, first and last sheet.
    pub externals: Vec<(u16, i16, i16)>,
    /// Referenced workbooks: is it this same one?, is it add-ins?, external names.
    pub workbooks: Vec<(bool, bool, Vec<String>)>,
    pub active: u16,
    /// Sheet names, for the formulas (the sheets are read outside `sheets`).
    pub sheet_names: Vec<String>,
    pub warnings: Vec<String>,
    /// Drawing of the whole workbook: its pictures.
    pub art: Vec<u8>,
    /// Differential formats, already as XLSX.
    pub dxfs: Vec<String>,
    /// Formulas that could not be translated and stay as values.
    pub untranslated: usize,
}

impl Workbook {
    pub fn warning(&mut self, a: &str) {
        if !self.warnings.iter().any(|x| x == a) {
            self.warnings.push(a.into());
        }
    }
    /// RGB colour of a palette index; `None` is automatic.
    pub fn color(&self, i: u16) -> Option<u32> {
        const BASE: [u32; 8] = [0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF];
        match i {
            0..=7 => Some(BASE[i as usize]),
            8..=63 => self.palette.get(i as usize - 8).copied(),
            _ => None,
        }
    }
    /// BIFF string: in BIFF8 with its options byte (UTF-16 or Latin-1); in BIFF5, single-byte.
    fn string(&self, l: &mut L, len16: bool) -> Option<String> {
        let n = if len16 { l.u16()? as usize } else { l.u8()? as usize };
        self.chars(l, n)
    }
    fn chars(&self, l: &mut L, n: usize) -> Option<String> {
        if self.biff8 {
            let op = l.u8()?;
            l.chars(n, op & 1 != 0)
        } else {
            Some(cp1252(l.bytes(n)?))
        }
    }
}

pub(crate) const PALETTE: [u32; 56] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080,
    0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080,
    0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, 0x00CCFF,
    0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00,
    0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399,
    0x333333,
];

/// Reads a character string split into chunks (record and its CONTINUEs). When it jumps to a
/// new chunk in the middle of the characters, the new chunk starts with its own options byte.
struct Pieces<'a> {
    s: Vec<&'a [u8]>,
    i: usize,
    p: usize,
}
impl<'a> Pieces<'a> {
    fn byte(&mut self) -> Option<u8> {
        loop {
            let s = self.s.get(self.i)?;
            if let Some(&v) = s.get(self.p) {
                self.p += 1;
                return Some(v);
            }
            self.i += 1;
            self.p = 0;
        }
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([self.byte()?, self.byte()?, self.byte()?, self.byte()?]))
    }
    fn skip(&mut self, mut n: usize) -> Option<()> {
        while n > 0 {
            let s = self.s.get(self.i)?;
            let k = n.min(s.len() - self.p.min(s.len()));
            if k == 0 {
                self.i += 1;
                self.p = 0;
                continue;
            }
            self.p += k;
            n -= k;
        }
        Some(())
    }
    fn chars(&mut self, mut n: usize, mut widths: bool) -> Option<String> {
        let mut o = String::with_capacity(n.min(4096));
        let mut u = vec![];
        while n > 0 {
            let s = self.s.get(self.i)?;
            let width = if widths { 2 } else { 1 };
            let fit = (s.len() - self.p.min(s.len())) / width;
            if fit == 0 {
                self.i += 1;
                let s = self.s.get(self.i)?;
                widths = s.first()? & 1 != 0;
                self.p = 1;
                continue;
            }
            let k = fit.min(n);
            let b = &s[self.p..self.p + k * width];
            if widths {
                u.extend(b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
            } else {
                // Whatever was in UTF-16 before is flushed first, to keep the order.
                o.extend(char::decode_utf16(u.drain(..)).map(|c| c.unwrap_or('\u{FFFD}')));
                o.extend(b.iter().map(|&c| c as char));
            }
            self.p += k * width;
            n -= k;
        }
        o.extend(char::decode_utf16(u.drain(..)).map(|c| c.unwrap_or('\u{FFFD}')));
        Some(o)
    }
}

/// SST: shared strings, with their formatting runs and the extended data (phonetic) skipped.
fn read_sst(d: &[u8], content: Vec<&[u8]>) -> Vec<Str> {
    let total = u32_(d, 4) as usize;
    let mut s = vec![d.get(8..).unwrap_or(&[])];
    s.extend(content);
    let cap: usize = s.iter().map(|s| s.len()).sum::<usize>() / 3 + 1;
    let mut t = Pieces { s, i: 0, p: 0 };
    let mut o = Vec::with_capacity(total.min(cap));
    for _ in 0..total.min(cap) {
        let r = (|| {
            let n = t.u16()? as usize;
            let op = t.byte()?;
            let n_runs = if op & 8 != 0 { t.u16()? as usize } else { 0 };
            let ext = if op & 4 != 0 { t.u32()? as usize } else { 0 };
            let text = t.chars(n, op & 1 != 0)?;
            let mut runs = Vec::with_capacity(n_runs.min(1024));
            for _ in 0..n_runs {
                runs.push((t.u16()?, t.u16()?));
            }
            t.skip(ext)?;
            Some(Str { text, runs })
        })();
        match r {
            Some(c) => o.push(c),
            None => break,
        }
    }
    o
}

pub(crate) fn rk(v: u32) -> f64 {
    let x = if v & 2 != 0 { (v as i32 >> 2) as f64 } else { f64::from_bits(((v & 0xFFFF_FFFC) as u64) << 32) };
    if v & 1 != 0 {
        x / 100.
    } else {
        x
    }
}

pub(crate) fn read(w: &[u8]) -> Result<Workbook, String> {
    let mut it = Records::new(w);
    let Some((t, d)) = it.next() else { return Err("El libro de Excel está vacío.".into()) };
    if t != 0x0809 {
        return Err("Es una hoja de Excel anterior a Excel 95: RustyOffice no sabe abrirla.".into());
    }
    let mut l = Workbook { biff8: u16_(d, 0) >= 0x0600, palette: PALETTE.to_vec(), ..Default::default() };
    if u16_(d, 0) < 0x0500 {
        return Err("Es una hoja de Excel anterior a Excel 95: RustyOffice no sabe abrirla.".into());
    }
    let mut cp = 1252u16;
    while let Some((t, d)) = it.next() {
        let mut r = L::new(d);
        match t {
            0x000A => break,
            0x002F => return Err(crate::ENCRYPTED_MSG.into()),
            0x0022 => l.f1904 = u16_(d, 0) == 1,
            0x0042 => cp = u16_(d, 0),
            0x003D => l.active = u16_(d, 10),
            0x0031 => {
                let f = (|| {
                    let height = r.u16()?;
                    let g = r.u16()?;
                    let color = r.u16()?;
                    let weight = r.u16()?;
                    let position = r.u16()?;
                    let underline = r.u8()?;
                    r.skip(3)?;
                    let name = l.string(&mut r, false).unwrap_or_default();
                    Some(Font {
                        height,
                        italic: g & 2 != 0,
                        strike: g & 8 != 0,
                        bold: weight >= 600,
                        color,
                        position,
                        underline,
                        name,
                    })
                })();
                l.fonts.push(f.unwrap_or_default());
                // Index 4 does not exist in BIFF: it is filled in so the others line up.
                if l.fonts.len() == 4 {
                    l.fonts.push(Font::default());
                }
            }
            0x041E | 0x001E => {
                let id = r.u16().unwrap_or(0);
                let c = l.string(&mut r, l.biff8);
                if let Some(c) = c {
                    l.formats.push((id, c));
                }
            }
            0x00E0 => l.xfs.push(if l.biff8 { xf8(d) } else { xf5(d) }),
            0x0092 => {
                let n = u16_(d, 0) as usize;
                for k in 0..n.min(56) {
                    let c = d.get(2 + 4 * k..6 + 4 * k).unwrap_or(&[0, 0, 0, 0]);
                    l.palette[k] = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
                }
            }
            0x0085 if l.sheets.len() < MAX_SHEETS => {
                let pos = r.u32().unwrap_or(0);
                let state = r.u8().unwrap_or(0) & 3;
                let kind = r.u8().unwrap_or(0);
                let name = l.string(&mut r, false).unwrap_or_default();
                l.sheets.push(Sheet { name, state, kind, pos, ..Default::default() });
            }
            0x00FC => {
                let c = it.continuations();
                l.sst = read_sst(d, c);
            }
            0x0018 => {
                if let Some(n) = name(&l, d) {
                    l.names.push(n)
                }
            }
            0x0017 if l.biff8 => {
                let n = r.u16().unwrap_or(0);
                for _ in 0..n {
                    let (Some(a), Some(b), Some(c)) = (r.u16(), r.i16(), r.i16()) else { break };
                    l.externals.push((a, b, c));
                }
            }
            0x01AE => {
                let m = u16_(d, 2);
                l.workbooks.push((m == 0x0401, m == 0x3A01, vec![]));
            }
            0x0023 => {
                let mut r = L::at(d, 6);
                let n = l.string(&mut r, false).unwrap_or_default();
                if let Some(b) = l.workbooks.last_mut() {
                    b.2.push(n);
                } else {
                    l.workbooks.push((false, true, vec![n]));
                }
            }
            0x00EB => {
                l.art.extend_from_slice(d);
                it.continuations().iter().for_each(|c| l.art.extend_from_slice(c));
            }
            _ => {}
        }
    }
    if !matches!(cp, 1200 | 1252 | 367 | 0x8001) && !l.biff8 {
        l.warning("algunos caracteres pueden salir mal (página de códigos antigua)");
    }
    if l.sheets.is_empty() {
        return Err("El libro de Excel no tiene hojas.".into());
    }
    l.sheet_names = l.sheets.iter().map(|h| h.name.clone()).collect();
    // Formulas of the names: the sheets and external references are known by now.
    for i in 0..l.names.len() {
        let n = &l.names[i];
        let f = formula::translate(&l, &n.rgce, &n.extra, (0, 0), true);
        l.names[i].formula = f;
    }
    let mut sheets = std::mem::take(&mut l.sheets);
    for (i, h) in sheets.iter_mut().enumerate() {
        match h.kind {
            0 => read_sheet(&mut l, w, h, i as u16),
            2 => {
                let mut it = Records::at(w, h.pos as usize);
                let c = it.next().filter(|r| r.0 == 0x0809).and_then(|_| chart::read(&l, &mut it));
                match c {
                    Some(c) => {
                        c.warnings.iter().for_each(|a| l.warning(a));
                        h.drawing = objects::Drawing::whole(c);
                    }
                    None => l.warning("alguna hoja de gráfico no se pudo leer"),
                }
            }
            6 => l.warning("las macros no se ejecutan ni se conservan"),
            _ => l.warning("las hojas de macros antiguas no se traducen"),
        }
    }
    l.sheets = sheets;
    if l.untranslated > 0 {
        let a = format!("{} fórmulas no se pudieron traducir y se quedan como valor", l.untranslated);
        l.warning(&a);
    }
    Ok(l)
}

fn name(l: &Workbook, d: &[u8]) -> Option<Name> {
    let g = u16_(d, 0);
    let n = *d.get(3)? as usize;
    let cce = u16_(d, 4) as usize;
    let itab = u16_(d, 8);
    let mut r = L::at(d, 14);
    let text = if l.biff8 { l.chars(&mut r, n)? } else { cp1252(r.bytes(n)?) };
    let text = if g & 0x20 != 0 {
        let c = text.chars().next().map_or(0xFF, |c| c as u32);
        const INTERNAL: [&str; 14] = [
            "Consolidate_Area", "Auto_Open", "Auto_Close", "Extract", "Database", "Criteria", "Print_Area",
            "Print_Titles", "Recorder", "Data_Form", "Auto_Activate", "Auto_Deactivate", "Sheet_Title",
            "_FilterDatabase",
        ];
        format!("_xlnm.{}", INTERNAL.get(c as usize).copied().unwrap_or("Desconocido"))
    } else {
        text
    };
    let rgce = r.bytes(cce).unwrap_or(&[]).to_vec();
    let extra = d.get(r.p..).unwrap_or(&[]).to_vec();
    Some(Name {
        name: text,
        sheet: (itab > 0).then(|| itab - 1),
        hidden: g & 1 != 0,
        function: g & 0x0E != 0,
        formula: None,
        rgce,
        extra,
    })
}

/// Those of a filter that only say what is hidden.
pub(crate) const FILTERS: &str = "Algún filtro no se traduce: las filas que oculta siguen ocultas";
/// The colour of the tab: as it is, or the nearest of the palette.
fn tab(l: &Workbook, d: &[u8]) -> Option<u32> {
    if u32_(d, 12) >= 40 && u32_(d, 24) == 2 {
        let c = d.get(28..31)?;
        return Some((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32);
    }
    l.color(u16_(d, 16) & 0x7F)
}

fn xf8(d: &[u8]) -> Xf {
    let g = u16_(d, 4);
    let a = *d.get(6).unwrap_or(&0);
    let s = *d.get(8).unwrap_or(&0);
    let b1 = u32_(d, 10);
    let b2 = u32_(d, 14);
    let f = u16_(d, 18);
    let side = |e: u32, c: u32| ((e & 0xF) as u8, (c & 0x7F) as u16);
    Xf {
        font: u16_(d, 0),
        format: u16_(d, 2),
        locked: g & 1 != 0,
        hidden: g & 2 != 0,
        h: a & 7,
        fitting: a & 8 != 0,
        v: (a >> 4) & 7,
        rotation: *d.get(7).unwrap_or(&0),
        indent: s & 0xF,
        shrink: s & 0x10 != 0,
        borders: Borders {
            sides: [
                side(b1, b1 >> 16),
                side(b1 >> 4, b1 >> 23),
                side(b1 >> 8, b2),
                side(b1 >> 12, b2 >> 7),
                side(b2 >> 21, b2 >> 14),
            ],
            diagonal: (b1 >> 30) as u8,
        },
        pattern: (b2 >> 26) as u8,
        in_front: f & 0x7F,
        behind: (f >> 7) & 0x7F,
    }
}

fn xf5(d: &[u8]) -> Xf {
    let g = u16_(d, 4);
    let a = *d.get(6).unwrap_or(&0);
    let o = *d.get(7).unwrap_or(&0) & 3;
    let c1 = u32_(d, 8);
    let c2 = u32_(d, 12);
    let side = |e: u32, c: u32| ((e & 7) as u8, (c & 0x7F) as u16);
    Xf {
        font: u16_(d, 0),
        format: u16_(d, 2),
        locked: g & 1 != 0,
        hidden: g & 2 != 0,
        h: a & 7,
        fitting: a & 8 != 0,
        v: (a >> 4) & 7,
        rotation: [0, 255, 90, 180][o as usize],
        borders: Borders {
            sides: [side(c2 >> 3, c2 >> 16), side(c2 >> 6, c2 >> 23), side(c2, c2 >> 9), side(c1 >> 22, c1 >> 25), (0, 0)],
            diagonal: 0,
        },
        pattern: ((c1 >> 16) & 0x3F) as u8,
        in_front: (c1 & 0x7F) as u16,
        behind: ((c1 >> 7) & 0x7F) as u16,
        ..Default::default()
    }
}

/// Reads a string from a record: XLUnicodeString in BIFF8, 16-bit length and bytes in BIFF5.
fn text(l: &Workbook, d: &[u8], p: usize) -> String {
    l.string(&mut L::at(d, p), true).unwrap_or_default()
}

/// Hyperlink (HLINK): range, and the link object with its optional fields.
fn link(d: &[u8]) -> Option<Link> {
    let mut r = L::new(d);
    let range = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
    r.skip(16 + 4)?;
    let g = r.u32()?;
    let string = |r: &mut L| -> Option<String> {
        let n = r.u32()? as usize;
        let s = r.chars(n.min(r.remaining() / 2), true)?;
        Some(s.trim_end_matches('\0').to_string())
    };
    let mut e = Link { range, ..Default::default() };
    if g & 0x10 != 0 {
        string(&mut r)?;
    }
    if g & 0x80 != 0 {
        string(&mut r)?;
    }
    if g & 1 != 0 {
        if g & 0x100 != 0 {
            e.url = Some(string(&mut r)?);
        } else {
            let clsid = r.bytes(16)?;
            const URL: [u8; 16] = [0xE0, 0xC9, 0xEA, 0x79, 0xF9, 0xBA, 0xCE, 0x11, 0x8C, 0x82, 0x00, 0xAA, 0x00, 0x4B, 0xA9, 0x0B];
            const FILE_MONIKER: [u8; 16] = [3, 3, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
            if clsid == URL {
                let n = r.u32()? as usize;
                let b = r.bytes(n.min(r.remaining()))?;
                let u = crate::reading::utf16(&b[..b.len() & !1]);
                e.url = Some(u.split('\0').next().unwrap_or("").to_string());
            } else if clsid == FILE_MONIKER {
                let top = r.u16()? as usize;
                let n = r.u32()? as usize;
                let ansi = cp1252(r.bytes(n)?);
                r.skip(2 + 2 + 16 + 4)?;
                let mut path = ansi.trim_end_matches('\0').to_string();
                if r.u32()? > 0 {
                    let n = r.u32()? as usize;
                    r.skip(2)?;
                    path = crate::reading::utf16(r.bytes(n)?);
                }
                e.url = Some(format!("{}{}", "../".repeat(top.min(32)), path.replace('\\', "/")));
            } else {
                return Some(e);
            }
        }
    }
    if g & 8 != 0 {
        e.location = Some(string(&mut r)?);
    }
    Some(e)
}

/// Text of a text box (TXO): its CONTINUEs carry the characters with their options byte.
fn txo_text(d: &[u8], content: &[&[u8]]) -> Str {
    let mut n = u16_(d, 10) as usize;
    let mut o = String::new();
    let mut last = None;
    for s in content {
        if n == 0 {
            last = Some(s);
            break;
        }
        let Some(&op) = s.first() else { continue };
        let width = if op & 1 != 0 { 2 } else { 1 };
        let k = ((s.len() - 1) / width).min(n);
        let mut r = L::at(s, 1);
        o.push_str(&r.chars(k, width == 2).unwrap_or_default());
        n -= k;
    }
    // What comes after is where each font begins: eight bytes each, and one more at the end.
    let mut runs: Vec<(u16, u16)> = last.map_or(vec![], |s| s.chunks_exact(8).take(u16_(d, 12) as usize / 8).map(|b| (u16_(b, 0), u16_(b, 2))).collect());
    if o.contains("\r\n") {
        let u: Vec<u16> = o.encode_utf16().collect();
        let ends: Vec<usize> = u.windows(2).enumerate().filter(|w| w.1 == [13, 10]).map(|w| w.0 + 2).collect();
        for r in &mut runs {
            r.0 -= ends.partition_point(|e| *e <= r.0 as usize) as u16;
        }
    }
    Str { text: o.replace("\r\n", "\n").replace('\r', "\n"), runs }
}

fn read_sheet(l: &mut Workbook, w: &[u8], h: &mut Sheet, i: u16) {
    let mut it = Records::at(w, h.pos as usize);
    match it.next() {
        Some((0x0809, d)) if u16_(d, 2) == 0x0010 => {}
        Some((0x0809, _)) => {
            l.warning("las hojas de gráfico o de macros no se traducen");
            return;
        }
        _ => {
            l.warning("una hoja no se pudo leer");
            return;
        }
    }
    let biff8 = l.biff8;
    let mut depth = 0;
    let mut pending_text: Option<usize> = None;
    let mut shared: HashMap<(u16, u16), (Vec<u8>, Vec<u8>)> = HashMap::new();
    let mut matrices: HashMap<(u16, u16), ([u16; 4], Vec<u8>, Vec<u8>)> = HashMap::new();
    let mut objects: HashMap<u16, Str> = HashMap::new();
    let mut last_obj: Option<u16> = None;
    let mut conditional = rules::Conditional::default();
    // What the CONTINUE records that come now go on.
    let mut in_art = false;
    let mut notes = vec![];
    let mut default_height = None;
    let mut sorted = true;
    let mut last = (0u16, 0u16);
    let mut push_cell = |h: &mut Sheet, c: Cell| {
        if (c.f, c.c) < last {
            sorted = false;
        }
        last = (c.f, c.c);
        h.cells.push(c);
    };
    while let Some((t, d)) = it.next() {
        if t == 0x0809 {
            if u16_(d, 2) == 0x0020 && h.drawing.objects.last().is_some_and(|o| o.chart.is_none()) {
                match chart::read(l, &mut it) {
                    Some(c) => {
                        c.warnings.iter().for_each(|a| l.warning(a));
                        if let Some(o) = h.drawing.objects.last_mut() {
                            o.chart = Some(Box::new(c));
                        }
                    }
                    None => l.warning("algún gráfico no se pudo leer"),
                }
                continue;
            }
            depth += 1;
            continue;
        }
        if t == 0x000A {
            if depth == 0 {
                break;
            }
            depth -= 1;
            continue;
        }
        if depth > 0 {
            continue;
        }
        let (f, c, xf) = (u16_(d, 0), u16_(d, 2), u16_(d, 4));
        if t != 0x0207 && t != 0x04BC && t != 0x0221 && t != 0x003C {
            pending_text = None;
        }
        if t != 0x003C {
            in_art = matches!(t, 0x00EC | 0x005D) && biff8;
        }
        match t {
            0x00EC => h.drawing.art.extend_from_slice(d),
            0x003C if in_art => h.drawing.art.extend_from_slice(d),
            0x007F => {
                let mut b = d.to_vec();
                it.continuations().iter().for_each(|c| b.extend_from_slice(c));
                if let Some(o) = h.drawing.objects.last_mut().filter(|o| o.kind == 8) {
                    o.picture = objects::bitmap(&b);
                }
            }
            0x0201 => push_cell(h, Cell { f, c, xf, v: Value::Empty }),
            0x00BE => {
                let n = d.len().saturating_sub(6) / 2;
                for k in 0..n {
                    push_cell(h, Cell { f, c: c.saturating_add(k as u16), xf: u16_(d, 4 + 2 * k), v: Value::Empty });
                }
            }
            0x0203 => {
                let v = L::at(d, 6).f64().unwrap_or(0.);
                push_cell(h, Cell { f, c, xf, v: Value::Num(v) })
            }
            0x027E => push_cell(h, Cell { f, c, xf, v: Value::Num(rk(u32_(d, 6))) }),
            0x00BD => {
                let n = d.len().saturating_sub(6) / 6;
                for k in 0..n {
                    let p = 4 + 6 * k;
                    push_cell(h, Cell { f, c: c.saturating_add(k as u16), xf: u16_(d, p), v: Value::Num(rk(u32_(d, p + 2))) });
                }
            }
            0x00FD => push_cell(h, Cell { f, c, xf, v: Value::Sst(u32_(d, 6)) }),
            0x0204 | 0x00D6 => {
                let s = text(l, d, 6);
                push_cell(h, Cell { f, c, xf, v: Value::Text(s) })
            }
            0x0205 => {
                let b = *d.get(6).unwrap_or(&0);
                let v = if d.get(7) == Some(&1) { Value::Error(b) } else { Value::Bool(b != 0) };
                push_cell(h, Cell { f, c, xf, v })
            }
            0x0006 => {
                let val = d.get(6..14).unwrap_or(&[0; 8]);
                let result = if val[6..8] == [0xFF, 0xFF] {
                    match val[0] {
                        0 => Value::Text(String::new()),
                        1 => Value::Bool(val[2] != 0),
                        2 => Value::Error(val[2]),
                        _ => Value::Text(String::new()),
                    }
                } else {
                    Value::Num(f64::from_le_bytes(val.try_into().unwrap_or([0; 8])))
                };
                let cce = u16_(d, 20) as usize;
                let rgce = d.get(22..22 + cce).unwrap_or(&[]);
                let extra = d.get(22 + cce..).unwrap_or(&[]);
                let mut fo = Formula { text: None, result, exp: None, matrix: None };
                if rgce.first() == Some(&0x01) && rgce.len() >= 5 {
                    fo.exp = Some((u16_(rgce, 1), u16_(rgce, 3)));
                } else if rgce.first() == Some(&0x02) {
                    // Data table (what-if): value only.
                } else {
                    fo.text = formula::translate(l, rgce, extra, (f, c), false);
                    if fo.text.is_none() {
                        l.untranslated += 1;
                    }
                }
                let wait = val[6..8] == [0xFF, 0xFF] && val[0] == 0;
                push_cell(h, Cell { f, c, xf, v: Value::Formula(Box::new(fo)) });
                if wait {
                    pending_text = Some(h.cells.len() - 1);
                }
            }
            0x0207 => {
                if let Some(i) = pending_text.take() {
                    let s = text(l, d, 0);
                    if let Some(Value::Formula(fo)) = h.cells.get_mut(i).map(|c| &mut c.v) {
                        fo.result = Value::Text(s);
                    }
                }
            }
            0x04BC => {
                let cce = u16_(d, 8) as usize;
                let rgce = d.get(10..10 + cce).unwrap_or(&[]).to_vec();
                let extra = d.get(10 + cce..).unwrap_or(&[]).to_vec();
                shared.insert((u16_(d, 0), *d.get(4).unwrap_or(&0) as u16), (rgce, extra));
            }
            0x0221 => {
                let r = [u16_(d, 0), u16_(d, 2), *d.get(4).unwrap_or(&0) as u16, *d.get(5).unwrap_or(&0) as u16];
                let cce = u16_(d, 12) as usize;
                let rgce = d.get(14..14 + cce).unwrap_or(&[]).to_vec();
                let extra = d.get(14 + cce..).unwrap_or(&[]).to_vec();
                matrices.insert((r[0], r[2]), (r, rgce, extra));
            }
            0x0208 => {
                let height = u16_(d, 6);
                let g = u32_(d, 12);
                h.rows.insert(
                    f,
                    Row {
                        height: (height & 0x7FFF) as f64 / 20.,
                        own: g & 0x40 != 0,
                        hidden: g & 0x20 != 0,
                        xf: (g & 0x80 != 0).then_some(((g >> 16) & 0xFFF) as u16),
                        level: (g & 7) as u8,
                    },
                );
            }
            0x007D => {
                let g = u16_(d, 8);
                h.columns.push(Column {
                    de: f.min(255),
                    a: c.min(255),
                    width: u16_(d, 4) as f64 / 256.,
                    xf: u16_(d, 6),
                    hidden: g & 1 != 0,
                    // Nobody gave it by hand, or it is what its cells need.
                    fitted: g & 2 == 0 || g & 4 != 0,
                    level: ((g >> 8) & 7) as u8,
                });
            }
            0x0055 => h.base_width = Some(f),
            0x0099 => h.default_width = Some(f as f64 / 256.),
            0x0225 => default_height = Some(c as f64 / 20.),
            0x00E5 => {
                let n = (f as usize).min(d.len().saturating_sub(2) / 8);
                for k in 0..n {
                    let p = 2 + 8 * k;
                    h.merged.push([u16_(d, p), u16_(d, p + 2), u16_(d, p + 4), u16_(d, p + 6)]);
                }
            }
            0x023E => {
                let g = f;
                h.no_gridlines = g & 2 == 0;
                h.right_to_left = g & 0x40 != 0;
                h.selected = g & 0x200 != 0;
                if g & 8 != 0 {
                    h.panel = Some((0, 0));
                }
                if biff8 && d.len() >= 14 && u16_(d, 12) > 0 && u16_(d, 12) != 100 {
                    h.zoom = Some(u16_(d, 12));
                }
            }
            0x0041 => {
                // x: columns to the left; y: rows above.
                if h.panel.is_some() {
                    h.panel = Some((f, c));
                }
            }
            0x01B8 => {
                if let Some(e) = link(d) {
                    if e.url.is_some() || e.location.is_some() {
                        h.links.push(e);
                    }
                }
            }
            0x0800 => {
                let s = crate::reading::utf16(d.get(10..).unwrap_or(&[]));
                let r = [u16_(d, 2), u16_(d, 4), u16_(d, 6), u16_(d, 8)];
                if let Some(e) = h.links.iter_mut().rev().find(|e| e.range == r) {
                    e.note = Some(s.trim_end_matches('\0').to_string());
                }
            }
            0x005D => {
                // First subrecord: ftCmo, with the object type and its number.
                last_obj = Some(u16_(d, 6));
                h.drawing.add(d, biff8);
            }
            0x01B6 => {
                let content = it.continuations();
                if let Some(id) = last_obj.take() {
                    let t = txo_text(d, &content);
                    if let Some(o) = h.drawing.objects.last_mut().filter(|o| o.kind != 0x19) {
                        o.text = t.text.clone();
                    }
                    objects.insert(id, t);
                }
            }
            0x001C => {
                if biff8 {
                    if u16_(d, 4) & 2 != 0 {
                        h.shown_notes.insert((f, c));
                    }
                    let mut r = L::at(d, 8);
                    let author = l.string(&mut r, true).unwrap_or_default();
                    notes.push((f, c, u16_(d, 6), author));
                } else if f != 0xFFFF {
                    let n = u16_(d, 4) as usize;
                    let s = cp1252(d.get(6..6 + n).unwrap_or(&[]));
                    h.notes.push((f, c, String::new(), Str { text: s, runs: vec![] }));
                }
            }
            0x0026..=0x0029 => h.page.margins[(t - 0x26) as usize] = L::new(d).f64().filter(|m| (0. ..100.).contains(m)),
            0x00A1 => {
                let g = u16_(d, 10);
                if g & 4 == 0 {
                    h.page.paper = Some(f).filter(|&p| p > 0);
                    h.page.scale = Some(c).filter(|&e| (10..=400).contains(&e) && e != 100);
                    h.page.horizontal = g & 2 == 0 && g & 0x40 == 0;
                }
                h.page.first_number = (g & 0x80 != 0).then(|| u16_(d, 4));
                h.page.over_then_down = g & 1 != 0;
                h.page.notes = (g & 0x20 != 0).then_some(if g & 0x200 != 0 { "atEnd" } else { "asDisplayed" });
                h.page.fitting = (u16_(d, 6), u16_(d, 8));
                let mut m = L::new(d.get(16..).unwrap_or(&[]));
                let mut inches = || m.f64().filter(|v| (0. ..50.).contains(v));
                h.page.area_margins = inches().zip(inches());
            }
            // SETUP always carries width and height, but they only apply if WSBOOL asks for fit to page.
            0x0081 => h.page.fit = f & 0x100 != 0,
            0x0014 | 0x0015 if !d.is_empty() => {
                let s = l.string(&mut L::new(d), biff8).unwrap_or_default();
                if t == 0x14 {
                    h.page.header = s
                } else {
                    h.page.footer = s
                }
            }
            0x002A => h.page.headings = f == 1,
            0x002B => h.page.gridlines = f == 1,
            0x0083 => h.page.centered.0 = f == 1,
            0x0084 => h.page.centered.1 = f == 1,
            // BIFF8 also gives from where to where in the other direction.
            0x001A | 0x001B => {
                let step = if biff8 { 6 } else { 2 };
                h.page.breaks[(t == 0x1A) as usize] = d.get(2..).unwrap_or(&[]).chunks_exact(step).take(f as usize).map(|b| u16_(b, 0)).filter(|b| *b > 0).collect();
            }
            // After its header and a GUID: what is different, four lengths and the texts that have one.
            0x089C if d.len() >= 38 => {
                let mut r = L::new(&d[38..]);
                let mut text = |k: usize| if u16_(d, 30 + 2 * k) > 0 { l.string(&mut r, true).unwrap_or_default() } else { String::new() };
                let [a, b, c, e] = std::array::from_fn(&mut text);
                let own = u16_(d, 28);
                h.page.even = (own & 1 != 0).then_some((a, b));
                h.page.first = (own & 2 != 0).then_some((c, e));
            }
            0x009E => match crate::filters::of_biff8(d, biff8) {
                Some(x) => h.criteria.push_str(&x),
                None => l.warning(FILTERS),
            },
            // The filters of later versions: several values, colours, dates.
            0x087E => l.warning(FILTERS),
            0x0862 => h.tab = tab(l, d),
            0x01B0 => conditional.start(d),
            0x01B1 => match conditional.rule(l, d) {
                Some(x) => h.conditional.push(x),
                None => l.warning("algún formato condicional no se traduce"),
            },
            0x087A => l.warning("algún formato condicional no se traduce"),
            0x01BE => match rules::validation(l, d) {
                Some(x) => h.validations.push(x),
                None => l.warning("alguna validación de datos no se traduce"),
            },
            0x0012 if f == 1 => l.warning("la protección de la hoja no se conserva"),
            _ => {}
        }
    }
    h.default_height = default_height;
    for (f, c, id, author) in notes {
        let t = objects.remove(&id).unwrap_or_default();
        h.notes.push((f, c, author, t));
    }
    // Shared and array formulas: their definition comes after the first cell.
    for k in 0..h.cells.len() {
        let (f, c) = (h.cells[k].f, h.cells[k].c);
        let Value::Formula(fo) = &mut h.cells[k].v else { continue };
        let Some(e) = fo.exp.take() else { continue };
        if let Some((rgce, extra)) = shared.get(&e) {
            fo.text = formula::translate(l, rgce, extra, (f, c), false);
        } else if let Some((r, rgce, extra)) = matrices.get(&e) {
            if (f, c) == e {
                fo.text = formula::translate(l, rgce, extra, (f, c), false);
                fo.matrix = Some(*r);
            } else {
                continue;
            }
        } else {
            continue;
        }
        if fo.text.is_none() {
            l.untranslated += 1;
        }
    }
    if !sorted {
        h.cells.light_sort_by_key(|c| (c.f, c.c));
    }
    // A repeated cell keeps the last one.
    h.cells.dedup_by(|b, a| {
        let same = a.f == b.f && a.c == b.c;
        if same {
            std::mem::swap(a, b);
        }
        same
    });
    // The autofilter is the sheet's hidden _FilterDatabase name.
    if let Some(n) = l.names.iter().find(|n| n.name == "_xlnm._FilterDatabase" && n.sheet == Some(i)) {
        h.filter = n.formula.as_deref().and_then(formula::range_of);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(o: &mut Vec<u8>, t: u16, d: &[u8]) {
        o.extend_from_slice(&t.to_le_bytes());
        o.extend_from_slice(&(d.len() as u16).to_le_bytes());
        o.extend_from_slice(d);
    }
    fn cell(f: u16, c: u16, xf: u16) -> Vec<u8> {
        [f.to_le_bytes(), c.to_le_bytes(), xf.to_le_bytes()].concat()
    }

    /// Minimal `Workbook` stream: the globals (with `global`) and one sheet with `spreadsheet`.
    fn workbook(version: u16, global: &[(u16, Vec<u8>)], sheet: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut o = vec![];
        reg(&mut o, 0x0809, &[version.to_le_bytes(), 5u16.to_le_bytes(), [0, 0], [0, 0]].concat());
        for (t, d) in global {
            reg(&mut o, *t, d);
        }
        let mut name = vec![4u8];
        if version == 0x0600 {
            name.push(0);
        }
        name.extend_from_slice(b"Uno");
        name[0] = 3;
        let p = o.len() + 4;
        reg(&mut o, 0x0085, &[&[0u8; 4][..], &[0, 0], &name].concat());
        reg(&mut o, 0x000A, &[]);
        let begin = o.len() as u32;
        o[p..p + 4].copy_from_slice(&begin.to_le_bytes());
        reg(&mut o, 0x0809, &[version.to_le_bytes(), 0x10u16.to_le_bytes(), [0, 0], [0, 0]].concat());
        for (t, d) in sheet {
            reg(&mut o, *t, d);
        }
        reg(&mut o, 0x000A, &[]);
        o
    }

    #[test]
    fn biff5_basic() {
        let mut label = cell(0, 0, 0);
        label.extend_from_slice(&[5, 0, b'A', 0xF1, b'o', b' ', 0x80]);
        let mut num = cell(0, 1, 0);
        num.extend_from_slice(&2.5f64.to_le_bytes());
        // =B1+1 with a BIFF5 relative reference (16-bit row with flags and 8-bit column).
        let mut f = cell(0, 2, 0);
        f.extend_from_slice(&3.5f64.to_le_bytes());
        f.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let rgce = [0x44, 0, 0xC0, 1, 0x1E, 1, 0, 0x03];
        f.extend_from_slice(&(rgce.len() as u16).to_le_bytes());
        f.extend_from_slice(&rgce);
        let w = workbook(0x0500, &[], &[(0x0204, label), (0x0203, num), (0x0006, f)]);
        let l = read(&w).unwrap();
        assert!(!l.biff8);
        let h = &l.sheets[0];
        assert_eq!(h.name, "Uno");
        assert!(matches!(&h.cells[0].v, Value::Text(s) if s == "Año €"));
        let Value::Formula(fo) = &h.cells[2].v else { panic!() };
        assert_eq!(fo.text.as_deref(), Some("B1+1"));
        let c = output::xlsx(&l).unwrap();
        assert!(!c.bytes.is_empty());
    }

    #[test]
    fn what_a_sheet_says_of_its_printing() {
        let mut own = [[0u8; 28].to_vec(), vec![2, 0, 0, 0, 0, 0, 2, 0, 0, 0]].concat();
        own.extend([2, 0, 0, b'h', b'i']);
        let mut setup = vec![9, 0, 100, 0, 1, 0, 1, 0, 1, 0, 2, 0, 0, 0, 0, 0];
        setup.extend([0.3f64, 0.4].iter().flat_map(|v| v.to_le_bytes()));
        let sheet = [(0x0204, [cell(0, 0, 0), vec![1, 0, 0, b'x']].concat()), (0x001B, vec![1, 0, 30, 0, 0, 0, 255, 0]), (0x0083, vec![1, 0]), (0x002A, vec![1, 0]), (0x002B, vec![1, 0]), (0x00A1, setup), (0x0014, vec![1, 0, 0, b'h']), (0x089C, own)];
        let c = output::xlsx(&read(&workbook(0x0600, &[], &sheet)).unwrap()).unwrap();
        let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        for part in ["<brk id=\"30\" ", "horizontalCentered=\"1\" headings=\"1\"", "gridLines=\"1\"", "header=\"0.3\" footer=\"0.4\"", "differentFirst=\"1\"", "<firstHeader>hi</firstHeader>"] {
            assert!(x.contains(part), "{part}: {x}");
        }
        // LibreOffice writes the lists of ranges with parentheses.
        use output::printed_name as name;
        assert_eq!(name("_xlnm.Print_Titles", "(A!$A:$B,A!$1:$2)"), "A!$A:$B,A!$1:$2");
        assert_eq!((name("_xlnm.Print_Area", "A!$A$1:$B$2"), name("mine", "(A1,B2)"), name("_xlnm.Print_Area", "(A1):(B2)")), ("A!$A$1:$B$2", "(A1,B2)", "(A1):(B2)"));
        // Lengths that lie.
        for n in 0..12 {
            let _ = read(&workbook(0x0600, &[], &[(0x001B, vec![255; n]), (0x089C, vec![255; 30 + n])]));
        }
    }

    #[test]
    fn the_filters_the_tab_and_the_first_page() {
        let half = |kind: u8, sign: u8, v: [u8; 8]| [&[kind, sign][..], &v].concat();
        let none = [0u8; 10];
        let filter = |column: u16, flags: u16, a: &[u8], b: &[u8], text: &[u8]| (0x009E, [&column.to_le_bytes()[..], &flags.to_le_bytes(), a, b, text].concat());
        let text = |n: u8| [0, 0, 0, 0, n, 0, 0, 0];
        let sheet = [
            (0x0204, [cell(0, 0, 0), vec![7, 0, 0], b"_x0041_".to_vec()].concat()),
            (0x00A1, [vec![9, 0, 100, 0, 7, 0, 1, 0, 1, 0, 0x83, 0, 0, 0, 0, 0], vec![0; 18]].concat()),
            (0x0862, [vec![0x62, 8], vec![0; 10], vec![0x14, 0, 0, 0, 10, 0, 0, 0]].concat()),
            filter(0, 0, &half(4, 6, (-1.25f64).to_le_bytes()), &half(4, 1, 5.5f64.to_le_bytes()), &[]),
            filter(1, 1, &half(6, 2, text(2)), &half(6, 5, text(1)), &[0, b't', b'*', 1, 0xE9, 0]),
            filter(2, 0x1B0, &none, &none, &[]),
            filter(3, 0xCD0, &none, &none, &[]),
            filter(4, 0, &half(0x0C, 2, [0; 8]), &none, &[]),
            filter(5, 0, &half(0x0E, 5, [0; 8]), &none, &[]),
            filter(6, 0, &half(8, 2, [1, 0, 0, 0, 0, 0, 0, 0]), &none, &[]),
        ];
        let mut l = read(&workbook(0x0600, &[], &sheet)).unwrap();
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        l.sheets[0].filter = Some([0, 9, 0, 8]);
        let mut q = ooxml::Package::from_bytes(output::xlsx(&l).unwrap().bytes).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        for part in [
            "<sheetPr><tabColor rgb=\"FFFF0000\"/></sheetPr>",
            " firstPageNumber=\"7\" pageOrder=\"overThenDown\" useFirstPageNumber=\"1\"",
            "<filterColumn colId=\"0\"><customFilters and=\"1\"><customFilter operator=\"greaterThanOrEqual\" val=\"-1.25\"/><customFilter operator=\"lessThan\" val=\"5.5\"/></customFilters></filterColumn>",
            "<filterColumn colId=\"1\"><customFilters><customFilter val=\"t*\"/><customFilter operator=\"notEqual\" val=\"é\"/></customFilters></filterColumn>",
            "<filterColumn colId=\"2\"><top10 val=\"3\"/></filterColumn><filterColumn colId=\"3\"><top10 top=\"0\" percent=\"1\" val=\"25\"/></filterColumn>",
            "<filterColumn colId=\"4\"><filters blank=\"1\"/></filterColumn>",
            "<filterColumn colId=\"5\"><customFilters><customFilter operator=\"notEqual\" val=\" \"/></customFilters></filterColumn>",
            "<filterColumn colId=\"6\"><customFilters><customFilter val=\"TRUE\"/></customFilters></filterColumn></autoFilter>",
            // A text that is written as an escape, and is not.
            "_x005F_x0041_",
        ] {
            assert!(x.contains(part), "{part}: {x}");
        }
        for n in 0..30 {
            let _ = read(&workbook(0x0600, &[], &[(0x009E, vec![255; n]), (0x009E, vec![6; n]), (0x0862, vec![40; n])]));
        }
    }

    #[test]
    fn notes_that_are_shown_and_printed() {
        let note = |row: u8, flags: u8| (0x001C, [vec![row, 0, 0, 0, flags, 0, row, 0], vec![1, 0, 0, b'a', 0]].concat());
        for (flags, printed) in [(0x20u16, Some("asDisplayed")), (0x220, Some("atEnd")), (0x200, None)] {
            let setup = (0x00A1, [vec![9, 0, 100, 0, 1, 0, 1, 0, 1, 0], flags.to_le_bytes().to_vec(), vec![0; 20]].concat());
            let sheet = [(0x0204, [cell(0, 0, 0), vec![1, 0, 0, b'x']].concat()), setup, note(1, 2), note(2, 0)];
            let mut q = ooxml::Package::from_bytes(output::xlsx(&read(&workbook(0x0600, &[], &sheet)).unwrap()).unwrap().bytes).unwrap();
            let mut part = |p: &str| String::from_utf8(q.part(p).unwrap().to_vec()).unwrap();
            let x = part("xl/worksheets/sheet1.xml");
            assert_eq!(x.split("cellComments=\"").nth(1).and_then(|x| x.split('"').next()), printed, "{x}");
            let v = part("xl/drawings/vmlDrawing1.vml");
            assert!(v.matches("visibility:visible").count() == 1 && v.contains("<x:Row>1</x:Row><x:Column>0</x:Column><x:Visible/>"), "{v}");
        }
    }

    /// The letters of a note come after its text, in a record of their own.
    #[test]
    fn notes_keep_their_letters() {
        let font = |weight: u16, name: &[u8]| {
            let mut d: Vec<u8> = [160u16, 0, 0x7FFF, weight, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
            d.extend([0, 0, 0, 0, name.len() as u8, 0]);
            d.extend(name);
            (0x0031, d)
        };
        let mut obj = vec![0x15, 0, 0x12, 0, 0x19, 0, 1, 0];
        obj.resize(26, 0);
        let words = b"Ann:\r\nok";
        let mut txo = vec![0; 18];
        (txo[10], txo[12]) = (words.len() as u8, 24);
        let runs: Vec<u8> = [[0u16, 1, 0, 0], [6, 0, 0, 0], [words.len() as u16, 0, 0, 0]].iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let note = [&[2, 0, 1, 0, 0, 0, 1, 0, 3, 0, 0][..], b"Ann", &[0]].concat();
        for (cut, bold) in [(runs.len(), true), (0, false), (5, false)] {
            let sheet = [(0x005D, obj.clone()), (0x01B6, txo.clone()), (0x003C, [&[0], &words[..]].concat()), (0x003C, runs[..cut].to_vec()), (0x001C, note.clone())];
            let l = read(&workbook(0x0600, &[font(400, b"Arial"), font(700, b"Tahoma")], &sheet)).unwrap();
            let mut q = ooxml::Package::from_bytes(output::xlsx(&l).unwrap().bytes).unwrap();
            let name = q.names().find(|n| n.contains("comments")).unwrap().to_string();
            let x = String::from_utf8(q.part(&name).unwrap()).unwrap();
            assert!(x.contains("ref=\"B3\"") && x.contains("Ann:"), "{x}");
            let first = x.split("</r>").next().unwrap();
            assert_eq!(first.contains("<b/>") && first.contains("Tahoma") && first.contains("Ann:\n</t>") && x.contains(">ok</t>") && x.matches("<b/>").count() == 1, bold, "{x}");
        }
    }

    #[test]
    fn biff8_mulrk_panes_and_split_sst() {
        // SST with 2 strings: the second starts compressed and continues in UTF-16 after a CONTINUE.
        let mut sst = vec![2, 0, 0, 0, 2, 0, 0, 0];
        sst.extend_from_slice(&[2, 0, 0, b'h', b'i']);
        sst.extend_from_slice(&[4, 0, 0, b'a', b'b']);
        let mut content = vec![1u8];
        content.extend("ñ€".encode_utf16().flat_map(|u| u.to_le_bytes()));
        let mut mulrk = vec![1, 0, 0, 0];
        for v in [1u32 << 2 | 2, 7 << 2 | 3] {
            mulrk.extend_from_slice(&[0, 0]);
            mulrk.extend_from_slice(&v.to_le_bytes());
        }
        mulrk.extend_from_slice(&[1, 0]);
        let mut err = cell(2, 0, 0);
        err.extend_from_slice(&[0x07, 1]);
        let mut sst0 = cell(3, 0, 0);
        sst0.extend_from_slice(&1u32.to_le_bytes());
        let w = workbook(
            0x0600,
            &[(0x00FC, sst), (0x003C, content)],
            &[(0x00BD, mulrk), (0x0205, err), (0x00FD, sst0), (0x023E, vec![0x0E, 0, 0, 0, 0, 0, 0, 0, 0, 0]), (0x0041, vec![1, 0, 2, 0, 2, 0, 1, 0, 0])],
        );
        let l = read(&w).unwrap();
        assert_eq!(l.sst[1].text, "abñ€");
        let h = &l.sheets[0];
        assert!(matches!(h.cells[0].v, Value::Num(v) if v == 1.));
        assert!(matches!(h.cells[1].v, Value::Num(v) if v == 0.07));
        assert!(matches!(h.cells[2].v, Value::Error(7)));
        assert_eq!(h.panel, Some((1, 2)));
        let c = output::xlsx(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert!(x.contains("xSplit=\"1\" ySplit=\"2\" topLeftCell=\"B3\""), "{x}");
        // Password protected: clear error.
        let w = workbook(0x0600, &[(0x002F, vec![1, 0])], &[]);
        assert!(encrypted(&w));
        assert!(read(&w).is_err());
    }
}
