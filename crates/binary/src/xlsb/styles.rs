//! `styles.bin`: number formats, fonts, fills, borders and cell formats, in the same order.
use super::{records, string, HEADER, NS};
use crate::reading::{u16_, u32_, L};
use crate::write::{num, xml_escape};
use std::fmt::Write as _;

const PATTERNS: [&str; 19] = [
    "none", "solid", "mediumGray", "darkGray", "lightGray", "darkHorizontal", "darkVertical", "darkDown", "darkUp", "darkGrid",
    "darkTrellis", "lightHorizontal", "lightVertical", "lightDown", "lightUp", "lightGrid", "lightTrellis", "gray125", "gray0625",
];
const LINES: [&str; 14] = [
    "none", "thin", "medium", "dashed", "dotted", "thick", "double", "hair", "mediumDashed", "dashDot", "mediumDashDot", "dashDotDot",
    "mediumDashDotDot", "slantDashDot",
];

/// A colour of eight bytes as an element, if it is not the automatic one.
pub fn color(o: &mut String, tag: &str, d: &[u8]) {
    let Some(d) = d.get(..8) else { return };
    let _ = match d[0] >> 1 {
        1 => write!(o, "<{tag} indexed=\"{}\"", d[1]),
        2 => write!(o, "<{tag} rgb=\"FF{:02X}{:02X}{:02X}\"", d[4], d[5], d[6]),
        3 => write!(o, "<{tag} theme=\"{}\"", d[1]),
        _ => return,
    };
    let tint = u16_(d, 2) as i16;
    if tint != 0 {
        o.push_str(" tint=\"");
        num(o, (tint as f64 / 32767. * 1e6).round() / 1e6);
        o.push('"');
    }
    o.push_str("/>");
}

/// The font, inside `font` or as the format of a run, which gives its name another tag.
fn font(o: &mut String, d: &[u8], name: &str) {
    let flags = u16_(d, 2);
    if u16_(d, 4) >= 600 {
        o.push_str("<b/>");
    }
    for (bit, t) in [(2, "i"), (8, "strike"), (0x10, "outline"), (0x20, "shadow")] {
        if flags & bit != 0 {
            let _ = write!(o, "<{t}/>");
        }
    }
    let byte = |i: usize| d.get(i).copied().unwrap_or(0);
    match byte(8) {
        0 => {}
        1 => o.push_str("<u/>"),
        u => {
            let _ = write!(o, "<u val=\"{}\"/>", match u { 2 => "double", 0x21 => "singleAccounting", 0x22 => "doubleAccounting", _ => "single" });
        }
    }
    if let Some(v) = [None, Some("superscript"), Some("subscript")].get(u16_(d, 6) as usize).copied().flatten() {
        let _ = write!(o, "<vertAlign val=\"{v}\"/>");
    }
    o.push_str("<sz val=\"");
    num(o, u16_(d, 0) as f64 / 20.);
    o.push_str("\"/>");
    color(o, "color", d.get(12..).unwrap_or(&[]));
    let mut p = 21;
    if let Some(n) = string(d, &mut p).filter(|n| !n.is_empty()) {
        let _ = write!(o, "<{name} val=\"");
        // It is repeated in every run that uses it.
        xml_escape(o, &n.chars().take(255).collect::<String>());
        o.push_str("\"/>");
    }
    let _ = write!(o, "<family val=\"{}\"/>", byte(9).min(14));
    if let Some(s) = [None, Some("major"), Some("minor")].get(byte(20) as usize).copied().flatten() {
        let _ = write!(o, "<scheme val=\"{s}\"/>");
    }
}

fn fill(o: &mut String, d: &[u8]) {
    o.push_str("<fill>");
    let pattern = u32_(d, 0);
    if pattern == 40 {
        let mut r = L::at(d, 20);
        let kind = r.u32().unwrap_or(0);
        let mut v = [0.; 5];
        v.iter_mut().for_each(|v| *v = r.f64().filter(|v| v.is_finite()).unwrap_or(0.));
        o.push_str("<gradientFill");
        if kind == 1 {
            o.push_str(" type=\"path\"");
        }
        for (k, v) in ["degree", "left", "right", "top", "bottom"].iter().zip(v).filter(|x| x.1 != 0.) {
            let _ = write!(o, " {k}=\"{v}\"");
        }
        o.push('>');
        for _ in 0..r.u32().unwrap_or(0).min(256) {
            let (Some(c), Some(p)) = (r.bytes(8), r.f64()) else { break };
            let _ = write!(o, "<stop position=\"{}\">", if p.is_finite() { p } else { 0. });
            color(o, "color", c);
            o.push_str("</stop>");
        }
        o.push_str("</gradientFill>");
    } else {
        let _ = write!(o, "<patternFill patternType=\"{}\">", PATTERNS.get(pattern as usize).unwrap_or(&"none"));
        color(o, "fgColor", d.get(4..).unwrap_or(&[]));
        color(o, "bgColor", d.get(12..).unwrap_or(&[]));
        o.push_str("</patternFill>");
    }
    o.push_str("</fill>");
}

