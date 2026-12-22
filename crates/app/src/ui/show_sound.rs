//! Sounds of effects and transitions in the show. They are WAV files from the document, checked by
//! their content and written to the private folder of clips, played by a small program of the
//! system. Only a real window plays them: never a test or a screenshot.
use super::*;
use std::process::{Child, Command as Program, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

static AUDIBLE: AtomicBool = AtomicBool::new(false);
/// From here on sounds are played. The window says so when it opens.
pub(crate) fn allow() {
    AUDIBLE.store(true, Ordering::Relaxed);
}

/// Programs that play a sound and end, the first one there is, and whether they only know WAV (one
/// that does not say so plays anything else as noise).
#[cfg(not(target_os = "macos"))]
const PLAYERS: [(&str, &[&str], bool); 3] = [("pw-play", &[], false), ("paplay", &[], false), ("aplay", &["-q"], true)];
#[cfg(target_os = "macos")]
const PLAYERS: [(&str, &[&str], bool); 1] = [("afplay", &[], false)];

fn start(f: &str) -> Option<Child> {
    let wav = f.ends_with(".wav");
    PLAYERS.iter().filter(|p| wav || !p.2).find_map(|(p, a, _)| Program::new(p).args(*a).arg(f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok())
}
/// The program that plays a clip.
enum Run {
    Child(Child),
    /// In the tests, whether it ends well at once; `None` goes on.
    #[cfg(test)]
    Fake(Option<bool>),
}
impl Run {
    /// If it has ended, whether it did well.
    fn ended(&mut self) -> Option<bool> {
        match self {
            Run::Child(c) => match c.try_wait() {
                Ok(None) => None,
                Ok(Some(s)) => Some(s.success()),
                Err(_) => Some(false),
            },
            #[cfg(test)]
            Run::Fake(e) => *e,
        }
    }
    fn stop(&mut self) {
        #[allow(irrefutable_let_patterns)]
        if let Run::Child(c) = self {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
/// What the tests count instead of playing: programs started.
#[cfg(test)]
#[derive(Default)]
pub(super) struct Fake {
    pub started: std::sync::atomic::AtomicUsize,
}
/// Whether there is somebody to hear it.
pub(super) fn audible() -> bool {
    AUDIBLE.load(Ordering::Relaxed)
}

/// The sound that is playing. A new one takes its place, and it ends with the show.
#[derive(Default)]
pub(super) struct Player {
    child: Option<Child>,
    /// Sounds asked for: what a test can look at.
    pub asked: usize,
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
    file: String,
    clicked: bool,
    begun: std::time::Instant,
    line: Arc<Line>,
}
#[derive(Default)]
struct Line {
    over: AtomicBool,
    /// These programs do not know this kind of sound.
    refused: AtomicBool,
    child: std::sync::Mutex<Option<Run>>,
    #[cfg(test)]
    fake: Option<Arc<Fake>>,
}
impl Line {
    fn start(&self, f: &str) -> Option<Run> {
        #[cfg(test)]
        if let Some(k) = &self.fake {
            k.started.fetch_add(1, Ordering::Relaxed);
            // As the players do: no MIDI, and an empty WAV ends at once.
            return Some(Run::Fake(if f.ends_with(".mid") { Some(false) } else { f.ends_with(".wav").then_some(true) }));
        }
        start(f).map(Run::Child)
    }
    /// Plays the file until it ends, or until it is told to stop.
    fn run(&self, f: &str, looping: bool) {
        let mut played = false;
        loop {
            let begun_at = std::time::Instant::now();
            let begun = {
                let mut c = self.child.lock().unwrap_or_else(|e| e.into_inner());
                if self.over.load(Ordering::Acquire) {
                    return;
                }
                *c = self.start(f);
                c.is_some()
            };
            let good = begun && loop {
                std::thread::sleep(LOOK);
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
            // The show decides whether the desktop opens it: a file of others may ask for hundreds.
            if !good && !played && begun_at.elapsed() < UNSURE {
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
impl Drop for Voice {
    fn drop(&mut self) {
        self.line.over.store(true, Ordering::Release);
        if let Some(c) = self.line.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            c.stop();
        }
    }
}
impl Player {
    fn play(&mut self, wav: &[u8]) {
        self.asked += 1;
        if !audible() {
            return;
        }
        self.stop();
        let Ok(f) = crate::ui::impress::media_file::write_clip("sound.wav", wav) else { return };
        self.child = start(&f);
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
        let some = self.voices.iter().any(|v| v.line.refused.load(Ordering::Acquire) || !v.line.over.load(Ordering::Acquire) && v.begun.elapsed() < UNSURE);
        some.then(|| std::time::Instant::now() + std::time::Duration::from_millis(200))
    }
    /// Plays a clip, from its beginning if it already was.
    pub fn clip(&mut self, part: &str, bytes: &[u8], looping: bool, slides: u32, clicked: bool) -> Result<(), String> {
        self.hush(part);
        // Refused here, before anything else, if it is not what it says.
        let f = crate::ui::impress::media_file::write_clip(part, bytes)?;
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        #[cfg(not(test))]
        let (line, heard) = (Arc::new(Line::default()), audible());
        #[cfg(test)]
        let (line, heard) = (Arc::new(Line { fake: self.fake.clone(), ..Default::default() }), self.fake.is_some());
        if heard {
            let (l, f) = (line.clone(), f.clone());
            std::thread::Builder::new().name("clip".into()).spawn(move || l.run(&f, looping)).map_err(|e| e.to_string())?;
        }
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
    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

impl App {
    /// Plays the sound of an effect of slide `k`.
    pub(super) fn effect_sound(&mut self, k: usize, rel: &str) {
        let Some(b) = self.show_view().and_then(|v| v.editor.as_mut()?.sound(k, rel)) else { return };
        if let Some(p) = self.show.as_mut() {
            p.sound.play(&b);
        }
    }
    /// Plays the sound slide `k` comes in with, if it has one.
    pub(super) fn transition_sound(&mut self, k: usize) {
        if let Some((rel, _)) = self.show_view().and_then(|v| v.editor.as_mut()?.transition_sound(k)) {
            self.effect_sound(k, &rel);
        }
    }
}
