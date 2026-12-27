//! Writes a video with Media Foundation: a sink writer that takes frames and samples and has them encoded.
//! It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use super::reel::{upright, Pictures, Shot, Why};
use super::*;
#[cfg(not(windows))]
use crate::player::media_foundation as base;
#[cfg(windows)]
use crate::player::system as base;
use base::{call, function, wide, CoInitializeEx, Guid, Object, Own};
use std::ffi::CStr;
use std::ptr::null_mut;

/// The kinds of `MFMediaType_…`, `MFVideoFormat_…` and `MFAudioFormat_…`.
const fn kind(n: u32) -> Guid {
    Guid(n, 0, 0x10, [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71])
}
const VIDEO: Guid = kind(0x73646976);
const AUDIO: Guid = kind(0x73647561);
const H264: Guid = kind(0x34363248);
const RGB32: Guid = kind(0x16);
const AAC: Guid = kind(0x1610);
const PCM: Guid = kind(1);
/// Attributes of a type: `MF_MT_…`.
const MAJOR: Guid = Guid(0x48eba18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]);
const SUBTYPE: Guid = Guid(0xf7e34c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]);
const BITRATE: Guid = Guid(0x20332624, 0xfb0d, 0x4d9e, [0xbd, 0x0d, 0xcb, 0xf6, 0x78, 0x6c, 0x10, 0x2e]);
const INTERLACE: Guid = Guid(0xe2724bb8, 0xe676, 0x4806, [0xb4, 0xb2, 0xa8, 0xd6, 0xef, 0xb4, 0x4c, 0xcd]);
const FRAME_SIZE: Guid = Guid(0x1652c33d, 0xd6b2, 0x4012, [0xb8, 0x34, 0x72, 0x03, 0x08, 0x49, 0xa3, 0x7d]);
const FRAME_RATE: Guid = Guid(0xc459a2e8, 0x3d2c, 0x4e44, [0xb1, 0x32, 0xfe, 0xe5, 0x15, 0x6c, 0x7b, 0xb0]);
const PIXEL_ASPECT: Guid = Guid(0xc6376a1e, 0x8d0a, 0x4027, [0xbe, 0x45, 0x6d, 0x9a, 0x0a, 0xd3, 0x9b, 0xb6]);
const STRIDE: Guid = Guid(0x644b4e48, 0x1e02, 0x4516, [0xb0, 0xeb, 0xc0, 0x1c, 0xa9, 0xd4, 0x9a, 0xc6]);
const CHANNELS: Guid = Guid(0x37e48bf5, 0x645e, 0x4c5b, [0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69, 0x6a]);
const SAMPLES: Guid = Guid(0x5faeeae7, 0x0290, 0x4c31, [0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d, 0xba]);
const BITS: Guid = Guid(0xf2deb57f, 0x40fa, 0x4764, [0xaa, 0x33, 0xed, 0x4f, 0x2d, 0x1f, 0xf6, 0x69]);
const BYTES_A_SECOND: Guid = Guid(0x1aab75c8, 0xcfef, 0x451c, [0xab, 0x95, 0xac, 0x03, 0x4b, 0x8e, 0x17, 0x31]);
const BLOCK: Guid = Guid(0x322de230, 0x9eeb, 0x43bd, [0xab, 0x7a, 0xff, 0x41, 0x22, 0x51, 0x54, 0x1d]);
/// Times are in tenths of a microsecond.
const SECOND: u64 = 10_000_000;

