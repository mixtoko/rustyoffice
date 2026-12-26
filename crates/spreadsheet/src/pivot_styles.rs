//! Excel's built-in styles of pivot tables (Light, Medium and Dark, 1-28 each) and how a cell of a
//! table looks with one of them.
//!
//! As in the styles of tables, each family is a pattern over the theme: the first style of each
//! row of seven is grey and the other six use the accents. The patterns were
//! taken from `presetTableStyles.xml` as it comes with Apache POI (Apache-2.0, see
//! THIRD-PARTY-LICENSES.txt), written here in another way. What each row and column is of (total,
//! subtotal, group) is said by the definition of the table.
use crate::own_styles::stripe;
use crate::styles::{Stroke, Styles};
use crate::table_styles::{paint, Element, Look};
use crate::Range;
use ooxml::theme::{tint, Color, Theme};
use ooxml::xml::Node;

/// The parts of a style, in the order they are painted; what comes later wins. Labels and values of
/// the filters, whole table, first and second stripe of the columns and of the rows, first column,
/// headers, first header, subtotal column, subtotal rows of the outermost field and the next one,
/// headers of columns and groups of rows by their level, and grand total. Only styles that
/// somebody made have the last ones: the other subtotal columns, the third subtotal row, blank rows
/// and the column of the grand total.
pub(crate) const PARTS: &str = "PQWcCrRFHExsSijk123TyzubL";
/// How each part is painted.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    pub looks: [Element; PARTS.len()],
    /// What each stripe takes, as in `table_styles::Style`.
    pub sizes: [u32; 4],
}
/// Each part with what it paints, for the accents and, after the bar, for the greys if they are not
/// the same: `*` bold (`!` also, but not with the first accent), `c` letters, `f` background, and
/// lines on some sides (`l`, `r`, `t`, `b`, and `h` and `v` the inner ones), thin `-`, medium `~` or
/// double `=`. The colours are the accent, the dark one or the white one of the theme, or the accent
/// of that number, with their tint.
const PATTERNS: [&str; 12] = [
    // Light 1-7.
    "P tb-a/tb-d+50; Q tb-a/tb-d+50; W cd h-a+80/cd h-w-15; c fa+80 lrtbhv-a+60/fw-15 lrtbhv-w-35; r fa+80 tb-a+60/fw-15 tb-w-35; H * cd tb-a/* cd tb-d+50; s * cd; S ! ca/* cd+50; 1 * cd; 2 ! ca/* cd+50; T * cd fw tb-a/* cd fw tb-d+50",
    // Light 8-14.
    "W ca-25 h-a+80/cd h-w-15; c lrtb-a/lrtb-w-45; r lrtb-a+60/lrtb-w-35; F r-a/r-d+50; H * cd lrtb~a h-w/* cd lrtb~d+50 h-w; s * cd fa+80 tb-a+60/* cd fw-15 tb-w-35; S * cd; j t-a+80/t-w-35; k t-a+80/; 1 * cd fa+80 b-w/* cd fw-15 b-w; 2 * cd; T * cd lrtb~a/* cd lrtb~d+50",
    // Light 15-21.
    "P fa+80 b-a+40/fw-15 b-w-35; Q fa+80 b-a+40/fw-15 b-w-35; c fw-15 lr-w-25; r fw-15; H * cd fa+80 b-a+40/* cd fw-15 b-w-35; x fw-15; s * cd tb-a/* cd tb-d+50; S * cd; 1 * cd b-a+40/* cd b-w-35; 2 * cd; T * cd fa+80 t-a+40/* cd fw-15 t-w-35",
    // Light 22-28.
    "P ca-25/* cd; W ca-25 lrtbv-a/cd lrtbv-d+50; c fa+80/fw-15; r fa+80 tb-d+50/fw-15 tb-d+50; F ca-25/* cd; H ca-25 b-a/* cd b-d+50; x ca-25/* cd lr-w-35; s ca-25/* cd; S ca-25/* cd; T ca-25 t-a/* cd t-d+50",
    // Medium 1-7.
    "P tb-a+80/tb-w-15; Q tb-a+80/tb-w-15; W cd h-a+80/cd h-w-15; c lr-a-25/lr-d+50; r tbh-a-25/tbh-d+50; H cw fa-25 h-a-25/cw fd+50 h-d+50; E * cw; s * cw fa+40/* cw fw-35; S * cd fw-15; i b-a+60/b-w-15; 1 cw fa+40 b-a+80 h-a+40/cw fw-35 bh-w-15; 2 fa+80 b-a/fw-15 b-w-15; T * cd t=a-25/* cd t=d+50",
    // Medium 8-14.
    "P fa+80/fw-15; Q fa+80/fw-15; W cd; c lr-a+40/lr~w-15; r tbh-a+40/tbh-w-25; H * cw fa t~a-25/* cw fd+50 t~d+50; x * cd lrtb~a+60/* cd lrtb~w-25; s * cd fa+60/* cd fw-25; S * cd; 1 * cd fa+80/* cd fw-15; 2 * cd; T * cd t-a-25 b~a-25/* cd t-d b~d+50",
    // Medium 15-21.
    "P tb-d; Q tb-d; W cd fa+80 lrv-a+60/cd fw-5 lrv-w-15; c fa+80 lr-a+60/fw-15 lr-w-25; r fa+80 tb-a+60/fw-15 tb-w-25; H cw fd; x cd fa+60 lrt-a+40/cd fw-25 lrt-w-35; s * cd b-a+60/* cd b-w-25; S * cd+50; 1 * cd; 2 * cd+50; 3 * cd; T cw fd",
    // Medium 22-28.
    "P * ca-25 fa+60/* cd+50 fw-25; W ca-25 fa+80 v-w/cd+50 fw-15 v-w; C fa+60/fw-25; R fa+60/fw-25; F * ca-25 fa+60/* cd+50 fw-25; H * ca-25 b-w/* cd+50 b-w; s * cd; S * cd; 1 * cd; T * ca-25/* cd+50",
    // Dark 1-7.
    "P * cw fa-50 h-a-50/* cw fd+50 h-d+50; Q cw fa-50 h-a-50/cw fd+50 h-d+50; W cd fa+60 h-a+80/cd fw-25 h-w-15; C lr-a+80/lr-w-15; R fa+40/fw-35; H * cw fa-50 b-a h-a-50/* cw fd+50 b-w h-d+50; s * cd b-a+80/* cd b-w-35; 1 * cd fa+80 tb-a+40/* cd fw-15 tb-w-35; 2 * cd; T * cw fa-50/* cw fd+50",
    // Dark 8-14.
    "P ltb~d+50; Q rtb~d+50; W cd fa+80 lrtb~d+50/cd fw-15 lrtb~d+50; c lr-a+40/lr-w-45; C lr-a+40/lr-w-45; R tb-a+60/tb-w-25; H * cw fd+25; s * cd fa+60/* cd fw-25; j t~a+80/t~w-25; k t~a+80/t~w-25; 1 * cd fa+60 b~a+80/* cd fw-25 b~w-15; 2 * cd; T * cw fd+25",
    // Dark 15-21.
    "P * cw; W ca+80 fa/cw-15 fw-45; c lr-a+40/lr-w-25; r tb-a+40/tb-w-35; H * cw fd; x fa-25 lrtb-a+40/fd+50 lrtb-w-35; s * cw; i b-a+40/b-w-35; 1 * cw fa-25/* cw fd+50 b-1+80; 2 * cw; T * cw fd",
    // Dark 22-28.
    "P fa-25/fd+50; W ca+80 fa v-w/cw-15 fw-50 v-w; C fa+40/fw-45; R fa+40/fw-45; F fa-25/fd+50; H fa-25 b~w/fd+50 b~w; E * cw; s ca+80/* cw-15; S * cw/* cd; 1 * cw; 2 * cw; T * cw t~w",
];

