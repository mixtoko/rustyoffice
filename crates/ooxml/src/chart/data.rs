//! The data of a chart as a table, and the workbook that carries it where there are no sheets.
use super::*;
use crate::format;
use crate::tree::escape;
use crate::Package;

pub const MAX_ROWS: usize = 20_000;
/// Bytes of the names of the categories, that every series has. Beyond them only the first one does.
const MAX_NAMES: usize = 32 << 20;
/// Name of the sheet of a new workbook.
pub const SHEET: &str = "Sheet1";
pub const BOOK_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    #[default]
    Blank,
    Number(f64),
    Text(String),
}
impl Value {
    fn number(&self) -> Option<f64> {
        if let Value::Number(v) = self { Some(*v).filter(|v| v.is_finite()) } else { None }
    }
    /// As the text of a category or a name.
    fn text(&self) -> String {
        match self {
            Value::Blank => String::new(),
            Value::Number(v) => format::general(*v, 11),
            Value::Text(t) => t.clone(),
        }
    }
}

/// What a column holds; the numbers are those of the series.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    Categories,
    /// What goes over the categories, from 0, the closest one: the farthest is the first column.
    Level(usize),
    /// Horizontal numbers from that series on, until another column of them.
    Across(usize),
    Values(usize),
    Sizes(usize),
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Table {
    pub columns: Vec<Column>,
    /// The first one, with the names.
    pub rows: Vec<Vec<Value>>,
}

fn text_or_number(s: &str) -> Value {
    if s.is_empty() { Value::Blank } else { Value::Text(s.into()) }
}

/// What the table of a chart takes with its copies: its cells, that are as many in each column as in the longest one,
/// and one more for every 32 bytes of the names, that all the series get.
pub fn size(g: &Chart) -> u64 {
    let series = g.series().count() as u64;
    let rows = g.series().map(|s| s.values.len().max(s.categories.len())).max().unwrap_or(0).min(MAX_ROWS) as u64 + 1;
    let named = g.series().find(|s| s.categories.iter().any(|c| !c.is_empty()));
    let columns = 2 * series + 1 + named.map_or(0, |s| s.levels.len() as u64);
    let letters: usize = named.map_or(0, |s| s.levels.iter().chain([&s.categories]).flatten().map(String::len).sum());
    rows * columns + letters as u64 * series / 32
}
/// The table of a chart: the categories and then a column for each series.
pub fn table(g: &Chart) -> Table {
    let xy = g.groups.iter().any(|q| q.kind.is_xy());
    let all: Vec<(&Series, Kind)> = g.groups.iter().flat_map(|q| q.series.iter().map(|s| (s, q.kind))).collect();
    let n = all.iter().map(|(s, _)| s.values.len().max(s.categories.len())).max().unwrap_or(0).min(MAX_ROWS);
    let mut t = Table { columns: vec![], rows: vec![vec![]; n + 1] };
    let mut add = |c: Column, head: Value, f: &dyn Fn(usize) -> Value| {
        t.columns.push(c);
        for (i, r) in t.rows.iter_mut().enumerate() {
            r.push(if i == 0 { head.clone() } else { f(i - 1) });
        }
    };
    let number = |v: Option<f64>| v.map_or(Value::Blank, Value::Number);
    if !xy {
        let s = all.iter().map(|x| x.0).find(|s| s.categories.iter().any(|c| !c.is_empty()));
        for k in (0..s.map_or(0, |s| s.levels.len())).rev() {
            add(Column::Level(k), Value::Blank, &|i| s.and_then(|s| s.levels[k].get(i)).map_or(Value::Blank, |c| text_or_number(c)));
        }
        add(Column::Categories, Value::Blank, &|i| s.and_then(|s| s.categories.get(i)).map_or(Value::Blank, |c| text_or_number(c)));
    }
    let mut last: Option<Vec<f64>> = None;
    for (k, (s, kind)) in all.iter().enumerate() {
        if xy {
            let xs: Vec<f64> = (0..s.values.len()).map(|i| s.xs.get(i).copied().unwrap_or(i as f64 + 1.)).collect();
            if last.as_ref().is_none_or(|l| *l != xs) {
                add(Column::Across(k), Value::Text("X".into()), &|i| number(xs.get(i).copied()));
                last = Some(xs);
            }
        }
        add(Column::Values(k), text_or_number(&s.name), &|i| number(s.values.get(i).copied().flatten()));
        if *kind == Kind::Bubbles {
            add(Column::Sizes(k), Value::Text("Size".into()), &|i| number(s.values.get(i).copied().flatten().map(|_| s.sizes.get(i).copied().unwrap_or(1.))));
        }
    }
    t
}

