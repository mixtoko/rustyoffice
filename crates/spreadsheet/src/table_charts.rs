//! Charts and sparklines whose data is whole columns of a table: as in Excel, they get longer and
//! shorter with it. Those of only some of its rows stay as they are.
use crate::chart_place::ChartAt;
use crate::edit::{err, Editor, R};
use crate::tables_edit::free_for;
use crate::edit::Content;
use crate::{letters, Kind, Range, Sheet, Table, Workbook};
use ooxml::chart::modern;
use ooxml::light_sort::LightSort as _;
use ooxml::tree::{Elem, Tree};
use ooxml::xml::Node;
use std::sync::Arc;

/// What has data: the parts of the charts, and the sheets of the sparklines.
enum Place {
    Chart(String),
    Sparklines(usize),
}
/// A place with, in the order of the file, how many references it has and which are whole columns
/// of a table, with its identifier.
pub(crate) struct Linked {
    place: Place,
    count: usize,
    of: Vec<(usize, u32)>,
}

/// The table of sheet `i` that has these cells as whole columns; `own` is the sheet they are in if
/// they name none.
fn table_of(l: &Workbook, i: usize, own: usize, f: &str) -> Option<u32> {
    let r = Range::read(f)?;
    let h = &l.sheets[i];
    let t = h.tables.iter().find(|t| t.data() == Some((r.f0, r.f1)) && t.range.c0 <= r.c0 && r.c1 <= t.range.c1)?;
    let here = match f.rsplit_once('!') {
        Some((s, _)) => l.sheet_index(&crate::parse::sheet_name(&format!("{s}!"))) == Some(i),
        None => own == i,
    };
    here.then_some(t.id)
}
/// Whether what is pasted from there on may go on below the table.
fn below(t: &Table, r: Range) -> bool {
    !t.totals && t.range.f0 < r.f0 && r.f0 <= t.range.f1 + 1 && t.range.c0 <= r.c0 && r.c0 <= t.range.c1
}
/// The references to the data of a chart, not those of its names.
fn refs<'a>(e: &'a mut Elem, inside: bool, o: &mut Vec<&'a mut Elem>) {
    if e.is("f") {
        if inside && e.elems().next().is_none() {
            o.push(e);
        }
        return;
    }
    let inside = inside || matches!(e.local(), "cat" | "val" | "xVal" | "yVal" | "bubbleSize" | "plus" | "minus" | "datalabelsRange" | "strDim" | "numDim");
    e.elems_mut().for_each(|x| refs(x, inside, o));
}
/// Those of the sparklines of a sheet.
fn spark_refs<'a>(e: &'a mut Elem, inside: bool, o: &mut Vec<&'a mut Elem>) {
    if inside && e.is("f") {
        return o.push(e);
    }
    let inside = inside || e.is("sparkline");
    e.elems_mut().for_each(|x| spark_refs(x, inside, o));
}
/// The same with the rows that the table has now.
fn resized(l: &Workbook, i: usize, id: u32, f: &str) -> Option<String> {
    let r = Range::read(f)?;
    let (f0, f1) = l.sheets[i].tables.iter().find(|t| t.id == id)?.data()?;
    if (r.f0, r.f1) == (f0, f1) {
        return None;
    }
    let (sheet, cells) = f.rsplit_once('!').map_or((None, f), |(s, c)| (Some(s), c));
    let n = Range { f0, f1, ..r };
    let cells = if cells.contains('$') { format!("${}${}:${}${}", letters(n.c0), n.f0 + 1, letters(n.c1), n.f1 + 1) } else { n.a1() };
    Some(sheet.map_or(cells.clone(), |s| format!("{s}!{cells}")))
}

