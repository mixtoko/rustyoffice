//! The process that plays a video of a slide show. The program starts itself with `OPTION` and a
//! file; the media library of the system, loaded only here, decodes it, plays its sound and gives
//! the frames, already scaled, that go out through the standard output. Orders come in through
//! the standard input, a line each, and when it ends so does this process: it never outlives the
//! show. The file may be of anybody: whatever happens to its decoder happens here.
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "player/gstreamer.rs"]
pub(crate) mod system;
#[cfg(windows)]
#[path = "player/media_foundation.rs"]
pub(crate) mod system;
#[cfg(target_os = "macos")]
#[path = "player/av_foundation.rs"]
pub(crate) mod system;
// Those of the other systems, only to check their types: see `platform`.
#[cfg(all(clip_check, not(windows)))]
#[path = "player/media_foundation.rs"]
pub(crate) mod media_foundation;
#[cfg(all(clip_check, not(target_os = "macos")))]
#[path = "player/av_foundation.rs"]
pub(crate) mod av_foundation;

pub mod still;

/// The option that starts it. It is not in the help: nobody else has a use for it.
pub const OPTION: &str = "--media-player";
/// With this in the environment nothing sounds, and a capture of a slide show plays its videos.
pub const SILENT: &str = "RUSTYOFFICE_SILENT_MEDIA";
/// Most pixels of a frame: those of a 4K screen.
pub const MAX_PIXELS: usize = 3840 * 2160;
/// Up to here a frame is always scaled to the size on the screen; over it, only a video that has
/// that many pixels of its own.
const FULL_HD: usize = 1920 * 1080;
/// Looping something shorter would only keep the machine busy.
const MIN_LOOP: u64 = 200;
/// How often it tells where it is.
const TELL: Duration = Duration::from_millis(250);
/// How long a library may take to open a file, however many ways it tries.
const OPENING: Duration = Duration::from_secs(30);

/// How to play a file. Times are in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub file: PathBuf,
    /// Size of the whole picture on the screen.
    pub size: (u32, u32),
    /// Where it begins and ends, if a part is cut out.
    pub from: u64,
    pub to: Option<u64>,
    /// What is cut out at its end, when `to` was not known because its length was not.
    pub cut: u64,
    /// How long it takes to come and to go, in light and in sound.
    pub fade: (u64, u64),
    pub volume: f32,
    pub mute: bool,
    pub looping: bool,
    pub silent: bool,
    /// Only its first frame, as large as it is but no more than `size`.
    pub still: bool,
}
impl Options {
    pub fn args(&self) -> Vec<std::ffi::OsString> {
        let mut v: Vec<std::ffi::OsString> = vec![OPTION.into(), self.file.clone().into()];
        v.push(format!("size={}x{}", self.size.0, self.size.1).into());
        v.push(format!("from={}", self.from).into());
        v.extend(self.to.map(|t| format!("to={t}").into()));
        v.extend((self.cut > 0).then(|| format!("cut={}", self.cut).into()));
        v.extend((self.fade != (0, 0)).then(|| format!("fade={}x{}", self.fade.0, self.fade.1).into()));
        v.push(format!("volume={}", self.volume).into());
        v.extend([(self.mute, "mute"), (self.looping, "loop"), (self.silent, "silent"), (self.still, "still")].iter().filter(|x| x.0).map(|x| x.1.into()));
        v
    }
    fn read(a: &[std::ffi::OsString]) -> Option<Options> {
        let mut o = Options { file: a.first()?.into(), size: (1280, 720), from: 0, to: None, cut: 0, fade: (0, 0), volume: 1., mute: false, looping: false, silent: false, still: false };
        for s in &a[1..] {
            let s = s.to_str()?;
            let (k, v) = s.split_once('=').unwrap_or((s, ""));
            match k {
                "size" => o.size = size(v)?,
                "from" => o.from = v.parse().ok()?,
                "to" => o.to = Some(v.parse().ok()?),
                "cut" => o.cut = v.parse().ok()?,
                "fade" => o.fade = size(v).map(|(a, b)| (a.into(), b.into()))?,
                "volume" => o.volume = volume(v)?,
                "mute" => o.mute = true,
                "loop" => o.looping = true,
                "silent" => o.silent = true,
                "still" => o.still = true,
                _ => return None,
            }
        }
        Some(o)
    }
}
fn size(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}
fn volume(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0., 1.))
}

