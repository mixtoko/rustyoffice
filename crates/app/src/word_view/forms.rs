//! Where the form fields are on the page: they are shaded, as in other programs, only on screen.
use super::*;

const SHADE: u32 = 0x5B7FA6;

/// The stretches of each paragraph in fields, for a version of the document.
#[derive(Default)]
pub(super) struct Shades {
    version: Option<u64>,
    spans: std::collections::HashMap<u32, Vec<(u32, u32)>>,
}
impl WordView {
    /// Looks for the fields again if the document has changed.
    pub(super) fn collect_forms(&mut self) {
        let Some(e) = self.editing.as_ref().map(|e| &e.ed) else { return };
        if !e.doc.forms {
            if !self.shades.spans.is_empty() {
                self.shades = Shades::default();
            }
            return;
        }
        if self.shades.version != Some(e.version()) {
            self.shades = Shades { version: Some(e.version()), spans: e.form_ranges() };
        }
    }
    pub(super) fn paint_forms(&self, g: &Page, o: &mut Vec<Command>) {
        if self.shades.spans.is_empty() {
            return;
        }
        for t in &g.texts {
            let Some(v) = self.shades.spans.get(&t.source.p) else { continue };
            let (begin, until) = (t.source.begin, t.until());
            for (a, b) in v[v.partition_point(|x| x.1 <= begin)..].iter().take_while(|x| x.0 < until) {
                let (a, b) = ((*a).max(t.source.begin), (*b).min(t.until()));
                if a < b {
                    let x = |i: u32| edit::x_of(t, if t.source.fixed { (i > t.source.begin) as usize } else { (i - t.source.begin) as usize });
                    o.push(Command::Overlay { x: t.x + x(a), y: t.y, w: x(b) - x(a), h: t.h, color: SHADE, alpha: 0.16 });
                }
            }
        }
    }
    /// The cursor, or the end of what is selected, in the window.
    pub fn cursor_screen(&self) -> Option<(f32, f32)> {
        let (_, b) = self.sel?;
        let t = self.pages.get(b.page_idx)?.texts.get(b.txt)?;
        let (x, y) = self.origin(b.page_idx);
        Some((x + (t.x + edit::x_of(t, b.byte)) * self.k(), y + (t.y + t.h / 2.) * self.k()))
    }
}
