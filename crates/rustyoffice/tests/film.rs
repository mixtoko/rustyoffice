//! A presentation with a video inside, made into a video with the libraries of this system: what comes out is
//! read again, and at each moment it has the colour and the tone that the clip has there.
use presentation::edit::{Editor, MediaPlay, MediaStart};
use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const PROGRAM: &str = env!("CARGO_BIN_EXE_rustyoffice");
const HZ: usize = 48_000;
const SIZE: (usize, usize) = (128, 72);
/// Blue, green and red of each half second of the clip, over a third that is always grey. The tone sounds in the
/// odd ones.
const COLOURS: [[u8; 3]; 6] = [[0, 0, 220], [0, 200, 0], [220, 0, 0], [0, 200, 200], [200, 0, 200], [200, 200, 0]];

fn tell(s: &str) {
    let _ = writeln!(std::io::stderr(), "film: {s} on {}", std::env::consts::OS);
}
/// Writes the clip, with that encoder for its sound if one is given, or says what is missing for it.
fn clip(f: &Path, encoder: Option<&str>) -> Result<(), String> {
    let mut c = Command::new(PROGRAM);
    c.envs(encoder.map(|e| ("RUSTYOFFICE_AAC", e)));
    let mut c = c.arg("--media-writer").arg(f).args(["size=128x72", "rate=20", "sound"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut to, said) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
    let mut said = std::io::BufReader::new(said).lines();
    let first = said.next().unwrap().unwrap();
    if first != "ready" {
        return Err(first);
    }
    let mut order = |tag: u8, n: u32, b: &[u8]| {
        to.write_all(&[tag]).unwrap();
        to.write_all(&n.to_le_bytes()).unwrap();
        to.write_all(b).unwrap();
    };
    for (k, c) in COLOURS.iter().enumerate() {
        let tone = |i: usize| if k % 2 == 1 { ((i as f32 * 600. * std::f32::consts::TAU / HZ as f32).sin() * 12_000.) as i16 } else { 0 };
        let v: Vec<u8> = (0..HZ / 2).flat_map(|i| tone(i).to_le_bytes()).collect();
        order(b'S', HZ as u32 / 2, &v);
        let grey = SIZE.0 * SIZE.1 / 3;
        order(b'F', 10, &[[c[0], c[1], c[2], 0].repeat(SIZE.0 * SIZE.1 - grey), [60, 60, 60, 0].repeat(grey)].concat());
    }
    order(b'E', 0, &[]);
    to.flush().unwrap();
    assert_eq!(said.next().unwrap().unwrap(), "done");
    c.wait().unwrap();
    Ok(())
}
/// The process that gives the frames of a file by their time.
struct Reel(Child, ChildStdin, ChildStdout, Vec<u8>, (usize, usize));
impl Drop for Reel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Reel {
    fn open(f: &Path) -> Reel {
        let mut c = Command::new(PROGRAM).args(["--media-writer", "frames"]).arg(f).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (to, out) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
        Reel(c, to, out, vec![], SIZE)
    }
    fn ask(&mut self, us: u64) -> (u8, usize) {
        let mut b = us.to_le_bytes().to_vec();
        b.extend((SIZE.0 as u32).to_le_bytes());
        b.extend((SIZE.1 as u32).to_le_bytes());
        self.1.write_all(&b).unwrap();
        self.1.flush().unwrap();
        let mut h = [0; 17];
        self.2.read_exact(&mut h).unwrap();
        let n = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]) as usize;
        if h[0] == b'F' {
            (self.3, self.4) = (vec![0; n(1) * n(5) * 4], (n(1), n(5)));
            self.2.read_exact(&mut self.3).unwrap();
        }
        (h[0], n(1))
    }
    /// The colour at a point, from 0 to 1, or none when it has ended.
    fn at(&mut self, ms: u64, (x, y): (f32, f32)) -> Option<[u8; 3]> {
        if self.ask(ms * 1000).0 == b'E' {
            return None;
        }
        // It may be of another size than the one asked for.
        let (w, h) = self.4;
        let i = ((y * h as f32) as usize * w + (x * w as f32) as usize) * 4;
        Some([self.3[i], self.3[i + 1], self.3[i + 2]])
    }
}
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 40)
}
fn samples(f: &Path) -> Vec<i16> {
    let out = Command::new(PROGRAM).args(["--media-writer", "decode"]).arg(f).stdin(Stdio::null()).output().unwrap();
    assert_eq!(u32::from_le_bytes(*out.stdout.first_chunk().unwrap()) as usize, HZ);
    out.stdout[4..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect()
}
/// How loud a tenth of a second is, and the tone that it has.
fn heard(v: &[i16], ms: usize) -> (f32, f32) {
    let v = &v[ms * HZ / 1000..][..HZ / 10];
    let loud = (v.iter().map(|s| (*s as f32).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
    (loud, v.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count() as f32 * 10.)
}

#[test]
fn a_video_inside_a_slide_is_in_the_video() {
    let d = testdir::TempDir::new("film");
    std::fs::create_dir_all(d.path()).unwrap();
    let (video, deck, out) = (d.join("clip.mp4"), d.join("deck.pptx"), d.join("out.mp4"));
    if let Err(e) = clip(&video, None) {
        tell(&e);
        assert!(cfg!(target_os = "linux"), "{e}");
        return;
    }
    let mut e = Editor::blank();
    e.new_slide(Some(0), 6).unwrap();
    // Any picture: a poster is seen until it plays.
    let id = e.insert_media(1, std::fs::read(&video).unwrap(), "mp4", "video/mp4", "clip", include_bytes!("poster.png").to_vec(), (640., 360.)).unwrap();
    let (w, h) = e.sizes();
    // On the left half.
    e.set_boxes(1, &[(id, [0., h / 4., w / 2., h / 2.])]).unwrap();
    e.set_media_play(1, id, &MediaPlay { start: MediaStart::Auto, ..Default::default() }).unwrap();
    e.set_advance(&[0, 1], Some(1000)).unwrap();
    std::fs::write(&deck, e.bytes().unwrap()).unwrap();
    let r = Command::new(PROGRAM).arg("--convert").arg(&deck).arg(&out).env("XDG_RUNTIME_DIR", d.path()).stdin(Stdio::null()).output().unwrap();
    let said = String::from_utf8_lossy(&r.stderr).into_owned();
    assert!(r.status.success(), "{said}");
    tell(&format!("{} bytes; it says {said:?}", std::fs::metadata(&out).unwrap().len()));

    // A second of the first slide and the three of the film.
    let mut reel = Reel::open(&out);
    assert_eq!(reel.ask(0).0, b'O');
    let (inside, below, outside) = ((0.25, 0.45), (0.25, 0.7), (0.75, 0.5));
    let white = |c: [u8; 3]| c.iter().all(|c| *c > 230);
    assert!(white(reel.at(500, inside).unwrap()) && white(reel.at(500, outside).unwrap()));
    for (k, c) in COLOURS.iter().enumerate() {
        for ms in [100, 400] {
            let t = 1000 + k as u64 * 500 + ms;
            let seen = reel.at(t, inside).unwrap();
            assert!(near(seen, *c), "at {t}: {seen:?} and not {c:?}");
            assert!(near(reel.at(t, below).unwrap(), [60; 3]), "at {t}");
            assert!(white(reel.at(t, outside).unwrap()), "at {t}");
        }
    }
    let ends = (0..8000).step_by(10).find(|t| reel.at(*t, inside).is_none());
    tell(&format!("the video ends at {ends:?} ms"));
    assert!(ends.is_some_and(|t| (3950..4200).contains(&t)));
    let v = samples(&out);
    for k in 0..6 {
        let (loud, tone) = heard(&v, 1200 + k * 500);
        assert!(if k % 2 == 1 { (6000. ..11_000.).contains(&loud) && (tone - 600.).abs() < 25. } else { loud < 300. }, "{k}: {loud} {tone}");
    }
    // The tone and its colour come together: at the first frame of the second half second.
    let seen = (1400..1600).find(|t| near(reel.at(*t, inside).unwrap(), COLOURS[1])).unwrap() as f32;
    let sound = v.iter().enumerate().skip(HZ).find(|s| s.1.unsigned_abs() > 2500).unwrap().0 as f32 * 1000. / HZ as f32;
    tell(&format!("the picture changes at {seen} ms and the tone at {sound:.1} ms"));
    // Elsewhere each encoder puts some silence before, once in the clip and once more here.
    assert!((seen - sound).abs() < if cfg!(target_os = "linux") { 25. } else { 110. }, "{seen} {sound}");
}
/// The film is where its group leaves it: here upside down, on the right half, and with a shape of the group over it.
#[test]
fn a_video_inside_a_turned_group_is_in_the_video() {
    let d = testdir::TempDir::new("film-group");
    std::fs::create_dir_all(d.path()).unwrap();
    let (video, deck, out) = (d.join("clip.mp4"), d.join("deck.pptx"), d.join("out.mp4"));
    if let Err(e) = clip(&video, None) {
        tell(&e);
        assert!(cfg!(target_os = "linux"), "{e}");
        return;
    }
    let mut e = Editor::blank();
    e.new_slide(Some(0), 6).unwrap();
    let id = e.insert_media(1, std::fs::read(&video).unwrap(), "mp4", "video/mp4", "clip", include_bytes!("poster.png").to_vec(), (640., 360.)).unwrap();
    let (w, h) = e.sizes();
    let at = [0., h / 4., w / 2., h / 2.];
    e.set_boxes(1, &[(id, at)]).unwrap();
    e.set_media_play(1, id, &MediaPlay { start: MediaStart::Auto, ..Default::default() }).unwrap();
    // Over the left of the film, that then is on the right.
    let bar = [0., h / 4., w / 10., h / 2.];
    let shape = e.insert_shape(1, 0, bar).unwrap();
    e.set_color(1, &[shape], false, Some(0x101010)).unwrap();
    let g = e.group_shapes(1, &[(id, at), (shape, bar)]).unwrap();
    e.set_boxes(1, &[(g, [w / 2., h / 4., w / 2., h / 2.])]).unwrap();
    e.rotate_shapes(1, &[(g, [w / 2., h / 4., w / 2., h / 2.], 180.)]).unwrap();
    std::fs::write(&deck, e.bytes().unwrap()).unwrap();
    let r = Command::new(PROGRAM).arg("--convert").arg(&deck).arg(&out).env("XDG_RUNTIME_DIR", d.path()).stdin(Stdio::null()).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let mut reel = Reel::open(&out);
    assert_eq!(reel.ask(0).0, b'O');
    let (inside, above, over, left) = ((0.6, 0.6), (0.6, 0.3), (0.95, 0.5), (0.25, 0.5));
    let begins = (0..20_000).step_by(20).find(|t| reel.at(*t, inside).is_some_and(|c| near(c, COLOURS[0]))).expect("the film plays");
    for (k, c) in COLOURS.iter().enumerate() {
        let t = begins + k as u64 * 500 + 250;
        let seen = [inside, above, over, left].map(|p| reel.at(t, p).unwrap());
        assert!(near(seen[0], *c) && near(seen[1], [60; 3]) && near(seen[2], [16; 3]) && seen[3].iter().all(|c| *c > 230), "at {t}: {seen:?} and not {c:?}");
    }
}
/// Each encoder puts its own silence before the sound, which is taken into account.
#[cfg(target_os = "linux")]
#[test]
fn the_sound_is_in_its_place_with_every_encoder() {
    let d = testdir::TempDir::new("film-encoders");
    std::fs::create_dir_all(d.path()).unwrap();
    for e in ["fdkaacenc", "avenc_aac", "voaacenc", "faac"] {
        let f = d.join("clip.mp4");
        if let Err(why) = clip(&f, Some(e)) {
            tell(&format!("{e} cannot be measured: {why}"));
            continue;
        }
        let at = samples(&f).iter().position(|s| s.unsigned_abs() > 2500).unwrap() as f32 * 1000. / HZ as f32;
        tell(&format!("{e}: the tone of 500 ms is at {at:.1} ms"));
        assert!((at - 500.).abs() < 5., "{e}: {at}");
    }
}
/// A phone held upright writes its videos on their side and says how to turn them: they are turned once, whoever
/// does it, the library of the system or this program.
#[test]
fn a_video_on_its_side_is_turned_once() {
    let d = testdir::TempDir::new("film-side");
    std::fs::create_dir_all(d.path()).unwrap();
    let f = d.join("clip.mp4");
    if let Err(e) = clip(&f, None) {
        tell(&e);
        assert!(cfg!(target_os = "linux"), "{e}");
        return;
    }
    let mut b = std::fs::read(&f).unwrap();
    // The matrix of the track with a size, which is that of the pictures: a quarter clockwise.
    let mut turned = 0;
    for at in 0..b.len() - 100 {
        if &b[at..at + 4] == b"tkhd" {
            let m = at + if b[at + 4] == 1 { 56 } else { 44 };
            if b[m + 36..m + 40] != [0; 4] {
                let quarter: [u32; 9] = [0, 0x1_0000, 0, 0xFFFF_0000, 0, 0, (SIZE.1 as u32) << 16, 0, 0x4000_0000];
                b[m..m + 36].copy_from_slice(&quarter.map(u32::to_be_bytes).concat());
                turned += 1;
            }
        }
    }
    assert_eq!(turned, 1);
    std::fs::write(&f, &b).unwrap();
    let mut reel = Reel::open(&f);
    assert_eq!(reel.ask(0).0, b'O');
    // What was below is on the left.
    let at = |r: &mut Reel, p| r.at(250, p).unwrap();
    let seen = [(0.1, 0.5), (0.9, 0.5), (0.5, 0.05), (0.5, 0.95)].map(|p| at(&mut reel, p));
    tell(&format!("on its side: left, right, top and bottom are {seen:?}"));
    assert!(near(seen[0], [60; 3]), "{seen:?}");
    assert!(seen[1..].iter().all(|c| near(*c, COLOURS[0])), "{seen:?}");
}
/// A video that the system cannot decompress says that, and not that its library is missing.
#[test]
fn a_video_of_an_unknown_kind_says_so() {
    let d = testdir::TempDir::new("film-odd");
    std::fs::create_dir_all(d.path()).unwrap();
    let f = d.join("clip.mp4");
    if let Err(e) = clip(&f, None) {
        tell(&e);
        assert!(cfg!(target_os = "linux"), "{e}");
        return;
    }
    let mut b = std::fs::read(&f).unwrap();
    let at = b.windows(4).position(|w| w == b"avc1").expect("H.264");
    // The kinds that a file is good for are told before, with the same letters.
    let at = b[at..].windows(4).rposition(|w| w == b"avc1").map_or(at, |i| at + i);
    b[at..at + 4].copy_from_slice(b"qqq9");
    std::fs::write(&f, &b).unwrap();
    // 0: there is no library; 1: no decoder; 2: the file is broken.
    let (tag, why) = Reel::open(&f).ask(0);
    tell(&format!("an unknown kind is answered with {} {why}", tag as char));
    assert_eq!(tag, b'X');
    assert!(why != 0 && (why == 1 || !cfg!(target_os = "linux")), "{why}");
}

/// Half a second with a tone from its middle on, made by programs that say how much silence is before it.
#[cfg(target_os = "linux")]
#[test]
fn a_sound_is_on_time_whatever_its_encoder_puts_before() {
    let d = testdir::TempDir::new("late");
    std::fs::create_dir_all(d.path()).unwrap();
    for (name, b) in [("late.mp3", &include_bytes!("late.mp3")[..]), ("late.mkv", include_bytes!("late.mkv"))] {
        let f = d.join(name);
        std::fs::write(&f, b).unwrap();
        let out = Command::new(PROGRAM).args(["--media-writer", "decode"]).arg(&f).stdin(Stdio::null()).output().unwrap();
        // With no samples, there is nothing here that decodes it.
        if out.stdout.len() <= 4 {
            tell(&format!("no decoder for {name}"));
            continue;
        }
        let v: Vec<i16> = out.stdout[4..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let at = v.iter().position(|s| s.unsigned_abs() > 10_000).unwrap() as f32 * 1000. / HZ as f32;
        tell(&format!("the tone of {name} begins at {at:.1} ms and it lasts {}", v.len() * 1000 / HZ));
        assert!((at - 250.).abs() < 2., "{name}: {at}");
    }
}
