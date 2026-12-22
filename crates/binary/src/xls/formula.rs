//! BIFF formulas: from their tokens (Ptg, in reverse Polish notation) to Excel's text.
use super::functions::FUNCTIONS;
use super::Workbook;
use crate::write::{col as letters, num};
use crate::reading::{cp1252, L};
use std::fmt::Write as _;

/// Maximum tokens per formula: more means a broken file.
const MAX_TOKENS: usize = 20_000;

pub fn error(c: u8) -> &'static str {
    match c {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0F => "#VALUE!",
        0x17 => "#REF!",
        0x1D => "#NAME?",
        0x24 => "#NUM!",
        _ => "#N/A",
    }
}

/// Text of the formula, or `None` if it uses something we cannot translate (the value stays).
/// `base` is the cell it is in, for the relative references of shared formulas.
pub fn translate(l: &Workbook, rgce: &[u8], extra: &[u8], base: (u16, u16), _is_name: bool) -> Option<String> {
    let b8 = l.biff8;
    let mut r = L::new(rgce);
    let mut x = L::new(extra);
    let mut p: Vec<String> = Vec::with_capacity(8);
    let mut n = 0;
    while r.remaining() > 0 {
        n += 1;
        if n > MAX_TOKENS {
            return None;
        }
        let t = r.u8()?;
        let k = if t < 0x20 { t } else { (t & 0x1F) | 0x20 };
        match k {
            0x03..=0x11 => {
                const OPS: [&str; 15] = ["+", "-", "*", "/", "^", "&", "<", "<=", "=", ">=", ">", "<>", " ", ",", ":"];
                let b = p.pop()?;
                let a = p.pop()?;
                p.push(format!("{a}{}{b}", OPS[(k - 3) as usize]));
            }
            0x12 => {
                let a = p.pop()?;
                p.push(format!("+{a}"));
            }
            0x13 => {
                let a = p.pop()?;
                p.push(format!("-{a}"));
            }
            0x14 => {
                let a = p.pop()?;
                p.push(format!("{a}%"));
            }
            0x15 => {
                let a = p.pop()?;
                p.push(format!("({a})"));
            }
            0x16 => p.push(String::new()),
            0x17 => {
                let c = r.u8()? as usize;
                let s = if b8 { l.chars(&mut r, c)? } else { cp1252(r.bytes(c)?) };
                p.push(quotes(&s));
            }
            0x19 => {
                let a = r.u8()?;
                if a & 0x04 != 0 {
                    let c = r.u16()? as usize;
                    r.skip(2 * (c + 1))?;
                } else {
                    r.skip(2)?;
                    if a & 0x10 != 0 {
                        let s = p.pop()?;
                        p.push(format!("SUM({s})"));
                    }
                }
            }
            0x1C => p.push(error(r.u8()?).into()),
            0x1D => p.push(if r.u8()? != 0 { "TRUE" } else { "FALSE" }.into()),
            0x1E => p.push(r.u16()?.to_string()),
            0x1F => {
                let mut s = String::new();
                num(&mut s, r.f64()?);
                p.push(s);
            }
            0x20 => {
                r.skip(7)?;
                p.push(matrix(l, &mut x)?);
            }
            0x21 => {
                let f = r.u16()? as usize;
                let (name, c) = *FUNCTIONS.get(f)?;
                if c < 0 || name == "-" {
                    return None;
                }
                function(&mut p, name, c as usize)?;
            }
            0x22 => {
                let c = (r.u8()? & 0x7F) as usize;
                let f = (r.u16()? & 0x7FFF) as usize;
                if f == 255 {
                    // Add-in or new function: the first argument is its name.
                    if c == 0 || p.len() < c {
                        return None;
                    }
                    let args = p.split_off(p.len() - c + 1);
                    let name = p.pop()?;
                    p.push(format!("{name}({})", args.join(",")));
                } else {
                    let (name, _) = *FUNCTIONS.get(f)?;
                    if name == "-" {
                        return None;
                    }
                    function(&mut p, name, c)?;
                }
            }
            0x23 => {
                let i = r.u16()? as usize;
                r.skip(if b8 { 2 } else { 12 })?;
                p.push(name_in_xlsx(&l.names.get(i.checked_sub(1)?)?.name));
            }
            0x24 | 0x2C => {
                let (f, c, rf, rc) = cell(&mut r, b8, k == 0x2C, base)?;
                let mut s = String::new();
                ref_(&mut s, f, c, rf, rc);
                p.push(s);
            }
            0x25 | 0x2D => {
                let a = area(&mut r, b8, k == 0x2D, base)?;
                p.push(area_txt(&a, b8));
            }
            0x26..=0x28 => {
                r.skip(6)?;
                if k == 0x26 {
                    // Its list of ranges goes in the extra data: it is skipped so nothing gets misaligned.
                    let c = x.u16()? as usize;
                    x.skip(c * if b8 { 8 } else { 6 })?;
                }
            }
            0x29 | 0x2E | 0x2F => r.skip(2)?,
            0x2A => {
                r.skip(if b8 { 4 } else { 3 })?;
                p.push("#REF!".into());
            }
            0x2B => {
                r.skip(if b8 { 8 } else { 6 })?;
                p.push("#REF!".into());
            }
            0x39 => {
                if !b8 {
                    return None;
                }
                let ixti = r.u16()? as usize;
                let i = r.u16()? as usize;
                r.skip(2)?;
                let (workbook, _, _) = *l.externals.get(ixti)?;
                let (own, addin, names) = l.workbooks.get(workbook as usize)?;
                let n = if *addin {
                    name_in_xlsx(names.get(i.checked_sub(1)?)?)
                } else if *own {
                    name_in_xlsx(&l.names.get(i.checked_sub(1)?)?.name)
                } else {
                    return None;
                };
                p.push(n);
            }
            0x3A..=0x3D => {
                let sheet = sheets(l, &mut r)?;
                let s = if k == 0x3A || k == 0x3C {
                    let (f, c, rf, rc) = cell(&mut r, b8, false, base)?;
                    if k == 0x3C {
                        "#REF!".into()
                    } else {
                        let mut s = String::new();
                        ref_(&mut s, f, c, rf, rc);
                        s
                    }
                } else {
                    let a = area(&mut r, b8, false, base)?;
                    if k == 0x3D {
                        "#REF!".into()
                    } else {
                        area_txt(&a, b8)
                    }
                };
                p.push(format!("{sheet}!{s}"));
            }
            _ => return None,
        }
    }
    if p.len() == 1 {
        p.pop()
    } else {
        None
    }
}

