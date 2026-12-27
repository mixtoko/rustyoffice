//! Cropping a picture of the text with the mouse, as on a slide: the black handles hide its sides and
//! dragging inside moves the picture behind its frame. Each drag is one step to undo.
use super::objects::{handles, turned};
use super::*;
use crate::ui::crop::{self, Picture, PAN};
use crate::word_view::ObjectView;

pub(super) struct Cropping {
    tab: u64,
    id: u32,
    picture: Option<Picture>,
    /// What is hidden of it now, in that version of the document.
    clip: Option<(u64, [f32; 4])>,
    /// The handle, from where and to where.
    drag: Option<(u8, (f32, f32), (f32, f32))>,
}
/// The sides of a crop as they are seen in a mirrored picture, and back.
fn as_seen(c: [f32; 4], mirrored: (bool, bool)) -> [f32; 4] {
    let [l, t, r, b] = c;
    let ((l, r), (t, b)) = (if mirrored.0 { (r, l) } else { (l, r) }, if mirrored.1 { (b, t) } else { (t, b) });
    [l, t, r, b]
}

impl App {
    pub(super) fn crop_chosen(&mut self, ov: ObjectView) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let tab = self.layout_tab();
        let Some(v) = self.vw_layout() else { return };
        if !v.with_editor(|e| e.object_info(ov.id)).flatten().is_some_and(|i| i.image) {
            return self.notify("Elige antes una imagen para recortarla");
        }
        let picture = v.picture_of(&ov).map(|(data, look, mirrored)| Picture { data, look, mirrored });
        self.writer_layout.crop = Some(Cropping { tab, id: ov.id, picture, clip: None, drag: None });
    }
    /// Stops cropping; a drag that was going on is forgotten. Whether there was one.
    pub(super) fn leave_crop(&mut self) -> bool {
        let Some(c) = self.writer_layout.crop.take() else { return false };
        if c.drag.is_some() {
            self.dnd = Drag::No;
        }
        c.tab == self.layout_tab()
    }
    /// The picture being cropped, its box in the window, and its crop as it is seen.
    fn cropping(&mut self) -> Option<(ObjectView, Rect, [f32; 4])> {
        let (tab, id) = self.writer_layout.crop.as_ref().map(|c| (c.tab, c.id))?;
        if tab != self.layout_tab() {
            return None;
        }
        let Some((ov, b)) = self.selected_box().filter(|(ov, _)| ov.id == id && ov.position.p != 0) else {
            self.leave_crop();
            return None;
        };
        let now = self.vw_layout()?.version()?;
        let known = self.writer_layout.crop.as_ref()?.clip.filter(|c| c.0 == now);
        let clip = match known {
            Some(c) => c.1,
            None => self.vw_layout()?.with_editor(|e| e.object_info(id)).flatten()?.clip,
        };
        let c = self.writer_layout.crop.as_mut()?;
        c.clip = Some((now, clip));
        Some((ov, b, as_seen(clip, c.picture.as_ref().map_or((false, false), |p| p.mirrored))))
    }
    /// The handle at a point, or the picture itself.
    fn crop_grip(&mut self, x: f32, y: f32) -> Option<u8> {
        let (ov, b, _) = self.cropping()?;
        let near = |p: &(f32, f32)| (p.0 - x).abs() <= 8. && (p.1 - y).abs() <= 8.;
        let p = turned((x, y), b, -ov.turn);
        handles(b, ov.turn).iter().position(near).map(|k| k as u8).or_else(|| crate::inside(b, p.0, p.1).then_some(PAN))
    }
    pub(super) fn over_crop(&mut self, x: f32, y: f32) -> Option<Cursor> {
        let k = self.crop_grip(x, y)?;
        let turn = self.selected_box()?.0.turn;
        if k == PAN {
            return Some(Cursor::Hand);
        }
        Some(match (k as usize + (turn / 45.).round() as usize) % 8 {
            1 | 5 => Cursor::RowResize,
            3 | 7 => Cursor::ColResize,
            _ => Cursor::Crosshair,
        })
    }
    /// A click while cropping. Outside the picture it ends, and the click is for what is there.
    pub(super) fn crop_press(&mut self, x: f32, y: f32) -> bool {
        let Some(k) = self.crop_grip(x, y) else {
            self.leave_crop();
            return false;
        };
        if let Some(c) = &mut self.writer_layout.crop {
            c.drag = Some((k, (x, y), (x, y)));
            self.dnd = Drag::WriterLayout;
        }
        true
    }
    pub(super) fn crop_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = self.writer_layout.crop.as_mut().and_then(|c| c.drag.as_mut()) else { return false };
        d.2 = (x, y);
        true
    }
    /// The crop that a drag is leaving, as it is seen.
    fn dragged_crop(&self, ov: &ObjectView, b: Rect, before: [f32; 4]) -> Option<(u8, [f32; 4])> {
        let (k, from, to) = self.writer_layout.crop.as_ref()?.drag?;
        let d = turned((to.0 - from.0, to.1 - from.1), [0.; 4], -ov.turn);
        Some((k, crop::dragged(b, before, k, d)))
    }
    pub(super) fn crop_let_go(&mut self, x: f32, y: f32) -> bool {
        if !self.crop_drag(x, y) {
            return false;
        }
        let now = self.cropping();
        let done = now.and_then(|(ov, b, before)| Some((ov, b, before, self.dragged_crop(&ov, b, before)?)));
        let Some(c) = &mut self.writer_layout.crop else { return true };
        c.drag = None;
        let mirrored = c.picture.as_ref().map_or((false, false), |p| p.mirrored);
        let Some((ov, b, before, (k, new))) = done.filter(|d| d.2 != d.3 .1) else { return true };
        // One side alone hides nine tenths at most.
        let new = presentation::edit::fit_crop(new.map(|v| v.min(0.9)));
        let mut n = b;
        if k != PAN {
            n = crop::part_of(crop::full_box(b, before), new);
            // It turns around its centre, which is another one now.
            let p = turned((n[0] + n[2] / 2., n[1] + n[3] / 2.), b, ov.turn);
            (n[0], n[1]) = (p.0 - n[2] / 2., p.1 - n[3] / 2.);
        }
        self.set_box_of(ov, b, n, |e, s| e.crop_object(s, ov.id, as_seen(new, mirrored)));
        self.relocate_selected();
        true
    }
    /// The whole picture and the handles that crop it, instead of those that change its size.
    pub(super) fn paint_crop(&mut self, o: &mut Vec<Command>) -> bool {
        let Some((ov, b, before)) = self.cropping() else { return false };
        let drag = self.dragged_crop(&ov, b, before);
        let (full, seen) = crop::boxes(b, before, drag.map_or(before, |d| d.1), drag.map(|d| d.0));
        let picture = self.writer_layout.crop.as_ref().and_then(|c| c.picture.clone());
        let area = self.content;
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        crop::marks(o, &|x, y| turned((x, y), b, ov.turn), 1., picture, full, seen);
        o.push(Command::EndClip);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tools_tests::vw;
    use super::*;
    use crate::ui::tests::Bench;

    /// A picture of 100 by 50 points, floating or in line.
    fn bench(floating: bool) -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.prepare_word().unwrap();
        let mut png = vec![];
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8 * 6, 90, 120]))).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        b.app.edit_word(|e, s| {
            let s = e.insert_image(s, png, "png", 40, 20)?;
            let id = e.object_at(e.start()).ok_or("none")?;
            let s = e.object_size(s, id, 100., 50.)?;
            if !floating {
                return Ok(s);
            }
            let s = e.wrap(s, id, document::edit::Wrapper::InFront)?;
            let p = e.start().p;
            e.move_object(s, id, 150., p, 40.)
        });
        b.paint();
        let v = vw(&mut b);
        let id = v.with_editor(|e| e.object_at(e.start())).flatten().unwrap();
        b.app.choose_object(id);
        b.app.writer_layout_cmd(Am::Crop);
        b.paint();
        (b, id)
    }
    /// Drags from a point of the picture, in parts of its box, that many points.
    fn drag(b: &mut Bench, at: (f32, f32), by: (f32, f32)) {
        let c = b.app.selected_box().unwrap().1;
        let k = vw(b).scale();
        let p = (c[0] + at.0 * c[2], c[1] + at.1 * c[3]);
        let q = (p.0 + by.0 * k, p.1 + by.1 * k);
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, Mods::default(), 1);
        b.app.move_to(q.0, q.1);
        b.paint();
        b.app.release(q.0, q.1);
        b.paint();
    }
    fn state(b: &mut Bench, id: u32) -> ([f32; 4], [f32; 4]) {
        let clip = vw(b).with_editor(|e| e.object_info(id)).flatten().unwrap().clip;
        (b.app.chosen_box().unwrap(), clip)
    }
    fn near(a: [f32; 4], b: [f32; 4], tol: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < tol)
    }

    #[test]
    fn with_the_handles() {
        for floating in [true, false] {
            let (mut b, id) = bench(floating);
            let [x, y, ..] = state(&mut b, id).0;
            // The left side, a quarter of the way in: what is seen stays where it was, if it floats.
            drag(&mut b, (0., 0.5), (25., 0.));
            let (at, clip) = state(&mut b, id);
            let left = if floating { x + 25. } else { x };
            assert!(near(clip, [0.25, 0., 0., 0.], 0.01) && near(at, [left, y, 75., 50.], 0.8), "{at:?} {clip:?}");
            drag(&mut b, (1., 1.), (-10., -10.));
            assert!(near(state(&mut b, id).1, [0.25, 0., 0.1, 0.2], 0.01));
            // Inside, the picture moves behind its frame, up to its edge.
            let was = state(&mut b, id).0;
            drag(&mut b, (0.5, 0.5), (200., 0.));
            let (at, clip) = state(&mut b, id);
            assert!(near(clip, [0., 0., 0.35, 0.2], 0.01) && near(at, was, 0.5), "{at:?} {clip:?}");
            // Dragged past the other side, something is left.
            drag(&mut b, (0., 0.5), (500., 0.));
            assert!(state(&mut b, id).0[2] > 2.);
            for _ in 0..4 {
                b.app.make(Action::Undo);
            }
            b.paint();
            b.app.choose_object(id);
            let (at, clip) = state(&mut b, id);
            assert!(near(clip, [0.; 4], 0.001) && near(at, [x, y, 100., 50.], 0.5), "{at:?} {clip:?}");
        }
    }
    #[test]
    fn it_ends_with_escape_and_with_a_click_outside() {
        let (mut b, id) = bench(true);
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(b.app.writer_layout.crop.is_none() && b.app.selected_object_id() == Some(id));
        b.app.writer_layout_cmd(Am::Crop);
        drag(&mut b, (0.5, 3.), (0., 0.));
        assert!(b.app.writer_layout.crop.is_none() && !b.app.object_selected());
    }
    /// Turned a quarter, its left side is seen at the top; what is at the foot stays there.
    #[test]
    fn a_turned_picture() {
        let (mut b, id) = bench(true);
        b.app.edit_word(|e, s| e.turn_object(s, id, 90.));
        b.paint();
        let foot = |c: [f32; 4]| (c[0] + c[2] / 2., c[1] + c[3] / 2. + c[2] / 2.);
        let was = foot(state(&mut b, id).0);
        drag(&mut b, (0.5, -0.5), (0., 25.));
        let (at, clip) = state(&mut b, id);
        let now = foot(at);
        assert!(near(clip, [0.25, 0., 0., 0.], 0.01), "{clip:?}");
        assert!((was.0 - now.0).abs() < 0.8 && (was.1 - now.1).abs() < 0.8, "{was:?} {now:?}");
    }
    /// What is hidden on the left as it is seen is the right side of a mirrored picture.
    #[test]
    fn a_mirrored_picture() {
        assert_eq!(as_seen([0.1, 0.2, 0.3, 0.4], (true, false)), [0.3, 0.2, 0.1, 0.4]);
        assert_eq!(as_seen(as_seen([0.1, 0.2, 0.3, 0.4], (true, true)), (true, true)), [0.1, 0.2, 0.3, 0.4]);
    }
}
