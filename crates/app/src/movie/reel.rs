//! The frames of a video by their time, for a video that is being written: the process is asked for the one
//! that is seen at a moment and answers with it, however long it takes. Nothing here looks at a clock but to
//! give up on a decoder that does not answer.
use super::*;
use crate::player::{scaled, system as own, MAX_PIXELS};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::Instant;

/// A frame that begins this much after a moment is already the one of that moment: times are rounded.
const ROUNDING: u64 = 600;
/// What a frame lasts if nobody says it, in microseconds.
const USUAL: u64 = 40_000;
/// A jump further than this does not go through all the frames in between.
const FAR: u64 = 10_000_000;
/// How long a process may take to open a file, and to give a frame. The machine may be very busy.
const OPENING: Duration = Duration::from_secs(90);
const ANSWER: Duration = Duration::from_secs(60);

/// Why a clip stays still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// There is no library for videos in this system, or it is too old.
    NoLibrary,
    /// The system does not know how it is compressed.
    NoDecoder,
    /// The file is broken, or is none.
    Broken,
    /// Its decoder has died or does not answer.
    Silent,
    /// There are too many at the same time.
    TooMany,
}
const WHYS: [Why; 5] = [Why::NoLibrary, Why::NoDecoder, Why::Broken, Why::Silent, Why::TooMany];

/// A frame: from when and for how long it is seen, in microseconds, and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shot {
    pub at: u64,
    pub long: u64,
    pub w: u32,
    pub h: u32,
}
/// A picture as it is seen, if it is not too big: see `pixels`.
#[cfg_attr(not(any(windows, target_os = "macos", clip_check, test)), allow(dead_code))]
pub(super) fn upright(from: &[u8], (w, h, row): (usize, usize, usize), flip: bool, degrees: u32, out: &mut Vec<u8>) -> Option<(u32, u32)> {
    w.checked_mul(h).filter(|n| *n <= MAX_PIXELS)?;
    render::film::upright(from, (w, h, row), flip, degrees, out)
}
/// The library of a system, giving the frames of a file one after the other.
pub(super) trait Pictures: Sized {
    fn open(file: &Path, size: (u32, u32)) -> Result<Self, Why>;
    /// Milliseconds, or 0 if it is not known.
    fn length(&mut self) -> u64;
    /// Its size before it is scaled, or zeros.
    fn own(&mut self) -> (u32, u32);
    /// The size of the frames from the next jump on.
    fn size(&mut self, w: u32, h: u32);
    /// Goes to the frame that is seen at that moment.
    fn seek(&mut self, us: u64) -> Result<(), Why>;
    /// The next one, or none at the end: blue, green, red and nothing.
    fn next(&mut self, out: &mut Vec<u8>) -> Result<Option<Shot>, Why>;
}

/// What the process answers: first what is in the file, and then something each time it is asked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Open { length: u64 },
    /// Its pixels go after it.
    Frame { w: u32, h: u32 },
    /// The one it gave last.
    Same,
    /// The film ended at that moment. The last frame has already been given.
    Over { at: u64 },
    Not(Why),
}
const HEAD: usize = 17;
const ASKED: usize = 16;
impl Answer {
    fn write(&self) -> [u8; HEAD] {
        let (tag, a, b, t) = match *self {
            Answer::Open { length } => (b'O', 0, 0, length),
            Answer::Frame { w, h } => (b'F', w, h, 0),
            Answer::Same => (b'S', 0, 0, 0),
            Answer::Over { at } => (b'E', 0, 0, at),
            Answer::Not(y) => (b'X', WHYS.iter().position(|w| *w == y).unwrap_or(0) as u32, 0, 0),
        };
        let mut o = [0; HEAD];
        o[0] = tag;
        o[1..5].copy_from_slice(&a.to_le_bytes());
        o[5..9].copy_from_slice(&b.to_le_bytes());
        o[9..].copy_from_slice(&t.to_le_bytes());
        o
    }
    /// The pixels of a frame go to `px`. What is no answer is an error: nothing after it can be trusted.
    fn read(r: &mut impl Read, px: &mut Vec<u32>) -> std::io::Result<Answer> {
        let mut o = [0; HEAD];
        r.read_exact(&mut o)?;
        let n = |i: usize| u32::from_le_bytes([o[i], o[i + 1], o[i + 2], o[i + 3]]);
        let t = n(9) as u64 | (n(13) as u64) << 32;
        let bad = || std::io::Error::from(std::io::ErrorKind::InvalidData);
        Ok(match o[0] {
            b'O' => Answer::Open { length: t },
            b'S' => Answer::Same,
            b'E' => Answer::Over { at: t },
            b'X' => Answer::Not(*WHYS.get(n(1) as usize).ok_or_else(bad)?),
            b'F' => {
                let (w, h) = (n(1), n(5));
                let all = (w as usize).checked_mul(h as usize).filter(|n| (1..=MAX_PIXELS).contains(n)).ok_or_else(bad)?;
                px.clear();
                px.reserve_exact(all);
                let mut part = vec![0; (all * 4).min(1 << 18)];
                let mut left = all * 4;
                while left > 0 {
                    let part = &mut part[..left.min(1 << 18)];
                    r.read_exact(part)?;
                    render::film::from_bytes(part, px);
                    left -= part.len();
                }
                Answer::Frame { w, h }
            }
            _ => return Err(bad()),
        })
    }
}

