use super::*;
use crate::ui::tests::Bench;
use presentation::animation::Start;
use presentation::edit::{Editor, MediaPlay, ALL_SLIDES};

use std::sync::atomic::Ordering::Relaxed;

const SONG: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00 a song";
const FILM: &[u8] = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";

/// A deck of three slides with a song and a film on the first one, and its show.
fn show(prepare: impl FnOnce(&mut Editor, u32, u32)) -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let png = render::image_write::png(&[200; 12], 2, 2, image::ExtendedColorType::Rgb8).unwrap();
    let song = e.insert_media(0, SONG.to_vec(), "mp3", "audio/mpeg", "song.mp3", png.clone(), (60., 60.)).unwrap();
    let film = e.insert_media(0, FILM.to_vec(), "mp4", "video/mp4", "film.mp4", png, (60., 60.)).unwrap();
    e.set_boxes(0, &[(song, [100., 100., 60., 60.]), (film, [300., 100., 60., 60.])]).unwrap();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    prepare(e, song, film);
    b.app.slides().unwrap().go_to(0).unwrap();
    b.paint();
    b.app.key(Key::F5, Mods::default(), Some(""));
    b.paint();
    b
}
fn next(b: &mut Bench) {
    b.app.key(Key::Right, Mods::default(), Some(""));
    b.paint();
}
fn voices(b: &mut Bench) -> Vec<(bool, u32)> {
    b.app.show.as_ref().unwrap().sound.voices.iter().map(|v| (v.looping, v.slides)).collect()
}
/// Files the window would open.
fn opened(b: &mut Bench) -> Vec<String> {
    std::iter::from_fn(|| match b.app.show_command() {
        Some(WindowCommand::OpenExternal(f)) => Some(f),
        _ => None,
    }).collect()
}
/// A click on the middle of a clip.
fn click(b: &mut Bench, x: f32, y: f32) -> Option<WindowCommand> {
    let (w, h) = b.app.show.as_ref().unwrap().size;
    let (sw, sh) = b.app.show_view().unwrap().size_of(0);
    let s = (w / sw).min(h / sh);
    b.app.show_click((w - sw * s) / 2. + x * s, (h - sh * s) / 2. + y * s)
}

#[test]
fn a_song_starts_by_itself_and_goes_on() {
    let mut b = show(|e, song, _| {
        e.set_media_play(0, song, &MediaPlay { start: MediaStart::Auto, looping: true, slides: 2, hide: true }).unwrap();
    });
    b.paint();
    assert_eq!(voices(&mut b), [(true, 2)]);
    assert!(opened(&mut b).is_empty(), "a sound needs no window");
    // It is not seen, and a click where it is goes on.
    let marks = |b: &mut Bench| {
        let mut o = vec![];
        b.app.media_overlay(&mut o);
        o.iter().filter(|c| matches!(c, Command::Polygon { points, .. } if points.len() == 24)).count()
    };
    assert_eq!(marks(&mut b), 1, "only the film");
    click(&mut b, 130., 130.);
    b.paint();
    assert_eq!((b.app.show.as_ref().unwrap().i, voices(&mut b)), (1, vec![(true, 1)]));
    next(&mut b);
    assert!(voices(&mut b).is_empty(), "two slides, no more");
}

#[test]
fn until_the_end_of_the_show_or_only_on_its_slide() {
    for (slides, left) in [(1, 0), (ALL_SLIDES, 1)] {
        let mut b = show(|e, song, _| e.set_media_play(0, song, &MediaPlay { start: MediaStart::Auto, slides, ..Default::default() }).unwrap());
        b.paint();
        assert_eq!(voices(&mut b).len(), 1);
        next(&mut b);
        next(&mut b);
        assert_eq!(voices(&mut b).len(), left);
        b.app.end_show();
        assert!(b.app.show.is_none());
    }
}

