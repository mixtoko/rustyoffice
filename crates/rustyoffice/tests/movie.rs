//! The program as the process that writes the video of a slide show, with the library of this system, and the
//! same program playing what it wrote.
use std::io::{BufRead, Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

const SIZE: (usize, usize) = (128, 72);
fn order(o: &mut impl Write, tag: u8, n: u32, b: &[u8]) -> std::io::Result<()> {
    o.write_all(&[tag])?;
    o.write_all(&n.to_le_bytes())?;
    o.write_all(b)
}

/// Two seconds of red and two of blue, with a tone. Without an encoder it says so, which is right too.
#[test]
fn the_system_writes_a_video() {
    let tell = |s: &str| drop(writeln!(std::io::stderr(), "the_system_writes_a_video: {s} on {}", std::env::consts::OS));
    let d = testdir::TempDir::new("movie");
    let f = d.join("a.tmp.mp4");
    let program = env!("CARGO_BIN_EXE_rustyoffice");
    let mut c = Command::new(program).arg("--media-writer").arg(&f).args(["size=128x72", "rate=10", "sound"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut to, said) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::BufReader::new(said).lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    let hear = || rx.recv_timeout(Duration::from_secs(120)).unwrap_or_else(|e| format!("nothing: {e}"));
    let first = hear();
    if first.starts_with("no ") {
        // Those of GitHub have it, but for the Linux ones.
        tell(&first);
        assert!(cfg!(target_os = "linux"), "{first}");
        return;
    }
    assert_eq!(first, "ready");
    let mut n = 0i32;
    for part in 0..16 {
        let v: Vec<u8> = (0..12_000).flat_map(|_| { n += 1; (if n / 50 % 2 == 0 { 6000i16 } else { -6000 }).to_le_bytes() }).collect();
        order(&mut to, b'S', 12_000, &v).unwrap();
        // Blue, green and red.
        let px = if part < 8 { [0, 0, 230, 0] } else { [230, 0, 0, 0] }.repeat(SIZE.0 * SIZE.1);
        // Ten frames a second, a quarter of a second at a time.
        order(&mut to, b'F', 2 + part % 2, &px).unwrap();
    }
    order(&mut to, b'E', 0, &[]).unwrap();
    to.flush().unwrap();
    assert_eq!(hear(), "done");
    c.wait().unwrap();
    tell(&format!("{} bytes", std::fs::metadata(&f).unwrap().len()));

    // Its sound is there, and lasts as much.
    let out = Command::new(program).args(["--media-writer", "decode"]).arg(&f).stdin(Stdio::null()).output().unwrap();
    let hz = u32::from_le_bytes(*out.stdout.first_chunk().unwrap());
    let samples: Vec<i16> = out.stdout[4..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let long = samples.len() as f64 / hz as f64;
    assert!((3.8..4.4).contains(&long) && samples.iter().any(|s| *s > 3000), "{hz} Hz, {long} s");

    // And its pictures: the first one is red, and the ones of the end blue.
    let mut c = Command::new(program).arg("--media-player").arg(&f).args(["size=128x72", "from=0", "volume=0", "silent"]).env("RUSTYOFFICE_SILENT_MEDIA", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (keep, mut out) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0; 20];
        while out.read_exact(&mut b).is_ok() {
            let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
            let mut px = vec![0; if &b[..4] == b"FRM." { n(4) * n(8) * 4 } else { 0 }];
            if out.read_exact(&mut px).is_err() || tx.send((b[..4].to_vec(), px.get(px.len() / 2..px.len() / 2 + 3).map(<[u8]>::to_vec))).is_err() {
                break;
            }
        }
    });
    let mut seen: Vec<Vec<u8>> = vec![];
    loop {
        match rx.recv_timeout(Duration::from_secs(90)).unwrap() {
            (t, Some(px)) if t == b"FRM." => seen.push(px),
            (t, _) if t == b"END." => break,
            (t, _) => assert!(t != b"UNK."),
        }
    }
    drop(keep);
    let _ = c.wait();
    let (a, z) = (&seen[0], &seen[seen.len() - 1]);
    assert!(a[2] > 180 && a[0] < 70 && z[0] > 180 && z[2] < 70, "{a:?} {z:?}");
}
