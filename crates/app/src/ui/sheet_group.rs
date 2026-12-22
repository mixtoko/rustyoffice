//! Several sheets at once: Ctrl and Shift on their tabs, and what is typed, deleted, formatted,
//! inserted or pasted in the one in view goes to all of them in a single step.
use super::calc_cells::{order, CellsOp};
use super::*;
use ::spreadsheet::edit::Editor;
use ::spreadsheet::Workbook;

/// Entries of the menu of a tab. `visible`: how many sheets there are; `chosen`: how many at once.
pub(super) fn options(visible: usize, chosen: usize) -> Vec<bar::Choice> {
    let mut v = vec![];
    if visible > 1 && chosen < visible {
        v.push(op("Elegir todas las hojas", "", order(CellsOp::Group(true))));
    }
    if chosen > 0 {
        v.push(op("Dejar de elegir varias hojas", "", order(CellsOp::Group(false))));
    }
    v
}

impl App {
    /// Runs a change on each of the chosen sheets, as one step.
    pub(super) fn edit_group<T>(&mut self, f: impl Fn(&mut Editor, &mut Workbook, usize) -> Result<T, String>) -> Option<T> {
        self.edit(|e, v| {
            let sheets = v.chosen_sheets();
            e.on_sheets(&mut v.workbook, &sheets, &f)
        })
    }
    /// A click on a tab with Ctrl or Shift. Returns whether it was.
    pub(super) fn press_tab(&mut self, i: usize, m: Mods) -> bool {
        if !m.ctrl && !m.shift || self.prompt.is_some() || self.dialog.is_some() || self.señalando() {
            return false;
        }
        self.confirm_name();
        if self.confirm_cell(0, 0) {
            if let Some(v) = self.sheet_view() {
                if m.shift { v.sheets_up_to(i) } else { v.toggle_sheet(i) }
            }
            self.mark();
            self.find_again();
        }
        true
    }
    pub(super) fn group_sheets(&mut self, all: bool) {
        if self.confirm_cell(0, 0) {
            if let Some(v) = self.sheet_view() {
                v.choose_sheets(all);
            }
        }
    }
    /// The notice that what is done goes to several sheets; a click leaves only the one in view.
    /// Returns what it takes.
    pub(super) fn paint_group(&mut self, o: &mut Vec<Command>, right: f32, y: f32, t: &Theme) -> f32 {
        let n = match self.view() {
            Some(View::Sheet(v)) => v.grouped(),
            _ => 0,
        };
        if n == 0 {
            return 0.;
        }
        let s = trf!("{} hojas a la vez  ×", n);
        let w = self.width(&s, SIZE, false) + 20.;
        let c = [right - w, y + 3., w, FOOTER_HEIGHT - 6.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.accent });
        self.label(o, &s, c[0] + 10., y + FOOTER_HEIGHT / 2., SIZE, 0xFFFFFF, false);
        self.areas.push((c, order(CellsOp::Group(false))));
        w + 10.
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn typing(b: &mut Bench, t: &str) {
        for c in t.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.key(Key::Enter, false);
    }
    fn tab(b: &mut Bench, i: usize, ctrl: bool, shift: bool) {
        b.paint();
        let c = b.app.areas.iter().find(|z| z.1 == Action::Sheet(i)).unwrap().0;
        let (x, y) = (c[0] + 5., c[1] + 5.);
        b.app.move_to(x, y);
        b.app.press(x, y, Mods { ctrl, shift, ..Default::default() }, 1);
        b.app.release(x, y);
        b.paint();
    }
    fn chosen(b: &mut Bench) -> Vec<usize> {
        b.app.sheet_view().unwrap().chosen_sheets()
    }
    fn a1(b: &mut Bench) -> Vec<String> {
        let v = b.app.sheet_view().unwrap();
        v.workbook.sheets.iter().map(|h| v.workbook.visible(h, 0, 0)).collect()
    }

    #[test]
    fn typing_in_several_sheets_formats_and_widens_each() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.make(Action::NewSheet);
        b.app.make(order(CellsOp::Group(true)));
        typing(&mut b, "5 €");
        typing(&mut b, "=A1*1000000000");
        let v = b.app.sheet_view().unwrap();
        // The status bar adds up amounts as amounts.
        v.choose(::spreadsheet::Range { f0: 0, c0: 0, f1: 0, c1: 1 });
        assert!(v.summary().unwrap().contains("5,00 €"), "{:?}", v.summary());
        for h in &v.workbook.sheets {
            assert!(v.workbook.visible(h, 1, 0).ends_with('€'), "{}", v.workbook.visible(h, 1, 0));
            assert!(h.width.size(0) as f32 > h.width.default as f32);
        }
    }
    #[test]
    fn tabs_are_chosen_and_edited_together() {
        let mut b = Bench::new();
        b.action(Action::New);
        for _ in 0..3 {
            b.app.make(Action::NewSheet);
        }
        tab(&mut b, 0, false, false);
        tab(&mut b, 2, true, false);
        assert_eq!(chosen(&mut b), [0, 2]);
        assert!(b.app.areas.iter().any(|z| z.1 == order(CellsOp::Group(false))), "it says so");
        typing(&mut b, "hola");
        assert_eq!(a1(&mut b), ["hola", "", "hola", ""]);
        b.key(Key::Up, false);
        b.action(Action::Bold);
        let v = b.app.sheet_view().unwrap();
        let bold = |i: usize| v.workbook.styles.font(v.workbook.styles.style(v.workbook.sheets[i].style(0, 0))).bold;
        assert!(bold(0) && !bold(1) && bold(2));
        b.app.make(Action::Rows(1));
        assert_eq!(a1(&mut b), [""; 4]);
        b.action(Action::Undo);
        b.action(Action::Undo);
        b.key(Key::Delete, false);
        assert_eq!(a1(&mut b), [""; 4]);
        b.action(Action::Undo);
        assert_eq!(a1(&mut b), ["hola", "", "hola", ""]);
        b.action(Action::Undo);
        assert_eq!(a1(&mut b), [""; 4]);
        // Another of the group stays in it; one outside, on its own.
        tab(&mut b, 2, false, false);
        assert_eq!(chosen(&mut b), [2, 0]);
        tab(&mut b, 1, false, false);
        assert_eq!(chosen(&mut b), [1]);
        tab(&mut b, 3, false, true);
        assert_eq!(chosen(&mut b), [1, 2, 3]);
        tab(&mut b, 1, true, false);
        assert_eq!(chosen(&mut b), [2, 3]);
        b.app.key(Key::PageUp, Mods { ctrl: true, shift: true, ..Default::default() }, None);
        assert_eq!(chosen(&mut b), [2, 1, 3]);
        b.action(order(CellsOp::Group(false)));
        assert_eq!(chosen(&mut b), [2]);
        b.app.make(order(CellsOp::Group(true)));
        assert_eq!(chosen(&mut b), [2, 0, 1, 3]);
        // With the sheets changed, only one is left.
        b.app.make(Action::NewSheet);
        assert_eq!(chosen(&mut b).len(), 1);
    }
}
