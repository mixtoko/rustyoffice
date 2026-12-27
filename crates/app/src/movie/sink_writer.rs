//! Writes a video with Media Foundation: a sink writer that takes frames and samples and has them encoded.
//! It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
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
        const ALL: u32 = 0xFFFF_FFFE;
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
        good(call!(reader.0, 7, SOUND => u32, null_mut() => *mut u32, pcm.0 => Object; i32), "no decoder")?;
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
            let (mut flags, mut p) = (0, null_mut());
            let r = call!(reader.0, 9, SOUND => u32, 0 => u32, null_mut() => *mut u32, &mut flags => *mut u32, null_mut() => *mut i64, &mut p => *mut Object; i32);
            let sample = Own::new(r, p);
            if let Some(s) = &sample {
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

/// The frames of a film.
pub struct Reel;
impl super::reel::Pictures for Reel {
    fn open(_: &Path, _: (u32, u32)) -> Result<Reel, super::reel::Why> {
        Err(super::reel::Why::NoLibrary)
    }
    fn length(&mut self) -> u64 {
        0
    }
    fn own(&mut self) -> (u32, u32) {
        (0, 0)
    }
    fn size(&mut self, _: u32, _: u32) {}
    fn seek(&mut self, _: u64) -> Result<(), super::reel::Why> {
        Ok(())
    }
    fn next(&mut self, _: &mut Vec<u8>) -> Result<Option<super::reel::Shot>, super::reel::Why> {
        Ok(None)
    }
}
