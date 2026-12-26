//! While a formula is typed, the cells it names have a colour on the sheet and their names have it in
//! the text, as in the other spreadsheets.
use super::sheet::{CellEdit, POINTED};
use crate::sheet_view::SheetView;
use ::spreadsheet::{cell_ref, r1c1, Range, Workbook, MAX_COLS, MAX_ROWS};

/// A piece of the text and its colour.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Tint {
    pub at: std::ops::Range<usize>,
    pub color: u32,
}
/// They follow one another; the same cells always have the same.
const COLORS: [u32; 7] = [0x2F6FDE, 0xCF3B2F, 0x8A3FC0, 0x2C8A3C, 0xB8468E, 0x1E8C96, 0x9A6A12];
/// References with a colour, and length of the text that is looked at: past that it is not read.
const MOST: usize = 200;
const LONGEST: usize = 16_384;

/// A reference in a text: where it is, its sheet if it says one, and its cells.
#[derive(Debug, PartialEq)]
pub(super) struct Named<'a> {
    pub at: std::ops::Range<usize>,
    pub sheet: Option<std::borrow::Cow<'a, str>>,
    pub range: Range,
}

/// `B2`, `$B$2:C5`, `A:B` or `3:4`.
fn cells(s: &str) -> Option<Range> {
    let (a, b) = s.split_once(':').unwrap_or((s, s));
    if let (Some(a), Some(b)) = (cell_ref(a), cell_ref(b)) {
        let r = Range { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) };
        return (r.f1 < MAX_ROWS && r.c1 < MAX_COLS).then_some(r);
    }
    if !s.contains(':') {
        return None;
    }
    let bare = |s: &str| s.strip_prefix('$').unwrap_or(s).to_string();
    let (a, b) = (bare(a), bare(b));
    let row = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten().filter(|n| (1..=MAX_ROWS).contains(n)).map(|n| n - 1);
    if let (Some(a), Some(b)) = (row(&a), row(&b)) {
        return Some(Range { f0: a.min(b), f1: a.max(b), c0: 0, c1: MAX_COLS - 1 });
    }
    let column = |s: &str| (s.len() < 4 && s.bytes().all(|b| b.is_ascii_alphabetic())).then(|| cell_ref(&format!("{s}1"))).flatten().filter(|p| p.1 < MAX_COLS).map(|p| p.1);
    let (a, b) = (column(&a)?, column(&b)?);
    Some(Range { f0: 0, f1: MAX_ROWS - 1, c0: a.min(b), c1: a.max(b) })
}

/// The references of a formula as it is shown. Those of several sheets, of other books and of the
/// columns of a table are left out.
pub(super) fn references(t: &str) -> Vec<Named<'_>> {
    let mut o = vec![];
    if t.len() > LONGEST {
        return o;
    }
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | ':' | '\\');
    let (mut i, mut sheet, mut start, mut depth) = (0, None, 0, 0usize);
    while let Some(c) = t[i..].chars().next() {
        let from = i;
        // Up to the quote that closes, those in pairs being part of it.
        let quoted = |q: char| {
            let mut k = i + 1;
            while let Some(p) = t[k..].find(q) {
                k += p + 1;
                if !t[k..].starts_with(q) {
                    return Some(k);
                }
                k += 1;
            }
            None
        };
        match c {
            '"' => {
                let Some(k) = quoted('"') else { break };
                i = k;
            }
            '\'' => {
                let Some(k) = quoted('\'') else { break };
                i = k;
                if t[k..].starts_with('!') && depth == 0 {
                    let name = &t[from + 1..k - 1];
                    (sheet, start, i) = (Some(name.replace("''", "'").into()), from, k + 1);
                    continue;
                }
            }
            '[' | ']' => {
                depth = if c == '[' { depth + 1 } else { depth.saturating_sub(1) };
                i += 1;
                // `[1]Hoja!A1` is of another book: the word that follows goes with it.
                if c == ']' {
                    i += t[i..].find(|c: char| !word(c) && c != '!').unwrap_or(t.len() - i);
                }
            }
            _ if word(c) => {
                i += t[i..].find(|c: char| !word(c)).unwrap_or(t.len() - i);
                let w = &t[from..i];
                if t[i..].starts_with('!') && depth == 0 {
                    (sheet, start) = (Some(w.into()), from);
                    i += 1;
                    continue;
                }
                let call = t[i..].starts_with(['(', '[']);
                if depth == 0 && !call && o.len() < MOST {
                    if let Some(range) = cells(w) {
                        let at = if sheet.is_some() { start } else { from }..i;
                        o.push(Named { at, sheet: sheet.take(), range });
                    }
                }
            }
            _ => i += c.len_utf8(),
        }
        sheet = None;
    }
    o
}