/// More lines than these are not told apart: only the headers and the grand totals are.
const MAX_LINES: usize = 1 << 20;

/// What a row or a column of the data is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Plain,
    /// Of an item with more detail under it, by its level from zero.
    Group(u8),
    Subtotal(u8),
    Total,
    Blank,
}

/// How a pivot table is painted.
#[derive(Clone, Debug)]
pub(crate) struct PivotLook {
    parts: Parts,
    /// Its style is one of Excel, not of the file.
    pub built_in: bool,
    /// It has something for the filters, over the table.
    range: Range,
    /// First row and column of the data.
    data: (u32, u32),
    /// One for each row and column of the data, or only the last ones.
    rows: Vec<Line>,
    cols: Vec<Line>,
    /// Levels of the headers of the columns.
    levels: u32,
    /// Rows and columns of the filters.
    pages: (u32, u32),
    row_headers: bool,
    col_headers: bool,
    row_stripes: bool,
    col_stripes: bool,
}

/// Family and number, from zero, of a built-in style.
fn index(name: &str) -> Option<(usize, usize)> {
    let s = name.strip_prefix("PivotStyle")?;
    ["Light", "Medium", "Dark"].iter().enumerate().find_map(|(i, f)| Some((i, s.strip_prefix(f)?.parse::<usize>().ok().filter(|n| (1..=28).contains(n))? - 1)))
}

