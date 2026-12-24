//! Drawing orders as sprites (see `pixels::sprite`), and what is known of them without drawing.
use crate::{Canvas, Command, Paint, Painter};
pub use pixels::sprite::*;

/// Most pixels of one sprite.
const MAX_PIXELS: usize = 64 << 20;

/// The orders as `Painter::paint` would draw them, only what is inside `region` (left, top,
/// right, bottom, in pixels). `None` if nothing is.
pub fn sprite(painter: &mut Painter, cmds: &[Command], scale: f32, dx: f32, dy: f32, region: [i32; 4]) -> Option<Sprite> {
    let b = bounds(cmds)?;
    let at = |v: f32, d: f32, up: bool| {
        let v = (v * scale + d).clamp(-1e6, 1e6);
        if up { v.ceil() as i32 + 2 } else { v.floor() as i32 - 2 }
    };
    let (x0, y0) = (at(b[0], dx, false).max(region[0]), at(b[1], dy, false).max(region[1]));
    let (x1, y1) = (at(b[2], dx, true).min(region[2]), at(b[3], dy, true).min(region[3]));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if w.checked_mul(h).is_none_or(|n| n > MAX_PIXELS) {
        return None;
    }
    let mut px = vec![0u32; w * h];
    let mut white = vec![0xFF_FFFFu32; w * h];
    painter.paint(&mut Canvas::new(&mut px, w, h), cmds, scale, dx - x0 as f32, dy - y0 as f32);
    painter.paint(&mut Canvas::new(&mut white, w, h), cmds, scale, dx - x0 as f32, dy - y0 as f32);
    Some(Sprite::from_both(x0, y0, w, h, px, &white))
}

/// The box that holds what some orders draw, in their units: left, top, right and bottom.
pub fn bounds(cmds: &[Command]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    let mut clips: Vec<[f32; 4]> = vec![];
    for c in cmds {
        let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let (mut x0, mut y0, mut x1, mut y1) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
            for c in &clips {
                (x0, y0, x1, y1) = (x0.max(c[0]), y0.max(c[1]), x1.min(c[2]), y1.min(c[3]));
            }
            if x0 <= x1 && y0 <= y1 {
                b = Some(b.map_or([x0, y0, x1, y1], |b| [b[0].min(x0), b[1].min(y0), b[2].max(x1), b[3].max(y1)]));
            }
        };
        match c {
            Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } => add(*x, *y, x + w, y + h),
            Command::Line { x0, y0, x1, y1, thickness, .. } => {
                let g = thickness.max(1.);
                add(x0.min(*x1) - g, y0.min(*y1) - g, x0.max(*x1) + g, y0.max(*y1) + g)
            }
            Command::Polygon { points, .. } => points.iter().for_each(|p| add(p.0, p.1, p.0, p.1)),
            Command::Figure(f) => {
                // Corners of a thick outline stick out a little.
                let g = f.stroke.map_or(0., |s| s.thickness.max(1.) * 2.);
                f.contours.iter().flat_map(|c| &c.0).for_each(|p| add(p.0 - g, p.1 - g, p.0 + g, p.1 + g));
                if let Some(s) = &f.stroke {
                    s.tips(&f.contours, &mut |p| add(p.0, p.1, p.0, p.1));
                }
            }
            Command::Text { x, y, size, shape, rotation, .. } => {
                // Room for accents and slanted letters.
                let (x0, x1) = (-0.5 * size, (shape.width + 0.5) * size);
                let (s, c) = rotation.to_radians().sin_cos();
                for (u, v) in [(x0, -0.6 * size), (x1, -0.6 * size), (x0, 1.4 * size), (x1, 1.4 * size)] {
                    let (px, py) = (x + u * c - v * s, y - u * s - v * c);
                    add(px, py, px, py);
                }
            }
            Command::Clip { x, y, w, h } => clips.push([*x, *y, x + w, y + h]),
            Command::ScreenOnly(_) => {}
            Command::EndClip => {
                clips.pop();
            }
        }
    }
    b.filter(|b| b.iter().all(|v| v.is_finite()))
}

