//! Looks for anything left in the areas of a page that is already clean. It shares nothing with
//! what cleans it: that cuts by calculation, and this only takes samples of what would be painted.
use super::Area;
use render::{image_read, metafile, Command, Paint};
use std::collections::HashMap;
use std::sync::Arc;
use swash::scale::ScaleContext;
use swash::zeno::{Command as Path, PathData};

type P = (f32, f32);
/// Nearer to the edge than this, in points, is rounding.
const EDGE: f32 = 0.08;
/// Between two samples of a line, in points.
const STEP: f32 = 0.25;
/// Samples at each side of an area.
const GRID: usize = 9;
/// Darker than this is black, after a photo is compressed.
const BLACK: u8 = 48;

/// How far inside the area a point is; negative if it is out.
fn depth(a: Area, p: P) -> f32 {
    (p.0 - a[0]).min(a[2] - p.0).min(p.1 - a[1]).min(a[3] - p.1)
}
fn edge(a: Area) -> f32 {
    EDGE.min((a[2] - a[0]).min(a[3] - a[1]) / 4.)
}
fn grid(a: Area) -> impl Iterator<Item = P> {
    let at = |lo: f32, hi: f32, i: usize| lo + (hi - lo) * (i as f32 + 0.5) / GRID as f32;
    (0..GRID * GRID).map(move |i| (at(a[0], a[2], i % GRID), at(a[1], a[3], i / GRID)))
}