fn parts(name: &str, theme: &Theme) -> Option<Parts> {
    let (family, n) = index(name)?;
    let k = n % 7;
    let color = |s: &str| -> Option<Color> {
        let c = match s.chars().next()? {
            'a' => theme.colors[3 + k],
            'd' => theme.colors[0],
            'w' => theme.colors[1],
            n => theme.colors[3 + n.to_digit(7)? as usize],
        };
        Some(tint(c, s[1..].parse::<i32>().map_or(0., |t| t as f64 / 100.)))
    };
    let mut all = Parts::default();
    for p in PATTERNS[family * 4 + n / 7].split("; ") {
        let (code, p) = p.split_once(' ')?;
        let (accents, greys) = p.split_once('/').unwrap_or((p, p));
        let e = &mut all.looks[PARTS.find(code)?];
        for t in if k == 0 { greys } else { accents }.split(' ') {
            match t.as_bytes().first() {
                Some(b'*') => e.bold = true,
                Some(b'!') => e.bold = k > 1,
                Some(b'c') => e.color = color(&t[1..]),
                Some(b'f') => e.fill = color(&t[1..]),
                Some(_) => {
                    let i = t.find(['-', '~', '='])?;
                    let stroke = match t.as_bytes()[i] {
                        b'-' => Stroke::Thin,
                        b'~' => Stroke::Medium,
                        _ => Stroke::Double,
                    };
                    let side = color(&t[i + 1..]).map(|c| (stroke, c));
                    t[..i].bytes().filter_map(|s| b"lrtbhv".iter().position(|x| *x == s)).for_each(|s| e.lines[s] = side);
                }
                None => {}
            }
        }
    }
    Some(all)
}

