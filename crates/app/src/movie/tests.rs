use super::*;

/// An encoder that writes down what it is given.
struct Log {
    file: std::fs::File,
    w: usize,
}
impl Encoder for Log {
    fn open(file: &Path, s: &Shape) -> Result<Log, String> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with("none") {
            return Err("no h264".into());
        }
        let mut file = std::fs::File::create(file).map_err(|e| e.to_string())?;
        writeln!(file, "{}x{} {} {} {:?}", s.w, s.h, s.rate, s.sound, s.kind).unwrap();
        Ok(Log { file, w: s.w as usize })
    }
    fn frames(&mut self, px: &[u8], at: u64, n: u32) -> Result<(), String> {
        let i = (self.w * 2 + 2) * 4;
        if px[i..i + 3] == [0xAD, 0xDE, 0] {
            return Err("it burns".into());
        }
        writeln!(self.file, "F {at} {n} {:02X}{:02X}{:02X}", px[i + 2], px[i + 1], px[i]).map_err(|e| e.to_string())
    }
    fn sound(&mut self, v: &[i16]) -> Result<(), String> {
        let runs: Vec<String> = v.chunk_by(|a, b| a == b).map(|r| format!("{}*{}", r[0], r.len())).collect();
        writeln!(self.file, "S {} {} {}\nV {}", v.len(), v[0], v[v.len() - 1], runs.join(" ")).map_err(|e| e.to_string())
    }
    fn finish(mut self) -> Result<(), String> {
        writeln!(self.file, "E").map_err(|e| e.to_string())
    }
}
/// The process, as a thread with that encoder.
pub(super) fn in_a_thread(file: &Path, s: Shape, stop: &Arc<AtomicBool>) -> Option<Result<Writer, String>> {
    let (mut orders, out) = std::io::pipe().ok()?;
    let (said, mut say) = std::io::pipe().ok()?;
    let name = file.to_path_buf();
    std::thread::spawn(move || {
        let r = Log::open(&name, &s).and_then(|m| {
            let _ = say.write_all(b"ready\n");
            serve(&mut Some(m), &s, &mut orders)
        });
        let _ = match r {
            Ok(true) => say.write_all(b"done\n"),
            Ok(false) => Ok(()),
            Err(e) => writeln!(say, "{e}"),
        };
    });
    Some(Writer::over(Box::new(out), said, End { child: None, over: Default::default(), file: file.into() }, s, stop))
}
/// Every sample that a file of that encoder has.
pub(crate) fn heard(f: &Path) -> Vec<i16> {
    let s = std::fs::read_to_string(f).unwrap();
    s.lines().filter_map(|l| l.strip_prefix("V ")).flat_map(|l| l.split(' ')).flat_map(|r| {
        let (v, n) = r.split_once('*').unwrap();
        std::iter::repeat_n(v.parse().unwrap(), n.parse().unwrap())
    }).collect()
}
/// What the tests hear of a file: `tone=VALUE,MILLISECONDS` in it, or that nobody knows it.
pub(super) fn a_sound(file: &Path) -> Option<Result<Sound, Mute>> {
    let b = std::fs::read(file).ok()?;
    let s = String::from_utf8_lossy(&b);
    if s.contains("odd tone") {
        return Some(Err(Mute::Unknown));
    }
    let Some((_, t)) = s.split_once("tone=") else { return Some(Err(Mute::Nothing)) };
    let (v, ms) = t.split_whitespace().next()?.split_once(',')?;
    Some(Ok(Sound { hz: HZ, samples: vec![v.parse().ok()?; ms.parse::<usize>().ok()? * HZ as usize / 1000] }))
}
fn shape(rate: u32, sound: bool) -> Shape {
    Shape { w: 4, h: 4, rate, sound, kind: Kind::Mp4 }
}
fn never() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
/// Frames and samples that a file of that encoder has, with the colour of each run of frames.
pub(crate) fn read(f: &Path) -> (Vec<(u64, String)>, Vec<(u64, i16)>) {
    let s = std::fs::read_to_string(f).unwrap();
    assert!(s.ends_with("E\n"), "it is whole");
    let (mut frames, mut sounds): (Vec<(u64, String)>, Vec<(u64, i16)>) = (vec![], vec![]);
    let mut at = 0;
    for l in s.lines() {
        let v: Vec<&str> = l.split(' ').collect();
        match v[0] {
            "F" => {
                assert_eq!(v[1].parse::<u64>().unwrap(), at, "none is missing");
                let n: u64 = v[2].parse().unwrap();
                at += n;
                match frames.last_mut() {
                    Some(l) if l.1 == v[3] => l.0 += n,
                    _ => frames.push((n, v[3].into())),
                }
            }
            "S" => sounds.push((v[1].parse().unwrap(), v[2].parse().unwrap())),
            _ => {}
        }
    }
    (frames, sounds)
}

