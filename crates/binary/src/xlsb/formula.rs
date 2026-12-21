//! BIFF12 formulas: the same tokens as in a .xls, with wider rows, columns and names.
use super::Book;
use crate::reading::{u32_, L};
use crate::write::{col as letters, num};
use crate::xls::functions::FUNCTIONS;
use std::fmt::Write as _;

const MAX_TOKENS: usize = 20_000;
/// Longest formula: Excel does not allow more than 8192 characters.
const MAX_TEXT: usize = 32_768;
/// Text of all the formulas of a workbook: a shared one is written in every cell.
pub const MAX_TOTAL: usize = 256 << 20;

/// The tokens of a formula and the data that goes apart from them.
#[derive(Clone, Copy, Default)]
pub struct Tokens<'a> {
    pub main: &'a [u8],
    pub extra: &'a [u8],
}
impl<'a> Tokens<'a> {
    pub fn read(d: &'a [u8], p: usize) -> Tokens<'a> {
        let part = |p: usize| {
            let end = p.saturating_add(4).saturating_add(u32_(d, p) as usize).min(d.len());
            (d.get(p.saturating_add(4).min(end)..end).unwrap_or(&[]), end)
        };
        let (main, p) = part(p);
        Tokens { main, extra: part(p).0 }
    }
    /// The cell that has the formula, if this one only points to it.
    pub fn elsewhere(&self) -> Option<(u32, u32)> {
        (self.main.first() == Some(&1)).then(|| (u32_(self.main, 1), u32_(self.extra, 0)))
    }
}

/// Text of the formula, or `None` if it uses something that cannot be translated (the value stays).
/// `base` is the cell it is in, for the relative references of shared formulas.
pub fn translate(book: &Book, f: &Tokens, base: (u32, u32), budget: &mut usize) -> Option<String> {
    if f.main.is_empty() || *budget == 0 {
        return None;
    }
    let mut r = L::new(f.main);
    let mut x = L::new(f.extra);
    let mut p: Vec<String> = Vec::with_capacity(8);
    let mut n = 0;
    while r.remaining() > 0 {
        n += 1;
        if n > MAX_TOKENS || p.last().is_some_and(|s| s.len() > MAX_TEXT) {
            return None;
        }
        let t = r.u8()?;
        let k = if t < 0x20 { t } else { (t & 0x1F) | 0x20 };
        let new = match k {
            0x03..=0x11 => {
                const OPS: [&str; 15] = ["+", "-", "*", "/", "^", "&", "<", "<=", "=", ">=", ">", "<>", " ", ",", ":"];
                let b = p.pop()?;
                let mut a = p.pop()?;
                a.push_str(OPS[(k - 3) as usize]);
                a + &b
            }
            0x12 => format!("+{}", p.pop()?),
            0x13 => format!("-{}", p.pop()?),
            0x14 => p.pop()? + "%",
            0x15 => format!("({})", p.pop()?),
            0x16 => String::new(),
            0x17 => {
                let c = r.u16()? as usize;
                format!("\"{}\"", r.chars(c, true)?.replace('"', "\"\""))
            }
            0x19 => {
                let a = r.u8()?;
                if a & 0x04 != 0 {
                    let c = r.u16()? as usize;
                    r.skip(2 * (c + 1))?;
                    continue;
                }
                r.skip(2)?;
                if a & 0x10 == 0 {
                    continue;
                }
                format!("SUM({})", p.pop()?)
            }
            0x1C => crate::xls::formula::error(r.u8()?).into(),
            0x1D => if r.u8()? != 0 { "TRUE" } else { "FALSE" }.into(),
            0x1E => r.u16()?.to_string(),
            0x1F => {
                let mut s = String::new();
                num(&mut s, r.f64()?);
                s
            }
            0x20 => {
                r.skip(14)?;
                matrix(&mut x)?
            }
            0x21 => {
                let (name, c) = *FUNCTIONS.get(r.u16()? as usize)?;
                if c < 0 || name == "-" {
                    return None;
                }
                call(&mut p, name, c as usize)?
            }
            0x22 => {
                let c = (r.u8()? & 0x7F) as usize;
                let f = (r.u16()? & 0x7FFF) as usize;
                if f == 255 {
                    // Add-in or new function: the first argument is its name.
                    let args = p.split_off(p.len().checked_sub(c.checked_sub(1)?)?);
                    format!("{}({})", p.pop()?, args.join(","))
                } else {
                    let (name, _) = *FUNCTIONS.get(f).filter(|f| f.0 != "-")?;
                    call(&mut p, name, c)?
                }
            }
            0x23 => name(book, r.u32()?)?,
            0x24 | 0x2C => cell(&mut r, k == 0x2C, base)?,
            0x25 | 0x2D => area(&mut r, k == 0x2D, base)?,
            0x26..=0x28 => {
                r.skip(6)?;
                if k == 0x26 {
                    // Its list of ranges goes in the extra data: skipped so nothing gets misaligned.
                    let c = x.u32()? as usize;
                    x.skip(c.checked_mul(16)?)?;
                }
                continue;
            }
            0x29 | 0x2E | 0x2F => {
                r.skip(2)?;
                continue;
            }
            0x2A => {
                r.skip(6)?;
                "#REF!".into()
            }
            0x2B => {
                r.skip(12)?;
                "#REF!".into()
            }
            0x39 => {
                let (b, ..) = *book.references.get(r.u16()? as usize)?;
                if !*book.books.get(b)? {
                    return None;
                }
                name(book, r.u32()?)?
            }
            0x3A..=0x3D => {
                let sheet = sheets(book, r.u16()? as usize)?;
                let s = if k == 0x3A || k == 0x3C { cell(&mut r, false, base)? } else { area(&mut r, false, base)? };
                format!("{sheet}!{}", if k >= 0x3C { "#REF!" } else { &s })
            }
            // Among them the references to tables.
            _ => return None,
        };
        // Damaged formulas copy long texts over and over: that is work too, even if they fail.
        *budget = budget.saturating_sub(new.len() / 16);
        p.push(new);
    }
    let s = p.pop().filter(|s| p.is_empty() && !s.is_empty() && s.len() <= MAX_TEXT)?;
    *budget = budget.saturating_sub(s.len());
    Some(s)
}

fn call(p: &mut Vec<String>, name: &str, c: usize) -> Option<String> {
    let args = p.split_off(p.len().checked_sub(c)?);
    Some(format!("{name}({})", args.join(",")))
}

/// A name by its place in the list. Longer than a name can be, the file is damaged.
fn name(book: &Book, i: u32) -> Option<String> {
    book.names.get((i as usize).checked_sub(1)?).map(|n| n.name.clone()).filter(|n| (1..=1024).contains(&n.len()))
}

/// Row and column, with the marks of relative ones. In shared formulas (`n`) those are an offset.
fn place(row: u32, column: u16, n: bool, base: (u32, u32)) -> (u32, u32, bool, bool) {
    let (rr, rc) = (column & 0x8000 != 0, column & 0x4000 != 0);
    let (mut row, mut c) = (row & 0xF_FFFF, column as u32 & 0x3FFF);
    if n && rr {
        row = (base.0 + row) & 0xF_FFFF;
    }
    if n && rc {
        c = (base.1 + c) & 0x3FFF;
    }
    (row, c, rr, rc)
}
fn write_cell(o: &mut String, (row, c, rr, rc): (u32, u32, bool, bool)) {
    if !rc {
        o.push('$');
    }
    letters(o, c);
    if !rr {
        o.push('$');
    }
    let _ = write!(o, "{}", row + 1);
}
fn cell(r: &mut L, n: bool, base: (u32, u32)) -> Option<String> {
    let mut o = String::new();
    let row = r.u32()?;
    write_cell(&mut o, place(row, r.u16()?, n, base));
    Some(o)
}
fn area(r: &mut L, n: bool, base: (u32, u32)) -> Option<String> {
    let (r0, r1, c0, c1) = (r.u32()?, r.u32()?, r.u16()?, r.u16()?);
    let (a, b) = (place(r0, c0, n, base), place(r1, c1, n, base));
    let mut o = String::new();
    let mark = |rel: bool| if rel { "" } else { "$" };
    if (a.1, b.1) == (0, 0x3FFF) {
        let _ = write!(o, "{}{}:{}{}", mark(a.2), a.0 + 1, mark(b.2), b.0 + 1);
    } else if (a.0, b.0) == (0, 0xF_FFFF) {
        o.push_str(mark(a.3));
        letters(&mut o, a.1);
        o.push(':');
        o.push_str(mark(b.3));
        letters(&mut o, b.1);
    } else {
        write_cell(&mut o, a);
        o.push(':');
        write_cell(&mut o, b);
    }
    Some(o)
}

/// The sheets of a reference, with quotes if they are needed.
fn sheets(book: &Book, i: usize) -> Option<String> {
    let (b, first, last) = *book.references.get(i)?;
    if !*book.books.get(b)? {
        return None;
    }
    if first < 0 {
        return Some("#REF".into());
    }
    let name = |i: i32| usize::try_from(i).ok().and_then(|i| book.sheets.get(i)).filter(|n| n.len() <= 512);
    let mut s = name(first)?.clone();
    if last != first {
        s = format!("{s}:{}", name(last)?);
    }
    let plain = s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':') && !s.starts_with(|c: char| c.is_ascii_digit()) && !s.split(':').any(looks_like_cell);
    Some(if plain { s } else { format!("'{}'", s.replace('\'', "''")) })
}
/// `AB12` or `R1C1` as the name of a sheet needs quotes.
fn looks_like_cell(s: &str) -> bool {
    let letters = s.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    letters <= 3 && s.chars().skip(letters).all(|c| c.is_ascii_digit()) || s.starts_with(['R', 'r', 'C', 'c']) && s.chars().skip(1).all(|c| c.is_ascii_digit() || matches!(c, 'C' | 'c'))
}

/// An array written in the formula.
fn matrix(x: &mut L) -> Option<String> {
    let (rows, columns) = (x.u32()? as usize, x.u32()? as usize);
    if rows.checked_mul(columns)? > x.remaining() {
        return None;
    }
    let mut o = String::from("{");
    for r in 0..rows {
        for c in 0..columns {
            if c > 0 {
                o.push(',');
            } else if r > 0 {
                o.push(';');
            }
            match x.u8()? {
                0 => num(&mut o, x.f64()?),
                1 => {
                    let n = x.u16()? as usize;
                    let _ = write!(o, "\"{}\"", x.chars(n, true)?.replace('"', "\"\""));
                }
                2 => o.push_str(if x.u8()? != 0 { "TRUE" } else { "FALSE" }),
                4 => {
                    o.push_str(crate::xls::formula::error(x.u8()?));
                    x.skip(3)?;
                }
                _ => return None,
            }
        }
    }
    o.push('}');
    Some(o)
}
