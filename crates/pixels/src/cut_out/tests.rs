//! Photos made up here, of which it is known what belongs to the object.
use super::*;

type C = [f32; 3];
struct Scene {
    name: &'static str,
    im: RgbaImage,
    /// How much of the object there is in each pixel.
    truth: Vec<f32>,
}
fn dice(x: i32, y: i32, s: u32) -> f32 {
    let mut v = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ s.wrapping_mul(2_246_822_519);
    v = (v ^ v >> 13).wrapping_mul(1_274_126_177);
    ((v ^ v >> 16) & 0xFFFF) as f32 / 65535.
}
/// Soft noise from 0 to 1, with spots of that size.
fn spots(x: f32, y: f32, size: f32, s: u32) -> f32 {
    let (x, y) = (x / size, y / size);
    let (i, j) = (x.floor(), y.floor());
    let (a, b) = ((x - i).powi(2) * (3. - 2. * (x - i)), (y - j).powi(2) * (3. - 2. * (y - j)));
    let at = |p: i32, q: i32| dice(i as i32 + p, j as i32 + q, s);
    (at(0, 0) * (1. - a) + at(1, 0) * a) * (1. - b) + (at(0, 1) * (1. - a) + at(1, 1) * a) * b
}
fn mix(a: C, b: C, t: f32) -> C {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}
fn times(a: C, t: f32) -> C {
    a.map(|v| v * t)
}
/// From how far a pixel is inside of something to how much of it is covered.
fn cover(d: f32) -> f32 {
    (d + 0.5).clamp(0., 1.)
}
fn oval(x: f32, y: f32, [cx, cy, rx, ry]: [f32; 4]) -> f32 {
    let k = ((x - cx) / rx).hypot((y - cy) / ry);
    (1. - k) * rx.min(ry)
}
/// Curved hairs that come out of an oval: how much of them there is at each pixel.
fn hairs(w: usize, h: usize, [cx, cy, rx, ry]: [f32; 4], n: i32, long: f32) -> Vec<f32> {
    let mut o = vec![0f32; w * h];
    for k in 0..n {
        // Not below, where the neck is.
        let mut a = std::f32::consts::PI * (0.85 + 1.3 * dice(k, 1, 77));
        let (mut x, mut y) = (cx + a.cos() * rx * 0.95, cy + a.sin() * ry * 0.95);
        let (turn, len, thick) = ((dice(k, 2, 77) - 0.5) * 0.02, long * (0.4 + 0.6 * dice(k, 3, 77)), 0.6 + 1.1 * dice(k, 4, 77));
        for s in 0..len as i32 {
            let r = thick * (1. - s as f32 / len * 0.7);
            for v in (y - 3.) as i32..=(y + 3.) as i32 {
                for u in (x - 3.) as i32..=(x + 3.) as i32 {
                    if u >= 0 && v >= 0 && (u as usize) < w && (v as usize) < h {
                        let c = (r + 0.5 - (u as f32 + 0.5 - x).hypot(v as f32 + 0.5 - y)).clamp(0., 1.);
                        let p = &mut o[v as usize * w + u as usize];
                        *p = p.max(c);
                    }
                }
            }
            a += turn;
            (x, y) = (x + a.cos(), y + a.sin());
        }
    }
    o
}
fn scene(name: &'static str, w: usize, h: usize, f: impl Fn(f32, f32, usize) -> (C, C, f32)) -> Scene {
    let mut truth = vec![];
    let im = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let i = y as usize * w + x as usize;
        let (front, behind, a) = f(x as f32 + 0.5, y as f32 + 0.5, i);
        truth.push(a);
        // The noise of a camera.
        let noise = |k: u32| (dice(x as i32, y as i32, 900 + k) + dice(x as i32, y as i32, 950 + k) - 1.) * 9.;
        let c = mix(behind, front, a);
        image::Rgb([0, 1, 2].map(|k| (c[k] + noise(k as u32)).clamp(0., 255.) as u8))
    });
    let j = crate::jpeg(&im, w as u32, h as u32, image::ExtendedColorType::Rgb8, 88).unwrap();
    let im = image::load_from_memory(&j).unwrap().into_rgba8();
    Scene { name, im, truth }
}
fn scenes(w: usize, h: usize) -> Vec<Scene> {
    let (fw, fh) = (w as f32, h as f32);
    let lit = |x: f32, y: f32, [cx, cy, rx, ry]: [f32; 4]| 1.05 - 0.45 * (((x - cx) / rx + 0.5).hypot((y - cy) / ry + 0.5) / 1.6);
    let mut v = vec![];
    // A red vase that gives a shadow on a white table.
    let o = [fw * 0.47, fh * 0.45, fw * 0.14, fh * 0.3];
    v.push(scene("shadow", w, h, |x, y, _| {
        let under = oval(x, y, [o[0] + fw * 0.09, o[1] + o[3] * 0.98, o[2] * 1.5, fh * 0.07]) / (fh * 0.07);
        let table = mix([226., 224., 218.], [240., 239., 236.], y / fh);
        (times([196., 44., 38.], lit(x, y, o)), times(table, 1. - 0.5 * under.clamp(0., 1.)), cover(oval(x, y, o)))
    }));
    // A head with loose hair against a wall that goes from one blue to another, cut by the lower edge.
    let head = [fw * 0.5, fh * 0.42, fw * 0.11, fh * 0.2];
    let mane = [fw * 0.5, fh * 0.4, fw * 0.14, fh * 0.25];
    let body = [fw * 0.5, fh * 1.12, fw * 0.27, fh * 0.45];
    let wool = hairs(w, h, mane, 420, fh * 0.13);
    let person = |x: f32, y: f32, i: usize| -> (C, f32) {
        let neck = cover((fw * 0.045 - (x - fw * 0.5).abs()).min(fh * 0.12 - (y - fh * 0.62).abs()));
        let (skin, hair, coat) = (cover(oval(x, y, head)).max(neck), cover(oval(x, y, mane)).max(wool[i]), cover(oval(x, y, body)));
        let mut c = times([58., 36., 24.], 0.8 + 0.5 * spots(x, y * 0.15, 3., 5));
        c = mix(c, times([44., 92., 60.], lit(x, y, body)), coat * (1. - skin));
        c = mix(c, times([224., 172., 142.], lit(x, y, head)), skin * if y > head[1] - head[3] * 0.4 { 1. } else { 0. });
        (c, skin.max(hair).max(coat))
    };
    v.push(scene("hair", w, h, |x, y, i| {
        let (c, a) = person(x, y, i);
        (c, mix([120., 160., 205.], [196., 214., 230.], (x / fw + y / fh) / 2.), a)
    }));
    // The same person before leaves.
    let leaves = |x: f32, y: f32| {
        let t = spots(x, y, fw / 60., 3) * 0.6 + spots(x, y, fw / 160., 4) * 0.4;
        mix([46., 74., 30.], [172., 190., 96.], ((t - 0.3) * 2.2).clamp(0., 1.))
    };
    v.push(scene("leaves", w, h, |x, y, i| {
        let (c, a) = person(x, y, i);
        (mix(c, [52., 60., 130.], cover(oval(x, y, body)) * (1. - cover(oval(x, y, head)))), leaves(x, y), a)
    }));
    // A yellow cup with a hole in its handle over a floor of boards, with a sky above.
    let cup = [fw * 0.42, fh * 0.55, fw * 0.17, fh * 0.24];
    v.push(scene("gradient", w, h, |x, y, _| {
        let square = (cup[2] - (x - cup[0]).abs()).min(cup[3] - (y - cup[1]).abs());
        let ring = fw * 0.022 - ((x - cup[0] - cup[2]).hypot(y - cup[1]) - fw * 0.075).abs();
        let a = cover(square).max(if x > cup[0] { cover(ring) } else { 0. });
        let sky = mix([240., 150., 90.], [70., 60., 120.], y / fh);
        (times([236., 196., 40.], 1.05 - 0.5 * (x - cup[0] + cup[2]) / (2. * cup[2])), sky, a)
    }));
    // A grey cat over a grey sofa.
    let cat = [fw * 0.52, fh * 0.55, fw * 0.24, fh * 0.2];
    v.push(scene("faint", w, h, |x, y, _| {
        let ear = |cx: f32| (fh * 0.12 - (y - fh * 0.38).abs() - (x - cx).abs() * 1.2).min(fh);
        let a = cover(oval(x, y, cat)).max(cover(ear(fw * 0.4))).max(cover(ear(fw * 0.64)));
        (times([126., 122., 118.], 0.9 + 0.2 * spots(x, y, 5., 8)), times([152., 150., 150.], 0.92 + 0.16 * spots(x, y, fw / 12., 9)), a)
    }));
    // Something of many colours over a floor of tiles.
    let ball = [fw * 0.6, fh * 0.5, fh * 0.3, fh * 0.3];
    v.push(scene("tiles", w, h, |x, y, _| {
        let k = ((y - ball[1]).atan2(x - ball[0]) / std::f32::consts::TAU * 6. + 6.) as usize % 3;
        let c = [[214., 40., 50.], [245., 240., 235.], [30., 80., 190.]][k];
        let s = fw / 11.;
        let joint = (x % s).min(y % s) < fw * 0.004;
        let tile = times([176., 128., 92.], 0.85 + 0.3 * dice((x / s) as i32, (y / s) as i32, 6));
        (times(c, lit(x, y, ball)), if joint { [90., 80., 74.] } else { tile }, cover(oval(x, y, ball)))
    }));
    // A dog between a sky and a field, over both.
    let dog = [fw * 0.4, fh * 0.6, fw * 0.17, fh * 0.12];
    v.push(scene("horizon", w, h, |x, y, _| {
        let leg = |cx: f32| (fw * 0.018 - (x - cx).abs()).min(fh * 0.13 - (y - fh * 0.72).abs());
        let a = [oval(x, y, dog), oval(x, y, [fw * 0.58, fh * 0.46, fw * 0.07, fh * 0.08]), leg(fw * 0.29), leg(fw * 0.34), leg(fw * 0.46), leg(fw * 0.51)].map(cover).into_iter().fold(0., f32::max);
        let sky = mix([110., 160., 220.], [214., 228., 240.], y / (fh * 0.55));
        let field = times([98., 128., 52.], 0.75 + 0.5 * spots(x, y, fw / 130., 12));
        (times([150., 92., 44.], lit(x, y, dog) * (0.9 + 0.2 * spots(x, y, 6., 13))), mix(sky, field, cover(y - fh * 0.55 - fh * 0.02 * (x / fw * 7.).sin())), a)
    }));
    // A face so near that two edges cut it.
    let near = [fw * 0.36, fh * 0.62, fw * 0.42, fh * 0.56];
    v.push(scene("close", w, h, |x, y, _| {
        let c = mix(times([214., 160., 130.], lit(x, y, near)), [60., 40., 34.], cover(oval(x, y, [fw * 0.3, fh * 0.5, fw * 0.05, fh * 0.05])));
        (c, mix([70., 96., 110.], [120., 140., 150.], spots(x, y, fw / 6., 21)), cover(oval(x, y, near)))
    }));
    // Two bottles, one of them darker.
    v.push(scene("pair", w, h, |x, y, _| {
        let (p, q) = ([fw * 0.3, fh * 0.55, fw * 0.08, fh * 0.32], [fw * 0.68, fh * 0.5, fw * 0.1, fh * 0.34]);
        let (a, b) = (cover(oval(x, y, p)), cover(oval(x, y, q)));
        (mix(times([40., 110., 70.], lit(x, y, p)), times([226., 150., 60.], lit(x, y, q)), b), mix([200., 190., 176.], [160., 150., 140.], (x / fw - 0.5).abs() * 2.), a.max(b))
    }));
    // An arm that comes from the right.
    v.push(scene("arm", w, h, |x, y, _| {
        let arm = (fh * 0.09 - (y - fh * 0.52 - (x - fw * 0.5) * 0.12).abs()).min(x - fw * 0.42);
        let hand = oval(x, y, [fw * 0.4, fh * 0.5, fw * 0.09, fh * 0.13]);
        (mix(times([222., 170., 140.], 0.8 + 0.3 * y / fh), [150., 40., 60.], cover(x - fw * 0.62)), mix([232., 230., 222.], [204., 206., 210.], y / fh), cover(arm).max(cover(hand)))
    }));
    // A room full of things of every colour, with somebody in it.
    v.push(scene("room", w, h, |x, y, i| {
        let (c, a) = person(x, y, i);
        let shelf = (y % (fh / 5.)) < fh * 0.02;
        let book = (x / (fw * 0.022)) as i32;
        let row = (y / (fh / 5.)) as i32;
        let tall = (y % (fh / 5.)) > fh * (0.03 + 0.09 * dice(book, row, 31));
        let color = [30. + 200. * dice(book, row, 32), 30. + 170. * dice(book, row, 33), 30. + 170. * dice(book, row, 34)];
        (c, if shelf { [120., 84., 50.] } else if tall { color } else { [70., 52., 36.] }, a)
    }));
    // A white shirt before a white wall, with something dark at one side.
    v.push(scene("white", w, h, |x, y, i| {
        let (c, a) = person(x, y, i);
        let shirt = cover(oval(x, y, body)) * (1. - cover(oval(x, y, head)));
        let wall = mix([224., 222., 216.], [206., 206., 204.], x / fw);
        (mix(c, times([240., 240., 244.], 0.75 + 0.3 * lit(x, y, body)), shirt), mix(wall, [70., 50., 44.], cover((fw * 0.07 - (x - fw * 0.12).abs()).min(fh * 0.3 - (y - fh * 0.7).abs()))), a)
    }));
    v
}
/// How much both agree in what is more than half of the object, from 0 to 1, and the mean error.
fn score(s: &Scene, im: &RgbaImage) -> (f32, f32) {
    let (mut both, mut any, mut e) = (0, 0, 0f64);
    for (t, p) in s.truth.iter().zip(im.pixels()) {
        let a = p.0[3] as f32 / 255.;
        both += (*t > 0.5 && a > 0.5) as u32;
        any += (*t > 0.5 || a > 0.5) as u32;
        e += (t - a).abs() as f64;
    }
    (both as f32 / any.max(1) as f32, (e / s.truth.len() as f64) as f32)
}
/// What a person would do: a short line over the middle of the largest mistake. False if there is none.
fn correct(s: &Scene, c: &mut CutOut) -> bool {
    let (w, h, iw) = (c.w, c.h, s.im.width() as usize);
    let truth: Vec<bool> = (0..w * h).map(|i| s.truth[(((i / w) * 2 + 1) * s.im.height() as usize / (2 * h)) * iw + ((i % w) * 2 + 1) * iw / (2 * w)] > 0.5).collect();
    let mut best = (12, vec![], false);
    for keep in [true, false] {
        let wrong: Vec<bool> = truth.iter().zip(&c.now.kept).map(|(t, k)| t != k && *t == keep).collect();
        let (names, sizes) = pieces(&wrong, true, w, h);
        if let Some((k, n)) = sizes.iter().copied().enumerate().max_by_key(|x| x.1).filter(|x| x.1 > best.0) {
            best = (n, (0..w * h).filter(|i| names[*i] == k).collect::<Vec<usize>>(), keep);
        }
    }
    let (_, v, keep) = best;
    if v.is_empty() {
        return false;
    }
    // From the place that is deepest in it, straight on both ways while it is still in it.
    let mut inside = vec![false; w * h];
    v.iter().for_each(|i| inside[*i] = true);
    let deep = |i: usize| (1..40).find(|r| [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (1, 1), (-1, -1), (1, -1), (-1, 1)].iter().any(|(dx, dy)| {
        let (x, y) = ((i % w) as i32 + dx * r, (i / w) as i32 + dy * r);
        x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || !inside[y as usize * w + x as usize]
    })).unwrap_or(40);
    let m = v.iter().copied().max_by_key(|i| deep(*i)).unwrap();
    let go = |dx: i32, dy: i32| (1..60).take_while(|r| {
        let (x, y) = ((m % w) as i32 + dx * r, (m / w) as i32 + dy * r);
        x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && inside[y as usize * w + x as usize]
    }).count() as i32;
    let (dx, dy) = [(1, 0), (0, 1), (1, 1), (1, -1)].into_iter().max_by_key(|(x, y)| go(*x, *y) + go(-x, -y)).unwrap();
    let end = |k: i32| [((m % w) as f32 + 0.5 + (dx * k) as f32) / w as f32, ((m / w) as f32 + 0.5 + (dy * k) as f32) / h as f32];
    c.mark(&[end(go(dx, dy) * 7 / 10), end(-go(-dx, -dy) * 7 / 10)], 0.004, keep);
    true
}
const GO: AtomicBool = AtomicBool::new(false);

