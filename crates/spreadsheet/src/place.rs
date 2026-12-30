//! Where one is in a sheet: the active cell and the first one in view. It is saved with the sheets
//! that have something else to save, so that they open where they were left, as in other programs.
use crate::split::Panes;
use crate::{letters, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub cursor: (u32, u32),
    /// The first cell in view, of those that scroll.
    pub origin: (u32, u32),
    /// It is seen by pages.
    pub paged: bool,
    /// Of a split window, where `origin` is that of the top left pane.
    pub panes: Panes,
}
impl Workbook {
    pub(crate) fn place_of(&self, h: &Sheet) -> Option<Place> {
        let i = self.sheets.iter().position(|x| std::ptr::eq(&**x, h))?;
        // Told before a sheet came or went, they would be those of others.
        (self.places.len() == self.sheets.len()).then(|| self.places[i])
    }
}

/// The active cell of a `sheetView`: that of its active pane.
pub(crate) fn read(view: &Node) -> Option<(u32, u32)> {
    let pane = view.child("pane").map(|p| p.attr("activePane").unwrap_or("topLeft"));
    let all = || view.all_items("selection");
    let s = all().find(|s| pane.is_none_or(|p| s.attr("pane").unwrap_or("topLeft") == p)).or_else(|| all().last())?;
    s.attr("activeCell").and_then(crate::cell_ref).filter(|c| c.0 < MAX_ROWS && c.1 < MAX_COLS)
}

fn name(c: (u32, u32)) -> String {
    format!("{}{}", letters(c.1), c.0 + 1)
}
pub(crate) fn write(a: &mut Tree, pre: &str, h: &Sheet, place: Place) {
    if a.root.child("sheetViews").is_none_or(|v| v.child("sheetView").is_none()) {
        if place == Place::default() {
            return;
        }
        a.root.remove("sheetViews");
        let e = a.from_text(&format!("<{pre}sheetViews><{pre}sheetView workbookViewId=\"0\"/></{pre}sheetViews>"));
        ooxml::tree::insert(&mut a.root, e, crate::dump::ORDER);
    }
    let mut new = a.new(&format!("{pre}selection"));
    let Some(v) = a.root.child_mut("sheetViews").and_then(|v| v.child_mut("sheetView")) else { return };
    if place.paged {
        v.set_attr("view", "pageLayout");
    } else if v.attr("view").as_deref() == Some("pageLayout") {
        v.remove_attr("view");
    }
    let split = h.frozen == (0, 0) && h.division != (0., 0.);
    if split {
        // Each pane has its own; one that is not split has that of the other.
        match Some(name(place.origin)).filter(|n| n != "A1") {
            Some(n) => v.set_attr("topLeftCell", &n),
            None => v.remove_attr("topLeftCell"),
        }
        if let Some(p) = v.child_mut("pane") {
            if let Some(c) = place.panes.second {
                p.set_attr("topLeftCell", &name(c));
            }
            p.set_attr("activePane", place.panes.name(h.division));
        }
    } else {
        let start = name(h.frozen);
        let at = Some(name((place.origin.0.max(h.frozen.0), place.origin.1.max(h.frozen.1)))).filter(|n| *n != start);
        match v.child_mut("pane") {
            Some(p) => p.set_attr("topLeftCell", &at.unwrap_or(start)),
            None => match at {
                Some(n) => v.set_attr("topLeftCell", &n),
                None => v.remove_attr("topLeftCell"),
            },
        }
    }
    let pane = v.child("pane").map(|p| p.attr("activePane").unwrap_or_else(|| "topLeft".into()));
    let mine = |s: &Elem| s.is("selection") && pane.as_ref().is_none_or(|p| s.attr("pane").as_deref().unwrap_or("topLeft") == p);
    let cell = name(place.cursor);
    if !v.elems().any(mine) {
        // Without it, that of another pane would be taken for it.
        if place.cursor == (0, 0) && !split {
            return;
        }
        pane.iter().for_each(|p| new.set_attr("pane", p));
        new.set_attr("activeCell", &cell);
        new.set_attr("sqref", &cell);
        let i = v.children.iter().position(|c| !matches!(c, Child::E(e) if e.is("pane") || e.is("selection"))).unwrap_or(v.children.len());
        v.children.insert(i, Child::E(new));
    }
    // With the same cell, the rest of what was chosen stays.
    if let Some(s) = v.elems_mut().find(|s| mine(s)).filter(|s| s.attr("activeCell").as_deref().unwrap_or(if split { "" } else { "A1" }) != cell) {
        s.set_attr("activeCell", &cell);
        s.set_attr("sqref", &cell);
        s.remove_attr("activeCellId");
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::Editor;
    use crate::place::Place;
    use crate::split::Panes;
    use crate::Workbook;

    /// It is changed with nothing else to save, also after saving other things.
    #[test]
    fn seen_by_pages_or_not_as_it_was_left() {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "1".into())]).unwrap();
        for paged in [false, true, true, false, true] {
            l.places = vec![Place { paged, ..Default::default() }];
            let b = e.bytes(&l).unwrap();
            let n = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
            assert_eq!((n.sheets[0].page_layout, n.visible(&n.sheets[0], 0, 0)), (paged, "1".into()));
        }
    }
    #[test]
    fn each_pane_opens_where_it_was_left() {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(40, 5, "1".into())]).unwrap();
        for (n, division) in [(90., 120.), (90., 0.), (0., 120.)].into_iter().enumerate() {
            e.split(&mut l, 0, division).unwrap();
            for (k, (top, left)) in [(false, false), (true, false), (false, true), (true, true)].into_iter().enumerate() {
                let (top, left) = (top && division.0 > 0., left && division.1 > 0.);
                // The first cell too: that of the pane that was in use before is not taken for it.
                for cursor in [(39, 4), (0, 0)] {
                    let place = Place { cursor, origin: (7, 2), paged: false, panes: Panes { second: Some((if division.0 > 0. { 30 } else { 7 }, if division.1 > 0. { 3 } else { 2 })), top, left } };
                    e.write(&mut l, 0, vec![(41, 5, format!("{n}{k}{}", cursor.0))]).unwrap();
                    l.places = vec![place];
                    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
                    let h = Workbook::from_package(&mut q, &mut |_| {}).unwrap().sheets[0].clone();
                    assert_eq!((h.cursor, h.origin, h.division, h.panes), (Some(cursor), place.origin, division, place.panes));
                }
            }
        }
    }
    #[test]
    fn a_sheet_opens_where_it_was_left() {
        for frozen in [(0, 0), (1, 0), (2, 3)] {
            let mut q = crate::blank::template("Hoja1");
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            e.write(&mut l, 0, vec![(40, 5, "1".into())]).unwrap();
            e.freeze(&mut l, 0, frozen.0, frozen.1).unwrap();
            for place in [Place { cursor: (39, 4), origin: (30, 3), paged: true, ..Default::default() }, Place { cursor: (0, 1), origin: frozen, ..Default::default() }] {
                e.write(&mut l, 0, vec![(41, 5, format!("{}", place.cursor.0))]).unwrap();
                l.places = vec![place];
                let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
                let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
                assert_eq!((n.sheets[0].cursor, n.sheets[0].origin, n.sheets[0].frozen, n.sheets[0].page_layout), (Some(place.cursor), place.origin, frozen, place.paged));
            }
        }
    }
}
