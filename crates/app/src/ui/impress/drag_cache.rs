//! The slide as images while something is dragged over it: what stays, painted once, and what
//! moves, as a sprite. So a drag costs the same on a page with three shapes or with thousands.
use super::*;
use render::sprite::{sprite, Placement, Sprite};

/// Orders worth keeping as an image; with fewer, painting them is as fast.
const MIN_COMMANDS: usize = 60;
/// Most images: with more changes between what stays and what moves in the stack, what moves is
/// shown at the front until it is released.
const MAX_LAYERS: usize = 6;

#[derive(PartialEq, Clone)]
struct Key {
    show: u64,
    /// What moves; nothing if it is another kind of drag.
    sel: Vec<u32>,
    /// The orders of the group being edited: the rest is dimmed.
    group: Option<(usize, usize)>,
    region: [i32; 4],
    at: [u32; 3],
}
pub(in crate::ui) struct DragCache {
    key: Key,
    /// The bottom of the page, opaque.
    under: Vec<u32>,
    /// What goes over it: whether it moves.
    over: Vec<(bool, Sprite)>,
}

impl SlidesView {
    /// Paints the page under a drag with what moves shifted by `d` (slide points). `false` if
    /// there is no drag, or it is not worth it: then it is painted as usual.
    pub(super) fn paint_dragging(&mut self, l: &mut Canvas, painter: &mut Painter, page: &Page, moved: &[(usize, usize)], d: (f32, f32), (ke, x0, y0): (f32, f32, f32), group: Option<(usize, usize)>) -> bool {
        let busy = match self.gesture {
            Gesture::Nothing | Gesture::Text | Gesture::Mini { .. } | Gesture::Section { .. } | Gesture::Crop { .. } | Gesture::Comment { .. } => false,
            Gesture::Move { d, .. } => d != (0., 0.),
            _ => true,
        };
        #[cfg(test)]
        let busy = busy && !self.extra.no_images;
        if !busy || page.commands.len() < MIN_COMMANDS {
            self.extra.drag = None;
            return false;
        }
        let e = ke / self.position.k.max(1e-6);
        let c = self.position.canvas;
        let (sw, sh) = self.sizes();
        // Only the part of the page in view.
        let region = [x0.max(c[0] * e).floor().max(0.) as i32, y0.max(c[1] * e).floor().max(0.) as i32, (x0 + sw * ke).min((c[0] + c[2]) * e).min(l.width as f32).ceil() as i32, (y0 + sh * ke).min((c[1] + c[3]) * e).min(l.height as f32).ceil() as i32];
        if region[2] <= region[0] || region[3] <= region[1] {
            return false;
        }
        let key = Key { show: self.show(self.current), sel: if moved.is_empty() { vec![] } else { self.sel.clone() }, group, region, at: [ke, x0, y0].map(f32::to_bits) };
        if self.extra.drag.as_ref().is_none_or(|k| k.key != key) {
            self.extra.drag = Some(make(painter, page, moved, key, (ke, x0, y0)));
        }
        let Some(k) = &self.extra.drag else { return false };
        l.dump(region[0], region[1], (region[2] - region[0]) as usize, (region[3] - region[1]) as usize, &k.under);
        for (moves, s) in &k.over {
            let d = if *moves { (d.0 * ke, d.1 * ke) } else { (0., 0.) };
            s.draw(l, &Placement { m: [1., 0., 0., 1., d.0, d.1], opacity: 1. }, None);
        }
        true
    }
}

