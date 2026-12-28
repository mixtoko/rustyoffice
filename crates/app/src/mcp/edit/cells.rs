//! The orders for a workbook. Everything is typed as in a cell, in English.
use super::*;
use ooxml::chart::Chart;
use spreadsheet::edit::Axis2;
use spreadsheet::filter::{Comparison, Condition, Criterion};
use spreadsheet::styles::{HAlign, VAlign};
use spreadsheet::tables::{Function, Total};
use spreadsheet::sheet_extras::Clear;
use spreadsheet::{outward, Content, Kind, Range, Restyle, TableSettings as Settings, Workbook, MAX_COLS, MAX_ROWS};

pub const OTHERS: &str = "Formulas that read other workbooks are not written: those are not opened here. Read them and write the values.";
pub const COPIED: &str = "There would be more formulas that reach outside the document (WEBSERVICE, DDE and the like), and those are not written.";
/// Cells written in a call.
const MOST: usize = 100_000;
/// Results and errors that are said, and letters of each.
const TOLD: usize = 200;
const LETTERS: usize = 200;
/// Cells whose format is changed at once, when it is not whole columns.
const STYLED: u64 = 2_000_000;

fn range(a: &Json) -> R<Range> {
    look::range(a.get("range").str().unwrap_or_default())
}
fn cell(a: &Json) -> R<(u32, u32)> {
    let r = look::range(a.get("cell").str().unwrap_or_default()).map_err(|_| "cell must be like B2.")?;
    if (r.f0, r.c0) == (r.f1, r.c1) { Ok((r.f0, r.c0)) } else { Err("cell must be only one cell, like B2.".into()) }
}
fn column(s: &str) -> R<u32> {
    let good = (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic());
    let r = good.then(|| look::range(&format!("{s}1")).ok()).flatten();
    r.map(|r| r.c0).ok_or_else(|| "A column must be like C.".into())
}
fn columns(s: &str) -> R<(u32, u32)> {
    let (a, b) = s.split_once(':').unwrap_or((s, s));
    let (a, b) = (column(a.trim())?, column(b.trim())?);
    Ok((a.min(b), a.max(b)))
}
/// A text of figures that would not be the same as a number: postcodes and codes with zeros in front, and
/// those of cards and accounts.
fn is_code(t: &str) -> bool {
    t.len() > 1 && t.bytes().all(|b| b.is_ascii_digit()) && (t.starts_with('0') || t.len() > 15)
}
/// What is written in some cells, with those codes as the texts that they are. A cell with a format of its own
/// already says what it takes, and a CSV keeps what is written.
fn as_texts(l: &Workbook, i: usize, v: &mut [(u32, u32, String)]) {
    for (f, c, t) in v.iter_mut().filter(|x| is_code(&x.2)) {
        if l.styles.format(l.sheets[i].style(*f, *c)).is_general() {
            t.insert(0, '\'');
        }
    }
}
/// Whether a format of numbers is one that Excel opens: with one that is not, it says that the file is damaged.
fn is_format(s: &str) -> bool {
    let (mut c, mut parts) = (s.chars(), 1);
    while let Some(x) = c.next() {
        let whole = match x {
            '"' => c.any(|x| x == '"'),
            '\\' | '_' | '*' => c.next().is_some(),
            '[' => c.any(|x| x == ']'),
            ']' => false,
            _ => true,
        };
        parts += usize::from(x == ';');
        if !whole {
            return false;
        }
    }
    parts <= 4 && s.chars().count() <= 255 && !s.trim().is_empty() && !ooxml::format::Format::parse(s).unknown
}
fn typed(x: &Json) -> String {
    match x {
        Json::Null => String::new(),
        Json::Str(s) => s.clone(),
        Json::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        x => x.text(),
    }
}
/// What the table of numbers of `rows` takes from a cell on.
fn values(at: (u32, u32), rows: &[&[Json]]) -> R<Vec<(u32, u32, String)>> {
    let n: usize = rows.iter().map(|r| r.len()).sum();
    if n > MOST {
        return Err(format!("At most {MOST} cells at once."));
    }
    let wide = rows.iter().map(|r| r.len()).max().unwrap_or(0) as u32;
    if at.0 as u64 + rows.len() as u64 > MAX_ROWS as u64 || at.1 as u64 + wide as u64 > MAX_COLS as u64 {
        return Err("They do not fit in the sheet from that cell.".into());
    }
    Ok(rows.iter().zip(at.0..).flat_map(|(r, f)| r.iter().zip(at.1..).map(move |(x, c)| (f, c, typed(x)))).collect())
}
/// Here nothing goes out, but the document will be opened by other programs: a formula that takes what is in the
/// cells somewhere else, or runs something, is not what somebody expects of a tool that only edits. It is looked at
/// once it is written, as the file will have it.
fn goes_out(name: &str) -> String {
    match name {
        "INDIRECT" => "A formula with INDIRECT to another workbook is not written: it reaches outside the document. Read that one and write the values.".into(),
        n => format!("Formulas with {n} are not written: they reach outside the document."),
    }
}
/// Whether a formula, as it is now in the workbook, may stay there.
fn may_stay(l: &Workbook, f: &str) -> R<()> {
    if let Some(n) = outward::reaches(l, f) {
        return Err(goes_out(n));
    }
    match outward::unknown(l, f) {
        Some((n, Some(is))) => Err(format!("There is no function called {}: here it is {is}. Write the names of functions in English.", short(&n))),
        Some((n, None)) => Err(format!("There is no function called {}, nor a name defined in this workbook.", short(&n))),
        None => Ok(()),
    }
}
/// How many formulas go out, to know that there are no more of them.
pub fn outward(l: &Workbook) -> usize {
    outward::count(l)
}
/// The texts that somebody could take for formulas in a CSV, which does not say what is what.
pub fn raw(l: &Workbook) -> BTreeMap<String, usize> {
    let mut v = BTreeMap::new();
    for h in &l.sheets {
        for (f, x) in h.in_range(Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 }) {
            if x.kind != Kind::Num {
                let t = l.visible(h, f, x.col.into());
                if outward::like_formula(&t) {
                    *v.entry(t).or_default() += 1;
                }
            }
        }
    }
    v
}
/// Nothing like a formula that was not there before goes to a CSV.
pub fn no_more_raw(l: &Workbook, before: &BTreeMap<String, usize>) -> R<()> {
    match raw(l).into_iter().find(|(t, n)| before.get(t).is_none_or(|b| n > b)) {
        Some((t, _)) => Err(format!("The text \"{}\" cannot go in a CSV or TSV: it has no way to say that it is text, and the program that opens it could take it, or a piece of it, for a formula. Write it in another way there, or leave the result in an XLSX or ODS.", short(&t))),
        None => Ok(()),
    }
}
/// Other workbooks that the formulas read.
pub fn others(l: &Workbook) -> usize {
    l.books.list.len()
}

