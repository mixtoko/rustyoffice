use super::*;
use crate::recorder::{Open, Source};
use crate::ui::impress::OpX;
use crate::ui::tests::Bench;
use presentation::animation::Effect;

/// A source that gives as many samples as it is asked times, all the same.
struct Voices(i16);
impl Source for Voices {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
        std::thread::sleep(Duration::from_millis(1));
        out.extend([self.0; 240]);
        Ok(())
    }
}
fn voice() -> Open {
    Box::new(|_| Ok(Box::new(Voices(1000))))
}
fn deaf() -> Open {
    Box::new(|_| Err("no hay ningún micrófono"))
}
/// Three slides, the first one with two effects on a click, and the show that records them.
fn show(source: fn() -> Open) -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    for k in 0..2 {
        let s = e.insert_shape(0, 0, [100. + 100. * k as f32, 100., 50., 50.]).unwrap();
        e.set_effect(0, &[s], Some((Effect::Appear, false))).unwrap();
    }
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    b.app.slides().unwrap().go_to(0).unwrap();
    assert!(b.app.make(Action::Impress(Op::Extra(OpX::Record(false)))).is_some());
    rec(&mut b).source = Some(source);
    b.paint();
    b
}
fn rec(b: &mut Bench) -> &mut Recording {
    b.app.recording().unwrap()
}
fn key(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
    b.paint();
}
/// Paints until it counts.
fn heard(b: &mut Bench) {
    let begun = Instant::now();
    while rec(b).running.as_ref().is_some_and(|r| r.since.is_none()) {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        b.paint();
    }
}
/// As if that time had gone by.
fn wait(b: &mut Bench, ms: u64) {
    let r = rec(b).running.as_mut().unwrap();
    r.since = r.since.map(|t| t - Duration::from_millis(ms));
}
fn at(b: &Bench) -> (usize, usize) {
    b.app.show.as_ref().map(|p| (p.i, p.click)).unwrap()
}
fn editor(b: &mut Bench) -> &mut Editor {
    b.app.slides().unwrap().editor.as_mut().unwrap()
}

#[test]
fn voice_times_and_clicks_go_to_their_slides_and_play_again() {
    let mut b = show(voice);
    // Nothing is open until it is asked for.
    assert!(!rec(&mut b).runs());
    key(&mut b, Key::Char('r'));
    heard(&mut b);
    wait(&mut b, 2000);
    key(&mut b, Key::Right);
    wait(&mut b, 1000);
    key(&mut b, Key::Right);
    // Back, it does not go.
    key(&mut b, Key::Left);
    assert_eq!(at(&b), (0, 2));
    wait(&mut b, 1000);
    key(&mut b, Key::Right);
    wait(&mut b, 500);
    key(&mut b, Key::Esc);
    assert!(b.app.show.is_none());
    let e = editor(&mut b);
    assert_eq!((e.narration(0).len(), e.narration(1).len(), e.narration(2).len()), (1, 1, 0));
    let (t, c) = (e.advance(0).unwrap(), e.recorded_clicks(0));
    assert!((4000..64_000).contains(&t) && e.advance(1).unwrap() >= 500 && e.advance(2).is_none(), "{t}");
    assert!(c.len() == 2 && c[0] >= 2000 && c[1] >= c[0] + 1000 && t >= c[1] + 1000, "{c:?}");
    let part = e.media(0)[0].part.clone();
    let wav = e.media_bytes(&part).unwrap();
    assert!(wav.len() > 44 && wav[44..].as_chunks::<2>().0.iter().all(|s| i16::from_le_bytes(*s) == 1000));

    // It sounds and each step waits for its time.
    b.app.key(Key::F5, Mods::default(), None);
    b.paint();
    b.paint();
    let voices = |b: &Bench| b.app.show.as_ref().unwrap().sound.voices.len();
    assert_eq!((at(&b), voices(&b)), ((0, 1), 1));
    let d = b.app.show.as_ref().unwrap().arrival.unwrap().2.unwrap();
    assert!(d <= Duration::from_millis(c[0].into()), "{d:?}");
    // By their clock, and not by that of the machine.
    for (step, t) in [(2, c[0]), (3, c[1])] {
        let p = b.app.show.as_mut().unwrap();
        p.extra.began = Some(Instant::now() - Duration::from_millis(t.into()));
        p.arrival = None;
        for _ in 0..3 {
            b.paint();
        }
        assert_eq!(at(&b), (0, step));
    }
    key(&mut b, Key::Esc);

    // Without it, only the times are left.
    let mut s = editor(&mut b).show_settings();
    s.narration = false;
    editor(&mut b).set_show_settings(&s).unwrap();
    b.app.key(Key::F5, Mods::default(), None);
    b.paint();
    b.paint();
    assert_eq!((at(&b), voices(&b)), ((0, 1), 0));
    key(&mut b, Key::Esc);

    // One step takes away the settings, and another one all that was recorded.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    let e = editor(&mut b);
    assert_eq!((e.narration(0).len(), e.advance(0), e.advance(1)), (0, None, None));
}

