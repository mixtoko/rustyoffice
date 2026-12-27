//! Show frames of the slide transitions. Most of them uncover the new slide with one of the masks
//! the effects use, so a frame costs about one copy of the slide.
use super::*;
use presentation::anim::filter::Filter;
use presentation::transition::{Direction, Kind, Transition};
use render::sprite::{reveal, Placement, Sprite};

/// The mask of the transitions that are one.
fn mask(t: &Transition) -> Option<Filter> {
    let horizontal = matches!(t.dir, Direction::Up | Direction::Down);
    Some(match t.kind {
        Kind::Split => Filter::Barn { horizontal, inwards: matches!(t.dir, Direction::Left | Direction::Up) },
        Kind::Dissolve => Filter::Dissolve,
        Kind::Shape => Filter::Circle(false),
        Kind::Diamond => Filter::Diamond(false),
        Kind::Plus => Filter::Plus(false),
        Kind::Wedge => Filter::Wedge,
        Kind::Wheel(n) => Filter::Wheel(n),
        Kind::Blinds => Filter::Blinds(horizontal),
        Kind::Checker => Filter::Checker(horizontal),
        Kind::Comb => Filter::Comb(horizontal),
        Kind::Bars => Filter::Bars(horizontal),
        Kind::Strips => Filter::Strips { right: matches!(t.dir, Direction::Right | Direction::Down), down: matches!(t.dir, Direction::Left | Direction::Right) },
        // What moves to a side comes from the other one.
        Kind::Wipe => Filter::Wipe(match t.dir {
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
        }),
        _ => return None,
    })
}
/// A random transition is one of the others: another each time.
pub(super) fn chosen(t: Transition, seed: usize) -> Transition {
    if t.kind != Kind::Random {
        return t;
    }
    let all: Vec<Kind> = presentation::transition::KINDS.iter().map(|k| k.0).filter(|k| !matches!(k, Kind::Nothing | Kind::Random | Kind::Morph(_))).collect();
    let n = seed.wrapping_mul(0x9E37_79B1) >> 7;
    let kind = all[n % all.len()];
    let d = kind.directions();
    Transition { kind, dir: d.get((n >> 9) % d.len().max(1)).map_or(Direction::Left, |d| d.0), ..t }
}

