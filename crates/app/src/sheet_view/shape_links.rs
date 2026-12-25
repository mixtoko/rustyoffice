//! The links of the text of the shapes over the cells: where they are seen, and those of the text that is
//! being written.
use super::shapes::in_corners;
use super::writing::Writing;
use spreadsheet::objects_many::Item;
use super::*;
use layout::PageLink;
use ooxml::text_edit::{self as text, BodyPos, TextFormat};
use ooxml::tree::Elem;
use spreadsheet::shapes::Written;
use std::sync::Arc;

/// A link in view: its corners in the window, where it leads and what is read with the pointer over it.
#[derive(Clone, Debug)]
pub struct SeenLink {
    pub corners: [(f32, f32); 4],
    pub target: Arc<str>,
    pub tip: String,
}
/// Of a shape at `x`, `y` where a point is `k`.
pub(super) fn seen(l: &PageLink, w: &Written, (x, y): (f32, f32), k: f32) -> SeenLink {
    let [a, b, wide, high] = l.bbox;
    let (cx, cy) = (a + wide / 2., b + high / 2.);
    let (sin, cos) = l.turn.to_radians().sin_cos();
    let corners = [(a, b), (a + wide, b), (a + wide, b + high), (a, b + high)].map(|(px, py)| {
        let (dx, dy) = (px - cx, py - cy);
        (x + (cx + dx * cos - dy * sin) * k, y + (cy + dx * sin + dy * cos) * k)
    });
    let runs = w.body.all_items("p").flat_map(|p| &p.children);
    let of_it = |h: &&ooxml::xml::Node| h.rel("id").is_some_and(|id| w.links.iter().any(|x| x.0 == id && x.1 == l.target));
    let tip = runs.filter_map(|r| r.path(&["rPr", "hlinkClick"])).find(of_it).and_then(|h| h.attr("tooltip")).unwrap_or("").to_string();
    SeenLink { corners, target: l.target.clone(), tip }
}
impl SheetView {
    /// The link of a shape at a point, before turning over a sheet that goes from right to left.
    pub fn shape_link_at(&self, x: f32, y: f32) -> Option<&SeenLink> {
        if !inside(self.body(), x, y) {
            return None;
        }
        self.letters.links.iter().rev().find(|l| in_corners(&l.corners, (x, y)))
    }
}

impl SheetView {
    /// Where the object that is seen at a point leads, or the one of a group that is there. As `shape_link_at`.
    pub fn object_link_at(&self, x: f32, y: f32) -> Option<Arc<spreadsheet::ObjectLink>> {
        let Item::Object(k) = self.item_at(x, y).filter(|_| inside(self.body(), x, y))? else { return None };
        let h = self.workbook.sheets.get(self.idx)?;
        let content = &h.objects.get(k)?.content;
        if let Content::Group(g) = content {
            let (b, _) = self.object_boxes(k).find(|b| inside(b.1, x, y))?;
            // What is in it is not turned over with the sheet.
            let p = (if h.rtl { 2. * b[0] + b[2] - x } else { x }, y);
            let mut there = g.placed(b).filter(|(b, c)| Placed(*b, 0, self.area, c.turn().unwrap_or(0.)).holds_anywhere(p.0, p.1)).map(|m| m.1.link().cloned());
            // The front one, whether it leads somewhere or not.
            if let Some(l) = there.by_ref().last().flatten() {
                return Some(l);
            }
        }
        content.link().cloned()
    }
}

impl Writing {
    /// The link at the cursor or at the start of what is chosen: where it leads, what it says and its place.
    pub fn link(&self) -> Option<(Arc<str>, String, BodyPos, BodyPos)> {
        let (h, a, b) = text::link_at(self.body(), self.range().0)?;
        let id = h.attr("id")?;
        let to = self.links.iter().find(|l| l.0 == id)?.1.clone();
        Some((to, h.attr("tooltip").unwrap_or_default(), a, b))
    }
    /// The number of a link that leads there, which it may already have.
    pub fn number_of(links: &mut Vec<(String, Arc<str>)>, to: &str) -> String {
        if let Some(l) = links.iter().find(|l| *l.1 == *to) {
            return l.0.clone();
        }
        let id = (links.len()..).map(|n| format!("new{n}")).find(|id| links.iter().all(|l| l.0 != *id)).unwrap_or_default();
        links.push((id.clone(), to.into()));
        id
    }
    /// Puts a link in a stretch, or takes away those that it has.
    pub fn set_link(&mut self, a: BodyPos, b: BodyPos, to: Option<&str>, tip: &str) {
        let f = TextFormat::Link(to.map(|to| ("r:id".into(), Self::number_of(&mut self.links, to), String::new(), Some(tip.to_string()))));
        let (cur, anchor) = (self.cur, self.anchor);
        self.act(false, |t, x, p| {
            text::format_value(t, x, a, b, &f, p);
            cur
        });
        self.anchor = anchor;
    }
    /// The links that some paragraphs have.
    pub fn links_of(&self, v: &[Elem]) -> Vec<(String, Arc<str>)> {
        let mut used = std::collections::HashSet::new();
        v.iter().for_each(|e| e.walk(&mut |e| used.extend(e.is("hlinkClick").then(|| e.attr("id")).flatten())));
        self.links.iter().filter(|l| used.contains(&l.0)).cloned().collect()
    }
}
