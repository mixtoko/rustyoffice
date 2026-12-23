//! A picture repeated to cover a shape (`a:tile`).
use crate::{image_read, Paint};
use ooxml::xml::Node;
use std::sync::Arc;

/// Most times that a small picture is put in another one, in each direction, and the side of that one.
const MAX_TIMES: u32 = 32;
const MAX_SIDE: u32 = 2048;
/// The last ones made are kept: the same page is drawn many times.
const KEPT: usize = 4;

type Made = (Arc<Vec<u8>>, u32, Option<Arc<Vec<u8>>>);
thread_local! {
    static MADE: std::cell::RefCell<Vec<Made>> = const { std::cell::RefCell::new(vec![]) };
}

/// The picture repeated `times` in each direction.
fn several(data: &Arc<Vec<u8>>, times: u32) -> Option<Arc<Vec<u8>>> {
    if let Some(d) = MADE.with_borrow(|v| v.iter().find(|m| Arc::ptr_eq(&m.0, data) && m.1 == times).map(|m| m.2.clone())) {
        return d;
    }
    let made = repeat(data, times).map(Arc::new);
    MADE.with_borrow_mut(|v| {
        if v.len() >= KEPT {
            v.remove(0);
        }
        v.push((data.clone(), times, made.clone()));
    });
    made
}
fn repeat(data: &[u8], times: u32) -> Option<Vec<u8>> {
    let (w, h) = image_read::dimensions(data)?;
    if w == 0 || h == 0 || w.max(h) > MAX_SIDE / times {
        return None;
    }
    let one = image_read::decode(data)?.to_rgba8();
    let (w, h) = one.dimensions();
    if w == 0 || h == 0 || w.max(h) > MAX_SIDE / times {
        return None;
    }
    let row = w as usize * 4;
    let mut px = Vec::with_capacity(row * (h * times * times) as usize);
    for _ in 0..times {
        for r in one.as_raw().chunks_exact(row) {
            (0..times).for_each(|_| px.extend_from_slice(r));
        }
    }
    let clear = one.as_raw().chunks_exact(4).any(|p| p[3] < 255);
    crate::metafile::png_of(w * times, h * times, px, clear)
}

/// Most copies of a picture drawn in a shape; with more, each one has several.
const MAX_TILES: f32 = 600.;

/// The copies of the picture of a tiled fill that cover a box.
pub fn tiles(tile: &Node, fill: &Paint, [x, y, w, h]: [f32; 4]) -> Option<Vec<Paint>> {
    let Paint::Image { data, clip, alpha, look, .. } = fill else { return None };
    let (iw, ih, _) = crate::canvas::image_size(data)?;
    let mut data = data.clone();
    let n = |k: &str, d: f32| tile.num::<f32>(k).filter(|v| v.is_finite()).unwrap_or(d);
    let (mut tw, mut th) = (iw as f32 * 0.75 * n("sx", 1e5) / 1e5, ih as f32 * 0.75 * n("sy", 1e5) / 1e5);
    // Nothing is seen of what is this small, and it must not take forever.
    if tw < 0.5 || th < 0.5 {
        return None;
    }
    let corner = tile.attr("algn").map_or("tl", |c| if c == "ctr" { "" } else { c });
    let at = |start: char, end: char, room: f32| if corner.contains(end) { room } else if corner.contains(start) { 0. } else { room / 2. };
    let (ox, oy) = (at('l', 'r', w - tw) + n("tx", 0.) / 12700., at('t', 'b', h - th) + n("ty", 0.) / 12700.);
    let copies = |tw: f32, th: f32| (w / tw + 2.) * (h / th + 2.);
    if copies(tw, th) > MAX_TILES {
        // A picture with several of them, as many as needed.
        if tile.attr("flip").is_some_and(|f| f != "none") || clip.iter().any(|c| *c != 0.) {
            return None;
        }
        let times = (2..=MAX_TIMES).find(|k| copies(tw * *k as f32, th * *k as f32) <= MAX_TILES)?;
        data = several(&data, times)?;
        (tw, th) = (tw * times as f32, th * times as f32);
    }
    // Every other one turned over, counted from the first.
    let flips = |k: char| tile.attr("flip").is_some_and(|f| f.contains(k));
    let (fx, fy) = (flips('x'), flips('y'));
    let (bx, by) = ((ox / tw).ceil(), (oy / th).ceil());
    let (ox, oy) = (x + ox - bx * tw, y + oy - by * th);
    let side = move |i: usize, flip: bool, before: f32, from: f32, w: f32| if flip && (i as f32 - before).rem_euclid(2.) >= 1. { (-w, from + (i + 1) as f32 * w) } else { (w, from + i as f32 * w) };
    let count = |from: f32, to: f32, step: f32| ((to - from) / step - 0.001).ceil().max(0.) as usize;
    let (nx, ny) = (count(ox, x + w, tw), count(oy, y + h, th));
    Some((0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).map(|(i, j)| {
        let ((w, x), (h, y)) = (side(i, fx, bx, ox, tw), side(j, fy, by, oy, th));
        Paint::Image { data: data.clone(), clip: *clip, m: [w, 0., 0., h, x, y], alpha: *alpha, look: *look }
    }).collect())
}
