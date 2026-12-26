//! Sounds of effects and transitions in the show. They are WAV files from the document, checked by
//! their content and written to the folder of the show, played by a small program of the
//! system (on Windows, by the system itself). Those programs only know how to play a whole file: a
//! clip that is cut, fades or is not at its loudest goes to the player of the videos. Only a real
//! window plays them: never a test or a screenshot.
use super::*;
use crate::player::{self, Order, Said};
use crate::ui::impress::clip_files::Clips;
use presentation::edit::MediaSound;
use std::io::Write;
#[cfg(not(windows))]
use std::process::Command as Program;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static AUDIBLE: AtomicBool = AtomicBool::new(false);
/// From here on sounds are played. The window says so when it opens.
pub(crate) fn allow() {
    AUDIBLE.store(true, Ordering::Relaxed);
}

/// Programs that play a sound and end, the first one there is, and whether they only know WAV (one
/// that does not say so plays anything else as noise).
#[cfg(not(any(windows, target_os = "macos")))]
const PLAYERS: [(&str, &[&str], bool); 3] = [("pw-play", &[], false), ("paplay", &[], false), ("aplay", &["-q"], true)];
#[cfg(target_os = "macos")]
const PLAYERS: [(&str, &[&str], bool); 1] = [("afplay", &[], false)];

