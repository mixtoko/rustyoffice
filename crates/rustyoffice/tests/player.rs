//! The program as the process that plays a video of a slide show: started as the show does, with the
//! library of this system. In a process of its own because the one of macOS only works on its main thread.
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
enum Said {
    Ready { length: u64, picture: bool },
    /// Its size and its pixel in the middle: blue, green and red.
    Frame(u32, u32, [u8; 3]),
    Ended,
    Unknown,
}
/// The next message that matters: 20 bytes, and the pixels of a frame.
fn read(r: &mut impl Read) -> std::io::Result<Said> {
    loop {
        let mut b = [0; 20];
        r.read_exact(&mut b)?;
        let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        return Ok(match &b[..4] {
            b"RDY." => Said::Ready { length: n(12) as u64 | (n(16) as u64) << 32, picture: n(4) == 1 },
            b"END." => Said::Ended,
            b"UNK." => Said::Unknown,
            b"AT.." => continue,
            b"FRM." => {
                let (w, h) = (n(4), n(8));
                assert!(w <= 4096 && h <= 4096, "{w}x{h}");
                let mut px = vec![0; (w * h * 4) as usize];
                r.read_exact(&mut px)?;
                let at = ((h / 2 * w + w / 2) * 4) as usize;
                Said::Frame(w, h, [px[at], px[at + 1], px[at + 2]])
            }
            _ => panic!("no message: {b:?}"),
        });
    }
}

/// A video of a kilobyte and a half: red, 64 by 36, a second long.
#[test]
fn the_system_plays() {
    // Unlike what `eprintln` writes, it is in the log of a test that passes.
    let tell = |s: &str| drop(writeln!(std::io::stderr(), "the_system_plays: {s} on {}", std::env::consts::OS));
    let d = testdir::TempDir::new("film");
    let f = d.join("red.mp4");
    std::fs::write(&f, include_bytes!("red.mp4")).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_rustyoffice"))
        .arg("--media-player")
        .arg(&f)
        .args(["size=128x72", "from=0", "volume=1", "silent"])
        .env("RUSTYOFFICE_SILENT_MEDIA", "1")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut orders, mut out, mut err) = (c.stdin.take().unwrap(), c.stdout.take().unwrap(), c.stderr.take().unwrap());
    let (tx, said) = channel();
    std::thread::spawn(move || {
        while let Ok(s) = read(&mut out) {
            if tx.send(s).is_err() {
                break;
            }
        }
    });
    let complaints = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        String::from_utf8_lossy(&b).trim().to_string()
    });
    let begun = Instant::now();
    let (mut seen, mut ready, mut ended) = (0, false, false);
    // From its beginning to its end, and then a frame of the middle.
    let failed = loop {
        // More than what the library may take to open it.
        let s = match said.recv_timeout(Duration::from_secs(90)) {
            Ok(s) => s,
            Err(e) => break Some(format!("nothing more comes: {e}")),
        };
        match s {
            Said::Ready { length, picture } if !ready && picture && length.abs_diff(1000) < 150 => ready = true,
            Said::Frame(128, 72, [b, g, r]) if ready && r > 200 && g < 60 && b < 60 => {
                seen += 1;
                if ended {
                    break None;
                }
            }
            Said::Ended if seen > 0 && !ended => {
                ended = true;
                orders.write_all(b"seek 500\n").unwrap();
            }
            s => break Some(format!("{s:?}")),
        }
        if begun.elapsed() > Duration::from_secs(180) {
            break Some("it never ends".into());
        }
    };
    // It ends by itself when nobody gives it orders.
    drop(orders);
    let left = Instant::now();
    let alone = loop {
        if c.try_wait().unwrap().is_some() {
            break true;
        }
        if left.elapsed() > Duration::from_secs(60) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = c.kill();
    let _ = c.wait();
    let why = complaints.join().unwrap();
    let at = format!("ready {ready}, {seen} frames, ended {ended}, after {} ms; it says: {why:?}", (left - begun).as_millis());
    match failed {
        None => tell(&format!("{seen} frames of 128x72 seen in {} ms", (left - begun).as_millis())),
        // The Mac one has to be there; the others may lack a decoder.
        Some(s) if s == "Unknown" && !ready && cfg!(not(target_os = "macos")) => tell(&format!("no library for videos here ({why})")),
        Some(s) => panic!("{s}; {at}"),
    }
    assert!(alone, "it outlives its orders; {at}");
}

/// Its first frame, for a poster: one, no larger than the video is, and it ends by itself.
#[test]
fn a_poster_is_one_frame() {
    let d = testdir::TempDir::new("poster");
    let f = d.join("red.mp4");
    std::fs::write(&f, include_bytes!("red.mp4")).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_rustyoffice"))
        .arg("--media-player")
        .arg(&f)
        .args(["size=960x960", "from=0", "volume=0", "silent", "still"])
        .env("RUSTYOFFICE_SILENT_MEDIA", "1")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (orders, mut out) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
    let (tx, said) = channel();
    std::thread::spawn(move || while tx.send(read(&mut out).ok()).is_ok() {});
    let first = said.recv_timeout(Duration::from_secs(90)).unwrap();
    let then = said.recv_timeout(Duration::from_secs(60)).unwrap();
    drop(orders);
    let _ = c.kill();
    let _ = c.wait();
    match first {
        Some(Said::Frame(64, 36, [b, g, r])) => assert!(r > 200 && g < 60 && b < 60),
        Some(Said::Unknown) if cfg!(not(target_os = "macos")) => {}
        s => panic!("{s:?}"),
    }
    assert_eq!(then, None);
}
