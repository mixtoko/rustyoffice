//! Cropping a picture with the mouse: the black handles hide its sides and dragging inside moves
//! the picture behind its frame. What is hidden is seen dimmed. Each drag is one step to undo.
use super::mouse::resized_box;
use super::paint::rotate;
use super::*;
use presentation::edit::{fit_crop, MAX_CROP};
use render::{Figure, Paint};

/// Dragging the picture itself, after the eight handles.
const PAN: u8 = 8;

/// Size of the whole picture whose visible part has that box.
pub(super) fn full_size(b: [f32; 4], c: [f32; 4]) -> (f32, f32) {
    (b[2] / (1. - c[0] - c[2]).max(0.01), b[3] / (1. - c[1] - c[3]).max(0.01))
}
/// Box of the whole picture.
fn full_box(b: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    let (w, h) = full_size(b, c);
    [b[0] - c[0] * w, b[1] - c[1] * h, w, h]
}
/// Box of a picture with another crop, so that what is still seen stays where it is.
pub(super) fn cropped_box(f: &ShapeView, c: [f32; 4]) -> [f32; 4] {
    let [x, y, w, h] = part_of(full_box(f.bbox, f.look.crop.unwrap_or_default()), c);
    if f.rotation == 0. {
        return [x, y, w, h];
    }
    // It turns around its centre, which is another one now.
    let p = rotate((x + w / 2., y + h / 2.), f, f.rotation);
    [p.0 - w / 2., p.1 - h / 2., w, h]
}
fn part_of(full: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    [full[0] + c[0] * full[2], full[1] + c[1] * full[3], full[2] * (1. - c[0] - c[2]), full[3] * (1. - c[1] - c[3])]
}

