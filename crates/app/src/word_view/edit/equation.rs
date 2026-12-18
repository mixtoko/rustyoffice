//! The equation under the cursor, and putting one in.
use super::*;
use documento::ecuaciones::Ecuacion;
use std::sync::Arc;

impl VistaWord {
    /// The equation that is selected: alone, or with the cursor on it when `cursor` is set.
    pub fn ecuacion_elegida(&self, cursor: bool) -> Option<(u32, Arc<Ecuacion>)> {
        let e = self.edita.as_ref()?;
        let s = self.seleccion().ok()?;
        let (a, b) = if (s.0.p, s.0.i) <= (s.1.p, s.1.i) { s } else { (s.1, s.0) };
        let solo = a.p == b.p && (b.i == a.i + 1 || cursor && a.i == b.i);
        if !solo {
            return None;
        }
        e.ed.ecuacion_en(a)
    }
}