/// Goes through the frames of a file to the one of each moment.
struct Finder<P> {
    p: P,
    size: (u32, u32),
    own: (u32, u32),
    /// The one of the last moment asked for, and the next one.
    now: Option<(Shot, Vec<u8>)>,
    ahead: Option<(Shot, Vec<u8>)>,
    spare: Vec<u8>,
    asked: Option<u64>,
    sent: bool,
    over: bool,
}
impl<P: Pictures> Finder<P> {
    fn pull(&mut self) -> Result<(), Why> {
        if self.ahead.is_some() || self.over {
            return Ok(());
        }
        let mut px = std::mem::take(&mut self.spare);
        match self.p.next(&mut px)? {
            Some(s) if px.len() == s.w as usize * s.h as usize * 4 && (1..=MAX_PIXELS * 4).contains(&px.len()) => self.ahead = Some((s, px)),
            Some(_) => return Err(Why::Broken),
            None => self.over = true,
        }
        Ok(())
    }
    fn at(&mut self, t: u64, size: (u32, u32)) -> Result<Answer, Why> {
        let size = scaled(size, Some(self.own));
        let last = self.asked.replace(t);
        if last.is_none_or(|l| t < l || t > l.saturating_add(FAR)) || size != self.size {
            // From its beginning it is already there.
            if last.is_some() || t > 0 || size != self.size {
                self.size = size;
                self.p.size(size.0, size.1);
                self.p.seek(t)?;
            }
            (self.now, self.ahead, self.over, self.sent) = (None, None, false, false);
        }
        loop {
            self.pull()?;
            // Before the first one there is, that one.
            let due = self.ahead.as_ref().is_some_and(|a| a.0.at <= t + ROUNDING || self.now.is_none());
            if !due {
                break;
            }
            if let Some(old) = std::mem::replace(&mut self.now, self.ahead.take()) {
                self.spare = old.1;
            }
            self.sent = false;
        }
        let Some((s, _)) = &self.now else { return if self.over { Ok(Answer::Over { at: t }) } else { Err(Why::Broken) } };
        if !std::mem::replace(&mut self.sent, true) {
            return Ok(Answer::Frame { w: s.w, h: s.h });
        }
        let end = s.at + if s.long == 0 { USUAL } else { s.long };
        Ok(if self.over && t + ROUNDING >= end { Answer::Over { at: end } } else { Answer::Same })
    }
}
/// The process: opens the file and answers until nobody asks.
pub(super) fn serve<P: Pictures>(file: &Path, r: &mut impl Read, w: &mut impl Write) -> std::io::Result<()> {
    let mut ask = [0; ASKED];
    let read = |b: &[u8; ASKED]| {
        let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        (n(0) as u64 | (n(4) as u64) << 32, (n(8), n(12)))
    };
    r.read_exact(&mut ask)?;
    let first = scaled(read(&ask).1, None);
    // A list of other files is no video, as in the player.
    let p = if crate::player::list_in(file) { Err(Why::Broken) } else { P::open(file, first) };
    let mut f = match p {
        Ok(mut p) => Finder { own: p.own(), p, size: first, now: None, ahead: None, spare: vec![], asked: None, sent: false, over: false },
        Err(y) => return w.write_all(&Answer::Not(y).write()).and_then(|_| w.flush()),
    };
    w.write_all(&Answer::Open { length: f.p.length() }.write())?;
    w.flush()?;
    while r.read_exact(&mut ask).is_ok() {
        let (t, size) = read(&ask);
        let a = f.at(t, size);
        w.write_all(&a.unwrap_or_else(Answer::Not).write())?;
        if let (Ok(Answer::Frame { .. }), Some((_, px))) = (a, &f.now) {
            w.write_all(px)?;
        }
        w.flush()?;
        if a.is_err() {
            break;
        }
    }
    Ok(())
}
/// What goes after `frames`.
pub(super) fn main(a: &[OsString], out: &mut impl Write) -> ! {
    let r = a.first().map(|f| serve::<super::system::Reel>(Path::new(f), &mut std::io::stdin().lock(), out));
    own::leave(!matches!(r, Some(Ok(()))) as i32)
}