fn function(p: &mut Vec<String>, name: &str, c: usize) -> Option<()> {
    if p.len() < c {
        return None;
    }
    let args = p.split_off(p.len() - c);
    p.push(format!("{name}({})", args.join(",")));
    Some(())
}

fn quotes(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Row, column and whether they are relative. In shared formulas (`n`) relative means an offset.
fn cell(r: &mut L, b8: bool, n: bool, base: (u16, u16)) -> Option<(u16, u16, bool, bool)> {
    let (f, c, rf, rc) = if b8 {
        let f = r.u16()?;
        let c = r.u16()?;
        (f, c & 0xFF, c & 0x8000 != 0, c & 0x4000 != 0)
    } else {
        let f = r.u16()?;
        let c = r.u8()? as u16;
        (f & 0x3FFF, c, f & 0x8000 != 0, f & 0x4000 != 0)
    };
    if !n {
        return Some((f, c, rf, rc));
    }
    let f = if rf {
        let d = if b8 { f as i16 as i32 } else { ((f << 2) as i16 >> 2) as i32 };
        let cap = if b8 { 65536 } else { 16384 };
        (base.0 as i32 + d).rem_euclid(cap) as u16
    } else {
        f
    };
    let c = if rc { (base.1 as i32 + (c as u8 as i8) as i32).rem_euclid(256) as u16 } else { c };
    Some((f, c, rf, rc))
}

/// First row, last, first column, last and whether each end is relative.
type Area = (u16, u16, u16, u16, [bool; 4]);

fn area(r: &mut L, b8: bool, n: bool, base: (u16, u16)) -> Option<Area> {
    if b8 {
        // Rows first and columns after: each end is read as a cell.
        let b = r.bytes(8)?;
        let (f1, c1, rf1, rc1) = cell(&mut L::new(&[b[0], b[1], b[4], b[5]]), true, n, base)?;
        let (f2, c2, rf2, rc2) = cell(&mut L::new(&[b[2], b[3], b[6], b[7]]), true, n, base)?;
        Some((f1, f2, c1, c2, [rf1, rc1, rf2, rc2]))
    } else {
        let b = r.bytes(6)?;
        let (f1, c1, rf1, rc1) = cell(&mut L::new(&[b[0], b[1], b[4]]), false, n, base)?;
        let (f2, c2, rf2, rc2) = cell(&mut L::new(&[b[2], b[3], b[5]]), false, n, base)?;
        Some((f1, f2, c1, c2, [rf1, rc1, rf2, rc2]))
    }
}

fn ref_(o: &mut String, f: u16, c: u16, rf: bool, rc: bool) {
    if !rc {
        o.push('$');
    }
    letters(o, c as u32);
    if !rf {
        o.push('$');
    }
    let _ = write!(o, "{}", f as u32 + 1);
}

fn area_txt(a: &Area, b8: bool) -> String {
    let (f1, f2, c1, c2, r) = *a;
    let last = if b8 { 0xFFFF } else { 0x3FFF };
    let mut o = String::new();
    if f1 == 0 && f2 == last {
        // Whole columns: XLSX holds more rows, so `A:B` is written.
        for (c, rel) in [(c1, r[1]), (c2, r[3])] {
            if !rel {
                o.push('$');
            }
            letters(&mut o, c as u32);
            o.push(':');
        }
        o.pop();
    } else if c1 == 0 && c2 == 0xFF {
        for (f, rel) in [(f1, r[0]), (f2, r[2])] {
            let _ = write!(o, "{}{}:", if rel { "" } else { "$" }, f as u32 + 1);
        }
        o.pop();
    } else {
        ref_(&mut o, f1, c1, r[0], r[1]);
        o.push(':');
        ref_(&mut o, f2, c2, r[2], r[3]);
    }
    o
}

/// Sheet prefix of a 3D reference (`Sheet1` or `'Hoja 1:Sheet 3'`).
fn sheets(l: &Workbook, r: &mut L) -> Option<String> {
    let (a, b) = if l.biff8 {
        let ixti = r.u16()? as usize;
        let (workbook, a, b) = *l.externals.get(ixti)?;
        if !l.workbooks.get(workbook as usize)?.0 {
            return None;
        }
        (a, b)
    } else {
        let ixals = r.i16()?;
        r.skip(8)?;
        let a = r.i16()?;
        let b = r.i16()?;
        if ixals > 0 {
            return None;
        }
        (a, b)
    };
    let name = |i: i16| l.sheet_names.get(usize::try_from(i).ok()?).cloned();
    let (Some(x), Some(y)) = (name(a), name(b)) else { return Some("#REF".into()) };
    let t = if a == b { x } else { format!("{x}:{y}") };
    let simple = |s: &str| {
        let mut ch = s.chars();
        let p = ch.next();
        p.is_some_and(|p| p.is_alphabetic() || p == '_')
            && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            && !looks_like_cell(s)
    };
    Some(if t.split(':').all(simple) { t } else { format!("'{}'", t.replace('\'', "''")) })
}

/// `A1`, `XFD3` or `R1C1`: a name like that without quotes would be read as a reference.
fn looks_like_cell(s: &str) -> bool {
    let u = s.to_ascii_uppercase();
    let l = u.trim_end_matches(|c: char| c.is_ascii_digit());
    let letters_ok = !l.is_empty() && l.len() <= 3 && l.chars().all(|c| c.is_ascii_uppercase()) && l.len() < u.len();
    let rc = u.starts_with('R') && u[1..].trim_start_matches(|c: char| c.is_ascii_digit()).starts_with('C')
        || u == "R"
        || u == "C";
    letters_ok || rc
}

/// Array constant (`{1,2;3,4}`) from the formula's extra data.
fn matrix(l: &Workbook, x: &mut L) -> Option<String> {
    let c = x.u8()? as usize + 1;
    let f = x.u16()? as usize + 1;
    if c * f > x.remaining() {
        return None;
    }
    let mut o = String::from("{");
    for i in 0..f {
        if i > 0 {
            o.push(';');
        }
        for j in 0..c {
            if j > 0 {
                o.push(',');
            }
            match x.u8()? {
                0x01 => num(&mut o, x.f64()?),
                0x02 => {
                    let s = if l.biff8 {
                        let n = x.u16()? as usize;
                        l.chars(x, n)?
                    } else {
                        let n = x.u8()? as usize;
                        cp1252(x.bytes(n)?)
                    };
                    o.push_str(&quotes(&s));
                }
                0x04 => {
                    o.push_str(if x.u8()? != 0 { "TRUE" } else { "FALSE" });
                    x.skip(7)?;
                }
                0x10 => {
                    o.push_str(error(x.u8()?));
                    x.skip(7)?;
                }
                _ => x.skip(8)?,
            }
        }
    }
    o.push('}');
    Some(o)
}

/// Range `[row1, row2, col1, col2]` from a text such as `Sheet1!$A$1:$C$9`.
pub fn range_of(s: &str) -> Option<[u16; 4]> {
    let s = s.rsplit('!').next()?.replace('$', "");
    let (a, b) = s.split_once(':').unwrap_or((&s, &s));
    let p = |t: &str| -> Option<(u16, u16)> {
        let l = t.trim_end_matches(|c: char| c.is_ascii_digit());
        let f: u32 = t[l.len()..].parse().ok()?;
        let mut c = 0u32;
        for ch in l.chars() {
            c = c * 26 + (ch.to_ascii_uppercase() as u32).checked_sub(64)?;
        }
        Some((f.checked_sub(1)? as u16, c.checked_sub(1)? as u16))
    };
    let (f1, c1) = p(a)?;
    let (f2, c2) = p(b)?;
    Some([f1, f2, c1, c2])
}

/// The functions of Excel 2007 are new for an XLS, that names them with a prefix; in an XLSX they have
/// none, and others do not know them with it.
fn name_in_xlsx(name: &str) -> String {
    const IN_2007: [&str; 12] = ["IFERROR", "COUNTIFS", "SUMIFS", "AVERAGEIF", "AVERAGEIFS", "CUBEKPIMEMBER", "CUBEMEMBER", "CUBEMEMBERPROPERTY", "CUBERANKEDMEMBER", "CUBESET", "CUBESETCOUNT", "CUBEVALUE"];
    name.strip_prefix("_xlfn.").filter(|n| IN_2007.contains(n)).unwrap_or(name).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn workbook() -> Workbook {
        Workbook {
            biff8: true,
            sheet_names: vec!["Hoja1".into(), "Mi hoja".into()],
            externals: vec![(0, 1, 1), (0, 0, 1)],
            workbooks: vec![(true, false, vec![]), (false, true, vec!["_xlfn.IFERROR".into()])],
            ..Default::default()
        }
    }
    #[test]
    fn functions_of_2007_without_prefix() {
        assert_eq!(["_xlfn.IFERROR", "_xlfn.STDEV.S", "Tasa"].map(name_in_xlsx), ["IFERROR", "_xlfn.STDEV.S", "Tasa"]);
    }
    #[test]
    fn basic_tokens() {
        let l = workbook();
        // =SUM(A1:B2)*2+"a"
        let mut f = vec![0x25, 0, 0, 1, 0, 0, 0xC0, 1, 0xC0];
        f.extend([0x22, 1, 4, 0]);
        f.extend([0x1E, 2, 0, 0x05]);
        f.extend([0x17, 1, 0, b'a', 0x03]);
        assert_eq!(translate(&l, &f, &[], (0, 0), false).unwrap(), "SUM(A1:B2)*2+\"a\"");
        // ='Mi hoja'!$C$3 with a 3D reference.
        let f = [0x3A, 0, 0, 2, 0, 2, 0];
        assert_eq!(translate(&l, &f, &[], (0, 0), false).unwrap(), "'Mi hoja'!$C$3");
        // 3D range over several sheets and whole columns.
        let f = [0x3B, 1, 0, 0, 0, 0xFF, 0xFF, 0, 0xC0, 1, 0xC0];
        assert_eq!(translate(&l, &f, &[], (0, 0), false).unwrap(), "'Hoja1:Mi hoja'!A:B");
        // Relative reference in a shared formula: one row up from C5.
        let f = [0x2C, 0xFF, 0xFF, 0, 0xC0];
        assert_eq!(translate(&l, &f, &[], (4, 2), false).unwrap(), "C4");
        // Broken tokens: None, never a panic.
        for k in 0..f.len() {
            let _ = translate(&l, &f[..k], &[], (0, 0), false);
        }
        assert_eq!(range_of("Hoja1!$A$1:$C$10"), Some([0, 9, 0, 2]));
    }
}