/// Whether something of these orders is painted in one of the areas, or could be read from them.
/// The black boxes are not there yet.
pub(super) fn leaks(p: &layout::Page, areas: &[Area]) -> bool {
    if p.links.iter().any(|l| areas.iter().flat_map(|a| grid(*a)).any(|q| q.0 > l.bbox[0] && q.0 < l.bbox[0] + l.bbox[2] && q.1 > l.bbox[1] && q.1 < l.bbox[1] + l.bbox[3])) {
        return true;
    }
    let mut seen = Seen::default();
    p.commands.iter().any(|c| seen.leak(c, areas))
}
#[derive(Default)]
struct Seen {
    cx: ScaleContext,
    /// Points of the outline of each glyph, in ems.
    glyphs: HashMap<(u64, u16), Vec<P>>,
}
impl Seen {
    fn leak(&mut self, c: &Command, areas: &[Area]) -> bool {
        let rect = |x: f32, y: f32, w: f32, h: f32| {
            let (x0, x1, y0, y1) = (x.min(x + w), x.max(x + w), y.min(y + h), y.max(y + h));
            areas.iter().any(|a| {
                let e = edge(*a);
                x1 > a[0] + e && x0 < a[2] - e && y1 > a[1] + e && y0 < a[3] - e
            })
        };
        match c {
            Command::Clip { .. } | Command::EndClip => false,
            Command::ScreenOnly(_) => true,
            Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } => rect(*x, *y, *w, *h),
            Command::Line { x0, y0, x1, y1, thickness, .. } => line((*x0, *y0), (*x1, *y1), *thickness, areas),
            Command::Polygon { points, .. } => fill(&[(points.clone(), true)], areas),
            Command::Image { x, y, w, h, data, clip } => picture(data, *clip, [*w, 0., 0., *h, *x, *y], areas),
            Command::Text { x, y, size, shape, rotation, .. } => {
                let t = rotation.to_radians();
                shape.glyphs.iter().any(|g| {
                    let Some(f) = shape.faces.get(g.face as usize) else { return true };
                    let cx = &mut self.cx;
                    let v = self.glyphs.entry((f.key, g.id)).or_insert_with(|| {
                        let mut v = vec![];
                        let mut e = cx.builder(f.font()).size(100.).hint(false).variations(f.variations()).build();
                        if let Some(o) = e.scale_outline(g.id) {
                            for c in o.path().commands() {
                                if let Path::MoveTo(p) | Path::LineTo(p) | Path::QuadTo(_, p) | Path::CurveTo(_, _, p) = c {
                                    v.push((p.x / 100., p.y / 100.));
                                }
                            }
                        }
                        // The middle, for letters of few points.
                        let n = v.len().max(1) as f32;
                        let m = v.iter().fold((0., 0.), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
                        v.push(if v.is_empty() { (g.advance / 2. / shape.look.stretch, 0.25) } else { m });
                        v
                    });
                    areas.iter().any(|a| {
                        // A sliver of a letter that is seen may be there.
                        let e = (0.07 * size).min(0.47 * (a[2] - a[0]).min(a[3] - a[1]));
                        v.iter().any(|p| {
                            let (u, v) = ((g.x + p.0 * shape.look.stretch) * size, (g.y + p.1) * size);
                            depth(*a, (x + u * t.cos() - v * t.sin(), y - u * t.sin() - v * t.cos())) > e
                        })
                    })
                })
            }
            Command::Figure(g) => {
                let by_stroke = g.stroke.as_ref().is_some_and(|s| {
                    g.contours.iter().any(|(v, closes)| {
                        let back = (*closes && v.len() > 1).then(|| (v[v.len() - 1], v[0]));
                        v.windows(2).map(|w| (w[0], w[1])).chain(back).any(|(a, b)| line(a, b, s.thickness, areas))
                    })
                });
                by_stroke
                    || match &g.fill {
                        None => false,
                        Some(Paint::Solid(_, a)) if *a <= 0. => fill(&g.contours, areas),
                        Some(Paint::Image { data, clip, m, .. }) => fill(&g.contours, areas) || picture(data, *clip, *m, areas),
                        // One that goes by an area does so as pixels.
                        Some(_) => fill(&g.contours, areas),
                    }
            }
        }
    }
}
fn line(a: P, b: P, thickness: f32, areas: &[Area]) -> bool {
    let half = thickness.max(0.) / 2.;
    let near = |a0: Area| {
        // A long one is only looked at where it may be near.
        let r = [a0[0] - half, a0[1] - half, a0[2] + half, a0[3] + half];
        a.0.min(b.0) < r[2] && a.0.max(b.0) > r[0] && a.1.min(b.1) < r[3] && a.1.max(b.1) > r[1]
    };
    let areas: Vec<&Area> = areas.iter().filter(|a| near(**a)).collect();
    if areas.is_empty() {
        return false;
    }
    let n = ((b.0 - a.0).hypot(b.1 - a.1) / STEP).ceil().clamp(1., 100_000.) as usize;
    (0..=n).any(|i| {
        let t = i as f32 / n as f32;
        let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        areas.iter().any(|a| depth(**a, p) > edge(**a) - half)
    })
}
/// Whether an outline has a point in an area, or goes around one of its samples.
fn fill(v: &[(Vec<P>, bool)], areas: &[Area]) -> bool {
    let of = |f: fn(f32, f32) -> f32, from: f32, k: usize| v.iter().flat_map(|c| &c.0).fold(from, |m, p| f(m, if k == 0 { p.0 } else { p.1 }));
    let b = [of(f32::min, f32::MAX, 0), of(f32::min, f32::MAX, 1), of(f32::max, f32::MIN, 0), of(f32::max, f32::MIN, 1)];
    areas.iter().any(|a| {
        if b[0] >= a[2] || b[2] <= a[0] || b[1] >= a[3] || b[3] <= a[1] {
            return false;
        }
        v.iter().any(|(c, _)| c.iter().any(|p| depth(*a, *p) > edge(*a)))
            || grid(*a).any(|q| {
                // How many times it goes around the point, adding angles.
                v.iter().any(|(c, _)| {
                    let turn: f32 = (0..c.len()).map(|i| {
                        let (a, b) = (c[i], c[(i + 1) % c.len()]);
                        let (a, b) = ((a.0 - q.0, a.1 - q.1), (b.0 - q.0, b.1 - q.1));
                        (a.0 * b.1 - a.1 * b.0).atan2(a.0 * b.0 + a.1 * b.1)
                    }).sum();
                    turn.abs() > 3.
                })
            })
    })
}
/// Whether a pixel of the picture that falls in an area is not black.
fn picture(data: &Arc<Vec<u8>>, crop: [f32; 4], m: [f32; 6], areas: &[Area]) -> bool {
    let d = m[0] * m[3] - m[1] * m[2];
    let back = |p: P| {
        let (x, y) = (p.0 - m[4], p.1 - m[5]);
        ((x * m[3] - y * m[2]) / d, (y * m[0] - x * m[1]) / d)
    };
    // The whole picture, with what is cropped.
    let k = [1. - crop[0] - crop[2], 1. - crop[1] - crop[3]];
    let of = |p: P| {
        let (u, v) = back(p);
        (crop[0] + u * k[0], crop[1] + v * k[1])
    };
    let hits: Vec<P> = areas.iter().flat_map(|a| grid(*a)).map(of).filter(|q| !(q.0 < 0. || q.0 > 1. || q.1 < 0. || q.1 > 1.)).collect();
    if hits.is_empty() {
        return false;
    }
    if d == 0. || metafile::is_metafile(data) {
        return true;
    }
    // One that cannot be read is not painted; it should not be here.
    let Some(im) = image_read::decode(data) else { return true };
    let im = im.into_rgba8();
    let at = |v: f32, n: u32| ((v * n as f32) as u32).min(n - 1);
    hits.iter().any(|q| {
        let p = im.get_pixel(at(q.0, im.width()), at(q.1, im.height())).0;
        p[3] != 255 || p[..3].iter().any(|c| *c > BLACK)
    })
}
