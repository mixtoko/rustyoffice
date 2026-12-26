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
}
