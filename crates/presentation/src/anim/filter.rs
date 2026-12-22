//! Masks of the effects and of the slide transitions (`wipe(left)`, `wheel(4)`, `barn(inVertical)`):
//! which runs of each row of pixels are already there.
use ooxml::light_sort::LightSort as _;
use crate::transition::Direction;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filter {
    /// Nothing to mask: it fades.
    Fade,
    /// From that side.
    Wipe(Direction),
    /// Slides in from that side inside its own box.
    Slide(Direction),
    /// Horizontal slats, or vertical ones.
    Blinds(bool),
    /// Across, or downwards.
    Checker(bool),
    /// Horizontal teeth, or vertical ones.
    Comb(bool),
    /// From the edges inwards, or from the middle outwards.
    Box(bool),
    Circle(bool),
    Diamond(bool),
    Plus(bool),
    /// Horizontal bars, or vertical ones.
    Bars(bool),
    /// Split by a horizontal line (or a vertical one); from the edges inwards or outwards.
    Barn { horizontal: bool, inwards: bool },
    /// Diagonal steps towards the right (or left) and down (or up).
    Strips { right: bool, down: bool },
    Wedge,
    Wheel(u8),
    Dissolve,
}

/// Slats of blinds and cells of a checkerboard.
const SLATS: f32 = 6.;
/// Side of the blocks of a dissolve, in pixels.
const BLOCK: usize = 16;

/// The same pseudo-random number for the same place, from 0 to 1.
fn hash(a: usize, b: usize) -> f32 {
    let mut x = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77).wrapping_add(0x1656_67B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65536.
}

impl Filter {
    /// A PowerPoint filter, by its first name (`wipe(up); fade` lists alternatives). What is not
    /// known fades.
    pub fn parse(s: &str) -> Filter {
        let s = s.split(';').next().unwrap_or("").trim();
        let (n, a) = s.split_once('(').map_or((s, ""), |(n, a)| (n.trim(), a.trim_end_matches(')').trim()));
        let inwards = a.starts_with("in");
        match n {
            "wipe" => Filter::Wipe(match a {
                "right" => Direction::Right,
                "up" => Direction::Up,
                "down" => Direction::Down,
                _ => Direction::Left,
            }),
            "slide" => Filter::Slide(match a {
                "fromLeft" => Direction::Left,
                "fromRight" => Direction::Right,
                "fromTop" => Direction::Up,
                _ => Direction::Down,
            }),
            "blinds" => Filter::Blinds(a != "vertical"),
            "checkerboard" => Filter::Checker(a != "down"),
            "box" => Filter::Box(inwards),
            "circle" => Filter::Circle(inwards),
            "diamond" => Filter::Diamond(inwards),
            "plus" => Filter::Plus(inwards),
            "randombar" => Filter::Bars(a != "vertical"),
            "barn" => Filter::Barn { horizontal: a.ends_with("Horizontal"), inwards },
            "strips" => Filter::Strips { right: a.ends_with("Right"), down: a.starts_with("down") },
            "wedge" => Filter::Wedge,
            "wheel" => Filter::Wheel(a.parse::<u8>().unwrap_or(1).clamp(1, 32)),
            "dissolve" => Filter::Dissolve,
            _ => Filter::Fade,
        }
    }

    /// The runs of row `y` (of a box of `w` by `h` pixels) that are in when `k` (0 to 1) has gone
    /// by, from left to right. `out`: what is still there when it goes away instead.
    pub fn runs(self, w: usize, h: usize, y: usize, k: f32, out: bool, v: &mut Vec<(usize, usize)>) {
        v.clear();
        if w == 0 || h == 0 {
            return;
        }
        let k = k.clamp(0., 1.);
        if k <= 0. || k >= 1. {
            if (k >= 1.) != out {
                v.push((0, w));
            }
            return;
        }
        // Inwards is what is outside of the same figure closing.
        let (this, k, flip) = match self {
            Filter::Box(true) => (Filter::Box(false), 1. - k, true),
            Filter::Circle(true) => (Filter::Circle(false), 1. - k, true),
            Filter::Diamond(true) => (Filter::Diamond(false), 1. - k, true),
            Filter::Plus(true) => (Filter::Plus(false), 1. - k, true),
            Filter::Barn { horizontal, inwards: true } => (Filter::Barn { horizontal, inwards: false }, 1. - k, true),
            f => (f, k, false),
        };
        this.visible(w, h, y, k, v);
        if flip != out {
            complement(v, w);
        }
    }

