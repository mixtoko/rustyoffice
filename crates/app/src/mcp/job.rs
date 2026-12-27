//! The process that opens a document. The program starts itself for each thing that is asked for, with a copy
//! of the document in a private folder of its own, and never the path of the original: whatever a file does
//! to who reads it happens there, where there is nothing else to reach. It can be stopped at any moment,
//! it cannot take all the memory, and when the server ends it ends too.
use super::json::Json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// Of the command line.
pub const OPTION: &str = "--mcp-document";
/// More than any answer: those are cut long before.
const LONGEST: u64 = 64 << 20;

pub enum Said {
    /// What the process wrote until its end.
    All(Vec<u8>),
    Stop,
}
/// Stops one from another thread.
#[derive(Clone)]
pub struct Stop(Sender<Said>);
impl Stop {
    pub fn stop(&self) {
        let _ = self.0.send(Said::Stop);
    }
}
pub fn channel_of() -> (Stop, Receiver<Said>) {
    let (tx, rx) = channel();
    (Stop(tx), rx)
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    /// Nobody wants the answer.
    Stopped,
    Slow,
    /// It ended without an answer: it ran out of memory or found something that it cannot take.
    Broken,
    /// With words for the model.
    Said(String),
}

/// A folder that nobody else sees, and that goes away with this.
pub struct Private(PathBuf);
impl Private {
    pub fn new() -> std::io::Result<Private> {
        let p = std::env::temp_dir().join(format!("rustyoffice-mcp-{}-{}", std::process::id(), crate::platform::new_token()));
        #[cfg_attr(windows, allow(unused_mut))]
        let mut d = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut d, 0o700);
        // It fails if there is something there, whoever left it.
        d.create(&p)?;
        Ok(Private(p))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        // On Windows a file is held for a moment by who has just been stopped.
        for _ in 0..20 {
            match std::fs::remove_dir_all(&self.0) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(25)),
                _ => break,
            }
        }
    }
}

/// Stopped and waited for, whatever happens.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Asks for something, in that folder, and waits for the answer, at most `time`.
pub fn run(ask: &Json, private: &Path, time: Duration, (stop, rx): (&Stop, &Receiver<Said>)) -> Result<Json, Fail> {
    let mut c = crate::player::own_command();
    // Its messages are for a model.
    c.arg(OPTION).current_dir(private).env("RUSTYOFFICE_LANG", "en").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = Running(c.spawn().map_err(|_| Fail::Said("The process that opens documents could not be started.".into()))?);
    let (Some(mut orders), Some(out)) = (child.0.stdin.take(), child.0.stdout.take()) else { return Err(Fail::Broken) };
    // The password goes this way and no other: neither the command line nor the environment, which others see.
    let mut line = ask.text();
    line.push('\n');
    if orders.write_all(line.as_bytes()).and_then(|()| orders.flush()).is_err() {
        return Err(Fail::Broken);
    }
    let tx = stop.0.clone();
    std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.take(LONGEST).read_to_end(&mut b);
        let _ = tx.send(Said::All(b));
    });
    let b = match rx.recv_timeout(time) {
        Ok(Said::All(b)) => b,
        Ok(Said::Stop) | Err(RecvTimeoutError::Disconnected) => return Err(Fail::Stopped),
        Err(RecvTimeoutError::Timeout) => return Err(Fail::Slow),
    };
    // It is there until now: without it the process ends.
    drop(orders);
    // The last line. Before it there could be something that a library said.
    let text = String::from_utf8_lossy(&b);
    let v = text.lines().rev().find(|l| l.starts_with('{')).and_then(|l| Json::read(l).ok()).ok_or(Fail::Broken)?;
    match v.get("error").str() {
        Some(e) => Err(Fail::Said(e.to_string())),
        None => Ok(v.get("done").clone()),
    }
}
