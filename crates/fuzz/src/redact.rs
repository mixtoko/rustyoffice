//! Pages made at random with some areas to redact, twice: with the same around them and something
//! else under them. Both have to give the same file, and nothing of it may be under the areas.
use crate::rng::Rng;
use layout::{Page, PageLink};
use pdf::redact::{redact, Area};
use render::figure::Stroke;
use render::{Command, Dash, Figure, Fonts, Paint};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const W: f32 = 400.;
const H: f32 = 300.;

/// Numbers from the input, and then from a generator that starts from it.
struct Dice<'a>(&'a [u8], Rng);
impl Dice<'_> {
    fn below(&mut self, n: usize) -> usize {
        match self.0.split_first() {
            Some((b, rest)) if n <= 256 => {
                self.0 = rest;
                *b as usize % n.max(1)
            }
            _ => self.1.below(n),
        }
    }
    /// To quarters of a point.
    fn at(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.below(((hi - lo) * 4.).max(1.) as usize) as f32 / 4.
    }
    fn point(&mut self, r: Area) -> (f32, f32) {
        (self.at(r[0], r[2]), self.at(r[1], r[3]))
    }
    fn color(&mut self) -> u32 {
        (self.below(256) << 16 | self.below(256) << 8 | self.below(256)) as u32
    }
}
const WORDS: [&str; 8] = ["Informe", "Zoraida", "ñandú,", "12.345,67 €", "fi ffl", "שלום", "a", "W@j"];

/// Something drawn all inside a box.
fn thing(d: &mut Dice, r: Area, f: &mut Fonts) -> Vec<Command> {
    let (a, b, c) = (d.point(r), d.point(r), d.point(r));
    let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
    let (color, alpha) = (d.color(), d.below(5) as f32 / 4.);
    let stroke = (d.below(3) == 0).then(|| Stroke { thickness: 0.5, color, alpha: 1., dash: [Dash::Solid, Dash::Points, Dash::Dashed][d.below(3)], cap: Default::default(), join: Default::default() });
    let figure = |fill, stroke, contours| Command::Figure(Box::new(Figure { contours, fill, stroke }));
    let outline = vec![(vec![a, b, c], true), (vec![a, c, (x, y)], d.below(2) == 0)];
    match d.below(10) {
        0 => vec![Command::Rect { x, y, w, h, color }],
        1 => vec![Command::Overlay { x, y, w, h, color, alpha }],
        2 => vec![Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 0.5, color, dash: Dash::Solid }],
        3 => vec![Command::Polygon { points: vec![a, b, c], color }],
        4 => vec![figure(Some(Paint::Solid(color, alpha)), stroke, outline)],
        5 => vec![figure(Some(Paint::Linear { a, b, stops: vec![(0., color, alpha), (0.5, d.color(), 1.), (1., 0, 1.)] }), stroke, outline)],
        6 if color & 1 == 1 => vec![figure(Some(Paint::Rectangular { m: [w, 0., 0., h, x, y], focus: [0.3, 0.2, 0.6, 1.], stops: vec![(0., color, 1.), (1., 0, alpha)] }), stroke, outline)],
        6 if color & 2 == 2 => vec![figure(Some(Paint::Oval { m: [w, h / 2., -h / 3., w / 4., x, y], stops: vec![(0., color, 1.), (1., 0, alpha)] }), stroke, outline)],
        6 => vec![figure(Some(Paint::Radial { center: a, radio: w, stops: vec![(0., color, 1.), (1., 0, alpha)] }), stroke, outline)],
        7 => vec![Command::Clip { x, y, w, h }, Command::Rect { x, y, w, h, color }, Command::EndClip],
        8 => {
            let mut o = vec![];
            image::RgbaImage::from_fn(1 + d.below(12) as u32, 1 + d.below(12) as u32, |_, _| image::Rgba([d.below(256) as u8, 7, 9, d.below(256) as u8])).write_to(&mut std::io::Cursor::new(&mut o), image::ImageFormat::Png).expect("a PNG");
            vec![Command::Image { x, y, w, h, data: Arc::new(o), clip: [0.; 4] }]
        }
        _ => {
            // Only if it fits: what comes out of the area is seen.
            let size = 4. + d.below(8) as f32;
            let face = f.find("Carlito", false, false);
            let shape = f.shape_text(&face, WORDS[d.below(WORDS.len())]);
            let rotation = [0., 0., 90., 180.][d.below(4)];
            let long = (shape.width + 0.4) * size;
            let (cx, cy) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2.);
            let (hw, hh) = if rotation == 90. { (size, long / 2.) } else { (long / 2., size) };
            if hw > (r[2] - r[0]) / 2. || hh > (r[3] - r[1]) / 2. {
                return vec![];
            }
            let half = shape.width * size / 2.;
            let (x, y) = match rotation as i32 {
                0 => (cx - half, cy + size * 0.3),
                90 => (cx + size * 0.3, cy + half),
                _ => (cx + half, cy - size * 0.3),
            };
            vec![Command::Text { x, y, size, color, shape, rotation }]
        }
    }
}
/// A picture of the page with some pixels of its own under the areas.
fn photo(d: &mut Dice, areas: &[Area], hidden: &mut Rng) -> Command {
    let (x, y) = (d.at(0., 200.), d.at(0., 150.));
    let (iw, ih) = (20 + d.below(60) as u32, 20 + d.below(60) as u32);
    // Two points for each pixel.
    let base = d.color();
    let im = image::RgbaImage::from_fn(iw, ih, |i, j| {
        let r = [x + i as f32 * 2., y + j as f32 * 2., x + i as f32 * 2. + 2., y + j as f32 * 2. + 2.];
        if areas.iter().any(|a| r[0] < a[2] && r[2] > a[0] && r[1] < a[3] && r[3] > a[1]) {
            let v = hidden.next();
            return image::Rgba([v as u8, (v >> 8) as u8, (v >> 16) as u8, (v >> 24) as u8]);
        }
        let c = base ^ (i * 3 + j * 1280);
        image::Rgba([(c >> 16) as u8, (c >> 8) as u8, c as u8, 255])
    });
    let mut o = vec![];
    if d.below(2) == 0 {
        image::DynamicImage::from(im).into_rgb8().write_to(&mut std::io::Cursor::new(&mut o), image::ImageFormat::Jpeg).expect("a JPEG");
    } else {
        im.write_to(&mut std::io::Cursor::new(&mut o), image::ImageFormat::Png).expect("a PNG");
    }
    Command::Image { x, y, w: iw as f32 * 2., h: ih as f32 * 2., data: Arc::new(o), clip: [0.; 4] }
}

