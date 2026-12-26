//! The tabs of the sheets taken elsewhere with the mouse: they move, or with Ctrl a copy goes.
use ooxml::light_sort::LightSort as _;
use super::*;

/// Further than this from where it was pressed, the tab is being taken.
const MOVED: f32 = 6.;

impl App {
    /// The tab of sheet `i` was pressed.
    pub(super) fn hold_sheet_tab(&mut self, i: usize, x: f32, y: f32) {
        let free = self.prompt.is_none() && self.dialog.is_none() && self.menu.is_none() && self.sheet_name.is_none();
        let here = matches!(self.view(), Some(View::Sheet(v)) if v.idx == i && v.workbook.sheets.len() > 1 || self.ctrl_pressed);
        if free && here && self.tabs.get(self.current).is_some_and(|p| !p.is_open()) {
            self.pressed = (x, y);
            self.dnd = Drag::SheetTab(i);
        }
    }
    /// The wheel over the tabs moves them, and not the sheet.
    pub(super) fn sheet_tabs_wheel(&mut self, d: f64) -> bool {
        let ((y, _, right), (mx, my)) = (self.habits.footer, self.mouse);
        if !matches!(self.view(), Some(View::Sheet(_))) || !inside([0., y, right, FOOTER_HEIGHT], mx, my) {
            return false;
        }
        // Painting keeps it within what there is.
        self.first_sheet_tab = (self.first_sheet_tab as i64 + self.wheel.rows(("sheets", 0), d, 1)).max(0) as usize;
        true
    }
    /// Before which sheet it would go if it was let go here, and where that is seen.
    fn sheet_tab_gap(&self) -> Option<(usize, f32)> {
        let (x, y) = self.mouse;
        let mut v: Vec<([f32; 4], usize)> = self.areas.iter().filter_map(|a| if let Action::Sheet(i) = a.1 { Some((a.0, i)) } else { None }).collect();
        v.light_sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        let last = v.last()?;
        if (y - last.0[1]).abs() > 3. * FOOTER_HEIGHT || (x - self.pressed.0).abs() < MOVED {
            return None;
        }
        let gap = v.iter().find(|a| x < a.0[0] + a.0[2] / 2.).map(|a| (a.1, a.0[0]));
        Some(gap.unwrap_or((last.1 + 1, last.0[0] + last.0[2])))
    }
    /// The line where the tab would go.
    pub(super) fn paint_sheet_gap(&self, o: &mut Vec<Command>, y: f32, t: &Theme) {
        if let (Drag::SheetTab(_), Some((_, x))) = (self.dnd, self.sheet_tab_gap()) {
            o.push(Command::Rect { x: (x - 1.5).max(0.), y: y + 1., w: 3., h: FOOTER_HEIGHT - 2., color: t.accent });
        }
    }
    pub(super) fn release_sheet_tab(&mut self, i: usize, x: f32, y: f32) {
        self.mouse = (x, y);
        self.mark();
        let copy = self.ctrl_pressed;
        let Some((target, _)) = self.sheet_tab_gap().filter(|g| copy || g.0 != i && g.0 != i + 1) else { return };
        if let Err(e) = dialog::data::place_sheet(self, i, target, copy) {
            self.notify(&e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn names(b: &mut Bench) -> String {
        let v = b.app.sheet_view().unwrap();
        let v: Vec<String> = v.workbook.sheets.iter().enumerate().map(|(i, h)| if i == v.idx { format!("[{}]", h.name) } else { h.name.clone() }).collect();
        v.join(" ")
    }
    fn tab(b: &Bench, i: usize) -> [f32; 4] {
        b.app.areas.iter().find(|a| a.1 == Action::Sheet(i)).unwrap().0
    }
    /// Takes the tab of a sheet to the left or right edge of another.
    fn take(b: &mut Bench, i: usize, to: usize, after: bool, ctrl: bool) {
        let (a, c) = (tab(b, i), tab(b, to));
        let (x, y) = (c[0] + if after { c[2] - 2. } else { 2. }, c[1] + 8.);
        let m = Mods { ctrl, ..Default::default() };
        b.app.ctrl_pressed = ctrl;
        b.app.press(a[0] + a[2] / 2., a[1] + 8., m, 1);
        b.app.move_to(x, y);
        b.paint();
        b.app.release(x, y);
        b.app.ctrl_pressed = false;
        b.paint();
    }
    #[test]
    fn sheets_are_taken_by_their_tabs() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        for n in ["A", "B", "C"] {
            if n != "A" {
                b.app.make(Action::NewSheet);
            }
            b.app.edit(|e, v| e.rename(&mut v.workbook, v.idx, n)).unwrap();
        }
        b.paint();
        assert_eq!(names(&mut b), "A B [C]");
        take(&mut b, 2, 0, false, false);
        assert_eq!(names(&mut b), "[C] A B");
        take(&mut b, 0, 1, true, false);
        assert_eq!(names(&mut b), "A [C] B");
        // To its own place, nothing.
        let before = b.app.tabs[0].editor.as_ref().unwrap().version();
        take(&mut b, 1, 0, true, false);
        assert_eq!(b.app.tabs[0].editor.as_ref().unwrap().version(), before);
        // With Ctrl a copy goes, as one step.
        take(&mut b, 1, 2, true, true);
        assert_eq!(names(&mut b), "A C B [C (2)]");
        b.app.make(Action::Undo);
        assert_eq!(b.app.sheet_view().unwrap().workbook.sheets.len(), 3);
        // A click without going anywhere still changes sheet, and with Ctrl chooses it.
        let c = tab(&b, 0);
        b.app.press(c[0] + 5., c[1] + 8., Mods::default(), 1);
        b.app.release(c[0] + 5., c[1] + 8.);
        assert_eq!(names(&mut b), "[A] C B");
    }
}
