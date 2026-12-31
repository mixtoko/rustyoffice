use ooxml::light_sort::LightSort;
use crate::arrays::{Array, Fill, MAX_ARRAYS};
use crate::styles::Styles;
use crate::*;
use ooxml::xml::{number, Ev, Reader, Node};
use ooxml::{Package, Relationships};
use std::path::Path;

/// Said when it is opened: it cannot be saved over what is not shown.
const TOO_LARGE: &str = "hoja demasiado grande: se muestra incompleta. Para tenerla entera, divídela en varios archivos con el programa que la hizo";
const EMU: f64 = 9525.;
/// Cells of all the arrays of a sheet that are computed.
const MAX_FILLED: u64 = 8 << 20;
/// Text that is kept: of the list of all, and of the cells of each sheet.
const MAX_TEXTS: usize = 1 << 30;

fn large_range() -> Error {
    Error::Large
}

/// Text of `on` or `is`, with its runs if it has its own formatting. Ignores the phonetic guide.
pub(crate) fn read_si(l: &mut Reader, e: &Styles, fonts: &mut crate::rich::Fonts) -> Result<(String, Vec<Run>), Error> {
    let (mut t, mut v) = (String::new(), vec![]);
    loop {
        match l.next()? {
            Ev::Open => match l.name() {
                b"t" => {
                    let mut x = l.text_until_end()?;
                    ooxml::unescape(&mut x);
                    t.push_str(&x);
                }
                b"r" => {
                    if !fonts.1.one_more() {
                        return Err(large_range());
                    }
                    let n = l.passing_node()?;
                    let p = n.child("rPr");
                    if p.is_some() || !v.is_empty() {
                        // Without its own formatting the cell's one is used.
                        if v.is_empty() && !t.is_empty() {
                            v.push(Run { begin: 0, font: fonts.read(None, e) });
                        }
                        v.push(Run { begin: t.len(), font: fonts.read(p, e) });
                    }
                    if let Some(x) = n.child("t") {
                        let mut x = x.text.clone();
                        ooxml::unescape(&mut x);
                        t.push_str(&x);
                    }
                }
                _ => {
                    l.text_until_end()?;
                }
            },
            Ev::Close => break,
            Ev::End => return Err(Error::Corrupt("textos incompletos".into())),
            Ev::Text => {}
        }
    }
    Ok((t, v))
}

fn read_shared_strings(p: &mut Package, part: &str, e: &Styles) -> Result<SharedStrings, Error> {
    p.with_rows(part, |r| {
        let mut l = Reader::new(r)?;
        let mut t = SharedStrings::default();
        let mut fonts = Default::default();
        loop {
            match l.next()? {
                Ev::Open if l.name() == b"si" => {
                    let (s, v) = read_si(&mut l, e, &mut fonts)?;
                    if t.arena.len() + s.len() > MAX_TEXTS || t.end.len() as u64 >= ooxml::MAX_CELLS {
                        return Err(large_range());
                    }
                    t.arena.push_str(&s);
                    if !v.is_empty() {
                        t.rich_runs.insert(t.end.len() as u32, v);
                    }
                    t.end.push(t.arena.len() as u32);
                }
                Ev::End => break,
                _ => {}
            }
        }
        t.arena.shrink_to_fit();
        t.end.shrink_to_fit();
        t.file = t.end.len() as u32;
        Ok(t)
    })
}

/// Styles are one or two figures.
fn small(b: &[u8]) -> Option<u16> {
    match b {
        [a @ b'0'..=b'9'] => Some((a - b'0') as u16),
        [a @ b'0'..=b'9', c @ b'0'..=b'9'] => Some((a - b'0') as u16 * 10 + (c - b'0') as u16),
        _ => number(b),
    }
}
/// The formula of a cell as it is kept, if it has any.
fn own_formula(x: std::borrow::Cow<str>) -> Option<Formula> {
    // Most of them have neither, and are looked at once.
    if !x.bytes().fold(false, |o, c| o | (c == b'!') | (c == b'_')) {
        return Some(x.into()).filter(|x: &Box<str>| !x.is_empty()).map(Formula::Own);
    }
    let x = crate::sheet_span::quoted(&x).map_or(x, Into::into);
    let x = if x.contains('_') { crate::arrays::known_names(x.into_owned()).into() } else { x.into() };
    Some(x).filter(|x: &Box<str>| !x.is_empty()).map(Formula::Own)
}
fn num(b: &[u8]) -> Option<f64> {
    let b = b.trim_ascii();
    usual_num(b).or_else(|| std::str::from_utf8(b).ok()?.parse::<f64>().ok().filter(|x| x.is_finite()))
}
/// Up to fifteen figures, with a point and a sign or without them: the figures and the power of ten
/// are exact, so what comes out of dividing them is the nearest number, as with the general way.
fn usual_num(b: &[u8]) -> Option<f64> {
    const POWERS: [f64; 16] = [1., 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15];
    let (minus, b) = match b {
        [b'-', rest @ ..] => (true, rest),
        _ => (false, b),
    };
    if b.is_empty() || b.len() > 16 {
        return None;
    }
    let (mut n, mut figures, mut point) = (0u64, 0, None);
    for c in b {
        match c {
            b'0'..=b'9' => {
                n = n * 10 + (c - b'0') as u64;
                figures += 1;
            }
            b'.' if point.is_none() => point = Some(figures),
            _ => return None,
        }
    }
    if figures == 0 || figures > 15 {
        return None;
    }
    let x = n as f64 / POWERS[figures - point.unwrap_or(figures)];
    Some(if minus { -x } else { x })
}

fn iso_date(t: &str, f1904: bool) -> Option<f64> {
    let (d, h) = t.split_once('T').unwrap_or((t, ""));
    let mut p = d.split('-').map(|x| x.parse::<i64>());
    let (y, m, day) = (p.next()?.ok()?, p.next()?.ok()?, p.next()?.ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || !(1900..=9999).contains(&y) {
        return None;
    }
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2.rem_euclid(400);
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + day - 1 - 719468;
    let mut s = days + if f1904 { 24107 } else { 25569 };
    if !f1904 && s < 61 {
        s -= 1;
    }
    let mut k = 0.;
    for (x, u) in h.trim_end_matches('Z').split(':').zip([3600., 60., 1.]) {
        k += x.parse::<f64>().unwrap_or(0.) * u;
    }
    Some(s as f64 + k / 86400.)
}

struct ReadState<'a> {
    e: &'a Styles,
    books: &'a crate::books::Books,
    f1904: bool,
    texts: Arc<SharedStrings>,
    rels: Relationships,
    /// The values of `cm` that mark a dynamic array.
    dynamic: &'a [bool],
    in_cells: &'a crate::cell_pictures::Pictures,
    /// Dynamic arrays with an error: with this program they may have a result.
    retry: std::cell::RefCell<Vec<(u32, u32)>>,
    /// Texts with several formats written in their own cells.
    #[allow(clippy::type_complexity)]
    rich: std::cell::RefCell<Vec<(u32, u32, String, Vec<Run>)>>,
    fonts: std::cell::RefCell<crate::rich::Fonts>,
    /// What is left of the diagrams of the file, for all its sheets.
    diagrams: &'a std::cell::RefCell<ooxml::smartart::Budget>,
    /// The pictures of the headers, for all its sheets.
    logos: &'a std::cell::RefCell<ooxml::header_pictures::Known>,
    /// And the other ones.
    pictures: &'a std::cell::RefCell<Pictures>,
    /// The pivot tables already read, by their part.
    pivots: &'a std::cell::RefCell<std::collections::HashMap<String, PivotPart>>,
    /// Who wrote the comments with answers, read once for all its sheets.
    people: &'a std::cell::OnceCell<ooxml::remarks::People>,
    /// Some formula of the sheet has no result in the file.
    bare: std::cell::Cell<bool>,
    /// Cells that still fit in the workbook.
    left: &'a std::cell::Cell<u64>,
}

/// What a sheet keeps of the part of a pivot table. In a damaged file many sheets can have the
/// same one, that may be large.
#[derive(Clone, Default)]
struct PivotPart {
    range: Option<Range>,
    layout: Option<Arc<crate::pivot_layout::Layout>>,
    look: Option<Arc<crate::pivot_styles::PivotLook>>,
    points: Option<Arc<crate::pivot_points::Points>>,
    buttons: Option<(String, String, Vec<String>)>,
}
impl PivotPart {
    /// `charts`: with the names of the fields, that only the buttons of pivot charts need.
    fn read(p: &mut Package, part: &str, charts: bool, styles: &Styles) -> PivotPart {
        let Ok(t) = p.xml(part) else { return PivotPart::default() };
        let range = t.child("location").and_then(|n| Range::read(n.attr("ref")?));
        let mut fields = vec![];
        let layout = range.and_then(|g| crate::pivot_layout::read(p, part, &t, g, charts.then_some(&mut fields))).map(Arc::new);
        let buttons = charts.then(|| crate::pivot_charts::buttons(part, &t, &fields));
        let look = range.and_then(|g| crate::pivot_styles::PivotLook::read(&t, g, styles)).map(Arc::new);
        let points = range.and_then(|g| crate::pivot_points::Points::read(&t, g)).map(Arc::new);
        PivotPart { range, layout, look, points, buttons }
    }
}