/// A justified line, a word for each text: the same words, with the spaces and the letters as far
/// apart as the word that is covered at its end asks. In any turn, and underlined or not.
fn justified(d: &mut Dice, hidden: &mut Rng, fonts: &mut Fonts) -> (Vec<Command>, Area) {
    let words: Vec<&str> = (0..2 + d.below(6)).map(|_| WORDS[d.below(WORDS.len())]).collect();
    let (rotation, under, own_space, size) = ([0f32, 0., 90., 180., 270., 30.][d.below(6)], d.below(2) == 0, d.below(2) == 0, 6. + d.below(6) as f32);
    let (space, apart) = (hidden.below(300) as f32 / 100., (hidden.below(40) as f32 - 20.) / 100. / size);
    let f = fonts.find("Carlito", false, false);
    let ((sin, cos), start) = match rotation as i32 {
        0 => ((0., 1.), (10., 60.)),
        90 => ((1., 0.), (60., 290.)),
        180 => ((0., -1.), (390., 60.)),
        270 => ((-1., 0.), (60., 10.)),
        _ => (rotation.to_radians().sin_cos(), (20., 290.)),
    };
    // With any space, what is seen ends before the area.
    let (limit, last) = if rotation == 30. { (240., 300.) } else { (270., 275.) };
    let mut most = 0.;
    let words: Vec<&str> = words.into_iter().take_while(|w| {
        let shape = fonts.shape_text(&f, w);
        most += shape.width * size + 0.2 * shape.glyphs.len() as f32 + 0.25 * size + 3.;
        most < limit
    }).collect();
    let mut o = vec![];
    let mut u = 0.;
    let at = |u: f32, down: f32| (start.0 + u * cos + down * sin, start.1 - u * sin + down * cos);
    let mut put = |u: &mut f32, w: &str| {
        let shape = layout::letter_space(&fonts.shape_text(&f, w), apart);
        let (from, end) = (*u, *u + shape.width * size);
        let (x, y) = at(from, 0.);
        // That of a word read from the right would be on its left.
        let text = if own_space && w != "שלום" { layout::letter_space(&fonts.shape_text(&f, &format!("{w} ")), apart) } else { shape };
        o.push(Command::Text { x, y, size, color: 7, shape: text, rotation });
        *u = end + 0.25 * size + space;
        if under {
            let line = |a: f32, b: f32| {
                let (a, b) = (at(a, 1.), at(b, 1.));
                Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 0.5, color: 7, dash: Dash::Solid }
            };
            o.extend([line(from, end), line(end, *u)]);
        }
    };
    for w in words {
        put(&mut u, w);
    }
    // Further than the line gets with any space.
    u = last;
    put(&mut u, ["ill", "Zoraida", "W@j ñ"][hidden.below(3)]);
    let high = if rotation == 30. { 12. } else { 30. };
    let corners = [at(last - 1., -high), at(last - 1., high), at(last + 60., -high), at(last + 60., high)];
    let area = corners.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    (o, area)
}

