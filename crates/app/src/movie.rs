//! The process that writes a video: the program starts itself with `OPTION`, the file and its shape, and
//! gives it the frames and the sound through the standard input. The library of the system that encodes them is
//! loaded only there: it neither fattens the program nor takes it down when it breaks. It is also asked for
//! the samples of a sound that is not a plain WAV.
use crate::player::system as own;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "movie/gstreamer.rs"]
mod system;
#[cfg(windows)]
#[path = "movie/sink_writer.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "movie/asset_writer.rs"]
mod system;
// Those of the other systems, only to check their types: see `platform`.
#[cfg(all(clip_check, not(windows)))]
#[path = "movie/sink_writer.rs"]
mod sink_writer;
#[cfg(all(clip_check, not(target_os = "macos")))]
#[path = "movie/asset_writer.rs"]
mod asset_writer;

/// The option that starts it, that is not in the help.
pub const OPTION: &str = "--media-writer";
/// Samples a second of the sound of a video, of one channel: what every encoder takes.
pub const HZ: u32 = 48_000;
/// How long a video may be, in milliseconds: four hours.
pub const MAX_LONG: u64 = 4 * 3_600_000;
/// The most samples of a sound, and of all those of a slide: an hour, which is what a slide lasts at most.
pub const LONGEST: usize = HZ as usize * 3600;
/// The most bytes of its file.
const MAX_FILE: u64 = 8 << 30;
pub const TOO_LONG: &str = "el vídeo duraría más de cuatro horas: elige menos diapositivas";

/// What a video is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Both even.
    pub w: u32,
    pub h: u32,
    /// Frames a second.
    pub rate: u32,
    pub sound: bool,
    pub kind: Kind,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// H.264 and AAC: it plays everywhere.
    Mp4,
    /// VP8 and Opus, where the system has no H.264. Only GStreamer writes it.
    Webm,
}
impl Shape {
    fn args(&self) -> Vec<OsString> {
        let mut v: Vec<OsString> = vec![format!("size={}x{}", self.w, self.h).into(), format!("rate={}", self.rate).into()];
        v.extend([(self.sound, "sound"), (self.kind == Kind::Webm, "webm")].iter().filter(|x| x.0).map(|x| x.1.into()));
        v
    }
    fn read(a: &[OsString]) -> Option<Shape> {
        let mut s = Shape { w: 0, h: 0, rate: 0, sound: false, kind: Kind::Mp4 };
        for x in a {
            match x.to_str()?.split_once('=').unwrap_or((x.to_str()?, "")) {
                ("size", v) => (s.w, s.h) = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))?,
                ("rate", v) => s.rate = v.parse().ok()?,
                ("sound", _) => s.sound = true,
                ("webm", _) => s.kind = Kind::Webm,
                _ => return None,
            }
        }
        let good = |n: u32| (2..=8192).contains(&n) && n.is_multiple_of(2);
        (good(s.w) && good(s.h) && (1..=120).contains(&s.rate)).then_some(s)
    }
    fn bytes(&self) -> usize {
        self.w as usize * self.h as usize * 4
    }
    /// Bits a second: plenty for slides, that are mostly still.
    fn bits(&self) -> u32 {
        ((self.w as f64 * self.h as f64 * self.rate as f64 * 0.12) as u32).clamp(500_000, 40_000_000)
    }
}

/// What is missing, as the process says it, and as it is told.
const LACKS: [(&str, &str); 6] = [
    ("no library", if cfg!(windows) { "Windows no tiene Media Foundation: se instala con el paquete de características multimedia" } else if cfg!(target_os = "macos") { "no se puede cargar AVFoundation" } else { "falta GStreamer, que es lo que escribe los vídeos" }),
    ("no h264", "a GStreamer le falta el codificador de vídeo H.264: x264enc (complementos «ugly») u openh264enc («bad»)"),
    ("no aac", "a GStreamer le falta el codificador de sonido AAC: avenc_aac (gst-libav)"),
    ("no mp4", "a GStreamer le falta lo que escribe archivos MP4: mp4mux (complementos «good»)"),
    ("no webm", "a GStreamer le falta lo que escribe archivos WebM: webmmux (complementos «good»)"),
    ("no vp8", "a GStreamer le faltan los codificadores de WebM: vp8enc y opusenc"),
];
/// Why it could not, for the user.
fn told(s: &str) -> String {
    match LACKS.iter().find(|l| l.0 == s) {
        Some(l) => l.1.into(),
        None => trf!("el codificador del sistema ha fallado: {}", s),
    }
}

