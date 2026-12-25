//! Writes a video with GStreamer: frames and sound go in through two `appsrc`, and what encodes them is the
//! first element there is of the ones known.
use super::*;
use crate::player::system::{library, Message, Ptr, EOS, ERROR};
use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver};

library! {
    struct Gst;
    c"libgobject-2.0.so.0" {
        g_object_set: fn(Ptr, *const c_char; ...);
    }
    c"libgstreamer-1.0.so.0" {
        gst_init_check: fn(*mut c_int, *mut *mut *mut c_char, *mut Ptr) -> c_int;
        gst_element_factory_find: fn(*const c_char) -> Ptr;
        gst_parse_launch: fn(*const c_char, *mut *mut Error) -> Ptr;
        gst_bin_get_by_name: fn(Ptr, *const c_char) -> Ptr;
        gst_element_set_state: fn(Ptr, c_int) -> c_int;
        gst_element_get_bus: fn(Ptr) -> Ptr;
        gst_bus_timed_pop_filtered: fn(Ptr, u64, c_int) -> *mut Message;
        gst_message_parse_error: fn(*mut Message, *mut *mut Error, *mut *mut c_char) -> ();
        gst_buffer_new_allocate: fn(Ptr, usize, Ptr) -> *mut Buffer;
        gst_buffer_fill: fn(*mut Buffer, usize, *const u8, usize) -> usize;
        gst_buffer_copy_region: fn(*mut Buffer, c_int, usize, usize) -> *mut Buffer;
        gst_buffer_get_size: fn(Ptr) -> usize;
        gst_buffer_extract: fn(Ptr, usize, Ptr, usize) -> usize;
        gst_sample_get_buffer: fn(Ptr) -> Ptr;
        gst_mini_object_unref: fn(Ptr);
    }
    c"libgstapp-1.0.so.0" {
        gst_app_src_push_buffer: fn(Ptr, *mut Buffer) -> c_int;
        gst_app_src_end_of_stream: fn(Ptr) -> c_int;
        gst_app_sink_try_pull_sample: fn(Ptr, u64) -> Ptr;
    }
}
/// `GError`.
#[repr(C)]
struct Error {
    domain: u32,
    code: c_int,
    message: *const c_char,
}
/// The beginning of a `GstBuffer`: its `GstMiniObject` and its times, in nanoseconds.
#[repr(C)]
struct Buffer {
    kind_of_object: usize,
    counts: [c_int; 3],
    functions: [Ptr; 3],
    private: u32,
    private_data: Ptr,
    pool: Ptr,
    pts: u64,
    dts: u64,
    duration: u64,
}
const _: () = {
    // Where the headers have it, in 64 bits.
    #[cfg(target_pointer_width = "64")]
    assert!(std::mem::offset_of!(Buffer, pts) == 72);
};
const NULL: c_int = 1;
const PLAYING: c_int = 4;
/// Flags and memory, that is shared.
const COPY: c_int = 1 | 8;
const SECOND: u64 = 1_000_000_000;

/// The encoders, the best one for the slides first, and what it is told. The ones of the card go last: they do
/// not take every size.
fn video(s: &Shape) -> Vec<(&'static str, String)> {
    let (bits, far) = (s.bits(), s.rate * 2);
    if s.kind == Kind::Webm {
        let same = format!("deadline=1 cpu-used=4 threads=4 target-bitrate={bits} keyframe-max-dist={far}");
        return vec![("vp8enc", same.clone()), ("vp9enc", same)];
    }
    let mut v = vec![("x264enc", format!("speed-preset=veryfast pass=qual quantizer=20 key-int-max={far}")), ("openh264enc", format!("bitrate={bits} gop-size={far}"))];
    v.extend(["vah264enc", "vaapih264enc", "nvh264enc", "v4l2h264enc"].map(|n| (n, String::new())));
    v
}
fn sound(s: &Shape) -> &'static [&'static str] {
    if s.kind == Kind::Webm { &["opusenc", "vorbisenc"] } else { &["fdkaacenc", "avenc_aac", "voaacenc", "faac"] }
}

pub struct Movie {
    g: Gst,
    pipe: Ptr,
    pictures: Ptr,
    sounds: Ptr,
    rate: u64,
    spoken: u64,
    /// How it ends: `None` is that it is all written.
    end: Receiver<Option<String>>,
}
struct Send_<T>(T);
// SAFETY: a bus is used from any thread, and it lives as long as the process.
unsafe impl<T> Send for Send_<T> {}

