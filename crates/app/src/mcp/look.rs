//! What is said of a document: its parts, with the names that they are asked for by. All of it is cut
//! somewhere, and then it says how to go on.
use super::json::{object, Json};
use document::{Block, Document, Drawing, Paragraph, RevisionKind, RunContent};
use render::Fonts;
use spreadsheet::{Kind, Range, Sheet, Workbook};
use std::path::Path;

/// Of each list of what a document has.
const MOST: usize = 200;
/// Letters of a title, a header or what is around a match.
const SHORT: usize = 200;
/// Letters of one paragraph or cell.
const LONG: usize = 50_000;
/// Boxes inside boxes.
const DEEPEST: usize = 8;

enum What {
    Text(Box<document::edit::Editor>),
    Cells(Box<Workbook>),
    Slides(Box<presentation::edit::Editor>),
}
pub struct Doc {
    what: What,
    warnings: Vec<String>,
    fonts: Fonts,
}

/// Messages of the program, in English.
pub fn messages(v: &[String]) -> Json {
    v.iter().take(MOST).map(|w| Json::from(crate::lang::sentence(w))).collect::<Vec<_>>().into()
}
fn cut(s: &str, most: usize) -> String {
    match s.char_indices().nth(most) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}
/// An object without what is not worth saying.
fn brief(v: Json) -> Json {
    match v {
        Json::Object(v) => Json::Object(v.into_iter().filter(|(_, x)| !matches!(x, Json::Null | Json::Bool(false)) && !matches!(x, Json::List(v) if v.is_empty())).collect()),
        v => v,
    }
}
fn number(args: &Json, k: &str, default: usize) -> usize {
    args.get(k).int().map_or(default, |n| n.max(0) as usize)
}

/// What a page or a Markdown would lose if it were changed where it is: it is written again whole. `None` if all
/// of it comes back.
pub fn rewriting(p: &Path) -> Option<Vec<String>> {
    use document::plain::{from_document, to_docx, Format};
    let f = crate::formats::plain(p).filter(|f| matches!(f, Format::Html | Format::Markdown))?;
    let b = std::fs::read(p).ok()?;
    let again = || -> Option<(Vec<u8>, Vec<String>)> {
        let (x, mut lost) = to_docx(&b, f).ok()?;
        let d = document::Document::from_package(&mut ooxml::Package::from_bytes(x).ok()?).ok()?;
        let (new, more) = from_document(&d, f, Some(&b).filter(|_| f == Format::Html).map(|b| &b[..]), "");
        lost.extend(more);
        Some((new, lost))
    };
    let (new, lost) = again().unwrap_or_default();
    // The marks may be others for the same thing; the letters and the numbers, no.
    let words = |b: &[u8]| document::plain::decode(b).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let mut v: Vec<String> = lost.iter().map(|m| crate::lang::message(m).into_owned()).collect();
    if v.is_empty() && words(&b) != words(&new) {
        v.push(if f == Format::Html { "its own styles, classes, scripts and comments" } else { "marks that this program writes in another way or leaves out, such as references to links or cells without a column" }.into());
    }
    (!v.is_empty()).then_some(v)
}

/// If a workbook has formulas that go out it is said each time: what is written in a cell that they read goes with them.
pub fn going_out(l: &Workbook) -> Option<(String, Json)> {
    let n = spreadsheet::outward::count(l);
    (n > 0).then(|| ("formulas_that_reach_outside".into(), object! {"count": n, "warning": "This workbook already had formulas that use the network, other workbooks or other programs. What is written in the cells that they read can go out when the user opens it. Tell the user before changing them."}))
}
/// The texts of a CSV that a spreadsheet would take for formulas: how many, and the cells of the first ones.
pub fn like_formulas(p: &Path) -> Option<Json> {
    use spreadsheet::{csv, outward, Range};
    let tabs = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tsv") || e.eq_ignore_ascii_case("tab"));
    if !tabs && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv")) {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    let (o, _) = csv::detect(&b);
    let v = csv::fields(&csv::decode_with(&b, o.code), &o, spreadsheet::MAX_ROWS as usize);
    let all: Vec<(u32, u32)> = v.iter().zip(0..).flat_map(|(r, f)| r.iter().zip(0..).filter(|(t, _)| outward::like_formula(t)).map(move |(_, c)| (f, c))).collect();
    let cells: Vec<Json> = all.iter().take(10).map(|(f, c)| Json::from(Range::single(*f, *c).a1().as_str())).collect();
    (!all.is_empty()).then(|| object! {"count": all.len(), "first_cells": cells, "warning": "A spreadsheet that opens this file would take these texts for formulas. Tell the user."})
}

