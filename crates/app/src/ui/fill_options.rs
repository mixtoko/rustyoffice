//! The button beside what the fill handle has just filled: copies, a series, only the look or
//! without it, as in Excel.
use super::calc_tools::CalcAct;
use super::dialog::Act;
use super::*;
use ::spreadsheet::fill::{self, Filled};
use ::spreadsheet::Range;

/// The last fill.
pub(super) struct Last {
    /// The document and how many changes it had.
    at: (u64, u64, usize),
    from: Range,
    to: Range,
    now: Filled,
    /// The cells it started from say how to go on.
    series: bool,
}
/// Above these cells there is no button: doing it again would take long.
const MANY: u64 = 200_000;
const ALL: [(Filled, &str); 4] = [(Filled::Copy, "Copiar las celdas"), (Filled::Series, "Rellenar como serie"), (Filled::Formats, "Rellenar solo el formato"), (Filled::Contents, "Rellenar sin el formato")];

fn order(a: Option<Filled>) -> Action {
    Action::Dialog(Act::Calc(CalcAct::Filled(a)))
}

impl App {
    /// What the button will need, while the cells are still as they were. `other`: with Ctrl.
    pub(super) fn about_to_fill(&mut self, from: Range, to: Range, other: bool) -> Option<Last> {
        let (i, ..) = self.active()?;
        if super::apart::size(&to) > MANY {
            return None;
        }
        let v = self.sheet_view()?;
        let (goes_on, series) = fill::can_go_on(&v.workbook, i, from, to)?;
        // With Ctrl it is the other way round.
        let now = if goes_on != other && series { Filled::Series } else { Filled::Copy };
        Some(Last { at: (0, 0, 0), from, to, now, series })
    }
    pub(super) fn has_filled(&mut self, was: Option<Last>) {
        let at = self.pasted_at();
        self.calc.filled = was.zip(at).map(|(l, at)| Last { at, ..l });
    }
    fn filled_box(&mut self) -> Option<Rect> {
        let (at, to) = self.calc.filled.as_ref().map(|l| (l.at, l.to))?;
        if self.pasted_at() != Some(at) {
            return None;
        }
        let b = self.sheet_view()?.bbox(to);
        self.options_box(b)
    }
    pub(super) fn paint_filled(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if self.calc.filled.is_none() || self.show.is_some() || self.focus.is_some() || self.is_editing() || matches!(self.dnd, Drag::Fill(_)) {
            return;
        }
        match self.filled_box() {
            Some(c) => self.paint_options(o, c, ribbon::icons::FILL_DOWN, order(None), "Opciones de relleno", t),
            None if self.calc.filled.as_ref().map(|l| l.at) != self.pasted_at() => self.calc.filled = None,
            None => {}
        }
    }
    pub(super) fn filled_menu(&mut self) {
        let Some(c) = self.filled_box() else { return };
        let Some(l) = &self.calc.filled else { return };
        let v = ALL.iter().filter(|a| a.0 != Filled::Series || l.series).map(|(a, s)| op(format!("{}{}", if *a == l.now { "✓ " } else { bar::NO_MARK }, crate::lang::tr(s)), "", order(Some(*a)))).collect();
        self.open_menu(c[0], c[1] + c[3], v);
    }
    /// One of its menu: instead of what was filled.
    pub(super) fn fill_again(&mut self, a: Filled) {
        let at = self.pasted_at();
        let Some(l) = self.calc.filled.take().filter(|l| Some(l.at) == at) else { return };
        if l.now == a {
            self.calc.filled = Some(l);
            return;
        }
        self.make(Action::Undo);
        let (from, to, series) = (l.from, l.to, l.now == Filled::Series);
        let was = Some(Last { now: a, ..l });
        self.edit_group_apart(super::apart::size(&to), move |e, l, i| e.fill_as(l, i, from, to, a, series), move |app, _| {
            app.grow_columns(&[to]);
            if let Some(v) = app.sheet_view() {
                v.choose(to);
            }
            app.has_filled(was);
        });
    }
    /// The formula just typed there calls a function that does not exist.
    pub(super) fn say_unknown_function(&mut self, i: usize, (f, c): (u32, u32)) {
        let n = self.sheet_view().and_then(|v| v.workbook.unknown_function(i, f, c));
        if let Some(n) = n {
            self.notify(trf!("No existe la función {}: mira cómo está escrita", n));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    fn see(b: &mut Bench, s: &str) -> String {
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        {
            let r = r(s);
            (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| v.workbook.visible(&h, f, c)).collect::<Vec<_>>().join("|")
        }
    }
    #[test]
    fn the_button_changes_what_was_filled() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "7".into()), (0, 1, "lunes".into())]));
        b.app.sheet_view().unwrap().choose(r("A1:B1"));
        b.action(Action::Bold);
        b.app.fill_in(r("A1:B1"), r("A1:B4"));
        b.paint();
        assert_eq!(see(&mut b, "A2:B3"), "7|martes|7|miércoles");
        assert!(b.app.areas.iter().any(|a| a.1 == order(None)));
        b.action(order(None));
        assert!(b.app.menu.is_some());
        b.app.make(order(Some(Filled::Copy)));
        b.paint();
        assert_eq!(see(&mut b, "A2:B3"), "7|lunes|7|lunes");
        b.app.make(order(Some(Filled::Series)));
        b.paint();
        assert_eq!(see(&mut b, "A2:B3"), "8|martes|9|miércoles");
        let bold = |b: &mut Bench| {
            let v = b.app.sheet_view().unwrap();
            let h = v.sheet().unwrap();
            v.workbook.styles.font(v.workbook.styles.style(h.style(2, 0))).bold
        };
        assert!(bold(&mut b));
        b.app.make(order(Some(Filled::Contents)));
        b.paint();
        assert_eq!(see(&mut b, "A2:B3"), "8|martes|9|miércoles");
        assert!(!bold(&mut b));
        b.app.make(order(Some(Filled::Formats)));
        b.paint();
        assert_eq!(see(&mut b, "A2:B3"), "|||");
        assert!(bold(&mut b));
        // One step to undo, and with anything else it leaves.
        b.action(Action::Undo);
        b.paint();
        assert!(!bold(&mut b) && !b.app.areas.iter().any(|a| a.1 == order(None)));
        assert_eq!(see(&mut b, "A1:B1"), "7|lunes");
    }
}
