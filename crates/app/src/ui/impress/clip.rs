//! Shapes and slides for other programs: the selected shapes as editable shapes for another
//! RustyImpress or RustyDraw window and as a PNG with transparency for everything else; with
//! nothing selected, the slide as a picture. Both are made only when someone asks.
use super::*;
use crate::clip::{self, Both, Ready, Render};
use crate::ui::clip_io::Picture;
use presentation::edit::ClippedChart;

/// Whether a text of the clipboard is the one that goes with shapes that have none: `[2 shapes]`, in any language.
pub(in crate::ui) fn only_shapes(s: &str) -> bool {
    let of = |s: &str| s.trim().strip_prefix('[')?.strip_suffix(']')?.split_once(' ').map(|(n, w)| n.parse::<u32>().is_ok() && w.len() < 40);
    of(s) == Some(true)
}
/// Box around a shape turned `deg` degrees about its centre.
fn turned(b: [f32; 4], deg: f32) -> [f32; 4] {
    if deg % 360. == 0. {
        return b;
    }
    let (s, c) = deg.to_radians().sin_cos();
    let (cx, cy) = (b[0] + b[2] / 2., b[1] + b[3] / 2.);
    let (w, h) = ((b[2] * c).abs() + (b[3] * s).abs(), (b[2] * s).abs() + (b[3] * c).abs());
    [cx - w / 2., cy - h / 2., w, h]
}

impl SlidesView {
    /// Text selected in the text box being written in.
    pub(in crate::ui) fn text_selected(&self) -> bool {
        self.text.as_ref().is_some_and(|t| t.cur != t.anchor)
    }
    pub(in crate::ui) fn selected_text(&mut self) -> Option<String> {
        let t = self.text.clone()?;
        let (a, b) = t.range();
        let i = self.current;
        (a != b).then(|| self.editor.as_mut().map(|e| e.text_between(i, t.body, a, b))).flatten()
    }
    /// Whether the pointer is over the text box being written in.
    pub(in crate::ui) fn editing_at(&self, x: f32, y: f32) -> bool {
        let Some(t) = &self.text else { return false };
        let (sx, sy) = self.to_slide(x, y);
        self.shape_at(sx, sy) == Some(t.shape)
    }
    /// Text of the shapes last copied here, which tells them apart when they come back.
    pub(in crate::ui) fn copied_text(&self) -> Option<&str> {
        self.clip.as_ref().map(|c| c.text.as_str())
    }
    /// The selected shapes as they are drawn now, from the page already laid out.
    pub(in crate::ui) fn picture_of(&self, ids: &[u32]) -> Option<Picture> {
        let h = self.sheet.as_ref().filter(|h| h.i == self.current)?;
        let mut commands = vec![];
        let mut area: Option<[f32; 4]> = None;
        // In the order of the page, so what is in front stays in front.
        for f in h.shapes.iter().filter(|f| ids.contains(&f.id)) {
            commands.extend_from_slice(h.page.commands.get(f.commands.0..f.commands.1)?);
            // Room for the line around it.
            let b = turned(f.bbox, f.rotation);
            let b = [b[0] - 3., b[1] - 3., b[2] + 6., b[3] + 6.];
            area = Some(match area {
                None => b,
                Some(a) => {
                    let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
                    [x0, y0, (a[0] + a[2]).max(b[0] + b[2]) - x0, (a[1] + a[3]).max(b[1] + b[3]) - y0]
                }
            });
        }
        let [x, y, w, hh] = area?;
        // Not beyond the slide.
        let (x0, y0) = (x.max(0.), y.max(0.));
        let area = [x0, y0, (x + w).min(h.page.width) - x0, (y + hh).min(h.page.height) - y0];
        (area[2] > 0. && area[3] > 0.).then_some(Picture { commands, area, ppi: 72. })
    }
}

impl super::SlidesView {
    /// Around what was just pasted, that is chosen, in the window. If slides, the corner of the one in view.
    pub(in crate::ui) fn pasted_box(&self) -> Option<Rect> {
        let of = |f: &presentation::ShapeView| self.text.as_ref().map_or_else(|| self.sel.contains(&f.id), |t| t.shape == f.id);
        let mut all = self.shapes().iter().filter(|f| of(f)).flat_map(|f| {
            let [x, y, w, h] = f.bbox;
            [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|p| self.to_screen(Some(f), p))
        });
        let (x, y) = all.next().unwrap_or_else(|| self.to_screen(None, (0., 0.)));
        let [a, b, c, d] = all.fold([x, y, x, y], |r, p| [r[0].min(p.0), r[1].min(p.1), r[2].max(p.0), r[3].max(p.1)]);
        Some([a, b, c - a, d - b])
    }
}

