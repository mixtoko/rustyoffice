//! The process that reads aloud. The program starts itself with `OPTION`; the voices are those of
//! the system, loaded or called only here. Orders come in through the standard input and news go
//! out through the standard output, a line each. When its orders end it stops speaking and ends.
//! The text may be of anybody: it goes to the voice as text, never as orders for it.
use std::io::{BufRead, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "speaker/speechd.rs"]
mod system;
#[cfg(windows)]
#[path = "speaker/sapi.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "speaker/av_speech.rs"]
mod system;
// Those of the other systems, only to check their types: see `platform`.
#[cfg(all(clip_check, not(windows)))]
#[path = "speaker/sapi.rs"]
mod sapi;
#[cfg(all(clip_check, not(target_os = "macos")))]
#[path = "speaker/av_speech.rs"]
mod av_speech;

/// The option that starts it. It is not in the help: nobody else has a use for it.
pub const OPTION: &str = "--speaker";
/// With this in the environment nothing sounds: a voice that says nothing goes through the words.
pub const SILENT: &str = "RUSTYOFFICE_SILENT_SPEECH";
/// Voices that are offered, and the longest name of one.
const MAX_VOICES: usize = 2000;
const MAX_NAME: usize = 300;
/// How long it may go on without its orders, if the voice does not answer.
const FAREWELL: Duration = Duration::from_millis(1500);

/// A voice of the system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voice {
    pub id: String,
    /// `es-ES`, `en`…
    pub lang: String,
    pub name: String,
}
/// A phrase to say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Speech {
    pub n: u32,
    /// 100 is the usual one.
    pub speed: u32,
    /// Empty: that of the system.
    pub lang: String,
    /// Identifier of the voice; empty: the usual one for the language.
    pub voice: String,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// It is said after what is being said.
    Say(Speech),
    /// To be quiet, and forget what was to be said.
    Stop,
}
/// A text that is one field of one line.
fn field(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c }).collect()
}
impl Order {
    pub fn line(&self) -> String {
        match self {
            Order::Say(s) => format!("say\t{}\t{}\t{}\t{}\t{}\n", s.n, s.speed, field(&s.lang), field(&s.voice), field(&s.text)),
            Order::Stop => "stop\n".into(),
        }
    }
    fn read(s: &str) -> Option<Order> {
        let mut v = s.split('\t');
        Some(match v.next()? {
            "stop" => Order::Stop,
            "say" => {
                let (n, speed) = (v.next()?.parse().ok()?, v.next()?.parse::<u32>().ok()?.clamp(25, 400));
                let (lang, voice, text) = (v.next()?, v.next()?, v.next()?);
                Order::Say(Speech { n, speed, lang: lang.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(20).collect(), voice: voice.into(), text: text.into() })
            }
            _ => return None,
        })
    }
}

/// What comes out of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Voice(Voice),
    /// Those were all the voices: it can speak.
    Ready,
    /// There is nothing here that speaks, or it has no voices.
    Missing,
    /// It has begun to say that phrase.
    Began(u32),
    /// It is at the word that begins at that byte of it.
    Word(u32, usize),
    Ended(u32),
    /// The voice does not work any more.
    Broken,
}
impl Said {
    pub fn line(&self) -> String {
        match self {
            Said::Voice(v) => format!("voice\t{}\t{}\t{}\n", field(&v.id), field(&v.lang), field(&v.name)),
            Said::Ready => "ready\n".into(),
            Said::Missing => "missing\n".into(),
            Said::Began(n) => format!("began\t{n}\n"),
            Said::Word(n, at) => format!("word\t{n}\t{at}\n"),
            Said::Ended(n) => format!("ended\t{n}\n"),
            Said::Broken => "broken\n".into(),
        }
    }
    pub fn read(s: &str) -> Option<Said> {
        let mut v = s.trim_end_matches(['\n', '\r']).split('\t');
        Some(match v.next()? {
            "voice" => Said::Voice(Voice { id: v.next()?.into(), lang: v.next()?.into(), name: v.next()?.into() }),
            "ready" => Said::Ready,
            "missing" => Said::Missing,
            "began" => Said::Began(v.next()?.parse().ok()?),
            "word" => Said::Word(v.next()?.parse().ok()?, v.next()?.parse().ok()?),
            "ended" => Said::Ended(v.next()?.parse().ok()?),
            "broken" => Said::Broken,
            _ => return None,
        })
    }
}

