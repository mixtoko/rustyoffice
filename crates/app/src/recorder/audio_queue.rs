//! The microphone on macOS: an audio queue, of AudioToolbox, which is loaded when somebody records.
//! The system asks for permission the first time; until it is given all that comes is silence, that
//! does not count. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::*;
use crate::platform::objc::{class, message, ns_string, Id};
use std::ffi::{c_void, CStr};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};

type Ptr = *mut c_void;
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
/// The beginning of an `AudioQueueBuffer`.
#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *const u8,
    size: u32,
}
type Callback = unsafe extern "C" fn(*mut Sender<Vec<i16>>, Ptr, *mut Buffer, *const c_void, u32, *const c_void);
struct Calls {
    new: unsafe extern "C" fn(*const Format, Callback, *mut Sender<Vec<i16>>, Ptr, Ptr, u32, *mut Ptr) -> i32,
    allocate: unsafe extern "C" fn(Ptr, u32, *mut *mut Buffer) -> i32,
    enqueue: Enqueue,
    start: unsafe extern "C" fn(Ptr, *const c_void) -> i32,
    dispose: unsafe extern "C" fn(Ptr, u8) -> i32,
}
type Enqueue = unsafe extern "C" fn(Ptr, *mut Buffer, u32, *const c_void) -> i32;
fn function(name: &CStr) -> Option<Ptr> {
    // SAFETY: a name that ends in NUL.
    Some(unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) }).filter(|p| !p.is_null())
}
impl Calls {
    fn load() -> Option<Calls> {
        // SAFETY: the libraries of the system stay loaded, and each function has the signature of its header.
        unsafe {
            for lib in [c"/System/Library/Frameworks/AudioToolbox.framework/AudioToolbox", c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation"] {
                if libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL).is_null() {
                    return None;
                }
            }
            Some(Calls {
                new: std::mem::transmute::<Ptr, unsafe extern "C" fn(*const Format, Callback, *mut Sender<Vec<i16>>, Ptr, Ptr, u32, *mut Ptr) -> i32>(function(c"AudioQueueNewInput")?),
                allocate: std::mem::transmute::<Ptr, unsafe extern "C" fn(Ptr, u32, *mut *mut Buffer) -> i32>(function(c"AudioQueueAllocateBuffer")?),
                enqueue: std::mem::transmute::<Ptr, Enqueue>(function(c"AudioQueueEnqueueBuffer")?),
                start: std::mem::transmute::<Ptr, unsafe extern "C" fn(Ptr, *const c_void) -> i32>(function(c"AudioQueueStart")?),
                dispose: std::mem::transmute::<Ptr, unsafe extern "C" fn(Ptr, u8) -> i32>(function(c"AudioQueueDispose")?),
            })
        }
    }
}
/// What the queue calls, from its own thread, with each buffer that is full.
unsafe extern "C" fn full(to: *mut Sender<Vec<i16>>, queue: Ptr, b: *mut Buffer, _: *const c_void, _: u32, _: *const c_void) {
    let n = (*b).size.min((*b).capacity) as usize / 2;
    if !(*b).data.is_null() {
        let _ = (*to).send(std::slice::from_raw_parts((*b).data.cast::<i16>(), n).to_vec());
    }
    if let Some(f) = function(c"AudioQueueEnqueueBuffer") {
        std::mem::transmute::<Ptr, Enqueue>(f)(queue, b, 0, null());
    }
}
/// `AVAuthorizationStatus`: 0 is that it has not been answered, 1 and 2 that no, and 3 that yes.
fn allowed() -> isize {
    // SAFETY: the class is checked, and its message has the types of its header. The pool is of this thread.
    unsafe {
        let device = class(c"AVCaptureDevice");
        if device.is_null() {
            return 3;
        }
        let pool = message!(message!(class(c"NSAutoreleasePool"), c"alloc"; Id), c"init"; Id);
        let r = message!(device, c"authorizationStatusForMediaType:", ns_string("soun") => Id; isize);
        message!(pool, c"drain"; ());
        r
    }
}
struct Input {
    calls: Calls,
    queue: Ptr,
    sound: Receiver<Vec<i16>>,
    allowed: bool,
    since: std::time::Instant,
}
pub(super) fn open(_: &AtomicBool) -> Result<Box<dyn Source>, &'static str> {
    const SIGNED_AND_PACKED: u32 = 4 | 8;
    let calls = Calls::load().ok_or(NO_MICROPHONE)?;
    if matches!(allowed(), 1 | 2) {
        return Err(NOT_ALLOWED);
    }
    let format = Format { rate: RATE as f64, kind: u32::from_be_bytes(*b"lpcm"), flags: SIGNED_AND_PACKED, bytes_a_packet: 2, frames_a_packet: 1, bytes_a_frame: 2, channels: 1, bits: 16, reserved: 0 };
    let (tx, sound) = channel();
    let mut queue = null_mut();
    // SAFETY: the format is alive during the call and there is room for the answer. The sender is
    // never freed: a last call may still be on its way when the queue goes.
    if unsafe { (calls.new)(&format, full, Box::into_raw(Box::new(tx)), null_mut(), null_mut(), 0, &mut queue) } != 0 || queue.is_null() {
        return Err(NO_MICROPHONE);
    }
    // From here on it is closed whatever happens.
    let input = Input { calls, queue, sound, allowed: false, since: std::time::Instant::now() };
    for _ in 0..4 {
        let mut b = null_mut();
        // SAFETY: the queue is alive, and its buffers go with it. A twentieth of a second each.
        unsafe {
            if (input.calls.allocate)(queue, RATE / 10, &mut b) != 0 || (input.calls.enqueue)(queue, b, 0, null()) != 0 {
                return Err(LOST);
            }
        }
    }
    // SAFETY: as above.
    if unsafe { (input.calls.start)(queue, null()) } != 0 {
        return Err(NO_MICROPHONE);
    }
    Ok(Box::new(input))
}
impl Source for Input {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
        let new = match self.sound.recv_timeout(WAIT) {
            Ok(s) => s,
            // One that has been unplugged gives nothing more.
            Err(RecvTimeoutError::Timeout) if !self.allowed || self.since.elapsed() < FIRST => vec![],
            Err(_) => return Err(LOST),
        };
        if !self.allowed {
            match allowed() {
                0 => return Ok(()),
                1 | 2 => return Err(NOT_ALLOWED),
                _ => (self.allowed, self.since) = (true, std::time::Instant::now()),
            }
        }
        if !new.is_empty() {
            self.since = std::time::Instant::now();
        }
        out.extend(new);
        Ok(())
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: the queue is alive, and nothing uses it after this. At once, without what is on its way.
        unsafe { (self.calls.dispose)(self.queue, 1) };
    }
}
