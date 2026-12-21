//! Motion paths: `M 0 0 C ... L ... Z E`, in fractions of the slide from where the shape is.

/// Most points a path is flattened into.
const MAX_POINTS: usize = 20_000;
/// Segments of a curve.
const CURVE: usize = 16;

/// A path as a line of points, with the length walked at each one.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Path {
    pub points: Vec<(f32, f32)>,
    walked: Vec<f32>,
}

/// Commands and numbers of a path.
fn tokens(d: &str) -> impl Iterator<Item = Result<char, f32>> + '_ {
    let b = d.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < b.len() {
            let c = b[i];
            if c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+') {
                let s = i;
                i += 1;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || matches!(b[i], b'e' | b'E') && b.get(i + 1).is_some_and(|x| x.is_ascii_digit() || matches!(x, b'-' | b'+')) || matches!(b[i], b'-' | b'+') && matches!(b[i - 1], b'e' | b'E')) {
                    i += 1;
                }
                if let Ok(v) = d[s..i].parse::<f32>() {
                    return Some(Err(if v.is_finite() { v.clamp(-100., 100.) } else { 0. }));
                }
                continue;
            }
            i += 1;
            if c.is_ascii_alphabetic() {
                return Some(Ok(c as char));
            }
        }
        None
    })
}

impl Path {
    pub fn from_points(points: Vec<(f32, f32)>) -> Path {
        let mut walked = Vec::with_capacity(points.len());
        let mut l = 0.;
        for (k, p) in points.iter().enumerate() {
            if k > 0 {
                l += (p.0 - points[k - 1].0).hypot(p.1 - points[k - 1].1);
            }
            walked.push(l);
        }
        Path { points, walked }
    }
    /// `None` if there is no path in it.
    pub fn parse(d: &str) -> Option<Path> {
        let mut v: Vec<(f32, f32)> = vec![];
        let mut cmd = 'M';
        let mut num: Vec<f32> = vec![];
        let mut start = (0., 0.);
        for t in tokens(d) {
            if v.len() > MAX_POINTS {
                break;
            }
            match t {
                Ok(c) => {
                    num.clear();
                    if matches!(c, 'Z' | 'z') && !v.is_empty() {
                        v.push(start);
                    }
                    if matches!(c, 'E' | 'e') {
                        break;
                    }
                    cmd = c;
                }
                Err(n) => {
                    num.push(n);
                    let rel = cmd.is_ascii_lowercase();
                    let last = v.last().copied().unwrap_or((0., 0.));
                    let at = |k: usize, num: &[f32]| if rel { (last.0 + num[k], last.1 + num[k + 1]) } else { (num[k], num[k + 1]) };
                    match (cmd.to_ascii_uppercase(), num.len()) {
                        ('M', 2) => {
                            start = at(0, &num);
                            v.push(start);
                            num.clear();
                            // More pairs after a move are lines.
                            cmd = if rel { 'l' } else { 'L' };
                        }
                        ('L', 2) => {
                            v.push(at(0, &num));
                            num.clear();
                        }
                        ('C', 6) => {
                            let (a, b, c) = (at(0, &num), at(2, &num), at(4, &num));
                            for k in 1..=CURVE {
                                let t = k as f32 / CURVE as f32;
                                let u = 1. - t;
                                let f = |p: f32, q: f32, r: f32, s: f32| u * u * u * p + 3. * u * u * t * q + 3. * u * t * t * r + t * t * t * s;
                                v.push((f(last.0, a.0, b.0, c.0), f(last.1, a.1, b.1, c.1)));
                            }
                            num.clear();
                        }
                        (_, 0..=5) => {}
                        _ => num.clear(),
                    }
                }
            }
        }
        (v.len() > 1).then(|| Path::from_points(v))
    }
    /// Where it is after `k` (0 to 1) of its length.
    pub fn at(&self, k: f32) -> (f32, f32) {
        let (Some(last), Some(total)) = (self.points.last(), self.walked.last()) else { return (0., 0.) };
        if k >= 1. || *total <= 0. {
            return *last;
        }
        let d = k.max(0.) * total;
        let i = self.walked.partition_point(|w| *w <= d).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let l = self.walked[i] - self.walked[i - 1];
        let f = if l > 0. { (d - self.walked[i - 1]) / l } else { 1. };
        (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
    }
}

/// The end of a path which is one straight line from where the shape is, in thousandths.
pub fn straight(d: &str) -> Option<(i16, i16)> {
    let t: Vec<Result<char, f32>> = tokens(d).take(12).collect();
    let (mut n, mut c) = (vec![], String::new());
    for x in t {
        match x {
            Ok(k) => c.push(k),
            Err(v) => n.push(v),
        }
    }
    let ok = matches!(c.as_str(), "ML" | "MLE" | "M" | "ME") && n.len() == 4 && n[0] == 0. && n[1] == 0.;
    let r = |v: f32| (v * 1000.).round().clamp(-30000., 30000.) as i16;
    ok.then(|| (r(n[2]), r(n[3])))
}

/// The path of a line drawn by hand through points of the slide (in fractions of it), from its
/// first point. It starts where the shape is: only the form of what was drawn counts.
pub fn drawn(points: &[(f32, f32)]) -> Option<String> {
    let mut s = String::from("M 0 0");
    let mut n = 0;
    let first = *points.first()?;
    for p in points.iter().skip(1).take(2000).filter(|p| p.0.is_finite() && p.1.is_finite()) {
        s += &format!(" L {} {}", short(p.0 - first.0), short(p.1 - first.1));
        n += 1;
    }
    (n > 0).then(|| s + " E")
}
/// At most five decimals.
pub fn short(v: f32) -> String {
    let s = format!("{v:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.into() }
}
