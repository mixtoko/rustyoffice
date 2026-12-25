use super::*;
use crate::ui::tests::Bench;
use presentation::edit::{Editor, MediaStart, ALL_SLIDES};
use presentation::animation::Effect;

const FILM: &[u8] = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
/// The slides are 960 by 540 points: here a point is a pixel.
const W: usize = 960;
const H: usize = 540;
const RED: u32 = 0xC01020;
const BLUE: u32 = 0x1030C0;
const POSTER: u32 = 0x40A040;
/// The film: from 300, 100 to 460, 190.
const AT: [f32; 4] = [300., 100., 160., 90.];

/// Three slides with a film on the first one, and their show. What its process is told and says is in the test.
fn show(prepare: impl FnOnce(&mut Editor, u32)) -> (Bench, Fakes) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let green: Vec<u8> = [POSTER; 16 * 9].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect();
    let png = render::image_write::png(&green, 16, 9, image::ExtendedColorType::Rgb8).unwrap();
    let film = e.insert_media(0, FILM.to_vec(), "mp4", "video/mp4", "film.mp4", png, (160., 90.)).unwrap();
    e.set_boxes(0, &[(film, AT)]).unwrap();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    prepare(e, film);
    assert_eq!(e.size_of(0), (W as f32, H as f32));
    b.app.make(Action::Present);
    let fakes = Fakes::default();
    b.app.show.as_mut().unwrap().films.fake = Some(fakes.clone());
    paint(&mut b);
    (b, fakes)
}
fn paint(b: &mut Bench) -> Vec<u32> {
    let mut px = vec![0; W * H];
    assert!(b.app.paint_show(&mut Canvas::new(&mut px, W, H), W, H, 1.));
    px
}
fn at(px: &[u32], x: usize, y: usize) -> u32 {
    px[y * W + x] & 0xFFFFFF
}
fn click(b: &mut Bench, x: f32, y: f32) -> Option<WindowCommand> {
    b.app.show_click(x, y)
}
/// The pointer goes off the film, and the controls with it.
fn away(b: &mut Bench) {
    b.app.show_mouse_move(5., 5.);
}
fn key(b: &mut Bench, k: Key) {
    b.app.show_key(k, Mods::default());
}
fn fake(f: &Fakes, i: usize) -> Fake {
    lock(f)[i].0.clone()
}
/// Orders the film has been given since the last time.
fn told(f: &Fakes, i: usize) -> Vec<Order> {
    lock(f)[i].1.try_iter().collect()
}
fn one(w: usize, h: usize, at: u64, c: u32) -> Vec<u8> {
    let mut v = Said::Frame { w, h, at }.write().to_vec();
    (0..w * h).for_each(|_| v.extend(c.to_le_bytes()));
    v
}
fn ready() -> Vec<u8> {
    Said::Ready { length: 10_000, picture: true }.write().to_vec()
}
/// A film clicked on, with a red frame in view.
fn playing(prepare: impl FnOnce(&mut Editor, u32)) -> (Bench, Fakes) {
    let (mut b, f) = show(prepare);
    assert_eq!(click(&mut b, 380., 145.), None);
    fake(&f, 0).says(&[ready(), one(160, 90, 40, RED)].concat());
    told(&f, 0);
    away(&mut b);
    (b, f)
}