pub fn run(b: &[u8], fonts: &mut Fonts) -> bool {
    let seed = b.iter().fold(b.len() as u64, |s, b| s.wrapping_mul(31).wrapping_add(*b as u64));
    let mut d = Dice(b, Rng::new(seed));
    let areas: Vec<Area> = (0..1 + d.below(3)).map(|_| {
        let p = d.point([5., 5., 300., 250.]);
        [p.0, p.1, p.0 + d.at(1., 90.), p.1 + d.at(1., 45.)]
    }).collect();
    let whole = d.below(8) == 0;
    // What is seen, in the same places in both; what is under the areas, between it.
    let page = [0., 0., W, H];
    let n = 1 + d.below(8);
    let seen: Vec<Vec<Command>> = (0..n).map(|_| thing(&mut d, page, fonts)).collect();
    let pictures = d.below(3);
    let rest = d.0.to_vec();
    let mut file = |secret: u64| {
        let mut d = Dice(&rest, Rng::new(seed));
        let mut hidden = Rng::new(secret);
        let mut other = Dice(&[], Rng::new(secret.wrapping_mul(97)));
        let mut p = Page { width: W, height: H, ..Default::default() };
        for _ in 0..pictures {
            p.commands.push(photo(&mut d, &areas, &mut hidden));
        }
        for v in &seen {
            p.commands.extend(v.iter().cloned());
            for a in &areas {
                // Not at the very edge, where a line would be seen at both sides of it.
                let inner = [a[0] + 0.5, a[1] + 0.5, a[2] - 0.5, a[3] - 0.5];
                if inner[2] > inner[0] && inner[3] > inner[1] {
                    for _ in 0..other.below(4) {
                        p.commands.extend(thing(&mut other, inner, fonts));
                    }
                }
            }
        }
        let a = areas[0];
        p.links.push(PageLink { turn: 0., bbox: [a[0], a[1], 5., 5.], target: format!("https://{secret}.example/").into() });
        let (line, end) = justified(&mut Dice(&rest, Rng::new(seed)), &mut hidden, fonts);
        let q = Page { width: W, height: H, commands: [vec![Command::Rect { x: 0., y: 0., w: W, h: H, color: 0xFF_FFFF }], line].concat(), ..Default::default() };
        let op = pdf::Options { only_seen: true, created: Some(1), ..pdf::Options::with_title("x") };
        let mut v = [p, q];
        let before = pdf::create_with(&v, &op, &AtomicBool::new(false)).expect("not cancelled");
        let o = redact(&mut v, &[areas.clone(), vec![end]], whole, &AtomicBool::new(false)).expect("not cancelled");
        assert!(o.doubtful.is_empty(), "nothing here is hard to cut, and page {:?} was not", o.doubtful);
        (before, pdf::create_with(&v, &op, &AtomicBool::new(false)).expect("not cancelled"))
    };
    let (a, b) = (file(seed ^ 1), file(seed ^ 0xABCD));
    assert!(a.1 == b.1, "the file tells what is under the areas");
    // It only says something if they were not the same to begin with.
    a.0 != b.0
}
