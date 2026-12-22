//! What a screen reader is told about a shape: its name and its text.
use super::{text_of, Editor};

impl Editor {
    /// Name (`cNvPr name`) and text of shape `id` of slide `i`; `None` if it is not there.
    pub fn shape_label(&mut self, i: usize, id: u32) -> Option<(String, String)> {
        let x = self.xml(i).ok()?;
        let e = x.0.root.find(id)?;
        let name = e.elems().next().and_then(|nv| nv.elems().find(|c| c.is("cNvPr"))).and_then(|c| c.attr("name")).unwrap_or_default();
        let mut s = String::new();
        text_of(e, &mut s);
        Some((name, s.trim_end().chars().take(4000).collect()))
    }
}
