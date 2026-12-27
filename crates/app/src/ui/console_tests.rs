use super::super::tests::Bench;
use super::*;
use presentation::edit::{MediaPlay, MediaStart};

const SIZE: (usize, usize) = (1280, 720);

/// Three slides, a song on the first one, with the show on its own screen and the console here.
fn console() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let png = render::image_write::png(&[200; 12], 2, 2, image::ExtendedColorType::Rgb8).unwrap();
    let song = e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "song.mp3", png, (60., 60.)).unwrap();
    e.set_boxes(0, &[(song, [100., 100., 60., 60.])]).unwrap();
    e.set_media_play(0, song, &MediaPlay { start: MediaStart::OnIt, ..Default::default() }).unwrap();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    for i in 0..3 {
        e.set_notes(i, &"A long explanation of the slide.\n".repeat(80)).unwrap();
    }
    b.app.make(Action::Present);
    b.app.separate_show(true);
    both(&mut b);
    b
}
/// Paints both screens: the show at its own size.
fn both(b: &mut Bench) -> Vec<u32> {
    b.app.paint_separate(&mut vec![0; 800 * 600], 800, 600, 1.);
    let mut px = vec![0; SIZE.0 * SIZE.1];
    b.app.areas.clear();
    b.app.paint_console(&mut Canvas::new(&mut px, SIZE.0, SIZE.1), SIZE.0, SIZE.1, 1.);
    px
}
/// A point of the slide in view, in points of the slide.
fn at(b: &mut Bench, x: f32, y: f32) -> (f32, f32) {
    let c = b.app.show.as_ref().unwrap().console.slide;
    let (w, h) = b.app.show_view().unwrap().size_of(0);
    (c[0] + x / w * c[2], c[1] + y / h * c[3])
}

#[test]
fn a_click_on_the_slide_is_a_click_on_the_show() {
    let mut b = console();
    let (x, y) = at(&mut b, 130., 130.);
    b.app.console_click(x, y);
    let p = b.app.show.as_ref().unwrap();
    assert_eq!((p.i, p.now().0), (0, 1), "the song plays, and the show stays");
    let (x, y) = at(&mut b, 600., 400.);
    b.app.console_click(x, y);
    assert_eq!(b.app.show.as_ref().unwrap().i, 1);
    // Beside the slide, nothing.
    b.app.console_click(3., 300.);
    assert_eq!(b.app.show.as_ref().unwrap().i, 1);
}
#[test]
fn the_laser_follows_the_pointer_over_the_slide() {
    let mut b = console();
    b.app.show_key(Key::Char('l'), Mods::default());
    let (x, y) = at(&mut b, 480., 270.);
    assert!(b.app.show_window_move(x, y).0);
    let m = b.app.show.as_ref().unwrap().now().1;
    assert!((m.0 - 400.).abs() < 1. && (m.1 - 300.).abs() < 1., "the middle of the other screen: {m:?}");
    b.app.show_window_move(3., 300.);
    assert!(b.app.show.as_ref().unwrap().now().1.0 < 0.);
}
/// Ctrl and the button held are the laser pointer while they last, from the console and on the show.
#[test]
fn the_pointer_held_with_ctrl() {
    let mut b = console();
    let ctrl = Mods { ctrl: true, ..Mods::default() };
    let laser = |b: &mut Bench| {
        let mut px = vec![0; 800 * 600];
        b.app.paint_separate(&mut px, 800, 600, 1.);
        px.iter().any(|c| c & 0xFFFFFF == super::super::slides::LASER)
    };
    let (x, y) = at(&mut b, 480., 270.);
    assert!(!laser(&mut b));
    b.app.press(x, y, ctrl, 1);
    assert!(laser(&mut b) && b.app.show.as_ref().unwrap().i == 0, "it points, and the show does not go on");
    let (x, y) = at(&mut b, 600., 270.);
    assert!(b.app.show_window_move(x, y).0);
    let m = b.app.show.as_ref().unwrap().now().1;
    assert!((m.0 - 500.).abs() < 1. && (m.1 - 300.).abs() < 1., "{m:?}");
    b.app.release(x, y);
    assert!(!laser(&mut b));
    // On the screen of the show.
    b.app.click_separate(300., 200., false, true);
    assert!(b.app.move_separate(320., 210.) && laser(&mut b) && b.app.cursor_hidden());
    b.app.release_separate();
    assert!(!laser(&mut b) && b.app.show.as_ref().unwrap().i == 0);
    // Without Ctrl it is a click, and with the pen it draws.
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    assert_eq!(b.app.show.as_ref().unwrap().i, 1);
    b.app.show_key(Key::Char('p'), ctrl);
    b.app.press(x, y, ctrl, 1);
    assert!(!laser(&mut b) && b.app.show.as_ref().unwrap().extra.ink.busy());
}
#[test]
fn notes_begin_at_their_first_line_on_each_slide() {
    let mut b = console();
    b.app.show.as_mut().unwrap().console.scroll(false, 300.);
    both(&mut b);
    assert_eq!(b.app.show.as_ref().unwrap().console.notes_scroll, 300.);
    b.app.show_key(Key::Right, Mods::default());
    both(&mut b);
    assert_eq!(b.app.show.as_ref().unwrap().console.notes_scroll, 0.);
}
#[test]
fn the_number_typed_is_seen() {
    let mut b = console();
    let before = both(&mut b);
    b.app.show_key(Key::Char('3'), Mods::default());
    let after = both(&mut b);
    let place = |px: &[u32]| (0..56).flat_map(|y| px[y * SIZE.0..y * SIZE.0 + 300].to_vec()).collect::<Vec<_>>();
    assert_ne!(place(&before), place(&after));
    b.app.show_key(Key::Enter, Mods::default());
    assert_eq!(b.app.show.as_ref().unwrap().i, 2);
}
