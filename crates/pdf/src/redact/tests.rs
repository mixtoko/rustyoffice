//! What is under an area does not reach the file. The main ones make two pages that only differ
//! there, and ask for the same bytes.
use super::*;
use crate::tags_tests::read;
use render::figure::Stroke;
use render::Dash;
use std::io::Cursor;

const A: Area = [100., 100., 200., 130.];

struct Pen(Fonts);
impl Pen {
    fn text(&mut self, x: f32, y: f32, t: &str) -> Command {
        self.turned(x, y, t, 0.)
    }
    fn turned(&mut self, x: f32, y: f32, t: &str, rotation: f32) -> Command {
        let f = self.0.find("Carlito", false, false);
        Command::Text { x, y, size: 12., color: 0x102030, shape: self.0.shape_text(&f, t), rotation }
    }
}
fn pen() -> Pen {
    Pen(Fonts::default())
}
fn page(commands: Vec<Command>) -> Page {
    Page { width: 400., height: 300., commands, ..Default::default() }
}
fn done(commands: Vec<Command>, areas: &[Area], whole: bool) -> (Page, Outcome, Vec<u8>) {
    let mut v = vec![page(commands)];
    let o = redact(&mut v, &[areas.to_vec()], whole, &AtomicBool::new(false)).unwrap();
    let b = file(&v);
    (v.pop().unwrap(), o, b)
}
fn file(v: &[Page]) -> Vec<u8> {
    crate::create_with(v, &crate::Options { only_seen: true, created: Some(1), ..crate::Options::with_title("x") }, &AtomicBool::new(false)).unwrap()
}
/// The same file whatever is under the area, without going as a picture, and also when it does.
fn same(name: &str, a: Vec<Command>, b: Vec<Command>) {
    for whole in [false, true] {
        let (_, o, x) = done(a.clone(), &[A], whole);
        let (_, q, y) = done(b.clone(), &[A], whole);
        assert!(o.doubtful.is_empty() && q.doubtful.is_empty(), "{name}: it was not cut");
        assert!(x == y, "{name} (as a picture: {whole}) tells what was under it:\n{}\n----\n{}", read(&x).1.join("\n"), read(&y).1.join("\n"));
    }
}
fn encoded(im: impl Into<image::DynamicImage>, f: image::ImageFormat) -> Arc<Vec<u8>> {
    let mut o = vec![];
    im.into().write_to(&mut Cursor::new(&mut o), f).unwrap();
    Arc::new(o)
}
fn all_said(b: &[u8]) -> String {
    let (o, s) = read(b);
    o + &s.join("\n")
}

