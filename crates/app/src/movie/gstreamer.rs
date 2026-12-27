//! Writes a video with GStreamer: frames and sound go in through two `appsrc`, and what encodes them is the
//! first element there is of the ones known.
use super::reel::{Pictures, Shot, Why};
use super::*;
use crate::player::system::{library, recent, Message, Ptr, ASYNC_DONE, ELEMENT, EOS, ERROR};
use crate::player::MAX_PIXELS;
use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver};

library! {
    struct Gst;
    c"libgobject-2.0.so.0" {
        g_object_set: fn(Ptr, *const c_char; ...);
    }
    c"libgstreamer-1.0.so.0" {
        gst_version: fn(*mut u32, *mut u32, *mut u32, *mut u32) -> ();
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
        gst_sample_get_caps: fn(Ptr) -> Ptr;
        gst_sample_get_segment: fn(Ptr) -> Ptr;
        gst_segment_to_stream_time: fn(Ptr, c_int, u64) -> u64;
        gst_caps_from_string: fn(*const c_char) -> Ptr;
        gst_caps_get_structure: fn(Ptr, u32) -> Ptr;
        gst_structure_get_int: fn(Ptr, *const c_char, *mut c_int) -> c_int;
        gst_structure_has_name: fn(Ptr, *const c_char) -> c_int;
        gst_message_get_structure: fn(*mut Message) -> Ptr;
        gst_element_get_static_pad: fn(Ptr, *const c_char) -> Ptr;
        gst_pad_get_current_caps: fn(Ptr) -> Ptr;
        gst_element_query_duration: fn(Ptr, c_int, *mut i64) -> c_int;
        gst_element_seek_simple: fn(Ptr, c_int, c_int, i64) -> c_int;
        gst_mini_object_unref: fn(Ptr);
    }
    c"libgstapp-1.0.so.0" {
        gst_app_src_push_buffer: fn(Ptr, *mut Buffer) -> c_int;
        gst_app_src_end_of_stream: fn(Ptr) -> c_int;
        gst_app_sink_try_pull_sample: fn(Ptr, u64) -> Ptr;
        gst_app_sink_is_eos: fn(Ptr) -> c_int;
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
const PAUSED: c_int = 3;
/// `GST_FORMAT_TIME`, in nanoseconds, and a time that is not known.
const TIME: c_int = 3;
const NO_TIME: u64 = u64::MAX;
const FLUSH_ACCURATE: c_int = 1 | 2;
/// How long a library may say nothing.
const PATIENCE: Duration = Duration::from_secs(30);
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
/// The encoders of the sound, and the samples of silence that each one puts before it. WebM says in the file how
/// many there are; here an MP4 does not, and everything would be heard that much after its picture. Measured with
/// GStreamer 1.28.10 (see the tests of the program), but for `voaacenc`: that one is only what an AAC encoder puts
/// at least.
fn sound(s: &Shape) -> &'static [(&'static str, usize)] {
    if s.kind == Kind::Webm { &[("opusenc", 0), ("vorbisenc", 0)] } else { &[("fdkaacenc", 2048), ("avenc_aac", 1024), ("voaacenc", 1024), ("faac", 1024)] }
}