/// The least that each one has to get right, in hundredths, before anything is corrected.
#[test]
fn the_object_is_found() {
    let least = [("shadow", 99), ("hair", 88), ("leaves", 86), ("gradient", 98), ("faint", 98), ("tiles", 98), ("horizon", 96), ("close", 98), ("pair", 97), ("arm", 97), ("room", 45), ("white", 30)];
    for (s, (name, least)) in scenes(640, 480).iter().zip(least) {
        assert_eq!(s.name, name);
        let mut c = CutOut::new(&s.im, &GO).unwrap();
        let of = |c: &CutOut| {
            let mut im = s.im.clone();
            c.apply(&mut im);
            score(s, &im).0 * 100.
        };
        let first = of(&c);
        assert!(first >= least as f32, "{name}: {first}");
        // Corrections do not make it worse.
        for _ in 0..3 {
            correct(s, &mut c);
        }
        assert!(of(&c) > first - 2., "{name}: {first} and then {}", of(&c));
        c.restart();
        assert_eq!((of(&c), c.marked(), c.back()), (first, 0, false));
    }
}
#[test]
fn a_line_changes_what_it_goes_over_and_is_taken_back() {
    let s = scenes(640, 480).remove(0);
    let mut c = CutOut::new(&s.im, &GO).unwrap();
    let at = |c: &CutOut, x: f32, y: f32| c.now.kept[(y * c.h as f32) as usize * c.w + (x * c.w as f32) as usize];
    // The vase stays and the table does not.
    assert_eq!((at(&c, 0.47, 0.45), at(&c, 0.9, 0.2)), (true, false));
    c.mark(&[[0.88, 0.2], [0.92, 0.2]], 0.01, true);
    assert!(at(&c, 0.9, 0.2) && at(&c, 0.47, 0.45));
    c.mark(&[[0.47, 0.3], [0.47, 0.6]], 0.01, false);
    assert!(at(&c, 0.9, 0.2) && !at(&c, 0.47, 0.45) && !at(&c, 0.5, 0.4), "all of it goes with one line");
    assert!(c.back() && at(&c, 0.47, 0.45) && c.marked() == 1);
    c.restart();
    assert!(!at(&c, 0.9, 0.2) && !c.back());
    // Out of the picture, or nowhere.
    c.mark(&[], 0.1, true);
    c.mark(&[[-5., f32::NAN], [9., 9.]], 0.01, true);
}
/// What a line takes away does not leave its rim behind.
#[test]
fn nothing_is_left_of_what_goes() {
    for (w, h) in [(640, 320), (1000, 500)] {
        let im = image::RgbImage::from_fn(w, h, |x, y| {
            let (x, y) = (x as f32 / w as f32, y as f32 / w as f32);
            image::Rgb(if (x - 0.5).hypot(y - 0.25) < 0.15 { [200, 40, 40] } else { [214, 216, 220] })
        });
        let j = crate::jpeg(&im, w, h, image::ExtendedColorType::Rgb8, 92).unwrap();
        let mut c = CutOut::new(&image::load_from_memory(&j).unwrap().into_rgba8(), &GO).unwrap();
        c.mark(&[[0.45, 0.4], [0.55, 0.6]], 0.016, false);
        let left = c.now.kept.iter().filter(|k| **k).count();
        assert_eq!((left, c.sides()), (0, (false, true)));
    }
}
/// Pictures with nothing to find, or that are hardly pictures.
#[test]
fn any_picture_has_an_answer() {
    let flat = |w, h, a| RgbaImage::from_pixel(w, h, image::Rgba([90, 90, 90, a]));
    let half = RgbaImage::from_fn(300, 200, |x, _| image::Rgba([200, 30, 30, if x < 150 { 255 } else { 0 }]));
    for im in [flat(1, 1, 255), flat(2, 3, 255), flat(3000, 1, 255), flat(1, 700, 9), flat(200, 200, 255), flat(200, 200, 0), half] {
        let mut c = CutOut::new(&im, &GO).unwrap();
        c.mark(&[[0.2, 0.5], [0.4, 0.5]], 0.02, true);
        c.mark(&[[0.9, 0.5]], 0.02, false);
        let mut o = im.clone();
        c.apply(&mut o);
        assert!(o.pixels().zip(im.pixels()).all(|(a, b)| a.0[3] <= b.0[3]), "what was not there does not come");
    }
    assert!(CutOut::new(&flat(200, 200, 255), &AtomicBool::new(true)).is_none());
}