#[test]
fn a_film_after_an_effect_and_a_song_on_its_click() {
    let mut b = show(|e, song, film| {
        let shape = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
        e.set_effect(0, &[shape], Some((Effect::Appear, false))).unwrap();
        e.set_media_play(0, film, &MediaPlay { start: MediaStart::Effect(Start::AfterPrevious), ..Default::default() }).unwrap();
        e.set_media_play(0, song, &MediaPlay { start: MediaStart::Effect(Start::Click), ..Default::default() }).unwrap();
    });
    assert!(opened(&mut b).is_empty() && voices(&mut b).is_empty());
    next(&mut b);
    // The appearance takes a millisecond.
    let t = b.app.show_next_tick();
    assert!(t.is_some());
    std::thread::sleep(Duration::from_millis(5));
    b.paint();
    let f = opened(&mut b);
    assert_eq!(f.len(), 1);
    assert_eq!(std::fs::read(&f[0]).unwrap(), FILM);
    next(&mut b);
    assert_eq!((voices(&mut b), b.app.show.as_ref().unwrap().i), (vec![(false, 1)], 0));
    next(&mut b);
    assert_eq!((voices(&mut b).len(), b.app.show.as_ref().unwrap().i), (0, 1));
}

#[test]
fn clicks_on_the_clips() {
    let mut b = show(|_, _, _| {});
    assert!(click(&mut b, 130., 130.).is_none());
    assert_eq!(voices(&mut b).len(), 1);
    click(&mut b, 130., 130.);
    assert!(voices(&mut b).is_empty(), "another click stops it");
    assert!(matches!(click(&mut b, 330., 130.), Some(WindowCommand::OpenExternal(f)) if f.ends_with(".mp4")));
    assert_eq!(b.app.show.as_ref().unwrap().i, 0);
    // Under a black screen there is nothing to click.
    b.app.show_cmd(ShowCmd::Black);
    click(&mut b, 130., 130.);
    assert!(voices(&mut b).is_empty() && b.app.show.as_ref().unwrap().screen.is_none());
}

#[test]
fn a_button_plays_the_same_clip_again() {
    let mut b = show(|e, song, _| {
        let button = e.insert_shape(0, 0, [10., 300., 50., 50.]).unwrap();
        e.set_media_play(0, song, &MediaPlay { start: MediaStart::Effect(Start::Click), hide: true, ..Default::default() }).unwrap();
        e.set_animation_trigger(0, 0, Some(button)).unwrap();
    });
    for _ in 0..3 {
        b.app.show.as_mut().unwrap().sound.voices.clear();
        click(&mut b, 35., 325.);
        b.paint();
        assert_eq!((voices(&mut b).len(), b.app.show.as_ref().unwrap().i), (1, 0));
    }
}

#[test]
fn what_is_no_media_is_not_played() {
    let mut b = show(|e, _, _| {
        // Another program may have put anything there, with any name.
        for (ext, mime) in [("mp3", "audio/mpeg"), ("mp4", "video/mp4")] {
            let id = e.insert_media(0, b"#!/bin/sh\nrm -rf ~\n".to_vec(), ext, mime, "a", b"\x89PNG\r\n\x1a\n".to_vec(), (60., 60.)).unwrap();
            e.set_media_play(0, id, &MediaPlay { start: MediaStart::Auto, ..Default::default() }).unwrap();
        }
    });
    b.paint();
    assert!(voices(&mut b).is_empty() && opened(&mut b).is_empty());
}

// ---------- Files of others ----------

