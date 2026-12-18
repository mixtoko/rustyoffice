//! What the print dialog needs to know.
use super::*;

impl VistaWord {
    /// First and last page of the selection, if anything is selected.
    pub fn paginas_elegidas(&self) -> Option<(usize, usize)> {
        let (a, b) = self.sel.filter(|_| self.hay_seleccion())?;
        Some((a.pag.min(b.pag), a.pag.max(b.pag)))
    }
}
