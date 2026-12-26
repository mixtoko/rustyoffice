//! Pages for paper in black and white, without greys: black letters and lines, and white fills. The
//! pictures stay as they are.
use crate::figure::{Figure, Paint, Stroke};
use crate::{Color, Command};

const BLACK: Color = 0;
const WHITE: Color = 0xFFFFFF;
/// What is this narrow is a line, a bullet or the point of an arrow and not a background, in points.
const NARROW: f32 = 8.;
/// Line around what was only seen by its colour.
const EDGE: f32 = 0.5;

fn is_white(c: Color) -> bool {
    [16, 8, 0].iter().all(|s| c >> s & 255 >= 0xF0)
}
/// Turns the page of a size, in the units of its commands, into black and white.
pub fn black_and_white(cmds: &mut Vec<Command>, page: (f32, f32)) {
    let whole = |w: f32, h: f32| w >= page.0 * 0.9 && h >= page.1 * 0.9;
    let mut out = Vec::with_capacity(cmds.len());
    for mut c in std::mem::take(cmds) {
        match &mut c {
            Command::Text { color, .. } | Command::Line { color, .. } => *color = BLACK,
            Command::Rect { x, y, w, h, color } => {
                let edge = !is_white(*color) && !whole(*w, *h);
                let (x, y, w, h) = (*x, *y, *w, *h);
                *color = if w.min(h) <= NARROW && !is_white(*color) { BLACK } else { WHITE };
                if edge && *color == WHITE {
                    out.push(c);
                    out.extend(crate::frame(x, y, w, h, EDGE, BLACK));
                    continue;
                }
            }
            // A veil of colour over the letters: the highlighter.
            Command::Overlay { .. } => continue,
            Command::Polygon { points, color } => {
                let (w, h) = extent(points.iter());
                let small = w.min(h) <= NARROW && !is_white(*color);
                let edge = !small && !is_white(*color) && !whole(w, h);
                *color = if small { BLACK } else { WHITE };
                if edge {
                    let mut p = points.clone();
                    p.extend(points.first().copied());
                    out.push(c);
                    out.extend(p.windows(2).map(|l| Command::Line { x0: l[0].0, y0: l[0].1, x1: l[1].0, y1: l[1].1, thickness: EDGE, color: BLACK, dash: crate::Dash::Solid }));
                    continue;
                }
            }
            Command::Figure(f) => figure(f, &whole),
            Command::Image { .. } | Command::Clip { .. } | Command::EndClip | Command::ScreenOnly(_) => {}
        }
        out.push(c);
    }
    *cmds = out;
}
fn extent<'a>(p: impl Iterator<Item = &'a (f32, f32)>) -> (f32, f32) {
    let b = p.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    ((b[2] - b[0]).max(0.), (b[3] - b[1]).max(0.))
}
fn figure(f: &mut Figure, whole: &dyn Fn(f32, f32) -> bool) {
    if let Some(s) = &mut f.stroke {
        // One that is not seen stays so.
        if s.alpha > 0. {
            (s.color, s.alpha) = (BLACK, 1.);
        }
    }
    let white = match &f.fill {
        None | Some(Paint::Image { .. }) => return,
        Some(Paint::Solid(c, a)) => is_white(*c) || *a <= 0.,
        _ => false,
    };
    let (w, h) = extent(f.contours.iter().flat_map(|c| &c.0));
    let small = w.min(h) <= NARROW && !white;
    f.fill = match &f.fill {
        // Nothing covers what is under it.
        Some(Paint::Solid(_, a)) if *a <= 0. => None,
        _ => Some(Paint::Solid(if small { BLACK } else { WHITE }, 1.)),
    };
    if !small && !white && f.stroke.is_none() && !whole(w, h) {
        f.stroke = Some(Stroke { thickness: EDGE, color: BLACK, alpha: 1., dash: crate::Dash::Solid, cap: Default::default(), join: Default::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_black_and_white_is_left() {
        let square = |x: f32, s: f32| vec![(vec![(x, 0.), (x + s, 0.), (x + s, s), (x, s)], true)];
        let fig = |x, s, fill| Command::Figure(Box::new(Figure { contours: square(x, s), fill: Some(fill), stroke: None }));
        let mut v = vec![
            Command::Rect { x: 0., y: 0., w: 400., h: 300., color: 0x203040 },
            Command::Rect { x: 0., y: 50., w: 200., h: 1., color: 0x888888 },
            Command::Overlay { x: 0., y: 0., w: 50., h: 12., color: 0xFFFF00, alpha: 0.4 },
            Command::Line { x0: 0., y0: 0., x1: 9., y1: 9., thickness: 1., color: 0xFFFFFF, dash: crate::Dash::Solid },
            fig(0., 100., Paint::Linear { a: (0., 0.), b: (100., 0.), stops: vec![(0., 0xFF0000, 1.), (1., 0xFF, 1.)] }),
            fig(200., 5., Paint::Solid(0x00AA00, 1.)),
            fig(210., 100., Paint::Solid(0xFFFFFF, 1.)),
            fig(210., 100., Paint::Solid(0xFF, 0.)),
        ];
        black_and_white(&mut v, (400., 300.));
        assert_eq!(v.len(), 7, "the page has no edge and the veil is gone");
        assert!(matches!(v[0], Command::Rect { color: WHITE, .. }) && matches!(v[1], Command::Rect { color: BLACK, .. }) && matches!(v[2], Command::Line { color: BLACK, .. }));
        let f = |k: usize| match &v[k] {
            Command::Figure(f) => (f.fill.as_ref().map(|p| matches!(p, Paint::Solid(BLACK, _))), f.stroke.is_some()),
            _ => panic!(),
        };
        assert_eq!([f(3), f(4), f(5), f(6)], [(Some(false), true), (Some(true), false), (Some(false), false), (None, false)]);
    }
}
