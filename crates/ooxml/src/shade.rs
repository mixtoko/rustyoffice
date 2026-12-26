//! The gradient behind a paragraph. Word has only a colour there (`w:shd`), which is what it sees: the one
//! of the middle. The rest goes beside it, in an attribute of our own (`ro:gradient`), so that whatever
//! puts another colour in its place takes both away.
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// Position from 0 to 1 and colour, in order. Those of a round one start from its centre.
    pub stops: Vec<(f32, u32)>,
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Degrees as in DrawingML: 0 to the right, 90 downwards.
    Linear(f32),
    /// Its centre, in fractions of the box.
    Round(f32, f32),
    Square(f32, f32),
}
/// Whether text of the automatic colour is white over this one, as LibreOffice does: by how much light it
/// gives, except for the blue its shapes are born with. What is seen through counts as if it were over white.
pub fn is_dark(rgb: u32, alpha: f32) -> bool {
    let light = |n: u32| {
        let c = 1. - (1. - (rgb >> n & 0xFF) as f32 / 255.) * alpha;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    rgb != 0x729FCF && 0.2126 * light(16) + 0.7152 * light(8) + 0.0722 * light(0) < 0.3455
}
/// How much of a pattern of `w:shd` is its colour, over what fills it, from 0 to 1; `None` if it only
/// fills. Those of lines, that are not drawn, count a third, as in LibreOffice.
pub fn ink(pattern: &str) -> Option<f64> {
    Some(match pattern {
        "solid" => 1.,
        // The names have no decimals.
        "pct12" => 0.125,
        "pct37" => 0.375,
        "pct62" => 0.625,
        "pct87" => 0.875,
        "horzStripe" | "vertStripe" | "reverseDiagStripe" | "diagStripe" | "horzCross" | "diagCross" | "thinHorzStripe" | "thinVertStripe" | "thinReverseDiagStripe" | "thinDiagStripe" | "thinHorzCross" | "thinDiagCross" => 0.33,
        p => p.strip_prefix("pct")?.parse::<u8>().ok().filter(|v| *v <= 100)? as f64 / 100.,
    })
}
/// The colour that is seen of a pattern: `color` over `fill`, that are black and white if they are not said.
pub fn blend(ink: f64, color: Option<u32>, fill: Option<u32>) -> u32 {
    crate::theme::mix(fill.unwrap_or(0xFFFFFF), color.unwrap_or(0), ink)
}

const MAX_STOPS: usize = 100;
const MAX_WORD: usize = 4000;

impl Gradient {
    /// As it is written: `linear 90 0:FF0000 1:0000FF`.
    pub fn word(&self) -> String {
        let mut o = match self.kind {
            Kind::Linear(a) => format!("linear {a}"),
            Kind::Round(x, y) => format!("round {x},{y}"),
            Kind::Square(x, y) => format!("square {x},{y}"),
        };
        for (p, c) in self.stops.iter().take(MAX_STOPS) {
            let _ = write!(o, " {p}:{:06X}", c & 0xFF_FFFF);
        }
        o
    }
    pub fn from_word(s: &str) -> Option<Gradient> {
        if s.len() > MAX_WORD {
            return None;
        }
        let number = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite());
        let mut parts = s.split(' ');
        let (kind, how) = (parts.next()?, parts.next()?);
        let center = || how.split_once(',').and_then(|(x, y)| Some((number(x)?.clamp(0., 1.), number(y)?.clamp(0., 1.))));
        let kind = match kind {
            "linear" => Kind::Linear(number(how)? % 360.),
            "round" => center().map(|(x, y)| Kind::Round(x, y))?,
            "square" => center().map(|(x, y)| Kind::Square(x, y))?,
            _ => return None,
        };
        let stop = |s: &str| {
            let (p, c) = s.split_once(':')?;
            Some((number(p)?, u32::from_str_radix(c, 16).ok().filter(|c| *c <= 0xFFFFFF)?))
        };
        Gradient::new(parts.take(MAX_STOPS).map(stop).collect::<Option<Vec<_>>>()?, kind)
    }
    /// With its stops in order; `None` with fewer than two.
    pub fn new(mut stops: Vec<(f32, u32)>, kind: Kind) -> Option<Gradient> {
        stops.truncate(MAX_STOPS);
        let mut last = 0f32;
        for s in &mut stops {
            last = s.0.clamp(last, 1.);
            s.0 = last;
        }
        (stops.len() > 1).then_some(Gradient { stops, kind })
    }
    /// As a page on the web has it.
    pub fn css(&self) -> String {
        let mut o = match self.kind {
            // From the bottom to the top is 0 there.
            Kind::Linear(a) => format!("linear-gradient({}deg", (a + 90.).rem_euclid(360.)),
            Kind::Round(x, y) | Kind::Square(x, y) => format!("radial-gradient(circle at {}% {}%", x * 100., y * 100.),
        };
        for (p, c) in &self.stops {
            let _ = write!(o, ", #{c:06X} {}%", (p * 1000.).round() / 10.);
        }
        o + ")"
    }
    /// The colour that stands for all of them: the mean along the gradient.
    pub fn mean(&self) -> u32 {
        let (first, last) = (self.stops[0], self.stops[self.stops.len() - 1]);
        [16, 8, 0].iter().fold(0, |o, k| {
            let c = |s: (f32, u32)| (s.1 >> k & 0xFF) as f32;
            let sum = c(first) * first.0 + c(last) * (1. - last.0) + self.stops.windows(2).map(|w| (c(w[0]) + c(w[1])) / 2. * (w[1].0 - w[0].0)).sum::<f32>();
            o | (sum.round() as u32).min(255) << k
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_is_read_as_it_is_written() {
        let g = Gradient::new(vec![(0., 0xFF0000), (0.25, 0x00FF00), (1., 0x0000FF)], Kind::Linear(90.)).unwrap();
        assert_eq!(Gradient::from_word(&g.word()), Some(g.clone()));
        let r = Gradient { kind: Kind::Round(0.25, 0.5), ..g.clone() };
        assert_eq!(Gradient::from_word(&r.word()), Some(r.clone()));
        assert_eq!(Gradient::new(vec![(0., 0xFF0000), (1., 0x0000FF)], Kind::Linear(0.)).unwrap().mean(), 0x800080);
        assert_eq!((g.css(), r.css()), ("linear-gradient(180deg, #FF0000 0%, #00FF00 25%, #0000FF 100%)".into(), "radial-gradient(circle at 25% 50%, #FF0000 0%, #00FF00 25%, #0000FF 100%)".into()));
        // Out of order, they are put in it; what makes no sense is not one.
        assert_eq!(Gradient::from_word("linear 0 0.5:000000 0.2:FFFFFF").unwrap().stops[1].0, 0.5);
        for bad in ["", "linear", "linear 0", "linear 0 0:000000", "linear NaN 0:000000 1:000000", "round 1 0:000000 1:000000", "linear 0 0:000000 1:1000000", "linear 0 x 1:000000", "other 0 0:000000 1:000000"] {
            assert_eq!(Gradient::from_word(bad), None, "{bad}");
        }
        assert_eq!(Gradient::from_word(&format!("linear 0{}", " 0:000000".repeat(9000))), None);
    }
}