impl SlidesView {
    /// The picture being cropped, with the crop as it is now (also in the middle of a drag).
    fn cropping(&self) -> Option<(&ShapeView, [f32; 4])> {
        let id = self.extra.crop?;
        let f = self.shape(id).filter(|_| self.sel == [id])?;
        let c = match self.gesture {
            Gesture::Crop { crop, .. } => crop,
            _ => f.look.crop?,
        };
        Some((f, c))
    }
    /// Press while cropping: the gesture it starts, or nothing if it was outside the picture.
    pub(super) fn crop_grip(&self, x: f32, y: f32) -> Option<Gesture> {
        let (f, crop) = self.cropping()?;
        let from = self.to_slide(x, y);
        let handle = match self.handles(f).iter().position(|p| (p.0 - x).abs() <= 8. && (p.1 - y).abs() <= 8.) {
            Some(k) => k as u8,
            None => {
                let p = if f.rotation != 0. { rotate(from, f, -f.rotation) } else { from };
                let b = f.bbox;
                if p.0 < b[0] || p.1 < b[1] || p.0 > b[0] + b[2] || p.1 > b[1] + b[3] {
                    return None;
                }
                PAN
            }
        };
        Some(Gesture::Crop { id: f.id, handle, from, before: crop, crop })
    }
    /// The crop when the mouse is at a point of the slide.
    pub(super) fn crop_drag(&mut self, sx: f32, sy: f32) {
        let Gesture::Crop { id, handle, from, before, .. } = self.gesture else { return };
        let Some(f) = self.shape(id) else { return };
        let (s, c) = (-f.rotation).to_radians().sin_cos();
        let d = (sx - from.0, sy - from.1);
        let d = (d.0 * c - d.1 * s, d.0 * s + d.1 * c);
        let full = full_box(f.bbox, before);
        let crop = if handle == PAN {
            // The picture moves and the frame stays, never further than its edges.
            let (mx, my) = (d.0 / full[2].max(0.01), d.1 / full[3].max(0.01));
            let slide = |m: f32, a: f32, b: f32| m.clamp(-b.max(0.), a.max(0.));
            let (mx, my) = (slide(mx, before[0], before[2]), slide(my, before[1], before[3]));
            [before[0] - mx, before[1] - my, before[2] + mx, before[3] + my]
        } else {
            let b = resized_box(f.bbox, handle, d, false);
            let (left, right, up, down) = (matches!(handle, 0 | 6 | 7), matches!(handle, 2 | 3 | 4), matches!(handle, 0..=2), matches!(handle, 4..=6));
            let mut c = before;
            // A handle dragged past the opposite side stops before it.
            let limit = |v: f32, other: f32| v.clamp(0., (MAX_CROP - other).max(0.));
            if left {
                c[0] = if f.bbox[0] + d.0 >= f.bbox[0] + f.bbox[2] { limit(1., before[2]) } else { limit((b[0] - full[0]) / full[2], before[2]) };
            }
            if right {
                c[2] = if f.bbox[2] + d.0 <= 0. { limit(1., before[0]) } else { limit((full[0] + full[2] - b[0] - b[2]) / full[2], before[0]) };
            }
            if up {
                c[1] = if d.1 >= f.bbox[3] { limit(1., before[3]) } else { limit((b[1] - full[1]) / full[3], before[3]) };
            }
            if down {
                c[3] = if f.bbox[3] + d.1 <= 0. { limit(1., before[1]) } else { limit((full[1] + full[3] - b[1] - b[3]) / full[3], before[1]) };
            }
            c
        };
        self.gesture = Gesture::Crop { id, handle, from, before, crop };
    }
    /// The whole picture with what is hidden dimmed, and the crop handles.
    pub(super) fn crop_layer(&self, o: &mut Vec<Command>) {
        let Some((f, crop)) = self.cropping() else { return };
        let before = f.look.crop.unwrap_or_default();
        let Gesture::Crop { handle, .. } = self.gesture else {
            return self.crop_marks(o, f, full_box(f.bbox, before), f.bbox);
        };
        if handle == PAN {
            // The frame stays: the picture is where its new crop says.
            let (w, h) = full_size(f.bbox, before);
            return self.crop_marks(o, f, [f.bbox[0] - crop[0] * w, f.bbox[1] - crop[1] * h, w, h], f.bbox);
        }
        let full = full_box(f.bbox, before);
        self.crop_marks(o, f, full, part_of(full, crop));
    }
    fn crop_marks(&self, o: &mut Vec<Command>, f: &ShapeView, full: [f32; 4], seen: [f32; 4]) {
        let at = |x: f32, y: f32| self.to_screen(Some(f), (x, y));
        let quad = |x0: f32, y0: f32, x1: f32, y1: f32| vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)];
        let [fx, fy, fw, fh] = full;
        let page = self.sheet.as_ref().map(|h| h.page.clone());
        let picture = page.iter().flat_map(|p| p.commands.get(f.commands.0..f.commands.1).unwrap_or(&[])).find_map(|c| match c {
            Command::Image { data, .. } => Some((data.clone(), Default::default())),
            Command::Figure(g) => match &g.fill {
                Some(Paint::Image { data, look, .. }) => Some((data.clone(), *look)),
                Some(Paint::Tiled(t)) => Some((t.data.clone(), t.look)),
                _ => None,
            },
            _ => None,
        });
        if let Some((data, look)) = picture {
            let (a, b, d) = (at(fx, fy), at(fx + fw, fy), at(fx, fy + fh));
            o.push(Command::Figure(Box::new(Figure { contours: vec![(quad(fx, fy, fx + fw, fy + fh), true)], fill: Some(Paint::Image { data, clip: [0.; 4], m: [b.0 - a.0, b.1 - a.1, d.0 - a.0, d.1 - a.1, a.0, a.1], alpha: 1., look }), stroke: None })));
        }
        let [x, y, w, h] = seen;
        let (x1, y1, fx1, fy1) = (x + w, y + h, fx + fw, fy + fh);
        for (a, b, c, d) in [(fx, fy, fx1, y), (fx, y1, fx1, fy1), (fx, y, x, y1), (x1, y, fx1, y1)] {
            if c > a && d > b {
                o.push(Command::Figure(Box::new(Figure { contours: vec![(quad(a, b, c, d), true)], fill: Some(Paint::Solid(0, 0.55)), stroke: None })));
            }
        }
        // Thick angles on the corners and bars on the sides.
        let k = 1. / self.position.k.max(0.01);
        let (t, l) = (4. * k, (16. * k).min(w / 3.).min(h / 3.).max(t_min(k)));
        let mut mark = |a: f32, b: f32, c: f32, d: f32| {
            o.push(Command::Polygon { points: quad(a - k, b - k, c + k, d + k), color: 0xFFFFFF });
            o.push(Command::Polygon { points: quad(a, b, c, d), color: 0x202020 });
        };
        for (cx, cy, sx, sy) in [(x, y, 1., 1.), (x1, y, -1., 1.), (x1, y1, -1., -1.), (x, y1, 1., -1.)] {
            let r = |a: f32, b: f32| (a.min(b), a.max(b));
            let ((a, b), (c, d)) = (r(cx - t * sx / 2., cx + l * sx), r(cy - t * sy / 2., cy + t * sy / 2.));
            mark(a, c, b, d);
            let ((a, b), (c, d)) = (r(cx - t * sx / 2., cx + t * sx / 2.), r(cy - t * sy / 2., cy + l * sy));
            mark(a, c, b, d);
        }
        for (cx, cy) in [(x + w / 2., y), (x + w / 2., y1)] {
            mark(cx - l / 2., cy - t / 2., cx + l / 2., cy + t / 2.);
        }
        for (cx, cy) in [(x, y + h / 2.), (x1, y + h / 2.)] {
            mark(cx - t / 2., cy - l / 2., cx + t / 2., cy + l / 2.);
        }
    }
}
fn t_min(k: f32) -> f32 {
    4. * k
}

