//! GStreamer, loaded when a video is played: nothing of it is linked, and a system without it only
//! lacks this. What is used of it has been the same since its version 1.0.
use super::*;
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr::null_mut;

pub(crate) type Ptr = *mut c_void;

macro_rules! library {
    (struct $all:ident; $($lib:literal { $($name:ident: fn($($t:ty),* $(; $dots:tt)?) $(-> $r:ty)?;)* })*) => {
        /// The functions used, with the signatures of their headers.
        struct $all { $($($name: unsafe extern "C" fn($($t),* $(, $dots)?) $(-> $r)?,)*)* }
        impl $all {
            fn load() -> Option<$all> {
                // SAFETY: NUL-terminated names; the libraries stay loaded while the process lives,
                // and each function has the signature of its header.
                unsafe {
                    $(
                        let lib = libc::dlopen($lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
                        if lib.is_null() {
                            return None;
                        }
                        $(
                            let $name = libc::dlsym(lib, concat!(stringify!($name), "\0").as_ptr().cast());
                            if $name.is_null() {
                                return None;
                            }
                        )*
                    )*
                    Some($all { $($($name: std::mem::transmute::<Ptr, unsafe extern "C" fn($($t),* $(, $dots)?) $(-> $r)?>($name),)*)* })
                }
            }
        }
    };
}
pub(crate) use library;
library! {
    struct Gst;
    c"libglib-2.0.so.0" {
        g_free: fn(Ptr);
    }
    c"libgobject-2.0.so.0" {
        g_object_set: fn(Ptr, *const c_char; ...);
        g_object_get: fn(Ptr, *const c_char; ...);
    }
    c"libgstreamer-1.0.so.0" {
        gst_version: fn(*mut u32, *mut u32, *mut u32, *mut u32) -> ();
        gst_init_check: fn(*mut c_int, *mut *mut *mut c_char, *mut Ptr) -> c_int;
        gst_element_factory_make: fn(*const c_char, *const c_char) -> Ptr;
        gst_parse_bin_from_description: fn(*const c_char, c_int, *mut Ptr) -> Ptr;
        gst_bin_get_by_name: fn(Ptr, *const c_char) -> Ptr;
        gst_filename_to_uri: fn(*const c_char, *mut Ptr) -> *mut c_char;
        gst_element_set_state: fn(Ptr, c_int) -> c_int;
        gst_element_get_bus: fn(Ptr) -> Ptr;
        gst_element_get_static_pad: fn(Ptr, *const c_char) -> Ptr;
        gst_element_query_position: fn(Ptr, c_int, *mut i64) -> c_int;
        gst_element_query_duration: fn(Ptr, c_int, *mut i64) -> c_int;
        gst_element_seek_simple: fn(Ptr, c_int, c_int, i64) -> c_int;
        gst_pad_get_current_caps: fn(Ptr) -> Ptr;
        gst_bus_timed_pop_filtered: fn(Ptr, u64, c_int) -> *mut Message;
        gst_message_get_structure: fn(*mut Message) -> Ptr;
        gst_structure_has_name: fn(Ptr, *const c_char) -> c_int;
        gst_structure_get_int: fn(Ptr, *const c_char, *mut c_int) -> c_int;
        gst_structure_get_fraction: fn(Ptr, *const c_char, *mut c_int, *mut c_int) -> c_int;
        gst_caps_from_string: fn(*const c_char) -> Ptr;
        gst_caps_get_structure: fn(Ptr, u32) -> Ptr;
        gst_sample_get_buffer: fn(Ptr) -> Ptr;
        gst_sample_get_caps: fn(Ptr) -> Ptr;
        gst_buffer_get_size: fn(Ptr) -> usize;
        gst_buffer_extract: fn(Ptr, usize, Ptr, usize) -> usize;
        gst_mini_object_unref: fn(Ptr);
        gst_object_unref: fn(Ptr);
    }
    c"libgstapp-1.0.so.0" {
        gst_app_sink_try_pull_sample: fn(Ptr, u64) -> Ptr;
        gst_app_sink_try_pull_preroll: fn(Ptr, u64) -> Ptr;
        gst_app_sink_is_eos: fn(Ptr) -> c_int;
    }
}
/// The beginning of a `GstMessage`: its `GstMiniObject` and its kind.
#[repr(C)]
pub(crate) struct Message {
    kind_of_object: usize,
    counts: [c_int; 3],
    functions: [Ptr; 3],
    private: u32,
    private_data: Ptr,
    pub kind: c_int,
}
pub(crate) const EOS: c_int = 1 << 0;
pub(crate) const ERROR: c_int = 1 << 1;
pub(crate) const ELEMENT: c_int = 1 << 15;
pub(crate) const ASYNC_DONE: c_int = 1 << 21;
const NULL: c_int = 1;
const PAUSED: c_int = 3;
const PLAYING: c_int = 4;
/// `GST_FORMAT_TIME`, in nanoseconds.
const TIME: c_int = 3;
const FLUSH_ACCURATE: c_int = 1 | 2;
/// Video, sound, volume, colours as they come and no interlacing: neither subtitles nor anything to
/// look at with a sound.
const PLAY_FLAGS: c_int = 0x1 | 0x2 | 0x10 | 0x40 | 0x200;
/// Without the decoders of the graphics card (since 1.18): its driver takes from half a second to
/// several to begin, and bringing each frame back costs more than decoding full HD here.
const NO_CARD: c_int = 0x1000;
const END: *const c_char = std::ptr::null();

pub struct System {
    g: Gst,
    play: Ptr,
    bus: Ptr,
    /// Where the frames come out, and what says their size.
    sink: Ptr,
    filter: Ptr,
    picture: Option<(u32, u32)>,
    playing: bool,
    loud: (f32, bool),
    last: u64,
}

/// Standard output for the frames alone: what a library prints goes nowhere. And the limits of the process,
/// whose files are small unless it `writes` one.
pub fn prepare(writes: bool) -> Option<impl Write> {
    use std::os::fd::AsFd;
    let out = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    // SAFETY: plain calls with valid descriptors and structures; no other thread uses them yet.
    unsafe {
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if null < 0 || libc::dup2(null, 1) < 0 {
            return None;
        }
        #[cfg(target_os = "linux")]
        {
            // Fewer turns for each frame.
            libc::fcntl(std::os::fd::AsRawFd::as_raw_fd(&out), libc::F_SETPIPE_SZ, 1 << 20);
        }
        #[cfg(target_pointer_width = "64")]
        {
            let limit = |n: u64| libc::rlimit { rlim_cur: n as libc::rlim_t, rlim_max: n as libc::rlim_t };
            libc::setrlimit(libc::RLIMIT_DATA, &limit(4 << 30));
            // Its registry of plugins is a few megabytes.
            if !writes {
                libc::setrlimit(libc::RLIMIT_FSIZE, &limit(256 << 20));
            }
            libc::setrlimit(libc::RLIMIT_CORE, &limit(0));
        }
    }
    Some(std::fs::File::from(out))
}
/// Without what the libraries do at the end, which may wait for a decoder that does not answer.
pub fn leave(code: i32) -> ! {
    // SAFETY: it does not return.
    unsafe { libc::_exit(code) }
}

/// A list of videos somewhere else (HLS, DASH and the like) is not a video: a file that says it is
/// one would read other files, or call the network.
pub fn environment(c: &mut std::process::Command) {
    const RANKS: &str = "GST_PLUGIN_FEATURE_RANK";
    let off = "hlsdemux:NONE,hlsdemux2:NONE,dashdemux:NONE,dashdemux2:NONE,mssdemux:NONE,mssdemux2:NONE,sdpdemux:NONE";
    let mut v = std::env::var_os(RANKS).unwrap_or_default();
    if !v.is_empty() {
        v.push(",");
    }
    v.push(off);
    c.env(RANKS, v);
}

/// Before 1.18 it takes no notice of `environment`: lists would be followed.
pub fn recent(major: u32, minor: u32) -> bool {
    (major, minor) >= (1, 18)
}

fn nanoseconds(d: Duration) -> u64 {
    d.as_nanos().min(u64::MAX as u128 / 2) as u64
}

impl System {
    /// Reads what the bus says: whether it is over or broken, and whether something is missing.
    fn heard(&self, wait: Duration, kinds: c_int) -> Option<(c_int, bool)> {
        // SAFETY: the bus is alive; a message is read before it is freed.
        unsafe {
            let m = (self.g.gst_bus_timed_pop_filtered)(self.bus, nanoseconds(wait), kinds);
            if m.is_null() {
                return None;
            }
            let kind = (*m).kind;
            let s = if kind == ELEMENT { (self.g.gst_message_get_structure)(m) } else { null_mut() };
            let missing = !s.is_null() && (self.g.gst_structure_has_name)(s, c"missing-plugin".as_ptr()) != 0;
            (self.g.gst_mini_object_unref)(m.cast());
            Some((kind, missing))
        }
    }
    fn start(g: Gst, o: &Options, card: bool, silent: bool, until: Instant) -> Result<System, Gst> {
        let (w, h) = scaled(o.size, None);
        use std::os::unix::ffi::OsStrExt;
        let Ok(file) = CString::new(o.file.as_os_str().as_bytes()) else { return Err(g) };
        // SAFETY: every object is checked before it is used, the texts end in NUL, and the lists of
        // properties end in a null name and have the types that each one says.
        let s = unsafe {
            let uri = (g.gst_filename_to_uri)(file.as_ptr(), null_mut());
            let play = (g.gst_element_factory_make)(c"playbin".as_ptr(), std::ptr::null());
            // Turned as the camera says, where that part is installed.
            let line = |turn: &str| CString::new(format!("{turn}videoscale name=scale add-borders=false n-threads=4 ! videoconvert n-threads=4 ! capsfilter name=filter ! appsink name=sink max-buffers=2 drop=true sync=true")).unwrap_or_default();
            let mut bin: Ptr = null_mut();
            for turn in ["videoflip video-direction=auto ! ", ""] {
                if bin.is_null() {
                    bin = (g.gst_parse_bin_from_description)(line(turn).as_ptr(), 1, null_mut());
                }
            }
            if uri.is_null() || play.is_null() || bin.is_null() {
                (g.g_free)(uri.cast());
                return Err(g);
            }
            let (sink, filter) = ((g.gst_bin_get_by_name)(bin, c"sink".as_ptr()), (g.gst_bin_get_by_name)(bin, c"filter".as_ptr()));
            (g.g_object_set)(play, c"uri".as_ptr(), uri as *const c_char, c"flags".as_ptr(), if card { PLAY_FLAGS } else { PLAY_FLAGS | NO_CARD }, c"video-sink".as_ptr(), bin, END);
            (g.g_free)(uri.cast());
            if silent {
                let fake = (g.gst_element_factory_make)(c"fakesink".as_ptr(), std::ptr::null());
                if fake.is_null() {
                    return Err(g);
                }
                (g.g_object_set)(fake, c"sync".as_ptr(), 1 as c_int, END);
                (g.g_object_set)(play, c"audio-sink".as_ptr(), fake, END);
            }
            let bus = (g.gst_element_get_bus)(play);
            System { g, play, bus, sink, filter, picture: None, playing: false, loud: (-1., false), last: 0 }
        };
        let mut s = s;
        s.size(w, h);
        s.volume(o.volume, o.mute);
        // SAFETY: as above.
        unsafe { (s.g.gst_element_set_state)(s.play, PAUSED) };
        let mut missing = false;
        let ready = loop {
            match s.heard(until.saturating_duration_since(Instant::now()), ERROR | EOS | ELEMENT | ASYNC_DONE) {
                Some((ELEMENT, m)) => missing |= m,
                Some((ASYNC_DONE | EOS, _)) => break true,
                _ => break false,
            }
        };
        if ready {
            s.picture = s.own_size();
        }
        // A sound alone where there was a picture is no way to show it.
        if !ready || missing && s.picture.is_none() {
            // SAFETY: as above; nothing uses them after this.
            unsafe {
                (s.g.gst_element_set_state)(s.play, NULL);
                (s.g.gst_object_unref)(s.play);
            }
            return Err(s.g);
        }
        Ok(s)
    }
    /// The size that the picture is seen with before it is scaled.
    fn own_size(&self) -> Option<(u32, u32)> {
        // SAFETY: each object is checked, and freed once.
        unsafe {
            let g = &self.g;
            let mut n: c_int = 0;
            (g.g_object_get)(self.play, c"n-video".as_ptr(), &mut n as *mut c_int, END);
            if n <= 0 {
                return None;
            }
            let bin = (g.gst_bin_get_by_name)(self.play, c"scale".as_ptr());
            if bin.is_null() {
                return Some((0, 0));
            }
            let pad = (g.gst_element_get_static_pad)(bin, c"sink".as_ptr());
            let caps = if pad.is_null() { null_mut() } else { (g.gst_pad_get_current_caps)(pad) };
            let r = self.size_in(caps);
            if !caps.is_null() {
                (g.gst_mini_object_unref)(caps);
            }
            if !pad.is_null() {
                (g.gst_object_unref)(pad);
            }
            (g.gst_object_unref)(bin);
            Some(r.unwrap_or((0, 0)))
        }
    }
    fn size_in(&self, caps: Ptr) -> Option<(u32, u32)> {
        if caps.is_null() {
            return None;
        }
        let (mut w, mut h) = (0, 0);
        // SAFETY: the caps are alive, and so is what is inside them.
        let both = unsafe {
            let s = (self.g.gst_caps_get_structure)(caps, 0);
            !s.is_null() && (self.g.gst_structure_get_int)(s, c"width".as_ptr(), &mut w) != 0 && (self.g.gst_structure_get_int)(s, c"height".as_ptr(), &mut h) != 0
        };
        // Those of the frames that come out are already square.
        let (mut x, mut y) = (1, 1);
        // SAFETY: as above.
        if both && unsafe { (self.g.gst_structure_get_fraction)((self.g.gst_caps_get_structure)(caps, 0), c"pixel-aspect-ratio".as_ptr(), &mut x, &mut y) } == 0 {
            (x, y) = (1, 1);
        }
        (both && w > 0 && h > 0).then(|| square((w as u32, h as u32), (x.max(0) as u32, y.max(0) as u32)))
    }
}
impl Engine for System {
    fn open(o: &Options) -> Result<System, String> {
        let g = Gst::load().ok_or("no library: GStreamer is not installed")?;
        let mut v = [0u32; 4];
        let [major, minor, micro, nano] = &mut v;
        // SAFETY: four numbers to write in; it can be called before anything else.
        unsafe { (g.gst_version)(major, minor, micro, nano) };
        if !recent(v[0], v[1]) {
            return Err(format!("no library: GStreamer {}.{} is too old", v[0], v[1]));
        }
        // SAFETY: null arguments are allowed.
        if unsafe { (g.gst_init_check)(null_mut(), null_mut(), null_mut()) } == 0 {
            return Err("no library: GStreamer does not start".into());
        }
        let until = Instant::now() + OPENING;
        // Perhaps only the card knows it, or there is nothing to hear it with.
        let mut g = g;
        for (card, silent) in [(false, o.silent), (true, o.silent), (false, true)] {
            match System::start(g, o, card, silent, until) {
                Ok(s) => return Ok(s),
                Err(back) => g = back,
            }
        }
        Err(if Instant::now() < until { "GStreamer cannot play this file, or lacks a plugin for it".into() } else { format!("GStreamer has not opened it in {} s", OPENING.as_secs()) })
    }
    fn length(&mut self) -> Option<u64> {
        let mut t = -1;
        // SAFETY: the element is alive while this is.
        (unsafe { (self.g.gst_element_query_duration)(self.play, TIME, &mut t) } != 0 && t > 0).then_some(t as u64 / 1_000_000)
    }
    fn picture(&mut self) -> Option<(u32, u32)> {
        self.picture
    }
    fn size(&mut self, w: u32, h: u32) {
        let Ok(s) = CString::new(format!("video/x-raw,format=BGRx,width={w},height={h},pixel-aspect-ratio=1/1")) else { return };
        // SAFETY: the filter keeps its own reference to the caps.
        unsafe {
            let caps = (self.g.gst_caps_from_string)(s.as_ptr());
            if !caps.is_null() {
                (self.g.g_object_set)(self.filter, c"caps".as_ptr(), caps, END);
                (self.g.gst_mini_object_unref)(caps);
            }
        }
    }
    fn play(&mut self, on: bool) {
        if self.playing != on {
            self.playing = on;
            // SAFETY: the element is alive while this is.
            unsafe { (self.g.gst_element_set_state)(self.play, if on { PLAYING } else { PAUSED }) };
        }
    }
    fn seek(&mut self, ms: u64) {
        self.last = ms;
        let t = ms.saturating_mul(1_000_000).min(i64::MAX as u64) as i64;
        // SAFETY: as above.
        unsafe { (self.g.gst_element_seek_simple)(self.play, TIME, FLUSH_ACCURATE, t) };
    }
    fn volume(&mut self, volume: f32, mute: bool) {
        if self.loud != (volume, mute) {
            self.loud = (volume, mute);
            // SAFETY: a double, a boolean and the end of the list.
            unsafe { (self.g.g_object_set)(self.play, c"volume".as_ptr(), volume as f64, c"mute".as_ptr(), mute as c_int, END) };
        }
    }
    fn position(&mut self) -> u64 {
        let mut t = -1;
        // SAFETY: as above. In the middle of a jump it does not know.
        if unsafe { (self.g.gst_element_query_position)(self.play, TIME, &mut t) } != 0 && t >= 0 {
            self.last = t as u64 / 1_000_000;
        }
        self.last
    }
    fn next(&mut self, wait: Duration, out: &mut Vec<u8>) -> Next {
        while let Some((kind, _)) = self.heard(Duration::ZERO, EOS | ERROR | ELEMENT) {
            match kind {
                EOS => return Next::Ended,
                ERROR => return Next::Broken,
                _ => {}
            }
        }
        // SAFETY: the sink is alive while this is; the sample is freed after it is read, and no more
        // than its true size is copied.
        unsafe {
            let g = &self.g;
            // With no picture, or with the last one gone by, what comes next is in the bus.
            if self.picture.is_none() || (g.gst_app_sink_is_eos)(self.sink) != 0 {
                return match self.heard(wait, EOS | ERROR) {
                    Some((EOS, _)) => Next::Ended,
                    Some(_) => Next::Broken,
                    None => Next::Nothing,
                };
            }
            let pull = if self.playing { g.gst_app_sink_try_pull_sample } else { g.gst_app_sink_try_pull_preroll };
            let s = pull(self.sink, nanoseconds(wait));
            if s.is_null() {
                return Next::Nothing;
            }
            let (b, size) = ((g.gst_sample_get_buffer)(s), self.size_in((g.gst_sample_get_caps)(s)));
            let mut r = Next::Nothing;
            if let (false, Some((w, h))) = (b.is_null(), size) {
                let n = w as usize * h as usize * 4;
                if n <= MAX_PIXELS * 4 && (g.gst_buffer_get_size)(b) == n {
                    out.resize(n, 0);
                    if (g.gst_buffer_extract)(b, 0, out.as_mut_ptr().cast(), n) == n {
                        r = Next::Frame(w, h);
                    }
                }
            }
            (g.gst_mini_object_unref)(s);
            r
        }
    }
}
const _: () = {
    // Where the headers have it, in 64 bits.
    #[cfg(target_pointer_width = "64")]
    assert!(std::mem::offset_of!(Message, kind) == 64);
};
