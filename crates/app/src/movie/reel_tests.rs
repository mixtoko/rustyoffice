use super::*;

/// A film of the tests, as a text: `film=MILLISECONDS A FRAME,HOW MANY,WHAT IT SAYS THAT IT LASTS`. Its frame
/// `n` is all of colour `0x400000 + n`.
struct Fake {
    each: u64,
    n: u64,
    says: u64,
    at: u64,
    size: (u32, u32),
    /// From this frame on it is broken.
    breaks: u64,
}
impl Pictures for Fake {
    fn open(file: &Path, size: (u32, u32)) -> Result<Fake, Why> {
        let b = std::fs::read(file).map_err(|_| Why::Broken)?;
        let s = String::from_utf8_lossy(&b);
        if s.contains("odd film") {
            return Err(Why::NoDecoder);
        }
        let v: Vec<u64> = s.split_once("film=").ok_or(Why::Broken)?.1.split_whitespace().next().ok_or(Why::Broken)?.split(',').map(|n| n.parse().unwrap()).collect();
        Ok(Fake { each: v[0] * 1000, n: v[1], says: v[2], at: 0, size, breaks: if s.contains("breaks") { v[1] / 2 } else { u64::MAX } })
    }
    fn length(&mut self) -> u64 {
        self.says
    }
    fn own(&mut self) -> (u32, u32) {
        (64, 36)
    }
    fn size(&mut self, w: u32, h: u32) {
        self.size = (w, h);
    }
    fn seek(&mut self, us: u64) -> Result<(), Why> {
        self.at = us / self.each;
        Ok(())
    }
    fn next(&mut self, out: &mut Vec<u8>) -> Result<Option<Shot>, Why> {
        if self.at >= self.breaks {
            return Err(Why::Broken);
        }
        if self.at >= self.n {
            return Ok(None);
        }
        let (w, h) = self.size;
        *out = (0x400000 + self.at as u32).to_le_bytes().repeat((w * h) as usize);
        self.at += 1;
        Ok(Some(Shot { at: (self.at - 1) * self.each, long: self.each, w, h }))
    }
}
/// Its process, as a thread.
pub(super) fn a_reel(file: &Path, size: (u32, u32), stop: &Arc<AtomicBool>) -> Result<Reel, Why> {
    let ((mut asked, ask), (said, mut say)) = (std::io::pipe().unwrap(), std::io::pipe().unwrap());
    let name = file.to_path_buf();
    std::thread::spawn(move || serve::<Fake>(&name, &mut asked, &mut say));
    Reel::over(None, Box::new(ask), said, size, stop)
}
/// The bytes of such a film, that begin as those of an MP4.
pub(crate) fn film(what: &str) -> Vec<u8> {
    [b"\0\0\0\x18ftypmp42 ", what.as_bytes(), b" "].concat()
}
fn never() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[test]
fn each_moment_has_its_frame() {
    let d = testdir::TempDir::new("reel");
    std::fs::create_dir_all(d.path()).unwrap();
    let f = d.path().join("a");
    std::fs::write(&f, film("film=40,25,1000")).unwrap();
    let mut r = Reel::open(&f, (8, 4), &never()).unwrap();
    assert_eq!(r.length, 1000);
    let mut px = vec![];
    let mut at = |ms: u64, size| {
        let s = r.at(ms * 1000, size, &mut px).unwrap();
        (s, px[0] & 0xFFFF)
    };
    let new = Seen::New(8, 4);
    assert_eq!([at(0, (8, 4)), at(33, (8, 4)), at(40, (8, 4)), at(200, (8, 4))], [(new, 0), (Seen::Same, 0), (new, 1), (new, 5)]);
    // Back, and of another size.
    assert_eq!([at(81, (8, 4)), at(81, (4, 2)), at(990, (4, 2))], [(new, 2), (Seen::New(4, 2), 2), (Seen::New(4, 2), 24)]);
    // Its end, whenever it is asked for.
    assert_eq!([at(999, (4, 2)).0, at(1000, (4, 2)).0, at(5000, (4, 2)).0], [Seen::Same, Seen::Over(1_000_000), Seen::Over(1_000_000)]);
    assert_eq!(at(10, (4, 2)), (Seen::New(4, 2), 0));
}
#[test]
fn what_cannot_be_read_says_why() {
    let d = testdir::TempDir::new("reel-bad");
    std::fs::create_dir_all(d.path()).unwrap();
    let f = d.path().join("a");
    for (what, why) in [(film("odd film"), Why::NoDecoder), (film(""), Why::Broken), (b"#EXTM3U film=1,1,1".to_vec(), Why::Broken)] {
        std::fs::write(&f, what).unwrap();
        assert_eq!(Reel::open(&f, (8, 4), &never()).err(), Some(why));
    }
    std::fs::write(&f, film("film=40,10,400 breaks")).unwrap();
    let mut r = Reel::open(&f, (8, 4), &never()).unwrap();
    let mut px = vec![];
    assert!(r.at(0, (8, 4), &mut px).is_ok());
    assert_eq!(r.at(300_000, (8, 4), &mut px), Err(Why::Broken));
    // Nobody answers, and it is cancelled.
    let ((_asked, ask), (said, _say)) = (std::io::pipe().unwrap(), std::io::pipe().unwrap());
    let stop = Arc::new(AtomicBool::new(true));
    assert_eq!(Reel::over(None, Box::new(ask), said, (8, 4), &stop).err(), Some(Why::Silent));
}
#[test]
fn an_answer_is_not_believed_beyond_reason() {
    let mut px = vec![];
    for a in [Answer::Open { length: u64::MAX }, Answer::Same, Answer::Over { at: 7 }, Answer::Not(Why::TooMany)] {
        assert_eq!(Answer::read(&mut &a.write()[..], &mut px).unwrap(), a);
    }
    for (w, h) in [(0, 4), (100_000, 100_000), (u32::MAX, u32::MAX)] {
        assert!(Answer::read(&mut &Answer::Frame { w, h }.write()[..], &mut px).is_err());
    }
    assert!(Answer::read(&mut &[9u8; 40][..], &mut px).is_err());
    let mut b = Answer::Frame { w: 2, h: 1 }.write().to_vec();
    b.extend([1, 2, 3, 0xFF, 4, 5, 6, 0xFF]);
    assert_eq!(Answer::read(&mut &b[..], &mut px).unwrap(), Answer::Frame { w: 2, h: 1 });
    assert_eq!(px, [0x030201, 0x060504]);
}
#[test]
fn a_picture_on_its_side_is_turned() {
    // Three by two, with a pixel to spare in each line.
    let px = |v: &[u8]| -> Vec<u8> { v.iter().flat_map(|b| [*b; 4]).collect() };
    let from = px(&[1, 2, 3, 9, 4, 5, 6, 9]);
    let turned = |flip, d| {
        let mut o = vec![];
        let size = upright(&from, (3, 2, 16), flip, d, &mut o).unwrap();
        (size, o.iter().step_by(4).copied().collect::<Vec<u8>>())
    };
    assert_eq!(turned(false, 0), ((3, 2), vec![1, 2, 3, 4, 5, 6]));
    assert_eq!(turned(true, 0), ((3, 2), vec![4, 5, 6, 1, 2, 3]));
    assert_eq!(turned(false, 90), ((2, 3), vec![4, 1, 5, 2, 6, 3]));
    assert_eq!(turned(false, 180), ((3, 2), vec![6, 5, 4, 3, 2, 1]));
    assert_eq!(turned(false, 270), ((2, 3), vec![3, 6, 2, 5, 1, 4]));
    for bad in [(3, 3, 16), (5, 2, 16), (0, 2, 16), (usize::MAX, 2, 16), (100_000, 100_000, 400_000)] {
        assert_eq!(upright(&from, bad, false, 0, &mut vec![]), None);
    }
}