impl PivotLook {
    /// How the table with that definition is painted, if its style is one of these.
    pub(crate) fn read(t: &Node, range: Range, styles: &Styles) -> Option<PivotLook> {
        let info = t.child("pivotTableStyleInfo")?;
        let parts = {
            let name = info.attr("name")?;
            parts(name, &styles.theme).or_else(|| Some(styles.own_style(name)?.pivot.clone()))?
        };
        let on = |a: &str| matches!(info.attr(a), Some("1" | "true"));
        let place = t.child("location")?;
        let first = |a: &str| place.num::<u32>(a).unwrap_or(1);
        let data = (range.f0.checked_add(first("firstDataRow"))?, range.c0.checked_add(first("firstDataCol"))?);
        let fields = |a: &str| t.child(a).into_iter().flat_map(|x| x.all_items("field")).filter_map(|f| f.num::<i64>("x")).collect::<Vec<_>>();
        let (rows, cols) = (fields("rowFields"), fields("colFields"));
        let values = t.child("dataFields").map_or(1, |d| d.all_items("dataField").count().max(1));
        let lines = |fields: &[i64], items: &str, totals: &str, n: u32| -> Vec<Line> {
            let list: Vec<Line> = t
                .child(items)
                .into_iter()
                .flat_map(|x| x.all_items("i"))
                .take(MAX_LINES)
                .map(|l| {
                    // The first items are those of the line before.
                    let depth = l.num::<usize>("r").unwrap_or(0).saturating_add(l.all_items("x").count());
                    let level = depth.saturating_sub(1).min(9) as u8;
                    match l.attr("t") {
                        Some("grand") => Line::Total,
                        Some("blank") => Line::Blank,
                        None | Some("data") if depth > 0 && depth < fields.len() => Line::Group(level),
                        None | Some("data") => Line::Plain,
                        Some(_) => Line::Subtotal(level),
                    }
                })
                .collect();
            if list.len() as u32 == n {
                return list;
            }
            // Those of an ODS are told apart.
            let told = if items == "rowItems" { crate::pivot_points::told_lines(t) } else { vec![] };
            if n > 0 && told.len() as u32 == n {
                let line = |&(levels, _, kind): &(u8, u8, Option<char>)| match kind {
                    Some('g') => Line::Total,
                    Some('b') => Line::Blank,
                    Some(_) => Line::Subtotal(levels.saturating_sub(1).min(9)),
                    None if levels > 0 && (levels as usize) < fields.len() => Line::Group((levels - 1).min(9)),
                    None => Line::Plain,
                };
                return told.iter().map(line).collect();
            }
            // One that has not been computed by Excel does not say it. The totals are the last ones.
            let has = !matches!(t.attr(totals), Some("0" | "false")) && fields.iter().any(|x| *x >= 0);
            let k = if !has { 0 } else if fields.contains(&-2) { values as u32 } else { 1 };
            vec![Line::Total; if k < n { k as usize } else { 0 }]
        };
        let size = ((range.f1 + 1).saturating_sub(data.0), (range.c1 + 1).saturating_sub(data.1));
        Some(PivotLook {
            built_in: info.attr("name").and_then(index).is_some(),
            parts,
            range,
            data,
            rows: lines(&rows, "rowItems", "rowGrandTotals", size.0),
            cols: lines(&cols, "colItems", "colGrandTotals", size.1),
            levels: cols.len() as u32,
            pages: (place.num("rowPageCount").unwrap_or(0), place.num("colPageCount").unwrap_or(0)),
            row_headers: on("showRowHeaders"),
            col_headers: on("showColHeaders"),
            row_stripes: on("showRowStripes"),
            col_stripes: on("showColStripes"),
        })
    }

    /// Where it paints: the table and its filters.
    pub(crate) fn zones(&self) -> Vec<Range> {
        let r = self.range;
        let filters = |n: u32, across: u32| Some(Range { f0: r.f0.checked_sub(n.checked_add(1)?)?, c0: r.c0, f1: r.f0.checked_sub(2)?, c1: r.c0.saturating_add(across.saturating_mul(3).saturating_sub(2)).min(crate::MAX_COLS - 1) });
        std::iter::once(r).chain(Some(self.pages).filter(|p| p.0 > 0).and_then(|(n, across)| filters(n, across.max(1)))).collect()
    }
    fn put(&self, x: &mut Look, part: char, r: Range, f: u32, c: u32) {
        if let Some(e) = PARTS.find(part).map(|i| &self.parts.looks[i]) {
            paint(x, e, r, f, c);
        }
    }