fn start() -> Result<Gst, String> {
    let g = Gst::load().ok_or("no library")?;
    // SAFETY: null arguments are allowed.
    if unsafe { (g.gst_init_check)(null_mut(), null_mut(), null_mut()) } == 0 {
        return Err("no library".into());
    }
    Ok(g)
}
impl Gst {
    fn has(&self, name: &str) -> bool {
        // SAFETY: a name that ends in NUL. The factory is not let go: there are few and the process is short.
        CString::new(name).is_ok_and(|n| !unsafe { (self.gst_element_factory_find)(n.as_ptr()) }.is_null())
    }
    /// What a description makes, with the file in the element of that name.
    fn pipe(&self, d: &str, name: &CStr, file: &Path) -> Result<Ptr, String> {
        use std::os::unix::ffi::OsStrExt;
        let (d, file) = (CString::new(d).map_err(|e| e.to_string())?, CString::new(file.as_os_str().as_bytes()).map_err(|e| e.to_string())?);
        let mut e = null_mut();
        // SAFETY: texts that end in NUL; what comes is checked, and the list of properties ends in a null.
        unsafe {
            let pipe = (self.gst_parse_launch)(d.as_ptr(), &mut e);
            if pipe.is_null() || !e.is_null() {
                return Err(text(e));
            }
            let to = (self.gst_bin_get_by_name)(pipe, name.as_ptr());
            if to.is_null() {
                return Err("no file in the pipeline".into());
            }
            (self.g_object_set)(to, c"location".as_ptr(), file.as_ptr(), null::<c_char>());
            Ok(pipe)
        }
    }
}
/// # Safety
/// It is null or an error of the library.
unsafe fn text(e: *mut Error) -> String {
    if e.is_null() || (*e).message.is_null() { "it does not say why".into() } else { CStr::from_ptr((*e).message).to_string_lossy().into_owned() }
}

