use super::*;
use image::AnimationDecoder;
use presentation::anim::options::{Options, Repeat};
use presentation::animation::{Effect, Start};
use presentation::edit::{Background, Editor};

/// Slides of plain colours: the first one with a shape that appears with a click.
fn deck() -> (Editor, u32) {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 6).unwrap();
    e.new_slide(Some(1), 6).unwrap();
    for (k, c) in [0x204060, 0x802010, 0x108020].into_iter().enumerate() {
        e.set_background(k, Background::Color(c)).unwrap();
    }
    let id = e.insert_shape(0, 0, [300., 200., 200., 150.]).unwrap();
    (e, id)
}
fn film(to: As, slides: Vec<usize>) -> Film {
    Film { to, slides, width: 160, hold: 1000, timings: true, transitions: true }
}
const GIF: As = As::Gif { rate: 10, again: true };
fn made(e: &Editor, f: &Film, d: &testdir::TempDir) -> Vec<(image::RgbaImage, u32)> {
    let path = d.path().join("a.gif");
    run(e.fork().unwrap(), f, &path, &Arc::new(AtomicBool::new(false)), &|_, _| {}).unwrap();
    assert!(!d.path().join("a.gif.tmp").exists());
    let b = std::fs::read(&path).unwrap();
    let d = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(b)).unwrap();
    d.into_frames().map(|f| {
        let f = f.unwrap();
        let (n, d) = f.delay().numer_denom_ms();
        (f.into_buffer(), n / d)
    }).collect()
}
fn corner(f: &(image::RgbaImage, u32)) -> [u8; 3] {
    let p = f.0.get_pixel(2, 2).0;
    [p[0], p[1], p[2]]
}

#[test]
fn a_gif_has_the_slides_their_clicks_and_their_times() {
    let d = testdir::TempDir::new("film-gif");
    std::fs::create_dir_all(d.path()).unwrap();
    let (mut e, id) = deck();
    // Without anything that moves, a frame for each slide.
    let v = made(&e, &film(GIF, vec![0, 1, 2]), &d);
    assert_eq!(v.iter().map(|f| f.1).collect::<Vec<_>>(), [1000, 1000, 1000]);
    assert_eq!(v.iter().map(corner).collect::<Vec<_>>(), [[0x20, 0x40, 0x60], [0x80, 0x20, 0x10], [0x10, 0x80, 0x20]]);
    assert_eq!(v[0].0.dimensions(), (160, 90));
    // Those chosen, in that order; and the time of one that has it, if it is wanted.
    e.set_advance(&[2], Some(2500)).unwrap();
    let v = made(&e, &film(GIF, vec![2, 0]), &d);
    assert_eq!(v.iter().map(|f| (corner(f)[0], f.1)).collect::<Vec<_>>(), [(0x10, 2500), (0x20, 1000)]);
    let v = made(&e, &Film { timings: false, ..film(GIF, vec![2, 0]) }, &d);
    assert_eq!(v[0].1, 1000);
    // A click that brings a shape in, and a transition of half a second.
    e.set_effect(0, &[id], Some((Effect::Appear, false))).unwrap();
    e.set_transition(1, Transition { kind: Kind::Push, dir: Direction::Left, ms: 500 }).unwrap();
    let v = made(&e, &film(GIF, vec![0, 1]), &d);
    assert_eq!(v.iter().map(|f| f.1).sum::<u32>(), 1000 + 1000 + 500 + 1000);
    // The first frame of the transition is still the slide before.
    assert_eq!((v[0].1, v[1].1), (1000, 1100));
    assert!(v[0].0 != v[1].0 && corner(&v[0]) == corner(&v[1]));
    // Five frames of the transition, and the last slide at the end of it.
    assert!((6..=8).contains(&v.len()), "{}", v.len());
    assert_eq!(corner(v.last().unwrap()), [0x80, 0x20, 0x10]);
    let v = made(&e, &Film { transitions: false, ..film(GIF, vec![0, 1]) }, &d);
    assert_eq!(v.len(), 3);
    // An effect that takes a while is seen going.
    e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    let v = made(&e, &film(GIF, vec![0]), &d);
    assert!(v.len() > 4 && v[0].1 == 1100 && v[1].1 == 100 && v.last().unwrap().1 >= 1000, "{:?}", v.iter().map(|f| f.1).collect::<Vec<_>>());
    // One that starts by itself does not wait for a click.
    e.set_animation_start(0, 0, Start::AfterPrevious).unwrap();
    let v = made(&e, &film(GIF, vec![0]), &d);
    assert!(v[0].1 < 1000);
}

