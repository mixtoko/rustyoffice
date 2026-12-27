//! AVFoundation, the media library of macOS: an `AVPlayer` with an output that gives its frames at
//! the size it is asked for. Loaded when a video is played, not when the program starts. It also
//! builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::*;
use crate::platform::objc::{class, large, message, ns_string, rust_string, Id};
use std::ffi::{c_int, c_void, CStr};
use std::ptr::null_mut;

/// `CMTime`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Time {
    pub value: i64,
    pub scale: i32,
    pub flags: u32,
    pub epoch: i64,
}
pub(crate) const ZERO: Time = Time { value: 0, scale: 1, flags: 1, epoch: 0 };
impl Time {
    fn new(ms: u64) -> Time {
        Time { value: ms.min(i64::MAX as u64) as i64, scale: 1000, flags: 1, epoch: 0 }
    }
    fn ms(self) -> Option<u64> {
        // Neither indefinite nor infinite.
        (self.flags & 0x1D == 1 && self.scale > 0).then(|| milliseconds(self.value as f64 / self.scale as f64)).flatten()
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Size {
    pub w: f64,
    pub h: f64,
}

macro_rules! library {
    (struct $all:ident; $($name:ident: fn($($t:ty),*) -> $r:ty;)*) => {
        /// The functions used of Core Video and Core Foundation, with the signatures of their headers.
        #[allow(non_snake_case)]
        struct $all { $($name: unsafe extern "C" fn($($t),*) -> $r,)* }
        impl $all {
            /// # Safety
            /// The libraries that have them are loaded.
            #[allow(non_snake_case)]
            unsafe fn load() -> Option<$all> {
                $(
                    let $name = libc::dlsym(libc::RTLD_DEFAULT, concat!(stringify!($name), "\0").as_ptr().cast());
                    if $name.is_null() {
                        return None;
                    }
                )*
                Some($all { $($name: std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($t),*) -> $r>($name),)* })
            }
        }
    };
}
pub(crate) use library;
library! {
    struct Calls;
    CVPixelBufferLockBaseAddress: fn(Id, u64) -> c_int;
    CVPixelBufferUnlockBaseAddress: fn(Id, u64) -> c_int;
    CVPixelBufferGetBaseAddress: fn(Id) -> *const u8;
    CVPixelBufferGetBytesPerRow: fn(Id) -> usize;
    CVPixelBufferGetWidth: fn(Id) -> usize;
    CVPixelBufferGetHeight: fn(Id) -> usize;
    CVPixelBufferRelease: fn(Id) -> ();
    CFRunLoopRunInMode: fn(Id, f64, u8) -> c_int;
}
/// `AVAssetReferenceRestrictionForbidAll`.
pub(crate) const FORBID_ALL: usize = 0xFFFF;
const READ_ONLY: u64 = 1;
pub(crate) const BGRA: u32 = u32::from_be_bytes(*b"BGRA");

/// A constant of a loaded library that is an object, as the keys of dictionaries are.
pub(crate) unsafe fn constant(name: &CStr) -> Option<Id> {
    let p = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const Id;
    (!p.is_null()).then(|| *p).filter(|o| !o.is_null())
}
/// What is made in between goes away at the end.
pub(crate) struct Pool(Id);
impl Pool {
    pub fn new() -> Pool {
        // SAFETY: the class is always there; it is drained by the thread that made it.
        unsafe { Pool(message!(message!(class(c"NSAutoreleasePool"), c"alloc"; Id), c"init"; Id)) }
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: as above, and only once.
        unsafe { message!(self.0, c"drain"; ()) };
    }
}

/// Standard output for the frames alone: what a library prints goes nowhere. And the limits of the process,
/// whose files are small unless it `writes` one.
pub fn prepare(writes: bool) -> Option<impl Write> {
    use std::os::fd::AsFd;
    let out = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    // SAFETY: plain calls with valid descriptors and structures; no other thread uses them yet.
    unsafe {
        let nothing = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if nothing < 0 || libc::dup2(nothing, 1) < 0 {
            return None;
        }
        libc::setrlimit(libc::RLIMIT_CORE, &libc::rlimit { rlim_cur: 0, rlim_max: 0 });
        if !writes {
            libc::setrlimit(libc::RLIMIT_FSIZE, &libc::rlimit { rlim_cur: 256 << 20, rlim_max: 256 << 20 });
        }
    }
    Some(std::fs::File::from(out))
}
/// Without what the libraries do at the end, which may wait for a decoder that does not answer.
pub fn leave(code: i32) -> ! {
    // SAFETY: it does not return.
    unsafe { libc::_exit(code) }
}
pub fn environment(_: &mut std::process::Command) {}

pub struct System {
    calls: Calls,
    mode: Id,
    /// They live as long as the process.
    player: Id,
    item: Id,
    output: Option<(Id, u32, u32)>,
    picture: Option<(u32, u32)>,
    playing: bool,
    silent: bool,
    loud: (f32, bool),
}
impl System {
    /// Lets the library do its work: its news come through the loop of the main thread.
    fn turn(&self, d: Duration) -> c_int {
        let begun = Instant::now();
        // SAFETY: the mode is a constant of the system.
        let answer = unsafe { (self.calls.CFRunLoopRunInMode)(self.mode, d.as_secs_f64(), 1) };
        // With nothing to wait for it does not wait.
        if begun.elapsed() < Duration::from_millis(1) {
            std::thread::sleep(d.min(Duration::from_millis(3)));
        }
        answer
    }
    /// 1: it can be played; 2: it cannot.
    fn status(&self) -> isize {
        // SAFETY: the item is alive while the process is; as in all the ones below.
        unsafe { message!(self.item, c"status"; isize) }
    }
    /// # Safety
    /// On the main thread of its own process.
    unsafe fn start(o: &Options) -> Result<System, String> {
        for lib in [c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation", c"/System/Library/Frameworks/CoreVideo.framework/CoreVideo", c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation"] {
            if libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL).is_null() {
                return Err(format!("no library: {}", lib.to_string_lossy()));
            }
        }
        let calls = Calls::load().ok_or("no library: a function is not there")?;
        let mode = constant(c"kCFRunLoopDefaultMode").ok_or("no mode for the loop")?;
        let url = message!(class(c"NSURL"), c"fileURLWithPath:", ns_string(o.file.to_str().ok_or("a name that is no text")?) => Id; Id);
        if url.is_null() || class(c"AVPlayer").is_null() {
            return Err("no address or no player".into());
        }
        // A film may say that its pictures are in another file, here or in the network: that one is not opened.
        let key = constant(c"AVURLAssetReferenceRestrictionsKey").ok_or("no way to forbid other files")?;
        let forbidden = message!(class(c"NSNumber"), c"numberWithUnsignedInteger:", FORBID_ALL => usize; Id);
        let options = message!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", forbidden => Id, key => Id; Id);
        if options.is_null() {
            return Err("no options".into());
        }
        let asset = message!(class(c"AVURLAsset"), c"URLAssetWithURL:options:", url => Id, options => Id; Id);
        if asset.is_null() {
            return Err("no asset".into());
        }
        let item = message!(message!(class(c"AVPlayerItem"), c"alloc"; Id), c"initWithAsset:", asset => Id; Id);
        let player = message!(message!(class(c"AVPlayer"), c"alloc"; Id), c"initWithPlayerItem:", item => Id; Id);
        if item.is_null() || player.is_null() {
            return Err("no item or no player".into());
        }
        let mut s = System { calls, mode, player, item, output: None, picture: None, playing: false, silent: o.silent, loud: (-1., false) };
        s.volume(o.volume, o.mute);
        let until = Instant::now() + OPENING;
        let mut answer = 0;
        while s.status() == 0 && Instant::now() < until {
            answer = s.turn(Duration::from_millis(20));
        }
        match s.status() {
            1 => {}
            0 => return Err(format!("not opened in {} s; the loop answers {answer}; {}", OPENING.as_secs(), s.state(asset))),
            _ => return Err(format!("it fails; {}", s.state(asset))),
        }
        let tracks = message!(asset, c"tracksWithMediaType:", ns_string("vide") => Id; Id);
        let track = if tracks.is_null() { null_mut() } else { message!(tracks, c"firstObject"; Id) };
        if !track.is_null() {
            // One that is there and cannot be shown is for another program.
            if message!(track, c"isDecodable"; i8) == 0 {
                return Err("nothing here decodes its picture".into());
            }
            s.turned(asset, track);
            let of = |v: f64| if v.is_finite() { v.round().clamp(0., 65535.) as u32 } else { 0 };
            let some = |z: Size| Some((of(z.w), of(z.h))).filter(|z| z.0 > 0 && z.1 > 0);
            // It may come a little after the rest. That of the track is before it is turned.
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                s.picture = some(message!(item, c"presentationSize"; Size));
                if s.picture.is_some() || Instant::now() >= until {
                    break;
                }
                s.turn(Duration::from_millis(20));
            }
            s.picture = s.picture.or_else(|| some(message!(track, c"naturalSize"; Size)));
            s.picture.ok_or("a picture without a size")?;
        }
        Ok(s)
    }
    /// How everything is, to know why it does not open. Nothing here waits.
    ///
    /// # Safety
    /// The asset is alive, and there is a pool.
    unsafe fn state(&self, asset: Id) -> String {
        let error = |o: Id| {
            let e = message!(o, c"error"; Id);
            if e.is_null() { None } else { rust_string(message!(e, c"description"; Id)) }.unwrap_or_else(|| "none".into())
        };
        // 0 nobody has asked for it, 1 on its way, 2 there, 3 failed, 4 cancelled.
        let known = ["tracks", "duration", "playable"].map(|k| message!(asset, c"statusOfValueForKey:error:", ns_string(k) => Id, null_mut() => *mut Id; isize));
        let (main, player) = (message!(class(c"NSThread"), c"isMainThread"; i8), message!(self.player, c"status"; isize));
        format!("main thread {main}, item {}, player {player}, tracks, duration and playable {known:?}, error of the item: {}, of the player: {}", self.status(), error(self.item), error(self.player))
    }
    /// The frames come out as they are in the file: a video of a phone on its side has to be turned.
    ///
    /// # Safety
    /// Both are alive.
    unsafe fn turned(&self, asset: Id, track: Id) {
        // As a value, for it is too big to be returned.
        let v = message!(track, c"valueForKey:", ns_string("preferredTransform") => Id; Id);
        if v.is_null() {
            return;
        }
        let mut m = [0f64; 6];
        message!(v, c"getValue:size:", m.as_mut_ptr() => *mut f64, std::mem::size_of_val(&m) => usize; ());
        if m[..4] != [1., 0., 0., 1.] {
            let c = message!(class(c"AVVideoComposition"), c"videoCompositionWithPropertiesOfAsset:", asset => Id; Id);
            if !c.is_null() {
                message!(self.item, c"setVideoComposition:", c => Id; ());
            }
        }
    }
    /// The frame of now, if there is a new one.
    fn frame(&self, out: &mut Vec<u8>) -> Option<(u32, u32)> {
        let output = self.output?.0;
        // SAFETY: the output is alive; the buffer is checked, only what is in it is read, and it is
        // freed once.
        unsafe {
            let now: Time = large(self.item, c"currentTime");
            if message!(output, c"hasNewPixelBufferForItemTime:", now => Time; i8) == 0 {
                return None;
            }
            let b = message!(output, c"copyPixelBufferForItemTime:itemTimeForDisplay:", now => Time, null_mut() => *mut Time; Id);
            if b.is_null() {
                return None;
            }
            let c = &self.calls;
            let mut r = None;
            if (c.CVPixelBufferLockBaseAddress)(b, READ_ONLY) == 0 {
                let (w, h, row, p) = ((c.CVPixelBufferGetWidth)(b), (c.CVPixelBufferGetHeight)(b), (c.CVPixelBufferGetBytesPerRow)(b), (c.CVPixelBufferGetBaseAddress)(b));
                if !p.is_null() && w > 0 && h > 0 && row >= w * 4 && w.checked_mul(h).is_some_and(|n| n <= MAX_PIXELS) {
                    out.clear();
                    out.reserve(w * h * 4);
                    (0..h).for_each(|y| out.extend_from_slice(std::slice::from_raw_parts(p.add(y * row), w * 4)));
                    r = Some((w as u32, h as u32));
                }
                (c.CVPixelBufferUnlockBaseAddress)(b, READ_ONLY);
            }
            (c.CVPixelBufferRelease)(b);
            r
        }
    }
    /// It stops by itself at its end.
    fn stopped(&self) -> bool {
        // SAFETY: the player is alive. 0 is `AVPlayerTimeControlStatusPaused`.
        self.playing && unsafe { message!(self.player, c"timeControlStatus"; isize) } == 0
    }
}
impl Engine for System {
    fn open(o: &Options) -> Result<System, String> {
        let _pool = Pool::new();
        // SAFETY: the main thread of the process; every object is checked before it is used, and each
        // message has the types of its header.
        unsafe { System::start(o) }
    }
    fn length(&mut self) -> Option<u64> {
        // SAFETY: as above.
        unsafe { large::<Time>(self.item, c"duration") }.ms()
    }
    fn picture(&mut self) -> Option<(u32, u32)> {
        self.picture
    }
    fn size(&mut self, w: u32, h: u32) {
        let (w, h) = alike((w, h), self.picture);
        if self.picture.is_none() || self.output.is_some_and(|o| (o.1, o.2) == (w, h)) {
            return;
        }
        let _pool = Pool::new();
        // SAFETY: as above; the dictionary keeps what is put in it, and the item its output.
        unsafe {
            let number = |n: u32| message!(class(c"NSNumber"), c"numberWithUnsignedInt:", n => u32; Id);
            let d = message!(class(c"NSMutableDictionary"), c"dictionary"; Id);
            for (k, v) in [(c"kCVPixelBufferPixelFormatTypeKey", BGRA), (c"kCVPixelBufferWidthKey", w), (c"kCVPixelBufferHeightKey", h)] {
                let Some(k) = constant(k) else { return };
                message!(d, c"setObject:forKey:", number(v) => Id, k => Id; ());
            }
            let new = message!(message!(class(c"AVPlayerItemVideoOutput"), c"alloc"; Id), c"initWithPixelBufferAttributes:", d => Id; Id);
            if new.is_null() {
                return;
            }
            if let Some((old, ..)) = self.output.replace((new, w, h)) {
                message!(self.item, c"removeOutput:", old => Id; ());
                message!(old, c"release"; ());
            }
            message!(self.item, c"addOutput:", new => Id; ());
        }
    }
    fn play(&mut self, on: bool) {
        if self.playing != on {
            self.playing = on;
            // SAFETY: as above.
            unsafe { if on { message!(self.player, c"play"; ()) } else { message!(self.player, c"pause"; ()) } };
        }
    }
    fn seek(&mut self, ms: u64) {
        // SAFETY: as above. At its end it stops: to go on it has to be told again.
        unsafe {
            message!(self.player, c"seekToTime:toleranceBefore:toleranceAfter:", Time::new(ms) => Time, ZERO => Time, ZERO => Time; ());
            if self.playing {
                message!(self.player, c"play"; ());
            }
        }
    }
    fn volume(&mut self, volume: f32, mute: bool) {
        if self.loud != (volume, mute) {
            self.loud = (volume, mute);
            let (volume, mute) = if self.silent { (0., true) } else { (volume.clamp(0., 1.), mute) };
            // SAFETY: as above.
            unsafe {
                message!(self.player, c"setMuted:", mute as i8 => i8; ());
                message!(self.player, c"setVolume:", volume => f32; ());
            }
        }
    }
    fn position(&mut self) -> u64 {
        // SAFETY: as above.
        unsafe { large::<Time>(self.item, c"currentTime") }.ms().unwrap_or(0)
    }
    fn next(&mut self, wait: Duration, out: &mut Vec<u8>) -> Next {
        let _pool = Pool::new();
        let until = Instant::now() + wait;
        loop {
            if let Some((w, h)) = self.frame(out) {
                return Next::Frame(w, h);
            }
            if self.status() == 2 {
                return Next::Broken;
            }
            if self.stopped() {
                // Not at its end: something else has stopped it, and it goes on.
                let (at, end) = (self.position(), self.length());
                if end.is_none_or(|e| at + 100 >= e) {
                    return Next::Ended;
                }
                // SAFETY: as above.
                unsafe { message!(self.player, c"play"; ()) };
            }
            if Instant::now() >= until {
                return Next::Nothing;
            }
            self.turn(Duration::from_millis(4));
        }
    }
}
