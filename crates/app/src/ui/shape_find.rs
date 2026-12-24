//! Finding and replacing in a workbook: in its cells and in the texts of its shapes, that are results
//! as any other. The one it is at is seen chosen, in its cell or in its text.
use super::*;
use ::spreadsheet::protection::Permission;
use ::spreadsheet::shape_words::InShape;
use crate::sheet_view::hits::Hit;
use std::collections::BTreeMap;

type Shapes = Vec<(InShape, String)>;

impl App {
    /// The results of a search: those of the cells, and with them those of the shapes.
    pub(super) fn sheet_hits(&mut self, cells: Vec<(usize, u32, u32)>, master: Option<&search::Pattern>) {
        let Some(View::Sheet(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let shapes = master.map(|p| v.found_in_shapes(p, &mut self.fonts)).unwrap_or_default();
        v.set_hits(cells, shapes);
        self.show_shape_hit();
    }
    pub(super) fn next_sheet_hit(&mut self, d: i32) {
        // What was written in the last one is kept, and may not be a result any more.
        if !self.leave_shape_text() {
            return;
        }
        if let Some(v) = self.sheet_view() {
            v.next(d);
        }
        self.show_shape_hit();
    }
    fn show_shape_hit(&mut self) {
        let hit = self.sheet_view().filter(|v| v.is_here()).and_then(|v| v.current_hit());
        if let Some(Hit::Shape(x)) = hit {
            self.show_in_shape(&x);
        }
    }
    /// Changes the result it is at, or all of them.
    pub(super) fn sheet_replace(&mut self, a: &str, look: &search::Format, all: bool) {
        if !self.leave_shape_text() {
            return;
        }
        // With a look and no text, only the look changes.
        let only_look = a.is_empty() && !look.empty();
        let Some(master) = self.master() else { return };
        let Some(v) = self.sheet_view() else { return };
        // One in another sheet is seen before it is changed.
        if !all && v.hit_count() > 0 && !v.is_here() {
            return self.next_sheet_hit(1);
        }
        let place = v.current_hit();
        let (positions, shapes) = match place {
            _ if all => (v.matches.clone(), v.in_shapes.clone()),
            Some(Hit::Cell(i, f, c)) => (vec![(i, f, c)], vec![]),
            Some(Hit::Shape(x)) => (vec![], vec![x]),
            None => (vec![], vec![]),
        };
        let total = positions.len() + shapes.len();
        let item = |i: usize, f: u32, c: u32| -> Option<super::rich_text::Replaced> {
            let h = v.workbook.sheets.get(i)?;
            if only_look {
                return Some((f, c, None));
            }
            if super::arrays::filled(h, f, c) {
                return None;
            }
            let t = v.workbook.edit_text(h, f, c);
            // With nothing written to look for, all of the cell.
            let (n, k) = if master.no_text() { (a.to_string(), 1) } else { master.replace(&t, a) };
            // In a text with several formats, only its pieces change.
            let pieces = h.cell(f, c).filter(|_| !master.no_text()).and_then(|x| v.workbook.rich_runs(x)).map(|_| (master.replacements(&t, a), t.clone()));
            (n != t || k > 0 && !look.empty()).then(|| (f, c, (n != t).then_some((n, pieces))))
        };
        // All the sheets change in one step.
        let mut new_items: BTreeMap<usize, (Vec<_>, Shapes)> = Default::default();
        for (i, f, c) in positions {
            if let Some(x) = item(i, f, c) {
                new_items.entry(i).or_default().0.push(x);
            }
        }
        let in_shapes = !shapes.is_empty();
        for (x, s) in with_new_text(v, shapes, &master, a, only_look) {
            // Those of a protected sheet stay as they are; one alone says why.
            if !all || v.workbook.sheets.get(x.sheet).is_some_and(|h| !h.forbids(Permission::Objects)) {
                new_items.entry(x.sheet).or_default().1.push((x, s));
            }
        }
        let sheets: Vec<usize> = new_items.keys().copied().collect();
        let n = new_items.values().map(|x| x.0.len() + x.1.len()).sum::<usize>();
        let in_formulas = new_items.iter().flat_map(|(i, v)| v.0.iter().map(move |x| (*i, x))).filter(|(i, x)| x.2.is_some() && v.workbook.sheets.get(*i).is_some_and(|h| h.formula(x.0, x.1).is_some())).count();
        let letters = presentation::edit::look_changes(look);
        let done = n == 0 || self.edit(|e, v| e.on_sheets(&mut v.workbook, &sheets, &|e, l, i| {
            let Some((cells, shapes)) = new_items.get(&i) else { return Ok(()) };
            if !cells.is_empty() {
                super::rich_text::replaced(e, l, i, cells.clone(), look)?;
            }
            e.replace_in_shapes(l, i, shapes, only_look, &letters)
        })).is_some();
        if !done {
            return;
        }
        let with = if in_formulas > 0 { format!(" ({})", trf!("{} con fórmula", in_formulas)) } else { String::new() };
        if n < total {
            self.notify(if in_shapes { trf!("{} de {}: el resto no se puede cambiar", n, total) } else { trf!("{} de {}: el resto es el resultado de una fórmula o un formato", n, total) } + &with);
        } else if all {
            self.notify(match (n, in_shapes) {
                (1, true) => crate::lang::tr("1 cambio").to_string(),
                (n, true) => trf!("{} cambios", n),
                (1, _) => crate::lang::tr("1 celda cambiada").to_string(),
                (n, _) => trf!("{} celdas cambiadas", n),
            } + &with);
        }
        if !all {
            // The replaced one leaves the list and the next takes its place, unless it is still a result.
            let stays = self.sheet_view().is_some_and(|v| v.current_hit() == place);
            self.next(stays as i32);
        }
    }
}
/// What is to be written in each piece of the shapes.
fn with_new_text(v: &crate::sheet_view::SheetView, shapes: Vec<InShape>, master: &search::Pattern, a: &str, only_look: bool) -> Shapes {
    // The paragraph of the last one: there may be thousands in the same.
    let mut last: Option<(InShape, String)> = None;
    shapes.into_iter().map(|x| {
        if only_look || master.no_text() {
            return (x, a.to_string());
        }
        let same = |y: &InShape| (y.shape(), y.a.p) == (x.shape(), x.a.p);
        if last.as_ref().is_none_or(|l| !same(&l.0)) {
            last = Some((x, v.paragraph_of(&x).unwrap_or_default()));
        }
        (x, master.substitute(last.as_ref().map_or("", |l| &l.1), (x.a.i, x.b.i), a))
    }).collect()
}