pub fn one(o: &mut Open, name: &str, a: &Json, written: &mut BTreeSet<(String, u32, u32)>) -> R<Json> {
    let picture = if name == "insert_image" { Some(o.picture(a.get("image").str().unwrap_or_default())?) } else { None };
    if name == "size_columns" && a.get("width").is_null() {
        let i = look::sheet(o.workbook()?.1, a.get("sheet").str())?;
        let (c0, c1) = columns(a.get("columns").str().unwrap_or_default())?;
        return o.fit_columns(i, c0, c1).map(|()| Json::Null);
    }
    let (e, l) = o.workbook()?;
    let i = look::sheet(l, a.get("sheet").str())?;
    let text = |k: &str| a.get(k).str().unwrap_or_default();
    let count = a.get("count").int().unwrap_or(1);
    // Rows and positions are said from 1.
    let at = a.get("at").int().unwrap_or(1).max(1) as u32 - 1;
    match name {
        "set_cells" => {
            let mut v = values(cell(a)?, &grid(a, "rows"))?;
            if !e.is_csv() {
                as_texts(l, i, &mut v);
            }
            let sheet = l.sheets[i].name.clone();
            let cells: Vec<(u32, u32)> = v.iter().map(|x| (x.0, x.1)).collect();
            e.write(l, i, v)?;
            let h = &l.sheets[i];
            for (f, c) in cells {
                let Some(t) = h.formula(f, c) else { continue };
                may_stay(l, &t)?;
                written.insert((sheet.clone(), f, c));
            }
        }
        "clear_cells" => {
            let v = [range(a)?];
            if a.get("formats").bool() == Some(true) { e.clear_all(l, i, &v)? } else { e.clear(l, i, &v, Clear { notes: false, formats: false, ..Clear::ALL })? }
        }
        "fill" => {
            let r = range(a)?;
            let right = text("direction") == "right";
            let from = if right { Range { c1: r.c0, ..r } } else { Range { f1: r.f0, ..r } };
            if from == r {
                return Err("The range needs more than the cells that are copied.".into());
            }
            if r.cells() > MOST as u64 {
                return Err(format!("At most {MOST} cells at once."));
            }
            e.fill_in(l, i, from, r)?;
        }
        "format_cells" => {
            let r = range(a)?;
            let v = look_of(a)?;
            let borders = a.get("borders").str().unwrap_or_default();
            if v.is_empty() && borders.is_empty() {
                return Err("Say which format: number_format, bold, italic, underline, size, font, color, fill, align, vertical, wrap or borders.".into());
            }
            if r.cells() > STYLED && r.f1 - r.f0 + 1 < MAX_ROWS {
                return Err("The range is too large.".into());
            }
            e.style(l, i, r, &|f, c| {
                let mut v = v.clone();
                let sides = [c == r.c0, c == r.c1, f == r.f0, f == r.f1];
                match borders {
                    "all" => v.push(Restyle::Borders([Some(true); 4])),
                    "none" => v.push(Restyle::Borders([Some(false); 4])),
                    "outline" => v.push(Restyle::Borders(sides.map(|s| s.then_some(true)))),
                    _ => {}
                }
                v
            })?;
        }
        "size_columns" => {
            let (c0, c1) = columns(text("columns"))?;
            let w = a.get("width").num().unwrap_or(8.43) as f32;
            // Of characters to pixels, as Excel does with its usual letter.
            e.width(l, i, c0, c1, if w < 1. { (w * 12.).round() } else { (w * 7. + 5.).round() })?;
        }
        "merge_cells" => e.merge(l, i, range(a)?)?,
        "unmerge_cells" => {
            if e.unmerge(l, i, &[range(a)?])? == 0 {
                return Err("There are no merged cells there.".into());
            }
        }
        "sort" => {
            let r = range(a)?;
            let keys = a.get("by").list().unwrap_or_default().iter().map(|k| Ok((column(k.get("column").str().unwrap_or_default())?, k.get("descending").bool().unwrap_or(false)))).collect::<R<Vec<_>>>()?;
            if keys.iter().any(|k| k.0 < r.c0 || k.0 > r.c1) {
                return Err("One of the columns is not in the range.".into());
            }
            e.sort_by(l, i, r, &keys, a.get("header").bool().unwrap_or(true))?;
        }
        "filter" => {
            let (r, c) = (range(a)?, column(text("column"))?);
            if l.sheets[i].tables.iter().any(|t| t.range.f0 <= r.f1 && t.range.f1 >= r.f0 && t.range.c0 <= r.c1 && t.range.c1 >= r.c0) {
                return Err("That range is in a table, and the filter of a table cannot be changed here. Sort it, or filter a list that is not a table.".into());
            }
            let given = |k: &str| !a.get(k).is_null();
            let k = match (given("values"), given("condition") && given("value")) {
                (true, false) => Criterion::Values(a.get("values").list().unwrap_or_default().iter().filter_map(|x| x.str()).map(str::to_lowercase).collect()),
                (false, true) => {
                    let op = match text("condition") {
                        "not_equals" => Comparison::NotEquals,
                        "greater" => Comparison::Greater,
                        "greater_or_equal" => Comparison::GreaterOrEqual,
                        "less" => Comparison::LessThan,
                        "less_or_equal" => Comparison::LessOrEqual,
                        _ => Comparison::Equals,
                    };
                    Criterion::Conditions { y: true, list: vec![Condition { op, value: typed(a.get("value")) }] }
                }
                _ => return Err("Give values, or condition with value.".into()),
            };
            e.filter_by(l, i, c, Some(k), Some(r))?;
        }
        "clear_filter" => e.filter_values(l, i, None)?,
        "create_table" => {
            let r = range(a)?;
            let made = e.create_table(l, i, r, a.get("header").bool().unwrap_or(true), Some("TableStyleMedium2"))?;
            let k = l.sheets[i].tables.iter().position(|t| t.name == made).ok_or("There is no table.")?;
            let t = &l.sheets[i].tables[k];
            let (mut s, last) = (Settings::of(t), t.columns.len().saturating_sub(1));
            if given_name(a) {
                s.name = text("name").into();
            }
            s.totals = a.get("total").bool().unwrap_or(false);
            let total = s.totals.then_some((last, Total::Function(Function::Sum)));
            e.change_table(l, i, k, &s, total, None)?;
            let t = &l.sheets[i].tables[k];
            return Ok(object! {"table": t.name.as_str(), "range": t.range.a1()});
        }
        "insert_chart" => {
            let k = e.insert_chart(l, i, range(a)?, chart::kind(a))?;
            let Some(Content::Chart(g)) = l.sheets[i].objects.get(k).map(|o| &o.content) else { return Err("There is no chart.".into()) };
            let mut g = Chart::clone(g);
            chart::dress(&mut g, a.get("title").str());
            e.set_chart(l, i, k, &g)?;
        }
        "insert_rows" => e.insert(l, i, Axis2::Rows, at, count)?,
        "delete_rows" => e.insert(l, i, Axis2::Rows, at, -count)?,
        "insert_columns" => e.insert(l, i, Axis2::Columns, column(text("column"))?, count)?,
        "delete_columns" => e.insert(l, i, Axis2::Columns, column(text("column"))?, -count)?,
        "add_sheet" => {
            let k = e.add_sheet(l, l.sheets.len().saturating_sub(1))?;
            e.rename(l, k, text("name"))?;
        }
        "rename_sheet" => e.rename(l, i, text("name"))?,
        "copy_sheet" => {
            let (k, _) = e.copy_sheet(l, i)?;
            if given_name(a) {
                e.rename(l, k, text("name"))?;
            }
            return Ok(object! {"sheet": l.sheets[k].name.as_str()});
        }
        "move_sheet" => e.move_sheet(l, i, (at as usize).min(l.sheets.len().saturating_sub(1)))?,
        "delete_sheet" => e.remove_sheet(l, i)?,
        "freeze" => {
            let (f, c) = cell(a)?;
            e.freeze(l, i, f, c)?;
        }
        "define_name" => {
            e.define_name(l, None, text("name"), None, text("refers_to").trim_start_matches('='))?;
            l.names.iter().filter(|n| n.name.eq_ignore_ascii_case(text("name").trim())).try_for_each(|n| may_stay(l, &n.formula))?;
        }
        "add_comment" => {
            let at = cell(a)?;
            // There is only one in each, and it may be of somebody else.
            if l.sheets[i].comments.contains_key(&at) || l.sheets[i].threads.contains_key(&at) {
                return Err("That cell already has a comment, and it would be lost: read_cells says what it has. Put yours in another cell.".into());
            }
            e.set_comment(l, i, at, Some(text("text").into()))?;
        }
        "insert_image" => {
            let p = picture.ok_or("There is no picture.")?;
            let k = e.insert_picture(l, i, cell(a)?, p.bytes, p.svg, p.ext, p.size)?;
            if let Some(t) = a.get("description").str() {
                e.set_description(l, i, k, t)?;
            }
        }
        _ => return Err("There is no such action.".into()),
    }
    Ok(Json::Null)
}
fn given_name(a: &Json) -> bool {
    a.get("name").str().is_some_and(|n| !n.trim().is_empty())
}
fn look_of(a: &Json) -> R<Vec<Restyle>> {
    let on = |k: &str| a.get(k).bool();
    let mut v = vec![];
    if a.get("number_format").str().is_some_and(|f| !is_format(f)) {
        return Err("number_format is not one that Excel understands. Write it as there, in US English: 0.00, #,##0.00 \"EUR\", 0%, yyyy-mm-dd, General.".into());
    }
    v.extend(a.get("number_format").str().map(|f| Restyle::Format(f.into())));
    v.extend(on("bold").map(Restyle::Bold));
    v.extend(on("italic").map(Restyle::Italic));
    v.extend(on("underline").map(Restyle::Underline));
    v.extend(a.get("size").num().map(|n| Restyle::Size(n as f32)));
    v.extend(a.get("font").str().map(|f| Restyle::Font(f.into())));
    v.extend(color(a, "color")?.map(Restyle::Color));
    v.extend(color(a, "fill")?.map(Restyle::Fill));
    v.extend(a.get("align").str().map(|x| {
        Restyle::HAlign(match x {
            "left" => HAlign::Left,
            "center" => HAlign::Center,
            "right" => HAlign::Right,
            _ => HAlign::General,
        })
    }));
    v.extend(a.get("vertical").str().map(|x| {
        Restyle::VAlign(match x {
            "top" => VAlign::Top,
            "middle" => VAlign::Center,
            _ => VAlign::Bottom,
        })
    }));
    v.extend(on("wrap").map(Restyle::Fit));
    Ok(v)
}