/// The library of a system, writing a file.
trait Encoder: Sized {
    fn open(file: &Path, s: &Shape) -> Result<Self, String>;
    /// So many frames alike: blue, green, red and nothing, from the top. The first one is number `at`.
    fn frames(&mut self, px: &[u8], at: u64, n: u32) -> Result<(), String>;
    /// The samples that go on, always before the frames of their time.
    fn sound(&mut self, v: &[i16]) -> Result<(), String>;
    /// All of it is in the file.
    fn finish(self) -> Result<(), String>;
}

/// Reads orders and obeys them until the end of the video. `false` if they stop before it.
fn serve<E: Encoder>(e: &mut Option<E>, s: &Shape, r: &mut impl Read) -> Result<bool, String> {
    let mut px = vec![0; s.bytes()];
    let mut at = 0;
    loop {
        let mut head = [0; 5];
        if r.read_exact(&mut head).is_err() {
            return Ok(false);
        }
        let n = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
        let Some(to) = e.as_mut() else { return Ok(false) };
        match head[0] {
            // The same picture as before, or a new one.
            b'R' | b'F' => {
                if head[0] == b'F' && r.read_exact(&mut px).is_err() {
                    return Ok(false);
                }
                to.frames(&px, at, n)?;
                at += n as u64;
            }
            b'S' if s.sound && n <= HZ * 10 => {
                let mut b = vec![0; n as usize * 2];
                if r.read_exact(&mut b).is_err() {
                    return Ok(false);
                }
                let v: Vec<i16> = b.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                to.sound(&v)?;
            }
            b'E' => {
                e.take().map_or(Ok(()), E::finish)?;
                return Ok(true);
            }
            _ => return Err("orders that are not known".into()),
        }
    }
}

/// Where the process answers.
static ANSWERS: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);
fn say(s: &str) {
    if let Some(o) = ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let _ = o.write_all(format!("{}\n", s.replace(['\n', '\r'], " ")).as_bytes()).and_then(|_| o.flush());
    }
}
/// The process itself: what goes after `OPTION`.
pub fn main(a: &[OsString]) -> ! {
    let decode = a.first().is_some_and(|s| s == "decode");
    let Some(mut out) = own::prepare(!decode) else { std::process::exit(2) };
    if decode {
        let r = a.get(1).ok_or("no file".to_string()).and_then(|f| {
            // As in the player: a list of other files is none.
            if crate::player::list_in(Path::new(f)) { Err("a list of other files".into()) } else { system::samples(Path::new(f)) }
        });
        if let Ok((hz, v)) = r {
            let mut b = hz.to_le_bytes().to_vec();
            b.extend(v.iter().flat_map(|s| s.to_le_bytes()));
            own::leave(out.write_all(&b).and_then(|_| out.flush()).is_err() as i32);
        }
        own::leave(1)
    }
    *ANSWERS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(out));
    let Some((file, s)) = a.split_first().and_then(|(f, a)| Some((PathBuf::from(f), Shape::read(a)?))) else { std::process::exit(2) };
    let r = system::Movie::open(&file, &s).and_then(|m| {
        say("ready");
        serve(&mut Some(m), &s, &mut std::io::stdin().lock())
    });
    match r {
        Ok(true) => say("done"),
        // Nobody is there to take it away.
        Ok(false) => drop(std::fs::remove_file(&file)),
        Err(e) => say(&e),
    }
    own::leave(0)
}

