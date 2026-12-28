use super::super::export::{run, As, Film, Made};
use super::*;
use crate::movie::reel::tests::film;
use presentation::animation::Start;
use presentation::edit::{Background, MediaCut, MediaStart};

/// A slide of one colour, and another one after it.
fn deck() -> Editor {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 6).unwrap();
    e.new_slide(Some(1), 6).unwrap();
    for (k, c) in [0x204060, 0x802010, 0x108020].into_iter().enumerate() {
        e.set_background(k, Background::Color(c)).unwrap();
    }
    e
}
/// A clip that takes all of its slide, with a green poster.
fn clip(e: &mut Editor, k: usize, video: bool, what: &str, how: MediaPlay) -> u32 {
    let png = render::image_write::png(&[0, 0xC0, 0].repeat(64 * 36), 64, 36, image::ExtendedColorType::Rgb8).unwrap();
    let (ext, mime) = if video { ("mp4", "video/mp4") } else { ("m4a", "audio/mp4") };
    let id = e.insert_media(k, film(what), ext, mime, "a clip", png, (640., 360.)).unwrap();
    let (w, h) = e.sizes();
    e.set_boxes(k, &[(id, [0., 0., w, h])]).unwrap();
    e.set_media_play(k, id, &how).unwrap();
    id
}
fn auto() -> MediaPlay {
    MediaPlay { start: MediaStart::Auto, ..Default::default() }
}
const TEN: Film = Film { to: As::Video { rate: 10, voice: true, webm: false }, slides: vec![], width: 160, hold: 500, timings: true, transitions: true };
/// The colours of the corner with how many frames each, and what is heard with how many samples.
type Seen = (Vec<(u64, String)>, Vec<(i16, usize)>, Made);
fn made(e: &Editor, f: &Film) -> Seen {
    let d = testdir::TempDir::new("reels");
    std::fs::create_dir_all(d.path()).unwrap();
    let path = d.path().join("a.mp4");
    let m = run(e.fork().unwrap(), f, &path, &Arc::new(AtomicBool::new(false)), &|_, _| {}).unwrap();
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    let mut heard: Vec<(i16, usize)> = vec![];
    for s in crate::movie::tests::heard(&path) {
        match heard.last_mut() {
            Some(l) if l.0 == s => l.1 += 1,
            _ => heard.push((s, 1)),
        }
    }
    (crate::movie::tests::read(&path).0, heard, m)
}
fn slides(v: &[usize]) -> Film {
    Film { slides: v.to_vec(), ..TEN }
}
/// Frames of the film, one each, from one to another one.
fn frames(v: std::ops::Range<u32>) -> Vec<(u64, String)> {
    v.map(|n| (1, format!("{:06X}", 0x400000 + n))).collect()
}