/// What the show asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Play,
    Pause,
    Seek(u64),
    Volume(f32),
    Mute(bool),
    /// Whether its frames are wanted: not while its slide is out of sight.
    Show(bool),
    /// The size of the whole picture on the screen.
    Size(u32, u32),
}
impl Order {
    pub fn line(&self) -> String {
        match self {
            Order::Play => "play\n".into(),
            Order::Pause => "pause\n".into(),
            Order::Seek(t) => format!("seek {t}\n"),
            Order::Volume(v) => format!("volume {v}\n"),
            Order::Mute(b) => format!("mute {}\n", *b as u8),
            Order::Show(b) => format!("show {}\n", *b as u8),
            Order::Size(w, h) => format!("size {w}x{h}\n"),
        }
    }
    fn read(s: &str) -> Option<Order> {
        let (k, v) = s.trim().split_once(' ').unwrap_or((s.trim(), ""));
        Some(match k {
            "play" => Order::Play,
            "pause" => Order::Pause,
            "seek" => Order::Seek(v.parse().ok()?),
            "volume" => Order::Volume(volume(v)?),
            "mute" => Order::Mute(v == "1"),
            "show" => Order::Show(v == "1"),
            "size" => size(v).map(|(w, h)| Order::Size(w, h))?,
            _ => return None,
        })
    }
}

