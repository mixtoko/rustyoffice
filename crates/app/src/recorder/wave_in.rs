//! The microphone on Windows: `waveIn`, of winmm.dll, which is loaded when somebody records. It
//! also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use super::*;
use std::ffi::{c_void, CStr};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering::Acquire};

type Ptr = *mut c_void;
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Ptr, flags: u32) -> Ptr;
    fn GetProcAddress(module: Ptr, name: *const u8) -> *const c_void;
}
/// `WAVEFORMATEX`.
#[repr(C, packed)]
struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_a_second: u32,
    block: u16,
    bits: u16,
    more: u16,
}
/// `WAVEHDR`.
#[repr(C)]
struct Header {
    data: *mut u8,
    length: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: Ptr,
    reserved: usize,
}
const DONE: u32 = 1;
/// So many buffers of a twentieth of a second.
const BUFFERS: usize = 8;
const LONG: usize = RATE as usize / 20;

type OfHeader = unsafe extern "system" fn(Ptr, *mut Header, u32) -> u32;
type OfDevice = unsafe extern "system" fn(Ptr) -> u32;
struct Calls {
    count: unsafe extern "system" fn() -> u32,
    open: unsafe extern "system" fn(*mut Ptr, u32, *const Format, usize, usize, u32) -> u32,
    prepare: OfHeader,
    unprepare: OfHeader,
    add: OfHeader,
    start: OfDevice,
    reset: OfDevice,
    close: OfDevice,
}
impl Calls {
    fn load() -> Option<Calls> {
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
        let name: Vec<u16> = "winmm.dll".encode_utf16().chain([0]).collect();
        // SAFETY: names that end in NUL; the library stays loaded, and each function has the
        // signature of its header.
        unsafe {
            let lib = LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() {
                return None;
            }
            let f = |n: &CStr| Some(GetProcAddress(lib, n.as_ptr().cast())).filter(|p| !p.is_null());
            Some(Calls {
                count: std::mem::transmute::<*const c_void, unsafe extern "system" fn() -> u32>(f(c"waveInGetNumDevs")?),
                open: std::mem::transmute::<*const c_void, unsafe extern "system" fn(*mut Ptr, u32, *const Format, usize, usize, u32) -> u32>(f(c"waveInOpen")?),
                prepare: std::mem::transmute::<*const c_void, OfHeader>(f(c"waveInPrepareHeader")?),
                unprepare: std::mem::transmute::<*const c_void, OfHeader>(f(c"waveInUnprepareHeader")?),
                add: std::mem::transmute::<*const c_void, OfHeader>(f(c"waveInAddBuffer")?),
                start: std::mem::transmute::<*const c_void, OfDevice>(f(c"waveInStart")?),
                reset: std::mem::transmute::<*const c_void, OfDevice>(f(c"waveInReset")?),
                close: std::mem::transmute::<*const c_void, OfDevice>(f(c"waveInClose")?),
            })
        }
    }
}
struct Input {
    calls: Calls,
    device: Ptr,
    /// The system writes in them: they are only touched through these pointers until it is closed.
    headers: *mut [Header; BUFFERS],
    sound: *mut [[i16; LONG]; BUFFERS],
    /// The next one to be filled.
    next: usize,
    /// When the last one came.
    since: std::time::Instant,
}
const SIZE: u32 = std::mem::size_of::<Header>() as u32;

/// What an error of `waveInOpen` means, of those of mmsystem.h.
fn why(error: u32) -> &'static str {
    const BADDEVICEID: u32 = 2;
    const ALLOCATED: u32 = 4;
    const NODRIVER: u32 = 6;
    match error {
        ALLOCATED => BUSY,
        BADDEVICEID | NODRIVER => NO_MICROPHONE,
        _ => NOT_OPEN,
    }
}
pub(super) fn open(_: &AtomicBool) -> Result<Box<dyn Source>, &'static str> {
    const PCM: u16 = 1;
    const DEFAULT: u32 = u32::MAX;
    let calls = Calls::load().ok_or(NO_MICROPHONE)?;
    let format = Format { tag: PCM, channels: 1, rate: RATE, bytes_a_second: RATE * 2, block: 2, bits: 16, more: 0 };
    let mut device = null_mut();
    // SAFETY: the format is alive during the call, and there is room for the answer. No function is
    // to be called: the headers are looked at.
    unsafe {
        if (calls.count)() == 0 {
            return Err(NO_MICROPHONE);
        }
        let r = (calls.open)(&mut device, DEFAULT, &format, 0, 0, 0);
        if r != 0 {
            return Err(why(r));
        }
    }
    let sound = Box::into_raw(Box::new([[0i16; LONG]; BUFFERS]));
    let empty = || Header { data: null_mut(), length: (LONG * 2) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: null_mut(), reserved: 0 };
    let headers = Box::into_raw(Box::new(std::array::from_fn::<_, BUFFERS, _>(|_| empty())));
    // From here on it is closed whatever happens.
    let input = Input { calls, device, headers, sound, next: 0, since: std::time::Instant::now() };
    for k in 0..BUFFERS {
        // SAFETY: the device is open, and what it writes in lives until it is closed.
        let r = unsafe {
            let h = input.header(k);
            (*h).data = (&raw mut (*sound)[k]).cast();
            (input.calls.prepare)(device, h, SIZE) | (input.calls.add)(device, h, SIZE)
        };
        if r != 0 {
            return Err(LOST);
        }
    }
    // SAFETY: as above.
    if unsafe { (input.calls.start)(device) } != 0 {
        return Err(LOST);
    }
    Ok(Box::new(input))
}
impl Input {
    fn header(&self, k: usize) -> *mut Header {
        // SAFETY: `k` is one of them.
        unsafe { (&raw mut *self.headers).cast::<Header>().add(k % BUFFERS) }
    }
}
impl Source for Input {
    fn read(&mut self, out: &mut Vec<i16>) -> Result<(), &'static str> {
        let h = self.header(self.next);
        // SAFETY: the header is alive and its flags are aligned; another thread of the system writes them, and what it
        // wrote in the buffer before is seen after this.
        if unsafe { AtomicU32::from_ptr(&raw mut (*h).flags).load(Acquire) } & DONE == 0 {
            // One that has been unplugged gives nothing more.
            if self.since.elapsed() > FIRST {
                return Err(LOST);
            }
            std::thread::sleep(Duration::from_millis(10));
            return Ok(());
        }
        // SAFETY: a buffer that is done is ours until it is given back, and no more than its length is read.
        unsafe {
            let n = ((*h).recorded as usize / 2).min(LONG);
            out.extend_from_slice(std::slice::from_raw_parts((*h).data.cast::<i16>(), n));
            (*h).recorded = 0;
            if (self.calls.add)(self.device, h, SIZE) != 0 {
                return Err(LOST);
            }
        }
        (self.next, self.since) = ((self.next + 1) % BUFFERS, std::time::Instant::now());
        Ok(())
    }
}
impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: `reset` gives all the buffers back; if it does not close, they are left to it.
        unsafe {
            (self.calls.reset)(self.device);
            for k in 0..BUFFERS {
                (self.calls.unprepare)(self.device, self.header(k), SIZE);
            }
            if (self.calls.close)(self.device) == 0 {
                drop(Box::from_raw(self.headers));
                drop(Box::from_raw(self.sound));
            }
        }
    }
}
const _: () = {
    assert!(std::mem::size_of::<Format>() == 18);
    #[cfg(target_pointer_width = "64")]
    assert!(std::mem::size_of::<Header>() == 48);
};
