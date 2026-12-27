//! Cells of a table: rows and columns also with merged cells, merging and splitting, style,
//! borders, fill and margins. The table is taken apart into its cells, changed and put back.
use ooxml::light_sort::LightSort as _;
use super::more::{empty_cell, num, table_mut};
use super::*;
use crate::HashMap;
use ooxml::table_styles;

const TCPR_ORDER: &[&str] = &["lnL", "lnR", "lnT", "lnB", "lnTlToBr", "lnBlToTr", "cell3D", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "headers", "extLst"];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const FLAGS: [&str; 6] = ["firstRow", "lastRow", "bandRow", "firstCol", "lastCol", "bandCol"];
/// Largest table that can be made by adding or splitting.
const MAX_ROWS: usize = 1000;
const MAX_COLS: usize = 200;

/// Cells of a table from one corner to the other, both included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellRange {
    pub row: usize,
    pub col: usize,
    pub last_row: usize,
    pub last_col: usize,
}
impl CellRange {
    pub fn new(a: (usize, usize), b: (usize, usize)) -> CellRange {
        CellRange { row: a.0.min(b.0), col: a.1.min(b.1), last_row: a.0.max(b.0), last_col: a.1.max(b.1) }
    }
    pub fn holds(&self, r: usize, c: usize) -> bool {
        (self.row..=self.last_row).contains(&r) && (self.col..=self.last_col).contains(&c)
    }
}
/// Line of a border: width in points, colour and kind (of `DASHES`); no line if there is none.
pub type Border = Option<(f32, u32, u8)>;
/// What to change of some cells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CellChange {
    /// Colour, or no fill.
    pub fill: Option<Option<u32>>,
    /// Around the range: left, right, top and bottom.
    pub outside: [Option<Border>; 4],
    /// Between its rows and between its columns.
    pub inside: [Option<Border>; 2],
    /// Left, top, right and bottom, in points.
    pub margins: [Option<f32>; 4],
    /// 0 top, 1 middle, 2 bottom.
    pub anchor: Option<u8>,
}
/// Style of a table and the parts of it that stand out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableLook {
    pub style: String,
    /// First row, last row, banded rows, first column, last column, banded columns.
    pub flags: [bool; 6],
}

