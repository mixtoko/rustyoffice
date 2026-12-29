//! A picture repeated to cover a shape (`a:tile`).
use crate::{image_read, look::Filter, Command, Figure, Paint};
use ooxml::xml::Node;
use std::sync::Arc;

/// Most times that a small picture is put in another one, in each direction, and the side of that one.
const MAX_TIMES: u32 = 32;
const MAX_SIDE: u32 = 2048;
/// The last ones made are kept: the same page is drawn many times.
const KEPT: usize = 4;

/// What is made of a picture: how many times it is repeated, or which way every other one is out of step
/// and by how much.
#[derive(Clone, Copy, PartialEq)]
enum How {
    Times(u32),
    Step(Step),
}
/// Every other row (`down` false) or column goes further by this part of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub down: bool,
    pub part: f32,
}
type Made = (Arc<Vec<u8>>, How, Option<Arc<Vec<u8>>>);
thread_local! {
    static MADE: std::cell::RefCell<Vec<Made>> = const { std::cell::RefCell::new(vec![]) };
}

/// The picture that `how` says, if it is not too big.
fn several(data: &Arc<Vec<u8>>, how: How) -> Option<Arc<Vec<u8>>> {
    if let Some(d) = MADE.with_borrow(|v| v.iter().find(|m| Arc::ptr_eq(&m.0, data) && m.1 == how).map(|m| m.2.clone())) {
        return d;
    }
    let made = match how {
        How::Times(n) => repeat(data, n),
        How::Step(s) => stepped(data, s),
    }
    .map(Arc::new);
    MADE.with_borrow_mut(|v| {
        if v.len() >= KEPT {
            v.remove(0);
        }
        v.push((data.clone(), how, made.clone()));
    });
    made
}
/// Two of them, the second one out of step: repeated, they are its rows or its columns.
fn stepped(data: &[u8], s: Step) -> Option<Vec<u8>> {
    let fits = |(w, h): (u32, u32)| w > 0 && h > 0 && w.max(h) <= MAX_SIDE;
    if !fits(image_read::dimensions(data)?) {
        return None;
    }
    let one = image_read::decode(data)?.to_rgba8();
    let (w, h) = one.dimensions();
    if !fits((w, h)) {
        return None;
    }
    let by = |side: u32| (s.part.rem_euclid(1.) * side as f32).round() as u32 % side;
    let (wide, high) = if s.down { (w * 2, h) } else { (w, h * 2) };
    let mut px = Vec::with_capacity((wide * high * 4) as usize);
    for y in 0..high {
        for x in 0..wide {
            let (x, y) = match s.down {
                true if x >= w => (x - w, (y + h - by(h)) % h),
                false if y >= h => ((x + w - by(w)) % w, y - h),
                _ => (x, y),
            };
            px.extend_from_slice(&one.get_pixel(x, y).0);
        }
    }
    let clear = one.as_raw().chunks_exact(4).any(|p| p[3] < 255);
    crate::metafile::png_of(wide, high, px, clear)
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

/// A picture repeated in rows and columns that touch: a shape has one of these, not a figure per copy.
#[derive(Clone, Debug)]
pub struct Tiled {
    pub data: Arc<Vec<u8>>,
    pub clip: [f32; 4],
    /// Takes the unit square to the first copy, as that of a picture; the others go on along its sides.
    pub m: [f32; 6],
    /// How many across and down.
    pub count: [u32; 2],
    /// Every other one is turned over across, or down: whether the first one is.
    pub flips: [Option<bool>; 2],
    pub alpha: f32,
    pub look: Filter,
}
impl Tiled {
    /// Whether the copy in a column (`way` 0) or a row (1) is turned over.
    pub fn turned(&self, way: usize, k: u32) -> bool {
        self.flips[way].is_some_and(|first| first != (k % 2 == 1))
    }
    /// Where each copy goes, as the matrix of a picture.
    pub fn places(&self) -> impl Iterator<Item = [f32; 6]> + '_ {
        let m = self.m;
        let side = move |way: usize, k: u32| if self.turned(way, k) { (-1., k as f32 + 1.) } else { (1., k as f32) };
        (0..self.count[1]).flat_map(move |j| (0..self.count[0]).map(move |i| (i, j))).map(move |(i, j)| {
            let ((a, u), (b, v)) = (side(0, i), side(1, j));
            [m[0] * a, m[1] * a, m[2] * b, m[3] * b, m[4] + m[0] * u + m[2] * v, m[5] + m[1] * u + m[3] * v]
        })
    }
    /// The same place with the columns the other way round, for what is seen in a mirror and must not be.
    pub fn unmirrored(&mut self) {
        let (m, n) = (self.m, self.count[0]);
        let last = n.checked_sub(1).is_some_and(|k| self.turned(0, k));
        self.flips[0] = self.flips[0].map(|_| last);
        self.m = [-m[0], -m[1], m[2], m[3], m[4] + m[0] * n as f32, m[5] + m[1] * n as f32];
    }
    fn picture(&self, m: [f32; 6]) -> Paint {
        Paint::Image { data: self.data.clone(), clip: self.clip, m, alpha: self.alpha, look: self.look }
    }
}

