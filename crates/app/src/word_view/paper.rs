//! What the print dialog needs to know.
use super::*;

impl WordView {
    /// First and last page of the selection, if anything is selected.
    pub fn selected_pages(&self) -> Option<(usize, usize)> {
        let (a, b) = self.sel.filter(|_| self.has_selection())?;
        Some((a.page_idx.min(b.page_idx), a.page_idx.max(b.page_idx)))
    }
}
