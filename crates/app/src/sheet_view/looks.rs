//! What a custom view keeps of each sheet that only this knows: the zoom, the place and what is chosen.
use super::*;
use spreadsheet::views::Look;

impl SheetView {
    pub fn looks(&self) -> Vec<Look> {
        let one = |(h, s): (&Arc<Sheet>, &State)| Look {
            zoom: s.zoom,
            origin: (h.height.index(s.y + h.height.pos(h.frozen.0), MAX_ROWS), h.width.index(s.x + h.width.pos(h.frozen.1), MAX_COLS)),
            selected: Range { f0: s.anchor.0.min(s.cur.0), c0: s.anchor.1.min(s.cur.1), f1: s.anchor.0.max(s.cur.0), c1: s.anchor.1.max(s.cur.1) },
        };
        self.workbook.sheets.iter().zip(&self.est).map(one).collect()
    }
    pub fn put_look(&mut self, i: usize, l: &Look) {
        let (Some(h), Some(s)) = (self.workbook.sheets.get(i), self.est.get_mut(i)) else { return };
        s.zoom = l.zoom.clamp(0.25, 4.);
        s.x = (h.width.pos(l.origin.1) - h.width.pos(h.frozen.1)).max(0.);
        s.y = (h.height.pos(l.origin.0) - h.height.pos(h.frozen.0)).max(0.);
        s.anchor = (l.selected.f0, l.selected.c0);
        s.cur = (l.selected.f1, l.selected.c1);
        s.others.clear();
        self.letters.clear();
    }
}