#[cfg(not(windows))]
fn start(f: &str) -> Option<Run> {
    let wav = f.ends_with(".wav");
    // A Flatpak has all of them, but it only gets to PulseAudio: the one of PipeWire starts and fails.
    let boxed = std::env::var_os("FLATPAK_ID").is_some();
    PLAYERS.iter().filter(|p| (wav || !p.2) && !(boxed && p.0 == "pw-play")).find_map(|(p, a, _)| Program::new(p).args(*a).arg(f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()).map(Run::Child)
}
#[cfg(windows)]
fn start(f: &str) -> Option<Run> {
    crate::platform::sound_win::Sound::start(f).map(Run::System)
}
/// How the player of the videos plays a sound; nothing if any program does.
fn options(f: &str, s: &MediaSound, looping: bool) -> Option<player::Options> {
    let whole = s.from == 0 && s.to.is_none() && s.cut == 0 && s.fade == (0, 0) && s.volume >= 1. && !s.mute;
    (!whole).then(|| player::Options { file: f.into(), size: (2, 2), from: s.from.into(), to: s.to.map(u64::from), cut: s.cut.into(), fade: (s.fade.0.into(), s.fade.1.into()), volume: film::power(s.volume), mute: s.mute, looping, silent: false, still: false })
}
/// A process that plays a sound, which ends when this goes.
struct Own {
    child: Child,
    /// While it is open, it goes on.
    _orders: Option<std::process::ChildStdin>,
    told: Arc<AtomicU8>,
}
/// What it has told: nothing yet, that it plays, that it is over or that it does not know this file.
const PLAYS: u8 = 1;
const OVER: u8 = 2;
const UNKNOWN: u8 = 3;
impl Own {
    fn start(o: &player::Options) -> Option<Own> {
        let child = player::command(o).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut own = Own { child, _orders: None, told: Default::default() };
        let (mut orders, out, told) = (own.child.stdin.take()?, own.child.stdout.take()?, own.told.clone());
        // The cover of a song is of no use here.
        let _ = orders.write_all(Order::Show(false).line().as_bytes());
        own._orders = Some(orders);
        std::thread::Builder::new().name("sound".into()).spawn(move || follow(out, &told)).ok()?;
        Some(own)
    }
}
/// Takes note of what it says until it ends.
fn follow(mut r: impl std::io::Read, told: &AtomicU8) {
    let mut px = vec![];
    loop {
        let now = match Said::read(&mut r, &mut px) {
            Ok(Said::Ready { .. }) => PLAYS,
            Ok(Said::Ended) => OVER,
            Ok(Said::Unknown) => UNKNOWN,
            Ok(Said::Frame { .. } | Said::At(_)) => continue,
            // One that falls while it plays is over.
            Err(_) => {
                let _ = told.compare_exchange(0, UNKNOWN, Ordering::AcqRel, Ordering::Acquire);
                let _ = told.compare_exchange(PLAYS, OVER, Ordering::AcqRel, Ordering::Acquire);
                return;
            }
        };
        told.store(now, Ordering::Release);
    }
}
/// Whether it has ended, and well, by what it has told.
fn ended(told: u8) -> Option<bool> {
    match told {
        OVER => Some(true),
        UNKNOWN => Some(false),
        _ => None,
    }
}
impl Drop for Own {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
/// What plays a sound.
enum Run {
    Own(Own),
    #[cfg(not(windows))]
    Child(Child),
    /// It only answers to the thread that started it, which is also the one that has to drop it.
    #[cfg(windows)]
    System(crate::platform::sound_win::Sound),
    /// In the tests, whether it ends well at once; `None` goes on.
    #[cfg(test)]
    Fake(Option<bool>, #[allow(dead_code)] Closing),
}
impl Run {
    /// If it has ended, whether it did well.
    fn ended(&mut self) -> Option<bool> {
        match self {
            Run::Own(o) => ended(o.told.load(Ordering::Acquire)),
            #[cfg(not(windows))]
            Run::Child(c) => match c.try_wait() {
                Ok(None) => None,
                Ok(Some(s)) => Some(s.success()),
                Err(_) => Some(false),
            },
            #[cfg(windows)]
            Run::System(s) => s.ended(),
            #[cfg(test)]
            Run::Fake(e, _) => *e,
        }
    }
    /// Stops it at once, from any thread. On Windows its own one does, when told that it is over.
    #[cfg(not(windows))]
    fn stop(&mut self) {
        match self {
            Run::Child(c) | Run::Own(Own { child: c, .. }) => {
                let _ = c.kill();
                let _ = c.wait();
            }
            #[cfg(test)]
            Run::Fake(..) => {}
        }
    }
}
/// What the tests count instead of playing: programs started.
#[cfg(test)]
#[derive(Default)]
pub(super) struct Fake {
    pub started: std::sync::atomic::AtomicUsize,
    /// Those that were closed, and by the thread that started them.
    pub closed: std::sync::atomic::AtomicUsize,
    /// What the player of the videos was asked for.
    pub own: std::sync::Mutex<Vec<player::Options>>,
}
#[cfg(test)]
struct Closing(Arc<Fake>, std::thread::ThreadId);
#[cfg(test)]
impl Drop for Closing {
    fn drop(&mut self) {
        self.0.closed.fetch_add((std::thread::current().id() == self.1) as usize, Ordering::Relaxed);
    }
}
/// Whether there is somebody to hear it.
pub(crate) fn audible() -> bool {
    AUDIBLE.load(Ordering::Relaxed)
}

/// The sound that is playing. A new one takes its place, and it ends with the show.
#[derive(Default)]
pub(super) struct Player {
    effect: Option<Playing>,
    /// Sounds asked for: what a test can look at.
    pub asked: usize,
    /// The last one starts again until another comes.
    pub loops: bool,
    /// Sound clips of the slides.
    pub voices: Vec<Voice>,
    #[cfg(test)]
    pub fake: Option<Arc<Fake>>,
}
/// Shorter than this, a sound is not started again and again: it would be a program each time.
const MIN_LOOP: std::time::Duration = std::time::Duration::from_millis(200);
/// A program that does not know a sound says so before this.
const UNSURE: std::time::Duration = std::time::Duration::from_secs(3);
/// Sound clips that may play at the same time.
const MAX_VOICES: usize = 8;
/// How often a player is looked at while it plays.
const LOOK: std::time::Duration = std::time::Duration::from_millis(30);

/// A sound clip that is playing, in a thread of its own that starts it again if it loops.
pub(super) struct Voice {
    /// The media part it comes from.
    pub part: String,
    #[cfg(test)]
    pub looping: bool,
    /// Slides it still has, with the one in view.
    pub slides: u32,
    /// Its file, and whether somebody clicked on the clip itself.
    pub file: String,
    clicked: bool,
    begun: std::time::Instant,
    line: Playing,
}
/// A sound in a thread of its own, that ends when this goes.
struct Playing(Arc<Line>);
impl std::ops::Deref for Playing {
    type Target = Line;
    fn deref(&self) -> &Line {
        &self.0
    }
}
impl Playing {
    fn begin(line: Line, f: String, looping: bool) -> std::io::Result<Playing> {
        let line = Arc::new(line);
        let l = line.clone();
        std::thread::Builder::new().name("clip".into()).spawn(move || {
            l.run(&f, looping);
            // Here, and not in the thread of the window.
            l.child.lock().unwrap_or_else(|e| e.into_inner()).take();
        })?;
        Ok(Playing(line))
    }
}
#[derive(Default)]
struct Line {
    over: AtomicBool,
    /// These programs do not know this kind of sound.
    refused: AtomicBool,
    /// How the player of the videos has to play it, if it is for it.
    own: Option<player::Options>,
    child: std::sync::Mutex<Option<Run>>,
    #[cfg(test)]
    fake: Option<Arc<Fake>>,
}
impl Line {
    fn start(&self, f: &str, own: Option<&player::Options>) -> Option<Run> {
        #[cfg(test)]
        if let Some(k) = &self.fake {
            k.own.lock().unwrap().extend(own.cloned());
            k.started.fetch_add(1, Ordering::Relaxed);
            // As the players do: no MIDI, and an empty WAV ends at once.
            return Some(Run::Fake(if f.ends_with(".mid") { Some(false) } else { f.ends_with(".wav").then_some(true) }, Closing(k.clone(), std::thread::current().id())));
        }
        match own {
            Some(o) => Own::start(o).map(Run::Own),
            None => start(f),
        }
    }
    /// Plays the file until it ends, or until it is told to stop.
    fn run(&self, f: &str, looping: bool) {
        let mut played = false;
        let mut own = self.own.as_ref();
        loop {
            let begun_at = std::time::Instant::now();
            // Counted by looks and not by the clock: a machine that stops for a while says nothing
            // of the sound.
            let mut looks = 0;
            let begun = {
                let mut c = self.child.lock().unwrap_or_else(|e| e.into_inner());
                if self.over.load(Ordering::Acquire) {
                    return;
                }
                *c = self.start(f, own);
                c.is_some()
            };
            let good = begun && loop {
                std::thread::sleep(LOOK);
                looks += 1;
                if self.over.load(Ordering::Acquire) {
                    return;
                }
                let mut c = self.child.lock().unwrap_or_else(|e| e.into_inner());
                match c.as_mut().map(Run::ended) {
                    Some(None) => {}
                    Some(Some(good)) => break good,
                    None => break false,
                }
            };
            if self.over.load(Ordering::Acquire) {
                return;
            }
            if let Some(o) = own {
                // Where it does not know the sound, or there is no library for it, better whole than not at all.
                if good || o.mute {
                    self.over.store(true, Ordering::Release);
                    return;
                }
                own = None;
                continue;
            }
            // The show decides whether the desktop opens it: a file of others may ask for hundreds.
            if !good && !played && LOOK.saturating_mul(looks) < UNSURE {
                self.refused.store(true, Ordering::Release);
            }
            played = true;
            if !good || !looping || begun_at.elapsed() < MIN_LOOP {
                self.over.store(true, Ordering::Release);
                return;
            }
        }
    }
}
impl Drop for Playing {
    fn drop(&mut self) {
        self.0.over.store(true, Ordering::Release);
        // Not on Windows: it would wait for a file that is still being opened.
        #[cfg(not(windows))]
        if let Some(c) = self.0.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            c.stop();
        }
    }
}
impl Player {
    fn play(&mut self, files: &mut Clips, wav: &[u8], looping: bool) {
        self.asked += 1;
        self.loops = looping;
        if !audible() {
            return;
        }
        self.effect = None;
        let Ok(f) = files.write("sound.wav", wav) else { return };
        self.effect = Playing::begin(Line::default(), f, looping).ok();
    }
    /// The slide in view says that the sound of the ones before ends.
    fn silence(&mut self) {
        self.effect = None;
        self.loops = false;
    }
    /// Whether that clip is playing.
    pub fn plays(&mut self, part: &str) -> bool {
        self.voices.retain(|v| !v.line.over.load(Ordering::Acquire) || v.line.refused.load(Ordering::Acquire));
        self.voices.iter().any(|v| v.part == part && !v.line.over.load(Ordering::Acquire))
    }
    /// Files of the sounds that could not be played here, once, and whether they were clicked.
    pub fn refused(&mut self) -> Vec<(String, bool)> {
        let mut out = vec![];
        self.voices.retain(|v| {
            let r = v.line.refused.load(Ordering::Acquire);
            if r {
                out.push((v.file.clone(), v.clicked));
            }
            !r
        });
        out
    }
    /// When to look again whether the sounds just started are known: for a moment only.
    pub fn next(&self) -> Option<std::time::Instant> {
        let some = self.voices.iter().any(|v| v.line.refused.load(Ordering::Acquire) || !v.line.over.load(Ordering::Acquire) && v.begun.elapsed() < UNSURE * 2);
        some.then(|| std::time::Instant::now() + std::time::Duration::from_millis(200))
    }
    /// Plays a clip, from its beginning if it already was.
    pub fn clip(&mut self, files: &mut Clips, part: &str, bytes: &[u8], how: &MediaSound, (looping, slides): (bool, u32), clicked: bool) -> Result<(), String> {
        self.hush(part);
        // Refused here, before anything else, if it is not what it says.
        let f = files.write(part, bytes)?;
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        let own = options(&f, how, looping);
        #[cfg(not(test))]
        let (line, heard) = (Line { own, ..Default::default() }, audible());
        #[cfg(test)]
        let (line, heard) = (Line { own, fake: self.fake.clone(), ..Default::default() }, self.fake.is_some());
        let line = if heard { Playing::begin(line, f.clone(), looping).map_err(|e| e.to_string())? } else { Playing(Arc::new(line)) };
        self.voices.push(Voice {
            part: part.into(),
            #[cfg(test)]
            looping,
            slides: slides.max(1),
            file: f,
            clicked,
            begun: std::time::Instant::now(),
            line,
        });
        Ok(())
    }
    /// Stops a clip.
    pub fn hush(&mut self, part: &str) {
        self.voices.retain(|v| v.part != part);
    }
    /// Another slide is in view: the clips that were only for the ones before stop.
    pub fn next_slide(&mut self) {
        self.voices.retain_mut(|v| {
            // 999 is until the end, however many slides there are.
            if v.slides != presentation::edit::ALL_SLIDES {
                v.slides -= 1;
            }
            v.slides > 0
        });
    }
}

impl App {
    /// Plays the sound of an effect of slide `k`.
    pub(super) fn effect_sound(&mut self, k: usize, rel: &str) {
        self.show_sound(k, rel, false);
    }
    fn show_sound(&mut self, k: usize, rel: &str, looping: bool) {
        let Some(b) = self.show_view().and_then(|v| v.editor.as_mut()?.sound(k, rel)) else { return };
        if let Some(p) = self.show.as_mut() {
            p.sound.play(&mut p.clips, &b, looping);
        }
    }
    /// Plays the sound slide `k` comes in with, if it has one.
    pub(super) fn transition_sound(&mut self, k: usize) {
        let Some(e) = self.show_view().and_then(|v| v.editor.as_mut()) else { return };
        if let Some((rel, _)) = e.transition_sound(k) {
            let looping = e.transition_sound_loops(k);
            self.show_sound(k, &rel, looping);
        } else if e.stops_sound(k) {
            if let Some(p) = self.show.as_mut() {
                p.sound.silence();
            }
        }
    }
}

#[cfg(test)]
impl super::SlideShow {
    pub(in crate::ui) fn sounds_asked(&self) -> usize {
        self.sound.asked
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: MediaSound = MediaSound { volume: 1., mute: false, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) };

    #[test]
    fn only_what_the_small_programs_cannot_do_goes_to_the_player() {
        assert_eq!(options("a.mp3", &MediaSound { rewind: true, ..WHOLE }, true), None);
        let o = options("a.mp3", &MediaSound { from: 5, to: Some(90), fade: (1, 2), volume: 0.5, ..WHOLE }, true).unwrap();
        assert_eq!((o.from, o.to, o.fade, o.volume, o.looping, o.mute), (5, Some(90), (1, 2), 0.125, true, false));
        for s in [MediaSound { cut: 3, ..WHOLE }, MediaSound { fade: (0, 1), ..WHOLE }, MediaSound { mute: true, ..WHOLE }] {
            assert!(options("a", &s, false).is_some(), "{s:?}");
        }
    }
    #[test]
    fn what_the_player_says_of_a_sound() {
        let after = |v: &[Said]| {
            let t = AtomicU8::new(0);
            follow(&v.iter().flat_map(|s| s.write()).collect::<Vec<_>>()[..], &t);
            ended(t.load(Ordering::Relaxed))
        };
        let ready = Said::Ready { length: 5, picture: false };
        assert_eq!([after(&[ready, Said::At(3), Said::Ended]), after(&[Said::Unknown]), after(&[ready, Said::At(3)]), after(&[])], [Some(true), Some(false), Some(true), Some(false)]);
        assert_eq!((ended(0), ended(PLAYS)), (None, None));
    }
}