/// Points that the copies of all the shapes of a document may take, once apart.
pub const MOST_POINTS: usize = 4_000_000;

/// Each copy as a picture of its own, for what looks into every one of them. `left` is how many
/// points there is room for: a shape that needs more has the picture once, all over it.
pub fn apart(cmds: &mut Vec<Command>, left: &mut usize) {
    let is = |c: &Command| matches!(c, Command::Figure(g) if matches!(g.fill, Some(Paint::Tiled(_))));
    if !cmds.iter().any(is) {
        return;
    }
    let mut o = Vec::with_capacity(cmds.len());
    for c in cmds.drain(..) {
        let Command::Figure(mut g) = c else {
            o.push(c);
            continue;
        };
        let t = match g.fill.take() {
            Some(Paint::Tiled(t)) => t,
            f => {
                g.fill = f;
                o.push(Command::Figure(g));
                continue;
            }
        };
        let points = g.contours.iter().map(|c| c.0.len() + 4).sum::<usize>() + 16;
        let all = points.saturating_mul(t.count[0] as usize).saturating_mul(t.count[1] as usize);
        let mut put = |m: [f32; 6]| o.push(Command::Figure(Box::new(Figure { contours: g.contours.clone(), fill: Some(t.picture(m)), stroke: None })));
        if all <= *left {
            *left -= all;
            t.places().for_each(put);
        } else {
            let (m, [x, y]) = (t.m, t.count.map(|n| n as f32));
            put([m[0] * x, m[1] * x, m[2] * y, m[3] * y, m[4], m[5]]);
        }
        if g.stroke.is_some() {
            o.push(Command::Figure(g));
        }
    }
    *cmds = o;
}

/// Most copies of a picture drawn in a shape; with more, each one has several.
const MAX_TILES: f32 = 600.;

