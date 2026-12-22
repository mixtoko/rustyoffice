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
}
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
    line: Arc<Line>,
}
#[derive(Default)]
struct Line {
    over: AtomicBool,
    child: std::sync::Mutex<Option<Child>>,
}
impl Line {
    /// Plays the file until it ends, or until it is told to stop.
    fn run(&self, f: &str, looping: bool) {
        let mut played = false;
        loop {
            let begun = {
                let mut c = self.child.lock().unwrap_or_else(|e| e.into_inner());
                if self.over.load(Ordering::Acquire) {
                    return;
                }
                *c = start(f);
                c.is_some()
            };
            let good = begun && loop {
                std::thread::sleep(LOOK);
                let mut c = self.child.lock().unwrap_or_else(|e| e.into_inner());
                match c.as_mut().map(|c| c.try_wait()) {
                    Some(Ok(None)) => {}
                    Some(Ok(Some(s))) => break s.success(),
                    _ => break false,
                }
            };
            if self.over.load(Ordering::Acquire) {
                return;
            }
            // Not a kind that these programs know: the desktop has one that does.
            if !good && !played {
                let _ = crate::outside::open(std::ffi::OsStr::new(f));
            }
            played = true;
            if !good || !looping {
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
            let _ = c.kill();
            let _ = c.wait();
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
        self.voices.retain(|v| !v.line.over.load(Ordering::Acquire));
        self.voices.iter().any(|v| v.part == part)
    }
    /// Plays a clip, from its beginning if it already was.
    pub fn clip(&mut self, part: &str, bytes: &[u8], looping: bool, slides: u32) -> Result<(), String> {
        self.hush(part);
        // Refused here, before anything else, if it is not what it says.
        let f = crate::ui::impress::media_file::write_clip(part, bytes)?;
        if self.voices.len() >= MAX_VOICES {
            self.voices.remove(0);
        }
        let line = Arc::new(Line::default());
        if audible() {
            let l = line.clone();
            std::thread::Builder::new().name("clip".into()).spawn(move || l.run(&f, looping)).map_err(|e| e.to_string())?;
        }
        self.voices.push(Voice {
            part: part.into(),
            #[cfg(test)]
            looping,
            slides: slides.max(1),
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
