//! A sheet of an .xlsb: its cells, and what goes around them.
use super::formula::{translate, Tokens};
use super::{range, range_text, records, rich, string, styles, text, warning, Book, HEADER, MAX_COLUMNS, MAX_ROWS, NS};
use crate::reading::{u16_, u32_, L};
use crate::write::{col as letters, num, xml_escape, xml_escape_text};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Places of what goes around the cells, in the order XLSX wants.
const PROPERTIES: usize = 0;
const VIEWS: usize = 1;
const DEFAULTS: usize = 2;
const COLUMNS: usize = 3;
const FILTER: usize = 4;
const MERGED: usize = 5;
const LINKS: usize = 6;
const PRINT: usize = 7;
const MARGINS: usize = 8;
const PAGE: usize = 9;
const HEADERS: usize = 10;
const DRAWING: usize = 11;
const LEGACY: usize = 12;

/// A cell not yet written: what comes after it can still change its formula.
#[derive(Default)]
struct Cell<'a> {
    row: u32,
    column: u32,
    style: u32,
    /// `t` of the cell, and its value.
    kind: &'static str,
    value: String,
    formula: Option<Tokens<'a>>,
    array: Option<String>,
}

fn bits(o: &mut String, v: u32, k: &[(u32, &str)]) {
    for (bit, k) in k {
        if v & bit != 0 {
            let _ = write!(o, " {k}=\"1\"");
        }
    }
}

