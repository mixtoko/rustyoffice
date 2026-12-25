use super::*;
use crate::edit::Editor;
use layout::Page;
use ooxml::Package;
use render::Fonts;

/// A shape in points: name, geometry with its adjust values, turn and flips, what fills it and its text.
fn shape(id: u32, name: &str, geo: &str, at: [i64; 4], turn: &str, look: &str, text: &str) -> String {
    let [x, y, w, h] = at.map(|v| v * 12700);
    let text = if text.is_empty() { String::new() } else { format!("<p:txBody><a:bodyPr/><a:p>{text}</a:p></p:txBody>") };
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm {turn}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>{geo}{look}</p:spPr>{text}</p:sp>")
}
fn preset(g: &str, aj: &str) -> String {
    format!("<a:prstGeom prst=\"{g}\"><a:avLst>{aj}</a:avLst></a:prstGeom>")
}
fn solid(c: &str) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{c}\"/></a:solidFill>")
}
fn run(size: u32, more: &str, s: &str) -> String {
    format!("<a:r><a:rPr lang=\"en-US\" sz=\"{size}\">{more}</a:rPr><a:t>{s}</a:t></a:r>")
}
/// Two slides with those shapes in them.
fn deck(a: &str, b: &str) -> Editor {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut parts: Vec<String> = q.names().filter(|n| n.starts_with("ppt/slides/slide")).map(String::from).collect();
    parts.sort();
    assert_eq!(parts.len(), 2);
    for (n, v) in parts.iter().zip([a, b]) {
        let x = String::from_utf8(q.part(n).unwrap()).unwrap();
        let i = x.find("<p:sp>").unwrap();
        let j = x.find("</p:spTree>").unwrap();
        q.set(n, format!("{}{v}{}", &x[..i], &x[j..]).into_bytes());
    }
    Editor::new(q.write().unwrap()).unwrap()
}
struct Seen2 {
    e: Editor,
    f: Fonts,
    p: Painter,
}
const SCREEN: (usize, usize) = (640, 360);
impl Seen2 {
    fn new(a: &str, b: &str) -> Seen2 {
        Seen2 { e: deck(a, b), f: Fonts::default(), p: Painter::default() }
    }
    fn sides(&mut self) -> [Side; 2] {
        [0, 1].map(|i| self.e.morph_side(i, &mut self.f).unwrap())
    }
    fn morph(&mut self, by: By) -> Morph {
        let [a, b] = self.sides();
        Morph::new(&a, &b, by, SCREEN, &mut self.p).unwrap()
    }
    fn at(&mut self, m: &mut Morph, k: f32) -> Vec<u32> {
        let mut px = vec![0; SCREEN.0 * SCREEN.1];
        m.draw(&mut Canvas::new(&mut px, SCREEN.0, SCREEN.1), k, &mut self.p);
        px
    }
    fn slide(&mut self, i: usize) -> Vec<u32> {
        let page: Page = self.e.page(i, &mut self.f).unwrap();
        let s = SCREEN.0 as f32 / page.width;
        let mut px = vec![0; SCREEN.0 * SCREEN.1];
        self.p.paint(&mut Canvas::new(&mut px, SCREEN.0, SCREEN.1), &page.commands, s, 0., 0.);
        px
    }
}
/// How many pixels are seen in another colour.
fn differ(a: &[u32], b: &[u32]) -> usize {
    a.iter().zip(b).filter(|(a, b)| [0, 8, 16].iter().any(|s| ((*a >> s & 255) as i32 - (*b >> s & 255) as i32).abs() > 24)).count()
}
/// The box of the pixels that are nearly of a colour.
fn found(px: &[u32], c: u32) -> Option<[usize; 4]> {
    let mut r: Option<[usize; 4]> = None;
    for (i, p) in px.iter().enumerate() {
        if [0, 8, 16].iter().all(|s| ((p >> s & 255) as i32 - (c >> s & 255) as i32).abs() < 12) {
            let (x, y) = (i % SCREEN.0, i / SCREEN.0);
            r = Some(r.map_or([x, y, x, y], |r| [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)]));
        }
    }
    r
}

const GRADIENT: &str = "<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"60000\"><a:srgbClr val=\"FFFF00\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst><a:lin ang=\"2700000\"/></a:gradFill>";
const LINE: &str = "<a:ln w=\"50800\"><a:solidFill><a:srgbClr val=\"203040\"/></a:solidFill></a:ln>";

