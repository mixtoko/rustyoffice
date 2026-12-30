use super::super::super::tests::Bench;
use super::*;

/// A red disc in the middle of a pale wall, with a blue square at a corner.
fn photo(w: u32, h: u32) -> Vec<u8> {
    let im = ::image::RgbImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as f32 / w as f32, y as f32 / w as f32);
        ::image::Rgb(if (x - 0.5).hypot(y - 0.25) < 0.15 { [200, 40, 40] } else if x > 0.88 && y < 0.1 { [30, 60, 180] } else { [214, 216, 220] })
    });
    render::image_write::jpeg_of(im.into(), 92).unwrap()
}
/// Until all that was asked for is answered.
fn wait(b: &mut Bench) {
    let asked = |b: &Bench| b.app.shared.board.as_ref().is_some_and(|x| !x.borrow().lines.is_empty());
    b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(..))));
    while asked(b) {
        b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(..))));
    }
    b.paint();
}
/// The colour of a place of the picture in the dialog.
fn seen(b: &Bench, x: f32, y: f32) -> [u8; 4] {
    let im = render::image_read::decode(&b.app.shared.board.as_ref().unwrap().borrow().data).unwrap().into_rgba8();
    im.get_pixel((x * im.width() as f32) as u32, (y * im.height() as f32) as u32).0
}
fn draw(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
    let c = b.app.shared.board.as_ref().unwrap().borrow().place;
    let at = |p: (f32, f32)| (c[0] + p.0 * c[2], c[1] + p.1 * c[3]);
    let ((x, y), (z, w)) = (at(from), at(to));
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to((x + z) / 2., (y + w) / 2.);
    b.app.move_to(z, w);
    b.paint();
    b.app.release(z, w);
}
/// How opaque the middle, the corner with the square and the wall are in the picture that is chosen.
fn opacity(b: &mut Bench) -> [u8; 3] {
    let p = b.app.picture_points().expect("it is still chosen");
    let (w, h) = p.small.dimensions();
    [(0.5, 0.5), (0.95, 0.05), (0.1, 0.8)].map(|(x, y)| p.small.get_pixel((x * w as f32) as u32, (y * h as f32) as u32).0[3])
}
const OPEN: Action = Action::Shared(Cmd::CutOut);

/// With a photo chosen in a new file of each kind.
fn with_photo(new: Action, b: &mut Bench, w: u32, h: u32) {
    b.app.make(new);
    b.paint();
    let d = testdir::TempDir::new("cut-out");
    let f = d.join("a.jpg");
    std::fs::write(&f, photo(w, h)).unwrap();
    let id = b.app.tabs[b.app.current].id;
    b.app.handle_event(Event::Image(id, f));
    b.paint();
    if let Some(View::Word(v)) = b.app.view() {
        let c = v.to_screen(0, v.pages[0].objects[0].bbox);
        b.app.press_layout(c[0] + c[2] / 2., c[1] + c[3] / 2., 1, Mods::default());
        b.app.release(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        b.paint();
    }
}
#[test]
fn the_object_stays_in_every_program_and_it_is_one_step() {
    for new in [Action::NewDocument, Action::New, Action::Impress(crate::ui::impress::Op::NewPresentation)] {
        let mut b = Bench::new();
        with_photo(new, &mut b, 800, 400);
        assert_eq!(opacity(&mut b), [255; 3]);
        b.app.make(OPEN);
        b.paint();
        // Too soon.
        b.key(Key::Enter, false);
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
        wait(&mut b);
        assert!(seen(&b, 0.5, 0.5)[1] < 80, "the object is as it was");
        assert!(seen(&b, 0.1, 0.8)[1] < 140, "the wall is tinted: {:?}", seen(&b, 0.1, 0.8));
        // The square at the corner, with a line over it.
        draw(&mut b, (0.91, 0.05), (0.97, 0.12));
        wait(&mut b);
        assert_eq!(b.app.dialog.as_ref().unwrap().note, None);
        assert!(seen(&b, 0.95, 0.05)[2] > 150 && seen(&b, 0.95, 0.05)[0] < 70);
        b.app.dialog_action(Act::Accept);
        b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(_, _, Reply::Done(_)))));
        assert!(b.app.dialog.is_none() && b.app.shared.board.is_none());
        b.paint();
        assert_eq!(opacity(&mut b), [255, 255, 0], "{new:?}");
        b.app.make(Action::Undo);
        b.paint();
        if let Some(v) = b.app.sheet_view() {
            v.selected = Some(0);
        }
        assert_eq!(opacity(&mut b), [255; 3], "{new:?}");
    }
}
#[test]
fn lines_are_taken_back_and_the_result_is_seen() {
    let mut b = Bench::new();
    with_photo(Action::Impress(crate::ui::impress::Op::NewPresentation), &mut b, 800, 400);
    b.app.make(OPEN);
    b.paint();
    wait(&mut b);
    b.app.dialog_action(Act::Toggle(RESULT));
    wait(&mut b);
    assert_eq!((seen(&b, 0.5, 0.5)[3], seen(&b, 0.95, 0.05)[3]), (255, 0));
    // A line over the object with the other brush.
    b.app.dialog_action(Act::Button(REMOVE));
    b.app.dialog_action(Act::Choose(WIDTH, 2));
    draw(&mut b, (0.45, 0.4), (0.55, 0.6));
    wait(&mut b);
    assert_eq!(seen(&b, 0.5, 0.5)[3], 0);
    // Nothing is left: that is not accepted.
    b.app.dialog_action(Act::Accept);
    b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(_, _, Reply::Done(None)))));
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    b.app.dialog_action(Act::Button(BACK));
    b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(_, _, Reply::Seen { lines: 0, .. }))));
    assert_eq!(seen(&b, 0.5, 0.5)[3], 255);
    // All of them at once; and what was going away stays with the first brush.
    for from in [0.4, 0.5] {
        draw(&mut b, (from, 0.4), (from + 0.1, 0.6));
        wait(&mut b);
    }
    assert_eq!(seen(&b, 0.5, 0.5)[3], 0);
    b.app.dialog_action(Act::Button(RESTART));
    b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(_, _, Reply::Seen { lines: 0, .. }))));
    assert_eq!((seen(&b, 0.5, 0.5)[3], seen(&b, 0.95, 0.05)[3]), (255, 0));
    b.app.dialog_action(Act::Button(KEEP));
    draw(&mut b, (0.91, 0.05), (0.97, 0.12));
    wait(&mut b);
    assert_eq!(seen(&b, 0.95, 0.05)[3], 255);
    b.app.dialog_action(Act::Cancel);
    assert!(b.app.dialog.is_none() && b.app.shared.board.is_none());
    assert_eq!(opacity(&mut b), [255; 3]);
}
#[test]
fn a_photo_of_a_camera_goes_down_to_what_is_seen_and_it_is_said() {
    let mut b = Bench::new();
    with_photo(Action::NewDocument, &mut b, 3000, 1500);
    b.app.make(OPEN);
    b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(_, _, Reply::Seen { smaller: Some([(3000, 1500), (1600, 800)]), .. }))));
    b.app.dialog_action(Act::Accept);
    b.wait_for(|e| matches!(e, Event::Shared(Message::CutOut(_, _, Reply::Done(_)))));
    b.paint();
    assert!(b.app.picture_file().unwrap().data.len() < 400_000);
    // Closing it before it is ready stops it, and what comes late is for nobody.
    b.app.make(OPEN);
    b.app.dialog_action(Act::Cancel);
    b.app.make(OPEN);
    wait(&mut b);
    assert!(b.app.dialog.is_some());
}
