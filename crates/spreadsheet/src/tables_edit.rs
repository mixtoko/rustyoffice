//! Editing Excel tables: making them, their options, totals, size and names, and what typing in
//! their header or right next to them does.
use ooxml::light_sort::LightSort as _;
use crate::edit::{err, Axis2, Content, Editor, R};
use crate::eval::Value;
use crate::filter::{Criterion, Filter};
use crate::labels::label;
use crate::recalc::Pos;
use crate::tables::{self, Total};
use crate::{areas, Kind, Name, Range, Sheet, Table, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What Table Design changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub style: Option<String>,
    /// The row with the names of the columns.
    pub header: bool,
    pub totals: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub filter_buttons: bool,
}
impl Settings {
    pub fn of(t: &Table) -> Settings {
        Settings {
            name: t.name.clone(),
            style: t.style.clone(),
            header: t.header,
            totals: t.totals,
            banded_rows: t.banded_rows,
            banded_columns: t.banded_columns,
            first_column: t.first_column,
            last_column: t.last_column,
            filter_buttons: t.filter.is_some(),
        }
    }
}

impl Workbook {
    /// Formulas that read the names of the columns of a table, or the whole of it.
    fn named_rows(&self, name: &str) -> Vec<Pos> {
        let mut v = vec![];
        for (i, h) in self.sheets.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                let Some(t) = h.formula(*f, *c as u32).filter(|t| t.contains("#Headers") || t.contains("#All")) else { continue };
                let mut hit = false;
                tables::rewrite(&t, &mut |n, _| {
                    hit |= n.eq_ignore_ascii_case(name);
                    None
                });
                if hit {
                    v.push((i, *f, *c as u32));
                }
            }
        }
        v
    }
    /// The table a cell is in, with its place in the sheet.
    pub fn table_at(&self, i: usize, f: u32, c: u32) -> Option<(usize, &Table)> {
        self.sheets.get(i)?.tables.iter().enumerate().find(|(_, t)| t.range.contains(f, c))
    }
    /// Sheet and place of the table with that name.
    pub fn table_named(&self, n: &str) -> Option<(usize, usize)> {
        self.sheets.iter().enumerate().find_map(|(i, h)| h.tables.iter().position(|t| t.name.eq_ignore_ascii_case(n)).map(|k| (i, k)))
    }
    /// Values of a column of table `k` that its other columns let through.
    pub fn table_filter_options(&self, h: &Sheet, k: usize, col: u32) -> (Vec<crate::filter::Choice>, bool) {
        match h.tables.get(k).and_then(|t| t.filter.as_ref()) {
            Some(g) => self.options_of(h, g, col),
            None => (vec![], false),
        }
    }
    /// Colours of a column of table `k`: backgrounds and letters.
    pub fn table_filter_colors(&self, h: &Sheet, k: usize, col: u32) -> [Vec<Option<ooxml::theme::Color>>; 2] {
        match h.tables.get(k).and_then(|t| t.filter.as_ref()) {
            Some(g) => self.colors_of(h, g, col),
            None => [vec![], vec![]],
        }
    }
    /// Names of all the tables, for the name box.
    pub fn table_names(&self) -> Vec<String> {
        self.sheets.iter().flat_map(|h| h.tables.iter().map(|t| t.name.clone())).collect()
    }
    fn name_taken(&self, n: &str, except: Option<(usize, usize)>) -> bool {
        self.table_named(n).is_some_and(|x| Some(x) != except) || self.names.iter().any(|x| x.name.eq_ignore_ascii_case(n))
    }
}

/// A formula typed inside a table: the references without a table name get its name, as Excel
/// writes them in the file.
pub(crate) fn qualify(l: &Workbook, i: usize, at: (u32, u32), x: String) -> String {
    if !x.contains('[') {
        return x;
    }
    let Some((_, t)) = l.table_at(i, at.0, at.1) else { return x };
    tables::rewrite(&x, &mut |n, v| n.is_empty().then(|| format!("{}{}", t.name, tables::write_body(v, None)))).unwrap_or(x)
}

/// Whether a typed formula reads a table there is not, or a column of «this» one out of any.
pub(crate) fn no_table(l: &Workbook, x: &str) -> bool {
    let mut no = false;
    tables::rewrite(x, &mut |n, _| {
        no |= !l.sheets.iter().flat_map(|h| &h.tables).any(|t| t.name.to_lowercase() == n.to_lowercase());
        None
    });
    no
}

/// First free part with that prefix.
fn free_part(q: &ooxml::Package, base: &str) -> String {
    (1..).map(|i| format!("{base}{i}.xml")).find(|p| !q.exists(p)).unwrap_or_default()
}

/// Nothing else is in the way of a table taking `r`: another table, a pivot table, merged cells.
pub(crate) fn free_for(h: &Sheet, r: Range, own: Option<usize>) -> bool {
    let hit = |x: &Range| areas::intersect(*x, r).is_some();
    !h.tables.iter().enumerate().any(|(k, t)| Some(k) != own && hit(&t.range)) && !h.pivots.iter().any(hit) && !h.merged.iter().any(hit)
}

fn text(s: &str) -> Content {
    Content::from_value(Value::Txt(s.to_string()))
}