#[test]
fn times_become_frames_and_samples() {
    let d = testdir::TempDir::new("movie");
    std::fs::create_dir_all(d.path()).unwrap();
    let (tmp, out) = (d.path().join("a.tmp"), d.path().join("a.mp4"));
    let mut w = Writer::new(&tmp, shape(10, true), &never()).unwrap();
    // Less than a frame each, and the time is not lost.
    for _ in 0..10 {
        w.put(&[0x112233; 16], 33).unwrap();
    }
    w.sound(Sound { hz: 24_000, samples: vec![500; 24_000] });
    w.put(&[0x445566; 16], 2670).unwrap();
    assert!(!out.exists());
    w.finish(&out).unwrap();
    assert!(!tmp.exists());
    let (frames, sounds) = read(&out);
    assert_eq!(frames, [(3, "112233".to_string()), (27, "445566".to_string())]);
    assert_eq!(sounds.iter().map(|s| s.0).sum::<u64>(), 3 * HZ as u64);
    // A second of it, that begins at 0.33.
    let heard: u64 = sounds.iter().filter(|s| s.1 == 500).map(|s| s.0).sum();
    assert!((HZ as u64 * 9 / 10..=HZ as u64 * 12 / 10).contains(&heard), "{sounds:?}");
}

#[test]
fn what_fails_leaves_nothing_and_says_why() {
    let d = testdir::TempDir::new("movie-fails");
    std::fs::create_dir_all(d.path()).unwrap();
    let e = Writer::new(&d.path().join("none"), shape(10, false), &never()).err().unwrap();
    assert!(e.contains("H.264"), "{e}");
    let mut w = Writer::new(&d.path().join("a.tmp"), shape(10, false), &never()).unwrap();
    let mut r = Ok(());
    for _ in 0..200 {
        r = r.and_then(|_| w.put(&[0xDEAD; 16], 1000));
    }
    let r = r.and_then(|_| w.finish(&d.path().join("a.mp4")));
    assert!(r.unwrap_err().contains("it burns"));
    // Cancelled.
    let stop = never();
    let mut w = Writer::new(&d.path().join("b.tmp"), shape(10, false), &stop).unwrap();
    w.put(&[1; 16], 100).unwrap();
    stop.store(true, Relaxed);
    assert_eq!(w.put(&[1; 16], 100), Err(STOPPED.to_string()));
    drop(w);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn a_wav_is_read_as_it_comes() {
    let wav = |channels: u16, kind: u16, bits: u16, data: &[u8]| {
        let mut b = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
        b.extend(kind.to_le_bytes());
        b.extend(channels.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend([0; 6]);
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    };
    let s = Sound::of_wav(&wav(2, 1, 16, &[10, 0, 20, 0, 1, 0, 3, 0, 9])).unwrap();
    assert_eq!((s.hz, s.samples), (8000, vec![15, 2]));
    // Compressed, or of other samples: the system knows.
    assert!(Sound::of_wav(&wav(1, 2, 4, &[0; 8])).is_none() && Sound::of_wav(&wav(1, 1, 8, &[0; 8])).is_none());
    let b = wav(1, 1, 16, &[1; 8]);
    for n in 0..b.len() {
        let _ = Sound::of_wav(&b[..n]);
    }
    let s = Sound { hz: 24_000, samples: vec![0, 100, 200] };
    assert_eq!((s.at(1), s.at(2), s.at(5), s.at(6)), (Some(50.), Some(100.), Some(200.), None));
}

#[test]
fn the_shape_goes_as_it_is() {
    for s in [shape(30, true), Shape { w: 1920, h: 1080, rate: 60, sound: false, kind: Kind::Webm }] {
        assert_eq!(Shape::read(&s.args()), Some(s));
    }
    for bad in [&["size=3x4", "rate=10"][..], &["size=4x4"], &["size=4x4", "rate=0"], &["size=99999x4", "rate=10"], &["what"]] {
        assert_eq!(Shape::read(&bad.iter().map(OsString::from).collect::<Vec<_>>()), None);
    }
}
