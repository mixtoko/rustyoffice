//! Writes a video with AVFoundation: an `AVAssetWriter` with an input for the frames and another one for the
//! sound. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::reel::{upright, Pictures, Shot, Why};
use super::*;
#[cfg(not(target_os = "macos"))]
use crate::player::av_foundation as base;
#[cfg(target_os = "macos")]
use crate::player::system as base;
use crate::platform::objc::{class, large, message, ns_string, rust_string, Id};
use base::{constant, library, Pool, Size, Time, BGRA, FORBID_ALL, ZERO};
use std::ffi::c_void;
use std::ptr::{null, null_mut};

/// `AudioStreamBasicDescription`.
#[repr(C)]
struct Format {
    rate: f64,
    kind: u32,
    flags: u32,
    bytes_a_packet: u32,
    frames_a_packet: u32,
    bytes_a_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}
library! {
    struct Calls;
    CVPixelBufferCreate: fn(*const c_void, usize, usize, u32, Id, *mut Id) -> i32;
    CVPixelBufferLockBaseAddress: fn(Id, u64) -> i32;
    CVPixelBufferUnlockBaseAddress: fn(Id, u64) -> i32;
    CVPixelBufferGetBaseAddress: fn(Id) -> *mut u8;
    CVPixelBufferGetBytesPerRow: fn(Id) -> usize;
    CFRelease: fn(Id) -> ();
    CMAudioFormatDescriptionCreate: fn(*const c_void, *const Format, usize, *const c_void, usize, *const c_void, Id, *mut Id) -> i32;
    CMBlockBufferCreateWithMemoryBlock: fn(*const c_void, *mut c_void, usize, *const c_void, *const c_void, usize, usize, u32, *mut Id) -> i32;
    CMBlockBufferReplaceDataBytes: fn(*const c_void, Id, usize, usize) -> i32;
    CMAudioSampleBufferCreateReadyWithPacketDescriptions: fn(*const c_void, Id, Id, isize, Time, *const c_void, *mut Id) -> i32;
}