/// A sound: its samples, of one channel, and how many a second.
pub struct Sound {
    pub hz: u32,
    pub samples: Vec<i16>,
}
impl Sound {
    /// Of a WAV that is not compressed.
    pub fn of_wav(b: &[u8]) -> Option<Sound> {
        let n16 = |i: usize| Some(u16::from_le_bytes(*b.get(i..)?.first_chunk()?));
        let n32 = |i: usize| Some(u32::from_le_bytes(*b.get(i..)?.first_chunk()?));
        if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
            return None;
        }
        let mut at = 12usize;
        let mut form = None;
        loop {
            let (name, long, from) = (b.get(at..at + 4)?, n32(at + 4)? as usize, at + 8);
            if name == b"fmt " {
                // PCM, also said the long way.
                let kind = match n16(from)? {
                    0xFFFE => n16(from + 24)?,
                    k => k,
                };
                form = Some((n16(from + 2)? as usize, n32(from + 4)?, n16(from + 14)?)).filter(|f| kind == 1 && f.2 == 16 && (1..=8).contains(&f.0) && (1000..=384_000).contains(&f.1));
                form?;
            } else if name == b"data" {
                let (channels, hz, _) = form?;
                let data = &b[from..b.len().min(from.saturating_add(long))];
                return Some(Sound { hz, samples: mixed(data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)), channels) });
            }
            at = from.checked_add(long)?.checked_add(long & 1)?;
        }
    }
    /// Of a file of any other kind, with the library of the system, in a process of its own.
    pub fn of_file(file: &Path, stop: &AtomicBool) -> Option<Sound> {
        let mut c = command(&["decode".into(), file.into()]);
        let mut c = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let out = c.stdout.take()?;
        let read = std::thread::spawn(move || {
            let mut b = vec![];
            out.take(LONGEST as u64 * 2 + 4).read_to_end(&mut b).ok().map(|_| b)
        });
        while !read.is_finished() && !stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
        }
        if stop.load(Relaxed) {
            let _ = c.kill();
        }
        let b = read.join().ok()??;
        // It may have been left half way.
        let _ = c.kill();
        let _ = c.wait();
        let (hz, data) = b.split_first_chunk::<4>()?;
        let hz = u32::from_le_bytes(*hz);
        let samples: Vec<i16> = data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        ((1000..=384_000).contains(&hz) && !samples.is_empty()).then_some(Sound { hz, samples })
    }
    pub fn ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / self.hz as u64
    }
    /// The one that is heard at sample `n` of the video since it began.
    fn at(&self, n: u64) -> Option<f32> {
        let t = n as f64 * self.hz as f64 / HZ as f64;
        let (i, part) = (t as usize, t.fract() as f32);
        let a = *self.samples.get(i)? as f32;
        let b = self.samples.get(i + 1).map_or(a, |b| *b as f32);
        Some(a + (b - a) * part)
    }
}
/// Several channels in one.
fn mixed(v: impl Iterator<Item = i16>, channels: usize) -> Vec<i16> {
    if channels == 1 {
        return v.take(LONGEST).collect();
    }
    let v: Vec<i16> = v.take(LONGEST * channels).collect();
    v.chunks_exact(channels).map(|c| (c.iter().map(|s| *s as i32).sum::<i32>() / channels as i32) as i16).collect()
}

fn command(a: &[OsString]) -> std::process::Command {
    let mut c = crate::player::own_command();
    c.arg(OPTION).args(a);
    c
}

