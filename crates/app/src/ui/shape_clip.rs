//! Copying the shapes, lines and groups of a sheet: they are pasted as shapes in another sheet, a
//! slide or a text, and as a picture anywhere else.
use super::clip_io::Picture;
use super::*;
use crate::clip::{self, Render};
use ::spreadsheet::shape_copy::{LooseShape, Reference};
use presentation::edit::SheetShape;

struct ShapeOut {
    shape: Vec<u8>,
    picture: Picture,
}
impl Render for ShapeOut {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::SHAPES, clip::PNG]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        if mime == clip::SHAPES { Some(self.shape.clone()) } else { self.picture.render(mime) }
    }
}

impl App {
    /// The object `k` of the sheet in view, which is neither a picture nor a chart. False if it
    /// cannot be copied, or not whole when it is going to be `cut`; then it is said.
    pub(super) fn copy_sheet_shape(&mut self, k: usize, cut: bool) -> bool {
        // For what the shape has and is not known here.
        self.load_editing();
        let fonts = &mut self.fonts;
        let Some(p) = self.tabs.get_mut(self.current) else { return false };
        let View::Sheet(v) = &mut p.view else { return false };
        let (i, Some(h)) = (v.idx, v.sheet()) else { return false };
        let Some(o) = h.objects.get(k) else { return false };
        if matches!(o.content, ::spreadsheet::Content::Slicer(_) | ::spreadsheet::Content::Other(_)) {
            self.notify("Este objeto no se puede copiar");
            return false;
        }
        let [_, _, w, high] = ::spreadsheet::objects::bbox(&h, &o.anchor).map(|v| v as f32);
        let commands = v.drawn_object(k, w, high, fonts);
        // A line has no height, and those of a shape go half out of it.
        let edge = 3.;
        let picture = Picture { commands, area: [-edge, -edge, w + 2. * edge, high + 2. * edge], ppi: 96. };
        let shape = p.editor.as_mut().and_then(|e| {
            let s = e.loose_shape(&v.workbook, i, k)?;
            let (mut pictures, mut links) = (vec![], vec![]);
            for (id, r) in s.references {
                match r {
                    Reference::Picture(ext, b) => pictures.push((id, ext, b)),
                    Reference::Link(to) => links.push((id, to)),
                }
            }
            let theme = e.theme_part();
            SheetShape { xml: s.xml, pictures, links, size: (s.size.0 as f32 * 0.75, s.size.1 as f32 * 0.75) }.bytes(theme.as_deref())
        });
        match shape {
            Some(shape) => self.offer(ShapeOut { shape, picture }),
            None if cut => {
                self.notify("Este objeto solo se puede copiar como imagen: no se ha cortado");
                return false;
            }
            None => {
                self.offer(picture);
                self.notify("Copiado como imagen");
            }
        }
        true
    }
    /// A shape copied from a sheet, in the one in view. False if that is not what there is.
    pub(super) fn paste_sheet_drawing(&mut self, b: &[u8]) -> bool {
        if !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        let Some(s) = clip::guarded(|| SheetShape::read(b)) else { return false };
        if !self.can_edit() {
            return true;
        }
        let Some((sheet, _, at)) = self.active() else { return true };
        let pictures = s.pictures.into_iter().map(|(id, ext, b)| (id, Reference::Picture(ext, b)));
        let references = pictures.chain(s.links.into_iter().map(|(id, to)| (id, Reference::Link(to)))).collect();
        let shape = LooseShape { xml: s.xml, references, size: (s.size.0 as f64 / 0.75, s.size.1 as f64 / 0.75) };
        if let Some(k) = self.edit(|e, v| e.paste_shape(&mut v.workbook, sheet, at, &shape)) {
            self.choose_picture(k);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::clip::{Memory, Offer};
    use ::spreadsheet::shapes::Shape;
    use ::spreadsheet::Content;

    fn sheet() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        b.paint();
        let mut s = Shape::new("ellipse");
        s.text = "Total".into();
        b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [100., 60., 160., 80.], &s));
        b.paint();
        b.app.sheet_view().unwrap().selected = Some(0);
        b
    }
    fn copy(b: &mut Bench, a: Action) -> Memory {
        let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied") };
        Memory(Some(Offer::new(s, b.app.take_extra())))
    }
    fn shapes(b: &mut Bench) -> Vec<String> {
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        h.objects.iter().filter_map(|o| if let Content::Shape(s) = &o.content { Some(s.text.clone()) } else { None }).collect()
    }

    #[test]
    fn a_shape_is_copied_and_cut() {
        let mut b = sheet();
        let mut m = copy(&mut b, Action::Copy);
        b.app.paste_from(&mut m);
        assert_eq!(shapes(&mut b), ["Total", "Total"]);
        assert_eq!(b.app.sheet_view().unwrap().selected, Some(1));
        b.app.make(Action::Undo);
        assert_eq!(shapes(&mut b), ["Total"]);
        b.app.make(Action::Redo);
        // Cut, and pasted in another workbook.
        b.app.sheet_view().unwrap().selected = Some(0);
        let mut m = copy(&mut b, Action::Cut);
        assert_eq!(shapes(&mut b).len(), 1);
        b.action(Action::New);
        b.paint();
        b.app.paste_from(&mut m);
        assert_eq!(shapes(&mut b), ["Total"]);
        // It is a shape in a slide and in a text too, and a picture for the rest.
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().shapes().len();
        b.app.paste_from(&mut m);
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!(v.shapes().len(), n + 1, "{:?}", b.app.tabs[b.app.current].note);
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.paste_from(&mut m);
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        assert_eq!(v.pages[0].objects.len(), 1);
        let png = m.0.unwrap().get(clip::PNG).unwrap().to_vec();
        assert_eq!(render::image_size(&png).unwrap().2, "png");
    }
    #[test]
    fn a_line_too() {
        let mut b = sheet();
        b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [10., 60., 160., 1.], &Shape::new("line")));
        b.app.sheet_view().unwrap().selected = Some(1);
        let mut m = copy(&mut b, Action::Copy);
        b.app.paste_from(&mut m);
        assert_eq!(shapes(&mut b).len(), 3);
        assert!(m.0.unwrap().get(clip::PNG).is_some());
    }
}