/// Everything that changes, in both slides.
fn all_kinds() -> [String; 2] {
    let text = |z, c| run(z, &solid(c), "Several words in here");
    [
        [
            shape(10, "A", &preset("rect", ""), [40, 40, 100, 60], "", &solid("C00000"), ""),
            shape(11, "B", &preset("roundRect", "<a:gd name=\"adj\" fmla=\"val 5000\"/>"), [200, 40, 120, 80], "rot=\"1200000\"", &(GRADIENT.to_string() + LINE), &text(1800, "FFFFFF")),
            shape(12, "C", &preset("rightArrow", ""), [400, 40, 120, 80], "", &solid("00A050"), ""),
            shape(13, "D", &preset("ellipse", ""), [40, 200, 100, 100], "", &(solid("3060C0") + LINE), ""),
            shape(14, "E", &preset("line", ""), [300, 200, 200, 80], "", LINE, ""),
            shape(15, "F", &preset("triangle", ""), [700, 200, 100, 100], "", "<a:solidFill><a:srgbClr val=\"8040A0\"><a:alpha val=\"40000\"/></a:srgbClr></a:solidFill>", ""),
            shape(16, "Only here", &preset("star5", ""), [600, 350, 100, 100], "", &solid("E08000"), &text(1200, "000000")),
        ]
        .concat(),
        [
            shape(20, "A", &preset("rect", ""), [600, 300, 200, 160], "rot=\"2700000\"", &solid("00C0C0"), ""),
            shape(21, "B", &preset("roundRect", "<a:gd name=\"adj\" fmla=\"val 40000\"/>"), [100, 300, 220, 120], "rot=\"19800000\"", &solid("204080"), &text(2800, "FFFF00")),
            shape(22, "C", &preset("rightArrow", ""), [300, 140, 200, 120], "flipH=\"1\"", &(solid("00A050") + LINE), ""),
            shape(23, "D", &preset("ellipse", ""), [500, 40, 200, 60], "rot=\"5400000\"", "", ""),
            shape(24, "E", &preset("line", ""), [300, 400, 100, 100], "flipV=\"1\"", LINE, ""),
            shape(25, "F", &preset("triangle", ""), [750, 100, 60, 160], "flipV=\"1\"", &solid("8040A0"), ""),
            shape(26, "Only there", &preset("heart", ""), [40, 80, 100, 100], "", &solid("D02060"), ""),
        ]
        .concat(),
    ]
}

#[test]
fn it_begins_and_ends_in_the_slides() {
    let [a, b] = all_kinds();
    for by in [By::Object, By::Word, By::Letter] {
        let mut t = Seen2::new(&a, &b);
        let mut m = t.morph(by);
        for (k, i) in [(0., 0), (1., 1)] {
            let (now, slide) = (t.at(&mut m, k), t.slide(i));
            let n = differ(&now, &slide);
            // The sides of a rectangle that is going to turn are not on whole pixels.
            assert!(n < 250, "{by:?} {k}: {n}");
        }
        // Everything has moved in between, and nothing is lost.
        let half = t.at(&mut m, 0.5);
        assert!(differ(&half, &t.slide(0)) > 5000 && differ(&half, &t.slide(1)) > 5000);
    }
    // The same slide twice does not move.
    let mut t = Seen2::new(&a, &a);
    let mut m = t.morph(By::Word);
    assert!(m.layers.is_empty() && m.after.is_none());
    assert_eq!(t.at(&mut m, 0.3), t.slide(0));
}

#[test]
fn halfway_it_is_between_its_places() {
    let a = shape(10, "A", &preset("rect", ""), [96, 54, 96, 54], "", &solid("FF0000"), "");
    let b = shape(20, "A", &preset("rect", ""), [576, 270, 288, 162], "", &solid("0000FF"), "");
    let mut t = Seen2::new(&a, &b);
    let mut m = t.morph(By::Object);
    let px = t.at(&mut m, 0.5);
    let r = found(&px, 0x800080).unwrap();
    for (v, w) in r.iter().zip([224, 108, 352, 180]) {
        assert!(v.abs_diff(w) <= 2, "{r:?}");
    }
    assert!(found(&px, 0xFF0000).is_none() && found(&px, 0x0000FF).is_none());
    // It starts slowly.
    let px = t.at(&mut m, 0.1);
    assert!(px[70 * SCREEN.0 + 90] & 0xFF00 == 0, "{:x}", px[70 * SCREEN.0 + 90]);
}

