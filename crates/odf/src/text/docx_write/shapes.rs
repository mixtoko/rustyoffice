//! Drawing shapes in a DOCX: `wps:wsp`, and `wpg:wgp` for the groups.
use super::*;
use ooxml::contour::Contour;
use std::sync::Arc;
use crate::slides::model::Kind;
use crate::slides::write_pptx::in_text;

struct Host<'w, 'd, 'r> {
    w: &'w mut DocxWriter<'d>,
    rels: &'r mut Rels,
    texts: &'w [(u32, Vec<Block>)],
    charts: &'w [Chart],
}
impl in_text::Host for Host<'_, '_, '_> {
    fn text(&mut self, id: u32) -> Option<String> {
        let blocks = &self.texts.iter().find(|t| t.0 == id)?.1;
        let mut b = String::new();
        let saved = self.w.change.take();
        self.w.blocks(blocks, &mut b, self.rels);
        self.w.change = saved;
        if !b.ends_with("</w:p>") {
            b.push_str("<w:p/>");
        }
        Some(b)
    }
    fn image(&mut self, m: usize) -> Option<String> {
        self.w.middle(m, self.rels)
    }
    fn pattern(&self, m: usize) -> Option<String> {
        let (prst, front, behind) = render::pattern::of_picture(&self.w.d.media.get(m)?.1)?;
        Some(crate::slides::pattern_name(prst, front, behind))
    }
    fn chart(&mut self, i: usize) -> Option<String> {
        // Word does not put those of Office 2016 in a group: only the usual one it looks like goes.
        let c = self.charts.get(i).filter(|c| !c.xml.is_empty())?;
        self.w.charts.push(Chart { xml: c.xml.clone(), book: c.book.clone(), link: c.link.clone().filter(|_| c.modern.is_none()), ..Default::default() });
        Some(self.rels.set("chart", &format!("charts/chart{}.xml", self.w.charts.len()), false))
    }
    fn number(&mut self, id: u32) -> Option<u32> {
        self.w.glued_number(id)
    }
    fn site(&self, id: u32, point: u32) -> Option<u32> {
        crate::slides::glue::exact_site(self.w.d.glued.get(&id)?, point)
    }
    fn next(&mut self) -> u32 {
        self.w.docpr += 1;
        self.w.docpr - 1
    }
}

impl DocxWriter<'_> {
    /// The fill of a text box that is more than a colour.
    pub(super) fn fill_of(&mut self, s: &crate::slides::model::Shape, rels: &mut Rels) -> String {
        in_text::fill_xml(s, &mut Host { w: self, rels, texts: &[], charts: &[] })
    }

    /// The identifier of a shape that some line is glued to: the same one wherever it is said.
    fn glued_number(&mut self, id: u32) -> Option<u32> {
        if !self.d.glued.contains_key(&id) {
            return None;
        }
        Some(*self.glued_numbers.entry(id).or_insert_with(|| {
            self.docpr += 1;
            self.docpr - 1
        }))
    }
    pub(super) fn figure(&mut self, f: &Figure, rels: &mut Rels) -> String {
        let s = &f.shape;
        let group = matches!(s.kind, Kind::Group(_));
        let g = in_text::graphic(s, &mut Host { w: self, rels, texts: &f.texts, charts: &f.charts });
        let name = if s.name.is_empty() { ooxml::numbered(if group { "Grupo" } else { "Forma" }, self.docpr) } else { s.name.clone() };
        self.own_number = s.id.and_then(|i| self.glued_number(i));
        self.map = s.map.clone();
        self.kept = f.kept.word();
        self.framed = f.kept.word.clone();
        let mut anchor = f.anchor.clone();
        if let Some(c) = anchor.as_mut().and_then(|a| a.contour.as_mut()).filter(|c| c.is_whole()) {
            if let Some(found) = outline(&g, f.size(), &mut self.outlined).and_then(|p| Contour::new(p, c.through, false)) {
                *c = Arc::new(found);
            }
        }
        let d = self.drawing(s.bbox.w.max(0), s.bbox.h.max(0), anchor.as_ref(), &name, s.description.as_deref().unwrap_or(""), &g);
        let asked = f.room.map(emu);
        let d = if f.anchor.is_none() && asked != [0; 4] {
            let [t, r, b, l] = asked;
            d.replacen("<wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>", &format!("<wp:effectExtent l=\"{l}\" t=\"{t}\" r=\"{r}\" b=\"{b}\"/>"), 1)
        } else {
            d
        };
        format!("<mc:AlternateContent><mc:Choice Requires=\"{}\">{d}</mc:Choice></mc:AlternateContent>", if group { "wpg" } else { "wps" })
    }
}

/// What the text goes round of the shape that some DrawingML has first, if it is not a box and
/// there is something `left` to spend on it.
pub(in crate::text) fn outline(g: &str, size: (f32, f32), left: &mut usize) -> Option<Vec<[f32; 2]>> {
    let (from, name) = ["prstGeom", "custGeom"].iter().filter_map(|n| Some((g.find(&format!("<a:{n}"))?, n))).min()?;
    let end = format!("</a:{name}>");
    let to = from + g[from..].find(&end)? + end.len();
    *left = left.checked_sub((to - from).max(2_000))?;
    let x = format!("<x xmlns:a=\"a\" xmlns:r=\"r\">{}</x>", &g[from..to]);
    render::silhouette::of_geometry(ooxml::xml::Node::read(x.as_bytes()).ok()?.children.first()?, size.0, size.1)
}

#[test]
fn there_is_an_end_to_the_outlines_that_are_looked_for() {
    let g = "<a:prstGeom prst=\"triangle\"><a:avLst/></a:prstGeom>";
    let mut left = 5_000;
    let found = [0; 4].map(|_| outline(g, (100., 50.), &mut left).is_some());
    assert_eq!(found, [true, true, false, false]);
}