impl Doc {
    pub fn going_out(&self) -> Option<(String, Json)> {
        match &self.what {
            What::Cells(l) => going_out(l),
            _ => None,
        }
    }
    pub fn open(p: &Path) -> Result<Doc, String> {
        let e = |e: ooxml::Error| e.to_string();
        let done = |what, warnings| Ok(Doc { what, warnings, fonts: Fonts::default() });
        if p.extension().is_some_and(|e| ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
            return Err("This is a picture, not a document: view shows it.".into());
        }
        if crate::ui::class(p) == crate::ui::Class::Csv {
            let l = spreadsheet::csv::open(p).map_err(e)?;
            let w = l.warnings.clone();
            return done(What::Cells(Box::new(l)), w);
        }
        let (mut q, mut w) = crate::formats::package(p)?;
        if q.exists("xl/workbook.xml") {
            let l = Workbook::from_package(&mut q, &mut |_| {}).map_err(e)?;
            w.extend(l.warnings.iter().cloned());
            return done(What::Cells(Box::new(l)), w);
        }
        if q.exists("word/document.xml") {
            let mut d = document::edit::Editor::from_package(q)?;
            w.extend(d.doc.warnings.iter().cloned());
            d.doc.field_data.path = Some(crate::mcp::shown(p).to_string_lossy().into());
            return done(What::Text(Box::new(d)), w);
        }
        if q.exists("ppt/presentation.xml") {
            return done(What::Slides(Box::new(presentation::edit::Editor::from_package(q)?)), w);
        }
        Err("The file is damaged, or it is not a document.".into())
    }

    pub fn inspect(&mut self) -> Json {
        let warnings = messages(&self.warnings);
        let f = &mut self.fonts;
        let mut v = match &mut self.what {
            What::Text(e) => inspect_text(&e.doc, f),
            What::Cells(l) => inspect_cells(l),
            What::Slides(e) => {
                let n = e.num();
                let slides: Vec<Json> = (0..n.min(1000)).map(|i| brief(object! {"slide": i + 1, "title": Some(e.title(i)).filter(|t| !t.is_empty()), "hidden": e.hidden(i)})).collect();
                let size = e.draw(0, f).ok().map(|(p, _)| vec![Json::from(p.width as f64), Json::from(p.height as f64)]);
                object! {"kind": "slides", "slides": n, "size_in_points": size, "layouts": e.layouts().into_iter().take(MOST).map(Json::from).collect::<Vec<_>>(), "each": slides}
            }
        };
        if let (Json::Object(v), false) = (&mut v, self.warnings.is_empty()) {
            v.push(("warnings".into(), warnings));
        }
        v
    }