fn mates(a: &str, b: &str) -> Vec<Option<usize>> {
    let [a, b] = Seen2::new(a, b).sides();
    pairs::pairs(&a.objects, &b.objects).unwrap()
}
#[test]
fn which_one_is_each() {
    let one = |id, name: &str, g: &str, x: i64, text: &str| shape(id, name, &preset(g, ""), [x, 100, 50, 50], "", &solid("808080"), &if text.is_empty() { String::new() } else { run(1200, "", text) });
    // The name that asks for it wins, whatever each one is.
    assert_eq!(mates(&(one(2, "!!x", "rect", 0, "") + &one(3, "b", "ellipse", 500, "")), &(one(2, "c", "rect", 0, "") + &one(3, "!!x", "ellipse", 500, ""))), [None, Some(0)]);
    // The same text before the same name.
    assert_eq!(mates(&(one(2, "a", "rect", 0, "one") + &one(3, "b", "rect", 100, "two")), &(one(2, "a", "rect", 0, "two") + &one(3, "b", "rect", 100, "one"))), [Some(1), Some(0)]);
    // The nearest one, once.
    let three = [0, 200, 400].map(|x| one(2 + x as u32, "", "rect", x, "")).concat();
    assert_eq!(mates(&three, &(one(2, "", "rect", 390, "") + &one(3, "", "rect", 210, ""))), [Some(2), Some(1)]);
    assert_eq!(mates(&one(2, "", "rect", 390, ""), &three), [None, None, Some(0)]);
    // Another kind of shape is another thing.
    assert_eq!(mates(&one(2, "a", "rect", 0, ""), &one(2, "a", "ellipse", 0, "")), [None]);
}
#[test]
fn those_of_a_group_go_on_their_own() {
    let member = |x| shape(5, "in", &preset("rect", ""), [x, 100, 50, 50], "", &solid("FF0000"), "");
    let group = |v: String| format!("<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"4\" name=\"g\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{v}</p:grpSp>");
    let mut t = Seen2::new(&group(member(0)), &member(400));
    let [a, b] = t.sides();
    assert_eq!((a.objects.len(), a.objects[0].within.len(), &*a.objects[0].name), (1, 1, "in"));
    assert_eq!(pairs::pairs(&a.objects, &b.objects).unwrap(), [Some(0)]);
}

/// The words that go from one place to another, and those that come or go.
fn told(m: &Morph) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut moves, mut goes, mut comes) = (vec![], vec![], vec![]);
    for l in &m.layers {
        let of = |c: &Command| if let Command::Text { shape, .. } = c { shape.text.to_string() } else { String::new() };
        match l {
            Layer::Moving(v, _) => moves.extend(v.iter().map(|p| of(p.first())).filter(|s| !s.is_empty())),
            Layer::Letters { cmds, last, .. } => (if *last { &mut comes } else { &mut goes }).extend(cmds.iter().map(of)),
            _ => {}
        }
    }
    [&mut moves, &mut goes, &mut comes].iter_mut().for_each(|v| v.sort());
    (moves, goes, comes)
}
#[test]
fn words_and_letters_go_to_their_place() {
    let text = |id, x, s: &str| shape(id, "", &preset("rect", ""), [x, 100, 300, 100], "", "", &run(2000, "", s));
    let v = |s: &str| s.split(' ').filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();
    // Another text fades whole.
    let mut t = Seen2::new(&text(2, 0, "red green blue"), &text(3, 400, "blue red black"));
    let m = t.morph(By::Object);
    assert!(told(&m).0.is_empty());
    let m = t.morph(By::Word);
    assert_eq!(told(&m), (v("blue red"), v("green"), v("black")));
    let mut t = Seen2::new(&text(2, 0, "abca"), &text(3, 400, "cabd"));
    let m = t.morph(By::Letter);
    assert_eq!(told(&m), (v("a b c"), v("a"), v("d")));
    // The same text in other lines goes word by word.
    let narrow = shape(3, "", &preset("rect", ""), [400, 100, 90, 200], "", "", &run(2000, "", "red green blue"));
    let mut t = Seen2::new(&text(2, 0, "red green blue"), &narrow);
    let mut m = t.morph(By::Object);
    assert_eq!(told(&m), (v("blue green red"), vec![], vec![]));
    let (now, slide) = (t.at(&mut m, 1.), t.slide(1));
    assert!(differ(&now, &slide) < 20);
    // From one text to another one.
    let two = text(3, 0, "red") + &text(4, 400, "green");
    let mut t = Seen2::new(&text(2, 0, "red green"), &two);
    let m = t.morph(By::Word);
    assert_eq!(told(&m), (v("green red"), vec![], vec![]));
}

