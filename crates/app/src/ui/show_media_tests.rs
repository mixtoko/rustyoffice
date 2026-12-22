use super::*;
use crate::ui::tests::Bench;
use presentation::animation::Start;
use presentation::edit::{Editor, MediaPlay, ALL_SLIDES};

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
