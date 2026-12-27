//! Where the form fields are on the page: they are shaded, as in other programs, only on screen.
use super::*;

const SHADE: u32 = 0x5B7FA6;
/// What may be changed of a document that is protected.
const OPEN: u32 = 0xE0A800;

/// The stretches of each paragraph in fields, for a version of the document.
#[derive(Default)]
pub(crate) struct Shades {
    version: Option<u64>,
    spans: std::collections::HashMap<u32, Vec<(u32, u32)>>,
}
/// A background under those stretches of a page.
fn shade(spans: &std::collections::HashMap<u32, Vec<(u32, u32)>>, g: &Page, alpha: f32, o: &mut Vec<Command>) {
    for t in &g.texts {
        let Some(v) = spans.get(&t.source.p) else { continue };
        let (begin, until) = (t.source.begin, t.until());
        for (a, b) in v[v.partition_point(|x| x.1 <= begin)..].iter().take_while(|x| x.0 < until) {
            let (a, b) = ((*a).max(begin), (*b).min(until));
            if a < b {
                let x = |i: u32| edit::x_of(t, t.byte_of(i));
                o.push(t.over(Command::Overlay { x: t.x + x(a), y: t.y, w: x(b) - x(a), h: t.h, color: SHADE, alpha }));
            }
        }
    }
}
impl WordView {
    /// Looks for the fields again if the document has changed.
    pub(super) fn collect_forms(&mut self) {
        let Some(e) = self.editing.as_mut().map(|e| &mut e.ed) else { return };
        e.look_for_spans();
        if let Some(m) = self.merge_shades.as_mut().filter(|m| m.version != Some(e.version())) {
            (m.version, m.spans) = (Some(e.version()), Default::default());
            for f in e.merge_fields() {
                m.spans.entry(f.p).or_default().push((f.a, f.b));
            }
        }
        if !e.doc.forms {
            if !self.shades.spans.is_empty() {
                (self.shades.version, self.shades.spans) = Default::default();
            }
            return;
        }
        if self.shades.version != Some(e.version()) {
            (self.shades.version, self.shades.spans) = (Some(e.version()), e.form_ranges());
        }
    }
    pub(crate) fn paint_forms(&self, g: &Page, o: &mut Vec<Command>) {
        let ed = self.editing.as_ref().map(|e| &e.ed).filter(|e| e.protection().is_some());
        for (t, e) in g.texts.iter().filter_map(|t| Some((t, ed?))) {
            let v = e.open_in(t.source.p);
            let (begin, until) = (t.source.begin, t.until());
            // They are in order.
            for (a, b) in v[v.partition_point(|x| x.1 < begin)..].iter().take_while(|x| x.0 <= until).filter(|x| x.0 <= until && x.1 >= begin && (x.0 < until || x.1 > begin || x.0 == x.1)) {
                let (a, b) = ((*a).max(begin), (*b).min(until));
                let x = |i: u32| edit::x_of(t, t.byte_of(i));
                // An empty one is seen too: there is where to write.
                o.push(t.over(Command::Overlay { x: t.x + x(a), y: t.y, w: (x(b) - x(a)).max(4.), h: t.h, color: OPEN, alpha: 0.22 }));
            }
        }
        if !self.shades.spans.is_empty() {
            shade(&self.shades.spans, g, 0.16, o);
        }
        if let Some(m) = &self.merge_shades {
            shade(self.preview_places().unwrap_or(&m.spans), g, 0.3, o);
        }
    }
    /// The cursor, or the end of what is selected, in the window.
    pub fn cursor_screen(&self) -> Option<(f32, f32)> {
        let (_, b) = self.sel?;
        let t = self.pages.get(b.page_idx)?.texts.get(b.txt)?;
        let (x, y) = self.origin(b.page_idx);
        let at = t.at(edit::x_of(t, b.byte));
        Some((x + at.0 * self.k(), y + at.1 * self.k()))
    }
}
