//! Conditional formatting (CONDFMT and CF) and data validation (DV) of a BIFF8 sheet.
use super::output::range;
use super::{formula, Workbook};
use crate::reading::{u16_, u32_, L};
use crate::write::xml_escape;
use std::fmt::Write as _;

/// Ranges of a rule, and differential formats of the workbook: more is a broken file.
const MAX_RANGES: usize = 8192;
const MAX_FORMATS: usize = 20_000;

/// List of ranges: how many, and each one as rows and columns.
fn ranges(r: &mut L) -> Option<Vec<[u16; 4]>> {
    let n = r.u16()? as usize;
    let mut v = vec![];
    for _ in 0..n.min(MAX_RANGES) {
        let a = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
        if a[0] <= a[1] && a[2] <= a[3] && a[3] < 256 {
            v.push(a);
        }
    }
    Some(v)
}
fn sqref(v: &[[u16; 4]]) -> String {
    let mut o = String::new();
    for r in v {
        if !o.is_empty() {
            o.push(' ');
        }
        range(&mut o, *r);
    }
    o
}
/// The relative references of a rule count from the first cell of its ranges.
fn base(v: &[[u16; 4]]) -> (u16, u16) {
    (v.iter().map(|r| r[0]).min().unwrap_or(0), v.iter().map(|r| r[2]).min().unwrap_or(0))
}

/// The conditional formatting that is being read: ranges and how many rules are left.
#[derive(Default)]
pub(crate) struct Conditional {
    ranges: Vec<[u16; 4]>,
    priority: u32,
}
impl Conditional {
    /// CONDFMT: the ranges of the rules that follow.
    pub fn start(&mut self, d: &[u8]) {
        self.ranges = ranges(&mut L::at(d, 12)).unwrap_or_default();
    }
    /// CF: one rule, already as XLSX. `None` if it cannot be translated.
    pub fn rule(&mut self, l: &mut Workbook, d: &[u8]) -> Option<String> {
        if self.ranges.is_empty() {
            return None;
        }
        let (kind, op) = (*d.first()?, *d.get(1)?);
        let (n1, n2) = (u16_(d, 2) as usize, u16_(d, 4) as usize);
        // The formulas are at the end, after a format of variable size.
        let start = d.len().checked_sub(n1 + n2)?;
        let format = d.get(6..start)?;
        let base = base(&self.ranges);
        let formula = |a: usize, n: usize| if n == 0 { Some(None) } else { formula::translate(l, d.get(a..a + n)?, &[], base, false).map(Some) };
        let formulas = [formula(start, n1)?, formula(start + n1, n2)?];
        self.priority += 1;
        let mut o = format!("<conditionalFormatting sqref=\"{}\"><cfRule", sqref(&self.ranges));
        match kind {
            1 => {
                const OPS: [&str; 8] = ["between", "notBetween", "equal", "notEqual", "greaterThan", "lessThan", "greaterThanOrEqual", "lessThanOrEqual"];
                let _ = write!(o, " type=\"cellIs\" operator=\"{}\"", OPS.get((op as usize).checked_sub(1)?)?);
            }
            2 => o.push_str(" type=\"expression\""),
            _ => return None,
        }
        formulas[0].as_ref()?;
        let x = dxf(l, format);
        let i = l.dxfs.iter().position(|y| *y == x).or_else(|| {
            (l.dxfs.len() < MAX_FORMATS).then(|| {
                l.dxfs.push(x);
                l.dxfs.len() - 1
            })
        })?;
        // In this format only the first rule that is met counts.
        let _ = write!(o, " stopIfTrue=\"1\" dxfId=\"{i}\" priority=\"{}\">", self.priority);
        for f in formulas.iter().flatten() {
            o.push_str("<formula>");
            xml_escape(&mut o, f);
            o.push_str("</formula>");
        }
        o.push_str("</cfRule></conditionalFormatting>");
        Some(o)
    }
}

