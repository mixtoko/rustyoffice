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

/// Programs that play a WAV and end, the first one there is.
#[cfg(not(target_os = "macos"))]
const PLAYERS: [(&str, &[&str]); 3] = [("pw-play", &[]), ("paplay", &[]), ("aplay", &["-q"])];
#[cfg(target_os = "macos")]
const PLAYERS: [(&str, &[&str]); 1] = [("afplay", &[])];

/// The sound that is playing. A new one takes its place, and it ends with the show.
#[derive(Default)]
pub(super) struct Player {
    child: Option<Child>,
    /// Sounds asked for: what a test can look at.
    pub asked: usize,
}
impl Player {
    fn play(&mut self, wav: &[u8]) {
        self.asked += 1;
        if !AUDIBLE.load(Ordering::Relaxed) {
            return;
        }
        self.stop();
        let Ok(f) = crate::ui::impress::media_file::write_clip("sound.wav", wav) else { return };
        self.child = PLAYERS.iter().find_map(|(p, a)| Program::new(p).args(*a).arg(&f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok());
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