    pub fn text(&self, args: &Json) -> Result<Json, String> {
        let What::Text(e) = &self.what else { return Err(self.other("read_text")) };
        let d = &e.doc;
        let blocks: Vec<&Block> = d.sections.iter().flat_map(|s| &s.blocks).collect();
        let (from, row, mut left) = (number(args, "from", 1), number(args, "row", 1), number(args, "max_chars", 20_000) as i64);
        if from > blocks.len() && from > 1 {
            return Err(format!("The document has {} blocks.", blocks.len()));
        }
        let (mut v, mut next, mut seen) = (vec![], None, Seen::default());
        for (i, b) in blocks.iter().enumerate().skip(from.max(1) - 1) {
            // At least one, however long it is, or nobody would get past it.
            if left <= 0 {
                next = Some((i + 1, 1));
                break;
            }
            match b {
                Block::Paragraph(p) => {
                    let mut x = paragraph(p, d, &mut seen);
                    left -= x.text().len() as i64;
                    if let Json::Object(o) = &mut x {
                        o.insert(0, ("block".into(), Json::from(i + 1)));
                    }
                    v.push(x);
                }
                Block::Table(t) => {
                    let first = if i + 1 == from { row.max(1) } else { 1 };
                    if first > t.rows.len() && first > 1 {
                        return Err(format!("The table has {} rows.", t.rows.len()));
                    }
                    let mut rows = vec![];
                    for (k, r) in t.rows.iter().enumerate().skip(first - 1) {
                        if left <= 0 {
                            next = Some((i + 1, k + 1));
                            break;
                        }
                        let x = Json::from(r.cells.iter().map(|c| cell(&c.blocks, c.columns, d, &mut seen)).collect::<Vec<_>>());
                        left -= x.text().len() as i64;
                        rows.push(x);
                    }
                    v.push(object! {"block": i + 1, "table": rows, "first_row": first, "rows": t.rows.len()});
                    if next.is_some() {
                        break;
                    }
                }
            }
        }
        let comments: Vec<Json> = seen.comments.iter().filter_map(|i| Some((i, d.comments.get(*i)?))).take(MOST).map(|(i, c)| brief(object! {"comment": *i + 1, "author": c.author.as_str(), "text": cut(&c.text, 2000), "answers": c.parent.map(|p| p + 1), "resolved": c.resolved})).collect();
        let mut inner = Seen::default();
        let notes: Vec<Json> = seen.notes.iter().filter_map(|i| d.notes.get(*i)).take(MOST).map(|n| object! {"note": n.mark.as_str(), "text": cut(&words(&n.blocks, d, &mut inner, 0), 4000)}).collect();
        Ok(brief(object! {"blocks_in_all": blocks.len(), "blocks": v, "notes": notes, "comments": comments, "next": next.map(|(a, r)| object!{"from": a, "row": r})}))
    }

    pub fn cells(&self, args: &Json) -> Result<Json, String> {
        let What::Cells(l) = &self.what else { return Err(self.other("read_cells")) };
        let i = sheet(l, args.get("sheet").str())?;
        let h = &l.sheets[i];
        let all = Range { f0: 0, c0: 0, f1: h.used.0.max(1) - 1, c1: h.used.1.max(1) - 1 };
        let r = match args.get("range").str() {
            Some(s) => range(s)?,
            None => all,
        };
        let most = number(args, "max_cells", 1000);
        let (mut v, mut next, mut row, mut long) = (vec![], None, r.f0, 0);
        for (f, c) in h.in_range(r) {
            // A row is given whole.
            if f != row && (v.len() >= most || long > 200_000) {
                next = Some(Range { f0: f, ..r }.a1());
                break;
            }
            row = f;
            let formula = if c.formula { h.formula(f, c.col.into()) } else { None };
            if c.kind == Kind::Blank && formula.is_none() {
                continue;
            }
            let x = one_cell(l, h, (f, c), formula);
            long += x.text().len();
            v.push(x);
        }
        let merged: Vec<Json> = h.merged.iter().filter(|m| m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0).take(MOST).map(|m| m.a1().into()).collect();
        // Those of what has been read: the others come with their cells.
        let end = next.as_ref().map_or(r.f1, |_| row);
        let seen = h.comments.iter().filter(|x| (r.f0..=end).contains(&x.0 .0) && (r.c0..=r.c1).contains(&x.0 .1));
        let comments: Vec<Json> = seen.take(MOST).map(|((f, c), t)| object! {"cell": Range::single(*f, *c).a1(), "text": cut(t, 2000)}).collect();
        Ok(brief(object! {"sheet": h.name.as_str(), "range": r.a1(), "in_use": all.a1(), "cells": v, "merged": merged, "comments": comments, "next_range": next, "not_read_whole": h.truncated}))
    }

    pub fn slides(&mut self, args: &Json) -> Result<Json, String> {
        let wrong = self.other("read_slides");
        let f = &mut self.fonts;
        let What::Slides(e) = &mut self.what else { return Err(wrong) };
        let (n, from, count) = (e.num(), number(args, "from", 1).max(1), number(args, "count", 20));
        if from > n {
            return Err(format!("There are {n} slides."));
        }
        let (mut v, mut long) = (vec![], 0);
        for i in from - 1..n.min(from - 1 + count) {
            if long > 100_000 {
                break;
            }
            let x = slide(e, i, f);
            long += x.text().len();
            v.push(x);
        }
        let next = from + v.len();
        Ok(brief(object! {"slides_in_all": n, "slides": v, "next": Some(next).filter(|x| *x <= n)}))
    }