/// What makes an object, with nothing else to say.
type Make = unsafe extern "system" fn(*mut Object) -> i32;
type MakeBuffer = unsafe extern "system" fn(u32, *mut Object) -> i32;
struct Calls {
    kind: Make,
    sample: Make,
    buffer: MakeBuffer,
}
enum Value<'a> {
    Kind(&'a Guid),
    Number(u32),
    /// Two numbers in one: a size, or a ratio.
    Pair(u32, u32),
}
use Value::*;
/// Media Foundation, started.
unsafe fn start() -> Result<Calls, String> {
    const MULTITHREADED: u32 = 0;
    const MF_VERSION: u32 = 0x0002_0070;
    const NO_SOCKET: u32 = 1;
    if CoInitializeEx(null_mut(), MULTITHREADED) < 0 {
        return Err("COM does not start".into());
    }
    let find = |name: &CStr| function("mfplat.dll", name).ok_or("no library");
    let startup: unsafe extern "system" fn(u32, u32) -> i32 = std::mem::transmute(find(c"MFStartup")?);
    let calls = Calls {
        kind: std::mem::transmute::<*const std::ffi::c_void, Make>(find(c"MFCreateMediaType")?),
        sample: std::mem::transmute::<*const std::ffi::c_void, Make>(find(c"MFCreateSample")?),
        buffer: std::mem::transmute::<*const std::ffi::c_void, MakeBuffer>(find(c"MFCreateMemoryBuffer")?),
    };
    if startup(MF_VERSION, NO_SOCKET) < 0 { Err("no library".into()) } else { Ok(calls) }
}
fn good(r: i32, what: &str) -> Result<(), String> {
    if r < 0 { Err(format!("{what}: {r:#x}")) } else { Ok(()) }
}
impl Calls {
    unsafe fn new_kind(&self, v: &[(&Guid, Value)]) -> Result<Own, String> {
        let mut p = null_mut();
        let t = Own::new((self.kind)(&mut p), p).ok_or("no type")?;
        for (k, x) in v {
            let r = match x {
                Kind(g) => call!(t.0, 24, *k => *const Guid, *g => *const Guid; i32),
                Number(n) => call!(t.0, 21, *k => *const Guid, *n => u32; i32),
                Pair(a, b) => call!(t.0, 22, *k => *const Guid, (*a as u64) << 32 | *b as u64 => u64; i32),
            };
            good(r, "a type")?;
        }
        Ok(t)
    }
}

