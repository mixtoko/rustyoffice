//! The first frame of a video, for its poster: asked of a process of its own, as when it plays,
//! with a limit of time and of size. Whatever happens to its decoder happens there.
use super::*;
use std::process::Stdio;

/// The largest side of a poster, in pixels.
const SIDE: u32 = 960;
/// How long it may take: the first time, the library of the system looks at all its plugins.
const LIMIT: Duration = Duration::from_secs(12);
/// A film that begins in black, or in any other colour alone, is looked at for this long, in
/// milliseconds, until something is seen.
const BLANK: u64 = 1500;

/// A frame, `0xRRGGBB` each pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}
/// The first frame of a file, or none if it cannot be known here or takes too long. It waits: never
/// from the thread of a window.
#[cfg_attr(test, allow(dead_code))]
pub fn of(file: &Path) -> Option<Still> {
    let o = Options { file: file.into(), size: (SIDE, SIDE), from: 0, to: None, cut: 0, fade: (0, 0), volume: 0., mute: true, looping: false, silent: true, still: true };
    let mut c = command(&o).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    // While it is open, it goes on.
    let hold = c.stdin.take();
    let out = c.stdout.take();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::Builder::new().name("poster".into()).spawn(move || tx.send(out.and_then(first)));
    let r = rx.recv_timeout(LIMIT).ok().flatten();
    drop(hold);
    let _ = c.kill();
    let _ = c.wait();
    drop(reader);
    r
}
/// The first frame among what a process says.
fn first(mut r: impl Read) -> Option<Still> {
    let mut px = vec![];
    // It says little more: one that goes on without a frame is not waited for.
    for _ in 0..100 {
        match Said::read(&mut r, &mut px).ok()? {
            Said::Frame { w, h, .. } => return (w <= SIDE as usize && h <= SIDE as usize).then_some(Still { w, h, px }),
            Said::Unknown | Said::Ended => return None,
            Said::Ready { .. } | Said::At(_) => {}
        }
    }
    None
}
/// The largest size of that shape that fits in another one, without making it bigger.
fn within((w, h): (u32, u32), most: (u32, u32)) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (most.0.max(2), (most.0 / 16 * 9).max(2));
    }
    let k = (most.0 as f64 / w as f64).min(most.1 as f64 / h as f64).min(1.);
    (((w as f64 * k).round() as u32).max(2), ((h as f64 * k).round() as u32).max(2))
}
/// Whether all of it is of one colour, or almost: some pixels are enough to know.
fn blank(px: &[u8]) -> bool {
    let (mut low, mut high) = ([255u8; 3], [0u8; 3]);
    let px = px.as_chunks::<4>().0;
    for p in px.iter().step_by((px.len() / 2048).max(1)) {
        for k in 0..3 {
            (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k]));
        }
    }
    (0..3).all(|k| high[k].saturating_sub(low[k]) < 16)
}
/// In the process: gives the frame and ends.
pub(super) fn run<E: Engine>(e: &mut E, o: &Options, tell: &mut dyn FnMut(Said, &[u8]) -> std::io::Result<()>) -> std::io::Result<()> {
    let Some(own) = e.picture() else { return tell(Said::Unknown, &[]) };
    let (w, h) = within(own, o.size);
    e.size(w, h);
    // The one it already has ready is of the size it was opened with.
    e.seek(0);
    e.volume(0., true);
    e.play(true);
    let (mut px, mut new, mut last) = (vec![], vec![], None);
    let until = Instant::now() + LIMIT;
    while Instant::now() < until {
        match e.next(Duration::from_millis(40), &mut new) {
            // One in transit may still have the other size.
            Next::Frame(w2, h2) if (w2, h2) == (w, h) && new.len() == w as usize * h as usize * 4 && new.len() <= MAX_PIXELS * 4 => {
                std::mem::swap(&mut px, &mut new);
                last = Some((w as usize, h as usize));
                if !blank(&px) || e.position() >= BLANK {
                    break;
                }
            }
            Next::Frame(..) | Next::Nothing => {}
            Next::Ended => break,
            Next::Broken => return Err(std::io::ErrorKind::Other.into()),
        }
    }
    match last {
        Some((w, h)) => tell(Said::Frame { w, h, at: 0 }, &px),
        None => tell(Said::Unknown, &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_its_shape_and_never_bigger() {
        assert_eq!(within((3840, 2160), (1280, 1280)), (1280, 720));
        assert_eq!(within((1080, 1920), (1280, 1280)), (720, 1280));
        assert_eq!(within((64, 36), (1280, 1280)), (64, 36));
        assert_eq!(within((0, 0), (1280, 1280)), (1280, 720));
        for s in [(u32::MAX, 1), (1, u32::MAX), (u32::MAX, u32::MAX)] {
            let (w, h) = within(s, (1280, 1280));
            assert!((2..=1280).contains(&w) && (2..=1280).contains(&h));
        }
    }
    #[test]
    fn only_a_frame_that_can_be_a_poster() {
        let frame = |w: u32, h: u32| {
            let mut b = Said::Ready { length: 5, picture: true }.write().to_vec();
            b.extend(Said::Frame { w: w as usize, h: h as usize, at: 0 }.write());
            b.extend(std::iter::repeat_n(9, (w * h * 4) as usize));
            b
        };
        assert_eq!(first(&frame(2, 3)[..]), Some(Still { w: 2, h: 3, px: vec![0x090909; 6] }));
        assert_eq!(first(&frame(961, 1)[..]), None);
        assert_eq!(first(&frame(2, 3)[..50]), None);
        assert_eq!(first(&Said::Unknown.write()[..]), None);
        assert_eq!(first(&Said::At(3).write().repeat(500)[..]), None);
    }
    #[test]
    fn a_frame_of_one_colour_says_nothing() {
        assert!(blank(&[]) && blank(&[3; 4000]));
        let mut px = vec![3u8; 40_000];
        px[20_000..30_000].fill(200);
        assert!(!blank(&px));
    }
}
