//! A place in the stack chosen by pointing: in front of, or behind, another object.
use super::*;

impl App {
    /// The next click says next to which one the chosen shapes go.
    pub(super) fn pick_beside(&mut self, front: bool) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        v.leave_text();
        if v.sel.is_empty() {
            return self.notify("Elige antes un objeto");
        }
        v.extra.beside = Some((v.sel.clone(), front));
        self.notify("Pulsa el otro objeto; Esc para dejarlo");
    }
    pub(super) fn put_beside(&mut self, p: (f32, f32)) {
        let Some(v) = self.slides() else { return };
        let Some((ids, front)) = v.extra.beside.take() else { return };
        // Under what is being placed there may be another one.
        let other = v.shapes().iter().rev().find(|f| !ids.contains(&f.id) && super::mouse::over(f, p.0, p.1, 2.)).map(|f| f.id);
        let Some(other) = other else { return };
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.z_beside(v.current, &ids, other, front));
    }
}
