//! Media Foundation, the media library of Windows, through its Media Engine: it plays the file and
//! its sound, and draws each frame at the size it is asked for in a bitmap of WIC. Its libraries are loaded when a
//! video is played: the editions of Windows without them only lack this. It also builds (unlinked)
//! on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use super::*;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;

type Ptr = *mut c_void;
/// A COM object: a pointer to the table of its methods.
pub(crate) type Object = *mut *const usize;
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);
const UNKNOWN: Guid = Guid(0, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
const NOTIFY: Guid = Guid(0xfee7c112, 0xe776, 0x42b5, [0x9b, 0xbf, 0x00, 0x48, 0x52, 0x4e, 0x2b, 0xd5]);
const FACTORY_CLASS: Guid = Guid(0xb44392da, 0x499b, 0x446b, [0xa4, 0xcb, 0x00, 0x5f, 0xea, 0xd0, 0xe6, 0xd5]);
const FACTORY: Guid = Guid(0x4d645ace, 0x26aa, 0x4688, [0x9b, 0xe1, 0xdf, 0x35, 0x16, 0x99, 0x0b, 0x93]);
const ENGINE_EX: Guid = Guid(0x83015ead, 0xb1e6, 0x40d0, [0xa9, 0x8a, 0x37, 0x14, 0x5f, 0xfe, 0x1a, 0xd1]);
const WIC_CLASS: Guid = Guid(0xcacaf262, 0x9370, 0x4615, [0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a]);
const WIC: Guid = Guid(0xec5ec8a9, 0xc395, 0x4314, [0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70]);
/// `MF_MEDIA_ENGINE_CALLBACK` and `MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT`.
const CALLBACK: Guid = Guid(0xc60381b8, 0x83a4, 0x41f8, [0xa3, 0xd0, 0xde, 0x05, 0x07, 0x68, 0x49, 0xa9]);
const OUTPUT_FORMAT: Guid = Guid(0x5066893c, 0x8cf9, 0x42bc, [0x8b, 0x8a, 0x47, 0x22, 0x12, 0xe5, 0x27, 0x26]);
/// `GUID_WICPixelFormat32bppBGR`, and the same for the engine: `DXGI_FORMAT_B8G8R8X8_UNORM`.
const BGR32: Guid = Guid(0x6fddc324, 0x4e03, 0x4bfe, [0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x0e]);
const BGRX: u32 = 88;

/// Events of the engine: `LOADEDDATA`, `ENDED` and `ERROR`.
const LOADED: u32 = 11;
const ENDED: u32 = 19;
const ERROR: u32 = 5;
const FORCE_MUTE: u32 = 4;

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Ptr, flags: u32) -> Ptr;
    fn GetProcAddress(module: Ptr, name: *const u8) -> *const c_void;
    fn GetCurrentProcess() -> Ptr;
    fn TerminateProcess(process: Ptr, code: u32) -> i32;
    fn SetErrorMode(mode: u32) -> u32;
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Ptr;
    fn SetInformationJobObject(job: Ptr, class: i32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Ptr, process: Ptr) -> i32;
}
#[cfg_attr(windows, link(name = "ole32"))]
extern "system" {
    pub(crate) fn CoInitializeEx(reserved: Ptr, mode: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: Ptr, context: u32, kind: *const Guid, out: *mut Object) -> i32;
}

pub(crate) fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    #[cfg(windows)]
    return std::os::windows::ffi::OsStrExt::encode_wide(s).chain([0]).collect();
    #[cfg(not(windows))]
    s.to_string_lossy().encode_utf16().chain([0]).collect()
}
/// A function of a library of the system, by its name ending in NUL.
pub(crate) unsafe fn function(library: &str, name: &std::ffi::CStr) -> Option<*const c_void> {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    let lib = LoadLibraryExW(wide(library.as_ref()).as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if lib.is_null() {
        return None;
    }
    let p = GetProcAddress(lib, name.as_ptr().cast());
    (!p.is_null()).then_some(p)
}
const NO_LIBRARY: &str = "no library: Media Foundation is not installed";
/// Calls a method by its place in the table, with the types of its arguments.
macro_rules! call {
    ($o:expr, $n:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let o: Object = $o;
        let f: unsafe extern "system" fn(Object $(, $t)*) -> $r = std::mem::transmute(*(*o).add($n));
        f(o $(, $a)*)
    }};
}
pub(crate) use call;
/// An object that is released with this.
pub(crate) struct Own(pub Object);
impl Own {
    /// What a function that gives an object has left.
    pub fn new(result: i32, o: Object) -> Option<Own> {
        // Only made when there is one: dropping it uses it.
        (result >= 0 && !o.is_null()).then(|| Own(o))
    }
}
impl Drop for Own {
    fn drop(&mut self) {
        // SAFETY: a live object, with the only reference that this has.
        unsafe { call!(self.0, 2; u32) };
    }
}