/// A cell that is seen, with the room it takes.
struct Cell {
    r: usize,
    c: usize,
    rs: usize,
    cs: usize,
    e: Elem,
}
struct Grid {
    /// `a:gridCol` and `a:tr` without its cells.
    cols: Vec<Elem>,
    rows: Vec<Elem>,
    cells: Vec<Cell>,
}
fn flag(e: &Elem, k: &str) -> bool {
    matches!(e.attr(k).as_deref(), Some("1" | "true"))
}
fn span(e: &Elem, k: &str) -> usize {
    e.attr(k).and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 10_000)
}
impl Grid {
    fn read(tbl: &Elem) -> R<Grid> {
        let cols: Vec<Elem> = tbl.child("tblGrid").into_iter().flat_map(|g| g.elems()).filter(|c| c.is("gridCol")).cloned().collect();
        let trs: Vec<&Elem> = tbl.elems().filter(|e| e.is("tr")).collect();
        if cols.is_empty() || trs.is_empty() {
            return Err("esta tabla no tiene celdas".into());
        }
        let (nr, nc) = (trs.len(), cols.len());
        let mut cells = vec![];
        let mut rows = vec![];
        for (r, tr) in trs.into_iter().enumerate() {
            let mut row = tr.clone();
            row.children.retain(|h| !matches!(h, Child::E(e) if e.is("tc")));
            rows.push(row);
            for (c, tc) in tr.elems().filter(|e| e.is("tc")).take(nc).enumerate() {
                if !flag(tc, "hMerge") && !flag(tc, "vMerge") {
                    cells.push(Cell { r, c, rs: span(tc, "rowSpan").min(nr - r), cs: span(tc, "gridSpan").min(nc - c), e: tc.clone() });
                }
            }
        }
        Ok(Grid { cols, rows, cells })
    }
    fn write(self, a: &mut Tree, tbl: &mut Elem) {
        let (nr, nc) = (self.rows.len(), self.cols.len());
        let mut at: Vec<Vec<Option<Elem>>> = (0..nr).map(|_| (0..nc).map(|_| None).collect()).collect();
        let model = self.cells.first().map(|c| c.e.clone());
        for Cell { r, c, rs, cs, mut e } in self.cells {
            let (rs, cs) = (rs.min(nr - r), cs.min(nc - c));
            for k in ["rowSpan", "gridSpan", "hMerge", "vMerge"] {
                e.remove_attr(k);
            }
            let cover = (rs * cs > 1).then(|| empty_cell(a, &e));
            if rs > 1 {
                e.set_attr("rowSpan", &rs.to_string());
            }
            if cs > 1 {
                e.set_attr("gridSpan", &cs.to_string());
            }
            at[r][c] = Some(e);
            let Some(cover) = cover else { continue };
            for i in 0..rs {
                for j in 0..cs {
                    if (i, j) == (0, 0) {
                        continue;
                    }
                    let mut x = a.copy(&cover);
                    // The first of each hidden row or column repeats how far it goes.
                    if j == 0 && cs > 1 {
                        x.set_attr("gridSpan", &cs.to_string());
                    }
                    if i == 0 && rs > 1 {
                        x.set_attr("rowSpan", &rs.to_string());
                    }
                    if j > 0 {
                        x.set_attr("hMerge", "1");
                    }
                    if i > 0 {
                        x.set_attr("vMerge", "1");
                    }
                    at[r + i][c + j] = Some(x);
                }
            }
        }
        if let Some(g) = tbl.child_mut("tblGrid") {
            let k = g.children.iter().position(|h| matches!(h, Child::E(e) if e.is("gridCol"))).unwrap_or(0);
            g.children.retain(|h| !matches!(h, Child::E(e) if e.is("gridCol")));
            g.children.splice(k..k, self.cols.into_iter().map(Child::E));
        }
        let k = tbl.children.iter().position(|h| matches!(h, Child::E(e) if e.is("tr"))).unwrap_or(tbl.children.len());
        tbl.children.retain(|h| !matches!(h, Child::E(e) if e.is("tr")));
        let mut rows = vec![];
        for (mut row, cells) in self.rows.into_iter().zip(at) {
            let v: Vec<Child> = cells
                .into_iter()
                .filter_map(|c| {
                    // A damaged table may lack cells.
                    c.or_else(|| model.as_ref().map(|m| {
                        let mut e = empty_cell(a, m);
                        ["rowSpan", "gridSpan", "hMerge", "vMerge"].iter().for_each(|k| e.remove_attr(k));
                        e
                    }))
                })
                .map(Child::E)
                .collect();
            row.children.splice(0..0, v);
            rows.push(Child::E(row));
        }
        tbl.children.splice(k..k, rows);
    }
    fn count(&self, rows: bool) -> usize {
        if rows { self.rows.len() } else { self.cols.len() }
    }
    /// Another row (or column) at `k`, made like number `like`. Cells that go across it grow.
    fn add(&mut self, a: &mut Tree, rows: bool, k: usize, like: usize) {
        let line = a.copy(if rows { &self.rows[like] } else { &self.cols[like] });
        if rows { self.rows.insert(k, line) } else { self.cols.insert(k, line) }
        let mut new = vec![];
        for x in &mut self.cells {
            let (at, n) = if rows { (&mut x.r, &mut x.rs) } else { (&mut x.c, &mut x.cs) };
            let across = *at < k && k < *at + *n;
            let is_model = *at <= like && like < *at + *n;
            if *at >= k {
                *at += 1;
            } else if across {
                *n += 1;
            }
            if is_model && !across {
                let e = empty_cell(a, &x.e);
                new.push(if rows { Cell { r: k, c: x.c, rs: 1, cs: x.cs, e } } else { Cell { r: x.r, c: k, rs: x.rs, cs: 1, e } });
            }
        }
        self.cells.extend(new);
    }
    fn remove(&mut self, rows: bool, k: usize) {
        if rows { self.rows.remove(k) } else { self.cols.remove(k) };
        self.cells.retain_mut(|x| {
            let (at, n) = if rows { (&mut x.r, &mut x.rs) } else { (&mut x.c, &mut x.cs) };
            if *at <= k && k < *at + *n {
                *n -= 1;
            } else if *at > k {
                *at -= 1;
            }
            *n > 0
        });
    }
    /// The range, grown until no cell sticks out of it.
    fn whole(&self, mut g: CellRange) -> CellRange {
        (g.last_row, g.last_col) = (g.last_row.min(self.rows.len() - 1), g.last_col.min(self.cols.len() - 1));
        (g.row, g.col) = (g.row.min(g.last_row), g.col.min(g.last_col));
        loop {
            let was = g;
            for x in &self.cells {
                let (r1, c1) = (x.r + x.rs - 1, x.c + x.cs - 1);
                if x.r <= g.last_row && r1 >= g.row && x.c <= g.last_col && c1 >= g.col {
                    g = CellRange { row: g.row.min(x.r), col: g.col.min(x.c), last_row: g.last_row.max(r1), last_col: g.last_col.max(c1) };
                }
            }
            if g == was {
                return g;
            }
        }
    }
    /// Joins the cells of a range that has no cell sticking out; the texts go one after another.
    fn merge(&mut self, g: CellRange) {
        let mut v: Vec<Cell> = vec![];
        self.cells.retain_mut(|x| {
            let inside = g.holds(x.r, x.c);
            if inside {
                v.push(Cell { r: x.r, c: x.c, rs: x.rs, cs: x.cs, e: x.e.clone() });
            }
            !inside
        });
        v.light_sort_by_key(|x| (x.r, x.c));
        let mut v = v.into_iter();
        let Some(mut first) = v.next() else { return };
        for x in v {
            let mut s = String::new();
            text_of(&x.e, &mut s);
            let Some(t) = x.e.child("txBody").filter(|_| !s.trim().is_empty()) else { continue };
            let mut mine = String::new();
            text_of(&first.e, &mut mine);
            if let Some(d) = first.e.child_mut("txBody") {
                if mine.trim().is_empty() {
                    d.children.retain(|h| !matches!(h, Child::E(p) if p.is("p")));
                }
                d.children.extend(t.children.iter().filter(|h| matches!(h, Child::E(p) if p.is("p"))).cloned());
            }
        }
        (first.r, first.c) = (g.row, g.col);
        (first.rs, first.cs) = (g.last_row - g.row + 1, g.last_col - g.col + 1);
        self.cells.push(first);
    }
    /// The cell that covers a place, in as many pieces as places it takes.
    fn unmerge(&mut self, a: &mut Tree, r: usize, c: usize) -> Option<CellRange> {
        let k = self.cells.iter().position(|x| x.r <= r && r < x.r + x.rs && x.c <= c && c < x.c + x.cs)?;
        let x = &mut self.cells[k];
        let g = CellRange { row: x.r, col: x.c, last_row: x.r + x.rs - 1, last_col: x.c + x.cs - 1 };
        (x.rs, x.cs) = (1, 1);
        let e = x.e.clone();
        for i in g.row..=g.last_row {
            for j in g.col..=g.last_col {
                if (i, j) != (g.row, g.col) {
                    let e = empty_cell(a, &e);
                    self.cells.push(Cell { r: i, c: j, rs: 1, cs: 1, e });
                }
            }
        }
        Some(g)
    }
    /// Makes room for `want` rows (or columns) where the range has fewer: its last one is
    /// divided, and what is next to it goes on looking the same.
    fn divide(&mut self, a: &mut Tree, g: &mut CellRange, rows: bool, want: usize) {
        let (first, last) = if rows { (g.row, g.last_row) } else { (g.col, g.last_col) };
        let have = last - first + 1;
        if want <= have {
            return;
        }
        let extra = want - have;
        let k = if rows { "h" } else { "w" };
        let l = if rows { &mut self.rows[last] } else { &mut self.cols[last] };
        let size = num(Some(l), k) / (extra + 1) as f32;
        l.set_attr(k, &emu(size.max(1.)));
        for _ in 0..extra {
            let line = a.copy(if rows { &self.rows[last] } else { &self.cols[last] });
            if rows { self.rows.insert(last + 1, line) } else { self.cols.insert(last + 1, line) }
            let mut new = vec![];
            for x in &mut self.cells {
                let (at, n, o) = if rows { (&mut x.r, &mut x.rs, x.c) } else { (&mut x.c, &mut x.cs, x.r) };
                let inside = if rows { (g.col..=g.last_col).contains(&o) } else { (g.row..=g.last_row).contains(&o) };
                if *at > last {
                    *at += 1;
                } else if *at + *n > last {
                    if inside {
                        let e = empty_cell(a, &x.e);
                        new.push(if rows { Cell { r: last + 1, c: x.c, rs: 1, cs: 1, e } } else { Cell { r: x.r, c: last + 1, rs: 1, cs: 1, e } });
                    } else {
                        *n += 1;
                    }
                }
            }
            self.cells.extend(new);
        }
        if rows { g.last_row += extra } else { g.last_col += extra }
    }
}