/// A deck where a file made by somebody else starts clips by itself, and its show with what it
/// would start counted.
fn hostile(slides: usize, prepare: impl Fn(&mut Editor, usize)) -> (Bench, Arc<sound::Fake>) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    for i in 1..slides {
        e.new_slide(Some(i - 1), 1).unwrap();
    }
    for i in 0..slides {
        prepare(e, i);
    }
    b.app.make(Action::Present);
    let fake = Arc::new(sound::Fake::default());
    b.app.show.as_mut().unwrap().sound.fake = Some(fake.clone());
    (b, fake)
}
fn put(e: &mut Editor, i: usize, n: usize, ext: &str, play: &MediaPlay) {
    let (mut data, mime) = match ext {
        "mid" => (b"MThd".to_vec(), "audio/midi"),
        "mp3" => (b"ID3\x04".to_vec(), "audio/mpeg"),
        "wav" => (b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec(), "audio/wav"),
        _ => (FILM.to_vec(), "video/mp4"),
    };
    data.extend(format!("{i}-{n}").bytes());
    let id = e.insert_media(i, data, ext, mime, "x", b"\x89PNG\r\n\x1a\n".to_vec(), (60., 60.)).unwrap();
    e.set_media_play(i, id, play).unwrap();
}
/// Lets the show run by itself for a while. Files it asks to open.
fn run(b: &mut Bench, d: Duration) -> usize {
    let t = Instant::now();
    let mut n = 0;
    let mut px = vec![0; 160 * 90];
    let mut frames = 0;
    // Also some frames, however slow the machine is.
    while t.elapsed() < d || frames < 40 {
        frames += 1;
        b.app.paint_show(&mut Canvas::new(&mut px, 160, 90), 160, 90, 1.);
        n += opened(b).len();
        std::thread::sleep(Duration::from_millis(5));
    }
    n
}
const AUTO: MediaPlay = MediaPlay { start: MediaStart::Auto, looping: false, slides: 1, hide: false };

