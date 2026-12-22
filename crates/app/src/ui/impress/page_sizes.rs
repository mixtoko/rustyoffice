//! Pages of different sizes in the view: the size of each one, and its place in the thumbnails,
//! whose cells are all alike so that scrolling does not look at every page.
use super::*;

/// The tallest cell for its width, when the pages differ.
const TALLEST: f32 = 1.5;

/// The proportions of the cells, and the version of the presentation they were worked out for.
pub(in crate::ui) type Ratio = Option<((u64, usize, bool), f32)>;

/// A page of that size inside a cell, in its middle.
pub(in crate::ui) fn within([x, y, w, h]: [f32; 4], (pw, ph): (f32, f32)) -> [f32; 4] {
    let k = (w / pw.max(1.)).min(h / ph.max(1.));
    let (tw, th) = (pw * k, ph * k);
    // The same as the cell but for the rounding: the cell.
    if (tw - w).abs() < 0.5 && (th - h).abs() < 0.5 {
        return [x, y, w, h];
    }
    [x + (w - tw) / 2., y + (h - th) / 2., tw, th]
}

impl SlidesView {
    /// Size of the page in view.
    pub fn sizes(&self) -> (f32, f32) {
        self.size_of(self.current)
    }
    /// Size of a page, or of a master.
    pub(in crate::ui) fn size_of(&self, i: usize) -> (f32, f32) {
        match (&self.editor, self.read_cells.get(i).or(self.read_cells.first())) {
            (Some(e), _) => e.size_of(i),
            (None, Some(p)) => (p.width, p.height),
            _ => (960., 540.),
        }
    }
    /// Height of the cells of the thumbnails for each point of width.
    pub(super) fn cell_ratio(&mut self) -> f32 {
        if self.in_master() {
            let (w, h) = self.sizes();
            return h / w.max(1.);
        }
        let n = self.num();
        let key = (self.editor.as_ref().map_or(0, |e| e.current_version()), n, self.editor.is_some());
        if let Some((_, r)) = self.extra.ratio.filter(|r| r.0 == key) {
            return r;
        }
        let ratio = |s: (f32, f32)| s.1 / s.0.max(1.);
        let first = ratio(self.size_of(0));
        let (least, most) = (1..n).map(|i| ratio(self.size_of(i))).fold((first, first), |a, r| (a.0.min(r), a.1.max(r)));
        let r = if most - least < 0.001 { first } else { most.min(TALLEST.max(least)) };
        self.extra.ratio = Some((key, r));
        r
    }
    /// Pages brought or pasted keep their size in a drawing.
    pub(super) fn editor_for_import(&mut self) -> Option<&mut Editor> {
        let drawing = self.is_drawing();
        let e = self.editor.as_mut()?;
        e.own_sizes = drawing;
        Some(e)
    }
}

impl App {
    /// Size of the slide the show is on.
    pub(in crate::ui) fn show_size(&mut self) -> Option<(f32, f32)> {
        let k = self.show.as_ref().and_then(|p| p.order.get(p.i)).copied();
        let v = self.show_view()?;
        Some(v.size_of(k.unwrap_or(0)))
    }
}

#[cfg(test)]
#[path = "page_sizes_tests.rs"]
mod tests;
