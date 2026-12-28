//! Shapes of a Word document (`wps:wsp`, `wpg:wgp`), read by the reader of presentations.
use super::*;

/// Reads the shapes of one document, which share its theme.
pub struct Shapes<'b> {
    z: Zip<'b>,
    c: Layers,
    p: Pres,
    charts: crate::chart::Budget,
}

impl<'b> Shapes<'b> {
    pub fn new(package: &'b [u8], theme: Option<Node>) -> Option<Shapes<'b>> {
        let format = theme.map(|node| Rc::new(Part { node, rels: HashMap::new() }));
        let theme = format.as_ref().map(|t| Theme::read(&t.node)).unwrap_or_default();
        Some(Shapes { z: Zip::from_bytes(package).ok()?, c: Layers { slide: None, layout: None, master: None, theme, format }, p: Pres::default(), charts: Default::default() })
    }

    /// The shape inside `tree`, written with the names of a slide. `target` is the part of a
    /// relationship, or the address outside of the document.
    pub fn read(&mut self, tree: Node, target: &dyn Fn(&str) -> Option<(String, bool)>) -> Option<Shape> {
        let mut rels = HashMap::new();
        tree.walk(&mut |n| {
            for k in ["embed", "link"] {
                if let Some((id, (target, external))) = n.rel(k).and_then(|i| Some((i, target(i)?))) {
                    rels.insert(id.to_string(), Rel { kind: "image".into(), target, external });
                }
            }
            if let Some((id, (target, _))) = n.rel("id").filter(|_| n.is("chart")).and_then(|i| Some((i, target(i).filter(|t| !t.1)?))) {
                rels.insert(id.to_string(), Rel { kind: "chart".into(), target, external: false });
            }
        });
        let part = Part { node: Node::default(), rels };
        let mut r = Reader { z: &mut self.z, parts: HashMap::new(), p: std::mem::take(&mut self.p), default: None, shows: vec![], shapes: 0, known_charts: Default::default(), charts: std::mem::take(&mut self.charts), objects: Default::default(), diagrams: Default::default(), hatch_actual: None, group_fill: None, group_box: Rect::default(), slide_parts: vec![], table_styles: None, area: None, of_text: true };
        let mut v = vec![];
        r.tree(&tree, &part, &self.c, &mut v, Step::default(), 0, false);
        (self.p, self.charts) = (r.p, r.charts);
        if !self.p.objects.is_empty() {
            self.p.objects.clear();
            self.p.warnings.insert("los objetos incrustados se convierten en imágenes".into());
        }
        v.pop()
    }

    /// The charts of the last shape that was read, by the number they have in it.
    pub fn charts(&mut self) -> Vec<ChartPart> {
        std::mem::take(&mut self.p.charts)
    }

    /// Path in the package of a picture of the shapes.
    pub fn medium(&self, i: usize) -> Option<&str> {
        self.p.media.get(i).map(|m| m.origin.as_str())
    }

    /// One of those pictures that is not in the package, as those of a pattern: it was made here.
    pub fn made(&mut self, name: &str) -> Option<Vec<u8>> {
        name.starts_with('\0').then(|| self.z.read(name))?
    }

    pub fn warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.p.warnings).into_iter().collect()
    }
}