impl Editor {
    /// Writes into the parts the tables that changed.
    pub(crate) fn sync_tables(&mut self, l: &Workbook) -> R<()> {
        if !self.tables_dirty {
            return Ok(());
        }
        self.tables_dirty = false;
        for h in &l.sheets {
            for t in &h.tables {
                if t.part.is_empty() || !self.package.exists(&t.part) {
                    continue;
                }
                let b = self.package.part(&t.part).map_err(err)?;
                if b.len() > tables::MAX_PART {
                    continue;
                }
                if Node::read(&b).ok().and_then(|n| tables::read(&n, &t.part, &l.styles.dxf)).is_some_and(|x| x == *t) {
                    continue;
                }
                let mut a = Tree::read(&b).map_err(err)?;
                tables::write(&mut a, t);
                self.package.set(&t.part, a.write());
            }
        }
        Ok(())
    }
    /// Puts `t` as the tables of sheet `i` and gives back the ones it had; the formulas that read
    /// whole columns follow.
    pub(crate) fn swap_tables(&mut self, l: &mut Workbook, i: usize, t: Vec<Table>) -> Vec<Table> {
        if self.graph.is_none() && l.sheets[i].tables.iter().zip(&t).any(|(a, b)| a.range != b.range) {
            self.graph = Some(self.take_graph(l));
        }
        let old = std::mem::replace(&mut Arc::make_mut(&mut l.sheets[i]).tables, t);
        self.tables_dirty = true;
        let Some(g) = self.graph.as_mut() else { return old };
        // Whatever reads whole columns, the totals or the whole table reads its last rows: only
        // those formulas are read again, not every formula of the book.
        let mut v: Vec<Pos> = vec![];
        for (a, b) in old.iter().zip(&l.sheets[i].tables) {
            if (a.range, a.totals, a.header) == (b.range, b.totals, b.header) {
                continue;
            }
            if a.header != b.header {
                v.extend(l.named_rows(&b.name));
            }
            let r = a.range;
            for f in [r.f1, r.f1.saturating_sub(1).max(r.f0)] {
                v.extend((r.c0..=r.c1).flat_map(|c| g.readers(&(i, f, c))));
            }
        }
        v.light_sort();
        v.dedup();
        v.iter().for_each(|p| g.change(l, *p));
        // They have other cells, though nothing is written in them: `=ROWS(Sales[amount])`.
        self.resized.extend(v);
        old
    }
    /// The formulas that read tables with other cells now.
    pub(crate) fn take_resized(&mut self, l: &Workbook) -> Vec<Pos> {
        let mut v = std::mem::take(&mut self.resized);
        v.retain(|p| l.sheets.get(p.0).and_then(|h| h.cell(p.1, p.2)).is_some_and(|c| c.formula));
        v
    }
    /// Writes contents without the checks that protect the headers of tables.
    fn put(&mut self, l: &mut Workbook, i: usize, v: Vec<(u32, u32, Content)>) -> R<()> {
        let Some(focus) = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))) else { return Ok(()) };
        self.renaming = true;
        let r = self.unrecorded(|s| s.change(l, i, v.into_iter().map(|(f, c, x)| (f, c, Some(x), None)).collect(), focus));
        self.renaming = false;
        r
    }
    pub(crate) fn formula_at(l: &Workbook, i: usize, f: u32, c: u32, x: &str) -> Content {
        Self::typed_formula(l, i, f, c, x.to_string())
    }

    /// The styles of tables and the diagrams take their colours from the theme, and a new workbook has none:
    /// LibreOffice would put its own.
    pub(crate) fn with_theme(&mut self) -> R<()> {
        let from = self.workbook_part.clone();
        if !self.package.relationships(&from).values().any(|r| r.kind == "theme") {
            let t = ooxml::theme::Theme::default();
            let part = free_part(&self.package, "xl/theme/theme");
            let xml = ooxml::theme::xml("Office", &t.colors, &t.major, &t.minor);
            ooxml::parts::add_part(&mut self.package, &from, &part, xml.into_bytes(), "theme", "application/vnd.openxmlformats-officedocument.theme+xml").map_err(err)?;
        }
        Ok(())
    }
    /// What is written with the name of a colour of the theme needs one.
    pub(crate) fn theme_for(&mut self, mut colors: impl Iterator<Item = ooxml::theme::Color>) -> R<()> {
        if colors.any(|c| ooxml::theme::picked::of_theme(c).is_some()) { self.with_theme() } else { Ok(()) }
    }
    /// Makes a table of `r`. With `header`, its first row has the names of the columns;
    /// otherwise a row with names is put on top. Returns its name.
    pub fn create_table(&mut self, l: &mut Workbook, i: usize, r: Range, header: bool, style: Option<&str>) -> R<String> {
        if self.is_csv() {
            return Err("Un CSV no guarda tablas: guárdalo como Excel u ODS".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        crate::protection::allowed(h, crate::protection::Permission::InsertRows)?;
        if r.f1 >= MAX_ROWS - 1 || r.c1 >= MAX_COLS {
            return Err("La tabla no cabe en la hoja".into());
        }
        if l.sheets.iter().map(|h| h.tables.len()).sum::<usize>() >= tables::MAX_TABLES {
            return Err("El libro ya tiene demasiadas tablas".into());
        }
        let hit = |x: &Range| areas::intersect(*x, r).is_some();
        if h.tables.iter().any(|t| hit(&t.range)) {
            return Err("Esas celdas ya son parte de una tabla".into());
        }
        if h.pivots.iter().any(hit) {
            return Err("Una tabla no puede estar encima de una tabla dinámica".into());
        }
        if h.merged.iter().any(hit) {
            return Err("Una tabla no puede tener celdas combinadas: sepáralas antes".into());
        }
        if h.arrays.wide().any(|a| !a.is_dynamic() && hit(&a.range)) {
            return Err("Una tabla no puede tener fórmulas matriciales de varias celdas".into());
        }
        let name = tables::free_name(label("Tabla"), &|n| l.name_taken(n, None));
        let id = ooxml::parts::free_number(l.sheets.iter().flat_map(|h| h.tables.iter().map(|t| t.id as i64)), 1, i32::MAX as i64) as u32;
        let style = style.map(String::from);
        let before = self.version();
        let name = self.whole(l, (i, r), |s, l| {
            let mut r = r;
            if !header {
                // A row of names on top: the cells move down.
                s.unrecorded(|s| s.insert_cells(l, i, Range { f1: r.f0, ..r }, Axis2::Rows))?;
                r.f1 += 1;
            }
            // The sheet's filter goes: the table has its own.
            if l.sheets[i].filter.as_ref().is_some_and(|g| areas::intersect(g.range, r).is_some()) {
                s.unrecorded(|s| s.filter_values(l, i, None))?;
            }
            if r.f0 == r.f1 {
                r.f1 += 1;
            }
            let h = &l.sheets[i];
            let texts: Vec<String> = (r.c0..=r.c1).map(|c| if header { l.visible(h, r.f0, c) } else { String::new() }).collect();
            let columns = tables::column_names(texts, label("Columna"));
            let names: Vec<(u32, u32, Content)> = columns.iter().enumerate().map(|(k, n)| (r.f0, r.c0 + k as u32, text(n))).collect();
            s.put(l, i, names)?;
            let n = columns.len();
            s.with_theme()?;
            let part = free_part(&s.package, "xl/tables/table");
            let t = Table {
                name: name.clone(),
                id,
                columns,
                column_ids: (1..=n as u32).collect(),
                totals_row: vec![Total::None; n],
                calculated: vec![None; n],
                range: r,
                header: true,
                totals: false,
                banded_rows: true,
                banded_columns: false,
                first_column: false,
                last_column: false,
                style,
                filter: Some(Filter::new(r)),
                part: part.clone(),
            };
            let sheet = s.parts[i].clone();
            let rel = crate::structure::add_part(&mut s.package, &sheet, &part, tables::new_part(&t), "table", tables::CONTENT_TYPE).map_err(err)?;
            s.tail(l, i, |a, pre| {
                let e = a.from_text(&format!("<{pre}tablePart xmlns:r=\"{REL}\" r:id=\"{rel}\"/>"));
                if a.root.child("tableParts").is_none() {
                    let p = a.new(&format!("{pre}tableParts"));
                    crate::dump::insert(&mut a.root, p, crate::dump::ORDER);
                }
                if let Some(p) = a.root.child_mut("tableParts") {
                    p.children.push(Child::E(e));
                    let n = p.elems().count();
                    p.set_attr("count", &n.to_string());
                }
                Ok(())
            })?;
            let mut v = l.sheets[i].tables.clone();
            v.push(t);
            s.swap_tables(l, i, v);
            Ok(name.clone())
        })?;
        // Names put in cells that were empty may have larger letters.
        self.heights_since(l, i, std::iter::once(r.f0), before);
        Ok(name)
    }

    /// Typing in the header of a table or right next to it. `None`: like anywhere else.
    pub(crate) fn write_in_tables(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, String)]) -> Option<R<()>> {
        let h = &l.sheets[i];
        if h.tables.is_empty() || self.renaming || self.is_csv() {
            return None;
        }
        if v.iter().any(|(f, c, _)| h.tables.iter().any(|t| t.header && *f == t.range.f0 && t.range.contains(*f, *c))) {
            return Some(self.write_headers(l, i, v));
        }
        // One formula by itself may be for the whole column.
        let one = match v {
            [(f, c, t)] if t.len() > 1 && t.starts_with('=') => Some((*f, *c)),
            _ => None,
        };
        let Some((new, extra, names)) = grow(l, h, v) else {
            let (f, c) = one.filter(|p| h.tables.iter().any(|t| t.range.contains(p.0, p.1)))?;
            self.renaming = true;
            let r = self.write(l, i, v.to_vec());
            self.renaming = false;
            return Some(r.and_then(|_| self.fill_column(l, i, (f, c))));
        };
        let linked = match self.linked_to_tables(l, i) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        let r = self.joined(l, |s, l| {
            s.dress_new_rows(l, i, &new)?;
            s.write_grown(l, i, v, new, extra, names)?;
            s.follow_tables(l, i, linked)
        });
        Some(r.and_then(|_| one.map_or(Ok(()), |p| self.fill_column(l, i, p))))
    }
    /// The names typed in headers rename their columns, and the formulas that use them.
    pub(crate) fn write_headers(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, String)]) -> R<()> {
        let focus = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))).unwrap_or(Range::single(0, 0));
        let mut v = v.to_vec();
        self.whole(l, (i, focus), |s, l| {
            for k in 0..l.sheets[i].tables.len() {
                let t = l.sheets[i].tables[k].clone();
                let on = |x: &(u32, u32, String)| t.header && x.0 == t.range.f0 && x.1 >= t.range.c0 && x.1 <= t.range.c1;
                if !v.iter().any(on) {
                    continue;
                }
                let mut names = t.columns.clone();
                for x in v.iter().filter(|x| on(x)) {
                    names[(x.1 - t.range.c0) as usize] = x.2.strip_prefix('\'').unwrap_or(&x.2).to_string();
                }
                let names = tables::column_names(names, label("Columna"));
                for x in v.iter_mut().filter(|x| on(x)) {
                    x.2 = format!("'{}", names[(x.1 - t.range.c0) as usize]);
                }
                s.rename_columns(l, i, k, names)?;
            }
            s.renaming = true;
            let r = s.unrecorded(|s| s.write(l, i, v));
            s.renaming = false;
            r
        })
    }
    /// Writes what was typed and makes the tables it touches grow, in one step.
    fn write_grown(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, String)], new: Vec<Table>, extra: Vec<(u32, u32, String)>, names: Vec<(u32, u32, String)>) -> R<()> {
        let Some(focus) = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))) else { return Ok(()) };
        let old = self.swap_tables(l, i, new);
        let id = self.version();
        let r = (|| {
            let mut r = vec![];
            let titles: BTreeSet<(u32, u32)> = names.iter().map(|y| (y.0, y.1)).collect();
            let renamed = |x: &&(u32, u32, String)| !titles.contains(&(x.0, x.1));
            for (f, c, t) in v.iter().filter(renamed).chain(&names) {
                let (x, fmt) = self.read(l, i, *f, *c, t)?;
                let e = self.typed_look(l, i, (*f, *c), x.formula.as_deref().unwrap_or(""), fmt)?;
                r.push((*f, *c, Some(x), e));
            }
            for (f, c, x) in &extra {
                r.push((*f, *c, Some(Self::formula_at(l, i, *f, *c, x)), None));
            }
            let rows: Vec<u32> = r.iter().map(|x| x.0).collect();
            self.renaming = true;
            let x = self.change(l, i, r, focus);
            self.renaming = false;
            x?;
            self.heights(l, i, rows);
            Ok(())
        })();
        match r {
            Ok(()) => {
                let were: Vec<(u32, Range)> = old.iter().map(|t| (t.id, t.range)).collect();
                self.attach_tables(id, i, old);
                if self.version() != id {
                    self.tables_grown(l, i, &were);
                }
                Ok(())
            }
            Err(e) => {
                self.swap_tables(l, i, old);
                Err(e)
            }
        }
    }

    /// Writes the formulas that change with `f`, given the sheet and cell of each (the sheet is
    /// `usize::MAX` for defined names) and its text.
    fn rewrite_everywhere(&mut self, l: &mut Workbook, f: &dyn Fn(usize, (u32, u32), &str) -> Option<String>) -> R<()> {
        self.rewrite_formulas(l, false, f)
    }
    /// The same; with `every`, also those that have no brackets.
    fn rewrite_formulas(&mut self, l: &mut Workbook, every: bool, f: &dyn Fn(usize, (u32, u32), &str) -> Option<String>) -> R<()> {
        let mut all = vec![];
        for (j, h) in l.sheets.iter().enumerate() {
            let mut v = vec![];
            for (row, col, _) in &h.formulas {
                let Some(t) = h.formula(*row, *col as u32).filter(|t| every || t.contains('[')) else { continue };
                if let Some(n) = f(j, (*row, *col as u32), &t) {
                    v.push((*row, *col as u32, Some(Content::rewritten(n)), None));
                }
            }
            if !v.is_empty() {
                all.push((j, v));
            }
        }
        for j in 0..l.sheets.len() {
            // With thousands of tables and nothing to write in them, copying them for each one takes seconds.
            if !l.sheets[j].tables.iter().any(|t| t.calculated.iter().any(|x| x.is_some()) || t.totals_row.iter().any(|x| matches!(x, Total::Custom(_)))) {
                continue;
            }
            let mut v = l.sheets[j].tables.clone();
            let mut changed = false;
            for t in v.iter_mut() {
                let at = (t.range.f0 + t.header as u32, t.range.c0);
                for x in t.calculated.iter_mut().flatten() {
                    if let Some(n) = f(j, at, x) {
                        *x = n;
                        changed = true;
                    }
                }
                for x in t.totals_row.iter_mut() {
                    if let Total::Custom(y) = x {
                        if let Some(n) = f(j, (t.range.f1, t.range.c0), y) {
                            *y = n;
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                self.swap_tables(l, j, v);
            }
        }
        let names: Vec<Name> = l.names.iter().filter_map(|n| f(usize::MAX, (0, 0), &n.formula).map(|x| Name { formula: x, ..n.clone() })).collect();
        for n in names {
            self.write_names(l, Some(&(n.name.clone(), n.sheet)), Some(&n))?;
        }
        // What was before each change says it too.
        if let Some(t) = l.changes.as_mut().filter(|t| t.has_formulas()) {
            Arc::make_mut(t).reword(&|j, at, x| if every || x.contains('[') { f(j, at, x) } else { None });
        }
        self.put_rewritten(l, all)
    }
    /// Rewrites with `f` what names one of those tables and is not in a cell: validations, conditional
    /// formats, links, charts, and with `source` the pivot tables that take their data from it.
    fn rewrite_parts(&mut self, l: &mut Workbook, names: &[&str], f: &dyn Fn(&str) -> Option<String>, source: &dyn Fn(&mut Elem)) -> R<()> {
        // Letters with accents can be written as `&#241;`: when in doubt, look.
        let mentions = |s: &str| s.contains("&#") || names.iter().any(|n| tables::mentions(s, n));
        let fix = |root: &mut Elem| {
            let mut changed = false;
            root.walk_mut(&mut |e| {
                if crate::structure::has_formula(e) {
                    if let Some(n) = f(&e.text()) {
                        e.set_text(&n);
                        changed = true;
                    }
                }
                let k = match e.local() {
                    "cfvo" if e.attr("type").as_deref() == Some("formula") => "val",
                    "hyperlink" => "location",
                    _ => "",
                };
                if let Some(n) = e.attr(k).filter(|_| !k.is_empty()).and_then(|t| f(&t)) {
                    e.set_attr(k, &n);
                    changed = true;
                }
                if e.is("worksheetSource") && e.attr("ref").is_none() && e.attr("name").is_some_and(|n| names.iter().any(|x| n.eq_ignore_ascii_case(x))) {
                    source(e);
                    changed = true;
                }
            });
            changed
        };
        self.dump(l)?;
        let mut any = false;
        for part in self.parts.clone() {
            let s = crate::chunks::text(&self.package.part(&part).map_err(err)?).map_err(err)?;
            if !["dataValidation", "conditionalFormatting", "hyperlink"].iter().any(|x| s.contains(x)) || !mentions(&s) {
                continue;
            }
            let (n, changed) = crate::dump::around(&s, |a, _| Ok(fix(&mut a.root)), |x, _, o| {
                o.push_str(x);
                Ok(())
            })
            .map_err(err)?;
            if changed {
                self.package.set(&part, n.into_bytes());
                any = true;
            }
        }
        let parts: Vec<String> = self.package.names().filter(|n| n.ends_with(".xml") && (n.starts_with("xl/charts/chart") || n.starts_with("xl/pivotcache/pivotcachedefinition"))).map(String::from).collect();
        for part in parts {
            let b = self.package.part(&part).map_err(err)?;
            if !mentions(&String::from_utf8_lossy(&b)) {
                continue;
            }
            // One that is damaged stays as it came.
            let Ok(mut a) = Tree::read(&b) else { continue };
            if fix(&mut a.root) {
                self.package.set(&part, a.write());
                any = true;
            }
        }
        if any { self.reread(l) } else { Ok(()) }
    }
    /// Writes formulas that say the same in another way, also in the headers of tables.
    #[allow(clippy::type_complexity)]
    pub(crate) fn put_rewritten(&mut self, l: &mut Workbook, all: Vec<(usize, Vec<(u32, u32, Option<Content>, Option<u16>)>)>) -> R<()> {
        self.renaming = true;
        let r = self.change_unrecorded(l, all);
        self.renaming = false;
        r.map(|_| ())
    }

    /// Gives the columns of table `k` other names, all at once: two may take each other's. Whatever
    /// names them follows.
    fn rename_columns(&mut self, l: &mut Workbook, i: usize, k: usize, names: Vec<String>) -> R<()> {
        let t = l.sheets[i].tables[k].clone();
        let new: Vec<(String, String)> = t.columns.iter().zip(&names).filter(|(a, b)| a != b).map(|(a, b)| (a.clone(), b.clone())).collect();
        if new.is_empty() {
            return Ok(());
        }
        let mut v = l.sheets[i].tables.clone();
        v[k].columns = names;
        self.swap_tables(l, i, v);
        self.rewrite_everywhere(l, &|h, at, f| tables::renamed(f, &t, h == i && t.range.contains(at.0, at.1), &t.name, &new))
    }

    /// Table Design: name, style and what is shown.
    pub fn set_table(&mut self, l: &mut Workbook, i: usize, k: usize, x: &Settings) -> R<()> {
        let t = l.sheets.get(i).and_then(|h| h.tables.get(k)).cloned().ok_or("Esa tabla ya no existe")?;
        let name = x.name.trim().to_string();
        if name != t.name {
            if !tables::valid_name(&name) {
                return Err("El nombre de una tabla empieza por una letra o «_» y solo lleva letras, números, «_» y puntos".into());
            }
            if l.name_taken(&name, Some((i, k))) {
                return Err("Ya hay una tabla o un nombre que se llama así".into());
            }
        }
        if x.style.as_deref().is_some_and(|s| crate::table_styles::index(s).is_none() && t.style.as_deref() != Some(s)) {
            return Err("Ese estilo de tabla no existe".into());
        }
        self.whole(l, (i, t.range), |s, l| {
            if name != t.name {
                let mut v = l.sheets[i].tables.clone();
                v[k].name = name.clone();
                s.swap_tables(l, i, v);
                s.rewrite_formulas(l, true, &|_, _, f| tables::renamed(f, &t, false, &name, &[]))?;
            }
            if x.header != t.header {
                s.switch_header(l, i, k, x.header)?;
            }
            if x.totals != t.totals {
                s.switch_totals(l, i, k, x.totals)?;
            }
            let mut v = l.sheets[i].tables.clone();
            let n = &mut v[k];
            n.name = name.clone();
            n.style = x.style.clone();
            (n.banded_rows, n.banded_columns, n.first_column, n.last_column) = (x.banded_rows, x.banded_columns, x.first_column, x.last_column);
            let filtered = n.filter.as_ref().is_some_and(|g| g.active());
            // The buttons are in the header.
            n.filter = match (x.filter_buttons && x.header, n.filter.take()) {
                (true, Some(g)) => Some(g),
                (true, None) => Some(Filter::new(n.range)),
                (false, _) => None,
            };
            s.swap_tables(l, i, v);
            if filtered && !x.filter_buttons {
                s.show_table_rows(l, i, k);
            }
            if name != t.name {
                s.rewrite_parts(l, &[&t.name], &|f| tables::renamed(f, &t, false, &name, &[]), &|e| e.set_attr("name", &name))?;
            }
            Ok(())
        })
    }

    /// Table Design in one step: settings, the total of a column and a new range.
    pub fn change_table(&mut self, l: &mut Workbook, i: usize, k: usize, x: &Settings, total: Option<(usize, Total)>, range: Option<Range>) -> R<()> {
        let t = l.sheets.get(i).and_then(|h| h.tables.get(k)).cloned().ok_or("Esa tabla ya no existe")?;
        self.whole(l, (i, t.range), |s, l| {
            if let Some(r) = range {
                s.unrecorded(|s| s.resize_table(l, i, k, r))?;
            }
            s.unrecorded(|s| s.set_table(l, i, k, x))?;
            if let Some((j, y)) = total.filter(|_| x.totals) {
                if l.sheets[i].tables[k].totals_row.get(j).is_some_and(|z| *z != y) {
                    s.unrecorded(|s| s.set_total(l, i, k, j, y))?;
                }
            }
            Ok(())
        })
    }
    /// Puts the row with the names of the columns, in the empty row above the table or moving the
    /// table down, or removes it: the columns keep their names.
    fn switch_header(&mut self, l: &mut Workbook, i: usize, k: usize, on: bool) -> R<()> {
        let t = l.sheets[i].tables[k].clone();
        if on {
            let above = t.range.f0.checked_sub(1).map(|f| Range { f0: f, f1: f, ..t.range });
            let h = &l.sheets[i];
            let free = above.is_some_and(|r| !h.in_range(r).any(|(_, c)| c.kind != Kind::Blank || c.formula) && free_for(h, r, Some(k)));
            if !free {
                self.unrecorded(|s| s.insert_cells(l, i, Range { f1: t.range.f0, ..t.range }, Axis2::Rows))?;
            }
            let mut v = l.sheets[i].tables.clone();
            let n = &mut v[k];
            (n.header, n.range.f0) = (true, n.range.f0 - 1);
            let n = n.clone();
            self.swap_tables(l, i, v);
            let names = n.columns.iter().enumerate().map(|(j, c)| (n.range.f0, n.range.c0 + j as u32, text(c))).collect();
            self.put(l, i, names)?;
        } else {
            if t.filter.as_ref().is_some_and(|g| g.active()) {
                self.show_table_rows(l, i, k);
            }
            let row = Range { f1: t.range.f0, ..t.range };
            let gone = l.sheets[i].in_range(row).map(|(f, c)| (f, c.col as u32, Content::empty())).collect();
            self.put(l, i, gone)?;
            let mut v = l.sheets[i].tables.clone();
            let n = &mut v[k];
            (n.header, n.range.f0, n.filter) = (false, t.range.f0 + 1, None);
            self.swap_tables(l, i, v);
        }
        let mut start = l.named_rows(&t.name);
        if !start.is_empty() {
            let g = self.take_graph(l);
            start.extend(g.affected(l, &start));
            start.light_sort();
            start.dedup();
            self.graph = Some(g);
            self.recompute(l, &start, &mut vec![]);
        }
        Ok(())
    }
    /// Puts or removes the totals row: below the data, moving down what is under it.
    fn switch_totals(&mut self, l: &mut Workbook, i: usize, k: usize, on: bool) -> R<()> {
        let t = l.sheets[i].tables[k].clone();
        let r = t.range;
        if !on {
            let row = Range { f0: r.f1, ..r };
            let gone: Vec<(u32, u32, Content)> = l.sheets[i].in_range(row).map(|(f, c)| (f, c.col as u32, Content::empty())).collect();
            self.put(l, i, gone)?;
            let mut v = l.sheets[i].tables.clone();
            v[k].totals = false;
            v[k].range.f1 -= 1;
            self.swap_tables(l, i, v);
            return Ok(());
        }
        let below = r.f1 + 1;
        if below >= MAX_ROWS {
            return Err("No cabe una fila más en la hoja".into());
        }
        let band = Range { f0: below, f1: below, ..r };
        let h = &l.sheets[i];
        if h.in_range(band).any(|(_, c)| c.kind != Kind::Blank || c.formula) || !free_for(h, band, Some(k)) {
            self.unrecorded(|s| s.insert_cells(l, i, band, Axis2::Rows))?;
        }
        let mut v = l.sheets[i].tables.clone();
        let n = &mut v[k];
        n.totals = true;
        n.range.f1 = below;
        if n.totals_row.iter().all(|x| *x == Total::None) {
            n.totals_row = first_totals(&l.sheets[i], &t);
        }
        let n = n.clone();
        self.swap_tables(l, i, v);
        let cells = (0..n.columns.len()).filter_map(|j| self.total_cell(l, i, &n, j)).collect();
        self.put(l, i, cells)?;
        (0..n.columns.len()).try_for_each(|j| self.total_format(l, i, &n, j))
    }
    /// A total that is as its column, and not how many there are, has the number format of its numbers, if it
    /// has none of its own.
    fn total_format(&mut self, l: &mut Workbook, i: usize, t: &Table, j: usize) -> R<()> {
        use tables::Function::{Average, Max, Min, StdDev, Sum};
        let (f, c) = (t.range.f1, t.range.c0 + j as u32);
        let Total::Function(x) = t.totals_row[j] else { return Ok(()) };
        let own = l.styles.format(l.sheets[i].style(f, c));
        let Some(column) = column_format(l, i, t, c) else { return Ok(()) };
        // What some days are apart, or add up to, is a number and not a day of 1900.
        let days = matches!(x, StdDev | Sum) && crate::inherit::is_day_format(&ooxml::format::Format::parse(&column));
        // Hours add up to more than a day.
        let sum = crate::inherit::sum_code(&column);
        // How many there are are not euros: what a sum left there goes.
        let code = match matches!(x, Sum | Average | Max | Min | StdDev) && !days {
            true if x == Sum && (own.is_general() || own.code() == column && column != sum) => sum,
            true if own.is_general() => column,
            false if own.code() == column || own.code() == sum => "General".into(),
            _ => return Ok(()),
        };
        self.unrecorded(|s| s.style(l, i, Range::single(f, c), &|_, _| vec![crate::stylize::Restyle::Format(code.clone())]))
    }
    /// What goes into the totals row under column `j`.
    fn total_cell(&self, l: &Workbook, i: usize, t: &Table, j: usize) -> Option<(u32, u32, Content)> {
        let (f, c) = (t.range.f1, t.range.c0 + j as u32);
        Some(match &t.totals_row[j] {
            Total::None => (f, c, Content::empty()),
            Total::Label(s) => (f, c, text(s)),
            x => (f, c, Self::formula_at(l, i, f, c, &x.formula(&t.name, &t.columns[j])?)),
        })
    }
    /// What the totals row shows under a column of the table.
    pub fn set_total(&mut self, l: &mut Workbook, i: usize, k: usize, j: usize, x: Total) -> R<()> {
        let t = l.sheets.get(i).and_then(|h| h.tables.get(k)).cloned().ok_or("Esa tabla ya no existe")?;
        if j >= t.columns.len() {
            return Err("Esa columna no es de la tabla".into());
        }
        self.whole(l, (i, Range::single(t.range.f1, t.range.c0 + j as u32)), |s, l| {
            if !t.totals {
                s.switch_totals(l, i, k, true)?;
            }
            let mut v = l.sheets[i].tables.clone();
            v[k].totals_row[j] = x;
            let n = v[k].clone();
            s.swap_tables(l, i, v);
            let cell = s.total_cell(l, i, &n, j).into_iter().collect();
            s.put(l, i, cell)?;
            s.total_format(l, i, &n, j)
        })
    }

    /// Gives the table another range: its header stays in the same row.
    pub fn resize_table(&mut self, l: &mut Workbook, i: usize, k: usize, r: Range) -> R<()> {
        self.with_table_charts(l, i, |s, l| s.resize_only_table(l, i, k, r))
    }
    fn resize_only_table(&mut self, l: &mut Workbook, i: usize, k: usize, r: Range) -> R<()> {
        let t = l.sheets.get(i).and_then(|h| h.tables.get(k)).cloned().ok_or("Esa tabla ya no existe")?;
        if r.f0 != t.range.f0 {
            return Err("La primera fila de la tabla tiene que seguir en su sitio".into());
        }
        if areas::intersect(r, t.range).is_none() {
            return Err("El nuevo rango tiene que tocar la tabla".into());
        }
        if r.f1 < r.f0 + t.header as u32 + t.totals as u32 || r.f1 >= MAX_ROWS || r.c1 >= MAX_COLS {
            return Err("La tabla necesita su fila de títulos y al menos una de datos".into());
        }
        if !free_for(&l.sheets[i], r, Some(k)) {
            return Err("En ese rango hay otra tabla, una tabla dinámica o celdas combinadas".into());
        }
        if r == t.range {
            return Ok(());
        }
        self.whole(l, (i, r), |s, l| {
            if t.totals {
                s.switch_totals(l, i, k, false)?;
            }
            let t = l.sheets[i].tables[k].clone();
            let h = &l.sheets[i];
            let mut n = t.clone();
            (n.columns, n.column_ids, n.totals_row, n.calculated) = (vec![], vec![], vec![], vec![]);
            let mut id = t.free_id();
            let mut texts = vec![];
            for c in r.c0..=r.c1 {
                match (c >= t.range.c0 && c <= t.range.c1).then(|| (c - t.range.c0) as usize) {
                    Some(j) => {
                        texts.push(t.columns[j].clone());
                        n.column_ids.push(t.column_ids[j]);
                        n.totals_row.push(t.totals_row[j].clone());
                        n.calculated.push(t.calculated[j].clone());
                    }
                    None => {
                        texts.push(if t.header { l.visible(h, r.f0, c) } else { String::new() });
                        n.column_ids.push(id);
                        id += 1;
                        n.totals_row.push(Total::None);
                        n.calculated.push(None);
                    }
                }
            }
            n.columns = tables::column_names(texts, label("Columna"));
            let header: Vec<(u32, u32, Content)> = n.columns.iter().enumerate().filter(|(j, c)| t.header && l.sheets[i].cell(r.f0, r.c0 + *j as u32).is_none_or(|x| l.raw(h, x) != c.as_str())).map(|(j, c)| (r.f0, r.c0 + j as u32, text(c))).collect();
            n.range = Range { f1: r.f1 - t.totals as u32, ..r };
            if let Some(g) = &mut n.filter {
                g.range = n.range;
                g.move_columns(|c| (c >= r.c0 && c <= r.c1).then_some(c));
            }
            let mut v = l.sheets[i].tables.clone();
            v[k] = n;
            s.swap_tables(l, i, v);
            s.forget_area(l, i, t.id);
            s.put(l, i, header)?;
            if t.totals {
                s.switch_totals(l, i, k, true)?;
            }
            Ok(())
        })
    }
    /// Computes them, if writing something has not done it.
    pub(crate) fn recompute_resized(&mut self, l: &mut Workbook) {
        let mut what = self.take_resized(l);
        if what.is_empty() {
            return;
        }
        let g = self.take_graph(l);
        what.extend(g.affected(l, &what));
        what.light_sort();
        what.dedup();
        self.graph = Some(g);
        self.recompute(l, &what, &mut vec![]);
    }

    /// Turns the table into normal cells: its look stays as cell formats and its formulas get
    /// references to cells.
    pub fn table_to_range(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        let t = l.sheets.get(i).and_then(|h| h.tables.get(k)).cloned().ok_or("Esa tabla ya no existe")?;
        let sheet = l.sheets[i].name.clone();
        self.whole(l, (i, t.range), |s, l| {
            if t.filter.as_ref().is_some_and(|g| g.active()) {
                s.show_table_rows(l, i, k);
            }
            s.bake(l, i, &t, t.range, false)?;
            s.rewrite_formulas(l, true, &|h, at, f| tables::to_a1(f, &t, (h != i).then_some(sheet.as_str()), at, h == i && t.range.contains(at.0, at.1)))?;
            s.drop_part(l, i, &t)?;
            let mut v = l.sheets[i].tables.clone();
            v.remove(k);
            s.swap_tables(l, i, v);
            s.tidy_slicers(l)?;
            s.rewrite_parts(l, &[&t.name], &|f| tables::to_a1(f, &t, Some(&sheet), (0, 0), false), &|e| {
                e.remove_attr("name");
                e.set_attr("ref", &t.range.a1());
                e.set_attr("sheet", &sheet);
            })
        })
    }
    /// What names a table of the sheet `i`, which is going away, is `#REF!` in the others.
    pub(crate) fn lose_tables(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        let names: Vec<String> = l.sheets[i].tables.iter().map(|t| t.name.clone()).collect();
        if names.is_empty() {
            return Ok(());
        }
        let low: crate::structure::Names = names.iter().map(|n| n.to_lowercase()).collect();
        let gone = |f: &str| crate::structure::uses(f, &low).then(|| tables::without(f, &|n| low.contains(&n.to_lowercase()))).flatten();
        self.rewrite_formulas(l, true, &|h, _, f| if h == i { None } else { gone(f) })?;
        self.rewrite_parts(l, &names.iter().map(|n| &**n).collect::<Vec<_>>(), &gone, &|_| ())
    }
    /// Removes the part of a table and what points to it.
    fn drop_part(&mut self, l: &mut Workbook, i: usize, t: &Table) -> R<()> {
        self.forget_area(l, i, t.id);
        let sheet = self.parts[i].clone();
        // Whatever kind they say they are: all of those that point to it go with the part.
        let rels: Vec<String> = self.package.relationships(&sheet).into_iter().filter(|(_, r)| r.target.eq_ignore_ascii_case(&t.part)).map(|x| x.0).collect();
        if !rels.is_empty() {
            self.tail(l, i, |a, _| {
                if let Some(p) = a.root.child_mut("tableParts") {
                    p.children.retain(|x| !matches!(x, Child::E(e) if e.attr("r:id").or_else(|| e.attr("id")).is_some_and(|i| rels.iter().any(|r| *r == *i))));
                    let n = p.elems().count();
                    p.set_attr("count", &n.to_string());
                    if n == 0 {
                        a.root.remove("tableParts");
                    }
                }
                Ok(())
            })?;
        }
        crate::structure::remove_part(&mut self.package, &sheet, &t.part).map_err(err)
    }
    /// The look of the table's style as formats of its cells, those of `r`. With `mark`, each new
    /// format says the one the cell had.
    pub(crate) fn bake(&mut self, l: &mut Workbook, i: usize, t: &Table, r: Range, mark: bool) -> R<()> {
        let Some(name) = t.style.as_deref() else { return Ok(()) };
        let own = l.styles.own_style(name).cloned();
        if crate::table_styles::index(name).is_none() && own.is_none() {
            return Ok(());
        }
        let mut styles = crate::styles::Styles::basic(l.styles.theme.clone());
        styles.own_styles = own.into_iter().collect();
        self.bake_look(l, i, r, mark, &|f, c| crate::table_styles::look(t, &styles, f, c))
    }
    /// The same with the look of each cell said by a function.
    pub(crate) fn bake_look(&mut self, l: &mut Workbook, i: usize, r: Range, mark: bool, look: &dyn Fn(u32, u32) -> Option<crate::table_styles::Look>) -> R<()> {
        let mut memo = crate::edit::Memo::new();
        self.unrecorded(|s| {
            s.style_with(l, i, r, &mut |s, l, base, f, c| {
                let Some(x) = look(f, c) else { return Ok(base) };
                let st = l.styles.style(base);
                let font = l.styles.fonts.get(st.font as usize);
                let border = l.styles.border(st);
                let mut v = vec![];
                if st.fill.is_none() && x.fill.is_some() {
                    v.push(crate::Restyle::Fill(x.fill));
                }
                if font.is_none_or(|f| f.color.is_none_or(|c| c == 0)) && x.color.is_some() {
                    v.push(crate::Restyle::Color(x.color));
                }
                if x.bold && font.is_none_or(|f| !f.bold) {
                    v.push(crate::Restyle::Bold(true));
                }
                use crate::BorderSide::*;
                for ((side, own), new) in [(Left, &border.left), (Right, &border.right), (Up, &border.up), (Down, &border.bottom)].into_iter().zip(x.borders) {
                    if own.is_none() && new.is_some() {
                        v.push(crate::Restyle::Border(side, new));
                    }
                }
                if v.is_empty() {
                    return Ok(base);
                }
                let new = s.restyled(l, &mut memo, base, v)?;
                if mark { s.marked(l, &mut memo, new, base) } else { Ok(new) }
            })
        })
    }
    /// Shows the rows the table's filter hid and leaves it without criteria.
    fn show_table_rows(&mut self, l: &mut Workbook, i: usize, k: usize) {
        let Some(t) = l.sheets[i].tables.get(k).cloned() else { return };
        let mut v = l.sheets[i].tables.clone();
        if let Some(g) = &mut v[k].filter {
            g.clear();
        }
        self.swap_tables(l, i, v);
        self.shown_or_hidden(l, i, (t.range.f0 + 1, t.range.f1), &|_| true);
    }
    /// Shows only some values of a column of table `k`, or all of them.
    pub fn filter_table_values(&mut self, l: &mut Workbook, i: usize, k: usize, col: u32, show: Option<Vec<String>>) -> R<()> {
        self.filter_table(l, i, k, col, show.map(|v| Criterion::Values(v.iter().map(|t| t.trim().to_lowercase()).collect())))
    }
    /// Shows only the rows of table `k` whose cell in that column has that background or letter
    /// colour.
    pub fn filter_table_color(&mut self, l: &mut Workbook, i: usize, k: usize, col: u32, background: bool, color: Option<ooxml::theme::Color>) -> R<()> {
        let r = l.sheets.get(i).and_then(|h| h.tables.get(k)).ok_or("Esa tabla ya no existe")?.range;
        self.whole(l, (i, Range { f1: r.f0, ..r }), |s, l| {
            let dxf = s.with_dxfs(l, |t| t.filter_dxf(color))?;
            s.unrecorded(|s| s.filter_table(l, i, k, col, Some(Criterion::Color { background, color, dxf })))
        })
    }
    /// Filters a column of table `k` by a criterion, or shows all of it.
    pub fn filter_table(&mut self, l: &mut Workbook, i: usize, k: usize, col: u32, x: Option<Criterion>) -> R<()> {
        let t = l.sheets.get(i).and_then(|h| h.tables.get(k)).cloned().ok_or("Esa tabla ya no existe")?;
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::Filter)?;
        let Some(mut g) = t.filter.clone() else { return Err("La tabla no tiene botones de filtro".into()) };
        if col < g.range.c0 || col > g.range.c1 {
            return Err("Esa columna está fuera de la tabla".into());
        }
        match &x {
            Some(Criterion::Conditions { list, .. }) if list.is_empty() || list.len() > 2 => return Err("Un filtro lleva una o dos condiciones".into()),
            Some(Criterion::Other) => return Err("Ese filtro no se sabe aplicar a una tabla".into()),
            _ => {}
        }
        match x {
            Some(x) => g.criteria.insert(col, x),
            None => g.criteria.remove(&col),
        };
        if g.criteria.values().any(|x| matches!(x, Criterion::Other)) {
            return Err("Hay otra columna con un filtro especial que aquí no se sabe aplicar".into());
        }
        self.set_table_filter(l, i, k, g)
    }
    /// Gives a table that filter, and shows the rows it lets through.
    pub(crate) fn set_table_filter(&mut self, l: &mut Workbook, i: usize, k: usize, mut g: Filter) -> R<()> {
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::Filter)?;
        let r = l.sheets[i].tables.get(k).ok_or("Esa tabla ya no existe")?.range;
        l.date_quick_filters(&l.sheets[i], &mut g, r.f1);
        self.whole(l, (i, Range { f1: r.f0, ..r }), |s, l| {
            let mut v = l.sheets[i].tables.clone();
            v[k].filter = Some(g.clone());
            s.swap_tables(l, i, v);
            let (a, b, show) = l.shown_rows(i, Some(&g), g.range);
            s.shown_or_hidden(l, i, (a, b), &|f| show[(f - a) as usize]);
            Ok(())
        })
    }
}

