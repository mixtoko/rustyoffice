//! The microphone on Linux and BSD: the program that PulseAudio, PipeWire or ALSA bring to record,
//! which gives the sound through its standard output.
use super::*;
use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::process::{Child, ChildStdout, Command, Stdio};

/// The first one that gives something is used.
const PROGRAMS: [(&str, &[&str]); 3] = [
    ("parec", &["--raw", "--format=s16le", "--rate=24000", "--channels=1", "--latency-msec=50", "--client-name=RustyOffice"]),
    ("pw-record", &["--raw", "--format=s16", "--rate=24000", "--channels=1", "-"]),
    ("arecord", &["-q", "-t", "raw", "-f", "S16_LE", "-r", "24000", "-c", "1"]),
];

/// A program that records, which ends when this goes.
pub(super) struct Program {
    child: Child,
    out: ChildStdout,
    /// Half a sample.
    odd: Option<u8>,
}
impl Program {
    /// Starts it. An error of kind `NotFound` is that it is not installed.
    pub(super) fn start(c: &mut Command) -> std::io::Result<Program> {
        let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let out = child.stdout.take().ok_or(ErrorKind::BrokenPipe)?;
        Ok(Program { child, out, odd: None })
    }
    /// Whether it has something to read, or has ended.
    fn ready(&self) -> bool {
        let mut p = libc::pollfd { fd: self.out.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one descriptor, open while this is.
        unsafe { libc::poll(&mut p, 1, WAIT.as_millis() as libc::c_int) > 0 }
    }
}
impl Source for Program {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
        if !self.ready() {
            return Ok(());
        }
        let mut b = [0u8; 8192];
        let from = self.odd.is_some() as usize;
        b[0] = self.odd.take().unwrap_or(0);
        let n = match self.out.read(&mut b[from..]) {
            Ok(0) => return Err(LOST),
            Ok(n) => from + n,
            Err(e) if e.kind() == ErrorKind::Interrupted => from,
            Err(_) => return Err(LOST),
        };
        self.odd = (n % 2 == 1).then(|| b[n - 1]);
        out.extend(b[..n].as_chunks::<2>().0.iter().map(|x| i16::from_le_bytes(*x)));
        Ok(())
    }
}
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
/// What has already been heard goes first.
struct Begun(Vec<i16>, Program);
impl Source for Begun {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
        out.append(&mut self.0);
        self.1.read(out)
    }
}
/// The first of those programs that gives a sound.
pub(super) fn first(programs: impl Iterator<Item = Command>, stop: &AtomicBool) -> Result<Box<dyn Source>, &'static str> {
    let mut why = NO_PROGRAM;
    for mut c in programs {
        let Ok(mut p) = Program::start(&mut c) else { continue };
        why = NO_MICROPHONE;
        let begun = std::time::Instant::now();
        let mut heard = vec![];
        while !stop.load(Relaxed) && begun.elapsed() < FIRST && p.read(&mut heard).is_ok() {
            if !heard.is_empty() {
                return Ok(Box::new(Begun(heard, p)));
            }
        }
        if stop.load(Relaxed) {
            break;
        }
    }
    Err(why)
}
/// Without a microphone, PulseAudio offers what the loudspeakers play: that is not one.
fn only_loudspeakers() -> bool {
    let o = Command::new("pactl").arg("get-default-source").stdin(Stdio::null()).stderr(Stdio::null()).output();
    o.is_ok_and(|o| o.stdout.trim_ascii().ends_with(b".monitor"))
}
pub(super) fn open(stop: &AtomicBool) -> Result<Box<dyn Source>, &'static str> {
    if only_loudspeakers() {
        return Err(NO_MICROPHONE);
    }
    first(PROGRAMS.iter().map(|(p, a)| {
        let mut c = Command::new(p);
        c.args(*a);
        c
    }), stop)
}