#[test]
fn hundreds_of_sounds_do_not_open_hundreds_of_programs() {
    let (mut b, fake) = hostile(1, |e, i| (0..500).for_each(|n| put(e, i, n, "mid", &AUTO)));
    let n = run(&mut b, Duration::from_millis(1500));
    let (started, opened) = (fake.started.load(Relaxed), n);
    assert!(opened <= 4 && started <= 32, "{opened} opened, {started} started");
    assert!(opened > 0, "but some are: {started} started, {:?}", b.app.tabs[0].note);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some(TOO_MANY));
    // Told once.
    b.app.tabs[0].note = None;
    b.app.show.as_mut().unwrap().media.excess = true;
    run(&mut b, Duration::from_millis(20));
    assert_eq!(b.app.tabs[0].note, None);
}
#[test]
fn slides_that_go_on_by_themselves_do_not_open_a_film_each() {
    let (mut b, fake) = hostile(100, |e, i| {
        put(e, i, 0, "mp4", &AUTO);
        e.set_advance(&[i], Some(0)).unwrap();
    });
    let n = run(&mut b, Duration::from_millis(3000));
    assert_eq!(fake.started.load(Relaxed), 0);
    let at = b.app.show.as_ref().unwrap().i;
    assert!(at > 20, "the show goes on: {at}");
    assert!((1..=16).contains(&n), "{n} opened in {at} slides");
}
#[test]
fn an_empty_sound_does_not_loop() {
    let (mut b, fake) = hostile(1, |e, i| put(e, i, 0, "wav", &MediaPlay { looping: true, slides: ALL_SLIDES, ..AUTO }));
    run(&mut b, Duration::from_millis(1000));
    let n = fake.started.load(Relaxed);
    assert_eq!(n, 1, "{n} programs in a second");
}
/// What the programs of the system cannot do goes to the player of the videos, which repeats it by itself;
/// and a kind of sound that it does not know is played whole.
#[test]
fn a_sound_that_is_cut_and_fades_goes_to_the_player() {
    use presentation::edit::MediaCut;
    let (mut b, fake) = hostile(1, |e, i| {
        for (n, ext) in ["wav", "mid", "mp3"].into_iter().enumerate() {
            put(e, i, n, ext, &MediaPlay { looping: true, ..AUTO });
            let id = e.media(i)[n].shape;
            if ext != "mp3" {
                e.set_media_cut(i, id, &MediaCut { start: 100, end: 50, fade: (30, 40) }).unwrap();
            }
        }
    });
    run(&mut b, Duration::from_millis(300));
    let v = fake.own.lock().unwrap().clone();
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v.iter().all(|o| (o.from, o.cut, o.fade, o.looping, o.volume, o.mute) == (100, 50, (30, 40), true, 1., false)), "{v:?}");
    // Those two, the second one again without the player, and the whole one.
    assert_eq!(fake.started.load(Relaxed), 4);
}
/// Whoever clicks on a clip gets it, however many were opened before.
#[test]
fn a_clicked_clip_is_always_opened() {
    let (mut b, _fake) = hostile(1, |e, i| {
        (0..6).for_each(|n| put(e, i, n, "mp4", &AUTO));
        put(e, i, 6, "mid", &MediaPlay::default());
    });
    assert_eq!(run(&mut b, Duration::from_millis(100)), 4);
    let (w, h) = b.app.show.as_ref().unwrap().size;
    // The last one is on top, in the middle.
    for _ in 0..6 {
        assert!(b.app.show_click(w / 2., h / 2.).is_none());
        assert_eq!(run(&mut b, Duration::from_millis(150)), 1);
    }
}
#[test]
fn the_same_sound_many_times_at_once_is_once() {
    let mut m = Media::default();
    let a = Animation { id: 7, effect: Effect::Media(Call::Play), output: false, start: Start::AfterPrevious, phase: 0, ini_ms: 0, dur_ms: 1, para: None, after: None, node: 0 };
    m.ask(0, &vec![a; 500]);
    assert_eq!((m.due.len(), m.excess), (1, false));
}
/// Windows only lets the thread that started a sound close it.
#[test]
fn a_sound_is_closed_by_its_own_thread() {
    let (mut b, fake) = hostile(1, |e, i| ["wav", "mid", "mp3"].iter().enumerate().for_each(|(n, x)| put(e, i, n, x, &AUTO)));
    run(&mut b, Duration::from_millis(300));
    // The first two have ended; the last one is stopped with the show.
    b.app.show = None;
    let t = Instant::now();
    while fake.closed.load(Relaxed) < 3 && t.elapsed().as_secs() < 20 {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((fake.started.load(Relaxed), fake.closed.load(Relaxed)), (3, 3));
}

// ---------- The files taken out of the document ----------

/// However the show ends, its files go; the one that another program has stays, and so do those of
/// the show of another window.
#[test]
fn the_files_of_a_show_go_with_it() {
    let ends: [(&str, fn(&mut Bench)); 4] = [
        ("Esc", |b| drop(b.app.end_show())),
        ("its document is closed", |b| b.app.close(0)),
        ("its window is closed", |b| b.app.close_down()),
        ("the program ends", |b| {
            use crate::window::Screen;
            b.app.finish(true);
            b.app.flush();
        }),
    ];
    let (mut other, _fake) = hostile(1, |e, i| put(e, i, 7, "mp3", &AUTO));
    run(&mut other, Duration::from_millis(20));
    let theirs = other.app.show.as_ref().unwrap().sound.voices[0].file.clone();
    for (how, end) in ends {
        let mut b = show(|e, song, _| e.set_media_play(0, song, &MediaPlay { start: MediaStart::Auto, looping: true, slides: ALL_SLIDES, hide: false }).unwrap());
        b.paint();
        let song = b.app.show.as_ref().unwrap().sound.voices[0].file.clone();
        let Some(WindowCommand::OpenExternal(film)) = click(&mut b, 330., 130.) else { panic!("{how}") };
        let folder = std::path::Path::new(&song).parent().unwrap().to_path_buf();
        assert!(std::path::Path::new(&song).exists() && !std::path::Path::new(&film).starts_with(&folder), "{how}");
        end(&mut b);
        assert!(b.app.show.is_none() && !folder.exists(), "{how}");
        assert_eq!(std::fs::read(&film).unwrap(), FILM, "{how}");
        assert_eq!(std::fs::read(&theirs).unwrap(), b"ID3\x040-7", "{how}");
    }
}