#[test]
fn it_plays_in_its_place_with_what_is_over_it_over_it() {
    let (mut b, f) = show(|e, _| {
        let s = e.insert_shape(0, 0, [360., 130., 40., 30.]).unwrap();
        e.set_fill(0, &[s], &presentation::FillLook::Solid(BLUE), 0.).unwrap();
    });
    let before = paint(&mut b);
    // The mark is in the middle of the film: elsewhere, the poster.
    assert_eq!((at(&before, 310, 110), at(&before, 365, 135)), (POSTER, BLUE));
    assert_eq!(click(&mut b, 320., 120.), None, "nothing opens outside");
    away(&mut b);
    let o = fake(&f, 0).1;
    assert_eq!(std::fs::read(&o.file).unwrap(), FILM);
    assert_eq!((o.size, o.looping, o.silent), ((160, 90), false, true));
    // Until its first frame, the poster.
    let px = paint(&mut b);
    assert_eq!(at(&px, 310, 110), POSTER);
    fake(&f, 0).says(&[ready(), one(160, 90, 0, RED)].concat());
    let px = paint(&mut b);
    for (x, y) in [(300, 100), (459, 100), (300, 189), (459, 189), (320, 145), (440, 145)] {
        assert_eq!(at(&px, x, y), RED, "{x},{y}");
    }
    assert_eq!((at(&px, 365, 135), at(&px, 395, 155)), (BLUE, BLUE));
    // The rest of the slide is as it was.
    for y in 0..H {
        for x in (0..W).filter(|x| !(300..460).contains(x) || !(100..190).contains(&y)) {
            assert_eq!(at(&px, x, y), at(&before, x, y), "{x},{y}");
        }
    }
    // Another frame, also of another size.
    fake(&f, 0).says(&one(40, 20, 40, BLUE));
    let px = paint(&mut b);
    assert_eq!((at(&px, 300, 100), at(&px, 459, 189)), (BLUE, BLUE));
    assert_eq!(told(&f, 0), [], "its size was right from the beginning");
}
#[test]
fn cropped_turned_and_on_a_bigger_screen() {
    let (mut b, f) = playing(|e, film| e.set_crop(0, film, [0.5, 0., 0., 0.], AT).unwrap());
    // Left half red and right half blue: only the right one is seen.
    let mut v = Said::Frame { w: 320, h: 90, at: 0 }.write().to_vec();
    (0..320 * 90).for_each(|i| v.extend(if i % 320 < 160 { RED } else { BLUE }.to_le_bytes()));
    fake(&f, 0).says(&v);
    let px = paint(&mut b);
    assert_eq!([(300, 100), (459, 189), (380, 120)].map(|p| at(&px, p.0, p.1)), [BLUE; 3]);
    assert_eq!(told(&f, 0), [Order::Size(320, 90)]);

    let (mut b, f) = playing(|e, film| e.rotate_shapes(0, &[(film, AT, 90.)]).unwrap());
    let mut v = Said::Frame { w: 160, h: 90, at: 0 }.write().to_vec();
    (0..160 * 90).for_each(|i| v.extend(if i % 160 < 80 { RED } else { BLUE }.to_le_bytes()));
    fake(&f, 0).says(&v);
    let px = paint(&mut b);
    // Around 380, 145: 90 wide and 160 high, with its left side up.
    assert_eq!([(380, 80), (380, 210), (345, 75), (415, 215)].map(|p| at(&px, p.0, p.1)), [RED, BLUE, RED, BLUE]);
    assert_ne!(at(&px, 310, 145), RED);
    // A click where it was before it was turned is not on it; one where it is now is.
    assert!(b.app.film_at(310., 145.).is_none() && b.app.film_at(380., 75.).is_some());

    // The show on a screen twice as dense.
    let (mut b, f) = playing(|_, _| {});
    let mut px = vec![0; W * H * 4];
    b.app.paint_show(&mut Canvas::new(&mut px, W * 2, H * 2), W * 2, H * 2, 2.);
    assert_eq!(px[201 * W * 2 + 601] & 0xFFFFFF, RED);
    assert_eq!(told(&f, 0), [Order::Size(320, 180)]);
}
/// One colour takes the place of the picture, in the same pixels and with its line.
#[test]
fn the_hole_is_where_the_picture_was() {
    let (x, y, w, h) = (10.3, 20.6, 50.5, 30.2);
    let data = Arc::new(render::image_write::png(&[90; 12], 2, 2, image::ExtendedColorType::Rgb8).unwrap());
    let corners = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let line = render::Stroke { thickness: 3., color: 0xFF0000, alpha: 1., dash: render::Dash::Solid, cap: Default::default(), join: Default::default() };
    let fig = |stroke, alpha| Command::Figure(render::Figure { contours: vec![(corners.clone(), true)], fill: Some(Paint::Image { data: data.clone(), clip: [0.5, 0., 0., 0.], m: [w, 0., 0., h, x, y], alpha, look: Default::default() }), stroke }.into());
    let paint = |c: &[Command]| {
        let mut px = vec![0xFFFFFF; 80 * 60];
        Painter::default().paint(&mut Canvas::new(&mut px, 80, 60), c, 1., 0., 0.);
        px
    };
    for c in [Command::Image { x, y, w, h, data: data.clone(), clip: [0.5, 0., 0., 0.] }, fig(None, 1.), fig(Some(line), 1.), fig(Some(line), 0.5)] {
        let (dark, m) = with_flat(std::slice::from_ref(&c), [x, y, w, h], false);
        assert!((m[0] - 101.).abs() < 0.01 && (m[4] + 40.2).abs() < 0.01, "{m:?}");
        // Where the picture is seen, and only there, it is another colour.
        for (a, b) in paint(&[c]).iter().zip(paint(&dark)) {
            assert_eq!(a & 0xFFFFFF == 0xFFFFFF, b & 0xFFFFFF == 0xFFFFFF, "{a:x} {b:x}");
            assert_eq!(a & 0xFFFFFF == 0xFF0000, b & 0xFFFFFF == 0xFF0000);
        }
    }
}
#[test]
fn drawn_over_with_the_pen_and_under_a_black_screen() {
    let (mut b, _f) = playing(|_, _| {});
    b.app.pen_cmd(ink::PenCmd::Tool(ink::Tool::Pen));
    click(&mut b, 310., 120.);
    b.app.show_mouse_move(450., 120.);
    b.app.ink_release();
    let px = paint(&mut b);
    assert_ne!(at(&px, 330, 120), RED);
    assert_eq!(at(&px, 330, 150), RED);
    key(&mut b, Key::Char('b'));
    let px = paint(&mut b);
    assert_eq!(at(&px, 330, 150), 0);
}
#[test]
fn it_moves_with_its_effect_while_it_plays() {
    let (mut b, f) = playing(|e, film| {
        let s = e.insert_shape(0, 0, [600., 300., 40., 30.]).unwrap();
        // The film goes away with a click, and the shape comes in with another one.
        e.set_effect(0, &[film], Some((Effect::Fade, true))).unwrap();
        e.set_effect(0, &[s], Some((Effect::Fade, false))).unwrap();
    });
    key(&mut b, Key::Right);
    paint(&mut b);
    b.app.advance_step(250);
    fake(&f, 0).says(&one(160, 90, 80, 0xFFFFFF & !0xFF00));
    let half = at(&paint(&mut b), 330, 120);
    // Magenta over white, half gone: its green is between both.
    assert!(half >> 16 > 0xFC && (half >> 8 & 255) > 20 && (half >> 8 & 255) < 235, "{half:x}");
    b.app.advance_step(5_000);
    assert_eq!(at(&paint(&mut b), 330, 120), 0xFFFFFF);
    // With something else moving, it is where it was, under it or not.
    let (mut b, f) = playing(|e, _| {
        let s = e.insert_shape(0, 0, [360., 130., 40., 30.]).unwrap();
        e.set_effect(0, &[s], Some((Effect::Fade, false))).unwrap();
    });
    key(&mut b, Key::Right);
    paint(&mut b);
    b.app.advance_step(100);
    fake(&f, 0).says(&one(160, 90, 80, BLUE));
    assert_eq!(at(&paint(&mut b), 310, 110), BLUE);
}
#[test]
fn what_cannot_be_played_here_goes_outside_and_a_fallen_one_leaves_its_poster() {
    let (mut b, f) = show(|_, _| {});
    click(&mut b, 380., 145.);
    fake(&f, 0).says(&Said::Unknown.write());
    paint(&mut b);
    assert!(matches!(b.app.show_command(), Some(WindowCommand::OpenExternal(f)) if f.ends_with(".mp4")));
    assert!(b.app.show_command().is_none());
    // The next time it is not even tried.
    assert!(matches!(click(&mut b, 380., 145.), Some(WindowCommand::OpenExternal(_))));
    assert_eq!(lock(&f).len(), 1);

    let (mut b, f) = playing(|_, _| {});
    assert_eq!(at(&paint(&mut b), 310, 110), RED);
    fake(&f, 0).says(b"");
    assert_eq!(at(&paint(&mut b), 310, 110), POSTER);
    assert!(b.app.show_command().is_none() && b.app.show.is_some());
    assert!(matches!(click(&mut b, 380., 145.), Some(WindowCommand::OpenExternal(_))));
    // One that says nonsense is the same.
    let (mut b, f) = playing(|_, _| {});
    listen(&b"what is this? this is no message at all"[..], &fake(&f, 0).0, &|| {});
    assert_eq!(at(&paint(&mut b), 310, 110), POSTER);
}
#[test]
fn one_that_does_not_answer_is_let_go() {
    for (ready, wait) in [(true, SILENCE), (false, OPENING)] {
        let (mut b, f) = playing(|_, _| {});
        paint(&mut b);
        let x = &mut b.app.show.as_mut().unwrap().films.all[0];
        lock(&fake(&f, 0).0).ready = ready;
        if ready { x.heard -= wait + Duration::from_secs(1) } else { x.begun -= wait + Duration::from_secs(1) }
        assert_eq!(at(&paint(&mut b), 310, 110), POSTER);
        assert_eq!(told(&f, 0), []);
        assert!(lock(&f)[0].1.recv().is_err(), "its orders have ended");
    }
}
/// One that takes long to open says so, and one that never does is told of too: nobody is left before a still slide.
#[test]
fn a_film_that_is_not_seen_says_why() {
    let notice = |b: &mut Bench| {
        paint(b);
        let mut o = vec![];
        b.app.film_notice(&mut o);
        o.len()
    };
    let (mut b, f) = show(|_, _| {});
    click(&mut b, 380., 145.);
    assert_eq!(notice(&mut b), 0);
    let begun = |b: &mut Bench, d: Duration| b.app.show.as_mut().unwrap().films.all[0].begun -= d;
    // It is painted again when it is time to say it.
    assert!(b.app.show.as_ref().unwrap().films.next().is_some_and(|t| t < Instant::now() + SLOW + Duration::from_secs(1)));
    begun(&mut b, SLOW);
    assert!(notice(&mut b) > 0);
    // Clicks on it do not make it wait for longer.
    click(&mut b, 380., 145.);
    begun(&mut b, OPENING);
    let slow = notice(&mut b);
    assert!(slow > 0 && b.app.show.as_ref().unwrap().films.all.is_empty());
    b.app.show.as_mut().unwrap().films.fallen = Some(Instant::now() - NOTICE);
    assert_eq!(notice(&mut b), 0);
    assert!(matches!(click(&mut b, 380., 145.), Some(WindowCommand::OpenExternal(_))));
    assert_eq!(lock(&f).len(), 1);
    // One that opens takes it away.
    let (mut b, f) = show(|_, _| {});
    click(&mut b, 380., 145.);
    begun(&mut b, SLOW);
    assert!(notice(&mut b) > 0);
    fake(&f, 0).says(&[ready(), one(160, 90, 40, RED)].concat());
    assert_eq!(notice(&mut b), 0);
}
#[test]
fn it_ends_with_its_slide_or_goes_on_without_being_seen() {
    let gone = |f: &Fakes| {
        told(f, 0);
        matches!(lock(f)[0].1.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected))
    };
    for (slides, ends) in [(1, 1), (2, 2), (ALL_SLIDES, 3)] {
        let (mut b, f) = playing(|e, film| e.set_media_play(0, film, &MediaPlay { slides, ..Default::default() }).unwrap());
        for i in 1..=3 {
            key(&mut b, Key::Right);
            if i == 1 && slides > 1 {
                assert!({ paint(&mut b); told(&f, 0) }.contains(&Order::Show(false)));
            }
            let px = paint(&mut b);
            assert_ne!(at(&px, 310, 110), RED);
            // After the last slide there is a black screen.
            assert_eq!(gone(&f), i >= ends && slides != ALL_SLIDES, "{slides} {i}");
        }
        b.app.end_show();
        assert!(gone(&f), "nothing is left after the show");
    }
}
#[test]
fn its_last_frame_is_in_the_transition() {
    let (mut b, _f) = playing(|e, _| {
        e.set_transition(1, presentation::transition::Transition { kind: presentation::transition::Kind::Fade, ms: 2000, ..Default::default() }).unwrap();
    });
    paint(&mut b);
    key(&mut b, Key::Right);
    let px = paint(&mut b);
    let c = at(&px, 310, 110);
    assert!(c >> 16 > 0xB0 && (c >> 8 & 255) < 0x40, "{c:x}");
    b.app.advance_step(3000);
    paint(&mut b);
    paint(&mut b);
    assert!(b.app.show.as_ref().unwrap().films.all.is_empty());
}
#[test]
fn the_end_of_a_film() {
    // It stays on its last frame, and a click plays it again.
    let (mut b, f) = playing(|_, _| {});
    fake(&f, 0).says(&Said::Ended.write());
    assert_eq!(at(&paint(&mut b), 310, 110), RED);
    click(&mut b, 320., 120.);
    assert_eq!(told(&f, 0), [Order::Seek(0), Order::Play]);
    click(&mut b, 320., 120.);
    click(&mut b, 320., 120.);
    assert_eq!(told(&f, 0), [Order::Pause, Order::Play]);
    assert_eq!(b.app.show.as_ref().unwrap().i, 0);
    // The keys are still those of the show.
    key(&mut b, Key::Char(' '));
    assert_eq!(b.app.show.as_ref().unwrap().i, 1);
}
#[test]
fn a_slide_with_its_time_waits_for_its_film() {
    let (mut b, f) = show(|e, film| {
        e.set_media_play(0, film, &MediaPlay { start: MediaStart::Auto, ..Default::default() }).unwrap();
        e.set_advance(&[0], Some(0)).unwrap();
    });
    for _ in 0..5 {
        paint(&mut b);
    }
    assert_eq!((lock(&f).len(), b.app.show.as_ref().unwrap().i), (1, 0));
    fake(&f, 0).says(&[ready(), one(2, 2, 9, RED), Said::Ended.write().to_vec()].concat());
    for _ in 0..3 {
        paint(&mut b);
    }
    assert_eq!(b.app.show.as_ref().unwrap().i, 1);
}
#[test]
fn one_that_is_hidden_is_seen_while_it_plays() {
    let (mut b, f) = show(|e, film| e.set_media_play(0, film, &MediaPlay { start: MediaStart::Auto, hide: true, ..Default::default() }).unwrap());
    for _ in 0..3 {
        assert_eq!(at(&paint(&mut b), 310, 110), 0xFFFFFF);
    }
    fake(&f, 0).says(&[ready(), one(160, 90, 0, RED)].concat());
    assert_eq!(at(&paint(&mut b), 310, 110), RED);
    fake(&f, 0).says(b"");
    assert_eq!(at(&paint(&mut b), 310, 110), 0xFFFFFF);
}
#[test]
fn the_controls() {
    let (mut b, f) = show(|e, film| e.set_boxes(0, &[(film, [100., 50., 640., 360.])]).unwrap());
    click(&mut b, 400., 200.);
    fake(&f, 0).says(&[ready(), one(640, 360, 2500, RED)].concat());
    paint(&mut b);
    told(&f, 0);
    // Only with the pointer over it.
    b.app.show_mouse_move(20., 20.);
    assert_eq!(at(&paint(&mut b), 400, 380), RED);
    assert!(b.app.show_mouse_move(400., 200.));
    let px = paint(&mut b);
    let bar = b.app.film_bar(false).unwrap().1;
    let mid = |r: Rect, k: f32| (r[0] + r[2] * k, r[1] + r[3] / 2.);
    let track = bar.track.unwrap();
    // A quarter has gone by.
    let (x, y) = mid(track, 0.1);
    assert_eq!(at(&px, x as usize, y as usize), 0xFFFFFF);
    let (x, y) = mid(track, 0.6);
    assert_ne!(at(&px, x as usize, y as usize), 0xFFFFFF);
    // Dragged: it waits, follows the pointer and goes on.
    click(&mut b, x, y);
    b.app.show_mouse_move(track[0] + track[2] * 0.5, 5.);
    b.app.film_release();
    let o = told(&f, 0);
    assert_eq!((o[0], *o.last().unwrap()), (Order::Pause, Order::Play));
    assert!(matches!(o[o.len() - 2], Order::Seek(t) if t.abs_diff(5000) < 30), "{o:?}");
    let (x, y) = mid(bar.play, 0.5);
    click(&mut b, x, y);
    let (x, y) = mid(bar.sound.unwrap(), 0.5);
    click(&mut b, x, y);
    let (x, y) = mid(bar.volume.unwrap(), 0.5);
    click(&mut b, x, y);
    b.app.film_release();
    let o = told(&f, 0);
    assert_eq!(o[0], Order::Pause);
    assert!(o.contains(&Order::Mute(true)) && o[o.len() - 1] == Order::Mute(false));
    assert!(matches!(o[o.len() - 2], Order::Volume(v) if (v - 0.125).abs() < 0.01), "{o:?}");
    assert_eq!(b.app.show.as_ref().unwrap().i, 0, "none of it goes on");
    b.app.show_key(Key::Char('p'), Mods { alt: true, ..Default::default() });
    b.app.show_key(Key::Char('u'), Mods { alt: true, ..Default::default() });
    assert_eq!(told(&f, 0)[0], Order::Play);
    // It goes away by itself, and with the film.
    assert!(b.app.show_next_tick().is_some());
    b.app.show.as_mut().unwrap().films.pointer.as_mut().unwrap().at -= CURSOR_IDLE;
    assert!(b.app.film_bar(false).is_none());
}
/// Whatever the size of the film, what is drawn of the bar fits in it.
#[test]
fn small_bars() {
    for w in [1., 30., 100., 180., 310., 430., 3000.] {
        for u in [1., 3.] {
            let b = Bar::over([10., 20., w, 50.], u);
            for r in [Some(b.play), b.track, b.time, b.sound, b.volume].into_iter().flatten() {
                assert!(r[0] >= b.area[0] - 0.1 && r[0] + r[2] <= b.area[0] + b.area[2] + 0.1 && r[2] > 0., "{w} {u}: {r:?} in {:?}", b.area);
            }
            assert_eq!(b.at(b.play[0] + 1., b.play[1] + 1.), Some(Act::Play));
        }
    }
    assert_eq!([59_999, 61_000, 3_661_000].map(clock), ["0:59", "1:01", "1:01:01"]);
}
#[test]
fn in_the_console_too_with_one_process() {
    let (mut b, f) = playing(|_, _| {});
    b.app.separate_show(true);
    b.app.paint_separate(&mut vec![0; W * H], W, H, 1.);
    let (cw, ch) = (1280, 720);
    let console = |b: &mut Bench| {
        let mut px = vec![0; cw * ch];
        b.app.areas.clear();
        b.app.paint_console(&mut Canvas::new(&mut px, cw, ch), cw, ch, 1.);
        px
    };
    let spot = |b: &Bench, x: f32, y: f32| {
        let c = b.app.show.as_ref().unwrap().console.slide;
        (c[0] + x / W as f32 * c[2], c[1] + y / H as f32 * c[3])
    };
    let px = console(&mut b);
    let (x, y) = spot(&b, 320., 120.);
    let of = |px: &[u32], x: f32, y: f32| px[y as usize * cw + x as usize] & 0xFFFFFF;
    assert_eq!(of(&px, x, y), RED);
    let (ox, oy) = spot(&b, 200., 120.);
    assert_eq!(of(&px, ox, oy), 0xFFFFFF);
    fake(&f, 0).says(&one(160, 90, 80, BLUE));
    let mut sep = vec![0; W * H];
    b.app.paint_separate(&mut sep, W, H, 1.);
    assert_eq!((at(&sep, 320, 120), of(&console(&mut b), x, y)), (BLUE, BLUE));
    // Its bar is only where the pointer is.
    assert!(b.app.show_window_move(x, y).0);
    assert!(b.app.film_bar(true).is_some() && b.app.film_bar(false).is_none());
    console(&mut b);
    told(&f, 0);
    let p = b.app.film_bar(true).unwrap().1.play;
    let (px, py) = spot(&b, p[0] + p[2] / 2., p[1] + p[3] / 2.);
    b.app.console_click(px, py);
    assert_eq!(told(&f, 0), [Order::Pause]);
    assert_eq!(lock(&f).len(), 1);
    // The film stops: the console has its poster again.
    fake(&f, 0).says(b"");
    b.app.paint_separate(&mut sep, W, H, 1.);
    assert_eq!(of(&console(&mut b), x, y), POSTER);
}
#[test]
fn a_few_at_once_and_those_that_are_clicked() {
    let (mut b, f) = show(|e, _| {
        for i in 0..9u8 {
            let id = e.insert_media(0, [FILM, &[i]].concat(), "mp4", "video/mp4", "x", b"\x89PNG\r\n\x1a\n".to_vec(), (60., 60.)).unwrap();
            e.set_boxes(0, &[(id, [100. * i as f32, 400., 60., 60.])]).unwrap();
            e.set_media_play(0, id, &MediaPlay { start: MediaStart::Auto, ..Default::default() }).unwrap();
        }
    });
    for _ in 0..4 {
        paint(&mut b);
        std::thread::sleep(Duration::from_millis(2));
    }
    let alive = |b: &Bench| b.app.show.as_ref().unwrap().films.all.len();
    assert_eq!((lock(&f).len(), alive(&b)), (MAX_FILMS, MAX_FILMS));
    assert!(b.app.show_command().is_none(), "none opens outside");
    click(&mut b, 380., 145.);
    assert_eq!((lock(&f).len(), alive(&b)), (MAX_FILMS + 1, MAX_FILMS));
}
/// A process that takes long to die does not stop the window, and all of them are waited for.
#[cfg(unix)]
#[test]
fn a_process_is_waited_for_without_the_lock() {
    let c = std::process::Command::new("sleep").arg("60").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let pid = c.id() as i32;
    let l = Link { heard: Default::default(), orders: channel().0, child: Arc::new(Mutex::new(Some(c))) };
    // Without its pipes nobody can attend it.
    assert!(l.attend(None, None, channel().1, Arc::new(|_| ())).is_err());
    finish(&l.child);
    assert!(lock(&l.child).is_none());
    // SAFETY: a signal that only asks whether the process is there.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "neither alive nor waiting to be buried");
}