/// Draws a frame of `t` at `k` (0 to 1).
pub(in crate::ui) fn frame(l: &mut Canvas, m0: &Map, m1: &Map, t: &Transition, k: f32) {
    let k = k.clamp(0., 1.);
    let (w, h) = (m0.w as f32, m0.h as f32);
    if let Some(f) = mask(t) {
        return reveal(l, &m0.px, &m1.px, (m0.w, m0.h), &|w, h, y, v| f.runs(w, h, y, k, false, v));
    }
    let (ux, uy) = match t.dir {
        Direction::Left => (-1., 0.),
        Direction::Right => (1., 0.),
        Direction::Up => (0., -1.),
        Direction::Down => (0., 1.),
    };
    let en = |k: f32| ((ux * w * k).round() as i32, (uy * h * k).round() as i32);
    match t.kind {
        Kind::Push => {
            // Both move towards `dir`: the new one comes from the opposite side.
            let (a, b) = (en(k), en(k - 1.));
            l.dump(a.0, a.1, m0.w, m0.h, &m0.px);
            l.dump(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Kind::Cover => {
            let b = en(k - 1.);
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            l.dump(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Kind::Uncover => {
            // The old slide moves towards `dir` and the new one is under it.
            let a = en(k);
            l.dump(0, 0, m1.w, m1.h, &m1.px);
            l.dump(a.0, a.1, m0.w, m0.h, &m0.px);
        }
        Kind::Zoom => {
            // The new one grows from the middle, or the old one shrinks into it.
            let (back, front, k) = if t.dir == Direction::Right { (m1, m0, 1. - k) } else { (m0, m1, k) };
            l.dump(0, 0, back.w, back.h, &back.px);
            let (zw, zh) = ((front.w as f32 * k).round() as usize, (front.h as f32 * k).round() as usize);
            if zw > 0 && zh > 0 {
                let px = scale_cmd(front, zw, zh);
                l.dump(((front.w - zw) / 2) as i32, ((front.h - zh) / 2) as i32, zw, zh, &px);
            }
        }
        Kind::Black => {
            let (m, a) = if k < 0.5 { (m0, k * 2.) } else { (m1, 2. - k * 2.) };
            l.dump(0, 0, m.w, m.h, &m.px);
            l.overlay(0., 0., w, h, 0, a);
        }
        Kind::News => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            if k >= 1. {
                l.dump(0, 0, m1.w, m1.h, &m1.px);
            } else if k > 0. {
                let px = m1.px.iter().map(|p| p | 0xFF00_0000).collect();
                let c = (w / 2., h / 2.);
                Sprite::from_pixels(0, 0, m1.w, m1.h, px).draw(l, &Placement::new(c, c, (k, k), 720. * (k - 1.), 1.), None);
            }
        }
        _ => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            l.mix(0, 0, m1.w, m1.h, &m1.px, k);
        }
    }
}

/// The new slide grows from a place of the old one; or the old one goes `back` into it.
pub(super) fn from_spot(l: &mut Canvas, m0: &Map, m1: &Map, spot: super::zoom::Spot, back: bool, k: f32) {
    let k = k.clamp(0., 1.);
    // Slower at both ends.
    let k = k * k * (3. - 2. * k);
    let (behind, front, k) = if back { (m1, m0, 1. - k) } else { (m0, m1, k) };
    l.dump(0, 0, behind.w, behind.h, &behind.px);
    // Only the slide, and not the black around it.
    let whole = |b: [f32; 4]| {
        let part = |v: f32, n: usize| if v.is_finite() { (v.clamp(0., 1.) * n as f32).round() as usize } else { 0 };
        let (x, y) = (part(b[0], front.w), part(b[1], front.h));
        [x, y, part(b[2], front.w).min(front.w - x), part(b[3], front.h).min(front.h - y)]
    };
    let (from, to) = (whole(spot.at), whole(spot.slide));
    let [x, y, w, h] = std::array::from_fn(|i| (from[i] as f32 + (to[i] as f32 - from[i] as f32) * k).round() as usize);
    if w == 0 || h == 0 || to[2] == 0 || to[3] == 0 {
        return;
    }
    let px = front.px.chunks_exact(front.w).skip(to[1]).take(to[3]).flat_map(|r| &r[to[0]..to[0] + to[2]]).copied().collect();
    l.dump(x as i32, y as i32, w, h, &scale_cmd(&Map { w: to[2], h: to[3], px }, w, h));
}
/// The image at another size, by its nearest pixels.
fn scale_cmd(m: &Map, w: usize, h: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(w * h);
    let xs: Vec<usize> = (0..w).map(|x| (x * m.w / w).min(m.w - 1)).collect();
    for y in 0..h {
        let row = (y * m.h / h).min(m.h - 1) * m.w;
        out.extend(xs.iter().map(|x| m.px[row + x]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_transition_goes_from_old_to_new() {
        const W: usize = 640;
        const H: usize = 360;
        let map = |c: u32| Map { w: W, h: H, px: vec![c; W * H] };
        let (a, b) = (map(0x404040), map(0xC0C0C0));
        let count = |kind: Kind, dir: Direction, k: f32| {
            let mut px = vec![0u32; W * H];
            frame(&mut Canvas::new(&mut px, W, H), &a, &b, &Transition { kind, dir, ms: 500 }, k);
            (px.iter().filter(|p| **p == 0x404040).count(), px.iter().filter(|p| **p == 0xC0C0C0).count())
        };
        for (kind, _) in presentation::transition::KINDS.iter().filter(|k| !matches!(k.0, Kind::Nothing | Kind::Random)) {
            let dirs = kind.directions();
            for (d, _) in dirs.iter().chain(dirs.is_empty().then_some(&(Direction::Left, ""))) {
                assert_eq!(count(*kind, *d, 0.), (W * H, 0), "{kind:?} starts with the old slide");
                assert_eq!(count(*kind, *d, 1.), (0, W * H), "{kind:?} ends with the new slide");
                let half = count(*kind, *d, 0.5);
                match kind {
                    Kind::Fade | Kind::Black | Kind::Morph(_) => assert_eq!(half, (0, 0), "{kind:?}"),
                    _ => assert!(half.0 > 0 && half.1 > 0, "{kind:?} {d:?} halfway: {half:?}"),
                }
            }
        }
        // A random one is always something that can be seen, and not always the same.
        let r = Transition { kind: Kind::Random, dir: Direction::Left, ms: 700 };
        let some: Vec<Kind> = (0..40).map(|s| chosen(r, s).kind).collect();
        assert!(some.iter().all(|k| !matches!(k, Kind::Random | Kind::Nothing)) && some.iter().any(|k| *k != some[0]));
    }
}
