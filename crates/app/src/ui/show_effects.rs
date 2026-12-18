//! Emphasis and motion paths in the slideshow: drawing orders moved, turned or scaled around a
//! shape's centre, and how far into its click each effect is when some wait for others.
use render::Command;
use presentation::animation::{Animation, Effect};

/// The drawing orders of a shape with every point passed through `f`. Text and rectangles
/// turn by `rotation` degrees (counter-clockwise, as `Command::Text` counts them).
pub(super) fn transform(cmds: &[Command], f: &dyn Fn((f32, f32)) -> (f32, f32), rotation: f32) -> Vec<Command> {
    cmds.iter()
        .map(|o| match o {
            Command::Rect { x, y, w, h, color } if rotation != 0. => Command::Polygon { points: [(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)].map(f).to_vec(), color: *color },
            Command::Rect { x, y, w, h, color } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Command::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), color: *color }
            }
            Command::Overlay { x, y, w, h, color, alpha } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Command::Overlay { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), color: *color, alpha: *alpha }
            }
            Command::Line { x0, y0, x1, y1, thickness, color, dash } => {
                let (a, b) = (f((*x0, *y0)), f((*x1, *y1)));
                Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: *thickness, color: *color, dash: *dash }
            }
            Command::Polygon { points, color } => Command::Polygon { points: points.iter().map(|p| f(*p)).collect(), color: *color },
            Command::Figure(g) => {
                let mut g = g.clone();
                g.transform(f);
                Command::Figure(g)
            }
            Command::Text { x, y, size, color, shape, rotation: g } => {
                let p = f((*x, *y));
                // The size follows the scale: the distance between two moved points.
                let q = f((x + 1., *y));
                let k = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
                Command::Text { x: p.0, y: p.1, size: size * k, color: *color, shape: shape.clone(), rotation: g + rotation }
            }
            Command::Image { x, y, w, h, data, clip } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Command::Image { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), data: data.clone(), clip: *clip }
            }
            Command::Clip { x, y, w, h } => {
                let (a, b) = (f((*x, *y)), f((x + w, y + h)));
                Command::Clip { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs() }
            }
            Command::EndClip => Command::EndClip,
        })
        .collect()
}

/// Moved by `(dx, dy)` page units.
pub(super) fn translate(cmds: &[Command], dx: f32, dy: f32) -> Vec<Command> {
    transform(cmds, &|(x, y)| (x + dx, y + dy), 0.)
}

/// How long a click lasts: until its last effect is over, in milliseconds.
pub(super) fn len(effects: &[Animation]) -> u32 {
    effects.iter().map(|a| a.ini_ms.saturating_add(a.dur_ms)).max().unwrap_or(0)
}
/// Progress of one effect, from 0 to 1, when the whole click (`total` ms) is at `k` (0 to 1).
pub(super) fn progress(a: &Animation, k: f32, total: u32) -> f32 {
    let t = k * total as f32 - a.ini_ms as f32;
    if a.dur_ms <= 1 {
        return if t >= 0. { 1. } else { 0. };
    }
    (t / a.dur_ms as f32).clamp(0., 1.)
}

/// The orders of a shape as an emphasis or motion path draws them at progress `q`, around
/// `center`; `(pw, ph)` is the page size.
pub(super) fn emphasis(cmds: &[Command], e: Effect, q: f32, center: (f32, f32), pw: f32, ph: f32) -> Vec<Command> {
    let (cx, cy) = center;
    match e {
        Effect::Pulse => {
            let s = 1. + 0.08 * (q * std::f32::consts::PI).sin();
            transform(cmds, &|(x, y)| (cx + (x - cx) * s, cy + (y - cy) * s), 0.)
        }
        Effect::Rotate => {
            let a = q * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            // Clockwise on screen (y grows downwards); text counts the other way.
            transform(
                cmds,
                &|(x, y)| {
                    let (dx, dy) = (x - cx, y - cy);
                    (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
                },
                -a.to_degrees(),
            )
        }
        Effect::MotionPath(x, y) => translate(cmds, x as f32 / 1000. * pw * q, y as f32 / 1000. * ph * q),
        _ => cmds.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_and_rotate_commands() {
        let o = vec![Command::Rect { x: 0., y: 0., w: 10., h: 10., color: 0 }];
        let m = translate(&o, 5., 2.);
        assert!(matches!(m[0], Command::Rect { x, y, w, h, .. } if (x, y, w, h) == (5., 2., 10., 10.)));
        let g = emphasis(&o, Effect::Rotate, 0.25, (5., 5.), 100., 100.);
        let Command::Polygon { points, .. } = &g[0] else { panic!() };
        // A quarter turn around (5, 5) takes the top left corner to the top right.
        assert!((points[0].0 - 10.).abs() < 1e-3 && (points[0].1 - 0.).abs() < 1e-3, "{points:?}");
        let t = emphasis(&o, Effect::MotionPath(500, 0), 1., (5., 5.), 100., 100.);
        assert!(matches!(t[0], Command::Rect { x, .. } if x == 50.));
        let a = Animation { id: 1, effect: Effect::Pulse, output: false, start: Default::default(), phase: 1, ini_ms: 500, dur_ms: 500, para: None };
        let b = Animation { ini_ms: 0, dur_ms: 1, ..a };
        assert_eq!(len(&[a, b]), 1000);
        assert_eq!(progress(&a, 0.25, 1000), 0.);
        assert_eq!(progress(&a, 0.75, 1000), 0.5);
        // An appearance is all or nothing.
        assert_eq!(progress(&b, 0., 1000), 1.);
    }
}