/// `IMFMediaEngineNotify`: what the engine calls, from its own threads. It lives as long as the process.
#[repr(C)]
struct Notify {
    table: *const [usize; 4],
    events: Sender<u32>,
}
unsafe extern "system" fn query(this: *mut Notify, kind: *const Guid, out: *mut *mut Notify) -> i32 {
    const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
    let known = *kind == UNKNOWN || *kind == NOTIFY;
    *out = if known { this } else { null_mut() };
    if known { 0 } else { E_NOINTERFACE }
}
unsafe extern "system" fn count(_: *mut Notify) -> u32 {
    1
}
unsafe extern "system" fn notify(this: *mut Notify, event: u32, _: usize, _: u32) -> i32 {
    if matches!(event, LOADED | ENDED | ERROR) {
        let _ = (*this).events.send(event);
    }
    0
}
impl Notify {
    fn leaked(events: Sender<u32>) -> Object {
        let table = [query as *const () as usize, count as *const () as usize, count as *const () as usize, notify as *const () as usize];
        Box::into_raw(Box::new(Notify { table: Box::into_raw(Box::new(table)), events })).cast()
    }
}

/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
#[repr(C)]
#[derive(Default)]
struct Limits {
    times: [i64; 2],
    flags: u32,
    working_set: [usize; 2],
    processes: u32,
    affinity: usize,
    classes: [u32; 2],
    counters: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peaks: [usize; 2],
}

pub fn environment(_: &mut std::process::Command) {}
/// No window if it breaks, and no more memory than a video needs.
pub fn prepare(_writes: bool) -> Option<impl Write> {
    const NO_BOXES: u32 = 0x8003;
    const EXTENDED_LIMITS: i32 = 9;
    const PROCESS_MEMORY_AND_DIE: u32 = 0x100 | 0x400;
    // SAFETY: plain calls; the structure is alive during its own. The job stays while the process does.
    unsafe {
        SetErrorMode(NO_BOXES);
        #[cfg(target_pointer_width = "64")]
        {
            let limits = Limits { flags: PROCESS_MEMORY_AND_DIE, process_memory: 4 << 30, ..Default::default() };
            let job = CreateJobObjectW(null(), null());
            if !job.is_null() && SetInformationJobObject(job, EXTENDED_LIMITS, (&limits as *const Limits).cast(), std::mem::size_of::<Limits>() as u32) != 0 {
                AssignProcessToJobObject(job, GetCurrentProcess());
            }
        }
    }
    Some(std::io::stdout())
}
/// Without what the libraries do at the end, which may wait for a decoder that does not answer.
pub fn leave(code: i32) -> ! {
    // SAFETY: no preconditions.
    unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::exit(code)
}

pub struct System {
    engine: Own,
    wic: Own,
    /// What the frames are drawn in, and its size.
    target: Option<(Own, u32, u32)>,
    events: Receiver<u32>,
    picture: Option<(u32, u32)>,
    playing: bool,
    loud: (f32, bool),
    /// Since when the frame of a jump is awaited.
    jumped: Option<Instant>,
}
/// The part of a frame that is seen, from 0 to 1, and a rectangle in pixels.
type Part = [f32; 4];
type Pixels = [i32; 4];