fn make(painter: &mut Painter, page: &Page, moved: &[(usize, usize)], key: Key, (ke, x0, y0): (f32, f32, f32)) -> DragCache {
    let cmds = &page.commands;
    let r = key.region;
    let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
    let mut under = vec![0xFFFFFF; w * h];
    let mut l = Canvas::new(&mut under, w, h);
    // Stretches of the page, in order.
    let mut parts: Vec<(bool, usize, usize)> = vec![];
    let mut a = 0;
    let mut cmds = &cmds[..];
    if let Some(g) = key.group {
        group_edit::surroundings(&mut l, painter, cmds, g, (page.width, page.height), (ke, x0 - r[0] as f32, y0 - r[1] as f32));
        (a, cmds) = (g.0, &cmds[..g.1]);
    }
    for (i0, i1) in moved {
        let (i0, i1) = ((*i0).clamp(a, cmds.len()), (*i1).clamp(a, cmds.len()));
        for p in [(false, a, i0), (true, i0, i1)] {
            match parts.last_mut() {
                _ if p.1 == p.2 => {}
                Some(l) if l.0 == p.0 => l.2 = p.2,
                _ => parts.push(p),
            }
        }
        a = i1;
    }
    if a < cmds.len() {
        parts.push((false, a, cmds.len()));
    }
    let mut over = vec![];
    // What moves may come from outside of the view.
    let far = [r[0] - w as i32, r[1] - h as i32, r[2] + w as i32, r[3] + h as i32];
    if parts.len() > MAX_LAYERS {
        let mut all = vec![];
        for (moves, a, b) in &parts {
            if *moves {
                all.extend_from_slice(&cmds[*a..*b]);
            } else {
                painter.paint(&mut l, &cmds[*a..*b], ke, x0 - r[0] as f32, y0 - r[1] as f32);
            }
        }
        over.extend(sprite(painter, &all, ke, x0, y0, far).map(|s| (true, s)));
    } else {
        for (k, (moves, a, b)) in parts.iter().enumerate() {
            if k == 0 && !moves {
                painter.paint(&mut l, &cmds[*a..*b], ke, x0 - r[0] as f32, y0 - r[1] as f32);
            } else {
                over.extend(sprite(painter, &cmds[*a..*b], ke, x0, y0, if *moves { far } else { r }).map(|s| (*moves, s)));
            }
        }
    }
    DragCache { key, under, over }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn many(n: usize) -> Bench {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().unwrap();
            let kinds = ["rect", "ellipse", "star5", "roundRect", "heart"];
            e.group(|e| {
                for i in 0..n {
                    let (x, y) = ((i % 40) as f32 * 20. + 5., (i / 40) as f32 * 22. + 5.);
                    e.insert_geometry(0, "x", kinds[i % 5], [x, y, 16., 16.])?;
                }
                Ok(())
            })
        });
        b.paint();
        b
    }
    fn paint(b: &mut Bench) -> Vec<u32> {
        let (w, h) = (1180usize, 800usize);
        let mut px = vec![0u32; w * h];
        b.app.paint(&mut px, w, h, 1.);
        px
    }

    #[test]
    fn a_drag_looks_the_same_with_the_images() {
        let mut b = many(80);
        for (a, z) in [(3usize, 4usize), (0, 1), (70, 80), (10, 60)] {
            let v = b.app.slides().unwrap();
            v.sel = v.shapes()[a..z].iter().map(|f| f.id).collect();
            v.gesture = Gesture::Move { from: (0., 0.), d: (31., 17.), shift: false, write: None };
            let fast = paint(&mut b);
            assert!(b.app.slides().unwrap().extra.drag.is_some());
            let v = b.app.slides().unwrap();
            // The same page with fewer orders than it takes: painted as usual.
            v.extra.no_images = true;
            let slow = paint(&mut b);
            b.app.slides().unwrap().extra.no_images = false;
            let far = |a: &u32, b: &u32| (0..3).any(|i| ((a >> (8 * i) & 255) as i32 - (b >> (8 * i) & 255) as i32).abs() > 40);
            // Whole pixels instead of fractions: only the edges change.
            let n = fast.iter().zip(&slow).filter(|(a, b)| far(a, b)).count();
            assert!(n < 100 * (z - a), "{n}");
        }
        b.app.slides().unwrap().gesture = Gesture::Nothing;
        paint(&mut b);
        assert!(b.app.slides().unwrap().extra.drag.is_none());
    }
    /// How long a frame of a drag takes (`--ignored --nocapture`).
    #[test]
    #[ignore = "it measures"]
    fn time_of_a_drag() {
        let mut b = many(1000);
        for (name, n) in [("one shape", 1usize), ("all of them", 1000)] {
            for images in [false, true] {
                let v = b.app.slides().unwrap();
                v.sel = v.shapes()[..n].iter().map(|f| f.id).collect();
                v.extra.no_images = !images;
                let mut t = vec![];
                for i in 0..20 {
                    b.app.slides().unwrap().gesture = Gesture::Move { from: (0., 0.), d: (1. + i as f32, 2.), shift: false, write: None };
                    let t0 = std::time::Instant::now();
                    paint(&mut b);
                    t.push(t0.elapsed().as_secs_f64() * 1e3);
                }
                println!("{name}, images {images}: first {:.1} ms, then {:.1} ms", t[0], t[1..].iter().sum::<f64>() / 19.);
            }
        }
    }
}