/// A table after inserting (positive `n`) or deleting columns of its sheet from `en` on, when
/// that cuts it.
struct Cut {
    table: Table,
    /// Places in the table of its new columns.
    new: Vec<usize>,
    /// A deleted column was filtered: other rows are shown now.
    refilter: bool,
}
/// Whether inserting or deleting columns there changes the columns of `r`.
pub(crate) fn cuts(r: Range, en: u32, n: i64) -> bool {
    if n > 0 { en > r.c0 && en <= r.c1 } else { r.c0 < en + n.unsigned_abs() as u32 && r.c1 >= en }
}
/// The table afterwards; `None` if nothing of it is left.
fn cut(t: &Table, en: u32, n: i64) -> Option<Cut> {
    let k = n.unsigned_abs() as u32;
    let mut x = t.clone();
    (x.columns, x.column_ids, x.totals_row, x.calculated) = (vec![], vec![], vec![], vec![]);
    let (mut new, mut id) = (vec![], t.free_id());
    for (j, c) in (t.range.c0..=t.range.c1).enumerate() {
        if n > 0 && c == en {
            for _ in 0..k {
                new.push(x.columns.len());
                x.columns.push(String::new());
                x.column_ids.push(id);
                x.totals_row.push(Total::None);
                x.calculated.push(None);
                id += 1;
            }
        }
        if n < 0 && c >= en && c < en + k {
            continue;
        }
        x.columns.push(t.columns[j].clone());
        x.column_ids.push(t.column_ids[j]);
        x.totals_row.push(t.totals_row[j].clone());
        x.calculated.push(t.calculated[j].clone());
    }
    if x.columns.is_empty() {
        return None;
    }
    if !new.is_empty() {
        let names = tables::column_names(x.columns.clone(), label("Columna"));
        new.iter().for_each(|j| x.columns[*j] = names[*j].clone());
    }
    let c0 = if n < 0 { t.range.c0.min(en) } else { t.range.c0 };
    x.range = Range { c0, c1: c0 + x.columns.len() as u32 - 1, ..t.range };
    let mut refilter = false;
    if let Some(g) = &mut x.filter {
        g.range = Range { c0: x.range.c0, c1: x.range.c1, ..g.range };
        refilter = g.move_columns(|c| match n > 0 {
            true => Some(if c >= en { c + k } else { c }),
            false if c >= en && c < en + k => None,
            false => Some(if c >= en { c - k } else { c }),
        });
    }
    Some(Cut { table: x, new, refilter })
}