pub struct Movie {
    g: Gst,
    pipe: Ptr,
    pictures: Ptr,
    sounds: Ptr,
    rate: u64,
    spoken: u64,
    /// Samples that are not written: the encoder has put as many before.
    early: usize,
    /// Those that were, and the file: its muxer may have told them too.
    told: (u64, PathBuf),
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
/// An MP4 whose muxer says in its list of edits how much silence its encoder put before the sound, as this one may
/// do some day: that silence was already taken away here, and it would be heard early.
fn told_once(file: &Path, early: u64) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom};
    const MAX_INDEX: u64 = 256 << 20;
    let mut f = std::fs::File::options().read(true).write(true).open(file)?;
    let (mut at, mut head) = (0u64, [0; 16]);
    let (from, long) = loop {
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut head[..8])?;
        let n = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64 {
            1 => {
                f.read_exact(&mut head[8..])?;
                u64::from_be_bytes([head[8], head[9], head[10], head[11], head[12], head[13], head[14], head[15]])
            }
            n => n,
        };
        if &head[4..8] == b"moov" {
            break (at, n);
        }
        if n < 8 {
            return Ok(());
        }
        at = at.checked_add(n).ok_or(std::io::ErrorKind::InvalidData)?;
    };
    if long > MAX_INDEX {
        return Ok(());
    }
    let mut moov = vec![0; long as usize];
    f.seek(SeekFrom::Start(from))?;
    f.read_exact(&mut moov)?;
    if let Some((i, v)) = edit_told_twice(&moov, early) {
        f.seek(SeekFrom::Start(from + i as u64))?;
        f.write_all(&v)?;
    }
    Ok(())
}
/// Where in the index of an MP4 is what its sound skips at its beginning, and what it has to be.
fn edit_told_twice(moov: &[u8], early: u64) -> Option<(usize, Vec<u8>)> {
    /// A box inside another one: where what it has begins and ends.
    fn inside(b: &[u8], (from, to): (usize, usize), name: &[u8]) -> Vec<(usize, usize)> {
        let (mut at, mut v) = (from, vec![]);
        while let Some(h) = b.get(at..at.saturating_add(8)).filter(|_| at + 8 <= to) {
            let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
            if n < 8 || n > to - at {
                break;
            }
            if &h[4..] == name {
                v.push((at + 8, at + n));
            }
            at += n;
        }
        v
    }
    let number = |at: usize| moov.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let first = |r, n: &[u8]| inside(moov, r, n).first().copied();
    inside(moov, (8, moov.len()), b"trak").into_iter().find_map(|t| {
        let media = first(t, b"mdia")?;
        let kind = first(media, b"hdlr")?.0;
        if moov.get(kind + 8..kind + 12)? != b"soun" {
            return None;
        }
        let head = first(media, b"mdhd")?.0;
        let scale = number(head + if moov.get(head)? == &1 { 20 } else { 12 })?;
        let list = first(first(t, b"edts")?, b"elst")?;
        // The version, how many there are, how long the first one is, and what it skips.
        let wide = moov.get(list.0)? == &1;
        let at = list.0 + if wide { 16 } else { 12 };
        let less = early * scale as u64 / HZ as u64;
        if number(list.0 + 4)? == 0 || at + if wide { 8 } else { 4 } > list.1 {
            return None;
        }
        if wide {
            let skips = (number(at)? as u64) << 32 | number(at + 4)? as u64;
            (skips as i64 > 0).then(|| (at, skips.saturating_sub(less).to_be_bytes().to_vec()))
        } else {
            let skips = number(at)?;
            (skips as i32 > 0).then(|| (at, (skips as u64).saturating_sub(less).to_be_bytes()[4..].to_vec()))
        }
    })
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
        let mut early = 0;
        if s.sound {
            // Only for the tests, that measure them all.
            let only = std::env::var("RUSTYOFFICE_AAC").ok();
            let (e, before) = sound(s).iter().find(|e| only.as_ref().is_none_or(|o| o == e.0) && g.has(e.0)).ok_or(if webm { "no vp8" } else { "no aac" })?;
            early = *before;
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
            Ok(Movie { g, pipe, pictures, sounds, rate: s.rate as u64, spoken: 0, early, told: (early as u64, file.into()), end })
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
        let gone = self.early.min(v.len());
        self.early -= gone;
        let v = &v[gone..];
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
            if r.is_none() && self.told.0 > 0 {
                // As it is, it is a good video.
                let _ = told_once(&self.told.1, self.told.0);
            }
            r.map_or(Ok(()), Err)
        }
    }
}

