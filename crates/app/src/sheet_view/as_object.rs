//! How a workbook looks inside another document: the cells of its active sheet, without paper,
//! headers or cursor.
use super::*;

/// In points: more than a page is of no use there.
const MOST: (f64, f64) = (760., 760.);
/// The cells of one with nothing in it.
const BLANK: Range = Range { f0: 0, c0: 0, f1: 7, c1: 4 };
/// Points per sheet pixel.
const Z: f32 = 0.75;

impl SheetView {
    /// What to paint and its size in points. `shown` are the cells the file says are seen; `old`,
    /// the workbook as it was, to tell whether what is new falls outside of them.
    pub fn as_object(workbook: Workbook, shown: Option<Range>, old: Option<Workbook>, f: &mut Fonts) -> Option<(Vec<Command>, f32, f32)> {
        let mut v = SheetView::fresh(workbook);
        v.paper = true;
        let mut h = v.workbook.sheets.get(v.idx)?.clone();
        let used = v.content_range(&h, f, false, 1.);
        let within = |a: &Range, b: &Range| a.f1 <= b.f1 && a.c1 <= b.c1;
        let mut r = match (used, shown) {
            (None, s) => s.unwrap_or(BLANK),
            (Some(u), None) => u,
            (Some(u), Some(s)) => {
                let was = old.and_then(|o| {
                    let o = SheetView::fresh(o);
                    let h = o.workbook.sheets.get(o.idx)?.clone();
                    o.content_range(&h, f, false, 1.)
                });
                // It showed all there was: it goes on doing so.
                if !within(&u, &s) && was.is_some_and(|w| within(&w, &s)) { Range { f1: s.f1.max(u.f1), c1: s.c1.max(u.c1), ..s } } else { s }
            }
        };
        (r.f1, r.c1) = (r.f1.clamp(r.f0, MAX_ROWS - 1), r.c1.clamp(r.c0, MAX_COLS - 1));
        // Without what does not fit whole, but at least one cell.
        let z = Z as f64;
        let cut = |a: &Axis, from: u32, to: u32, most: f64| {
            let end = a.pos(from) + most / z;
            if a.pos(to + 1) <= end { to } else { a.index(end, to + 1).saturating_sub(1).max(from) }
        };
        r.f1 = cut(&h.height, r.f0, r.f1, MOST.1);
        r.c1 = cut(&h.width, r.c0, r.c1, MOST.0);
        let side = |a: &Axis, from: u32, to: u32| (((a.pos(to + 1) - a.pos(from)) * z) as f32).clamp(8., 2000.);
        let (w, a) = (side(&h.width, r.c0, r.c1), side(&h.height, r.f0, r.f1));
        {
            let p = &mut Arc::make_mut(&mut h).print;
            (p.paper, p.margin, p.headings, p.centered) = ((w, a), [0.; 6], false, (false, false));
            // With nothing written, its lines are all there is to see.
            p.gridlines = used.is_none();
        }
        let i = v.idx;
        v.workbook.sheets[i] = h.clone();
        let page = v.on_paper(&h, r, (None, None), Z, f);
        Some((page.commands, w, a))
    }
}
