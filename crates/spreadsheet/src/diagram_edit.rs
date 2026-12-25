//! Diagrams of `ooxml::diagram` over the cells of a sheet.
use crate::edit::{Editor, R};
use crate::objects_many::{Hold, Item};
use crate::shape_copy::{Cells, LooseShape};
use crate::{Range, Workbook};
use ooxml::diagram::{read, Diagram, Drawn, Place};
use ooxml::tree::Tree;

impl Editor {
    /// The diagram object `k` was made as, with the texts it has now.
    pub fn diagram(&mut self, l: &Workbook, i: usize, k: usize) -> Option<Diagram> {
        let s = self.loose_shape(l, i, k)?;
        let open = "<x xmlns:xdr=\"urn:x\" xmlns:a=\"urn:a\" xmlns:r=\"urn:r\">";
        read(Tree::read(format!("{open}{}</x>", s.xml).as_bytes()).ok()?.root.child("grpSp")?)
    }
    /// Puts a diagram, laid out for a box of the sheet in pixels, in the place of the object `old` if there is
    /// one. Returns its number.
    pub fn put_diagram(&mut self, l: &mut Workbook, i: usize, old: Option<usize>, d: &Diagram, drawn: &Drawn, to: [f64; 4]) -> R<usize> {
        d.check()?;
        if drawn.letter() == 0. {
            return Err("los textos no caben en el diagrama".into());
        }
        let n = l.sheets.get(i).map_or(0, |h| h.objects.len()) + old.is_none() as usize;
        let xml = drawn.xml(Place::Sheet, (0., 0.), 1, &ooxml::numbered(d.kind.title(), n), &l.styles.theme, false).0;
        let s = LooseShape { xml, references: vec![], size: (to[2], to[3]) };
        self.whole(l, (i, Range::single(0, 0)), |e, l| {
            e.with_theme()?;
            if let Some(k) = old {
                e.remove_items(l, i, &[Item::Object(k)])?;
            }
            e.paste_shapes(l, i, &[(&s, to, Hold::Cells)], Cells::Apart(""))?.first().copied().ok_or_else(|| "no se puede poner aquí".into())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::diagram::{from_lines, Kind};

    fn width(s: &str, _: bool) -> f32 {
        s.chars().count() as f32 * 0.5
    }
    fn opened(b: &[u8]) -> (Workbook, Editor) {
        (Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
    }
    fn put(e: &mut Editor, l: &mut Workbook, old: Option<usize>, d: &Diagram) -> usize {
        e.put_diagram(l, 0, old, d, &d.lay_out((420., 240.), 16., &mut width), [100., 60., 560., 320.]).unwrap()
    }
    #[test]
    fn over_the_cells_and_changed_there() {
        for kind in Kind::ALL {
            let (mut l, mut e) = opened(&crate::blank::template("Hoja1").write().unwrap());
            let d = Diagram { kind, items: from_lines("Plan & do\n    Think\nCheck\nMend") };
            let k = put(&mut e, &mut l, None, &d);
            assert_eq!(e.diagram(&l, 0, k).as_ref(), Some(&d));
            let b = e.bytes(&l).unwrap();
            testdir::package::check("a diagram in a sheet", &b);
            let (mut r, mut e) = opened(&b);
            assert_eq!(e.diagram(&r, 0, 0).as_ref(), Some(&d));
            let more = Diagram { kind: Kind::Cycle, items: from_lines("One\nTwo") };
            let k = put(&mut e, &mut r, Some(0), &more);
            assert_eq!((r.sheets[0].objects.len(), e.diagram(&r, 0, k)), (1, Some(more)));
            e.undo(&mut r, false);
            assert_eq!(e.diagram(&r, 0, 0), Some(d));
        }
    }
}