/// Differential format (DXFN) as `<dxf>`.
fn dxf(l: &Workbook, d: &[u8]) -> String {
    let flags = u32_(d, 0);
    let color = |o: &mut String, tag: &str, i: u16| {
        if let Some(c) = l.color(i) {
            let _ = write!(o, "<{tag} rgb=\"FF{c:06X}\"/>");
        }
    };
    let (mut font, mut number, mut border, mut fill) = (String::new(), String::new(), String::new(), String::new());
    let mut p = 6;
    if flags & 0x0200_0000 != 0 {
        if u16_(d, 4) & 1 != 0 {
            // A format of its own: its size, and the text.
            let size = u16_(d, p) as usize;
            if let Some(c) = L::at(d, p + 2).u16().and_then(|n| {
                let mut r = L::at(d, p + 4);
                l.chars(&mut r, n as usize)
            }) {
                number.push_str("<numFmt numFmtId=\"200\" formatCode=\"");
                xml_escape(&mut number, &c);
                number.push_str("\"/>");
            }
            p += size.max(2);
        } else {
            let id = d.get(p + 1).copied().unwrap_or(0);
            if let Some((_, c)) = l.formats.iter().find(|f| f.0 == id as u16) {
                let _ = write!(number, "<numFmt numFmtId=\"{id}\" formatCode=\"");
                xml_escape(&mut number, c);
                number.push_str("\"/>");
            }
            p += 2;
        }
    }
    if flags & 0x0400_0000 != 0 {
        let f = d.get(p..p + 118).unwrap_or(&[]);
        let (options, weight, same) = (u32_(f, 68), u16_(f, 72), u32_(f, 88));
        if !f.is_empty() {
            if same & 2 == 0 {
                font.push_str(if weight >= 600 { "<b/>" } else { "<b val=\"0\"/>" });
                font.push_str(if options & 2 != 0 { "<i/>" } else { "<i val=\"0\"/>" });
            }
            if same & 0x80 == 0 {
                font.push_str(if options & 0x80 != 0 { "<strike/>" } else { "<strike val=\"0\"/>" });
            }
            if u32_(f, 96) == 0 {
                font.push_str(match f[76] {
                    0 => "<u val=\"none\"/>",
                    2 | 0x22 => "<u val=\"double\"/>",
                    _ => "<u/>",
                });
            }
            let i = u32_(f, 80);
            if i < 64 {
                color(&mut font, "color", i as u16);
            }
        }
        p += 118;
    }
    if flags & 0x0800_0000 != 0 {
        p += 8;
    }
    if flags & 0x1000_0000 != 0 {
        let (styles, a, b) = (u16_(d, p), u16_(d, p + 2), u16_(d, p + 4));
        for (k, (side, i)) in [("left", a & 0x7F), ("right", a >> 7 & 0x7F), ("top", b & 0x7F), ("bottom", b >> 7 & 0x7F)].into_iter().enumerate() {
            if flags & (0x400 << k) == 0 {
                let s = super::output::STROKES.get((styles >> (4 * k) & 0xF) as usize).copied().unwrap_or("");
                if s.is_empty() {
                    let _ = write!(border, "<{side}/>");
                } else {
                    let _ = write!(border, "<{side} style=\"{s}\">");
                    color(&mut border, "color", i);
                    let _ = write!(border, "</{side}>");
                }
            }
        }
        p += 8;
    }
    if flags & 0x2000_0000 != 0 {
        let (pattern, colors) = (u16_(d, p) >> 10, u16_(d, p + 2));
        fill.push_str("<patternFill");
        if flags & 0x1_0000 == 0 {
            let _ = write!(fill, " patternType=\"{}\"", super::output::PATTERNS.get(pattern as usize).unwrap_or(&"solid"));
        }
        fill.push('>');
        if flags & 0x2_0000 == 0 {
            color(&mut fill, "fgColor", colors & 0x7F);
        }
        if flags & 0x4_0000 == 0 {
            color(&mut fill, "bgColor", colors >> 7 & 0x7F);
        }
        fill.push_str("</patternFill>");
    }
    let wrap = |t: &str, x: String| if x.is_empty() { x } else { format!("<{t}>{x}</{t}>") };
    format!("<dxf>{}{number}{}{}</dxf>", wrap("font", font), wrap("fill", fill), wrap("border", border))
}

/// DV: one validation, as XLSX.
pub(crate) fn validation(l: &Workbook, d: &[u8]) -> Option<String> {
    let mut r = L::new(d);
    let g = r.u32()?;
    let mut text = || {
        let s = l.string(&mut r, true)?;
        Some(s.trim_end_matches('\0').to_string())
    };
    let [prompt_title, error_title, prompt, error] = [text()?, text()?, text()?, text()?];
    let mut tokens = || {
        let n = r.u16()? as usize;
        r.skip(2)?;
        r.bytes(n)
    };
    let (a, b) = (tokens()?, tokens()?);
    let ranges = ranges(&mut r)?;
    if ranges.is_empty() {
        return None;
    }
    const KINDS: [&str; 8] = ["none", "whole", "decimal", "list", "date", "time", "textLength", "custom"];
    const OPS: [&str; 8] = ["between", "notBetween", "equal", "notEqual", "greaterThan", "lessThan", "greaterThanOrEqual", "lessThanOrEqual"];
    let kind = KINDS.get((g & 0xF) as usize)?;
    let mut o = format!("<dataValidation type=\"{kind}\"");
    match g >> 4 & 7 {
        1 => o.push_str(" errorStyle=\"warning\""),
        2 => o.push_str(" errorStyle=\"information\""),
        _ => {}
    }
    if matches!(g & 0xF, 1 | 2 | 4 | 5 | 6) {
        let _ = write!(o, " operator=\"{}\"", OPS.get((g >> 20 & 0xF) as usize)?);
    }
    for (bit, name) in [(8, "allowBlank"), (9, "showDropDown"), (18, "showInputMessage"), (19, "showErrorMessage")] {
        if g >> bit & 1 != 0 {
            let _ = write!(o, " {name}=\"1\"");
        }
    }
    for (name, t) in [("errorTitle", error_title), ("error", error), ("promptTitle", prompt_title), ("prompt", prompt)] {
        if !t.is_empty() {
            let _ = write!(o, " {name}=\"");
            // A plain line break in an attribute would be read as a space.
            let mut x = String::new();
            xml_escape(&mut x, &t.replace("\r\n", "\n").replace('\r', "\n"));
            o.push_str(&x.replace('\n', "&#10;"));
            o.push('"');
        }
    }
    let _ = write!(o, " sqref=\"{}\">", sqref(&ranges));
    for (tag, x) in [("formula1", a), ("formula2", b)] {
        // Only between two values is there a second one, whatever the file says.
        if x.is_empty() || (tag == "formula2" && !(matches!(g & 0xF, 1 | 2 | 4 | 5 | 6) && g >> 20 & 0xF < 2)) {
            continue;
        }
        let mut f = formula::translate(l, x, &[], base(&ranges), false)?;
        if g >> 7 & 1 != 0 {
            // The values of a list written by hand are separated by a zero.
            f = f.replace('\0', ",");
        }
        let _ = write!(o, "<{tag}>");
        xml_escape(&mut o, &f);
        let _ = write!(o, "</{tag}>");
    }
    o.push_str("</dataValidation>");
    Some(o)
}