impl Movie {
    fn push(&self, to: Ptr, b: *mut Buffer, at: u64, long: u64) -> Result<(), String> {
        // SAFETY: a buffer that nobody else has, which `appsrc` takes.
        let r = unsafe {
            ((*b).pts, (*b).duration) = (at, long);
            (self.g.gst_app_src_push_buffer)(to, b)
        };
        if r == 0 {
            return Ok(());
        }
        // The bus knows more.
        Err(self.end.recv_timeout(Duration::from_secs(5)).ok().flatten().unwrap_or_else(|| format!("it takes no more: {r}")))
    }
    fn buffer(&self, b: &[u8]) -> Result<*mut Buffer, String> {
        // SAFETY: null is the usual allocator; it is as large as what goes in it.
        unsafe {
            let to = (self.g.gst_buffer_new_allocate)(null_mut(), b.len(), null_mut());
            if to.is_null() || (self.g.gst_buffer_fill)(to, 0, b.as_ptr(), b.len()) != b.len() {
                return Err("no memory".into());
            }
            Ok(to)
        }
    }
}
impl Encoder for Movie {
    fn open(file: &Path, s: &Shape) -> Result<Movie, String> {
        let g = start()?;
        let webm = s.kind == Kind::Webm;
        let mux = if webm { "webmmux" } else { "mp4mux" };
        if !g.has(mux) {
            return Err(if webm { "no webm" } else { "no mp4" }.into());
        }
        let (video, told) = video(s).into_iter().find(|v| g.has(v.0)).ok_or(if webm { "no vp8" } else { "no h264" })?;
        let parse = if webm || !g.has("h264parse") { "" } else { "h264parse ! " };
        // What is already encoded waits for the other without a limit: it is small.
        const WAIT: &str = "queue max-size-buffers=0 max-size-bytes=0 max-size-time=0";
        let mut d = format!(
            "appsrc name=pictures format=3 block=true max-bytes={} caps=\"video/x-raw,format=BGRx,width={},height={},framerate={}/1,pixel-aspect-ratio=1/1,interlace-mode=progressive\" \
             ! videoconvert n-threads=4 ! video/x-raw,format=(string){{I420,NV12}},colorimetry=bt709 ! {video} {told} ! {parse}{WAIT} ! {mux} name=mux ! filesink name=file",
            s.bytes() * 3, s.w, s.h, s.rate
        );
        if s.sound {
            let e = sound(s).iter().find(|e| g.has(e)).ok_or(if webm { "no vp8" } else { "no aac" })?;
            let parse = if webm || !g.has("aacparse") { "" } else { "aacparse ! " };
            d += &format!(" appsrc name=sounds format=3 max-bytes=0 caps=\"audio/x-raw,format=S16LE,layout=interleaved,rate={HZ},channels=1\" ! {WAIT} ! audioconvert ! audioresample ! {e} ! {parse}{WAIT} ! mux.");
        }
        let pipe = g.pipe(&d, c"file", file)?;
        // SAFETY: the pipeline is alive while the process is; the bus is read by its thread alone.
        unsafe {
            let pictures = (g.gst_bin_get_by_name)(pipe, c"pictures".as_ptr());
            let sounds = if s.sound { (g.gst_bin_get_by_name)(pipe, c"sounds".as_ptr()) } else { null_mut() };
            let bus = Send_(((g.gst_element_get_bus)(pipe), g.gst_bus_timed_pop_filtered, g.gst_message_parse_error));
            let (tx, end) = channel();
            std::thread::spawn(move || {
                let bus = bus;
                let Send_((bus, pop, why)) = bus;
                let m = pop(bus, u64::MAX, EOS | ERROR);
                if m.is_null() || (*m).kind == EOS {
                    let _ = tx.send(None);
                    return;
                }
                let mut e = null_mut();
                why(m, &mut e, null_mut());
                let _ = tx.send(Some(text(e)));
                // Whoever waits for room in it would wait for ever.
                std::thread::sleep(Duration::from_secs(3));
                say(&text(e));
                own::leave(1)
            });
            (g.gst_element_set_state)(pipe, PLAYING);
            Ok(Movie { g, pipe, pictures, sounds, rate: s.rate as u64, spoken: 0, end })
        }
    }
    fn frames(&mut self, px: &[u8], at: u64, n: u32) -> Result<(), String> {
        let new = self.buffer(px)?;
        for t in at..at + n as u64 {
            // SAFETY: the copy has its own times and the same pixels.
            let b = unsafe { (self.g.gst_buffer_copy_region)(new, COPY, 0, usize::MAX) };
            if b.is_null() {
                return Err("no memory".into());
            }
            let when = |t: u64| t * SECOND / self.rate;
            self.push(self.pictures, b, when(t), when(t + 1) - when(t))?;
        }
        // SAFETY: the reference that this has.
        unsafe { (self.g.gst_mini_object_unref)(new.cast()) };
        Ok(())
    }
    fn sound(&mut self, v: &[i16]) -> Result<(), String> {
        let b: Vec<u8> = v.iter().flat_map(|s| s.to_le_bytes()).collect();
        if b.is_empty() {
            return Ok(());
        }
        let when = |n: u64| n * SECOND / HZ as u64;
        let (from, to) = (when(self.spoken), when(self.spoken + v.len() as u64));
        self.spoken += v.len() as u64;
        self.push(self.sounds, self.buffer(&b)?, from, to - from)
    }
    fn finish(self) -> Result<(), String> {
        // SAFETY: both are alive.
        unsafe {
            (self.g.gst_app_src_end_of_stream)(self.pictures);
            if !self.sounds.is_null() {
                (self.g.gst_app_src_end_of_stream)(self.sounds);
            }
            // As long as it takes: whoever waits can cancel it.
            let r = self.end.recv().unwrap_or_else(|_| Some("it closed".into()));
            (self.g.gst_element_set_state)(self.pipe, NULL);
            r.map_or(Ok(()), Err)
        }
    }
}

/// The samples of a sound, in one channel.
pub fn samples(file: &Path) -> Result<(u32, Vec<i16>), String> {
    let g = start()?;
    let d = format!("filesrc name=file ! decodebin ! audioconvert ! audioresample ! audio/x-raw,format=S16LE,layout=interleaved,rate={HZ},channels=1 ! appsink name=sink sync=false max-buffers=16");
    let pipe = g.pipe(&d, c"file", file)?;
    let mut v = vec![];
    // SAFETY: everything is checked before it is used; a sample is let go after it is read.
    unsafe {
        let sink = (g.gst_bin_get_by_name)(pipe, c"sink".as_ptr());
        (g.gst_element_set_state)(pipe, PLAYING);
        while v.len() < LONGEST {
            // It ends, it breaks or it does not answer.
            let s = (g.gst_app_sink_try_pull_sample)(sink, 15 * SECOND);
            if s.is_null() {
                break;
            }
            let b = (g.gst_sample_get_buffer)(s);
            if !b.is_null() {
                let mut px = vec![0u8; (g.gst_buffer_get_size)(b)];
                let n = (g.gst_buffer_extract)(b, 0, px.as_mut_ptr().cast(), px.len());
                v.extend(px[..n].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
            }
            (g.gst_mini_object_unref)(s);
        }
    }
    if v.is_empty() { Err("nothing to hear".into()) } else { Ok((HZ, v)) }
}
