//! Copying the shapes, lines and groups of a sheet: they are pasted as shapes in another sheet, a
//! slide or a text, and as a picture anywhere else.
use super::clip_io::Picture;
use super::*;
use crate::clip::{self, Render};
use ::spreadsheet::shape_copy::{ChartCopy, LooseShape, Reference};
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

/// What was copied as a shape for a sheet: that of another one or, with its colours and its letters
/// already said, those of a slide or a drawing. `None` if some of them cannot be, and then they go
/// as a picture.
fn loose(b: &[u8]) -> Option<LooseShape> {
    use odf::slides::to_sheet;
    if let Some(s) = clip::guarded(|| SheetShape::read(b)) {
        let pictures = s.pictures.into_iter().map(|(id, ext, b)| (id, Reference::Picture(ext, b)));
        let charts = s.charts.into_iter().map(|(id, xml, book)| (id, Reference::Chart(ChartCopy::new(xml, book))));
        let references = pictures.chain(s.links.into_iter().map(|(id, to)| (id, Reference::Link(to)))).chain(charts).collect();
        return Some(LooseShape { xml: s.xml, references, size: (s.size.0 as f64 / 0.75, s.size.1 as f64 / 0.75) });
    }
    let q = clip::guarded(|| presentation::edit::Editor::clip_as_drawing(b).ok())?;
    let s = clip::guarded(|| to_sheet::for_sheet(&q).ok())?;
    let references: Vec<(String, Reference)> = s.references.into_iter().map(|(id, r)| (id, match r {
        to_sheet::Reference::Picture(ext, b) => Reference::Picture(ext, b),
        to_sheet::Reference::Link(to) => Reference::Link(to),
        to_sheet::Reference::Chart(xml, book) => Reference::Chart(ChartCopy::new(xml, book)),
    })).collect();
    let shape = LooseShape { xml: s.xml, references, size: (s.size.0 as f64 / 9525., s.size.1 as f64 / 9525.) };
    shape.is_sound().then_some(shape)
}

