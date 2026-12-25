//! Several sheets at once: Ctrl and Shift on their tabs, and what is typed, deleted, formatted,
//! inserted or pasted in the one in view goes to all of them in a single step.
use super::calc_cells::{order, CellsOp};
use super::dialog::form::{Form, Item};
use super::*;
use ::spreadsheet::calculation::{Calculation, MAX_COUNT};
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
        if self.prompt.is_none() && self.dialog.is_none() && self.señalando() {
            // In a formula Shift takes the reference from one sheet to another: `Ene:Dic!C5`.
            let Some(v) = self.sheet_view() else { return false };
            if m.shift && !m.ctrl && i != v.idx { v.sheets_up_to(i) } else { v.choose_sheets(false) }
            if m.shift && !m.ctrl {
                self.point_again();
                self.mark();
            }
            return m.shift && !m.ctrl;
        }
        if !m.ctrl && !m.shift || self.prompt.is_some() || self.dialog.is_some() {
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
    /// Everything is computed again, also what has a result.
    pub(super) fn compute_all(&mut self) {
        self.confirm_cell(0, 0);
        self.edit(|e, v| e.recalculate_all(&mut v.workbook));
    }
    /// How the workbook is computed: by itself or with F9, and circular references.
    pub(super) fn open_calculation(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some(c) = self.sheet_view().map(|v| v.workbook.calculation.clone()) else { return };
        let items = vec![
            Item::Choice(1, "Cálculo", vec!["Automático".into(), "Manual (con F9)".into()], c.manual as usize),
            Item::Check(2, "Repetir las referencias circulares", c.iterate),
            Item::Text(3, "Repeticiones", 90., "como mucho"),
            Item::Text(4, "Cambio mínimo", 90., "para seguir repitiendo"),
        ];
        let mut f = Form::new(
            "Opciones de cálculo",
            items,
            Box::new(|app, v| {
                let count = v.number(3)?;
                let delta = v.number(4)?;
                if !(1. ..=MAX_COUNT as f64).contains(&count) || count.fract() != 0. {
                    return Err(trf!("Las repeticiones van de 1 a {}", MAX_COUNT));
                }
                if delta < 0. {
                    return Err("El cambio mínimo no puede ser negativo".into());
                }
                let c = Calculation { manual: v.choice(1) == 1, iterate: v.on(2), count: count as u32, delta };
                app.dialog_edit(|e, s| e.set_calculation(&mut s.workbook, c))
            }),
        );
        f.visible = |v, id| id < 3 || v.on(2);
        let shown = |x: f64| ooxml::format::general(x, 10);
        self.open_dialog(Box::new(f), vec![(3, c.count.to_string()), (4, shown(c.delta))], 1);
    }
    /// The notice that some results are old; a click computes them. Returns what it takes.
    fn paint_late(&mut self, o: &mut Vec<Command>, right: f32, y: f32, t: &Theme) -> f32 {
        if !self.tabs.get(self.current).and_then(|p| p.editor.as_ref()).is_some_and(|e| e.is_late()) {
            return 0.;
        }
        let s = crate::lang::tr("Cálculos pendientes (F9)").to_string();
        let w = self.width(&s, SIZE, false) + 20.;
        let c = [right - w, y + 3., w, FOOTER_HEIGHT - 6.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
        self.label(o, &s, c[0] + 10., y + FOOTER_HEIGHT / 2., SIZE, t.accent, false);
        self.areas.push((c, order(CellsOp::Recalculate)));
        w + 10.
    }
    /// The notice that what is done goes to several sheets; a click leaves only the one in view.
    /// Returns what it takes.
    pub(super) fn paint_group(&mut self, o: &mut Vec<Command>, right: f32, y: f32, t: &Theme) -> f32 {
        let late = self.paint_late(o, right, y, t);
        let right = right - late;
        let n = match self.view() {
            Some(View::Sheet(v)) => v.grouped(),
            _ => 0,
        };
        if n == 0 {
            return late;
        }
        let s = trf!("{} hojas a la vez  ×", n);
        let w = self.width(&s, SIZE, false) + 20.;
        // Apart from the sum of the selection.
        let c = [right - 8. - w, y + 3., w, FOOTER_HEIGHT - 6.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.accent });
        self.label(o, &s, c[0] + 10., y + FOOTER_HEIGHT / 2., SIZE, 0xFFFFFF, false);
        self.areas.push((c, order(CellsOp::Group(false))));
        late + w + 18.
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
        assert!(v.summary(crate::ui::habits::USUAL_SUMS).unwrap().contains("5,00 €"), "{:?}", v.summary(crate::ui::habits::USUAL_SUMS));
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

    #[test]
    fn computed_by_hand() {
        let mut b = Bench::new();
        b.action(Action::New);
        typing(&mut b, "2");
        typing(&mut b, "=A1*10");
        b.app.make(order(CellsOp::Calculation));
        b.paint();
        b.app.dialog_action(dialog::Act::Choose(1, 1));
        b.app.dialog_action(dialog::Act::Accept);
        b.paint();
        assert!(b.app.dialog.is_none() && b.app.sheet_view().unwrap().workbook.calculation.manual);
        let a2 = |b: &mut Bench| b.app.sheet_view().map(|v| v.workbook.visible(&v.workbook.sheets[0], 1, 0)).unwrap();
        let warned = |b: &Bench| b.app.areas.iter().filter(|z| z.1 == order(CellsOp::Recalculate)).count();
        assert_eq!(warned(&b), 0);
        b.app.sheet_view().unwrap().go_to_cell(0, 0);
        typing(&mut b, "3");
        b.paint();
        assert_eq!((a2(&mut b).as_str(), warned(&b)), ("20", 1));
        b.key(Key::F9, false);
        b.paint();
        assert_eq!((a2(&mut b).as_str(), warned(&b)), ("30", 0));
    }

    #[test]
    fn the_sheet_in_view_stands_out_in_a_group() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.make(Action::NewSheet);
        b.app.make(order(CellsOp::Group(true)));
        b.paint();
        let accent = b.app.theme().accent;
        let idx = b.app.sheet_view().unwrap().idx;
        let filled = |i: usize| {
            let c = b.app.areas.iter().find(|z| z.1 == Action::Sheet(i)).unwrap().0;
            b.pixel(c[0] as usize + 3, c[1] as usize + 4) & 0xFFFFFF == accent
        };
        assert!(filled(idx) && !filled(1 - idx));
    }
    /// With a single sheet there is nowhere to move it: what is wanted is a copy.
    #[test]
    fn move_or_copy_the_only_sheet_copies_it() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.make(Action::Dialog(super::super::dialog::Act::Open(super::super::dialog::Open::MoveSheet(0))));
        b.key(Key::Enter, false);
        assert_eq!(b.app.sheet_view().unwrap().workbook.sheets.len(), 2);
    }
    /// The copy and its move are undone at once.
    #[test]
    fn a_copy_taken_elsewhere_is_one_step() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.action(Action::NewSheet);
        let names = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.sheets.iter().map(|h| h.name.clone()).collect::<Vec<_>>();
        let before = names(&mut b);
        b.app.make(Action::Dialog(super::super::dialog::Act::Open(super::super::dialog::Open::MoveSheet(0))));
        b.app.dialog_action(super::super::dialog::Act::Toggle(11));
        b.app.dialog_action(super::super::dialog::Act::Choose(10, 2));
        b.key(Key::Enter, false);
        let after = names(&mut b);
        assert_eq!((after.len(), &after[..2]), (3, &before[..]));
        b.key(Key::Char('z'), true);
        assert_eq!(names(&mut b), before);
    }
}
