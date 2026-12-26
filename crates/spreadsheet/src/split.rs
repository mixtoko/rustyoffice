//! Split window: the sheet view divided into two or four panes that scroll on their own, at a
//! position in pixels (frozen panes, in `frozen`, divide at a row and a column instead).
//! XLSX keeps it as `<pane state="split">` with the position in twips; ODS as
//! `HorizontalSplitMode`/`VerticalSplitMode` 1 with the position in pixels.
use crate::edit::{Editor, R};
use crate::{Sheet, Workbook, Range};
use ooxml::tree::{Tree, Child};
use ooxml::xml::Node;
use std::sync::Arc;

/// Where the panes of a split window are, and which one is in use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Panes {
    /// First cell of the bottom right pane; if it is not known, the one that follows the first pane.
    pub second: Option<(u32, u32)>,
    /// The pane in use is one of the top ones, and one of the left ones.
    pub top: bool,
    pub left: bool,
}
impl Panes {
    /// Those of a `sheetView`. An axis that is not split has only its second part.
    pub(crate) fn read(view: &Node) -> Panes {
        let Some(p) = view.child("pane") else { return Panes::default() };
        let split = |k: &str| p.num::<f32>(k).is_some_and(|x| x > 0.);
        let active = p.attr("activePane").unwrap_or("topLeft");
        Panes {
            second: p.attr("topLeftCell").and_then(crate::cell_ref).filter(|c| c.0 < crate::MAX_ROWS && c.1 < crate::MAX_COLS),
            top: split("ySplit") && active.starts_with("top"),
            left: split("xSplit") && active.ends_with("Left"),
        }
    }
    /// The name of the one in use, in a window split like that.
    pub(crate) fn name(&self, division: (f32, f32)) -> &'static str {
        match (division.0 > 0. && !self.top, division.1 > 0. && !self.left) {
            (true, true) => "bottomRight",
            (true, false) => "bottomLeft",
            (false, true) => "topRight",
            (false, false) => "topLeft",
        }
    }
}

/// Twips per pixel at 96 dpi.
pub const TWIPS: f32 = 15.;
/// Largest split position kept, in pixels.
const MAX: f32 = 20_000.;

/// Height of the top panes and width of the left ones, in sheet pixels, of a `<pane>` in
/// split state; `None` for anything else.
pub fn read_pane(pane: &Node) -> Option<(f32, f32)> {
    if pane.attr("state").is_some_and(|s| s != "split") {
        return None;
    }
    let k = |a: &str| (pane.num::<f32>(a).unwrap_or(0.) / TWIPS).clamp(0., MAX).round();
    let d = (k("ySplit"), k("xSplit"));
    (d != (0., 0.)).then_some(d)
}

/// Writes the split of `h` into its `sheetView`, after the frozen panes have been written
/// (or removed). Nothing when there is no split or the panes are frozen.
pub(crate) fn write_pane(a: &mut Tree, pre: &str, h: &Sheet) {
    let (rows, cols) = h.division;
    if h.frozen != (0, 0) || (rows, cols) == (0., 0.) {
        return;
    }
    if a.root.child("sheetViews").is_none() {
        let e = a.from_text(&format!("<{pre}sheetViews><{pre}sheetView workbookViewId=\"0\"/></{pre}sheetViews>"));
        ooxml::tree::insert(&mut a.root, e, crate::dump::ORDER);
    }
    let mut pane = a.new(&format!("{pre}pane"));
    if cols > 0. {
        pane.set_attr("xSplit", &((cols * TWIPS).round() as u32).to_string());
    }
    if rows > 0. {
        pane.set_attr("ySplit", &((rows * TWIPS).round() as u32).to_string());
    }
    let (f, c) = (h.height.index(rows as f64, crate::MAX_ROWS), h.width.index(cols as f64, crate::MAX_COLS));
    pane.set_attr("topLeftCell", &format!("{}{}", crate::letters(c), f + 1));
    let zone = Panes::default().name(h.division);
    pane.set_attr("activePane", zone);
    pane.set_attr("state", "split");
    let mut sel = a.new(&format!("{pre}selection"));
    sel.set_attr("pane", zone);
    let Some(v) = a.root.child_mut("sheetViews").and_then(|v| v.child_mut("sheetView")) else { return };
    v.remove("pane");
    v.remove("selection");
    v.children.insert(0, Child::E(sel));
    v.children.insert(0, Child::E(pane));
}

impl Editor {
    /// Splits the view of sheet `i` at that height and width in sheet pixels (0 on an axis:
    /// not split there), or removes the split with `(0, 0)`. Frozen panes go away.
    pub fn split(&mut self, l: &mut Workbook, i: usize, division: (f32, f32)) -> R<()> {
        let d = (division.0.clamp(0., MAX).round(), division.1.clamp(0., MAX).round());
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.division == d && (h.frozen == (0, 0) || d == (0., 0.)) {
            return Ok(());
        }
        self.table_styles()?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.division = d;
            h.frozen = (0, 0);
            s.k[i].frozen = true;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::Editor;
    use crate::Workbook;
    use ooxml::Package;

    fn reopen(b: Vec<u8>) -> Workbook {
        Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
    }

    #[test]
    fn split_is_saved_and_read_back() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = reopen(b.clone());
        let mut e = Editor::new(b, false).unwrap();
        e.split(&mut l, 0, (120., 200.)).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.sheets[0].division, g.sheets[0].frozen), ((120., 200.), (0, 0)));
        // Freezing takes the split away, and splitting the frozen panes.
        e.freeze(&mut l, 0, 2, 1).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.sheets[0].division, g.sheets[0].frozen), ((0., 0.), (2, 1)));
        e.split(&mut l, 0, (60., 0.)).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.sheets[0].division, g.sheets[0].frozen), ((60., 0.), (0, 0)));
        e.split(&mut l, 0, (0., 0.)).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.sheets[0].division, g.sheets[0].frozen), ((0., 0.), (0, 0)));
        // Undo brings it back.
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].division, (60., 0.));
    }
}
