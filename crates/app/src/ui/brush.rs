//! The brush that copies the format of one place to others: with one click it paints once,
//! with two it goes on until Esc or another click on it.
//!
//! Each application gives its own [`Paint`] in [`App::pick_brush`]; the button, the clicks
//! and the keys are common.
use super::*;

/// A copied format.
pub(super) trait Paint {
    /// Gives it to what is selected now, or to what was clicked.
    fn paint(&self, app: &mut App);
}
pub(super) struct Brush {
    /// The format may only make sense in the file it comes from.
    tab: u64,
    /// It goes on after painting.
    locked: bool,
    format: std::rc::Rc<dyn Paint>,
}

impl Paint for document::edit::Brush {
    fn paint(&self, app: &mut App) {
        app.edit_word(|e, s| e.brush(s, self));
    }
}

impl App {
    /// The format at the cursor, in the applications with a brush.
    fn pick_brush(&mut self) -> Option<std::rc::Rc<dyn Paint>> {
        if self.is_presentation() {
            return self.slide_brush();
        }
        match self.view()? {
            View::Word(v) if v.slides.is_none() => Some(std::rc::Rc::new(v.editor()?.pick_format(v.current_selection()?)?)),
            View::Sheet(_) => self.pick_cells(),
            _ => None,
        }
    }
    /// Whether the format bar shows the brush.
    pub(super) fn can_copy_format(&self) -> bool {
        match self.view() {
            Some(View::Word(v)) => v.slides.is_none(),
            Some(View::Sheet(v)) => !v.workbook.sheets.is_empty(),
            _ => self.is_presentation(),
        }
    }
    /// The button: takes the format here, or puts the brush away.
    pub(super) fn take_brush(&mut self) {
        if self.brush.take().is_some() {
            return;
        }
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return };
        if let Some(format) = self.picked() {
            self.copied_look = Some((tab, format.clone()));
            self.brush = Some(Brush { tab, locked: false, format });
        }
    }
    /// `pick_brush`, or says why not.
    fn picked(&mut self) -> Option<std::rc::Rc<dyn Paint>> {
        let format = self.pick_brush();
        if format.is_none() {
            self.notify(if self.is_presentation() { "Elige antes un objeto" } else { "Pon el cursor en el texto cuyo formato quieres copiar" });
        }
        format
    }
    /// Keeps the format, as the brush, but nothing is painted until it is pasted.
    pub(super) fn keep_look(&mut self) {
        self.brush = None;
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return };
        if let Some(format) = self.picked() {
            self.copied_look = Some((tab, format));
        }
    }
    /// The format that was copied here.
    pub(super) fn look_to_paste(&self) -> Option<std::rc::Rc<dyn Paint>> {
        let tab = self.tabs.get(self.current)?.id;
        self.copied_look.as_ref().filter(|l| l.0 == tab).map(|l| l.1.clone())
    }
    pub(super) fn give_look(&mut self) {
        self.brush = None;
        match self.look_to_paste() {
            Some(f) => f.paint(self),
            None => self.notify("Copia antes un formato"),
        }
    }
    /// Second click on the button: to paint several times.
    pub(super) fn lock_brush(&mut self) {
        // The first click may have put away the one there was.
        if self.brush.is_none() {
            self.take_brush();
        }
        if let Some(b) = &mut self.brush {
            b.locked = true;
        }
    }
    /// The mouse was released on the content: paints there if there is a brush.
    pub(super) fn use_brush(&mut self) -> bool {
        let Some(b) = &self.brush else { return false };
        if self.tabs.get(self.current).is_none_or(|p| p.id != b.tab) {
            self.brush = None;
            return false;
        }
        let f = b.format.clone();
        if !b.locked {
            self.brush = None;
        }
        f.paint(self);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    #[test]
    fn paints_once_or_until_put_away() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        for t in ["uno", "dos", "tres"] {
            b.app.edit_word(|e, s| {
                let s = e.write(s, t, &[])?;
                e.split(s)
            });
        }
        let to = |b: &mut Bench, n: usize| {
            let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
            let mut s = v.editor().unwrap().start();
            for _ in 0..n {
                s.p = v.editor().unwrap().neighbor(s.p, 1).unwrap();
            }
            s.i = 1;
            v.go_to_pos((s, s));
            b.paint();
        };
        let align = |b: &Bench| {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            let e = v.editor().unwrap();
            let mut p = e.start().p;
            (0..3).map(|_| {
                let a = e.paragraph(p).unwrap().prop.align;
                p = e.neighbor(p, 1).unwrap();
                a == document::Align::Center
            }).collect::<Vec<_>>()
        };
        to(&mut b, 0);
        b.action(Action::HAlign(1));
        b.action(Action::Letters(letters::Op::Brush));
        assert!(b.app.brush.is_some());
        to(&mut b, 1);
        assert!(b.app.use_brush());
        assert_eq!(align(&b), [true, true, false]);
        assert!(b.app.brush.is_none());
        // Locked, it goes on until Esc.
        b.action(Action::Letters(letters::Op::Brush));
        b.app.lock_brush();
        to(&mut b, 2);
        b.app.use_brush();
        assert_eq!(align(&b), [true, true, true]);
        assert!(b.app.brush.is_some());
        b.key(Key::Esc, false);
        assert!(b.app.brush.is_none());
    }
    /// Given up with the button still down, it does not paint what was being chosen, with a modifier held or without.
    #[test]
    fn given_up_half_way() {
        for shift in [false, true] {
            let mut b = Bench::new();
            b.action(Action::NewDocument);
            b.app.edit_word(|e, s| e.paste_text(s, "uno dos tres\ncuatro cinco seis"));
            b.action(Action::Bold);
            b.action(Action::Letters(letters::Op::Brush));
            assert!(b.app.brush.is_some());
            let was = recover::version(&b.app.tabs[0]);
            let m = Mods { shift, ..Mods::default() };
            let mut place = |i| {
                let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) else { panic!() };
                let s = document::edit::TextPos { p: v.current_selection().unwrap().1.p, i };
                v.go_to_pos((s, s));
                b.paint();
                let r = b.app.caret_area();
                (r[0], r[1] + r[3] / 2.)
            };
            let (from, to) = (place(1), place(9));
            assert!(to.0 > from.0 + 10.);
            b.app.move_to(from.0, from.1);
            b.app.press(from.0, from.1, m, 1);
            b.app.move_to(to.0, to.1);
            b.app.key(Key::Esc, m, None);
            b.app.release(to.0, to.1);
            assert_eq!(recover::version(&b.app.tabs[0]), was, "{shift}");
            assert!(b.app.brush.is_none());
        }
    }
    /// It paints what is chosen, not when something else is dragged on the way there: the bar at the side, the border
    /// of a column or a shape.
    #[test]
    fn waits_for_what_is_chosen() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.app.edit(|e, v| {
            e.write(&mut v.workbook, 0, vec![(0, 0, "a".into()), (4, 2, "b".into()), (400, 0, "c".into())])?;
            e.insert_shape(&mut v.workbook, 0, [400., 200., 80., 40.], &::spreadsheet::shapes::Shape::new("rect"))
        }).unwrap();
        b.paint();
        let cell = |b: &mut Bench, f: u32, c: u32| b.app.sheet_view().unwrap().bbox(::spreadsheet::Range::single(f, c));
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::single(0, 0));
        b.action(Action::Bold);
        b.action(Action::Letters(letters::Op::Brush));
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::single(4, 2));
        b.paint();
        let bold = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().style(4, 2) != 0;
        let border = cell(&mut b, 0, 2);
        let bar = b.app.areas.iter().find(|a| matches!(a.1, Action::Bar(true))).expect("no bar").0;
        let (bar, z) = ((bar[0] + bar[2] / 2., bar[1] + 8.), b.app.sheet_view().unwrap().zoom());
        let origin = cell(&mut b, 0, 0);
        for (from, d) in [(bar, (0., 30.)), ((border[0] + border[2], origin[1] - 8.), (20., 0.)), ((origin[0] + 440. * z, origin[1] + 220. * z), (30., 30.))] {
            b.app.move_to(from.0, from.1);
            b.app.press(from.0, from.1, Mods::default(), 1);
            assert!(!matches!(b.app.dnd, Drag::No | Drag::Selection), "{from:?}");
            b.app.move_to(from.0 + d.0, from.1 + d.1);
            b.app.release(from.0 + d.0, from.1 + d.1);
            assert!(b.app.brush.is_some() && !bold(&mut b), "{from:?}");
            b.app.sheet_view().unwrap().shift(-1e6, -1e6);
            b.paint();
        }
        let at = cell(&mut b, 4, 2);
        b.app.move_to(at[0] + 9., at[1] + 9.);
        b.app.press(at[0] + 9., at[1] + 9., Mods::default(), 1);
        b.app.release(at[0] + 9., at[1] + 9.);
        assert!(b.app.brush.is_none() && bold(&mut b));
    }
}
