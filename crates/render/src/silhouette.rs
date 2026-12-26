//! The outline of a shape or of what is seen of a picture, in a few corners, for the text to go
//! round it. In parts of the box, from 0 to 1.
use crate::geometry::{self, GeomPath, Point};
use ooxml::xml::Node;

/// Corners it has at most.
const MOST: usize = 80;
/// Corners of one line that are looked at one by one. With more, only how far it goes at each height.
const FEW: usize = 2_000;
/// Strips that what has several parts is looked at in.
const ROWS: usize = 96;
/// Less than this opacity, of 255, is not seen.
const SEEN: u8 = 26;

/// Of a `prstGeom` or a `custGeom`, in a box of `w` × `h`. `None` for one that takes all of it, or
/// that has nothing inside.
pub fn of_geometry(g: &Node, w: f32, h: f32) -> Option<Vec<[f32; 2]>> {
    if !(w > 0. && h > 0.) {
        return None;
    }
    of_paths(&geometry::of_node(g, w, h)?, w, h)
}
fn of_paths(paths: &[GeomPath], w: f32, h: f32) -> Option<Vec<[f32; 2]>> {
    let all: Vec<&[Point]> = paths.iter().flat_map(|p| &p.contours).map(|c| &c.0[..]).filter(|c| c.len() > 1 && c.iter().all(|p| p.0.is_finite() && p.1.is_finite())).collect();
    let edges = |c: &[Point]| c.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |m, p| [m[0].min(p.0), m[1].min(p.1), m[2].max(p.0), m[3].max(p.1)]);
    let ends = all.iter().map(|c| edges(c)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    let size = w.max(h);
    // One that has all the others inside is enough.
    let outer = all.iter().find(|c| (3..=FEW).contains(&c.len()) && edges(c).iter().zip(&ends).all(|(a, b)| (a - b).abs() < size * 0.002));
    let points = match outer.filter(|_| all.len() == 1 || paths.iter().any(|p| p.fill)) {
        Some(c) => c.to_vec(),
        None => {
            let (top, tall) = (ends[1], ends[3] - ends[1]);
            if tall < size * 0.001 || ends[2] - ends[0] < size * 0.001 {
                return None;
            }
            let step = tall / ROWS as f32;
            let mut rows = [None; ROWS];
            for c in &all {
                for (i, p) in c.iter().enumerate() {
                    let q = c[(i + 1) % c.len()];
                    let (p, q) = if p.1 <= q.1 { (*p, q) } else { (q, *p) };
                    let at = |y: f32| if q.1 - p.1 < 1e-4 { p.0 } else { p.0 + (q.0 - p.0) * ((y - p.1) / (q.1 - p.1)).clamp(0., 1.) };
                    let first = (((p.1 - top) / step) as usize).min(ROWS - 1);
                    let last = (((q.1 - top) / step).ceil() as usize).clamp(first + 1, ROWS);
                    for (k, r) in rows.iter_mut().enumerate().take(last).skip(first) {
                        let (a, b) = if q.1 - p.1 < 1e-4 { (p.0, q.0) } else { (at(top + k as f32 * step), at(top + (k + 1) as f32 * step)) };
                        widen(r, a.min(b), a.max(b));
                    }
                }
            }
            around(&rows, top, step)
        }
    };
    finish(points, w, h)
}
/// Of what is seen of a picture that has something clear, cropped on each side (left, top, right
/// and bottom). `None` if all of it is seen.
pub fn of_picture(data: &[u8], clip: [f32; 4]) -> Option<Vec<[f32; 2]>> {
    let im = crate::image_read::decode(data).filter(|i| i.color().has_alpha())?.into_rgba8();
    let (w, h) = im.dimensions();
    let [l, t, r, b] = clip.map(|c| if c.is_finite() { c.clamp(0., 0.95) } else { 0. });
    let (x0, x1) = ((l * w as f32) as usize, ((1. - r) * w as f32).ceil() as usize);
    let (y0, y1) = ((t * h as f32) as usize, ((1. - b) * h as f32).ceil() as usize);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (wide, tall) = (x1 - x0, y1 - y0);
    let n = tall.min(ROWS);
    let mut rows = vec![None; n];
    for (y, line) in im.as_raw().chunks_exact(w as usize * 4).take(y1).skip(y0).enumerate() {
        let line = &line[x0 * 4..x1 * 4];
        let seen = |p: &[u8]| p[3] >= SEEN;
        if let (Some(a), Some(b)) = (line.chunks_exact(4).position(seen), line.chunks_exact(4).rposition(seen)) {
            widen(&mut rows[y * n / tall], a as f32, (b + 1) as f32);
        }
    }
    let seen = rows.iter().position(Option::is_some)?..rows.iter().rposition(Option::is_some)? + 1;
    let step = tall as f32 / n as f32;
    finish(around(&rows[seen.clone()], seen.start as f32 * step, step), wide as f32, tall as f32)
}
fn widen(r: &mut Option<(f32, f32)>, a: f32, b: f32) {
    *r = Some(r.map_or((a, b), |r: (f32, f32)| (r.0.min(a), r.1.max(b))));
}
/// Down the left side of some strips and up the right one. No corner is inside of what they have.
fn around(rows: &[Option<(f32, f32)>], top: f32, step: f32) -> Vec<Point> {
    let mut v = vec![];
    for k in 0..=rows.len() {
        let near = [k.checked_sub(1).and_then(|k| rows[k]), rows.get(k).copied().flatten()];
        let both = near.into_iter().flatten().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        // Where there is nothing, a line in the middle of what there was.
        let last: Option<(f32, (f32, f32))> = v.last().copied();
        let (a, b) = both.or(last.map(|l| ((l.1 .0 + l.1 .1) / 2., (l.1 .0 + l.1 .1) / 2.))).unwrap_or_default();
        v.push((top + k as f32 * step, (a, b)));
    }
    v.iter().map(|r| (r.1 .0, r.0)).chain(v.iter().rev().map(|r| (r.1 .1, r.0))).collect()
}
/// With the corners that tell, in parts of the box.
fn finish(points: Vec<Point>, w: f32, h: f32) -> Option<Vec<[f32; 2]>> {
    let mut v: Vec<Point> = points.iter().map(|p| (p.0 / w, p.1 / h)).collect();
    v.dedup();
    if v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    // With many ties each cut may leave out only one corner: not many times over.
    let mut far = 0.004;
    let mut few = simpler(&v, far);
    while few.len() > MOST {
        far *= if v.len() > ROWS * 4 { 4. } else { 1.5 };
        few = simpler(&v, far);
    }
    let c = ooxml::contour::Contour::new(few.iter().map(|p| [p.0, p.1]), false, false)?;
    (!c.is_whole()).then_some(c.points)
}
/// Douglas and Peucker's way of a closed line: what is left out is no further than `far` from it.
fn simpler(v: &[Point], far: f32) -> Vec<Point> {
    if v.len() < 4 {
        return v.to_vec();
    }
    let dist = |p: Point, a: Point, b: Point| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx * dx + dy * dy;
        let t = if l > 0. { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0., 1.) } else { 0. };
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    let n = v.len();
    // It is cut at the corner that is furthest from the first one.
    let half = (1..n).max_by(|a, b| dist(v[*a], v[0], v[0]).total_cmp(&dist(v[*b], v[0], v[0]))).unwrap_or(1);
    let mut keep = vec![false; n + 1];
    (keep[0], keep[half]) = (true, true);
    let mut left = vec![(0, half), (half, n)];
    while let Some((a, b)) = left.pop() {
        let worst = (a + 1..b).map(|i| (i, dist(v[i], v[a], v[b % n]))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, _)) = worst.filter(|w| w.1 > far) {
            keep[i] = true;
            left.extend([(a, i), (i, b)]);
        }
    }
    (0..n).filter(|i| keep[*i]).map(|i| v[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(name: &str) -> Option<Vec<[f32; 2]>> {
        of_geometry(&Node::read(format!("<a:prstGeom xmlns:a=\"a\" prst=\"{name}\"><a:avLst/></a:prstGeom>").as_bytes()).unwrap(), 200., 100.)
    }
    #[test]
    fn the_outline_of_shapes_has_few_corners() {
        let t = preset("triangle").unwrap();
        assert_eq!(t.len(), 3, "{t:?}");
        assert!(preset("rect").is_none());
        for name in ["ellipse", "cloud", "star5", "cube", "smileyFace", "can", "heart", "rightArrow", "bracePair"] {
            let v = preset(name).unwrap_or_else(|| panic!("{name}"));
            assert!((3..=MOST).contains(&v.len()), "{name}: {}", v.len());
            assert!(v.iter().flatten().all(|x| (-0.1..1.1).contains(x)), "{name}: {v:?}");
        }
        // Close to a line that crosses the box.
        let line = preset("line").unwrap();
        assert!(line.iter().all(|p| (p[0] - p[1]).abs() < 0.03), "{line:?}");
    }
    #[test]
    fn the_outline_of_a_picture_is_what_is_seen_of_it() {
        // A triangle that points down.
        let im = image::RgbaImage::from_fn(120, 60, |x, y| image::Rgba([200, 0, 0, if x > y && x < 119 - y { 255 } else { 0 }]));
        let mut b = std::io::Cursor::new(vec![]);
        im.write_to(&mut b, image::ImageFormat::Png).unwrap();
        let v = of_picture(b.get_ref(), [0.; 4]).unwrap();
        assert!(v.len() < 16, "{v:?}");
        let low = v.iter().filter(|p| p[1] > 0.9).all(|p| (p[0] - 0.5).abs() < 0.1);
        assert!(low && v.iter().any(|p| p[0] < 0.03 && p[1] < 0.05), "{v:?}");
        // Of its left half, one side is straight.
        let v = of_picture(b.get_ref(), [0., 0., 0.5, 0.]).unwrap();
        assert!(v.iter().filter(|p| p[1] > 0.1).any(|p| p[0] > 0.98) && v.iter().all(|p| p[0] <= 1.), "{v:?}");
        let full = image::RgbaImage::from_pixel(9, 9, image::Rgba([1, 2, 3, 255]));
        let mut b = std::io::Cursor::new(vec![]);
        full.write_to(&mut b, image::ImageFormat::Png).unwrap();
        assert!(of_picture(b.get_ref(), [0.; 4]).is_none());
        assert!(of_picture(b"nothing", [0.; 4]).is_none());
    }
    /// A comb: all of its corners are as far from the line between its ends.
    #[test]
    fn many_corners_do_not_take_long() {
        let comb = |n: usize| {
            let mut p = String::from("<a:custGeom xmlns:a=\"a\"><a:pathLst><a:path w=\"60000\" h=\"1000\"><a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo>");
            for i in 1..n {
                p += &format!("<a:lnTo><a:pt x=\"{}\" y=\"{}\"/></a:lnTo>", i * 60000 / n, i % 2 * 1000);
            }
            Node::read((p + "<a:close/></a:path></a:pathLst></a:custGeom>").as_bytes()).unwrap()
        };
        for n in [FEW - 1, 5_000, 59_000] {
            let g = comb(n);
            let t = testdir::CpuTimer::start();
            let v = of_geometry(&g, 200., 100.);
            assert!(v.is_none_or(|v| v.len() <= MOST), "{n}");
            assert!(t.elapsed() < std::time::Duration::from_millis(400), "{n}: {:?}", t.elapsed());
        }
    }
}