/// What is seen of a film at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    /// A new frame of that size, in the buffer.
    New(usize, usize),
    /// The one before.
    Same,
    /// It ended at that moment, in microseconds.
    Over(u64),
}
/// A video being read: its process, that goes away with this.
pub struct Reel {
    child: Option<Child>,
    to: Box<dyn Write + Send>,
    said: Receiver<(Answer, Vec<u32>)>,
    /// Buffers that go back to be filled again.
    back: SyncSender<Vec<u32>>,
    stop: Arc<AtomicBool>,
    /// Milliseconds, or 0.
    pub length: u64,
}
impl Drop for Reel {
    fn drop(&mut self) {
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
impl Reel {
    /// Opens a file for frames of that size. It takes as long as the library does.
    pub fn open(file: &Path, size: (u32, u32), stop: &Arc<AtomicBool>) -> Result<Reel, Why> {
        #[cfg(test)]
        return tests::a_reel(file, size, stop);
        #[cfg(not(test))]
        {
            let mut c = command(&["frames".into(), file.into()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| Why::Silent)?;
            let (Some(to), Some(out)) = (c.stdin.take(), c.stdout.take()) else { return Err(Why::Silent) };
            Reel::over(Some(c), Box::new(to), out, size, stop)
        }
    }
    pub(super) fn over(child: Option<Child>, to: Box<dyn Write + Send>, mut out: impl Read + Send + 'static, size: (u32, u32), stop: &Arc<AtomicBool>) -> Result<Reel, Why> {
        let (tx, said) = sync_channel(1);
        let (back, spare) = sync_channel::<Vec<u32>>(2);
        std::thread::spawn(move || {
            loop {
                let mut px = spare.try_recv().unwrap_or_default();
                let Ok(a) = Answer::read(&mut out, &mut px) else { break };
                if tx.send((a, px)).is_err() {
                    break;
                }
            }
        });
        let mut r = Reel { child, to, said, back, stop: stop.clone(), length: 0 };
        r.ask(0, size)?;
        match r.hear(OPENING)?.0 {
            Answer::Open { length } => r.length = length,
            Answer::Not(y) => return Err(y),
            _ => return Err(Why::Silent),
        }
        Ok(r)
    }
    fn ask(&mut self, us: u64, (w, h): (u32, u32)) -> Result<(), Why> {
        let mut b = [0; ASKED];
        b[..8].copy_from_slice(&us.to_le_bytes());
        b[8..12].copy_from_slice(&w.to_le_bytes());
        b[12..].copy_from_slice(&h.to_le_bytes());
        self.to.write_all(&b).and_then(|_| self.to.flush()).map_err(|_| Why::Silent)
    }
    /// Waits for an answer. Cancelled, it does not: the export ends by itself.
    fn hear(&self, most: Duration) -> Result<(Answer, Vec<u32>), Why> {
        let until = Instant::now() + most;
        loop {
            match self.said.recv_timeout(Duration::from_millis(100)) {
                Ok(a) => return Ok(a),
                Err(RecvTimeoutError::Timeout) if !self.stop.load(Relaxed) && Instant::now() < until => {}
                Err(_) => return Err(Why::Silent),
            }
        }
    }
    /// What is seen at a moment, in microseconds. The size is that of the whole picture where it goes.
    pub fn at(&mut self, us: u64, size: (u32, u32), px: &mut Vec<u32>) -> Result<Seen, Why> {
        self.ask(us, size)?;
        let (a, mut new) = self.hear(ANSWER)?;
        Ok(match a {
            Answer::Frame { w, h } => {
                std::mem::swap(px, &mut new);
                let _ = self.back.try_send(new);
                Seen::New(w as usize, h as usize)
            }
            Answer::Same => Seen::Same,
            Answer::Over { at } => Seen::Over(at),
            Answer::Not(y) => return Err(y),
            Answer::Open { .. } => return Err(Why::Silent),
        })
    }
}
#[cfg(test)]
#[path = "reel_tests.rs"]
pub(crate) mod tests;