#[test]
fn text_under_it() {
    let mut p = pen();
    let line = p.text(20., 120., "Nombre: ");
    let below = p.text(20., 160., "Otra línea que se queda");
    let with = |v: Vec<Command>| {
        let mut o = vec![line.clone(), below.clone()];
        o.extend(v);
        o
    };
    let nothing = with(vec![]);
    let one = with(vec![p.text(104., 120., "Zoraida")]);
    // Other letters, in pieces, turned, in another order, and white.
    let two = with(vec![p.text(140., 120., "Q@7"), p.text(110., 122., "ñ"), p.turned(130., 125., "Wx", 20.)]);
    same("text", one.clone(), nothing);
    same("text", one, two);
    // In the same text, at the end of its line and as wide or not.
    same("the end of a line", vec![p.text(60., 120., "Nombre  111")], vec![p.text(60., 120., "Nombre  777")]);
    same("the end of a line", vec![p.text(60., 120., "Nombre  iii")], vec![p.text(60., 120., "Nombre  Wñ@")]);
}
#[test]
fn only_where_the_next_word_begins() {
    let mut p = pen();
    let begins = |t: Command| {
        let (page, ..) = done(vec![t], &[A], false);
        page.commands.iter().filter_map(|c| if let Command::Text { x, shape, .. } = c { Some((*x, shape.text.to_string())) } else { None }).collect::<Vec<_>>()
    };
    let a = begins(p.text(55., 120., "Nombre  Zoraida Quintero Paredes y otro"));
    assert!(a.len() == 2 && a[0].1.starts_with("Nombre") && a.iter().all(|t| t.0 == t.0.round()), "{a:?}");
    assert!(!a.iter().any(|t| t.1.contains("raida") || t.1.contains("Quint")), "{a:?}");
}
#[test]
fn pixels_under_it() {
    use image::{ImageFormat::*, Rgba, RgbaImage};
    // 2 pixels per point, at 80, 90: the area is at 40..240, 20..80. 16 more on each side for a photo.
    let picture = |f: image::ImageFormat, hidden: &dyn Fn(u32, u32) -> [u8; 4], more: u32| {
        let im = RgbaImage::from_fn(300, 160, |x, y| {
            if x >= 40 - more && x < 240 + more && y >= 20 - more.min(20) && y < 80 + more { Rgba(hidden(x, y)) } else { Rgba([(x / 2) as u8 + 60, y as u8 + 40, 90, if f == Png && x < 20 { 100 } else { 255 }]) }
        });
        let data = if f == Jpeg { encoded(image::DynamicImage::from(im).into_rgb8(), f) } else { encoded(im, f) };
        Command::Image { x: 80., y: 90., w: 150., h: 80., data, clip: [0.; 4] }
    };
    let flat = |_: u32, _: u32| [250, 250, 250, 255];
    let noise = |x: u32, y: u32| [(x * 7) as u8, (y * 13) as u8, (x * y) as u8, 255];
    let clear = |x: u32, y: u32| [200, x as u8, y as u8, (x + y) as u8];
    same("PNG", vec![picture(Png, &flat, 0)], vec![picture(Png, &noise, 0)]);
    same("its alpha", vec![picture(Png, &flat, 0)], vec![picture(Png, &clear, 0)]);
    same("JPEG", vec![picture(Jpeg, &flat, 0)], vec![picture(Jpeg, &noise, 0)]);
    // The same as the fill of a turned shape.
    let filled = |c: Command| {
        let Command::Image { data, .. } = c else { panic!() };
        let m = [150. * 0.98, 30., -16., 80., 90., 80.];
        let at = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
        Figure { contours: vec![(vec![at(0., 0.), at(1., 0.), at(1., 1.), at(0., 1.)], true)], fill: Some(Paint::Image { data, clip: [0.1, 0., 0., 0.], m, alpha: 0.5, look: Default::default() }), stroke: None }
    };
    let (page, o, _) = done(vec![Command::Figure(Box::new(filled(picture(Png, &noise, 0))))], &[A], false);
    assert!(o.doubtful.is_empty() && !check::leaks(&page_without_boxes(page), &[A]));
}
fn page_without_boxes(mut p: Page) -> Page {
    p.commands.retain(|c| !matches!(c, Command::Rect { color: 0, .. }));
    // What is out of the outlines is white: only the pixels of the pieces count.
    p.commands.retain(|c| !matches!(c, Command::Figure(g) if matches!(g.fill, Some(Paint::Image { .. }))));
    p
}
#[test]
fn a_photo_does_not_spread_it() {
    // Squares of 16 pixels with their colours at half the detail: one that takes a pixel of the
    // area is black, and what is beyond does not change with what was in it.
    let photo = |hidden: [u8; 3]| {
        let im = image::RgbImage::from_fn(256, 256, |x, y| image::Rgb(if (100..150).contains(&x) && (100..150).contains(&y) { hidden } else { [120, (x / 2) as u8, 200] }));
        include_photo(im)
    };
    let c = |d: Arc<Vec<u8>>| vec![Command::Image { x: 0., y: 0., w: 256., h: 256., data: d, clip: [0.; 4] }];
    let (a, b) = (photo([255, 0, 0]), photo([0, 255, 0]));
    assert_ne!(a, b);
    let area = [[100., 100., 150., 150.]];
    assert_eq!(done(c(a), &area, false).2, done(c(b), &area, false).2);
}
/// A JPEG with subsampled colours.
fn include_photo(im: image::RgbImage) -> Arc<Vec<u8>> {
    let mut o = vec![];
    jpeg_420(&im, &mut o);
    Arc::new(o)
}
/// The smallest baseline encoder with colours at half the detail: only the mean of each square of
/// 8 by 8, which is all that is needed to tell whether one square reaches another.
fn jpeg_420(im: &image::RgbImage, o: &mut Vec<u8>) {
    o.extend([0xFF, 0xD8, 0xFF, 0xDB, 0, 67, 0]);
    o.extend([1; 64]);
    let (w, h) = im.dimensions();
    o.extend([0xFF, 0xC0, 0, 17, 8, (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8, 3, 1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0]);
    // DC: twelve sizes of four bits. AC: only the end of the block, of one bit.
    o.extend([0xFF, 0xC4, 0, 31, 0, 0, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    o.extend(0..12);
    o.extend([0xFF, 0xC4, 0, 20, 0x10, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    o.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
    let (mut acc, mut bits) = (0u32, 0);
    let mut put = |o: &mut Vec<u8>, v: u32, n: u32| {
        for i in (0..n).rev() {
            acc = acc << 1 | v >> i & 1;
            bits += 1;
            if bits == 8 {
                o.push(acc as u8);
                if acc as u8 == 0xFF {
                    o.push(0);
                }
                (acc, bits) = (0, 0);
            }
        }
    };
    let mean = |x0: u32, y0: u32, n: u32, f: [f32; 4]| {
        let mut s = 0.;
        for y in y0..y0 + n {
            for x in x0..x0 + n {
                let p = im.get_pixel(x.min(w - 1), y.min(h - 1)).0;
                s += p[0] as f32 * f[0] + p[1] as f32 * f[1] + p[2] as f32 * f[2] + f[3];
            }
        }
        (s / (n * n) as f32 * 8.).round() as i32
    };
    let mut before = [0i32; 3];
    for y in (0..h).step_by(16) {
        for x in (0..w).step_by(16) {
            let l = [0.299, 0.587, 0.114, -128.];
            let v = [(0, mean(x, y, 8, l)), (0, mean(x + 8, y, 8, l)), (0, mean(x, y + 8, 8, l)), (0, mean(x + 8, y + 8, 8, l)), (1, mean(x, y, 16, [-0.1687, -0.3313, 0.5, 0.])), (2, mean(x, y, 16, [0.5, -0.4187, -0.0813, 0.]))];
            for (k, dc) in v {
                let d = dc - before[k];
                before[k] = dc;
                let n = 32 - d.unsigned_abs().leading_zeros();
                put(o, n, 4);
                put(o, if d < 0 { (d + (1 << n) - 1) as u32 } else { d as u32 }, n);
                put(o, 0, 1);
            }
        }
    }
    put(o, 0x7F, 7);
    o.extend([0xFF, 0xD9]);
}
#[test]
fn shapes_under_it() {
    let shape = |points: Vec<(f32, f32)>, fill: Option<Paint>, stroke: Option<Stroke>| Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill, stroke }));
    let line = |c| Some(Stroke { thickness: 2., color: c, alpha: 1., dash: Dash::Dashed, cap: Default::default(), join: Default::default() });
    let solid = |c| Some(Paint::Solid(c, 0.5));
    let fade = |c| Some(Paint::Linear { a: (110., 0.), b: (190., 0.), stops: vec![(0., c, 1.), (1., 0, 0.3)] });
    let round = |c| Some(Paint::Radial { center: (150., 115.), radio: 14., stops: vec![(0., c, 1.), (1., 0, 1.)] });
    let frame = |c, m| Some(Paint::Rectangular { m, focus: [0.4, 0.4, 0.6, 0.6], stops: vec![(0., c, 1.), (1., 0, 1.)] });
    let oval = |c| Some(Paint::Oval { m: [30., 5., -4., 12., 150., 115.], stops: vec![(0., c, 1.), (1., 0, 1.)] });
    let small = || vec![(110., 105.), (190., 110.), (150., 125.)];
    let around = Command::Rect { x: 50., y: 80., w: 300., h: 90., color: 0xDDEEFF };
    let secrets: Vec<(&str, Vec<Command>)> = vec![
        ("strokes", vec![shape(small(), None, line(0xFF0000))]),
        ("fills", vec![shape(small(), solid(0xFF0000), None), Command::Polygon { points: small(), color: 7 }]),
        ("gradients", vec![shape(small(), fade(0x123456), line(5)), shape(small(), round(0x654321), None), shape(small(), oval(0x314253), None), shape(small(), frame(0x415263, [80., 0., 0., 20., 110., 105.]), None)]),
        ("boxes and lines", vec![Command::Rect { x: 120., y: 105., w: 30., h: 20., color: 9 }, Command::Overlay { x: 120., y: 105., w: 30., h: 20., color: 9, alpha: 0.4 }, Command::Line { x0: 110., y0: 110., x1: 180., y1: 125., thickness: 1., color: 8, dash: Dash::Points }]),
        ("a clip", vec![Command::Clip { x: 110., y: 105., w: 50., h: 20. }, Command::Rect { x: 0., y: 105., w: 130., h: 5., color: 3 }, Command::EndClip]),
        // A pattern: many small ones.
        ("a pattern", (0..40).map(|i| shape(vec![(101. + i as f32 * 2., 101.), (102. + i as f32 * 2., 101.), (102. + i as f32 * 2., 129.)], solid(i), None)).collect()),
    ];
    for (name, v) in secrets {
        // The clip also cuts something that is seen: only what is in it has to go.
        let v = if name == "a clip" { vec![v[0].clone(), v[2].clone()] } else { v };
        let mut a = vec![around.clone()];
        a.extend(v);
        same(name, a, vec![around.clone()]);
    }
    // One that comes out of it at both sides: what it does inside does not show.
    let bent = |inner: Vec<(f32, f32)>, c: u32, stops: u32| {
        let mut v = vec![(80., 110.), (100., 110.)];
        v.extend(inner);
        v.extend([(100., 120.), (80., 120.)]);
        let fill = Paint::Linear { a: (80., 0.), b: (200., 0.), stops: vec![(0., 0xAABBCC, 1.), (0.2, 0x102030, 1.), (0.7, stops, 1.), (1., c, 1.)] };
        let to_the_left = Paint::Rectangular { m: [120., 0., 0., 20., 80., 105.], focus: [1., 0., 1., 1.], stops: vec![(0., c, 1.), (0.3, stops, 1.), (0.8, 0x102030, 1.), (1., 0xAABBCC, 1.)] };
        vec![shape(v.clone(), solid(4), None), shape(v.clone(), Some(fill), None), shape(v, Some(to_the_left), None)]
    };
    same("half under it", bent(vec![(150., 115.)], 1, 2), bent(vec![(120., 101.), (199., 129.)], 0xFFFFFF, 0x777777));
}
#[test]
fn a_curve_cut_by_it_stays_out() {
    // A circle that goes under the area, and another whose hidden part is something else.
    let ring = |inner: f32| {
        let v: Vec<(f32, f32)> = (0..90).map(|i| (i as f32 * 4.).to_radians()).map(|t| (150. + 60. * t.cos(), 115. + 60. * t.sin())).collect();
        let v = v.into_iter().map(|p| if p.0 > 101. && p.0 < 199. && p.1 > 101. && p.1 < 129. { (p.0, 115. + (p.1 - 115.) * inner) } else { p }).collect();
        vec![Command::Figure(Box::new(Figure { contours: vec![(v, true)], fill: Some(Paint::Solid(5, 1.)), stroke: Some(Stroke { thickness: 1., color: 9, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() }) }))]
    };
    let area = [130., 40., 180., 70.];
    let (page, _, b) = done(ring(1.), &[area], false);
    assert!(all_said(&b).contains(" c "));
    let mut curves = 0;
    for c in page.commands.iter().filter_map(|c| if let Command::Figure(g) = c { Some(&g.contours) } else { None }).flatten() {
        let mut p = c.0[0];
        crate::curves::trace(&c.0, |q| {
            p = match q {
                crate::curves::Piece::Line(q) => q,
                crate::curves::Piece::Curve(a, b, q) => {
                    curves += 1;
                    for i in 0..=100 {
                        let (t, u) = (i as f32 / 100., 1. - i as f32 / 100.);
                        let k = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
                        let (x, y) = (k[0] * p.0 + k[1] * a.0 + k[2] * b.0 + k[3] * q.0, k[0] * p.1 + k[1] * a.1 + k[2] * b.1 + k[3] * q.1);
                        assert!(!(x > area[0] + 0.4 && x < area[2] - 0.4 && y > area[1] + 0.4 && y < area[3] - 0.4), "{x} {y}");
                    }
                    q
                }
            }
        });
    }
    assert!(curves > 0);
    same("a circle", ring(1.), ring(0.5));
}
#[test]
fn a_clip_does_not_say_where_it_ended() {
    let clip = |x1: f32| vec![Command::Clip { x: 50., y: 105., w: x1 - 50., h: 10. }, Command::Rect { x: 40., y: 100., w: 500., h: 30., color: 1 }, Command::EndClip];
    same("a clip", clip(150.), clip(177.));
}
#[test]
fn nothing_but_what_is_drawn() {
    let mut p = pen();
    let mut v = page(vec![p.text(104., 120., "Zoraida"), p.text(20., 60., "Pregunta a Zoraida"), p.text(500., 60., "Fuera de la página")]);
    v.label = "Zoraida".into();
    v.links = vec![
        layout::PageLink { turn: 0., bbox: [20., 50., 40., 10.], target: "https://a.es/zoraida".into(), ..link() },
        layout::PageLink { turn: 0., bbox: [110., 105., 40., 10.], target: "https://secreto.es/".into(), ..link() },
        layout::PageLink { turn: 0., bbox: [20., 250., 40., 10.], target: "https://bien.es/".into(), ..link() },
    ];
    let mut v = vec![v, page(vec![p.text(20., 60., "También Zoráida, aquí")])];
    let o = redact(&mut v, &[vec![A]], false, &AtomicBool::new(false)).unwrap();
    assert_eq!((o.covered, o.still, o.doubtful.len()), (1, 2, 0));
    let s = all_said(&file(&v));
    assert!(s.contains("bien.es") && !s.contains("secreto") && !s.contains("a.es/z"), "{s}");
    assert!(!s.contains("Fuera") && !s.contains("FontFile"));
    assert!(o.secrets.touch("Informe de Zoraida.pdf"));
}
fn link() -> layout::PageLink {
    layout::PageLink { turn: 0., bbox: [0.; 4], target: "".into() }
}
#[test]
fn a_font_does_not_tell_its_letters() {
    // `q` and `j` are only under the area: no glyph of theirs, nor its width, is in the file.
    let mut p = pen();
    let (_, _, b) = done(vec![p.text(20., 120., "Nombre"), p.text(110., 120., "qj")], &[A], false);
    let (o, s) = read(&b);
    assert!(o.contains("/Type3") && !o.contains("TrueType") && !o.contains("Carlito"));
    let map = s.iter().find(|s| s.contains("beginbfchar")).unwrap();
    assert!(!map.contains("<0071>") && !map.contains("<006A>") && map.contains("<006D>"));
    assert_eq!(o.matches("/g5 ").count(), 1);
    assert!(!o.contains("/g6"));
}
#[test]
fn turned_and_in_pieces() {
    let mut p = pen();
    // Straight up through the area, and slanted.
    let v = vec![p.turned(150., 180., "Arriba Zoraida Quintero abajo", 90.), p.turned(60., 150., "de lado Zoraida", 25.)];
    let (page, o, b) = done(v, &[A], false);
    assert!(o.doubtful.is_empty() && !check::leaks(&page_without_boxes(page), &[A]));
    assert!(all_said(&b).contains("BT"));
    // One letter at a time.
    let mut v = vec![];
    for (i, c) in "Zoraida".chars().enumerate() {
        v.push(p.text(50. + i as f32 * 9., 60., &c.to_string()));
    }
    let hits = find(&v, "zoraida");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].len(), 1);
    let (page, ..) = done(v, &hits[0], false);
    assert!(!page.commands.iter().any(|c| matches!(c, Command::Text { .. })));
}
#[test]
fn finds_what_is_written() {
    let mut p = pen();
    let v = vec![
        p.text(20., 40., "Informe de Zoraida"),
        p.text(20., 60., "Quintero, y de la zoraida quin-"),
        p.text(20., 80., "tero de la otra línea"),
        p.turned(200., 200., "ZORÁIDA QUINTERO", 90.),
        p.turned(250., 250., "Zoraida Quintero", 30.),
        p.text(300., 40., "Nada"),
    ];
    let hits = find(&v, "Zoraida Quintero");
    // In two lines, upright, and at an angle, letter by letter.
    assert_eq!(hits.len(), 4, "{hits:?}");
    assert_eq!(hits[0].len(), 2);
    assert_eq!(find(&v, "zoraida").len(), 4);
    let areas: Vec<Area> = hits.into_iter().flatten().collect();
    let (page, o, _) = done(v, &areas, false);
    assert!(o.doubtful.is_empty());
    let left: String = page.commands.iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(&*shape.text) } else { None }).collect();
    assert!(left.contains("Informe de") && left.contains("Nada") && !left.to_lowercase().contains("quin"), "{left}");
    assert!(find(&[], "x").is_empty() && find(&[p.text(0., 0., "hola")], " ").is_empty());
}
#[test]
fn a_mark_does_not_measure_the_word() {
    let mut p = pen();
    let v = [p.text(20., 40., "Informe de Zoraida ayer")];
    let m = find(&v, "Zoraida")[0][0];
    let (page, ..) = done(v.to_vec(), &[m], false);
    let left: Vec<String> = page.commands.iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).collect();
    // Its neighbours are still there, whole.
    assert_eq!(left.concat().replace(' ', ""), "Informedeayer", "{left:?}");
    let alone = find(&[p.text(20., 40., "Zoraida")], "Zoraida")[0][0];
    let k = (alone[2] - alone[0]) / 6.;
    assert!((k - k.round()).abs() < 0.02, "{alone:?}");
}
#[test]
fn what_cannot_be_cut_goes_as_a_picture() {
    let mut p = pen();
    let odd = Command::Line { x0: f32::NAN, y0: 0., x1: 1e30, y1: 100., thickness: 1., color: 0, dash: Dash::Solid };
    let v = vec![p.text(104., 120., "Zoraida"), p.text(20., 60., "Se queda"), odd, Command::Rect { x: 90., y: 90., w: 200., h: 90., color: 0xFF0000 }];
    let (page, o, b) = done(v, &[A], false);
    assert_eq!(o.doubtful, [0]);
    let [Command::Image { data, .. }] = &page.commands[..] else { panic!() };
    let im = render::image_read::decode(data).unwrap().into_rgb8();
    let k = im.width() as f32 / 400.;
    assert_eq!(im.get_pixel((150. * k) as u32, (115. * k) as u32).0, [0; 3]);
    assert_eq!(im.get_pixel((250. * k) as u32, (115. * k) as u32).0, [255, 0, 0]);
    assert!(!all_said(&b).contains("BT"));
    // An area that is not a number is the whole page.
    let (page, ..) = done(vec![p.text(104., 120., "Zoraida")], &[[f32::NAN, 0., 1., 1.]], false);
    assert!(matches!(page.commands[..], [Command::Rect { color: 0, w: 400., h: 300., .. }]));
}
#[test]
fn the_check_sees_what_was_left() {
    // Everything that a cut could forget, looked at as if nobody had cut it.
    let mut p = pen();
    let png = encoded(image::RgbImage::from_pixel(9, 9, image::Rgb([255; 3])), image::ImageFormat::Png);
    let m = [200., 0., 0., 100., 50., 80.];
    let big = vec![(50., 80.), (250., 80.), (250., 180.), (50., 180.)];
    let fig = |fill, stroke| Command::Figure(Box::new(Figure { contours: vec![(big.clone(), true)], fill, stroke }));
    let v = vec![
        p.text(104., 120., "Zoraida"),
        p.turned(150., 180., "Arriba Zoraida", 90.),
        Command::Rect { x: 0., y: 0., w: 400., h: 300., color: 1 },
        Command::Line { x0: 0., y0: 99., x1: 400., y1: 99., thickness: 4., color: 1, dash: Dash::Solid },
        Command::Polygon { points: big.clone(), color: 1 },
        Command::Image { x: 0., y: 0., w: 400., h: 300., data: png.clone(), clip: [0.; 4] },
        fig(Some(Paint::Solid(1, 1.)), None),
        fig(Some(Paint::Image { data: png, clip: [0.; 4], m, alpha: 1., look: Default::default() }), None),
    ];
    for c in v {
        let what = format!("{c:?}").chars().take(60).collect::<String>();
        assert!(check::leaks(&page(vec![c.clone()]), &[A]), "{what}");
        let mut q = page(vec![]);
        assert!(clean(&mut q, vec![c], &[A], &mut Ink::default(), &mut None, &AtomicBool::new(false)).is_ok() && !check::leaks(&q, &[A]), "{what}, once clean");
    }
    assert!(!check::leaks(&page(vec![fig(None, None), p.text(20., 60., "Lejos")]), &[A]));
}
/// Each copy of a repeated picture is cut as if it were alone; so many that they do not fit are one.
#[test]
fn a_repeated_picture_under_it() {
    let png = encoded(image::RgbImage::from_pixel(40, 40, image::Rgb([200, 10, 10])), image::ImageFormat::Png);
    let tiled = |points: usize| {
        let t = render::tiles::Tiled { data: png.clone(), clip: [0.; 4], m: [20., 0., 0., 20., 60., 80.], count: [10, 6], flips: [Some(true), None], alpha: 1., look: Default::default() };
        let mut c = vec![(60., 80.), (260., 80.), (260., 200.), (60., 200.)];
        c.resize(points, (60., 200.));
        Command::Figure(Box::new(Figure { contours: vec![(c, true)], fill: Some(Paint::Tiled(Box::new(t))), stroke: None }))
    };
    assert!(check::leaks(&page(vec![tiled(4)]), &[A]));
    for (points, copies) in [(4, 60), (100_000, 1)] {
        let (p, o, _) = done(vec![tiled(points)], &[A], false);
        assert!(o.doubtful.is_empty(), "{points}");
        let (mut places, mut kept) = (std::collections::HashSet::new(), 0);
        for c in &p.commands {
            let Command::Figure(g) = c else { continue };
            let (data, m) = match &g.fill {
                Some(Paint::Image { data, clip: [0., 0., 0., 0.], m, .. }) => (data, m),
                Some(Paint::Solid(0, _)) | None => continue,
                f => panic!("{f:?}"),
            };
            places.insert(m.map(f32::to_bits));
            let im = render::image_read::decode(data).unwrap().into_rgb8();
            for (x, y, q) in im.enumerate_pixels() {
                let (u, v) = ((x as f32 + 0.5) / im.width() as f32, (y as f32 + 0.5) / im.height() as f32);
                let (x, y) = (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
                let under = x > A[0] && x < A[2] && y > A[1] && y < A[3];
                assert!(!under || q.0 == [0; 3], "{points}: {q:?} at {x}, {y}");
                kept += usize::from(q.0 == [200, 10, 10]);
            }
        }
        // A copy that is whole under the area stays in its place, all black.
        assert_eq!(places.len(), copies, "{points}");
        assert!(kept > 500, "{points}: {kept}");
    }
}
#[test]
fn the_same_picture_twice() {
    let png = encoded(image::RgbImage::from_pixel(40, 40, image::Rgb([200, 10, 10])), image::ImageFormat::Png);
    let at = |x: f32| Command::Image { x, y: 100., w: 40., h: 40., data: png.clone(), clip: [0.; 4] };
    let (page, o, _) = done(vec![at(90.), at(300.)], &[A], false);
    let v: Vec<_> = page.commands.iter().filter_map(|c| if let Command::Image { data, .. } = c { Some(data.clone()) } else { None }).collect();
    assert_eq!((v.len(), o.pictures), (2, 2));
    assert!(!Arc::ptr_eq(&v[0], &v[1]) && !Arc::ptr_eq(&v[0], &png));
    let red = |d: &[u8]| render::image_read::decode(d).unwrap().into_rgb8().pixels().filter(|p| p[0] == 200).count();
    assert!(red(&v[0]) < 700 && red(&v[1]) == 1600);
}
/// What two programs that are not ours get out of the file. Skipped where they are not installed.
#[test]
fn other_programs_find_nothing_either() {
    let run = |tool: &str, args: &[&std::ffi::OsStr]| std::process::Command::new(tool).args(args).output().ok();
    if run("pdftotext", &["-v".as_ref()]).is_none() || run("pdfimages", &["-v".as_ref()]).is_none() {
        return;
    }
    let t = testdir::TempDir::new("redact-poppler");
    let mut p = pen();
    let png = encoded(image::RgbImage::from_fn(100, 30, |x, _| image::Rgb(if x < 50 { [200, 10, 10] } else { [10, 200, 10] })), image::ImageFormat::Png);
    let mut v = page(vec![
        p.text(20., 60., "Se queda"),
        p.text(104., 112., "Zoraida"),
        p.turned(130., 128., "Quintero", 20.),
        // The green half is under the area, and the red one is not.
        Command::Image { x: 50., y: 100., w: 100., h: 30., data: png, clip: [0.; 4] },
    ]);
    v.comments = vec![layout::PageLink { target: "Zoraida".into(), ..link() }];
    for whole in [false, true] {
        let mut pages = vec![v.clone()];
        redact(&mut pages, &[vec![A]], whole, &AtomicBool::new(false)).unwrap();
        let f = t.join("a.pdf");
        std::fs::write(&f, file(&pages)).unwrap();
        let said = String::from_utf8_lossy(&run("pdftotext", &[f.as_os_str(), "-".as_ref()]).unwrap().stdout).into_owned();
        assert_eq!(said.contains("Se queda"), !whole, "{said}");
        assert!(!said.contains("Zor") && !said.contains("Quin") && !said.contains("tero"), "{said}");
        let to = t.join(if whole { "whole" } else { "cut" });
        assert!(run("pdfimages", &["-png".as_ref(), f.as_os_str(), to.as_os_str()]).unwrap().status.success());
        let mut seen = 0;
        for e in std::fs::read_dir(t.path()).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "png")) {
            let im = render::image_read::decode(&std::fs::read(e.path()).unwrap()).unwrap().into_rgb8();
            assert!(!im.pixels().any(|p| p[1] > 150 && p[0] < 100), "green in {:?}", e.path());
            seen += 1;
        }
        assert!(seen > 0);
    }
}
/// Words from one margin to the other: the spaces are as wide as the width of all of them asks.
/// `how`: one text for each word, for each word with its space, or all in one with its letters
/// set apart; `underlined`, each with its line.
fn justified(p: &mut Pen, y: f32, words: &[&str], how: usize, underlined: bool) -> Vec<Command> {
    let (left, right) = (20., 380.);
    let end = |c: &Command| if let Command::Text { shape, size, .. } = c { shape.width * size } else { 0. };
    let mut o = vec![];
    if how == 2 {
        let Command::Text { x, y, size, color, shape, rotation } = p.text(left, y, &words.join(" ")) else { unreachable!() };
        let e = ((right - left) / size - shape.width) / shape.glyphs.len() as f32;
        o.push(Command::Text { x, y, size, color, rotation, shape: layout::letter_space(&shape, e) });
    } else {
        let v: Vec<Command> = words.iter().map(|w| p.text(0., y, w)).collect();
        let space = (right - left - v.iter().map(end).sum::<f32>()) / (words.len() - 1) as f32;
        let mut at = left;
        for (w, c) in words.iter().zip(v) {
            o.push(p.text(at, y, &if how == 1 { format!("{w} ") } else { w.to_string() }));
            if underlined {
                o.push(Command::Line { x0: at, y0: y + 2., x1: at + end(&c), y1: y + 2., thickness: 0.7, color: 0, dash: Dash::Solid });
                o.push(Command::Line { x0: at + end(&c), y0: y + 2., x1: at + end(&c) + space, y1: y + 2., thickness: 0.7, color: 0, dash: Dash::Solid });
            }
            at += end(&c) + space;
        }
    }
    o
}
#[test]
fn a_justified_line_does_not_measure_the_word() {
    let mut p = pen();
    // At the end of the line there is no gap to measure; in the middle, both are round the same point.
    for (how, underlined) in [(0, false), (1, false), (2, false), (0, true)] {
        for (a, b) in [("Marina", "Marisa"), ("Marina", "Marine"), ("Marina", "Marino")] {
            let widest = [a, b].map(|w| if let Command::Text { shape, .. } = p.text(0., 0., w) { shape.width * 12. } else { 0. }).into_iter().fold(0., f32::max);
            let mut line = |w: &str| justified(&mut p, 120., &["El", "contrato", "del", "despacho", "lo", "firmó", "ayer", "por", "la", "tarde", "otra", "vez", "doña", w], how, underlined);
            let (a, b) = (line(a), line(b));
            // From before the word in both, which begins where its width says.
            let area = [380. - widest - 1.5, 105., 390., 126.];
            let (x, y) = (done(a, &[area], false), done(b, &[area], false));
            assert!(x.1.doubtful.is_empty() && y.1.doubtful.is_empty());
            assert!(x.2 == y.2, "{how} {underlined}:\n{}\n----\n{}", read(&x.2).1.join("\n"), read(&y.2).1.join("\n"));
            let left = |p: &Page| p.commands.iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).collect::<String>().replace(' ', "");
            assert!(left(&x.0).ends_with("vezdoña"), "{}", left(&x.0));
        }
    }
    let area = [150., 105., 236., 126.];
    let mut line = |w: &str| {
        let v = justified(&mut p, 120., &["El", "contrato", "lo", "firma", w, "de", "parte", "del", "dueño"], 0, true);
        let after = v.iter().filter_map(|c| if let Command::Text { x, .. } = c { Some(*x) } else { None }).nth(5).unwrap();
        (after, done(v, &[area], false).2)
    };
    let (a, b) = (line("Marinai"), line("Marinaj"));
    assert!(a.0 != b.0 && a.0.round() == b.0.round(), "{} {}", a.0, b.0);
    assert!(a.1 == b.1, "the middle of a line:\n{}\n----\n{}", read(&a.1).1.join("\n"), read(&b.1).1.join("\n"));
}
#[test]
fn nothing_out_of_the_page() {
    let line = |y: f32| Command::Line { x0: 150., y0: 5., x1: 150., y1: y, thickness: 1., color: 9, dash: Dash::Solid };
    let v = |y: f32, c: u32| vec![line(y), Command::Rect { x: 500., y: 10., w: 20., h: 20., color: c }, Command::Rect { x: -1., y: -1., w: 402., h: 302., color: 0xEEEEEE }];
    let top = [100., 0., 200., 30.];
    let (a, b) = (done(v(8., 1), &[top], false), done(v(-40., 2), &[top], false));
    assert!(a.2 == b.2 && a.0.commands.iter().any(|c| matches!(c, Command::Rect { color: 0xEEEEEE, .. } | Command::Figure(_))));
}
/// The background is cut around the area, and its pieces are not taken for what is behind a word;
/// and letters that were closer to fit do not go over the mark.
#[test]
fn a_page_with_a_background_goes_as_text() {
    let mut p = pen();
    let Command::Text { x, y, size, color, shape, rotation } = p.text(20., 120., "El contrato que lo dice todo es de") else { unreachable!() };
    let shape = layout::letter_space(&shape, -0.02);
    let end = 20. + shape.width * size;
    let area = [end.ceil(), 108., end.ceil() + 60., 124.];
    let border = |x0: f32, x1: f32, y: f32| Command::Figure(Box::new(Figure { contours: vec![(vec![(x0, y), (x1, y)], false)], fill: None, stroke: Some(render::Stroke { thickness: 0.5, color: 0, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() }) }));
    let v = vec![Command::Rect { x: 0., y: 0., w: 400., h: 300., color: 0xFFFFFF }, Command::Text { x, y, size, color, shape, rotation }, p.text(end + 2., 120., "Marina"), p.text(end + 70., 120., "y sigue"), border(10., 390., 125.)];
    let (o, r, f) = done(v, &[area], false);
    assert!(r.doubtful.is_empty());
    assert!(o.commands.iter().any(|c| matches!(c, Command::Figure(g) if g.contours[0].0.first() == Some(&(10., 125.)))));
    let said = read(&f).1.join("\n");
    assert!(said.contains("Tj") || said.contains("TJ"));
}
/// A big text at the side of two lines does not make one of them, with the marks of both.
#[test]
fn lines_next_to_a_big_text() {
    let mut p = pen();
    let Command::Text { size, color, shape, .. } = p.text(0., 0., "46%") else { unreachable!() };
    let big = Command::Text { x: 300., y: 114., size: size * 3., color, shape, rotation: 0. };
    let v = vec![p.text(20., 100., "farms on unused land around"), big, p.text(20., 115., "community"), p.text(180., 115., "average")];
    let Command::Text { shape: before, .. } = &v[0] else { unreachable!() };
    let before = before.width;
    let (o, r, _) = done(v, &[[200., 88., 218., 104.], [100., 104., 118., 119.]], false);
    let Command::Text { shape, .. } = o.commands.iter().find(|c| matches!(c, Command::Text { .. })).unwrap() else { unreachable!() };
    assert!(r.doubtful.is_empty() && (shape.width - before).abs() < 0.01, "{} {before}", shape.width);
}
/// The highlight of a word that is only a box, and an underline that is an outline, in a line that
/// goes up the page too.
#[test]
fn what_goes_with_the_words_does_not_measure_either() {
    let mut p = pen();
    let mut line = |w: &str, up: bool| {
        let v = justified(&mut p, 120., &["El", "contrato", "del", "despacho", "lo", "firmó", "ayer", "por", "la", "tarde", "otra", "vez", "doña", w], 2, false);
        let Command::Text { x, y, size, color, shape, .. } = &v[0] else { unreachable!() };
        // Between two letters of the same text.
        let at = |w: &str| x + shape.glyphs.iter().find(|g| shape.text[g.byte as usize..].starts_with(w)).unwrap().x * size;
        let (a, b) = (at("lo firm"), at(" por la"));
        let q = |x: f32, y: f32| if up { (y, 400. - x) } else { (x, y) };
        let mut o = vec![
            Command::Figure(Box::new(Figure { contours: vec![(vec![q(a, 109.), q(b, 109.), q(b, 123.), q(a, 123.)], true)], fill: Some(Paint::Solid(0xFFFF00, 1.)), stroke: None })),
            Command::Figure(Box::new(Figure { contours: vec![(vec![q(a, 122.), q(b, 122.)], false)], fill: None, stroke: Some(render::Stroke { thickness: 0.7, color: 0, alpha: 1., dash: Dash::Solid, cap: Default::default(), join: Default::default() }) })),
        ];
        let (x, y) = q(*x, *y);
        o.push(Command::Text { x, y, size: *size, color: *color, shape: shape.clone(), rotation: if up { 90. } else { 0. } });
        o
    };
    for up in [false, true] {
        let area = if up { [105., 10., 126., 68.] } else { [332., 105., 390., 126.] };
        let run = |v: Vec<Command>| {
            let mut pages = vec![Page { width: 400., height: 400., commands: v, ..Default::default() }];
            let r = redact(&mut pages, &[vec![area]], false, &AtomicBool::new(false)).unwrap();
            assert!(r.doubtful.is_empty());
            file(&pages)
        };
        let (a, b) = (run(line("Marina", up)), run(line("Marino", up)));
        assert!(a == b, "{up}:\n{}\n----\n{}", read(&a).1.join("\n"), read(&b).1.join("\n"));
    }
}
/// A page that cannot be cut goes as a picture, and the spaces are not in its pixels either.
#[test]
fn nor_do_the_pixels_of_a_page_that_is_not_cut() {
    let mut p = pen();
    let mut line = |w: &str| {
        let mut v = justified(&mut p, 120., &["El", "contrato", "del", "despacho", "lo", "firmó", "ayer", "por", "la", "tarde", "otra", "vez", "doña", w], 0, false);
        v.push(Command::Line { x0: 1e30, y0: 0., x1: 1e30, y1: 1., thickness: 1., color: 0, dash: Dash::Solid });
        done(v, &[[332., 105., 390., 126.]], false)
    };
    let (a, b) = (line("Marina"), line("Marino"));
    assert!(a.1.doubtful == [0] && b.1.doubtful == [0]);
    assert!(a.2 == b.2);
}
#[test]
fn many_lines_do_not_take_long() {
    let mut p = pen();
    let area = [100., 0., 140., 300.];
    let one = p.text(0., 0., "a");
    let at = |x: f32, y: f32, k: f32| if let Command::Text { size, color, shape, rotation, .. } = &one { Command::Text { x, y, size: size * k, color: *color, shape: shape.clone(), rotation: *rotation } } else { unreachable!() };
    let n = 40_000;
    let k = |i: usize| i as f32 / n as f32;
    let under = |i: usize| Command::Line { x0: k(i) * 400., y0: 100.1, x1: k(i) * 400. + 0.01, y1: 100.1, thickness: 0.1, color: 0, dash: Dash::Solid };
    let turned = |i: usize| if let Command::Text { size, color, shape, .. } = &one { Command::Text { x: 90., y: 5. + k(i) * 290., size: *size * 0.0005, color: *color, shape: shape.clone(), rotation: 0.001 * (i % 4000) as f32 } } else { unreachable!() };
    let pages: [(&str, Vec<Command>); 4] = [
        ("many lines", (0..n).map(|i| at(20., 5. + k(i) * 290., 0.0005)).collect()),
        ("one line", (0..n).map(|i| at(k(i) * 400., 100., 0.05)).collect()),
        ("underlined", (0..n).flat_map(|i| [at(k(i) * 400., 100., 0.05), under(i)]).collect()),
        ("turned", (0..n).flat_map(|i| [turned(i), under(i)]).collect()),
    ];
    for (name, commands) in pages {
        let mut v = vec![Page { width: 400., height: 300., commands, ..Default::default() }];
        let t = testdir::CpuTimer::start();
        redact(&mut v, &[vec![area]], false, &AtomicBool::new(false)).unwrap();
        let t = t.elapsed();
        assert!(t.as_secs_f32() < 2., "{name}: {t:?}");
    }
}
/// Numbers out of any page: the page goes as a picture, and it ends.
#[test]
fn letters_without_end() {
    let mut p = pen();
    for (size, y) in [(f32::INFINITY, 100.), (1e38, 100.), (f32::NAN, 100.), (1e-38, 100.), (12., f32::NAN)] {
        let mut v = justified(&mut p, 100., &["El", "contrato", "del", "despacho"], 0, false);
        for c in &mut v {
            if let Command::Text { size: s, y: u, .. } = c {
                (*s, *u) = (size, y);
            }
        }
        let t = testdir::CpuTimer::start();
        done(v, &[[100., 80., 140., 120.]], false);
        assert!(t.elapsed().as_secs_f32() < 2., "{size}");
    }
}
/// Large letters set apart by small ones are lines of their own, and each one is near everything.
#[test]
fn large_lines_between_small_ones() {
    let mut p = pen();
    let one = p.text(0., 0., "a");
    let Command::Text { size, color, shape, .. } = &one else { unreachable!() };
    let at = |y: f32, k: f32| Command::Text { x: 20., y, size: size * k, color: *color, shape: shape.clone(), rotation: 0. };
    let n = 200_000;
    let mut v: Vec<Command> = (0..n).map(|i| at(100. + i as f32 * 0.0004, if i % 5 == 0 { 8. } else { 0.00001 })).collect();
    v.extend((0..n).map(|i| Command::Line { x0: 300., y0: 100. + i as f32 * 0.0004, x1: 301., y1: 100. + i as f32 * 0.0004, thickness: 0.1, color: 0, dash: Dash::Solid }));
    let mut v = vec![Page { width: 400., height: 300., commands: v, ..Default::default() }];
    let t = testdir::CpuTimer::start();
    let r = redact(&mut v, &[vec![[100., 0., 140., 300.]]], false, &AtomicBool::new(false)).unwrap();
    println!("large lines: {:?} {:?}", t.elapsed(), r.doubtful);
    assert!(t.elapsed().as_secs_f32() < 20. && r.doubtful == [0], "{:?}", t.elapsed());
}
/// Along a line that is turned, how high its words are does not say how far they were, not even in
/// the last digits, which the pixels of a page as a picture may show.
#[test]
fn a_turned_line_says_nothing_in_its_last_digits() {
    let mut p = pen();
    for rotation in [90f32, 180., 270., 30.] {
        // The cosines as they are, for the document to have what it would have.
        let (sin, cos) = match rotation { 90. => (1., 0.), 180. => (0., -1.), 270. => (-1., 0.), r => r.to_radians().sin_cos() };
        let start = match rotation { 90. => (120.3, 390.), 180. => (390., 120.3), 270. => (120.3, 10.), _ => (20., 390.) };
        let mut line = |space: f32| {
            let mut u = 0.;
            let mut v = vec![];
            for w in ["El", "contrato", "del", "despacho", "lo", "firmó"] {
                let Command::Text { size, color, shape, .. } = p.text(0., 0., w) else { unreachable!() };
                let at = |u: f32, down: f32| (start.0 + u * cos + down * sin, start.1 - u * sin + down * cos);
                let ((x, y), a, b) = (at(u, 0.), at(u, 1.5), at(u + shape.width * size, 1.5));
                u += shape.width * size + space;
                v.push(Command::Text { x, y, size, color, shape, rotation });
                v.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 0.7, color: 0, dash: Dash::Solid });
            }
            let (x, y) = (start.0 + 290. * cos, start.1 - 290. * sin);
            let mut pages = vec![Page { width: 400., height: 400., commands: v, ..Default::default() }];
            let r = redact(&mut pages, &[vec![[x - 15., y - 15., x + 15., y + 15.]]], false, &AtomicBool::new(false)).unwrap();
            assert!(r.doubtful.is_empty());
            pages[0].commands.iter().map(|c| match c {
                Command::Text { x, y, .. } => format!("{x:?} {y:?}"),
                Command::Line { x0, y0, x1, y1, .. } => format!("{x0:?} {y0:?} {x1:?} {y1:?}"),
                _ => String::new(),
            }).collect::<Vec<_>>()
        };
        let first = line(3.);
        for i in 1..20 {
            assert_eq!(first, line(3. + i as f32 * 0.137), "{rotation}");
        }
    }
}
/// A mark that only grazes a line takes its tall letters, and leaves what is lower. What is beside
/// it does not end up under it when the line is laid out again.
#[test]
fn letters_do_not_go_under_a_mark_that_grazes_them() {
    let mut p = pen();
    for i in 0..160 {
        for low in [0.5, 0.55, 0.6] {
            let Command::Text { y, color, shape, rotation, .. } = p.text(0., 151.8, "12.345,67 €") else { unreachable!() };
            let v = vec![Command::Text { x: 120. + i as f32 * 0.6, y, size: 6., color, shape, rotation }];
            let r = done(v, &[[135.75, 136.75, 198.75, y - low * 6.]], false).1;
            assert!(r.doubtful.is_empty(), "{i} {low}");
        }
    }
}
/// A picture under the words is not pushed out of the way as if it were a letter too long.
#[test]
fn a_picture_that_is_over_the_words_stays() {
    let mut p = pen();
    let mut o = vec![];
    image::RgbImage::from_pixel(69, 50, image::Rgb([200, 9, 9])).write_to(&mut Cursor::new(&mut o), image::ImageFormat::Png).unwrap();
    let v = vec![Command::Image { x: 189.5, y: 53.25, w: 138., h: 100., data: Arc::new(o), clip: [0.; 4] }, p.text(189.9, 153., "W@j")];
    let (o, r, _) = done(v, &[[44.25, 69.25, 70.5, 91.25], [340., 145., 380., 160.]], false);
    assert!(r.doubtful.is_empty());
    assert!(o.commands.iter().any(|c| matches!(c, Command::Image { x, .. } if (x - 189.5).abs() < 1.)));
}
/// Two texts one over the other, next to a mark: one does not push the other under it.
#[test]
fn a_text_over_another_is_not_after_it() {
    let mut p = pen();
    let mut at = |x: f32, y: f32, size: f32, t: &str| if let Command::Text { color, shape, rotation, .. } = p.text(0., 0., t) { Command::Text { x, y, size, color, shape, rotation } } else { unreachable!() };
    for i in 0..20 {
        let v = vec![at(185.65 + i as f32 * 0.4, 151.8, 6., "12.345,67 €"), at(189.885, 153., 10., "W@j")];
        let r = done(v, &[[195.75, 154.5, 235., 166.25], [212.25, 138.75, 252.75, 160.75]], false).1;
        assert!(r.doubtful.is_empty(), "{i}");
        // Nor does it hide where the other ends.
        let v = vec![at(180. + i as f32 * 0.4, 151.8, 6., "12.345,67 €"), at(190. + i as f32 * 0.4, 151.2, 4., "lo")];
        let r = done(v, &[[206.5, 150.25, 293.5, 172.25]], false).1;
        assert!(r.doubtful.is_empty(), "{i}, over");
    }
}
/// Letters with a look: their shade goes with them, and what stays keeps its look.
#[test]
fn dressed_letters_go_with_their_shade() {
    let mut p = pen();
    let look = render::LetterLook { stretch: 1.5, outline: true, shadow: true, relief: 0, ..Default::default() };
    let mut line = |w: &str| {
        let Command::Text { x, y, size, color, shape, rotation } = p.text(20., 120., &format!("Vive {w} ahora")) else { unreachable!() };
        Command::Text { x, y, size, color, rotation, shape: Arc::new(shape.dressed(look, 0.)) }
    };
    let whole = line("Ana");
    let Command::Text { shape, size, .. } = &whole else { unreachable!() };
    let at = |n: usize| 20. + shape.glyphs[n].x * size;
    let area = [at(5) + 0.3, 105., at(8) - 0.3, 126.];
    let last = at(9);
    let (o, r, f) = done(vec![whole.clone()], &[area], false);
    assert!(r.doubtful.is_empty());
    let left: Vec<(String, f32, f32)> = o.commands.iter().filter_map(|c| if let Command::Text { x, shape, size, .. } = c { Some((shape.text.trim().to_string(), *x + shape.glyphs.iter().find(|g| shape.text.as_bytes().get(g.byte as usize) != Some(&b' ')).map_or(0., |g| g.x) * size, shape.look.stretch)) } else { None }).collect();
    assert!(left.iter().all(|x| x.2 == 1.5 && !x.0.contains("Ana")), "{left:?}");
    // At a whole point, like any other.
    assert!(left.iter().any(|x| x.0 == "ahora" && (x.1 - last).abs() < 1. && x.1.fract().abs() < 0.01), "{left:?} {last}");
    assert!(!f.windows(3).any(|w| w == b"Ana"));
}
/// A line under a word that goes, higher or lower than the area is, goes with it; and what goes with
/// no word, such as the borders of a table, stays.
#[test]
fn what_dresses_a_word_goes_with_it_whole() {
    let mut p = pen();
    let mut of = |w: &str, up: f32, rotation: f32, table: bool| {
        let c = p.turned(110., 120., w, rotation);
        let Command::Text { shape, size, .. } = &c else { unreachable!() };
        let long = shape.width * size;
        let q = |u: f32, v: f32| if rotation == 90. { (110. + v, 120. - u) } else { (110. + u, 120. + v) };
        let mut o = vec![];
        for h in [0.8 * up, -12. * 0.84, -12. * 0.96, 1.5] {
            let (a, b) = (q(0., h), q(long, h));
            o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 0.8, color: 0, dash: Dash::Solid });
        }
        let (a, b) = (q(0., -11.), q(long + 2.7, 3.5));
        o.insert(0, Command::Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), color: 0xFFFF00 });
        o.push(c);
        if table {
            o.push(Command::Line { x0: 104., y0: 108., x1: 190., y1: 108., thickness: 0.5, color: 0, dash: Dash::Solid });
        }
        o
    };
    for (up, rotation, area) in [(-12., 0., [108., 111., 150., 124.]), (30., 0., [108., 111., 150., 124.]), (4., 90., [101., 70., 114., 122.])] {
        let mut run = |w: &str| {
            let (p, o, b) = done(of(w, up, rotation, rotation == 0.), &[area], false);
            assert!(o.doubtful.is_empty());
            // What is left of the border, at each side of the area or over it.
            let lines = p.commands.iter().filter(|c| matches!(c, Command::Line { .. })).count();
            assert_eq!(lines > 0, rotation == 0., "{up} {rotation}");
            b
        };
        let (a, b) = (run("Marina"), run("Mili"));
        assert!(a == b, "{up} {rotation}:\n{}\n----\n{}", read(&a).1.join("\n"), read(&b).1.join("\n"));
    }
}
/// One line under several words that go, each of them a text of its own.
#[test]
fn one_line_under_several_words_goes_with_them() {
    let mut p = pen();
    let mut run = |words: [&str; 2]| {
        let (mut x, mut o) = (110., vec![]);
        for w in words {
            let c = p.text(x, 120., w);
            let Command::Text { shape, size, .. } = &c else { unreachable!() };
            x += (shape.width + 0.25) * size;
            o.push(c);
        }
        o.push(Command::Line { x0: 110., y0: 108.5, x1: x - 3., y1: 108.5, thickness: 0.8, color: 0, dash: Dash::Solid });
        let (p, _, b) = done(o, &[[108., 111., 190., 124.]], false);
        assert!(!p.commands.iter().any(|c| matches!(c, Command::Line { .. })));
        b
    };
    assert!(run(["Marina", "Quintero"]) == run(["Ana", "Gil"]));
}
/// The border under a cell goes from side to side of its column: it is of the table, also when the
/// word in it takes up all of the column but its padding.
#[test]
fn the_border_of_a_cell_stays() {
    let mut p = pen();
    let c = p.text(111., 120., "Zoraida");
    let Command::Text { shape, size, .. } = &c else { unreachable!() };
    let width = shape.width * size;
    for size_up in [1., 2.] {
        for wide in [width * size_up + 2., 160.] {
            let mut c = c.clone();
            if let Command::Text { size, .. } = &mut c {
                *size *= size_up;
            }
            let border = |x0: f32, y0: f32, x1: f32, y1: f32| Command::Line { x0, y0, x1, y1, thickness: 0.75, color: 0, dash: Dash::Solid };
            // The one under it as a line and as a box, and that at its left.
            let v = vec![c, border(110., 123., 110. + wide, 123.), Command::Rect { x: 110., y: 124.5, w: wide, h: 0.75, color: 7 }, border(110., 100., 110., 123.)];
            let mut commands = v.clone();
            super::dress::take_off(&mut commands, &[[108., 90., 300., 122.]], [0., 0., 400., 300.], &mut Ink::default());
            assert_eq!(commands.len(), v.len(), "{size_up} {wide}");
        }
    }
}
/// With so much on a page that nobody can look at everything, whatever may be of a word goes.
#[test]
fn what_dresses_too_many_words_goes_anyway() {
    let mut p = pen();
    let word = p.text(110., 120., "Zoraida");
    let line = |x: f32, y: f32| Command::Line { x0: x, y0: y, x1: x + 9., y1: y, thickness: 0.5, color: 0, dash: Dash::Solid };
    let wide = |points: Vec<(f32, f32)>| Command::Polygon { points, color: 1 };
    let page = Command::Rect { x: 0., y: 0., w: 400., h: 300., color: 0xFFFFFF };
    let table = wide(vec![(20., 20.), (90., 20.), (90., 280.), (20., 280.)]);
    let n = 5000;
    let mut v = vec![word; n];
    v.extend((0..n).map(|_| line(300., 121.)));
    let first = v.len();
    v.extend([page.clone(), table.clone(), line(20., 121.), Command::Rect { x: 20., y: 110., w: 40., h: 14., color: 2 }, Command::Overlay { x: 20., y: 110., w: 40., h: 14., color: 2, alpha: 0.5 }, wide(vec![(20., 121.), (60., 121.), (60., 122.), (20., 122.)])]);
    // Few enough: nothing of that is of the word.
    let mut few = v[n - 1..n].iter().chain(&v[first..]).cloned().collect::<Vec<_>>();
    super::dress::take_off(&mut few, &[[100., 100., 200., 130.]], [0., 0., 400., 300.], &mut Ink::default());
    assert_eq!(few.len(), 7);
    super::dress::take_off(&mut v, &[[100., 100., 200., 130.]], [0., 0., 400., 300.], &mut Ink::default());
    let left: Vec<&Command> = v.iter().filter(|c| !matches!(c, Command::Text { .. } | Command::Line { .. })).collect();
    assert!(matches!(left[..], [Command::Rect { h, .. }, Command::Polygon { points, .. }] if *h == 300. && points[1].0 == 90.), "{}", left.len());
    assert!(!v.iter().any(|c| matches!(c, Command::Line { x0, .. } if *x0 == 20.)));
    // Not even behind letters as big as the page is its background of a word.
    let Command::Text { color, shape, .. } = v.iter().next().cloned().unwrap_or_else(|| p.text(0., 0., "Zoraida")) else { unreachable!() };
    let big = Command::Text { x: 0., y: 250., size: 250., color, shape, rotation: 0. };
    let mut v = vec![big; n];
    v.extend((0..n).map(|_| line(300., 121.)));
    v.extend([page, table]);
    super::dress::take_off(&mut v, &[[-FAR, -FAR, FAR, FAR]], [0., 0., 400., 300.], &mut Ink::default());
    assert!(matches!(v[n..], [.., Command::Rect { h, .. }] if h == 300.) && !v.iter().any(|c| matches!(c, Command::Polygon { .. })));
}