impl Gst {
    /// The next thing that the bus says of those kinds, and whether it is that something is missing.
    ///
    /// # Safety
    /// The bus is alive.
    unsafe fn heard(&self, bus: Ptr, wait: Duration, kinds: c_int) -> Option<(c_int, bool)> {
        let m = (self.gst_bus_timed_pop_filtered)(bus, wait.as_nanos() as u64, kinds);
        if m.is_null() {
            return None;
        }
        let kind = (*m).kind;
        let s = if kind == ELEMENT { (self.gst_message_get_structure)(m) } else { null_mut() };
        let missing = !s.is_null() && (self.gst_structure_has_name)(s, c"missing-plugin".as_ptr()) != 0;
        (self.gst_mini_object_unref)(m.cast());
        Some((kind, missing))
    }
    /// When a sample is, in the time of the film, and how long it lasts: nanoseconds.
    ///
    /// # Safety
    /// The sample is alive and has that buffer.
    unsafe fn when(&self, sample: Ptr, b: Ptr) -> (Option<u64>, u64) {
        let (pts, long) = ((*b.cast::<Buffer>()).pts, (*b.cast::<Buffer>()).duration);
        let segment = (self.gst_sample_get_segment)(sample);
        let t = if segment.is_null() || pts == NO_TIME { NO_TIME } else { (self.gst_segment_to_stream_time)(segment, TIME, pts) };
        (Some(t).filter(|t| *t != NO_TIME), if long == NO_TIME { 0 } else { long })
    }
    /// # Safety
    /// They are null or alive.
    unsafe fn size_in(&self, caps: Ptr) -> Option<(u32, u32)> {
        if caps.is_null() {
            return None;
        }
        let (mut w, mut h) = (0, 0);
        let s = (self.gst_caps_get_structure)(caps, 0);
        let both = !s.is_null() && (self.gst_structure_get_int)(s, c"width".as_ptr(), &mut w) != 0 && (self.gst_structure_get_int)(s, c"height".as_ptr(), &mut h) != 0;
        (both && w > 0 && h > 0).then_some((w as u32, h as u32))
    }
}