fn cut(s: String) -> String {
    match s.char_indices().nth(LETTERS) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s,
    }
}
/// What the formulas that have been written give, and all the errors that there are.
pub fn after(o: &mut Open, written: &BTreeSet<(String, u32, u32)>) -> R<Vec<(String, Json)>> {
    let (_, l) = o.workbook()?;
    let mut v = vec![];
    for (s, f, c) in written.iter().take(TOLD) {
        let Some(h) = l.sheets.iter().find(|h| h.name == *s) else { continue };
        if let Some((_, x)) = h.in_range(Range::single(*f, *c)).next() {
            v.push(object! {"sheet": s.as_str(), "cell": Range::single(*f, *c).a1(), "shows": cut(l.visible(h, *f, x.col.into()))});
        }
    }
    let mut wrong = vec![];
    'all: for h in &l.sheets {
        for (f, x) in h.in_range(Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 }) {
            if x.kind == Kind::Error {
                if wrong.len() >= TOLD {
                    break 'all;
                }
                wrong.push(object! {"sheet": h.name.as_str(), "cell": Range::single(f, x.col.into()).a1(), "shows": cut(l.visible(h, f, x.col.into()))});
            }
        }
    }
    let mut o = vec![("formulas".to_string(), Json::from(v))];
    if written.len() > TOLD {
        o.push(("more_formulas".into(), "Only the first ones are here: read the others with read_cells.".into()));
    }
    o.push(("cells_with_errors".into(), wrong.into()));
    Ok(o)
}