impl App {
    /// What goes with copied shapes besides their text.
    pub(super) fn shapes_out(&mut self, clip: &Clip, ids: &[u32]) -> Option<Arc<dyn Render>> {
        let v = self.slides()?;
        let i = v.current;
        let picture = v.picture_of(ids);
        let bytes = v.editor.as_mut()?.clip_bytes(i, clip).ok();
        let shapes: Option<Arc<dyn Render>> = bytes.map(|b| Arc::new(Ready(clip::SHAPES, Arc::new(b))) as Arc<dyn Render>);
        let picture = picture.map(|p| Arc::new(p) as Arc<dyn Render>);
        match (shapes, picture) {
            (Some(a), Some(b)) => Some(Arc::new(Both(a, b))),
            (a, b) => a.or(b),
        }
    }
    /// Ctrl+C with no shape chosen: the whole slide, as a picture.
    pub(super) fn copy_slide_picture(&mut self) -> Option<WindowCommand> {
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        let p = v.page(v.current, fonts)?;
        let area = [0., 0., p.width, p.height];
        // The slide has its background; behind it, white.
        let mut commands = vec![Command::Rect { x: 0., y: 0., w: p.width, h: p.height, color: 0xFFFFFF }];
        commands.extend(p.commands.iter().cloned());
        // As slides for another window of ours, and the picture for everything else.
        let slides = self.slides_out();
        let picture = Arc::new(Picture { commands, area, ppi: 72. }) as Arc<dyn Render>;
        self.outgoing = Some(match slides {
            Some(b) => Arc::new(Both(Arc::new(Ready(clip::SHAPES, Arc::new(b))), picture)),
            None => picture,
        });
        Some(WindowCommand::Copy(String::new()))
    }
    /// Shapes copied in another window, still shapes here. False if they could not be pasted.
    pub(in crate::ui) fn paste_foreign_shapes(&mut self, b: &[u8]) -> bool {
        if self.prepare_slides().is_err() {
            return false;
        }
        if let Some(r) = self.paste_slides_from(b) {
            return r;
        }
        self.paste_shapes_with(b, |e, i| e.paste_bytes(i, b))
    }
    /// The chart of a workbook, linked to it.
    pub(in crate::ui) fn paste_linked_on_slide(&mut self, b: &[u8]) -> bool {
        self.paste_shapes_with(b, |e, i| e.paste_linked_chart(i, b))
    }
    fn paste_shapes_with(&mut self, b: &[u8], paste: impl Fn(&mut presentation::edit::Editor, usize) -> Result<Vec<u32>, String>) -> bool {
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        v.leave_text();
        v.ensure(&mut self.fonts);
        // The chart of a sheet takes the empty place for the content, as one made here.
        if v.object_place(None).is_some() && crate::clip::guarded(|| Some(ClippedChart::without_place(b))) == Some(true) {
            let put = |e: &mut presentation::edit::Editor, i: usize, _: &mut Fonts| crate::clip::guarded(|| paste(e, i).ok()).and_then(|ids| ids.first().copied()).ok_or_else(|| "no se ha podido hacer".to_string());
            let done = v.insert_object(&mut self.fonts, super::placing::Fit::Fill, put).is_ok();
            if done {
                v.touched();
                self.tabs[self.current].note = None;
                self.say_what_was_left();
            }
            return done;
        }
        match v.paste_in_place(&mut self.fonts, |e, i| crate::clip::guarded(|| Some(paste(e, i))).unwrap_or_else(|| Err("no se ha podido hacer".into()))) {
            Ok(()) => {
                v.touched();
                self.tabs[self.current].note = None;
                self.say_what_was_left();
                true
            }
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Memory, Offer};
    use crate::ui::tests::Bench;

    fn copy(b: &mut Bench) -> Arc<Offer> {
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
        Offer::new(s, b.app.take_extra())
    }
    fn deck() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b
    }
    #[test]
    fn the_chart_of_a_sheet_takes_the_empty_content() {
        let mut b = deck();
        b.app.with_slides(|v, _| {
            v.editor.as_mut().unwrap().new_slide(Some(0), 1)?;
            v.touched();
            v.go_to(1)
        });
        b.paint();
        let place = |b: &mut Bench| b.app.slides().unwrap().object_place(None);
        let (old, bbox) = place(&mut b).expect("there is an empty content");
        let g = ooxml::chart::preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let (xml, book) = ooxml::chart::carry::detached(None, &g, &Default::default()).unwrap();
        let c = ClippedChart { xml, book, size: (300., 200.), description: None }.bytes();
        assert!(b.app.paste_foreign_shapes(&c));
        b.paint();
        let v = b.app.slides().unwrap();
        let s = v.shapes();
        let one = s.iter().find(|f| v.sel == [f.id]).unwrap();
        assert!(one.bbox.iter().zip(bbox).all(|(a, b)| (a - b).abs() < 0.1), "{:?} {bbox:?}", one.bbox);
        assert!(s.iter().all(|f| f.id != old));
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(place(&mut b).map(|p| p.0), Some(old), "one step");
        // With nothing empty, in the middle and of its size.
        assert!(b.app.paste_foreign_shapes(&c) && b.app.paste_foreign_shapes(&c));
        b.paint();
        let v = b.app.slides().unwrap();
        let two = v.shapes().into_iter().find(|f| v.sel == [f.id]).unwrap();
        assert!((two.bbox[2] - 300.).abs() < 0.1, "{:?}", two.bbox);
    }
    #[test]
    fn a_link_that_does_not_come_is_told() {
        let mut a = deck();
        let v = a.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        e.new_slide(Some(0), 0).unwrap();
        let id = e.insert_shape(0, 0, [10., 10., 90., 60.]).unwrap();
        e.set_click_action(0, &[id], Some(&presentation::ClickAction::Slide(1))).unwrap();
        let note = |b: &Bench| b.app.tabs[b.app.current].note.clone();
        for both in [true, false] {
            let v = a.app.slides().unwrap();
            v.sel.clear();
            (v.extra.picked, v.current) = (if both { vec![0, 1] } else { vec![] }, 0);
            let c = v.editor.as_mut().unwrap().copy_slides(if both { &[0, 1] } else { &[0] }).unwrap();
            let mut b = deck();
            assert_eq!(b.app.paste_slides_from(&[super::super::deck::MAGIC, &c].concat()), Some(true));
            assert_eq!(note(&b).is_some(), !both, "{:?}", note(&b));
        }
        // The shape alone.
        let e = a.app.slides().unwrap().editor.as_mut().unwrap();
        let c = e.copy(0, &[(id, [10., 10., 90., 60.])]).unwrap();
        let c = e.clip_bytes(0, &c).unwrap();
        let mut b = deck();
        assert!(b.app.paste_foreign_shapes(&c));
        assert!(note(&b).is_some());
    }
    fn shapes(b: &mut Bench) -> usize {
        b.app.slides().unwrap().shapes().len()
    }