#[test]
fn a_picture_for_each_step() {
    let d = testdir::TempDir::new("film-steps");
    std::fs::create_dir_all(d.path()).unwrap();
    let (mut e, id) = deck();
    e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    let names = |to: As| {
        let f = Film { width: 320, ..film(to, vec![0, 2]) };
        let n = run(e.fork().unwrap(), &f, &d.path().join(format!("p.{}", f.extension())), &Arc::new(AtomicBool::new(false)), &|_, _| {}).unwrap();
        let mut v: Vec<String> = std::fs::read_dir(d.path()).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).filter(|x| x.ends_with(f.extension())).collect();
        v.sort();
        assert_eq!(v.len(), n);
        v
    };
    assert_eq!(names(As::Pictures { jpg: None }), ["p-1-1.png", "p-1.png", "p-3.png"]);
    assert_eq!(names(As::Pictures { jpg: Some(80) }), ["p-1-1.jpg", "p-1.jpg", "p-3.jpg"]);
    let open = |n: &str| image::open(d.path().join(n)).unwrap().to_rgb8();
    let (a, b) = (open("p-1.png"), open("p-1-1.png"));
    assert!(a.dimensions() == (320, 180) && a != b);
    // By itself: only what is seen in the end.
    e.set_animation_start(0, 0, Start::AfterPrevious).unwrap();
    for f in std::fs::read_dir(d.path()).unwrap() {
        std::fs::remove_file(f.unwrap().path()).unwrap();
    }
    run(e.fork().unwrap(), &Film { width: 320, ..film(As::Pictures { jpg: None }, vec![0]) }, &d.path().join("p.png"), &Arc::new(AtomicBool::new(false)), &|_, _| {}).unwrap();
    assert!(std::fs::read_dir(d.path()).unwrap().count() == 1 && open("p-1.png") == b);
}

/// Stopped, or impossible, it leaves nothing and what was there stays.
#[test]
fn an_export_that_ends_badly_leaves_the_file_that_was_there() {
    let d = testdir::TempDir::new("film-stop");
    std::fs::create_dir_all(d.path()).unwrap();
    let (e, _) = deck();
    let path = d.path().join("a.gif");
    std::fs::write(&path, b"before").unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let r = run(e.fork().unwrap(), &film(GIF, vec![0, 1]), &path, &stop, &|k, _| stop.store(k == 2, Relaxed));
    assert_eq!(r, Err(STOPPED.to_string()));
    assert!(std::fs::read(&path).unwrap() == b"before" && std::fs::read_dir(d.path()).unwrap().count() == 1);
    assert!(run(e.fork().unwrap(), &film(GIF, vec![0]), &d.path().join("no/a.gif"), &Arc::new(AtomicBool::new(false)), &|_, _| {}).is_err());
}

/// What a file says of its times is not believed beyond reason.
#[test]
fn an_endless_effect_ends_with_its_slide() {
    let d = testdir::TempDir::new("film-endless");
    std::fs::create_dir_all(d.path()).unwrap();
    let (mut e, id) = deck();
    e.set_effect(0, &[id], Some((Effect::Rotate, false))).unwrap();
    e.set_animation_options(0, 0, &Options { repeat: Repeat::UntilSlideEnd, ..Default::default() }).unwrap();
    let v = made(&e, &film(GIF, vec![0, 1]), &d);
    // It goes on turning while the slide waits.
    assert!(v.len() > 12, "{}", v.len());
    assert_eq!(v.last().unwrap().1, 1000);
}

/// What 200 slides with a photo each take: `--ignored --nocapture`, alone.
#[test]
#[ignore]
fn memory_of_200_slides() {
    let d = testdir::TempDir::new("film-memory");
    std::fs::create_dir_all(d.path()).unwrap();
    let mem = |k: &str| std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap_or(0.) / 1024.;
    for n in [20, 200] {
        let mut e = Editor::blank();
        for k in 0..n {
            if k > 0 {
                e.new_slide(Some(k - 1), 6).unwrap();
            }
            let im = image::RgbImage::from_fn(1600, 900, |x, y| image::Rgb([(x * (k as u32 + 1) / 9) as u8, (y / 4) as u8, ((x ^ y) / 8) as u8]));
            let mut b = std::io::Cursor::new(vec![]);
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, 80).encode_image(&im).unwrap();
            let id = e.insert_image(k, b.into_inner(), "jpg", 1600, 900).unwrap();
            e.set_effect(k, &[id], Some((Effect::Fade, false))).unwrap();
            e.set_transition(k, Transition { kind: Kind::Push, dir: Direction::Left, ms: 500 }).unwrap();
        }
        let e = Editor::new(e.bytes().unwrap()).unwrap();
        for to in [GIF, As::Pictures { jpg: None }] {
            let f = Film { width: 960, ..film(to, (0..n).collect()) };
            let _ = std::fs::write("/proc/self/clear_refs", "5");
            let (base, t) = (mem("VmRSS:"), std::time::Instant::now());
            run(e.fork().unwrap(), &f, &d.path().join(format!("m.{}", f.extension())), &Arc::new(AtomicBool::new(false)), &|_, _| {}).unwrap();
            println!("{n} slides, {to:?}: {:.1?}, +{:.0} MB, {:.1} MB written", t.elapsed(), mem("VmHWM:") - base, std::fs::read_dir(d.path()).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum::<u64>() as f64 / 1e6);
        }
    }
}

