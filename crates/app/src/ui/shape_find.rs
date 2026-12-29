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
    /// The SmartArts that have some of those texts, each with its shapes that can be changed.
    fn arts_that_change(&mut self, shapes: &[InShape]) -> BTreeMap<(usize, usize), Vec<usize>> {
        let mut arts = BTreeMap::new();
        let is_art = |v: &crate::sheet_view::SheetView, x: &InShape| v.workbook.sheets.get(x.sheet).and_then(|h| h.objects.get(x.object)).is_some_and(|o| o.is_art());
        // Only then is the file looked at.
        if !self.sheet_view().is_some_and(|v| shapes.iter().any(|x| is_art(v, x))) || !self.can_edit() {
            return arts;
        }
        let Some((View::Sheet(v), Some(e))) = self.tabs.get_mut(self.current).map(|p| (&p.view, &mut p.editor)) else { return arts };
        for x in shapes {
            if is_art(v, x) {
                arts.entry((x.sheet, x.object)).or_insert_with(|| e.art_that_changes(&v.workbook, x.sheet, x.object));
            }
        }
        arts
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
            // What a filter hides stays, as when writing in several cells or deleting them.
            _ if all => (v.matches.iter().copied().filter(|x| !hidden(v, x)).collect(), v.in_shapes.clone()),
            Some(Hit::Cell(i, f, c)) => (vec![(i, f, c)], vec![]),
            Some(Hit::Shape(x)) => (vec![], vec![x]),
            None => (vec![], vec![]),
        };
        let kept = if all { v.matches.len() - positions.len() } else { 0 };
        let total = positions.len() + shapes.len();
        let arts = self.arts_that_change(&shapes);
        let Some(v) = self.sheet_view() else { return };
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
            if arts.get(&(x.sheet, x.object)).is_some_and(|v| !v.contains(&x.member)) {
                continue;
            }
            // Those of a protected sheet stay as they are; one alone says why.
            if !all || v.workbook.sheets.get(x.sheet).is_some_and(|h| !h.forbids(Permission::Objects)) {
                new_items.entry(x.sheet).or_default().1.push((x, s));
            }
        }
        let sheets: Vec<usize> = new_items.keys().copied().collect();
        let n = new_items.values().map(|x| x.0.len() + x.1.len()).sum::<usize>();
        let in_formulas = new_items.iter().flat_map(|(i, v)| v.0.iter().map(move |x| (*i, x))).filter(|(i, x)| x.2.is_some() && v.workbook.sheets.get(*i).is_some_and(|h| h.formula(x.0, x.1).is_some())).count();
        let letters = presentation::edit::look_changes(look);
        let told = move |app: &mut App| {
            let mut with = if in_formulas > 0 { format!(" ({})", trf!("{} con fórmula", in_formulas)) } else { String::new() };
            if kept > 0 {
                with += &format!(" · {}", trf!("{} sin tocar, en filas que oculta el filtro", kept));
            }
            if n < total {
                app.notify(if in_shapes { trf!("{} de {}: el resto no se puede cambiar", n, total) } else { trf!("{} de {}: el resto es el resultado de una fórmula o un formato", n, total) } + &with);
            } else if all {
                app.notify(match (n, in_shapes) {
                    (1, true) => crate::lang::tr("1 cambio").to_string(),
                    (n, true) => trf!("{} cambios", n),
                    (1, _) => crate::lang::tr("1 celda cambiada").to_string(),
                    (n, _) => trf!("{} celdas cambiadas", n),
                } + &with);
            }
            if !all {
                // The replaced one leaves the list and the next takes its place, unless it is still a result.
                let stays = app.sheet_view().is_some_and(|v| v.current_hit() == place);
                app.next(stays as i32);
            }
        };
        if n == 0 {
            return told(self);
        }
        let new_items = std::cell::RefCell::new(new_items);
        let look = look.clone();
        self.edit_texts_apart(n as u64 * 5, move |e, l| e.on_sheets(l, &sheets, &|e, l, i| {
            let Some((cells, shapes)) = new_items.borrow_mut().remove(&i) else { return Ok(()) };
            if !cells.is_empty() {
                super::rich_text::replaced(e, l, i, cells, &look)?;
            }
            e.replace_in_shapes(l, i, &shapes, only_look, &letters)
        }), move |app, _| told(app));
    }
}
/// Whether a cell is in a row that a filter hides.
fn hidden(v: &crate::sheet_view::SheetView, (i, f, _): &(usize, u32, u32)) -> bool {
    v.workbook.sheets.get(*i).is_some_and(|h| h.filtered(*f))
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

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use ::spreadsheet::shapes::Shape;
    use ::spreadsheet::objects_many::Item;

    fn bench() -> Bench {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("needle\nneedle\n");
        b.app.edit(|e, v| {
            for (k, t) in ["a needle", "needle and needle", "needle", "nothing"].iter().enumerate() {
                e.insert_shape(&mut v.workbook, 0, [200. + k as f64 * 150., 200., 140., 80.], &Shape { text: t.to_string(), ..Shape::new("rect") })?;
            }
            Ok(())
        }).unwrap();
        b.paint();
        b
    }
    fn search(b: &mut Bench, chosen: &[usize]) {
        b.app.sheet_view().unwrap().pick(chosen.iter().map(|k| Item::Object(*k)).collect());
        b.app.make(Action::Find);
        for c in "needle".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
    }
    fn texts(b: &mut Bench) -> Vec<String> {
        ::spreadsheet::shape_words::with_words(&b.app.sheet_view().unwrap().workbook.sheets[0], 0).map(|x| x.2.text.clone()).collect()
    }

    /// It also wrote in the rows that a filter hides, without a word.
    #[test]
    fn replacing_all_leaves_what_a_filter_hides() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("k\tv\nx\tneedle\ny\tneedle\nx\tneedle\n");
        b.app.edit(|e, v| {
            e.filter_values(&mut v.workbook, 0, ::spreadsheet::Range::read("A1:B4"))?;
            e.filter_column(&mut v.workbook, 0, 0, Some(vec!["x".into()]))
        }).unwrap();
        search(&mut b, &[]);
        assert_eq!(b.app.match_count().0, 3);
        b.app.make(Action::ReplaceField);
        b.app.key(Key::Char('n'), Mods::default(), Some("n"));
        b.app.make(Action::Replace(true));
        let seen = |b: &mut Bench, f: u32| { let v = b.app.sheet_view().unwrap(); v.workbook.visible(&v.workbook.sheets[0], f, 1) };
        assert_eq!([1, 2, 3].map(|f| seen(&mut b, f)), ["n", "needle", "n"]);
        assert_eq!(b.app.tabs[0].note.as_deref().unwrap_or_default(), "2 celdas cambiadas · 1 sin tocar, en filas que oculta el filtro");
    }
    #[test]
    fn only_in_the_chosen_shapes() {
        let mut b = bench();
        search(&mut b, &[2, 1, 3]);
        assert_eq!((b.app.selection_to_search(), b.app.match_count().0), (Some(true), 3));
        b.app.make(Action::ReplaceField);
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        // One, and what was chosen is still what is searched.
        b.app.make(Action::Replace(false));
        assert_eq!((b.app.selection_to_search(), b.app.match_count().0), (Some(true), 2));
        b.app.make(Action::Replace(true));
        assert_eq!(texts(&mut b), ["a needle", "x and x", "x", "nothing"]);
        let l = &b.app.sheet_view().unwrap().workbook;
        assert_eq!(l.visible(&l.sheets[0], 0, 0), "needle");
        // After another change they may be others.
        b.app.edit(|e, v| e.remove_object(&mut v.workbook, 0, 0)).unwrap();
        assert!(b.app.query.is_none() && b.app.sheet_view().unwrap().only.is_none());
    }
    /// With one alone, all is searched until it is asked for.
    #[test]
    fn in_one_shape_if_asked_for() {
        let mut b = bench();
        search(&mut b, &[1]);
        assert_eq!((b.app.selection_to_search(), b.app.match_count().0), (Some(false), 6));
        b.app.make(Action::CloseSearch);
        b.app.sheet_view().unwrap().pick(vec![]);
        search(&mut b, &[3]);
        assert_eq!(b.app.selection_to_search(), Some(false));
        b.app.key(Key::Char('x'), Mods { alt: true, ..Default::default() }, None);
        assert_eq!((b.app.selection_to_search(), b.app.match_count().0), (Some(true), 0));
    }
}