/// Fills in a new workbook.
pub fn from_csv(o: &mut Open, text: &str) -> R<()> {
    let (how, _) = spreadsheet::csv::detect(text.as_bytes());
    let rows = spreadsheet::csv::fields(text, &how, MAX_ROWS as usize);
    let v: Vec<(u32, u32, String)> = rows.into_iter().zip(0..).flat_map(|(r, f)| r.into_iter().zip(0..).map(move |(t, c)| (f, c, t))).filter(|x| !x.2.is_empty()).collect();
    if v.len() > MOST {
        return Err(format!("At most {MOST} cells at once."));
    }
    let (e, l) = o.workbook()?;
    let mut v = v;
    as_texts(l, 0, &mut v);
    e.write(l, 0, v)?;
    l.sheets.iter().flat_map(|h| h.in_range(Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 }).filter_map(|(f, x)| h.formula(f, x.col.into()))).try_for_each(|t| may_stay(l, &t))?;
    if others(l) > 0 { Err(OTHERS.into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_that_excel_opens() {
        for f in ["0.00", "#,##0.00 \"EUR\"", "0%", "yyyy-mm-dd", "General", "[Red]-0;0;\"none\";@", "[$-409]d mmm", "0\\x", "_-* #,##0_-"] {
            assert!(is_format(f), "{f}");
        }
        for f in ["", " ", "0,00 \"", "[Red", "0]", "0\\", "0_", "0;0;0;@;0", "[nothing]0"] {
            assert!(!is_format(f), "{f}");
        }
    }

    #[test]
    fn codes_are_not_numbers() {
        assert_eq!(["007", "08001", "1234567890123456", "0", "0.5", "12", "123456789012345", "", "01/02"].map(is_code), [true, true, true, false, false, false, false, false, false]);
    }

    #[test]
    fn columns_by_their_letters() {
        assert_eq!((columns("C"), columns("d:B"), columns("1").is_err(), columns("ABCD").is_err()), (Ok((2, 2)), Ok((1, 3)), true, true));
    }
}
