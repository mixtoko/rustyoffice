//! Sounds of the slide show on Windows, played inside the program by the system's media control
//! (MCI, in winmm.dll): WAV, MIDI, and what the codecs of Windows know (MP3, M4A, WMA). A sound
//! answers only to the thread that opened it. The library is loaded with the first sound, not
//! when the program starts. The tests of its commands run on every system, and `--cfg clip_check`
//! type-checks the rest.
#![cfg_attr(not(windows), allow(dead_code))]
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

type Handle = *mut c_void;
type Send = unsafe extern "system" fn(command: *const u16, answer: *mut u16, len: u32, window: Handle) -> u32;
#[cfg(any(windows, clip_check))]
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
}
#[cfg(any(windows, clip_check))]
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[cfg(not(any(windows, clip_check)))]
fn library() -> Option<Send> {
    None
}
#[cfg(any(windows, clip_check))]
fn library() -> Option<Send> {
    static SEND: std::sync::OnceLock<Option<Send>> = std::sync::OnceLock::new();
    *SEND.get_or_init(|| {
        // SAFETY: NUL-terminated names; the library stays loaded, and the function has the
        // signature of `mciSendStringW` in its header.
        unsafe {
            let lib = LoadLibraryExW(wide("winmm.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() {
                return None;
            }
            let p = GetProcAddress(lib, c"mciSendStringW".as_ptr().cast());
            (!p.is_null()).then(|| std::mem::transmute::<*const c_void, Send>(p))
        }
    })
}
/// Sends a command. Its answer, unless it fails.
fn send(command: &str) -> Option<String> {
    let mut answer = [0u16; 64];
    // SAFETY: a NUL-terminated command, and room for the answer with its true length; no window.
    let r = unsafe { library()?(wide(command).as_ptr(), answer.as_mut_ptr(), answer.len() as u32, std::ptr::null_mut()) };
    let n = answer.iter().position(|c| *c == 0).unwrap_or(answer.len());
    (r == 0).then(|| String::from_utf16_lossy(&answer[..n]))
}

/// The command that opens a file. Its kind is said, so that the registry does not choose.
fn open_command(f: &str, name: &str) -> Option<String> {
    // The path goes between quotes, which no path of Windows has.
    if f.chars().any(|c| c == '"' || c.is_control()) {
        return None;
    }
    let kind = match f.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "wav" => "waveaudio",
        "mid" | "midi" => "sequencer",
        _ => "mpegvideo",
    };
    Some(format!("open \"{f}\" type {kind} alias {name}"))
}
/// Whether it has ended, and well, by the answer to `status … mode` and what it was before
/// playing: Windows may say it in its own language.
fn ended(mode: Option<&str>, idle: &str) -> Option<bool> {
    match mode {
        Some(m) if m == idle || m == "stopped" => Some(true),
        Some(_) => None,
        None => Some(false),
    }
}

/// A sound that plays. It has to be dropped by the thread that started it, or it goes on.
pub struct Sound {
    name: String,
    /// How the system says that it is not playing.
    idle: String,
}
impl Sound {
    /// Starts a sound, without waiting. `None` if the system does not know it, or has no way to
    /// play it.
    pub fn start(f: &str) -> Option<Sound> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("rustyoffice{}", NEXT.fetch_add(1, Ordering::Relaxed));
        send(&open_command(f, &name)?)?;
        // From here on it is closed whatever happens.
        let mut s = Sound { name, idle: String::new() };
        // A film that says it is a sound does not get a window.
        send(&format!("set {} video off", s.name));
        s.idle = s.mode()?;
        send(&format!("play {} from 0", s.name))?;
        Some(s)
    }
    fn mode(&self) -> Option<String> {
        send(&format!("status {} mode", self.name))
    }
    /// If it has ended, whether it did well.
    pub fn ended(&self) -> Option<bool> {
        ended(self.mode().as_deref(), &self.idle)
    }
}
impl Drop for Sound {
    fn drop(&mut self) {
        send(&format!("close {}", self.name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let open = |f| open_command(f, "x");
        assert_eq!(open(r"C:\Users\Ana María\a.WAV").as_deref(), Some(r#"open "C:\Users\Ana María\a.WAV" type waveaudio alias x"#));
        assert!(open(r"C:\a.mid").unwrap().contains("type sequencer "));
        assert!(open(r"C:\a.mp3").unwrap().contains("type mpegvideo "));
        // No other command gets in.
        assert_eq!(open("C:\\a\" alias y.wav"), None);
        assert_eq!(open("C:\\a\n.wav"), None);
        assert_eq!([Some("stopped"), Some("playing"), Some("parado"), Some("en marcha"), None].map(|m| ended(m, "parado")), [Some(true), None, Some(true), None, Some(false)]);
    }
    /// The machine may have no sound card: then nothing starts, but nothing hangs or shows either.
    #[cfg(windows)]
    #[test]
    fn the_system_answers() {
        assert!(library().is_some());
        assert!(Sound::start(r"C:\there is no such file.wav").is_none());
        assert_eq!(Sound { name: "rustyoffice_nobody".into(), idle: String::new() }.ended(), Some(false));
        let d = testdir::TempDir::new("sound-win");
        let f = d.join("silence.wav");
        // A tenth of a second at 8 kHz.
        let mut w = b"RIFF\x44\x03\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x20\x03\0\0".to_vec();
        w.extend([128; 800]);
        std::fs::write(&f, w).unwrap();
        let Some(s) = Sound::start(f.to_str().unwrap()) else { return eprintln!("no sound card") };
        let begun = std::time::Instant::now();
        let end = loop {
            if let Some(e) = s.ended() {
                break e;
            }
            assert!(begun.elapsed().as_secs() < 20, "it never ends");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(end);
        // Closed: its file is free.
        drop(s);
        std::fs::remove_file(&f).unwrap();
    }
}
