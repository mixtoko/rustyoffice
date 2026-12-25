//! The program as the process that reads aloud, started as its window does. The voices of Windows
//! and macOS are only listed, which makes no sound; in the machines that build it, where nobody
//! listens, a phrase is said too, and what comes of it is left in the log.
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

fn start(silent: bool) -> (std::process::Child, std::sync::mpsc::Receiver<String>) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rustyoffice"));
    c.arg("--speaker").env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY").env_remove("WAYLAND_SOCKET").env_remove("RUSTYOFFICE_SILENT_SPEECH");
    if silent {
        c.env("RUSTYOFFICE_SILENT_SPEECH", "1");
    }
    let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn().unwrap();
    let (tx, rx) = channel();
    let out = c.stdout.take().unwrap();
    std::thread::spawn(move || BufReader::new(out).lines().map_while(Result::ok).for_each(|l| drop(tx.send(l))));
    (c, rx)
}
const LONG: Duration = Duration::from_secs(60);

#[test]
fn one_without_sound_reads_and_ends_with_its_orders() {
    let (mut c, rx) = start(true);
    let v: Vec<String> = std::iter::from_fn(|| rx.recv_timeout(LONG).ok()).take_while(|l| l != "ready").collect();
    assert!(!v.is_empty() && v.iter().all(|l| l.starts_with("voice\t")));
    c.stdin.as_mut().unwrap().write_all("say\t1\t400\tes\t\tHola ñu\nsay\t2\t25\tes\t\tmucho más\n".as_bytes()).unwrap();
    let v: Vec<String> = (0..5).map(|_| rx.recv_timeout(LONG).unwrap()).collect();
    assert_eq!(v, ["began\t1", "word\t1\t0", "word\t1\t5", "ended\t1", "began\t2"]);
    drop(c.stdin.take());
    assert!(c.wait().unwrap().success());
}
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_voices_of_the_system() {
    // Unlike what `eprintln` writes, it is in the log of a test that passes.
    let tell = |s: &str| drop(writeln!(std::io::stderr(), "the_voices_of_the_system: {s} on {}", std::env::consts::OS));
    let (mut c, rx) = start(false);
    let v: Vec<String> = std::iter::from_fn(|| rx.recv_timeout(LONG).ok()).take_while(|l| l != "ready").collect();
    tell(&format!("{} lines, first {:?}", v.len(), v.first()));
    // A machine may have none, but it has to answer.
    assert!(!v.is_empty() && v.iter().all(|l| l.starts_with("voice\t") || l == "missing"), "{v:?}");
    if v[0] != "missing" && std::env::var_os("CI").is_some() {
        c.stdin.as_mut().unwrap().write_all("say\t1\t200\ten-US\t\tOne <b>two</b> three\nsay\t2\t200\ten-US\t\tFour\n".as_bytes()).unwrap();
        let v: Vec<String> = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(20)).ok()).take_while(|l| l != "ended\t2").collect();
        tell(&format!("it says {v:?}"));
    }
    drop(c.stdin.take());
    assert!(c.wait().unwrap().success());
}