impl Editor {
    /// Runs `f`, which inserts or deletes whole columns of sheet `i` and reads the workbook again,
    /// taking along the tables those columns cut: columns, names, totals, filters and formulas.
    pub(crate) fn cutting_tables(&mut self, l: &mut Workbook, i: usize, en: u32, n: i64, f: impl FnOnce(&mut Editor, &mut Workbook) -> R<()>) -> R<()> {
        let mut gone = vec![];
        for (k, t) in l.sheets[i].tables.clone().iter().enumerate().filter(|(_, t)| cuts(t.range, en, n)) {
            if t.filter.as_ref().is_some_and(|g| g.criteria.values().any(|x| matches!(x, Criterion::Other))) {
                return Err("La tabla tiene un filtro que aquí no se sabe mover: quítalo antes".into());
            }
            if n < 0 {
                let out = |j: usize| (en..en + n.unsigned_abs() as u32).contains(&(t.range.c0 + j as u32));
                self.rewrite_formulas(l, true, &|h, at, f| tables::without_columns(f, t, h == i && t.range.contains(at.0, at.1), &out))?;
                if (0..t.columns.len()).all(out) {
                    self.show_table_rows(l, i, k);
                    gone.push(t.part.clone());
                }
            }
        }
        for part in &gone {
            let Some(k) = l.sheets[i].tables.iter().position(|t| t.part == *part) else { continue };
            let t = l.sheets[i].tables[k].clone();
            self.drop_part(l, i, &t)?;
            let mut v = l.sheets[i].tables.clone();
            v.remove(k);
            self.swap_tables(l, i, v);
        }
        let sheet = l.sheets[i].name.clone();
        let op = crate::structure::Op::Shift { axis: Axis2::Columns, en, n };
        let mut after: Vec<Cut> = l.sheets[i].tables.iter().filter(|t| cuts(t.range, en, n)).filter_map(|t| cut(t, en, n)).collect();
        for x in &mut after {
            // The references to cells of its formulas move like those of any other.
            let fix = |f: &mut String| {
                if let Some(y) = crate::structure::fix(f, true, &sheet, &op) {
                    *f = y;
                }
            };
            x.table.calculated.iter_mut().flatten().for_each(fix);
            x.table.totals_row.iter_mut().for_each(|y| if let Total::Custom(f) = y { fix(f) });
        }
        self.cut = after.iter().map(|x| x.table.clone()).collect();
        let r = f(self, l);
        self.cut.clear();
        r?;
        for x in after {
            let Some(k) = l.sheets[i].tables.iter().position(|t| t.part == x.table.part) else { continue };
            let t = &l.sheets[i].tables[k];
            if t.header && !x.new.is_empty() {
                let v = x.new.iter().map(|j| (t.range.f0, t.range.c0 + *j as u32, text(&t.columns[*j]))).collect();
                self.put(l, i, v)?;
            }
            if x.refilter {
                let g = l.sheets[i].tables[k].filter.clone();
                if let Some(g) = g {
                    let (a, b, show) = l.shown_rows(i, Some(&g), g.range);
                    self.shown_or_hidden(l, i, (a, b), &|f| show[(f - a) as usize]);
                }
            }
        }
        Ok(())
    }
    /// The parts of the tables being cut, with their columns as they are left.
    pub(crate) fn write_cut(&mut self) -> R<()> {
        for t in std::mem::take(&mut self.cut) {
            let mut a = Tree::read(&self.package.part(&t.part).map_err(err)?).map_err(err)?;
            tables::write(&mut a, &t);
            self.package.set(&t.part, a.write());
        }
        Ok(())
    }
}