/// A shape of a sheet as the programs of the suite give it to each other.
pub(super) fn shared(s: LooseShape) -> SheetShape {
    let (mut pictures, mut links, mut charts) = (vec![], vec![], vec![]);
    for (id, r) in s.references {
        match r {
            Reference::Picture(ext, b) => pictures.push((id, ext, b)),
            Reference::Link(to) => links.push((id, to)),
            Reference::Chart(g) => charts.push((id, g.xml, g.book)),
        }
    }
    SheetShape { xml: s.xml, pictures, links, charts, size: (s.size.0 as f32 * 0.75, s.size.1 as f32 * 0.75) }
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
            let theme = e.theme_part();
            shared(s).bytes(theme.as_deref())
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
    pub(super) fn sheets(&mut self) -> usize {
        self.sheet_view().map_or(0, |v| v.workbook.sheets.len())
    }
    /// Says where the data of the charts that have been pasted is, if there are more sheets than `before`.
    pub(super) fn say_new_sheets(&mut self, before: usize) {
        let new: Vec<String> = self.sheet_view().into_iter().flat_map(|v| v.workbook.sheets.iter().skip(before)).map(|h| h.name.clone()).collect();
        match &new[..] {
            [] => {}
            [one] => self.notify(trf!("Los datos del gráfico están en la hoja «{}»", one)),
            [first, .., last] => self.notify(trf!("Los datos de los gráficos están en hojas nuevas, de «{}» a «{}»", first, last)),
        }
    }
    /// A shape copied from a sheet, in the one in view. False if that is not what there is.
    pub(super) fn paste_sheet_drawing(&mut self, b: &[u8]) -> bool {
        if !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        let Some(shape) = loose(b) else { return false };
        if !self.can_edit() {
            return true;
        }
        let Some((sheet, _, at)) = self.active() else { return true };
        let (before, name) = (self.sheets(), crate::lang::tr("Datos del gráfico"));
        if let Some(k) = self.edit(|e, v| e.paste_shape(&mut v.workbook, sheet, at, &shape, name)) {
            self.choose_picture(k);
            self.say_new_sheets(before);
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
    fn those_of_a_slide_are_shapes_too() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let r = b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no editor")?;
            let r = e.insert_shape(0, 0, [100., 100., 200., 100.])?;
            e.write(0, r, r, Default::default(), Default::default(), "Meta", &[])?;
            Ok(r)
        }).unwrap();
        b.paint();
        b.app.slides().unwrap().sel = vec![r];
        b.paint();
        let mut m = copy(&mut b, Action::Copy);
        b.action(Action::New);
        b.paint();
        b.app.paste_from(&mut m);
        assert_eq!(shapes(&mut b), ["Meta"]);
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        let Content::Shape(s) = &h.objects[0].content else { panic!() };
        assert!(s.fill.is_some(), "{s:?}");
        let c = ::spreadsheet::objects::bbox(&h, &h.objects[0].anchor);
        assert!((c[2] - 200. * 96. / 72.).abs() < 1. && (c[3] - 100. * 96. / 72.).abs() < 1., "{c:?}");
        testdir::package::check("a shape of a slide in a sheet", &b.app.tabs[b.app.current].bytes().unwrap());
        b.app.make(Action::Undo);
        assert!(shapes(&mut b).is_empty());
    }
    /// The letters are the same in a slide, and back in a sheet.
    #[test]
    fn with_the_look_of_its_text() {
        use ooxml::text_edit::TextFormat;
        let mut b = sheet();
        let looks = [TextFormat::Bold(true), TextFormat::Size(21.), TextFormat::Font("Lato".into()), TextFormat::Strike(true), TextFormat::Baseline(30), TextFormat::UnderlineKind(Some(document::Underline::Wave), Some(0x00B050)), TextFormat::Color(Some(0xC00000)), TextFormat::Caps(2)];
        b.app.edit(|e, v| e.format_shapes(&mut v.workbook, 0, &[0], &looks, &[ooxml::text_edit::ParaFormat::Align(3)], None));
        b.paint();
        let look = |b: &mut Bench| {
            let v = b.app.sheet_view().unwrap();
            v.pick(vec![::spreadsheet::objects_many::Item::Object(0)]);
            let across = v.sheet().unwrap().objects[0].content.with_text().and_then(|s| Some(s.written.as_ref()?.body.find("pPr")?.attr("algn")?.to_string()));
            let l = b.app.chosen_shape_letters().unwrap();
            (l.font, l.size, l.bold, l.underline, l.underline_color, l.strike, l.position, l.color, l.caps, across)
        };
        let was = look(&mut b);
        assert_eq!((was.0.as_str(), was.3, was.9.as_deref()), ("Lato", Some(document::Underline::Wave), Some("just")));
        let mut m = copy(&mut b, Action::Copy);
        b.app.new_presentation();
        b.paint();
        b.app.paste_from(&mut m);
        b.paint();
        let mut m = copy(&mut b, Action::Copy);
        b.action(Action::New);
        b.paint();
        b.app.paste_from(&mut m);
        assert_eq!(look(&mut b), was);
    }
    /// It is as big and as turned as in the sheet, and it is said to be a picture.
    #[test]
    fn a_turned_picture() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.paint();
        let png = clip::encode_png(&image::RgbaImage::from_fn(40, 20, |x, y| image::Rgba(if x < 10 && y < 10 { [255, 0, 0, 255] } else { [250, 200, 90, 255] }))).unwrap();
        b.app.edit(|e, v| {
            let k = e.insert_image(&mut v.workbook, 0, (12, 2), png, "png", (160, 80))?;
            e.turn_shape(&mut v.workbook, 0, k, 90.)
        });
        b.paint();
        b.app.sheet_view().unwrap().selected = Some(0);
        let mut m = copy(&mut b, Action::Copy);
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().shapes().len();
        b.app.paste_from(&mut m);
        b.paint();
        let v = b.app.slides().unwrap();
        let f = v.shapes().last().unwrap();
        assert_eq!((v.shapes().len(), f.rotation, f.bbox[2].round(), f.bbox[3].round()), (n + 1, 90., 120., 60.));
        let mut from_slide = copy(&mut b, Action::Copy);
        for m in [&mut m, &mut from_slide] {
            b.app.make(Action::NewDocument);
            b.paint();
            b.app.paste_from(m);
            b.paint();
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            let o = &v.pages[0].objects[0];
            assert_eq!((o.turn, o.bbox[2].round(), o.bbox[3].round()), (90., 120., 60.));
            let bytes = b.app.tabs[b.app.current].bytes().unwrap();
            testdir::package::check("a picture of a sheet in a text", &bytes);
            let x = ooxml::Package::from_bytes(bytes).unwrap().part("word/document.xml").unwrap();
            assert!(String::from_utf8_lossy(&x).contains("<a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic"));
        }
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
