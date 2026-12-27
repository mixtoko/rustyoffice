use super::*;
use std::sync::mpsc::channel;

#[test]
fn options_and_orders_go_and_come() {
    let o = Options { file: "/tmp/a b.mp4".into(), size: (640, 360), from: 5, to: Some(900), cut: 7, fade: (250, 0), volume: 0.5, mute: true, looping: true, silent: true, still: true };
    let a = o.args();
    assert_eq!(a[0], OPTION);
    assert_eq!(Options::read(&a[1..]).as_ref(), Some(&o));
    let plain = Options { to: None, cut: 0, fade: (0, 0), still: false, mute: false, looping: false, silent: false, ..o };
    assert_eq!(Options::read(&plain.args()[1..]), Some(plain));
    for bad in [&[][..], &["a", "size=3"], &["a", "volume=nan"], &["a", "what"], &["a", "from=-1"], &["a", "fade=3"], &["a", "cut=x"]] {
        assert_eq!(Options::read(&bad.iter().map(Into::into).collect::<Vec<_>>()), None);
    }
    for o in [Order::Play, Order::Pause, Order::Seek(12), Order::Volume(0.25), Order::Mute(true), Order::Mute(false), Order::Show(false), Order::Size(3, 4)] {
        assert_eq!(Order::read(&o.line()), Some(o));
    }
    assert_eq!(["", "fly", "seek x", "size 3"].map(Order::read), [None; 4]);
}
#[test]
fn messages_go_and_come() {
    let mut b = vec![];
    let all = [Said::Ready { length: 1 << 40, picture: true }, Said::At(7), Said::Frame { w: 2, h: 1, at: 9 }, Said::Ended, Said::Unknown];
    for s in all {
        b.extend(s.write());
        if let Said::Frame { .. } = s {
            b.extend([1, 2, 3, 99, 4, 5, 6, 99]);
        }
    }
    let (mut r, mut px) = (&b[..], vec![]);
    for s in all {
        assert_eq!(Said::read(&mut r, &mut px).unwrap(), s);
    }
    assert_eq!(px, [0x030201, 0x060504]);
    assert!(Said::read(&mut r, &mut px).is_err());
}
/// What comes from a process that has gone wrong is not trusted.
#[test]
fn no_message_is_an_error_and_not_memory() {
    let mut px = vec![];
    for (w, h) in [(0, 5), (u32::MAX, u32::MAX), (1 << 16, 1 << 16), (8192, 8192)] {
        let mut b = b"FRM.".to_vec();
        b.extend(w.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend([0; 8]);
        assert!(Said::read(&mut &b[..], &mut px).is_err());
        assert_eq!(px.capacity(), 0);
    }
    assert!(Said::read(&mut &[b'x'; 64][..], &mut px).is_err());
    assert!(Said::read(&mut &b"FRM."[..], &mut px).is_err());
    // Cut in the middle of its pixels.
    let mut b = Said::Frame { w: 4, h: 4, at: 0 }.write().to_vec();
    b.extend([0; 30]);
    assert!(Said::read(&mut &b[..], &mut px).is_err());
}
#[test]
fn sizes_of_the_frames() {
    // As on the screen, up to full HD.
    assert_eq!(scaled((800, 450), Some((320, 180))), (800, 450));
    assert_eq!(scaled((1920, 1080), Some((320, 180))), (1920, 1080));
    // A 4K screen: only a video that has as much.
    assert_eq!(scaled((3840, 2160), Some((1280, 720))), (1920, 1080));
    assert_eq!(scaled((3840, 2160), Some((3840, 2160))), (3840, 2160));
    for s in [(0, 0), (1, u32::MAX), (u32::MAX, u32::MAX), (u32::MAX, 1), (100_000, 10)] {
        for own in [None, Some((0, 0)), Some((u32::MAX, u32::MAX))] {
            let (w, h) = scaled(s, own);
            assert!(w >= 2 && h >= 2 && w as usize * h as usize <= MAX_PIXELS, "{s:?} {own:?}: {w}x{h}");
        }
    }
}

/// An engine of a film of 10 frames of 40 ms.
struct Film {
    at: u64,
    on: bool,
    size: (u32, u32),
    /// Its picture has to be given again.
    new: bool,
}
impl Engine for Film {
    fn open(o: &Options) -> Result<Film, String> {
        if o.file == Path::new("nothing") { Err("nothing".into()) } else { Ok(Film { at: 0, on: false, size: (1, 1), new: true }) }
    }
    fn length(&mut self) -> Option<u64> {
        Some(400)
    }
    fn picture(&mut self) -> Option<(u32, u32)> {
        Some((4, 2))
    }
    fn size(&mut self, w: u32, h: u32) {
        self.size = (w, h);
    }
    fn play(&mut self, on: bool) {
        self.on = on;
    }
    fn seek(&mut self, ms: u64) {
        (self.at, self.new) = (ms, true);
    }
    fn volume(&mut self, _: f32, _: bool) {}
    fn position(&mut self) -> u64 {
        self.at
    }
    fn next(&mut self, _: Duration, out: &mut Vec<u8>) -> Next {
        if !self.on && !self.new {
            return Next::Nothing;
        }
        if self.on {
            if self.at >= 400 {
                return Next::Ended;
            }
            self.at += 40;
        }
        self.new = false;
        *out = vec![7; (self.size.0 * self.size.1 * 4) as usize];
        Next::Frame(self.size.0, self.size.1)
    }
}
fn options(file: &str) -> Options {
    Options { file: file.into(), size: (4, 2), from: 0, to: None, cut: 0, fade: (0, 0), volume: 1., mute: false, looping: false, silent: true, still: false }
}
/// What it says until its orders end, or until as many messages.
fn said(o: &Options, orders: &[Order], most: usize) -> Vec<Said> {
    struct Few(Vec<u8>, usize);
    impl Write for Few {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.0.len() > self.1 {
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            self.0.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let (tx, rx) = channel();
    orders.iter().for_each(|o| tx.send(*o).unwrap());
    drop(tx);
    let mut out = Few(vec![], most * (HEAD + 32));
    let _ = run::<Film>(o, &rx, &mut out);
    let (mut r, mut px, mut v) = (&out.0[..], vec![], vec![]);
    while let Ok(s) = Said::read(&mut r, &mut px) {
        v.push(s);
    }
    v
}
fn frames(v: &[Said]) -> Vec<u64> {
    v.iter().filter_map(|s| if let Said::Frame { at, .. } = s { Some(*at) } else { None }).collect()
}
#[test]
fn a_film_from_its_beginning_to_its_end() {
    let v = said(&options("a"), &[], 100);
    assert_eq!(v[0], Said::Ready { length: 400, picture: true });
    assert_eq!(frames(&v), (1..=10).map(|i| i * 40).collect::<Vec<u64>>());
    assert_eq!(v.last(), Some(&Said::Ended));
    assert_eq!(said(&options("nothing"), &[], 100), [Said::Unknown]);
    // A part of it.
    let v = said(&Options { from: 100, to: Some(200), ..options("a") }, &[], 100);
    assert_eq!(frames(&v), [140, 180, 220]);
    // Again and again, until nobody listens.
    let v = said(&Options { looping: true, ..options("a") }, &[], 35);
    assert!(frames(&v).iter().filter(|t| **t == 40).count() >= 3 && !v.contains(&Said::Ended));
    // Not if there is nearly nothing to repeat.
    let v = said(&Options { looping: true, to: Some(80), ..options("a") }, &[], 35);
    assert_eq!((frames(&v).len(), v.last()), (2, Some(&Said::Ended)));
}
#[test]
fn orders_are_followed() {
    // Of the jumps that wait only the last one is made; paused, its frame is seen, and one.
    let v = said(&options("a"), &[Order::Pause, Order::Seek(80), Order::Seek(160), Order::Size(6, 4)], 100);
    assert_eq!(v[1..], [Said::Frame { w: 6, h: 4, at: 160 }]);
    // Out of sight it goes on without frames.
    let v = said(&options("a"), &[Order::Show(false)], 100);
    assert!(frames(&v).is_empty() && v.last() == Some(&Said::Ended));
}

/// Without a window nothing plays, unless it is asked to be quiet: and then it is.
#[test]
fn who_plays_and_who_is_quiet() {
    let silent = std::env::var_os(SILENT).is_some();
    assert_eq!((wanted(true), wanted(false)), (Some(silent), silent.then_some(true)));
}

/// Whatever the file is, its process cannot open a window nor follow it to other places.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn what_the_process_is_given() {
    let o = Options::read(&["a.mp4".into()]).unwrap();
    let c = command(&o);
    let env = |k: &str| c.get_envs().find(|e| e.0 == k).map(|e| e.1.map(|v| v.to_string_lossy().into_owned()));
    assert_eq!((env("DISPLAY"), env("WAYLAND_DISPLAY")), (Some(None), Some(None)));
    let ranks = env("GST_PLUGIN_FEATURE_RANK").flatten().unwrap();
    assert!(ranks.contains("hlsdemux2:NONE") && ranks.contains("dashdemux:NONE"), "{ranks}");
    // The versions that do not know that are not used.
    assert_eq!([(1, 16), (1, 18), (1, 28), (2, 0), (0, 10)].map(|v| system::recent(v.0, v.1)), [false, true, true, true, false]);
}

#[test]
fn a_frame_keeps_the_shape_of_its_video() {
    let own = Some((1920, 1080));
    assert_eq!((alike((853, 480), own), alike((1280, 720), own), alike((300, 200), None)), ((853, 480), (1280, 720), (300, 200)));
    // Stretched by the slide: as much detail as the longest side asks for.
    assert_eq!((alike((800, 100), own), alike((100, 450), own)), ((800, 450), (800, 450)));
    let (w, h) = alike((8192, 2), Some((10, 5000)));
    assert!(w as usize * h as usize <= MAX_PIXELS && w >= 2, "{w} {h}");
    assert_eq!([1.5, f64::NAN, f64::INFINITY, -1.].map(milliseconds), [Some(1500), None, None, None]);
}
#[test]
fn a_list_is_no_video() {
    for s in [&b"#EXTM3U\n#EXT-X-VERSION:3"[..], b"\xEF\xBB\xBF\n <?xml version=\"1.0\"?><MPD>", b"[Reference]\nRef1=http://x", b"\xFF\xFE<\0a\0s\0x\0"] {
        assert!(is_list(s), "{s:?}");
    }
    for s in [&b"\0\0\0\x18ftypmp42"[..], b"\x1A\x45\xDF\xA3", b"RIFF\x10\0\0\0AVI LIST", b"OggS", b"ID3", b"\0\0\x01\xBA", b"G@\0\x10", b""] {
        assert!(!is_list(s), "{s:?}");
    }
}

#[test]
fn its_end_when_only_the_player_knows_it() {
    let o = Options { from: 100, cut: 200, ..options("a") };
    assert_eq!(frames(&said(&o, &[], 100)), [140, 180, 220]);
    assert_eq!([end_of(0, Some(5), 9, 100), end_of(0, None, 30, 100), end_of(0, None, 0, 0), end_of(50, None, 60, 100), end_of(0, None, u64::MAX, 9)], [Some(5), Some(70), None, None, None]);
}
#[test]
fn it_comes_and_goes_little_by_little() {
    let v = |at, end| faded(at, 1000, end, (500, 200));
    assert_eq!([v(0, Some(3000)), v(1000, Some(3000)), v(1250, Some(3000)), v(2000, Some(3000)), v(2900, Some(3000)), v(3000, Some(3000)), v(9000, Some(3000))], [0., 0., 0.5, 1., 0.5, 0., 0.]);
    // Without a known end it only comes.
    assert_eq!(v(9000, None), 1.);
    assert_eq!(faded(5, 5, Some(5), (0, 0)), 1.);
    let mut px = [200, 100, 7, 255];
    darken(&mut px, 1.);
    assert_eq!(px, [200, 100, 7, 255]);
    darken(&mut px, 0.5);
    assert_eq!(px[..3], [100, 50, 3]);
    darken(&mut px, 0.);
    assert_eq!(px, [0; 4]);
}
#[test]
fn only_its_first_frame() {
    // All of it of one colour: the last one there is, and nothing more.
    let still = Options { still: true, size: (960, 960), ..options("a") };
    assert_eq!(said(&still, &[], 100), [Said::Frame { w: 4, h: 2, at: 0 }]);
    assert_eq!(said(&Options { file: "nothing".into(), ..still }, &[], 100), [Said::Unknown]);
}
/// Pixels that are not square: the picture is as wide, or as high, as it is seen.
#[test]
fn a_size_with_square_pixels() {
    for (own, pixel, seen) in [((360, 288), (64, 45), (512, 288)), ((720, 480), (8, 9), (720, 540)), ((640, 360), (1, 1), (640, 360)), ((4, 2), (0, 0), (4, 2)), ((4000, 2), (u32::MAX, 1), (1 << 15, 2))] {
        assert_eq!(square(own, pixel), seen);
    }
}