fn set_line(a: &mut Tree, pr: &mut Elem, pa: &str, k: &str, b: Border) {
    pr.remove(k);
    let s = match b {
        Some((w, c, d)) => format!("<{pa}:{k} w=\"{}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><{pa}:solidFill>{}</{pa}:solidFill><{pa}:prstDash val=\"{}\"/></{pa}:{k}>", emu(w.clamp(0.1, 100.)), ooxml::theme::picked::dml(&format!("{pa}:"), c, ""), DASHES[d as usize % DASHES.len()].1),
        None => format!("<{pa}:{k} w=\"12700\"><{pa}:noFill/></{pa}:{k}>"),
    };
    let e = a.from_text(&s);
    insert(pr, e, TCPR_ORDER);
}

/// The narrowest column and the lowest row that can be asked for, and the largest, in points.
pub const LEAST_LINE: f32 = 7.2;
pub const MOST_LINE: f32 = 4000.;
/// How much the columns of a table grow to fill its frame, when they do not add up to it.
fn frame_ratio(sum: f32, frame: f32) -> f32 {
    if frame > 1. && sum > 0. && (sum - frame).abs() > frame * 0.02 { frame / sum } else { 1. }
}
/// How wide the box of a text has to be for its longest line, as it is broken now.
fn natural_width(t: &crate::TextView) -> f32 {
    let [left, _, right, _] = t.frame.insets;
    let mut lines: HashMap<(usize, usize), (f32, f32)> = HashMap::new();
    for h in &t.checkpoints {
        let l = lines.entry((h.para, h.line)).or_insert((f32::MAX, f32::MIN));
        (l.0, l.1) = (l.0.min(h.x), l.1.max(h.x + h.shape.width * h.size));
    }
    let wide = lines.iter().map(|((p, _), (a, b))| {
        // At the left, with its bullet and its indent.
        let level = t.paragraphs.get(*p).is_none_or(|p| p.align == 0 && !p.rtl);
        b - if level { t.bbox[0] + left } else { *a }
    });
    // A hair more, so that rounding does not break it.
    wide.fold(0., f32::max) + left + right + 0.5
}
/// How wide it has to be so that no word is broken.
fn widest_word(t: &crate::TextView) -> f32 {
    let [left, _, right, _] = t.frame.insets;
    let (mut widest, mut word, mut at) = (0f32, 0f32, None);
    for h in &t.checkpoints {
        if at.replace((h.para, h.line)) != Some((h.para, h.line)) {
            word = 0.;
        }
        let mut from = 0;
        for (b, c) in h.shape.text.char_indices().filter(|x| x.1.is_whitespace()).chain([(h.shape.text.len(), '-')]) {
            word += (h.shape.x_of(b) - h.shape.x_of(from)).abs() * h.size;
            widest = widest.max(word);
            if c.is_whitespace() {
                (word, from) = (0., b + c.len_utf8());
            }
        }
    }
    widest + left + right + 0.5
}