/// Morph is seen on its way in the GIF too, from how the clicks left the slide before.
#[test]
fn a_gif_of_a_morph() {
    use presentation::transition::By;
    let d = testdir::TempDir::new("film-morph");
    std::fs::create_dir_all(d.path()).unwrap();
    let mut e = Editor::blank();
    e.new_slide(Some(0), 6).unwrap();
    e.delete_slide(0).unwrap();
    let id = e.insert_shape(0, 0, [60., 180., 180., 180.]).unwrap();
    e.set_color(0, &[id], false, Some(0xE02020)).unwrap();
    e.set_effect(0, &[id], Some((Effect::Appear, false))).unwrap();
    e.duplicate(0).unwrap();
    let other = e.draw(1, &mut Fonts::default()).unwrap().1.last().unwrap().id;
    e.set_effect(1, &[other], None).unwrap();
    e.set_boxes(1, &[(other, [720., 180., 180., 180.])]).unwrap();
    e.set_transition(1, Transition { kind: Kind::Morph(By::Object), dir: Direction::Left, ms: 1000 }).unwrap();
    let v = made(&e, &film(GIF, vec![0, 1]), &d);
    // How far to the right the square begins in each frame.
    let at: Vec<Option<u32>> = v.iter().map(|f| (0..160).find(|x| { let p = f.0.get_pixel(*x, 45).0; p[0] > 180 && p[1] < 90 })).collect();
    let on: Vec<u32> = at.iter().flatten().copied().collect();
    assert!(at[0].is_none() && on[0].abs_diff(10) < 2 && on.last().unwrap().abs_diff(120) < 2, "{at:?}");
    assert!(on.windows(2).all(|w| w[0] <= w[1]) && on.iter().filter(|x| (20..110).contains(*x)).count() >= 4, "{at:?}");
}