impl ReadState<'_> {
    fn cells(&self, l: &mut Reader, h: &mut Sheet, heights: &mut Vec<(u32, u32, f32)>, autos: &mut Vec<u32>) -> Result<(), Error> {
        // A second `sheetData` (only in a broken file) adds rows after the first one's.
        let mut in_order = h.rows.is_empty();
        let r = self.unsorted_cells(l, h, heights, autos, &mut in_order);
        h.end_row();
        // Also on error: what was read until then is shown.
        if !in_order {
            reorder(h);
        }
        if h.arrays.wide().any(|a| a.fill == Fill::Fixed) {
            self.only_the_array(h);
        }
        h.cells.shrink_to_fit();
        h.rows.shrink_to_fit();
        h.formulas.shrink_to_fit();
        h.texts.shrink_to_fit();
        h.share();
        r
    }

    /// In a broken file, cells that a fixed array fills have a formula of their own: the array is
    /// who gives them their value.
    #[inline(never)]
    fn only_the_array(&self, h: &mut Sheet) {
        let fixed = |h: &Sheet, f: u32, c: u32| h.arrays.filling(f, c).filter(|a| a.fill == Fill::Fixed).map(|a| a.anchor());
        let all = h.arrays.wide().filter(|a| a.fill == Fill::Fixed).map(|a| a.range).reduce(|a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) });
        let Some(all) = all else { return };
        let own: Vec<((u32, u32), (u32, u32))> = h.formulas.iter().map(|x| (x.0, x.1 as u32)).filter(|p| all.contains(p.0, p.1)).filter_map(|p| Some((p, fixed(h, p.0, p.1)?))).collect();
        if own.is_empty() {
            return;
        }
        h.warnings.push("hay fórmulas escritas sobre las celdas de una matricial: no se han leído".into());
        let gone: std::collections::HashSet<(u32, u32)> = own.iter().map(|x| x.0).collect();
        h.formulas.retain(|x| !gone.contains(&(x.0, x.1 as u32)));
        for (p, anchor) in own {
            if let Some(c) = h.cell_mut(p.0, p.1) {
                c.formula = false;
            }
            if h.no_value.remove(&p) && self.retry.borrow().last() != Some(&anchor) {
                self.retry.borrow_mut().push(anchor);
            }
        }
    }
    /// The array of a cell with a formula. Apart from the loop of the cells, which nearly never
    /// have one.
    #[inline(never)]
    fn array(&self, h: &mut Sheet, (n, c): (u32, u32), array: Option<Box<Array>>, formula: Option<&Formula>, kind: Kind, filled: &mut u64) {
        if kind == Kind::Error && matches!(formula, Some(Formula::Own(t)) if crate::arrays::with_signs(t).is_some()) {
            self.retry.borrow_mut().push((n, c));
        }
        let Some(mut a) = array else {
            // Written by a program that computes nothing: it is what it looks like.
            if let Some(Formula::Own(t)) = formula {
                if h.no_value.contains(&(n, c)) && h.arrays.len() < MAX_ARRAYS && crate::arrays::is_array_call(t) {
                    h.arrays.set((n, c), Some(Array { fresh: true, ..Array::single(n, c) }));
                }
            }
            return;
        };
        if !(formula.is_some() && a.anchor() == (n, c) || a.fill == Fill::Table) || h.arrays.len() >= MAX_ARRAYS {
            return;
        }
        // They do not overlap, except in a broken file: the first one stays.
        if !a.alone() && h.arrays.touching(a.range, |r| (r.f0, r.c0) != a.anchor()).is_some() {
            if !a.is_dynamic() {
                return;
            }
            a.range = Range::single(a.range.f0, a.range.c0);
        }
        let size = (a.range.f1 - a.range.f0 + 1) as u64 * (a.range.c1 - a.range.c0 + 1) as u64;
        if a.is_dynamic() && (size > 1 << 20 || *filled + size > MAX_FILLED) {
            a.range = Range::single(n, c);
        } else if a.fill == Fill::Fixed && *filled + size > MAX_FILLED {
            a.fill = Fill::Table;
        } else {
            *filled += size;
        }
        // The error may stand for `#SPILL!` or `#CALC!`, which have one cell. One with more is as it was left.
        if a.is_dynamic() && a.range.is_single() && kind == Kind::Error && self.retry.borrow().last() != Some(&(n, c)) {
            self.retry.borrow_mut().push((n, c));
        }
        h.arrays.set(a.anchor(), Some(*a));
    }
    fn unsorted_cells(&self, l: &mut Reader, h: &mut Sheet, heights: &mut Vec<(u32, u32, f32)>, autos: &mut Vec<u32>, in_order: &mut bool) -> Result<(), Error> {
        let mut f: Option<u32> = None;
        let mut value: Vec<u8> = vec![];
        // Cells of the arrays: too many are only in a file made to be slow.
        let mut filled = 0u64;
        let mut rows = 0;
        // The XML of the last row, if the next one may say the same, the height of its letters and
        // whether it shows anything.
        let (mut same, mut look, mut auto, mut shown) = (vec![], true, 0f32, false);
        loop {
            match l.next()? {
                Ev::Open if l.name() == b"row" => {
                    let [r, custom_format, s, hidden, custom_height, ht, level, collapsed] =
                        l.attrs([b"r", b"customFormat", b"s", b"hidden", b"customHeight", b"ht", b"outlineLevel", b"collapsed"]);
                    rows += 1;
                    if rows > 2 * MAX_ROWS {
                        return Err(Error::Large);
                    }
                    let n = match r.and_then(number::<u32>) {
                        Some(r) if r >= 1 => r - 1,
                        _ => f.map_or(0, |f| f.saturating_add(1)),
                    };
                    if f.is_some_and(|a| n <= a) {
                        *in_order = false;
                    }
                    f = Some(n);
                    let on = |b: Option<&[u8]>| matches!(b, Some(b"1" | b"true"));
                    let style = on(custom_format).then(|| s.and_then(number::<u16>)).flatten();
                    let hidden = on(hidden);
                    let fixed_height = on(custom_height);
                    let ht = ht.and_then(number::<f32>).filter(|x| x.is_finite());
                    let level = level.and_then(number::<u8>).unwrap_or(0);
                    if n < MAX_ROWS {
                        h.outline.rows.add(n, n + 1, level);
                        if on(collapsed) {
                            h.outline.collapsed_rows.insert(n);
                        }
                    }
                    let row = Row::new(n, h.cells.len() as u32, style);
                    let valid = n < MAX_ROWS;
                    let mut cells = 0;
                    let mut col = 0u32;
                    // The last style of a figure that `auto` already has.
                    let mut tall = None;
                    let repeated = valid && !same.is_empty() && l.skip_if(&same)?;
                    if repeated {
                        h.repeat_row(n, style);
                        cells = h.rows.last().map_or(0, |r| r.len()) as u64;
                        if shown {
                            h.used.0 = h.used.0.max(n + 1);
                        }
                    } else {
                        (auto, shown) = (0., false);
                        same.clear();
                        // Only rows whose cells do not say where they are can be equal.
                        if valid && look && l.is_next(b"<c")? && !l.is_next(b"<c r=")? {
                            match l.until(b"</row>", 1 << 16)? {
                                Some(x) => same.extend_from_slice(x),
                                None => look = false,
                            }
                        }
                        if valid {
                            h.rows.push(row);
                        }
                    }
                    let (formulas, rich) = (h.formulas.len(), self.rich.borrow().len());
                    // Not at all, or until the row ends.
                    #[allow(clippy::while_immutable_condition)]
                    while !repeated {
                        let plain = l.plain_cell();
                        match if plain.is_some() { Ev::Open } else { l.next()? } {
                            Ev::Open if plain.is_some() || l.name() == b"c" => {
                                let [r, s, t_attr, cm] = match &plain {
                                    Some(x) => {
                                        let said = |r| Some(l.at(r)).filter(|x| !x.is_empty());
                                        [Some(l.at(&x.place)), said(&x.style), said(&x.kind), None]
                                    }
                                    None => l.attrs([b"r", b"s", b"t", b"cm"]),
                                };
                                let c = r.and_then(crate::cell_ref_of).map_or(col, |r| r.1);
                                let style = s.and_then(small).unwrap_or(0);
                                let mut t = [0u8; 9];
                                let tb = t_attr.unwrap_or(b"n");
                                let nt = tb.len().min(9);
                                t[..nt].copy_from_slice(&tb[..nt]);
                                let dynamic = !self.dynamic.is_empty() && cm.and_then(number::<usize>).is_some_and(|i| i > 0 && self.dynamic.get(i - 1) == Some(&true));
                                let picture = if tb == b"e" && plain.is_none() && !self.in_cells.is_empty() { l.attr_bool(b"vm").and_then(number::<usize>).filter(|i| matches!(self.in_cells.get(i.wrapping_sub(1)), Some(Some(_)))) } else { None };
                                let mut array: Option<Box<Array>> = None;
                                value.clear();
                                let mut has_v = false;
                                let mut formula = None;
                                let mut own: Option<String> = None;
                                if let Some(x) = &plain {
                                    has_v = x.value.is_some();
                                    formula = x.formula.as_ref().and_then(|r| own_formula(ooxml::xml::unescape(l.at(r))));
                                }
                                while plain.is_none() {
                                    match l.next()? {
                                        Ev::Open => match l.name() {
                                            b"v" => {
                                                has_v = true;
                                                loop {
                                                    match l.next()? {
                                                        Ev::Text => l.text_into(&mut value),
                                                        Ev::Close => break,
                                                        Ev::Open => {
                                                            l.text_until_end()?;
                                                        }
                                                        Ev::End => return Err(Error::Corrupt("celda incompleta".into())),
                                                    }
                                                }
                                            }
                                            b"f" => {
                                                // Nearly all of them are plain: nothing else is looked up.
                                                let (fill, shared) = match l.attr_bool(b"t") {
                                                    None => (None, false),
                                                    Some(b"shared") => (None, true),
                                                    Some(b"array") => (Some(if dynamic { Fill::Dynamic } else { Fill::Fixed }), false),
                                                    Some(b"dataTable") => (Some(Fill::Table), false),
                                                    _ => (None, false),
                                                };
                                                if let Some(fill) = fill {
                                                    let r = l.attr_bool(b"ref").and_then(|r| std::str::from_utf8(r).ok()).and_then(Range::read);
                                                    array = r.filter(|r| r.f1 < MAX_ROWS && r.c1 < MAX_COLS).map(|range| Box::new(Array { range, fill, ..Array::single(0, 0) }));
                                                    if fill == Fill::Table && h.data_tables.len() < 1000 {
                                                        h.data_tables.extend(crate::data_table::DataTable::read(&|k| l.attr(k).map(|v| v.into_owned())));
                                                    }
                                                }
                                                let on = if shared { l.attr_num::<u32>("si") } else { None };
                                                let x = l.text_until_end()?;
                                                formula = match on {
                                                    Some(i) => {
                                                        let x = crate::sheet_span::quoted(&x).unwrap_or(x);
                                                        if !x.is_empty() {
                                                            h.bases.insert(i, (n, c as u16, if x.contains('_') { crate::arrays::known_names(x) } else { x }.into()));
                                                        }
                                                        Some(Formula::Shared(i))
                                                    }
                                                    None => own_formula(x.into()),
                                                };
                                            }
                                            b"is" => {
                                                let (x, runs) = read_si(l, self.e, &mut self.fonts.borrow_mut())?;
                                                if !runs.is_empty() {
                                                    self.rich.borrow_mut().push((n, c, x.clone(), runs));
                                                }
                                                own = Some(x);
                                            }
                                            _ => {
                                                l.text_until_end()?;
                                            }
                                        },
                                        Ev::Close => break,
                                        Ev::End => return Err(Error::Corrupt("celda incompleta".into())),
                                        Ev::Text => {}
                                    }
                                }
                                if !valid || c >= MAX_COLS {
                                    continue;
                                }
                                if c < col {
                                    *in_order = false;
                                }
                                col = c + 1;
                                let value = match &plain {
                                    Some(x) => x.value.as_ref().map_or(&[][..], |r| l.at(r)),
                                    None => &value,
                                };
                                // Numbers have no use for it.
                                let es = || ooxml::xml::trimmed(std::str::from_utf8(value).unwrap_or(""));
                                let txt_kind = &t[..nt];
                                let put = |h: &mut Sheet, s: &str| -> Result<(Kind, u64), Error> {
                                    let a = h.texts.len();
                                    let s = if s.len() >= 1 << 24 { ooxml::word("(texto demasiado largo)") } else { s };
                                    h.texts.push_str(s);
                                    if h.texts.len() > MAX_TEXTS {
                                        return Err(Error::Large);
                                    }
                                    Ok((Kind::Inline, (a as u64) << 24 | s.len() as u64))
                                };
                                let (kind, datum) = if let Some(x) = &own {
                                    put(h, x)?
                                } else if !has_v || value.is_empty() && txt_kind != b"str" {
                                    match &formula {
                                        Some(fo) => {
                                            self.bare.set(true);
                                            h.no_value.insert((n, c));
                                            let x = match fo {
                                                Formula::Own(x) => x.to_string(),
                                                Formula::Shared(i) => h
                                                    .bases
                                                    .get(i)
                                                    .map(|b| functions::shift(&b.2, n as i64 - b.0 as i64, c as i64 - b.1 as i64))
                                                    .unwrap_or_default(),
                                            };
                                            put(h, &format!("={}", self.books.local(&x)))?
                                        }
                                        None => (Kind::Blank, 0),
                                    }
                                } else {
                                    match txt_kind {
                                        b"s" => match es().parse::<usize>() {
                                            Ok(i) if i < self.texts.file as usize => (Kind::SharedStr, i as u64),
                                            _ => (Kind::Blank, 0),
                                        },
                                        b"str" | b"inlineStr" => {
                                            let mut x = String::from_utf8_lossy(value).into_owned();
                                            ooxml::unescape(&mut x);
                                            put(h, &x)?
                                        }
                                        b"b" => (Kind::Bool, matches!(es(), "1" | "true") as u64),
                                        b"e" => (
                                            Kind::Error,
                                            crate::cell_pictures::mark(crate::error_code(es()) as u64, picture.unwrap_or(0) as u32),
                                        ),
                                        b"d" => match iso_date(es(), self.f1904) {
                                            Some(x) => (Kind::Num, x.to_bits()),
                                            None => put(h, es())?,
                                        },
                                        _ => match num(value) {
                                            Some(x) => (Kind::Num, x.to_bits()),
                                            None => put(h, es())?,
                                        },
                                    }
                                };
                                let with_formula = formula.is_some();
                                if array.is_some() || with_formula && (kind == Kind::Error || !h.no_value.is_empty()) {
                                    self.array(h, (n, c), array.take(), formula.as_ref(), kind, &mut filled);
                                }
                                if let Some(x) = formula {
                                    h.formulas.push((n, c as u16, x));
                                }
                                // One without a style where its row or its column has one says so.
                                if kind == Kind::Blank && style == 0 && !with_formula && h.style_in(h.rows.last(), c) == 0 {
                                    if h.bare.len() < MAX_BARE {
                                        Arc::make_mut(&mut h.bare).push((n, c as u16));
                                    }
                                    continue;
                                }
                                cells += 1;
                                if cells > self.left.get() {
                                    return Err(Error::Large);
                                }
                                let cell = Cell { datum, col: c as u16, style, kind, formula: with_formula };
                                if kind != Kind::Blank {
                                    shown = true;
                                    h.used = (h.used.0.max(n + 1), h.used.1.max(c + 1));
                                    // Of a figure only its style matters, and the next one usually has the same.
                                    let figure = !matches!(kind, Kind::Inline | Kind::SharedStr);
                                    if ht.is_none() && !(figure && tall == Some(style)) {
                                        auto = auto.max(self.auto_height(h, &cell, h.width.size(c)));
                                        tall = if figure { Some(style) } else { tall };
                                    }
                                }
                                h.cells.push(cell);
                            }
                            Ev::Open => {
                                l.text_until_end()?;
                            }
                            Ev::Close => break,
                            Ev::End => return Err(Error::Corrupt("fila incompleta".into())),
                            Ev::Text => {}
                        }
                    }
                    if cells > self.left.get() {
                        if repeated {
                            h.rows.pop();
                        }
                        return Err(Error::Large);
                    }
                    self.left.set(self.left.get() - cells);
                    if h.formulas.len() > formulas || self.rich.borrow().len() > rich {
                        same.clear();
                    }
                    if valid && !repeated {
                        h.end_row();
                        h.share_row();
                    }
                    if valid && ht.is_some() && fixed_height {
                        h.fixed_heights.push(n);
                    }
                    if valid {
                        let t = if hidden { Some(0.) } else { ht.map(|x| (x * 96. / 72.).clamp(0., 546.)).or((auto > h.height.default.max(h.listed_height.unwrap_or(0.) as f64) as f32).then_some(auto)).or(h.listed_height) };
                        if let Some(x) = ht.filter(|_| hidden) {
                            h.previous_heights.insert(n, (x * 96. / 72.).clamp(1., 546.));
                        }
                        if ht.is_none() && !hidden && auto > 0. {
                            autos.push(n);
                        }
                        if let Some(t) = t {
                            heights.push((n, n + 1, t));
                        }
                    }
                }
                Ev::Open => {
                    l.text_until_end()?;
                }
                Ev::Close => break,
                Ev::End => return Err(Error::Corrupt("hoja incompleta".into())),
                Ev::Text => {}
            }
        }
        Ok(())
    }

    fn auto_height(&self, h: &Sheet, c: &Cell, width: f64) -> f32 {
        auto_height(self.e, &self.texts, h, c, width)
    }

    /// Merged cells appear after the cells: the rows that contain them are rebuilt.
    fn merged_heights(&self, h: &Sheet, heights: &mut [(u32, u32, f32)], autos: &[u32]) {
        let mut rows: std::collections::BTreeMap<u32, Vec<Range>> = Default::default();
        for r in &h.merged {
            for f in r.f0..=r.f1.min(r.f0 + 1000) {
                if autos.binary_search(&f).is_ok() {
                    rows.entry(f).or_default().push(*r);
                }
            }
        }
        for x in heights.iter_mut() {
            let Some(v) = rows.get(&x.0) else { continue };
            let height = h.row(x.0).iter().filter(|c| c.kind != Kind::Blank).map(|c| {
                let col = c.col as u32;
                match v.iter().find(|r| r.contains(x.0, col)) {
                    // If it spans several rows, the text is spread among them.
                    Some(r) if r.f1 > r.f0 => 0.,
                    Some(r) => self.auto_height(h, c, h.width.pos(r.c1 + 1) - h.width.pos(r.c0)),
                    None => self.auto_height(h, c, h.width.size(col)),
                }
            });
            x.2 = height.fold(h.height.default as f32, f32::max);
        }
    }

    fn comments(&self, p: &mut Package, h: &mut Sheet) {
        // All that Excel lets a note have: what is not read would go when it is changed.
        let crop = |s: &str| s.trim().chars().take(crate::notes::MAX_TEXT).collect::<String>();
        for r in self.rels.values().filter(|r| r.kind == "comments") {
            let Ok(n) = p.xml(&r.target) else { continue };
            let authors: Vec<&str> = n.child("authors").iter().flat_map(|a| a.all_items("author")).map(|a| a.text.trim()).collect();
            for c in n.child("commentList").iter().flat_map(|l| l.all_items("comment")).take(100_000) {
                let Some(q) = c.attr("ref").and_then(cell_ref) else { continue };
                let mut t = String::new();
                c.walk(&mut |x| if x.is("t") { t.push_str(&x.text) });
                ooxml::unescape(&mut t);
                let author = c.num::<usize>("authorId").and_then(|i| authors.get(i)).copied().unwrap_or("");
                // Excel usually repeats the author at the start of the text.
                if !author.is_empty() && !t.trim_start().starts_with(author) && !author.starts_with("tc=") {
                    t = format!("{author}:\n{t}");
                }
                h.comments.insert(q, crop(&t));
            }
        }
        // The always-visible ones say so in their drawing.
        if !h.comments.is_empty() {
            for r in self.rels.values().filter(|r| r.kind == "vmlDrawing") {
                if let Ok(n) = p.xml(&r.target) {
                    h.visible_notes.extend(crate::notes::visible(&n).into_iter().filter(|q| h.comments.contains_key(q)));
                }
            }
        }
        // Those with answers also bring an old copy with a placeholder text.
        let mut parts: Vec<&str> = self.rels.values().filter(|r| r.kind == "threadedComment" && !r.external).map(|r| r.target.as_str()).collect();
        if !parts.is_empty() {
            parts.light_sort();
            parts.dedup();
            let people = self.people.get_or_init(|| crate::threads::people(p));
            for t in parts {
                if let Ok(n) = p.xml(t) {
                    crate::threads::read(&n, people, &mut h.threads);
                }
            }
            h.comments.extend(h.threads.iter().map(|(q, t)| (*q, t.shown())));
        }
    }
    /// With `kept`, its cells are those and only what is around them is read.
    fn sheet(&self, p: &mut Package, part: &str, h: &mut Sheet, kept: Option<Arc<Sheet>>) -> Result<(), Error> {
        let (mut drawing, mut logos) = (None, None);
        let (mut notes, mut controls, mut objects) = (None, None, None);
        let mut tables = vec![];
        let head = kept.as_ref().and_then(|_| crate::in_place::without_cells(p, part));
        let kept = kept.filter(|_| head.is_some());
        let read = |r: &mut dyn std::io::Read| {
            let mut l = Reader::new(r)?;
            let (mut heights, mut autos) = (vec![], vec![]);
            let digit = self.e.digit();
            let widest = self.e.widest();
            let mut default_width = ooxml::digits::usual(8., digit);
            h.width = Axis::new(default_width, vec![]);
            let mut cf_order = 0;
            let mut checks = 0;
            let mut inside = false;
            let mut shell = None;
            loop {
                match l.next()? {
                    Ev::End => break,
                    Ev::Open if !inside => inside = true,
                    Ev::Open => {
                        let name = l.name().to_vec();
                        if name == b"sheetData" {
                            let start = shell.is_none().then(|| crate::later::Shell::begin(&l)).flatten();
                            self.cells(&mut l, h, &mut heights, &mut autos)?;
                            shell = start.and_then(|s| s.rows_end(&mut l));
                            continue;
                        }
                        if !matches!(
                            &name[..],
                            b"sheetPr" | b"sheetProtection" | b"protectedRanges" | b"sheetViews" | b"sheetFormatPr" | b"cols" | b"mergeCells" | b"scenarios" | b"hyperlinks"
                                | b"conditionalFormatting" | b"dataValidations" | b"autoFilter" | b"drawing" | b"legacyDrawing" | b"legacyDrawingHF" | b"tableParts" | b"cellWatches" | b"ignoredErrors"
                                | b"pageMargins" | b"pageSetup" | b"printOptions" | b"headerFooter" | b"rowBreaks" | b"colBreaks"
                                | b"extLst" | b"oleObjects" | b"controls" | b"dimension" | b"AlternateContent"
                        ) {
                            l.text_until_end()?;
                            continue;
                        }
                        let n = l.node()?;
                        match &name[..] {
                            b"sheetPr" => {
                                // Which rows, its name in the workbook says.
                                if matches!(n.attr("filterMode"), Some("1" | "true")) {
                                    h.advanced = Some(Range::single(0, 0));
                                }
                                h.tab_color = n.child("tabColor").and_then(|c| self.e.color(c));
                                if let Some(o) = n.child("outlinePr") {
                                    h.outline.below = !matches!(o.attr("summaryBelow"), Some("0" | "false"));
                                    h.outline.right_side = !matches!(o.attr("summaryRight"), Some("0" | "false"));
                                }
                                if n.child("pageSetUpPr").and_then(|p| p.attr("fitToPage")).is_some_and(|f| f == "1" || f == "true") {
                                    h.print.fit = Some((1, 1));
                                }
                            }
                            b"pageMargins" => {
                                for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() {
                                    if let Some(x) = n.num::<f32>(k).filter(|x| (0.0..10.).contains(x)) {
                                        h.print.margin[i] = x * 72.;
                                    }
                                }
                            }
                            b"printOptions" => {
                                let on = |k: &str| matches!(n.attr(k), Some("1" | "true"));
                                h.print.gridlines = on("gridLines");
                                h.print.headings = on("headings");
                                h.print.centered = (on("horizontalCentered"), on("verticalCentered"));
                            }
                            b"pageSetup" => {
                                h.print.paper = ooxml::paper::of_sheet(|k| n.attr(k));
                                h.print.comments = n.attr("cellComments") == Some("atEnd");
                                h.print.notes_in_place = n.attr("cellComments") == Some("asDisplayed");
                                let without = n.attr("ro:without").unwrap_or("");
                                h.print.without = crate::pages::WITHOUT.map(|k| without.split(' ').any(|x| x == k));
                                h.print.across = n.attr("pageOrder") == Some("overThenDown");
                                h.print.first_page = n.num::<u32>("firstPageNumber").filter(|k| *k > 0 && matches!(n.attr("useFirstPageNumber"), Some("1" | "true")));
                                h.print.scale = n.num::<f32>("scale").unwrap_or(100.).clamp(10., 400.) / 100.;
                                if let Some(x) = &mut h.print.fit {
                                    *x = (n.num("fitToWidth").unwrap_or(1), n.num("fitToHeight").unwrap_or(1));
                                }
                            }
                            b"headerFooter" => {
                                crate::header_footer::read(&n, &mut h.print);
                            }
                            b"rowBreaks" | b"colBreaks" => {
                                let v = n.all_items("brk").filter(|b| matches!(b.attr("man"), Some("1" | "true"))).filter_map(|b| b.num("id")).take(5000).collect();
                                *(if name == b"rowBreaks" { &mut h.print.breaks.0 } else { &mut h.print.breaks.1 }) = v;
                            }
                            b"sheetProtection" => {
                                h.protected = matches!(n.attr("sheet"), Some("1" | "true"));
                                let attr = |k: &str| n.attr(k).map(String::from);
                                h.permissions = crate::protection::Permissions::read(&attr);
                                h.keys = crate::protection::read_keys(&attr, false);
                            }
                            b"cellWatches" => h.watches = n.all_items("cellWatch").filter_map(|w| Range::read(w.attr("r")?)).map(|r| (r.f0, r.c0)).take(1000).collect(),
                            b"ignoredErrors" => h.meant_texts = crate::text_numbers::read(&n),
                            b"protectedRanges" => {
                                h.allowed_ranges = crate::allowed_ranges::read(&n);
                                h.close_ranges();
                            }
                            b"sheetViews" => {
                                let Some(v) = n.child("sheetView") else { continue };
                                // As versions 0.5.0 and 0.5.1 left the sheet in front of some workbooks of LibreOffice.
                                if v.times("tabSelected") > 1 {
                                    h.warnings.push(crate::DAMAGED.into());
                                }
                                let shown = |k: &str| !matches!(v.attr(k), Some("0" | "false"));
                                h.gridlines = shown("showGridLines");
                                h.headers = shown("showRowColHeaders");
                                h.zeros = shown("showZeros");
                                h.show_formulas = matches!(v.attr("showFormulas"), Some("1" | "true"));
                                h.page_layout = v.attr("view") == Some("pageLayout");
                                h.zoom = v.num::<f32>("zoomScale").unwrap_or(100.).clamp(10., 400.) / 100.;
                                if let Some(o) = v.attr("topLeftCell").and_then(cell_ref) {
                                    h.origin = o;
                                }
                                if let Some(q) = v.child("pane").filter(|q| q.attr("state").is_some_and(|s| s.starts_with("frozen"))) {
                                    let k = |a: &str| q.num::<f64>(a).unwrap_or(0.).clamp(0., 1000.) as u32;
                                    h.frozen = (k("ySplit"), k("xSplit"));
                                    if let Some(o) = q.attr("topLeftCell").and_then(cell_ref) {
                                        h.origin = o;
                                    }
                                }
                                h.division = v.child("pane").and_then(crate::split::read_pane).unwrap_or_default();
                                if h.division != (0., 0.) {
                                    h.panes = crate::split::Panes::read(v);
                                }
                                h.cursor = crate::place::read(v);
                                h.rtl = matches!(v.attr("rightToLeft"), Some("1" | "true"));
                            }
                            b"sheetFormatPr" => {
                                if let Some(x) = n.num::<f64>("defaultRowHeight").filter(|x| *x > 0. && *x < 410.) {
                                    h.height = Axis::new(x * 96. / 72., vec![]);
                                }
                                if matches!(n.attr("zeroHeight"), Some("1" | "true")) {
                                    h.listed_height = Some(h.height.default as f32);
                                    h.height = Axis::new(0., vec![]);
                                }
                                if let Some(x) = n.num::<f64>("defaultColWidth").filter(|x| *x >= 0. && *x < 256.) {
                                    default_width = (x * digit).round();
                                } else if let Some(x) = n.num::<f64>("baseColWidth").filter(|x| *x >= 0. && *x < 256.) {
                                    default_width = ooxml::digits::usual(x, digit);
                                }
                                h.width = Axis::new(default_width, vec![]);
                            }
                            b"cols" => {
                                let mut v = vec![];
                                let mut all: Vec<_> = n.all_items("col").filter_map(|c| Some((c.num::<u32>("min")?, c.num::<u32>("max")?, c))).filter(|c| c.0 > 0).collect();
                                all.light_sort_by_key(|c| c.0);
                                let mut free = 1;
                                for (a, b, c) in all {
                                    // Two that share a column are not valid: the first one has it, as when saving.
                                    let (a, b) = (a.max(free), b.min(MAX_COLS));
                                    if b < a {
                                        continue;
                                    }
                                    free = b + 1;
                                    let hidden = c.attr("hidden").is_some_and(|x| x == "1" || x == "true");
                                    let w = c.num::<f32>("width").filter(|w| w.is_finite()).map_or(default_width as f32, |w| (w * digit as f32).round());
                                    if hidden && w > 0. {
                                        h.previous_widths.extend((a - 1..b).take(1000).map(|c| (c, w.clamp(8., widest))));
                                    }
                                    // «Best fit» is what the program chose, though it is not the usual one.
                                    let says = |k| c.attr(k).is_some_and(|x| x == "1" || x == "true");
                                    if says("customWidth") && !says("bestFit") {
                                        // They come in order.
                                        match h.held_widths.last_mut() {
                                            Some(u) if u.1 + 1 == a - 1 => u.1 = b - 1,
                                            _ => h.held_widths.push((a - 1, b - 1)),
                                        }
                                    }
                                    v.push((a - 1, b, if hidden { 0. } else { w.clamp(0., widest) }));
                                    if let Some(s) = c.num::<u16>("style").filter(|s| *s > 0) {
                                        match h.col_styles.last_mut() {
                                            Some(u) if u.1 + 1 == a - 1 && u.2 == s => u.1 = b - 1,
                                            _ => h.col_styles.push((a - 1, b - 1, s)),
                                        }
                                    }
                                    h.outline.columns.add(a - 1, b, c.num::<u8>("outlineLevel").unwrap_or(0));
                                    if c.attr("collapsed").is_some_and(|x| x == "1" || x == "true") {
                                        h.outline.collapsed_cols.insert(a - 1);
                                    }
                                }
                                h.width = Axis::new(default_width, v);
                            }
                            b"scenarios" => h.scenarios = crate::scenarios::read(&n),
                            b"mergeCells" => {
                                h.merged = n.all_items("mergeCell").filter_map(|m| Range::read(m.attr("ref")?)).collect();
                            }
                            b"hyperlinks" => {
                                for x in n.all_items("hyperlink") {
                                    let Some(range) = x.attr("ref").and_then(Range::read) else { continue };
                                    let outside = x.rel("id").and_then(|i| self.rels.get(i)).map(|r| r.target.clone());
                                    let target = match (outside, x.attr("location")) {
                                        (Some(d), Some(loc)) => format!("{d}#{loc}"),
                                        (Some(d), None) => d,
                                        (None, Some(loc)) => format!("#{loc}"),
                                        _ => continue,
                                    };
                                    let mut tip = x.attr("tooltip").unwrap_or("").to_string();
                                    ooxml::unescape(&mut tip);
                                    let mut display = x.attr("display").unwrap_or("").to_string();
                                    ooxml::unescape(&mut display);
                                    h.links.push(Link { range, target, tip, display });
                                }
                            }
                            b"conditionalFormatting" => {
                                let v = conditional::read(&n, &|c| self.e.color(c), &mut h.warnings, &mut cf_order);
                                h.conditional.extend(v);
                            }
                            b"dataValidations" => {
                                checks = n.all_items("dataValidation").count() as u32;
                                h.validations = crate::validation::read(&n);
                            }
                            b"autoFilter" => h.filter = crate::filter::Filter::read(&n, &self.e.dxf),
                            b"drawing" => drawing = n.rel("id").map(String::from),
                            b"legacyDrawingHF" => logos = n.rel("id").map(String::from),
                            b"tableParts" => tables = n.all_items("tablePart").filter_map(|t| Some(t.rel("id")?.to_string())).collect(),
                            b"extLst" => {
                                if n.find("sparklineGroup").is_some() {
                                    h.sparklines = crate::sparklines::read(&n, &|c| self.e.color(c));
                                }
                                if let Some(g) = &mut h.filter {
                                    g.read_any(&n, &self.e.dxf);
                                }
                                crate::validation::outside(&n, checks, &mut h.validations);
                                conditional::extended(&n, &mut h.conditional, &|c| self.e.color(c));
                                h.conditional.extend(conditional::outside(&n, &|c| self.e.color(c), &mut h.warnings, &mut cf_order));
                                let mut others = false;
                                n.walk(&mut |x| others |= x.is("cfRule") && x.attr("type").is_some_and(|t| t != "dataBar" && t != "iconSet"));
                                if others {
                                    h.warnings.push("regla de formato condicional no compatible".into());
                                }
                            }
                            b"oleObjects" => objects = Some(n),
                            b"controls" => controls = Some(n),
                            // As Excel wraps them.
                            b"AlternateContent" if n.find("controls").is_some() => controls = Some(n),
                            b"AlternateContent" if n.find("oleObjects").is_some() => objects = Some(n),
                            b"legacyDrawing" => notes = n.rel("id").map(String::from),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            if let Some(old) = kept {
                h.adopt(old);
                self.left.set(self.left.get().saturating_sub(h.num_cells() as u64));
                self.retry.borrow_mut().extend(h.arrays.iter().filter(|a| a.is_dynamic() && a.range.is_single()).map(|a| a.anchor()).filter(|p| h.cell(p.0, p.1).is_some_and(|c| c.kind == Kind::Error)));
                return Ok(());
            }
            if !h.merged.is_empty() && !autos.is_empty() {
                autos.sort_unstable();
                self.merged_heights(h, &mut heights, &autos);
            }
            h.height = Axis::new(h.height.default, heights);
            h.shell = shell.and_then(|s| s.end(&mut l, self.bare.get())).map(Arc::new);
            Ok(())
        };
        match head {
            Some(b) => read(&mut b.as_bytes())?,
            None => p.with_rows(part, read)?,
        }
        h.shell = h.shell.take().and_then(|s| s.of(p, part));
        conditional::sort(&mut h.conditional);
        if let Some(id) = logos {
            h.print.logos = Arc::new(crate::logos::read(p, &mut self.logos.borrow_mut(), &self.rels, &id));
        }
        let drawn = notes.and_then(|i| self.rels.get(&i)).filter(|r| !r.external);
        if let Some(r) = drawn {
            h.controls = Arc::new(ooxml::form_controls::read(p, &r.target, &self.rels, controls.as_ref()).unwrap_or_default());
        }
        if let Some(n) = objects {
            let found = ooxml::sheet_objects::read(p, drawn.map(|r| &*r.target), &self.rels, &n, &mut self.pictures.borrow_mut().files);
            let v = found.objects;
            if found.missed {
                h.warnings.push("controles u objetos incrustados no visibles".into());
            }
            let all = Arc::make_mut(&mut h.controls);
            let mixed = !all.is_empty() && !v.is_empty();
            all.extend(v);
            if let Some(r) = drawn.filter(|_| mixed) {
                ooxml::sheet_objects::sort(p, &r.target, all);
            }
        }
        // The ActiveX ones are not among them.
        if let Some(n) = controls {
            let mut other = false;
            n.walk(&mut |c| other |= c.is("control") && c.rel("id").and_then(|i| self.rels.get(i)).is_some_and(|r| r.kind != "ctrlProp"));
            if other {
                h.warnings.push("controles u objetos incrustados no visibles".into());
            }
        }
        self.comments(p, h);
        if self.rels.values().any(|r| r.kind == "pivotTable") {
            // The buttons of pivot charts need the names of the fields: only if there are charts.
            let charts = p.names().any(|n| n.starts_with("xl/charts/"));
            // Always in the same order, that of their numbers.
            let mut tables: Vec<_> = self.rels.values().filter(|r| r.kind == "pivotTable").collect();
            tables.light_sort_by(|a, b| (a.target.len(), &a.target).cmp(&(b.target.len(), &b.target)));
            for r in tables {
                let t = self.pivots.borrow_mut().entry(r.target.clone()).or_insert_with(|| PivotPart::read(p, &r.target, charts, self.e)).clone();
                h.pivot_layouts.extend(t.layout);
                h.pivot_buttons.extend(t.buttons);
                h.pivot_looks.push(t.look);
                h.pivot_points.push(t.points);
                // If it is not known where it is, the whole sheet is protected.
                h.pivots.push(t.range.unwrap_or(Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 }));
                h.pivot_parts.push(r.target.clone());
            }
        }
        for t in tables {
            let Some(r) = self.rels.get(&t) else { continue };
            let n = p.part(&r.target).ok().filter(|b| b.len() <= crate::tables::MAX_PART).and_then(|b| Node::read(&b).ok());
            if let Some(t) = n.and_then(|n| crate::tables::read(&n, &r.target, &self.e.dxf)) {
                h.tables.push(t);
            }
        }
        if let Some(r) = drawing.as_ref().and_then(|d| self.rels.get(d)) {
            if drawings(p, &r.target, &self.e.theme, &mut self.diagrams.borrow_mut(), &mut self.pictures.borrow_mut(), h).is_err() {
                h.warnings.push("no se pudieron leer las imágenes y gráficos".into());
            }
        }
        if let Some(r) = drawn {
            let part = drawing.and_then(|d| self.rels.get(&d)).filter(|r| !r.external).map(|r| r.target.clone());
            crate::cameras::read_old(p, &r.target, part.as_deref(), &mut |p, t| self.pictures.borrow_mut().files.get(p, t), h);
        }
        for o in &h.objects {
            let end = crate::objects::end(h, &o.anchor);
            h.used = (h.used.0.max(end.0), h.used.1.max(end.1));
        }
        h.warnings.light_sort();
        h.warnings.dedup();
        Ok(())
    }
}

/// How many empty cells without a style are remembered in each sheet.
const MAX_BARE: usize = 50_000;

/// Approximate height of a row for that cell to fit. Zero if the usual one is enough.
pub(crate) fn auto_height(styles: &Styles, texts: &SharedStrings, h: &Sheet, c: &Cell, width: f64) -> f32 {
    let e = styles.style(c.style);
    let font = styles.font(e);
    let t = match texts.rich_runs.get(&(c.datum as u32)).filter(|_| c.kind == Kind::SharedStr) {
        // The tallest of its letters.
        Some(v) => v.iter().map(|r| r.font.size).fold(font.size, f32::max),
        None => font.size,
    };
    let px = t * 96. / 72.;
    let line = px * 1.25 + 1.7;
    let (a, n) = ((c.datum >> 24) as usize, (c.datum & 0xFF_FFFF) as usize);
    // In a hidden column there is nothing to wrap: each letter would take a line.
    let wraps = e.wrap_text && width > 0. || e.rotation != 0;
    let s = match c.kind {
        Kind::Inline if wraps => h.texts.get(a..a + n).unwrap_or(""),
        Kind::SharedStr if wraps => texts.get(c.datum as usize),
        _ => return if t > 11. { line } else { 0. },
    };
    // Calibri is narrower than Arial and its lines are taller.
    let narrow = matches!(&*font.name, "Calibri" | "Carlito");
    let (em, pitch) = if narrow { (px * 0.9, px * 1.22) } else { (px, px * 1.15) };
    if e.rotation != 0 {
        let long = s.lines().map(text_width).fold(0f32, f32::max) * em;
        let n = s.lines().count().max(1) as f32;
        return match e.rotation {
            // Letters one under another.
            255 => s.chars().count() as f32 * pitch + 2.,
            r => {
                let (sin, cos) = (r as f32).to_radians().sin_cos();
                long * sin.abs() + n * pitch * cos + 4.
            }
        }
        // The tallest row there is, also for letters that do not fit in one.
        .max(line)
        .min(546.);
    }
    let room = ((width as f32 - 4.) / em).max(0.5);
    let lines: u32 = s.lines().take(100).map(|l| wrapped(l, room)).sum();
    (lines as f32 * pitch + 2.).max(if lines > 0 { line } else { 0. }).min(546.)
}

fn text_width(s: &str) -> f32 {
    s.chars().take(2000).map(ooxml::widths::letter).sum()
}
/// Whole pixels a text takes in the letter of a new workbook: capitals need more than digits.
pub(crate) fn pixels(s: &str) -> f32 {
    (text_width(s) * 13.2).ceil()
}
/// The widths of columns whose longest text has those letters, looking at the first rows.
pub(crate) fn column_widths(h: &Sheet, long: &[usize]) -> Vec<f32> {
    let mut v: Vec<f32> = long.iter().map(|n| *n as f32 * 7.).collect();
    let first = Range { f0: 0, f1: 499, c0: 0, c1: v.len().min(200) as u32 };
    for (_, c) in h.in_range(first).filter(|x| x.1.kind == Kind::Inline) {
        let (a, n) = ((c.datum >> 24) as usize, (c.datum & 0xFF_FFFF) as usize);
        if let (Some(w), Some(t)) = (v.get_mut(c.col as usize), h.texts.get(a..a + n)) {
            *w = w.max(pixels(t));
        }
    }
    v.into_iter().map(|w| (w + 12.).clamp(40., 420.)).collect()
}
/// Lines a paragraph takes in that room (in letter sizes), broken between words.
fn wrapped(s: &str, room: f32) -> u32 {
    let (mut lines, mut x) = (1, 0f32);
    for word in s.split_inclusive(' ') {
        let all = text_width(word);
        let w = if word.ends_with(' ') { all - 0.278 } else { all };
        if x > 0. && x + w > room {
            lines += 1;
            x = 0.;
        }
        // A word that does not fit in a line is cut.
        if w > room {
            lines += (w / room) as u32;
            x = w % room;
        } else {
            x += all;
        }
    }
    lines
}

/// Parts of the sheets, in workbook order.
pub(crate) fn parts(q: &mut Package, workbook: &str) -> Result<Vec<String>, Error> {
    let rels = q.relationships(workbook);
    let n = q.xml(workbook)?;
    Ok(n.child("sheets").map(|s| s.children.iter().filter_map(|s| Some(rels.get(s.rel("id")?)?.target.clone())).collect()).unwrap_or_default())
}

fn reorder(h: &mut Sheet) {
    let (mut rows, cells) = (std::mem::take(&mut h.rows), std::mem::take(&mut h.cells));
    rows.light_sort_by_key(|x| x.num);
    let mut c: Vec<Cell> = vec![];
    for same in rows.chunk_by(|a, b| a.num == b.num) {
        c.clear();
        same.iter().for_each(|r| c.extend_from_slice(&cells[r.range()]));
        c.light_sort_by_key(|x| x.col);
        c.dedup_by_key(|x| x.col);
        h.rows.push(Row::new(same[0].num, h.cells.len() as u32, same[0].style()));
        h.cells.extend_from_slice(&c);
        h.end_row();
        h.share_row();
    }
    h.formulas.light_sort_by_key(|x| (x.0, x.1));
}

/// A chart of Office 2016: older programs have a text in its place.
fn modern_chart(a: &Node) -> Option<&Node> {
    let f = a.child("AlternateContent")?.child("Choice")?.child("graphicFrame")?;
    f.path(&["graphic", "graphicData", "chart"]).map(|_| f)
}

/// What a part was when a chart was read from it: what it had been changed to, or how it is in the file.
#[derive(Clone)]
enum Mark {
    Changed(Arc<Vec<u8>>),
    File(u64),
}
impl Mark {
    fn of(p: &mut Package, part: &str) -> Option<Mark> {
        p.changed(part).map(Mark::Changed).or_else(|| p.fingerprint(part).map(Mark::File))
    }
    fn is(&self, other: &Mark) -> bool {
        match (self, other) {
            (Mark::Changed(a), Mark::Changed(b)) => Arc::ptr_eq(a, b),
            (Mark::File(a), Mark::File(b)) => a == b,
            _ => false,
        }
    }
}
/// The charts of a workbook as their parts say, with the theme they were read with. The workbook is
/// read again after many edits, and few of them touch its charts.
#[derive(Clone, Default)]
pub(crate) struct Charts {
    theme: ooxml::theme::Theme,
    known: std::collections::HashMap<String, (Mark, Arc<ooxml::chart::Chart>)>,
}
/// The parts that several objects may show: they are read once.
pub(crate) struct Pictures {
    files: ooxml::shared_parts::SharedParts,
    charts: std::collections::HashMap<String, (Option<Mark>, Arc<ooxml::chart::Chart>)>,
    /// Those of the last time.
    before: Charts,
}
impl Pictures {
    fn new(max: usize) -> Pictures {
        Pictures { files: ooxml::shared_parts::SharedParts::new(max), charts: Default::default(), before: Default::default() }
    }
    fn chart(&mut self, p: &mut Package, part: &str, theme: &ooxml::theme::Theme) -> Option<Arc<ooxml::chart::Chart>> {
        if let Some(g) = self.charts.get(part) {
            return Some(g.1.clone());
        }
        let mark = Mark::of(p, part);
        if let Some(g) = self.before.known.get(part).filter(|x| mark.as_ref().is_some_and(|m| m.is(&x.0)) && self.before.theme == *theme).map(|x| x.1.clone()) {
            // In the tests, it is the same as reading it.
            #[cfg(test)]
            assert_eq!(*g, ooxml::chart::read(&p.xml(part).unwrap(), theme), "{part}");
            self.charts.insert(part.into(), (mark, g.clone()));
            return Some(g);
        }
        let n = p.chart(part).ok()?;
        let g = Arc::new(ooxml::chart::read(&n, theme));
        // A map, or one that came later: it cannot be drawn, nor changed.
        if g.modern.is_none() && ooxml::chart::modern::is_modern(&n) {
            return None;
        }
        self.charts.insert(part.into(), (mark, g.clone()));
        Some(g)
    }
}
/// Bytes of all the pictures of a workbook, each one once.
const MAX_PICTURES: usize = 1 << 30;
fn picture(x: &ooxml::xml::Node, p: &mut Package, rels: &ooxml::Relationships, cache: &mut Pictures, theme: &ooxml::theme::Theme, warnings: &mut Vec<String>) -> Content {
    // Without its PNG, the SVG it was made from.
    let r = x.find("blip").and_then(|b| b.rel("embed").filter(|i| !i.is_empty()).or(ooxml::parts::svg_blip(b)).or(b.rel("link"))).and_then(|i| rels.get(i));
    let outside = r.filter(|r| r.external).and_then(|r| p.linked(&r.target));
    let camera = crate::cameras::of(x);
    let unseen = r.filter(|r| r.external && outside.is_none() && camera.is_none());
    if let Some(r) = unseen {
        let w = ooxml::outside::warning(&r.target);
        if !warnings.iter().any(|x| x == w) {
            warnings.push(w.into());
        }
    }
    match r {
        Some(r) if !r.external || outside.is_some() || unseen.is_some() => {
            let Some(data) = outside.or_else(|| cache.files.get(p, &r.target).filter(|_| !r.external)).or_else(|| (camera.is_some() || unseen.is_some()).then(Default::default)) else { return Content::Other("Imagen dañada".into()) };
            let fill = x.child("blipFill");
            let frame = x.path(&["spPr", "xfrm"]);
            let over = |k: &str| frame.is_some_and(|f| matches!(f.attr(k), Some("1" | "true")));
            Content::Image(crate::Picture {
                data,
                crop: fill.map(ooxml::picture::crop_of).unwrap_or_default(),
                look: fill.and_then(|f| f.child("blip")).map(ooxml::picture::Look::of).unwrap_or_default(),
                description: x.find("cNvPr").and_then(|c| c.attr("descr")).unwrap_or_default().chars().take(4_000).collect(),
                flip: (over("flipH"), over("flipV")),
                link: crate::ObjectLink::read(x, rels),
                turn: frame.and_then(|f| f.num::<f32>("rot")).filter(|r| r.is_finite()).map_or(0., |r| (r / 60_000.).rem_euclid(360.)),
                camera,
                outside: unseen.map(|r| ooxml::outside::label(&r.target).into()),
                frame: crate::shapes::Shape::frame(x, theme),
            })
        }
        // It is seen without the picture of the file.
        _ if camera.is_some() => Content::Image(crate::Picture { camera, frame: crate::shapes::Shape::frame(x, theme), ..Default::default() }),
        _ => Content::Other(ooxml::word("Imagen no encontrada").into()),
    }
}
/// The chart that a frame shows.
fn chart_in(x: &Node, p: &mut Package, rels: &ooxml::Relationships, cache: &mut Pictures, theme: &ooxml::theme::Theme, warnings: &mut Vec<String>) -> Option<Content> {
    let r = x.find("chart").and_then(|c| c.rel("id")).and_then(|i| rels.get(i))?;
    let g = cache.chart(p, &r.target, theme)?;
    // Those of 2016 seldom keep their data, that is in the cells.
    if g.modern.is_none() || !g.series().any(|s| s.refs[2].is_some()) {
        warnings.extend(g.warnings.iter().cloned());
    }
    Some(Content::Chart(g))
}
/// What a group has inside.
fn member(x: &Node, p: &mut Package, rels: &ooxml::Relationships, cache: &mut Pictures, theme: &ooxml::theme::Theme, warnings: &mut Vec<String>) -> Content {
    if x.is("graphicFrame") {
        return chart_in(x, p, rels, cache, theme, warnings).unwrap_or_else(|| {
            warnings.push("objeto no compatible no visible".into());
            Content::Other("Objeto no compatible".into())
        });
    }
    if x.is("pic") { picture(x, p, rels, cache, theme, warnings) } else { Content::Shape(shape(x, p, rels, cache, theme).into()) }
}
fn shape(x: &Node, p: &mut Package, rels: &ooxml::Relationships, cache: &mut Pictures, theme: &ooxml::theme::Theme) -> crate::shapes::Shape {
    let mut s = crate::shapes::Shape::read(x, theme).linked(x, rels);
    let blip = s.look.as_ref().and_then(|l| l.path(&["blipFill", "blip"]));
    let r = blip.and_then(|b| b.rel("embed").filter(|i| !i.is_empty()).or(ooxml::parts::svg_blip(b))).and_then(|i| rels.get(i));
    s.picture = r.filter(|r| !r.external).and_then(|r| cache.files.get(p, &r.target));
    s
}
/// One object of a drawing: `a` is its anchor, and `i` its place in it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn object(a: &ooxml::xml::Node, i: usize, p: &mut Package, rels: &ooxml::Relationships, theme: &ooxml::theme::Theme, diagrams: &mut ooxml::smartart::Budget, cache: &mut Pictures, h: &mut Sheet) {
    if crate::cameras::is_old(a) {
        h.old_cameras = true;
    }
    let a = crate::cameras::unpaired(a).unwrap_or(a);
    let point = |k: &str| {
        let q = a.child(k)?;
        let v = |k: &str| q.child(k)?.text.trim().parse::<f64>().ok().filter(|x| x.is_finite());
        Some(Point {
            col: v("col")?.clamp(0., MAX_COLS as f64 - 1.) as u32,
            dx: v("colOff").unwrap_or(0.) / EMU,
            row: v("row")?.clamp(0., MAX_ROWS as f64 - 1.) as u32,
            dy: v("rowOff").unwrap_or(0.) / EMU,
        })
    };
    let length = |k: &str, x: &str| a.child(k).and_then(|e| e.num::<f64>(x)).unwrap_or(0.).clamp(0., 1e9) / EMU;
    let drawn = a.children.iter().map(|x| ooxml::math_run::in_pair_node(x).unwrap_or(x)).find(|e| ["sp", "cxnSp", "pic", "grpSp"].iter().any(|n| e.is(n)));
    let frame = drawn.and_then(|x| x.child("spPr").or(x.child("grpSpPr"))?.child("xfrm"));
    let turn = frame.and_then(|f| f.num::<f64>("rot")).filter(|r| r.is_finite()).unwrap_or(0.) / 60_000.;
    // Whether a size is that of the cells of something that lies on its side, and not its own.
    let lies = |seen: (f64, f64)| {
        let own = frame.and_then(|f| f.child("ext")).and_then(|e| Some((e.num::<f64>("cx")? / EMU, e.num::<f64>("cy")? / EMU)));
        ooxml::on_its_side(turn) && !own.is_some_and(|own| ooxml::as_not_turned(seen, own))
    };
    let anchor = match &*a.name {
        "twoCellAnchor" => match (point("from"), point("to")) {
            (Some(x), Some(y)) => {
                let mut both = Anchor::TwoCell(x, y);
                let mut seen = crate::objects::bbox(h, &both);
                let cut = seen;
                if let Some((off, ext)) = frame.filter(|_| turn != 0.).and_then(|f| f.child("off").zip(f.child("ext"))) {
                    let v = |e: &ooxml::xml::Node, k: &str| e.num::<f64>(k).filter(|v| v.is_finite()).unwrap_or(0.) / EMU;
                    seen = ooxml::past_the_edge(seen, [v(off, "x"), v(off, "y"), v(ext, "cx"), v(ext, "cy")], turn);
                }
                // Our versions before 0.5.1 said the cells of the shape as if it was not turned: then
                // they are of its size.
                let lies = lies((seen[2], seen[3]));
                let whole = seen == cut;
                if lies || seen != cut {
                    if lies {
                        seen = crate::objects_many::on_its_side(seen);
                    }
                    // At the very edge, what is lost rounding does not take it out.
                    let [x, y, w, t] = seen;
                    let edge = |v: f64| if v > -0.5 { v.max(0.) } else { v };
                    let (x, y) = (edge(x), edge(y));
                    seen = [x, y, w, t];
                    // Tall and near an edge, its box is partly out of the sheet.
                    both = if x < 0. || y < 0. { Anchor::Absolute(x, y, w, t) } else { Anchor::TwoCell(crate::objects::point(h, x, y), crate::objects::point(h, x + w, y + t)) };
                }
                let [left, top, w, al] = seen;
                match a.attr("editAs") {
                    // As it was read, so that it goes on growing with those cells.
                    None | Some("twoCell") if lies && whole => Anchor::OnSide(x, y),
                    Some("oneCell") if lies && whole => Anchor::OneCellOnSide(x, w.max(0.), al.max(0.)),
                    Some("oneCell") => match both {
                        Anchor::TwoCell(x, _) => Anchor::OneCell(x, w.max(0.), al.max(0.)),
                        both => both,
                    },
                    Some("absolute") => Anchor::Absolute(left, top, w.max(0.), al.max(0.)),
                    _ => both,
                }
            }
            _ => return,
        },
        "oneCellAnchor" => match point("from") {
            Some(x) => {
                let (w, al) = (length("ext", "cx"), length("ext", "cy"));
                if lies((w, al)) { Anchor::OneCellOnSide(x, al, w) } else { Anchor::OneCell(x, w, al) }
            }
            None => return,
        },
        "absoluteAnchor" => {
            // That of what stands up may begin out of the sheet.
            let pos = |k: &str| a.child("pos").and_then(|e| e.num::<f64>(k)).filter(|v| v.is_finite()).unwrap_or(0.).clamp(if turn != 0. { -1e9 } else { 0. }, 1e9) / EMU;
            let seen = [pos("x"), pos("y"), length("ext", "cx"), length("ext", "cy")];
            let [x, y, w, al] = if lies((seen[2], seen[3])) { crate::objects_many::on_its_side(seen) } else { seen };
            Anchor::Absolute(x, y, w, al)
        }
        _ => return,
    };
    let hidden = a.find("cNvPr").and_then(|c| c.attr("hidden")).is_some_and(|v| matches!(v, "1" | "true"));
    // One with equations comes with its picture.
    let paired = a.children.iter().find_map(ooxml::math_run::in_pair_node);
    // A slicer; its parts say the rest.
    let frame = a.child("AlternateContent").or(a.child("graphicFrame"));
    let timeline = frame.and_then(|x| x.find("timeslicer")).and_then(|x| x.attr("name"));
    let slicer = frame.and_then(|x| x.find("slicer")).and_then(|x| x.attr("name")).or(timeline);
    if let Some(name) = slicer {
        let time = timeline.is_some().then(Default::default);
        let content = Content::Slicer(Arc::new(crate::slicers::Slicer { time, ..crate::slicers::Slicer::named(name) }));
        // It keeps its size when the rows behind it are hidden.
        let [x, y, w, al] = crate::objects::bbox(h, &anchor);
        h.objects.push(Object { anchor: Anchor::OneCell(crate::objects::point(h, x, y), w, al), content, n: i, art: false, hidden });
        return;
    }
    let content = if let Some(x) = a.child("pic") {
        picture(x, p, rels, cache, theme, &mut h.warnings)
    } else if let Some(x) = a.child("graphicFrame").or_else(|| modern_chart(a)) {
        match chart_in(x, p, rels, cache, theme, &mut h.warnings) {
            Some(g) => g,
            None => {
                let [_, _, w, al] = crate::objects::bbox(h, &anchor);
                let art = x.find("relIds").filter(|_| w >= 1. && al >= 1.).and_then(|r| ooxml::smartart::shapes(r, diagrams, p, rels, (w as f32 * 0.75, al as f32 * 0.75)));
                match art {
                    Some((v, part)) => {
                        let own = part.map(|d| p.relationships(&d)).unwrap_or_default();
                        Content::Group(Arc::new(crate::Group { members: v.iter().map(|(at, x)| (*at, member(x, p, &own, cache, theme, &mut h.warnings))).collect(), ..Default::default() }))
                    }
                    None => Content::Other("Objeto no compatible".into()),
                }
            }
        }
    } else if let Some(x) = a.child("sp").or(a.child("cxnSp")).or(paired.filter(|x| x.is("sp"))) {
        Content::Shape(shape(x, p, rels, cache, theme).into())
    } else if let Some(g) = a.child("grpSp").or(paired) {
        let [_, _, w, al] = crate::objects::bbox(h, &anchor);
        let (turn, flip) = ooxml::smartart::stands(g.child("grpSpPr").and_then(|p| p.child("xfrm")));
        let members = ooxml::smartart::members(g, (w as f32, al as f32), false).iter().map(|(at, x)| (*at, member(x, p, rels, cache, theme, &mut h.warnings))).collect();
        Content::Group(Arc::new(crate::Group { members, flip, turn: Some(turn), link: crate::ObjectLink::read(g, rels) }))
    } else {
        Content::Other("Objeto no compatible".into())
    };
    if let Content::Other(t) = &content {
        h.warnings.push(format!("{} no visible", t.to_lowercase()));
    }
    let art = matches!(content, Content::Group(_)) && a.child("grpSp").or(paired).is_none();
    h.objects.push(Object { anchor, content, n: i, art, hidden });
}
/// Some of the objects of a drawing, with their place in it.
pub(crate) fn some_objects(v: &[(usize, &ooxml::xml::Node)], p: &mut Package, part: &str, theme: &ooxml::theme::Theme, h: &mut Sheet) {
    let (rels, mut cache) = (p.relationships(part), Pictures::new(MAX_PICTURES));
    let mut diagrams = Default::default();
    for (n, a) in v {
        object(a, *n, p, &rels, theme, &mut diagrams, &mut cache, h);
    }
}
fn drawings(p: &mut Package, part: &str, theme: &ooxml::theme::Theme, diagrams: &mut ooxml::smartart::Budget, cache: &mut Pictures, h: &mut Sheet) -> Result<(), Error> {
    let n = p.xml(part)?;
    let rels = p.relationships(part);
    for (i, a) in n.children.iter().take(5000).enumerate() {
        object(a, i, p, &rels, theme, diagrams, cache, h);
    }
    Ok(())
}

impl Workbook {
    /// Reads the workbook. `advance` receives a (cheap) copy as soon as the active sheet can be shown.
    pub fn open(p: &Path, advance: &mut dyn FnMut(&Workbook)) -> Result<Workbook, Error> {
        Self::from_package(&mut Package::open(p)?, advance)
    }
    pub fn from_package(q: &mut Package, advance: &mut dyn FnMut(&Workbook)) -> Result<Workbook, Error> {
        let mut l = Self::read_again(q, advance, Default::default())?;
        crate::changes::load(q, &mut l);
        Ok(l)
    }
    /// The same when the cells of some sheets are already known.
    pub(crate) fn read_again(q: &mut Package, advance: &mut dyn FnMut(&Workbook), mut kept: crate::in_place::Kept<'_>) -> Result<Workbook, Error> {
        q.rows_again();
        let part = q.primary()?;
        let n = q.xml(&part)?;
        if !n.is("workbook") {
            return Err(Error::Corrupt("no es un libro de Excel".into()));
        }
        let rels = q.relationships(&part);
        let theme = q.theme(&rels);
        let de = |t: &str| rels.values().find(|r| r.kind == t).map(|r| r.target.clone());
        let mut l = Workbook {
            f1904: n.child("workbookPr").is_some_and(|w| matches!(w.attr("date1904"), Some("1" | "true"))),
            calculation: crate::calculation::Calculation::read(&n),
            ..Default::default()
        };
        let e = match de("styles").map(|s| q.xml(&s)) {
            Some(Ok(x)) => {
                let checks = de(crate::checkboxes::REL).and_then(|p| q.xml(&p).ok()).map(|n| crate::checkboxes::marks(&n)).unwrap_or_default();
                Styles::read_with(&x, theme, checks)
            }
            Some(Err(_)) => {
                l.warnings.push("no se pudieron leer los estilos".into());
                Styles::basic(theme)
            }
            None => Styles::basic(theme),
        };
        if e.unknown > 0 {
            l.warnings.push("formato de número no reconocido".into());
        }
        if let Some(t) = kept.texts {
            l.texts = t;
        } else if let Some(s) = de("sharedStrings") {
            match read_shared_strings(q, &s, &e) {
                Ok(t) => l.texts = Arc::new(t),
                Err(Error::Large) => return Err(Error::Large),
                Err(_) => l.warnings.push("no se pudieron leer todos los textos".into()),
            }
        }
        l.styles = Arc::new(e);
        if q.names().any(|n| n.ends_with("vbaproject.bin")) {
            l.warnings.push("las macros no se ejecutan; se conservan al guardar en este formato".into());
        }
        l.books = Arc::new(crate::books::read(q, &n, &rels));
        let mut parts = vec![];
        for s in n.child("sheets").map(|s| s.children.as_slice()).unwrap_or(&[]) {
            let Some(r) = s.rel("id").and_then(|i| rels.get(i)) else { continue };
            l.sheets.push(Arc::new(Sheet {
                name: s.attr("name").unwrap_or("Hoja").into(),
                hidden: matches!(s.attr("state"), Some("hidden" | "veryHidden")),
                ..Default::default()
            }));
            parts.push(r.target.clone());
        }
        let names: Option<Vec<Name>> = n.child("definedNames").map(|d| d.all_items("definedName").filter_map(|d| {
            Some(Name { name: d.attr("name")?.into(), sheet: d.num("localSheetId"), formula: crate::arrays::known_names(d.text.trim().into()) })
        }).collect());
        l.names = Arc::new(names.unwrap_or_default().into());
        if let Some(p) = n.child("workbookProtection") {
            l.structure = matches!(p.attr("lockStructure"), Some("1" | "true"));
            l.workbook_keys = crate::protection::read_keys(&|k: &str| p.attr(k).map(String::from), true);
        }
        if parts.is_empty() {
            return Err(Error::Corrupt("el libro no tiene hojas".into()));
        }
        l.active = n.path(&["bookViews", "workbookView"]).and_then(|v| v.num("activeTab")).unwrap_or(0);
        if l.sheets.get(l.active).is_none_or(|h| h.hidden) {
            l.active = l.sheets.iter().position(|h| !h.hidden).unwrap_or(0);
        }
        let dynamic = de("sheetMetadata").and_then(|m| q.xml(&m).ok()).map(|n| crate::metadata::dynamic_marks(&n)).unwrap_or_default();
        let pictures = std::cell::RefCell::new(Pictures { before: kept.charts.as_deref_mut().map(std::mem::take).unwrap_or_default(), ..Pictures::new(MAX_PICTURES) });
        if let Some(m) = de("sheetMetadata") {
            l.pictures = Arc::new(ooxml::cell_pictures::read(q, &rels, &m, &mut pictures.borrow_mut().files));
        }
        let mut retry: Vec<(usize, u32, u32)> = vec![];
        let mut order: Vec<usize> = (0..parts.len()).collect();
        order.swap(0, l.active);
        let mut repeats = ooxml::Repeats::default();
        let (diagrams, logos) = <(_, std::cell::RefCell<ooxml::header_pictures::Known>)>::default();
        let (pivots, people) = Default::default();
        let left = std::cell::Cell::new(ooxml::MAX_CELLS);
        for (k, i) in order.into_iter().enumerate() {
            let part = &parts[i];
            let mut h = (*l.sheets[i]).clone();
            q.refresh();
            let rd = ReadState { e: &l.styles, books: &l.books, f1904: l.f1904, texts: l.texts.clone(), rels: q.relationships(part), dynamic: &dynamic, in_cells: &l.pictures, retry: Default::default(), bare: Default::default(), fonts: Default::default(), rich: Default::default(), diagrams: &diagrams, logos: &logos, pictures: &pictures, pivots: &pivots, people: &people, left: &left };
            let r = if repeats.too_many(part) { Err(Error::Large) } else { rd.sheet(q, part, &mut h, kept.sheets.remove(part)) };
            h.truncated = r.is_err();
            if let Some(k) = h.warnings.iter().position(|a| a == crate::DAMAGED) {
                h.warnings.remove(k);
                if l.warnings.first().is_none_or(|a| a != crate::DAMAGED) {
                    l.warnings.insert(0, crate::DAMAGED.into());
                }
            }
            match r {
                Ok(()) => {}
                Err(Error::Large) => h.warnings.push(TOO_LARGE.into()),
                Err(e) => h.warnings.push(format!("hoja dañada, se muestra lo que se pudo leer ({e})")),
            }
            if h.advanced.take().is_some() && h.filter.is_none() {
                h.advanced = l.names.called(crate::filter_more::LIST).find(|n| n.sheet == Some(i)).and_then(|n| Range::read(&n.formula)).filter(|r| r.f0 < r.f1);
            }
            h.loaded = true;
            let rich = rd.rich.take();
            retry.extend(rd.retry.into_inner().into_iter().filter(|p| h.formula(p.0, p.1).is_some()).map(|p| (i, p.0, p.1)));
            if !rich.is_empty() {
                // Written whole in their cells: they are kept with the shared ones.
                let texts = Arc::make_mut(&mut l.texts);
                for (f, c, t, runs) in rich {
                    let Some(x) = h.cell_mut(f, c).filter(|x| x.kind == Kind::Inline && !x.formula) else { continue };
                    if let Some(d) = texts.add(&t, runs) {
                        (x.kind, x.datum) = (Kind::SharedStr, d);
                    }
                }
            }
            l.sheets[i] = Arc::new(h);
            if k == 0 && parts.len() > 1 {
                advance(&l);
            }
        }
        if pictures.borrow().files.full || logos.borrow().full() {
            l.warnings.push("hay imágenes que no se muestran: entre todas ocupan demasiado".into());
        }
        crate::slicers::resolve(q, &part, &mut l, &parts);
        let mut sin: Vec<_> = l.sheets.iter().enumerate().flat_map(|(i, h)| h.no_value.iter().map(move |p| (i, p.0, p.1))).collect();
        if !retry.is_empty() {
            // An array with a function that is not known here cannot be computed better than what the file says,
            // but for an error, which may stand for another.
            let stays = |&(i, f, c): &(usize, u32, u32)| {
                let h = &l.sheets[i];
                let wide = h.arrays.covering(f, c).is_some_and(|a| a.is_dynamic() && !a.range.is_single());
                wide && !h.no_value.contains(&(f, c)) && h.cell(f, c).is_some_and(|x| x.kind != Kind::Error) && h.formula(f, c).is_some_and(|t| crate::functions::unknown_function(&t, &|n| l.defined(n)).is_some())
            };
            sin.extend(recalc::Graph::new(&l).affected(&l, &retry).into_iter().filter(|p| !stays(p)));
            sin.extend(retry);
        }
        if !sin.is_empty() {
            let before: Vec<usize> = l.sheets.iter().map(|h| h.no_value.len()).collect();
            let photos = recalc::complete(&mut l, &sin);
            let full = |c: Option<&Cell>| c.is_some_and(|c| c.kind != Kind::Blank);
            for f in photos.iter().filter(|f| f.formula.is_none() && full(f.cell.as_ref())) {
                let (i, f, c) = f.pos;
                if !full(l.sheets[i].cell(f, c)) {
                    Arc::make_mut(&mut l.sheets[i]).arrays.left.insert((f, c));
                }
            }
            let mut last: Option<(usize, Range)> = None;
            for f in photos.iter().filter(|f| !l.sheets[f.pos.0].arrays.is_empty()).map(|f| f.pos).collect::<Vec<_>>() {
                // The cells of an array come one after the other.
                if last.is_some_and(|(h, r)| h == f.0 && r.contains(f.1, f.2)) {
                    continue;
                }
                last = l.sheets[f.0].arrays.covering(f.1, f.2).map(|a| (f.0, a.range));
                if let Some((h, r)) = last {
                    Arc::make_mut(&mut l.sheets[h]).arrays.refresh((r.f0, r.c0));
                }
            }
            // One that was tried again for its error, and what reads it, without a better result: what the file says stays.
            let mut seen = std::collections::HashSet::new();
            for f in photos.iter().filter(|f| f.formula.is_some() && seen.insert(f.pos) && !f.no_value) {
                let ((i, r, c), Some(was)) = (f.pos, f.cell) else { continue };
                let h = &l.sheets[i];
                if h.no_value.contains(&(r, c)) && h.shows_its_text(r, c) && h.arrays.covering(r, c).is_none_or(|a| a.range.is_single()) {
                    let h = Arc::make_mut(&mut l.sheets[i]);
                    h.no_value.remove(&(r, c));
                    if let Some(x) = h.cell_mut(r, c) {
                        (x.kind, x.datum) = (was.kind, was.datum);
                    }
                }
            }
            for (h, n) in l.sheets.iter_mut().zip(before).filter(|x| x.1 > 0) {
                let remaining = h.no_value.len();
                let texts = h.no_value.iter().filter(|p| h.shows_its_text(p.0, p.1)).count();
                let h = Arc::make_mut(h);
                if n > remaining {
                    h.warnings.push(format!("{} fórmulas sin resultado guardado, calculadas al abrir", n - remaining));
                }
                if remaining > texts {
                    h.warnings.push(format!("{} fórmulas que dependen de sí mismas: muestran 0", remaining - texts));
                }
                if texts > 0 {
                    h.warnings.push(format!("{texts} fórmulas sin resultado guardado: se muestra la fórmula"));
                }
            }
            if let Some(c) = kept.computed {
                *c = photos;
            }
        }
        if let Some(c) = kept.charts {
            let known = pictures.into_inner().charts.into_iter().filter_map(|(p, (mark, g))| Some((p, (mark?, g)))).collect();
            *c = Charts { theme: l.styles.theme.clone(), known };
        }
        l.resolve_charts();
        Ok(l)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub(crate) fn package(sheet: &str, extra: &[(&str, &str)], wb: &str) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let t = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let mut put = |n: &str, s: &str| {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        };
        put("_rels/.rels", &format!("<Relationships><Relationship Id='a' Type='{t}/officeDocument' Target='/xl/workbook.xml'/></Relationships>"));
        put("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id='h' Type='{t}/worksheet' Target='worksheets/h.xml'/><Relationship Id='s' Type='{t}/styles' Target='/xl/styles.xml'/><Relationship Id='t' Type='{t}/sharedStrings' Target='s.xml'/></Relationships>"));
        put("xl/workbook.xml", &format!("<workbook>{wb}<sheets><sheet name='Uno' r:id='h'/></sheets></workbook>"));
        put("xl/worksheets/h.xml", &format!("<worksheet>{sheet}</worksheet>"));
        for (n, s) in extra {
            put(n, s);
        }
        z.finish().unwrap().into_inner()
    }
    pub(crate) fn workbook(sheet: &str, extra: &[(&str, &str)], wb: &str) -> Workbook {
        Workbook::from_package(&mut Package::from_bytes(package(sheet, extra, wb)).unwrap(), &mut |_| {}).unwrap()
    }
    const STYLES: &str = "<styleSheet><numFmts><numFmt numFmtId='170' formatCode='0.0'/></numFmts><fonts><font/><font><b/><sz val='20'/></font></fonts><fills><fill/><fill><patternFill patternType='solid'><fgColor rgb='FFFF0000'/></patternFill></fill></fills><cellXfs><xf/><xf numFmtId='14' fillId='1'/><xf numFmtId='170' fontId='1'/></cellXfs><dxfs><dxf><fill><patternFill><bgColor rgb='FF00FF00'/></patternFill></fill></dxf></dxfs></styleSheet>";

    #[test]
    fn cells_without_reference() {
        let l = workbook("<sheetData><row><c><v>1</v></c><c><v>2</v></c></row><row><c t='inlineStr'><is><t>x</t></is></c></row></sheetData>", &[], "");
        let h = &l.sheets[0];
        assert_eq!((l.visible(h, 0, 1), l.visible(h, 1, 0)), ("2".into(), "x".into()));
    }
    /// The cells that are read in one go give the same as those read tag by tag, which are the ones with one more space.
    #[test]
    fn plain_cells_read_the_same_both_ways() {
        let row = |n: usize| {
            format!(
                "<row r=\"{n}\"><c r=\"A{n}\" s=\"1\"><v>{n}.25</v></c><c r=\"B{n}\" t=\"s\"><v>1</v></c><c r=\"C{n}\" s=\"2\" t=\"str\"><f>A{n}&amp;\"x\"</f><v>{n}.25x</v></c>\
                 <c r=\"D{n}\" s=\"1\"/><c r=\"E{n}\"><f>A{n}*2</f><v>1e3</v></c><c r=\"F{n}\" t=\"b\"><v>1</v></c><c r=\"G{n}\" t=\"e\"><v>#DIV/0!</v></c><c r=\"H{n}\"><f></f><v></v></c>\
                 <c r=\"I{n}\"><f>_xlfn.anchorarray(A1)+2026!A1</f><v>3</v></c><c r=\"J{n}\" t=\"str\"><v>\u{f1}_x000A_</v></c><c r=\"K{n}\" t=\"s\"><v> 0 </v></c><c r=\"L{n}\" s=\"\" t=\"\"><v>nada</v></c>\
                 <c r=\"$m{n}\"><v>5</v></c><c r=\"\"><v>6</v></c><c r=\"P{n}\" t=\"d\"><v>2024-02-03</v></c><c r=\"Q{n}\"><!-- --><v>7</v></c><c r=\"R{n}\"><v>8</v><f>A{n}</f></c><c r=\"S{n}\"><f>A1/0</f></c></row>"
            )
        };
        // Long enough to be read in several pieces.
        let x = format!("<sheetData>{}</sheetData>", (1..400).map(row).collect::<String>());
        let read = |x: &str| {
            let l = workbook(x, &[("xl/styles.xml", STYLES), ("xl/s.xml", "<sst><si><t>uno</t></si><si><t>dos</t></si></sst>")], "");
            let h = &l.sheets[0];
            let of = |c: Option<&Cell>| c.map(|c| (c.datum, c.col, c.style, c.kind, c.formula));
            let cells: Vec<_> = (0..400).flat_map(|f| (0..20).map(move |c| (f, c))).map(|(f, c)| (of(h.cell(f, c)), h.formula(f, c).map(|x| x.to_string()), l.visible(h, f, c))).collect();
            assert!(!h.truncated && cells.iter().filter(|x| x.0.is_some()).count() > 399 * 14, "{:?}", h.warnings);
            (cells, h.used, h.texts.to_string())
        };
        assert_eq!(read(&x), read(&x.replace("<c r=", "<c  r=")));
    }
    #[test]
    fn sparse_sheet_does_not_exhaust_memory() {
        let l = workbook("<cols><col min='1' max='16384' width='10' style='1'/></cols><sheetData><row r='1048576'><c r='XFD1048576'><v>7</v></c></row></sheetData>", &[("xl/styles.xml", STYLES)], "");
        let h = &l.sheets[0];
        assert_eq!(h.num_cells(), 1);
        assert_eq!(l.visible(h, 1_048_575, 16_383), "7");
        assert_eq!(h.style(5, 5), 1);
        assert_eq!(h.width.size(9), 70.);
    }
    #[test]
    fn unordered_and_repeated() {
        let l = workbook("<sheetData><row r='3'><c r='B3'><v>3</v></c><c r='A3'><v>1</v></c></row><row r='1'><c r='A1'><v>9</v></c></row></sheetData>", &[], "");
        let h = &l.sheets[0];
        assert_eq!((l.visible(h, 0, 0), l.visible(h, 2, 0), l.visible(h, 2, 1)), ("9".into(), "1".into(), "3".into()));
    }
    /// Found by the fuzzer: a worksheet with two `sheetData` elements left its rows out of
    /// order (each one was in order by itself), and a lookup over them then took cells from
    /// outside its range and overflowed.
    #[test]
    fn two_sheet_data_elements() {
        let data = "<sheetData><row r='1'><c r='A1'><v>1</v></c><c r='B1'><v>10</v></c></row><row r='2'><c r='A2'><v>2</v></c><c r='B2'><v>20</v></c></row><row r='3'><c r='A3'><f>VLOOKUP(2,A1:B2,2,FALSE)</f></c></row></sheetData>";
        let t = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, s) in [
            ("_rels/.rels", format!("<Relationships><Relationship Id='a' Type='{t}/officeDocument' Target='/xl/workbook.xml'/></Relationships>")),
            ("xl/_rels/workbook.xml.rels", format!("<Relationships><Relationship Id='h' Type='{t}/worksheet' Target='worksheets/h.xml'/></Relationships>")),
            ("xl/workbook.xml", "<workbook><sheets><sheet name='Uno' r:id='h'/></sheets></workbook>".into()),
            ("xl/worksheets/h.xml", format!("<worksheet>{data}{data}</worksheet>")),
        ] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        }
        let mut q = Package::from_bytes(z.finish().unwrap().into_inner()).unwrap();
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let h = &l.sheets[0];
        assert!(h.rows.windows(2).all(|w| w[0].num < w[1].num));
        assert_eq!((h.num_cells(), l.visible(h, 2, 0)), (5, "20".into()));
    }
    /// Found by the fuzzer: rows without number after the last possible one overflowed.
    #[test]
    fn rows_after_the_last_number() {
        let l = workbook("<sheetData><row r='1'><c><v>1</v></c></row><row r='4294967295'><c><v>2</v></c></row><row><c><v>3</v></c></row><row><c><v>4</v></c></row></sheetData>", &[], "");
        let h = &l.sheets[0];
        assert_eq!((h.num_cells(), l.visible(h, 0, 0)), (1, "1".into()));
    }
    #[test]
    fn truncated_and_unordered() {
        let l = workbook("<sheetData><row r='2'><c r='C2'><v>3</v></c><c r='A2'><v>1</v></c></row><row r='1'><c r='A1'><v>9</v></c></row><row r='5'><c", &[], "");
        let h = &l.sheets[0];
        assert_eq!((l.visible(h, 0, 0), l.visible(h, 1, 0), l.visible(h, 1, 2)), ("9".into(), "1".into(), "3".into()));
        assert!(h.warnings[0].contains("dañada"));
    }
    #[test]
    fn styles_texts_dates() {
        let l = workbook(
            "<sheetData><row r='1'><c r='A1' s='1'><v>0</v></c><c r='B1' t='s'><v>1</v></c><c r='C1' t='b'><v>1</v></c><c r='D1' t='e'><v>#N/A</v></c><c r='E1' s='2'><v>2.25</v></c></row></sheetData>",
            &[("xl/styles.xml", STYLES), ("xl/s.xml", "<sst><si><t>a</t></si><si><r><t>ne</t></r><r><rPr><b/></rPr><t>gro</t></r><rPh><t>no</t></rPh></si></sst>")],
            "<workbookPr date1904='1'/>",
        );
        let h = &l.sheets[0];
        let v: Vec<_> = (0..5).map(|c| l.visible(h, 0, c)).collect();
        assert_eq!(v, ["01/01/1904", "negro", "VERDADERO", "#N/D", "2,3"]);
        assert_eq!(l.rich_runs(h.cell(0, 1).unwrap()).unwrap()[1].begin, 2);
        assert_eq!(l.styles.style(1).fill, Some(0xFF0000));
        assert!(h.height.size(0) > 30.);
    }
    #[test]
    fn functions_of_2007_lose_a_prefix_they_never_had() {
        let l = workbook("<sheetData><row r='1'><c r='A1'><f>_xlfn.IFERROR(1/0,\"_xlfn.SUM(\")&amp;_xlfn.STDEV.S(1,2)</f></c><c r='B1'><f t='shared' ref='B1:B2' si='0'>_xlfn.SUMIFS(C1,D1,1)</f></c><c r='C1'><f>_xlfn.FOO(1)</f></c></row><row r='2'><c r='B2'><f t='shared' si='0'/></c></row></sheetData>", &[], "");
        let f = |r, c| l.sheets[0].formula(r, c).unwrap();
        assert_eq!(f(0, 0), "IFERROR(1/0,\"_xlfn.SUM(\")&_xlfn.STDEV.S(1,2)");
        assert_eq!((f(0, 1), f(1, 1), f(0, 2)), ("SUMIFS(C1,D1,1)".into(), "SUMIFS(C2,D2,1)".into(), "_xlfn.FOO(1)".into()));
        // Also in names, conditional formats and validations.
        let sheet = "<sheetData/><conditionalFormatting sqref='A1'><cfRule type='expression' priority='1'><formula>_xlfn.IFERROR(A1,0)</formula></cfRule></conditionalFormatting>\
            <dataValidations count='1'><dataValidation type='custom' sqref='B1'><formula1>_xlfn.COUNTIFS(A1,1)=1</formula1></dataValidation></dataValidations>";
        let l = workbook(sheet, &[], "<definedNames><definedName name='n'>_xlfn.SUMIFS(Uno!$A$1,Uno!$B$1,1)+_xlfn.STDEV.S(1,2)</definedName></definedNames>");
        assert_eq!(l.names[0].formula, "SUMIFS(Uno!$A$1,Uno!$B$1,1)+_xlfn.STDEV.S(1,2)");
        assert_eq!(l.sheets[0].validations[0].f1, "COUNTIFS(A1,1)=1");
        assert!(format!("{:?}", l.sheets[0].conditional).contains("\"IFERROR(A1,0)\""));
        // Thousands of prefixes without a function.
        let many = "_xlfn.".repeat(200_000);
        let t = testdir::CpuTimer::start();
        assert_eq!(crate::arrays::known_names(many.clone()), many);
        assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
    }
    #[test]
    fn formulas() {
        let l = workbook("<sheetData><row r='1'><c r='A1'><f t='shared' ref='A1:A2' si='0'>SUM(B1,$C$1)</f><v>3</v></c></row><row r='2'><c r='A2'><f t='shared' si='0'/><v>4</v></c><c r='B2'><f>1.5+A1</f></c><c r='C2'><f>B2*2</f></c><c r='D2'><f>_xlfn.WEBSERVICE(\"m\")</f></c><c r='E2'><f>E2+1</f></c></row></sheetData>", &[], "");
        let h = &l.sheets[0];
        assert_eq!(l.editable(h, 1, 0), "=SUMA(B2;$C$1)");
        assert_eq!(l.visible(h, 1, 1), "4,5");
        assert_eq!(l.visible(h, 1, 2), "9");
        assert_eq!(l.visible(h, 1, 3), "=SERVICIOWEB(\"m\")");
        assert_eq!(l.visible(h, 1, 4), "0");
        assert_eq!(h.warnings.len(), 3);
    }
    #[test]
    fn conditional_and_merged() {
        let cf = "<conditionalFormatting sqref='A1:A4'><cfRule type='cellIs' operator='greaterThan' dxfId='0' priority='1'><formula>2</formula></cfRule></conditionalFormatting>\
        <conditionalFormatting sqref='B1:B4'><cfRule type='expression' dxfId='0' priority='2'><formula>AND($A1&lt;3,MOD(ROW(),2)=0)</formula></cfRule></conditionalFormatting>\
        <conditionalFormatting sqref='C1:C4'><cfRule type='colorScale' priority='3'><colorScale><cfvo type='min'/><cfvo type='max'/><color rgb='FF000000'/><color rgb='FFFFFFFF'/></colorScale></cfRule></conditionalFormatting>\
        <conditionalFormatting sqref='D1'><cfRule type='iconSet' priority='4'/></conditionalFormatting>";
        let rows: String = (1..=4).map(|i| format!("<row r='{i}'><c r='A{i}'><v>{i}</v></c><c r='C{i}'><v>{i}</v></c></row>")).collect();
        let l = workbook(&format!("<sheetData>{rows}</sheetData><mergeCells><mergeCell ref='E1:F2'/></mergeCells>{cf}"), &[("xl/styles.xml", STYLES)], "");
        let h = &l.sheets[0];
        let r = |f, c| conditional::effect(&l, h, f, c).and_then(|e| e.dxf.fill);
        assert_eq!((0..4).map(|f| r(f, 0)).collect::<Vec<_>>(), [None, None, Some(0xFF00), Some(0xFF00)]);
        assert_eq!((0..4).map(|f| r(f, 1)).collect::<Vec<_>>(), [None, Some(0xFF00), None, None]);
        assert_eq!((r(0, 2), r(3, 2)), (Some(0), Some(0xFFFFFF)));
        assert_eq!(h.merged_at(1, 5), Range::read("E1:F2"));
        assert_eq!(h.warnings, ["regla de formato condicional no compatible"]);
    }
    #[test]
    fn iso() {
        assert_eq!(iso_date("2023-03-15T12:00:00", false), Some(45000.5));
        assert_eq!(iso_date("1900-01-01", false), Some(1.));
    }
    #[test]
    fn a_column_hidden_by_libreoffice_stays_hidden() {
        for (word, gone) in [("1", true), ("true", true), ("0", false), ("false", false)] {
            let l = workbook(&format!("<cols><col min='4' max='4' width='9.14' hidden='{word}'/></cols><sheetData><row r='1'><c r='D1'><v>7</v></c></row></sheetData>"), &[], "");
            assert_eq!(l.sheets[0].width.size(3) == 0., gone, "{word}");
        }
    }
    #[test]
    fn numbers_as_the_library_reads_them() {
        let mut q = 77u64;
        let mut next = |n: u64| {
            q = q.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (q >> 20) % n
        };
        let mut v: Vec<String> = ["0", "-0", "-0.0", ".5", "5.", ".", "-", "", "1.2.3", "+1", "1e5", "1E-3", " 7 ", "0.1", "007", "999999999999999", "9999999999999999", "0.00000000000001", "inf", "NaN", "1-2"].map(String::from).to_vec();
        for _ in 0..100_000 {
            let (sign, figures) = (["", "-"][next(2) as usize], next(17) as usize + 1);
            let mut s: String = (0..figures).map(|_| (b'0' + next(10) as u8) as char).collect();
            if next(4) > 0 {
                s.insert(next(figures as u64 + 1) as usize, '.');
            }
            v.push(format!("{sign}{s}"));
        }
        for s in v {
            let before = s.trim().parse::<f64>().ok().filter(|x| x.is_finite());
            assert_eq!(num(s.as_bytes()).map(f64::to_bits), before.map(f64::to_bits), "{s}");
        }
        for s in ["0", "7", "12", "65535", "65536", "+3", " 4 ", "", "x", "1x"] {
            assert_eq!(small(s.as_bytes()), number::<u16>(s.as_bytes()), "{s}");
        }
    }
    #[test]
    fn excel_escapes() {
        let mut s = "a_x000D__x000A_b_x1".to_string();
        ooxml::unescape(&mut s);
        assert_eq!(s, "a\nb_x1");
        // And the other way round, the same comes back.
        for t in ["_x0041_", "d_x000D_", "_x005F_x0041_", "_x_x0041_", "_x00é_", "\u{1}_x", "_xZZZZ_", "plain"] {
            let mut s = ooxml::escape_x(t).into_owned();
            assert!(!s.contains('\u{1}'));
            ooxml::unescape(&mut s);
            assert_eq!(s, t);
        }
        assert_eq!(ooxml::escape_x("d_x000D_"), "d_x005F_x000D_");
    }
}