impl System {
    /// # Safety
    /// On a thread of its own process, that nobody has given another kind of COM.
    unsafe fn start(o: &Options) -> Result<System, String> {
        const MULTITHREADED: u32 = 0;
        const IN_PROCESS: u32 = 1;
        const MF_VERSION: u32 = 0x0002_0070;
        const NO_SOCKET: u32 = 1;
        if CoInitializeEx(null_mut(), MULTITHREADED) < 0 {
            return Err("COM does not start".into());
        }
        let startup: unsafe extern "system" fn(u32, u32) -> i32 = std::mem::transmute(function("mfplat.dll", c"MFStartup").ok_or(NO_LIBRARY)?);
        let attributes: unsafe extern "system" fn(*mut Object, u32) -> i32 = std::mem::transmute(function("mfplat.dll", c"MFCreateAttributes").ok_or(NO_LIBRARY)?);
        let open_file: unsafe extern "system" fn(i32, i32, i32, *const u16, *mut Object) -> i32 = std::mem::transmute(function("mfplat.dll", c"MFCreateFile").ok_or(NO_LIBRARY)?);
        let text: unsafe extern "system" fn(*const u16) -> *mut u16 = std::mem::transmute(function("oleaut32.dll", c"SysAllocString").ok_or("no SysAllocString")?);
        if startup(MF_VERSION, NO_SOCKET) < 0 {
            return Err("Media Foundation does not start".into());
        }
        let create = |class: &Guid, kind: &Guid| {
            let mut p = null_mut();
            let r = CoCreateInstance(class, null_mut(), IN_PROCESS, kind, &mut p);
            Own::new(r, p)
        };
        let wic = create(&WIC_CLASS, &WIC).ok_or("no factory of bitmaps")?;
        let factory = create(&FACTORY_CLASS, &FACTORY).ok_or("no library: no Media Engine")?;
        let mut p = null_mut();
        let set = Own::new(attributes(&mut p, 2), p).ok_or("no attributes")?;
        let (tx, events) = std::sync::mpsc::channel();
        if call!(set.0, 27, &CALLBACK => *const Guid, Notify::leaked(tx) => Object; i32) < 0 || call!(set.0, 21, &OUTPUT_FORMAT => *const Guid, BGRX => u32; i32) < 0 {
            return Err("the attributes are not taken".into());
        }
        let mut p = null_mut();
        let made = call!(factory.0, 3, if o.silent { FORCE_MUTE } else { 0 } => u32, set.0 => Object, &mut p => *mut Object; i32);
        let engine = Own::new(made, p).ok_or_else(|| format!("no engine: {made:#x}"))?;
        let mut p = null_mut();
        let ex = Own::new(call!(engine.0, 0, &ENGINE_EX => *const Guid, &mut p => *mut Object; i32), p).ok_or("an engine without files")?;
        // To read, one that exists. As bytes: what it is given is this file and no address.
        let name = wide(o.file.as_os_str());
        let mut p = null_mut();
        let bytes = Own::new(open_file(1, 0, 0, name.as_ptr(), &mut p), p).ok_or("the file cannot be read")?;
        let mut s = System { engine, wic, target: None, events, picture: None, playing: false, loud: (-1., false), jumped: None };
        s.volume(o.volume, o.mute);
        // AUTOMATIC: its first frame is read without waiting for `Play`.
        call!(s.engine.0, 10, 4 => i32; i32);
        // The name only helps to tell what is in it. The engine makes its own copy of the text.
        let name = text(name.as_ptr());
        if name.is_null() || call!(ex.0, 45, bytes.0 => Object, name => *mut u16; i32) < 0 {
            return Err("the engine does not take the file".into());
        }
        match s.events.recv_timeout(OPENING) {
            Ok(LOADED) => {}
            Ok(_) => return Err(s.error()),
            Err(_) => return Err(format!("not opened in {} s", OPENING.as_secs())),
        }
        if call!(s.engine.0, 38; i32) != 0 {
            let (mut w, mut h) = (0u32, 0u32);
            call!(s.engine.0, 40, &mut w => *mut u32, &mut h => *mut u32; i32);
            // Its pixels may not be square: what it says besides is its shape as it is seen.
            let (mut x, mut y) = (0u32, 0u32);
            call!(s.engine.0, 41, &mut x => *mut u32, &mut y => *mut u32; i32);
            let pixel = (x as u64 * h as u64, y as u64 * w as u64);
            // Where one of the two is turned and the other is not, that of the picture is as it always was.
            let pixel = if x as u64 * w as u64 == y as u64 * h as u64 { (1, 1) } else { pixel };
            let k = pixel.0.max(pixel.1).div_ceil(u32::MAX as u64).max(1);
            s.picture = (w > 0 && h > 0).then(|| square((w, h), ((pixel.0 / k) as u32, (pixel.1 / k) as u32)));
            // A picture without a size is one that cannot be shown.
            s.picture.ok_or("a picture without a size")?;
        }
        Ok(s)
    }
    /// Why the engine has failed.
    unsafe fn error(&self) -> String {
        let mut p = null_mut();
        let Some(e) = Own::new(call!(self.engine.0, 3, &mut p => *mut Object; i32), p) else { return "it fails and does not say why".into() };
        format!("the engine fails: {} {:#x}", call!(e.0, 3; u16), call!(e.0, 4; i32))
    }
    /// Paused, the engine does not always tell that the frame of a jump is there, above all after the
    /// end: it is asked for when it has had time to come.
    fn unannounced(&self) -> bool {
        let Some(t) = self.jumped.map(|t| t.elapsed()) else { return false };
        // SAFETY: the engine is alive while this is.
        t > Duration::from_secs(2) || t > Duration::from_millis(400) && unsafe { call!(self.engine.0, 15; i32) } == 0
    }
    /// Draws the frame of now and copies its pixels.
    unsafe fn frame(&self, out: &mut Vec<u8>) -> Option<(u32, u32)> {
        let (target, w, h) = self.target.as_ref()?;
        let (part, whole, black): (Part, Pixels, u32) = ([0., 0., 1., 1.], [0, 0, *w as i32, *h as i32], 0xFF00_0000);
        if call!(self.engine.0, 43, target.0 => Object, &part => *const Part, &whole => *const Pixels, &black => *const u32; i32) < 0 {
            return None;
        }
        let n = *w as usize * *h as usize * 4;
        out.resize(n, 0);
        let r = call!(target.0, 7, null() => *const Pixels, w * 4 => u32, n as u32 => u32, out.as_mut_ptr() => *mut u8; i32);
        (r >= 0).then_some((*w, *h))
    }
}
impl Engine for System {
    fn open(o: &Options) -> Result<System, String> {
        // SAFETY: this is the only code of the process that uses COM; every object is checked before
        // it is used, and each method is called by its place and with its types in the headers.
        unsafe { System::start(o) }
    }
    fn length(&mut self) -> Option<u64> {
        // SAFETY: the engine is alive while this is; as in all the ones below.
        milliseconds(unsafe { call!(self.engine.0, 19; f64) })
    }
    fn picture(&mut self) -> Option<(u32, u32)> {
        self.picture
    }
    fn size(&mut self, w: u32, h: u32) {
        let (w, h) = alike((w, h), self.picture);
        if self.target.as_ref().is_some_and(|t| (t.1, t.2) == (w, h)) {
            return;
        }
        const ON_LOAD: i32 = 2;
        let mut p = null_mut();
        // SAFETY: as above.
        let r = unsafe { call!(self.wic.0, 17, w => u32, h => u32, &BGR32 => *const Guid, ON_LOAD => i32, &mut p => *mut Object; i32) };
        self.target = Own::new(r, p).map(|b| (b, w, h));
    }
    fn play(&mut self, on: bool) {
        if self.playing != on {
            self.playing = on;
            // SAFETY: as above.
            unsafe { if on { call!(self.engine.0, 32; i32) } else { call!(self.engine.0, 33; i32) } };
        }
    }
    fn seek(&mut self, ms: u64) {
        // SAFETY: as above. At its end it stops: to go on it has to be told again.
        unsafe {
            call!(self.engine.0, 17, ms as f64 / 1000. => f64; i32);
            if self.playing {
                call!(self.engine.0, 32; i32);
            }
        }
        self.jumped = Some(Instant::now());
        // An end from before the jump is not one.
        while self.events.try_recv().is_ok_and(|e| e != ERROR) {}
    }
    fn volume(&mut self, volume: f32, mute: bool) {
        if self.loud != (volume, mute) {
            self.loud = (volume, mute);
            // SAFETY: as above.
            unsafe {
                call!(self.engine.0, 37, volume.clamp(0., 1.) as f64 => f64; i32);
                call!(self.engine.0, 35, mute as i32 => i32; i32);
            }
        }
    }
    fn position(&mut self) -> u64 {
        // SAFETY: as above.
        milliseconds(unsafe { call!(self.engine.0, 16; f64) }).unwrap_or(0)
    }
    fn next(&mut self, wait: Duration, out: &mut Vec<u8>) -> Next {
        let until = Instant::now() + wait;
        loop {
            let mut at = 0i64;
            // SAFETY: as above; S_OK is a new frame, and S_FALSE none.
            if self.picture.is_some() && unsafe { call!(self.engine.0, 44, &mut at => *mut i64; i32) } == 0 {
                // SAFETY: as above.
                if let Some((w, h)) = unsafe { self.frame(out) } {
                    self.jumped = None;
                    return Next::Frame(w, h);
                }
            }
            if self.picture.is_some() && !self.playing && self.unannounced() {
                // SAFETY: as above.
                if let Some((w, h)) = unsafe { self.frame(out) } {
                    self.jumped = None;
                    return Next::Frame(w, h);
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left.min(Duration::from_millis(3))) {
                Ok(ENDED) => return Next::Ended,
                Ok(ERROR) => return Next::Broken,
                _ if left.is_zero() => return Next::Nothing,
                _ => {}
            }
        }
    }
}
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Limits>() == 144);
