//! Shapes over the sheet, with their outline and their text.
use super::*;
use render::geometry::{self, GeomPath};
use render::{Figure, Paint};
use spreadsheet::shapes::{Outline, Place, Shape};

const PT: f32 = 96. / 72.;

pub fn outline(s: &Shape, w: f32, h: f32) -> Vec<GeomPath> {
    match &s.outline {
        Outline::Custom(n) => geometry::custom(n, w, h),
        Outline::Preset(n, v) => {
            let adjust = |k: &str| v.iter().find(|x| x.0 == k).map(|x| x.1);
            geometry::preset(n, &adjust, w, h).or_else(|| geometry::preset("rect", &|_| None, w, h)).unwrap_or_default()
        }
    }
}
/// The head of an arrow whose tip is `b`, coming from `a`.
fn head(a: (f32, f32), b: (f32, f32), size: f32) -> Vec<(f32, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.hypot(dy).max(0.01);
    let (ux, uy) = (dx / n * size, dy / n * size);
    vec![b, (b.0 - ux - uy * 0.5, b.1 - uy + ux * 0.5), (b.0 - ux + uy * 0.5, b.1 - uy - ux * 0.5)]
}

pub fn draw(s: &Shape, [x, y, w, h]: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
    let (cx, cy) = (w / 2., h / 2.);
    let (sin, cos) = s.rotation.to_radians().sin_cos();
    let place = |(mut px, mut py): (f32, f32)| {
        if s.flip.0 {
            px = w - px;
        }
        if s.flip.1 {
            py = h - py;
        }
        let (dx, dy) = (px - cx, py - cy);
        (x + cx + dx * cos - dy * sin, y + cy + dx * sin + dy * cos)
    };
    let thickness = (s.width * z).max(0.5);
    for p in outline(s, w, h) {
        let shade = GeomPath { contours: vec![], curves: vec![], ..p };
        let contours: Vec<(Vec<(f32, f32)>, bool)> = p.contours.into_iter().map(|(v, closed)| (v.into_iter().map(place).collect(), closed)).collect();
        if let Some(c) = s.border.filter(|_| s.line) {
            if let Some((v, _)) = contours.first().filter(|c| c.0.len() > 1) {
                let size = (thickness * 4.).max(7. * z);
                let n = v.len();
                for (_, a, b) in [(s.heads.0, v[1], v[0]), (s.heads.1, v[n - 2], v[n - 1])].into_iter().filter(|h| h.0) {
                    o.push(Command::Polygon { points: head(a, b, size), color: c });
                }
            }
        }
        o.push(Command::Figure(
            Figure {
                contours,
                fill: s.fill.filter(|_| p.fill && !s.line).map(|c| Paint::Solid(shade.tint(c), 1.)),
                stroke: s.border.filter(|_| p.line).map(|color| render::Stroke { thickness, color, alpha: 1., dash: Dash::Solid }),
            }
            .into(),
        ));
    }
    if s.text.is_empty() || s.line {
        return;
    }
    let face = f.find("Carlito", s.bold, s.italic);
    let t = [Run { text: s.text.clone(), face, size: s.size * PT * z, color: s.color, underline: false, strike: false, rise: 0. }];
    let margin = (9.6 * z).min(w / 8.);
    let lines = compose(&t, Some((w - 2. * margin).max(1.)), h.max(1.) * 2., f);
    let height: f32 = lines.iter().map(|l| l.height()).sum();
    let mut yy = match s.down {
        Place::Start => y + 4.8 * z,
        Place::Middle => y + (h - height) / 2.,
        Place::End => y + h - height - 4.8 * z,
    }
    .max(y);
    o.push(Command::Clip { x, y, w, h });
    for l in lines {
        let free = w - 2. * margin - l.width;
        let dx = match s.across {
            Place::Start => 0.,
            Place::Middle => free / 2.,
            Place::End => free,
        };
        l.paint(&t, x + margin + dx.max(0.), yy + l.asc, o);
        yy += l.height();
    }
    o.push(Command::EndClip);
}