/// The tables after typing `v`, the formulas their new rows get and the names their new columns
/// get in the header; `None` if none grows.
#[allow(clippy::type_complexity)]
fn grow(l: &Workbook, h: &Sheet, v: &[(u32, u32, String)]) -> Option<(Vec<Table>, Vec<(u32, u32, String)>, Vec<(u32, u32, String)>)> {
    let filled: BTreeSet<(u32, u32)> = v.iter().filter(|x| !x.2.trim().is_empty()).map(|x| (x.0, x.1)).collect();
    if filled.is_empty() {
        return None;
    }
    let near = |t: &Table| filled.iter().any(|p| p.0 + 1 >= t.range.f0 && p.0 <= t.range.f1 + 1 && p.1 + 1 >= t.range.c0 && p.1 <= t.range.c1 + 1);
    if !h.tables.iter().any(near) {
        return None;
    }
    let mut out = h.tables.clone();
    let (mut extra, mut names) = (vec![], vec![]);
    let mut changed = false;
    for k in 0..out.len() {
        let t = out[k].clone();
        let mut n = t.clone();
        if !t.totals {
            let mut f1 = t.range.f1;
            while f1 + 1 < MAX_ROWS && (t.range.c0..=t.range.c1).any(|c| filled.contains(&(f1 + 1, c))) {
                f1 += 1;
            }
            if f1 > t.range.f1 && free_for(h, Range { f0: t.range.f1 + 1, f1, ..t.range }, Some(k)) {
                extra.extend(crate::tables_rows::formulas(h, &t, (t.range.f1 + 1, f1), &|f, c| filled.contains(&(f, c))));
                n.range.f1 = f1;
            }
        }
        let mut c1 = t.range.c1;
        while c1 + 1 < MAX_COLS && (t.range.f0..=n.range.f1).any(|f| filled.contains(&(f, c1 + 1))) {
            c1 += 1;
        }
        if c1 > t.range.c1 && free_for(h, Range { c0: t.range.c1 + 1, c1, ..n.range }, Some(k)) {
            // All at once: a whole row typed next to the table gives it as many columns as a sheet has.
            let title: HashMap<u32, &str> = if t.header { v.iter().rev().filter(|x| x.0 == t.range.f0).map(|x| (x.1, x.2.trim_start_matches('\''))).collect() } else { HashMap::new() };
            let mut all = n.columns.clone();
            all.extend((t.range.c1 + 1..=c1).map(|c| title.get(&c).map_or_else(|| if t.header { l.visible(h, t.range.f0, c) } else { String::new() }, |x| x.to_string())));
            let id = n.free_id();
            for (k, (c, name)) in (t.range.c1 + 1..=c1).zip(tables::column_names(all, label("Columna")).into_iter().skip(t.columns.len())).enumerate() {
                // What is typed may be read as a number or a date: a header is a text.
                if title.contains_key(&c) || t.header && h.cell(t.range.f0, c).is_none_or(|x| !matches!(x.kind, Kind::SharedStr | Kind::Inline) || x.formula || l.raw(h, x) != name) {
                    names.push((t.range.f0, c, format!("'{name}")));
                }
                n.column_ids.push(id.saturating_add(k as u32));
                n.columns.push(name);
                n.totals_row.push(Total::None);
                n.calculated.push(None);
            }
            n.range.c1 = c1;
        }
        if n.range != t.range {
            if let Some(g) = &mut n.filter {
                g.range = Range { f1: n.range.f1 - n.totals as u32, ..n.range };
            }
            out[k] = n;
            changed = true;
        }
    }
    // The name typed into the new header is replaced by the one it gets.
    changed.then_some((out, extra, names))
}