#[test]
fn what_is_too_much_is_not_done() {
    let mut a = Side { width: 100., height: 100., ..Default::default() };
    let (b, mut p) = (a.clone(), Painter::default());
    assert!(Morph::new(&a, &b, By::Object, (100, 100), &mut p).is_some());
    a.width = 200.;
    assert!(Morph::new(&a, &b, By::Object, (100, 100), &mut p).is_none());
    a.width = 100.;
    a.back = vec![Command::EndClip; MAX_ORDERS + 1];
    assert!(Morph::new(&a, &b, By::Object, (100, 100), &mut p).is_none());
    // Many of the same kind, and places that are not numbers.
    let many = |x: f32| Side { width: 100., height: 100., back: vec![], objects: (0..2500).map(|i| Object { kind: "sp:rect".into(), bbox: [x + i as f32, f32::NAN, f32::INFINITY, 1.], cmds: vec![Command::Rect { x, y: f32::NAN, w: 1e30, h: 1., color: 0 }], ..Default::default() }).collect() };
    let t0 = testdir::CpuTimer::start();
    let mut m = Morph::new(&many(0.), &many(f32::MAX), By::Letter, (100, 100), &mut p).unwrap();
    m.draw(&mut Canvas::new(&mut vec![0; 10_000], 100, 100), 0.5, &mut p);
    assert!(t0.elapsed().as_secs() < 20);
}

/// How long a frame takes in 4K: `cargo test --release -p presentation morph::tests::frames -- --ignored --nocapture`.
#[test]
#[ignore]
fn frames_in_4k() {
    let [a, b] = all_kinds();
    let body = (0..8).map(|i| format!("{} {i} of the body", "some more words of the text of a slide")).collect::<Vec<_>>().join(" ");
    let text = |id, y, s, w| shape(id, "Body", &preset("rect", ""), [40, y, w, 300], "", "", &run(s, "", &body));
    for (name, a, b) in [
        ("shapes", a.clone(), b.clone()),
        ("text that grows", text(9, 60, 1600, 800), text(9, 200, 2000, 1000 - 200)),
        ("all", a.clone() + &text(9, 60, 1600, 800), b + &text(9, 200, 2000, 800)),
        ("a big one turns", shape(9, "", &preset("rect", ""), [100, 50, 700, 400], "", GRADIENT, ""), shape(9, "", &preset("rect", ""), [100, 50, 700, 400], "rot=\"2700000\"", GRADIENT, "")),
        ("another kind", shape(9, "!!a", &preset("rect", ""), [100, 50, 700, 400], "", GRADIENT, ""), shape(9, "!!a", &preset("ellipse", ""), [200, 50, 600, 400], "", GRADIENT, "")),
    ] {
        for by in [By::Object, By::Letter] {
            let mut t = Seen2::new(&a, &b);
            let [x, y] = t.sides();
            let t0 = std::time::Instant::now();
            let mut m = Morph::new(&x, &y, by, (3840, 2160), &mut t.p).unwrap();
            let made = t0.elapsed();
            let mut px = vec![0; 3840 * 2160];
            let mut v: Vec<f32> = (1..60)
                .map(|k| {
                    let t0 = std::time::Instant::now();
                    m.draw(&mut Canvas::new(&mut px, 3840, 2160), k as f32 / 60., &mut t.p);
                    t0.elapsed().as_secs_f32() * 1000.
                })
                .collect();
            v.sort_by(f32::total_cmp);
            println!("{name} {by:?}: made in {made:?}, frame {:.1} ms, worst {:.1}, layers {}", v[v.len() / 2], v[v.len() - 1], m.layers.len());
        }
    }
}
/// The part of a picture that is seen, and one that only moves.
#[test]
fn a_picture_and_its_crop() {
    let half = |x, color| Command::Rect { x, y: 0., w: 50., h: 100., color };
    let data = std::sync::Arc::new(render::clear::png(&[half(0., 0xFF0000), half(50., 0x0000FF)], [0., 0., 100., 100.], &mut Painter::default()).unwrap());
    let of = |x: f32, clip: [f32; 4]| Side { width: 960., height: 540., back: vec![], objects: vec![Object { kind: "pic:rect".into(), picture: Some("a".into()), bbox: [x, 90., 180., 180.], cmds: vec![Command::Image { x, y: 90., w: 180., h: 180., data: data.clone(), clip }], ..Default::default() }] };
    let mut p = Painter::default();
    let mut middle = |a: Side, b: Side| {
        let mut m = Morph::new(&a, &b, By::Object, SCREEN, &mut p).unwrap();
        let mut px = vec![0; SCREEN.0 * SCREEN.1];
        m.draw(&mut Canvas::new(&mut px, SCREEN.0, SCREEN.1), 0.5, &mut p);
        (m.layers.len(), px)
    };
    let whole = [0.; 4];
    let (n, px) = middle(of(0., whole), of(600., whole));
    let (r, b) = (found(&px, 0xFF0000).unwrap(), found(&px, 0x0000FF).unwrap());
    assert!(n == 1 && r[0].abs_diff(200) < 3 && b[2].abs_diff(319) < 3 && r[2].abs_diff(b[0]) < 40, "{r:?} {b:?}");
    // From only the red half to all of it: three quarters of it in the middle.
    let (_, px) = middle(of(0., [0., 0., 0.5, 0.]), of(0., whole));
    let r = found(&px, 0xFF0000).unwrap();
    assert!((55..95).contains(&r[2]), "{r:?}");
}