impl App {
    pub(super) fn start_crop(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        v.leave_text();
        match v.sel[..] {
            [id] if v.shape(id).is_some_and(|f| f.look.crop.is_some() && f.lock.size) => self.notify(super::protect::SIZED),
            [id] if v.shape(id).is_some_and(|f| f.look.crop.is_some()) => v.extra.crop = Some(id),
            _ => self.notify("Elige antes una imagen para recortarla"),
        }
    }
    pub(super) fn crop_release(&mut self, g: Gesture) {
        let Gesture::Crop { id, handle, before, crop, .. } = g else { return };
        if crop == before {
            return;
        }
        self.with_slides(|v, _| {
            let f = v.shape(id).ok_or("la imagen ya no está")?;
            let c = fit_crop(crop);
            let b = if handle == PAN { f.bbox } else { cropped_box(f, c) };
            v.editor.as_mut().ok_or("no se puede editar")?.set_crop(v.current, id, c, b)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::objects::{obj, OpO, PICTURE};
    use super::*;
    use crate::ui::dialog::Act;
    use crate::ui::tests::Bench;

    fn bench() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let mut png = vec![];
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8 * 6, 90, 120]))).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_image(0, png, "png", 40, 20).unwrap();
        e.set_boxes(0, &[(id, [200., 100., 400., 200.])]).unwrap();
        v.sel = vec![id];
        b.paint();
        (b, id)
    }
    fn drag(b: &mut Bench, a: (f32, f32), c: (f32, f32)) {
        let v = b.app.slides().unwrap();
        let (p, q) = (v.to_screen(None, a), v.to_screen(None, c));
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, Mods::default(), 1);
        b.app.move_to(q.0, q.1);
        b.paint();
        b.app.release(q.0, q.1);
        b.paint();
    }
    fn near(a: &[f32], b: &[f32], tol: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < tol)
    }

    #[test]
    fn with_the_mouse() {
        let (mut b, id) = bench();
        b.app.make(obj(OpO::Crop));
        b.paint();
        // The left side, a quarter of the way in; then the corner at the bottom right.
        drag(&mut b, (200., 200.), (300., 200.));
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.bbox, &[300., 100., 300., 200.], 2.) && near(&f.look.crop.unwrap(), &[0.25, 0., 0., 0.], 0.01), "{:?} {:?}", f.bbox, f.look.crop);
        drag(&mut b, (600., 300.), (560., 260.));
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.look.crop.unwrap(), &[0.25, 0., 0.1, 0.2], 0.01));
        // Dragging inside moves the picture, not the frame, up to its edge.
        let box0 = f.bbox;
        drag(&mut b, (400., 200.), (900., 200.));
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.bbox, &box0, 0.1) && near(&f.look.crop.unwrap(), &[0., 0., 0.35, 0.2], 0.01), "{:?}", f.look.crop);
        assert_eq!(b.app.slides().unwrap().extra.crop, Some(id));
        b.app.key(Key::Esc, Mods::default(), None);
        assert_eq!(b.app.slides().unwrap().extra.crop, None);
        for _ in 0..3 {
            b.app.make(Action::Undo);
        }
        b.paint();
        assert!(near(&b.app.slides().unwrap().shape(id).unwrap().bbox, &[200., 100., 400., 200.], 0.1));
    }
    #[test]
    fn with_numbers_and_turned() {
        let (mut b, id) = bench();
        let cm = |v: f32| super::super::objects::cm(v);
        b.app.make(obj(OpO::Format(PICTURE)));
        b.app.dialog.as_mut().unwrap().set(30, &cm(100.));
        b.app.dialog_action(Act::Accept);
        b.paint();
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.bbox, &[300., 100., 300., 200.], 0.5), "{:?}", f.bbox);
        // Turned 90 degrees, what is hidden on the left goes away from the top.
        b.app.slides().unwrap().editor.as_mut().unwrap().rotate_shapes(0, &[(id, [300., 100., 300., 200.], 90.)]).unwrap();
        b.paint();
        b.app.make(obj(OpO::Format(PICTURE)));
        b.app.dialog.as_mut().unwrap().set(30, &cm(200.));
        b.app.dialog_action(Act::Accept);
        b.paint();
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.bbox, &[350., 150., 200., 200.], 0.5), "{:?}", f.bbox);
    }
    /// The picture is 40 by 20 pixels, that is 30 by 15 points.
    #[test]
    fn scale_of_the_whole_picture() {
        let (mut b, id) = bench();
        b.app.make(obj(OpO::Format(PICTURE)));
        b.paint();
        let d = b.app.dialog.as_mut().unwrap();
        assert_eq!((d.text(58), d.text(59)), ("1333,33", "1333,33"));
        d.set(30, &super::super::objects::cm(100.));
        d.set(58, "200");
        b.app.dialog_action(Act::Accept);
        b.paint();
        // A quarter of it is hidden.
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.bbox, &[300., 100., 45., 200.], 0.5) && near(&f.look.crop.unwrap(), &[0.25, 0., 0., 0.], 0.01), "{:?}", f.bbox);
        b.app.make(obj(OpO::Format(PICTURE)));
        b.app.dialog_action(Act::Button(34));
        b.app.dialog_action(Act::Button(60));
        b.app.dialog_action(Act::Accept);
        b.paint();
        let f = b.app.slides().unwrap().shape(id).unwrap().clone();
        assert!(near(&f.bbox[2..], &[30., 15.], 0.1) && near(&f.look.crop.unwrap(), &[0.; 4], 0.01), "{:?}", f.bbox);
    }
}