fn border(o: &mut String, d: &[u8]) {
    let flags = d.first().copied().unwrap_or(0);
    o.push_str("<border");
    for (bit, k) in [(2, "diagonalUp"), (1, "diagonalDown")] {
        if flags & bit != 0 {
            let _ = write!(o, " {k}=\"1\"");
        }
    }
    o.push('>');
    for (k, i) in [("left", 2), ("right", 3), ("top", 0), ("bottom", 1), ("diagonal", 4)] {
        let b = d.get(1 + 10 * i..).unwrap_or(&[]);
        match LINES.get(u16_(b, 0) as usize & 0xFF).filter(|_| u16_(b, 0) & 0xFF != 0) {
            Some(s) => {
                let _ = write!(o, "<{k} style=\"{s}\">");
                color(o, "color", b.get(2..).unwrap_or(&[]));
                let _ = write!(o, "</{k}>");
            }
            None => { let _ = write!(o, "<{k}/>"); }
        }
    }
    o.push_str("</border>");
}

fn format(o: &mut String, d: &[u8], cell: bool) {
    let id = |i| u16_(d, i);
    let _ = write!(o, "<xf numFmtId=\"{}\" fontId=\"{}\" fillId=\"{}\" borderId=\"{}\"", id(2), id(4), id(6), id(8));
    if cell {
        let _ = write!(o, " xfId=\"{}\"", if id(0) == 0xFFFF { 0 } else { id(0) });
        for (i, k) in [(2, "NumberFormat"), (4, "Font"), (6, "Fill"), (8, "Border")] {
            if id(i) != 0 {
                let _ = write!(o, " apply{k}=\"1\"");
            }
        }
    }
    let f = u32_(d, 10);
    let mut a = String::new();
    if let Some(h) = ["", "left", "center", "right", "fill", "justify", "centerContinuous", "distributed"].get((f >> 16 & 7) as usize).filter(|h| !h.is_empty()) {
        let _ = write!(a, " horizontal=\"{h}\"");
    }
    if let Some(v) = ["top", "center", "", "justify", "distributed"].get((f >> 19 & 7) as usize).filter(|v| !v.is_empty()) {
        let _ = write!(a, " vertical=\"{v}\"");
    }
    for (v, k) in [(f & 0xFF, "textRotation"), (f >> 8 & 0xFF, "indent"), (f >> 22 & 1, "wrapText"), (f >> 24 & 1, "shrinkToFit"), (f >> 26 & 3, "readingOrder")] {
        if v != 0 {
            let _ = write!(a, " {k}=\"{v}\"");
        }
    }
    let (locked, hidden) = (f >> 28 & 1 != 0, f >> 29 & 1 != 0);
    if !a.is_empty() {
        o.push_str(" applyAlignment=\"1\"");
    }
    if !locked || hidden {
        o.push_str(" applyProtection=\"1\"");
    }
    o.push('>');
    if !a.is_empty() {
        let _ = write!(o, "<alignment{a}/>");
    }
    if !locked || hidden {
        let _ = write!(o, "<protection locked=\"{}\" hidden=\"{}\"/>", locked as u8, hidden as u8);
    }
    o.push_str("</xf>");
}

/// The styles as XML and, apart, the fonts as the format of a run.
pub fn read(b: &[u8]) -> (String, Vec<String>) {
    let mut fonts = vec![];
    // Number formats, fonts, fills, borders, formats of the styles, formats of the cells,
    // named styles and palette.
    let mut s: [String; 8] = Default::default();
    let mut cells = true;
    for (t, d) in records(b) {
        match t {
            44 => {
                let mut p = 2;
                let code = string(d, &mut p).unwrap_or_default();
                let _ = write!(s[0], "<numFmt numFmtId=\"{}\" formatCode=\"", u16_(d, 0));
                xml_escape(&mut s[0], &code);
                s[0].push_str("\"/>");
            }
            43 => {
                s[1].push_str("<font>");
                font(&mut s[1], d, "name");
                s[1].push_str("</font>");
                let mut run = String::from("<rPr>");
                font(&mut run, d, "rFont");
                fonts.push(run + "</rPr>");
            }
            45 => fill(&mut s[2], d),
            46 => border(&mut s[3], d),
            626 => cells = false,
            617 => cells = true,
            47 => format(&mut s[if cells { 5 } else { 4 }], d, cells),
            48 => {
                let mut p = 8;
                let name = string(d, &mut p).unwrap_or_default();
                s[6].push_str("<cellStyle name=\"");
                xml_escape(&mut s[6], &name);
                let _ = write!(s[6], "\" xfId=\"{}\"", u32_(d, 0));
                if u16_(d, 4) & 1 != 0 {
                    let _ = write!(s[6], " builtinId=\"{}\"", d.get(6).unwrap_or(&0));
                }
                s[6].push_str("/>");
            }
            475 if d.len() >= 3 => {
                let _ = write!(s[7], "<rgbColor rgb=\"00{:02X}{:02X}{:02X}\"/>", d[0], d[1], d[2]);
            }
            _ => {}
        }
    }
    // The least a workbook has.
    for (k, x) in [(1, "<font><sz val=\"11\"/><name val=\"Calibri\"/></font>"), (2, "<fill><patternFill patternType=\"none\"/></fill>"), (3, "<border/>"), (4, "<xf/>"), (5, "<xf xfId=\"0\"/>")] {
        if s[k].is_empty() {
            s[k].push_str(x);
        }
    }
    let mut o = format!("{HEADER}<styleSheet {NS}>");
    for (k, tag) in ["numFmts", "fonts", "fills", "borders", "cellStyleXfs", "cellXfs", "cellStyles"].iter().enumerate() {
        if !s[k].is_empty() {
            let _ = write!(o, "<{tag}>{}</{tag}>", s[k]);
        }
    }
    if !s[7].is_empty() {
        let _ = write!(o, "<colors><indexedColors>{}</indexedColors></colors>", s[7]);
    }
    o.push_str("</styleSheet>");
    (o, fonts)
}