    pub(crate) fn last_row(&self) -> u32 {
        self.range.f1
    }
    /// Look of cell (f, c), if it is one of the table or of its filters.
    pub(crate) fn at(&self, f: u32, c: u32) -> Option<Look> {
        let r = self.range;
        let mut x = Look::default();
        if !r.contains(f, c) {
            // Each filter is a label and its value; those next to each other leave a column between.
            let (n, across) = self.pages;
            let end = r.f0.checked_sub(2)?;
            let start = end.checked_sub(n.checked_sub(1)?)?;
            let k = c.checked_sub(r.c0)?;
            if f < start || f > end || k % 3 == 2 || k / 3 >= across.max(1) {
                return None;
            }
            self.put(&mut x, if k % 3 == 0 { 'P' } else { 'Q' }, Range { f0: start, c0: c, f1: end, c1: c }, f, c);
            return Some(x);
        }
        // Lines that are not told apart are only the last ones.
        let line = |all: &[Line], i: Option<u32>, n: u32| -> Option<Line> {
            let i = i? as usize;
            Some(i.checked_sub((n as usize).saturating_sub(all.len())).and_then(|i| all.get(i)).copied().unwrap_or(Line::Plain))
        };
        let (df, dc) = self.data;
        let row = line(&self.rows, f.checked_sub(df), (r.f1 + 1).saturating_sub(df));
        let col = line(&self.cols, c.checked_sub(dc), (r.c1 + 1).saturating_sub(dc));
        let level = |parts: &[char], k: u8| parts[(k as usize).min(parts.len() - 1)];
        let (across, down) = (Range { f0: f, f1: f, ..r }, Range { c0: c, c1: c, ..r });
        self.put(&mut x, 'W', r, f, c);
        if self.col_stripes && row.is_some() && row != Some(Line::Total) && col.is_some_and(|l| l != Line::Total) {
            let (k, a, b) = stripe(c - dc, [self.parts.sizes[0], self.parts.sizes[1]]);
            self.put(&mut x, ['c', 'C'][k], Range { f0: df, c0: dc + a, c1: (dc + b).min(r.c1), ..r }, f, c);
        }
        if self.row_stripes && row.is_some_and(|l| l != Line::Total) {
            let (k, a, b) = stripe(f - df, [self.parts.sizes[2], self.parts.sizes[3]]);
            self.put(&mut x, ['r', 'R'][k], Range { f0: df + a, f1: (df + b).min(r.f1), ..r }, f, c);
        }
        if self.row_headers && c == r.c0 {
            self.put(&mut x, 'F', down, f, c);
        }
        if self.col_headers && row.is_none() {
            self.put(&mut x, 'H', Range { f1: df.saturating_sub(1), ..r }, f, c);
            if (f, c) == (r.f0, r.c0) {
                self.put(&mut x, 'E', Range::single(f, c), f, c);
            }
        }
        if let Some(Line::Subtotal(k @ 0..3)) = col {
            self.put(&mut x, level(&['x', 'y', 'z'], k), down, f, c);
        }
        if row == Some(Line::Blank) {
            self.put(&mut x, 'b', across, f, c);
        }
        if let Some(Line::Subtotal(k @ 0..3)) = row {
            self.put(&mut x, level(&['s', 'S', 'u'], k), across, f, c);
        }
        if self.col_headers && row.is_none() && col.is_some() && self.levels > 1 {
            if let Some(k) = (f + self.levels).checked_sub(df).filter(|k| *k < self.levels) {
                self.put(&mut x, level(&['i', 'j', 'k'], k as u8), Range { c0: dc, ..across }, f, c);
            }
        }
        if let Some(Line::Group(k)) = row.filter(|_| self.row_headers) {
            self.put(&mut x, level(&['1', '2', '3'], k), across, f, c);
        }
        if col == Some(Line::Total) {
            self.put(&mut x, 'L', down, f, c);
        }
        if row == Some(Line::Total) {
            self.put(&mut x, 'T', across, f, c);
        }
        Some(x)
    }
}

