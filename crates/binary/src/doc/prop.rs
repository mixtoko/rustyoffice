//! Word 97 properties in sprm form (modifiers): character, paragraph, table and section.
use crate::reading::{u16_, u32_};

/// Walks the sprms of a grpprl: code and operand. Stops at the first one that does not fit.
pub fn sprms(g: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut p = 0;
    std::iter::from_fn(move || {
        let s = u16_(g, p);
        if p + 2 > g.len() {
            return None;
        }
        let n = match s >> 13 {
            0 | 1 => 1,
            2 | 4 | 5 => 2,
            3 => 4,
            7 => 3,
            _ => match s {
                // These two carry their size in two bytes.
                0xD608 => u16_(g, p + 2) as usize + 1,
                0xC615 => {
                    let n = *g.get(p + 2)? as usize;
                    if n == 255 {
                        // Long sprmPChgTabs: computed from the remove and add tables.
                        let q = p + 3;
                        let del = *g.get(q)? as usize;
                        let add = *g.get(q + 1 + 4 * del)? as usize;
                        2 + 4 * del + 3 * add
                    } else {
                        n + 1
                    }
                }
                _ => *g.get(p + 2)? as usize + 1,
            },
        };
        let d = g.get(p + 2..p + 2 + n)?;
        p += 2 + n;
        Some((s, d))
    })
}

/// Colours of Word's `ico` indices.
pub const ICO: [u32; 17] = [
    0, 0x000000, 0x0000FF, 0x00FFFF, 0x00FF00, 0xFF00FF, 0xFF0000, 0xFFFF00, 0xFFFFFF, 0x000080, 0x008080, 0x008000,
    0x800080, 0x800000, 0x808000, 0x808080, 0xC0C0C0,
];

/// COLORREF: red, green, blue and a byte that, at 0xFF, means automatic.
pub fn colorref(d: &[u8]) -> Option<u32> {
    let d = d.get(..4)?;
    (d[3] != 0xFF).then(|| (d[0] as u32) << 16 | (d[1] as u32) << 8 | d[2] as u32)
}
fn ico(i: u8) -> Option<u32> {
    (i > 0).then(|| ICO.get(i as usize).copied()).flatten()
}