/// Where a video being written goes: to the process, as a rule.
pub struct Writer {
    s: Shape,
    out: Box<dyn Write + Send>,
    said: Receiver<String>,
    /// What has been given, in frames and in samples, and the time that it all lasts.
    frames: u64,
    samples: u64,
    ms: f64,
    /// Sounds, and the sample where each one begins.
    sounds: VecDeque<(u64, Sound)>,
    stop: Arc<AtomicBool>,
    _end: End,
}
/// The process and what it was writing, that go away with this, and the one that watches whether it is cancelled.
struct End {
    child: Option<Arc<Mutex<Child>>>,
    over: Arc<AtomicBool>,
    file: PathBuf,
}
impl Drop for End {
    fn drop(&mut self) {
        self.over.store(true, Relaxed);
        if let Some(c) = &self.child {
            let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
            let _ = c.kill();
            let _ = c.wait();
        }
        // It has another name if it is whole.
        let _ = std::fs::remove_file(&self.file);
    }
}
pub const STOPPED: &str = "Exportación cancelada";
impl Writer {
    /// Starts the process, that writes in `file`: a name that is not the one chosen.
    pub fn new(file: &Path, s: Shape, stop: &Arc<AtomicBool>) -> Result<Writer, String> {
        #[cfg(test)]
        if let Some(w) = tests::in_a_thread(file, s, stop) {
            return w;
        }
        let mut a: Vec<OsString> = vec![file.into()];
        a.extend(s.args());
        let mut c = command(&a);
        let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let (out, said) = (c.stdin.take().ok_or("no input")?, c.stdout.take().ok_or("no output")?);
        let child = Arc::new(Mutex::new(c));
        let over = Arc::new(AtomicBool::new(false));
        let (watched, stop2, over2) = (child.clone(), stop.clone(), over.clone());
        // Also while it does not take what it is given.
        std::thread::spawn(move || {
            while !over2.load(Relaxed) {
                if stop2.load(Relaxed) {
                    let _ = watched.lock().unwrap_or_else(|e| e.into_inner()).kill();
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        Writer::over(Box::new(out), said, End { child: Some(child), over, file: file.into() }, s, stop)
    }
    fn over(out: Box<dyn Write + Send>, said: impl Read + Send + 'static, end: End, s: Shape, stop: &Arc<AtomicBool>) -> Result<Writer, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for l in std::io::BufReader::new(said).lines() {
                let Ok(l) = l else { break };
                let _ = tx.send(l);
            }
        });
        let w = Writer { s, out, said: rx, frames: 0, samples: 0, ms: 0., sounds: VecDeque::new(), stop: stop.clone(), _end: end };
        w.hear("ready").map(|_| w)
    }
    /// Waits until it says that; anything else is why it cannot.
    fn hear(&self, what: &str) -> Result<(), String> {
        loop {
            if self.stop.load(Relaxed) {
                return Err(STOPPED.into());
            }
            match self.said.recv_timeout(Duration::from_millis(100)) {
                Ok(s) if s == what => return Ok(()),
                Ok(s) => return Err(told(&s)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(told("it closed")),
            }
        }
    }
    fn write(&mut self, tag: u8, n: u32, b: &[u8]) -> Result<(), String> {
        let [a, b1, c, d] = n.to_le_bytes();
        if self.out.write_all(&[tag, a, b1, c, d]).and_then(|_| self.out.write_all(b)).is_ok() {
            return Ok(());
        }
        // It says why before it goes.
        self.hear("ready").and(Err(told("it closed")))
    }
    /// A sound from here on.
    pub fn sound(&mut self, s: Sound) {
        self.sounds.push_back(((self.ms * HZ as f64 / 1000.) as u64, s));
    }
    /// A picture for a while. What is less than a frame is not lost: the time goes on.
    pub fn put(&mut self, px: &[u32], ms: u32) -> Result<(), String> {
        self.ms += ms as f64;
        if self.ms > MAX_LONG as f64 {
            return Err(TOO_LONG.into());
        }
        let mut n = ((self.ms * self.s.rate as f64 / 1000.).round() as u64).saturating_sub(self.frames);
        let mut new = true;
        while n > 0 {
            if self.stop.load(Relaxed) {
                return Err(STOPPED.into());
            }
            // By parts, with the sound of each one before it: an encoder waits for both to go on together.
            let k = n.min((self.s.rate as u64 / 4).max(1));
            // Every ten seconds of it.
            if self.frames / (self.s.rate as u64 * 10) != (self.frames + k) / (self.s.rate as u64 * 10) && std::fs::metadata(&self._end.file).is_ok_and(|m| m.len() > MAX_FILE) {
                return Err("el vídeo ocupa más de 8 GB: elige menos diapositivas o un tamaño menor".into());
            }
            if self.s.sound {
                let to = (self.frames + k) * HZ as u64 / self.s.rate as u64;
                let v: Vec<u8> = (self.samples..to).flat_map(|t| self.mix(t).to_le_bytes()).collect();
                self.write(b'S', v.len() as u32 / 2, &v)?;
                self.samples = to;
                self.sounds.retain(|(from, s)| to.saturating_sub(*from) * s.hz as u64 / (HZ as u64) < s.samples.len() as u64);
            }
            if new {
                let v: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
                self.write(b'F', k as u32, &v)?;
            } else {
                self.write(b'R', k as u32, &[])?;
            }
            (new, self.frames, n) = (false, self.frames + k, n - k);
        }
        Ok(())
    }
    fn mix(&self, t: u64) -> i16 {
        let v: f32 = self.sounds.iter().filter_map(|(from, s)| s.at(t.checked_sub(*from)?)).sum();
        v.clamp(i16::MIN as f32, i16::MAX as f32) as i16
    }
    /// The video is whole, and gets its name.
    pub fn finish(mut self, name: &Path) -> Result<(), String> {
        if self.frames == 0 {
            return Err("no hay nada que exportar".into());
        }
        self.write(b'E', 0, &[])?;
        let _ = self.out.flush();
        self.hear("done")?;
        std::fs::rename(&self._end.file, name).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
#[path = "movie/tests.rs"]
pub(crate) mod tests;