/// `CUT_OUT_DIR=… cargo test --release -p pixels cut_out -- --ignored --nocapture` leaves there how
/// each one ends, over magenta.
#[test]
#[ignore = "measures and leaves pictures"]
fn how_good_it_is() {
    let dir = std::env::var_os("CUT_OUT_DIR").map(std::path::PathBuf::from);
    for (w, h) in [(1600, 1200), (4000, 3000)] {
        for s in scenes(w, h) {
            let t = std::time::Instant::now();
            let mut c = CutOut::new(&s.im, &GO).unwrap();
            let first = t.elapsed();
            let mut said = format!("{:9} {w}: proposal {first:?}", s.name);
            for k in 0..5 {
                let t = std::time::Instant::now();
                let mut im = s.im.clone();
                c.apply(&mut im);
                let made = t.elapsed();
                let (same, wrong) = score(&s, &im);
                said += &format!(" | {k}: {:.1} % ({:.2})", same * 100., wrong * 100.);
                if k == 0 {
                    said += &format!(" {made:?}");
                }
                if let Some(d) = dir.as_ref().filter(|_| w == 1600) {
                    let over = image::RgbImage::from_fn(im.width(), im.height(), |x, y| {
                        let p = im.get_pixel(x, y).0;
                        let a = p[3] as f32 / 255.;
                        image::Rgb([0, 1, 2].map(|k| (p[k] as f32 * a + [255., 0., 255.][k] * (1. - a)) as u8))
                    });
                    over.save(d.join(format!("{}-{k}.png", s.name))).unwrap();
                    if k == 0 {
                        s.im.save(d.join(format!("{}.png", s.name))).unwrap();
                    }
                }
                let t = std::time::Instant::now();
                if !correct(&s, &mut c) {
                    break;
                }
                said += &format!(" ({:?})", t.elapsed());
            }
            println!("{said}");
        }
    }
}