pub struct Movie {
    calls: Calls,
    writer: Own,
    pictures: u32,
    sounds: u32,
    spoken: u64,
    rate: u64,
}
impl Movie {
    /// A stream of what goes out, fed with what goes in.
    unsafe fn stream(writer: &Own, out: &Own, input: &Own) -> Result<u32, String> {
        let mut n = 0;
        good(call!(writer.0, 3, out.0 => Object, &mut n => *mut u32; i32), "no encoder")?;
        good(call!(writer.0, 4, n => u32, input.0 => Object, null_mut() => Object; i32), "the encoder does not take it")?;
        Ok(n)
    }
    unsafe fn buffer(&self, b: &[u8]) -> Result<Own, String> {
        let mut p = null_mut();
        let to = Own::new((self.calls.buffer)(b.len() as u32, &mut p), p).ok_or("no memory")?;
        let mut data: *mut u8 = null_mut();
        good(call!(to.0, 3, &mut data => *mut *mut u8, null_mut() => *mut u32, null_mut() => *mut u32; i32), "a buffer")?;
        std::ptr::copy_nonoverlapping(b.as_ptr(), data, b.len());
        call!(to.0, 4; i32);
        good(call!(to.0, 6, b.len() as u32 => u32; i32), "a buffer")?;
        Ok(to)
    }
    unsafe fn write(&self, stream: u32, b: &Own, at: u64, long: u64) -> Result<(), String> {
        let mut p = null_mut();
        let s = Own::new((self.calls.sample)(&mut p), p).ok_or("no sample")?;
        good(call!(s.0, 42, b.0 => Object; i32), "a sample")?;
        good(call!(s.0, 36, at as i64 => i64; i32), "a sample")?;
        good(call!(s.0, 38, long as i64 => i64; i32), "a sample")?;
        good(call!(self.writer.0, 6, stream => u32, s.0 => Object; i32), "it does not write")
    }
    unsafe fn start(file: &Path, s: &Shape) -> Result<Movie, String> {
        let calls = start()?;
        let create: unsafe extern "system" fn(*const u16, Object, Object, *mut Object) -> i32 = std::mem::transmute(function("mfreadwrite.dll", c"MFCreateSinkWriterFromURL").ok_or("no library")?);
        // What kind of file it is comes from its extension.
        let name = wide(file.as_os_str());
        let mut p = null_mut();
        let made = create(name.as_ptr(), null_mut(), null_mut(), &mut p);
        let writer = Own::new(made, p).ok_or_else(|| format!("the file cannot be written: {made:#x}"))?;
        const PROGRESSIVE: u32 = 2;
        let (size, rate, square) = (|| Pair(s.w, s.h), || Pair(s.rate, 1), || Pair(1, 1));
        let out = calls.new_kind(&[(&MAJOR, Kind(&VIDEO)), (&SUBTYPE, Kind(&H264)), (&BITRATE, Number(s.bits())), (&INTERLACE, Number(PROGRESSIVE)), (&FRAME_SIZE, size()), (&FRAME_RATE, rate()), (&PIXEL_ASPECT, square())])?;
        // Its lines go from the top, which for RGB has to be said.
        let input = calls.new_kind(&[(&MAJOR, Kind(&VIDEO)), (&SUBTYPE, Kind(&RGB32)), (&STRIDE, Number(s.w * 4)), (&INTERLACE, Number(PROGRESSIVE)), (&FRAME_SIZE, size()), (&FRAME_RATE, rate()), (&PIXEL_ASPECT, square())])?;
        let pictures = Movie::stream(&writer, &out, &input)?;
        let mut sounds = 0;
        if s.sound {
            // One of the four amounts that its encoder takes.
            const AAC_BYTES: u32 = 16_000;
            let same = |sub: &'static Guid, bytes: u32| [(&MAJOR, Kind(&AUDIO)), (&SUBTYPE, Kind(sub)), (&BITS, Number(16)), (&SAMPLES, Number(HZ)), (&CHANNELS, Number(1)), (&BYTES_A_SECOND, Number(bytes))];
            let out = calls.new_kind(&same(&AAC, AAC_BYTES))?;
            let mut pcm: Vec<(&Guid, Value)> = same(&PCM, HZ * 2).into();
            pcm.push((&BLOCK, Number(2)));
            sounds = Movie::stream(&writer, &out, &calls.new_kind(&pcm)?)?;
        }
        good(call!(writer.0, 5; i32), "it does not begin")?;
        Ok(Movie { calls, writer, pictures, sounds, spoken: 0, rate: s.rate as u64 })
    }
}
impl Encoder for Movie {
    fn open(file: &Path, s: &Shape) -> Result<Movie, String> {
        // SAFETY: this is the only code of the process that uses COM; every object is checked before it is
        // used, and each method is called by its place and with its types in the headers.
        unsafe { Movie::start(file, s) }
    }
    fn frames(&mut self, px: &[u8], at: u64, n: u32) -> Result<(), String> {
        // SAFETY: as above.
        unsafe {
            for t in at..at + n as u64 {
                let when = |t: u64| t * SECOND / self.rate;
                // Each one with its own: an encoder may keep it for a while.
                self.write(self.pictures, &self.buffer(px)?, when(t), when(t + 1) - when(t))?;
            }
        }
        Ok(())
    }
    fn sound(&mut self, v: &[i16]) -> Result<(), String> {
        if v.is_empty() {
            return Ok(());
        }
        let b: Vec<u8> = v.iter().flat_map(|s| s.to_le_bytes()).collect();
        let when = |n: u64| n * SECOND / HZ as u64;
        let (from, to) = (when(self.spoken), when(self.spoken + v.len() as u64));
        self.spoken += v.len() as u64;
        // SAFETY: as above.
        unsafe { self.write(self.sounds, &self.buffer(&b)?, from, to - from) }
    }
    fn finish(self) -> Result<(), String> {
        // SAFETY: as above.
        good(unsafe { call!(self.writer.0, 11; i32) }, "it does not end")
    }
}