/// The picture of a tiled fill, as many times as it takes to cover a box.
pub fn tiles(tile: &Node, fill: &Paint, area: [f32; 4]) -> Option<Paint> {
    tiles_in_step(tile, fill, area, None)
}
/// With every other row or column out of step, as ODF has them.
pub fn tiles_in_step(tile: &Node, fill: &Paint, [x, y, w, h]: [f32; 4], step: Option<Step>) -> Option<Paint> {
    let Paint::Image { data, clip, alpha, look, .. } = fill else { return None };
    // As big as the picture says that it is, or at 96 dots per inch.
    let (iw, ih) = match ooxml::picture::dimensions(data) {
        Some((w, h, x, y)) => ((w as f64 * 72. / x) as f32, (h as f64 * 72. / y) as f32),
        None => crate::canvas::image_size(data).map(|i| (i.0 as f32 * 0.75, i.1 as f32 * 0.75))?,
    };
    let mut data = data.clone();
    let n = |k: &str, d: f32| tile.num::<f32>(k).filter(|v| v.is_finite()).unwrap_or(d);
    let (mut tw, mut th) = (iw * n("sx", 1e5) / 1e5, ih * n("sy", 1e5) / 1e5);
    // Nothing is seen of what is this small, and it must not take forever.
    if tw < 0.5 || th < 0.5 {
        return None;
    }
    let corner = tile.attr("algn").map_or("tl", |c| if c == "ctr" { "" } else { c });
    let at = |start: char, end: char, room: f32| if corner.contains(end) { room } else if corner.contains(start) { 0. } else { room / 2. };
    let (ox, oy) = (at('l', 'r', w - tw) + n("tx", 0.) / 12700., at('t', 'b', h - th) + n("ty", 0.) / 12700.);
    // Two rows or columns in one picture, unless every other one is turned over too.
    let plain = tile.attr("flip").is_none_or(|f| f == "none") && clip.iter().all(|c| *c == 0.);
    if let Some((s, two)) = step.filter(|_| plain).and_then(|s| Some((s, several(&data, How::Step(s))?))) {
        data = two;
        *if s.down { &mut tw } else { &mut th } *= 2.;
    }
    let copies = |tw: f32, th: f32| (w / tw + 2.) * (h / th + 2.);
    if copies(tw, th) > MAX_TILES {
        // A picture with several of them, as many as needed.
        if tile.attr("flip").is_some_and(|f| f != "none") || clip.iter().any(|c| *c != 0.) {
            return None;
        }
        let times = (2..=MAX_TIMES).find(|k| copies(tw * *k as f32, th * *k as f32) <= MAX_TILES)?;
        data = several(&data, How::Times(times))?;
        (tw, th) = (tw * times as f32, th * times as f32);
    }
    // Every other one turned over, counted from the first.
    let flips = |k: char| tile.attr("flip").is_some_and(|f| f.contains(k));
    let (fx, fy) = (flips('x'), flips('y'));
    let (bx, by) = ((ox / tw).ceil(), (oy / th).ceil());
    let (ox, oy) = (x + ox - bx * tw, y + oy - by * th);
    let count = |from: f32, to: f32, step: f32| ((to - from) / step - 0.001).ceil().max(0.) as u32;
    let (nx, ny) = (count(ox, x + w, tw), count(oy, y + h, th));
    let first = |flip: bool, before: f32| flip.then(|| before.rem_euclid(2.) >= 1.);
    Some(Paint::Tiled(Box::new(Tiled { data, clip: *clip, m: [tw, 0., 0., th, ox, oy], count: [nx, ny], flips: [first(fx, bx), first(fy, by)], alpha: *alpha, look: *look })))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tiled(flips: [Option<bool>; 2], count: [u32; 2]) -> Tiled {
        Tiled { data: Arc::new(vec![]), clip: [0.; 4], m: [10., 0., 0., 5., 100., 50.], count, flips, alpha: 1., look: Filter::default() }
    }
    #[test]
    fn copies_in_a_mirror_read_as_before() {
        for (flips, n) in [([None; 2], 3), ([Some(false), None], 3), ([Some(false), Some(true)], 4), ([Some(true), None], 4)] {
            let t = tiled(flips, [n, 2]);
            let mut g = Figure { contours: vec![], fill: Some(Paint::Tiled(Box::new(t.clone()))), stroke: None };
            // Mirrored about x = 200, and each copy turned back.
            g.transform(&|p| (400. - p.0, p.1));
            let Some(Paint::Tiled(mut q)) = g.fill else { panic!() };
            q.unmirrored();
            let mut want: Vec<[f32; 6]> = t.places().map(|m| [m[0], 0., 0., m[3], 400. - m[4] - m[0], m[5]]).collect();
            let mut got: Vec<[f32; 6]> = q.places().map(|m| m.map(|v| v + 0.)).collect();
            for v in [&mut want, &mut got] {
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            }
            assert_eq!(got, want, "{flips:?} {n}");
        }
    }
    #[test]
    fn every_other_row_is_out_of_step() {
        // Red, green, blue and white, in a row.
        let row = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 255]];
        let one = Arc::new(crate::metafile::png_of(4, 1, row.concat(), false).unwrap());
        let fill = Paint::Image { data: one, clip: [0.; 4], m: [1., 0., 0., 1., 0., 0.], alpha: 1., look: Filter::default() };
        let tile = Node::read(br#"<a:tile xmlns:a="a" sx="100000" sy="100000"/>"#).unwrap();
        let of = |step| match tiles_in_step(&tile, &fill, [0., 0., 30., 7.5], step) {
            Some(Paint::Tiled(t)) => (image_read::decode(&t.data).unwrap().to_rgba8(), [t.m[0], t.m[3]], t.count),
            _ => panic!(),
        };
        assert_eq!((of(None).1, of(None).2), ([3., 0.75], [10, 10]));
        let (p, size, count) = of(Some(Step { down: false, part: 0.25 }));
        assert_eq!((p.dimensions(), size, count), ((4, 2), [3., 1.5], [10, 5]));
        assert_eq!(p.as_raw()[16..], [row[3], row[0], row[1], row[2]].concat());
        let (p, size, count) = of(Some(Step { down: true, part: 0.5 }));
        assert_eq!((p.dimensions(), size, count), ((8, 1), [6., 0.75], [5, 10]));
        // One with 20 dots per centimetre is not as big as at 96 per inch.
        let Paint::Image { data, .. } = &fill else { panic!() };
        let mut b = data.to_vec();
        b.splice(33..33, [&9u32.to_be_bytes()[..], b"pHYs", &2000u32.to_be_bytes(), &2000u32.to_be_bytes(), &[1, 0, 0, 0, 0]].concat());
        let fine = Paint::Image { data: Arc::new(b), clip: [0.; 4], m: [1., 0., 0., 1., 0., 0.], alpha: 1., look: Filter::default() };
        let Some(Paint::Tiled(t)) = tiles(&tile, &fine, [0., 0., 30., 7.5]) else { panic!() };
        assert!((t.m[0] - 4. * 72. / 50.8).abs() < 0.001, "{:?}", t.m);
    }
    #[test]
    fn copies_apart_take_no_more_than_there_is_room_for() {
        let figure = || Command::Figure(Box::new(Figure { contours: vec![(vec![(0., 0.); 80], true)], fill: Some(Paint::Tiled(Box::new(tiled([None; 2], [10, 10])))), stroke: None }));
        let mut v: Vec<Command> = (0..5).map(|_| figure()).collect();
        let mut left = 25_000;
        apart(&mut v, &mut left);
        assert_eq!((v.len(), left), (2 * 100 + 3, 5_000));
        let Command::Figure(g) = &v[202] else { panic!() };
        assert!(matches!(g.fill, Some(Paint::Image { m: [100., _, _, 50., 100., 50.], .. })), "{g:?}");
    }
}