impl Editor {
    /// Takes the table apart, lets `f` change it and puts it back, with its frame as large as it.
    fn with_grid<T>(&mut self, i: usize, id: u32, f: impl FnOnce(&mut Tree, &mut Grid, &str) -> R<T>) -> R<T> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut s = Self::shape_mut(&mut x.0, id)?.clone();
            let tbl = table_mut(&mut s).ok_or("no es una tabla")?;
            let mut g = Grid::read(tbl)?;
            let size = |g: &Grid| (g.cols.iter().map(|c| num(Some(c), "w")).sum::<f32>(), g.rows.iter().map(|c| num(Some(c), "h")).sum::<f32>());
            let was = size(&g);
            let r = f(&mut x.0, &mut g, &pa)?;
            let now = size(&g);
            g.write(&mut x.0, tbl);
            if let Some(xf) = s.child_mut("xfrm").and_then(|x| x.child_mut("ext")) {
                for (k, d, was, now) in [("cx", now.0 - was.0, was.0, now.0), ("cy", now.1 - was.1, was.1, now.1)] {
                    if d.abs() > 0.01 {
                        let v = num(Some(xf), k);
                        // Columns that do not add up to the frame are drawn as wide as it.
                        let v = if k == "cx" && frame_ratio(was, v) != 1. { v * now / was } else { v + d };
                        xf.set_attr(k, &emu(v.max(1.)));
                    }
                }
            }
            *Self::shape_mut(&mut x.0, id)? = s;
            Ok(r)
        })
    }
    /// Adds a row (or column) next to `n`, after it if `behind`, with the look of that one and
    /// no text; or removes it.
    pub fn table(&mut self, i: usize, id: u32, rows: bool, n: usize, action: Table) -> R<()> {
        self.table_lines(i, id, rows, (n, n), action)
    }
    /// The same with several: adds as many as there are from `n.0` to `n.1`, or removes those.
    /// New columns do not take a table out of the slide: all of them get narrower.
    pub fn table_lines(&mut self, i: usize, id: u32, rows: bool, n: (usize, usize), action: Table) -> R<()> {
        let slide = self.size_of(i).0;
        let left = self.xml(i)?.0.root.find(id).and_then(|s| s.child("xfrm")?.child("off")).map_or(0., |o| num(Some(o), "x")).max(0.);
        let room = slide - left - left.min(slide * 0.07);
        self.with_grid(i, id, |a, g, _| {
            let width = |g: &Grid| g.cols.iter().map(|c| num(Some(c), "w")).sum::<f32>();
            let was = width(g);
            let total = g.count(rows);
            let (from, until) = (n.0.min(n.1), n.0.max(n.1));
            if until >= total {
                return Err(if rows { "no existe esa fila" } else { "no existe esa columna" }.into());
            }
            let count = until - from + 1;
            match action {
                Table::Remove => {
                    if count >= total {
                        return Err(if rows { "una tabla necesita al menos una fila" } else { "una tabla necesita al menos una columna" }.into());
                    }
                    (from..=until).rev().for_each(|k| g.remove(rows, k));
                }
                Table::Before | Table::Behind => {
                    if total + count > if rows { MAX_ROWS } else { MAX_COLS } {
                        return Err("la tabla sería demasiado grande".into());
                    }
                    for _ in 0..count {
                        if action == Table::Before { g.add(a, rows, from, from) } else { g.add(a, rows, until + 1, until) }
                    }
                    let (now, most) = (width(g), room.max(was));
                    if !rows && now > most + 0.1 {
                        g.cols.iter_mut().for_each(|c| c.set_attr("w", &emu(num(Some(c), "w") * most / now)));
                    }
                }
            }
            Ok(())
        })
    }
    /// What each of its cells says, by its body.
    pub fn cell_texts(&mut self, i: usize, id: u32) -> HashMap<u32, String> {
        let mut v = HashMap::new();
        if let Some(x) = self.xml(i).ok().and_then(|x| x.0.root.find(id)) {
            x.walk(&mut |t| {
                if t.is("txBody") {
                    v.insert(t.id, crate::equation::told(t, BodyPos::default(), BodyPos { p: text_edit::para_count(t), i: 0 }));
                }
            });
        }
        v
    }
    /// Writes in some of its cells, by their bodies, over what they say.
    pub fn write_cells(&mut self, i: usize, id: u32, texts: &HashMap<u32, &str>) -> R<()> {
        self.make(None, |e| {
            let x = &mut e.touch(i)?.0;
            let mut f = Self::shape_mut(x, id)?.clone();
            text_edit::with_bodies(x, &mut f, &mut |a, t, p| {
                let Some(s) = texts.get(&t.id) else { return };
                let last = text_edit::para_count(t).saturating_sub(1);
                let end = BodyPos { p: last, i: text_edit::len(t, last) };
                match (end == BodyPos::default(), s.is_empty()) {
                    (true, true) => {}
                    (true, _) => drop(text_edit::write(a, t, end, s, &[], p)),
                    (_, true) => drop(text_edit::delete(a, t, BodyPos::default(), end, p)),
                    _ => drop(text_edit::replace(a, t, BodyPos::default(), end, s, &[], p)),
                }
            });
            *Self::shape_mut(x, id)? = f;
            Ok(())
        })
    }
    /// Joins the cells of a range, and those that stick out of it. Returns where the cell is.
    pub fn merge_cells(&mut self, i: usize, id: u32, range: CellRange) -> R<(usize, usize)> {
        self.with_grid(i, id, |_, g, _| {
            let r = g.whole(range);
            if g.cells.iter().filter(|x| r.holds(x.r, x.c)).count() < 2 {
                return Err("elige antes varias celdas de la tabla".into());
            }
            g.merge(r);
            Ok((r.row, r.col))
        })
    }
    /// Divides a cell into rows and columns; a merged one, if both are 0, into what it was.
    pub fn split_cell(&mut self, i: usize, id: u32, cell: (usize, usize), rows: usize, cols: usize) -> R<()> {
        self.with_grid(i, id, |a, g, _| {
            let mut r = g.unmerge(a, cell.0, cell.1).ok_or("no existe esa celda")?;
            let (nr, nc) = (r.last_row - r.row + 1, r.last_col - r.col + 1);
            if (rows, cols) == (0, 0) {
                return if nr * nc > 1 { Ok(()) } else { Err("esa celda no está combinada".into()) };
            }
            let (rows, cols) = (rows.max(1), cols.max(1));
            if g.rows.len() + rows > MAX_ROWS || g.cols.len() + cols > MAX_COLS {
                return Err("la tabla sería demasiado grande".into());
            }
            g.divide(a, &mut r, true, rows);
            g.divide(a, &mut r, false, cols);
            // With fewer pieces than places, some places go together.
            let (nr, nc) = (r.last_row - r.row + 1, r.last_col - r.col + 1);
            let cut = |n: usize, k: usize| (n * k, n * (k + 1));
            for p in 0..rows {
                for q in 0..cols {
                    let ((r0, r1), (c0, c1)) = (cut(nr, p), cut(nc, q));
                    let x = CellRange { row: r.row + r0 / rows, last_row: r.row + r1 / rows - 1, col: r.col + c0 / cols, last_col: r.col + c1 / cols - 1 };
                    if (x.row, x.col) != (x.last_row, x.last_col) {
                        g.merge(x);
                    }
                }
            }
            Ok(())
        })
    }
    /// Rows or columns of a range with the same size.
    pub fn even_lines(&mut self, i: usize, id: u32, rows: bool, n: (usize, usize)) -> R<()> {
        self.with_grid(i, id, |_, g, _| {
            let (v, k) = if rows { (&mut g.rows, "h") } else { (&mut g.cols, "w") };
            let (from, until) = (n.0.min(n.1), n.0.max(n.1).min(v.len().saturating_sub(1)));
            let v = v.get_mut(from..=until).ok_or("no existe esa celda")?;
            let size = v.iter().map(|e| num(Some(e), k)).sum::<f32>() / v.len() as f32;
            v.iter_mut().for_each(|e| e.set_attr(k, &emu(size)));
            Ok(())
        })
    }
    /// The width of some columns, or the height of some rows, as they are seen. The others stay as they
    /// are, one after another, and the table grows or shrinks with it. A row is never lower than its text.
    pub fn size_lines(&mut self, i: usize, id: u32, rows: bool, n: (usize, usize), size: f32) -> R<()> {
        let frame = self.xml(i)?.0.root.find(id).and_then(|s| s.child("xfrm")?.child("ext")).map_or(0., |o| num(Some(o), "cx"));
        self.with_grid(i, id, |_, g, _| {
            let ratio = if rows { 1. } else { frame_ratio(g.cols.iter().map(|c| num(Some(c), "w")).sum(), frame) };
            let (v, k) = if rows { (&mut g.rows, "h") } else { (&mut g.cols, "w") };
            let (from, until) = (n.0.min(n.1), n.0.max(n.1).min(v.len().saturating_sub(1)));
            let v = v.get_mut(from..=until).ok_or("no existe esa celda")?;
            v.iter_mut().for_each(|e| e.set_attr(k, &emu(size.clamp(LEAST_LINE, MOST_LINE) / ratio)));
            Ok(())
        })
    }
    /// A column as wide as the longest line of its cells, without breaking any, or a row as high as its text.
    pub fn fit_line(&mut self, i: usize, id: u32, rows: bool, k: usize, f: &mut Fonts) -> R<()> {
        if !rows {
            return self.fit_column(i, id, k, f);
        }
        self.make(None, |e| {
            e.size_lines(i, id, true, (k, k), LEAST_LINE)?;
            let (_, t) = e.draw_shape(i, id, f)?;
            let size = t.cells.iter().find(|c| c.row + c.rows == k + 1).map(|c| c.bbox[1] + c.bbox[3]).zip(t.cells.iter().find(|c| c.row == k).map(|c| c.bbox[1])).map_or(LEAST_LINE, |(b, a)| b - a);
            e.size_lines(i, id, true, (k, k), size)
        })
    }
    /// The column that ends in the line after `k`. Where one of its cells is split, the others go over
    /// several of the grid: they are the column that is seen, and all of those of the grid are fitted.
    fn fit_column(&mut self, i: usize, id: u32, k: usize, f: &mut Fonts) -> R<()> {
        self.make(None, |e| {
            let frame = e.xml(i)?.0.root.find(id).and_then(|s| s.child("xfrm")?.child("ext")).map_or(0., |o| num(Some(o), "cx"));
            let mut widths = e.with_grid(i, id, |_, g, _| {
                let v: Vec<f32> = g.cols.iter().map(|c| num(Some(c), "w")).collect();
                let ratio = frame_ratio(v.iter().sum(), frame);
                Ok(v.into_iter().map(|w| w * ratio).collect::<Vec<f32>>())
            })?;
            let all = widths.len();
            let (_, t) = e.draw_shape(i, id, f)?;
            // A title over all of the table is not of any column.
            let over = |c: &crate::CellView| c.cols > 1 && c.cols < all;
            let ending = || t.cells.iter().filter(|c| c.col + c.cols.max(1) == k + 1);
            let (one, several) = ending().fold((0, 0), |n, c| if c.cols <= 1 { (n.0 + c.rows.max(1), n.1) } else { (n.0, n.1 + if over(c) { c.rows.max(1) } else { 0 }) });
            let from = if several >= one { ending().filter(|c| over(c)).map(|c| c.col).max().unwrap_or(k) } else { k };
            e.size_lines(i, id, false, (from, k), MOST_LINE)?;
            let (_, t) = e.draw_shape(i, id, f)?;
            for j in from..=k {
                let own = t.cells.iter().filter(|c| c.col == j && c.cols <= 1).map(|c| natural_width(&c.text)).fold(LEAST_LINE, f32::max);
                *widths.get_mut(j).ok_or("no existe esa celda")? = own;
            }
            // What the cells over several still need goes to the last one.
            let needed = t.cells.iter().filter(|c| c.cols > 1 && (c.col..c.col + c.cols).contains(&k)).map(|c| {
                let others: f32 = (c.col..c.col + c.cols).filter(|j| *j != k).filter_map(|j| widths.get(j)).sum();
                (if over(c) { natural_width(&c.text) } else { widest_word(&c.text) }) - others
            });
            widths[k] = needed.fold(widths[k], f32::max);
            (from..=k).try_for_each(|j| e.size_lines(i, id, false, (j, j), widths[j]))
        })
    }
    /// Fill, borders, margins and anchor of the cells of a range.
    pub fn set_cells(&mut self, i: usize, id: u32, range: CellRange, c: CellChange) -> R<()> {
        self.with_grid(i, id, |a, g, pa| {
            let r = g.whole(range);
            for x in &mut g.cells {
                let (r1, c1) = (x.r + x.rs - 1, x.c + x.cs - 1);
                let inside = r.holds(x.r, x.c);
                // Next to the range: the border they share is written on both sides,
                // unless it is only a piece of the border of a bigger cell.
                let beside_h = x.r >= r.row && r1 <= r.last_row;
                let beside_v = x.c >= r.col && c1 <= r.last_col;
                let mut lines: Vec<(&str, Border)> = vec![];
                if inside {
                    let edge = |at: bool, out: usize, inner: usize| if at { c.outside[out] } else { c.inside[inner] };
                    for (k, v) in [("lnL", edge(x.c == r.col, 0, 1)), ("lnR", edge(c1 == r.last_col, 1, 1)), ("lnT", edge(x.r == r.row, 2, 0)), ("lnB", edge(r1 == r.last_row, 3, 0))] {
                        lines.extend(v.map(|v| (k, v)));
                    }
                } else {
                    for (at, k, v) in [(beside_h && c1 + 1 == r.col, "lnR", c.outside[0]), (beside_h && x.c == r.last_col + 1, "lnL", c.outside[1]), (beside_v && r1 + 1 == r.row, "lnB", c.outside[2]), (beside_v && x.r == r.last_row + 1, "lnT", c.outside[3])] {
                        lines.extend(v.filter(|_| at).map(|v| (k, v)));
                    }
                }
                if !inside && lines.is_empty() {
                    continue;
                }
                if x.e.child("tcPr").is_none() {
                    let p = a.new(&format!("{pa}:tcPr"));
                    insert(&mut x.e, p, &["txBody", "tcPr", "extLst"]);
                }
                let pr = x.e.child_mut("tcPr").expect("tcPr");
                for (k, b) in lines {
                    set_line(a, pr, pa, k, b);
                }
                if !inside {
                    continue;
                }
                if let Some(f) = c.fill {
                    FILLS.iter().for_each(|k| {
                        pr.remove(k);
                    });
                    let e = match f {
                        Some(c) => text_edit::solid(a, pa, c),
                        None => a.new(&format!("{pa}:noFill")),
                    };
                    insert(pr, e, TCPR_ORDER);
                }
                for (k, v) in ["marL", "marT", "marR", "marB"].iter().zip(c.margins) {
                    if let Some(v) = v {
                        pr.set_attr(k, &emu(v.clamp(0., MAX_SIDE)));
                    }
                }
                if let Some(k) = c.anchor {
                    pr.set_attr("anchor", ["t", "ctr", "b"][k as usize % 3]);
                }
            }
            Ok(())
        })
    }
    /// The table styles the presentation brings besides the known ones: identifier and name.
    pub fn own_table_styles(&self) -> Vec<(String, String)> {
        let all = self.reader.cache.tables.iter().flat_map(|t| t.all_items("tblStyle"));
        let one = |s: &ooxml::xml::Node| {
            let id = s.attr("styleId").filter(|i| table_styles::of(i).is_none())?;
            Some((id.to_string(), s.attr("styleName").filter(|n| !n.trim().is_empty()).unwrap_or(id).chars().take(80).collect()))
        };
        all.filter_map(one).take(200).collect()
    }
    /// The style of a table.
    pub fn table_look(&mut self, i: usize, id: u32) -> Option<TableLook> {
        let mut s = scoped(&self.xml(i).ok()?.0)?.elems().find(|e| e.id == id)?.clone();
        let t = table_mut(&mut s)?;
        let pr = t.child("tblPr");
        Some(TableLook { style: pr.and_then(|p| p.child("tableStyleId")).map(|i| i.text().trim().to_string()).unwrap_or_default(), flags: FLAGS.map(|k| pr.is_some_and(|p| flag(p, k))) })
    }
    /// Another style for a table. With `clean`, what its cells had of their own goes away, so
    /// that all of the style is seen.
    pub fn set_table_look(&mut self, i: usize, id: u32, look: &TableLook, clean: bool) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut s = Self::shape_mut(&mut x.0, id)?.clone();
            let t = table_mut(&mut s).ok_or("no es una tabla")?;
            if t.child("tblPr").is_none() {
                let p = x.0.new(&format!("{pa}:tblPr"));
                t.children.insert(0, Child::E(p));
            }
            let pr = t.child_mut("tblPr").expect("tblPr");
            for (k, v) in FLAGS.iter().zip(look.flags) {
                if v { pr.set_attr(k, "1") } else { pr.remove_attr(k) }
            }
            pr.remove("tableStyleId");
            pr.remove("tableStyle");
            if !look.style.is_empty() {
                let mut n = x.0.new(&format!("{pa}:tableStyleId"));
                n.set_text(&look.style);
                insert(pr, n, &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "tableStyle", "tableStyleId", "extLst"]);
            }
            if clean {
                t.walk_mut(&mut |c| {
                    if c.is("tcPr") {
                        for k in FILLS.iter().chain(&["lnL", "lnR", "lnT", "lnB"]) {
                            c.remove(k);
                        }
                    }
                });
            }
            *Self::shape_mut(&mut x.0, id)? = s;
            Ok(())
        })
    }
    /// On saving: what the styles that the slides use are like is written for other programs.
    pub(super) fn write_table_styles(&mut self, pres_rels: &mut Tree, new_ct: &mut Vec<(String, String)>, written: &mut Vec<String>) -> R<()> {
        let mut used = BTreeSet::new();
        for d in self.state.slides.iter().filter(|d| d.changed || d.fresh) {
            if let Some(x) = d.x.as_deref() {
                x.0.root.walk(&mut |e| {
                    if e.is("tableStyleId") {
                        let i = e.text().trim().to_string();
                        if table_styles::is_told(&i) {
                            used.insert(i);
                        }
                    }
                });
            }
        }
        if used.is_empty() {
            return Ok(());
        }
        let dir = dir_of(&self.pres_part).to_string();
        let part = match list_rels(pres_rels, &dir).into_values().find(|r| r.kind == "tableStyles" && !r.external) {
            Some(r) => r.target,
            None => {
                let p = self.saved_part("", "ppt", "tableStyles", "xml");
                add_rel(pres_rels, &dir, "tableStyles", &p, false);
                new_ct.push((p.clone(), "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml".into()));
                p
            }
        };
        let mut a = match self.q.part(&part).ok().and_then(|b| Tree::read(&b).ok()).filter(|a| a.root.namespace(A).is_some()) {
            Some(a) => a,
            None => Tree::read(format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><a:tblStyleLst xmlns:a=\"{A}\" def=\"{}\"/>", table_styles::id(table_styles::Family::Medium, 0)).as_bytes()).map_err(err)?,
        };
        let pa = a.root.namespace(A).unwrap_or("a".into());
        used.retain(|i| !a.root.elems().any(|e| e.attr("styleId").as_deref() == Some(i)));
        for i in &used {
            if let Some(s) = table_styles::definition(i) {
                let e = a.from_text(&s.replace("<a:", &format!("<{pa}:")).replace("</a:", &format!("</{pa}:")));
                a.root.children.push(Child::E(e));
            }
        }
        if !used.is_empty() {
            put(&mut self.q, written, &part, a.write());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CellView;

    fn cells(e: &mut Editor, id: u32) -> Vec<CellView> {
        e.draw(0, &mut Fonts::default()).unwrap().1.into_iter().find(|s| s.id == id).unwrap().cells
    }
    /// Place and room of each cell.
    fn places(e: &mut Editor, id: u32) -> Vec<(usize, usize, usize, usize)> {
        cells(e, id).iter().map(|c| (c.row, c.col, c.rows, c.cols)).collect()
    }
    fn type_in(e: &mut Editor, id: u32, r: usize, c: usize, s: &str) {
        let b = cells(e, id).iter().find(|x| (x.row, x.col) == (r, c)).unwrap().text.body;
        e.write(0, id, b, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
    }
    fn text(e: &mut Editor, id: u32, r: usize, c: usize) -> String {
        let b = cells(e, id).iter().find(|x| (x.row, x.col) == (r, c)).unwrap().text.body;
        let end = e.text_end(0, b);
        e.text_between(0, b, BodyPos::default(), end)
    }

    #[test]
    fn a_new_column_does_not_leave_the_slide() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 2, 2).unwrap();
        let bbox = |e: &mut Editor| e.draw(0, &mut Fonts::default()).unwrap().1.into_iter().find(|s| s.id == id).unwrap().bbox;
        let (was, slide) = (bbox(&mut e), e.size_of(0).0);
        for _ in 0..4 {
            e.table(0, id, false, 1, Table::Behind).unwrap();
        }
        let now = bbox(&mut e);
        assert!(now[2] >= was[2] - 0.5 && now[0] + now[2] < slide, "{was:?} {now:?}");
        // A narrow one grows while there is room.
        e.set_boxes(0, &[(id, [was[0], was[1], 200., was[3]])]).unwrap();
        e.table(0, id, false, 1, Table::Behind).unwrap();
        assert!(bbox(&mut e)[2] > 220.);
    }

    #[test]
    fn merge_split_and_lines_across() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 3, 3).unwrap();
        type_in(&mut e, id, 0, 0, "uno");
        type_in(&mut e, id, 1, 1, "dos");
        let n = e.done.len();
        assert_eq!(e.merge_cells(0, id, CellRange::new((1, 1), (0, 0))).unwrap(), (0, 0));
        assert_eq!(e.done.len(), n + 1);
        assert_eq!(places(&mut e, id), [(0, 0, 2, 2), (0, 2, 1, 1), (1, 2, 1, 1), (2, 0, 1, 1), (2, 1, 1, 1), (2, 2, 1, 1)]);
        assert_eq!(text(&mut e, id, 0, 0), "uno\ndos");
        // A row and a column through the merged cell make it larger.
        e.table(0, id, true, 0, Table::Behind).unwrap();
        e.table(0, id, false, 1, Table::Before).unwrap();
        let p = places(&mut e, id);
        assert!(p[0] == (0, 0, 3, 3) && p.len() == 3 + 1 + 4, "{p:?}");
        // Taking away its first row leaves the rest of it, with its text.
        e.table(0, id, true, 0, Table::Remove).unwrap();
        assert_eq!(places(&mut e, id)[0], (0, 0, 2, 3));
        assert_eq!(text(&mut e, id, 0, 0), "uno\ndos");
        e.split_cell(0, id, (1, 1), 0, 0).unwrap();
        assert_eq!(places(&mut e, id).len(), 12);
        assert!(e.split_cell(0, id, (0, 0), 0, 0).is_err());
        assert!(e.merge_cells(0, id, CellRange::new((2, 2), (2, 2))).is_err());
        assert!(Editor::new(e.bytes().unwrap()).is_ok());
    }
    #[test]
    fn splitting_a_plain_cell_widens_its_neighbours() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 2, 2).unwrap();
        let w = cells(&mut e, id)[0].bbox[2];
        e.split_cell(0, id, (0, 0), 1, 3).unwrap();
        let v = cells(&mut e, id);
        assert_eq!(places(&mut e, id), [(0, 0, 1, 1), (0, 1, 1, 1), (0, 2, 1, 1), (0, 3, 1, 1), (1, 0, 1, 3), (1, 3, 1, 1)]);
        assert!((v[0].bbox[2] - w / 3.).abs() < 0.1 && (v[4].bbox[2] - w).abs() < 0.1);
        // Three places into two pieces: the first is wider or narrower, but all is covered.
        e.split_cell(0, id, (1, 0), 2, 2).unwrap();
        let p = places(&mut e, id);
        let area: usize = p.iter().map(|x| x.2 * x.3).sum();
        assert_eq!(area, 3 * 4, "{p:?}");
    }
    #[test]
    fn a_line_changes_and_the_others_move() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 3, 3).unwrap();
        let w = |e: &mut Editor| cells(e, id).iter().filter(|c| c.row == 0).map(|c| c.bbox[2].round()).collect::<Vec<_>>();
        let was = w(&mut e);
        let left = cells(&mut e, id)[0].bbox[0];
        e.size_lines(0, id, false, (1, 1), 60.).unwrap();
        assert_eq!(w(&mut e), [was[0], 60., was[2]]);
        assert_eq!(cells(&mut e, id)[0].bbox[0], left);
        let (_, f) = e.draw_shape(0, id, &mut Fonts::default()).unwrap();
        assert!((f.bbox[2] - (was[0] + 60. + was[2])).abs() < 1.5, "the frame goes with it: {:?}", f.bbox);
        // Never lower than its text, nor narrower than can be held.
        type_in(&mut e, id, 1, 0, "one");
        e.size_lines(0, id, true, (1, 1), 1.).unwrap();
        e.size_lines(0, id, false, (2, 2), 0.).unwrap();
        let c = cells(&mut e, id);
        assert!(c[3].bbox[3] > 20. && c[3].bbox[3] < 60. && (c[2].bbox[2] - LEAST_LINE).abs() < 0.1, "{:?} {:?}", c[3].bbox, c[2].bbox);
        e.size_lines(0, id, true, (0, 2), 80.).unwrap();
        assert!(cells(&mut e, id).iter().all(|c| (c.bbox[3] - 80.).abs() < 0.1));
        assert!(e.size_lines(0, id, true, (9, 9), 80.).is_err());
        // One step each.
        e.undo(false);
        assert!((cells(&mut e, id)[3].bbox[3] - c[3].bbox[3]).abs() < 0.1);
    }
    #[test]
    fn a_line_fits_what_it_has() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 2, 3).unwrap();
        for (c, s) in [(0, "a"), (1, "a rather long text that takes several lines of its cell"), (2, "b")] {
            type_in(&mut e, id, 0, c, s);
        }
        let mut f = Fonts::default();
        let high = cells(&mut e, id)[1].bbox[3];
        e.fit_line(0, id, false, 1, &mut f).unwrap();
        let c = cells(&mut e, id);
        let lines = c[1].text.checkpoints.iter().map(|h| h.line).max().unwrap();
        assert!(lines == 0 && c[1].bbox[2] > 200. && c[1].bbox[2] < 900., "{lines} {:?}", c[1].bbox);
        e.undo(false);
        assert!((cells(&mut e, id)[1].bbox[3] - high).abs() < 0.1, "one step");
        e.size_lines(0, id, true, (0, 0), 200.).unwrap();
        e.fit_line(0, id, true, 0, &mut f).unwrap();
        assert!((cells(&mut e, id)[0].bbox[3] - high).abs() < 40. && cells(&mut e, id)[0].bbox[3] < 190.);
    }
    /// Neither those of a split cell, nor those over it, nor a title over all of the table.
    #[test]
    fn a_column_with_a_split_cell_breaks_no_word() {
        let mut f = Fonts::default();
        let lines = |e: &mut Editor, id: u32, s: &str| cells(e, id).iter().find(|c| c.text.checkpoints.iter().map(|h| &*h.log).collect::<String>().starts_with(s)).map(|c| c.text.checkpoints.iter().map(|h| h.line).max().unwrap()).expect(s);
        // By the line after the column, and by the one that is only in the split cell.
        for k in [2, 1] {
            let mut e = Editor::blank();
            let id = e.insert_table(0, 5, 3).unwrap();
            e.merge_cells(0, id, CellRange::new((0, 0), (0, 2))).unwrap();
            for (r, c, s) in [(0, 0, "Mountains"), (1, 1, "Examples"), (2, 1, "Mauna Loa"), (3, 1, "Teide"), (4, 1, "Santorini"), (1, 2, "Height")] {
                type_in(&mut e, id, r, c, s);
            }
            e.split_cell(0, id, (3, 1), 1, 2).unwrap();
            let last = cells(&mut e, id).iter().find(|c| (c.row, c.col) == (1, 3)).unwrap().bbox[2];
            e.fit_line(0, id, false, k, &mut f).unwrap();
            for s in ["Mountains", "Examples", "Mauna", "Santorini"] {
                assert_eq!(lines(&mut e, id, s), 0, "{s} by {k}");
            }
            let c = cells(&mut e, id);
            if k == 2 {
                assert_eq!(lines(&mut e, id, "Teide"), 0);
                let w = c.iter().find(|c| (c.row, c.col) == (4, 1)).unwrap().bbox[2];
                assert!(w < 130., "no wider than its text: {w}");
            }
            assert!((c.iter().find(|c| (c.row, c.col) == (1, 3)).unwrap().bbox[2] - last).abs() < 1., "the others stay");
        }
        // The title takes two lines rather than the last column being as wide as it.
        let mut e = Editor::blank();
        let id = e.insert_table(0, 3, 2).unwrap();
        e.merge_cells(0, id, CellRange::new((0, 0), (0, 1))).unwrap();
        type_in(&mut e, id, 0, 0, "A long title that is over all of the columns of the table and in more than one line of it");
        type_in(&mut e, id, 1, 1, "Height");
        e.fit_line(0, id, false, 1, &mut f).unwrap();
        assert!(cells(&mut e, id).iter().find(|c| (c.row, c.col) == (1, 1)).unwrap().bbox[2] < 100.);
    }
    #[test]
    fn a_table_wider_than_its_columns_keeps_the_others() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 1, 3).unwrap();
        let ext = e.touch(0).unwrap().0.root.find(id).unwrap().child("xfrm").unwrap().child("ext").unwrap().id;
        let x = e.touch(0).unwrap();
        x.0.root.walk_mut(&mut |n| if n.id == ext { n.set_attr("cx", &emu(300.)) });
        let w = |e: &mut Editor| cells(e, id).iter().map(|c| c.bbox[2].round()).collect::<Vec<_>>();
        assert_eq!(w(&mut e), [100.; 3]);
        e.size_lines(0, id, false, (0, 0), 150.).unwrap();
        assert_eq!(w(&mut e), [150., 100., 100.]);
    }
    #[test]
    fn fill_borders_and_margins() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 3, 3).unwrap();
        let red = Some(Some((2., 0xFF0000, 2)));
        e.set_cells(0, id, CellRange::new((1, 1), (1, 1)), CellChange { fill: Some(Some(0x00FF00)), outside: [red; 4], margins: [Some(10.), None, None, None], anchor: Some(1), ..Default::default() }).unwrap();
        let s = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        // Its four sides, and the sides of its four neighbours.
        assert_eq!(s.matches("<a:srgbClr val=\"FF0000\"/>").count(), 8);
        assert_eq!(s.matches("<a:prstDash val=\"dash\"/>").count(), 8);
        assert!(s.contains(&format!("marL=\"{}\"", emu(10.))) && s.contains("anchor=\"ctr\"") && s.contains("00FF00"));
        e.set_cells(0, id, CellRange::new((0, 0), (2, 2)), CellChange { inside: [Some(None); 2], ..Default::default() }).unwrap();
        let s = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert!(!s.contains("FF0000"));
    }
    /// Some programs know the colours of the usual one by its identifier, but not its bold header.
    #[test]
    fn the_usual_style_is_told_in_the_file() {
        let mut e = Editor::blank();
        e.insert_table(0, 2, 2).unwrap();
        let told = |e: &mut Editor| {
            let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
            let n = ooxml::xml::Node::read(&q.part("ppt/tableStyles.xml").unwrap()).unwrap();
            let v: Vec<_> = n.all_items("tblStyle").map(|s| (s.attr("styleId").unwrap().to_string(), s.path(&["firstRow", "tcTxStyle"]).and_then(|t| t.attr("b")) == Some("on"))).collect();
            v
        };
        let once = vec![(table_styles::id(table_styles::Family::Medium, 0), true)];
        assert_eq!(told(&mut e), once);
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        again.insert_table(0, 1, 2).unwrap();
        assert_eq!(told(&mut again), once);
        assert!(again.own_table_styles().is_empty());
        // What says nothing is not told, nor anything in a file without tables.
        assert!(told(&mut Editor::blank()).is_empty());
    }
    #[test]
    fn styles_are_written_in_the_file() {
        let mut e = Editor::blank();
        let id = e.insert_table(0, 2, 2).unwrap();
        assert_eq!(e.table_look(0, id).unwrap().flags, [true, false, true, false, false, false]);
        let look = TableLook { style: table_styles::id(table_styles::Family::Dark, 1), flags: [true, true, false, true, false, false] };
        e.set_table_look(0, id, &look, true).unwrap();
        let mut e2 = Editor::new(e.bytes().unwrap()).unwrap();
        let id2 = e2.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().id;
        assert_eq!(e2.table_look(0, id2).unwrap(), look);
        let s = String::from_utf8(e2.q.part("ppt/tableStyles.xml").unwrap()).unwrap();
        assert_eq!(s.matches(&look.style).count(), 1);
        assert!(e2.own_table_styles().is_empty());
        // One that is not of ours is offered by its name.
        let mut q = ooxml::Package::from_bytes(e2.bytes().unwrap()).unwrap();
        let other = "{11111111-2222-3333-4444-555555555555}";
        q.set("ppt/tableStyles.xml", s.replace(&look.style, other).into_bytes());
        assert_eq!(Editor::new(q.write().unwrap()).unwrap().own_table_styles()[0].0, other);
        // Saving again does not repeat it.
        e2.hide(0, true).unwrap();
        e2.touch(0).unwrap();
        let mut e3 = Editor::new(e2.bytes().unwrap()).unwrap();
        let s = String::from_utf8(e3.q.part("ppt/tableStyles.xml").unwrap()).unwrap();
        assert_eq!(s.matches(&look.style).count(), 1);
    }
}
