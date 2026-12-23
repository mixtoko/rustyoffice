//! Drawing orders moved, turned or scaled, and cut into words or letters.
use render::Command;
use presentation::anim::options::{TextBy, MAX_ITEMS};
use std::sync::Arc;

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
            Command::ScreenOnly(on) => Command::ScreenOnly(*on),
        })
        .collect()
}

/// A word or a letter of a shape, or (the first one) all that is not text.
pub(super) struct Item {
    /// When its turn comes.
    pub index: usize,
    pub cmds: Vec<Command>,
    /// Its box, in page units; `None`: that of the shape.
    pub bbox: Option<[f32; 4]>,
}
/// The orders of a shape cut into words or letters, in reading order, and how many there are.
pub(super) fn split(cmds: &[Command], by: TextBy) -> (Vec<Item>, usize) {
    let mut v = vec![Item { index: 0, cmds: vec![], bbox: None }];
    let mut n = 0;
    // The line the last glyph was on, and whether a blank came after it.
    let (mut line, mut cut) = (f32::NAN, true);
    for c in cmds {
        let Command::Text { x, y, size, color, shape, rotation } = c else {
            v[0].cmds.push(c.clone());
            continue;
        };
        if (line - y).abs() > size * 0.5 || line.is_nan() {
            cut = true;
        }
        line = *y;
        let (s, k) = rotation.to_radians().sin_cos();
        let blank = |g: &render::fonts::Glyph| shape.text.get(g.byte as usize..).and_then(|t| t.chars().next()).is_none_or(char::is_whitespace);
        let g = &shape.glyphs;
        let mut i = 0;
        while i < g.len() {
            if blank(&g[i]) {
                (cut, i) = (true, i + 1);
                continue;
            }
            // A letter with its accents, or the rest of the word.
            let mut j = i + 1;
            while j < g.len() && (g[j].byte == g[i].byte || by == TextBy::Word && !blank(&g[j])) {
                j += 1;
            }
            if n == 0 || (cut || by == TextBy::Letter) && n < MAX_ITEMS {
                n += 1;
                v.push(Item { index: n - 1, cmds: vec![], bbox: None });
            }
            cut = false;
            let x0 = g[i].x;
            let glyphs: Vec<_> = g[i..j].iter().map(|g| render::fonts::Glyph { x: g.x - x0, ..*g }).collect();
            let width = glyphs.last().map_or(0., |g| g.x + g.advance);
            let (px, py) = (x + x0 * size * k, y - x0 * size * s);
            let b = [px, py - size * 0.9, width * size, size * 1.2];
            if let Some(it) = v.last_mut() {
                it.bbox = Some(it.bbox.map_or(b, |o| {
                    let (l, t) = (o[0].min(b[0]), o[1].min(b[1]));
                    [l, t, (o[0] + o[2]).max(b[0] + b[2]) - l, (o[1] + o[3]).max(b[1] + b[3]) - t]
                }));
                let shape = render::Shape { text: "".into(), faces: shape.faces.clone(), glyphs, width, rtl: shape.rtl, look: shape.look };
                it.cmds.push(Command::Text { x: px, y: py, size: *size, color: *color, shape: Arc::new(shape), rotation: *rotation });
            }
            i = j;
        }
    }
    v.retain(|i| !i.cmds.is_empty());
    (v, n.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_and_turn_commands() {
        let o = vec![Command::Rect { x: 0., y: 0., w: 10., h: 10., color: 0 }];
        let m = transform(&o, &|(x, y)| (x + 5., y + 2.), 0.);
        assert!(matches!(m[0], Command::Rect { x, y, w, h, .. } if (x, y, w, h) == (5., 2., 10., 10.)));
        // A quarter turn around (5, 5) takes the top left corner to the top right.
        let g = transform(&o, &|(x, y)| (5. - (y - 5.), 5. + (x - 5.)), -90.);
        let Command::Polygon { points, .. } = &g[0] else { panic!() };
        assert!((points[0].0 - 10.).abs() < 1e-3 && points[0].1.abs() < 1e-3, "{points:?}");
    }

    #[test]
    fn words_and_letters_in_order() {
        let mut f = render::Fonts::default();
        let face = f.find("Carlito", false, false);
        let mut text = |s: &str, x: f32, y: f32| Command::Text { x, y, size: 10., color: 0, shape: f.shape_text(&face, s), rotation: 0. };
        let cmds = vec![Command::Rect { x: 0., y: 0., w: 9., h: 9., color: 1 }, text("uno do", 0., 20.), text("s tres ", 40., 20.), text("cuatro", 0., 40.)];
        let (w, n) = split(&cmds, TextBy::Word);
        assert_eq!(n, 4);
        assert_eq!(w.iter().map(|i| i.index).collect::<Vec<_>>(), [0, 0, 1, 2, 3], "the box and then the words");
        // "dos" is in two runs and is one word.
        assert_eq!(w[2].cmds.len(), 2);
        assert!(w[1].bbox.unwrap()[0] < w[2].bbox.unwrap()[0] && w[4].bbox.unwrap()[1] > w[3].bbox.unwrap()[1]);
        let (l, n) = split(&cmds, TextBy::Letter);
        // "tr" or "uat" may be one glyph in some fonts, never more letters than there are.
        assert!(n <= 16 && n >= 13 && l.len() == n + 1, "{n}");
        assert_eq!(split(&[], TextBy::Letter).1, 1);
    }
}
