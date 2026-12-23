//! Objects that do not move, change size or go away by accident: the order that protects them and
//! how they look while chosen.
use super::*;

pub(super) use presentation::edit::{HELD, SIZED};

impl SlidesView {
    /// Whether something chosen cannot move. As in LibreOffice, then nothing of it does.
    pub(super) fn held(&self) -> bool {
        self.sel.iter().filter_map(|id| self.shape(*id)).any(|f| f.lock.place)
    }
    /// Whether what is chosen cannot be sized or turned together.
    pub(super) fn all_held(&self) -> bool {
        self.sel.iter().filter_map(|id| self.shape(*id)).any(|f| f.lock.any())
    }
    /// Whether everything chosen has its place and its size protected.
    fn protected(&self) -> bool {
        let mut v = self.sel.iter().filter_map(|id| self.shape(*id)).peekable();
        v.peek().is_some() && v.all(|f| f.lock.place && f.lock.size)
    }
}
/// Its line in the menu of a shape.
pub(super) fn entry(v: &SlidesView) -> bar::Choice {
    op(if v.protected() { "Quitar la protección de posición y tamaño" } else { "Proteger posición y tamaño" }, "", obj(OpO::Protect))
}
/// Handles that cannot be taken: small and grey.
pub(super) fn marks(o: &mut Vec<Command>, at: &[(f32, f32)], t: &Theme) {
    o.extend(at.iter().map(|(x, y)| Command::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: t.muted }));
}

impl App {
    pub(super) fn protect_objects(&mut self) {
        let done = self.with_slides(|v, f| {
            v.leave_text();
            v.ensure(f);
            if v.sel.is_empty() {
                return Err("Elige antes un objeto".into());
            }
            let on = !v.protected();
            v.editor.as_mut().ok_or("no se puede editar")?.set_lock(v.current, &v.sel, Some(on), Some(on))?;
            Ok(on)
        });
        if let Some(on) = done {
            self.notify(if on { "Posición y tamaño protegidos" } else { "Posición y tamaño sin proteger" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::dialog::Act;
    use super::*;
    use crate::ui::tests::Bench;

    fn at(b: &mut Bench, id: u32) -> [f32; 4] {
        b.paint();
        b.app.slides().unwrap().shape(id).unwrap().bbox
    }
    fn note(b: &Bench) -> String {
        b.app.tabs[b.app.current].note.clone().unwrap_or_default()
    }
    fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
        b.app.move_to(from.0, from.1);
        b.app.press(from.0, from.1, Mods::default(), 1);
        b.app.move_to(to.0, to.1);
        b.app.release(to.0, to.1);
        b.paint();
    }

    #[test]
    fn mouse_and_keys_leave_it_where_it_is() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let other = e.insert_shape(0, 0, [400., 100., 100., 100.]).unwrap();
        v.sel = vec![id];
        let was = at(&mut b, id);
        b.app.make(obj(OpO::Protect));
        assert_eq!(at(&mut b, id), was);
        let v = b.app.slides().unwrap();
        assert!(v.shape(id).unwrap().lock.place && v.shape(id).unwrap().lock.size);
        let (middle, corner) = (v.to_screen(None, (200., 150.)), v.to_screen(None, (300., 200.)));
        for from in [middle, corner] {
            drag(&mut b, from, (from.0 + 40., from.1 + 30.));
            assert_eq!((at(&mut b, id), note(&b).as_str()), (was, HELD));
            assert!(b.app.slides().unwrap().text.is_none());
            b.app.tabs[b.app.current].note = None;
        }
        for k in [Key::Left, Key::Delete, Key::Backspace] {
            b.app.key(k, Mods::default(), None);
            assert!(note(&b).contains("protegida"), "{k:?}");
        }
        // With another one that is not, neither moves.
        let v = b.app.slides().unwrap();
        v.sel = vec![other, id];
        let from = v.to_screen(None, (450., 150.));
        drag(&mut b, from, (from.0 + 40., from.1));
        assert_eq!(at(&mut b, other)[0], 400.);
        // Its text can still be written.
        b.app.slides().unwrap().sel = vec![id];
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
        assert!(b.app.slides().unwrap().text.is_some());
        b.app.key(Key::Esc, Mods::default(), None);
        // Free again, it moves.
        b.app.make(obj(OpO::Protect));
        b.paint();
        b.app.key(Key::Right, Mods::default(), None);
        assert!(at(&mut b, id)[0] > was[0]);
    }
    #[test]
    fn dialog_lets_go_moves_and_holds_in_one_step() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        v.sel = vec![id];
        b.paint();
        const HOLD: u8 = 16;
        // Moved and held at once.
        b.app.make(obj(OpO::Format(0)));
        b.app.dialog.as_mut().unwrap().set(10, "2,54");
        b.app.dialog_action(Act::Toggle(HOLD));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        assert!((at(&mut b, id)[0] - 72.).abs() < 0.1);
        assert!(b.app.slides().unwrap().shape(id).unwrap().lock.size, "it goes with the place");
        // Held, a place typed is refused and the dialog says it.
        b.app.make(obj(OpO::Format(0)));
        b.app.dialog.as_mut().unwrap().set(10, "5");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_some());
        // Let go in the same dialog, it goes through.
        b.app.dialog_action(Act::Toggle(HOLD));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        assert!((at(&mut b, id)[0] - 141.7).abs() < 0.1);
        b.app.make(Action::Undo);
        assert!((at(&mut b, id)[0] - 72.).abs() < 0.1);
        assert!(b.app.slides().unwrap().shape(id).unwrap().lock.place);
    }
}