impl Editor {
    /// The charts and sparklines of the book with whole columns of the tables of sheet `i`.
    pub(crate) fn linked_to_tables(&mut self, l: &Workbook, i: usize) -> R<Vec<Linked>> {
        let mut o: Vec<Linked> = vec![];
        if l.sheets[i].tables.is_empty() || self.is_csv() {
            return Ok(o);
        }
        for (j, h) in l.sheets.iter().enumerate() {
            let named = |f: &Option<String>| f.as_deref().is_some_and(|f| table_of(l, i, j, l.chart_ref(f)).is_some());
            let at: Vec<ChartAt> = h.charts().filter(|(_, g)| g.pivot.is_none() && g.series().any(|s| s.refs[1..].iter().chain([&s.size_ref, &s.label_ref]).any(named))).map(|x| x.0).collect();
            if !at.is_empty() {
                for part in self.chart_parts(l, j, &at)?.into_iter().flatten() {
                    if o.iter().any(|x| matches!(&x.place, Place::Chart(p) if *p == part)) {
                        continue;
                    }
                    let b = self.package.part(&part).map_err(err)?;
                    // One that is damaged stays as it came.
                    let Ok(mut a) = Tree::read(&l.chart_cells(&b).0) else { continue };
                    let mut v = vec![];
                    refs(&mut a.root, false, &mut v);
                    let of = v.iter().enumerate().filter_map(|(k, e)| Some((k, table_of(l, i, j, e.text().trim())?))).collect();
                    o.push(Linked { place: Place::Chart(part), count: v.len(), of });
                }
            }
            let of: Vec<(usize, u32)> = h.sparklines.iter().enumerate().filter_map(|(k, s)| {
                let here = s.sheet.as_ref().map_or(j == i, |n| l.sheet_index(n) == Some(i));
                Some((k, table_of(l, i, i, &s.data.a1()).filter(|_| here)?))
            }).collect();
            if !of.is_empty() {
                o.push(Linked { place: Place::Sparklines(j), count: h.sparklines.len(), of });
            }
        }
        o.retain(|x| !x.of.is_empty());
        Ok(o)
    }
    /// They take the rows that the tables have after a change.
    pub(crate) fn follow_tables(&mut self, l: &mut Workbook, i: usize, v: Vec<Linked>) -> R<()> {
        let mut charts = vec![];
        let mut sheets = vec![];
        for x in &v {
            match &x.place {
                Place::Chart(part) => {
                    let Ok(b) = self.package.part(part) else { continue };
                    let (plain, names) = l.chart_cells(&b);
                    let Ok(mut a) = Tree::read(&plain) else { continue };
                    let mut all = vec![];
                    refs(&mut a.root, false, &mut all);
                    if all.len() != x.count {
                        continue;
                    }
                    let mut any = false;
                    for (k, id) in &x.of {
                        if let Some(n) = resized(l, i, *id, all[*k].text().trim()) {
                            all[*k].set_text(&n);
                            any = true;
                        }
                    }
                    if any {
                        let n = a.write();
                        charts.push((part.clone(), if names.is_empty() { n } else { modern::with_names(n, &names).map_err(err)? }));
                    }
                }
                Place::Sparklines(j) => {
                    let h = &l.sheets[*j];
                    if h.sparklines.len() == x.count && x.of.iter().any(|(k, id)| resized(l, i, *id, &h.sparklines[*k].data.a1()).is_some()) {
                        sheets.push((*j, x));
                    }
                }
            }
        }
        if charts.is_empty() && sheets.is_empty() {
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            // Several frames may show the same part.
            let mut shown = vec![];
            if !charts.is_empty() {
                for j in 0..l.sheets.len() {
                    let at: Vec<ChartAt> = l.sheets[j].charts().map(|x| x.0).collect();
                    if !at.is_empty() {
                        shown.extend(s.chart_parts(l, j, &at)?.into_iter().zip(at).filter_map(|(p, at)| Some((j, at, p?))));
                    }
                }
            }
            for (part, b) in charts {
                let b = crate::chart_caches::with_values(l, b);
                let new = Arc::new(ooxml::chart::read(&Node::read_chart(&l.chart_cells(&b).0).map_err(err)?, &l.styles.theme));
                s.package.set(&part, b);
                for (j, at, _) in shown.iter().filter(|x| x.2 == part) {
                    Arc::make_mut(&mut l.sheets[*j]).put_chart(*at, new.clone());
                }
            }
            for (j, x) in sheets {
                let tables = l.clone();
                let n = s.tail(l, j, |a, _| {
                    let mut all = vec![];
                    spark_refs(&mut a.root, false, &mut all);
                    let same = all.len() == x.count;
                    for (k, id) in x.of.iter().filter(|_| same) {
                        if let Some(n) = resized(&tables, i, *id, all[*k].text().trim()) {
                            all[*k].set_text(&n);
                        }
                    }
                    Ok(a.root.child("extLst").map(|e| e.to_node()))
                })?;
                let v = n.map(|n| crate::sparklines::read(&n, &|c| l.styles.color(c))).unwrap_or_default();
                Arc::make_mut(&mut l.sheets[j]).sparklines = v;
            }
            Ok(())
        })
    }
    /// A change that may give or take rows from the tables of sheet `i`, and what follows, in one step.
    pub(crate) fn with_table_charts<T>(&mut self, l: &mut Workbook, i: usize, f: impl FnOnce(&mut Editor, &mut Workbook) -> R<T>) -> R<T> {
        let v = if l.sheets.len() > i { self.linked_to_tables(l, i)? } else { vec![] };
        if v.is_empty() {
            return f(self, l);
        }
        self.joined(l, |s, l| {
            let r = f(s, l)?;
            s.follow_tables(l, i, v)?;
            Ok(r)
        })
    }
    /// What is pasted in the last rows of a table, or right below it, makes it longer. All in one step.
    pub(crate) fn pasted_in_tables(&mut self, l: &mut Workbook, i: usize, en: Range, paste: impl FnOnce(&mut Editor, &mut Workbook) -> R<Range>) -> R<Range> {
        if l.sheets.get(i).is_none_or(|h| !h.tables.iter().any(|t| below(t, en))) {
            return paste(self, l);
        }
        self.with_table_charts(l, i, |s, l| {
            s.joined(l, |s, l| {
                let r = paste(s, l)?;
                s.take_in_pasted(l, i, r)?;
                Ok(r)
            })
        })
    }
    /// The table of what has just been pasted takes its rows in, with the formulas of its columns
    /// where nothing came.
    fn take_in_pasted(&mut self, l: &mut Workbook, i: usize, dest: Range) -> R<()> {
        let h: Arc<Sheet> = l.sheets[i].clone();
        let Some(k) = h.tables.iter().position(|t| below(t, dest) && dest.f1 > t.range.f1 && dest.c1 <= t.range.c1) else { return Ok(()) };
        let t = &h.tables[k];
        let Some(f1) = h.in_range(dest).filter(|x| x.1.kind != Kind::Blank || x.1.formula).map(|x| x.0).max() else { return Ok(()) };
        let new = Range { f0: t.range.f1 + 1, f1, ..t.range };
        if f1 < new.f0 || h.protected || !free_for(&h, new, Some(k)) {
            return Ok(());
        }
        let extra = crate::tables_rows::formulas(&h, t, (new.f0, f1), &|f, c| dest.contains(f, c));
        let mut all = h.tables.clone();
        all[k].range.f1 = f1;
        if let Some(g) = &mut all[k].filter {
            g.range.f1 = f1;
        }
        // What has come is read as part of the table by whoever uses its columns.
        let come: Vec<(usize, u32, u32)> = h.in_range(Range { f0: new.f0, ..dest }).map(|(f, x)| (i, f, x.col as u32)).collect();
        drop(h);
        let v: Vec<(u32, u32, Option<Content>, Option<u16>)> = extra.into_iter().map(|(f, c, x)| (f, c, Some(Self::formula_at(l, i, f, c, &x)), None)).collect();
        let old = self.swap_tables(l, i, all);
        let were: Vec<(u32, Range)> = old.iter().map(|t| (t.id, t.range)).collect();
        self.record_tables(i, old, new);
        self.tables_grown(l, i, &were);
        if !v.is_empty() {
            self.change(l, i, v, new)?;
        }
        let g = self.take_graph(l);
        let resized = self.take_resized(l);
        let mut who = g.affected(l, &[come, resized.clone()].concat());
        who.extend(resized);
        who.light_sort();
        who.dedup();
        self.leave_graph(g);
        let mut photos = vec![];
        self.recompute(l, &who, &mut photos);
        self.record_cells(photos, (i, new));
        Ok(())
    }
}

#[cfg(test)]
#[path = "table_charts_tests.rs"]
mod tests;
