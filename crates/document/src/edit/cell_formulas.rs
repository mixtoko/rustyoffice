//! Formulas in table cells (Word's `=` field): inserted at the cursor and updated on demand.
use super::*;
use crate::table_formula::{evaluate, format_number, parse_instruction, parse_number_in, Grid};
use ooxml::word_fields::{decimal_of, local_picture};

/// Most cells a table may have for its formulas to be worked out.
const MAX_CELLS: usize = 50_000;

/// A table's cells by row and grid column: their text and the number in them.
struct Cells {
    rows: Vec<Vec<Option<f64>>>,
    /// Some text uses a comma for decimals.
    comma: bool,
}
impl Grid for Cells {
    fn value(&self, r: usize, c: usize) -> Option<f64> {
        self.rows.get(r)?.get(c).copied().flatten()
    }
    fn rows(&self) -> usize {
        self.rows.len()
    }
    fn cols(&self, r: usize) -> usize {
        self.rows.get(r).map_or(0, |x| x.len())
    }
}

/// Text of a cell, without field instructions.
fn cell_text(tc: &Elem) -> String {
    let mut s = String::new();
    tc.walk(&mut |y| {
        if y.is("t") && s.len() < 1000 {
            s.push_str(&y.text());
        }
    });
    s
}
/// Grid column where each cell of a row starts, with the cell.
fn row_cells(tr: &Elem) -> Vec<(usize, &Elem)> {
    let mut col = tr.child("trPr").and_then(|p| p.child("gridBefore")).and_then(|g| g.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(64);
    let mut v = vec![];
    for tc in tr.elems().filter(|x| x.is("tc")) {
        v.push((col, tc));
        col += tc.child("tcPr").and_then(|p| p.child("gridSpan")).and_then(|g| g.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 64);
    }
    v
}
/// Whether a table uses the comma for decimals: `12,5` and `1.234,5` say so, and `12.50` that it
/// does not. With neither, as its language does.
fn uses_comma(t: &[Vec<Option<String>>], language: char) -> bool {
    let (mut comma, mut dot) = (false, false);
    for t in t.iter().flatten().flatten() {
        let t = t.trim_end_matches(|c: char| !c.is_ascii_digit());
        if parse_number_in(t, language).is_none() {
            continue;
        }
        let decimals = |sep: char, other: char| t.rfind(sep).is_some_and(|k| (1..=2).contains(&(t.len() - k - 1)) || t.find(other) < Some(k) && t.contains(other));
        comma |= decimals(',', '.');
        dot |= decimals('.', ',');
    }
    comma || !dot && language == ','
}
/// `language` is the decimal separator of the text of the table.
fn grid_of(tbl: &Elem, language: char) -> Cells {
    let mut texts: Vec<Vec<Option<String>>> = vec![];
    let mut n = 0;
    for tr in tbl.elems().filter(|x| x.is("tr")) {
        let mut row = vec![];
        for (col, tc) in row_cells(tr) {
            n += 1;
            if n > MAX_CELLS {
                break;
            }
            let merged = tc.child("tcPr").and_then(|p| p.child("vMerge")).is_some_and(|m| m.attr("val").as_deref() != Some("restart"));
            if row.len() <= col {
                row.resize(col + 1, None);
            }
            if !merged {
                row[col] = Some(cell_text(tc).trim().to_string());
            }
        }
        texts.push(row);
    }
    let comma = uses_comma(&texts, language);
    let decimal = if comma { ',' } else { '.' };
    let rows = texts.iter().map(|r| r.iter().map(|t| parse_number_in(t.as_deref()?, decimal)).collect()).collect();
    Cells { rows, comma }
}

/// Puts new results into the formula fields of a paragraph; `value` gives the text of each
/// formula (instruction without `=`). Whether something changed.
pub(super) fn set_results(e: &mut Editor, p: &mut Elem, value: &mut dyn FnMut(&str) -> Option<String>) -> bool {
    let mut changed = false;
    // Those inside a content control.
    for c in p.elems_mut().filter(|x| x.is("sdt")).filter_map(|x| x.child_mut("sdtContent")) {
        changed |= set_results(e, c, value);
    }
    // Those somebody inserted.
    for c in p.elems_mut().filter(|x| matches!(x.local(), "ins" | "moveTo")) {
        changed |= set_results(e, c, value);
    }
    // Simple fields.
    for f in p.elems_mut().filter(|x| x.is("fldSimple")) {
        let Some(i) = f.attr("instr") else { continue };
        let Some(v) = value(&i) else { continue };
        let mut done = false;
        f.walk_mut(&mut |y| {
            if y.is("t") {
                set_t(y, if done { "" } else { &v });
                done = true;
            }
        });
        if !done {
            let r = e.run(&v, None);
            f.children.push(Child::E(r));
        }
        changed = true;
    }
    // Complex fields whose marks are runs of the paragraph.
    let mut k = 0;
    while k < p.children.len() {
        let mark = |h: &Child, kind: &str| matches!(h, Child::E(r) if r.is("r") && r.child("fldChar").and_then(|c| c.attr("fldCharType")).as_deref() == Some(kind));
        if !mark(&p.children[k], "begin") {
            k += 1;
            continue;
        }
        let begin = k;
        let mut instr = String::new();
        let mut sep = None;
        let mut end = None;
        let mut depth = 0;
        for j in begin + 1..p.children.len() {
            let h = &p.children[j];
            if mark(h, "begin") {
                depth += 1;
            } else if mark(h, "end") {
                if depth == 0 {
                    end = Some(j);
                    break;
                }
                depth -= 1;
            } else if depth == 0 && mark(h, "separate") {
                sep = Some(j);
            } else if let (0, None, Child::E(r)) = (depth, sep, h) {
                r.elems().filter(|x| x.is("instrText")).for_each(|x| instr.push_str(&x.text()));
            }
        }
        let Some(end) = end else { break };
        let Some(v) = value(&instr) else {
            k = end + 1;
            continue;
        };
        changed = true;
        // The look of the old result, or that of the field.
        let look = |k: usize| match &p.children[k] {
            Child::E(r) if r.is("r") => r.child("rPr").cloned(),
            _ => None,
        };
        let rpr = match sep {
            Some(s) if s + 1 < end => look(s + 1),
            _ => look(begin),
        };
        let rpr = rpr.map(|r| e.tree.copy(&r));
        let result = e.run(&v, rpr.as_ref());
        match sep {
            Some(s) => {
                p.children.splice(s + 1..end, [Child::E(result)]);
                k = s + 3;
            }
            None => {
                let sep = e.xml("<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>");
                p.children.splice(end..end, [Child::E(sep), Child::E(result)]);
                k = end + 3;
            }
        }
    }
    changed
}

fn is_formula(instr: &str) -> bool {
    instr.trim_start().starts_with('=')
}
fn has_formula(x: &Elem) -> bool {
    let mut has = false;
    x.walk(&mut |y| has |= (y.is("instrText") && is_formula(&y.text())) || (y.is("fldSimple") && y.attr("instr").is_some_and(|i| is_formula(&i))));
    has
}
/// Changes the instruction of the first formula field of a paragraph.
fn set_instruction(x: &mut Elem, instr: &str) {
    for f in x.elems_mut().filter(|f| f.is("fldSimple")) {
        if f.attr("instr").is_some_and(|i| is_formula(&i)) {
            f.set_attr(&format!("{}:instr", f.prefix()), &format!(" {instr} "));
            return;
        }
    }
    let mut done = false;
    x.walk_mut(&mut |y| {
        if !done && y.is("instrText") && is_formula(&y.text()) {
            y.set_text(&format!(" {instr} "));
            y.set_attr("xml:space", "preserve");
            done = true;
        }
    });
}

impl Editor {
    /// Table, row and cell of a paragraph.
    pub(super) fn around(&self, p: u32) -> Option<(&Elem, &Elem, &Elem)> {
        let r = self.root(p);
        let path = self.path(p)?;
        let k = (2..path.len()).rev().find(|n| r.at_path(&path[..*n]).is_some_and(|x| x.is("tc")))?;
        let tc = r.at_path(&path[..k])?;
        let tr = r.at_path(&path[..k - 1]).filter(|x| x.is("tr"))?;
        let tbl = r.at_path(&path[..k - 2]).filter(|x| x.is("tbl"))?;
        Some((tbl, tr, tc))
    }
    /// Whether a paragraph is in a cell: what hangs from it is placed from there, and not from the
    /// page, whatever the file says.
    pub fn in_cell(&self, p: u32) -> bool {
        self.around(p).is_some()
    }
    /// Table, row and grid column of the cell of a paragraph.
    fn cell_of(&self, p: u32) -> Option<(u32, usize, usize)> {
        let (tbl, tr, tc) = self.around(p)?;
        let row = tbl.elems().filter(|x| x.is("tr")).position(|x| x.id == tr.id)?;
        let col = row_cells(tr).into_iter().find(|c| c.1.id == tc.id)?.0;
        Some((tbl.id, row, col))
    }
    /// The decimal separator of the language of a paragraph.
    pub(super) fn decimal_at(&self, p: u32) -> char {
        let lang = self.paragraph(p).and_then(|x| x.chunks.first().map(|t| t.prop.lang).or(Some(x.end.lang))).unwrap_or(0);
        decimal_of(crate::lang::name(lang).as_deref().unwrap_or_default())
    }

    /// The value a formula gives in the cell at the cursor, as it would be shown.
    pub fn formula_value(&self, at: TextPos, formula: &str, picture: Option<&str>) -> R<String> {
        let (tbl, row, col) = self.cell_of(at.p).ok_or("pon el cursor en una celda de una tabla")?;
        let t = self.root(at.p).find(tbl).ok_or("no se encuentra la tabla")?;
        let g = grid_of(t, self.decimal_at(at.p));
        let v = evaluate(formula, &g, (row, col))?;
        Ok(format_number(v, picture, g.comma))
    }
    /// The total that a cell most likely wants: that of the numbers above it or, without any, that of those to its left.
    pub fn usual_total(&self, at: TextPos) -> &'static str {
        let none = |f: &str| self.formula_value(at, f, None).is_ok_and(|v| v == "0");
        if none("COUNT(ABOVE)") && !none("COUNT(LEFT)") { "=SUM(LEFT)" } else { "=SUM(ABOVE)" }
    }

    /// A formula field at the cursor, which must be in a table cell, with its result.
    pub fn insert_table_formula(&mut self, sel: Selection, formula: &str, picture: Option<&str>) -> R<Selection> {
        let f: String = formula.trim().trim_start_matches('=').chars().filter(|c| !c.is_control() && *c != '"').take(500).collect();
        let pic: Option<String> = picture.map(|p| p.chars().filter(|c| !c.is_control() && *c != '"').take(60).collect()).filter(|p: &String| !p.trim().is_empty());
        let v = self.formula_value(sel.1, &f, pic.as_deref())?;
        let instr = match &pic {
            // Word reads the picture with the separators of the system.
            Some(p) => format!("={} \\# \"{}\"", f.trim(), local_picture(p.trim(), self.decimal_at(sel.1.p))),
            None => format!("={}", f.trim()),
        };
        // A cell that already has a formula gets the new one in its place.
        let (pp, i, mut x) = self.place(sel.1.p)?;
        if has_formula(&x) {
            return self.step(sel, false, |e| {
                let mut first = true;
                set_instruction(&mut x, &instr);
                set_results(e, &mut x, &mut |old: &str| {
                    let ours = first && old.trim_start().starts_with('=');
                    first &= !ours;
                    ours.then(|| v.clone())
                });
                e.set_paragraph(pp, i, x);
                let end = TextPos { p: sel.1.p, i: e.len(sel.1.p) };
                Ok((end, end))
            })
            .map(|s| if self.exists(s.1) { s } else { (TextPos { i: self.len(sel.1.p), ..sel.1 }, TextPos { i: self.len(sel.1.p), ..sel.1 }) });
        }
        self.insert_field_xml(sel, &instr, &v)
    }

    /// Works out again every formula of the tables, in order: a formula may use the result of
    /// one before it. Returns how many there were.
    pub fn update_table_formulas(&mut self, sel: Selection) -> R<(Selection, usize)> {
        self.work_out_formulas(sel).map(|(s, n, _)| (s, n))
    }
    /// The same, and how many gave something else.
    pub(super) fn work_out_formulas(&mut self, sel: Selection) -> R<(Selection, usize, usize)> {
        // Paragraphs with a formula field and their cell, by table.
        let mut jobs: Vec<(u32, Vec<(u32, usize, usize)>)> = vec![];
        // Where each table is in `jobs`, and which one each row is: both are counted only once.
        let (mut tables, mut rows) = (HashMap::new(), HashMap::new());
        // All of them are read in one go: each one is not looked for.
        let mut having = HashSet::new();
        for root in std::iter::once(&self.tree.root).chain(self.others.iter().map(|o| &o.tree.root)) {
            root.walk(&mut |x| {
                if x.is("p") && has_formula(x) {
                    having.insert(x.id);
                }
            });
        }
        for p in self.ids.iter().copied().filter(|p| having.contains(p)) {
            let Some((tbl, tr, tc)) = self.around(p) else { continue };
            let k = *tables.entry(tbl.id).or_insert_with(|| {
                rows.extend(tbl.elems().filter(|x| x.is("tr")).enumerate().map(|(i, x)| (x.id, i)));
                jobs.push((tbl.id, vec![]));
                jobs.len() - 1
            });
            let col = row_cells(tr).into_iter().find(|c| c.1.id == tc.id).map(|c| c.0);
            if let (Some(row), Some(col)) = (rows.get(&tr.id), col) {
                jobs[k].1.push((p, *row, col));
            }
        }
        if jobs.is_empty() {
            return Ok((sel, 0, 0));
        }
        let (mut count, mut changed) = (0, 0);
        let r = self.step(sel, false, |e| {
            for (tbl, paragraphs) in jobs {
                // Read once: a table may have a formula in each of its rows.
                let Some((first, ..)) = paragraphs.first().copied() else { continue };
                let Some(t) = e.around(first).map(|x| x.0).filter(|t| t.id == tbl) else { continue };
                let mut g = grid_of(t, e.decimal_at(first));
                let comma = g.comma;
                for (p, row, col) in paragraphs {
                    let (pp, i, mut x) = e.place(p)?;
                    let mut value = |instr: &str| {
                        let (f, pic) = parse_instruction(instr)?;
                        let v = evaluate(&f, &g, (row, col)).ok()?;
                        count += 1;
                        Some(format_number(v, pic.as_deref(), comma))
                    };
                    let old = cell_text(&x);
                    if set_results(e, &mut x, &mut value) && cell_text(&x) != old {
                        changed += 1;
                        e.set_paragraph(pp, i, x);
                        // The next formulas see this result.
                        let now = e.around(p).map(|x| cell_text(x.2));
                        if let Some(x) = g.rows.get_mut(row).and_then(|r| r.get_mut(col)) {
                            *x = now.and_then(|t| parse_number_in(t.trim(), if comma { ',' } else { '.' }));
                        }
                    }
                }
            }
            Ok(sel)
        })?;
        Ok((r, count, changed))
    }
}
