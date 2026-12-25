//! What the microphone hears while a slide show is recorded, taken with what the system brings:
//! its recording program on Linux, waveIn on Windows and an audio queue on macOS. It is open from
//! when somebody presses Record until it is paused or this goes, and never otherwise. What is heard
//! stays in memory, as whole numbers of 16 bits and one channel, until it is taken.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "recorder/programs.rs"]
mod system;
#[cfg(windows)]
#[path = "recorder/wave_in.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "recorder/audio_queue.rs"]
mod system;
// Those of the other systems, only to check their types: see `platform`.
#[cfg(all(clip_check, not(windows)))]
#[path = "recorder/wave_in.rs"]
mod wave_in;
#[cfg(all(clip_check, not(target_os = "macos")))]
#[path = "recorder/audio_queue.rs"]
mod audio_queue;

/// Samples a second: more than a voice needs.
pub const RATE: u32 = 24_000;
/// How long a source may take to give its first sound.
const FIRST: Duration = Duration::from_secs(5);
/// One that has given sound and then nothing for this long is lost.
const QUIET: Duration = if cfg!(test) { Duration::from_millis(300) } else { FIRST };
/// The level begins to fall after this without any: buffers come every twentieth of a second.
const FALLS: Duration = Duration::from_millis(150);
/// How long a source waits for more each time it is asked.
const WAIT: Duration = Duration::from_millis(100);
/// What is not taken is lost from here on: an hour, and it is taken several times a second.
const MOST: usize = RATE as usize * 3600;

const NO_MICROPHONE: &str = "no hay ningún micrófono";
#[cfg_attr(not(any(windows, target_os = "macos", clip_check)), allow(dead_code))]
const NOT_ALLOWED: &str = "el sistema no deja usar el micrófono: se cambia en sus ajustes de privacidad";
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
const BUSY: &str = "otro programa está usando el micrófono";
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
const NOT_OPEN: &str = "el micrófono no se abre: puede que el sistema no deje usarlo, y eso se cambia en sus ajustes de privacidad";
const LOST: &str = "el micrófono ha dejado de responder";
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
const NO_PROGRAM: &str = "falta un programa para grabar: parec, pw-record o arecord";
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
const IN_SNAP: &str = "la versión snap de RustyOffice no puede usar el micrófono";

/// Something that gives sound. It closes the microphone when it goes.
pub trait Source {
    /// Adds what has come since the last time, waiting a little if there is nothing.
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str>;
}
/// Opens a source, in the thread that will read it; the flag says that nobody waits for it any more.
pub type Open = Box<dyn FnOnce(&AtomicBool) -> Result<Box<dyn Source>, &'static str> + Send>;
/// The microphone of the system.
pub fn system() -> Open {
    Box::new(|stop| system::open(stop))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    /// Nothing has been heard yet.
    #[default]
    Opening,
    On,
    Failed(&'static str),
}
#[derive(Default)]
struct Heard {
    state: State,
    sound: Vec<i16>,
    /// From 0 to 1.
    level: f32,
}
/// A microphone that is open, or on its way.
pub struct Microphone {
    heard: Arc<Mutex<Heard>>,
    stop: Arc<AtomicBool>,
}
fn lock(m: &Mutex<Heard>) -> std::sync::MutexGuard<'_, Heard> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl Microphone {
    pub fn open(source: Open) -> Microphone {
        let m = Microphone { heard: Default::default(), stop: Default::default() };
        let (heard, stop) = (m.heard.clone(), m.stop.clone());
        let listen = move || {
            let r = source(&stop).and_then(|mut s| {
                let mut new = vec![];
                let mut last: Option<Instant> = None;
                while !stop.load(Relaxed) {
                    new.clear();
                    s.read(&mut new)?;
                    if new.is_empty() {
                        // Before the first sound each source knows how long to wait: there may be a question to answer.
                        let quiet = last.map_or(Duration::ZERO, |t| t.elapsed());
                        if quiet > QUIET {
                            return Err(LOST);
                        }
                        if quiet > FALLS {
                            let mut h = lock(&heard);
                            h.level = if h.level < 0.02 { 0. } else { h.level * 0.7 };
                        }
                        continue;
                    }
                    last = Some(Instant::now());
                    let mut h = lock(&heard);
                    h.state = State::On;
                    // It falls little by little, to be seen.
                    h.level = loudness(&new).max(h.level * 0.7);
                    if h.sound.len() < MOST {
                        h.sound.extend_from_slice(&new);
                    }
                }
                Ok(())
            });
            if let Err(why) = r {
                let mut h = lock(&heard);
                (h.state, h.level) = (State::Failed(why), 0.);
            }
        };
        if std::thread::Builder::new().name("microphone".into()).spawn(listen).is_err() {
            lock(&m.heard).state = State::Failed(LOST);
        }
        m
    }
    pub fn state(&self) -> State {
        lock(&self.heard).state
    }
    pub fn level(&self) -> f32 {
        lock(&self.heard).level
    }
    /// What it has heard since the last time.
    pub fn take(&self) -> Vec<i16> {
        std::mem::take(&mut lock(&self.heard).sound)
    }
}
impl Drop for Microphone {
    fn drop(&mut self) {
        // Its thread closes it, at most `WAIT` later.
        self.stop.store(true, Relaxed);
    }
}
/// How loud a stretch is, from 0 to 1, as an ear would say: 50 decibels from one end to the other.
fn loudness(v: &[i16]) -> f32 {
    let sum: f64 = v.iter().map(|s| (*s as f64 / 32768.).powi(2)).sum();
    let db = 10. * (sum / v.len().max(1) as f64).max(1e-10).log10();
    ((db + 50.) / 50.).clamp(0., 1.) as f32
}

/// A WAV file with that sound.
pub fn wav(sound: &[i16]) -> Vec<u8> {
    let n = (sound.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + sound.len() * 2);
    o.extend(b"RIFF");
    o.extend((36 + n).to_le_bytes());
    o.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    o.extend(RATE.to_le_bytes());
    o.extend((RATE * 2).to_le_bytes());
    o.extend(b"\x02\0\x10\0data");
    o.extend(n.to_le_bytes());
    sound.iter().for_each(|s| o.extend(s.to_le_bytes()));
    o
}

/// A tone that comes at its pace, for the captures of the program: nothing is opened.
pub fn tone() -> Open {
    struct Tone(usize);
    impl Source for Tone {
        fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
            let n = RATE as usize / 50;
            std::thread::sleep(Duration::from_millis(20));
            out.extend((self.0..self.0 + n).map(|k| ((k as f32 * 440. * std::f32::consts::TAU / RATE as f32).sin() * 6000.) as i16));
            self.0 += n;
            Ok(())
        }
    }
    Box::new(|_| Ok(Box::new(Tone(0))))
}

#[cfg(test)]
#[path = "recorder/tests.rs"]
mod tests;