    pub fn search(&mut self, args: &Json) -> Result<Json, String> {
        let on = |k: &str| args.get(k).bool().unwrap_or(false);
        let o = search::Options { caps: on("match_case"), word: on("whole_word"), regex: on("regex"), ..Default::default() };
        let p = search::Pattern::new(args.get("text").str().unwrap_or_default(), o).map_err(|_| "The regular expression is not valid.")?;
        let most = number(args, "limit", 50);
        let mut v = vec![];
        let mut find = |text: &str, at: &dyn Fn() -> Json| {
            for (a, b) in p.find_matches_up_to(text, most + 1 - v.len().min(most)) {
                if let Json::Object(mut o) = at() {
                    o.push(("around".into(), around(text, a, b).into()));
                    v.push(brief(Json::Object(o)));
                }
            }
            v.len() <= most
        };
        match &mut self.what {
            What::Text(e) => {
                let d = &e.doc;
                let mut seen = Seen::default();
                'all: for (i, b) in d.sections.iter().flat_map(|s| &s.blocks).enumerate() {
                    let mut all = vec![];
                    document::paragraphs(std::slice::from_ref(b), &mut |p| all.push(p));
                    for p in all {
                        if !find(&said(p, d, &mut seen, 0), &|| object! {"block": i + 1, "id": id(p)}) {
                            break 'all;
                        }
                    }
                }
            }
            What::Cells(l) => {
                'sheets: for h in &l.sheets {
                    for (f, c) in l.find_pattern(h, &p, &Default::default()) {
                        if !find(&l.visible(h, f, c), &|| object! {"sheet": h.name.as_str(), "cell": Range::single(f, c).a1()}) {
                            break 'sheets;
                        }
                    }
                }
            }
            What::Slides(e) => {
                'slides: for i in 0..e.num() {
                    let Ok((_, s)) = e.draw(i, &mut self.fonts) else { continue };
                    for x in &s {
                        for b in x.text.iter().map(|t| t.body).chain(x.cells.iter().map(|c| c.text.body)) {
                            for l in e.lines_of(i, b).unwrap_or_default() {
                                if !find(&clean(&l), &|| object! {"slide": i + 1, "id": x.id}) {
                                    break 'slides;
                                }
                            }
                        }
                    }
                    if !find(&e.notes(i), &|| object! {"slide": i + 1, "in": "notes"}) {
                        break 'slides;
                    }
                }
            }
        }
        let more = v.len() > most;
        v.truncate(most);
        Ok(object! {"matches": v, "there_are_more": more})
    }

    /// Asked for something that is for another kind of document.
    fn other(&self, asked: &str) -> String {
        let (what, tool) = match &self.what {
            What::Text(_) => ("a text document", "read_text"),
            What::Cells(_) => ("a workbook", "read_cells"),
            What::Slides(_) => ("a presentation, a drawing or a PDF", "read_slides"),
        };
        format!("This is {what}: use {tool} instead of {asked}.")
    }
}