/// The same orders with other colours: `f` gives the new one for a fill, a line or a text.
pub fn recoloured(cmds: &[Command], f: &dyn Fn(Role, u32) -> u32) -> Vec<Command> {
    cmds.iter()
        .cloned()
        .map(|mut c| {
            match &mut c {
                Command::Rect { color, .. } | Command::Overlay { color, .. } | Command::Polygon { color, .. } => *color = f(Role::Fill, *color),
                Command::Line { color, .. } => *color = f(Role::Line, *color),
                Command::Text { color, .. } => *color = f(Role::Text, *color),
                Command::Figure(g) => {
                    match &mut g.fill {
                        Some(Paint::Solid(c, _)) => *c = f(Role::Fill, *c),
                        Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. } | Paint::Rectangular { stops, .. }) => stops.iter_mut().for_each(|s| s.1 = f(Role::Fill, s.1)),
                        _ => {}
                    }
                    if let Some(s) = &mut g.stroke {
                        s.color = f(Role::Line, s.color);
                    }
                }
                _ => {}
            }
            c
        })
        .collect()
}
/// What a colour is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Fill,
    Line,
    Text,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(cmds: &[Command], p: Placement, back: u32, mask: Option<Mask>) -> Vec<u32> {
        let mut px = vec![back; 100 * 80];
        let s = sprite(&mut Painter::default(), cmds, 1., 0., 0., [0, 0, 100, 80]).unwrap();
        s.draw(&mut Canvas::new(&mut px, 100, 80), &p, mask);
        px
    }
    const STILL: Placement = Placement { m: [1., 0., 0., 1., 0., 0.], opacity: 1. };

    #[test]
    fn at_rest_it_is_what_the_painter_draws() {
        let cmds = [
            Command::Rect { x: 10., y: 10., w: 40., h: 30., color: 0x3366CC },
            Command::Overlay { x: 30., y: 20., w: 40., h: 30., color: 0xFF0000, alpha: 0.4 },
            Command::Line { x0: 12., y0: 60., x1: 80., y1: 13., thickness: 3., color: 0x118811, dash: crate::Dash::Solid },
        ];
        for back in [0u32, 0xFFFFFF, 0x808080, 0x12F0A7] {
            let mut px = vec![back; 100 * 80];
            Painter::default().paint(&mut Canvas::new(&mut px, 100, 80), &cmds, 1., 0., 0.);
            for (a, b) in px.iter().zip(painted(&cmds, STILL, back, None)) {
                for s in [0, 8, 16] {
                    assert!((a >> s & 255).abs_diff(b >> s & 255) <= 4, "{a:06X} {b:06X} on {back:06X}");
                }
            }
        }
    }

    #[test]
    fn moved_scaled_turned_and_faded() {
        let cmds = [Command::Rect { x: 20., y: 20., w: 20., h: 20., color: 0xFFFFFF }];
        let lit = |p: Placement| painted(&cmds, p, 0, None).iter().filter(|p| **p > 0x7F7F7F).count() as f32;
        assert_eq!(lit(STILL), 400.);
        let c = (30., 30.);
        assert_eq!(lit(Placement::new(c, (60., 50.), (1., 1.), 0., 1.)), 400.);
        assert!((lit(Placement::new(c, (40., 40.), (2., 1.5), 0., 1.)) - 1200.).abs() < 80.);
        assert!((lit(Placement::new(c, (40., 40.), (1., 1.), 45., 1.)) - 400.).abs() < 40.);
        let px = painted(&cmds, Placement::new(c, c, (1., 1.), 0., 0.5), 0, None);
        assert!((px[30 * 100 + 30] & 255).abs_diff(128) <= 1);
        // Out of the canvas, flat, or broken: nothing, and no panic.
        for p in [Placement::new(c, (5000., 0.), (1., 1.), 0., 1.), Placement::new(c, c, (0., 1.), 0., 1.), Placement::new(c, (f32::NAN, 0.), (1., 1.), 3., 1.)] {
            assert_eq!(lit(p), 0.);
        }
        // Mirrored is still there.
        assert!((lit(Placement::new(c, c, (-1., 1.), 0., 1.)) - 400.).abs() < 2.);
    }

    #[test]
    fn a_mask_leaves_only_its_runs() {
        let cmds = [Command::Rect { x: 20., y: 20., w: 20., h: 20., color: 0xFFFFFF }];
        let half = |w: usize, _: usize, _: usize, v: &mut Vec<(usize, usize)>| {
            v.clear();
            v.push((0, w / 2));
        };
        for p in [STILL, Placement::new((30., 30.), (30., 30.), (1.001, 1.), 0., 1.)] {
            let n = painted(&cmds, p, 0, Some(&half)).iter().filter(|p| **p > 0x7F7F7F).count();
            assert!((180..=220).contains(&n), "{n}");
        }
    }

    #[test]
    fn colours_change_by_role() {
        let cmds = [Command::Rect { x: 0., y: 0., w: 1., h: 1., color: 1 }, Command::Line { x0: 0., y0: 0., x1: 1., y1: 1., thickness: 1., color: 1, dash: crate::Dash::Solid }];
        let r = recoloured(&cmds, &|r, c| if r == Role::Fill { 7 } else { c });
        assert!(matches!(r[0], Command::Rect { color: 7, .. }) && matches!(r[1], Command::Line { color: 1, .. }));
    }
}