/// A clip that is only seen while it plays: here a video leaves its first frame, and a sound nothing.
#[test]
fn a_video_leaves_its_poster() {
    use presentation::edit::{MediaPlay, MediaStart};
    let d = testdir::TempDir::new("film-poster");
    std::fs::create_dir_all(d.path()).unwrap();
    for (mime, ext, seen) in [("video/mp4", "mp4", true), ("audio/mpeg", "mp3", false)] {
        let mut e = Editor::blank();
        e.set_background(0, Background::Color(0x102030)).unwrap();
        let png = render::image_write::png(&[0xF0, 0x20, 0x10].repeat(64 * 36), 64, 36, image::ExtendedColorType::Rgb8).unwrap();
        let id = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), ext, mime, "a", png, (640., 360.)).unwrap();
        e.set_media_play(0, id, &MediaPlay { start: MediaStart::Auto, hide: true, ..Default::default() }).unwrap();
        let v = made(&e, &film(GIF, vec![0]), &d);
        let p = v[0].0.get_pixel(80, 45).0;
        assert_eq!(p[0] > 200, seen, "{mime}: {p:?}");
    }
}
#[test]
fn a_video_goes_as_it_was_recorded() {
    use presentation::edit::{Recorded, Voice};
    let d = testdir::TempDir::new("film-video");
    std::fs::create_dir_all(d.path()).unwrap();
    let (mut e, id) = deck();
    e.set_effect(0, &[id], Some((Effect::Appear, false))).unwrap();
    let wav = crate::recorder::wav(&vec![500; crate::recorder::RATE as usize]);
    let icon = b"\x89PNG\r\n\x1a\n".to_vec();
    e.set_recorded(0, &Recorded { ms: 2000, clicks: vec![500], voice: Some(Voice { wav, icon }) }).unwrap();
    let path = d.path().join("a.mp4");
    let make = |voice: bool, timings: bool| {
        let f = Film { timings, ..film(As::Video { rate: 10, voice, webm: false }, vec![1, 0, 2]) };
        assert_eq!(run(e.fork().unwrap(), &f, &path, &Arc::new(AtomicBool::new(false)), &|_, _| {}), Ok(0));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        crate::movie::tests::read(&path)
    };
    let colors = |n: u64| [(10, "802010".to_string()), (n, "204060".to_string()), (10, "108020".to_string())];
    let (frames, sounds) = make(true, true);
    assert_eq!(frames, colors(20));
    let heard: u64 = sounds.iter().filter(|s| s.1 == 500).map(|s| s.0).sum();
    assert_eq!((sounds.iter().map(|s| s.0).sum::<u64>(), sounds[0].1), (4 * 48_000, 0));
    assert!((43_000..=60_000).contains(&heard), "{sounds:?}");
    // Without the voice there is no sound at all; without its times, a second before the click and another one after it.
    assert_eq!(make(false, true), (colors(20).to_vec(), vec![]));
    assert_eq!(make(false, false).0, colors(20));
}
/// Without an encoder it says which one is missing; too long, it does not begin. Neither leaves anything.
#[test]
fn a_video_that_cannot_be() {
    let d = testdir::TempDir::new("film-none");
    std::fs::create_dir_all(d.path()).unwrap();
    let (mut e, _) = deck();
    let go = |e: &Editor, name: &str, stop: &Arc<AtomicBool>| run(e.fork().unwrap(), &film(As::Video { rate: 10, voice: true, webm: false }, vec![0, 1]), &d.path().join(name), stop, &|k, _| if name == "stop.mp4" { stop.store(k == 2, Relaxed) });
    let never = Arc::new(AtomicBool::new(false));
    assert!(go(&e, "none.mp4", &never).unwrap_err().contains("H.264"));
    assert_eq!(go(&e, "stop.mp4", &Arc::new(AtomicBool::new(false))), Err(STOPPED.to_string()));
    for k in 0..2 {
        e.set_recorded(k, &presentation::edit::Recorded { ms: 3_600_000, clicks: vec![], voice: None }).unwrap();
    }
    let long = Film { slides: vec![0; 5], ..film(As::Video { rate: 10, voice: false, webm: false }, vec![0]) };
    assert_eq!(run(e.fork().unwrap(), &long, &d.path().join("long.mp4"), &never, &|_, _| {}), Err(movie::TOO_LONG.to_string()));
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}
/// A narration of PowerPoint may be an MP4: its file is not the one of the video that is being written.
#[test]
fn a_sound_does_not_take_the_place_of_the_video() {
    let path = Path::new("/a/show.mp4");
    let video = beside(path, "mp4");
    for part in ["ppt/media/media1.mp4", "ppt/media/media1.m4a", "ppt/media/x", "ppt/media/a.../b"] {
        let sound = sound_beside(path, part);
        assert!(sound != video && sound != path && sound.parent() == video.parent(), "{sound:?}");
    }
    assert_eq!(sound_beside(path, "ppt/media/media1.m4a").extension().unwrap(), "m4a");
}
/// However many there are in a slide, and whatever each one lasts.
#[test]
fn the_sounds_of_a_slide_have_a_limit() {
    let read = std::cell::Cell::new(0);
    let many = (0..1000).map(|_| {
        read.set(read.get() + 1);
        Sound { hz: 48_000, samples: vec![1; 40] }
    });
    let v = within(many, 100);
    assert_eq!(v.iter().map(|s| s.samples.len()).collect::<Vec<_>>(), [40, 40, 20]);
    // The rest are not even read.
    assert_eq!(read.get(), 3);
}
/// A narration that was cut, or that comes and goes.
#[test]
fn a_sound_is_cut_and_fades() {
    let m = presentation::edit::MediaSound { volume: 1., mute: false, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) };
    let made = |m| cut_and_faded(Sound { hz: 1000, samples: vec![100; 1000] }, &m).samples;
    assert_eq!(made(m), [100; 1000]);
    assert_eq!(made(presentation::edit::MediaSound { from: 100, to: Some(400), ..m }).len(), 300);
    assert_eq!(made(presentation::edit::MediaSound { from: 100, cut: 300, ..m }).len(), 600);
    let v = made(presentation::edit::MediaSound { fade: (100, 200), ..m });
    assert_eq!([v[0], v[50], v[100], v[799], v[899], v[999]], [0, 50, 100, 100, 50, 0]);
    // As loud as a video would be.
    assert_eq!(made(presentation::edit::MediaSound { volume: 0.5, ..m })[9], 12);
    assert_eq!(made(presentation::edit::MediaSound { mute: true, ..m }), [0; 1000]);
    // More than there is of it.
    assert!(made(presentation::edit::MediaSound { from: 5000, cut: u32::MAX, fade: (u32::MAX, u32::MAX), ..m }).is_empty());
    assert_eq!(made(presentation::edit::MediaSound { fade: (u32::MAX, u32::MAX), ..m }).len(), 1000);
}
