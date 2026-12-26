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
/// Paints until it counts, and is heard.
fn heard(b: &mut Bench) {
    let begun = Instant::now();
    while rec(b).running.as_ref().is_some_and(|r| r.since.is_none()) {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        b.paint();
    }
    if rec(b).running.as_ref().is_some_and(|r| r.microphone.is_some()) {
        spoken(b);
    }
}
/// Paints until the slide in hand has voice at its end: a sleep of a millisecond is much longer in some systems.
fn spoken(b: &mut Bench) {
    let begun = Instant::now();
    while rec(b).runs() && rec(b).current.as_ref().is_none_or(|c| c.1.sound.last().is_none_or(|x| *x == 0)) {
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
    spoken(&mut b);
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

/// One slide of two seconds, still being recorded.
fn half_way(source: fn() -> Open) -> Bench {
    let mut b = show(source);
    key(&mut b, Key::Char('r'));
    heard(&mut b);
    let begun = Instant::now();
    while rec(&mut b).current.as_ref().unwrap().1.sound.is_empty() {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        b.paint();
    }
    wait(&mut b, 2000);
    assert!(!b.app.tabs[0].is_modified() || b.app.unsaved());
    b
}
/// The show has ended, and what was recorded is in the first slide.
fn kept(b: &mut Bench) {
    assert!(b.app.show.is_none());
    let e = editor(b);
    assert!(e.narration(0).len() == 1 && e.advance(0).unwrap() >= 2000);
    let part = e.media(0)[0].part.clone();
    assert!(e.media_bytes(&part).unwrap().len() > 44);
}
/// As if it had been saved before recording.
fn saved(b: &mut Bench) {
    b.app.slides().unwrap().mark_saved();
    assert!(!b.app.tabs[0].is_modified() && b.app.unsaved());
}

#[test]
fn whatever_closes_it_keeps_what_was_recorded_and_asks() {
    type Way = fn(&mut Bench) -> Option<WindowCommand>;
    // Quitting, from this window or from another one; the menu that closes the tab, and the one that closes them all.
    let ways: [Way; 3] = [|b| b.app.quit(), |b| b.app.make(Action::Close(0)), |b| b.app.close_all()];
    for way in ways {
        let mut b = half_way(voice);
        saved(&mut b);
        assert_eq!(way(&mut b), None);
        kept(&mut b);
        assert!(b.app.tabs[0].is_modified() && b.app.prompt.is_some());
    }
    // Closing the window ends the show, and closing it again asks.
    let mut b = half_way(voice);
    saved(&mut b);
    assert_eq!(b.app.start_closing(), Some(WindowCommand::Fullscreen(false)));
    kept(&mut b);
    assert!(b.app.prompt.is_none());
    assert_eq!(b.app.start_closing(), None);
    assert!(b.app.prompt.is_some());
    // Another show.
    let mut b = half_way(voice);
    b.app.present(false);
    b.app.end_show();
    kept(&mut b);
}
#[test]
fn a_link_to_another_file_keeps_it() {
    let d = testdir::TempDir::new("record-link");
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("other.txt");
    std::fs::write(&f, "other").unwrap();
    let mut b = half_way(voice);
    saved(&mut b);
    b.app.ask_in_show(&f.to_string_lossy());
    assert!(b.app.show.as_ref().unwrap().extra.question.is_some());
    b.app.answer_question(true);
    b.app.choose(0);
    kept(&mut b);
    assert!(b.app.tabs[0].is_modified());
}
/// The file changes on disk meanwhile: it is not read again, that would leave the show without its document.
#[test]
fn a_file_that_changes_waits() {
    let d = testdir::TempDir::new("record-change");
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("a.pptx");
    let mut b = show(voice);
    b.app.end_show();
    let id = b.app.tabs[0].id;
    b.app.save_to(id, f.clone());
    b.app.finish_saving();
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    b.app.start_recording(false).unwrap();
    rec(&mut b).source = Some(voice);
    b.paint();
    key(&mut b, Key::Char('r'));
    heard(&mut b);
    wait(&mut b, 2000);
    let mut bytes = std::fs::read(&f).unwrap();
    bytes.push(0);
    std::fs::write(&f, bytes).unwrap();
    b.app.check();
    assert!(b.app.tabs[0].id == id && b.app.show.is_some());
    b.app.end_show();
    kept(&mut b);
    b.app.check();
    assert!(b.app.tabs[0].id == id && b.app.tabs[0].is_modified());
}
/// The session ends without asking anything: there is a copy with what was recorded.
#[test]
fn a_program_that_ends_leaves_a_copy() {
    let d = testdir::TempDir::new("record-copy");
    std::fs::create_dir_all(&d).unwrap();
    let copies = |d: &std::path::Path| std::fs::read_dir(d).unwrap().filter_map(|f| std::fs::read(f.ok()?.path()).ok()).filter(|b| b.starts_with(b"PK")).collect::<Vec<_>>();
    let mut b = half_way(voice);
    b.app.start_recovery_with(crate::recovery::Store::new(d.to_path_buf()));
    saved(&mut b);
    assert!(copies(&d).is_empty());
    crate::window::end([&mut b.app].into_iter(), false);
    let v = copies(&d);
    assert_eq!(v.len(), 1);
    let mut e = Editor::new(v.into_iter().next().unwrap()).unwrap();
    assert!(e.narration(0).len() == 1 && e.advance(0).unwrap() >= 2000);
}
#[test]
fn a_slide_that_fails_does_not_take_the_others() {
    let mut b = show(voice);
    let take = |n: usize| Take { ms: 900, clicks: vec![], sound: vec![500; n] };
    // One of the three is not there any more.
    rec(&mut b).takes = [(0, take(2400)), (2, take(4800))].into_iter().collect();
    let p = b.app.show.as_ref().unwrap().tab;
    editor(&mut b).delete_slides(&[1]).unwrap();
    rec(&mut b).takes.insert(1, take(1200));
    assert_eq!(b.app.tabs[0].id, p);
    b.app.end_show();
    let e = editor(&mut b);
    assert_eq!([0, 1].map(|k| (e.narration(k).len(), e.advance(k))), [(1, Some(900)); 2]);
    let note = b.app.tabs[0].note.clone().unwrap();
    assert!(note.contains(": 3 ("), "{note}");
    // One step for all that was kept.
    b.app.make(Action::Undo);
    assert_eq!([0, 1].map(|k| editor(&mut b).narration(k).len()), [0, 0]);
}
/// It gives nothing more from when it is told, but does not end.
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn quiet() -> Open {
    struct Quiet;
    impl Source for Quiet {
        fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
            std::thread::sleep(Duration::from_millis(2));
            if !QUIET.load(std::sync::atomic::Ordering::Relaxed) {
                out.extend([3000; 240]);
            }
            Ok(())
        }
    }
    Box::new(|_| Ok(Box::new(Quiet)))
}
#[test]
fn one_that_goes_quiet_is_told_and_what_it_gave_stays() {
    let mut b = half_way(quiet);
    QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
    let begun = Instant::now();
    while rec(&mut b).runs() {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        b.paint();
    }
    let r = rec(&mut b);
    assert!(!r.voice && r.notice.is_some());
    let had = r.current.as_ref().unwrap().1.sound.len();
    assert!(had >= 240);
    // With another microphone, what comes sounds in its time and not where the first one stopped.
    r.source = Some(voice);
    key(&mut b, Key::Char('m'));
    key(&mut b, Key::Char('r'));
    heard(&mut b);
    key(&mut b, Key::Char('r'));
    let t = &rec(&mut b).current.as_ref().unwrap().1;
    // At least two seconds went by, and it had given nothing for the last of them.
    let from = t.sound.iter().skip(had).position(|s| *s == 1000).unwrap() + had;
    assert!(from >= 2 * recorder::RATE as usize && t.sound[had..from].iter().all(|s| *s == 0));
    key(&mut b, Key::Esc);
    kept(&mut b);
}
#[test]
fn it_stops_before_the_file_is_too_big() {
    let mut b = show(voice);
    assert_eq!(rec(&mut b).room, MOST);
    rec(&mut b).room = 5000;
    key(&mut b, Key::Char('r'));
    // It says how much is left while it records.
    let mut o = vec![];
    b.app.record_overlay(&mut o);
    let drawn = o.len();
    let begun = Instant::now();
    while rec(&mut b).runs() {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        b.paint();
    }
    let r = rec(&mut b);
    assert_eq!((r.current.as_ref().unwrap().1.sound.len(), r.left(), r.voice), (5000, 0, false));
    assert!(r.notice.is_some() && drawn > 0);
    // It does not open the microphone again, but the times go on.
    key(&mut b, Key::Char('m'));
    key(&mut b, Key::Char('r'));
    assert!(!rec(&mut b).runs() && !rec(&mut b).voice);
    key(&mut b, Key::Char('r'));
    assert!(rec(&mut b).runs());
    // Again: what there was makes room.
    key(&mut b, Key::Char('t'));
    assert_eq!(rec(&mut b).left(), 5000);
}
/// Nothing is recorded in what could not be saved.
#[test]
fn a_locked_presentation_is_not_recorded() {
    let mut b = show(voice);
    b.app.end_show();
    b.app.tabs[0].modify.locked = true;
    assert!(b.app.start_recording(false).is_none() && b.app.show.is_none());
    assert!(b.app.tabs[0].note.is_some());
}