pub fn read<'a>(book: &Book, b: &'a [u8], there: &dyn Fn(&str) -> bool, budget: &mut usize, lost: &mut usize, warnings: &mut Vec<String>) -> String {
    let mut parts: [String; 13] = Default::default();
    let mut o = String::new();
    // Formulas that several cells share, by the cell they are in; true if it is of an array.
    let mut shared: HashMap<(u32, u32), (Tokens<'a>, bool)> = HashMap::new();
    let mut last: Option<Cell<'a>> = None;
    let mut row: Option<u32> = None;
    // What the automatic filter lets through, while it is read.
    let (mut filter, mut criteria): (Option<String>, _) = (None, crate::filters::Columns::default());
    let mut next_row = 0;
    let mut next_column = 0;
    for (t, d) in records(b) {
        // A cell: with its column, or right after the previous one.
        let short = matches!(t, 12..=18);
        if matches!(t, 1..=11 | 62) || short {
            let Some(r) = row else { continue };
            let (column, d) = if short { (next_column, d) } else { (u32_(d, 0), d.get(4..).unwrap_or(&[])) };
            if column < next_column || column >= MAX_COLUMNS {
                continue;
            }
            next_column = column + 1;
            flush(&mut o, book, last.take(), &shared, budget, lost);
            let v = d.get(4..).unwrap_or(&[]);
            let mut c = Cell { row: r, column, style: u32_(d, 0) & 0xFF_FFFF, ..Default::default() };
            // Where the formula begins, after the value.
            let mut p = 1;
            match t {
                2 | 13 => num(&mut c.value, rk(u32_(v, 0))),
                5 | 9 | 16 => {
                    p = 8;
                    num(&mut c.value, L::new(v).f64().unwrap_or(0.));
                }
                3 | 11 | 14 => (c.kind, c.value) = ("e", crate::xls::formula::error(v.first().copied().unwrap_or(42)).into()),
                4 | 10 | 15 => (c.kind, c.value) = ("b", if v.first() == Some(&1) { "1" } else { "0" }.into()),
                7 | 18 => (c.kind, c.value) = ("s", u32_(v, 0).to_string()),
                6 | 8 | 17 => {
                    p = 0;
                    let s = string(v, &mut p).unwrap_or_default();
                    c.kind = if t == 8 { "str" } else { "inlineStr" };
                    if t == 8 {
                        xml_escape_text(&mut c.value, &s);
                    } else {
                        text(&mut c.value, &s);
                    }
                }
                62 => {
                    c.kind = "inlineStr";
                    rich(&mut c.value, book, v, 0);
                }
                _ => {}
            }
            if (8..=11).contains(&t) {
                c.formula = Some(Tokens::read(v, p + 2));
            }
            last = Some(c);
            continue;
        }
        match t {
            0 => {
                flush(&mut o, book, last.take(), &shared, budget, lost);
                let r = u32_(d, 0);
                if row.is_some() {
                    o.push_str("</row>");
                }
                row = None;
                next_column = 0;
                if r < next_row || r >= MAX_ROWS {
                    continue;
                }
                (row, next_row) = (Some(r), r + 1);
                let f = u16_(d, 10) as u32;
                let _ = write!(o, "<row r=\"{}\"", r + 1);
                if f & 0x4000 != 0 {
                    let _ = write!(o, " s=\"{}\" customFormat=\"1\"", u32_(d, 4));
                }
                o.push_str(" ht=\"");
                num(&mut o, u16_(d, 8) as f64 / 20.);
                o.push('"');
                bits(&mut o, f, &[(0x1000, "hidden"), (0x2000, "customHeight"), (0x0800, "collapsed")]);
                if f >> 8 & 7 != 0 {
                    let _ = write!(o, " outlineLevel=\"{}\"", f >> 8 & 7);
                }
                o.push('>');
            }
            // Shared formula and array formula, right after the first cell that uses them.
            426 | 427 => {
                let f = Tokens::read(d, if t == 426 { 17 } else { 16 });
                if let Some(c) = &mut last {
                    shared.insert((c.row, c.column), (f, t == 426));
                    if t == 426 {
                        c.formula = Some(f);
                        c.array = range_text(range(d, 0));
                    }
                }
            }
            147 => {
                let f = u16_(d, 0) as u32;
                let x = &mut parts[PROPERTIES];
                x.push_str("<sheetPr>");
                styles::color(x, "tabColor", d.get(3..).unwrap_or(&[]));
                if f & 0xC0 != 0xC0 {
                    let _ = write!(x, "<outlinePr summaryBelow=\"{}\" summaryRight=\"{}\"/>", f >> 6 & 1, f >> 7 & 1);
                }
                if f & 0x100 != 0 {
                    x.push_str("<pageSetUpPr fitToPage=\"1\"/>");
                }
                x.push_str("</sheetPr>");
            }
            137 if parts[VIEWS].is_empty() => {
                let f = u16_(d, 0) as u32;
                let x = &mut parts[VIEWS];
                x.push_str("<sheetView");
                bits(x, f, &[(2, "showFormulas"), (0x20, "rightToLeft"), (0x40, "tabSelected")]);
                for (bit, k) in [(4, "showGridLines"), (8, "showRowColHeaders"), (0x10, "showZeros")] {
                    if f & bit == 0 {
                        let _ = write!(x, " {k}=\"0\"");
                    }
                }
                let zoom = u16_(d, 18);
                if (10..=400).contains(&zoom) && zoom != 100 {
                    let _ = write!(x, " zoomScale=\"{zoom}\"");
                }
                x.push_str(" workbookViewId=\"0\">");
            }
            151 if parts[VIEWS].ends_with('>') && !parts[VIEWS].contains("<pane") => {
                let mut l = L::new(d);
                let (w, h) = (l.f64().unwrap_or(0.), l.f64().unwrap_or(0.));
                let frozen = d.get(28).is_some_and(|f| f & 3 != 0);
                let x = &mut parts[VIEWS];
                if w.is_finite() && h.is_finite() && (w > 0. || h > 0.) && u32_(d, 16) < MAX_ROWS && u32_(d, 20) < MAX_COLUMNS {
                    let _ = write!(x, "<pane xSplit=\"{w}\" ySplit=\"{h}\" topLeftCell=\"");
                    letters(x, u32_(d, 20));
                    let _ = write!(x, "{}\" activePane=\"{}\"", u32_(d, 16) + 1, ["bottomRight", "topRight", "bottomLeft", "topLeft"][(u32_(d, 24) as usize).min(3)]);
                    x.push_str(if frozen { " state=\"frozen\"/>" } else { "/>" });
                }
            }
            485 => {
                let x = &mut parts[DEFAULTS];
                x.clear();
                x.push_str("<sheetFormatPr");
                let w = u32_(d, 0);
                if w < 255 * 256 {
                    let _ = write!(x, " defaultColWidth=\"{}\"", w as f64 / 256.);
                }
                let _ = write!(x, " baseColWidth=\"{}\" defaultRowHeight=\"{}\"", u16_(d, 4), u16_(d, 6) as f64 / 20.);
                bits(x, u16_(d, 8) as u32, &[(1, "customHeight"), (2, "zeroHeight")]);
                x.push_str("/>");
            }
            60 => {
                let (a, b, f) = (u32_(d, 0), u32_(d, 4).min(MAX_COLUMNS - 1), u16_(d, 16) as u32);
                if a <= b {
                    let x = &mut parts[COLUMNS];
                    let _ = write!(x, "<col min=\"{}\" max=\"{}\" width=\"{}\" style=\"{}\"", a + 1, b + 1, u32_(d, 8).min(255 * 256) as f64 / 256., u32_(d, 12));
                    bits(x, f, &[(1, "hidden"), (2, "customWidth"), (4, "bestFit"), (0x1000, "collapsed")]);
                    if f >> 8 & 7 != 0 {
                        let _ = write!(x, " outlineLevel=\"{}\"", f >> 8 & 7);
                    }
                    x.push_str("/>");
                }
            }
            161 => {
                filter = range_text(range(d, 0)).filter(|_| parts[FILTER].is_empty());
                criteria = Default::default();
                if let Some(r) = &filter {
                    let _ = write!(parts[FILTER], "<autoFilter ref=\"{r}\"/>");
                }
            }
            162 => {
                filter = None;
            }
            163..=175 => {
                let mut x = String::new();
                if filter.is_some() && criteria.record(t, d, &mut x) && !x.is_empty() {
                    let p = &mut parts[FILTER];
                    let end = if p.ends_with("</autoFilter>") { 13 } else { 2 };
                    p.truncate(p.len() - end);
                    let _ = write!(p, "{}{x}</autoFilter>", if end == 2 { ">" } else { "" });
                }
                if std::mem::take(&mut criteria.lost) {
                    warning(warnings, crate::xls::FILTERS);
                }
            }
            176 => {
                if let Some(r) = range_text(range(d, 0)) {
                    let _ = write!(parts[MERGED], "<mergeCell ref=\"{r}\"/>");
                }
            }
            494 => {
                if let Some(r) = range_text(range(d, 0)) {
                    let x = &mut parts[LINKS];
                    let _ = write!(x, "<hyperlink ref=\"{r}\"");
                    let mut p = 16;
                    for k in ["r:id", "location", "tooltip", "display"] {
                        if let Some(s) = string(d, &mut p).filter(|s| !s.is_empty() && (k != "r:id" || there(s))) {
                            let _ = write!(x, " {k}=\"");
                            xml_escape(x, &s);
                            x.push('"');
                        }
                    }
                    x.push_str("/>");
                }
            }
            477 => {
                let x = &mut parts[PRINT];
                x.clear();
                x.push_str("<printOptions");
                bits(x, u16_(d, 0) as u32, &[(1, "horizontalCentered"), (2, "verticalCentered"), (4, "headings"), (8, "gridLines")]);
                x.push_str("/>");
            }
            476 if d.len() >= 48 => {
                let x = &mut parts[MARGINS];
                x.clear();
                x.push_str("<pageMargins");
                let mut l = L::new(d);
                for k in ["left", "right", "top", "bottom", "header", "footer"] {
                    let v = l.f64().filter(|v| (0. ..=100.).contains(v)).unwrap_or(0.75);
                    let _ = write!(x, " {k}=\"{v}\"");
                }
                x.push_str("/>");
            }
            478 => {
                let f = u16_(d, 32);
                let x = &mut parts[PAGE];
                x.clear();
                let _ = write!(x, "<pageSetup paperSize=\"{}\" scale=\"{}\" fitToWidth=\"{}\" fitToHeight=\"{}\" orientation=\"{}\"", u32_(d, 0).min(1000), u32_(d, 4).clamp(10, 400), u32_(d, 24).min(32767), u32_(d, 28).min(32767), if f & 2 != 0 { "landscape" } else { "portrait" });
                if f & 1 != 0 {
                    x.push_str(" pageOrder=\"overThenDown\"");
                }
                if f & 0x20 != 0 {
                    x.push_str(if f & 0x100 != 0 { " cellComments=\"atEnd\"" } else { " cellComments=\"asDisplayed\"" });
                }
                x.push_str("/>");
            }
            479 => {
                let x = &mut parts[HEADERS];
                x.clear();
                x.push_str("<headerFooter");
                bits(x, u16_(d, 0) as u32, &[(1, "differentOddEven"), (2, "differentFirst")]);
                x.push('>');
                let mut p = 2;
                for k in ["oddHeader", "oddFooter", "evenHeader", "evenFooter", "firstHeader", "firstFooter"] {
                    if let Some(s) = string(d, &mut p).filter(|s| !s.is_empty()) {
                        let _ = write!(x, "<{k}>");
                        xml_escape(x, &s);
                        let _ = write!(x, "</{k}>");
                    }
                }
                x.push_str("</headerFooter>");
            }
            550 | 551 => {
                if let Some(id) = string(d, &mut 0).filter(|i| there(i)) {
                    let (k, tag) = if t == 550 { (DRAWING, "drawing") } else { (LEGACY, "legacyDrawing") };
                    parts[k] = format!("<{tag} r:id=\"");
                    xml_escape(&mut parts[k], &id);
                    parts[k].push_str("\"/>");
                }
            }
            461 | 1045 => warning(warnings, "el formato condicional no se traduce"),
            573 => warning(warnings, "la validación de datos no se traduce"),
            535 => warning(warnings, "la protección de la hoja no se conserva"),
            _ => {}
        }
    }
    flush(&mut o, book, last, &shared, budget, lost);
    if row.is_some() {
        o.push_str("</row>");
    }
    if !parts[VIEWS].is_empty() {
        parts[VIEWS].push_str("</sheetView>");
    }
    let mut x = String::with_capacity(o.len() + 2048);
    let _ = write!(x, "{HEADER}<worksheet {NS}>");
    for (k, p) in parts.iter().enumerate() {
        if k == FILTER {
            let _ = write!(x, "<sheetData>{o}</sheetData>");
        }
        let tag = [(VIEWS, "sheetViews"), (COLUMNS, "cols"), (MERGED, "mergeCells"), (LINKS, "hyperlinks")].iter().find(|t| t.0 == k).map(|t| t.1);
        match tag {
            _ if p.is_empty() => {}
            Some(t) => {
                let _ = write!(x, "<{t}>{p}</{t}>");
            }
            None => x.push_str(p),
        }
    }
    x.push_str("</worksheet>");
    x
}

/// Number of 30 bits: whole or the top of a real one, perhaps over a hundred.
fn rk(v: u32) -> f64 {
    let n = if v & 2 != 0 { (v as i32 >> 2) as f64 } else { f64::from_bits((v as u64 & 0xFFFF_FFFC) << 32) };
    if v & 1 != 0 { n / 100. } else { n }
}

fn flush(o: &mut String, book: &Book, c: Option<Cell>, shared: &HashMap<(u32, u32), (Tokens, bool)>, budget: &mut usize, lost: &mut usize) {
    let Some(c) = c else { return };
    let mut f = None;
    if let Some(t) = c.formula {
        let follows = t.elsewhere().and_then(|k| shared.get(&k)).is_some_and(|s| s.1);
        f = match t.elsewhere() {
            // The other cells of an array only have their value.
            Some(k) => shared.get(&k).filter(|s| !s.1).and_then(|s| translate(book, &s.0, (c.row, c.column), budget)),
            None => translate(book, &t, (c.row, c.column), budget),
        };
        *lost += (f.is_none() && !follows) as usize;
    }
    o.push_str("<c r=\"");
    letters(o, c.column);
    let _ = write!(o, "{}\"", c.row + 1);
    if c.style != 0 {
        let _ = write!(o, " s=\"{}\"", c.style);
    }
    if !c.kind.is_empty() {
        let _ = write!(o, " t=\"{}\"", c.kind);
    }
    if c.value.is_empty() && c.kind.is_empty() && f.is_none() {
        return o.push_str("/>");
    }
    o.push('>');
    if let Some(f) = f {
        match c.array {
            Some(r) => { let _ = write!(o, "<f t=\"array\" ref=\"{r}\">"); }
            None => o.push_str("<f>"),
        }
        xml_escape(o, &f);
        o.push_str("</f>");
    }
    let tag = if c.kind == "inlineStr" { "is" } else { "v" };
    let _ = write!(o, "<{tag}>{}</{tag}></c>", c.value);
}

/// A sheet that is only a chart: its drawing, if its relationship is `there`.
pub fn chart(b: &[u8], there: &dyn Fn(&str) -> bool) -> String {
    let mut o = format!("{HEADER}<chartsheet {NS}><sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>");
    if let Some(id) = records(b).find(|r| r.0 == 550).and_then(|r| string(r.1, &mut 0)).filter(|i| there(i)) {
        o.push_str("<drawing r:id=\"");
        xml_escape(&mut o, &id);
        o.push_str("\"/>");
    }
    o + "</chartsheet>"
}

/// The notes of the cells.
pub fn comments(book: &Book, b: &[u8]) -> String {
    let mut o = format!("{HEADER}<comments {NS}><authors>");
    let mut list = String::new();
    let mut place = None;
    for (t, d) in records(b) {
        match t {
            632 => {
                o.push_str("<author>");
                xml_escape(&mut o, &string(d, &mut 0).unwrap_or_default());
                o.push_str("</author>");
            }
            635 => place = range_text(range(d, 4)).map(|r| (r, u32_(d, 0))),
            637 => {
                if let Some((r, author)) = place.take() {
                    let _ = write!(list, "<comment ref=\"{r}\" authorId=\"{author}\"><text>");
                    rich(&mut list, book, d, 0);
                    list.push_str("</text></comment>");
                }
            }
            _ => {}
        }
    }
    let _ = write!(o, "</authors><commentList>{list}</commentList></comments>");
    o
}
