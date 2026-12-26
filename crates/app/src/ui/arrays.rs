//! Array formulas in the interface: Ctrl+Shift+Enter, and what the formula bar shows of them.
use super::*;
use ::spreadsheet::arrays::Fill;
use ::spreadsheet::{edit::Editor, r1c1};
use ::spreadsheet::{Range, Sheet, Workbook};

/// What the formula bar shows: `{=...}` for a formula with a fixed range, and the formula that
/// fills the cell, which is somewhere else, in a softer color.
pub(super) fn shown(l: &Workbook, h: &Sheet, f: u32, c: u32) -> (String, bool) {
    // A text that only looks like a formula is left alone.
    let own = |f: u32, c: u32| if h.formula(f, c).is_some() { r1c1::shown(l.editable(h, f, c), (f, c)) } else { l.editable(h, f, c) };
    match h.array(f, c) {
        Some(a) if a.fill != Fill::Table => {
            let p = a.anchor();
            let t = own(p.0, p.1);
            if a.fill == Fill::Fixed { (format!("{{{t}}}"), false) } else { (t, p != (f, c)) }
        }
        _ => (own(f, c), false),
    }
}
/// The text a cell is edited with, before `r1c1::shown`: any cell of a fixed array has its formula.
pub(super) fn edited(l: &Workbook, h: &Sheet, f: u32, c: u32) -> String {
    let p = h.array(f, c).filter(|a| a.fill == Fill::Fixed).map_or((f, c), |a| a.anchor());
    l.edit_text(h, p.0, p.1)
}
/// The value of a cell comes from the formula of another one.
pub(super) fn filled(h: &Sheet, f: u32, c: u32) -> bool {
    h.array(f, c).is_some_and(|a| a.anchor() != (f, c))
}