/// Value of a property that toggles on and off (bold…): 0x80 means "same as the style" and
/// 0x81 "the opposite of the style".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Toggle {
    #[default]
    Nothing,
    Yes,
    No,
    Invert,
}
impl Toggle {
    fn from_byte(v: u8) -> Toggle {
        match v {
            0 => Toggle::No,
            1 => Toggle::Yes,
            0x81 => Toggle::Invert,
            _ => Toggle::Nothing,
        }
    }
    /// Effective value over the style's one.
    pub fn overlay(self, base: bool) -> bool {
        match self {
            Toggle::Nothing => base,
            Toggle::Yes => true,
            Toggle::No => false,
            Toggle::Invert => !base,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CharProps {
    /// Bold, italic, strikethrough, double strikethrough, caps, small caps, hidden, outline.
    pub toggles: [Toggle; 11],
    pub underline: Option<u8>,
    /// Colour: `Some(None)` is automatic.
    pub color: Option<Option<u32>>,
    /// In half points.
    pub size: Option<u16>,
    pub pos: Option<u8>,
    pub font: Option<u16>,
    pub style: Option<u16>,
    pub highlight: Option<u8>,
    pub background: Option<Option<u32>>,
    /// Special character (note, image, field...).
    pub special: bool,
    pub image: Option<u32>,
    pub ole: bool,
    pub symbol: Option<(u16, u16)>,
    pub deleted: bool,
    pub char_spacing: Option<i16>,
    /// Width of the letters in per cent.
    pub scale: Option<u16>,
    /// Half points above the line, or below if negative: formulas are placed with it.
    pub raised: Option<i16>,
    /// Half points from which pairs are kerned.
    pub kern: Option<u16>,
}
pub const BOLD: usize = 0;
pub const ITALIC: usize = 1;
pub const STRIKE: usize = 2;
pub const DOUBLE: usize = 3;
pub const CAPS: usize = 4;
pub const SMALL_CAPS: usize = 5;
pub const HIDDEN: usize = 6;
pub const OUTLINE: usize = 7;
pub const SHADOW: usize = 8;
pub const IMPRINT: usize = 9;
pub const EMBOSS: usize = 10;

impl CharProps {
    pub fn apply(&mut self, g: &[u8]) {
        for (s, d) in sprms(g) {
            let b = d.first().copied().unwrap_or(0);
            let w = u16_(d, 0);
            match s {
                0x0835 => self.toggles[BOLD] = Toggle::from_byte(b),
                0x0836 => self.toggles[ITALIC] = Toggle::from_byte(b),
                0x0837 => self.toggles[STRIKE] = Toggle::from_byte(b),
                0x2A53 => self.toggles[DOUBLE] = Toggle::from_byte(b),
                0x083B => self.toggles[CAPS] = Toggle::from_byte(b),
                0x083A => self.toggles[SMALL_CAPS] = Toggle::from_byte(b),
                0x083C => self.toggles[HIDDEN] = Toggle::from_byte(b),
                0x0838 => self.toggles[OUTLINE] = Toggle::from_byte(b),
                0x0839 => self.toggles[SHADOW] = Toggle::from_byte(b),
                0x0854 => self.toggles[IMPRINT] = Toggle::from_byte(b),
                0x0858 => self.toggles[EMBOSS] = Toggle::from_byte(b),
                0x4852 => self.scale = Some(w as u16),
                0x2A3E => self.underline = Some(b),
                0x2A42 => self.color = Some(ico(b)),
                0x6870 => self.color = Some(colorref(d)),
                0x4A43 => self.size = Some(w),
                0x2A48 => self.pos = Some(b),
                0x4A4F => self.font = Some(w),
                0x4A30 => self.style = Some(w),
                0x2A0C => self.highlight = Some(b),
                0x4866 => {
                    // Shd80: background in bits 5-9 and pattern in bits 10-15.
                    let background = ico(((w >> 5) & 0x1F) as u8);
                    let in_front = ico((w & 0x1F) as u8);
                    self.background = Some(if w >> 10 == 1 { in_front } else { background });
                }
                0xCA71 => {
                    let d = d.get(1..).unwrap_or(&[]);
                    let pattern = u16_(d, 8);
                    self.background = Some(if pattern == 1 { colorref(d) } else { colorref(d.get(4..).unwrap_or(&[])) });
                }
                0x0855 => self.special = b != 0,
                0x6A03 => self.image = Some(u32_(d, 0)),
                0x080A => self.ole = b != 0,
                0x6A09 => self.symbol = Some((u16_(d, 0), u16_(d, 2))),
                0x0800 => self.deleted = b != 0,
                0x8840 => self.char_spacing = Some(w as i16),
                0x4845 => self.raised = Some(w as i16),
                0x484B => self.kern = Some(w as u16),
                _ => {}
            }
        }
    }
}

/// Border: width in eighths of a point, type, colour and spacing in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Border {
    pub thickness: u8,
    pub kind: u8,
    pub color: Option<u32>,
    pub space: u8,
}
pub fn brc80(d: &[u8]) -> Border {
    let d = &[d, &[0; 4]].concat()[..4];
    if d == [0xFF; 4] {
        return Border::default();
    }
    Border { thickness: d[0], kind: d[1], color: ico(d[2]), space: d[3] & 0x1F }
}
pub fn brc(d: &[u8]) -> Border {
    let d = &[d, &[0; 8]].concat()[..8];
    Border { thickness: d[4], kind: d[5], color: colorref(d), space: d[6] & 0x1F }
}

#[derive(Clone, Debug, Default)]
pub struct Tab {
    pub pos: i16,
    pub kind: u8,
    pub fill: u8,
}

#[derive(Clone, Debug, Default)]
pub struct ParaProps {
    pub style: u16,
    pub alignment: Option<u8>,
    pub keep_next: bool,
    pub keep_lines: bool,
    /// Its lines are not numbered.
    pub no_line_numbers: bool,
    pub page_break_before: bool,
    /// Its lines follow the grid of the page.
    pub grid: Option<bool>,
    pub widow_control: Option<bool>,
    /// No space between paragraphs of the same style.
    pub contextual: Option<bool>,
    pub list_level: Option<u8>,
    pub list: Option<u16>,
    pub left: Option<i16>,
    pub right_side: Option<i16>,
    pub first_line: Option<i16>,
    /// Line spacing: value and whether it is a multiple (240 = single).
    pub line: Option<(i16, bool)>,
    pub before: Option<u16>,
    pub after: Option<u16>,
    pub in_table: bool,
    pub row_end: bool,
    pub depth: Option<u32>,
    pub inner_cell: bool,
    pub inner_row: bool,
    pub outline_level: Option<u8>,
    pub tabs_removed: Vec<i16>,
    pub tabs: Vec<Tab>,
    pub borders: [Option<Border>; 5],
    pub background: Option<Option<u32>>,
    /// What it says about the table row, in the last paragraph of each row.
    pub row: Option<Row>,
    /// Where the data stream has the properties, when they are too long for their page.
    pub elsewhere: Option<u32>,
}

fn tabs(p: &mut ParaProps, d: &[u8]) {
    let mut i = 1;
    let del = d.get(i).copied().unwrap_or(0) as usize;
    i += 1;
    for k in 0..del {
        p.tabs_removed.push(u16_(d, i + 2 * k) as i16);
    }
    i += 2 * del;
    let add = d.get(i).copied().unwrap_or(0) as usize;
    i += 1;
    for k in 0..add {
        let t = d.get(i + 2 * add + k).copied().unwrap_or(0);
        p.tabs.push(Tab { pos: u16_(d, i + 2 * k) as i16, kind: t & 7, fill: (t >> 3) & 7 });
    }
}

impl ParaProps {
    pub fn apply(&mut self, g: &[u8]) {
        for (s, d) in sprms(g) {
            let b = d.first().copied().unwrap_or(0);
            let w = u16_(d, 0);
            match s {
                0x4600 => self.style = w,
                0x2403 | 0x2461 => self.alignment = Some(b),
                0x2405 => self.keep_lines = b != 0,
                0x240C => self.no_line_numbers = b != 0,
                0x2406 => self.keep_next = b != 0,
                0x2407 => self.page_break_before = b != 0,
                0x2431 => self.widow_control = Some(b != 0),
                0x6645 | 0x6646 => self.elsewhere = Some(u32_(d, 0)),
                0x2447 => self.grid = Some(b != 0),
                0x246D => self.contextual = Some(b != 0),
                0x260A => self.list_level = Some(b),
                0x460B => self.list = Some(w),
                0x840F | 0x845E => self.left = Some(w as i16),
                0x840E | 0x845D => self.right_side = Some(w as i16),
                0x8411 | 0x8460 => self.first_line = Some(w as i16),
                0x6412 => self.line = Some((w as i16, u16_(d, 2) == 1)),
                0xA413 => self.before = Some(w),
                0xA414 => self.after = Some(w),
                0x2416 => self.in_table = b != 0,
                0x2417 => self.row_end = b != 0,
                0x6649 => self.depth = Some(u32_(d, 0)),
                0x244B => self.inner_cell = b != 0,
                0x244C => self.inner_row = b != 0,
                0x2640 => self.outline_level = Some(b),
                0xC60D | 0xC615 => tabs(self, d),
                0x6424..=0x6427 => self.borders[[0, 3, 2, 1][(s - 0x6424) as usize]] = Some(brc80(d)),
                0x6428 => self.borders[4] = Some(brc80(d)),
                0xC64E..=0xC651 => self.borders[[0, 3, 2, 1][(s - 0xC64E) as usize]] = Some(brc(&d[1..])),
                0xC652 => self.borders[4] = Some(brc(&d[1..])),
                0x442D => {
                    let background = ico(((w >> 5) & 0x1F) as u8);
                    let in_front = ico((w & 0x1F) as u8);
                    self.background = Some(if w >> 10 == 1 { in_front } else { background });
                }
                0xC64D => {
                    let d = &d[1..];
                    self.background = Some(if u16_(d, 8) == 1 { colorref(d) } else { colorref(d.get(4..).unwrap_or(&[])) });
                }
                s if s >> 10 & 7 == 5 => self.row.get_or_insert_with(Default::default).apply(s, d),
                _ => {}
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub fusion_h: u8,
    pub fusion_v: u8,
    pub vertical: u8,
    /// Top, left, bottom, right.
    pub borders: [Option<Border>; 4],
    pub background: Option<u32>,
    /// Its own margins: top, left, bottom, right.
    pub pads: [Option<u16>; 4],
    /// Text turned: 1 or 5 clockwise, 3 the other way.
    pub turned: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub cell_borders: Vec<i16>,
    pub cells: Vec<Cell>,
    pub height: Option<i16>,
    pub header: bool,
    pub cant_split: bool,
    pub alignment: Option<u8>,
    pub margin: Option<i16>,
    /// Top, left, bottom, right, inside horizontal and vertical.
    pub borders: [Option<Border>; 6],
    /// Margins of its cells: top, left, bottom, right.
    pub pads: [Option<u16>; 4],
    pub placed: crate::placed::Placed,
}

impl Row {
    fn apply(&mut self, s: u16, d: &[u8]) {
        let w = u16_(d, 0);
        match s {
            0xD608 => {
                // Operand: size (2 bytes), number of cells, their borders and their TC80s.
                let d = d.get(2..).unwrap_or(&[]);
                let n = d.first().copied().unwrap_or(0) as usize;
                self.cell_borders = (0..=n).map(|k| u16_(d, 1 + 2 * k) as i16).collect();
                let tc = 1 + 2 * (n + 1);
                self.cells = (0..n)
                    .map(|k| {
                        let t = d.get(tc + 20 * k..tc + 20 * k + 20);
                        match t {
                            Some(t) => {
                                let g = u16_(t, 0);
                                Cell {
                                    fusion_h: (g & 3) as u8,
                                    fusion_v: ((g >> 5) & 3) as u8,
                                    vertical: ((g >> 7) & 3) as u8,
                                    borders: [Some(brc80(&t[4..8])), Some(brc80(&t[8..12])), Some(brc80(&t[12..16])), Some(brc80(&t[16..20]))],
                                    background: None,
                                    pads: [None; 4],
                                    turned: ((g >> 2) & 7) as u8,
                                }
                            }
                            None => Cell::default(),
                        }
                    })
                    .collect();
            }
            0x9407 => self.height = Some(w as i16),
            0x3404 => self.header = d.first() == Some(&1),
            0x3403 => self.cant_split = d.first() == Some(&1),
            0x5400 | 0x548A => self.alignment = Some(w as u8),
            0x9602 => self.margin = Some(w as i16),
            // Borders and margins of some sides of some cells, or margins for all.
            0xD62F | 0xD632 | 0xD634 if d.len() >= 7 => {
                let sides = (0..4).filter(|k| d[3] >> k & 1 != 0);
                let pad = if d[4] == 3 { u16_(d, 5) } else { 0 };
                if s == 0xD634 {
                    sides.for_each(|k| self.pads[k] = Some(pad));
                    return;
                }
                let n = self.cells.len();
                for c in self.cells.iter_mut().take(d[2] as usize).skip(d[1] as usize).take(n) {
                    for k in sides.clone() {
                        if s == 0xD632 {
                            c.pads[k] = Some(pad);
                        } else {
                            c.borders[k] = Some(brc(&d[4..]));
                        }
                    }
                }
            }
            0xD605 => {
                for k in 0..6 {
                    self.borders[k] = d.get(1 + 4 * k..5 + 4 * k).map(brc80);
                }
            }
            0xD613 => {
                for k in 0..6 {
                    self.borders[k] = d.get(1 + 8 * k..9 + 8 * k).map(brc);
                }
            }
            0xD609 => {
                let n = d.first().copied().unwrap_or(0) as usize / 2;
                for k in 0..n.min(self.cells.len()) {
                    let v = u16_(d, 1 + 2 * k);
                    let background = ico(((v >> 5) & 0x1F) as u8);
                    let in_front = ico((v & 0x1F) as u8);
                    self.cells[k].background = if v >> 10 == 1 { in_front } else { background };
                }
            }
            0xD612 => {
                let n = d.first().copied().unwrap_or(0) as usize / 10;
                for k in 0..n.min(self.cells.len()) {
                    let x = &d[1 + 10 * k..];
                    self.cells[k].background = if u16_(x, 8) == 1 { colorref(x) } else { colorref(x.get(4..).unwrap_or(&[])) };
                }
            }
            _ => self.placed.sprm(s, d),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sec {
    pub width: u16,
    pub height: u16,
    /// Top, right, bottom, left (twips).
    pub margin: [i32; 4],
    pub header: u16,
    pub footer: u16,
    pub columns: u16,
    pub between: u16,
    pub brk: u8,
    pub horizontal: bool,
    pub first_line: bool,
    pub page_num_format: u8,
    pub page_num_start: Option<u16>,
    pub vertical: u8,
    /// Top, left, bottom, right.
    pub borders: [Border; 4],
    /// The borders are measured from the edge of the paper and not from the text.
    pub from_page: bool,
    /// A line between the columns.
    pub line: bool,
    /// The height of its grid, and whether lines follow it.
    pub grid: u16,
    pub on_grid: bool,
    /// Which lines are numbered (0: none), from which number, how far from the text and when they start again.
    pub line_numbers: (u16, u16, u16, u8),
    /// Each column and what comes after it, if they are not the same.
    pub uneven: Vec<(u16, u16)>,
    pub same_columns: bool,
}
impl Default for Sec {
    fn default() -> Self {
        Sec {
            width: 12240,
            height: 15840,
            margin: [1440, 1800, 1440, 1800],
            header: 720,
            footer: 720,
            columns: 1,
            between: 720,
            brk: 2,
            horizontal: false,
            first_line: false,
            page_num_format: 0,
            page_num_start: None,
            vertical: 0,
            borders: [Border::default(); 4],
            from_page: false,
            line: false,
            grid: 0,
            on_grid: false,
            line_numbers: (0, 0, 0, 0),
            uneven: vec![],
            same_columns: true,
        }
    }
}
impl Sec {
    pub fn apply(&mut self, g: &[u8]) {
        let mut restarts = false;
        let mut start = None;
        for (s, d) in sprms(g) {
            let w = u16_(d, 0);
            let b = d.first().copied().unwrap_or(0);
            match s {
                0xB01F => self.width = w,
                0xB020 => self.height = w,
                0x9023 => self.margin[0] = w as i16 as i32,
                0xB022 => self.margin[1] = w as i32,
                0x9024 => self.margin[2] = w as i16 as i32,
                0xB021 => self.margin[3] = w as i32,
                0xB017 => self.header = w,
                0xB018 => self.footer = w,
                0x500B => self.columns = w.saturating_add(1),
                0x900C => self.between = w,
                0x3009 => self.brk = b,
                0x301D => self.horizontal = b == 2,
                0x300A => self.first_line = b != 0,
                0x300E => self.page_num_format = b,
                0x3011 => restarts = b != 0,
                0x501C => start = Some(w),
                0x301A => self.vertical = b,
                0x702B..=0x702E => self.borders[s as usize - 0x702B] = brc80(d),
                0xD234..=0xD237 => self.borders[s as usize - 0xD234] = brc(d.get(1..).unwrap_or(&[])),
                0x522F => self.from_page = w >> 5 & 7 == 1,
                0x3019 => self.line = b != 0,
                0x3013 => self.line_numbers.3 = b,
                0x5015 => self.line_numbers.0 = w,
                0x501B => self.line_numbers.1 = w,
                0x9016 => self.line_numbers.2 = w,
                0x3005 => self.same_columns = b != 0,
                // The column, and its width or the space after it.
                0xF203 | 0xF204 if b < 45 && d.len() >= 3 => {
                    if self.uneven.len() <= b as usize {
                        self.uneven.resize(b as usize + 1, (0, 0));
                    }
                    let c = &mut self.uneven[b as usize];
                    *(if s == 0xF203 { &mut c.0 } else { &mut c.1 }) = u16_(d, 1);
                }
                0x5032 => self.on_grid = w != 0,
                0x9031 => self.grid = w,
                _ => {}
            }
        }
        if restarts {
            self.page_num_start = Some(start.unwrap_or(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sprms_and_properties() {
        // Bold, size 24 half points, red colour via COLORREF.
        let g = [0x35, 0x08, 1, 0x43, 0x4A, 24, 0, 0x70, 0x68, 0xFF, 0, 0, 0];
        let mut c = CharProps::default();
        c.apply(&g);
        assert_eq!(c.toggles[BOLD], Toggle::Yes);
        assert_eq!(c.size, Some(24));
        assert_eq!(c.color, Some(Some(0xFF0000)));
        c.apply(&[0x45, 0x48, 0xF6, 0xFF]);
        assert_eq!(c.raised, Some(-10));
        // A truncated sprm does not read out of bounds.
        assert_eq!(sprms(&g[..g.len() - 1]).count(), 2);
        let mut p = ParaProps::default();
        p.apply(&[0x03, 0x24, 1, 0x13, 0xA4, 0xF0, 0x00, 0x6D, 0x24, 1]);
        assert_eq!((p.alignment, p.before, p.contextual), (Some(1), Some(240), Some(true)));
        // Two cells; the second with its own right rule, and margins for all and for the first.
        let mut r = Row { cells: vec![Cell::default(); 2], ..Row::default() };
        r.apply(0xD62F, &[11, 1, 2, 8, 0xFF, 0, 0, 0, 8, 1, 0, 0]);
        r.apply(0xD634, &[6, 0, 1, 2, 3, 108, 0]);
        r.apply(0xD632, &[6, 0, 1, 1, 3, 20, 0]);
        assert_eq!((r.cells[0].borders[3], r.cells[1].borders[3].map(|b| b.color)), (None, Some(Some(0xFF0000))));
        assert_eq!((r.pads, r.cells[0].pads, r.cells[1].pads), ([None, Some(108), None, None], [Some(20), None, None, None], [None; 4]));
        let mut s = Sec::default();
        s.apply(&[0x2B, 0x70, 24, 11, 14, 24, 0x35, 0xD2, 8, 0x7F, 0x60, 0, 0, 24, 11, 24, 0, 0x2F, 0x52, 0x20, 0, 0x19, 0x30, 1]);
        assert_eq!((s.borders[0].kind, s.borders[1], s.borders[2]), (11, Border { thickness: 24, kind: 11, color: Some(0x7F6000), space: 24 }, Border::default()));
        assert!(s.from_page && s.line);
        // Lines numbered of five in five from the third, starting again in each section, and two columns of their own width.
        let mut s = Sec::default();
        s.apply(&[0x15, 0x50, 5, 0, 0x1B, 0x50, 2, 0, 0x16, 0x90, 100, 0, 0x13, 0x30, 1, 0x0B, 0x50, 1, 0, 0x05, 0x30, 0, 0x03, 0xF2, 0, 0xB8, 11, 0x04, 0xF2, 0, 100, 0, 0x03, 0xF2, 1, 0xD0, 7, 0x03, 0xF2, 200, 1, 1]);
        assert_eq!((s.line_numbers, s.uneven.clone(), s.same_columns), ((5, 2, 100, 1), vec![(3000, 100), (2000, 0)], false));
        let x = super::super::output::sect_pr(&s, &Default::default(), false);
        assert!(x.contains("<w:lnNumType w:countBy=\"5\" w:start=\"2\" w:distance=\"100\" w:restart=\"newSection\"/>") && x.contains("<w:cols w:num=\"2\" w:space=\"720\" w:equalWidth=\"0\"><w:col w:w=\"3000\" w:space=\"100\"/><w:col w:w=\"2000\"/></w:cols>"), "{x}");
        // Cells that are not there.
        r.apply(0xD62F, &[11, 0, 255, 255, 0, 0, 0, 0, 8, 1, 0, 0]);
        r.apply(0xD62F, &[11, 9, 3, 15, 0, 0, 0]);
    }
}