#[test]
fn a_film_moves_is_heard_and_holds_its_slide() {
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,10,1000 tone=500,1000", auto());
    let (seen, heard, m) = made(&e, &slides(&[1, 0, 2]));
    // Half a second each of the others; the film, all of it.
    let all: Vec<_> = [vec![(5, "802010".into())], frames(0..10), vec![(5, "108020".into())]].concat();
    assert_eq!((seen, m), (all, Made::default()));
    // And its sound where it is, to the sample.
    assert_eq!(heard, [(0, 24_000), (500, 48_000), (0, 24_000)]);
}
#[test]
fn what_the_file_says_of_its_length_is_not_believed() {
    for says in [0, 100, 90_000_000] {
        let mut e = deck();
        clip(&mut e, 0, true, &format!("film=100,10,{says}"), auto());
        assert_eq!(made(&e, &slides(&[0, 2])).0.len(), 11, "{says}");
    }
}
#[test]
fn a_part_of_it_again_and_again() {
    let mut e = deck();
    let id = clip(&mut e, 0, true, "film=100,10,1000 tone=500,1000", MediaPlay { looping: true, ..auto() });
    e.set_media_cut(0, id, &MediaCut { start: 200, end: 500, fade: (0, 0) }).unwrap();
    let (seen, heard, _) = made(&e, &Film { hold: 700, ..slides(&[0, 2]) });
    assert_eq!(seen, [frames(2..5), frames(2..5), frames(2..3), vec![(7, "108020".into())]].concat());
    // It ends with its slide.
    assert_eq!(heard, [(500, 33_600), (0, 33_600)]);
    // Once, it stays at its end.
    e.set_media_play(0, id, &auto()).unwrap();
    let (seen, heard, _) = made(&e, &slides(&[0]));
    assert_eq!(seen, [frames(2..4), vec![(3, "400004".into())]].concat());
    assert_eq!(heard, [(500, 14_400), (0, 9_600)]);
}
#[test]
fn with_a_click_hidden_until_then_and_after() {
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,3,300", MediaPlay { start: MediaStart::Effect(Start::Click), hide: true, ..Default::default() });
    let (seen, ..) = made(&e, &slides(&[0]));
    assert_eq!(seen, [vec![(5, "204060".into())], frames(0..3), vec![(2, "204060".into())]].concat());
    // Nobody clicks on one that only waits for that: it has its turn, at once if there is nothing else.
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,3,300", MediaPlay::default());
    let (seen, ..) = made(&e, &slides(&[0]));
    assert_eq!(seen, [frames(0..2), vec![(3, "400002".into())]].concat());
}
/// A group with the film, that takes all of the slide, and a bar on its left half.
fn in_a_group(e: &mut Editor, what: &str, how: MediaPlay) -> u32 {
    let film = clip(e, 0, true, what, how);
    let (w, h) = e.sizes();
    let bar = e.insert_shape(0, 0, [0., 0., w / 4., h]).unwrap();
    e.set_fill(0, &[bar], &presentation::FillLook::Solid(0xE0E0E0), 0.).unwrap();
    e.group_shapes(0, &[(film, [0., 0., w, h]), (bar, [0., 0., w / 4., h])]).unwrap()
}
#[test]
fn a_film_inside_a_group() {
    let bar = |n: u64| vec![(n, "E0E0E0".to_string())];
    // As it is, the bar is over its corner; turned round, the film is there.
    for turned in [false, true] {
        let mut e = deck();
        let g = in_a_group(&mut e, "film=100,10,1000 tone=500,1000", auto());
        let (w, h) = e.sizes();
        if turned {
            e.rotate_shapes(0, &[(g, [0., 0., w, h], 180.)]).unwrap();
        }
        let (seen, heard, m) = made(&e, &slides(&[0, 1]));
        assert_eq!((seen, m), ([if turned { frames(0..10) } else { bar(10) }, vec![(5, "802010".into())]].concat(), Made::default()), "{turned}");
        assert_eq!(heard, [(500, 48_000), (0, 24_000)]);
    }
    // Its group comes in with a click, and then the film plays by itself.
    let mut e = deck();
    let g = in_a_group(&mut e, "film=100,3,300", MediaPlay { start: MediaStart::Effect(Start::Click), ..Default::default() });
    let (w, h) = e.sizes();
    e.rotate_shapes(0, &[(g, [0., 0., w, h], 180.)]).unwrap();
    e.set_effect(0, &[g], Some((Effect::Appear, false))).unwrap();
    let n = e.effects(0).len();
    assert_eq!(n, 2, "{:?}", e.effects(0));
    let (seen, _, m) = made(&e, &slides(&[0]));
    assert_eq!(m, Made::default());
    assert_eq!(seen.iter().map(|s| s.0).sum::<u64>(), 3 + 5 + 5 + 2, "{seen:?}");
    assert_eq!((&*seen[0].1, &*seen.last().unwrap().1), ("204060", "400002"), "{seen:?}");
}
#[test]
fn a_sound_goes_on_over_the_next_slides() {
    let mut e = deck();
    clip(&mut e, 0, false, "tone=300,60000", MediaPlay { slides: 2, hide: true, ..auto() });
    let (seen, heard, _) = made(&e, &slides(&[0, 1, 2]));
    assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [5, 5, 5]);
    assert_eq!(heard, [(300, 48_000), (0, 24_000)]);
}
#[test]
fn volume_silence_and_fades() {
    let mut e = deck();
    let id = clip(&mut e, 0, true, "film=100,10,1000 tone=1000,1000", auto());
    e.set_media_cut(0, id, &MediaCut { start: 0, end: 0, fade: (500, 0) }).unwrap();
    let (seen, heard, _) = made(&e, &slides(&[0]));
    // From black, in light and in sound.
    assert_eq!((&*seen[0].1, &*seen[9].1), ("000000", "400009"));
    assert!(heard[0].0 == 0 && heard.windows(2).all(|w| w[0].0 < w[1].0) && heard.last().unwrap() == &(1000, 24_000), "{:?}", &heard[heard.len() - 3..]);
}
#[test]
fn one_that_cannot_be_read_stays_still_and_it_is_said() {
    for (what, why, sound) in [("odd film", Why::NoDecoder, false), ("nothing", Why::Broken, false), ("film=100,10,1000 odd tone", Why::NoDecoder, true)] {
        let mut e = deck();
        clip(&mut e, 0, true, what, MediaPlay { hide: true, ..auto() });
        let (seen, _, m) = made(&e, &slides(&[0, 1]));
        assert_eq!(m.lost, [Lost { slide: 0, name: "a clip".into(), why, sound }], "{what}");
        if !sound {
            assert_eq!(seen, [(5, "00C000".to_string()), (5, "802010".to_string())]);
        }
    }
    // Broken in the middle: until there.
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,10,1000 breaks", auto());
    let (seen, _, m) = made(&e, &slides(&[0]));
    assert_eq!((&seen[0].1[..], seen.iter().map(|s| s.0).sum::<u64>(), m.lost.len()), ("400000", 5, 1));
}
#[test]
fn as_it_was_recorded() {
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,10,1000", auto());
    e.set_recorded(0, &presentation::edit::Recorded { ms: 400, clicks: vec![100], voice: None }).unwrap();
    assert_eq!(made(&e, &slides(&[0, 1])).0, [frames(0..4), vec![(5, "802010".into())]].concat());
    // A time that nobody recorded waits for the film, as the show does.
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,10,1000", auto());
    e.set_advance(&[0], Some(400)).unwrap();
    assert_eq!(made(&e, &slides(&[0])).0, frames(0..10));
}
#[test]
fn the_sounds_of_transitions_and_effects() {
    let mut e = deck();
    let wav = |v: i16, ms: usize| crate::recorder::wav(&vec![v; crate::recorder::RATE as usize * ms / 1000]);
    e.set_transition_sound(&[1], Some((wav(700, 400), "a".into()))).unwrap();
    let id = e.insert_shape(1, 0, [10., 10., 50., 50.]).unwrap();
    e.set_effect(1, &[id], Some((Effect::Appear, false))).unwrap();
    e.set_animation_sound(1, 0, Some((wav(900, 100), "b".into()))).unwrap();
    let (_, heard, m) = made(&e, &slides(&[0, 1]));
    assert_eq!(m, Made::default());
    let at = |v: i16| heard.iter().filter(|h| h.0 == v).map(|h| h.1).sum::<usize>();
    assert!(at(700).abs_diff(19_200) < 10 && at(900).abs_diff(4_800) < 10, "{heard:?}");
}
#[test]
fn in_a_gif_it_moves_too() {
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,10,1000 tone=5,1000", auto());
    let d = testdir::TempDir::new("reels-gif");
    std::fs::create_dir_all(d.path()).unwrap();
    let path = d.path().join("a.gif");
    let f = Film { to: As::Gif { rate: 10, again: true }, ..slides(&[0, 1]) };
    run(e.fork().unwrap(), &f, &path, &Arc::new(AtomicBool::new(false)), &|_, _| {}).unwrap();
    let g = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(std::fs::read(&path).unwrap())).unwrap();
    let v: Vec<u32> = image::AnimationDecoder::into_frames(g).map(|f| f.unwrap().delay().numer_denom_ms().0).collect();
    assert_eq!(v.iter().sum::<u32>(), 1500, "{v:?}");
}
#[test]
fn cancelled_in_the_middle_of_a_film() {
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,30000,3000000", auto());
    let d = testdir::TempDir::new("reels-stop");
    std::fs::create_dir_all(d.path()).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (s, begun) = (stop.clone(), Instant::now());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        s.store(true, Relaxed);
    });
    assert_eq!(run(e.fork().unwrap(), &slides(&[0]), &d.path().join("a.mp4"), &stop, &|_, _| {}), Err(STOPPED.to_string()));
    assert!(begun.elapsed() < Duration::from_secs(60) && std::fs::read_dir(d.path()).unwrap().count() == 0);
}
#[test]
fn orders_one_after_the_other() {
    let how = MediaPlay::default();
    let heard = MediaSound { volume: 1., mute: false, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) };
    let sound = Some(Arc::new(Sound { hz: 48_000, samples: vec![1; 48_000] }));
    let c = |turns: &[(f64, Call)]| Clip { number: 1, k: 0, shape: 1, name: String::new(), video: false, how, heard, sound: sound.clone(), file: PathBuf::new(), size: (2, 2), reel: None, dead: false, span: None, seen: None, cut: false, turns: turns.to_vec(), px: vec![], of: (0, 0) };
    let v = c(&[(100., Call::Play), (300., Call::Toggle), (900., Call::Toggle)]);
    assert_eq!([v.now(50.), v.now(150.), v.now(500.), v.now(1000.), v.now(1700.)], [Now::Off, Now::Runs(50.), Now::Held(200.), Now::Runs(300.), Now::Ended]);
    assert_eq!(v.follow(f64::MAX).1, [(100., Some(300.), 0.), (900., None, 200.)]);
    // From its beginning again, stopped, and started when it had ended.
    let v = c(&[(0., Call::Play), (500., Call::Play), (600., Call::Stop), (700., Call::Toggle), (2000., Call::Toggle)]);
    assert_eq!([v.now(550.), v.now(650.), v.now(1700.), v.now(2100.)], [Now::Runs(50.), Now::Off, Now::Ended, Now::Runs(100.)]);
}
/// What `f` gives, or a failure if it takes longer than it can.
fn soon<T: Send + 'static>(what: String, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(f()));
    rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("it does not end: {what}"))
}
/// A film that begins by itself that much later.
fn late(delay: u32) -> Editor {
    let mut e = deck();
    clip(&mut e, 0, true, "film=100,2,200", auto());
    let n = e.effects(0)[0].len();
    assert_eq!(n, 1);
    e.set_animation_timing(0, 0, delay, None).unwrap();
    e
}
#[test]
fn a_film_that_begins_between_two_frames() {
    let e = late(310);
    let seen = soon("310 ms".into(), move || made(&e, &Film { to: As::Video { rate: 30, voice: true, webm: false }, hold: 100, ..slides(&[0]) }).0);
    let n: u64 = seen.iter().map(|s| s.0).sum();
    assert!((15..=16).contains(&n) && seen[0].0 >= 9, "{seen:?}");
}
#[test]
fn it_ends_whenever_a_film_begins() {
    for rate in [24, 30, 60] {
        for delay in 0..=100 {
            let e = late(delay);
            let seen = soon(format!("{delay} ms at {rate}"), move || made(&e, &Film { to: As::Video { rate, voice: true, webm: false }, width: 32, hold: 50, ..slides(&[0]) }).0);
            let (n, all) = (seen.iter().map(|s| s.0).sum::<u64>() as f64, (delay + 200) as f64 * rate as f64 / 1000.);
            assert!((n - all).abs() <= 1.5, "{delay} ms at {rate}: {n} frames and not {all}");
        }
    }
}
#[test]
fn played_stopped_and_played_at_once() {
    let mut e = deck();
    let id = clip(&mut e, 0, true, "film=1000,3,3000", MediaPlay::default());
    let mut r = Reels::new(false, &Arc::new(AtomicBool::new(false)));
    r.enter(&mut e, 0, 1., (true, false)).unwrap();
    for (t, call) in [(0., Call::Play), (100., Call::Stop), (200., Call::Play), (400., Call::Stop), (400., Call::Play), (900., Call::Toggle)] {
        r.order(0, id, call, t, None);
    }
    let px = |r: &Reels| r.films.frame(0, id).map(|f| f.px[0] & 0xFF);
    for (t, seen) in [(0., Some(0)), (100., None), (200., Some(0)), (300., Some(0)), (400., Some(0)), (500., Some(0))] {
        r.look(0, t).unwrap();
        assert_eq!(px(&r), seen, "{t}");
    }
}
#[test]
fn no_more_sounds_at_once_than_can_be_mixed() {
    let mut e = Editor::blank();
    let n = 6;
    for k in 0..n {
        e.new_slide(Some(k), 6).unwrap();
        for _ in 0..8 {
            clip(&mut e, k + 1, false, "tone=1,1000", MediaPlay { slides: ALL_SLIDES, looping: true, ..auto() });
        }
    }
    let (_, _, m) = made(&e, &Film { hold: 100, ..slides(&(1..=n).collect::<Vec<_>>()) });
    assert_eq!(m.lost.len(), n * 8 - MAX_CARRIED);
    assert!(m.lost.iter().all(|l| l.why == Why::TooMany && l.sound), "{:?}", m.lost);
}
#[test]
fn a_name_from_a_file_is_short_in_a_message() {
    let mut r = Reels::new(false, &Arc::new(AtomicBool::new(false)));
    r.lose((0, 1), &format!("one\r\n\ttwo \u{202e}{}", "x".repeat(5000)), Why::Broken, false);
    let name = &r.lost[0].name;
    assert!(name.starts_with("one two xxx") && name.chars().count() == 61 && name.ends_with('…'), "{name}");
}
