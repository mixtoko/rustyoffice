//! The voices of Windows, through SAPI 5: its own and those that come with the languages of the
//! system (OneCore), which are listed apart. It also builds (unlinked) on other systems with
//! `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use super::*;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Ptr = *mut c_void;
/// A COM object: a pointer to the table of its methods.
type Object = *mut *const usize;
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const VOICE_CLASS: Guid = Guid(0x96749377, 0x3391, 0x11d2, [0x9e, 0xe3, 0x00, 0xc0, 0x4f, 0x79, 0x73, 0x96]);
const VOICE: Guid = Guid(0x6c44df74, 0x72b9, 0x4992, [0xa1, 0xec, 0xef, 0x99, 0x6e, 0x04, 0x22, 0xd4]);
const CATEGORY_CLASS: Guid = Guid(0xa910187f, 0x0c7a, 0x45ac, [0x92, 0xcc, 0x59, 0xed, 0xaf, 0xb7, 0x7b, 0x53]);
const CATEGORY: Guid = Guid(0x2d3d3845, 0x39af, 0x4850, [0xbb, 0xf9, 0x40, 0xb4, 0x97, 0x80, 0x01, 0x1d]);
/// Where the voices are: first the ones that most people have in their language.
const PLACES: [&str; 2] = ["HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices", "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices"];

const ASYNC: u32 = 1;
const PURGE: u32 = 2;
/// The text is text, whatever it looks like.
const IS_NOT_XML: u32 = 16;
const START: u16 = 1;
const END: u16 = 2;
const WORD: u16 = 5;
/// `SPFEI_FLAGCHECK`: two bits that have to be there.
const INTEREST: u64 = 1 << START | 1 << END | 1 << WORD | 1 << 30 | 1 << 33;

#[cfg_attr(windows, link(name = "ole32"))]
extern "system" {
    fn CoInitializeEx(reserved: Ptr, mode: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: Ptr, context: u32, kind: *const Guid, out: *mut Object) -> i32;
    fn CoTaskMemFree(p: Ptr);
}
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn LCIDToLocaleName(lcid: u32, name: *mut u16, len: i32, flags: u32) -> i32;
}