/// The sheet that a reference is of: that of the cell if it does not say it.
fn sheet_of(l: &Workbook, own: usize, name: Option<&str>) -> Option<usize> {
    let Some(name) = name else { return Some(own) };
    let name = name.to_lowercase();
    l.sheets.iter().position(|h| h.name.to_lowercase() == name)
}

/// Gives a colour to what the formula of `c` names, and to its cells in the sheet that is seen.
pub(super) fn mark(c: &mut CellEdit, v: &mut SheetView) {
    c.named.clear();
    if !c.field.text.starts_with(['=', '+', '-']) || r1c1::on() || c.rich.is_some() {
        return;
    }
    let mut known: Vec<(Option<usize>, Range)> = vec![];
    for r in references(&c.field.text) {
        let i = sheet_of(&v.workbook, c.sheet, r.sheet.as_deref());
        if i.is_none() {
            continue;
        }
        // The one that is being pointed at has its own mark.
        if c.arrowhead.is_some_and(|a| a.0.0 == r.at.start) {
            c.named.push(Tint { at: r.at, color: POINTED });
            continue;
        }
        let k = known.iter().position(|x| *x == (i, r.range)).unwrap_or_else(|| {
            known.push((i, r.range));
            known.len() - 1
        });
        let color = COLORS[k % COLORS.len()];
        c.named.push(Tint { at: r.at, color });
        if i == Some(v.idx) && !v.named.contains(&(r.range, color)) {
            v.named.push((r.range, color));
        }
    }
}

/// A line of text from byte `begin` to `end`, cut where its colour changes: from where to where, in
/// ems from its left, and with which. The first and the last have no end.
pub(super) fn pieces(tints: &[Tint], shape: &render::Shape, begin: usize, end: usize, color: u32) -> Vec<(f32, f32, u32)> {
    let mut o: Vec<(f32, f32, u32)> = vec![];
    let mut add = |a: usize, b: usize, color: u32| {
        if a < b {
            o.extend(shape.spans(a - begin, b - begin).into_iter().map(|(p, q)| (p, q, color)));
        }
    };
    let mut at = begin;
    for t in tints.iter().filter(|t| t.at.start < end && t.at.end > begin) {
        let (a, b) = (t.at.start.max(at), t.at.end.min(end));
        add(at, a, color);
        add(a, b, t.color);
        at = at.max(b);
    }
    if at == begin {
        return vec![(f32::NEG_INFINITY, f32::INFINITY, color)];
    }
    add(at, end, color);
    if let Some(x) = o.iter_mut().min_by(|a, b| a.0.total_cmp(&b.0)) {
        x.0 = f32::NEG_INFINITY;
    }
    if let Some(x) = o.iter_mut().max_by(|a, b| a.1.total_cmp(&b.1)) {
        x.1 = f32::INFINITY;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(t: &str) -> Vec<String> {
        references(t).iter().map(|r| format!("{}|{}|{}", &t[r.at.clone()], r.sheet.as_deref().unwrap_or(""), r.range.a1())).collect()
    }

    #[test]
    fn what_a_formula_names() {
        assert_eq!(read("=E2*$F$2+SUMA(a1:B3)"), ["E2||E2", "$F$2||F2", "a1:B3||A1:B3"]);
        assert_eq!(read("=Hoja2!A1+'Año 1'!B2:C3&'it''s'!D4"), ["Hoja2!A1|Hoja2|A1", "'Año 1'!B2:C3|Año 1|B2:C3", "'it''s'!D4|it's|D4"]);
        assert_eq!(read("=SUMA(A:B;3:4)"), ["A:B||A1:B1048576", "3:4||A3:XFD4"]);
        // Texts, functions, numbers, names, tables, other books and what is out of the sheet.
        for t in ["=\"A1\"", "=LOG10(2)", "=12+3,5", "=total+x1y", "=Tabla1[A1]", "=[1]Hoja!A1", "=[libro.xlsx]Hoja!B2", "=ZZZ1", "=A9999999", "=\"A1", "='x", "", "=Ene:Dic!B:"] {
            assert!(read(t).is_empty(), "{t}: {:?}", read(t));
        }
        // Another reference after what has none.
        assert_eq!(read("=Tabla1[A1]+B2&\"é\"&C3"), ["B2||B2", "C3||C3"]);
        assert_eq!(read("=Ñu!A1"), ["Ñu!A1|Ñu|A1"]);
        assert!(references(&format!("={}", "A1+".repeat(1000))).len() <= MOST);
        assert!(references(&"A1+".repeat(10_000)).is_empty());
    }
}
