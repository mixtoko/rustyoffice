use super::*;

/// A source that gives what it has, a bit at a time, and then ends.
struct Bits(Vec<Vec<i16>>);
impl Source for Bits {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
        if self.0.is_empty() {
            return Err(LOST);
        }
        out.extend(self.0.remove(0));
        Ok(())
    }
}
fn until(m: &Microphone, f: impl Fn(State) -> bool) -> State {
    let begun = Instant::now();
    while !f(m.state()) {
        assert!(begun.elapsed().as_secs() < 60, "{:?}", m.state());
        std::thread::sleep(Duration::from_millis(2));
    }
    m.state()
}

#[test]
fn what_is_heard_is_taken_once() {
    let m = Microphone::open(Box::new(|_| Ok(Box::new(Bits(vec![vec![1, 2], vec![], vec![30_000; 3]])))));
    assert_eq!(until(&m, |s| matches!(s, State::Failed(_))), State::Failed(LOST));
    assert_eq!(m.take(), [1, 2, 30_000, 30_000, 30_000]);
    assert!(m.take().is_empty() && m.level() == 0. && loudness(&[30_000; 3]) > 0.9);
    let m = Microphone::open(Box::new(|_| Err(NO_MICROPHONE)));
    assert_eq!(until(&m, |s| s != State::Opening), State::Failed(NO_MICROPHONE));
}
#[test]
fn it_closes_when_it_goes() {
    struct Closed(Arc<AtomicBool>);
    impl Source for Closed {
        fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
            std::thread::sleep(Duration::from_millis(1));
            out.push(0);
            Ok(())
        }
    }
    impl Drop for Closed {
        fn drop(&mut self) {
            self.0.store(true, Relaxed);
        }
    }
    let closed = Arc::new(AtomicBool::new(false));
    let c = closed.clone();
    let m = Microphone::open(Box::new(move |_| Ok(Box::new(Closed(c)))));
    until(&m, |s| s == State::On);
    assert!(!closed.load(Relaxed));
    drop(m);
    let begun = Instant::now();
    while !closed.load(Relaxed) {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
    }
}
#[test]
fn a_file_with_a_sound() {
    let w = wav(&[1, -1, 256]);
    assert_eq!((&w[..4], &w[8..16], w.len()), (&b"RIFF"[..], &b"WAVEfmt "[..], 50));
    assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
    assert_eq!(&w[40..], [6, 0, 0, 0, 1, 0, 0xFF, 0xFF, 0, 1]);
    assert_eq!((loudness(&[0; 10]), loudness(&[])), (0., 0.));
}
/// One that gives a sound and then nothing, without ending.
#[test]
fn a_microphone_that_goes_quiet_is_lost() {
    struct Quiet(Arc<AtomicBool>);
    impl Source for Quiet {
        fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
            std::thread::sleep(Duration::from_millis(5));
            if !self.0.load(Relaxed) {
                out.extend([20_000; 10]);
            }
            Ok(())
        }
    }
    let quiet = Arc::new(AtomicBool::new(false));
    let q = quiet.clone();
    let m = Microphone::open(Box::new(move |_| Ok(Box::new(Quiet(q)))));
    until(&m, |s| s == State::On);
    quiet.store(true, Relaxed);
    let begun = Instant::now();
    let (mut low, mut looks) = (m.level(), 0);
    while m.state() == State::On {
        assert!(begun.elapsed().as_secs() < 60);
        std::thread::sleep(Duration::from_millis(2));
        if m.state() == State::On {
            (low, looks) = (low.min(m.level()), looks + 1);
        }
    }
    assert!(low < 0.9 || looks < 50, "the level falls before it is given up: {low}");
    assert_eq!((m.state(), m.level()), (State::Failed(LOST), 0.));
    assert!(m.take().len() >= 10, "what it gave stays");
}
/// Programs that only write to their output: no sound card is used.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn the_first_program_that_gives_something() {
    use super::system::first;
    use std::process::Command;
    let sh = |s: &str| {
        let mut c = Command::new("sh");
        c.args(["-c", s]);
        c
    };
    let stop = AtomicBool::new(false);
    let none = || Command::new("rustyoffice-no-such-program");
    let v = vec![none(), sh("exit 1"), sh("printf 'a'; sleep 0.1; printf 'bcde'; sleep 60")];
    let mut s = first(v.into_iter(), &stop).ok().unwrap();
    let mut heard = vec![];
    while heard.len() < 2 {
        s.read(&mut heard).unwrap();
    }
    // The odd byte waits for the other half.
    assert_eq!(heard, [i16::from_le_bytes(*b"ab"), i16::from_le_bytes(*b"cd")]);
    assert_eq!(first([none()].into_iter(), &stop).err(), Some(NO_PROGRAM));
    assert_eq!(first([none(), sh("exit 1")].into_iter(), &stop).err(), Some(NO_MICROPHONE));
    // One that does not answer is not waited for.
    use super::system::{answer, why};
    let begun = Instant::now();
    assert_eq!(answer(&mut sh("exec sleep 600"), Duration::from_millis(50), &stop), None);
    assert!(begun.elapsed().as_secs() < 60);
    assert_eq!(answer(&mut sh("echo a.monitor"), Duration::from_secs(60), &stop).as_deref(), Some(&b"a.monitor\n"[..]));
    assert_eq!((why(NO_PROGRAM, None), why(NO_PROGRAM, Some("code".into())), why(NO_PROGRAM, Some("rustyoffice".into()))), (NO_PROGRAM, NO_PROGRAM, IN_SNAP));
    // It ends in the middle: what it gave stays, and it says so.
    let mut s = first([sh("printf abcd")].into_iter(), &stop).ok().unwrap();
    let mut heard = vec![];
    assert_eq!(std::iter::repeat_with(|| s.read(&mut heard)).find(|r| r.is_err()), Some(Err(LOST)));
    assert_eq!(heard.len(), 2);
}