pub struct Movie {
    calls: Calls,
    writer: Id,
    pictures: Id,
    adaptor: Id,
    /// Its input and the description of its samples.
    sounds: Option<(Id, Id)>,
    /// Samples that the writer has not taken yet, and those it has.
    held: Vec<i16>,
    spoken: i64,
    /// Pictures that it has not taken yet: the buffer, the number of the frame and how many are left of it.
    queue: std::collections::VecDeque<(Id, u64, u32)>,
    /// How many times `AHEAD` the sound has to be ahead: what this writer has shown that it needs.
    more: f64,
    s: Shape,
}
/// It has taken nothing for so long: it will not.
const STUCK: Duration = Duration::from_secs(90);
/// How far ahead of the pictures the sound has to be for them to be taken, in seconds.
const AHEAD: f64 = 0.5;
/// The least of it, when the pictures that wait are many bytes.
const LEAST_AHEAD: f64 = 0.15;
const MANY: usize = 256 << 20;
/// With all the sound that there is, and wanting more, it has taken nothing for so long: it needs it further ahead.
const SLOW: Duration = Duration::from_millis(500);
const MOST_MORE: f64 = 8.;
impl Movie {
    /// Why it fails.
    unsafe fn error(&self) -> String {
        let e = message!(self.writer, c"error"; Id);
        let why = if e.is_null() { None } else { rust_string(message!(e, c"localizedDescription"; Id)) };
        why.unwrap_or_else(|| "it does not say why".into())
    }
    unsafe fn ready(input: Id) -> bool {
        message!(input, c"isReadyForMoreMediaData"; i8) != 0
    }
    /// The samples held go, if they are wanted now.
    unsafe fn speak(&mut self) -> Result<(), String> {
        let Some((input, form)) = self.sounds.filter(|s| !self.held.is_empty() && Movie::ready(s.0)) else { return Ok(()) };
        const MEMORY_NOW: u32 = 1;
        let (n, long) = (self.held.len(), self.held.len() * 2);
        let (mut block, mut sample) = (null_mut(), null_mut());
        if (self.calls.CMBlockBufferCreateWithMemoryBlock)(null(), null_mut(), long, null(), null(), 0, long, MEMORY_NOW, &mut block) != 0 || block.is_null() {
            return Err("no memory for the sound".into());
        }
        // The samples of a Mac are little-endian too.
        let copied = (self.calls.CMBlockBufferReplaceDataBytes)(self.held.as_ptr().cast(), block, 0, long) == 0;
        let at = Time { value: self.spoken, scale: HZ as i32, flags: 1, epoch: 0 };
        let made = copied && (self.calls.CMAudioSampleBufferCreateReadyWithPacketDescriptions)(null(), block, form, n as isize, at, null(), &mut sample) == 0 && !sample.is_null();
        let taken = made && message!(input, c"appendSampleBuffer:", sample => Id; i8) != 0;
        if !sample.is_null() {
            (self.calls.CFRelease)(sample);
        }
        (self.calls.CFRelease)(block);
        if !taken {
            return Err(self.error());
        }
        self.spoken += n as i64;
        self.held.clear();
        Ok(())
    }
    /// Gives each input what it wants now. Whether something was taken.
    unsafe fn give(&mut self) -> Result<bool, String> {
        const WRITING: isize = 1;
        let before = self.spoken;
        self.speak()?;
        let mut some = self.spoken != before;
        while !self.queue.is_empty() && Movie::ready(self.pictures) {
            let (b, at, n) = self.queue[0];
            let when = Time { value: at as i64, scale: self.s.rate as i32, flags: 1, epoch: 0 };
            if message!(self.adaptor, c"appendPixelBuffer:withPresentationTime:", b => Id, when => Time; i8) == 0 {
                return Err(self.error());
            }
            if n > 1 {
                self.queue[0] = (b, at + 1, n - 1);
            } else {
                self.queue.pop_front();
                (self.calls.CFRelease)(b);
            }
            some = true;
        }
        if !some && message!(self.writer, c"status"; isize) != WRITING {
            return Err(self.error());
        }
        Ok(some)
    }
    /// The first picture that waits may do it because the writer wants the sound that goes after it, and that one
    /// has not come yet: nobody would go on if this waited too.
    fn wants_sound(&self) -> bool {
        let Some(first) = self.queue.front().filter(|_| self.sounds.is_some()) else { return false };
        // What has come of it, taken or not: a slow encoder does not make the queue grow.
        let ahead = (self.spoken as f64 + self.held.len() as f64) / HZ as f64 - first.1 as f64 / self.s.rate as f64;
        ahead < self.more * if self.queue.len() * self.s.bytes() > MANY { LEAST_AHEAD } else { AHEAD }
    }
    /// Gives them until that is so.
    unsafe fn until(&mut self, enough: impl Fn(&mut Movie) -> bool) -> Result<(), String> {
        let mut last = std::time::Instant::now();
        let mut slow = last;
        loop {
            let some = self.give()?;
            if enough(self) {
                return Ok(());
            }
            if some {
                last = std::time::Instant::now();
                slow = last;
            } else if slow.elapsed() > SLOW && self.more < MOST_MORE && self.held.is_empty() && self.sounds.is_some_and(|s| Movie::ready(s.0)) {
                // How much it wants is not said anywhere, and it is not always the same.
                self.more *= 2.;
                slow = std::time::Instant::now();
            } else if last.elapsed() > STUCK {
                let wants = |i: Id| if Movie::ready(i) { "wanted" } else { "not wanted" };
                let sound = self.sounds.map_or("none", |s| wants(s.0));
                return Err(format!("it takes nothing more, with {} pictures ({}) and {} samples ({sound}) waiting, and the sound {} times ahead", self.queue.len(), wants(self.pictures), self.held.len(), self.more));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    /// A buffer with the pixels, that has to be released.
    unsafe fn picture(&self, px: &[u8]) -> Result<Id, String> {
        let (w, h) = (self.s.w as usize, self.s.h as usize);
        let mut b = null_mut();
        if (self.calls.CVPixelBufferCreate)(null(), w, h, BGRA, null_mut(), &mut b) != 0 || b.is_null() {
            return Err("no memory for a frame".into());
        }
        (self.calls.CVPixelBufferLockBaseAddress)(b, 0);
        let (to, row) = ((self.calls.CVPixelBufferGetBaseAddress)(b), (self.calls.CVPixelBufferGetBytesPerRow)(b));
        let fits = !to.is_null() && row >= w * 4;
        if fits {
            for (y, line) in px.chunks_exact(w * 4).take(h).enumerate() {
                std::ptr::copy_nonoverlapping(line.as_ptr(), to.add(y * row), line.len());
            }
        }
        (self.calls.CVPixelBufferUnlockBaseAddress)(b, 0);
        if !fits {
            (self.calls.CFRelease)(b);
            return Err("a frame of another size".into());
        }
        Ok(b)
    }
    /// # Safety
    /// On a thread with a pool.
    unsafe fn start(file: &Path, s: &Shape) -> Result<Movie, String> {
        for lib in [c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation", c"/System/Library/Frameworks/CoreVideo.framework/CoreVideo", c"/System/Library/Frameworks/CoreMedia.framework/CoreMedia"] {
            if libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL).is_null() {
                return Err(format!("no {}", lib.to_string_lossy()));
            }
        }
        let calls = Calls::load().ok_or("a function is not there")?;
        let name = |n: &std::ffi::CStr| constant(n).ok_or_else(|| format!("no {}", n.to_string_lossy()));
        let number = |n: u32| message!(class(c"NSNumber"), c"numberWithUnsignedInt:", n => u32; Id);
        let settings = |v: &[(Id, Id)]| {
            let d = message!(class(c"NSMutableDictionary"), c"dictionary"; Id);
            for (k, x) in v {
                message!(d, c"setObject:forKey:", *x => Id, *k => Id; ());
            }
            d
        };
        let url = message!(class(c"NSURL"), c"fileURLWithPath:", ns_string(file.to_str().ok_or("a name that is no text")?) => Id; Id);
        let mut e: Id = null_mut();
        let writer = message!(message!(class(c"AVAssetWriter"), c"alloc"; Id), c"initWithURL:fileType:error:", url => Id, name(c"AVFileTypeMPEG4")? => Id, &mut e => *mut Id; Id);
        if writer.is_null() {
            return Err("the file cannot be written".into());
        }
        let input = |media: Id, d: Id| {
            let i = message!(class(c"AVAssetWriterInput"), c"assetWriterInputWithMediaType:outputSettings:", media => Id, d => Id; Id);
            if i.is_null() || message!(writer, c"canAddInput:", i => Id; i8) == 0 {
                return Err("the encoder does not take this size".to_string());
            }
            message!(i, c"setExpectsMediaDataInRealTime:", 0 => i8; ());
            Ok(message!(i, c"retain"; Id))
        };
        let quality = settings(&[(name(c"AVVideoAverageBitRateKey")?, number(s.bits()))]);
        let pictures = input(name(c"AVMediaTypeVideo")?, settings(&[
            (name(c"AVVideoCodecKey")?, name(c"AVVideoCodecTypeH264")?),
            (name(c"AVVideoWidthKey")?, number(s.w)),
            (name(c"AVVideoHeightKey")?, number(s.h)),
            (name(c"AVVideoCompressionPropertiesKey")?, quality),
        ]))?;
        let adaptor = message!(class(c"AVAssetWriterInputPixelBufferAdaptor"), c"assetWriterInputPixelBufferAdaptorWithAssetWriterInput:sourcePixelBufferAttributes:", pictures => Id, null_mut() => Id; Id);
        let adaptor = message!(adaptor, c"retain"; Id);
        message!(writer, c"addInput:", pictures => Id; ());
        let mut sounds = None;
        if s.sound {
            const AAC: u32 = u32::from_be_bytes(*b"aac ");
            const PCM: u32 = u32::from_be_bytes(*b"lpcm");
            const SIGNED_AND_PACKED: u32 = 4 | 8;
            let i = input(name(c"AVMediaTypeAudio")?, settings(&[
                (name(c"AVFormatIDKey")?, number(AAC)),
                (name(c"AVSampleRateKey")?, number(HZ)),
                (name(c"AVNumberOfChannelsKey")?, number(1)),
                (name(c"AVEncoderBitRateKey")?, number(96_000)),
            ]))?;
            message!(writer, c"addInput:", i => Id; ());
            let form = Format { rate: HZ as f64, kind: PCM, flags: SIGNED_AND_PACKED, bytes_a_packet: 2, frames_a_packet: 1, bytes_a_frame: 2, channels: 1, bits: 16, reserved: 0 };
            let mut d = null_mut();
            if (calls.CMAudioFormatDescriptionCreate)(null(), &form, 0, null(), 0, null(), null_mut(), &mut d) != 0 || d.is_null() {
                return Err("no format for the sound".into());
            }
            sounds = Some((i, d));
        }
        let m = Movie { calls, writer, pictures, adaptor, sounds, held: vec![], spoken: 0, queue: Default::default(), more: 1., s: *s };
        if message!(writer, c"startWriting"; i8) == 0 {
            return Err(m.error());
        }
        message!(writer, c"startSessionAtSourceTime:", ZERO => Time; ());
        Ok(m)
    }
}
impl Encoder for Movie {
    fn open(file: &Path, s: &Shape) -> Result<Movie, String> {
        let _pool = Pool::new();
        // SAFETY: every message has the types of its header, and what is made is checked; what stays is retained.
        unsafe { Movie::start(file, s) }
    }
    fn frames(&mut self, px: &[u8], at: u64, n: u32) -> Result<(), String> {
        let _pool = Pool::new();
        // SAFETY: as above; the buffer is released after its last use, and the writer keeps its own reference.
        unsafe {
            if n > 0 {
                let b = self.picture(px)?;
                self.queue.push_back((b, at, n));
            }
            self.until(|m| m.queue.is_empty() || m.wants_sound())
        }
    }
    fn sound(&mut self, v: &[i16]) -> Result<(), String> {
        self.held.extend(v);
        Ok(())
    }
    fn finish(mut self) -> Result<(), String> {
        let _pool = Pool::new();
        // SAFETY: as above. It waits until the file is whole.
        unsafe {
            // Without more sound to come, the pictures do not wait for it.
            if let Some((input, _)) = self.sounds {
                self.until(|m| m.held.is_empty())?;
                message!(input, c"markAsFinished"; ());
            }
            self.until(|m| m.queue.is_empty())?;
            message!(self.pictures, c"markAsFinished"; ());
            if message!(self.writer, c"finishWriting"; i8) == 0 { Err(self.error()) } else { Ok(()) }
        }
    }
}

/// The samples of a sound, in one channel.
pub fn samples(file: &Path) -> Result<(u32, Vec<i16>), String> {
    samples_in(file).or_else(|e| converted(file).map_err(|_| e))
}
/// By the converter that every Mac has.
fn converted(file: &Path) -> Result<(u32, Vec<i16>), String> {
    let mut to = file.as_os_str().to_owned();
    to.push(".wav");
    let r = std::process::Command::new("/usr/bin/afconvert").args(["-f", "WAVE", "-d", "LEI16@48000", "-c", "1"]).arg(file).arg(&to).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let b = std::fs::read(&to);
    let _ = std::fs::remove_file(&to);
    r.ok().filter(|s| s.success()).ok_or("it is not converted")?;
    let s = Sound::of_wav(&b.map_err(|e| e.to_string())?).ok_or("no WAV")?;
    Ok((s.hz, s.samples))
}

/// The samples of a sound by the reader of the frames: a film may have its sound where the converter does not look.
fn samples_in(file: &Path) -> Result<(u32, Vec<i16>), String> {
    let _pool = Pool::new();
    // SAFETY: as in `Reel`; what is copied is released, and no more than its size is read.
    unsafe {
        let calls = Frames::load_all().ok_or("no library")?;
        let (asset, track) = opened(file, c"AVMediaTypeAudio").map_err(|_| "no sound")?;
        let d = message!(class(c"NSMutableDictionary"), c"dictionary"; Id);
        const PCM: u32 = u32::from_be_bytes(*b"lpcm");
        for (k, v) in [(c"AVFormatIDKey", PCM), (c"AVSampleRateKey", HZ), (c"AVNumberOfChannelsKey", 1), (c"AVLinearPCMBitDepthKey", 16), (c"AVLinearPCMIsFloatKey", 0), (c"AVLinearPCMIsBigEndianKey", 0), (c"AVLinearPCMIsNonInterleaved", 0)] {
            message!(d, c"setObject:forKey:", number(v) => Id, constant(k).ok_or("no key")? => Id; ());
        }
        let (reader, output) = reading(asset, track, d, None).ok_or(UNKNOWN_SOUND)?;
        let mut v: Vec<i16> = vec![];
        while v.len() < LONGEST {
            let _pool = Pool::new();
            let s = message!(output, c"copyNextSampleBuffer"; Id);
            if s.is_null() {
                break;
            }
            let t = (calls.CMSampleBufferGetPresentationTimeStamp)(s);
            let b = (calls.CMSampleBufferGetDataBuffer)(s);
            let n = if b.is_null() { 0 } else { (calls.CMBlockBufferGetDataLength)(b) };
            if n > 0 && n <= LONGEST * 2 {
                quiet_until(&mut v, seconds(t).unwrap_or(0.).max(0.), HZ, 1);
                let mut px = vec![0u8; n];
                if (calls.CMBlockBufferCopyDataBytes)(b, 0, n, px.as_mut_ptr().cast()) == 0 {
                    v.extend(px.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
                }
            }
            (calls.CFRelease)(s);
        }
        message!(output, c"release"; ());
        message!(reader, c"release"; ());
        if v.is_empty() { Err("nothing to hear".into()) } else { Ok((HZ, v)) }
    }
}

library! {
    struct Frames;
    CVPixelBufferLockBaseAddress: fn(Id, u64) -> i32;
    CVPixelBufferUnlockBaseAddress: fn(Id, u64) -> i32;
    CVPixelBufferGetBaseAddress: fn(Id) -> *const u8;
    CVPixelBufferGetBytesPerRow: fn(Id) -> usize;
    CVPixelBufferGetWidth: fn(Id) -> usize;
    CVPixelBufferGetHeight: fn(Id) -> usize;
    CMSampleBufferGetImageBuffer: fn(Id) -> Id;
    CMSampleBufferGetDataBuffer: fn(Id) -> Id;
    CMSampleBufferGetPresentationTimeStamp: fn(Id) -> Time;
    CMSampleBufferGetDuration: fn(Id) -> Time;
    CMBlockBufferGetDataLength: fn(Id) -> usize;
    CMBlockBufferCopyDataBytes: fn(Id, usize, usize, *mut c_void) -> i32;
    CFRelease: fn(Id) -> ();
}
impl Frames {
    unsafe fn load_all() -> Option<Frames> {
        for lib in [c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation", c"/System/Library/Frameworks/CoreVideo.framework/CoreVideo", c"/System/Library/Frameworks/CoreMedia.framework/CoreMedia"] {
            if libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL).is_null() {
                return None;
            }
        }
        Frames::load()
    }
}
/// `CMTimeRange`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    from: Time,
    long: Time,
}
unsafe fn number(n: u32) -> Id {
    message!(class(c"NSNumber"), c"numberWithUnsignedInt:", n => u32; Id)
}
/// Neither indefinite nor infinite.
fn seconds(t: Time) -> Option<f64> {
    (t.flags & 0x1D == 1 && t.scale > 0).then(|| t.value as f64 / t.scale as f64)
}
fn micros(t: Time) -> u64 {
    seconds(t).map_or(0, |s| (s * 1e6).round().max(0.) as u64)
}
/// The first track of a kind of a file, both with a reference of its own.
unsafe fn opened(file: &Path, kind: &std::ffi::CStr) -> Result<(Id, Id), Why> {
    let url = message!(class(c"NSURL"), c"fileURLWithPath:", ns_string(file.to_str().ok_or(Why::Broken)?) => Id; Id);
    // A film may say that its pictures are in another file, here or in the network: that one is not opened.
    let key = constant(c"AVURLAssetReferenceRestrictionsKey").ok_or(Why::NoLibrary)?;
    let forbidden = message!(class(c"NSNumber"), c"numberWithUnsignedInteger:", FORBID_ALL => usize; Id);
    let options = message!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", forbidden => Id, key => Id; Id);
    if url.is_null() || options.is_null() {
        return Err(Why::Broken);
    }
    let asset = message!(class(c"AVURLAsset"), c"URLAssetWithURL:options:", url => Id, options => Id; Id);
    if asset.is_null() {
        return Err(Why::Broken);
    }
    let tracks = message!(asset, c"tracksWithMediaType:", constant(kind).ok_or(Why::NoLibrary)? => Id; Id);
    let track = if tracks.is_null() { null_mut() } else { message!(tracks, c"firstObject"; Id) };
    if track.is_null() {
        return Err(Why::Broken);
    }
    if message!(track, c"isDecodable"; i8) == 0 {
        return Err(Why::NoDecoder);
    }
    Ok((message!(asset, c"retain"; Id), message!(track, c"retain"; Id)))
}
/// A reader of a track from a moment on, already going, and what gives what it reads.
unsafe fn reading(asset: Id, track: Id, settings: Id, from: Option<Time>) -> Option<(Id, Id)> {
    let mut e: Id = null_mut();
    let reader = message!(message!(class(c"AVAssetReader"), c"alloc"; Id), c"initWithAsset:error:", asset => Id, &mut e => *mut Id; Id);
    if reader.is_null() {
        return None;
    }
    let output = message!(message!(class(c"AVAssetReaderTrackOutput"), c"alloc"; Id), c"initWithTrack:outputSettings:", track => Id, settings => Id; Id);
    let mut going = !output.is_null() && message!(reader, c"canAddOutput:", output => Id; i8) != 0;
    if going {
        message!(output, c"setAlwaysCopiesSampleData:", 0 => i8; ());
        message!(reader, c"addOutput:", output => Id; ());
        if let Some(from) = from {
            // Until its end: `kCMTimePositiveInfinity`.
            let long = Time { value: 0, scale: 0, flags: 1 | 4, epoch: 0 };
            message!(reader, c"setTimeRange:", Range { from, long } => Range; ());
        }
        going = message!(reader, c"startReading"; i8) != 0;
    }
    if !going {
        if !output.is_null() {
            message!(output, c"release"; ());
        }
        message!(reader, c"release"; ());
        return None;
    }
    Some((reader, output))
}

/// The frames of a film.
pub struct Reel {
    calls: Frames,
    asset: Id,
    track: Id,
    /// Going back, and going far, needs another reader.
    now: Option<(Id, Id)>,
    from: Time,
    asked: (u32, u32),
    /// As it is seen.
    own: (u32, u32),
    degrees: u32,
}
impl Reel {
    unsafe fn start(file: &Path, size: (u32, u32)) -> Result<Reel, Why> {
        let calls = Frames::load_all().ok_or(Why::NoLibrary)?;
        let (asset, track) = opened(file, c"AVMediaTypeVideo")?;
        // As a value, for it is too big to be returned.
        let v = message!(track, c"valueForKey:", ns_string("preferredTransform") => Id; Id);
        let mut m = [1f64, 0., 0., 1., 0., 0.];
        if !v.is_null() {
            message!(v, c"getValue:size:", m.as_mut_ptr() => *mut f64, std::mem::size_of_val(&m) => usize; ());
        }
        let z = message!(track, c"naturalSize"; Size);
        let of = |v: f64| if v.is_finite() { v.abs().round().clamp(0., 32768.) as u32 } else { 0 };
        let (w, h) = (of(z.w), of(z.h));
        let degrees = quarter(m);
        let own = if degrees % 180 == 90 { (h, w) } else { (w, h) };
        let mut r = Reel { calls, asset, track, now: None, from: ZERO, asked: size, own, degrees };
        r.again()?;
        Ok(r)
    }
    unsafe fn again(&mut self) -> Result<(), Why> {
        if let Some((reader, output)) = self.now.take() {
            message!(reader, c"cancelReading"; ());
            message!(output, c"release"; ());
            message!(reader, c"release"; ());
        }
        let (w, h) = if self.degrees % 180 == 90 { (self.asked.1, self.asked.0) } else { self.asked };
        let d = message!(class(c"NSMutableDictionary"), c"dictionary"; Id);
        for (k, v) in [(c"kCVPixelBufferPixelFormatTypeKey", BGRA), (c"kCVPixelBufferWidthKey", w), (c"kCVPixelBufferHeightKey", h)] {
            message!(d, c"setObject:forKey:", number(v) => Id, constant(k).ok_or(Why::NoLibrary)? => Id; ());
        }
        self.now = Some(reading(self.asset, self.track, d, Some(self.from)).ok_or(Why::NoDecoder)?);
        Ok(())
    }
    unsafe fn picture(&self, b: Id, out: &mut Vec<u8>) -> Option<(u32, u32)> {
        const READ_ONLY: u64 = 1;
        let c = &self.calls;
        if b.is_null() || (c.CVPixelBufferLockBaseAddress)(b, READ_ONLY) != 0 {
            return None;
        }
        let (w, h, row, p) = ((c.CVPixelBufferGetWidth)(b), (c.CVPixelBufferGetHeight)(b), (c.CVPixelBufferGetBytesPerRow)(b), (c.CVPixelBufferGetBaseAddress)(b));
        let n = row.checked_mul(h).filter(|n| !p.is_null() && *n <= isize::MAX as usize);
        let r = n.and_then(|n| upright(std::slice::from_raw_parts(p, n), (w, h, row), false, self.degrees, out));
        (c.CVPixelBufferUnlockBaseAddress)(b, READ_ONLY);
        r
    }
}
/// How much a film has to be turned clockwise. What is neither a quarter nor two is left as it is.
fn quarter(m: [f64; 6]) -> u32 {
    match [m[0], m[1], m[2], m[3]].map(|v| if v.abs() < 0.5 { 0 } else { v.signum() as i32 }) {
        [0, 1, -1, 0] => 90,
        [-1, 0, 0, -1] => 180,
        [0, -1, 1, 0] => 270,
        _ => 0,
    }
}
impl Pictures for Reel {
    fn open(file: &Path, size: (u32, u32)) -> Result<Reel, Why> {
        let _pool = Pool::new();
        // SAFETY: every message has the types of its header, and what is made is checked; what stays is retained.
        unsafe { Reel::start(file, size) }
    }
    fn length(&mut self) -> u64 {
        // SAFETY: as above, as in all the ones below.
        micros(unsafe { large::<Time>(self.asset, c"duration") }) / 1000
    }
    fn own(&mut self) -> (u32, u32) {
        self.own
    }
    fn size(&mut self, w: u32, h: u32) {
        // A jump goes after it, with the reader that uses it.
        self.asked = (w, h);
    }
    fn seek(&mut self, us: u64) -> Result<(), Why> {
        let _pool = Pool::new();
        let film = self.length().saturating_mul(1000);
        // Beyond its end there is no reader: its last moment, where whoever asks finds that it is over.
        let us = if film > 0 { us.min(film.saturating_sub(1)) } else { us };
        self.from = Time { value: us.min(i64::MAX as u64) as i64, scale: 1_000_000, flags: 1, epoch: 0 };
        unsafe { self.again() }
    }
    fn next(&mut self, out: &mut Vec<u8>) -> Result<Option<Shot>, Why> {
        const FAILED: isize = 3;
        let _pool = Pool::new();
        let Some((reader, output)) = self.now else { return Err(Why::Broken) };
        unsafe {
            loop {
                let s = message!(output, c"copyNextSampleBuffer"; Id);
                if s.is_null() {
                    return if message!(reader, c"status"; isize) == FAILED { Err(Why::Broken) } else { Ok(None) };
                }
                let b = (self.calls.CMSampleBufferGetImageBuffer)(s);
                let (at, long) = ((self.calls.CMSampleBufferGetPresentationTimeStamp)(s), (self.calls.CMSampleBufferGetDuration)(s));
                // Some have only a mark, and no picture.
                let r = if b.is_null() { None } else { Some(self.picture(b, out).ok_or(Why::Broken)) };
                (self.calls.CFRelease)(s);
                if let Some(r) = r {
                    return r.map(|(w, h)| Some(Shot { at: micros(at), long: micros(long), w, h }));
                }
            }
        }
    }
}
#[cfg(test)]
#[test]
fn a_transform_is_quarters() {
    let of = |a: f64| quarter([a.to_radians().cos(), a.to_radians().sin(), -a.to_radians().sin(), a.to_radians().cos(), 9., 9.]);
    assert_eq!([0., 90., 180., 270.].map(of), [0, 90, 180, 270]);
    assert_eq!(quarter([f64::NAN; 6]), 0);
}