/// The sheet asked for, or the first one that is seen.
pub fn sheet(l: &Workbook, name: Option<&str>) -> Result<usize, String> {
    match name {
        Some(n) => l.sheets.iter().position(|h| h.name == n).or_else(|| l.sheet_index(n)).ok_or_else(|| {
            let v: Vec<String> = l.sheets.iter().take(50).map(|h| format!("\"{}\"", cut(&h.name, 40))).collect();
            format!("There is no sheet with that name. The sheets are: {}.", v.join(", "))
        }),
        None => l.sheets.iter().position(|h| !h.hidden).ok_or_else(|| "The workbook has no visible sheets.".into()),
    }
}
pub fn range(s: &str) -> Result<Range, String> {
    let r = Some(s.trim()).filter(|s| !s.contains('!')).and_then(Range::read);
    r.filter(|r| r.f1 < spreadsheet::MAX_ROWS && r.c1 < spreadsheet::MAX_COLS).ok_or_else(|| "The range must be like A1:F40, without the name of the sheet.".into())
}
fn one_cell(l: &Workbook, h: &Sheet, (f, c): (u32, &spreadsheet::Cell), formula: Option<String>) -> Json {
    let col = c.col.into();
    let shown = l.visible(h, f, col);
    let format = l.styles.format(c.style);
    let value = match c.kind {
        Kind::Num => l.number(c).map_or(Json::Null, Json::from),
        Kind::Bool => Json::Bool(shown == "TRUE"),
        Kind::SharedStr | Kind::Inline => cut(l.raw(h, c), LONG).into(),
        Kind::Error | Kind::Blank => Json::Null,
    };
    let same = match &value {
        Json::Str(s) => *s == shown,
        Json::Bool(_) => true,
        v => v.text() == shown,
    };
    let v = object! {
        "cell": Range::single(f, col).a1(),
        "value": value,
        "text": Some(cut(shown.trim(), LONG)).filter(|s| !same && !s.is_empty()),
        "formula": formula.map(|x| format!("={}", cut(&x, LONG))),
        "format": Some(format.local_code()).filter(|x| c.kind == Kind::Num && !format.is_general() && !x.is_empty()),
    };
    // A value that is false is still a value.
    match v {
        Json::Object(v) => Json::Object(v.into_iter().filter(|x| !x.1.is_null()).collect()),
        v => v,
    }
}

fn inspect_cells(l: &Workbook) -> Json {
    let sheets: Vec<Json> = l
        .sheets
        .iter()
        .take(1000)
        .map(|h| {
            let tables: Vec<Json> = h.tables.iter().take(MOST).map(|t| object! {"name": t.name.as_str(), "range": t.range.a1()}).collect();
            let charts = h.objects.iter().filter(|o| matches!(o.content, spreadsheet::Content::Chart(_))).count();
            let used = (h.used.0 > 0 && h.used.1 > 0).then(|| Range { f0: 0, c0: 0, f1: h.used.0 - 1, c1: h.used.1 - 1 }.a1());
            brief(object! {"name": h.name.as_str(), "in_use": used, "cells": h.num_cells(), "hidden": h.hidden, "protected": h.protected, "tables": tables, "charts": Some(charts).filter(|n| *n > 0), "comments": Some(h.comments.len()).filter(|n| *n > 0), "not_read_whole": h.truncated})
        })
        .collect();
    let names: Vec<Json> = l.names.iter().take(MOST).map(|n| brief(object! {"name": n.name.as_str(), "refers_to": cut(&n.formula, SHORT), "only_in": n.sheet.and_then(|i| l.sheets.get(i)).map(|h| h.name.as_str())})).collect();
    brief(object! {"kind": "workbook", "sheets": sheets, "names": names, "reads_other_workbooks": l.books.list.iter().any(|b| b.is_file)})
}