pub(super) fn letters(mut c: usize) -> String {
    let mut s = vec![];
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Gives the chart the data of the table, read from the cells of `sheet` from A1 on.
/// Series whose column is gone are removed and columns without a series make new ones.
pub fn apply(g: &mut Chart, t: &Table, sheet: &str) {
    let sheet = if sheet == SHEET { sheet.to_string() } else { format!("'{}'", sheet.replace('\'', "''")) };
    let n = t.rows.len().saturating_sub(1).min(MAX_ROWS);
    let cell = |r: usize, c: usize| t.rows.get(r).and_then(|v| v.get(c)).unwrap_or(&Value::Blank);
    let range = |c: usize| {
        let l = letters(c);
        Some(if n > 1 { format!("{sheet}!${l}$2:${l}${}", n + 1) } else { format!("{sheet}!${l}$2") })
    };
    let find = |c: Column| t.columns.iter().position(|x| *x == c);
    let categories = find(Column::Categories);
    let levels: Vec<usize> = (0..).map_while(|k| find(Column::Level(k))).collect();
    // Series of the table, in order, some of them new.
    let wanted: Vec<usize> = t.columns.iter().filter_map(|c| if let Column::Values(k) = c { Some(*k) } else { None }).take(MAX_SERIES).collect();
    let had = g.series().count();
    let mut k = 0;
    for q in &mut g.groups {
        q.series.retain(|_| {
            k += 1;
            wanted.contains(&(k - 1))
        });
    }
    if g.groups.is_empty() {
        g.groups.push(Group::default());
    }
    let last = g.groups.len() - 1;
    let model = g.groups[last].series.last().map(|s| Series { labels: s.labels.clone(), line: s.line, width: s.width, dashed: s.dashed, smooth: s.smooth, marker: s.marker.map(|m| Marker { color: None, ..m }), explosion: s.explosion, ..Default::default() });
    for _ in wanted.iter().filter(|k| **k >= had) {
        g.groups[last].series.push(model.clone().unwrap_or(Series { line: true, ..Default::default() }));
    }
    let mut across: Option<usize> = None;
    let mut names_left = MAX_NAMES;
    let mut kinds = g.groups.iter_mut().flat_map(|q| {
        let k = q.kind;
        q.series.iter_mut().map(move |s| (k, s))
    });
    for k in wanted {
        let Some((kind, s)) = kinds.next() else { break };
        let Some(c) = find(Column::Values(k)) else { continue };
        across = find(Column::Across(k)).or(across);
        s.name = cell(0, c).text();
        s.refs = [Some(format!("{sheet}!${}$1", letters(c))), None, range(c)];
        s.values = (1..=n).map(|r| cell(r, c).number()).collect();
        let was = std::mem::take(&mut s.categories);
        if kind.is_xy() {
            let x = across.or(categories);
            s.xs = (1..=n).map(|r| x.and_then(|x| cell(r, x).number()).unwrap_or(r as f64)).collect();
            s.refs[1] = x.and_then(range);
        } else {
            let x = categories.or(across);
            let names = |c: usize| (1..=n).map(|r| cell(r, c).text()).collect::<Vec<_>>();
            (s.categories, s.levels) = if names_left > 0 { (x.map(names).unwrap_or_default(), levels.iter().map(|c| names(*c)).collect()) } else { Default::default() };
            let long: usize = s.levels.iter().chain([&s.categories]).flatten().map(|t| t.len() + 24).sum();
            names_left = names_left.saturating_sub(long);
            s.refs[1] = x.and_then(range);
            if let (Some(first), Some(c)) = (levels.last(), categories) {
                s.refs[1] = Some(format!("{sheet}!${}$2:${}${}", letters(*first), letters(c), n + 1));
            }
            s.xs.clear();
            // Those that were typed again are only texts.
            if s.categories != was {
                s.dates.clear();
            }
        }
        let size = find(Column::Sizes(k)).filter(|_| kind == Kind::Bubbles);
        s.sizes = size.map(|x| (1..=n).map(|r| cell(r, x).number().unwrap_or(0.)).collect()).unwrap_or_default();
        s.size_ref = size.and_then(range);
        s.point_colors.retain(|p| p.0 < n);
        s.point_explosion.retain(|p| p.0 < n);
        s.point_labels.retain(|p| p.0 < n);
        Some(&mut s.label_cells).filter(|v| !v.is_empty()).into_iter().for_each(|v| v.resize(n, String::new()));
    }
}

/// Rows by columns: the categories become the series.
pub fn transposed(t: &Table) -> Option<Table> {
    if t.columns.iter().any(|c| !matches!(c, Column::Categories | Column::Values(_))) || t.rows.len() < 2 || t.rows.len() - 1 > MAX_SERIES {
        return None;
    }
    let wide = t.rows.iter().map(Vec::len).max().unwrap_or(0);
    let rows: Vec<Vec<Value>> = (0..wide).map(|c| t.rows.iter().map(|r| r.get(c).cloned().unwrap_or_default()).collect()).collect();
    let columns = (0..t.rows.len()).map(|i| if i == 0 { Column::Categories } else { Column::Values(i - 1) }).collect();
    Some(Table { columns, rows })
}

/// A workbook with those rows from A1 on.
pub fn book(rows: &[Vec<Value>]) -> Result<Vec<u8>, crate::Error> {
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const T: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    let mut s = format!("{X}<worksheet xmlns=\"{M}\"><sheetData>");
    for (f, r) in rows.iter().enumerate() {
        s += &format!("<row r=\"{}\">", f + 1);
        for (c, v) in r.iter().enumerate() {
            let at = format!("{}{}", letters(c), f + 1);
            match v {
                Value::Number(v) if v.is_finite() => s += &format!("<c r=\"{at}\"><v>{v}</v></c>"),
                Value::Text(t) => s += &format!("<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escape(t)),
                _ => {}
            }
        }
        s += "</row>";
    }
    s += "</sheetData></worksheet>";
    let over = |p: &str, t: &str| format!("<Override PartName=\"/{p}\" ContentType=\"{T}.{t}+xml\"/>");
    let rels = |v: &[(&str, &str)]| -> String {
        let v: String = v.iter().enumerate().map(|(i, (k, t))| format!("<Relationship Id=\"rId{}\" Type=\"{R}/{k}\" Target=\"{t}\"/>", i + 1)).collect();
        format!("{X}<Relationships xmlns=\"{P}\">{v}</Relationships>")
    };
    // With a style of its own Excel does not complain about the cells.
    let styles = format!("{X}<styleSheet xmlns=\"{M}\"><fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs></styleSheet>");
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{}{}{}</Types>", over("xl/workbook.xml", "sheet.main"), over("xl/worksheets/sheet1.xml", "worksheet"), over("xl/styles.xml", "styles"))),
        ("_rels/.rels", &rels(&[("officeDocument", "xl/workbook.xml")])),
        ("xl/workbook.xml", &format!("{X}<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"{SHEET}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", &rels(&[("worksheet", "worksheets/sheet1.xml"), ("styles", "styles.xml")])),
        ("xl/worksheets/sheet1.xml", &s),
        ("xl/styles.xml", &styles),
    ])
    .write()
}