/// What comes out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    /// Ready to play: how long it is (0 if it is not known) and whether it has a picture.
    Ready { length: u64, picture: bool },
    /// A frame of that size at that time; its pixels go after it.
    Frame { w: usize, h: usize, at: u64 },
    At(u64),
    /// It has played to its end.
    Ended,
    /// It cannot be played here: there is no library for it, or it does not know this file.
    Unknown,
}
/// Bytes of each message before the pixels.
const HEAD: usize = 20;
impl Said {
    pub fn write(&self) -> [u8; HEAD] {
        let (tag, a, b, t) = match *self {
            Said::Ready { length, picture } => (b"RDY.", picture as u32, 0, length),
            Said::Frame { w, h, at } => (b"FRM.", w as u32, h as u32, at),
            Said::At(t) => (b"AT..", 0, 0, t),
            Said::Ended => (b"END.", 0, 0, 0),
            Said::Unknown => (b"UNK.", 0, 0, 0),
        };
        let mut o = [0; HEAD];
        o[..4].copy_from_slice(tag);
        o[4..8].copy_from_slice(&a.to_le_bytes());
        o[8..12].copy_from_slice(&b.to_le_bytes());
        o[12..].copy_from_slice(&t.to_le_bytes());
        o
    }
    /// Reads a message, and the pixels of a frame into `px`. An error is also what is no message:
    /// nothing that comes after it can be trusted.
    pub fn read(r: &mut impl Read, px: &mut Vec<u32>) -> std::io::Result<Said> {
        let mut o = [0; HEAD];
        r.read_exact(&mut o)?;
        let n = |i: usize| u32::from_le_bytes([o[i], o[i + 1], o[i + 2], o[i + 3]]);
        let t = n(12) as u64 | (n(16) as u64) << 32;
        Ok(match &o[..4] {
            b"RDY." => Said::Ready { length: t, picture: n(4) == 1 },
            b"AT.." => Said::At(t),
            b"END." => Said::Ended,
            b"UNK." => Said::Unknown,
            b"FRM." => {
                let (w, h) = (n(4) as usize, n(8) as usize);
                if w == 0 || h == 0 || w.checked_mul(h).is_none_or(|n| n > MAX_PIXELS) {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                px.clear();
                px.reserve_exact(w * h);
                let mut part = vec![0; (w * h * 4).min(1 << 18)];
                let mut left = w * h * 4;
                while left > 0 {
                    let part = &mut part[..left.min(1 << 18)];
                    r.read_exact(part)?;
                    render::film::from_bytes(part, px);
                    left -= part.len();
                }
                Said::Frame { w, h, at: t }
            }
            _ => return Err(std::io::ErrorKind::InvalidData.into()),
        })
    }
}

/// What an engine gives each time it is asked.
enum Next {
    /// A frame of that size, whose pixels (blue, green, red and nothing) are in the buffer.
    Frame(u32, u32),
    Nothing,
    Ended,
    Broken,
}
/// The media library of a system with a file open in it.
trait Engine: Sized {
    /// Opens the file and waits until it could play. If it cannot be played here, why: for whoever
    /// looks into it, not for the show.
    fn open(o: &Options) -> Result<Self, String>;
    /// Milliseconds, if it is known.
    fn length(&mut self) -> Option<u64>;
    /// The size of its picture, if it has one.
    fn picture(&mut self) -> Option<(u32, u32)>;
    /// The size of the next frames.
    fn size(&mut self, w: u32, h: u32);
    fn play(&mut self, on: bool);
    fn seek(&mut self, ms: u64);
    fn volume(&mut self, volume: f32, mute: bool);
    fn position(&mut self) -> u64;
    /// The next frame when its time comes, or what happens before `wait` goes by.
    fn next(&mut self, wait: Duration, out: &mut Vec<u8>) -> Next;
}

/// The size to scale to: that on the screen, unless it is only to make the picture bigger.
pub(crate) fn scaled((w, h): (u32, u32), own: Option<(u32, u32)>) -> (u32, u32) {
    let area = |w: u32, h: u32| w as f64 * h as f64;
    let most = own.map_or(0., |o| area(o.0, o.1)).clamp(FULL_HD as f64, MAX_PIXELS as f64);
    let k = (most / area(w.max(1), h.max(1))).sqrt().min(1.);
    let (w, h) = ((w as f64 * k) as u32, (h as f64 * k) as u32);
    // One side alone may be very long.
    (w.clamp(2, 8192), h.clamp(2, 8192).min((MAX_PIXELS as u32 / w.clamp(2, 8192)).max(2)))
}

/// The size asked for, if the picture is of the same shape; if not, one of its shape that has as much
/// detail: the show stretches it, and the systems that keep the shape do not add black sides.
#[cfg_attr(not(any(windows, target_os = "macos", clip_check, test)), allow(dead_code))]
fn alike((w, h): (u32, u32), own: Option<(u32, u32)>) -> (u32, u32) {
    let Some((ow, oh)) = own.filter(|o| o.0 > 0 && o.1 > 0) else { return (w, h) };
    let (kw, kh) = (w as f64 / ow as f64, h as f64 / oh as f64);
    // A pixel more or less is only the rounding.
    if (kw * oh as f64 - h as f64).abs() < 1.5 || (kh * ow as f64 - w as f64).abs() < 1.5 {
        return (w, h);
    }
    let k = kw.max(kh).min((MAX_PIXELS as f64 / (ow as f64 * oh as f64)).sqrt());
    (((ow as f64 * k) as u32).clamp(2, 8192), ((oh as f64 * k) as u32).clamp(2, 8192))
}
/// A size with square pixels, for one whose pixels are `x` by `y`: that side which grows does, so that no
/// detail is lost.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn square((w, h): (u32, u32), (x, y): (u32, u32)) -> (u32, u32) {
    let grown = |a: u32, x: u32, y: u32| (a as u64 * x as u64 / y as u64).min(1 << 15) as u32;
    match (x, y) {
        (0, _) | (_, 0) => (w, h),
        _ if x >= y => (grown(w, x, y), h),
        _ => (w, grown(h, y, x)),
    }
}
/// From seconds, if it is a time.
#[cfg_attr(not(any(windows, target_os = "macos", clip_check, test)), allow(dead_code))]
fn milliseconds(s: f64) -> Option<u64> {
    (s.is_finite() && s >= 0.).then(|| (s * 1000.).min(1e15) as u64)
}
/// A list of videos somewhere else (HLS, DASH, ASX…) is a text: a file that says it is a video and is
/// one would read other files, or call the network.
fn is_list(start: &[u8]) -> bool {
    let start = start.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(start).trim_ascii_start();
    [&b"#"[..], b"<", b"[", b"v=0", b"\xFF\xFE", b"\xFE\xFF", b"http", b"file:", b"RTSP"].iter().any(|x| start.starts_with(x))
}
pub(crate) fn list_in(f: &Path) -> bool {
    let mut b = vec![];
    std::fs::File::open(f).and_then(|f| f.take(4096).read_to_end(&mut b)).is_ok() && is_list(&b)
}