/// Comments and notes that have been met, in order.
#[derive(Default)]
struct Seen {
    comments: Vec<usize>,
    notes: Vec<usize>,
}
fn once(v: &mut Vec<usize>, i: usize) {
    if !v.contains(&i) && v.len() < 1000 {
        v.push(i);
    }
}
fn id(p: &Paragraph) -> Json {
    Some(p.id).filter(|i| *i > 0).map(|i| format!("p{i}")).into()
}
/// What a program keeps for itself inside a text.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}
/// The text of a paragraph, with the names of what is no text.
fn said(p: &Paragraph, d: &Document, seen: &mut Seen, depth: usize) -> String {
    let mut s = String::new();
    for t in &p.chunks {
        for i in t.prop.comment.iter().flat_map(|c| c.split(' ')).filter_map(|c| c.parse().ok()) {
            once(&mut seen.comments, i);
        }
        if t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted) {
            continue;
        }
        match &t.content {
            RunContent::Text(x) => s.push_str(x),
            RunContent::Tab => s.push('\t'),
            RunContent::LineBreak => s.push('\n'),
            RunContent::PageBreak => s.push_str("[page break]"),
            RunContent::ColumnBreak => s.push_str("[column break]"),
            RunContent::PageNum => s.push_str("[page number]"),
            RunContent::PageCount => s.push_str("[page count]"),
            RunContent::Note(i) => {
                once(&mut seen.notes, *i);
                s.push_str(&format!("[note {}]", d.notes.get(*i).map_or("", |n| &n.mark)));
            }
            RunContent::Equation(e) => s.push_str(&format!("[equation: {}]", e.text())),
            RunContent::Field(f) => s.push_str(&f.value(&d.field_data, "en-US")),
            RunContent::Object(o) => {
                let mut inner = vec![];
                o.drawing.paragraphs(&mut |p| inner.push(p));
                let texts: Vec<String> = if depth < DEEPEST { inner.into_iter().map(|p| said(p, d, seen, depth + 1)).filter(|s| !s.trim().is_empty()).collect() } else { vec![] };
                let what = match &o.drawing {
                    Drawing::Image { .. } | Drawing::Washout(_) => "image",
                    Drawing::Placed(x, ..) if matches!(**x, Drawing::Image { .. }) => "image",
                    Drawing::Chart(_) => "chart",
                    _ if !texts.is_empty() => "text box",
                    _ => "drawing",
                };
                let about: Vec<String> = Some(o.alt.clone()).filter(|a| !a.trim().is_empty()).into_iter().chain(texts).collect();
                s.push_str(&if about.is_empty() { format!("[{what}]") } else { format!("[{what}: {}]", about.join("\n")) });
            }
            RunContent::Gone(_) => {}
        }
        if s.len() > LONG * 4 {
            break;
        }
    }
    clean(&s)
}
fn tracked(p: &Paragraph) -> bool {
    p.mark_revision.is_some() || p.chunks.iter().any(|t| t.prop.change.is_some())
}
fn paragraph(p: &Paragraph, d: &Document, seen: &mut Seen) -> Json {
    let before = seen.comments.len();
    let s = said(p, d, seen, 0);
    let comments: Vec<Json> = seen.comments[before..].iter().map(|i| Json::from(i + 1)).collect();
    brief(object! {
        "id": id(p),
        "style": Some(p.prop.style.as_str()).filter(|s| !s.is_empty()),
        "level": p.prop.outline.map(|n| n as usize + 1),
        "marker": p.list_mark().map(|m| m.text.trim()),
        "text": cut(&s, LONG),
        "tracked_changes": tracked(p),
        "comments": comments,
    })
}
/// The whole text of some blocks.
fn words(b: &[Block], d: &Document, seen: &mut Seen, depth: usize) -> String {
    let mut all = vec![];
    document::paragraphs(b, &mut |p| all.push(p));
    all.into_iter().map(|p| said(p, d, seen, depth)).filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n")
}
/// A cell of a table: its text and the id of its first paragraph.
fn cell(b: &[Block], columns: usize, d: &Document, seen: &mut Seen) -> Json {
    let p = b.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(id(p)) } else { None });
    brief(object! {"id": p.unwrap_or(Json::Null), "text": cut(&words(b, d, seen, 0), LONG), "columns": Some(columns).filter(|n| *n > 1)})
}

fn inspect_text(d: &Document, f: &mut Fonts) -> Json {
    let blocks: Vec<&Block> = d.sections.iter().flat_map(|s| &s.blocks).collect();
    let mut seen = Seen::default();
    let (mut headings, mut styles, mut tables, mut changes) = (vec![], std::collections::BTreeMap::<&str, usize>::new(), vec![], d.has_changes);
    for (i, b) in blocks.iter().enumerate() {
        match b {
            Block::Paragraph(p) => {
                *styles.entry(&p.prop.style).or_default() += 1;
                changes |= tracked(p);
                if let (Some(n), true) = (p.prop.outline, headings.len() < MOST) {
                    let s = said(p, d, &mut seen, 0);
                    if !s.trim().is_empty() {
                        headings.push(object! {"block": i + 1, "id": id(p), "level": n as usize + 1, "text": cut(s.trim(), SHORT)});
                    }
                }
            }
            Block::Table(t) if tables.len() < MOST => tables.push(object! {"block": i + 1, "rows": t.rows.len(), "columns": t.grid.len()}),
            Block::Table(_) => {}
        }
    }
    let mut stories = |v: fn(&document::Section) -> &[document::Story; 3]| {
        let mut o: Vec<Json> = vec![];
        for s in d.sections.iter().take(MOST).flat_map(|s| v(s).iter().flatten()) {
            let t = Json::from(cut(&words(s, d, &mut seen, 0), SHORT));
            if t != Json::from("") && !o.contains(&t) && o.len() < 20 {
                o.push(t);
            }
        }
        o
    };
    let (headers, footers) = (stories(|s| &s.headers), stories(|s| &s.footers));
    let styles: Vec<Json> = styles.into_iter().filter(|s| !s.0.is_empty()).take(MOST).map(|(s, n)| object! {"style": s, "paragraphs": n}).collect();
    let pages = layout::layout(d, f).len();
    let some = |n: usize| Some(n).filter(|n| *n > 0);
    brief(object! {"kind": "text", "pages": pages, "blocks": blocks.len(), "headings": headings, "styles": styles, "tables": tables, "comments": some(d.comments.len()), "notes": some(d.notes.len()), "tracked_changes": changes, "headers": headers, "footers": footers})
}