#[test]
fn pause_again_and_only_the_times() {
    let mut b = show(voice);
    // Without the microphone it counts at once.
    key(&mut b, Key::Char('m'));
    key(&mut b, Key::Char('r'));
    wait(&mut b, 3000);
    key(&mut b, Key::Char('r'));
    assert!(!rec(&mut b).runs() && rec(&mut b).here() >= 3000);
    let was = rec(&mut b).here();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(rec(&mut b).here(), was);
    // It goes on where it was.
    key(&mut b, Key::Char('r'));
    wait(&mut b, 1000);
    key(&mut b, Key::Right);
    assert_eq!(rec(&mut b).current.as_ref().unwrap().1.clicks.len(), 1);
    assert!(rec(&mut b).here() >= 4000);
    // Again: from its beginning, and it goes on recording.
    key(&mut b, Key::Char('t'));
    assert!(rec(&mut b).runs() && at(&b) == (0, 0));
    let t = &rec(&mut b).current.as_ref().unwrap().1;
    assert!(t.ms < 1000 && t.clicks.is_empty() && t.sound.is_empty());
    wait(&mut b, 700);
    // Paused, one goes where one wants; there it is another slide.
    key(&mut b, Key::Char('r'));
    key(&mut b, Key::End);
    key(&mut b, Key::Char('r'));
    wait(&mut b, 600);
    // After the last one it stops.
    key(&mut b, Key::Right);
    assert!(!rec(&mut b).runs() && b.app.show.as_ref().unwrap().at_end());
    key(&mut b, Key::Right);
    assert!(b.app.show.is_none());
    let e = editor(&mut b);
    let times: Vec<bool> = (0..3).map(|k| e.advance(k).is_some()).collect();
    assert_eq!((times, e.media(0).len(), e.media(2).len()), (vec![true, false, true], 0, 0));
    assert!(e.advance(0).unwrap() >= 700);
    b.app.make(Action::Impress(Op::Extra(OpX::ClearRecorded(true))));
    assert_eq!((editor(&mut b).advance(0), editor(&mut b).advance(2)), (None, None));
}

#[test]
fn without_a_microphone_it_says_so() {
    let mut b = show(deaf);
    key(&mut b, Key::Char('r'));
    let begun = Instant::now();
    while rec(&mut b).runs() {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        b.paint();
    }
    let r = rec(&mut b);
    assert!(!r.voice && r.notice.is_some() && r.takes.is_empty());
    assert!(b.app.show_next_tick().is_some(), "the notice goes by itself");
    // The times alone.
    key(&mut b, Key::Char('r'));
    assert!(rec(&mut b).running.as_ref().unwrap().since.is_some());
}

#[test]
fn the_bar_does_what_it_says() {
    let mut b = show(voice);
    let (area, parts) = b.app.record_bar().unwrap();
    let size = b.app.show.as_ref().unwrap().size;
    assert!(area[0] >= 0. && area[0] + area[2] <= size.0 + 0.5 && area[1] + area[3] <= size.1);
    let middle = |c: Press| parts.iter().find(|p| p.0 == Some(c)).map(|p| (p.2[0] + p.2[2] / 2., p.2[1] + p.2[3] / 2.)).unwrap();
    // Beside the buttons it does nothing, and the show does not go on.
    b.app.show_click(area[0] + 1., area[1] + 1.);
    assert_eq!((at(&b), rec(&mut b).runs()), ((0, 0), false));
    let (x, y) = middle(Press::Voice);
    b.app.show_click(x, y);
    assert!(!rec(&mut b).voice);
    let (x, y) = middle(Press::Record);
    b.app.show_click(x, y);
    assert!(rec(&mut b).runs());
    let mut o = vec![];
    b.app.record_overlay(&mut o);
    assert!(o.iter().any(|c| matches!(c, Command::Line { color: RED, .. })), "it is seen that it records");
    // A click on the slide is the next effect.
    b.app.show_click(5., 5.);
    assert_eq!(at(&b), (0, 1));
    let (x, y) = middle(Press::Finish);
    assert_eq!(b.app.show_click(x, y), Some(WindowCommand::Fullscreen(false)));
}