/// Whether a voice of one language is for a text in another: `es-ES` and `es`.
pub fn speaks(voice: &str, text: &str) -> bool {
    let main = |s: &str| match s.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase().as_str() {
        "cmn" => "zh".to_string(),
        "nb" | "nn" => "no".into(),
        s => s.into(),
    };
    !text.is_empty() && main(voice) == main(text)
}

/// The voice for a language, better if it is of the same country. That of the system goes first in its list.
fn for_language<'a>(mut v: impl Iterator<Item = &'a Voice> + Clone, lang: &str) -> Option<&'a Voice> {
    v.clone().find(|v| !lang.is_empty() && v.lang.eq_ignore_ascii_case(lang)).or_else(|| v.find(|v| speaks(&v.lang, lang)))
}

/// What an engine tells each time it is asked.
#[derive(Clone, Debug, PartialEq)]
enum Next {
    Nothing,
    Began(u32),
    Word(u32, usize),
    Ended(u32),
}
/// The voices of a system. An error is that it does not work any more, and why: for whoever looks into it.
trait Engine: Sized {
    fn open() -> Result<(Self, Vec<Voice>), String>;
    /// Says it after what is being said.
    fn say(&mut self, s: &Speech) -> Result<(), String>;
    /// Quiet at once.
    fn stop(&mut self) -> Result<(), String>;
    /// What happens, before `wait` goes by.
    fn next(&mut self, wait: Duration) -> Result<Next, String>;
}

/// The byte of a text at some place in UTF-16, which is how Windows and macOS count.
#[cfg_attr(not(any(windows, target_os = "macos", clip_check, test)), allow(dead_code))]
fn from_utf16(s: &str, at: usize) -> usize {
    let mut n = 0;
    s.char_indices().find(|(_, c)| {
        n += c.len_utf16();
        n > at
    }).map_or(s.len(), |x| x.0)
}

/// Says what fails in the standard error. The window does not listen to it.
fn complain(why: &str) {
    let _ = writeln!(std::io::stderr(), "{OPTION}: {why}");
}
/// Speaks until the orders or what listens to it end.
fn run<E: Engine>(orders: &Receiver<Order>, out: &mut impl Write) -> std::io::Result<()> {
    let mut tell = |s: Said| out.write_all(s.line().as_bytes()).and_then(|_| out.flush());
    let (mut e, voices) = match E::open() {
        Ok(x) if !x.1.is_empty() => x,
        x => {
            complain(&x.err().unwrap_or_else(|| "no voices".into()));
            return tell(Said::Missing);
        }
    };
    for v in voices.into_iter().filter(|v| v.id.len() <= MAX_NAME && v.name.len() <= MAX_NAME && v.lang.len() <= 40 && field(&v.id) == v.id).take(MAX_VOICES) {
        tell(Said::Voice(v))?;
    }
    tell(Said::Ready)?;
    // What it has been told and has not said.
    let mut left: Vec<u32> = vec![];
    let r = loop {
        let first = if left.is_empty() {
            match orders.recv_timeout(Duration::from_secs(3600)) {
                Ok(o) => Some(o),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break e.stop(),
            }
        } else {
            match orders.try_recv() {
                Ok(o) => Some(o),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break e.stop(),
            }
        };
        let mut done = Ok(());
        for o in first.into_iter().chain(orders.try_iter()) {
            done = done.and_then(|_| match o {
                Order::Stop => {
                    left.clear();
                    e.stop()
                }
                Order::Say(s) => {
                    left.push(s.n);
                    e.say(&s)
                }
            });
        }
        if left.is_empty() && done.is_ok() {
            continue;
        }
        match done.and_then(|_| e.next(Duration::from_millis(30))) {
            // Of what it was told to forget, nothing is said.
            Ok(Next::Began(n)) if left.contains(&n) => tell(Said::Began(n))?,
            Ok(Next::Word(n, at)) if left.contains(&n) => tell(Said::Word(n, at))?,
            Ok(Next::Ended(n)) if left.contains(&n) => {
                left.retain(|x| *x != n);
                tell(Said::Ended(n))?;
            }
            Ok(_) => {}
            Err(why) => break Err(why),
        }
    };
    if let Err(why) = r {
        complain(&why);
        tell(Said::Broken)?;
    }
    Ok(())
}

