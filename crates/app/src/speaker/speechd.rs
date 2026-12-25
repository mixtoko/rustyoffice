//! speech-dispatcher, the service that speaks in Linux and the like, through its socket and in its
//! own protocol (SSIP): lines that end in CR LF, answers with a code of three digits, and events
//! that come among them.
use super::*;
use std::collections::VecDeque;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The program that starts the service, if it is not running.
const SERVICE: &str = "speech-dispatcher";
/// How long it may take to answer, and to start.
const ANSWER: Duration = Duration::from_secs(5);
const STARTING: Duration = Duration::from_secs(5);
/// Longest line that is read, and most lines of an answer: each voice is one, with each of its variants.
const MAX_LINE: usize = 1 << 16;
const MAX_LINES: usize = 50_000;

pub struct System {
    s: UnixStream,
    /// What has been read and is not a whole line yet.
    left: Vec<u8>,
    lines: VecDeque<String>,
    /// Lines of an event that has not ended.
    event: Vec<String>,
    news: VecDeque<Next>,
    /// The number the service gives to each phrase, and ours.
    ids: VecDeque<(String, u32)>,
    voices: Vec<Voice>,
    /// The language, the speed and the voice it has been told.
    set: (String, Option<i32>, String),
}
fn address() -> Option<PathBuf> {
    if let Some(a) = std::env::var_os("SPEECHD_ADDRESS") {
        // Another one is of the network, and the text does not leave this machine.
        return a.to_str()?.strip_prefix("unix_socket:").filter(|p| p.starts_with('/')).map(Into::into);
    }
    Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty())?).join("speech-dispatcher/speechd.sock"))
}
fn connect() -> Result<UnixStream, String> {
    let a = address().ok_or("no address for the service")?;
    if let Ok(s) = UnixStream::connect(&a) {
        return Ok(s);
    }
    // It does nothing if the user does not want it to start by itself.
    let mut c = Command::new(SERVICE).arg("--spawn").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("{SERVICE}: {e}"))?;
    let mut until = Instant::now() + STARTING;
    let mut ended = false;
    loop {
        match UnixStream::connect(&a) {
            Ok(s) => return Ok(s),
            Err(e) if Instant::now() >= until => return Err(format!("{SERVICE} does not start: {e}")),
            Err(_) => {}
        }
        // It leaves the service behind and ends, or ends without starting it.
        if !ended && matches!(c.try_wait(), Ok(Some(_))) {
            ended = true;
            until = until.min(Instant::now() + Duration::from_secs(1));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
/// The phrase as the service takes it: with a mark before each word, named as its first byte.
fn marked(s: &str) -> String {
    let mut o = String::from("<speak>");
    let mut end = 0;
    for (a, b) in document::aloud::words(s, 0) {
        if a > end {
            o.push(' ');
        }
        o.push_str(&format!("<mark name=\"{a}\"/>"));
        for c in s[a..b].chars() {
            match c {
                '&' => o.push_str("&amp;"),
                '<' => o.push_str("&lt;"),
                '>' => o.push_str("&gt;"),
                '"' => o.push_str("&quot;"),
                '\'' => o.push_str("&apos;"),
                // What XML does not allow would leave the phrase unsaid.
                c if c.is_control() || c as u32 & 0xFFFE == 0xFFFE => {}
                c => o.push(c),
            }
        }
        end = b;
    }
    o + "</speak>"
}
/// From -100 to 100, where 0 is the usual one. The slowest is half of it, and the fastest a bit over twice.
fn rate(speed: u32) -> i32 {
    let d = speed as i32 - 100;
    (if d < 0 { d * 2 } else { d * 7 / 10 }).clamp(-100, 100)
}

impl System {
    pub fn new(s: UnixStream) -> Result<(System, Vec<Voice>), String> {
        s.set_write_timeout(Some(ANSWER)).map_err(|e| e.to_string())?;
        let mut y = System { s, left: vec![], lines: Default::default(), event: vec![], news: Default::default(), ids: Default::default(), voices: vec![], set: Default::default() };
        y.ask("SET self CLIENT_NAME user:rustyoffice:read-aloud")?;
        // Of one kind that does not cut itself, and that others may cut.
        y.ask("SET self PRIORITY message")?;
        y.ask("SET self SSML_MODE on")?;
        y.ask("SET self NOTIFICATION all on")?;
        let v = y.ask("LIST SYNTHESIS_VOICES")?;
        y.voices = v.iter().filter_map(|l| voice(l)).take(MAX_VOICES).collect();
        let voices = y.voices.clone();
        Ok((y, voices))
    }
    /// A line, if one comes before `until`.
    fn line(&mut self, until: Instant) -> Result<Option<String>, String> {
        loop {
            if let Some(l) = self.lines.pop_front() {
                return Ok(Some(l));
            }
            // Zero would be to wait for ever.
            let wait = until.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                return Ok(None);
            }
            self.s.set_read_timeout(Some(wait.max(Duration::from_millis(1)))).map_err(|e| e.to_string())?;
            let mut b = [0; 8192];
            match self.s.read(&mut b) {
                Ok(0) => return Err("the service has gone".into()),
                Ok(n) => {
                    for x in &b[..n] {
                        if *x == b'\n' {
                            let l = String::from_utf8_lossy(&std::mem::take(&mut self.left)).trim_end_matches('\r').to_string();
                            self.lines.push_back(l);
                        } else if self.left.len() < MAX_LINE {
                            self.left.push(*x);
                        } else {
                            return Err("a line without an end".into());
                        }
                    }
                }
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Ok(None),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    /// Keeps the lines of an event: its code, and in each one the message, the client and the mark.
    fn heard(&mut self, l: String) {
        let (code, last) = (l.get(..3).unwrap_or("").to_string(), l.as_bytes().get(3) != Some(&b'-'));
        if !last {
            if self.event.len() < 10 {
                self.event.push(l.get(4..).unwrap_or("").to_string());
            }
            return;
        }
        let e = std::mem::take(&mut self.event);
        let Some(i) = e.first().and_then(|id| self.ids.iter().position(|x| x.0 == *id)) else { return };
        let n = self.ids[i].1;
        match code.as_str() {
            "701" => self.news.push_back(Next::Began(n)),
            "700" => self.news.extend(e.get(2).and_then(|m| m.parse().ok()).map(|at| Next::Word(n, at))),
            // Also when another program has cut it: the reading goes on.
            "702" | "703" => {
                self.ids.remove(i);
                self.news.push_back(Next::Ended(n));
            }
            _ => {}
        }
    }
    /// The answer to an order: its lines, without the code nor the last one.
    fn answer(&mut self) -> Result<Vec<String>, String> {
        let until = Instant::now() + ANSWER;
        let mut v = vec![];
        loop {
            let l = self.line(until)?.ok_or("the service does not answer")?;
            if l.starts_with('7') {
                self.heard(l);
                continue;
            }
            let code = l.get(..3).filter(|c| c.bytes().all(|b| b.is_ascii_digit())).ok_or("that is no answer")?;
            if !matches!(code.as_bytes()[0], b'1' | b'2') {
                return Err(format!("the service says {l}"));
            }
            if l.as_bytes().get(3) != Some(&b'-') {
                return Ok(v);
            }
            if v.len() >= MAX_LINES {
                return Err("an answer without an end".into());
            }
            v.push(l[4..].to_string());
        }
    }
    fn ask(&mut self, order: &str) -> Result<Vec<String>, String> {
        self.s.write_all(format!("{order}\r\n").as_bytes()).map_err(|e| e.to_string())?;
        self.answer()
    }
}
/// A voice of the list: its name, its language and its variant, with tabs between them.
fn voice(l: &str) -> Option<Voice> {
    let mut v = if l.contains('\t') { l.split('\t').collect::<Vec<_>>() } else { l.rsplitn(3, ' ').collect::<Vec<_>>().into_iter().rev().collect() }.into_iter();
    let (name, lang) = (v.next()?.trim(), v.next()?.trim());
    // «Spanish+Andy»: the same one with another tone. There are a hundred of each.
    (!name.is_empty() && !name.contains(|c: char| c == '+' || c.is_control())).then(|| Voice { id: name.into(), lang: lang.replace('_', "-"), name: name.replace(['_', '-'], " ") })
}

impl Engine for System {
    fn open() -> Result<(System, Vec<Voice>), String> {
        System::new(connect()?)
    }
    fn say(&mut self, s: &Speech) -> Result<(), String> {
        // What cannot be told is left as it was: the voice says it anyhow.
        let mut set = std::mem::take(&mut self.set);
        if !s.lang.is_empty() && set.0 != s.lang {
            let _ = self.refusable(&format!("SET self LANGUAGE {}", s.lang))?;
            (set.0, set.2) = (s.lang.clone(), if set.2.is_empty() { String::new() } else { "?".into() });
        }
        let r = rate(s.speed);
        if set.1 != Some(r) {
            let _ = self.refusable(&format!("SET self RATE {r}"))?;
            set.1 = Some(r);
        }
        // Once it has had the name of a voice, the language alone may not be enough.
        let known = self.voices.iter().find(|v| v.id == s.voice);
        let name = known.or_else(|| for_language(self.voices.iter(), &s.lang).filter(|_| !set.2.is_empty())).map(|v| v.id.clone()).unwrap_or_default();
        if !name.is_empty() && name != set.2 {
            let _ = self.refusable(&format!("SET self SYNTHESIS_VOICE {name}"))?;
            set.2 = name;
        }
        self.set = set;
        self.ask("SPEAK")?;
        // One line, that does not begin with a dot.
        let v = self.ask(&format!("{}\r\n.", marked(&s.text)))?;
        let id = v.into_iter().next().ok_or("a phrase without a number")?;
        self.ids.push_back((id, s.n));
        Ok(())
    }
    fn stop(&mut self) -> Result<(), String> {
        self.ids.clear();
        self.news.clear();
        self.ask("CANCEL self").map(|_| self.news.clear())
    }
    fn next(&mut self, wait: Duration) -> Result<Next, String> {
        let until = Instant::now() + wait;
        while self.news.is_empty() {
            match self.line(until)? {
                Some(l) => self.heard(l),
                None => return Ok(Next::Nothing),
            }
        }
        Ok(self.news.pop_front().unwrap_or(Next::Nothing))
    }
}
impl System {
    /// An order that can go wrong without everything else doing so: whether it was taken.
    fn refusable(&mut self, order: &str) -> Result<bool, String> {
        match self.ask(order) {
            Ok(_) => Ok(true),
            Err(e) if e.starts_with("the service says") => Ok(false),
            Err(e) => Err(e),
        }
    }
}