/// Where the part of a film that plays ends, if it is known.
pub fn end_of(from: u64, to: Option<u64>, cut: u64, length: u64) -> Option<u64> {
    to.or_else(|| (length > 0).then(|| length.saturating_sub(cut))).filter(|t| *t > from)
}
/// How much of it is seen and heard at a moment, from 0 to 1, as it comes and as it goes.
pub(crate) fn faded(at: u64, from: u64, end: Option<u64>, (come, go): (u64, u64)) -> f32 {
    let part = |t: u64, all: u64| if all == 0 { 1. } else { (t as f32 / all as f32).min(1.) };
    part(at.saturating_sub(from), come) * end.map_or(1., |e| part(e.saturating_sub(at), go))
}
/// Takes the pixels of a frame that much towards black.
fn darken(px: &mut [u8], k: f32) {
    let k = (k * 256.) as u32;
    if k < 256 {
        px.iter_mut().for_each(|c| *c = (*c as u32 * k >> 8) as u8);
    }
}
/// Says what fails in the standard error. The show does not listen to it.
fn complain(why: &str) {
    let _ = writeln!(std::io::stderr(), "{OPTION}: {why}");
}

/// Plays until the orders or what listens to it end.
fn run<E: Engine>(o: &Options, orders: &Receiver<Order>, out: &mut impl Write) -> std::io::Result<()> {
    let mut tell = |s: Said, px: &[u8]| out.write_all(&s.write()).and_then(|_| out.write_all(px)).and_then(|_| out.flush());
    let opened = if list_in(&o.file) { Err("a list of other files".into()) } else { E::open(o) };
    let mut e = match opened {
        Ok(e) => e,
        Err(why) => {
            complain(&why);
            return tell(Said::Unknown, &[]);
        }
    };
    if o.still {
        return still::run(&mut e, o, &mut tell);
    }
    let own = e.picture();
    let mut wish = scaled(o.size, own);
    e.size(wish.0, wish.1);
    let length = e.length().unwrap_or(0);
    let end = end_of(o.from, o.to, o.cut, length);
    // Without anything cut, it is the film that says when it is over.
    let to = o.to.or(end.filter(|_| o.cut > 0));
    let fades = o.fade != (0, 0);
    let level = |at: u64| if fades { faded(at, o.from, end, o.fade) } else { 1. };
    e.volume(o.volume * level(o.from), o.mute);
    tell(Said::Ready { length, picture: own.is_some() }, &[])?;
    if o.from > 0 {
        e.seek(o.from);
    }
    e.play(true);
    let (mut playing, mut shown, mut loud) = (true, true, (o.volume, o.mute));
    // Paused, a frame is still to come after a jump: until when it is waited for.
    let mut awaited: Option<Instant> = None;
    let mut told = Instant::now();
    let mut px = vec![];
    loop {
        let first = if playing || awaited.is_some_and(|t| t > Instant::now()) {
            orders.try_recv().ok()
        } else {
            match orders.recv_timeout(Duration::from_secs(3600)) {
                Ok(o) => Some(o),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        };
        if !playing && awaited.is_some_and(|t| t <= Instant::now()) {
            awaited = None;
            if own.is_some() {
                complain("no frame after a jump");
            }
        }
        let mut jump = None;
        let mut size = None;
        for x in first.into_iter().chain(orders.try_iter()) {
            match x {
                Order::Play | Order::Pause => playing = x == Order::Play,
                // Of many, as while the bar is dragged, only the last one counts.
                Order::Seek(t) => jump = Some(t),
                Order::Volume(v) => loud.0 = v,
                Order::Mute(m) => loud.1 = m,
                Order::Show(s) => shown = s,
                Order::Size(w, h) => size = Some(scaled((w, h), own)),
            }
        }
        let at = if fades { jump.unwrap_or_else(|| e.position()) } else { 0 };
        e.volume(loud.0 * level(at), loud.1);
        if let Some(s) = size.filter(|s| *s != wish) {
            wish = s;
            e.size(s.0, s.1);
            // The one in view again, at its new size.
            jump = jump.or_else(|| (!playing).then(|| e.position()));
        }
        if let Some(t) = jump {
            e.seek(t.max(o.from));
            awaited = Some(Instant::now() + Duration::from_secs(5));
        }
        e.play(playing);
        let mut over = false;
        match e.next(Duration::from_millis(40), &mut px) {
            Next::Frame(w, h) => {
                if !playing {
                    awaited = None;
                }
                if shown && px.len() == w as usize * h as usize * 4 && px.len() <= MAX_PIXELS * 4 {
                    told = Instant::now();
                    let at = e.position();
                    darken(&mut px, level(at));
                    tell(Said::Frame { w: w as usize, h: h as usize, at }, &px)?;
                }
            }
            Next::Nothing => {}
            Next::Ended => over = true,
            Next::Broken => {
                complain("broken while it played");
                return Err(std::io::ErrorKind::Other.into());
            }
        }
        let at = e.position();
        over |= playing && to.is_some_and(|t| at >= t);
        if over {
            if o.looping && at.saturating_sub(o.from) >= MIN_LOOP {
                e.seek(o.from);
            } else {
                playing = false;
                e.play(false);
                tell(Said::Ended, &[])?;
            }
        }
        if playing && told.elapsed() >= TELL {
            told = Instant::now();
            tell(Said::At(at), &[])?;
        }
    }
}

/// The process itself: what goes after `OPTION`. It ends when nobody listens.
pub fn main(a: &[std::ffi::OsString]) -> ! {
    let Some(mut o) = Options::read(a) else { std::process::exit(2) };
    o.silent |= std::env::var_os(SILENT).is_some();
    let Some(mut out) = system::prepare(false) else { std::process::exit(2) };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            if let Some(x) = Order::read(&l) {
                let _ = tx.send(x);
            }
        }
        // Also with a decoder that does not answer, and without waiting for it.
        system::leave(0)
    });
    let r = run::<system::System>(&o, &rx, &mut out);
    system::leave(r.is_err() as i32)
}
/// Whether there is somebody to play for: a window, or a capture that asks for it. And whether it has to be quiet.
pub fn wanted(window: bool) -> Option<bool> {
    let silent = std::env::var_os(SILENT).is_some();
    (window || silent).then_some(silent)
}
/// The command that plays a file.
pub fn command(o: &Options) -> std::process::Command {
    let mut c = own_command();
    c.args(o.args());
    c
}
/// This program again, for something that a library of the system does.
pub fn own_command() -> std::process::Command {
    // Also when the program has been replaced by a new version since it started.
    #[cfg(target_os = "linux")]
    let exe = Path::new("/proc/self/exe").to_path_buf();
    #[cfg(not(target_os = "linux"))]
    let exe = std::env::current_exe().unwrap_or_else(|_| Path::new("rustyoffice").to_path_buf());
    let mut c = std::process::Command::new(exe);
    // Without a display it cannot open a window, whatever the file or a plugin wants.
    c.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").env_remove("WAYLAND_SOCKET");
    system::environment(&mut c);
    c
}

#[cfg(test)]
#[path = "player/tests.rs"]
mod tests;