/// One that says nothing, for the captures: it goes through the words at the pace of a voice.
struct Silent {
    waiting: std::collections::VecDeque<Speech>,
    /// Byte of the one that is being said, and when that word is over.
    at: Option<(usize, Instant)>,
}
impl Engine for Silent {
    fn open() -> Result<(Silent, Vec<Voice>), String> {
        let v = |id: &str, lang: &str| Voice { id: id.into(), lang: lang.into(), name: id.into() };
        Ok((Silent { waiting: Default::default(), at: None }, vec![v("Alba", "es-ES"), v("Bruno", "es-ES"), v("Carla", "es-MX"), v("Daisy", "en-GB")]))
    }
    fn say(&mut self, s: &Speech) -> Result<(), String> {
        self.waiting.push_back(s.clone());
        Ok(())
    }
    fn stop(&mut self) -> Result<(), String> {
        self.waiting.clear();
        self.at = None;
        Ok(())
    }
    fn next(&mut self, wait: Duration) -> Result<Next, String> {
        let Some(s) = self.waiting.front() else { return Ok(Next::Nothing) };
        let n = s.n;
        let Some((at, until)) = self.at else {
            self.at = Some((0, Instant::now()));
            return Ok(Next::Began(n));
        };
        let left = until.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            std::thread::sleep(left.min(wait));
            return Ok(Next::Nothing);
        }
        let word = document::aloud::words(&s.text, at).next();
        Ok(match word {
            Some((a, b)) => {
                self.at = Some((b, Instant::now() + Duration::from_millis((40 + 60 * s.text[a..b].chars().count() as u64) * 100 / s.speed.max(1) as u64)));
                Next::Word(n, a)
            }
            None => {
                self.at = None;
                self.waiting.pop_front();
                Next::Ended(n)
            }
        })
    }
}

fn leave() -> ! {
    // Without what the libraries do at the end, which may wait for a voice that does not answer.
    // SAFETY: it does not return.
    #[cfg(unix)]
    unsafe {
        libc::_exit(0)
    }
    #[cfg(not(unix))]
    std::process::exit(0)
}
/// The process itself.
pub fn main() -> ! {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            if let Some(x) = Order::read(&l) {
                let _ = tx.send(x);
            }
        }
        // Time to be quiet: a service of the system would go on speaking without this process.
        drop(tx);
        std::thread::sleep(FAREWELL);
        leave()
    });
    let mut out = std::io::stdout();
    let _ = if std::env::var_os(SILENT).is_some() { run::<Silent>(&rx, &mut out) } else { run::<system::System>(&rx, &mut out) };
    leave()
}
/// Whether there is somebody to read for: a window, or a capture that asks for it.
pub fn wanted(window: bool) -> bool {
    window || std::env::var_os(SILENT).is_some()
}
pub fn command() -> std::process::Command {
    let mut c = crate::player::own_command();
    c.arg(OPTION);
    c
}

#[cfg(test)]
#[path = "speaker/tests.rs"]
mod tests;