/// What the totals row of a table shows when it has never had one: how much its last column adds up to, or how
/// many there are in it.
pub fn first_totals(h: &Sheet, t: &Table) -> Vec<Total> {
    let mut v = vec![Total::None; t.columns.len()];
    let r = t.range;
    let numbers = h.in_range(Range { f0: r.f0 + t.header as u32, c0: r.c1, ..r }).any(|(_, c)| c.kind == Kind::Num);
    if let Some(x) = v.first_mut().filter(|_| t.columns.len() > 1) {
        *x = Total::Label(label("Total").to_string());
    }
    if let Some(x) = v.last_mut() {
        *x = Total::Function(if numbers { tables::Function::Sum } else { tables::Function::Count });
    }
    v
}
/// The number format of a column of a table: that of its last number with one, with as many decimals as the one
/// that shows the most of those that are otherwise the same. «97000 €» may be under «95.000,50 €».
fn column_format(l: &Workbook, i: usize, t: &Table, c: u32) -> Option<String> {
    let h = &l.sheets[i];
    let last = t.range.f1.saturating_sub(1);
    let mut rows: HashMap<u16, u32> = HashMap::new();
    for (f, x) in h.in_range(Range { f0: t.range.f0 + t.header as u32, c0: c, f1: last, c1: c }).filter(|x| x.1.kind == Kind::Num) {
        rows.insert(x.style, f);
    }
    // By where each was last.
    let mut styles: Vec<u16> = rows.keys().copied().collect();
    styles.light_sort_by_key(|s| rows[s]);
    let of = |s: u16| Some(l.styles.format(s)).filter(|f| !f.is_general() && !f.is_text());
    let Some(base) = styles.iter().rev().find_map(|s| of(*s)) else { return of(h.style(last, c)).map(|f| f.code().to_string()) };
    let whole = |code: &str| {
        let (mut code, mut n) = (code.to_string(), 0);
        loop {
            let less = crate::stylize::with_decimals(&code, -1);
            if less == code || n == 30 {
                return (code, n);
            }
            (code, n) = (less, n + 1);
        }
    };
    let (alike, n) = whole(base.code());
    let mut best = (n, base.code());
    if !base.is_date() {
        // A column has a few; a file made on purpose, thousands.
        for f in styles.iter().rev().filter_map(|s| of(*s)).take(64) {
            let (other, n) = whole(f.code());
            if other == alike && n > best.0 {
                best = (n, f.code());
            }
        }
    }
    Some(best.1.to_string())
}

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tests;
