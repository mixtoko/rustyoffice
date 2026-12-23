//! Shapes of a text document, read by the reader of drawings and presentations.
use super::*;

/// Type of a preset shape that carries text of the document. With `ooxml-` LibreOffice Writer puts
/// that text out of its place; the outline is written in both cases.
pub const PRESET: &str = "preset-";

/// What `read` finds: the shape of each job, the media they name and what could not be read.
#[derive(Default)]
pub struct Found {
    pub shapes: Vec<Option<Shape>>,
    pub media: Vec<Medium>,
    pub warnings: Vec<String>,
}

/// Reads the shapes under each job (with whether it comes from `styles.xml`). In every shape of the
/// trees, `id` is the number that its `draw:id` says.
pub fn read(content: &El, styles: &El, jobs: &[(El, bool)], z: &mut Zip) -> Found {
    let o = open(content, styles, z);
    let mut p = Pres::default();
    let mut shapes = vec![];
    for (e, in_styles) in jobs {
        let mut v = vec![];
        o.shapes(e, if *in_styles { Scope::Styles } else { Scope::Content }, &mut p, &mut v, 0);
        shapes.push(v.pop());
    }
    if !p.objects.is_empty() {
        // In a group of a DOCX there is no place for them.
        p.warnings.insert("los objetos incrustados se convierten en imágenes".into());
    }
    let numbers: HashMap<u32, u32> = o.ids.borrow().iter().filter_map(|(s, n)| Some((*n, s.parse().ok()?))).collect();
    fn renumber(f: &mut Shape, m: &HashMap<u32, u32>) {
        f.id = f.id.and_then(|i| m.get(&i).copied());
        f.link = None;
        if let Some(Fill::Gradient(g)) = &mut f.fill {
            // In ODF the gradient does not turn with the shape.
            g.angle = (g.angle - f.bbox.rot as f32).rem_euclid(360.);
        }
        if let Kind::Group(v) = &mut f.kind {
            v.iter_mut().for_each(|h| renumber(h, m));
        }
    }
    shapes.iter_mut().flatten().for_each(|f| renumber(f, &numbers));
    Found { shapes, media: p.media, warnings: p.warnings.into_iter().collect() }
}
