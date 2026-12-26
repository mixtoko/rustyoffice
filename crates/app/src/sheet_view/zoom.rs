//! Zoom of a sheet that fits what is selected or its data in the window.
use super::*;

impl SheetView {
    /// The zoom remembered from the last time, in the sheets whose file does not say one.
    pub fn default_zoom(&mut self, z: f32) {
        for (e, h) in self.est.iter_mut().zip(&self.workbook.sheets) {
            if h.zoom == 1. {
                e.zoom = z.clamp(0.25, 4.);
            }
        }
        self.clamp_scroll();
    }
    /// Zoom that keeps the cell under the mouse where it is.
    pub fn set_zoom_at(&mut self, z: f32, mouse: (f32, f32)) {
        let Some(h) = self.sheet() else { return };
        let g = self.geo(&h);
        // That of the pane under it, whichever is in use.
        let (was, first) = (self.active_pane(), self.pane_at(mouse.0, mouse.1));
        let from = |v: &Self, g: &Geo| {
            let at = |first: bool, fixed: f32| if first { 0. } else { fixed };
            (mouse.0 - v.area[0] - g.header.0 - at(first.1, g.fixed.0), mouse.1 - v.area[1] - g.header.1 - at(first.0, g.fixed.1))
        };
        let p = from(self, &g);
        if !inside(self.area, mouse.0, mouse.1) || p.0 < 0. || p.1 < 0. {
            return self.set_zoom(z);
        }
        self.use_pane(first);
        let (x, y) = (self.scrolled(false) + (p.0 / g.z) as f64, self.scrolled(true) + (p.1 / g.z) as f64);
        self.set_zoom(z);
        let g = self.geo(&h);
        let p = from(self, &g);
        self.scroll_to(false, x - (p.0 / g.z) as f64);
        self.scroll_to(true, y - (p.1 / g.z) as f64);
        self.use_pane(was);
    }
    /// Fits the selection, or everything the sheet has; with `width`, only its columns.
    pub fn fit(&mut self, selection: bool, width: bool) {
        let Some(h) = self.sheet() else { return };
        let used = Range { f0: 0, c0: 0, f1: h.used.0.max(1) - 1, c1: h.used.1.max(1) - 1 };
        let r = match self.selection() {
            // A single cell, or whole columns, are no size to fit to.
            Some((r, _)) if selection && (r.f0, r.c0) != (r.f1, r.c1) => Range { f1: r.f1.min(r.f0.max(used.f1)), c1: r.c1.min(r.c0.max(used.c1)), ..r },
            _ => used,
        };
        let (across, down) = ((h.width.pos(r.c0), h.width.pos(r.c1 + 1)), (h.height.pos(r.f0), h.height.pos(r.f1 + 1)));
        // By pages, with the margins of the first one.
        let (across, down) = match self.pages() {
            Some(p) => ((p.cols.start(across.0), p.cols.page_end(across.1)), (p.rows.start(down.0), p.rows.page_end(down.1))),
            None => (across, down),
        };
        let (w, t) = ((across.1 - across.0).max(1.) as f32, (down.1 - down.0).max(1.) as f32);
        // The headers grow with the zoom too: a few rounds settle it.
        for _ in 0..4 {
            let g = self.geo(&h);
            let (kx, ky) = ((self.area[2] - g.header.0) / w, (self.area[3] - g.header.1) / t);
            self.set_zoom(if width { kx } else { kx.min(ky) });
        }
        let frozen = self.geo(&h).frozen;
        self.scroll_to(false, across.0 - h.width.pos(frozen.1));
        self.scroll_to(true, down.0 - h.height.pos(frozen.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view() -> SheetView {
        let rows: String = (0..200).map(|i| format!("{i};a;b;c;d;e;f;g;h;i;j;k\n")).collect();
        let mut v = SheetView::fresh(spreadsheet::csv::read(rows, "x".into()));
        v.area = [0., 0., 800., 500.];
        v
    }
    #[test]
    fn fits_selection_and_data() {
        let mut v = view();
        v.choose(Range { f0: 2, c0: 1, f1: 9, c1: 3 });
        v.fit(true, false);
        let h = v.sheet().unwrap();
        let w = (h.width.pos(4) - h.width.pos(1)) as f32 * v.zoom();
        let g = v.geo(&h);
        assert!(w <= 800. - g.header.0 + 1. && v.zoom() > 1.5, "{w} {}", v.zoom());
        assert!((v.bar(false).0 - h.width.pos(1)).abs() < 1.);
        v.fit(false, true);
        assert!(((h.width.pos(12) as f32) * v.zoom() + v.geo(&h).header.0 - 800.).abs() < 4.);
    }
    #[test]
    fn wheel_keeps_the_cell() {
        let mut v = view();
        v.scroll_to(true, 900.);
        let before = v.place(300., 250.);
        v.set_zoom_at(2., (300., 250.));
        assert_eq!(v.place(300., 250.), before);
    }
}