    #[test]
    fn shapes_go_out_as_shapes_and_as_a_picture() {
        let mut a = deck();
        a.app.impress_op(Op::Shape(0));
        a.paint();
        let before = shapes(&mut a);
        assert!(!a.app.slides().unwrap().sel.is_empty(), "the new shape is chosen");
        let o = copy(&mut a);
        assert_eq!(o.formats().collect::<Vec<_>>(), [clip::SHAPES, clip::PNG]);
        let png = o.get(clip::PNG).unwrap();
        let im = image::load_from_memory(&png).unwrap().into_rgba8();
        assert!(im.width() > 20 && im.height() > 20);
        assert_eq!(im.get_pixel(0, 0).0[3], 0, "transparent around the shape");
        // In another window (another presentation), the shape arrives as a shape.
        let mut b = deck();
        b.paint();
        let n = shapes(&mut b);
        let mut m = Memory(Some(o.clone()));
        b.app.paste_from(&mut m);
        b.paint();
        assert_eq!(shapes(&mut b), n + 1);
        // Here, as before: the copy made here.
        a.app.paste_from(&mut Memory(Some(o)));
        a.paint();
        assert_eq!(shapes(&mut a), before + 1);
    }

    /// The parts of what is in view once saved, one after the other.
    fn saved(b: &mut Bench, name: &str) -> String {
        let bytes = b.app.tabs[b.app.current].bytes().unwrap();
        String::from_utf8(ooxml::Package::from_bytes(bytes).unwrap().part(name).unwrap()).unwrap()
    }