fn slide(e: &mut presentation::edit::Editor, i: usize, f: &mut Fonts) -> Json {
    let lines = |e: &mut presentation::edit::Editor, body: u32| -> Vec<String> { e.lines_of(i, body).unwrap_or_default().iter().map(|l| cut(&clean(l), LONG)).collect() };
    let (main, mut v) = (e.main_shape(i), vec![]);
    for s in e.draw(i, f).map_or(vec![], |x| x.1).into_iter().take(500) {
        let label = e.shape_label(i, s.id);
        let mut text = s.text.as_ref().map_or(vec![], |t| lines(e, t.body));
        if let (Some(t), true) = (&s.text, main == Some(s.id)) {
            // As they are written: two spaces are a level.
            for (l, n) in text.iter_mut().zip(e.levels_of(i, t.body)) {
                l.insert_str(0, &"  ".repeat(n.into()));
            }
        }
        let mut rows: Vec<Vec<Json>> = vec![];
        for c in &s.cells {
            rows.resize_with(rows.len().max(c.row + 1), Vec::new);
            let t = lines(e, c.text.body).join("\n");
            rows[c.row].push(t.into());
        }
        // A name that is only what it says is not worth saying twice.
        let plain = if rows.is_empty() { text.join("\n") } else { rows.iter().flatten().filter_map(|c| c.str()).collect::<Vec<_>>().join("\n") };
        let text: Vec<Json> = if text.iter().all(|t| t.is_empty()) { vec![] } else { text.into_iter().map(Json::from).collect() };
        v.push(brief(object! {
            "id": s.id,
            "name": label.as_ref().map(|l| cut(&l.0, SHORT)).filter(|l| !l.is_empty()),
            "alt": label.map(|l| cut(&l.1, 1000)).filter(|l| !l.is_empty() && *l != plain),
            "placeholder": s.placeholder,
            "box": s.bbox.iter().map(|x| Json::from((*x as f64 * 10.).round() / 10.)).collect::<Vec<_>>(),
            "text": text,
            "table": rows.into_iter().map(Json::from).collect::<Vec<_>>(),
        }));
    }
    let title = e.title(i);
    let comments: Vec<Json> = e.comments(i).iter().take(MOST).map(|c| object! {"author": cut(&c.author, SHORT), "text": cut(&c.text, 2000)}).collect();
    brief(object! {"slide": i + 1, "title": Some(title).filter(|t| !t.is_empty()), "hidden": e.hidden(i), "shapes": v, "notes": Some(cut(&e.notes(i), LONG)).filter(|n| !n.trim().is_empty()), "comments": comments})
}

/// A match with some letters on each side.
fn around(s: &str, a: usize, b: usize) -> String {
    const SIDE: usize = 60;
    let from = s[..a].char_indices().rev().nth(SIDE - 1).map_or(0, |x| x.0);
    let to = s[b..].char_indices().nth(SIDE).map_or(s.len(), |x| b + x.0);
    let t = cut(&s[from..to], 4 * SIDE + SHORT);
    format!("{}{t}{}", if from > 0 { "…" } else { "" }, if to < s.len() { "…" } else { "" })
}
