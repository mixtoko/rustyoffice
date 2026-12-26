//! Cropping a picture with the mouse, in any program: what each handle hides, and how it is painted.
//! What is hidden is seen dimmed. The crop is the part hidden on the left, top, right and bottom.
use presentation::edit::MAX_CROP;
use render::{Command, Figure, Paint};
use std::sync::Arc;

/// Dragging the picture itself, after the eight handles.
pub(super) const PAN: u8 = 8;

/// Size of the whole picture whose visible part has that box.
pub(super) fn full_size(b: [f32; 4], c: [f32; 4]) -> (f32, f32) {
    (b[2] / (1. - c[0] - c[2]).max(0.01), b[3] / (1. - c[1] - c[3]).max(0.01))
}
/// Box of the whole picture.
pub(super) fn full_box(b: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    let (w, h) = full_size(b, c);
    [b[0] - c[0] * w, b[1] - c[1] * h, w, h]
}
pub(super) fn part_of(full: [f32; 4], c: [f32; 4]) -> [f32; 4] {
    [full[0] + c[0] * full[2], full[1] + c[1] * full[3], full[2] * (1. - c[0] - c[2]), full[3] * (1. - c[1] - c[3])]
}
/// The crop `before` of a picture with that box after dragging a handle, or the picture itself, by `d`.
/// If it is turned, `d` is what was dragged, turned back.
pub(super) fn dragged(b: [f32; 4], before: [f32; 4], handle: u8, d: (f32, f32)) -> [f32; 4] {
    let full = full_box(b, before);
    let (mx, my) = (d.0 / full[2].max(0.01), d.1 / full[3].max(0.01));
    if handle == PAN {
        // The picture moves and the frame stays, never further than its edges.
        let slide = |m: f32, a: f32, b: f32| m.clamp(-b.max(0.), a.max(0.));
        let (mx, my) = (slide(mx, before[0], before[2]), slide(my, before[1], before[3]));
        return [before[0] - mx, before[1] - my, before[2] + mx, before[3] + my];
    }
    let mut c = before;
    // A handle dragged past the opposite side stops before it.
    let limit = |v: f32, other: f32| v.clamp(0., (MAX_CROP - other).max(0.));
    if matches!(handle, 0 | 6 | 7) {
        c[0] = limit(before[0] + mx, before[2]);
    }
    if matches!(handle, 2 | 3 | 4) {
        c[2] = limit(before[2] - mx, before[0]);
    }
    if matches!(handle, 0..=2) {
        c[1] = limit(before[1] + my, before[3]);
    }
    if matches!(handle, 4..=6) {
        c[3] = limit(before[3] - my, before[1]);
    }
    c
}
/// The boxes of the whole picture and of what is seen of it while its crop goes from `before` to `crop`.
pub(super) fn boxes(b: [f32; 4], before: [f32; 4], crop: [f32; 4], handle: Option<u8>) -> ([f32; 4], [f32; 4]) {
    if handle == Some(PAN) {
        // The frame stays: the picture is where its new crop says.
        let (w, h) = full_size(b, before);
        return ([b[0] - crop[0] * w, b[1] - crop[1] * h, w, h], b);
    }
    let full = full_box(b, before);
    (full, if handle.is_some() { part_of(full, crop) } else { b })
}

/// The picture that is seen whole.
#[derive(Clone)]
pub(super) struct Picture {
    pub data: Arc<Vec<u8>>,
    pub look: render::look::Filter,
    /// Seen from right to left, and upside down.
    pub mirrored: (bool, bool),
}

/// The whole picture with what is hidden dimmed, and the crop handles. `at` is where a point of the
/// boxes is in the window, and `k` its scale.
pub(super) fn marks(o: &mut Vec<Command>, at: &dyn Fn(f32, f32) -> (f32, f32), k: f32, picture: Option<Picture>, full: [f32; 4], seen: [f32; 4]) {
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32| vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)];
    let [fx, fy, fw, fh] = full;
    if let Some(Picture { data, look, mirrored }) = picture {
        let (x0, x1) = if mirrored.0 { (fx + fw, fx) } else { (fx, fx + fw) };
        let (y0, y1) = if mirrored.1 { (fy + fh, fy) } else { (fy, fy + fh) };
        let (a, b, d) = (at(x0, y0), at(x1, y0), at(x0, y1));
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
    let k = 1. / k.max(0.01);
    let (t, l) = (4. * k, (16. * k).min(w / 3.).min(h / 3.).max(4. * k));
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