/// The samples of a sound, in one channel.
pub fn samples(file: &Path) -> Result<(u32, Vec<i16>), String> {
    // SAFETY: as in `open`.
    unsafe {
        const SOUND: u32 = 0xFFFF_FFFD;
        const ERROR_OR_END: u32 = 1 | 2;
        let calls = start()?;
        let create: unsafe extern "system" fn(*const u16, Object, *mut Object) -> i32 = std::mem::transmute(function("mfreadwrite.dll", c"MFCreateSourceReaderFromURL").ok_or("no library")?);
        let name = wide(file.as_os_str());
        let mut p = null_mut();
        let reader = Own::new(create(name.as_ptr(), null_mut(), &mut p), p).ok_or("it is not read")?;
        call!(reader.0, 4, ALL => u32, 0 => i32; i32);
        good(call!(reader.0, 4, SOUND => u32, 1 => i32; i32), "no sound")?;
        let pcm = calls.new_kind(&[(&MAJOR, Kind(&AUDIO)), (&SUBTYPE, Kind(&PCM)), (&BITS, Number(16))])?;
        good(call!(reader.0, 7, SOUND => u32, null_mut() => *mut u32, pcm.0 => Object; i32), UNKNOWN_SOUND)?;
        let mut p = null_mut();
        let form = Own::new(call!(reader.0, 6, SOUND => u32, &mut p => *mut Object; i32), p).ok_or("no type")?;
        let number = |k: &Guid| {
            let mut n = 0;
            good(call!(form.0, 7, k => *const Guid, &mut n => *mut u32; i32), "a type").map(|_| n)
        };
        let (hz, channels) = (number(&SAMPLES)?, number(&CHANNELS)? as usize);
        if !(1..=8).contains(&channels) || number(&BITS)? != 16 {
            return Err("samples of another kind".into());
        }
        let mut all = vec![];
        while all.len() < LONGEST * channels {
            let (mut flags, mut at, mut p) = (0, 0i64, null_mut());
            let r = call!(reader.0, 9, SOUND => u32, 0 => u32, null_mut() => *mut u32, &mut flags => *mut u32, &mut at => *mut i64, &mut p => *mut Object; i32);
            let sample = Own::new(r, p);
            if let Some(s) = &sample {
                quiet_until(&mut all, at.max(0) as f64 / SECOND as f64, hz, channels);
                let mut p = null_mut();
                let b = Own::new(call!(s.0, 41, &mut p => *mut Object; i32), p).ok_or("no samples")?;
                let (mut data, mut n): (*mut u8, u32) = (null_mut(), 0);
                good(call!(b.0, 3, &mut data => *mut *mut u8, null_mut() => *mut u32, &mut n => *mut u32; i32), "no samples")?;
                all.extend(std::slice::from_raw_parts(data, n as usize).as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
                call!(b.0, 4; i32);
            }
            if r < 0 || flags & ERROR_OR_END != 0 {
                break;
            }
        }
        if all.is_empty() { Err("nothing to hear".into()) } else { Ok((hz, mixed(all.into_iter(), channels))) }
    }
}

/// `PROPVARIANT`, with a number of 64 bits or nothing that has to be let go.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Variant {
    kind: u16,
    reserved: [u16; 3],
    value: i64,
    rest: usize,
}
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;
/// `MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING`: colours and size are converted by the reader.
const PROCESSING: Guid = Guid(0x0f81da2c, 0xb537, 0x4672, [0xa8, 0xb2, 0xa6, 0x81, 0xb1, 0x73, 0x07, 0xa3]);
/// `MF_PD_DURATION` and `MF_MT_VIDEO_ROTATION`.
const DURATION: Guid = Guid(0x6c990d33, 0xbb8e, 0x477a, [0x85, 0x98, 0x0d, 0x5d, 0x96, 0xfc, 0xd8, 0x8a]);
const ROTATION: Guid = Guid(0xc380465d, 0x2271, 0x428c, [0x9b, 0x83, 0xec, 0xea, 0x3b, 0x4a, 0x85, 0xc1]);
/// Streams of a reader: all of them, the first one with pictures, and what is of the whole file.
const ALL: u32 = 0xFFFF_FFFE;
const FILM: u32 = 0xFFFF_FFFC;
const WHOLE: u32 = 0xFFFF_FFFF;