impl App {
    /// Ctrl+Shift+Enter: the formula being typed fills all the cells that were selected.
    pub(super) fn confirm_array(&mut self) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let (Some(c), View::Sheet(v)) = (&p.cell, &p.view) else { return };
        let (sheet, pos, over, text) = (c.sheet, c.pos, c.over, c.text(&v.workbook));
        if !text.trim_start().starts_with(['=', '{']) {
            self.confirm_cell(1, 0);
            return;
        }
        let Some(cell) = self.tabs.get_mut(self.current).and_then(|p| p.cell.take()) else { return };
        if let Some(v) = self.sheet_view().filter(|v| v.idx != sheet) {
            v.go_to_sheet(sheet);
        }
        match self.edit(|e, v| e.write_array(&mut v.workbook, sheet, over, &text)) {
            Some(r) => {
                if let Some(v) = self.sheet_view() {
                    v.choose(r);
                }
                self.mark();
            }
            None => {
                if let Some(v) = self.sheet_view() {
                    v.go_to_cell(pos.0, pos.1);
                }
                if let Some(p) = self.tabs.get_mut(self.current) {
                    p.cell = Some(cell);
                }
                self.mark();
            }
        }
    }
    /// Why a change to a cell of a fixed array was not accepted.
    pub(super) fn array_hint(&mut self, sheet: usize, f: u32, c: u32) {
        if self.sheet_view().is_some_and(|v| Editor::fixed_array(&v.workbook, sheet, f, c).is_some()) {
            self.notify("Es una fórmula matricial: confirma el cambio con Ctrl+Mayús+Intro");
        }
    }
    /// What was selected when a cell starts to be typed, in one piece.
    pub(super) fn typed_over(&mut self, pos: (u32, u32)) -> Range {
        let r = self.active().map(|a| a.1).filter(|r| r.contains(pos.0, pos.1) && self.ranges().len() == 1);
        r.unwrap_or(Range { f0: pos.0, c0: pos.1, f1: pos.0, c1: pos.1 })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    const CTRL_SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false };
    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    fn see(b: &mut Bench, s: &str) -> String {
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        let r = r(s);
        (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| v.workbook.visible(&h, f, c)).collect::<Vec<_>>().join("|")).collect::<Vec<_>>().join("/")
    }
    fn book() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "3".into()), (1, 0, "1".into()), (2, 0, "2".into())]));
        b.paint();
        b
    }
    fn choose(b: &mut Bench, s: &str) {
        b.app.sheet_view().unwrap().choose(r(s));
        b.paint();
    }
    fn bar(b: &mut Bench, s: &str) -> (String, bool) {
        let v = b.app.sheet_view().unwrap();
        shown(&v.workbook, &v.sheet().unwrap(), r(s).f0, r(s).c0)
    }

    /// Chosen in Preferences: what is typed and shown has numbers, and the formula is the same.
    #[test]
    fn references_with_numbers() {
        r1c1::set_for_thread(Some(true));
        let mut b = book();
        let own = |b: &mut Bench, f: u32, c: u32| b.app.sheet_view().unwrap().workbook.sheets[0].formula(f, c).map(|x| x.to_string());
        choose(&mut b, "C2");
        b.write("=SUMA(R1C1:R[1]C1)*2");
        b.key(Key::Enter, false);
        assert_eq!((see(&mut b, "C2"), own(&mut b, 1, 2).as_deref()), ("12".into(), Some("SUM($A$1:$A3)*2")));
        assert_eq!(bar(&mut b, "C2").0, "=SUMA(R1C1:R[1]C1)*2");
        // Edited and left as it was, nothing changes; the arrows point the same way.
        choose(&mut b, "C2");
        b.key(Key::F2, false);
        assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=SUMA(R1C1:R[1]C1)*2");
        b.key(Key::Enter, false);
        assert_eq!(own(&mut b, 1, 2).as_deref(), Some("SUM($A$1:$A3)*2"));
        choose(&mut b, "D1");
        b.write("=");
        b.key(Key::Left, false);
        assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=RC[-1]");
        b.key(Key::F4, false);
        assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=R1C3");
        b.key(Key::Enter, false);
        assert_eq!(own(&mut b, 0, 3).as_deref(), Some("$C$1"));
        // A sign begins a formula too, and a text is a text.
        choose(&mut b, "E1");
        b.write("+R1C1*2");
        b.key(Key::Enter, false);
        choose(&mut b, "E2");
        b.write("R1C1");
        b.key(Key::Enter, false);
        assert_eq!((see(&mut b, "E1:E2"), own(&mut b, 1, 4)), ("6/R1C1".into(), None));
        r1c1::set_for_thread(None);
        assert_eq!(bar(&mut b, "C2").0, "=SUMA($A$1:$A3)*2");
    }
    #[test]
    fn a_formula_spills_as_it_is_typed() {
        let mut b = book();
        choose(&mut b, "C1");
        b.write("=ORDENAR(A1:A3)");
        b.key(Key::Enter, false);
        assert_eq!(see(&mut b, "C1:C4"), "1/2/3/");
        assert_eq!((bar(&mut b, "C1"), bar(&mut b, "C2")), (("=ORDENAR(A1:A3)".into(), false), ("=ORDENAR(A1:A3)".into(), true)));
        // Typing over it blocks it, and Ctrl+Z brings it back.
        choose(&mut b, "C2");
        b.write("7");
        b.key(Key::Enter, false);
        assert_eq!(see(&mut b, "C1:C3"), "#¡DESBORDAMIENTO!/7/");
        b.key(Key::Char('z'), true);
        assert_eq!(see(&mut b, "C1:C3"), "1/2/3");
        // Supr on a cell it fills changes nothing.
        choose(&mut b, "C2:C3");
        b.key(Key::Delete, false);
        assert_eq!(see(&mut b, "C1:C3"), "1/2/3");
        choose(&mut b, "C1");
        b.key(Key::Delete, false);
        assert_eq!(see(&mut b, "C1:C3"), "//");
    }
    #[test]
    fn ctrl_shift_enter() {
        let mut b = book();
        choose(&mut b, "C1:C3");
        b.write("=A1:A3*2");
        b.app.key(Key::Enter, CTRL_SHIFT, None);
        assert_eq!((see(&mut b, "C1:C4"), bar(&mut b, "C2")), ("6/2/4/".into(), ("{=A1:A3*2}".into(), false)));
        assert!(!b.app.is_editing());
        // One of its cells edits the whole of it, but only that way.
        choose(&mut b, "C2");
        b.key(Key::F2, false);
        b.write("+1");
        b.key(Key::Enter, false);
        assert!(b.app.is_editing());
        b.app.key(Key::Enter, CTRL_SHIFT, None);
        assert_eq!(see(&mut b, "C1:C4"), "7/3/5/");
        b.key(Key::Char('z'), true);
        assert_eq!(see(&mut b, "C1:C4"), "6/2/4/");
        choose(&mut b, "C1:C2");
        b.key(Key::Delete, false);
        assert_eq!(see(&mut b, "C1:C4"), "6/2/4/");
        choose(&mut b, "C1:C3");
        b.key(Key::Delete, false);
        assert_eq!(see(&mut b, "C1:C4"), "///");
    }
}