    #[test]
    fn shapes_go_into_a_document_as_shapes() {
        let mut a = Bench::new();
        a.app.new_drawing();
        a.paint();
        {
            let e = a.app.slides().unwrap().editor.as_mut().unwrap();
            let r = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
            e.write(0, r, r, Default::default(), Default::default(), "Sales <1>: plan B y 2.º trim., p. ej. 5 € & I+D", &[]).unwrap();
            e.insert_shape(0, 2, [350., 200., 900., 100.]).unwrap();
            let png = clip::encode_png(&image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255]))).unwrap();
            e.insert_image(0, png, "png", 40, 30).unwrap();
        }
        a.app.slides().unwrap().touched();
        a.paint();
        a.app.make(Action::All);
        a.paint();
        assert_eq!(a.app.slides().unwrap().sel.len(), 3);
        let o = copy(&mut a);
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.paste_from(&mut Memory(Some(o.clone())));
        b.paint();
        let x = saved(&mut b, "word/document.xml");
        assert!(x.contains("<wpg:wgp>") && x.matches("<wps:wsp>").count() == 2 && x.matches("<pic:pic>").count() == 1, "{x}");
        assert!(x.contains("Sales &lt;1&gt;: plan B y 2.º trim., p. ej. 5 € &amp; I+D") && !x.contains("rustyPicture"), "{x}");
        // No wider than the text.
        let cx: i64 = x.split("<wp:extent cx=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
        assert!(cx < 7_000_000 && cx > 4_000_000, "{cx}");
        assert!(saved(&mut b, "word/_rels/document.xml.rels").contains("media/"));
        // In one step.
        b.app.make(Action::Undo);
        assert!(!saved(&mut b, "word/document.xml").contains("wpg:wgp"));
    }

    #[test]
    fn what_a_document_has_no_shape_for_goes_as_a_picture() {
        let mut a = deck();
        a.app.slides().unwrap().editor.as_mut().unwrap().insert_table(0, 2, 2).unwrap();
        a.app.slides().unwrap().touched();
        a.paint();
        a.app.make(Action::All);
        a.paint();
        let o = copy(&mut a);
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.paste_from(&mut Memory(Some(o)));
        b.paint();
        let x = saved(&mut b, "word/document.xml");
        assert!(x.matches("<pic:pic").count() == 1 && !x.contains("wps:wsp"), "{x}");
    }

    #[test]
    fn everything_is_chosen_in_a_file_just_opened() {
        let mut a = deck();
        a.app.impress_op(Op::Shape(0));
        a.paint();
        let n = shapes(&mut a);
        let bytes = a.app.tabs[a.app.current].bytes().unwrap();
        let t = testdir::TempDir::new("choose-all");
        std::fs::write(t.join("a.pptx"), bytes).unwrap();
        let mut b = Bench::new();
        b.app.open(t.join("a.pptx"));
        b.wait();
        b.paint();
        b.app.make(Action::All);
        assert_eq!(b.app.slides().unwrap().sel.len(), n);
    }

    #[test]
    fn with_nothing_chosen_the_slide_is_copied_as_a_picture() {
        let mut a = deck();
        a.paint();
        a.app.slides().unwrap().sel.clear();
        let o = copy(&mut a);
        assert!(o.text.is_empty());
        let im = image::load_from_memory(&o.get(clip::PNG).unwrap()).unwrap();
        assert!(im.width() > im.height() && im.width() >= 1000, "{}x{}", im.width(), im.height());
        // An image from another program becomes a picture on the slide.
        let mut b = deck();
        b.paint();
        let n = shapes(&mut b);
        b.app.paste_from(&mut Memory(Some(Offer::new(String::new(), Some(Arc::new(Ready(clip::PNG, o.get(clip::PNG).unwrap())))))));
        b.paint();
        assert_eq!(shapes(&mut b), n + 1);
    }

    #[test]
    fn a_turned_box_grows() {
        assert_eq!(turned([0., 0., 10., 20.], 0.), [0., 0., 10., 20.]);
        let t = turned([0., 0., 10., 20.], 90.);
        assert!((t[2] - 20.).abs() < 0.01 && (t[3] - 10.).abs() < 0.01 && (t[0] + 5.).abs() < 0.01);
    }
}