/// How a small table looks with that style, or with the parts of one that is not in the file yet.
/// `rows` says what each row under the header is: `g` of an item, `p` plain, `s` subtotal, `b` empty
/// and `t` the total; the last column is a total too.
pub(crate) fn sample_look(s: &crate::pivot_look::PivotStyle, made: Option<Parts>, range: Range, rows: &str, styles: &Styles) -> Option<PivotLook> {
    let parts = match made {
        Some(p) => p,
        None => {
            let name = s.name.as_deref()?;
            parts(name, &styles.theme).or_else(|| Some(styles.own_style(name)?.pivot.clone()))?
        }
    };
    let rows = rows.chars().map(|c| match c {
        'g' => Line::Group(0),
        's' => Line::Subtotal(0),
        'b' => Line::Blank,
        't' => Line::Total,
        _ => Line::Plain,
    });
    Some(PivotLook {
        built_in: false,
        parts,
        range,
        data: (range.f0 + 1, range.c0 + 1),
        rows: rows.collect(),
        cols: vec![Line::Total],
        levels: 1,
        pages: (0, 0),
        row_headers: s.row_headers,
        col_headers: s.col_headers,
        row_stripes: s.row_stripes,
        col_stripes: s.col_stripes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::pivot::{Data, Definition, Function};
    use crate::{Target, Workbook};

    /// Two fields in rows, one in columns and two filters, at A5:D11.
    fn table(style: &str, items: bool) -> PivotLook {
        let rows = if items { "<rowItems><i><x/></i><i r=\"1\"><x/></i><i r=\"1\"><x v=\"1\"/></i><i t=\"default\"><x/></i><i t=\"grand\"><x/></i></rowItems><colItems><i><x/></i><i><x v=\"1\"/></i><i t=\"grand\"><x/></i></colItems>" } else { "" };
        let t = format!("<pivotTableDefinition><location ref=\"A5:D11\" firstHeaderRow=\"1\" firstDataRow=\"2\" firstDataCol=\"1\" rowPageCount=\"2\" colPageCount=\"1\"/>\
            <rowFields><field x=\"0\"/><field x=\"1\"/></rowFields><colFields><field x=\"2\"/></colFields>{rows}<dataFields><dataField fld=\"3\"/></dataFields>\
            <pivotTableStyleInfo name=\"{style}\" showRowHeaders=\"1\" showColHeaders=\"1\" showRowStripes=\"1\"/></pivotTableDefinition>");
        PivotLook::read(&Node::read(t.as_bytes()).unwrap(), Range::read("A5:D11").unwrap(), &Styles::default()).unwrap()
    }

    #[test]
    fn every_style_is_understood() {
        let t = Theme::default();
        for f in ["Light", "Medium", "Dark"] {
            for n in 1..=28 {
                let p = parts(&format!("PivotStyle{f}{n}"), &t).unwrap();
                let head = &p.looks[PARTS.find('H').unwrap()];
                assert!(head.fill.is_some() || head.lines.iter().any(Option::is_some) || head.color.is_some(), "{f}{n}");
            }
        }
        // What each pattern says is all used.
        for p in PATTERNS.iter().flat_map(|p| p.split("; ")) {
            let (code, rest) = p.split_once(' ').unwrap();
            assert!(PARTS.contains(code) && code.len() == 1, "{p}");
            assert!(rest.split(['/', ' ']).all(|t| t.is_empty() || "*!cf".contains(&t[..1]) || t[..t.find(['-', '~', '=']).unwrap()].chars().all(|s| "lrtbhv".contains(s))), "{p}");
        }
        for bad in ["PivotStyleLight0", "PivotStyleLight29", "TableStyleLight1", "PivotStyle", "Mine"] {
            assert!(parts(bad, &t).is_none(), "{bad}");
        }
        assert!(!parts("PivotStyleLight2", &t).unwrap().looks[PARTS.find('2').unwrap()].bold && parts("PivotStyleLight3", &t).unwrap().looks[PARTS.find('2').unwrap()].bold);
    }

    #[test]
    fn the_usual_style() {
        let p = table("PivotStyleLight16", true);
        let (light, line) = (tint(0x4472C4, 0.8), Some((Stroke::Thin, tint(0x4472C4, 0.4))));
        // Both rows of headers are filled, with a line only under the last one.
        for c in 0..4 {
            let (a, b) = (p.at(4, c).unwrap(), p.at(5, c).unwrap());
            assert_eq!((a.fill, a.bold, a.borders[3], b.fill, b.borders[3]), (Some(light), true, None, Some(light), line));
        }
        // A group, its items (the first stripe is grey), its subtotal and the total.
        let row = |f: u32| p.at(f, 1).unwrap();
        assert_eq!((row(6).bold, row(6).borders[3]), (true, line));
        assert_eq!((row(7).bold, row(7).fill, row(8).fill), (false, None, Some(tint(0xFFFFFF, -0.15))));
        assert_eq!((row(9).bold, row(9).borders[2]), (true, Some((Stroke::Thin, 0x4472C4))));
        assert_eq!((row(10).bold, row(10).fill, row(10).borders[2]), (true, Some(light), line));
        // The filters: a label and its value in each row, and an empty one before the table.
        assert_eq!((p.at(1, 0).unwrap().fill, p.at(2, 1).unwrap().borders[3], p.at(1, 1).unwrap().borders[3]), (Some(light), line, None));
        for (f, c) in [(0, 0), (3, 0), (1, 2), (1, 3), (11, 0), (6, 4)] {
            assert_eq!(p.at(f, c), None, "{f} {c}");
        }
        let zones: Vec<String> = p.zones().iter().map(Range::a1).collect();
        assert_eq!(zones, ["A5:D11", "A2:B3"]);
    }

    #[test]
    fn without_the_lines_only_the_total_is_known() {
        let p = table("PivotStyleLight16", false);
        assert!((6..10).all(|f| !p.at(f, 1).unwrap().bold) && p.at(10, 1).unwrap().bold && p.at(5, 1).unwrap().bold);
    }

    #[test]
    fn broken_places() {
        let t = |place: &str| format!("<p><location {place}/><rowItems><i r=\"4294967295\"><x/></i></rowItems><pivotTableStyleInfo name=\"PivotStyleDark28\" showColHeaders=\"1\" showColStripes=\"1\"/></p>");
        for place in ["", "firstDataRow=\"4294967295\"", "firstDataRow=\"9\" firstDataCol=\"9\"", "firstDataRow=\"0\" firstDataCol=\"0\" rowPageCount=\"4294967295\" colPageCount=\"4294967295\""] {
            for r in ["A1", "A1:B3", "XFD1048576", "C9:F20"] {
                if let Some(p) = PivotLook::read(&Node::read(t(place).as_bytes()).unwrap(), Range::read(r).unwrap(), &Styles::default()) {
                    assert!((0..30).all(|f| (0..12).all(|c| p.at(f, c).is_some() || !p.range.contains(f, c))));
                    p.zones();
                }
            }
        }
    }

    /// The look follows what is done to the table, and is the same after saving.
    #[test]
    fn one_made_here() {
        let b = crate::blank::template("Data").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let rows = ["Region;Fruit;Sales", "North;Pears;10", "South;Pears;20", "North;Kiwis;5"];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let mut d = Definition::fresh(0, Range::read("A1:C4").unwrap());
        d.rows = vec![0];
        d.filters = vec![1];
        d.values = vec![Data::new(2, Function::Sum)];
        let all = |l: &Workbook| (0..12).map(|f| (0..6).map(|c| l.sheets[0].styled(&l.styles, f, c + 4)).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert!(all(&l).iter().flatten().all(Option::is_none));
        let (_, r) = e.create_pivot(&mut l, &d, Target::Cell(0, 2, 4)).unwrap();
        let made = all(&l);
        let fill = |x: &[Vec<Option<Look>>], f: u32| x[f as usize][0].and_then(|x| x.fill).is_some();
        // The filter, the headers and the total, which are the first row and the last one.
        assert_eq!((0..12).filter(|f| fill(&made, *f)).collect::<Vec<_>>(), [2, r.f0, r.f1]);
        d.rows.push(1);
        d.filters.clear();
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        let changed = all(&l);
        assert_ne!(changed, made);
        let again = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(all(&again), changed);
        e.undo(&mut l, false);
        assert_eq!(all(&l), made);
        e.undo(&mut l, false);
        assert!(all(&l).iter().flatten().all(Option::is_none));
        e.undo(&mut l, true);
        assert_eq!(all(&l), made);
        e.remove_pivot(&mut l, 0, 0).unwrap();
        assert!(all(&l).iter().flatten().all(Option::is_none));
    }
}