/// Pictures of some moments, to look at: `MORPH_TO` is the folder.
#[test]
#[ignore]
fn moments() {
    let Ok(to) = std::env::var("MORPH_TO") else { return };
    let [a, b] = all_kinds();
    let text = |id, x, w, s: &str| shape(id, "!!t", &preset("rect", ""), [x, 440, w, 90], "", "", &run(2400, &solid("303030"), s));
    let (a, b) = (a + &text(9, 40, 600, "Red green blue words"), b + &text(9, 640, 200, "blue words and red"));
    for by in [By::Object, By::Word, By::Letter] {
        let mut t = Seen2::new(&a, &b);
        let mut m = t.morph(by);
        for k in [0, 25, 50, 75, 100] {
            save(&t.at(&mut m, k as f32 / 100.), format!("{to}/{by:?}-{k:03}.ppm"));
        }
    }
}
/// The same with the slides of a file, `MORPH_DECK`: how long a frame takes in 4K, and with `MORPH_TO` some moments.
#[test]
#[ignore]
fn of_a_file() {
    let Ok(file) = std::env::var("MORPH_DECK") else { return };
    let mut t = Seen2 { e: Editor::new(std::fs::read(file).unwrap()).unwrap(), f: Fonts::default(), p: Painter::default() };
    let to = std::env::var("MORPH_TO").ok();
    for i in 1..t.e.num() {
        let crate::transition::Kind::Morph(by) = t.e.transition(i).kind else { continue };
        let [a, b] = [i - 1, i].map(|k| t.e.morph_side(k, &mut t.f).unwrap());
        let t0 = std::time::Instant::now();
        let mut m = Morph::new(&a, &b, by, (3840, 2160), &mut t.p).unwrap();
        let made = t0.elapsed();
        let mut px = vec![0; 3840 * 2160];
        let before = cpu();
        let mut v: Vec<f32> = (1..120)
            .map(|k| {
                let t0 = std::time::Instant::now();
                m.draw(&mut Canvas::new(&mut px, 3840, 2160), k as f32 / 120., &mut t.p);
                t0.elapsed().as_secs_f32() * 1000.
            })
            .collect();
        v.sort_by(f32::total_cmp);
        println!("slide {} {by:?}: made in {made:?}, frame {:.1} ms, best {:.1}, 95 % under {:.1}, worst {:.1}, of processor {:.1}", i + 1, v[v.len() / 2], v[0], v[v.len() * 95 / 100], v[v.len() - 1], (cpu() - before) / v.len() as f32);
        if let Some(to) = &to {
            let mut m = Morph::new(&a, &b, by, SCREEN, &mut t.p).unwrap();
            for k in [0, 25, 50, 75, 100] {
                save(&t.at(&mut m, k as f32 / 100.), format!("{to}/{:02}-{k:03}.ppm", i + 1));
            }
        }
    }
}
fn save(px: &[u32], to: String) {
    let mut v = format!("P6 {} {} 255\n", SCREEN.0, SCREEN.1).into_bytes();
    v.extend(px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(to, v).unwrap();
}
/// Milliseconds of processor of all the threads until now, where it is known.
fn cpu() -> f32 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let v: Vec<f32> = s.rsplit(')').next().unwrap_or_default().split_whitespace().skip(11).take(2).filter_map(|x| x.parse().ok()).collect();
    v.iter().sum::<f32>() * 10.
}