/// Calls a method by its place in the table, with the types of its arguments.
macro_rules! call {
    ($o:expr, $n:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let o: Object = $o;
        let f: unsafe extern "system" fn(Object $(, $t)*) -> $r = std::mem::transmute(*(*o).add($n));
        f(o $(, $a)*)
    }};
}
/// An object that is released with this.
struct Own(Object);
impl Own {
    fn new(result: i32, o: Object) -> Option<Own> {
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
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// A text that is ours to free.
///
/// # Safety
/// `p` is null or a text of COM that ends in NUL.
unsafe fn taken(result: i32, p: *mut u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let n = (0..1 << 16).take_while(|i| *p.add(*i) != 0).count();
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
    CoTaskMemFree(p.cast());
    (result >= 0).then_some(s)
}
/// `ISpDataKey::GetStringValue`.
unsafe fn value(key: &Own, name: Option<&str>) -> Option<String> {
    let name = name.map(wide);
    let mut p = null_mut();
    let r = call!(key.0, 6, name.as_ref().map_or(null(), |n| n.as_ptr()) => *const u16, &mut p => *mut *mut u16; i32);
    taken(r, p)
}
unsafe fn create(class: &Guid, kind: &Guid) -> Option<Own> {
    const IN_PROCESS: u32 = 1;
    let mut p = null_mut();
    let r = CoCreateInstance(class, null_mut(), IN_PROCESS, kind, &mut p);
    Own::new(r, p)
}

/// `SPEVENT`: the kind in the low half of the first number.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Event {
    kind: u32,
    stream: u32,
    offset: u64,
    w: usize,
    l: isize,
}

pub struct System {
    voice: Own,
    /// Each voice with what it is called here.
    tokens: Vec<(Voice, Own)>,
    /// The voice changes at once and not with each phrase: they are given to it one by one.
    waiting: VecDeque<Speech>,
    now: Option<Speech>,
    /// What it says has a number: news of the phrases before are not of this one.
    stream: u32,
    set: Option<String>,
}
impl System {
    /// # Safety
    /// On a thread of its own process, that nobody has given another kind of COM.
    unsafe fn start() -> Result<(System, Vec<Voice>), String> {
        const MULTITHREADED: u32 = 0;
        if CoInitializeEx(null_mut(), MULTITHREADED) < 0 {
            return Err("COM does not start".into());
        }
        let voice = create(&VOICE_CLASS, &VOICE).ok_or("no SAPI")?;
        if call!(voice.0, 10, INTEREST => u64, INTEREST => u64; i32) < 0 {
            return Err("it does not say where it is".into());
        }
        let mut tokens: Vec<(Voice, Own)> = vec![];
        for place in PLACES {
            for (v, t) in voices(place) {
                // The same one may be in both.
                if tokens.len() < MAX_VOICES && !tokens.iter().any(|x| x.0.name == v.name) {
                    tokens.push((v, t));
                }
            }
        }
        let v = tokens.iter().map(|t| t.0.clone()).collect();
        Ok((System { voice, tokens, waiting: VecDeque::new(), now: None, stream: 0, set: None }, v))
    }
    fn begin(&mut self) -> Result<(), String> {
        if self.now.is_some() {
            return Ok(());
        }
        let Some(s) = self.waiting.pop_front() else { return Ok(()) };
        let known = self.tokens.iter().map(|t| &t.0).find(|v| v.id == s.voice).or_else(|| for_language(self.tokens.iter().map(|t| &t.0), &s.lang));
        let token = known.and_then(|v| self.tokens.iter().find(|t| t.0.id == v.id));
        let id = token.map_or(String::new(), |t| t.0.id.clone());
        // SAFETY: live objects; null is the usual voice, and the text ends in NUL.
        unsafe {
            if self.set.as_ref() != Some(&id) {
                call!(self.voice.0, 18, token.map_or(null_mut(), |t| t.1.0) => Object; i32);
                self.set = Some(id);
            }
            call!(self.voice.0, 28, rate(s.speed) => i32; i32);
            let r = call!(self.voice.0, 20, wide(&s.text).as_ptr() => *const u16, ASYNC | IS_NOT_XML => u32, &mut self.stream => *mut u32; i32);
            if r < 0 {
                return Err(format!("it does not speak: {r:#x}"));
            }
        }
        self.now = Some(s);
        Ok(())
    }
}
/// From -10 to 10: a third and three times the usual speed.
fn rate(speed: u32) -> i32 {
    ((speed.max(1) as f32 / 100.).log(3.) * 10.).round().clamp(-10., 10.) as i32
}
/// The voices of one of the places. What fails is not there.
unsafe fn voices(place: &str) -> Vec<(Voice, Own)> {
    let mut v = vec![];
    let Some(c) = create(&CATEGORY_CLASS, &CATEGORY) else { return v };
    if call!(c.0, 15, wide(place).as_ptr() => *const u16, 0 => i32; i32) < 0 {
        return v;
    }
    let mut p = null_mut();
    let r = call!(c.0, 18, null() => *const u16, null() => *const u16, &mut p => *mut Object; i32);
    let Some(all) = Own::new(r, p) else { return v };
    while v.len() < MAX_VOICES {
        let (mut p, mut n) = (null_mut(), 0);
        let r = call!(all.0, 3, 1 => u32, &mut p => *mut Object, &mut n => *mut u32; i32);
        let Some(t) = Own::new(r, p) else { break };
        let mut id = null_mut();
        let r = call!(t.0, 16, &mut id => *mut *mut u16; i32);
        let Some(id) = taken(r, id) else { continue };
        let mut p = null_mut();
        let r = call!(t.0, 9, wide("Attributes").as_ptr() => *const u16, &mut p => *mut Object; i32);
        let lang = Own::new(r, p).and_then(|a| value(&a, Some("Language"))).and_then(|l| language(&l)).unwrap_or_default();
        let name = value(&t, None).unwrap_or_else(|| id.rsplit('\\').next().unwrap_or("").into());
        v.push((Voice { id, lang, name }, t));
    }
    v
}
/// Numbers of languages in hexadecimal: `409;9`.
fn language(s: &str) -> Option<String> {
    let n = u32::from_str_radix(s.split(';').next()?.trim(), 16).ok()?;
    let mut b = [0u16; 85];
    // SAFETY: it writes no more than the room it is told, and says how much with its NUL.
    let n = unsafe { LCIDToLocaleName(n, b.as_mut_ptr(), b.len() as i32, 0) };
    (n > 1).then(|| String::from_utf16_lossy(&b[..(n as usize - 1).min(b.len())]))
}

impl Engine for System {
    fn open() -> Result<(System, Vec<Voice>), String> {
        // SAFETY: the main thread of the process; every object is checked before it is used, and the
        // methods are in the places and have the types of `sapi.h`.
        unsafe { System::start() }
    }
    fn say(&mut self, s: &Speech) -> Result<(), String> {
        self.waiting.push_back(s.clone());
        self.begin()
    }
    fn stop(&mut self) -> Result<(), String> {
        self.waiting.clear();
        self.now = None;
        // SAFETY: a live object. Nothing to say, and forget the rest.
        unsafe { call!(self.voice.0, 20, null() => *const u16, ASYNC | PURGE => u32, null_mut() => *mut u32; i32) };
        Ok(())
    }
    fn next(&mut self, wait: Duration) -> Result<Next, String> {
        let until = Instant::now() + wait;
        loop {
            let (mut e, mut n) = (Event::default(), 0);
            // SAFETY: a live object, and room for the one event that is asked for. Those asked for
            // carry numbers, and nothing to free.
            unsafe { call!(self.voice.0, 11, 1 => u32, &mut e => *mut Event, &mut n => *mut u32; i32) };
            if n == 0 {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Ok(Next::Nothing);
                }
                // SAFETY: a live object.
                let r = unsafe { call!(self.voice.0, 8, left.as_millis() as u32 + 1 => u32; i32) };
                if r < 0 {
                    std::thread::sleep(left);
                }
                continue;
            }
            let Some(s) = self.now.as_ref().filter(|_| e.stream == self.stream) else { continue };
            let k = s.n;
            match e.kind as u16 {
                START => return Ok(Next::Began(k)),
                WORD => return Ok(Next::Word(k, from_utf16(&s.text, e.l.max(0) as usize))),
                END => {
                    self.now = None;
                    self.begin()?;
                    return Ok(Next::Ended(k));
                }
                _ => {}
            }
        }
    }
}
const _: () = {
    #[cfg(target_pointer_width = "64")]
    assert!(std::mem::size_of::<Event>() == 32);
};