/// The samples of a sound, in one channel, each one at its time: one that begins late has silence before.
pub fn samples(file: &Path) -> Result<(u32, Vec<i16>), String> {
    let g = start()?;
    let d = format!("filesrc name=file ! decodebin expose-all-streams=false caps=\"audio/x-raw(ANY)\" ! audioconvert ! audioresample ! audio/x-raw,format=S16LE,layout=interleaved,rate={HZ},channels=1 ! appsink name=sink sync=false max-buffers=16");
    let pipe = g.pipe(&d, c"file", file)?;
    let mut v: Vec<i16> = vec![];
    let mut missing = false;
    // SAFETY: everything is checked before it is used; a sample is let go after it is read.
    unsafe {
        let (sink, bus) = ((g.gst_bin_get_by_name)(pipe, c"sink".as_ptr()), (g.gst_element_get_bus)(pipe));
        (g.gst_element_set_state)(pipe, PLAYING);
        let mut last = std::time::Instant::now();
        while v.len() < LONGEST {
            let s = (g.gst_app_sink_try_pull_sample)(sink, SECOND / 10);
            if s.is_null() {
                let mut over = (g.gst_app_sink_is_eos)(sink) != 0 || last.elapsed() > PATIENCE;
                // It ends, it breaks or it does not answer.
                while let Some((kind, m)) = g.heard(bus, Duration::ZERO, EOS | ERROR | ELEMENT) {
                    missing |= m;
                    over |= kind != ELEMENT;
                }
                if over {
                    break;
                }
                continue;
            }
            last = std::time::Instant::now();
            let b = (g.gst_sample_get_buffer)(s);
            if !b.is_null() {
                // Less than this is only the rounding of its times.
                const GAP: usize = HZ as usize / 50;
                if let Some(t) = g.when(s, b).0 {
                    let to = (t as u128 * HZ as u128 / SECOND as u128).min(LONGEST as u128) as usize;
                    if to > v.len() + GAP {
                        v.resize(to, 0);
                    }
                }
                let mut px = vec![0u8; (g.gst_buffer_get_size)(b)];
                let n = (g.gst_buffer_extract)(b, 0, px.as_mut_ptr().cast(), px.len());
                v.extend(px[..n].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
            }
            (g.gst_mini_object_unref)(s);
        }
    }
    if v.is_empty() { Err(if missing { UNKNOWN_SOUND } else { "nothing to hear" }.into()) } else { Ok((HZ, v)) }
}

/// The frames of a film, as fast as they are taken.
pub struct Reel {
    g: Gst,
    pipe: Ptr,
    bus: Ptr,
    sink: Ptr,
    filter: Ptr,
    own: (u32, u32),
}
impl Reel {
    fn start(g: Gst, file: &Path, size: (u32, u32), card: bool) -> Result<Reel, (Gst, Why)> {
        // As the player does: the decoders of the card only if there is no other.
        let soft = if card { "" } else { "force-sw-decoders=true" };
        let line = |turn: &str| format!("filesrc name=file ! decodebin {soft} expose-all-streams=false caps=\"video/x-raw(ANY)\" ! {turn}videoscale name=scale add-borders=false n-threads=4 ! videoconvert n-threads=4 ! capsfilter name=filter ! appsink name=sink sync=false max-buffers=3");
        let Ok(pipe) = g.pipe(&line("videoflip video-direction=auto ! "), c"file", file).or_else(|_| g.pipe(&line(""), c"file", file)) else { return Err((g, Why::NoLibrary)) };
        // SAFETY: the pipeline is alive while this is, and what comes out of it is checked.
        let mut s = unsafe {
            let of = |n: &CStr| (g.gst_bin_get_by_name)(pipe, n.as_ptr());
            Reel { bus: (g.gst_element_get_bus)(pipe), sink: of(c"sink"), filter: of(c"filter"), g, pipe, own: (0, 0) }
        };
        s.size(size.0, size.1);
        let mut missing = false;
        // SAFETY: as above.
        unsafe {
            (s.g.gst_element_set_state)(pipe, PAUSED);
            let until = std::time::Instant::now() + PATIENCE;
            let ready = loop {
                match s.g.heard(s.bus, until.saturating_duration_since(std::time::Instant::now()), ERROR | EOS | ELEMENT | ASYNC_DONE) {
                    Some((ELEMENT, m)) => missing |= m,
                    Some((ASYNC_DONE, _)) => break true,
                    _ => break false,
                }
            };
            if !ready {
                (s.g.gst_element_set_state)(pipe, NULL);
                return Err((s.g, if missing { Why::NoDecoder } else { Why::Broken }));
            }
            let scale = (s.g.gst_bin_get_by_name)(pipe, c"scale".as_ptr());
            let pad = if scale.is_null() { null_mut() } else { (s.g.gst_element_get_static_pad)(scale, c"sink".as_ptr()) };
            let caps = if pad.is_null() { null_mut() } else { (s.g.gst_pad_get_current_caps)(pad) };
            s.own = s.g.size_in(caps).unwrap_or((0, 0));
            (s.g.gst_element_set_state)(pipe, PLAYING);
        }
        Ok(s)
    }
}
impl Pictures for Reel {
    fn open(file: &Path, size: (u32, u32)) -> Result<Reel, Why> {
        let g = start().map_err(|_| Why::NoLibrary)?;
        let mut v = [0u32; 4];
        let [major, minor, micro, nano] = &mut v;
        // SAFETY: four numbers to write in.
        unsafe { (g.gst_version)(major, minor, micro, nano) };
        if !recent(v[0], v[1]) {
            return Err(Why::NoLibrary);
        }
        Reel::start(g, file, size, false).or_else(|(g, y)| Reel::start(g, file, size, true).map_err(|e| if y == Why::NoDecoder { y } else { e.1 }))
    }
    fn length(&mut self) -> u64 {
        let mut t = -1;
        // SAFETY: the pipeline is alive while this is; as in all the ones below.
        if unsafe { (self.g.gst_element_query_duration)(self.pipe, TIME, &mut t) } != 0 && t > 0 { t as u64 / 1_000_000 } else { 0 }
    }
    fn own(&mut self) -> (u32, u32) {
        self.own
    }
    fn size(&mut self, w: u32, h: u32) {
        let Ok(s) = CString::new(format!("video/x-raw,format=BGRx,width={w},height={h},pixel-aspect-ratio=1/1")) else { return };
        // SAFETY: the filter keeps its own reference to the caps.
        unsafe {
            let caps = (self.g.gst_caps_from_string)(s.as_ptr());
            if !caps.is_null() {
                (self.g.g_object_set)(self.filter, c"caps".as_ptr(), caps, null::<c_char>());
                (self.g.gst_mini_object_unref)(caps);
            }
        }
    }
    fn seek(&mut self, us: u64) -> Result<(), Why> {
        // SAFETY: as above.
        let done = unsafe { (self.g.gst_element_seek_simple)(self.pipe, TIME, FLUSH_ACCURATE, us.saturating_mul(1000).min(i64::MAX as u64) as i64) };
        if done == 0 { Err(Why::Broken) } else { Ok(()) }
    }
    fn next(&mut self, out: &mut Vec<u8>) -> Result<Option<Shot>, Why> {
        let until = std::time::Instant::now() + PATIENCE;
        // SAFETY: as above; a sample is let go after it is read, and no more than its true size is copied.
        unsafe {
            let g = &self.g;
            let s = loop {
                let s = (g.gst_app_sink_try_pull_sample)(self.sink, SECOND / 10);
                if !s.is_null() {
                    break s;
                }
                if (g.gst_app_sink_is_eos)(self.sink) != 0 {
                    return Ok(None);
                }
                if g.heard(self.bus, Duration::ZERO, ERROR).is_some() {
                    return Err(Why::Broken);
                }
                if std::time::Instant::now() > until {
                    return Err(Why::Silent);
                }
            };
            let (b, size) = ((g.gst_sample_get_buffer)(s), g.size_in((g.gst_sample_get_caps)(s)));
            let mut r = Err(Why::Broken);
            if let (false, Some((w, h))) = (b.is_null(), size) {
                let n = w as usize * h as usize * 4;
                if n <= MAX_PIXELS * 4 && (g.gst_buffer_get_size)(b) == n {
                    out.resize(n, 0);
                    let (at, long) = g.when(s, b);
                    if (g.gst_buffer_extract)(b, 0, out.as_mut_ptr().cast(), n) == n {
                        r = Ok(Some(Shot { at: at.unwrap_or(0) / 1000, long: long / 1000, w, h }));
                    }
                }
            }
            (g.gst_mini_object_unref)(s);
            r
        }
    }
}

#[cfg(test)]
#[test]
fn the_silence_of_an_encoder_is_told_once() {
    let b = |n: &[u8], v: &[u8]| [&(v.len() as u32 + 8).to_be_bytes(), n, v].concat();
    let track = |kind: &[u8], skips: u32| {
        let edits = b(b"edts", &b(b"elst", &[[0; 4], 1u32.to_be_bytes(), 9000u32.to_be_bytes(), skips.to_be_bytes(), 65536u32.to_be_bytes()].concat()));
        let media = [b(b"mdhd", &[&[0; 12][..], &96_000u32.to_be_bytes(), &[0; 8]].concat()), b(b"hdlr", &[&[0; 8][..], kind, &[0; 12]].concat())].concat();
        b(b"trak", &[edits, b(b"mdia", &media)].concat())
    };
    let moov = |skips| b(b"moov", &[track(b"vide", 777), track(b"soun", skips)].concat());
    // None told, as it is now.
    assert_eq!(edit_told_twice(&moov(0), 2048), None);
    let m = moov(4096);
    let (at, v) = edit_told_twice(&m, 2048).unwrap();
    assert_eq!((&m[at..at + 4], &v[..]), (&4096u32.to_be_bytes()[..], &[0; 4][..]));
    assert_eq!(edit_told_twice(&moov(5000), 2048).unwrap().1, 904u32.to_be_bytes());
    for n in 0..m.len() {
        edit_told_twice(&m[..n], 2048);
    }
    // In a file, after what goes before it.
    let d = testdir::TempDir::new("edits");
    std::fs::create_dir_all(d.path()).unwrap();
    let f = d.path().join("a.mp4");
    std::fs::write(&f, [b(b"ftyp", b"mp42"), b(b"mdat", &[7; 99]), m].concat()).unwrap();
    told_once(&f, 2048).unwrap();
    let after = std::fs::read(&f).unwrap();
    assert_eq!(after, [b(b"ftyp", b"mp42"), b(b"mdat", &[7; 99]), moov(0)].concat());
    told_once(&f, 2048).unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), after);
    std::fs::write(&f, b"\0\0\0\0junk").unwrap();
    assert!(told_once(&f, 2048).is_ok());
}