/// The poster has the four corners of the film: whatever is done to them, one is where the other was.
#[test]
fn inside_a_group_turned_flipped_and_cropped() {
    const CORNERS: [u32; 4] = [RED, BLUE, 0x20A0A0, 0xE0D020];
    let corner = |i: usize, w: usize, h: usize| CORNERS[(i % w * 2 / w) + 2 * (i / w * 2 / h)];
    for way in 0..6 {
        let mut group = 0;
        let (mut b, f) = show(|e, film| {
            let px: Vec<u8> = (0..160 * 90).map(|i| corner(i, 160, 90)).flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect();
            e.delete_shapes(0, &[film]).unwrap();
            let png = render::image_write::png(&px, 160, 90, image::ExtendedColorType::Rgb8).unwrap();
            let film = e.insert_media(0, FILM.to_vec(), "mp4", "video/mp4", "film.mp4", png, (160., 90.)).unwrap();
            e.set_boxes(0, &[(film, AT)]).unwrap();
            if way >= 4 {
                e.set_crop(0, film, [0.25, 0., 0., 0.25], AT).unwrap();
            }
            let s = e.insert_shape(0, 0, [500., 100., 40., 90.]).unwrap();
            group = e.group_shapes(0, &[(film, AT), (s, [500., 100., 40., 90.])]).unwrap();
            let all = [300., 100., 240., 90.];
            match way {
                0 => e.rotate_shapes(0, &[(group, all, 90.)]).unwrap(),
                1 => e.flip_shapes(0, &[group], true).unwrap(),
                2 => e.flip_shapes(0, &[group], false).unwrap(),
                3 => {
                    e.flip_shapes(0, &[group], true).unwrap();
                    e.rotate_shapes(0, &[(group, all, 30.)]).unwrap();
                }
                4 => {}
                _ => {
                    e.flip_shapes(0, &[group], true).unwrap();
                    e.rotate_shapes(0, &[(group, all, 90.)]).unwrap();
                }
            }
        });
        let before = paint(&mut b);
        let (c, x, y, w, h) = b.app.clips_shown().remove(0);
        assert_eq!((w.round(), h.round()), (160., 90.), "{way}");
        assert_eq!(click(&mut b, x, y), None);
        away(&mut b);
        let mut v = Said::Frame { w: 160, h: 90, at: 0 }.write().to_vec();
        (0..160 * 90).for_each(|i| v.extend(corner(i, 160, 90).to_le_bytes()));
        fake(&f, 0).says(&[ready(), v].concat());
        let px = paint(&mut b);
        // A point in the middle of each part of it.
        let (sin, cos) = c.turn.to_radians().sin_cos();
        let mut seen = vec![];
        for (u, v) in [(-0.45, -0.4), (0.45, -0.4), (-0.45, 0.4), (0.45, 0.4)] {
            let (dx, dy) = (u * w, v * h);
            let p = ((x + dx * cos - dy * sin) as usize, (y + dx * sin + dy * cos) as usize);
            assert!(CORNERS.contains(&at(&px, p.0, p.1)), "{way} {p:?} {:x}", at(&px, p.0, p.1));
            assert_eq!(at(&px, p.0, p.1), at(&before, p.0, p.1), "{way} {p:?}");
            seen.push(at(&px, p.0, p.1));
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 4, "{way}");
        assert_eq!(b.app.show_view().unwrap().editor.as_mut().unwrap().media(0).len(), 1);
    }
}
#[test]
fn inside_a_group_that_comes_in_with_a_click() {
    let (mut b, f) = show(|e, film| {
        let s = e.insert_shape(0, 0, [360., 130., 40., 30.]).unwrap();
        e.set_fill(0, &[s], &presentation::FillLook::Solid(BLUE), 0.).unwrap();
        let g = e.group_shapes(0, &[(film, AT), (s, [360., 130., 40., 30.])]).unwrap();
        // Twice as big.
        e.set_boxes(0, &[(g, [300., 100., 320., 180.])]).unwrap();
        e.set_effect(0, &[g], Some((Effect::Appear, false))).unwrap();
    });
    assert!(b.app.clips_shown().is_empty(), "its group has not come in");
    b.app.move_show(1);
    let px = paint(&mut b);
    assert_eq!((at(&px, 310, 110), at(&px, 430, 170)), (POSTER, BLUE));
    assert_eq!(click(&mut b, 320., 120.), None);
    away(&mut b);
    fake(&f, 0).says(&[ready(), one(320, 180, 0, RED)].concat());
    let px = paint(&mut b);
    assert_eq!(fake(&f, 0).1.size, (320, 180));
    for (x, y) in [(300, 100), (619, 100), (300, 279), (619, 279)] {
        assert_eq!(at(&px, x, y), RED, "{x},{y}");
    }
    assert_eq!(at(&px, 430, 170), BLUE, "what is over it in the group is still over it");
}