/// What is left of a gradient of ellipses goes from the line in its middle to its edge, as before.
#[test]
fn the_rest_of_an_ellipse_keeps_its_colours() {
    let fill = Paint::Oval { m: [60., 0., 0., 30., 150., 115.], stops: vec![(0., 0xFF0000, 1.), (1., 0xFF, 1.)] };
    let c = vec![(90., 85.), (210., 85.), (210., 145.), (90., 145.)];
    let (page, ..) = done(vec![Command::Figure(Box::new(Figure { contours: vec![(c, true)], fill: Some(fill), stroke: None }))], &[[90., 85., 130., 145.]], false);
    let (data, m) = page.commands.iter().find_map(|c| match c {
        Command::Figure(g) => if let Some(Paint::Image { data, m, .. }) = &g.fill { Some((data.clone(), *m)) } else { None },
        _ => None,
    }).unwrap();
    let i = render::image_read::decode(&data).unwrap().into_rgba8();
    let at = |x: f32, y: f32| i.get_pixel(((x - m[4]) / m[0] * i.width() as f32) as u32, ((y - m[5]) / m[3] * i.height() as f32) as u32).0;
    // The line gets to 180.
    let (line, half, edge) = (at(170., 115.), at(150., 100.), at(208., 87.));
    assert!(line[0] > 240 && line[2] < 15 && (half[0] as i32 - 127).abs() < 12 && edge[0] == 0 && edge[2] == 255, "{line:?} {half:?} {edge:?}");
}
