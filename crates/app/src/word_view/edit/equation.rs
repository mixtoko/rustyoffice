//! The equation under the cursor, and putting one in.
use super::*;
use document::equations::Equation;
use std::sync::Arc;

impl WordView {
    /// The equation that is selected: alone, or with the cursor on it when `cursor` is set.
    pub fn selected_equation(&self, cursor: bool) -> Option<(u32, Arc<Equation>)> {
        let e = self.editing.as_ref()?;
        let s = self.selection().ok()?;
        let (a, b) = if (s.0.p, s.0.i) <= (s.1.p, s.1.i) { s } else { (s.1, s.0) };
        let only = a.p == b.p && (b.i == a.i + 1 || cursor && a.i == b.i);
        if !only {
            return None;
        }
        e.ed.equation_at(a)
    }
}