/// The size that covers another one without going beyond that of the film, with its proportions: in any others the
/// reader leaves black bands.
fn in_proportion(own: (u32, u32), size: (u32, u32)) -> (u32, u32) {
    let k = (size.0 as f64 / own.0.max(1) as f64).max(size.1 as f64 / own.1.max(1) as f64).min(1.);
    let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
    (side(own.0), side(own.1))
}
#[test]
fn a_size_keeps_the_proportions() {
    assert_eq!(in_proportion((1920, 1080), (960, 540)), (960, 540));
    assert_eq!(in_proportion((1080, 1920), (540, 540)), (540, 960));
    assert_eq!(in_proportion((128, 72), (1280, 720)), (128, 72));
    assert_eq!(in_proportion((1, 1 << 15), (1920, 1080)), (1, 1 << 15));
    assert_eq!(in_proportion((0, 0), (0, 9)), (1, 1));
}

/// The frames of a film.
pub struct Reel {
    calls: Calls,
    reader: Own,
    /// As it is seen.
    own: (u32, u32),
    flip: bool,
}
impl Reel {
    unsafe fn start(file: &Path, size: (u32, u32)) -> Result<Reel, Why> {
        let calls = start().map_err(|_| Why::NoLibrary)?;
        let attributes = function("mfplat.dll", c"MFCreateAttributes").ok_or(Why::NoLibrary)?;
        let attributes: unsafe extern "system" fn(*mut Object, u32) -> i32 = std::mem::transmute(attributes);
        let create = function("mfreadwrite.dll", c"MFCreateSourceReaderFromURL").ok_or(Why::NoLibrary)?;
        let create: unsafe extern "system" fn(*const u16, Object, *mut Object) -> i32 = std::mem::transmute(create);
        let mut p = null_mut();
        let how = Own::new(attributes(&mut p, 1), p).ok_or(Why::NoLibrary)?;
        call!(how.0, 21, &PROCESSING => *const Guid, 1 => u32; i32);
        const UNSUPPORTED: i32 = 0xC00D_36C4_u32 as i32;
        let mut p = null_mut();
        let made = create(wide(file.as_os_str()).as_ptr(), how.0, &mut p);
        let reader = Own::new(made, p).ok_or(if made == UNSUPPORTED { Why::NoDecoder } else { Why::Broken })?;
        call!(reader.0, 4, ALL => u32, 0 => i32; i32);
        good(call!(reader.0, 4, FILM => u32, 1 => i32; i32), "").map_err(|_| Why::Broken)?;
        let mut p = null_mut();
        let native = Own::new(call!(reader.0, 5, FILM => u32, 0 => u32, &mut p => *mut Object; i32), p).ok_or(Why::Broken)?;
        let pair = |k: &Guid| {
            let mut n = 0u64;
            (call!(native.0, 8, k => *const Guid, &mut n => *mut u64; i32) >= 0).then_some(((n >> 32) as u32, n as u32))
        };
        let (w, h) = pair(&FRAME_SIZE).ok_or(Why::Broken)?;
        // A side is cut to what no film has, so that nothing overflows.
        let (w, h) = (w.min(1 << 15), h.min(1 << 15));
        let w = pair(&PIXEL_ASPECT).filter(|a| a.0 > 0 && a.1 > 0).map_or(w, |a| (w as u64 * a.0 as u64 / a.1 as u64).clamp(1, 1 << 15) as u32);
        let mut degrees = 0u32;
        call!(native.0, 7, &ROTATION => *const Guid, &mut degrees => *mut u32; i32);
        let own = if degrees % 180 == 90 { (h, w) } else { (w, h) };
        let mut r = Reel { calls, reader, own, flip: false };
        // Of its own size if the other one is not taken.
        if !r.shape(size) && !r.shape(own) {
            return Err(Why::NoDecoder);
        }
        Ok(r)
    }
    /// The size of what comes, which the reader has already turned as it is seen. Whether it is taken.
    unsafe fn shape(&mut self, size: (u32, u32)) -> bool {
        let (w, h) = in_proportion(self.own, size);
        let v = [(&MAJOR, Kind(&VIDEO)), (&SUBTYPE, Kind(&RGB32)), (&FRAME_SIZE, Pair(w, h)), (&PIXEL_ASPECT, Pair(1, 1)), (&STRIDE, Number(w * 4))];
        let Ok(t) = self.calls.new_kind(&v) else { return false };
        if call!(self.reader.0, 7, FILM => u32, null_mut() => *mut u32, t.0 => Object; i32) < 0 {
            return false;
        }
        self.flip = self.now().is_some_and(|n| n.2 < 0);
        true
    }
    /// The size of what comes now, and its line: negative if they begin with the last one.
    unsafe fn now(&self) -> Option<(usize, usize, i32)> {
        let mut p = null_mut();
        let t = Own::new(call!(self.reader.0, 6, FILM => u32, &mut p => *mut Object; i32), p)?;
        let mut n = 0u64;
        if call!(t.0, 8, &FRAME_SIZE => *const Guid, &mut n => *mut u64; i32) < 0 {
            return None;
        }
        let mut line = 0u32;
        call!(t.0, 7, &STRIDE => *const Guid, &mut line => *mut u32; i32);
        Some(((n >> 32) as usize, n as u32 as usize, line as i32))
    }
    unsafe fn picture(&self, s: &Own, out: &mut Vec<u8>) -> Option<(u32, u32)> {
        let (w, h, _) = self.now()?;
        let mut p = null_mut();
        let b = Own::new(call!(s.0, 41, &mut p => *mut Object; i32), p)?;
        let (mut data, mut n): (*mut u8, u32) = (null_mut(), 0);
        if call!(b.0, 3, &mut data => *mut *mut u8, null_mut() => *mut u32, &mut n => *mut u32; i32) < 0 {
            return None;
        }
        // Its lines go one after the other, with whatever each one has to spare.
        let n = n as usize;
        let size = if data.is_null() || h == 0 { None } else { upright(std::slice::from_raw_parts(data, n), (w, h, n / h), self.flip, 0, out) };
        call!(b.0, 4; i32);
        size
    }
}
impl Pictures for Reel {
    fn open(file: &Path, size: (u32, u32)) -> Result<Reel, Why> {
        // SAFETY: as in `open` of the writer.
        unsafe { Reel::start(file, size) }
    }
    fn length(&mut self) -> u64 {
        let mut v = Variant::default();
        // SAFETY: as above; a number has nothing to let go.
        let r = unsafe { call!(self.reader.0, 12, WHOLE => u32, &DURATION => *const Guid, &mut v => *mut Variant; i32) };
        if r >= 0 && v.kind == VT_UI8 { v.value.max(0) as u64 / 10_000 } else { 0 }
    }
    fn own(&mut self) -> (u32, u32) {
        self.own
    }
    fn size(&mut self, w: u32, h: u32) {
        // SAFETY: as above. If it is not taken, the frames go on as they were.
        unsafe { self.shape((w, h)) };
    }
    fn seek(&mut self, us: u64) -> Result<(), Why> {
        // To the last frame that is whole before that one: those in between are read and not seen.
        let to = Variant { kind: VT_I8, value: us.saturating_mul(10).min(i64::MAX as u64) as i64, ..Default::default() };
        // SAFETY: as above.
        let r = unsafe { call!(self.reader.0, 8, &Guid(0, 0, 0, [0; 8]) => *const Guid, &to => *const Variant; i32) };
        // Beyond its end there is nothing: the next frame says so.
        if r < 0 && us < self.length().saturating_mul(1000) { Err(Why::Broken) } else { Ok(()) }
    }
    fn next(&mut self, out: &mut Vec<u8>) -> Result<Option<Shot>, Why> {
        // SAFETY: as above.
        unsafe {
            loop {
                let (mut flags, mut at, mut p) = (0u32, 0i64, null_mut());
                let r = call!(self.reader.0, 9, FILM => u32, 0 => u32, null_mut() => *mut u32, &mut flags => *mut u32, &mut at => *mut i64, &mut p => *mut Object; i32);
                let sample = Own::new(r, p);
                if r < 0 || flags & 1 != 0 {
                    return Err(Why::Broken);
                }
                if let Some(s) = sample {
                    let mut long = 0i64;
                    call!(s.0, 37, &mut long => *mut i64; i32);
                    let (w, h) = self.picture(&s, out).ok_or(Why::Broken)?;
                    return Ok(Some(Shot { at: at.max(0) as u64 / 10, long: long.max(0) as u64 / 10, w, h }));
                }
                if flags & 2 != 0 {
                    return Ok(None);
                }
            }
        }
    }
}
