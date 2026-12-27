//! Writes a video with AVFoundation: an `AVAssetWriter` with an input for the frames and another one for the
//! sound. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::*;
#[cfg(not(target_os = "macos"))]
use crate::player::av_foundation as base;
#[cfg(target_os = "macos")]
use crate::player::system as base;
use crate::platform::objc::{class, message, ns_string, rust_string, Id};
use base::{constant, library, Pool, Time, BGRA, ZERO};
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
    s: Shape,
}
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
    /// Until an input wants more, giving the other one what it waits for.
    unsafe fn wait(&mut self, input: Id) -> Result<(), String> {
        const WRITING: isize = 1;
        loop {
            self.speak()?;
            if message!(self.writer, c"status"; isize) != WRITING {
                return Err(self.error());
            }
            if Movie::ready(input) {
                return Ok(());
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
        let m = Movie { calls, writer, pictures, adaptor, sounds, held: vec![], spoken: 0, s: *s };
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
        // SAFETY: as above; the buffer is released after its last use here, and the writer keeps its own reference.
        unsafe {
            let b = self.picture(px)?;
            let mut r = Ok(());
            for t in at..at + n as u64 {
                r = self.wait(self.pictures);
                let when = Time { value: t as i64, scale: self.s.rate as i32, flags: 1, epoch: 0 };
                if r.is_ok() && message!(self.adaptor, c"appendPixelBuffer:withPresentationTime:", b => Id, when => Time; i8) == 0 {
                    r = Err(self.error());
                }
                if r.is_err() {
                    break;
                }
            }
            (self.calls.CFRelease)(b);
            r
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
            message!(self.pictures, c"markAsFinished"; ());
            if let Some((input, _)) = self.sounds {
                self.wait(input)?;
                self.speak()?;
                message!(input, c"markAsFinished"; ());
            }
            if message!(self.writer, c"finishWriting"; i8) == 0 { Err(self.error()) } else { Ok(()) }
        }
    }
}

/// The samples of a sound, in one channel, by the converter that every Mac has.
pub fn samples(file: &Path) -> Result<(u32, Vec<i16>), String> {
    let mut to = file.as_os_str().to_owned();
    to.push(".wav");
    let r = std::process::Command::new("/usr/bin/afconvert").args(["-f", "WAVE", "-d", "LEI16@48000", "-c", "1"]).arg(file).arg(&to).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let b = std::fs::read(&to);
    let _ = std::fs::remove_file(&to);
    r.ok().filter(|s| s.success()).ok_or("it is not converted")?;
    let s = Sound::of_wav(&b.map_err(|e| e.to_string())?).ok_or("no WAV")?;
    Ok((s.hz, s.samples))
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
