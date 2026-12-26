//! The outline that the text follows round a picture or a shape, in place of its box: Word's
//! `wrapPolygon`, VML's `wrapcoords` and OpenDocument's `draw:contour-polygon`.
use crate::xml::Node;
use std::fmt::Write as _;

/// Most corners of one: those of a file that has more are thinned out.
pub const MAX_POINTS: usize = 500;
/// Most of them that are read.
const MOST_READ: usize = 100_000;
/// What Word divides each side of the box in.
const PARTS: f32 = 21_600.;

#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    /// Its corners, as parts of the box of the object before it is turned. They may be out of it.
    pub points: Vec<[f32; 2]>,
    /// The text also goes in the gaps between its parts, and not only outside of it.
    pub through: bool,
    /// Somebody moved its corners.
    pub edited: bool,
}
impl Contour {
    /// `None` if there is no outline in those corners.
    pub fn new(points: impl IntoIterator<Item = [f32; 2]>, through: bool, edited: bool) -> Option<Contour> {
        let mut v: Vec<[f32; 2]> = vec![];
        for p in points.into_iter().take(MOST_READ).filter(|p| p.iter().all(|x| x.is_finite())) {
            let p = p.map(|x| x.clamp(-1., 2.));
            if v.last() != Some(&p) {
                v.push(p);
            }
        }
        if v.len() > MAX_POINTS {
            let n = v.len();
            v = (0..MAX_POINTS).map(|i| v[i * n / MAX_POINTS]).collect();
        }
        if v.len() > 1 && v.first() == v.last() {
            v.pop();
        }
        let size = |k: usize| v.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - v.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
        (v.len() > 2 && size(0) > 0. && size(1) > 0.).then_some(Contour { points: v, through, edited })
    }
    /// That of the whole box.
    pub fn whole() -> Contour {
        Contour { points: vec![[0., 0.], [0., 1.], [1., 1.], [1., 0.]], through: false, edited: false }
    }
    /// Whether it is that of the whole box, but for the rounding: there is nothing to follow.
    pub fn is_whole(&self) -> bool {
        let edge = |x: f32| x.abs() < 0.01 || (x - 1.).abs() < 0.01;
        let corner = |a: f32, b: f32| self.points.iter().any(|p| (p[0] - a).abs() < 0.01 && (p[1] - b).abs() < 0.01);
        self.points.iter().all(|p| edge(p[0]) && edge(p[1])) && self.points.len() == 4 && corner(0., 0.) && corner(0., 1.) && corner(1., 0.) && corner(1., 1.)
    }
    /// From the corners of a `wrapPolygon`, as they are written.
    pub fn of_word<'a>(points: impl IntoIterator<Item = (Option<&'a str>, Option<&'a str>)>, through: bool, edited: bool) -> Option<Contour> {
        let n = |v: Option<&str>| v.and_then(|v| v.trim().parse::<f32>().ok()).map_or(f32::NAN, |v| v / PARTS);
        Contour::new(points.into_iter().map(|(x, y)| [n(x), n(y)]), through, edited)
    }
    /// What the `wp:inline` or `wp:anchor` of a drawing says of it.
    pub fn of_anchor(a: &Node) -> Option<Contour> {
        let (w, through) = a.child("wrapTight").map(|w| (w, false)).or_else(|| Some((a.child("wrapThrough")?, true)))?;
        let p = w.child("wrapPolygon")?;
        let points = p.children.iter().filter(|c| c.is("start") || c.is("lineTo")).map(|c| (c.attr("x"), c.attr("y")));
        Contour::of_word(points, through, matches!(p.attr("edited"), Some("1" | "true")))
    }
    /// VML's `wrapcoords`: pairs of numbers with nothing between them but spaces.
    pub fn of_vml(coords: &str, through: bool) -> Option<Contour> {
        let mut n = coords.split_ascii_whitespace();
        Contour::of_word(std::iter::from_fn(|| Some((Some(n.next()?), Some(n.next()?)))), through, false)
    }
    /// The `wrapTight` or `wrapThrough` of a drawing whose prefix is `pre`, with its side (`wrapText`).
    pub fn word(&self, pre: &str, side: &str) -> String {
        let name = if self.through { "wrapThrough" } else { "wrapTight" };
        let mut o = format!("<{pre}:{name} wrapText=\"{side}\"><{pre}:wrapPolygon edited=\"{}\">", self.edited as u8);
        for (i, p) in self.points.iter().chain(self.points.first()).enumerate() {
            let [x, y] = p.map(|v| (v * PARTS).round() as i64);
            let _ = write!(o, "<{pre}:{} x=\"{x}\" y=\"{y}\"/>", if i == 0 { "start" } else { "lineTo" });
        }
        let _ = write!(o, "</{pre}:wrapPolygon></{pre}:{name}>");
        o
    }
    /// From the `svg:viewBox` and the `draw:points` of a `draw:contour-polygon`.
    pub fn of_odf(view: &str, points: &str, through: bool, edited: bool) -> Option<Contour> {
        let mut n = view.split([' ', ',']).filter(|t| !t.is_empty()).map(|t| t.parse::<f32>().ok());
        let mut next = || n.next().flatten();
        let (x, y, w, h) = (next()?, next()?, next()?, next()?);
        if !(w > 0. && h > 0.) {
            return None;
        }
        let points = points.split_ascii_whitespace().map(|t| {
            let (a, b) = t.split_once(',').unwrap_or((t, ""));
            let n = |t: &str| t.parse::<f32>().unwrap_or(f32::NAN);
            [(n(a) - x) / w, (n(b) - y) / h]
        });
        Contour::new(points, through, edited)
    }
    /// The `draw:contour-polygon` of a picture of that size, in points.
    pub fn odf(&self, w: f32, h: f32) -> String {
        // In hundredths of a millimetre, as LibreOffice counts them.
        let [a, b] = [w, h].map(|v| (v as f64 * 2540. / 72.).round().clamp(1., 1e6));
        let mut o = format!("<draw:contour-polygon svg:width=\"{}cm\" svg:height=\"{}cm\" svg:viewBox=\"0 0 {a} {b}\" draw:points=\"", a / 1000., b / 1000.);
        for (i, p) in self.points.iter().chain(self.points.first()).enumerate() {
            let _ = write!(o, "{}{},{}", if i > 0 { " " } else { "" }, (p[0] as f64 * a).round(), (p[1] as f64 * b).round());
        }
        let _ = write!(o, "\" draw:recreate-on-edit=\"{}\"/>", !self.edited);
        o
    }
    /// Said of the whole of a picture, what is left of it once cropped (left, top, right and bottom).
    pub fn cropped(&self, clip: [f32; 4]) -> Option<Contour> {
        let [l, t, r, b] = clip;
        let (w, h) = (1. - l - r, 1. - t - b);
        if !(w > 0.001 && h > 0.001) {
            return None;
        }
        // What is out of sight is not followed.
        let points = self.points.iter().map(|p| [((p[0] - l) / w).clamp(-0.05, 1.05), ((p[1] - t) / h).clamp(-0.05, 1.05)]);
        Contour::new(points, self.through, self.edited)
    }
    /// The other way round: of the whole picture.
    pub fn uncropped(&self, clip: [f32; 4]) -> Contour {
        let [l, t, r, b] = clip;
        let mut c = self.clone();
        c.points.iter_mut().for_each(|p| *p = [l + p[0] * (1. - l - r), t + p[1] * (1. - t - b)]);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_and_comes_back() {
        let c = Contour::new([[0.5, 0.], [0., 1.], [1., 1.]], true, true).unwrap();
        let x = c.word("wp", "left").replace("<wp:wrapThrough", "<a xmlns:wp=\"w\"><wp:wrapThrough") + "</a>";
        let again = Contour::of_anchor(&Node::read(x.as_bytes()).unwrap()).unwrap();
        assert_eq!(again, c);
        let o = c.odf(100., 200.);
        let of = |k: &str| o.split_once(&format!("{k}=\"")).unwrap().1.split_once('"').unwrap().0;
        let again = Contour::of_odf(of("svg:viewBox"), of("draw:points"), true, true).unwrap();
        assert!(again.points.iter().zip(&c.points).all(|(a, b)| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3), "{again:?}");
        assert_eq!(Contour::of_vml("10800 0 0 21600 21600 21600", false).unwrap().points, c.points);
        let clip = [0.25, 0., 0.25, 0.5];
        let part = Contour::new([[0.5, 0.], [0.25, 0.5], [0.75, 0.5]], false, false).unwrap();
        assert_eq!(part.cropped(clip).unwrap().points, c.points);
        assert_eq!(part.cropped(clip).unwrap().uncropped(clip), part);
    }
    #[test]
    fn a_bad_one_is_nothing_and_a_long_one_is_thinned() {
        assert!(Contour::of_vml("", false).is_none());
        assert!(Contour::of_vml("1 2 3", false).is_none());
        assert!(Contour::of_vml("NaN 0 inf 5 1e40 7 x y", false).is_none());
        assert!(Contour::of_vml("0 0 0 21600 0 100", false).is_none(), "no width");
        assert!(Contour::of_odf("0 0 0 10", "0,0 1,1 2,0", false, false).is_none());
        assert!(Contour::of_odf("0 0 10", "0,0 1,1 2,0", false, false).is_none());
        let far = Contour::of_vml("-99999999 -99999999 99999999 0 0 99999999", false).unwrap();
        assert!(far.points.iter().flatten().all(|v| (-1. ..=2.).contains(v)));
        let many = Contour::new((0..90_000).map(|i| (i as f32 / 5_000.).sin_cos().into()), false, false).unwrap();
        assert!(many.points.len() <= MAX_POINTS);
        assert!(Contour::whole().is_whole() && !far.is_whole());
    }
}