    fn visible(self, w: usize, h: usize, y: usize, k: f32, v: &mut Vec<(usize, usize)>) {
        let (wf, hf) = (w as f32, h as f32);
        let yf = y as f32 + 0.5;
        let (cx, cy) = (wf / 2., hf / 2.);
        let mut add = |a: f32, b: f32| {
            let (a, b) = (a.round().clamp(0., wf) as usize, b.round().clamp(0., wf) as usize);
            if a < b {
                match v.last_mut() {
                    Some(l) if l.1 >= a => l.1 = l.1.max(b),
                    _ => v.push((a, b)),
                }
            }
        };
        match self {
            Filter::Fade | Filter::Slide(_) => add(0., wf),
            Filter::Wipe(Direction::Left) => add(0., wf * k),
            Filter::Wipe(Direction::Right) => add(wf * (1. - k), wf),
            Filter::Wipe(Direction::Up) => {
                if yf < hf * k {
                    add(0., wf);
                }
            }
            Filter::Wipe(Direction::Down) => {
                if yf >= hf * (1. - k) {
                    add(0., wf);
                }
            }
            Filter::Blinds(true) => {
                if (yf / hf * SLATS).fract() < k {
                    add(0., wf);
                }
            }
            Filter::Blinds(false) => {
                let s = wf / SLATS;
                (0..SLATS as usize).for_each(|i| add(i as f32 * s, (i as f32 + k) * s));
            }
            Filter::Checker(true) => {
                // Every other row starts half a period later.
                let odd = (yf / hf * SLATS * 2.) as usize % 2;
                let s = wf / SLATS;
                (0..=SLATS as usize).for_each(|i| {
                    let a = i as f32 - odd as f32 / 2.;
                    add(a * s, (a + k) * s);
                });
            }
            Filter::Checker(false) => {
                let s = wf / (SLATS * 2.);
                for i in 0..SLATS as usize * 2 {
                    if (yf / hf * SLATS + (i % 2) as f32 / 2.).fract() < k {
                        add(i as f32 * s, (i + 1) as f32 * s);
                    }
                }
            }
            Filter::Comb(true) => {
                if (yf / hf * SLATS * 2.) as usize % 2 == 0 {
                    add(0., wf * k);
                } else {
                    add(wf * (1. - k), wf);
                }
            }
            Filter::Comb(false) => {
                let s = wf / (SLATS * 2.);
                for i in 0..SLATS as usize * 2 {
                    if if i % 2 == 0 { yf < hf * k } else { yf >= hf * (1. - k) } {
                        add(i as f32 * s, (i + 1) as f32 * s);
                    }
                }
            }
            Filter::Box(_) => {
                if (yf - cy).abs() < cy * k {
                    add(cx * (1. - k), cx * (1. + k));
                }
            }
            Filter::Circle(_) => {
                // An ellipse that reaches the corners at the end.
                let r = k * std::f32::consts::SQRT_2;
                let d = (yf - cy) / cy;
                if d.abs() < r {
                    let s = (r * r - d * d).sqrt() * cx;
                    add(cx - s, cx + s);
                }
            }
            Filter::Diamond(_) => {
                let s = (2. * k - ((yf - cy) / cy).abs()) * cx;
                if s > 0. {
                    add(cx - s, cx + s);
                }
            }
            Filter::Plus(_) => {
                if (yf - cy).abs() < cy * k {
                    add(0., wf);
                } else {
                    add(cx * (1. - k), cx * (1. + k));
                }
            }
            Filter::Bars(true) => {
                if hash(y / (h / 160).max(1), 7) < k {
                    add(0., wf);
                }
            }
            Filter::Bars(false) => {
                let s = (w / 160).max(1);
                for i in 0..w.div_ceil(s) {
                    if hash(i, 7) < k {
                        add((i * s) as f32, ((i + 1) * s) as f32);
                    }
                }
            }
            Filter::Barn { horizontal: true, .. } => {
                if (yf - cy).abs() < cy * k {
                    add(0., wf);
                }
            }
            Filter::Barn { .. } => add(cx * (1. - k), cx * (1. + k)),
            Filter::Strips { right, down } => {
                // Steps as wide as one part of the sixteen the longest side has.
                let s = (wf.max(hf) / 16.).max(1.);
                let row = ((if down { yf } else { hf - yf }) / s).floor();
                let n = (wf / s).ceil() + (hf / s).ceil();
                let x = ((k * n).floor() - row) * s;
                if x > 0. {
                    if right {
                        add(0., x);
                    } else {
                        add(wf - x, wf);
                    }
                }
            }
            Filter::Wedge => sectors(&[(-180. * k, 180. * k)], cx, yf - cy, wf, &mut add),
            Filter::Wheel(n) => {
                let a = 360. / n as f32;
                let s: Vec<(f32, f32)> = (0..n).map(|i| (i as f32 * a, (i as f32 + k) * a)).collect();
                sectors(&s, cx, yf - cy, wf, &mut add);
            }
            Filter::Dissolve => {
                for i in 0..w.div_ceil(BLOCK) {
                    if hash(i, y / BLOCK) < k {
                        add((i * BLOCK) as f32, ((i + 1) * BLOCK) as f32);
                    }
                }
            }
        }
    }
}

/// The runs of a row at `dy` from the centre that fall in some sectors (in degrees, clockwise from
/// the top).
fn sectors(s: &[(f32, f32)], cx: f32, dy: f32, w: f32, add: &mut dyn FnMut(f32, f32)) {
    let mut r: Vec<(f32, f32)> = vec![];
    let h = dy.abs().max(1e-3);
    // The row goes from -90 to 90 degrees above the centre, from 270 to 90 below it.
    let x_of = |d: f32| if d <= -89.99 { 0. } else if d >= 89.99 { w } else { cx + d.to_radians().tan() * h };
    for (a, b) in s {
        for turn in [-360., 0., 360.] {
            let mid = if dy < 0. { 0. } else { 180. };
            let (a, b) = ((a + turn - mid).max(-90.), (b + turn - mid).min(90.));
            if a < b {
                r.push(if dy < 0. { (x_of(a), x_of(b)) } else { (x_of(-b), x_of(-a)) });
            }
        }
    }
    r.light_sort_by(|a, b| a.0.total_cmp(&b.0));
    r.into_iter().for_each(|(a, b)| add(a, b));
}

/// What the runs leave out of a row of `w` pixels.
fn complement(v: &mut Vec<(usize, usize)>, w: usize) {
    let mut x = 0;
    let mut o = Vec::with_capacity(v.len() + 1);
    for (a, b) in v.iter() {
        if *a > x {
            o.push((x, *a));
        }
        x = x.max(*b);
    }
    if x < w {
        o.push((x, w));
    }
    *v = o;
}
